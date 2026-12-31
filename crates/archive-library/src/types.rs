//! Wire types from the shared contract. Serde names are snake_case, the same as
//! the TypeScript types in `apps/desktop/src/api/types.ts`.

pub use archive_core::details::SeriesPart;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingStatus {
    ToRead,
    Reading,
    Read,
}

impl ReadingStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ReadingStatus::ToRead => "to_read",
            ReadingStatus::Reading => "reading",
            ReadingStatus::Read => "read",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "to_read" => ReadingStatus::ToRead,
            "reading" => ReadingStatus::Reading,
            "read" => ReadingStatus::Read,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FicStatus {
    Finished,
    Ongoing,
    Abandoned,
    Unknown,
}

impl FicStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            FicStatus::Finished => "finished",
            FicStatus::Ongoing => "ongoing",
            FicStatus::Abandoned => "abandoned",
            FicStatus::Unknown => "unknown",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "finished" => FicStatus::Finished,
            "ongoing" => FicStatus::Ongoing,
            "abandoned" => FicStatus::Abandoned,
            "unknown" => FicStatus::Unknown,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Site {
    Ao3,
    Ffnet,
    Other,
}

impl Site {
    pub fn as_str(self) -> &'static str {
        match self {
            Site::Ao3 => "ao3",
            Site::Ffnet => "ffnet",
            Site::Other => "other",
        }
    }
    pub fn parse(s: &str) -> Site {
        match s {
            "ao3" => Site::Ao3,
            "ffnet" => Site::Ffnet,
            _ => Site::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FandomRef {
    pub id: i64,
    pub name: String,
    /// "#rrggbb"
    pub colour: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FicSummary {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub fandoms: Vec<FandomRef>,
    pub pairing: Option<String>,
    pub words: i64,
    pub chapters: i64,
    pub reading_status: ReadingStatus,
    pub fic_status: FicStatus,
    pub site: Site,
    pub review_count: i64,
    pub added_at: String,
    /// Absolute path of the small png.
    pub cover: String,
    pub removed: bool,
    /// 0 to 1 by words read. `None` when the book was never opened in the reader.
    pub progress: Option<f64>,
    /// RFC 3339 UTC time of the newest saved spot, if any.
    pub last_read_at: Option<String>,
    /// Chapters that a check added since the reader was last opened.
    pub new_chapters: i64,
    /// The book was not found on its site at the last look.
    pub gone: bool,
    /// Typo fixes still waiting for an answer.
    pub typos_unsure: i64,
    /// Typo fixes applied without asking that the person has not looked at yet.
    pub typos_new: i64,
    /// The person's own shelves the book stands on, by name.
    pub shelves: Vec<String>,
    pub series: Vec<SeriesPart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterRow {
    pub index: i64,
    pub title: String,
    pub words: i64,
    pub cuts: i64,
    pub reviews: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FicDetail {
    #[serde(flatten)]
    pub fic: FicSummary,
    /// The book was made from a PDF, because its fic is no longer on the site.
    #[serde(default)]
    pub from_pdf: bool,
    pub summary: Option<String>,
    pub source_url: Option<String>,
    pub rating: Option<String>,
    pub language: Option<String>,
    pub characters: Vec<String>,
    pub tags: Vec<String>,
    pub published: Option<String>,
    pub updated: Option<String>,
    pub chapter_list: Vec<ChapterRow>,
    pub cut_count: i64,
    pub translation_count: i64,
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Cut,
    Keep,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassageItem {
    pub id: String,
    pub fic_id: i64,
    pub fic_title: String,
    pub chapter: String,
    pub position: String,
    pub text: String,
    pub kind: String,
    pub why: Vec<String>,
    pub guess: Option<Decision>,
    /// "review", "cut" or "kept"
    pub state: String,
    pub answered: bool,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// One answer to one item.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnswerPick {
    pub fic_id: i64,
    pub id: String,
    pub decision: Decision,
}

/// A reference to one item, as the UI sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemRef {
    pub fic_id: i64,
    pub id: String,
}

/// Fields a person can change. `None` means "leave as it is".
/// For `pairing` and `summary`, `Some(None)` clears the value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FicPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fandoms: Option<Vec<String>>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub pairing: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading_status: Option<ReadingStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fic_status: Option<FicStatus>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub summary: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<SourcePatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<Vec<SeriesPart>>,
}

/// Where a person says a book is from. A link names its site itself; with no link, `site` is
/// all that is known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourcePatch {
    pub site: Site,
    #[serde(default)]
    pub url: Option<String>,
}

fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FandomRow {
    pub id: i64,
    pub name: String,
    pub colour: String,
    pub fics: i64,
    /// The names merged into this fandom.
    pub merged: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImportOutcome {
    Added {
        fic_id: i64,
        title: String,
        cut: usize,
        review: usize,
    },
    AlreadyHere {
        fic_id: i64,
        title: String,
    },
    NewerCopy {
        fic_id: i64,
        title: String,
        token: String,
        old_chapters: i64,
        new_chapters: i64,
    },
    /// A PDF with its link found, waiting for a fresh copy of the fic.
    PdfQueued {
        file: String,
        title: String,
        site: Site,
    },
    /// A PDF whose fic is already in the library (removed books count).
    PdfHere {
        file: String,
        fic_id: i64,
        title: String,
    },
    /// A PDF with no link. Kept; the person can paste the link or use the PDF.
    PdfNoLink {
        file: String,
        token: String,
        title: String,
    },
    Failed {
        name: String,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportProgress {
    pub job: u64,
    pub done: usize,
    pub total: usize,
    pub current: Option<String>,
    pub finished: bool,
    pub results: Vec<ImportOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryInfo {
    pub folder: String,
    pub fics: i64,
    pub version: String,
}

/// A removal another device made, waiting for an answer here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovalAsk {
    pub fic_id: i64,
    pub title: String,
    pub author: String,
    pub from_name: String,
    /// RFC 3339 UTC time the other device removed the book, when known.
    pub removed_at: Option<String>,
}

/// A place in a book. `chapter` and `block` are indexes; `char` counts code points into
/// the block's text. `text` holds the block's first 48 code points, so the place can be
/// found again after the book's text changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    pub chapter: i64,
    pub block: i64,
    #[serde(rename = "char")]
    pub ch: i64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub spot: Spot,
    pub note: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReaderChapter {
    pub title: String,
    pub words: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReaderBook {
    pub fic_id: i64,
    pub title: String,
    pub author: String,
    pub cover_url_path: Option<String>,
    pub chapters: Vec<ReaderChapter>,
    pub words: i64,
    /// The saved spot, resolved against the current text.
    pub spot: Option<Spot>,
    /// Milliseconds since the Unix epoch of the saved spot; 0 when there is none.
    pub spot_at: i64,
    /// Name of the other device when the newest spot came from sync, else `None`.
    pub spot_device: Option<String>,
    pub bookmarks: Vec<Bookmark>,
    pub reading_status: ReadingStatus,
}

/// What `reader_open` returns, and whether opening changed the reading status.
#[derive(Debug, Clone, PartialEq)]
pub struct ReaderOpen {
    pub book: ReaderBook,
    pub status_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    pub chapter: i64,
    pub block: i64,
    #[serde(rename = "char")]
    pub ch: i64,
    pub len: i64,
    pub before: String,
    pub hit: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    pub more: bool,
}

/// What a search of the whole library found in one book: how many places, and the first few,
/// each with the title of its chapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundIn {
    pub fic_id: i64,
    pub count: usize,
    pub hits: Vec<SearchHit>,
    pub titles: Vec<String>,
}

/// A font the person added. `path` is the file on disk, for `assetUrl()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontRow {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontsAdded {
    pub added: Vec<FontRow>,
    pub problems: Vec<String>,
}

/// One fic still to get. `state` is one of `waiting`, `failed`, `gone` or `no_link`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wanted {
    pub key: String,
    pub url: Option<String>,
    pub site: Option<Site>,
    pub title: String,
    /// `pdf` when it came from a PDF, `link` when a link was pasted, shared or opened.
    pub from: String,
    pub state: String,
    pub reason: Option<String>,
    pub has_pdf: bool,
}

/// A book on the device side: what the Kobo sync needs to copy it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveBook {
    pub fic_id: i64,
    pub uid: String,
    pub title: String,
    pub author: String,
    pub fandoms: Vec<String>,
    pub clean: std::path::PathBuf,
    /// Changes when the book's text or cover changes, so the sync knows to copy it again.
    pub version: String,
}

/// One row of the Review list for typo fixes, and for the reader's own changes (kind
/// "mine"). For "mine", `key` is the change's id and `places` is how many places it changes now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixItem {
    pub key: String,
    pub fic_id: i64,
    pub fic_title: String,
    /// The chapter's label, as the fic page shows it.
    pub chapter: String,
    /// "doubled", "misspelt", "stuck", "spacing", "spelling" or "mine".
    pub kind: String,
    /// "fixed", "undone" or "unsure".
    pub state: String,
    pub sure: bool,
    pub answered: bool,
    pub old: String,
    pub new: String,
    pub before: String,
    pub after: String,
    pub places: i64,
}

/// A text selected in the reader: from one place in a chapter to another. Places count code
/// points in the reader's own blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSpan {
    pub chapter: i64,
    pub block: i64,
    pub char: i64,
    pub end_block: i64,
    pub end_char: i64,
}

/// The sentence around a place in the reader, and the word at that place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditSentence {
    pub sentence: String,
    pub word: String,
    /// Where the word starts in the sentence, in code points.
    pub word_start: usize,
}

/// Offered after a small edit when the same words may be changed everywhere in the book.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditOffer {
    pub old: String,
    pub new: String,
    /// Whole-word matches of `old` in the book, not counting the place just edited.
    pub places: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditSaved {
    pub changed: bool,
    pub offer: Option<EditOffer>,
}

/// One typo fix to answer, named by its book and its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixRef {
    pub fic_id: i64,
    pub key: String,
}
