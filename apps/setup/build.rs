fn main() {
    // The standard setup made by the app's own build. It does the work; this program is its window.
    println!("cargo:rerun-if-env-changed=APP_SETUP");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let dest = out.join("app-setup.exe");
    match std::env::var("APP_SETUP") {
        Ok(path) => {
            println!("cargo:rerun-if-changed={path}");
            std::fs::copy(path, dest).expect("APP_SETUP is a file");
        }
        // Without one the window can still be built and looked at. It then says it has nothing to install.
        Err(_) => std::fs::write(dest, b"").expect("OUT_DIR can be written"),
    }
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&["facts", "pick_folder", "install", "finish"]),
    ))
    .expect("the build script runs");
}
