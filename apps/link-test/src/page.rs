//! Reads the result of `read_page.js`. The page is untrusted, so the result is parsed strictly:
//! unknown fields, wrong types or oversized input all come back as `Kind::Other`.

use crate::nav;
use serde::Deserialize;
use url::Url;

/// Largest result we accept from the page.
const MAX_RESULT_BYTES: usize = 16 * 1024;
const MAX_WORDS: f64 = 100_000_000.0;
const MAX_CHAPTERS: f64 = 10_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Check,
    Login,
    Adult,
    Blocked,
    Missing,
    Fic,
    Other,
}

/// What the page showed, as counts and yes/no facts.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub kind: Kind,
    pub chapters: Option<u32>,
    pub words: u64,
    /// The EPUB link, only when it is an https AO3 download.
    pub epub: Option<Url>,
    pub signed_in: Option<bool>,
}

impl Page {
    pub fn other() -> Page {
        Page {
            kind: Kind::Other,
            chapters: None,
            words: 0,
            epub: None,
            signed_in: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    kind: String,
    chapters: Option<f64>,
    words: f64,
    epub: Option<String>,
    #[serde(rename = "signedIn")]
    signed_in: Option<bool>,
}

fn kind_of(name: &str) -> Option<Kind> {
    Some(match name {
        "check" => Kind::Check,
        "login" => Kind::Login,
        "adult" => Kind::Adult,
        "blocked" => Kind::Blocked,
        "missing" => Kind::Missing,
        "fic" => Kind::Fic,
        "other" => Kind::Other,
        _ => return None,
    })
}

/// Parses the JSON that `read_page.js` returned. Anything malformed is `Kind::Other`.
pub fn parse(json: &str) -> Page {
    if json.len() > MAX_RESULT_BYTES {
        return Page::other();
    }
    let raw: Raw = match serde_json::from_str(json) {
        Ok(raw) => raw,
        Err(_) => return Page::other(),
    };
    let Some(kind) = kind_of(&raw.kind) else {
        return Page::other();
    };
    if !raw.words.is_finite() || raw.words < 0.0 {
        return Page::other();
    }
    let words = raw.words.min(MAX_WORDS).round() as u64;
    let chapters = raw.chapters.and_then(|c| {
        if c.is_finite() {
            Some(c.clamp(0.0, MAX_CHAPTERS).round() as u32)
        } else {
            None
        }
    });
    // A bad EPUB link only costs the download button, not the whole result.
    let epub = raw
        .epub
        .as_deref()
        .and_then(|s| Url::parse(s).ok())
        .filter(nav::is_epub_url);
    Page {
        kind,
        chapters,
        words,
        epub,
        signed_in: raw.signed_in,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIC: &str = r#"{"kind":"fic","chapters":3,"words":1250,"epub":"https://archiveofourown.org/downloads/1/a.epub","signedIn":false}"#;

    #[test]
    fn parses_a_good_fic_result() {
        let page = parse(FIC);
        assert_eq!(page.kind, Kind::Fic);
        assert_eq!(page.chapters, Some(3));
        assert_eq!(page.words, 1250);
        assert_eq!(page.signed_in, Some(false));
        assert_eq!(
            page.epub.map(|u| u.to_string()).as_deref(),
            Some("https://archiveofourown.org/downloads/1/a.epub")
        );
    }

    #[test]
    fn every_kind_name_is_read() {
        for (name, kind) in [
            ("check", Kind::Check),
            ("login", Kind::Login),
            ("adult", Kind::Adult),
            ("blocked", Kind::Blocked),
            ("missing", Kind::Missing),
            ("fic", Kind::Fic),
            ("other", Kind::Other),
        ] {
            let json = format!(
                r#"{{"kind":"{name}","chapters":null,"words":0,"epub":null,"signedIn":null}}"#
            );
            assert_eq!(parse(&json).kind, kind);
        }
    }

    #[test]
    fn unknown_fields_make_the_result_other() {
        let json =
            r#"{"kind":"fic","chapters":1,"words":5,"epub":null,"signedIn":null,"text":"secret"}"#;
        assert_eq!(parse(json).kind, Kind::Other);
        let json =
            r#"{"kind":"fic","chapters":1,"words":5,"epub":null,"signedIn":null,"cookie":"x"}"#;
        assert_eq!(parse(json).kind, Kind::Other);
    }

    #[test]
    fn unknown_kind_and_wrong_types_are_other() {
        for json in [
            r#"{"kind":"shell","chapters":null,"words":0,"epub":null,"signedIn":null}"#,
            r#"{"kind":"fic","chapters":null,"words":"12","epub":null,"signedIn":null}"#,
            r#"{"kind":"fic","chapters":null,"words":true,"epub":null,"signedIn":null}"#,
            r#"{"kind":"fic","chapters":"3","words":1,"epub":null,"signedIn":null}"#,
            r#"{"kind":"fic","chapters":null,"words":1,"epub":null,"signedIn":"yes"}"#,
            r#"{"kind":5,"chapters":null,"words":0,"epub":null,"signedIn":null}"#,
            r#"["fic"]"#,
            r#"null"#,
            r#""fic""#,
            r#"{"kind":"fic","chapters":null,"words":-4,"epub":null,"signedIn":null}"#,
            r#"{"kind":"fic"}"#,
            r#"not json"#,
            r#""#,
        ] {
            assert_eq!(parse(json).kind, Kind::Other, "{json} should be other");
        }
    }

    #[test]
    fn counts_are_clamped() {
        let json = r#"{"kind":"fic","chapters":1e12,"words":1e15,"epub":null,"signedIn":null}"#;
        let page = parse(json);
        assert_eq!(page.chapters, Some(10_000));
        assert_eq!(page.words, 100_000_000);
        let json = r#"{"kind":"fic","chapters":-3,"words":0,"epub":null,"signedIn":null}"#;
        assert_eq!(parse(json).chapters, Some(0));
    }

    #[test]
    fn bad_epub_links_are_dropped_not_fatal() {
        for epub in [
            "https://archiveofourown.org.evil.com/downloads/1/a.epub",
            "http://archiveofourown.org/downloads/1/a.epub",
            "javascript:alert(1)",
            "https://archiveofourown.org/works/1/a.epub",
            "https://archiveofourown.org/downloads/1/a.html",
            "not a url",
        ] {
            let json = format!(
                r#"{{"kind":"fic","chapters":1,"words":9,"epub":"{epub}","signedIn":true}}"#
            );
            let page = parse(&json);
            assert_eq!(page.kind, Kind::Fic);
            assert_eq!(page.epub, None, "{epub} should be dropped");
        }
    }

    #[test]
    fn oversized_results_are_other() {
        let padding = "x".repeat(MAX_RESULT_BYTES);
        let json = format!(
            r#"{{"kind":"fic","chapters":1,"words":1,"epub":"{padding}","signedIn":null}}"#
        );
        assert_eq!(parse(&json).kind, Kind::Other);
    }
}
