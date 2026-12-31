//! Sync between two libraries. Each side exports its state (`export_state`), plans
//! what would change (`plan`), and merges the other side's state (`apply`).
//!
//! Every merge is decided from the two states alone, so the result does not depend on
//! which side runs first. A fic is merged under the work lock, one fic at a time, so
//! the app stays usable during a sync. Originals are received and checked before any
//! lock is taken; a fic whose original is missing is skipped and tried next time.

use crate::build::{self, NO_AUTHOR, NO_TITLE};
use crate::colour;
use crate::error::{Error, Result};
use crate::files::{self, format_unix, sha256_hex, write_atomic};
use crate::import::{seed_for, MAX_BYTES};
use crate::stamp;
use crate::store::{self, FicRow};
use crate::types::{FicStatus, ReadingStatus, RemovalAsk, Site};
use crate::Library;
use archive_core::{Answers, Options};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

/// A value with the stamp of the last person's change to it. Stamp 0 = never changed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Stamped {
    pub value: String,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerState {
    /// "cut", "keep", or "none" for an answer that was undone.
    pub decision: String,
    pub at: i64,
}

/// The reading spot of a book, as the other side has it. The newest `at` wins.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpotState {
    pub chapter: i64,
    pub block: i64,
    #[serde(rename = "char")]
    pub ch: i64,
    pub text: String,
    pub progress: f64,
    pub at: i64,
}

/// A bookmark as the other side has it. A removed bookmark stays as a row, so the
/// removal can reach devices that never saw the bookmark.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkState {
    pub id: String,
    pub chapter: i64,
    pub block: i64,
    #[serde(rename = "char")]
    pub ch: i64,
    pub text: String,
    pub note: Option<String>,
    pub created_at: String,
    pub at: i64,
    #[serde(default)]
    pub removed: bool,
}

/// One book as the other side sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FicState {
    pub uid: String,
    pub site: String,
    pub number: Option<String>,
    pub added_at: String,
    pub removed: bool,
    /// Stamp of the removal; 0 when the book is not removed.
    pub removed_at: i64,
    /// Every original this side keeps, for matching by file.
    pub shas: Vec<String>,
    /// The original the book is built from.
    pub current: String,
    pub current_at: i64,
    pub current_chapters: i64,
    pub current_words: i64,
    pub title: Stamped,
    pub author: Stamped,
    pub pairing: Stamped,
    pub summary: Stamped,
    pub fic_status: Stamped,
    pub reading_status: Stamped,
    /// Where the person says the book is from, as `site|link`; empty when they never said. Older
    /// versions do not send it.
    #[serde(default)]
    pub source: Stamped,
    /// JSON array of fandom names, in order.
    pub fandoms: Stamped,
    pub answers: BTreeMap<String, AnswerState>,
    /// The reading spot. Older versions do not send it.
    #[serde(default)]
    pub spot: Option<SpotState>,
    /// Bookmarks, removed ones included. Older versions do not send them.
    #[serde(default)]
    pub bookmarks: Vec<BookmarkState>,
    /// When the book was last checked, in ms. Older versions do not send it.
    #[serde(default)]
    pub checked_at: i64,
    /// Chapters a check added since the reader was last opened.
    #[serde(default)]
    pub new_chapters: i64,
    /// The book was not found on its site at the last look.
    #[serde(default)]
    pub gone: bool,
    /// When chapters were last added, in ms; 0 when never.
    #[serde(default)]
    pub last_added_at: i64,
    /// The reader's own changes, removed ones included. Older versions do not send them.
    #[serde(default)]
    pub edits: Vec<EditState>,
}

/// A change the person made in the reader, as the other side has it. A removed change
/// stays as a row, so the removal can reach devices that never saw the change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditState {
    pub id: String,
    pub everywhere: bool,
    pub chapter: i64,
    pub nth: i64,
    pub old: String,
    pub new: String,
    pub made_at: i64,
    pub at: i64,
    #[serde(default)]
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FandomState {
    pub name: String,
    pub colour: String,
    pub at: i64,
}

/// Everything one side sends about its library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryState {
    pub device_id: String,
    pub device_name: String,
    pub fics: Vec<FicState>,
    pub fandoms: Vec<FandomState>,
    /// Fandoms shown as one. Older versions do not send them.
    #[serde(default)]
    pub merges: Vec<MergeState>,
    /// The choice about Canadian spelling. Older versions do not send it.
    #[serde(default)]
    pub spelling: Option<SpellingState>,
}

/// Whether American spelling is shown as Canadian, and when that was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellingState {
    pub canadian: bool,
    pub at: i64,
}

/// One fandom merged into another, or taken out again when `into` is empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeState {
    pub name: String,
    pub into: String,
    pub at: i64,
}

/// What `apply` would do, counted before anything changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// Originals to receive from the other side, by sha256.
    pub needed_originals: Vec<String>,
    pub new_fics: usize,
    pub changed_fics: usize,
    pub asks: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyReport {
    pub added: usize,
    pub changed: usize,
    pub asks_added: usize,
    pub asks_cleared: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
    /// Books whose spot or bookmarks changed. Nothing is rebuilt and the counts above do
    /// not include these; the page is only asked to refresh.
    #[serde(default)]
    pub quiet: usize,
}

/// Whether the other side's value wins. Newer stamp wins; equal stamps go to the larger
/// value by bytes. Two zero stamps never merge: the value then follows the original.
fn stamped_wins(local: &Stamped, remote: &Stamped) -> bool {
    if remote.at == 0 && local.at == 0 {
        return false;
    }
    if remote.at != local.at {
        return remote.at > local.at;
    }
    remote.value > local.value
}

/// Whether the other side's version of a reader change wins. The newer stamp wins; on a tie
/// a removal wins, then the larger new text, so both sides agree.
fn edit_wins(remote: &EditState, local: Option<&EditState>) -> bool {
    let Some(l) = local else {
        return true;
    };
    if remote.at != l.at {
        return remote.at > l.at;
    }
    if remote.removed != l.removed {
        return remote.removed;
    }
    remote.new > l.new
}

/// Ties between two spots with the same stamp go to the larger place, so both sides agree.
fn spot_order(s: &SpotState) -> (i64, i64, i64, &str) {
    (s.chapter, s.block, s.ch, s.text.as_str())
}

/// Whether the other side's original becomes the current one. Newer choice first; then
/// more chapters, more words, and the larger sha256.
fn original_wins(local: &FicState, remote: &FicState) -> bool {
    if remote.current.is_empty() || remote.current == local.current {
        return false;
    }
    if remote.current_at != local.current_at {
        return remote.current_at > local.current_at;
    }
    if remote.current_chapters != local.current_chapters {
        return remote.current_chapters > local.current_chapters;
    }
    if remote.current_words != local.current_words {
        return remote.current_words > local.current_words;
    }
    remote.current > local.current
}

/// Whether a local and a remote book are the same one, by one rule.
type SameBook<'a> = dyn Fn(&FicState, &FicState) -> bool + 'a;

/// Pairs each remote book with the local book that is the same one, removed or not. Rules in
/// order: same uid, same site and number, same sha256 of any original, same title and author.
/// Each book is paired at most once, and a stronger rule goes first for every book, so two
/// books that only look alike never become one. A removed book on either side still pairs,
/// so a removal is never taken for a new book.
fn match_all(entries: &[(i64, FicState)], remote: &[FicState]) -> Vec<Option<usize>> {
    let mut out: Vec<Option<usize>> = vec![None; remote.len()];
    let mut taken = vec![false; entries.len()];
    // Both sides go through books in uid order, so both make the same pairs.
    let mut ls: Vec<usize> = (0..entries.len()).collect();
    ls.sort_by(|a, b| entries[*a].1.uid.cmp(&entries[*b].1.uid));
    let mut rs: Vec<usize> = (0..remote.len()).collect();
    rs.sort_by(|a, b| remote[*a].uid.cmp(&remote[*b].uid));
    let named = |s: &Stamped, none: &str| !s.value.is_empty() && s.value != none;
    let name_of = |f: &FicState| {
        (named(&f.title, NO_TITLE) && named(&f.author, NO_AUTHOR))
            .then(|| (f.title.value.to_lowercase(), f.author.value.to_lowercase()))
    };
    let numbered = |f: &FicState| f.site != "other" && f.number.is_some();
    let rules: [&SameBook; 4] = [
        &|l, r| l.uid == r.uid,
        &|l, r| numbered(r) && l.site == r.site && l.number == r.number,
        &|l, r| l.shas.iter().any(|s| r.shas.contains(s)),
        // Two stories with different numbers on one site are two stories, whatever their names.
        &|l, r| {
            !(numbered(l) && numbered(r) && l.site == r.site)
                && name_of(r).is_some()
                && name_of(l) == name_of(r)
        },
    ];
    for rule in rules {
        for &r in &rs {
            if out[r].is_some() {
                continue;
            }
            let found = ls
                .iter()
                .copied()
                .find(|&l| !taken[l] && rule(&entries[l].1, &remote[r]));
            if let Some(l) = found {
                taken[l] = true;
                out[r] = Some(l);
            }
        }
    }
    out
}

fn deleted_states(conn: &Connection) -> Result<Vec<(i64, FicState)>> {
    let mut stmt = conn.prepare("SELECT fic_id, state FROM deleted ORDER BY fic_id")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(id, json)| Ok((-id, serde_json::from_str(&json)?)))
        .collect()
}

/// The part of a book's state that a merge can change. Matching keys and the
/// originals each side keeps are left out; they are not merged.
fn merge_view(f: &FicState) -> FicState {
    let mut v = f.clone();
    v.shas.clear();
    v.added_at.clear();
    v.uid.clear();
    // Spots and bookmarks move on their own; a change to them is not a change to the book.
    v.spot = None;
    v.bookmarks.clear();
    // Checks run on each side and are not a change to the book. Their merge is quiet too.
    v.checked_at = 0;
    v.new_chapters = 0;
    v.gone = false;
    v.last_added_at = 0;
    v
}

fn fandom_names(s: &Stamped) -> Vec<String> {
    serde_json::from_str(&s.value).unwrap_or_default()
}

fn ensure_fandom(conn: &Connection, name: &str, info: Option<&FandomState>) -> Result<i64> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM fandoms WHERE name = ?1 COLLATE NOCASE",
            params![name],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let remote_colour = info.and_then(|f| colour::normalize(&f.colour));
    let colour_hex = match remote_colour {
        Some(c) => c,
        None => {
            let used = store::fandom_colours(conn)?;
            colour::pick_for(name, &used).to_string()
        }
    };
    let at = info.map(|f| f.at).unwrap_or(0);
    conn.execute(
        "INSERT INTO fandoms (name, colour, colour_set_by_user, stamp) VALUES (?1, ?2, ?3, ?4)",
        params![name, colour_hex, (at > 0) as i64, at],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Accepts a received original only when it is the sha it was asked for, is not too big
/// and opens as a book, the same checks an import makes.
fn check_received(sha: &str, bytes: &[u8]) -> Result<()> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Error::Invalid(
            "A received book is larger than 200 MB.".into(),
        ));
    }
    if sha256_hex(bytes) != sha {
        return Err(Error::Invalid(
            "A received book did not match its checksum.".into(),
        ));
    }
    archive_core::epub::Epub::open(bytes)
        .map_err(|_| Error::Invalid("A received book could not be read.".into()))?;
    Ok(())
}

impl Library {
    pub fn device_id(&self) -> Result<String> {
        let conn = self.conn();
        Ok(stamp::get_meta(&conn, "device_id")?.unwrap_or_default())
    }

    pub fn device_name(&self) -> Result<String> {
        let conn = self.conn();
        Ok(stamp::get_meta(&conn, "device_name")?.unwrap_or_else(|| "This device".into()))
    }

    /// The name other devices show for this one. Plain text, at most 60 characters.
    pub fn set_device_name(&self, name: &str) -> Result<()> {
        let clean: String = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let clean: String = clean.chars().take(60).collect();
        if clean.is_empty() {
            return Err(Error::Invalid("The device name cannot be empty.".into()));
        }
        let conn = self.conn();
        stamp::set_meta(&conn, "device_name", &clean)
    }

    /// Removals on other devices that are waiting for an answer here.
    pub fn removal_asks(&self) -> Result<Vec<RemovalAsk>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT a.fic_id, f.title, f.author, a.from_name, a.removed_at FROM asks a JOIN fics f ON f.id = a.fic_id ORDER BY a.fic_id",
        )?;
        let rows = stmt.query_map([], |r| {
            let at: i64 = r.get(4)?;
            Ok(RemovalAsk {
                fic_id: r.get(0)?,
                title: r.get(1)?,
                author: r.get(2)?,
                from_name: r.get(3)?,
                removed_at: (at > 0).then(|| format_unix(at / 1000)),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Answers a removal ask. `remove` removes the book here too. Otherwise the book stays,
    /// and that removal is not asked about again unless it is put back and removed again.
    pub fn answer_removal(&self, fic_id: i64, remove: bool) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let (uid, at) = {
            let conn = self.conn();
            let row = store::fic(&conn, fic_id)?.ok_or(Error::NoFic(fic_id))?;
            let at: Option<i64> = conn
                .query_row(
                    "SELECT removed_at FROM asks WHERE fic_id = ?1",
                    params![fic_id],
                    |r| r.get(0),
                )
                .optional()?;
            let at = at.ok_or_else(|| {
                Error::Invalid("That book has no removal waiting for an answer.".into())
            })?;
            (row.uid, at)
        };
        if remove {
            self.remove_fic(fic_id)?;
        } else {
            let conn = self.conn();
            conn.execute(
                "INSERT OR REPLACE INTO kept_removals (fic_uid, removed_at) VALUES (?1, ?2)",
                params![uid, at],
            )?;
        }
        let conn = self.conn();
        conn.execute("DELETE FROM asks WHERE fic_id = ?1", params![fic_id])?;
        Ok(())
    }

    fn state_of_row(&self, conn: &Connection, row: &FicRow) -> Result<FicState> {
        let id = row.id;
        let shas: Vec<String> = {
            let mut stmt =
                conn.prepare("SELECT sha256 FROM originals WHERE fic_id = ?1 ORDER BY sha256")?;
            let rows = stmt.query_map(params![id], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let stamped = |field: &str, value: String| -> Result<Stamped> {
            Ok(Stamped {
                value,
                at: stamp::get(conn, id, field)?,
            })
        };
        let names: Vec<String> = store::stored_fandoms_of(conn, id)?
            .into_iter()
            .map(|f| f.name)
            .collect();
        let answers = store::answer_rows(conn, id)?
            .into_iter()
            .map(|(k, d, at)| (k, AnswerState { decision: d, at }))
            .collect();
        let removed_at = if row.removed {
            stamp::get(conn, id, "removed")?
        } else {
            0
        };
        let spot = conn
            .query_row(
                "SELECT chapter, block, char, text, progress, at FROM spots WHERE fic_id = ?1",
                params![id],
                |r| {
                    Ok(SpotState {
                        chapter: r.get(0)?,
                        block: r.get(1)?,
                        ch: r.get(2)?,
                        text: r.get(3)?,
                        progress: r.get(4)?,
                        at: r.get(5)?,
                    })
                },
            )
            .optional()?;
        let bookmarks = {
            let mut stmt = conn.prepare(
                "SELECT id, chapter, block, char, text, note, created_at, at, removed FROM bookmarks WHERE fic_id = ?1 ORDER BY id",
            )?;
            let rows = stmt.query_map(params![id], |r| {
                Ok(BookmarkState {
                    id: r.get(0)?,
                    chapter: r.get(1)?,
                    block: r.get(2)?,
                    ch: r.get(3)?,
                    text: r.get(4)?,
                    note: r.get(5)?,
                    created_at: r.get(6)?,
                    at: r.get(7)?,
                    removed: r.get::<_, i64>(8)? != 0,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let edits = store::edits_of(conn, id)?
            .into_iter()
            .map(|e| EditState {
                id: e.id,
                everywhere: e.everywhere,
                chapter: e.chapter,
                nth: e.nth,
                old: e.old,
                new: e.new,
                made_at: e.made_at,
                at: e.at,
                removed: e.removed,
            })
            .collect();
        let (checked_at, new_chapters, gone, last_added_at): (i64, i64, i64, i64) = conn
            .query_row(
                "SELECT checked_at, new_chapters, gone, last_added_at FROM checks WHERE fic_id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .unwrap_or((0, 0, 0, 0));
        Ok(FicState {
            uid: row.uid.clone(),
            site: row.site.as_str().to_string(),
            number: row.site_number.clone(),
            added_at: row.added_at.clone(),
            removed: row.removed,
            removed_at,
            shas,
            current: store::current_sha(conn, id)?.unwrap_or_default(),
            current_at: stamp::get(conn, id, "original")?,
            current_chapters: row.chapters,
            current_words: row.words,
            title: stamped("title", row.title.clone())?,
            author: stamped("author", row.author.clone())?,
            pairing: stamped("pairing", row.pairing.clone().unwrap_or_default())?,
            summary: stamped("summary", row.summary.clone().unwrap_or_default())?,
            fic_status: stamped("fic_status", row.fic_status.as_str().to_string())?,
            reading_status: stamped("reading_status", row.reading_status.as_str().to_string())?,
            source: {
                let mut s = stamped(
                    "source",
                    format!(
                        "{}|{}",
                        row.site.as_str(),
                        row.source_url.as_deref().unwrap_or("")
                    ),
                )?;
                if s.at == 0 {
                    s.value.clear();
                }
                s
            },
            fandoms: stamped("fandoms", serde_json::to_string(&names)?)?,
            answers,
            spot,
            bookmarks,
            checked_at,
            new_chapters,
            gone: gone != 0,
            last_added_at,
            edits,
        })
    }

    /// Every book with its id, and the ones deleted for good as removed books. Those have
    /// their old id below zero, as there is no row for it.
    fn export_entries(&self) -> Result<Vec<(i64, FicState)>> {
        let conn = self.conn();
        let rows = store::all_fics(&conn)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            out.push((row.id, self.state_of_row(&conn, row)?));
        }
        out.extend(deleted_states(&conn)?);
        Ok(out)
    }

    fn state_of(&self, id: i64) -> Result<FicState> {
        let conn = self.conn();
        let row = store::fic(&conn, id)?.ok_or(Error::NoFic(id))?;
        self.state_of_row(&conn, &row)
    }

    /// Deletes a removed book for good: its files, answers, edits, reading spot and bookmarks.
    /// Only what a sync needs to know it again is kept.
    pub fn delete_fic(&self, id: i64) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = self.state_of(id)?;
        if !state.removed {
            return Err(Error::Invalid(
                "Remove the fic from the library first.".into(),
            ));
        }
        state.answers.clear();
        state.edits.clear();
        state.bookmarks.clear();
        state.spot = None;
        state.summary.value.clear();
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT OR REPLACE INTO deleted (fic_id, state) VALUES (?1, ?2)",
                params![id, serde_json::to_string(&state)?],
            )?;
            tx.execute("DELETE FROM fics WHERE id = ?1", params![id])?;
            tx.commit()?;
        }
        // Files last: with the row gone nothing reads them, so one that stays does no harm.
        self.bump_build(id);
        *self.reader.lock().unwrap_or_else(|e| e.into_inner()) = None;
        for sha in &state.shas {
            let _ = files::remove_if_there(&self.layout.original(sha));
        }
        let _ = files::remove_if_there(&self.layout.clean(id));
        let mine = format!("{id}-");
        for entry in fs::read_dir(self.layout.covers_dir())?.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&mine) {
                let _ = files::remove_if_there(&entry.path());
            }
        }
        Ok(())
    }

    /// A book that was deleted for good is added again: other devices may send it too.
    pub(crate) fn forget_deleted(
        &self,
        identity: &crate::source::Identity,
        title: &str,
        author: &str,
        sha: &str,
    ) -> Result<()> {
        let conn = self.conn();
        let named = title != NO_TITLE && author != NO_AUTHOR;
        for (id, s) in deleted_states(&conn)? {
            let same = (identity.site.as_str() != "other"
                && identity.number.is_some()
                && s.site == identity.site.as_str()
                && s.number == identity.number)
                || s.shas.iter().any(|x| x == sha)
                || (named
                    && s.title.value.to_lowercase() == title.to_lowercase()
                    && s.author.value.to_lowercase() == author.to_lowercase());
            if same {
                conn.execute("DELETE FROM deleted WHERE fic_id = ?1", params![-id])?;
            }
        }
        Ok(())
    }

    /// This library's state, as the other side needs it.
    pub fn export_state(&self) -> Result<LibraryState> {
        let fics = self.export_entries()?.into_iter().map(|(_, s)| s).collect();
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT DISTINCT f.name, f.colour, f.stamp FROM fandoms f WHERE EXISTS(SELECT 1 FROM fic_fandoms ff WHERE ff.fandom_id = f.id) OR EXISTS(SELECT 1 FROM fandom_merges m WHERE m.into_name = f.name COLLATE NOCASE) ORDER BY f.name COLLATE NOCASE",
        )?;
        let fandoms = stmt
            .query_map([], |r| {
                Ok(FandomState {
                    name: r.get(0)?,
                    colour: r.get(1)?,
                    at: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(LibraryState {
            device_id: stamp::get_meta(&conn, "device_id")?.unwrap_or_default(),
            device_name: stamp::get_meta(&conn, "device_name")?
                .unwrap_or_else(|| "This device".into()),
            fics,
            fandoms,
            merges: store::merge_rows(&conn)?
                .into_iter()
                .map(|m| MergeState {
                    name: m.name,
                    into: m.into,
                    at: m.at,
                })
                .collect(),
            spelling: {
                let (canadian, at) = crate::typos::spelling_of(&conn)?;
                Some(SpellingState { canadian, at })
            },
        })
    }

    /// The bytes of an original this library keeps, for the other side to receive.
    /// `None` for a sha this library does not hold.
    pub fn original_bytes(&self, sha: &str) -> Option<Vec<u8>> {
        let known: Option<i64> = {
            let conn = self.conn();
            conn.query_row(
                "SELECT 1 FROM originals WHERE sha256 = ?1",
                params![sha],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        };
        known?;
        fs::read(self.layout.original(sha)).ok()
    }

    /// What `apply` would do with `remote`. Reads only.
    pub fn plan(&self, remote: &LibraryState) -> Result<Plan> {
        let entries = self.export_entries()?;
        let mut plan = Plan::default();
        let mut needed: BTreeSet<String> = BTreeSet::new();
        let pairs = match_all(&entries, &remote.fics);
        for (rf, pair) in remote.fics.iter().zip(pairs) {
            match pair {
                None => {
                    if rf.removed {
                        continue;
                    }
                    plan.new_fics += 1;
                    if !self.layout.original(&rf.current).exists() {
                        needed.insert(rf.current.clone());
                    }
                }
                Some(i) => {
                    let l = &entries[i].1;
                    if rf.removed && !l.removed {
                        if !self.is_kept(&l.uid, &rf.uid, rf.removed_at)? {
                            plan.asks += 1;
                        }
                        continue;
                    }
                    if rf.removed || l.removed {
                        continue;
                    }
                    if original_wins(l, rf) && !self.layout.original(&rf.current).exists() {
                        needed.insert(rf.current.clone());
                    }
                    if merge_view(l) != merge_view(rf) {
                        plan.changed_fics += 1;
                    }
                }
            }
        }
        plan.needed_originals = needed.into_iter().collect();
        Ok(plan)
    }

    fn is_kept(&self, uid_a: &str, uid_b: &str, removed_at: i64) -> Result<bool> {
        let conn = self.conn();
        let kept: Option<i64> = conn
            .query_row(
                "SELECT removed_at FROM kept_removals WHERE fic_uid = ?1 OR fic_uid = ?2",
                params![uid_a, uid_b],
                |r| r.get(0),
            )
            .optional()?;
        Ok(kept == Some(removed_at))
    }

    /// Checks one received original and keeps it on disk. Nothing is written to the
    /// database here, so it runs without the work lock.
    fn store_received(&self, sha: &str, bytes: &[u8]) -> Result<()> {
        check_received(sha, bytes)?;
        write_atomic(&self.layout.original(sha), bytes)
    }

    /// Merges `remote` into this library. `originals` gives the bytes of a sha256 when
    /// the other side has it; it is asked only for what `plan` needs.
    pub fn apply(
        &self,
        remote: &LibraryState,
        originals: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<ApplyReport> {
        self.apply_with(remote, originals, &|_, _| {})
    }

    /// Like `apply`, and tells `progress` how many steps of how many are done.
    pub fn apply_with(
        &self,
        remote: &LibraryState,
        originals: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
        progress: &dyn Fn(usize, usize),
    ) -> Result<ApplyReport> {
        let plan = self.plan(remote)?;
        // Receiving a book and building it are one step each.
        let files = plan.needed_originals.len();
        let total = files + plan.new_fics + plan.changed_fics;
        progress(0, total);
        for (n, sha) in plan.needed_originals.iter().enumerate() {
            if let Some(bytes) = originals(sha) {
                // A bad file is not kept; the fics that need it are skipped below.
                let _ = self.store_received(sha, &bytes);
            }
            progress(n + 1, total);
        }
        let mut report = ApplyReport::default();
        if let Err(e) = self.take_merges(remote, &mut report) {
            report.errors.push(e.to_string());
        }
        if let Err(e) = self.take_spelling(remote) {
            report.errors.push(e.to_string());
        }
        for f in &remote.fandoms {
            if let Err(e) = self.merge_fandom(f, &mut report) {
                report.errors.push(e.to_string());
            }
        }
        let entries = self.export_entries()?;
        let pairs = match_all(&entries, &remote.fics);
        for (rf, pair) in remote.fics.iter().zip(pairs) {
            let local = pair.map(|i| entries[i].0);
            if let Err(e) =
                self.merge_fic(local, rf, &remote.device_name, &remote.fandoms, &mut report)
            {
                report.skipped += 1;
                report.errors.push(e.to_string());
            }
            progress((files + report.added + report.changed).min(total), total);
        }
        // The report travels to the other device, so it stays short.
        report.errors.truncate(20);
        Ok(report)
    }

    /// Takes the other side's newer choice about Canadian spelling. The books are only marked:
    /// building them all again would hold up the sync.
    fn take_spelling(&self, remote: &LibraryState) -> Result<()> {
        let Some(theirs) = remote.spelling else {
            return Ok(());
        };
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let (on, at) = crate::typos::spelling_of(&tx)?;
        if (theirs.at, theirs.canadian) > (at, on) {
            crate::typos::put_spelling(&tx, theirs.canadian, theirs.at)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Takes the other side's newer fandom merges, and redraws the books that change name.
    fn take_merges(&self, remote: &LibraryState, report: &mut ApplyReport) -> Result<()> {
        if remote.merges.is_empty() {
            return Ok(());
        }
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let changed: Vec<i64> = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let shown = |tx: &Connection| -> Result<Vec<(i64, Vec<String>)>> {
                let mut out = Vec::new();
                for row in store::all_fics(tx)? {
                    let names = store::fandoms_of(tx, row.id)?;
                    out.push((row.id, names.into_iter().map(|f| f.name).collect()));
                }
                Ok(out)
            };
            let before = shown(&tx)?;
            let mine = store::merge_rows(&tx)?;
            for m in &remote.merges {
                let name = crate::source::tidy_title(&m.name);
                let into = crate::source::tidy_title(&m.into);
                if name.is_empty() || name.eq_ignore_ascii_case(&into) {
                    continue;
                }
                let here = mine.iter().find(|x| x.name.eq_ignore_ascii_case(&name));
                if here.is_some_and(|h| (h.at, &h.into) >= (m.at, &into)) {
                    continue;
                }
                if !into.is_empty() {
                    let info = remote
                        .fandoms
                        .iter()
                        .find(|f| f.name.eq_ignore_ascii_case(&into));
                    ensure_fandom(&tx, &into, info)?;
                }
                tx.execute(
                    "INSERT OR REPLACE INTO fandom_merges (name, into_name, at) VALUES (?1, ?2, ?3)",
                    params![name, into, m.at],
                )?;
            }
            let after = shown(&tx)?;
            tx.commit()?;
            before
                .into_iter()
                .zip(after)
                .filter(|(b, a)| b != a)
                .map(|(b, _)| b.0)
                .collect()
        };
        if !changed.is_empty() {
            report.changed += 1;
        }
        for fic in changed {
            self.rebuild_locked(fic, None)?;
        }
        Ok(())
    }

    /// Takes the other side's colour for a fandom when it is newer. Only existing fandoms
    /// are changed here; new ones come in with their fics.
    fn merge_fandom(&self, rf: &FandomState, report: &mut ApplyReport) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let Some(remote_colour) = colour::normalize(&rf.colour) else {
            return Ok(());
        };
        let (fics, colour_changed) = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let found: Option<(i64, String, i64)> = tx
                .query_row(
                    "SELECT id, colour, stamp FROM fandoms WHERE name = ?1 COLLATE NOCASE",
                    params![rf.name],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let Some((id, colour_now, stamp_now)) = found else {
                return Ok(());
            };
            // Automatic colours carry stamp 0 and still follow the tie rule, so both
            // sides settle on the same colour.
            let remote_wins =
                rf.at > stamp_now || (rf.at == stamp_now && remote_colour > colour_now);
            if !remote_wins {
                return Ok(());
            }
            tx.execute(
                "UPDATE fandoms SET colour = ?2, stamp = ?3, colour_set_by_user = ?4 WHERE id = ?1",
                params![id, remote_colour, rf.at, (rf.at > 0) as i64],
            )?;
            let colour_changed = colour_now != remote_colour;
            let fics: Vec<i64> = if colour_changed {
                crate::edit::fics_shown_under(&tx, id)?
            } else {
                Vec::new()
            };
            tx.commit()?;
            (fics, colour_changed)
        };
        if colour_changed {
            report.changed += 1;
        }
        for fic in fics {
            self.rebuild_locked(fic, None)?;
        }
        Ok(())
    }

    fn merge_fic(
        &self,
        matched: Option<i64>,
        rf: &FicState,
        from_name: &str,
        fandom_info: &[FandomState],
        report: &mut ApplyReport,
    ) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let Some(id) = matched else {
            if rf.removed {
                // Removed before the other side ever had it: not brought over.
                return Ok(());
            }
            let Some((id, prepared)) = self.create_from(rf)? else {
                report.skipped += 1;
                return Ok(());
            };
            let mut quiet = false;
            let built = self.state_of(id).and_then(|local| {
                self.merge_live(id, &local, rf, fandom_info)?;
                quiet = self.merge_reader(id, &local, rf, from_name, true)?;
                // With no answers the book just read is already the finished one.
                let ready = rf.answers.is_empty().then_some(prepared);
                self.rebuild_locked(id, ready)
            });
            if let Err(e) = built {
                // Leave no half-made book behind; the original file stays.
                let conn = self.conn();
                let _ = conn.execute("DELETE FROM fics WHERE id = ?1", params![id]);
                return Err(e);
            }
            report.added += 1;
            if quiet {
                report.quiet += 1;
            }
            return Ok(());
        };
        if id < 0 {
            // Deleted for good here. The other device keeps or removes its own copy.
            return Ok(());
        }
        let local = self.state_of(id)?;
        if rf.removed {
            if local.removed {
                if self.clear_ask(id)? {
                    report.asks_cleared += 1;
                }
            } else if !self.is_kept(&local.uid, &rf.uid, rf.removed_at)? {
                let conn = self.conn();
                conn.execute(
                    "INSERT OR REPLACE INTO asks (fic_id, from_name, removed_at) VALUES (?1, ?2, ?3)",
                    params![id, from_name, rf.removed_at],
                )?;
                report.asks_added += 1;
            } else if self.clear_ask(id)? {
                report.asks_cleared += 1;
            }
            return Ok(());
        }
        if self.clear_ask(id)? {
            report.asks_cleared += 1;
        }
        if local.removed {
            return Ok(());
        }
        if self.merge_reader(id, &local, rf, from_name, false)? {
            report.quiet += 1;
        }
        if self.merge_live(id, &local, rf, fandom_info)? {
            self.rebuild_locked(id, None)?;
            report.changed += 1;
        }
        Ok(())
    }

    fn clear_ask(&self, id: i64) -> Result<bool> {
        let conn = self.conn();
        Ok(conn.execute("DELETE FROM asks WHERE fic_id = ?1", params![id])? > 0)
    }

    /// Makes a book from a received original. Its fields come from the merge that follows.
    fn create_from(&self, rf: &FicState) -> Result<Option<(i64, build::Prepared)>> {
        let path = self.layout.original(&rf.current);
        if !path.exists() {
            return Ok(None);
        }
        let bytes = fs::read(&path)?;
        let prepared = match build::prepare(&bytes, &Options::default(), &Answers::default()) {
            Ok(p) => p,
            Err(_) => return Ok(None),
        };
        let identity = prepared.identity.clone();
        let seed = seed_for(&identity, &prepared.title, &prepared.author);
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO fics (id, site, site_number, seed, title, author, added_at, reading_status, uid) VALUES ((SELECT COALESCE(MAX(id), 0) + 1 FROM (SELECT id FROM fics UNION SELECT fic_id FROM deleted)), ?1, ?2, ?3, ?4, ?5, ?6, 'to_read', ?7)",
            params![
                identity.site.as_str(),
                identity.number,
                seed,
                prepared.title,
                prepared.author,
                rf.added_at,
                rf.uid
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO originals (fic_id, sha256, added_at, current) VALUES (?1, ?2, ?3, 1)",
            params![id, rf.current, files::now_rfc3339()],
        )?;
        if rf.current_at > 0 {
            stamp::set(&tx, id, "original", rf.current_at)?;
        }
        tx.commit()?;
        Ok(Some((id, prepared)))
    }

    /// Merges the reading spot, bookmarks and checks of one live book. The newest spot
    /// wins, the newest version of each bookmark wins, and a removal is kept. The checks
    /// merge quietly too. Returns whether anything changed. Nothing is rebuilt for this.
    /// `fresh` is true for a book made from `rf`'s own original just now.
    fn merge_reader(
        &self,
        id: i64,
        local: &FicState,
        rf: &FicState,
        from_name: &str,
        fresh: bool,
    ) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut changed = false;
        let mut spot_arrived_at = 0;

        if let Some(rs) = &rf.spot {
            let wins = match &local.spot {
                None => true,
                Some(ls) => rs.at > ls.at || (rs.at == ls.at && spot_order(rs) > spot_order(ls)),
            };
            if wins && local.spot.as_ref() != Some(rs) {
                tx.execute(
                    "INSERT OR REPLACE INTO spots (fic_id, chapter, block, char, text, progress, at, device) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![id, rs.chapter, rs.block, rs.ch, rs.text, rs.progress, rs.at, from_name],
                )?;
                spot_arrived_at = rs.at;
                changed = true;
            }
        }

        for rb in &rf.bookmarks {
            let local_bm = local.bookmarks.iter().find(|b| b.id == rb.id);
            let wins = match local_bm {
                None => true,
                Some(lb) => rb.at > lb.at || (rb.at == lb.at && rb.removed && !lb.removed),
            };
            if !wins {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO bookmarks (id, fic_id, chapter, block, char, text, note, created_at, at, removed) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    rb.id,
                    id,
                    rb.chapter,
                    rb.block,
                    rb.ch,
                    rb.text,
                    rb.note,
                    rb.created_at,
                    rb.at,
                    rb.removed as i64
                ],
            )?;
            changed = true;
        }

        // Checks. The side that looked last says what it found. New chapters travel with
        // the original they were added to. A spot saved after they arrived means they were seen.
        if rf.checked_at > local.checked_at {
            tx.execute(
                "INSERT INTO checks (fic_id, checked_at, gone) VALUES (?1, ?2, ?3)
                 ON CONFLICT(fic_id) DO UPDATE SET checked_at = excluded.checked_at, gone = excluded.gone",
                params![id, rf.checked_at, rf.gone as i64],
            )?;
            changed = true;
        }
        let (mut new_chapters, mut last_added) = (local.new_chapters, local.last_added_at);
        if fresh || original_wins(local, rf) {
            new_chapters = rf.new_chapters;
            last_added = rf.last_added_at;
        }
        if spot_arrived_at > 0 && spot_arrived_at > last_added {
            new_chapters = 0;
        }
        if new_chapters != local.new_chapters || last_added != local.last_added_at {
            tx.execute(
                "INSERT INTO checks (fic_id, new_chapters, last_added_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(fic_id) DO UPDATE SET new_chapters = excluded.new_chapters,
                    last_added_at = excluded.last_added_at",
                params![id, new_chapters, last_added],
            )?;
            changed = true;
        }

        tx.commit()?;
        Ok(changed)
    }

    /// Merges one live book with its remote twin. Returns whether anything changed.
    /// The rebuild is the caller's job.
    fn merge_live(
        &self,
        id: i64,
        local: &FicState,
        rf: &FicState,
        fandom_info: &[FandomState],
    ) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut changed = false;

        if original_wins(local, rf) {
            if !self.layout.original(&rf.current).exists() {
                return Err(Error::Invalid(
                    "A book's original has not arrived yet.".into(),
                ));
            }
            let has_row: i64 = tx.query_row(
                "SELECT COUNT(*) FROM originals WHERE fic_id = ?1 AND sha256 = ?2",
                params![id, rf.current],
                |r| r.get(0),
            )?;
            if has_row == 0 {
                tx.execute(
                    "INSERT INTO originals (fic_id, sha256, added_at, current) VALUES (?1, ?2, ?3, 0)",
                    params![id, rf.current, files::now_rfc3339()],
                )?;
            }
            tx.execute(
                "UPDATE originals SET current = 0 WHERE fic_id = ?1",
                params![id],
            )?;
            tx.execute(
                "UPDATE originals SET current = 1 WHERE fic_id = ?1 AND sha256 = ?2",
                params![id, rf.current],
            )?;
            if rf.current_at > 0 {
                stamp::set(&tx, id, "original", rf.current_at)?;
            } else {
                stamp::clear(&tx, id, "original")?;
            }
            changed = true;
        }

        let edit_fields = ["title", "author", "pairing", "summary", "fic_status"];
        let pairs: [(&str, &Stamped, &Stamped); 6] = [
            ("title", &local.title, &rf.title),
            ("author", &local.author, &rf.author),
            ("pairing", &local.pairing, &rf.pairing),
            ("summary", &local.summary, &rf.summary),
            ("fic_status", &local.fic_status, &rf.fic_status),
            ("reading_status", &local.reading_status, &rf.reading_status),
        ];
        for (field, l, r) in pairs {
            if !stamped_wins(l, r) {
                continue;
            }
            let value = r.value.trim().to_string();
            match field {
                "title" | "author" if value.is_empty() => continue,
                "fic_status" if FicStatus::parse(&value).is_none() => continue,
                "reading_status" if ReadingStatus::parse(&value).is_none() => continue,
                _ => {}
            }
            let stored: Option<String> = if value.is_empty() {
                None
            } else {
                Some(value.clone())
            };
            match field {
                "title" => tx.execute(
                    "UPDATE fics SET title = ?2 WHERE id = ?1",
                    params![id, value],
                )?,
                "author" => tx.execute(
                    "UPDATE fics SET author = ?2 WHERE id = ?1",
                    params![id, value],
                )?,
                "pairing" => tx.execute(
                    "UPDATE fics SET pairing = ?2 WHERE id = ?1",
                    params![id, stored],
                )?,
                "summary" => tx.execute(
                    "UPDATE fics SET summary = ?2 WHERE id = ?1",
                    params![id, stored],
                )?,
                "fic_status" => tx.execute(
                    "UPDATE fics SET fic_status = ?2 WHERE id = ?1",
                    params![id, value],
                )?,
                _ => tx.execute(
                    "UPDATE fics SET reading_status = ?2 WHERE id = ?1",
                    params![id, value],
                )?,
            };
            if r.at > 0 {
                stamp::set(&tx, id, field, r.at)?;
                if edit_fields.contains(&field) {
                    tx.execute(
                        "INSERT OR IGNORE INTO edits (fic_id, field) VALUES (?1, ?2)",
                        params![id, field],
                    )?;
                }
            } else {
                stamp::clear(&tx, id, field)?;
            }
            changed = true;
        }

        if stamped_wins(&local.source, &rf.source) {
            if let Some((site, url)) = rf.source.value.split_once('|') {
                let url = Some(url).filter(|u| crate::source::parse_source_url(u).is_some());
                store::set_source(&tx, id, Site::parse(site), url)?;
                tx.execute(
                    "INSERT OR IGNORE INTO edits (fic_id, field) VALUES (?1, 'source')",
                    params![id],
                )?;
                stamp::set(&tx, id, "source", rf.source.at)?;
                changed = true;
            }
        }

        let same_names = local.fandoms.at == rf.fandoms.at
            && fandom_names(&local.fandoms)
                .iter()
                .map(|n| n.to_lowercase())
                .eq(fandom_names(&rf.fandoms).iter().map(|n| n.to_lowercase()));
        if stamped_wins(&local.fandoms, &rf.fandoms) && !same_names {
            let names = fandom_names(&rf.fandoms);
            if !names.is_empty() {
                tx.execute("DELETE FROM fic_fandoms WHERE fic_id = ?1", params![id])?;
                for (pos, name) in names.iter().enumerate() {
                    let fid = ensure_fandom(
                        &tx,
                        name,
                        fandom_info
                            .iter()
                            .find(|f| f.name.eq_ignore_ascii_case(name)),
                    )?;
                    tx.execute(
                        "INSERT OR IGNORE INTO fic_fandoms (fic_id, fandom_id, position) VALUES (?1, ?2, ?3)",
                        params![id, fid, pos as i64],
                    )?;
                }
                tx.execute(
                    "INSERT OR IGNORE INTO edits (fic_id, field) VALUES (?1, 'fandoms')",
                    params![id],
                )?;
                stamp::set(&tx, id, "fandoms", rf.fandoms.at)?;
                changed = true;
            }
        }

        for (key, ra) in &rf.answers {
            if !matches!(ra.decision.as_str(), "cut" | "keep" | "none") {
                continue;
            }
            let (ld, lat) = local
                .answers
                .get(key)
                .map(|a| (a.decision.as_str(), a.at))
                .unwrap_or(("", 0));
            let wins = ra.at > lat || (ra.at == lat && ra.decision.as_str() > ld);
            if wins && (ra.decision != ld || ra.at != lat) {
                tx.execute(
                    "INSERT INTO answers (fic_id, key, decision, at, batch, at_ms) VALUES (?1, ?2, ?3, ?4, 0, ?5)",
                    params![id, key, ra.decision, format_unix(ra.at / 1000), ra.at],
                )?;
                changed = true;
            }
        }

        // The reader's changes. A newer version of a change replaces the local one; the
        // text is rebuilt by the caller when anything here changed.
        for re in &rf.edits {
            let local_edit = local.edits.iter().find(|e| e.id == re.id);
            if !edit_wins(re, local_edit) {
                continue;
            }
            tx.execute(
                "INSERT OR REPLACE INTO text_edits (id, fic_id, everywhere, chapter, nth, old, new, made_at, at, removed)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    re.id,
                    id,
                    re.everywhere as i64,
                    re.chapter,
                    re.nth,
                    re.old,
                    re.new,
                    re.made_at,
                    re.at,
                    re.removed as i64
                ],
            )?;
            changed = true;
        }

        if rf.uid < local.uid {
            tx.execute(
                "UPDATE fics SET uid = ?2 WHERE id = ?1",
                params![id, rf.uid],
            )?;
            tx.execute(
                "UPDATE kept_removals SET fic_uid = ?2 WHERE fic_uid = ?1",
                params![local.uid, rf.uid],
            )?;
        }

        tx.commit()?;
        Ok(changed)
    }
}
