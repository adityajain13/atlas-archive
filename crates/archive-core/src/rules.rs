//! Weighted signals for note text (positive weights) and story text (negative
//! weights, "counter-signals"). Each signal carries a plain reason string.
//!
//! Matches that sit inside quotation marks are ignored for author-ish phrases,
//! because dialogue can say "review" or "update" without the author speaking.

use crate::blocks::{Block, Doc};
use crate::report::Category;
use regex::Regex;
use std::collections::{BTreeSet, HashSet};
use std::sync::OnceLock;

/// Weight at or above which a positive signal counts as strong.
pub const STRONG: i32 = 3;
/// Weight at or below which a counter-signal counts as strong.
pub const STRONG_COUNTER: i32 = -3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signal {
    pub family: &'static str,
    /// Positive for note evidence, negative for story evidence.
    pub weight: i32,
    pub reason: String,
    pub category: Category,
    /// An explicit label or structural mark, which can cut on its own.
    pub explicit: bool,
}

impl Signal {
    fn note(family: &'static str, weight: i32, reason: &str, category: Category) -> Self {
        Signal {
            family,
            weight,
            reason: reason.to_string(),
            category,
            explicit: false,
        }
    }

    fn label(family: &'static str, weight: i32, reason: &str, category: Category) -> Self {
        Signal {
            explicit: true,
            ..Signal::note(family, weight, reason, category)
        }
    }

    fn counter(family: &'static str, weight: i32, reason: &str) -> Self {
        Signal::note(family, weight, reason, Category::AuthorNote)
    }
}

/// Totals over a set of signals.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tally {
    pub note: i32,
    pub counter: i32,
    pub strong_counter: bool,
    pub explicit: bool,
    pub strong_families: BTreeSet<&'static str>,
}

pub fn tally<'a>(signals: impl IntoIterator<Item = &'a Signal>) -> Tally {
    let mut t = Tally::default();
    for s in signals {
        if s.weight > 0 {
            t.note += s.weight;
            if s.explicit {
                t.explicit = true;
            }
            if s.weight >= STRONG {
                t.strong_families.insert(s.family);
            }
        } else {
            t.counter -= s.weight;
            if s.weight <= STRONG_COUNTER {
                t.strong_counter = true;
            }
        }
    }
    t
}

struct Patterns {
    label: Regex,
    note_start: Regex,
    ao3_link: Regex,
    note_label: Regex,
    disclaimer: Regex,
    disclaimer_weak: Regex,
    review_word: Regex,
    review_address: Regex,
    review_strong: Regex,
    platform: Regex,
    beta_thanks: Regex,
    schedule: Regex,
    thanks_reading: Regex,
    thanks_weak: Regex,
    signoff: Regex,
    enjoy_weak: Regex,
    chatter: Regex,
    recap_label: Regex,
    cw_label: Regex,
    warning_weak: Regex,
    salutation: Regex,
    signed_letter: Regex,
    narr_third: Regex,
    narr_first: Regex,
    narr_writing: Regex,
    said_tag: Regex,
    reply: Regex,
    greeting: Regex,
    chapter_talk: Regex,
    update: Regex,
    writing: Regex,
    writing_term: Regex,
    chat: Regex,
    dated: Regex,
    tbc: Regex,
    important: Regex,
    important_talk: Regex,
    address: Regex,
    voice: Vec<(Regex, &'static str, i32, &'static str)>,
    dating: Regex,
}

/// Leading decoration allowed before a label: brackets, asterisks, tildes, dashes.
const LEAD: &str = r"^[\[(*_~\-|\s]*";

/// Author-voice phrases outside quotation marks: (pattern, family, weight, reason).
/// Strong phrases weigh 3 and medium ones 2. Story text that matches (a character's
/// dating profile, a character uploading a file) is held back by the narration counters.
fn voice_patterns() -> Vec<(Regex, &'static str, i32, &'static str)> {
    let r = |s: &str| Regex::new(s).expect("valid pattern");
    let strong = "voice-strong";
    let medium = "voice-medium";
    vec![
        (
            r(
                r"(?i)\b(?:sorry|apologi[sz]e)\b.{0,50}\b(?:delay|late|wait|long)\b.{0,50}\b(?:updat\w*|post\w*|upload\w*|chapters?)\b",
            ),
            strong,
            3,
            "apologises for a delay in updating or posting",
        ),
        (
            r(
                r"(?i)\bI(?:'ve| have| just)?\s+(?:just\s+)?(?:uploaded|posted|put up)\b.{0,40}\b(?:chapters?|story|fic|updates?|documents?)\b|\b(?:uploading|posting) (?:this|the|a|my|another)?\s*(?:chapters?|updates?|story|fic)\b",
            ),
            strong,
            3,
            "says they are uploading or posting chapters or a document",
        ),
        (
            r(r"(?i)\bmy (?:website|profile)\b|\blinked on my profile\b"),
            strong,
            3,
            "points to the author's website or profile",
        ),
        (
            r(r"(?i)\banother chapter for you\b"),
            strong,
            3,
            "announces another chapter for readers",
        ),
        (
            r(r"(?i)\bmy other (?:story|stories|fics?|works?)\b"),
            strong,
            3,
            "points to the author's other story",
        ),
        (
            r(r"(?i)\btakes? place (?:after|before) (?:chapter|ch\.?)\s*\d+\b"),
            strong,
            3,
            "says where the story sits relative to a chapter",
        ),
        (
            r(
                r"(?i)\b(?:rated m|m[- ]rated)\b.{0,60}\b(?:reasons?|scenes?|content|warn\w*)\b|\b(?:reasons?|scenes?|content|warn\w*)\b.{0,60}\b(?:rated m|m[- ]rated)\b",
            ),
            strong,
            3,
            "explains an M rating or its content",
        ),
        (
            r(
                r"(?i)\bI (?:own|do own) (?:neither|none|nothing)\b.{0,60}\b(?:characters?|series|franchise)\b",
            ),
            strong,
            3,
            "disclaims owning the characters or series",
        ),
        (
            r(r"(?i)\bhope you (?:enjoy|enjoyed|like|liked)\b|\bdo enjoy\b"),
            medium,
            2,
            "hopes readers enjoy it",
        ),
        (
            r(r"(?i)\bthank(?:s| you) (?:so much |a lot )?for (?:sticking|bearing) with\b"),
            medium,
            2,
            "thanks readers for sticking with the story",
        ),
        (
            r(r"(?i)\bthe support (?:here|on this (?:story|fic))\b"),
            medium,
            2,
            "thanks the support on this story",
        ),
        (
            r(
                r"(?i)\b(?:merry christmas|happy (?:holidays|new year|halloween|thanksgiving|easter)|good (?:morning|evening|afternoon|night)),?\s+(?:everyone|all|guys|y'?all|folks|readers)\b",
            ),
            medium,
            2,
            "greets a group with a season or time of day",
        ),
        (
            r(r"(?i)\bbrand[- ]new (?:story|fic)\b"),
            medium,
            2,
            "calls the story brand new",
        ),
        (
            r(r"(?i)\b(?:hi|hello|hey)\s+(?:everybody|everyone|folks|all|y'?all)\b"),
            "greeting",
            3,
            "greets everybody, everyone, folks or all",
        ),
        (
            r(
                r"(?i)\bmy new story\b|\bchapter (?:\d+|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve) of the new story\b|\bhere is chapter (?:\d+|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\b",
            ),
            strong,
            3,
            "announces a new story or a numbered chapter",
        ),
        (
            r(r"(?i)\bmanaged to (?:upload|post)\b|\bdoc manager\b"),
            strong,
            3,
            "says the chapter was uploaded or posted, or names the document manager",
        ),
        (
            r(
                r"(?i)\b(?:until|till) (?:the )?next (?:chapter|time|one|update)\b|\bchapter done\b|\bnext up\b",
            ),
            medium,
            2,
            "signs off to the next chapter or names what is next",
        ),
        (
            r(r"(?i)\bhope you (?:like|liked) (?:it|this)\b"),
            medium,
            2,
            "hopes readers like the chapter",
        ),
        (
            r(r"(?i)\bthe story\b.{0,40}\bupdat\w*|\bupdat\w*.{0,40}\bthe story\b"),
            medium,
            2,
            "talks about updating the story",
        ),
    ]
}

fn pats() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| {
        let r = |s: &str| Regex::new(s).expect("valid pattern");
        let lead = |body: &str| r(&format!("(?i){LEAD}(?:{body})"));
        Patterns {
            label: lead(r"a/n\b|an\s*#?\s*\d*\s*(?:[:.!)\-]|$)|auth(?:or|ors)'?s?\s+notes?\b(?:\s*#?\s*\d+)?|disclaimer\b|beta(?:'d)?\s*(?:by|:)|unbeta'?d\b|prompt\s*:|written for\b|song rec\b"),
            note_start: lead(r"a/n\b|an\s*#?\s*\d*\s*(?:[:.!)\-]|$)|auth(?:or|ors)'?s?\s+notes?\b(?:\s*#?\s*\d+)?"),
            ao3_link: r(r"(?i)see the end of the chapter for (?:more )?notes"),
            note_label: lead(r"note\s*:"),
            disclaimer: r(r"(?i)\b(?:i do not own|i don['\u{2019}]?t own)\b[^.!?]{0,40}\b(?:characters?|them|it|these|those|anything|the franchise|the series|rowling|jk|canon)\b|\b(?:no copyright|no infringement|do not profit|don['\u{2019}]?t profit|no profit|make no money|all rights to)\b"),
            disclaimer_weak: r(r"(?i)\bbelongs? to\b|\bi do not own\b"),
            review_word: r(r"(?i)\b(?:reviews?|kudos|comments?|subscribe)\b"),
            review_address: r(r"(?i)\b(?:please|pls|plz|would you|could you|let me know|leave|drop|tell me|if you|you|your)\b"),
            review_strong: r(r"(?i)\br&r\b|\bfeed me\b|\bfollow (?:me|this (?:story|fic))\b|\bfav(?:e|ou?rite)?s? (?:and|&|/) follows?\b|\bfollows? (?:and|&|/) fav(?:e|ou?rite)?s?\b|\b\d+\s+(?:reviews?|kudos)\b"),
            platform: r(r"(?i)\b(?:patreon|discord|tumblr|ko-?fi|wattpad|pillowfort)\b|\blink in my (?:profile|bio)\b|\bmy (?:page|tumblr|twitter|discord|patreon)\b|\bcome yell at me\b|\bfind me on\b|\bsupporters?\b"),
            beta_thanks: r(r"(?i)\bthanks?\b.{0,60}\bbeta(?:s|ed|-?readers?)?\b"),
            schedule: r(r"(?i)\b(?:next (?:chapter|update|week|weekend)|sorry for the (?:late|delay|wait)|late update|hiatus|update schedule|writer.?s block|updates? (?:will|might|may) be)\b"),
            thanks_reading: r(r"(?i)\b(?:thanks?|thank you) (?:so much |a lot |a ton )?for (?:reading|the reads|your patience|waiting|the support|all the)\b"),
            thanks_weak: r(r"(?i)\bthank you (?:all|everyone|guys)\b"),
            signoff: r(r"(?i)\b(?:on with the story|on with the chapter|see you (?:next|soon|in the next)|let me know (?:if|what|which|how)|standard disclaimers?|enjoy the (?:chapter|story|read)|hope you enjoyed)\b"),
            enjoy_weak: r(r"(?i)\benjoy!?\s*$"),
            chatter: r(r"(?i)\bchapter \d+ (?:of|/) ?\d+\b"),
            recap_label: lead(r"(?:previously|last time|recap|last chapter)\s*(?:[:\]\)*_!]|$)|(?:previously|last time) (?:on|in)\b"),
            cw_label: lead(r"(?:content|trigger) warnings?\b|(?:cw|tw)\s*(?:[:/\]\)]|for\b)"),
            warning_weak: lead(r"warnings?\s*:"),
            salutation: r(r"(?i)^dear\s+[^,]{1,30},"),
            signed_letter: r(r"(?i)^\s*(?:with (?:love|thanks)|yours|love|sincerely|always|affectionately)\b"),
            narr_third: r(r"(?i)\b(?:he|she)\s+(?:was|were|had|did|felt|looked|walked|turned|smiled|sighed|nodded|said|went|came|took|stood|sat|thought|wondered|knew|realised|realized|asked|replied|whispered)\b|\b(?:he|she)\s+\w+ed\b"),
            narr_first: r(r"(?i)\bI\s+(?:was|had|did|felt|walked|turned|smiled|sighed|nodded|said|went|came|took|stood|sat|thought|knew|saw|changed|cried|wrote|finished|lost|forgot|kept)\b"),
            narr_writing: r(r"(?i)\bI(?:'m| am)? (?:writing|write) (?:this|it|everything) (?:down|out)\b|\bas I write this\b"),
            said_tag: r(r"(?i)\b(?:said|asked|replied|whispered|shouted|yelled|answered|muttered|snapped|cried|called|added|continued|murmured|hissed)\b"),
            reply: r(r"^([A-Za-z0-9_][A-Za-z0-9_ .'\-]{1,23})\s*[:\-]\s+(\S.*)$"),
            greeting: r(r"(?i)^@\w{2,}\b|\bdid (?:anyone|you guys) miss me\b|^next up\s*:|\b(?:hey (?:guys|everyone|all|y'?all|lovelies|there|you guys|readers|friends)|hi (?:everyone|all|guys|there|lovelies|friends|readers|y'?all)|hello (?:everyone|all|lovelies|guys|friends|readers|y'?all)|welcome back|dear readers|dear reviewers)\b"),
            chapter_talk: r(r"(?i)\b(?:this chapter|next chapter|last chapter|chapter (?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|\d+) is up|here'?s chapter \d+|chapters? to go|more to go|the next one might take)\b"),
            update: r(r"(?i)\bupdate\b"),
            writing: r(r"(?i)\b(?:first fic|writing this|this story|this fic|abandoned this story|cliffhangers?|headcanons?)\b"),
            writing_term: r(r"(?i)\b(?:canon|fandom|one-?shot)\b|(?-i:\b(?:POV|OCs?|AUs?)\b)"),
            chat: r(r"(?i)\b(?:lol|lmao|haha+|ahh+h?|hehe|you guys)\b|!!|\?\?|(?-i:[:;]-?[)DP]|<3|\b[xX]D\b)"),
            dated: r(r"(?i)\bdear diary\b|\b(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday|january|february|march|april|june|july|august|september|october|november|december)\b|\b\d{4}\b"),
            tbc: lead(r"(?:tbc|to be continued)[\s.!:*_~\-]*$"),
            important: lead(r"important\s*:"),
            important_talk: r(r"(?i)\b(?:chapters?|readers?|updates?)\b"),
            address: r(r"(?i)\b(?:you|your)\b|\bI(?:'m| am| think| feel| hope| know| really)\b"),
            voice: voice_patterns(),
            dating: r(r"(?i)\b(?:swipe[ds]?|swiping|dating app|on a date|matches? (?:me|us|her|him))\b"),
        }
    })
}

/// True when a text reads as direct address or present-tense first person,
/// and carries no date or diary marker. Used for dividers that bound a run with no note signal.
pub fn reads_as_address(text: &str) -> bool {
    let p = pats();
    p.address.is_match(text) && !p.dated.is_match(text)
}

/// True when a block starts with an explicit author-note label: A/N, AN, AN1:,
/// AN 2:, Author's Note, or Author's Note #1:.
pub fn starts_with_note_label(text: &str) -> bool {
    pats().note_start.is_match(text)
}

/// Words a short "To be continued" ending may use besides the phrase itself.
/// Any other word (said, card, sea, ...) makes it story text.
const TBC_WORDS: &[&str] = &[
    "the",
    "end",
    "of",
    "season",
    "part",
    "book",
    "chapter",
    "in",
    "coming",
    "soon",
    "next",
    "to",
    "be",
    "continued",
    "tbc",
    "year",
    "at",
    "on",
    "and",
    "is",
    "out",
    "more",
    "first",
    "second",
    "third",
    "fourth",
    "fifth",
    "sixth",
    "seventh",
    "eighth",
    "ninth",
    "tenth",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "update",
    "story",
    "finale",
    "arc",
    "new",
];

/// True for a short ending that says "To be continued" and nothing else of
/// story: at most 12 words, every word from `TBC_WORDS`, numbers or numerals,
/// and either it starts with the phrase or it names an end, season, part, book
/// or chapter. "To be continued, said the card" fails on "said".
pub fn tbc_marker(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() || words.len() > 12 {
        return false;
    }
    let joined = words.join(" ");
    let has_phrase = joined.contains("to be continued") || words.contains(&"tbc");
    let starts = joined.starts_with("to be continued") || words[0] == "tbc";
    let anchored = starts
        || words
            .iter()
            .any(|w| matches!(*w, "end" | "season" | "part" | "book" | "chapter"));
    let all_allowed = words.iter().all(|w| {
        TBC_WORDS.contains(w)
            || ["ii", "iii", "iv", "vi", "vii", "viii", "ix", "xi", "xii"].contains(w)
            || w.chars().all(|c| c.is_ascii_digit())
    });
    has_phrase && anchored && all_allowed
}

/// A counter-signal that can veto an author-signal cut on a repeated run:
/// tagged dialogue, third-person narration, author phrases inside quotes,
/// letters and dated text. First-person, italic and direct-address counters do not veto.
pub fn is_veto(s: &Signal) -> bool {
    s.weight < 0
        && matches!(
            s.family,
            "dialogue" | "narration" | "quoted-phrase" | "letter" | "dated"
        )
}

/// Byte spans of text inside quotation marks. An unclosed quote runs to the end.
pub fn quoted_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut open: Option<usize> = None;
    for (i, c) in text.char_indices() {
        match c {
            '\u{201c}' => open = Some(i),
            '\u{201d}' => {
                if let Some(s) = open.take() {
                    spans.push((s, i));
                }
            }
            '"' => match open.take() {
                Some(s) => spans.push((s, i)),
                None => open = Some(i),
            },
            _ => {}
        }
    }
    if let Some(s) = open {
        spans.push((s, text.len()));
    }
    spans
}

fn inside(spans: &[(usize, usize)], pos: usize) -> bool {
    spans.iter().any(|&(s, e)| pos > s && pos < e)
}

/// Returns whether the pattern matches outside quotes, and whether it matches inside.
fn scan(re: &Regex, text: &str, spans: &[(usize, usize)]) -> (bool, bool) {
    let mut outside = false;
    let mut in_quote = false;
    for m in re.find_iter(text) {
        if inside(spans, m.start()) {
            in_quote = true;
        } else {
            outside = true;
        }
    }
    (outside, in_quote)
}

/// Signals for every block of a chapter, in block order. Headings and dividers get none.
pub fn block_signals(doc: &Doc, repeated: &HashSet<usize>) -> Vec<Vec<Signal>> {
    let p = pats();
    let mut out: Vec<Vec<Signal>> = doc
        .blocks
        .iter()
        .map(|b| block_level(b, repeated, p))
        .collect();
    add_reader_replies(&doc.blocks, &mut out, p);
    out
}

fn block_level(b: &Block, repeated: &HashSet<usize>, p: &Patterns) -> Vec<Signal> {
    if b.is_heading || b.is_divider || b.text.is_empty() {
        return Vec::new();
    }
    let text = b.text.as_str();
    let spans = quoted_spans(text);
    let mut sigs = Vec::new();

    // Explicit labels: a label at the start of the block, or a whole-block marker.
    let has_label = p.label.is_match(text);
    if p.label.is_match(text) {
        let cat = if text
            .to_ascii_lowercase()
            .trim_start_matches(|c: char| !c.is_alphanumeric())
            .starts_with("disclaimer")
        {
            Category::Disclaimer
        } else {
            Category::AuthorNote
        };
        sigs.push(Signal::label(
            "label",
            5,
            "explicit label (A/N, Disclaimer, Beta, Prompt and similar)",
            cat,
        ));
    }
    if p.ao3_link.is_match(text) {
        sigs.push(Signal::label(
            "ao3-link",
            5,
            "AO3 link to the chapter's notes",
            Category::AuthorNote,
        ));
    }
    if p.tbc.is_match(text) {
        sigs.push(Signal::label(
            "label",
            5,
            "to be continued marker on its own line",
            Category::AuthorNote,
        ));
    }
    if p.important.is_match(text) && p.important_talk.is_match(text) {
        sigs.push(Signal::label(
            "label",
            5,
            "'Important:' note about chapters or readers",
            Category::AuthorNote,
        ));
    }
    if p.recap_label.is_match(text) {
        sigs.push(Signal::label(
            "recap",
            5,
            "recap label (Previously, Last time, Recap)",
            Category::Recap,
        ));
    }
    if p.cw_label.is_match(text) {
        sigs.push(Signal::label(
            "label-cw",
            5,
            "content or trigger warning label",
            Category::ContentWarning,
        ));
    } else if p.warning_weak.is_match(text) {
        sigs.push(Signal::note(
            "label-cw-weak",
            2,
            "'Warning:' label (weak)",
            Category::ContentWarning,
        ));
    }
    if !has_label && p.note_label.is_match(text) {
        sigs.push(Signal::note(
            "label-weak",
            2,
            "'Note:' label (weak, story text can use it too)",
            Category::AuthorNote,
        ));
    }

    // Author-voice matches outside quotation marks. A match inside quotes is
    // dialogue: it adds no note evidence and counts against cutting.
    let mut quoted_author_phrase = false;
    let mut check = |re: &Regex| -> bool {
        let (outside, in_quote) = scan(re, text, &spans);
        if in_quote {
            quoted_author_phrase = true;
        }
        outside
    };
    let author_rules: [(&Regex, &'static str, i32, &str, Category); 15] = [
        (
            &p.disclaimer,
            "disclaimer",
            3,
            "disclaimer about owning the characters or not profiting",
            Category::Disclaimer,
        ),
        (
            &p.disclaimer_weak,
            "disclaimer-weak",
            2,
            "'belongs to' or 'I do not own' (weak)",
            Category::Disclaimer,
        ),
        (
            &p.review_strong,
            "review",
            3,
            "asks for reviews, kudos or R&R",
            Category::ReviewRequest,
        ),
        (
            &p.platform,
            "platform",
            3,
            "mentions an author platform or social link",
            Category::AuthorNote,
        ),
        (
            &p.greeting,
            "greeting",
            3,
            "greets readers directly",
            Category::AuthorNote,
        ),
        (
            &p.chapter_talk,
            "chapter-talk",
            3,
            "talks about chapters as chapters",
            Category::AuthorNote,
        ),
        (
            &p.writing,
            "writing",
            3,
            "talks about writing the fic",
            Category::AuthorNote,
        ),
        (
            &p.writing_term,
            "writing-term",
            2,
            "fic jargon (canon, POV, OC, AU, fandom, one-shot)",
            Category::AuthorNote,
        ),
        (
            &p.update,
            "update",
            2,
            "the word 'update'",
            Category::AuthorNote,
        ),
        (
            &p.chat,
            "chat",
            2,
            "chat register (lol, emoticons, doubled marks)",
            Category::AuthorNote,
        ),
        (
            &p.beta_thanks,
            "thanks",
            3,
            "thanks a beta reader",
            Category::AuthorNote,
        ),
        (
            &p.schedule,
            "schedule",
            2,
            "update schedule talk",
            Category::AuthorNote,
        ),
        (
            &p.thanks_reading,
            "thanks",
            3,
            "thanks for reading",
            Category::AuthorNote,
        ),
        (
            &p.signoff,
            "signoff",
            2,
            "sign-off line before or after the story",
            Category::AuthorNote,
        ),
        (
            &p.chatter,
            "chatter",
            2,
            "chapter N of M chatter",
            Category::AuthorNote,
        ),
    ];
    for (re, family, weight, reason, cat) in author_rules {
        if check(re) {
            sigs.push(Signal::note(family, weight, reason, cat));
        }
    }
    for (re, family, weight, reason) in &p.voice {
        if check(re) {
            sigs.push(Signal::note(family, *weight, reason, Category::AuthorNote));
        }
    }
    if p.dating.is_match(text) && !has_label {
        sigs.push(Signal::counter(
            "dating",
            -3,
            "a dating-app scene, so a profile is a character's",
        ));
    }
    let (review_addressed, _) = scan(&p.review_address, text, &spans);
    if check(&p.review_word) {
        if review_addressed {
            sigs.push(Signal::note(
                "review",
                3,
                "asks readers for reviews, kudos, comments or follows",
                Category::ReviewRequest,
            ));
        } else {
            sigs.push(Signal::note(
                "review-weak",
                1,
                "mentions reviews or kudos (weak)",
                Category::ReviewRequest,
            ));
        }
    }
    if check(&p.thanks_weak) {
        sigs.push(Signal::note(
            "thanks-weak",
            1,
            "thank you all (weak)",
            Category::AuthorNote,
        ));
    }
    if check(&p.enjoy_weak) {
        sigs.push(Signal::note(
            "signoff-weak",
            1,
            "ends with 'enjoy!' (weak)",
            Category::AuthorNote,
        ));
    }
    if repeated.contains(&b.index) {
        sigs.push(Signal::note(
            "repeat",
            3,
            "same text appears in three or more chapters",
            Category::AuthorNote,
        ));
    }

    // Counter-signals (story evidence).
    let strong_positive = sigs.iter().any(|s| s.weight >= STRONG);
    if !spans.is_empty() && p.said_tag.is_match(text) {
        sigs.push(Signal::counter(
            "dialogue",
            -4,
            "quoted dialogue with a said-type tag",
        ));
    }
    if quoted_author_phrase {
        sigs.push(Signal::counter(
            "quoted-phrase",
            -4,
            "author-ish phrase sits inside quotation marks",
        ));
    }
    if p.salutation.is_match(text) && !strong_positive {
        sigs.push(Signal::counter(
            "letter",
            -3,
            "letter salutation with no other strong note signal",
        ));
    }
    if p.signed_letter.is_match(text) && !strong_positive {
        sigs.push(Signal::counter(
            "letter",
            -3,
            "letter sign-off with no other strong note signal",
        ));
    }
    if p.narr_third.is_match(text) {
        sigs.push(Signal::counter(
            "narration",
            -3,
            "third-person narration (he or she said, thought, did)",
        ));
    }
    if p.narr_writing.is_match(text) {
        sigs.push(Signal::counter(
            "narration-1p",
            -3,
            "first-person narrator describing writing their own story",
        ));
    }
    if !has_label && !strong_positive && p.narr_first.is_match(text) {
        sigs.push(Signal::counter(
            "narration-1p",
            -3,
            "first-person past-tense narration",
        ));
    }
    if p.dated.is_match(text) {
        sigs.push(Signal::counter(
            "dated",
            -3,
            "a date, weekday or diary heading",
        ));
    }
    if b.italic_only {
        sigs.push(Signal::counter("italic", -2, "italic letter or diary text"));
    }
    sigs
}

/// Reader replies: a short "Name: reply" line (no quotes, no said-type tag). It
/// counts when the next or previous block is another reply, or author-voice text.
fn add_reader_replies(blocks: &[Block], out: &mut [Vec<Signal>], p: &Patterns) {
    let excluded = [
        "note",
        "a/n",
        "an",
        "author",
        "authors",
        "previously",
        "warning",
        "recap",
        "edit",
        "update",
        "ps",
        "disclaimer",
    ];
    let is_reply = |b: &Block| -> bool {
        if b.is_divider || b.is_heading || b.words > 25 || b.text.contains('"') {
            return false;
        }
        let Some(c) = p.reply.captures(&b.text) else {
            return false;
        };
        let name = c[1].trim().to_ascii_lowercase();
        !excluded.contains(&name.as_str()) && !p.said_tag.is_match(&c[2])
    };
    let n = blocks.len();
    let flags: Vec<bool> = blocks.iter().map(is_reply).collect();
    let author: Vec<bool> = out
        .iter()
        .map(|s| s.iter().any(|x| x.weight >= 2 && x.family != "replies"))
        .collect();
    let mut add = vec![false; n];
    for i in 0..n {
        if !flags[i] {
            continue;
        }
        for j in [i.checked_sub(1), Some(i + 1).filter(|&j| j < n)]
            .into_iter()
            .flatten()
        {
            if flags[j] || author[j] {
                add[i] = true;
            }
        }
    }
    for i in 0..n {
        if add[i] {
            out[i].push(Signal::note(
                "replies",
                3,
                "reader reply line next to another reply or to author-voice text",
                Category::ReaderReplies,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::parse;

    fn signals_for(html: &str) -> Vec<Signal> {
        let doc = parse(html);
        block_signals(&doc, &HashSet::new())
            .into_iter()
            .flatten()
            .collect()
    }

    fn cut_like(html: &str) -> bool {
        let sigs = signals_for(html);
        let t = tally(&sigs);
        !t.strong_counter && (t.explicit || t.strong_families.len() >= 2)
    }

    #[test]
    fn explicit_label_is_strong_and_explicit() {
        let t = tally(&signals_for("<p>A/N: thanks for the kind words.</p>"));
        assert!(t.explicit);
        assert!(t.note >= 5);
    }

    #[test]
    fn ao3_notes_link_is_explicit() {
        let t = tally(&signals_for(
            "<p>Hello! See the end of the chapter for notes.</p>",
        ));
        assert!(t.explicit);
    }

    #[test]
    fn story_note_label_is_weak_only() {
        // A found note in the story: the weak label alone must never cut it.
        let sigs = signals_for("<p>Note: the door was locked.</p>");
        assert!(!tally(&sigs).explicit);
        assert!(!cut_like("<p>Note: the door was locked.</p>"));
    }

    #[test]
    fn disclaimer_and_review_request_cut_together() {
        assert!(cut_like(
            "<p>I do not own these characters.</p><p>Please review, you lovely people!</p>"
        ));
    }

    #[test]
    fn bare_weak_words_never_cut() {
        assert!(!cut_like("<p>Thank you all for coming tonight.</p>"));
        assert!(!cut_like("<p>Enjoy!</p>"));
    }

    #[test]
    fn character_saying_thank_you_all_is_not_cut() {
        let sigs = signals_for("<p>\"Thank you all for coming,\" said Harry.</p>");
        assert!(tally(&sigs).strong_counter);
        assert!(!cut_like(
            "<p>\"Thank you all for coming,\" said Harry.</p>"
        ));
    }

    #[test]
    fn dialogue_with_review_or_update_is_not_an_author_phrase() {
        let sigs = signals_for("<p>\"Please review the update,\" she said.</p>");
        let t = tally(&sigs);
        assert_eq!(
            t.note, 0,
            "quoted review/update should not be note evidence"
        );
        assert!(t.strong_counter);
    }

    #[test]
    fn previously_narration_is_not_a_recap_label() {
        let sigs = signals_for("<p>Previously, she had walked the long road home.</p>");
        assert!(!sigs.iter().any(|s| s.family == "recap"));
        assert!(tally(&sigs).strong_counter);
    }

    #[test]
    fn first_person_narration_is_countered() {
        let sigs = signals_for(
            "<p>I was tired of waiting, so I thought you would like the next part.</p>",
        );
        assert!(tally(&sigs).strong_counter);
    }

    #[test]
    fn dear_letter_is_countered_without_strong_note_signal() {
        let sigs = signals_for("<p>Dear Lily, I hope the winter is kind to you.</p>");
        assert!(tally(&sigs).strong_counter);
    }

    #[test]
    fn follow_in_a_story_letter_is_not_a_review_request() {
        let sigs = signals_for("<p>If you find this, follow the red markers.</p>");
        assert_eq!(tally(&sigs).note, 0);
    }

    #[test]
    fn italic_letter_with_only_weak_signal_is_countered() {
        let sigs = signals_for("<p><em>Dear diary, enjoy!</em></p>");
        assert!(tally(&sigs).counter > 0);
    }

    #[test]
    fn reader_replies_need_two_in_a_row() {
        let one = signals_for("<p>Sam: you are so right about this!</p><p>The story went on.</p>");
        assert!(!one.iter().any(|s| s.family == "replies"));
        let two = signals_for("<p>Sam: you are so right!</p><p>Kit: yes, your guess was good.</p>");
        assert_eq!(two.iter().filter(|s| s.family == "replies").count(), 2);
    }

    #[test]
    fn repeated_block_gets_repeat_signal() {
        let doc = parse("<p>Reviews keep me writing, thank you so much for reading this.</p>");
        let set: HashSet<usize> = [0].into_iter().collect();
        let sigs = block_signals(&doc, &set);
        assert!(sigs[0].iter().any(|s| s.family == "repeat"));
    }

    #[test]
    fn entities_are_decoded_before_matching() {
        // Blocks store decoded text, so &amp; and &lt; reach the patterns as & and <.
        assert!(tally(&signals_for("<p>Thanks, R&amp;R welcome always.</p>")).note >= 3);
        assert!(tally(&signals_for("<p>Hugs to you all &lt;3</p>")).note >= 2);
    }

    #[test]
    fn labels_at_block_start_are_explicit() {
        for html in [
            "<p>Disclaimer: not mine.</p>",
            "<p>[Beta'd by my friend]</p>",
            "<p>~ AN: thanks all ~</p>",
            "<p>Written for the autumn prompt.</p>",
            "<p>Trigger warning for the bridge scene.</p>",
            "<p>Last time on the quay: the ledger went missing.</p>",
            "<p>TBC</p>",
        ] {
            assert!(tally(&signals_for(html)).explicit, "not explicit: {html}");
        }
    }

    #[test]
    fn to_be_continued_inside_a_sentence_is_not_a_label() {
        assert!(
            !tally(&signals_for(
                "<p>To be continued by the sea, as the bells went on.</p>"
            ))
            .explicit
        );
    }

    #[test]
    fn disclaimer_needs_a_character_word() {
        // A character's thought about a house is not a disclaimer.
        assert!(
            !tally(&signals_for("<p>I do not own this house, she thought.</p>"))
                .strong_families
                .contains("disclaimer")
        );
        assert!(tally(&signals_for("<p>I do not own them, obviously.</p>"))
            .strong_families
            .contains("disclaimer"));
    }

    #[test]
    fn diary_and_dated_text_is_countered() {
        assert!(
            tally(&signals_for(
                "<p>Dear diary, Tuesday 4 March: the boats came home.</p>"
            ))
            .strong_counter
        );
    }

    #[test]
    fn narrator_writing_their_story_down_is_countered() {
        assert!(
            tally(&signals_for(
                "<p>I am writing this down so the harbour will remember.</p>"
            ))
            .strong_counter
        );
    }

    #[test]
    fn first_person_past_tense_does_not_veto_a_strong_note() {
        let t = tally(&signals_for(
            "<p>I cried writing this, and thank you for reading.</p>",
        ));
        assert!(
            !t.strong_counter,
            "a note with strong evidence must not be vetoed"
        );
    }

    #[test]
    fn reader_reply_next_to_author_text_counts_alone() {
        let doc =
            parse("<p>Hey guys, welcome back to the harbour!</p><p>Sam: sounds good to me.</p>");
        let sigs = block_signals(&doc, &HashSet::new());
        assert!(sigs[1].iter().any(|s| s.family == "replies"));
    }

    #[test]
    fn quoted_spans_handles_curly_and_straight() {
        assert_eq!(quoted_spans("a \"b\" c").len(), 1);
        assert_eq!(quoted_spans("a \u{201c}b\u{201d} c").len(), 1);
        assert_eq!(quoted_spans("no quotes").len(), 0);
    }
}
