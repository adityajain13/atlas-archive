//! Opens an EPUB: container, package document (metadata, manifest, spine) and
//! the navigation documents.

use crate::markup::{self, attr, normalize_text, percent_decode};
use crate::Error;
use std::io::{Cursor, Read};

/// Total uncompressed size allowed for one book.
pub const MAX_UNCOMPRESSED: u64 = 200 * 1024 * 1024;
/// Number of zip entries allowed in one book.
pub const MAX_ENTRIES: usize = 20_000;

const XHTML_TYPES: &[&str] = &["application/xhtml+xml", "text/html"];
const NCX_TYPE: &str = "application/x-dtbncx+xml";

/// One file inside the zip, kept in its original order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub data: Vec<u8>,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Metadata {
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub source_url: Option<String>,
    pub language: Option<String>,
    /// OPF dc:description, used when a details page has no summary.
    pub description: Option<String>,
    /// OPF dc:subject values, used when a details page has no tags.
    pub subjects: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestItem {
    pub id: String,
    /// Zip path, already resolved against the package folder.
    pub path: String,
    pub media_type: String,
    pub properties: String,
}

/// A spine entry that is a readable XHTML document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    /// Position among the chapters (spine order, XHTML only).
    pub index: usize,
    pub id: String,
    pub path: String,
}

#[derive(Debug, Clone)]
pub struct Epub {
    pub entries: Vec<Entry>,
    pub opf_path: String,
    pub metadata: Metadata,
    pub manifest: Vec<ManifestItem>,
    /// Every spine itemref idref, in order (including non-XHTML items).
    pub spine_ids: Vec<String>,
    pub chapters: Vec<Chapter>,
    pub nav_path: Option<String>,
    pub ncx_path: Option<String>,
}

impl Epub {
    pub fn open(bytes: &[u8]) -> Result<Epub, Error> {
        let entries = read_entries(bytes)?;
        let container = find(&entries, "META-INF/container.xml")
            .ok_or_else(|| Error::Malformed("missing META-INF/container.xml".into()))?;
        let container_xml = as_text(&container.data, "container.xml")?;
        let opf_path = find_elements_first(&container_xml, "rootfile")
            .and_then(|a| attr(&a, "full-path").map(str::to_string))
            .ok_or_else(|| Error::Malformed("container.xml names no rootfile".into()))?;
        let opf_path = safe_path(&percent_decode(&opf_path))?;
        let opf_entry = find(&entries, &opf_path)
            .ok_or_else(|| Error::Malformed(format!("package document {opf_path} is missing")))?;
        let opf = as_text(&opf_entry.data, "package document")?;
        let base = folder_of(&opf_path);

        let metadata = read_metadata(&opf);
        let manifest = read_manifest(&opf, &base)?;
        let spine_ids: Vec<String> = markup::find_elements(&opf, "itemref")
            .iter()
            .filter_map(|e| attr(&e.attrs, "idref").map(str::to_string))
            .collect();
        let spine_toc = markup::find_elements(&opf, "spine")
            .first()
            .and_then(|e| attr(&e.attrs, "toc").map(str::to_string));

        let mut chapters = Vec::new();
        for id in &spine_ids {
            let Some(item) = manifest.iter().find(|m| &m.id == id) else {
                continue;
            };
            if XHTML_TYPES.contains(&item.media_type.as_str()) {
                chapters.push(Chapter {
                    index: chapters.len(),
                    id: id.clone(),
                    path: item.path.clone(),
                });
            }
        }
        let nav_path = manifest
            .iter()
            .find(|m| has_nav_property(&m.properties))
            .map(|m| m.path.clone());
        let ncx_path = manifest
            .iter()
            .find(|m| m.media_type == NCX_TYPE || Some(&m.id) == spine_toc.as_ref())
            .map(|m| m.path.clone());

        Ok(Epub {
            entries,
            opf_path,
            metadata,
            manifest,
            spine_ids,
            chapters,
            nav_path,
            ncx_path,
        })
    }

    pub fn entry(&self, name: &str) -> Option<&Entry> {
        find(&self.entries, name)
    }
}

fn has_nav_property(props: &str) -> bool {
    props.split_whitespace().any(|p| p == "nav")
}

fn find<'a>(entries: &'a [Entry], name: &str) -> Option<&'a Entry> {
    entries.iter().find(|e| e.name == name)
}

fn as_text(data: &[u8], what: &str) -> Result<String, Error> {
    String::from_utf8(data.to_vec()).map_err(|_| Error::Malformed(format!("{what} is not UTF-8")))
}

fn find_elements_first(xml: &str, name: &str) -> Option<Vec<(String, String)>> {
    markup::find_elements(xml, name)
        .into_iter()
        .next()
        .map(|e| e.attrs)
}

/// Directory part of a zip path, with a trailing slash when non-empty.
pub fn folder_of(path: &str) -> String {
    match path.rfind('/') {
        Some(i) => path[..=i].to_string(),
        None => String::new(),
    }
}

/// Rejects names that are absolute or contain `..` or backslashes.
pub fn safe_path(name: &str) -> Result<String, Error> {
    if name.starts_with('/') || name.contains('\\') {
        return Err(Error::Malformed(format!("unsafe entry name {name:?}")));
    }
    if name.split('/').any(|c| c == "..") {
        return Err(Error::Malformed(format!(
            "entry name escapes the book: {name:?}"
        )));
    }
    Ok(name.to_string())
}

/// Resolves an href against the folder of the document that contains it.
pub fn resolve_href(base: &str, href: &str) -> Result<String, Error> {
    let no_fragment = href.split(['#', '?']).next().unwrap_or("");
    let decoded = percent_decode(no_fragment);
    let joined = if decoded.starts_with('/') {
        decoded.trim_start_matches('/').to_string()
    } else {
        format!("{base}{decoded}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for comp in joined.split('/') {
        match comp {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(Error::Malformed(format!("href escapes the book: {href:?}")));
                }
            }
            other => parts.push(other),
        }
    }
    Ok(parts.join("/"))
}

fn read_entries(bytes: &[u8]) -> Result<Vec<Entry>, Error> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| Error::Malformed(format!("not a zip file: {e}")))?;
    if archive.len() > MAX_ENTRIES {
        return Err(Error::Limit(format!(
            "{} entries (limit {MAX_ENTRIES})",
            archive.len()
        )));
    }
    let mut declared: u64 = 0;
    for i in 0..archive.len() {
        let f = archive.by_index(i)?;
        declared = declared.saturating_add(f.size());
    }
    if declared > MAX_UNCOMPRESSED {
        return Err(Error::Limit(format!(
            "{declared} bytes uncompressed (limit {MAX_UNCOMPRESSED})"
        )));
    }
    let mut budget = MAX_UNCOMPRESSED;
    let mut out = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let mut f = archive.by_index(i)?;
        let name = safe_path(f.name())?;
        let is_dir = f.is_dir();
        let mut data = Vec::new();
        if !is_dir {
            // Read at most one byte past the remaining budget, so a zip bomb stops early.
            (&mut f)
                .take(budget.saturating_add(1))
                .read_to_end(&mut data)?;
            let used = data.len() as u64;
            if used > budget {
                return Err(Error::Limit("uncompressed size exceeds the limit".into()));
            }
            budget -= used;
        }
        out.push(Entry { name, data, is_dir });
    }
    Ok(out)
}

fn read_metadata(opf: &str) -> Metadata {
    let first = |name: &str| {
        markup::find_elements(opf, name)
            .first()
            .map(|e| normalize_text(&opf[e.inner_start..e.inner_end]))
            .filter(|t| !t.is_empty())
    };
    let authors = markup::find_elements(opf, "dc:creator")
        .iter()
        .map(|e| normalize_text(&opf[e.inner_start..e.inner_end]))
        .filter(|t| !t.is_empty())
        .collect();
    let subjects = markup::find_elements(opf, "dc:subject")
        .iter()
        .map(|e| normalize_text(&opf[e.inner_start..e.inner_end]))
        .filter(|t| !t.is_empty())
        .collect();
    Metadata {
        title: first("dc:title"),
        authors,
        source_url: first("dc:source"),
        language: first("dc:language"),
        description: first("dc:description"),
        subjects,
    }
}

fn read_manifest(opf: &str, base: &str) -> Result<Vec<ManifestItem>, Error> {
    let mut out = Vec::new();
    for e in markup::find_elements(opf, "item") {
        let id = attr(&e.attrs, "id").unwrap_or("").to_string();
        let href = attr(&e.attrs, "href").unwrap_or("");
        if id.is_empty() || href.is_empty() {
            continue;
        }
        let path = resolve_href(base, href)?;
        out.push(ManifestItem {
            id,
            path,
            media_type: attr(&e.attrs, "media-type").unwrap_or("").to_string(),
            properties: attr(&e.attrs, "properties").unwrap_or("").to_string(),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_and_encoded_hrefs() {
        assert_eq!(
            resolve_href("OEBPS/", "text/ch%201.xhtml#x").unwrap(),
            "OEBPS/text/ch 1.xhtml"
        );
        assert_eq!(
            resolve_href("OEBPS/text/", "../nav.xhtml").unwrap(),
            "OEBPS/nav.xhtml"
        );
        assert!(resolve_href("", "../../x").is_err());
    }

    #[test]
    fn rejects_unsafe_names() {
        assert!(safe_path("../evil").is_err());
        assert!(safe_path("/abs").is_err());
        assert!(safe_path("OEBPS/ok.xhtml").is_ok());
    }

    #[test]
    fn folder_of_keeps_trailing_slash() {
        assert_eq!(folder_of("OEBPS/content.opf"), "OEBPS/");
        assert_eq!(folder_of("content.opf"), "");
    }
}
