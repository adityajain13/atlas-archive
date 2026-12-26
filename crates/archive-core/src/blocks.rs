//! Splits a chapter's XHTML into ordered leaf blocks.
//!
//! A leaf block is a block-level element (p, h1-h6, li, blockquote, div) that
//! holds text directly and contains no block children. When a block-level
//! element has block children, or two or more `<br>` separate its text, the
//! text between those points becomes a "run" block that covers only that text.

use crate::markup::{self, attr, normalize_text, Token};
use std::mem;

/// Elements that become blocks when they hold text directly.
pub const BLOCK_TAGS: &[&str] = &[
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "li",
    "blockquote",
    "div",
];

/// Elements that structure a flow but never become blocks themselves.
pub const CONTAINER_TAGS: &[&str] = &[
    "body", "section", "article", "main", "header", "footer", "nav", "aside", "figure", "td", "th",
    "dd", "dt", "ul", "ol", "dl", "table", "tr", "tbody", "thead", "center", "pre",
];

/// Characters that make up a visual divider such as `* * *` or `~~~`.
const DIVIDER_CHARS: &[char] = &[
    '*', '-', '_', '=', '~', '#', 'o', 'O', 'x', 'X', '.', '\u{2022}', '\u{2500}', '\u{2014}',
];

/// An element above a block in the document, used for context checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ancestor {
    pub tag: String,
    pub class: String,
    pub id: String,
}

/// Any element found in the chapter, with its byte range and parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub tag: String,
    pub class: String,
    pub id: String,
    pub start: usize,
    pub end: usize,
    pub parent: Option<usize>,
}

/// One leaf block (or run, or divider) of a chapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub index: usize,
    /// Byte range of the block in the chapter source.
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub words: usize,
    pub tag: String,
    pub class: String,
    pub id: String,
    pub ancestors: Vec<Ancestor>,
    pub is_divider: bool,
    pub is_heading: bool,
    /// True when the block covers only part of an element's text.
    pub is_run: bool,
    /// True when every piece of text in the block sits inside italics.
    pub italic_only: bool,
    /// True when every piece of text in the block sits inside bold.
    pub bold_only: bool,
    /// True when every piece of text in the block is underlined.
    pub underline_only: bool,
    /// True when the block, or an ancestor, is centred by its style or a centre class.
    pub centred: bool,
}

impl Block {
    /// True when any ancestor or the block itself has the given class token.
    pub fn in_class(&self, token: &str) -> bool {
        has_token(&self.class, token) || self.ancestors.iter().any(|a| has_token(&a.class, token))
    }
}

/// A parsed chapter: its blocks in document order and all of its elements.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Doc {
    pub blocks: Vec<Block>,
    pub elements: Vec<Element>,
    /// Text of the first heading, else of the `<title>` element.
    pub title: Option<String>,
    pub words: usize,
}

pub fn has_token(class: &str, token: &str) -> bool {
    class
        .split_whitespace()
        .any(|c| c.eq_ignore_ascii_case(token))
}

/// True for text made only of at least three divider characters and spaces.
pub fn is_divider_text(text: &str) -> bool {
    let mut marks = 0usize;
    for c in text.chars() {
        if c.is_whitespace() {
            continue;
        }
        if DIVIDER_CHARS.contains(&c) {
            marks += 1;
        } else {
            return false;
        }
    }
    marks >= 3
}

pub fn parse(src: &str) -> Doc {
    let mut b = Builder::new(src);
    for tok in markup::tokenize(src) {
        match tok {
            Token::Start {
                name,
                attrs,
                start,
                end,
                self_closing,
            } => b.start_tag(&name, &attrs, start, end, self_closing),
            Token::End { name, start, end } => b.end_tag(&name, start, end),
            Token::Text { start, end } => b.text(start, end),
        }
    }
    b.finish(src.len());
    let mut blocks = b.blocks;
    blocks.sort_by_key(|b| (b.start, b.end));
    for (i, blk) in blocks.iter_mut().enumerate() {
        blk.index = i;
    }
    let title = blocks
        .iter()
        .find(|b| b.is_heading && !b.text.is_empty())
        .map(|b| b.text.clone())
        .or_else(|| {
            markup::find_elements(src, "title")
                .first()
                .map(|e| normalize_text(&src[e.inner_start..e.inner_end]))
                .filter(|t| !t.is_empty())
        });
    let words = blocks
        .iter()
        .filter(|b| !b.is_divider)
        .map(|b| b.words)
        .sum();
    Doc {
        blocks,
        elements: b.elements,
        title,
        words,
    }
}

struct Open {
    name: String,
    class: String,
    id: String,
    start: usize,
    elem: Option<usize>,
    owner: bool,
    child_blocks: bool,
    splits: usize,
    run_start: Option<usize>,
    run_end: usize,
    run_text: String,
    has_text: bool,
    plain_text: bool,
    plain_bold: bool,
    plain_underline: bool,
    centred: bool,
}

/// True when a start tag centres its content: a centre class or a text-align style.
fn centre_attr(attrs: &[(String, String)]) -> bool {
    let class = attr(attrs, "class").unwrap_or("");
    let style = attr(attrs, "style").unwrap_or("").to_ascii_lowercase();
    class
        .split_whitespace()
        .any(|c| c.to_ascii_lowercase().contains("center"))
        || (style.contains("text-align") && style.contains("center"))
}

fn centred_by(own: bool, ancestors: &[Ancestor]) -> bool {
    own || ancestors.iter().any(|a| {
        a.class
            .split_whitespace()
            .any(|c| c.to_ascii_lowercase().contains("center"))
    })
}

struct Builder<'a> {
    src: &'a str,
    stack: Vec<Open>,
    elements: Vec<Element>,
    blocks: Vec<Block>,
    italic_depth: usize,
    bold_depth: usize,
    underline_depth: usize,
    br_count: usize,
    /// Depth inside head, title, style or script. Their text is not body text.
    skip_depth: usize,
}

fn is_skipped_element(name: &str) -> bool {
    matches!(name, "head" | "title" | "style" | "script")
}

impl<'a> Builder<'a> {
    fn new(src: &'a str) -> Self {
        let root = Open {
            name: "body".into(),
            class: String::new(),
            id: String::new(),
            start: 0,
            elem: None,
            owner: true,
            child_blocks: false,
            splits: 0,
            run_start: None,
            run_end: 0,
            run_text: String::new(),
            has_text: false,
            plain_text: false,
            plain_bold: false,
            plain_underline: false,
            centred: false,
        };
        Builder {
            src,
            stack: vec![root],
            elements: Vec::new(),
            blocks: Vec::new(),
            italic_depth: 0,
            bold_depth: 0,
            underline_depth: 0,
            br_count: 0,
            skip_depth: 0,
        }
    }

    fn owner_index(&self) -> usize {
        self.stack.iter().rposition(|o| o.owner).unwrap_or(0)
    }

    fn start_tag(
        &mut self,
        name: &str,
        attrs: &[(String, String)],
        start: usize,
        end: usize,
        self_closing: bool,
    ) {
        if markup::is_void(name) {
            if name == "br" {
                self.br_count += 1;
                if self.br_count == 2 {
                    self.br_count = 0;
                    let o = self.owner_index();
                    self.split_run(o);
                }
            } else if name == "hr" {
                self.br_count = 0;
                let o = self.owner_index();
                self.split_run(o);
                self.stack[o].child_blocks = true;
                let ancestors = ancestors_upto(&self.stack, o);
                self.push_block(Block {
                    index: 0,
                    start,
                    end,
                    text: String::new(),
                    words: 0,
                    tag: "hr".into(),
                    class: attr(attrs, "class").unwrap_or("").into(),
                    id: attr(attrs, "id").unwrap_or("").into(),
                    ancestors,
                    is_divider: true,
                    is_heading: false,
                    is_run: false,
                    italic_only: false,
                    bold_only: false,
                    underline_only: false,
                    centred: false,
                });
            }
            return;
        }
        self.br_count = 0;
        if is_skipped_element(name) {
            self.skip_depth += 1;
        }
        let is_block = BLOCK_TAGS.contains(&name) || CONTAINER_TAGS.contains(&name);
        if is_block {
            self.implicit_closes(name, start);
            let o = self.owner_index();
            self.split_run(o);
            self.stack[o].child_blocks = true;
        }
        if name == "i" || name == "em" {
            self.italic_depth += 1;
        }
        if name == "b" || name == "strong" {
            self.bold_depth += 1;
        }
        if name == "u" {
            self.underline_depth += 1;
        }
        let parent = self.stack.last().and_then(|o| o.elem);
        let class = attr(attrs, "class").unwrap_or("").to_string();
        let id = attr(attrs, "id").unwrap_or("").to_string();
        let elem = self.elements.len();
        self.elements.push(Element {
            tag: name.to_string(),
            class: class.clone(),
            id: id.clone(),
            start,
            end,
            parent,
        });
        let owner = is_block;
        self.stack.push(Open {
            name: name.to_string(),
            class,
            id,
            start,
            elem: Some(elem),
            owner,
            child_blocks: false,
            splits: 0,
            run_start: None,
            run_end: 0,
            run_text: String::new(),
            has_text: false,
            plain_text: false,
            plain_bold: false,
            plain_underline: false,
            centred: centre_attr(attrs),
        });
        if !owner {
            let o = self.owner_index();
            self.touch_run(o, start, end);
        }
        if self_closing || markup::is_void(name) {
            self.close_to(self.stack.len() - 1, end, end);
        }
    }

    /// HTML closes the nearest open `p` at the start of any block, and the
    /// nearest open `li` at the start of another `li`.
    fn implicit_closes(&mut self, name: &str, start: usize) {
        let o = self.owner_index();
        if o == 0 {
            return;
        }
        let owner_name = self.stack[o].name.as_str();
        if owner_name == "p" || (name == "li" && owner_name == "li") {
            self.close_to(o, start, start);
        }
    }

    fn end_tag(&mut self, name: &str, start: usize, end: usize) {
        if is_skipped_element(name) {
            self.skip_depth = self.skip_depth.saturating_sub(1);
        }
        let Some(idx) = self
            .stack
            .iter()
            .rposition(|o| o.name == name && o.elem.is_some())
        else {
            return;
        };
        self.close_to(idx, start, end);
    }

    fn text(&mut self, start: usize, end: usize) {
        if self.skip_depth > 0 {
            return;
        }
        let raw = &self.src[start..end];
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        let lead = raw.len() - raw.trim_start().len();
        let trail = raw.trim_end().len();
        let (s, e) = (start + lead, start + trail);
        self.br_count = 0;
        let o = self.owner_index();
        self.touch_run(o, s, e);
        let italic = self.italic_depth > 0;
        let bold = self.bold_depth > 0;
        let underline = self.underline_depth > 0;
        let owner = &mut self.stack[o];
        owner.run_text.push(' ');
        owner.run_text.push_str(&self.src[s..e]);
        owner.has_text = true;
        if !italic {
            owner.plain_text = true;
        }
        if !bold {
            owner.plain_bold = true;
        }
        if !underline {
            owner.plain_underline = true;
        }
    }

    fn touch_run(&mut self, o: usize, start: usize, end: usize) {
        let owner = &mut self.stack[o];
        if owner.run_start.is_none() {
            owner.run_start = Some(start);
        }
        owner.run_end = owner.run_end.max(end);
    }

    /// Ends the current run of the owner at `o` and emits it as a block.
    fn split_run(&mut self, o: usize) {
        let ancestors = ancestors_upto(&self.stack, o);
        let open = &mut self.stack[o];
        let block = run_block(open, ancestors);
        if let Some(b) = block {
            self.push_block(b);
        }
        self.stack[o].splits += 1;
    }

    /// Closes the stack down to index `idx`. Entries above it close implicitly at `close_start`.
    fn close_to(&mut self, idx: usize, close_start: usize, close_end: usize) {
        while self.stack.len() > idx && self.stack.len() > 1 {
            let top = self.stack.len() - 1;
            let (cs, ce) = if top == idx {
                (close_start, close_end)
            } else {
                (close_start, close_start)
            };
            self.pop_one(cs, ce);
        }
    }

    fn pop_one(&mut self, close_start: usize, close_end: usize) {
        let mut open = self.stack.pop().expect("stack has root");
        if let Some(elem) = open.elem {
            self.elements[elem].end = close_end;
        }
        if open.name == "i" || open.name == "em" {
            self.italic_depth = self.italic_depth.saturating_sub(1);
        }
        if open.name == "b" || open.name == "strong" {
            self.bold_depth = self.bold_depth.saturating_sub(1);
        }
        if open.name == "u" {
            self.underline_depth = self.underline_depth.saturating_sub(1);
        }
        if open.owner {
            let ancestors = ancestors_upto(&self.stack, self.stack.len());
            let is_leaf =
                BLOCK_TAGS.contains(&open.name.as_str()) && !open.child_blocks && open.splits == 0;
            if is_leaf {
                let text = normalize_text(&open.run_text);
                if !text.is_empty() {
                    let centred = centred_by(open.centred, &ancestors);
                    let block = Block {
                        index: 0,
                        start: open.start,
                        end: close_end,
                        bold_only: open.has_text && !open.plain_bold,
                        underline_only: open.has_text && !open.plain_underline,
                        centred,
                        words: text.split_whitespace().count(),
                        is_divider: crate::blocks::is_divider_text(&text),
                        is_heading: is_heading_tag(&open.name),
                        is_run: false,
                        italic_only: open.has_text && !open.plain_text,
                        text,
                        tag: open.name.clone(),
                        class: open.class.clone(),
                        id: open.id.clone(),
                        ancestors,
                    };
                    self.push_block(block);
                }
            } else if let Some(b) = run_block(&mut open, ancestors) {
                self.push_block(b);
            }
        } else {
            // An inline element ended: its extent belongs to the enclosing run.
            let o = self.owner_index();
            self.touch_run(o, close_start, close_end);
        }
    }

    fn finish(&mut self, len: usize) {
        self.close_to(1, len, len);
        let ancestors = Vec::new();
        if let Some(b) = run_block(&mut self.stack[0], ancestors) {
            self.push_block(b);
        }
    }

    fn push_block(&mut self, b: Block) {
        self.blocks.push(b);
    }
}

fn ancestors_upto(stack: &[Open], upto: usize) -> Vec<Ancestor> {
    let end = upto.min(stack.len());
    if end <= 1 {
        return Vec::new();
    }
    stack[1..end]
        .iter()
        .map(|o| Ancestor {
            tag: o.name.clone(),
            class: o.class.clone(),
            id: o.id.clone(),
        })
        .collect()
}

fn is_heading_tag(name: &str) -> bool {
    matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
}

/// Takes the pending run of an open element and builds a block from it.
fn run_block(open: &mut Open, ancestors: Vec<Ancestor>) -> Option<Block> {
    let start = open.run_start.take();
    let end = mem::take(&mut open.run_end);
    let text_raw = mem::take(&mut open.run_text);
    let has_text = mem::take(&mut open.has_text);
    let plain = mem::take(&mut open.plain_text);
    let plain_bold = mem::take(&mut open.plain_bold);
    let plain_underline = mem::take(&mut open.plain_underline);
    let start = start?;
    let text = normalize_text(&text_raw);
    if !has_text || text.is_empty() {
        return None;
    }
    let centred = centred_by(open.centred, &ancestors);
    Some(Block {
        index: 0,
        start,
        end,
        bold_only: !plain_bold,
        underline_only: !plain_underline,
        centred,
        words: text.split_whitespace().count(),
        is_divider: is_divider_text(&text),
        is_heading: false,
        is_run: true,
        italic_only: !plain,
        text,
        tag: open.name.clone(),
        class: open.class.clone(),
        id: open.id.clone(),
        ancestors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(doc: &Doc) -> Vec<&str> {
        doc.blocks.iter().map(|b| b.text.as_str()).collect()
    }

    #[test]
    fn paragraphs_become_blocks_with_element_ranges() {
        let src = "<html><body><p>One</p>\n<p class=\"x\">Two &amp; more</p></body></html>";
        let doc = parse(src);
        assert_eq!(texts(&doc), vec!["One", "Two & more"]);
        assert_eq!(&src[doc.blocks[0].start..doc.blocks[0].end], "<p>One</p>");
        assert_eq!(doc.blocks[1].class, "x");
    }

    #[test]
    fn hr_and_divider_text_are_dividers() {
        let doc = parse("<p>Story</p><hr/><p>* * *</p><p>~~~~</p><p>Not a divider</p>");
        let dividers: Vec<bool> = doc.blocks.iter().map(|b| b.is_divider).collect();
        assert_eq!(dividers, vec![false, true, true, true, false]);
    }

    #[test]
    fn divider_forms_are_recognised() {
        for form in [
            "xXxXx",
            "~*~*~",
            "oOo",
            "*~*",
            "* * *",
            "-x-",
            "***",
            "\u{2500}\u{2500}\u{2500}",
        ] {
            assert!(is_divider_text(form), "not a divider: {form}");
        }
        assert!(!is_divider_text("ok"));
        assert!(!is_divider_text("x and o"));
    }

    #[test]
    fn double_br_splits_text_into_runs() {
        let src = "<div>Note one<br/><br/>Story line<br>more</div>";
        let doc = parse(src);
        assert_eq!(texts(&doc), vec!["Note one", "Story line more"]);
        assert_eq!(&src[doc.blocks[0].start..doc.blocks[0].end], "Note one");
        assert!(doc.blocks[0].is_run);
    }

    #[test]
    fn container_with_block_children_yields_children_only() {
        let doc = parse("<blockquote class=\"userstuff\"><p>a</p><p>b</p></blockquote>");
        assert_eq!(texts(&doc), vec!["a", "b"]);
        assert!(doc.blocks[0].in_class("userstuff"));
    }

    #[test]
    fn implicit_p_and_li_close() {
        let doc = parse("<ul><li>one<li>two</ul><p>three<p>four");
        assert_eq!(texts(&doc), vec!["one", "two", "three", "four"]);
    }

    #[test]
    fn italic_only_detected() {
        let doc = parse("<p><em>Dear diary,</em></p><p>plain <i>bit</i></p>");
        assert!(doc.blocks[0].italic_only);
        assert!(!doc.blocks[1].italic_only);
    }

    #[test]
    fn title_prefers_first_heading() {
        let doc = parse("<head><title>T</title></head><body><h2>Chapter 1</h2><p>x</p></body>");
        assert_eq!(doc.title.as_deref(), Some("Chapter 1"));
        let doc = parse("<head><title>Only</title></head><body><p>x</p></body>");
        assert_eq!(doc.title.as_deref(), Some("Only"));
    }

    #[test]
    fn head_text_is_not_body_text() {
        let doc = parse("<html><head><title>Only</title></head><body><p>x</p></body></html>");
        assert_eq!(texts(&doc), vec!["x"]);
        assert_eq!(doc.title.as_deref(), Some("Only"));
    }

    #[test]
    fn handles_unclosed_markup_without_panicking() {
        let doc = parse("<div><p>a<br><hr><p>b");
        // The hr is an empty divider block between the two paragraphs.
        assert_eq!(texts(&doc), vec!["a", "", "b"]);
        assert!(doc.blocks[1].is_divider);
    }
}
