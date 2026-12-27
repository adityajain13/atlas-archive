//! Two libraries on invented books: random edits on each side, syncs in both
//! directions with some cut short, and checks that both sides end the same.

mod support;

use archive_library::{
    Decision, FicPatch, ImportOutcome, ItemRef, Library, LibraryState, ReadingStatus,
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
    match rng.pick(9) {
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
                    ..Default::default()
                };
                let _ = lib.update_fic(id, patch);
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
            if let Some(f) = fandoms.get(rng.pick(fandoms.len())) {
                let _ = lib.set_fandom_colour(f.id, COLOURS[rng.pick(3)]);
            }
        }
        5 => {
            let fandoms = lib.list_fandoms().unwrap();
            if let Some(f) = fandoms.get(rng.pick(fandoms.len())) {
                let _ = lib.rename_fandom(f.id, FANDOMS[rng.pick(3)]);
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
        _ => {
            let _ = lib.undo_last_answer();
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
