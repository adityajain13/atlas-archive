//! Detects the site layout (AO3, FanFicFare or other) and the structural notes
//! that each layout marks in its markup.

use crate::blocks::{has_token, Doc, Element};
use crate::report::Layout;
use regex::Regex;
use std::sync::OnceLock;

/// What a structural mark says the element holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
    Notes,
    Summary,
}

/// A byte range the site markup says is a note or summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructMark {
    pub start: usize,
    pub end: usize,
    /// Index of the first block inside the range.
    pub first: usize,
    /// Index of the last block inside the range.
    pub last: usize,
    pub kind: MarkKind,
    pub reason: String,
}

/// Picks the layout from the markup of all chapters. FanFicFare wins over AO3
/// because its own classes are unambiguous.
pub fn detect(docs: &[Doc]) -> Layout {
    let elements = || docs.iter().flat_map(|d| d.elements.iter());
    if elements().any(|e| e.class.split_whitespace().any(|c| c.starts_with("fff_"))) {
        return Layout::FanFicFare;
    }
    let ao3_markup = elements().any(|e| is_endnotes_id(&e.id) || has_token(&e.class, "userstuff"));
    let ao3_link = docs.iter().flat_map(|d| d.blocks.iter()).any(|b| {
        b.text.contains("See the end of the chapter for notes") || b.text.contains("for more notes")
    });
    if ao3_markup || ao3_link {
        Layout::Ao3
    } else {
        Layout::Other
    }
}

/// A note or summary marked by its own class or id: WebToEpub notes, the
/// `notes module` and `end notes module` wrappers, `chapter_N_endnotes` and
/// `work_endnotes`, and chapter summaries.
fn generic_kind(e: &Element) -> Option<(MarkKind, &'static str)> {
    let webtoepub_note = e
        .class
        .split_whitespace()
        .any(|c| c.contains("webToEpub-author-note"));
    if webtoepub_note {
        return Some((MarkKind::Notes, "author note marked by WebToEpub"));
    }
    let module = has_token(&e.class, "module");
    if module && has_token(&e.class, "notes") {
        let end = has_token(&e.class, "end");
        let reason = if end {
            "end notes block"
        } else {
            "notes block"
        };
        return Some((MarkKind::Notes, reason));
    }
    if is_chapter_endnotes_id(&e.id) {
        return Some((MarkKind::Notes, "end notes block"));
    }
    if module && has_token(&e.class, "summary") {
        return Some((MarkKind::Summary, "chapter summary block"));
    }
    None
}

/// `chapter_<n>_endnotes` (WebToEpub) or `work_endnotes` (the whole-work notes).
fn is_chapter_endnotes_id(id: &str) -> bool {
    if id == "work_endnotes" {
        return true;
    }
    id.strip_prefix("chapter_")
        .and_then(|rest| rest.strip_suffix("_endnotes"))
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

fn is_endnotes_id(id: &str) -> bool {
    id.strip_prefix("endnotes")
        .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()))
}

fn label_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:chapter\s+)?(?:(end)\s+)?(notes|summary)\s*:?$").unwrap()
    })
}

/// Returns the structural marks of one chapter, or `None` when the chapter is
/// the work's preface page, which must be left alone.
pub fn marks(doc: &Doc, layout: Layout) -> Option<Vec<StructMark>> {
    let mut found: Vec<StructMark> = Vec::new();
    // Markers that name a note or summary whatever the layout. They are checked
    // first, so a preface page that carries one is still skipped below.
    for e in &doc.elements {
        if let Some((kind, reason)) = generic_kind(e) {
            push_element_mark(&mut found, doc, e, kind, reason);
        }
    }
    match layout {
        Layout::Other => {}
        Layout::FanFicFare => {
            for e in &doc.elements {
                let fff = e.class.split_whitespace().any(|c| {
                    matches!(c, "fff_chapter_notes" | "fff_head_notes" | "fff_foot_notes")
                });
                if fff {
                    push_element_mark(
                        &mut found,
                        doc,
                        e,
                        MarkKind::Notes,
                        "FanFicFare notes block",
                    );
                }
            }
        }
        Layout::Ao3 => {
            let preface = doc
                .elements
                .iter()
                .any(|e| has_token(&e.class, "preface") && !has_token(&e.class, "chapter"));
            if preface {
                return None;
            }
            let userstuff: Vec<&Element> = doc
                .elements
                .iter()
                .filter(|e| e.tag == "blockquote" && has_token(&e.class, "userstuff"))
                .collect();
            for e in &doc.elements {
                if is_endnotes_id(&e.id) {
                    push_element_mark(&mut found, doc, e, MarkKind::Notes, "AO3 end notes block");
                    continue;
                }
                let holds_userstuff = userstuff
                    .iter()
                    .any(|u| u.start >= e.start && u.end <= e.end);
                if !holds_userstuff {
                    continue;
                }
                if has_token(&e.class, "notes") {
                    push_element_mark(&mut found, doc, e, MarkKind::Notes, "AO3 notes block");
                } else if has_token(&e.class, "summary") {
                    push_element_mark(
                        &mut found,
                        doc,
                        e,
                        MarkKind::Summary,
                        "AO3 chapter summary block",
                    );
                }
            }
            // A labelled notes or summary blockquote with no wrapper element.
            for u in &userstuff {
                let wrapped = found.iter().any(|m| u.start >= m.start && u.end <= m.end);
                if wrapped {
                    continue;
                }
                let label = doc
                    .blocks
                    .iter()
                    .rev()
                    .find(|b| b.end <= u.start && u.start - b.end <= 200);
                let Some(label) = label else { continue };
                let Some(caps) = label_re().captures(&label.text) else {
                    continue;
                };
                let kind = if caps
                    .get(2)
                    .map(|m| m.as_str().eq_ignore_ascii_case("summary"))
                    == Some(true)
                {
                    MarkKind::Summary
                } else {
                    MarkKind::Notes
                };
                let start = label.start;
                push_mark(
                    &mut found,
                    doc,
                    start,
                    u.end,
                    kind,
                    "AO3 labelled notes block",
                );
            }
        }
    }
    Some(keep_outermost(found))
}

fn push_element_mark(
    out: &mut Vec<StructMark>,
    doc: &Doc,
    e: &Element,
    kind: MarkKind,
    reason: &str,
) {
    push_mark(out, doc, e.start, e.end, kind, reason);
}

fn push_mark(
    out: &mut Vec<StructMark>,
    doc: &Doc,
    start: usize,
    end: usize,
    kind: MarkKind,
    reason: &str,
) {
    let inside: Vec<usize> = doc
        .blocks
        .iter()
        .filter(|b| b.start >= start && b.end <= end)
        .map(|b| b.index)
        .collect();
    let (Some(&first), Some(&last)) = (inside.first(), inside.last()) else {
        return;
    };
    out.push(StructMark {
        start,
        end,
        first,
        last,
        kind,
        reason: reason.to_string(),
    });
}

/// Drops marks that sit inside another mark, so each note is cut once.
fn keep_outermost(mut marks: Vec<StructMark>) -> Vec<StructMark> {
    marks.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut out: Vec<StructMark> = Vec::new();
    for m in marks {
        if out.iter().any(|o| m.start >= o.start && m.end <= o.end) {
            continue;
        }
        out.push(m);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::parse;

    #[test]
    fn detects_ao3_and_fanficfare() {
        let ao3 = parse("<div class=\"notes module\"><h3>Notes:</h3><blockquote class=\"userstuff\"><p>hi</p></blockquote></div>");
        assert_eq!(detect(&[ao3]), Layout::Ao3);
        let fff = parse("<div class=\"fff_chapter_notes\"><p>hi</p></div>");
        assert_eq!(detect(&[fff]), Layout::FanFicFare);
        assert_eq!(detect(&[parse("<p>plain</p>")]), Layout::Other);
    }

    #[test]
    fn ao3_notes_wrapper_is_marked_and_preface_skipped() {
        let src = "<div class=\"chapter\"><div class=\"notes module\"><h3>Notes:</h3><blockquote class=\"userstuff\"><p>A note</p></blockquote></div><p>Story</p></div>";
        let doc = parse(src);
        let marks = marks(&doc, Layout::Ao3).unwrap();
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].kind, MarkKind::Notes);
        assert_eq!(marks[0].first, 0);
        let preface = parse("<div class=\"preface group\"><blockquote class=\"userstuff\"><p>Summary</p></blockquote></div>");
        assert!(super::marks(&preface, Layout::Ao3).is_none());
    }

    #[test]
    fn ao3_labelled_summary_without_wrapper_is_a_summary() {
        let src = "<p>Chapter Summary:</p><blockquote class=\"userstuff\"><p>Last time</p></blockquote><p>Story</p>";
        let doc = parse(src);
        let marks = marks(&doc, Layout::Ao3).unwrap();
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].kind, MarkKind::Summary);
    }
}
