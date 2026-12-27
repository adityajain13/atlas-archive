//! Pairing: SPAKE2 with the 6 digit code, bound to both device ids. Each side proves it
//! has the same key with a MAC before anything else is trusted. The key is then
//! expanded with HKDF-SHA256 into a 32 byte peer key, which later sessions use.

use crate::peers::hex_decode;
use hmac::digest::KeyInit;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};

pub const CODE_LEN: usize = 6;
/// Wrong codes allowed before the code stops working.
pub const MAX_TRIES: u32 = 5;

/// One pairing message. Only the fields a step needs are set.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PairMsg {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub msg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl PairMsg {
    pub fn error(text: &str) -> PairMsg {
        PairMsg {
            error: Some(text.to_string()),
            ..Default::default()
        }
    }
}

/// The key that both sides agree on, expanded. `confirm` checks the code; `peer` is kept.
pub struct Keys {
    pub confirm: [u8; 32],
    pub peer: [u8; 32],
}

pub fn expand(shared: &[u8]) -> Keys {
    let hk = hkdf::Hkdf::<Sha256>::new(Some(b"fanfiction-archive pairing v1"), shared);
    let mut confirm = [0u8; 32];
    let mut peer = [0u8; 32];
    hk.expand(b"confirm", &mut confirm)
        .expect("32 bytes is a valid length");
    hk.expand(b"peer key", &mut peer)
        .expect("32 bytes is a valid length");
    Keys { confirm, peer }
}

/// The MAC for one side. `who` is "phone" or "pc", so the two MACs differ.
pub fn mac(
    confirm: &[u8; 32],
    who: &str,
    phone_id: &str,
    pc_id: &str,
    m_phone: &[u8],
    m_pc: &[u8],
) -> Vec<u8> {
    let mut h = <Hmac<Sha256> as KeyInit>::new_from_slice(confirm).expect("any key length works");
    for part in [
        who.as_bytes(),
        phone_id.as_bytes(),
        pc_id.as_bytes(),
        m_phone,
        m_pc,
    ] {
        h.update(&(part.len() as u64).to_be_bytes());
        h.update(part);
    }
    h.finalize().into_bytes().to_vec()
}

pub fn verify(
    confirm: &[u8; 32],
    who: &str,
    phone_id: &str,
    pc_id: &str,
    m_phone: &[u8],
    m_pc: &[u8],
    given: &str,
) -> bool {
    let Some(given) = hex_decode(given) else {
        return false;
    };
    let mut h = <Hmac<Sha256> as KeyInit>::new_from_slice(confirm).expect("any key length works");
    for part in [
        who.as_bytes(),
        phone_id.as_bytes(),
        pc_id.as_bytes(),
        m_phone,
        m_pc,
    ] {
        h.update(&(part.len() as u64).to_be_bytes());
        h.update(part);
    }
    h.verify_slice(&given).is_ok()
}

/// A random 6 digit code from the system's random numbers, without modulo bias.
pub fn random_code() -> Result<String, String> {
    loop {
        let mut b = [0u8; 4];
        getrandom::fill(&mut b).map_err(|e| format!("no random numbers: {e}"))?;
        let n = u32::from_be_bytes(b);
        let limit = u32::MAX - (u32::MAX % 1_000_000);
        if n < limit {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

/// The PC's half of the SPAKE2 step: its state and the message to send.
pub fn start_pc(
    code: &str,
    phone_id: &str,
    pc_id: &str,
) -> (spake2::Spake2<Ed25519Group>, Vec<u8>) {
    Spake2::<Ed25519Group>::start_b(
        &Password::new(code.as_bytes()),
        &Identity::new(phone_id.as_bytes()),
        &Identity::new(pc_id.as_bytes()),
    )
}

/// The phone's half of the SPAKE2 step.
pub fn start_phone(
    code: &str,
    phone_id: &str,
    pc_id: &str,
) -> (spake2::Spake2<Ed25519Group>, Vec<u8>) {
    Spake2::<Ed25519Group>::start_a(
        &Password::new(code.as_bytes()),
        &Identity::new(phone_id.as_bytes()),
        &Identity::new(pc_id.as_bytes()),
    )
}

pub fn is_code_shape(code: &str) -> bool {
    code.len() == CODE_LEN && code.bytes().all(|b| b.is_ascii_digit())
}
