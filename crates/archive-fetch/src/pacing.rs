//! The wait the page side must keep between loads of the two sites. The clock is passed in,
//! so the tests can check exact waits.
//!
//! Rules: the first page of a fic waits until 15 seconds have passed since the last load from
//! that site (0 when there was none). FF.net pages within one fic wait a random 9 to 15
//! seconds. AO3 is one page per work, so the 15 second rule applies between works.

use crate::Site;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Gap kept between the start of one fic's loads and the next fic's first load, per site.
pub const FIRST_PAGE_GAP: Duration = Duration::from_secs(15);
/// Shortest wait between FF.net pages of one fic, in milliseconds.
pub const BETWEEN_MIN_MS: u64 = 9_000;
/// Longest wait between FF.net pages of one fic, in milliseconds.
pub const BETWEEN_MAX_MS: u64 = 15_000;

/// Keeps the last load time per site and answers the wait for each step.
#[derive(Debug, Clone)]
pub struct Pacer {
    /// When the page side is next allowed to load from each site.
    next_load: HashMap<Site, Instant>,
    state: u64,
}

impl Pacer {
    /// `seed` drives the random waits. The app seeds it from the clock; tests use a fixed value.
    pub fn new(seed: u64) -> Pacer {
        Pacer {
            next_load: HashMap::new(),
            state: seed,
        }
    }

    /// Wait in milliseconds before the first page of a fic on `site`. Records the load.
    pub fn first_page_wait(&mut self, site: Site, now: Instant) -> u64 {
        let wait = match self.next_load.get(&site) {
            Some(&last) => (last + FIRST_PAGE_GAP)
                .checked_duration_since(now)
                .map_or(0, |d| d.as_millis() as u64),
            None => 0,
        };
        self.next_load
            .insert(site, now + Duration::from_millis(wait));
        wait
    }

    /// Wait in milliseconds before the next FF.net page of the same fic. Records the load.
    pub fn between_pages_wait(&mut self, site: Site, now: Instant) -> u64 {
        let span = BETWEEN_MAX_MS - BETWEEN_MIN_MS + 1;
        let wait = BETWEEN_MIN_MS + self.next_u64() % span;
        self.next_load
            .insert(site, now + Duration::from_millis(wait));
        wait
    }

    /// The moment the page side may next load from `site`, when a load was recorded.
    pub fn next_allowed(&self, site: Site) -> Option<Instant> {
        self.next_load.get(&site).copied()
    }

    /// SplitMix64: small, fast, and good enough for spreading waits.
    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_load_waits_for_nothing_and_a_quick_second_fic_waits_out_the_gap() {
        let t0 = Instant::now();
        let mut p = Pacer::new(7);
        assert_eq!(p.first_page_wait(Site::Ffnet, t0), 0);
        // Nothing else was loaded, so a fic started 3 seconds later waits the rest of 15.
        assert_eq!(
            p.first_page_wait(Site::Ffnet, t0 + Duration::from_secs(3)),
            12_000
        );
    }

    #[test]
    fn the_gap_is_per_site() {
        let t0 = Instant::now();
        let mut p = Pacer::new(7);
        p.first_page_wait(Site::Ffnet, t0);
        assert_eq!(p.first_page_wait(Site::Ao3, t0), 0);
    }

    #[test]
    fn after_fifteen_seconds_nothing_is_owed() {
        let t0 = Instant::now();
        let mut p = Pacer::new(7);
        p.first_page_wait(Site::Ao3, t0);
        assert_eq!(
            p.first_page_wait(Site::Ao3, t0 + Duration::from_secs(15)),
            0
        );
    }

    #[test]
    fn between_pages_is_random_within_nine_to_fifteen_seconds() {
        let t0 = Instant::now();
        let mut p = Pacer::new(42);
        let mut seen = std::collections::BTreeSet::new();
        for i in 0..200 {
            let w = p.between_pages_wait(Site::Ffnet, t0 + Duration::from_secs(i * 100));
            assert!((BETWEEN_MIN_MS..=BETWEEN_MAX_MS).contains(&w), "{w}");
            seen.insert(w);
        }
        assert!(
            seen.len() > 50,
            "waits should vary, got {} values",
            seen.len()
        );
    }

    #[test]
    fn the_same_seed_gives_the_same_waits() {
        let t0 = Instant::now();
        let a: Vec<u64> = {
            let mut p = Pacer::new(9);
            (0..5)
                .map(|_| p.between_pages_wait(Site::Ffnet, t0))
                .collect()
        };
        let b: Vec<u64> = {
            let mut p = Pacer::new(9);
            (0..5)
                .map(|_| p.between_pages_wait(Site::Ffnet, t0))
                .collect()
        };
        assert_eq!(a, b);
    }

    #[test]
    fn a_page_wait_moves_the_next_allowed_time_forward() {
        let t0 = Instant::now();
        let mut p = Pacer::new(1);
        let w = p.between_pages_wait(Site::Ffnet, t0);
        assert_eq!(
            p.next_allowed(Site::Ffnet),
            Some(t0 + Duration::from_millis(w))
        );
        // The next fic's first page then waits for that load plus 15 seconds.
        assert_eq!(p.first_page_wait(Site::Ffnet, t0), w + 15_000);
    }
}
