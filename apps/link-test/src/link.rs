//! Validates the links a person pastes. Only https links to a fic on AO3 or FF.net pass.

use url::Url;

/// The message shown for anything that is not a fic link.
pub const NOT_A_FIC_LINK: &str = "That is not an AO3 or FF.net fic link.";

/// Longest input we look at. Anything longer is not a fic link.
const MAX_INPUT_LEN: usize = 2048;
/// Longest fic or chapter number we accept.
const MAX_DIGITS: usize = 20;

const AO3_HOST: &str = "archiveofourown.org";
const FF_HOSTS: [&str; 3] = ["fanfiction.net", "www.fanfiction.net", "m.fanfiction.net"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    Ao3,
    FfNet,
}

impl Site {
    pub fn label(self) -> &'static str {
        match self {
            Site::Ao3 => "AO3",
            Site::FfNet => "FF.net",
        }
    }
}

/// A link that passed validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FicLink {
    pub site: Site,
    /// Host as typed, lowercased, for example `m.fanfiction.net`.
    pub host: String,
    /// The fic number.
    pub number: String,
    /// The chapter in the link. 1 when the link names none.
    pub chapter: u32,
    /// The link as typed, parsed.
    pub url: Url,
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_DIGITS && s.bytes().all(|b| b.is_ascii_digit())
}

/// Checks a pasted link. Returns the fic facts, or the message to show.
pub fn parse_fic_link(input: &str) -> Result<FicLink, &'static str> {
    let text = input.trim();
    if text.is_empty() || text.len() > MAX_INPUT_LEN {
        return Err(NOT_A_FIC_LINK);
    }
    // The URL parser drops default ports, so look at the typed authority too.
    let lower = text.to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").ok_or(NOT_A_FIC_LINK)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains(':') || authority.contains('@') {
        return Err(NOT_A_FIC_LINK);
    }
    let url = Url::parse(text).map_err(|_| NOT_A_FIC_LINK)?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err(NOT_A_FIC_LINK);
    }
    let host = url.host_str().ok_or(NOT_A_FIC_LINK)?.to_string();
    let segments: Vec<&str> = url.path_segments().map(|s| s.collect()).unwrap_or_default();

    if host == AO3_HOST {
        if segments.len() >= 2 && segments[0] == "works" && is_digits(segments[1]) {
            return Ok(FicLink {
                site: Site::Ao3,
                host,
                number: segments[1].to_string(),
                chapter: 1,
                url,
            });
        }
        return Err(NOT_A_FIC_LINK);
    }

    if FF_HOSTS.contains(&host.as_str()) {
        if segments.len() >= 2 && segments[0] == "s" && is_digits(segments[1]) {
            let chapter = match segments.get(2) {
                Some(c) if is_digits(c) => c.parse::<u32>().unwrap_or(1).max(1),
                _ => 1,
            };
            return Ok(FicLink {
                site: Site::FfNet,
                host,
                number: segments[1].to_string(),
                chapter,
                url,
            });
        }
        return Err(NOT_A_FIC_LINK);
    }

    Err(NOT_A_FIC_LINK)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(input: &str) -> FicLink {
        parse_fic_link(input).unwrap_or_else(|e| panic!("{input} should pass, got {e}"))
    }

    fn rejected(input: &str) {
        assert_eq!(
            parse_fic_link(input),
            Err(NOT_A_FIC_LINK),
            "{input} should be rejected"
        );
    }

    #[test]
    fn accepts_ao3_works() {
        let link = ok("https://archiveofourown.org/works/123456");
        assert_eq!(link.site, Site::Ao3);
        assert_eq!(link.number, "123456");
        assert_eq!(link.chapter, 1);
        ok("https://archiveofourown.org/works/123456/chapters/789");
        ok("  https://archiveofourown.org/works/1?view_adult=true  ");
    }

    #[test]
    fn accepts_ffnet_stories_on_all_three_hosts() {
        for host in ["fanfiction.net", "www.fanfiction.net", "m.fanfiction.net"] {
            let link = ok(&format!("https://{host}/s/10203040/1/Some-Title"));
            assert_eq!(link.site, Site::FfNet);
            assert_eq!(link.number, "10203040");
            assert_eq!(link.chapter, 1);
            assert_eq!(link.host, host);
        }
        assert_eq!(ok("https://www.fanfiction.net/s/10203040/4/").chapter, 4);
        // Text after the story number is not a chapter number, so the chapter stays 1.
        assert_eq!(ok("https://fanfiction.net/s/1/one/").chapter, 1);
    }

    #[test]
    fn rejects_lookalike_hosts() {
        rejected("https://archiveofourown.org.evil.com/works/1");
        rejected("https://evilarchiveofourown.org/works/1");
        rejected("https://fanfiction.net.evil.com/s/1/1/");
        rejected("https://xfanfiction.net/s/1/1/");
        rejected("https://www.archiveofourown.org/works/1");
        rejected("https://evil.com/archiveofourown.org/works/1");
    }

    #[test]
    fn rejects_http_and_other_schemes() {
        rejected("http://archiveofourown.org/works/1");
        rejected("javascript:alert(1)");
        rejected("file:///works/1");
        rejected("archiveofourown.org/works/1");
        rejected("");
        rejected("   ");
    }

    #[test]
    fn rejects_userinfo_and_ports() {
        rejected("https://user@archiveofourown.org/works/1");
        rejected("https://user:pw@archiveofourown.org/works/1");
        rejected("https://archiveofourown.org@evil.com/works/1");
        rejected("https://archiveofourown.org:8443/works/1");
        rejected("https://archiveofourown.org:443/works/1");
        rejected("https://fanfiction.net:444/s/1/1/");
    }

    #[test]
    fn rejects_wrong_paths_and_non_numbers() {
        rejected("https://archiveofourown.org/");
        rejected("https://archiveofourown.org/works/");
        rejected("https://archiveofourown.org/works/abc");
        rejected("https://archiveofourown.org/works/12ab");
        rejected("https://archiveofourown.org/works/%31");
        rejected("https://archiveofourown.org/tags/123");
        rejected("https://archiveofourown.org/works/123456789012345678901234");
        rejected("https://fanfiction.net/u/1234/");
        rejected("https://fanfiction.net/s/");
        rejected("https://fanfiction.net/s/12x/1/");
    }

    #[test]
    fn rejects_other_sites() {
        rejected("https://example.com/works/1");
        rejected("https://wattpad.com/s/1");
        rejected("not a link at all");
    }

    #[test]
    fn rejects_input_that_is_too_long() {
        let long = format!("https://archiveofourown.org/works/1{}", "0".repeat(3000));
        rejected(&long);
    }
}
