//! Rebuilds everything derived from one book: the clean EPUB, the report, the
//! metadata and the cover. Every change to a book goes through here, so answers,
//! edits and re-imports all end in the same state.
//!
//! Locking: the caller holds the work lock. The database lock is held only for
//! the short reads and the final commit, never while cleaning or rendering.

use crate::build::{self, ExportMeta, Prepared};
use crate::colour;
use crate::cover::{self, CoverInput};
use crate::error::{Error, Result};
use crate::files::{remove_if_there, write_atomic, Layout};
use crate::store::{self, FicRow, StoredReport};
use crate::types::{FicStatus, Site};
use crate::typos::{self, Applied};
use crate::Library;
use archive_core::report::Outcome;
use archive_core::{Answers, Options};
use rusqlite::params;
use std::collections::HashSet;
use std::fs;

/// What a rebuild needs from the database, read in one short lock.
pub(crate) struct Snapshot {
    pub row: FicRow,
    pub sha: Option<String>,
    /// Answers for the note cleaner. Typo answers are kept apart in `typo_answers`.
    pub answers: Answers,
    pub typo_answers: Answers,
    /// The reader's own changes, removed ones included, in the order they are applied.
    pub text_edits: Vec<store::EditRow>,
    /// American spelling is shown as Canadian.
    pub canadian: bool,
    pub options: Options,
    pub edits: HashSet<String>,
    pub fandom_names: Vec<String>,
}

pub(crate) fn snapshot(conn: &rusqlite::Connection, id: i64) -> Result<Snapshot> {
    let row = store::fic(conn, id)?.ok_or(Error::NoFic(id))?;
    let options = store::report(conn, id)?
        .map(|s| s.report.options)
        .unwrap_or_default();
    let fandom_names = store::stored_fandoms_of(conn, id)?
        .into_iter()
        .map(|f| f.name)
        .collect();
    // Typo keys never reach the note cleaner, and note keys never reach the typo rules.
    let mut answers = store::answers(conn, id)?;
    let typo_answers = Answers(
        answers
            .0
            .iter()
            .filter(|(k, _)| k.starts_with(typos::PREFIX))
            .map(|(k, d)| (k.clone(), *d))
            .collect(),
    );
    answers.0.retain(|k, _| !k.starts_with(typos::PREFIX));
    Ok(Snapshot {
        sha: store::current_sha(conn, id)?,
        answers,
        typo_answers,
        text_edits: store::edits_of(conn, id)?,
        canadian: typos::spelling_of(conn)?.0,
        options,
        edits: store::edited_fields(conn, id)?,
        fandom_names,
        row,
    })
}

impl Library {
    /// Rebuilds one book from its original. `pre` skips the clean step when the
    /// caller has just done it (a new import).
    /// Counts one more rebuild of a book's clean copy.
    pub(crate) fn bump_build(&self, id: i64) {
        let mut builds = self.builds.lock().unwrap_or_else(|e| e.into_inner());
        *builds.entry(id).or_insert(0) += 1;
    }

    /// The rebuild count of a book's clean copy so far.
    pub(crate) fn build_count(&self, id: i64) -> u64 {
        let builds = self.builds.lock().unwrap_or_else(|e| e.into_inner());
        builds.get(&id).copied().unwrap_or(0)
    }

    pub(crate) fn rebuild_locked(&self, id: i64, pre: Option<Prepared>) -> Result<()> {
        let layout: Layout = self.layout.clone();
        let snap = {
            let conn = self.conn();
            snapshot(&conn, id)?
        };
        let mut prepared = match pre {
            Some(p) => p,
            None => {
                let sha = snap.sha.clone().ok_or_else(|| {
                    Error::Invalid(
                        "The original copy of this book is missing from the library.".into(),
                    )
                })?;
                let bytes = fs::read(layout.original(&sha))?;
                build::prepare(&bytes, &snap.options, &snap.answers)?
            }
        };

        // Values a person has changed stay; everything else follows the book.
        let edits = &snap.edits;
        let title = if edits.contains("title") {
            snap.row.title.clone()
        } else {
            prepared.title.clone()
        };
        let author = if edits.contains("author") {
            snap.row.author.clone()
        } else {
            prepared.author.clone()
        };
        let pairing = if edits.contains("pairing") {
            snap.row.pairing.clone()
        } else {
            prepared.pairing.clone()
        };
        // A series page can have named the series of a book whose own page did not.
        let series = if edits.contains("series") || prepared.series.is_empty() {
            snap.row.series.clone()
        } else {
            prepared.series.clone()
        };
        // A value filled in by a check stays while the original still has nothing for it.
        let filled = self.filled_fields(id)?;
        let summary = if edits.contains("summary")
            || (filled.summary && prepared.summary.as_deref().unwrap_or("").is_empty())
        {
            snap.row.summary.clone()
        } else {
            prepared.summary.clone()
        };
        let fic_status = if edits.contains("fic_status")
            || (filled.status && prepared.fic_status == FicStatus::Unknown)
        {
            snap.row.fic_status
        } else {
            prepared.fic_status
        };
        let updated = if filled.updated && prepared.updated.is_none() {
            snap.row.updated.clone()
        } else {
            prepared.updated.clone()
        };
        // Where the person says the book is from stays, until a copy taken later came from another
        // story page.
        let found = &prepared.identity;
        let (said_at, copy_at) = {
            let conn = self.conn();
            (
                crate::stamp::get(&conn, id, "source")?,
                crate::stamp::get(&conn, id, "original")?,
            )
        };
        let elsewhere = found.site != Site::Other
            && found.number.is_some()
            && (found.site != snap.row.site || found.number != snap.row.site_number);
        let said = edits.contains("source") && !(elsewhere && copy_at > said_at);
        let source_url = if said {
            snap.row.source_url.clone()
        } else {
            found.source_url.clone()
        };
        // A section of a site was taken for a fandom before.
        let kept: Vec<String> = snap
            .fandom_names
            .iter()
            .filter(|n| !crate::source::is_section(n))
            .cloned()
            .collect();
        let fandom_names: Vec<String> = if edits.contains("fandoms") && !kept.is_empty() {
            kept
        } else if prepared.fandom_names.is_empty() {
            vec![store::NO_FANDOM.to_string()]
        } else {
            prepared.fandom_names.clone()
        };

        // Colours: an existing fandom keeps its stored name and colour.
        let mut fandoms: Vec<(String, String)> = Vec::new();
        {
            let conn = self.conn();
            for name in &fandom_names {
                let found = store::fandom_by_name(&conn, name)?;
                fandoms.push(match found {
                    Some((n, c)) => (n, c),
                    None => {
                        let mut used = store::fandom_colours(&conn)?;
                        used.extend(fandoms.iter().map(|(_, c)| c.clone()));
                        (name.clone(), colour::pick_for(name, &used).to_string())
                    }
                });
            }
        }
        // The cover and the exported copy show merged fandoms under their one name.
        let mut shown: Vec<(String, String)> = Vec::new();
        {
            let conn = self.conn();
            for (name, colour_hex) in &fandoms {
                let one = store::shown_name(&conn, name)?;
                let pair = match store::fandom_by_name(&conn, &one)? {
                    Some(found) if !one.eq_ignore_ascii_case(name) => found,
                    _ => (name.clone(), colour_hex.clone()),
                };
                if !shown.iter().any(|(n, _)| n.eq_ignore_ascii_case(&pair.0)) {
                    shown.push(pair);
                }
            }
        }
        let input = CoverInput {
            fandoms: shown.clone(),
            title: title.clone(),
            author: author.clone(),
            words: prepared.words,
            seed: snap.row.seed.clone(),
        };
        let version = cover::version(&input);
        let big_path = layout.cover(id, &version, false);
        let small_path = layout.cover(id, &version, true);
        let need_render =
            version != snap.row.cover_version || !big_path.exists() || !small_path.exists();
        let (big, small) = if need_render {
            let (b, s) = cover::render_pair(&input)?;
            (Some(b), Some(s))
        } else {
            (None, None)
        };
        let big_bytes = match &big {
            Some(b) => b.clone(),
            None => fs::read(&big_path)?,
        };

        // Typo fixes and the reader's edits go onto the clean text the reader shows. A
        // failure keeps the book without them; it must never stop a book from being made.
        let typo: Applied = typos::apply(
            &prepared.clean,
            &snap.typo_answers,
            &snap.text_edits,
            prepared.language.as_deref(),
            snap.canadian,
            &mut prepared.report,
        );

        let export_meta = ExportMeta {
            title: title.clone(),
            author: author.clone(),
            fandoms: shown.iter().map(|(n, _)| n.clone()).collect(),
            source_url: source_url.clone(),
        };
        let clean_out = build::export(&typo.epub, &export_meta, &big_bytes)?;

        let report = &prepared.report;
        let review_count = report.count(Outcome::Review) as i64;
        let cut_count = build::note_cut_count(report);
        let translation_count = report
            .items
            .iter()
            .filter(|i| {
                i.outcome == Outcome::Keep
                    && i.category == archive_core::report::Category::Translation
            })
            .count() as i64;
        let stored = StoredReport {
            report: prepared.report.clone(),
            chapter_words: prepared.chapter_words.clone(),
            typos: typo.fixes.clone(),
            chapter_labels: typo.labels.clone(),
            chapter_paths: archive_core::epub::Epub::open(&prepared.clean)
                .map(|b| b.chapters.into_iter().map(|c| c.path).collect())
                .unwrap_or_default(),
            edit_places: typo.edit_places.clone(),
            respelt: typo.respelt,
        };
        let json = serde_json::to_string(&stored)?;

        // The old clean copy goes first. If anything below is interrupted, the missing
        // file is what tells the next start to build it again, so it is never out of date.
        remove_if_there(&layout.clean(id))?;

        // Database: one transaction for every row that changes.
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let mut fandom_ids: Vec<i64> = Vec::new();
            for (name, colour_hex) in &fandoms {
                let existing: Option<i64> = tx
                    .query_row(
                        "SELECT id FROM fandoms WHERE name = ?1 COLLATE NOCASE",
                        params![name],
                        |r| r.get(0),
                    )
                    .ok();
                let fid = match existing {
                    Some(f) => f,
                    None => {
                        tx.execute(
                            "INSERT INTO fandoms (name, colour, colour_set_by_user) VALUES (?1, ?2, 0)",
                            params![name, colour_hex],
                        )?;
                        tx.last_insert_rowid()
                    }
                };
                fandom_ids.push(fid);
            }
            tx.execute("DELETE FROM fic_fandoms WHERE fic_id = ?1", params![id])?;
            for (pos, fid) in fandom_ids.iter().enumerate() {
                // A fandom listed twice would break the key; the first position wins.
                tx.execute(
                    "INSERT OR IGNORE INTO fic_fandoms (fic_id, fandom_id, position) VALUES (?1, ?2, ?3)",
                    params![id, fid, pos as i64],
                )?;
            }
            let version_now = version.clone();
            tx.execute(
                "UPDATE fics SET title = ?2, author = ?3, pairing = ?4, words = ?5, chapters = ?6, fic_status = ?7, summary = ?8, source_url = ?9, rating = ?10, language = ?11, characters = ?12, tags = ?13, published = ?14, updated = ?15, cover_version = ?16, review_count = ?17, cut_count = ?18, translation_count = ?19, typos_unsure = ?20, typos_new = ?21, typo_rules = ?22, text_version = ?23, series = ?24 WHERE id = ?1",
                params![
                    id,
                    title,
                    author,
                    pairing,
                    prepared.words,
                    prepared.chapters,
                    fic_status.as_str(),
                    summary,
                    source_url,
                    prepared.rating,
                    prepared.language,
                    serde_json::to_string(&prepared.characters)?,
                    serde_json::to_string(&prepared.tags)?,
                    prepared.published,
                    updated,
                    version_now,
                    review_count,
                    cut_count,
                    translation_count,
                    typo.typos_unsure,
                    typo.typos_new,
                    typos::RULES,
                    typo.text_version,
                    serde_json::to_string(&series)?,
                ],
            )?;
            // A copy from another site was taken: the book lives there now, and is looked for there.
            if let Some(number) = found.number.as_deref().filter(|_| elsewhere && !said) {
                let moved = tx.execute(
                    "UPDATE fics SET site = ?2, site_number = ?3 WHERE id = ?1
                     AND NOT EXISTS (SELECT 1 FROM fics WHERE site = ?2 AND site_number = ?3 AND id <> ?1)",
                    params![id, found.site.as_str(), number],
                )?;
                if edits.contains("source") {
                    crate::stamp::set(&tx, id, "source", copy_at)?;
                }
                if moved > 0 {
                    tx.execute(
                        "UPDATE checks SET gone = 0, tries = 0, checked_at = ?2 WHERE fic_id = ?1",
                        params![id, crate::stamp::now_ms()],
                    )?;
                }
            }
            tx.execute(
                "INSERT OR REPLACE INTO reports (fic_id, json) VALUES (?1, ?2)",
                params![id, json],
            )?;
            tx.commit()?;
        }

        // Files last. A crash before these lands is repaired when the library opens.
        write_atomic(&layout.clean(id), &clean_out)?;
        if let (Some(b), Some(s)) = (&big, &small) {
            write_atomic(&big_path, b)?;
            write_atomic(&small_path, s)?;
        }
        // Raised after the new clean copy is on disk, so a reader that sees the new count
        // also reads the new file.
        self.bump_build(id);
        if snap.row.cover_version != version && !snap.row.cover_version.is_empty() {
            let old_big = layout.cover(id, &snap.row.cover_version, false);
            let old_small = layout.cover(id, &snap.row.cover_version, true);
            let _ = fs::remove_file(old_big);
            let _ = fs::remove_file(old_small);
        }
        Ok(())
    }
}
