//! The word lists, and what they say about one word among its neighbours.

use super::*;

/// A sorted list held as one string and line offsets. Misspelt lines are "wrong right".
pub(super) struct WordList {
    pub(super) text: String,
    pub(super) starts: Vec<u32>,
    pub(super) ends: Vec<u32>,
}

impl WordList {
    pub(super) fn from_zlib(packed: &[u8]) -> WordList {
        let mut text = String::new();
        // A damaged list reads as empty; the tests check that each list loads.
        let _ = flate2::read::ZlibDecoder::new(packed).read_to_string(&mut text);
        let mut starts = Vec::new();
        let mut ends = Vec::new();
        let mut at = 0usize;
        for line in text.split('\n') {
            let line = line.trim_end_matches('\r');
            let end = at + line.len();
            if !line.is_empty() {
                starts.push(at as u32);
                ends.push(end as u32);
            }
            at = end + 1;
        }
        WordList { text, starts, ends }
    }

    pub(super) fn len(&self) -> usize {
        self.starts.len()
    }

    pub(super) fn line(&self, i: usize) -> &str {
        let s = self.starts[i] as usize;
        let e = self.ends[i] as usize;
        self.text.get(s..e).unwrap_or("")
    }

    /// The text after the first space of the entry for `needle`, or "" when the
    /// entry has none. `None` when the word is not in the list.
    pub(super) fn find(&self, needle: &str) -> Option<&str> {
        let (mut lo, mut hi) = (0usize, self.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let line = self.line(mid);
            let key = line.split(' ').next().unwrap_or("");
            match key.cmp(needle) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    return Some(line.get(key.len()..).unwrap_or("").trim_start_matches(' '))
                }
            }
        }
        None
    }
}

pub(super) struct Lists {
    pub(super) known: WordList,
    pub(super) common: WordList,
    pub(super) misspelt: WordList,
}

pub(super) fn lists() -> &'static Lists {
    static LISTS: OnceLock<Lists> = OnceLock::new();
    LISTS.get_or_init(|| Lists {
        known: WordList::from_zlib(include_bytes!("../../data/known.txt.z")),
        common: WordList::from_zlib(include_bytes!("../../data/common.txt.z")),
        misspelt: WordList::from_zlib(include_bytes!("../../data/misspelt.txt.z")),
    })
}

pub(super) fn is_known(word: &str) -> bool {
    lists().known.find(word).is_some()
}

pub(super) fn is_common(word: &str) -> bool {
    lists().common.find(word).is_some()
}

/// Doubled words that are always a mistake when repeated.
pub(super) const DOUBLED_FIX: &[&str] = &[
    "the", "a", "an", "of", "to", "and", "or", "but", "if", "than", "from", "as", "they", "we",
    "would", "could", "should", "been", "your", "our", "their", "its", "into",
];

/// Doubled words that may be a deliberate repeat; the person decides.
pub(super) const DOUBLED_ASK: &[&str] = &[
    "for", "with", "at", "by", "be", "this", "these", "those", "was", "were", "is", "are", "in",
    "on", "it", "he", "she", "him", "what", "who", "which", "when", "where", "have", "has", "did",
    "not", "me", "us", "two", "one", "her",
];

/// "gave her her coat": one is who, the other is whose.
pub(super) const GIVES: &[&str] = &[
    "ask", "asked", "bring", "bringing", "brought", "buy", "cost", "costs", "costing", "gave",
    "get", "give", "given", "gives", "giving", "got", "hand", "handed", "handing", "hands", "keep",
    "lend", "lent", "let", "made", "make", "makes", "making", "offer", "offered", "pass", "passed",
    "passing", "read", "return", "returned", "sent", "show", "showed", "shown", "taught", "teach",
    "tell", "telling", "tells", "told", "took", "wish", "wished",
];

/// "went in in a hurry": what follows a second "in" that belongs there.
pub(super) const IN_TIME: &[&str] = &[
    "about", "less", "under", "one", "two", "three", "four", "five", "ten", "time", "order",
    "case", "front", "seconds", "minutes",
];

pub(super) const MOMENTS: &[&str] = &[
    "few", "sec", "second", "minute", "moment", "bit", "while", "hurry", "day", "week", "rush",
];

/// Said on purpose twice: "all there is is fog", "four four two".
pub(super) const PAIRED: &[&str] = &["is", "was", "are", "were", "did", "has"];

pub(super) const PAIR_LEADS: &[&str] =
    &["i", "he", "she", "it", "this", "they", "you", "we", "there"];

pub(super) const JOINERS: &[&str] = &[
    "and", "but", "so", "as", "when", "if", "because", "then", "while", "or", "for", "since",
    "though", "that", "until",
];

pub(super) const NUMBERS: &[&str] = &[
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];

/// Words from other languages, clipped words and slang that are one letter from a common
/// English word. They are not mistakes.
pub(super) const LEAVE: &[&str] = &[
    "adorkable",
    "bleah",
    "cobre",
    "gotta",
    "hadta",
    "midol",
    "musta",
    "oughta",
    "parentis",
    "potahto",
    "premo",
    "shoulda",
    "skulle",
    "smexy",
    "soeur",
    "useta",
    "vilja",
    "wanta",
    "woulda",
];

/// Function words that can sit on either side of a run-together word ("cameto").
pub(super) const GLUE: &[&str] = &[
    "to", "the", "of", "and", "was", "that", "with", "his", "from", "have", "had", "were", "they",
    "their", "would", "this",
];

pub(super) const ENDINGS: &[&str] = &[
    "ed", "ing", "s", "es", "ly", "er", "est", "y", "ish", "able", "ness", "less", "like", "ful",
    "ers", "en",
];

pub(super) const PREFIXES: &[&str] = &[
    "un", "re", "over", "out", "under", "non", "pre", "mis", "super", "anti", "half", "semi",
    "mini",
];

/// A block of mostly unknown words is another or an invented language: no fixes.
/// Under 70% of its lower-case words known means no fixes.
pub(super) fn mostly_known(vis: &[Vis]) -> bool {
    let (mut total, mut known) = (0usize, 0usize);
    for run in letter_runs(vis) {
        if run.e - run.s < 2 {
            continue;
        }
        let prev_ok = prev_char(vis, run.s).is_none_or(|c| !(c.is_alphanumeric() || c == '\''));
        let next_ok = next_char(vis, run.e).is_none_or(|c| !(c.is_alphanumeric() || c == '\''));
        if !(prev_ok && next_ok) {
            continue;
        }
        let text = text_of(vis, run);
        if !text.chars().all(|c| c.is_ascii_lowercase()) {
            continue;
        }
        total += 1;
        if is_known(&text) {
            known += 1;
        }
    }
    total == 0 || known * 10 >= total * 7
}

/// True when `word` is ASCII and is covered by a known stem plus a usual ending or prefix,
/// or by two known words of three letters or more.
pub(super) fn grown(word: &str) -> bool {
    let n = word.len();
    for end in ENDINGS {
        if word.ends_with(end) && n - end.len() >= 3 {
            let stem = &word[..n - end.len()];
            if is_known(stem) || is_known(&format!("{stem}e")) {
                return true;
            }
            let sb = stem.as_bytes();
            if sb.len() > 3
                && sb[sb.len() - 1] == sb[sb.len() - 2]
                && is_known(&stem[..stem.len() - 1])
            {
                return true;
            }
        }
    }
    for prefix in PREFIXES {
        if word.starts_with(prefix) && n - prefix.len() >= 3 && is_known(&word[prefix.len()..]) {
            return true;
        }
    }
    for i in 3..n.saturating_sub(2) {
        if n - i >= 3 && is_known(&word[..i]) && is_known(&word[i..]) {
            return true;
        }
    }
    false
}

/// The split of a run-together word, when there is exactly one. Both halves are two
/// letters or more, one half is a glue word and the other is common.
pub(super) fn split_once(word: &str) -> Option<(String, String)> {
    let n = word.len();
    if n < 4 {
        return None;
    }
    let mut found = None;
    let mut count = 0usize;
    for j in 2..=n - 2 {
        let (a, b) = (&word[..j], &word[j..]);
        if (GLUE.contains(&a) && is_common(b)) || (GLUE.contains(&b) && is_common(a)) {
            count += 1;
            found = Some((a.to_string(), b.to_string()));
        }
    }
    if count == 1 {
        found
    } else {
        None
    }
}

/// Common words (4 letters or more) one edit away from `word`, each listed once.
pub(super) fn near_common(word: &str) -> Vec<String> {
    let bytes = word.as_bytes();
    let n = bytes.len();
    let mut found = BTreeSet::new();
    let mut consider = |cand: Vec<u8>| {
        if let Ok(text) = String::from_utf8(cand) {
            if text.len() >= 4 && text != word && is_common(&text) {
                found.insert(text);
            }
        }
    };
    for i in 0..n {
        let mut del = bytes.to_vec();
        del.remove(i);
        consider(del);
    }
    for i in 0..n.saturating_sub(1) {
        let mut swapped = bytes.to_vec();
        swapped.swap(i, i + 1);
        consider(swapped);
    }
    for i in 0..n {
        for c in b'a'..=b'z' {
            if c != bytes[i] {
                let mut rep = bytes.to_vec();
                rep[i] = c;
                consider(rep);
            }
        }
    }
    for i in 0..=n {
        for c in b'a'..=b'z' {
            let mut ins = bytes.to_vec();
            ins.insert(i, c);
            consider(ins);
        }
    }
    found.into_iter().collect()
}

/// Whether a spelling question may be asked about `tokens[index]`: long enough,
/// not grown from known words, and both neighbours (when they touch it) known.
pub(super) fn spelling_ok(vis: &[Vis], toks: &[Tok], index: usize, min_len: usize) -> bool {
    let tok = &toks[index];
    if tok.text.len() < min_len || grown(&tok.text) {
        return false;
    }
    let before = index.checked_sub(1).map(|i| &toks[i]);
    let after = toks.get(index + 1);
    let touches = |other: &Tok, is_before: bool| {
        if is_before {
            one_space_between(vis, other.e, tok.s)
        } else {
            one_space_between(vis, tok.e, other.s)
        }
    };
    let unknown = |other: &Tok| !is_known(&other.text.to_ascii_lowercase());
    if let Some(b) = before {
        if touches(b, true) && unknown(b) {
            return false;
        }
    }
    if let Some(a) = after {
        if touches(a, false) && unknown(a) {
            return false;
        }
    }
    true
}

/// Whether a doubled word that is asked about is good English where it stands.
pub(super) fn meant_twice(vis: &[Vis], toks: &[Tok], i: usize) -> bool {
    let word = toks[i + 1].text.as_str();
    let near = |at: Option<usize>, a_first: bool| -> Option<String> {
        let t = toks.get(at?)?;
        let touches = if a_first {
            one_space_between(vis, t.e, toks[i].s)
        } else {
            one_space_between(vis, toks[i + 1].e, t.s)
        };
        touches.then(|| t.text.to_ascii_lowercase())
    };
    let follows = |a: usize| {
        let (x, y) = (toks.get(a)?, toks.get(a + 1)?);
        one_space_between(vis, x.e, y.s).then_some((x, y))
    };
    let before = near(i.checked_sub(1), true).unwrap_or_default();
    let after = near(Some(i + 2), false).unwrap_or_default();
    let earlier = i
        .checked_sub(2)
        .and_then(follows)
        .map(|(x, _)| x.text.to_ascii_lowercase())
        .unwrap_or_default();
    let later = follows(i + 2).map_or("", |(_, y)| y.text.as_str());
    let (before, after, earlier) = (before.as_str(), after.as_str(), earlier.as_str());
    match word {
        "her" => GIVES.contains(&before) && !after.is_empty(),
        "in" => IN_TIME.contains(&after) || (after == "a" && MOMENTS.contains(&later)),
        _ if NUMBERS.contains(&word) => NUMBERS.contains(&before) || NUMBERS.contains(&after),
        _ if PAIRED.contains(&word) => {
            (before == "that" && earlier == "those")
                || (PAIR_LEADS.contains(&before)
                    && !earlier.is_empty()
                    && !JOINERS.contains(&earlier))
        }
        _ => false,
    }
}

/// What a doubled word was more likely meant to be, when that is not the word once:
/// "in in instant" is "in an instant", and "what is is" is "what is it".
pub(super) fn slip_of(vis: &[Vis], toks: &[Tok], i: usize) -> Option<String> {
    let (a, b) = (&toks[i], &toks[i + 1]);
    let after = toks
        .get(i + 2)
        .filter(|t| one_space_between(vis, b.e, t.s))
        .map(|t| t.text.as_str());
    let before = i
        .checked_sub(1)
        .map(|p| &toks[p])
        .filter(|t| one_space_between(vis, t.e, a.s))
        .map(|t| t.text.to_ascii_lowercase());
    match b.text.as_str() {
        "in" => match after? {
            "instant" | "effort" | "attempt" | "hour" | "instance" | "alley" | "envelope" => {
                Some(format!("{} an", a.text))
            }
            "moment" | "flash" | "minute" | "second" | "hurry" | "way" | "while" | "row" => {
                Some(format!("{} a", a.text))
            }
            _ => None,
        },
        "is" => matches!(before?.as_str(), "what" | "who" | "where" | "how" | "when")
            .then(|| format!("{} it", a.text)),
        _ => None,
    }
}

/// The word was cut off in the middle by the speaker: "it is Wednes- no, Friday".
pub(super) fn cut_off(vis: &[Vis], tok: &Tok) -> bool {
    let mut at = tok.e;
    while at < vis.len() && vis[at].ch == ' ' {
        at += 1;
    }
    let Some(next) = vis.get(at).map(|v| v.ch) else {
        return false;
    };
    let dots = next == '.' && vis.get(at + 1).is_some_and(|v| v.ch == '.');
    if !(dots || matches!(next, '\u{2026}' | '\u{2013}' | '\u{2014}' | '-')) {
        return false;
    }
    let list = &lists().common;
    let (mut lo, mut hi) = (0usize, list.len());
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if list.line(mid) < tok.text.as_str() {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo < list.len() && list.line(lo).starts_with(&tok.text)
}

/// Sounds that change in an accent or a lisp written out: what is on the page, what is meant.
pub(super) const ACCENTS: &[(&str, &str)] = &[
    ("w", "r"),
    ("w", "l"),
    ("v", "w"),
    ("z", "s"),
    ("s", "z"),
    ("d", "th"),
    ("z", "th"),
    ("f", "th"),
    ("v", "th"),
    ("sh", "s"),
    ("ss", "s"),
    ("in", "ing"),
    ("ah", "a"),
    ("t", "d"),
    ("b", "p"),
    ("k", "g"),
];

/// Whether `word` is `right` said with an accent: one sound swapped for another.
pub(super) fn accent_swap(word: &str, right: &str) -> bool {
    ACCENTS.iter().any(|(said, meant)| {
        word.match_indices(said).any(|(at, _)| {
            word[..at].len() + meant.len() + word.len() - at - said.len() == right.len()
                && right.starts_with(&word[..at])
                && right[at..].starts_with(meant)
                && right[at + meant.len()..] == word[at + said.len()..]
        })
    })
}

/// How many other words of the same speech are not English: an accent, a dialect, a lisp.
/// Only speech counts, from one quotation mark to the next. A word the book uses often is
/// one of its own (a spell, a gadget), not an accent.
pub(super) fn odd_words_near(
    vis: &[Vis],
    toks: &[Tok],
    index: usize,
    counts: &HashMap<String, u32>,
) -> usize {
    let is_quote = |c: char| matches!(c, '"' | '\u{201c}' | '\u{201d}');
    let t = &toks[index];
    let from = vis[..t.s].iter().rposition(|v| is_quote(v.ch)).unwrap_or(0);
    let to = vis[t.e..]
        .iter()
        .position(|v| is_quote(v.ch))
        .map_or(vis.len(), |p| t.e + p);
    toks.iter()
        .filter(|o| o.s >= from && o.e <= to && o.s != t.s && o.lower && o.text.len() > 1)
        .filter(|o| !is_known(&o.text) && lists().misspelt.find(&o.text).is_none())
        .filter(|o| counts.get(&o.text).copied().unwrap_or(0) <= 3)
        .filter(|o| split_once(&o.text).is_none())
        .count()
}

/// Speech is odd on purpose here, or the word is a real one from elsewhere.
pub(super) fn left_alone(
    vis: &[Vis],
    toks: &[Tok],
    index: usize,
    right: &str,
    odd: usize,
    counts: &HashMap<String, u32>,
) -> bool {
    let t = &toks[index];
    LEAVE.contains(&t.text.as_str())
        || cut_off(vis, t)
        || accent_swap(&t.text, right)
        || odd_words_near(vis, toks, index, counts) > odd
}
