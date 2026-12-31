//! Reads one FF.net chapter page from the markup the app hands over: the breadcrumbs
//! (`#pre_story_links`), the profile block (`#profile_top`), the chapter list (`#chap_select`)
//! and the story (`#storytext`). Phones get another page: facts in `#content`, the story in
//! `#storycontent`, and only numbers in the chapter list. Author notes inside the story stay where the site put them.

use crate::story::Facts;
use crate::xhtml::{self, tidy};
use archive_core::dates::{civil_from_days, days_from_civil, now_secs};
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use std::sync::OnceLock;

mod dates;
mod phone;

use dates::*;
use phone::*;

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("valid selector")
}

/// One chapter page as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub title: String,
    pub authors: Vec<String>,
    pub summary: Option<String>,
    pub fandoms: Vec<String>,
    pub facts: Facts,
    /// The chapter's name from the chapter list, for example "1. Prologue".
    pub heading: Option<String>,
    /// The chapter this page shows, from 1.
    pub selected: u32,
    /// Chapters the story has, from the chapter list (1 for a one-shot).
    pub total: u32,
    /// Sanitized story markup.
    pub story: String,
    /// Plain text of the story.
    pub story_text: String,
}

/// Genre names FF.net uses on the grey line. A segment made only of these is a genre list.
const GENRES: &[&str] = &[
    "adventure",
    "angst",
    "crime",
    "drama",
    "family",
    "fantasy",
    "friendship",
    "general",
    "horror",
    "humor",
    "humour",
    "hurt",
    "comfort",
    "mystery",
    "parody",
    "poetry",
    "romance",
    "sci-fi",
    "scifi",
    "spiritual",
    "supernatural",
    "suspense",
    "tragedy",
    "western",
    "action",
    "thriller",
    "philosophical",
];

/// Category names that a breadcrumb can show. They are not fandoms.
const SECTIONS: &[&str] = &[
    "book", "anime", "movie", "tv", "game", "comic", "cartoon", "play", "musical", "misc",
];
const NOT_FANDOMS: &[&str] = &[
    "books",
    "movies",
    "tv",
    "tv shows",
    "comics",
    "video games",
    "anime",
    "manga",
    "anime/manga",
    "cartoons",
    "plays",
    "plays/musicals",
    "games",
    "musicals",
    "misc",
    "misc.",
    "web shows",
];

/// True for a grey-line segment that lists genres, such as "Adventure/Drama".
fn is_genre_line(seg: &str) -> bool {
    !seg.contains(',')
        && !seg.contains('[')
        && !seg.trim().is_empty()
        && seg
            .split('/')
            .all(|p| GENRES.contains(&p.trim().to_ascii_lowercase().as_str()))
}

/// Reads a chapter page. Errors are plain sentences.
pub fn parse(html: &str) -> Result<Page, String> {
    parse_at(html, now_secs())
}

/// `parse` with the clock passed in, so the status rules can be tested on fixed dates.
fn parse_at(html: &str, now: i64) -> Result<Page, String> {
    let doc = Html::parse_fragment(html);
    let mobile = doc.select(&sel("#storycontent")).next();
    let story_el = mobile
        .or_else(|| doc.select(&sel("#storytext")).next())
        .ok_or_else(|| "This FF.net page has no story text, so nothing was saved.".to_string())?;
    let story_text = tidy(&story_el.text().collect::<Vec<_>>().join(" "));
    if story_text.is_empty() {
        return Err("The story text on this FF.net page is empty, so nothing was saved.".into());
    }
    let story = xhtml::inner(story_el);
    if mobile.is_some() {
        return Ok(mobile_page(&doc, story, story_text, now));
    }

    let title = doc
        .select(&sel("#profile_top b.xcontrast_txt"))
        .next()
        .map(|t| tidy(&t.text().collect::<Vec<_>>().join(" ")))
        .unwrap_or_default();
    let authors: Vec<String> = doc
        .select(&sel("#profile_top a[href^=\"/u/\"]"))
        .map(|a| tidy(&a.text().collect::<Vec<_>>().join(" ")))
        .filter(|a| !a.is_empty())
        .take(1)
        .collect();
    let summary = doc
        .select(&sel("#profile_top div.xcontrast_txt"))
        .next()
        .map(|d| tidy(&d.text().collect::<Vec<_>>().join(" ")))
        .filter(|s| !s.is_empty());

    let (selected, total, heading) = chapter_list(&doc);
    let fandoms = fandoms(&doc);
    let mut facts = Facts {
        fandoms: fandoms.clone(),
        ..Facts::default()
    };
    if let Some(line) = grey_line(&doc) {
        read_grey_line(&line, &mut facts);
    }
    let published = grey_published(&doc).or_else(|| {
        facts
            .published
            .as_deref()
            .and_then(|t| date_text_secs(t, now))
    });
    full_status(&mut facts, total, published, now);

    Ok(Page {
        title,
        authors,
        summary,
        fandoms,
        facts,
        heading,
        selected,
        total,
        story,
        story_text,
    })
}

/// What a page says about one story's summary, or where to look for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct SummaryFound {
    pub summary: Option<String>,
    /// The author's page, which lists each of their stories with its summary.
    pub author_url: Option<String>,
}

/// Looks for the summary of story `number` on a story page or on its author's page. The phone
/// story page has none, so there only the author's page is given.
pub fn find_summary(html: &str, number: &str) -> SummaryFound {
    let doc = Html::parse_fragment(html);
    if doc
        .select(&sel("#storycontent, #storytext"))
        .next()
        .is_some()
    {
        let phone = doc.select(&sel("#storycontent")).next().is_some();
        let author = doc
            .select(&sel(
                "#content a[href*=\"/u/\"], #profile_top a[href*=\"/u/\"]",
            ))
            .find_map(|a| {
                let rest = a.value().attr("href")?.split("/u/").nth(1)?;
                let id: String = rest.chars().take_while(char::is_ascii_digit).collect();
                (!id.is_empty()).then_some(id)
            });
        let host = if phone { "m" } else { "www" };
        return SummaryFound {
            summary: parse(html).ok().and_then(|p| p.summary),
            author_url: author.map(|id| format!("https://{host}.fanfiction.net/u/{id}/")),
        };
    }
    let wanted = format!("/s/{number}/");
    let summary = doc
        .select(&sel(".bs, .z-list"))
        .find(|item| {
            item.select(&sel("a[href*=\"/s/\"]"))
                .next()
                .is_some_and(|a| a.value().attr("href").is_some_and(|h| h.contains(&wanted)))
        })
        .and_then(|item| {
            // The full site puts it in its own box, the phone page straight in the row. In both,
            // the facts line is a box of its own.
            let from = item.select(&sel(".z-indent")).next().unwrap_or(item);
            let text: Vec<String> = from
                .children()
                .filter_map(|n| match n.value() {
                    scraper::Node::Text(t) => Some(t.to_string()),
                    scraper::Node::Element(e) if !matches!(e.name(), "a" | "div" | "img") => {
                        Some(ElementRef::wrap(n)?.text().collect())
                    }
                    _ => None,
                })
                .collect();
            Some(tidy(&text.join(" "))).filter(|t| !t.is_empty())
        });
    SummaryFound {
        summary,
        author_url: None,
    }
}

/// The chapter list: (selected chapter from 1, number of chapters, the selected name).
fn chapter_list(doc: &Html) -> (u32, u32, Option<String>) {
    let Some(select) = doc.select(&sel("#chap_select")).next() else {
        return (1, 1, None);
    };
    let options: Vec<ElementRef<'_>> = select.select(&sel("option")).collect();
    if options.is_empty() {
        return (1, 1, None);
    }
    let total = options.len() as u32;
    let index = options
        .iter()
        .position(|o| o.value().attr("selected").is_some())
        .unwrap_or(0);
    let name = tidy(&options[index].text().collect::<Vec<_>>().join(" "));
    (index as u32 + 1, total, (!name.is_empty()).then_some(name))
}

/// The breadcrumb fandoms. A crossover becomes one name, "A + B Crossover", which the
/// library splits. Category crumbs such as "Books" are dropped.
fn fandoms(doc: &Html) -> Vec<String> {
    let Some(pre) = doc.select(&sel("#pre_story_links")).next() else {
        return Vec::new();
    };
    crumbs(pre)
}

fn crumbs(pre: ElementRef<'_>) -> Vec<String> {
    let label = |a: &ElementRef<'_>| tidy(&a.text().collect::<Vec<_>>().join(" "));
    // Most crossovers are one link: "Lamp Song + Blue Quay Crossover".
    if let Some(name) = pre
        .select(&sel("a[href*=\"-Crossovers/\"]"))
        .map(|a| label(&a))
        .next()
    {
        let name = name
            .trim_end_matches("Crossover")
            .trim()
            .replace(" & ", " + ");
        return vec![format!("{name} Crossover")];
    }
    let names: Vec<String> = pre
        .select(&sel("a"))
        .filter(|a| {
            a.value()
                .attr("href")
                .and_then(|h| {
                    h.trim_start_matches("https://www.fanfiction.net")
                        .trim_start_matches("https://m.fanfiction.net")
                        .trim_start_matches('/')
                        .split('/')
                        .next()
                        .map(str::to_string)
                })
                .is_some_and(|first| SECTIONS.contains(&first.as_str()) || first == "crossovers")
        })
        .map(|a| tidy(&a.text().collect::<Vec<_>>().join(" ")))
        .filter(|n| !n.is_empty() && !NOT_FANDOMS.contains(&n.to_ascii_lowercase().as_str()))
        .collect();
    let crossover = tidy(&pre.text().collect::<Vec<_>>().join(" "))
        .to_ascii_lowercase()
        .contains("crossover");
    if crossover && names.len() >= 2 {
        return vec![format!("{} Crossover", names.join(" + "))];
    }
    let mut out: Vec<String> = Vec::new();
    for n in names {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&n)) {
            out.push(n);
        }
    }
    out
}

/// The grey facts line: the first span in the profile block whose text starts with "Rated:".
fn grey_line(doc: &Html) -> Option<String> {
    grey_span(doc).map(|s| tidy(&s.text().collect::<Vec<_>>().join(" ")))
}

/// The grey line's element on a full page.
fn grey_span(doc: &Html) -> Option<ElementRef<'_>> {
    doc.select(&sel("#profile_top span"))
        .find(|s| tidy(&s.text().collect::<Vec<_>>().join(" ")).starts_with("Rated:"))
}

/// Reads the grey line in any order of its parts. Its parts are separated by " - ":
/// the rating, then the language, then genres and characters (each optional), then
/// "Key: value" pairs and the status.
fn read_grey_line(line: &str, facts: &mut Facts) {
    let mut segments = line.split(" - ").map(str::trim);
    if let Some(first) = segments.next() {
        let rating = first.trim_start_matches("Rated:").trim();
        facts.rating = (!rating.is_empty()).then(|| rating.to_string());
    }
    let mut plain: Vec<String> = Vec::new();
    for seg in segments {
        if seg.is_empty() {
            continue;
        }
        if let Some((key, value)) = seg.split_once(':') {
            let value = value.trim().to_string();
            let key = key.trim().to_ascii_lowercase();
            match key.as_str() {
                "chapters" => facts.chapters = Some(value),
                "words" => facts.words = Some(value),
                "updated" => facts.updated = Some(value),
                "published" => facts.published = Some(value),
                "status" => facts.status = Some(value),
                // Reviews, favourites, follows and the story id are not kept.
                _ => {}
            }
        } else if seg.eq_ignore_ascii_case("complete") || seg.eq_ignore_ascii_case("in-progress") {
            facts.status = Some(seg.to_string());
        } else {
            plain.push(seg.to_string());
        }
    }
    let mut rest = plain.into_iter();
    if let Some(language) = rest.next() {
        // The language is always the first plain part. A genre list may follow it.
        facts.language = Some(language);
    }
    let mut next = rest.next();
    if let Some(seg) = next.clone() {
        if is_genre_line(&seg) {
            facts.categories = seg
                .split('/')
                .map(|g| g.trim().to_string())
                .filter(|g| !g.is_empty())
                .collect();
            next = rest.next();
        }
    }
    let mut characters: Vec<String> = Vec::new();
    if let Some(seg) = next {
        characters.push(seg);
    }
    characters.extend(rest);
    if !characters.is_empty() {
        facts.characters = vec![characters.join(" - ")];
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod summary_tests;
