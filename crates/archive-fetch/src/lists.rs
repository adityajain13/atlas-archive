//! A list on a site: the person's bookmarks on AO3, their favourites on FF.net, or a series on
//! AO3. For their own lists the person signs in on the site's own page; the app only reads the
//! lists that page then shows, one page at a time.

use crate::links::{ao3_host, ffnet_host, is_digits, parse_link};
use crate::xhtml::tidy;
use crate::Site;
use archive_core::details::{series_in, SeriesPart};
use scraper::{ElementRef, Html, Selector};
use serde::Serialize;
use url::Url;

/// Where AO3 signs a person in. Someone who is signed in already is sent to their own page.
const AO3_START: &str = "https://archiveofourown.org/users/login";
/// The favourites of whoever is signed in. Anyone else is sent to the sign in page.
const FF_START: &str = "https://www.fanfiction.net/favorites/story.php";

/// One fic in a list, with what the list says about it. FF.net's list says less.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ListItem {
    /// `ao3-123` or `ffnet-456`.
    pub key: String,
    pub url: String,
    pub title: String,
    pub author: String,
    pub fandoms: Vec<String>,
    pub pairing: Option<String>,
    pub words: Option<u32>,
    /// The series the list says the work is part of (AO3).
    pub series: Vec<SeriesPart>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ListPage {
    /// The name of a series.
    pub name: Option<String>,
    pub items: Vec<ListItem>,
    /// The page after this one.
    pub next: Option<String>,
    /// How many the site says there are in all.
    pub total: Option<u32>,
    /// Entries that are not a fic the app can get: a series, a work on another site, a deleted one.
    pub others: u32,
}

/// An address the site window may open for a list, in its plain form. `None` for any other.
pub fn list_page(input: &str) -> Option<String> {
    let url = Url::parse(input.trim()).ok()?;
    let plain = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none();
    if !plain {
        return None;
    }
    let host = url.host_str()?;
    let parts: Vec<&str> = url.path_segments()?.filter(|p| !p.is_empty()).collect();
    let page = |name: &str| {
        url.query_pairs()
            .find(|(k, v)| k == name && is_digits(v))
            .map(|(_, v)| v.into_owned())
    };
    if ao3_host(host) {
        return match parts.as_slice() {
            ["users", "login"] => Some(AO3_START.into()),
            ["users", name, "bookmarks"] if is_name(name) => {
                let at = format!("https://archiveofourown.org/users/{name}/bookmarks");
                Some(match page("page") {
                    Some(n) => format!("{at}?page={n}"),
                    None => at,
                })
            }
            ["series", n] if is_digits(n) => {
                let at = format!("https://archiveofourown.org/series/{n}");
                Some(match page("page") {
                    Some(n) => format!("{at}?page={n}"),
                    None => at,
                })
            }
            _ => None,
        };
    }
    if ffnet_host(host) && parts.as_slice() == ["login.php"] {
        return Some("https://www.fanfiction.net/login.php".into());
    }
    if ffnet_host(host) && parts.as_slice() == ["favorites", "story.php"] {
        return Some(match page("p") {
            Some(n) => format!("{FF_START}?p={n}"),
            None => FF_START.into(),
        });
    }
    None
}

/// AO3 names are letters, digits and underscores.
fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Reads one page of a list. `page_url` is where it was read, and says which site it is.
pub fn read_list(html: &str, page_url: &str) -> ListPage {
    let doc = Html::parse_fragment(html);
    let base = Url::parse(page_url).ok();
    let ao3 = base.as_ref().and_then(Url::host_str).is_some_and(ao3_host);
    let series = base
        .as_ref()
        .is_some_and(|u| u.path().starts_with("/series/"));
    let mut page = if ao3 && series {
        series_works(&doc)
    } else if ao3 {
        bookmarks(&doc)
    } else {
        favourites(&doc)
    };
    // A list that links back to itself would never end.
    page.next = page
        .next
        .and_then(|href| base.as_ref()?.join(&href).ok())
        .and_then(|u| list_page(u.as_str()))
        .filter(|u| Some(u) != list_page(page_url).as_ref());
    page
}

fn bookmarks(doc: &Html) -> ListPage {
    let mut page = ListPage::default();
    for li in doc.select(&sel("li.bookmark")) {
        add_blurb(&mut page, li);
    }
    page.next = next_page(doc);
    // "1 - 20 of 345 Bookmarks by quay", or "3 Bookmarks by quay".
    page.total = doc.select(&sel("h2.heading")).find_map(|h| {
        let t = text(h);
        let before = &t[..t.find("Bookmark")?];
        number(before.rsplit("of").next().unwrap_or(before))
    });
    page
}

/// The works of a series, in its order.
fn series_works(doc: &Html) -> ListPage {
    let mut page = ListPage::default();
    for li in doc.select(&sel("li.work")) {
        add_blurb(&mut page, li);
    }
    page.next = next_page(doc);
    page.name = doc.select(&sel("h2.heading")).next().map(text);
    page.total = doc
        .select(&sel("dd.works"))
        .next()
        .and_then(|d| number(&text(d)));
    page
}

fn next_page(doc: &Html) -> Option<String> {
    doc.select(&sel(
        ".pagination li.next a[href], .pagination a[rel=\"next\"]",
    ))
    .next()
    .and_then(|a| a.value().attr("href"))
    .map(str::to_string)
}

/// One entry of an AO3 list. One that is no work the app can get is only counted.
fn add_blurb(page: &mut ListPage, li: ElementRef<'_>) {
    let heading = li.select(&sel(".heading a[href*=\"/works/\"]")).next();
    let Some((title, item)) = heading.and_then(|a| Some((a, item_of(Site::Ao3, a)?))) else {
        page.others += 1;
        return;
    };
    let authors: Vec<String> = all(li, ".heading a[rel=\"author\"]");
    let pairings = all(li, "li.relationships a.tag");
    page.items.push(ListItem {
        title: text(title),
        author: if authors.is_empty() {
            "Anonymous".into()
        } else {
            authors.join(", ")
        },
        fandoms: all(li, ".fandoms a.tag"),
        // The library shows the first pairing of a fic too.
        pairing: pairings.into_iter().find(|p| p.contains('/')),
        words: li
            .select(&sel("dd.words"))
            .next()
            .and_then(|d| number(&text(d))),
        series: li
            .select(&sel("ul.series"))
            .flat_map(|u| series_in(&u.html()))
            .collect(),
        ..item
    });
}

fn favourites(doc: &Html) -> ListPage {
    let mut page = ListPage::default();
    for row in doc.select(&sel(".favstories, tr")) {
        // A row that holds other rows is the table around them.
        if row.select(&sel("tr")).next().is_some() {
            continue;
        }
        let Some((a, item)) = row
            .select(&sel("a[href*=\"/s/\"]"))
            .filter(|a| !text(*a).is_empty())
            .find_map(|a| Some((a, item_of(Site::Ffnet, a)?)))
        else {
            continue;
        };
        if page.items.iter().any(|x| x.key == item.key) {
            continue;
        }
        let said = |name: &str| {
            row.value()
                .attr(name)
                .map(|v| tidy(&v.replace("\\'", "'")))
                .filter(|v| !v.is_empty())
        };
        let author = row.select(&sel("a[href*=\"/u/\"]")).next().map(text);
        // On the page of favourites the category is a cell of its own, after the author's.
        let category = said("data-category").or_else(|| {
            let cells: Vec<ElementRef> = row.select(&sel("td")).collect();
            let at = cells
                .iter()
                .position(|c| c.select(&sel("a[href*=\"/u/\"]")).next().is_some())?;
            let t = text(*cells.get(at + 1)?);
            (t.chars().any(char::is_alphabetic)).then_some(t)
        });
        page.items.push(ListItem {
            title: text(a),
            author: author.unwrap_or_default(),
            fandoms: category.into_iter().collect(),
            words: said("data-wordcount").and_then(|w| number(&w)),
            ..item
        });
    }
    page.next = doc
        .select(&sel("a[href*=\"story.php\"]"))
        .find(|a| {
            let t = text(*a).to_lowercase();
            t.starts_with("next") || t == "»" || t == ">"
        })
        .and_then(|a| a.value().attr("href"))
        .map(str::to_string);
    page
}

/// The key and link of the fic an anchor goes to.
fn item_of(site: Site, a: ElementRef<'_>) -> Option<ListItem> {
    let origin = match site {
        Site::Ao3 => "https://archiveofourown.org/",
        Site::Ffnet => "https://www.fanfiction.net/",
    };
    let url = Url::parse(origin)
        .ok()?
        .join(a.value().attr("href")?)
        .ok()?;
    let link = parse_link(url.as_str()).ok().filter(|l| l.site == site)?;
    Some(ListItem {
        key: link.key(),
        url: match site {
            Site::Ao3 => format!("https://archiveofourown.org/works/{}", link.number),
            Site::Ffnet => format!("https://www.fanfiction.net/s/{}/1/", link.number),
        },
        ..ListItem::default()
    })
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("valid selector")
}

fn text(e: ElementRef<'_>) -> String {
    tidy(&e.text().collect::<Vec<_>>().join(""))
}

fn all(e: ElementRef<'_>, what: &str) -> Vec<String> {
    e.select(&sel(what))
        .map(text)
        .filter(|t| !t.is_empty())
        .collect()
}

fn number(s: &str) -> Option<u32> {
    let digits: String = s.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "https://archiveofourown.org/users/quay_reader/bookmarks";

    #[test]
    fn a_page_of_bookmarks_gives_its_works_and_the_next_page() {
        let html = r##"<h2 class="heading">21 - 40 of 1,345 Bookmarks by quay_reader</h2>
        <ol class="bookmark index group">
          <li class="bookmark blurb group" id="bookmark_9"><div class="header module">
            <h4 class="heading"><a href="/works/123">Lamp Count</a> by <a rel="author" href="/users/ada/pseuds/ada">ada</a>, <a rel="author" href="/users/ben/pseuds/ben">ben</a></h4>
            <h5 class="fandoms heading"><span>Fandoms:</span> <a class="tag" href="/tags/T">Tidewatch</a>, <a class="tag" href="/tags/S">Saltroad &amp; Co</a></h5></div>
            <ul class="tags"><li class="relationships"><a class="tag" href="/tags/x">Ines &amp; Sol</a></li><li class="relationships"><a class="tag" href="/tags/y">Ines/Marlow</a></li></ul>
            <dl class="stats"><dt class="words">Words:</dt><dd class="words">12,345</dd></dl>
            <div class="own user module"><h5 class="byline heading">Bookmarked by <a href="/users/quay_reader">quay_reader</a></h5></div></li>
          <li class="bookmark blurb group"><h4 class="heading"><a href="/series/55">A Series</a></h4></li>
          <li class="bookmark blurb group"><p class="message">This has been deleted, sorry!</p></li>
          <li class="bookmark blurb group"><h4 class="heading"><a href="/collections/lights/works/124">No Name</a> by Anonymous</h4></li>
        </ol>
        <ol class="pagination actions"><li class="previous"><a rel="prev" href="/users/quay_reader/bookmarks?page=1">Previous</a></li><li class="next"><a rel="next" href="/users/quay_reader/bookmarks?page=3">Next</a></li></ol>"##;
        let p = read_list(html, &format!("{HOME}?page=2"));
        assert_eq!(p.total, Some(1345));
        assert_eq!(p.others, 2);
        assert_eq!(p.next.as_deref(), Some(format!("{HOME}?page=3").as_str()));
        assert_eq!(
            p.items[0],
            ListItem {
                key: "ao3-123".into(),
                url: "https://archiveofourown.org/works/123".into(),
                title: "Lamp Count".into(),
                author: "ada, ben".into(),
                fandoms: vec!["Tidewatch".into(), "Saltroad & Co".into()],
                pairing: Some("Ines/Marlow".into()),
                words: Some(12345),
                series: vec![],
            }
        );
        assert_eq!(
            (p.items[1].key.as_str(), p.items[1].author.as_str()),
            ("ao3-124", "Anonymous")
        );
        let last = read_list(
            "<h2 class=\"heading\">3 Bookmarks by quay_reader</h2>",
            HOME,
        );
        assert_eq!((last.total, last.next), (Some(3), None));
    }

    #[test]
    fn a_series_gives_its_works_in_order_with_their_parts() {
        let html = r##"<h2 class="heading">Harbour Lights</h2><dl class="series meta group"><dt>Stats:</dt><dd><dl class="stats"><dt class="works">Works:</dt><dd class="works">2</dd></dl></dd></dl>
        <ul class="series work index group">
          <li id="work_12" class="work blurb group"><h4 class="heading"><a href="/works/12">First Bell</a> by <a rel="author" href="/users/ada">ada</a></h4>
            <ul class="series"><li>Part <strong>1</strong> of <a href="/series/77">Harbour Lights</a></li><li>Part <strong>3</strong> of <a href="/series/78">Side &amp; Back</a></li></ul>
            <dl class="stats"><dd class="words">900</dd></dl></li>
          <li id="work_13" class="work blurb group"><h4 class="heading"><a href="/works/13">Second Bell</a> by <a rel="author" href="/users/ada">ada</a></h4>
            <ul class="series"><li>Part <strong>2</strong> of <a href="/series/77">Harbour Lights</a></li></ul></li></ul>"##;
        let p = read_list(html, "https://archiveofourown.org/series/77");
        assert_eq!(p.name.as_deref(), Some("Harbour Lights"));
        assert_eq!((p.total, p.others, p.next), (Some(2), 0, None));
        let parts: Vec<_> = p
            .items
            .iter()
            .flat_map(|i| {
                i.series
                    .iter()
                    .map(|s| (i.key.as_str(), s.name.as_str(), s.part))
            })
            .collect();
        assert_eq!(
            parts,
            [
                ("ao3-12", "Harbour Lights", 1),
                ("ao3-12", "Side & Back", 3),
                ("ao3-13", "Harbour Lights", 2)
            ]
        );
    }

    #[test]
    fn favourites_are_read_from_their_page_and_from_a_profile() {
        let table = r##"<table><tr><th>Story</th><th>Author</th></tr>
          <tr><td><a href="/s/77/1/Quay-Ledger">Quay Ledger</a></td><td><a href="/u/5/ila">ila</a></td><td>Tidewatch</td><td>12-30-2020</td></tr>
          <tr><td><a href="//www.fanfiction.net/s/78/1/Two">Two</a></td><td><a href="/u/6/oren">oren</a></td><td>12-30-2021</td></tr></table>
          <a href="/favorites/story.php?p=1">1</a> <a href="/favorites/story.php?p=2">Next &raquo;</a>"##;
        let p = read_list(table, FF_START);
        assert_eq!(p.items.len(), 2);
        assert_eq!(p.items[0].key, "ffnet-77");
        assert_eq!(p.items[0].url, "https://www.fanfiction.net/s/77/1/");
        assert_eq!(p.items[0].author, "ila");
        assert_eq!(p.items[0].fandoms, ["Tidewatch"]);
        assert!(p.items[1].fandoms.is_empty(), "a date is no fandom");
        assert_eq!(
            p.next.as_deref(),
            Some("https://www.fanfiction.net/favorites/story.php?p=2")
        );

        let profile = r##"<div class="z-list favstories" data-category="Tidewatch" data-storyid="79" data-title="It\'s Late" data-wordcount="54321"><a class="stitle" href="/s/79/1/It-s-Late"><img src="x">It's Late</a> <a href="/s/79/9/It-s-Late"><span class="icon"></span></a> by <a href="/u/7/sol">sol</a> <a class="reviews" href="/r/79/">reviews</a></div>"##;
        let p = read_list(profile, "https://www.fanfiction.net/u/5/ila");
        assert_eq!(p.items[0].title, "It's Late");
        assert_eq!(p.items[0].author, "sol");
        assert_eq!(p.items[0].words, Some(54321));
        assert_eq!(p.next, None);
    }

    #[test]
    fn only_the_pages_of_a_list_may_open() {
        for good in [
            "https://archiveofourown.org/users/login",
            "https://archiveofourown.org/series/77?page=2",
            "https://archiveofourown.org/users/quay_reader/bookmarks?page=12",
            "https://www.fanfiction.net/favorites/story.php?p=2",
            "https://www.fanfiction.net/login.php",
        ] {
            assert_eq!(list_page(good).as_deref(), Some(good));
        }
        for bad in [
            "http://archiveofourown.org/users/login",
            "https://archiveofourown.org/users/quay/edit",
            "https://archiveofourown.org/series/77/edit",
            "https://archiveofourown.org/users/logout",
            "https://archiveofourown.org.evil.com/users/login",
            "https://www.fanfiction.net/account/settings.php",
            "https://user@www.fanfiction.net/favorites/story.php",
        ] {
            assert_eq!(list_page(bad), None, "{bad}");
        }
        assert_eq!(
            list_page("https://archiveofourown.org/users/a/bookmarks?page=2&x=y").as_deref(),
            Some("https://archiveofourown.org/users/a/bookmarks?page=2")
        );
        // A next link to the same page is no next page.
        let same = r#"<ol class="pagination"><li class="next"><a href="/users/a/bookmarks?page=2">Next</a></li></ol>"#;
        assert_eq!(
            read_list(same, "https://archiveofourown.org/users/a/bookmarks?page=2").next,
            None
        );
    }
}
