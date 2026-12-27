//! KEPUB output on invented chapters. The visible text must be the same before and after.

use archive_core::epub::Epub;
use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_core::write::well_formed;
use archive_kobo::to_kepub;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashSet;

/// Every text node in the document, unescaped, in order, with nothing dropped.
fn visible_text(xhtml: &str) -> String {
    let mut reader = Reader::from_str(xhtml);
    let mut out = String::new();
    loop {
        match reader.read_event().expect("well formed") {
            Event::Eof => break,
            Event::Text(t) => out.push_str(&t.unescape().expect("entities")),
            Event::CData(t) => out.push_str(&String::from_utf8_lossy(&t)),
            _ => {}
        }
    }
    out
}

fn chapter_text(epub_bytes: &[u8], path: &str) -> String {
    let book = Epub::open(epub_bytes).expect("opens");
    String::from_utf8(book.entry(path).expect("chapter").data.clone()).expect("utf8")
}

fn book(chapters: Vec<(&str, &str)>, extra: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    build_epub(&BookSpec {
        title: "Invented Book".into(),
        author: "Invented Author".into(),
        source: "https://archiveofourown.org/works/1".into(),
        chapters: chapters
            .into_iter()
            .map(|(title, body)| ChapterSpec {
                title: title.into(),
                body: body.into(),
            })
            .collect(),
        extra,
    })
    .expect("fixture builds")
}

const TRICKY: &str = "<p>Opening line. It has a question? Yes! And &amp; an entity &lt;here&gt;.</p>\
<p>She said: &#8220;Quoted words.&#8221; Then <em>nested <strong>bold. Text</strong> inside</em> ends.</p>\
<p>Line one<br/>Line two. Still going</p>\
<p>\u{4F60}\u{597D}\u{3002}\u{4E16}\u{754C}\u{ff01} Mixed with ASCII. \u{1F600} Smile!</p>\
<script>var x = 1. y;</script><pre>keep. this  spacing</pre>\
<p>Last one.</p>";

#[test]
fn visible_text_is_the_same_before_and_after() {
    let src = book(
        vec![
            ("One", TRICKY),
            ("Two", "<p>Second chapter. Another sentence.</p>"),
        ],
        vec![],
    );
    let out = to_kepub(&src).expect("converts");
    for path in ["OEBPS/text/ch0.xhtml", "OEBPS/text/ch1.xhtml"] {
        let before = chapter_text(&src, path);
        let after = chapter_text(&out, path);
        assert!(well_formed(&after), "{path} stays well formed");
        assert_eq!(visible_text(&before), visible_text(&after), "{path} text");
    }
}

#[test]
fn sentences_are_wrapped_with_unique_paragraph_and_sentence_ids() {
    let src = book(vec![("One", TRICKY)], vec![]);
    let out = to_kepub(&src).expect("converts");
    let xml = chapter_text(&out, "OEBPS/text/ch0.xhtml");
    assert!(xml.contains("<div id=\"book-columns\"><div id=\"book-inner\">"));
    assert!(xml.contains("<span class=\"koboSpan\" id=\"kobo.1.1\">Opening line. </span>"));
    assert!(xml.contains("id=\"kobo.2."), "second paragraph ids");
    let mut ids = HashSet::new();
    for part in xml.split("id=\"kobo.").skip(1) {
        let id = part.split('"').next().expect("id");
        assert!(ids.insert(id.to_string()), "duplicate id kobo.{id}");
    }
    assert!(ids.len() > 10);
}

#[test]
fn script_and_pre_are_left_alone() {
    let src = book(vec![("One", TRICKY)], vec![]);
    let out = to_kepub(&src).expect("converts");
    let xml = chapter_text(&out, "OEBPS/text/ch0.xhtml");
    assert!(xml.contains("<script>var x = 1. y;</script>"));
    assert!(xml.contains("<pre>keep. this  spacing</pre>"));
}

#[test]
fn image_only_cover_page_is_not_touched() {
    let cover = "<div><img src=\"../images/cover.png\" alt=\"\"/></div>";
    let src = book(
        vec![("Cover", cover), ("One", "<p>Text. More.</p>")],
        vec![],
    );
    let out = to_kepub(&src).expect("converts");
    assert_eq!(
        chapter_text(&src, "OEBPS/text/ch0.xhtml"),
        chapter_text(&out, "OEBPS/text/ch0.xhtml")
    );
}

#[test]
fn other_files_are_copied_and_mimetype_stays_first_and_stored() {
    let css = b"body { color: black; }".to_vec();
    let src = book(
        vec![("One", "<p>Text.</p>")],
        vec![("style.css".into(), css.clone())],
    );
    let out = to_kepub(&src).expect("converts");
    assert_eq!(&out[30..38], b"mimetype", "first zip entry");
    let book_out = Epub::open(&out).expect("opens");
    assert_eq!(book_out.entry("OEBPS/style.css").expect("css").data, css);
}

#[test]
fn same_input_gives_the_same_bytes() {
    let src = book(vec![("One", TRICKY)], vec![]);
    assert_eq!(to_kepub(&src).expect("a"), to_kepub(&src).expect("b"));
}

#[test]
fn garbage_is_refused_not_panicked() {
    assert!(to_kepub(b"not a zip").is_err());
}
