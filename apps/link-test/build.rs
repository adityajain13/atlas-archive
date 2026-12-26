fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "open_link",
            "download_epub",
            "next_chapter",
            "get_rows",
            "results_text",
        ]),
    ))
    .expect("failed to run the Tauri build script");
}
