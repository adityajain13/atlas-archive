//! The person's own shelves and the series of books.

mod support;

use archive_library::{FicPatch, Library, SeriesPart};
use support::*;

fn part(number: Option<&str>, name: &str, part: u32) -> SeriesPart {
    SeriesPart {
        number: number.map(String::from),
        name: name.into(),
        part,
    }
}

#[test]
fn shelves_come_and_go_with_their_books() {
    let dir = TempDir::new("shelves");
    let lib = Library::open(dir.path()).unwrap();
    let ids: Vec<i64> = ["a", "b"]
        .iter()
        .map(|n| {
            let bytes = plain_book(&format!("Invented {n}"), "Dev P", n);
            fic_id(&import_one(
                &lib,
                &write(dir.path(), &format!("{n}.epub"), &bytes),
            ))
        })
        .collect();
    let shelves = |id| lib.get_fic(id).unwrap().fic.shelves;
    lib.shelve(&ids, "  Comfort rereads ", true).unwrap();
    lib.shelve(&ids[..1], "Plane", true).unwrap();
    // The same shelf in other letters is not a second one.
    lib.shelve(&ids[..1], "comfort REREADS", true).unwrap();
    assert_eq!(shelves(ids[0]), ["Comfort rereads", "Plane"]);
    lib.rename_shelf("Plane", Some("Trips")).unwrap();
    assert_eq!(shelves(ids[0]), ["Comfort rereads", "Trips"]);
    // A name that is taken joins the two.
    lib.rename_shelf("Trips", Some("Comfort rereads")).unwrap();
    assert_eq!(shelves(ids[0]), ["Comfort rereads"]);
    lib.shelve(&ids[..1], "Comfort rereads", false).unwrap();
    assert!(shelves(ids[0]).is_empty());
    lib.rename_shelf("Comfort rereads", None).unwrap();
    assert!(shelves(ids[1]).is_empty());
    assert!(lib.shelve(&ids, "  ", true).is_err());
}

#[test]
fn a_series_comes_from_the_page_a_series_page_or_the_person() {
    let dir = TempDir::new("series");
    let lib = Library::open(dir.path()).unwrap();
    let id = fic_id(&import_one(
        &lib,
        &write(
            dir.path(),
            "a.epub",
            &ao3_book(901, "Lamp", "Ada Quill", "1/1"),
        ),
    ));
    let series = || lib.get_fic(id).unwrap().fic.series;
    let lights = part(Some("77"), "Harbour Lights", 2);
    assert_eq!(series(), [lights]);

    // The series page has it as another part now, and in a second series.
    let moved = part(Some("77"), "Harbour Lights", 3);
    let second = part(Some("78"), "Side Stories", 1);
    let found = [
        ("901".to_string(), moved.clone()),
        ("901".to_string(), second.clone()),
        ("902".to_string(), second.clone()),
    ];
    assert!(lib.series_found(&found).unwrap());
    assert_eq!(series(), [moved, second]);
    assert!(!lib.series_found(&found).unwrap(), "nothing new");

    let own = part(None, "My order", 1);
    let patch = FicPatch {
        series: Some(vec![own.clone(), part(None, " ", 2)]),
        ..Default::default()
    };
    lib.update_fic(id, patch).unwrap();
    assert_eq!(series(), [own]);
    assert!(!lib.series_found(&found).unwrap(), "the person's own stays");
}
