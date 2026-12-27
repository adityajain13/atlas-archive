//! Finds mounted drives with a `.kobo` folder. Only drive roots are returned.

use std::path::{Path, PathBuf};

/// Roots of the mounted drives that hold a `.kobo` folder.
pub fn find_kobos() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        windows_drives::find()
    }
    #[cfg(not(windows))]
    {
        unix_drives::find()
    }
}

fn has_kobo(root: &Path) -> bool {
    root.join(".kobo").is_dir()
}

/// Folders directly inside `dir`. A folder that cannot be read gives none.
fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    out.sort();
    out
}

#[cfg(not(windows))]
mod unix_drives {
    use super::*;

    /// Linux mounts a drive under /media/<user>/ or /run/media/<user>/. macOS mounts it
    /// directly under /Volumes.
    pub fn find() -> Vec<PathBuf> {
        let mut out = Vec::new();
        for parent in ["/media", "/run/media"] {
            for user in subfolders(Path::new(parent)) {
                for drive in subfolders(&user) {
                    if has_kobo(&drive) {
                        out.push(drive);
                    }
                }
            }
        }
        for drive in subfolders(Path::new("/Volumes")) {
            if has_kobo(&drive) {
                out.push(drive);
            }
        }
        out.dedup();
        out
    }
}

#[cfg(windows)]
mod windows_drives {
    use super::*;
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    use windows_sys::Win32::System::Diagnostics::Debug::SetErrorMode;

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    /// Stops Windows from showing a dialog for a drive with no media in it.
    const SEM_FAILCRITICALERRORS: u32 = 0x0001;

    pub fn find() -> Vec<PathBuf> {
        // SAFETY: GetLogicalDrives takes no arguments and only reads the system's drive list.
        let mask = unsafe { GetLogicalDrives() };
        let mut out = Vec::new();
        for bit in 0..26u32 {
            if mask & (1 << bit) == 0 {
                continue;
            }
            let letter = char::from(b'A' + bit as u8);
            let root = format!("{letter}:\\");
            let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: `wide` is a NUL-terminated UTF-16 string that lives across the call.
            let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
            if kind != DRIVE_REMOVABLE && kind != DRIVE_FIXED {
                continue;
            }
            let path = PathBuf::from(&root);
            // SAFETY: the old mode is put back straight after the check.
            let old = unsafe { SetErrorMode(SEM_FAILCRITICALERRORS) };
            let found = has_kobo(&path);
            // SAFETY: restores the mode returned above.
            unsafe { SetErrorMode(old) };
            if found {
                out.push(path);
            }
        }
        out
    }
}
