//! Reads from the database: rows, fandoms, stored reports and saved answers.

use crate::error::Result;
use crate::files::Layout;
use crate::types::{FandomRef, FicStatus, FicSummary, ReadingStatus, Site};
use archive_core::dates::iso_time;
use archive_core::details::SeriesPart;
use archive_core::report::Report;
use archive_core::{Answers, Decision as CoreDecision};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// The report kept for a book, with the story words of each chapter. The typo fields
/// are missing in reports made before typo fixes; they load as empty.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredReport {
    pub report: Report,
    pub chapter_words: BTreeMap<String, i64>,
    /// Every typo fix found in the clean copy, applied or not.
    #[serde(default)]
    pub typos: Vec<archive_core::typos::Fix>,
    /// The label of each chapter of the clean copy, by its spine index.
    #[serde(default)]
    pub chapter_labels: Vec<String>,
    /// The files of the chapters that typo fixes and edits count, in order. The finished copy
    /// has a cover page too, so its own numbering is another one.
    #[serde(default)]
    pub chapter_paths: Vec<String>,
    /// How many places each live edit changed, by edit id.
    #[serde(default)]
    pub edit_places: BTreeMap<String, usize>,
    /// Words changed to Canadian spelling.
    #[serde(default)]
    pub respelt: usize,
}

/// One row of `text_edits`: a change the person made in the reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditRow {
    pub id: String,
    pub everywhere: bool,
    pub chapter: i64,
    pub nth: i64,
    pub old: String,
    pub new: String,
    pub made_at: i64,
    pub at: i64,
    pub removed: bool,
}

/// Every edit of one book, removed ones included, in the order they are applied.
pub fn edits_of(conn: &Connection, fic_id: i64) -> Result<Vec<EditRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, everywhere, chapter, nth, old, new, made_at, at, removed FROM text_edits
         WHERE fic_id = ?1 ORDER BY made_at, id",
    )?;
    let rows = stmt.query_map(params![fic_id], |r| {
        Ok(EditRow {
            id: r.get(0)?,
            everywhere: r.get::<_, i64>(1)? != 0,
            chapter: r.get(2)?,
            nth: r.get(3)?,
            old: r.get(4)?,
            new: r.get(5)?,
            made_at: r.get(6)?,
            at: r.get(7)?,
            removed: r.get::<_, i64>(8)? != 0,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// What stood around each text deleted in the reader of one book, oldest first. Deletions that
/// were taken back are left out, and so are those of another device, which have only their text.
pub fn deletions_of(conn: &Connection, fic_id: i64) -> Result<Vec<(String, Option<String>)>> {
    let mut stmt = conn.prepare(
        "SELECT old, context FROM text_edits
         WHERE fic_id = ?1 AND removed = 0 AND everywhere = 0 AND new = '' ORDER BY made_at, id",
    )?;
    let rows = stmt.query_map(params![fic_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// One row of `fics`, as stored.
#[derive(Debug, Clone)]
pub struct FicRow {
    pub id: i64,
    pub uid: String,
    pub site: Site,
    pub site_number: Option<String>,
    pub seed: String,
    pub title: String,
    pub author: String,
    pub pairing: Option<String>,
    pub words: i64,
    pub chapters: i64,
    pub reading_status: ReadingStatus,
    pub fic_status: FicStatus,
    pub summary: Option<String>,
    pub source_url: Option<String>,
    pub rating: Option<String>,
    pub language: Option<String>,
    pub characters: Vec<String>,
    pub tags: Vec<String>,
    pub published: Option<String>,
    pub updated: Option<String>,
    pub added_at: String,
    pub removed: bool,
    pub cover_version: String,
    pub review_count: i64,
    pub cut_count: i64,
    pub translation_count: i64,
    pub typos_unsure: i64,
    pub typos_new: i64,
    pub shelves: Vec<String>,
    pub series: Vec<SeriesPart>,
}

const FIC_COLUMNS: &str = "id, site, site_number, seed, title, author, pairing, words, chapters, reading_status, fic_status, summary, source_url, rating, language, characters, tags, published, updated, added_at, removed, cover_version, review_count, cut_count, translation_count, uid, typos_unsure, typos_new, shelves, series";

fn row_to_fic(r: &Row<'_>) -> rusqlite::Result<FicRow> {
    let json_list = |s: String| -> Vec<String> { serde_json::from_str(&s).unwrap_or_default() };
    Ok(FicRow {
        id: r.get(0)?,
        uid: r.get(25)?,
        site: Site::parse(&r.get::<_, String>(1)?),
        site_number: r.get(2)?,
        seed: r.get(3)?,
        title: r.get(4)?,
        author: r.get(5)?,
        pairing: r.get(6)?,
        words: r.get(7)?,
        chapters: r.get(8)?,
        reading_status: ReadingStatus::parse(&r.get::<_, String>(9)?)
            .unwrap_or(ReadingStatus::ToRead),
        fic_status: FicStatus::parse(&r.get::<_, String>(10)?).unwrap_or(FicStatus::Unknown),
        summary: r.get(11)?,
        source_url: r.get(12)?,
        rating: r.get(13)?,
        language: r.get(14)?,
        characters: json_list(r.get(15)?),
        tags: json_list(r.get(16)?),
        published: r.get(17)?,
        updated: r.get(18)?,
        added_at: r.get(19)?,
        removed: r.get::<_, i64>(20)? != 0,
        cover_version: r.get(21)?,
        review_count: r.get(22)?,
        cut_count: r.get(23)?,
        translation_count: r.get(24)?,
        typos_unsure: r.get(26)?,
        typos_new: r.get(27)?,
        shelves: json_list(r.get(28)?),
        series: serde_json::from_str(&r.get::<_, String>(29)?).unwrap_or_default(),
    })
}

pub fn fic(conn: &Connection, id: i64) -> Result<Option<FicRow>> {
    let sql = format!("SELECT {FIC_COLUMNS} FROM fics WHERE id = ?1");
    Ok(conn.query_row(&sql, params![id], row_to_fic).optional()?)
}

pub fn all_fics(conn: &Connection) -> Result<Vec<FicRow>> {
    let sql = format!("SELECT {FIC_COLUMNS} FROM fics ORDER BY added_at, id");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], row_to_fic)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// The name stored for a book that has no fandom. It is not a fandom: no list shows it.
pub const NO_FANDOM: &str = "No fandom yet";

/// A merge of fandom `name` into `into`. An empty `into` is a merge taken apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeRow {
    pub name: String,
    pub into: String,
    pub at: i64,
}

pub fn merge_rows(conn: &Connection) -> Result<Vec<MergeRow>> {
    let mut stmt =
        conn.prepare("SELECT name, into_name, at FROM fandom_merges ORDER BY name COLLATE NOCASE")?;
    let rows = stmt.query_map([], |r| {
        Ok(MergeRow {
            name: r.get(0)?,
            into: r.get(1)?,
            at: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// The name a fandom is shown under: itself, or the one it is merged into. Two devices can
/// merge the same two fandoms opposite ways; then the first name by letters is taken, so
/// that both show the same.
pub fn shown_name(conn: &Connection, name: &str) -> Result<String> {
    let mut stmt =
        conn.prepare_cached("SELECT into_name FROM fandom_merges WHERE name = ?1 COLLATE NOCASE")?;
    let mut trail = vec![name.to_string()];
    loop {
        let last = trail.last().cloned().unwrap_or_default();
        let into: Option<String> = stmt.query_row(params![last], |r| r.get(0)).optional()?;
        let Some(into) = into.filter(|i| !i.is_empty()) else {
            return Ok(last);
        };
        if let Some(at) = trail.iter().position(|t| t.eq_ignore_ascii_case(&into)) {
            let ring = trail[at..].iter().min_by_key(|t| t.to_lowercase());
            return Ok(ring.cloned().unwrap_or(last));
        }
        trail.push(into);
    }
}

/// A book's fandoms as they are shown: merged ones under one name, each once, and none for
/// a book with no fandom.
pub fn fandoms_of(conn: &Connection, fic_id: i64) -> Result<Vec<FandomRef>> {
    let mut out: Vec<FandomRef> = Vec::new();
    for raw in stored_fandoms_of(conn, fic_id)? {
        if raw.name.eq_ignore_ascii_case(NO_FANDOM) {
            continue;
        }
        let name = shown_name(conn, &raw.name)?;
        let shown = if name.eq_ignore_ascii_case(&raw.name) {
            raw
        } else {
            fandom_ref(conn, &name)?.unwrap_or(raw)
        };
        if !out.iter().any(|f| f.id == shown.id) {
            out.push(shown);
        }
    }
    Ok(out)
}

pub fn fandom_ref(conn: &Connection, name: &str) -> Result<Option<FandomRef>> {
    Ok(conn
        .query_row(
            "SELECT id, name, colour FROM fandoms WHERE name = ?1 COLLATE NOCASE",
            params![name],
            |r| {
                Ok(FandomRef {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    colour: r.get(2)?,
                })
            },
        )
        .optional()?)
}

/// A book's fandoms under the names it came with, whatever is merged.
pub fn stored_fandoms_of(conn: &Connection, fic_id: i64) -> Result<Vec<FandomRef>> {
    let mut stmt = conn.prepare(
        "SELECT f.id, f.name, f.colour FROM fic_fandoms ff JOIN fandoms f ON f.id = ff.fandom_id WHERE ff.fic_id = ?1 ORDER BY ff.position",
    )?;
    let rows = stmt.query_map(params![fic_id], |r| {
        Ok(FandomRef {
            id: r.get(0)?,
            name: r.get(1)?,
            colour: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn summary(layout: &Layout, conn: &Connection, row: &FicRow) -> Result<FicSummary> {
    let cover = layout
        .cover(row.id, &row.cover_version, true)
        .to_string_lossy()
        .into_owned();
    let (progress, at) = crate::reader::list_progress(conn, row.id)?;
    let (new_chapters, gone): (i64, i64) = conn
        .query_row(
            "SELECT new_chapters, gone FROM checks WHERE fic_id = ?1",
            params![row.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or((0, 0));
    Ok(FicSummary {
        id: row.id,
        title: row.title.clone(),
        author: row.author.clone(),
        fandoms: fandoms_of(conn, row.id)?,
        pairing: row.pairing.clone(),
        words: row.words,
        chapters: row.chapters,
        reading_status: row.reading_status,
        fic_status: row.fic_status,
        site: row.site,
        review_count: row.review_count,
        added_at: row.added_at.clone(),
        cover,
        removed: row.removed,
        progress,
        last_read_at: at.map(|ms| iso_time(ms / 1000)),
        new_chapters,
        gone: gone != 0,
        typos_unsure: row.typos_unsure,
        typos_new: row.typos_new,
        shelves: row.shelves.clone(),
        series: row.series.clone(),
    })
}

pub fn report(conn: &Connection, fic_id: i64) -> Result<Option<StoredReport>> {
    let json: Option<String> = conn
        .query_row(
            "SELECT json FROM reports WHERE fic_id = ?1",
            params![fic_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match json {
        Some(j) => serde_json::from_str(&j).ok(),
        None => None,
    })
}

/// The current original's sha256 for a book.
pub fn current_sha(conn: &Connection, fic_id: i64) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT sha256 FROM originals WHERE fic_id = ?1 AND current = 1",
            params![fic_id],
            |r| r.get(0),
        )
        .optional()?)
}

/// The newest answer for each key of one book, undone ones included. Newest means the
/// largest stamp; a tie goes to the larger decision by bytes. Order does not depend on
/// which device made the answer, so both sides agree.
pub fn answer_rows(conn: &Connection, fic_id: i64) -> Result<Vec<(String, String, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT a.key, a.decision, a.at_ms FROM answers a
         WHERE a.fic_id = ?1 AND a.id = (
             SELECT b.id FROM answers b WHERE b.fic_id = a.fic_id AND b.key = a.key
             ORDER BY b.at_ms DESC, b.decision DESC, b.id DESC LIMIT 1)
         ORDER BY a.key",
    )?;
    let rows = stmt.query_map(params![fic_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Saved answers for one book, as the newest stamp decides. Undone keys are absent.
pub fn answers(conn: &Connection, fic_id: i64) -> Result<Answers> {
    let mut out = Answers::default();
    for (key, decision, _) in answer_rows(conn, fic_id)? {
        let d = match decision.as_str() {
            "cut" => CoreDecision::Cut,
            "keep" => CoreDecision::Keep,
            _ => continue,
        };
        out.0.insert(key, d);
    }
    Ok(out)
}

pub fn answered_keys(conn: &Connection, fic_id: i64) -> Result<HashSet<String>> {
    Ok(answer_rows(conn, fic_id)?
        .into_iter()
        .filter(|(_, d, _)| d != "none")
        .map(|(k, _, _)| k)
        .collect())
}

pub fn edited_fields(conn: &Connection, fic_id: i64) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare("SELECT field FROM edits WHERE fic_id = ?1")?;
    let rows = stmt.query_map(params![fic_id], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<HashSet<_>>>()?)
}

/// Canonical name and colour of a fandom, found without regard to case.
pub fn fandom_by_name(conn: &Connection, name: &str) -> Result<Option<(String, String)>> {
    Ok(conn
        .query_row(
            "SELECT name, colour FROM fandoms WHERE name = ?1 COLLATE NOCASE",
            params![name],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

/// Colours in use, so a new fandom can get one that stands apart.
pub fn fandom_colours(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT colour FROM fandoms")?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Says where a book is from. Its story is looked at again from there, as if for the first time.
pub(crate) fn set_source(conn: &Connection, id: i64, site: Site, url: Option<&str>) -> Result<()> {
    let number = url
        .and_then(crate::source::parse_source_url)
        .map(|(_, n)| n);
    conn.execute(
        "UPDATE fics SET site = ?2, site_number = ?3, source_url = ?4 WHERE id = ?1",
        params![id, site.as_str(), number, url],
    )?;
    conn.execute(
        "UPDATE checks SET gone = 0, tries = 0, checked_at = 0 WHERE fic_id = ?1",
        params![id],
    )?;
    Ok(())
}
