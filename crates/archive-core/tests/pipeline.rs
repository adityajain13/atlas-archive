//! End-to-end tests on EPUBs built in code. Every fixture is invented.

use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_core::report::{Category, Layout, Outcome};
use archive_core::write::well_formed;
use archive_core::{classify_chapter, clean, restore, Answers, Context, Decision, Options};
use std::collections::BTreeMap;
use std::io::Read;

fn story(n: usize, tag: &str) -> String {
    (0..n)
        .map(|i| {
            format!(
                "<p>The lanterns along the quay flickered while Mara counted the boats, \
                 number {i} in the {tag} line of the evening.</p>"
            )
        })
        .collect()
}

fn book(chapters: Vec<ChapterSpec>) -> Vec<u8> {
    build_epub(&BookSpec {
        title: "Invented Title".into(),
        author: "Invented Writer".into(),
        source: "https://example.invalid/works/1".into(),
        chapters,
        extra: vec![("style.css".into(), b"p { margin: 0 }\n".to_vec())],
    })
    .expect("fixture builds")
}

fn chapter(title: &str, body: String) -> ChapterSpec {
    ChapterSpec {
        title: title.into(),
        body,
    }
}

fn read_entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).expect("entry");
        let mut data = Vec::new();
        f.read_to_end(&mut data).expect("read");
        out.push((f.name().to_string(), data));
    }
    out
}

fn text_of(bytes: &[u8], name: &str) -> Option<String> {
    read_entries(bytes)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, d)| String::from_utf8(d).expect("utf8"))
}

fn options() -> Options {
    Options::default()
}

#[test]
fn plain_book_cuts_top_and_bottom_notes_and_keeps_story() {
    let body = format!(
        "<h2>Chapter 1</h2><p>A/N: Sorry for the late update, I had exams.</p>{}\
         <p>Please review, reviews are love. I do not own them.</p>",
        story(20, "first")
    );
    let input = book(vec![chapter("Chapter 1", body)]);
    let cleaned = clean(&input, &options(), &Answers::default()).expect("clean");

    let ch = text_of(&cleaned.epub, "OEBPS/text/ch0.xhtml").expect("chapter kept");
    assert!(!ch.contains("A/N: Sorry"), "top note should be cut");
    assert!(!ch.contains("Please review"), "bottom note should be cut");
    assert!(
        ch.contains("number 0 in the first line"),
        "story must survive"
    );
    assert!(
        ch.contains("<h2>Chapter 1</h2>"),
        "chapter heading must survive"
    );
    assert_eq!(cleaned.report.count(Outcome::Cut), 2);
    assert!(well_formed(&ch), "output chapter stays well formed");
}

#[test]
fn untouched_files_are_byte_identical_and_zip_order_is_kept() {
    let body = format!(
        "<p>A/N: Hello, sorry for the late update.</p>{}",
        story(20, "x")
    );
    let input = book(vec![chapter("One", body), chapter("Two", story(5, "y"))]);
    let before = read_entries(&input);
    let cleaned = clean(&input, &options(), &Answers::default()).expect("clean");
    let after = read_entries(&cleaned.epub);

    assert_eq!(after[0].0, "mimetype", "mimetype comes first");
    assert_eq!(after[0].1, b"application/epub+zip");
    let order_before: Vec<&str> = before.iter().map(|(n, _)| n.as_str()).collect();
    let order_after: Vec<&str> = after.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(order_before, order_after, "same entries in the same order");

    for (name, data) in &before {
        let changed = name == "OEBPS/text/ch0.xhtml";
        if name == "mimetype" || changed {
            continue;
        }
        let new = after.iter().find(|(n, _)| n == name).map(|(_, d)| d);
        assert_eq!(new, Some(data), "{name} must be byte-identical");
    }
}

#[test]
fn chapter_two_untouched_when_nothing_matches() {
    let input = book(vec![chapter("Two", story(6, "plain"))]);
    let cleaned = clean(&input, &options(), &Answers::default()).expect("clean");
    assert_eq!(cleaned.report.count(Outcome::Cut), 0);
    let before = text_of(&input, "OEBPS/text/ch0.xhtml");
    let after = text_of(&cleaned.epub, "OEBPS/text/ch0.xhtml");
    assert_eq!(before, after);
}

#[test]
fn ao3_like_book_cuts_notes_and_summary_and_leaves_preface() {
    let preface = "<div class=\"preface group\"><h2 class=\"title heading\">Invented Work</h2>\
                   <blockquote class=\"userstuff\"><p>A summary of the whole work.</p></blockquote></div>";
    let start_note = "<div class=\"notes module\" role=\"complementary\"><h3 class=\"heading\">Notes:</h3>\
                      <blockquote class=\"userstuff\"><p>Hello! See the end of the chapter for notes.</p></blockquote></div>";
    let end_note = "<div class=\"end notes module\" role=\"complementary\" id=\"endnotes\"><h3 class=\"heading\">End Notes</h3>\
                    <blockquote class=\"userstuff\"><p>Thanks for reading! Please leave a review, I do not own the characters.</p></blockquote></div>";
    let ch1 = format!(
        "<div class=\"chapter\" id=\"chapter-1\"><h3 class=\"title\">One</h3>{start_note}{}{end_note}</div>",
        story(20, "ao3")
    );
    let input = book(vec![
        chapter("Preface", preface.to_string()),
        chapter("One", ch1),
    ]);
    let cleaned = clean(&input, &options(), &Answers::default()).expect("clean");
    assert_eq!(cleaned.report.layout, Layout::Ao3);

    let pre = text_of(&cleaned.epub, "OEBPS/text/ch0.xhtml").expect("preface kept");
    assert!(
        pre.contains("A summary of the whole work."),
        "preface untouched"
    );

    let ch = text_of(&cleaned.epub, "OEBPS/text/ch1.xhtml").expect("chapter kept");
    assert!(!ch.contains("Hello! See the end"), "start notes cut");
    assert!(!ch.contains("Thanks for reading! Please"), "end notes cut");
    assert!(ch.contains("number 0 in the ao3 line"), "story survives");
    assert!(
        ch.contains("<h3 class=\"title\">One</h3>"),
        "chapter title survives"
    );
    assert!(well_formed(&ch));
}

#[test]
fn fanficfare_like_book_cuts_head_and_foot_notes() {
    let head = "<div class=\"fff_chapter_notes fff_head_notes\"><p>Author note: a gift for a friend.</p></div>";
    let foot = "<div class=\"fff_chapter_notes fff_foot_notes\"><p>Reviews keep me writing, please tell me what you think.</p></div>";
    let body = format!("{head}{}{foot}", story(18, "fff"));
    let input = book(vec![chapter("Three", body)]);
    let cleaned = clean(&input, &options(), &Answers::default()).expect("clean");
    assert_eq!(cleaned.report.layout, Layout::FanFicFare);
    let ch = text_of(&cleaned.epub, "OEBPS/text/ch0.xhtml").expect("kept");
    assert!(!ch.contains("a gift for a friend"));
    assert!(!ch.contains("Reviews keep me writing"));
    assert!(ch.contains("number 0 in the fff line"));
}

#[test]
fn note_only_chapter_is_removed_from_spine_nav_ncx_and_zip() {
    let short_note = "<h2>Chapter 2</h2><p>A/N: Sorry for the late update, my exams went long.</p>\
                      <p>Thanks for reading! Reviews are love, leave one if you can.</p>";
    let input = book(vec![
        chapter("One", story(20, "one")),
        chapter("Chapter 2", short_note.to_string()),
        chapter("Three", story(20, "three")),
    ]);
    let cleaned = clean(&input, &options(), &Answers::default()).expect("clean");
    let names: Vec<String> = read_entries(&cleaned.epub)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert!(
        !names.contains(&"OEBPS/text/ch1.xhtml".to_string()),
        "file left out"
    );
    assert!(names.contains(&"OEBPS/text/ch2.xhtml".to_string()));

    let opf = text_of(&cleaned.epub, "OEBPS/content.opf").expect("opf");
    assert!(!opf.contains("ch1.xhtml"), "manifest entry removed");
    assert!(!opf.contains("idref=\"ch1\""), "spine entry removed");
    assert!(opf.contains("idref=\"ch2\""));
    let nav = text_of(&cleaned.epub, "OEBPS/nav.xhtml").expect("nav");
    assert!(!nav.contains("text/ch1.xhtml"), "nav entry removed");
    assert!(nav.contains("text/ch2.xhtml"));
    let ncx = text_of(&cleaned.epub, "OEBPS/toc.ncx").expect("ncx");
    assert!(!ncx.contains("text/ch1.xhtml"), "ncx entry removed");
    assert!(ncx.contains("text/ch2.xhtml"));
    assert!(cleaned.report.chapters[1].dropped);
    assert!(well_formed(&opf) && well_formed(&nav) && well_formed(&ncx));
}

#[test]
fn restore_round_trip_brings_a_cut_back() {
    let body = format!(
        "<p>A/N: Sorry for the late update, I had exams.</p>{}",
        story(20, "r")
    );
    let input = book(vec![chapter("One", body)]);
    let first = clean(&input, &options(), &Answers::default()).expect("clean");
    let cut = first
        .report
        .items
        .iter()
        .find(|i| i.outcome == Outcome::Cut)
        .expect("a cut item")
        .clone();
    assert!(!text_of(&first.epub, "OEBPS/text/ch0.xhtml")
        .unwrap()
        .contains("A/N: Sorry"));

    let restored = restore(&input, &first.report, std::slice::from_ref(&cut.id)).expect("restore");
    let ch = text_of(&restored.epub, "OEBPS/text/ch0.xhtml").unwrap();
    assert!(
        ch.contains("A/N: Sorry for the late update"),
        "restored note is back"
    );
    assert_eq!(restored.report.count(Outcome::Cut), 0);
}

#[test]
fn answers_override_rules_both_ways() {
    let body = format!(
        "<p>A/N: Sorry for the late update, I had exams.</p>{}",
        story(20, "a")
    );
    let input = book(vec![chapter("One", body)]);
    let first = clean(&input, &options(), &Answers::default()).expect("clean");
    let cut = first
        .report
        .items
        .iter()
        .find(|i| i.outcome == Outcome::Cut)
        .unwrap()
        .clone();

    let mut keep = BTreeMap::new();
    keep.insert(cut.key.clone(), Decision::Keep);
    let kept = clean(&input, &options(), &Answers(keep)).expect("clean");
    assert!(text_of(&kept.epub, "OEBPS/text/ch0.xhtml")
        .unwrap()
        .contains("A/N: Sorry"));

    // A Review item (found text that could be a note) can be answered Cut.
    let found = "<p>Note: the door was locked from the inside, and the key was gone.</p>";
    let found_body = format!("{found}{}", story(20, "a"));
    let found_book = book(vec![chapter("One", found_body)]);
    let review = clean(&found_book, &options(), &Answers::default()).expect("clean");
    let item = review
        .report
        .items
        .iter()
        .find(|i| i.outcome == Outcome::Review)
        .expect("found text goes to review")
        .clone();
    assert!(text_of(&review.epub, "OEBPS/text/ch0.xhtml")
        .unwrap()
        .contains("the door was locked"));
    let mut cut_map = BTreeMap::new();
    cut_map.insert(item.key.clone(), Decision::Cut);
    let answered = clean(&found_book, &options(), &Answers(cut_map)).expect("clean");
    assert!(!text_of(&answered.epub, "OEBPS/text/ch0.xhtml")
        .unwrap()
        .contains("the door was locked"));
}

#[test]
fn cleaning_a_clean_book_cuts_nothing_more() {
    let body = format!(
        "<p>A/N: Sorry for the late update, I had exams.</p>{}",
        story(20, "i")
    );
    let input = book(vec![chapter("One", body)]);
    let once = clean(&input, &options(), &Answers::default()).expect("clean");
    let twice = clean(&once.epub, &options(), &Answers::default()).expect("clean");
    assert_eq!(twice.report.count(Outcome::Cut), 0);
    assert_eq!(
        text_of(&once.epub, "OEBPS/text/ch0.xhtml"),
        text_of(&twice.epub, "OEBPS/text/ch0.xhtml")
    );
}

#[test]
fn malformed_input_returns_an_error() {
    assert!(clean(b"", &options(), &Answers::default()).is_err());
    assert!(clean(b"PK\x03\x04 truncated", &options(), &Answers::default()).is_err());

    let good = book(vec![chapter("One", story(3, "g"))]);
    let truncated = &good[..good.len() / 2];
    assert!(clean(truncated, &options(), &Answers::default()).is_err());
}

#[test]
fn zip_with_parent_directory_entry_is_rejected() {
    use std::io::Write;
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    w.start_file("../escape.xhtml", opts).unwrap();
    w.write_all(b"<p>x</p>").unwrap();
    let bytes = w.finish().unwrap().into_inner();
    assert!(clean(&bytes, &options(), &Answers::default()).is_err());
}

#[test]
fn translation_line_survives_when_the_note_is_cut() {
    let note = "<p>A/N: Sorry for the late update, I had exams.</p>\
                <p>\"Mon ami\" means \"my friend\" in the old tongue.</p>";
    let body = format!("{}{}", note, story(20, "t"));
    let input = book(vec![chapter("One", body)]);
    let cleaned = clean(&input, &options(), &Answers::default()).expect("clean");
    let ch = text_of(&cleaned.epub, "OEBPS/text/ch0.xhtml").unwrap();
    assert!(!ch.contains("A/N: Sorry"));
    assert!(ch.contains("means"), "translation line kept");
    let kept = cleaned
        .report
        .items
        .iter()
        .find(|i| i.category == Category::Translation)
        .expect("translation item");
    assert_eq!(kept.outcome, Outcome::Keep);
}

#[test]
fn repeated_sign_off_alone_goes_to_review_not_cut() {
    // The only evidence is the repetition itself, so it must go to Review.
    let line = "<p>An old proverb says the tide keeps no secrets from the quay.</p>";
    let chapters: Vec<ChapterSpec> = (0..3)
        .map(|i| {
            chapter(
                &format!("Ch{i}"),
                format!("{}{}", story(12, &format!("c{i}")), line),
            )
        })
        .collect();
    let input = book(chapters);
    let cleaned = clean(&input, &options(), &Answers::default()).expect("clean");
    let reviews = cleaned
        .report
        .items
        .iter()
        .filter(|i| i.outcome == Outcome::Review)
        .count();
    assert!(reviews >= 1, "repeated sign-off goes to review");
}

#[test]
fn traps_are_never_cut() {
    let traps = [
        // in-story letter opening a chapter
        "<p>Dear Lily, I hope the winter is kind to you and the boats are home.</p>",
        // first-person narrator
        "<p>I was tired of waiting by the water, so I thought you would like the walk.</p>",
        // a character saying thank you all for coming
        "<p>\"Thank you all for coming tonight,\" said Harry, and the room went quiet.</p>",
        // a character who is a reviewer
        "<p>\"I am a reviewer for the paper, you know,\" Dora said with a grin.</p>",
        // dialogue containing review or update
        "<p>\"Please review the update before the council meets,\" she said.</p>",
        // Previously as narration
        "<p>Previously, she had walked the long road home through the rain.</p>",
        // Note as found text
        "<p>Note: the door was locked from the inside, and the key was gone.</p>",
    ];
    for t in traps {
        let body = format!("{t}{}", story(20, "trap"));
        let items = classify_chapter(&body, &Context::default());
        assert!(
            items.iter().all(|i| i.outcome != Outcome::Cut),
            "trap was cut: {t}"
        );
    }
}

#[test]
fn trap_letter_at_the_end_of_a_chapter_is_kept() {
    let body = format!(
        "{}<p>Yours always, Lily. Dear Harry, the spring will be warm this year.</p>",
        story(20, "letter")
    );
    let items = classify_chapter(&body, &Context::default());
    assert!(items.iter().all(|i| i.outcome != Outcome::Cut));
}
