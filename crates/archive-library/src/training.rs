//! One file with what the detectors decided and what the person answered, for tuning the
//! rules. It is made only when the person asks for it, and it goes nowhere by itself.

use crate::error::{Error, Result};
use crate::review::Context;
use crate::store::{self, StoredReport};
use crate::Library;
use archive_core::report::Outcome;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::path::Path;

/// Longer passages are cut here; the start of a note is what gives it away.
const TEXT_MAX: usize = 3000;

fn short(text: &str) -> String {
    text.chars().take(TEXT_MAX).collect()
}

impl Library {
    /// Writes the answers to `dest` as a zip with one JSON file. Returns how many answers
    /// it holds.
    pub fn export_answers(&self, dest: impl AsRef<Path>) -> Result<usize> {
        type Job = (
            store::FicRow,
            Option<String>,
            StoredReport,
            HashMap<String, String>,
            Vec<(String, Option<String>)>,
        );
        let jobs: Vec<Job> = {
            let conn = self.conn();
            let mut jobs = Vec::new();
            for row in store::all_fics(&conn)?.into_iter().filter(|r| !r.removed) {
                let Some(stored) = store::report(&conn, row.id)? else {
                    continue;
                };
                let answers = store::answer_rows(&conn, row.id)?
                    .into_iter()
                    .filter(|(_, d, _)| d != "none")
                    .map(|(k, d, _)| (k, d))
                    .collect();
                let sha = store::current_sha(&conn, row.id)?;
                let deleted = store::deletions_of(&conn, row.id)?;
                jobs.push((row, sha, stored, answers, deleted));
            }
            jobs
        };
        let mut answered = 0;
        let mut fics: Vec<Value> = Vec::new();
        for (row, sha, stored, answers, gone) in jobs {
            let ctx = Context::load(&self.layout, sha.as_deref(), &stored.report);
            let mut notes = Vec::new();
            for i in &stored.report.items {
                let answer = answers.get(&i.key);
                if i.outcome == Outcome::Keep && answer.is_none() {
                    continue;
                }
                answered += usize::from(answer.is_some());
                notes.push(json!({
                    "answer": answer,
                    "outcome": i.outcome,
                    "guess": i.guess,
                    "category": i.category,
                    "score": i.score,
                    "reasons": i.reasons,
                    "chapter": i.chapter_index,
                    "chapter_title": i.chapter_title,
                    "start": i.start,
                    "end": i.end,
                    "chapter_length": ctx.source(i.chapter_index).map(str::len),
                    "text": short(&i.text),
                    "html": short(&i.html),
                    "before": ctx.before(i),
                    "after": ctx.after(i),
                }));
            }
            // What the person deleted in the reader: notes that the rules missed, most of them.
            let mut deleted = Vec::new();
            for (text, context) in gone {
                answered += 1;
                let mut one = context
                    .and_then(|c| serde_json::from_str::<Value>(&c).ok())
                    .unwrap_or_else(|| json!({ "text": text }));
                for key in ["text", "html"] {
                    if let Some(t) = one[key].as_str().map(short) {
                        one[key] = t.into();
                    }
                }
                if let Some(c) = one["chapter"].as_u64() {
                    one["chapter_title"] = json!(stored.chapter_labels.get(c as usize));
                }
                deleted.push(one);
            }
            fics.push(json!({
                "id": row.id,
                "title": row.title,
                "site": row.site,
                "layout": stored.report.layout,
                "chapters": stored.report.chapters.len(),
                "notes": notes,
                "deleted": deleted,
            }));
        }
        let mut typos = self.fixes_list(None)?;
        typos.retain(|t| t.kind != "canadian" && !(t.kind == "mine" && t.new.is_empty()));
        answered += typos.iter().filter(|t| t.answered).count();
        let all = json!({
            "format": 2,
            "typo_rules": archive_core::typos::RULES,
            "fics": fics,
            "typos": typos,
        });

        let bad = |e: String| Error::Invalid(format!("The file could not be made: {e}"));
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("answers.json", zip::write::SimpleFileOptions::default())
            .map_err(|e| bad(e.to_string()))?;
        zip.write_all(&serde_json::to_vec(&all).map_err(|e| bad(e.to_string()))?)
            .map_err(|e| bad(e.to_string()))?;
        let bytes = zip.finish().map_err(|e| bad(e.to_string()))?.into_inner();
        crate::files::write_atomic(dest.as_ref(), &bytes)?;
        Ok(answered)
    }
}
