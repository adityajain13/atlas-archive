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
use archive_core::epub::Epub;
use archive_core::report::Report;
use archive_core::typos::{self as ctypo, Edit as CoreEdit, Fix, FixKind, FixState};
use archive_core::{Answers, Decision};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::BTreeMap;
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

/// The start of every answer key that belongs to a typo fix.
pub(crate) const PREFIX: &str = "t:";
/// Keys of answers about the reader's own edits: this, then the id of the edit. An edit that
/// is kept is no longer listed as something to look at.
const EDIT_PREFIX: &str = "t:e:";
/// The answer about a book's Canadian spelling as a whole: kept as it is, or put back.
pub(crate) const SPELLING_KEY: &str = "t:ca";
/// The typo rules version, as the core has it. Books built with an older one are built again.
pub(crate) const RULES: i64 = ctypo::RULES;

/// The longest reader sentence sent to the edit, in code points.
const SENTENCE_MAX: usize = 600;
/// How far a reader edit may grow a line, in code points.
const GROW_MAX: usize = 300;

/// What one run of the typo pass leaves for the book's rows and its stored report.
pub(crate) struct Applied {
    /// The clean copy with fixes and edits applied; this is what the book exports.
    pub epub: Vec<u8>,
    pub fixes: Vec<Fix>,
    pub edit_places: BTreeMap<String, usize>,
    /// The label of each chapter of the clean copy, by spine index.
    pub labels: Vec<String>,
    /// Empty when nothing is applied; otherwise changes when the applied text does.
    pub text_version: String,
    pub typos_unsure: i64,
    pub typos_new: i64,
    /// Words changed to Canadian spelling.
    pub respelt: usize,
}

/// Runs the typo pass for one book. A failure keeps the book without fixes and records
/// a problem line in its report, so the book is still made.
pub(crate) fn apply(
    clean: &[u8],
    answers: &Answers,
    edits: &[EditRow],
    language: Option<&str>,
    canadian: bool,
    report: &mut Report,
) -> Applied {
    let live: Vec<&EditRow> = edits.iter().filter(|e| !e.removed).collect();
    let core_edits: Vec<CoreEdit> = live
        .iter()
        .map(|e| CoreEdit {
            id: e.id.clone(),
            everywhere: e.everywhere,
            chapter: e.chapter.max(0) as usize,
            nth: e.nth.max(0) as usize,
            old: e.old.clone(),
            new: e.new.clone(),
        })
        .collect();
    let canadian = canadian && answers.0.get(SPELLING_KEY) != Some(&Decision::Keep);
    match ctypo::run_spelt(clean, answers, &core_edits, language, canadian) {
        Ok(ran) => {
            report.problems.extend(ran.problems.iter().cloned());
            let edit_places: BTreeMap<String, usize> = core_edits
                .iter()
                .zip(ran.edits.iter())
                .map(|(e, n)| (e.id.clone(), *n))
                .collect();
            let labels = if ran.fixes.is_empty() && core_edits.is_empty() {
                Vec::new()
            } else {
                chapter_labels(&ran.epub, report)
            };
            let typos_unsure = ran
                .fixes
                .iter()
                .filter(|f| f.state == FixState::Unsure)
                .count() as i64;
            let typos_new = ran
                .fixes
                .iter()
                .filter(|f| f.state == FixState::Fixed && f.sure && !f.answered)
                .count() as i64;
            let text_version = version_of(&ran.fixes, &core_edits, &ran.edits, ran.respelt);
            Applied {
                epub: ran.epub,
                fixes: ran.fixes,
                edit_places,
                labels,
                text_version,
                typos_unsure,
                typos_new,
                respelt: ran.respelt,
            }
        }
        Err(e) => {
            report.problems.push(format!(
                "Typo fixes could not be run on this book, so its text has none: {e}"
            ));
            Applied {
                epub: clean.to_vec(),
                fixes: Vec::new(),
                edit_places: BTreeMap::new(),
                labels: Vec::new(),
                text_version: String::new(),
                typos_unsure: 0,
                typos_new: 0,
                respelt: 0,
            }
        }
    }
}

/// The label of each chapter of the clean copy: the report's title, or "Part n".
fn chapter_labels(epub: &[u8], report: &Report) -> Vec<String> {
    let Ok(book) = Epub::open(epub) else {
        return Vec::new();
    };
    book.chapters
        .iter()
        .enumerate()
        .map(|(i, ch)| {
            report
                .chapters
                .iter()
                .find(|c| c.path == ch.path)
                .map(|c| source::chapter_label(&c.title))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| format!("Part {}", i + 1))
        })
        .collect()
}

/// First 12 hex digits over what the text is made of: each applied fix's key and new text,
/// and each edit that changed a place. Empty when nothing is applied.
fn version_of(fixes: &[Fix], edits: &[CoreEdit], places: &[usize], respelt: usize) -> String {
    let mut text = String::new();
    if respelt > 0 {
        text = format!("canadian {RULES} {respelt}\n");
    }
    for f in fixes.iter().filter(|f| f.state == FixState::Fixed) {
        text.push_str(&f.key);
        text.push('\n');
        text.push_str(&f.new);
        text.push('\n');
    }
    for (e, n) in edits.iter().zip(places) {
        if *n > 0 {
            text.push_str(&e.id);
            text.push('\n');
            text.push_str(&e.new);
            text.push('\n');
        }
    }
    if text.is_empty() {
        String::new()
    } else {
        sha256_hex(text.as_bytes())[..12].to_string()
    }
}

/// Whether Canadian spelling is on, and when a person last chose.
pub(crate) fn spelling_of(conn: &Connection) -> Result<(bool, i64)> {
    let on = stamp::get_meta(conn, "canadian")?.is_none_or(|v| v != "0");
    let at = stamp::get_meta(conn, "canadian_at")?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    Ok((on, at))
}

/// Saves the choice, and marks every book to be built again when it is another one.
pub(crate) fn put_spelling(conn: &Connection, on: bool, at: i64) -> Result<()> {
    let changes = spelling_of(conn)?.0 != on;
    stamp::set_meta(conn, "canadian", if on { "1" } else { "0" })?;
    stamp::set_meta(conn, "canadian_at", &at.to_string())?;
    if changes {
        conn.execute("UPDATE fics SET typo_rules = 0", [])?;
    }
    Ok(())
}

fn kind_name(k: FixKind) -> &'static str {
    match k {
        FixKind::Doubled => "doubled",
        FixKind::Misspelt => "misspelt",
        FixKind::Stuck => "stuck",
        FixKind::Spacing => "spacing",
        FixKind::Spelling => "spelling",
    }
}

fn state_name(s: FixState) -> &'static str {
    match s {
        FixState::Fixed => "fixed",
        FixState::Undone => "undone",
        FixState::Unsure => "unsure",
    }
}

fn label_at(labels: &[String], chapter: usize) -> String {
    labels
        .get(chapter)
        .cloned()
        .unwrap_or_else(|| format!("Part {}", chapter + 1))
}

fn cps(text: &str) -> usize {
    text.chars().count()
}

/// Trims and collapses whitespace in a line the person typed. Control characters are not
/// allowed, and a line cannot be empty.
fn tidy_line(text: &str) -> Result<String> {
    if text.chars().any(|c| c.is_control() && !c.is_whitespace()) {
        return Err(Error::Invalid(
            "A line cannot hold control characters.".into(),
        ));
    }
    let out = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() {
        return Err(Error::Invalid("The line cannot be empty.".into()));
    }
    Ok(out)
}

/// The sentence around a place in a block, and the word at the place. A sentence that is
/// very long is cut to a window of `SENTENCE_MAX` around the word.
fn sentence_around(block: &str, at: usize) -> EditSentence {
    let chars: Vec<char> = block.chars().collect();
    let len = chars.len();
    let p = at.min(len);

    // Word at the place: the place itself, or the character before it at a word's end.
    let is_word = |c: char| c.is_alphanumeric() || c == '\'' || c == '\u{2019}';
    let anchor = if p < len && is_word(chars[p]) {
        Some(p)
    } else if p > 0 && is_word(chars[p - 1]) {
        Some(p - 1)
    } else {
        None
    };
    let (w0, w1) = match anchor {
        Some(a) => {
            let mut s = a;
            while s > 0 && is_word(chars[s - 1]) {
                s -= 1;
            }
            let mut e = a;
            while e < len && is_word(chars[e]) {
                e += 1;
            }
            (s, e)
        }
        None => (p, p),
    };
    // Punctuation such as a trailing apostrophe is not part of the word.
    let mut ws = w0;
    let mut we = w1;
    while ws < we && !chars[ws].is_alphanumeric() {
        ws += 1;
    }
    while we > ws && !chars[we - 1].is_alphanumeric() {
        we -= 1;
    }
    let word: String = chars[ws..we].iter().collect();

    // A sentence ends at . ! ? or an ellipsis, then any closing quotes, then a space.
    let closing = |c: char| matches!(c, '"' | '\'' | '\u{201d}' | '\u{2019}' | '\u{bb}' | ')');
    let mut ends: Vec<usize> = Vec::new();
    for i in 0..len {
        if matches!(chars[i], '.' | '!' | '?' | '\u{2026}') {
            let mut j = i + 1;
            while j < len && closing(chars[j]) {
                j += 1;
            }
            if j == len || chars[j].is_whitespace() {
                ends.push(j);
            }
        }
    }
    let start = ends
        .iter()
        .copied()
        .filter(|e| *e <= ws)
        .max()
        .map(|e| {
            let mut s = e;
            while s < len && chars[s].is_whitespace() {
                s += 1;
            }
            s
        })
        .unwrap_or(0);
    let end = ends
        .iter()
        .copied()
        .find(|e| *e >= we.max(p))
        .unwrap_or(len);

    // Too long even as one sentence: keep a window around the word.
    let mut lo = start;
    let mut hi = end;
    if hi - lo > SENTENCE_MAX {
        lo = start.max(ws.saturating_sub(SENTENCE_MAX / 2));
        hi = end.min(lo + SENTENCE_MAX);
        lo = start.max(hi.saturating_sub(SENTENCE_MAX));
    }
    let sentence: String = chars[lo..hi].iter().collect();
    EditSentence {
        sentence,
        word,
        word_start: ws.saturating_sub(lo),
    }
}

/// The selected text, a line for each block, and which of the same texts in the chapter it is.
/// Counted the way the core finds it: by the characters that are not spaces.
fn selected(blocks: &[String], span: TextSpan) -> Option<(String, usize)> {
    let (b0, b1) = (
        usize::try_from(span.block).ok()?,
        usize::try_from(span.end_block).ok()?,
    );
    let (c0, c1) = (span.char.max(0) as usize, span.end_char.max(0) as usize);
    if b1 >= blocks.len() || (b0, c0) >= (b1, c1) {
        return None;
    }
    let part = |b: usize, from: usize, to: usize| -> String {
        blocks[b]
            .chars()
            .take(to)
            .skip(from)
            .collect::<String>()
            .trim()
            .to_string()
    };
    let lines: Vec<String> = (b0..=b1)
        .map(|b| {
            let from = if b == b0 { c0 } else { 0 };
            part(b, from, if b == b1 { c1 } else { usize::MAX })
        })
        .filter(|l| !l.is_empty())
        .collect();
    let text = lines.join("\n");
    let mut head: Vec<char> = blocks[..b0].iter().flat_map(|b| marks_of(b)).collect();
    head.extend(marks_of(&part(b0, 0, c0)));
    let all: Vec<char> = blocks.iter().flat_map(|b| marks_of(b)).collect();
    let nth = starts_of(&all, &marks_of(&text))
        .iter()
        .position(|&s| s == head.len())
        .unwrap_or(0);
    Some((text, nth))
}

/// Which occurrence of `sentence` in a chapter is the one at `at` in block `block`. Occurrences
/// are counted the way the core counts them: in order through the chapter's blocks.
fn occurrence_at(blocks: &[String], block: usize, at: usize, sentence: &str) -> Option<usize> {
    let before: usize = blocks[..block]
        .iter()
        .map(|b| b.matches(sentence).count())
        .sum();
    let text = &blocks[block];
    let span = cps(sentence);
    let found: Vec<usize> = text
        .match_indices(sentence)
        .map(|(byte, _)| cps(&text[..byte]))
        .collect();
    // The occurrence that holds the place, or else the nearest one.
    let (k, _) = found.iter().enumerate().min_by_key(|(_, s)| {
        if at >= **s && at <= **s + span {
            0
        } else {
            at.abs_diff(**s)
        }
    })?;
    Some(before + k)
}

/// The offered change, from one sentence to its edited form: the one run of 1 to 3 words
/// that differs, when it is a real word change and not only punctuation or case.
fn offer_for(old: &str, new: &str) -> Option<(String, String)> {
    let a: Vec<&str> = old.split_whitespace().collect();
    let b: Vec<&str> = new.split_whitespace().collect();
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf]
    {
        suf += 1;
    }
    let run_a = &a[pre..a.len() - suf];
    let run_b = &b[pre..b.len() - suf];
    if run_a.is_empty() || run_b.is_empty() || run_a.len() > 3 || run_b.len() > 3 {
        return None;
    }
    let outer = |run: &[&str]| {
        run.join(" ")
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_string()
    };
    let (wa, wb) = (outer(run_a), outer(run_b));
    if wa.is_empty() || wb.is_empty() || wa == wb {
        return None;
    }
    // Only a case change of a short word is not worth offering.
    if wa.to_lowercase() == wb.to_lowercase() && cps(&wa) <= 2 {
        return None;
    }
    Some((wa, wb))
}

/// Replaces a sentence's text in a stored reader edit, or the row to put back after a failure.
/// The same change with less and less of the line around it, widest first.
fn narrowing(old: &str, new: &str) -> Vec<(String, String)> {
    let a: Vec<&str> = old.split(' ').collect();
    let b: Vec<&str> = new.split(' ').collect();
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let mut out: Vec<(String, String)> = Vec::new();
    for keep in (1..=head.max(tail).max(1)).rev() {
        let from = head.saturating_sub(keep);
        let left = tail.saturating_sub(keep);
        let pair = (
            a[from..a.len() - left].join(" "),
            b[from..b.len() - left].join(" "),
        );
        if out.last() != Some(&pair) {
            out.push(pair);
        }
    }
    out
}

enum Undo {
    Delete(String),
    Restore(EditRow),
}

impl Library {
    /// Typo fixes for one book or all of them, then the reader's edits. Read from the stored
    /// reports only; no book is opened. Removed books are left out.
    pub fn fixes_list(&self, fic_id: Option<i64>) -> Result<Vec<FixItem>> {
        let conn = self.conn();
        let rows = match fic_id {
            Some(id) => vec![store::fic(&conn, id)?.ok_or(Error::NoFic(id))?],
            None => store::all_fics(&conn)?,
        };
        let canadian = spelling_of(&conn)?.0;
        let mut out = Vec::new();
        for row in rows.iter().filter(|r| !r.removed) {
            let Some(stored) = store::report(&conn, row.id)? else {
                continue;
            };
            let mut fixes: Vec<&Fix> = stored.typos.iter().collect();
            // Stable sort: the core's place order holds within a chapter.
            fixes.sort_by_key(|f| f.chapter);
            for f in fixes {
                out.push(FixItem {
                    key: f.key.clone(),
                    fic_id: row.id,
                    fic_title: row.title.clone(),
                    chapter: label_at(&stored.chapter_labels, f.chapter),
                    kind: kind_name(f.kind).to_string(),
                    state: state_name(f.state).to_string(),
                    sure: f.sure,
                    answered: f.answered,
                    old: f.old.clone(),
                    new: f.new.clone(),
                    before: f.before.clone(),
                    after: f.after.clone(),
                    places: 1,
                });
            }
            let answers = store::answers(&conn, row.id)?;
            let spelling = answers.0.get(SPELLING_KEY).copied();
            let undone = spelling == Some(Decision::Keep);
            if stored.respelt > 0 || (undone && canadian) {
                out.push(FixItem {
                    key: SPELLING_KEY.to_string(),
                    fic_id: row.id,
                    fic_title: row.title.clone(),
                    chapter: String::new(),
                    kind: "canadian".to_string(),
                    state: if undone { "undone" } else { "fixed" }.to_string(),
                    sure: true,
                    answered: spelling.is_some(),
                    old: String::new(),
                    new: String::new(),
                    before: String::new(),
                    after: String::new(),
                    places: stored.respelt as i64,
                });
            }
            for e in store::edits_of(&conn, row.id)?
                .iter()
                .filter(|e| !e.removed)
            {
                out.push(FixItem {
                    key: e.id.clone(),
                    fic_id: row.id,
                    fic_title: row.title.clone(),
                    chapter: label_at(&stored.chapter_labels, e.chapter.max(0) as usize),
                    kind: "mine".to_string(),
                    state: "fixed".to_string(),
                    sure: true,
                    answered: answers.0.contains_key(&format!("{EDIT_PREFIX}{}", e.id)),
                    old: e.old.clone(),
                    new: e.new.clone(),
                    before: String::new(),
                    after: String::new(),
                    places: stored.edit_places.get(&e.id).copied().unwrap_or(0) as i64,
                });
            }
        }
        Ok(out)
    }

    /// Saves one decision for each typo fix, as one batch, then rebuilds each book once.
    /// `apply` true takes the fix; false keeps the author's text. One of the reader's own edits
    /// can only be kept here: [`Library::edit_remove`] takes it out.
    pub fn fixes_answer(&self, items: &[FixRef], apply: bool) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        // Every key is checked against its book first, so a bad one writes nothing.
        let mut rows: Vec<(i64, String)> = Vec::new();
        // Keeping an edit changes no text, so its book is not rebuilt for it.
        let mut fics: Vec<i64> = Vec::new();
        {
            let conn = self.conn();
            for item in items {
                if item.key == SPELLING_KEY {
                    store::fic(&conn, item.fic_id)?.ok_or(Error::NoFic(item.fic_id))?;
                    let was = store::answers(&conn, item.fic_id)?;
                    let undone = was.0.get(SPELLING_KEY) == Some(&Decision::Keep);
                    rows.push((item.fic_id, item.key.clone()));
                    if undone == apply && !fics.contains(&item.fic_id) {
                        fics.push(item.fic_id);
                    }
                    continue;
                }
                let is_edit = apply
                    && store::edits_of(&conn, item.fic_id)?
                        .iter()
                        .any(|e| e.id == item.key && !e.removed);
                if is_edit {
                    rows.push((item.fic_id, format!("{EDIT_PREFIX}{}", item.key)));
                    continue;
                }
                if !item.key.starts_with(PREFIX) {
                    return Err(Error::NoItem(item.key.clone()));
                }
                let stored = store::report(&conn, item.fic_id)?.ok_or(Error::NoFic(item.fic_id))?;
                if !stored.typos.iter().any(|f| f.key == item.key) {
                    return Err(Error::NoItem(item.key.clone()));
                }
                rows.push((item.fic_id, item.key.clone()));
                if !fics.contains(&item.fic_id) {
                    fics.push(item.fic_id);
                }
            }
        }
        let word = if apply { "cut" } else { "keep" };
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let batch: i64 = tx.query_row(
                "SELECT COALESCE(MAX(batch), 0) + 1 FROM answers WHERE batch > 0",
                [],
                |r| r.get(0),
            )?;
            let at = crate::files::now_rfc3339();
            let at_ms = stamp::next(&tx)?;
            let mut seen: std::collections::HashSet<(i64, String)> = Default::default();
            for (fic_id, key) in &rows {
                if seen.insert((*fic_id, key.clone())) {
                    tx.execute(
                        "INSERT INTO answers (fic_id, key, decision, at, batch, at_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![fic_id, key, word, at, batch, at_ms],
                    )?;
                }
            }
            tx.commit()?;
        }
        for fic_id in fics {
            self.rebuild_locked(fic_id, None)?;
        }
        Ok(())
    }

    /// The sentence around a place in the reader's text of a book, and the word there.
    /// Block numbers and chapters are the reader's own.
    pub fn edit_sentence_at(
        &self,
        fic_id: i64,
        chapter: i64,
        block: i64,
        char_at: i64,
    ) -> Result<EditSentence> {
        self.with_book(fic_id, |book| {
            if chapter < 0 || chapter as usize >= book.chapter_count() {
                return Err(Error::Invalid("That place is not in this book.".into()));
            }
            let blocks = book.blocks(chapter as usize)?;
            let text = blocks
                .get(block.max(0) as usize)
                .filter(|_| block >= 0)
                .ok_or_else(|| Error::Invalid("That place is not in this book.".into()))?;
            Ok(sentence_around(text, char_at.max(0) as usize))
        })
    }

    /// Saves the reader's change to one sentence. A change to a sentence an earlier change
    /// made is folded into that change. Returns whether anything changed, and offers the
    /// same change everywhere when it is a word change.
    pub fn edit_save(
        &self,
        fic_id: i64,
        chapter: i64,
        block: i64,
        char_at: i64,
        sentence_old: String,
        sentence_new: String,
    ) -> Result<EditSaved> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        if sentence_old.is_empty() {
            return Err(Error::Invalid("That line could not be found.".into()));
        }
        let new = tidy_line(&sentence_new)?;
        if cps(&new) > cps(&sentence_old) + GROW_MAX {
            return Err(Error::Invalid(
                "Only small edits: a line can grow by up to 300 characters at a time.".into(),
            ));
        }
        if new == sentence_old {
            return Ok(EditSaved {
                changed: false,
                offer: None,
            });
        }
        // Where the sentence is, counted the way the clean copy counts it.
        let paths = {
            let conn = self.conn();
            store::report(&conn, fic_id)?
                .map(|s| s.chapter_paths)
                .unwrap_or_default()
        };
        let (spine, nth) = self.with_book(fic_id, |book| {
            if chapter < 0 || chapter as usize >= book.chapter_count() {
                return Err(Error::Invalid("That place is not in this book.".into()));
            }
            let c = chapter as usize;
            let blocks = book.blocks(c)?;
            if block < 0 || block as usize >= blocks.len() {
                return Err(Error::Invalid("That place is not in this book.".into()));
            }
            let nth = occurrence_at(
                &blocks,
                block as usize,
                char_at.max(0) as usize,
                &sentence_old,
            )
            .ok_or_else(|| Error::Invalid("That line has changed. Open it again.".into()))?;
            Ok((book.spine_index(c, &paths), nth))
        })?;

        let (target, undo, removed_now) = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let folded = store::edits_of(&tx, fic_id)?.into_iter().find(|e| {
                !e.removed && !e.everywhere && e.chapter == spine as i64 && e.new == sentence_old
            });
            let at = stamp::next(&tx)?;
            let out = match folded {
                Some(e) => {
                    let removed = new == e.old;
                    tx.execute(
                        "UPDATE text_edits SET new = ?2, removed = ?3, at = ?4 WHERE id = ?1",
                        params![e.id, new, removed as i64, at],
                    )?;
                    (e.id.clone(), Undo::Restore(e), removed)
                }
                None => {
                    let id = stamp::random_hex()?;
                    tx.execute(
                        "INSERT INTO text_edits (id, fic_id, everywhere, chapter, nth, old, new, made_at, at, removed)
                         VALUES (?1, ?2, 0, ?3, ?4, ?5, ?6, ?7, ?7, 0)",
                        params![id, fic_id, spine as i64, nth as i64, sentence_old, new, at],
                    )?;
                    (id.clone(), Undo::Delete(id), false)
                }
            };
            tx.commit()?;
            out
        };

        self.rebuild_locked(fic_id, None)?;
        if !removed_now {
            let places = {
                let conn = self.conn();
                store::report(&conn, fic_id)?
                    .and_then(|s| s.edit_places.get(&target).copied())
                    .unwrap_or(0)
            };
            if places == 0 {
                self.put_back_edit(fic_id, undo)?;
                return Err(Error::Invalid("That line could not be changed.".into()));
            }
        }

        let offer = match offer_for(&sentence_old, &new) {
            Some((old_words, new_words)) => {
                let clean = fs::read(self.layout.clean(fic_id))?;
                let places = ctypo::count_everywhere(&clean, &old_words)?;
                (places > 0).then_some(EditOffer {
                    old: old_words,
                    new: new_words,
                    places,
                })
            }
            None => None,
        };
        Ok(EditSaved {
            changed: true,
            offer,
        })
    }

    /// Deletes a text the person selected in the reader: a part of a line, or paragraphs of one
    /// chapter. It is kept as one of the reader's edits, with nothing in its place, and
    /// [`Library::edit_remove`] brings the text back. Returns the id of the edit.
    pub fn edit_cut(&self, fic_id: i64, span: TextSpan) -> Result<String> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let away = || Error::Invalid("That place is not in this book.".into());
        let paths = {
            let conn = self.conn();
            store::report(&conn, fic_id)?
                .map(|s| s.chapter_paths)
                .unwrap_or_default()
        };
        let (spine, path, old, nth) = self.with_book(fic_id, |book| {
            let c = usize::try_from(span.chapter).map_err(|_| away())?;
            if c >= book.chapter_count() {
                return Err(away());
            }
            let (old, nth) = selected(&book.blocks(c)?, span).ok_or_else(away)?;
            Ok((book.spine_index(c, &paths), book.path(c), old, nth))
        })?;
        if marks_of(&old).is_empty() {
            return Err(Error::Invalid("There is no text to delete there.".into()));
        }
        // What is around it is read before it goes.
        let context =
            cut_place(&fs::read(self.layout.clean(fic_id))?, &path, &old, nth)?.map(|at| {
                serde_json::json!({
                    "chapter": spine,
                    "start": at.start,
                    "end": at.end,
                    "chapter_length": at.source.len(),
                    "text": old,
                    "html": &at.source[at.start..at.end],
                    "before": lines_before(&at.source, at.start),
                    "after": lines_after(&at.source, at.end),
                })
                .to_string()
            });
        let id = stamp::random_hex()?;
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let at = stamp::next(&tx)?;
            tx.execute(
                "INSERT INTO text_edits (id, fic_id, everywhere, chapter, nth, old, new, made_at, at, removed, context)
                 VALUES (?1, ?2, 0, ?3, ?4, ?5, '', ?6, ?6, 0, ?7)",
                params![id, fic_id, spine as i64, nth as i64, old, at, context],
            )?;
            tx.commit()?;
        }
        self.rebuild_locked(fic_id, None)?;
        let places = {
            let conn = self.conn();
            store::report(&conn, fic_id)?
                .and_then(|s| s.edit_places.get(&id).copied())
                .unwrap_or(0)
        };
        if places == 0 {
            self.put_back_edit(fic_id, Undo::Delete(id))?;
            return Err(Error::Invalid("That text could not be deleted.".into()));
        }
        Ok(id)
    }

    /// The person's own words in place of a fix. `line` is what stands in the clean copy around
    /// the fix now, and `text` what it should say. The fix is answered the way it stands and the
    /// change becomes one of the reader's edits, already kept. Returns the id of that edit.
    pub fn fix_edit(&self, fic_id: i64, key: &str, line: &str, text: &str) -> Result<String> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let new = tidy_line(text)?;
        let line = tidy_line(line)?;
        if new == line {
            return Err(Error::Invalid("Nothing would change.".into()));
        }
        if cps(&new) > cps(&line) + GROW_MAX {
            return Err(Error::Invalid(
                "Only small edits: a line can grow by up to 300 characters at a time.".into(),
            ));
        }
        let (chapter, path, fixed) = {
            let conn = self.conn();
            let stored = store::report(&conn, fic_id)?.ok_or(Error::NoFic(fic_id))?;
            let fix = stored
                .typos
                .iter()
                .find(|f| f.key == key)
                .ok_or_else(|| Error::NoItem(key.to_string()))?;
            // The clean copy has a cover page in front, so its chapter is known by its path.
            let path = stored.chapter_paths.get(fix.chapter).cloned();
            (
                fix.chapter,
                path.unwrap_or_default(),
                fix.state == FixState::Fixed,
            )
        };
        let clean = fs::read(self.layout.clean(fic_id))?;
        // Another fix or a spelling can have changed a word nearby, so the widest line that is
        // there just once is used.
        let mut found = None;
        for (old, new) in narrowing(&line, &new) {
            if ctypo::count_line(&clean, &path, &old)? == 1 {
                found = Some((old, new));
                break;
            }
        }
        let Some((old, new)) = found else {
            return Err(Error::Invalid(
                "That line has changed. Hold the word in the story to edit it there.".into(),
            ));
        };
        let id = stamp::random_hex()?;
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let batch: i64 = tx.query_row(
                "SELECT COALESCE(MAX(batch), 0) + 1 FROM answers WHERE batch > 0",
                [],
                |r| r.get(0),
            )?;
            let when = crate::files::now_rfc3339();
            let at = stamp::next(&tx)?;
            tx.execute(
                "INSERT INTO text_edits (id, fic_id, everywhere, chapter, nth, old, new, made_at, at, removed)
                 VALUES (?1, ?2, 0, ?3, 0, ?4, ?5, ?6, ?6, 0)",
                params![id, fic_id, chapter as i64, old, new, at],
            )?;
            let own = format!("{EDIT_PREFIX}{id}");
            let stands = if fixed { "cut" } else { "keep" };
            for (k, word) in [(key, stands), (own.as_str(), "cut")] {
                tx.execute(
                    "INSERT INTO answers (fic_id, key, decision, at, batch, at_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![fic_id, k, word, when, batch, at],
                )?;
            }
            tx.commit()?;
        }
        self.rebuild_locked(fic_id, None)?;
        let places = {
            let conn = self.conn();
            store::report(&conn, fic_id)?
                .and_then(|s| s.edit_places.get(&id).copied())
                .unwrap_or(0)
        };
        if places == 0 {
            {
                let conn = self.conn();
                conn.execute(
                    "DELETE FROM answers WHERE batch = (SELECT MAX(batch) FROM answers WHERE batch > 0) AND fic_id = ?1",
                    params![fic_id],
                )?;
            }
            self.put_back_edit(fic_id, Undo::Delete(id))?;
            return Err(Error::Invalid("That line could not be changed.".into()));
        }
        Ok(id)
    }

    /// Takes back a reader edit that could not change anything, then rebuilds the book.
    fn put_back_edit(&self, fic_id: i64, undo: Undo) -> Result<()> {
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            match undo {
                Undo::Delete(id) => {
                    tx.execute("DELETE FROM text_edits WHERE id = ?1", params![id])?;
                }
                Undo::Restore(e) => {
                    tx.execute(
                        "UPDATE text_edits SET new = ?2, removed = ?3, at = ?4 WHERE id = ?1",
                        params![e.id, e.new, e.removed as i64, e.at],
                    )?;
                }
            }
            tx.commit()?;
        }
        self.rebuild_locked(fic_id, None)
    }

    /// Changes one word everywhere in the book, as a new reader edit. Returns how many places changed.
    pub fn edit_everywhere(&self, fic_id: i64, old: String, new: String) -> Result<usize> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let old = tidy_line(&old)?;
        let new = tidy_line(&new)?;
        if old.split_whitespace().count() > 3 || new.split_whitespace().count() > 3 {
            return Err(Error::Invalid(
                "Only a word or a few words can change everywhere.".into(),
            ));
        }
        if old == new {
            return Err(Error::Invalid("Nothing would change.".into()));
        }
        let id = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let id = stamp::random_hex()?;
            let at = stamp::next(&tx)?;
            tx.execute(
                "INSERT INTO text_edits (id, fic_id, everywhere, chapter, nth, old, new, made_at, at, removed)
                 VALUES (?1, ?2, 1, 0, 0, ?3, ?4, ?5, ?5, 0)",
                params![id, fic_id, old, new, at],
            )?;
            tx.commit()?;
            id
        };
        self.rebuild_locked(fic_id, None)?;
        let conn = self.conn();
        Ok(store::report(&conn, fic_id)?
            .and_then(|s| s.edit_places.get(&id).copied())
            .unwrap_or(0))
    }

    /// Removes one of the reader's edits. The removal is kept, so it reaches the other devices.
    pub fn edit_remove(&self, fic_id: i64, id: &str) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let known: Option<i64> = tx
                .query_row(
                    "SELECT removed FROM text_edits WHERE id = ?1 AND fic_id = ?2",
                    params![id, fic_id],
                    |r| r.get(0),
                )
                .optional()?;
            match known {
                None => {
                    return Err(Error::Invalid("That change is not in this book.".into()));
                }
                Some(1) => return Ok(()),
                Some(_) => {}
            }
            let at = stamp::next(&tx)?;
            tx.execute(
                "UPDATE text_edits SET removed = 1, at = ?2 WHERE id = ?1",
                params![id, at],
            )?;
            tx.commit()?;
        }
        self.rebuild_locked(fic_id, None)
    }

    /// Whether American spelling is shown as Canadian. On until a person turns it off.
    pub fn canadian_spelling(&self) -> Result<bool> {
        Ok(spelling_of(&self.conn())?.0)
    }

    /// Turns Canadian spelling on or off, here and at the next sync on the other devices.
    /// The books follow with the next [`Library::refresh_fixes`].
    pub fn set_canadian_spelling(&self, on: bool) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if spelling_of(&tx)?.0 != on {
            let at = stamp::next(&tx)?;
            put_spelling(&tx, on, at)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Whether a book waits for [`Library::refresh_fixes`].
    pub fn fixes_wait(&self) -> Result<bool> {
        Ok(self.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM fics WHERE removed = 0 AND typo_rules < ?1)",
            params![RULES],
            |r| r.get(0),
        )?)
    }

    /// Typo fixes for old books, made again under the current rules. The most recently read
    /// books go first. `progress` gets (done, total) after each book. A book that fails is
    /// marked, so it is not tried again on every start; the next run of the rules tries it.
    pub fn refresh_fixes(
        &self,
        cancel: &AtomicBool,
        progress: &dyn Fn(usize, usize),
    ) -> Result<()> {
        let ids: Vec<i64> = {
            let conn = self.conn();
            let mut stmt = conn.prepare(
                "SELECT f.id FROM fics f LEFT JOIN spots s ON s.fic_id = f.id
                 WHERE f.removed = 0 AND f.typo_rules < ?1
                 ORDER BY (s.at IS NULL), s.at DESC, f.id",
            )?;
            let rows = stmt.query_map(params![RULES], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let total = ids.len();
        progress(0, total);
        for (n, id) in ids.into_iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            {
                let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
                if let Err(e) = self.rebuild_locked(id, None) {
                    eprintln!("Typo fixes could not be refreshed for book {id}: {e}");
                    let conn = self.conn();
                    conn.execute(
                        "UPDATE fics SET typo_rules = ?2 WHERE id = ?1",
                        params![id, RULES],
                    )?;
                }
            }
            progress(n + 1, total);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_word_opens_only_its_own_sentence() {
        let block = "Mara counted the boats. \"Four are missing!\" said Wren. Nobody answered him.";
        let at = |w: &str| block.find(w).unwrap();
        let s = sentence_around(block, at("said"));
        assert_eq!((s.sentence.as_str(), s.word_start), ("said Wren.", 0));
        let s = sentence_around(block, at("answered") + 3);
        assert_eq!(s.sentence, "Nobody answered him.");
        assert_eq!((s.word.as_str(), s.word_start), ("answered", 7));
        assert_eq!(
            sentence_around(block, 0).sentence,
            "Mara counted the boats."
        );
        assert_eq!(sentence_around(block, at("him")).word, "him");
    }

    #[test]
    fn short_block_is_the_whole_sentence_and_word_is_found() {
        let s = sentence_around("Mara saw the boats, mine too.", 13);
        assert_eq!(s.sentence, "Mara saw the boats, mine too.");
        assert_eq!(s.word, "boats");
        assert_eq!(s.word_start, 13);
    }

    #[test]
    fn long_block_gives_the_sentence_around_the_place() {
        let filler = "Quay kept the lamp lit. ".repeat(40);
        let block = format!("{filler}Mara said mine twice. {filler}");
        let at = block.find("mine").unwrap();
        let s = sentence_around(&block, cps(&block[..at]));
        assert_eq!(s.sentence, "Mara said mine twice.");
        assert_eq!(s.word, "mine");
        assert_eq!(s.word_start, 10);
    }

    #[test]
    fn offer_skips_punctuation_and_short_case_changes() {
        assert_eq!(offer_for("Mara saw mine.", "Mara saw mine!"), None);
        assert_eq!(offer_for("so is it", "So is it"), None);
        assert_eq!(
            offer_for("Mara took mine home.", "Mara took yours home."),
            Some(("mine".to_string(), "yours".to_string()))
        );
    }

    #[test]
    fn offer_needs_one_to_three_words_on_each_side() {
        assert_eq!(offer_for("a b c d e", "a x y z w"), None);
        assert_eq!(
            offer_for("the boat drifted", "the boats drifted"),
            Some(("boat".to_string(), "boats".to_string()))
        );
    }

    #[test]
    fn tidy_line_collapses_spaces_and_rejects_control_characters() {
        assert_eq!(tidy_line("  a \t b\n c ").unwrap(), "a b c");
        assert!(tidy_line("a\u{7}b").is_err());
        assert!(tidy_line("   ").is_err());
    }

    #[test]
    fn occurrence_counts_matches_before_the_place_in_order() {
        let blocks = vec![
            "Mara left.".to_string(),
            "Mara left. Mara left.".to_string(),
        ];
        // Second match in block 1 is the third in the chapter.
        assert_eq!(occurrence_at(&blocks, 1, 21, "Mara left."), Some(2));
        assert_eq!(occurrence_at(&blocks, 0, 0, "Mara left."), Some(0));
    }
}
