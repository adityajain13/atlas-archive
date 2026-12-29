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

/// Builds the items for one segment, after translation handling and answers.
fn build_items(
    doc: &Doc,
    ctx: &ChapterCtx,
    seg: &Segment,
    sigs: &[Vec<Signal>],
    trans: &[Option<TransKind>],
) -> Vec<Item> {
    // An omake goes whole, with any word list in it.
    let none = vec![None; trans.len()];
    let whole = seg.extra.iter().any(|s| s.family == "omake");
    let trans = if whole { &none[..] } else { trans };
    let all: Vec<&Signal> = seg
        .extra
        .iter()
        .chain(seg.blocks.iter().flat_map(|&i| sigs[i].iter()))
        .collect();
    let t = rules::tally(all.iter().copied());
    let mut mode = seg.mode;
    if mode.bounded {
        let idx: Vec<usize> = seg.blocks.clone();
        let words: usize = idx.iter().map(|&i| doc.blocks[i].words).sum();
        let quoted = idx
            .iter()
            .any(|&i| !rules::quoted_spans(&doc.blocks[i].text).is_empty());
        let dialogue = all.iter().any(|s| s.weight < 0 && s.family == "dialogue");
        let third = all.iter().any(|s| s.weight < 0 && s.family == "narration");
        let medium: HashSet<&str> = all
            .iter()
            .filter(|s| s.weight == 2 && s.family != "repeat")
            .map(|s| s.family)
            .collect();
        mode.medium_families = medium.len();
        mode.slim =
            habits::fits(idx.len(), words, !mode.tail_slot) && !quoted && !dialogue && !third;
        let has_medium = all.iter().any(|s| s.weight >= 2 && s.family != "repeat");
        mode.plain_slot = !dialogue && !has_medium && (idx.len() >= 3 || words > 60);
        let texts: Vec<&str> = seg
            .blocks
            .iter()
            .map(|&i| doc.blocks[i].text.as_str())
            .collect();
        mode.addressy = t.counter == 0 && texts.iter().any(|x| rules::reads_as_address(x));
    }
    let mut guess = None;
    let mut seg_outcome = if mode.forced {
        Outcome::Cut
    } else if mode.repeat_run {
        repeat_verdict(seg, sigs)
    } else {
        verdict(&t, mode)
    };
    if seg_outcome == Outcome::Review {
        guess = Some(if mode.repeat_run {
            Outcome::Keep
        } else {
            guess_for(&t, mode)
        });
    }
    let weak = seg
        .blocks
        .iter()
        .any(|&i| trans[i] == Some(TransKind::Weak));
    let strong = seg
        .blocks
        .iter()
        .any(|&i| trans[i] == Some(TransKind::Strong));
    if weak && seg_outcome != Outcome::Keep {
        guess = Some(seg_outcome);
        seg_outcome = Outcome::Review;
    }
    let category = best_category(&all);
    let reasons = reasons_of(&all);
    let score = t.note - t.counter;

    // Per block: is it a translation line that survives the cut?
    let kept: Vec<bool> = seg
        .blocks
        .iter()
        .map(|&i| {
            seg_outcome == Outcome::Cut
                && strong
                && matches!(trans[i], Some(TransKind::Strong) | Some(TransKind::Heading))
        })
        .collect();

    let mut items = Vec::new();
    if let Some(span) = seg.span {
        if !kept.iter().any(|&k| k) {
            items.push(make_item(
                doc,
                ctx,
                &seg.blocks,
                Some(span),
                seg_outcome,
                guess,
                category,
                score,
                reasons,
            ));
            return items;
        }
    }
    let mut start_at = 0usize;
    while start_at < seg.blocks.len() {
        let flag = kept[start_at];
        let mut end_at = start_at;
        while end_at + 1 < seg.blocks.len() && kept[end_at + 1] == flag {
            end_at += 1;
        }
        let blocks = &seg.blocks[start_at..=end_at];
        let (outcome, cat, g) = if flag {
            (Outcome::Keep, Category::Translation, None)
        } else {
            (seg_outcome, category, guess)
        };
        let group_reasons = if flag {
            vec!["translation line kept when the note around it is cut".into()]
        } else {
            reasons.clone()
        };
        items.push(make_item(
            doc,
            ctx,
            blocks,
            None,
            outcome,
            g,
            cat,
            score,
            group_reasons,
        ));
        start_at = end_at + 1;
    }
    items
}

#[allow(clippy::too_many_arguments)]
fn make_item(
    doc: &Doc,
    ctx: &ChapterCtx,
    blocks: &[usize],
    span: Option<(usize, usize)>,
    outcome: Outcome,
    guess: Option<Outcome>,
    category: Category,
    score: i32,
    reasons: Vec<String>,
) -> Item {
    let first: &Block = &doc.blocks[blocks[0]];
    let last: &Block = &doc.blocks[*blocks.last().expect("non-empty group")];
    let (start, end) = span.unwrap_or((first.start, last.end));
    let parts = match span {
        Some(s) => vec![s],
        None => blocks
            .iter()
            .map(|&i| (doc.blocks[i].start, doc.blocks[i].end))
            .collect(),
    };
    let text = blocks
        .iter()
        .map(|&i| doc.blocks[i].text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let key = sha256_hex(&text);
    let mut item = Item {
        id: format!("{}:{}", ctx.index, start),
        chapter_index: ctx.index,
        chapter_title: ctx.title.to_string(),
        start,
        end,
        outcome,
        guess,
        category,
        score,
        reasons,
        html: ctx.src[start..end].to_string(),
        text,
        key,
        parts,
    };
    apply_answer(&mut item, ctx.answers);
    item
}

/// Saved human answers override everything the rules say.
fn apply_answer(item: &mut Item, answers: &Answers) {
    match answers.0.get(&item.key) {
        Some(Decision::Cut) => {
            item.outcome = Outcome::Cut;
            item.reasons.push("answered by you: cut".into());
        }
        Some(Decision::Keep) => {
            item.outcome = Outcome::Keep;
            item.reasons.push("answered by you: keep".into());
        }
        None => {}
    }
}

/// One Cut item for a divider that sits next to a cut segment.
fn orphan_items(doc: &Doc, ctx: &ChapterCtx, segments: &[Segment], items: &[Item]) -> Vec<Item> {
    let mut out = Vec::new();
    for seg in segments {
        let Some(d) = seg.orphan else { continue };
        let cut_here = items.iter().any(|i| {
            i.outcome == Outcome::Cut
                && i.start >= doc.blocks[seg.blocks[0]].start
                && i.end <= doc.blocks[*seg.blocks.last().expect("non-empty")].end
        });
        if !cut_here {
            continue;
        }
        let mut item = make_item(
            doc,
            ctx,
            &[d],
            None,
            Outcome::Cut,
            None,
            Category::AuthorNote,
            0,
            vec!["divider left behind by the cut".into()],
        );
        item.category = items
            .iter()
            .find(|i| i.outcome == Outcome::Cut)
            .map(|i| i.category)
            .unwrap_or(Category::AuthorNote);
        out.push(item);
    }
    out
}

/// Signals that make a short chapter unsafe to drop as a whole: dialogue, narration,
/// letters, dated or diary text, and italic text. Any counter-signal blocks the drop.
/// The check is on the whole chapter, not per block.
fn note_only(doc: &Doc, ctx: &ChapterCtx, sigs: &[Vec<Signal>]) -> Option<ChapterPlan> {
    if doc.words >= ctx.options.note_only_words {
        return None;
    }
    let content: Vec<usize> = doc
        .blocks
        .iter()
        .filter(|b| !b.is_heading && !b.is_divider && !b.text.is_empty())
        .map(|b| b.index)
        .collect();
    if content.is_empty() {
        return None;
    }
    // A chapter is dropped only when no block is story: every block must carry
    // author-voice evidence, and no counter-signal may appear anywhere.
    if content.iter().any(|&i| !has_note(i, sigs)) {
        return None;
    }
    let every: Vec<&Signal> = content.iter().flat_map(|&i| sigs[i].iter()).collect();
    if every.iter().any(|s| s.weight < 0) {
        return None;
    }
    let author_voice = every.iter().filter(|s| s.weight >= 2).count();
    let title_says_note = {
        let t = ctx.title.to_ascii_lowercase();
        [
            "not a chapter",
            "author's note",
            "authors note",
            "a/n",
            "hiatus",
            "update",
        ]
        .iter()
        .any(|k| t.contains(k))
    };
    if !(author_voice >= 2 || (title_says_note && author_voice >= 1)) {
        return None;
    }
    let t = rules::tally(every.iter().copied());
    let text = content
        .iter()
        .map(|&i| doc.blocks[i].text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let key = sha256_hex(&text);
    let mut outcome = Outcome::Cut;
    let mut reasons = reasons_of(&every);
    match ctx.answers.0.get(&key).copied() {
        Some(Decision::Cut) => reasons.push("answered by you: cut".into()),
        Some(Decision::Keep) => {
            outcome = Outcome::Keep;
            reasons.push("answered by you: keep".into());
        }
        None => reasons.push("short chapter of author voice with no story".into()),
    }
    let item = Item {
        id: format!("{}:0", ctx.index),
        chapter_index: ctx.index,
        chapter_title: ctx.title.to_string(),
        start: 0,
        end: ctx.src.len(),
        outcome,
        guess: None,
        category: Category::NoteOnlyChapter,
        score: t.note - t.counter,
        reasons,
        text,
        html: ctx.src.to_string(),
        key,
        parts: vec![(0, ctx.src.len())],
    };
    Some(ChapterPlan {
        drop: outcome == Outcome::Cut,
        items: vec![item],
    })
}

/// A block can join an edge run when it is not claimed, not a divider or heading,
/// and does not carry a counter-signal unless it also carries note evidence.
fn passable(
    i: usize,
    doc: &Doc,
    sigs: &[Vec<Signal>],
    trans: &[Option<TransKind>],
    claimed: &[bool],
) -> bool {
    let b = &doc.blocks[i];
    if claimed[i] || b.is_divider || b.is_heading {
        return false;
    }
    let bearing = has_note(i, sigs) || trans[i].is_some();
    let counter = sigs[i].iter().any(|s| s.weight <= STRONG_COUNTER);
    // A block with a strong counter joins a run only on a strong positive signal of
    // its own. A weak clue such as "next week" next to narration does not.
    let strong_note = sigs[i].iter().any(|s| s.weight >= STRONG) || trans[i].is_some();
    if counter {
        return strong_note;
    }
    bearing || !sigs[i].iter().any(|s| s.weight < 0)
}

/// True when the block carries note evidence (a positive signal or a translation line).
fn bearing(i: usize, sigs: &[Vec<Signal>], trans: &[Option<TransKind>]) -> bool {
    has_note(i, sigs) || trans[i].is_some()
}

fn has_note(i: usize, sigs: &[Vec<Signal>]) -> bool {
    sigs[i].iter().any(|s| s.weight > 0)
}

fn bounded_run(
    doc: &Doc,
    claimed: &[bool],
    from: usize,
    to: usize,
    orphan: Option<usize>,
) -> Option<Segment> {
    if from >= to || !(from..to).all(|i| !claimed[i] && !doc.blocks[i].is_heading) {
        return None;
    }
    Some(Segment {
        blocks: (from..to).collect(),
        span: None,
        orphan,
        extra: Vec::new(),
        mode: Mode {
            bounded: true,
            ..PLAIN
        },
    })
}

/// Scans inward from `from` over passable blocks, up to `to` (exclusive).
fn prefix_run(
    doc: &Doc,
    sigs: &[Vec<Signal>],
    trans: &[Option<TransKind>],
    claimed: &[bool],
    from: usize,
    to: usize,
) -> Option<Segment> {
    let n = doc.blocks.len();
    let mut end = from;
    for i in from..to {
        if !passable(i, doc, sigs, trans, claimed) {
            break;
        }
        if bearing(i, sigs, trans) {
            end = i + 1;
        }
    }
    if end == from || !(from..end).any(|i| has_note(i, sigs)) {
        return None;
    }
    let absorbed = (from..end).any(|i| !bearing(i, sigs, trans));
    let edge_explicit = sigs[from].iter().any(|s| s.explicit);
    let orphan = (end < n && doc.blocks[end].is_divider).then_some(end);
    Some(Segment {
        blocks: (from..end).collect(),
        span: None,
        orphan,
        extra: Vec::new(),
        mode: Mode {
            absorbed_blocked: absorbed && !edge_explicit,
            ..PLAIN
        },
    })
}

/// Scans outward from `to` (exclusive) down to `from`.
fn suffix_run(
    doc: &Doc,
    sigs: &[Vec<Signal>],
    trans: &[Option<TransKind>],
    claimed: &[bool],
    from: usize,
    to: usize,
) -> Option<Segment> {
    let mut start = to;
    let mut i = to;
    while i > from {
        i -= 1;
        if !passable(i, doc, sigs, trans, claimed) {
            break;
        }
        if bearing(i, sigs, trans) {
            start = i;
        }
    }
    if start >= to || !(start..to).any(|i| has_note(i, sigs)) {
        return None;
    }
    let absorbed = (start..to).any(|i| !bearing(i, sigs, trans));
    let edge_explicit = sigs[to - 1].iter().any(|s| s.explicit);
    let orphan =
        (start > 0 && doc.blocks[start - 1].is_divider && start > from).then_some(start - 1);
    Some(Segment {
        blocks: (start..to).collect(),
        span: None,
        orphan,
        extra: Vec::new(),
        mode: Mode {
            absorbed_blocked: absorbed && !edge_explicit,
            ..PLAIN
        },
    })
}

/// Short lines that close or open many chapters alike: one to three words, at most
/// 20 characters, all capitals or starting with a dash or tilde. A line counts when it
/// sits in the first or last 12 blocks of at least three chapters. Keyed by the
/// lowercase text.
pub fn shared_signoffs(docs: &[Doc]) -> HashSet<String> {
    let mut seen: std::collections::HashMap<String, HashSet<usize>> =
        std::collections::HashMap::new();
    for (ci, doc) in docs.iter().enumerate() {
        let n = doc.blocks.len();
        for (i, b) in doc.blocks.iter().enumerate() {
            let edge = i < 12 || i + 12 >= n;
            if edge && !b.is_heading && !b.is_divider && signoff_shape(&b.text) {
                seen.entry(b.text.to_lowercase()).or_default().insert(ci);
            }
        }
    }
    seen.into_iter()
        .filter(|(_, chapters)| chapters.len() >= 3)
        .map(|(text, _)| text)
        .collect()
}

/// The shape of a sign-off: one to three words, 20 characters or fewer, and either
/// all capitals or a leading dash or tilde.
fn signoff_shape(text: &str) -> bool {
    let words = text.split_whitespace().count();
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    let caps = !letters.is_empty() && letters.iter().all(|c| c.is_uppercase());
    (1..=3).contains(&words)
        && text.chars().count() <= 20
        && (caps || text.starts_with('-') || text.starts_with('~'))
}

/// Keys that name the author: the full name, and the initials of the name's words
/// with or without "of" and "the". Letters only, lowercased.
fn author_keys(authors: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for name in authors {
        let words: Vec<String> = name
            .split(|c: char| !c.is_alphanumeric())
            .flat_map(split_camel)
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() {
            continue;
        }
        let full: String = words.concat().to_lowercase();
        out.push(full);
        let initials: String = words
            .iter()
            .filter_map(|w| w.chars().next())
            .flat_map(|c| c.to_lowercase())
            .collect();
        out.push(initials);
        let skipped: String = words
            .iter()
            .filter(|w| !matches!(w.to_lowercase().as_str(), "of" | "the"))
            .filter_map(|w| w.chars().next())
            .flat_map(|c| c.to_lowercase())
            .collect();
        out.push(skipped);
    }
    out.retain(|k| !k.is_empty());
    out
}

/// Splits a word at lower-to-upper case changes, so "JaneDoe" gives two words.
fn split_camel(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for c in word.chars() {
        if c.is_uppercase() && prev_lower && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        prev_lower = c.is_lowercase();
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// True when a block is a sign-off: its letters are the author's name or initials,
/// or it is one of the lines shared across chapters.
fn is_signoff(doc: &Doc, ctx: &ChapterCtx, i: usize) -> bool {
    let b = &doc.blocks[i];
    if !content(doc, i) || !signoff_shape(&b.text) {
        return false;
    }
    if ctx.signoffs.contains(&b.text.to_lowercase()) {
        return true;
    }
    let key: String = b
        .text
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    author_keys(ctx.authors).contains(&key)
}

/// Letters and digits only, lowercased: quotes, punctuation, spacing and case drop out.
fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

const ONES: [&str; 10] = [
    "", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];
const TEENS: [&str; 10] = [
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// The forms a chapter number can take in a label: digits, and words up to ninety-nine.
fn number_forms(k: usize) -> Vec<String> {
    let mut out = vec![k.to_string()];
    if (1..=99).contains(&k) {
        let word = if k < 10 {
            ONES[k].to_string()
        } else if k < 20 {
            TEENS[k - 10].to_string()
        } else {
            format!("{}{}", TENS[k / 10], ONES[k % 10])
        };
        out.push(word);
    }
    out
}

/// Strips a leading "Chapter N", "Episode N" or "Part N" from compacted text, when a number follows.
fn strip_number_label(c: &str) -> &str {
    for label in ["chapter", "episode", "part"] {
        let Some(rest) = c.strip_prefix(label) else {
            continue;
        };
        let digits = rest.chars().take_while(|ch| ch.is_ascii_digit()).count();
        if digits > 0 {
            return &rest[digits..];
        }
        let best = (1..=99)
            .flat_map(number_forms)
            .filter(|w| !w.is_empty() && rest.starts_with(w.as_str()))
            .max_by_key(|w| w.len());
        if let Some(w) = best {
            return &rest[w.len()..];
        }
    }
    c
}

/// Removes a numbering prefix from a heading title: "N.", "N:", "N -" or
/// "Chapter N :". Only the title is stripped, never the block it is compared with.
fn strip_title_prefix(title: &str) -> &str {
    static PREFIX: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = PREFIX.get_or_init(|| {
        Regex::new(r"(?i)^\s*(?:chapter\s+\d+\s*[:.\-\x{2013}]|\d+\s*[.:\-\x{2013}])\s*").unwrap()
    });
    match re.find(title) {
        Some(m) => &title[m.end()..],
        None => title,
    }
}

/// A block that only repeats the chapter heading: the title, the title without its
/// leading "Chapter N", or just "Chapter N", "Episode N" or "Part N" with the
/// chapter's own number (counted from 1 over the book).
fn repeats_heading(text: &str, title: &str, chapter_number: usize) -> bool {
    let block = compact(text);
    if block.is_empty() {
        return false;
    }
    let full = compact(title);
    let bare = compact(strip_title_prefix(title));
    if block == full || block == strip_number_label(&full) || block == bare {
        return true;
    }
    ["chapter", "episode", "part"].iter().any(|label| {
        block
            .strip_prefix(*label)
            .is_some_and(|rest| number_forms(chapter_number).iter().any(|f| f == rest))
    })
}

/// How far into a chapter an omake must start, in tenths of its words. Before that the
/// chapter itself is one, and is what the person came to read.
const OMAKE_AFTER_TENTHS: usize = 3;
/// A heading of an omake is a short line.
const OMAKE_HEAD_WORDS: usize = 14;

/// Whether a block opens an omake: "Omake", "Omake 2: The Duck", "Bonus omake!". A line that
/// talks about omakes ("Omakes will be back next week") does not.
fn opens_omake(b: &Block) -> bool {
    static HEAD: OnceLock<Regex> = OnceLock::new();
    let re = HEAD.get_or_init(|| {
        Regex::new(
            r"(?i)^\W*((bonus|extra|special|mini|short|quick|funny|random|silly|small|little|chapter|non-?canon|not canon|first|second|\d+(st|nd|rd|th)?)\W+){0,3}omakes?\b\W*(?P<rest>.*)$",
        )
        .expect("valid pattern")
    });
    static TALK: OnceLock<Regex> = OnceLock::new();
    let talk = TALK.get_or_init(|| {
        Regex::new(r"(?i)^(will|are|is|was|were|have|has|had|thread|from|by|for|and|or|that|which|can|may|might|in the|on the|below|above)\b|\b(i|you|your|my|next chapter)\b")
            .expect("valid pattern")
    });
    if b.words > OMAKE_HEAD_WORDS {
        // "Omake: " with the story in the same paragraph.
        return b.text.to_lowercase().starts_with("omake:");
    }
    re.captures(&b.text).is_some_and(|c| {
        let named = b.text.contains(':') || b.text.contains('\u{2013}') || b.text.contains(" - ");
        named || !talk.is_match(&c["rest"])
    })
}

/// An omake after the chapter goes, from its heading to the end. What stands under a mark of
/// the site (its own notes box) is judged there.
fn omake_segment(doc: &Doc, claimed: &mut [bool]) -> Option<Segment> {
    let n = doc.blocks.len();
    let total: usize = doc.blocks.iter().map(|b| b.words).sum();
    let mut before = 0usize;
    let start = (0..n).find(|&i| {
        let far = before * 10 >= total * OMAKE_AFTER_TENTHS && before > 0;
        before += doc.blocks[i].words;
        far && !claimed[i] && opens_omake(&doc.blocks[i])
    })?;
    let blocks: Vec<usize> = (start..n).take_while(|&i| !claimed[i]).collect();
    let seg = Segment {
        blocks,
        span: None,
        orphan: start.checked_sub(1).filter(|&d| doc.blocks[d].is_divider),
        extra: vec![Signal {
            family: "omake",
            weight: 9,
            reason: "an omake after the chapter".to_string(),
            category: Category::Omake,
            explicit: true,
        }],
        mode: Mode {
            forced: true,
            ..PLAIN
        },
    };
    mark(claimed, std::slice::from_ref(&seg));
    Some(seg)
}

/// From this chance a block next to a cut note, that also speaks as an author, goes with it.
const GOES_WITH: f64 = 0.8;
/// From this chance such a block at the edge of a chapter is worth a question.
const WORTH_ASKING: f64 = 0.6;
/// A line this short, next to a note, needs no "I" or "you" to be more of it.
const SHORT_LINE: usize = 10;
/// The most blocks between two pieces of a note that are taken for more of it.
const GAP: usize = 3;

/// The rest of a note the rules only saw a part of. A note of ten paragraphs has some that say
/// nothing an author alone would say, and the rules stop there. This walks in from both ends of
/// the chapter, over what is already decided, for as long as the text speaks as an author.
pub fn edge_notes(doc: &Doc, ctx: &ChapterCtx, items: &[Item]) -> Vec<Item> {
    let n = doc.blocks.len();
    // Per block: the item that holds it.
    let held: Vec<Option<&Item>> = doc
        .blocks
        .iter()
        .map(|b| items.iter().find(|i| b.start >= i.start && b.end <= i.end))
        .collect();
    if site::marks(doc, ctx.layout).is_none() {
        return Vec::new();
    }
    let heads: Vec<usize> = (0..n).collect();
    let tails: Vec<usize> = (0..n).rev().collect();
    let mut taken = vec![false; n];
    let total: usize = doc.blocks.iter().map(|b| b.words).sum();
    let mut out = Vec::new();
    for order in [heads, tails] {
        let mut beside_note = false;
        // Blocks that belong to a note, and those passed since that may.
        let mut found: Vec<usize> = Vec::new();
        let mut maybe: Vec<usize> = Vec::new();
        for i in order {
            let b = &doc.blocks[i];
            if taken[i] {
                break;
            }
            if let Some(item) = held[i] {
                if item.outcome == Outcome::Keep {
                    break;
                }
                let note = item.outcome == Outcome::Cut
                    && !matches!(
                        item.category,
                        Category::ChapterLabel | Category::Recap | Category::Omake
                    )
                    && !b.is_divider;
                if note {
                    beside_note = true;
                    found.append(&mut maybe);
                }
                continue;
            }
            if opens_omake(b) {
                break;
            }
            if b.is_heading || !content(doc, i) || is_chapter_name(&b.text, ctx) {
                continue;
            }
            let l = crate::second::look(&b.text, false, i * 2 > n);
            // "Mara wrote the number down" has a word that authors use. That alone is not a note.
            let author =
                l.kinds > 1 || l.label || l.speaks || (beside_note && l.words <= SHORT_LINE);
            let note = l.kinds > 0 && l.chance >= WORTH_ASKING && (!l.told || l.label);
            if note && author {
                beside_note = true;
                found.append(&mut maybe);
                found.push(i);
            } else if !l.told && maybe.len() < GAP {
                maybe.push(i);
            } else {
                break;
            }
        }
        // Half a chapter of it is a story told by someone who writes.
        let words: usize = found.iter().map(|&i| doc.blocks[i].words).sum();
        let named = found
            .iter()
            .any(|&i| crate::second::look(&doc.blocks[i].text, false, false).label);
        if words * 2 > total && !named {
            continue;
        }
        found.sort_unstable();
        for run in runs_of(&found) {
            for &i in &run {
                taken[i] = true;
            }
            out.push(edge_item(doc, ctx, &run, &held));
        }
    }
    out
}

/// Splits sorted indexes into runs without a gap.
fn runs_of(idx: &[usize]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    for &i in idx {
        match out.last_mut() {
            Some(run) if run.last() == Some(&(i.wrapping_sub(1))) => run.push(i),
            _ => out.push(vec![i]),
        }
    }
    out
}

fn edge_item(doc: &Doc, ctx: &ChapterCtx, run: &[usize], held: &[Option<&Item>]) -> Item {
    let is_note = |at: Option<usize>| {
        at.and_then(|i| held.get(i).copied().flatten())
            .is_some_and(|i| {
                i.outcome == Outcome::Cut
                    && matches!(
                        i.category,
                        Category::AuthorNote
                            | Category::Disclaimer
                            | Category::ReviewRequest
                            | Category::ReaderReplies
                    )
            })
    };
    let beside = is_note(run[0].checked_sub(1)) || is_note(run.last().map(|l| l + 1));
    let sure = beside
        && run.iter().all(|&i| {
            let l = crate::second::look(&doc.blocks[i].text, false, false);
            (l.kinds > 1 || l.label) && l.chance >= GOES_WITH && !l.told
        });
    let (outcome, guess, reason) = if sure {
        (Outcome::Cut, None, "goes on from the note next to it")
    } else {
        (
            Outcome::Review,
            Some(Outcome::Cut),
            "reads like more of a note at the edge of the chapter",
        )
    };
    make_item(
        doc,
        ctx,
        run,
        None,
        outcome,
        guess,
        Category::AuthorNote,
        STRONG,
        vec![reason.to_string()],
    )
}

/// "Chapter Nine: The Harbour", or the chapter's own title.
fn is_chapter_name(text: &str, ctx: &ChapterCtx) -> bool {
    static NAME: OnceLock<Regex> = OnceLock::new();
    let re = NAME.get_or_init(|| {
        Regex::new(r"(?i)^\W*(\d+\W+)?(chapter|part|book|act|episode|prologue|epilogue|interlude)\b|,\s*chapter\s+\w+$")
            .expect("valid pattern")
    });
    let (line, title) = (compact(text), compact(ctx.title));
    text.split_whitespace().count() <= 16
        && (re.is_match(text)
            || (!title.is_empty() && (line.contains(&title) || title.contains(&line))))
}

/// Cuts lines at the top of a chapter that only repeat its heading. Only the first
/// four non-heading blocks are looked at, and only whole blocks. A line that sits
/// alone before a divider and a letter is left alone.
fn chapter_label_segments(
    doc: &Doc,
    ctx: &ChapterCtx,
    sigs: &[Vec<Signal>],
    claimed: &mut [bool],
) -> Vec<Segment> {
    let n = doc.blocks.len();
    let mut out = Vec::new();
    let top: Vec<usize> = (0..n)
        .filter(|&i| !doc.blocks[i].is_heading)
        .take(4)
        .collect();
    for i in top {
        if claimed[i] || !content(doc, i) {
            continue;
        }
        if !repeats_heading(&doc.blocks[i].text, ctx.title, ctx.number) {
            continue;
        }
        if let Some(j) = (i + 1..n).find(|&j| content(doc, j) || doc.blocks[j].is_divider) {
            if doc.blocks[j].is_divider {
                let letter = (j + 1..n)
                    .find(|&k| content(doc, k))
                    .is_some_and(|k| sigs[k].iter().any(|s| s.family == "letter"));
                if letter {
                    continue;
                }
            }
        }
        let extra = vec![Signal {
            family: "chapter-label",
            weight: 5,
            reason: "repeats the chapter heading".to_string(),
            category: Category::ChapterLabel,
            explicit: true,
        }];
        let seg = Segment {
            blocks: vec![i],
            span: None,
            orphan: None,
            extra,
            mode: Mode {
                forced: true,
                ..PLAIN
            },
        };
        mark(claimed, std::slice::from_ref(&seg));
        out.push(seg);
    }
    out
}

/// Index of the first block after any leading headings, never past `z`.
fn leading_heading_end(doc: &Doc, z: usize) -> usize {
    let mut first = 0usize;
    while first < z && doc.blocks[first].is_heading {
        first += 1;
    }
    first
}

/// One past the last block that is not a trailing heading.
fn trailing_content_end(doc: &Doc) -> usize {
    let mut last = doc.blocks.len();
    while last > 0 && doc.blocks[last - 1].is_heading {
        last -= 1;
    }
    last
}

/// Maximal runs of unclaimed blocks in `from..to`.
fn free_runs(claimed: &[bool], from: usize, to: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = from;
    while i < to {
        if claimed[i] {
            i += 1;
            continue;
        }
        let s = i;
        while i < to && !claimed[i] {
            i += 1;
        }
        out.push((s, i));
    }
    out
}

fn mark(claimed: &mut [bool], segs: &[Segment]) {
    for s in segs {
        for &i in &s.blocks {
            claimed[i] = true;
        }
    }
}

/// A content block (not a heading, divider or empty).
fn content(doc: &Doc, i: usize) -> bool {
    let b = &doc.blocks[i];
    !b.is_heading && !b.is_divider && !b.text.is_empty()
}

/// Story text: tagged dialogue or third-person narration, with no note evidence.
fn is_story(i: usize, sigs: &[Vec<Signal>]) -> bool {
    !has_note(i, sigs)
        && sigs[i]
            .iter()
            .any(|s| s.weight < 0 && matches!(s.family, "dialogue" | "narration"))
}

/// True when the first content block in `from..to` is story.
fn story_resumes(doc: &Doc, sigs: &[Vec<Signal>], from: usize, to: usize) -> bool {
    (from..to)
        .find(|&j| content(doc, j))
        .is_some_and(|j| is_story(j, sigs))
}

fn is_label_start(doc: &Doc, i: usize) -> bool {
    content(doc, i) && rules::starts_with_note_label(&doc.blocks[i].text)
}

/// An explicit tail label: a note label, or a short "To be continued" ending with
/// only note text after it.
fn is_tail_label(doc: &Doc, sigs: &[Vec<Signal>], i: usize, last: usize) -> bool {
    if !content(doc, i) {
        return false;
    }
    if rules::starts_with_note_label(&doc.blocks[i].text) {
        return true;
    }
    rules::tbc_marker(&doc.blocks[i].text)
        && (i + 1..last).all(|j| !content(doc, j) || has_note(j, sigs))
}

/// Note labels in the head zone. The label's own block is always cut. Blocks
/// after it join up to the next divider, stopping at story text. Without a divider
/// only the label block is cut, and the rest is judged by the edge scan.
fn head_label_segments(
    doc: &Doc,
    ctx: &ChapterCtx,
    sigs: &[Vec<Signal>],
    trans: &[Option<TransKind>],
    claimed: &mut [bool],
    first: usize,
    z: usize,
) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut i = first;
    while i < z {
        if claimed[i] || !is_label_start(doc, i) {
            i += 1;
            continue;
        }
        // Rule 3: a sign-off line or a formatting boundary ends the body first.
        if let Some(end) = label_body_end(doc, ctx, i, z) {
            if (i..end).all(|j| !claimed[j]) {
                let seg = label_body_segment((i..end).collect(), sigs);
                mark(claimed, std::slice::from_ref(&seg));
                out.push(seg);
                i = end;
                continue;
            }
        }
        let mut end = i + 1;
        let mut orphan = None;
        // A divider bounds the note only when everything before it can be the note.
        // Otherwise it is a scene break further down, and the story starts first.
        let divider = (i + 1..z)
            .find(|&j| doc.blocks[j].is_divider)
            .filter(|&d| note_reaches(doc, sigs, i + 1, d));
        let limit = divider.unwrap_or(z);
        let mut j = i + 1;
        // With a divider, every block up to it joins. Without one, only note
        // blocks or translation lines directly after the label join (a plain
        // block ends the join, and the edge scan judges the rest).
        while j < limit && !claimed[j] && !doc.blocks[j].is_heading && !is_story(j, sigs) {
            let joins = divider.is_some()
                || (content(doc, j) && (has_author_note(j, sigs) || trans[j].is_some()));
            if !joins {
                break;
            }
            j += 1;
        }
        end = end.max(j);
        if divider.is_some() && end == limit {
            orphan = divider;
        }
        let seg = forced_segment((i..end).collect(), orphan);
        mark(claimed, std::slice::from_ref(&seg));
        out.push(seg);
        i = end;
    }
    out
}

/// Blocks a bare label can reach before its body ends.
const LABEL_WINDOW: usize = 12;

/// The end (exclusive) of a label's body: the sign-off line, or else the end of a
/// uniform run of bold, italic, underlined or centred blocks that the label starts.
fn label_body_end(doc: &Doc, ctx: &ChapterCtx, i: usize, z: usize) -> Option<usize> {
    let hi = (i + LABEL_WINDOW + 1).min(z);
    for j in i + 1..hi {
        let b = &doc.blocks[j];
        if b.is_heading || b.is_divider {
            break;
        }
        if content(doc, j) && is_signoff(doc, ctx, j) {
            return Some(j + 1);
        }
    }
    let flag = uniform_flag(&doc.blocks[i])?;
    let mut j = i + 1;
    while j < hi && !doc.blocks[j].is_heading && flag(&doc.blocks[j]) {
        j += 1;
    }
    (j < hi).then_some(j)
}

/// The formatting that a block carries across all its text, if any.
fn uniform_flag(b: &Block) -> Option<fn(&Block) -> bool> {
    let flags: [fn(&Block) -> bool; 4] = [
        |b| b.bold_only,
        |b| b.italic_only,
        |b| b.underline_only,
        |b| b.centred,
    ];
    flags.into_iter().find(|f| f(b))
}

/// A label body from rule 3. Cut whole, unless tagged dialogue sits inside, which
/// sends it to Review (the explicit label keeps it from being Keep).
fn label_body_segment(blocks: Vec<usize>, sigs: &[Vec<Signal>]) -> Segment {
    let dialogue = blocks.iter().any(|&i| {
        sigs[i]
            .iter()
            .any(|s| s.weight < 0 && s.family == "dialogue")
    });
    if dialogue {
        Segment {
            blocks,
            span: None,
            orphan: None,
            extra: Vec::new(),
            mode: PLAIN,
        }
    } else {
        forced_segment(blocks, None)
    }
}

/// Rule 4: a free run (head or tail) that ends in a sign-off line. It is Cut when a
/// strong author signal sits in the run and no tagged dialogue or third-person
/// narration does; otherwise it goes to Review. A sign-off alone is left alone.
fn signoff_run(
    doc: &Doc,
    ctx: &ChapterCtx,
    sigs: &[Vec<Signal>],
    gs: usize,
    ge: usize,
) -> Option<Segment> {
    let j = (gs + 1..ge).find(|&j| content(doc, j) && is_signoff(doc, ctx, j))?;
    if (gs..=j).any(|i| doc.blocks[i].is_divider) {
        return None;
    }
    let blocks: Vec<usize> = (gs..=j).collect();
    let strong = blocks.iter().any(|&i| {
        sigs[i]
            .iter()
            .any(|s| s.weight >= STRONG && s.family != "repeat")
    });
    let story = blocks.iter().any(|&i| {
        sigs[i]
            .iter()
            .any(|s| s.weight < 0 && matches!(s.family, "dialogue" | "narration"))
    });
    if strong && !story {
        Some(forced_segment(blocks, None))
    } else {
        Some(Segment {
            blocks,
            span: None,
            orphan: None,
            extra: Vec::new(),
            mode: Mode {
                review_only: true,
                ..PLAIN
            },
        })
    }
}

/// How many plain blocks may sit between a head label and the divider below it.
const MAX_PLAIN_AFTER_LABEL: usize = 3;

/// True when the blocks in `from..to` can all belong to the note above them: no
/// story, no quotation marks, and only a few blocks without author evidence.
fn note_reaches(doc: &Doc, sigs: &[Vec<Signal>], from: usize, to: usize) -> bool {
    let quoted = |i: usize| !rules::quoted_spans(&doc.blocks[i].text).is_empty();
    let plain = (from..to).filter(|&i| !has_author_note(i, sigs)).count();
    plain <= MAX_PLAIN_AFTER_LABEL
        && (from..to).all(|i| has_author_note(i, sigs) || !(is_story(i, sigs) || quoted(i)))
}

/// Note evidence other than repetition, which story text can share.
fn has_author_note(i: usize, sigs: &[Vec<Signal>]) -> bool {
    sigs[i].iter().any(|s| s.weight > 0 && s.family != "repeat")
}

/// Note labels at the tail, within the last `window` blocks. The label's block
/// through the end of the chapter is one segment, cut whatever the counters say.
/// It stops before the next label (judged separately), or at a divider after
/// which story resumes (that divider goes with the cut).
fn tail_label_segments(
    doc: &Doc,
    sigs: &[Vec<Signal>],
    claimed: &mut [bool],
    from: usize,
    last: usize,
) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut i = from;
    while i < last {
        if claimed[i] || !is_tail_label(doc, sigs, i, last) {
            i += 1;
            continue;
        }
        let mut end = last;
        let mut orphan = None;
        for j in i + 1..last {
            if claimed[j] || is_tail_label(doc, sigs, j, last) {
                end = j;
                break;
            }
            if doc.blocks[j].is_divider && story_resumes(doc, sigs, j + 1, last) {
                end = j;
                orphan = Some(j);
                break;
            }
        }
        let seg = forced_segment((i..end).collect(), orphan);
        mark(claimed, std::slice::from_ref(&seg));
        out.push(seg);
        i = end;
    }
    out
}

/// Runs of blocks that each carry the repeat signal, in `from..to`. A run counts
/// only if it starts at or before `start_max` and ends at or after `end_min`.
fn repeat_runs(
    doc: &Doc,
    sigs: &[Vec<Signal>],
    claimed: &mut [bool],
    from: usize,
    to: usize,
    start_max: usize,
    end_min: usize,
) -> Vec<Segment> {
    let rep = |i: usize, claimed: &[bool]| {
        !claimed[i] && content(doc, i) && sigs[i].iter().any(|s| s.family == "repeat")
    };
    let mut out = Vec::new();
    let mut i = from;
    while i < to {
        if !rep(i, claimed) {
            i += 1;
            continue;
        }
        let s = i;
        while i < to && rep(i, claimed) {
            i += 1;
        }
        if s <= start_max && i >= end_min {
            let seg = Segment {
                blocks: (s..i).collect(),
                span: None,
                orphan: None,
                extra: Vec::new(),
                mode: Mode {
                    repeat_run: true,
                    ..PLAIN
                },
            };
            mark(claimed, std::slice::from_ref(&seg));
            out.push(seg);
        }
    }
    out
}

/// A repeated run is cut when a block has a strong author signal (other than the
/// repeat itself and reader replies) and no veto counter. Otherwise it stays Review.
fn repeat_verdict(seg: &Segment, sigs: &[Vec<Signal>]) -> Outcome {
    let author = seg.blocks.iter().any(|&i| {
        sigs[i]
            .iter()
            .any(|s| s.weight >= STRONG && !matches!(s.family, "repeat" | "replies"))
    });
    let veto = seg
        .blocks
        .iter()
        .any(|&i| sigs[i].iter().any(rules::is_veto));
    if author && !veto {
        Outcome::Cut
    } else {
        Outcome::Review
    }
}

/// Edge scan for a head range `from..to`. With a divider, the run before it is one
/// bounded segment, and the range past the divider is scanned inward.
fn head_in(
    doc: &Doc,
    sigs: &[Vec<Signal>],
    trans: &[Option<TransKind>],
    claimed: &[bool],
    from: usize,
    to: usize,
) -> Vec<Segment> {
    if from >= to {
        return Vec::new();
    }
    let mut out = Vec::new();
    match (from..to).find(|&i| doc.blocks[i].is_divider) {
        Some(d) => {
            out.extend(bounded_run(doc, claimed, from, d, Some(d)));
            out.extend(prefix_run(doc, sigs, trans, claimed, d + 1, to));
        }
        None => out.extend(prefix_run(doc, sigs, trans, claimed, from, to)),
    }
    out
}

/// Edge scan for a tail range `from..to`, mirroring `head_in`.
fn tail_in(
    doc: &Doc,
    sigs: &[Vec<Signal>],
    trans: &[Option<TransKind>],
    claimed: &[bool],
    from: usize,
    to: usize,
) -> Vec<Segment> {
    if from >= to {
        return Vec::new();
    }
    let mut out = Vec::new();
    match (from..to).rev().find(|&i| doc.blocks[i].is_divider) {
        Some(d) => {
            out.extend(bounded_run(doc, claimed, d + 1, to, Some(d)).map(|mut s| {
                s.mode.tail_slot = true;
                s
            }));
            if let Some(mut s) = suffix_run(doc, sigs, trans, claimed, from, d) {
                if d > 0 && !s.blocks.is_empty() {
                    s.orphan = Some(d);
                }
                out.push(s);
            }
        }
        None => out.extend(suffix_run(doc, sigs, trans, claimed, from, to)),
    }
    out
}

fn best_category(sigs: &[&Signal]) -> Category {
    sigs.iter()
        .filter(|s| s.weight > 0)
        .max_by_key(|s| s.weight)
        .map(|s| s.category)
        .unwrap_or(Category::AuthorNote)
}

fn reasons_of(sigs: &[&Signal]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in sigs {
        let line = if s.weight > 0 {
            s.reason.clone()
        } else {
            format!("counts against cutting: {}", s.reason)
        };
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::parse;

    fn run(html: &str) -> Vec<Item> {
        let doc = parse(html);
        let answers = Answers::default();
        let options = Options::default();
        let repeated = HashSet::new();
        let ctx = ChapterCtx {
            index: 0,
            title: "Ch",
            src: html,
            layout: Layout::Other,
            repeated: &repeated,
            answers: &answers,
            options: &options,
            number: 1,
            authors: &[],
            signoffs: &HashSet::new(),
            habit: Habit::default(),
        };
        classify(&doc, &ctx).items
    }

    fn story(n: usize) -> String {
        (0..n)
            .map(|i| format!("<p>She walked to the market and bought bread number {i}.</p>"))
            .collect()
    }

    #[test]
    fn zone_is_capped_at_forty_percent() {
        let o = Options::default();
        assert_eq!(zone_len(100, &o), 12);
        assert_eq!(zone_len(10, &o), 4);
        assert_eq!(zone_len(2, &o), 0);
    }

    #[test]
    fn author_note_at_top_is_cut() {
        let html = format!(
            "<p>A/N: Sorry for the late update, I was busy.</p>{}",
            story(20)
        );
        let items = run(&html);
        let cut: Vec<&Item> = items.iter().filter(|i| i.outcome == Outcome::Cut).collect();
        assert_eq!(cut.len(), 1);
        assert!(cut[0].html.starts_with("<p>A/N"));
    }

    #[test]
    fn divider_separated_bottom_note_is_cut_with_its_divider() {
        let html = format!(
            "{}<hr/><p>Thanks for reading! Please review, you lovely people. I do not own them.</p>",
            story(20)
        );
        let items = run(&html);
        assert!(items
            .iter()
            .any(|i| i.outcome == Outcome::Cut && i.html.starts_with("<p>Thanks")));
        assert!(items
            .iter()
            .any(|i| i.outcome == Outcome::Cut && i.html == "<hr/>"));
    }

    #[test]
    fn story_letter_at_top_is_kept() {
        let html = format!(
            "<p>Dear Lily, I hope the winter is kind to you.</p>{}",
            story(20)
        );
        let items = run(&html);
        assert!(items.iter().all(|i| i.outcome != Outcome::Cut));
    }

    #[test]
    fn first_person_narrator_is_not_cut() {
        let html = format!(
            "<p>I was tired of waiting, so I thought you would like it.</p>{}",
            story(20)
        );
        let items = run(&html);
        assert!(items.iter().all(|i| i.outcome != Outcome::Cut));
    }

    #[test]
    fn note_only_short_chapter_is_dropped() {
        let html = "<h2>Chapter 4</h2><p>A/N: Sorry for the late update.</p><p>Thanks for reading, reviews are love.</p>";
        let doc = parse(html);
        let answers = Answers::default();
        let options = Options::default();
        let repeated = HashSet::new();
        let ctx = ChapterCtx {
            index: 3,
            title: "Chapter 4",
            src: html,
            layout: Layout::Other,
            repeated: &repeated,
            answers: &answers,
            options: &options,
            number: 4,
            authors: &[],
            signoffs: &HashSet::new(),
            habit: Habit::default(),
        };
        let plan = classify(&doc, &ctx);
        assert!(plan.drop);
        assert_eq!(plan.items[0].category, Category::NoteOnlyChapter);
    }

    #[test]
    fn answer_keep_overrides_a_cut() {
        let html = format!(
            "<p>A/N: Hello everyone, sorry for the late update.</p>{}",
            story(20)
        );
        let first = run(&html);
        let cut = first
            .iter()
            .find(|i| i.outcome == Outcome::Cut)
            .unwrap()
            .clone();
        let mut answers = Answers::default();
        answers.0.insert(cut.key.clone(), Decision::Keep);
        let doc = parse(&html);
        let repeated = HashSet::new();
        let options = Options::default();
        let ctx = ChapterCtx {
            index: 0,
            title: "Ch",
            src: &html,
            layout: Layout::Other,
            repeated: &repeated,
            answers: &answers,
            options: &options,
            number: 1,
            authors: &[],
            signoffs: &HashSet::new(),
            habit: Habit::default(),
        };
        let items = classify(&doc, &ctx).items;
        assert!(items.iter().all(|i| i.outcome != Outcome::Cut));
    }

    fn run_at(html: &str, title: &str, index: usize) -> Vec<Item> {
        let doc = parse(html);
        let answers = Answers::default();
        let options = Options::default();
        let repeated = HashSet::new();
        let ctx = ChapterCtx {
            index,
            title,
            src: html,
            layout: Layout::Other,
            repeated: &repeated,
            answers: &answers,
            options: &options,
            number: index + 1,
            authors: &[],
            signoffs: &HashSet::new(),
            habit: Habit::default(),
        };
        classify(&doc, &ctx).items
    }

    fn cut_texts(items: &[Item]) -> Vec<String> {
        items
            .iter()
            .filter(|i| i.outcome == Outcome::Cut)
            .map(|i| i.text.clone())
            .collect()
    }

    #[test]
    fn chapter_heading_repeats_are_cut_as_chapter_label() {
        // Chapter 3 (index 2): the chapter label and the quoted title are both cut.
        let html = format!("<p>Chapter 3</p><p>\"Grey Mill\"</p>{}", story(20));
        let items = run_at(&html, "Grey Mill", 2);
        let labels: Vec<&Item> = items
            .iter()
            .filter(|i| i.category == Category::ChapterLabel)
            .collect();
        assert_eq!(labels.len(), 2, "{:?}", cut_texts(&items));
        assert!(labels.iter().all(|i| i.outcome == Outcome::Cut));
    }

    #[test]
    fn episode_label_with_the_right_number_is_cut() {
        assert!(repeats_heading("Episode 25", "Ignored", 25));
        assert!(repeats_heading("Episode5", "Ignored", 5));
        assert!(repeats_heading("episode twenty-five", "Ignored", 25));
        assert!(repeats_heading("Episode twenty five", "Ignored", 25));
    }

    #[test]
    fn wrong_number_is_kept() {
        assert!(!repeats_heading("Chapter 5", "Ignored", 2));
        assert!(!repeats_heading("Episode 25, Part II", "Ignored", 26));
    }

    #[test]
    fn near_miss_title_is_kept() {
        assert!(!repeats_heading("Grey Mill, Part Two", "Grey Mill", 3));
        assert!(!repeats_heading("The Grey Mill", "Grey Mill", 3));
        // The title with its leading label removed still matches the bare title.
        assert!(repeats_heading("Grey Mill", "Chapter 3: Grey Mill", 3));
        assert!(repeats_heading("\"Grey Mill\"", "Grey Mill", 3));
    }

    #[test]
    fn place_name_line_is_kept() {
        assert!(!repeats_heading(
            "Vellan Cross, where the ferry turned back",
            "Grey Mill",
            3
        ));
        assert!(!repeats_heading("Grey Mill Quay", "Grey Mill", 3));
    }

    #[test]
    fn heading_label_before_a_divider_and_letter_is_kept() {
        let html = format!(
            "<p>Chapter 3</p><hr/><p>Dear Lily, I hope the winter is kind.</p>{}",
            story(20)
        );
        let items = run_at(&html, "Grey Mill", 2);
        assert!(items.iter().all(|i| i.category != Category::ChapterLabel));
    }

    #[test]
    fn tbc_card_line_inside_a_story_is_kept() {
        assert!(!rules::tbc_marker(
            "To be continued, said the card on the screen."
        ));
        assert!(!rules::tbc_marker(
            "To be continued by the sea, as the bells went on."
        ));
        assert!(rules::tbc_marker(
            "The End of Part One. To be continued in Part Two"
        ));
        assert!(rules::tbc_marker("To be continued in Book 3, coming soon"));
        assert!(!rules::tbc_marker("The End"));
        assert!(!rules::tbc_marker("Fin"));
    }

    #[test]
    fn tail_author_note_is_cut_despite_narration_and_dates() {
        let html = format!(
            "{}<p>AN1: On Saturday I cried, I was so tired, and she said the game was lost.</p><p>Thanks for reading.</p>",
            story(20)
        );
        let items = run_at(&html, "Ch", 0);
        assert!(cut_texts(&items).iter().any(|t| t.starts_with("AN1:")));
        assert!(cut_texts(&items)
            .iter()
            .any(|t| t.contains("Thanks for reading")));
    }

    #[test]
    fn scene_break_below_a_head_note_does_not_take_the_story_opening() {
        let html = format!(
            "<p>A/N: Sorry this took so long!</p><p>Neither of them took off their boots.</p>\
             <p>Outside, the van idled with one light out.</p><p>Wren checked the straps again.</p>\
             <p>\"Did you bring the map?\"</p><hr/>{}",
            story(20)
        );
        let items = run_at(&html, "Ch", 0);
        assert_eq!(cut_texts(&items).len(), 1);
        assert!(cut_texts(&items)[0].starts_with("A/N"));
    }

    #[test]
    fn story_resuming_after_a_mid_tail_note_is_kept() {
        let html = format!(
            "{}<p>AN: I could not finish the second half, sorry.</p><hr/>\
             <p>\"Where did you go?\" she asked him quietly.</p><p>He did not answer her.</p>{}",
            story(20),
            story(3)
        );
        let items = run_at(&html, "Ch", 0);
        let cut = cut_texts(&items);
        assert!(cut.iter().any(|t| t.starts_with("AN: I could not")));
        assert!(cut.iter().all(|t| !t.contains("Where did you go")));
        assert!(cut.iter().all(|t| !t.contains("He did not answer")));
    }

    #[test]
    fn repeated_run_with_author_signal_is_cut_and_repeat_alone_is_review() {
        let doc = parse(&format!(
            "<p>Ch</p><p>I do not own these characters, only the bad jokes.</p>\
             <p>Rest assured they were fed and watered throughout.</p>{}",
            story(20)
        ));
        let repeated: HashSet<usize> = [1, 2].into_iter().collect();
        let answers = Answers::default();
        let options = Options::default();
        let ctx = ChapterCtx {
            index: 0,
            title: "Ch",
            src: "",
            layout: Layout::Other,
            repeated: &repeated,
            answers: &answers,
            options: &options,
            number: 1,
            authors: &[],
            signoffs: &HashSet::new(),
            habit: Habit::default(),
        };
        let sigs = rules::block_signals(&doc, &repeated);
        let mut claimed = vec![false; doc.blocks.len()];
        let runs = repeat_runs(&doc, &sigs, &mut claimed, 0, 12, 5, 0);
        assert_eq!(runs.len(), 1);
        assert_eq!(repeat_verdict(&runs[0], &sigs), Outcome::Cut);
        let _ = ctx;
        // Without the disclaimer, the same repeated line stays Review.
        assert_eq!(
            repeat_verdict(
                &Segment {
                    blocks: vec![2],
                    span: None,
                    orphan: None,
                    extra: Vec::new(),
                    mode: PLAIN,
                },
                &sigs
            ),
            Outcome::Review
        );
    }

    #[test]
    fn verdict_table() {
        let strong = |family: &'static str| Signal {
            family,
            weight: 3,
            reason: String::new(),
            category: Category::AuthorNote,
            explicit: false,
        };
        let a = [strong("a")];
        assert_eq!(
            verdict(&rules::tally(a.iter()), plain_mode()),
            Outcome::Review
        );
        let b = [strong("a"), strong("b")];
        assert_eq!(verdict(&rules::tally(b.iter()), plain_mode()), Outcome::Cut);
    }
}
