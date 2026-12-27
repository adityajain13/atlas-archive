//! File helpers: atomic writes, hashes, folder layout and plain dates.

use crate::error::{Error, Result};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Paths under one library folder.
#[derive(Debug, Clone)]
pub struct Layout {
    pub root: PathBuf,
}

impl Layout {
    pub fn db(&self) -> PathBuf {
        self.root.join("library.db")
    }
    pub fn original(&self, sha: &str) -> PathBuf {
        self.root.join("originals").join(format!("{sha}.epub"))
    }
    pub fn clean(&self, fic: i64) -> PathBuf {
        self.root.join("clean").join(format!("{fic}.epub"))
    }
    pub fn cover(&self, fic: i64, version: &str, small: bool) -> PathBuf {
        let suffix = if small { "-small" } else { "" };
        self.root
            .join("covers")
            .join(format!("{fic}-{version}{suffix}.png"))
    }
    pub fn fonts_dir(&self) -> PathBuf {
        self.root.join("fonts")
    }
    /// Copies of the PDFs that were added. Made at import, because the phone's incoming folder
    /// is removed after the import.
    pub fn pdfs_dir(&self) -> PathBuf {
        self.root.join("pdfs")
    }
    pub fn covers_dir(&self) -> PathBuf {
        self.root.join("covers")
    }
    pub fn create_dirs(&self) -> Result<()> {
        for d in ["originals", "clean", "covers"] {
            fs::create_dir_all(self.root.join(d))?;
        }
        Ok(())
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex(&h.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Writes `bytes` to a temp name in the same folder, flushes, then renames over `dest`.
pub fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<()> {
    let dir = dest
        .parent()
        .ok_or_else(|| Error::Io(format!("{} has no folder", dest.display())))?;
    fs::create_dir_all(dir)?;
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let name = dest
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let tmp = dir.join(format!(".{name}.tmp-{}-{n}", std::process::id()));
    {
        use std::io::Write;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if let Err(e) = retry(|| fs::rename(&tmp, dest)) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

/// Virus scanners on Windows hold new files for a moment, so a refused change is
/// tried again for up to about half a second.
fn retry(mut f: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut wait = 10;
    loop {
        match f() {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && wait <= 320 => {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                wait *= 2;
            }
            other => return other,
        }
    }
}

/// Removes a file. One that is not there is fine.
pub fn remove_if_there(path: &Path) -> std::io::Result<()> {
    match retry(|| fs::remove_file(path)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Removes temp files left by an interrupted write in the given folders.
pub fn sweep_temp(dirs: &[PathBuf]) {
    for dir in dirs {
        let Ok(rd) = fs::read_dir(dir) else { continue };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') && name.contains(".tmp-") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// UTC time as RFC 3339 text with whole seconds, e.g. `2026-12-25T22:19:00Z`.
pub fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix(secs as i64)
}

pub fn format_unix(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil date from day count (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// A short random-enough token, unique within this process and run.
pub fn unique_token(seed: &str) -> String {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    sha256_hex(format!("{seed}|{t}|{n}|{}", std::process::id()).as_bytes())[..16].to_string()
}

/// A file name Windows and Android accept, at most 120 characters.
pub fn safe_name(s: &str) -> String {
    let mapped: String = s
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let joined = mapped.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = joined.chars().take(120).collect();
    let name = short.trim_matches(|c| c == ' ' || c == '.');
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if name.is_empty() || device {
        format!("Fic {name}").trim().to_string()
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::safe_name;

    #[test]
    fn names_are_safe_on_windows() {
        assert_eq!(safe_name("What? A/B: \"C\" - Mara"), "What A B C - Mara");
        assert_eq!(safe_name(" ... "), "Fic");
        assert_eq!(safe_name("con"), "Fic con");
        assert_eq!(safe_name("Tide Notes..."), "Tide Notes");
        assert!(safe_name(&"é".repeat(400)).chars().count() <= 120);
    }
}
