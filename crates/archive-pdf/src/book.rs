//! Writes the EPUB. A PDF with a story link goes through archive-fetch's builder, the same
//! one the site downloads use, so the library reads it like any fetched fic. Without a link
//! there is no site to name, so the plain fixture-style book is written instead.

use crate::layout::{Kind, Para, Structured};
use crate::PdfError;
use crate::PdfFacts;
use archive_fetch::story::{Chapter, Facts, Fic};
use archive_fetch::xhtml::escape;
use archive_fetch::{epub, parse_link};

pub fn write(s: &Structured, facts: &PdfFacts) -> Result<Vec<u8>, PdfError> {
    let title = facts
        .title
        .clone()
        .or_else(|| s.title.clone())
        .unwrap_or_else(|| "Untitled".into());
    let link = facts.link.clone().or_else(|| s.link.clone());
    let chapters: Vec<Chapter> = s
        .chapters
        .iter()
        .map(|c| Chapter {
            heading: c.heading.clone(),
            start: Vec::new(),
            story: c.paras.iter().map(para_xhtml).collect(),
            story_text: c
                .paras
                .iter()
                .map(|p| p.text())
                .collect::<Vec<_>>()
                .join("\n\n"),
            end: Vec::new(),
        })
        .collect();
    let summary = s.summary.clone();
    let authors = s.authors.clone();

    let parsed = link
        .as_deref()
        .and_then(|l| parse_link(l).ok().map(|r| (l.to_string(), r)));
    match parsed {
        Some((source, fic_ref)) => {
            let fic = Fic {
                site: fic_ref.site,
                number: fic_ref.number,
                source_url: source,
                title,
                authors,
                summary,
                work_start: Vec::new(),
                work_end: Vec::new(),
                facts: Facts::default(),
                chapters,
            };
            epub::build(&fic, &now()).map_err(|_| PdfError::Damaged)
        }
        None => {
            let spec = archive_core::fixture::BookSpec {
                title,
                author: authors.join(", "),
                source: String::new(),
                chapters: chapters
                    .into_iter()
                    .map(|c| archive_core::fixture::ChapterSpec {
                        body: format!("<h2>{}</h2>{}", escape(&c.heading), c.story),
                        title: c.heading,
                    })
                    .collect(),
                extra: Vec::new(),
            };
            archive_core::fixture::build_epub(&spec).map_err(|_| PdfError::Damaged)
        }
    }
}

/// One paragraph as XHTML. Bold and italic come from the font. Centred lines and scene
/// breaks get the `center` class.
fn para_xhtml(p: &Para) -> String {
    let mut inner = String::new();
    for run in &p.runs {
        let mut s = escape(&run.text);
        if run.italic {
            s = format!("<em>{s}</em>");
        }
        if run.bold {
            s = format!("<strong>{s}</strong>");
        }
        inner.push_str(&s);
    }
    let class = if p.center || p.kind == Kind::Scene {
        " class=\"center\""
    } else {
        ""
    };
    format!("<p{class}>{inner}</p>")
}

fn now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    epub::iso_time(secs)
}
