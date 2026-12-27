//! The PDF's outline (bookmarks), in reading order. Only the page and the height of each
//! destination are kept.

use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::HashMap;

/// Deepest nesting of outline items followed.
const MAX_DEPTH: usize = 8;
/// Most outline items read in total.
const MAX_ITEMS: usize = 5000;

#[derive(Debug, Clone, PartialEq)]
pub struct OutlineEntry {
    pub title: String,
    /// Page index, from 0.
    pub page: usize,
    /// Height of the destination on the page, when the destination gives one.
    pub y: Option<f64>,
}

/// Reads the outline. A broken or missing outline gives an empty list.
pub fn read(doc: &Document) -> Vec<OutlineEntry> {
    let pages: HashMap<ObjectId, usize> = doc
        .get_pages()
        .into_iter()
        .map(|(n, id)| (id, n.saturating_sub(1) as usize))
        .collect();
    let mut out = Vec::new();
    let Ok(catalog) = doc.catalog() else {
        return out;
    };
    let Some(outlines) = catalog.get(b"Outlines").ok().and_then(|o| dict(doc, o)) else {
        return out;
    };
    if let Some(first) = outlines
        .get(b"First")
        .ok()
        .and_then(|o| o.as_reference().ok())
    {
        walk(doc, Some(first), &pages, &mut out, 0);
    }
    out
}

fn walk(
    doc: &Document,
    mut cur: Option<ObjectId>,
    pages: &HashMap<ObjectId, usize>,
    out: &mut Vec<OutlineEntry>,
    depth: usize,
) {
    while let Some(id) = cur {
        if out.len() >= MAX_ITEMS {
            return;
        }
        let Ok(item) = doc.get_dictionary(id) else {
            return;
        };
        let title = item
            .get(b"Title")
            .ok()
            .and_then(|o| o.as_str().ok())
            .map(|s| crate::decode_pdf_string(s).trim().to_string())
            .unwrap_or_default();
        if let Some((page, y)) = destination(doc, item, pages) {
            if !title.is_empty() {
                out.push(OutlineEntry { title, page, y });
            }
        }
        if depth < MAX_DEPTH {
            if let Some(child) = item.get(b"First").ok().and_then(|o| o.as_reference().ok()) {
                walk(doc, Some(child), pages, out, depth + 1);
            }
        }
        cur = item.get(b"Next").ok().and_then(|o| o.as_reference().ok());
    }
}

/// The page and height of an item's destination, from /Dest or a GoTo action's /D.
fn destination(
    doc: &Document,
    item: &Dictionary,
    pages: &HashMap<ObjectId, usize>,
) -> Option<(usize, Option<f64>)> {
    let target = match item.get(b"Dest").ok() {
        Some(d) => deref(doc, d)?.clone(),
        None => {
            let action = dict(doc, item.get(b"A").ok()?)?;
            deref(doc, action.get(b"D").ok()?)?.clone()
        }
    };
    let arr = target.as_array().ok()?;
    let page_ref = arr.first()?.as_reference().ok()?;
    let page = *pages.get(&page_ref)?;
    let y = match (arr.get(1).and_then(|o| o.as_name().ok()), arr.get(3)) {
        (Some(b"XYZ"), Some(o)) => o.as_float_f64().ok(),
        _ => None,
    };
    Some((page, y))
}

fn deref<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    match o {
        Object::Reference(id) => doc.get_object(*id).ok(),
        other => Some(other),
    }
}

fn dict<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Dictionary> {
    deref(doc, o)?.as_dict().ok()
}
