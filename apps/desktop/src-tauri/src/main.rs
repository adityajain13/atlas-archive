//! Desktop entry point. The app itself lives in lib.rs, so the Android build shares it.

// The window is a release app on Windows: no console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    atlas_archive_lib::run();
}
