//! A chapter as a reader sees it, with the place of each character in the markup.

use super::*;

/// One visible character. `ch` is ' ' for any run of whitespace and '\n' for a `<br>`
/// (a boundary that no rule crosses; its own source range is empty).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Vis {
    pub(crate) ch: char,
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(super) italic: bool,
    /// Inside a link, preformatted text or code, or part of a URL or address.
    pub(super) skip: bool,
}

pub(crate) struct BlockVis {
    pub(crate) vis: Vec<Vis>,
    pub(super) heading: bool,
    pub(crate) divider: bool,
    /// The bytes it takes in the source, and whether that is only a part of an element.
    pub(crate) span: (usize, usize),
    pub(crate) run: bool,
}

pub(super) const VOID_BREAK: &str = "br";

pub(crate) fn block_vis(src: &str) -> Vec<BlockVis> {
    let doc = blocks::parse(src);
    let spans: Vec<(usize, usize)> = doc.blocks.iter().map(|b| (b.start, b.end)).collect();
    let mut out: Vec<BlockVis> = doc
        .blocks
        .iter()
        .map(|b| BlockVis {
            vis: Vec::new(),
            heading: b.is_heading,
            divider: b.is_divider,
            span: (b.start, b.end),
            run: b.is_run,
        })
        .collect();
    let mut open: Vec<String> = Vec::new();
    let mut italic = 0usize;
    let mut skip = 0usize;
    for tok in markup::tokenize(src) {
        match tok {
            Token::Start {
                name,
                start,
                self_closing,
                ..
            } => {
                if name == VOID_BREAK {
                    if let Some(bi) = block_at(&spans, start) {
                        out[bi].vis.push(Vis {
                            ch: '\n',
                            start,
                            end: start,
                            italic: italic > 0,
                            skip: skip > 0,
                        });
                    }
                    continue;
                }
                if self_closing || markup::is_void(&name) {
                    continue;
                }
                adjust(&name, 1, &mut italic, &mut skip);
                open.push(name);
            }
            Token::End { name, .. } => {
                if open.contains(&name) {
                    while let Some(top) = open.pop() {
                        adjust(&top, -1, &mut italic, &mut skip);
                        if top == name {
                            break;
                        }
                    }
                }
            }
            Token::Text { start, end } => {
                add_text(&mut out, &spans, src, start, end, italic > 0, skip > 0);
            }
        }
    }
    for block in &mut out {
        mark_urls(&mut block.vis);
    }
    out
}

pub(super) fn adjust(name: &str, step: i32, italic: &mut usize, skip: &mut usize) {
    let bump = |n: &mut usize| {
        if step > 0 {
            *n += 1;
        } else {
            *n = n.saturating_sub(1);
        }
    };
    match name {
        "em" | "i" => bump(italic),
        "a" | "pre" | "code" => bump(skip),
        _ => {}
    }
}

/// The block whose span holds `pos`, found by binary search over block starts.
pub(super) fn block_at(spans: &[(usize, usize)], pos: usize) -> Option<usize> {
    let i = spans.partition_point(|&(s, _)| s <= pos);
    let k = i.checked_sub(1)?;
    (pos < spans[k].1).then_some(k)
}

pub(super) fn add_text(
    out: &mut [BlockVis],
    spans: &[(usize, usize)],
    src: &str,
    start: usize,
    end: usize,
    italic: bool,
    skip: bool,
) {
    let Some(bi) = block_at(spans, start) else {
        return;
    };
    let Some(raw) = src.get(start..end) else {
        return;
    };
    let vis = &mut out[bi].vis;
    // Whitespace inside one text run collapses to one space. Runs that meet across a
    // tag stay as two spaces, so no rule fires on them: that is the safe side.
    let mut run_open = false;
    let mut i = 0usize;
    while i < raw.len() {
        let Some(c) = raw[i..].chars().next() else {
            break;
        };
        let (ch, len) = if c == '&' {
            entity_at(&raw[i..]).unwrap_or(('&', 1))
        } else {
            (c, c.len_utf8())
        };
        let (abs_s, abs_e) = (start + i, start + i + len);
        i += len;
        if ch.is_whitespace() {
            match vis.last_mut() {
                Some(last) if run_open => last.end = abs_e,
                _ => {
                    vis.push(Vis {
                        ch: ' ',
                        start: abs_s,
                        end: abs_e,
                        italic,
                        skip,
                    });
                    run_open = true;
                }
            }
        } else {
            run_open = false;
            // Treat a curly apostrophe as a straight one.
            let ch = if ch == '\u{2019}' { '\'' } else { ch };
            vis.push(Vis {
                ch,
                start: abs_s,
                end: abs_e,
                italic,
                skip,
            });
        }
    }
}

/// Decodes one entity at the start of `s`. Returns the character and the bytes used.
pub(super) fn entity_at(s: &str) -> Option<(char, usize)> {
    let window = s.get(..s.len().min(12))?;
    let semi = window.find(';')?;
    let body = &s[1..semi];
    let ch = if let Some(num) = body.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse::<u32>().ok()?,
        };
        char::from_u32(code)?
    } else {
        match body {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => '\u{a0}',
            "ndash" => '\u{2013}',
            "mdash" => '\u{2014}',
            "hellip" => '\u{2026}',
            "lsquo" => '\u{2018}',
            "rsquo" => '\u{2019}',
            "ldquo" => '\u{201c}',
            "rdquo" => '\u{201d}',
            "eacute" => 'é',
            "egrave" => 'è',
            "ecirc" => 'ê',
            "aacute" => 'á',
            "agrave" => 'à',
            "acirc" => 'â',
            "auml" => 'ä',
            "iacute" => 'í',
            "iuml" => 'ï',
            "oacute" => 'ó',
            "ocirc" => 'ô',
            "ouml" => 'ö',
            "uacute" => 'ú',
            "uuml" => 'ü',
            "ntilde" => 'ñ',
            "ccedil" => 'ç',
            _ => return None,
        }
    };
    Some((ch, semi + 1))
}

/// Marks every character of a whitespace-free chunk that looks like a URL, an
/// address or a path, so that no rule reads inside it.
pub(super) fn mark_urls(vis: &mut [Vis]) {
    let mut i = 0usize;
    while i < vis.len() {
        if vis[i].ch == ' ' || vis[i].ch == '\n' {
            i += 1;
            continue;
        }
        let s = i;
        while i < vis.len() && vis[i].ch != ' ' && vis[i].ch != '\n' {
            i += 1;
        }
        let chunk: String = vis[s..i].iter().map(|v| v.ch).collect();
        if chunk.contains("://") || chunk.contains("www.") || chunk.contains(['@', '/']) {
            for v in &mut vis[s..i] {
                v.skip = true;
            }
        }
    }
}

/// Counts every ASCII letter run in the book, lower-cased. Used for "seen once". A word with a
/// capital in the middle of a sentence is also counted as it is written ("Ines"): it is a name.
pub(super) fn word_counts(sources: &[Option<String>]) -> HashMap<String, u32> {
    let mut counts = HashMap::new();
    for src in sources.iter().flatten() {
        if details::is_details_page(src) {
            continue;
        }
        for block in block_vis(src) {
            for run in letter_runs(&block.vis) {
                let at = run.s;
                let word = text_of(&block.vis, run);
                if word.starts_with(|c: char| c.is_ascii_uppercase())
                    && !sentence_start(&block.vis, at)
                {
                    *counts.entry(word.clone()).or_insert(0) += 1;
                }
                *counts.entry(word.to_ascii_lowercase()).or_insert(0) += 1;
            }
        }
    }
    counts
}

/// Reads one chapter's text. A chapter that is missing or not UTF-8 gives `None`.
pub(crate) fn chapter_text(book: &Epub, path: &str, problems: &mut Vec<String>) -> Option<String> {
    let entry = book.entry(path)?;
    match String::from_utf8(entry.data.clone()) {
        Ok(text) => Some(text),
        Err(_) => {
            problems.push(format!("{path} is not UTF-8 and was skipped"));
            None
        }
    }
}

/// A maximal run of ASCII letters, as indices into a block's visible characters.
#[derive(Debug, Clone, Copy)]
pub(super) struct Run {
    pub(super) s: usize,
    pub(super) e: usize,
}

pub(super) fn letter_runs(vis: &[Vis]) -> Vec<Run> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < vis.len() {
        if vis[i].ch.is_ascii_alphabetic() {
            let s = i;
            while i < vis.len() && vis[i].ch.is_ascii_alphabetic() {
                i += 1;
            }
            out.push(Run { s, e: i });
        } else {
            i += 1;
        }
    }
    out
}

pub(super) fn text_of(vis: &[Vis], run: Run) -> String {
    vis[run.s..run.e].iter().map(|v| v.ch).collect()
}

pub(super) fn prev_char(vis: &[Vis], at: usize) -> Option<char> {
    at.checked_sub(1).map(|p| vis[p].ch)
}

pub(super) fn next_char(vis: &[Vis], at: usize) -> Option<char> {
    vis.get(at).map(|v| v.ch)
}

/// A word that stands alone: not part of a longer token, URL, number or path.
pub(super) fn is_clean_word(prev: Option<char>, next: Option<char>) -> bool {
    let prev_ok = prev.is_none_or(|c| !(c.is_alphanumeric() || "'-/@#.".contains(c)));
    let next_ok = next.is_none_or(|c| !(c.is_alphanumeric() || "'-/@".contains(c)));
    prev_ok && next_ok
}

pub(super) struct Tok {
    pub(super) s: usize,
    pub(super) e: usize,
    pub(super) text: String,
    pub(super) lower: bool,
    pub(super) cap: bool,
    pub(super) italic: bool,
}

/// Words that may be fixed: clean, and outside links, code and URLs.
pub(super) fn tokens(vis: &[Vis]) -> Vec<Tok> {
    letter_runs(vis)
        .into_iter()
        .filter(|r| {
            is_clean_word(prev_char(vis, r.s), next_char(vis, r.e))
                && !vis[r.s..r.e].iter().any(|v| v.skip)
        })
        .map(|r| {
            let text = text_of(vis, r);
            let lower = text.chars().all(|c| c.is_ascii_lowercase());
            let cap = text.starts_with(|c: char| c.is_ascii_uppercase())
                && text.chars().skip(1).all(|c| c.is_ascii_lowercase());
            let italic = vis[r.s..r.e].iter().any(|v| v.italic);
            Tok {
                s: r.s,
                e: r.e,
                text,
                lower,
                cap,
                italic,
            }
        })
        .collect()
}

/// A capital letter that starts a sentence: block start, after . ! ? or an opening quote.
pub(super) fn sentence_start(vis: &[Vis], at: usize) -> bool {
    let mut j = at;
    while j > 0 && vis[j - 1].ch == ' ' {
        j -= 1;
    }
    if j == 0 {
        return true;
    }
    matches!(
        vis[j - 1].ch,
        '.' | '!' | '?' | '"' | '\u{201c}' | '\u{2018}' | '\n'
    )
}

/// Two words that touch with a single space between them and nothing else.
pub(super) fn one_space_between(vis: &[Vis], a_end: usize, b_start: usize) -> bool {
    b_start == a_end + 1 && vis[a_end].ch == ' '
}

pub(super) fn is_boundary(c: char) -> bool {
    c == ' ' || c == '\n'
}

/// Up to 60 characters before `at` in the block, cut at a word.
pub(super) fn context_before(vis: &[Vis], at: usize) -> String {
    let start = at.saturating_sub(60);
    let mut chunk: Vec<char> = vis[start..at].iter().map(|v| v.ch).collect();
    if start > 0 {
        match chunk.iter().position(|&c| is_boundary(c)) {
            Some(p) => {
                chunk.drain(..=p);
            }
            None => chunk.clear(),
        }
    }
    chunk.into_iter().collect()
}

/// Up to 60 characters after `at` in the block, cut at a word.
pub(super) fn context_after(vis: &[Vis], at: usize) -> String {
    let end = (at + 60).min(vis.len());
    let mut chunk: Vec<char> = vis[at..end].iter().map(|v| v.ch).collect();
    if end < vis.len() {
        match chunk.iter().rposition(|&c| is_boundary(c)) {
            Some(p) => chunk.truncate(p),
            None => chunk.clear(),
        }
    }
    chunk.into_iter().collect()
}
