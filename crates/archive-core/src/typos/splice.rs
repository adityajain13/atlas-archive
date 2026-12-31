//! Puts new words into the markup and leaves the rest of it as it was.

use super::*;

/// A source splice: replace the bytes `start..end` with `text`.
pub(super) type Splice = (usize, usize, String);

/// Splices that change only the characters that differ between the visible text
/// `vis[s..e]` and `new`. Tags and entities outside those characters stay byte-identical.
pub(super) fn replacement_splices(
    vis: &[Vis],
    s: usize,
    e: usize,
    new: &str,
    out: &mut Vec<Splice>,
) {
    let old: Vec<char> = vis[s..e].iter().map(|v| v.ch).collect();
    let new_chars: Vec<char> = new.chars().collect();
    let shorter = old.len().min(new_chars.len());
    let mut p = 0usize;
    while p < shorter && old[p] == new_chars[p] {
        p += 1;
    }
    let mut q = 0usize;
    while q < shorter - p && old[old.len() - 1 - q] == new_chars[new_chars.len() - 1 - q] {
        q += 1;
    }
    let old_mid = old.len() - p - q;
    let new_mid: String = new_chars[p..new_chars.len() - q].iter().collect();
    let first = s + p;
    if old_mid == 0 {
        if new_mid.is_empty() || vis.is_empty() {
            return;
        }
        // Insert after the character before the change, which keeps the text in its own node.
        let at = if first > 0 {
            vis[first - 1].end
        } else {
            vis[first].start
        };
        out.push((at, at, escape_text(&new_mid)));
        return;
    }
    for (k, v) in vis[first..first + old_mid].iter().enumerate() {
        let text = if k == 0 {
            escape_text(&new_mid)
        } else {
            String::new()
        };
        if v.start == v.end && text.is_empty() {
            continue;
        }
        out.push((v.start, v.end, text));
    }
}

/// Escapes new text for a text node. Entities already in the source are not touched.
pub(super) fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// Applies non-overlapping splices to `src`. `None` when the splices overlap or
/// would cut a character in half.
pub(super) fn apply_splices(src: &str, splices: &mut [Splice]) -> Option<String> {
    splices.sort_by_key(|s| (s.0, s.1));
    let mut out = String::with_capacity(src.len() + 64);
    let mut at = 0usize;
    for (s, e, text) in splices.iter() {
        if *s < at || *e < *s {
            return None;
        }
        out.push_str(src.get(at..*s)?);
        out.push_str(text);
        at = *e;
    }
    out.push_str(src.get(at..)?);
    Some(out)
}

/// The text a block would show if the given visible spans were replaced.
pub(super) fn text_after(vis: &[Vis], spans: &[(usize, usize)], new: &str) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    let mut k = 0usize;
    while i < vis.len() {
        if k < spans.len() && spans[k].0 == i {
            out.push_str(new);
            i = spans[k].1;
            k += 1;
        } else {
            out.push(vis[i].ch);
            i += 1;
        }
    }
    out
}

/// Whole-word matches of `old` in a block: not inside a longer word. An apostrophe or
/// hyphen joins words only when letters sit on both of its sides.
pub(super) fn find_matches(vis: &[Vis], old: &[char], whole: bool) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let n = old.len();
    if n == 0 || n > vis.len() {
        return found;
    }
    let mut i = 0usize;
    while i + n <= vis.len() {
        let hit = vis[i..i + n].iter().zip(old).all(|(v, c)| v.ch == *c);
        if hit && (!whole || whole_word_edges(vis, i, i + n)) {
            found.push((i, i + n));
            i += n;
        } else {
            i += 1;
        }
    }
    found
}

pub(super) fn whole_word_edges(vis: &[Vis], s: usize, e: usize) -> bool {
    let left_ok = match s.checked_sub(1).map(|p| vis[p].ch) {
        None => true,
        Some(c) if c == '\'' || c == '-' => !(s >= 2 && vis[s - 2].ch.is_alphabetic()),
        Some(c) => !c.is_alphanumeric(),
    };
    let right_ok = match vis.get(e).map(|v| v.ch) {
        None => true,
        Some(c) if c == '\'' || c == '-' => !vis.get(e + 1).is_some_and(|v| v.ch.is_alphabetic()),
        Some(c) => !c.is_alphanumeric(),
    };
    left_ok && right_ok
}

/// Normalises a query from the reader: curly apostrophes, and any run of whitespace
/// becomes one space.
pub(super) fn normalize_query(text: &str) -> Vec<char> {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    joined
        .chars()
        .map(|c| if c == '\u{2019}' { '\'' } else { c })
        .collect()
}

/// Every whole-word match in the chapter. With `new` given, the splices are added to
/// `out`; a block the edit would leave blank is skipped. Returns the places changed.
pub(super) fn everywhere_in(
    src: &str,
    old: &[char],
    new: Option<&str>,
    out: &mut Vec<Splice>,
) -> usize {
    let mut total = 0usize;
    for block in block_vis(src) {
        let matches = find_matches(&block.vis, old, true);
        if matches.is_empty() {
            continue;
        }
        if let Some(new) = new {
            if text_after(&block.vis, &matches, new).trim().is_empty() {
                continue;
            }
            for &(s, e) in &matches {
                replacement_splices(&block.vis, s, e, new, out);
            }
        }
        total += matches.len();
    }
    total
}

pub(super) fn apply_everywhere(
    cur: &mut [Option<String>],
    old: &[char],
    new: &str,
    problems: &mut Vec<String>,
) -> usize {
    let mut total = 0usize;
    for (ci, slot) in cur.iter_mut().enumerate() {
        let Some(src) = slot.clone() else { continue };
        let mut splices = Vec::new();
        let n = everywhere_in(&src, old, Some(new), &mut splices);
        if n == 0 {
            continue;
        }
        match apply_splices(&src, &mut splices).filter(|s| still_valid(&src, s)) {
            Some(text) => {
                *slot = Some(text);
                total += n;
            }
            None => problems.push(format!(
                "chapter {} was left unchanged by an edit: it would break the markup",
                ci + 1
            )),
        }
    }
    total
}

/// The one match a sentence edit means: the nth in its chapter, else the only one in the book.
pub(super) fn apply_sentence(
    cur: &mut [Option<String>],
    edit: &Edit,
    old: &[char],
    problems: &mut Vec<String>,
) -> usize {
    let sentence_hits = |src: &str| -> Vec<(usize, usize, usize)> {
        block_vis(src)
            .iter()
            .enumerate()
            .flat_map(|(bi, b)| {
                find_matches(&b.vis, old, false)
                    .into_iter()
                    .map(move |(s, e)| (bi, s, e))
            })
            .collect()
    };
    let mut chosen: Option<(usize, usize, usize, usize)> = None;
    if let Some(Some(src)) = cur.get(edit.chapter) {
        if let Some(&(bi, s, e)) = sentence_hits(src).get(edit.nth) {
            chosen = Some((edit.chapter, bi, s, e));
        }
    }
    if chosen.is_none() {
        let mut all = Vec::new();
        for (ci, slot) in cur.iter().enumerate() {
            if let Some(src) = slot {
                for (bi, s, e) in sentence_hits(src) {
                    all.push((ci, bi, s, e));
                }
            }
        }
        if all.len() == 1 {
            chosen = Some(all[0]);
        }
    }
    let Some((ci, bi, s, e)) = chosen else {
        return 0;
    };
    let Some(src) = cur[ci].clone() else {
        return 0;
    };
    let blocks = block_vis(&src);
    let vis = &blocks[bi].vis;
    if text_after(vis, &[(s, e)], &edit.new).trim().is_empty() {
        return 0;
    }
    let mut splices = Vec::new();
    replacement_splices(vis, s, e, &edit.new, &mut splices);
    match apply_splices(&src, &mut splices).filter(|t| still_valid(&src, t)) {
        Some(text) => {
            cur[ci] = Some(text);
            1
        }
        None => {
            problems.push(format!(
                "chapter {} was left unchanged by an edit: it would break the markup",
                ci + 1
            ));
            0
        }
    }
}
