//! Which fics of the two sides are the same, and which originals have to be fetched.

use super::*;

/// Whether the other side's original becomes the current one. Newer choice first; then
/// more chapters, more words, and the larger sha256.
pub(super) fn original_wins(local: &FicState, remote: &FicState) -> bool {
    if remote.current.is_empty() || remote.current == local.current {
        return false;
    }
    if remote.current_at != local.current_at {
        return remote.current_at > local.current_at;
    }
    if remote.current_chapters != local.current_chapters {
        return remote.current_chapters > local.current_chapters;
    }
    if remote.current_words != local.current_words {
        return remote.current_words > local.current_words;
    }
    remote.current > local.current
}

/// Whether a local and a remote book are the same one, by one rule.
pub(super) type SameBook<'a> = dyn Fn(&FicState, &FicState) -> bool + 'a;

/// Pairs each remote book with the local book that is the same one, removed or not. Rules in
/// order: same uid, same site and number, same sha256 of any original, same title and author.
/// Each book is paired at most once, and a stronger rule goes first for every book, so two
/// books that only look alike never become one. A removed book on either side still pairs,
/// so a removal is never taken for a new book.
pub(super) fn match_all(entries: &[(i64, FicState)], remote: &[FicState]) -> Vec<Option<usize>> {
    let mut out: Vec<Option<usize>> = vec![None; remote.len()];
    let mut taken = vec![false; entries.len()];
    // Both sides go through books in uid order, so both make the same pairs.
    let mut ls: Vec<usize> = (0..entries.len()).collect();
    ls.sort_by(|a, b| entries[*a].1.uid.cmp(&entries[*b].1.uid));
    let mut rs: Vec<usize> = (0..remote.len()).collect();
    rs.sort_by(|a, b| remote[*a].uid.cmp(&remote[*b].uid));
    let named = |s: &Stamped, none: &str| !s.value.is_empty() && s.value != none;
    let name_of = |f: &FicState| {
        (named(&f.title, NO_TITLE) && named(&f.author, NO_AUTHOR))
            .then(|| (f.title.value.to_lowercase(), f.author.value.to_lowercase()))
    };
    let numbered = |f: &FicState| f.site != "other" && f.number.is_some();
    let rules: [&SameBook; 4] = [
        &|l, r| l.uid == r.uid,
        &|l, r| numbered(r) && l.site == r.site && l.number == r.number,
        &|l, r| l.shas.iter().any(|s| r.shas.contains(s)),
        // Two stories with different numbers on one site are two stories, whatever their names.
        &|l, r| {
            !(numbered(l) && numbered(r) && l.site == r.site)
                && name_of(r).is_some()
                && name_of(l) == name_of(r)
        },
    ];
    for rule in rules {
        for &r in &rs {
            if out[r].is_some() {
                continue;
            }
            let found = ls
                .iter()
                .copied()
                .find(|&l| !taken[l] && rule(&entries[l].1, &remote[r]));
            if let Some(l) = found {
                taken[l] = true;
                out[r] = Some(l);
            }
        }
    }
    out
}

/// Accepts a received original only when it is the sha it was asked for, is not too big
/// and opens as a book, the same checks an import makes.
pub(super) fn check_received(sha: &str, bytes: &[u8]) -> Result<()> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Error::Invalid(
            "A received book is larger than 200 MB.".into(),
        ));
    }
    if sha256_hex(bytes) != sha {
        return Err(Error::Invalid(
            "A received book did not match its checksum.".into(),
        ));
    }
    archive_core::epub::Epub::open(bytes)
        .map_err(|_| Error::Invalid("A received book could not be read.".into()))?;
    Ok(())
}

impl Library {
    /// The bytes of an original this library keeps, for the other side to receive.
    /// `None` for a sha this library does not hold.
    pub fn original_bytes(&self, sha: &str) -> Option<Vec<u8>> {
        let known: Option<i64> = {
            let conn = self.conn();
            conn.query_row(
                "SELECT 1 FROM originals WHERE sha256 = ?1",
                params![sha],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        };
        known?;
        fs::read(self.layout.original(sha)).ok()
    }

    /// What `apply` would do with `remote`. Reads only.
    pub fn plan(&self, remote: &LibraryState) -> Result<Plan> {
        let entries = self.export_entries()?;
        let mut plan = Plan::default();
        let mut needed: BTreeSet<String> = BTreeSet::new();
        let pairs = match_all(&entries, &remote.fics);
        for (rf, pair) in remote.fics.iter().zip(pairs) {
            match pair {
                None => {
                    if rf.removed {
                        continue;
                    }
                    plan.new_fics += 1;
                    if !self.layout.original(&rf.current).exists() {
                        needed.insert(rf.current.clone());
                    }
                }
                Some(i) => {
                    let l = &entries[i].1;
                    if rf.removed && !l.removed {
                        if !self.is_kept(&l.uid, &rf.uid, rf.removed_at)? {
                            plan.asks += 1;
                        }
                        continue;
                    }
                    if rf.removed || l.removed {
                        continue;
                    }
                    if original_wins(l, rf) && !self.layout.original(&rf.current).exists() {
                        needed.insert(rf.current.clone());
                    }
                    if merge_view(l) != merge_view(rf) {
                        plan.changed_fics += 1;
                    }
                }
            }
        }
        plan.needed_originals = needed.into_iter().collect();
        Ok(plan)
    }

    pub(super) fn is_kept(&self, uid_a: &str, uid_b: &str, removed_at: i64) -> Result<bool> {
        let conn = self.conn();
        let kept: Option<i64> = conn
            .query_row(
                "SELECT removed_at FROM kept_removals WHERE fic_uid = ?1 OR fic_uid = ?2",
                params![uid_a, uid_b],
                |r| r.get(0),
            )
            .optional()?;
        Ok(kept == Some(removed_at))
    }

    /// Checks one received original and keeps it on disk. Nothing is written to the
    /// database here, so it runs without the work lock.
    pub(super) fn store_received(&self, sha: &str, bytes: &[u8]) -> Result<()> {
        check_received(sha, bytes)?;
        write_atomic(&self.layout.original(sha), bytes)
    }
}
