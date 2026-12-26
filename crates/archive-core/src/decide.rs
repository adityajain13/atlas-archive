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
use crate::report::{Category, Item, Layout, Outcome};
use crate::rules::{self, Signal, Tally, STRONG, STRONG_COUNTER};
use crate::site::{self, MarkKind};
use crate::translations::{self, TransKind};
use crate::{Answers, Decision, Options};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

/// How many blocks from each end of a chapter count as the edge zone.
/// Never more than `zone_fraction` of the chapter's blocks.
pub fn zone_len(n: usize, options: &Options) -> usize {
    let by_fraction = (n as f64 * options.zone_fraction).floor() as usize;
    options.zone_blocks.min(by_fraction)
}

/// Everything the decision needs for one chapter.
pub struct ChapterCtx<'a> {
    pub index: usize,
    pub title: &'a str,
    pub src: &'a str,
    pub layout: Layout,
    pub repeated: &'a HashSet<usize>,
    pub answers: &'a Answers,
    pub options: &'a Options,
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
}

const PLAIN: Mode = Mode {
    bounded: false,
    absorbed_blocked: false,
    addressy: false,
    forced: false,
    repeat_run: false,
};

/// The decision for a set of signals.
fn verdict(t: &Tally, mode: Mode) -> Outcome {
    if mode.bounded {
        if t.note == 0 {
            return Outcome::Keep;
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
    for m in &marks {
        if m.first >= n || m.last >= n {
            continue;
        }
        let touches = m.first < edge || m.last + edge >= n;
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
            mode: plain_mode(),
        });
    }

    segments.extend(chapter_label_segments(doc, ctx, &sigs, &mut claimed));

    // Order: explicit labels and repeated runs claim their blocks first, then the
    // free gaps between them are judged by the edge scans. Each claimed piece is
    // judged on its own, so a neighbour never drags it into Review.
    let first = leading_heading_end(doc, z);
    let last = trailing_content_end(doc);
    let window = 25usize.min((n as f64 * ctx.options.zone_fraction).floor() as usize);

    let mut head_segs = head_label_segments(doc, &sigs, &trans, &mut claimed, first, z);
    let tail_labels = tail_label_segments(doc, &sigs, &mut claimed, n.saturating_sub(window), last);
    head_segs.extend(repeat_runs(doc, &sigs, &mut claimed, first, z, 5, 0));
    for (gs, ge) in free_runs(&claimed, first, z) {
        let gap = head_in(doc, &sigs, &trans, &claimed, gs, ge);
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
        let gap = tail_in(doc, &sigs, &trans, &claimed, gs, ge);
        mark(&mut claimed, &gap);
        tail_segs.extend(gap);
    }
    segments.extend(head_segs);
    segments.extend(tail_segs);

    let mut items = Vec::new();
    for seg in &segments {
        items.extend(build_items(doc, ctx, seg, &sigs, &trans));
    }
    let orphans = orphan_items(doc, ctx, &segments, &items);
    items.extend(orphans);
    items.sort_by_key(|i| i.start);
    ChapterPlan { drop: false, items }
}

/// Builds the items for one segment, after translation handling and answers.
fn build_items(
    doc: &Doc,
    ctx: &ChapterCtx,
    seg: &Segment,
    sigs: &[Vec<Signal>],
    trans: &[Option<TransKind>],
) -> Vec<Item> {
    let all: Vec<&Signal> = seg
        .extra
        .iter()
        .chain(seg.blocks.iter().flat_map(|&i| sigs[i].iter()))
        .collect();
    let t = rules::tally(all.iter().copied());
    let mut mode = seg.mode;
    if mode.bounded {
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

/// A block that only repeats the chapter heading: the title, the title without its
/// leading "Chapter N", or just "Chapter N", "Episode N" or "Part N" with the
/// chapter's own number (counted from 1 over the book).
fn repeats_heading(text: &str, title: &str, chapter_number: usize) -> bool {
    let block = compact(text);
    if block.is_empty() {
        return false;
    }
    let full = compact(title);
    if block == full || block == strip_number_label(&full) {
        return true;
    }
    ["chapter", "episode", "part"].iter().any(|label| {
        block
            .strip_prefix(*label)
            .is_some_and(|rest| number_forms(chapter_number).iter().any(|f| f == rest))
    })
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
        if !repeats_heading(&doc.blocks[i].text, ctx.title, ctx.index + 1) {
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
            out.extend(bounded_run(doc, claimed, d + 1, to, Some(d)));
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
