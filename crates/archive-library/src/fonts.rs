//! Fonts the person adds for the reader. Each file is kept under the first 16 hex
//! characters of its sha256, and a small index (`fonts.json`) sits beside the files.
//! A bad file is reported in plain words; it never stops the rest from being added.

use crate::error::{Error, Result};
use crate::files::{self, sha256_hex, write_atomic};
use crate::types::{FontRow, FontsAdded};
use crate::Library;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Largest font file accepted.
const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// Longest name kept for a font.
const MAX_NAME: usize = 80;
const INDEX: &str = "fonts.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    id: String,
    name: String,
    file: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Ttf,
    Otf,
    Woff,
    Woff2,
}

impl Kind {
    fn ext(self) -> &'static str {
        match self {
            Kind::Ttf => "ttf",
            Kind::Otf => "otf",
            Kind::Woff => "woff",
            Kind::Woff2 => "woff2",
        }
    }
}

/// The kind of font, read from the first bytes. The file name is not trusted.
fn sniff(b: &[u8]) -> Option<Kind> {
    if b.starts_with(&[0, 1, 0, 0]) || b.starts_with(b"true") {
        Some(Kind::Ttf)
    } else if b.starts_with(b"OTTO") {
        Some(Kind::Otf)
    } else if b.starts_with(b"wOFF2") {
        Some(Kind::Woff2)
    } else if b.starts_with(b"wOFF") {
        Some(Kind::Woff)
    } else {
        None
    }
}

fn clean_name(s: &str) -> String {
    let kept: String = s.chars().filter(|c| !c.is_control()).collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    words.join(" ").chars().take(MAX_NAME).collect()
}

/// Family and subfamily from the font's own names. WOFF files carry no names we read,
/// so their file name stands in.
fn font_name(kind: Kind, bytes: &[u8], stem: &str) -> Option<String> {
    let name = match kind {
        Kind::Ttf | Kind::Otf => {
            let face = ttf_parser::Face::parse(bytes, 0).ok()?;
            let mut family = None;
            let mut sub = None;
            for n in face.names() {
                match n.name_id {
                    1 if family.is_none() => family = n.to_string(),
                    2 if sub.is_none() => sub = n.to_string(),
                    _ => {}
                }
            }
            match (family, sub) {
                (Some(f), Some(s)) => format!("{f} {s}"),
                (Some(f), None) => f,
                _ => stem.to_string(),
            }
        }
        Kind::Woff | Kind::Woff2 => stem.to_string(),
    };
    let name = clean_name(&name);
    Some(if name.is_empty() {
        clean_name(stem)
    } else {
        name
    })
    .filter(|n| !n.is_empty())
}

/// Reads and checks one picked file. The error is a plain sentence naming the file.
fn read_font(path: &Path, shown: &str) -> std::result::Result<(Kind, Vec<u8>, String), String> {
    let size = fs::metadata(path)
        .map_err(|_| format!("{shown} could not be read."))?
        .len();
    if size > MAX_BYTES {
        return Err(format!(
            "{shown} is larger than 20 MB, so it was not added."
        ));
    }
    let bytes = fs::read(path).map_err(|_| format!("{shown} could not be read."))?;
    let kind =
        sniff(&bytes).ok_or_else(|| format!("{shown} is not a TTF, OTF, WOFF or WOFF2 font."))?;
    let stem = Path::new(shown)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = font_name(kind, &bytes, &stem)
        .ok_or_else(|| format!("{shown} could not be read as a font."))?;
    Ok((kind, bytes, name))
}

fn read_index(dir: &Path) -> Result<Vec<Entry>> {
    match fs::read(dir.join(INDEX)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| Error::Invalid("The list of fonts could not be read.".into())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

fn write_index(dir: &Path, entries: &[Entry]) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(entries)?;
    write_atomic(&dir.join(INDEX), &bytes)
}

fn row(dir: &Path, e: &Entry) -> FontRow {
    FontRow {
        id: e.id.clone(),
        name: e.name.clone(),
        path: dir.join(&e.file).to_string_lossy().into_owned(),
    }
}

impl Library {
    /// The fonts the person has added, whose files are still there.
    pub fn fonts_list(&self) -> Result<Vec<FontRow>> {
        let dir = self.layout.fonts_dir();
        Ok(read_index(&dir)?
            .iter()
            .filter(|e| dir.join(&e.file).is_file())
            .map(|e| row(&dir, e))
            .collect())
    }

    /// Adds picked font files. A file that was added before gives back its existing row.
    pub fn fonts_add(&self, paths: &[PathBuf]) -> Result<FontsAdded> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let dir = self.layout.fonts_dir();
        let mut entries = read_index(&dir)?;
        let mut out = FontsAdded {
            added: Vec::new(),
            problems: Vec::new(),
        };
        let mut index_changed = false;
        for path in paths {
            let shown = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "font".into());
            let (kind, bytes, name) = match read_font(path, &shown) {
                Ok(found) => found,
                Err(problem) => {
                    out.problems.push(problem);
                    continue;
                }
            };
            let id = sha256_hex(&bytes)[..16].to_string();
            if let Some(existing) = entries.iter().find(|e| e.id == id) {
                out.added.push(row(&dir, existing));
                continue;
            }
            let file = format!("{id}.{}", kind.ext());
            if write_atomic(&dir.join(&file), &bytes).is_err() {
                out.problems.push(format!("{shown} could not be saved."));
                continue;
            }
            let entry = Entry { id, name, file };
            out.added.push(row(&dir, &entry));
            entries.push(entry);
            index_changed = true;
        }
        if index_changed {
            write_index(&dir, &entries)?;
        }
        Ok(out)
    }

    /// Removes a font from the list and deletes its file.
    pub fn fonts_remove(&self, id: &str) -> Result<()> {
        let _w = self.work.lock().unwrap_or_else(|e| e.into_inner());
        let dir = self.layout.fonts_dir();
        let mut entries = read_index(&dir)?;
        let pos = entries
            .iter()
            .position(|e| e.id == id)
            .ok_or_else(|| Error::Invalid("That font is not in the library.".into()))?;
        let gone = entries.remove(pos);
        write_index(&dir, &entries)?;
        files::remove_if_there(&dir.join(&gone.file))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_come_from_the_bytes() {
        assert_eq!(sniff(&[0, 1, 0, 0, 9]), Some(Kind::Ttf));
        assert_eq!(sniff(b"OTTO...."), Some(Kind::Otf));
        assert_eq!(sniff(b"wOFF2...."), Some(Kind::Woff2));
        assert_eq!(sniff(b"wOFF...."), Some(Kind::Woff));
        assert_eq!(sniff(b"<html>"), None);
    }

    #[test]
    fn names_are_plain_and_short() {
        assert_eq!(clean_name("  Mara\u{7}  Serif \n Bold "), "Mara Serif Bold");
        assert_eq!(clean_name(&"x".repeat(200)).chars().count(), MAX_NAME);
    }

    #[test]
    fn woff_names_come_from_the_file_name() {
        assert_eq!(
            font_name(Kind::Woff, b"wOFF", "Quay Serif").as_deref(),
            Some("Quay Serif")
        );
        assert_eq!(font_name(Kind::Woff2, b"wOF2", "   ").as_deref(), None);
    }

    #[test]
    fn a_font_that_does_not_parse_is_a_problem_not_a_name() {
        assert!(font_name(Kind::Ttf, &[0, 1, 0, 0, 1], "broken").is_none());
    }
}
