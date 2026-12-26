//! Finds edge text that repeats across chapters, such as the same sign-off
//! pasted at the end of every chapter.
//!
//! Operates on edge blocks (the same zones the rules use), skipping dividers,
//! headings and lines under five words. Two blocks are the same when the token
//! Jaccard similarity is at least 0.85. A group that appears in three or more
//! chapters marks each of its members.

use crate::blocks::Doc;
use crate::decide::zone_len;
use crate::Options;
use std::collections::HashSet;

pub const MIN_SIMILARITY: f64 = 0.85;
pub const MIN_CHAPTERS: usize = 3;
pub const MIN_WORDS: usize = 5;

struct Candidate {
    chapter: usize,
    block: usize,
    tokens: HashSet<String>,
}

/// Returns, for each chapter, the indexes of its blocks that repeat elsewhere.
pub fn find(docs: &[Doc], options: &Options) -> Vec<HashSet<usize>> {
    let mut cands: Vec<Candidate> = Vec::new();
    for (ci, doc) in docs.iter().enumerate() {
        let n = doc.blocks.len();
        let z = zone_len(n, options);
        let mut idx: Vec<usize> = (0..z).chain(n.saturating_sub(z)..n).collect();
        idx.sort_unstable();
        idx.dedup();
        for i in idx {
            let b = &doc.blocks[i];
            if b.is_divider || b.is_heading || b.words < MIN_WORDS {
                continue;
            }
            cands.push(Candidate {
                chapter: ci,
                block: i,
                tokens: tokens(&b.text),
            });
        }
    }

    // Union-find over similar pairs.
    let mut parent: Vec<usize> = (0..cands.len()).collect();
    for i in 0..cands.len() {
        for j in (i + 1)..cands.len() {
            if jaccard(&cands[i].tokens, &cands[j].tokens) >= MIN_SIMILARITY {
                union(&mut parent, i, j);
            }
        }
    }

    let mut groups: std::collections::HashMap<usize, Vec<usize>> = Default::default();
    for i in 0..cands.len() {
        let root = find_root(&mut parent, i);
        groups.entry(root).or_default().push(i);
    }

    let mut out: Vec<HashSet<usize>> = vec![HashSet::new(); docs.len()];
    for members in groups.values() {
        let chapters: HashSet<usize> = members.iter().map(|&m| cands[m].chapter).collect();
        if chapters.len() < MIN_CHAPTERS {
            continue;
        }
        for &m in members {
            out[cands[m].chapter].insert(cands[m].block);
        }
    }
    out
}

fn tokens(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
        .collect()
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    let inter = a.intersection(b).count() as f64;
    let union = (a.len() + b.len()) as f64 - inter;
    if union == 0.0 {
        0.0
    } else {
        inter / union
    }
}

fn find_root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let ra = find_root(parent, a);
    let rb = find_root(parent, b);
    if ra != rb {
        parent[rb] = ra;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::parse;

    /// A chapter with one candidate line and filler that differs per chapter.
    fn doc(id: usize, text: &str) -> Doc {
        // A heading is never a candidate, so it cannot repeat across chapters.
        // The filler paragraphs keep the edge zone (40% of blocks) large enough.
        let filler: String = (0..6)
            .map(|i| format!("<p>Chapter{id} filler{i} has unique story words here.</p>"))
            .collect();
        parse(&format!("<h2>Chapter</h2><p>{text}</p>{filler}"))
    }

    #[test]
    fn same_sign_off_in_three_chapters_is_marked() {
        let line = "Thanks for reading, please leave a review if you enjoyed it.";
        let docs = vec![doc(1, line), doc(2, line), doc(3, line)];
        let out = find(&docs, &Options::default());
        assert!(out.iter().all(|s| s.contains(&1)));
    }

    #[test]
    fn two_chapters_are_not_enough() {
        let line = "Thanks for reading, please leave a review if you enjoyed it.";
        let docs = vec![
            doc(1, line),
            doc(2, line),
            doc(
                3,
                "A different ending altogether here, nothing alike at all.",
            ),
        ];
        let out = find(&docs, &Options::default());
        assert!(out.iter().all(|s| s.is_empty()));
    }

    #[test]
    fn short_lines_are_ignored() {
        let docs = vec![
            doc(1, "Thanks all!"),
            doc(2, "Thanks all!"),
            doc(3, "Thanks all!"),
        ];
        let out = find(&docs, &Options::default());
        assert!(out.iter().all(|s| s.is_empty()));
    }
}
