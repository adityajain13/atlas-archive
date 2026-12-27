//! Desktop entry point. The app itself lives in lib.rs, so the Android build shares it.

// The window is a release app on Windows: no console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Firefox starts this program to talk to its extension. That run has no window.
    if atlas_archive_lib::browser::started_by_browser() {
        atlas_archive_lib::browser::answer_browser();
        return;
    }
    atlas_archive_lib::run();
}
