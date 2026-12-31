//! Typo fixes for the clean copy of a book, and the reader's word edits.
//!
//! Sure fixes are applied at once. Unsure ones are listed with a suggestion and
//! left to the person. Edits are the person's own changes, replayed on every run.
//! The original file of a fic is never changed here; only the clean copy is.

use crate::blocks;
use crate::details;
use crate::epub::{Entry, Epub};
use crate::markup::{self, Token};
use crate::write::{still_valid, write_zip};
use crate::{Answers, Decision, Error};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::sync::OnceLock;

mod find;
mod spelling;
mod splice;
mod text;
mod words;

use find::*;
use spelling::*;
use splice::*;
use text::*;
pub(crate) use text::{block_vis, chapter_text, BlockVis};
use words::*;

/// Raised when the rules change, so that libraries run them again.
pub const RULES: i64 = 4;

/// The kind of a typo fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixKind {
    Doubled,
    Misspelt,
    Stuck,
    Spacing,
    Spelling,
}

/// Where a fix stands.
/// `Fixed`: in the clean copy now. `Undone`: the author's text, by the person's choice.
/// `Unsure`: the author's text, no answer yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixState {
    Fixed,
    Undone,
    Unsure,
}

/// One suspected typo in a book.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fix {
    /// "t:" plus the first 32 hex digits of sha256(kind | old | before | after).
    /// The same on every device.
    pub key: String,
    pub kind: FixKind,
    /// Applied without asking.
    pub sure: bool,
    pub state: FixState,
    /// The person decided.
    pub answered: bool,
    /// Index in the clean book's spine-order chapters.
    pub chapter: usize,
    /// The author's text, e.g. "the the".
    pub old: String,
    /// The suggested text, e.g. "the".
    pub new: String,
    /// Up to 60 characters of the block before it, cut at a word.
    pub before: String,
    /// Up to 60 characters of the block after it, cut at a word.
    pub after: String,
}

/// A change the person made in the reader.
///
/// When `everywhere` is set, `old` and `new` are a word or a few words, changed as
/// whole words, case-sensitive, in the whole book. Otherwise they are a sentence in one block.
/// With nothing in `new` it is a deletion, and `old` can be of any length.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    pub id: String,
    pub everywhere: bool,
    /// Hint: the chapter the edit was made in.
    pub chapter: usize,
    /// Which match in that chapter, 0-based.
    pub nth: usize,
    pub old: String,
    pub new: String,
}

/// Output of [`run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub epub: Vec<u8>,
    pub fixes: Vec<Fix>,
    /// Same order as the input edits: how many places each one changed.
    /// Zero means its text is not in the book now.
    pub edits: Vec<usize>,
    /// How many words were changed from American to Canadian spelling.
    pub respelt: usize,
    pub problems: Vec<String>,
}

/// Runs the typo rules, then the edits in the order given.
///
/// `answers` holds decisions for keys that start with "t:": `Decision::Cut` applies
/// the fix, `Decision::Keep` leaves the author's text. `language` is the book's
/// language if known; only English books get typo fixes.
pub fn run(
    epub: &[u8],
    answers: &Answers,
    edits: &[Edit],
    language: Option<&str>,
) -> Result<Ran, Error> {
    run_spelt(epub, answers, edits, language, false)
}

/// [`run`], and with `canadian` set the American spellings become Canadian ones. That comes
/// after the fixes and before the edits, so what a person typed stays as it was typed.
pub fn run_spelt(
    epub: &[u8],
    answers: &Answers,
    edits: &[Edit],
    language: Option<&str>,
    canadian: bool,
) -> Result<Ran, Error> {
    let book = Epub::open(epub)?;
    let mut problems = Vec::new();
    let typos_on =
        language.is_none_or(|l| l.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("en")));
    let originals: Vec<Option<String>> = book
        .chapters
        .iter()
        .map(|ch| chapter_text(&book, &ch.path, &mut problems))
        .collect();
    let mut cur = originals.clone();

    let mut fixes = Vec::new();
    let mut respelt = 0;
    let canadian = canadian && typos_on;
    let counts = word_counts(&originals);
    if typos_on {
        for (ci, src) in originals.iter().enumerate() {
            let Some(src) = src else { continue };
            if details::is_details_page(src) {
                continue;
            }
            let mut chapter_fixes = Vec::new();
            let mut splices = Vec::new();
            for block in block_vis(src) {
                if block.heading || block.divider {
                    continue;
                }
                for mut found in find_fixes(&block.vis, &counts) {
                    if canadian {
                        found.new = respell_line(&found.new, &counts, Spelling::Canadian);
                    }
                    let vis = &block.vis;
                    let old: String = vis[found.s..found.e].iter().map(|v| v.ch).collect();
                    let before = context_before(vis, found.s);
                    let after = context_after(vis, found.e);
                    let key = fix_key(found.kind, &old, &before, &after);
                    let (state, answered, apply) = match answers.0.get(&key) {
                        Some(Decision::Cut) => (FixState::Fixed, true, true),
                        Some(Decision::Keep) => (FixState::Undone, true, false),
                        None if found.sure => (FixState::Fixed, false, true),
                        None => (FixState::Unsure, false, false),
                    };
                    if apply {
                        replacement_splices(vis, found.s, found.e, &found.new, &mut splices);
                    }
                    chapter_fixes.push(Fix {
                        key,
                        kind: found.kind,
                        sure: found.sure,
                        state,
                        answered,
                        chapter: ci,
                        old,
                        new: found.new,
                        before,
                        after,
                    });
                }
            }
            if splices.is_empty() {
                fixes.extend(chapter_fixes);
                continue;
            }
            match apply_splices(src, &mut splices).filter(|new| still_valid(src, new)) {
                Some(new) => {
                    cur[ci] = Some(new);
                    fixes.extend(chapter_fixes);
                }
                None => problems.push(format!(
                    "chapter {} was left unchanged: the fixes would break its markup",
                    ci + 1
                )),
            }
        }
    }

    if canadian {
        for (ci, slot) in cur.iter_mut().enumerate() {
            let Some(src) = slot.clone() else { continue };
            if details::is_details_page(&src) {
                continue;
            }
            let mut splices = Vec::new();
            let mut n = 0;
            for block in block_vis(&src) {
                if block.heading || block.divider || !mostly_known(&block.vis) {
                    continue;
                }
                for (s, e, new) in respellings(&block.vis, &counts, Spelling::Canadian) {
                    replacement_splices(&block.vis, s, e, &new, &mut splices);
                    n += 1;
                }
            }
            if n == 0 {
                continue;
            }
            match apply_splices(&src, &mut splices).filter(|new| still_valid(&src, new)) {
                Some(new) => {
                    *slot = Some(new);
                    respelt += n;
                }
                None => problems.push(format!(
                    "chapter {} kept its spelling: the change would break its markup",
                    ci + 1
                )),
            }
        }
    }

    let mut counts_out = Vec::with_capacity(edits.len());
    for edit in edits {
        let mut n = apply_edit(&mut cur, edit, &mut problems);
        if n == 0 {
            // The line may have been edited while the book had the other spelling.
            let to = if canadian {
                Spelling::Canadian
            } else {
                Spelling::American
            };
            let old = respell_line(&edit.old, &counts, to);
            if old != edit.old {
                let new = respell_line(&edit.new, &counts, to);
                n = apply_edit(
                    &mut cur,
                    &Edit {
                        old,
                        new,
                        ..edit.clone()
                    },
                    &mut problems,
                );
            }
        }
        counts_out.push(n);
    }

    let changed: Vec<usize> = (0..cur.len()).filter(|&i| cur[i] != originals[i]).collect();
    let epub_out = if changed.is_empty() {
        epub.to_vec()
    } else {
        let mut entries: Vec<Entry> = book
            .entries
            .iter()
            .filter(|e| e.name != "mimetype")
            .cloned()
            .collect();
        for &ci in &changed {
            let path = &book.chapters[ci].path;
            if let (Some(entry), Some(text)) = (
                entries.iter_mut().find(|e| &e.name == path),
                cur[ci].as_ref(),
            ) {
                entry.data = text.clone().into_bytes();
            }
        }
        write_zip(&entries)?
    };

    Ok(Ran {
        epub: epub_out,
        fixes,
        edits: counts_out,
        respelt,
        problems,
    })
}

fn apply_edit(cur: &mut [Option<String>], edit: &Edit, problems: &mut Vec<String>) -> usize {
    if edit.new.is_empty() && !edit.everywhere {
        return crate::cut_text::apply_cut(cur, edit, problems);
    }
    let old = normalize_query(&edit.old);
    if old.is_empty() || edit.old == edit.new {
        0
    } else if edit.everywhere {
        apply_everywhere(cur, &old, &edit.new, problems)
    } else {
        apply_sentence(cur, edit, &old, problems)
    }
}

/// How many times a line stands in the chapter at `path`, found the way a sentence edit finds it.
pub fn count_line(epub: &[u8], path: &str, line: &str) -> Result<usize, Error> {
    let book = Epub::open(epub)?;
    let line = normalize_query(line);
    let text = chapter_text(&book, path, &mut Vec::new());
    Ok(text.map_or(0, |src| {
        block_vis(&src)
            .iter()
            .map(|b| find_matches(&b.vis, &line, false).len())
            .sum()
    }))
}

/// How many places an everywhere edit would change in the finished clean copy.
///
/// Pass the book that [`run`] returned. The count assumes the new text is not blank,
/// so a block is skipped only when the edit would leave it empty in [`run`].
pub fn count_everywhere(epub: &[u8], old: &str) -> Result<usize, Error> {
    let book = Epub::open(epub)?;
    let old = normalize_query(old);
    if old.is_empty() {
        return Ok(0);
    }
    let mut problems = Vec::new();
    let mut total = 0;
    for ch in &book.chapters {
        if let Some(src) = chapter_text(&book, &ch.path, &mut problems) {
            total += everywhere_in(&src, &old, None, &mut Vec::new());
        }
    }
    Ok(total)
}

// ---------------------------------------------------------------------------
// Word lists: sorted, one entry per line, unpacked once.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Rule words.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Visible text: each character of a block, with the source bytes it came from.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Words in a block.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// The rules.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// American and Canadian spelling.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Applying changes to the source.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Keys and context.
// ---------------------------------------------------------------------------

fn kind_name(kind: FixKind) -> &'static str {
    match kind {
        FixKind::Doubled => "doubled",
        FixKind::Misspelt => "misspelt",
        FixKind::Stuck => "stuck",
        FixKind::Spacing => "spacing",
        FixKind::Spelling => "spelling",
    }
}

/// The key of a fix. The same text gives the same key on every device.
fn fix_key(kind: FixKind, old: &str, before: &str, after: &str) -> String {
    let digest = Sha256::digest(format!("{}|{old}|{before}|{after}", kind_name(kind)));
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("t:{}", &hex[..32])
}

#[cfg(test)]
mod tests;
