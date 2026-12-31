//! Reads the details page that WebToEpub writes at the start of a book. The page
//! is dropped from the clean copy, so its facts are read first and saved in the
//! report. A field the page does not hold is `None`, never a guess.

use crate::epub::Metadata;
use crate::markup::{decode_entities, normalize_text};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Facts from a details page. Lists are `None` when the page has none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Details {
    pub source_url: Option<String>,
    pub summary: Option<String>,
    pub rating: Option<String>,
    pub warnings: Option<Vec<String>>,
    pub categories: Option<Vec<String>>,
    pub fandoms: Option<Vec<String>>,
    pub relationships: Option<Vec<String>>,
    pub characters: Option<Vec<String>>,
    pub freeform_tags: Option<Vec<String>>,
    pub language: Option<String>,
    pub words: Option<String>,
    pub chapters: Option<String>,
    pub status: Option<String>,
    pub published: Option<String>,
    pub updated: Option<String>,
    pub comments: Option<String>,
    pub reviews: Option<String>,
    pub kudos: Option<String>,
    pub bookmarks: Option<String>,
    pub favourites: Option<String>,
    pub follows: Option<String>,
    pub hits: Option<String>,
    /// The series the work is part of, in the page's order. Older reports have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub series: Vec<SeriesPart>,
}

/// A work's place in a series.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeriesPart {
    /// AO3's number of the series; none for one the person named.
    #[serde(default)]
    pub number: Option<String>,
    pub name: String,
    pub part: u32,
}

/// Every "Part 2 of <a href="/series/12">Name</a>" in some AO3 markup.
pub fn series_in(src: &str) -> Vec<SeriesPart> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r#"(?s)\bPart\s+(?:<[^>]*>\s*)*(\d{1,4})\s*(?:<[^>]*>\s*)*\s+of\s*<a\b[^>]*href="[^"]*/series/(\d+)[^"]*"[^>]*>(.*?)</a>"#)
            .expect("valid pattern")
    });
    let mut out: Vec<SeriesPart> = Vec::new();
    for c in re.captures_iter(src) {
        let (Ok(part), name) = (c[1].parse(), text_of(&c[3])) else {
            continue;
        };
        let number = Some(c[2].to_string());
        if !name.is_empty() && !out.iter().any(|s| s.number == number) {
            out.push(SeriesPart { number, name, part });
        }
    }
    out
}

/// Plain text of a details page, used as the item text.
pub fn page_text(src: &str) -> String {
    text_of(src)
}

/// True when the page is WebToEpub's details page (its table-of-contents link).
pub fn is_details_page(src: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r#"class="([^"]*)""#).expect("valid pattern"));
    re.captures_iter(src).any(|c| {
        c[1].split_whitespace()
            .any(|t| t == "webToEpub-table-of-content-url")
    })
}

/// Plain text of a markup fragment: tags removed, entities decoded, spaces tidied.
fn text_of(fragment: &str) -> String {
    static TAG: OnceLock<Regex> = OnceLock::new();
    let tag = TAG.get_or_init(|| Regex::new(r"(?s)<[^>]*>").expect("valid pattern"));
    normalize_text(&decode_entities(&tag.replace_all(fragment, " ")))
}

fn non_empty(s: String) -> Option<String> {
    let t = s.trim().to_string();
    (!t.is_empty()).then_some(t)
}

fn non_empty_list(v: Vec<String>) -> Option<Vec<String>> {
    (!v.is_empty()).then_some(v)
}

/// Reads the details page. `meta` supplies the fallbacks: the source link, the
/// summary (OPF description) and the tags (OPF subjects).
pub fn read(src: &str, meta: &Metadata) -> Details {
    let mut d = Details {
        source_url: source_link(src),
        series: series_in(src),
        ..Details::default()
    };
    read_ao3_fields(src, &mut d);
    read_ao3_summary(src, &mut d);
    read_ffnet_line(src, &mut d);
    read_ffnet_summary(src, &mut d);
    // Fall back to the book's own metadata where the page is silent.
    if d.source_url.is_none() {
        d.source_url = meta.source_url.clone();
    }
    if d.summary.is_none() {
        d.summary = meta.description.clone();
    }
    if d.freeform_tags.is_none() {
        d.freeform_tags = non_empty_list(meta.subjects.clone());
    }
    if d.language.is_none() {
        d.language = meta.language.clone();
    }
    d
}

/// The href of the element that carries the table-of-contents class.
fn source_link(src: &str) -> Option<String> {
    static A: OnceLock<Regex> = OnceLock::new();
    static HREF: OnceLock<Regex> = OnceLock::new();
    let a = A.get_or_init(|| Regex::new(r"(?s)<a\b[^>]*>").expect("valid pattern"));
    let href = HREF.get_or_init(|| Regex::new(r#"href="([^"]*)""#).expect("valid pattern"));
    for tag in a.find_iter(src) {
        let t = tag.as_str();
        let is_toc = t.contains("webToEpub-table-of-content-url");
        if is_toc {
            return href
                .captures(t)
                .and_then(|c| non_empty(decode_entities(&c[1])));
        }
    }
    None
}

/// Values inside one `dd`: the link texts when it has links, else its text.
fn dd_values(inner: &str) -> Vec<String> {
    static LINK: OnceLock<Regex> = OnceLock::new();
    let link = LINK.get_or_init(|| Regex::new(r"(?s)<a\b[^>]*>(.*?)</a>").expect("valid pattern"));
    let links: Vec<String> = link
        .captures_iter(inner)
        .map(|c| text_of(&c[1]))
        .filter(|t| !t.is_empty())
        .collect();
    if links.is_empty() {
        let t = text_of(inner);
        if t.is_empty() {
            Vec::new()
        } else {
            vec![t]
        }
    } else {
        links
    }
}

/// AO3 work metadata: `dt` with a key class, then the `dd` that follows it.
fn read_ao3_fields(src: &str, d: &mut Details) {
    static PAIR: OnceLock<Regex> = OnceLock::new();
    let pair = PAIR.get_or_init(|| {
        Regex::new(r#"(?s)<dt class="([^"]*)"[^>]*>(.*?)</dt>\s*<dd[^>]*>(.*?)(?:</dd>|<dt)"#)
            .expect("valid pattern")
    });
    for c in pair.captures_iter(src) {
        let key = c[1].split_whitespace().next().unwrap_or("").to_string();
        let values = dd_values(&c[3]);
        let first = values.first().cloned();
        match key.as_str() {
            "rating" => d.rating = first.or(d.rating.take()),
            "warning" => d.warnings = non_empty_list(values),
            "category" => d.categories = non_empty_list(values),
            "fandom" => d.fandoms = non_empty_list(values),
            "relationship" => d.relationships = non_empty_list(values),
            "character" => d.characters = non_empty_list(values),
            "freeform" => d.freeform_tags = non_empty_list(values),
            "language" => d.language = first,
            "published" => d.published = first,
            "updated" => d.updated = first,
            "status" => d.status = first,
            "words" => d.words = first,
            "chapters" => d.chapters = first,
            "comments" => d.comments = first,
            "kudos" => d.kudos = first,
            "bookmarks" => d.bookmarks = first,
            "hits" => d.hits = first,
            _ => {}
        }
    }
}

/// The AO3 summary: the paragraphs in the `summary module` block, without its heading.
fn read_ao3_summary(src: &str, d: &mut Details) {
    static DIV: OnceLock<Regex> = OnceLock::new();
    static HEAD: OnceLock<Regex> = OnceLock::new();
    static PARA: OnceLock<Regex> = OnceLock::new();
    let div = DIV.get_or_init(|| {
        Regex::new(r#"(?s)<div[^>]*class="[^"]*\bsummary\b[^"]*"[^>]*>(.*?)</div>"#)
            .expect("valid pattern")
    });
    let head = HEAD.get_or_init(|| Regex::new(r"(?s)<h\d[^>]*>.*?</h\d>").expect("valid pattern"));
    let para = PARA.get_or_init(|| Regex::new(r"(?s)<p[^>]*>(.*?)</p>").expect("valid pattern"));
    let Some(c) = div.captures(src) else { return };
    let inner = head.replace_all(&c[1], "");
    let paras: Vec<String> = para
        .captures_iter(&inner)
        .map(|p| text_of(&p[1]))
        .filter(|t| !t.is_empty())
        .collect();
    let text = if paras.is_empty() {
        text_of(&inner)
    } else {
        paras.join("\n\n")
    };
    d.summary = non_empty(text);
}

/// The FF.net grey line: "Rated: ... - language - genres - characters - Chapters: N - Words: N ...".
fn read_ffnet_line(src: &str, d: &mut Details) {
    static LINE: OnceLock<Regex> = OnceLock::new();
    let line = LINE.get_or_init(|| Regex::new(r"(?s)Rated:(.*?)</span>").expect("valid pattern"));
    let Some(c) = line.captures(src) else { return };
    let text = text_of(&c[1]);
    let mut plain: Vec<String> = Vec::new();
    for (i, seg) in text.split(" - ").map(str::trim).enumerate() {
        if i == 0 {
            d.rating = non_empty(seg.to_string());
            continue;
        }
        if let Some((key, value)) = seg.split_once(':') {
            let value = value.trim().to_string();
            match key.trim().to_ascii_lowercase().as_str() {
                "chapters" => d.chapters = non_empty(value),
                "words" => d.words = non_empty(value),
                "reviews" => d.reviews = non_empty(value),
                "favs" => d.favourites = non_empty(value),
                "follows" => d.follows = non_empty(value),
                "updated" => d.updated = non_empty(value),
                "published" => d.published = non_empty(value),
                _ => {}
            }
        } else if seg.eq_ignore_ascii_case("complete") || seg.eq_ignore_ascii_case("in-progress") {
            d.status = non_empty(seg.to_string());
        } else if !seg.is_empty() {
            plain.push(seg.to_string());
        }
    }
    // Order on the line: language, genres, characters.
    d.language = plain.first().cloned().or(d.language.take());
    d.categories = plain
        .get(1)
        .map(|g| {
            g.split('/')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect()
        })
        .and_then(non_empty_list);
    d.characters = plain.get(2).cloned().map(|c| vec![c]);
    d.fandoms = ffnet_fandoms(src);
}

/// Fandom names from the breadcrumb links to the fandom's own page.
fn ffnet_fandoms(src: &str) -> Option<Vec<String>> {
    static CRUMB: OnceLock<Regex> = OnceLock::new();
    let crumb = CRUMB.get_or_init(|| {
        Regex::new(r#"(?s)<a[^>]*href="[^"]*/(?:book|anime|movie|tv|game|comic|cartoon|play|misc)/[^"/]+/?"[^>]*>(.*?)</a>"#)
            .expect("valid pattern")
    });
    let names: Vec<String> = crumb
        .captures_iter(src)
        .map(|c| text_of(&c[1]))
        .filter(|t| !t.is_empty())
        .collect();
    non_empty_list(names)
}

/// The FF.net profile summary: the plain text block after the profile heading.
fn read_ffnet_summary(src: &str, d: &mut Details) {
    static PROFILE: OnceLock<Regex> = OnceLock::new();
    let profile = PROFILE.get_or_init(|| {
        Regex::new(r#"(?s)id="profile_top".*?<div[^>]*class="xcontrast_txt"[^>]*>([^<]+)</div>"#)
            .expect("valid pattern")
    });
    if d.summary.is_some() {
        return;
    }
    if let Some(c) = profile.captures(src) {
        d.summary = non_empty(text_of(&c[1]));
    }
}
