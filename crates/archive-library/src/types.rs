//! Wire types from the shared contract. Serde names are snake_case, the same as
//! the TypeScript types in `apps/desktop/src/api/types.ts`.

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterRow {
    pub index: i64,
    pub title: String,
    pub words: i64,
    pub cuts: i64,
    pub reviews: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FicDetail {
    #[serde(flatten)]
    pub fic: FicSummary,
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
    Pdf {
        name: String,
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
