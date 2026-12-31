//! The wanted queue and PDF imports. The PDFs are built here from invented text, so
//! the tests never touch a real file.

mod support;

use archive_library::types::{ImportOutcome, ImportProgress};
use archive_library::{Library, ReadingStatus, Site};
use lopdf::{dictionary, Dictionary, Document, Object, Stream, StringFormat};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use support::*;

/// One page of invented text with a link annotation to `uri` (when given).
fn pdf_bytes(title: &str, uri: Option<&str>) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let content = format!("BT /F1 12 Tf 14 TL 72 720 Td\n({title}) Tj T*\nET\n");
    let content_id = doc.add_object(Stream::new(Dictionary::new(), content.into_bytes()));
    let mut annots = Vec::new();
    if let Some(uri) = uri {
        let action = dictionary! {
            "S" => "URI",
            "URI" => Object::String(uri.as_bytes().to_vec(), StringFormat::Literal),
        };
        let annot = doc.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Link",
            "Rect" => vec![0.into(), 0.into(), 10.into(), 10.into()],
            "A" => action,
        });
        annots.push(Object::Reference(annot));
    }
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        "Contents" => content_id,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
        "Annots" => annots,
    });
    doc.set_object(
        pages_id,
        dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(page_id)], "Count" => 1 },
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let id = Object::String(vec![0x42; 16], StringFormat::Literal);
    doc.trailer.set("ID", Object::Array(vec![id.clone(), id]));
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("test PDF saves");
    out
}

fn put(dir: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).expect("test file writes");
    path
}

fn import_one(lib: &Library, path: &PathBuf) -> ImportOutcome {
    let cancel = AtomicBool::new(false);
    let mut out = Vec::new();
    lib.import(
        1,
        std::slice::from_ref(path),
        &mut |p: ImportProgress| {
            if p.finished {
                out = p.results;
            }
        },
        &cancel,
    );
    out.into_iter().next().expect("one result")
}

#[test]
fn pdf_with_link_is_queued_once_and_survives_restart() {
    let dir = TempDir::new("wanted-restart");
    let lib = Library::open(dir.path()).unwrap();
    let pdf = put(
        &dir,
        "a.pdf",
        &pdf_bytes(
            "Invented Tide",
            Some("https://archiveofourown.org/works/424242"),
        ),
    );
    match import_one(&lib, &pdf) {
        ImportOutcome::PdfQueued { site, .. } => {
            assert_eq!(site, archive_library::types::Site::Ao3)
        }
        other => panic!("{other:?}"),
    }
    // The same PDF again does not add a second entry.
    import_one(&lib, &pdf);
    let list = lib.wanted_list().unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].key, "ao3-424242");
    assert_eq!(list[0].from, "pdf");
    assert!(list[0].has_pdf);
    drop(lib);
    // The queue is in the database, so a restart keeps it.
    let lib = Library::open(dir.path()).unwrap();
    assert_eq!(lib.wanted_list().unwrap().len(), 1);
    assert_eq!(
        lib.wanted_next(&[], &[]).unwrap().unwrap().key,
        "ao3-424242"
    );
    assert!(lib.wanted_next(&[Site::Ao3], &[]).unwrap().is_none());
    let stuck = ["ao3-424242".to_string()];
    assert_ne!(
        lib.wanted_next(&[], &stuck).unwrap().map(|w| w.key),
        Some(stuck[0].clone())
    );
}

#[test]
fn pdf_without_link_waits_for_a_pasted_link() {
    let dir = TempDir::new("wanted-nolink");
    let lib = Library::open(dir.path()).unwrap();
    let pdf = put(&dir, "b.pdf", &pdf_bytes("Invented Harbour", None));
    let token = match import_one(&lib, &pdf) {
        ImportOutcome::PdfNoLink { token, .. } => token,
        other => panic!("{other:?}"),
    };
    let key = format!("pdf-{token}");
    assert!(
        lib.wanted_next(&[], &[]).unwrap().is_none(),
        "no link, nothing to fetch"
    );
    let linked = lib
        .wanted_link(&key, "https://www.fanfiction.net/s/777/1/")
        .unwrap();
    assert_eq!(linked.key, "ffnet-777");
    assert_eq!(linked.state, "waiting");
    assert_eq!(lib.wanted_next(&[], &[]).unwrap().unwrap().key, "ffnet-777");
    lib.wanted_remove("ffnet-777").unwrap();
    assert!(lib.wanted_list().unwrap().is_empty());
}

#[test]
fn links_come_before_pdfs_and_failed_entries_retry() {
    let dir = TempDir::new("wanted-order");
    let lib = Library::open(dir.path()).unwrap();
    let pdf = put(
        &dir,
        "c.pdf",
        &pdf_bytes("Invented Lamp", Some("https://archiveofourown.org/works/5")),
    );
    import_one(&lib, &pdf);
    lib.wanted_add_link("https://archiveofourown.org/works/6")
        .unwrap();
    assert_eq!(lib.wanted_next(&[], &[]).unwrap().unwrap().key, "ao3-6");
    lib.wanted_failed("ao3-6", "Could not be reached.", false)
        .unwrap();
    assert_eq!(lib.wanted_next(&[], &[]).unwrap().unwrap().key, "ao3-5");
    lib.wanted_failed("ao3-5", "Could not be reached.", false)
        .unwrap();
    lib.wanted_retry().unwrap();
    // Both are waiting again; the link still goes first.
    assert_eq!(lib.wanted_next(&[], &[]).unwrap().unwrap().key, "ao3-6");
}

#[test]
fn gone_fic_is_made_from_its_pdf_and_the_entry_goes() {
    let dir = TempDir::new("wanted-gone");
    let lib = Library::open(dir.path()).unwrap();
    let pdf = put(
        &dir,
        "d.pdf",
        &pdf_bytes(
            "Invented Quay",
            Some("https://archiveofourown.org/works/9001"),
        ),
    );
    import_one(&lib, &pdf);
    let fic_id = lib
        .wanted_failed("ao3-9001", "The site no longer has this fic.", true)
        .unwrap()
        .expect("a book is made from the PDF");
    assert!(lib.wanted_list().unwrap().is_empty());
    assert!(lib.get_fic(fic_id).unwrap().from_pdf);
    assert!(lib.known_fic(Site::Ao3, "9001").unwrap().is_some());
}

#[test]
fn removing_an_entry_removes_its_pdf_copy() {
    let dir = TempDir::new("wanted-copy");
    let lib = Library::open(dir.path()).unwrap();
    let pdf = put(
        &dir,
        "e.pdf",
        &pdf_bytes(
            "Invented Wick",
            Some("https://archiveofourown.org/works/31"),
        ),
    );
    import_one(&lib, &pdf);
    let copies: Vec<_> = std::fs::read_dir(dir.path().join("pdfs"))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(copies.len(), 1);
    lib.wanted_remove("ao3-31").unwrap();
    let left: Vec<_> = std::fs::read_dir(dir.path().join("pdfs"))
        .unwrap()
        .flatten()
        .collect();
    assert!(left.is_empty());
    assert!(pdf.exists(), "the PDF the person picked is never touched");
}

#[test]
fn a_book_its_site_lost_goes_on_from_the_other_site() {
    let dir = TempDir::new("wanted-elsewhere");
    let lib = Library::open(dir.path()).unwrap();
    let make = |author: &str, source: &str, n: usize| {
        book(
            "Invented Ferry",
            author,
            source,
            (0..n)
                .map(|i| chapter(&format!("Part {i}"), story(4 + i, "ferry")))
                .collect(),
        )
    };
    let ff = "https://www.fanfiction.net/s/7001/1/Invented-Ferry";
    let ao3 = "https://archiveofourown.org/works/88001";
    let first = put(&dir, "a.epub", &make("Mara Vale", ff, 2));
    let ImportOutcome::Added { fic_id, .. } = import_one(&lib, &first) else {
        panic!("added");
    };
    lib.check_missing(fic_id).unwrap();
    assert!(lib.found_elsewhere(fic_id, ff).is_err());
    lib.found_elsewhere(fic_id, ao3).unwrap();
    // Another name on the other site is no matter: the person said it is this book.
    let second = put(&dir, "b.epub", &make("maravale_writes", ao3, 3));
    let ImportOutcome::NewerCopy {
        fic_id: same,
        token,
        ..
    } = import_one(&lib, &second)
    else {
        panic!("offered as a copy of the same book");
    };
    assert_eq!(same, fic_id);
    lib.use_newer_copy(&token).unwrap();
    let fic = lib.get_fic(fic_id).unwrap();
    assert_eq!((fic.fic.chapters, fic.fic.gone), (3, false));
    assert_eq!(fic.source_url.as_deref(), Some(ao3));
    let known = lib.known_fic(Site::Ao3, "88001").unwrap().unwrap();
    assert_eq!(known.fic_id, fic_id);
    assert!(lib.known_fic(Site::Ffnet, "7001").unwrap().is_none());
    assert_eq!(lib.list_fics().unwrap().len(), 1);
}

#[test]
fn the_same_title_and_author_is_the_lost_book_and_not_a_living_one() {
    let dir = TempDir::new("wanted-same");
    let lib = Library::open(dir.path()).unwrap();
    let make = |source: &str| {
        book(
            "Invented Mole",
            "Oren Tice",
            source,
            vec![chapter("One", story(5, "mole"))],
        )
    };
    let a = put(
        &dir,
        "a.epub",
        &make("https://www.fanfiction.net/s/7002/1/"),
    );
    import_one(&lib, &a);
    // Still on its site: a story of the same name elsewhere is added by itself.
    let b = put(
        &dir,
        "b.epub",
        &make("https://archiveofourown.org/works/88002"),
    );
    assert!(matches!(import_one(&lib, &b), ImportOutcome::Added { .. }));
    let id = lib.known_fic(Site::Ffnet, "7002").unwrap().unwrap().fic_id;
    lib.check_missing(id).unwrap();
    let c = put(
        &dir,
        "c.epub",
        &make("https://archiveofourown.org/works/88003"),
    );
    assert!(matches!(
        import_one(&lib, &c),
        ImportOutcome::NewerCopy { fic_id, .. } if fic_id == id
    ));
}

#[test]
fn fics_chosen_from_a_list_wait_under_their_own_names() {
    let dir = TempDir::new("chosen");
    let lib = Library::open(dir.path()).unwrap();
    let list = [
        ("https://archiveofourown.org/works/61", "Lamp Count"),
        ("https://www.fanfiction.net/s/62/1/", "Quay Ledger"),
    ]
    .map(|(u, t)| (u.to_string(), t.to_string()));
    assert_eq!(lib.wanted_add_many(&list, false).unwrap(), 2);
    assert_eq!(
        lib.wanted_add_many(&list, false).unwrap(),
        0,
        "they wait already"
    );
    let titles: Vec<String> = lib
        .wanted_list()
        .unwrap()
        .into_iter()
        .map(|w| w.title)
        .collect();
    assert_eq!(titles, ["Lamp Count", "Quay Ledger"]);
    assert!(lib
        .wanted_add_many(&[("https://example.com/1".into(), "No".into())], false)
        .is_err());
}

#[test]
fn a_fic_chosen_as_read_arrives_as_read() {
    let dir = TempDir::new("wanted-read");
    let lib = Library::open(dir.path()).unwrap();
    let link = |n: u32| {
        (
            format!("https://archiveofourown.org/works/{n}"),
            "Lamp".to_string(),
        )
    };
    lib.wanted_add_many(&[link(71)], true).unwrap();
    lib.wanted_add_many(&[link(72)], false).unwrap();
    for (n, want) in [(71, ReadingStatus::Read), (72, ReadingStatus::ToRead)] {
        let book = ao3_book(n, &format!("Lamp {n}"), "Ada Quill", "1/1");
        let id = fic_id(&import_one(
            &lib,
            &write(dir.path(), &format!("{n}.epub"), &book),
        ));
        assert_eq!(lib.get_fic(id).unwrap().fic.reading_status, want);
    }
}
