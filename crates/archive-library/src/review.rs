//! Review: lists of pieces of text, saved answers, undo.

use crate::error::{Error, Result};
use crate::files::Layout;
use crate::stamp;
use crate::store::{self, StoredReport};
use crate::types::{AnswerPick, Decision, ItemRef, PassageItem};
use crate::Library;
use archive_core::dates::{iso_time, now_iso};
use archive_core::epub::Epub;
use archive_core::report::{Category, Item, Outcome, Report};
use regex::Regex;
use rusqlite::{params, OptionalExtension};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::sync::OnceLock;

const CONTEXT_CHARS: usize = 600;

pub fn kind_of(c: Category) -> &'static str {
    match c {
        Category::AuthorNote => "Author's note",
        Category::Disclaimer => "Disclaimer",
        Category::ReviewRequest => "Asking for reviews",
        Category::ReaderReplies => "Replies to readers",
        Category::Recap => "Recap",
        Category::Omake => "Omake",
        Category::ContentWarning => "Content warning",
        Category::NoteOnlyChapter => "Chapter that is only a note",
        Category::ChapterLabel => "Repeated chapter title",
        Category::InfoPage => "Details page",
        Category::Translation => "Translation",
    }
}

fn position_of(item: &Item, report: &Report, source_len: Option<usize>) -> &'static str {
    match item.category {
        Category::NoteOnlyChapter | Category::InfoPage => "whole chapter",
        _ => {
            let len = source_len.unwrap_or(0);
            let _ = report;
            if len == 0 {
                "other"
            } else if (item.start as f64) / (len as f64) < 0.3 {
                "start"
            } else if (item.end as f64) / (len as f64) > 0.7 {
                "end"
            } else {
                "other"
            }
        }
    }
}

/// The text of some markup with one line for each paragraph.
fn plain_lines(html: &str) -> Vec<String> {
    static BREAK: OnceLock<Regex> = OnceLock::new();
    let brk = BREAK.get_or_init(|| {
        Regex::new(r"(?i)</(?:p|div|h[1-6]|li|blockquote|tr)\s*>|<br\b[^>]*>|<hr\b[^>]*>")
            .expect("valid pattern")
    });
    brk.split(html)
        .map(crate::source::plain_text)
        .filter(|l| !l.is_empty())
        .collect()
}

/// The original chapter text before and after an item, as plain text.
pub(crate) struct Context {
    sources: BTreeMap<usize, String>,
}

impl Context {
    pub(crate) fn load(layout: &Layout, sha: Option<&str>, report: &Report) -> Context {
        let mut sources = BTreeMap::new();
        let Some(sha) = sha else {
            return Context { sources };
        };
        let Ok(bytes) = fs::read(layout.original(sha)) else {
            return Context { sources };
        };
        let Ok(book) = Epub::open(&bytes) else {
            return Context { sources };
        };
        for ch in &report.chapters {
            if let Some(e) = book.entry(&ch.path) {
                sources.insert(ch.index, String::from_utf8_lossy(&e.data).into_owned());
            }
        }
        Context { sources }
    }

    pub(crate) fn source(&self, chapter: usize) -> Option<&str> {
        self.sources.get(&chapter).map(String::as_str)
    }

    /// The last lines before the item, up to `CONTEXT_CHARS`, cut at a word.
    pub(crate) fn before(&self, item: &Item) -> Option<String> {
        lines_before(self.source(item.chapter_index)?, item.start)
    }

    /// The first lines after the item, up to `CONTEXT_CHARS`, cut at a word.
    pub(crate) fn after(&self, item: &Item) -> Option<String> {
        lines_after(self.source(item.chapter_index)?, item.end)
    }
}

/// The last lines of a chapter's source before a place, as plain text.
pub(crate) fn lines_before(source: &str, at: usize) -> Option<String> {
    let head = source.get(..at)?;
    // The head of the file holds its title and styles, which are not story text.
    let head = head
        .find("<body")
        .and_then(|i| head[i..].find('>').map(|j| &head[i + j + 1..]))
        .unwrap_or(head);
    let text = plain_lines(head).join("\n");
    let over = text.chars().count().saturating_sub(CONTEXT_CHARS);
    let out = if over == 0 {
        text
    } else {
        let tail: String = text.chars().skip(over).collect();
        match tail.find(char::is_whitespace) {
            Some(i) => format!("…{}", tail[i..].trim_start()),
            None => tail,
        }
    };
    (!out.is_empty()).then_some(out)
}

/// The first lines of a chapter's source after a place, as plain text.
pub(crate) fn lines_after(source: &str, at: usize) -> Option<String> {
    let tail = source.get(at..)?;
    let text = plain_lines(tail).join("\n");
    let out = if text.chars().count() <= CONTEXT_CHARS {
        text
    } else {
        let head: String = text.chars().take(CONTEXT_CHARS).collect();
        match head.rfind(char::is_whitespace) {
            Some(i) => format!("{}…", head[..i].trim_end()),
            None => head,
        }
    };
    (!out.is_empty()).then_some(out)
}

fn passage(
    fic_id: i64,
    fic_title: &str,
    item: &Item,
    report: &Report,
    answered: &HashSet<String>,
    ctx: &Context,
) -> PassageItem {
    let src_len = ctx.source(item.chapter_index).map(str::len);
    let state = match item.outcome {
        Outcome::Review => "review",
        Outcome::Cut => "cut",
        Outcome::Keep => "kept",
    };
    PassageItem {
        id: item.id.clone(),
        fic_id,
        fic_title: fic_title.to_string(),
        chapter: crate::source::chapter_label(&item.chapter_title),
        position: position_of(item, report, src_len).to_string(),
        text: item.text.clone(),
        kind: kind_of(item.category).to_string(),
        why: item.reasons.clone(),
        guess: match item.guess {
            Some(Outcome::Cut) => Some(Decision::Cut),
            Some(Outcome::Keep) => Some(Decision::Keep),
            _ => None,
        },
        state: state.to_string(),
        answered: answered.contains(&item.key),
        before: ctx.before(item),
        after: ctx.after(item),
    }
}

/// The newest batch made on this device. Batch 0 holds answers that came from the other
/// device or from an undo; undo never reverts those.
fn latest_batch_numbers(conn: &rusqlite::Connection) -> Result<Option<i64>> {
    Ok(
        conn.query_row("SELECT MAX(batch) FROM answers WHERE batch > 0", [], |r| {
            r.get(0)
        })?,
    )
}

impl Library {
    /// Pieces of text still waiting for a decision. All books, or one.
    pub fn list_review(&self, fic_id: Option<i64>) -> Result<Vec<PassageItem>> {
        self.list_passages(fic_id, |item, _answered| item.outcome == Outcome::Review)
    }

    /// Every cut, plus anything answered either way, so a person can change their mind.
    pub fn list_cuts(&self, fic_id: i64) -> Result<Vec<PassageItem>> {
        self.list_passages(Some(fic_id), |item, answered| {
            item.outcome == Outcome::Cut || answered
        })
    }

    fn list_passages(
        &self,
        fic_id: Option<i64>,
        keep: impl Fn(&Item, bool) -> bool,
    ) -> Result<Vec<PassageItem>> {
        type Job = (i64, String, Option<String>, StoredReport, HashSet<String>);
        let jobs: Vec<Job> = {
            let conn = self.conn();
            let rows = match fic_id {
                Some(id) => vec![store::fic(&conn, id)?.ok_or(Error::NoFic(id))?],
                None => store::all_fics(&conn)?
                    .into_iter()
                    .filter(|f| !f.removed)
                    .collect(),
            };
            let mut jobs = Vec::new();
            for row in rows {
                if let Some(stored) = store::report(&conn, row.id)? {
                    let answered = store::answered_keys(&conn, row.id)?;
                    let sha = store::current_sha(&conn, row.id)?;
                    jobs.push((row.id, row.title.clone(), sha, stored, answered));
                }
            }
            jobs
        };
        let mut out = Vec::new();
        for (id, title, sha, stored, answered) in jobs {
            let wanted: Vec<&Item> = stored
                .report
                .items
                .iter()
                .filter(|i| keep(i, answered.contains(&i.key)))
                .collect();
            // Opening the original is the slow part, so books with nothing to show skip it.
            if wanted.is_empty() {
                continue;
            }
            let ctx = Context::load(&self.layout, sha.as_deref(), &stored.report);
            for item in wanted {
                out.push(passage(id, &title, item, &stored.report, &answered, &ctx));
            }
        }
        Ok(out)
    }

    /// Saves one decision for each item, then rebuilds each affected book once.
    pub fn answer(&self, items: &[ItemRef], decision: Decision) -> Result<()> {
        let picks: Vec<(i64, String, Decision)> = items
            .iter()
            .map(|i| (i.fic_id, i.id.clone(), decision))
            .collect();
        self.save_answers(&picks, false)
    }

    /// Saves several answers, each its own step for [`Library::undo_last_answer`], and
    /// builds each book once for all of them.
    pub fn answer_each(&self, picks: &[AnswerPick]) -> Result<()> {
        let picks: Vec<(i64, String, Decision)> = picks
            .iter()
            .map(|p| (p.fic_id, p.id.clone(), p.decision))
            .collect();
        self.save_answers(&picks, true)
    }

    /// Applies each item's own suggestion. Items with no suggestion are left alone.
    pub fn accept_guesses(&self, items: &[ItemRef]) -> Result<()> {
        let mut picks = Vec::new();
        {
            let conn = self.conn();
            for i in items {
                let stored = store::report(&conn, i.fic_id)?.ok_or(Error::NoFic(i.fic_id))?;
                let item = stored
                    .report
                    .items
                    .iter()
                    .find(|x| x.id == i.id)
                    .ok_or_else(|| Error::NoItem(i.id.clone()))?;
                let d = match item.guess {
                    Some(Outcome::Cut) => Decision::Cut,
                    Some(Outcome::Keep) => Decision::Keep,
                    _ => continue,
                };
                picks.push((i.fic_id, i.id.clone(), d));
            }
        }
        self.save_answers(&picks, false)
    }

    fn save_answers(&self, picks: &[(i64, String, Decision)], each: bool) -> Result<()> {
        if picks.is_empty() {
            return Ok(());
        }
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        // Resolve every id to its key first, so a bad id writes nothing.
        let mut rows: Vec<(i64, String, &'static str)> = Vec::new();
        {
            let conn = self.conn();
            let mut reports: BTreeMap<i64, StoredReport> = BTreeMap::new();
            for (fic_id, item_id, d) in picks {
                if !reports.contains_key(fic_id) {
                    let stored = store::report(&conn, *fic_id)?.ok_or(Error::NoFic(*fic_id))?;
                    reports.insert(*fic_id, stored);
                }
                let stored = &reports[fic_id];
                let item = stored
                    .report
                    .items
                    .iter()
                    .find(|x| &x.id == item_id)
                    .ok_or_else(|| Error::NoItem(item_id.clone()))?;
                let word = match d {
                    Decision::Cut => "cut",
                    Decision::Keep => "keep",
                };
                rows.push((*fic_id, item.key.clone(), word));
            }
        }
        let fics: HashSet<i64> = rows.iter().map(|r| r.0).collect();
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let mut batch: i64 = tx.query_row(
                "SELECT COALESCE(MAX(batch), 0) + 1 FROM answers WHERE batch > 0",
                [],
                |r| r.get(0),
            )?;
            let at = now_iso();
            let mut at_ms = stamp::next(&tx)?;
            let mut seen: HashSet<(i64, String)> = HashSet::new();
            for (i, (fic_id, key, word)) in rows.iter().enumerate() {
                if each && i > 0 {
                    batch += 1;
                    at_ms = stamp::next(&tx)?;
                }
                if each || seen.insert((*fic_id, key.clone())) {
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

    /// Reverts the last batch of answers made here. Each key it touched gets a new stamp
    /// with the decision it had before (or none), so the undo reaches the other device.
    /// False when there is nothing to undo.
    pub fn undo_last_answer(&self) -> Result<bool> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let affected: Vec<i64> = {
            let mut conn = self.conn();
            let Some(batch) = latest_batch_numbers(&conn)? else {
                return Ok(false);
            };
            let tx = conn.transaction()?;
            let touched: Vec<(i64, String)> = {
                let mut stmt = tx.prepare(
                    "SELECT DISTINCT fic_id, key FROM answers WHERE batch = ?1 ORDER BY fic_id, key",
                )?;
                let rows = stmt.query_map(params![batch], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            tx.execute("DELETE FROM answers WHERE batch = ?1", params![batch])?;
            let at_ms = stamp::next(&tx)?;
            let at = iso_time(at_ms / 1000);
            let mut fics: Vec<i64> = Vec::new();
            for (fic_id, key) in &touched {
                let before: Option<String> = tx
                    .query_row(
                        "SELECT decision FROM answers WHERE fic_id = ?1 AND key = ?2 ORDER BY at_ms DESC, decision DESC, id DESC LIMIT 1",
                        params![fic_id, key],
                        |r| r.get(0),
                    )
                    .optional()?;
                let word = before.unwrap_or_else(|| "none".to_string());
                tx.execute(
                    "INSERT INTO answers (fic_id, key, decision, at, batch, at_ms) VALUES (?1, ?2, ?3, ?4, 0, ?5)",
                    params![fic_id, key, word, at, at_ms],
                )?;
                if !fics.contains(fic_id) {
                    fics.push(*fic_id);
                }
            }
            tx.commit()?;
            fics
        };
        for fic_id in affected {
            self.rebuild_locked(fic_id, None)?;
        }
        Ok(true)
    }
}
