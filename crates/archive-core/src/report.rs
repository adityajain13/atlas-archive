//! Serde types for the cleaning report. The report holds enough to restore any cut.

use crate::details::Details;
use crate::epub::Metadata;
use crate::Options;
use serde::{Deserialize, Serialize};

pub const REPORT_VERSION: u32 = 1;

/// What happens to a piece of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Cut,
    Review,
    Keep,
}

/// What kind of non-story text a piece of text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    AuthorNote,
    Disclaimer,
    ReviewRequest,
    ReaderReplies,
    Recap,
    ContentWarning,
    NoteOnlyChapter,
    Translation,
    ChapterLabel,
    InfoPage,
    /// A joke story after the chapter.
    Omake,
}

/// The markup layout detected for the book.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Ao3,
    FanFicFare,
    #[default]
    Other,
}

/// One decided piece of text: a contiguous byte range of one chapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub chapter_index: usize,
    pub chapter_title: String,
    pub start: usize,
    pub end: usize,
    pub outcome: Outcome,
    /// For a Review item, the outcome the rules lean towards.
    pub guess: Option<Outcome>,
    pub category: Category,
    pub score: i32,
    pub reasons: Vec<String>,
    pub text: String,
    pub html: String,
    /// sha256 of the normalized text. Saved answers are keyed by this.
    pub key: String,
    /// Byte ranges to remove for a Cut item. Each is a whole block or a whole
    /// structural element, so removing them keeps the markup balanced.
    #[serde(default)]
    pub parts: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterInfo {
    pub index: usize,
    pub title: String,
    pub path: String,
    /// The whole chapter was removed from the spine, nav and ncx.
    pub dropped: bool,
    /// Cuts in this chapter were not applied because the result would not parse.
    pub unchanged: bool,
}

/// A details page that was dropped from the clean copy, with the facts it held.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InfoPage {
    pub chapter_index: usize,
    pub title: String,
    pub details: Details,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub version: u32,
    pub metadata: Metadata,
    pub layout: Layout,
    pub options: Options,
    pub chapters: Vec<ChapterInfo>,
    pub items: Vec<Item>,
    /// Plain-language notes about things that went wrong without stopping the run.
    pub problems: Vec<String>,
    /// Details pages that were dropped, with their facts.
    #[serde(default)]
    pub info_pages: Vec<InfoPage>,
}

impl Report {
    pub fn count(&self, outcome: Outcome) -> usize {
        self.items.iter().filter(|i| i.outcome == outcome).count()
    }
}
