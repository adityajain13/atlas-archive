//! The details page written at the start of every EPUB. It holds the facts the library
//! reads (WebToEpub's layout: the source link, the summary and a list of `dt`/`dd` pairs),
//! so the library's own reader fills in fandoms, pairing, characters, tags, status and
//! chapters. The library drops the page from the clean copy.

use crate::story::{Facts, Fic};
use crate::xhtml::escape;

/// The rows of the facts list, in the order they are written: (class, label, values).
fn rows(f: &Facts) -> Vec<(&'static str, &'static str, Vec<String>)> {
    let one = |v: &Option<String>| v.iter().cloned().collect::<Vec<_>>();
    vec![
        ("rating", "Rating:", one(&f.rating)),
        ("warning", "Warnings:", f.warnings.clone()),
        ("category", "Categories:", f.categories.clone()),
        ("fandom", "Fandoms:", f.fandoms.clone()),
        ("relationship", "Relationships:", f.relationships.clone()),
        ("character", "Characters:", f.characters.clone()),
        ("freeform", "Tags:", f.freeform.clone()),
        ("language", "Language:", one(&f.language)),
        ("published", "Published:", one(&f.published)),
        ("updated", "Updated:", one(&f.updated)),
        ("status", "Status:", one(&f.status)),
        ("words", "Words:", one(&f.words)),
        ("chapters", "Chapters:", one(&f.chapters)),
    ]
}

/// The details page for `fic`, as XHTML.
pub fn page(fic: &Fic) -> String {
    let mut body = String::new();
    body.push_str(&format!(
        "<p><a class=\"webToEpub-table-of-content-url\" href=\"{0}\">{0}</a></p>",
        escape(&fic.source_url)
    ));
    if let Some(summary) = fic.summary.as_deref().filter(|s| !s.trim().is_empty()) {
        body.push_str("<div class=\"summary module\">");
        for para in summary.split("\n\n").filter(|p| !p.trim().is_empty()) {
            body.push_str(&format!("<p>{}</p>", escape(para.trim())));
        }
        body.push_str("</div>");
    }
    body.push_str("<dl class=\"work meta group\">");
    for (class, label, values) in rows(&fic.facts) {
        if values.is_empty() {
            continue;
        }
        body.push_str(&format!("<dt class=\"{class}\">{label}</dt><dd>"));
        // List values are links, one per value, which is how the library splits them.
        // Single facts are plain text.
        let is_list = matches!(
            class,
            "warning" | "category" | "fandom" | "relationship" | "character" | "freeform"
        );
        if is_list {
            for v in &values {
                body.push_str(&format!("<a class=\"tag\">{}</a> ", escape(v)));
            }
        } else {
            body.push_str(&escape(&values[0]));
        }
        body.push_str("</dd>");
    }
    if !fic.facts.series.is_empty() {
        body.push_str("<dt class=\"series\">Series:</dt><dd>");
        for s in &fic.facts.series {
            body.push_str(&format!(
                "Part {} of <a href=\"https://archiveofourown.org/series/{}\">{}</a> ",
                s.part,
                s.number.as_deref().unwrap_or_default(),
                escape(&s.name)
            ));
        }
        body.push_str("</dd>");
    }
    body.push_str("</dl>");
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"en\"><head><meta charset=\"utf-8\"/><title>About this book</title></head><body><h1>About this book</h1>{body}</body></html>"
    )
}
