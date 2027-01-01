#[cfg(desktop)]
use std::sync::mpsc;
#[cfg(desktop)]
use std::time::Duration;
#[cfg(desktop)]
use tauri::webview::{DownloadEvent, NewWindowResponse};
#[cfg(desktop)]
use tauri::Url;
#[cfg(desktop)]
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// Opening and closing take turns, so that no page is opened in a window that is on its way out.
#[cfg(desktop)]
static TURN: tauri::async_runtime::Mutex<()> = tauri::async_runtime::Mutex::const_new(());
/// Label of the site window. It has no entry in any capability file.
#[cfg(desktop)]
const SITE_LABEL: &str = "site";
/// How long a page may take to answer the reader script.
#[cfg(desktop)]
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// The reader script: a function expression that returns the JSON string. It is called as `(script)()`.
#[cfg(desktop)]
const READ_SITE_JS: &str = include_str!("read_site.js");
/// The same for a person's own list of bookmarks or favourites.
#[cfg(desktop)]
const READ_LIST_JS: &str = include_str!("read_list.js");
#[cfg(not(desktop))]
const NOT_ON_PHONE: &str = "The site window is only available on the desktop app.";
#[cfg(desktop)]
const WINDOW_GONE: &str = "The site window is closed.";

/// The human check's own host. Its pages may load inside the site window.
#[cfg(desktop)]
const CHECK_HOST: &str = "challenges.cloudflare.com";
#[cfg(desktop)]
const AO3_DOMAIN: &str = "archiveofourown.org";
#[cfg(desktop)]
const FF_DOMAIN: &str = "fanfiction.net";

#[cfg(desktop)]
/// True when `host` is `domain` or one of its subdomains.
pub fn host_is(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

#[cfg(desktop)]
/// Pages the site window may open: https only, with no login or port, on AO3, FF.net or the
/// human check's host, subdomains included.
pub fn allowed_navigation(url: &Url) -> bool {
    let plain = url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none();
    if !plain {
        return false;
    }
    match url.host_str() {
        Some(host) => {
            host_is(host, AO3_DOMAIN) || host_is(host, FF_DOMAIN) || host_is(host, CHECK_HOST)
        }
        None => false,
    }
}

/// Opens a fic's page in the site window. The first call creates the window, hidden; later calls
/// navigate it. Only a fic on AO3 or FF.net, an FF.net author, or a person's own list is accepted, and the page opened is
/// the canonical one. Async, because on Windows making a window inside a plain command locks the app.
#[cfg(desktop)]
#[tauri::command]
pub async fn site_open(app: AppHandle, url: String) -> Result<(), String> {
    let page = match archive_fetch::author_page(&url).or_else(|| archive_fetch::list_page(&url)) {
        Some(page) => page,
        None => {
            let link = archive_fetch::parse_link(&url).map_err(String::from)?;
            link.page_url(link.chapter)
        }
    };
    let target = Url::parse(&page).map_err(|e| e.to_string())?;
    let _one = TURN.lock().await;
    if let Some(window) = app.get_webview_window(SITE_LABEL) {
        return window
            .navigate(target)
            .map_err(|e| format!("The site page could not be opened: {e}"));
    }
    let data = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("site-web");
    WebviewWindowBuilder::new(&app, SITE_LABEL, WebviewUrl::External(target))
        .title("Fanfiction Archive: site")
        .inner_size(1000.0, 800.0)
        .visible(false)
        .data_directory(data)
        .on_navigation(allowed_navigation)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, event| !matches!(event, DownloadEvent::Requested { .. }))
        .build()
        .map(|window| {
            close_on_ctrl_w(&window);
            start_ticks(app.clone());
        })
        .map_err(|e| format!("The site window could not be opened: {e}"))
}

/// Ctrl+W closes the site window, as in a browser. The key is taken from the web view itself, so
/// it works wherever the focus is and nothing is added to the site's page.
#[cfg(windows)]
fn close_on_ctrl_w(window: &tauri::WebviewWindow) {
    use webview2_com::AcceleratorKeyPressedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
    };

    const W: u32 = 0x57;
    let held = |key: u16| {
        // SAFETY: reads the state of one key; it has no other requirement.
        unsafe { GetKeyState(i32::from(key)) < 0 }
    };
    let target = window.clone();
    let _ = window.with_webview(move |view| {
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            let mut key = 0u32;
            // SAFETY: both are plain out values that live until the calls return.
            unsafe {
                args.KeyEventKind(&mut kind)?;
                args.VirtualKey(&mut key)?;
            }
            let plain_ctrl = held(VK_CONTROL) && !held(VK_MENU) && !held(VK_SHIFT);
            if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && key == W && plain_ctrl {
                // SAFETY: `args` is the live event this handler was called with.
                unsafe { args.SetHandled(true)? };
                let _ = target.close();
            }
            Ok(())
        }));
        let mut token = 0i64;
        // SAFETY: called on the web view's own thread, with a handler it keeps a count on.
        let _ = unsafe {
            view.controller()
                .add_AcceleratorKeyPressed(&handler, &mut token)
        };
    });
}

#[cfg(all(desktop, not(windows)))]
fn close_on_ctrl_w(_window: &tauri::WebviewWindow) {}

/// Tells the page that a second has passed, for as long as the site window is there. A minimised
/// window's own timers slow down to one a minute.
#[cfg(desktop)]
fn start_ticks(app: AppHandle) {
    std::thread::spawn(move || {
        while app.get_webview_window(SITE_LABEL).is_some() {
            let _ = app.emit_to("main", "site-tick", ());
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Runs the reader script in the site window and returns its JSON answer. Fails when the window is
/// gone or the page does not answer within five seconds.
#[cfg(desktop)]
#[tauri::command]
pub async fn site_read(app: AppHandle) -> Result<String, String> {
    run_script(app, READ_SITE_JS).await
}

/// The same for the page of a person's own list, or the page where they sign in first.
#[cfg(desktop)]
#[tauri::command]
pub async fn site_read_list(app: AppHandle) -> Result<String, String> {
    run_script(app, READ_LIST_JS).await
}

#[cfg(desktop)]
async fn run_script(app: AppHandle, script: &str) -> Result<String, String> {
    let window = app
        .get_webview_window(SITE_LABEL)
        .ok_or_else(|| WINDOW_GONE.to_string())?;
    let (tx, rx) = mpsc::channel::<String>();
    window
        .eval_with_callback(format!("({script})()"), move |answer| {
            let _ = tx.send(answer);
        })
        .map_err(|e| format!("The site page could not be read: {e}"))?;
    let answer = tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(READ_TIMEOUT))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| "The site page did not answer in time.".to_string())?;
    // The callback gets the script's result as a JSON string, so one level of quotes is removed.
    Ok(serde_json::from_str::<String>(&answer).unwrap_or(answer))
}

/// Shows and focuses the site window, or hides it.
#[cfg(desktop)]
#[tauri::command]
pub async fn site_show(app: AppHandle, show: bool) -> Result<(), String> {
    let window = app
        .get_webview_window(SITE_LABEL)
        .ok_or_else(|| WINDOW_GONE.to_string())?;
    if show {
        window
            .show()
            .map_err(|e| format!("The site window could not be shown: {e}"))?;
        let _ = window.set_focus();
    } else {
        window
            .hide()
            .map_err(|e| format!("The site window could not be hidden: {e}"))?;
    }
    Ok(())
}

/// Closes the site window when it is open.
#[cfg(desktop)]
#[tauri::command]
pub async fn site_close(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(SITE_LABEL) {
        let _one = TURN.lock().await;
        window
            .destroy()
            .map_err(|e| format!("The site window could not be closed: {e}"))?;
        // It goes a moment later. Until then a page would still be opened in it, and go with it.
        for _ in 0..40 {
            if app.get_webview_window(SITE_LABEL).is_none() {
                break;
            }
            let _ = tauri::async_runtime::spawn_blocking(|| {
                std::thread::sleep(Duration::from_millis(50));
            })
            .await;
        }
    }
    Ok(())
}

/// The phone has no site window. These answer with a plain sentence.
#[cfg(not(desktop))]
#[tauri::command]
pub async fn site_open(url: String) -> Result<(), String> {
    let _ = url;
    Err(NOT_ON_PHONE.into())
}

#[cfg(not(desktop))]
#[tauri::command]
pub async fn site_read() -> Result<String, String> {
    Err(NOT_ON_PHONE.into())
}

#[cfg(not(desktop))]
#[tauri::command]
pub async fn site_read_list() -> Result<String, String> {
    Err(NOT_ON_PHONE.into())
}

#[cfg(not(desktop))]
#[tauri::command]
pub async fn site_show(show: bool) -> Result<(), String> {
    let _ = show;
    Err(NOT_ON_PHONE.into())
}

#[cfg(not(desktop))]
#[tauri::command]
pub async fn site_close() -> Result<(), String> {
    Err(NOT_ON_PHONE.into())
}

#[cfg(all(test, desktop))]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn allows_the_two_sites_and_the_human_check() {
        assert!(allowed_navigation(&u(
            "https://archiveofourown.org/works/1"
        )));
        assert!(allowed_navigation(&u("https://www.fanfiction.net/s/1/2/")));
        assert!(allowed_navigation(&u("https://m.fanfiction.net/s/1/")));
        assert!(allowed_navigation(&u(
            "https://challenges.cloudflare.com/cdn-cgi/x"
        )));
    }

    #[test]
    fn blocks_lookalikes_other_hosts_and_unsafe_forms() {
        assert!(!allowed_navigation(&u(
            "https://archiveofourown.org.evil.com/"
        )));
        assert!(!allowed_navigation(&u("https://evilfanfiction.net/")));
        assert!(!allowed_navigation(&u(
            "https://xchallenges.cloudflare.com/"
        )));
        assert!(!allowed_navigation(&u("https://example.com/")));
        assert!(!allowed_navigation(&u("http://archiveofourown.org/")));
        assert!(!allowed_navigation(&u("https://archiveofourown.org:8443/")));
        assert!(!allowed_navigation(&u("https://user@archiveofourown.org/")));
        assert!(!allowed_navigation(&u("about:blank")));
    }
}
