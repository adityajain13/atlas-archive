//! The paired devices and their keys, in one file in the app's data folder. On Unix the
//! file is owner-only (0600). Writes go through a temp file and a rename.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Serialises every read and write of the file within this process.
static FILE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SyncResult {
    pub fics_in: usize,
    pub fics_out: usize,
    pub changes_in: usize,
    pub changes_out: usize,
    /// Books whose reading spot or bookmarks came in. Not in the counts above; the page
    /// is asked to refresh when it is above zero.
    #[serde(default)]
    pub quiet: usize,
}

/// A paired device as the app shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerInfo {
    pub id: String,
    pub name: String,
    pub last_sync: Option<String>,
    pub last_result: Option<SyncResult>,
    /// Not known yet; the phone does not check reachability without a sync.
    pub reachable: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredPeer {
    pub id: String,
    pub name: String,
    pub key: String,
    #[serde(default)]
    pub last_address: Option<String>,
    #[serde(default)]
    pub last_sync: Option<String>,
    #[serde(default)]
    pub last_result: Option<SyncResult>,
}

impl StoredPeer {
    pub fn info(&self) -> PeerInfo {
        PeerInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            last_sync: self.last_sync.clone(),
            last_result: self.last_result.clone(),
            reachable: None,
        }
    }

    /// The 32 byte key, or `None` when the stored text is not one.
    pub fn key_bytes(&self) -> Option<[u8; 32]> {
        let v = hex_decode(&self.key)?;
        v.try_into().ok()
    }
}

pub fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("sync-peers.json")
}

pub fn load(data_dir: &Path) -> Vec<StoredPeer> {
    let _g = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    read(data_dir)
}

fn read(data_dir: &Path) -> Vec<StoredPeer> {
    std::fs::read(file(data_dir))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Changes the list under the file lock: `f` gets the peers and may edit them.
pub fn update<T>(data_dir: &Path, f: impl FnOnce(&mut Vec<StoredPeer>) -> T) -> Result<T, String> {
    let _g = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut peers = read(data_dir);
    let out = f(&mut peers);
    write(data_dir, &peers).map_err(|e| format!("The paired devices could not be saved: {e}"))?;
    Ok(out)
}

fn write(data_dir: &Path, peers: &[StoredPeer]) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let dest = file(data_dir);
    let tmp = data_dir.join(format!(".sync-peers.tmp-{}", std::process::id()));
    let bytes = serde_json::to_vec_pretty(peers).map_err(std::io::Error::other)?;
    {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, &dest)
}

pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}
