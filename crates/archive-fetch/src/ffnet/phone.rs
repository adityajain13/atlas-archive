//! The phone version of a story page.

use super::*;

/// The page FF.net gives to phones. It has no summary, and word counts are rounded there
/// (the app counts words itself).
pub(super) fn mobile_page(doc: &Html, story: String, story_text: String, now: i64) -> Page {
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
    let total = linked.max(listed).max(selected);
    let published = facts
        .published
        .as_deref()
        .and_then(|t| date_text_secs(t, now));
    phone_status(&mut facts, total, published, now);
    Page {
        title,
        authors,
        summary: None,
        fandoms,
        facts,
        heading,
        selected,
        total,
        story,
        story_text,
    }
}

/// Splits "... Updated: May 2 14 Chapter 3: The Quay" into the facts, the chapter's name and its number.
pub(super) fn split_mobile_heading(text: &str) -> (&str, Option<String>, Option<u32>) {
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
pub(super) fn read_mobile_facts(text: &str, facts: &mut Facts) {
    static KEY: OnceLock<Regex> = OnceLock::new();
    static STATUS: OnceLock<Regex> = OnceLock::new();
    let key = KEY.get_or_init(|| {
        Regex::new(r"\b(Chapters|Words|Reviews|Favs|Follows|Published|Updated|Status|Complete)\b")
            .expect("valid pattern")
    });
    let status = STATUS.get_or_init(|| Regex::new(r"\bComplete\b").expect("valid pattern"));
    let text = text.trim_start_matches("Rated:");
    // The date is kept for the 60-day rule on a one-chapter story.
    static PUBLISHED: OnceLock<Regex> = OnceLock::new();
    let published = PUBLISHED.get_or_init(|| {
        Regex::new(r"Published:\s*([A-Za-z]{3,9}\.?\s+\d{1,2}(?:,\s*\d{4})?)")
            .expect("valid pattern")
    });
    if let Some(c) = published.captures(text) {
        facts.published = Some(c[1].to_string());
    }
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
