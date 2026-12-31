//! The PC side: listens on the sync port and the discovery port, pairs phones while a
//! code is open, and runs one session at a time with a paired phone.

use crate::addr::{is_private, local_private_addresses};
use crate::discovery;
use crate::pairing::{self, PairMsg, MAX_TRIES};
use crate::peers::{self, hex_decode, hex_encode, PeerInfo, StoredPeer, SyncResult};
use crate::session;
use crate::wire::{self, Channel, Shared, IO_TIMEOUT};
use crate::PairingInfo;
use archive_library::Library;
use std::collections::HashMap;
use std::io::{self};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PAIR_PREFIX: u8 = b'P';
const SYNC_PREFIX: u8 = b'S';
/// Connections that end without a finished handshake, allowed per address a minute.
const MAX_FAILED_PER_MINUTE: usize = 10;

/// Something the app may want to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Listening {
        port: u16,
    },
    Paired {
        id: String,
        name: String,
    },
    Synced {
        id: String,
        name: String,
        /// What this PC took from the phone.
        changes_in: usize,
        /// What the phone took from this PC.
        changes_out: usize,
        /// Reading spots and bookmarks that came in. Not counted in `changes_in`.
        quiet: usize,
    },
    Failed {
        message: String,
    },
    /// Steps done of the steps there are, during a sync.
    Progress {
        done: usize,
        total: usize,
    },
}

pub struct ServerConfig {
    pub data_dir: PathBuf,
    pub port: u16,
    pub discovery_port: u16,
    pub pairing_ttl: Duration,
    pub on_event: Arc<dyn Fn(Event) + Send + Sync>,
}

impl ServerConfig {
    /// The app's settings: the normal ports, a five minute code, no events.
    pub fn new(data_dir: PathBuf) -> ServerConfig {
        ServerConfig {
            data_dir,
            port: crate::PORT,
            discovery_port: crate::DISCOVERY_PORT,
            pairing_ttl: Duration::from_secs(5 * 60),
            on_event: Arc::new(|_| {}),
        }
    }
}

struct Slot {
    code: String,
    expires: Instant,
    wrong: u32,
}

struct Core {
    library: Arc<Library>,
    data_dir: PathBuf,
    slot: Mutex<Option<Slot>>,
    pair_busy: Mutex<()>,
    session_busy: Mutex<()>,
    failed: Mutex<HashMap<IpAddr, Vec<Instant>>>,
    ttl: Duration,
    on_event: Arc<dyn Fn(Event) + Send + Sync>,
}

pub struct Server {
    shared: Arc<Core>,
    stop: Arc<AtomicBool>,
    pub port: u16,
    pub discovery_port: u16,
}

impl Server {
    /// Binds both ports and starts listening. A port that is already taken is an error
    /// with a plain sentence.
    pub fn start(library: Arc<Library>, cfg: ServerConfig) -> Result<Server, String> {
        let listener = TcpListener::bind(("0.0.0.0", cfg.port)).map_err(|_| {
            format!(
                "The sync port {} is already in use. Close the other program that uses it, then restart.",
                cfg.port
            )
        })?;
        let udp = UdpSocket::bind(("0.0.0.0", cfg.discovery_port)).map_err(|_| {
            format!(
                "The discovery port {} is already in use. Close the other program that uses it, then restart.",
                cfg.discovery_port
            )
        })?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let discovery_port = udp.local_addr().map_err(|e| e.to_string())?.port();
        let shared = Arc::new(Core {
            library: library.clone(),
            data_dir: cfg.data_dir,
            slot: Mutex::new(None),
            pair_busy: Mutex::new(()),
            session_busy: Mutex::new(()),
            failed: Mutex::new(HashMap::new()),
            ttl: cfg.pairing_ttl,
            on_event: cfg.on_event,
        });
        let stop = Arc::new(AtomicBool::new(false));

        let lib_for_disc = library.clone();
        let stop_disc = stop.clone();
        let tcp_port = port;
        std::thread::spawn(move || {
            discovery::respond(
                udp,
                Arc::new(move || {
                    let name = lib_for_disc.device_name().unwrap_or_default();
                    let id = lib_for_disc.device_id().unwrap_or_default();
                    (name, id, tcp_port)
                }),
                stop_disc,
            );
        });

        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let accept_shared = shared.clone();
        let stop_accept = stop.clone();
        std::thread::spawn(move || accept_loop(listener, accept_shared, stop_accept));

        (shared.on_event)(Event::Listening { port });
        Ok(Server {
            shared,
            stop,
            port,
            discovery_port,
        })
    }

    /// Opens a new 6 digit code for five minutes (or the configured time). Any earlier
    /// code stops working.
    pub fn start_pairing(&self) -> Result<PairingInfo, String> {
        let code = pairing::random_code()?;
        self.open_code(code)
    }

    /// Opens a fixed code. Only the headless test PC uses this; the app never does.
    #[cfg(feature = "test-code")]
    pub fn start_pairing_with_code(&self, code: &str) -> Result<PairingInfo, String> {
        self.open_code(code.to_string())
    }

    fn open_code(&self, code: String) -> Result<PairingInfo, String> {
        let expires = Instant::now() + self.shared.ttl;
        *self.shared.slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(Slot {
            code: code.clone(),
            expires,
            wrong: 0,
        });
        Ok(PairingInfo {
            code,
            expires_in: self.shared.ttl.as_secs() as u32,
            addresses: local_private_addresses()
                .into_iter()
                .map(|a| format!("{a}:{}", self.port))
                .collect(),
        })
    }

    pub fn stop_pairing(&self) {
        *self.shared.slot.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn pairing_open(&self) -> bool {
        let slot = self.shared.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.as_ref().is_some_and(|s| Instant::now() < s.expires)
    }

    pub fn peers(&self) -> Vec<PeerInfo> {
        peers::load(&self.shared.data_dir)
            .iter()
            .map(StoredPeer::info)
            .collect()
    }

    pub fn forget(&self, peer_id: &str) -> Result<(), String> {
        peers::update(&self.shared.data_dir, |list| {
            list.retain(|p| p.id != peer_id)
        })
    }

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn accept_loop(listener: TcpListener, shared: Arc<Core>, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, addr)) => {
                let shared = shared.clone();
                std::thread::spawn(move || {
                    let _ = stream.set_nonblocking(false);
                    handle(&shared, stream, addr.ip());
                });
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn too_many_failures(shared: &Core, ip: IpAddr) -> bool {
    let mut map = shared.failed.lock().unwrap_or_else(|e| e.into_inner());
    let list = map.entry(ip).or_default();
    list.retain(|t| t.elapsed() < Duration::from_secs(60));
    list.len() >= MAX_FAILED_PER_MINUTE
}

fn note_failure(shared: &Core, ip: IpAddr) {
    let mut map = shared.failed.lock().unwrap_or_else(|e| e.into_inner());
    map.entry(ip).or_default().push(Instant::now());
}

fn handle(shared: &Core, mut stream: TcpStream, ip: IpAddr) {
    // Only private and loopback addresses; others are dropped without a word.
    if !is_private(ip) || too_many_failures(shared, ip) {
        return;
    }
    if wire::configure(&stream, Duration::from_secs(10)).is_err() {
        return;
    }
    let first = match wire::read_clear(&mut stream, 4096) {
        Ok(p) => p,
        Err(_) => {
            note_failure(shared, ip);
            return;
        }
    };
    let result = match first.first() {
        Some(&PAIR_PREFIX) => pair(shared, &mut stream, &first[1..]),
        Some(&SYNC_PREFIX) => sync(shared, stream, &first[1..]),
        _ => Err(None),
    };
    if let Err(Some(message)) = result {
        (shared.on_event)(Event::Failed { message });
    } else if let Err(None) = result {
        note_failure(shared, ip);
    }
}

fn send_msg(stream: &mut TcpStream, msg: &PairMsg) -> io::Result<()> {
    wire::write_clear(stream, &serde_json::to_vec(msg).map_err(io::Error::other)?)
}

fn read_msg(stream: &mut TcpStream) -> Result<PairMsg, String> {
    let bytes = wire::read_clear(stream, 64 * 1024)
        .map_err(|_| "The other device stopped answering.".to_string())?;
    serde_json::from_slice(&bytes)
        .map_err(|_| "The other device sent something this app could not read.".to_string())
}

fn pc_error(stream: &mut TcpStream, text: &str) -> Result<(), Option<String>> {
    let _ = send_msg(stream, &PairMsg::error(text));
    Err(Some(text.to_string()))
}

/// Pairing with a phone, with the code on the PC's screen. Returns `Err(None)` for a
/// connection that is not a pairing at all, and `Err(Some(..))` for a wrong or expired
/// attempt, which the events report.
fn pair(shared: &Core, stream: &mut TcpStream, hello: &[u8]) -> Result<(), Option<String>> {
    let _busy = match shared.pair_busy.try_lock() {
        Ok(g) => g,
        Err(_) => {
            return pc_error(
                stream,
                "Another phone is pairing right now. Try again in a moment.",
            )
        }
    };
    // The phone's hello came in the first frame, with the prefix byte before it.
    let phone: PairMsg = serde_json::from_slice(hello).map_err(|_| {
        Some("The other device sent something this app could not read.".to_string())
    })?;
    let (Some(phone_id), Some(phone_name)) = (phone.id.clone(), phone.name.clone()) else {
        return Err(None);
    };
    let code = {
        let mut slot = shared.slot.lock().unwrap_or_else(|e| e.into_inner());
        match slot.as_ref() {
            None => {
                drop(slot);
                return pc_error(stream, "There is no code open. Start pairing on your PC.");
            }
            Some(s) if Instant::now() >= s.expires => {
                *slot = None;
                drop(slot);
                return pc_error(
                    stream,
                    "The code has run out. Start pairing again on your PC.",
                );
            }
            Some(s) if s.wrong >= MAX_TRIES => {
                *slot = None;
                drop(slot);
                return pc_error(
                    stream,
                    "That code is used up. Start pairing again on your PC.",
                );
            }
            Some(s) => s.code.clone(),
        }
    };
    let pc_id = shared
        .library
        .device_id()
        .map_err(|e| Some(e.to_string()))?;
    let pc_name = shared
        .library
        .device_name()
        .map_err(|e| Some(e.to_string()))?;
    let (state, msg_pc) = pairing::start_pc(&code, &phone_id, &pc_id);
    send_msg(
        stream,
        &PairMsg {
            id: Some(pc_id.clone()),
            name: Some(pc_name.clone()),
            msg: Some(hex_encode(&msg_pc)),
            ..Default::default()
        },
    )
    .map_err(|_| None)?;

    let theirs = read_msg(stream).map_err(Some)?;
    let msg_phone = theirs.msg.as_deref().and_then(hex_decode).ok_or_else(|| {
        Some("The other device sent something this app could not read.".to_string())
    })?;
    let Ok(shared_key) = state.finish(&msg_phone) else {
        return wrong_code(shared, stream);
    };
    let keys = pairing::expand(&shared_key);

    let proof = read_msg(stream).map_err(Some)?;
    let ok = proof.mac.as_deref().is_some_and(|m| {
        pairing::verify(
            &keys.confirm,
            "phone",
            &phone_id,
            &pc_id,
            &msg_phone,
            &msg_pc,
            m,
        )
    });
    if !ok {
        return wrong_code(shared, stream);
    }
    // Saved before the phone hears it worked: it may sync the very next moment.
    let stored = StoredPeer {
        id: phone_id.clone(),
        name: phone_name.clone(),
        key: hex_encode(&keys.peer),
        last_address: None,
        last_sync: None,
        last_result: None,
    };
    peers::update(&shared.data_dir, |list| {
        list.retain(|p| p.id != phone_id);
        list.push(stored);
    })
    .map_err(Some)?;
    let pc_mac = pairing::mac(&keys.confirm, "pc", &phone_id, &pc_id, &msg_phone, &msg_pc);
    send_msg(
        stream,
        &PairMsg {
            mac: Some(hex_encode(&pc_mac)),
            ..Default::default()
        },
    )
    .map_err(|_| None)?;

    *shared.slot.lock().unwrap_or_else(|e| e.into_inner()) = None;
    (shared.on_event)(Event::Paired {
        id: phone_id,
        name: phone_name,
    });
    Ok(())
}

/// A wrong code: counts the try, ends the code after the last allowed one.
fn wrong_code(shared: &Core, stream: &mut TcpStream) -> Result<(), Option<String>> {
    let text = {
        let mut slot = shared.slot.lock().unwrap_or_else(|e| e.into_inner());
        match slot.as_mut() {
            Some(s) => {
                s.wrong += 1;
                if s.wrong >= MAX_TRIES {
                    *slot = None;
                    "That code is used up. Start pairing again on your PC."
                } else {
                    "The code is not right. Check it on your PC."
                }
            }
            None => "There is no code open. Start pairing on your PC.",
        }
    };
    pc_error(stream, text)
}

/// A session with a paired phone. The phone names itself first, in clear, so the PC can
/// pick its key; an unknown id is dropped.
fn sync(shared: &Core, mut stream: TcpStream, phone_id_bytes: &[u8]) -> Result<(), Option<String>> {
    let phone_id = String::from_utf8_lossy(phone_id_bytes).into_owned();
    let Some(peer) = peers::load(&shared.data_dir)
        .into_iter()
        .find(|p| p.id == phone_id)
    else {
        return Err(None);
    };
    let Some(key) = peer.key_bytes() else {
        return Err(None);
    };
    let _session = match shared.session_busy.try_lock() {
        Ok(g) => g,
        Err(_) => {
            let _ = wire::write_clear(
                &mut stream,
                b"\x01Another sync is running. Try again in a moment.",
            );
            return Err(Some(
                "A second phone tried to sync while one was running.".into(),
            ));
        }
    };
    wire::write_clear(&mut stream, &[0]).map_err(|_| None)?;
    wire::configure(&stream, IO_TIMEOUT).map_err(|_| None)?;

    let params: snow::params::NoiseParams = "Noise_NNpsk0_25519_ChaChaPoly_SHA256"
        .parse()
        .map_err(|_| None)?;
    let mut hs = snow::Builder::new(params)
        .psk(0, &key)
        .and_then(|b| b.build_responder())
        .map_err(|_| None)?;
    let mut buf = vec![0u8; 65_535];
    let msg1 = wire::read_clear(&mut stream, 65_535).map_err(|_| None)?;
    hs.read_message(&msg1, &mut buf).map_err(|_| None)?;
    let n = hs.write_message(&[], &mut buf).map_err(|_| None)?;
    wire::write_clear(&mut stream, &buf[..n]).map_err(|_| None)?;
    let transport = hs.into_transport_mode().map_err(|_| None)?;

    let chan: Shared = Arc::new(Mutex::new(Channel::new(stream, transport)));
    let summary = session::run_pc(&chan, &shared.library, &|done, total| {
        (shared.on_event)(Event::Progress { done, total })
    })
    .map_err(Some)?;
    let result = SyncResult {
        fics_in: summary.mine.added,
        fics_out: summary.theirs.added,
        changes_in: summary.mine.changed + summary.mine.asks_added,
        changes_out: summary.theirs.changed + summary.theirs.asks_added,
        quiet: summary.mine.quiet,
    };
    let now = archive_library::dates::now_iso();
    let _ = peers::update(&shared.data_dir, |list| {
        if let Some(p) = list.iter_mut().find(|p| p.id == phone_id) {
            p.last_sync = Some(now.clone());
            p.last_result = Some(result.clone());
        }
    });
    (shared.on_event)(Event::Synced {
        id: phone_id,
        name: summary.peer_name.clone(),
        changes_in: result.fics_in + result.changes_in,
        changes_out: result.fics_out + result.changes_out,
        quiet: result.quiet,
    });
    Ok(())
}
