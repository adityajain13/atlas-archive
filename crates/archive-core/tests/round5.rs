//! Omakes, notes with more to them than the rules saw, and the second look, on EPUBs built in code.
//! Every fixture is invented.

use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_core::report::{Category, Outcome, Report};
use archive_core::{clean, Answers, Cleaned, Decision, Options};
use std::collections::BTreeMap;
use std::io::Read;

const RULE: &str = "<hr/>";

fn story(n: usize, tag: &str) -> String {
    (0..n)
        .map(|i| {
            format!(
                "<p>The harbour bell rang over the lanes while Pell sorted the nets, \
                 line {i} of the {tag} stretch of the day.</p>"
            )
        })
        .collect()
}

fn book(chapters: Vec<(String, String)>) -> Vec<u8> {
    build_epub(&BookSpec {
        title: "Invented Title".into(),
        author: "Invented Writer".into(),
        source: "https://example.invalid/works/9".into(),
        chapters: chapters
            .into_iter()
            .map(|(title, body)| ChapterSpec { title, body })
            .collect(),
        extra: vec![("style.css".into(), b"p { margin: 0 }\n".to_vec())],
    })
    .expect("fixture builds")
}

fn run(input: &[u8]) -> Cleaned {
    clean(input, &Options::default(), &Answers::default()).expect("clean")
}

fn all_text(bytes: &[u8]) -> String {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut out = String::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).expect("entry");
        if !f.name().ends_with(".xhtml") {
            continue;
        }
        let mut data = String::new();
        f.read_to_string(&mut data).expect("utf8");
        out.push_str(&data);
    }
    out
}

fn texts(report: &Report, outcome: Outcome) -> String {
    report
        .items
        .iter()
        .filter(|i| i.outcome == outcome)
        .map(|i| i.text.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn an_omake_after_the_chapter_goes_to_the_end() {
    for head in [
        "Omake",
        "<b>Omake 2: The Duck</b>",
        "Bonus omake!",
        "*Omake \u{2013} Pell and the Goose*",
    ] {
        let body = format!(
            "{}{RULE}<p>{head}</p><p>\u{201c}Is that my hat?\u{201d} asked the duck.</p><p>Pell fainted.</p>",
            story(12, "o")
        );
        let cleaned = run(&book(vec![("Chapter 1".into(), body)]));
        let left = all_text(&cleaned.epub);
        assert!(
            !left.contains("duck") && !left.contains("fainted"),
            "{head}"
        );
        assert!(left.contains("line 11 of the o stretch"));
        assert!(cleaned
            .report
            .items
            .iter()
            .any(|i| i.category == Category::Omake && i.outcome == Outcome::Cut));
    }
}

#[test]
fn a_chapter_that_is_an_omake_and_talk_of_omakes_stay() {
    let whole = format!("<p>Omake: The Duck</p>{}", story(12, "w"));
    let cleaned = run(&book(vec![("Chapter 1".into(), whole)]));
    assert!(all_text(&cleaned.epub).contains("line 0 of the w stretch"));
    let talk = format!(
        "{}<p>Omakes are what Pell called them.</p>{}",
        story(8, "t"),
        story(8, "u")
    );
    let cleaned = run(&book(vec![("Chapter 1".into(), talk)]));
    assert!(all_text(&cleaned.epub).contains("line 7 of the u stretch"));
}

#[test]
fn a_kept_omake_stays() {
    let body = format!("{}{RULE}<p>Omake</p><p>The duck bowed.</p>", story(12, "k"));
    let input = book(vec![("Chapter 1".into(), body)]);
    let first = run(&input);
    let key = first
        .report
        .items
        .iter()
        .find(|i| i.category == Category::Omake && !i.text.is_empty())
        .map(|i| i.key.clone())
        .expect("found");
    let answers = Answers(BTreeMap::from([(key, Decision::Keep)]));
    let again = clean(&input, &Options::default(), &answers).expect("clean");
    assert!(all_text(&again.epub).contains("The duck bowed."));
}

#[test]
fn the_rest_of_a_long_note_does_not_stay_behind() {
    let body = format!(
        "<p>A/N: Hello again everyone, and thanks for all the reviews!</p>\
         <p>Marlow88: Glad you liked it. The next update should take less time.</p>\
         <p>I hope to post every week, but my exams come first, so please bear with me.</p>\
         <p>Thank you all for reading, and enjoy the chapter!</p>{}",
        story(14, "r")
    );
    let cleaned = run(&book(vec![("Chapter 1".into(), body)]));
    let r = &cleaned.report;
    let seen = format!("{}\n{}", texts(r, Outcome::Cut), texts(r, Outcome::Review));
    for part in [
        "Hello again",
        "Glad you liked",
        "my exams",
        "enjoy the chapter",
    ] {
        assert!(seen.contains(part), "{part} was left unseen");
    }
    assert!(all_text(&cleaned.epub).contains("line 0 of the r stretch"));
    assert!(!seen.contains("harbour bell"));
}

#[test]
fn a_point_of_view_line_is_never_cut_unasked() {
    let body = format!("<p>Pell's POV</p>{}", story(12, "p"));
    let cleaned = run(&book(vec![("Chapter 1".into(), body)]));
    assert!(all_text(&cleaned.epub).contains("Pell's POV"));
}

#[test]
fn a_story_about_someone_who_writes_is_not_asked_about() {
    let body: String = (0..20)
        .map(|i| format!("<p>Oren lit lamp {i} and Mara wrote the number under the last one.</p>"))
        .collect();
    let first: String = (0..20)
        .map(|i| format!("<p>I wrote page {i} by the lamp, and put the pen away.</p>"))
        .collect();
    let cleaned = run(&book(vec![
        ("Chapter 1".into(), body),
        ("Chapter 2".into(), first),
    ]));
    assert!(texts(&cleaned.report, Outcome::Review).is_empty());
    assert!(texts(&cleaned.report, Outcome::Cut).is_empty());
}
