//! Libraries clean their books again only when `typos::RULES` goes up. It is easy to change a
//! rule and forget the number, so the rule files are signed here together with it.

use archive_core::typos::RULES;
use sha2::{Digest, Sha256};

/// The number and the files as they were when it was last looked at.
const SIGNED: (i64, &str) = (4, "1a8522fa4d3aeb33");

#[test]
fn the_number_goes_up_with_the_rules() {
    let mut h = Sha256::new();
    for file in [
        include_str!("../src/decide.rs"),
        include_str!("../src/habits.rs"),
        include_str!("../src/repeats.rs"),
        include_str!("../src/rules.rs"),
        include_str!("../src/second.rs"),
        include_str!("../src/typos.rs"),
    ] {
        h.update(file.replace("\r\n", "\n"));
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
