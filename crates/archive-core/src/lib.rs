//! Fanfiction Archive note remover: finds author notes, disclaimers, review requests
//! and similar non-story text at the edges of fanfic chapters, and cuts them out
//! of an EPUB. Everything else in the book is left byte-identical.

pub mod append;
pub mod blocks;
pub mod cut_text;
pub mod dates;
pub mod decide;
pub mod details;
pub mod epub;
pub mod fixture;
pub mod habits;
pub mod markup;
pub mod repeats;
pub mod report;
pub mod rules;
mod second;
pub mod site;
pub mod translations;
pub mod typos;
pub mod write;

use crate::blocks::Doc;
use crate::epub::Epub;
use crate::report::{ChapterInfo, Item, Layout, Outcome, Report, REPORT_VERSION};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Errors that stop a book from being cleaned. Malformed input always ends here, never in a panic.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("malformed EPUB: {0}")]
    Malformed(String),
    #[error("book is too large: {0}")]
    Limit(String),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Tuning knobs. They are saved in the report so that a restore uses the same values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Blocks taken from each end of a chapter (12 by default).
    pub zone_blocks: usize,
    /// Upper limit on the zone as a share of a chapter's blocks (0.4 by default).
    pub zone_fraction: f64,
    /// Chapters shorter than this, that are all note text, can be removed whole.
    pub note_only_words: usize,
    /// Force a layout instead of detecting it.
    pub layout_hint: Option<Layout>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            zone_blocks: 12,
            zone_fraction: 0.4,
            note_only_words: 400,
            layout_hint: None,
        }
    }
}

/// A saved human decision, keyed by the sha256 of the normalized text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Cut,
    Keep,
}

/// Saved answers, as a JSON object of key to `"cut"` or `"keep"`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Answers(pub BTreeMap<String, Decision>);

/// Output of [`clean`].
#[derive(Debug, Clone)]
pub struct Cleaned {
    pub epub: Vec<u8>,
    pub report: Report,
}

/// Settings for classifying a single chapter.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub layout: Layout,
    pub options: Options,
    pub answers: Answers,
}

/// Cleans an EPUB. The input bytes are not changed.
pub fn clean(epub: &[u8], options: &Options, answers: &Answers) -> Result<Cleaned, Error> {
    let book = Epub::open(epub)?;
    let mut problems = Vec::new();
    let mut sources: Vec<Option<String>> = Vec::with_capacity(book.chapters.len());
    for ch in &book.chapters {
        let entry = book
            .entry(&ch.path)
            .ok_or_else(|| Error::Malformed(format!("chapter file {} is missing", ch.path)))?;
        match String::from_utf8(entry.data.clone()) {
            Ok(text) => sources.push(Some(text)),
            Err(_) => {
                problems.push(format!(
                    "chapter {} is not UTF-8 and was skipped",
                    ch.index + 1
                ));
                sources.push(None);
            }
        }
    }
    let info: Vec<bool> = sources
        .iter()
        .map(|s| s.as_deref().is_some_and(details::is_details_page))
        .collect();
    let docs: Vec<Doc> = sources
        .iter()
        .map(|s| s.as_deref().map(blocks::parse).unwrap_or_default())
        .collect();
    // Details pages are left out of layout detection, repeats, sign-offs and numbering.
    let analysis: Vec<Doc> = sources
        .iter()
        .zip(&info)
        .map(|(s, &is_info)| match s.as_deref() {
            Some(text) if !is_info => blocks::parse(text),
            _ => Doc::default(),
        })
        .collect();
    let layout = options
        .layout_hint
        .unwrap_or_else(|| site::detect(&analysis));
    let repeats = repeats::find(&analysis, options);
    let signoffs = decide::shared_signoffs(&analysis);
    let mut numbers = vec![0usize; sources.len()];
    let mut counted = 0usize;
    for (i, is_info) in info.iter().enumerate() {
        if !is_info {
            counted += 1;
            numbers[i] = counted;
        }
    }

    // First pass without habits, to see whether the author repeats a note in the same
    // slot. The habit is then applied to every chapter in the second pass.
    let habit = {
        let mut evidence = Vec::new();
        for (ch, src) in book.chapters.iter().zip(&sources) {
            let (Some(src), false) = (src, info[ch.index]) else {
                continue;
            };
            let title = docs[ch.index]
                .title
                .clone()
                .unwrap_or_else(|| format!("Chapter {}", ch.index + 1));
            let ctx = decide::ChapterCtx {
                index: ch.index,
                number: numbers[ch.index],
                title: &title,
                src,
                layout,
                repeated: &repeats[ch.index],
                answers,
                options,
                authors: &book.metadata.authors,
                signoffs: &signoffs,
                habit: habits::Habit::default(),
            };
            let plan = decide::classify(&docs[ch.index], &ctx);
            evidence.push(habits::Evidence {
                doc: &docs[ch.index],
                repeated: &repeats[ch.index],
                items: plan.items,
            });
        }
        habits::learn(&evidence)
    };

    let mut infos = Vec::with_capacity(book.chapters.len());
    let mut edits = Vec::new();
    let mut items: Vec<Item> = Vec::new();
    let mut plans = Vec::new();
    let mut info_pages: Vec<report::InfoPage> = Vec::new();
    let mut pending_info = Vec::new();
    for (ch, src) in book.chapters.iter().zip(&sources) {
        let title = docs[ch.index]
            .title
            .clone()
            .unwrap_or_else(|| format!("Chapter {}", ch.index + 1));
        let Some(src) = src else {
            infos.push(ChapterInfo {
                index: ch.index,
                title,
                path: ch.path.clone(),
                dropped: false,
                unchanged: false,
            });
            continue;
        };
        if info[ch.index] {
            // Decided once every content chapter is known.
            pending_info.push((ch, src, title));
            continue;
        }
        let ctx = decide::ChapterCtx {
            index: ch.index,
            number: numbers[ch.index],
            title: &title,
            src,
            layout,
            repeated: &repeats[ch.index],
            answers,
            options,
            authors: &book.metadata.authors,
            signoffs: &signoffs,
            habit,
        };
        let plan = decide::classify(&docs[ch.index], &ctx);
        let more = if plan.drop {
            Vec::new()
        } else {
            decide::edge_notes(&docs[ch.index], &ctx, &plan.items)
        };
        plans.push((ch, src, title, plan.drop));
        let first = items.len();
        items.extend(plan.items);
        items.extend(more);
        items[first..].sort_by_key(|i| i.start);
    }
    let lengths = plans
        .iter()
        .map(|(ch, src, ..)| (ch.index, src.len()))
        .collect();
    second::look_again(&mut items, &lengths);
    for (ch, src, title, drop) in plans {
        let ranges = items
            .iter()
            .filter(|i| i.chapter_index == ch.index)
            .filter(|i| i.outcome == Outcome::Cut)
            .flat_map(|i| i.parts.iter().copied())
            .collect();
        edits.push(write::ChapterEdit {
            index: ch.index,
            id: ch.id.clone(),
            path: ch.path.clone(),
            source: src.clone(),
            ranges,
            dropped: drop,
        });
        infos.push(ChapterInfo {
            index: ch.index,
            title,
            path: ch.path.clone(),
            dropped: drop,
            unchanged: false,
        });
    }

    // A details page is dropped unless that would leave the book with no chapters.
    // Content that is kept, or that could not be read, counts as a chapter left.
    let content_left = edits.iter().any(|e| !e.dropped)
        || sources
            .iter()
            .zip(&info)
            .any(|(s, &is_info)| !is_info && s.is_none());
    for (ch, src, title) in pending_info {
        let details = details::read(src, &book.metadata);
        let mut item = info_item(ch.index, &title, src, answers);
        if !content_left {
            item.outcome = Outcome::Keep;
            item.reasons = vec!["kept: removing it would leave the book with no chapters".into()];
        }
        let drop = item.outcome == Outcome::Cut;
        let ranges = if drop { item.parts.clone() } else { Vec::new() };
        if drop {
            info_pages.push(report::InfoPage {
                chapter_index: ch.index,
                title: title.clone(),
                details,
            });
        }
        edits.push(write::ChapterEdit {
            index: ch.index,
            id: ch.id.clone(),
            path: ch.path.clone(),
            source: src.clone(),
            ranges,
            dropped: drop,
        });
        infos.push(ChapterInfo {
            index: ch.index,
            title,
            path: ch.path.clone(),
            dropped: drop,
            unchanged: false,
        });
        items.push(item);
    }
    edits.sort_by_key(|e| e.index);
    infos.sort_by_key(|i| i.index);
    items.sort_by_key(|i| (i.chapter_index, i.start));

    let rebuilt = write::rebuild(&book, &edits)?;
    for idx in &rebuilt.unchanged {
        if let Some(info) = infos.iter_mut().find(|i| i.index == *idx) {
            info.unchanged = true;
        }
        for item in items.iter_mut().filter(|i| i.chapter_index == *idx) {
            item.outcome = Outcome::Keep;
            item.reasons
                .push("not applied: the cut would break the chapter markup".into());
        }
    }
    problems.extend(rebuilt.problems.iter().cloned());

    let report = Report {
        version: REPORT_VERSION,
        metadata: book.metadata.clone(),
        layout,
        options: options.clone(),
        chapters: infos,
        items,
        problems,
        info_pages,
    };
    Ok(Cleaned {
        epub: rebuilt.bytes,
        report,
    })
}

/// The one item for a details page: cut whole, with its text kept for restore.
fn info_item(index: usize, title: &str, src: &str, answers: &Answers) -> Item {
    let text = details::page_text(src);
    let key = decide::sha256_hex(&text);
    let (outcome, reason) = match answers.0.get(&key) {
        Some(Decision::Keep) => (Outcome::Keep, "answered by you: keep"),
        Some(Decision::Cut) => (Outcome::Cut, "answered by you: cut"),
        None => (Outcome::Cut, "details page, saved to the report"),
    };
    Item {
        id: format!("{index}:0"),
        chapter_index: index,
        chapter_title: title.to_string(),
        start: 0,
        end: src.len(),
        outcome,
        guess: None,
        category: report::Category::InfoPage,
        score: 0,
        reasons: vec![reason.to_string()],
        text,
        html: src.to_string(),
        key,
        parts: vec![(0, src.len())],
    }
}

/// Classifies one chapter's XHTML without building a book. Used to test the rules.
pub fn classify_chapter(xhtml: &str, ctx: &Context) -> Vec<Item> {
    let doc = blocks::parse(xhtml);
    let repeated = HashSet::new();
    let title = doc.title.clone().unwrap_or_default();
    let cctx = decide::ChapterCtx {
        index: 0,
        title: &title,
        src: xhtml,
        layout: ctx.layout,
        number: 1,
        repeated: &repeated,
        answers: &ctx.answers,
        options: &ctx.options,
        authors: &[],
        signoffs: &HashSet::new(),
        habit: habits::Habit::default(),
    };
    decide::classify(&doc, &cctx).items
}

/// Rebuilds the book from its original bytes with the listed items set to Keep.
///
/// Every other decision in the report is kept as it was: items that were cut stay
/// cut, and reviews are left to the rules. Answers are keyed by text, so when a
/// restored item shares its text with a cut item elsewhere, that cut stays.
pub fn restore(original: &[u8], report: &Report, ids: &[String]) -> Result<Cleaned, Error> {
    let want: HashSet<&str> = ids.iter().map(String::as_str).collect();
    #[derive(Default)]
    struct KeyState {
        cut: bool,
        keep: bool,
        restored: bool,
    }
    let mut by_key: BTreeMap<&str, KeyState> = BTreeMap::new();
    for item in &report.items {
        let state = by_key.entry(item.key.as_str()).or_default();
        let restored = want.contains(item.id.as_str());
        state.restored |= restored;
        match item.outcome {
            Outcome::Cut if !restored => state.cut = true,
            Outcome::Keep => state.keep = true,
            _ => {}
        }
    }
    let mut answers = Answers::default();
    for (key, state) in by_key {
        if state.cut {
            answers.0.insert(key.to_string(), Decision::Cut);
        } else if state.restored || state.keep {
            answers.0.insert(key.to_string(), Decision::Keep);
        }
    }
    clean(original, &report.options, &answers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_options_match_the_spec() {
        let o = Options::default();
        assert_eq!(o.zone_blocks, 12);
        assert!((o.zone_fraction - 0.4).abs() < f64::EPSILON);
        assert_eq!(o.note_only_words, 400);
    }

    #[test]
    fn answers_round_trip_as_a_flat_json_object() {
        let json = r#"{"abc":"cut","def":"keep"}"#;
        let a: Answers = serde_json::from_str(json).unwrap();
        assert_eq!(a.0.get("abc"), Some(&Decision::Cut));
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            r#"{"abc":"cut","def":"keep"}"#
        );
    }

    #[test]
    fn malformed_input_is_an_error_not_a_panic() {
        assert!(clean(b"not a zip", &Options::default(), &Answers::default()).is_err());
        assert!(clean(&[], &Options::default(), &Answers::default()).is_err());
    }
}
