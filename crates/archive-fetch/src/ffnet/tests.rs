use super::*;

pub(super) fn phone(facts: &str, heading: &str, nav: &str) -> String {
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
    let f =
        facts_of("Rated: T - English - Mara V., Drama Kerr - Chapters: 1 - Words: 900 - Complete");
    assert!(f.categories.is_empty());
    assert_eq!(f.characters, vec!["Mara V., Drama Kerr"]);
    assert_eq!(f.status.as_deref(), Some("Complete"));
}

#[test]
fn no_genres_and_hyphenated_names() {
    let f = facts_of(
        "Rated: K+ - English - Jean-Luc P., Anne-Marie D. - Chapters: 2 - Words: 40 - In-Progress",
    );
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
    let f =
        facts_of("Rated: T - English - Romance - Words: 300 - Published: Jan 4 - Status: Complete");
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
    for (path, section) in [
        ("anime", "Anime/Manga"),
        ("cartoon", "Cartoons"),
        ("tv", "TV Shows"),
    ] {
        let page = Html::parse_document(&format!(
            "<div id=\"pre_story_links\"><a href=\"/{path}/\">{section}</a> &gt; <a href=\"/{path}/Lamp-Song/\">Lamp Song</a></div>"
        ));
        assert_eq!(fandoms(&page), vec!["Lamp Song"], "{section}");
    }
}
