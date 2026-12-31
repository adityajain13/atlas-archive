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

/// A sorted list held as one string and line offsets. Misspelt lines are "wrong right".
struct WordList {
    text: String,
    starts: Vec<u32>,
    ends: Vec<u32>,
}

impl WordList {
    fn from_zlib(packed: &[u8]) -> WordList {
        let mut text = String::new();
        // A damaged list reads as empty; the tests check that each list loads.
        let _ = flate2::read::ZlibDecoder::new(packed).read_to_string(&mut text);
        let mut starts = Vec::new();
        let mut ends = Vec::new();
        let mut at = 0usize;
        for line in text.split('\n') {
            let line = line.trim_end_matches('\r');
            let end = at + line.len();
            if !line.is_empty() {
                starts.push(at as u32);
                ends.push(end as u32);
            }
            at = end + 1;
        }
        WordList { text, starts, ends }
    }

    fn len(&self) -> usize {
        self.starts.len()
    }

    fn line(&self, i: usize) -> &str {
        let s = self.starts[i] as usize;
        let e = self.ends[i] as usize;
        self.text.get(s..e).unwrap_or("")
    }

    /// The text after the first space of the entry for `needle`, or "" when the
    /// entry has none. `None` when the word is not in the list.
    fn find(&self, needle: &str) -> Option<&str> {
        let (mut lo, mut hi) = (0usize, self.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let line = self.line(mid);
            let key = line.split(' ').next().unwrap_or("");
            match key.cmp(needle) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    return Some(line.get(key.len()..).unwrap_or("").trim_start_matches(' '))
                }
            }
        }
        None
    }
}

struct Lists {
    known: WordList,
    common: WordList,
    misspelt: WordList,
}

fn lists() -> &'static Lists {
    static LISTS: OnceLock<Lists> = OnceLock::new();
    LISTS.get_or_init(|| Lists {
        known: WordList::from_zlib(include_bytes!("../data/known.txt.z")),
        common: WordList::from_zlib(include_bytes!("../data/common.txt.z")),
        misspelt: WordList::from_zlib(include_bytes!("../data/misspelt.txt.z")),
    })
}

fn is_known(word: &str) -> bool {
    lists().known.find(word).is_some()
}

fn is_common(word: &str) -> bool {
    lists().common.find(word).is_some()
}

// ---------------------------------------------------------------------------
// Rule words.
// ---------------------------------------------------------------------------

/// Doubled words that are always a mistake when repeated.
const DOUBLED_FIX: &[&str] = &[
    "the", "a", "an", "of", "to", "and", "or", "but", "if", "than", "from", "as", "they", "we",
    "would", "could", "should", "been", "your", "our", "their", "its", "into",
];

/// Doubled words that may be a deliberate repeat; the person decides.
const DOUBLED_ASK: &[&str] = &[
    "for", "with", "at", "by", "be", "this", "these", "those", "was", "were", "is", "are", "in",
    "on", "it", "he", "she", "him", "what", "who", "which", "when", "where", "have", "has", "did",
    "not", "me", "us", "two", "one", "her",
];

/// "gave her her coat": one is who, the other is whose.
const GIVES: &[&str] = &[
    "ask", "asked", "bring", "bringing", "brought", "buy", "cost", "costs", "costing", "gave",
    "get", "give", "given", "gives", "giving", "got", "hand", "handed", "handing", "hands", "keep",
    "lend", "lent", "let", "made", "make", "makes", "making", "offer", "offered", "pass", "passed",
    "passing", "read", "return", "returned", "sent", "show", "showed", "shown", "taught", "teach",
    "tell", "telling", "tells", "told", "took", "wish", "wished",
];

/// "went in in a hurry": what follows a second "in" that belongs there.
const IN_TIME: &[&str] = &[
    "about", "less", "under", "one", "two", "three", "four", "five", "ten", "time", "order",
    "case", "front", "seconds", "minutes",
];
const MOMENTS: &[&str] = &[
    "few", "sec", "second", "minute", "moment", "bit", "while", "hurry", "day", "week", "rush",
];

/// Said on purpose twice: "all there is is fog", "four four two".
const PAIRED: &[&str] = &["is", "was", "are", "were", "did", "has"];
const PAIR_LEADS: &[&str] = &["i", "he", "she", "it", "this", "they", "you", "we", "there"];
const JOINERS: &[&str] = &[
    "and", "but", "so", "as", "when", "if", "because", "then", "while", "or", "for", "since",
    "though", "that", "until",
];
const NUMBERS: &[&str] = &[
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];

/// Words from other languages, clipped words and slang that are one letter from a common
/// English word. They are not mistakes.
const LEAVE: &[&str] = &[
    "adorkable",
    "bleah",
    "cobre",
    "gotta",
    "hadta",
    "midol",
    "musta",
    "oughta",
    "parentis",
    "potahto",
    "premo",
    "shoulda",
    "skulle",
    "smexy",
    "soeur",
    "useta",
    "vilja",
    "wanta",
    "woulda",
];

/// Function words that can sit on either side of a run-together word ("cameto").
const GLUE: &[&str] = &[
    "to", "the", "of", "and", "was", "that", "with", "his", "from", "have", "had", "were", "they",
    "their", "would", "this",
];

const ENDINGS: &[&str] = &[
    "ed", "ing", "s", "es", "ly", "er", "est", "y", "ish", "able", "ness", "less", "like", "ful",
    "ers", "en",
];

const PREFIXES: &[&str] = &[
    "un", "re", "over", "out", "under", "non", "pre", "mis", "super", "anti", "half", "semi",
    "mini",
];

// ---------------------------------------------------------------------------
// Visible text: each character of a block, with the source bytes it came from.
// ---------------------------------------------------------------------------

/// One visible character. `ch` is ' ' for any run of whitespace and '\n' for a `<br>`
/// (a boundary that no rule crosses; its own source range is empty).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Vis {
    pub(crate) ch: char,
    pub(crate) start: usize,
    pub(crate) end: usize,
    italic: bool,
    /// Inside a link, preformatted text or code, or part of a URL or address.
    skip: bool,
}

pub(crate) struct BlockVis {
    pub(crate) vis: Vec<Vis>,
    heading: bool,
    pub(crate) divider: bool,
    /// The bytes it takes in the source, and whether that is only a part of an element.
    pub(crate) span: (usize, usize),
    pub(crate) run: bool,
}

const VOID_BREAK: &str = "br";

pub(crate) fn block_vis(src: &str) -> Vec<BlockVis> {
    let doc = blocks::parse(src);
    let spans: Vec<(usize, usize)> = doc.blocks.iter().map(|b| (b.start, b.end)).collect();
    let mut out: Vec<BlockVis> = doc
        .blocks
        .iter()
        .map(|b| BlockVis {
            vis: Vec::new(),
            heading: b.is_heading,
            divider: b.is_divider,
            span: (b.start, b.end),
            run: b.is_run,
        })
        .collect();
    let mut open: Vec<String> = Vec::new();
    let mut italic = 0usize;
    let mut skip = 0usize;
    for tok in markup::tokenize(src) {
        match tok {
            Token::Start {
                name,
                start,
                self_closing,
                ..
            } => {
                if name == VOID_BREAK {
                    if let Some(bi) = block_at(&spans, start) {
                        out[bi].vis.push(Vis {
                            ch: '\n',
                            start,
                            end: start,
                            italic: italic > 0,
                            skip: skip > 0,
                        });
                    }
                    continue;
                }
                if self_closing || markup::is_void(&name) {
                    continue;
                }
                adjust(&name, 1, &mut italic, &mut skip);
                open.push(name);
            }
            Token::End { name, .. } => {
                if open.contains(&name) {
                    while let Some(top) = open.pop() {
                        adjust(&top, -1, &mut italic, &mut skip);
                        if top == name {
                            break;
                        }
                    }
                }
            }
            Token::Text { start, end } => {
                add_text(&mut out, &spans, src, start, end, italic > 0, skip > 0);
            }
        }
    }
    for block in &mut out {
        mark_urls(&mut block.vis);
    }
    out
}

fn adjust(name: &str, step: i32, italic: &mut usize, skip: &mut usize) {
    let bump = |n: &mut usize| {
        if step > 0 {
            *n += 1;
        } else {
            *n = n.saturating_sub(1);
        }
    };
    match name {
        "em" | "i" => bump(italic),
        "a" | "pre" | "code" => bump(skip),
        _ => {}
    }
}

/// The block whose span holds `pos`, found by binary search over block starts.
fn block_at(spans: &[(usize, usize)], pos: usize) -> Option<usize> {
    let i = spans.partition_point(|&(s, _)| s <= pos);
    let k = i.checked_sub(1)?;
    (pos < spans[k].1).then_some(k)
}

fn add_text(
    out: &mut [BlockVis],
    spans: &[(usize, usize)],
    src: &str,
    start: usize,
    end: usize,
    italic: bool,
    skip: bool,
) {
    let Some(bi) = block_at(spans, start) else {
        return;
    };
    let Some(raw) = src.get(start..end) else {
        return;
    };
    let vis = &mut out[bi].vis;
    // Whitespace inside one text run collapses to one space. Runs that meet across a
    // tag stay as two spaces, so no rule fires on them: that is the safe side.
    let mut run_open = false;
    let mut i = 0usize;
    while i < raw.len() {
        let Some(c) = raw[i..].chars().next() else {
            break;
        };
        let (ch, len) = if c == '&' {
            entity_at(&raw[i..]).unwrap_or(('&', 1))
        } else {
            (c, c.len_utf8())
        };
        let (abs_s, abs_e) = (start + i, start + i + len);
        i += len;
        if ch.is_whitespace() {
            match vis.last_mut() {
                Some(last) if run_open => last.end = abs_e,
                _ => {
                    vis.push(Vis {
                        ch: ' ',
                        start: abs_s,
                        end: abs_e,
                        italic,
                        skip,
                    });
                    run_open = true;
                }
            }
        } else {
            run_open = false;
            // Treat a curly apostrophe as a straight one.
            let ch = if ch == '\u{2019}' { '\'' } else { ch };
            vis.push(Vis {
                ch,
                start: abs_s,
                end: abs_e,
                italic,
                skip,
            });
        }
    }
}

/// Decodes one entity at the start of `s`. Returns the character and the bytes used.
fn entity_at(s: &str) -> Option<(char, usize)> {
    let window = s.get(..s.len().min(12))?;
    let semi = window.find(';')?;
    let body = &s[1..semi];
    let ch = if let Some(num) = body.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse::<u32>().ok()?,
        };
        char::from_u32(code)?
    } else {
        match body {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => '\u{a0}',
            "ndash" => '\u{2013}',
            "mdash" => '\u{2014}',
            "hellip" => '\u{2026}',
            "lsquo" => '\u{2018}',
            "rsquo" => '\u{2019}',
            "ldquo" => '\u{201c}',
            "rdquo" => '\u{201d}',
            "eacute" => 'é',
            "egrave" => 'è',
            "ecirc" => 'ê',
            "aacute" => 'á',
            "agrave" => 'à',
            "acirc" => 'â',
            "auml" => 'ä',
            "iacute" => 'í',
            "iuml" => 'ï',
            "oacute" => 'ó',
            "ocirc" => 'ô',
            "ouml" => 'ö',
            "uacute" => 'ú',
            "uuml" => 'ü',
            "ntilde" => 'ñ',
            "ccedil" => 'ç',
            _ => return None,
        }
    };
    Some((ch, semi + 1))
}

/// Marks every character of a whitespace-free chunk that looks like a URL, an
/// address or a path, so that no rule reads inside it.
fn mark_urls(vis: &mut [Vis]) {
    let mut i = 0usize;
    while i < vis.len() {
        if vis[i].ch == ' ' || vis[i].ch == '\n' {
            i += 1;
            continue;
        }
        let s = i;
        while i < vis.len() && vis[i].ch != ' ' && vis[i].ch != '\n' {
            i += 1;
        }
        let chunk: String = vis[s..i].iter().map(|v| v.ch).collect();
        if chunk.contains("://") || chunk.contains("www.") || chunk.contains(['@', '/']) {
            for v in &mut vis[s..i] {
                v.skip = true;
            }
        }
    }
}

/// Counts every ASCII letter run in the book, lower-cased. Used for "seen once". A word with a
/// capital in the middle of a sentence is also counted as it is written ("Ines"): it is a name.
fn word_counts(sources: &[Option<String>]) -> HashMap<String, u32> {
    let mut counts = HashMap::new();
    for src in sources.iter().flatten() {
        if details::is_details_page(src) {
            continue;
        }
        for block in block_vis(src) {
            for run in letter_runs(&block.vis) {
                let at = run.s;
                let word = text_of(&block.vis, run);
                if word.starts_with(|c: char| c.is_ascii_uppercase())
                    && !sentence_start(&block.vis, at)
                {
                    *counts.entry(word.clone()).or_insert(0) += 1;
                }
                *counts.entry(word.to_ascii_lowercase()).or_insert(0) += 1;
            }
        }
    }
    counts
}

/// Reads one chapter's text. A chapter that is missing or not UTF-8 gives `None`.
pub(crate) fn chapter_text(book: &Epub, path: &str, problems: &mut Vec<String>) -> Option<String> {
    let entry = book.entry(path)?;
    match String::from_utf8(entry.data.clone()) {
        Ok(text) => Some(text),
        Err(_) => {
            problems.push(format!("{path} is not UTF-8 and was skipped"));
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Words in a block.
// ---------------------------------------------------------------------------

/// A maximal run of ASCII letters, as indices into a block's visible characters.
#[derive(Debug, Clone, Copy)]
struct Run {
    s: usize,
    e: usize,
}

fn letter_runs(vis: &[Vis]) -> Vec<Run> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < vis.len() {
        if vis[i].ch.is_ascii_alphabetic() {
            let s = i;
            while i < vis.len() && vis[i].ch.is_ascii_alphabetic() {
                i += 1;
            }
            out.push(Run { s, e: i });
        } else {
            i += 1;
        }
    }
    out
}

fn text_of(vis: &[Vis], run: Run) -> String {
    vis[run.s..run.e].iter().map(|v| v.ch).collect()
}

fn prev_char(vis: &[Vis], at: usize) -> Option<char> {
    at.checked_sub(1).map(|p| vis[p].ch)
}

fn next_char(vis: &[Vis], at: usize) -> Option<char> {
    vis.get(at).map(|v| v.ch)
}

/// A word that stands alone: not part of a longer token, URL, number or path.
fn is_clean_word(prev: Option<char>, next: Option<char>) -> bool {
    let prev_ok = prev.is_none_or(|c| !(c.is_alphanumeric() || "'-/@#.".contains(c)));
    let next_ok = next.is_none_or(|c| !(c.is_alphanumeric() || "'-/@".contains(c)));
    prev_ok && next_ok
}

struct Tok {
    s: usize,
    e: usize,
    text: String,
    lower: bool,
    cap: bool,
    italic: bool,
}

/// Words that may be fixed: clean, and outside links, code and URLs.
fn tokens(vis: &[Vis]) -> Vec<Tok> {
    letter_runs(vis)
        .into_iter()
        .filter(|r| {
            is_clean_word(prev_char(vis, r.s), next_char(vis, r.e))
                && !vis[r.s..r.e].iter().any(|v| v.skip)
        })
        .map(|r| {
            let text = text_of(vis, r);
            let lower = text.chars().all(|c| c.is_ascii_lowercase());
            let cap = text.starts_with(|c: char| c.is_ascii_uppercase())
                && text.chars().skip(1).all(|c| c.is_ascii_lowercase());
            let italic = vis[r.s..r.e].iter().any(|v| v.italic);
            Tok {
                s: r.s,
                e: r.e,
                text,
                lower,
                cap,
                italic,
            }
        })
        .collect()
}

/// A block of mostly unknown words is another or an invented language: no fixes.
/// Under 70% of its lower-case words known means no fixes.
fn mostly_known(vis: &[Vis]) -> bool {
    let (mut total, mut known) = (0usize, 0usize);
    for run in letter_runs(vis) {
        if run.e - run.s < 2 {
            continue;
        }
        let prev_ok = prev_char(vis, run.s).is_none_or(|c| !(c.is_alphanumeric() || c == '\''));
        let next_ok = next_char(vis, run.e).is_none_or(|c| !(c.is_alphanumeric() || c == '\''));
        if !(prev_ok && next_ok) {
            continue;
        }
        let text = text_of(vis, run);
        if !text.chars().all(|c| c.is_ascii_lowercase()) {
            continue;
        }
        total += 1;
        if is_known(&text) {
            known += 1;
        }
    }
    total == 0 || known * 10 >= total * 7
}

/// A capital letter that starts a sentence: block start, after . ! ? or an opening quote.
fn sentence_start(vis: &[Vis], at: usize) -> bool {
    let mut j = at;
    while j > 0 && vis[j - 1].ch == ' ' {
        j -= 1;
    }
    if j == 0 {
        return true;
    }
    matches!(
        vis[j - 1].ch,
        '.' | '!' | '?' | '"' | '\u{201c}' | '\u{2018}' | '\n'
    )
}

/// Two words that touch with a single space between them and nothing else.
fn one_space_between(vis: &[Vis], a_end: usize, b_start: usize) -> bool {
    b_start == a_end + 1 && vis[a_end].ch == ' '
}

/// True when `word` is ASCII and is covered by a known stem plus a usual ending or prefix,
/// or by two known words of three letters or more.
fn grown(word: &str) -> bool {
    let n = word.len();
    for end in ENDINGS {
        if word.ends_with(end) && n - end.len() >= 3 {
            let stem = &word[..n - end.len()];
            if is_known(stem) || is_known(&format!("{stem}e")) {
                return true;
            }
            let sb = stem.as_bytes();
            if sb.len() > 3
                && sb[sb.len() - 1] == sb[sb.len() - 2]
                && is_known(&stem[..stem.len() - 1])
            {
                return true;
            }
        }
    }
    for prefix in PREFIXES {
        if word.starts_with(prefix) && n - prefix.len() >= 3 && is_known(&word[prefix.len()..]) {
            return true;
        }
    }
    for i in 3..n.saturating_sub(2) {
        if n - i >= 3 && is_known(&word[..i]) && is_known(&word[i..]) {
            return true;
        }
    }
    false
}

/// The split of a run-together word, when there is exactly one. Both halves are two
/// letters or more, one half is a glue word and the other is common.
fn split_once(word: &str) -> Option<(String, String)> {
    let n = word.len();
    if n < 4 {
        return None;
    }
    let mut found = None;
    let mut count = 0usize;
    for j in 2..=n - 2 {
        let (a, b) = (&word[..j], &word[j..]);
        if (GLUE.contains(&a) && is_common(b)) || (GLUE.contains(&b) && is_common(a)) {
            count += 1;
            found = Some((a.to_string(), b.to_string()));
        }
    }
    if count == 1 {
        found
    } else {
        None
    }
}

/// Common words (4 letters or more) one edit away from `word`, each listed once.
fn near_common(word: &str) -> Vec<String> {
    let bytes = word.as_bytes();
    let n = bytes.len();
    let mut found = BTreeSet::new();
    let mut consider = |cand: Vec<u8>| {
        if let Ok(text) = String::from_utf8(cand) {
            if text.len() >= 4 && text != word && is_common(&text) {
                found.insert(text);
            }
        }
    };
    for i in 0..n {
        let mut del = bytes.to_vec();
        del.remove(i);
        consider(del);
    }
    for i in 0..n.saturating_sub(1) {
        let mut swapped = bytes.to_vec();
        swapped.swap(i, i + 1);
        consider(swapped);
    }
    for i in 0..n {
        for c in b'a'..=b'z' {
            if c != bytes[i] {
                let mut rep = bytes.to_vec();
                rep[i] = c;
                consider(rep);
            }
        }
    }
    for i in 0..=n {
        for c in b'a'..=b'z' {
            let mut ins = bytes.to_vec();
            ins.insert(i, c);
            consider(ins);
        }
    }
    found.into_iter().collect()
}

/// Whether a spelling question may be asked about `tokens[index]`: long enough,
/// not grown from known words, and both neighbours (when they touch it) known.
fn spelling_ok(vis: &[Vis], toks: &[Tok], index: usize, min_len: usize) -> bool {
    let tok = &toks[index];
    if tok.text.len() < min_len || grown(&tok.text) {
        return false;
    }
    let before = index.checked_sub(1).map(|i| &toks[i]);
    let after = toks.get(index + 1);
    let touches = |other: &Tok, is_before: bool| {
        if is_before {
            one_space_between(vis, other.e, tok.s)
        } else {
            one_space_between(vis, tok.e, other.s)
        }
    };
    let unknown = |other: &Tok| !is_known(&other.text.to_ascii_lowercase());
    if let Some(b) = before {
        if touches(b, true) && unknown(b) {
            return false;
        }
    }
    if let Some(a) = after {
        if touches(a, false) && unknown(a) {
            return false;
        }
    }
    true
}

/// Whether a doubled word that is asked about is good English where it stands.
fn meant_twice(vis: &[Vis], toks: &[Tok], i: usize) -> bool {
    let word = toks[i + 1].text.as_str();
    let near = |at: Option<usize>, a_first: bool| -> Option<String> {
        let t = toks.get(at?)?;
        let touches = if a_first {
            one_space_between(vis, t.e, toks[i].s)
        } else {
            one_space_between(vis, toks[i + 1].e, t.s)
        };
        touches.then(|| t.text.to_ascii_lowercase())
    };
    let follows = |a: usize| {
        let (x, y) = (toks.get(a)?, toks.get(a + 1)?);
        one_space_between(vis, x.e, y.s).then_some((x, y))
    };
    let before = near(i.checked_sub(1), true).unwrap_or_default();
    let after = near(Some(i + 2), false).unwrap_or_default();
    let earlier = i
        .checked_sub(2)
        .and_then(follows)
        .map(|(x, _)| x.text.to_ascii_lowercase())
        .unwrap_or_default();
    let later = follows(i + 2).map_or("", |(_, y)| y.text.as_str());
    let (before, after, earlier) = (before.as_str(), after.as_str(), earlier.as_str());
    match word {
        "her" => GIVES.contains(&before) && !after.is_empty(),
        "in" => IN_TIME.contains(&after) || (after == "a" && MOMENTS.contains(&later)),
        _ if NUMBERS.contains(&word) => NUMBERS.contains(&before) || NUMBERS.contains(&after),
        _ if PAIRED.contains(&word) => {
            (before == "that" && earlier == "those")
                || (PAIR_LEADS.contains(&before)
                    && !earlier.is_empty()
                    && !JOINERS.contains(&earlier))
        }
        _ => false,
    }
}

/// What a doubled word was more likely meant to be, when that is not the word once:
/// "in in instant" is "in an instant", and "what is is" is "what is it".
fn slip_of(vis: &[Vis], toks: &[Tok], i: usize) -> Option<String> {
    let (a, b) = (&toks[i], &toks[i + 1]);
    let after = toks
        .get(i + 2)
        .filter(|t| one_space_between(vis, b.e, t.s))
        .map(|t| t.text.as_str());
    let before = i
        .checked_sub(1)
        .map(|p| &toks[p])
        .filter(|t| one_space_between(vis, t.e, a.s))
        .map(|t| t.text.to_ascii_lowercase());
    match b.text.as_str() {
        "in" => match after? {
            "instant" | "effort" | "attempt" | "hour" | "instance" | "alley" | "envelope" => {
                Some(format!("{} an", a.text))
            }
            "moment" | "flash" | "minute" | "second" | "hurry" | "way" | "while" | "row" => {
                Some(format!("{} a", a.text))
            }
            _ => None,
        },
        "is" => matches!(before?.as_str(), "what" | "who" | "where" | "how" | "when")
            .then(|| format!("{} it", a.text)),
        _ => None,
    }
}

/// The word was cut off in the middle by the speaker: "it is Wednes- no, Friday".
fn cut_off(vis: &[Vis], tok: &Tok) -> bool {
    let mut at = tok.e;
    while at < vis.len() && vis[at].ch == ' ' {
        at += 1;
    }
    let Some(next) = vis.get(at).map(|v| v.ch) else {
        return false;
    };
    let dots = next == '.' && vis.get(at + 1).is_some_and(|v| v.ch == '.');
    if !(dots || matches!(next, '\u{2026}' | '\u{2013}' | '\u{2014}' | '-')) {
        return false;
    }
    let list = &lists().common;
    let (mut lo, mut hi) = (0usize, list.len());
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if list.line(mid) < tok.text.as_str() {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo < list.len() && list.line(lo).starts_with(&tok.text)
}

/// Sounds that change in an accent or a lisp written out: what is on the page, what is meant.
const ACCENTS: &[(&str, &str)] = &[
    ("w", "r"),
    ("w", "l"),
    ("v", "w"),
    ("z", "s"),
    ("s", "z"),
    ("d", "th"),
    ("z", "th"),
    ("f", "th"),
    ("v", "th"),
    ("sh", "s"),
    ("ss", "s"),
    ("in", "ing"),
    ("ah", "a"),
    ("t", "d"),
    ("b", "p"),
    ("k", "g"),
];

/// Whether `word` is `right` said with an accent: one sound swapped for another.
fn accent_swap(word: &str, right: &str) -> bool {
    ACCENTS.iter().any(|(said, meant)| {
        word.match_indices(said).any(|(at, _)| {
            word[..at].len() + meant.len() + word.len() - at - said.len() == right.len()
                && right.starts_with(&word[..at])
                && right[at..].starts_with(meant)
                && right[at + meant.len()..] == word[at + said.len()..]
        })
    })
}

/// How many other words of the same speech are not English: an accent, a dialect, a lisp.
/// Only speech counts, from one quotation mark to the next. A word the book uses often is
/// one of its own (a spell, a gadget), not an accent.
fn odd_words_near(vis: &[Vis], toks: &[Tok], index: usize, counts: &HashMap<String, u32>) -> usize {
    let is_quote = |c: char| matches!(c, '"' | '\u{201c}' | '\u{201d}');
    let t = &toks[index];
    let from = vis[..t.s].iter().rposition(|v| is_quote(v.ch)).unwrap_or(0);
    let to = vis[t.e..]
        .iter()
        .position(|v| is_quote(v.ch))
        .map_or(vis.len(), |p| t.e + p);
    toks.iter()
        .filter(|o| o.s >= from && o.e <= to && o.s != t.s && o.lower && o.text.len() > 1)
        .filter(|o| !is_known(&o.text) && lists().misspelt.find(&o.text).is_none())
        .filter(|o| counts.get(&o.text).copied().unwrap_or(0) <= 3)
        .filter(|o| split_once(&o.text).is_none())
        .count()
}

/// Speech is odd on purpose here, or the word is a real one from elsewhere.
fn left_alone(
    vis: &[Vis],
    toks: &[Tok],
    index: usize,
    right: &str,
    odd: usize,
    counts: &HashMap<String, u32>,
) -> bool {
    let t = &toks[index];
    LEAVE.contains(&t.text.as_str())
        || cut_off(vis, t)
        || accent_swap(&t.text, right)
        || odd_words_near(vis, toks, index, counts) > odd
}

// ---------------------------------------------------------------------------
// The rules.
// ---------------------------------------------------------------------------

/// A fix found in one block, before any answer is applied.
struct Found {
    kind: FixKind,
    s: usize,
    e: usize,
    new: String,
    sure: bool,
}

/// Claims visible characters for a fix. Returns false when any is already claimed:
/// one place gets at most one fix, and earlier rules win.
fn claim(claimed: &mut [bool], s: usize, e: usize) -> bool {
    if claimed[s..e].iter().any(|&c| c) {
        return false;
    }
    for c in &mut claimed[s..e] {
        *c = true;
    }
    true
}

fn capitalise(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn find_fixes(vis: &[Vis], counts: &HashMap<String, u32>) -> Vec<Found> {
    let mut claimed = vec![false; vis.len()];
    // 0. A character written as its code, such as `&quot;` in the text itself. This is
    // damage in any language, so it does not wait for the block to look like English.
    let mut found = broken_codes(vis, &mut claimed);
    if vis.is_empty() || !mostly_known(vis) {
        return found;
    }
    let toks = tokens(vis);

    // 1. Doubled word: "the the". Not when three or more repeat in a row.
    for i in 0..toks.len().saturating_sub(1) {
        let (a, b) = (&toks[i], &toks[i + 1]);
        if !one_space_between(vis, a.e, b.s) || !b.lower || a.text.to_ascii_lowercase() != b.text {
            continue;
        }
        let sure = if DOUBLED_FIX.contains(&b.text.as_str()) {
            true
        } else if DOUBLED_ASK.contains(&b.text.as_str()) {
            false
        } else {
            continue;
        };
        let touches_before = i > 0
            && one_space_between(vis, toks[i - 1].e, a.s)
            && toks[i - 1].text.eq_ignore_ascii_case(&a.text);
        let touches_after = i + 2 < toks.len()
            && one_space_between(vis, b.e, toks[i + 2].s)
            && toks[i + 2].text.eq_ignore_ascii_case(&b.text);
        if touches_before || touches_after || (!sure && meant_twice(vis, &toks, i)) {
            continue;
        }
        if claim(&mut claimed, a.s, b.e) {
            // The first word keeps its capital, so "The the" becomes "The".
            let slip = (!sure).then(|| slip_of(vis, &toks, i)).flatten();
            found.push(Found {
                kind: FixKind::Doubled,
                s: a.s,
                e: b.e,
                new: slip.unwrap_or_else(|| a.text.clone()),
                sure,
            });
        }
    }

    // 2. Known misspelling, lower case, or a capital that starts a sentence.
    for (index, t) in toks.iter().enumerate() {
        if t.text.len() < 4 || odd_words_near(vis, &toks, index, counts) > 1 {
            continue;
        }
        if !(t.lower || (t.cap && sentence_start(vis, t.s))) {
            continue;
        }
        let lower = t.text.to_ascii_lowercase();
        let Some(right) = lists().misspelt.find(&lower) else {
            continue;
        };
        // A name is not a mistake. One that only ever starts a sentence cannot be told from
        // a word, so a capital needs a longer word that the book has once.
        if counts.contains_key(&capitalise(&lower))
            || (t.cap && (lower.len() < 6 || counts.get(&lower).copied() != Some(1)))
        {
            continue;
        }
        let new = if t.cap {
            capitalise(right)
        } else {
            right.to_string()
        };
        if claim(&mut claimed, t.s, t.e) {
            found.push(Found {
                kind: FixKind::Misspelt,
                s: t.s,
                e: t.e,
                new,
                sure: true,
            });
        }
    }

    // 3 and 5. Run-together word (sure) and one-letter-off spelling (asked).
    for (index, t) in toks.iter().enumerate() {
        if !t.lower || t.italic || t.text.len() < 4 {
            continue;
        }
        let w = t.text.as_str();
        if is_known(w)
            || lists().misspelt.find(w).is_some()
            || counts.get(&t.text).copied() != Some(1)
        {
            continue;
        }
        let near = near_common(w);
        let fix = match split_once(w) {
            Some((a, b)) if near.is_empty() => Some((FixKind::Stuck, format!("{a} {b}"), true)),
            // The spelling question replaces a run-together fix when there is one near word.
            Some(_) if near.len() == 1 => spelling_ok(vis, &toks, index, 4)
                .then(|| (FixKind::Spelling, near[0].clone(), false)),
            Some(_) => None,
            None if near.len() == 1 => spelling_ok(vis, &toks, index, 5)
                .then(|| (FixKind::Spelling, near[0].clone(), false)),
            None => None,
        };
        if let Some((kind, new, sure)) = fix {
            // Two words run together are sure enough to pass one odd neighbour.
            if left_alone(vis, &toks, index, &new, usize::from(sure), counts) {
                continue;
            }
            if claim(&mut claimed, t.s, t.e) {
                found.push(Found {
                    kind,
                    s: t.s,
                    e: t.e,
                    new,
                    sure,
                });
            }
        }
    }

    // 4. Missing space after a mark: "Hello,world", "word.Word".
    for m in 0..vis.len() {
        let mark = vis[m].ch;
        if !matches!(mark, ',' | ';' | '!' | '?' | '.') {
            continue;
        }
        let mut l = m;
        while l > 0 && vis[l - 1].ch.is_ascii_alphabetic() {
            l -= 1;
        }
        let mut r = m + 1;
        while r < vis.len() && vis[r].ch.is_ascii_alphabetic() {
            r += 1;
        }
        // "&name;" is a code this file does not know, not a word and a semicolon.
        if mark == ';' && follows_ampersand(vis, l) {
            continue;
        }
        if m - l < 2 || r - (m + 1) < 2 || vis[l..r].iter().any(|v| v.skip) {
            continue;
        }
        if !spacing_edges_ok(vis, l, r) {
            continue;
        }
        let left = text_of(vis, Run { s: l, e: m });
        let right = text_of(vis, Run { s: m + 1, e: r });
        let left_lower = left.to_ascii_lowercase();
        let right_lower = right.to_ascii_lowercase();
        let ok = if mark == '.' {
            left.chars().all(|c| c.is_ascii_lowercase())
                && right.starts_with(|c: char| c.is_ascii_uppercase())
                && right.chars().skip(1).all(|c| c.is_ascii_lowercase())
                && is_known(&left_lower)
                && is_known(&right_lower)
        } else {
            is_known(&left_lower) && is_known(&right_lower)
        };
        if ok && claim(&mut claimed, l, r) {
            found.push(Found {
                kind: FixKind::Spacing,
                s: l,
                e: r,
                new: format!("{left}{mark} {right}"),
                sure: true,
            });
        }
    }
    found
}

// ---------------------------------------------------------------------------
// American and Canadian spelling.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spelling {
    Canadian,
    American,
}

/// Every pair of the list, both ways. Lines are "american canadian".
fn spellings(to: Spelling) -> &'static HashMap<&'static str, &'static str> {
    type Both = [HashMap<&'static str, &'static str>; 2];
    static PAIRS: OnceLock<Both> = OnceLock::new();
    let both = PAIRS.get_or_init(|| {
        let pairs = || {
            include_str!("../data/canadian.txt")
                .lines()
                .filter_map(|l| l.split_once(' '))
        };
        [pairs().collect(), pairs().map(|(a, c)| (c, a)).collect()]
    });
    &both[usize::from(to == Spelling::American)]
}

/// Words that say a "meter" after them is a length and not a device.
const AMOUNTS: &[&str] = &[
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
    "twelve", "fifteen", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty",
    "ninety", "hundred", "thousand", "few", "several", "couple", "dozen", "square", "cubic", "per",
];
/// Words that say the same about a "meter" before them.
const LENGTHS: &[&str] = &[
    "away", "from", "long", "high", "wide", "tall", "apart", "deep", "thick", "above", "below",
    "behind", "ahead",
];

/// The words of a block to spell the other way: their place and the new word. A word with a
/// capital inside a sentence is a name, and so is that word wherever else it has a capital:
/// Pearl Harbor and Ms. Gray keep theirs. A word inside an address, a link or code is left out.
fn respellings(
    vis: &[Vis],
    counts: &HashMap<String, u32>,
    to: Spelling,
) -> Vec<(usize, usize, String)> {
    let pairs = spellings(to);
    let runs = letter_runs(vis);
    let mut out = Vec::new();
    for (i, r) in runs.iter().enumerate() {
        let edge =
            |c: Option<char>, bad: &str| c.is_some_and(|c| c.is_alphanumeric() || bad.contains(c));
        if edge(prev_char(vis, r.s), "'/@#._") || edge(next_char(vis, r.e), "/@_") {
            continue;
        }
        if vis[r.s..r.e].iter().any(|v| v.skip) {
            continue;
        }
        let word = text_of(vis, *r);
        let lower = word.to_ascii_lowercase();
        // The neighbour that one space or hyphen joins to this word.
        let beside = |a: Option<&Run>, b: Option<&Run>| -> String {
            match (a, b) {
                (Some(a), Some(b)) if b.s == a.e + 1 && matches!(vis[a.e].ch, ' ' | '-') => {
                    text_of(vis, if b.s == r.s { *a } else { *b }).to_ascii_lowercase()
                }
                _ => String::new(),
            }
        };
        let before = beside(i.checked_sub(1).map(|p| &runs[p]), Some(r));
        let after = beside(Some(r), runs.get(i + 1));
        let new = match lower.as_str() {
            "meter" | "meters" if to == Spelling::Canadian => {
                let digit = r.s >= 2
                    && matches!(vis[r.s - 1].ch, ' ' | '-')
                    && vis[r.s - 2].ch.is_ascii_digit();
                if !(digit
                    || AMOUNTS.contains(&before.as_str())
                    || LENGTHS.contains(&after.as_str()))
                {
                    continue;
                }
                if lower == "meter" {
                    "metre"
                } else {
                    "metres"
                }
            }
            // Latin.
            "rigor" if after == "mortis" => continue,
            _ => match pairs.get(lower.as_str()) {
                Some(new) => new,
                None => continue,
            },
        };
        let first_only = word[1..].chars().all(|c| c.is_ascii_lowercase());
        let new = if word == lower {
            new.to_string()
        } else if counts.contains_key(&capitalise(&lower)) {
            continue;
        } else if first_only && sentence_start(vis, r.s) {
            capitalise(new)
        } else if word.len() > 2 && word.chars().all(|c| c.is_ascii_uppercase()) {
            new.to_ascii_uppercase()
        } else {
            continue;
        };
        out.push((r.s, r.e, new));
    }
    out
}

/// One line of plain text, spelt as [`respellings`] would spell it in the book.
fn respell_line(line: &str, counts: &HashMap<String, u32>, to: Spelling) -> String {
    let vis: Vec<Vis> = line
        .char_indices()
        .map(|(i, ch)| Vis {
            ch: if ch == '\u{2019}' { '\'' } else { ch },
            start: i,
            end: i + ch.len_utf8(),
            italic: false,
            skip: false,
        })
        .collect();
    let mut splices: Vec<Splice> = respellings(&vis, counts, to)
        .into_iter()
        .map(|(s, e, new)| (vis[s].start, vis[e - 1].end, new))
        .collect();
    apply_splices(line, &mut splices).unwrap_or_else(|| line.to_string())
}

/// The longest code looked for after an ampersand, its semicolon left out.
const CODE_MAX: usize = 8;

/// Finds characters that the text shows as their code: "&quot;", "&#39;", "&amp;quot;",
/// also with one space after the ampersand. Each becomes the character it stands for.
/// They are listed as spacing fixes, so that older apps can still read a synced list.
fn broken_codes(vis: &[Vis], claimed: &mut [bool]) -> Vec<Found> {
    let mut found = Vec::new();
    let mut i = 0usize;
    while i < vis.len() {
        let mut hit = None;
        if vis[i].ch == '&' {
            // "&amp;quot;" is a code written twice over: read on while each one gives "&".
            let mut at = i;
            while let Some((ch, end)) = code_at(vis, at) {
                hit = Some((ch, end));
                if ch != '&' {
                    break;
                }
                at = end - 1;
            }
        }
        let Some((ch, end)) = hit else {
            i += 1;
            continue;
        };
        if !vis[i..end].iter().any(|v| v.skip) && claim(claimed, i, end) {
            found.push(Found {
                kind: FixKind::Spacing,
                s: i,
                e: end,
                new: ch.to_string(),
                sure: true,
            });
        }
        i = end;
    }
    found
}

/// Reads one code whose ampersand is at `at`; when `at` is the semicolon of a code just
/// read, that code stood for the ampersand. Returns the character and the end.
fn code_at(vis: &[Vis], at: usize) -> Option<(char, usize)> {
    let mut s = at + 1;
    if vis.get(at)?.ch == '&' && vis.get(s)?.ch == ' ' {
        s += 1;
    }
    let len = vis[s.min(vis.len())..]
        .iter()
        .take(CODE_MAX + 1)
        .position(|v| v.ch == ';')?;
    let body: String = vis[s..s + len].iter().map(|v| v.ch).collect();
    let (ch, _) = entity_at(&format!("&{body};"))?;
    let ch = if ch.is_whitespace() { ' ' } else { ch };
    (!ch.is_control()).then_some((ch, s + len + 1))
}

/// Whether the letters that start at `l` come right after "&" or "& ".
fn follows_ampersand(vis: &[Vis], l: usize) -> bool {
    match prev_char(vis, l) {
        Some('&') => true,
        Some(' ') => prev_char(vis, l - 1) == Some('&'),
        _ => false,
    }
}

/// The letters either side of a mark must not be part of a longer dotted, slashed or
/// address-like thing.
fn spacing_edges_ok(vis: &[Vis], l: usize, r: usize) -> bool {
    let before_ok = match prev_char(vis, l) {
        None => true,
        Some('.') => !(l >= 2 && vis[l - 2].ch.is_alphanumeric()),
        Some(c) => !(c.is_alphanumeric() || "/@#-'".contains(c)),
    };
    let after_ok = match next_char(vis, r) {
        None => true,
        Some('.') => !(r + 1 < vis.len() && vis[r + 1].ch.is_alphanumeric()),
        Some(c) => !(c.is_alphanumeric() || "/@#-'".contains(c)),
    };
    before_ok && after_ok
}

// ---------------------------------------------------------------------------
// Applying changes to the source.
// ---------------------------------------------------------------------------

/// A source splice: replace the bytes `start..end` with `text`.
type Splice = (usize, usize, String);

/// Splices that change only the characters that differ between the visible text
/// `vis[s..e]` and `new`. Tags and entities outside those characters stay byte-identical.
fn replacement_splices(vis: &[Vis], s: usize, e: usize, new: &str, out: &mut Vec<Splice>) {
    let old: Vec<char> = vis[s..e].iter().map(|v| v.ch).collect();
    let new_chars: Vec<char> = new.chars().collect();
    let shorter = old.len().min(new_chars.len());
    let mut p = 0usize;
    while p < shorter && old[p] == new_chars[p] {
        p += 1;
    }
    let mut q = 0usize;
    while q < shorter - p && old[old.len() - 1 - q] == new_chars[new_chars.len() - 1 - q] {
        q += 1;
    }
    let old_mid = old.len() - p - q;
    let new_mid: String = new_chars[p..new_chars.len() - q].iter().collect();
    let first = s + p;
    if old_mid == 0 {
        if new_mid.is_empty() || vis.is_empty() {
            return;
        }
        // Insert after the character before the change, which keeps the text in its own node.
        let at = if first > 0 {
            vis[first - 1].end
        } else {
            vis[first].start
        };
        out.push((at, at, escape_text(&new_mid)));
        return;
    }
    for (k, v) in vis[first..first + old_mid].iter().enumerate() {
        let text = if k == 0 {
            escape_text(&new_mid)
        } else {
            String::new()
        };
        if v.start == v.end && text.is_empty() {
            continue;
        }
        out.push((v.start, v.end, text));
    }
}

/// Escapes new text for a text node. Entities already in the source are not touched.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// Applies non-overlapping splices to `src`. `None` when the splices overlap or
/// would cut a character in half.
fn apply_splices(src: &str, splices: &mut [Splice]) -> Option<String> {
    splices.sort_by_key(|s| (s.0, s.1));
    let mut out = String::with_capacity(src.len() + 64);
    let mut at = 0usize;
    for (s, e, text) in splices.iter() {
        if *s < at || *e < *s {
            return None;
        }
        out.push_str(src.get(at..*s)?);
        out.push_str(text);
        at = *e;
    }
    out.push_str(src.get(at..)?);
    Some(out)
}

/// The text a block would show if the given visible spans were replaced.
fn text_after(vis: &[Vis], spans: &[(usize, usize)], new: &str) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    let mut k = 0usize;
    while i < vis.len() {
        if k < spans.len() && spans[k].0 == i {
            out.push_str(new);
            i = spans[k].1;
            k += 1;
        } else {
            out.push(vis[i].ch);
            i += 1;
        }
    }
    out
}

/// Whole-word matches of `old` in a block: not inside a longer word. An apostrophe or
/// hyphen joins words only when letters sit on both of its sides.
fn find_matches(vis: &[Vis], old: &[char], whole: bool) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let n = old.len();
    if n == 0 || n > vis.len() {
        return found;
    }
    let mut i = 0usize;
    while i + n <= vis.len() {
        let hit = vis[i..i + n].iter().zip(old).all(|(v, c)| v.ch == *c);
        if hit && (!whole || whole_word_edges(vis, i, i + n)) {
            found.push((i, i + n));
            i += n;
        } else {
            i += 1;
        }
    }
    found
}

fn whole_word_edges(vis: &[Vis], s: usize, e: usize) -> bool {
    let left_ok = match s.checked_sub(1).map(|p| vis[p].ch) {
        None => true,
        Some(c) if c == '\'' || c == '-' => !(s >= 2 && vis[s - 2].ch.is_alphabetic()),
        Some(c) => !c.is_alphanumeric(),
    };
    let right_ok = match vis.get(e).map(|v| v.ch) {
        None => true,
        Some(c) if c == '\'' || c == '-' => !vis.get(e + 1).is_some_and(|v| v.ch.is_alphabetic()),
        Some(c) => !c.is_alphanumeric(),
    };
    left_ok && right_ok
}

/// Normalises a query from the reader: curly apostrophes, and any run of whitespace
/// becomes one space.
fn normalize_query(text: &str) -> Vec<char> {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    joined
        .chars()
        .map(|c| if c == '\u{2019}' { '\'' } else { c })
        .collect()
}

/// Every whole-word match in the chapter. With `new` given, the splices are added to
/// `out`; a block the edit would leave blank is skipped. Returns the places changed.
fn everywhere_in(src: &str, old: &[char], new: Option<&str>, out: &mut Vec<Splice>) -> usize {
    let mut total = 0usize;
    for block in block_vis(src) {
        let matches = find_matches(&block.vis, old, true);
        if matches.is_empty() {
            continue;
        }
        if let Some(new) = new {
            if text_after(&block.vis, &matches, new).trim().is_empty() {
                continue;
            }
            for &(s, e) in &matches {
                replacement_splices(&block.vis, s, e, new, out);
            }
        }
        total += matches.len();
    }
    total
}

fn apply_everywhere(
    cur: &mut [Option<String>],
    old: &[char],
    new: &str,
    problems: &mut Vec<String>,
) -> usize {
    let mut total = 0usize;
    for (ci, slot) in cur.iter_mut().enumerate() {
        let Some(src) = slot.clone() else { continue };
        let mut splices = Vec::new();
        let n = everywhere_in(&src, old, Some(new), &mut splices);
        if n == 0 {
            continue;
        }
        match apply_splices(&src, &mut splices).filter(|s| still_valid(&src, s)) {
            Some(text) => {
                *slot = Some(text);
                total += n;
            }
            None => problems.push(format!(
                "chapter {} was left unchanged by an edit: it would break the markup",
                ci + 1
            )),
        }
    }
    total
}

/// The one match a sentence edit means: the nth in its chapter, else the only one in the book.
fn apply_sentence(
    cur: &mut [Option<String>],
    edit: &Edit,
    old: &[char],
    problems: &mut Vec<String>,
) -> usize {
    let sentence_hits = |src: &str| -> Vec<(usize, usize, usize)> {
        block_vis(src)
            .iter()
            .enumerate()
            .flat_map(|(bi, b)| {
                find_matches(&b.vis, old, false)
                    .into_iter()
                    .map(move |(s, e)| (bi, s, e))
            })
            .collect()
    };
    let mut chosen: Option<(usize, usize, usize, usize)> = None;
    if let Some(Some(src)) = cur.get(edit.chapter) {
        if let Some(&(bi, s, e)) = sentence_hits(src).get(edit.nth) {
            chosen = Some((edit.chapter, bi, s, e));
        }
    }
    if chosen.is_none() {
        let mut all = Vec::new();
        for (ci, slot) in cur.iter().enumerate() {
            if let Some(src) = slot {
                for (bi, s, e) in sentence_hits(src) {
                    all.push((ci, bi, s, e));
                }
            }
        }
        if all.len() == 1 {
            chosen = Some(all[0]);
        }
    }
    let Some((ci, bi, s, e)) = chosen else {
        return 0;
    };
    let Some(src) = cur[ci].clone() else {
        return 0;
    };
    let blocks = block_vis(&src);
    let vis = &blocks[bi].vis;
    if text_after(vis, &[(s, e)], &edit.new).trim().is_empty() {
        return 0;
    }
    let mut splices = Vec::new();
    replacement_splices(vis, s, e, &edit.new, &mut splices);
    match apply_splices(&src, &mut splices).filter(|t| still_valid(&src, t)) {
        Some(text) => {
            cur[ci] = Some(text);
            1
        }
        None => {
            problems.push(format!(
                "chapter {} was left unchanged by an edit: it would break the markup",
                ci + 1
            ));
            0
        }
    }
}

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

fn is_boundary(c: char) -> bool {
    c == ' ' || c == '\n'
}

/// Up to 60 characters before `at` in the block, cut at a word.
fn context_before(vis: &[Vis], at: usize) -> String {
    let start = at.saturating_sub(60);
    let mut chunk: Vec<char> = vis[start..at].iter().map(|v| v.ch).collect();
    if start > 0 {
        match chunk.iter().position(|&c| is_boundary(c)) {
            Some(p) => {
                chunk.drain(..=p);
            }
            None => chunk.clear(),
        }
    }
    chunk.into_iter().collect()
}

/// Up to 60 characters after `at` in the block, cut at a word.
fn context_after(vis: &[Vis], at: usize) -> String {
    let end = (at + 60).min(vis.len());
    let mut chunk: Vec<char> = vis[at..end].iter().map(|v| v.ch).collect();
    if end < vis.len() {
        match chunk.iter().rposition(|&c| is_boundary(c)) {
            Some(p) => chunk.truncate(p),
            None => chunk.clear(),
        }
    }
    chunk.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_load_sorted_and_non_empty() {
        let l = lists();
        assert!(l.known.len() > 100_000);
        assert!(l.common.len() > 5_000);
        assert!(l.misspelt.len() > 10_000);
        assert_eq!(l.misspelt.find("aaccess").map(str::trim), Some("access"));
    }
}
