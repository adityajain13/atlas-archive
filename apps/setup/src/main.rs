//! The installer window. The app's standard setup is inside this program and does the work
//! without a window of its own; this one shows the choices and then sets up the shortcuts.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const NAME: &str = "Fanfiction Archive";
const APP_EXE: &str = "atlas-archive.exe";
static APP_SETUP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app-setup.exe"));

#[derive(Serialize)]
struct Facts {
    folder: String,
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
    Facts {
        folder: now
            .unwrap_or_else(system::usual_folder)
            .to_string_lossy()
            .into_owned(),
        installed,
        // A first install gets the Start menu shortcut. An update keeps what is there.
        start_menu: !installed || system::start_menu_link().is_some_and(|l| l.exists()),
        desktop: installed && system::desktop_link().is_some_and(|l| l.exists()),
        with_windows: system::starts_with_windows(),
    }
}

/// The folder the person picked, with the app's name added when they picked its parent.
#[tauri::command]
async fn pick_folder(now: String) -> Option<String> {
    let picked = system::ask_folder(Path::new(&now))?;
    let own = picked
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(NAME));
    let folder = if own { picked } else { picked.join(NAME) };
    Some(folder.to_string_lossy().into_owned())
}

#[tauri::command]
async fn install(choices: Choices) -> Result<(), String> {
    let folder = PathBuf::from(choices.folder.trim());
    if !folder.is_absolute() {
        return Err("Choose a folder, such as one on your C: drive.".into());
    }
    if APP_SETUP.is_empty() {
        return Err("This installer has no app inside. Download it again.".into());
    }
    system::run_setup(APP_SETUP, &folder)?;
    let exe = folder.join(APP_EXE);
    if !exe.exists() {
        return Err("The app did not arrive in that folder. Try another folder.".into());
    }
    let links = [
        (system::start_menu_link(), choices.start_menu),
        (system::desktop_link(), choices.desktop),
    ];
    for (link, wanted) in links {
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
    })
}

/// Closes the window, and opens the app when asked to.
#[tauri::command]
async fn finish(app: AppHandle, open: Option<String>) {
    if let Some(folder) = open {
        let _ = std::process::Command::new(Path::new(&folder).join(APP_EXE)).spawn();
    }
    app.exit(0);
}

fn main() {
    let built = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            facts,
            pick_folder,
            install,
            finish
        ])
        .setup(|app| {
            // Its own folder in temp, so nothing of the installer stays behind in the person's profile.
            let data = std::env::temp_dir().join("fanfiction-archive-setup");
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Install Fanfiction Archive")
                .inner_size(820.0, 520.0)
                .resizable(false)
                .maximizable(false)
                .decorations(false)
                .center()
                .data_directory(data)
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
        Ok(app) => app.run(|app, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                let _ = app.get_webview_window("main").map(|w| w.hide());
            }
        }),
        // No WebView2 on this PC: the standard setup has its own window and brings WebView2 along.
        Err(_) => {
            let _ = system::run_setup_with_window(APP_SETUP);
        }
    }
}

#[cfg(windows)]
mod system {
    use super::{APP_EXE, NAME};
    use std::io;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;

    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const NO_WINDOW: u32 = 0x0800_0000;

    fn env_folder(name: &str) -> Option<PathBuf> {
        std::env::var_os(name).map(PathBuf::from)
    }

    pub fn usual_folder() -> PathBuf {
        env_folder("LOCALAPPDATA").unwrap_or_default().join(NAME)
    }

    pub fn installed_in() -> Option<PathBuf> {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(format!(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{NAME}"
            ))
            .ok()?;
        let folder: String = key.get_value("InstallLocation").ok()?;
        let folder = PathBuf::from(folder.trim_matches('"'));
        folder.join(APP_EXE).exists().then_some(folder)
    }

    /// Straight in the Start menu, not in a folder of its own.
    pub fn start_menu_link() -> Option<PathBuf> {
        Some(
            env_folder("APPDATA")?
                .join("Microsoft\\Windows\\Start Menu\\Programs")
                .join(format!("{NAME}.lnk")),
        )
    }

    /// The desktop can live in OneDrive, so Windows is asked where it is.
    pub fn desktop_link() -> Option<PathBuf> {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders",
            )
            .ok()?;
        let raw: String = key.get_value("Desktop").ok()?;
        let profile = std::env::var("USERPROFILE").ok()?;
        let one_drive = std::env::var("OneDrive").unwrap_or_default();
        let folder = raw
            .replace("%USERPROFILE%", &profile)
            .replace("%OneDrive%", &one_drive);
        Some(PathBuf::from(folder).join(format!("{NAME}.lnk")))
    }

    pub fn starts_with_windows() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(RUN)
            .and_then(|k| k.get_value::<String, _>(NAME))
            .is_ok()
    }

    /// The same entry the app's own switch writes, so the two agree.
    pub fn start_with_windows(exe: &Path, on: bool) -> io::Result<()> {
        // A new Windows account does not have this key yet.
        let (key, _) =
            RegKey::predef(HKEY_CURRENT_USER).create_subkey_with_flags(RUN, KEY_SET_VALUE)?;
        if on {
            return key.set_value(NAME, &format!("{} --hidden", exe.display()));
        }
        match key.delete_value(NAME) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    pub fn ask_folder(now: &Path) -> Option<PathBuf> {
        let near = now.ancestors().find(|p| p.is_dir()).unwrap_or(now);
        rfd::FileDialog::new()
            .set_title("Where should Fanfiction Archive go?")
            .set_directory(near)
            .pick_folder()
    }

    fn unpack(setup: &[u8]) -> io::Result<PathBuf> {
        let file = std::env::temp_dir().join(format!("{NAME} files {}.exe", std::process::id()));
        std::fs::write(&file, setup)?;
        Ok(file)
    }

    pub fn run_setup(setup: &[u8], folder: &Path) -> Result<(), String> {
        let file = unpack(setup).map_err(|e| format!("The files could not be unpacked: {e}"))?;
        // Quiet, and no shortcuts of its own. The folder must come last and without quotes.
        let done = std::process::Command::new(&file)
            .args(["/S", "/NS"])
            .raw_arg(format!("/D={}", folder.display()))
            .creation_flags(NO_WINDOW)
            .status();
        let _ = std::fs::remove_file(&file);
        match done {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!(
                "Windows stopped the install (code {}). Close Fanfiction Archive if it is open, then try again.",
                s.code().unwrap_or(-1)
            )),
            Err(e) => Err(format!("The install could not start: {e}")),
        }
    }

    pub fn run_setup_with_window(setup: &[u8]) -> io::Result<()> {
        let file = unpack(setup)?;
        std::process::Command::new(&file).status()?;
        std::fs::remove_file(&file)
    }

    pub fn make_link(link: &Path, exe: &Path) -> Result<(), String> {
        let make = || -> windows::core::Result<()> {
            // SAFETY: plain COM calls on interfaces made here, on a thread set up for them.
            unsafe {
                let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                shell.SetPath(&HSTRING::from(exe))?;
                if let Some(folder) = exe.parent() {
                    shell.SetWorkingDirectory(&HSTRING::from(folder))?;
                }
                shell.SetDescription(&HSTRING::from(NAME))?;
                shell
                    .cast::<IPersistFile>()?
                    .Save(&HSTRING::from(link), true)
            }
        };
        // SAFETY: paired calls on this thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let made = make();
            CoUninitialize();
            made.map_err(|e| e.message())
        }
    }
}

/// Only so the window can be opened and looked at on other systems.
#[cfg(not(windows))]
mod system {
    use std::io;
    use std::path::{Path, PathBuf};

    pub fn usual_folder() -> PathBuf {
        PathBuf::from("/tmp").join(super::NAME)
    }
    pub fn installed_in() -> Option<PathBuf> {
        None
    }
    pub fn start_menu_link() -> Option<PathBuf> {
        None
    }
    pub fn desktop_link() -> Option<PathBuf> {
        None
    }
    pub fn starts_with_windows() -> bool {
        false
    }
    pub fn start_with_windows(_: &Path, _: bool) -> io::Result<()> {
        Ok(())
    }
    pub fn ask_folder(_: &Path) -> Option<PathBuf> {
        None
    }
    pub fn run_setup(_: &[u8], _: &Path) -> Result<(), String> {
        Err("The installer only works on Windows.".into())
    }
    pub fn run_setup_with_window(_: &[u8]) -> io::Result<()> {
        Ok(())
    }
    pub fn make_link(_: &Path, _: &Path) -> Result<(), String> {
        Ok(())
    }
}
