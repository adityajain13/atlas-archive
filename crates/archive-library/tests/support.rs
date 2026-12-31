//! Helpers for the library tests. Every book is built in code from invented text.

#![allow(dead_code)]

use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_library::{ImportOutcome, ImportProgress, Library};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static N: AtomicU64 = AtomicU64::new(0);

/// A fresh folder under the system temp dir. Removed on drop.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> TempDir {
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("atlas-lib-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("temp dir");
        TempDir(p)
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn story(n: usize, tag: &str) -> String {
    (0..n)
        .map(|i| {
            format!(
                "<p>The lanterns along the quay flickered while Mara counted the boats, \
                 number {i} in the {tag} line of the evening.</p>"
            )
        })
        .collect()
}

pub fn chapter(title: &str, body: String) -> ChapterSpec {
    ChapterSpec {
        title: title.into(),
        body,
    }
}

/// Builds an EPUB with the given metadata and chapters.
pub fn book(title: &str, author: &str, source: &str, chapters: Vec<ChapterSpec>) -> Vec<u8> {
    build_epub(&BookSpec {
        title: title.into(),
        author: author.into(),
        source: source.into(),
        chapters,
        extra: vec![],
    })
    .expect("fixture builds")
}

/// An AO3-style book: a details page, then two chapters with start and end notes.
pub fn ao3_book(work: u32, title: &str, author: &str, status_chapters: &str) -> Vec<u8> {
    let info = format!(
        "<div class=\"webToEpub-info\">\
         <p><a class=\"webToEpub-table-of-content-url\" href=\"https://archiveofourown.org/works/{work}\">Work link</a></p>\
         <div class=\"summary module\"><p>Invented summary about a lighthouse keeper.</p></div>\
         <dl class=\"work meta group\">\
         <dt class=\"rating\">Rating:</dt><dd class=\"rating\"><a>Teen And Up Audiences</a></dd>\
         <dt class=\"fandom\">Fandoms:</dt><dd><a>Glass Harbour - Ada Quill</a><a>Lamp Song (Books)</a></dd>\
         <dt class=\"relationship\">Relationships:</dt><dd><a>Ada Quill/Ben Kerr</a><a>Cara M/Dev P</a></dd>\
         <dt class=\"character\">Characters:</dt><dd><a>Ada</a><a>Ben</a></dd>\
         <dt class=\"freeform\">Additional Tags:</dt><dd><a>Show additional tags</a><a>Lighthouses</a><a>Slow Burn</a></dd>\
         <dt class=\"language\">Language:</dt><dd>English</dd>\
         <dt class=\"chapters\">Chapters:</dt><dd>{status_chapters}</dd>\
         <dt class=\"words\">Words:</dt><dd>1200</dd>\
         <dt class=\"series\">Series:</dt><dd class=\"series\"><span class=\"position\">Part 2 of <a href=\"/series/77\">Harbour Lights</a></span></dd>\
         </dl></div>"
    );
    let start_note = "<div class=\"notes module\" role=\"complementary\"><h3 class=\"heading\">Notes:</h3>\
                      <blockquote class=\"userstuff\"><p>Hello! See the end of the chapter for notes.</p></blockquote></div>";
    let end_note = "<div class=\"end notes module\" role=\"complementary\" id=\"endnotes\"><h3 class=\"heading\">End Notes</h3>\
                    <blockquote class=\"userstuff\"><p>Thanks for reading! Please leave a review, I do not own the characters.</p></blockquote></div>";
    let ch1 = format!(
        "<div class=\"chapter\" id=\"chapter-1\"><h3 class=\"title\">One</h3>{start_note}{}{end_note}</div>",
        story(25, "ao3")
    );
    let ch2 = format!(
        "<div class=\"chapter\" id=\"chapter-2\"><h3 class=\"title\">Two</h3>{}</div>",
        story(25, "ao3 two")
    );
    book(
        title,
        author,
        &format!("https://archiveofourown.org/works/{work}"),
        vec![
            chapter("Information", info),
            chapter("One", ch1),
            chapter("Two", ch2),
        ],
    )
}

/// An FF.net-style book with a bracketed pairing and a crossover breadcrumb.
pub fn ffnet_book(story_no: u32, title: &str, author: &str) -> Vec<u8> {
    let info = format!(
        "<div><a class=\"webToEpub-table-of-content-url\" href=\"https://www.fanfiction.net/s/{story_no}/1\">Source</a>\
         <a href=\"/book/Blue-Quay/\">Blue Quay</a> + <a href=\"/book/Green-Hill/\">Green Hill</a> Crossover\
         <span>Rated: Fiction  T - English - Adventure - Chapters: 2 - Words: 4,500 - Reviews: 12 - \
         [Ada L., Ben K.] Cara M., Dev P. - Complete</span></div>\
         <div class=\"xcontrast_txt\">Invented profile summary about a ferry.</div>"
    );
    book(
        title,
        author,
        &format!("https://www.fanfiction.net/s/{story_no}/1"),
        vec![
            chapter("Information", info),
            chapter(
                "Chapter 1",
                format!("<p><b>Chapter 1</b></p>{}", story(25, "ff")),
            ),
            chapter(
                "Chapter 2",
                format!("<p><b>Chapter 2</b></p>{}", story(25, "ff two")),
            ),
        ],
    )
}

/// A plain book with no details page and no site link.
pub fn plain_book(title: &str, author: &str, tag: &str) -> Vec<u8> {
    book(
        title,
        author,
        "urn:invented:plain",
        vec![
            chapter("One", story(30, tag)),
            chapter("Two", story(30, &format!("{tag} two"))),
        ],
    )
}

pub fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.join(name);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).expect("parent");
    }
    std::fs::write(&p, bytes).expect("write fixture");
    p
}

pub fn import_one(lib: &Library, path: &Path) -> ImportOutcome {
    let cancel = AtomicBool::new(false);
    let mut last: Vec<ImportOutcome> = Vec::new();
    lib.import(
        1,
        &[path.to_path_buf()],
        &mut |p: ImportProgress| {
            if p.finished {
                last = p.results;
            }
        },
        &cancel,
    );
    assert_eq!(last.len(), 1, "one outcome per file");
    last.remove(0)
}

pub fn fic_id(o: &ImportOutcome) -> i64 {
    match o {
        ImportOutcome::Added { fic_id, .. }
        | ImportOutcome::AlreadyHere { fic_id, .. }
        | ImportOutcome::NewerCopy { fic_id, .. } => *fic_id,
        other => panic!("no fic id in {other:?}"),
    }
}

/// Reads one entry of a zip file as bytes.
pub fn zip_entry(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut f = archive.by_name(name).ok()?;
    let mut data = Vec::new();
    f.read_to_end(&mut data).ok()?;
    Some(data)
}
