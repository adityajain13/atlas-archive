//! Libraries clean their books again only when `typos::RULES` goes up. It is easy to change a
//! rule and forget the number, so the rule files are signed here together with it.

use archive_core::typos::RULES;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

/// The number and the files as they were when it was last looked at.
const SIGNED: (i64, &str) = (4, "d3271a73f72298a3");

#[test]
fn the_number_goes_up_with_the_rules() {
    // decide.rs and typos.rs have folders of their own beside them.
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files: Vec<PathBuf> = ["habits.rs", "repeats.rs", "rules.rs", "second.rs"]
        .map(|f| src.join(f))
        .into();
    for part in ["decide", "typos"] {
        files.push(src.join(format!("{part}.rs")));
        let inside = fs::read_dir(src.join(part)).unwrap();
        files.extend(inside.map(|e| e.unwrap().path()));
    }
    files.retain(|f| !f.ends_with("tests.rs"));
    files.sort();
    let mut h = Sha256::new();
    for file in files {
        h.update(fs::read_to_string(file).unwrap().replace("\r\n", "\n"));
    }
    let now: String = h
        .finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        (RULES, now.as_str()),
        SIGNED,
        "a rule file changed: raise RULES if books come out differently, then sign it here"
    );
}
