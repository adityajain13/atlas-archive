//! The Firefox extension's way in. Firefox starts this program itself and talks to it over
//! stdin and stdout (native messaging), so there is no open port, and Firefox lets only the
//! extension named here do it.
//!
//! That run has no window and ends when Firefox closes it. It answers two questions: which of
//! these links are already in the library, and add these links. Links to add are left in a
//! folder, and the app (started if needed) takes them from there.

use archive_fetch::{parse_link, FicRef};
use archive_library::{Library, Site};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// The only extension Firefox lets in.
pub const EXTENSION_ID: &str = "fanfiction-archive@adityajain.ca";
const HOST_NAME: &str = "ca.adityajain.atlasarchive";
/// Tells a running app that links are waiting.
pub const LINKS_ARG: &str = "--links";
const LINKS_DIR: &str = "links";
const MAX_MESSAGE: usize = 1024 * 1024;
/// Far more than one page or one window full of tabs holds.
const MAX_LINKS: usize = 500;

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Ask {
    Have { links: Vec<String> },
    Add { links: Vec<String> },
}

#[derive(Debug, Default, Serialize)]
struct Answer {
    ok: bool,
    /// For `have`: each link that is in the library, "here" or "removed".
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    have: BTreeMap<String, &'static str>,
    /// For `add`: how many links were fics.
    #[serde(skip_serializing_if = "Option::is_none")]
    added: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

pub fn started_by_browser() -> bool {
    std::env::args().skip(1).any(|a| a == EXTENSION_ID)
}

/// Answers until Firefox hangs up.
pub fn answer_browser() {
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    while let Ok(message) = read_message(&mut input) {
        let answer = match data_dir() {
            Some(data) => answer(&data, &message, &start_app),
            None => failed("The library folder was not found."),
        };
        let bytes = serde_json::to_vec(&answer).unwrap_or_default();
        if write_message(&mut output, &bytes).is_err() {
            return;
        }
    }
}

fn read_message(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    input.read_exact(&mut len)?;
    let len = u32::from_ne_bytes(len) as usize;
    if len > MAX_MESSAGE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut message = vec![0u8; len];
    input.read_exact(&mut message)?;
    Ok(message)
}

fn write_message(output: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    output.write_all(&(bytes.len() as u32).to_ne_bytes())?;
    output.write_all(bytes)?;
    output.flush()
}

fn failed(text: &str) -> Answer {
    Answer {
        error: Some(text.into()),
        ..Default::default()
    }
}

fn answer(data: &Path, message: &[u8], start: &dyn Fn() -> io::Result<()>) -> Answer {
    match serde_json::from_slice::<Ask>(message) {
        Ok(Ask::Have { links }) => have(data, &links),
        Ok(Ask::Add { links }) => add(data, &links, start),
        Err(_) => failed("Update Fanfiction Archive or its extension."),
    }
}

fn have(data: &Path, links: &[String]) -> Answer {
    let fics: Vec<(&String, FicRef)> = links
        .iter()
        .take(MAX_LINKS)
        .filter_map(|l| parse_link(l).ok().map(|f| (l, f)))
        .collect();
    let books: Vec<(Site, String)> = fics
        .iter()
        .map(|(_, f)| (crate::fetching::lib_site(f.site), f.number.clone()))
        .collect();
    match Library::known_in(data.join("library"), &books) {
        Ok(known) => Answer {
            ok: true,
            have: fics
                .iter()
                .zip(known)
                .filter_map(|((link, _), k)| {
                    k.map(|k| ((*link).clone(), if k.removed { "removed" } else { "here" }))
                })
                .collect(),
            ..Default::default()
        },
        Err(_) => failed("The library could not be read."),
    }
}

fn add(data: &Path, links: &[String], start: &dyn Fn() -> io::Result<()>) -> Answer {
    // Only the site and the number go on, never the text that came in.
    let mut urls: Vec<String> = Vec::new();
    for fic in links
        .iter()
        .take(MAX_LINKS)
        .filter_map(|l| parse_link(l).ok())
    {
        let url = fic.canonical_url();
        if !urls.contains(&url) {
            urls.push(url);
        }
    }
    if urls.is_empty() {
        return failed(archive_fetch::NOT_A_FIC_LINK);
    }
    if leave_links(data, &urls).is_err() {
        return failed("The link could not be saved.");
    }
    if start().is_err() {
        return failed(
            "Fanfiction Archive could not be started. Open it, and the fic is added then.",
        );
    }
    Answer {
        ok: true,
        added: Some(urls.len()),
        ..Default::default()
    }
}

/// Writes under another name first, so the app never takes half a file.
fn leave_links(data: &Path, urls: &[String]) -> io::Result<()> {
    let dir = data.join(LINKS_DIR);
    std::fs::create_dir_all(&dir)?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let name = format!("{nanos:024}-{}", std::process::id());
    let temp = dir.join(format!("{name}.part"));
    std::fs::write(&temp, urls.join("\n"))?;
    std::fs::rename(temp, dir.join(format!("{name}.txt")))
}

/// Takes the waiting links, oldest first, one per line.
fn take_waiting(data: &Path) -> String {
    let mut files: Vec<PathBuf> = std::fs::read_dir(data.join(LINKS_DIR))
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    let mut lines = Vec::new();
    for file in files {
        // Whoever moves the file away owns it, so two calls never both take it.
        let mine = file.with_extension("taken");
        if std::fs::rename(&file, &mine).is_ok() {
            lines.extend(std::fs::read_to_string(&mine));
            let _ = std::fs::remove_file(&mine);
        }
    }
    lines.join("\n")
}

/// The fic links the browser extension left, or nothing.
#[tauri::command]
pub async fn take_links(app: AppHandle) -> Result<String, String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || take_waiting(&data))
        .await
        .map_err(|e| e.to_string())
}

/// Whether the extension has ever sent a link.
pub fn in_use(app: &AppHandle) -> bool {
    app.path()
        .app_data_dir()
        .is_ok_and(|d| d.join(LINKS_DIR).exists())
}

/// The same folder Tauri gives the app. This run has no Tauri to ask.
fn data_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        match std::env::var_os("XDG_DATA_HOME") {
            Some(d) => PathBuf::from(d),
            None => PathBuf::from(std::env::var_os("HOME")?).join(".local/share"),
        }
    };
    Some(base.join(HOST_NAME))
}

/// Firefox ends every program in this run's group when it hangs up, so the app must not be in
/// it. Asking to leave the group is not enough: Windows can say yes and still end the app with
/// it. So the app is started as the desktop's child, the same as from the Start menu. Asking to
/// leave is only for a PC with no desktop shell running.
#[cfg(windows)]
fn start_app() -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    const DETACHED: u32 = 0x0000_0008;
    const OUT_OF_THE_GROUP: u32 = 0x0100_0000;
    start_from_desktop().or_else(|_| {
        quiet_command()?
            .creation_flags(DETACHED | OUT_OF_THE_GROUP)
            .spawn()
            .map(|_| ())
    })
}

#[cfg(not(windows))]
fn start_app() -> io::Result<()> {
    quiet_command()?.spawn().map(|_| ())
}

fn quiet_command() -> io::Result<std::process::Command> {
    let mut c = std::process::Command::new(std::env::current_exe()?);
    c.args(["--hidden", LINKS_ARG])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    Ok(c)
}

#[cfg(windows)]
fn start_from_desktop() -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Threading::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};

    let exe = std::env::current_exe()?;
    let mut line: Vec<u16> = "\"".encode_utf16().collect();
    line.extend(exe.as_os_str().encode_wide());
    line.extend(format!("\" --hidden {LINKS_ARG}\0").encode_utf16());

    // SAFETY: every pointer is to a live local, the attribute list is sized by the first call
    // and freed after use, and each handle that was opened is closed once.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(GetShellWindow(), &mut pid);
        if pid == 0 {
            return Err(io::ErrorKind::NotFound.into());
        }
        let desktop: HANDLE = OpenProcess(PROCESS_CREATE_PROCESS, 0, pid);
        if desktop.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut size = 0usize;
        InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size);
        let mut space = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
        let list: LPPROC_THREAD_ATTRIBUTE_LIST = space.as_mut_ptr().cast();
        let mut done = InitializeProcThreadAttributeList(list, 1, 0, &mut size);
        let mut problem = io::Error::last_os_error();
        if done != 0 {
            done = UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize,
                (&raw const desktop).cast(),
                std::mem::size_of::<HANDLE>(),
                null_mut(),
                null(),
            );
            if done != 0 {
                let mut start: STARTUPINFOEXW = std::mem::zeroed();
                start.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
                start.lpAttributeList = list;
                let mut made: PROCESS_INFORMATION = std::mem::zeroed();
                done = CreateProcessW(
                    null(),
                    line.as_mut_ptr(),
                    null(),
                    null(),
                    0,
                    EXTENDED_STARTUPINFO_PRESENT | DETACHED_PROCESS,
                    null(),
                    null(),
                    (&raw const start).cast(),
                    &mut made,
                );
                problem = io::Error::last_os_error();
                if done != 0 {
                    CloseHandle(made.hThread);
                    CloseHandle(made.hProcess);
                }
            } else {
                problem = io::Error::last_os_error();
            }
            DeleteProcThreadAttributeList(list);
        }
        CloseHandle(desktop);
        if done != 0 {
            Ok(())
        } else {
            Err(problem)
        }
    }
}

/// Tells Firefox where this program is. Runs at every start, so it stays right after a move.
pub fn register(data: &Path) -> io::Result<()> {
    let manifest = json!({
        "name": HOST_NAME,
        "description": "Fanfiction Archive",
        "path": std::env::current_exe()?,
        "type": "stdio",
        "allowed_extensions": [EXTENSION_ID],
    });
    let text = serde_json::to_string_pretty(&manifest)?;
    #[cfg(windows)]
    {
        let file = data.join("firefox.json");
        std::fs::create_dir_all(data)?;
        std::fs::write(&file, text)?;
        let (key, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(
            format!("Software\\Mozilla\\NativeMessagingHosts\\{HOST_NAME}"),
        )?;
        key.set_value("", &file.as_os_str())
    }
    #[cfg(not(windows))]
    {
        let _ = data;
        let home = std::env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?;
        let dir = PathBuf::from(home).join(".mozilla/native-messaging-hosts");
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join(format!("{HOST_NAME}.json")), text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn folder(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fa-browser-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn links_are_left_for_the_app_and_taken_once() {
        let d = folder("add");
        let started = Cell::new(0);
        let start = || {
            started.set(started.get() + 1);
            Ok(())
        };
        let ask = |links: &str| format!("{{\"kind\":\"add\",\"links\":[{links}]}}");
        let a = answer(
            &d,
            ask("\"https://www.fanfiction.net/s/12/3/A-Title\",\"https://www.fanfiction.net/s/12\",\"https://example.com/works/5\"").as_bytes(),
            &start,
        );
        assert_eq!((a.ok, a.added), (true, Some(1)));
        answer(
            &d,
            ask("\"https://archiveofourown.org/works/34/chapters/5\"").as_bytes(),
            &start,
        );
        assert_eq!(started.get(), 2);
        assert_eq!(
            take_waiting(&d),
            "https://www.fanfiction.net/s/12/1/\nhttps://archiveofourown.org/works/34?view_full_work=true&view_adult=true"
        );
        assert_eq!(take_waiting(&d), "");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_page_that_is_not_a_fic_starts_nothing() {
        let d = folder("none");
        let never = || -> io::Result<()> { panic!("must not start") };
        let a = answer(
            &d,
            br#"{"kind":"add","links":["https://example.com/","file:///etc/passwd"]}"#,
            &never,
        );
        assert!(!a.ok && a.error.is_some());
        assert!(!answer(&d, br#"{"kind":"run","links":[]}"#, &never).ok);
        assert!(!d.join(LINKS_DIR).exists());
        // No library yet: nothing is known, and none is made.
        let a = answer(
            &d,
            br#"{"kind":"have","links":["https://archiveofourown.org/works/1"]}"#,
            &never,
        );
        assert!(a.ok && a.have.is_empty());
        assert!(!d.join("library").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn messages_carry_their_length_and_huge_ones_are_refused() {
        let mut wire = Vec::new();
        write_message(&mut wire, b"{}").unwrap();
        assert_eq!(read_message(&mut wire.as_slice()).unwrap(), b"{}");
        let huge = u32::MAX.to_ne_bytes();
        assert!(read_message(&mut huge.as_slice()).is_err());
    }
}
