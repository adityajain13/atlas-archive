//! Turns the placed glyphs of each page into lines, drops running heads, feet and page
//! numbers, joins lines into paragraphs and finds the chapters and the title page.
//! Everything here works on the positions and sizes the walker gives. No text is guessed.

use crate::outline::OutlineEntry;
use crate::plain;
use crate::text::{Glyph, PageText};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// A run of one style inside a line or paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
}

/// One line of text on a page, from top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub page: usize,
    pub y: f64,
    pub x0: f64,
    pub x1: f64,
    pub size: f64,
    pub page_width: f64,
    pub runs: Vec<Run>,
}

impl Line {
    pub fn text(&self) -> String {
        runs_text(&self.runs)
    }

    fn all_bold(&self) -> bool {
        self.runs.iter().all(|r| r.bold || r.text.trim().is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Body,
    Heading,
    Scene,
}

/// A paragraph of the story, or a heading or scene break on its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Para {
    pub kind: Kind,
    pub center: bool,
    pub page: usize,
    pub y: f64,
    pub runs: Vec<Run>,
    /// A numbered chapter line of a plain text print. It always starts a chapter.
    pub chapter: bool,
}

impl Para {
    pub fn text(&self) -> String {
        runs_text(&self.runs)
    }
}

/// A chapter with its paragraphs.
#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub heading: String,
    pub paras: Vec<Para>,
}

/// What the layout found in a PDF.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Structured {
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub summary: Option<String>,
    pub link: Option<String>,
    pub chapters: Vec<Chapter>,
}

fn runs_text(runs: &[Run]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect::<String>()
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    v[v.len() / 2]
}

/// Groups each page's glyphs into lines and writes the words with their spaces.
pub fn build_lines(pages: &[PageText]) -> Vec<Line> {
    let mut lines = Vec::new();
    for (pi, page) in pages.iter().enumerate() {
        let mut glyphs: Vec<&Glyph> = page.glyphs.iter().collect();
        glyphs.sort_by(|a, b| {
            b.y.partial_cmp(&a.y)
                .unwrap_or(Ordering::Equal)
                .then(a.x.partial_cmp(&b.x).unwrap_or(Ordering::Equal))
        });
        // Glyphs whose baselines are close join one line. The first glyph sets the baseline.
        let mut groups: Vec<Vec<&Glyph>> = Vec::new();
        for g in glyphs {
            match groups.last_mut() {
                Some(group) if (group[0].y - g.y).abs() <= 0.5 * g.size.max(1.0) => group.push(g),
                _ => groups.push(vec![g]),
            }
        }
        for mut group in groups {
            group.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(Ordering::Equal));
            let mut runs: Vec<Run> = Vec::new();
            let mut prev_end: Option<f64> = None;
            let mut prev_size: f64 = 0.0;
            for g in &group {
                if let Some(end) = prev_end {
                    let gap = g.x - end;
                    let has_space = runs.last().is_some_and(|r| r.text.ends_with(' '))
                        || g.text.starts_with(' ');
                    if gap > 0.2 * prev_size.max(g.size) && !has_space {
                        push_text(&mut runs, " ", g.bold, g.italic);
                    }
                }
                push_text(&mut runs, &g.text, g.bold, g.italic);
                prev_end = Some(g.x + g.adv);
                prev_size = g.size;
            }
            let x0 = group.iter().map(|g| g.x).fold(f64::MAX, f64::min);
            let x1 = group.iter().map(|g| g.x + g.adv).fold(f64::MIN, f64::max);
            let size = median(group.iter().map(|g| g.size).collect());
            let mut line = Line {
                page: pi,
                y: group[0].y,
                x0,
                x1,
                size,
                page_width: page.width,
                runs,
            };
            tidy(&mut line.runs);
            if !line.text().trim().is_empty() {
                lines.push(line);
            }
        }
    }
    lines
}

fn push_text(runs: &mut Vec<Run>, text: &str, bold: bool, italic: bool) {
    if let Some(last) = runs.last_mut() {
        if last.bold == bold && last.italic == italic {
            last.text.push_str(text);
            return;
        }
    }
    runs.push(Run {
        text: text.to_string(),
        bold,
        italic,
    });
}

/// Collapses repeated spaces and trims the ends of a line.
fn tidy(runs: &mut Vec<Run>) {
    for run in runs.iter_mut() {
        let mut out = String::with_capacity(run.text.len());
        for c in run.text.chars() {
            if c.is_whitespace() {
                if !out.ends_with(' ') {
                    out.push(' ');
                }
            } else {
                out.push(c);
            }
        }
        run.text = out;
    }
    if let Some(first) = runs.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    if let Some(last) = runs.last_mut() {
        last.text = last.text.trim_end().to_string();
    }
    runs.retain(|r| !r.text.is_empty());
}

/// Normalised form of a line for comparing across pages: digits become `#`.
fn furniture_key(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_digit() { '#' } else { c })
        .collect()
}

/// A page number on its own: "12", "- 12 -", "Page 12", "12 of 300" or "12 / 300".
fn is_page_number(text: &str) -> bool {
    let t = text.trim().trim_matches(|c: char| {
        c == '-' || c == '\u{2013}' || c == '\u{2014}' || c.is_whitespace()
    });
    let lower = t.to_lowercase();
    let stripped = lower.strip_prefix("page ").unwrap_or(&lower).trim();
    let parts: Vec<&str> = stripped
        .split([' ', '/'])
        .filter(|p| !p.is_empty())
        .collect();
    match parts.as_slice() {
        [n] => n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty(),
        [a, "of", b] | [a, b] => {
            a.chars().all(|c| c.is_ascii_digit())
                && b.chars().all(|c| c.is_ascii_digit())
                && !a.is_empty()
                && !b.is_empty()
        }
        _ => false,
    }
}

/// Removes running heads, feet and page numbers. A line in the top or bottom band is
/// dropped when its text repeats on about half the pages, or when it is only a page number.
pub fn drop_furniture(lines: Vec<Line>, pages: &[PageText]) -> Vec<Line> {
    // The first and last line of a page count too: a print can have wide margins.
    let edges: HashSet<(usize, u64)> = lines
        .iter()
        .enumerate()
        .filter(|(i, l)| {
            let other = |n: Option<&Line>| n.is_none_or(|n| n.page != l.page);
            other(i.checked_sub(1).and_then(|p| lines.get(p))) || other(lines.get(i + 1))
        })
        .map(|(_, l)| (l.page, l.y.to_bits()))
        .collect();
    let in_band = |l: &Line| {
        let h = pages.get(l.page).map(|p| p.height).unwrap_or(792.0);
        l.y > 0.90 * h || l.y < 0.08 * h || edges.contains(&(l.page, l.y.to_bits()))
    };
    let with_text: HashSet<usize> = lines.iter().map(|l| l.page).collect();
    let mut repeats: HashMap<String, HashSet<usize>> = HashMap::new();
    for l in lines.iter().filter(|l| in_band(l)) {
        repeats
            .entry(furniture_key(&l.text()))
            .or_default()
            .insert(l.page);
    }
    let pages_count = with_text.len();
    let repeated: HashSet<String> = repeats
        .into_iter()
        .filter(|(_, pages_seen)| {
            pages_count >= 3 && pages_seen.len() >= 2 && pages_seen.len() * 2 >= pages_count
        })
        .map(|(k, _)| k)
        .collect();
    // With short chapters, "Chapter 1", "Chapter 2" at the top of every page look like a running
    // head. A heading is larger than the text, and each number comes once.
    let sizes = |least: usize| -> Vec<f64> {
        let long = |l: &&Line| l.text().chars().count() >= least;
        lines.iter().filter(long).map(|l| l.size).collect()
    };
    let long = sizes(30);
    let body = median(if long.is_empty() { sizes(0) } else { long });
    let mut headings: HashSet<String> = HashSet::new();
    lines
        .into_iter()
        .filter(|l| {
            if !in_band(l) {
                return true;
            }
            let text = l.text();
            if l.size >= body * 1.1 && chapter_word(&text) && headings.insert(text.clone()) {
                return true;
            }
            !(is_page_number(&text) || repeated.contains(&furniture_key(&text)))
        })
        .collect()
}

fn terminal(text: &str) -> bool {
    text.trim_end()
        .trim_end_matches(['"', '\'', '\u{201D}', '\u{2019}', ')', ']'])
        .ends_with(['.', '!', '?', '\u{2026}'])
}

fn is_scene(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty()
        && t.chars().count() <= 12
        && !t.chars().any(char::is_alphanumeric)
        && t.chars()
            .any(|c| "*#~-\u{2022}\u{25C6}\u{25C7}\u{2726}\u{2042}+=".contains(c))
}

/// Words that start a chapter heading on their own line.
fn chapter_word(text: &str) -> bool {
    // The rest of a sentence can wrap to a line that starts with "chapter" or "part".
    if !text.trim().starts_with(char::is_uppercase) {
        return false;
    }
    let lower = text.trim().to_lowercase();
    ["chapter", "prologue", "epilogue", "interlude", "part"]
        .iter()
        .any(|w| {
            lower == *w
                || lower
                    .strip_prefix(w)
                    .is_some_and(|rest| rest.starts_with([' ', ':', '.', '-']))
        })
}

/// Joins lines into paragraphs and marks headings and scene breaks.
pub fn paragraphs(lines: &[Line]) -> Vec<Para> {
    if lines.is_empty() {
        return Vec::new();
    }
    let long: Vec<&Line> = lines
        .iter()
        .filter(|l| l.text().chars().count() >= 30)
        .collect();
    let basis: Vec<&Line> = if long.is_empty() {
        lines.iter().collect()
    } else {
        long
    };
    let body_size = median(basis.iter().map(|l| l.size).collect());
    let left = median(basis.iter().map(|l| l.x0).collect());
    let right = median(basis.iter().map(|l| l.x1).collect());
    let mut gaps = Vec::new();
    for w in lines.windows(2) {
        let gap = w[0].y - w[1].y;
        if w[0].page == w[1].page && gap > 0.0 && gap < 2.2 * body_size {
            gaps.push(gap);
        }
    }
    let typical = if gaps.is_empty() {
        1.2 * body_size
    } else {
        median(gaps)
    };
    let known = known_words(lines);
    let plain = plain::is_plain(lines);
    let numbered = if plain {
        plain::chapter_lines(lines, typical)
    } else {
        HashMap::new()
    };
    // Where the text of a full page starts. In a plain print a lower first line has an
    // empty line above it, so it starts a paragraph.
    let top = lines.iter().map(|l| l.y).fold(f64::MIN, f64::max);

    let mut out: Vec<Para> = Vec::new();
    let mut prev: Option<&Line> = None;
    let mut prev_kind = Kind::Body;
    let mut prev_center = false;
    for (i, l) in lines.iter().enumerate() {
        let text = l.text();
        let trimmed = text.trim();
        let kind = if is_scene(trimmed) {
            Kind::Scene
        } else if numbered.contains_key(&i) || (numbered.is_empty() && heading_like(l, body_size)) {
            Kind::Heading
        } else {
            Kind::Body
        };
        let center = kind == Kind::Scene
            || (kind == Kind::Body
                && (((l.x0 + l.x1) / 2.0) - l.page_width / 2.0).abs() < 0.06 * l.page_width
                && (l.x1 - l.x0) < 0.75 * (right - left).max(1.0));
        if let Some(title) = numbered.get(&i) {
            let mut para = new_para(l, kind, false);
            para.runs = vec![Run {
                text: title.clone(),
                bold: false,
                italic: false,
            }];
            para.chapter = true;
            out.push(para);
            prev = Some(l);
            prev_kind = kind;
            prev_center = false;
            continue;
        }
        let Some(p) = prev else {
            out.push(new_para(l, kind, center));
            prev = Some(l);
            prev_kind = kind;
            prev_center = center;
            continue;
        };
        let gap = if p.page == l.page { p.y - l.y } else { 0.0 };
        let same_page_gap = p.page == l.page && gap > 1.6 * typical;
        let indent = !center && l.x0 - left > body_size.max(1.0);
        let short_end = p.x1 < right - 0.12 * (right - left).max(1.0) && terminal(&p.text());
        let joins_heading = kind == Kind::Heading
            && prev_kind == Kind::Heading
            && p.page == l.page
            && gap <= 1.6 * typical;
        // The document's second line, under a title in plain text.
        let prev_first = p.page == 0 && std::ptr::eq(p, &lines[0]);
        let start_new = if joins_heading {
            false
        } else {
            kind != Kind::Body
                || prev_kind != Kind::Body
                || center
                || prev_center
                || same_page_gap
                || (plain && p.page != l.page && l.y < top - 0.8 * typical)
                || indent
                || short_end
                || front_label(&text)
                || (prev_first && byline(trimmed))
                || (p.page == 0 && ends_front_block(&p.text()))
        };
        if start_new {
            out.push(new_para(l, kind, center));
        } else if let Some(last) = out.last_mut() {
            join_into(last, &l.runs, &known, kind == Kind::Heading);
        }
        prev = Some(l);
        prev_kind = kind;
        prev_center = center;
    }
    if numbered.is_empty() {
        out
    } else {
        plain::tidy(out)
    }
}

fn new_para(l: &Line, kind: Kind, center: bool) -> Para {
    Para {
        kind,
        center,
        page: l.page,
        y: l.y,
        runs: l.runs.clone(),
        chapter: false,
    }
}

/// A heading is a larger or all-bold short line, or a line that starts with a chapter word.
fn heading_like(l: &Line, body_size: f64) -> bool {
    let t = l.text();
    let t = t.trim();
    let n = t.chars().count();
    if n == 0 || n > 90 {
        return false;
    }
    let big = n >= 3 && l.size >= body_size * 1.25;
    let bold = l.all_bold() && n <= 70 && !t.ends_with(['.', ',', ';']);
    let chapter = n <= 60 && chapter_word(t) && !t.ends_with('.');
    big || bold || chapter
}

/// Adds a line to a paragraph. A word split by a hyphen at the line end is joined. The
/// hyphen goes only when the joined word is not seen elsewhere in the text.
fn join_into(para: &mut Para, runs: &[Run], known: &HashSet<String>, heading: bool) {
    let before = para.text();
    let next = runs_text(runs);
    let next = next.trim_start();
    if heading {
        push_run_text(&mut para.runs, " ", false, false);
        append_runs(&mut para.runs, runs);
        return;
    }
    let ends_hyphen = before.ends_with('-')
        && before[..before.len() - 1]
            .chars()
            .last()
            .is_some_and(char::is_alphabetic);
    let starts_lower = next.chars().next().is_some_and(char::is_lowercase);
    if ends_hyphen && starts_lower {
        let stem = before[..before.len() - 1].to_string();
        let frag: String = stem
            .chars()
            .rev()
            .take_while(|c| c.is_alphabetic())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let tail: String = next.chars().take_while(|c| c.is_alphabetic()).collect();
        let joined = format!("{frag}{tail}").to_lowercase();
        if known.contains(&joined) {
            if let Some(last) = para.runs.last_mut() {
                if last.text.ends_with('-') {
                    last.text.pop();
                }
            }
        }
        append_runs(&mut para.runs, runs);
        return;
    }
    push_run_text(&mut para.runs, " ", false, false);
    append_runs(&mut para.runs, runs);
}

fn push_run_text(runs: &mut Vec<Run>, text: &str, bold: bool, italic: bool) {
    if runs.last().is_some_and(|r| r.text.ends_with(' ')) {
        return;
    }
    push_text(runs, text, bold, italic);
}

fn append_runs(dst: &mut Vec<Run>, src: &[Run]) {
    for r in src {
        push_text(dst, &r.text, r.bold, r.italic);
    }
}

/// Lower-case words that appear on lines not ending in a hyphen.
fn known_words(lines: &[Line]) -> HashSet<String> {
    let mut set = HashSet::new();
    for l in lines {
        let t = l.text();
        if t.trim_end().ends_with('-') {
            continue;
        }
        for w in t.split(|c: char| !c.is_alphabetic()) {
            if w.chars().count() >= 2 {
                set.insert(w.to_lowercase());
            }
        }
    }
    set
}

/// Pages that are a contents list: near the start, with many lines ending in a number.
pub fn contents_pages(lines: &[Line]) -> HashSet<usize> {
    let mut out = HashSet::new();
    let mut per_page: HashMap<usize, (usize, usize, bool)> = HashMap::new();
    for l in lines {
        let t = l.text();
        let e = per_page.entry(l.page).or_insert((0, 0, false));
        e.0 += 1;
        if t.trim().chars().last().is_some_and(|c| c.is_ascii_digit()) {
            e.1 += 1;
        }
        let lower = t.trim().to_lowercase();
        if lower == "contents" || lower == "table of contents" {
            e.2 = true;
        }
    }
    for (page, (total, digits, named)) in per_page {
        if page <= 4 && (named || (digits >= 4 && digits * 2 >= total)) {
            out.insert(page);
        }
    }
    out
}

/// Chapters from the PDF outline, as paragraph indexes. Used only when the outline lists
/// at least two chapters on different pages.
fn outline_starts(paras: &[Para], outline: &[OutlineEntry]) -> Option<Vec<(usize, String)>> {
    if outline.len() < 2 {
        return None;
    }
    let pages: HashSet<usize> = outline.iter().map(|e| e.page).collect();
    if pages.len() < 2 {
        return None;
    }
    let mut starts: Vec<(usize, String)> = Vec::new();
    for e in outline {
        let idx = paras
            .iter()
            .position(|p| {
                p.page > e.page || (p.page == e.page && e.y.is_none_or(|y| p.y <= y + 2.0))
            })
            .unwrap_or(paras.len());
        if starts.last().is_none_or(|(i, _)| *i != idx) {
            starts.push((idx, e.title.clone()));
        }
    }
    Some(starts)
}

/// Facts labels a site lists under a story. Lines with them are metadata, not story.
const FACTS: &[&str] = &[
    "story",
    "storylink",
    "author",
    "authorlink",
    "category",
    "genre",
    "rating",
    "words",
    "chapters",
    "published",
    "updated",
    "last updated",
    "status",
    "characters",
    "fandom",
    "warnings",
    "categories",
    "relationships",
    "tags",
    "completed",
    "content",
    "source",
    "language",
    "pairing",
    "series",
];

/// A line of the title page: an author, a summary start, a facts label or a story link.
fn is_front_meta(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    let label = lower.split(':').next().unwrap_or("").trim();
    lower.starts_with("summary")
        || (lower.starts_with("by ") && text.chars().count() <= 60)
        || FACTS.contains(&label)
        || !archive_fetch::find_links(text).is_empty()
}

/// A short line that names the author.
fn byline(text: &str) -> bool {
    let t = text.trim();
    t.chars().count() <= 60 && t.to_lowercase().starts_with("by ")
}

/// A line that starts with a facts label, such as "Rating:". It starts its own paragraph.
fn front_label(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    let label = lower.split(':').next().unwrap_or("").trim();
    lower.contains(':') && FACTS.contains(&label)
}

/// A line that ends the title page's block: a byline, a facts line or a short line
/// with a story link. The story text after it starts a new paragraph.
fn ends_front_block(text: &str) -> bool {
    let t = text.trim();
    let short = t.chars().count() <= 100;
    (short && t.to_lowercase().starts_with("by "))
        || front_label(t)
        || (short && !archive_fetch::find_links(t).is_empty())
}

/// The title page at the start: the first paragraphs of page 1 that are heading lines
/// (up to two, not chapter words) or title-page lines, and the summary text after them.
/// A first line that is the known title counts too, whatever its size.
/// The first other paragraph begins the story.
fn front_end(paras: &[Para], known_title: &str) -> usize {
    let mut i = 0;
    let mut in_summary = false;
    let mut front_headings = 0;
    while i < paras.len() {
        let p = &paras[i];
        let text = p.text();
        let t = text.trim();
        if p.page > 0 {
            break;
        }
        if p.kind == Kind::Heading {
            if p.chapter || chapter_word(t) || front_headings >= 2 || in_summary {
                break;
            }
            front_headings += 1;
        } else if i == 0 && t.to_lowercase() == known_title.trim().to_lowercase() {
            front_headings += 1;
        } else if is_front_meta(t) {
            in_summary = t.to_lowercase().starts_with("summary");
        } else if in_summary && t.split_whitespace().count() <= 120 && p.kind == Kind::Body {
            // A summary can run over several short paragraphs.
        } else {
            break;
        }
        i += 1;
    }
    i
}

/// Reads the title page: author after "by", summary after "Summary:", the link, and the
/// listed facts (which are dropped). Returns the title candidate too.
fn read_front(front: &[Para]) -> (Option<String>, Vec<String>, Option<String>, Option<String>) {
    let mut title = None;
    let mut authors = Vec::new();
    let mut summary: Option<String> = None;
    let mut link = None;
    let mut in_summary = false;
    for p in front {
        let text = p.text();
        let t = text.trim();
        if t.is_empty() {
            continue;
        }
        let lower = t.to_lowercase();
        let label = lower.split(':').next().unwrap_or("").trim();
        if link.is_none() {
            if let Some((_, candidate)) = archive_fetch::find_links(t).into_iter().next() {
                link = Some(candidate);
                continue;
            }
        }
        if label == "author" {
            let value = t.split_once(':').map(|(_, v)| v.trim()).unwrap_or("");
            if !value.is_empty() {
                authors.push(value.to_string());
            }
            in_summary = false;
            continue;
        }
        if FACTS.contains(&label) {
            in_summary = false;
            continue;
        }
        if lower.starts_with("summary") {
            in_summary = true;
            let rest = t.split_once(':').map(|x| x.1).unwrap_or("").trim();
            summary = Some(rest.to_string());
            continue;
        }
        if in_summary {
            let s = summary.get_or_insert_with(String::new);
            if !s.is_empty() {
                s.push_str("\n\n");
            }
            s.push_str(t);
            continue;
        }
        if lower.starts_with("by ") && t.chars().count() <= 60 {
            authors.push(t.get(3..).unwrap_or("").trim().to_string());
            continue;
        }
        if title.is_none() {
            title = Some(t.to_string());
        }
    }
    (
        title,
        authors,
        summary.filter(|s| !s.trim().is_empty()),
        link,
    )
}

/// Finds the title page, the chapters and the metadata of the whole document.
pub fn structure(
    paras: Vec<Para>,
    outline: &[OutlineEntry],
    contents: &HashSet<usize>,
    fallback_title: &str,
) -> Structured {
    // Paragraphs on a contents page are not story.
    let paras: Vec<Para> = paras
        .into_iter()
        .filter(|p| !contents.contains(&p.page))
        .collect();
    let end = front_end(&paras, fallback_title);
    let (title, authors, summary, link) = read_front(&paras[..end]);
    let story = &paras[end..];

    let starts: Vec<(usize, String)> = match outline_starts(story, outline) {
        Some(s) => s,
        None => story
            .iter()
            .enumerate()
            .filter(|(_, p)| p.kind == Kind::Heading)
            .map(|(i, p)| (i, p.text().trim().to_string()))
            .collect(),
    };

    let mut chapters: Vec<Chapter> = Vec::new();
    let first_start = starts.first().map(|(i, _)| *i).unwrap_or(story.len());
    if first_start > 0 {
        chapters.push(Chapter {
            heading: title.clone().unwrap_or_else(|| fallback_title.to_string()),
            paras: story[..first_start].to_vec(),
        });
    }
    for (k, (idx, heading)) in starts.iter().enumerate() {
        let stop = starts.get(k + 1).map(|(i, _)| *i).unwrap_or(story.len());
        let mut body = &story[*idx..stop];
        // The heading that opens a chapter is shown as the chapter heading, not repeated.
        if body.first().is_some_and(|p| p.kind == Kind::Heading) {
            body = &body[1..];
        }
        let heading = if heading.is_empty() {
            format!("Chapter {}", k + 1)
        } else {
            heading.clone()
        };
        chapters.push(Chapter {
            heading,
            paras: body.to_vec(),
        });
    }
    if chapters.is_empty() {
        chapters.push(Chapter {
            heading: title.clone().unwrap_or_else(|| fallback_title.to_string()),
            paras: story.to_vec(),
        });
    }
    Structured {
        title,
        authors,
        summary,
        link,
        chapters,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_numbers_are_recognised() {
        assert!(is_page_number("12"));
        assert!(is_page_number("- 12 -"));
        assert!(is_page_number("Page 12"));
        assert!(is_page_number("12 of 300"));
        assert!(!is_page_number("Chapter 12"));
        assert!(!is_page_number("1999 was a year"));
    }

    #[test]
    fn hyphen_join_keeps_or_drops_the_hyphen_by_the_known_words() {
        let mut known = HashSet::new();
        known.insert("together".to_string());
        let mut p = Para {
            kind: Kind::Body,
            center: false,
            page: 0,
            y: 0.0,
            runs: vec![Run {
                text: "stay to-".into(),
                bold: false,
                italic: false,
            }],
            chapter: false,
        };
        join_into(
            &mut p,
            &[Run {
                text: "gether now".into(),
                bold: false,
                italic: false,
            }],
            &known,
            false,
        );
        assert_eq!(p.text(), "stay together now");
        let mut q = Para {
            kind: Kind::Body,
            center: false,
            page: 0,
            y: 0.0,
            runs: vec![Run {
                text: "a well-".into(),
                bold: false,
                italic: false,
            }],
            chapter: false,
        };
        join_into(
            &mut q,
            &[Run {
                text: "known idea".into(),
                bold: false,
                italic: false,
            }],
            &HashSet::new(),
            false,
        );
        assert_eq!(q.text(), "a well-known idea");
    }

    #[test]
    fn scene_breaks_are_symbols_only() {
        assert!(is_scene("* * *"));
        assert!(is_scene("\u{2042}"));
        assert!(!is_scene("A sentence."));
        assert!(!is_scene(""));
    }
}
