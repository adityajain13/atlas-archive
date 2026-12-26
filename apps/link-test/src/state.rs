//! The row list and the rules that turn page states into plain-word lines.
//! Pure: callers pass the time in milliseconds, so the rules can be tested without a window.

use crate::link::{FicLink, Site};
use crate::nav;
use crate::page::{Kind, Page};
use serde::Serialize;
use std::collections::VecDeque;
use url::Url;

/// A person's last press has to be this old before a stuck human check is reported.
pub const CHECK_STUCK_MS: u64 = 60_000;
/// How long a Download press allows the EPUB download.
pub const DOWNLOAD_WINDOW_MS: u64 = 60_000;
/// Rows kept in the list.
pub const ROW_LIMIT: usize = 50;

pub const LINE_OPENED: &str = "Page opened";
pub const LINE_CHECK: &str = "Human check showing. Complete it in the other window.";
pub const LINE_PASSED: &str = "Passed the human check.";
pub const LINE_LOGIN_AO3: &str =
    "This fic needs you to sign in to AO3. Sign in in the other window, then press Open again.";
pub const LINE_LOGIN_FF: &str =
    "This fic needs you to sign in. Sign in in the other window, then press Open again.";
pub const LINE_ADULT: &str =
    "AO3 is asking about adult content. Press Proceed in the other window.";
pub const LINE_BLOCKED: &str = "The site refused to load here.";
pub const LINE_MISSING: &str = "The site says this fic does not exist.";
pub const LINE_OTHER: &str = "The page did not look like a fic we can read.";
pub const LINE_STILL: &str =
    "Still stuck on the human check. If you completed it and it came back, that is the answer we needed.";
pub const LINE_JUMP: &str = "Blocked a jump to another site";
pub const LINE_TIMEOUT: &str = "Stopped after 5 minutes without a story.";
pub const FINAL_WORKS: &str = "Works";
pub const FINAL_WORKS_AFTER_CHECK: &str = "Works after a human check";
pub const FINAL_NO: &str = "Does not work here";
pub const LINE_NO_EPUB: &str = "No EPUB link on this page.";
pub const LINE_NO_NEXT: &str = "There is no next chapter to open.";
pub const LINE_GONE: &str = "That link is no longer in the list.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Plain,
    Good,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub text: String,
    pub tone: Tone,
}

/// One row as the main window shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RowView {
    pub id: u64,
    pub site: &'static str,
    pub number: String,
    pub lines: Vec<Line>,
    pub can_download: bool,
    pub can_next: bool,
}

#[derive(Debug)]
pub struct Row {
    pub id: u64,
    pub site: Site,
    pub host: String,
    pub number: String,
    /// The chapter on screen. 1 for AO3.
    pub chapter: u32,
    pub chapters: Option<u32>,
    /// Set by "Try the next chapter" until that chapter's page arrives.
    pub pending_chapter: Option<u32>,
    pub lines: Vec<Line>,
    pub finished: bool,
    pub ever_check: bool,
    pub check_shown: bool,
    pub still_shown: bool,
    pub jump_shown: bool,
    pub last_kind: Option<Kind>,
    /// Time of the person's last press on this row.
    pub last_action_ms: u64,
    pub epub: Option<Url>,
}

impl Row {
    fn push(&mut self, text: &str, tone: Tone) {
        self.lines.push(Line {
            text: text.to_string(),
            tone,
        });
    }

    fn finish(&mut self, text: &str, tone: Tone) {
        if !self.finished {
            self.push(text, tone);
            self.finished = true;
        }
    }

    fn observe(&mut self, page: &Page, now: u64) {
        let changed = self.last_kind != Some(page.kind);
        match page.kind {
            Kind::Check => {
                self.ever_check = true;
                if !self.check_shown {
                    self.check_shown = true;
                    self.push(LINE_CHECK, Tone::Plain);
                }
                if !self.still_shown && now.saturating_sub(self.last_action_ms) >= CHECK_STUCK_MS {
                    self.still_shown = true;
                    self.push(LINE_STILL, Tone::Bad);
                }
            }
            Kind::Fic => {
                if changed {
                    if self.ever_check {
                        self.push(LINE_PASSED, Tone::Good);
                    }
                    match self.pending_chapter.take() {
                        Some(n) => {
                            self.chapter = n;
                            let text = format!("Chapter {n} opened: {} words.", page.words);
                            self.push(&text, Tone::Good);
                        }
                        None => {
                            let text = story_line(page.words, page.chapters);
                            self.push(&text, Tone::Good);
                        }
                    }
                }
                self.chapters = page.chapters;
                self.epub = page.epub.clone();
                let final_text = if self.ever_check {
                    FINAL_WORKS_AFTER_CHECK
                } else {
                    FINAL_WORKS
                };
                self.finish(final_text, Tone::Good);
            }
            Kind::Login => {
                if changed {
                    let text = match self.site {
                        Site::Ao3 => LINE_LOGIN_AO3,
                        Site::FfNet => LINE_LOGIN_FF,
                    };
                    self.push(text, Tone::Plain);
                }
            }
            Kind::Adult => {
                if changed {
                    self.push(LINE_ADULT, Tone::Plain);
                }
            }
            Kind::Blocked => {
                if changed {
                    self.push(LINE_BLOCKED, Tone::Bad);
                    self.finish(FINAL_NO, Tone::Bad);
                }
            }
            Kind::Missing => {
                if changed {
                    self.push(LINE_MISSING, Tone::Bad);
                    self.finish(FINAL_NO, Tone::Bad);
                }
            }
            Kind::Other => {
                if changed {
                    self.push(LINE_OTHER, Tone::Plain);
                }
            }
        }
        if changed && page.kind != Kind::Fic {
            self.epub = None;
        }
        self.last_kind = Some(page.kind);
    }

    fn can_next(&self) -> bool {
        self.site == Site::FfNet
            && self.last_kind == Some(Kind::Fic)
            && self.chapters.is_some_and(|c| c > self.chapter)
    }

    fn view(&self) -> RowView {
        RowView {
            id: self.id,
            site: self.site.label(),
            number: self.number.clone(),
            lines: self.lines.clone(),
            can_download: self.site == Site::Ao3
                && self.last_kind == Some(Kind::Fic)
                && self.epub.is_some(),
            can_next: self.can_next(),
        }
    }
}

fn story_line(words: u64, chapters: Option<u32>) -> String {
    match chapters {
        Some(1) => format!("Story found: {words} words on this page, 1 chapter."),
        Some(c) => format!("Story found: {words} words on this page, {c} chapters."),
        None => format!("Story found: {words} words on this page. The chapter count is not shown."),
    }
}

/// The outcome of a finished EPUB download, as counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Download {
    Cleaned { cut: usize, review: usize },
    Failed(&'static str),
}

/// Every row, the site window's current row, and the download gate.
#[derive(Debug, Default)]
pub struct Store {
    rows: VecDeque<Row>,
    next_id: u64,
    /// Bumped on every navigation. Poll results from an older page are ignored.
    pub generation: u64,
    current: Option<u64>,
    /// The row whose Download press is waiting for its file: (row id, allowed until ms).
    armed: Option<(u64, u64)>,
    /// The row whose download is in progress.
    downloading: Option<u64>,
}

impl Store {
    pub fn new() -> Store {
        Store::default()
    }

    fn row_mut(&mut self, id: u64) -> Option<&mut Row> {
        self.rows.iter_mut().find(|r| r.id == id)
    }

    fn current_mut(&mut self) -> Option<&mut Row> {
        let id = self.current?;
        self.row_mut(id)
    }

    /// Adds a row for a link the person opened. Returns its id.
    pub fn open(&mut self, link: &FicLink, now: u64) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.generation += 1;
        let mut row = Row {
            id,
            site: link.site,
            host: link.host.clone(),
            number: link.number.clone(),
            chapter: link.chapter,
            chapters: None,
            pending_chapter: None,
            lines: Vec::new(),
            finished: false,
            ever_check: false,
            check_shown: false,
            still_shown: false,
            jump_shown: false,
            last_kind: None,
            last_action_ms: now,
            epub: None,
        };
        row.push(LINE_OPENED, Tone::Plain);
        self.rows.push_front(row);
        self.rows.truncate(ROW_LIMIT);
        self.current = Some(id);
        id
    }

    /// Called when the site window starts a page. Returns the generation for its poll.
    pub fn start_page(&mut self) -> u64 {
        self.generation += 1;
        if let Some(row) = self.current_mut() {
            row.last_kind = None;
        }
        self.generation
    }

    /// True while a poll for `generation` should keep reading the page.
    pub fn poll_wanted(&self, generation: u64) -> bool {
        if generation != self.generation {
            return false;
        }
        match self.current {
            Some(id) => self
                .rows
                .iter()
                .find(|r| r.id == id)
                .is_some_and(|r| r.last_kind != Some(Kind::Fic)),
            None => false,
        }
    }

    /// Applies a page reading. Stale readings are ignored. Returns true when applied.
    pub fn observe(&mut self, generation: u64, page: &Page, now: u64) -> bool {
        if generation != self.generation {
            return false;
        }
        match self.current_mut() {
            Some(row) => {
                row.observe(page, now);
                true
            }
            None => false,
        }
    }

    /// The poll ran out of time. Only the poll for the current generation counts.
    pub fn timed_out(&mut self, generation: u64) {
        if generation != self.generation {
            return;
        }
        if let Some(row) = self.current_mut() {
            if !row.finished {
                row.push(LINE_TIMEOUT, Tone::Bad);
                row.finish(FINAL_NO, Tone::Bad);
            }
        }
    }

    /// Adds the note for a blocked jump, once per row. Returns true when a note was added.
    pub fn note_jump(&mut self) -> bool {
        match self.current_mut() {
            Some(row) if !row.jump_shown => {
                row.jump_shown = true;
                row.push(LINE_JUMP, Tone::Plain);
                true
            }
            _ => false,
        }
    }

    /// The person pressed Download the EPUB. Arms the gate and returns the EPUB link.
    pub fn press_download(&mut self, row_id: u64, now: u64) -> Result<Url, &'static str> {
        let row = self.row_mut(row_id).ok_or(LINE_GONE)?;
        let url = match (&row.epub, row.last_kind) {
            (Some(url), Some(Kind::Fic)) => url.clone(),
            _ => return Err(LINE_NO_EPUB),
        };
        row.last_action_ms = now;
        self.armed = Some((row_id, now + DOWNLOAD_WINDOW_MS));
        Ok(url)
    }

    /// Decides whether a download may start. Consumes the press when it may.
    pub fn gate_download(&mut self, url: &Url, now: u64) -> Option<u64> {
        if self.downloading.is_some() || !nav::is_epub_url(url) {
            return None;
        }
        let (row_id, until) = self.armed?;
        if now >= until {
            self.armed = None;
            return None;
        }
        self.armed = None;
        self.downloading = Some(row_id);
        Some(row_id)
    }

    /// Adds the download's result to its row.
    pub fn finish_download(&mut self, result: Download) {
        let Some(row_id) = self.downloading.take() else {
            return;
        };
        let Some(row) = self.row_mut(row_id) else {
            return;
        };
        match result {
            Download::Cleaned { cut, review } => {
                let text =
                    format!("EPUB downloaded and cleaned: {cut} notes cut, {review} to review.");
                row.push(&text, Tone::Good);
            }
            Download::Failed(reason) => {
                let text = format!("The download did not finish. {reason}");
                row.push(&text, Tone::Bad);
            }
        }
    }

    /// The person pressed Try the next chapter. Returns the host, fic number and chapter to open.
    pub fn press_next(
        &mut self,
        row_id: u64,
        now: u64,
    ) -> Result<(String, String, u32), &'static str> {
        let row = self.row_mut(row_id).ok_or(LINE_GONE)?;
        if !row.can_next() {
            return Err(LINE_NO_NEXT);
        }
        let next = row.chapter + 1;
        row.pending_chapter = Some(next);
        row.last_action_ms = now;
        row.last_kind = None;
        row.epub = None;
        let target = (row.host.clone(), row.number.clone(), next);
        self.current = Some(row_id);
        self.generation += 1;
        Ok(target)
    }

    /// Rows for the main window, newest first.
    pub fn views(&self) -> Vec<RowView> {
        self.rows.iter().map(Row::view).collect()
    }

    /// Plain text for the Copy results button. It holds no addresses and no page text.
    pub fn results_text(&self, app_version: &str, webview: &str) -> String {
        let mut out = format!("Atlas Archive link test {app_version}\nWebView: {webview}\n");
        for row in self.rows.iter().rev() {
            out.push_str(&format!(
                "\nSite: {}\nFic number: {}\n",
                row.site.label(),
                row.number
            ));
            for line in &row.lines {
                out.push_str("- ");
                out.push_str(&line.text);
                out.push('\n');
            }
        }
        if self.rows.is_empty() {
            out.push_str("\nNo links tried yet.\n");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::parse_fic_link;

    fn ao3(now_store: &mut Store, now: u64) -> u64 {
        let link = parse_fic_link("https://archiveofourown.org/works/42").unwrap();
        now_store.open(&link, now)
    }

    fn ff(store: &mut Store, now: u64) -> u64 {
        let link = parse_fic_link("https://www.fanfiction.net/s/99/1/").unwrap();
        store.open(&link, now)
    }

    fn page(kind: Kind) -> Page {
        Page {
            kind,
            chapters: None,
            words: 0,
            epub: None,
            signed_in: None,
        }
    }

    fn fic(words: u64, chapters: Option<u32>, epub: Option<&str>) -> Page {
        Page {
            kind: Kind::Fic,
            chapters,
            words,
            epub: epub.map(|s| Url::parse(s).unwrap()),
            signed_in: Some(false),
        }
    }

    fn texts(store: &Store) -> Vec<String> {
        store.views()[0]
            .lines
            .iter()
            .map(|l| l.text.clone())
            .collect()
    }

    #[test]
    fn a_plain_fic_works_with_story_line() {
        let mut s = Store::new();
        ao3(&mut s, 0);
        let g = s.start_page();
        assert!(s.observe(g, &fic(1250, Some(3), None), 10));
        assert_eq!(
            texts(&s),
            [
                "Page opened",
                "Story found: 1250 words on this page, 3 chapters.",
                "Works",
            ]
        );
    }

    #[test]
    fn a_check_that_passes_reports_passed_and_works_after_check() {
        let mut s = Store::new();
        ao3(&mut s, 0);
        let g = s.start_page();
        assert!(s.observe(g, &page(Kind::Check), 100));
        assert!(s.observe(g, &page(Kind::Check), 2_100));
        assert!(s.observe(g, &fic(10, Some(1), None), 4_100));
        let lines = texts(&s);
        assert_eq!(
            lines.iter().filter(|l| *l == LINE_CHECK).count(),
            1,
            "check line shown once: {lines:?}"
        );
        assert!(lines.contains(&LINE_PASSED.to_string()));
        assert_eq!(lines.last().unwrap(), FINAL_WORKS_AFTER_CHECK);
    }

    #[test]
    fn stuck_check_reports_after_sixty_seconds_of_no_action() {
        let mut s = Store::new();
        ao3(&mut s, 1_000);
        let g = s.start_page();
        assert!(s.observe(g, &page(Kind::Check), 30_000));
        assert!(!texts(&s).contains(&LINE_STILL.to_string()));
        assert!(s.observe(g, &page(Kind::Check), 61_000));
        assert!(texts(&s).contains(&LINE_STILL.to_string()));
        assert!(s.observe(g, &page(Kind::Check), 90_000));
        let count = texts(&s).iter().filter(|l| *l == LINE_STILL).count();
        assert_eq!(count, 1);
    }

    #[test]
    fn a_new_press_resets_the_stuck_timer() {
        let mut s = Store::new();
        let id = ff(&mut s, 0);
        let g = s.start_page();
        observe_in(&mut s, g, &fic(100, Some(2), None), 1);
        s.press_next(id, 50_000).unwrap();
        let g = s.generation;
        assert!(s.observe(g, &page(Kind::Check), 90_000));
        assert!(!texts(&s).contains(&LINE_STILL.to_string()));
        assert!(s.observe(g, &page(Kind::Check), 111_000));
        assert!(texts(&s).contains(&LINE_STILL.to_string()));
    }

    #[test]
    fn each_terminal_state_gets_its_line() {
        let mut s = Store::new();
        ao3(&mut s, 0);
        let g = s.start_page();
        assert!(s.observe(g, &page(Kind::Login), 1));
        assert!(texts(&s).contains(&LINE_LOGIN_AO3.to_string()));
        assert!(s.observe(g, &page(Kind::Adult), 2));
        assert!(texts(&s).contains(&LINE_ADULT.to_string()));
        assert!(s.observe(g, &page(Kind::Blocked), 3));
        assert!(texts(&s).contains(&LINE_BLOCKED.to_string()));
        assert_eq!(texts(&s).last().unwrap(), FINAL_NO);
    }

    #[test]
    fn missing_and_other_pages_have_their_lines() {
        let mut s = Store::new();
        ao3(&mut s, 0);
        let g = s.start_page();
        assert!(s.observe(g, &page(Kind::Missing), 1));
        assert!(texts(&s).contains(&LINE_MISSING.to_string()));
        let mut s = Store::new();
        ao3(&mut s, 0);
        let g = s.start_page();
        assert!(s.observe(g, &page(Kind::Other), 1));
        assert!(texts(&s).contains(&LINE_OTHER.to_string()));
        assert_ne!(texts(&s).last().unwrap(), FINAL_NO);
    }

    #[test]
    fn stale_readings_are_ignored() {
        let mut s = Store::new();
        ao3(&mut s, 0);
        let old = s.start_page();
        let _new = s.start_page();
        assert!(!s.observe(old, &fic(5, Some(1), None), 1));
        assert!(!s.poll_wanted(old));
        assert_eq!(texts(&s), vec!["Page opened".to_string()]);
    }

    #[test]
    fn a_repeated_fic_reading_adds_no_second_story_line() {
        let mut s = Store::new();
        ao3(&mut s, 0);
        let g = s.start_page();
        observe_in(&mut s, g, &fic(7, Some(1), None), 1);
        observe_in(&mut s, g, &fic(7, Some(1), None), 2);
        let count = texts(&s)
            .iter()
            .filter(|l| l.starts_with("Story found"))
            .count();
        assert_eq!(count, 1);
    }

    fn observe_in(s: &mut Store, g: u64, p: &Page, now: u64) {
        assert!(s.observe(g, p, now));
    }

    #[test]
    fn poll_stops_once_fic_is_seen() {
        let mut s = Store::new();
        ao3(&mut s, 0);
        let g = s.start_page();
        assert!(s.poll_wanted(g));
        observe_in(&mut s, g, &page(Kind::Check), 1);
        assert!(s.poll_wanted(g));
        observe_in(&mut s, g, &fic(1, Some(1), None), 2);
        assert!(!s.poll_wanted(g));
    }

    #[test]
    fn timeout_finishes_a_waiting_row_once() {
        let mut s = Store::new();
        ao3(&mut s, 0);
        let g = s.start_page();
        observe_in(&mut s, g, &page(Kind::Login), 1);
        s.timed_out(g);
        s.timed_out(g);
        let lines = texts(&s);
        assert_eq!(lines.iter().filter(|l| *l == LINE_TIMEOUT).count(), 1);
        assert_eq!(lines.last().unwrap(), FINAL_NO);
    }

    #[test]
    fn jump_note_is_added_once_per_row() {
        let mut s = Store::new();
        ao3(&mut s, 0);
        assert!(s.note_jump());
        assert!(!s.note_jump());
        let count = texts(&s).iter().filter(|l| *l == LINE_JUMP).count();
        assert_eq!(count, 1);
        ao3(&mut s, 5);
        assert!(s.note_jump(), "a new row gets its own note");
    }

    #[test]
    fn download_gate_needs_a_press_within_sixty_seconds_and_a_good_url() {
        let mut s = Store::new();
        let id = ao3(&mut s, 0);
        let g = s.start_page();
        observe_in(
            &mut s,
            g,
            &fic(
                1,
                Some(1),
                Some("https://archiveofourown.org/downloads/1/a.epub"),
            ),
            1,
        );
        let good = Url::parse("https://archiveofourown.org/downloads/1/a.epub").unwrap();
        assert_eq!(s.gate_download(&good, 5), None, "no press yet");
        s.press_download(id, 1_000).unwrap();
        assert_eq!(
            s.gate_download(
                &Url::parse("https://archiveofourown.org/works/1").unwrap(),
                2_000
            ),
            None,
            "not an EPUB"
        );
        assert_eq!(
            s.gate_download(&good, 1_000 + DOWNLOAD_WINDOW_MS),
            None,
            "expired"
        );
        s.press_download(id, 100_000).unwrap();
        assert_eq!(s.gate_download(&good, 130_000), Some(id));
        assert_eq!(
            s.gate_download(&good, 130_001),
            None,
            "one press, one download"
        );
    }

    #[test]
    fn one_download_at_a_time() {
        let mut s = Store::new();
        let id = ao3(&mut s, 0);
        let g = s.start_page();
        observe_in(
            &mut s,
            g,
            &fic(
                1,
                Some(1),
                Some("https://archiveofourown.org/downloads/1/a.epub"),
            ),
            1,
        );
        let good = Url::parse("https://archiveofourown.org/downloads/1/a.epub").unwrap();
        s.press_download(id, 10).unwrap();
        assert_eq!(s.gate_download(&good, 20), Some(id));
        s.press_download(id, 30).unwrap();
        assert_eq!(s.gate_download(&good, 40), None);
        s.finish_download(Download::Failed("test"));
        assert_eq!(s.gate_download(&good, 50), Some(id));
    }

    #[test]
    fn download_results_read_plainly() {
        let mut s = Store::new();
        let id = ao3(&mut s, 0);
        let g = s.start_page();
        observe_in(
            &mut s,
            g,
            &fic(
                1,
                Some(1),
                Some("https://archiveofourown.org/downloads/1/a.epub"),
            ),
            1,
        );
        let good = Url::parse("https://archiveofourown.org/downloads/1/a.epub").unwrap();
        s.press_download(id, 10).unwrap();
        s.gate_download(&good, 20);
        s.finish_download(Download::Cleaned { cut: 4, review: 2 });
        assert!(texts(&s)
            .contains(&"EPUB downloaded and cleaned: 4 notes cut, 2 to review.".to_string()));
        s.press_download(id, 100).unwrap();
        s.gate_download(&good, 110);
        s.finish_download(Download::Failed("The file was not a readable EPUB."));
        assert!(texts(&s).contains(
            &"The download did not finish. The file was not a readable EPUB.".to_string()
        ));
    }

    #[test]
    fn no_download_button_without_a_fic_epub() {
        let mut s = Store::new();
        let id = ao3(&mut s, 0);
        let g = s.start_page();
        observe_in(&mut s, g, &fic(1, Some(1), None), 1);
        assert!(!s.views()[0].can_download);
        assert!(s.press_download(id, 2).is_err());
    }

    #[test]
    fn ff_next_chapter_is_offered_only_when_there_is_one() {
        let mut s = Store::new();
        let id = ff(&mut s, 0);
        let g = s.start_page();
        observe_in(&mut s, g, &fic(100, Some(3), None), 1);
        assert!(s.views()[0].can_next);
        let (host, number, next) = s.press_next(id, 2).unwrap();
        assert_eq!(
            (host.as_str(), number.as_str(), next),
            ("www.fanfiction.net", "99", 2)
        );
        let g = s.generation;
        observe_in(&mut s, g, &fic(250, Some(3), None), 3);
        assert_eq!(texts(&s).last().unwrap(), "Chapter 2 opened: 250 words.");
        assert!(s.views()[0].can_next);
        let g = s.start_page();
        observe_in(&mut s, g, &fic(1, Some(3), None), 4);
        s.press_next(id, 5).unwrap();
        let g = s.generation;
        observe_in(&mut s, g, &fic(9, Some(3), None), 6);
        assert!(!s.views()[0].can_next, "chapter 3 of 3 has no next");
        assert!(s.press_next(id, 7).is_err());
    }

    #[test]
    fn next_chapter_shows_the_state_it_got_when_not_a_fic() {
        let mut s = Store::new();
        let id = ff(&mut s, 0);
        let g = s.start_page();
        observe_in(&mut s, g, &fic(100, Some(2), None), 1);
        s.press_next(id, 2).unwrap();
        let g = s.generation;
        observe_in(&mut s, g, &page(Kind::Blocked), 3);
        assert!(texts(&s).contains(&LINE_BLOCKED.to_string()));
        assert!(!texts(&s).iter().any(|l| l.starts_with("Chapter 2 opened")));
    }

    #[test]
    fn single_chapter_ff_fic_has_no_next_button() {
        let mut s = Store::new();
        ff(&mut s, 0);
        let g = s.start_page();
        observe_in(&mut s, g, &fic(100, None, None), 1);
        assert!(!s.views()[0].can_next);
    }

    #[test]
    fn results_text_has_versions_and_lines_but_no_addresses() {
        let mut s = Store::new();
        ao3(&mut s, 0);
        let g = s.start_page();
        observe_in(&mut s, g, &fic(12, Some(1), None), 1);
        let text = s.results_text("0.1.0", "123.4");
        assert!(text.contains("0.1.0"));
        assert!(text.contains("123.4"));
        assert!(text.contains("Site: AO3"));
        assert!(text.contains("Fic number: 42"));
        assert!(text.contains("- Works"));
        assert!(!text.contains("http"));
    }

    #[test]
    fn list_is_newest_first_and_capped() {
        let mut s = Store::new();
        for i in 0..(ROW_LIMIT as u64 + 5) {
            ao3(&mut s, i);
        }
        let views = s.views();
        assert_eq!(views.len(), ROW_LIMIT);
        assert_eq!(views[0].id, ROW_LIMIT as u64 + 5);
    }
}
