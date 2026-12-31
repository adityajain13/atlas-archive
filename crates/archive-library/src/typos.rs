//! Typo fixes and the reader's own word edits, kept per book.
//!
//! The rules run on the clean copy inside `rebuild`, after the note cleaner, so every
//! change to a book (an answer, an edit, a re-import, an old book refreshed after an
//! update) ends in the same text. Decisions are rows of the answers table with keys that
//! start with `t:`; the reader's changes are rows of `text_edits`. Both travel in sync.

use crate::error::{Error, Result};
use crate::files::sha256_hex;
use crate::review::{lines_after, lines_before};
use crate::source;
use crate::stamp;
use crate::store::{self, EditRow};
use crate::types::{EditOffer, EditSaved, EditSentence, FixItem, FixRef, TextSpan};
use crate::Library;
use archive_core::cut_text::{cut_place, marks_of, starts_of};
use archive_core::dates::now_iso;
use archive_core::epub::Epub;
use archive_core::report::Report;
use archive_core::typos::{self as ctypo, Edit as CoreEdit, Fix, FixKind, FixState};
use archive_core::{Answers, Decision};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::BTreeMap;
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

mod apply;
mod edits;
mod list;

pub(crate) use apply::{apply, put_spelling, spelling_of, Applied};
use list::*;

/// The start of every answer key that belongs to a typo fix.
pub(crate) const PREFIX: &str = "t:";
/// Keys of answers about the reader's own edits: this, then the id of the edit. An edit that
/// is kept is no longer listed as something to look at.
const EDIT_PREFIX: &str = "t:e:";
/// The answer about a book's Canadian spelling as a whole: kept as it is, or put back.
pub(crate) const SPELLING_KEY: &str = "t:ca";
/// The typo rules version, as the core has it. Books built with an older one are built again.
pub(crate) const RULES: i64 = ctypo::RULES;

#[cfg(test)]
mod tests;
