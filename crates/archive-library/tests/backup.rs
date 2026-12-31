//! A backup, and the library made from it.

mod support;

use archive_library::{finish_restore, Library, ReadingStatus};
use std::fs;
use support::*;

#[test]
fn a_backup_brings_the_library_back() {
    let dir = TempDir::new("backup");
    let root = dir.path().join("library");
    let out = dir.path().join("out");
    fs::create_dir_all(&out).unwrap();
    let lib = Library::open(&root).unwrap();
    let ids: Vec<i64> = ["a", "b"]
        .iter()
        .map(|n| {
            let bytes = plain_book(&format!("Lamp {n}"), "Dev P", n);
            fic_id(&import_one(
                &lib,
                &write(dir.path(), &format!("{n}.epub"), &bytes),
            ))
        })
        .collect();
    lib.set_reading_status(&ids[..1], ReadingStatus::Read)
        .unwrap();
    lib.shelve(&ids, "Comfort", true).unwrap();
    let before = lib.list_fics().unwrap();

    // Old ones go, a file that is not a backup stays, and so does everything when it stops.
    for n in 1..=5 {
        fs::write(
            out.join(format!("Fanfiction Archive backup 2020-01-0{n} 10.00.zip")),
            "x",
        )
        .unwrap();
    }
    fs::write(out.join("Fanfiction Archive backup of mine.zip"), "x").unwrap();
    assert!(lib.back_up(&out, 3, &|| false).is_err());
    assert_eq!(fs::read_dir(&out).unwrap().count(), 6);
    let info = lib.back_up(&out, 3, &|| true).unwrap();
    assert_eq!((info.fics, info.missing), (2, 0));
    assert_eq!(fs::read_dir(&out).unwrap().count(), 4);
    assert!(lib.back_up(&root.join("originals"), 3, &|| true).is_err());

    // What happened since is gone after the restore, and kept beside it.
    lib.remove_fic(ids[1]).unwrap();
    assert!(!finish_restore(&root).unwrap(), "nothing waits");
    assert!(lib
        .stage_restore(&out.join("Fanfiction Archive backup of mine.zip"), &|| true)
        .is_err());
    lib.stage_restore(&info.path, &|| true).unwrap();
    lib.drop_restore().unwrap();
    assert!(!finish_restore(&root).unwrap(), "it was called off");
    lib.stage_restore(&info.path, &|| true).unwrap();
    drop(lib);
    assert!(finish_restore(&root).unwrap());
    let lib = Library::open(&root).unwrap();
    let strip = |mut list: Vec<archive_library::FicSummary>| {
        list.iter_mut().for_each(|f| {
            f.cover.clear();
        });
        list
    };
    assert_eq!(strip(lib.list_fics().unwrap()), strip(before));
    assert!(
        lib.reader_open(ids[1]).is_ok(),
        "the clean copy is made again"
    );
    assert!(dir
        .path()
        .join("library-before-restore/library.db")
        .exists());
}

#[test]
fn a_damaged_backup_is_refused() {
    let dir = TempDir::new("backup-bad");
    let lib = Library::open(dir.path().join("library")).unwrap();
    let bytes = plain_book("Lamp", "Dev P", "a");
    import_one(&lib, &write(dir.path(), "a.epub", &bytes));
    let out = dir.path().join("out");
    fs::create_dir_all(&out).unwrap();
    let info = lib.back_up(&out, 1, &|| true).unwrap();
    let mut bytes = fs::read(&info.path).unwrap();
    let at = bytes.len() / 2;
    for b in &mut bytes[at..at + 40] {
        *b ^= 0x55;
    }
    let bad = write(dir.path(), "bad.zip", &bytes);
    assert!(lib.stage_restore(&bad, &|| true).is_err());
    assert!(!finish_restore(&dir.path().join("library")).unwrap());
}
