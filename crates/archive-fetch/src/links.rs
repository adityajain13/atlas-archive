//! Finds fic links in pasted text and checks one link. Only links to a fic on AO3 or
//! FF.net pass: a series, a user page, a bare chapter link or a look-alike host is not
//! a fic link.

use crate::Site;
use url::Url;

/// Longest input looked at. Anything longer is not a fic link.
const MAX_INPUT_LEN: usize = 2048;
/// Longest story or chapter number accepted.
const MAX_DIGITS: usize = 20;

/// The message for anything that is not a fic link.
pub const NOT_A_FIC_LINK: &str = "That is not an AO3 or FF.net fic link.";

/// A fic link that passed the checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FicRef {
    pub site: Site,
    /// The AO3 work number or the FF.net story number.
    pub number: String,
    /// The chapter in the link: 1 when it names none (AO3 has one page per work).
    pub chapter: u32,
}

impl FicRef {
    /// `ao3-123` or `ffnet-456`. Names the saved pages and the link list's key.
    pub fn key(&self) -> String {
        format!("{}-{}", self.site.as_str(), self.number)
    }

    /// The page the app loads for this fic. AO3 gives the whole work on one page.
    /// FF.net gives the chapter named here.
    pub fn page_url(&self, chapter: u32) -> String {
        match self.site {
            Site::Ao3 => format!(
                "https://archiveofourown.org/works/{}?view_full_work=true&view_adult=true",
                self.number
            ),
            Site::Ffnet => format!("https://www.fanfiction.net/s/{}/{}/", self.number, chapter),
        }
    }

    /// The canonical page, for the first load of a fic (chapter 1 on FF.net).
    pub fn canonical_url(&self) -> String {
        self.page_url(1)
    }
}

/// An FF.net author's page in its plain form, which lists each story with its summary. `None`
/// for any other address.
pub fn author_page(input: &str) -> Option<String> {
    let url = Url::parse(input.trim()).ok()?;
    let host = url.host_str()?;
    let mut parts = url.path_segments()?;
    let id = (parts.next()? == "u").then(|| parts.next())??;
    let plain = url.scheme() == "https" && url.port().is_none() && url.username().is_empty();
    if !(plain && ffnet_host(host) && is_digits(id)) {
        return None;
    }
    let host = if host.starts_with("m.") { "m" } else { "www" };
    Some(format!("https://{host}.fanfiction.net/u/{id}/"))
}

pub(crate) fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_DIGITS && s.bytes().all(|b| b.is_ascii_digit())
}

/// Hosts that count as AO3: the bare name, www and m.
pub(crate) fn ao3_host(host: &str) -> bool {
    matches!(
        host,
        "archiveofourown.org" | "www.archiveofourown.org" | "m.archiveofourown.org"
    )
}

/// Hosts that count as FF.net: the bare name, www and m.
pub(crate) fn ffnet_host(host: &str) -> bool {
    matches!(
        host,
        "fanfiction.net" | "www.fanfiction.net" | "m.fanfiction.net"
    )
}

/// Checks one link. Accepts http or https. Returns the fic facts, or the sentence to show.
pub fn parse_link(input: &str) -> Result<FicRef, &'static str> {
    let text = input.trim();
    if text.is_empty() || text.len() > MAX_INPUT_LEN {
        return Err(NOT_A_FIC_LINK);
    }
    let lower = text.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err(NOT_A_FIC_LINK);
    }
    // The URL parser drops default ports, so the typed authority is checked as well.
    let rest = lower.split_once("//").map(|(_, r)| r).unwrap_or("");
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains(':') || authority.contains('@') {
        return Err(NOT_A_FIC_LINK);
    }
    let url = Url::parse(text).map_err(|_| NOT_A_FIC_LINK)?;
    if url.port().is_some() || !url.username().is_empty() || url.password().is_some() {
        return Err(NOT_A_FIC_LINK);
    }
    let host = url.host_str().ok_or(NOT_A_FIC_LINK)?.to_ascii_lowercase();
    let segments: Vec<&str> = url.path_segments().map(|s| s.collect()).unwrap_or_default();

    if ao3_host(&host) {
        // /works/<n>, /works/<n>/chapters/<m>, and /collections/<name>/works/<n>.
        let number = match segments.as_slice() {
            ["works", n, ..] if is_digits(n) => *n,
            ["collections", _, "works", n, ..] if is_digits(n) => *n,
            _ => return Err(NOT_A_FIC_LINK),
        };
        return Ok(FicRef {
            site: Site::Ao3,
            number: number.to_string(),
            chapter: 1,
        });
    }

    if ffnet_host(&host) {
        // /s/<n> with an optional chapter and a title after it.
        return match segments.as_slice() {
            ["s", n, rest @ ..] if is_digits(n) => {
                let chapter = match rest.first() {
                    Some(c) if is_digits(c) => c.parse::<u32>().unwrap_or(1).max(1),
                    _ => 1,
                };
                Ok(FicRef {
                    site: Site::Ffnet,
                    number: n.to_string(),
                    chapter,
                })
            }
            _ => Err(NOT_A_FIC_LINK),
        };
    }

    Err(NOT_A_FIC_LINK)
}

/// Every fic link in free text, in order, without repeats. Each link is taken as a
/// whole word: a token that starts with http or https, or with a host name such as
/// `archiveofourown.org/`. Trailing punctuation is not part of a link.
pub fn find_links(text: &str) -> Vec<(FicRef, String)> {
    let mut out: Vec<(FicRef, String)> = Vec::new();
    let is_sep = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '<' | '>' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}'
            )
    };
    for token in text.split(is_sep) {
        let token = token.trim_end_matches(['.', ',', ';', ':', '!', '?']);
        if token.is_empty() {
            continue;
        }
        let lower = token.to_ascii_lowercase();
        let candidate = if lower.starts_with("http://") || lower.starts_with("https://") {
            token.to_string()
        } else if [
            "archiveofourown.org/",
            "www.archiveofourown.org/",
            "m.archiveofourown.org/",
            "fanfiction.net/",
            "www.fanfiction.net/",
            "m.fanfiction.net/",
        ]
        .iter()
        .any(|h| lower.starts_with(h))
        {
            format!("https://{token}")
        } else {
            continue;
        };
        if let Ok(link) = parse_link(&candidate) {
            if out.iter().any(|(l, _)| l.key() == link.key()) {
                continue;
            }
            out.push((link, candidate));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(input: &str) -> FicRef {
        parse_link(input).unwrap_or_else(|e| panic!("{input} should pass, got {e}"))
    }

    fn rejected(input: &str) {
        assert_eq!(
            parse_link(input),
            Err(NOT_A_FIC_LINK),
            "{input} should be rejected"
        );
    }

    #[test]
    fn author_pages_are_only_ffnet_ones_in_plain_form() {
        assert_eq!(
            author_page("https://m.fanfiction.net/u/77/A-Name?a=b").as_deref(),
            Some("https://m.fanfiction.net/u/77/")
        );
        for bad in [
            "https://www.fanfiction.net/s/77/1/",
            "https://www.fanfiction.net/u/x/",
            "https://evilfanfiction.net/u/77/",
            "http://www.fanfiction.net/u/77/",
            "https://a@www.fanfiction.net/u/77/",
        ] {
            assert_eq!(author_page(bad), None, "{bad}");
        }
    }

    #[test]
    fn ao3_works_on_every_host_and_form() {
        let plain = ok("https://archiveofourown.org/works/123456");
        assert_eq!(
            (plain.site, plain.number.as_str(), plain.chapter),
            (Site::Ao3, "123456", 1)
        );
        ok("https://www.archiveofourown.org/works/1");
        ok("https://m.archiveofourown.org/works/1");
        ok("http://archiveofourown.org/works/1?view_adult=true");
        ok("  https://archiveofourown.org/works/789/chapters/3  ");
        ok("https://archiveofourown.org/collections/some_group/works/42");
    }

    #[test]
    fn ffnet_stories_with_chapters_and_titles() {
        for host in ["fanfiction.net", "www.fanfiction.net", "m.fanfiction.net"] {
            let link = ok(&format!("https://{host}/s/10203040/1/Some-Title"));
            assert_eq!(link.site, Site::Ffnet);
            assert_eq!(link.number, "10203040");
        }
        assert_eq!(ok("https://www.fanfiction.net/s/10203040/4/").chapter, 4);
        assert_eq!(ok("https://fanfiction.net/s/1/one/").chapter, 1);
        assert_eq!(ok("http://fanfiction.net/s/9").key(), "ffnet-9");
    }

    #[test]
    fn keys_and_canonical_urls() {
        let a = ok("https://archiveofourown.org/works/77");
        assert_eq!(a.key(), "ao3-77");
        assert_eq!(
            a.canonical_url(),
            "https://archiveofourown.org/works/77?view_full_work=true&view_adult=true"
        );
        let f = ok("https://www.fanfiction.net/s/88/3/Title");
        assert_eq!(f.key(), "ffnet-88");
        assert_eq!(f.page_url(2), "https://www.fanfiction.net/s/88/2/");
        assert_eq!(f.canonical_url(), "https://www.fanfiction.net/s/88/1/");
    }

    #[test]
    fn rejects_series_users_bare_chapters_and_lookalikes() {
        rejected("https://archiveofourown.org/chapters/789");
        rejected("https://archiveofourown.org/series/12");
        rejected("https://archiveofourown.org/users/someone/works");
        rejected("https://archiveofourown.org/works/abc");
        rejected("https://archiveofourown.org.evil.com/works/1");
        rejected("https://evilarchiveofourown.org/works/1");
        rejected("https://fanfiction.net.evil.com/s/1/1/");
        rejected("https://fanfiction.net/u/1/someone");
        rejected("https://fanfiction.net/s/abc/1/");
        rejected("https://example.com/works/1");
        rejected("ftp://archiveofourown.org/works/1");
        rejected("https://archiveofourown.org:8443/works/1");
        rejected("https://user@archiveofourown.org/works/1");
        rejected("archiveofourown.org/works/1");
        rejected("");
        rejected(&format!(
            "https://archiveofourown.org/works/{}",
            "9".repeat(MAX_INPUT_LEN)
        ));
    }

    #[test]
    fn finds_links_in_pasted_text_in_order_without_repeats() {
        let text = "Two today:\nhttps://archiveofourown.org/works/11, then (https://www.fanfiction.net/s/22/2/Name).\n\
                    archiveofourown.org/works/33 and https://archiveofourown.org/works/11 again\n\
                    https://archiveofourown.org/series/4 is not one";
        let found: Vec<String> = find_links(text).into_iter().map(|(l, _)| l.key()).collect();
        assert_eq!(found, vec!["ao3-11", "ffnet-22", "ao3-33"]);
    }

    #[test]
    fn a_host_inside_a_longer_word_is_not_found() {
        assert!(find_links("xarchiveofourown.org/works/1 and evilfanfiction.net/s/1/").is_empty());
        assert!(find_links("nothing here").is_empty());
    }
}
