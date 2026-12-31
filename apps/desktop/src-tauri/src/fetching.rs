//! Commands for pasted fic links. The app reads each page in the site window (site.rs), hands the
//! markup here one page at a time, and waits as told. Rust builds the EPUB, which then goes
//! through the normal import. Blocking work runs off the UI thread.

use crate::{blocking, AppState};
use archive_fetch::{find_links, Clock, FetchStep};
use archive_library::{KnownFic, Library, Site as LibSite};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, State};

/// One fic link found in the pasted text.
#[derive(Debug, Clone, Serialize)]
pub struct LinkView {
    /// `ao3-123` or `ffnet-456`.
    pub key: String,
    /// `ao3` or `ffnet`.
    pub site: String,
    /// The link as it was found, with https added where it was typed without it.
    pub url: String,
    /// The book already in the library for this fic, removed ones included.
    pub known: Option<KnownView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct KnownView {
    pub fic_id: i64,
    pub title: String,
    pub removed: bool,
}

pub(crate) fn lib_site(site: archive_fetch::Site) -> LibSite {
    match site {
        archive_fetch::Site::Ao3 => LibSite::Ao3,
        archive_fetch::Site::Ffnet => LibSite::Ffnet,
    }
}

fn known(
    lib: &Library,
    site: archive_fetch::Site,
    number: &str,
) -> Result<Option<KnownView>, String> {
    let found = lib
        .known_fic(lib_site(site), number)
        .map_err(|e| e.to_string())?;
    Ok(found.map(|k: KnownFic| KnownView {
        fic_id: k.fic_id,
        title: k.title,
        removed: k.removed,
    }))
}

/// Every AO3 or FF.net fic link in the text, in order, each once.
#[tauri::command]
pub async fn parse_links(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
) -> Result<Vec<LinkView>, String> {
    let lib = state.lib.clone();
    let views = blocking(move || {
        let mut out = Vec::new();
        for (link, url) in find_links(&text) {
            // A pasted link joins the wanted list; a fic already here is not queued.
            let _ = lib.wanted_add_link(&url);
            let known = known(&lib, link.site, &link.number)?;
            out.push(LinkView {
                key: link.key(),
                site: link.site.as_str().to_string(),
                url,
                known,
            });
        }
        Ok(out)
    })
    .await?;
    let _ = app.emit("wanted-changed", json!({}));
    Ok(views)
}

/// Starts a fic from a pasted link, or resumes it. Says what to load next and how long to wait.
#[tauri::command]
pub async fn fetch_begin(state: State<'_, AppState>, url: String) -> Result<FetchStep, String> {
    let fetcher = state.fetcher.clone();
    blocking(move || {
        let mut f = fetcher.lock().unwrap_or_else(|e| e.into_inner());
        f.begin(&url, Clock::now())
    })
    .await
}

/// Hands over the markup of the page that was loaded. Answers the next step, or the finished EPUB.
#[tauri::command]
pub async fn fetch_page(
    state: State<'_, AppState>,
    key: String,
    page_url: String,
    html: String,
) -> Result<FetchStep, String> {
    let fetcher = state.fetcher.clone();
    blocking(move || {
        let mut f = fetcher.lock().unwrap_or_else(|e| e.into_inner());
        f.page(&key, &page_url, &html, Clock::now())
    })
    .await
}

/// Forgets the saved pages of one fic.
#[tauri::command]
pub async fn fetch_drop(state: State<'_, AppState>, key: String) -> Result<(), String> {
    let fetcher = state.fetcher.clone();
    blocking(move || {
        let mut f = fetcher.lock().unwrap_or_else(|e| e.into_inner());
        f.drop_key(&key)
    })
    .await
}

/// The summary of one FF.net story from a page the site window read, or the page that has it.
#[tauri::command]
pub async fn read_summary(
    html: String,
    number: String,
) -> Result<archive_fetch::SummaryFound, String> {
    blocking(move || Ok(archive_fetch::find_summary(&html, &number))).await
}

/// One fic of a person's own list, with the book it already is in the library.
#[derive(Debug, Clone, Serialize)]
pub struct ListedFic {
    #[serde(flatten)]
    item: archive_fetch::ListItem,
    known: Option<KnownView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListView {
    name: Option<String>,
    items: Vec<ListedFic>,
    next: Option<String>,
    total: Option<u32>,
    others: u32,
}

/// Reads one page of a person's bookmarks or favourites, or of a series, that the site window showed.
#[tauri::command]
pub async fn read_list(
    state: State<'_, AppState>,
    html: String,
    page_url: String,
) -> Result<ListView, String> {
    let lib = state.lib.clone();
    blocking(move || {
        let page = archive_fetch::read_list(&html, &page_url);
        let mut items = Vec::with_capacity(page.items.len());
        let mut found = Vec::new();
        for item in page.items {
            let link = archive_fetch::parse_link(&item.url).map_err(String::from)?;
            found.extend(item.series.iter().map(|s| (link.number.clone(), s.clone())));
            let known = known(&lib, link.site, &link.number)?;
            items.push(ListedFic { item, known });
        }
        // The list also says which series the fics in the library are part of.
        lib.series_found(&found).map_err(|e| e.to_string())?;
        Ok(ListView {
            name: page.name,
            items,
            next: page.next,
            total: page.total,
            others: page.others,
        })
    })
    .await
}
