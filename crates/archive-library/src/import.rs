//! Import: files and folders in, clean books out. One file at a time, so a bad
//! file only fails itself.

use crate::build::{self, Prepared};
use crate::error::{Error, Result};
use crate::files::{self, sha256_hex, write_atomic};
use crate::source::Identity;
use crate::stamp;
use crate::types::{ImportOutcome, ImportProgress, Site};
use crate::wanted::pdf_sourced;
use crate::Library;
use archive_core::dates::now_iso;
use archive_core::report::Outcome;
use archive_core::{Answers, Options};
use rusqlite::{params, Connection, OptionalExtension};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const NOT_A_BOOK: &str = "This file is damaged or is not really an EPUB.";

/// Largest file we will read.
pub const MAX_BYTES: u64 = 200 * 1024 * 1024;

/// Epub and PDF files under the given paths. Folders are walked recursively;
/// symlinks and hidden entries are skipped. Other files are ignored.
pub fn collect(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in paths {
        walk(p, true, &mut out);
    }
    out
}

fn walk(path: &Path, top: bool, out: &mut Vec<PathBuf>) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if meta.file_type().is_symlink() {
        return;
    }
    if !top && is_hidden(path) {
        return;
    }
    if meta.is_dir() {
        let Ok(rd) = fs::read_dir(path) else {
            return;
        };
        let mut children: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        children.sort();
        for c in children {
            walk(&c, false, out);
        }
    } else if meta.is_file() {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if ext == "epub" || ext == "pdf" {
            out.push(path.to_path_buf());
        }
    }
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .map(|n| n.to_string_lossy().starts_with('.'))
        .unwrap_or(false)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Adding a book again brings it back when it had been removed.
fn put_back(conn: &rusqlite::Connection, fic_id: i64) -> Result<()> {
    conn.execute("UPDATE fics SET removed = 0 WHERE id = ?1", params![fic_id])?;
    stamp::clear(conn, fic_id, "removed")
}

/// Where a book's bytes came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    /// An EPUB the person picked, pasted from a site, or downloaded.
    Epub,
    /// An EPUB made from a PDF of the fic.
    Pdf,
}

/// Site, number and the seed that draws a book's pattern.
pub(crate) fn seed_for(identity: &Identity, title: &str, author: &str) -> String {
    match &identity.number {
        Some(n) => sha256_hex(format!("{}:{n}", identity.site.as_str()).as_bytes()),
        None => {
            sha256_hex(format!("{}|{}", title.to_lowercase(), author.to_lowercase()).as_bytes())
        }
    }
}

/// Stores a new book: its row, and its original file as the current one. Returns its id, which no
/// other book ever had, a deleted one included.
pub(crate) fn insert_book(
    conn: &Connection,
    prepared: &Prepared,
    sha: &str,
    added_at: &str,
    uid: &str,
) -> Result<i64> {
    let identity = &prepared.identity;
    conn.execute(
        "INSERT INTO fics (id, site, site_number, seed, title, author, added_at, reading_status, uid) VALUES ((SELECT COALESCE(MAX(id), 0) + 1 FROM (SELECT id FROM fics UNION SELECT fic_id FROM deleted)), ?1, ?2, ?3, ?4, ?5, ?6, 'to_read', ?7)",
        params![
            identity.site.as_str(),
            identity.number,
            seed_for(identity, &prepared.title, &prepared.author),
            prepared.title,
            prepared.author,
            added_at,
            uid
        ],
    )?;
    let id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO originals (fic_id, sha256, added_at, current) VALUES (?1, ?2, ?3, 1)",
        params![id, sha, now_iso()],
    )?;
    Ok(id)
}

/// The book a pending copy is for, and the copy's file.
fn pending_copy(conn: &Connection, token: &str) -> Result<(i64, String)> {
    conn.query_row(
        "SELECT fic_id, sha256 FROM pending_copies WHERE token = ?1",
        params![token],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?
    .ok_or(Error::NoPendingCopy)
}

impl Library {
    /// Imports the paths. Progress goes to `progress` at most about ten times a second,
    /// and always once more at the end. Stops early when `cancel` is set.
    pub fn import(
        &self,
        job: u64,
        paths: &[PathBuf],
        progress: &mut dyn FnMut(ImportProgress),
        cancel: &AtomicBool,
    ) -> Vec<ImportOutcome> {
        // The library's own files are never a source, even inside a folder that was picked.
        let own: Vec<PathBuf> = ["originals", "clean", "covers", "open"]
            .iter()
            .filter_map(|d| fs::canonicalize(self.layout.root.join(d)).ok())
            .collect();
        let files: Vec<PathBuf> = collect(paths)
            .into_iter()
            .filter(|p| match fs::canonicalize(p) {
                Ok(p) => !own.iter().any(|o| p.starts_with(o)),
                Err(_) => true,
            })
            .collect();
        let total = files.len();
        let mut results: Vec<ImportOutcome> = Vec::new();
        // Said once before the first file, so a long first book still shows as started.
        progress(ImportProgress {
            job,
            done: 0,
            total,
            current: files.first().map(|p| file_name(p)),
            finished: false,
            results: Vec::new(),
        });
        let mut last_emit: Option<Instant> = None;
        for (i, path) in files.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            // The lock is taken per file, so answers and edits still go through while a
            // big import runs.
            let outcome = {
                let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
                let run = std::panic::AssertUnwindSafe(|| self.import_one(path));
                std::panic::catch_unwind(run).unwrap_or_else(|_| ImportOutcome::Failed {
                    name: file_name(path),
                    reason: "Something in this file could not be handled, so it was skipped."
                        .into(),
                })
            };
            results.push(outcome);
            let done = i + 1;
            if last_emit.is_none_or(|t| t.elapsed() >= Duration::from_millis(100)) || done == total
            {
                progress(ImportProgress {
                    job,
                    done,
                    total,
                    current: Some(file_name(path)),
                    finished: false,
                    results: results.clone(),
                });
                last_emit = Some(Instant::now());
            }
        }
        progress(ImportProgress {
            job,
            done: results.len(),
            total,
            current: None,
            finished: true,
            results: results.clone(),
        });
        results
    }

    fn import_one(&self, path: &Path) -> ImportOutcome {
        let name = file_name(path);
        let is_pdf = path
            .extension()
            .map(|e| e.to_string_lossy().eq_ignore_ascii_case("pdf"))
            .unwrap_or(false);
        let result = if is_pdf {
            self.import_pdf(path)
        } else {
            self.import_epub(path)
        };
        match result {
            Ok(o) => o,
            Err(reason) => ImportOutcome::Failed { name, reason },
        }
    }

    /// A PDF is read for its link. A link that is already here is reported; otherwise the
    /// PDF is kept and its fic is queued (by link, or without one until the link is pasted).
    fn import_pdf(&self, path: &Path) -> std::result::Result<ImportOutcome, String> {
        let name = file_name(path);
        let meta = fs::metadata(path).map_err(|e| format!("It could not be read: {e}."))?;
        if meta.len() > archive_pdf::MAX_INPUT_BYTES as u64 {
            return Err("This PDF is larger than 300 MB, so it was not read.".into());
        }
        let bytes = fs::read(path).map_err(|e| format!("It could not be read: {e}."))?;
        let facts = archive_pdf::find_link(&bytes).map_err(|e| e.to_string())?;
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.clone());
        let title = facts
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or(stem);
        let sha = sha256_hex(&bytes);
        let link = facts
            .link
            .as_deref()
            .and_then(|l| archive_fetch::links::parse_link(l).ok());
        let map = |e: Error| e.to_string();
        match link {
            Some(link) => {
                let site = Site::parse(link.site.as_str());
                if let Some(known) = self.known_fic(site, &link.number).map_err(map)? {
                    return Ok(ImportOutcome::PdfHere {
                        file: name,
                        fic_id: known.fic_id,
                        title: known.title,
                    });
                }
                let url = facts.link.clone();
                self.queue_pdf(
                    &link.key(),
                    url.as_deref(),
                    Some(link.site.as_str()),
                    &title,
                    &sha,
                    &bytes,
                )
                .map_err(map)?;
                Ok(ImportOutcome::PdfQueued {
                    file: name,
                    title,
                    site,
                })
            }
            None => {
                let token = crate::wanted::token_for(&sha);
                self.queue_pdf(&format!("pdf-{token}"), None, None, &title, &sha, &bytes)
                    .map_err(map)?;
                Ok(ImportOutcome::PdfNoLink {
                    file: name,
                    token,
                    title,
                })
            }
        }
    }

    fn import_epub(&self, path: &Path) -> std::result::Result<ImportOutcome, String> {
        let meta = fs::metadata(path).map_err(|e| format!("It could not be read: {e}."))?;
        if meta.len() > MAX_BYTES {
            return Err("It is larger than 200 MB, so it was skipped.".into());
        }
        let bytes = fs::read(path).map_err(|e| format!("It could not be read: {e}."))?;
        self.import_bytes(&bytes)
    }

    /// Imports a book that is already in memory, with the same rules as a file.
    pub(crate) fn import_bytes(&self, bytes: &[u8]) -> std::result::Result<ImportOutcome, String> {
        self.import_bytes_as(bytes, Origin::Epub)
    }

    /// `import_bytes`, knowing where the book came from. A book made from a PDF is marked,
    /// and a normal copy of it later takes its place as the current original.
    pub(crate) fn import_bytes_as(
        &self,
        bytes: &[u8],
        origin: Origin,
    ) -> std::result::Result<ImportOutcome, String> {
        if bytes.len() as u64 > MAX_BYTES {
            return Err("It is larger than 200 MB, so it was skipped.".into());
        }
        let sha = sha256_hex(bytes);

        // Same bytes as a book already here.
        {
            let conn = self.conn();
            // (book, title, chapters, waiting token when this copy was offered but not answered)
            type Found = (i64, String, i64, Option<String>);
            let found: Option<Found> = conn
                .query_row(
                    "SELECT f.id, f.title, f.chapters, p.token FROM originals o JOIN fics f ON f.id = o.fic_id LEFT JOIN pending_copies p ON p.sha256 = o.sha256 WHERE o.sha256 = ?1",
                    params![sha],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some((fic_id, title, old_chapters, token)) = found {
                put_back(&conn, fic_id).map_err(|e| e.to_string())?;
                drop(conn);
                let Some(token) = token else {
                    return Ok(ImportOutcome::AlreadyHere { fic_id, title });
                };
                // Offered before and never answered, so it is offered again.
                let again = build::prepare(bytes, &Options::default(), &Answers::default())
                    .map_err(|_| NOT_A_BOOK.to_string())?;
                return Ok(ImportOutcome::NewerCopy {
                    fic_id,
                    title,
                    token,
                    old_chapters,
                    new_chapters: again.chapters,
                });
            }
        }

        let prepared = build::prepare(bytes, &Options::default(), &Answers::default())
            .map_err(|_| NOT_A_BOOK.to_string())?;
        let identity = prepared.identity.clone();
        let mut existing = self
            .find_same_book(&identity, &prepared)
            .map_err(|e| e.to_string())?;
        // The same story from the other site, for a book that its own site lost.
        let mut elsewhere = false;
        if existing.is_none() && origin == Origin::Epub {
            existing = self
                .find_moved_book(&identity, &prepared)
                .map_err(|e| e.to_string())?;
            elsewhere = existing.is_some();
        }

        if let Some((fic_id, old_title, old_chapters)) = existing {
            put_back(&self.conn(), fic_id).map_err(|e| e.to_string())?;
            let from_pdf = pdf_sourced(&self.conn(), fic_id).map_err(|e| e.to_string())?;
            // From another site it can be a shorter version, and then the person chooses.
            if from_pdf && !(elsewhere && prepared.chapters < old_chapters) {
                // The book was made from a PDF; a normal copy is better, so it is taken. Another
                // PDF copy is taken too: the app may read the same PDF better than it once did.
                let cut = build::note_cut_count(&prepared.report) as usize;
                let review = prepared.report.count(Outcome::Review);
                self.take_original_locked(fic_id, bytes)
                    .map_err(|e| e.to_string())?;
                if origin == Origin::Epub {
                    self.conn()
                        .execute("DELETE FROM pdf_sources WHERE fic_id = ?1", params![fic_id])
                        .map_err(|e| e.to_string())?;
                }
                return Ok(ImportOutcome::Added {
                    fic_id,
                    title: old_title,
                    cut,
                    review,
                });
            }
            return self
                .stage_newer_copy(
                    fic_id,
                    &old_title,
                    old_chapters,
                    &sha,
                    bytes,
                    prepared.chapters,
                )
                .map_err(|e| e.to_string());
        }
        let outcome = self
            .add_new_book(&sha, bytes, prepared)
            .map_err(|e| e.to_string())?;
        if let (Origin::Pdf, ImportOutcome::Added { fic_id, .. }) = (origin, &outcome) {
            self.mark_pdf_source(*fic_id).map_err(|e| e.to_string())?;
        }
        Ok(outcome)
    }

    /// The book that this copy from another site belongs to: the one the person said it is, or
    /// one with the same title and author that is gone from its site or was made from a PDF.
    fn find_moved_book(
        &self,
        identity: &Identity,
        prepared: &Prepared,
    ) -> Result<Option<(i64, String, i64)>> {
        let Some(number) = identity
            .number
            .as_deref()
            .filter(|_| identity.site != Site::Other)
        else {
            return Ok(None);
        };
        let conn = self.conn();
        let key = format!("{}-{number}", identity.site.as_str());
        let told = conn
            .query_row(
                "SELECT f.id, f.title, f.chapters FROM moves m JOIN fics f ON f.id = m.fic_id
                 WHERE m.key = ?1 AND f.removed = 0",
                params![key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        conn.execute("DELETE FROM moves WHERE key = ?1", params![key])?;
        if told.is_some() {
            return Ok(told);
        }
        if prepared.title == build::NO_TITLE || prepared.author == build::NO_AUTHOR {
            return Ok(None);
        }
        Ok(conn
            .query_row(
                "SELECT f.id, f.title, f.chapters FROM fics f LEFT JOIN checks c ON c.fic_id = f.id
                 WHERE f.removed = 0 AND f.site <> ?3
                   AND lower(f.title) = lower(?1) AND lower(f.author) = lower(?2)
                   AND (c.gone = 1 OR EXISTS (SELECT 1 FROM pdf_sources p WHERE p.fic_id = f.id))
                 ORDER BY f.id LIMIT 1",
                params![prepared.title, prepared.author, identity.site.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?)
    }

    /// The person found a book on another site. The next copy that comes from that link belongs
    /// to this book.
    pub fn found_elsewhere(&self, fic_id: i64, url: &str) -> Result<()> {
        let link = archive_fetch::links::parse_link(url).map_err(|m| Error::Invalid(m.into()))?;
        if let Some(known) = self.known_fic(Site::parse(link.site.as_str()), &link.number)? {
            return Err(Error::Invalid(if known.fic_id == fic_id {
                "That is the link this fic already has.".into()
            } else {
                format!("That link is already in your library, as {}.", known.title)
            }));
        }
        let conn = self.conn();
        crate::store::fic(&conn, fic_id)?.ok_or(Error::NoFic(fic_id))?;
        conn.execute(
            "INSERT OR REPLACE INTO moves (key, fic_id) VALUES (?1, ?2)",
            params![link.key(), fic_id],
        )?;
        Ok(())
    }

    /// A book with the same site and number, or with no number and the same title
    /// and author, returns its id, title and chapter count.
    fn find_same_book(
        &self,
        identity: &Identity,
        prepared: &Prepared,
    ) -> Result<Option<(i64, String, i64)>> {
        let conn = self.conn();
        let found = match &identity.number {
            Some(n) if identity.site != Site::Other => conn
                .query_row(
                    "SELECT id, title, chapters FROM fics WHERE site = ?1 AND site_number = ?2 ORDER BY id LIMIT 1",
                    params![identity.site.as_str(), n],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?,
            // Two books that both lack a name are not the same book.
            _ if prepared.title == build::NO_TITLE || prepared.author == build::NO_AUTHOR => None,
            _ => conn
                .query_row(
                    "SELECT id, title, chapters FROM fics WHERE lower(title) = lower(?1) AND lower(author) = lower(?2) ORDER BY id LIMIT 1",
                    params![prepared.title, prepared.author],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?,
        };
        Ok(found)
    }

    /// Keeps the new original and a pending token. Nothing else changes until the
    /// person chooses to use it.
    fn stage_newer_copy(
        &self,
        fic_id: i64,
        title: &str,
        old_chapters: i64,
        sha: &str,
        bytes: &[u8],
        new_chapters: i64,
    ) -> Result<ImportOutcome> {
        write_atomic(&self.layout.original(sha), bytes)?;
        let token = files::unique_token(sha);
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO originals (fic_id, sha256, added_at, current) VALUES (?1, ?2, ?3, 0)",
            params![fic_id, sha, now_iso()],
        )?;
        tx.execute(
            "INSERT INTO pending_copies (token, fic_id, sha256) VALUES (?1, ?2, ?3)",
            params![token, fic_id, sha],
        )?;
        tx.commit()?;
        Ok(ImportOutcome::NewerCopy {
            fic_id,
            title: title.to_string(),
            token,
            old_chapters,
            new_chapters,
        })
    }

    fn add_new_book(&self, sha: &str, bytes: &[u8], prepared: Prepared) -> Result<ImportOutcome> {
        write_atomic(&self.layout.original(sha), bytes)?;
        let title = prepared.title.clone();
        let identity = prepared.identity.clone();
        let fic_id = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let id = insert_book(&tx, &prepared, sha, &now_iso(), &stamp::random_hex()?)?;
            if let Some(number) = &identity.number {
                let key = format!("{}-{number}", identity.site.as_str());
                if crate::wanted::as_read(&tx, &key)? {
                    crate::reader::set_status(&tx, id, crate::types::ReadingStatus::Read)?;
                }
            }
            tx.commit()?;
            id
        };
        self.forget_deleted(&identity, &prepared.title, &prepared.author, sha)?;
        let cut = build::note_cut_count(&prepared.report) as usize;
        let review = prepared.report.count(Outcome::Review);
        if let Err(e) = self.rebuild_locked(fic_id, Some(prepared)) {
            // Leave no half-made book behind. The original file stays: it is never deleted.
            let conn = self.conn();
            let _ = conn.execute("DELETE FROM fics WHERE id = ?1", params![fic_id]);
            return Err(e);
        }
        Ok(ImportOutcome::Added {
            fic_id,
            title,
            cut,
            review,
        })
    }

    /// Applies a pending copy: same id, answers, edits and status; new original.
    pub fn use_newer_copy(&self, token: &str) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let fic_id = {
            let mut conn = self.conn();
            let (fic_id, sha) = pending_copy(&conn, token)?;
            let tx = conn.transaction()?;
            tx.execute(
                "UPDATE originals SET current = 0 WHERE fic_id = ?1",
                params![fic_id],
            )?;
            tx.execute(
                "UPDATE originals SET current = 1 WHERE sha256 = ?1",
                params![sha],
            )?;
            // A person chose this copy, so it is the newest choice for the book.
            let at = stamp::next(&tx)?;
            stamp::set(&tx, fic_id, "original", at)?;
            // Only a copy that is not a PDF is ever offered.
            tx.execute("DELETE FROM pdf_sources WHERE fic_id = ?1", params![fic_id])?;
            tx.execute(
                "DELETE FROM pending_copies WHERE token = ?1",
                params![token],
            )?;
            tx.commit()?;
            fic_id
        };
        self.rebuild_locked(fic_id, None)
    }

    /// Drops a pending copy. Its original file stays on disk.
    pub fn discard_newer_copy(&self, token: &str) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let mut conn = self.conn();
        let (fic_id, sha) = pending_copy(&conn, token)?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM originals WHERE fic_id = ?1 AND sha256 = ?2 AND current = 0",
            params![fic_id, sha],
        )?;
        tx.execute(
            "DELETE FROM pending_copies WHERE token = ?1",
            params![token],
        )?;
        tx.commit()?;
        drop(conn);
        // Remember this text as declined, so a check does not offer it again. A copy that
        // cannot be read has no text to remember, and then nothing is stored.
        if let Ok(bytes) = std::fs::read(self.layout.original(&sha)) {
            if let Ok(prepared) = build::prepare(&bytes, &Options::default(), &Answers::default()) {
                if let Ok(texts) = crate::checks::story_texts(&prepared.clean) {
                    self.set_declined(fic_id, &crate::checks::story_hash(&texts))?;
                }
            }
        }
        Ok(())
    }
}
