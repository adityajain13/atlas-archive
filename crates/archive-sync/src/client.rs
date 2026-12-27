//! The phone side: finds PCs, pairs with the code shown on the PC, and syncs with a
//! paired PC. The last address that worked is tried first, then discovery.

use crate::addr::parse_address;
use crate::discovery::{self, Found};
use crate::pairing::{self, PairMsg};
use crate::peers::{self, hex_decode, hex_encode, PeerInfo, StoredPeer, SyncResult};
use crate::session;
use crate::wire::{self, Channel, Shared, IO_TIMEOUT};
use archive_library::Library;
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const NOT_FOUND: &str =
    "Your PC was not found. Is it on, on the same Wi-Fi, and is Fanfiction Archive running?";
/// On home Wi-Fi a PC that is there answers at once.
const CONNECT: Duration = Duration::from_secs(4);
pub const FORGOTTEN: &str =
    "Your PC does not know this phone. Disconnect here, then connect them again.";
const FIND_WAIT: Duration = Duration::from_secs(3);

pub struct ClientConfig {
    pub data_dir: PathBuf,
    pub discovery_port: u16,
    pub tcp_port: u16,
    /// Extra places to ask during discovery, besides the broadcast addresses.
    pub probe_targets: Vec<SocketAddr>,
    /// The protocol version this side speaks. Only tests change it.
    pub version: u8,
    /// Told how many steps of how many are done during a sync.
    pub on_progress: Arc<dyn Fn(usize, usize) + Send + Sync>,
}

impl ClientConfig {
    pub fn new(data_dir: PathBuf) -> ClientConfig {
        ClientConfig {
            data_dir,
            discovery_port: crate::DISCOVERY_PORT,
            tcp_port: crate::PORT,
            probe_targets: Vec::new(),
            version: session::VERSION,
            on_progress: Arc::new(|_, _| {}),
        }
    }
}

/// Lists the PCs that answered within a few seconds.
pub fn find_pcs(cfg: &ClientConfig) -> Vec<Found> {
    discovery::find(cfg.discovery_port, &cfg.probe_targets, FIND_WAIT)
}

/// Pairs with the PC at `address`, using the 6 digit code shown there. Stores the PC.
pub fn pair(
    cfg: &ClientConfig,
    library: &Library,
    address: &str,
    code: &str,
) -> Result<PeerInfo, String> {
    let addr = parse_address(address)?;
    if !pairing::is_code_shape(code) {
        return Err("The code is 6 digits. Check it on your PC.".into());
    }
    let mut stream =
        TcpStream::connect_timeout(&addr, CONNECT).map_err(|_| NOT_FOUND.to_string())?;
    wire::configure(&stream, IO_TIMEOUT).map_err(|e| e.to_string())?;
    let my_id = library.device_id().map_err(|e| e.to_string())?;
    let my_name = library.device_name().map_err(|e| e.to_string())?;

    let mut out = vec![b'P'];
    out.extend_from_slice(
        &serde_json::to_vec(&PairMsg {
            id: Some(my_id.clone()),
            name: Some(my_name.clone()),
            ..Default::default()
        })
        .map_err(|e| e.to_string())?,
    );
    wire::write_clear(&mut stream, &out).map_err(|_| NOT_FOUND.to_string())?;

    let pc = read_pair(&mut stream)?;
    let (Some(pc_id), Some(pc_name), Some(pc_msg)) = (
        pc.id.clone(),
        pc.name.clone(),
        pc.msg.as_deref().and_then(hex_decode),
    ) else {
        return Err("The other device sent something this app could not read.".into());
    };
    let (state, msg_phone) = pairing::start_phone(code, &my_id, &pc_id);
    let shared_key = state
        .finish(&pc_msg)
        .map_err(|_| "The code is not right. Check it on your PC.".to_string())?;
    let keys = pairing::expand(&shared_key);

    send_pair(
        &mut stream,
        &PairMsg {
            msg: Some(hex_encode(&msg_phone)),
            ..Default::default()
        },
    )?;
    let mac = pairing::mac(&keys.confirm, "phone", &my_id, &pc_id, &msg_phone, &pc_msg);
    send_pair(
        &mut stream,
        &PairMsg {
            mac: Some(hex_encode(&mac)),
            ..Default::default()
        },
    )?;

    let proof = read_pair(&mut stream)?;
    let ok = proof.mac.as_deref().is_some_and(|m| {
        pairing::verify(&keys.confirm, "pc", &my_id, &pc_id, &msg_phone, &pc_msg, m)
    });
    if !ok {
        return Err("The PC could not confirm the code. Try again.".into());
    }
    let stored = StoredPeer {
        id: pc_id.clone(),
        name: pc_name,
        key: hex_encode(&keys.peer),
        last_address: Some(addr.to_string()),
        last_sync: None,
        last_result: None,
    };
    let info = stored.info();
    peers::update(&cfg.data_dir, |list| {
        list.retain(|p| p.id != pc_id);
        list.push(stored);
    })?;
    Ok(info)
}

fn send_pair(stream: &mut TcpStream, msg: &PairMsg) -> Result<(), String> {
    let bytes = serde_json::to_vec(msg).map_err(|e| e.to_string())?;
    wire::write_clear(stream, &bytes).map_err(|_| "The other device stopped answering.".to_string())
}

fn read_pair(stream: &mut TcpStream) -> Result<PairMsg, String> {
    let bytes = wire::read_clear(stream, 64 * 1024)
        .map_err(|_| "The other device stopped answering.".to_string())?;
    let msg: PairMsg = serde_json::from_slice(&bytes)
        .map_err(|_| "The other device sent something this app could not read.".to_string())?;
    if let Some(e) = msg.error {
        return Err(e);
    }
    Ok(msg)
}

/// Syncs with a paired PC. Tries the last address that worked, then discovery.
pub fn sync_peer(
    cfg: &ClientConfig,
    library: &Library,
    peer_id: &str,
) -> Result<SyncResult, String> {
    let peer = peers::load(&cfg.data_dir)
        .into_iter()
        .find(|p| p.id == peer_id)
        .ok_or_else(|| "That PC is not paired. Pair it again.".to_string())?;
    let key = peer
        .key_bytes()
        .ok_or_else(|| "That PC is not paired. Pair it again.".to_string())?;

    // The last address first. The search takes a few seconds, so it runs only when that fails.
    let last = peer
        .last_address
        .as_deref()
        .and_then(|a| parse_address(a).ok());
    let mut open = last.and_then(|a| connect(a).map(|s| (a, s)));
    if open.is_none() {
        open = discovery::find(cfg.discovery_port, &cfg.probe_targets, FIND_WAIT)
            .into_iter()
            .filter(|f| f.id == peer_id)
            .filter_map(|f| parse_address(&f.address).ok())
            .find_map(|a| connect(a).map(|s| (a, s)));
    }
    let Some((addr, stream)) = open else {
        return Err(NOT_FOUND.to_string());
    };
    let result = run_session(stream, &key, library, cfg)?;
    let now = now_rfc3339();
    peers::update(&cfg.data_dir, |list| {
        if let Some(p) = list.iter_mut().find(|p| p.id == peer_id) {
            p.last_address = Some(addr.to_string());
            p.last_sync = Some(now);
            p.last_result = Some(result.clone());
        }
    })?;
    Ok(result)
}

fn connect(addr: SocketAddr) -> Option<TcpStream> {
    TcpStream::connect_timeout(&addr, CONNECT).ok()
}

fn run_session(
    mut stream: TcpStream,
    key: &[u8; 32],
    library: &Library,
    cfg: &ClientConfig,
) -> Result<SyncResult, String> {
    wire::configure(&stream, IO_TIMEOUT).map_err(|e| e.to_string())?;
    let my_id = library.device_id().map_err(|e| e.to_string())?;
    let mut hello = vec![b'S'];
    hello.extend_from_slice(my_id.as_bytes());
    wire::write_clear(&mut stream, &hello).map_err(|_| NOT_FOUND.to_string())?;
    // The PC answers a phone it knows, and hangs up on one it does not.
    let status = wire::read_clear(&mut stream, 4096).map_err(|_| FORGOTTEN.to_string())?;
    if status.first() != Some(&0) {
        let text = String::from_utf8_lossy(status.get(1..).unwrap_or_default()).into_owned();
        return Err(if text.is_empty() {
            NOT_FOUND.to_string()
        } else {
            text
        });
    }

    let params: snow::params::NoiseParams = "Noise_NNpsk0_25519_ChaChaPoly_SHA256"
        .parse()
        .map_err(|_| "Sync could not start on this device.".to_string())?;
    let mut hs = snow::Builder::new(params)
        .psk(0, key)
        .and_then(|b| b.build_initiator())
        .map_err(|_| "Sync could not start on this device.".to_string())?;
    let mut buf = vec![0u8; 65_535];
    let n = hs
        .write_message(&[], &mut buf)
        .map_err(|_| "Sync could not start on this device.".to_string())?;
    wire::write_clear(&mut stream, &buf[..n]).map_err(|_| NOT_FOUND.to_string())?;
    let msg2 = wire::read_clear(&mut stream, 65_535).map_err(|_| {
        "The PC stopped the sync. Check that this phone is still paired on the PC.".to_string()
    })?;
    hs.read_message(&msg2, &mut buf).map_err(|_| {
        "The PC stopped the sync. Check that this phone is still paired on the PC.".to_string()
    })?;
    let transport = hs
        .into_transport_mode()
        .map_err(|_| "Sync could not start on this device.".to_string())?;

    let chan: Shared = Arc::new(Mutex::new(Channel::new(stream, transport)));
    let summary = session::run_phone(&chan, library, cfg.version, &*cfg.on_progress)?;
    Ok(SyncResult {
        fics_in: summary.mine.added,
        fics_out: summary.theirs.added,
        changes_in: summary.mine.changed + summary.mine.asks_added,
        changes_out: summary.theirs.changed + summary.theirs.asks_added,
        quiet: summary.mine.quiet,
    })
}

/// The current UTC time as RFC 3339, whole seconds.
pub(crate) fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// The outcome of one sync, for the app to show.
pub type SyncSummary = SyncResult;
