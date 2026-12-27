//! Builds an EPUB 3 from a `Fic`: the details page, one XHTML file per chapter, a nav
//! document and an NCX, like the downloads the sites offer. The package is written with
//! `mimetype` first and stored, through archive-core's writer.

use crate::details;
use crate::story::Fic;
use crate::xhtml::escape;
use archive_core::epub::Entry;
use archive_core::write::well_formed;

/// Makes the EPUB bytes. `modified` is the `dcterms:modified` time, `YYYY-MM-DDThh:mm:ssZ`.
pub fn build(fic: &Fic, modified: &str) -> Result<Vec<u8>, String> {
    if fic.chapters.is_empty() {
        return Err("This fic has no chapters to save.".into());
    }
    let mut files: Vec<(String, String)> = Vec::new();
    let details = details::page(fic);
    files.push(("details.xhtml".into(), details));
    for (i, ch) in fic.chapters.iter().enumerate() {
        let n = i + 1;
        let mut body = String::new();
        body.push_str(&format!("<h2>{}</h2>", escape(&ch.heading)));
        if i == 0 {
            for block in &fic.work_start {
                body.push_str(block);
            }
        }
        for block in &ch.start {
            body.push_str(block);
        }
        body.push_str(&ch.story);
        for block in &ch.end {
            body.push_str(block);
        }
        if i + 1 == fic.chapters.len() {
            for block in &fic.work_end {
                body.push_str(block);
            }
        }
        let page = xhtml_page(&ch.heading, &body);
        if !well_formed(&page) {
            return Err(
                "A chapter could not be written as well-formed XML, so nothing was saved.".into(),
            );
        }
        files.push((format!("chapter-{n}.xhtml"), page));
    }
    files.push(("nav.xhtml".into(), nav(fic)));
    files.push(("toc.ncx".into(), ncx(fic)));
    files.push(("content.opf".into(), opf(fic, modified)));

    let mut entries = vec![Entry {
        name: "META-INF/container.xml".into(),
        data: CONTAINER.as_bytes().to_vec(),
        is_dir: false,
    }];
    for (name, data) in files {
        entries.push(Entry {
            name: format!("OEBPS/{name}"),
            data: data.into_bytes(),
            is_dir: false,
        });
    }
    archive_core::write::write_zip(&entries)
        .map_err(|e| format!("The EPUB could not be written: {e}"))
}

const CONTAINER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\"><rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles></container>";

fn xhtml_page(title: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"en\"><head><meta charset=\"utf-8\"/><title>{}</title></head><body>{body}</body></html>",
        escape(title)
    )
}

fn nav(fic: &Fic) -> String {
    let items: String = fic
        .chapters
        .iter()
        .enumerate()
        .map(|(i, ch)| {
            format!(
                "<li><a href=\"chapter-{}.xhtml\">{}</a></li>",
                i + 1,
                escape(&ch.heading)
            )
        })
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"en\"><head><meta charset=\"utf-8\"/><title>Contents</title></head><body><nav epub:type=\"toc\" id=\"toc\"><h1>Contents</h1><ol>{items}</ol></nav></body></html>"
    )
}

fn ncx(fic: &Fic) -> String {
    let points: String = fic
        .chapters
        .iter()
        .enumerate()
        .map(|(i, ch)| {
            format!(
                "<navPoint id=\"np-{n}\" playOrder=\"{n}\"><navLabel><text>{}</text></navLabel><content src=\"chapter-{n}.xhtml\"/></navPoint>",
                escape(&ch.heading),
                n = i + 1
            )
        })
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\"><head><meta name=\"dtb:uid\" content=\"{uid}\"/><meta name=\"dtb:depth\" content=\"1\"/><meta name=\"dtb:totalPageCount\" content=\"0\"/><meta name=\"dtb:maxPageNumber\" content=\"0\"/></head><docTitle><text>{title}</text></docTitle><navMap>{points}</navMap></ncx>",
        uid = escape(&identifier(fic)),
        title = escape(&fic.title),
    )
}

/// The book identifier, the same for the same site and number.
pub fn identifier(fic: &Fic) -> String {
    format!("urn:atlas-archive:{}-{}", fic.site.as_str(), fic.number)
}

/// Language code for the package. The library reads the language from the details page
/// first, so this is a fallback.
fn language_code(language: Option<&str>) -> &'static str {
    match language.map(|l| l.trim().to_ascii_lowercase()).as_deref() {
        Some("english") => "en",
        Some("french") => "fr",
        Some("spanish") => "es",
        Some("german") => "de",
        Some("italian") => "it",
        Some("portuguese") => "pt",
        Some("russian") => "ru",
        Some("japanese") => "ja",
        Some("chinese") => "zh",
        Some("korean") => "ko",
        _ => "en",
    }
}

fn opf(fic: &Fic, modified: &str) -> String {
    let mut md = String::new();
    md.push_str(&format!(
        "<dc:identifier id=\"bookid\">{}</dc:identifier>",
        escape(&identifier(fic))
    ));
    md.push_str(&format!("<dc:title>{}</dc:title>", escape(&fic.title)));
    for a in &fic.authors {
        md.push_str(&format!("<dc:creator>{}</dc:creator>", escape(a)));
    }
    md.push_str(&format!(
        "<dc:language>{}</dc:language>",
        language_code(fic.facts.language.as_deref())
    ));
    md.push_str(&format!(
        "<dc:source>{}</dc:source>",
        escape(&fic.source_url)
    ));
    if let Some(s) = fic.summary.as_deref().filter(|s| !s.trim().is_empty()) {
        md.push_str(&format!("<dc:description>{}</dc:description>", escape(s)));
    }
    for f in &fic.facts.fandoms {
        md.push_str(&format!("<dc:subject>{}</dc:subject>", escape(f)));
    }
    md.push_str(&format!(
        "<meta property=\"dcterms:modified\">{}</meta>",
        escape(modified)
    ));

    let mut manifest = String::from(
        "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/><item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/><item id=\"details\" href=\"details.xhtml\" media-type=\"application/xhtml+xml\"/>",
    );
    let mut spine = String::from("<itemref idref=\"details\"/>");
    for i in 1..=fic.chapters.len() {
        manifest.push_str(&format!(
            "<item id=\"chapter-{i}\" href=\"chapter-{i}.xhtml\" media-type=\"application/xhtml+xml\"/>"
        ));
        spine.push_str(&format!("<itemref idref=\"chapter-{i}\"/>"));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"bookid\" xml:lang=\"en\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{md}</metadata><manifest>{manifest}</manifest><spine toc=\"ncx\">{spine}</spine></package>"
    )
}

/// `YYYY-MM-DDThh:mm:ssZ` for a Unix time in seconds (UTC).
pub fn iso_time(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let secs = unix % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_time_matches_known_dates() {
        assert_eq!(iso_time(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_time(1_767_225_600), "2026-01-01T00:00:00Z");
        assert_eq!(iso_time(1_709_251_199), "2024-02-29T23:59:59Z");
    }
}
