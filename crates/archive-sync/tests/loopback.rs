//! The PC and phones on loopback, over real TCP. Books are invented.
//! Each test uses its own folders under the system temp dir.

use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_library::Library;
use archive_sync::{find_pcs, pair, sync_peer, ClientConfig, Event, Server, ServerConfig};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

static N: AtomicU64 = AtomicU64::new(0);

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("atlas-sync-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Dir(p)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn book(title: &str, author: &str, n: u32, tag: &str) -> Vec<u8> {
    let body: String = (0..30)
        .map(|i| format!("<p>Invented harbour line {i} for {tag}, counted by the ferry.</p>"))
        .collect();
    build_epub(&BookSpec {
        title: title.into(),
        author: author.into(),
        source: format!("https://archiveofourown.org/works/{n}"),
        chapters: vec![ChapterSpec {
            title: "One".into(),
            body,
        }],
        extra: vec![],
    })
    .unwrap()
}

fn add(lib: &Library, dir: &Dir, name: &str, bytes: &[u8]) {
    let p = dir.0.join(name);
    std::fs::write(&p, bytes).unwrap();
    lib.import(
        1,
        &[p],
        &mut |_| {},
        &std::sync::atomic::AtomicBool::new(false),
    );
}

fn library(dir: &Dir) -> Arc<Library> {
    Arc::new(Library::open(dir.0.join("library")).unwrap())
}

fn start_pc(lib: Arc<Library>, dir: &Dir, ttl: Duration, events: Arc<Mutex<Vec<Event>>>) -> Server {
    let log = events.clone();
    let cfg = ServerConfig {
        data_dir: dir.0.join("sync"),
        port: 0,
        discovery_port: 0,
        pairing_ttl: ttl,
        on_event: Arc::new(move |e| log.lock().unwrap().push(e)),
    };
    Server::start(lib, cfg).expect("the PC starts")
}

fn phone_cfg(dir: &Dir) -> ClientConfig {
    ClientConfig::new(dir.0.join("sync"))
}

fn addr_of(server: &Server) -> String {
    format!("127.0.0.1:{}", server.port)
}

fn code_of(server: &Server) -> String {
    server.start_pairing().unwrap().code
}

/// A TCP relay for one connection. It can cut the link after `cut_after` bytes from the
/// phone, or flip one bit at `flip_at`.
fn relay(target: SocketAddr, cut_after: Option<usize>, flip_at: Option<usize>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let (phone, _) = listener.accept().unwrap();
        let pc = TcpStream::connect(target).unwrap();
        let (mut phone_r, mut pc_w) = (phone.try_clone().unwrap(), pc.try_clone().unwrap());
        let (mut pc_r, mut phone_w) = (pc, phone);
        std::thread::spawn(move || {
            let mut sent = 0usize;
            let mut buf = [0u8; 4096];
            loop {
                let n = match phone_r.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let mut chunk = buf[..n].to_vec();
                if let Some(at) = flip_at {
                    if at >= sent && at < sent + n {
                        chunk[at - sent] ^= 0x01;
                    }
                }
                if let Some(limit) = cut_after {
                    if sent + n > limit {
                        let keep = limit.saturating_sub(sent);
                        let _ = pc_w.write_all(&chunk[..keep]);
                        let _ = pc_w.shutdown(std::net::Shutdown::Both);
                        let _ = phone_r.shutdown(std::net::Shutdown::Both);
                        break;
                    }
                }
                sent += n;
                if pc_w.write_all(&chunk).is_err() {
                    break;
                }
            }
        });
        let mut buf = [0u8; 4096];
        loop {
            match pc_r.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if phone_w.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
            }
        }
    });
    addr
}

/// Points the phone's stored PC back at a real address, after a test used a relay.
fn set_address(phone_dir: &Dir, peer_id: &str, addr: &str) {
    let path = phone_dir.0.join("sync").join("sync-peers.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut list: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    for p in &mut list {
        if p["id"] == peer_id {
            p["last_address"] = serde_json::Value::String(addr.to_string());
        }
    }
    std::fs::write(&path, serde_json::to_vec(&list).unwrap()).unwrap();
}

fn titles(lib: &Library) -> Vec<String> {
    let mut t: Vec<String> = lib
        .list_fics()
        .unwrap()
        .into_iter()
        .map(|f| f.title)
        .collect();
    t.sort();
    t
}

#[test]
fn pairing_then_sync_both_ways_and_a_second_sync_is_empty() {
    let (pc_dir, phone_dir) = (Dir::new("pc1"), Dir::new("ph1"));
    let pc = library(&pc_dir);
    let phone = library(&phone_dir);
    add(
        &pc,
        &pc_dir,
        "a.epub",
        &book("Invented Lamps", "Ada Quill", 1, "pc"),
    );
    add(
        &phone,
        &phone_dir,
        "b.epub",
        &book("Invented Tide", "Ben Kerr", 2, "phone"),
    );
    let events = Arc::new(Mutex::new(Vec::new()));
    let server = start_pc(
        pc.clone(),
        &pc_dir,
        Duration::from_secs(300),
        events.clone(),
    );

    let code = code_of(&server);
    let paired = pair(&phone_cfg(&phone_dir), &phone, &addr_of(&server), &code).expect("pairs");
    assert_eq!(paired.id, pc.device_id().unwrap());
    // The PC tells its own window a moment after it answers the phone.
    let told = || {
        let events = events.lock().unwrap();
        events.iter().any(|e| matches!(e, Event::Paired { .. }))
    };
    let start = std::time::Instant::now();
    while !told() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(told());

    let first = sync_peer(&phone_cfg(&phone_dir), &phone, &paired.id).expect("syncs");
    assert_eq!(first.fics_in, 1, "phone takes the PC's book");
    assert_eq!(first.fics_out, 1, "PC took the phone's book");
    assert_eq!(titles(&pc), vec!["Invented Lamps", "Invented Tide"]);
    assert_eq!(titles(&phone), vec!["Invented Lamps", "Invented Tide"]);

    let second = sync_peer(&phone_cfg(&phone_dir), &phone, &paired.id).expect("syncs again");
    assert_eq!(
        second,
        archive_sync::SyncResult::default(),
        "nothing to do the second time"
    );
    assert!(events.lock().unwrap().iter().any(|e| matches!(
        e,
        Event::Synced {
            changes_in: 1,
            changes_out: 1,
            ..
        }
    )));
}

#[test]
fn wrong_code_is_refused_and_five_tries_end_the_code() {
    let (pc_dir, phone_dir) = (Dir::new("pc2"), Dir::new("ph2"));
    let pc = library(&pc_dir);
    let phone = library(&phone_dir);
    let server = start_pc(
        pc,
        &pc_dir,
        Duration::from_secs(300),
        Arc::new(Mutex::new(vec![])),
    );
    let right = code_of(&server);
    let wrong = if right == "000000" {
        "000001"
    } else {
        "000000"
    };
    let cfg = phone_cfg(&phone_dir);
    let err = pair(&cfg, &phone, &addr_of(&server), wrong).unwrap_err();
    assert_eq!(err, "The code is not right. Check it on your PC.");
    for _ in 0..4 {
        let _ = pair(&cfg, &phone, &addr_of(&server), wrong);
    }
    // The fifth wrong try ended the code, so even the right code is refused now.
    let err = pair(&cfg, &phone, &addr_of(&server), &right).unwrap_err();
    assert_eq!(err, "There is no code open. Start pairing on your PC.");
    assert!(server.peers().is_empty());
}

#[test]
fn expired_code_is_refused() {
    let (pc_dir, phone_dir) = (Dir::new("pc3"), Dir::new("ph3"));
    let pc = library(&pc_dir);
    let phone = library(&phone_dir);
    let server = start_pc(pc, &pc_dir, Duration::ZERO, Arc::new(Mutex::new(vec![])));
    let code = code_of(&server);
    let err = pair(&phone_cfg(&phone_dir), &phone, &addr_of(&server), &code).unwrap_err();
    assert_eq!(err, "The code has run out. Start pairing again on your PC.");
}

#[test]
fn a_phone_on_a_different_version_is_told_to_update() {
    let (pc_dir, phone_dir) = (Dir::new("pc4"), Dir::new("ph4"));
    let pc = library(&pc_dir);
    let phone = library(&phone_dir);
    let server = start_pc(
        pc,
        &pc_dir,
        Duration::from_secs(300),
        Arc::new(Mutex::new(vec![])),
    );
    let code = code_of(&server);
    let paired = pair(&phone_cfg(&phone_dir), &phone, &addr_of(&server), &code).unwrap();
    let mut cfg = phone_cfg(&phone_dir);
    cfg.version = 2;
    let err = sync_peer(&cfg, &phone, &paired.id).unwrap_err();
    assert_eq!(err, "Update Fanfiction Archive on both devices.");
}

#[test]
fn a_wrong_key_is_refused_and_nothing_changes() {
    let (pc_dir, phone_dir) = (Dir::new("pc5"), Dir::new("ph5"));
    let pc = library(&pc_dir);
    let phone = library(&phone_dir);
    add(
        &pc,
        &pc_dir,
        "a.epub",
        &book("Invented Keys", "Ada Quill", 5, "pc"),
    );
    let server = start_pc(
        pc.clone(),
        &pc_dir,
        Duration::from_secs(300),
        Arc::new(Mutex::new(vec![])),
    );
    let code = code_of(&server);
    let paired = pair(&phone_cfg(&phone_dir), &phone, &addr_of(&server), &code).unwrap();
    archive_sync_test_corrupt_key(&phone_dir, &paired.id);
    let err = sync_peer(&phone_cfg(&phone_dir), &phone, &paired.id).unwrap_err();
    assert!(
        err.contains("stopped the sync") || err.contains("could not start"),
        "{err}"
    );
    assert!(phone.list_fics().unwrap().is_empty());
    assert_eq!(titles(&pc), vec!["Invented Keys"]);
}

/// Replaces a stored peer key with another one, as if the pairing had gone wrong.
fn archive_sync_test_corrupt_key(phone_dir: &Dir, peer_id: &str) {
    let file = phone_dir.0.join("sync").join("sync-peers.json");
    let text = std::fs::read_to_string(&file).unwrap();
    let mut list: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    for p in &mut list {
        if p["id"] == peer_id {
            p["key"] = serde_json::Value::String("ab".repeat(32));
        }
    }
    std::fs::write(&file, serde_json::to_vec(&list).unwrap()).unwrap();
}

#[test]
fn a_flipped_bit_in_the_session_is_caught_and_both_libraries_stay_valid() {
    let (pc_dir, phone_dir) = (Dir::new("pc6"), Dir::new("ph6"));
    let pc = library(&pc_dir);
    let phone = library(&phone_dir);
    add(
        &pc,
        &pc_dir,
        "a.epub",
        &book("Invented Bits", "Ada Quill", 6, "pc"),
    );
    add(
        &phone,
        &phone_dir,
        "b.epub",
        &book("Invented Bytes", "Ben Kerr", 7, "phone"),
    );
    let server = start_pc(
        pc.clone(),
        &pc_dir,
        Duration::from_secs(300),
        Arc::new(Mutex::new(vec![])),
    );
    let code = code_of(&server);
    let paired = pair(&phone_cfg(&phone_dir), &phone, &addr_of(&server), &code).unwrap();
    let pc_before = titles(&pc);
    let proxy = relay(
        SocketAddr::from(([127, 0, 0, 1], server.port)),
        None,
        Some(400),
    );
    let mut cfg = phone_cfg(&phone_dir);
    cfg.probe_targets = vec![];
    let mut path = phone_dir.0.join("sync");
    path.push("sync-peers.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut list: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    for p in &mut list {
        if p["id"] == paired.id {
            p["last_address"] = serde_json::Value::String(proxy.to_string());
        }
    }
    std::fs::write(&path, serde_json::to_vec(&list).unwrap()).unwrap();
    let err = sync_peer(&cfg, &phone, &paired.id).unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(titles(&pc), pc_before, "PC still has its books");
    assert_eq!(
        titles(&phone),
        vec!["Invented Bytes"],
        "phone still has its own book"
    );

    // A clean sync afterwards finishes the job.
    set_address(&phone_dir, &paired.id, &addr_of(&server));
    sync_peer(&phone_cfg(&phone_dir), &phone, &paired.id).expect("a clean sync works");
    assert_eq!(titles(&pc), titles(&phone));
}

#[test]
fn a_cut_in_the_middle_leaves_both_libraries_valid_and_the_next_sync_finishes() {
    let (pc_dir, phone_dir) = (Dir::new("pc7"), Dir::new("ph7"));
    let pc = library(&pc_dir);
    let phone = library(&phone_dir);
    for i in 0..3 {
        add(
            &pc,
            &pc_dir,
            &format!("p{i}.epub"),
            &book(&format!("Invented Cut {i}"), "Ada Quill", 10 + i, "pc"),
        );
    }
    let server = start_pc(
        pc.clone(),
        &pc_dir,
        Duration::from_secs(300),
        Arc::new(Mutex::new(vec![])),
    );
    let code = code_of(&server);
    let paired = pair(&phone_cfg(&phone_dir), &phone, &addr_of(&server), &code).unwrap();
    let proxy = relay(
        SocketAddr::from(([127, 0, 0, 1], server.port)),
        Some(9_000),
        None,
    );
    let mut path = phone_dir.0.join("sync");
    path.push("sync-peers.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut list: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    for p in &mut list {
        if p["id"] == paired.id {
            p["last_address"] = serde_json::Value::String(proxy.to_string());
        }
    }
    std::fs::write(&path, serde_json::to_vec(&list).unwrap()).unwrap();
    let _ = sync_peer(&phone_cfg(&phone_dir), &phone, &paired.id);
    assert_eq!(pc.list_fics().unwrap().len(), 3, "PC keeps all its books");
    for fic in phone.list_fics().unwrap() {
        assert!(
            phone.clean_path(fic.id).is_ok(),
            "every book on the phone still has its file"
        );
    }

    set_address(&phone_dir, &paired.id, &addr_of(&server));
    sync_peer(&phone_cfg(&phone_dir), &phone, &paired.id).expect("the next sync completes");
    assert_eq!(titles(&pc), titles(&phone));
    assert_eq!(phone.list_fics().unwrap().len(), 3);
}

#[test]
fn two_phones_sync_with_one_pc() {
    let (pc_dir, a_dir, b_dir) = (Dir::new("pc8"), Dir::new("pha8"), Dir::new("phb8"));
    let pc = library(&pc_dir);
    let a = library(&a_dir);
    let b = library(&b_dir);
    add(
        &pc,
        &pc_dir,
        "pc.epub",
        &book("Invented Base", "Ada Quill", 20, "pc"),
    );
    add(
        &a,
        &a_dir,
        "a.epub",
        &book("Invented Alpha", "Ben Kerr", 21, "a"),
    );
    add(
        &b,
        &b_dir,
        "b.epub",
        &book("Invented Beta", "Cara M", 22, "b"),
    );
    let server = start_pc(
        pc.clone(),
        &pc_dir,
        Duration::from_secs(300),
        Arc::new(Mutex::new(vec![])),
    );
    let addr = addr_of(&server);
    let ca = code_of(&server);
    let pa = pair(&phone_cfg(&a_dir), &a, &addr, &ca).unwrap();
    let cb = code_of(&server);
    let pb = pair(&phone_cfg(&b_dir), &b, &addr, &cb).unwrap();
    sync_peer(&phone_cfg(&a_dir), &a, &pa.id).unwrap();
    sync_peer(&phone_cfg(&b_dir), &b, &pb.id).unwrap();
    sync_peer(&phone_cfg(&a_dir), &a, &pa.id).unwrap();
    let all = vec!["Invented Alpha", "Invented Base", "Invented Beta"];
    assert_eq!(titles(&pc), all);
    assert_eq!(titles(&a), all);
    assert_eq!(titles(&b), all);
}

#[test]
fn an_unknown_phone_is_dropped() {
    let (pc_dir, phone_dir) = (Dir::new("pc9"), Dir::new("ph9"));
    let pc = library(&pc_dir);
    let phone = library(&phone_dir);
    let server = start_pc(
        pc,
        &pc_dir,
        Duration::from_secs(300),
        Arc::new(Mutex::new(vec![])),
    );
    let code = code_of(&server);
    let paired = pair(&phone_cfg(&phone_dir), &phone, &addr_of(&server), &code).unwrap();
    // The PC keeps phones by their own id, so forget the phone's id.
    server.forget(&phone.device_id().unwrap()).unwrap();
    assert!(sync_peer(&phone_cfg(&phone_dir), &phone, &paired.id).is_err());
}

#[test]
fn addresses_that_are_not_private_are_refused() {
    use archive_sync::{is_private, parse_address};
    assert!(parse_address("8.8.8.8").is_err());
    assert!(parse_address("192.168.1.20").is_ok());
    assert!(parse_address("192.168.1.20:47855").is_ok());
    assert!(parse_address("127.0.0.1:1").is_ok());
    assert!(!is_private("1.1.1.1".parse().unwrap()));
    assert!(is_private("172.16.4.4".parse().unwrap()));
    assert!(is_private("fd00::1".parse().unwrap()));
    assert!(!is_private("2001:db8::1".parse().unwrap()));
}

#[test]
fn a_pc_on_a_busy_port_says_so_plainly() {
    let (pc_dir, _other) = (Dir::new("pc10"), Dir::new("pc10b"));
    let pc = library(&pc_dir);
    let held = TcpListener::bind("0.0.0.0:0").unwrap();
    let port = held.local_addr().unwrap().port();
    let cfg = ServerConfig {
        data_dir: pc_dir.0.join("sync"),
        port,
        discovery_port: 0,
        pairing_ttl: Duration::from_secs(60),
        on_event: Arc::new(|_| {}),
    };
    let err = Server::start(pc, cfg).err().unwrap();
    assert!(err.contains("already in use"), "{err}");
}

#[test]
fn discovery_finds_a_pc_on_loopback_when_asked_directly() {
    let (pc_dir, phone_dir) = (Dir::new("pc11"), Dir::new("ph11"));
    let pc = library(&pc_dir);
    let server = start_pc(
        pc,
        &pc_dir,
        Duration::from_secs(300),
        Arc::new(Mutex::new(vec![])),
    );
    let mut cfg = phone_cfg(&phone_dir);
    cfg.discovery_port = server.discovery_port;
    cfg.probe_targets = vec![SocketAddr::from(([127, 0, 0, 1], server.discovery_port))];
    let found = find_pcs(&cfg);
    assert_eq!(found.len(), 1, "{found:?}");
    // A real network card on the test machine may answer the broadcast before loopback does.
    assert!(
        found[0].address.ends_with(&format!(":{}", server.port)),
        "{found:?}"
    );
}

/// Timing check, not run by default: 200 books on each side, over real TCP on loopback.
/// Run with: cargo test -p archive-sync --test loopback -- --ignored --nocapture
#[test]
#[ignore]
fn two_hundred_fics_each_side_first_and_second_sync_timing() {
    let (pc_dir, phone_dir) = (Dir::new("pc-e2e"), Dir::new("ph-e2e"));
    let pc = library(&pc_dir);
    let phone = library(&phone_dir);
    let mut pc_paths = Vec::new();
    let mut phone_paths = Vec::new();
    for i in 0..200u32 {
        let pc_bytes = book(
            &format!("Invented PC Book {i}"),
            "Ada Quill",
            1000 + i,
            "pc",
        );
        let phone_bytes = book(
            &format!("Invented Phone Book {i}"),
            "Ben Kerr",
            2000 + i,
            "phone",
        );
        let p = pc_dir.0.join(format!("pc{i}.epub"));
        std::fs::write(&p, pc_bytes).unwrap();
        pc_paths.push(p);
        let q = phone_dir.0.join(format!("ph{i}.epub"));
        std::fs::write(&q, phone_bytes).unwrap();
        phone_paths.push(q);
    }
    let t = std::time::Instant::now();
    pc.import(
        1,
        &pc_paths,
        &mut |_| {},
        &std::sync::atomic::AtomicBool::new(false),
    );
    phone.import(
        1,
        &phone_paths,
        &mut |_| {},
        &std::sync::atomic::AtomicBool::new(false),
    );
    eprintln!("import of 200 books each side: {:?}", t.elapsed());
    assert_eq!(pc.list_fics().unwrap().len(), 200);
    assert_eq!(phone.list_fics().unwrap().len(), 200);

    let server = start_pc(
        pc.clone(),
        &pc_dir,
        Duration::from_secs(300),
        Arc::new(Mutex::new(vec![])),
    );
    let code = code_of(&server);
    let paired = pair(&phone_cfg(&phone_dir), &phone, &addr_of(&server), &code).unwrap();

    let t = std::time::Instant::now();
    let first = sync_peer(&phone_cfg(&phone_dir), &phone, &paired.id).expect("first sync");
    eprintln!(
        "first sync (200 fics each way): {:?} fics_in={} fics_out={}",
        t.elapsed(),
        first.fics_in,
        first.fics_out
    );
    assert_eq!(pc.list_fics().unwrap().len(), 400);
    assert_eq!(phone.list_fics().unwrap().len(), 400);

    let t = std::time::Instant::now();
    let second = sync_peer(&phone_cfg(&phone_dir), &phone, &paired.id).expect("second sync");
    eprintln!(
        "second sync (nothing to do): {:?} result={second:?}",
        t.elapsed()
    );
    assert_eq!(second, archive_sync::SyncResult::default());
}
