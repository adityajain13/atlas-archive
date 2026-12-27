//! The steps of one fic: the app asks to begin, loads each page it is told to load, hands
//! the markup back, and waits as told. When every page is in, the EPUB is written to a fresh
//! job folder under the incoming folder, and the saved pages are deleted.

use crate::ao3;
use crate::epub;
use crate::ffnet;
use crate::links::parse_link;
use crate::pacing::Pacer;
use crate::saved::{self, Saved, SavedPage};
use crate::story::{Chapter, Facts, Fic};
use crate::Site;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Largest page markup accepted. A long AO3 work is a few megabytes; this leaves plenty of room.
pub const MAX_PAGE_BYTES: usize = 32 * 1024 * 1024;
/// A saved fic older than this starts again.
pub const SAVED_FOR_SECONDS: u64 = 7 * 24 * 60 * 60;
/// Prefix of every job folder, the same as the app's incoming folders.
pub const JOB_PREFIX: &str = "job-";

static JOB_COUNTER: AtomicU64 = AtomicU64::new(0);

/// The time, twice: `at` for the waits (monotonic), `unix` for the saved-pages age and the
/// EPUB's modified time.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    pub at: Instant,
    pub unix: u64,
}

impl Clock {
    /// The clock now.
    pub fn now() -> Clock {
        Clock {
            at: Instant::now(),
            unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        }
    }
}

/// What the app does next. `next_url` and `wait_ms` say what to load and when.
/// When `finished` is set, the EPUB is written and the app imports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FetchStep {
    pub key: String,
    pub site: Site,
    pub title: Option<String>,
    pub done: u32,
    pub total: Option<u32>,
    pub next_url: Option<String>,
    pub wait_ms: u64,
    pub finished: Option<String>,
}

/// Runs the steps. Holds the pacing state, so keep one for the app.
pub struct Fetcher {
    saved_root: PathBuf,
    out_root: PathBuf,
    pacer: Pacer,
}

impl Fetcher {
    /// `saved_root` holds the saved pages. `out_root` is the incoming folder the EPUBs go to.
    pub fn new(saved_root: PathBuf, out_root: PathBuf, seed: u64) -> Fetcher {
        Fetcher {
            saved_root,
            out_root,
            pacer: Pacer::new(seed),
        }
    }

    /// Starts a fic from a pasted link, or resumes it when its pages were saved recently.
    pub fn begin(&mut self, input: &str, clock: Clock) -> Result<FetchStep, String> {
        let link = parse_link(input).map_err(String::from)?;
        let key = link.key();
        let resumed = saved::load(&self.saved_root, &key)?.filter(|s| {
            !s.pages.is_empty()
                && clock.unix >= s.created_unix
                && clock.unix - s.created_unix < SAVED_FOR_SECONDS
        });
        let saved = match resumed {
            Some(s) => s,
            None => {
                saved::remove(&self.saved_root, &key)?;
                Saved {
                    key: key.clone(),
                    site: link.site,
                    number: link.number.clone(),
                    created_unix: clock.unix,
                    total: None,
                    title: None,
                    pages: Vec::new(),
                }
            }
        };
        if saved.complete() {
            return self.finish(saved, clock);
        }
        saved::write_meta(&self.saved_root, &saved)?;
        let next = saved.pages.len() as u32 + 1;
        let wait = self.pacer.first_page_wait(saved.site, clock.at);
        Ok(step(&saved, Some(link.page_url(next)), wait))
    }

    /// Takes the markup of one page the app loaded. `page_url` is the address it loaded.
    pub fn page(
        &mut self,
        key: &str,
        page_url: &str,
        html: &str,
        clock: Clock,
    ) -> Result<FetchStep, String> {
        if html.len() > MAX_PAGE_BYTES {
            return Err("That page is too large to be a fic page, so it was not saved.".into());
        }
        let mut saved = saved::load(&self.saved_root, key)?
            .ok_or_else(|| "This fic is not being fetched. Paste its link again.".to_string())?;
        let link = parse_link(page_url)
            .map_err(|_| "That page is not a fic page, so it was not saved.".to_string())?;
        if link.key() != key {
            return Err("That page is for another fic, so it was not saved.".into());
        }
        if saved.complete() {
            return Err("This fic is already saved.".into());
        }
        let expected = saved.pages.len() as u32 + 1;
        let mut hash = String::new();
        match saved.site {
            Site::Ao3 => {
                // Checked now, so a page with no story is refused before it is kept.
                ao3::parse(html, &saved.number)?;
            }
            Site::Ffnet => {
                let page = ffnet::parse(html)?;
                if link.chapter != expected {
                    return Err(format!(
                        "That page is for chapter {}, but chapter {} was expected.",
                        link.chapter, expected
                    ));
                }
                if page.selected != expected {
                    return Err(format!(
                        "That page shows chapter {}, not chapter {}.",
                        page.selected, expected
                    ));
                }
                hash = digest(&page.story_text);
                if let Some(prev) = saved.pages.last() {
                    if prev.text_hash == hash {
                        return Err("The site showed the same text as the chapter before, so this chapter was not saved.".into());
                    }
                }
                saved.total = Some(page.total);
                if saved.title.is_none() && !page.title.is_empty() {
                    saved.title = Some(page.title.clone());
                }
            }
        }
        saved::write_page(&self.saved_root, key, expected, html)?;
        saved.pages.push(SavedPage {
            chapter: expected,
            page_url: page_url.to_string(),
            text_hash: hash,
        });
        saved::write_meta(&self.saved_root, &saved)?;
        if saved.complete() {
            return self.finish(saved, clock);
        }
        let next = saved.pages.len() as u32 + 1;
        let wait = self.pacer.between_pages_wait(saved.site, clock.at);
        Ok(step(&saved, Some(link.page_url(next)), wait))
    }

    /// Forgets the saved pages of one fic.
    pub fn drop_key(&mut self, key: &str) -> Result<(), String> {
        saved::remove(&self.saved_root, key)
    }

    /// Builds the EPUB from the saved pages, writes it to a new job folder and deletes the pages.
    /// On failure the pages stay, so the fic can be tried again.
    fn finish(&mut self, saved: Saved, clock: Clock) -> Result<FetchStep, String> {
        let fic = fic_from_saved(&self.saved_root, &saved)?;
        let bytes = epub::build(&fic, &epub::iso_time(clock.unix))?;
        let dir = self.out_root.join(job_name());
        fs::create_dir_all(&dir).map_err(|e| format!("The book could not be saved: {e}"))?;
        let path = dir.join(format!("{}.epub", file_stem(&fic)));
        fs::write(&path, &bytes).map_err(|e| format!("The book could not be saved: {e}"))?;
        saved::remove(&self.saved_root, &saved.key)?;
        Ok(FetchStep {
            key: saved.key.clone(),
            site: saved.site,
            title: Some(fic.title.clone()),
            done: saved.pages.len() as u32,
            total: total_of(&saved),
            next_url: None,
            wait_ms: 0,
            finished: Some(path.to_string_lossy().into_owned()),
        })
    }
}

fn total_of(saved: &Saved) -> Option<u32> {
    match saved.site {
        Site::Ao3 => Some(1),
        Site::Ffnet => saved.total,
    }
}

fn step(saved: &Saved, next_url: Option<String>, wait_ms: u64) -> FetchStep {
    FetchStep {
        key: saved.key.clone(),
        site: saved.site,
        title: saved.title.clone(),
        done: saved.pages.len() as u32,
        total: total_of(saved),
        next_url,
        wait_ms,
        finished: None,
    }
}

/// sha256 hex of a text.
fn digest(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Reads the saved pages back into a `Fic`. Every page is read again from disk, so the result
/// matches what was saved.
fn fic_from_saved(root: &std::path::Path, saved: &Saved) -> Result<Fic, String> {
    match saved.site {
        Site::Ao3 => {
            let html = saved::read_page(root, &saved.key, 1)?;
            ao3::parse(&html, &saved.number)
        }
        Site::Ffnet => {
            let mut pages = saved.pages.clone();
            pages.sort_by_key(|p| p.chapter);
            let mut first: Option<ffnet::Page> = None;
            let mut chapters: Vec<Chapter> = Vec::new();
            for p in &pages {
                let html = saved::read_page(root, &saved.key, p.chapter)?;
                let page = ffnet::parse(&html)?;
                let heading = page
                    .heading
                    .clone()
                    .unwrap_or_else(|| format!("Chapter {}", p.chapter));
                chapters.push(Chapter {
                    heading,
                    start: Vec::new(),
                    story: page.story.clone(),
                    story_text: page.story_text.clone(),
                    end: Vec::new(),
                });
                if first.is_none() {
                    first = Some(page);
                }
            }
            let first = first.ok_or_else(|| "No chapter was saved.".to_string())?;
            let mut facts: Facts = first.facts.clone();
            facts.chapters = Some(saved.total.unwrap_or(pages.len() as u32).to_string());
            let title = if first.title.is_empty() {
                saved.title.clone().unwrap_or_else(|| "Untitled".into())
            } else {
                first.title.clone()
            };
            Ok(Fic {
                site: Site::Ffnet,
                number: saved.number.clone(),
                source_url: format!("https://www.fanfiction.net/s/{}/1/", saved.number),
                title,
                authors: first.authors.clone(),
                summary: first.summary.clone(),
                work_start: Vec::new(),
                work_end: Vec::new(),
                facts,
                chapters,
            })
        }
    }
}

/// A file name for the book: title and author, without characters a file system refuses.
fn file_stem(fic: &Fic) -> String {
    let raw = format!("{} - {}", fic.title, fic.authors.join(", "));
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let tidy = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = tidy.chars().take(100).collect();
    let cut = cut.trim().trim_end_matches('.').trim().to_string();
    if cut.is_empty() {
        "Fic".into()
    } else {
        cut
    }
}

fn job_name() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = JOB_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{JOB_PREFIX}{nanos}-{n}-{}", std::process::id())
}
