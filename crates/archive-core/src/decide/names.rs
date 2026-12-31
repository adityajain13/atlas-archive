//! Lines that only name something: the chapter, the story, or the author who signs off.

use super::*;

/// Short lines that close or open many chapters alike: one to three words, at most
/// 20 characters, all capitals or starting with a dash or tilde. A line counts when it
/// sits in the first or last 12 blocks of at least three chapters. Keyed by the
/// lowercase text.
pub fn shared_signoffs(docs: &[Doc]) -> HashSet<String> {
    let mut seen: std::collections::HashMap<String, HashSet<usize>> =
        std::collections::HashMap::new();
    for (ci, doc) in docs.iter().enumerate() {
        let n = doc.blocks.len();
        for (i, b) in doc.blocks.iter().enumerate() {
            let edge = i < 12 || i + 12 >= n;
            if edge && !b.is_heading && !b.is_divider && signoff_shape(&b.text) {
                seen.entry(b.text.to_lowercase()).or_default().insert(ci);
            }
        }
    }
    seen.into_iter()
        .filter(|(_, chapters)| chapters.len() >= 3)
        .map(|(text, _)| text)
        .collect()
}

/// The shape of a sign-off: one to three words, 20 characters or fewer, and either
/// all capitals or a leading dash or tilde.
pub(super) fn signoff_shape(text: &str) -> bool {
    let words = text.split_whitespace().count();
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    let caps = !letters.is_empty() && letters.iter().all(|c| c.is_uppercase());
    (1..=3).contains(&words)
        && text.chars().count() <= 20
        && (caps || text.starts_with('-') || text.starts_with('~'))
}

/// Keys that name the author: the full name, and the initials of the name's words
/// with or without "of" and "the". Letters only, lowercased.
pub(super) fn author_keys(authors: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for name in authors {
        let words: Vec<String> = name
            .split(|c: char| !c.is_alphanumeric())
            .flat_map(split_camel)
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() {
            continue;
        }
        let full: String = words.concat().to_lowercase();
        out.push(full);
        let initials: String = words
            .iter()
            .filter_map(|w| w.chars().next())
            .flat_map(|c| c.to_lowercase())
            .collect();
        out.push(initials);
        let skipped: String = words
            .iter()
            .filter(|w| !matches!(w.to_lowercase().as_str(), "of" | "the"))
            .filter_map(|w| w.chars().next())
            .flat_map(|c| c.to_lowercase())
            .collect();
        out.push(skipped);
    }
    out.retain(|k| !k.is_empty());
    out
}

/// Splits a word at lower-to-upper case changes, so "JaneDoe" gives two words.
pub(super) fn split_camel(word: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for c in word.chars() {
        if c.is_uppercase() && prev_lower && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        prev_lower = c.is_lowercase();
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// True when a block is a sign-off: its letters are the author's name or initials,
/// or it is one of the lines shared across chapters.
pub(super) fn is_signoff(doc: &Doc, ctx: &ChapterCtx, i: usize) -> bool {
    let b = &doc.blocks[i];
    if !content(doc, i) || !signoff_shape(&b.text) {
        return false;
    }
    if ctx.signoffs.contains(&b.text.to_lowercase()) {
        return true;
    }
    let key: String = b
        .text
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    author_keys(ctx.authors).contains(&key)
}

/// Letters and digits only, lowercased: quotes, punctuation, spacing and case drop out.
pub(super) fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

pub(super) const ONES: [&str; 10] = [
    "", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];

pub(super) const TEENS: [&str; 10] = [
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];

pub(super) const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// The forms a chapter number can take in a label: digits, and words up to ninety-nine.
pub(super) fn number_forms(k: usize) -> Vec<String> {
    let mut out = vec![k.to_string()];
    if (1..=99).contains(&k) {
        let word = if k < 10 {
            ONES[k].to_string()
        } else if k < 20 {
            TEENS[k - 10].to_string()
        } else {
            format!("{}{}", TENS[k / 10], ONES[k % 10])
        };
        out.push(word);
    }
    out
}

/// Strips a leading "Chapter N", "Episode N" or "Part N" from compacted text, when a number follows.
pub(super) fn strip_number_label(c: &str) -> &str {
    for label in ["chapter", "episode", "part"] {
        let Some(rest) = c.strip_prefix(label) else {
            continue;
        };
        let digits = rest.chars().take_while(|ch| ch.is_ascii_digit()).count();
        if digits > 0 {
            return &rest[digits..];
        }
        let best = (1..=99)
            .flat_map(number_forms)
            .filter(|w| !w.is_empty() && rest.starts_with(w.as_str()))
            .max_by_key(|w| w.len());
        if let Some(w) = best {
            return &rest[w.len()..];
        }
    }
    c
}

/// Removes a numbering prefix from a heading title: "N.", "N:", "N -" or
/// "Chapter N :". Only the title is stripped, never the block it is compared with.
pub(super) fn strip_title_prefix(title: &str) -> &str {
    static PREFIX: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = PREFIX.get_or_init(|| {
        Regex::new(r"(?i)^\s*(?:chapter\s+\d+\s*[:.\-\x{2013}]|\d+\s*[.:\-\x{2013}])\s*").unwrap()
    });
    match re.find(title) {
        Some(m) => &title[m.end()..],
        None => title,
    }
}

/// A block that only repeats the chapter heading: the title, the title without its
/// leading "Chapter N", or just "Chapter N", "Episode N" or "Part N" with the
/// chapter's own number (counted from 1 over the book).
pub(super) fn repeats_heading(text: &str, title: &str, chapter_number: usize) -> bool {
    let block = compact(text);
    if block.is_empty() {
        return false;
    }
    let full = compact(title);
    let bare = compact(strip_title_prefix(title));
    if block == full || block == strip_number_label(&full) || block == bare {
        return true;
    }
    ["chapter", "episode", "part"].iter().any(|label| {
        block
            .strip_prefix(*label)
            .is_some_and(|rest| number_forms(chapter_number).iter().any(|f| f == rest))
    })
}

/// "Chapter Nine: The Harbour", or the chapter's own title.
pub(super) fn is_chapter_name(text: &str, ctx: &ChapterCtx) -> bool {
    static NAME: OnceLock<Regex> = OnceLock::new();
    let re = NAME.get_or_init(|| {
        Regex::new(r"(?i)^\W*(\d+\W+)?(chapter|part|book|act|episode|prologue|epilogue|interlude)\b|,\s*chapter\s+\w+$")
            .expect("valid pattern")
    });
    let (line, title) = (compact(text), compact(ctx.title));
    text.split_whitespace().count() <= 16
        && (re.is_match(text)
            || (!title.is_empty() && (line.contains(&title) || title.contains(&line))))
}
