//! Sync between the PC and the phone on the same Wi-Fi. The PC listens, the phone
//! connects. Nothing leaves the local network: no cloud and no relay.
//!
//! Layout: `addr` (which addresses are allowed), `wire` (framing and the encrypted
//! channel), `pairing` (SPAKE2 with the 6 digit code), `discovery` (UDP), `peers`
//! (the paired devices' keys, owner-only file), `session` (the steps both sides
//! run), `server` (the PC) and `client` (the phone).

mod addr;
mod client;
mod discovery;
mod pairing;
mod peers;
mod server;
mod session;
mod wire;

use serde::{Deserialize, Serialize};

pub use addr::{is_private, parse_address};
pub use client::{find_pcs, pair, sync_peer, ClientConfig, SyncSummary, NOT_FOUND};
pub use discovery::Found;
pub use peers::{PeerInfo, SyncResult};
pub use server::{Event, Server, ServerConfig};
pub use session::VERSION as PROTOCOL_VERSION;

/// TCP port the PC listens on.
pub const PORT: u16 = 47855;
/// UDP port for finding PCs.
pub const DISCOVERY_PORT: u16 = 47856;

/// What the PC shows while a pairing code is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingInfo {
    pub code: String,
    pub expires_in: u32,
    pub addresses: Vec<String>,
}

/// The paired devices in `data_dir`, for showing in the app.
pub fn peers(data_dir: &std::path::Path) -> Vec<PeerInfo> {
    peers::load(data_dir)
        .iter()
        .map(peers::StoredPeer::info)
        .collect()
}

/// Removes a paired device from `data_dir`. Its key is no longer accepted after this.
pub fn forget(data_dir: &std::path::Path, peer_id: &str) -> Result<(), String> {
    peers::update(data_dir, |list| list.retain(|p| p.id != peer_id))
}
