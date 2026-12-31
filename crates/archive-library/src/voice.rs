//! The voice that reads aloud on the phone. The phone downloads one archive once; it is checked
//! against the one this app was made with, and unpacked here.

use crate::error::{Error, Result};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path};

/// Where the archive comes from, its size in bytes, and what it must be.
pub const URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/vits-piper-en_GB-alba-medium.tar.bz2";
pub const BYTES: u64 = 67_212_349;
const SHA256: &str = "fcd45962906933eec4431d3688f7d74aaac8713c87c6717f91fd3b23463aa1a1";
/// The folder in the archive.
const INSIDE: &str = "vits-piper-en_GB-alba-medium";
/// Written last, so that a voice unpacked halfway is not taken for a whole one.
const DONE: &str = "voice.ok";

/// Whether the voice is in `folder`, whole.
pub fn ready(folder: &Path) -> bool {
    fs::read_to_string(folder.join(DONE)).is_ok_and(|s| s == SHA256)
}

/// Checks the downloaded archive and unpacks it into `folder`. The archive goes either way.
pub fn unpack(archive: &Path, folder: &Path) -> Result<()> {
    let done = unpack_as(archive, folder, SHA256, INSIDE);
    let _ = fs::remove_file(archive);
    if done.is_err() {
        let _ = fs::remove_dir_all(folder);
    }
    done
}

fn unpack_as(archive: &Path, folder: &Path, sha: &str, inside: &str) -> Result<()> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(archive)?, &mut hash)?;
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != sha {
        return Err(Error::Invalid(
            "The voice did not arrive as it should. Try again.".into(),
        ));
    }
    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }
    fs::create_dir_all(folder)?;
    let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(File::open(archive)?));
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let Ok(rest) = path.strip_prefix(inside) else {
            continue;
        };
        if !rest.components().all(|c| matches!(c, Component::Normal(_))) {
            continue;
        }
        let to = folder.join(rest);
        match entry.header().entry_type() {
            tar::EntryType::Directory => fs::create_dir_all(&to)?,
            tar::EntryType::Regular => {
                if let Some(dir) = to.parent() {
                    fs::create_dir_all(dir)?;
                }
                io::copy(&mut entry.by_ref(), &mut File::create(&to)?)?;
            }
            // No links or anything else.
            _ => {}
        }
    }
    fs::write(folder.join(DONE), sha)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_is_checked_and_unpacked() {
        let dir = std::env::temp_dir().join(format!("fa-voice-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("v.tar.bz2");
        let mut tar = tar::Builder::new(bzip2::write::BzEncoder::new(
            Vec::new(),
            bzip2::Compression::fast(),
        ));
        for name in ["v/tokens.txt", "v/data/en_dict", "other/no.txt"] {
            let mut h = tar::Header::new_gnu();
            h.set_size(5);
            h.set_mode(0o644);
            tar.append_data(&mut h, name, &b"words"[..]).unwrap();
        }
        let bytes = tar.into_inner().unwrap().finish().unwrap();
        fs::write(&archive, &bytes).unwrap();
        let sha = crate::files::sha256_hex(&bytes);
        let to = dir.join("voice");

        assert!(
            unpack_as(&archive, &to, SHA256, "v").is_err(),
            "not the one we know"
        );
        unpack_as(&archive, &to, &sha, "v").unwrap();
        assert_eq!(fs::read(to.join("data/en_dict")).unwrap(), b"words");
        assert!(!to.join("no.txt").exists() && !dir.join("other").exists());
        assert!(!ready(&to), "another voice is not this one");
        fs::write(to.join(DONE), SHA256).unwrap();
        assert!(ready(&to));

        fs::write(&archive, "half").unwrap();
        assert!(unpack(&archive, &to).is_err());
        assert!(!archive.exists() && !to.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// ARCHIVE_VOICE=<the archive> cargo test --release -- --ignored the_real_voice --nocapture
    #[test]
    #[ignore = "needs the archive"]
    fn the_real_voice() {
        let from = std::env::var("ARCHIVE_VOICE").unwrap();
        let copy = std::env::temp_dir().join("fa-voice-real.tar.bz2");
        fs::copy(from, &copy).unwrap();
        assert_eq!(fs::metadata(&copy).unwrap().len(), BYTES);
        let to = std::env::temp_dir().join("fa-voice-real");
        let start = std::time::Instant::now();
        unpack(&copy, &to).unwrap();
        println!("{:?}", start.elapsed());
        assert!(
            ready(&to)
                && to.join("en_GB-alba-medium.onnx").exists()
                && to.join("espeak-ng-data/phontab").exists()
        );
        fs::remove_dir_all(&to).unwrap();
    }
}
