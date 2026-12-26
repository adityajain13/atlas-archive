//! Round 3 rules, on EPUBs built in code. Every fixture is invented: the names,
//! places and sentences below were written for these tests.

use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_core::report::{Category, Outcome, Report};
use archive_core::{clean, restore, Answers, Cleaned, Options};
use std::io::Read;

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

fn ch(title: &str, body: String) -> ChapterSpec {
    ChapterSpec {
        title: title.into(),
        body,
    }
}

fn book(source: &str, chapters: Vec<ChapterSpec>) -> Vec<u8> {
    build_epub(&BookSpec {
        title: "Invented Title".into(),
        author: "Invented Writer".into(),
        source: source.into(),
        chapters,
        extra: vec![("style.css".into(), b"p { margin: 0 }\n".to_vec())],
    })
    .expect("fixture builds")
}

fn run(input: &[u8]) -> Cleaned {
    clean(input, &Options::default(), &Answers::default()).expect("clean")
}

/// Every text entry of an EPUB, joined, so tests do not depend on file names.
fn all_text(bytes: &[u8]) -> String {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
    let mut out = String::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).expect("entry");
        if !f.name().ends_with(".xhtml") && !f.name().ends_with(".html") {
            continue;
        }
        let mut data = String::new();
        f.read_to_string(&mut data).expect("utf8");
        out.push_str(&data);
    }
    out
}

fn texts(report: &Report, outcome: Outcome) -> Vec<String> {
    report
        .items
        .iter()
        .filter(|i| i.outcome == outcome)
        .map(|i| i.text.clone())
        .collect()
}

fn cut_text(report: &Report) -> String {
    texts(report, Outcome::Cut).join("\n")
}

/// A WebToEpub-style AO3 information page: the source link, the summary and the
/// work metadata as dt/dd pairs.
fn ao3_info(work: u32) -> String {
    format!(
        "<div class=\"webToEpub-info\">\
         <p><a class=\"webToEpub-table-of-content-url\" href=\"https://archiveofourown.org/works/{work}\">Work link</a></p>\
         <div class=\"summary module\"><p>Invented summary about a lighthouse keeper.</p></div>\
         <dl class=\"work meta group\">\
         <dt class=\"rating\">Rating:</dt><dd class=\"rating\"><a>Teen And Up Audiences</a></dd>\
         <dt class=\"warning\">Archive Warning:</dt><dd><a>No Archive Warnings Apply</a></dd>\
         <dt class=\"fandom\">Fandoms:</dt><dd><a>Invented Fandom</a></dd>\
         <dt class=\"freeform\">Additional Tags:</dt><dd><a>Lighthouses</a><a>Slow Burn</a></dd>\
         <dt class=\"language\">Language:</dt><dd>English</dd>\
         <dt class=\"words\">Words:</dt><dd>1200</dd>\
         </dl></div>"
    )
}

fn info_pages_of(report: &Report) -> usize {
    report.info_pages.len()
}

#[test]
fn ao3_webtoepub_book_drops_info_page_into_the_report() {
    let body = format!("<p><b>Chapter 1</b></p>{}", story(20, "first"));
    let input = book(
        "https://archiveofourown.org/works/555",
        vec![ch("Information", ao3_info(555)), ch("Chapter 1", body)],
    );
    let cleaned = run(&input);
    let all = all_text(&cleaned.epub);

    assert!(
        !all.contains("Invented summary about a lighthouse"),
        "info page dropped"
    );
    assert_eq!(info_pages_of(&cleaned.report), 1);
    let page = &cleaned.report.info_pages[0];
    assert_eq!(
        page.details.source_url.as_deref(),
        Some("https://archiveofourown.org/works/555")
    );
    assert_eq!(
        page.details.rating.as_deref(),
        Some("Teen And Up Audiences")
    );
    assert_eq!(page.details.words.as_deref(), Some("1200"));
    assert_eq!(page.details.language.as_deref(), Some("English"));
    assert!(page
        .details
        .summary
        .as_deref()
        .unwrap_or("")
        .contains("lighthouse keeper"));
    assert!(page
        .details
        .fandoms
        .as_ref()
        .is_some_and(|v| v.iter().any(|f| f == "Invented Fandom")));
    assert!(page
        .details
        .freeform_tags
        .as_ref()
        .is_some_and(|v| v.iter().any(|t| t == "Slow Burn")));

    let item = cleaned
        .report
        .items
        .iter()
        .find(|i| matches!(i.category, Category::InfoPage))
        .expect("an InfoPage item");
    assert_eq!(item.outcome, Outcome::Cut);
    assert_eq!(
        item.reasons,
        vec!["details page, saved to the report".to_string()]
    );
    assert!(all.contains("line 0 of the first"), "story kept");
}

#[test]
fn info_page_drop_can_be_restored_from_the_report() {
    let input = book(
        "https://archiveofourown.org/works/556",
        vec![
            ch("Information", ao3_info(556)),
            ch(
                "Chapter 1",
                format!("<p><b>Chapter 1</b></p>{}", story(20, "x")),
            ),
        ],
    );
    let cleaned = run(&input);
    let id = cleaned
        .report
        .items
        .iter()
        .find(|i| matches!(i.category, Category::InfoPage))
        .expect("info item")
        .id
        .clone();
    let restored = restore(&input, &cleaned.report, &[id]).expect("restore");
    assert!(all_text(&restored.epub).contains("Invented summary about a lighthouse"));
}

#[test]
fn ff_net_webtoepub_info_page_reads_the_rated_line() {
    let info = "<div><a class=\"webToEpub-table-of-content-url\" href=\"https://www.fanfiction.net/s/999/1\">Source</a>\
                <span>Rated: Fiction  T - English - Adventure - Chapters: 3 - Words: 4,500 - Reviews: 12 - \
                Complete</span></div>\
                <div class=\"xcontrast_txt\">Invented profile summary about a ferry.</div>";
    let input = book(
        "https://www.fanfiction.net/s/999/1",
        vec![
            ch("Information", info.to_string()),
            ch(
                "Chapter 1",
                format!("<p><b>Chapter 1</b></p>{}", story(20, "ff")),
            ),
        ],
    );
    let cleaned = run(&input);
    assert!(
        !all_text(&cleaned.epub).contains("Rated: Fiction"),
        "info page dropped"
    );
    let d = &cleaned.report.info_pages[0].details;
    assert_eq!(
        d.source_url.as_deref(),
        Some("https://www.fanfiction.net/s/999/1")
    );
    assert_eq!(d.chapters.as_deref(), Some("3"));
    assert_eq!(d.words.as_deref(), Some("4,500"));
    assert_eq!(d.reviews.as_deref(), Some("12"));
    assert_eq!(d.language.as_deref(), Some("English"));
}

#[test]
fn info_page_is_not_a_chapter_for_numbering() {
    // The chapter is the first real one, so its heading repeat is "Chapter 1".
    let input = book(
        "https://archiveofourown.org/works/557",
        vec![
            ch("Information", ao3_info(557)),
            ch("Chapter 1", format!("<p>Chapter 1</p>{}", story(20, "n"))),
        ],
    );
    let cleaned = run(&input);
    let item = cleaned
        .report
        .items
        .iter()
        .find(|i| matches!(i.category, Category::ChapterLabel))
        .expect("heading repeat found");
    assert_eq!(item.outcome, Outcome::Cut);
    assert!(item.text.contains("Chapter 1"));
}

#[test]
fn info_page_is_kept_when_it_is_the_only_content() {
    let input = book(
        "https://archiveofourown.org/works/558",
        vec![ch("Information", ao3_info(558))],
    );
    let cleaned = run(&input);
    assert_eq!(info_pages_of(&cleaned.report), 0, "nothing dropped");
    assert!(all_text(&cleaned.epub).contains("Invented summary about a lighthouse"));
}

#[test]
fn structural_notes_are_cut_whatever_their_counters_say() {
    let body = format!(
        "<div class=\"webToEpub-author-note\"><p>He said she was sure, and I was there too.</p></div>\
         {}\
         <div class=\"notes module\"><p>She said he would never know what I did next.</p></div>",
        story(20, "s")
    );
    let input = book(
        "https://archiveofourown.org/works/560",
        vec![ch("Chapter 1", body)],
    );
    let cleaned = run(&input);
    let all = all_text(&cleaned.epub);
    assert!(!all.contains("He said she was sure"), "webToEpub note cut");
    assert!(
        !all.contains("never know what I did next"),
        "notes module cut"
    );
    assert!(all.contains("line 0 of the s stretch"), "story kept");
}

#[test]
fn bare_label_with_bold_body_is_cut_to_the_formatting_boundary() {
    let body = format!(
        "<p><b>A/N</b></p><p><b>Quick hello before the scene.</b></p>\
         <p><b>Second bold line, same run.</b></p>{}",
        story(20, "b")
    );
    let input = book(
        "https://example.invalid/works/561",
        vec![ch("Chapter 1", body)],
    );
    let cleaned = run(&input);
    let all = all_text(&cleaned.epub);
    assert!(!all.contains("Second bold line"), "bold run cut");
    assert!(!all.contains("Quick hello"), "bold body cut");
    assert!(all.contains("line 0 of the b stretch"), "story kept");
}

#[test]
fn bare_label_ends_at_a_sign_off_line() {
    let body = format!(
        "<p>A/N</p><p>Invented reply to a reader who asked about the lantern.</p>\
         <p>IW</p>{}",
        story(20, "o")
    );
    let input = book(
        "https://example.invalid/works/562",
        vec![ch("Chapter 1", body)],
    );
    let cleaned = run(&input);
    let cut = cut_text(&cleaned.report);
    assert!(cut.contains("Invented reply to a reader"), "reply cut");
    assert!(cut.contains("IW"), "sign-off cut with it");
    assert!(all_text(&cleaned.epub).contains("line 0 of the o stretch"));
}

#[test]
fn bare_label_with_tagged_dialogue_inside_goes_to_review() {
    let body = format!(
        "<p>A/N</p><p>\"Hello there,\" she said to the room.</p>\
         <p>IW</p>{}",
        story(20, "d")
    );
    let input = book(
        "https://example.invalid/works/563",
        vec![ch("Chapter 1", body)],
    );
    let cleaned = run(&input);
    let all = all_text(&cleaned.epub);
    assert!(all.contains("Hello there"), "dialogue kept");
    let review = texts(&cleaned.report, Outcome::Review).join("\n");
    assert!(review.contains("Hello there"), "sent to review");
}

#[test]
fn head_run_ending_in_a_sign_off_is_cut_with_a_strong_author_signal() {
    let body = format!(
        "<p>Sorry for the late update, the exams finally ended.</p>\
         <p>Invented filler about the boats and the tide.</p>\
         <p>IW</p>{}",
        story(20, "h")
    );
    let input = book(
        "https://example.invalid/works/564",
        vec![ch("Chapter 1", body)],
    );
    let cleaned = run(&input);
    let cut = cut_text(&cleaned.report);
    assert!(cut.contains("Sorry for the late update"), "strong line cut");
    assert!(cut.contains("Invented filler about the boats"), "run cut");
    assert!(cut.contains("IW"), "sign-off cut");
    assert!(all_text(&cleaned.epub).contains("line 0 of the h stretch"));
}

#[test]
fn head_run_with_third_person_narration_before_its_sign_off_goes_to_review() {
    let body = format!(
        "<p>Sorry for the late update, the exams finally ended.</p>\
         <p>She sighed and he nodded at the window.</p>\
         <p>IW</p>{}",
        story(20, "r")
    );
    let input = book(
        "https://example.invalid/works/565",
        vec![ch("Chapter 1", body)],
    );
    let cleaned = run(&input);
    let cut = cut_text(&cleaned.report);
    assert!(
        !cut.contains("She sighed and he nodded"),
        "narration not cut"
    );
    let review = texts(&cleaned.report, Outcome::Review).join("\n");
    assert!(
        review.contains("She sighed and he nodded"),
        "run goes to review"
    );
}

#[test]
fn author_voice_traps_are_never_cut() {
    // Each trap sits at the top of the chapter, where the edge rules look.
    let traps = [
        "<p>Ana uploaded the spreadsheet from her desk at work before the meeting.</p>",
        "<p>My profile said I liked hiking, and the swipes kept coming in.</p>",
        "<p>\"Merry Christmas, everyone,\" she said, and the table laughed.</p>",
        "<p>She was posting chapters every night while he slept by the door.</p>",
        "<p>Her website showed the same photo as the spring before, and he closed it.</p>",
    ];
    let body = format!("{}{}", traps.concat(), story(20, "t"));
    let input = book(
        "https://example.invalid/works/566",
        vec![ch("Chapter 1", body)],
    );
    let cleaned = run(&input);
    let cut = cut_text(&cleaned.report);
    for needle in [
        "uploaded the spreadsheet",
        "My profile said",
        "Merry Christmas",
        "posting chapters every night",
        "Her website showed",
    ] {
        assert!(!cut.contains(needle), "trap cut: {needle}");
    }
    assert!(all_text(&cleaned.epub).contains("line 0 of the t stretch"));
}

#[test]
fn strong_voice_lines_at_the_top_are_not_kept() {
    let body = format!(
        "<p>Sorry for the delay in updating this story, exams ate my spring.</p>\
         <p>Another chapter for you, and thank you all for sticking with it.</p>{}",
        story(20, "v")
    );
    let input = book(
        "https://example.invalid/works/567",
        vec![ch("Chapter 1", body)],
    );
    let cleaned = run(&input);
    let flagged = format!(
        "{}\n{}",
        cut_text(&cleaned.report),
        texts(&cleaned.report, Outcome::Review).join("\n")
    );
    assert!(
        flagged.contains("Another chapter for you"),
        "not kept as story"
    );
}

#[test]
fn chapter_heading_repeat_strips_a_numbering_prefix_from_the_title() {
    let body = format!("<p>The Harbour</p>{}", story(20, "p"));
    let input = book(
        "https://example.invalid/works/568",
        vec![ch("3. The Harbour", body)],
    );
    let cleaned = run(&input);
    let item = cleaned
        .report
        .items
        .iter()
        .find(|i| matches!(i.category, Category::ChapterLabel))
        .expect("title repeat found");
    assert_eq!(item.outcome, Outcome::Cut);
    assert!(item.text.contains("The Harbour"));
}

#[test]
fn partly_matching_line_under_a_numbered_title_stays() {
    let body = format!(
        "<p>The Harbour at night, with the gulls</p>{}",
        story(20, "q")
    );
    let input = book(
        "https://example.invalid/works/569",
        vec![ch("Chapter 3: The Harbour", body)],
    );
    let cleaned = run(&input);
    assert!(
        !matches!(
            cleaned.report.items.iter().find(|i| i.text.contains("at night")),
            Some(i) if i.outcome == Outcome::Cut
        ),
        "partly matching line is not cut"
    );
    assert!(all_text(&cleaned.epub).contains("The Harbour at night"));
}
