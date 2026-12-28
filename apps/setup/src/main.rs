#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The window that installs, updates, moves and uninstalls Fanfiction Archive.
//!
//! It runs as the person, never as administrator. Only when a folder such as Program Files
//! needs permission does it start itself once more as administrator, with one small job:
//! put the two files in that folder, or take them out (see `files.rs`).

mod files;
mod system;

use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const NAME: &str = "Fanfiction Archive";
const UNINSTALLER: bool = cfg!(uninstaller);

#[derive(Serialize)]
struct Folder {
    folder: String,
    /// Windows will ask for permission before anything is written there.
    asks: bool,
}

impl From<PathBuf> for Folder {
    fn from(p: PathBuf) -> Folder {
        Folder {
            asks: !files::can_write(&p),
            folder: p.to_string_lossy().into_owned(),
        }
    }
}

#[derive(Serialize)]
struct Facts {
    uninstaller: bool,
    version: &'static str,
    folder: Folder,
    /// Already installed: the window offers an update and shows what is set now.
    installed: bool,
    start_menu: bool,
    desktop: bool,
    with_windows: bool,
}

#[derive(Deserialize)]
struct Choices {
    folder: String,
    start_menu: bool,
    desktop: bool,
    with_windows: bool,
}

#[tauri::command]
async fn facts() -> Facts {
    let now = system::installed_in();
    let installed = now.is_some();
    let folder = match (UNINSTALLER, folder_after("--from")) {
        (true, Some(from)) => from,
        _ => now.unwrap_or_else(system::usual_folder),
    };
    Facts {
        uninstaller: UNINSTALLER,
        version: env!("CARGO_PKG_VERSION"),
        folder: folder.into(),
        installed,
        // A first install gets the Start menu shortcut. An update keeps what is there.
        start_menu: !installed || system::start_menu_link().is_some_and(|l| l.exists()),
        desktop: installed && system::desktop_link().is_some_and(|l| l.exists()),
        with_windows: system::starts_with_windows(),
    }
}

/// The folder the person picked, with the app's name added when they picked its parent.
#[tauri::command]
async fn pick_folder(now: String) -> Option<Folder> {
    Some(files::app_folder(system::ask_folder(Path::new(&now))?).into())
}

#[tauri::command]
async fn install(choices: Choices) -> Result<(), String> {
    put_in_place(&choices)
}

fn put_in_place(choices: &Choices) -> Result<(), String> {
    let folder = PathBuf::from(choices.folder.trim());
    if !folder.is_absolute() {
        return Err("Choose a folder, such as one on your C: drive.".into());
    }
    if files::APP.is_empty() {
        return Err("This installer has no app inside. Download it again.".into());
    }
    // A folder that was picked now, with the app still in another one: the app moves.
    let old = system::installed_in().filter(|o| !files::same_folder(o, &folder));
    system::stop_app();
    if files::can_write(&folder) {
        files::place(&folder)?;
    } else {
        system::as_administrator(&["--place".into(), folder.clone().into()])?;
    }
    let exe = folder.join(files::APP_EXE);
    if !exe.exists() {
        return Err("The app did not arrive in that folder. Try another folder.".into());
    }
    system::register(&folder, env!("CARGO_PKG_VERSION"), files::size())
        .map_err(|e| format!("The app is installed, but Windows could not list it: {e}"))?;
    if let Some(old) = old {
        // The new one is in place and listed, so a copy that stays behind is only untidy.
        let _ = take_out(&old);
    }
    for (link, wanted) in [
        (system::start_menu_link(), choices.start_menu),
        (system::desktop_link(), choices.desktop),
    ] {
        let Some(link) = link else { continue };
        if wanted {
            system::make_link(&link, &exe).map_err(|e| {
                format!("The app is installed, but a shortcut could not be made: {e}")
            })?;
        } else {
            let _ = std::fs::remove_file(link);
        }
    }
    system::start_with_windows(&exe, choices.with_windows).map_err(|e| {
        format!("The app is installed, but it could not be set to start with Windows: {e}")
    })?;
    // Firefox follows a move at once. Later starts of the app keep this right.
    system::point_firefox_to(&exe);
    Ok(())
}

fn take_out(folder: &Path) -> Result<(), String> {
    if files::can_write(folder) {
        files::clear(folder)
    } else {
        system::as_administrator(&["--clear".into(), folder.into()])
    }
}

#[tauri::command]
async fn uninstall(delete_library: bool) -> Result<(), String> {
    let folder = folder_after("--from")
        .or_else(system::installed_in)
        .ok_or("Fanfiction Archive is not installed any more.")?;
    take_away(&folder, delete_library)
}

fn take_away(folder: &Path, delete_library: bool) -> Result<(), String> {
    system::stop_app();
    if folder.join(files::APP_EXE).exists() || folder.join(files::REMOVER_EXE).exists() {
        take_out(folder)?;
    }
    for link in [system::start_menu_link(), system::desktop_link()]
        .into_iter()
        .flatten()
    {
        let _ = std::fs::remove_file(link);
    }
    system::unregister();
    if delete_library {
        system::delete_library()
            .map_err(|e| format!("The app is gone, but some of the library is still there: {e}"))?;
    }
    Ok(())
}

/// Closes the window, and opens the app when asked to.
#[tauri::command]
async fn finish(app: AppHandle, open: Option<String>) {
    if let Some(folder) = open {
        let _ = std::process::Command::new(Path::new(&folder).join(files::APP_EXE)).spawn();
    }
    app.exit(0);
}

fn args() -> Vec<OsString> {
    std::env::args_os().skip(1).collect()
}

fn folder_after(name: &str) -> Option<PathBuf> {
    let all = args();
    let at = all.iter().position(|a| a == name)?;
    all.get(at + 1).map(PathBuf::from)
}

/// Without a window: `/S`, and for an install `/D=folder` as the last argument.
fn quiet() -> Option<Result<(), String>> {
    let all = args();
    all.iter().find(|a| a.eq_ignore_ascii_case("/S"))?;
    if UNINSTALLER {
        let folder = folder_after("--from").or_else(system::installed_in)?;
        return Some(take_away(&folder, false));
    }
    let line: Vec<String> = all
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let asked = line.join(" ");
    let folder = match asked.split_once("/D=") {
        Some((_, f)) => PathBuf::from(f.trim().trim_matches('"')),
        None => system::installed_in().unwrap_or_else(system::usual_folder),
    };
    let was = system::installed_in().is_some();
    Some(put_in_place(&Choices {
        folder: folder.to_string_lossy().into_owned(),
        start_menu: !was || system::start_menu_link().is_some_and(|l| l.exists()),
        desktop: was && system::desktop_link().is_some_and(|l| l.exists()),
        with_windows: system::starts_with_windows(),
    }))
}

fn exit_with(done: Result<(), String>) -> ! {
    std::process::exit(match done {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("{why}");
            1
        }
    })
}

fn main() {
    // The administrator's part: one folder, then gone.
    if let Some(folder) = folder_after("--place") {
        exit_with(files::place(&folder));
    }
    if let Some(folder) = folder_after("--clear") {
        exit_with(files::clear(&folder));
    }
    // A program cannot delete its own file, so the uninstaller goes on from a copy in temp.
    if UNINSTALLER && folder_after("--from").is_none() && system::go_on_from_temp().is_ok() {
        return;
    }
    if let Some(done) = quiet() {
        system::sweep_temp(&work_folder());
        exit_with(done);
    }
    window();
    system::sweep_temp(&work_folder());
}

/// This program's own folder in temp, so nothing stays behind in the person's profile.
fn work_folder() -> PathBuf {
    std::env::temp_dir().join(if UNINSTALLER {
        "fanfiction-archive-uninstall"
    } else {
        "fanfiction-archive-setup"
    })
}

fn window() {
    let title = if UNINSTALLER {
        format!("Uninstall {NAME}")
    } else {
        format!("Install {NAME}")
    };
    let built = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            facts,
            pick_folder,
            install,
            uninstall,
            finish
        ])
        .setup(move |app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title(title)
                .inner_size(820.0, 520.0)
                .resizable(false)
                .maximizable(false)
                .decorations(false)
                .center()
                .data_directory(work_folder().join("window"))
                // Dark from the first moment. The page can take a few seconds the first time.
                .background_color(tauri::window::Color(15, 17, 16, 255))
                .on_page_load(|window, page| {
                    if let tauri::webview::PageLoadEvent::Finished = page.event() {
                        let _ = window.set_focus();
                    }
                })
                .always_on_top(true)
                .build()?;
            // In front of the browser or folder it was started from, then an ordinary window again.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(2));
                if let Some(window) = handle.get_webview_window("main") {
                    let _ = window.set_focus();
                    let _ = window.set_always_on_top(false);
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!());
    match built {
        Ok(app) => {
            app.run_return(|app, event| {
                if let tauri::RunEvent::ExitRequested { .. } = event {
                    let _ = app.get_webview_window("main").map(|w| w.hide());
                }
            });
        }
        // No WebView2 on this PC, so there is no window to show and the app would have none too.
        Err(_) if UNINSTALLER => {
            if system::ask(&format!("Uninstall {NAME}? Your library stays on this PC.")) {
                let done = folder_after("--from")
                    .or_else(system::installed_in)
                    .map_or(Ok(()), |f| take_away(&f, false));
                if let Err(why) = done {
                    system::tell(&why);
                }
            }
        }
        Err(_) => system::tell(
            "This PC is missing Microsoft Edge WebView2, a part of Windows this app needs. \
             Get it from Microsoft, then run this again.",
        ),
    }
}
