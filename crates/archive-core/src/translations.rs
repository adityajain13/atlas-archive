//! Finds lines that pair a foreign phrase with its meaning, so they can be kept
//! when the note around them is cut.

use crate::blocks::Doc;
use regex::Regex;
use std::sync::OnceLock;

/// How sure the classifier is that a block is a translation line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransKind {
    /// Clear pairing (quoted "X" means "Y", or a line inside a Translations section).
    /// Kept when the note around it is cut.
    Strong,
    /// Possible pairing (`X = Y`, `X: Y`). The segment goes to Review.
    Weak,
    /// A "Translations" or "Glossary" heading. Kept only when lines in its segment survive.
    Heading,
}

struct Re {
    means: Regex,
    section: Regex,
    numbered: Regex,
    equals: Regex,
    colon: Regex,
    dash: Regex,
}

fn re() -> &'static Re {
    static R: OnceLock<Re> = OnceLock::new();
    R.get_or_init(|| {
        let r = |s: &str| Regex::new(s).expect("valid pattern");
        Re {
            means: r("^\\W{0,3}[\"\u{201c}]([^\"\u{201d}]{1,40})[\"\u{201d}]\\s+(?i:means?|meaning|translates? (?:to|as)|is)\\s+[\"\u{201c}]([^\"\u{201d}]{1,200})[\"\u{201d}]"),
            section: r(r"(?i)^\W*(?:translations?|translation notes?|glossary|foreign words?)\W*:?$"),
            numbered: r(r"^\[?\d{1,3}[\].)]\s+\S"),
            equals: r(r"^([^=:]{1,30})\s*=\s*(\S.*)$"),
            colon: r(r"^([^:=]{1,30}):\s+(\S.*)$"),
            dash: r(r"^([^\-\x{2013}]{1,40})\s+[\-\x{2013}]\s+(\S.*)$"),
        }
    })
}

/// Label phrases that look like `X: Y` but are note text.
const NOTE_PHRASES: &[&str] = &[
    "note", "author", "a/n", "warning", "update", "edit", "recap",
];

const NOTE_WORDS: &[&str] = &[
    "a/n",
    "an",
    "note",
    "notes",
    "author",
    "authors",
    "author's",
    "warning",
    "warnings",
    "cw",
    "tw",
    "edit",
    "update",
    "ps",
    "p.s.",
    "recap",
    "previously",
    "disclaimer",
    "summary",
];

fn word_count(s: &str) -> usize {
    s.split_whitespace().count()
}

/// Classifies each block of a chapter. Headings and dividers return `None`
/// unless they are a translation section heading.
pub fn classify(doc: &Doc) -> Vec<Option<TransKind>> {
    let r = re();
    let mut in_section = false;
    let mut out = Vec::with_capacity(doc.blocks.len());
    for b in &doc.blocks {
        let t = b.text.as_str();
        if b.is_divider || t.is_empty() {
            out.push(None);
            continue;
        }
        if r.section.is_match(t) {
            in_section = true;
            out.push(Some(TransKind::Heading));
            continue;
        }
        if b.is_heading {
            in_section = false;
            out.push(None);
            continue;
        }
        let kind = if r.means.is_match(t)
            || (in_section && (r.numbered.is_match(t) || pair_matches(r, t, true)))
        {
            Some(TransKind::Strong)
        } else if r.numbered.is_match(t) || pair_matches(r, t, false) {
            Some(TransKind::Weak)
        } else {
            None
        };
        out.push(kind);
    }
    out
}

/// Checks the `X = Y`, `X: Y` and (in a section only) `X - Y` shapes.
fn pair_matches(r: &Re, t: &str, in_section: bool) -> bool {
    let left_ok = |s: &str| {
        let s = s.trim();
        let lower = s.to_ascii_lowercase();
        // Numbered labels such as "AN3" or "AN #2" count as their word.
        let bare: String = lower
            .chars()
            .filter(|c| !c.is_ascii_digit() && *c != '#' && !c.is_whitespace())
            .collect();
        !s.is_empty()
            && word_count(s) <= 4
            && !s.ends_with(['.', '!', '?'])
            && !NOTE_WORDS.contains(&lower.as_str())
            && !NOTE_WORDS.contains(&bare.as_str())
            && !NOTE_PHRASES.iter().any(|p| lower.contains(p))
    };
    if let Some(c) = r.equals.captures(t) {
        if left_ok(&c[1]) {
            return true;
        }
    }
    if let Some(c) = r.colon.captures(t) {
        if left_ok(&c[1]) && word_count(&c[2]) <= 12 {
            return true;
        }
    }
    if in_section {
        if let Some(c) = r.dash.captures(t) {
            if left_ok(&c[1]) {
                return true;
            }
        }
        if let Some(c) = r.colon.captures(t) {
            if left_ok(&c[1]) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::parse;

    #[test]
    fn quoted_means_is_strong() {
        let doc = parse("<p>\"Mon ami\" means \"my friend\".</p>");
        assert_eq!(classify(&doc)[0], Some(TransKind::Strong));
    }

    #[test]
    fn section_lines_are_strong_and_heading_marked() {
        let doc = parse("<p>Translations</p><p>Hallo - hello</p><p>Story text here.</p>");
        let k = classify(&doc);
        assert_eq!(k[0], Some(TransKind::Heading));
        assert_eq!(k[1], Some(TransKind::Strong));
        assert_eq!(k[2], None);
    }

    #[test]
    fn unsure_pairs_are_weak() {
        let doc = parse("<p>Ciao = hi there</p>");
        assert_eq!(classify(&doc)[0], Some(TransKind::Weak));
    }

    #[test]
    fn note_labels_are_not_pairs() {
        let doc = parse("<p>A/N: this is long and loud</p><p>Note: be kind</p>");
        assert_eq!(classify(&doc), vec![None, None]);
    }
}
