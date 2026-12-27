//! Small PDFs built in code from invented text. Each one is checked for the link
//! and title it should give, and the broken ones must never panic.

use archive_pdf::{find_link, PdfError, PdfFacts, MAX_INPUT_BYTES};
use lopdf::{
    dictionary, Dictionary, Document, EncryptionState, EncryptionVersion, Object, Permissions,
    Stream, StringFormat,
};

/// One page: its text lines and the targets of its link annotations.
struct TestPage<'a> {
    lines: Vec<&'a str>,
    uris: Vec<&'a str>,
}

fn page<'a>(lines: &[&'a str], uris: &[&'a str]) -> TestPage<'a> {
    TestPage {
        lines: lines.to_vec(),
        uris: uris.to_vec(),
    }
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
}

fn string(text: &str) -> Object {
    Object::String(text.as_bytes().to_vec(), StringFormat::Literal)
}

/// Builds a document with Helvetica text and optional info entries.
fn build(pages: &[TestPage], info: &[(&str, &str)]) -> Document {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let mut kids = Vec::new();
    for p in pages {
        let mut content = String::from("BT /F1 12 Tf 14 TL 72 720 Td\n");
        for line in &p.lines {
            content.push_str(&format!("({}) Tj T*\n", escape(line)));
        }
        content.push_str("ET\n");
        let content_id = doc.add_object(Stream::new(Dictionary::new(), content.into_bytes()));
        let mut annots = Vec::new();
        for uri in &p.uris {
            let action = dictionary! {
                "S" => "URI",
                "URI" => string(uri),
            };
            let annot = doc.add_object(dictionary! {
                "Type" => "Annot",
                "Subtype" => "Link",
                "Rect" => vec![0.into(), 0.into(), 10.into(), 10.into()],
                "A" => action,
            });
            annots.push(Object::Reference(annot));
        }
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Contents" => content_id,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
            "Annots" => annots,
        });
        kids.push(Object::Reference(page_id));
    }
    doc.set_object(
        pages_id,
        dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => pages.len() as i64,
        },
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    // Encryption needs a file ID in the trailer.
    let id = Object::String(vec![0x42; 16], StringFormat::Literal);
    doc.trailer.set("ID", Object::Array(vec![id.clone(), id]));
    if !info.is_empty() {
        let mut entries = Dictionary::new();
        for (key, value) in info {
            entries.set(*key, string(value));
        }
        let info_id = doc.add_object(entries);
        doc.trailer.set("Info", info_id);
    }
    doc
}

fn bytes(doc: &mut Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("test PDF saves");
    out
}

fn one_page(lines: &[&str], uris: &[&str]) -> Vec<u8> {
    bytes(&mut build(&[page(lines, uris)], &[]))
}

fn facts(bytes: &[u8]) -> PdfFacts {
    find_link(bytes).expect("test PDF reads")
}

#[test]
fn link_annotation_on_page_one_with_first_line_as_title() {
    let pdf = one_page(
        &["Invented Title Line", "Some author note"],
        &["https://www.fanfiction.net/s/7001/1/Invented-Story"],
    );
    let got = facts(&pdf);
    assert_eq!(
        got.link.as_deref(),
        Some("https://www.fanfiction.net/s/7001/1/Invented-Story")
    );
    assert_eq!(got.title.as_deref(), Some("Invented Title Line"));
}

#[test]
fn plain_text_link_on_page_one() {
    let pdf = one_page(
        &["Read it at https://archiveofourown.org/works/606060 today"],
        &[],
    );
    assert_eq!(
        facts(&pdf).link.as_deref(),
        Some("https://archiveofourown.org/works/606060")
    );
}

#[test]
fn short_ao3_form_in_text() {
    let pdf = one_page(&["archiveofourown.org/works/5151"], &[]);
    assert_eq!(
        facts(&pdf).link.as_deref(),
        Some("https://archiveofourown.org/works/5151")
    );
}

#[test]
fn number_broken_across_a_line_end_is_joined() {
    // Raw text gives story 80. The joined text gives 8002, which extends it.
    let pdf = one_page(
        &["https://www.fanfiction.net/s/80", "02/1/Made-Up-Title"],
        &[],
    );
    let link = facts(&pdf).link.expect("a link");
    assert!(link.contains("/s/8002/"), "got {link}");
}

#[test]
fn address_broken_by_a_space_with_no_whole_link_is_joined() {
    let pdf = one_page(
        &["https://archiveofourown.org/works/", "9090 more text"],
        &[],
    );
    assert_eq!(
        facts(&pdf).link.as_deref(),
        Some("https://archiveofourown.org/works/9090")
    );
}

#[test]
fn unrelated_digits_after_a_space_are_not_joined() {
    // The number is complete. 2024 is a year, not part of the story number.
    let pdf = one_page(&["https://www.fanfiction.net/s/4242 2024 notes"], &[]);
    let link = facts(&pdf).link.expect("a link");
    assert!(link.contains("/s/4242"), "got {link}");
    assert!(!link.contains("42422024"), "got {link}");
}

#[test]
fn broken_link_with_no_number_gives_no_link() {
    let pdf = one_page(&["https://archiveofourown.org/works/ see notes"], &[]);
    assert_eq!(facts(&pdf).link, None);
}

#[test]
fn no_link_gives_title_only() {
    let pdf = one_page(&["Just a plain note", "Another line"], &[]);
    let got = facts(&pdf);
    assert_eq!(got.link, None);
    assert_eq!(got.title.as_deref(), Some("Just a plain note"));
}

#[test]
fn info_title_is_used_when_it_is_a_title() {
    let mut doc = build(
        &[page(&["First Line"], &[])],
        &[("Title", "Invented Story Name")],
    );
    assert_eq!(
        facts(&bytes(&mut doc)).title.as_deref(),
        Some("Invented Story Name")
    );
}

#[test]
fn info_title_that_is_a_file_path_is_ignored() {
    let mut doc = build(
        &[page(&["First Line"], &[])],
        &[("Title", "C:\\Users\\someone\\story.pdf")],
    );
    assert_eq!(facts(&bytes(&mut doc)).title.as_deref(), Some("First Line"));
}

#[test]
fn info_subject_link_is_found_after_the_text() {
    let mut doc = build(
        &[page(&["No link in the text"], &[])],
        &[("Subject", "https://www.fanfiction.net/s/9191/1/Made-Up")],
    );
    assert_eq!(
        facts(&bytes(&mut doc)).link.as_deref(),
        Some("https://www.fanfiction.net/s/9191/1/Made-Up")
    );
}

#[test]
fn page_one_link_comes_before_a_later_page() {
    let mut doc = build(
        &[
            page(&["https://archiveofourown.org/works/111"], &[]),
            page(&["https://archiveofourown.org/works/222"], &[]),
        ],
        &[],
    );
    assert_eq!(
        facts(&bytes(&mut doc)).link.as_deref(),
        Some("https://archiveofourown.org/works/111")
    );
}

#[test]
fn last_page_is_read_when_the_front_has_no_link() {
    let mut doc = build(
        &[
            page(&["Front matter"], &[]),
            page(&["More front matter"], &[]),
            page(&["Still no link"], &[]),
            page(&["Middle text"], &[]),
            page(&["Back page"], &["https://archiveofourown.org/works/7373"]),
        ],
        &[],
    );
    assert_eq!(
        facts(&bytes(&mut doc)).link.as_deref(),
        Some("https://archiveofourown.org/works/7373")
    );
}

#[test]
fn encrypted_pdf_says_it_has_a_password() {
    let mut doc = build(&[page(&["Locked text"], &[])], &[]);
    let state = EncryptionState::try_from(EncryptionVersion::V2 {
        document: &doc,
        owner_password: "invented-owner",
        user_password: "invented-user",
        key_length: 128,
        permissions: Permissions::all(),
    })
    .expect("state");
    doc.encrypt(&state).expect("encrypts");
    let locked = bytes(&mut doc);
    assert_eq!(find_link(&locked), Err(PdfError::Encrypted));
}

#[test]
fn garbage_and_empty_input_are_not_pdfs() {
    assert_eq!(find_link(b"not a pdf at all"), Err(PdfError::NotPdf));
    assert_eq!(find_link(b""), Err(PdfError::NotPdf));
}

#[test]
fn truncated_pdf_does_not_panic() {
    let whole = one_page(&["https://archiveofourown.org/works/808"], &[]);
    for cut in [whole.len() / 2, whole.len() - 20, 40] {
        // Either the damage is repaired and the text read, or the file is refused.
        match find_link(&whole[..cut]) {
            Ok(_) | Err(PdfError::Damaged) => {}
            other => panic!("cut at {cut}: {other:?}"),
        }
    }
}

#[test]
fn header_only_pdf_is_damaged_not_a_panic() {
    assert_eq!(find_link(b"%PDF-1.4\n%%EOF\n"), Err(PdfError::Damaged));
}

#[test]
fn file_over_the_limit_is_refused_before_parsing() {
    let big = vec![0u8; MAX_INPUT_BYTES + 1];
    assert_eq!(find_link(&big), Err(PdfError::TooLarge));
}
