//! PDF to EPUB on invented PDFs built here with lopdf. Names, links and text are made up.

use archive_core::epub::Epub;
use archive_pdf::{to_epub, PdfError, PdfFacts};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream, StringFormat};

#[derive(Clone, Copy)]
enum F {
    Regular,
    Bold,
    Italic,
    /// A font whose codes are mapped by a ToUnicode table: 0x41 to 0x5A give a to z.
    Mapped,
}

/// One line of text: left edge, baseline, size, font and the text.
struct Ln {
    x: f64,
    y: f64,
    size: f64,
    font: F,
    text: &'static str,
}

fn ln(x: f64, y: f64, size: f64, font: F, text: &'static str) -> Ln {
    Ln {
        x,
        y,
        size,
        font,
        text,
    }
}

/// Body text at the usual size, left margin 72.
fn body(y: f64, text: &'static str) -> Ln {
    ln(72.0, y, 11.0, F::Regular, text)
}

fn content_of(lines: &[Ln]) -> Vec<u8> {
    let mut ops = Vec::new();
    for l in lines {
        let font = match l.font {
            F::Regular => "F1",
            F::Bold => "F2",
            F::Italic => "F3",
            F::Mapped => "F4",
        };
        ops.push(Operation::new("BT", vec![]));
        ops.push(Operation::new(
            "Tf",
            vec![Object::Name(font.as_bytes().to_vec()), l.size.into()],
        ));
        ops.push(Operation::new("Td", vec![l.x.into(), l.y.into()]));
        ops.push(Operation::new(
            "Tj",
            vec![Object::String(
                l.text.as_bytes().to_vec(),
                StringFormat::Literal,
            )],
        ));
        ops.push(Operation::new("ET", vec![]));
    }
    Content { operations: ops }.encode().unwrap_or_default()
}

/// Builds a PDF with one page per entry. `outline` lists (title, page index).
fn make(pages: &[Vec<Ln>], outline: &[(&str, usize)]) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let f1 = doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding"});
    let f2 = doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Bold", "Encoding" => "WinAnsiEncoding"});
    let f3 = doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica-Oblique", "Encoding" => "WinAnsiEncoding"});
    let cmap = b"1 begincodespacerange <00> <FF> endcodespacerange
        1 beginbfrange <41> <5A> <0061> endbfrange";
    let cmap_id = doc.add_object(Stream::new(Dictionary::new(), cmap.to_vec()));
    let f4 = doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Invented-Cipher", "ToUnicode" => cmap_id});
    let fonts = dictionary! {"F1" => f1, "F2" => f2, "F3" => f3, "F4" => f4};

    let mut kids: Vec<Object> = Vec::new();
    let mut page_ids: Vec<ObjectId> = Vec::new();
    for lines in pages {
        let content_id = doc.add_object(Stream::new(Dictionary::new(), content_of(lines)));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Contents" => content_id,
            "Resources" => dictionary! {"Font" => fonts.clone()},
        });
        page_ids.push(page_id);
        kids.push(Object::Reference(page_id));
    }
    doc.set_object(
        pages_id,
        dictionary! {"Type" => "Pages", "Kids" => kids, "Count" => pages.len() as i64},
    );

    let mut catalog = dictionary! {"Type" => "Catalog", "Pages" => pages_id};
    if !outline.is_empty() {
        let outlines_id = doc.new_object_id();
        let item_ids: Vec<ObjectId> = outline.iter().map(|_| doc.new_object_id()).collect();
        for (i, (title, page)) in outline.iter().enumerate() {
            let mut item = dictionary! {
                "Title" => Object::String(title.as_bytes().to_vec(), StringFormat::Literal),
                "Parent" => outlines_id,
                "Dest" => vec![
                    Object::Reference(page_ids[*page]),
                    Object::Name(b"XYZ".to_vec()),
                    0.into(),
                    792.into(),
                    Object::Null,
                ],
            };
            if i > 0 {
                item.set("Prev", item_ids[i - 1]);
            }
            if i + 1 < item_ids.len() {
                item.set("Next", item_ids[i + 1]);
            }
            doc.set_object(item_ids[i], item);
        }
        doc.set_object(
            outlines_id,
            dictionary! {
                "Type" => "Outlines",
                "First" => item_ids[0],
                "Last" => item_ids[item_ids.len() - 1],
                "Count" => outline.len() as i64,
            },
        );
        catalog.set("Outlines", outlines_id);
    }
    let catalog_id = doc.add_object(catalog);
    doc.trailer.set("Root", catalog_id);
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("test PDF saves");
    out
}

fn facts(title: &str, link: Option<&str>) -> PdfFacts {
    PdfFacts {
        link: link.map(str::to_string),
        title: Some(title.to_string()),
    }
}

/// The XHTML of every chapter, in order, by file name.
fn chapters(epub_bytes: &[u8]) -> Vec<String> {
    let book = Epub::open(epub_bytes).expect("EPUB opens");
    book.chapters
        .iter()
        .map(|c| {
            String::from_utf8(book.entry(&c.path).expect("chapter").data.clone()).expect("utf8")
        })
        .collect()
}

fn all_text(epub_bytes: &[u8]) -> String {
    chapters(epub_bytes).join("\n")
}

/// Story chapters only: the details page is left out.
fn story_chapters(epub_bytes: &[u8]) -> Vec<String> {
    chapters(epub_bytes)
        .into_iter()
        .filter(|c| c.contains("book-columns") || c.contains("<h2>"))
        .collect()
}

const HEAD: &str = "Invented Running Head";

#[test]
fn two_chapters_from_the_outline() {
    let pages = vec![
        vec![
            ln(72.0, 700.0, 16.0, F::Bold, "Chapter One"),
            body(670.0, "The first chapter begins here with invented words."),
            body(650.0, "It keeps going for a line or two more."),
        ],
        vec![
            ln(72.0, 700.0, 16.0, F::Bold, "Chapter Two"),
            body(670.0, "The second chapter has its own invented words."),
        ],
    ];
    let pdf = make(&pages, &[("Chapter One", 0), ("Chapter Two", 1)]);
    let out = to_epub(&pdf, &facts("Invented Story", None)).expect("converts");
    let story = story_chapters(&out);
    assert_eq!(story.len(), 2, "two chapters");
    assert!(story[0].contains("<h2>Chapter One</h2>"));
    assert!(story[1].contains("<h2>Chapter Two</h2>"));
    assert!(story[0].contains("The first chapter begins here"));
    assert!(!story[0].contains("Chapter Two"));
}

#[test]
fn two_chapters_from_headings_without_an_outline() {
    let pages = vec![vec![
        ln(72.0, 700.0, 16.0, F::Bold, "Chapter One"),
        body(670.0, "Text of the first chapter, invented."),
        ln(72.0, 600.0, 16.0, F::Bold, "Chapter Two"),
        body(570.0, "Text of the second chapter, also invented."),
    ]];
    let out = to_epub(&make(&pages, &[]), &facts("Invented Story", None)).expect("converts");
    let story = story_chapters(&out);
    assert_eq!(story.len(), 2);
    assert!(story[1].contains("second chapter"));
}

#[test]
fn running_heads_and_page_numbers_are_dropped() {
    let mut pages = Vec::new();
    for n in 0..4 {
        pages.push(vec![
            ln(72.0, 770.0, 9.0, F::Regular, HEAD),
            body(700.0, "A line of invented story text that keeps going."),
            body(680.0, "Another line of the same invented story text."),
            ln(
                300.0,
                30.0,
                9.0,
                F::Regular,
                match n {
                    0 => "1",
                    1 => "2",
                    2 => "3",
                    _ => "4",
                },
            ),
        ]);
    }
    let out = to_epub(&make(&pages, &[]), &facts("Invented Story", None)).expect("converts");
    let text = all_text(&out);
    assert!(!text.contains(HEAD), "running head left in");
    assert!(story_chapters(&out)
        .iter()
        .all(|c| !c.contains(">2<") && !c.contains(">3<")));
    assert!(text.contains("A line of invented story text"));
}

#[test]
fn chapter_headings_at_the_top_of_every_page_are_not_running_heads() {
    let page = |head: &'static str, text: &'static str| {
        vec![ln(72.0, 750.0, 18.0, F::Bold, head), body(700.0, text)]
    };
    let pdf = make(
        &[
            page("Chapter 1", "Mara counted the first boat from the wall."),
            page(
                "Chapter 2",
                "Oren lit the second lamp before the rain came.",
            ),
            page("Chapter 3", "Nobody wrote the third number in the book."),
        ],
        &[],
    );
    let epub = to_epub(&pdf, &facts("Quay Ledger", None)).unwrap();
    assert_eq!(story_chapters(&epub).len(), 3);
}

#[test]
fn hyphen_joins_only_when_the_word_is_known_elsewhere() {
    let pages = vec![vec![
        body(700.0, "We stay together at the start of this line."),
        body(680.0, "The journey was long and we stay to-"),
        body(668.0, "gether until the end of it."),
        body(640.0, "This is a well-"),
        body(628.0, "known idea in invented text."),
    ]];
    let out = to_epub(&make(&pages, &[]), &facts("Invented Story", None)).expect("converts");
    let text = all_text(&out);
    assert!(text.contains("we stay together until the end"), "{text}");
    assert!(text.contains("well-known idea"), "{text}");
}

#[test]
fn paragraph_continues_across_a_page_break() {
    let pages = vec![
        vec![
            body(700.0, "Opening words that run on and on"),
            body(680.0, "the story continues"),
        ],
        vec![
            body(700.0, "on the next page, as one sentence."),
            body(640.0, "A new paragraph starts here."),
        ],
    ];
    let out = to_epub(&make(&pages, &[]), &facts("Invented Story", None)).expect("converts");
    let text = all_text(&out);
    assert!(
        text.contains("the story continues on the next page, as one sentence."),
        "{text}"
    );
    assert!(text.contains("<p>A new paragraph starts here.</p>"));
}

#[test]
fn italics_and_bold_come_from_the_font() {
    let pages = vec![vec![
        ln(72.0, 700.0, 11.0, F::Italic, "A slanted invented word."),
        ln(72.0, 680.0, 11.0, F::Bold, "A heavy invented word."),
    ]];
    let out = to_epub(&make(&pages, &[]), &facts("Invented Story", None)).expect("converts");
    let text = all_text(&out);
    assert!(text.contains("<em>A slanted invented word.</em>"), "{text}");
    assert!(
        text.contains("<strong>A heavy invented word.</strong>"),
        "{text}"
    );
}

#[test]
fn scene_break_is_its_own_centred_paragraph() {
    let pages = vec![vec![
        body(700.0, "The scene before the break has invented words."),
        ln(296.0, 670.0, 11.0, F::Regular, "* * *"),
        body(640.0, "The scene after the break has more invented words."),
    ]];
    let out = to_epub(&make(&pages, &[]), &facts("Invented Story", None)).expect("converts");
    let text = all_text(&out);
    assert!(text.contains("<p class=\"center\">* * *</p>"), "{text}");
    assert!(text.contains("<p>The scene after the break"));
}

#[test]
fn text_with_no_headings_is_one_chapter_named_for_the_title() {
    let pages = vec![vec![body(700.0, "Only one part of invented text here.")]];
    let out = to_epub(&make(&pages, &[]), &facts("Invented Single Story", None)).expect("converts");
    let story = story_chapters(&out);
    assert_eq!(story.len(), 1);
    assert!(story[0].contains("<h2>Invented Single Story</h2>"));
}

#[test]
fn a_cipher_font_is_read_through_its_to_unicode_map() {
    let pages = vec![vec![ln(72.0, 700.0, 11.0, F::Mapped, "HELLO WORLD")]];
    let out = to_epub(&make(&pages, &[]), &facts("Invented Story", None)).expect("converts");
    assert!(all_text(&out).contains("hello world"));
}

#[test]
fn a_scan_with_no_text_is_refused() {
    let pages = vec![Vec::new(), Vec::new()];
    assert_eq!(
        to_epub(&make(&pages, &[]), &facts("Scan", None)),
        Err(PdfError::NoText)
    );
}

#[test]
fn garbage_is_refused_and_never_panics() {
    assert_eq!(
        to_epub(b"not a pdf", &facts("x", None)),
        Err(PdfError::NotPdf)
    );
    assert!(to_epub(b"%PDF-1.4 garbage with no objects", &facts("x", None)).is_err());
    let pdf = make(&[vec![body(700.0, "Some invented text.")]], &[]);
    for cut in [pdf.len() / 3, pdf.len() / 2, pdf.len() - 10] {
        let _ = to_epub(&pdf[..cut], &facts("x", None));
    }
}

#[test]
fn title_page_becomes_metadata_and_dc_source_is_the_link() {
    let link = "https://archiveofourown.org/works/424242";
    let pages = vec![
        vec![
            ln(72.0, 700.0, 20.0, F::Bold, "Invented Title"),
            body(670.0, "by Invented Writer"),
            body(650.0, "Summary: A made up summary of the invented story."),
            body(630.0, "Rating: General"),
            body(610.0, link),
        ],
        vec![
            body(700.0, "The story proper begins on this page with a longer invented paragraph that has more than forty words in it, so that the title page ends here and the rest is treated as story text for the reader to enjoy at a steady pace while the chapter goes on and on."),
        ],
    ];
    let out = to_epub(&make(&pages, &[]), &facts("Invented Title", None)).expect("converts");
    let book = Epub::open(&out).expect("opens");
    assert_eq!(book.metadata.source_url.as_deref(), Some(link));
    assert!(book.metadata.authors.iter().any(|a| a == "Invented Writer"));
    let story = all_text(&out);
    assert!(
        !story.contains("Rating: General"),
        "facts leaked into the story"
    );
    assert!(story.contains("The story proper begins"));
}

#[test]
fn contents_page_is_not_chapters() {
    let pages = vec![
        vec![
            ln(72.0, 700.0, 12.0, F::Bold, "Contents"),
            body(670.0, "Chapter One ........ 2"),
            body(650.0, "Chapter Two ........ 3"),
            body(630.0, "Chapter Three ........ 4"),
            body(610.0, "Chapter Four ........ 5"),
        ],
        vec![
            ln(72.0, 700.0, 16.0, F::Bold, "Chapter One"),
            body(670.0, "Invented text on the first real page."),
        ],
    ];
    let out = to_epub(&make(&pages, &[]), &facts("Invented Story", None)).expect("converts");
    let story = story_chapters(&out);
    assert_eq!(story.len(), 1, "only the real chapter");
    assert!(story[0].contains("Invented text on the first real page."));
    assert!(!all_text(&out).contains("Chapter Three ........"));
}

#[test]
fn a_title_page_in_plain_text_is_not_a_chapter() {
    let link = "https://www.fanfiction.net/s/5559999/1/The-Lost-Ledger";
    let pdf = make(
        &[
            vec![
                body(760.0, "The Lost Ledger"),
                body(740.0, "by Ila Brandt"),
                body(720.0, link),
            ],
            vec![
                ln(72.0, 760.0, 18.0, F::Bold, "Chapter 1"),
                body(720.0, "Mara counted the boats from the harbour wall."),
            ],
            vec![
                ln(72.0, 760.0, 18.0, F::Bold, "Chapter 2"),
                body(
                    720.0,
                    "By noon the rain had stopped and the boats were gone.",
                ),
            ],
        ],
        &[],
    );
    let epub = to_epub(&pdf, &facts("The Lost Ledger", Some(link))).unwrap();
    assert_eq!(story_chapters(&epub).len(), 2);
    assert!(all_text(&epub).contains("By noon the rain had stopped"));
}

/// A page of a printed text file, with its running head and page number. An empty text is
/// an empty line.
fn printed(number: &'static str, lines: &[&'static str]) -> Vec<Ln> {
    let mut out = vec![ln(
        200.0,
        709.0,
        9.0,
        F::Regular,
        "Harbour - Pell - Tide.txt",
    )];
    for (i, text) in lines.iter().enumerate() {
        if !text.is_empty() {
            out.push(ln(56.0, 696.0 - 13.0 * i as f64, 9.0, F::Regular, text));
        }
    }
    let foot = 696.0 - 13.0 * lines.len() as f64;
    out.push(ln(290.0, foot, 9.0, F::Regular, number));
    out
}

#[test]
fn a_printed_text_file_has_its_numbered_chapters() {
    const LONG: &str = "The boats went out before the light came up over the wall and the men";
    let pages = [
        printed(
            "Page 1",
            &[
                "The Tide",
                "",
                "by Pell",
                "",
                "",
                "1. Low Water",
                "",
                "**Chapter 1**",
                "",
                "Low Water",
                "",
                LONG,
                "were quiet.",
                "",
                "She made a list:",
                "",
                "1. rope",
                "2. oil",
                "3. bread",
                "",
                LONG,
                LONG,
                LONG,
                LONG,
            ],
        ),
        printed(
            "Page 2",
            &[
                "part of it was hers.",
                "",
                "By noon they had all come back to the harbour and then to the",
                "warm kitchen.",
                "",
                "**",
                "",
                "* * *",
                "",
                "A word from Pell:**",
                "",
                "**This one was hard to write. Tell me if you liked the",
                "chapter. I hope you did! **",
                "",
                "**~Pell*****",
                "",
                "",
                "2. Slack Water",
                "",
                LONG,
                LONG,
                LONG,
                LONG,
                "",
                "_Not again._",
            ],
        ),
        printed(
            "Page 3",
            &[
                "",
                LONG,
                LONG,
                LONG,
                LONG,
                LONG,
                LONG,
                "",
                "",
                "3. High Water",
                "",
                LONG,
                "were quiet.",
                "",
                "End file.",
            ],
        ),
    ];
    let book = to_epub(&make(&pages, &[]), &facts("The Tide", None)).expect("converts");
    let found = story_chapters(&book);
    let heads: Vec<&str> = found
        .iter()
        .filter_map(|c| c.split("<h2>").nth(1)?.split("</h2>").next())
        .collect();
    assert_eq!(heads, ["Low Water", "Slack Water", "High Water"]);
    let text = found.join("\n");
    for gone in [
        "Tide.txt",
        "Page 2",
        "**",
        "End file",
        "Chapter 1",
        "_Not",
        "by Pell",
    ] {
        assert!(!text.contains(gone), "{gone} is left in: {text}");
    }
    for there in [
        "the men part of it was hers.</p>",
        "then to the warm kitchen.</p>",
        "<p><strong>A word from Pell:</strong></p>",
        "liked the chapter. I hope you did!</strong></p>",
        "<p><strong>~Pell</strong></p>",
    ] {
        assert!(
            found[0].contains(there),
            "{there} is missing in: {}",
            found[0]
        );
    }
    assert!(found[1].contains("<em>Not again.</em>"));
}
