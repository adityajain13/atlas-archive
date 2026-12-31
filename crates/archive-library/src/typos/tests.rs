use super::edits::*;

#[test]
fn a_held_word_opens_only_its_own_sentence() {
    let block = "Mara counted the boats. \"Four are missing!\" said Wren. Nobody answered him.";
    let at = |w: &str| block.find(w).unwrap();
    let s = sentence_around(block, at("said"));
    assert_eq!((s.sentence.as_str(), s.word_start), ("said Wren.", 0));
    let s = sentence_around(block, at("answered") + 3);
    assert_eq!(s.sentence, "Nobody answered him.");
    assert_eq!((s.word.as_str(), s.word_start), ("answered", 7));
    assert_eq!(
        sentence_around(block, 0).sentence,
        "Mara counted the boats."
    );
    assert_eq!(sentence_around(block, at("him")).word, "him");
}

#[test]
fn short_block_is_the_whole_sentence_and_word_is_found() {
    let s = sentence_around("Mara saw the boats, mine too.", 13);
    assert_eq!(s.sentence, "Mara saw the boats, mine too.");
    assert_eq!(s.word, "boats");
    assert_eq!(s.word_start, 13);
}

#[test]
fn long_block_gives_the_sentence_around_the_place() {
    let filler = "Quay kept the lamp lit. ".repeat(40);
    let block = format!("{filler}Mara said mine twice. {filler}");
    let at = block.find("mine").unwrap();
    let s = sentence_around(&block, cps(&block[..at]));
    assert_eq!(s.sentence, "Mara said mine twice.");
    assert_eq!(s.word, "mine");
    assert_eq!(s.word_start, 10);
}

#[test]
fn offer_skips_punctuation_and_short_case_changes() {
    assert_eq!(offer_for("Mara saw mine.", "Mara saw mine!"), None);
    assert_eq!(offer_for("so is it", "So is it"), None);
    assert_eq!(
        offer_for("Mara took mine home.", "Mara took yours home."),
        Some(("mine".to_string(), "yours".to_string()))
    );
}

#[test]
fn offer_needs_one_to_three_words_on_each_side() {
    assert_eq!(offer_for("a b c d e", "a x y z w"), None);
    assert_eq!(
        offer_for("the boat drifted", "the boats drifted"),
        Some(("boat".to_string(), "boats".to_string()))
    );
}

#[test]
fn tidy_line_collapses_spaces_and_rejects_control_characters() {
    assert_eq!(tidy_line("  a \t b\n c ").unwrap(), "a b c");
    assert!(tidy_line("a\u{7}b").is_err());
    assert!(tidy_line("   ").is_err());
}

#[test]
fn occurrence_counts_matches_before_the_place_in_order() {
    let blocks = vec![
        "Mara left.".to_string(),
        "Mara left. Mara left.".to_string(),
    ];
    // Second match in block 1 is the third in the chapter.
    assert_eq!(occurrence_at(&blocks, 1, 21, "Mara left."), Some(2));
    assert_eq!(occurrence_at(&blocks, 0, 0, "Mara left."), Some(0));
}
