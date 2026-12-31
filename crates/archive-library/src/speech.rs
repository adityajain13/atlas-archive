//! A book as it is read aloud: every chapter in short pieces, each with its place in the reader's
//! text. Nothing of the story is changed or left out; only signs that a voice would stumble over are
//! made plain.

use crate::error::Result;
use crate::reader_search::fold_block;
use crate::Library;
use serde::Serialize;

/// Longest piece spoken at once, in code points. A longer sentence is cut at a comma or a space.
const LONGEST: usize = 320;
/// A full stop after one of these is no end of a sentence.
const SHORT: [&str; 14] = [
    "mr", "mrs", "ms", "mx", "dr", "st", "prof", "sr", "jr", "vs", "lt", "sgt", "capt", "gen",
];

/// One piece. An empty text is a rest: a line that only parts two scenes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub block: usize,
    #[serde(rename = "char")]
    pub ch: usize,
    pub len: usize,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpokenChapter {
    pub title: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Spoken {
    pub fic: i64,
    pub title: String,
    pub author: String,
    pub cover: String,
    pub chapters: Vec<SpokenChapter>,
}

fn is_closer(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '\u{201D}' | '\u{2019}' | ')' | ']' | '*' | '_'
    )
}

fn is_opener(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '\u{201C}' | '\u{2018}' | '(' | '[' | '*' | '_'
    )
}

/// Whether the sentence that ends with the stop at `i` really ends there.
fn ends(chars: &[char], i: usize, next: usize) -> bool {
    let after = chars[next..].iter().find(|c| !is_opener(**c));
    // "What?" she asked. The sentence goes on.
    if after.is_some_and(|c| c.is_lowercase()) {
        return false;
    }
    if chars[i] != '.' {
        return true;
    }
    let word: String = chars[..i]
        .iter()
        .rev()
        .take_while(|c| c.is_alphabetic())
        .collect();
    let word: String = word.chars().rev().collect::<String>().to_lowercase();
    // An initial, as in J. Quill, but not the word I.
    let initial = word.chars().count() == 1 && word != "i" && i > 0 && chars[i - 1].is_uppercase();
    !initial && !SHORT.contains(&word.as_str())
}

/// The pieces of one block, as ranges of code points.
fn split(chars: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut i = 0;
    while i < chars.len() {
        if matches!(chars[i], '.' | '!' | '?' | '\u{2026}') {
            let stop = i;
            while i + 1 < chars.len() && matches!(chars[i + 1], '.' | '!' | '?' | '\u{2026}') {
                i += 1;
            }
            while i + 1 < chars.len() && is_closer(chars[i + 1]) {
                i += 1;
            }
            let next = i + 1;
            if next < chars.len() && chars[next].is_whitespace() && ends(chars, stop, next + 1) {
                out.push((from, next));
                from = next;
            }
        }
        i += 1;
    }
    out.push((from, chars.len()));
    out.into_iter()
        .flat_map(|(a, b)| shorten(chars, a, b))
        .collect()
}

fn shorten(chars: &[char], mut a: usize, b: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    while b - a > LONGEST {
        let end = a + LONGEST;
        let half = a + LONGEST / 2;
        let cut = (half..end)
            .rev()
            .find(|&i| matches!(chars[i], ',' | ';' | ':' | '\u{2014}' | '\u{2013}'))
            .or_else(|| (half..end).rev().find(|&i| chars[i].is_whitespace()))
            .map_or(end, |i| i + 1);
        out.push((a, cut));
        a = cut;
    }
    out.push((a, b));
    out
}

/// The words of a piece as the voice gets them. Empty when there is nothing to say.
fn plain(piece: &[char]) -> String {
    if !piece.iter().any(|c| c.is_alphanumeric()) {
        return String::new();
    }
    let mut out = String::with_capacity(piece.len());
    for &c in piece {
        match c {
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201C}' | '\u{201D}' => out.push('"'),
            '\u{2014}' | '\u{2013}' => out.push_str(", "),
            '\u{2026}' => out.push_str("..."),
            '*' | '_' | '~' | '#' | '|' | '<' | '>' | '=' | '^' | '`' => out.push(' '),
            '\u{200B}'..='\u{200F}' | '\u{FEFF}' | '\u{AD}' => {}
            c => out.push(c),
        }
    }
    out.split_whitespace()
        .map(|w| {
            if w.contains("://") || w.starts_with("www.") {
                "a link"
            } else {
                w
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" ,", ",")
}

/// The letters and digits of a title, without "Chapter 3:" before it.
fn bare(title: &str) -> String {
    let folded: String = fold_block(title).chars.into_iter().collect();
    folded
        .replace("chapter", " ")
        .chars()
        .filter(|c| c.is_alphabetic())
        .collect()
}

fn chapter(title: &str, blocks: &[String]) -> SpokenChapter {
    let mut lines = Vec::new();
    let want = bare(title);
    let said = want.is_empty()
        || blocks
            .iter()
            .take(2)
            .any(|b| b.chars().count() <= title.chars().count() + 24 && bare(b) == want);
    if !said {
        lines.push(Line {
            block: 0,
            ch: 0,
            len: 0,
            text: plain(&title.chars().collect::<Vec<_>>()),
        });
    }
    for (block, text) in blocks.iter().enumerate() {
        let chars: Vec<char> = text.chars().collect();
        if chars.iter().all(|c| c.is_whitespace()) {
            continue;
        }
        for (a, b) in split(&chars) {
            let a = a + chars[a..b].iter().take_while(|c| c.is_whitespace()).count();
            if a >= b {
                continue;
            }
            lines.push(Line {
                block,
                ch: a,
                len: b - a,
                text: plain(&chars[a..b]),
            });
        }
    }
    SpokenChapter {
        title: title.to_string(),
        lines,
    }
}

impl Library {
    /// The whole book for reading aloud, from its clean copy.
    pub fn spoken(&self, id: i64) -> Result<Spoken> {
        let fic = self.get_fic(id)?.fic;
        let chapters = self.with_book(id, |book| {
            (0..book.chapter_count())
                .map(|c| Ok(chapter(&book.title(c), &book.blocks(c)?)))
                .collect::<Result<Vec<_>>>()
        })?;
        Ok(Spoken {
            fic: id,
            title: fic.title,
            author: fic.author,
            cover: fic.cover,
            chapters,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(text: &str) -> Vec<String> {
        let c = chapter("", &[text.to_string()]);
        // Every piece is where it says it is.
        let chars: Vec<char> = text.chars().collect();
        for l in &c.lines {
            assert!(l.ch + l.len <= chars.len());
        }
        c.lines.into_iter().map(|l| l.text).collect()
    }

    #[test]
    fn a_block_is_said_a_sentence_at_a_time() {
        assert_eq!(
            pieces("Mr. Vale lit it. \u{201C}Who?\u{201D} asked Ila. \u{201C}Me!\u{201D} J. Quill waved\u{2014}twice."),
            [
                "Mr. Vale lit it.",
                "\"Who?\" asked Ila.",
                "\"Me!\"",
                "J. Quill waved, twice."
            ]
        );
        assert_eq!(
            pieces("It was I. Nobody else\u{2026} He left."),
            ["It was I.", "Nobody else...", "He left."]
        );
        assert_eq!(pieces("No stop at all"), ["No stop at all"]);
        assert_eq!(pieces("*** ~ ***"), [""], "a rest between scenes");
        assert_eq!(
            pieces("*Softly* he went. See https://example.com/x now."),
            ["Softly he went.", "See a link now."]
        );
    }

    #[test]
    fn a_long_sentence_is_cut_where_a_reader_would_breathe() {
        let long = "the lamps went out along the quay, ".repeat(30);
        let got = pieces(&long);
        assert!(
            got.len() > 2
                && got
                    .iter()
                    .all(|p| p.chars().count() <= LONGEST && p.ends_with(','))
        );
        assert_eq!(got.join(" "), long.trim());
        assert_eq!(pieces(&"x".repeat(1000)).concat().len(), 1000);
    }

    #[test]
    fn a_title_that_the_text_lacks_is_said_first() {
        let blocks = vec!["Chapter 2: The Quay".to_string(), "It rained.".to_string()];
        assert_eq!(chapter("The Quay", &blocks).lines.len(), 2);
        let c = chapter("The Quay", &blocks[1..]);
        assert_eq!((c.lines[0].text.as_str(), c.lines[0].len), ("The Quay", 0));
    }
}
