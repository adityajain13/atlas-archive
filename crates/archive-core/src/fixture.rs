//! Builds small EPUB files in code. Used by the tests and by the corpus checker.
//! All text is invented by the caller.

use crate::epub::Entry;
use crate::write::write_zip;
use crate::Error;

/// One chapter of a fixture book.
#[derive(Debug, Clone)]
pub struct ChapterSpec {
    pub title: String,
    /// Body markup. It must be XHTML unless a test deliberately breaks it.
    pub body: String,
}

/// A whole fixture book.
#[derive(Debug, Clone)]
pub struct BookSpec {
    pub title: String,
    pub author: String,
    pub source: String,
    pub chapters: Vec<ChapterSpec>,
    /// Extra files, such as a stylesheet or an image, copied through untouched.
    pub extra: Vec<(String, Vec<u8>)>,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Builds the EPUB bytes for `spec`.
pub fn build_epub(spec: &BookSpec) -> Result<Vec<u8>, Error> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut add = |name: &str, data: Vec<u8>| {
        entries.push(Entry {
            name: name.to_string(),
            data,
            is_dir: false,
        })
    };
    add(
        "META-INF/container.xml",
        br#"<?xml version="1.0" encoding="UTF-8"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#
            .to_vec(),
    );

    let mut manifest = String::from(
        r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#,
    );
    let mut spine = String::new();
    let mut nav_items = String::new();
    let mut nav_points = String::new();
    for (i, ch) in spec.chapters.iter().enumerate() {
        manifest.push_str(&format!(
            r#"<item id="ch{i}" href="text/ch{i}.xhtml" media-type="application/xhtml+xml"/>"#
        ));
        spine.push_str(&format!(r#"<itemref idref="ch{i}"/>"#));
        nav_items.push_str(&format!(
            r#"<li><a href="text/ch{i}.xhtml">{}</a></li>"#,
            esc(&ch.title)
        ));
        nav_points.push_str(&format!(
            r#"<navPoint id="np{i}" playOrder="{}"><navLabel><text>{}</text></navLabel><content src="text/ch{i}.xhtml"/></navPoint>"#,
            i + 1,
            esc(&ch.title)
        ));
    }
    for (name, _) in &spec.extra {
        manifest.push_str(&format!(
            r#"<item id="x{}" href="{}" media-type="application/octet-stream"/>"#,
            name.replace(['/', '.'], "_"),
            esc(name)
        ));
    }

    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="bookid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="bookid">urn:fixture:1</dc:identifier><dc:title>{}</dc:title><dc:creator>{}</dc:creator><dc:language>en</dc:language><dc:source>{}</dc:source></metadata><manifest>{manifest}</manifest><spine toc="ncx">{spine}</spine></package>"#,
        esc(&spec.title),
        esc(&spec.author),
        esc(&spec.source)
    );
    add("OEBPS/content.opf", opf.into_bytes());

    let nav = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Contents</title></head><body><nav epub:type="toc" id="toc"><ol>{nav_items}</ol></nav></body></html>"#
    );
    add("OEBPS/nav.xhtml", nav.into_bytes());

    let ncx = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head><meta name="dtb:uid" content="urn:fixture:1"/></head><docTitle><text>{}</text></docTitle><navMap>{nav_points}</navMap></ncx>"#,
        esc(&spec.title)
    );
    add("OEBPS/toc.ncx", ncx.into_bytes());

    for (i, ch) in spec.chapters.iter().enumerate() {
        let xhtml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml"><head><title>{}</title></head><body>{}</body></html>"#,
            esc(&ch.title),
            ch.body
        );
        add(&format!("OEBPS/text/ch{i}.xhtml"), xhtml.into_bytes());
    }
    for (name, data) in &spec.extra {
        add(&format!("OEBPS/{name}"), data.clone());
    }
    write_zip(&entries)
}
