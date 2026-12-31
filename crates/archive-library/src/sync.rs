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
use crate::files::{self, sha256_hex, write_atomic};
use crate::import::{insert_book, MAX_BYTES};
use crate::stamp;
use crate::store::{self, FicRow};
use crate::types::{FicStatus, ReadingStatus, RemovalAsk, SeriesPart, Site};
use crate::Library;
use archive_core::dates::{iso_time, now_iso};
use archive_core::{Answers, Options};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

mod fandoms;
mod merge;
mod plan;
mod removal;
mod state;

use fandoms::*;
use plan::*;
use state::*;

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
    /// JSON lists: the person's shelves, and the series. Older versions do not send them.
    #[serde(default)]
    pub shelves: Stamped,
    #[serde(default)]
    pub series: Stamped,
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
}
