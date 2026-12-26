//! Applies cuts to chapter files and package documents, validates every changed
//! document, and writes the new EPUB. Other markup stays byte-identical.

use crate::epub::{folder_of, resolve_href, Entry, Epub};
use crate::markup::{self, attr, tokenize, Token};
use crate::Error;
use quick_xml::events::Event;
use std::collections::HashSet;
use std::io::{Cursor, Write};

/// The edits planned for one chapter.
#[derive(Debug, Clone)]
pub struct ChapterEdit {
    pub index: usize,
    /// Manifest id of the chapter, used to remove it from the package.
    pub id: String,
    pub path: String,
    pub source: String,
    /// Byte ranges to remove from `source`.
    pub ranges: Vec<(usize, usize)>,
    /// Remove the whole chapter from the book.
    pub dropped: bool,
}

/// Result of a rebuild.
#[derive(Debug, Clone)]
pub struct Rebuilt {
    pub bytes: Vec<u8>,
    /// Indexes of chapters whose cuts were not applied because the result would not parse.
    pub unchanged: Vec<usize>,
    pub problems: Vec<String>,
}

/// Removes the given byte ranges. Overlapping and unsorted ranges are merged first.
pub fn apply_ranges(src: &str, ranges: &[(usize, usize)]) -> String {
    let mut sorted: Vec<(usize, usize)> = ranges.iter().copied().filter(|(s, e)| s < e).collect();
    sorted.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in sorted {
        match merged.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    let mut out = String::with_capacity(src.len());
    let mut at = 0usize;
    for (s, e) in merged {
        out.push_str(&src[at..s]);
        at = e;
    }
    out.push_str(&src[at..]);
    out
}

/// True when the document is well formed as XML, or, if it was not to begin
/// with, when its tag structure is no worse than before.
pub fn well_formed(xml: &str) -> bool {
    // quick-xml reports mismatched closing tags, but not elements left open at
    // the end of the input, so depth is tracked here as well.
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut depth: i64 = 0;
    loop {
        match reader.read_event() {
            Ok(Event::Eof) => return depth == 0,
            Ok(Event::Start(_)) => depth += 1,
            Ok(Event::End(_)) => depth -= 1,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
}

/// Tag balance: (mismatched closing tags, elements left open).
pub fn balance(xml: &str) -> (usize, usize) {
    let mut stack: Vec<String> = Vec::new();
    let mut mismatched = 0usize;
    for t in tokenize(xml) {
        match t {
            Token::Start {
                name, self_closing, ..
            } => {
                if !self_closing && !markup::is_void(&name) {
                    stack.push(name);
                }
            }
            Token::End { name, .. } => {
                if stack.last() == Some(&name) {
                    stack.pop();
                } else {
                    mismatched += 1;
                    if let Some(pos) = stack.iter().rposition(|n| *n == name) {
                        stack.truncate(pos);
                    }
                }
            }
            Token::Text { .. } => {}
        }
    }
    (mismatched, stack.len())
}

/// Whether an edited document is acceptable.
pub fn still_valid(before: &str, after: &str) -> bool {
    if well_formed(before) {
        well_formed(after)
    } else {
        balance(before) == balance(after)
    }
}

/// Removes every element of `name` that `pred` selects.
pub fn remove_elements(
    xml: &str,
    name: &str,
    pred: impl Fn(&markup::ElementSpan) -> bool,
) -> String {
    let ranges: Vec<(usize, usize)> = markup::find_elements(xml, name)
        .iter()
        .filter(|e| pred(e))
        .map(|e| (e.start, e.end))
        .collect();
    apply_ranges(xml, &ranges)
}

/// The first `tag` element inside `inner` and its `attribute`, if any.
fn first_ref(inner: &str, tag: &str, attribute: &str) -> Option<String> {
    tokenize(inner).into_iter().find_map(|t| match t {
        Token::Start { name, attrs, .. } if name == tag => {
            attr(&attrs, attribute).map(str::to_string)
        }
        _ => None,
    })
}

/// Rebuilds the EPUB with the planned edits.
pub fn rebuild(book: &Epub, edits: &[ChapterEdit]) -> Result<Rebuilt, Error> {
    let mut problems = Vec::new();
    let mut unchanged = Vec::new();
    let mut replaced: Vec<(String, Vec<u8>)> = Vec::new();
    let mut dropped_paths: Vec<String> = Vec::new();
    let mut dropped_ids: HashSet<String> = HashSet::new();

    for e in edits {
        if e.dropped {
            dropped_paths.push(e.path.clone());
            dropped_ids.insert(e.id.clone());
            continue;
        }
        if e.ranges.is_empty() {
            continue;
        }
        let out = apply_ranges(&e.source, &e.ranges);
        if still_valid(&e.source, &out) {
            replaced.push((e.path.clone(), out.into_bytes()));
        } else {
            unchanged.push(e.index);
            problems.push(format!(
                "chapter {} was left unchanged: the cut would break its markup",
                e.index + 1
            ));
        }
    }

    let mut package_changes: Vec<(String, Vec<u8>)> = Vec::new();
    if !dropped_ids.is_empty() {
        let opf_text = text_of(book, &book.opf_path)?;
        let opf = remove_elements(&opf_text, "item", |e| {
            attr(&e.attrs, "id").is_some_and(|id| dropped_ids.contains(id))
        });
        let opf = remove_elements(&opf, "itemref", |e| {
            attr(&e.attrs, "idref").is_some_and(|id| dropped_ids.contains(id))
        });
        if !still_valid(&opf_text, &opf) {
            return Err(Error::Malformed(
                "could not update the package document after removing a chapter".into(),
            ));
        }
        package_changes.push((book.opf_path.clone(), opf.into_bytes()));

        for (label, path) in [
            ("navigation document", &book.nav_path),
            ("NCX", &book.ncx_path),
        ] {
            let Some(path) = path else { continue };
            let Some(entry) = book.entry(path) else {
                continue;
            };
            let Ok(xml) = String::from_utf8(entry.data.clone()) else {
                continue;
            };
            let base = folder_of(path);
            let is_nav = label == "navigation document";
            let (tag, attribute) = if is_nav {
                ("li", "href")
            } else {
                ("navpoint", "src")
            };
            let ref_tag = if is_nav { "a" } else { "content" };
            let updated = remove_elements(&xml, tag, |e| {
                let inner = &xml[e.inner_start..e.inner_end];
                first_ref(inner, ref_tag, attribute)
                    .and_then(|href| resolve_href(&base, &href).ok())
                    .is_some_and(|resolved| dropped_paths.contains(&resolved))
            });
            if updated != xml && still_valid(&xml, &updated) {
                package_changes.push((path.clone(), updated.into_bytes()));
            } else if updated != xml {
                problems.push(format!(
                    "{label} was left unchanged: the edit would break its markup"
                ));
            }
        }
    }

    let mut entries: Vec<Entry> = Vec::with_capacity(book.entries.len());
    for e in &book.entries {
        if e.name == "mimetype" || dropped_paths.contains(&e.name) {
            continue;
        }
        let mut entry = e.clone();
        if let Some((_, data)) = replaced
            .iter()
            .chain(package_changes.iter())
            .find(|(p, _)| *p == e.name)
        {
            entry.data = data.clone();
        }
        entries.push(entry);
    }
    let bytes = write_zip(&entries)?;
    Ok(Rebuilt {
        bytes,
        unchanged,
        problems,
    })
}

fn text_of(book: &Epub, path: &str) -> Result<String, Error> {
    let entry = book
        .entry(path)
        .ok_or_else(|| Error::Malformed(format!("{path} is missing")))?;
    String::from_utf8(entry.data.clone())
        .map_err(|_| Error::Malformed(format!("{path} is not UTF-8")))
}

/// Writes a zip with `mimetype` first and stored uncompressed. Other entries are deflated.
pub fn write_zip(entries: &[Entry]) -> Result<Vec<u8>, Error> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    w.start_file("mimetype", stored)?;
    w.write_all(b"application/epub+zip")?;
    for e in entries {
        if e.is_dir {
            w.add_directory(e.name.as_str(), deflated)?;
        } else {
            w.start_file(e.name.as_str(), deflated)?;
            w.write_all(&e.data)?;
        }
    }
    Ok(w.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_merged_and_applied() {
        // (0,2) and (1,3) merge to (0,3); the gap between them keeps "d".
        assert_eq!(apply_ranges("abcdefgh", &[(4, 6), (0, 2), (1, 3)]), "dgh");
        assert_eq!(apply_ranges("abcdefgh", &[(2, 4), (3, 6)]), "abgh");
        assert_eq!(apply_ranges("abc", &[]), "abc");
    }

    #[test]
    fn balance_and_well_formed_checks() {
        assert!(well_formed("<p>ok</p>"));
        assert!(!well_formed("<p>broken</i>"));
        assert_eq!(balance("<p>ok</p><br>"), (0, 0));
        assert_eq!(balance("<p>open"), (0, 1));
        assert!(!still_valid("<p>a</p>", "<p>a"));
        assert!(still_valid("<p>a</p><p>b</p>", "<p>b</p>"));
    }

    #[test]
    fn removes_selected_elements() {
        let xml = "<spine><itemref idref=\"a\"/><itemref idref=\"b\"/></spine>";
        let out = remove_elements(xml, "itemref", |e| attr(&e.attrs, "idref") == Some("a"));
        assert_eq!(out, "<spine><itemref idref=\"b\"/></spine>");
    }
}
