//! Turns a piece of site markup into XHTML that an EPUB reader accepts. Only a fixed list
//! of tags and attributes survives. Unknown tags are unwrapped, so their text stays.
//! Tags that can run code or carry forms are dropped with what is inside them.

use scraper::{ElementRef, Node};
use std::collections::HashSet;

/// Tags written as they are.
const KEEP: &[&str] = &[
    "p",
    "em",
    "i",
    "strong",
    "b",
    "u",
    "s",
    "del",
    "ins",
    "sub",
    "sup",
    "small",
    "blockquote",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "td",
    "th",
    "caption",
    "colgroup",
    "col",
    "pre",
    "code",
    "div",
    "span",
    "q",
    "cite",
    "abbr",
    "a",
    "hr",
    "br",
];

/// Tags whose content is dropped with them.
const DROP: &[&str] = &[
    "script", "style", "iframe", "form", "input", "button", "noscript", "object", "embed", "svg",
    "textarea", "select", "option", "template", "head", "title", "meta", "link",
];

/// Tags written with no content.
const VOID: &[&str] = &["br", "hr", "col"];

/// Style properties that may stay.
const STYLE_PROPS: &[&str] = &["text-align", "font-style", "font-weight", "text-decoration"];

/// Serializes the children of `el`, sanitized. The element itself is not written.
pub fn inner(el: ElementRef<'_>) -> String {
    let mut w = Writer::default();
    for child in el.children() {
        w.node(child);
    }
    w.out
}

/// Serializes `el` itself, sanitized: its tag, its kept attributes and its content.
/// A tag that is not kept is unwrapped, so the result is the text of `el` only.
pub fn outer(el: ElementRef<'_>) -> String {
    let mut w = Writer::default();
    w.element(el);
    w.out
}

/// Escapes text for XHTML: `&`, `<` and `>`. Quotes are escaped too, for attributes.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

#[derive(Default)]
struct Writer {
    out: String,
    ids: HashSet<String>,
}

impl Writer {
    fn node(&mut self, node: ego_tree::NodeRef<'_, Node>) {
        match node.value() {
            Node::Text(t) => self.out.push_str(&escape(&t.text)),
            Node::Element(_) => {
                if let Some(el) = ElementRef::wrap(node) {
                    self.element(el);
                }
            }
            // Comments, doctypes and processing instructions are never written.
            _ => {}
        }
    }

    fn element(&mut self, el: ElementRef<'_>) {
        let name = el.value().name().to_ascii_lowercase();
        if DROP.contains(&name.as_str()) {
            return;
        }
        if name == "img" {
            // A picture is nothing, but its alt text stays in brackets.
            if let Some(alt) = el
                .value()
                .attr("alt")
                .map(str::trim)
                .filter(|a| !a.is_empty())
            {
                self.out.push_str(&format!("[{}]", escape(alt)));
            }
            return;
        }
        let tag = if name == "center" {
            "div"
        } else {
            name.as_str()
        };
        if !KEEP.contains(&tag) && tag != "div" {
            // Unknown tag: keep what is inside it.
            for child in el.children() {
                self.node(child);
            }
            return;
        }
        if tag == "a" && el.value().attr("href").is_none_or(|h| !safe_http(h)) {
            for child in el.children() {
                self.node(child);
            }
            return;
        }
        let attrs = self.attributes(el, tag, name == "center");
        if VOID.contains(&tag) {
            self.out.push_str(&format!("<{tag}{attrs}/>"));
            return;
        }
        self.out.push_str(&format!("<{tag}{attrs}>"));
        for child in el.children() {
            self.node(child);
        }
        self.out.push_str(&format!("</{tag}>"));
    }

    fn attributes(&mut self, el: ElementRef<'_>, tag: &str, centered: bool) -> String {
        let mut s = String::new();
        let v = el.value();
        if let Some(class) = v.attr("class") {
            let class = class.split_whitespace().collect::<Vec<_>>().join(" ");
            if !class.is_empty() {
                s.push_str(&format!(" class=\"{}\"", escape(&class)));
            }
        }
        if let Some(id) = v.attr("id").map(str::trim).filter(|i| !i.is_empty()) {
            if self.ids.insert(id.to_string()) {
                s.push_str(&format!(" id=\"{}\"", escape(id)));
            }
        }
        for name in ["align", "dir", "lang"] {
            if let Some(val) = v.attr(name).map(str::trim) {
                if !val.is_empty() && val.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                    s.push_str(&format!(" {name}=\"{val}\""));
                }
            }
        }
        let mut style: Vec<String> = Vec::new();
        if centered {
            style.push("text-align: center".into());
        }
        if let Some(raw) = v.attr("style") {
            for decl in raw.split(';') {
                let Some((prop, value)) = decl.split_once(':') else {
                    continue;
                };
                let prop = prop.trim().to_ascii_lowercase();
                let value = value.trim();
                if STYLE_PROPS.contains(&prop.as_str())
                    && !value.is_empty()
                    && value
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '%' | '.'))
                {
                    style.push(format!("{prop}: {value}"));
                }
            }
        }
        if !style.is_empty() {
            s.push_str(&format!(" style=\"{}\"", escape(&style.join("; "))));
        }
        if tag == "a" {
            if let Some(href) = v.attr("href") {
                s.push_str(&format!(" href=\"{}\"", escape(href.trim())));
            }
        }
        s
    }
}

/// True for an http or https link. Anything else (javascript:, data:, relative paths) is dropped.
fn safe_http(href: &str) -> bool {
    let h = href.trim().to_ascii_lowercase();
    h.starts_with("https://") || h.starts_with("http://")
}

/// Plain text of a markup fragment: every text node in order, with spaces tidied. Used to
/// compare the story text of a source page with the text of the result.
pub fn plain(el: ElementRef<'_>) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for t in el.text() {
        parts.push(t);
    }
    tidy(&parts.join(" "))
}

/// Collapses runs of white space to one space and trims both ends.
pub fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use scraper::Html;

    fn frag(html: &str) -> Html {
        Html::parse_fragment(html)
    }

    fn body_of(html: &str) -> String {
        let doc = frag(html);
        let root = doc.root_element();
        inner(root)
    }

    #[test]
    fn keeps_story_markup_and_drops_unsafe_parts() {
        let out = body_of(
            "<div id=\"x\" onclick=\"bad()\" class=\"a  b\"><p style=\"color: red; text-align: center\">Hello <em>there</em></p>\
             <script>alert(1)</script><style>p{}</style><iframe src=\"x\"></iframe><form><input/>inside</form>\
             <!-- a comment --><blockquote>quoted</blockquote></div>",
        );
        assert!(out.contains("<div class=\"a b\" id=\"x\">"), "{out}");
        assert!(
            out.contains("<p style=\"text-align: center\">Hello <em>there</em></p>"),
            "{out}"
        );
        assert!(!out.contains("alert"), "{out}");
        assert!(!out.contains("inside"), "{out}");
        assert!(!out.contains("onclick"), "{out}");
        assert!(!out.contains("comment"), "{out}");
        assert!(out.contains("<blockquote>quoted</blockquote>"), "{out}");
    }

    #[test]
    fn unknown_tags_are_unwrapped_and_their_text_kept() {
        let out = body_of("<font color=\"red\">Kept <marquee>words</marquee></font>");
        assert_eq!(out, "Kept words");
    }

    #[test]
    fn links_only_when_http_or_https() {
        let out = body_of("<a href=\"https://example.org/x?a=1&amp;b=2\">ok</a> <a href=\"javascript:bad()\">no</a> <a href=\"/users/x\">rel</a>");
        assert!(
            out.contains("<a href=\"https://example.org/x?a=1&amp;b=2\">ok</a>"),
            "{out}"
        );
        assert!(out.ends_with(" no rel"), "{out}");
        assert!(!out.contains("javascript"), "{out}");
        assert!(!out.contains("/users/x"), "{out}");
    }

    #[test]
    fn images_become_their_alt_text_in_brackets() {
        let out =
            body_of("<p>Look <img src=\"a.png\" alt=\"a map\"/> here <img src=\"b.png\"/></p>");
        assert_eq!(out, "<p>Look [a map] here </p>");
    }

    #[test]
    fn ids_are_unique_and_center_becomes_a_div() {
        let out = body_of("<p id=\"one\">a</p><p id=\"one\">b</p><center>c</center>");
        assert_eq!(
            out,
            "<p id=\"one\">a</p><p>b</p><div style=\"text-align: center\">c</div>"
        );
    }

    #[test]
    fn output_is_well_formed_xml() {
        let out = body_of(
            "<p>a &amp; b &lt; c</p><br><hr><table><tr><td>x</td></tr></table><pre>code</pre>",
        );
        let wrapped = format!("<root xmlns=\"http://www.w3.org/1999/xhtml\">{out}</root>");
        assert!(archive_core::write::well_formed(&wrapped), "{wrapped}");
        assert!(out.contains("a &amp; b &lt; c"), "{out}");
        assert!(out.contains("<br/>"), "{out}");
    }

    #[test]
    fn text_survives_sanitizing() {
        let html = "<div><p>One <i>two</i> three.</p><div class=\"notes\"><blockquote>Note</blockquote></div><iframe>x</iframe><p>Four</p></div>";
        let doc = frag(html);
        let src = doc.root_element().child_elements().next().unwrap();
        let kept = frag(&outer(src));
        let kept_root = kept.root_element();
        assert_eq!(plain(src), "One two three. Note x Four");
        assert_eq!(plain(kept_root), "One two three. Note Four");
    }
}

#[cfg(test)]
mod spaces_between_words {
    use scraper::{Html, Selector};

    /// Words the site keeps apart must stay apart, whatever keeps them apart.
    #[test]
    fn no_two_words_are_glued() {
        for gap in [
            " ",
            "\n",
            "&nbsp;",
            "\t",
            "<br>",
            "<br/>\n",
            "<span> </span>",
            "<em> </em>",
            "</em> <em>",
            "<b>&nbsp;</b>",
            "&#8201;",
            "<!-- x --> ",
            "<font> </font>",
        ] {
            let html =
                Html::parse_fragment(&format!("<div><p>a <em>boat{gap}near</em> it</p></div>"));
            let root = html
                .select(&Selector::parse("div").unwrap())
                .next()
                .unwrap();
            let out = super::inner(root);
            let text = Html::parse_fragment(&out.replace("<br/>", " "))
                .root_element()
                .text()
                .collect::<String>();
            assert!(!text.contains("boatnear"), "glued by {gap:?}: {out}");
        }
    }
}
