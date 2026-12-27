//! Keeping fics current, from the app side. The app reads each page in the site window and
//! hands the markup here. Rust reads the page and tells the library what it found. FF.net
//! pages for new chapters are kept as they arrive, so a closed app picks them up again.
//! Blocking work runs off the UI thread.

use crate::{blocking, changed, AppState};
use archive_fetch::{ao3, epub, ffnet, saved, Pacer, Site};
use archive_library::checks::{CheckResult, DueCheck, Fill};
use archive_library::Library;
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, State};

/// How long a site waits after a block, a failed check, a login or a timeout.
const REST: Duration = Duration::from_secs(6 * 3600);
/// Saved FF.net pages older than this are started again.
const SAVED_FOR: u64 = 7 * 86_400;

/// Per-app state for checks: where saved pages go, the pacing of FF.net pages, and the
/// sites that are resting.
pub struct CheckState {
    root: PathBuf,
    pacer: Pacer,
    rest: HashMap<&'static str, Instant>,
}

impl CheckState {
    pub fn new(root: PathBuf, seed: u64) -> CheckState {
        CheckState {
            root,
            pacer: Pacer::new(seed),
            rest: HashMap::new(),
        }
    }
}

/// What a check ended with.
#[derive(Debug, Clone, Serialize)]
pub struct CheckDone {
    pub result: &'static str,
    pub added: usize,
}

/// The next step of a check: a page to load, or the result.
#[derive(Debug, Clone, Serialize)]
pub struct CheckStep {
    pub next_url: Option<String>,
    pub wait_ms: u64,
    pub done: Option<CheckDone>,
}

impl CheckStep {
    fn done(result: CheckResult) -> CheckStep {
        CheckStep {
            next_url: None,
            wait_ms: 0,
            done: Some(CheckDone {
                result: result.code(),
                added: result.added(),
            }),
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn resting(checks: &Mutex<CheckState>) -> Vec<&'static str> {
    let now = Instant::now();
    let st = checks.lock().unwrap_or_else(|e| e.into_inner());
    st.rest
        .iter()
        .filter(|(_, until)| **until > now)
        .map(|(site, _)| *site)
        .collect()
}

/// The books due for a check now, with the sites that are resting left out.
#[tauri::command]
pub async fn checks_due(state: State<'_, AppState>, paired: bool) -> Result<Vec<DueCheck>, String> {
    let lib = state.lib.clone();
    let checks = state.checks.clone();
    blocking(move || {
        let rest = resting(&checks);
        let due = lib
            .checks_due(cfg!(desktop), paired)
            .map_err(|e| e.to_string())?;
        Ok(due
            .into_iter()
            .filter(|d| !rest.iter().any(|s| *s == d.site))
            .collect())
    })
    .await
}

/// The page to check one book with.
#[tauri::command]
pub async fn check_now(state: State<'_, AppState>, fic_id: i64) -> Result<DueCheck, String> {
    let lib = state.lib.clone();
    blocking(move || lib.check_now(fic_id).map_err(|e| e.to_string())).await
}

/// Hands over the markup of a page the check asked for. Answers the next page, or the result.
#[tauri::command]
pub async fn check_page(
    app: AppHandle,
    state: State<'_, AppState>,
    fic_id: i64,
    page_url: String,
    html: String,
) -> Result<CheckStep, String> {
    let lib = state.lib.clone();
    let checks = state.checks.clone();
    let step = blocking(move || run_page(&lib, &checks, fic_id, &page_url, &html)).await?;
    if let Some(done) = &step.done {
        if done.result == "filled" || done.result == "added" {
            changed(&app);
        }
    }
    Ok(step)
}

/// Records why a check could not read its page.
#[tauri::command]
pub async fn check_failed(
    app: AppHandle,
    state: State<'_, AppState>,
    fic_id: i64,
    reason: String,
) -> Result<(), String> {
    let lib = state.lib.clone();
    let checks = state.checks.clone();
    let gone = reason == "missing";
    blocking(move || {
        match reason.as_str() {
            "missing" => lib.check_missing(fic_id).map_err(|e| e.to_string())?,
            "blocked" | "check" | "login" | "timeout" => {
                // Nothing is written for these: the site rests for a while, in memory only.
                let due = lib.check_now(fic_id).map_err(|e| e.to_string())?;
                let site = if due.site == "ao3" { "ao3" } else { "ffnet" };
                let mut st = checks.lock().unwrap_or_else(|e| e.into_inner());
                st.rest.insert(site, Instant::now() + REST);
            }
            _ => return Err("That reason is not known to the checks.".to_string()),
        }
        Ok(())
    })
    .await?;
    if gone {
        changed(&app);
    }
    Ok(())
}

/// Reads one page for a check and works out the next step.
fn run_page(
    lib: &Library,
    checks: &Mutex<CheckState>,
    fic_id: i64,
    page_url: &str,
    html: &str,
) -> Result<CheckStep, String> {
    let due = lib.check_now(fic_id).map_err(|e| e.to_string())?;
    if due.site == "ao3" {
        return Ok(ao3_step(lib, fic_id, &due, html));
    }
    ffnet_step(lib, checks, fic_id, &due, page_url, html)
}

fn ao3_step(lib: &Library, fic_id: i64, due: &DueCheck, html: &str) -> CheckStep {
    let Some(number) = number_in(&due.url, "/works/") else {
        return CheckStep::done(CheckResult::Cannot);
    };
    let Ok(fic) = ao3::parse(html, &number) else {
        return CheckStep::done(CheckResult::Cannot);
    };
    let Ok(bytes) = epub::build(&fic, &epub::iso_time(now_secs())) else {
        return CheckStep::done(CheckResult::Cannot);
    };
    match lib.check_ao3(fic_id, &bytes) {
        Ok(result) => CheckStep::done(result),
        Err(_) => CheckStep::done(CheckResult::Cannot),
    }
}

/// FF.net: the first page is our last chapter. Newer chapters are kept page by page under
/// the checks folder. When all of them are in, they are added to the book at once.
fn ffnet_step(
    lib: &Library,
    checks: &Mutex<CheckState>,
    fic_id: i64,
    due: &DueCheck,
    _page_url: &str,
    html: &str,
) -> Result<CheckStep, String> {
    let Some(number) = number_in(&due.url, "/s/") else {
        return Ok(CheckStep::done(CheckResult::Cannot));
    };
    let Some(count) = due
        .url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .and_then(|c| c.parse::<u32>().ok())
    else {
        return Ok(CheckStep::done(CheckResult::Cannot));
    };
    let Ok(page) = ffnet::parse(html) else {
        return Ok(CheckStep::done(CheckResult::Cannot));
    };
    let fill = Fill::from_page(
        page.facts.status.as_deref(),
        page.summary.clone(),
        page.facts.updated.clone(),
    );
    let key = format!("ffnet-{number}");
    let (root, now) = {
        let st = checks.lock().unwrap_or_else(|e| e.into_inner());
        (st.root.clone(), now_secs())
    };
    let selected = page.selected;
    let total = page.total.max(count);

    if selected == count {
        if let Ok(Some(old)) = saved::load(&root, &key) {
            if now.saturating_sub(old.created_unix) > SAVED_FOR {
                let _ = saved::remove(&root, &key);
            }
        }
        if total <= count {
            // Nothing new. Check our last chapter and fill the gaps; that closes the check.
            let _ = saved::remove(&root, &key);
            let r = lib
                .check_ffnet(fic_id, &page.story_text, &[], &fill)
                .map_err(|e| e.to_string())?;
            return Ok(CheckStep::done(r));
        }
        if !lib
            .page_is_last_chapter(fic_id, &page.story_text)
            .map_err(|e| e.to_string())?
        {
            // Our last chapter is not where we left it. Record it and stop.
            let _ = saved::remove(&root, &key);
            let r = lib
                .check_ffnet(fic_id, &page.story_text, &[], &fill)
                .map_err(|e| e.to_string())?;
            return Ok(CheckStep::done(r));
        }
        saved::write_page(&root, &key, count, html)?;
        saved::write_meta(
            &root,
            &saved::Saved {
                key: key.clone(),
                site: Site::Ffnet,
                number: number.clone(),
                created_unix: now,
                total: Some(total),
                title: Some(page.title.clone()),
                pages: Vec::new(),
            },
        )?;
        lib.fill_facts(fic_id, &fill).map_err(|e| e.to_string())?;
    } else {
        // A later chapter. Only one we are waiting for is kept.
        if selected <= count || selected > total {
            return Ok(CheckStep::done(CheckResult::Cannot));
        }
        saved::write_page(&root, &key, selected, html)?;
    }

    let have = |n: u32| saved::read_page(&root, &key, n).is_ok();
    let Some(next) = (count + 1..=total).find(|n| !have(*n)) else {
        // Every newer chapter is in. Add them after our last chapter, in order.
        let first = saved::read_page(&root, &key, count)?;
        let first = ffnet::parse(&first)?;
        let mut added = Vec::new();
        for n in count + 1..=total {
            let page = ffnet::parse(&saved::read_page(&root, &key, n)?)?;
            let title = page
                .heading
                .clone()
                .unwrap_or_else(|| format!("Chapter {n}"));
            added.push((title, page.story));
        }
        let r = lib
            .check_ffnet(fic_id, &first.story_text, &added, &fill)
            .map_err(|e| e.to_string())?;
        let _ = saved::remove(&root, &key);
        return Ok(CheckStep::done(r));
    };
    let wait_ms = {
        let mut st = checks.lock().unwrap_or_else(|e| e.into_inner());
        st.pacer.between_pages_wait(Site::Ffnet, Instant::now())
    };
    Ok(CheckStep {
        next_url: Some(archive_library::checks::ffnet_url(&number, next as usize)),
        wait_ms,
        done: None,
    })
}

/// The number that follows `marker` in a URL, such as the work number after "/works/".
fn number_in(url: &str, marker: &str) -> Option<String> {
    let rest = url.split_once(marker)?.1;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!digits.is_empty()).then_some(digits)
}

/// Tells the screen that the steady clock has ticked, so it can look for due checks.
pub fn tick(app: &AppHandle) {
    let _ = app.emit("checks-tick", json!({}));
}

/// Starts the steady clock on the PC: once 20 seconds after start, then every 10 minutes.
pub fn start_clock(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        tick(&app);
        loop {
            std::thread::sleep(Duration::from_secs(600));
            tick(&app);
        }
    });
}

/// The check state, shared with the commands.
pub type Shared = Arc<Mutex<CheckState>>;

#[cfg(test)]
mod tests {
    //! Pages of invented FF.net stories, run through the same steps the app uses.
    use super::*;
    use archive_fetch::story::{Chapter, Facts, Fic};
    use std::path::Path;
    use std::sync::atomic::AtomicBool;

    const ONE: &str = "Mara lit the lamp at the quay and watched the boats come in slowly.";
    const TWO: &str = "The ledger had a second page, and Ila read every line of it aloud.";
    const THREE: &str = "By morning the tide had taken the stones and left the gulls behind.";
    const FOUR: &str = "Nobody on the pier could say who had written the last entry down.";
    const FIVE: &str = "Brandt put the pen away and walked home along the wet grey boards.";

    struct Dir(PathBuf);

    impl Dir {
        fn new(tag: &str) -> Dir {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!("atlas-checks-{tag}-{nanos}"));
            std::fs::create_dir_all(&path).unwrap();
            Dir(path)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn story(number: &str, texts: &[&str]) -> Vec<u8> {
        let fic = Fic {
            site: Site::Ffnet,
            number: number.into(),
            source_url: format!("https://www.fanfiction.net/s/{number}/{}/", texts.len()),
            title: "Quay Ledger".into(),
            authors: vec!["Ila Brandt".into()],
            summary: None,
            work_start: Vec::new(),
            work_end: Vec::new(),
            facts: Facts::default(),
            chapters: texts
                .iter()
                .enumerate()
                .map(|(i, t)| Chapter {
                    heading: format!("Chapter {}: Part {}", i + 1, i + 1),
                    start: Vec::new(),
                    story: format!("<p>{t}</p>"),
                    story_text: t.to_string(),
                    end: Vec::new(),
                })
                .collect(),
        };
        archive_fetch::epub::build(&fic, "2026-12-01").expect("fixture builds")
    }

    fn import(lib: &Library, dir: &Path, bytes: &[u8]) -> i64 {
        let path = dir.join("book.epub");
        std::fs::write(&path, bytes).unwrap();
        let cancel = AtomicBool::new(false);
        let out = lib.import(1, &[path], &mut |_| {}, &cancel);
        match &out[0] {
            archive_library::ImportOutcome::Added { fic_id, .. } => *fic_id,
            other => panic!("the book did not import: {other:?}"),
        }
    }

    /// A full FF.net story page for chapter `selected` of `total`.
    fn page(selected: u32, total: u32, text: &str) -> String {
        let options: String = (1..=total)
            .map(|n| {
                let sel = if n == selected { " selected" } else { "" };
                format!("<option value=\"{n}\"{sel}>{n}. Part {n}</option>")
            })
            .collect();
        format!(
            "<div id=\"profile_top\"><b class=\"xcontrast_txt\">Quay Ledger</b> <a href=\"/u/7/\">Ila Brandt</a><div class=\"xcontrast_txt\">A short summary.</div><span>Rated: Fiction  T - English - Romance - Words: 5 - Updated: Dec 1 - Complete</span></div><select id=\"chap_select\">{options}</select><div id=\"storytext\"><p>{text}</p></div>"
        )
    }

    fn url(n: u32) -> String {
        format!("https://www.fanfiction.net/s/6001/{n}/")
    }

    #[test]
    fn new_chapters_are_kept_page_by_page_and_resume_after_a_restart() {
        let dir = Dir::new("resume");
        let lib = Library::open(dir.0.join("library")).unwrap();
        let id = import(&lib, &dir.0, &story("6001", &[ONE, TWO]));
        let root = dir.0.join("checking");
        let checks = Mutex::new(CheckState::new(root.clone(), 7));

        // Our last chapter is the first page. Three newer chapters follow it.
        let step = run_page(&lib, &checks, id, &url(2), &page(2, 5, TWO)).unwrap();
        assert_eq!(step.next_url.as_deref(), Some(url(3).as_str()));
        assert!(
            (4_000..=7_000).contains(&step.wait_ms),
            "wait between FF.net pages"
        );
        let step = run_page(&lib, &checks, id, &url(3), &page(3, 5, THREE)).unwrap();
        assert_eq!(step.next_url.as_deref(), Some(url(4).as_str()));

        // The app is closed and opened again. The pages kept so far still count.
        let restarted = Mutex::new(CheckState::new(root.clone(), 9));
        let step = run_page(&lib, &restarted, id, &url(2), &page(2, 5, TWO)).unwrap();
        assert_eq!(
            step.next_url.as_deref(),
            Some(url(4).as_str()),
            "resumes at the first page not kept"
        );
        let step = run_page(&lib, &restarted, id, &url(4), &page(4, 5, FOUR)).unwrap();
        assert_eq!(step.next_url.as_deref(), Some(url(5).as_str()));
        let step = run_page(&lib, &restarted, id, &url(5), &page(5, 5, FIVE)).unwrap();
        let done = step.done.expect("the last page ends the check");
        assert_eq!((done.result, done.added), ("added", 3));

        let summary = lib
            .list_fics()
            .unwrap()
            .into_iter()
            .find(|f| f.id == id)
            .unwrap();
        assert_eq!(summary.new_chapters, 3);
        assert!(
            !root.join("ffnet-6001").exists(),
            "saved pages are cleared at the end"
        );
    }

    #[test]
    fn a_first_page_that_moved_is_cannot_and_adds_nothing() {
        let dir = Dir::new("moved");
        let lib = Library::open(dir.0.join("library")).unwrap();
        let id = import(&lib, &dir.0, &story("6001", &[ONE, TWO]));
        let checks = Mutex::new(CheckState::new(dir.0.join("checking"), 7));
        let other = "A completely different story about a bridge and a river at night.";
        let step = run_page(&lib, &checks, id, &url(2), &page(2, 5, other)).unwrap();
        assert_eq!(step.done.map(|d| d.result), Some("cannot"));
        assert!(step.next_url.is_none());
    }

    #[test]
    fn no_newer_chapters_closes_the_check_without_adding() {
        let dir = Dir::new("same");
        let lib = Library::open(dir.0.join("library")).unwrap();
        let id = import(&lib, &dir.0, &story("6001", &[ONE, TWO]));
        let checks = Mutex::new(CheckState::new(dir.0.join("checking"), 7));
        let step = run_page(&lib, &checks, id, &url(2), &page(2, 2, TWO)).unwrap();
        let done = step.done.expect("one page ends the check");
        assert!(
            done.result == "same" || done.result == "filled",
            "got {}",
            done.result
        );
        assert_eq!(done.added, 0);
    }
}
