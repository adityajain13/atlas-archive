//! Cleans one chapter's XHTML into the safe HTML the reader shows, and numbers its
//! blocks. The numbers (`data-b`) and the block texts come from the same tree, so a
//! block found by number is the block the reader shows.

use ego_tree::NodeRef;
use regex::{Captures, Regex};
use scraper::{Html, Node as DomNode};
use std::borrow::Cow;
use std::sync::OnceLock;

/// Elements that carry their own block numbers.
pub const LEAF_TAGS: &[&str] = &[
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "li",
    "blockquote",
    "pre",
    "dt",
    "dd",
    "td",
    "th",
    "figure",
    "hr",
    "div",
];
/// Elements that hold blocks but are not numbered themselves.
const CONTAINER_TAGS: &[&str] = &["ul", "ol", "dl", "table", "thead", "tbody", "tr"];
const INLINE_TAGS: &[&str] = &[
    "em", "i", "strong", "b", "u", "s", "strike", "del", "ins", "sub", "sup", "small", "span", "a",
    "q", "cite", "abbr", "code",
];
/// Dropped with everything inside.
const DROP: &[&str] = &[
    "script", "style", "head", "title", "link", "meta", "iframe", "object", "embed", "form",
    "input", "button", "svg", "math", "audio", "video",
];
/// Elements the reader keeps. `center` is turned into a div with a class.
const ALLOWED: &[&str] = &[
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
    "pre",
    "code",
    "table",
    "thead",
    "tbody",
    "tr",
    "td",
    "th",
    "figure",
    "figcaption",
    "hr",
    "br",
    "em",
    "i",
    "strong",
    "b",
    "u",
    "s",
    "strike",
    "del",
    "ins",
    "sub",
    "sup",
    "small",
    "span",
    "a",
    "q",
    "cite",
    "abbr",
    "img",
    "div",
];
/// Elements written without a closing tag.
const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr", "param",
];

/// Output of one chapter: the HTML, and the text of each numbered block in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanChapter {
    pub html: String,
    pub blocks: Vec<String>,
}

/// Cleans a chapter. `load_image` gets the raw `src` of an image and returns a data URL
/// for it, or `None` to drop the image (its alt text is kept).
pub fn clean_chapter(xhtml: &str, load_image: &dyn Fn(&str) -> Option<String>) -> CleanChapter {
    let closed = close_self_closing(xhtml);
    let doc = Html::parse_document(&closed);
    let mut kids = Vec::new();
    convert(doc.tree.root(), load_image, &mut kids);
    let kids = fix_nesting(kids);
    let kids = split_brs(kids);
    let kids = prune(kids);
    let mut kids = wrap(kids, None);
    collapse_leaves(&mut kids);
    let mut blocks = Vec::new();
    number(&mut kids, &mut blocks);
    let mut html = String::new();
    write_nodes(&kids, &mut html);
    CleanChapter { html, blocks }
}

#[derive(Debug, Clone)]
enum Node {
    Text(String),
    El(Elem),
}

#[derive(Debug, Clone)]
struct Elem {
    tag: &'static str,
    class: Vec<&'static str>,
    attrs: Vec<(&'static str, String)>,
    kids: Vec<Node>,
    num: Option<usize>,
}

impl Elem {
    fn new(tag: &'static str, kids: Vec<Node>) -> Elem {
        Elem {
            tag,
            class: Vec::new(),
            attrs: Vec::new(),
            kids,
            num: None,
        }
    }
}

/// XHTML writes `<p/>` for an empty paragraph. An HTML parser would read the tag as open
/// and nest everything after it, so such tags are written out in full first.
fn close_self_closing(src: &str) -> Cow<'_, str> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"<([A-Za-z][A-Za-z0-9:_-]*)([^<>]*?)\s*/>").expect("pattern is valid")
    });
    re.replace_all(src, |caps: &Captures| {
        let name = &caps[1];
        if VOID_TAGS.contains(&name.to_ascii_lowercase().as_str()) {
            caps[0].to_string()
        } else {
            format!("<{name}{}></{name}>", &caps[2])
        }
    })
}

fn static_tag(name: &str) -> Option<&'static str> {
    ALLOWED.iter().copied().find(|t| *t == name)
}

fn is_web_link(href: &str) -> bool {
    let l = href.trim().to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}

/// Turns the parsed document into the sanitized tree. Unknown elements are unwrapped.
fn convert(node: NodeRef<'_, DomNode>, load: &dyn Fn(&str) -> Option<String>, out: &mut Vec<Node>) {
    match node.value() {
        DomNode::Text(t) => {
            let s: &str = t;
            out.push(Node::Text(s.to_string()));
        }
        DomNode::Element(el) => convert_element(node, el, load, out),
        DomNode::Document | DomNode::Fragment => {
            for c in node.children() {
                convert(c, load, out);
            }
        }
        _ => {}
    }
}

fn convert_element(
    node: NodeRef<'_, DomNode>,
    el: &scraper::node::Element,
    load: &dyn Fn(&str) -> Option<String>,
    out: &mut Vec<Node>,
) {
    let name = el.name().to_ascii_lowercase();
    if DROP.contains(&name.as_str()) {
        return;
    }
    if name == "img" {
        let alt = el
            .attr("alt")
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        match el.attr("src").and_then(load) {
            Some(url) => {
                let mut img = Elem::new("img", Vec::new());
                img.attrs.push(("src", url));
                img.attrs.push(("alt", alt));
                out.push(Node::El(img));
            }
            None => {
                if !alt.is_empty() {
                    out.push(Node::El(Elem::new("p", vec![Node::Text(alt)])));
                }
            }
        }
        return;
    }

    let mut tag: &'static str;
    let mut extra_class: Option<&'static str> = None;
    if name == "center" {
        tag = "div";
        extra_class = Some("center");
    } else {
        match static_tag(&name) {
            Some(t) => tag = t,
            None => {
                for c in node.children() {
                    convert(c, load, out);
                }
                return;
            }
        }
    }

    let mut attrs: Vec<(&'static str, String)> = Vec::new();
    if tag == "a" {
        match el.attr("href").filter(|h| is_web_link(h)) {
            Some(h) => attrs.push(("href", h.trim().to_string())),
            None => tag = "span",
        }
    }
    if matches!(tag, "td" | "th") {
        for key in ["colspan", "rowspan"] {
            let n = el
                .attr(key)
                .and_then(|v| v.trim().parse::<u32>().ok())
                .filter(|n| (1..=1000).contains(n));
            if let Some(n) = n {
                attrs.push((key, n.to_string()));
            }
        }
    }

    let mut class = facts(el);
    if let Some(c) = extra_class {
        if !class.contains(&c) {
            class.insert(0, c);
        }
    }
    let mut kids = Vec::new();
    for c in node.children() {
        convert(c, load, &mut kids);
    }
    out.push(Node::El(Elem {
        tag,
        class,
        attrs,
        kids,
        num: None,
    }));
}

/// The few facts an element's styling holds, as classes the reader's CSS knows:
/// centred, right, italic, bold, underline and strike.
fn facts(el: &scraper::node::Element) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let align = el.attr("align").unwrap_or("").trim().to_ascii_lowercase();
    if align == "center" {
        out.push("center");
    } else if align == "right" {
        out.push("right");
    }
    let style: String = el
        .attr("style")
        .unwrap_or("")
        .to_ascii_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if style.contains("text-align:center") && !out.contains(&"center") {
        out.push("center");
    }
    if style.contains("text-align:right") && !out.contains(&"right") {
        out.push("right");
    }
    if style.contains("font-style:italic") || style.contains("font-style:oblique") {
        out.push("i");
    }
    let bold = [
        "font-weight:bold",
        "font-weight:600",
        "font-weight:700",
        "font-weight:800",
        "font-weight:900",
    ];
    if bold.iter().any(|b| style.contains(b)) {
        out.push("b");
    }
    if style.contains("text-decoration:underline")
        || style.contains("text-decoration-line:underline")
    {
        out.push("u");
    }
    if style.contains("line-through") {
        out.push("s");
    }
    out
}

fn is_tag(n: &Node, list: &[&str]) -> bool {
    matches!(n, Node::El(e) if list.contains(&e.tag))
}

fn is_blockish(n: &Node) -> bool {
    is_tag(n, LEAF_TAGS) || is_tag(n, CONTAINER_TAGS)
}

fn is_br(n: &Node) -> bool {
    is_tag(n, &["br"])
}

fn is_blank(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{FEFF}')
}

fn is_ws_text(n: &Node) -> bool {
    matches!(n, Node::Text(t) if t.chars().all(is_blank))
}

/// Whether a node shows anything: text that is not blank, a picture or a rule.
fn is_content(n: &Node) -> bool {
    match n {
        Node::Text(t) => t.chars().any(|c| !is_blank(c)),
        Node::El(e) => matches!(e.tag, "img" | "hr") || e.kids.iter().any(is_content),
    }
}

/// A heading or paragraph cannot hold blocks, and an inline element that holds blocks
/// is not a place for text. Their children move up one level.
fn fix_nesting(kids: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::with_capacity(kids.len());
    for node in kids {
        match node {
            Node::El(mut e) => {
                e.kids = fix_nesting(e.kids);
                let holds_blocks = e.kids.iter().any(is_blockish);
                let unwrap = holds_blocks
                    && (matches!(e.tag, "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "pre")
                        || INLINE_TAGS.contains(&e.tag));
                if unwrap {
                    out.extend(e.kids);
                } else {
                    out.push(Node::El(e));
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// A `<br><br>` inside a div or paragraph that holds no blocks separates paragraphs. A
/// single `<br>` is a line break and stays.
fn split_brs(kids: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::with_capacity(kids.len());
    for node in kids {
        match node {
            Node::El(mut e) => {
                e.kids = split_brs(e.kids);
                let plain = !e.kids.iter().any(is_blockish);
                if matches!(e.tag, "div" | "p") && plain && has_double_br(&e.kids) {
                    for group in split_groups(std::mem::take(&mut e.kids)) {
                        let mut p = Elem::new("p", group);
                        p.class = e.class.clone();
                        out.push(Node::El(p));
                    }
                } else {
                    out.push(Node::El(e));
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn has_double_br(kids: &[Node]) -> bool {
    let mut run = 0;
    for k in kids {
        if is_br(k) {
            run += 1;
            if run >= 2 {
                return true;
            }
        } else if !is_ws_text(k) {
            run = 0;
        }
    }
    false
}

fn split_groups(kids: Vec<Node>) -> Vec<Vec<Node>> {
    let mut groups: Vec<Vec<Node>> = vec![Vec::new()];
    let mut brs = 0;
    let mut first_br: Option<Node> = None;
    for kid in kids {
        if is_br(&kid) {
            brs += 1;
            if first_br.is_none() {
                first_br = Some(kid);
            }
            continue;
        }
        if brs > 0 && is_ws_text(&kid) {
            continue;
        }
        if brs >= 2 {
            groups.push(Vec::new());
        } else if brs == 1 {
            if let (Some(b), Some(last)) = (first_br.take(), groups.last_mut()) {
                last.push(b);
            }
        }
        brs = 0;
        first_br = None;
        if let Some(last) = groups.last_mut() {
            last.push(kid);
        }
    }
    groups
        .into_iter()
        .filter(|g| g.iter().any(is_content))
        .collect()
}

/// Drops empty elements. Text stays, so spaces between inline pieces survive; the
/// block level decides what is empty.
fn prune(kids: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::with_capacity(kids.len());
    for node in kids {
        match node {
            Node::Text(t) => out.push(Node::Text(t)),
            Node::El(mut e) => {
                e.kids = prune(e.kids);
                let keep = matches!(e.tag, "img" | "hr" | "br")
                    || e.kids.iter().any(is_content)
                    || (INLINE_TAGS.contains(&e.tag)
                        && e.kids.iter().any(|k| matches!(k, Node::Text(_))));
                if keep {
                    out.push(Node::El(e));
                }
            }
        }
    }
    out
}

/// Loose text and inline pieces beside blocks are put in paragraphs. The top level and
/// the containers always do this, so no text is left out of the numbering.
fn wrap(kids: Vec<Node>, parent: Option<&str>) -> Vec<Node> {
    let kids: Vec<Node> = kids
        .into_iter()
        .map(|n| match n {
            Node::El(mut e) => {
                let tag = e.tag;
                e.kids = wrap(std::mem::take(&mut e.kids), Some(tag));
                Node::El(e)
            }
            other => other,
        })
        .collect();
    let here = match parent {
        None => true,
        Some(t) => {
            CONTAINER_TAGS.contains(&t) || (LEAF_TAGS.contains(&t) && kids.iter().any(is_blockish))
        }
    };
    if here {
        wrap_runs(kids)
    } else {
        kids
    }
}

fn wrap_runs(kids: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::new();
    let mut run: Vec<Node> = Vec::new();
    for n in kids {
        if is_blockish(&n) {
            flush_run(&mut run, &mut out);
            out.push(n);
        } else {
            run.push(n);
        }
    }
    flush_run(&mut run, &mut out);
    out
}

fn flush_run(run: &mut Vec<Node>, out: &mut Vec<Node>) {
    let mut items = std::mem::take(run);
    while items.first().is_some_and(|n| is_br(n) || is_ws_text(n)) {
        items.remove(0);
    }
    while items.last().is_some_and(|n| is_br(n) || is_ws_text(n)) {
        items.pop();
    }
    if items.iter().any(is_content) {
        out.push(Node::El(Elem::new("p", items)));
    }
}

fn has_leaf_inside(kids: &[Node]) -> bool {
    kids.iter().any(|k| match k {
        Node::El(e) => LEAF_TAGS.contains(&e.tag) || has_leaf_inside(&e.kids),
        Node::Text(_) => false,
    })
}

fn collect_texts<'a>(kids: &'a mut [Node], out: &mut Vec<&'a mut String>) {
    for k in kids.iter_mut() {
        match k {
            Node::Text(s) => out.push(s),
            Node::El(e) => collect_texts(&mut e.kids, out),
        }
    }
}

/// Collapses spaces inside each block that is not preformatted, so the text the reader
/// shows and the text counted for spots are the same.
fn collapse_leaves(kids: &mut [Node]) {
    for k in kids.iter_mut() {
        if let Node::El(e) = k {
            if LEAF_TAGS.contains(&e.tag) && !has_leaf_inside(&e.kids) {
                if e.tag != "pre" {
                    collapse_block(&mut e.kids);
                }
            } else {
                collapse_leaves(&mut e.kids);
            }
        }
    }
}

fn collapse_block(kids: &mut [Node]) {
    let mut texts = Vec::new();
    collect_texts(kids, &mut texts);
    let mut prev_space = true;
    for t in texts.iter_mut() {
        let mut out = String::with_capacity(t.len());
        for c in t.chars() {
            if c.is_whitespace() {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
            } else {
                out.push(c);
                prev_space = false;
            }
        }
        **t = out;
    }
    if let Some(last) = texts.iter_mut().rev().find(|t| !t.is_empty()) {
        if last.ends_with(' ') {
            last.pop();
        }
    }
}

fn text_of(kids: &[Node], out: &mut String) {
    for k in kids {
        match k {
            Node::Text(s) => out.push_str(s),
            Node::El(e) => text_of(&e.kids, out),
        }
    }
}

fn number(kids: &mut [Node], blocks: &mut Vec<String>) {
    for k in kids.iter_mut() {
        if let Node::El(e) = k {
            if LEAF_TAGS.contains(&e.tag) && !has_leaf_inside(&e.kids) {
                e.num = Some(blocks.len());
                let mut s = String::new();
                text_of(&e.kids, &mut s);
                blocks.push(s);
            } else {
                number(&mut e.kids, blocks);
            }
        }
    }
}

fn push_escaped(out: &mut String, s: &str, quote: bool) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if quote => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

fn write_nodes(kids: &[Node], out: &mut String) {
    for k in kids {
        match k {
            Node::Text(t) => push_escaped(out, t, false),
            Node::El(e) => write_elem(e, out),
        }
    }
}

fn write_elem(e: &Elem, out: &mut String) {
    out.push('<');
    out.push_str(e.tag);
    if !e.class.is_empty() {
        out.push_str(" class=\"");
        out.push_str(&e.class.join(" "));
        out.push('"');
    }
    for (k, v) in &e.attrs {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        push_escaped(out, v, true);
        out.push('"');
    }
    if let Some(n) = e.num {
        out.push_str(&format!(" data-b=\"{n}\""));
    }
    out.push('>');
    if VOID_TAGS.contains(&e.tag) {
        return;
    }
    write_nodes(&e.kids, out);
    out.push_str("</");
    out.push_str(e.tag);
    out.push('>');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(src: &str) -> CleanChapter {
        clean_chapter(src, &|_| None)
    }

    fn no_images(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn plain_paragraphs_are_numbered_in_order() {
        let c = clean("<html><body><p>One.</p><p>Two.</p><p>Three.</p></body></html>");
        assert_eq!(c.blocks, vec!["One.", "Two.", "Three."]);
        assert!(c.html.contains("<p data-b=\"0\">One.</p>"));
        assert!(c.html.contains("<p data-b=\"2\">Three.</p>"));
    }

    #[test]
    fn nested_blockquote_numbers_only_the_paragraphs() {
        let c = clean("<blockquote><p>Quoted one.</p><blockquote><p>Deeper.</p></blockquote></blockquote><p>After.</p>");
        assert_eq!(c.blocks, vec!["Quoted one.", "Deeper.", "After."]);
        assert!(!c.html.contains("<blockquote data-b"));
    }

    #[test]
    fn loose_text_beside_paragraphs_gets_its_own_paragraph() {
        let c = clean("<div>Loose words<p>A paragraph.</p>more loose</div>");
        assert_eq!(c.blocks, vec!["Loose words", "A paragraph.", "more loose"]);
        assert!(c.html.contains("<p data-b=\"0\">Loose words</p>"));
    }

    #[test]
    fn top_level_text_with_no_blocks_is_still_a_block() {
        let c = clean("Just a line of text with <em>emphasis</em>.");
        assert_eq!(c.blocks, vec!["Just a line of text with emphasis."]);
        assert!(c.html.contains("<em>emphasis</em>"));
    }

    #[test]
    fn double_br_splits_a_div_into_paragraphs_and_single_br_stays() {
        let c = clean("<div>First line<br/>still first<br/><br/>Second one.<br><br>Third.</div>");
        // A line break adds no characters to the text, the same as the page's text content.
        assert_eq!(
            c.blocks,
            vec!["First linestill first", "Second one.", "Third."]
        );
        assert!(c.html.contains("First line<br>still first"));
    }

    #[test]
    fn empty_and_nbsp_only_paragraphs_are_dropped() {
        let c = clean("<p></p><p>&nbsp;</p><p> \u{a0} </p><p>Kept.</p><p><br/></p>");
        assert_eq!(c.blocks, vec!["Kept."]);
        assert_eq!(c.html, "<p data-b=\"0\">Kept.</p>");
    }

    #[test]
    fn scene_breaks_are_kept_as_blocks() {
        let c = clean("<p>Before.</p><p>***</p><hr/><p>After.</p>");
        assert_eq!(c.blocks, vec!["Before.", "***", "", "After."]);
        assert!(c.html.contains("<hr data-b=\"2\">"));
    }

    #[test]
    fn scripts_and_forms_go_with_their_content() {
        let c = clean("<p>Safe.</p><script>alert(1)</script><style>p{}</style><form><input><button>Go</button></form><iframe>x</iframe><svg><text>t</text></svg>");
        assert_eq!(c.blocks, vec!["Safe."]);
        assert!(!c.html.contains("script"));
        assert!(!c.html.contains("alert"));
    }

    #[test]
    fn attributes_are_dropped_except_the_allowed_ones() {
        let c = clean(
            r#"<p class="x" id="y" onclick="z()" style="font-size:9px">Text</p><a href="javascript:bad()">link</a><a href="https://example.test/a?b=1&amp;c=2">web</a>"#,
        );
        assert!(c.html.contains("<p data-b=\"0\">Text</p>"));
        assert!(c.html.contains("<span>link</span>"));
        assert!(c
            .html
            .contains("<a href=\"https://example.test/a?b=1&amp;c=2\">web</a>"));
    }

    #[test]
    fn styling_becomes_classes() {
        let c = clean(
            r#"<p align="center">Middle</p><p style="text-align: right">Right</p><p><span style="font-style: italic">slant</span> <span style="font-weight:bold">heavy</span></p><center>Old centre</center>"#,
        );
        assert!(c
            .html
            .contains("<p class=\"center\" data-b=\"0\">Middle</p>"));
        assert!(c.html.contains("<p class=\"right\" data-b=\"1\">Right</p>"));
        assert!(c.html.contains("<span class=\"i\">slant</span>"));
        assert!(c.html.contains("<span class=\"b\">heavy</span>"));
        assert!(c
            .html
            .contains("<div class=\"center\" data-b=\"3\">Old centre</div>"));
    }

    #[test]
    fn unknown_tags_are_unwrapped_and_text_escaped() {
        let c = clean(
            "<p><font color=red>a &lt;b&gt; &amp; c</font></p><section><p>In section</p></section>",
        );
        assert_eq!(c.blocks, vec!["a <b> & c", "In section"]);
        assert!(c.html.contains("a &lt;b&gt; &amp; c"));
    }

    #[test]
    fn self_closing_paragraphs_do_not_swallow_what_follows() {
        let c = clean("<p/><p>After an empty one.</p>");
        assert_eq!(c.blocks, vec!["After an empty one."]);
    }

    #[test]
    fn whitespace_collapses_across_inline_pieces() {
        let c = clean("<p>  one   <em> two </em>\n three  </p>");
        assert_eq!(c.blocks, vec!["one two three"]);
    }

    #[test]
    fn preformatted_text_keeps_its_spaces() {
        let c = clean("<pre>a   b\n  c</pre>");
        assert_eq!(c.blocks, vec!["a   b\n  c"]);
    }

    #[test]
    fn images_become_data_urls_or_their_alt_text() {
        let loader =
            |src: &str| (src == "pic.png").then(|| "data:image/png;base64,AAAA".to_string());
        let c = clean_chapter(
            r#"<p><img src="pic.png" alt="A boat"/></p><p><img src="missing.svg" alt="Missing bit"/></p><p><img src="gone.png"/></p>"#,
            &loader,
        );
        assert!(c
            .html
            .contains(r#"<img src="data:image/png;base64,AAAA" alt="A boat">"#));
        assert!(c.html.contains("<p data-b=\"1\">Missing bit</p>"));
        assert_eq!(c.blocks, vec!["", "Missing bit"]);
        assert_eq!(
            clean_chapter("<p>x</p>", &no_images).html,
            "<p data-b=\"0\">x</p>"
        );
    }

    #[test]
    fn table_cells_are_blocks_and_spans_are_kept() {
        let c = clean(r#"<table><tr><td colspan="2" onclick="x">A</td><td>B</td></tr></table>"#);
        assert_eq!(c.blocks, vec!["A", "B"]);
        assert!(c.html.contains(r#"<td colspan="2" data-b="0">A</td>"#));
    }

    #[test]
    fn list_items_are_blocks_and_nested_lists_are_not() {
        let c = clean("<ul><li>One<ul><li>Inner</li></ul></li><li>Two</li></ul>");
        assert_eq!(c.blocks, vec!["One", "Inner", "Two"]);
    }

    #[test]
    fn numbers_are_dense_after_dropped_blocks() {
        let c = clean("<p>1</p><p> </p><p>2</p><p>&nbsp;</p><p>3</p>");
        assert_eq!(c.blocks, vec!["1", "2", "3"]);
        assert!(c.html.contains("data-b=\"2\">3</p>"));
    }

    #[test]
    fn unicode_text_passes_through() {
        let c = clean("<p>Café, “quotes” 日本語</p>");
        assert_eq!(c.blocks, vec!["Café, “quotes” 日本語"]);
    }
}
