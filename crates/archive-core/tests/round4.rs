//! Round 4 rules: author habits and bounded-slot verdicts, on EPUBs built in code.
//! Every fixture is invented.

use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_core::report::{Outcome, Report};
use archive_core::{clean, Answers, Cleaned, Options};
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

/// A chapter with a head note, a story and a tail note, each set off by a divider.
fn noted(n: usize, head: &str, tail: &str) -> (String, String) {
    (
        format!("Chapter {n}"),
        format!(
            "<p>{head}</p>{RULE}{}{RULE}<p>{tail}</p>",
            story(12, &format!("c{n}"))
        ),
    )
}

#[test]
fn a_habit_cuts_a_vague_note_but_only_reviews_a_plain_line() {
    // Four chapters open with a clear note. A fifth slot with one vague author clue
    // goes with the habit. A sixth with no clue could be story, so it only goes to
    // Review.
    let mut chapters: Vec<(String, String)> = (1..=4)
        .map(|n| {
            noted(
                n,
                &format!("Hi everybody, here is chapter {n} of the new story."),
                "Till next time.",
            )
        })
        .collect();
    chapters.push((
        "Chapter 5".into(),
        format!(
            "<p>A plain line about the weather over the water.</p>{RULE}{}",
            story(12, "c5")
        ),
    ));
    chapters.push((
        "Chapter 6".into(),
        format!("<p>Hope you like it.</p>{RULE}{}", story(12, "c6")),
    ));
    let cleaned = run(&book(chapters));
    let all = all_text(&cleaned.epub);
    assert!(!all.contains("Hope you like it"));
    assert!(all.contains("plain line about the weather"));
    let plain = cleaned
        .report
        .items
        .iter()
        .find(|i| i.text.contains("plain line about the weather"))
        .expect("the plain line is offered for review");
    assert_eq!(plain.outcome, Outcome::Review);
    assert_eq!(plain.guess, Some(Outcome::Keep));
}

#[test]
fn a_one_line_story_beat_naming_a_character_is_not_cut_by_the_habit() {
    let mut chapters: Vec<(String, String)> = (1..=4)
        .map(|n| {
            noted(
                n,
                &format!("Hi everybody, here is chapter {n} of the new story."),
                "Till next time.",
            )
        })
        .collect();
    // The name Pell is in every story block of this chapter, so the beat is story.
    chapters.push((
        "Chapter 5".into(),
        format!(
            "<p>The gulls went quiet when Pell stepped onto the quay.</p>{RULE}{}",
            story(12, "c5")
        ),
    ));
    let cleaned = run(&book(chapters));
    assert!(
        all_text(&cleaned.epub).contains("gulls went quiet when Pell"),
        "story beat kept"
    );
}

#[test]
fn two_tail_notes_give_no_tail_habit() {
    let chapters = vec![
        noted(1, "Opening line of the chapter.", "Till next time."),
        noted(2, "Opening line of the chapter.", "Till next time."),
        (
            "Chapter 3".into(),
            format!(
                "<p>Opening line of the chapter.</p>{RULE}{}{RULE}<p>The bell rang twice more.</p>",
                story(12, "c3")
            ),
        ),
        (
            "Chapter 4".into(),
            format!(
                "<p>Opening line of the chapter.</p>{RULE}{}{RULE}<p>The bell rang twice more.</p>",
                story(12, "c4")
            ),
        ),
    ];
    let cleaned = run(&book(chapters));
    assert!(
        all_text(&cleaned.epub).contains("The bell rang twice more"),
        "plain tails are not cut without a habit"
    );
}

#[test]
fn dialogue_in_a_slot_is_never_cut_by_the_habit() {
    let mut chapters: Vec<(String, String)> = (1..=4)
        .map(|n| {
            noted(
                n,
                &format!("Hi everybody, here is chapter {n} of the new story."),
                "Till next time.",
            )
        })
        .collect();
    chapters.push((
        "Chapter 5".into(),
        format!(
            "<p>\"Quick note before we start,\" said Pell.</p>{RULE}{}",
            story(12, "c5")
        ),
    ));
    let cleaned = run(&book(chapters));
    assert!(
        all_text(&cleaned.epub).contains("Quick note before we start"),
        "dialogue kept"
    );
    assert!(!texts(&cleaned.report, Outcome::Cut).contains("Quick note before"));
}

#[test]
fn in_story_closing_lines_under_a_divider_are_not_cut() {
    // Every chapter ends with a short in-story line after the divider: a countdown,
    // a journal tally and a radio call. None of them is a note.
    let lines = [
        "Three more days until the tide turns.",
        "Day four: no rain, two boats in.",
        "Calling all boats, over.",
        "Four days left on the calendar.",
    ];
    let chapters: Vec<(String, String)> = lines
        .iter()
        .enumerate()
        .map(|(n, line)| {
            (
                format!("Chapter {}", n + 1),
                format!("{}{RULE}<p>{line}</p>", story(12, &format!("k{n}"))),
            )
        })
        .collect();
    let cleaned = run(&book(chapters));
    let all = all_text(&cleaned.epub);
    for line in lines {
        assert!(all.contains(line), "kept: {line}");
    }
    assert!(!texts(&cleaned.report, Outcome::Cut).contains("Calling all boats"));
}

#[test]
fn bounded_plain_narration_is_kept_never_reviewed() {
    // Third-person narration after the last divider, with no note signal.
    let body = format!(
        "{}{RULE}<p>He walked to the quay. She followed him down. The bell rang. Pell waited there.</p>",
        story(12, "n")
    );
    let cleaned = run(&book(vec![("Chapter 1".into(), body)]));
    let review = texts(&cleaned.report, Outcome::Review);
    assert!(!review.contains("He walked to the quay"), "not reviewed");
    assert!(all_text(&cleaned.epub).contains("He walked to the quay"));
}

#[test]
fn two_different_medium_clues_in_a_slim_tail_are_cut() {
    // "Chapter done" is a medium phrase and "the update" is a medium word. Two
    // different medium clues in a slim run make a note; one would be Review.
    let body = format!(
        "{}{RULE}<p>Chapter done, and the update goes up later.</p>",
        story(12, "m")
    );
    let cleaned = run(&book(vec![("Chapter 1".into(), body)]));
    assert!(
        texts(&cleaned.report, Outcome::Cut).contains("Chapter done"),
        "two medium clues cut"
    );
}

#[test]
fn one_medium_clue_alone_is_not_cut() {
    let body = format!(
        "{}{RULE}<p>Chapter done, and the bell rang.</p>",
        story(12, "m")
    );
    let cleaned = run(&book(vec![("Chapter 1".into(), body)]));
    assert!(!texts(&cleaned.report, Outcome::Cut).contains("Chapter done"));
}

#[test]
fn a_marked_note_is_cut_even_behind_a_long_summary() {
    let p = |n: usize, s: &str| {
        (0..n)
            .map(|i| format!("<p>{s} number {i} on the quay.</p>"))
            .collect::<String>()
    };
    let body = format!(
        "<div class=\"summary module\">{}</div><div class=\"notes module\"><p>Hello again, new chapter.</p></div><div class=\"userstuff\">{}</div>",
        p(20, "A long summary line"),
        p(40, "Mara wrote down boat")
    );
    let raw = archive_core::fixture::build_epub(&archive_core::fixture::BookSpec {
        title: "Quay".into(),
        author: "Oren Vale".into(),
        source: "https://archiveofourown.org/works/1".into(),
        chapters: vec![archive_core::fixture::ChapterSpec {
            title: "One".into(),
            body,
        }],
        extra: vec![],
    })
    .unwrap();
    let out = archive_core::clean(&raw, &Default::default(), &Default::default()).unwrap();
    let book = archive_core::epub::Epub::open(&out.epub).unwrap();
    let text = book
        .chapters
        .iter()
        .map(|c| String::from_utf8_lossy(&book.entry(&c.path).unwrap().data).into_owned())
        .collect::<String>();
    assert!(!text.contains("Hello again"));
    assert_eq!(text.matches("Mara wrote down boat").count(), 40);
}
