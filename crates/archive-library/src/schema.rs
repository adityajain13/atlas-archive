//! Database schema and migrations, tracked by `PRAGMA user_version`.

use crate::error::Result;
use crate::stamp;
use rusqlite::{params, Connection};

/// Version 1: the library as it was before sync. Never edit this text.
const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE fics (
    id INTEGER PRIMARY KEY,
    site TEXT NOT NULL,
    site_number TEXT,
    seed TEXT NOT NULL,
    title TEXT NOT NULL,
    author TEXT NOT NULL,
    pairing TEXT,
    words INTEGER NOT NULL DEFAULT 0,
    chapters INTEGER NOT NULL DEFAULT 0,
    reading_status TEXT NOT NULL DEFAULT 'to_read',
    fic_status TEXT NOT NULL DEFAULT 'unknown',
    summary TEXT,
    source_url TEXT,
    rating TEXT,
    language TEXT,
    characters TEXT NOT NULL DEFAULT '[]',
    tags TEXT NOT NULL DEFAULT '[]',
    published TEXT,
    updated TEXT,
    added_at TEXT NOT NULL,
    removed INTEGER NOT NULL DEFAULT 0,
    cover_version TEXT NOT NULL DEFAULT '',
    review_count INTEGER NOT NULL DEFAULT 0,
    cut_count INTEGER NOT NULL DEFAULT 0,
    translation_count INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX fics_site_number ON fics(site, site_number);

CREATE TABLE fandoms (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    colour TEXT NOT NULL,
    colour_set_by_user INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE fic_fandoms (
    fic_id INTEGER NOT NULL REFERENCES fics(id) ON DELETE CASCADE,
    fandom_id INTEGER NOT NULL REFERENCES fandoms(id),
    position INTEGER NOT NULL,
    PRIMARY KEY (fic_id, position)
);
CREATE INDEX fic_fandoms_fandom ON fic_fandoms(fandom_id);

CREATE TABLE originals (
    id INTEGER PRIMARY KEY,
    fic_id INTEGER NOT NULL REFERENCES fics(id) ON DELETE CASCADE,
    sha256 TEXT NOT NULL UNIQUE,
    added_at TEXT NOT NULL,
    current INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX originals_fic ON originals(fic_id);

CREATE TABLE answers (
    id INTEGER PRIMARY KEY,
    fic_id INTEGER NOT NULL REFERENCES fics(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    decision TEXT NOT NULL,
    at TEXT NOT NULL,
    batch INTEGER NOT NULL
);
CREATE INDEX answers_fic_key ON answers(fic_id, key);
CREATE INDEX answers_batch ON answers(batch);

CREATE TABLE reports (
    fic_id INTEGER PRIMARY KEY REFERENCES fics(id) ON DELETE CASCADE,
    json TEXT NOT NULL
);

CREATE TABLE edits (
    fic_id INTEGER NOT NULL REFERENCES fics(id) ON DELETE CASCADE,
    field TEXT NOT NULL,
    PRIMARY KEY (fic_id, field)
);

CREATE TABLE pending_copies (
    token TEXT PRIMARY KEY,
    fic_id INTEGER NOT NULL REFERENCES fics(id) ON DELETE CASCADE,
    sha256 TEXT NOT NULL
);
"#];

/// Version 2: sync. Only adds things; nothing existing is changed in meaning.
const V2_SQL: &str = r#"
ALTER TABLE fics ADD COLUMN uid TEXT;
ALTER TABLE fandoms ADD COLUMN stamp INTEGER NOT NULL DEFAULT 0;
ALTER TABLE answers ADD COLUMN at_ms INTEGER NOT NULL DEFAULT 0;

CREATE TABLE stamps (
    fic_id INTEGER NOT NULL REFERENCES fics(id) ON DELETE CASCADE,
    field TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (fic_id, field)
);

CREATE TABLE asks (
    fic_id INTEGER PRIMARY KEY REFERENCES fics(id) ON DELETE CASCADE,
    from_name TEXT NOT NULL,
    removed_at INTEGER NOT NULL
);

CREATE TABLE kept_removals (
    fic_uid TEXT PRIMARY KEY,
    removed_at INTEGER NOT NULL
);

CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

/// Version 3: the reader. Only adds tables. A spot is one row per book, the newest one
/// wins. Bookmarks keep removed rows so a removal reaches the other devices.
const V3_SQL: &str = r#"
CREATE TABLE spots (
    fic_id INTEGER PRIMARY KEY REFERENCES fics(id) ON DELETE CASCADE,
    chapter INTEGER NOT NULL,
    block INTEGER NOT NULL,
    char INTEGER NOT NULL,
    text TEXT NOT NULL,
    progress REAL NOT NULL,
    at INTEGER NOT NULL,
    device TEXT
);

CREATE TABLE bookmarks (
    id TEXT PRIMARY KEY,
    fic_id INTEGER NOT NULL REFERENCES fics(id) ON DELETE CASCADE,
    chapter INTEGER NOT NULL,
    block INTEGER NOT NULL,
    char INTEGER NOT NULL,
    text TEXT NOT NULL,
    note TEXT,
    created_at TEXT NOT NULL,
    at INTEGER NOT NULL,
    removed INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX bookmarks_fic ON bookmarks(fic_id);

CREATE TABLE opened (
    fic_id INTEGER PRIMARY KEY REFERENCES fics(id) ON DELETE CASCADE
);

-- Fics still to get: from pasted or shared links (from_kind 'link') and from PDFs
-- (from_kind 'pdf'). `pdf` is the copy's file name in the pdfs folder. `position` orders
-- the PDFs; links are listed before them.
CREATE TABLE wanted (
    key TEXT PRIMARY KEY,
    url TEXT,
    site TEXT,
    title TEXT NOT NULL,
    from_kind TEXT NOT NULL,
    state TEXT NOT NULL,
    reason TEXT,
    pdf TEXT,
    position INTEGER NOT NULL,
    added_at TEXT NOT NULL
);

-- Books that were made from a PDF. A normal copy that arrives later replaces them.
CREATE TABLE pdf_sources (
    fic_id INTEGER PRIMARY KEY REFERENCES fics(id) ON DELETE CASCADE
);

-- Keeping fics current. One row per book that has been looked at. `declined` holds the
-- hash of a newer copy the person said to keep out, so it is not asked again.
CREATE TABLE checks (
    fic_id INTEGER PRIMARY KEY REFERENCES fics(id) ON DELETE CASCADE,
    checked_at INTEGER NOT NULL DEFAULT 0,
    tries INTEGER NOT NULL DEFAULT 0,
    new_chapters INTEGER NOT NULL DEFAULT 0,
    gone INTEGER NOT NULL DEFAULT 0,
    last_added_at INTEGER NOT NULL DEFAULT 0,
    declined TEXT
);
"#;

/// Version 4: typo fixes and the reader's word edits. Only adds things. `made_at` is the
/// order the edits are applied in; `at` is the sync stamp of the last change to a row.
const V4_SQL: &str = r#"
CREATE TABLE text_edits (
    id TEXT PRIMARY KEY,
    fic_id INTEGER NOT NULL REFERENCES fics(id) ON DELETE CASCADE,
    everywhere INTEGER NOT NULL,
    chapter INTEGER NOT NULL,
    nth INTEGER NOT NULL,
    old TEXT NOT NULL,
    new TEXT NOT NULL,
    made_at INTEGER NOT NULL,
    at INTEGER NOT NULL,
    removed INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX text_edits_fic ON text_edits(fic_id);

ALTER TABLE fics ADD COLUMN typos_unsure INTEGER NOT NULL DEFAULT 0;
ALTER TABLE fics ADD COLUMN typos_new INTEGER NOT NULL DEFAULT 0;
-- The typo rules version this book was last built with; older books are built again.
ALTER TABLE fics ADD COLUMN typo_rules INTEGER NOT NULL DEFAULT 0;
-- Changes when the applied fixes or edits change, so devices copy the book again.
ALTER TABLE fics ADD COLUMN text_version TEXT NOT NULL DEFAULT '';
"#;

/// Version 5: fandoms merged into one. Only adds a table. The books keep the fandom names
/// they came with; a merge only changes what is shown, so it can be taken apart. A row with
/// an empty `into_name` is a merge that was taken apart, kept so that other devices hear of it.
const V5_SQL: &str = r#"
CREATE TABLE fandom_merges (
    name TEXT PRIMARY KEY COLLATE NOCASE,
    into_name TEXT NOT NULL,
    at INTEGER NOT NULL
);
"#;

/// Version 6: books deleted for good. A row keeps what a sync needs to know the book again on
/// another device, as a removed book, so that it does not come back from there. It also keeps
/// the old id, which no new book gets.
const V6_SQL: &str = r#"
CREATE TABLE deleted (
    fic_id INTEGER PRIMARY KEY,
    state TEXT NOT NULL
);
"#;

/// Version 7: where a book was found after its own site lost it. When the fic behind `key`
/// (`ao3-123`) arrives, it is another copy of that book and not a new one.
const V7_SQL: &str = r#"
CREATE TABLE moves (
    key TEXT PRIMARY KEY,
    fic_id INTEGER NOT NULL REFERENCES fics(id) ON DELETE CASCADE
);
"#;

/// Version 8: what stood around a text deleted in the reader, as JSON. The answers file has it,
/// so that the note rules can learn from what they missed.
const V8_SQL: &str = r#"
ALTER TABLE text_edits ADD COLUMN context TEXT;
"#;

/// The version this app writes.
pub const VERSION: i64 = 9;

/// Version 9: the person's own shelves and the series of a book, each a JSON list.
const V9_SQL: &str = r#"
ALTER TABLE fics ADD COLUMN shelves TEXT NOT NULL DEFAULT '[]';
ALTER TABLE fics ADD COLUMN series TEXT NOT NULL DEFAULT '[]';
ALTER TABLE wanted ADD COLUMN as_read INTEGER NOT NULL DEFAULT 0;
-- Books from AO3 can name their series in the page that came with them, so they are read again.
UPDATE fics SET typo_rules = 0 WHERE site = 'ao3';
"#;

/// Fills what version 2 needs from the rows already here. Runs in the same transaction
/// as `V2_SQL`, so a failure leaves the library exactly as it was.
fn migrate_v2_rows(conn: &Connection) -> Result<()> {
    // Every book gets a random id that other devices use to recognise it.
    let ids: Vec<i64> = {
        let mut stmt = conn.prepare("SELECT id FROM fics ORDER BY id")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for id in ids {
        conn.execute(
            "UPDATE fics SET uid = ?2 WHERE id = ?1",
            params![id, stamp::random_hex()?],
        )?;
    }
    conn.execute_batch("CREATE UNIQUE INDEX fics_uid ON fics(uid);")?;

    // Old answers: their time in ms, kept in their original order for each key.
    let answers: Vec<(i64, i64, String, String)> = {
        let mut stmt = conn.prepare("SELECT id, fic_id, key, at FROM answers ORDER BY id")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let mut last: std::collections::HashMap<(i64, String), i64> = Default::default();
    for (id, fic, key, at) in answers {
        let parsed = stamp::parse_rfc3339_ms(&at).unwrap_or(1);
        let prev = last.get(&(fic, key.clone())).copied().unwrap_or(0);
        let ms = parsed.max(prev + 1);
        last.insert((fic, key), ms);
        conn.execute(
            "UPDATE answers SET at_ms = ?2 WHERE id = ?1",
            params![id, ms],
        )?;
    }

    // Person-made edits, reading status, removals and colours that were set by hand get stamp 1.
    conn.execute_batch(
        "INSERT OR REPLACE INTO stamps (fic_id, field, at) SELECT fic_id, field, 1 FROM edits;
         INSERT OR REPLACE INTO stamps (fic_id, field, at) SELECT id, 'reading_status', 1 FROM fics WHERE reading_status <> 'to_read';
         INSERT OR REPLACE INTO stamps (fic_id, field, at) SELECT id, 'removed', 1 FROM fics WHERE removed <> 0;
         UPDATE fandoms SET stamp = 1 WHERE colour_set_by_user <> 0;",
    )?;

    let device = stamp::get_meta(conn, "device_id")?;
    if device.is_none() {
        stamp::set_meta(conn, "device_id", &stamp::random_hex()?)?;
    }
    Ok(())
}

/// Opens the database with WAL and foreign keys on, and runs any pending migrations.
pub fn open(path: &std::path::Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    migrate(&conn)?;
    Ok(conn)
}

pub fn migrate(conn: &Connection) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < 1 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(MIGRATIONS[0])?;
        tx.pragma_update(None, "user_version", 1)?;
        tx.commit()?;
    }
    if version < 2 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(V2_SQL)?;
        migrate_v2_rows(&tx)?;
        tx.pragma_update(None, "user_version", 2)?;
        tx.commit()?;
    }
    if version < 3 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(V3_SQL)?;
        tx.pragma_update(None, "user_version", 3)?;
        tx.commit()?;
    }
    if version < 4 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(V4_SQL)?;
        tx.pragma_update(None, "user_version", 4)?;
        tx.commit()?;
    }
    if version < 5 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(V5_SQL)?;
        tx.pragma_update(None, "user_version", 5)?;
        tx.commit()?;
    }
    if version < 6 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(V6_SQL)?;
        tx.pragma_update(None, "user_version", 6)?;
        tx.commit()?;
    }
    if version < 7 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(V7_SQL)?;
        tx.pragma_update(None, "user_version", 7)?;
        tx.commit()?;
    }
    if version < 8 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(V8_SQL)?;
        tx.pragma_update(None, "user_version", 8)?;
        tx.commit()?;
    }
    if version < 9 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(V9_SQL)?;
        tx.pragma_update(None, "user_version", VERSION)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::OptionalExtension;

    /// A library as version 1 left it: edits, a reading status, a removal, answers
    /// over two batches, a hand-picked colour, and an original on disk.
    fn version_one(conn: &Connection) {
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute_batch(
            "INSERT INTO fics (id, site, site_number, seed, title, author, added_at, reading_status, removed)
               VALUES (1, 'ao3', '42', 's1', 'Old Title', 'Ada', '2026-01-02T03:04:05Z', 'reading', 1),
                      (2, 'other', NULL, 's2', 'Plain', 'Ben', '2026-02-03T04:05:06Z', 'to_read', 0);
             INSERT INTO originals (fic_id, sha256, added_at, current) VALUES (1, 'aa', '2026-01-02T03:04:05Z', 1), (2, 'bb', '2026-02-03T04:05:06Z', 1);
             INSERT INTO edits (fic_id, field) VALUES (1, 'title');
             INSERT INTO fandoms (id, name, colour, colour_set_by_user) VALUES (1, 'Glass Harbour', '#1d2f4a', 1), (2, 'Lamp Song', '#7a3e2b', 0);
             INSERT INTO fic_fandoms (fic_id, fandom_id, position) VALUES (1, 1, 0), (2, 2, 0);
             INSERT INTO answers (fic_id, key, decision, at, batch) VALUES
               (1, 'k1', 'cut', '2026-01-02T03:04:05Z', 1),
               (1, 'k1', 'keep', '2026-01-02T03:04:05Z', 2),
               (1, 'k2', 'cut', '2026-01-03T00:00:00Z', 2);",
        )
        .unwrap();
    }

    #[test]
    fn version_one_library_migrates_with_everything_kept() {
        let conn = Connection::open_in_memory().unwrap();
        version_one(&conn);
        migrate(&conn).unwrap();

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, VERSION);
        let fics: i64 = conn
            .query_row("SELECT COUNT(*) FROM fics", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fics, 2, "no book is lost");
        let uids: Vec<String> = {
            let mut st = conn.prepare("SELECT uid FROM fics ORDER BY id").unwrap();
            st.query_map([], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert_eq!(uids.len(), 2);
        assert!(uids
            .iter()
            .all(|u| u.len() == 32 && u.chars().all(|c| c.is_ascii_hexdigit())));
        assert_ne!(uids[0], uids[1]);

        let stamp_of = |fic: i64, field: &str| -> Option<i64> {
            conn.query_row(
                "SELECT at FROM stamps WHERE fic_id = ?1 AND field = ?2",
                params![fic, field],
                |r| r.get(0),
            )
            .optional()
            .unwrap()
        };
        assert_eq!(stamp_of(1, "title"), Some(1), "old edit gets stamp 1");
        assert_eq!(
            stamp_of(1, "reading_status"),
            Some(1),
            "old reading status gets stamp 1"
        );
        assert_eq!(stamp_of(1, "removed"), Some(1), "old removal gets stamp 1");
        assert_eq!(stamp_of(2, "reading_status"), None, "to_read keeps stamp 0");
        let colour_stamp: i64 = conn
            .query_row(
                "SELECT stamp FROM fandoms WHERE name = 'Glass Harbour'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(colour_stamp, 1, "a colour picked by hand gets stamp 1");

        // Answers: the newest batch still wins for each key, and every row has a time in ms.
        let k1: (String, i64) = conn
            .query_row(
                "SELECT decision, at_ms FROM answers WHERE fic_id = 1 AND key = 'k1' ORDER BY at_ms DESC, id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(k1.0, "keep");
        assert!(k1.1 > 1_000_000_000_000, "time in ms: {}", k1.1);
        let times: Vec<i64> = {
            let mut st = conn
                .prepare("SELECT at_ms FROM answers WHERE fic_id = 1 AND key = 'k1' ORDER BY id")
                .unwrap();
            st.query_map([], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert!(times[0] < times[1], "order of one key kept");

        let device: Option<String> = stamp::get_meta(&conn, "device_id").unwrap();
        assert_eq!(device.map(|d| d.len()), Some(32));

        // Opening a version 2 library again changes nothing.
        migrate(&conn).unwrap();
        let uids_again: Vec<String> = {
            let mut st = conn.prepare("SELECT uid FROM fics ORDER BY id").unwrap();
            st.query_map([], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert_eq!(uids, uids_again);
    }

    /// A version 2 library keeps its rows when versions 3 and 4 are added, and gets the reader
    /// tables and the typo tables.
    #[test]
    fn version_two_library_gains_reader_tables_and_keeps_rows() {
        let conn = Connection::open_in_memory().unwrap();
        version_one(&conn);
        migrate(&conn).unwrap();
        let before: i64 = conn
            .query_row("SELECT COUNT(*) FROM answers", [], |r| r.get(0))
            .unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
        conn.execute_batch(
            "DROP TABLE moves; DROP TABLE deleted; DROP TABLE pdf_sources; DROP TABLE wanted; DROP TABLE checks; DROP TABLE opened; DROP TABLE bookmarks; DROP TABLE spots;
             DROP TABLE text_edits; DROP TABLE fandom_merges;
             ALTER TABLE fics DROP COLUMN typos_unsure; ALTER TABLE fics DROP COLUMN typos_new;
             ALTER TABLE fics DROP COLUMN typo_rules; ALTER TABLE fics DROP COLUMN text_version;
             ALTER TABLE fics DROP COLUMN shelves; ALTER TABLE fics DROP COLUMN series;",
        )
        .unwrap();

        migrate(&conn).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, VERSION);
        let after: i64 = conn
            .query_row("SELECT COUNT(*) FROM answers", [], |r| r.get(0))
            .unwrap();
        assert_eq!(before, after, "answers untouched");
        let fics: i64 = conn
            .query_row("SELECT COUNT(*) FROM fics", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fics, 2);
        for table in [
            "spots",
            "bookmarks",
            "opened",
            "checks",
            "wanted",
            "pdf_sources",
        ] {
            let n: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 0, "{table} starts empty");
        }
        let edits: i64 = conn
            .query_row("SELECT COUNT(*) FROM text_edits", [], |r| r.get(0))
            .unwrap();
        assert_eq!(edits, 0, "text_edits starts empty");
        let rules: i64 = conn
            .query_row("SELECT typo_rules FROM fics WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rules, 0, "every book is built again for the typo rules");
    }

    #[test]
    fn rfc3339_times_parse_to_the_same_instant_the_writer_uses() {
        let secs = 1_798_338_409_i64;
        let text = archive_core::dates::iso_time(secs);
        assert_eq!(stamp::parse_rfc3339_ms(&text), Some(secs * 1000), "{text}");
        assert_eq!(stamp::parse_rfc3339_ms("nope"), None);
    }
}
