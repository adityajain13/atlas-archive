//! Framing. Before encryption starts, each message is a 4-byte length and its bytes.
//! After it, each message is one or more encrypted Noise frames. A message is a kind
//! byte and a payload, split into frames of at most 60000 bytes, each marked "more" or
//! "last". The receiver refuses a message longer than its limit before allocating it.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const KIND_HELLO: u8 = 1;
pub const KIND_STATE: u8 = 2;
pub const KIND_GET: u8 = 3;
pub const KIND_DATA: u8 = 4;
pub const KIND_MISSING: u8 = 5;
pub const KIND_DONE: u8 = 6;
pub const KIND_REPORT: u8 = 7;
pub const KIND_ERROR: u8 = 8;
pub const KIND_PING: u8 = 9;

/// Longest single Noise frame on the wire.
const MAX_FRAME: usize = 65_535;
const CHUNK: usize = 60_000;
/// How long a read or write may wait before the connection is given up.
pub const IO_TIMEOUT: Duration = Duration::from_secs(30);
/// How often a busy side says it is still there.
pub const KEEPALIVE: Duration = Duration::from_secs(5);

pub fn write_clear(s: &mut TcpStream, data: &[u8]) -> io::Result<()> {
    let len = u32::try_from(data.len()).map_err(|_| io::Error::other("message too long"))?;
    s.write_all(&len.to_be_bytes())?;
    s.write_all(data)?;
    s.flush()
}

pub fn read_clear(s: &mut TcpStream, max: usize) -> io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len)?;
    let n = u32::from_be_bytes(len) as usize;
    if n > max {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too large",
        ));
    }
    let mut buf = vec![0u8; n];
    s.read_exact(&mut buf)?;
    Ok(buf)
}

pub fn configure(stream: &TcpStream, timeout: Duration) -> io::Result<()> {
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    stream.set_nodelay(true)
}

/// An encrypted connection after the handshake.
pub struct Channel {
    stream: TcpStream,
    noise: snow::TransportState,
}

impl Channel {
    pub fn new(stream: TcpStream, noise: snow::TransportState) -> Channel {
        Channel { stream, noise }
    }

    pub fn send(&mut self, kind: u8, payload: &[u8]) -> io::Result<()> {
        let mut msg = Vec::with_capacity(payload.len() + 1);
        msg.push(kind);
        msg.extend_from_slice(payload);
        let parts: Vec<&[u8]> = msg.chunks(CHUNK).collect();
        let last = parts.len() - 1;
        for (i, part) in parts.iter().enumerate() {
            let mut plain = Vec::with_capacity(part.len() + 1);
            plain.push(if i < last { 1 } else { 0 });
            plain.extend_from_slice(part);
            let mut out = vec![0u8; plain.len() + 64];
            let n = self
                .noise
                .write_message(&plain, &mut out)
                .map_err(noise_io)?;
            write_clear(&mut self.stream, &out[..n])?;
        }
        Ok(())
    }

    /// Reads one whole message. Refuses one longer than `max` bytes.
    pub fn recv(&mut self, max: usize) -> io::Result<(u8, Vec<u8>)> {
        let mut msg: Vec<u8> = Vec::new();
        loop {
            let frame = read_clear(&mut self.stream, MAX_FRAME)?;
            let mut plain = vec![0u8; frame.len()];
            let n = self
                .noise
                .read_message(&frame, &mut plain)
                .map_err(noise_io)?;
            if n == 0 || plain[0] > 1 {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "bad frame"));
            }
            if msg.len() + n > max + 1 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "message too large",
                ));
            }
            msg.extend_from_slice(&plain[1..n]);
            if plain[0] == 0 {
                break;
            }
        }
        if msg.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "empty message"));
        }
        let kind = msg[0];
        msg.drain(..1);
        Ok((kind, msg))
    }
}

fn noise_io(e: snow::Error) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("encryption check failed: {e}"),
    )
}

pub type Shared = Arc<Mutex<Channel>>;

pub fn lock(c: &Shared) -> MutexGuard<'_, Channel> {
    c.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `f` while a side is busy (applying a sync), sending a keepalive every few
/// seconds so the other side does not give up.
pub fn busy<T>(chan: &Shared, f: impl FnOnce() -> T) -> T {
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (flag, c) = (stop.clone(), chan.clone());
    let handle = std::thread::spawn(move || {
        let mut last = Instant::now();
        while !flag.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
            if last.elapsed() >= KEEPALIVE {
                last = Instant::now();
                let _ = lock(&c).send(KIND_PING, &[]);
            }
        }
    });
    let out = f();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = handle.join();
    out
}
