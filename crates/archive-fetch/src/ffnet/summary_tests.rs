use super::tests::phone;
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

fn full(grey: &str, chapters: usize) -> String {
    let options: String = (1..=chapters)
        .map(|n| {
            format!(
                "<option value=\"{n}\"{}>{n}. Part</option>",
                if n == 1 { " selected" } else { "" }
            )
        })
        .collect();
    let select = if chapters > 1 {
        format!("<select id=\"chap_select\">{options}</select>")
    } else {
        String::new()
    };
    format!(
        "<div id=\"profile_top\"><b class=\"xcontrast_txt\">Lamp Count</b> <a href=\"/u/7/\">Oren Vale</a><div class=\"xcontrast_txt\">A short summary.</div><span>Rated: Fiction  T - English - Romance - Words: 5 - {grey}</span></div>{select}<div id=\"storytext\"><p>Mara lit the lamp.</p></div>"
    )
}

// Invented dates: "now" is 2026-12-27 UTC.
const NOW: i64 = 1_798_329_600;
const RECENT: i64 = 1_796_860_800; // 2026-12-10
const OLD: i64 = 1_682_899_200; // 2023-05-01

fn full_status_of(html: &str) -> Option<String> {
    parse_at(html, NOW).unwrap().facts.status
}

#[test]
fn full_page_that_says_complete_is_complete_whatever_the_chapters() {
    let html = full(
        &format!("Published: <span data-xutime=\"{RECENT}\">Dec 10</span> - Status: Complete"),
        3,
    );
    assert_eq!(full_status_of(&html).as_deref(), Some("Complete"));
}

#[test]
fn full_page_with_several_chapters_and_no_complete_is_in_progress() {
    let html = full(
        &format!("Published: <span data-xutime=\"{OLD}\">May 1</span>"),
        2,
    );
    assert_eq!(full_status_of(&html).as_deref(), Some("In-Progress"));
}

#[test]
fn full_page_one_chapter_published_recently_is_in_progress() {
    let html = full(
        &format!("Published: <span data-xutime=\"{RECENT}\">Dec 10</span>"),
        1,
    );
    assert_eq!(full_status_of(&html).as_deref(), Some("In-Progress"));
}

#[test]
fn full_page_one_chapter_published_long_ago_is_complete() {
    let html = full(
        &format!("Published: <span data-xutime=\"{OLD}\">May 1</span>"),
        1,
    );
    assert_eq!(full_status_of(&html).as_deref(), Some("Complete"));
}

#[test]
fn full_page_one_chapter_with_no_date_is_complete() {
    let html = full("Words: 5", 1);
    assert_eq!(full_status_of(&html).as_deref(), Some("Complete"));
}

#[test]
fn full_page_one_chapter_reads_a_text_date_when_there_is_no_timestamp() {
    let html = full("Published: Dec 10", 1);
    assert_eq!(full_status_of(&html).as_deref(), Some("In-Progress"));
    let old = full("Published: May 1, 2023", 1);
    assert_eq!(full_status_of(&old).as_deref(), Some("Complete"));
}

#[test]
fn full_page_that_says_in_progress_stays_in_progress() {
    let html = full(
        &format!("Published: <span data-xutime=\"{OLD}\">May 1</span> - In-Progress"),
        1,
    );
    assert_eq!(full_status_of(&html).as_deref(), Some("In-Progress"));
}

#[test]
fn phone_page_only_trusts_complete() {
    let html = phone(
        "Rated: T, English, Romance, Words: 5, Complete",
        "Chapter 1: The Quay",
        r#"<a href="/s/5/2/">2</a>"#,
    );
    assert_eq!(
        parse_at(&html, NOW).unwrap().facts.status.as_deref(),
        Some("Complete")
    );
    let several = phone(
        "Rated: T, English, Romance, Words: 5, Updated: Dec 10",
        "Chapter 1: The Quay",
        r#"<a href="/s/5/2/">2</a>"#,
    );
    assert_eq!(parse_at(&several, NOW).unwrap().facts.status, None);
}

#[test]
fn phone_page_one_chapter_follows_the_date_when_it_can_be_read() {
    let recent = phone(
        "Rated: T, English, Romance, Words: 5, Published: Dec 10",
        "Chapter 1: The Quay",
        "",
    );
    assert_eq!(
        parse_at(&recent, NOW).unwrap().facts.status.as_deref(),
        Some("In-Progress")
    );
    let old = phone(
        "Rated: T, English, Romance, Words: 5, Published: May 1, 2023",
        "Chapter 1: The Quay",
        "",
    );
    assert_eq!(
        parse_at(&old, NOW).unwrap().facts.status.as_deref(),
        Some("Complete")
    );
    let undated = phone(
        "Rated: T, English, Romance, Words: 5",
        "Chapter 1: The Quay",
        "",
    );
    assert_eq!(parse_at(&undated, NOW).unwrap().facts.status, None);
}

#[test]
fn date_text_reads_with_and_without_a_year() {
    assert_eq!(date_text_secs("Dec 10", NOW), Some(RECENT));
    assert_eq!(date_text_secs("May 1, 2023", NOW), Some(OLD));
    // A day with no year that is still ahead is last year's.
    assert_eq!(
        date_text_secs("Dec 30", NOW),
        Some(days_from_civil(2025, 12, 30) * 86_400)
    );
    assert_eq!(date_text_secs("Someday", NOW), None);
    assert_eq!(
        civil_from_days(days_from_civil(2026, 12, 27)),
        (2026, 12, 27)
    );
}
