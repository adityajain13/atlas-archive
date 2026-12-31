use super::*;

#[test]
fn lists_load_sorted_and_non_empty() {
    let l = lists();
    assert!(l.known.len() > 100_000);
    assert!(l.common.len() > 5_000);
    assert!(l.misspelt.len() > 10_000);
    assert_eq!(l.misspelt.find("aaccess").map(str::trim), Some("access"));
}
