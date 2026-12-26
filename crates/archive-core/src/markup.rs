//! A small, tolerant tag tokenizer for XHTML, OPF, NCX and nav documents.
//!
//! It is not a validating parser. It records byte positions so that callers can
//! cut whole elements out of the original text, and it accepts the sloppy markup
//! found in real fanfic exports (unclosed `<br>`, bare `&nbsp;`, stray `<`).

/// One lexical token with its byte range in the source.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// `<name attrs>` or `<name attrs/>`. Name is lowercased.
    Start {
        name: String,
        attrs: Vec<(String, String)>,
        start: usize,
        end: usize,
        self_closing: bool,
    },
    /// `</name>`. Name is lowercased.
    End {
        name: String,
        start: usize,
        end: usize,
    },
    /// Character data between tags, raw (entities not decoded).
    Text { start: usize, end: usize },
}

/// Elements that never have a closing tag in HTML.
pub const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

pub fn is_void(name: &str) -> bool {
    VOID_ELEMENTS.contains(&name)
}

/// Splits `src` into tokens. Comments, doctypes, processing instructions and
/// CDATA produce no tokens. The contents of script and style are skipped.
pub fn tokenize(src: &str) -> Vec<Token> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut pos = 0usize;
    let mut text_start: Option<usize> = None;

    while pos < bytes.len() {
        if bytes[pos] != b'<' {
            if text_start.is_none() {
                text_start = Some(pos);
            }
            pos += 1;
            continue;
        }
        let next = bytes.get(pos + 1).copied().unwrap_or(b' ');
        let is_tag_start = next.is_ascii_alphabetic() || next == b'/';
        let is_markup = next == b'!' || next == b'?';
        if !is_tag_start && !is_markup {
            if text_start.is_none() {
                text_start = Some(pos);
            }
            pos += 1;
            continue;
        }
        flush_text(&mut out, &mut text_start, pos);
        if src[pos..].starts_with("<!--") {
            pos = match src[pos + 4..].find("-->") {
                Some(i) => pos + 4 + i + 3,
                None => bytes.len(),
            };
            continue;
        }
        if src[pos..].starts_with("<![CDATA[") {
            pos = match src[pos..].find("]]>") {
                Some(i) => pos + i + 3,
                None => bytes.len(),
            };
            continue;
        }
        if is_markup {
            pos = match src[pos..].find('>') {
                Some(i) => pos + i + 1,
                None => bytes.len(),
            };
            continue;
        }
        let Some(close) = find_tag_end(src, pos) else {
            // Unterminated tag: treat the rest as text.
            text_start = Some(pos);
            break;
        };
        let inner = &src[pos + 1..close - 1];
        let end = close;
        if let Some(rest) = inner.strip_prefix('/') {
            let name = tag_name(rest);
            out.push(Token::End {
                name,
                start: pos,
                end,
            });
        } else {
            let self_closing = inner.trim_end().ends_with('/');
            let body = if self_closing {
                inner.trim_end().trim_end_matches('/')
            } else {
                inner
            };
            let name = tag_name(body);
            let attrs = parse_attrs(&body[name_len(body)..]);
            let is_raw = name == "script" || name == "style";
            out.push(Token::Start {
                name: name.clone(),
                attrs,
                start: pos,
                end,
                self_closing,
            });
            if is_raw && !self_closing {
                let lower = src[end..].to_ascii_lowercase();
                let close_tag = format!("</{name}");
                pos = match lower.find(&close_tag) {
                    Some(i) => {
                        let at = end + i;
                        // Emit the closing tag so element structure stays intact.
                        let stop = src[at..]
                            .find('>')
                            .map(|j| at + j + 1)
                            .unwrap_or(bytes.len());
                        out.push(Token::End {
                            name: name.clone(),
                            start: at,
                            end: stop,
                        });
                        stop
                    }
                    None => bytes.len(),
                };
                continue;
            }
        }
        pos = end;
    }
    flush_text(&mut out, &mut text_start, bytes.len());
    out
}

fn flush_text(out: &mut Vec<Token>, text_start: &mut Option<usize>, pos: usize) {
    if let Some(s) = text_start.take() {
        if pos > s {
            out.push(Token::Text { start: s, end: pos });
        }
    }
}

/// Returns the byte index just after the `>` that closes the tag starting at `pos`.
/// Quoted attribute values may contain `>`.
fn find_tag_end(src: &str, pos: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut i = pos + 1;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => match b {
                b'"' | b'\'' => quote = Some(b),
                b'>' => return Some(i + 1),
                _ => {}
            },
        }
        i += 1;
    }
    None
}

fn name_len(body: &str) -> usize {
    body.find(|c: char| c.is_whitespace() || c == '/' || c == '>')
        .unwrap_or(body.len())
}

fn tag_name(body: &str) -> String {
    body[..name_len(body)].trim().to_ascii_lowercase()
}

fn parse_attrs(mut s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    loop {
        s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if s.is_empty() {
            break;
        }
        let name_end = s
            .find(|c: char| c.is_whitespace() || c == '=' || c == '/')
            .unwrap_or(s.len());
        if name_end == 0 {
            // A stray '=' or quote; skip one character.
            let skip = s.chars().next().map(char::len_utf8).unwrap_or(1);
            s = &s[skip..];
            continue;
        }
        let name = s[..name_end].to_ascii_lowercase();
        s = s[name_end..].trim_start();
        let value = if let Some(rest) = s.strip_prefix('=') {
            let rest = rest.trim_start();
            if let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let inner = &rest[1..];
                match inner.find(q) {
                    Some(i) => {
                        s = &inner[i + 1..];
                        inner[..i].to_string()
                    }
                    None => {
                        s = "";
                        inner.to_string()
                    }
                }
            } else {
                let end = rest.find(|c: char| c.is_whitespace()).unwrap_or(rest.len());
                s = &rest[end..];
                rest[..end].to_string()
            }
        } else {
            String::new()
        };
        out.push((name, value));
    }
    out
}

/// Looks up an attribute by lowercase name.
pub fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

/// A whole element (start tag through matching end tag) found by [`find_elements`].
#[derive(Debug, Clone)]
pub struct ElementSpan {
    pub attrs: Vec<(String, String)>,
    pub start: usize,
    pub end: usize,
    /// Byte index where the start tag ends (inner content starts here).
    pub inner_start: usize,
    /// Byte index where the closing tag starts (inner content ends here).
    pub inner_end: usize,
}

/// An open element: (start tag start, attributes, inner start).
type OpenSpan = (usize, Vec<(String, String)>, usize);

/// Finds every element with the given (lowercase) name. For elements without a
/// closing tag the span ends at the end of the start tag.
pub fn find_elements(src: &str, name: &str) -> Vec<ElementSpan> {
    let tokens = tokenize(src);
    let mut out = Vec::new();
    // Open elements: (start, attrs, inner_start), matched by a stack of indexes.
    let mut open: Vec<OpenSpan> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for t in &tokens {
        match t {
            Token::Start {
                name: n,
                attrs,
                start,
                end,
                self_closing,
            } => {
                if n == name {
                    if *self_closing {
                        out.push(ElementSpan {
                            attrs: attrs.clone(),
                            start: *start,
                            end: *end,
                            inner_start: *end,
                            inner_end: *end,
                        });
                    } else {
                        open.push((*start, attrs.clone(), *end));
                        stack.push(open.len() - 1);
                    }
                }
            }
            Token::End {
                name: n,
                start,
                end,
            } => {
                if n == name {
                    if let Some(idx) = stack.pop() {
                        let (s, attrs, inner_start) = open[idx].clone();
                        out.push(ElementSpan {
                            attrs,
                            start: s,
                            end: *end,
                            inner_start,
                            inner_end: *start,
                        });
                    }
                }
            }
            Token::Text { .. } => {}
        }
    }
    // Elements never closed: end at their start tag's end.
    for idx in stack {
        let (s, attrs, inner_start) = open[idx].clone();
        out.push(ElementSpan {
            attrs,
            start: s,
            end: inner_start,
            inner_start,
            inner_end: inner_start,
        });
    }
    out.sort_by_key(|e| e.start);
    out
}

/// Decodes the entities that show up in real fanfic markup. Unknown entities
/// are left as they are.
pub fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        match after.find(';') {
            Some(semi) if semi <= 12 => {
                let body = &after[1..semi];
                if let Some(ch) = decode_one(body) {
                    out.push(ch);
                    rest = &after[semi + 1..];
                    continue;
                }
                out.push('&');
                rest = &after[1..];
            }
            _ => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_one(body: &str) -> Option<char> {
    if let Some(num) = body.strip_prefix('#') {
        let code = if let Some(hex) = num.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            num.parse::<u32>().ok()?
        };
        return char::from_u32(code);
    }
    Some(match body {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "ensp" | "emsp" | "thinsp" => ' ',
        "ndash" => '\u{2013}',
        "mdash" => '\u{2014}',
        "hellip" => '\u{2026}',
        "lsquo" => '\u{2018}',
        "rsquo" => '\u{2019}',
        "ldquo" => '\u{201c}',
        "rdquo" => '\u{201d}',
        "bull" => '\u{2022}',
        "hearts" => '\u{2665}',
        "times" => '\u{d7}',
        _ => return None,
    })
}

/// Decodes entities, turns every run of whitespace (including no-break spaces)
/// into one space, and trims the ends.
pub fn normalize_text(raw: &str) -> String {
    let decoded = decode_entities(raw);
    let mut out = String::with_capacity(decoded.len());
    for word in decoded.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Percent-decodes an href or path (`%20` becomes a space).
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_tags_and_text() {
        let toks = tokenize("<p class=\"a b\">Hi <em>there</em></p>");
        assert_eq!(toks.len(), 6);
        match &toks[0] {
            Token::Start { name, attrs, .. } => {
                assert_eq!(name, "p");
                assert_eq!(attr(attrs, "class"), Some("a b"));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn tolerates_unclosed_br_and_stray_lt() {
        let toks = tokenize("a < b<br>c<hr/>");
        let starts = toks
            .iter()
            .filter(|t| matches!(t, Token::Start { .. }))
            .count();
        assert_eq!(starts, 2);
    }

    #[test]
    fn skips_comments_and_script_body() {
        let toks = tokenize("<!-- <p>no</p> --><script>var x = '<p>';</script>yes");
        let names: Vec<String> = toks
            .iter()
            .filter_map(|t| match t {
                Token::Start { name, .. } | Token::End { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(names, vec!["script", "script"]);
    }

    #[test]
    fn decodes_entities_and_normalizes() {
        assert_eq!(
            normalize_text("a&nbsp;&nbsp;b &amp; &#x41;&#66;"),
            "a b & AB"
        );
        assert_eq!(decode_entities("&unknown; &"), "&unknown; &");
    }

    #[test]
    fn percent_decodes() {
        assert_eq!(percent_decode("ch%201.xhtml"), "ch 1.xhtml");
        assert_eq!(percent_decode("bad%zz%"), "bad%zz%");
    }

    #[test]
    fn finds_whole_elements() {
        let src = "<ul><li>a<li><b>x</b></li></ul><li/>";
        let spans = find_elements(src, "li");
        assert_eq!(spans.len(), 3);
        assert_eq!(&src[spans[2].start..spans[2].end], "<li/>");
    }
}
