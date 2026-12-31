//! Fics that were removed: on one side only, or for good.

use super::*;

impl Library {
    /// Removals on other devices that are waiting for an answer here.
    pub fn removal_asks(&self) -> Result<Vec<RemovalAsk>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT a.fic_id, f.title, f.author, a.from_name, a.removed_at FROM asks a JOIN fics f ON f.id = a.fic_id ORDER BY a.fic_id",
        )?;
        let rows = stmt.query_map([], |r| {
            let at: i64 = r.get(4)?;
            Ok(RemovalAsk {
                fic_id: r.get(0)?,
                title: r.get(1)?,
                author: r.get(2)?,
                from_name: r.get(3)?,
                removed_at: (at > 0).then(|| iso_time(at / 1000)),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Answers a removal ask. `remove` removes the book here too. Otherwise the book stays,
    /// and that removal is not asked about again unless it is put back and removed again.
    pub fn answer_removal(&self, fic_id: i64, remove: bool) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let (uid, at) = {
            let conn = self.conn();
            let row = store::fic(&conn, fic_id)?.ok_or(Error::NoFic(fic_id))?;
            let at: Option<i64> = conn
                .query_row(
                    "SELECT removed_at FROM asks WHERE fic_id = ?1",
                    params![fic_id],
                    |r| r.get(0),
                )
                .optional()?;
            let at = at.ok_or_else(|| {
                Error::Invalid("That book has no removal waiting for an answer.".into())
            })?;
            (row.uid, at)
        };
        if remove {
            self.remove_fic(fic_id)?;
        } else {
            let conn = self.conn();
            conn.execute(
                "INSERT OR REPLACE INTO kept_removals (fic_uid, removed_at) VALUES (?1, ?2)",
                params![uid, at],
            )?;
        }
        let conn = self.conn();
        conn.execute("DELETE FROM asks WHERE fic_id = ?1", params![fic_id])?;
        Ok(())
    }

    /// Deletes a removed book for good: its files, answers, edits, reading spot and bookmarks.
    /// Only what a sync needs to know it again is kept.
    pub fn delete_fic(&self, id: i64) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = self.state_of(id)?;
        if !state.removed {
            return Err(Error::Invalid(
                "Remove the fic from the library first.".into(),
            ));
        }
        state.answers.clear();
        state.edits.clear();
        state.bookmarks.clear();
        state.spot = None;
        state.summary.value.clear();
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            tx.execute(
                "INSERT OR REPLACE INTO deleted (fic_id, state) VALUES (?1, ?2)",
                params![id, serde_json::to_string(&state)?],
            )?;
            tx.execute("DELETE FROM fics WHERE id = ?1", params![id])?;
            tx.commit()?;
        }
        // Files last: with the row gone nothing reads them, so one that stays does no harm.
        self.bump_build(id);
        *self.reader.lock().unwrap_or_else(|e| e.into_inner()) = None;
        for sha in &state.shas {
            let _ = files::remove_if_there(&self.layout.original(sha));
        }
        let _ = files::remove_if_there(&self.layout.clean(id));
        let mine = format!("{id}-");
        for entry in fs::read_dir(self.layout.covers_dir())?.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&mine) {
                let _ = files::remove_if_there(&entry.path());
            }
        }
        Ok(())
    }

    /// A book that was deleted for good is added again: other devices may send it too.
    pub(crate) fn forget_deleted(
        &self,
        identity: &crate::source::Identity,
        title: &str,
        author: &str,
        sha: &str,
    ) -> Result<()> {
        let conn = self.conn();
        let named = title != NO_TITLE && author != NO_AUTHOR;
        for (id, s) in deleted_states(&conn)? {
            let same = (identity.site.as_str() != "other"
                && identity.number.is_some()
                && s.site == identity.site.as_str()
                && s.number == identity.number)
                || s.shas.iter().any(|x| x == sha)
                || (named
                    && s.title.value.to_lowercase() == title.to_lowercase()
                    && s.author.value.to_lowercase() == author.to_lowercase());
            if same {
                conn.execute("DELETE FROM deleted WHERE fic_id = ?1", params![-id])?;
            }
        }
        Ok(())
    }

    pub(super) fn clear_ask(&self, id: i64) -> Result<bool> {
        let conn = self.conn();
        Ok(conn.execute("DELETE FROM asks WHERE fic_id = ?1", params![id])? > 0)
    }
}
