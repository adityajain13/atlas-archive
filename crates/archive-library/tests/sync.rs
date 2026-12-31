//! Two libraries on invented books: random edits on each side, syncs in both
//! directions with some cut short, and checks that both sides end the same.

mod support;

use archive_library::checks::{CheckResult, Fill};
use archive_library::{
    Decision, FicPatch, ImportOutcome, ItemRef, Library, LibraryState, ReadingStatus, SeriesPart,
    Site, SourcePatch, Spot,
};
use support::*;

/// A tiny seeded generator, so a failing run can be replayed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() as usize) % n.max(1)
    }
}

fn library(tag: &str) -> (TempDir, Library) {
    let dir = TempDir::new(tag);
    let lib = Library::open(dir.path()).expect("library opens");
    (dir, lib)
}

/// Book files that can be imported. The AO3 "2/2" copy is a newer copy of "1/?".
fn templates() -> Vec<Vec<u8>> {
    vec![
        ao3_book(1, "Invented Harbour", "Ada Quill", "1/?"),
        ao3_book(1, "Invented Harbour", "Ada Quill", "2/2"),
        ao3_book(2, "Invented Lamps", "Ben Kerr", "2/2"),
        ffnet_book(3, "Invented Ferry", "Cara M"),
        plain_book("Invented Tide", "Dev P", "tide"),
    ]
}

const TITLES: [&str; 3] = ["Edited Title", "Another Title", "Third Title"];
const FANDOMS: [&str; 3] = ["Glass Harbour", "Lamp Song", "Ferry Lines"];
const COLOURS: [&str; 3] = ["#1d2f4a", "#7a3e2b", "#2b6e4f"];

fn random_op(rng: &mut Rng, lib: &Library, dir: &TempDir, tpl: &[Vec<u8>]) {
    let fics = lib.list_fics().unwrap();
    let pick_fic = |rng: &mut Rng| fics.get(rng.pick(fics.len())).map(|f| f.id);
    match rng.pick(11) {
        0 => {
            let k = rng.pick(tpl.len());
            let path = write(dir.path(), &format!("t{}.epub", rng.next()), &tpl[k]);
            match import_one(lib, &path) {
                ImportOutcome::NewerCopy { token, .. } => {
                    if rng.pick(2) == 0 {
                        let _ = lib.use_newer_copy(&token);
                    } else {
                        let _ = lib.discard_newer_copy(&token);
                    }
                }
                ImportOutcome::Failed { reason, .. } => panic!("import failed: {reason}"),
                _ => {}
            }
        }
        1 => {
            if let Some(id) = pick_fic(rng) {
                let patch = FicPatch {
                    title: (rng.pick(2) == 0).then(|| TITLES[rng.pick(3)].to_string()),
                    fandoms: (rng.pick(3) == 0).then(|| vec![FANDOMS[rng.pick(3)].to_string()]),
                    pairing: (rng.pick(3) == 0).then(|| Some("Ada/Ben".to_string())),
                    source: (rng.pick(3) == 0).then(|| SourcePatch {
                        site: [Site::Ao3, Site::Ffnet, Site::Other][rng.pick(3)],
                        url: (rng.pick(2) == 0).then(|| {
                            format!("https://www.fanfiction.net/s/{}/1/", 7000 + rng.pick(40))
                        }),
                    }),
                    ..Default::default()
                };
                let _ = lib.update_fic(id, patch);
                match rng.pick(4) {
                    0 => lib
                        .shelve(&[id], ["Comfort", "Plane"][rng.pick(2)], rng.pick(3) > 0)
                        .unwrap(),
                    1 => lib
                        .rename_shelf("Plane", [None, Some("Trips")][rng.pick(2)])
                        .unwrap(),
                    2 => {
                        let series = vec![SeriesPart {
                            number: None,
                            name: "Tides".into(),
                            part: 1 + rng.pick(4) as u32,
                        }];
                        let _ = lib.update_fic(
                            id,
                            FicPatch {
                                series: Some(series),
                                ..Default::default()
                            },
                        );
                    }
                    _ => {}
                }
            }
        }
        2 => {
            if let Some(id) = pick_fic(rng) {
                let status = [
                    ReadingStatus::ToRead,
                    ReadingStatus::Reading,
                    ReadingStatus::Read,
                ][rng.pick(3)];
                let _ = lib.set_reading_status(&[id], status);
            }
        }
        3 => {
            if let Some(id) = pick_fic(rng) {
                let _ = if rng.pick(2) == 0 {
                    lib.remove_fic(id)
                } else {
                    lib.put_back_fic(id)
                };
            }
        }
        4 => {
            let fandoms = lib.list_fandoms().unwrap();
            if let Some(f) = fandoms.get(rng.pick(fandoms.len().max(1))) {
                let _ = lib.set_fandom_colour(f.id, COLOURS[rng.pick(3)]);
            }
        }
        5 => {
            let fandoms = lib.list_fandoms().unwrap();
            if let Some(f) = fandoms.get(rng.pick(fandoms.len().max(1))) {
                let _ = lib.rename_fandom(f.id, FANDOMS[rng.pick(3)]);
            }
            if rng.pick(3) == 0 {
                let ids: Vec<i64> = lib
                    .list_fandoms()
                    .unwrap()
                    .iter()
                    .map(|f| f.id)
                    .take(2)
                    .collect();
                let _ = lib.merge_fandoms(&ids, FANDOMS[rng.pick(3)]);
            } else if let Some(name) = lib
                .list_fandoms()
                .unwrap()
                .iter()
                .find_map(|f| f.merged.first().cloned())
            {
                lib.unmerge_fandom(&name).unwrap();
            }
        }
        6 | 7 => {
            let open = lib.list_review(None).unwrap();
            if let Some(item) = open.get(rng.pick(open.len())) {
                let d = if rng.pick(2) == 0 {
                    Decision::Cut
                } else {
                    Decision::Keep
                };
                let _ = lib.answer(
                    &[ItemRef {
                        fic_id: item.fic_id,
                        id: item.id.clone(),
                    }],
                    d,
                );
            }
        }
        8 => {
            let _ = lib.undo_last_answer();
        }
        9 => {
            if let Some(id) = pick_fic(rng) {
                let _ = lib.reader_open(id);
                let spot = Spot {
                    chapter: rng.pick(2) as i64,
                    block: rng.pick(40) as i64,
                    ch: rng.pick(30) as i64,
                    text: String::new(),
                };
                let _ = lib.reader_save_spot(id, &spot, rng.pick(5) == 0);
            }
        }
        _ => {
            if let Some(id) = pick_fic(rng) {
                let marks = lib
                    .reader_open(id)
                    .map(|o| o.book.bookmarks)
                    .unwrap_or_default();
                match rng.pick(3) {
                    0 if !marks.is_empty() => {
                        let m = &marks[rng.pick(marks.len())];
                        let _ = lib.bookmark_remove(id, &m.id);
                    }
                    1 if !marks.is_empty() => {
                        let m = &marks[rng.pick(marks.len())];
                        let _ =
                            lib.bookmark_update(id, &m.id, Some(format!("note {}", rng.pick(9))));
                    }
                    _ => {
                        let spot = Spot {
                            chapter: rng.pick(2) as i64,
                            block: rng.pick(40) as i64,
                            ch: rng.pick(30) as i64,
                            text: String::new(),
                        };
                        let _ = lib.bookmark_add(id, &spot, None);
                    }
                }
            }
        }
    }
}

/// One sync in both directions. With `cut_short`, each side gets only part of the other's
/// books and some originals are not sent, as if the connection dropped.
fn sync_both(a: &Library, b: &Library, rng: &mut Rng, cut_short: bool) {
    let sa = a.export_state().unwrap();
    let sb = b.export_state().unwrap();
    for (dst, src, state) in [(a, b, sb), (b, a, sa)] {
        let mut state: LibraryState = state;
        if cut_short {
            let keep = rng.pick(state.fics.len() + 1);
            state.fics.truncate(keep);
        }
        let mut n = 0usize;
        let mut provide = |sha: &str| {
            n += 1;
            if cut_short && n.is_multiple_of(3) {
                None
            } else {
                src.original_bytes(sha)
            }
        };
        let report = dst.apply(&state, &mut provide).expect("apply runs");
        assert!(
            report.errors.is_empty() || cut_short,
            "errors: {:?}",
            report.errors
        );
    }
}

/// The part two libraries must agree on: live books, with the fields that are
/// not part of the merge (device names, the originals each keeps, added dates) cleared.
fn live_view(mut s: LibraryState) -> LibraryState {
    s.device_id.clear();
    s.device_name.clear();
    s.fics.retain(|f| !f.removed);
    s.fics.sort_by(|x, y| x.uid.cmp(&y.uid));
    let mut names: std::collections::BTreeSet<String> = Default::default();
    for f in &mut s.fics {
        f.shas.clear();
        f.added_at.clear();
        let list: Vec<String> = serde_json::from_str(&f.fandoms.value).unwrap_or_default();
        names.extend(list.into_iter().map(|n| n.to_lowercase()));
    }
    s.fandoms.retain(|f| names.contains(&f.name.to_lowercase()));
    s
}

/// Answers every removal ask on one side. Removing here makes both sides agree.
fn answer_all_asks(lib: &Library) {
    for ask in lib.removal_asks().unwrap() {
        lib.answer_removal(ask.fic_id, true).unwrap();
    }
}

fn settle(a: &Library, b: &Library, rng: &mut Rng) {
    for _ in 0..2 {
        sync_both(a, b, rng, false);
        answer_all_asks(a);
        answer_all_asks(b);
    }
    sync_both(a, b, rng, false);
}

#[test]
fn two_libraries_converge_under_random_edits_and_cut_short_syncs() {
    let tpl = templates();
    for seed in [7u64, 1234, 99] {
        let mut rng = Rng(seed);
        let (da, a) = library("sync-a");
        let (db, b) = library("sync-b");
        for round in 0..4 {
            for _ in 0..12 {
                let side = if rng.pick(2) == 0 {
                    (&a, &da)
                } else {
                    (&b, &db)
                };
                random_op(&mut rng, side.0, side.1, &tpl);
            }
            sync_both(&a, &b, &mut rng, round % 2 == 0);
        }
        settle(&a, &b, &mut rng);

        let sa = a.export_state().unwrap();
        let sb = b.export_state().unwrap();
        let (va, vb) = (live_view(sa.clone()), live_view(sb.clone()));
        if va != vb {
            for (x, y) in va.fics.iter().zip(vb.fics.iter()) {
                if x != y {
                    eprintln!("A: {x:#?}\nB: {y:#?}");
                    break;
                }
            }
            eprintln!("fic counts {} {}", va.fics.len(), vb.fics.len());
        }
        assert_eq!(va, vb, "seed {seed}: sides differ");

        // A second sync finds nothing to do.
        let plan = a.plan(&sb).unwrap();
        assert_eq!(
            plan.new_fics + plan.changed_fics + plan.asks,
            0,
            "seed {seed}: {plan:?}"
        );
        assert!(plan.needed_originals.is_empty(), "seed {seed}");
        let again = a.apply(&sb, &mut |sha| b.original_bytes(sha)).unwrap();
        assert_eq!(
            again.added + again.changed + again.asks_added,
            0,
            "seed {seed}"
        );
    }
}

#[test]
fn removal_ask_keep_is_not_asked_again_until_put_back_and_removed() {
    let (da, a) = library("ask-a");
    let (db, b) = library("ask-b");
    let src = write(
        da.path(),
        "x.epub",
        &ao3_book(5, "Invented Keep", "Ada Quill", "1/?"),
    );
    let id = fic_id(&import_one(&a, &src));
    let src_b = write(
        db.path(),
        "x.epub",
        &ao3_book(5, "Invented Keep", "Ada Quill", "1/?"),
    );
    import_one(&b, &src_b);
    let mut rng = Rng(3);
    a.remove_fic(id).unwrap();
    sync_both(&a, &b, &mut rng, false);
    let asks = b.removal_asks().unwrap();
    assert_eq!(asks.len(), 1, "b asks about the removal");
    let bid = asks[0].fic_id;
    b.answer_removal(bid, false).unwrap();
    sync_both(&a, &b, &mut rng, false);
    assert!(
        b.removal_asks().unwrap().is_empty(),
        "keep is not asked again"
    );
    assert!(b.get_fic(bid).is_ok(), "kept book stays on b");

    // Put back on a and remove again: the removal is new, so it is asked again.
    a.put_back_fic(id).unwrap();
    sync_both(&a, &b, &mut rng, false);
    a.remove_fic(id).unwrap();
    sync_both(&a, &b, &mut rng, false);
    assert_eq!(
        b.removal_asks().unwrap().len(),
        1,
        "a new removal is asked again"
    );
}

#[test]
fn undo_on_one_side_does_not_undo_answers_from_the_other() {
    let (da, a) = library("undo-a");
    let (db, b) = library("undo-b");
    let src = write(
        da.path(),
        "u.epub",
        &ao3_book(6, "Invented Undo", "Ada Quill", "2/2"),
    );
    let id = fic_id(&import_one(&a, &src));
    let src_b = write(
        db.path(),
        "u.epub",
        &ao3_book(6, "Invented Undo", "Ada Quill", "2/2"),
    );
    import_one(&b, &src_b);
    let mut rng = Rng(11);
    sync_both(&a, &b, &mut rng, false);
    let item = a.list_review(Some(id)).unwrap();
    let cuts = a.list_cuts(id).unwrap();
    let target = cuts
        .iter()
        .find(|p| p.kind != "Details page")
        .expect("a cut")
        .id
        .clone();
    a.answer(
        &[ItemRef {
            fic_id: id,
            id: target.clone(),
        }],
        Decision::Keep,
    )
    .unwrap();
    let _ = item;
    sync_both(&a, &b, &mut rng, false);
    // b's own undo must not take back a's answer, which came over in a sync.
    assert!(!b.undo_last_answer().unwrap(), "nothing made on b to undo");
    assert_eq!(
        b.get_fic(id).unwrap().cut_count,
        a.get_fic(id).unwrap().cut_count
    );
}

fn sync_once(a: &Library, b: &Library) {
    let (sa, sb) = (a.export_state().unwrap(), b.export_state().unwrap());
    a.apply(&sb, &mut |sha| b.original_bytes(sha)).unwrap();
    b.apply(&sa, &mut |sha| a.original_bytes(sha)).unwrap();
}

fn count(lib: &Library) -> usize {
    lib.list_fics().unwrap().len()
}

#[test]
fn two_fics_that_only_share_a_name_stay_two_fics() {
    // Same author, same title, different story numbers: one on each side.
    let (da, a) = library("same-a");
    let (db, b) = library("same-b");
    import_one(
        &a,
        &write(
            da.path(),
            "1.epub",
            &ffnet_book(71, "Drabbles", "Mira Pell"),
        ),
    );
    import_one(
        &b,
        &write(
            db.path(),
            "2.epub",
            &ffnet_book(72, "Drabbles", "Mira Pell"),
        ),
    );
    for _ in 0..2 {
        sync_once(&a, &b);
        assert_eq!((count(&a), count(&b)), (2, 2));
    }

    // One side has both a numbered copy and an unnumbered one with the same name.
    let (dc, c) = library("same-c");
    let (dd, d) = library("same-d");
    import_one(
        &c,
        &write(dc.path(), "1.epub", &ffnet_book(73, "Tide", "Oren Vale")),
    );
    sync_once(&c, &d);
    let file = write(dd.path(), "p.epub", &plain_book("Tide!", "Oren Vale", "p"));
    let id = fic_id(&import_one(&d, &file));
    d.update_fic(
        id,
        FicPatch {
            title: Some("Tide".into()),
            ..Default::default()
        },
    )
    .unwrap();
    for _ in 0..2 {
        sync_once(&c, &d);
        assert_eq!((count(&c), count(&d)), (2, 2));
    }
}

#[test]
fn an_empty_phone_fills_itself_from_the_pc() {
    let (da, a) = library("fill-a");
    let (_db, b) = library("fill-b");
    for (i, t) in templates().iter().enumerate().skip(1) {
        import_one(&a, &write(da.path(), &format!("{i}.epub"), t));
    }
    let id = a.list_fics().unwrap()[0].id;
    a.set_reading_status(&[id], ReadingStatus::Read).unwrap();
    let steps = std::cell::Cell::new((0, 0));
    b.apply_with(
        &a.export_state().unwrap(),
        &mut |sha| a.original_bytes(sha),
        &|done, total| steps.set((done, total)),
    )
    .unwrap();
    assert_eq!(count(&a), count(&b));
    assert_eq!(steps.get().0, steps.get().1, "progress reaches the end");
    for f in b.list_fics().unwrap() {
        assert!(b.clean_path(f.id).unwrap().exists());
        assert!(std::path::Path::new(&f.cover).exists());
    }
}

/// Two sides that both hold one book, synced once.
fn shared_book(tag: &str) -> (TempDir, Library, TempDir, Library, i64, i64) {
    let (da, a) = library(&format!("{tag}-a"));
    let (db, b) = library(&format!("{tag}-b"));
    let src = write(
        da.path(),
        "shared.epub",
        &plain_book("Invented Tide", "Dev P", "tide"),
    );
    let id_a = fic_id(&import_one(&a, &src));
    sync_once(&a, &b);
    let id_b = b.list_fics().unwrap()[0].id;
    (da, a, db, b, id_a, id_b)
}

fn spot_at(chapter: i64, block: i64, ch: i64) -> Spot {
    Spot {
        chapter,
        block,
        ch,
        text: String::new(),
    }
}

fn marks(lib: &Library, id: i64) -> Vec<String> {
    lib.reader_open(id)
        .unwrap()
        .book
        .bookmarks
        .into_iter()
        .map(|b| b.id)
        .collect()
}

#[test]
fn the_newest_spot_wins_on_both_sides_and_they_agree() {
    let (_da, a, _db, b, id_a, id_b) = shared_book("spot-newest");
    a.reader_open(id_a).unwrap();
    a.reader_save_spot(id_a, &spot_at(0, 2, 0), false).unwrap();
    b.reader_open(id_b).unwrap();
    b.reader_save_spot(id_b, &spot_at(1, 4, 0), false).unwrap();

    sync_once(&a, &b);
    let sa = a.export_state().unwrap().fics[0].spot.clone();
    let sb = b.export_state().unwrap().fics[0].spot.clone();
    assert_eq!(sa, sb);
    assert_eq!(
        sa.map(|s| s.chapter),
        Some(1),
        "the later spot is the one kept"
    );
    assert_eq!(
        a.reader_open(id_a).unwrap().book.spot.map(|s| s.chapter),
        Some(1)
    );
}

#[test]
fn bookmarks_from_both_sides_merge_and_a_removal_does_not_come_back() {
    let (_da, a, _db, b, id_a, id_b) = shared_book("marks");
    let from_a = a
        .bookmark_add(id_a, &spot_at(0, 1, 0), Some("on a".into()))
        .unwrap();
    let from_b = b.bookmark_add(id_b, &spot_at(1, 2, 0), None).unwrap();
    sync_once(&a, &b);
    sync_once(&a, &b);
    assert_eq!(marks(&a, id_a).len(), 2);
    assert_eq!(marks(&b, id_b).len(), 2);

    a.bookmark_remove(id_a, &from_a.id).unwrap();
    sync_once(&a, &b);
    assert_eq!(marks(&b, id_b), vec![from_b.id.clone()]);
    // Old state from the other side may come back in, but the removal stays.
    sync_once(&b, &a);
    sync_once(&a, &b);
    assert_eq!(marks(&a, id_a), vec![from_b.id.clone()]);
    assert_eq!(marks(&b, id_b), vec![from_b.id]);
    let removed_rows = a.export_state().unwrap().fics[0]
        .bookmarks
        .iter()
        .filter(|m| m.removed)
        .count();
    assert_eq!(
        removed_rows, 1,
        "the removed row is still there to be sent on"
    );
}

#[test]
fn a_spot_change_rebuilds_nothing_and_only_asks_for_a_refresh() {
    let (_da, a, _db, b, id_a, id_b) = shared_book("quiet");
    // Opening moves the book to Reading, which is a real change. Send it first, so the
    // spot below is the only thing that differs.
    a.reader_open(id_a).unwrap();
    sync_once(&a, &b);
    a.reader_save_spot(id_a, &spot_at(0, 3, 0), false).unwrap();
    a.bookmark_add(id_a, &spot_at(0, 5, 0), None).unwrap();

    let clean = b.clean_path(id_b).unwrap();
    let before = std::fs::read(&clean).unwrap();
    let modified = std::fs::metadata(&clean).unwrap().modified().unwrap();
    let state = a.export_state().unwrap();
    let report = b.apply(&state, &mut |sha| a.original_bytes(sha)).unwrap();
    assert_eq!(
        (
            report.added,
            report.changed,
            report.asks_added,
            report.skipped
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(report.quiet, 1, "one book's reader state came in");
    assert_eq!(
        std::fs::read(&clean).unwrap(),
        before,
        "the clean copy is not rebuilt"
    );
    assert_eq!(
        std::fs::metadata(&clean).unwrap().modified().unwrap(),
        modified
    );

    let again = b.apply(&state, &mut |sha| a.original_bytes(sha)).unwrap();
    assert_eq!(again.quiet, 0, "nothing new the second time");
    let plan = b.plan(&a.export_state().unwrap()).unwrap();
    assert_eq!(plan.new_fics + plan.changed_fics + plan.asks, 0);
    assert_eq!(marks(&b, id_b).len(), 1);
}

#[test]
fn an_old_state_without_reader_fields_still_reads() {
    let (_da, a, _db, _b, _id_a, _id_b) = shared_book("old-state");
    let mut json: serde_json::Value = serde_json::to_value(a.export_state().unwrap()).unwrap();
    for fic in json["fics"].as_array_mut().unwrap() {
        fic.as_object_mut().unwrap().remove("spot");
        fic.as_object_mut().unwrap().remove("bookmarks");
    }
    let old: LibraryState = serde_json::from_value(json).expect("older state parses");
    assert!(old
        .fics
        .iter()
        .all(|f| f.spot.is_none() && f.bookmarks.is_empty()));
}

#[test]
fn chapters_added_on_one_side_reach_the_other_and_both_show_new_chapters() {
    // Invented story on FF.net: a PC adds a chapter, the phone gets it by sync.
    let (da, a) = library("checks-sync-a");
    let (_db, b) = library("checks-sync-b");
    let src = write(
        da.path(),
        "ff.epub",
        &book(
            "Quay Ledger",
            "Ila Brandt",
            "https://www.fanfiction.net/s/5151/2/",
            vec![
                chapter(
                    "One",
                    "<p>Mara lit the lamp at the quay and watched the boats come in.</p>".into(),
                ),
                chapter(
                    "Two",
                    "<p>The ledger had a second page, and Ila read every line of it aloud.</p>"
                        .into(),
                ),
            ],
        ),
    );
    let id_a = fic_id(&import_one(&a, &src));
    sync_once(&a, &b);
    let id_b = b.list_fics().unwrap()[0].id;

    let page_text = "The ledger had a second page, and Ila read every line of it aloud.";
    let added = vec![(
        "Three".to_string(),
        "<p>By morning the tide had taken the stones and left the gulls behind.</p>".to_string(),
    )];
    assert_eq!(
        a.check_ffnet(id_a, page_text, &added, &Fill::default())
            .unwrap(),
        CheckResult::Added(1)
    );
    sync_once(&a, &b);

    let on_a = a
        .list_fics()
        .unwrap()
        .into_iter()
        .find(|f| f.id == id_a)
        .unwrap();
    let on_b = b
        .list_fics()
        .unwrap()
        .into_iter()
        .find(|f| f.id == id_b)
        .unwrap();
    assert_eq!(on_a.new_chapters, 1, "the PC shows the new chapter");
    assert_eq!(on_b.new_chapters, 1, "the phone shows it too");
    assert_eq!(on_b.chapters, 3, "the phone has the chapter");

    // Opening the book on the phone clears the count there, and a sync does not bring it back.
    b.reader_open(id_b).unwrap();
    sync_once(&b, &a);
    let on_a = a
        .list_fics()
        .unwrap()
        .into_iter()
        .find(|f| f.id == id_a)
        .unwrap();
    assert_eq!(on_a.new_chapters, 1, "the PC has not opened it yet");
    sync_once(&a, &b);
    let on_b = b
        .list_fics()
        .unwrap()
        .into_iter()
        .find(|f| f.id == id_b)
        .unwrap();
    assert_eq!(on_b.new_chapters, 0);
}

/// A book deleted for good leaves nothing on this device, does not come back from the other
/// one, is asked about there, and can be added again by hand.
#[test]
fn a_book_deleted_for_good_stays_away_until_it_is_added_again() {
    let (da, db) = (TempDir::new("del-a"), TempDir::new("del-b"));
    let a = Library::open(da.path()).unwrap();
    let b = Library::open(db.path()).unwrap();
    let body = |t: &str| {
        book(
            t,
            "Ila Brandt",
            &format!("urn:invented:{t}"),
            vec![chapter(
                "One",
                "<p>The boats were all in by noon.</p>".into(),
            )],
        )
    };
    let path = write(da.path(), "gone.epub", &body("Gone Boats"));
    let id = fic_id(&import_one(&a, &path));
    let sync = || {
        let (sa, sb) = (a.export_state().unwrap(), b.export_state().unwrap());
        a.apply(&sb, &mut |sha| b.original_bytes(sha)).unwrap();
        b.apply(&sa, &mut |sha| a.original_bytes(sha)).unwrap();
    };
    sync();
    assert_eq!(b.list_fics().unwrap().len(), 1);

    assert!(a.delete_fic(id).is_err(), "it must be removed first");
    a.remove_fic(id).unwrap();
    a.delete_fic(id).unwrap();
    assert!(a.list_fics().unwrap().is_empty());
    for dir in ["originals", "clean", "covers"] {
        let left = std::fs::read_dir(da.path().join(dir)).unwrap().count();
        assert_eq!(left, 0, "nothing is left in {dir}");
    }

    sync();
    sync();
    assert!(a.list_fics().unwrap().is_empty(), "it does not come back");
    assert_eq!(b.list_fics().unwrap().len(), 1, "the other copy is safe");
    assert_eq!(b.removal_asks().unwrap().len(), 1, "the other side asks");

    // A new book never gets the old id.
    let other = write(da.path(), "other.epub", &body("Other Boats"));
    assert_ne!(fic_id(&import_one(&a, &other)), id);
    // Added again, it is a normal book on both sides.
    import_one(&a, &path);
    sync();
    assert_eq!(a.list_fics().unwrap().len(), 2);
    assert_eq!(b.list_fics().unwrap().len(), 2);
    assert!(b.removal_asks().unwrap().is_empty());
}

#[test]
fn where_a_book_is_from_reaches_the_other_side() {
    let (_da, a, _db, b, id_a, id_b) = shared_book("source");
    a.update_fic(
        id_a,
        FicPatch {
            source: Some(SourcePatch {
                site: Site::Ao3,
                url: Some("https://archiveofourown.org/works/7788/chapters/1".into()),
            }),
            ..Default::default()
        },
    )
    .unwrap();
    sync_once(&a, &b);
    let d = b.get_fic(id_b).unwrap();
    assert_eq!(d.fic.site, Site::Ao3);
    assert_eq!(
        d.source_url.as_deref(),
        Some("https://archiveofourown.org/works/7788")
    );
}
