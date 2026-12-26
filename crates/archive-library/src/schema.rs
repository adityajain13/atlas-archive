//! Database schema and migrations, tracked by `PRAGMA user_version`.

use crate::error::Result;
use rusqlite::Connection;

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
    for (i, sql) in MIGRATIONS.iter().enumerate() {
        let target = i as i64 + 1;
        if version < target {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", target)?;
            tx.commit()?;
        }
    }
    Ok(())
}
