//! Keeps a folder on the Kobo in step with the library. Only new or changed books are
//! written. A list file records what is on the device, so a book that is gone is removed,
//! and only the files named in that list are ever deleted.

use crate::kepub::to_kepub;
use crate::names::{self, EXTENSION};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The folder on the Kobo that holds the archive.
pub const FOLDER: &str = "Fanfiction Archive";
const LIST: &str = ".archive.json";
/// The list is saved after this many books.
const SAVE_EVERY: usize = 10;
/// Room kept free for the list file and the copy's own overhead.
const SPACE_MARGIN: u64 = 64 * 1024;

/// One book to put on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    pub uid: String,
    pub title: String,
    pub author: String,
    pub fandoms: Vec<String>,
    /// The clean EPUB in the library. The KEPUB is made from it.
    pub clean: PathBuf,
    /// Changes when the clean copy changes.
    pub version: String,
}

/// What a sync did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KoboReport {
    pub written: usize,
    pub removed: usize,
    /// Books already there, including ones that were only renamed.
    pub unchanged: usize,
    /// (title, reason) for each book that could not be made or copied.
    pub failed: Vec<(String, String)>,
    /// Set when the run stopped early (no space, cancel, device error). The counts above
    /// are what was done before the stop, and the list is saved.
    pub stopped: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ListFile {
    #[serde(default)]
    books: BTreeMap<String, Stored>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Stored {
    file: String,
    version: String,
    size: u64,
}

/// Copies the books to `root`, the Kobo's drive. The free space is read from the disk.
///
/// With `allow_removals` false, a book that is gone from the library keeps its file and
/// its list entry. Nothing on the device is deleted.
pub fn sync(
    root: &Path,
    books: &[Book],
    allow_removals: bool,
    progress: &dyn Fn(usize, usize),
    cancel: &AtomicBool,
) -> Result<KoboReport> {
    sync_with_free_space(root, books, allow_removals, progress, cancel, &|dir| {
        fs2::available_space(dir)
    })
}

/// How many books a sync would remove, and how many the list holds. Reads the list only.
pub fn would_remove(root: &Path, books: &[Book]) -> (usize, usize) {
    let Some(list) = read_list(&root.join(FOLDER)) else {
        return (0, 0);
    };
    let wanted: HashSet<&str> = books.iter().map(|b| b.uid.as_str()).collect();
    let removed = list
        .books
        .keys()
        .filter(|uid| !wanted.contains(uid.as_str()))
        .count();
    (removed, list.books.len())
}

/// Same as [`sync`], but the free space comes from `free_space`. Tests use this to
/// simulate a full card.
pub fn sync_with_free_space(
    root: &Path,
    books: &[Book],
    allow_removals: bool,
    progress: &dyn Fn(usize, usize),
    cancel: &AtomicBool,
    free_space: &dyn Fn(&Path) -> io::Result<u64>,
) -> Result<KoboReport> {
    if !root.is_dir() {
        return Err(Error::Device("The Kobo is not connected any more.".into()));
    }
    let dir = root.join(FOLDER);
    fs::create_dir_all(&dir).map_err(device_error)?;
    sweep_parts(&dir);

    let loaded = read_list(&dir);
    let trusted = loaded.is_some();
    let mut run = Run {
        dir: dir.clone(),
        list: loaded.unwrap_or_default(),
        report: KoboReport::default(),
    };

    // The list is saved even when the run stops early, so what was written stays known.
    // A stop is reported in the result, with the counts kept. Only a list that cannot be
    // saved at all is an error.
    let outcome = run.go(books, allow_removals, progress, cancel, trusted, free_space);
    let saved = save_list(&dir, &run.list);
    match (outcome, saved) {
        (Ok(()), Ok(())) => {}
        (Ok(()), Err(e)) => return Err(e),
        (Err(stop), Ok(())) => run.report.stopped = Some(stop.to_string()),
        (Err(stop), Err(save)) => run.report.stopped = Some(format!("{stop} {save}")),
    }
    Ok(run.report)
}

struct Run {
    dir: PathBuf,
    list: ListFile,
    report: KoboReport,
}

impl Run {
    fn go(
        &mut self,
        books: &[Book],
        allow_removals: bool,
        progress: &dyn Fn(usize, usize),
        cancel: &AtomicBool,
        trusted: bool,
        free_space: &dyn Fn(&Path) -> io::Result<u64>,
    ) -> Result<()> {
        // Each book id once. A repeat is reported and skipped.
        let mut seen = HashSet::new();
        let mut unique: Vec<&Book> = Vec::new();
        for book in books {
            if seen.insert(book.uid.as_str()) {
                unique.push(book);
            } else {
                self.report
                    .failed
                    .push((book.title.clone(), "The same book is listed twice.".into()));
            }
        }

        // Books gone from the library: delete only the files the list names.
        let wanted: HashSet<&str> = unique.iter().map(|b| b.uid.as_str()).collect();
        let gone: Vec<String> = self
            .list
            .books
            .keys()
            .filter(|uid| !wanted.contains(uid.as_str()))
            .cloned()
            .collect();
        for uid in gone {
            if !allow_removals {
                // Kept in the list, so a later sync with removals allowed can take them.
                continue;
            }
            if let Some(entry) = self.list.books.remove(&uid) {
                remove_if_there(&self.dir.join(&entry.file))?;
                self.report.removed += 1;
            }
        }

        // With a missing or broken list, a file with the right name and size is taken as ours.
        if !trusted {
            self.adopt(&unique)?;
        }

        // Names: a file that is not in the list is someone else's, so it is never reused.
        let mut taken: HashSet<String> = listing(&self.dir);
        taken.extend(self.list.books.values().map(|e| e.file.to_lowercase()));
        let mut plan: Vec<(usize, String)> = Vec::new();
        for (i, book) in unique.iter().enumerate() {
            let own = self
                .list
                .books
                .get(&book.uid)
                .map(|e| e.file.to_lowercase());
            let name = names::choose(&book.author, &book.title, |cand| {
                let lower = cand.to_lowercase();
                !taken.contains(&lower) || Some(&lower) == own.as_ref()
            });
            taken.insert(name.to_lowercase());
            plan.push((i, name));
        }

        let total = unique.len();
        progress(0, total);
        for (done, (i, name)) in plan.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            self.one(unique[*i], name, free_space)?;
            progress(done + 1, total);
            if (done + 1) % SAVE_EVERY == 0 {
                save_list(&self.dir, &self.list)?;
            }
        }
        Ok(())
    }

    /// Takes a file as the book's own when the name and size match its KEPUB.
    fn adopt(&mut self, books: &[&Book]) -> Result<()> {
        let mut claimed: HashSet<String> = HashSet::new();
        for book in books {
            let base = names::choose(&book.author, &book.title, |_| true);
            if claimed.contains(&base.to_lowercase()) {
                continue;
            }
            let Some(size) = file_size(&self.dir.join(&base)) else {
                continue;
            };
            let Ok(clean) = fs::read(&book.clean) else {
                continue;
            };
            let Ok(kepub) = to_kepub(&clean) else {
                continue;
            };
            if kepub.len() as u64 == size {
                claimed.insert(base.to_lowercase());
                self.list.books.insert(
                    book.uid.clone(),
                    Stored {
                        file: base,
                        version: book.version.clone(),
                        size,
                    },
                );
            }
        }
        Ok(())
    }

    fn one(
        &mut self,
        book: &Book,
        name: &str,
        free_space: &dyn Fn(&Path) -> io::Result<u64>,
    ) -> Result<()> {
        let existing = self.list.books.get(&book.uid).cloned();
        if let Some(old) = &existing {
            let on_disk = file_size(&self.dir.join(&old.file));
            if old.version == book.version && on_disk == Some(old.size) {
                if old.file != name {
                    // A new title moves the file. It is not written again.
                    rename(&self.dir.join(&old.file), &self.dir.join(name))?;
                    self.list.books.insert(
                        book.uid.clone(),
                        Stored {
                            file: name.to_string(),
                            ..old.clone()
                        },
                    );
                }
                self.report.unchanged += 1;
                return Ok(());
            }
        }

        let clean = match fs::read(&book.clean) {
            Ok(bytes) => bytes,
            Err(_) => {
                self.report.failed.push((
                    book.title.clone(),
                    "The saved copy of this book could not be read.".into(),
                ));
                return Ok(());
            }
        };
        let kepub = match to_kepub(&clean) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.report.failed.push((book.title.clone(), e.to_string()));
                return Ok(());
            }
        };

        let need = kepub.len() as u64 + SPACE_MARGIN;
        let free = free_space(&self.dir).map_err(device_error)?;
        if free < need {
            return Err(Error::NoSpace(format!(
                "The Kobo needs {} more free space to copy the rest of the books.",
                human(need - free)
            )));
        }

        write_file(&self.dir, name, &kepub)?;
        if let Some(old) = &existing {
            if old.file != name {
                remove_if_there(&self.dir.join(&old.file))?;
            }
        }
        self.list.books.insert(
            book.uid.clone(),
            Stored {
                file: name.to_string(),
                version: book.version.clone(),
                size: kepub.len() as u64,
            },
        );
        self.report.written += 1;
        Ok(())
    }
}

/// Names in the folder, lower case.
fn listing(dir: &Path) -> HashSet<String> {
    let Ok(rd) = fs::read_dir(dir) else {
        return HashSet::new();
    };
    rd.flatten()
        .map(|e| e.file_name().to_string_lossy().to_lowercase())
        .collect()
}

/// Removes the `.part` files this code makes. Nothing else is touched.
fn sweep_parts(dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(&format!("{EXTENSION}.part")) || name == format!("{LIST}.part") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// A list name must be a plain KEPUB name in the folder. Anything else is dropped, so a
/// damaged list can never point outside the folder.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.ends_with(EXTENSION)
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
}

/// The list, or `None` when it is missing or cannot be read.
fn read_list(dir: &Path) -> Option<ListFile> {
    let bytes = fs::read(dir.join(LIST)).ok()?;
    let parsed: ListFile = serde_json::from_slice(&bytes).ok()?;
    let books = parsed
        .books
        .into_iter()
        .filter(|(_, e)| plain_name(&e.file))
        .collect();
    Some(ListFile { books })
}

fn save_list(dir: &Path, list: &ListFile) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(list)?;
    write_file(dir, LIST, &bytes)
}

/// Writes `name.part` in the same folder, flushes it, then renames it into place.
fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let part = dir.join(format!("{name}.part"));
    let result = (|| -> io::Result<()> {
        let mut f = File::create(&part)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&part, dir.join(name))
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&part);
        return Err(device_error(e));
    }
    Ok(())
}

fn rename(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to).map_err(device_error)
}

fn remove_if_there(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(device_error(e)),
    }
}

fn file_size(path: &Path) -> Option<u64> {
    let meta = fs::metadata(path).ok()?;
    meta.is_file().then_some(meta.len())
}

/// A plain sentence for a write that failed on the device.
fn device_error(e: io::Error) -> Error {
    if e.kind() == io::ErrorKind::PermissionDenied {
        Error::Device("The Kobo is read-only or locked, so nothing more can be saved.".into())
    } else {
        Error::Device(format!("The Kobo could not be written to: {e}."))
    }
}

fn human(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.0} KB", (b / 1024.0).ceil())
    }
}
