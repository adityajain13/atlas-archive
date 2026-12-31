//! The story as the site showed it, after the pages are read. The EPUB builder and the
//! tests use this; the site readers fill it.

use crate::Site;
use serde::{Deserialize, Serialize};

/// The facts the site lists for a fic. Every list is empty and every text is `None`
/// when the page does not show it. Nothing is guessed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    pub rating: Option<String>,
    pub warnings: Vec<String>,
    pub categories: Vec<String>,
    pub fandoms: Vec<String>,
    pub relationships: Vec<String>,
    /// AO3 character tags, one per value. FF.net: the characters string, kept whole so that
    /// its [A, B] pairing groups survive.
    pub characters: Vec<String>,
    pub freeform: Vec<String>,
    pub language: Option<String>,
    pub published: Option<String>,
    /// AO3 "Updated" or "Completed" date, FF.net "Updated".
    pub updated: Option<String>,
    /// FF.net "Complete" or "In-Progress". AO3 leaves this empty.
    pub status: Option<String>,
    pub words: Option<String>,
    /// AO3 "3/3" or "2/?", FF.net chapter count.
    pub chapters: Option<String>,
    /// The series the work is part of (AO3).
    #[serde(default)]
    pub series: Vec<archive_core::details::SeriesPart>,
}

/// One chapter of the book, as it goes into the EPUB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    /// Heading shown above the chapter, for example "Chapter 3: Title" or "1. Prologue".
    pub heading: String,
    /// Note and summary blocks that come before the story, in their site markup.
    pub start: Vec<String>,
    /// The story, sanitized XHTML.
    pub story: String,
    /// Plain text of the story, for checks.
    pub story_text: String,
    /// Note blocks that come after the story, in their site markup.
    pub end: Vec<String>,
}

/// One fic, ready for the EPUB builder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fic {
    pub site: Site,
    /// AO3 work number or FF.net story number.
    pub number: String,
    /// The web page the fic came from, on the canonical form.
    pub source_url: String,
    pub title: String,
    pub authors: Vec<String>,
    /// Plain summary, paragraphs joined by a blank line.
    pub summary: Option<String>,
    /// Blocks shown before the first chapter (AO3 work summary and work notes).
    pub work_start: Vec<String>,
    /// Blocks shown after the last chapter (AO3 work end notes).
    pub work_end: Vec<String>,
    pub facts: Facts,
    pub chapters: Vec<Chapter>,
}
