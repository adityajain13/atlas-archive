//! Typo fixes and the reader's edits on invented books: the text they make, what undo
//! does, what a saved spot does after a fix in its block, and whether two libraries end
//! with the same text after a sync.

mod support;

use archive_library::{FixRef, Library, Spot};
use support::*;

fn library(tag: &str) -> (TempDir, Library) {
    let dir = TempDir::new(tag);
    let lib = Library::open(dir.path()).expect("library opens");
    (dir, lib)
}

/// Two chapters with a doubled word in the first paragraph, and the word "boats" in three places.
fn typo_book() -> Vec<u8> {
    book(
        "Invented Typos",
        "Dev P",
        "urn:invented:typos",
        vec![
            chapter(
                "One",
                "<p>Mara saw the the boats come in along the quay.</p>\
                 <p>Quay kept the boats tied all night.</p>"
                    .into(),
            ),
            chapter(
                "Two",
                "<p>The boats were gone by morning, and Mara counted the lamps.</p>".into(),
            ),
        ],
    )
}

fn import_typo(lib: &Library, dir: &TempDir, tag: &str) -> i64 {
    let path = write(dir.path(), &format!("{tag}.epub"), &typo_book());
    fic_id(&import_one(lib, &path))
}

fn only_id(lib: &Library) -> i64 {
    let fics = lib.list_fics().unwrap();
    assert_eq!(fics.len(), 1, "one book in the library");
    fics[0].id
}

fn both_chapters(lib: &Library, id: i64) -> Vec<String> {
    (0..2).map(|c| lib.reader_chapter(id, c).unwrap()).collect()
}

/// Each side sends its state and the other applies it, in both directions.
fn sync_once(a: &Library, b: &Library) {
    let (sa, sb) = (a.export_state().unwrap(), b.export_state().unwrap());
    a.apply(&sb, &mut |sha| b.original_bytes(sha)).unwrap();
    b.apply(&sa, &mut |sha| a.original_bytes(sha)).unwrap();
}

fn doubled_key(lib: &Library, id: i64) -> String {
    let items = lib.fixes_list(Some(id)).unwrap();
    items
        .iter()
        .find(|f| f.kind == "doubled")
        .expect("the doubled word is listed as a typo fix")
        .key
        .clone()
}

#[test]
fn a_fix_answer_and_a_reader_edit_end_with_the_same_text_on_both_sides() {
    let (da, a) = library("typos-a");
    let (db, b) = library("typos-b");
    let ia = import_typo(&a, &da, "a");
    let ib = import_typo(&b, &db, "b");
    sync_once(&a, &b);

    let key = doubled_key(&a, ia);
    a.fixes_answer(&[FixRef { fic_id: ia, key }], false)
        .unwrap();
    let places = b
        .edit_everywhere(ib, "boats".into(), "barges".into())
        .unwrap();
    assert!(places > 0, "the word is changed in the book");

    sync_once(&a, &b);
    sync_once(&a, &b);
    let (ia, ib) = (only_id(&a), only_id(&b));
    let text_a = both_chapters(&a, ia);
    let text_b = both_chapters(&b, ib);
    assert_eq!(text_a, text_b, "both libraries end with the same text");
    assert!(text_a[0].contains("barges"), "the reader edit arrived");
    assert!(text_a[0].contains("the the"), "the kept author text stays");
}

#[test]
fn undoing_a_fix_answer_travels_to_the_other_library() {
    let (da, a) = library("undo-a");
    let (db, b) = library("undo-b");
    let ia = import_typo(&a, &da, "a");
    let _ = import_typo(&b, &db, "b");
    sync_once(&a, &b);
    // A sure fix is applied already; keeping the author's text is the change to undo.
    let before = both_chapters(&a, ia);

    let key = doubled_key(&a, ia);
    a.fixes_answer(&[FixRef { fic_id: ia, key }], false)
        .unwrap();
    sync_once(&a, &b);
    let (ia, ib) = (only_id(&a), only_id(&b));
    assert_ne!(both_chapters(&a, ia), before, "keeping the text changed it");
    assert_eq!(both_chapters(&a, ia), both_chapters(&b, ib));

    assert!(a.undo_last_answer().unwrap(), "there was an answer to undo");
    sync_once(&a, &b);
    assert_eq!(
        both_chapters(&a, ia),
        before,
        "undo restores the fixed text"
    );
    assert_eq!(
        both_chapters(&b, ib),
        before,
        "and the other library follows"
    );
}

#[test]
fn a_saved_spot_still_resolves_after_a_fix_earlier_in_its_block() {
    let (dir, lib) = library("spot");
    let id = import_typo(&lib, &dir, "spot");
    // Keep the doubled word for now, so the spot is saved before the fix that changes its paragraph.
    let key = doubled_key(&lib, id);
    lib.fixes_answer(
        &[FixRef {
            fic_id: id,
            key: key.clone(),
        }],
        false,
    )
    .unwrap();
    let spot = Spot {
        chapter: 0,
        block: 0,
        ch: 30,
        text: String::new(),
    };
    lib.reader_save_spot(id, &spot, false).unwrap();

    lib.fixes_answer(&[FixRef { fic_id: id, key }], true)
        .unwrap();
    assert!(
        lib.reader_chapter(id, 0)
            .unwrap()
            .contains("the boats come in"),
        "the fix is in the paragraph now"
    );

    let open = lib.reader_open(id).unwrap().book;
    let saved = open.spot.expect("the spot is still there");
    assert_eq!(
        (saved.chapter, saved.block),
        (0, 0),
        "same paragraph as before"
    );
}

#[test]
fn a_small_reader_edit_is_offered_everywhere_and_a_second_one_folds_into_it() {
    let (dir, lib) = library("edit");
    let id = import_typo(&lib, &dir, "edit");

    // "boats" starts at character 14 of the second paragraph of the first chapter.
    let found = lib.edit_sentence_at(id, 0, 1, 14).unwrap();
    assert_eq!(found.sentence, "Quay kept the boats tied all night.");
    assert_eq!(found.word, "boats");
    assert_eq!(found.word_start, 14);

    let saved = lib
        .edit_save(
            id,
            0,
            1,
            14,
            found.sentence.clone(),
            "Quay kept the barges tied all night.".into(),
        )
        .unwrap();
    assert!(saved.changed);
    let offer = saved.offer.expect("a word change is offered everywhere");
    assert_eq!(
        (offer.old.as_str(), offer.new.as_str()),
        ("boats", "barges")
    );
    assert!(offer.places >= 1, "the word is in other places too");
    assert!(lib.reader_chapter(id, 0).unwrap().contains("barges tied"));

    // A second change to the same sentence is one change, not two.
    lib.edit_save(
        id,
        0,
        1,
        14,
        "Quay kept the barges tied all night.".into(),
        "Quay kept the barges tied at dawn.".into(),
    )
    .unwrap();
    let mine: Vec<_> = lib
        .fixes_list(Some(id))
        .unwrap()
        .into_iter()
        .filter(|f| f.kind == "mine")
        .collect();
    assert_eq!(mine.len(), 1, "the second change folded into the first");
    assert!(mine[0].places >= 1);
    assert!(lib
        .reader_chapter(id, 0)
        .unwrap()
        .contains("barges tied at dawn"));

    lib.edit_remove(id, &mine[0].key).unwrap();
    assert!(lib
        .reader_chapter(id, 0)
        .unwrap()
        .contains("boats tied all night"));
}

#[test]
fn a_reader_edit_that_grows_a_line_too_much_is_refused() {
    let (dir, lib) = library("grow");
    let id = import_typo(&lib, &dir, "grow");
    let found = lib.edit_sentence_at(id, 0, 1, 14).unwrap();
    let long = format!("{} boats", "very ".repeat(120));
    assert!(lib.edit_save(id, 0, 1, 14, found.sentence, long).is_err());
}
