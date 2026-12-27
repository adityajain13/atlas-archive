//! Finding the PC on the network. The phone sends a short UDP question to the broadcast
//! addresses; the PC answers only the sender, with its name, id and TCP port. Nothing
//! else is said to strangers. The PC limits how many answers it sends a second.

use crate::addr::is_private;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const ASK: &[u8] = b"FAAQ\x01";
const ANSWER: &[u8] = b"FAAA\x01";
const MAX_ANSWERS_PER_SECOND: u32 = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub name: String,
    pub address: String,
    pub id: String,
}

#[derive(Serialize, Deserialize)]
struct Answer {
    name: String,
    id: String,
    port: u16,
}

/// Answers questions until `stop` is set. `identity` gives the name, id and TCP port.
pub fn respond(
    socket: UdpSocket,
    identity: Arc<dyn Fn() -> (String, String, u16) + Send + Sync>,
    stop: Arc<AtomicBool>,
) {
    let _ = socket.set_read_timeout(Some(Duration::from_millis(250)));
    let mut window = Instant::now();
    let mut answered: u32 = 0;
    let mut buf = [0u8; 512];
    while !stop.load(Ordering::Relaxed) {
        let Ok((n, from)) = socket.recv_from(&mut buf) else {
            continue;
        };
        if &buf[..n] != ASK || !is_private(from.ip()) {
            continue;
        }
        if window.elapsed() >= Duration::from_secs(1) {
            window = Instant::now();
            answered = 0;
        }
        if answered >= MAX_ANSWERS_PER_SECOND {
            continue;
        }
        answered += 1;
        let (name, id, port) = identity();
        let body = serde_json::to_vec(&Answer { name, id, port }).unwrap_or_default();
        let mut out = ANSWER.to_vec();
        out.extend_from_slice(&body);
        let _ = socket.send_to(&out, from);
    }
}

/// Asks the network for PCs for about `wait`. `extra` are added to the broadcast
/// targets (used by tests on loopback). Only private addresses are kept.
pub fn find(discovery_port: u16, extra: &[SocketAddr], wait: Duration) -> Vec<Found> {
    let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else {
        return Vec::new();
    };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(200)));
    let mut targets: Vec<SocketAddr> = broadcast_targets(discovery_port);
    targets.extend_from_slice(extra);
    let deadline = Instant::now() + wait;
    let mut found: Vec<Found> = Vec::new();
    let mut buf = [0u8; 2048];
    let mut next_ask = Instant::now();
    let mut asks = 0;
    while Instant::now() < deadline {
        if asks < 3 && Instant::now() >= next_ask {
            for t in &targets {
                let _ = socket.send_to(ASK, t);
            }
            asks += 1;
            next_ask = Instant::now() + Duration::from_millis(800);
        }
        let Ok((n, from)) = socket.recv_from(&mut buf) else {
            continue;
        };
        if !buf[..n].starts_with(ANSWER) || !is_private(from.ip()) {
            continue;
        }
        let Ok(a) = serde_json::from_slice::<Answer>(&buf[ANSWER.len()..n]) else {
            continue;
        };
        let address = SocketAddr::new(from.ip(), a.port).to_string();
        if !found.iter().any(|f| f.id == a.id) {
            found.push(Found {
                name: a.name,
                address,
                id: a.id,
            });
        }
    }
    found
}

/// The limited broadcast address and the directed broadcast of each private IPv4 network
/// on this machine.
pub fn broadcast_targets(port: u16) -> Vec<SocketAddr> {
    let mut out = vec![SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), port)];
    if let Ok(list) = if_addrs::get_if_addrs() {
        for i in list {
            if let if_addrs::IfAddr::V4(v4) = i.addr {
                if v4.ip.is_loopback() || !v4.ip.is_private() {
                    continue;
                }
                let ip = u32::from(v4.ip);
                let mask = u32::from(v4.netmask);
                let bcast = Ipv4Addr::from(ip | !mask);
                let t = SocketAddr::new(IpAddr::V4(bcast), port);
                if !out.contains(&t) {
                    out.push(t);
                }
            }
        }
    }
    out
}
