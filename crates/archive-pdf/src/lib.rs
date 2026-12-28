//! Finds the story link and a title in a PDF that an old fic site printed. Old prints
//! keep the story's address on the first page, as a link or as plain text. This
//! reads the bytes only: no network, no Tauri.

mod book;
mod layout;
mod outline;
mod plain;
mod text;

use archive_fetch::{find_links, parse_link};
use lopdf::{Document, Object, ObjectId};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Largest file read. A bigger PDF is refused before any parsing.
pub const MAX_INPUT_BYTES: usize = 300 * 1024 * 1024;
/// Longest title taken from the text of page 1.
const TITLE_MAX_CHARS: usize = 200;

/// What a PDF gives for the library. Each part is `None` when the file does not hold it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PdfFacts {
    /// A link that `archive_fetch::parse_link` accepts, as it was written in the file.
    pub link: Option<String>,
    pub title: Option<String>,
}

/// Why a PDF could not be read. Each message is a plain sentence.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PdfError {
    #[error("This file is not a PDF.")]
    NotPdf,
    #[error("This PDF has a password, so it cannot be read.")]
    Encrypted,
    #[error("This PDF is larger than 300 MB, so it was not read.")]
    TooLarge,
    #[error("This PDF could not be read. It may be damaged or cut short.")]
    Damaged,
    #[error("This PDF has no text to read. It may be a scan.")]
    NoText,
}

/// Reads a PDF and looks for the story's link and title.
///
/// The link is looked for in this order: link annotations, then the text, then the
/// document info. Pages 1 to 3 come first, then the last page. Text is read under
/// `catch_unwind`, because text extraction can panic on odd fonts.
pub fn find_link(bytes: &[u8]) -> Result<PdfFacts, PdfError> {
    let doc = load(bytes)?;

    let pages = doc.get_pages();
    let mut order: Vec<u32> = (1..=3).filter(|n| pages.contains_key(n)).collect();
    if let Some(last) = pages.keys().next_back() {
        if !order.contains(last) {
            order.push(*last);
        }
    }

    // Text is read once for the pages that are looked at. Page 1 also gives the title.
    let texts: Vec<(u32, String)> = order.iter().map(|n| (*n, page_text(&doc, *n))).collect();

    let mut link = None;
    for n in &order {
        if let Some(page) = pages.get(n) {
            link = page_uris(&doc, *page)
                .into_iter()
                .find(|uri| parse_link(uri).is_ok());
            if link.is_some() {
                break;
            }
        }
    }
    if link.is_none() {
        link = texts.iter().find_map(|(_, text)| text_link(text));
    }
    if link.is_none() {
        link = info_link(&doc);
    }

    let first_page = texts.iter().find(|(n, _)| *n == 1).map(|(_, text)| text);
    let info = info_title(&doc);
    let file = info.as_deref().and_then(plain::file_title);
    let title = match (info, file) {
        // The name of a printed file says less than a title over the author's name.
        (Some(_), Some(file)) => plain::title_over_byline(&first_lines(&doc)).or(Some(file)),
        (Some(info), None) => Some(info),
        (None, _) => first_page.and_then(|t| first_line(t)),
    };

    Ok(PdfFacts { link, title })
}

/// Checks the size and header, then parses the file. A parser panic counts as damage.
fn load(bytes: &[u8]) -> Result<Document, PdfError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(PdfError::TooLarge);
    }
    if !has_pdf_header(bytes) {
        return Err(PdfError::NotPdf);
    }
    let loaded = catch_unwind(|| Document::load_mem(bytes))
        .unwrap_or_else(|_| Err(lopdf::Error::Unimplemented("parser panicked")));
    let doc = match loaded {
        Ok(doc) => doc,
        Err(lopdf::Error::InvalidPassword) | Err(lopdf::Error::Decryption(_)) => {
            return Err(PdfError::Encrypted)
        }
        Err(_) => return Err(PdfError::Damaged),
    };
    if doc.is_encrypted() {
        return Err(PdfError::Encrypted);
    }
    Ok(doc)
}

/// Writes the PDF's story as a clean EPUB: chapters from the outline or from headings,
/// running heads and page numbers dropped, paragraphs rebuilt, and the title page read as
/// metadata. A PDF with no text (a scan) is refused. Never panics.
pub fn to_epub(bytes: &[u8], facts: &PdfFacts) -> Result<Vec<u8>, PdfError> {
    let doc = load(bytes)?;
    match catch_unwind(AssertUnwindSafe(|| convert(&doc, facts))) {
        Ok(result) => result,
        Err(_) => Err(PdfError::Damaged),
    }
}

fn convert(doc: &Document, facts: &PdfFacts) -> Result<Vec<u8>, PdfError> {
    let pages = text::pages_text(doc);
    if pages.iter().all(|p| p.glyphs.is_empty()) {
        return Err(PdfError::NoText);
    }
    let lines = layout::drop_furniture(layout::build_lines(&pages), &pages);
    let contents = layout::contents_pages(&lines);
    let paras = layout::paragraphs(&lines);
    let outline = outline::read(doc);
    let fallback = facts.title.clone().unwrap_or_else(|| "Story".into());
    let structured = layout::structure(paras, &outline, &contents, &fallback);
    book::write(&structured, facts)
}

fn has_pdf_header(bytes: &[u8]) -> bool {
    // Some files put junk before the header. The spec allows the header in the first 1024 bytes.
    let head = &bytes[..bytes.len().min(1024)];
    head.windows(5).any(|w| w == b"%PDF-")
}

/// Text of one page, or "" when it cannot be read.
fn page_text(doc: &Document, page: u32) -> String {
    let result = catch_unwind(AssertUnwindSafe(|| doc.extract_text(&[page])));
    match result {
        Ok(Ok(text)) => text,
        _ => String::new(),
    }
}

/// The lines of page 1 as the converter reads them. It knows fonts that the quick text
/// reading does not.
fn first_lines(doc: &Document) -> String {
    let pages = catch_unwind(AssertUnwindSafe(|| text::pages_text(doc))).unwrap_or_default();
    layout::build_lines(pages.get(..1).unwrap_or_default())
        .iter()
        .map(|l| l.text() + "\n")
        .collect()
}

/// Follows a reference to the object it names. A direct object is returned as it is.
fn deref<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a Object> {
    match obj {
        Object::Reference(id) => doc.get_object(*id).ok(),
        other => Some(other),
    }
}

/// Every URI action on the page's link annotations, in file order.
fn page_uris(doc: &Document, page: ObjectId) -> Vec<String> {
    let Ok(dict) = doc.get_dictionary(page) else {
        return Vec::new();
    };
    let annots = dict
        .get(b"Annots")
        .ok()
        .and_then(|o| deref(doc, o))
        .and_then(|o| o.as_array().ok());
    let Some(annots) = annots else {
        return Vec::new();
    };
    annots
        .iter()
        .filter_map(|a| deref(doc, a))
        .filter_map(|a| a.as_dict().ok())
        .filter_map(|annot| annot.get(b"A").ok())
        .filter_map(|a| deref(doc, a))
        .filter_map(|a| a.as_dict().ok())
        .filter_map(|action| action.get(b"URI").ok())
        .filter_map(|uri| deref(doc, uri))
        .filter_map(|uri| uri.as_str().ok())
        .map(decode_pdf_string)
        .map(|s| s.trim().to_string())
        .collect()
}

/// The first link in plain text. Links split by a line end are joined only when the
/// text has no whole link, or when the joined number extends the one already found.
fn text_link(text: &str) -> Option<String> {
    let raw = find_links(text).into_iter().next();
    let joined_lines = find_links(&join_url_breaks(text, false)).into_iter().next();
    if let (Some((r, _)), Some((j, j_text))) = (&raw, &joined_lines) {
        // A line end can cut a number in two: "s/123" then "45/1/". The joined number
        // is taken only when it starts with the raw one, so unrelated digits are not
        // joined to make a longer number.
        if j.site == r.site && j.number.len() > r.number.len() && j.number.starts_with(&r.number) {
            return Some(j_text.clone());
        }
    }
    if let Some((_, candidate)) = raw {
        return Some(candidate);
    }
    find_links(&join_url_breaks(text, true))
        .into_iter()
        .next()
        .map(|(_, candidate)| candidate)
}

/// Joins a fic address that a space or a line end split. A piece joins the one before
/// it when that one is the start of an address and the next piece goes on with an
/// address character. With `across_spaces` false, only a line end joins.
fn join_url_breaks(text: &str, across_spaces: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut open = false;
    let mut prev_end = 0;
    for piece in text.split_whitespace() {
        let start = piece.as_ptr() as usize - text.as_ptr() as usize;
        let sep = &text[prev_end..start];
        prev_end = start + piece.len();
        let line_end = sep.contains(['\n', '\r']);
        if out.is_empty() {
            // First piece: nothing before it.
        } else if open && piece.starts_with(is_url_char) && (across_spaces || line_end) {
            // Joined: no separator.
        } else {
            out.push(if line_end { '\n' } else { ' ' });
        }
        out.push_str(piece);
        let lower = piece.to_ascii_lowercase();
        open = (lower.contains("fanfiction.net/") || lower.contains("archiveofourown.org/"))
            && piece.ends_with(is_url_char);
    }
    out
}

fn is_url_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "/._-?=&%~#+:".contains(c)
}

/// A link in the document info (Title, Subject, Keywords, Creator, Producer), in that order.
fn info_link(doc: &Document) -> Option<String> {
    let info = info_dict(doc)?;
    for key in [
        &b"Title"[..],
        b"Subject",
        b"Keywords",
        b"Creator",
        b"Producer",
    ] {
        let text = info
            .get(key)
            .ok()
            .and_then(|o| deref(doc, o))
            .and_then(|o| o.as_str().ok())
            .map(decode_pdf_string);
        if let Some((_, candidate)) = text
            .as_deref()
            .and_then(|t| find_links(t).into_iter().next())
        {
            return Some(candidate);
        }
    }
    None
}

/// The info Title, when it is a title and not a file path.
fn info_title(doc: &Document) -> Option<String> {
    let info = info_dict(doc)?;
    let raw = info
        .get(b"Title")
        .ok()
        .and_then(|o| deref(doc, o))
        .and_then(|o| o.as_str().ok())?;
    let title = decode_pdf_string(raw).trim().to_string();
    if title.is_empty() || looks_like_path(&title) {
        None
    } else {
        Some(title)
    }
}

fn info_dict(doc: &Document) -> Option<&lopdf::Dictionary> {
    let info = doc.trailer.get(b"Info").ok()?;
    let obj = deref(doc, info)?;
    obj.as_dict().ok()
}

/// A title that is really a file name or a folder: a drive, a backslash, a leading
/// slash, a file: address or a file name with a slash and no space.
fn looks_like_path(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    let drive = title
        .get(0..1)
        .is_some_and(|c| c.chars().all(|c| c.is_ascii_alphabetic()))
        && title.get(1..3) == Some(":\\");
    title.contains('\\')
        || title.starts_with('/')
        || drive
        || lower.starts_with("file:")
        || (title.contains('/') && !title.contains(' '))
        || lower.ends_with(".pdf")
}

/// First non-empty line of text, cut to 200 characters.
fn first_line(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.chars().take(TITLE_MAX_CHARS).collect())
}

/// PDF text strings are UTF-16BE with a byte order mark, or bytes that are mostly UTF-8.
pub(crate) fn decode_pdf_string(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).into_owned()
}
