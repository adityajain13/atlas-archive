//! The parts of a chapter as the report lists them, each with its category, its reasons and its answer.

use super::*;

/// Builds the items for one segment, after translation handling and answers.
pub(super) fn build_items(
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
pub(super) fn make_item(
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
pub(super) fn apply_answer(item: &mut Item, answers: &Answers) {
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
pub(super) fn orphan_items(
    doc: &Doc,
    ctx: &ChapterCtx,
    segments: &[Segment],
    items: &[Item],
) -> Vec<Item> {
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
pub(super) fn note_only(doc: &Doc, ctx: &ChapterCtx, sigs: &[Vec<Signal>]) -> Option<ChapterPlan> {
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

pub(super) fn best_category(sigs: &[&Signal]) -> Category {
    sigs.iter()
        .filter(|s| s.weight > 0)
        .max_by_key(|s| s.weight)
        .map(|s| s.category)
        .unwrap_or(Category::AuthorNote)
}

pub(super) fn reasons_of(sigs: &[&Signal]) -> Vec<String> {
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
