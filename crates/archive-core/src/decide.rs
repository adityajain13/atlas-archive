//! Turns signals into decisions for each edge segment of a chapter, applies
//! saved answers, and produces the report items.
//!
//! * A run bounded by a divider at the outer edge is one segment, judged as a whole.
//! * Otherwise a segment extends inward from the edge over note-bearing blocks.
//!   A plain block absorbed between note blocks makes the segment Review, unless a
//!   divider or an explicit label bounds it.
//! * A strong counter-signal (dialogue, narration, letter, dated entry) blocks an auto-cut.
//! * An explicit label or structural mark cuts on its own; otherwise two distinct
//!   strong families cut; a single strong signal goes to Review leaning Cut.

use crate::blocks::{Block, Doc};
use crate::habits::{self, Habit};
use crate::report::{Category, Item, Layout, Outcome};
use crate::rules::{self, Signal, Tally, STRONG, STRONG_COUNTER};
use crate::site::{self, MarkKind};
use crate::translations::{self, TransKind};
use crate::{Answers, Decision, Options};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::OnceLock;

mod edges;
mod items;
mod labels;
mod names;
mod omake;
mod runs;

pub use edges::edge_notes;
use items::*;
use labels::*;
pub use names::shared_signoffs;
use names::*;
use omake::*;
use runs::*;

/// How many blocks from each end of a chapter count as the edge zone.
/// Never more than `zone_fraction` of the chapter's blocks.
pub fn zone_len(n: usize, options: &Options) -> usize {
    let by_fraction = (n as f64 * options.zone_fraction).floor() as usize;
    options.zone_blocks.min(by_fraction)
}

/// Everything the decision needs for one chapter.
pub struct ChapterCtx<'a> {
    pub index: usize,
    /// The chapter's number in the book, counted from 1 over chapters that are not details pages.
    pub number: usize,
    pub title: &'a str,
    pub src: &'a str,
    pub layout: Layout,
    pub repeated: &'a HashSet<usize>,
    pub answers: &'a Answers,
    pub options: &'a Options,
    /// Author names from the book's metadata.
    pub authors: &'a [String],
    /// Short lines that close many chapters alike, from `shared_signoffs`.
    pub signoffs: &'a HashSet<String>,
    /// Author habits found across the fic, applied to slim slots.
    pub habit: Habit,
}

/// Items for one chapter. `drop` means the whole chapter leaves the book.
pub struct ChapterPlan {
    pub drop: bool,
    pub items: Vec<Item>,
}

/// How a segment is judged.
#[derive(Clone, Copy)]
struct Mode {
    /// The segment is one run bounded by a divider at the chapter edge.
    bounded: bool,
    /// A plain block was absorbed into the segment, and nothing bounds it.
    absorbed_blocked: bool,
    /// The run has no note signal, but reads as direct address (for a Review guess).
    addressy: bool,
    /// An explicit note label: cut to the end of its span, whatever the counters say.
    forced: bool,
    /// A contiguous run of blocks that repeat across chapters, judged by `repeat_verdict`.
    repeat_run: bool,
    /// A run that cannot be cut on its evidence alone (a sign-off with a counter).
    review_only: bool,
    /// A bounded run that sits after the last divider.
    tail_slot: bool,
    /// A bounded run that is small, with no quotes, dialogue or third-person narration.
    slim: bool,
    /// A bounded run with no note signal above weak, and plain narration of 3 blocks or 60 words.
    plain_slot: bool,
    /// Distinct medium-weight note families in a bounded run.
    medium_families: usize,
}

const PLAIN: Mode = Mode {
    bounded: false,
    absorbed_blocked: false,
    addressy: false,
    forced: false,
    repeat_run: false,
    review_only: false,
    tail_slot: false,
    slim: false,
    plain_slot: false,
    medium_families: 0,
};

/// The decision for a set of signals.
fn verdict(t: &Tally, mode: Mode) -> Outcome {
    if mode.review_only {
        return Outcome::Review;
    }
    if mode.bounded {
        if t.note == 0 || mode.plain_slot {
            return Outcome::Keep;
        }
        // Two different medium clues in a slim run are a note.
        if mode.slim && mode.medium_families >= 2 {
            return Outcome::Cut;
        }
        if t.strong_counter {
            return Outcome::Review;
        }
        // A divider is weak evidence: scene breaks look the same. So one clue is
        // never enough, however strong. It needs a label, two strong clues, or a
        // strong clue backed by a lesser one with nothing pointing to story text.
        let clues = t.strong_families.iter().filter(|f| **f != "repeat").count();
        let strong =
            t.explicit || clues >= 2 || (clues == 1 && t.note >= STRONG + 2 && t.counter == 0);
        return if strong {
            Outcome::Cut
        } else {
            Outcome::Review
        };
    }
    if t.strong_counter {
        return if t.note >= 2 {
            Outcome::Review
        } else {
            Outcome::Keep
        };
    }
    if t.explicit || t.strong_families.len() >= 2 {
        return if mode.absorbed_blocked {
            Outcome::Review
        } else {
            Outcome::Cut
        };
    }
    if t.note >= 2 {
        Outcome::Review
    } else {
        Outcome::Keep
    }
}

fn guess_for(t: &Tally, mode: Mode) -> Outcome {
    if mode.bounded {
        // A bounded run guesses Cut only with note evidence and no counter.
        return if t.note > 0 && !t.strong_counter {
            Outcome::Cut
        } else {
            Outcome::Keep
        };
    }
    if !t.strong_counter && t.note - t.counter >= STRONG {
        Outcome::Cut
    } else {
        Outcome::Keep
    }
}

pub fn sha256_hex(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Clone)]
struct Segment {
    /// Contiguous block indexes.
    blocks: Vec<usize>,
    /// For a structural note: the whole element, cut as one piece.
    span: Option<(usize, usize)>,
    /// A divider directly outside the segment, which goes with a cut.
    orphan: Option<usize>,
    /// Extra signals, such as the structural mark of AO3 or FanFicFare notes.
    extra: Vec<Signal>,
    mode: Mode,
}

#[cfg(test)]
fn plain_mode() -> Mode {
    PLAIN
}

/// A segment that is cut whole, judged by its label alone.
fn forced_segment(blocks: Vec<usize>, orphan: Option<usize>) -> Segment {
    Segment {
        blocks,
        span: None,
        orphan,
        extra: Vec::new(),
        mode: Mode {
            forced: true,
            ..PLAIN
        },
    }
}

pub fn classify(doc: &Doc, ctx: &ChapterCtx) -> ChapterPlan {
    let n = doc.blocks.len();
    if n == 0 {
        return ChapterPlan {
            drop: false,
            items: Vec::new(),
        };
    }
    let Some(marks) = site::marks(doc, ctx.layout) else {
        // The work's preface page: left alone.
        return ChapterPlan {
            drop: false,
            items: Vec::new(),
        };
    };
    let sigs = rules::block_signals(doc, ctx.repeated);
    let trans = translations::classify(doc);

    if let Some(plan) = note_only(doc, ctx, &sigs) {
        return plan;
    }

    let z = zone_len(n, ctx.options);
    let mut claimed = vec![false; n];
    let mut segments: Vec<Segment> = Vec::new();

    // Structural marks (AO3 and FanFicFare). They are cut whole, but only when
    // they reach into an edge zone.
    let edge = z.max(1);
    // Notes stack up: a long summary can push the chapter's own note past the edge
    // zone. The zone starts again after each marked note that reaches it.
    let mut head_edge = edge;
    for m in &marks {
        if m.first < head_edge {
            head_edge = head_edge.max(m.last + 1 + edge);
        }
    }
    let mut tail_edge = n.saturating_sub(edge);
    for m in marks.iter().rev() {
        if m.last >= tail_edge {
            tail_edge = tail_edge.min(m.first.saturating_sub(edge));
        }
    }
    for m in &marks {
        if m.first >= n || m.last >= n {
            continue;
        }
        let touches = m.first < head_edge || m.last >= tail_edge;
        if !touches || (m.first..=m.last).any(|i| claimed[i]) {
            continue;
        }
        let (cat, reason) = match m.kind {
            MarkKind::Notes => (Category::AuthorNote, m.reason.as_str()),
            MarkKind::Summary => (Category::Recap, m.reason.as_str()),
        };
        let extra = vec![Signal {
            family: "structure",
            weight: 5,
            reason: reason.to_string(),
            category: cat,
            explicit: true,
        }];
        let blocks: Vec<usize> = (m.first..=m.last).collect();
        for &i in &blocks {
            claimed[i] = true;
        }
        segments.push(Segment {
            blocks,
            span: Some((m.start, m.end)),
            orphan: None,
            extra,
            mode: Mode {
                forced: true,
                ..PLAIN
            },
        });
    }

    segments.extend(omake_segment(doc, &mut claimed));
    segments.extend(chapter_label_segments(doc, ctx, &sigs, &mut claimed));

    // Order: explicit labels and repeated runs claim their blocks first, then the
    // free gaps between them are judged by the edge scans. Each claimed piece is
    // judged on its own, so a neighbour never drags it into Review.
    let first = leading_heading_end(doc, z);
    let last = trailing_content_end(doc);
    let window = 25usize.min((n as f64 * ctx.options.zone_fraction).floor() as usize);

    let mut head_segs = head_label_segments(doc, ctx, &sigs, &trans, &mut claimed, first, z);
    let tail_labels = tail_label_segments(doc, &sigs, &mut claimed, n.saturating_sub(window), last);
    head_segs.extend(repeat_runs(doc, &sigs, &mut claimed, first, z, 5, 0));
    for (gs, ge) in free_runs(&claimed, first, z) {
        let mut from = gs;
        if let Some(seg) = signoff_run(doc, ctx, &sigs, gs, ge) {
            from = seg.blocks.last().map_or(gs, |&l| l + 1);
            mark(&mut claimed, std::slice::from_ref(&seg));
            head_segs.push(seg);
        }
        let gap = head_in(doc, &sigs, &trans, &claimed, from, ge);
        mark(&mut claimed, &gap);
        head_segs.extend(gap);
    }
    let head_end = head_segs
        .iter()
        .map(|s| s.blocks.last().map_or(0, |&l| l + 1))
        .max()
        .unwrap_or(0);
    let zone_start = n.saturating_sub(z).max(head_end);
    let mut tail_segs = tail_labels;
    tail_segs.extend(repeat_runs(
        doc,
        &sigs,
        &mut claimed,
        zone_start,
        last,
        usize::MAX,
        last.saturating_sub(5),
    ));
    for (gs, ge) in free_runs(&claimed, zone_start, last) {
        if let Some(seg) = signoff_run(doc, ctx, &sigs, gs, ge) {
            if seg.blocks.last().is_some_and(|&l| l + 1 == ge) {
                mark(&mut claimed, std::slice::from_ref(&seg));
                tail_segs.push(seg);
                continue;
            }
        }
        let gap = tail_in(doc, &sigs, &trans, &claimed, gs, ge);
        mark(&mut claimed, &gap);
        tail_segs.extend(gap);
    }
    segments.extend(head_segs);
    segments.extend(tail_segs);

    // An author habit cuts every slim slot on its side, unless a guard applies.
    if ctx.habit.head {
        if let Some(slot) = habits::head_slot(doc) {
            force_slot(doc, ctx, &sigs, &mut segments, slot, true);
        }
    }
    if ctx.habit.tail {
        if let Some(slot) = habits::tail_slot(doc) {
            force_slot(doc, ctx, &sigs, &mut segments, slot, false);
        }
    }

    let mut items = Vec::new();
    for seg in &segments {
        let mut built = build_items(doc, ctx, seg, &sigs, &trans);
        if habit_alone(seg, &sigs) {
            for item in &mut built {
                hold_for_review(item, ctx);
            }
        }
        items.extend(built);
    }
    let orphans = orphan_items(doc, ctx, &segments, &items);
    items.extend(orphans);
    items.sort_by_key(|i| i.start);
    ChapterPlan { drop: false, items }
}

/// True when a slot was picked by habit but nothing in its own words sounds like
/// the author. A chapter can also end on a short story line, so this never cuts.
fn habit_alone(seg: &Segment, sigs: &[Vec<Signal>]) -> bool {
    seg.extra.iter().any(|s| s.family == "habit")
        && !seg
            .blocks
            .iter()
            .any(|&i| sigs[i].iter().any(|s| s.weight > 0 && s.family != "repeat"))
}

/// Turns a cut into a Review item that guesses Keep, unless a person answered it.
fn hold_for_review(item: &mut Item, ctx: &ChapterCtx) {
    if item.outcome == Outcome::Cut && !ctx.answers.0.contains_key(&item.key) {
        item.outcome = Outcome::Review;
        item.guess = Some(Outcome::Keep);
    }
}

/// Cuts a slim slot as one forced segment with the habit as its reason. Segments that
/// reach outside the slot are left as they are, so no note is cut past its slot.
fn force_slot(
    doc: &Doc,
    ctx: &ChapterCtx,
    sigs: &[Vec<Signal>],
    segments: &mut Vec<Segment>,
    slot: (usize, usize),
    head: bool,
) {
    let (from, to) = slot;
    if !habits::eligible(doc, sigs, slot, head, ctx.repeated, ctx.habit.italic_notes) {
        return;
    }
    let overlaps = |s: &Segment| s.blocks.iter().any(|&b| b >= from && b < to);
    let reaches_out = segments
        .iter()
        .any(|s| overlaps(s) && !s.blocks.iter().all(|&b| b >= from && b < to));
    if reaches_out {
        return;
    }
    segments.retain(|s| !overlaps(s));
    let blocks: Vec<usize> = (from..to).filter(|&i| content(doc, i)).collect();
    let orphan = if head { Some(to) } else { from.checked_sub(1) };
    let habit = Signal {
        family: "habit",
        weight: STRONG,
        reason: "this author always leaves a note here".to_string(),
        category: Category::AuthorNote,
        explicit: true,
    };
    segments.push(Segment {
        blocks,
        span: None,
        orphan,
        extra: vec![habit],
        mode: Mode {
            forced: true,
            ..PLAIN
        },
    });
}

#[cfg(test)]
mod tests;
