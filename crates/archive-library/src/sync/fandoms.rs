//! Fandoms from the other side: their names, colours and merges.

use super::*;

pub(super) fn ensure_fandom(
    conn: &Connection,
    name: &str,
    info: Option<&FandomState>,
) -> Result<i64> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM fandoms WHERE name = ?1 COLLATE NOCASE",
            params![name],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let remote_colour = info.and_then(|f| colour::normalize(&f.colour));
    let colour_hex = match remote_colour {
        Some(c) => c,
        None => {
            let used = store::fandom_colours(conn)?;
            colour::pick_for(name, &used).to_string()
        }
    };
    let at = info.map(|f| f.at).unwrap_or(0);
    conn.execute(
        "INSERT INTO fandoms (name, colour, colour_set_by_user, stamp) VALUES (?1, ?2, ?3, ?4)",
        params![name, colour_hex, (at > 0) as i64, at],
    )?;
    Ok(conn.last_insert_rowid())
}

impl Library {
    /// Takes the other side's newer fandom merges, and redraws the books that change name.
    pub(super) fn take_merges(
        &self,
        remote: &LibraryState,
        report: &mut ApplyReport,
    ) -> Result<()> {
        if remote.merges.is_empty() {
            return Ok(());
        }
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let changed: Vec<i64> = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let shown = |tx: &Connection| -> Result<Vec<(i64, Vec<String>)>> {
                let mut out = Vec::new();
                for row in store::all_fics(tx)? {
                    let names = store::fandoms_of(tx, row.id)?;
                    out.push((row.id, names.into_iter().map(|f| f.name).collect()));
                }
                Ok(out)
            };
            let before = shown(&tx)?;
            let mine = store::merge_rows(&tx)?;
            for m in &remote.merges {
                let name = crate::source::tidy_title(&m.name);
                let into = crate::source::tidy_title(&m.into);
                if name.is_empty() || name.eq_ignore_ascii_case(&into) {
                    continue;
                }
                let here = mine.iter().find(|x| x.name.eq_ignore_ascii_case(&name));
                if here.is_some_and(|h| (h.at, &h.into) >= (m.at, &into)) {
                    continue;
                }
                if !into.is_empty() {
                    let info = remote
                        .fandoms
                        .iter()
                        .find(|f| f.name.eq_ignore_ascii_case(&into));
                    ensure_fandom(&tx, &into, info)?;
                }
                tx.execute(
                    "INSERT OR REPLACE INTO fandom_merges (name, into_name, at) VALUES (?1, ?2, ?3)",
                    params![name, into, m.at],
                )?;
            }
            let after = shown(&tx)?;
            tx.commit()?;
            before
                .into_iter()
                .zip(after)
                .filter(|(b, a)| b != a)
                .map(|(b, _)| b.0)
                .collect()
        };
        if !changed.is_empty() {
            report.changed += 1;
        }
        for fic in changed {
            self.rebuild_locked(fic, None)?;
        }
        Ok(())
    }

    /// Takes the other side's colour for a fandom when it is newer. Only existing fandoms
    /// are changed here; new ones come in with their fics.
    pub(super) fn merge_fandom(&self, rf: &FandomState, report: &mut ApplyReport) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let Some(remote_colour) = colour::normalize(&rf.colour) else {
            return Ok(());
        };
        let (fics, colour_changed) = {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let found: Option<(i64, String, i64)> = tx
                .query_row(
                    "SELECT id, colour, stamp FROM fandoms WHERE name = ?1 COLLATE NOCASE",
                    params![rf.name],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let Some((id, colour_now, stamp_now)) = found else {
                return Ok(());
            };
            // Automatic colours carry stamp 0 and still follow the tie rule, so both
            // sides settle on the same colour.
            let remote_wins =
                rf.at > stamp_now || (rf.at == stamp_now && remote_colour > colour_now);
            if !remote_wins {
                return Ok(());
            }
            tx.execute(
                "UPDATE fandoms SET colour = ?2, stamp = ?3, colour_set_by_user = ?4 WHERE id = ?1",
                params![id, remote_colour, rf.at, (rf.at > 0) as i64],
            )?;
            let colour_changed = colour_now != remote_colour;
            let fics: Vec<i64> = if colour_changed {
                crate::edit::fics_shown_under(&tx, id)?
            } else {
                Vec::new()
            };
            tx.commit()?;
            (fics, colour_changed)
        };
        if colour_changed {
            report.changed += 1;
        }
        for fic in fics {
            self.rebuild_locked(fic, None)?;
        }
        Ok(())
    }
}
