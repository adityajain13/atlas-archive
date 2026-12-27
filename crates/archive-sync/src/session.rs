//! The steps of one sync, run after the encrypted channel is up. The phone sends its
//! hello and state first; the PC answers. Each side then merges the other's state.
//! Originals are asked for one at a time while the other side serves them.
//!
//! Order: hello, state, the phone merges (asking the PC for originals), the phone says
//! done and serves, the PC merges (asking the phone), the PC says done, then both send
//! their report.

use crate::wire::{
    busy, lock, Shared, KIND_DATA, KIND_DONE, KIND_ERROR, KIND_GET, KIND_HELLO, KIND_MISSING,
    KIND_PING, KIND_REPORT, KIND_STATE,
};
use archive_library::{ApplyReport, Library, LibraryState};
use serde::{Deserialize, Serialize};

/// Bumped when a message changes in a way an older app cannot read.
pub const VERSION: u8 = 1;
pub const UPDATE_MESSAGE: &str = "Update Fanfiction Archive on both devices.";
const MAX_CONTROL: usize = 64 * 1024;
const MAX_STATE: usize = 64 * 1024 * 1024;
/// A received original larger than this is refused (the library checks again on arrival).
const MAX_ORIGINAL: usize = 64 * 1024 * 1024;
const LOST: &str = "The connection to the other device was lost. Try again.";

#[derive(Debug, Serialize, Deserialize)]
pub struct Hello {
    pub version: u8,
    pub device_id: String,
    pub device_name: String,
}

pub struct Summary {
    pub peer_name: String,
    /// What this side did with the other side's books.
    pub mine: ApplyReport,
    /// What the other side did with ours, as it reported.
    pub theirs: ApplyReport,
}

fn json<T: Serialize>(v: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec(v).map_err(|_| LOST.to_string())
}

fn parse<T: for<'a> Deserialize<'a>>(bytes: &[u8]) -> Result<T, String> {
    serde_json::from_slice(bytes)
        .map_err(|_| "The other device sent something this app could not read.".to_string())
}

pub fn send(chan: &Shared, kind: u8, payload: &[u8]) -> Result<(), String> {
    lock(chan).send(kind, payload).map_err(|_| LOST.to_string())
}

/// Reads the next message of one of the wanted kinds. Keepalives are skipped; an error
/// from the other side is returned as its text.
pub fn recv(chan: &Shared, want: &[u8], max: usize) -> Result<(u8, Vec<u8>), String> {
    loop {
        let (kind, payload) = lock(chan).recv(max).map_err(|_| LOST.to_string())?;
        if kind == KIND_PING {
            continue;
        }
        if kind == KIND_ERROR {
            return Err(String::from_utf8_lossy(&payload).into_owned());
        }
        if want.contains(&kind) {
            return Ok((kind, payload));
        }
        return Err("The other device sent something unexpected.".to_string());
    }
}

/// Answers the other side's requests for originals until it says done.
fn serve_until_done(chan: &Shared, library: &Library) -> Result<(), String> {
    loop {
        let (kind, payload) = recv(chan, &[KIND_GET, KIND_DONE], MAX_CONTROL)?;
        if kind == KIND_DONE {
            return Ok(());
        }
        let sha = String::from_utf8_lossy(&payload).into_owned();
        match library.original_bytes(&sha) {
            Some(bytes) => send(chan, KIND_DATA, &bytes)?,
            None => send(chan, KIND_MISSING, &[])?,
        }
    }
}

/// Asks the other side for one original. `None` when it does not have it or the
/// connection is gone; the book that needs it is then skipped and tried next time.
fn fetch(chan: &Shared, sha: &str) -> Option<Vec<u8>> {
    send(chan, KIND_GET, sha.as_bytes()).ok()?;
    match recv(chan, &[KIND_DATA, KIND_MISSING], MAX_ORIGINAL).ok()? {
        (KIND_DATA, bytes) => Some(bytes),
        _ => None,
    }
}

fn hello(library: &Library) -> Result<Hello, String> {
    Ok(Hello {
        version: VERSION,
        device_id: library.device_id().map_err(|e| e.to_string())?,
        device_name: library.device_name().map_err(|e| e.to_string())?,
    })
}

fn merge(
    chan: &Shared,
    library: &Library,
    theirs: &LibraryState,
    progress: &dyn Fn(usize, usize),
) -> Result<ApplyReport, String> {
    let result = busy(chan, || {
        library.apply_with(theirs, &mut |sha: &str| fetch(chan, sha), progress)
    });
    match result {
        Ok(report) => Ok(report),
        Err(e) => {
            let text = e.to_string();
            let _ = send(chan, KIND_ERROR, text.as_bytes());
            Err(text)
        }
    }
}

/// The phone's side, after the encrypted channel is up.
pub fn run_phone(
    chan: &Shared,
    library: &Library,
    version: u8,
    progress: &dyn Fn(usize, usize),
) -> Result<Summary, String> {
    let mut me = hello(library)?;
    me.version = version;
    send(chan, KIND_HELLO, &json(&me)?)?;
    let (_, p) = recv(chan, &[KIND_HELLO], MAX_CONTROL)?;
    let pc: Hello = parse(&p)?;
    if pc.version != VERSION || version != VERSION {
        return Err(UPDATE_MESSAGE.to_string());
    }

    send(
        chan,
        KIND_STATE,
        &json(&library.export_state().map_err(|e| e.to_string())?)?,
    )?;
    let (_, p) = recv(chan, &[KIND_STATE], MAX_STATE)?;
    let theirs: LibraryState = parse(&p)?;

    let mine = merge(chan, library, &theirs, progress)?;
    send(chan, KIND_DONE, &[])?;
    serve_until_done(chan, library)?;

    send(chan, KIND_REPORT, &json(&mine)?)?;
    let (_, p) = recv(chan, &[KIND_REPORT], MAX_CONTROL)?;
    let theirs_report: ApplyReport = parse(&p)?;
    Ok(Summary {
        peer_name: theirs.device_name,
        mine,
        theirs: theirs_report,
    })
}

/// The PC's side, after the encrypted channel is up.
pub fn run_pc(
    chan: &Shared,
    library: &Library,
    progress: &dyn Fn(usize, usize),
) -> Result<Summary, String> {
    let (_, p) = recv(chan, &[KIND_HELLO], MAX_CONTROL)?;
    let phone: Hello = parse(&p)?;
    if phone.version != VERSION {
        let _ = send(chan, KIND_ERROR, UPDATE_MESSAGE.as_bytes());
        return Err(UPDATE_MESSAGE.to_string());
    }
    send(chan, KIND_HELLO, &json(&hello(library)?)?)?;

    let (_, p) = recv(chan, &[KIND_STATE], MAX_STATE)?;
    let theirs: LibraryState = parse(&p)?;
    send(
        chan,
        KIND_STATE,
        &json(&library.export_state().map_err(|e| e.to_string())?)?,
    )?;

    serve_until_done(chan, library)?;
    let mine = merge(chan, library, &theirs, progress)?;
    send(chan, KIND_DONE, &[])?;

    send(chan, KIND_REPORT, &json(&mine)?)?;
    let (_, p) = recv(chan, &[KIND_REPORT], MAX_CONTROL)?;
    let theirs_report: ApplyReport = parse(&p)?;
    Ok(Summary {
        peer_name: theirs.device_name,
        mine,
        theirs: theirs_report,
    })
}
