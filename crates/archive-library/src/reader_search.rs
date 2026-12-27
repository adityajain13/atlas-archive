//! Search inside a book. Text is folded before comparing: lower case, curly quotes and
//! dashes made plain, accents dropped from Latin letters, and runs of spaces made one.
//! Each folded character keeps the index of the original character it came from, so a
//! hit points at the right place in the text the reader shows.

use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// Context kept before and after a hit, in code points.
const CONTEXT: usize = 40;

/// A block's text after folding. `src[i]` is the code point index in the original text
/// of folded character `i`.
#[derive(Debug, Clone, Default)]
pub struct BlockFold {
    pub chars: Vec<char>,
    pub src: Vec<u32>,
}

/// One hit in the original text, in code points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
}

fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic()
        || (('\u{C0}'..='\u{24F}').contains(&c) && c != '\u{D7}' && c != '\u{F7}')
        || ('\u{1E00}'..='\u{1EFF}').contains(&c)
}

fn plain_quote(c: char) -> char {
    match c {
        '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' | '\u{2032}' => '\'',
        '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' | '\u{2033}' => '"',
        '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
        other => other,
    }
}

/// Folds one block of text. Returns the folded characters and where each one came from.
pub fn fold_block(text: &str) -> BlockFold {
    let mut out = BlockFold::default();
    let mut prev_space = true;
    let mut base_latin = false;
    for (i, c) in text.chars().enumerate() {
        let i = i as u32;
        if c.is_whitespace() {
            if !prev_space {
                out.chars.push(' ');
                out.src.push(i);
                prev_space = true;
            }
            base_latin = false;
            continue;
        }
        prev_space = false;
        for lower in plain_quote(c).to_lowercase() {
            for d in std::iter::once(lower).nfkd() {
                if is_combining_mark(d) {
                    if base_latin {
                        continue;
                    }
                } else {
                    base_latin = is_latin(d);
                }
                out.chars.push(d);
                out.src.push(i);
            }
        }
    }
    out
}

/// Every non-overlapping hit of `needle` (already folded) in one folded block, in order.
pub fn find_all(block: &BlockFold, needle: &[char]) -> Vec<Found> {
    let mut out = Vec::new();
    let m = needle.len();
    if m == 0 || block.chars.len() < m {
        return out;
    }
    let mut f = 0;
    while f + m <= block.chars.len() {
        if block.chars[f] == needle[0] && block.chars[f..f + m] == *needle {
            let start = block.src[f] as usize;
            let end = block.src[f + m - 1] as usize + 1;
            out.push(Found { start, end });
            f += m;
        } else {
            f += 1;
        }
    }
    out
}

/// The text before, the hit, and the text after, cut at a word edge about `CONTEXT`
/// code points from the hit. `chars` is the original text as code points.
pub fn context(chars: &[char], found: Found) -> (String, String, String) {
    let len = chars.len();
    let start = found.start.min(len);
    let end = found.end.min(len).max(start);

    let mut from = start.saturating_sub(CONTEXT);
    if from > 0 {
        let mut f = from;
        while f < start && !chars[f - 1].is_whitespace() {
            f += 1;
        }
        if f < start {
            from = f;
        }
    }
    let before: String = chars[from..start].iter().collect();

    let mut to = (end + CONTEXT).min(len);
    if to < len {
        let mut t = to;
        while t > end && !chars[t].is_whitespace() {
            t -= 1;
        }
        if t > end {
            to = t;
        }
    }
    let after: String = chars[end..to].iter().collect();
    let hit: String = chars[start..end].iter().collect();
    // The spaces next to the hit stay: they say whether it is a whole word.
    (
        before.trim_start().to_string(),
        hit,
        after.trim_end().to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn needle(q: &str) -> Vec<char> {
        fold_block(q.trim()).chars
    }

    fn hits(text: &str, q: &str) -> Vec<(usize, usize)> {
        find_all(&fold_block(text), &needle(q))
            .into_iter()
            .map(|f| (f.start, f.end))
            .collect()
    }

    #[test]
    fn case_is_ignored() {
        assert_eq!(hits("The Quay at Dusk", "quay"), vec![(4, 8)]);
    }

    #[test]
    fn curly_and_straight_quotes_compare_equal() {
        let text = "She said \u{201C}wait\u{201D} and \u{2018}hush\u{2019}.";
        assert_eq!(hits(text, "\"wait\""), vec![(9, 15)]);
        assert_eq!(hits(text, "'hush'"), vec![(20, 26)]);
    }

    #[test]
    fn dashes_and_ellipsis_compare_equal() {
        let text = "wait\u{2014}not yet\u{2026}";
        assert_eq!(hits(text, "wait-not"), vec![(0, 8)]);
        assert_eq!(hits(text, "yet..."), vec![(9, 13)]);
    }

    #[test]
    fn accents_are_dropped_from_latin_letters() {
        let text = "Café Élodie naïve";
        assert_eq!(hits(text, "cafe"), vec![(0, 4)]);
        assert_eq!(hits(text, "elodie"), vec![(5, 11)]);
        assert_eq!(hits(text, "NAIVE"), vec![(12, 17)]);
    }

    #[test]
    fn runs_of_spaces_match_one_space_and_report_the_original_span() {
        let text = "one   two\n\nthree";
        assert_eq!(hits(text, "one two"), vec![(0, 9)]);
        assert_eq!(hits(text, "two three"), vec![(6, 16)]);
    }

    #[test]
    fn positions_count_code_points_not_bytes() {
        let text = "日本語 and quay";
        assert_eq!(hits(text, "quay"), vec![(8, 12)]);
    }

    #[test]
    fn short_or_missing_needles_find_nothing() {
        assert!(hits("abc", "zz").is_empty());
        assert!(find_all(&fold_block("abc"), &[]).is_empty());
    }

    #[test]
    fn hits_do_not_overlap() {
        assert_eq!(hits("aaaa", "aa"), vec![(0, 2), (2, 4)]);
    }

    #[test]
    fn context_takes_about_forty_code_points_each_side() {
        let words: Vec<String> = (0..17).map(|i| format!("w{i:03}")).collect();
        let text: Vec<char> = words.join(" ").chars().collect();
        // Each word is four code points and a space, so word 8 starts at 8 * 5 = 40.
        let start = 8 * 5;
        let (before, hit, after) = context(
            &text,
            Found {
                start,
                end: start + 4,
            },
        );
        assert_eq!(hit, "w008");
        assert_eq!(before, "w000 w001 w002 w003 w004 w005 w006 w007 ");
        assert_eq!(after, " w009 w010 w011 w012 w013 w014 w015 w016");
    }

    #[test]
    fn context_does_not_start_in_the_middle_of_a_word() {
        let words: Vec<String> = (0..14).map(|i| format!("w{i:04}")).collect();
        let text: Vec<char> = words.join(" ").chars().collect();
        // Word 10 starts at 60. Forty code points back is inside word 3, so the cut moves on
        // to the start of word 4.
        let start = 10 * 6;
        let (before, hit, after) = context(
            &text,
            Found {
                start,
                end: start + 5,
            },
        );
        assert_eq!(hit, "w0010");
        assert_eq!(before, "w0004 w0005 w0006 w0007 w0008 w0009 ");
        assert_eq!(after, " w0011 w0012 w0013");
    }

    #[test]
    fn context_at_the_start_and_end_of_a_block() {
        let text: Vec<char> = "Hi there".chars().collect();
        let (before, hit, after) = context(&text, Found { start: 0, end: 2 });
        assert_eq!(
            (before.as_str(), hit.as_str(), after.as_str()),
            ("", "Hi", " there")
        );
    }
}
