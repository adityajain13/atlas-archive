//! Sync on a temp folder that stands in for the Kobo. Books are invented.

use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_kobo::{sync, sync_with_free_space, would_remove, Book, KoboReport, FOLDER};
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A device folder and a library folder, both removed when the test ends.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(name: &str) -> Scratch {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "archive-kobo-test-{}-{name}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("device")).expect("device folder");
        fs::create_dir_all(root.join("library")).expect("library folder");
        Scratch { root }
    }
    fn device(&self) -> PathBuf {
        self.root.join("device")
    }
    fn folder(&self) -> PathBuf {
        self.device().join(FOLDER)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn clean_epub(title: &str, author: &str, text: &str) -> Vec<u8> {
    build_epub(&BookSpec {
        title: title.into(),
        author: author.into(),
        source: "https://archiveofourown.org/works/2".into(),
        chapters: vec![ChapterSpec {
            title: "One".into(),
            body: format!("<p>{text}</p>"),
        }],
        extra: vec![],
    })
    .expect("fixture")
}

/// Writes a clean copy in the library folder and describes it as a book.
fn make(scratch: &Scratch, uid: &str, title: &str, author: &str, version: &str) -> Book {
    let path = scratch.root.join("library").join(format!("{uid}.epub"));
    fs::write(
        &path,
        clean_epub(title, author, &format!("Text of {uid}. More.")),
    )
    .expect("clean copy");
    Book {
        uid: uid.into(),
        title: title.into(),
        author: author.into(),
        fandoms: vec!["Invented Fandom".into()],
        clean: path,
        version: version.into(),
    }
}

fn run(scratch: &Scratch, books: &[Book]) -> KoboReport {
    let cancel = AtomicBool::new(false);
    sync(&scratch.device(), books, true, &|_, _| {}, &cancel).expect("sync runs")
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .expect("folder")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn first_run_writes_all_and_second_writes_none() {
    let s = Scratch::new("first");
    let books = vec![
        make(&s, "u1", "Story One", "Ann Example", "v1"),
        make(&s, "u2", "Story Two", "Ben Example", "v1"),
        make(&s, "u3", "Story Three", "Cal Example", "v1"),
    ];
    let first = run(&s, &books);
    assert_eq!(first.written, 3);
    assert!(first.failed.is_empty());
    assert!(s
        .folder()
        .join("Ann Example - Story One.kepub.epub")
        .is_file());
    assert!(s.folder().join(".archive.json").is_file());

    let second = run(&s, &books);
    assert_eq!(
        (second.written, second.unchanged, second.removed),
        (0, 3, 0)
    );
}

#[test]
fn changed_version_rewrites_one_book() {
    let s = Scratch::new("changed");
    let mut books = vec![
        make(&s, "u1", "Story One", "Ann Example", "v1"),
        make(&s, "u2", "Story Two", "Ben Example", "v1"),
    ];
    run(&s, &books);
    books[1] = make(&s, "u2", "Story Two", "Ben Example", "v2");
    let report = run(&s, &books);
    assert_eq!((report.written, report.unchanged), (1, 1));
}

#[test]
fn removed_book_deletes_only_its_own_file() {
    let s = Scratch::new("removed");
    let mut books = vec![
        make(&s, "u1", "Story One", "Ann Example", "v1"),
        make(&s, "u2", "Story Two", "Ben Example", "v1"),
    ];
    run(&s, &books);
    books.remove(1);
    let report = run(&s, &books);
    assert_eq!(report.removed, 1);
    assert_eq!(
        names(&s.folder()),
        vec![".archive.json", "Ann Example - Story One.kepub.epub"]
    );
}

#[test]
fn foreign_file_stays_and_a_clash_with_it_gets_a_number() {
    let s = Scratch::new("foreign");
    fs::create_dir_all(s.folder()).expect("folder");
    fs::write(
        s.folder().join("Ann Example - Story One.kepub.epub"),
        b"someone else",
    )
    .expect("foreign");
    fs::write(s.folder().join("notes.txt"), b"keep me").expect("foreign");
    let books = vec![make(&s, "u1", "Story One", "Ann Example", "v1")];
    let report = run(&s, &books);
    assert_eq!(report.written, 1);
    assert_eq!(
        fs::read(s.folder().join("notes.txt")).expect("notes"),
        b"keep me"
    );
    assert_eq!(
        fs::read(s.folder().join("Ann Example - Story One.kepub.epub")).expect("foreign"),
        b"someone else"
    );
    assert!(s
        .folder()
        .join("Ann Example - Story One (2).kepub.epub")
        .is_file());
}

#[test]
fn renamed_title_moves_the_file_without_writing_it_again() {
    let s = Scratch::new("renamed");
    let mut books = vec![make(&s, "u1", "Old Title", "Ann Example", "v1")];
    run(&s, &books);
    books[0] = make(&s, "u1", "New Title", "Ann Example", "v1");
    let report = run(&s, &books);
    assert_eq!((report.written, report.unchanged), (0, 1));
    assert_eq!(
        names(&s.folder()),
        vec![".archive.json", "Ann Example - New Title.kepub.epub"]
    );
}

#[test]
fn broken_list_deletes_nothing_and_adopts_matching_files() {
    let s = Scratch::new("broken");
    let books = vec![
        make(&s, "u1", "Story One", "Ann Example", "v1"),
        make(&s, "u2", "Story Two", "Ben Example", "v1"),
    ];
    run(&s, &books);
    fs::write(s.folder().join(".archive.json"), b"{ not json").expect("break list");
    // Book u2 is no longer in the library, but its file is not in a list we trust.
    let report = run(&s, &books[..1]);
    assert_eq!(
        (report.written, report.removed, report.unchanged),
        (0, 0, 1)
    );
    assert!(s
        .folder()
        .join("Ben Example - Story Two.kepub.epub")
        .is_file());
}

#[test]
fn not_enough_space_stops_and_keeps_what_was_written() {
    let s = Scratch::new("space");
    let books = vec![
        make(&s, "u1", "Story One", "Ann Example", "v1"),
        make(&s, "u2", "Story Two", "Ben Example", "v1"),
    ];
    let calls = Cell::new(0);
    let space = |_: &Path| {
        let n = calls.get();
        calls.set(n + 1);
        // Room for the first book only.
        Ok(if n == 0 { u64::MAX / 2 } else { 10 })
    };
    let cancel = AtomicBool::new(false);
    let report = sync_with_free_space(&s.device(), &books, true, &|_, _| {}, &cancel, &space)
        .expect("a stop is a result, not an error");
    let text = report.stopped.clone().expect("stopped");
    assert!(text.contains("more free space"), "{text}");
    assert_eq!(report.written, 1, "the count before the stop is kept");

    assert!(s
        .folder()
        .join("Ann Example - Story One.kepub.epub")
        .is_file());
    assert!(!s
        .folder()
        .join("Ben Example - Story Two.kepub.epub")
        .exists());
    let list = fs::read_to_string(s.folder().join(".archive.json")).expect("list kept");
    assert!(list.contains("Story One"));
}

#[test]
fn cancel_is_checked_between_books() {
    let s = Scratch::new("cancel");
    let books = vec![
        make(&s, "u1", "Story One", "Ann Example", "v1"),
        make(&s, "u2", "Story Two", "Ben Example", "v1"),
    ];
    let cancel = AtomicBool::new(false);
    let progress = |done: usize, _total: usize| {
        if done == 1 {
            cancel.store(true, Ordering::Relaxed);
        }
    };
    let report = sync(&s.device(), &books, true, &progress, &cancel).expect("stop is a result");
    assert!(report.stopped.is_some());
    assert_eq!(report.written, 1);
    assert!(s
        .folder()
        .join("Ann Example - Story One.kepub.epub")
        .is_file());
    assert!(!s
        .folder()
        .join("Ben Example - Story Two.kepub.epub")
        .exists());
}

#[test]
fn name_clashes_between_books_get_numbers() {
    let s = Scratch::new("clash");
    let books = vec![
        make(&s, "u1", "Same Title", "Ann Example", "v1"),
        make(&s, "u2", "Same Title", "Ann Example", "v1"),
    ];
    let report = run(&s, &books);
    assert_eq!(report.written, 2);
    assert!(s
        .folder()
        .join("Ann Example - Same Title.kepub.epub")
        .is_file());
    assert!(s
        .folder()
        .join("Ann Example - Same Title (2).kepub.epub")
        .is_file());
}

#[test]
fn long_and_odd_names_are_made_safe() {
    let s = Scratch::new("odd");
    let long = "Long ".repeat(80);
    let odd = "Why? <Yes> | \"No\" * \u{7}end.";
    let books = vec![
        make(&s, "u1", &long, "Ann Example", "v1"),
        make(&s, "u2", odd, "Ben Example", "v1"),
        make(&s, "u3", "con", "", "v1"),
    ];
    let report = run(&s, &books);
    assert_eq!(report.written, 3, "failed: {:?}", report.failed);
    for name in names(&s.folder()) {
        if name == ".archive.json" {
            continue;
        }
        assert!(
            !name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*']),
            "{name}"
        );
        assert!(!name.chars().any(|c| c.is_control()), "{name}");
        let stem = name.trim_end_matches(".kepub.epub");
        assert!(stem.chars().count() <= 120, "{name}");
        assert!(!stem.ends_with('.') && !stem.ends_with(' '), "{name}");
    }
    // A reserved word on its own gets a prefix, so it is a plain file on FAT and exFAT.
    assert!(s.folder().join("_con.kepub.epub").is_file());
}

#[test]
fn leftover_part_files_of_ours_are_removed_and_others_stay() {
    let s = Scratch::new("parts");
    fs::create_dir_all(s.folder()).expect("folder");
    fs::write(
        s.folder().join("Ann Example - Story One.kepub.epub.part"),
        b"cut short",
    )
    .expect("part");
    fs::write(s.folder().join("other.part"), b"not ours").expect("other");
    let books = vec![make(&s, "u1", "Story One", "Ann Example", "v1")];
    let report = run(&s, &books);
    assert_eq!(report.written, 1);
    assert!(!s
        .folder()
        .join("Ann Example - Story One.kepub.epub.part")
        .exists());
    assert!(s.folder().join("other.part").is_file());
}

#[test]
fn a_book_that_cannot_be_made_is_reported_and_the_rest_go_on() {
    let s = Scratch::new("bad");
    let mut bad = make(&s, "u1", "Broken Story", "Ann Example", "v1");
    fs::write(&bad.clean, b"not an epub").expect("bad copy");
    bad.version = "v1".into();
    let good = make(&s, "u2", "Good Story", "Ben Example", "v1");
    let report = run(&s, &[bad, good]);
    assert_eq!(report.written, 1);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, "Broken Story");
}

#[test]
fn a_missing_device_is_a_plain_sentence() {
    let cancel = AtomicBool::new(false);
    let err = sync(
        Path::new("/no/such/invented/device"),
        &[],
        true,
        &|_, _| {},
        &cancel,
    )
    .expect_err("no device");
    assert!(err.to_string().contains("not connected"), "{err}");
}

#[test]
fn removals_not_allowed_keep_the_file_and_the_entry() {
    let s = Scratch::new("keep");
    let mut books = vec![
        make(&s, "u1", "Story One", "Ann Example", "v1"),
        make(&s, "u2", "Story Two", "Ben Example", "v1"),
    ];
    run(&s, &books);
    books.remove(1);
    assert_eq!(would_remove(&s.device(), &books), (1, 2));
    let cancel = AtomicBool::new(false);
    let report = sync(&s.device(), &books, false, &|_, _| {}, &cancel).expect("runs");
    assert_eq!(report.removed, 0);
    assert!(s
        .folder()
        .join("Ben Example - Story Two.kepub.epub")
        .is_file());
    let list = fs::read_to_string(s.folder().join(".archive.json")).expect("list");
    assert!(list.contains("Story Two"));
    // Once removals are allowed, the same book goes.
    let report = sync(&s.device(), &books, true, &|_, _| {}, &cancel).expect("runs");
    assert_eq!(report.removed, 1);
    assert_eq!(would_remove(&s.device(), &books), (0, 1));
}
