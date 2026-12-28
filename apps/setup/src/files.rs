//! The app's own two files in its folder. Nothing else in that folder is ever touched, so a
//! person can pick a folder that has other things in it.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub static APP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.exe"));
static REMOVER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/uninstall.exe"));
pub const APP_EXE: &str = "atlas-archive.exe";
pub const REMOVER_EXE: &str = "uninstall.exe";

pub fn size() -> u64 {
    (APP.len() + REMOVER.len()) as u64
}

/// Tries it, because Windows' own rules are too many to work out: a folder that does not exist
/// yet is tried at the nearest one above it that does.
pub fn can_write(folder: &Path) -> bool {
    let Some(near) = folder.ancestors().find(|p| p.is_dir()) else {
        return false;
    };
    let probe = near.join(format!(".fanfiction-archive-{}", std::process::id()));
    match std::fs::create_dir(&probe) {
        Ok(()) => {
            let _ = std::fs::remove_dir(&probe);
            // Files can have another owner than their folder.
            let app = folder.join(APP_EXE);
            !app.exists() || std::fs::OpenOptions::new().append(true).open(app).is_ok()
        }
        Err(_) => false,
    }
}

pub fn app_folder(picked: PathBuf) -> PathBuf {
    let own = picked
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(super::NAME));
    if own || picked.join(APP_EXE).exists() {
        picked
    } else {
        picked.join(super::NAME)
    }
}

pub fn same_folder(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (a, b) = (plain(a), plain(b));
    a.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/']))
}

/// A closed program's file can stay locked for a moment, by Windows or by a virus scanner.
fn patiently(mut job: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let mut left = 25;
    loop {
        match job() {
            Err(e) if left > 0 && e.kind() != io::ErrorKind::NotFound => {
                left -= 1;
                std::thread::sleep(Duration::from_millis(200));
            }
            other => return other,
        }
    }
}

/// Each file is written beside the old one and then takes its place, so a full disk or a
/// power cut never leaves half an app.
pub fn place(folder: &Path) -> Result<(), String> {
    let put = || -> io::Result<()> {
        std::fs::create_dir_all(folder)?;
        for (name, bytes) in [(APP_EXE, APP), (REMOVER_EXE, REMOVER)] {
            let new = folder.join(format!("{name}.new"));
            std::fs::write(&new, bytes)?;
            if let Err(e) = patiently(|| std::fs::rename(&new, folder.join(name))) {
                let _ = std::fs::remove_file(&new);
                return Err(e);
            }
        }
        Ok(())
    };
    if APP.is_empty() || REMOVER.is_empty() {
        return Err("This installer has no app inside. Download it again.".into());
    }
    put().map_err(|e| format!("The app could not be put in that folder: {e}"))
}

pub fn clear(folder: &Path) -> Result<(), String> {
    for name in [APP_EXE, REMOVER_EXE] {
        match patiently(|| std::fs::remove_file(folder.join(name))) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(format!("{name} could not be removed: {e}"));
            }
            _ => {}
        }
    }
    // Only when it is empty now: this never deletes what is not ours.
    let _ = std::fs::remove_dir(folder);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_leaves_other_things_alone() {
        let dir = std::env::temp_dir().join(format!("fa-setup-test-{}", std::process::id()));
        let folder = dir.join("Games");
        std::fs::create_dir_all(&folder).unwrap();
        for f in [APP_EXE, REMOVER_EXE, "saves.txt"] {
            std::fs::write(folder.join(f), b"x").unwrap();
        }
        assert!(can_write(&folder));
        clear(&folder).unwrap();
        assert!(folder.join("saves.txt").exists());
        assert!(!folder.join(APP_EXE).exists());
        std::fs::remove_file(folder.join("saves.txt")).unwrap();
        clear(&folder).unwrap();
        assert!(!folder.exists(), "an empty folder goes");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_picked_parent_gets_the_apps_name() {
        assert_eq!(
            app_folder("/x/Apps".into()),
            Path::new("/x/Apps/Fanfiction Archive")
        );
        assert_eq!(
            app_folder("/x/fanfiction archive".into()),
            Path::new("/x/fanfiction archive")
        );
        assert!(same_folder(Path::new("/x/Apps/"), Path::new("/X/apps")));
    }
}
