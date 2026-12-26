#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod link;
mod nav;
mod page;
mod state;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .setup(|tauri_app| {
            let cache_dir = tauri_app.path().app_cache_dir()?;
            tauri_app.manage(app::Shared::new(cache_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app::open_link,
            app::download_epub,
            app::next_chapter,
            app::get_rows,
            app::results_text
        ])
        .run(tauri::generate_context!())
        .expect("error while running the link test");
}
