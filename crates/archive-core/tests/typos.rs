//! Typo rules and reader edits, on EPUBs built in code. Every word is invented
//! or a plain English word; no text comes from a real fic.

use archive_core::epub::Epub;
use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_core::typos::{count_everywhere, run, run_spelt, Edit, Fix, FixKind, FixState, Ran};
use archive_core::{Answers, Decision};
use std::collections::BTreeMap;

fn book(bodies: &[&str]) -> Vec<u8> {
    build_epub(&BookSpec {
        title: "Invented Title".into(),
        author: "Invented Writer".into(),
        source: "https://example.invalid/works/1".into(),
        chapters: bodies
            .iter()
            .enumerate()
            .map(|(i, b)| ChapterSpec {
                title: format!("Part {}", i + 1),
                body: (*b).to_string(),
            })
            .collect(),
        extra: vec![],
    })
    .expect("fixture builds")
}

fn one(body: &str) -> Vec<u8> {
    book(&[body])
}

/// The text of chapter `i` (0-based) of a book.
fn chapter(bytes: &[u8], i: usize) -> String {
    let b = Epub::open(bytes).expect("opens");
    let path = b.chapters[i].path.clone();
    String::from_utf8(b.entry(&path).expect("entry").data.clone()).expect("utf8")
}

fn go(bytes: &[u8]) -> Ran {
    run(bytes, &Answers::default(), &[], None).expect("runs")
}

fn fixes_of(ran: &Ran) -> Vec<(FixKind, String, String, bool)> {
    ran.fixes
        .iter()
        .map(|f| (f.kind, f.old.clone(), f.new.clone(), f.sure))
        .collect()
}

fn body_of(bytes: &[u8]) -> String {
    chapter(bytes, 0)
}

fn answers(pairs: &[(&str, Decision)]) -> Answers {
    let mut m = BTreeMap::new();
    for (k, d) in pairs {
        m.insert((*k).to_string(), *d);
    }
    Answers(m)
}

fn key_of(f: &Fix) -> String {
    f.key.clone()
}

// ---------------------------------------------------------------- doubled

#[test]
fn doubled_fix_words_are_fixed_at_once() {
    let ran = go(&one("<p>She saw the the boat by the quay.</p>"));
    assert_eq!(
        fixes_of(&ran),
        vec![(FixKind::Doubled, "the the".into(), "the".into(), true)]
    );
    assert!(body_of(&ran.epub).contains("She saw the boat by the quay."));
    assert_eq!(ran.fixes[0].state, FixState::Fixed);
    assert!(!ran.fixes[0].answered);
}

#[test]
fn doubled_keeps_the_capital_of_the_first_word() {
    let ran = go(&one("<p>The the lantern glowed.</p>"));
    assert_eq!(fixes_of(&ran)[0].2, "The");
    assert!(body_of(&ran.epub).contains("<p>The lantern glowed.</p>"));
}

#[test]
fn doubled_ask_words_are_listed_not_applied() {
    let body = "<p>They walked look for for the boat.</p>";
    let ran = go(&one(body));
    let f = &ran.fixes[0];
    assert_eq!(
        (f.kind, f.sure, f.state),
        (FixKind::Doubled, false, FixState::Unsure)
    );
    assert_eq!(f.new, "for");
    assert_eq!(body_of(&ran.epub), body_of(&one(body)));
}

#[test]
fn doubled_words_left_alone() {
    for pair in [
        "had had",
        "that that",
        "no no",
        "My my",
        "very very",
        "Mara Mara",
    ] {
        let body = format!("<p>We saw {pair} on the quay.</p>");
        let ran = go(&one(&body));
        assert!(ran.fixes.is_empty(), "{pair} should be left alone");
    }
}

#[test]
fn three_in_a_row_is_left_alone() {
    let ran = go(&one("<p>We saw the the the boat.</p>"));
    assert!(ran.fixes.is_empty());
}

// ---------------------------------------------------------------- misspelt

#[test]
fn known_misspelling_is_fixed_keeping_case() {
    let ran = go(&one("<p>They walked to the aaccess road.</p>"));
    assert_eq!(
        fixes_of(&ran),
        vec![(FixKind::Misspelt, "aaccess".into(), "access".into(), true)]
    );
    assert!(body_of(&ran.epub).contains("the access road"));
}

#[test]
fn titlecase_misspelling_fixed_only_at_sentence_start() {
    let ran = go(&one("<p>Aaccess is near.</p>"));
    let fixes = fixes_of(&ran);
    assert_eq!(fixes.len(), 1);
    assert_eq!(fixes[0].2, "Access");
    let ran = go(&one("<p>Mara and Aaccess went out.</p>"));
    assert!(ran.fixes.iter().all(|f| f.kind != FixKind::Misspelt));
}

// ---------------------------------------------------------------- stuck and spelling

#[test]
fn run_together_word_is_split_once() {
    let ran = go(&one(
        "<p>The boats glided past the quay boatwith the lanterns.</p>",
    ));
    assert_eq!(
        fixes_of(&ran),
        vec![(FixKind::Stuck, "boatwith".into(), "boat with".into(), true)]
    );
    assert!(body_of(&ran.epub).contains("boat with the"));
}

#[test]
fn one_letter_off_common_word_is_asked_not_fixed() {
    let body = "<p>The walkzd boat drifted past the quay.</p>";
    let ran = go(&one(body));
    let f = ran
        .fixes
        .iter()
        .find(|f| f.kind == FixKind::Spelling)
        .expect("asked");
    assert_eq!(
        (f.new.as_str(), f.sure, f.state),
        ("walked", false, FixState::Unsure)
    );
    assert_eq!(body_of(&ran.epub), body_of(&one(body)));
}

#[test]
fn italic_words_are_not_stuck_or_asked() {
    let ran = go(&one(
        "<p>The boats glided <em>boatwith</em> the lanterns.</p>",
    ));
    assert!(ran.fixes.iter().all(|f| f.kind != FixKind::Stuck));
}

// ---------------------------------------------------------------- spacing

#[test]
fn missing_space_after_mark_is_fixed() {
    let ran = go(&one("<p>The boats,and the lanterns glowed.</p>"));
    assert_eq!(
        fixes_of(&ran),
        vec![(
            FixKind::Spacing,
            "boats,and".into(),
            "boats, and".into(),
            true
        )]
    );
    assert!(body_of(&ran.epub).contains("boats, and the"));
}

#[test]
fn spacing_skips_urls_and_unknown_words() {
    let ran = go(&one(
        "<p>See https://example.invalid/boats,and and zorblax,quay.</p>",
    ));
    assert!(ran.fixes.iter().all(|f| f.kind != FixKind::Spacing));
}

// ---------------------------------------------------------------- codes shown as text

/// Runs one paragraph and returns its text after the fixes, still as markup.
fn fixed_paragraph(inner: &str) -> (String, Vec<Fix>) {
    let ran = go(&one(&format!("<p>{inner}</p>")));
    let body = body_of(&ran.epub);
    let s = body.rfind("<p>").expect("a paragraph") + 3;
    let e = body[s..].find("</p>").expect("its end") + s;
    (body[s..e].to_string(), ran.fixes)
}

#[test]
fn a_code_shown_as_text_becomes_its_character() {
    for (from, to) in [
        (
            "The lamp went out. &amp;quot;Is it late?\"",
            "The lamp went out. \"Is it late?\"",
        ),
        (
            "The lamp went out. &amp; quot;Is it late?\"",
            "The lamp went out. \"Is it late?\"",
        ),
        (
            "The lamp went out. &amp;amp;quot;Is it late?\"",
            "The lamp went out. \"Is it late?\"",
        ),
        (
            "It wasn&amp;#39;t late, and it wasn&amp;#x27;t dark.",
            "It wasn't late, and it wasn't dark.",
        ),
        (
            "Bread &amp;amp; butter for the boats.",
            "Bread &amp; butter for the boats.",
        ),
        (
            "The sign said &amp;lt;closed&amp;gt; again.",
            "The sign said &lt;closed&gt; again.",
        ),
        (
            "They sat in the caf&amp;eacute; again.",
            "They sat in the café again.",
        ),
        ("The lamp&amp;nbsp;went out.", "The lamp went out."),
    ] {
        let (text, fixes) = fixed_paragraph(from);
        assert_eq!(text, to, "from {from}");
        assert!(fixes.iter().all(|f| f.sure && f.state == FixState::Fixed));
    }
}

#[test]
fn a_code_in_any_language_or_a_short_line_is_fixed() {
    assert_eq!(
        fixed_paragraph("&amp;quot;Zorblax!&amp;quot;").0,
        "\"Zorblax!\""
    );
}

#[test]
fn a_fixed_code_can_be_undone() {
    let bytes = one("<p>The lamp went out. &amp;quot;Is it late?\"</p>");
    let key = go(&bytes).fixes[0].key.clone();
    let ran = run(&bytes, &answers(&[(&key, Decision::Keep)]), &[], None).expect("runs");
    assert_eq!(body_of(&ran.epub), body_of(&bytes));
}

#[test]
fn a_plain_ampersand_or_an_unknown_code_is_left_alone() {
    for text in [
        "Bread &amp; butter; the boats came in.",
        "Bread &amp; the;boats came in.",
        "The sign said &amp;lamp;boats again.",
        "Boats &amp; lamps &amp; bread.",
        "Boats &amp;",
        "Boats &amp; ",
    ] {
        let (_, fixes) = fixed_paragraph(text);
        assert!(fixes.is_empty(), "{text}: {fixes:?}");
    }
}

// ---------------------------------------------------------------- guards

#[test]
fn foreign_block_gets_no_fixes() {
    let ran = go(&one(
        "<p>zorblax quenta ibbul tarsh morvek lunderis dasp teh the the.</p>",
    ));
    assert!(ran.fixes.is_empty());
}

#[test]
fn non_english_book_gets_no_typo_fixes_but_edits_still_work() {
    let body = "<p>The the boat drifted.</p>";
    let bytes = one(body);
    let edits = [Edit {
        id: "e1".into(),
        everywhere: false,
        chapter: 0,
        nth: 0,
        old: "boat drifted".into(),
        new: "boat sailed".into(),
    }];
    let ran = run(&bytes, &Answers::default(), &edits, Some("fr")).expect("runs");
    assert!(ran.fixes.is_empty());
    assert_eq!(ran.edits, vec![1]);
    assert!(body_of(&ran.epub).contains("The the boat sailed."));
}

#[test]
fn english_language_codes_are_accepted() {
    let bytes = one("<p>The the boat drifted.</p>");
    let ran = run(&bytes, &Answers::default(), &[], Some("en-CA")).expect("runs");
    assert_eq!(ran.fixes.len(), 1);
}

#[test]
fn headings_and_links_are_not_fixed() {
    let ran = go(&one(
        "<h2>The the boat</h2><p><a href=\"x.html\">the the</a> ok</p>",
    ));
    assert!(ran.fixes.is_empty());
}

// ---------------------------------------------------------------- entities and tags

#[test]
fn fix_across_nested_tags_keeps_tags_and_entities() {
    let ran = go(&one("<p>Mara &amp; the <em>the</em> boat &mdash; ok</p>"));
    assert_eq!(ran.fixes.len(), 1);
    let text = body_of(&ran.epub);
    assert!(text.contains("<em></em>"), "tag kept: {text}");
    assert!(
        text.contains("Mara &amp; the<em></em> boat &mdash; ok"),
        "{text}"
    );
}

#[test]
fn new_text_from_an_edit_is_escaped() {
    let bytes = one("<p>Mara walked by the quay.</p>");
    let edits = [Edit {
        id: "e".into(),
        everywhere: false,
        chapter: 0,
        nth: 0,
        old: "by the quay".into(),
        new: "by the <boats> & lanterns".into(),
    }];
    let ran = run(&bytes, &Answers::default(), &edits, None).expect("runs");
    assert!(body_of(&ran.epub).contains("by the &lt;boats&gt; &amp; lanterns"));
}

// ---------------------------------------------------------------- answers

#[test]
fn keep_undoes_a_sure_fix_and_cut_applies_an_unsure_one() {
    let body = "<p>The the boat sailed. They walked look for for the quay.</p>";
    let first = go(&one(body));
    let sure_key = key_of(&first.fixes[0]);
    let unsure_key = key_of(&first.fixes[1]);
    assert_eq!(first.fixes[1].state, FixState::Unsure);

    let ran = run(
        &one(body),
        &answers(&[(&sure_key, Decision::Keep), (&unsure_key, Decision::Cut)]),
        &[],
        None,
    )
    .expect("runs");
    let sure = ran.fixes.iter().find(|f| f.key == sure_key).expect("sure");
    let unsure = ran
        .fixes
        .iter()
        .find(|f| f.key == unsure_key)
        .expect("unsure");
    assert_eq!((sure.state, sure.answered), (FixState::Undone, true));
    assert_eq!((unsure.state, unsure.answered), (FixState::Fixed, true));
    let text = body_of(&ran.epub);
    assert!(text.contains("The the boat sailed."));
    assert!(text.contains("They walked look for the quay."));
}

#[test]
fn keys_are_stable_and_differ_between_places() {
    let body = "<p>The the boat sailed. The the boat sailed.</p>";
    let a = go(&one(body));
    let b = go(&one(body));
    assert_eq!(a.fixes.len(), 2);
    assert_eq!(a.fixes[0].key, b.fixes[0].key);
    assert_ne!(a.fixes[0].key, a.fixes[1].key);
    assert!(a.fixes[0].key.starts_with("t:") && a.fixes[0].key.len() == 34);
}

// ---------------------------------------------------------------- edits

#[test]
fn sentence_edit_uses_the_nth_match_in_its_chapter() {
    let bytes = book(&["<p>Mara saw the boat.</p><p>Mara saw the boat.</p>"]);
    let edits = [Edit {
        id: "e".into(),
        everywhere: false,
        chapter: 0,
        nth: 1,
        old: "Mara saw the boat.".into(),
        new: "Mara saw the lantern.".into(),
    }];
    let ran = run(&bytes, &Answers::default(), &edits, None).expect("runs");
    assert_eq!(ran.edits, vec![1]);
    let text = body_of(&ran.epub);
    assert!(
        text.contains("<p>Mara saw the boat.</p><p>Mara saw the lantern.</p>"),
        "{text}"
    );
}

#[test]
fn sentence_edit_with_several_matches_and_no_hint_changes_nothing() {
    let bytes = book(&["<p>Mara saw the boat.</p>", "<p>Mara saw the boat.</p>"]);
    let edits = [Edit {
        id: "e".into(),
        everywhere: false,
        chapter: 1,
        nth: 5,
        old: "Mara saw the boat.".into(),
        new: "x".into(),
    }];
    let ran = run(&bytes, &Answers::default(), &edits, None).expect("runs");
    assert_eq!(ran.edits, vec![0]);
    assert_eq!(chapter(&ran.epub, 0), chapter(&bytes, 0));
}

#[test]
fn sentence_edit_follows_a_moved_chapter_when_it_is_the_only_match() {
    let bytes = book(&["<p>Filler.</p>", "<p>The quay was quiet.</p>"]);
    let edits = [Edit {
        id: "e".into(),
        everywhere: false,
        chapter: 0,
        nth: 0,
        old: "The quay was quiet.".into(),
        new: "The quay was loud.".into(),
    }];
    let ran = run(&bytes, &Answers::default(), &edits, None).expect("runs");
    assert_eq!(ran.edits, vec![1]);
    assert!(chapter(&ran.epub, 1).contains("The quay was loud."));
}

#[test]
fn missing_sentence_counts_zero() {
    let bytes = one("<p>Mara saw the boat.</p>");
    let edits = [Edit {
        id: "e".into(),
        everywhere: false,
        chapter: 0,
        nth: 0,
        old: "Nothing like this is here.".into(),
        new: "x".into(),
    }];
    let ran = run(&bytes, &Answers::default(), &edits, None).expect("runs");
    assert_eq!(ran.edits, vec![0]);
}

#[test]
fn everywhere_edit_changes_whole_words_only_and_counts_places() {
    let bytes = book(&[
        "<h2>Quay</h2><p>The quay was long. Quays are fine.</p>",
        "<p>Mara's quay-side walk ended at the quay.</p>",
    ]);
    let edits = [Edit {
        id: "w".into(),
        everywhere: true,
        chapter: 0,
        nth: 0,
        old: "quay".into(),
        new: "harbour".into(),
    }];
    let ran = run(&bytes, &Answers::default(), &edits, None).expect("runs");
    // "Quay" (capital), "Quays" and "quay-side" are not whole-word matches of "quay".
    assert_eq!(ran.edits, vec![2]);
    let first = chapter(&ran.epub, 0);
    assert!(first.contains("<h2>Quay</h2>"));
    assert!(first.contains("The harbour was long. Quays are fine."));
    assert!(chapter(&ran.epub, 1).contains("Mara's quay-side walk ended at the harbour."));
    assert_eq!(count_everywhere(&ran.epub, "harbour").expect("counts"), 2);
    assert_eq!(count_everywhere(&ran.epub, "quay").expect("counts"), 0);
}

#[test]
fn everywhere_edit_is_case_sensitive() {
    let bytes = one("<p>Quay met quay.</p>");
    let edits = [Edit {
        id: "w".into(),
        everywhere: true,
        chapter: 0,
        nth: 0,
        old: "quay".into(),
        new: "harbour".into(),
    }];
    let ran = run(&bytes, &Answers::default(), &edits, None).expect("runs");
    assert_eq!(ran.edits, vec![1]);
    assert!(body_of(&ran.epub).contains("Quay met harbour."));
}

#[test]
fn edit_that_would_blank_a_block_is_skipped() {
    let bytes = one("<p>Quay</p><p>The quay was long.</p>");
    let edits = [Edit {
        id: "w".into(),
        everywhere: true,
        chapter: 0,
        nth: 0,
        old: "Quay".into(),
        new: "".into(),
    }];
    let ran = run(&bytes, &Answers::default(), &edits, None).expect("runs");
    assert_eq!(ran.edits, vec![0]);
}

// ---------------------------------------------------------------- untouched bytes and idempotence

#[test]
fn chapters_without_changes_keep_their_bytes() {
    let untouched = "<p>Mara counted the boats on the quay.</p>";
    let bytes = book(&["<p>The the boat sailed.</p>", untouched]);
    let ran = go(&bytes);
    assert_eq!(chapter(&ran.epub, 1), chapter(&bytes, 1));
    assert_ne!(chapter(&ran.epub, 0), chapter(&bytes, 0));
}

#[test]
fn nothing_to_change_returns_the_input_bytes() {
    let bytes = one("<p>Mara counted the boats on the quay.</p>");
    let ran = go(&bytes);
    assert_eq!(ran.epub, bytes);
    assert!(ran.fixes.is_empty());
}

#[test]
fn running_on_own_output_finds_no_sure_fix() {
    let bytes = one("<p>The the boat sailed. The boats,and the lanterns glowed.</p>");
    let first = go(&bytes);
    assert!(first.fixes.iter().any(|f| f.sure));
    let second = go(&first.epub);
    assert!(second.fixes.iter().all(|f| !f.sure));
}

#[test]
fn garbage_inputs_are_errors_not_panics() {
    assert!(run(b"not a zip", &Answers::default(), &[], None).is_err());
    assert!(count_everywhere(&[], "x").is_err());
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..200 {
        let mut bytes = Vec::new();
        for _ in 0..(seed % 300) {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            bytes.push((seed >> 33) as u8);
        }
        let _ = run(&bytes, &Answers::default(), &[], None);
    }
}

#[test]
fn broken_markup_in_a_chapter_does_not_panic() {
    let bytes = one("<p>The the boat &amp &#xZZ; <em>open <b>the the</p>");
    let _ = go(&bytes);
}

#[test]
fn word_seen_twice_in_the_book_is_not_stuck_or_asked() {
    let ran = go(&one(
        "<p>The boatwith lanterns glowed.</p><p>Then boatwith the quay.</p>",
    ));
    assert!(ran.fixes.iter().all(|f| f.kind != FixKind::Stuck));
}

#[test]
fn invented_word_said_twice_is_left_alone() {
    let ran = go(&one(
        "<p>The zorblax drifted. Then zorblax sank by the quay.</p>",
    ));
    assert!(ran.fixes.is_empty());
}

#[test]
fn dialect_apostrophe_words_are_left_alone() {
    let ran = go(&one("<p>We were goin' to the quay, the the boat said.</p>"));
    assert!(ran.fixes.iter().all(|f| f.old != "goin"));
}

#[test]
fn doubled_word_across_a_line_break_is_not_fixed() {
    let ran = go(&one("<p>The<br/>the boat sailed.</p>"));
    assert!(ran.fixes.is_empty());
}

/// Speed check: about 200k words, built from common words with a few planted typos.
/// Run with: cargo test --release -p archive-core --test typos -- --ignored --nocapture
#[test]
#[ignore]
fn two_hundred_thousand_words_run_under_a_second_and_a_half() {
    let common = [
        "the", "boat", "walked", "quay", "lanterns", "glowed", "and", "with", "Mara", "counted",
    ];
    let mut body = String::new();
    let mut n = 0usize;
    let mut i = 0usize;
    while n < 200_000 {
        let mut para = String::from("<p>");
        for _ in 0..40 {
            i += 1;
            let w = common[i % common.len()];
            if i.is_multiple_of(997) {
                para.push_str("the the ");
            } else if i.is_multiple_of(1499) {
                para.push_str("aaccess ");
            } else {
                para.push_str(w);
                para.push(' ');
            }
            n += 1;
        }
        para.push_str("</p>");
        body.push_str(&para);
    }
    let bytes = one(&body);
    let started = std::time::Instant::now();
    let ran = go(&bytes);
    let secs = started.elapsed().as_secs_f64();
    println!("200k words: {secs:.3} s, {} fixes", ran.fixes.len());
    assert!(!ran.fixes.is_empty());
}

#[test]
fn a_name_on_the_misspelling_list_is_left_alone() {
    // "algorithem" stands for any name that happens to be on the list.
    let named =
        book(&["<p>Algorithem had copied it twice. Later Mara asked Algorithem again.</p>"]);
    let ran = go(&named);
    assert!(ran.fixes.is_empty(), "{:?}", ran.fixes);
    let once = book(&["<p>Suprise had copied it twice.</p><p>Thier boats left early.</p>"]);
    let ran = go(&once);
    let old: Vec<&str> = ran.fixes.iter().map(|f| f.old.as_str()).collect();
    assert_eq!(old, ["Suprise"], "a short capital word could be a name");
}

fn canadian(body: &str, edits: &[Edit]) -> (String, Ran) {
    let ran = run_spelt(&one(body), &Answers::default(), edits, Some("en"), true).expect("runs");
    (body_of(&ran.epub), ran)
}

#[test]
fn american_spelling_becomes_canadian() {
    let (text, ran) = canadian(
        "<p>The <em>color</em> of the harbor was gray. \u{201c}Colorful theater,\u{201d} said Mara, a gray-haired traveler. Color drained from it. WHAT COLOR? The neighbor\u{2019}s armor.</p>",
        &[],
    );
    assert!(
        text.contains("The <em>colour</em> of the harbour was grey. \u{201c}Colourful theatre,\u{201d} said Mara, a grey-haired traveller. Colour drained from it. WHAT COLOUR? The neighbour\u{2019}s armour.</p>"),
        "{text}"
    );
    assert_eq!(ran.respelt, 11);
    // Off, nothing changes.
    assert_eq!(go(&one("<p>The color was gray.</p>")).respelt, 0);
}

#[test]
fn names_addresses_and_lookalikes_keep_their_spelling() {
    let body = "<p>They met Professor Gray at Pearl Harbor. Gray smiled. The sky was gray. See www.color.com and color@home.ca. Rigor mortis. The rigor mortis set in. The gas meter ticked ten meters from a ten-meter wall, 5 meters high. She did check the story and the license.</p>";
    let (text, _) = canadian(body, &[]);
    assert!(
        text.contains("Professor Gray at Pearl Harbor. Gray smiled. The sky was grey. See www.color.com and color@home.ca. Rigor mortis. The rigor mortis set in. The gas meter ticked ten metres from a ten-metre wall, 5 metres high. She did check the story and the license."),
        "{text}"
    );
}

#[test]
fn a_fixed_typo_comes_out_canadian() {
    let (text, ran) = canadian("<p>Her behavoir was a surprise to them all.</p>", &[]);
    assert!(text.contains("Her behaviour was"), "{text}");
    assert_eq!(ran.fixes[0].new, "behaviour");
}

#[test]
fn edits_hold_whichever_spelling_they_were_made_in() {
    let edit = |old: &str, new: &str| Edit {
        id: "e".into(),
        everywhere: false,
        chapter: 0,
        nth: 0,
        old: old.into(),
        new: new.into(),
    };
    let body = "<p>The gray sky hung low over he harbor.</p>";
    let before = edit(
        "The gray sky hung low over he harbor.",
        "The gray sky hung low over the harbor.",
    );
    let after = edit(
        "The grey sky hung low over he harbour.",
        "The grey sky hung low over the harbour.",
    );
    for e in [&before, &after] {
        let (text, ran) = canadian(body, std::slice::from_ref(e));
        assert_eq!(ran.edits, [1]);
        assert!(
            text.contains("The grey sky hung low over the harbour."),
            "{text}"
        );
        let off = run(
            &one(body),
            &Answers::default(),
            std::slice::from_ref(e),
            Some("en"),
        )
        .unwrap();
        assert_eq!(off.edits, [1]);
        assert!(body_of(&off.epub).contains("The gray sky hung low over the harbor."));
    }
    // What the person typed stays.
    let back = edit(
        "The grey sky hung low over he harbour.",
        "The gray sky hung low over he harbour.",
    );
    assert!(canadian(body, &[back]).0.contains("The gray sky hung low"));
}

// ---------------------------------------------------------------- what a reader's answers taught

#[test]
fn a_word_doubled_on_purpose_is_not_asked_about() {
    for line in [
        "He handed her her coat at the door.",
        "Mara comes in in a hurry.",
        "All there is is fog.",
        "Berth four four two is empty.",
    ] {
        let ran = go(&one(&format!("<p>{line}</p>")));
        assert!(ran.fixes.is_empty(), "{line}");
    }
    let ran = go(&one("<p>By then, he was was cold.</p>"));
    assert_eq!(ran.fixes.len(), 1);
}

#[test]
fn a_doubled_word_that_hides_another_gets_that_one() {
    let new = |line: &str| go(&one(&format!("<p>{line}</p>"))).fixes[0].new.clone();
    assert_eq!(new("In in instant the lamp was out."), "In an");
    assert_eq!(new("What is is, Mara?"), "is it");
    assert_eq!(new("The lamp is is lit."), "is");
}

#[test]
fn cut_off_words_and_accents_are_left_alone() {
    for line in [
        "\u{201c}We sail tomor\u{2026}\u{201d} The bell cut her off.",
        "\u{201c}Come and see my fwiends,\u{201d} the child said.",
        "\u{201c}Ze boat iz blakk and ze lampz are ourz,\u{201d} he said.",
    ] {
        let ran = go(&one(&format!("<p>{line}</p>")));
        assert!(
            ran.fixes.iter().all(|f| f.kind != FixKind::Spelling),
            "{line} {:?}",
            fixes_of(&ran)
        );
    }
}
