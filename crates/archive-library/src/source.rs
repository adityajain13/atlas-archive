//! Reads what a book says about itself: where it came from, its title and
//! author, fandoms, pairing, characters, tags and status. Pure functions.

use crate::types::{FicStatus, Site};
use regex::Regex;
use std::sync::OnceLock;

/// Where a book came from. `number` is the AO3 work or FF.net story number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub site: Site,
    pub number: Option<String>,
    pub source_url: Option<String>,
}

/// Site and story number from one URL. Image links such as `/image/...` are not identities.
pub fn parse_source_url(url: &str) -> Option<(Site, String)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^https?://(?:www\.|m\.)?(archiveofourown\.org|fanfiction\.net)/(works|s)/(\d+)(?:[/?#]|$)")
            .expect("valid pattern")
    });
    let c = re.captures(url.trim())?;
    let site = match &c[1] {
        "archiveofourown.org" if &c[2] == "works" => Site::Ao3,
        "fanfiction.net" if &c[2] == "s" => Site::Ffnet,
        _ => return None,
    };
    Some((site, c[3].to_string()))
}

/// The plain address of a story.
pub fn story_page(site: Site, number: &str) -> Option<String> {
    match site {
        Site::Ao3 => Some(format!("https://archiveofourown.org/works/{number}")),
        Site::Ffnet => Some(format!("https://www.fanfiction.net/s/{number}/1/")),
        Site::Other => None,
    }
}

/// The https link to the web page, only for the two sites we open.
pub fn is_allowed_source(url: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^https://(?:www\.|m\.)?(?:archiveofourown\.org|fanfiction\.net)/")
            .expect("valid pattern")
    });
    re.is_match(url.trim())
}

/// Identity from the candidates, in order: details page link, OPF dc:source, then OPF identifiers.
pub fn identity(candidates: &[String]) -> Identity {
    let mut first_url = None;
    for c in candidates {
        let url = c.trim();
        if url.is_empty() {
            continue;
        }
        if first_url.is_none() && url.starts_with("http") {
            first_url = Some(url.to_string());
        }
        if let Some((site, number)) = parse_source_url(url) {
            return Identity {
                site,
                number: Some(number),
                source_url: Some(url.to_string()),
            };
        }
    }
    Identity {
        site: Site::Other,
        number: None,
        source_url: first_url,
    }
}

/// A chapter title without the "12. " that download tools put in front of it. The
/// app numbers chapters itself.
pub fn chapter_label(title: &str) -> String {
    let t = tidy_title(title);
    match t.split_once(". ") {
        Some((n, rest))
            if n.len() <= 4 && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) =>
        {
            rest.to_string()
        }
        _ => t,
    }
}

/// Collapses spaces, trims the ends, and joins multiple authors with ", ".
pub fn tidy_title(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn tidy_author(s: &str) -> String {
    let t = tidy_title(s);
    let parts: Vec<String> = t
        .split(" and ")
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    parts.join(", ")
}

const PLACEHOLDER_TAGS: &[&str] = &[
    "show additional tags",
    "show warnings",
    "hide additional tags",
    "hide warnings",
];

/// Keeps tags, drops the site's button labels.
pub fn clean_tags(tags: &[String]) -> Vec<String> {
    tags.iter()
        .map(|t| tidy_title(t))
        .filter(|t| !t.is_empty())
        .filter(|t| !PLACEHOLDER_TAGS.contains(&t.to_lowercase().as_str()))
        .collect()
}

/// Breadcrumb words that name a section of a site, not a fandom.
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

/// Whether a name is a section of a site ("Anime/Manga", "TV Shows"), which holds many fandoms.
pub fn is_section(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    let name = name.strip_suffix(" crossovers").unwrap_or(&name);
    let plain: String = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" / ", "/");
    NOT_FANDOMS.contains(&plain.as_str())
}

/// Names of the fandoms. Suffixes that a site adds are dropped; a crossover
/// "A + B Crossover" gives two fandoms. An empty result means "No fandom yet".
pub fn fandom_names(raw: &[String]) -> Vec<String> {
    static PAREN: OnceLock<Regex> = OnceLock::new();
    static TRAIL: OnceLock<Regex> = OnceLock::new();
    let paren = PAREN.get_or_init(|| {
        Regex::new(
            r"\s*\((Books|Movies|TV|Comics|Video Games|Anime|Manga|Cartoons|Plays|Musicals|(?:19|20)\d\d)\)\s*$",
        )
        .expect("valid pattern")
    });
    let trail = TRAIL.get_or_init(|| {
        Regex::new(r"(?i)\s*&\s*related fandoms?\s*$|\s*-\s*all media types\s*$")
            .expect("valid pattern")
    });
    let mut out: Vec<String> = Vec::new();
    for r in raw {
        let mut name = tidy_title(r);
        // Trailing " - <Author>" (AO3 shows the creator after a dash).
        if let Some(i) = name.find(" - ") {
            name = name[..i].trim().to_string();
        }
        for _ in 0..2 {
            name = trail.replace(&name, "").trim().to_string();
            name = paren.replace(&name, "").trim().to_string();
        }
        if name.is_empty() || is_section(&name) {
            continue;
        }
        let parts: Vec<String> = match name.strip_suffix(" Crossover") {
            Some(base) if base.contains(" + ") => base
                .split(" + ")
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect(),
            _ => vec![name],
        };
        for p in parts {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&p)) {
                out.push(p);
            }
        }
    }
    out
}

/// Between two pairings of one book. A name never holds a comma: both sites use it to
/// part names.
pub const PAIRING_SEP: &str = ", ";

/// Joins pairings, each once.
fn join_pairings(all: Vec<String>) -> Option<String> {
    let mut out: Vec<String> = Vec::new();
    for p in all {
        if !p.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&p)) {
            out.push(p);
        }
    }
    (!out.is_empty()).then(|| out.join(PAIRING_SEP))
}

/// One FF.net characters string, e.g. "[Ada L., Ben K.] Cara M., Dev P.". Bracket
/// groups are pairings. Returns the names in order and the pairings, joined by [`PAIRING_SEP`].
pub fn split_ffnet_characters(s: &str) -> (Vec<String>, Option<String>) {
    static GROUP: OnceLock<Regex> = OnceLock::new();
    let group = GROUP.get_or_init(|| Regex::new(r"\[([^\]]*)\]").expect("valid pattern"));
    let mut names: Vec<String> = Vec::new();
    let mut pairings: Vec<String> = Vec::new();
    let mut last = 0;
    let outer = |text: &str, names: &mut Vec<String>| {
        names.extend(
            text.split([',', ';'])
                .map(tidy_title)
                .filter(|n| !n.is_empty()),
        );
    };
    for c in group.captures_iter(s) {
        let whole = c.get(0).expect("whole match");
        outer(&s[last..whole.start()], &mut names);
        let members: Vec<String> = c[1]
            .split([';', ','])
            .map(tidy_title)
            .filter(|m| !m.is_empty())
            .collect();
        if members.len() >= 2 {
            pairings.push(members.join(" / "));
        }
        names.extend(members);
        last = whole.end();
    }
    outer(&s[last..], &mut names);
    (names, join_pairings(pairings))
}

/// AO3: each relationship containing "/", shown as "A / B", the main one first.
/// FF.net: each bracket group in the characters string.
pub fn pairing(relationships: &[String], ffnet_pairing: Option<String>) -> Option<String> {
    if let Some(p) = ffnet_pairing {
        return Some(p);
    }
    let shown = relationships.iter().filter(|r| r.contains('/')).map(|r| {
        // AO3 adds the fandom in brackets to names that several fandoms share.
        r.split('/')
            .map(|p| match p.find(" (") {
                Some(i) if i > 0 => tidy_title(&p[..i]),
                _ => tidy_title(p),
            })
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" / ")
            .replace(',', "")
    });
    join_pairings(shown.collect())
}

/// AO3 "n/n" is finished, "n/?" or n<m is ongoing; a status naming "complete" is finished.
pub fn fic_status(ao3_chapters: Option<&str>, status: Option<&str>) -> FicStatus {
    if let Some(ch) = ao3_chapters {
        if let Some((have, total)) = ch.trim().split_once('/') {
            let have = have.trim().parse::<u32>().ok();
            let total = total.trim();
            if total == "?" {
                return FicStatus::Ongoing;
            }
            if let (Some(h), Ok(t)) = (have, total.parse::<u32>()) {
                return if h >= t && t > 0 {
                    FicStatus::Finished
                } else {
                    FicStatus::Ongoing
                };
            }
        }
    }
    if let Some(s) = status {
        let s = s.to_lowercase();
        if s.contains("complete") {
            return FicStatus::Finished;
        }
        // The PC writes "In-Progress" for a story that is still being written.
        if s.contains("in-progress") || s.contains("in progress") {
            return FicStatus::Ongoing;
        }
    }
    FicStatus::Unknown
}

/// Unix milliseconds for a date as a story page writes it: "2026-12-10", "10 Dec 2026",
/// "Dec 10, 2026", or "Dec 10" with no year, which means the last such date before `now`.
pub fn date_ms(text: &str, now: i64) -> Option<i64> {
    static ISO: OnceLock<Regex> = OnceLock::new();
    static DAY_FIRST: OnceLock<Regex> = OnceLock::new();
    static MONTH_FIRST: OnceLock<Regex> = OnceLock::new();
    let iso = ISO.get_or_init(|| Regex::new(r"(\d{4})-(\d{2})-(\d{2})").expect("valid pattern"));
    if let Some(c) = iso.captures(text) {
        let (y, m, d) = (c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?);
        return Some(days_from_civil(y, m, d) * 86_400_000);
    }
    let day_first = DAY_FIRST.get_or_init(|| {
        Regex::new(r"(?i)\b(\d{1,2})\s+(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?,?\s+(\d{4})\b")
            .expect("valid pattern")
    });
    if let Some(c) = day_first.captures(text) {
        let m = month_number(&c[2])?;
        return Some(days_from_civil(c[3].parse().ok()?, m, c[1].parse().ok()?) * 86_400_000);
    }
    let month_first = MONTH_FIRST.get_or_init(|| {
        Regex::new(r"(?i)\b(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?\s+(\d{1,2})(?:,?\s+(\d{4}))?\b")
            .expect("valid pattern")
    });
    let c = month_first.captures(text)?;
    let m = month_number(&c[1])?;
    let d: i64 = c[2].parse().ok()?;
    let days_now = now.div_euclid(86_400_000);
    let year = match c.get(3) {
        Some(y) => y.as_str().parse().ok()?,
        None => {
            let (y, _, _) = civil_from_days(days_now);
            // A date with no year that is still ahead is last year's.
            if days_from_civil(y, m, d) > days_now + 1 {
                y - 1
            } else {
                y
            }
        }
    };
    Some(days_from_civil(year, m, d) * 86_400_000)
}

fn month_number(name: &str) -> Option<i64> {
    let names = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let low = name.to_ascii_lowercase();
    names.iter().position(|m| *m == low).map(|i| i as i64 + 1)
}

/// Days since 1970-01-01 for a proleptic Gregorian date.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The year, month and day for a count of days since 1970-01-01.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// Words in a fragment of XHTML: tags removed, entities decoded.
pub fn count_words(xhtml: &str) -> i64 {
    plain_text(xhtml).split_whitespace().count() as i64
}

/// Plain text of an XHTML fragment, with tags removed and spacing tidied.
pub fn plain_text(xhtml: &str) -> String {
    static TAG: OnceLock<Regex> = OnceLock::new();
    let tag = TAG.get_or_init(|| Regex::new(r"(?s)<[^>]*>").expect("valid pattern"));
    archive_core::markup::normalize_text(&tag.replace_all(xhtml, " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_urls_accept_works_and_stories_only() {
        assert_eq!(
            parse_source_url("https://archiveofourown.org/works/12345"),
            Some((Site::Ao3, "12345".into()))
        );
        assert_eq!(
            parse_source_url("https://www.fanfiction.net/s/999/2/Title"),
            Some((Site::Ffnet, "999".into()))
        );
        assert_eq!(
            parse_source_url("https://archiveofourown.org/image/12345"),
            None
        );
        assert_eq!(parse_source_url("https://example.com/works/12345"), None);
        assert!(is_allowed_source("https://archiveofourown.org/works/1"));
        assert!(!is_allowed_source("http://archiveofourown.org/works/1"));
    }

    #[test]
    fn fandoms_drop_suffixes_and_split_crossovers() {
        let raw = vec![
            "Harbour Tales - Ada Quill".to_string(),
            "Lamp Song (Books)".to_string(),
            "Ships at Night - All Media Types".to_string(),
            "Moor Road & Related Fandoms".to_string(),
            "Movies".to_string(),
            "Blue Quay + Green Hill Crossover".to_string(),
        ];
        assert_eq!(
            fandom_names(&raw),
            vec![
                "Harbour Tales",
                "Lamp Song",
                "Ships at Night",
                "Moor Road",
                "Blue Quay",
                "Green Hill"
            ]
        );
        assert!(fandom_names(&["Movies".into()]).is_empty());
        for section in [
            "Anime/Manga",
            "TV Shows",
            "Plays / Musicals",
            "Misc",
            "Cartoons",
        ] {
            assert_eq!(
                fandom_names(&[section.into(), "Lamp Song".into()]),
                vec!["Lamp Song"],
                "{section}"
            );
        }
    }

    #[test]
    fn ffnet_characters_split_and_pair() {
        let (names, pair) = split_ffnet_characters("[Ada L., Ben K.] Cara M., Dev P.");
        assert_eq!(names, vec!["Ada L.", "Ben K.", "Cara M.", "Dev P."]);
        assert_eq!(pair.as_deref(), Some("Ada L. / Ben K."));
        let (_, two) = split_ffnet_characters("[Ada L., Ben K.] [Cara M., Dev P.]");
        assert_eq!(two.as_deref(), Some("Ada L. / Ben K., Cara M. / Dev P."));
    }

    #[test]
    fn chapter_labels_drop_a_leading_number() {
        assert_eq!(chapter_label("1. Prologue"), "Prologue");
        assert_eq!(chapter_label("12.  Chapter 12"), "Chapter 12");
        assert_eq!(chapter_label("Chapter 1 : Who"), "Chapter 1 : Who");
        assert_eq!(chapter_label("3 a.m. calls"), "3 a.m. calls");
        assert_eq!(chapter_label("7"), "7");
    }

    #[test]
    fn site_brackets_are_dropped_from_names() {
        assert_eq!(
            fandom_names(&["Lamp Song (2025)".into()]),
            vec!["Lamp Song"]
        );
        assert_eq!(
            pairing(&["Ada (Lamp Song)/Ben Kerr".into()], None).as_deref(),
            Some("Ada / Ben Kerr")
        );
    }

    #[test]
    fn pairing_and_status_rules() {
        assert_eq!(
            pairing(
                &[
                    "Ada/Ben".into(),
                    "Ada & Cara".into(),
                    "X/Y".into(),
                    "ada/ben".into()
                ],
                None
            )
            .as_deref(),
            Some("Ada / Ben, X / Y")
        );
        assert_eq!(pairing(&["Nothing".into()], None), None);
        assert_eq!(fic_status(Some("3/3"), None), FicStatus::Finished);
        assert_eq!(fic_status(Some("1/?"), None), FicStatus::Ongoing);
        assert_eq!(fic_status(Some("2/5"), None), FicStatus::Ongoing);
        assert_eq!(
            fic_status(None, Some("Status: Complete")),
            FicStatus::Finished
        );
        assert_eq!(fic_status(None, None), FicStatus::Unknown);
        assert_eq!(fic_status(None, Some("In-Progress")), FicStatus::Ongoing);
        assert_eq!(fic_status(None, Some("Complete")), FicStatus::Finished);
    }

    #[test]
    fn names_and_tags_are_tidied() {
        assert_eq!(
            tidy_author("  Ada   Quill and Ben Kerr "),
            "Ada Quill, Ben Kerr"
        );
        assert_eq!(
            clean_tags(&["Show additional tags".into(), " Slow  burn ".into()]),
            vec!["Slow burn"]
        );
        assert_eq!(count_words("<p>one <i>two</i>&amp; three</p>"), 4);
    }
}
