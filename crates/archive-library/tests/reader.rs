//! The reader on invented books: chapters, spots, bookmarks, search, reading status,
//! fonts, and an open book that follows a changed clean copy.

mod support;

use archive_core::fixture::ChapterSpec;
use archive_library::{ImportOutcome, Library, ReadingStatus, Spot};
use std::path::PathBuf;
use support::*;

fn library(tag: &str) -> (TempDir, Library) {
    let dir = TempDir::new(tag);
    let lib = Library::open(dir.path()).expect("library opens");
    (dir, lib)
}

fn spot(chapter: i64, block: i64, ch: i64) -> Spot {
    Spot {
        chapter,
        block,
        ch,
        text: String::new(),
    }
}

fn plain(lib: &Library, dir: &TempDir, tag: &str) -> i64 {
    let bytes = plain_book(&format!("Invented {tag}"), "Dev P", tag);
    fic_id(&import_one(
        lib,
        &write(dir.path(), &format!("{tag}.epub"), &bytes),
    ))
}

/// Paragraphs that differ in their first words, so a spot can tell them apart.
fn numbered_chapter(title: &str, tag: &str, paragraphs: usize) -> ChapterSpec {
    let body: String = (0..paragraphs)
        .map(|i| {
            format!("<p>Part {i:02} of the {tag} chapter, with a few more words after it.</p>")
        })
        .collect();
    chapter(title, body)
}

fn numbered_book(lib: &Library, dir: &TempDir, tag: &str) -> i64 {
    let bytes = book(
        &format!("Invented {tag}"),
        "Ben Kerr",
        &format!("urn:invented:{tag}"),
        vec![
            numbered_chapter("One", tag, 30),
            numbered_chapter("Two", tag, 30),
        ],
    );
    fic_id(&import_one(
        lib,
        &write(dir.path(), &format!("{tag}.epub"), &bytes),
    ))
}

#[test]
fn reader_chapters_are_the_chapters_of_the_fic_page() {
    let (dir, lib) = library("r-chapters");
    let bytes = ao3_book(11, "Invented Harbour", "Ada Quill", "2/2");
    let id = fic_id(&import_one(&lib, &write(dir.path(), "a.epub", &bytes)));

    let page = lib.get_fic(id).unwrap();
    let open = lib.reader_open(id).unwrap().book;
    let from_page: Vec<(String, i64)> = page
        .chapter_list
        .iter()
        .map(|c| (c.title.clone(), c.words))
        .collect();
    let from_reader: Vec<(String, i64)> = open
        .chapters
        .iter()
        .map(|c| (c.title.clone(), c.words))
        .collect();
    assert_eq!(from_page, from_reader);
    assert_eq!(open.words, page.fic.words);
    assert_eq!(open.title, page.fic.title);
}

#[test]
fn chapter_html_is_clean_and_numbered() {
    let (dir, lib) = library("r-html");
    let id = plain(&lib, &dir, "tide");
    let html = lib.reader_chapter(id, 0).unwrap();
    assert!(
        html.contains("<p data-b=\"0\">"),
        "{}",
        &html[..html.len().min(200)]
    );
    assert!(!html.contains("<script"));
    assert!(
        lib.reader_chapter(id, 9).is_err(),
        "a chapter past the end is refused"
    );
    assert!(lib.reader_chapter(id, -1).is_err());
}

#[test]
fn first_open_moves_to_reading_once_and_a_finished_book_stays_read() {
    let (dir, lib) = library("r-status");
    let id = plain(&lib, &dir, "tide");

    let first = lib.reader_open(id).unwrap();
    assert!(first.status_changed);
    assert_eq!(first.book.reading_status, ReadingStatus::Reading);

    lib.set_reading_status(&[id], ReadingStatus::ToRead)
        .unwrap();
    let again = lib.reader_open(id).unwrap();
    assert!(!again.status_changed, "a later open does not move it again");
    assert_eq!(again.book.reading_status, ReadingStatus::ToRead);

    lib.set_reading_status(&[id], ReadingStatus::Reading)
        .unwrap();
    assert!(lib.reader_save_spot(id, &spot(1, 0, 0), true).unwrap());
    assert_eq!(
        lib.get_fic(id).unwrap().fic.reading_status,
        ReadingStatus::Read
    );
    assert!(
        !lib.reader_save_spot(id, &spot(0, 0, 0), false).unwrap(),
        "a spot never changes a book that is Read"
    );
    assert_eq!(
        lib.reader_open(id).unwrap().book.reading_status,
        ReadingStatus::Read
    );
}

#[test]
fn reading_into_another_chapter_brings_a_to_read_book_back() {
    let (dir, lib) = library("r-onwards");
    let id = plain(&lib, &dir, "tide");
    lib.reader_open(id).unwrap();
    assert!(!lib.reader_save_spot(id, &spot(0, 1, 0), false).unwrap());

    lib.set_reading_status(&[id], ReadingStatus::ToRead)
        .unwrap();
    assert!(
        !lib.reader_save_spot(id, &spot(0, 5, 0), false).unwrap(),
        "same chapter"
    );
    assert!(
        lib.reader_save_spot(id, &spot(1, 0, 0), false).unwrap(),
        "another chapter"
    );
    assert_eq!(
        lib.get_fic(id).unwrap().fic.reading_status,
        ReadingStatus::Reading
    );
}

#[test]
fn a_spot_is_found_again_when_its_block_number_moves() {
    let (dir, lib) = library("r-resolve");
    let id = numbered_book(&lib, &dir, "tide");
    lib.reader_open(id).unwrap();
    lib.reader_save_spot(id, &spot(1, 3, 7), false).unwrap();

    // Another device or a later clean copy gives the block a different number.
    let db = rusqlite::Connection::open(dir.path().join("library.db")).unwrap();
    db.execute("UPDATE spots SET block = 20 WHERE fic_id = ?1", [id])
        .unwrap();
    drop(db);
    let got = lib.reader_open(id).unwrap().book.spot.unwrap();
    assert_eq!((got.chapter, got.block, got.ch), (1, 3, 7));

    // Text that is no longer there: the chapter is kept and the block number is kept
    // when it still exists.
    let db = rusqlite::Connection::open(dir.path().join("library.db")).unwrap();
    db.execute(
        "UPDATE spots SET block = 20, text = 'Nothing like this is in the book' WHERE fic_id = ?1",
        [id],
    )
    .unwrap();
    drop(db);
    let got = lib.reader_open(id).unwrap().book.spot.unwrap();
    assert_eq!((got.chapter, got.block), (1, 20));
}

#[test]
fn a_spot_saved_here_has_no_device_and_its_progress_is_by_words() {
    let (dir, lib) = library("r-progress");
    let id = numbered_book(&lib, &dir, "tide");
    lib.reader_open(id).unwrap();
    lib.reader_save_spot(id, &spot(1, 0, 0), false).unwrap();
    let open = lib.reader_open(id).unwrap().book;
    assert_eq!(open.spot_device, None);
    assert!(open.spot_at > 0);

    let listed = lib
        .list_fics()
        .unwrap()
        .into_iter()
        .find(|f| f.id == id)
        .unwrap();
    let p = listed.progress.expect("progress once read");
    assert!(
        (0.45..=0.55).contains(&p),
        "start of the second of two equal chapters: {p}"
    );
    assert!(listed.last_read_at.is_some());

    lib.reader_save_spot(id, &spot(1, 0, 0), true).unwrap();
    let done = lib
        .list_fics()
        .unwrap()
        .into_iter()
        .find(|f| f.id == id)
        .unwrap();
    assert_eq!(done.progress, Some(1.0));
}

#[test]
fn a_book_never_opened_has_no_progress() {
    let (dir, lib) = library("r-none");
    let id = plain(&lib, &dir, "tide");
    let listed = lib
        .list_fics()
        .unwrap()
        .into_iter()
        .find(|f| f.id == id)
        .unwrap();
    assert_eq!(listed.progress, None);
    assert_eq!(listed.last_read_at, None);
}

#[test]
fn search_ignores_case_quotes_and_accents_and_points_at_the_text() {
    let (dir, lib) = library("r-search");
    let body = "<p>She said \u{201C}hush now\u{201D} to the Café keeper.</p>\
                <p>Nothing here.</p>\
                <p>Quay&#8217;s door, the quay again.</p>";
    let bytes = book(
        "Invented Lamp",
        "Ada Quill",
        "urn:invented:lamp",
        vec![chapter("One", body.into())],
    );
    let id = fic_id(&import_one(&lib, &write(dir.path(), "lamp.epub", &bytes)));

    let quotes = lib.reader_search(id, "\"hush now\"").unwrap();
    assert_eq!(quotes.hits.len(), 1);
    let hit = &quotes.hits[0];
    assert_eq!((hit.chapter, hit.block, hit.ch, hit.len), (0, 0, 9, 10));
    assert_eq!(hit.hit, "\u{201C}hush now\u{201D}");
    assert_eq!(hit.before, "She said ");
    assert_eq!(hit.after, " to the Café keeper.");
    assert!(!quotes.more);

    let accent = lib.reader_search(id, "  cafe ").unwrap();
    assert_eq!(accent.hits.len(), 1);
    assert_eq!(accent.hits[0].hit, "Café");
    assert_eq!(accent.hits[0].block, 0);

    let quay = lib.reader_search(id, "QUAY").unwrap();
    assert_eq!(quay.hits.len(), 2);
    assert_eq!(quay.hits[0].hit, "Quay");
    assert_eq!((quay.hits[0].block, quay.hits[0].ch), (2, 0));
    assert_eq!(quay.hits[1].hit, "quay");

    assert!(
        lib.reader_search(id, "a").unwrap().hits.is_empty(),
        "under two characters"
    );
    assert!(lib.reader_search(id, "zebra").unwrap().hits.is_empty());
}

#[test]
fn search_caps_the_hits_and_says_there_are_more() {
    let (dir, lib) = library("r-many");
    let body: String = (0..400).map(|_| "<p>ember ember ember</p>").collect();
    let bytes = book(
        "Invented Coal",
        "Ben Kerr",
        "urn:invented:coal",
        vec![chapter("One", body)],
    );
    let id = fic_id(&import_one(&lib, &write(dir.path(), "coal.epub", &bytes)));
    let found = lib.reader_search(id, "ember").unwrap();
    assert_eq!(found.hits.len(), 300);
    assert!(found.more);
}

#[test]
fn bookmarks_are_listed_in_reading_order_and_removal_keeps_no_trace_here() {
    let (dir, lib) = library("r-bookmarks");
    let id = numbered_book(&lib, &dir, "tide");
    let late = lib
        .bookmark_add(id, &spot(0, 2, 4), Some("  first note  ".into()))
        .unwrap();
    let early = lib.bookmark_add(id, &spot(0, 1, 0), None).unwrap();
    assert_eq!(late.note.as_deref(), Some("first note"));

    let open = lib.reader_open(id).unwrap().book;
    let order: Vec<&str> = open.bookmarks.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(order, vec![early.id.as_str(), late.id.as_str()]);
    assert!(open.bookmarks[0].spot.text.starts_with("Part 01"));

    lib.bookmark_update(id, &early.id, Some("second".into()))
        .unwrap();
    lib.bookmark_remove(id, &late.id).unwrap();
    let open = lib.reader_open(id).unwrap().book;
    assert_eq!(open.bookmarks.len(), 1);
    assert_eq!(open.bookmarks[0].note.as_deref(), Some("second"));
    assert!(
        lib.bookmark_update(id, &late.id, None).is_err(),
        "a removed bookmark cannot change"
    );
    assert!(lib.bookmark_remove(id, &late.id).is_err());
}

#[test]
fn an_open_book_follows_a_clean_copy_that_changed() {
    let (dir, lib) = library("r-stale");
    let id = plain(&lib, &dir, "tide");
    let before = lib.reader_chapter(id, 0).unwrap();
    assert!(before.contains("tide"));

    let other = plain_book("Invented Lamps", "Ben Kerr", "lamps");
    std::fs::write(dir.path().join("clean").join(format!("{id}.epub")), other).unwrap();
    let after = lib.reader_chapter(id, 0).unwrap();
    assert!(after.contains("lamps") && !after.contains("tide"));
}

#[test]
fn a_book_whose_clean_copy_is_missing_says_so() {
    let (dir, lib) = library("r-missing");
    let id = plain(&lib, &dir, "tide");
    std::fs::remove_file(dir.path().join("clean").join(format!("{id}.epub"))).unwrap();
    let err = lib.reader_open(id).unwrap_err().to_string();
    assert!(err.contains("clean copy"), "{err}");
}

#[test]
fn a_spot_survives_an_edit_that_rebuilds_the_book() {
    let (dir, lib) = library("r-edit");
    let id = numbered_book(&lib, &dir, "tide");
    lib.reader_save_spot(id, &spot(1, 4, 2), false).unwrap();
    lib.update_fic(
        id,
        archive_library::FicPatch {
            title: Some("A new title".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let got = lib.reader_open(id).unwrap().book.spot.unwrap();
    assert_eq!((got.chapter, got.block, got.ch), (1, 4, 2));
}

#[test]
fn fonts_are_kept_once_and_bad_files_are_named() {
    let (dir, lib) = library("r-fonts");
    let font = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/Inter-400.ttf");
    let junk = write(dir.path(), "notes.txt", b"hello, not a font");
    let woff = write(dir.path(), "Quay Serif.woff", b"wOFF\0\0\0\0junk");

    let out = lib
        .fonts_add(&[font.clone(), font.clone(), junk, woff])
        .unwrap();
    assert_eq!(out.problems.len(), 1, "{:?}", out.problems);
    assert!(out.problems[0].contains("notes.txt"));
    assert_eq!(
        out.added.len(),
        3,
        "the second copy of the same file gives the same row"
    );

    let list = lib.fonts_list().unwrap();
    assert_eq!(list.len(), 2);
    assert!(list.iter().any(|f| f.name.starts_with("Inter")), "{list:?}");
    assert!(list.iter().any(|f| f.name == "Quay Serif"), "{list:?}");
    assert!(list.iter().all(|f| std::path::Path::new(&f.path).is_file()));

    let inter = list
        .iter()
        .find(|f| f.name.starts_with("Inter"))
        .unwrap()
        .clone();
    lib.fonts_remove(&inter.id).unwrap();
    assert_eq!(lib.fonts_list().unwrap().len(), 1);
    assert!(!std::path::Path::new(&inter.path).exists());
    assert!(lib.fonts_remove(&inter.id).is_err());
}

#[test]
fn a_font_added_before_is_still_listed_after_a_restart() {
    let (dir, lib) = library("r-fonts-restart");
    let font = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/Inter-500.ttf");
    lib.fonts_add(&[font]).unwrap();
    drop(lib);
    let again = Library::open(dir.path()).unwrap();
    assert_eq!(again.fonts_list().unwrap().len(), 1);
}

#[test]
fn importing_the_same_book_again_keeps_its_reader_state() {
    let (dir, lib) = library("r-import");
    let id = plain(&lib, &dir, "tide");
    lib.reader_open(id).unwrap();
    let same = plain_book("Invented tide", "Dev P", "tide");
    let again = import_one(&lib, &write(dir.path(), "again.epub", &same));
    assert!(matches!(again, ImportOutcome::AlreadyHere { .. }));
    assert!(lib.reader_open(id).unwrap().book.spot.is_none());
}
