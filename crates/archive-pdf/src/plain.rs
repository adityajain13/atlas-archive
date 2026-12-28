//! PDFs printed from a plain text file, such as the text copies an old fic downloader
//! saved. There are no fonts to go by: every line has the same size, the chapters are
//! numbered lines ("2. A Title"), bold is written `**so**` and italic `_so_`.

use crate::layout::{Kind, Line, Para, Run};
use std::collections::HashMap;

/// Fewest numbered lines that count as the chapters of a book.
const LEAST_CHAPTERS: usize = 3;
/// Lines between two chapters, in the middle of the book's own values. A list inside the
/// story has its numbers close together.
const LEAST_LINES: usize = 12;
const TITLE_CHARS: usize = 90;

/// Whether every line has the same size and no line has bold or italic letters.
pub fn is_plain(lines: &[Line]) -> bool {
    let Some(first) = lines.first() else {
        return false;
    };
    let same = lines
        .iter()
        .filter(|l| (l.size - first.size).abs() < 0.3)
        .count();
    same * 100 >= lines.len() * 98
        && lines
            .iter()
            .all(|l| l.runs.iter().all(|r| !r.bold && !r.italic))
}

/// "12. A Title" as its number and title.
fn numbered(text: &str) -> Option<(usize, &str)> {
    let (number, title) = text.trim().split_once(". ")?;
    if number.is_empty() || number.len() > 4 || !number.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let title = title.trim();
    (!title.is_empty() && title.chars().count() <= TITLE_CHARS)
        .then(|| number.parse().ok().map(|n| (n, title)))
        .flatten()
}

/// The numbered chapter lines, as line index and title. They count 1, 2, 3 with none left
/// out, each stands alone, and there is a good piece of text between them. When a number
/// comes more than once, the line with the most room above it is the chapter.
pub fn chapter_lines(lines: &[Line], typical: f64) -> HashMap<usize, String> {
    struct Step {
        line: usize,
        title: String,
        room: f64,
        before: Option<usize>,
    }
    let gap = |a: usize, b: usize| -> Option<f64> {
        let (a, b) = (lines.get(a)?, lines.get(b)?);
        (a.page == b.page).then_some(a.y - b.y)
    };
    let mut steps: Vec<Step> = Vec::new();
    // The best line so far for each number, with the room of its whole chain.
    let mut best: HashMap<usize, usize> = HashMap::new();
    let mut last = 0;
    for (i, l) in lines.iter().enumerate() {
        let text = l.text();
        let Some((n, title)) = numbered(&text) else {
            continue;
        };
        let above = i.checked_sub(1).and_then(|p| gap(p, i));
        let below = gap(i, i + 1);
        let alone = |g: Option<f64>| g.is_none_or(|g| g > 1.6 * typical);
        if !alone(above) || !alone(below) {
            continue;
        }
        let before = match n {
            0 => continue,
            1 => None,
            _ => match best.get(&(n - 1)) {
                Some(b) => Some(*b),
                None => continue,
            },
        };
        // At the top of a page the room above cannot be seen. It counts as a chapter's.
        let room = above.unwrap_or(3.0 * typical).min(3.0 * typical)
            + before.map_or(0.0, |b| steps[b].room);
        if best.get(&n).is_none_or(|b| steps[*b].room < room) {
            steps.push(Step {
                line: i,
                title: title.to_string(),
                room,
                before,
            });
            best.insert(n, steps.len() - 1);
            last = last.max(n);
        }
    }
    let mut chain = Vec::new();
    let mut at = best.get(&last).copied();
    while let Some(s) = at {
        chain.push(s);
        at = steps[s].before;
    }
    chain.reverse();
    if chain.len() < LEAST_CHAPTERS {
        return HashMap::new();
    }
    let mut spans: Vec<usize> = chain
        .windows(2)
        .map(|w| steps[w[1]].line - steps[w[0]].line)
        .collect();
    spans.sort_unstable();
    if spans[spans.len() / 2] < LEAST_LINES {
        return HashMap::new();
    }
    chain
        .into_iter()
        .map(|s| (steps[s].line, steps[s].title.clone()))
        .collect()
}

/// Reads the marks for bold and italic, and drops what the downloader wrote round the
/// story: a chapter's name said again under its title, and the "End file." line.
pub fn tidy(paras: Vec<Para>) -> Vec<Para> {
    let mut out: Vec<Para> = Vec::new();
    // The number and title of the chapter whose first lines are being read.
    let mut opening: Option<(usize, String)> = None;
    let mut chapter = 0;
    for mut p in paras {
        if p.chapter {
            chapter += 1;
            opening = Some((chapter, p.text().trim().to_lowercase()));
            out.push(p);
            continue;
        }
        let text = p.text();
        // A mark alone on a line opens or closes bold. It is no scene break.
        if matches!(text.trim(), "**" | "** **" | "_") {
            continue;
        }
        if p.kind != Kind::Scene {
            p.runs = marked(&text);
        }
        if let Some((n, title)) = &opening {
            let said = p.text().trim().trim_end_matches([':', '.']).to_lowercase();
            if said == *title
                || said == format!("chapter {n}")
                || said == format!("chapter {n}: {title}")
            {
                continue;
            }
            opening = None;
        }
        out.push(p);
    }
    if out.last().is_some_and(|p| p.text().trim() == "End file.") {
        out.pop();
    }
    out
}

/// One paragraph with its marks read. `**` turns bold on and off and `_` italic. The text
/// copies are untidy: four marks in a row change nothing, and marks at the end of a
/// paragraph close it, however many there are.
fn marked(text: &str) -> Vec<Run> {
    let mut body = text.trim();
    let is_mark = |c: char| c == '*' || c == ' ';
    let mut bold = false;
    if body.starts_with("**") {
        bold = body.len() - body.trim_start_matches('*').len() != 4;
        body = body.trim_start_matches('*').trim_start();
    }
    let mut closed = false;
    if body.ends_with("**") {
        closed = true;
        body = body.trim_end_matches(is_mark);
    }
    // The turns of bold inside the text.
    let chars: Vec<char> = body.chars().collect();
    let run_at = |i: usize, c: char| chars[i..].iter().take_while(|x| **x == c).count();
    let mut turns = 0;
    let mut i = 0;
    while i < chars.len() {
        let n = run_at(i, '*');
        if n >= 2 {
            turns += n / 2;
        }
        i += n.max(1);
    }
    if closed && !bold && turns % 2 == 0 {
        // Bold that was opened on a line above.
        bold = true;
    } else if !closed && !bold && turns % 2 == 1 {
        // No pair: a word with letters starred out, not a mark.
        return italics(body, false);
    }
    let mut out: Vec<Run> = Vec::new();
    let mut piece = String::new();
    let mut parts: Vec<(String, bool)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let n = run_at(i, '*');
        if n >= 2 {
            if (n / 2) % 2 == 1 {
                parts.push((std::mem::take(&mut piece), bold));
                bold = !bold;
            }
            i += n;
        } else {
            piece.push(chars[i]);
            i += 1;
        }
    }
    parts.push((piece, bold));
    // Italic is read over the whole paragraph, so its marks may lie in different parts.
    let marks = parts.iter().map(|(t, _)| italic_marks(t)).sum::<usize>();
    let mut on = false;
    for (t, b) in parts {
        for r in italics_from(&t, b, marks > 1, &mut on) {
            push(&mut out, r);
        }
    }
    out
}

fn italics(text: &str, bold: bool) -> Vec<Run> {
    italics_from(text, bold, italic_marks(text) > 1, &mut false)
}

/// Single underscores. A row of them is a line or a blank, not a mark.
fn italic_marks(text: &str) -> usize {
    let c: Vec<char> = text.chars().collect();
    (0..c.len()).filter(|i| single(&c, *i)).count()
}

fn single(c: &[char], i: usize) -> bool {
    c[i] == '_' && (i == 0 || c[i - 1] != '_') && c.get(i + 1) != Some(&'_')
}

/// One of exactly two underscores next to each other.
fn double(c: &[char], i: usize) -> bool {
    let at = |i: Option<usize>| i.and_then(|i| c.get(i)) == Some(&'_');
    let (a, b) = (at(i.checked_sub(1)), at(Some(i + 1)));
    at(Some(i)) && ((a && !b && !at(i.checked_sub(2))) || (b && !a && !at(Some(i + 2))))
}

fn italics_from(text: &str, bold: bool, read: bool, on: &mut bool) -> Vec<Run> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut piece = String::new();
    for i in 0..c.len() {
        if read && single(&c, i) {
            push(
                &mut out,
                Run {
                    text: std::mem::take(&mut piece),
                    bold,
                    italic: *on,
                },
            );
            *on = !*on;
        } else if read && double(&c, i) {
            // Closed and opened again: nothing changes.
        } else {
            piece.push(c[i]);
        }
    }
    push(
        &mut out,
        Run {
            text: piece,
            bold,
            italic: *on,
        },
    );
    out
}

fn push(out: &mut Vec<Run>, r: Run) {
    if r.text.is_empty() {
        return;
    }
    match out.last_mut() {
        Some(l) if l.bold == r.bold && l.italic == r.italic => l.text.push_str(&r.text),
        _ => out.push(r),
    }
}

/// The name of a text file or an old document that a print gave as the title, without the
/// program's name and the file ending. `None` when the title is no file name.
pub fn file_title(title: &str) -> Option<String> {
    let mut t = title.trim();
    t = t.strip_prefix("Microsoft Word - ").unwrap_or(t);
    for program in [" - Notepad", " - WordPad", " - Notepad++"] {
        t = t.strip_suffix(program).unwrap_or(t);
    }
    let lower = t.to_lowercase();
    for end in [".txt", ".docx", ".doc", ".rtf", ".odt", ".html", ".htm"] {
        if lower.ends_with(end) {
            t = &t[..t.len() - end.len()];
            break;
        }
    }
    (t != title.trim())
        .then(|| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// The title that stands over a "by Somebody" line near the top of the first page.
pub fn title_over_byline(text: &str) -> Option<String> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(6)
        .collect();
    lines.windows(2).find_map(|w| {
        let by = w[1].len() <= 60 && w[1].get(..3).is_some_and(|s| s.eq_ignore_ascii_case("by "));
        (by && w[0].chars().count() <= 150 && file_title(w[0]).is_none()).then(|| w[0].to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> String {
        marked(text)
            .iter()
            .map(|r| match (r.bold, r.italic) {
                (true, true) => format!("<bi>{}</>", r.text),
                (true, false) => format!("<b>{}</>", r.text),
                (false, true) => format!("<i>{}</>", r.text),
                _ => r.text.clone(),
            })
            .collect()
    }

    #[test]
    fn marks_become_bold_and_italic() {
        assert_eq!(shown("_Not the lamp again._"), "<i>Not the lamp again.</>");
        assert_eq!(shown("He took _the_ boat."), "He took <i>the</> boat.");
        assert_eq!(shown("**Note: thanks! **"), "<b>Note: thanks!</>");
        assert_eq!(shown("Writer's note:**"), "<b>Writer's note:</>");
        assert_eq!(shown("**~quayside*****"), "<b>~quayside</>");
        assert_eq!(
            shown("**To ****Pell**** and Moss.**"),
            "<b>To Pell and Moss.</>"
        );
        assert_eq!(shown("**was it** **so?**"), "<b>was it</> <b>so?</>");
        assert_eq!(
            shown("**It is **_**all**_** theirs.**"),
            "<b>It is </><bi>all</><b> theirs.</>"
        );
        assert_eq!(
            shown("She was **not** amused."),
            "She was <b>not</> amused."
        );
    }

    #[test]
    fn marks_that_close_and_open_again_go() {
        assert_eq!(shown("_It is __just__ Moss. _"), "<i>It is just Moss. </>");
    }

    #[test]
    fn a_lone_mark_stays_text() {
        assert_eq!(
            shown("the file tide_table is gone"),
            "the file tide_table is gone"
        );
        assert_eq!(shown("Name: ______ here"), "Name: ______ here");
        assert_eq!(shown("He swore, f*** it."), "He swore, f*** it.");
        assert_eq!(shown("5 * 3 is fifteen"), "5 * 3 is fifteen");
    }

    #[test]
    fn a_file_name_is_no_title() {
        assert_eq!(
            file_title("Harbour - Pell - The Tide.txt - Notepad").as_deref(),
            Some("Harbour - Pell - The Tide")
        );
        assert_eq!(
            file_title("Microsoft Word - Tide.doc").as_deref(),
            Some("Tide")
        );
        assert_eq!(file_title("The Tide"), None);
        assert_eq!(
            title_over_byline("Tide.txt\n\nThe Tide\nby Pell\n").as_deref(),
            Some("The Tide")
        );
        assert_eq!(title_over_byline("Tide.txt\nby Pell\n"), None);
    }
}
