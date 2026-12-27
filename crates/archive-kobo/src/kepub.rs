//! Turns a clean EPUB into a KEPUB. Kobo's own reader is faster on a KEPUB, because
//! each sentence sits in a `koboSpan` with a position id. The visible text does not change.

use crate::{Error, Result};
use archive_core::epub::{Entry, Epub};
use archive_core::write::{well_formed, write_zip};
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use std::collections::HashSet;

/// Elements whose text is not reading text. Their content is copied as it is.
const SKIP: &[&[u8]] = &[b"script", b"style", b"pre", b"svg", b"math"];

/// Elements that start a new paragraph for the position ids.
const BLOCKS: &[&[u8]] = &[
    b"p",
    b"div",
    b"h1",
    b"h2",
    b"h3",
    b"h4",
    b"h5",
    b"h6",
    b"li",
    b"blockquote",
    b"section",
    b"article",
    b"aside",
    b"header",
    b"footer",
    b"nav",
    b"ul",
    b"ol",
    b"table",
    b"tr",
    b"dd",
    b"dt",
    b"figure",
    b"figcaption",
];

/// Closing quotes and brackets that may follow a sentence end.
const CLOSERS: &str = "\"'\u{201D}\u{2019})]}\u{BB}";

/// Converts a clean EPUB to a KEPUB. The same input gives the same bytes.
pub fn to_kepub(epub: &[u8]) -> Result<Vec<u8>> {
    let book = Epub::open(epub).map_err(|e| Error::Book(e.to_string()))?;
    let chapters: HashSet<&str> = book.chapters.iter().map(|c| c.path.as_str()).collect();
    let mut entries = Vec::with_capacity(book.entries.len());
    for entry in &book.entries {
        // write_zip writes mimetype first itself, so a copy here would be a second one.
        if entry.name == "mimetype" {
            continue;
        }
        if !entry.is_dir && chapters.contains(entry.name.as_str()) {
            let data = wrap_document(&entry.data, &entry.name)?;
            entries.push(Entry {
                name: entry.name.clone(),
                data,
                is_dir: false,
            });
        } else {
            entries.push(entry.clone());
        }
    }
    write_zip(&entries).map_err(|e| Error::Book(e.to_string()))
}

/// Wraps one chapter. A chapter with no reading text is returned as it was, so a cover
/// page that holds only an image stays as it is.
fn wrap_document(data: &[u8], name: &str) -> Result<Vec<u8>> {
    let xml =
        std::str::from_utf8(data).map_err(|_| Error::Book(format!("{name} is not UTF-8 text")))?;
    let (out, text_spans) = wrap_xhtml(xml).map_err(|e| Error::Book(format!("{name}: {e}")))?;
    if text_spans == 0 {
        return Ok(data.to_vec());
    }
    // A broken result is refused, so a book is never written with bad markup.
    if !well_formed(&out) {
        return Err(Error::Book(format!(
            "{name} could not be wrapped and stay well formed"
        )));
    }
    Ok(out.into_bytes())
}

/// Rewrites one XHTML document. Returns the new text and the number of text spans added.
/// Image spans are not counted, so a page that holds only an image is left alone.
fn wrap_xhtml(xml: &str) -> std::result::Result<(String, usize), String> {
    let mut reader = Reader::from_str(xml);
    let mut writer = Writer::new(Vec::new());
    let mut in_body = false;
    // Nesting depth inside a SKIP element. Zero means not inside one.
    let mut skip = 0usize;
    let mut para = 0u32;
    let mut sent = 0u32;
    let mut text_spans = 0usize;

    loop {
        let event = reader.read_event().map_err(|e| e.to_string())?;
        match event {
            Event::Eof => break,
            Event::Start(e) => {
                let name = e.local_name().as_ref().to_vec();
                if name == b"body" && skip == 0 {
                    in_body = true;
                    // The first paragraph is numbered 1 when a block or text starts it.
                    para = 0;
                    sent = 0;
                    put(&mut writer, Event::Start(e))?;
                    put(&mut writer, Event::Start(div("book-columns")))?;
                    put(&mut writer, Event::Start(div("book-inner")))?;
                    continue;
                }
                if skip > 0 {
                    skip += 1;
                } else if in_body && SKIP.contains(&name.as_slice()) {
                    skip = 1;
                } else if in_body && BLOCKS.contains(&name.as_slice()) {
                    para += 1;
                    sent = 0;
                }
                put(&mut writer, Event::Start(e))?;
            }
            Event::End(e) => {
                if skip > 0 {
                    skip -= 1;
                    put(&mut writer, Event::End(e))?;
                } else if in_body && e.local_name().as_ref() == b"body" {
                    put(&mut writer, Event::End(BytesEnd::new("div")))?;
                    put(&mut writer, Event::End(BytesEnd::new("div")))?;
                    in_body = false;
                    put(&mut writer, Event::End(e))?;
                } else {
                    put(&mut writer, Event::End(e))?;
                }
            }
            Event::Empty(e) => {
                // An image gets its own span, so the reader can place a bookmark on it.
                if in_body && skip == 0 && e.local_name().as_ref() == b"img" {
                    para = para.max(1);
                    sent += 1;
                    put(&mut writer, Event::Start(span(para, sent)))?;
                    put(&mut writer, Event::Empty(e))?;
                    put(&mut writer, Event::End(BytesEnd::new("span")))?;
                } else {
                    put(&mut writer, Event::Empty(e))?;
                }
            }
            Event::Text(t) => {
                let text = std::str::from_utf8(&t).map_err(|e| e.to_string())?;
                if in_body && skip == 0 && !text.trim().is_empty() {
                    para = para.max(1);
                    for piece in split_sentences(text) {
                        sent += 1;
                        text_spans += 1;
                        put(&mut writer, Event::Start(span(para, sent)))?;
                        put(&mut writer, Event::Text(BytesText::from_escaped(piece)))?;
                        put(&mut writer, Event::End(BytesEnd::new("span")))?;
                    }
                } else {
                    put(&mut writer, Event::Text(t))?;
                }
            }
            other => put(&mut writer, other)?,
        }
    }

    let out = String::from_utf8(writer.into_inner()).map_err(|e| e.to_string())?;
    Ok((out, text_spans))
}

fn put(writer: &mut Writer<Vec<u8>>, event: Event) -> std::result::Result<(), String> {
    writer.write_event(event).map_err(|e| e.to_string())
}

fn div(id: &str) -> BytesStart<'static> {
    let mut start = BytesStart::new("div");
    start.push_attribute(("id", id));
    start.into_owned()
}

fn span(para: u32, sent: u32) -> BytesStart<'static> {
    let id = format!("kobo.{para}.{sent}");
    let mut start = BytesStart::new("span");
    start.push_attribute(("class", "koboSpan"));
    start.push_attribute(("id", id.as_str()));
    start.into_owned()
}

/// Splits text after a sentence end (. ! ? or :) with any closing quotes or brackets,
/// when white space comes next. The white space stays in the piece before the cut, so
/// joining the pieces gives the text back exactly.
fn split_sentences(text: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i].1;
        if ".!?:".contains(c) {
            let mut j = i + 1;
            while j < chars.len() && CLOSERS.contains(chars[j].1) {
                j += 1;
            }
            if j < chars.len() && chars[j].1.is_whitespace() {
                let mut k = j;
                while k < chars.len() && chars[k].1.is_whitespace() {
                    k += 1;
                }
                let end = if k < chars.len() {
                    chars[k].0
                } else {
                    text.len()
                };
                out.push(&text[start..end]);
                start = end;
                i = k;
                continue;
            }
            i = j;
            continue;
        }
        i += 1;
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_after_sentence_ends_and_keeps_the_space() {
        assert_eq!(
            split_sentences("One. Two! Three?  Four"),
            vec!["One. ", "Two! ", "Three?  ", "Four"]
        );
        assert_eq!(
            split_sentences("Note: \"quoted.\" Then"),
            vec!["Note: ", "\"quoted.\" ", "Then"]
        );
        // No space after the stop, so no cut.
        assert_eq!(split_sentences("a.b c"), vec!["a.b c"]);
        assert!(split_sentences("").is_empty());
    }

    #[test]
    fn wraps_sentences_and_body() {
        let xml = "<html><head><title>T</title></head><body><p>Hi there. Bye.</p></body></html>";
        let (out, n) = wrap_xhtml(xml).expect("wraps");
        assert_eq!(n, 2);
        assert!(out.contains("<div id=\"book-columns\"><div id=\"book-inner\">"));
        assert!(out.contains("<span class=\"koboSpan\" id=\"kobo.1.1\">Hi there. </span>"));
        assert!(out.contains("<span class=\"koboSpan\" id=\"kobo.1.2\">Bye.</span>"));
        assert!(well_formed(&out));
    }

    #[test]
    fn script_and_style_are_not_wrapped() {
        let xml = "<html><body><script>var a = 1. b;</script><p>Real text.</p></body></html>";
        let (out, n) = wrap_xhtml(xml).expect("wraps");
        assert_eq!(n, 1);
        assert!(out.contains("<script>var a = 1. b;</script>"));
    }

    #[test]
    fn images_get_their_own_span() {
        let xml = "<html><body><p><img src=\"a.png\" alt=\"\"/></p></body></html>";
        let (out, text_spans) = wrap_xhtml(xml).expect("wraps");
        // Image spans are not counted as text spans.
        assert_eq!(text_spans, 0);
        assert!(out.contains(
            "<span class=\"koboSpan\" id=\"kobo.1.1\"><img src=\"a.png\" alt=\"\"/></span>"
        ));
    }
}
