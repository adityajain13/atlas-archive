//! Allow lists for the site window. The rules are checked on every navigation and before a download.

use url::Url;

const AO3_DOMAIN: &str = "archiveofourown.org";
const FF_DOMAIN: &str = "fanfiction.net";

/// True when `host` is `domain` or one of its subdomains.
pub fn host_is(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn plain_https(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
}

/// Sites the test window may open: AO3 and FF.net, with their subdomains, over https only.
pub fn allowed_navigation(url: &Url) -> bool {
    if !plain_https(url) {
        return false;
    }
    match url.host_str() {
        Some(host) => host_is(host, AO3_DOMAIN) || host_is(host, FF_DOMAIN),
        None => false,
    }
}

/// True for an https EPUB download on AO3 (or a subdomain) under `/downloads/`, ending in `.epub`.
pub fn is_epub_url(url: &Url) -> bool {
    if !plain_https(url) {
        return false;
    }
    let on_ao3 = url.host_str().is_some_and(|h| host_is(h, AO3_DOMAIN));
    on_ao3 && url.path().starts_with("/downloads/") && url.path().ends_with(".epub")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn allows_both_sites_and_subdomains() {
        assert!(allowed_navigation(&u(
            "https://archiveofourown.org/works/1"
        )));
        assert!(allowed_navigation(&u("https://www.archiveofourown.org/")));
        assert!(allowed_navigation(&u("https://m.fanfiction.net/s/1/2/")));
        assert!(allowed_navigation(&u("https://fanfiction.net/s/1/")));
    }

    #[test]
    fn blocks_lookalikes_other_sites_and_bad_schemes() {
        assert!(!allowed_navigation(&u(
            "https://archiveofourown.org.evil.com/"
        )));
        assert!(!allowed_navigation(&u("https://evilfanfiction.net/")));
        assert!(!allowed_navigation(&u("https://xarchiveofourown.org/")));
        assert!(!allowed_navigation(&u("https://example.com/")));
        assert!(!allowed_navigation(&u("http://archiveofourown.org/")));
        assert!(!allowed_navigation(&u("javascript:void(0)")));
        assert!(!allowed_navigation(&u("about:blank")));
        assert!(!allowed_navigation(&u("https://archiveofourown.org:8443/")));
        assert!(!allowed_navigation(&u("https://u@archiveofourown.org/")));
    }

    #[test]
    fn epub_url_must_be_ao3_downloads_epub() {
        assert!(is_epub_url(&u(
            "https://archiveofourown.org/downloads/1/a.epub"
        )));
        assert!(is_epub_url(&u(
            "https://download.archiveofourown.org/downloads/1/a.epub"
        )));
        assert!(!is_epub_url(&u("https://archiveofourown.org/works/1.epub")));
        assert!(!is_epub_url(&u(
            "https://archiveofourown.org/downloads/1/a.pdf"
        )));
        assert!(!is_epub_url(&u(
            "https://fanfiction.net/downloads/1/a.epub"
        )));
        assert!(!is_epub_url(&u(
            "https://archiveofourown.org.evil.com/downloads/1/a.epub"
        )));
        assert!(!is_epub_url(&u(
            "http://archiveofourown.org/downloads/1/a.epub"
        )));
        assert!(is_epub_url(&u(
            "https://archiveofourown.org/downloads/1/a.epub?x=1#y"
        )));
    }

    #[test]
    fn host_is_respects_label_boundaries() {
        assert!(host_is("archiveofourown.org", "archiveofourown.org"));
        assert!(host_is("a.b.archiveofourown.org", "archiveofourown.org"));
        assert!(!host_is("barchiveofourown.org", "archiveofourown.org"));
        assert!(!host_is("archiveofourown.org.x", "archiveofourown.org"));
    }
}
