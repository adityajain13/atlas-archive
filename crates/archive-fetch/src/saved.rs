//! Pages saved as they arrive, so a closed app can pick a fic up again. One folder per fic
//! under the saved-pages root, holding `meta.json` and one `chapter-<n>.html` per chapter (AO3
//! has one page). A saved fic older than seven days is started again.

use crate::Site;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const META: &str = "meta.json";

/// One saved page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedPage {
    pub chapter: u32,
    pub page_url: String,
    /// sha256 of the page's plain story text (FF.net), used to spot a repeated chapter.
    pub text_hash: String,
}

/// A fic being fetched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub key: String,
    pub site: Site,
    pub number: String,
    pub created_unix: u64,
    /// Chapters the site says the story has. AO3 is always one page.
    pub total: Option<u32>,
    pub title: Option<String>,
    pub pages: Vec<SavedPage>,
}

impl Saved {
    /// True once every page the story needs is saved.
    pub fn complete(&self) -> bool {
        match self.site {
            Site::Ao3 => !self.pages.is_empty(),
            Site::Ffnet => self.total.is_some_and(|t| self.pages.len() as u32 >= t),
        }
    }
}

/// A key is `ao3-<digits>` or `ffnet-<digits>`. Anything else is refused, so it never names a path.
pub fn valid_key(key: &str) -> bool {
    let rest = key
        .strip_prefix("ao3-")
        .or_else(|| key.strip_prefix("ffnet-"));
    rest.is_some_and(|n| !n.is_empty() && n.len() <= 20 && n.bytes().all(|b| b.is_ascii_digit()))
}

fn dir_of(root: &Path, key: &str) -> Result<PathBuf, String> {
    if !valid_key(key) {
        return Err("That fic is not known to Fanfiction Archive.".into());
    }
    Ok(root.join(key))
}

/// The saved fic under `key`, or `None` when there is none or it cannot be read.
pub fn load(root: &Path, key: &str) -> Result<Option<Saved>, String> {
    let dir = dir_of(root, key)?;
    let text = match fs::read_to_string(dir.join(META)) {
        Ok(t) => t,
        Err(_) => return Ok(None),
    };
    Ok(serde_json::from_str(&text).ok())
}

/// Writes the fic's record. Replaces the old one in one step.
pub fn write_meta(root: &Path, saved: &Saved) -> Result<(), String> {
    let dir = dir_of(root, &saved.key)?;
    fs::create_dir_all(&dir).map_err(|e| format!("The saved pages could not be written: {e}"))?;
    let text = serde_json::to_string_pretty(saved).map_err(|e| e.to_string())?;
    let tmp = dir.join("meta.tmp");
    fs::write(&tmp, text).map_err(|e| format!("The saved pages could not be written: {e}"))?;
    fs::rename(&tmp, dir.join(META))
        .map_err(|e| format!("The saved pages could not be written: {e}"))
}

/// Saves one page's markup.
pub fn write_page(root: &Path, key: &str, chapter: u32, html: &str) -> Result<(), String> {
    let dir = dir_of(root, key)?;
    fs::create_dir_all(&dir).map_err(|e| format!("The saved pages could not be written: {e}"))?;
    fs::write(dir.join(format!("chapter-{chapter}.html")), html)
        .map_err(|e| format!("The saved pages could not be written: {e}"))
}

/// Reads one saved page's markup.
pub fn read_page(root: &Path, key: &str, chapter: u32) -> Result<String, String> {
    let dir = dir_of(root, key)?;
    fs::read_to_string(dir.join(format!("chapter-{chapter}.html")))
        .map_err(|e| format!("A saved page could not be read: {e}"))
}

/// Deletes everything saved for `key`. Nothing to delete is not an error.
pub fn remove(root: &Path, key: &str) -> Result<(), String> {
    let dir = dir_of(root, key)?;
    match fs::remove_dir_all(&dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("The saved pages could not be deleted: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_must_be_site_and_digits() {
        assert!(valid_key("ao3-123"));
        assert!(valid_key("ffnet-9"));
        assert!(!valid_key("ao3-"));
        assert!(!valid_key("ao3-../x"));
        assert!(!valid_key("other-1"));
        assert!(!valid_key("ffnet-1234567890123456789012"));
        assert!(dir_of(Path::new("/tmp"), "../etc").is_err());
    }
}
