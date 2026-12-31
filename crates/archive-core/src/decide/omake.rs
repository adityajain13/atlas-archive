//! Omakes: the little parodies some authors put after a chapter.

use super::*;

/// How far into a chapter an omake must start, in tenths of its words. Before that the
/// chapter itself is one, and is what the person came to read.
pub(super) const OMAKE_AFTER_TENTHS: usize = 3;

/// A heading of an omake is a short line.
pub(super) const OMAKE_HEAD_WORDS: usize = 14;

/// Whether a block opens an omake: "Omake", "Omake 2: The Duck", "Bonus omake!". A line that
/// talks about omakes ("Omakes will be back next week") does not.
pub(super) fn opens_omake(b: &Block) -> bool {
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
pub(super) fn omake_segment(doc: &Doc, claimed: &mut [bool]) -> Option<Segment> {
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
