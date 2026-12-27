//! Adding chapters to the end of a story. The books here are invented: Mara, Quay Ledger
//! and Ila Brandt are the only names.

use archive_core::append::append_chapters;
use archive_core::epub::{Entry, Epub};
use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_core::write::write_zip;
use archive_core::{clean, Answers, Options};

fn chapter(title: &str, body: &str) -> ChapterSpec {
    ChapterSpec {
        title: title.into(),
        body: format!("<p>{body}</p>"),
    }
}

fn plain_book() -> Vec<u8> {
    build_epub(&BookSpec {
        title: "Quay Ledger".into(),
        author: "Ila Brandt".into(),
        source: "https://example.invalid/s/1".into(),
        chapters: vec![
            chapter(
                "One",
                "Mara opened the ledger and read the first line of it.",
            ),
            chapter("Two", "The quay was quiet while Ila counted the boats in."),
        ],
        extra: Vec::new(),
    })
    .unwrap()
}

/// A book written the way the other tools write one. `docs` are (id, path under the
/// package folder, title) in reading order. A nav or NCX is added when asked for.
fn raw_book(opf_dir: &str, docs: &[(&str, &str, &str)], nav: bool, ncx: bool) -> Vec<u8> {
    let mut manifest = String::new();
    let mut spine = String::new();
    let mut nav_items = String::new();
    let mut points = String::new();
    let mut entries = vec![Entry {
        name: "META-INF/container.xml".into(),
        data: format!(
            r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="{opf_dir}content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#
        )
        .into_bytes(),
        is_dir: false,
    }];
    for (i, (id, path, title)) in docs.iter().enumerate() {
        manifest.push_str(&format!(
            r#"<item id="{id}" href="{path}" media-type="application/xhtml+xml"/>"#
        ));
        spine.push_str(&format!(r#"<itemref idref="{id}"/>"#));
        nav_items.push_str(&format!(r#"<li><a href="{path}">{title}</a></li>"#));
        points.push_str(&format!(
            r#"<navPoint id="np{i}" playOrder="{}"><navLabel><text>{title}</text></navLabel><content src="{path}"/></navPoint>"#,
            i + 1
        ));
        entries.push(Entry {
            name: format!("{opf_dir}{path}"),
            data: format!(
                r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>{title}</title></head><body><p>Text of {title} for Mara.</p></body></html>"#
            )
            .into_bytes(),
            is_dir: false,
        });
    }
    let mut spine_attr = String::new();
    if nav {
        manifest.push_str(r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"#);
        entries.push(Entry {
            name: format!("{opf_dir}nav.xhtml"),
            data: format!(
                r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol>{nav_items}</ol></nav></body></html>"#
            )
            .into_bytes(),
            is_dir: false,
        });
    }
    if ncx {
        manifest
            .push_str(r#"<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#);
        spine_attr = r#" toc="ncx""#.into();
        entries.push(Entry {
            name: format!("{opf_dir}toc.ncx"),
            data: format!(
                r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head><meta name="dtb:uid" content="x"/></head><docTitle><text>Quay Ledger</text></docTitle><navMap>{points}</navMap></ncx>"#
            )
            .into_bytes(),
            is_dir: false,
        });
    }
    entries.push(Entry {
        name: format!("{opf_dir}content.opf"),
        data: format!(
            r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="bookid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="bookid">urn:raw:1</dc:identifier><dc:title>Quay Ledger</dc:title><dc:creator>Ila Brandt</dc:creator><dc:language>en</dc:language></metadata><manifest>{manifest}</manifest><spine{spine_attr}>{spine}</spine></package>"#
        )
        .into_bytes(),
        is_dir: false,
    });
    write_zip(&entries).unwrap()
}

fn spine(book: &[u8]) -> Vec<String> {
    Epub::open(book).unwrap().spine_ids
}

fn entry(book: &[u8], name: &str) -> Vec<u8> {
    Epub::open(book).unwrap().entry(name).unwrap().data.clone()
}

fn new_chapters() -> Vec<(String, String)> {
    vec![
        (
            "Three".into(),
            "<p>Mara came back to the quay for Ila.</p>".into(),
        ),
        ("Four".into(), "<p>The ledger had a second page.</p>".into()),
    ]
}

#[test]
fn chapters_go_after_the_last_chapter_of_a_fixture_book() {
    let before = plain_book();
    let after = append_chapters(&before, &new_chapters()).unwrap();
    let book = Epub::open(&after).unwrap();
    assert_eq!(book.chapters.len(), 4);
    assert_eq!(spine(&after)[2..], ["appended-1", "appended-2"]);
    assert_eq!(
        entry(&after, "OEBPS/text/ch0.xhtml"),
        entry(&before, "OEBPS/text/ch0.xhtml"),
        "old chapters keep their bytes"
    );
}

#[test]
fn details_first_book_gets_new_chapters_after_the_story_not_before_details() {
    let book = raw_book(
        "OEBPS/",
        &[
            ("details", "details.xhtml", "Details"),
            ("c1", "chapter-1.xhtml", "One"),
            ("c2", "chapter-2.xhtml", "Two"),
        ],
        true,
        true,
    );
    let after = append_chapters(&book, &new_chapters()).unwrap();
    assert_eq!(
        spine(&after),
        ["details", "c1", "c2", "appended-1", "appended-2"]
    );
}

#[test]
fn trailing_details_page_stays_last() {
    let book = raw_book(
        "OEBPS/",
        &[
            ("c1", "text/c1.xhtml", "One"),
            ("c2", "text/c2.xhtml", "Two"),
            ("details", "details.xhtml", "Details"),
        ],
        true,
        false,
    );
    let after = append_chapters(&book, &new_chapters()).unwrap();
    assert_eq!(
        spine(&after),
        ["c1", "c2", "appended-1", "appended-2", "details"]
    );
}

#[test]
fn root_package_with_chapters_in_a_folder_works_too() {
    // The package sits at the root and the chapters in a folder, so hrefs stay relative.
    let book = raw_book(
        "",
        &[
            ("c1", "xhtml/c1.xhtml", "One"),
            ("c2", "xhtml/c2.xhtml", "Two"),
        ],
        true,
        true,
    );
    let after = append_chapters(&book, &new_chapters()).unwrap();
    let opened = Epub::open(&after).unwrap();
    assert_eq!(opened.chapters.len(), 4);
    let added = opened
        .manifest
        .iter()
        .find(|m| m.id == "appended-1")
        .unwrap();
    assert_eq!(added.path, "appended-1.xhtml");
    let nav = String::from_utf8(entry(&after, "nav.xhtml")).unwrap();
    assert!(nav.contains(r#"<li><a href="appended-1.xhtml">Three</a></li>"#));
}

#[test]
fn epub2_book_with_only_an_ncx_gets_new_points_and_keeps_old_ones() {
    let book = raw_book(
        "OEBPS/",
        &[("c1", "c1.xhtml", "One"), ("c2", "c2.xhtml", "Two")],
        false,
        true,
    );
    let after = append_chapters(&book, &new_chapters()).unwrap();
    let before_ncx = String::from_utf8(entry(&book, "OEBPS/toc.ncx")).unwrap();
    let after_ncx = String::from_utf8(entry(&after, "OEBPS/toc.ncx")).unwrap();
    let old_points = before_ncx
        .split("<navMap>")
        .nth(1)
        .unwrap()
        .trim_end_matches("</navMap></ncx>");
    assert!(after_ncx.contains(old_points), "old points are untouched");
    assert!(after_ncx.contains(r#"<content src="appended-1.xhtml"/>"#));
    assert!(after_ncx.contains("<text>Four</text>"));
    assert!(Epub::open(&after).is_ok());
}

#[test]
fn nav_and_ncx_keep_their_old_lines_on_the_fixture_book() {
    let before = plain_book();
    let after = append_chapters(&before, &new_chapters()).unwrap();
    let old_nav = String::from_utf8(entry(&before, "OEBPS/nav.xhtml")).unwrap();
    let new_nav = String::from_utf8(entry(&after, "OEBPS/nav.xhtml")).unwrap();
    assert!(new_nav.contains("<li><a href=\"text/ch1.xhtml\">Two</a></li>"));
    assert!(new_nav.contains("<li><a href=\"appended-2.xhtml\">Four</a></li>"));
    assert_eq!(
        new_nav.replace("<li><a href=\"appended-1.xhtml\">Three</a></li><li><a href=\"appended-2.xhtml\">Four</a></li>", ""),
        old_nav,
        "only the two new lines differ"
    );
}

#[test]
fn an_empty_list_changes_nothing() {
    let before = plain_book();
    assert_eq!(append_chapters(&before, &[]).unwrap(), before);
}

#[test]
fn clean_after_an_append_gives_the_old_chapters_exactly_as_before() {
    let before = plain_book();
    let after = append_chapters(&before, &new_chapters()).unwrap();
    let a = clean(&before, &Options::default(), &Answers::default()).unwrap();
    let b = clean(&after, &Options::default(), &Answers::default()).unwrap();
    for name in ["OEBPS/text/ch0.xhtml", "OEBPS/text/ch1.xhtml"] {
        assert_eq!(entry(&a.epub, name), entry(&b.epub, name), "{name}");
    }
}

#[test]
fn a_book_with_no_chapter_is_refused() {
    let book = raw_book("OEBPS/", &[], false, false);
    assert!(append_chapters(&book, &new_chapters()).is_err());
}
