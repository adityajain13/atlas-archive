//! What the Kobo sync needs from the library, and how a device's reading state is
//! written back. Kept here so the phone build does not need the Kobo crate.

use crate::error::Result;
use crate::stamp;
use crate::store;
use crate::types::{LiveBook, ReadingStatus};
use crate::Library;
use rusqlite::params;

/// Order of reading states: a book only moves forward from a device.
fn rank(s: ReadingStatus) -> u8 {
    match s {
        ReadingStatus::ToRead => 0,
        ReadingStatus::Reading => 1,
        ReadingStatus::Read => 2,
    }
}

impl Library {
    /// Every book that is not removed, with what a device copy needs.
    pub fn live_books(&self) -> Result<Vec<LiveBook>> {
        // id, uid, title, author, cover version, current original, text version.
        type Row = (i64, String, String, String, String, Option<String>, String);
        let rows: Vec<Row> = {
            let conn = self.conn();
            let mut stmt = conn.prepare(
                "SELECT f.id, f.uid, f.title, f.author, f.cover_version, o.sha256, f.text_version
                 FROM fics f LEFT JOIN originals o ON o.fic_id = f.id AND o.current = 1
                 WHERE f.removed = 0 ORDER BY f.id",
            )?;
            let mapped = stmt.query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })?;
            let mut out = Vec::new();
            for r in mapped {
                out.push(r?);
            }
            out
        };
        let mut books = Vec::with_capacity(rows.len());
        for (fic_id, uid, title, author, cover_version, sha, text_version) in rows {
            let fandoms = {
                let conn = self.conn();
                store::fandoms_of(&conn, fic_id)?
                    .into_iter()
                    .map(|f| f.name)
                    .collect()
            };
            // The text version is added only when typo fixes or edits change the text, so a
            // book with none keeps the version it had before.
            let mut version = format!("{}-{}", sha.unwrap_or_default(), cover_version);
            if !text_version.is_empty() {
                version.push('-');
                version.push_str(&text_version);
            }
            books.push(LiveBook {
                fic_id,
                uid,
                title,
                author,
                fandoms,
                clean: self.layout.clean(fic_id),
                version,
            });
        }
        Ok(books)
    }

    /// Applies what a device says about one book. `finished` moves it to Read and
    /// `started` moves To read to Reading. A state never goes back, and a device report
    /// older than the person's last change to the status is ignored. `last_read` is the
    /// time the device recorded (RFC 3339); without it the report counts as now.
    /// Returns true when the status changed.
    pub fn apply_device_reading(
        &self,
        fic_id: i64,
        finished: bool,
        started: bool,
        last_read: Option<&str>,
    ) -> Result<bool> {
        let target = if finished {
            ReadingStatus::Read
        } else if started {
            ReadingStatus::Reading
        } else {
            return Ok(false);
        };
        let at = last_read
            .and_then(stamp::parse_rfc3339_ms)
            .unwrap_or_else(stamp::now_ms);
        let mut conn = self.conn();
        let row = store::fic(&conn, fic_id)?.ok_or(crate::error::Error::NoFic(fic_id))?;
        let current = row.reading_status;
        if rank(target) <= rank(current) {
            return Ok(false);
        }
        if stamp::get(&conn, fic_id, "reading_status")? >= at {
            return Ok(false);
        }
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE fics SET reading_status = ?2 WHERE id = ?1",
            params![fic_id, target.as_str()],
        )?;
        stamp::set(&tx, fic_id, "reading_status", at)?;
        tx.commit()?;
        Ok(true)
    }
}
