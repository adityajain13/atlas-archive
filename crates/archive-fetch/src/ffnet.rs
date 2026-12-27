//! Reads one FF.net chapter page from the markup the app hands over: the breadcrumbs
//! (`#pre_story_links`), the profile block (`#profile_top`), the chapter list (`#chap_select`)
//! and the story (`#storytext`). Phones get another page: facts in `#content`, the story in
//! `#storycontent`, and only numbers in the chapter list. Author notes inside the story stay where the site put them.

use crate::story::Facts;
use crate::xhtml::{self, tidy};
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use std::sync::OnceLock;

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
        return Ok(mobile_page(&doc, story, story_text));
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

/// The page FF.net gives to phones. It has no summary, and word counts are rounded there
/// (the app counts words itself).
fn mobile_page(doc: &Html, story: String, story_text: String) -> Page {
    let text_of = |el: ElementRef<'_>| tidy(&el.text().collect::<Vec<_>>().join(" "));
    let content = doc.select(&sel("#content")).next();
    let title = content
        .and_then(|c| c.select(&sel("b")).next())
        .map(text_of)
        .unwrap_or_default();
    let authors: Vec<String> = content
        .and_then(|c| {
            c.select(&sel("a[href*=\"/u/\"]"))
                .map(text_of)
                .find(|a| !a.is_empty())
        })
        .into_iter()
        .collect();

    let whole = content.map(text_of).unwrap_or_default();
    let facts_text = whole.find("Rated:").map(|i| &whole[i..]).unwrap_or("");
    let (facts_text, heading, selected) = split_mobile_heading(facts_text);
    let fandoms = content.map(crumbs).unwrap_or_default();
    let mut facts = Facts {
        fandoms: fandoms.clone(),
        ..Facts::default()
    };
    read_mobile_facts(facts_text, &mut facts);

    // "Ch 1 of 31" links to the last chapter, and the jump list has one line per chapter.
    static LINK: OnceLock<Regex> = OnceLock::new();
    let link = LINK.get_or_init(|| Regex::new(r"/s/\d+/(\d+)").expect("valid pattern"));
    let linked = doc
        .select(&sel("#story_nav a"))
        .filter_map(|a| {
            link.captures(a.value().attr("href")?)?[1]
                .parse::<u32>()
                .ok()
        })
        .max()
        .unwrap_or(1);
    let listed = doc
        .select(&sel("#jump option"))
        .filter_map(|o| o.value().attr("value")?.parse::<u32>().ok())
        .max()
        .unwrap_or(1);
    let selected = selected.unwrap_or(1);
    Page {
        title,
        authors,
        summary: None,
        fandoms,
        facts,
        heading,
        selected,
        total: linked.max(listed).max(selected),
        story,
        story_text,
    }
}

/// Splits "... Updated: May 2 14 Chapter 3: The Quay" into the facts, the chapter's name and its number.
fn split_mobile_heading(text: &str) -> (&str, Option<String>, Option<u32>) {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        // The facts end with a date, so the first "Chapter N" after it is the heading.
        Regex::new(r"(?:Published|Updated):.*?\bChapter (\d+)\b:?\s*(.*)$").expect("valid pattern")
    });
    let Some(c) = re.captures(text) else {
        return (text, None, None);
    };
    let number = c.get(1).expect("group 1");
    let start = text[..number.start()].rfind("Chapter").unwrap_or(0);
    let name = c[2].trim();
    let heading = if name.is_empty() {
        format!("Chapter {}", &c[1])
    } else {
        name.to_string()
    };
    (&text[..start], Some(heading), c[1].parse().ok())
}

/// The phone page's facts: "Rated: T, English, Mystery & Drama, [Ada L., Ben K.] Cara M.,
/// Words: 14k+, Favs: 3, Published: Nov 2 Updated: Dec 1", where every part may be missing.
fn read_mobile_facts(text: &str, facts: &mut Facts) {
    static KEY: OnceLock<Regex> = OnceLock::new();
    static STATUS: OnceLock<Regex> = OnceLock::new();
    let key = KEY.get_or_init(|| {
        Regex::new(r"\b(Chapters|Words|Reviews|Favs|Follows|Published|Updated|Status|Complete)\b")
            .expect("valid pattern")
    });
    let status = STATUS.get_or_init(|| Regex::new(r"\bComplete\b").expect("valid pattern"));
    let text = text.trim_start_matches("Rated:");
    let (head, tail) = match key.find(text) {
        Some(m) => text.split_at(m.start()),
        None => (text, ""),
    };
    if status.is_match(tail) {
        facts.status = Some("Complete".into());
    }
    let mut parts = head
        .trim()
        .trim_end_matches(',')
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .peekable();
    facts.rating = parts.next().map(str::to_string);
    facts.language = parts.next().map(str::to_string);
    let genres = |p: &str| {
        p.split(" & ")
            .all(|g| is_genre_line(&g.replace("Hurt/Comfort", "Hurt")))
    };
    if parts.peek().is_some_and(|p| genres(p)) {
        facts.categories = parts
            .next()
            .unwrap_or_default()
            .split(" & ")
            .map(|g| g.trim().to_string())
            .collect();
    }
    let characters = parts.collect::<Vec<_>>().join(", ");
    if !characters.is_empty() {
        facts.characters = vec![characters];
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

    fn phone(facts: &str, heading: &str, nav: &str) -> String {
        format!(
            "<div id=\"content\"><div align=\"center\"><b>Lamp Count</b> by <a href=\"/u/7/\">Oren Vale</a></div><hr><a href=\"/book/\">Books</a> » <a href=\"/book/Lamp-Song/\">Lamp Song</a> {facts}<hr><span><a href=\"/r/5/\">14</a></span> {heading}<br></div><div id=\"storycontent\"><p>Mara lit the lamp.</p><p>Chapter 9 was her favourite.</p></div><div id=\"story_nav\">{nav}</div>"
        )
    }

    #[test]
    fn the_phone_page_is_read() {
        let html = phone(
            "Rated: T, English, Mystery &amp; Hurt/Comfort, [Ada L., Ben K.] Cara M., Words: 14k+, Favs: 3k+, Follows: 2, Published: <span>Nov 2, 2023</span> Updated: <span>Dec 1</span>",
            "Chapter 3: The Quay: At Night",
            "<a href=\"/s/5/1/\">First</a><a href=\"/s/5/31/\">31</a><a href=\"/s/5/4/\">Next</a>",
        );
        let p = parse(&html).unwrap();
        assert_eq!(
            (p.title.as_str(), p.selected, p.total),
            ("Lamp Count", 3, 31)
        );
        assert_eq!(p.authors, vec!["Oren Vale"]);
        assert_eq!(p.heading.as_deref(), Some("The Quay: At Night"));
        assert_eq!(p.fandoms, vec!["Lamp Song"]);
        assert_eq!(p.facts.rating.as_deref(), Some("T"));
        assert_eq!(p.facts.language.as_deref(), Some("English"));
        assert_eq!(p.facts.categories, vec!["Mystery", "Hurt/Comfort"]);
        assert_eq!(p.facts.characters, vec!["[Ada L., Ben K.] Cara M."]);
        assert_eq!(p.facts.status, None);
        assert_eq!(
            p.story_text,
            "Mara lit the lamp. Chapter 9 was her favourite."
        );
    }

    #[test]
    fn a_finished_one_shot_on_the_phone_page() {
        let html = phone(
            "Rated: K, English, Drama, Words: 900, Published: <span>Jan 4</span>, Complete",
            "",
            "",
        );
        let p = parse(&html).unwrap();
        assert_eq!((p.selected, p.total, p.heading), (1, 1, None));
        assert_eq!(p.facts.status.as_deref(), Some("Complete"));
        assert_eq!(p.facts.categories, vec!["Drama"]);
        assert!(p.facts.characters.is_empty());
    }

    #[test]
    fn a_jump_list_alone_gives_the_chapter_count() {
        let html = phone(
            "Rated: T, English, Words: 1k+, Published: <span>Jan 4</span>",
            "Chapter 1",
            "",
        ) + "<select id=\"jump\"><option value=\"0\">Jump:</option><option value=\"1\">Chapter 1</option><option value=\"2\">Chapter 2</option></select>";
        let p = parse(&html).unwrap();
        assert_eq!((p.selected, p.total), (1, 2));
        assert_eq!(p.heading.as_deref(), Some("Chapter 1"));
    }

    #[test]
    fn a_crossover_in_one_link() {
        let html = "<div id=\"pre_story_links\"><a href=\"/Lamp-Song-and-Blue-Quay-Crossovers/1/2/\">Lamp Song + Blue Quay Crossover</a></div>";
        let doc = Html::parse_fragment(html);
        assert_eq!(fandoms(&doc), vec!["Lamp Song + Blue Quay Crossover"]);
    }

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

#[cfg(test)]
mod summary_tests {
    use super::*;

    #[test]
    fn the_phone_story_page_points_to_its_author() {
        let page = r#"<div id="content"><b>Quay Ledger</b> by <a href="https://m.fanfiction.net/u/77/ila">ila</a> Rated: T, English, Words: 2k+<br>Chapter 1</div><div id="storycontent"><p>The rain held off.</p></div>"#;
        let f = find_summary(page, "12");
        assert_eq!(f.summary, None);
        assert_eq!(
            f.author_url.as_deref(),
            Some("https://m.fanfiction.net/u/77/")
        );
    }

    #[test]
    fn the_author_page_gives_the_right_story_on_both_layouts() {
        let phone = r##"<div class="bs brb"><a class="pull-right" href="/r/120/">3</a> <a href="/s/120/1/Other">Other</a> Not this one.<div class="gray">T, English</div></div>
            <div class="bs brb"><a class="pull-right" href="/r/12/">3</a> <a href="/s/12/1/Quay">Quay</a> <a href="/s/12/9/Quay">&#187;</a> Mara counts boats &amp; <i>nobody</i> asks why.<div class="gray">T, English, words: 2k+</div></div>"##;
        let want = Some("Mara counts boats & nobody asks why.");
        assert_eq!(find_summary(phone, "12").summary.as_deref(), want);
        let full = r##"<div class="z-list mystories"><a class="stitle" href="/s/12/1/Quay">Quay</a> <a class="reviews" href="/r/12/">reviews</a> <div class="z-indent z-padtop">Mara counts boats &amp; <i>nobody</i> asks why.<div class="z-padtop2 xgray">Rated: T</div></div></div>"##;
        assert_eq!(find_summary(full, "12").summary.as_deref(), want);
        assert_eq!(find_summary(full, "1").summary, None);
    }
}
