//! Stamps and meta: when each synced field was last changed by a person (unix
//! milliseconds, 0 = never), the device's id and name, and random ids.

use crate::error::{Error, Result};
use rusqlite::{params, Connection, OptionalExtension};

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A stamp for a change made here. Always later than the last one issued here, so two
/// changes on this device never tie.
pub fn next(conn: &Connection) -> Result<i64> {
    let last = get_meta(conn, "last_stamp")?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    let at = now_ms().max(last + 1);
    set_meta(conn, "last_stamp", &at.to_string())?;
    Ok(at)
}

pub fn set(conn: &Connection, fic_id: i64, field: &str, at: i64) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO stamps (fic_id, field, at) VALUES (?1, ?2, ?3)",
        params![fic_id, field, at],
    )?;
    Ok(())
}

pub fn clear(conn: &Connection, fic_id: i64, field: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM stamps WHERE fic_id = ?1 AND field = ?2",
        params![fic_id, field],
    )?;
    Ok(())
}

/// The stamp of one field of one book; 0 when a person has never changed it.
pub fn get(conn: &Connection, fic_id: i64, field: &str) -> Result<i64> {
    Ok(conn
        .query_row(
            "SELECT at FROM stamps WHERE fic_id = ?1 AND field = ?2",
            params![fic_id, field],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0))
}

pub fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
            r.get(0)
        })
        .optional()?)
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(())
}

/// 128 random bits as 32 lowercase hex characters.
pub fn random_hex() -> Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| Error::Io(format!("no random numbers: {e}")))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Milliseconds since the Unix epoch for an RFC 3339 UTC time such as
/// `2026-12-25T22:19:00Z` (fractions are ignored). `None` for anything else.
pub fn parse_rfc3339_ms(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let num = |a: usize, z: usize| -> Option<i64> { s.get(a..z)?.parse::<i64>().ok() };
    let (y, m, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hh, mm, ss) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm), the inverse of files::format_unix.
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + hh * 3600 + mm * 60 + ss) * 1000)
}
