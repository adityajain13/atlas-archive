use super::*;
use crate::blocks::parse;

fn run(html: &str) -> Vec<Item> {
    let doc = parse(html);
    let answers = Answers::default();
    let options = Options::default();
    let repeated = HashSet::new();
    let ctx = ChapterCtx {
        index: 0,
        title: "Ch",
        src: html,
        layout: Layout::Other,
        repeated: &repeated,
        answers: &answers,
        options: &options,
        number: 1,
        authors: &[],
        signoffs: &HashSet::new(),
        habit: Habit::default(),
    };
    classify(&doc, &ctx).items
}

fn story(n: usize) -> String {
    (0..n)
        .map(|i| format!("<p>She walked to the market and bought bread number {i}.</p>"))
        .collect()
}

#[test]
fn zone_is_capped_at_forty_percent() {
    let o = Options::default();
    assert_eq!(zone_len(100, &o), 12);
    assert_eq!(zone_len(10, &o), 4);
    assert_eq!(zone_len(2, &o), 0);
}

#[test]
fn author_note_at_top_is_cut() {
    let html = format!(
        "<p>A/N: Sorry for the late update, I was busy.</p>{}",
        story(20)
    );
    let items = run(&html);
    let cut: Vec<&Item> = items.iter().filter(|i| i.outcome == Outcome::Cut).collect();
    assert_eq!(cut.len(), 1);
    assert!(cut[0].html.starts_with("<p>A/N"));
}

#[test]
fn divider_separated_bottom_note_is_cut_with_its_divider() {
    let html = format!(
        "{}<hr/><p>Thanks for reading! Please review, you lovely people. I do not own them.</p>",
        story(20)
    );
    let items = run(&html);
    assert!(items
        .iter()
        .any(|i| i.outcome == Outcome::Cut && i.html.starts_with("<p>Thanks")));
    assert!(items
        .iter()
        .any(|i| i.outcome == Outcome::Cut && i.html == "<hr/>"));
}

#[test]
fn story_letter_at_top_is_kept() {
    let html = format!(
        "<p>Dear Lily, I hope the winter is kind to you.</p>{}",
        story(20)
    );
    let items = run(&html);
    assert!(items.iter().all(|i| i.outcome != Outcome::Cut));
}

#[test]
fn first_person_narrator_is_not_cut() {
    let html = format!(
        "<p>I was tired of waiting, so I thought you would like it.</p>{}",
        story(20)
    );
    let items = run(&html);
    assert!(items.iter().all(|i| i.outcome != Outcome::Cut));
}

#[test]
fn note_only_short_chapter_is_dropped() {
    let html = "<h2>Chapter 4</h2><p>A/N: Sorry for the late update.</p><p>Thanks for reading, reviews are love.</p>";
    let doc = parse(html);
    let answers = Answers::default();
    let options = Options::default();
    let repeated = HashSet::new();
    let ctx = ChapterCtx {
        index: 3,
        title: "Chapter 4",
        src: html,
        layout: Layout::Other,
        repeated: &repeated,
        answers: &answers,
        options: &options,
        number: 4,
        authors: &[],
        signoffs: &HashSet::new(),
        habit: Habit::default(),
    };
    let plan = classify(&doc, &ctx);
    assert!(plan.drop);
    assert_eq!(plan.items[0].category, Category::NoteOnlyChapter);
}

#[test]
fn answer_keep_overrides_a_cut() {
    let html = format!(
        "<p>A/N: Hello everyone, sorry for the late update.</p>{}",
        story(20)
    );
    let first = run(&html);
    let cut = first
        .iter()
        .find(|i| i.outcome == Outcome::Cut)
        .unwrap()
        .clone();
    let mut answers = Answers::default();
    answers.0.insert(cut.key.clone(), Decision::Keep);
    let doc = parse(&html);
    let repeated = HashSet::new();
    let options = Options::default();
    let ctx = ChapterCtx {
        index: 0,
        title: "Ch",
        src: &html,
        layout: Layout::Other,
        repeated: &repeated,
        answers: &answers,
        options: &options,
        number: 1,
        authors: &[],
        signoffs: &HashSet::new(),
        habit: Habit::default(),
    };
    let items = classify(&doc, &ctx).items;
    assert!(items.iter().all(|i| i.outcome != Outcome::Cut));
}

fn run_at(html: &str, title: &str, index: usize) -> Vec<Item> {
    let doc = parse(html);
    let answers = Answers::default();
    let options = Options::default();
    let repeated = HashSet::new();
    let ctx = ChapterCtx {
        index,
        title,
        src: html,
        layout: Layout::Other,
        repeated: &repeated,
        answers: &answers,
        options: &options,
        number: index + 1,
        authors: &[],
        signoffs: &HashSet::new(),
        habit: Habit::default(),
    };
    classify(&doc, &ctx).items
}

fn cut_texts(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .filter(|i| i.outcome == Outcome::Cut)
        .map(|i| i.text.clone())
        .collect()
}

#[test]
fn chapter_heading_repeats_are_cut_as_chapter_label() {
    // Chapter 3 (index 2): the chapter label and the quoted title are both cut.
    let html = format!("<p>Chapter 3</p><p>\"Grey Mill\"</p>{}", story(20));
    let items = run_at(&html, "Grey Mill", 2);
    let labels: Vec<&Item> = items
        .iter()
        .filter(|i| i.category == Category::ChapterLabel)
        .collect();
    assert_eq!(labels.len(), 2, "{:?}", cut_texts(&items));
    assert!(labels.iter().all(|i| i.outcome == Outcome::Cut));
}

#[test]
fn episode_label_with_the_right_number_is_cut() {
    assert!(repeats_heading("Episode 25", "Ignored", 25));
    assert!(repeats_heading("Episode5", "Ignored", 5));
    assert!(repeats_heading("episode twenty-five", "Ignored", 25));
    assert!(repeats_heading("Episode twenty five", "Ignored", 25));
}

#[test]
fn wrong_number_is_kept() {
    assert!(!repeats_heading("Chapter 5", "Ignored", 2));
    assert!(!repeats_heading("Episode 25, Part II", "Ignored", 26));
}

#[test]
fn near_miss_title_is_kept() {
    assert!(!repeats_heading("Grey Mill, Part Two", "Grey Mill", 3));
    assert!(!repeats_heading("The Grey Mill", "Grey Mill", 3));
    // The title with its leading label removed still matches the bare title.
    assert!(repeats_heading("Grey Mill", "Chapter 3: Grey Mill", 3));
    assert!(repeats_heading("\"Grey Mill\"", "Grey Mill", 3));
}

#[test]
fn place_name_line_is_kept() {
    assert!(!repeats_heading(
        "Vellan Cross, where the ferry turned back",
        "Grey Mill",
        3
    ));
    assert!(!repeats_heading("Grey Mill Quay", "Grey Mill", 3));
}

#[test]
fn heading_label_before_a_divider_and_letter_is_kept() {
    let html = format!(
        "<p>Chapter 3</p><hr/><p>Dear Lily, I hope the winter is kind.</p>{}",
        story(20)
    );
    let items = run_at(&html, "Grey Mill", 2);
    assert!(items.iter().all(|i| i.category != Category::ChapterLabel));
}

#[test]
fn tbc_card_line_inside_a_story_is_kept() {
    assert!(!rules::tbc_marker(
        "To be continued, said the card on the screen."
    ));
    assert!(!rules::tbc_marker(
        "To be continued by the sea, as the bells went on."
    ));
    assert!(rules::tbc_marker(
        "The End of Part One. To be continued in Part Two"
    ));
    assert!(rules::tbc_marker("To be continued in Book 3, coming soon"));
    assert!(!rules::tbc_marker("The End"));
    assert!(!rules::tbc_marker("Fin"));
}

#[test]
fn tail_author_note_is_cut_despite_narration_and_dates() {
    let html = format!(
        "{}<p>AN1: On Saturday I cried, I was so tired, and she said the game was lost.</p><p>Thanks for reading.</p>",
        story(20)
    );
    let items = run_at(&html, "Ch", 0);
    assert!(cut_texts(&items).iter().any(|t| t.starts_with("AN1:")));
    assert!(cut_texts(&items)
        .iter()
        .any(|t| t.contains("Thanks for reading")));
}

#[test]
fn scene_break_below_a_head_note_does_not_take_the_story_opening() {
    let html = format!(
        "<p>A/N: Sorry this took so long!</p><p>Neither of them took off their boots.</p>\
         <p>Outside, the van idled with one light out.</p><p>Wren checked the straps again.</p>\
         <p>\"Did you bring the map?\"</p><hr/>{}",
        story(20)
    );
    let items = run_at(&html, "Ch", 0);
    assert_eq!(cut_texts(&items).len(), 1);
    assert!(cut_texts(&items)[0].starts_with("A/N"));
}

#[test]
fn story_resuming_after_a_mid_tail_note_is_kept() {
    let html = format!(
        "{}<p>AN: I could not finish the second half, sorry.</p><hr/>\
         <p>\"Where did you go?\" she asked him quietly.</p><p>He did not answer her.</p>{}",
        story(20),
        story(3)
    );
    let items = run_at(&html, "Ch", 0);
    let cut = cut_texts(&items);
    assert!(cut.iter().any(|t| t.starts_with("AN: I could not")));
    assert!(cut.iter().all(|t| !t.contains("Where did you go")));
    assert!(cut.iter().all(|t| !t.contains("He did not answer")));
}

#[test]
fn repeated_run_with_author_signal_is_cut_and_repeat_alone_is_review() {
    let doc = parse(&format!(
        "<p>Ch</p><p>I do not own these characters, only the bad jokes.</p>\
         <p>Rest assured they were fed and watered throughout.</p>{}",
        story(20)
    ));
    let repeated: HashSet<usize> = [1, 2].into_iter().collect();
    let answers = Answers::default();
    let options = Options::default();
    let ctx = ChapterCtx {
        index: 0,
        title: "Ch",
        src: "",
        layout: Layout::Other,
        repeated: &repeated,
        answers: &answers,
        options: &options,
        number: 1,
        authors: &[],
        signoffs: &HashSet::new(),
        habit: Habit::default(),
    };
    let sigs = rules::block_signals(&doc, &repeated);
    let mut claimed = vec![false; doc.blocks.len()];
    let runs = repeat_runs(&doc, &sigs, &mut claimed, 0, 12, 5, 0);
    assert_eq!(runs.len(), 1);
    assert_eq!(repeat_verdict(&runs[0], &sigs), Outcome::Cut);
    let _ = ctx;
    // Without the disclaimer, the same repeated line stays Review.
    assert_eq!(
        repeat_verdict(
            &Segment {
                blocks: vec![2],
                span: None,
                orphan: None,
                extra: Vec::new(),
                mode: PLAIN,
            },
            &sigs
        ),
        Outcome::Review
    );
}

#[test]
fn verdict_table() {
    let strong = |family: &'static str| Signal {
        family,
        weight: 3,
        reason: String::new(),
        category: Category::AuthorNote,
        explicit: false,
    };
    let a = [strong("a")];
    assert_eq!(
        verdict(&rules::tally(a.iter()), plain_mode()),
        Outcome::Review
    );
    let b = [strong("a"), strong("b")];
    assert_eq!(verdict(&rules::tally(b.iter()), plain_mode()), Outcome::Cut);
}
