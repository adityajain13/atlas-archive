//! Sync between the PC and the phone on the same Wi-Fi. The PC (desktop) listens and
//! keeps a tray icon; the phone (mobile) connects to a paired PC. The protocol lives in
//! `archive-sync`; this file holds the commands and the events the page uses.

use archive_library::{Library, RemovalAsk};
use archive_sync::{ClientConfig, Found, PairingInfo, PeerInfo};
use serde::Serialize;
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(desktop)]
use tauri_plugin_autostart::ManagerExt;

/// How often `sync-changed` may fire while a sync is running.
const EVENT_GAP: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Serialize)]
pub struct Activity {
    /// "idle", "looking", "connecting", "syncing" or "error".
    pub kind: String,
    pub done: u32,
    pub total: u32,
    pub message: Option<String>,
}

impl Default for Activity {
    fn default() -> Self {
        Activity {
            kind: "idle".into(),
            done: 0,
            total: 0,
            message: None,
        }
    }
}

#[derive(Serialize)]
pub struct SyncStateView {
    role: &'static str,
    device_name: String,
    peers: Vec<PeerInfo>,
    activity: Activity,
    asks: Vec<RemovalAsk>,
    pairing: Option<PairingInfo>,
    listening: bool,
    start_with_windows: bool,
}

/// The library, open once for the whole process. On the phone a sync can start without the app
/// (see `home_sync`), and the app can be opened while it runs: both must use the same one.
static OPEN: Mutex<Option<std::sync::Weak<Library>>> = Mutex::new(None);
/// One sync at a time in the process, whoever started it.
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn open_library(
    folder: &std::path::Path,
) -> Result<std::sync::Arc<Library>, archive_library::Error> {
    let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(lib) = open.as_ref().and_then(std::sync::Weak::upgrade) {
        return Ok(lib);
    }
    let lib = std::sync::Arc::new(Library::open(folder)?);
    *open = Some(std::sync::Arc::downgrade(&lib));
    Ok(lib)
}

pub struct SyncApp {
    app: AppHandle,
    lib: std::sync::Arc<Library>,
    data_dir: PathBuf,
    activity: Mutex<Activity>,
    /// The line the tray shows for the last sync.
    last_line: Mutex<String>,
    pairing: Mutex<Option<(PairingInfo, Instant)>>,
    listening: AtomicBool,
    last_event: Mutex<Option<Instant>>,
    #[cfg(desktop)]
    server: Mutex<Option<archive_sync::Server>>,
    #[cfg(desktop)]
    last_item: Mutex<Option<tauri::menu::MenuItem<tauri::Wry>>>,
}

impl SyncApp {
    pub fn new(app: AppHandle, lib: std::sync::Arc<Library>, data_dir: PathBuf) -> SyncApp {
        // Until a person names it, the PC goes by its own name and the phone is "My phone".
        if lib.device_name().is_ok_and(|n| n == "This device") {
            let _ = lib.set_device_name(&default_name());
        }
        SyncApp {
            app,
            lib,
            data_dir,
            activity: Mutex::new(Activity::default()),
            last_line: Mutex::new("No sync yet".into()),
            pairing: Mutex::new(None),
            listening: AtomicBool::new(false),
            last_event: Mutex::new(None),
            #[cfg(desktop)]
            server: Mutex::new(None),
            #[cfg(desktop)]
            last_item: Mutex::new(None),
        }
    }

    fn client_config(&self) -> ClientConfig {
        let app = self.app.clone();
        let mut cfg = ClientConfig::new(self.data_dir.clone());
        cfg.on_progress = std::sync::Arc::new(move |done, total| {
            if let Some(state) = app.try_state::<SyncApp>() {
                state.set_activity("syncing", done as u32, total as u32, None);
            }
        });
        cfg
    }

    fn set_activity(&self, kind: &str, done: u32, total: u32, message: Option<String>) {
        *self.activity.lock().unwrap_or_else(|e| e.into_inner()) = Activity {
            kind: kind.into(),
            done,
            total,
            message,
        };
        self.notify(false);
    }

    /// Tells the page the state changed. Never more often than every `EVENT_GAP`, unless forced.
    fn notify(&self, force: bool) {
        {
            let mut last = self.last_event.lock().unwrap_or_else(|e| e.into_inner());
            if !force && last.is_some_and(|t| t.elapsed() < EVENT_GAP) {
                return;
            }
            *last = Some(Instant::now());
        }
        let _ = self.app.emit("sync-changed", json!({}));
        #[cfg(desktop)]
        self.refresh_tray();
    }

    fn library_changed(&self) {
        let _ = self.app.emit("library-changed", json!({}));
    }

    #[cfg(desktop)]
    fn refresh_tray(&self) {
        let line = self
            .last_line
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(item) = self
            .last_item
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = item.set_text(line);
        }
    }

    fn view(&self) -> SyncStateView {
        let desktop = cfg!(desktop);
        SyncStateView {
            role: if desktop { "pc" } else { "phone" },
            device_name: self.lib.device_name().unwrap_or_default(),
            peers: archive_sync::peers(&self.data_dir),
            activity: self
                .activity
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
            asks: self.lib.removal_asks().unwrap_or_default(),
            pairing: self
                .pairing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .and_then(|(info, since)| {
                    let left = u64::from(info.expires_in).checked_sub(since.elapsed().as_secs())?;
                    (left > 0).then(|| PairingInfo {
                        expires_in: left as u32,
                        ..info.clone()
                    })
                }),
            listening: self.listening.load(Ordering::Relaxed),
            start_with_windows: start_with_windows(&self.app),
        }
    }

    /// Phone: syncs with every paired PC, one after another. A call while one runs does nothing.
    pub fn sync_all(&self) {
        if RUNNING.swap(true, Ordering::SeqCst) {
            // The home sync runs without the page knowing. When it ends, the page looks again.
            #[cfg(target_os = "android")]
            if home::active() {
                self.set_activity("connecting", 0, 0, None);
                while home::active() {
                    std::thread::sleep(Duration::from_millis(300));
                }
                self.set_activity("idle", 0, 0, None);
                self.library_changed();
                self.notify(true);
            }
            return;
        }
        // What a home sync brought in while the page was out of sight.
        #[cfg(target_os = "android")]
        if home::take_news() {
            self.library_changed();
        }
        let peers = archive_sync::peers(&self.data_dir);
        let cfg = self.client_config();
        let total = peers.len() as u32;
        let mut problem: Option<String> = None;
        for (i, peer) in peers.iter().enumerate() {
            self.set_activity("connecting", i as u32, total, None);
            match archive_sync::sync_peer(&cfg, &self.lib, &peer.id) {
                Ok(r) => {
                    *self.last_line.lock().unwrap_or_else(|e| e.into_inner()) = format!(
                        "Last sync with {}: {} in, {} out",
                        peer.name,
                        r.fics_in + r.changes_in,
                        r.fics_out + r.changes_out
                    );
                    // Spots and bookmarks do not count, but the page shows them, so it refreshes.
                    if r.fics_in + r.changes_in > 0 || r.quiet > 0 {
                        self.library_changed();
                    }
                }
                Err(e) => {
                    // Books that came in before it stopped are there to stay, so show them.
                    if e != archive_sync::NOT_FOUND {
                        self.library_changed();
                    }
                    problem = Some(e);
                }
            }
        }
        match problem {
            Some(message) => self.set_activity("error", total, total, Some(message)),
            None => self.set_activity("idle", total, total, None),
        }
        RUNNING.store(false, Ordering::SeqCst);
        self.notify(true);
    }

    /// Desktop: starts listening on the sync ports. A port that is taken is reported in the activity.
    #[cfg(desktop)]
    pub fn start_server(&self) -> Result<(), String> {
        let mut slot = self.server.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return Ok(());
        }
        let app = self.app.clone();
        let mut cfg = archive_sync::ServerConfig::new(self.data_dir.clone());
        cfg.on_event = std::sync::Arc::new(move |event| {
            if let Some(state) = app.try_state::<SyncApp>() {
                state.on_pc_event(event);
            }
        });
        match archive_sync::Server::start(self.lib.clone(), cfg) {
            Ok(server) => {
                *slot = Some(server);
                Ok(())
            }
            Err(message) => {
                drop(slot);
                self.set_activity("error", 0, 0, Some(message.clone()));
                Err(message)
            }
        }
    }

    #[cfg(desktop)]
    fn on_pc_event(&self, event: archive_sync::Event) {
        use archive_sync::Event;
        match event {
            Event::Listening { .. } => {
                self.listening.store(true, Ordering::Relaxed);
                self.notify(true);
            }
            Event::Paired { name, .. } => {
                *self.pairing.lock().unwrap_or_else(|e| e.into_inner()) = None;
                self.offer_start_with_windows();
                *self.last_line.lock().unwrap_or_else(|e| e.into_inner()) =
                    format!("Paired with {name}");
                self.notify(true);
            }
            Event::Synced {
                name,
                changes_in,
                changes_out,
                quiet,
                ..
            } => {
                *self.last_line.lock().unwrap_or_else(|e| e.into_inner()) =
                    format!("Last sync with {name}: {changes_in} in, {changes_out} out");
                self.set_activity("idle", 0, 0, None);
                if changes_in > 0 || quiet > 0 {
                    self.library_changed();
                }
                // A sync can bring new chapters or a check result, so the checks look again.
                crate::checking::tick(&self.app);
                self.notify(true);
            }
            Event::Progress { done, total } => {
                self.set_activity("syncing", done as u32, total as u32, None);
            }
            // A sync that stopped part way may have brought books in already.
            Event::Failed { .. } => {
                self.set_activity("idle", 0, 0, None);
                self.library_changed();
                self.notify(true);
            }
        }
    }

    /// The first pairing turns on start with Windows. The switch turns it off later.
    #[cfg(desktop)]
    fn offer_start_with_windows(&self) {
        let flag = self.data_dir.join("autostart-offered");
        if flag.exists() {
            return;
        }
        let _ = std::fs::create_dir_all(&self.data_dir);
        let _ = std::fs::write(&flag, b"1");
        let _ = self.app.autolaunch().enable();
    }
}

fn default_name() -> String {
    if cfg!(desktop) {
        std::env::var("COMPUTERNAME").unwrap_or_else(|_| "My PC".into())
    } else {
        "My phone".into()
    }
}

#[cfg(desktop)]
fn start_with_windows(app: &AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[cfg(not(desktop))]
fn start_with_windows(_app: &AppHandle) -> bool {
    false
}

fn sync_app(app: &AppHandle) -> Result<State<'_, SyncApp>, String> {
    app.try_state::<SyncApp>()
        .ok_or_else(|| "Sync is not ready yet.".to_string())
}

/// Answers once the library is open and every other command can work. The page can start before that, on a phone most
/// of all, and a command that comes too early fails. It asks this one first.
#[tauri::command]
pub async fn app_ready(app: AppHandle) -> Result<bool, String> {
    blocking(move || {
        let start = std::time::Instant::now();
        // The sync is the last thing that the start puts in place.
        while app.try_state::<SyncApp>().is_none() {
            if start.elapsed() > Duration::from_secs(120) {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(true)
    })
    .await
}

async fn blocking<T, F>(f: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

/// Starts the PC's listener when there is a paired phone, so the phone finds it at once.
#[cfg(desktop)]
pub fn start_at_launch(sync: &SyncApp) {
    if !archive_sync::peers(&sync.data_dir).is_empty() {
        let _ = sync.start_server();
    }
}

#[tauri::command]
pub async fn sync_state(app: AppHandle) -> Result<SyncStateView, String> {
    let s = sync_app(&app)?;
    Ok(s.view())
}

/// Phone: syncs now. On the PC it does nothing.
#[tauri::command]
pub async fn sync_now(app: AppHandle) -> Result<(), String> {
    if cfg!(desktop) {
        return Ok(());
    }
    sync_app(&app)?;
    let handle = app.clone();
    blocking(move || {
        if let Some(s) = handle.try_state::<SyncApp>() {
            s.sync_all();
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn sync_forget(app: AppHandle, peer_id: String) -> Result<(), String> {
    let s = sync_app(&app)?;
    archive_sync::forget(&s.data_dir, &peer_id)?;
    s.notify(true);
    Ok(())
}

#[tauri::command]
pub async fn sync_answer_removal(app: AppHandle, fic_id: i64, remove: bool) -> Result<(), String> {
    let s = sync_app(&app)?;
    s.lib
        .answer_removal(fic_id, remove)
        .map_err(|e| e.to_string())?;
    if remove {
        s.library_changed();
    }
    s.notify(true);
    Ok(())
}

#[tauri::command]
pub async fn sync_set_device_name(app: AppHandle, name: String) -> Result<(), String> {
    let s = sync_app(&app)?;
    s.lib.set_device_name(&name).map_err(|e| e.to_string())?;
    s.notify(true);
    Ok(())
}

/// PC only: opens a new 6 digit code and starts listening if needed.
#[tauri::command]
pub async fn sync_start_pairing(app: AppHandle) -> Result<(), String> {
    let s = sync_app(&app)?;
    #[cfg(desktop)]
    {
        s.start_server()?;
        let info = {
            let slot = s.server.lock().unwrap_or_else(|e| e.into_inner());
            let server = slot
                .as_ref()
                .ok_or_else(|| "The PC is not listening.".to_string())?;
            server.start_pairing()?
        };
        *s.pairing.lock().unwrap_or_else(|e| e.into_inner()) = Some((info, Instant::now()));
        s.notify(true);
        Ok(())
    }
    #[cfg(not(desktop))]
    {
        let _ = s;
        Err("Pairing starts on the PC.".into())
    }
}

#[tauri::command]
pub async fn sync_stop_pairing(app: AppHandle) -> Result<(), String> {
    let s = sync_app(&app)?;
    #[cfg(desktop)]
    {
        if let Some(server) = s.server.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            server.stop_pairing();
        }
    }
    *s.pairing.lock().unwrap_or_else(|e| e.into_inner()) = None;
    s.notify(true);
    Ok(())
}

#[tauri::command]
pub async fn sync_set_start_with_windows(app: AppHandle, on: bool) -> Result<(), String> {
    #[cfg(desktop)]
    {
        let launcher = app.autolaunch();
        let result = if on {
            launcher.enable()
        } else {
            launcher.disable()
        };
        result.map_err(|e| format!("Start with Windows could not be changed: {e}"))?;
        Ok(())
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, on);
        Err("Start with Windows is set on the PC.".into())
    }
}

/// Phone: looks for PCs on the Wi-Fi for a few seconds.
#[tauri::command]
pub async fn sync_find(app: AppHandle) -> Result<Vec<Found>, String> {
    let s = sync_app(&app)?;
    let cfg = s.client_config();
    s.set_activity("looking", 0, 0, None);
    let handle = app.clone();
    let found = blocking(move || Ok(archive_sync::find_pcs(&cfg))).await?;
    if let Some(s) = handle.try_state::<SyncApp>() {
        s.set_activity("idle", 0, 0, None);
    }
    Ok(found)
}

/// Phone: pairs with the PC at `address` using the code shown there.
#[tauri::command]
pub async fn sync_pair(app: AppHandle, address: String, code: String) -> Result<PeerInfo, String> {
    let s = sync_app(&app)?;
    let cfg = s.client_config();
    let lib = s.lib.clone();
    let handle = app.clone();
    let info = blocking(move || archive_sync::pair(&cfg, &lib, &address, &code)).await?;
    if let Some(s) = handle.try_state::<SyncApp>() {
        s.notify(true);
    }
    Ok(info)
}

/// The desktop tray: the window opens from its icon, a line shows the last sync, Quit exits.
#[cfg(desktop)]
pub fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let last = MenuItem::with_id(app, "last", "No sync yet", false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &last, &quit])?;
    if let Some(state) = app.try_state::<SyncApp>() {
        *state.last_item.lock().unwrap_or_else(|e| e.into_inner()) = Some(last);
    }
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Fanfiction Archive")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Brings the main window up from the tray or a second launch.
#[cfg(desktop)]
pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Closing the window hides it to the tray while a phone is paired or the browser extension is
/// in use. Without either, it quits as before.
#[cfg(desktop)]
pub fn hide_on_close(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let handle = app.clone();
    let win = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            let has_peers = !archive_sync::peers(&handle.state::<SyncApp>().data_dir).is_empty();
            if has_peers || crate::browser::in_use(&handle) {
                api.prevent_close();
                let _ = win.hide();
            }
        }
    });
}

/// The phone's sync without the app: Android starts a job when the phone joins a Wi-Fi, the job
/// calls this, and it ends when the sync does. It needs no location. A PC that answers with
/// the key from the pairing is the only sign of being home, and any other Wi-Fi has none.
#[cfg(target_os = "android")]
mod home {
    use super::*;
    use jni::objects::{JClass, JString};
    use jni::sys::jint;
    use jni::JNIEnv;

    const SYNCED: jint = 0;
    const NOT_HOME: jint = 1;
    const STOPPED: jint = 2;
    const NO_PC: jint = 3;

    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static NEWS: AtomicBool = AtomicBool::new(false);

    /// Whether a home sync ran that the page does not know of yet.
    pub fn take_news() -> bool {
        NEWS.swap(false, Ordering::SeqCst)
    }

    pub fn active() -> bool {
        ACTIVE.load(Ordering::SeqCst)
    }

    /// Clears the marks however the sync ends.
    struct Marks;
    impl Drop for Marks {
        fn drop(&mut self) {
            RUNNING.store(false, Ordering::SeqCst);
            ACTIVE.store(false, Ordering::SeqCst);
        }
    }

    fn run(data: &std::path::Path) -> jint {
        let sync_dir = data.join("sync");
        let peers = archive_sync::peers(&sync_dir);
        if peers.is_empty() {
            return NO_PC;
        }
        // The app is syncing by itself right now.
        if RUNNING.swap(true, Ordering::SeqCst) {
            return SYNCED;
        }
        ACTIVE.store(true, Ordering::SeqCst);
        let _marks = Marks;
        let Ok(lib) = open_library(&data.join("library")) else {
            return STOPPED;
        };
        // The device is named when the app first opens, and a phone is never paired before that.
        let cfg = ClientConfig::new(sync_dir);
        let mut result = NOT_HOME;
        for peer in &peers {
            match archive_sync::sync_peer(&cfg, &lib, &peer.id) {
                Ok(_) => result = SYNCED,
                Err(e) if e == archive_sync::NOT_FOUND => {}
                Err(_) if result != SYNCED => result = STOPPED,
                Err(_) => {}
            }
        }
        // Books that came in before it stopped are there to stay.
        if result != NOT_HOME {
            NEWS.store(true, Ordering::SeqCst);
        }
        result
    }

    #[no_mangle]
    pub extern "system" fn Java_ca_adityajain_atlasarchive_HomeSync_sync(
        mut env: JNIEnv,
        _class: JClass,
        data: JString,
    ) -> jint {
        let Ok(data) = env.get_string(&data) else {
            return STOPPED;
        };
        let data = PathBuf::from(String::from(data));
        std::panic::catch_unwind(|| run(&data)).unwrap_or(STOPPED)
    }
}
