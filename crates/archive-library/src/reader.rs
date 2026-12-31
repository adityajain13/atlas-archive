//! The built-in reader. A book is read from its clean copy one chapter at a time. The
//! open book stays in memory and is checked against the clean file on every call, so a
//! rebuild never serves old text. Spots and bookmarks are rows in the database; the
//! place they point at is found again from the block text on every open.

use crate::error::{Error, Result};
use crate::reader_html::clean_chapter;
use crate::reader_search::{self, BlockFold};
use crate::source;
use crate::stamp;
use crate::store::{self, StoredReport};
use crate::types::{
    Bookmark, FoundIn, ReaderBook, ReaderChapter, ReaderOpen, ReadingStatus, SearchHit,
    SearchResult, Spot,
};
use crate::Library;
use archive_core::dates::now_iso;
use archive_core::epub::{folder_of, resolve_href, Chapter, Epub};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use std::fs;
use std::sync::Mutex;
use std::time::SystemTime;

/// Most hits one search returns.
const MAX_HITS: usize = 300;
/// Largest picture embedded in a chapter.
const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
/// Code points of block text kept in a spot, to find the place again.
const SPOT_TEXT: usize = 48;
/// Longest note on a bookmark, in code points.
const NOTE_MAX: usize = 2000;
/// How far a spot may move to another chapter when its text is not found where it was.
const CHAPTER_REACH: usize = 3;

/// Places shown for each book when the whole library is searched.
const HITS_SHOWN: usize = 3;

/// Identifies the clean copy a cached book was read from.
#[derive(Debug, Clone, PartialEq)]
struct Fingerprint {
    len: u64,
    modified: Option<SystemTime>,
    cover_version: String,
    builds: u64,
}

impl Fingerprint {
    /// For a book that is opened once and not kept.
    fn none() -> Fingerprint {
        Fingerprint {
            len: 0,
            modified: None,
            cover_version: String::new(),
            builds: 0,
        }
    }
}

/// One chapter of the reader, with the path of its document in the clean copy.
#[derive(Debug, Clone)]
pub(crate) struct ChapterSlot {
    path: String,
    title: String,
    words: i64,
}

/// A chapter cleaned for the reader: its HTML, its numbered block texts, and once a search
/// has been made, its folded blocks.
#[derive(Debug)]
struct ChapterText {
    html: String,
    blocks: Vec<String>,
    folded: Option<Vec<BlockFold>>,
}

/// The one book kept open. Chapters are cleaned when they are first needed.
#[derive(Debug)]
pub(crate) struct OpenBook {
    fic_id: i64,
    fingerprint: Fingerprint,
    epub: Epub,
    chapters: Vec<ChapterSlot>,
    texts: Vec<Option<ChapterText>>,
}

/// A spot row as stored, with the device it came from and its stamp.
struct SpotRow {
    spot: Spot,
    at: i64,
    device: Option<String>,
}

fn cps(text: &str) -> usize {
    text.chars().count()
}

/// The first `SPOT_TEXT` code points of a block's text.
fn spot_text(text: &str) -> String {
    text.chars().take(SPOT_TEXT).collect()
}

fn index_of(chapter: i64, count: usize) -> Result<usize> {
    if chapter < 0 || chapter as usize >= count {
        return Err(Error::Invalid("That place is not in this book.".into()));
    }
    Ok(chapter as usize)
}

/// Chapters as the fic page lists them: the report's chapters that have words, in order.
/// A book with none gets its readable spine documents instead, cover excluded.
fn chapter_slots(report: Option<&StoredReport>, epub: &Epub) -> Vec<ChapterSlot> {
    let mut out = Vec::new();
    if let Some(s) = report {
        for ch in s.report.chapters.iter().filter(|c| !c.dropped) {
            let Some(words) = s.chapter_words.get(&ch.path).copied() else {
                continue;
            };
            out.push(ChapterSlot {
                path: ch.path.clone(),
                title: source::chapter_label(&ch.title),
                words,
            });
        }
    }
    if out.is_empty() {
        for ch in &epub.chapters {
            let Some(entry) = epub.entry(&ch.path) else {
                continue;
            };
            let words = source::count_words(&String::from_utf8_lossy(&entry.data));
            if words == 0 || is_cover(epub, ch) {
                continue;
            }
            out.push(ChapterSlot {
                path: ch.path.clone(),
                title: format!("Part {}", out.len() + 1),
                words,
            });
        }
    }
    out
}

fn is_cover(epub: &Epub, ch: &Chapter) -> bool {
    epub.manifest
        .iter()
        .find(|m| m.path == ch.path)
        .is_some_and(|m| {
            m.properties.split_whitespace().any(|p| p == "cover-image")
                || m.id.to_ascii_lowercase().contains("cover")
        })
}

/// A picture inside the book as a data URL. Only png, jpeg, gif and webp, and only up to
/// `MAX_IMAGE_BYTES`. Anything else returns `None`, which drops the picture.
fn image_url(epub: &Epub, chapter_path: &str, src: &str) -> Option<String> {
    let src = src.trim();
    if src.is_empty() || src.starts_with("data:") || src.contains("://") {
        return None;
    }
    let path = resolve_href(&folder_of(chapter_path), src).ok()?;
    let entry = epub.entry(&path)?;
    if entry.data.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let d = &entry.data;
    let mime = if d.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if d.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a") {
        "image/gif"
    } else if d.len() >= 12 && &d[..4] == b"RIFF" && &d[8..12] == b"WEBP" {
        "image/webp"
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(d)))
}

impl OpenBook {
    /// One chapter cleaned for the reader. Cleaned once, then kept.
    fn text(&mut self, c: usize) -> Result<&ChapterText> {
        if self.texts[c].is_none() {
            let path = self.chapters[c].path.clone();
            let src = self
                .epub
                .entry(&path)
                .map(|e| String::from_utf8_lossy(&e.data).into_owned())
                .ok_or_else(|| Error::Io("a chapter of this book is missing".into()))?;
            let epub = &self.epub;
            let load = |s: &str| image_url(epub, &path, s);
            let cleaned = clean_chapter(&src, &load);
            self.texts[c] = Some(ChapterText {
                html: cleaned.html,
                blocks: cleaned.blocks,
                folded: None,
            });
        }
        Ok(self.texts[c]
            .as_ref()
            .expect("the chapter was just cleaned"))
    }

    fn chapter_list(&self) -> Vec<ReaderChapter> {
        self.chapters
            .iter()
            .map(|c| ReaderChapter {
                title: c.title.clone(),
                words: c.words,
            })
            .collect()
    }

    /// Checks a spot against the current text and returns it as it stands now. Its block
    /// has to start with the spot's text. Otherwise the nearest block in the same chapter
    /// does, then the nearest block in a chapter up to `CHAPTER_REACH` away, then the
    /// chapter itself with the block number kept.
    fn resolve(&mut self, want: &Spot) -> Result<Spot> {
        let n = self.chapters.len();
        if n == 0 {
            return Err(Error::Invalid("This book has no readable text.".into()));
        }
        let c = want.chapter.clamp(0, n as i64 - 1) as usize;
        let around = want.block.max(0) as usize;
        if let Some(b) = self.nearest_match(c, around, &want.text)? {
            return self.placed(c, b, want.ch);
        }
        for d in 1..=CHAPTER_REACH {
            let candidates = [c.checked_sub(d), c.checked_add(d).filter(|x| *x < n)];
            for cand in candidates.into_iter().flatten() {
                if let Some(b) = self.nearest_match(cand, around, &want.text)? {
                    return self.placed(cand, b, want.ch);
                }
            }
        }
        let blocks = self.text(c)?.blocks.len();
        let b = around.min(blocks.saturating_sub(1));
        self.placed(c, b, want.ch)
    }

    /// The block of chapter `c` that starts with `text` and is nearest to `around`. Ties go
    /// to the earlier block.
    fn nearest_match(&mut self, c: usize, around: usize, text: &str) -> Result<Option<usize>> {
        let blocks = &self.text(c)?.blocks;
        let mut best: Option<(usize, usize)> = None;
        for (i, b) in blocks.iter().enumerate() {
            if !b.starts_with(text) {
                continue;
            }
            let d = i.abs_diff(around);
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, i));
            }
        }
        Ok(best.map(|(_, i)| i))
    }

    fn placed(&mut self, c: usize, b: usize, ch: i64) -> Result<Spot> {
        let block = self.text(c)?.blocks.get(b).cloned().unwrap_or_default();
        Ok(Spot {
            chapter: c as i64,
            block: b as i64,
            ch: ch.clamp(0, cps(&block) as i64),
            text: spot_text(&block),
        })
    }

    /// The spot a person saved, checked against the text. Block numbers past the end are
    /// moved to the last block; a chapter that is not in the book is an error.
    fn place(&mut self, want: &Spot) -> Result<Spot> {
        let c = index_of(want.chapter, self.chapters.len())?;
        let blocks = self.text(c)?.blocks.len();
        let b = want.block.clamp(0, blocks.max(1) as i64 - 1) as usize;
        self.placed(c, b, want.ch)
    }

    /// How far through the book a spot is, from 0 to 1, by words.
    fn progress(&mut self, c: usize, b: usize, ch: i64) -> Result<f64> {
        let total: i64 = self.chapters.iter().map(|s| s.words).sum();
        if total <= 0 {
            return Ok(0.0);
        }
        let before_words: i64 = self.chapters[..c].iter().map(|s| s.words).sum();
        let chapter_words = self.chapters[c].words as f64;
        let blocks = &self.text(c)?.blocks;
        let total_cps: usize = blocks.iter().map(|x| cps(x)).sum();
        let before_cps: usize = blocks[..b.min(blocks.len())]
            .iter()
            .map(|x| cps(x))
            .sum::<usize>()
            + ch.max(0) as usize;
        let frac = if total_cps == 0 {
            0.0
        } else {
            (before_cps as f64 / total_cps as f64).clamp(0.0, 1.0)
        };
        Ok(((before_words as f64 + frac * chapter_words) / total as f64).clamp(0.0, 1.0))
    }

    fn ensure_folded(&mut self, c: usize) -> Result<()> {
        self.text(c)?;
        let t = self.texts[c]
            .as_mut()
            .expect("the chapter was just cleaned");
        if t.folded.is_none() {
            t.folded = Some(
                t.blocks
                    .iter()
                    .map(|b| reader_search::fold_block(b))
                    .collect(),
            );
        }
        Ok(())
    }

    fn search(&mut self, query: &str) -> Result<SearchResult> {
        let needle = reader_search::fold_block(query).chars;
        let mut out = SearchResult {
            hits: Vec::new(),
            more: false,
        };
        if needle.is_empty() {
            return Ok(out);
        }
        for c in 0..self.chapters.len() {
            self.ensure_folded(c)?;
            let t = self.texts[c]
                .as_ref()
                .expect("the chapter was just cleaned");
            let folded = t.folded.as_deref().unwrap_or(&[]);
            for (b, fb) in folded.iter().enumerate() {
                let found = reader_search::find_all(fb, &needle);
                if found.is_empty() {
                    continue;
                }
                let chars: Vec<char> = t.blocks[b].chars().collect();
                for f in found {
                    if out.hits.len() == MAX_HITS {
                        out.more = true;
                        return Ok(out);
                    }
                    out.hits.push(hit_at(c, b, &chars, f));
                }
            }
        }
        Ok(out)
    }

    /// Every place with `needle`, counted, and the first few of them. Nothing is kept, so a
    /// whole library can be gone through.
    fn scan(&self, needle: &[char], show: usize) -> (usize, Vec<SearchHit>) {
        let (mut count, mut hits) = (0, Vec::new());
        for (c, slot) in self.chapters.iter().enumerate() {
            let Some(entry) = self.epub.entry(&slot.path) else {
                continue;
            };
            let page = clean_chapter(&String::from_utf8_lossy(&entry.data), &|_: &str| None);
            for (b, text) in page.blocks.iter().enumerate() {
                let found = reader_search::find_all(&reader_search::fold_block(text), needle);
                if found.is_empty() {
                    continue;
                }
                count += found.len();
                let chars: Vec<char> = text.chars().collect();
                for f in found.into_iter().take(show - hits.len()) {
                    hits.push(hit_at(c, b, &chars, f));
                }
            }
        }
        (count, hits)
    }
}

fn hit_at(c: usize, b: usize, chars: &[char], f: reader_search::Found) -> SearchHit {
    let (before, hit, after) = reader_search::context(chars, f);
    SearchHit {
        chapter: c as i64,
        block: b as i64,
        ch: f.start as i64,
        len: (f.end - f.start) as i64,
        before,
        hit,
        after,
    }
}

fn load_spot(conn: &Connection, fic: i64) -> Result<Option<SpotRow>> {
    Ok(conn
        .query_row(
            "SELECT chapter, block, char, text, at, device FROM spots WHERE fic_id = ?1",
            params![fic],
            |r| {
                Ok(SpotRow {
                    spot: Spot {
                        chapter: r.get(0)?,
                        block: r.get(1)?,
                        ch: r.get(2)?,
                        text: r.get(3)?,
                    },
                    at: r.get(4)?,
                    device: r.get(5)?,
                })
            },
        )
        .optional()?)
}

fn load_bookmarks(conn: &Connection, fic: i64) -> Result<Vec<Bookmark>> {
    let mut stmt = conn.prepare(
        "SELECT id, chapter, block, char, text, note, created_at FROM bookmarks WHERE fic_id = ?1 AND removed = 0",
    )?;
    let rows = stmt.query_map(params![fic], |r| {
        Ok(Bookmark {
            id: r.get(0)?,
            spot: Spot {
                chapter: r.get(1)?,
                block: r.get(2)?,
                ch: r.get(3)?,
                text: r.get(4)?,
            },
            note: r.get(5)?,
            created_at: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub(crate) fn set_status(tx: &Transaction, fic: i64, status: ReadingStatus) -> Result<()> {
    tx.execute(
        "UPDATE fics SET reading_status = ?2 WHERE id = ?1",
        params![fic, status.as_str()],
    )?;
    let at = stamp::next(tx)?;
    stamp::set(tx, fic, "reading_status", at)
}

fn clean_note(note: Option<String>) -> Result<Option<String>> {
    let Some(note) = note else {
        return Ok(None);
    };
    let t = note.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if cps(t) > NOTE_MAX {
        return Err(Error::Invalid(format!(
            "A note can be {NOTE_MAX} characters at most."
        )));
    }
    Ok(Some(t.to_string()))
}

impl OpenBook {
    /// How many chapters the reader shows.
    pub(crate) fn chapter_count(&self) -> usize {
        self.chapters.len()
    }

    /// The title of reader chapter `c`.
    pub(crate) fn title(&self, c: usize) -> String {
        self.chapters[c].title.clone()
    }

    /// The file of reader chapter `c` in the book.
    pub(crate) fn path(&self, c: usize) -> String {
        self.chapters[c].path.clone()
    }

    /// The index of reader chapter `c` among the clean copy's chapters, in spine order.
    /// Typo fixes and edits count chapters this way.
    /// `paths` are that copy's own chapters: this file has a cover page before them.
    pub(crate) fn spine_index(&self, c: usize, paths: &[String]) -> usize {
        let path = &self.chapters[c].path;
        paths.iter().position(|p| p == path).unwrap_or(c)
    }

    /// The block texts of reader chapter `c`, numbered as the reader numbers them.
    pub(crate) fn blocks(&mut self, c: usize) -> Result<Vec<String>> {
        Ok(self.text(c)?.blocks.clone())
    }
}

impl Library {
    /// Opens the clean copy of a book, with nothing cleaned yet.
    fn load_book(&self, id: i64, fingerprint: Fingerprint) -> Result<OpenBook> {
        let epub = Epub::open(&fs::read(self.layout.clean(id))?)?;
        let report = {
            let conn = self.conn();
            store::report(&conn, id)?
        };
        let chapters = chapter_slots(report.as_ref(), &epub);
        let texts = (0..chapters.len()).map(|_| None).collect();
        Ok(OpenBook {
            fic_id: id,
            fingerprint,
            epub,
            chapters,
            texts,
        })
    }

    /// Looks for `query` in every book, a few at a time. `found` hears of each book that is done,
    /// with what was found in it, and answers whether to go on.
    pub fn search_all(
        &self,
        query: &str,
        found: &(dyn Fn(Option<FoundIn>) -> bool + Sync),
    ) -> Result<()> {
        let needle = reader_search::fold_block(query.trim()).chars;
        if needle.is_empty() {
            return Ok(());
        }
        let mut ids: Vec<i64> = {
            let conn = self.conn();
            let rows = store::all_fics(&conn)?;
            rows.iter().filter(|r| !r.removed).map(|r| r.id).collect()
        };
        ids.reverse();
        let left = Mutex::new(ids);
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1));
        std::thread::scope(|s| {
            for _ in 0..threads.clamp(1, 6) {
                s.spawn(|| loop {
                    let Some(id) = left.lock().unwrap_or_else(|e| e.into_inner()).pop() else {
                        return;
                    };
                    // A book that cannot be read has nothing to show here; its own page says why.
                    let hit = self
                        .load_book(id, Fingerprint::none())
                        .ok()
                        .and_then(|book| {
                            let (count, hits) = book.scan(&needle, HITS_SHOWN);
                            let titles = hits
                                .iter()
                                .map(|h| book.chapters[h.chapter as usize].title.clone())
                                .collect();
                            (count > 0).then_some(FoundIn {
                                fic_id: id,
                                count,
                                hits,
                                titles,
                            })
                        });
                    if !found(hit) {
                        left.lock().unwrap_or_else(|e| e.into_inner()).clear();
                    }
                });
            }
        });
        Ok(())
    }

    /// Runs `f` on the open book, opening it first when it is not the one kept or when its
    /// clean copy has changed.
    pub(crate) fn with_book<T>(
        &self,
        id: i64,
        f: impl FnOnce(&mut OpenBook) -> Result<T>,
    ) -> Result<T> {
        let mut slot = self.reader.lock().unwrap_or_else(|e| e.into_inner());
        let cover_version = {
            let conn = self.conn();
            store::fic(&conn, id)?
                .ok_or(Error::NoFic(id))?
                .cover_version
        };
        // Read before the file so a rebuild in between only forces one extra reload.
        let builds = self.build_count(id);
        let clean = self.layout.clean(id);
        let meta = fs::metadata(&clean)
            .map_err(|_| Error::Io("the clean copy of this book is missing".into()))?;
        let fingerprint = Fingerprint {
            len: meta.len(),
            modified: meta.modified().ok(),
            cover_version,
            builds,
        };
        let fresh = slot
            .as_ref()
            .is_some_and(|b| b.fic_id == id && b.fingerprint == fingerprint);
        if !fresh {
            *slot = None;
            *slot = Some(self.load_book(id, fingerprint)?);
        }
        let book = slot
            .as_mut()
            .ok_or_else(|| Error::Io("the book could not be opened".into()))?;
        f(book)
    }

    /// The first open of a book moves it from To read to Reading, once. A later open
    /// does not, so a person who sets it back to To read by hand keeps that.
    fn mark_opened(&self, id: i64) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let row = store::fic(&tx, id)?.ok_or(Error::NoFic(id))?;
        let known = tx
            .query_row(
                "SELECT 1 FROM opened WHERE fic_id = ?1",
                params![id],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        tx.execute(
            "INSERT OR IGNORE INTO opened (fic_id) VALUES (?1)",
            params![id],
        )?;
        let mut changed = false;
        if !known && row.reading_status == ReadingStatus::ToRead {
            set_status(&tx, id, ReadingStatus::Reading)?;
            changed = true;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Opens a book for the reader: its chapters, the saved spot and bookmarks as they
    /// stand now, and whether the reading status changed.
    pub fn reader_open(&self, id: i64) -> Result<ReaderOpen> {
        let status_changed = self.mark_opened(id)?;
        // Opening the book means the person has seen what was added.
        self.conn().execute(
            "UPDATE checks SET new_chapters = 0 WHERE fic_id = ?1",
            params![id],
        )?;
        let (row, spot_row, marks) = {
            let conn = self.conn();
            (
                store::fic(&conn, id)?.ok_or(Error::NoFic(id))?,
                load_spot(&conn, id)?,
                load_bookmarks(&conn, id)?,
            )
        };
        let cover = self
            .layout
            .cover(row.id, &row.cover_version, true)
            .to_string_lossy()
            .into_owned();
        let (chapters, spot, bookmarks) = self.with_book(id, |book| {
            // A book with no readable chapters opens with no place in it.
            let placed = !book.chapters.is_empty();
            let spot = match &spot_row {
                Some(s) if placed => Some(book.resolve(&s.spot)?),
                _ => None,
            };
            let mut bookmarks = Vec::with_capacity(marks.len());
            for m in marks.iter().filter(|_| placed) {
                bookmarks.push(Bookmark {
                    id: m.id.clone(),
                    spot: book.resolve(&m.spot)?,
                    note: m.note.clone(),
                    created_at: m.created_at.clone(),
                });
            }
            bookmarks.sort_by_key(|b| (b.spot.chapter, b.spot.block, b.spot.ch));
            Ok((book.chapter_list(), spot, bookmarks))
        })?;
        let words = chapters.iter().map(|c| c.words).sum();
        Ok(ReaderOpen {
            book: ReaderBook {
                fic_id: id,
                title: row.title,
                author: row.author,
                cover_url_path: Some(cover),
                chapters,
                words,
                spot,
                spot_at: spot_row.as_ref().map_or(0, |s| s.at),
                spot_device: spot_row.and_then(|s| s.device),
                bookmarks,
                reading_status: row.reading_status,
            },
            status_changed,
        })
    }

    /// The cleaned HTML of one chapter of the reader.
    pub fn reader_chapter(&self, id: i64, chapter: i64) -> Result<String> {
        self.with_book(id, |book| {
            let c = index_of(chapter, book.chapters.len())?;
            Ok(book.text(c)?.html.clone())
        })
    }

    /// Saves the reading spot, which is one per book and the newest one wins. `at_end` is
    /// the last screen of the last chapter: it also sets Reading to Read. Returns whether
    /// the reading status changed.
    pub fn reader_save_spot(&self, id: i64, spot: &Spot, at_end: bool) -> Result<bool> {
        self.with_book(id, |book| {
            let placed = book.place(spot)?;
            let c = placed.chapter as usize;
            let b = placed.block as usize;
            let progress = if at_end {
                1.0
            } else {
                book.progress(c, b, placed.ch)?
            };
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let before: Option<i64> = tx
                .query_row(
                    "SELECT chapter FROM spots WHERE fic_id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .optional()?;
            let at = stamp::next(&tx)?;
            tx.execute(
                "INSERT OR REPLACE INTO spots (fic_id, chapter, block, char, text, progress, at, device) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL)",
                params![id, placed.chapter, placed.block, placed.ch, placed.text, progress, at],
            )?;
            let status = store::fic(&tx, id)?
                .ok_or(Error::NoFic(id))?
                .reading_status;
            let next = if at_end && status == ReadingStatus::Reading {
                Some(ReadingStatus::Read)
            } else if !at_end
                && status == ReadingStatus::ToRead
                && before.is_some_and(|p| p != placed.chapter)
            {
                // Reading on into another chapter says the book is being read again.
                Some(ReadingStatus::Reading)
            } else {
                None
            };
            if let Some(next) = next {
                set_status(&tx, id, next)?;
            }
            tx.commit()?;
            Ok(next.is_some())
        })
    }

    /// Searches the whole book. Fewer than two characters find nothing.
    pub fn reader_search(&self, id: i64, query: &str) -> Result<SearchResult> {
        let q = query.trim();
        if cps(q) < 2 {
            return Ok(SearchResult {
                hits: Vec::new(),
                more: false,
            });
        }
        self.with_book(id, |book| book.search(q))
    }

    /// Adds a bookmark at a place in the book.
    pub fn bookmark_add(&self, id: i64, spot: &Spot, note: Option<String>) -> Result<Bookmark> {
        let note = clean_note(note)?;
        self.with_book(id, |book| {
            let placed = book.place(spot)?;
            let bid = stamp::random_hex()?;
            let created = now_iso();
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let at = stamp::next(&tx)?;
            tx.execute(
                "INSERT INTO bookmarks (id, fic_id, chapter, block, char, text, note, created_at, at, removed) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0)",
                params![bid, id, placed.chapter, placed.block, placed.ch, placed.text, note, created, at],
            )?;
            tx.commit()?;
            Ok(Bookmark {
                id: bid,
                spot: placed,
                note,
                created_at: created,
            })
        })
    }

    pub fn bookmark_update(&self, id: i64, bookmark: &str, note: Option<String>) -> Result<()> {
        let note = clean_note(note)?;
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let at = stamp::next(&tx)?;
        let n = tx.execute(
            "UPDATE bookmarks SET note = ?3, at = ?4 WHERE id = ?1 AND fic_id = ?2 AND removed = 0",
            params![bookmark, id, note, at],
        )?;
        if n == 0 {
            return Err(Error::Invalid("That bookmark is not in this book.".into()));
        }
        tx.commit()?;
        Ok(())
    }

    /// Removes a bookmark. The row stays, marked removed, so the removal reaches other devices.
    pub fn bookmark_remove(&self, id: i64, bookmark: &str) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let at = stamp::next(&tx)?;
        let n = tx.execute(
            "UPDATE bookmarks SET removed = 1, at = ?3 WHERE id = ?1 AND fic_id = ?2 AND removed = 0",
            params![bookmark, id, at],
        )?;
        if n == 0 {
            return Err(Error::Invalid("That bookmark is not in this book.".into()));
        }
        tx.commit()?;
        Ok(())
    }
}

/// Reads a book's spot row for the fic list: progress and when it was saved.
pub(crate) fn list_progress(conn: &Connection, fic: i64) -> Result<(Option<f64>, Option<i64>)> {
    let spot: Option<(f64, i64)> = conn
        .query_row(
            "SELECT progress, at FROM spots WHERE fic_id = ?1",
            params![fic],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let opened = conn
        .query_row(
            "SELECT 1 FROM opened WHERE fic_id = ?1",
            params![fic],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    Ok(match spot {
        Some((p, at)) => (Some(p), Some(at)),
        None => (opened.then_some(0.0), None),
    })
}
