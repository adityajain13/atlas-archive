//! Keeping fics current, on invented books. Quay Ledger, Ila Brandt and Mara are the
//! only names; story numbers are made up.

mod support;

use archive_library::checks::{CheckResult, Fill};
use archive_library::types::{FicStatus, ReadingStatus};
use archive_library::Library;
use std::path::Path;
use support::{book, chapter, fic_id, import_one, write, TempDir};

fn ffnet(story: u32, title: &str, texts: &[&str]) -> Vec<u8> {
    let chapters = texts
        .iter()
        .enumerate()
        .map(|(i, t)| chapter(&format!("Part {}", i + 1), format!("<p>{t}</p>")))
        .collect();
    book(
        title,
        "Ila Brandt",
        &format!("https://www.fanfiction.net/s/{story}/{}/", texts.len()),
        chapters,
    )
}

fn ao3(work: u32, title: &str, texts: &[&str]) -> Vec<u8> {
    let chapters = texts
        .iter()
        .enumerate()
        .map(|(i, t)| chapter(&format!("Chapter {}", i + 1), format!("<p>{t}</p>")))
        .collect();
    book(
        title,
        "Ila Brandt",
        &format!("https://archiveofourown.org/works/{work}"),
        chapters,
    )
}

const ONE: &str = "Mara lit the lamp at the quay and watched the boats come in slowly.";
const TWO: &str = "The ledger had a second page, and Ila read every line of it aloud.";
const THREE: &str = "By morning the tide had taken the stones and left the gulls behind.";
const FOUR: &str = "Nobody on the pier could say who had written the last entry down.";
const FIVE: &str = "Brandt put the pen away and walked home along the wet grey boards.";

fn library(tag: &str) -> (TempDir, Library) {
    let dir = TempDir::new(tag);
    let lib = Library::open(dir.path()).expect("library opens");
    (dir, lib)
}

fn add(lib: &Library, dir: &Path, name: &str, bytes: &[u8]) -> i64 {
    let path = write(dir, name, bytes);
    fic_id(&import_one(lib, &path))
}

fn pending_token(lib: &Library, id: i64) -> Option<String> {
    let db = rusqlite::Connection::open(lib.folder().join("library.db")).unwrap();
    db.query_row(
        "SELECT token FROM pending_copies WHERE fic_id = ?1",
        rusqlite::params![id],
        |r| r.get(0),
    )
    .ok()
}

#[test]
fn a_fill_sets_only_the_empty_fields() {
    let (dir, lib) = library("fill-empty");
    let id = add(
        &lib,
        dir.path(),
        "ffnet.epub",
        &ffnet(4101, "Quay Ledger", &[ONE, TWO]),
    );
    let fill = Fill::from_page(
        Some("In-Progress"),
        Some("Mara keeps the ledger.".into()),
        None,
    );
    assert!(
        lib.fill_facts(id, &fill).unwrap(),
        "something was empty, so it changed"
    );
    let got = lib.get_fic(id).unwrap();
    assert_eq!(got.fic.fic_status, FicStatus::Ongoing);
    assert_eq!(got.summary.as_deref(), Some("Mara keeps the ledger."));
    assert!(
        !lib.fill_facts(id, &fill).unwrap(),
        "a second fill changes nothing"
    );
}

#[test]
fn a_fill_never_touches_what_the_person_set() {
    let (dir, lib) = library("fill-edits");
    let id = add(
        &lib,
        dir.path(),
        "ffnet.epub",
        &ffnet(4102, "Quay Ledger", &[ONE, TWO]),
    );
    lib.update_fic(
        id,
        archive_library::types::FicPatch {
            summary: Some(Some("My own words.".into())),
            ..Default::default()
        },
    )
    .unwrap();
    let fill = Fill::from_page(Some("Complete"), Some("Their words.".into()), None);
    lib.fill_facts(id, &fill).unwrap();
    let got = lib.get_fic(id).unwrap();
    assert_eq!(got.summary.as_deref(), Some("My own words."));
}

#[test]
fn a_filled_summary_stays_through_a_rebuild() {
    let (dir, lib) = library("fill-rebuild");
    let id = add(
        &lib,
        dir.path(),
        "ffnet.epub",
        &ffnet(4103, "Quay Ledger", &[ONE, TWO]),
    );
    lib.fill_facts(
        id,
        &Fill::from_page(Some("Complete"), Some("Kept by the fill.".into()), None),
    )
    .unwrap();
    // A title edit rebuilds the clean copy from the same original, which has no summary.
    lib.update_fic(
        id,
        archive_library::types::FicPatch {
            title: Some("Quay Ledger, Again".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let got = lib.get_fic(id).unwrap();
    assert_eq!(got.summary.as_deref(), Some("Kept by the fill."));
    assert_eq!(got.fic.fic_status, FicStatus::Finished);
}

#[test]
fn ffnet_new_chapters_are_added_and_a_read_book_goes_back_to_reading() {
    let (dir, lib) = library("ffnet-add");
    let id = add(
        &lib,
        dir.path(),
        "ffnet.epub",
        &ffnet(4104, "Quay Ledger", &[ONE, TWO]),
    );
    lib.set_reading_status(&[id], ReadingStatus::Read).unwrap();
    let added = vec![
        ("Part 3".to_string(), format!("<p>{THREE}</p>")),
        ("Part 4".to_string(), format!("<p>{FOUR}</p>")),
        ("Part 5".to_string(), format!("<p>{FIVE}</p>")),
    ];
    let result = lib.check_ffnet(id, TWO, &added, &Fill::default()).unwrap();
    assert_eq!(result, CheckResult::Added(3));
    let clean = std::fs::read(lib.clean_path(id).unwrap()).unwrap();
    let book = archive_core::epub::Epub::open(&clean).unwrap();
    // The clean copy also holds a cover page, which is not a story chapter.
    let story = book
        .chapters
        .iter()
        .filter(|c| !archive_core::append::is_details_doc(&c.id, &c.path))
        .count();
    assert_eq!(story, 5);
    let summary = lib
        .list_fics()
        .unwrap()
        .into_iter()
        .find(|f| f.id == id)
        .unwrap();
    assert_eq!(summary.new_chapters, 3);
    assert_eq!(summary.reading_status, ReadingStatus::Reading);
}

#[test]
fn a_first_page_that_is_not_our_last_chapter_is_cannot() {
    let (dir, lib) = library("ffnet-cannot");
    let id = add(
        &lib,
        dir.path(),
        "ffnet.epub",
        &ffnet(4105, "Quay Ledger", &[ONE, TWO]),
    );
    let added = vec![("Part 3".to_string(), format!("<p>{THREE}</p>"))];
    let result = lib
        .check_ffnet(
            id,
            "A completely different story about a bridge and a river.",
            &added,
            &Fill::default(),
        )
        .unwrap();
    assert_eq!(result, CheckResult::Cannot);
    assert_eq!(lib.list_fics().unwrap()[0].new_chapters, 0);
}

#[test]
fn a_same_story_on_ao3_only_fills_and_adds_nothing() {
    let (dir, lib) = library("ao3-same");
    let id = add(
        &lib,
        dir.path(),
        "ao3.epub",
        &ao3(7301, "Quay Ledger", &[ONE, TWO]),
    );
    let same = ao3(7301, "Quay Ledger", &[ONE, TWO]);
    assert_eq!(lib.check_ao3(id, &same).unwrap(), CheckResult::Same);
    assert_eq!(lib.list_fics().unwrap()[0].new_chapters, 0);
}

#[test]
fn ao3_more_chapters_on_the_same_text_become_the_current_original() {
    let (dir, lib) = library("ao3-more");
    let id = add(
        &lib,
        dir.path(),
        "ao3.epub",
        &ao3(7302, "Quay Ledger", &[ONE, TWO]),
    );
    let grown = ao3(7302, "Quay Ledger", &[ONE, TWO, THREE]);
    assert_eq!(lib.check_ao3(id, &grown).unwrap(), CheckResult::Added(1));
    let summary = lib
        .list_fics()
        .unwrap()
        .into_iter()
        .find(|f| f.id == id)
        .unwrap();
    assert_eq!(summary.new_chapters, 1);
    assert!(
        pending_token(&lib, id).is_none(),
        "nothing is left to decide"
    );
}

#[test]
fn an_ao3_changed_old_chapter_asks_once_and_not_again_after_keep_mine() {
    let (dir, lib) = library("ao3-asks");
    let id = add(
        &lib,
        dir.path(),
        "ao3.epub",
        &ao3(7303, "Quay Ledger", &[ONE, TWO]),
    );
    let edited = ao3(7303, "Quay Ledger", &[THREE, TWO]);
    assert_eq!(lib.check_ao3(id, &edited).unwrap(), CheckResult::Asks);
    let token = pending_token(&lib, id).expect("the newer copy is waiting");
    assert_eq!(
        lib.check_ao3(id, &edited).unwrap(),
        CheckResult::Same,
        "already asked"
    );

    lib.discard_newer_copy(&token).unwrap();
    assert!(pending_token(&lib, id).is_none());
    assert_eq!(
        lib.check_ao3(id, &edited).unwrap(),
        CheckResult::Same,
        "declined text is not asked again"
    );
    assert!(pending_token(&lib, id).is_none());
}

#[test]
fn ao3_fewer_chapters_asks_as_well() {
    let (dir, lib) = library("ao3-fewer");
    let id = add(
        &lib,
        dir.path(),
        "ao3.epub",
        &ao3(7304, "Quay Ledger", &[ONE, TWO, THREE]),
    );
    let fewer = ao3(7304, "Quay Ledger", &[ONE, TWO]);
    assert_eq!(lib.check_ao3(id, &fewer).unwrap(), CheckResult::Asks);
}

#[test]
fn a_gap_on_ffnet_is_due_once_then_waits_a_day() {
    let (dir, lib) = library("due-gap");
    let id = add(
        &lib,
        dir.path(),
        "ffnet.epub",
        &ffnet(4106, "Quay Ledger", &[ONE, TWO]),
    );
    let due = lib.checks_due(true, false).unwrap();
    let mine = due
        .iter()
        .find(|d| d.fic_id == id)
        .expect("a gap is due at once");
    assert_eq!(mine.site, "ffnet");
    assert_eq!(mine.url, "https://www.fanfiction.net/s/4106/2/");
    // The page gave nothing: a try is recorded and the next look waits a day.
    lib.check_ffnet(id, TWO, &[], &Fill::default()).unwrap();
    assert!(!lib
        .checks_due(true, false)
        .unwrap()
        .iter()
        .any(|d| d.fic_id == id));
    // A phone never looks for gaps.
    assert!(!lib
        .checks_due(false, false)
        .unwrap()
        .iter()
        .any(|d| d.fic_id == id));
}

#[test]
fn an_ao3_gap_is_not_looked_for() {
    let (dir, lib) = library("due-ao3-gap");
    let id = add(
        &lib,
        dir.path(),
        "ao3.epub",
        &ao3(7305, "Quay Ledger", &[ONE, TWO]),
    );
    assert!(!lib
        .checks_due(true, false)
        .unwrap()
        .iter()
        .any(|d| d.fic_id == id));
}

#[test]
fn a_missing_book_is_checked_every_thirty_days() {
    let (dir, lib) = library("missing");
    let id = add(
        &lib,
        dir.path(),
        "ffnet.epub",
        &ffnet(4107, "Quay Ledger", &[ONE, TWO]),
    );
    lib.check_missing(id).unwrap();
    let summary = lib
        .list_fics()
        .unwrap()
        .into_iter()
        .find(|f| f.id == id)
        .unwrap();
    assert!(summary.gone);
    assert!(!lib
        .checks_due(true, false)
        .unwrap()
        .iter()
        .any(|d| d.fic_id == id));
}

/// The site has the author's text, typos and all. A book whose typos were fixed, or whose
/// last line the person changed, still gets its new chapters.
#[test]
fn fixed_typos_do_not_look_like_changed_chapters() {
    const TYPO_ONE: &str = "Mara lit the the lamp at the quay and was suprised by the boats.";
    const TYPO_TWO: &str = "Ila kept it from from the wind. The page was a threatto the ledger.";
    let (dir, lib) = library("typo-checks");
    let work = add(
        &lib,
        dir.path(),
        "ao3.epub",
        &ao3(7390, "Quay Ledger", &[TYPO_ONE, TYPO_TWO]),
    );
    let story = add(
        &lib,
        dir.path(),
        "ffnet.epub",
        &ffnet(4190, "Lamp Count", &[TYPO_ONE, TYPO_TWO]),
    );
    for id in [work, story] {
        assert!(lib
            .list_fics()
            .unwrap()
            .iter()
            .any(|f| f.id == id && f.typos_new >= 4));
        let line = lib.edit_sentence_at(id, 1, 0, 0).unwrap().sentence;
        let new = line.replace("wind", "wind and the rain and every gull on the pier");
        assert!(lib.edit_save(id, 1, 0, 0, line, new).unwrap().changed);
    }
    let same = ao3(7390, "Quay Ledger", &[TYPO_ONE, TYPO_TWO]);
    assert_eq!(lib.check_ao3(work, &same).unwrap(), CheckResult::Same);
    let grown = ao3(7390, "Quay Ledger", &[TYPO_ONE, TYPO_TWO, THREE]);
    assert_eq!(lib.check_ao3(work, &grown).unwrap(), CheckResult::Added(1));
    assert!(lib.page_is_last_chapter(story, TYPO_TWO).unwrap());
    let added = vec![("Part 3".to_string(), format!("<p>{THREE}</p>"))];
    let result = lib.check_ffnet(story, TYPO_TWO, &added, &Fill::default());
    assert_eq!(result.unwrap(), CheckResult::Added(1));
    for id in [work, story] {
        let fixes = lib.fixes_list(Some(id)).unwrap();
        assert!(
            fixes.iter().any(|f| f.kind == "mine" && f.places == 1),
            "the edit is kept"
        );
        assert!(fixes
            .iter()
            .any(|f| f.old == "the the" && f.state == "fixed"));
    }
}
