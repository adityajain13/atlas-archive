//! Files the phone shell copies in from its picker and from the share sheet. They wait in
//! `<app cache dir>/incoming/ready/`. `take_ready` moves them into a job folder of their own, and the
//! import deletes that folder when it ends. Nothing here touches a path outside the incoming folder.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The folder the shell fills.
const READY: &str = "ready";
/// Prefix of every job folder.
const JOB_PREFIX: &str = "job-";

static JOB_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Moves the files waiting in `root/ready` into a new `root/job-*` folder, under `lock`, and returns their
/// paths sorted by name. Only files directly in `ready` are taken. Returns an empty list when there is nothing.
pub fn take_ready(root: &Path, lock: &Mutex<()>) -> io::Result<Vec<PathBuf>> {
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    let ready = root.join(READY);
    let entries = match fs::read_dir(&ready) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut files: Vec<(OsString, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            files.push((entry.file_name(), entry.path()));
        }
    }
    if files.is_empty() {
        return Ok(Vec::new());
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let job = root.join(job_name());
    fs::create_dir_all(&job)?;
    let mut moved = Vec::with_capacity(files.len());
    for (name, from) in files {
        let to = job.join(&name);
        fs::rename(&from, &to)?;
        moved.push(to);
    }
    Ok(moved)
}

/// Deletes the job folders that the given paths sit in. A path counts only if it is a file directly inside a
/// `job-*` folder that is itself directly inside `root`. Anything else is left alone.
pub fn remove_job_dirs(root: &Path, paths: &[PathBuf]) {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for path in paths {
        if let Some(job) = job_dir_of(root, path) {
            if !dirs.contains(&job) {
                dirs.push(job);
            }
        }
    }
    for dir in dirs {
        // A symlink is never followed or removed as a folder.
        if fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

/// Deletes `job-*` folders left in `root` by an earlier run. Leaves `ready` and anything else alone.
pub fn clear_leftover_jobs(root: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let is_job = entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(JOB_PREFIX));
        if is_job && entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

fn job_dir_of(root: &Path, path: &Path) -> Option<PathBuf> {
    if !path.starts_with(root) || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return None;
    }
    let job = path.parent()?;
    let name = job.file_name()?.to_str()?;
    if job.parent()? != root || !name.starts_with(JOB_PREFIX) {
        return None;
    }
    Some(job.to_path_buf())
}

fn job_name() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = JOB_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{JOB_PREFIX}{nanos}-{n}-{}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder under the system temp dir, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir().join(format!(
                "atlas-incoming-{name}-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
        fn root(&self) -> PathBuf {
            self.0.join("incoming")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn take_ready_without_a_folder_returns_nothing() {
        let s = Scratch::new("no-folder");
        let lock = Mutex::new(());
        assert!(take_ready(&s.root(), &lock).unwrap().is_empty());
        assert!(!s.root().exists());
    }

    #[test]
    fn take_ready_moves_files_into_a_job_sorted_by_name() {
        let s = Scratch::new("moves");
        let root = s.root();
        write(&root.join("ready/b.epub"), "b");
        write(&root.join("ready/a.epub"), "a");
        write(&root.join("ready/c.pdf"), "");
        let lock = Mutex::new(());

        let taken = take_ready(&root, &lock).unwrap();

        let names: Vec<String> = taken
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.epub", "b.epub", "c.pdf"]);
        assert!(taken
            .iter()
            .all(|p| p.parent().unwrap().parent().unwrap() == root));
        assert!(taken[0]
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("job-"));
        assert_eq!(fs::read_to_string(&taken[0]).unwrap(), "a");
        assert!(fs::read_dir(root.join("ready")).unwrap().next().is_none());
    }

    #[test]
    fn take_ready_leaves_folders_inside_ready_alone() {
        let s = Scratch::new("subfolders");
        let root = s.root();
        write(&root.join("ready/deep/inner.epub"), "x");
        write(&root.join("ready/top.epub"), "y");
        let lock = Mutex::new(());

        let taken = take_ready(&root, &lock).unwrap();

        assert_eq!(taken.len(), 1);
        assert!(root.join("ready/deep/inner.epub").is_file());
    }

    #[test]
    fn take_ready_with_only_a_folder_returns_nothing() {
        let s = Scratch::new("only-folder");
        let root = s.root();
        fs::create_dir_all(root.join("ready/Calibre")).unwrap();
        let lock = Mutex::new(());
        assert!(take_ready(&root, &lock).unwrap().is_empty());
        assert!(root.join("ready/Calibre").is_dir());
    }

    #[test]
    fn remove_job_dirs_deletes_only_the_job_folder() {
        let s = Scratch::new("remove");
        let root = s.root();
        write(&root.join("job-1/a.epub"), "a");
        write(&root.join("job-2/b.epub"), "b");
        write(&root.join("ready/c.epub"), "c");
        let paths = vec![root.join("job-1/a.epub")];

        remove_job_dirs(&root, &paths);

        assert!(!root.join("job-1").exists());
        assert!(root.join("job-2/b.epub").is_file());
        assert!(root.join("ready/c.epub").is_file());
    }

    #[test]
    fn remove_job_dirs_never_touches_paths_outside_the_incoming_folder() {
        let s = Scratch::new("outside");
        let root = s.root();
        write(&s.0.join("elsewhere/keep.epub"), "keep");
        write(&root.join("job-9/x.epub"), "x");
        let paths = vec![
            s.0.join("elsewhere/keep.epub"),
            root.join("job-9/../../elsewhere/keep.epub"),
            root.join("ready/loose.epub"),
            root.join("job-9"),
        ];

        remove_job_dirs(&root, &paths);

        assert!(s.0.join("elsewhere/keep.epub").is_file());
        // The folder itself is not a file inside it, and the path with ".." is refused, so job-9 stays.
        assert!(root.join("job-9/x.epub").is_file());
    }

    #[test]
    fn remove_job_dirs_ignores_a_folder_nested_deeper() {
        let s = Scratch::new("deeper");
        let root = s.root();
        write(&root.join("ready/job-3/x.epub"), "x");
        remove_job_dirs(&root, &[root.join("ready/job-3/x.epub")]);
        assert!(root.join("ready/job-3/x.epub").is_file());
    }

    #[test]
    fn clear_leftover_jobs_removes_old_jobs_and_keeps_ready() {
        let s = Scratch::new("leftover");
        let root = s.root();
        write(&root.join("job-old/a.epub"), "a");
        write(&root.join("job-older/b.epub"), "b");
        write(&root.join("ready/c.epub"), "c");
        write(&root.join("notes.txt"), "n");

        clear_leftover_jobs(&root).unwrap();

        assert!(!root.join("job-old").exists());
        assert!(!root.join("job-older").exists());
        assert!(root.join("ready/c.epub").is_file());
        assert!(root.join("notes.txt").is_file());
    }

    #[test]
    fn clear_leftover_jobs_without_a_folder_is_fine() {
        let s = Scratch::new("none");
        assert!(clear_leftover_jobs(&s.root()).is_ok());
    }
}
