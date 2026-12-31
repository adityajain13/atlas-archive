//! Parts under a label of their own, such as "Author's note:".

use super::*;

/// Cuts lines at the top of a chapter that only repeat its heading. Only the first
/// four non-heading blocks are looked at, and only whole blocks. A line that sits
/// alone before a divider and a letter is left alone.
pub(super) fn chapter_label_segments(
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
pub(super) fn leading_heading_end(doc: &Doc, z: usize) -> usize {
    let mut first = 0usize;
    while first < z && doc.blocks[first].is_heading {
        first += 1;
    }
    first
}

/// One past the last block that is not a trailing heading.
pub(super) fn trailing_content_end(doc: &Doc) -> usize {
    let mut last = doc.blocks.len();
    while last > 0 && doc.blocks[last - 1].is_heading {
        last -= 1;
    }
    last
}

pub(super) fn is_label_start(doc: &Doc, i: usize) -> bool {
    content(doc, i) && rules::starts_with_note_label(&doc.blocks[i].text)
}

/// An explicit tail label: a note label, or a short "To be continued" ending with
/// only note text after it.
pub(super) fn is_tail_label(doc: &Doc, sigs: &[Vec<Signal>], i: usize, last: usize) -> bool {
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
pub(super) fn head_label_segments(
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
pub(super) const LABEL_WINDOW: usize = 12;

/// The end (exclusive) of a label's body: the sign-off line, or else the end of a
/// uniform run of bold, italic, underlined or centred blocks that the label starts.
pub(super) fn label_body_end(doc: &Doc, ctx: &ChapterCtx, i: usize, z: usize) -> Option<usize> {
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
pub(super) fn uniform_flag(b: &Block) -> Option<fn(&Block) -> bool> {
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
pub(super) fn label_body_segment(blocks: Vec<usize>, sigs: &[Vec<Signal>]) -> Segment {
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
pub(super) fn signoff_run(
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
pub(super) const MAX_PLAIN_AFTER_LABEL: usize = 3;

/// True when the blocks in `from..to` can all belong to the note above them: no
/// story, no quotation marks, and only a few blocks without author evidence.
pub(super) fn note_reaches(doc: &Doc, sigs: &[Vec<Signal>], from: usize, to: usize) -> bool {
    let quoted = |i: usize| !rules::quoted_spans(&doc.blocks[i].text).is_empty();
    let plain = (from..to).filter(|&i| !has_author_note(i, sigs)).count();
    plain <= MAX_PLAIN_AFTER_LABEL
        && (from..to).all(|i| has_author_note(i, sigs) || !(is_story(i, sigs) || quoted(i)))
}

/// Note evidence other than repetition, which story text can share.
pub(super) fn has_author_note(i: usize, sigs: &[Vec<Signal>]) -> bool {
    sigs[i].iter().any(|s| s.weight > 0 && s.family != "repeat")
}

/// Note labels at the tail, within the last `window` blocks. The label's block
/// through the end of the chapter is one segment, cut whatever the counters say.
/// It stops before the next label (judged separately), or at a divider after
/// which story resumes (that divider goes with the cut).
pub(super) fn tail_label_segments(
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
