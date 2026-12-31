//! Runs of blocks at the ends of a chapter: how far a note reaches, and where the story starts again.

use super::*;

/// A block can join an edge run when it is not claimed, not a divider or heading,
/// and does not carry a counter-signal unless it also carries note evidence.
pub(super) fn passable(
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
pub(super) fn bearing(i: usize, sigs: &[Vec<Signal>], trans: &[Option<TransKind>]) -> bool {
    has_note(i, sigs) || trans[i].is_some()
}

pub(super) fn has_note(i: usize, sigs: &[Vec<Signal>]) -> bool {
    sigs[i].iter().any(|s| s.weight > 0)
}

pub(super) fn bounded_run(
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
pub(super) fn prefix_run(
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
pub(super) fn suffix_run(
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

/// Splits sorted indexes into runs without a gap.
pub(super) fn runs_of(idx: &[usize]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    for &i in idx {
        match out.last_mut() {
            Some(run) if run.last() == Some(&(i.wrapping_sub(1))) => run.push(i),
            _ => out.push(vec![i]),
        }
    }
    out
}

/// Maximal runs of unclaimed blocks in `from..to`.
pub(super) fn free_runs(claimed: &[bool], from: usize, to: usize) -> Vec<(usize, usize)> {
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

pub(super) fn mark(claimed: &mut [bool], segs: &[Segment]) {
    for s in segs {
        for &i in &s.blocks {
            claimed[i] = true;
        }
    }
}

/// A content block (not a heading, divider or empty).
pub(super) fn content(doc: &Doc, i: usize) -> bool {
    let b = &doc.blocks[i];
    !b.is_heading && !b.is_divider && !b.text.is_empty()
}

/// Story text: tagged dialogue or third-person narration, with no note evidence.
pub(super) fn is_story(i: usize, sigs: &[Vec<Signal>]) -> bool {
    !has_note(i, sigs)
        && sigs[i]
            .iter()
            .any(|s| s.weight < 0 && matches!(s.family, "dialogue" | "narration"))
}

/// True when the first content block in `from..to` is story.
pub(super) fn story_resumes(doc: &Doc, sigs: &[Vec<Signal>], from: usize, to: usize) -> bool {
    (from..to)
        .find(|&j| content(doc, j))
        .is_some_and(|j| is_story(j, sigs))
}

/// Runs of blocks that each carry the repeat signal, in `from..to`. A run counts
/// only if it starts at or before `start_max` and ends at or after `end_min`.
pub(super) fn repeat_runs(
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
pub(super) fn repeat_verdict(seg: &Segment, sigs: &[Vec<Signal>]) -> Outcome {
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
pub(super) fn head_in(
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
pub(super) fn tail_in(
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
