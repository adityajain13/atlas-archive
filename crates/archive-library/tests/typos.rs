//! Typo fixes and the reader's edits on invented books: the text they make, what undo
//! does, what a saved spot does after a fix in its block, and whether two libraries end
//! with the same text after a sync.

mod support;

use archive_library::{FixRef, Library, Spot, TextSpan};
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

/// The same line in every chapter, one of them inside a longer paragraph: only the line that
/// was held changes. The first chapter is the one after the cover page.
#[test]
fn a_line_that_is_in_many_places_changes_only_where_it_was_held() {
    let (dir, lib) = library("same-line");
    let line = "Mara said nothing.";
    let chapters = (1..=4)
        .map(|n| {
            chapter(
                &format!("Part {n}"),
                format!("<p>{line}</p><p>Lamp {n} went out. {line} The tide came in.</p>"),
            )
        })
        .collect();
    let bytes = book("Same Line", "Dev P", "urn:invented:same-line", chapters);
    let id = fic_id(&import_one(&lib, &write(dir.path(), "same.epub", &bytes)));
    for held in 0..4 {
        let place = lib.edit_sentence_at(id, held, 1, 22).unwrap();
        assert_eq!(place.sentence, line);
        let new = format!("Mara said nothing {held}.");
        lib.edit_save(id, held, 1, 22, place.sentence, new).unwrap();
    }
    for c in 0..4 {
        let html = lib.reader_chapter(id, c).unwrap();
        assert!(
            html.contains(&format!("went out. Mara said nothing {c}. The tide")),
            "{html}"
        );
        assert!(
            html.contains(line),
            "the first line of part {c} stays: {html}"
        );
    }
}

#[test]
fn a_kept_reader_edit_leaves_the_list_on_both_sides_and_an_undo_brings_it_back() {
    let (da, a) = library("keep-edit-a");
    let (_db, b) = library("keep-edit-b");
    let id = import_typo(&a, &da, "keep-edit");
    a.edit_everywhere(id, "the".into(), "teh".into()).unwrap();
    sync_once(&a, &b);
    let text = both_chapters(&a, id);
    let mine = |lib: &Library| {
        lib.fixes_list(None)
            .unwrap()
            .into_iter()
            .find(|f| f.kind == "mine")
            .expect("the edit is listed")
    };
    let edit = mine(&a);
    assert!(!edit.answered);
    let one = [FixRef {
        fic_id: id,
        key: edit.key.clone(),
    }];
    assert!(
        a.fixes_answer(&one, false).is_err(),
        "an edit is taken out by edit_remove alone"
    );
    a.fixes_answer(&one, true).unwrap();
    assert!(mine(&a).answered);
    assert_eq!(both_chapters(&a, id), text, "keeping it changes no text");
    sync_once(&a, &b);
    assert!(mine(&b).answered, "the other device knows it too");
    assert_eq!(both_chapters(&b, only_id(&b)), text);
    assert!(a.undo_last_answer().unwrap());
    assert!(!mine(&a).answered);
    assert_eq!(both_chapters(&a, id), text);
    sync_once(&a, &b);
    assert!(!mine(&b).answered);
}

#[test]
fn canadian_spelling_can_be_undone_for_one_book_or_turned_off_for_all_and_syncs() {
    let (da, a) = library("ca-a");
    let (_db, b) = library("ca-b");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let gray = book(
        "Gray Harbor",
        "Ila Brandt",
        "urn:invented:gray",
        vec![chapter(
            "One",
            "<p>The color of the water was gray and the boats were all in.</p>".into(),
        )],
    );
    import_one(&a, &write(da.path(), "gray.epub", &gray));
    let id = only_id(&a);
    let first = |lib: &Library| lib.reader_chapter(only_id(lib), 0).unwrap();
    let line = |lib: &Library| {
        lib.fixes_list(None)
            .unwrap()
            .into_iter()
            .find(|f| f.kind == "canadian")
    };
    assert!(first(&a).contains("colour of the water was grey"));
    let row = line(&a).expect("one line for the book");
    assert_eq!(
        (row.places, row.answered, row.state.as_str()),
        (2, false, "fixed")
    );

    // Undone for this book, and the other device agrees.
    let item = [FixRef {
        fic_id: id,
        key: row.key.clone(),
    }];
    a.fixes_answer(&item, false).unwrap();
    assert!(first(&a).contains("color of the water was gray"));
    assert_eq!(line(&a).unwrap().state, "undone");
    sync_once(&a, &b);
    assert!(first(&b).contains("color of the water was gray"));
    a.undo_last_answer().unwrap();
    assert!(first(&a).contains("colour of the water was grey"));

    // Marked as fine: no text changes, and it is answered.
    a.fixes_answer(&item, true).unwrap();
    assert!(line(&a).unwrap().answered);
    sync_once(&a, &b);
    assert!(first(&b).contains("colour of the water was grey"));

    // Off for every book, on both devices.
    b.set_canadian_spelling(false).unwrap();
    assert!(b.fixes_wait().unwrap());
    sync_once(&a, &b);
    assert!(!a.canadian_spelling().unwrap());
    for lib in [&a, &b] {
        lib.refresh_fixes(&cancel, &|_, _| {}).unwrap();
        assert!(!lib.fixes_wait().unwrap());
        assert!(first(lib).contains("color of the water was gray"));
        assert!(line(lib).is_none());
    }
}

#[test]
fn own_words_take_the_place_of_a_fix_and_can_be_taken_back() {
    let (dir, lib) = library("typos-own");
    let text = "<p>He walked out of the hall. In in instant the lamps were out, and Mara ran.</p>";
    let path = write(
        dir.path(),
        "own.epub",
        &book(
            "Invented Own",
            "Dev P",
            "urn:invented:own",
            vec![chapter("One", text.into()), chapter("Two", story(6, "own"))],
        ),
    );
    let id = fic_id(&import_one(&lib, &path));
    let fix = lib
        .fixes_list(Some(id))
        .unwrap()
        .into_iter()
        .find(|f| f.kind == "doubled")
        .expect("asked");
    let line = format!("{}{}{}", fix.before, fix.old, fix.after);
    let mine = line.replace("In in instant", "In one instant");
    let edit = lib.fix_edit(id, &fix.key, &line, &mine).unwrap();
    assert!(lib
        .reader_chapter(id, 0)
        .unwrap()
        .contains("In one instant the lamps"));
    // Both are answered: nothing about it is left to do.
    assert!(lib.fixes_list(Some(id)).unwrap().iter().all(|f| f.answered));
    lib.edit_remove(id, &edit).unwrap();
    lib.undo_last_answer().unwrap();
    assert!(lib
        .reader_chapter(id, 0)
        .unwrap()
        .contains("In in instant the lamps"));
    assert!(lib
        .fixes_list(Some(id))
        .unwrap()
        .iter()
        .any(|f| f.key == fix.key && !f.answered));
    let wrong = lib.fix_edit(id, &fix.key, "No such line here", "No line here");
    assert!(wrong.is_err());
}

/// A selection in the reader, from one block and character to another.
fn span_of(chapter: i64, from: (i64, i64), to: (i64, i64)) -> TextSpan {
    TextSpan {
        chapter,
        block: from.0,
        char: from.1,
        end_block: to.0,
        end_char: to.1,
    }
}

#[test]
fn a_text_deleted_in_the_reader_goes_everywhere_and_comes_back() {
    let (da, a) = library("cut-a");
    let (_db, b) = library("cut-b");
    let body = "<p>Mara lit the lamp.</p><p>The tide came in. <b>So</b> what do you think?</p>\
                <p>Tell me all of it!</p><p>She slept until the morning.</p>";
    let bytes = book(
        "Invented Cut",
        "Dev P",
        "urn:invented:cut",
        vec![
            chapter("One", body.into()),
            chapter("Two", "<p>The end.</p>".into()),
        ],
    );
    let id = fic_id(&import_one(&a, &write(da.path(), "cut.epub", &bytes)));
    sync_once(&a, &b);
    let first = a.reader_chapter(id, 0).unwrap();
    assert!(first.contains("Tell me all of it!"), "{first}");

    let span = span_of(0, (1, 18), (2, 18));
    let key = a.edit_cut(id, span).unwrap();
    let now = a.reader_chapter(id, 0).unwrap();
    assert!(!now.contains("think") && !now.contains("Tell me"), "{now}");
    assert!(
        now.contains("The tide came in.") && now.contains("She slept"),
        "{now}"
    );
    let mine: Vec<_> = a
        .fixes_list(Some(id))
        .unwrap()
        .into_iter()
        .filter(|f| f.kind == "mine")
        .collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(
        (mine[0].old.as_str(), mine[0].new.as_str(), mine[0].places),
        ("So what do you think?\nTell me all of it!", "", 1)
    );

    sync_once(&a, &b);
    let there = only_id(&b);
    assert_eq!(
        b.reader_chapter(there, 0).unwrap(),
        now,
        "the other device has it too"
    );

    // The answers file has it with what stood around it, and not among the typos.
    let out = da.path().join("answers.zip");
    assert_eq!(a.export_answers(&out).unwrap(), 1);
    let mut z = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
    let all: serde_json::Value =
        serde_json::from_reader(z.by_name("answers.json").unwrap()).unwrap();
    let one = &all["fics"][0]["deleted"][0];
    assert_eq!(one["text"], "So what do you think?\nTell me all of it!");
    assert!(one["html"].as_str().unwrap().contains("</p><p>"), "{one}");
    assert!(
        one["before"]
            .as_str()
            .unwrap()
            .ends_with("The tide came in."),
        "{one}"
    );
    assert!(
        one["after"].as_str().unwrap().starts_with("She slept"),
        "{one}"
    );
    assert!(one["chapter_length"].as_u64().unwrap() > one["end"].as_u64().unwrap());
    assert!(
        all["typos"].as_array().unwrap().is_empty(),
        "{}",
        all["typos"]
    );

    b.edit_remove(there, &key).unwrap();
    sync_once(&a, &b);
    assert_eq!(a.reader_chapter(id, 0).unwrap(), first);
    a.export_answers(&out).unwrap();
    assert!(a.edit_cut(id, span_of(0, (2, 3), (2, 3))).is_err());
    assert!(a.edit_cut(id, span_of(0, (2, 0), (99, 1))).is_err());
}

#[test]
fn of_the_same_note_in_every_paragraph_the_selected_one_goes() {
    let (dir, lib) = library("cut-same");
    let body = "<p>Review! Mara woke.</p><p>Review! She lit the lamp.</p><p>Review! The end.</p>";
    let bytes = book(
        "Same Cut",
        "Dev P",
        "urn:invented:same-cut",
        vec![chapter("One", body.into())],
    );
    let id = fic_id(&import_one(&lib, &write(dir.path(), "same.epub", &bytes)));
    let html = lib.reader_chapter(id, 0).unwrap();
    assert!(html.contains("Review! She lit"), "{html}");
    lib.edit_cut(id, span_of(0, (1, 0), (1, 7))).unwrap();
    let html = lib.reader_chapter(id, 0).unwrap();
    assert!(
        html.contains("Review! Mara") && html.contains("Review! The end"),
        "{html}"
    );
    assert!(html.contains(">She lit the lamp."), "{html}");
}
