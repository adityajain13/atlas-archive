//! Reads how far the person got in each archive book, from the Kobo's own database.
//! The device's database is copied first, and the copy is opened read-only, so the
//! Kobo is never written or locked by this.

use crate::{Error, Result};
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Where the archive's books sit in the Kobo's content table. The path is the one the
/// device stores, so it is looked for after percent-decoding.
const MARKER: &str = "/Fanfiction Archive/";
/// ContentType the Kobo uses for books.
const BOOK_CONTENT_TYPE: i64 = 6;
/// ReadStatus the Kobo uses for a finished book.
const FINISHED: i64 = 2;

/// Reading progress for one archive book on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KoboRead {
    /// The file name inside the archive folder.
    pub file: String,
    pub percent: u8,
    pub finished: bool,
    pub last_read: Option<String>,
}

/// Reads the reading progress of the archive's books on the Kobo at `root`.
/// A missing database or table gives an empty list.
pub fn reading_state(root: &Path) -> Result<Vec<KoboRead>> {
    let db = root.join(".kobo").join("KoboReader.sqlite");
    if !db.is_file() {
        return Ok(Vec::new());
    }
    let copy = TempCopy::new().map_err(db_error)?;
    let target = copy.dir.join("KoboReader.sqlite");
    fs::copy(&db, &target).map_err(db_error)?;
    for suffix in ["-wal", "-shm"] {
        let src = PathBuf::from(format!("{}{suffix}", db.display()));
        if src.is_file() {
            fs::copy(&src, copy.dir.join(format!("KoboReader.sqlite{suffix}")))
                .map_err(db_error)?;
        }
    }

    let conn = Connection::open_with_flags(
        &target,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(db_error)?;
    let sql = format!(
        "SELECT ContentID, ReadStatus, ___PercentRead, DateLastRead FROM content \
         WHERE ContentType = {BOOK_CONTENT_TYPE} AND (ContentID LIKE '%/Fanfiction%20Archive/%' \
         OR ContentID LIKE '%/Fanfiction Archive/%')"
    );
    let mut stmt = match conn.prepare(&sql) {
        Ok(stmt) => stmt,
        Err(e) if missing_schema(&e) => return Ok(Vec::new()),
        Err(e) => return Err(db_error(e)),
    };
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Value>(0)?,
                row.get::<_, Value>(1)?,
                row.get::<_, Value>(2)?,
                row.get::<_, Value>(3)?,
            ))
        })
        .map_err(db_error)?;

    let mut out = Vec::new();
    for row in rows {
        let (id, status, percent, last) = row.map_err(db_error)?;
        let Value::Text(id) = id else { continue };
        let decoded = archive_core::markup::percent_decode(&id);
        let Some((_, file)) = decoded.split_once(MARKER) else {
            continue;
        };
        let finished = as_int(&status) == Some(FINISHED);
        let percent = as_int(&percent).unwrap_or(0).clamp(0, 100) as u8;
        let last_read = match last {
            Value::Text(s) if !s.is_empty() => Some(s),
            _ => None,
        };
        out.push(KoboRead {
            file: file.to_string(),
            percent,
            finished,
            last_read,
        });
    }
    Ok(out)
}

fn as_int(v: &Value) -> Option<i64> {
    match v {
        Value::Integer(i) => Some(*i),
        Value::Real(f) => Some(*f as i64),
        Value::Text(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn missing_schema(e: &rusqlite::Error) -> bool {
    let msg = e.to_string();
    msg.contains("no such table") || msg.contains("no such column")
}

fn db_error(e: impl std::fmt::Display) -> Error {
    Error::Database(format!("The Kobo's reading record could not be read: {e}."))
}

/// A folder under the system temp folder, removed when dropped.
struct TempCopy {
    dir: PathBuf,
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

impl TempCopy {
    fn new() -> std::io::Result<TempCopy> {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("archive-kobo-read-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir)?;
        Ok(TempCopy { dir })
    }
}

impl Drop for TempCopy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}
