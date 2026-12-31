//! The second look at both ends of a chapter, for notes the rules let through.

use super::*;

/// From this chance a block next to a cut note, that also speaks as an author, goes with it.
pub(super) const GOES_WITH: f64 = 0.8;

/// From this chance such a block at the edge of a chapter is worth a question.
pub(super) const WORTH_ASKING: f64 = 0.6;

/// A line this short, next to a note, needs no "I" or "you" to be more of it.
pub(super) const SHORT_LINE: usize = 10;

/// The most blocks between two pieces of a note that are taken for more of it.
pub(super) const GAP: usize = 3;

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

pub(super) fn edge_item(
    doc: &Doc,
    ctx: &ChapterCtx,
    run: &[usize],
    held: &[Option<&Item>],
) -> Item {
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
