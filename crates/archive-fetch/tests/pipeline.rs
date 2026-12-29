//! Whole-pipeline tests: saved markup in, EPUB out, then the normal library import. The pages are
//! invented fixtures written in the sites' markup. No test loads a real page.

use archive_core::epub::Epub;
use archive_fetch::session::{Clock, FetchStep, Fetcher};
use archive_fetch::{ao3, epub, ffnet, saved, Site};
use archive_library::{FicDetail, ImportOutcome, Library};
use scraper::Html;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");

fn fixture(name: &str) -> String {
    fs::read_to_string(format!("{FIXTURES}{name}")).expect("fixture exists")
}

/// A scratch folder removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("atlas-fetch-{name}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Words of an XHTML or plain text, joined with single spaces.
fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// All the text of an EPUB's chapter files, in spine order.
fn book_text(bytes: &[u8]) -> String {
    let book = Epub::open(bytes).unwrap();
    let mut parts = Vec::new();
    for ch in &book.chapters {
        let entry = book.entry(&ch.path).unwrap();
        let html = String::from_utf8_lossy(&entry.data).into_owned();
        let doc = Html::parse_document(&html);
        parts.push(doc.root_element().text().collect::<Vec<_>>().join(" "));
    }
    norm(&parts.join(" "))
}

/// Imports one EPUB into a fresh library and returns the library and the book's id.
fn import(scratch: &Scratch, epub_bytes: &[u8]) -> (Library, i64) {
    let lib = Library::open(scratch.path("library")).unwrap();
    let src = scratch.path("incoming.epub");
    fs::write(&src, epub_bytes).unwrap();
    let outcomes = lib.import(1, &[src], &mut |_| {}, &AtomicBool::new(false));
    match outcomes.first() {
        Some(ImportOutcome::Added { fic_id, .. }) => (lib, *fic_id),
        other => panic!("the book was not added: {other:?}"),
    }
}

fn detail(lib: &Library, id: i64) -> FicDetail {
    lib.get_fic(id).unwrap()
}

/// The clean copy's text, read back from the library.
fn clean_copy_text(lib: &Library, id: i64) -> String {
    let bytes = fs::read(lib.clean_path(id).unwrap()).unwrap();
    book_text(&bytes)
}

fn ao3_page(facts: &str, work: &str) -> String {
    format!("{facts}\n{work}")
}

fn clock_at(unix: u64) -> Clock {
    Clock {
        at: Instant::now(),
        unix,
    }
}

#[test]
fn ao3_multi_chapter_work_goes_through_the_library() {
    let scratch = Scratch::new("ao3-multi");
    let html = ao3_page(
        &fixture("ao3_multi_facts.html"),
        &fixture("ao3_multi_work.html"),
    );
    let fic = ao3::parse(&html, "9001").unwrap();
    assert_eq!(fic.title, "Salt on the Lamps");
    assert_eq!(fic.authors, vec!["Ada Quill", "Ben Kerr"]);
    assert_eq!(fic.chapters.len(), 2);
    assert_eq!(fic.chapters[0].heading, "Chapter 1: The Count");

    let bytes = epub::build(&fic, "2027-01-01T00:00:00Z").unwrap();
    let names: Vec<String> = Epub::open(&bytes)
        .unwrap()
        .entries
        .iter()
        .map(|e| e.name.clone())
        .collect();
    assert_eq!(names[0], "mimetype");
    assert!(names.iter().any(|n| n == "OEBPS/nav.xhtml"));
    assert!(names.iter().any(|n| n == "OEBPS/toc.ncx"));

    let (lib, id) = import(&scratch, &bytes);
    let d = detail(&lib, id);
    assert_eq!(d.fic.title, "Salt on the Lamps");
    assert_eq!(d.fic.author, "Ada Quill, Ben Kerr");
    let fandoms: Vec<&str> = d.fic.fandoms.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(fandoms, vec!["Lamp Song", "Blue Quay"]);
    assert_eq!(
        d.fic.pairing.as_deref(),
        Some("Mara Vale / Oren Tice, Mara Vale / Ines")
    );
    assert_eq!(d.fic.fic_status, archive_library::FicStatus::Ongoing);
    assert_eq!(d.fic.chapters, 2);
    assert_eq!(
        d.source_url.as_deref(),
        Some("https://archiveofourown.org/works/9001")
    );
    assert_eq!(d.rating.as_deref(), Some("Teen And Up Audiences"));
    assert_eq!(d.language.as_deref(), Some("English"));
    assert!(
        d.characters.contains(&"Ines (Blue Quay)".to_string()),
        "{:?}",
        d.characters
    );
    assert!(d.tags.contains(&"Slow Burn".to_string()), "{:?}", d.tags);
    assert!(d
        .summary
        .as_deref()
        .unwrap_or("")
        .contains("Mara counts the lamps"));
    let titles: Vec<&str> = d.chapter_list.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(
        titles,
        vec!["Chapter 1: The Count", "Chapter 2: The Tide Table"]
    );

    // Notes are cut from the clean copy, and the story is kept word for word.
    assert!(d.cut_count >= 4, "cuts: {}", d.cut_count);
    let clean = clean_copy_text(&lib, id);
    for note in [
        "A short note before the first chapter",
        "Please leave a comment",
        "Thank you for reading",
        "Written for an invented swap",
    ] {
        assert!(!clean.contains(note), "note kept in clean copy: {note}");
    }
    for ch in &fic.chapters {
        assert!(
            clean.contains(&norm(&ch.story_text)),
            "story lost in {}",
            ch.heading
        );
    }
}

#[test]
fn ao3_single_chapter_anonymous_work_with_no_fandom() {
    let scratch = Scratch::new("ao3-single");
    let html = ao3_page(
        &fixture("ao3_single_facts.html"),
        &fixture("ao3_single_work.html"),
    );
    let fic = ao3::parse(&html, "77").unwrap();
    assert_eq!(fic.authors, vec!["Anonymous"]);
    assert_eq!(fic.chapters.len(), 1);
    let bytes = epub::build(&fic, "2027-01-01T00:00:00Z").unwrap();
    let (lib, id) = import(&scratch, &bytes);
    let d = detail(&lib, id);
    assert_eq!(d.fic.author, "Anonymous");
    let fandoms: Vec<&str> = d.fic.fandoms.iter().map(|f| f.name.as_str()).collect();
    assert!(fandoms.is_empty());
    assert_eq!(d.fic.chapters, 1);
    assert_eq!(d.fic.fic_status, archive_library::FicStatus::Finished);
    assert!(!clean_copy_text(&lib, id).contains("An invented note for the single chapter"));
    assert!(clean_copy_text(&lib, id).contains("The lanterns on the north pier"));
}

fn ffnet_url(chapter: u32) -> String {
    format!("https://www.fanfiction.net/s/5550001/{chapter}/")
}

#[test]
fn ffnet_fic_is_fetched_page_by_page_and_imported() {
    let scratch = Scratch::new("ffnet-flow");
    let mut f = Fetcher::new(scratch.path("saved"), scratch.path("incoming"), 5);
    let c0 = clock_at(1_800_000_000);
    let s1 = f
        .begin(
            "https://www.fanfiction.net/s/5550001/1/Blue-Quay-Nights",
            c0,
        )
        .unwrap();
    assert_eq!(s1.next_url.as_deref(), Some(ffnet_url(1).as_str()));
    assert_eq!(s1.wait_ms, 0);
    assert_eq!(s1.done, 0);

    let s2 = f
        .page(
            "ffnet-5550001",
            &ffnet_url(1),
            &fixture("ffnet_ch1.html"),
            c0,
        )
        .unwrap();
    assert_eq!(s2.next_url.as_deref(), Some(ffnet_url(2).as_str()));
    assert!((4_000..=7_000).contains(&s2.wait_ms), "wait {}", s2.wait_ms);
    assert_eq!((s2.done, s2.total), (1, Some(2)));
    assert_eq!(s2.title.as_deref(), Some("Blue Quay Nights"));

    let s3 = f
        .page(
            "ffnet-5550001",
            &ffnet_url(2),
            &fixture("ffnet_ch2.html"),
            c0,
        )
        .unwrap();
    let path = PathBuf::from(s3.finished.clone().expect("finished"));
    assert!(s3.next_url.is_none());
    assert!(path.exists(), "{}", path.display());
    assert!(
        !scratch.path("saved/ffnet-5550001").exists(),
        "saved pages are deleted once the book is written"
    );

    let bytes = fs::read(&path).unwrap();
    let (lib, id) = import(&scratch, &bytes);
    let d = detail(&lib, id);
    assert_eq!(d.fic.title, "Blue Quay Nights");
    assert_eq!(d.fic.author, "Ada Quill");
    let fandoms: Vec<&str> = d.fic.fandoms.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(fandoms, vec!["Lamp Song"]);
    assert_eq!(d.fic.pairing.as_deref(), Some("Mara V. / Oren T."));
    assert_eq!(d.fic.fic_status, archive_library::FicStatus::Finished);
    assert_eq!(d.fic.chapters, 2);
    assert_eq!(
        d.source_url.as_deref(),
        Some("https://www.fanfiction.net/s/5550001/1/")
    );
    assert_eq!(d.published.as_deref(), Some("Nov 3"));
    assert_eq!(d.updated.as_deref(), Some("Dec 1"));
    let titles: Vec<&str> = d.chapter_list.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, vec!["Prologue", "The Road"]);
    assert!(
        d.characters.contains(&"Ines B.".to_string()),
        "{:?}",
        d.characters
    );

    // FF.net notes sit inside the text, so the cleaner's own rules decide them. Both author
    // notes are cut as usual; the story around them is kept word for word.
    let opening_note = "A/N: Invented author note at the top of the chapter.";
    let closing_note = "A/N: Invented closing note, which stays in the story.";
    let clean = clean_copy_text(&lib, id);
    for page in ["ffnet_ch1.html", "ffnet_ch2.html"] {
        let p = ffnet::parse(&fixture(page)).unwrap();
        let story = norm(&p.story_text)
            .replace(opening_note, "")
            .replace(closing_note, "");
        assert!(clean.contains(story.trim()), "story lost from {page}");
    }
    assert!(!clean.contains(opening_note));
    assert!(!clean.contains(closing_note));
    assert!(d.cut_count >= 1, "the notes are cut as usual");
}

#[test]
fn ffnet_resumes_after_a_restart_and_takes_a_new_chapter_count() {
    let scratch = Scratch::new("ffnet-resume");
    let c0 = clock_at(1_800_000_000);
    {
        let mut f = Fetcher::new(scratch.path("saved"), scratch.path("incoming"), 5);
        f.begin("https://www.fanfiction.net/s/5550001/1/", c0)
            .unwrap();
        f.page(
            "ffnet-5550001",
            &ffnet_url(1),
            &fixture("ffnet_ch1.html"),
            c0,
        )
        .unwrap();
    }
    // A new fetcher, as after the app was closed.
    let mut f = Fetcher::new(scratch.path("saved"), scratch.path("incoming"), 6);
    let again = f
        .begin(
            "https://www.fanfiction.net/s/5550001/4/Other-Title",
            clock_at(1_800_000_100),
        )
        .unwrap();
    assert_eq!((again.done, again.total), (1, Some(2)));
    assert_eq!(again.next_url.as_deref(), Some(ffnet_url(2).as_str()));

    // The site now lists three chapters, so the story is not finished yet.
    let ch2 = fixture("ffnet_ch2.html").replace(
        "<option value=\"2\" selected>2. The Road</option>",
        "<option value=\"2\" selected>2. The Road</option><option value=\"3\">3. Home</option>",
    );
    let s = f
        .page(
            "ffnet-5550001",
            &ffnet_url(2),
            &ch2,
            clock_at(1_800_000_200),
        )
        .unwrap();
    assert!(s.finished.is_none());
    assert_eq!((s.done, s.total), (2, Some(3)));
    assert_eq!(s.next_url.as_deref(), Some(ffnet_url(3).as_str()));

    let ch3 = ch2
        .replace("<option value=\"2\" selected>", "<option value=\"2\">")
        .replace("<option value=\"3\">", "<option value=\"3\" selected>")
        .replace(
            "The road out of the town ran past the salt pans",
            "Home was a stone step above the harbour",
        )
        .replace("The road out of the town ran past the salt pans", "");
    let done = f
        .page(
            "ffnet-5550001",
            &ffnet_url(3),
            &ch3,
            clock_at(1_800_000_300),
        )
        .unwrap();
    let path = PathBuf::from(done.finished.expect("finished"));
    let book = Epub::open(&fs::read(path).unwrap()).unwrap();
    assert_eq!(book.chapters.len(), 4, "details page plus three chapters");
}

#[test]
fn ffnet_refuses_a_page_for_another_chapter_or_fic_and_a_repeated_chapter() {
    let scratch = Scratch::new("ffnet-refuse");
    let c0 = clock_at(1_800_000_000);
    let mut f = Fetcher::new(scratch.path("saved"), scratch.path("incoming"), 5);
    f.begin("https://www.fanfiction.net/s/5550001/1/", c0)
        .unwrap();

    let err = f
        .page(
            "ffnet-5550001",
            &ffnet_url(2),
            &fixture("ffnet_ch2.html"),
            c0,
        )
        .unwrap_err();
    assert!(
        err.contains("chapter 2") && err.contains("chapter 1 was expected"),
        "{err}"
    );

    let err = f
        .page(
            "ffnet-5550001",
            "https://www.fanfiction.net/s/9999/1/",
            &fixture("ffnet_ch1.html"),
            c0,
        )
        .unwrap_err();
    assert!(err.contains("another fic"), "{err}");

    let err = f
        .page(
            "ffnet-5550001",
            "https://archiveofourown.org/works/9001",
            &fixture("ffnet_ch1.html"),
            c0,
        )
        .unwrap_err();
    assert!(err.contains("another fic"), "{err}");

    f.page(
        "ffnet-5550001",
        &ffnet_url(1),
        &fixture("ffnet_ch1.html"),
        c0,
    )
    .unwrap();
    // The chapter 1 page offered as chapter 2 names the wrong chapter in its own list.
    let err = f
        .page(
            "ffnet-5550001",
            &ffnet_url(2),
            &fixture("ffnet_ch1.html"),
            c0,
        )
        .unwrap_err();
    assert!(err.contains("shows chapter 1, not chapter 2"), "{err}");

    // The same story text under chapter 2's number is a site glitch and is not kept.
    let repeated = fixture("ffnet_ch1.html")
        .replace(
            "<option value=\"2\">2. The Road</option>",
            "<option value=\"2\" selected>2. The Road</option>",
        )
        .replace("<option value=\"1\" selected>", "<option value=\"1\">");
    let err = f
        .page("ffnet-5550001", &ffnet_url(2), &repeated, c0)
        .unwrap_err();
    assert!(err.contains("same text"), "{err}");
    assert_eq!(
        saved::load(&scratch.path("saved"), "ffnet-5550001")
            .unwrap()
            .unwrap()
            .pages
            .len(),
        1
    );
}

#[test]
fn saved_fic_older_than_seven_days_starts_again() {
    let scratch = Scratch::new("expiry");
    let c0 = clock_at(1_800_000_000);
    let mut f = Fetcher::new(scratch.path("saved"), scratch.path("incoming"), 5);
    f.begin("https://www.fanfiction.net/s/5550001/1/", c0)
        .unwrap();
    f.page(
        "ffnet-5550001",
        &ffnet_url(1),
        &fixture("ffnet_ch1.html"),
        c0,
    )
    .unwrap();
    let eight_days = 1_800_000_000 + 8 * 24 * 60 * 60;
    let fresh: FetchStep = f
        .begin(
            "https://www.fanfiction.net/s/5550001/1/",
            clock_at(eight_days),
        )
        .unwrap();
    assert_eq!(fresh.done, 0);
    assert_eq!(fresh.next_url.as_deref(), Some(ffnet_url(1).as_str()));
    assert!(saved::load(&scratch.path("saved"), "ffnet-5550001")
        .unwrap()
        .unwrap()
        .pages
        .is_empty());
}

#[test]
fn empty_ao3_page_is_refused_and_not_kept() {
    let scratch = Scratch::new("ao3-empty");
    let c0 = clock_at(1_800_000_000);
    let mut f = Fetcher::new(scratch.path("saved"), scratch.path("incoming"), 5);
    f.begin("https://archiveofourown.org/works/9001", c0)
        .unwrap();
    let empty = "<dl class=\"work meta group\"><dt class=\"language\">Language:</dt><dd>English</dd></dl><div id=\"workskin\"><h2 class=\"title heading\">Nothing</h2><div id=\"chapters\" class=\"userstuff\"></div></div>";
    let err = f
        .page(
            "ao3-9001",
            "https://archiveofourown.org/works/9001?view_full_work=true&view_adult=true",
            empty,
            c0,
        )
        .unwrap_err();
    assert!(err.contains("no story text"), "{err}");
    assert!(saved::read_page(&scratch.path("saved"), "ao3-9001", 1).is_err());
}

#[test]
fn pacing_holds_a_second_fic_back_after_the_last_load() {
    let scratch = Scratch::new("pacing");
    let c0 = clock_at(1_800_000_000);
    let mut f = Fetcher::new(scratch.path("saved"), scratch.path("incoming"), 11);
    f.begin("https://www.fanfiction.net/s/5550001/1/", c0)
        .unwrap();
    let after_first = f
        .page(
            "ffnet-5550001",
            &ffnet_url(1),
            &fixture("ffnet_ch1.html"),
            c0,
        )
        .unwrap();
    // Another fic from the same site is asked for at the same moment.
    let other = f
        .begin("https://www.fanfiction.net/s/5550002/1/", c0)
        .unwrap();
    assert_eq!(other.wait_ms, after_first.wait_ms + 8_000);
    // AO3 keeps its own gap, so an AO3 work started now does not wait.
    let ao3 = f
        .begin("https://archiveofourown.org/works/9001", c0)
        .unwrap();
    assert_eq!(ao3.wait_ms, 0);
    assert_eq!(ao3.site, Site::Ao3);
    let fin = f
        .page(
            "ao3-9001",
            "https://archiveofourown.org/works/9001?view_full_work=true&view_adult=true",
            &ao3_page(
                &fixture("ao3_single_facts.html"),
                &fixture("ao3_single_work.html"),
            ),
            c0,
        )
        .unwrap();
    assert!(fin.finished.is_some());
    assert!(fin.next_url.is_none());
}

#[test]
fn drop_forgets_the_saved_pages() {
    let scratch = Scratch::new("drop");
    let c0 = clock_at(1_800_000_000);
    let mut f = Fetcher::new(scratch.path("saved"), scratch.path("incoming"), 5);
    f.begin("https://www.fanfiction.net/s/5550001/1/", c0)
        .unwrap();
    f.page(
        "ffnet-5550001",
        &ffnet_url(1),
        &fixture("ffnet_ch1.html"),
        c0,
    )
    .unwrap();
    f.drop_key("ffnet-5550001").unwrap();
    assert!(saved::load(&scratch.path("saved"), "ffnet-5550001")
        .unwrap()
        .is_none());
    assert!(f.drop_key("../escape").is_err());
}

#[test]
fn a_link_that_is_not_a_fic_is_refused_at_the_start() {
    let scratch = Scratch::new("bad-link");
    let mut f = Fetcher::new(scratch.path("saved"), scratch.path("incoming"), 5);
    let err = f
        .begin("https://archiveofourown.org/series/12", clock_at(1))
        .unwrap_err();
    assert_eq!(err, archive_fetch::links::NOT_A_FIC_LINK);
    let _ = Path::new("");
}

#[test]
fn ffnet_one_shot_without_a_chapter_list_finishes_on_its_one_page() {
    let scratch = Scratch::new("ffnet-oneshot");
    let c0 = clock_at(1_800_000_000);
    let mut f = Fetcher::new(scratch.path("saved"), scratch.path("incoming"), 3);
    f.begin("https://www.fanfiction.net/s/5550003/1/", c0)
        .unwrap();
    let page = fixture("ffnet_ch1.html")
        .lines()
        .filter(|l| !l.starts_with("<select"))
        .collect::<Vec<_>>()
        .join("\n");
    let done = f
        .page(
            "ffnet-5550003",
            "https://www.fanfiction.net/s/5550003/1/",
            &page,
            c0,
        )
        .unwrap();
    let path = PathBuf::from(done.finished.expect("a one-shot finishes at once"));
    let (lib, id) = import(&scratch, &fs::read(path).unwrap());
    let d = detail(&lib, id);
    assert_eq!(d.fic.chapters, 1);
    let titles: Vec<&str> = d.chapter_list.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, vec!["Chapter 1"]);
}
