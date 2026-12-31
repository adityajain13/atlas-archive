//! The list of fixes in Review, and the person's answers to them.

use super::*;

pub(super) fn kind_name(k: FixKind) -> &'static str {
    match k {
        FixKind::Doubled => "doubled",
        FixKind::Misspelt => "misspelt",
        FixKind::Stuck => "stuck",
        FixKind::Spacing => "spacing",
        FixKind::Spelling => "spelling",
    }
}

pub(super) fn state_name(s: FixState) -> &'static str {
    match s {
        FixState::Fixed => "fixed",
        FixState::Undone => "undone",
        FixState::Unsure => "unsure",
    }
}

pub(super) fn label_at(labels: &[String], chapter: usize) -> String {
    labels
        .get(chapter)
        .cloned()
        .unwrap_or_else(|| format!("Part {}", chapter + 1))
}

pub(super) enum Undo {
    Delete(String),
    Restore(EditRow),
}

impl Library {
    /// Typo fixes for one book or all of them, then the reader's edits. Read from the stored
    /// reports only; no book is opened. Removed books are left out.
    pub fn fixes_list(&self, fic_id: Option<i64>) -> Result<Vec<FixItem>> {
        let conn = self.conn();
        let rows = match fic_id {
            Some(id) => vec![store::fic(&conn, id)?.ok_or(Error::NoFic(id))?],
            None => store::all_fics(&conn)?,
        };
        let canadian = spelling_of(&conn)?.0;
        let mut out = Vec::new();
        for row in rows.iter().filter(|r| !r.removed) {
            let Some(stored) = store::report(&conn, row.id)? else {
                continue;
            };
            let mut fixes: Vec<&Fix> = stored.typos.iter().collect();
            // Stable sort: the core's place order holds within a chapter.
            fixes.sort_by_key(|f| f.chapter);
            for f in fixes {
                out.push(FixItem {
                    key: f.key.clone(),
                    fic_id: row.id,
                    fic_title: row.title.clone(),
                    chapter: label_at(&stored.chapter_labels, f.chapter),
                    kind: kind_name(f.kind).to_string(),
                    state: state_name(f.state).to_string(),
                    sure: f.sure,
                    answered: f.answered,
                    old: f.old.clone(),
                    new: f.new.clone(),
                    before: f.before.clone(),
                    after: f.after.clone(),
                    places: 1,
                });
            }
            let answers = store::answers(&conn, row.id)?;
            let spelling = answers.0.get(SPELLING_KEY).copied();
            let undone = spelling == Some(Decision::Keep);
            if stored.respelt > 0 || (undone && canadian) {
                out.push(FixItem {
                    key: SPELLING_KEY.to_string(),
                    fic_id: row.id,
                    fic_title: row.title.clone(),
                    chapter: String::new(),
                    kind: "canadian".to_string(),
                    state: if undone { "undone" } else { "fixed" }.to_string(),
                    sure: true,
                    answered: spelling.is_some(),
                    old: String::new(),
                    new: String::new(),
                    before: String::new(),
                    after: String::new(),
                    places: stored.respelt as i64,
                });
            }
            for e in store::edits_of(&conn, row.id)?
                .iter()
                .filter(|e| !e.removed)
            {
                out.push(FixItem {
                    key: e.id.clone(),
                    fic_id: row.id,
                    fic_title: row.title.clone(),
                    chapter: label_at(&stored.chapter_labels, e.chapter.max(0) as usize),
                    kind: "mine".to_string(),
                    state: "fixed".to_string(),
                    sure: true,
                    answered: answers.0.contains_key(&format!("{EDIT_PREFIX}{}", e.id)),
                    old: e.old.clone(),
                    new: e.new.clone(),
                    before: String::new(),
                    after: String::new(),
                    places: stored.edit_places.get(&e.id).copied().unwrap_or(0) as i64,
                });
            }
        }
        Ok(out)
    }

    /// Saves one decision for each typo fix, as one batch, then rebuilds each book once.
    /// `apply` true takes the fix; false keeps the author's text. One of the reader's own edits
    /// can only be kept here: [`Library::edit_remove`] takes it out.
    pub fn fixes_answer(&self, items: &[FixRef], apply: bool) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        // Every key is checked against its book first, so a bad one writes nothing.
        let mut rows: Vec<(i64, String)> = Vec::new();
        // Keeping an edit changes no text, so its book is not rebuilt for it.
        let mut fics: Vec<i64> = Vec::new();
        {
            let conn = self.conn();
            for item in items {
                if item.key == SPELLING_KEY {
                    store::fic(&conn, item.fic_id)?.ok_or(Error::NoFic(item.fic_id))?;
                    let was = store::answers(&conn, item.fic_id)?;
                    let undone = was.0.get(SPELLING_KEY) == Some(&Decision::Keep);
                    rows.push((item.fic_id, item.key.clone()));
                    if undone == apply && !fics.contains(&item.fic_id) {
                        fics.push(item.fic_id);
                    }
                    continue;
                }
                let is_edit = apply
                    && store::edits_of(&conn, item.fic_id)?
                        .iter()
                        .any(|e| e.id == item.key && !e.removed);
                if is_edit {
                    rows.push((item.fic_id, format!("{EDIT_PREFIX}{}", item.key)));
                    continue;
                }
                if !item.key.starts_with(PREFIX) {
                    return Err(Error::NoItem(item.key.clone()));
                }
                let stored = store::report(&conn, item.fic_id)?.ok_or(Error::NoFic(item.fic_id))?;
                if !stored.typos.iter().any(|f| f.key == item.key) {
                    return Err(Error::NoItem(item.key.clone()));
                }
                rows.push((item.fic_id, item.key.clone()));
                if !fics.contains(&item.fic_id) {
                    fics.push(item.fic_id);
                }
            }
        }
        let word = if apply { "cut" } else { "keep" };
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let batch: i64 = tx.query_row(
                "SELECT COALESCE(MAX(batch), 0) + 1 FROM answers WHERE batch > 0",
                [],
                |r| r.get(0),
            )?;
            let at = now_iso();
            let at_ms = stamp::next(&tx)?;
            let mut seen: std::collections::HashSet<(i64, String)> = Default::default();
            for (fic_id, key) in &rows {
                if seen.insert((*fic_id, key.clone())) {
                    tx.execute(
                        "INSERT INTO answers (fic_id, key, decision, at, batch, at_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![fic_id, key, word, at, batch, at_ms],
                    )?;
                }
            }
            tx.commit()?;
        }
        for fic_id in fics {
            self.rebuild_locked(fic_id, None)?;
        }
        Ok(())
    }
}
