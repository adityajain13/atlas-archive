//! Reads an AO3 work from the markup the app hands over: the work's facts list (`dl.work.meta`)
//! and the work text (`#workskin`). Notes, summaries and end notes keep their site markup
//! so the note remover finds them by structure.

use crate::story::{Chapter, Facts, Fic};
use crate::xhtml::{self, escape, tidy};
use crate::Site;
use scraper::{ElementRef, Html, Selector};

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("valid selector")
}

fn first<'a>(doc: &'a Html, s: &str) -> Option<ElementRef<'a>> {
    doc.select(&sel(s)).next()
}

fn has_class(el: &ElementRef<'_>, class: &str) -> bool {
    el.value()
        .has_class(class, scraper::CaseSensitivity::AsciiCaseInsensitive)
}

/// True when the element sits inside `#chapters`, where the chapters' own notes live.
fn inside_chapters(el: &ElementRef<'_>) -> bool {
    el.ancestors().any(|n| {
        n.value()
            .as_element()
            .is_some_and(|e| e.id() == Some("chapters"))
    })
}

/// Text of an element with its pieces joined without a space, tidied. Used for headings,
/// titles and facts, where "Chapter 1" and ": The Count" must stay together.
fn text_of(el: &ElementRef<'_>) -> String {
    tidy(&el.text().collect::<String>())
}

/// Text of an element with a space between its pieces. Used for story text, so that
/// paragraphs do not run into each other.
fn words_of(el: &ElementRef<'_>) -> String {
    xhtml::plain(*el)
}

/// Reads the AO3 work from the two saved pieces of markup.
pub fn parse(html: &str, number: &str) -> Result<Fic, String> {
    let doc = Html::parse_fragment(html);
    let workskin = first(&doc, "#workskin").ok_or_else(|| {
        "This AO3 page has no work text. It may need a sign-in or may not be a work.".to_string()
    })?;

    let mut facts = Facts::default();
    if let Some(dl) = first(&doc, "dl.work.meta") {
        read_facts(&dl, &mut facts);
    }

    let title = workskin
        .select(&sel("h2.title"))
        .next()
        .map(|t| text_of(&t))
        .unwrap_or_default();
    let authors = byline(&workskin);

    // Work-level summary and notes sit outside the chapters.
    let mut work_start: Vec<String> = Vec::new();
    let mut work_end: Vec<String> = Vec::new();
    let mut summary_text: Vec<String> = Vec::new();
    for el in workskin.select(&sel("div")) {
        if inside_chapters(&el) {
            continue;
        }
        if has_class(&el, "summary") {
            summary_text.extend(paragraphs(&el));
            work_start.push(xhtml::outer(el));
        } else if has_class(&el, "notes") && has_class(&el, "end") {
            work_end.push(xhtml::outer(el));
        } else if has_class(&el, "notes") {
            work_start.push(xhtml::outer(el));
        }
    }
    for el in workskin.select(&sel("#work_endnotes")) {
        if !inside_chapters(&el) && !work_end.contains(&xhtml::outer(el)) {
            work_end.push(xhtml::outer(el));
        }
    }

    let chapters = read_chapters(&workskin, &title)?;
    if chapters.iter().all(|c| c.story_text.is_empty()) {
        return Err("This work has no story text on the page, so nothing was saved.".into());
    }

    // The summary is shown once, in the first chapter's block, so it is not written twice.
    let summary = (!summary_text.is_empty()).then(|| summary_text.join("\n\n"));
    Ok(Fic {
        site: Site::Ao3,
        number: number.to_string(),
        source_url: format!("https://archiveofourown.org/works/{number}"),
        title: if title.is_empty() {
            "Untitled".into()
        } else {
            title
        },
        authors,
        summary,
        work_start,
        work_end,
        facts,
        chapters,
    })
}

/// Author names: the author links in the byline. Without links (anonymous works) the byline text.
fn byline(workskin: &ElementRef<'_>) -> Vec<String> {
    let links: Vec<String> = workskin
        .select(&sel("h3.byline a[rel=\"author\"]"))
        .map(|a| text_of(&a))
        .filter(|t| !t.is_empty())
        .collect();
    if !links.is_empty() {
        return links;
    }
    let Some(line) = workskin.select(&sel("h3.byline")).next() else {
        return Vec::new();
    };
    let text = text_of(&line);
    let text = text.strip_prefix("by ").unwrap_or(&text).trim().to_string();
    if text.is_empty() {
        return Vec::new();
    }
    text.split(", ")
        .flat_map(|p| p.split(" and "))
        .map(tidy)
        .filter(|p| !p.is_empty())
        .collect()
}

/// The paragraphs of a summary or notes block, without its heading.
fn paragraphs(el: &ElementRef<'_>) -> Vec<String> {
    let ps: Vec<String> = el
        .select(&sel("p"))
        .map(|p| text_of(&p))
        .filter(|t| !t.is_empty())
        .collect();
    if ps.is_empty() {
        let t = text_of(el);
        return if t.is_empty() { Vec::new() } else { vec![t] };
    }
    ps
}

/// Reads the facts list: each `dt` names the fact, the `dd` after it holds the value(s).
fn read_facts(dl: &ElementRef<'_>, facts: &mut Facts) {
    let mut key: Option<String> = None;
    for child in dl.child_elements() {
        match child.value().name() {
            "dt" => {
                key = child.value().classes().next().map(str::to_string);
            }
            "dd" => {
                let Some(k) = key.take() else { continue };
                if k == "series" {
                    facts.series = archive_core::details::series_in(&child.inner_html());
                    continue;
                }
                let links: Vec<String> = child
                    .select(&sel("a"))
                    .map(|a| text_of(&a))
                    .filter(|t| !t.is_empty())
                    .collect();
                let values = if links.is_empty() {
                    let t = text_of(&child);
                    if t.is_empty() {
                        Vec::new()
                    } else {
                        vec![t]
                    }
                } else {
                    links
                };
                let first = values.first().cloned();
                match k.as_str() {
                    "rating" => facts.rating = first,
                    "warning" => facts.warnings = values,
                    "category" => facts.categories = values,
                    "fandom" => facts.fandoms = values,
                    "relationship" => facts.relationships = values,
                    "character" => facts.characters = values,
                    "freeform" => facts.freeform = values,
                    "language" => facts.language = first,
                    "published" => facts.published = first,
                    "status" => facts.updated = first,
                    "words" => facts.words = first,
                    "chapters" => facts.chapters = first,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// The chapters. A multi-chapter work has a `.chapter` block per chapter inside `#chapters`;
/// a single chapter work has its text directly in `#chapters`.
fn read_chapters(workskin: &ElementRef<'_>, work_title: &str) -> Result<Vec<Chapter>, String> {
    let Some(chapters_el) = workskin.select(&sel("#chapters")).next() else {
        return Err("This work has no chapters on the page, so nothing was saved.".into());
    };
    let blocks: Vec<ElementRef<'_>> = chapters_el
        .child_elements()
        .filter(|e| has_class(e, "chapter") && !has_class(e, "preface"))
        .collect();
    let containers = if blocks.is_empty() {
        vec![chapters_el]
    } else {
        blocks
    };
    let count = containers.len();
    let mut out = Vec::with_capacity(count);
    for (i, container) in containers.into_iter().enumerate() {
        let mut heading = String::new();
        let mut start = Vec::new();
        let mut end = Vec::new();
        let mut story = String::new();
        let mut story_text: Vec<String> = Vec::new();
        for node in container.children() {
            match node.value() {
                scraper::Node::Text(t) => {
                    let s = t.text.to_string();
                    if !s.trim().is_empty() {
                        story.push_str(&escape(&s));
                        story_text.push(tidy(&s));
                    }
                }
                scraper::Node::Element(_) => {
                    let Some(el) = ElementRef::wrap(node) else {
                        continue;
                    };
                    if has_class(&el, "title") {
                        if heading.is_empty() {
                            heading = text_of(&el);
                        }
                    } else if has_class(&el, "preface") {
                        // The chapter's own notes and summary block.
                        for inner in el.child_elements() {
                            if has_class(&inner, "notes") || has_class(&inner, "summary") {
                                start.push(xhtml::outer(inner));
                            }
                        }
                    } else if has_class(&el, "notes") || has_class(&el, "summary") {
                        if has_class(&el, "end") {
                            end.push(xhtml::outer(el));
                        } else {
                            start.push(xhtml::outer(el));
                        }
                    } else {
                        story.push_str(&xhtml::outer(el));
                        story_text.push(words_of(&el));
                    }
                }
                _ => {}
            }
        }
        if heading.is_empty() {
            heading = if count > 1 {
                format!("Chapter {}", i + 1)
            } else {
                work_title.to_string()
            };
        }
        out.push(Chapter {
            heading,
            start,
            story,
            story_text: tidy(&story_text.join(" ")),
            end,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK_START: &str = "<div id=\"workskin\">";

    #[test]
    fn orphan_and_anonymous_bylines() {
        let orphan = format!("{WORK_START}<h3 class=\"byline heading\">by <a rel=\"author\" href=\"/users/orphan_account/pseuds/orphan_account\">orphan_account</a></h3><div id=\"chapters\" class=\"userstuff\"><p>Story text here.</p></div></div>");
        let fic = parse(&orphan, "5").unwrap();
        assert_eq!(fic.authors, vec!["orphan_account"]);
        let anon = format!("{WORK_START}<h3 class=\"byline heading\">Anonymous</h3><div id=\"chapters\" class=\"userstuff\"><p>Story text here.</p></div></div>");
        assert_eq!(parse(&anon, "5").unwrap().authors, vec!["Anonymous"]);
    }

    #[test]
    fn hidden_notes_inside_a_chapter_are_kept_as_notes_and_the_heading_is_kept() {
        let html = format!(
            "{WORK_START}<div id=\"chapters\" class=\"userstuff\"><div class=\"chapter\" id=\"chapter-1\"><h3 class=\"title\"><a href=\"/works/5/chapters/9\">Chapter 3</a>: Title</h3><div class=\"notes module\" style=\"display: none\"><h3 class=\"heading\">Notes:</h3><blockquote class=\"userstuff notes\"><p>Hidden note.</p></blockquote></div><div class=\"userstuff module\"><p>Story.</p></div></div></div></div>"
        );
        let fic = parse(&html, "5").unwrap();
        let ch = &fic.chapters[0];
        assert_eq!(ch.heading, "Chapter 3: Title");
        assert_eq!(ch.start.len(), 1);
        assert!(ch.start[0].contains("Hidden note."), "{}", ch.start[0]);
        assert!(!ch.start[0].contains("display"), "{}", ch.start[0]);
        assert_eq!(ch.story_text, "Story.");
    }

    #[test]
    fn a_work_still_going_keeps_its_count() {
        let facts =
            "<dl class=\"work meta group\"><dt class=\"chapters\">Chapters:</dt><dd>3/?</dd></dl>";
        let html = format!(
            "{facts}{WORK_START}<div id=\"chapters\" class=\"userstuff\"><p>Story.</p></div></div>"
        );
        let fic = parse(&html, "5").unwrap();
        assert_eq!(fic.facts.chapters.as_deref(), Some("3/?"));
        assert_eq!(fic.chapters.len(), 1);
    }

    #[test]
    fn a_page_with_no_work_text_is_refused() {
        let err = parse("<div id=\"other\">x</div>", "5").unwrap_err();
        assert!(err.contains("no work text"), "{err}");
    }
}
