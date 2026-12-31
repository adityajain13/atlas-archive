//! When a story was published and updated, and what that says about whether it is finished.

use super::*;

/// Seconds a one-chapter story counts as new, so it still reads as being written.
pub(super) const NEW_STORY_SECS: i64 = 60 * 86_400;

/// The full FF.net page's status. A story that says "Complete" is complete. More than one
/// chapter means it is still going. One chapter is still going only when it was published
/// within 60 days; with no readable date it is taken as finished.
pub(super) fn full_status(facts: &mut Facts, total: u32, published: Option<i64>, now: i64) {
    if let Some(known) = known_status(facts) {
        facts.status = Some(known);
        return;
    }
    let ongoing = total > 1 || published.is_some_and(|t| now - t <= NEW_STORY_SECS);
    facts.status = Some(if ongoing { "In-Progress" } else { "Complete" }.into());
}

/// The phone page only shows "Complete". Anything else is unknown, except a one-chapter
/// story whose date can be read, which follows the 60-day rule.
pub(super) fn phone_status(facts: &mut Facts, total: u32, published: Option<i64>, now: i64) {
    if known_status(facts).is_some() {
        facts.status = Some("Complete".into());
        return;
    }
    facts.status = None;
    if total != 1 {
        return;
    }
    if let Some(t) = published {
        let ongoing = now - t <= NEW_STORY_SECS;
        facts.status = Some(if ongoing { "In-Progress" } else { "Complete" }.into());
    }
}

/// "Complete" or "In-Progress" when the page states it, in any case.
pub(super) fn known_status(facts: &Facts) -> Option<String> {
    let s = facts.status.as_deref()?.to_ascii_lowercase();
    if s.contains("complete") {
        Some("Complete".into())
    } else if s.contains("in-progress") || s.contains("in progress") {
        Some("In-Progress".into())
    } else {
        None
    }
}

/// Unix seconds for a date like "Nov 2" or "Nov 2, 2025". With no year, the last such
/// date before `now` is meant.
pub(super) fn date_text_secs(text: &str, now: i64) -> Option<i64> {
    static DATE: OnceLock<Regex> = OnceLock::new();
    let re = DATE.get_or_init(|| {
        Regex::new(r"(?i)\b(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?\s+(\d{1,2})(?:,?\s+(\d{4}))?\b")
            .expect("valid pattern")
    });
    let c = re.captures(text)?;
    let month = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .position(|m| *m == c[1].to_ascii_lowercase())? as i64
        + 1;
    let day: i64 = c[2].parse().ok()?;
    if !(1..=31).contains(&day) {
        return None;
    }
    let days_now = now.div_euclid(86_400);
    let (now_year, _, _) = civil_from_days(days_now);
    let year = match c.get(3) {
        Some(y) => y.as_str().parse().ok()?,
        None => {
            // Last year's date is meant when this year's would be in the future.
            let this = days_from_civil(now_year, month, day);
            if this > days_now + 1 {
                now_year - 1
            } else {
                now_year
            }
        }
    };
    Some(days_from_civil(year, month, day) * 86_400)
}

/// The publish time from the full page's grey line, which FF.net writes as a Unix time.
pub(super) fn grey_published(doc: &Html) -> Option<i64> {
    static PUB: OnceLock<Regex> = OnceLock::new();
    let re = PUB.get_or_init(|| {
        Regex::new(r#"Published:\s*<[^>]*?data-xutime="(\d+)""#).expect("valid pattern")
    });
    let span = grey_span(doc)?;
    let inner = span.inner_html();
    re.captures(&inner)?[1].parse().ok()
}
