//! Canadian spelling.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Spelling {
    Canadian,
    American,
}

/// Every pair of the list, both ways. Lines are "american canadian".
pub(super) fn spellings(to: Spelling) -> &'static HashMap<&'static str, &'static str> {
    type Both = [HashMap<&'static str, &'static str>; 2];
    static PAIRS: OnceLock<Both> = OnceLock::new();
    let both = PAIRS.get_or_init(|| {
        let pairs = || {
            include_str!("../../data/canadian.txt")
                .lines()
                .filter_map(|l| l.split_once(' '))
        };
        [pairs().collect(), pairs().map(|(a, c)| (c, a)).collect()]
    });
    &both[usize::from(to == Spelling::American)]
}

/// Words that say a "meter" after them is a length and not a device.
pub(super) const AMOUNTS: &[&str] = &[
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
    "twelve", "fifteen", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty",
    "ninety", "hundred", "thousand", "few", "several", "couple", "dozen", "square", "cubic", "per",
];

/// Words that say the same about a "meter" before them.
pub(super) const LENGTHS: &[&str] = &[
    "away", "from", "long", "high", "wide", "tall", "apart", "deep", "thick", "above", "below",
    "behind", "ahead",
];

/// The words of a block to spell the other way: their place and the new word. A word with a
/// capital inside a sentence is a name, and so is that word wherever else it has a capital:
/// Pearl Harbor and Ms. Gray keep theirs. A word inside an address, a link or code is left out.
pub(super) fn respellings(
    vis: &[Vis],
    counts: &HashMap<String, u32>,
    to: Spelling,
) -> Vec<(usize, usize, String)> {
    let pairs = spellings(to);
    let runs = letter_runs(vis);
    let mut out = Vec::new();
    for (i, r) in runs.iter().enumerate() {
        let edge =
            |c: Option<char>, bad: &str| c.is_some_and(|c| c.is_alphanumeric() || bad.contains(c));
        if edge(prev_char(vis, r.s), "'/@#._") || edge(next_char(vis, r.e), "/@_") {
            continue;
        }
        if vis[r.s..r.e].iter().any(|v| v.skip) {
            continue;
        }
        let word = text_of(vis, *r);
        let lower = word.to_ascii_lowercase();
        // The neighbour that one space or hyphen joins to this word.
        let beside = |a: Option<&Run>, b: Option<&Run>| -> String {
            match (a, b) {
                (Some(a), Some(b)) if b.s == a.e + 1 && matches!(vis[a.e].ch, ' ' | '-') => {
                    text_of(vis, if b.s == r.s { *a } else { *b }).to_ascii_lowercase()
                }
                _ => String::new(),
            }
        };
        let before = beside(i.checked_sub(1).map(|p| &runs[p]), Some(r));
        let after = beside(Some(r), runs.get(i + 1));
        let new = match lower.as_str() {
            "meter" | "meters" if to == Spelling::Canadian => {
                let digit = r.s >= 2
                    && matches!(vis[r.s - 1].ch, ' ' | '-')
                    && vis[r.s - 2].ch.is_ascii_digit();
                if !(digit
                    || AMOUNTS.contains(&before.as_str())
                    || LENGTHS.contains(&after.as_str()))
                {
                    continue;
                }
                if lower == "meter" {
                    "metre"
                } else {
                    "metres"
                }
            }
            // Latin.
            "rigor" if after == "mortis" => continue,
            _ => match pairs.get(lower.as_str()) {
                Some(new) => new,
                None => continue,
            },
        };
        let first_only = word[1..].chars().all(|c| c.is_ascii_lowercase());
        let new = if word == lower {
            new.to_string()
        } else if counts.contains_key(&capitalise(&lower)) {
            continue;
        } else if first_only && sentence_start(vis, r.s) {
            capitalise(new)
        } else if word.len() > 2 && word.chars().all(|c| c.is_ascii_uppercase()) {
            new.to_ascii_uppercase()
        } else {
            continue;
        };
        out.push((r.s, r.e, new));
    }
    out
}

/// One line of plain text, spelt as [`respellings`] would spell it in the book.
pub(super) fn respell_line(line: &str, counts: &HashMap<String, u32>, to: Spelling) -> String {
    let vis: Vec<Vis> = line
        .char_indices()
        .map(|(i, ch)| Vis {
            ch: if ch == '\u{2019}' { '\'' } else { ch },
            start: i,
            end: i + ch.len_utf8(),
            italic: false,
            skip: false,
        })
        .collect();
    let mut splices: Vec<Splice> = respellings(&vis, counts, to)
        .into_iter()
        .map(|(s, e, new)| (vis[s].start, vis[e - 1].end, new))
        .collect();
    apply_splices(line, &mut splices).unwrap_or_else(|| line.to_string())
}
