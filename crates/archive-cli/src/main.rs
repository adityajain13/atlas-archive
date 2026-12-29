//! Command line front end for the Fanfiction Archive note remover.

use archive_core::blocks::is_divider_text;
use archive_core::epub::Epub;
use archive_core::fixture::{build_epub, BookSpec, ChapterSpec};
use archive_core::report::{Category, Item, Outcome, Report};
use archive_core::{clean, Answers, Options};
use clap::{Parser, Subcommand};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "atlas-archive",
    version,
    about = "Cut author notes out of fanfic EPUBs"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Clean one EPUB.
    Clean {
        /// The EPUB to read. It is never overwritten.
        input: PathBuf,
        /// Output EPUB. Default: INPUT with ".clean.epub" in place of ".epub".
        #[arg(short = 'o', long)]
        out: Option<PathBuf>,
        /// Also write the JSON report here.
        #[arg(long)]
        report: Option<PathBuf>,
        /// Saved answers (JSON object of key to "cut" or "keep").
        #[arg(long)]
        answers: Option<PathBuf>,
        /// Replace OUT if it already exists.
        #[arg(long)]
        force: bool,
    },
    /// Clean every EPUB under a folder, keeping the folder layout.
    Batch {
        input_dir: PathBuf,
        output_dir: PathBuf,
        #[arg(long)]
        answers: Option<PathBuf>,
    },
    /// Print the cuts and review items of a JSON report in plain words.
    Show { report: PathBuf },
    /// Run the classifier over a folder of corpus JSON files and score it.
    Check { corpus_dir: PathBuf },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Clean {
            input,
            out,
            report,
            answers,
            force,
        } => cmd_clean(&input, out, report, answers, force).map(|_| ExitCode::SUCCESS),
        Command::Batch {
            input_dir,
            output_dir,
            answers,
        } => cmd_batch(&input_dir, &output_dir, answers),
        Command::Show { report } => cmd_show(&report).map(|_| ExitCode::SUCCESS),
        Command::Check { corpus_dir } => cmd_check(&corpus_dir),
    };
    match result {
        Ok(code) => code,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::from(1)
        }
    }
}

type CliResult<T> = Result<T, String>;

fn load_answers(path: Option<&Path>) -> CliResult<Answers> {
    match path {
        None => Ok(Answers::default()),
        Some(p) => {
            let text =
                fs::read_to_string(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
            serde_json::from_str(&text)
                .map_err(|e| format!("bad answers file {}: {e}", p.display()))
        }
    }
}

/// The default output name: INPUT with ".clean.epub" in place of ".epub".
fn default_output(input: &Path) -> PathBuf {
    let stem = input.with_extension("");
    let mut name = stem.into_os_string();
    name.push(".clean.epub");
    PathBuf::from(name)
}

fn cmd_clean(
    input: &Path,
    out: Option<PathBuf>,
    report: Option<PathBuf>,
    answers: Option<PathBuf>,
    force: bool,
) -> CliResult<()> {
    let out = out.unwrap_or_else(|| default_output(input));
    if same_file(input, &out) {
        return Err(format!(
            "refusing to overwrite the input {}",
            input.display()
        ));
    }
    if out.exists() && !force {
        return Err(format!(
            "{} already exists (use --force to replace it)",
            out.display()
        ));
    }
    let bytes = fs::read(input).map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    let answers = load_answers(answers.as_deref())?;
    let cleaned = clean(&bytes, &Options::default(), &answers).map_err(|e| e.to_string())?;
    fs::write(&out, &cleaned.epub).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    if let Some(path) = report {
        write_report(&path, &cleaned.report)?;
    }
    println!(
        "{} -> {}: {} cut, {} to review, {} chapter(s) removed",
        input.display(),
        out.display(),
        cleaned.report.count(Outcome::Cut),
        cleaned.report.count(Outcome::Review),
        cleaned.report.chapters.iter().filter(|c| c.dropped).count()
    );
    print_problems(&cleaned.report);
    Ok(())
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

fn write_report(path: &Path, report: &Report) -> CliResult<()> {
    let json = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn print_problems(report: &Report) {
    for p in &report.problems {
        println!("  note: {p}");
    }
}

/// Recursively collects `.epub` files, in a stable order.
fn collect_epubs(dir: &Path, out: &mut Vec<PathBuf>) -> CliResult<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read folder {}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_epubs(&p, out)?;
        } else if p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("epub"))
        {
            out.push(p);
        }
    }
    Ok(())
}

struct BatchRow {
    file: String,
    status: String,
    cut: usize,
    review: usize,
    removed: usize,
}

fn cmd_batch(input_dir: &Path, output_dir: &Path, answers: Option<PathBuf>) -> CliResult<ExitCode> {
    let answers = load_answers(answers.as_deref())?;
    let mut files = Vec::new();
    collect_epubs(input_dir, &mut files)?;
    let mut rows = Vec::new();
    for file in &files {
        let rel = file.strip_prefix(input_dir).unwrap_or(file);
        let stem = rel
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let out = output_dir.join(rel.with_file_name(format!("{stem}.clean.epub")));
        let label = rel.display().to_string();
        if out.exists() {
            rows.push(BatchRow {
                file: label,
                status: "skipped: output exists".into(),
                cut: 0,
                review: 0,
                removed: 0,
            });
            continue;
        }
        let result = fs::read(file)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                clean(&bytes, &Options::default(), &answers).map_err(|e| e.to_string())
            })
            .and_then(|cleaned| {
                if let Some(parent) = out.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(&out, &cleaned.epub).map_err(|e| e.to_string())?;
                let report_path =
                    output_dir.join(rel.with_file_name(format!("{stem}.report.json")));
                write_report(&report_path, &cleaned.report).map_err(|e| e.to_string())?;
                Ok(cleaned.report)
            });
        match result {
            Ok(report) => rows.push(BatchRow {
                file: label,
                status: "ok".into(),
                cut: report.count(Outcome::Cut),
                review: report.count(Outcome::Review),
                removed: report.chapters.iter().filter(|c| c.dropped).count(),
            }),
            Err(e) => rows.push(BatchRow {
                file: label,
                status: format!("error: {e}"),
                cut: 0,
                review: 0,
                removed: 0,
            }),
        }
    }
    print_batch_table(&rows);
    Ok(ExitCode::SUCCESS)
}

fn print_batch_table(rows: &[BatchRow]) {
    let width = rows.iter().map(|r| r.file.len()).max().unwrap_or(4).max(4);
    println!(
        "{:<width$}  {:>4}  {:>6}  {:>7}  status",
        "file", "cut", "review", "removed"
    );
    for r in rows {
        println!(
            "{:<width$}  {:>4}  {:>6}  {:>7}  {}",
            r.file, r.cut, r.review, r.removed, r.status
        );
    }
    let ok = rows.iter().filter(|r| r.status == "ok").count();
    println!(
        "{} file(s), {} cleaned, {} not cleaned",
        rows.len(),
        ok,
        rows.len() - ok
    );
}

fn category_words(c: Category) -> &'static str {
    match c {
        Category::AuthorNote => "author's note",
        Category::Disclaimer => "disclaimer",
        Category::ReviewRequest => "review or kudos request",
        Category::ReaderReplies => "reader replies",
        Category::Recap => "recap",
        Category::Omake => "omake",
        Category::ContentWarning => "content warning",
        Category::NoteOnlyChapter => "whole chapter of notes",
        Category::Translation => "translation line",
        Category::ChapterLabel => "chapter heading repeated in the text",
        Category::InfoPage => "details page, saved to the report",
    }
}

fn preview(text: &str) -> String {
    let mut s: String = text.chars().take(160).collect();
    if text.chars().count() > 160 {
        s.push_str("...");
    }
    s
}

fn describe(item: &Item) -> String {
    let verdict = match item.outcome {
        Outcome::Cut => "CUT".to_string(),
        Outcome::Keep => "KEEP".to_string(),
        Outcome::Review => match item.guess {
            Some(Outcome::Cut) => "REVIEW (leans cut)".to_string(),
            _ => "REVIEW (leans keep)".to_string(),
        },
    };
    let mut line = format!(
        "{verdict}: chapter {} ({}), {}\n    \"{}\"",
        item.chapter_index + 1,
        item.chapter_title,
        category_words(item.category),
        preview(&item.text)
    );
    if !item.reasons.is_empty() {
        line.push_str(&format!("\n    why: {}", item.reasons.join("; ")));
    }
    line.push_str(&format!("\n    key: {}", item.key));
    line
}

fn cmd_show(path: &Path) -> CliResult<()> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let report: Report = serde_json::from_str(&text).map_err(|e| format!("not a report: {e}"))?;
    println!(
        "{} cut, {} to review, {} kept (layout: {:?})",
        report.count(Outcome::Cut),
        report.count(Outcome::Review),
        report.count(Outcome::Keep),
        report.layout
    );
    for item in report.items.iter().filter(|i| i.outcome != Outcome::Keep) {
        println!("{}", describe(item));
    }
    print_problems(&report);
    Ok(())
}

// ---- check: corpus scoring -------------------------------------------------

#[derive(Deserialize)]
struct CorpusFic {
    name: String,
    #[serde(default)]
    site: String,
    chapters: Vec<CorpusChapter>,
}

#[derive(Deserialize)]
struct CorpusChapter {
    #[serde(default)]
    title: String,
    blocks: Vec<CorpusBlock>,
}

#[derive(Deserialize)]
struct CorpusBlock {
    html: String,
    label: String,
}

/// A labelled block and where it sits in the built chapter file.
struct Placed {
    chapter: usize,
    label: String,
    text: String,
    start: usize,
    end: usize,
}

#[derive(Default)]
struct Totals {
    fics: usize,
    chapters: usize,
    reviews: usize,
    story_cut: usize,
    translation_lost: usize,
    notes_cut: usize,
    notes_review: usize,
    notes_missed: usize,
}

fn cmd_check(dir: &Path) -> CliResult<ExitCode> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        })
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("no .json files in {}", dir.display()));
    }
    let mut totals = Totals::default();
    for file in &files {
        let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let fic: CorpusFic = match serde_json::from_str(&text) {
            Ok(f) => f,
            Err(e) => {
                println!("{}: skipped, bad JSON: {e}", file.display());
                continue;
            }
        };
        check_fic(&fic, &mut totals)?;
    }
    println!();
    println!("== corpus totals ==");
    println!("fics: {}, chapters: {}", totals.fics, totals.chapters);
    println!("notes cut: {}", totals.notes_cut);
    println!("notes sent to review: {}", totals.notes_review);
    println!("notes missed: {}", totals.notes_missed);
    println!("translation lines lost: {}", totals.translation_lost);
    println!("story blocks auto-cut: {}", totals.story_cut);
    if totals.chapters > 0 {
        println!(
            "review items per 10 chapters: {:.1}",
            totals.reviews as f64 * 10.0 / totals.chapters as f64
        );
    }
    let failed = totals.story_cut > 0 || totals.translation_lost > 0;
    Ok(if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

/// Builds the fic as an EPUB, cleans it, and scores each labelled block.
fn check_fic(fic: &CorpusFic, totals: &mut Totals) -> CliResult<()> {
    let mut placed_specs: Vec<(String, String)> = Vec::new();
    for ch in &fic.chapters {
        let body: String = ch.blocks.iter().map(|b| b.html.as_str()).collect();
        placed_specs.push((ch.title.clone(), body));
    }
    let spec = BookSpec {
        title: fic.name.clone(),
        author: "corpus".into(),
        source: String::new(),
        chapters: placed_specs
            .iter()
            .map(|(t, b)| ChapterSpec {
                title: t.clone(),
                body: b.clone(),
            })
            .collect(),
        extra: Vec::new(),
    };
    let epub_bytes = build_epub(&spec).map_err(|e| e.to_string())?;
    let cleaned = clean(&epub_bytes, &Options::default(), &Answers::default())
        .map_err(|e| format!("{}: {e}", fic.name))?;

    // Locate every block in the chapter source, in order.
    let book = Epub::open(&epub_bytes).map_err(|e| e.to_string())?;
    let mut placed: Vec<Placed> = Vec::new();
    for (idx, corpus_ch) in fic.chapters.iter().enumerate() {
        let path = book.chapters[idx].path.clone();
        let src = book
            .entry(&path)
            .map(|e| String::from_utf8_lossy(&e.data).into_owned())
            .unwrap_or_default();
        let mut pos = src.find("<body>").map(|p| p + 6).unwrap_or(0);
        for b in &corpus_ch.blocks {
            let found = src[pos..].find(&b.html).map(|i| pos + i);
            if let Some(start) = found {
                let end = start + b.html.len();
                placed.push(Placed {
                    chapter: idx,
                    label: b.label.clone(),
                    text: strip_tags(&b.html),
                    start,
                    end,
                });
                pos = end;
            }
        }
    }

    let dropped: Vec<usize> = cleaned
        .report
        .chapters
        .iter()
        .filter(|c| c.dropped)
        .map(|c| c.index)
        .collect();
    let items = &cleaned.report.items;
    let cut_covers = |p: &Placed| -> bool {
        dropped.contains(&p.chapter)
            || items.iter().any(|i| {
                i.chapter_index == p.chapter
                    && i.outcome == Outcome::Cut
                    && i.parts.iter().any(|&(s, e)| s <= p.start && p.end <= e)
            })
    };
    let review_covers = |p: &Placed| -> bool {
        items.iter().any(|i| {
            i.chapter_index == p.chapter
                && i.outcome == Outcome::Review
                && i.start <= p.start
                && p.end <= i.end
        })
    };

    let mut story_cut: Vec<String> = Vec::new();
    let mut translation_lost: Vec<String> = Vec::new();
    let mut missed: Vec<String> = Vec::new();
    let mut fic_notes_cut = 0usize;
    let mut fic_notes_review = 0usize;
    for p in &placed {
        // Dividers are not text to score: a cut divider, or a kept one, counts for nothing.
        if p.text.is_empty() || is_divider_text(&p.text) {
            continue;
        }
        let cut = cut_covers(p);
        let review = !cut && review_covers(p);
        match p.label.as_str() {
            "story" if cut => story_cut.push(preview(&p.text)),
            "translation" if cut => translation_lost.push(preview(&p.text)),
            "note" if cut => fic_notes_cut += 1,
            "note" if review => fic_notes_review += 1,
            "note" if !cut && !review => missed.push(preview(&p.text)),
            _ => {}
        }
    }

    let reviews = items
        .iter()
        .filter(|i| i.outcome == Outcome::Review)
        .count();
    totals.fics += 1;
    totals.chapters += fic.chapters.len();
    totals.reviews += reviews;
    totals.story_cut += story_cut.len();
    totals.translation_lost += translation_lost.len();
    totals.notes_cut += fic_notes_cut;
    totals.notes_review += fic_notes_review;
    totals.notes_missed += missed.len();

    println!(
        "== {} ({} chapters, layout {:?}, site {}) ==",
        fic.name,
        fic.chapters.len(),
        cleaned.report.layout,
        if fic.site.is_empty() {
            "unknown"
        } else {
            &fic.site
        }
    );
    println!(
        "  notes cut {}, sent to review {}, missed {}; translations lost {}; story auto-cut {}",
        fic_notes_cut,
        fic_notes_review,
        missed.len(),
        translation_lost.len(),
        story_cut.len()
    );
    for s in &story_cut {
        println!("  STORY AUTO-CUT: \"{s}\"");
    }
    for s in &translation_lost {
        println!("  TRANSLATION LOST: \"{s}\"");
    }
    for s in &missed {
        println!("  NOTE MISSED: \"{s}\"");
    }
    print_problems(&cleaned.report);
    Ok(())
}

/// Plain text of a block's markup, for the report lines.
fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
