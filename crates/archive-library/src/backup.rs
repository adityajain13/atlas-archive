//! A backup of the whole library as one zip file: the database, the original books, the kept
//! PDFs and the added fonts. The clean copies and covers are made again from those, so they stay
//! out. A backup is unpacked beside the library first and checked; it takes the library's place
//! when the app starts next, and the library that was there is kept.

use crate::error::{Error, Result};
use crate::files::sha256_hex;
use crate::schema;
use crate::Library;
use rusqlite::{params, Connection, OpenFlags};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const DB: &str = "library.db";
const FOLDERS: [&str; 3] = ["originals", "pdfs", "fonts"];
const NAME: &str = "Fanfiction Archive backup ";
/// The name while it is being written, so a half one is never taken for a backup.
const PART: &str = ".fanfiction-archive-backup.part";

/// What a backup file holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupInfo {
    pub path: PathBuf,
    pub bytes: u64,
    pub fics: i64,
    /// Books of the library whose file is not in the backup.
    pub missing: i64,
}

fn is_backup(name: &str) -> bool {
    // "Fanfiction Archive backup 2026-12-31 17.15.zip"
    name.strip_prefix(NAME)
        .and_then(|r| r.strip_suffix(".zip"))
        .is_some_and(|d| {
            d.len() == 16 && d.bytes().all(|b| b.is_ascii_digit() || b" -.".contains(&b))
        })
}

fn beside(root: &Path, what: &str) -> PathBuf {
    let name = root
        .file_name()
        .map_or_else(|| "library".into(), |n| n.to_string_lossy().into_owned());
    root.with_file_name(format!("{name}-{what}"))
}

/// Where an unpacked backup waits for the next start.
fn waiting(root: &Path) -> PathBuf {
    beside(root, "restore")
}

fn bad(why: &str) -> Error {
    Error::Invalid(format!("This backup cannot be used: {why}."))
}

impl Library {
    /// Writes a backup into `folder` and keeps the newest `keep` there. `go_on` is asked before
    /// every file. Nothing in the library waits for this.
    pub fn back_up(
        &self,
        folder: &Path,
        keep: usize,
        go_on: &dyn Fn() -> bool,
    ) -> Result<BackupInfo> {
        if !folder.is_dir() {
            return Err(Error::Io("The backup folder is not there.".into()));
        }
        let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        if real(folder).starts_with(real(&self.layout.root)) {
            return Err(Error::Invalid(
                "Choose a folder outside the library itself.".into(),
            ));
        }
        let part = folder.join(PART);
        let snapshot = self.layout.root.join(".backup.db");
        let _ = fs::remove_file(&snapshot);
        let done = self.write_backup(&part, &snapshot, go_on);
        let _ = fs::remove_file(&snapshot);
        let name = match done {
            Ok(name) => name,
            Err(e) => {
                let _ = fs::remove_file(&part);
                return Err(e);
            }
        };
        let path = folder.join(name);
        fs::rename(&part, &path)?;
        let info = read_info(&path)?;

        let mut old: Vec<PathBuf> = fs::read_dir(folder)?
            .flatten()
            .filter(|e| is_backup(&e.file_name().to_string_lossy()))
            .map(|e| e.path())
            .collect();
        old.sort();
        let extra = old.len().saturating_sub(keep.max(1));
        for p in old.into_iter().take(extra).filter(|p| *p != path) {
            let _ = fs::remove_file(p);
        }
        Ok(info)
    }

    fn write_backup(
        &self,
        part: &Path,
        snapshot: &Path,
        go_on: &dyn Fn() -> bool,
    ) -> Result<String> {
        let name = {
            let conn = self.conn();
            conn.execute("VACUUM INTO ?1", params![snapshot.to_string_lossy()])?;
            conn.query_row(
                "SELECT strftime('%Y-%m-%d %H.%M', 'now', 'localtime')",
                [],
                |r| r.get::<_, String>(0),
            )?
        };
        let mut zip = zip::ZipWriter::new(File::create(part)?);
        // Books are packed already; only the database gets smaller.
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let packed = stored.compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(DB, packed.large_file(true))
            .map_err(zip_err)?;
        io::copy(&mut File::open(snapshot)?, &mut zip)?;
        for dir in FOLDERS {
            let Ok(files) = fs::read_dir(self.layout.root.join(dir)) else {
                continue;
            };
            for entry in files.flatten() {
                if !go_on() {
                    return Err(Error::Io("The backup was stopped.".into()));
                }
                let file = entry.file_name().to_string_lossy().into_owned();
                // A temp file, or one that went away meanwhile.
                if file.starts_with('.') {
                    continue;
                }
                let Ok(mut from) = File::open(entry.path()) else {
                    continue;
                };
                if !from.metadata()?.is_file() {
                    continue;
                }
                zip.start_file(format!("{dir}/{file}"), stored)
                    .map_err(zip_err)?;
                io::copy(&mut from, &mut zip)?;
            }
        }
        let mut out = zip.finish().map_err(zip_err)?;
        out.flush()?;
        out.sync_all()?;
        Ok(format!("{NAME}{name}.zip"))
    }

    /// Unpacks a backup beside this library and checks it. It is used at the next start, by
    /// `finish_restore`. `go_on` is asked before every file.
    pub fn stage_restore(&self, backup: &Path, go_on: &dyn Fn() -> bool) -> Result<BackupInfo> {
        let to = waiting(&self.layout.root);
        let part = beside(&self.layout.root, "restore-part");
        for old in [&to, &part] {
            if old.exists() {
                fs::remove_dir_all(old)?;
            }
        }
        let done = unpack(backup, &part, go_on);
        match done.and_then(|info| Ok(fs::rename(&part, &to).map(|()| info)?)) {
            Ok(info) => Ok(info),
            Err(e) => {
                let _ = fs::remove_dir_all(&part);
                Err(e)
            }
        }
    }

    /// The person changed their mind: the unpacked backup goes.
    pub fn drop_restore(&self) -> Result<()> {
        match fs::remove_dir_all(waiting(&self.layout.root)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

/// Puts an unpacked backup in the library's place, before the library is opened. The library that
/// was there is kept as `library-before-restore` until the next restore. True when it did.
pub fn finish_restore(root: &Path) -> Result<bool> {
    let from = waiting(root);
    if !from.is_dir() {
        return Ok(false);
    }
    let kept = beside(root, "before-restore");
    if root.exists() {
        if kept.exists() {
            fs::remove_dir_all(&kept)?;
        }
        fs::rename(root, &kept)?;
    }
    if let Err(e) = fs::rename(&from, root) {
        // Back to how it was.
        let _ = fs::rename(&kept, root);
        return Err(e.into());
    }
    Ok(true)
}

fn zip_err(e: zip::result::ZipError) -> Error {
    match e {
        zip::result::ZipError::Io(e) => e.into(),
        _ => bad("the file is damaged"),
    }
}

/// The entries of a backup are its database and files one folder deep; anything else is not ours.
fn fine(name: &str) -> bool {
    if name == DB {
        return true;
    }
    name.split_once('/').is_some_and(|(dir, file)| {
        FOLDERS.contains(&dir)
            && !file.is_empty()
            && !file.starts_with('.')
            && !file.contains(['/', '\\', ':'])
    })
}

fn unpack(backup: &Path, to: &Path, go_on: &dyn Fn() -> bool) -> Result<BackupInfo> {
    let mut zip = zip::ZipArchive::new(File::open(backup)?)
        .map_err(|_| bad("it is not a Fanfiction Archive backup"))?;
    let names: Vec<String> = zip.file_names().map(str::to_string).collect();
    if !names.iter().any(|n| n == DB) || !names.iter().all(|n| fine(n)) {
        return Err(bad("it is not a Fanfiction Archive backup"));
    }
    for dir in FOLDERS {
        fs::create_dir_all(to.join(dir))?;
    }
    for name in &names {
        if !go_on() {
            return Err(Error::Io("The restore was stopped.".into()));
        }
        let mut entry = zip.by_name(name).map_err(zip_err)?;
        let mut out = File::create(to.join(name))?;
        // The zip's own checksum is compared while it is read.
        io::copy(&mut entry, &mut out).map_err(|_| bad("the file is damaged"))?;
        out.sync_all()?;
    }
    check(backup, &to.join(DB), &|sha| {
        let mut bytes = Vec::new();
        File::open(to.join("originals").join(format!("{sha}.epub")))
            .and_then(|mut f| f.read_to_end(&mut bytes))
            .is_ok_and(|_| sha256_hex(&bytes) == sha)
    })
}

/// Counts what a finished backup holds, from the file itself.
fn read_info(path: &Path) -> Result<BackupInfo> {
    let mut zip = zip::ZipArchive::new(File::open(path)?).map_err(zip_err)?;
    let db = std::env::temp_dir().join(format!("fa-backup-{}.db", crate::stamp::random_hex()?));
    io::copy(
        &mut zip.by_name(DB).map_err(zip_err)?,
        &mut File::create(&db)?,
    )?;
    let info = check(path, &db, &|sha| {
        zip.index_for_name(&format!("originals/{sha}.epub"))
            .is_some()
    });
    let _ = fs::remove_file(&db);
    info
}

fn check(path: &Path, db: &Path, has: &dyn Fn(&str) -> bool) -> Result<BackupInfo> {
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let fine: String = conn
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
        .map_err(|_| bad("the file is damaged"))?;
    if fine != "ok" {
        return Err(bad("the file is damaged"));
    }
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > schema::VERSION {
        return Err(bad("it was made by a newer version of the app"));
    }
    let mut stmt = conn.prepare(
        "SELECT sha256 FROM originals WHERE current = 1 AND fic_id IN (SELECT id FROM fics)",
    )?;
    let shas: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let fics = conn.query_row("SELECT COUNT(*) FROM fics WHERE removed = 0", [], |r| {
        r.get(0)
    })?;
    Ok(BackupInfo {
        path: path.to_path_buf(),
        bytes: fs::metadata(path)?.len(),
        fics,
        missing: shas.iter().filter(|s| !has(s)).count() as i64,
    })
}
