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
use crate::rules::{self, Signal, Tally, STRONG};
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
}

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
    Mode {
        bounded: false,
        absorbed_blocked: false,
        addressy: false,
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

    let head = head_segments(doc, &sigs, &trans, &claimed, z);
    let head_end = head
        .iter()
        .map(|s| s.blocks.last().map_or(0, |&l| l + 1))
        .max()
        .unwrap_or(0);
    for s in &head {
        for &i in &s.blocks {
            claimed[i] = true;
        }
    }
    segments.extend(head);
    let tail = tail_segments(doc, &sigs, &trans, &claimed, z, head_end);
    segments.extend(tail);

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
    let mut seg_outcome = verdict(&t, mode);
    let mut guess = None;
    if seg_outcome == Outcome::Review {
        guess = Some(guess_for(&t, mode));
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
    let counter = sigs[i].iter().any(|s| s.weight < 0);
    bearing || !counter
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
            absorbed_blocked: false,
            addressy: false,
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
            bounded: false,
            absorbed_blocked: absorbed && !edge_explicit,
            addressy: false,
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
            bounded: false,
            absorbed_blocked: absorbed && !edge_explicit,
            addressy: false,
        },
    })
}

/// Segments at the top of a chapter. With a divider in the zone, the run before it
/// is one bounded segment, and the zone past the divider is scanned inward.
fn head_segments(
    doc: &Doc,
    sigs: &[Vec<Signal>],
    trans: &[Option<TransKind>],
    claimed: &[bool],
    z: usize,
) -> Vec<Segment> {
    if z == 0 {
        return Vec::new();
    }
    // Leading headings (the chapter title) are never cut and never end the scan.
    let mut first = 0usize;
    while first < z && doc.blocks[first].is_heading {
        first += 1;
    }
    if first >= z {
        return Vec::new();
    }
    let mut out = Vec::new();
    match (first..z).find(|&i| doc.blocks[i].is_divider) {
        Some(d) => {
            let orphan = Some(d);
            out.extend(bounded_run(doc, claimed, first, d, orphan));
            out.extend(prefix_run(doc, sigs, trans, claimed, d + 1, z));
        }
        None => out.extend(prefix_run(doc, sigs, trans, claimed, first, z)),
    }
    out
}

/// Segments at the bottom of a chapter, mirroring `head_segments`.
fn tail_segments(
    doc: &Doc,
    sigs: &[Vec<Signal>],
    trans: &[Option<TransKind>],
    claimed: &[bool],
    z: usize,
    head_end: usize,
) -> Vec<Segment> {
    let n = doc.blocks.len();
    if z == 0 || n == 0 {
        return Vec::new();
    }
    let zone_start = n.saturating_sub(z).max(head_end);
    // Trailing headings are never cut and never end the scan.
    let mut last = n;
    while last > zone_start && doc.blocks[last - 1].is_heading {
        last -= 1;
    }
    if last <= zone_start {
        return Vec::new();
    }
    let mut out = Vec::new();
    match (zone_start..last).rev().find(|&i| doc.blocks[i].is_divider) {
        Some(d) => {
            out.extend(bounded_run(doc, claimed, d + 1, last, Some(d)));
            if let Some(mut s) = suffix_run(doc, sigs, trans, claimed, zone_start, d) {
                if d > 0 && !s.blocks.is_empty() {
                    s.orphan = Some(d);
                }
                out.push(s);
            }
        }
        None => out.extend(suffix_run(doc, sigs, trans, claimed, zone_start, last)),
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
