//! The Kobo, on the PC only. A thread looks for a Kobo every few seconds. When one is
//! plugged in, the live books are copied to it, and its reading state is read back into
//! the library. One writer at a time. A cancel stops between books.

use crate::{changed, AppState};
use archive_kobo::{Book, KoboReport};
use archive_library::{Library, LiveBook};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, State};

const POLL: Duration = Duration::from_secs(5);
/// A connected Kobo is checked again at most this often, for fics that arrived since.
const RECHECK: Duration = Duration::from_secs(5 * 60);
/// More than this many books, and more than half the list, would be removed: nothing is.
const MOST_THRESHOLD: usize = 5;
const UP_TO_DATE: &str = "Kobo is up to date. Eject it before you unplug.";
const DEFAULT_TIP: &str = "Fanfiction Archive";

#[derive(Debug, Clone, Serialize)]
pub struct KoboLast {
    at: String,
    written: usize,
    removed: usize,
    failed: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct KoboView {
    connected: bool,
    name: Option<String>,
    running: bool,
    done: usize,
    total: usize,
    last: Option<KoboLast>,
    problem: Option<String>,
}

#[derive(Default)]
struct Inner {
    root: Option<PathBuf>,
    running: bool,
    done: usize,
    total: usize,
    last: Option<KoboLast>,
    problem: Option<String>,
    /// Books in the library when the last sync began.
    synced_count: Option<usize>,
    synced_at: Option<Instant>,
}

/// Shared by the watch thread, the sync thread and the commands.
pub struct Shared {
    inner: Mutex<Inner>,
    cancel: AtomicBool,
}

impl Shared {
    pub fn new() -> Arc<Shared> {
        Arc::new(Shared {
            inner: Mutex::new(Inner::default()),
            cancel: AtomicBool::new(false),
        })
    }

    /// Asks a running copy to stop before the next book. Used on exit too.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    fn view(&self) -> KoboView {
        let i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        KoboView {
            connected: i.root.is_some(),
            name: i
                .root
                .as_ref()
                .and_then(|r| r.file_name())
                .map(|n| n.to_string_lossy().into_owned()),
            running: i.running,
            done: i.done,
            total: i.total,
            last: i.last.clone(),
            problem: i.problem.clone(),
        }
    }
}

fn tell(app: &AppHandle) {
    let _ = app.emit("kobo-changed", json!({}));
}

/// The tray tooltip shows the copy's progress, or that the Kobo can be ejected.
fn tooltip(app: &AppHandle, text: &str) {
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(text));
    }
}

/// Starts the thread that watches for a Kobo. Runs for the life of the app.
pub fn start_watch(app: AppHandle, lib: Arc<Library>, shared: Arc<Shared>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(POLL);
        let found = archive_kobo::find_kobos().into_iter().next();
        match found {
            None => {
                let was = {
                    let mut i = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let was = i.root.take().is_some();
                    i.synced_count = None;
                    i.synced_at = None;
                    i.problem = None;
                    was
                };
                if was {
                    // Unplugged mid-copy: stop before the next book.
                    shared.cancel();
                    tell(&app);
                    tooltip(&app, DEFAULT_TIP);
                }
            }
            Some(root) => {
                let fresh = {
                    let mut i = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if i.root.as_ref() == Some(&root) {
                        false
                    } else {
                        i.root = Some(root.clone());
                        i.synced_count = None;
                        i.synced_at = None;
                        true
                    }
                };
                if fresh {
                    tell(&app);
                }
                if fresh || due(&shared, &lib) {
                    let _ = start(&app, &lib, &shared, root);
                }
            }
        }
    });
}

/// A connected Kobo is synced once; then again only when the library has grown since.
fn due(shared: &Shared, lib: &Library) -> bool {
    let (running, synced_count, synced_at) = {
        let i = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        (i.running, i.synced_count, i.synced_at)
    };
    if running {
        return false;
    }
    match (synced_count, synced_at) {
        (Some(count), Some(at)) if at.elapsed() >= RECHECK => {
            lib.live_books().map(|b| b.len() != count).unwrap_or(false)
        }
        _ => false,
    }
}

/// Starts a copy to `root` unless one is running.
fn start(
    app: &AppHandle,
    lib: &Arc<Library>,
    shared: &Arc<Shared>,
    root: PathBuf,
) -> Result<(), String> {
    {
        let mut i = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        if i.running {
            return Ok(());
        }
        i.running = true;
        i.done = 0;
        i.total = 0;
        i.problem = None;
    }
    shared.cancel.store(false, Ordering::Relaxed);
    tell(app);
    let (app, lib, shared) = (app.clone(), lib.clone(), shared.clone());
    std::thread::spawn(move || {
        let outcome = copy(&app, &lib, &shared, &root);
        {
            let mut i = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            i.running = false;
            match outcome {
                Ok((report, count)) => {
                    i.synced_count = Some(count);
                    i.synced_at = Some(Instant::now());
                    if report.stopped.is_none() {
                        i.last = Some(KoboLast {
                            at: now_text(),
                            written: report.written,
                            removed: report.removed,
                            failed: report.failed.len(),
                        });
                    }
                }
                Err(e) => i.problem = Some(e),
            }
        }
        let problem = shared
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .problem
            .clone();
        // The reading state may have changed, so the library and its pages are told.
        changed(&app);
        tell(&app);
        match problem {
            Some(_) => tooltip(&app, DEFAULT_TIP),
            None => tooltip(&app, UP_TO_DATE),
        }
    });
    Ok(())
}

/// One copy: books out, reading state back. Returns the report and the library's count.
fn copy(
    app: &AppHandle,
    lib: &Library,
    shared: &Shared,
    root: &Path,
) -> Result<(KoboReport, usize), String> {
    let live = lib.live_books().map_err(|e| e.to_string())?;
    let books: Vec<Book> = live.iter().map(to_book).collect();
    let count = books.len();
    let (removed, listed) = archive_kobo::would_remove(root, &books);
    let mostly_gone = removed > MOST_THRESHOLD && removed * 2 > listed;
    let allow_removals = !books.is_empty() && !mostly_gone;
    if books.is_empty() && listed > 0 {
        set_problem(
            shared,
            "The library is empty, so nothing was removed from the Kobo.",
        );
    } else if mostly_gone {
        set_problem(
            shared,
            "Most fics on the Kobo are not in this library, so nothing was removed.",
        );
    }
    let progress = |done: usize, total: usize| {
        {
            let mut i = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            i.done = done;
            i.total = total;
        }
        tell(app);
        tooltip(app, &format!("Copying to your Kobo, {done} of {total}"));
    };
    let report = archive_kobo::sync(root, &books, allow_removals, &progress, &shared.cancel)
        .map_err(|e| e.to_string())?;
    // Read back whatever the device says, even after a cancel: it is already true.
    let ids: HashMap<String, i64> = live.iter().map(|b| (b.uid.clone(), b.fic_id)).collect();
    if apply_reading(lib, root, &ids)? {
        changed(app);
    }
    Ok((report, count))
}

fn set_problem(shared: &Shared, text: &str) {
    shared
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .problem = Some(text.to_string());
}

fn to_book(b: &LiveBook) -> Book {
    Book {
        uid: b.uid.clone(),
        title: b.title.clone(),
        author: b.author.clone(),
        fandoms: b.fandoms.clone(),
        clean: b.clean.clone(),
        version: b.version.clone(),
    }
}

/// Maps each file on the Kobo to the library book it came from, by the sync's list file.
fn file_owners(root: &Path) -> HashMap<String, String> {
    let path = root.join(archive_kobo::FOLDER).join(".archive.json");
    let Ok(bytes) = std::fs::read(path) else {
        return HashMap::new();
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return HashMap::new();
    };
    let mut out = HashMap::new();
    if let Some(books) = value.get("books").and_then(|b| b.as_object()) {
        for (uid, entry) in books {
            if let Some(file) = entry.get("file").and_then(|f| f.as_str()) {
                out.insert(file.to_string(), uid.clone());
            }
        }
    }
    out
}

/// Applies the device's reading state to the library. Returns true when a status changed.
fn apply_reading(lib: &Library, root: &Path, ids: &HashMap<String, i64>) -> Result<bool, String> {
    let reads = archive_kobo::reading_state(root).map_err(|e| e.to_string())?;
    let owners = file_owners(root);
    let mut changed_any = false;
    for r in reads {
        let Some(fic_id) = owners.get(&r.file).and_then(|uid| ids.get(uid)) else {
            continue;
        };
        let moved = lib
            .apply_device_reading(*fic_id, r.finished, r.percent > 0, r.last_read.as_deref())
            .map_err(|e| e.to_string())?;
        changed_any |= moved;
    }
    Ok(changed_any)
}

/// The time as text for the last-run line, in UTC.
fn now_text() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil date from a day count since 1970-01-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[tauri::command]
pub fn kobo_state(state: State<'_, AppState>) -> Result<KoboView, String> {
    Ok(state.kobo.view())
}

/// Copies now, when a Kobo is connected. Does nothing when a copy is already running.
#[tauri::command]
pub fn kobo_sync(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let root = {
        let i = state.kobo.inner.lock().unwrap_or_else(|e| e.into_inner());
        i.root.clone()
    }
    .ok_or_else(|| "No Kobo is connected.".to_string())?;
    let lib = state.lib.clone();
    let shared = state.kobo.clone();
    start(&app, &lib, &shared, root)
}

/// Stops a copy before the next book.
#[tauri::command]
pub fn kobo_cancel(state: State<'_, AppState>) -> Result<(), String> {
    state.kobo.cancel();
    Ok(())
}
