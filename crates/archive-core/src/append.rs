//! Adds chapters to the end of a story in an EPUB. Only the package document, the
//! navigation files and the new chapter files change; every other entry is copied
//! as it was, so a clean run after an append gives the old chapters exactly as before.

use crate::epub::{folder_of, Entry, Epub};
use crate::markup::{self, attr};
use crate::write::write_zip;
use crate::Error;

const XHTML_TYPE: &str = "application/xhtml+xml";

/// Adds one chapter document per `(title, body)` after the last story chapter. `body` is
/// the chapter's XHTML content without the page wrapper. Returns the new EPUB bytes.
pub fn append_chapters(epub: &[u8], chapters: &[(String, String)]) -> Result<Vec<u8>, Error> {
    let book = Epub::open(epub)?;
    if chapters.is_empty() {
        return Ok(epub.to_vec());
    }
    // The story's last chapter. Details pages are not story chapters, so the new chapters
    // go before any trailing details page as well as after the story.
    let anchor = book
        .chapters
        .iter()
        .rev()
        .find(|c| !is_details_doc(&c.id, &c.path))
        .or_else(|| book.chapters.last())
        .ok_or_else(|| Error::Malformed("the book has no chapter to add after".into()))?
        .clone();

    let opf_bytes = entry_data(&book, &book.opf_path)?;
    let opf = text(&opf_bytes, "package document")?;
    let base = folder_of(&book.opf_path);

    // Names that are not used yet, for the new files and their manifest ids.
    let mut ids: Vec<String> = book.manifest.iter().map(|m| m.id.clone()).collect();
    let mut names: Vec<String> = book.entries.iter().map(|e| e.name.clone()).collect();
    let mut new_docs: Vec<(String, String, String)> = Vec::new(); // (id, href, title)
    let mut k = 1;
    for (title, _) in chapters {
        let (id, href) = loop {
            let id = format!("appended-{k}");
            let href = format!("appended-{k}.xhtml");
            k += 1;
            if !ids.contains(&id) && !names.contains(&format!("{base}{href}")) {
                break (id, href);
            }
        };
        ids.push(id.clone());
        names.push(format!("{base}{href}"));
        new_docs.push((id, href, title.clone()));
    }

    // Package document: manifest items before </manifest>, itemrefs right after the anchor.
    let mut inserts: Vec<(usize, String)> = Vec::new();
    let manifest_end = markup::find_elements(&opf, "manifest")
        .first()
        .map(|m| m.inner_end)
        .ok_or_else(|| Error::Malformed("package document has no manifest".into()))?;
    let spine = markup::find_elements(&opf, "itemref");
    let anchor_end = spine
        .iter()
        .find(|e| attr(&e.attrs, "idref") == Some(anchor.id.as_str()))
        .map(|e| e.end)
        .ok_or_else(|| Error::Malformed("the last chapter is not in the spine".into()))?;
    let mut manifest_text = String::new();
    let mut spine_text = String::new();
    for (id, href, _) in &new_docs {
        manifest_text.push_str(&format!(
            "<item id=\"{id}\" href=\"{href}\" media-type=\"{XHTML_TYPE}\"/>"
        ));
        spine_text.push_str(&format!("<itemref idref=\"{id}\"/>"));
    }
    inserts.push((manifest_end, manifest_text));
    inserts.push((anchor_end, spine_text));
    let opf_new = apply_inserts(&opf, inserts);

    // Navigation document and NCX: one entry per new chapter, added at the end of the list.
    let nav_new = match &book.nav_path {
        Some(path) => {
            let data = entry_data(&book, path)?;
            let src = text(&data, "navigation document")?;
            let items: String = new_docs
                .iter()
                .map(|(_, href, title)| {
                    format!(
                        "<li><a href=\"{}\">{}</a></li>",
                        relative(&folder_of(path), &base, href),
                        escape(title)
                    )
                })
                .collect();
            Some((path.clone(), insert_before_first(&src, "</ol>", &items)))
        }
        None => None,
    };
    let ncx_new = match &book.ncx_path {
        Some(path) => {
            let data = entry_data(&book, path)?;
            let src = text(&data, "NCX")?;
            // playOrder is left off the new points, so the points already there keep their bytes.
            let points: String = new_docs
                .iter()
                .enumerate()
                .map(|(i, (id, href, title))| {
                    format!(
                        "<navPoint id=\"{id}-np{}\"><navLabel><text>{}</text></navLabel><content src=\"{}\"/></navPoint>",
                        i + 1,
                        escape(title),
                        relative(&folder_of(path), &base, href)
                    )
                })
                .collect();
            Some((
                path.clone(),
                insert_before_first(&src, "</navMap>", &points),
            ))
        }
        None => None,
    };

    // Entries: the same ones in the same order, with the changed files swapped and the new
    // chapters added at the end.
    let mut out: Vec<Entry> = Vec::with_capacity(book.entries.len() + new_docs.len());
    for e in &book.entries {
        // write_zip writes the mimetype entry first by itself.
        if e.name == "mimetype" {
            continue;
        }
        let data = if e.name == book.opf_path {
            opf_new.clone().into_bytes()
        } else if let Some((_, s)) = nav_new.as_ref().filter(|(p, _)| *p == e.name) {
            s.clone().into_bytes()
        } else if let Some((_, s)) = ncx_new.as_ref().filter(|(p, _)| *p == e.name) {
            s.clone().into_bytes()
        } else {
            e.data.clone()
        };
        out.push(Entry {
            name: e.name.clone(),
            data,
            is_dir: e.is_dir,
        });
    }
    for ((_, href, title), (_, body)) in new_docs.iter().zip(chapters.iter()) {
        out.push(Entry {
            name: format!("{base}{href}"),
            data: chapter_page(title, body).into_bytes(),
            is_dir: false,
        });
    }
    let bytes = write_zip(&out)?;

    // The result must open, and the new chapters must sit right after the old last one.
    let check = Epub::open(&bytes)?;
    let old_count = book.chapters.len();
    if check.chapters.len() != old_count + chapters.len() {
        return Err(Error::Malformed(
            "the chapters added to the book do not read back".into(),
        ));
    }
    let want: Vec<&str> = new_docs.iter().map(|(id, _, _)| id.as_str()).collect();
    let pos = check
        .spine_ids
        .iter()
        .position(|s| s == &anchor.id)
        .ok_or_else(|| Error::Malformed("the last chapter is missing after the add".into()))?;
    let after: Vec<&str> = check.spine_ids[pos + 1..pos + 1 + want.len()]
        .iter()
        .map(String::as_str)
        .collect();
    if after != want {
        return Err(Error::Malformed(
            "the new chapters are not in the right place in the reading order".into(),
        ));
    }
    Ok(bytes)
}

/// True for a page that is not story: the details page, or the cover page the library
/// adds to a clean copy. Neither is a chapter, so chapters are never added after them.
pub fn is_details_doc(id: &str, path: &str) -> bool {
    let id = id.to_ascii_lowercase();
    let path = path.to_ascii_lowercase();
    id.contains("details")
        || id.starts_with("atlas-cover")
        || path.contains("details")
        || path.ends_with("cover.xhtml")
}

fn entry_data(book: &Epub, name: &str) -> Result<Vec<u8>, Error> {
    book.entry(name)
        .map(|e| e.data.clone())
        .ok_or_else(|| Error::Malformed(format!("{name} is missing")))
}

fn text(data: &[u8], what: &str) -> Result<String, Error> {
    String::from_utf8(data.to_vec()).map_err(|_| Error::Malformed(format!("{what} is not UTF-8")))
}

/// Applies insertions given as (byte position, text). Later positions go first so that
/// earlier ones stay valid.
fn apply_inserts(src: &str, mut inserts: Vec<(usize, String)>) -> String {
    inserts.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut out = src.to_string();
    for (pos, s) in inserts {
        out.insert_str(pos, &s);
    }
    out
}

/// Puts `add` before the first `marker`. When there is none, the text is returned as it was.
fn insert_before_first(src: &str, marker: &str, add: &str) -> String {
    match src.find(marker) {
        Some(pos) => {
            let mut out = src.to_string();
            out.insert_str(pos, add);
            out
        }
        None => src.to_string(),
    }
}

/// A path to `href` (inside the package folder `base`) as seen from the folder `from`.
fn relative(from: &str, base: &str, href: &str) -> String {
    if from == base {
        return href.to_string();
    }
    let up = from.split('/').filter(|s| !s.is_empty()).count();
    format!("{}{}{}", "../".repeat(up), base, href)
}

fn chapter_page(title: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"en\"><head><meta charset=\"utf-8\"/><title>{t}</title></head><body><h2>{t}</h2>{body}</body></html>",
        t = escape(title)
    )
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_follow_the_nav_folder() {
        assert_eq!(relative("OEBPS/", "OEBPS/", "a.xhtml"), "a.xhtml");
        assert_eq!(relative("", "OEBPS/", "a.xhtml"), "OEBPS/a.xhtml");
        assert_eq!(relative("text/", "OEBPS/", "a.xhtml"), "../OEBPS/a.xhtml");
        assert_eq!(relative("a/b/", "OEBPS/", "a.xhtml"), "../../OEBPS/a.xhtml");
    }

    #[test]
    fn details_and_cover_pages_are_not_story() {
        assert!(is_details_doc("details", "details.xhtml"));
        assert!(is_details_doc("atlas-cover-page", "atlas/cover.xhtml"));
        assert!(!is_details_doc("chapter-1", "chapter-1.xhtml"));
    }

    #[test]
    fn titles_are_escaped() {
        assert_eq!(escape("Ann & <Bo>"), "Ann &amp; &lt;Bo&gt;");
    }
}
