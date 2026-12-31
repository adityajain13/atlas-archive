//! Runs the fixes and edits when a clean copy is made, and says which books have to be made again.

use super::*;

/// What one run of the typo pass leaves for the book's rows and its stored report.
pub(crate) struct Applied {
    /// The clean copy with fixes and edits applied; this is what the book exports.
    pub epub: Vec<u8>,
    pub fixes: Vec<Fix>,
    pub edit_places: BTreeMap<String, usize>,
    /// The label of each chapter of the clean copy, by spine index.
    pub labels: Vec<String>,
    /// Empty when nothing is applied; otherwise changes when the applied text does.
    pub text_version: String,
    pub typos_unsure: i64,
    pub typos_new: i64,
    /// Words changed to Canadian spelling.
    pub respelt: usize,
}

/// Runs the typo pass for one book. A failure keeps the book without fixes and records
/// a problem line in its report, so the book is still made.
pub(crate) fn apply(
    clean: &[u8],
    answers: &Answers,
    edits: &[EditRow],
    language: Option<&str>,
    canadian: bool,
    report: &mut Report,
) -> Applied {
    let live: Vec<&EditRow> = edits.iter().filter(|e| !e.removed).collect();
    let core_edits: Vec<CoreEdit> = live
        .iter()
        .map(|e| CoreEdit {
            id: e.id.clone(),
            everywhere: e.everywhere,
            chapter: e.chapter.max(0) as usize,
            nth: e.nth.max(0) as usize,
            old: e.old.clone(),
            new: e.new.clone(),
        })
        .collect();
    let canadian = canadian && answers.0.get(SPELLING_KEY) != Some(&Decision::Keep);
    match ctypo::run_spelt(clean, answers, &core_edits, language, canadian) {
        Ok(ran) => {
            report.problems.extend(ran.problems.iter().cloned());
            let edit_places: BTreeMap<String, usize> = core_edits
                .iter()
                .zip(ran.edits.iter())
                .map(|(e, n)| (e.id.clone(), *n))
                .collect();
            let labels = if ran.fixes.is_empty() && core_edits.is_empty() {
                Vec::new()
            } else {
                chapter_labels(&ran.epub, report)
            };
            let typos_unsure = ran
                .fixes
                .iter()
                .filter(|f| f.state == FixState::Unsure)
                .count() as i64;
            let typos_new = ran
                .fixes
                .iter()
                .filter(|f| f.state == FixState::Fixed && f.sure && !f.answered)
                .count() as i64;
            let text_version = version_of(&ran.fixes, &core_edits, &ran.edits, ran.respelt);
            Applied {
                epub: ran.epub,
                fixes: ran.fixes,
                edit_places,
                labels,
                text_version,
                typos_unsure,
                typos_new,
                respelt: ran.respelt,
            }
        }
        Err(e) => {
            report.problems.push(format!(
                "Typo fixes could not be run on this book, so its text has none: {e}"
            ));
            Applied {
                epub: clean.to_vec(),
                fixes: Vec::new(),
                edit_places: BTreeMap::new(),
                labels: Vec::new(),
                text_version: String::new(),
                typos_unsure: 0,
                typos_new: 0,
                respelt: 0,
            }
        }
    }
}

/// The label of each chapter of the clean copy: the report's title, or "Part n".
pub(super) fn chapter_labels(epub: &[u8], report: &Report) -> Vec<String> {
    let Ok(book) = Epub::open(epub) else {
        return Vec::new();
    };
    book.chapters
        .iter()
        .enumerate()
        .map(|(i, ch)| {
            report
                .chapters
                .iter()
                .find(|c| c.path == ch.path)
                .map(|c| source::chapter_label(&c.title))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| format!("Part {}", i + 1))
        })
        .collect()
}

/// First 12 hex digits over what the text is made of: each applied fix's key and new text,
/// and each edit that changed a place. Empty when nothing is applied.
pub(super) fn version_of(
    fixes: &[Fix],
    edits: &[CoreEdit],
    places: &[usize],
    respelt: usize,
) -> String {
    let mut text = String::new();
    if respelt > 0 {
        text = format!("canadian {RULES} {respelt}\n");
    }
    for f in fixes.iter().filter(|f| f.state == FixState::Fixed) {
        text.push_str(&f.key);
        text.push('\n');
        text.push_str(&f.new);
        text.push('\n');
    }
    for (e, n) in edits.iter().zip(places) {
        if *n > 0 {
            text.push_str(&e.id);
            text.push('\n');
            text.push_str(&e.new);
            text.push('\n');
        }
    }
    if text.is_empty() {
        String::new()
    } else {
        sha256_hex(text.as_bytes())[..12].to_string()
    }
}

/// Whether Canadian spelling is on, and when a person last chose.
pub(crate) fn spelling_of(conn: &Connection) -> Result<(bool, i64)> {
    let on = stamp::get_meta(conn, "canadian")?.is_none_or(|v| v != "0");
    let at = stamp::get_meta(conn, "canadian_at")?
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    Ok((on, at))
}

/// Saves the choice, and marks every book to be built again when it is another one.
pub(crate) fn put_spelling(conn: &Connection, on: bool, at: i64) -> Result<()> {
    let changes = spelling_of(conn)?.0 != on;
    stamp::set_meta(conn, "canadian", if on { "1" } else { "0" })?;
    stamp::set_meta(conn, "canadian_at", &at.to_string())?;
    if changes {
        conn.execute("UPDATE fics SET typo_rules = 0", [])?;
    }
    Ok(())
}

impl Library {
    /// Whether American spelling is shown as Canadian. On until a person turns it off.
    pub fn canadian_spelling(&self) -> Result<bool> {
        Ok(spelling_of(&self.conn())?.0)
    }

    /// Turns Canadian spelling on or off, here and at the next sync on the other devices.
    /// The books follow with the next [`Library::refresh_fixes`].
    pub fn set_canadian_spelling(&self, on: bool) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if spelling_of(&tx)?.0 != on {
            let at = stamp::next(&tx)?;
            put_spelling(&tx, on, at)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Whether a book waits for [`Library::refresh_fixes`].
    pub fn fixes_wait(&self) -> Result<bool> {
        Ok(self.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM fics WHERE removed = 0 AND typo_rules < ?1)",
            params![RULES],
            |r| r.get(0),
        )?)
    }

    /// Typo fixes for old books, made again under the current rules. The most recently read
    /// books go first. `progress` gets (done, total) after each book. A book that fails is
    /// marked, so it is not tried again on every start; the next run of the rules tries it.
    pub fn refresh_fixes(
        &self,
        cancel: &AtomicBool,
        progress: &dyn Fn(usize, usize),
    ) -> Result<()> {
        let ids: Vec<i64> = {
            let conn = self.conn();
            let mut stmt = conn.prepare(
                "SELECT f.id FROM fics f LEFT JOIN spots s ON s.fic_id = f.id
                 WHERE f.removed = 0 AND f.typo_rules < ?1
                 ORDER BY (s.at IS NULL), s.at DESC, f.id",
            )?;
            let rows = stmt.query_map(params![RULES], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let total = ids.len();
        progress(0, total);
        for (n, id) in ids.into_iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            {
                let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
                if let Err(e) = self.rebuild_locked(id, None) {
                    eprintln!("Typo fixes could not be refreshed for book {id}: {e}");
                    let conn = self.conn();
                    conn.execute(
                        "UPDATE fics SET typo_rules = ?2 WHERE id = ?1",
                        params![id, RULES],
                    )?;
                }
            }
            progress(n + 1, total);
        }
        Ok(())
    }
}
