//! Reading progress from a made-up Kobo database. The device's file must not change.

use archive_kobo::reading_state;
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Device {
    root: PathBuf,
}

impl Device {
    fn new() -> Device {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("archive-kobo-reading-{}-{n}", std::process::id()));
        fs::create_dir_all(root.join(".kobo")).expect("kobo folder");
        Device { root }
    }
    fn db(&self) -> PathBuf {
        self.root.join(".kobo").join("KoboReader.sqlite")
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn make_db(path: &Path) {
    let conn = Connection::open(path).expect("db");
    conn.execute_batch(
        "CREATE TABLE content (ContentID TEXT, ContentType INTEGER, ReadStatus INTEGER, \
         ___PercentRead INTEGER, DateLastRead TEXT);
         INSERT INTO content VALUES
           ('file:///mnt/onboard/Fanfiction%20Archive/Invented%20Author%20-%20Story%20One.kepub.epub', 6, 2, 100, '2026-01-02T10:00:00Z'),
           ('file:///mnt/onboard/Fanfiction Archive/Other%20-%20Two.kepub.epub', 6, 1, 40, NULL),
           ('file:///mnt/onboard/Elsewhere/Not%20Ours.epub', 6, 2, 100, '2026-01-03T10:00:00Z'),
           ('file:///mnt/onboard/Fanfiction Archive/Not%20A%20Book.epub', 5, 2, 100, NULL);",
    )
    .expect("rows");
    conn.close().expect("close");
}

#[test]
fn reads_progress_for_archive_books_only() {
    let d = Device::new();
    make_db(&d.db());
    let before = fs::read(d.db()).expect("db bytes");
    let mut reads = reading_state(&d.root).expect("reads");
    reads.sort_by(|a, b| a.file.cmp(&b.file));
    assert_eq!(reads.len(), 2);
    assert_eq!(reads[0].file, "Invented Author - Story One.kepub.epub");
    assert!(reads[0].finished);
    assert_eq!(reads[0].percent, 100);
    assert_eq!(reads[0].last_read.as_deref(), Some("2026-01-02T10:00:00Z"));
    assert_eq!(reads[1].file, "Other - Two.kepub.epub");
    assert!(!reads[1].finished);
    assert_eq!(reads[1].percent, 40);
    assert_eq!(reads[1].last_read, None);
    // The device's own file is not written, and no sidecar is left beside it.
    assert_eq!(fs::read(d.db()).expect("db again"), before);
    assert!(!d.root.join(".kobo").join("KoboReader.sqlite-wal").exists());
}

#[test]
fn missing_table_gives_an_empty_list() {
    let d = Device::new();
    let conn = Connection::open(d.db()).expect("db");
    conn.execute_batch("CREATE TABLE other (x INTEGER);")
        .expect("table");
    drop(conn);
    assert!(reading_state(&d.root).expect("no error").is_empty());
}

#[test]
fn missing_column_gives_an_empty_list() {
    let d = Device::new();
    let conn = Connection::open(d.db()).expect("db");
    conn.execute_batch("CREATE TABLE content (ContentID TEXT, ContentType INTEGER);")
        .expect("table");
    drop(conn);
    assert!(reading_state(&d.root).expect("no error").is_empty());
}

#[test]
fn no_database_gives_an_empty_list() {
    let d = Device::new();
    assert!(reading_state(&d.root).expect("no error").is_empty());
}
