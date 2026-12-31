//! Keeping fics current. Works out which books a check is due for, and applies what a
//! check found: filled gaps, new chapters, or a newer copy the person must decide on.
//! The app reads the pages and passes in what they say. Times are Unix milliseconds.

use crate::build;
use crate::error::{Error, Result};
use crate::files::{self, write_atomic};
use crate::source;
use crate::stamp;
use crate::store;
use crate::types::ImportOutcome;
use crate::types::{FicStatus, ReadingStatus, Site};
use crate::Library;
use archive_core::dates::now_iso;
use archive_core::epub::Epub;
use archive_core::{Answers, Options};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const DAY_MS: i64 = 86_400_000;

/// Stamp value for a field that a check filled. Person edits use the clock in ms, so
/// they are always newer than a fill.
pub(crate) const FILL_STAMP: i64 = 2;

/// Two chapters are the same text when this share of their five-word runs appear in both.
const SAME_TEXT: f64 = 0.97;
/// The first FF.net page is our last chapter when this share of the shorter text's runs
/// are in the other one. Our copy has a heading the page does not, so the page is the
/// shorter side and is not held to our heading.
const SAME_PAGE: f64 = 0.60;
/// Most books in one pass of `checks_due`.
const DUE_LIMIT: usize = 30;

/// One book the app should look at. `url` is the page to fetch first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DueCheck {
    pub fic_id: i64,
    /// "ao3" or "ffnet".
    pub site: String,
    pub url: String,
    pub title: String,
}

/// What a check found, as the app reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckResult {
    Same,
    Filled,
    Added(usize),
    Asks,
    Cannot,
}

impl CheckResult {
    pub fn code(self) -> &'static str {
        match self {
            CheckResult::Same => "same",
            CheckResult::Filled => "filled",
            CheckResult::Added(_) => "added",
            CheckResult::Asks => "asks",
            CheckResult::Cannot => "cannot",
        }
    }

    pub fn added(self) -> usize {
        match self {
            CheckResult::Added(n) => n,
            _ => 0,
        }
    }
}

/// The facts a page offers for the gaps. Only empty or unknown fields take them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fill {
    pub status: Option<FicStatus>,
    pub summary: Option<String>,
    pub updated: Option<String>,
}

impl Fill {
    /// Builds a fill from page text. `status_text` is "Complete" or "In-Progress" as the
    /// page gave it, and it is read the same way the status line of a book is read.
    pub fn from_page(
        status_text: Option<&str>,
        summary: Option<String>,
        updated: Option<String>,
    ) -> Fill {
        let status = status_text
            .map(|s| source::fic_status(None, Some(s)))
            .filter(|s| *s != FicStatus::Unknown);
        Fill {
            status,
            summary: summary
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            updated: updated
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
        }
    }
}

/// The parts of a book that decide whether a check is due.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub site: Site,
    pub status: FicStatus,
    /// A status or summary is still missing, and the person has not set it.
    pub gap_open: bool,
    /// The story's own updated date, in ms, or 0 when it is not known.
    pub updated_ms: i64,
    pub last_added_at: i64,
    pub checked_at: i64,
    pub tries: i64,
    pub gone: bool,
}

/// Whether a book is due now. `desktop` is true on the PC app; `paired` is true when a
/// phone is paired with the PC.
pub fn is_due(look: &Look, now: i64, desktop: bool, paired: bool) -> bool {
    let since = now - look.checked_at;
    if look.gone {
        return since >= 30 * DAY_MS;
    }
    let mut due = false;
    // Gaps are filled from FF.net pages, and only the PC app goes looking for them.
    if desktop && look.site == Site::Ffnet && look.gap_open {
        let wait = match look.tries {
            0 => 0,
            1 => DAY_MS,
            2 => 7 * DAY_MS,
            _ => 30 * DAY_MS,
        };
        due |= since >= wait;
    }
    if look.status == FicStatus::Ongoing {
        let wait = if !desktop && paired {
            // A paired phone leaves the checks to the PC, which keeps the books current.
            2 * DAY_MS
        } else if quiet(look, now) {
            7 * DAY_MS
        } else {
            DAY_MS
        };
        due |= since >= wait;
    }
    due
}

/// A story with no update and no new chapter for a year is checked less often.
fn quiet(look: &Look, now: i64) -> bool {
    !recent(look.updated_ms, now) && !recent(look.last_added_at, now)
}

fn recent(at: i64, now: i64) -> bool {
    at > 0 && now - at <= 365 * DAY_MS
}

/// A gap is a status or summary that is still empty and that the person has not set.
pub(crate) fn gap_open(status: FicStatus, summary: Option<&str>, edits: &HashSet<String>) -> bool {
    let status_gap = status == FicStatus::Unknown && !edits.contains("fic_status");
    let summary_gap = summary.is_none_or(|s| s.trim().is_empty()) && !edits.contains("summary");
    status_gap || summary_gap
}

/// The FF.net page for a story at chapter `count`, the last chapter we hold.
pub fn ffnet_url(number: &str, chapter: usize) -> String {
    format!("https://www.fanfiction.net/s/{number}/{chapter}/")
}

/// The AO3 page that holds a whole work.
pub fn ao3_url(number: &str) -> String {
    format!("https://archiveofourown.org/works/{number}?view_full_work=true&view_adult=true")
}

/// Story text of each story chapter in a book, in reading order. The details page is
/// left out. A cleaned book has only story text, so this is what chapters are compared on.
pub(crate) fn story_texts(bytes: &[u8]) -> Result<Vec<String>> {
    let book = Epub::open(bytes)?;
    let mut out = Vec::new();
    for ch in &book.chapters {
        if archive_core::append::is_details_doc(&ch.id, &ch.path) {
            continue;
        }
        let Some(entry) = book.entry(&ch.path) else {
            continue;
        };
        let xhtml = String::from_utf8_lossy(&entry.data);
        out.push(source::plain_text(&xhtml));
    }
    Ok(out)
}

/// Number of story chapters in a book, dropped note-only chapters included.
pub(crate) fn story_count(bytes: &[u8]) -> Result<usize> {
    let book = Epub::open(bytes)?;
    Ok(book
        .chapters
        .iter()
        .filter(|c| !archive_core::append::is_details_doc(&c.id, &c.path))
        .count())
}

/// Five-word runs of a text, lower case, punctuation removed.
fn runs(text: &str) -> HashSet<String> {
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .collect();
    words.windows(5).map(|w| w.join(" ")).collect()
}

/// The share of `part`'s runs that `whole` also has. An empty part is fully covered.
fn share(part: &HashSet<String>, whole: &HashSet<String>) -> f64 {
    if part.is_empty() {
        return 1.0;
    }
    part.intersection(whole).count() as f64 / part.len() as f64
}

/// The share of the shorter text's runs that the longer one also has. Used for a page,
/// which holds the story without our heading, so it is compared on its own length.
fn overlap(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    let shorter = a.len().min(b.len());
    if shorter == 0 {
        return if a.is_empty() && b.is_empty() {
            1.0
        } else {
            0.0
        };
    }
    a.intersection(b).count() as f64 / shorter as f64
}

/// Two story texts are the same when each one's runs are nearly all in the other.
pub(crate) fn same_text(a: &str, b: &str) -> bool {
    let (ra, rb) = (runs(a), runs(b));
    if ra.is_empty() && rb.is_empty() {
        return true;
    }
    share(&ra, &rb) >= SAME_TEXT && share(&rb, &ra) >= SAME_TEXT
}

/// A hash of a book's story text. A declined copy is recognised by it.
pub(crate) fn story_hash(texts: &[String]) -> String {
    files::sha256_hex(texts.join("\n").as_bytes())
}

/// A book that the due list can look at, with the fields the check needs.
struct CheckRow {
    id: i64,
    site: Site,
    number: String,
    title: String,
    look: Look,
}

/// What the filled fields of a book are: each one set by a check and not yet replaced.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Filled {
    pub status: bool,
    pub summary: bool,
    pub updated: bool,
}

impl Library {
    /// The books a check is due for now, at most 30, with AO3 and FF.net taking turns.
    /// `desktop` is true on the PC app. `paired` is true when a phone is paired.
    pub fn checks_due(&self, desktop: bool, paired: bool) -> Result<Vec<DueCheck>> {
        let now = stamp::now_ms();
        let rows = self.check_rows()?;
        let mut ao3: Vec<CheckRow> = Vec::new();
        let mut ffnet: Vec<CheckRow> = Vec::new();
        for r in rows {
            if !is_due(&r.look, now, desktop, paired) {
                continue;
            }
            match r.site {
                Site::Ao3 => ao3.push(r),
                Site::Ffnet => ffnet.push(r),
                Site::Other => {}
            }
        }
        // The books not looked at for longest go first.
        ao3.sort_by_key(|r| r.look.checked_at);
        ffnet.sort_by_key(|r| r.look.checked_at);
        let mut out = Vec::new();
        let mut a = ao3.into_iter();
        let mut f = ffnet.into_iter();
        while out.len() < DUE_LIMIT {
            let next = match (a.next(), f.next()) {
                (None, None) => break,
                (x, y) => x.into_iter().chain(y),
            };
            for r in next {
                if out.len() >= DUE_LIMIT {
                    break;
                }
                out.push(self.due_row(&r)?);
            }
        }
        Ok(out)
    }

    /// The page to check one book with, whether or not it is due.
    pub fn check_now(&self, id: i64) -> Result<DueCheck> {
        let row = self
            .check_rows()?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or(Error::NoFic(id))?;
        self.due_row(&row)
    }

    fn due_row(&self, r: &CheckRow) -> Result<DueCheck> {
        let url = match r.site {
            Site::Ao3 => ao3_url(&r.number),
            _ => {
                // The first FF.net page is the last chapter we hold.
                let count = self
                    .current_original_bytes(r.id)
                    .and_then(|b| story_count(&b).ok());
                ffnet_url(&r.number, count.unwrap_or(1).max(1))
            }
        };
        Ok(DueCheck {
            fic_id: r.id,
            site: r.site.as_str().to_string(),
            url,
            title: r.title.clone(),
        })
    }

    /// Live books with a known site and number, with what decides whether they are due.
    fn check_rows(&self) -> Result<Vec<CheckRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT f.id, f.site, f.site_number, f.title, f.fic_status, f.summary, f.updated,
                    c.checked_at, c.tries, c.gone, c.last_added_at
             FROM fics f LEFT JOIN checks c ON c.fic_id = f.id
             WHERE f.removed = 0 AND f.site_number IS NOT NULL AND f.site IN ('ao3', 'ffnet')
             ORDER BY f.id",
        )?;
        let mut out = Vec::new();
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            let site = Site::parse(&r.get::<_, String>(1)?);
            let status = FicStatus::parse(&r.get::<_, String>(4)?).unwrap_or(FicStatus::Unknown);
            let summary: Option<String> = r.get(5)?;
            let updated: Option<String> = r.get(6)?;
            let edits = store::edited_fields(&conn, id)?;
            let look = Look {
                site,
                status,
                gap_open: gap_open(status, summary.as_deref(), &edits),
                updated_ms: updated
                    .as_deref()
                    .and_then(|t| source::date_ms(t, stamp::now_ms()))
                    .unwrap_or(0),
                last_added_at: r.get::<_, Option<i64>>(10)?.unwrap_or(0),
                checked_at: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                tries: r.get::<_, Option<i64>>(8)?.unwrap_or(0),
                gone: r.get::<_, Option<i64>>(9)?.unwrap_or(0) != 0,
            };
            out.push(CheckRow {
                id,
                site,
                number: r.get::<_, String>(2)?,
                title: r.get(3)?,
                look,
            });
        }
        Ok(out)
    }

    /// The book's clean copy is no longer on the site. Its checks wait 30 days.
    pub fn check_missing(&self, id: i64) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let now = stamp::now_ms();
        let conn = self.conn();
        conn.execute(
            "INSERT INTO checks (fic_id, checked_at, gone) VALUES (?1, ?2, 1)
             ON CONFLICT(fic_id) DO UPDATE SET checked_at = excluded.checked_at, gone = 1",
            params![id, now],
        )?;
        Ok(())
    }

    /// Fills the gaps of a book from page facts. Changes only empty or unknown fields the
    /// person has not set. Rebuilds only when something changed.
    pub fn fill_facts(&self, id: i64, fill: &Fill) -> Result<bool> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        self.fill_locked(id, fill)
    }

    fn fill_locked(&self, id: i64, fill: &Fill) -> Result<bool> {
        let changed = {
            let mut conn = self.conn();
            let row = store::fic(&conn, id)?.ok_or(Error::NoFic(id))?;
            let edits = store::edited_fields(&conn, id)?;
            let tx = conn.transaction()?;
            let mut changed = false;
            if let Some(status) = fill.status {
                if row.fic_status == FicStatus::Unknown && !edits.contains("fic_status") {
                    tx.execute(
                        "UPDATE fics SET fic_status = ?2 WHERE id = ?1",
                        params![id, status.as_str()],
                    )?;
                    stamp::set(&tx, id, "fic_status", FILL_STAMP)?;
                    changed = true;
                }
            }
            if let Some(summary) = fill.summary.as_deref() {
                let empty = row.summary.as_deref().is_none_or(|s| s.trim().is_empty());
                if empty && !edits.contains("summary") {
                    tx.execute(
                        "UPDATE fics SET summary = ?2 WHERE id = ?1",
                        params![id, summary],
                    )?;
                    stamp::set(&tx, id, "summary", FILL_STAMP)?;
                    changed = true;
                }
            }
            if let Some(updated) = fill.updated.as_deref() {
                if row.updated.as_deref().is_none_or(|s| s.trim().is_empty()) {
                    tx.execute(
                        "UPDATE fics SET updated = ?2 WHERE id = ?1",
                        params![id, updated],
                    )?;
                    stamp::set(&tx, id, "updated", FILL_STAMP)?;
                    changed = true;
                }
            }
            tx.commit()?;
            changed
        };
        if changed {
            self.rebuild_locked(id, None)?;
        }
        Ok(changed)
    }

    /// Which fields a check filled and that have not been replaced since.
    pub(crate) fn filled_fields(&self, id: i64) -> Result<Filled> {
        let conn = self.conn();
        Ok(Filled {
            status: stamp::get(&conn, id, "fic_status")? == FILL_STAMP,
            summary: stamp::get(&conn, id, "summary")? == FILL_STAMP,
            updated: stamp::get(&conn, id, "updated")? == FILL_STAMP,
        })
    }

    /// A book checked on AO3. `new_book` is the EPUB built from the page. Same chapters:
    /// fill only. More chapters on the same text: the new book becomes the current one.
    /// Changed or fewer chapters: a newer copy is offered, once, unless the person declined
    /// this text before.
    pub fn check_ao3(&self, id: i64, new_book: &[u8]) -> Result<CheckResult> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let now = stamp::now_ms();
        let (result, added) = match self.check_ao3_locked(id, new_book) {
            Ok(r) => r,
            Err(_) => (CheckResult::Cannot, 0),
        };
        self.finish_locked(id, now, added)?;
        Ok(result)
    }

    fn check_ao3_locked(&self, id: i64, new_book: &[u8]) -> Result<(CheckResult, usize)> {
        let prepared = match build::prepare(new_book, &Options::default(), &Answers::default()) {
            Ok(p) => p,
            Err(_) => return Ok((CheckResult::Cannot, 0)),
        };
        let old = story_texts(&self.story_before_fixes(id)?)?;
        let new = story_texts(&prepared.clean)?;
        let shared = old.len().min(new.len());
        let same_so_far = (0..shared).all(|i| same_text(&old[i], &new[i]));
        if same_so_far && new.len() == old.len() {
            let fill = Fill::from_page(
                status_text(prepared.fic_status),
                prepared.summary.clone(),
                prepared.updated.clone(),
            );
            let changed = self.fill_locked(id, &fill)?;
            if let Some(number) = &prepared.identity.number {
                let found: Vec<_> = prepared
                    .series
                    .iter()
                    .map(|s| (number.clone(), s.clone()))
                    .collect();
                self.series_found(&found)?;
            }
            return Ok((
                if changed {
                    CheckResult::Filled
                } else {
                    CheckResult::Same
                },
                0,
            ));
        }
        if same_so_far && new.len() > old.len() {
            let added = new.len() - old.len();
            self.take_original_locked(id, new_book)?;
            return Ok((CheckResult::Added(added), added));
        }
        // Changed or fewer chapters: the person decides.
        let hash = story_hash(&new);
        if self.declined_hash(id)?.as_deref() == Some(hash.as_str()) {
            return Ok((CheckResult::Same, 0));
        }
        let sha = files::sha256_hex(new_book);
        if self.pending_for(&sha)? {
            return Ok((CheckResult::Same, 0));
        }
        match self.import_bytes(new_book) {
            Ok(ImportOutcome::NewerCopy { .. }) => Ok((CheckResult::Asks, 0)),
            _ => Ok((CheckResult::Same, 0)),
        }
    }

    /// A book checked on FF.net. `first_text` is the story text of the first page, which
    /// must be our last chapter. `added` are the chapters after it, in order, as (title,
    /// body markup). Adds them to the current original and fills the gaps.
    pub fn check_ffnet(
        &self,
        id: i64,
        first_text: &str,
        added: &[(String, String)],
        fill: &Fill,
    ) -> Result<CheckResult> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let now = stamp::now_ms();
        let (result, n) = match self.check_ffnet_locked(id, first_text, added, fill) {
            Ok(r) => r,
            Err(_) => (CheckResult::Cannot, 0),
        };
        self.finish_locked(id, now, n)?;
        Ok(result)
    }

    fn check_ffnet_locked(
        &self,
        id: i64,
        first_text: &str,
        added: &[(String, String)],
        fill: &Fill,
    ) -> Result<(CheckResult, usize)> {
        let old = story_texts(&self.story_before_fixes(id)?)?;
        let Some(last) = old.last() else {
            return Ok((CheckResult::Cannot, 0));
        };
        if overlap(&runs(last), &runs(first_text)) < SAME_PAGE {
            return Ok((CheckResult::Cannot, 0));
        }
        if added.is_empty() {
            let changed = self.fill_locked(id, fill)?;
            return Ok((
                if changed {
                    CheckResult::Filled
                } else {
                    CheckResult::Same
                },
                0,
            ));
        }
        let original = self
            .current_original_bytes(id)
            .ok_or_else(|| Error::Invalid("The original copy of this book is missing.".into()))?;
        let grown = archive_core::append::append_chapters(&original, added)?;
        self.take_original_locked(id, &grown)?;
        self.fill_locked(id, fill)?;
        Ok((CheckResult::Added(added.len()), added.len()))
    }

    /// Stores a new original as the current one. The old original is kept on disk.
    pub(crate) fn take_original_locked(&self, id: i64, bytes: &[u8]) -> Result<()> {
        let sha = files::sha256_hex(bytes);
        write_atomic(&self.layout.original(&sha), bytes)?;
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            tx.execute(
                "UPDATE originals SET current = 0 WHERE fic_id = ?1",
                params![id],
            )?;
            let known = tx
                .query_row(
                    "SELECT 1 FROM originals WHERE sha256 = ?1",
                    params![sha],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if known {
                tx.execute(
                    "UPDATE originals SET current = 1, fic_id = ?2 WHERE sha256 = ?1",
                    params![sha, id],
                )?;
            } else {
                tx.execute(
                    "INSERT INTO originals (fic_id, sha256, added_at, current) VALUES (?1, ?2, ?3, 1)",
                    params![id, sha, now_iso()],
                )?;
            }
            // A check chose this copy, the same as a person choosing it.
            let at = stamp::next(&tx)?;
            stamp::set(&tx, id, "original", at)?;
            tx.commit()?;
        }
        self.rebuild_locked(id, None)
    }

    /// Records a finished check: when it ran, how many tries a gap has had, and the
    /// chapters it added. A book that was Read goes back to Reading when chapters arrive.
    fn finish_locked(&self, id: i64, now: i64, added: usize) -> Result<()> {
        let mut conn = self.conn();
        let row = store::fic(&conn, id)?.ok_or(Error::NoFic(id))?;
        let edits = store::edited_fields(&conn, id)?;
        let gap = gap_open(row.fic_status, row.summary.as_deref(), &edits);
        let tx = conn.transaction()?;
        let (tries, new_chapters, last_added): (i64, i64, i64) = tx
            .query_row(
                "SELECT tries, new_chapters, last_added_at FROM checks WHERE fic_id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .unwrap_or((0, 0, 0));
        let tries = if gap { tries + 1 } else { 0 };
        let new_chapters = new_chapters + added as i64;
        let last_added = if added > 0 { now } else { last_added };
        tx.execute(
            "INSERT INTO checks (fic_id, checked_at, tries, new_chapters, gone, last_added_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5)
             ON CONFLICT(fic_id) DO UPDATE SET checked_at = excluded.checked_at,
                tries = excluded.tries, new_chapters = excluded.new_chapters,
                gone = 0, last_added_at = excluded.last_added_at",
            params![id, now, tries, new_chapters, last_added],
        )?;
        if added > 0 && row.reading_status == ReadingStatus::Read {
            tx.execute(
                "UPDATE fics SET reading_status = 'reading' WHERE id = ?1",
                params![id],
            )?;
            let at = stamp::next(&tx)?;
            stamp::set(&tx, id, "reading_status", at)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The hash of the text a person declined. `None` when none was declined.
    pub(crate) fn declined_hash(&self, id: i64) -> Result<Option<String>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT declined FROM checks WHERE fic_id = ?1",
                params![id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }

    /// Records that the person kept their copy of this text, so it is not asked again.
    pub(crate) fn set_declined(&self, id: i64, hash: &str) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO checks (fic_id, declined) VALUES (?1, ?2)
             ON CONFLICT(fic_id) DO UPDATE SET declined = excluded.declined",
            params![id, hash],
        )?;
        Ok(())
    }

    fn pending_for(&self, sha: &str) -> Result<bool> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT 1 FROM pending_copies WHERE sha256 = ?1",
                params![sha],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// The story with its notes cut, but without typo fixes and the person's own edits. The
    /// site has the author's text, so that is what it is compared with. Otherwise every fix
    /// would look like a chapter the author changed.
    fn story_before_fixes(&self, id: i64) -> Result<Vec<u8>> {
        let snap = {
            let conn = self.conn();
            crate::rebuild::snapshot(&conn, id)?
        };
        let original = self
            .current_original_bytes(id)
            .ok_or_else(|| Error::Invalid("The original copy of this book is missing.".into()))?;
        Ok(build::prepare(&original, &snap.options, &snap.answers)?.clean)
    }

    /// Whether an FF.net page's story text is the last chapter we hold. The app asks this
    /// before it fetches anything more, so a shifted story is not added to.
    pub fn page_is_last_chapter(&self, id: i64, page_text: &str) -> Result<bool> {
        let old = story_texts(&self.story_before_fixes(id)?)?;
        Ok(old
            .last()
            .is_some_and(|last| overlap(&runs(last), &runs(page_text)) >= SAME_PAGE))
    }

    /// The bytes of a book's current original, or `None` when it cannot be read.
    pub(crate) fn current_original_bytes(&self, id: i64) -> Option<Vec<u8>> {
        let sha = {
            let conn = self.conn();
            store::current_sha(&conn, id).ok().flatten()?
        };
        std::fs::read(self.layout.original(&sha)).ok()
    }
}

/// The status text a book gives a page: "Complete" or "In-Progress".
fn status_text(status: FicStatus) -> Option<&'static str> {
    match status {
        FicStatus::Finished => Some("Complete"),
        FicStatus::Ongoing => Some("In-Progress"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = DAY_MS;
    const NOW: i64 = 1_798_329_600_000; // 2026-12-27 UTC, in ms

    fn look(site: Site, status: FicStatus) -> Look {
        Look {
            site,
            status,
            gap_open: false,
            updated_ms: 0,
            last_added_at: 0,
            checked_at: NOW - DAY * 2,
            tries: 0,
            gone: false,
        }
    }

    #[test]
    fn a_gap_on_the_pc_is_due_at_once_then_later_each_time() {
        let mut l = look(Site::Ffnet, FicStatus::Finished);
        l.gap_open = true;
        l.checked_at = 0;
        l.tries = 0;
        assert!(is_due(&l, NOW, true, false), "first try is due at once");
        l.checked_at = NOW - DAY / 2;
        l.tries = 1;
        assert!(
            !is_due(&l, NOW, true, false),
            "not a day since the last look"
        );
        l.checked_at = NOW - DAY;
        assert!(is_due(&l, NOW, true, false), "a day after the first look");
        l.tries = 2;
        l.checked_at = NOW - 6 * DAY;
        assert!(!is_due(&l, NOW, true, false));
        l.checked_at = NOW - 7 * DAY;
        assert!(
            is_due(&l, NOW, true, false),
            "seven days after the second look"
        );
        l.tries = 3;
        l.checked_at = NOW - 29 * DAY;
        assert!(!is_due(&l, NOW, true, false));
        l.checked_at = NOW - 30 * DAY;
        assert!(is_due(&l, NOW, true, false), "then every 30 days");
    }

    #[test]
    fn gaps_are_only_looked_for_on_the_pc_and_only_on_ffnet() {
        let mut l = look(Site::Ffnet, FicStatus::Finished);
        l.gap_open = true;
        l.checked_at = 0;
        assert!(
            !is_due(&l, NOW, false, false),
            "a phone does not check gaps"
        );
        let mut ao3 = look(Site::Ao3, FicStatus::Finished);
        ao3.gap_open = true;
        ao3.checked_at = 0;
        assert!(!is_due(&ao3, NOW, true, false), "AO3 gaps are not checked");
    }

    #[test]
    fn an_ongoing_story_is_checked_daily_and_weekly_when_it_is_quiet() {
        let mut l = look(Site::Ao3, FicStatus::Ongoing);
        l.updated_ms = NOW - 30 * DAY;
        l.last_added_at = NOW - 30 * DAY;
        l.checked_at = NOW - DAY;
        assert!(is_due(&l, NOW, true, false), "a day since the last look");
        l.checked_at = NOW - DAY / 2;
        assert!(!is_due(&l, NOW, true, false), "less than a day");
        l.checked_at = NOW - 7 * DAY;
        l.updated_ms = NOW - 400 * DAY;
        l.last_added_at = 0;
        assert!(
            is_due(&l, NOW, true, false),
            "quiet for a year: a week is enough"
        );
        l.checked_at = NOW - 3 * DAY;
        assert!(
            !is_due(&l, NOW, true, false),
            "quiet for a year: not before a week"
        );
    }

    #[test]
    fn a_recent_update_keeps_the_daily_check() {
        let mut l = look(Site::Ffnet, FicStatus::Ongoing);
        l.updated_ms = NOW - 10 * DAY;
        l.checked_at = NOW - 2 * DAY;
        assert!(is_due(&l, NOW, true, false));
        l.last_added_at = NOW - 400 * DAY;
        l.updated_ms = NOW - 400 * DAY;
        assert!(
            !is_due(&l, NOW, true, false),
            "quiet, so two days is not enough"
        );
        l.checked_at = NOW - 7 * DAY;
        assert!(is_due(&l, NOW, true, false), "quiet, so a week is");
    }

    #[test]
    fn a_paired_phone_checks_only_after_two_days() {
        let mut l = look(Site::Ao3, FicStatus::Ongoing);
        l.checked_at = NOW - 47 * 3_600_000;
        assert!(!is_due(&l, NOW, false, true));
        l.checked_at = NOW - 49 * 3_600_000;
        assert!(is_due(&l, NOW, false, true));
    }

    #[test]
    fn an_unpaired_phone_checks_like_the_pc() {
        let mut l = look(Site::Ao3, FicStatus::Ongoing);
        l.updated_ms = NOW - DAY;
        l.checked_at = NOW - DAY;
        assert!(
            is_due(&l, NOW, false, false),
            "active story: a day is enough"
        );
        let mut quiet_story = look(Site::Ao3, FicStatus::Ongoing);
        quiet_story.checked_at = NOW - DAY;
        assert!(
            !is_due(&quiet_story, NOW, false, false),
            "quiet story: a week"
        );
    }

    #[test]
    fn a_finished_story_is_never_due_for_chapters() {
        let l = look(Site::Ao3, FicStatus::Finished);
        assert!(!is_due(&l, NOW, true, false));
    }

    #[test]
    fn a_gone_book_is_checked_every_30_days() {
        let mut l = look(Site::Ao3, FicStatus::Ongoing);
        l.gone = true;
        l.checked_at = NOW - 29 * DAY;
        assert!(!is_due(&l, NOW, true, false));
        l.checked_at = NOW - 30 * DAY;
        assert!(is_due(&l, NOW, true, false));
    }

    #[test]
    fn a_gap_is_missing_status_or_summary_that_the_person_did_not_set() {
        let none = HashSet::new();
        assert!(gap_open(FicStatus::Unknown, None, &none));
        assert!(gap_open(FicStatus::Finished, Some("  "), &none));
        assert!(!gap_open(FicStatus::Finished, Some("A summary."), &none));
        let mut edited = HashSet::new();
        edited.insert("fic_status".to_string());
        edited.insert("summary".to_string());
        assert!(
            !gap_open(FicStatus::Unknown, None, &edited),
            "the person set both"
        );
    }

    #[test]
    fn the_same_text_allows_a_few_small_changes_and_no_more() {
        let a = "Mara lit the lamp at the quay and watched the boats come in one by one";
        let b = "Mara lit the lamp at the quay and watched the boats come in one by one.";
        assert!(same_text(a, b), "punctuation does not count");
        let c = "Ila counted the crates on the pier while the tide ran out past the stones";
        assert!(!same_text(a, c));
        assert!(same_text("", ""));
        assert!(!same_text("", a));
    }

    #[test]
    fn a_fill_takes_only_what_the_page_says_and_status_words_are_read_as_usual() {
        let f = Fill::from_page(Some("In-Progress"), Some(" Kept. ".into()), None);
        assert_eq!(f.status, Some(FicStatus::Ongoing));
        assert_eq!(f.summary.as_deref(), Some("Kept."));
        let g = Fill::from_page(Some("Complete"), Some("  ".into()), None);
        assert_eq!(g.status, Some(FicStatus::Finished));
        assert_eq!(g.summary, None);
        assert_eq!(Fill::from_page(None, None, None), Fill::default());
    }
}
