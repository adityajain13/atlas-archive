//! Runs the built binary against the invented corpus and against a generated EPUB.

use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_atlas-archive")
}

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-archive-cli-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn sample_epub(path: &PathBuf) {
    let story: String = (0..20)
        .map(|i| format!("<p>The lanterns flickered while Mara counted boats, number {i}.</p>"))
        .collect();
    let body = format!("<p>A/N: Sorry for the late update, exams ate my month.</p>{story}");
    let bytes = build_epub(&BookSpec {
        title: "Invented".into(),
        author: "Invented".into(),
        source: String::new(),
        chapters: vec![ChapterSpec {
            title: "One".into(),
            body,
        }],
        extra: Vec::new(),
    })
    .expect("fixture");
    fs::write(path, bytes).expect("write fixture");
}

#[test]
fn check_on_the_invented_corpus_passes() {
    let out = Command::new(bin())
        .arg("check")
        .arg(corpus_dir())
        .output()
        .expect("run check");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "check must exit 0:\n{text}");
    assert!(text.contains("story blocks auto-cut: 0"), "{text}");
    assert!(text.contains("translation lines lost: 0"), "{text}");
}

#[test]
fn clean_writes_default_output_and_refuses_to_overwrite() {
    let dir = scratch("clean");
    let input = dir.join("book.epub");
    sample_epub(&input);

    let first = Command::new(bin())
        .arg("clean")
        .arg(&input)
        .output()
        .expect("clean");
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let output = dir.join("book.clean.epub");
    assert!(output.exists(), "default output name is BOOK.clean.epub");

    let second = Command::new(bin())
        .arg("clean")
        .arg(&input)
        .output()
        .expect("clean again");
    assert_eq!(
        second.status.code(),
        Some(1),
        "existing output needs --force"
    );

    let forced = Command::new(bin())
        .arg("clean")
        .arg(&input)
        .arg("--force")
        .output()
        .expect("clean forced");
    assert!(forced.status.success());
}

#[test]
fn clean_never_overwrites_the_input() {
    let dir = scratch("input");
    let input = dir.join("book.epub");
    sample_epub(&input);
    let before = fs::read(&input).unwrap();
    let out = Command::new(bin())
        .arg("clean")
        .arg(&input)
        .arg("-o")
        .arg(&input)
        .arg("--force")
        .output()
        .expect("clean onto input");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(fs::read(&input).unwrap(), before);
}

#[test]
fn batch_then_show_reports_the_cut() {
    let input_dir = scratch("batch-in");
    let output_dir = scratch("batch-out");
    fs::create_dir_all(input_dir.join("nested")).unwrap();
    sample_epub(&input_dir.join("nested").join("book.epub"));
    let out = Command::new(bin())
        .arg("batch")
        .arg(&input_dir)
        .arg(&output_dir)
        .output()
        .expect("batch");
    let table = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{table}");
    assert!(table.contains("1 cleaned"), "{table}");

    let report = output_dir.join("nested").join("book.report.json");
    let shown = Command::new(bin())
        .arg("show")
        .arg(&report)
        .output()
        .expect("show");
    let text = String::from_utf8_lossy(&shown.stdout);
    assert!(text.contains("CUT"), "{text}");
    assert!(text.contains("author's note"), "{text}");
}

/// Reads the totals block of `check` output: (cut, review, missed, story auto-cut, notes).
fn corpus_totals(text: &str) -> (usize, usize, usize, usize) {
    let number = |prefix: &str| -> usize {
        text.lines()
            .rev()
            .find_map(|l| {
                l.trim()
                    .strip_prefix(prefix)
                    .map(|v| v.trim().parse().expect("count"))
            })
            .unwrap_or_else(|| panic!("missing line {prefix:?} in:\n{text}"))
    };
    (
        number("notes cut:"),
        number("notes sent to review:"),
        number("notes missed:"),
        number("story blocks auto-cut:"),
    )
}

#[test]
fn check_on_the_note_corpus_meets_the_bar() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus-notes");
    let out = Command::new(bin())
        .arg("check")
        .arg(&dir)
        .output()
        .expect("run check");
    let text = String::from_utf8_lossy(&out.stdout);
    let (cut, review, missed, story_cut) = corpus_totals(&text);
    let notes = cut + review + missed;
    assert!(
        out.status.success(),
        "no story or translation may be auto-cut:\n{text}"
    );
    assert_eq!(story_cut, 0, "{text}");
    assert!(
        notes >= 25,
        "corpus must hold at least 25 note blocks, has {notes}"
    );
    assert!(
        (cut + review) * 10 >= notes * 9,
        "at least 90% of notes must be cut or in review: {cut} cut, {review} review of {notes}\n{text}"
    );
}

/// Eight chapters with the same head (chapter label, quoted title, a four-line
/// disclaimer that repeats), a place line, story, and a tail note in four styles.
#[test]
fn check_on_the_heads_corpus_meets_the_bar() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus-heads");
    let out = Command::new(bin())
        .arg("check")
        .arg(&dir)
        .output()
        .expect("run check");
    let text = String::from_utf8_lossy(&out.stdout);
    let (cut, review, missed, story_cut) = corpus_totals(&text);
    let notes = cut + review + missed;
    assert!(out.status.success(), "{text}");
    assert_eq!(story_cut, 0, "{text}");
    assert!(
        notes >= 25,
        "corpus must hold at least 25 note blocks, has {notes}\n{text}"
    );
    assert!(
        (cut + review) * 10 >= notes * 9,
        "at least 90% of notes must be cut or in review: {cut} cut, {review} review of {notes}\n{text}"
    );
}

/// Story text that looks like an author's note. None of it may ever be auto-cut.
#[test]
fn check_on_the_trap_corpus_cuts_no_story() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus-traps");
    let out = Command::new(bin())
        .arg("check")
        .arg(&dir)
        .output()
        .expect("run check");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}");
    let (_, _, _, story_cut) = corpus_totals(&text);
    assert_eq!(story_cut, 0, "{text}");
}
