//! Text deleted in the reader. Every word is invented.

use archive_core::cut_text::cut_place;
use archive_core::epub::Epub;
use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_core::typos::{run, run_spelt, Edit};
use archive_core::Answers;

fn book(bodies: &[&str]) -> Vec<u8> {
    build_epub(&BookSpec {
        title: "Invented Title".into(),
        author: "Invented Writer".into(),
        source: "https://example.invalid/works/1".into(),
        chapters: bodies
            .iter()
            .enumerate()
            .map(|(i, b)| ChapterSpec {
                title: format!("Part {}", i + 1),
                body: (*b).to_string(),
            })
            .collect(),
        extra: vec![],
    })
    .expect("fixture builds")
}

fn chapter(bytes: &[u8], i: usize) -> String {
    let b = Epub::open(bytes).expect("opens");
    let path = b.chapters[i].path.clone();
    String::from_utf8(b.entry(&path).expect("entry").data.clone()).expect("utf8")
}

fn cut(old: &str, chapter: usize, nth: usize) -> Edit {
    Edit {
        id: "c".into(),
        everywhere: false,
        chapter,
        nth,
        old: old.into(),
        new: String::new(),
    }
}

/// The first chapter after one deletion, and how many places it changed.
fn after(body: &str, old: &str, nth: usize) -> (String, usize) {
    let ran = run(
        &book(&[body]),
        &Answers::default(),
        &[cut(old, 0, nth)],
        None,
    )
    .expect("runs");
    (chapter(&ran.epub, 0), ran.edits[0])
}

#[test]
fn a_part_of_a_line_goes_with_the_space_it_leaves() {
    let (out, n) = after(
        "<p>Mara lit the lamp, hi mum, and sat down.</p>",
        "hi mum,",
        0,
    );
    assert_eq!(n, 1);
    assert!(
        out.contains("<p>Mara lit the lamp, and sat down.</p>"),
        "{out}"
    );
    let (out, _) = after("<p>Mara sat down. Please review!</p>", "Please review!", 0);
    assert!(out.contains("<p>Mara sat down.</p>"), "{out}");
}

#[test]
fn bold_text_and_line_breaks_in_between_do_not_matter() {
    let (out, n) = after(
        "<p>The tide came in.</p><p><b>Note:</b> thanks &amp; love<br/>to <i>all</i> of you<br/>see you soon</p><p>Mara woke.</p>",
        "Note: thanks & love to all of you see you soon",
        0,
    );
    assert_eq!(n, 1);
    assert!(!out.contains("Note") && !out.contains("<br"), "{out}");
    assert!(
        out.contains("<p>The tide came in.</p><p>Mara woke.</p>"),
        "{out}"
    );
}

#[test]
fn several_paragraphs_go_with_the_line_between_them() {
    let (out, n) = after(
        "<p>She slept. So that was it!</p><hr/><p>Tell me what you think.</p><p>Bye. The door opened.</p>",
        "So that was it!\nTell me what you think.\nBye.",
        0,
    );
    assert_eq!(n, 1);
    assert!(
        out.contains("<p>She slept.</p><p>The door opened.</p>"),
        "{out}"
    );
}

#[test]
fn of_the_same_words_twice_only_the_chosen_ones_go() {
    let body = "<p>See you. Mara left.</p><p>See you.</p><p>The end.</p>";
    let (out, _) = after(body, "See you.", 1);
    assert!(
        out.contains("<p>See you. Mara left.</p><p>The end.</p>"),
        "{out}"
    );
}

#[test]
fn a_long_deletion_still_holds_when_a_word_in_it_changed_since() {
    let old = "Hello again to everyone who waited so very long for this part of the tale, and thank you for all of the kind words you left me.";
    let body = format!(
        "<p>Mara woke.</p><p>{}</p>",
        old.replace("so very", "sovery much")
    );
    let (out, n) = after(&body, old, 0);
    assert_eq!(n, 1);
    assert!(!out.contains("everyone"), "{out}");
    // Another text with the same length is not taken for it.
    let (_, n) = after(
        &format!("<p>{}</p>", "Mara counted the lamps. ".repeat(8)),
        old,
        0,
    );
    assert_eq!(n, 0);
}

#[test]
fn it_is_found_in_another_chapter_and_under_the_other_spelling() {
    let b = book(&[
        "<p>Mara woke.</p>",
        "<p>I love the colour of this chapter! Mara slept.</p>",
    ]);
    let e = [cut("I love the colour of this chapter!", 0, 0)];
    let ran = run(&b, &Answers::default(), &e, None).unwrap();
    assert_eq!(ran.edits, [1]);
    assert!(chapter(&ran.epub, 1).contains("<p>Mara slept.</p>"));
    let b = book(&["<p>I love the color of this chapter! Mara slept by the window all night.</p>"]);
    for canadian in [true, false] {
        let ran = run_spelt(&b, &Answers::default(), &e, None, canadian).unwrap();
        assert_eq!(ran.edits, [1], "canadian {canadian}");
    }
}

#[test]
fn a_whole_chapter_can_go_and_the_place_is_known() {
    let (out, n) = after("<p>Only a note.</p><p>Bye.</p>", "Only a note. Bye.", 0);
    assert_eq!(n, 1);
    assert!(!out.contains("<p>"), "{out}");
    let b = book(&["<p>Mara woke.</p><p>Only a <b>note</b>.</p>"]);
    let path = Epub::open(&b).unwrap().chapters[0].path.clone();
    let at = cut_place(&b, &path, "Only a note.", 0).unwrap().unwrap();
    assert_eq!(&at.source[at.start..at.end], "Only a <b>note</b>.");
    assert!(cut_place(&b, &path, "Only a note.", 1).unwrap().is_none());
}
