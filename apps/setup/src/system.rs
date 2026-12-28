//! What differs per system. Only the Windows half is real.

#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use crate::files::{APP_EXE, REMOVER_EXE};
    use crate::NAME;
    use std::ffi::OsString;
    use std::io;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use windows::core::{w, Interface, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{
        IShellLinkW, ShellExecuteExW, ShellLink, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
        SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;

    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_ALLOWED: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
    const LISTED: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    /// What the first versions' installer kept.
    const FIRST_VERSIONS: &str = "Software\\adityajain\\Fanfiction Archive";
    const FIREFOX: &str = "Software\\Mozilla\\NativeMessagingHosts\\ca.adityajain.atlasarchive";
    const APP_ID: &str = "ca.adityajain.atlasarchive";
    const NO_WINDOW: u32 = 0x0800_0000;

    fn env_folder(name: &str) -> Option<PathBuf> {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    }

    fn mine() -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER)
    }

    pub fn usual_folder() -> PathBuf {
        env_folder("ProgramW6432")
            .or_else(|| env_folder("ProgramFiles"))
            .unwrap_or_else(|| PathBuf::from("C:\\Program Files"))
            .join(NAME)
    }

    pub fn installed_in() -> Option<PathBuf> {
        let key = mine().open_subkey(format!("{LISTED}\\{NAME}")).ok()?;
        let folder: String = key.get_value("InstallLocation").ok()?;
        let folder = PathBuf::from(folder.trim_matches('"').trim_end_matches('\\'));
        folder.join(APP_EXE).exists().then_some(folder)
    }

    /// The entry in Windows' list of installed apps.
    pub fn register(folder: &Path, version: &str, bytes: u64) -> io::Result<()> {
        let _ = mine().delete_subkey_all(FIRST_VERSIONS);
        let _ = mine().delete_subkey_all(format!("{LISTED}\\{NAME}"));
        let (key, _) = mine().create_subkey(format!("{LISTED}\\{NAME}"))?;
        let remover = format!("\"{}\"", folder.join(REMOVER_EXE).display());
        for (name, value) in [
            ("DisplayName", NAME.to_string()),
            ("DisplayVersion", version.to_string()),
            ("DisplayIcon", folder.join(APP_EXE).display().to_string()),
            ("Publisher", "Aditya Jain".to_string()),
            ("InstallLocation", folder.display().to_string()),
            ("QuietUninstallString", format!("{remover} /S")),
            ("UninstallString", remover),
        ] {
            key.set_value(name, &value)?;
        }
        key.set_value("EstimatedSize", &u32::try_from(bytes / 1024).unwrap_or(0))?;
        key.set_value("NoModify", &1u32)?;
        key.set_value("NoRepair", &1u32)
    }

    pub fn unregister() {
        for key in [
            format!("{LISTED}\\{NAME}"),
            FIRST_VERSIONS.to_string(),
            FIREFOX.to_string(),
        ] {
            let _ = mine().delete_subkey_all(key);
        }
        for list in [RUN, RUN_ALLOWED] {
            if let Ok(key) = mine().open_subkey_with_flags(list, KEY_SET_VALUE) {
                let _ = key.delete_value(NAME);
            }
        }
    }

    /// The library and the app's own cache. Only ever these two exact folders.
    pub fn delete_library() -> io::Result<()> {
        for base in ["APPDATA", "LOCALAPPDATA"] {
            let Some(folder) = env_folder(base).map(|b| b.join(APP_ID)) else {
                continue;
            };
            let mut left = 25;
            while folder.exists() {
                match std::fs::remove_dir_all(&folder) {
                    Err(e) if left == 0 => return Err(e),
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(200)),
                    Ok(()) => break,
                }
                left -= 1;
            }
        }
        Ok(())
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
        let key = mine()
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
        mine()
            .open_subkey(RUN)
            .and_then(|k| k.get_value::<String, _>(NAME))
            .is_ok()
    }

    /// The same entry the app's own switch writes, so the two agree. In quotes, because
    /// "Program Files" has a space in it.
    pub fn start_with_windows(exe: &Path, on: bool) -> io::Result<()> {
        // A new Windows account does not have this key yet.
        let (key, _) = mine().create_subkey_with_flags(RUN, KEY_SET_VALUE)?;
        if on {
            return key.set_value(NAME, &format!("\"{}\" --hidden", exe.display()));
        }
        match key.delete_value(NAME) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Only when the extension is in use: the app writes this file itself when it starts.
    pub fn point_firefox_to(exe: &Path) {
        let Some(file) = env_folder("APPDATA").map(|d| d.join(APP_ID).join("firefox.json")) else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&file) else {
            return;
        };
        let Ok(mut host) = serde_json::from_str::<serde_json::Value>(&text) else {
            return;
        };
        host["path"] = exe.to_string_lossy().into();
        if std::fs::write(&file, host.to_string()).is_ok() {
            if let Ok((key, _)) = mine().create_subkey(FIREFOX) {
                let _ = key.set_value("", &file.as_os_str());
            }
        }
    }

    pub fn ask_folder(now: &Path) -> Option<PathBuf> {
        let near = now.ancestors().find(|p| p.is_dir()).unwrap_or(now);
        rfd::FileDialog::new()
            .set_title("Where should Fanfiction Archive go?")
            .set_directory(near)
            .pick_folder()
    }

    pub fn ask(question: &str) -> bool {
        rfd::MessageDialog::new()
            .set_title(NAME)
            .set_description(question)
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            == rfd::MessageDialogResult::Yes
    }

    pub fn tell(what: &str) {
        rfd::MessageDialog::new()
            .set_title(NAME)
            .set_description(what)
            .show();
    }

    fn windows_tool(name: &str) -> PathBuf {
        env_folder("SystemRoot")
            .unwrap_or_else(|| PathBuf::from("C:\\Windows"))
            .join("System32")
            .join(name)
    }

    /// The library is safe when the app is closed like this: it only writes in whole steps.
    pub fn stop_app() {
        let _ = Command::new(windows_tool("taskkill.exe"))
            .args(["/F", "/IM", APP_EXE])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .status();
    }

    /// Runs this program once more, as administrator, with a small job, and waits for it.
    pub fn as_administrator(args: &[OsString]) -> Result<(), String> {
        const REFUSED: &str =
            "Windows needs your permission for that folder. Try again and choose Yes, or pick another folder.";
        let exe = HSTRING::from(
            std::env::current_exe()
                .map_err(|e| e.to_string())?
                .as_os_str(),
        );
        // A path cannot have a quote in it. One that ends in a backslash would escape the quote.
        let line: Vec<String> = args
            .iter()
            .map(|a| format!("\"{}\"", a.to_string_lossy().trim_end_matches('\\')))
            .collect();
        let line = HSTRING::from(line.join(" "));
        let mut job = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(line.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        // SAFETY: the strings live until after the call, and the handle is closed once.
        unsafe {
            if let Err(e) = ShellExecuteExW(&mut job) {
                return Err(if e.code() == ERROR_CANCELLED.to_hresult() {
                    REFUSED.into()
                } else {
                    format!("Windows could not ask for permission: {}", e.message())
                });
            }
            WaitForSingleObject(job.hProcess, INFINITE);
            let mut code = 1u32;
            let read = GetExitCodeProcess(job.hProcess, &mut code);
            let _ = CloseHandle(job.hProcess);
            if read.is_ok() && code == 0 {
                Ok(())
            } else {
                Err("The files in that folder could not be changed. Close Fanfiction Archive, then try again.".into())
            }
        }
    }

    /// Starts a copy of the uninstaller from temp, which can then delete the real one.
    pub fn go_on_from_temp() -> io::Result<()> {
        let me = std::env::current_exe()?;
        let folder = me.parent().ok_or(io::ErrorKind::NotFound)?;
        let work = crate::work_folder();
        std::fs::create_dir_all(&work)?;
        let copy = work.join(format!("Uninstall {NAME} {}.exe", std::process::id()));
        std::fs::copy(&me, &copy)?;
        Command::new(copy)
            .args(std::env::args_os().skip(1))
            .arg("--from")
            .arg(folder)
            .current_dir(std::env::temp_dir())
            .spawn()
            .map(|_| ())
    }

    /// Removes this program's own temp folder a few seconds after it has closed.
    pub fn sweep_temp(work: &Path) {
        if !work.exists() {
            return;
        }
        let _ = Command::new(windows_tool("cmd.exe"))
            .raw_arg(format!(
                "/D /S /C \"ping -n 5 127.0.0.1 >nul & rd /s /q \"{}\"\"",
                work.display()
            ))
            .current_dir(std::env::temp_dir())
            .creation_flags(NO_WINDOW)
            .spawn();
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
pub use other::*;

#[cfg(not(windows))]
mod other {
    use std::ffi::OsString;
    use std::io;
    use std::path::{Path, PathBuf};

    const ONLY_WINDOWS: &str = "The installer only works on Windows.";

    pub fn usual_folder() -> PathBuf {
        PathBuf::from("/opt").join(crate::NAME)
    }
    pub fn installed_in() -> Option<PathBuf> {
        None
    }
    pub fn register(_: &Path, _: &str, _: u64) -> io::Result<()> {
        Ok(())
    }
    pub fn unregister() {}
    pub fn delete_library() -> io::Result<()> {
        Ok(())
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
    pub fn point_firefox_to(_: &Path) {}
    pub fn ask_folder(_: &Path) -> Option<PathBuf> {
        None
    }
    pub fn ask(_: &str) -> bool {
        false
    }
    pub fn tell(what: &str) {
        eprintln!("{what}");
    }
    pub fn stop_app() {}
    pub fn as_administrator(_: &[OsString]) -> Result<(), String> {
        Err(ONLY_WINDOWS.into())
    }
    pub fn go_on_from_temp() -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub fn sweep_temp(_: &Path) {}
    pub fn make_link(_: &Path, _: &Path) -> Result<(), String> {
        Ok(())
    }
}
