//! The Fanfiction Archive library: one folder holding the database, the original and
//! clean EPUBs, and the covers. No Tauri and no network. Compiles for desktop and
//! (later) Android.
//!
//! Locking: `work` serialises every change to the library. `db` is held only for
//! short reads and commits, so long work (cleaning, rendering, reading files)
//! never blocks reads from the UI.

mod backup;
mod build;
pub mod checks;
mod colour;
mod cover;
mod device;
mod edit;
mod error;
mod files;
mod fonts;
mod import;
mod reader;
mod reader_html;
mod reader_search;
mod rebuild;
mod review;
mod schema;
mod shelves;
mod source;
mod speech;
mod stamp;
mod store;
mod sync;
mod training;
pub mod types;
mod typos;
pub mod voice;
mod wanted;

use files::Layout;
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

pub use archive_core::dates;
pub use backup::{finish_restore, BackupInfo};
pub use error::{Error, Result};
pub use speech::Spoken;
pub use sync::{AnswerState, ApplyReport, FandomState, FicState, LibraryState, Plan, Stamped};
pub use types::*;

/// Fanfiction Archive's own cleaner version, reported by `library_info`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A book already in the library for a site and story number.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KnownFic {
    pub fic_id: i64,
    pub title: String,
    pub removed: bool,
}

pub struct Library {
    pub(crate) layout: Layout,
    pub(crate) db: Mutex<Connection>,
    pub(crate) work: Mutex<()>,
    /// The book the reader has open, kept between calls.
    pub(crate) reader: Mutex<Option<reader::OpenBook>>,
    /// How many times each book's clean copy has been rebuilt in this run. The reader
    /// compares it so a rebuild is seen even when the file size and time do not change.
    pub(crate) builds: Mutex<std::collections::HashMap<i64, u64>>,
}

impl Library {
    /// Opens (or creates) the library in `folder`. Any clean EPUB or cover that is
    /// missing is rebuilt from its original, and stray temp files are removed.
    pub fn open(folder: impl AsRef<Path>) -> Result<Library> {
        let layout = Layout {
            root: folder.as_ref().to_path_buf(),
        };
        layout.create_dirs().map_err(|e| {
            Error::Open(format!(
                "{} could not be created: {e}",
                layout.root.display()
            ))
        })?;
        let conn = schema::open(&layout.db())?;
        let lib = Library {
            layout,
            db: Mutex::new(conn),
            work: Mutex::new(()),
            reader: Mutex::new(None),
            builds: Mutex::new(std::collections::HashMap::new()),
        };
        files::sweep_temp(&[
            lib.layout.root.clone(),
            lib.layout.root.join("originals"),
            lib.layout.root.join("clean"),
            lib.layout.covers_dir(),
        ]);
        lib.repair()?;
        Ok(lib)
    }

    pub(crate) fn conn(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn repair(&self) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let rows = {
            let conn = self.conn();
            store::all_fics(&conn)?
        };
        let mut keep: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
        for row in &rows {
            let big = self.layout.cover(row.id, &row.cover_version, false);
            let small = self.layout.cover(row.id, &row.cover_version, true);
            keep.insert(big.clone());
            keep.insert(small.clone());
            let missing = row.cover_version.is_empty()
                || !big.exists()
                || !small.exists()
                || !self.layout.clean(row.id).exists();
            if missing {
                // A book whose original is gone cannot be rebuilt; it stays as it is.
                let _ = self.rebuild_locked(row.id, None);
            }
        }
        // Covers from versions no book uses any more, left by an interrupted change.
        if let Ok(rd) = fs::read_dir(self.layout.covers_dir()) {
            for entry in rd.flatten() {
                let p = entry.path();
                let current = self.current_cover_paths(&rows);
                if !current.contains(&p)
                    && !keep.contains(&p)
                    && p.extension().is_some_and(|e| e == "png")
                {
                    let _ = fs::remove_file(p);
                }
            }
        }
        Ok(())
    }

    fn current_cover_paths(&self, rows: &[store::FicRow]) -> std::collections::HashSet<PathBuf> {
        let mut out = std::collections::HashSet::new();
        for row in rows {
            out.insert(self.layout.cover(row.id, &row.cover_version, false));
            out.insert(self.layout.cover(row.id, &row.cover_version, true));
        }
        out
    }

    pub fn folder(&self) -> &Path {
        &self.layout.root
    }

    pub fn library_info(&self) -> Result<LibraryInfo> {
        let conn = self.conn();
        let fics: i64 = conn.query_row("SELECT COUNT(*) FROM fics", [], |r| r.get(0))?;
        Ok(LibraryInfo {
            folder: self.layout.root.to_string_lossy().into_owned(),
            fics,
            version: VERSION.to_string(),
        })
    }

    pub fn list_fics(&self) -> Result<Vec<FicSummary>> {
        let conn = self.conn();
        let rows = store::all_fics(&conn)?;
        rows.iter()
            .map(|r| store::summary(&self.layout, &conn, r))
            .collect()
    }

    pub fn get_fic(&self, id: i64) -> Result<FicDetail> {
        let conn = self.conn();
        let row = store::fic(&conn, id)?.ok_or(Error::NoFic(id))?;
        let summary = store::summary(&self.layout, &conn, &row)?;
        let stored = store::report(&conn, id)?;
        let mut chapter_list = Vec::new();
        let mut problems = Vec::new();
        if let Some(s) = &stored {
            problems = s.report.problems.clone();
            for ch in s.report.chapters.iter().filter(|c| !c.dropped) {
                let Some(words) = s.chapter_words.get(&ch.path).copied() else {
                    continue;
                };
                let items: Vec<_> = s
                    .report
                    .items
                    .iter()
                    .filter(|i| i.chapter_index == ch.index)
                    .collect();
                chapter_list.push(ChapterRow {
                    index: chapter_list.len() as i64 + 1,
                    title: source::chapter_label(&ch.title),
                    words,
                    cuts: items
                        .iter()
                        .filter(|i| {
                            i.outcome == archive_core::report::Outcome::Cut
                                && !matches!(
                                    i.category,
                                    archive_core::report::Category::InfoPage
                                        | archive_core::report::Category::ChapterLabel
                                )
                        })
                        .count() as i64,
                    reviews: items
                        .iter()
                        .filter(|i| i.outcome == archive_core::report::Outcome::Review)
                        .count() as i64,
                });
            }
        }
        let from_pdf = wanted::pdf_sourced(&conn, id)?;
        Ok(FicDetail {
            fic: summary,
            from_pdf,
            summary: row.summary.clone(),
            source_url: row.source_url.clone(),
            rating: row.rating.clone(),
            language: row.language.clone(),
            characters: row.characters.clone(),
            tags: row.tags.clone(),
            published: row.published.clone(),
            updated: row.updated.clone(),
            chapter_list,
            cut_count: row.cut_count,
            translation_count: row.translation_count,
            problems,
        })
    }

    /// The fandoms that books have, with merged ones counted under their one name. A fandom
    /// with no book is not listed.
    pub fn list_fandoms(&self) -> Result<Vec<FandomRow>> {
        let conn = self.conn();
        let ids: Vec<i64> = {
            let mut stmt = conn.prepare("SELECT id FROM fics WHERE removed = 0")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut out: Vec<FandomRow> = Vec::new();
        for id in ids {
            for f in store::fandoms_of(&conn, id)? {
                match out.iter_mut().find(|r| r.id == f.id) {
                    Some(row) => row.fics += 1,
                    None => out.push(FandomRow {
                        id: f.id,
                        name: f.name,
                        colour: f.colour,
                        fics: 1,
                        merged: Vec::new(),
                    }),
                }
            }
        }
        for m in store::merge_rows(&conn)? {
            let shown = store::shown_name(&conn, &m.name)?;
            if m.into.is_empty() || shown.eq_ignore_ascii_case(&m.name) {
                continue;
            }
            if let Some(row) = out.iter_mut().find(|r| r.name.eq_ignore_ascii_case(&shown)) {
                row.merged.push(m.name);
            }
        }
        out.sort_by_key(|r| r.name.to_lowercase());
        Ok(out)
    }

    /// Path of the clean EPUB, for opening in the system's default app.
    pub fn clean_path(&self, id: i64) -> Result<PathBuf> {
        let conn = self.conn();
        store::fic(&conn, id)?.ok_or(Error::NoFic(id))?;
        let p = self.layout.clean(id);
        if !p.exists() {
            return Err(Error::Io("the clean copy of this book is missing".into()));
        }
        Ok(p)
    }

    /// Puts a copy of the clean EPUB in the `open` folder under a readable name and
    /// returns it. The reading app holds that copy, never the library's own file.
    pub fn reading_copy(&self, id: i64) -> Result<PathBuf> {
        let bytes = fs::read(self.clean_path(id)?)?;
        let (title, author) = {
            let conn = self.conn();
            let row = store::fic(&conn, id)?.ok_or(Error::NoFic(id))?;
            (row.title, row.author)
        };
        let dir = self.layout.root.join("open");
        let name = files::safe_name(&format!("{title} - {author}"));
        for n in 1..=20 {
            let file = if n == 1 {
                format!("{name}.epub")
            } else {
                format!("{name} ({n}).epub")
            };
            let p = dir.join(file);
            // Same book as last time: use it, even if an app has it open.
            if fs::read(&p).is_ok_and(|old| old == bytes) {
                return Ok(p);
            }
            if files::write_atomic(&p, &bytes).is_ok() {
                return Ok(p);
            }
        }
        Err(Error::Io("the book could not be made ready to open".into()))
    }

    /// The web page a book came from, only when it is an https link on one of the two sites.
    pub fn source_url(&self, id: i64) -> Result<Option<String>> {
        let conn = self.conn();
        let row = store::fic(&conn, id)?.ok_or(Error::NoFic(id))?;
        Ok(row.source_url.filter(|u| source::is_allowed_source(u)))
    }

    /// The book already here for a site and story number, removed ones included.
    /// `None` when no book has that identity. Only the first match is returned.
    pub fn known_fic(&self, site: Site, number: &str) -> Result<Option<KnownFic>> {
        use rusqlite::OptionalExtension;
        let conn = self.conn();
        let found = conn
            .query_row(
                "SELECT id, title, removed FROM fics WHERE site = ?1 AND site_number = ?2 ORDER BY id LIMIT 1",
                rusqlite::params![site.as_str(), number],
                |r| {
                    Ok(KnownFic {
                        fic_id: r.get(0)?,
                        title: r.get(1)?,
                        removed: r.get::<_, i64>(2)? != 0,
                    })
                },
            )
            .optional()?;
        Ok(found)
    }

    /// `known_fic` for several books at once, for a library folder that may be open in another
    /// program. Reads only; a folder with no library knows no book.
    pub fn known_in(
        root: impl AsRef<Path>,
        books: &[(Site, String)],
    ) -> Result<Vec<Option<KnownFic>>> {
        use rusqlite::{OpenFlags, OptionalExtension};
        let db = root.as_ref().join("library.db");
        if !db.exists() {
            return Ok(vec![None; books.len()]);
        }
        let conn = rusqlite::Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.busy_timeout(std::time::Duration::from_secs(3))?;
        let mut stmt = conn.prepare(
            "SELECT id, title, removed FROM fics WHERE site = ?1 AND site_number = ?2 ORDER BY id LIMIT 1",
        )?;
        let mut out = Vec::with_capacity(books.len());
        for (site, number) in books {
            out.push(
                stmt.query_row(rusqlite::params![site.as_str(), number], |r| {
                    Ok(KnownFic {
                        fic_id: r.get(0)?,
                        title: r.get(1)?,
                        removed: r.get::<_, i64>(2)? != 0,
                    })
                })
                .optional()?,
            );
        }
        Ok(out)
    }

    /// Copies the clean EPUB to `dest`.
    pub fn export_fic(&self, id: i64, dest: impl AsRef<Path>) -> Result<()> {
        let src = self.clean_path(id)?;
        let bytes = fs::read(src)?;
        files::write_atomic(dest.as_ref(), &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Library>();
    }
}
