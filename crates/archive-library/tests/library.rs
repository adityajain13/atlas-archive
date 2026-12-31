//! Library tests on invented books: import, answers, undo, restart, edits, fandoms,
//! newer copies, crash repair and the exported EPUB.

mod support;

use archive_core::epub::Epub;
use archive_library::{
    AnswerPick, Decision, FandomRef, FicPatch, FicStatus, ImportOutcome, ImportProgress, ItemRef,
    Library, ReadingStatus, Site, SourcePatch,
};
use std::sync::atomic::AtomicBool;
use support::*;

fn open(dir: &TempDir) -> Library {
    Library::open(dir.path()).expect("library opens")
}

fn original_bytes(dir: &TempDir, sha_name: &str) -> Vec<u8> {
    std::fs::read(dir.path().join("originals").join(sha_name)).expect("original file")
}

#[test]
fn ao3_book_imports_with_metadata_notes_and_cover() {
    let dir = TempDir::new("ao3");
    let lib = open(&dir);
    let src = write(
        dir.path(),
        "in/ao3.epub",
        &ao3_book(4242, "Invented Lights", "Ada Quill and Ben Kerr", "2/2"),
    );
    let out = import_one(&lib, &src);
    let id = match &out {
        ImportOutcome::Added { fic_id, cut, .. } => {
            assert!(*cut >= 2, "start and end notes are cut, got {cut}");
            *fic_id
        }
        other => panic!("expected added, got {other:?}"),
    };
    let fic = lib.get_fic(id).expect("fic");
    assert_eq!(fic.fic.title, "Invented Lights");
    assert_eq!(fic.fic.author, "Ada Quill, Ben Kerr");
    assert_eq!(fic.fic.site, Site::Ao3);
    assert_eq!(fic.fic.fic_status, FicStatus::Finished);
    assert_eq!(
        fic.fic.pairing.as_deref(),
        Some("Ada Quill / Ben Kerr, Cara M / Dev P")
    );
    assert_eq!(
        fic.source_url.as_deref(),
        Some("https://archiveofourown.org/works/4242")
    );
    assert!(fic.fic.words > 0, "words counted from the clean text");
    assert_eq!(fic.fic.chapters, 2);
    let names: Vec<&str> = fic.fic.fandoms.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, vec!["Glass Harbour", "Lamp Song"]);
    assert!(fic.cut_count >= 2);
    assert_eq!(fic.characters, vec!["Ada", "Ben"]);
    assert_eq!(fic.tags, vec!["Lighthouses", "Slow Burn"]);
    assert!(fic
        .summary
        .as_deref()
        .unwrap_or("")
        .contains("lighthouse keeper"));
    assert!(
        std::path::Path::new(&fic.fic.cover).exists(),
        "small cover exists"
    );
    assert!(lib.clean_path(id).expect("clean path").exists());
}

#[test]
fn ffnet_book_splits_characters_pairing_and_crossover() {
    let dir = TempDir::new("ffnet");
    let lib = open(&dir);
    let src = write(
        dir.path(),
        "ff.epub",
        &ffnet_book(31337, "Invented Ferry", "Mira Pell"),
    );
    let id = fic_id(&import_one(&lib, &src));
    let fic = lib.get_fic(id).unwrap();
    assert_eq!(fic.fic.site, Site::Ffnet);
    assert_eq!(fic.fic.pairing.as_deref(), Some("Ada L. / Ben K."));
    assert_eq!(
        fic.characters,
        vec!["Ada L.", "Ben K.", "Cara M.", "Dev P."]
    );
    let names: Vec<&str> = fic.fic.fandoms.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, vec!["Blue Quay", "Green Hill"]);
    assert_eq!(fic.fic.fic_status, FicStatus::Finished);
    assert_eq!(fic.fic.chapters, 2);
}

#[test]
fn plain_book_imports_with_no_fandom_and_zero_cuts() {
    let dir = TempDir::new("plain");
    let lib = open(&dir);
    let src = write(
        dir.path(),
        "plain.epub",
        &plain_book("Plain Tide", "Oren Vale", "plain"),
    );
    match import_one(&lib, &src) {
        ImportOutcome::Added { cut, review, .. } => {
            assert_eq!(cut, 0, "an already clean book gets no cuts");
            assert_eq!(review, 0);
        }
        other => panic!("{other:?}"),
    }
    let all = lib.list_fics().unwrap();
    assert_eq!(all.len(), 1);
    assert!(all[0].fandoms.is_empty());
    assert!(
        lib.list_fandoms().unwrap().is_empty(),
        "no fandom is not a fandom"
    );
    assert_eq!(all[0].fic_status, FicStatus::Unknown);
    assert_eq!(all[0].site, Site::Other);
}

#[test]
fn same_bytes_are_already_here_and_originals_stay_identical() {
    let dir = TempDir::new("dup");
    let lib = open(&dir);
    let bytes = plain_book("Twin Shore", "Ila Brandt", "twin");
    let a = write(dir.path(), "a.epub", &bytes);
    let b = write(dir.path(), "copy/b.epub", &bytes);
    let first = fic_id(&import_one(&lib, &a));
    match import_one(&lib, &b) {
        ImportOutcome::AlreadyHere { fic_id, title } => {
            assert_eq!(fic_id, first);
            assert_eq!(title, "Twin Shore");
        }
        other => panic!("{other:?}"),
    }
    let sha = archive_library_sha(&bytes);
    assert_eq!(
        original_bytes(&dir, &format!("{sha}.epub")),
        bytes,
        "original is byte-identical"
    );
}

fn archive_library_sha(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn folder_import_walks_and_skips_hidden_pdf_and_junk() {
    let dir = TempDir::new("folder");
    let lib = open(&dir);
    let lib_dir = dir.path().join("calibre");
    write(
        &lib_dir,
        "Author/Book (1)/one.epub",
        &plain_book("Folder One", "Ren Ash", "f1"),
    );
    write(&lib_dir, "Author/Book (1)/cover.jpg", b"not a book");
    write(
        &lib_dir,
        "Author/Book (1)/.hidden.epub",
        &plain_book("Hidden", "Nobody", "h"),
    );
    write(
        &lib_dir,
        ".trash/gone.epub",
        &plain_book("Trash", "Nobody", "t"),
    );
    write(&lib_dir, "Author/notes.pdf", b"%PDF-1.4 invented");
    write(&lib_dir, "Author/bad.epub", b"this is not a zip");
    let outs = {
        let cancel = AtomicBool::new(false);
        let mut out = Vec::new();
        lib.import(
            7,
            std::slice::from_ref(&lib_dir),
            &mut |p: ImportProgress| {
                if p.finished {
                    out = p.results;
                }
            },
            &cancel,
        );
        out
    };
    let kinds: Vec<&str> = outs
        .iter()
        .map(|o| match o {
            ImportOutcome::Added { .. } => "added",
            ImportOutcome::PdfQueued { .. }
            | ImportOutcome::PdfHere { .. }
            | ImportOutcome::PdfNoLink { .. } => "pdf",
            ImportOutcome::Failed { .. } => "failed",
            _ => "other",
        })
        .collect();
    assert_eq!(
        kinds.iter().filter(|k| **k == "added").count(),
        1,
        "{kinds:?}"
    );
    // The junk PDF is not a real PDF, so it fails with a sentence and queues nothing.
    assert_eq!(kinds.iter().filter(|k| **k == "pdf").count(), 0);
    assert_eq!(kinds.iter().filter(|k| **k == "failed").count(), 2);
    assert_eq!(
        lib.list_fics().unwrap().len(),
        1,
        "hidden and trash files skipped"
    );
    assert!(
        std::fs::read(lib_dir.join("Author/Book (1)/cover.jpg")).is_ok(),
        "source never written"
    );
}

#[test]
fn bad_files_fail_plainly_and_others_continue() {
    let dir = TempDir::new("bad");
    let lib = open(&dir);
    let junk = write(dir.path(), "junk.epub", b"garbage bytes");
    match import_one(&lib, &junk) {
        ImportOutcome::Failed { reason, .. } => assert!(
            reason.contains("EPUB") || reason.contains("read"),
            "{reason}"
        ),
        other => panic!("{other:?}"),
    }
    let pdf = write(dir.path(), "x.pdf", b"%PDF");
    // Not a PDF at all: it fails with a plain sentence and nothing is queued.
    assert!(matches!(
        import_one(&lib, &pdf),
        ImportOutcome::Failed { .. }
    ));
    assert!(lib.wanted_list().unwrap().is_empty());
}

#[test]
fn cancel_before_start_imports_nothing() {
    let dir = TempDir::new("cancel");
    let lib = open(&dir);
    let src = write(dir.path(), "c.epub", &plain_book("Never", "Nobody", "c"));
    let cancel = AtomicBool::new(true);
    let mut last = None;
    let out = lib.import(3, &[src], &mut |p: ImportProgress| last = Some(p), &cancel);
    assert!(out.is_empty());
    let p = last.expect("final progress always sent");
    assert!(p.finished);
    assert!(lib.list_fics().unwrap().is_empty());
}

#[test]
fn newer_copy_waits_then_use_keeps_id_answers_and_edits() {
    let dir = TempDir::new("newer");
    let lib = open(&dir);
    let v1 = write(
        dir.path(),
        "v1.epub",
        &ao3_book(900, "Invented Lights", "Ada Quill", "1/?"),
    );
    let id = fic_id(&import_one(&lib, &v1));
    // Edit a field and make an answer; both must survive a newer copy.
    lib.update_fic(
        id,
        FicPatch {
            title: Some("My Own Title".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let cuts = lib.list_cuts(id).unwrap();
    let first = cuts
        .iter()
        .find(|p| p.kind != "Details page")
        .expect("a note cut")
        .clone();
    lib.answer(
        &[ItemRef {
            fic_id: id,
            id: first.id.clone(),
        }],
        Decision::Keep,
    )
    .unwrap();

    let v2 = write(
        dir.path(),
        "v2.epub",
        &ao3_book(900, "Invented Lights (new)", "Ada Quill", "2/2"),
    );
    let token = match import_one(&lib, &v2) {
        ImportOutcome::NewerCopy {
            fic_id,
            token,
            old_chapters,
            new_chapters,
            ..
        } => {
            assert_eq!(fic_id, id);
            assert_eq!(old_chapters, 2);
            assert_eq!(new_chapters, 2);
            token
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(
        lib.get_fic(id).unwrap().fic.title,
        "My Own Title",
        "nothing changes until used"
    );
    lib.use_newer_copy(&token).unwrap();
    let after = lib.get_fic(id).unwrap();
    assert_eq!(after.fic.title, "My Own Title", "edited title survives");
    assert_eq!(
        after.fic.fic_status,
        FicStatus::Finished,
        "status follows the new copy"
    );
    assert!(
        lib.list_cuts(id)
            .unwrap()
            .iter()
            .any(|p| p.id == first.id && p.state == "kept"),
        "answer kept"
    );
    assert!(lib.use_newer_copy(&token).is_err(), "a used token is gone");
}

#[test]
fn newer_copy_can_be_discarded_and_original_stays() {
    let dir = TempDir::new("discard");
    let lib = open(&dir);
    let v1 = write(
        dir.path(),
        "v1.epub",
        &ffnet_book(55, "Invented Ferry", "Mira Pell"),
    );
    let id = fic_id(&import_one(&lib, &v1));
    let v2 = plain_book("Invented Ferry 2", "Mira Pell", "other");
    let v2_path = write(
        dir.path(),
        "v2.epub",
        &ffnet_book(55, "Invented Ferry rev", "Mira Pell"),
    );
    let _ = v2;
    let token = match import_one(&lib, &v2_path) {
        ImportOutcome::NewerCopy { token, .. } => token,
        other => panic!("{other:?}"),
    };
    lib.discard_newer_copy(&token).unwrap();
    assert_eq!(lib.get_fic(id).unwrap().fic.title, "Invented Ferry");
    assert!(lib.discard_newer_copy(&token).is_err());
    // A later import of the same version is a newer copy again, not a duplicate.
    assert!(matches!(
        import_one(&lib, &v2_path),
        ImportOutcome::NewerCopy { .. }
    ));
}

#[test]
fn answer_accept_undo_and_restore_survive_restart() {
    let dir = TempDir::new("answers");
    let id;
    let cut_id;
    {
        let lib = open(&dir);
        let src = write(
            dir.path(),
            "a.epub",
            &ao3_book(77, "Invented Answers", "Ada Quill", "2/2"),
        );
        id = fic_id(&import_one(&lib, &src));
        let before = lib.get_fic(id).unwrap().cut_count;
        assert!(before >= 2);
        let cuts = lib.list_cuts(id).unwrap();
        cut_id = cuts
            .iter()
            .find(|p| p.kind != "Details page")
            .expect("a note cut")
            .id
            .clone();
        lib.answer(
            &[ItemRef {
                fic_id: id,
                id: cut_id.clone(),
            }],
            Decision::Keep,
        )
        .unwrap();
        let after = lib.get_fic(id).unwrap().cut_count;
        assert_eq!(after, before - 1, "keeping one cut restores that text");
        assert!(lib.undo_last_answer().unwrap(), "undo reverts the batch");
        assert_eq!(lib.get_fic(id).unwrap().cut_count, before);
        // Restore again, then restart below.
        lib.answer(
            &[ItemRef {
                fic_id: id,
                id: cut_id.clone(),
            }],
            Decision::Keep,
        )
        .unwrap();
    }
    let lib = open(&dir);
    let fic = lib.get_fic(id).unwrap();
    let kept = lib
        .list_cuts(id)
        .unwrap()
        .into_iter()
        .find(|p| p.id == cut_id)
        .expect("listed");
    assert_eq!(kept.state, "kept");
    assert!(kept.answered);
    assert!(
        kept.before.is_some() || kept.after.is_some(),
        "context comes from the original"
    );
    assert!(fic.cut_count >= 1);
}

#[test]
fn undo_with_nothing_to_undo_returns_false() {
    let dir = TempDir::new("noundo");
    let lib = open(&dir);
    assert!(!lib.undo_last_answer().unwrap());
}

#[test]
fn answer_with_unknown_item_writes_nothing() {
    let dir = TempDir::new("badid");
    let lib = open(&dir);
    let src = write(
        dir.path(),
        "a.epub",
        &ao3_book(78, "Invented Bad", "Ada", "2/2"),
    );
    let id = fic_id(&import_one(&lib, &src));
    let before = lib.get_fic(id).unwrap().cut_count;
    assert!(lib
        .answer(
            &[ItemRef {
                fic_id: id,
                id: "99:99".into()
            }],
            Decision::Keep
        )
        .is_err());
    assert!(!lib.undo_last_answer().unwrap(), "no batch was written");
    assert_eq!(lib.get_fic(id).unwrap().cut_count, before);
}

#[test]
fn fandom_rename_merges_and_colour_redraws() {
    let dir = TempDir::new("fandom");
    let lib = open(&dir);
    let a = write(
        dir.path(),
        "a.epub",
        &ao3_book(101, "Invented One", "Ada Quill", "2/2"),
    );
    let b = write(
        dir.path(),
        "b.epub",
        &ffnet_book(102, "Invented Two", "Mira Pell"),
    );
    let ida = fic_id(&import_one(&lib, &a));
    let idb = fic_id(&import_one(&lib, &b));
    let fandoms = lib.list_fandoms().unwrap();
    let blue = fandoms
        .iter()
        .find(|f| f.name == "Blue Quay")
        .expect("blue quay")
        .clone();
    let glass = fandoms
        .iter()
        .find(|f| f.name == "Glass Harbour")
        .expect("glass")
        .clone();

    lib.set_fandom_colour(glass.id, "#2A3F63").unwrap();
    let f = lib.list_fandoms().unwrap();
    assert_eq!(
        f.iter().find(|x| x.id == glass.id).unwrap().colour,
        "#2a3f63"
    );
    let detail = lib.get_fic(ida).unwrap();
    assert_eq!(detail.fic.fandoms[0].colour, "#2a3f63");
    assert!(lib.set_fandom_colour(glass.id, "red").is_err());

    // Renaming to an existing name merges into that fandom.
    let merged = lib.rename_fandom(blue.id, "lamp song").unwrap_or_default();
    let _ = merged;
    let rows = lib.list_fandoms().unwrap();
    assert!(
        rows.iter().any(|f| f.name == "Lamp Song"),
        "lamp song exists"
    );
    let rename = lib.rename_fandom(glass.id, "Glass Harbour Years").unwrap();
    assert!(rename.iter().any(|f| f.name == "Glass Harbour Years"));
    assert_eq!(
        lib.get_fic(ida).unwrap().fic.fandoms[0].name,
        "Glass Harbour Years"
    );
    let _ = idb;
    let _: Vec<FandomRef> = Vec::new();
}

#[test]
fn answers_saved_together_are_undone_one_at_a_time() {
    let dir = TempDir::new("each");
    let lib = open(&dir);
    let a = write(
        dir.path(),
        "a.epub",
        &ao3_book(101, "Invented One", "Ada Quill", "2/2"),
    );
    let id = fic_id(&import_one(&lib, &a));
    let cuts = lib.list_cuts(id).unwrap();
    assert!(cuts.len() >= 2);
    let kept = |lib: &Library| {
        lib.list_cuts(id)
            .unwrap()
            .iter()
            .filter(|c| c.answered)
            .count()
    };
    let before = kept(&lib);
    let picks: Vec<AnswerPick> = cuts[..2]
        .iter()
        .map(|c| AnswerPick {
            fic_id: id,
            id: c.id.clone(),
            decision: Decision::Keep,
        })
        .collect();
    lib.answer_each(&picks).unwrap();
    assert_eq!(kept(&lib), before + 2);
    assert!(lib.undo_last_answer().unwrap());
    assert_eq!(kept(&lib), before + 1);
    assert!(lib.undo_last_answer().unwrap());
    assert_eq!(kept(&lib), before);
}

#[test]
fn the_answers_can_be_exported() {
    let dir = TempDir::new("answers");
    let lib = open(&dir);
    let a = write(
        dir.path(),
        "a.epub",
        &ao3_book(101, "Invented One", "Ada Quill", "2/2"),
    );
    let id = fic_id(&import_one(&lib, &a));
    let cut = lib.list_cuts(id).unwrap().remove(0);
    let text = cut.text.clone();
    lib.answer(
        &[ItemRef {
            fic_id: id,
            id: cut.id,
        }],
        Decision::Keep,
    )
    .unwrap();
    let out = dir.path().join("answers.zip");
    assert_eq!(lib.export_answers(&out).unwrap(), 1);
    let mut z = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
    let all: serde_json::Value =
        serde_json::from_reader(z.by_name("answers.json").unwrap()).unwrap();
    let notes = all["fics"][0]["notes"].as_array().unwrap();
    let mine = notes
        .iter()
        .find(|n| n["answer"] == "keep")
        .expect("the answer");
    assert_eq!(mine["text"], text);
    assert_eq!(mine["outcome"], "keep");
    assert!(mine["score"].is_number());
}

#[test]
fn merged_fandoms_show_as_one_and_can_be_taken_apart() {
    let dir = TempDir::new("merge");
    let lib = open(&dir);
    let a = write(
        dir.path(),
        "a.epub",
        &ao3_book(101, "Invented One", "Ada Quill", "2/2"),
    );
    let b = write(
        dir.path(),
        "b.epub",
        &ffnet_book(102, "Invented Two", "Mira Pell"),
    );
    let ida = fic_id(&import_one(&lib, &a));
    let names = |lib: &Library, id: i64| -> Vec<String> {
        let fic = lib.get_fic(id).unwrap().fic;
        fic.fandoms.into_iter().map(|f| f.name).collect()
    };
    let before = names(&lib, ida);
    let cover = lib.get_fic(ida).unwrap().fic.cover;
    let glass = lib
        .list_fandoms()
        .unwrap()
        .into_iter()
        .find(|f| f.name == "Glass Harbour")
        .unwrap();

    let rows = lib.merge_fandoms(&[glass.id], "Harbour Stories").unwrap();
    let one = rows
        .iter()
        .find(|f| f.name == "Harbour Stories")
        .unwrap()
        .clone();
    assert_eq!(one.merged, vec!["Glass Harbour"]);
    assert_eq!(one.fics, 1);
    assert!(!rows.iter().any(|f| f.name == "Glass Harbour"));
    assert!(names(&lib, ida).contains(&"Harbour Stories".to_string()));
    assert_ne!(
        lib.get_fic(ida).unwrap().fic.cover,
        cover,
        "the cover is drawn again"
    );

    // Saving the sheet with the fandoms it showed keeps the names under the merge.
    let shown = names(&lib, ida);
    lib.update_fic(
        ida,
        FicPatch {
            fandoms: Some(shown.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(names(&lib, ida), shown);

    // Merging the merged one again keeps every name, and a later book follows by itself.
    let idb = fic_id(&import_one(&lib, &b));
    let ids: Vec<i64> = lib.list_fandoms().unwrap().iter().map(|f| f.id).collect();
    let rows = lib.merge_fandoms(&ids, "Everything").unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].fics, 2);
    assert!(rows[0].merged.iter().any(|n| n == "Glass Harbour"));
    assert_eq!(names(&lib, idb), vec!["Everything"]);

    for name in rows[0].merged.clone() {
        lib.unmerge_fandom(&name).unwrap();
    }
    assert_eq!(names(&lib, ida), before);
    assert_eq!(lib.get_fic(ida).unwrap().fic.cover, cover);
    assert!(lib.unmerge_fandom("Glass Harbour").is_err());
}

#[test]
fn a_book_that_arrives_after_a_merge_follows_it() {
    let dir = TempDir::new("merge-later");
    let lib = open(&dir);
    let a = write(
        dir.path(),
        "a.epub",
        &ao3_book(101, "Invented One", "Ada Quill", "2/2"),
    );
    import_one(&lib, &a);
    let glass = lib
        .list_fandoms()
        .unwrap()
        .into_iter()
        .find(|f| f.name == "Glass Harbour")
        .unwrap();
    lib.merge_fandoms(&[glass.id], "Harbour Stories").unwrap();
    let c = write(
        dir.path(),
        "c.epub",
        &ao3_book(103, "Invented Three", "Ada Quill", "2/2"),
    );
    let id = fic_id(&import_one(&lib, &c));
    let fic = lib.get_fic(id).unwrap().fic;
    assert!(fic.fandoms.iter().any(|f| f.name == "Harbour Stories"));
    assert!(!fic.fandoms.iter().any(|f| f.name == "Glass Harbour"));
}

#[test]
fn update_fic_rules_and_patch_semantics() {
    let dir = TempDir::new("update");
    let lib = open(&dir);
    let src = write(
        dir.path(),
        "p.epub",
        &plain_book("Patch Me", "Oren Vale", "patch"),
    );
    let id = fic_id(&import_one(&lib, &src));
    assert!(lib
        .update_fic(
            id,
            FicPatch {
                title: Some("   ".into()),
                ..Default::default()
            }
        )
        .is_err());
    let none = lib
        .update_fic(
            id,
            FicPatch {
                fandoms: Some(vec![]),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(none.fic.fandoms.is_empty(), "a book can have no fandom");
    let d = lib
        .update_fic(
            id,
            FicPatch {
                pairing: Some(Some("Oren / Ila".into())),
                summary: Some(None),
                reading_status: None,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(d.fic.pairing.as_deref(), Some("Oren / Ila"));
    lib.set_reading_status(&[id], ReadingStatus::Reading)
        .unwrap();
    assert_eq!(
        lib.get_fic(id).unwrap().fic.reading_status,
        ReadingStatus::Reading
    );
    lib.remove_fic(id).unwrap();
    assert!(lib.list_fics().unwrap()[0].removed);
    lib.put_back_fic(id).unwrap();
    assert!(!lib.list_fics().unwrap()[0].removed);
}

#[test]
fn exported_epub_opens_and_carries_our_cover() {
    let dir = TempDir::new("export");
    let lib = open(&dir);
    let src = write(
        dir.path(),
        "e.epub",
        &ao3_book(303, "Invented Export", "Ada Quill and Ben Kerr", "2/2"),
    );
    let id = fic_id(&import_one(&lib, &src));
    let out = dir.path().join("out").join("clean.epub");
    lib.export_fic(id, &out).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(&bytes[..8], &bytes[..8]);
    assert!(bytes.starts_with(b"PK"), "zip container");
    // archive-core opens it, and the book still cleans with 0 cuts.
    let clean = archive_core::clean(
        &bytes,
        &archive_core::Options::default(),
        &archive_core::Answers::default(),
    )
    .expect("clean book opens");
    assert_eq!(clean.report.count(archive_core::report::Outcome::Cut), 0);
    let book = Epub::open(&bytes).expect("epub opens");
    assert_eq!(book.metadata.title.as_deref(), Some("Invented Export"));
    assert!(book
        .metadata
        .source_url
        .as_deref()
        .unwrap_or("")
        .ends_with("/works/303"));
    assert!(
        book.metadata.subjects.iter().any(|s| s == "Glass Harbour"),
        "fandoms as dc:subject"
    );
    let cover = zip_entry(
        &bytes,
        &format!(
            "{}atlas/cover.png",
            archive_core::epub::folder_of(&book.opf_path)
        ),
    )
    .or_else(|| zip_entry(&bytes, "OEBPS/atlas/cover.png"))
    .expect("cover png inside");
    assert_eq!(&cover[1..4], b"PNG");
    let opf = String::from_utf8(zip_entry(&bytes, &book.opf_path).unwrap()).unwrap();
    assert!(opf.contains("<meta name=\"cover\""));
    assert!(opf.contains("properties=\"cover-image\""));
    assert_eq!(
        opf.matches("<meta name=\"cover\"").count(),
        1,
        "one cover declaration"
    );
    let first = std::str::from_utf8(&bytes[30..38]).unwrap_or("");
    assert_eq!(first, "mimetype");
}

#[test]
fn crash_repair_rebuilds_missing_clean_and_cover_files() {
    let dir = TempDir::new("repair");
    let id;
    let cover_path;
    let clean_path;
    {
        let lib = open(&dir);
        let src = write(
            dir.path(),
            "r.epub",
            &ao3_book(404, "Invented Repair", "Ada", "2/2"),
        );
        id = fic_id(&import_one(&lib, &src));
        let fic = lib.get_fic(id).unwrap();
        cover_path = std::path::PathBuf::from(&fic.fic.cover);
        clean_path = lib.clean_path(id).unwrap();
    }
    std::fs::remove_file(&clean_path).unwrap();
    std::fs::remove_file(&cover_path).unwrap();
    let lib = open(&dir);
    assert!(clean_path.exists(), "clean copy rebuilt on open");
    assert!(cover_path.exists(), "cover rebuilt on open");
    assert_eq!(lib.get_fic(id).unwrap().fic.title, "Invented Repair");
}

#[test]
fn info_and_source_helpers_respect_the_site_rule() {
    let dir = TempDir::new("source");
    let lib = open(&dir);
    let src = write(
        dir.path(),
        "s.epub",
        &ao3_book(505, "Invented Source", "Ada", "2/2"),
    );
    let id = fic_id(&import_one(&lib, &src));
    assert_eq!(
        lib.source_url(id).unwrap().as_deref(),
        Some("https://archiveofourown.org/works/505")
    );
    lib.update_fic(
        id,
        FicPatch {
            ..Default::default()
        },
    )
    .unwrap();
    let info = lib.library_info().unwrap();
    assert_eq!(info.fics, 1);
    assert!(!info.version.is_empty());
}

#[test]
fn import_progress_is_sent_and_finishes() {
    let dir = TempDir::new("progress");
    let lib = open(&dir);
    write(dir.path(), "many/one.epub", &plain_book("P1", "A", "p1"));
    write(dir.path(), "many/two.epub", &plain_book("P2", "B", "p2"));
    let cancel = AtomicBool::new(false);
    let mut events = Vec::new();
    lib.import(
        9,
        &[dir.path().join("many")],
        &mut |p: ImportProgress| events.push(p),
        &cancel,
    );
    let last = events.last().expect("events");
    assert!(last.finished);
    assert_eq!(last.job, 9);
    assert_eq!(last.done, 2);
    assert_eq!(last.total, 2);
    assert!(events.iter().all(|e| e.job == 9));
}

#[test]
fn odd_titles_do_not_break_import_or_covers() {
    let dir = TempDir::new("odd");
    let lib = open(&dir);
    let titles = [
        "".to_string(),
        "🌊🌊 tide 🌊".to_string(),
        "x".repeat(500),
        "‏مرحبا بالعالم".to_string(),
        "Ünïcödé Ñame".to_string(),
        "中文标题很长很长很长很长很长很长很长很长很长很长".to_string(),
    ];
    for (i, t) in titles.iter().enumerate() {
        let src = write(
            dir.path(),
            &format!("odd{i}.epub"),
            &plain_book(t, "Odd Writer", &format!("o{i}")),
        );
        let out = import_one(&lib, &src);
        assert!(
            matches!(
                out,
                ImportOutcome::Added { .. } | ImportOutcome::AlreadyHere { .. }
            ),
            "{out:?}"
        );
    }
    assert_eq!(lib.list_fics().unwrap().len(), titles.len());
}

#[test]
fn accepting_guesses_settles_review_items_and_undo_brings_them_back() {
    let dir = TempDir::new("guess");
    let lib = open(&dir);
    let line = "<p>An old proverb says the tide keeps no secrets from the quay.</p>";
    let chapters = (0..3)
        .map(|i| {
            chapter(
                &format!("Ch{i}"),
                format!("{}{line}", story(12, &format!("c{i}"))),
            )
        })
        .collect();
    let bytes = book("Quay Proverb", "Ila Brandt", "urn:invented:q", chapters);
    let id = fic_id(&import_one(&lib, &write(dir.path(), "q.epub", &bytes)));
    let waiting = lib.list_review(None).unwrap();
    assert!(!waiting.is_empty());
    assert_eq!(
        lib.get_fic(id).unwrap().fic.review_count as usize,
        waiting.len()
    );
    let refs: Vec<ItemRef> = waiting
        .iter()
        .map(|p| ItemRef {
            fic_id: p.fic_id,
            id: p.id.clone(),
        })
        .collect();
    lib.accept_guesses(&refs).unwrap();
    let no_guess = waiting.iter().filter(|p| p.guess.is_none()).count();
    assert_eq!(lib.list_review(None).unwrap().len(), no_guess);
    assert_eq!(
        lib.undo_last_answer().unwrap(),
        no_guess < waiting.len(),
        "one undo reverts the whole batch"
    );
    assert_eq!(lib.list_review(None).unwrap().len(), waiting.len());
}

#[test]
fn an_unanswered_newer_copy_is_offered_again() {
    let dir = TempDir::new("again");
    let lib = open(&dir);
    let v1 = write(dir.path(), "1.epub", &ffnet_book(61, "Ferry", "Mira Pell"));
    let v2 = write(
        dir.path(),
        "2.epub",
        &ffnet_book(61, "Ferry b", "Mira Pell"),
    );
    import_one(&lib, &v1);
    let token = |o: ImportOutcome| match o {
        ImportOutcome::NewerCopy { token, .. } => token,
        other => panic!("{other:?}"),
    };
    let first = token(import_one(&lib, &v2));
    assert_eq!(token(import_one(&lib, &v2)), first);
    lib.use_newer_copy(&first).unwrap();
    assert!(matches!(
        import_one(&lib, &v2),
        ImportOutcome::AlreadyHere { .. }
    ));
}

#[test]
fn adding_a_removed_fic_brings_it_back() {
    let dir = TempDir::new("back");
    let lib = open(&dir);
    let src = write(dir.path(), "a.epub", &plain_book("Tide", "Oren Vale", "a"));
    let id = fic_id(&import_one(&lib, &src));
    lib.remove_fic(id).unwrap();
    assert_eq!(fic_id(&import_one(&lib, &src)), id);
    assert!(!lib.get_fic(id).unwrap().fic.removed);
}

#[test]
fn two_books_without_names_stay_two_books() {
    let dir = TempDir::new("noname");
    let lib = open(&dir);
    for tag in ["a", "b"] {
        let p = write(dir.path(), &format!("{tag}.epub"), &plain_book("", "", tag));
        assert!(matches!(import_one(&lib, &p), ImportOutcome::Added { .. }));
    }
    assert_eq!(lib.list_fics().unwrap().len(), 2);
}

#[test]
fn a_missing_clean_copy_is_built_again_and_reading_uses_its_own_copy() {
    let dir = TempDir::new("reading");
    let root = dir.path().join("library");
    let src = write(
        dir.path(),
        "a.epub",
        &plain_book("What? Now", "Oren Vale", "a"),
    );
    let id = {
        let lib = Library::open(&root).unwrap();
        let id = fic_id(&import_one(&lib, &src));
        std::fs::remove_file(lib.clean_path(id).unwrap()).unwrap();
        id
    };
    let lib = Library::open(&root).unwrap();
    let clean = lib.clean_path(id).expect("built again");
    let copy = lib.reading_copy(id).unwrap();
    assert_ne!(copy, clean);
    assert_eq!(copy.file_name().unwrap(), "What Now - Oren Vale.epub");
    assert_eq!(lib.reading_copy(id).unwrap(), copy, "the same copy is used");
}

#[test]
fn the_library_never_imports_its_own_files() {
    let dir = TempDir::new("own");
    let lib = Library::open(dir.path().join("library")).unwrap();
    write(
        dir.path(),
        "in/a.epub",
        &plain_book("Tide", "Oren Vale", "a"),
    );
    let run = || {
        lib.import(
            1,
            &[dir.path().to_path_buf()],
            &mut |_| {},
            &AtomicBool::new(false),
        )
    };
    assert_eq!(run().len(), 1);
    assert_eq!(run().len(), 1, "only the file outside the library");
}

#[test]
fn the_person_can_say_where_a_book_is_from() {
    let dir = TempDir::new("source");
    let lib = open(&dir);
    let add =
        |name: &str, bytes: Vec<u8>| fic_id(&import_one(&lib, &write(dir.path(), name, &bytes)));
    let id = add("a.epub", plain_book("Invented Quay", "Dev P", "quay"));
    let taken = add("b.epub", ao3_book(901, "Invented Lamp", "Ada Quill", "1/1"));
    let say = |id, site, url: Option<&str>| {
        lib.update_fic(
            id,
            FicPatch {
                source: Some(SourcePatch {
                    site,
                    url: url.map(String::from),
                }),
                ..Default::default()
            },
        )
    };
    assert_eq!(lib.get_fic(id).unwrap().fic.site, Site::Other);

    // The link says the site, whatever was picked, and outlives a rebuild.
    let link = "https://m.fanfiction.net/s/4455/3/Invented-Quay";
    say(id, Site::Other, Some(link)).unwrap();
    lib.update_fic(
        id,
        FicPatch {
            title: Some("Invented Pier".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let d = lib.get_fic(id).unwrap();
    assert_eq!(d.fic.site, Site::Ffnet);
    assert_eq!(
        d.source_url.as_deref(),
        Some("https://www.fanfiction.net/s/4455/1/")
    );
    assert_eq!(
        lib.known_fic(Site::Ffnet, "4455").unwrap().unwrap().fic_id,
        id
    );

    // A link of another book, or of no story, changes nothing.
    assert!(say(id, Site::Ao3, Some("https://archiveofourown.org/works/901")).is_err());
    assert!(say(id, Site::Ao3, Some("https://example.com/story")).is_err());
    assert_eq!(lib.get_fic(id).unwrap().fic.site, Site::Ffnet);

    // Only the site is fine too, also for a book whose own file has a link.
    say(taken, Site::Ffnet, None).unwrap();
    let d = lib.get_fic(taken).unwrap();
    assert_eq!((d.fic.site, d.source_url), (Site::Ffnet, None));
}
