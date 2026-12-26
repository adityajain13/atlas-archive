//! Author habits. A note that sits in the same slot of most chapters (before the
//! first divider, or after the last one) is a habit of the author. Once it is
//! shown, every slim slot on that side of the fic is cut.

use crate::blocks::{Block, Doc};
use crate::report::{Item, Outcome};
use crate::rules::{self, Signal, STRONG};
use std::collections::HashSet;

/// Chapters that must show the habit before it applies.
pub const MIN_CHAPTERS: usize = 3;

/// Block indexes `from..to` of a slot.
pub type Slot = (usize, usize);

/// Which sides of the fic have the habit, and whether the author's notes are italic.
#[derive(Debug, Clone, Copy, Default)]
pub struct Habit {
    pub head: bool,
    pub tail: bool,
    pub italic_notes: bool,
}

fn content(b: &Block) -> bool {
    !b.is_heading && !b.is_divider && !b.text.is_empty()
}

/// The head slot: from the first block after leading headings to the first divider.
pub fn head_slot(doc: &Doc) -> Option<Slot> {
    let first = doc
        .blocks
        .iter()
        .position(|b| !b.is_heading)
        .unwrap_or(doc.blocks.len());
    let d = (first..doc.blocks.len()).find(|&i| doc.blocks[i].is_divider)?;
    (d > first).then_some((first, d))
}

/// The tail slot: from the last divider to the last block that is not a trailing heading.
pub fn tail_slot(doc: &Doc) -> Option<Slot> {
    let mut end = doc.blocks.len();
    while end > 0 && doc.blocks[end - 1].is_heading {
        end -= 1;
    }
    let d = (0..end).rev().find(|&i| doc.blocks[i].is_divider)?;
    (d + 1 < end).then_some((d + 1, end))
}

/// True when the slot is small enough to be a note: a head slot has at most 3
/// blocks and 90 words, a tail slot at most 2 blocks and 40 words.
pub fn fits(blocks: usize, words: usize, head: bool) -> bool {
    let (max_blocks, max_words) = if head { (3, 90) } else { (2, 40) };
    blocks >= 1 && blocks <= max_blocks && words <= max_words
}

/// Content blocks of a slot and their word count.
pub fn measure(doc: &Doc, slot: Slot) -> (Vec<usize>, usize) {
    let idx: Vec<usize> = (slot.0..slot.1)
        .filter(|&i| content(&doc.blocks[i]))
        .collect();
    let words = idx.iter().map(|&i| doc.blocks[i].words).sum();
    (idx, words)
}

/// Evidence for the habit: the slot is slim, and the first pass cut it, or left it
/// for Review with a guess of Cut on a medium or strong signal.
pub fn judged_cut(items: &[Item], doc: &Doc, slot: Slot, head: bool) -> bool {
    let (idx, words) = measure(doc, slot);
    if !fits(idx.len(), words, head) {
        return false;
    }
    let start = doc.blocks[slot.0].start;
    let end = doc.blocks[slot.1 - 1].end;
    let mut any = false;
    for it in items.iter().filter(|it| it.start < end && it.end > start) {
        any = true;
        let ok = it.outcome == Outcome::Cut
            || (it.outcome == Outcome::Review && it.guess == Some(Outcome::Cut) && it.score >= 2);
        if !ok {
            return false;
        }
    }
    any
}

/// One chapter from the first pass: its document, its repeated blocks and its items.
pub struct Evidence<'a> {
    pub doc: &'a Doc,
    pub repeated: &'a HashSet<usize>,
    pub items: Vec<Item>,
}

/// Finds the habits: at least `MIN_CHAPTERS` chapters with a slim slot that the first
/// pass judged a note, on the head or the tail side.
pub fn learn(chapters: &[Evidence]) -> Habit {
    let mut head = 0usize;
    let mut tail = 0usize;
    let mut italic = 0usize;
    let mut plain = 0usize;
    for ev in chapters {
        let doc = ev.doc;
        let sigs = rules::block_signals(doc, ev.repeated);
        let counts = |slot: Slot, head: bool| {
            judged_cut(&ev.items, doc, slot, head)
                && (ev.items.iter().all(|it| it.outcome == Outcome::Cut)
                    || clue_families(doc, &sigs, slot) >= 2)
        };
        if let Some(slot) = head_slot(doc) {
            if counts(slot, true) {
                head += 1;
                if all_italic(doc, slot) {
                    italic += 1;
                } else {
                    plain += 1;
                }
            }
        }
        if let Some(slot) = tail_slot(doc) {
            if counts(slot, false) {
                tail += 1;
                if all_italic(doc, slot) {
                    italic += 1;
                } else {
                    plain += 1;
                }
            }
        }
    }
    Habit {
        head: head >= MIN_CHAPTERS,
        tail: tail >= MIN_CHAPTERS,
        italic_notes: italic > 0 && italic > plain,
    }
}

/// Distinct positive note clues in a slot. A single clue is not enough for the habit.
pub fn clue_families(doc: &Doc, sigs: &[Vec<Signal>], slot: Slot) -> usize {
    let (idx, _) = measure(doc, slot);
    let fams: HashSet<&str> = idx
        .iter()
        .flat_map(|&i| sigs[i].iter())
        .filter(|s| s.weight > 0 && s.family != "repeat")
        .map(|s| s.family)
        .collect();
    fams.len()
}

/// Whether the slot's blocks are all italic.
pub fn all_italic(doc: &Doc, slot: Slot) -> bool {
    let (idx, _) = measure(doc, slot);
    !idx.is_empty() && idx.iter().all(|&i| doc.blocks[i].italic_only)
}

/// The guards that keep a slim slot out of the habit: story, dialogue, a letter, a
/// diary or date line, a repeated story line, italic text the author does not use
/// for notes, or a character name that recurs through the chapter.
pub fn eligible(
    doc: &Doc,
    sigs: &[Vec<Signal>],
    slot: Slot,
    head: bool,
    repeated: &HashSet<usize>,
    italic_notes: bool,
) -> bool {
    let (idx, words) = measure(doc, slot);
    if !fits(idx.len(), words, head) {
        return false;
    }
    if idx
        .iter()
        .any(|&i| !rules::quoted_spans(&doc.blocks[i].text).is_empty())
    {
        return false;
    }
    if idx.iter().any(|&i| {
        repeated.contains(&i)
            || sigs[i].iter().any(|s| {
                matches!(
                    s.family,
                    "dialogue"
                        | "narration"
                        | "narration-1p"
                        | "letter"
                        | "dated"
                        | "quoted-phrase"
                )
            })
    }) {
        return false;
    }
    if all_italic(doc, slot) && !italic_notes {
        return false;
    }
    let own = idx.iter().any(|&i| {
        sigs[i]
            .iter()
            .any(|s| s.weight >= STRONG && s.family != "repeat")
    });
    own || !has_common_name(doc, &idx)
}

/// A capitalised word inside a sentence that appears in 5 or more blocks of the chapter.
fn has_common_name(doc: &Doc, idx: &[usize]) -> bool {
    for &i in idx {
        let words: Vec<&str> = doc.blocks[i].text.split_whitespace().collect();
        for k in 1..words.len() {
            if words[k - 1].ends_with(['.', '!', '?', '"', '\u{201d}']) {
                continue;
            }
            let w = words[k].trim_matches(|c: char| !c.is_alphanumeric());
            let capital = w.chars().next().is_some_and(|c| c.is_uppercase());
            if w.chars().count() > 1 && capital && w != "I" && blocks_with(doc, w) >= 5 {
                return true;
            }
        }
    }
    false
}

fn blocks_with(doc: &Doc, word: &str) -> usize {
    doc.blocks
        .iter()
        .filter(|b| content(b))
        .filter(|b| {
            b.text
                .split_whitespace()
                .any(|t| t.trim_matches(|c: char| !c.is_alphanumeric()) == word)
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_limits_differ_by_side() {
        assert!(fits(3, 90, true));
        assert!(!fits(4, 10, true));
        assert!(!fits(3, 91, true));
        assert!(fits(2, 40, false));
        assert!(!fits(3, 10, false));
        assert!(!fits(0, 0, true));
    }
}
