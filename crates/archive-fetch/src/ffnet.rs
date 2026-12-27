//! Reads one FF.net chapter page from the markup the app hands over: the breadcrumbs
//! (`#pre_story_links`), the profile block (`#profile_top`), the chapter list (`#chap_select`)
//! and the story (`#storytext`). Author notes inside the story stay where the site put them.

use crate::story::Facts;
use crate::xhtml::{self, tidy};
use scraper::{ElementRef, Html, Selector};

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
    "book", "anime", "movie", "tv", "game", "comic", "play", "musical",
];
const NOT_FANDOMS: &[&str] = &[
    "books",
    "movies",
    "tv",
    "comics",
    "video games",
    "anime",
    "manga",
    "cartoons",
    "plays",
    "games",
    "musicals",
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
    let doc = Html::parse_fragment(html);
    let story_el = doc
        .select(&sel("#storytext"))
        .next()
        .ok_or_else(|| "This FF.net page has no story text, so nothing was saved.".to_string())?;
    let story_text = tidy(&story_el.text().collect::<Vec<_>>().join(" "));
    if story_text.is_empty() {
        return Err("The story text on this FF.net page is empty, so nothing was saved.".into());
    }
    let story = xhtml::inner(story_el);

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
    let names: Vec<String> = pre
        .select(&sel("a"))
        .filter(|a| {
            a.value()
                .attr("href")
                .and_then(|h| {
                    h.trim_start_matches("https://www.fanfiction.net")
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
    doc.select(&sel("#profile_top span"))
        .map(|s| tidy(&s.text().collect::<Vec<_>>().join(" ")))
        .find(|t| t.starts_with("Rated:"))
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
mod tests {
    use super::*;

    fn facts_of(line: &str) -> Facts {
        let mut f = Facts::default();
        read_grey_line(line, &mut f);
        f
    }

    #[test]
    fn grey_line_with_genres_and_characters() {
        let f = facts_of("Rated: Fiction  T - English - Adventure/Hurt/Comfort - [Ada L., Ben K.] Cara M. - Chapters: 3 - Words: 12,345 - Updated: Dec 1 - Published: Nov 2 - Status: Complete - id: 1");
        assert_eq!(f.rating.as_deref(), Some("Fiction  T"));
        assert_eq!(f.language.as_deref(), Some("English"));
        assert_eq!(f.categories, vec!["Adventure", "Hurt", "Comfort"]);
        assert_eq!(f.characters, vec!["[Ada L., Ben K.] Cara M."]);
        assert_eq!(f.chapters.as_deref(), Some("3"));
        assert_eq!(f.words.as_deref(), Some("12,345"));
        assert_eq!(f.updated.as_deref(), Some("Dec 1"));
        assert_eq!(f.published.as_deref(), Some("Nov 2"));
        assert_eq!(f.status.as_deref(), Some("Complete"));
    }

    #[test]
    fn characters_that_look_like_genres_are_not_taken_as_genres_when_listed_with_commas() {
        let f = facts_of(
            "Rated: T - English - Mara V., Drama Kerr - Chapters: 1 - Words: 900 - Complete",
        );
        assert!(f.categories.is_empty());
        assert_eq!(f.characters, vec!["Mara V., Drama Kerr"]);
        assert_eq!(f.status.as_deref(), Some("Complete"));
    }

    #[test]
    fn no_genres_and_hyphenated_names() {
        let f = facts_of("Rated: K+ - English - Jean-Luc P., Anne-Marie D. - Chapters: 2 - Words: 40 - In-Progress");
        assert!(f.categories.is_empty());
        assert_eq!(f.characters, vec!["Jean-Luc P., Anne-Marie D."]);
        assert_eq!(f.status.as_deref(), Some("In-Progress"));
    }

    #[test]
    fn grey_line_parts_in_another_order() {
        let f = facts_of("Rated: T - Words: 5 - Complete - English - Romance - Mara V., Oren T. - Chapters: 1 - Updated: Jan 2");
        assert_eq!(f.language.as_deref(), Some("English"));
        assert_eq!(f.categories, vec!["Romance"]);
        assert_eq!(f.characters, vec!["Mara V., Oren T."]);
        assert_eq!(f.words.as_deref(), Some("5"));
        assert_eq!(f.status.as_deref(), Some("Complete"));
        assert_eq!(f.updated.as_deref(), Some("Jan 2"));
    }

    #[test]
    fn one_shot_with_no_characters() {
        let f = facts_of(
            "Rated: T - English - Romance - Words: 300 - Published: Jan 4 - Status: Complete",
        );
        assert_eq!(f.categories, vec!["Romance"]);
        assert!(f.characters.is_empty());
        assert_eq!(f.language.as_deref(), Some("English"));
    }

    #[test]
    fn chapter_list_selects_the_named_chapter() {
        let html = "<div id=\"chap_select\"><select><option value=\"1\">1. Prologue</option><option value=\"2\" selected>2. The Road</option><option value=\"3\">3. Home</option></select></div>";
        let doc = Html::parse_fragment(html);
        assert_eq!(chapter_list(&doc), (2, 3, Some("2. The Road".into())));
        let none = Html::parse_fragment("<div></div>");
        assert_eq!(chapter_list(&none), (1, 1, None));
    }

    #[test]
    fn crossovers_and_category_crumbs() {
        let html = "<div id=\"pre_story_links\"><a href=\"/book/Books/\">Books</a> &gt; <a href=\"/crossovers/Lamp-Song/1/\">Lamp Song</a> + <a href=\"/crossovers/Blue-Quay/2/\">Blue Quay</a> Crossover</div>";
        let doc = Html::parse_fragment(html);
        assert_eq!(fandoms(&doc), vec!["Lamp Song + Blue Quay Crossover"]);
        let plain = Html::parse_fragment(
            "<div id=\"pre_story_links\"><a href=\"/book/Lamp-Song/\">Lamp Song</a></div>",
        );
        assert_eq!(fandoms(&plain), vec!["Lamp Song"]);
    }
}
