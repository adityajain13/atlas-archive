//! A person's edits: details, reading status, removal, fandoms and colours.

use crate::colour;
use crate::error::{Error, Result};
use crate::source;
use crate::stamp;
use crate::store;
use crate::types::{FandomRow, FicDetail, FicPatch, ReadingStatus};
use crate::Library;
use rusqlite::{params, OptionalExtension};
use std::collections::HashSet;

fn require_text(what: &str, value: &str) -> Result<String> {
    let t = source::tidy_title(value);
    if t.is_empty() {
        return Err(Error::Invalid(format!("The {what} cannot be empty.")));
    }
    Ok(t)
}

impl Library {
    /// Applies the patch, records each changed field so a later re-import keeps it,
    /// and rebuilds the book (its clean copy and cover follow the new text).
    pub fn update_fic(&self, id: i64, patch: FicPatch) -> Result<FicDetail> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut conn = self.conn();
            store::fic(&conn, id)?.ok_or(Error::NoFic(id))?;
            let tx = conn.transaction()?;
            let at = stamp::next(&tx)?;
            let mut edited: Vec<&str> = Vec::new();
            if let Some(t) = &patch.title {
                let t = require_text("title", t)?;
                tx.execute("UPDATE fics SET title = ?2 WHERE id = ?1", params![id, t])?;
                edited.push("title");
            }
            if let Some(a) = &patch.author {
                let a = require_text("author", a)?;
                tx.execute("UPDATE fics SET author = ?2 WHERE id = ?1", params![id, a])?;
                edited.push("author");
            }
            if let Some(names) = &patch.fandoms {
                let mut list: Vec<String> = Vec::new();
                for n in names {
                    let t = source::tidy_title(n);
                    if !t.is_empty() && !list.iter().any(|x: &String| x.eq_ignore_ascii_case(&t)) {
                        list.push(t);
                    }
                }
                if list.is_empty() {
                    return Err(Error::Invalid(
                        "A book needs at least one fandom. Use \"No fandom yet\" if none applies."
                            .into(),
                    ));
                }
                tx.execute("DELETE FROM fic_fandoms WHERE fic_id = ?1", params![id])?;
                for (pos, name) in list.iter().enumerate() {
                    let existing: Option<i64> = tx
                        .query_row(
                            "SELECT id FROM fandoms WHERE name = ?1 COLLATE NOCASE",
                            params![name],
                            |r| r.get(0),
                        )
                        .optional()?;
                    let fid = match existing {
                        Some(f) => f,
                        None => {
                            let used = store::fandom_colours(&tx)?;
                            tx.execute(
                                "INSERT INTO fandoms (name, colour, colour_set_by_user) VALUES (?1, ?2, 0)",
                                params![name, colour::pick_for(name, &used)],
                            )?;
                            tx.last_insert_rowid()
                        }
                    };
                    tx.execute(
                        "INSERT OR IGNORE INTO fic_fandoms (fic_id, fandom_id, position) VALUES (?1, ?2, ?3)",
                        params![id, fid, pos as i64],
                    )?;
                }
                edited.push("fandoms");
            }
            if let Some(p) = &patch.pairing {
                let v = p
                    .as_ref()
                    .map(|s| source::tidy_title(s))
                    .filter(|s| !s.is_empty());
                tx.execute("UPDATE fics SET pairing = ?2 WHERE id = ?1", params![id, v])?;
                edited.push("pairing");
            }
            if let Some(s) = patch.fic_status {
                tx.execute(
                    "UPDATE fics SET fic_status = ?2 WHERE id = ?1",
                    params![id, s.as_str()],
                )?;
                edited.push("fic_status");
            }
            if let Some(s) = &patch.summary {
                let v = s
                    .as_ref()
                    .map(|t| t.trim().to_string())
                    .filter(|t| !t.is_empty());
                tx.execute("UPDATE fics SET summary = ?2 WHERE id = ?1", params![id, v])?;
                edited.push("summary");
            }
            if let Some(r) = patch.reading_status {
                tx.execute(
                    "UPDATE fics SET reading_status = ?2 WHERE id = ?1",
                    params![id, r.as_str()],
                )?;
                stamp::set(&tx, id, "reading_status", at)?;
            }
            for field in edited {
                tx.execute(
                    "INSERT OR IGNORE INTO edits (fic_id, field) VALUES (?1, ?2)",
                    params![id, field],
                )?;
                stamp::set(&tx, id, field, at)?;
            }
            tx.commit()?;
        }
        self.rebuild_locked(id, None)?;
        self.get_fic(id)
    }

    pub fn set_reading_status(&self, ids: &[i64], status: ReadingStatus) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let at = stamp::next(&tx)?;
        for id in ids {
            let n = tx.execute(
                "UPDATE fics SET reading_status = ?2 WHERE id = ?1",
                params![id, status.as_str()],
            )?;
            if n == 0 {
                return Err(Error::NoFic(*id));
            }
            stamp::set(&tx, *id, "reading_status", at)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove_fic(&self, id: i64) -> Result<()> {
        self.set_removed(id, true)
    }

    pub fn put_back_fic(&self, id: i64) -> Result<()> {
        self.set_removed(id, false)
    }

    /// Removing a book stamps the removal, which is what a removal ask compares. Removing
    /// a book that is already removed keeps the first stamp. Putting it back clears it.
    pub(crate) fn set_removed(&self, id: i64, removed: bool) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let was: Option<i64> = tx
            .query_row("SELECT removed FROM fics WHERE id = ?1", params![id], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(was) = was else {
            return Err(Error::NoFic(id));
        };
        tx.execute(
            "UPDATE fics SET removed = ?2 WHERE id = ?1",
            params![id, removed as i64],
        )?;
        match (was != 0, removed) {
            (false, true) => {
                let at = stamp::next(&tx)?;
                stamp::set(&tx, id, "removed", at)?;
            }
            (true, false) => stamp::clear(&tx, id, "removed")?,
            _ => {}
        }
        tx.commit()?;
        Ok(())
    }

    /// Sets a fandom's colour and redraws the covers of its books.
    pub fn set_fandom_colour(&self, id: i64, colour_hex: &str) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let norm = colour::normalize(colour_hex)
            .ok_or_else(|| Error::Invalid("The colour must look like #1d2f4a.".into()))?;
        let fics = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let n = tx.execute(
                "UPDATE fandoms SET colour = ?2, colour_set_by_user = 1 WHERE id = ?1",
                params![id, norm],
            )?;
            if n == 0 {
                return Err(Error::Invalid("That fandom is not in the library.".into()));
            }
            tx.execute(
                "UPDATE fandoms SET stamp = ?2 WHERE id = ?1",
                params![id, stamp::next(&tx)?],
            )?;
            let fics = fics_of_fandom(&tx, id)?;
            tx.commit()?;
            fics
        };
        for fic in fics {
            self.rebuild_locked(fic, None)?;
        }
        Ok(())
    }

    /// Renames a fandom. A name that already exists merges the two. Returns the fandom list.
    pub fn rename_fandom(&self, id: i64, name: &str) -> Result<Vec<FandomRow>> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let name = require_text("fandom name", name)?;
        let fics = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let exists: Option<(i64, String)> = tx
                .query_row(
                    "SELECT id, name FROM fandoms WHERE id = ?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if exists.is_none() {
                return Err(Error::Invalid("That fandom is not in the library.".into()));
            }
            let target: Option<i64> = tx
                .query_row(
                    "SELECT id FROM fandoms WHERE name = ?1 COLLATE NOCASE AND id <> ?2",
                    params![name, id],
                    |r| r.get(0),
                )
                .optional()?;
            let mut fics = fics_of_fandom(&tx, id)?;
            match target {
                Some(t) => {
                    // Merge: move each book's link to the existing fandom, unless the book already has it.
                    let links: Vec<(i64, i64)> = {
                        let mut stmt = tx.prepare(
                            "SELECT fic_id, position FROM fic_fandoms WHERE fandom_id = ?1",
                        )?;
                        let rows = stmt.query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?)))?;
                        rows.collect::<rusqlite::Result<Vec<_>>>()?
                    };
                    for (fic, pos) in links {
                        let already: bool = tx.query_row(
                            "SELECT EXISTS(SELECT 1 FROM fic_fandoms WHERE fic_id = ?1 AND fandom_id = ?2)",
                            params![fic, t],
                            |r| r.get(0),
                        )?;
                        if already {
                            tx.execute(
                                "DELETE FROM fic_fandoms WHERE fic_id = ?1 AND position = ?2",
                                params![fic, pos],
                            )?;
                        } else {
                            tx.execute(
                                "UPDATE fic_fandoms SET fandom_id = ?3 WHERE fic_id = ?1 AND position = ?2",
                                params![fic, pos, t],
                            )?;
                        }
                    }
                    tx.execute("DELETE FROM fandoms WHERE id = ?1", params![id])?;
                }
                None => {
                    tx.execute(
                        "UPDATE fandoms SET name = ?2 WHERE id = ?1",
                        params![id, name],
                    )?;
                }
            }
            let mut seen = HashSet::new();
            fics.retain(|f| seen.insert(*f));
            tx.commit()?;
            fics
        };
        // The name is now the person's choice for these books. A newer copy must not
        // bring back the old name, so they are marked as edited.
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let at = stamp::next(&tx)?;
            for fic in &fics {
                tx.execute(
                    "INSERT OR IGNORE INTO edits (fic_id, field) VALUES (?1, 'fandoms')",
                    params![fic],
                )?;
                stamp::set(&tx, *fic, "fandoms", at)?;
            }
            tx.commit()?;
        }
        for fic in fics {
            self.rebuild_locked(fic, None)?;
        }
        self.list_fandoms()
    }
}

fn fics_of_fandom(conn: &rusqlite::Connection, fandom: i64) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare("SELECT DISTINCT fic_id FROM fic_fandoms WHERE fandom_id = ?1")?;
    let rows = stmt.query_map(params![fandom], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
