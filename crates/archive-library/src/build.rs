//! Turns one original EPUB into what the library stores: the cleaned book, its
//! report, and the metadata. Also writes our cover and facts into a clean EPUB.
//! Pure: no files, no database.

use crate::error::{Error, Result};
use crate::source::{self, Identity};
use crate::types::{FicStatus, Site};
use archive_core::epub::{folder_of, Entry, Epub};
use archive_core::markup::{attr, find_elements, normalize_text};
use archive_core::report::{Category, Outcome, Report};
use archive_core::{Answers, Options};
use std::collections::{BTreeMap, HashSet};

pub const NO_TITLE: &str = "Untitled";
pub const NO_AUTHOR: &str = "Unknown author";

/// Everything read from one original book.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub clean: Vec<u8>,
    pub report: Report,
    pub series: Vec<archive_core::details::SeriesPart>,
    pub identity: Identity,
    pub title: String,
    pub author: String,
    pub fandom_names: Vec<String>,
    pub pairing: Option<String>,
    pub characters: Vec<String>,
    pub tags: Vec<String>,
    pub summary: Option<String>,
    pub rating: Option<String>,
    pub language: Option<String>,
    pub published: Option<String>,
    pub updated: Option<String>,
    pub fic_status: FicStatus,
    pub words: i64,
    pub chapters: i64,
    /// Story words per kept chapter, keyed by the chapter's path in the book.
    pub chapter_words: BTreeMap<String, i64>,
}

/// Cleans the book and reads its facts. Malformed input is an error, never a panic.
pub fn prepare(original: &[u8], options: &Options, answers: &Answers) -> Result<Prepared> {
    let cleaned = archive_core::clean(original, options, answers)?;
    let book = Epub::open(original)?;

    // Identifiers from the package document, after the details page link and dc:source.
    let mut candidates: Vec<String> = Vec::new();
    let details = cleaned
        .report
        .info_pages
        .first()
        .map(|p| p.details.clone())
        .unwrap_or_default();
    if let Some(u) = &details.source_url {
        candidates.push(u.clone());
    }
    if let Some(u) = &cleaned.report.metadata.source_url {
        candidates.push(u.clone());
    }
    if let Some(opf) = book.entry(&book.opf_path) {
        let text = String::from_utf8_lossy(&opf.data).into_owned();
        for el in find_elements(&text, "dc:identifier") {
            candidates.push(normalize_text(&text[el.inner_start..el.inner_end]));
        }
    }
    let identity = source::identity(&candidates);

    let meta = &cleaned.report.metadata;
    let raw_title = meta.title.clone().unwrap_or_default();
    let title = {
        let t = source::tidy_title(&raw_title);
        if t.is_empty() {
            NO_TITLE.to_string()
        } else {
            t
        }
    };
    let author = {
        let joined = meta.authors.join(" and ");
        let a = source::tidy_author(&joined);
        if a.is_empty() {
            NO_AUTHOR.to_string()
        } else {
            a
        }
    };

    let (characters, ffnet_pairing) = if identity.site == Site::Ffnet {
        let mut names = Vec::new();
        let mut pair = None;
        for raw in details.characters.clone().unwrap_or_default() {
            let (n, p) = source::split_ffnet_characters(&raw);
            names.extend(n);
            pair = pair.or(p);
        }
        (names, pair)
    } else {
        (
            details
                .characters
                .clone()
                .unwrap_or_default()
                .iter()
                .map(|c| source::tidy_title(c))
                .filter(|c| !c.is_empty())
                .collect(),
            None,
        )
    };
    let fandom_names = source::fandom_names(&details.fandoms.clone().unwrap_or_default());
    let pairing = source::pairing(
        &details.relationships.clone().unwrap_or_default(),
        ffnet_pairing,
    );
    let tags = source::clean_tags(&details.freeform_tags.clone().unwrap_or_default());
    let ao3_chapters = if identity.site == Site::Ao3 {
        details.chapters.as_deref()
    } else {
        None
    };
    let fic_status = source::fic_status(ao3_chapters, details.status.as_deref());

    // AO3's own EPUB has no details page as such: its first pages name the series.
    let mut series = details.series.clone();
    if series.is_empty() && identity.site == Site::Ao3 {
        series = book
            .chapters
            .iter()
            .take(2)
            .filter_map(|ch| book.entry(&ch.path))
            .flat_map(|e| archive_core::details::series_in(&String::from_utf8_lossy(&e.data)))
            .collect();
    }

    // Words and chapters come from the clean story text.
    let clean_book = Epub::open(&cleaned.epub)?;
    let mut chapter_words = BTreeMap::new();
    let mut words = 0i64;
    for ch in &clean_book.chapters {
        let Some(entry) = clean_book.entry(&ch.path) else {
            continue;
        };
        let text = String::from_utf8_lossy(&entry.data);
        // A details page kept in the book is not a chapter and holds no story words.
        if archive_core::details::is_details_page(&text) {
            continue;
        }
        let n = source::count_words(&text);
        // Nor is a page that is only a picture, such as the book's old cover.
        if n <= COVER_PAGE_WORDS && (text.contains("<img") || text.contains("<image")) {
            continue;
        }
        words += n;
        chapter_words.insert(ch.path.clone(), n);
    }
    let chapters = cleaned
        .report
        .chapters
        .iter()
        .filter(|c| !c.dropped && chapter_words.get(&c.path).copied().unwrap_or(0) > 0)
        .count() as i64;

    Ok(Prepared {
        clean: cleaned.epub,
        series,
        identity,
        title,
        author,
        fandom_names,
        pairing,
        characters,
        tags,
        summary: details.summary.clone().filter(|s| !s.trim().is_empty()),
        rating: details.rating.clone(),
        language: details.language.clone().or_else(|| meta.language.clone()),
        published: details.published.clone(),
        updated: details.updated.clone(),
        fic_status,
        words,
        chapters,
        chapter_words,
        report: cleaned.report,
    })
}

/// A page that shows the old cover is dropped only when it holds no more words than this.
const COVER_PAGE_WORDS: i64 = 25;

/// Facts written into the clean EPUB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportMeta {
    pub title: String,
    pub author: String,
    pub fandoms: Vec<String>,
    pub source_url: Option<String>,
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn free_name(taken: &HashSet<String>, base: &str) -> String {
    if !taken.contains(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|c| !taken.contains(c))
        .expect("some number is free")
}

/// Writes our cover and the metadata into a clean EPUB. Any cover already in the
/// book is replaced. The result keeps `mimetype` first and stored.
pub fn export(clean: &[u8], meta: &ExportMeta, cover_png: &[u8]) -> Result<Vec<u8>> {
    let book = Epub::open(clean)?;
    let opf_path = book.opf_path.clone();
    let opf_entry = book
        .entry(&opf_path)
        .ok_or_else(|| Error::Invalid("the book has no package document".into()))?;
    let mut opf = String::from_utf8(opf_entry.data.clone())
        .map_err(|_| Error::Invalid("the package document is not UTF-8".into()))?;
    let base = folder_of(&opf_path);

    // Old cover: images named as cover, and the pages that show them.
    let mut cover_ids: HashSet<String> = HashSet::new();
    for m in find_elements(&opf, "meta") {
        if attr(&m.attrs, "name") == Some("cover") {
            if let Some(c) = attr(&m.attrs, "content") {
                cover_ids.insert(c.to_string());
            }
        }
    }
    let mut old_images: Vec<String> = Vec::new();
    for m in &book.manifest {
        if cover_ids.contains(&m.id) || m.properties.split_whitespace().any(|p| p == "cover-image")
        {
            cover_ids.insert(m.id.clone());
            let file = m.path.rsplit('/').next().unwrap_or(&m.path).to_string();
            old_images.push(file);
        }
    }
    let mut remove_ids: HashSet<String> = cover_ids.clone();
    for m in &book.manifest {
        if !m.media_type.starts_with("application/xhtml") && m.media_type != "text/html" {
            continue;
        }
        if m.properties.split_whitespace().any(|p| p == "nav") {
            continue;
        }
        if let Some(e) = book.entry(&m.path) {
            let text = String::from_utf8_lossy(&e.data);
            // A chapter can show the cover picture too. Only a page with next to no
            // words is a cover page; anything longer is story and stays.
            if old_images.iter().any(|img| text.contains(img.as_str()))
                && source::count_words(&text) <= COVER_PAGE_WORDS
            {
                remove_ids.insert(m.id.clone());
            }
        }
    }
    opf = archive_core::write::remove_elements(&opf, "item", |e| {
        attr(&e.attrs, "id").is_some_and(|id| remove_ids.contains(id))
    });
    opf = archive_core::write::remove_elements(&opf, "itemref", |e| {
        attr(&e.attrs, "idref").is_some_and(|id| remove_ids.contains(id))
    });
    opf = archive_core::write::remove_elements(&opf, "meta", |e| {
        attr(&e.attrs, "name") == Some("cover")
    });
    opf = archive_core::write::remove_elements(&opf, "reference", |e| {
        attr(&e.attrs, "type") == Some("cover")
    });
    for tag in ["dc:title", "dc:creator", "dc:source", "dc:subject"] {
        opf = archive_core::write::remove_elements(&opf, tag, |_| true);
    }

    // Unique ids and names for the new files.
    let mut taken_ids: HashSet<String> = find_elements(&opf, "item")
        .iter()
        .filter_map(|e| attr(&e.attrs, "id").map(str::to_string))
        .collect();
    taken_ids.extend(
        find_elements(&opf, "itemref")
            .iter()
            .filter_map(|e| attr(&e.attrs, "idref").map(str::to_string)),
    );
    let img_id = free_name(&taken_ids, "atlas-cover-image");
    taken_ids.insert(img_id.clone());
    let page_id = free_name(&taken_ids, "atlas-cover-page");
    let names: HashSet<String> = book.entries.iter().map(|e| e.name.clone()).collect();
    let folder = free_name(
        &names
            .iter()
            .filter_map(|n| {
                n.strip_prefix(&base)
                    .and_then(|r| r.split('/').next().filter(|_| r.contains('/')))
                    .map(|s| s.to_string())
            })
            .collect(),
        "atlas",
    );
    let img_href = format!("{folder}/cover.png");
    let page_href = format!("{folder}/cover.xhtml");

    // Metadata.
    let mut md = String::new();
    md.push_str(&format!("<dc:title>{}</dc:title>", xml_escape(&meta.title)));
    md.push_str(&format!(
        "<dc:creator>{}</dc:creator>",
        xml_escape(&meta.author)
    ));
    if let Some(u) = &meta.source_url {
        md.push_str(&format!("<dc:source>{}</dc:source>", xml_escape(u)));
    }
    for f in &meta.fandoms {
        md.push_str(&format!("<dc:subject>{}</dc:subject>", xml_escape(f)));
    }
    md.push_str(&format!("<meta name=\"cover\" content=\"{img_id}\"/>"));
    opf = insert_before(&opf, "</metadata>", &md)?;

    // Manifest and spine.
    let manifest_add = format!(
        "<item id=\"{img_id}\" href=\"{}\" media-type=\"image/png\" properties=\"cover-image\"/><item id=\"{page_id}\" href=\"{}\" media-type=\"application/xhtml+xml\"/>",
        xml_escape(&img_href),
        xml_escape(&page_href)
    );
    opf = insert_before(&opf, "</manifest>", &manifest_add)?;
    let spine = find_elements(&opf, "spine");
    let spine_start = spine
        .first()
        .ok_or_else(|| Error::Invalid("the book has no reading order".into()))?
        .inner_start;
    opf.insert_str(spine_start, &format!("<itemref idref=\"{page_id}\"/>"));

    if !archive_core::write::well_formed(&opf) {
        return Err(Error::Invalid(
            "the cover could not be written into this book".into(),
        ));
    }

    let page = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><!DOCTYPE html><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>Cover</title><meta name=\"viewport\" content=\"width=800, height=1200\"/></head><body style=\"margin:0;padding:0;text-align:center\"><img src=\"cover.png\" alt=\"{}\" style=\"width:100%;height:auto\"/></body></html>",
        xml_escape(&meta.title)
    );

    let mut entries: Vec<Entry> = book
        .entries
        .iter()
        .filter(|e| e.name != "mimetype")
        .map(|e| {
            if e.name == opf_path {
                Entry {
                    name: e.name.clone(),
                    data: opf.clone().into_bytes(),
                    is_dir: false,
                }
            } else {
                e.clone()
            }
        })
        .collect();
    entries.push(Entry {
        name: format!("{base}{img_href}"),
        data: cover_png.to_vec(),
        is_dir: false,
    });
    entries.push(Entry {
        name: format!("{base}{page_href}"),
        data: page.into_bytes(),
        is_dir: false,
    });
    Ok(archive_core::write::write_zip(&entries)?)
}

fn insert_before(xml: &str, marker: &str, text: &str) -> Result<String> {
    let at = xml
        .rfind(marker)
        .ok_or_else(|| Error::Invalid(format!("the book is missing {marker}")))?;
    let mut out = String::with_capacity(xml.len() + text.len());
    out.push_str(&xml[..at]);
    out.push_str(text);
    out.push_str(&xml[at..]);
    Ok(out)
}

/// Count of notes that were cut, not counting details pages and repeated chapter titles.
pub fn note_cut_count(report: &Report) -> i64 {
    report
        .items
        .iter()
        .filter(|i| {
            i.outcome == Outcome::Cut
                && !matches!(i.category, Category::InfoPage | Category::ChapterLabel)
        })
        .count() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};

    #[test]
    fn a_chapter_that_shows_the_cover_picture_stays() {
        let line = "Mara counted the lamps along the quay and wrote the number down. ";
        let page = |title: &str, body: String| ChapterSpec {
            title: title.into(),
            body,
        };
        let raw = build_epub(&BookSpec {
            title: "Lamp Count".into(),
            author: "Oren Vale".into(),
            source: "urn:invented:lamp".into(),
            chapters: vec![
                page("Front", "<p><img src=\"../old.jpg\" alt=\"\"/></p>".into()),
                page(
                    "One",
                    format!(
                        "<p><img src=\"../old.jpg\" alt=\"\"/></p><p>{}</p>",
                        line.repeat(10)
                    ),
                ),
            ],
            extra: vec![("old.jpg".into(), vec![1, 2, 3])],
        })
        .unwrap();
        // Mark the picture as the book's cover.
        let mut entries = Epub::open(&raw).unwrap().entries;
        entries.retain(|e| e.name != "mimetype");
        for e in entries.iter_mut().filter(|e| e.name.ends_with(".opf")) {
            let t = String::from_utf8(e.data.clone()).unwrap();
            e.data = t
                .replace(
                    "</metadata>",
                    "<meta name=\"cover\" content=\"xold_jpg\"/></metadata>",
                )
                .into_bytes();
        }
        let marked = archive_core::write::write_zip(&entries).unwrap();
        let meta = ExportMeta {
            title: "Lamp Count".into(),
            author: "Oren Vale".into(),
            fandoms: vec![],
            source_url: None,
        };
        let out = Epub::open(&export(&marked, &meta, &[9]).unwrap()).unwrap();
        let paths: Vec<&str> = out.chapters.iter().map(|c| c.path.as_str()).collect();
        assert!(paths.iter().any(|p| p.ends_with("ch1.xhtml")), "{paths:?}");
        assert!(!paths.iter().any(|p| p.ends_with("ch0.xhtml")), "{paths:?}");
    }
}
