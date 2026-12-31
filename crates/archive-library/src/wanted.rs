//! The list of fics still to get. Links and PDFs go in; the page or the sync takes
//! them out one at a time. The list lives in the library database, so it survives a
//! restart in the middle of a fic.

use crate::error::{Error, Result};
use crate::files::write_atomic;
use crate::source;
use crate::types::{ImportOutcome, Site, Wanted};
use crate::Library;
use archive_core::dates::now_iso;
use rusqlite::{params, Connection, OptionalExtension};
use std::fs;
use std::path::PathBuf;

const COLUMNS: &str = "key, url, site, title, from_kind, state, reason, pdf";

/// A row as stored. `site` is the short name, empty for a PDF with no link.
struct Row {
    key: String,
    url: Option<String>,
    site: Option<String>,
    title: String,
    from_kind: String,
    state: String,
    reason: Option<String>,
    pdf: Option<String>,
}

fn row_of(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        key: r.get(0)?,
        url: r.get(1)?,
        site: r.get(2)?,
        title: r.get(3)?,
        from_kind: r.get(4)?,
        state: r.get(5)?,
        reason: r.get(6)?,
        pdf: r.get(7)?,
    })
}

impl Row {
    fn to_wanted(&self) -> Wanted {
        Wanted {
            key: self.key.clone(),
            url: self.url.clone(),
            site: self.site.as_deref().map(Site::parse),
            title: self.title.clone(),
            from: self.from_kind.clone(),
            state: self.state.clone(),
            reason: self.reason.clone(),
            has_pdf: self.pdf.is_some(),
        }
    }
}

/// The key of a fic: `ffnet-<number>` or `ao3-<number>`, as the library names sites.
fn key_for(link: &archive_fetch::links::FicRef) -> String {
    link.key()
}

/// The story number inside a key such as `ffnet-123`.
fn number_of(key: &str) -> Option<&str> {
    key.split_once('-').map(|(_, n)| n)
}

fn site_label(site: &str) -> &'static str {
    match site {
        "ao3" => "AO3",
        "ffnet" => "FF.net",
        _ => "Site",
    }
}

fn get_row(conn: &Connection, key: &str) -> Result<Option<Row>> {
    let sql = format!("SELECT {COLUMNS} FROM wanted WHERE key = ?1");
    Ok(conn.query_row(&sql, params![key], row_of).optional()?)
}

/// Whether the person asked for this fic to come in as one they have read.
pub(crate) fn as_read(conn: &Connection, key: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT as_read FROM wanted WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(false))
}

/// The first 16 hex characters of the PDF's hash. Names a PDF that has no link.
pub(crate) fn token_for(sha: &str) -> String {
    sha.chars().take(16).collect()
}

/// Whether a book made from a PDF is still the one the library has.
pub(crate) fn pdf_sourced(conn: &Connection, fic_id: i64) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM pdf_sources WHERE fic_id = ?1",
            params![fic_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

impl Library {
    /// The PDF copy kept in the library, under `pdfs/`. The original file the person
    /// picked is never read back from its own place once it is copied.
    pub(crate) fn pdf_copy_path(&self, sha: &str) -> PathBuf {
        self.layout.pdfs_dir().join(format!("{sha}.pdf"))
    }

    /// Deletes a PDF copy once no entry needs it.
    fn drop_pdf_if_unused(&self, sha: &str) -> Result<()> {
        let used: i64 = self.conn().query_row(
            "SELECT COUNT(*) FROM wanted WHERE pdf = ?1",
            params![sha],
            |r| r.get(0),
        )?;
        if used == 0 {
            match fs::remove_file(self.pdf_copy_path(sha)) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    /// Removes an entry and its PDF copy when nothing else uses it.
    fn delete_entry(&self, key: &str) -> Result<()> {
        let pdf = {
            let conn = self.conn();
            let row = get_row(&conn, key)?;
            conn.execute("DELETE FROM wanted WHERE key = ?1", params![key])?;
            row.and_then(|r| r.pdf)
        };
        if let Some(sha) = pdf {
            self.drop_pdf_if_unused(&sha)?;
        }
        Ok(())
    }

    /// Whether the fic behind a key is already here and live.
    fn live_here(&self, site: &str, number: &str) -> Result<bool> {
        Ok(matches!(
            self.known_fic(Site::parse(site), number)?,
            Some(k) if !k.removed
        ))
    }

    /// Every entry, in the order they are taken.
    pub fn wanted_list(&self) -> Result<Vec<Wanted>> {
        let conn = self.conn();
        let sql = format!("SELECT {COLUMNS} FROM wanted ORDER BY position, added_at");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], row_of)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?.to_wanted());
        }
        Ok(out)
    }

    /// Adds a pasted, shared or opened link. Links go before PDFs in the queue. A link
    /// that failed before is queued again; a fic already here is not queued.
    pub fn wanted_add_link(&self, url: &str) -> Result<Option<String>> {
        let link = archive_fetch::links::parse_link(url).map_err(|m| Error::Invalid(m.into()))?;
        let key = key_for(&link);
        if self.live_here(link.site.as_str(), &link.number)? {
            return Ok(None);
        }
        let title = format!("{} story {}", site_label(link.site.as_str()), link.number);
        self.add_waiting(&self.conn(), &key, url, link.site.as_str(), &title)?;
        Ok(Some(key))
    }

    /// Adds fics chosen from a person's list on a site, each a link and its title, in one go.
    /// With `read` they are marked as read when they arrive.
    /// Returns how many are waiting now that were not before.
    pub fn wanted_add_many(&self, fics: &[(String, String)], read: bool) -> Result<usize> {
        let mut fresh = Vec::new();
        for (url, title) in fics {
            let link =
                archive_fetch::links::parse_link(url).map_err(|m| Error::Invalid(m.into()))?;
            if !self.live_here(link.site.as_str(), &link.number)? {
                fresh.push((link, url, source::tidy_title(title)));
            }
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut added = 0;
        for (link, url, title) in fresh {
            let key = key_for(&link);
            added += self.add_waiting(&tx, &key, url, link.site.as_str(), &title)?;
            tx.execute(
                "UPDATE wanted SET as_read = ?2 WHERE key = ?1",
                params![key, read],
            )?;
        }
        tx.commit()?;
        Ok(added)
    }

    /// One waiting entry. A link that failed before waits again; one that waits already is left.
    fn add_waiting(
        &self,
        conn: &Connection,
        key: &str,
        url: &str,
        site: &str,
        title: &str,
    ) -> Result<usize> {
        Ok(conn.execute(
            "INSERT INTO wanted (key, url, site, title, from_kind, state, reason, pdf, position, added_at)
             VALUES (?1, ?2, ?3, ?4, 'link', 'waiting', NULL, NULL,
                     (SELECT COALESCE(MAX(position), 0) + 1 FROM wanted), ?5)
             ON CONFLICT(key) DO UPDATE SET state = 'waiting', reason = NULL WHERE wanted.state = 'failed'",
            params![
                key,
                url.trim(),
                site,
                title,
                now_iso()
            ],
        )?)
    }

    /// Stores a PDF's entry. Returns false when the entry was already there.
    pub(crate) fn queue_pdf(
        &self,
        key: &str,
        url: Option<&str>,
        site: Option<&str>,
        title: &str,
        sha: &str,
        bytes: &[u8],
    ) -> Result<bool> {
        let inserted = {
            let conn = self.conn();
            conn.execute(
                "INSERT OR IGNORE INTO wanted (key, url, site, title, from_kind, state, reason, pdf, position, added_at)
                 VALUES (?1, ?2, ?3, ?4, 'pdf', ?5, NULL, ?6,
                         (SELECT COALESCE(MAX(position), 0) + 1 FROM wanted), ?7)",
                params![
                    key,
                    url,
                    site,
                    title,
                    if url.is_some() { "waiting" } else { "no_link" },
                    sha,
                    now_iso()
                ],
            )? > 0
        };
        if inserted {
            write_atomic(&self.pdf_copy_path(sha), bytes)?;
        }
        Ok(inserted)
    }

    /// The next entry to fetch. Entries whose fic has arrived are dropped on the way.
    /// Sites in `resting` are passed over until their rest ends, and so are the keys in `skip`:
    /// the page already has those.
    pub fn wanted_next(&self, resting: &[Site], skip: &[String]) -> Result<Option<Wanted>> {
        let rows: Vec<Row> = {
            let conn = self.conn();
            let sql = format!(
                "SELECT {COLUMNS} FROM wanted WHERE state = 'waiting' ORDER BY (from_kind = 'pdf'), position, added_at"
            );
            let mut stmt = conn.prepare(&sql)?;
            let mapped = stmt.query_map([], row_of)?;
            let mut out = Vec::new();
            for r in mapped {
                out.push(r?);
            }
            out
        };
        for row in rows {
            if skip.contains(&row.key) {
                continue;
            }
            if let (Some(site), Some(number)) = (row.site.as_deref(), number_of(&row.key)) {
                if self.live_here(site, number)? {
                    self.delete_entry(&row.key)?;
                    continue;
                }
                if resting.contains(&Site::parse(site)) {
                    continue;
                }
            }
            return Ok(Some(row.to_wanted()));
        }
        Ok(None)
    }

    /// The fetch worked: the entry goes.
    pub fn wanted_done(&self, key: &str) -> Result<()> {
        self.delete_entry(key)
    }

    /// The fetch failed. With `gone` (the site no longer has the fic) and a PDF kept,
    /// the book is made from the PDF and its id is returned.
    pub fn wanted_failed(&self, key: &str, reason: &str, gone: bool) -> Result<Option<i64>> {
        let row = {
            let conn = self.conn();
            get_row(&conn, key)?
        };
        let Some(row) = row else {
            return Ok(None);
        };
        if gone && row.pdf.is_some() {
            return self.wanted_use_pdf(key).map(Some);
        }
        let state = if gone { "gone" } else { "failed" };
        let conn = self.conn();
        conn.execute(
            "UPDATE wanted SET state = ?2, reason = ?3 WHERE key = ?1",
            params![key, state, reason],
        )?;
        Ok(None)
    }

    /// Gives a PDF with no link the link of its fic. The entry takes the link's key.
    pub fn wanted_link(&self, key: &str, url: &str) -> Result<Wanted> {
        let link = archive_fetch::links::parse_link(url).map_err(|m| Error::Invalid(m.into()))?;
        let new_key = key_for(&link);
        {
            let conn = self.conn();
            get_row(&conn, key)?
        }
        .ok_or_else(|| Error::Invalid("That fic is not in the wanted list any more.".into()))?;
        let clash = {
            let conn = self.conn();
            get_row(&conn, &new_key)?.is_some()
        };
        if new_key != key && clash {
            // The fic is already queued by its link; the PDF copy is not needed.
            self.delete_entry(key)?;
        } else {
            let conn = self.conn();
            conn.execute(
                "UPDATE wanted SET key = ?2, url = ?3, site = ?4, state = 'waiting', reason = NULL WHERE key = ?1",
                params![key, new_key, url.trim(), link.site.as_str()],
            )?;
        }
        let conn = self.conn();
        let row = get_row(&conn, &new_key)?
            .ok_or_else(|| Error::Db("The wanted entry could not be read back.".into()))?;
        Ok(row.to_wanted())
    }

    /// Makes a book from the entry's PDF now. The PDF is converted to a book, imported
    /// like a copy, and the entry goes. Returns the book's id.
    pub fn wanted_use_pdf(&self, key: &str) -> Result<i64> {
        let row = {
            let conn = self.conn();
            get_row(&conn, key)?
        }
        .ok_or_else(|| Error::Invalid("That fic is not in the wanted list any more.".into()))?;
        let sha = row
            .pdf
            .clone()
            .ok_or_else(|| Error::Invalid("There is no PDF for this fic.".into()))?;
        let bytes = fs::read(self.pdf_copy_path(&sha))
            .map_err(|e| Error::Io(format!("The PDF copy could not be read: {e}")))?;
        let facts = archive_pdf::find_link(&bytes).map_err(|e| Error::Invalid(e.to_string()))?;
        let epub =
            archive_pdf::to_epub(&bytes, &facts).map_err(|e| Error::Invalid(e.to_string()))?;
        let outcome = {
            let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
            self.import_bytes_as(&epub, crate::import::Origin::Pdf)
                .map_err(Error::Invalid)?
        };
        let fic_id = match outcome {
            ImportOutcome::Added { fic_id, .. }
            | ImportOutcome::AlreadyHere { fic_id, .. }
            | ImportOutcome::NewerCopy { fic_id, .. } => fic_id,
            _ => {
                return Err(Error::Invalid(
                    "The PDF could not be made into a book.".into(),
                ))
            }
        };
        self.delete_entry(key)?;
        Ok(fic_id)
    }

    /// Takes an entry off the list. Its PDF copy goes when nothing else uses it.
    pub fn wanted_remove(&self, key: &str) -> Result<()> {
        self.delete_entry(key)
    }

    /// Puts every failed entry back in the queue.
    pub fn wanted_retry(&self) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "UPDATE wanted SET state = 'waiting', reason = NULL WHERE state = 'failed'",
            [],
        )?;
        Ok(())
    }

    /// Marks a book as made from a PDF, and when a copy of the same book arrives later,
    /// the copy takes its place.
    pub(crate) fn mark_pdf_source(&self, fic_id: i64) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT OR IGNORE INTO pdf_sources (fic_id) VALUES (?1)",
            params![fic_id],
        )?;
        Ok(())
    }
}
