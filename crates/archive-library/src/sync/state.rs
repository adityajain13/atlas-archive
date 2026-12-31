//! What this library tells the other side about its fics.

use super::*;

pub(super) fn deleted_states(conn: &Connection) -> Result<Vec<(i64, FicState)>> {
    let mut stmt = conn.prepare("SELECT fic_id, state FROM deleted ORDER BY fic_id")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(|(id, json)| Ok((-id, serde_json::from_str(&json)?)))
        .collect()
}

/// The part of a book's state that a merge can change. Matching keys and the
/// originals each side keeps are left out; they are not merged.
pub(super) fn merge_view(f: &FicState) -> FicState {
    let mut v = f.clone();
    v.shas.clear();
    v.added_at.clear();
    v.uid.clear();
    // Spots and bookmarks move on their own; a change to them is not a change to the book.
    v.spot = None;
    v.bookmarks.clear();
    // Checks run on each side and are not a change to the book. Their merge is quiet too.
    v.checked_at = 0;
    v.new_chapters = 0;
    v.gone = false;
    v.last_added_at = 0;
    v
}

pub(super) fn fandom_names(s: &Stamped) -> Vec<String> {
    serde_json::from_str(&s.value).unwrap_or_default()
}

impl Library {
    pub(super) fn state_of_row(&self, conn: &Connection, row: &FicRow) -> Result<FicState> {
        let id = row.id;
        let shas: Vec<String> = {
            let mut stmt =
                conn.prepare("SELECT sha256 FROM originals WHERE fic_id = ?1 ORDER BY sha256")?;
            let rows = stmt.query_map(params![id], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let stamped = |field: &str, value: String| -> Result<Stamped> {
            Ok(Stamped {
                value,
                at: stamp::get(conn, id, field)?,
            })
        };
        let names: Vec<String> = store::stored_fandoms_of(conn, id)?
            .into_iter()
            .map(|f| f.name)
            .collect();
        let answers = store::answer_rows(conn, id)?
            .into_iter()
            .map(|(k, d, at)| (k, AnswerState { decision: d, at }))
            .collect();
        let removed_at = if row.removed {
            stamp::get(conn, id, "removed")?
        } else {
            0
        };
        let spot = conn
            .query_row(
                "SELECT chapter, block, char, text, progress, at FROM spots WHERE fic_id = ?1",
                params![id],
                |r| {
                    Ok(SpotState {
                        chapter: r.get(0)?,
                        block: r.get(1)?,
                        ch: r.get(2)?,
                        text: r.get(3)?,
                        progress: r.get(4)?,
                        at: r.get(5)?,
                    })
                },
            )
            .optional()?;
        let bookmarks = {
            let mut stmt = conn.prepare(
                "SELECT id, chapter, block, char, text, note, created_at, at, removed FROM bookmarks WHERE fic_id = ?1 ORDER BY id",
            )?;
            let rows = stmt.query_map(params![id], |r| {
                Ok(BookmarkState {
                    id: r.get(0)?,
                    chapter: r.get(1)?,
                    block: r.get(2)?,
                    ch: r.get(3)?,
                    text: r.get(4)?,
                    note: r.get(5)?,
                    created_at: r.get(6)?,
                    at: r.get(7)?,
                    removed: r.get::<_, i64>(8)? != 0,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let edits = store::edits_of(conn, id)?
            .into_iter()
            .map(|e| EditState {
                id: e.id,
                everywhere: e.everywhere,
                chapter: e.chapter,
                nth: e.nth,
                old: e.old,
                new: e.new,
                made_at: e.made_at,
                at: e.at,
                removed: e.removed,
            })
            .collect();
        let (checked_at, new_chapters, gone, last_added_at): (i64, i64, i64, i64) = conn
            .query_row(
                "SELECT checked_at, new_chapters, gone, last_added_at FROM checks WHERE fic_id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .unwrap_or((0, 0, 0, 0));
        Ok(FicState {
            uid: row.uid.clone(),
            site: row.site.as_str().to_string(),
            number: row.site_number.clone(),
            added_at: row.added_at.clone(),
            removed: row.removed,
            removed_at,
            shas,
            current: store::current_sha(conn, id)?.unwrap_or_default(),
            current_at: stamp::get(conn, id, "original")?,
            current_chapters: row.chapters,
            current_words: row.words,
            title: stamped("title", row.title.clone())?,
            author: stamped("author", row.author.clone())?,
            pairing: stamped("pairing", row.pairing.clone().unwrap_or_default())?,
            summary: stamped("summary", row.summary.clone().unwrap_or_default())?,
            fic_status: stamped("fic_status", row.fic_status.as_str().to_string())?,
            reading_status: stamped("reading_status", row.reading_status.as_str().to_string())?,
            shelves: stamped("shelves", serde_json::to_string(&row.shelves)?)?,
            series: stamped("series", serde_json::to_string(&row.series)?)?,
            source: {
                let mut s = stamped(
                    "source",
                    format!(
                        "{}|{}",
                        row.site.as_str(),
                        row.source_url.as_deref().unwrap_or("")
                    ),
                )?;
                if s.at == 0 {
                    s.value.clear();
                }
                s
            },
            fandoms: stamped("fandoms", serde_json::to_string(&names)?)?,
            answers,
            spot,
            bookmarks,
            checked_at,
            new_chapters,
            gone: gone != 0,
            last_added_at,
            edits,
        })
    }

    /// Every book with its id, and the ones deleted for good as removed books. Those have
    /// their old id below zero, as there is no row for it.
    pub(super) fn export_entries(&self) -> Result<Vec<(i64, FicState)>> {
        let conn = self.conn();
        let rows = store::all_fics(&conn)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            out.push((row.id, self.state_of_row(&conn, row)?));
        }
        out.extend(deleted_states(&conn)?);
        Ok(out)
    }

    pub(super) fn state_of(&self, id: i64) -> Result<FicState> {
        let conn = self.conn();
        let row = store::fic(&conn, id)?.ok_or(Error::NoFic(id))?;
        self.state_of_row(&conn, &row)
    }

    /// This library's state, as the other side needs it.
    pub fn export_state(&self) -> Result<LibraryState> {
        let fics = self.export_entries()?.into_iter().map(|(_, s)| s).collect();
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT DISTINCT f.name, f.colour, f.stamp FROM fandoms f WHERE EXISTS(SELECT 1 FROM fic_fandoms ff WHERE ff.fandom_id = f.id) OR EXISTS(SELECT 1 FROM fandom_merges m WHERE m.into_name = f.name COLLATE NOCASE) ORDER BY f.name COLLATE NOCASE",
        )?;
        let fandoms = stmt
            .query_map([], |r| {
                Ok(FandomState {
                    name: r.get(0)?,
                    colour: r.get(1)?,
                    at: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(LibraryState {
            device_id: stamp::get_meta(&conn, "device_id")?.unwrap_or_default(),
            device_name: stamp::get_meta(&conn, "device_name")?
                .unwrap_or_else(|| "This device".into()),
            fics,
            fandoms,
            merges: store::merge_rows(&conn)?
                .into_iter()
                .map(|m| MergeState {
                    name: m.name,
                    into: m.into,
                    at: m.at,
                })
                .collect(),
            spelling: {
                let (canadian, at) = crate::typos::spelling_of(&conn)?;
                Some(SpellingState { canadian, at })
            },
        })
    }
}
