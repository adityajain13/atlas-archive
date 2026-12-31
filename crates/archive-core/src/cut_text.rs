//! Text a person deleted in the reader. It can be a part of a line or several paragraphs,
//! so it is found by its characters alone: spaces, line breaks and markup in between do
//! not count, as the page and the book's source never have the same ones.

use crate::epub::Epub;
use crate::markup::{self, Token};
use crate::typos::{block_vis, chapter_text, BlockVis, Edit};
use crate::write::still_valid;
use crate::Error;

/// How much of each end is looked for when the text in the middle has changed since, such as
/// by a new typo rule.
const ANCHOR: usize = 24;

/// Where a deleted text stands in a chapter's source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutPlace {
    pub start: usize,
    pub end: usize,
    /// The source of the whole chapter.
    pub source: String,
}

/// One character that is not a space: which block it is in, and which of its characters.
type Mark = (char, usize, usize);

/// The characters that count, from plain text.
pub fn marks_of(text: &str) -> Vec<char> {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '\u{2019}' { '\'' } else { c })
        .collect()
}

/// Every place where `text` begins in `all`.
pub fn starts_of(all: &[char], text: &[char]) -> Vec<usize> {
    if text.is_empty() || text.len() > all.len() {
        return Vec::new();
    }
    (0..=all.len() - text.len())
        .filter(|&i| all[i] == text[0] && all[i..i + text.len()] == *text)
        .collect()
}

fn marks(blocks: &[BlockVis]) -> Vec<Mark> {
    let mut out = Vec::new();
    for (bi, b) in blocks.iter().enumerate() {
        for (vi, v) in b.vis.iter().enumerate() {
            if !v.ch.is_whitespace() {
                out.push((v.ch, bi, vi));
            }
        }
    }
    out
}

/// The one place where both ends of the text stand about as far apart as they did.
fn by_its_ends(all: &[char], text: &[char]) -> Option<(usize, usize)> {
    if text.len() < ANCHOR * 3 {
        return None;
    }
    let heads = starts_of(all, &text[..ANCHOR]);
    let tails = starts_of(all, &text[text.len() - ANCHOR..]);
    let slack = 8.max(text.len() / 20);
    let mut found = heads.iter().flat_map(|&h| {
        tails
            .iter()
            .map(move |&t| (h, t + ANCHOR))
            .filter(|&(h, e)| e > h && (e - h).abs_diff(text.len()) <= slack)
    });
    let one = found.next()?;
    found.next().is_none().then_some(one)
}

/// The place in one chapter: the `nth` match, or the one that has changed a little.
fn find(all: &[char], text: &[char], nth: usize) -> Option<(usize, usize)> {
    let starts = starts_of(all, text);
    if let Some(&s) = starts.get(nth) {
        return Some((s, s + text.len()));
    }
    match starts.as_slice() {
        [s] => Some((*s, *s + text.len())),
        [] => by_its_ends(all, text),
        _ => None,
    }
}

/// Where `text` stands in the chapter at `path` of a book, or `None`.
pub fn cut_place(
    epub: &[u8],
    path: &str,
    text: &str,
    nth: usize,
) -> Result<Option<CutPlace>, Error> {
    let book = Epub::open(epub)?;
    let Some(source) = chapter_text(&book, path, &mut Vec::new()) else {
        return Ok(None);
    };
    let blocks = block_vis(&source);
    let marks = marks(&blocks);
    let all: Vec<char> = marks.iter().map(|m| m.0).collect();
    Ok(starts_of(&all, &marks_of(text)).get(nth).map(|&s| {
        let (_, b0, v0) = marks[s];
        let (_, b1, v1) = marks[s + marks_of(text).len() - 1];
        CutPlace {
            start: blocks[b0].vis[v0].start,
            end: blocks[b1].vis[v1].end,
            source,
        }
    }))
}

/// Takes the text of a deletion out of the book. Returns how many places changed: one or none.
pub(crate) fn apply_cut(
    cur: &mut [Option<String>],
    edit: &Edit,
    problems: &mut Vec<String>,
) -> usize {
    let text = marks_of(&edit.old);
    if text.is_empty() {
        return 0;
    }
    let look = |src: &str, nth: usize| {
        let blocks = block_vis(src);
        let marks = marks(&blocks);
        let all: Vec<char> = marks.iter().map(|m| m.0).collect();
        find(&all, &text, nth).map(|(s, e)| {
            let (_, b0, v0) = marks[s];
            let (_, b1, v1) = marks[e - 1];
            (blocks, (b0, v0), (b1, v1))
        })
    };
    let mut place = cur
        .get(edit.chapter)
        .and_then(Option::as_ref)
        .and_then(|src| look(src, edit.nth))
        .map(|p| (edit.chapter, p));
    if place.is_none() {
        // The chapters may have moved. Only the one place in the book will do.
        let mut all = cur
            .iter()
            .enumerate()
            .filter_map(|(ci, src)| Some((ci, look(src.as_ref()?, 0)?)));
        place = all.next();
        if all.next().is_some() {
            place = None;
        }
    }
    let Some((ci, (blocks, from, to))) = place else {
        return 0;
    };
    let Some(src) = cur[ci].clone() else {
        return 0;
    };
    // A paragraph with nothing left goes as a whole. If that would break the markup, only its
    // text goes.
    for whole in [true, false] {
        let out = without(&src, &blocks, from, to, whole);
        if still_valid(&src, &out) {
            cur[ci] = Some(out);
            return 1;
        }
    }
    problems.push(format!(
        "chapter {} kept a deleted part: taking it out would break the markup",
        ci + 1
    ));
    0
}

/// The source without the characters from one place to another, both included.
fn without(
    src: &str,
    blocks: &[BlockVis],
    from: (usize, usize),
    to: (usize, usize),
    whole: bool,
) -> String {
    let mut gone: Vec<(usize, usize)> = Vec::new();
    #[allow(clippy::needless_range_loop)]
    for bi in from.0..=to.0 {
        let b = &blocks[bi];
        if b.vis.is_empty() {
            // A line drawn between two deleted paragraphs.
            if whole && b.divider && bi != from.0 && bi != to.0 {
                gone.push(b.span);
            }
            continue;
        }
        let mut s = if bi == from.0 { from.1 } else { 0 };
        let mut e = if bi == to.0 { to.1 + 1 } else { b.vis.len() };
        let space = |i: usize| b.vis.get(i).is_none_or(|v| v.ch.is_whitespace());
        let left = b.vis[..s].iter().any(|v| !v.ch.is_whitespace());
        let right = b.vis[e..].iter().any(|v| !v.ch.is_whitespace());
        if whole && !left && !right && !b.run && !src[b.span.0..b.span.1].contains("<img") {
            gone.push(b.span);
            continue;
        }
        // One space is left where there were two, and none at the edge of a paragraph.
        while e < b.vis.len() && b.vis[e].ch == ' ' && (s == 0 || space(s - 1)) {
            e += 1;
        }
        while !right && s > 0 && b.vis[s - 1].ch == ' ' {
            s -= 1;
        }
        gone.extend(
            b.vis[s..e]
                .iter()
                .filter(|v| v.end > v.start)
                .map(|v| (v.start, v.end)),
        );
        // The line breaks in between show as empty lines without their text.
        let (a, z) = (b.vis[s].start, b.vis[e - 1].end);
        gone.extend(markup::tokenize(src).into_iter().filter_map(|t| match t {
            Token::Start {
                name, start, end, ..
            } if name == "br" && start >= a && end <= z => Some((start, end)),
            _ => None,
        }));
    }
    gone.sort_unstable();
    let mut out = String::with_capacity(src.len());
    let mut at = 0;
    for (s, e) in gone {
        if s > at {
            out.push_str(&src[at..s]);
        }
        at = at.max(e);
    }
    out.push_str(&src[at..]);
    out
}
