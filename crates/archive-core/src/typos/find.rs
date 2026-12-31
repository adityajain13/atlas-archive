//! Looks for slips in a block of text.

use super::*;

/// A fix found in one block, before any answer is applied.
pub(super) struct Found {
    pub(super) kind: FixKind,
    pub(super) s: usize,
    pub(super) e: usize,
    pub(super) new: String,
    pub(super) sure: bool,
}

/// Claims visible characters for a fix. Returns false when any is already claimed:
/// one place gets at most one fix, and earlier rules win.
pub(super) fn claim(claimed: &mut [bool], s: usize, e: usize) -> bool {
    if claimed[s..e].iter().any(|&c| c) {
        return false;
    }
    for c in &mut claimed[s..e] {
        *c = true;
    }
    true
}

pub(super) fn capitalise(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

pub(super) fn find_fixes(vis: &[Vis], counts: &HashMap<String, u32>) -> Vec<Found> {
    let mut claimed = vec![false; vis.len()];
    // 0. A character written as its code, such as `&quot;` in the text itself. This is
    // damage in any language, so it does not wait for the block to look like English.
    let mut found = broken_codes(vis, &mut claimed);
    if vis.is_empty() || !mostly_known(vis) {
        return found;
    }
    let toks = tokens(vis);

    // 1. Doubled word: "the the". Not when three or more repeat in a row.
    for i in 0..toks.len().saturating_sub(1) {
        let (a, b) = (&toks[i], &toks[i + 1]);
        if !one_space_between(vis, a.e, b.s) || !b.lower || a.text.to_ascii_lowercase() != b.text {
            continue;
        }
        let sure = if DOUBLED_FIX.contains(&b.text.as_str()) {
            true
        } else if DOUBLED_ASK.contains(&b.text.as_str()) {
            false
        } else {
            continue;
        };
        let touches_before = i > 0
            && one_space_between(vis, toks[i - 1].e, a.s)
            && toks[i - 1].text.eq_ignore_ascii_case(&a.text);
        let touches_after = i + 2 < toks.len()
            && one_space_between(vis, b.e, toks[i + 2].s)
            && toks[i + 2].text.eq_ignore_ascii_case(&b.text);
        if touches_before || touches_after || (!sure && meant_twice(vis, &toks, i)) {
            continue;
        }
        if claim(&mut claimed, a.s, b.e) {
            // The first word keeps its capital, so "The the" becomes "The".
            let slip = (!sure).then(|| slip_of(vis, &toks, i)).flatten();
            found.push(Found {
                kind: FixKind::Doubled,
                s: a.s,
                e: b.e,
                new: slip.unwrap_or_else(|| a.text.clone()),
                sure,
            });
        }
    }

    // 2. Known misspelling, lower case, or a capital that starts a sentence.
    for (index, t) in toks.iter().enumerate() {
        if t.text.len() < 4 || odd_words_near(vis, &toks, index, counts) > 1 {
            continue;
        }
        if !(t.lower || (t.cap && sentence_start(vis, t.s))) {
            continue;
        }
        let lower = t.text.to_ascii_lowercase();
        let Some(right) = lists().misspelt.find(&lower) else {
            continue;
        };
        // A name is not a mistake. One that only ever starts a sentence cannot be told from
        // a word, so a capital needs a longer word that the book has once.
        if counts.contains_key(&capitalise(&lower))
            || (t.cap && (lower.len() < 6 || counts.get(&lower).copied() != Some(1)))
        {
            continue;
        }
        let new = if t.cap {
            capitalise(right)
        } else {
            right.to_string()
        };
        if claim(&mut claimed, t.s, t.e) {
            found.push(Found {
                kind: FixKind::Misspelt,
                s: t.s,
                e: t.e,
                new,
                sure: true,
            });
        }
    }

    // 3 and 5. Run-together word (sure) and one-letter-off spelling (asked).
    for (index, t) in toks.iter().enumerate() {
        if !t.lower || t.italic || t.text.len() < 4 {
            continue;
        }
        let w = t.text.as_str();
        if is_known(w)
            || lists().misspelt.find(w).is_some()
            || counts.get(&t.text).copied() != Some(1)
        {
            continue;
        }
        let near = near_common(w);
        let fix = match split_once(w) {
            Some((a, b)) if near.is_empty() => Some((FixKind::Stuck, format!("{a} {b}"), true)),
            // The spelling question replaces a run-together fix when there is one near word.
            Some(_) if near.len() == 1 => spelling_ok(vis, &toks, index, 4)
                .then(|| (FixKind::Spelling, near[0].clone(), false)),
            Some(_) => None,
            None if near.len() == 1 => spelling_ok(vis, &toks, index, 5)
                .then(|| (FixKind::Spelling, near[0].clone(), false)),
            None => None,
        };
        if let Some((kind, new, sure)) = fix {
            // Two words run together are sure enough to pass one odd neighbour.
            if left_alone(vis, &toks, index, &new, usize::from(sure), counts) {
                continue;
            }
            if claim(&mut claimed, t.s, t.e) {
                found.push(Found {
                    kind,
                    s: t.s,
                    e: t.e,
                    new,
                    sure,
                });
            }
        }
    }

    // 4. Missing space after a mark: "Hello,world", "word.Word".
    for m in 0..vis.len() {
        let mark = vis[m].ch;
        if !matches!(mark, ',' | ';' | '!' | '?' | '.') {
            continue;
        }
        let mut l = m;
        while l > 0 && vis[l - 1].ch.is_ascii_alphabetic() {
            l -= 1;
        }
        let mut r = m + 1;
        while r < vis.len() && vis[r].ch.is_ascii_alphabetic() {
            r += 1;
        }
        // "&name;" is a code this file does not know, not a word and a semicolon.
        if mark == ';' && follows_ampersand(vis, l) {
            continue;
        }
        if m - l < 2 || r - (m + 1) < 2 || vis[l..r].iter().any(|v| v.skip) {
            continue;
        }
        if !spacing_edges_ok(vis, l, r) {
            continue;
        }
        let left = text_of(vis, Run { s: l, e: m });
        let right = text_of(vis, Run { s: m + 1, e: r });
        let left_lower = left.to_ascii_lowercase();
        let right_lower = right.to_ascii_lowercase();
        let ok = if mark == '.' {
            left.chars().all(|c| c.is_ascii_lowercase())
                && right.starts_with(|c: char| c.is_ascii_uppercase())
                && right.chars().skip(1).all(|c| c.is_ascii_lowercase())
                && is_known(&left_lower)
                && is_known(&right_lower)
        } else {
            is_known(&left_lower) && is_known(&right_lower)
        };
        if ok && claim(&mut claimed, l, r) {
            found.push(Found {
                kind: FixKind::Spacing,
                s: l,
                e: r,
                new: format!("{left}{mark} {right}"),
                sure: true,
            });
        }
    }
    found
}

/// The longest code looked for after an ampersand, its semicolon left out.
pub(super) const CODE_MAX: usize = 8;

/// Finds characters that the text shows as their code: "&quot;", "&#39;", "&amp;quot;",
/// also with one space after the ampersand. Each becomes the character it stands for.
/// They are listed as spacing fixes, so that older apps can still read a synced list.
pub(super) fn broken_codes(vis: &[Vis], claimed: &mut [bool]) -> Vec<Found> {
    let mut found = Vec::new();
    let mut i = 0usize;
    while i < vis.len() {
        let mut hit = None;
        if vis[i].ch == '&' {
            // "&amp;quot;" is a code written twice over: read on while each one gives "&".
            let mut at = i;
            while let Some((ch, end)) = code_at(vis, at) {
                hit = Some((ch, end));
                if ch != '&' {
                    break;
                }
                at = end - 1;
            }
        }
        let Some((ch, end)) = hit else {
            i += 1;
            continue;
        };
        if !vis[i..end].iter().any(|v| v.skip) && claim(claimed, i, end) {
            found.push(Found {
                kind: FixKind::Spacing,
                s: i,
                e: end,
                new: ch.to_string(),
                sure: true,
            });
        }
        i = end;
    }
    found
}

/// Reads one code whose ampersand is at `at`; when `at` is the semicolon of a code just
/// read, that code stood for the ampersand. Returns the character and the end.
pub(super) fn code_at(vis: &[Vis], at: usize) -> Option<(char, usize)> {
    let mut s = at + 1;
    if vis.get(at)?.ch == '&' && vis.get(s)?.ch == ' ' {
        s += 1;
    }
    let len = vis[s.min(vis.len())..]
        .iter()
        .take(CODE_MAX + 1)
        .position(|v| v.ch == ';')?;
    let body: String = vis[s..s + len].iter().map(|v| v.ch).collect();
    let (ch, _) = entity_at(&format!("&{body};"))?;
    let ch = if ch.is_whitespace() { ' ' } else { ch };
    (!ch.is_control()).then_some((ch, s + len + 1))
}

/// Whether the letters that start at `l` come right after "&" or "& ".
pub(super) fn follows_ampersand(vis: &[Vis], l: usize) -> bool {
    match prev_char(vis, l) {
        Some('&') => true,
        Some(' ') => prev_char(vis, l - 1) == Some('&'),
        _ => false,
    }
}

/// The letters either side of a mark must not be part of a longer dotted, slashed or
/// address-like thing.
pub(super) fn spacing_edges_ok(vis: &[Vis], l: usize, r: usize) -> bool {
    let before_ok = match prev_char(vis, l) {
        None => true,
        Some('.') => !(l >= 2 && vis[l - 2].ch.is_alphanumeric()),
        Some(c) => !(c.is_alphanumeric() || "/@#-'".contains(c)),
    };
    let after_ok = match next_char(vis, r) {
        None => true,
        Some('.') => !(r + 1 < vis.len() && vis[r + 1].ch.is_alphanumeric()),
        Some(c) => !(c.is_alphanumeric() || "/@#-'".contains(c)),
    };
    before_ok && after_ok
}
