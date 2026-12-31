//! Search through every book at once.

mod support;

use archive_library::{FoundIn, Library};
use std::sync::Mutex;
use support::*;

fn search(lib: &Library, q: &str) -> (usize, Vec<FoundIn>) {
    let seen = Mutex::new((0, Vec::new()));
    lib.search_all(q, &|f| {
        let mut s = seen.lock().unwrap();
        s.0 += 1;
        s.1.extend(f);
        true
    })
    .unwrap();
    let (done, mut found) = seen.into_inner().unwrap();
    found.sort_by_key(|f| f.fic_id);
    (done, found)
}

#[test]
fn every_book_is_searched_and_removed_ones_are_not() {
    let dir = TempDir::new("search-all");
    let lib = Library::open(dir.path()).unwrap();
    let ids: Vec<i64> = ["a", "b", "c"]
        .iter()
        .map(|n| {
            let bytes = plain_book(&format!("Lamp {n}"), "Dev P", n);
            fic_id(&import_one(
                &lib,
                &write(dir.path(), &format!("{n}.epub"), &bytes),
            ))
        })
        .collect();
    lib.reader_open(ids[0]).unwrap();
    let (_, all) = search(&lib, "the");
    assert!(
        all.len() == 3
            && all
                .iter()
                .all(|f| f.count >= f.hits.len() && f.hits.len() <= 3)
    );
    // The first places are the ones the search inside one book gives.
    let one = lib.reader_search(ids[1], "the").unwrap();
    assert_eq!(all[1].hits[..], one.hits[..all[1].hits.len()]);
    assert_eq!(all[1].count, one.hits.len());
    assert_eq!(all[1].titles.len(), all[1].hits.len());

    lib.remove_fic(ids[2]).unwrap();
    let (done, left) = search(&lib, "  THE ");
    assert_eq!((done, left.len()), (2, 2));
    assert_eq!(search(&lib, "qqqq zzzz").1, []);
    assert_eq!(search(&lib, "  "), (0, vec![]));
}

/// ARCHIVE_SEARCH=<library folder> cargo test --release -- --ignored speed --nocapture
#[test]
#[ignore = "needs a library to time"]
fn speed() {
    let lib = Library::open(std::env::var("ARCHIVE_SEARCH").unwrap()).unwrap();
    let words: i64 = lib.list_fics().unwrap().iter().map(|f| f.words).sum();
    let start = std::time::Instant::now();
    let (done, found) = search(&lib, "looked at him");
    println!(
        "{done} books, {words} words, {} with it, {:?}",
        found.len(),
        start.elapsed()
    );
}
