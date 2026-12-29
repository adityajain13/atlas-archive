//! A second look at the parts the rules are not sure about.
//!
//! The rules count clues. That finds most notes, but one line of talk or a date is enough
//! to make them unsure about a plain "I do not own this". This gives such a part a chance
//! between 0 (story) and 1 (note) from what it says and how it is told. The weights come from
//! a reader's own answers on some sixty books (logistic regression, tested on books left out).
//!
//! It never touches what the rules decided, only parts on their way to Review: a very sure
//! one is cut, and the others get a better guess.

use crate::report::{Category, Item, Outcome};
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The chance from which a part is cut without asking. On books left out of the training
/// fewer than one in a hundred of these was story.
const SURE: f64 = 0.93;
/// The longest part that is cut this way. A longer one can run on into the story.
const SURE_CHARS: usize = 1500;
/// Only the start of a part is read.
const READ_CHARS: usize = 3000;

/// Ways an author speaks, and what each adds. Each counts once.
const VOICES: &[(&str, f64)] = &[
    // label
    (
        r#"(?im)^\W*(a ?/ ?n|as/n|e ?/ ?n|an ?[:~-]|(the )?(obligatory )?authors?['\x{2019}]?s?['\x{2019}]? notes?|disclaimers?|standard disclaimer|warnings? ?:|a bit of a warning|summary ?:|title ?:|author ?:|rating ?:|pairings? ?:|universe ?:|world ?:|period ?:|fandom ?:|spoilers? ?:|beta ?:|previously)"#,
        1.5525,
    ),
    // note
    (r#"(?im)^\W*notes?\b ?[:\-\x{2013}]?"#, 0.7562),
    // own
    (
        r#"(?im)\b(do not|don['\x{2019}]t|does not|doesn['\x{2019}]t)\b[^.!?]{0,60}\bown\b|\bi own\b|\bbelongs? to\b|\bnot mine\b|\bno rights\b|\bnothing is mine\b|\bdisclaimer\b"#,
        0.2854,
    ),
    // readers
    (
        r#"(?im)\b(reviews?|review ?ers?|readers?|comments|feedback|favorites|favourites|followers|kudos|flames|flamers|subscribers)\b"#,
        -0.3861,
    ),
    // thanks
    (
        r#"(?im)\b(thanks|thank['\x{2019}]?s|thanx|thank you|credit (for|goes)|credits)\b"#,
        -0.5090,
    ),
    // fic
    (
        r#"(?im)\b(chapters?|chapies?|chappies?|fics?|fanfics?|fan ?fictions?|one-?shots?|canon|pov|au|ocs?|plunny|plot ?bunn(y|ies)|crossover|beta['\x{2019}]?(d|ed|s)?|unbeta(ed)?|epilogue|omake|cliff ?(hanger|ie|y|end)s?|fandom|this (story|piece|drabble|series)|my (story|stories|muse)|story ?line|drabble)\b"#,
        0.0244,
    ),
    // write
    (
        r#"(?im)\b(wrote|writing|written|posted|posting|updates?|updated|updating|uploaded|uploading|published|edited|writer['\x{2019}]?s block|hiatus)\b"#,
        0.1725,
    ),
    // bye
    (
        r#"(?im)\b(hope (that )?(you|everyone|y['\x{2019}]all)|enjoy|enjoyed|let me know|tell me what|what (do|did) (you|u) (guys )?think|next (time|up|chapter)|until next|stay tuned|see (you|ya)|to be continued|please (r&r|review|read|be patient)|r&r|more to come)\b"#,
        -0.5616,
    ),
    // crowd
    (
        r#"(?im)\b(you guys|hello|hi|hey) ?(everyone|everybody|all|guys|people|folks|readers)?\b.{0,3}$|\b(you guys|hello (everyone|all|guys|people)|hi (everyone|all|guys|people)|(everyone|everybody|people|guys|folks) here|my (fans|readers)|u guys)\b"#,
        -0.1583,
    ),
    // smile
    (
        r#"(?im)[:;=]-?[)(DP3]($|\W)|\bxd\b|\blol\b|\bbtw\b|\bimo\b|\*\w+(ing|s)( \w+)*\*"#,
        -0.2723,
    ),
    // link
    (
        r#"(?im)\b(tumblr|twitter|patreon|discord|https?|www|youtube|livejournal|my profile|website|blog|forum)\b|\.com\b"#,
        0.2323,
    ),
];
/// The first two are how a part starts, not what it talks about.
const LABEL: usize = 0;
const NOTE: usize = 1;
const BASE: f64 = 0.0662;

const SAID: &str = r#"(?im)\b(said|asked|replied|whispered|muttered|shouted|nodded|smiled|grinned|sighed|laughed|frowned|glared|stared|turned|looked|walked|shook)\b"#;
const THIRD: &str = r#"(?im)\b(he|she|they|his|her|him|them|their|hers|himself|herself)\b"#;
const ME: &str =
    r#"(?im)\b(i|i['\x{2019}]m|i['\x{2019}]ve|i['\x{2019}]ll|i['\x{2019}]d|my|me|we|our)\b"#;
const YOU: &str = r#"(?im)\b(you|your|you['\x{2019}]re|u|ya)\b"#;

struct Patterns {
    voices: Vec<Regex>,
    said: Regex,
    third: Regex,
    me: Regex,
    you: Regex,
    quote: Regex,
    dash: Regex,
    pov: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| {
        let re = |p: &str| Regex::new(p).expect("valid pattern");
        Patterns {
            voices: VOICES.iter().map(|(p, _)| re(p)).collect(),
            said: re(SAID),
            third: re(THIRD),
            me: re(ME),
            you: re(YOU),
            quote: re("[\"\u{201c}\u{201d}]"),
            dash: re(r"\S \x{2013} \S"),
            pov: re(r"(?i)\b(pov|point of view)\b"),
        }
    })
}

/// What was read in a part.
pub(crate) struct Look {
    pub chance: f64,
    /// Distinct ways it speaks as an author.
    pub kinds: usize,
    /// It says "I" or "you".
    pub speaks: bool,
    /// Someone speaks, or it tells about someone.
    pub told: bool,
    /// It says what it is ("A/N", "Disclaimer").
    pub label: bool,
    pub words: usize,
}

fn words(t: &str) -> usize {
    t.split_whitespace().count().max(1)
}

pub(crate) fn look(text: &str, repeated: bool, at_end: bool) -> Look {
    let p = patterns();
    let long = text.chars().count() >= READ_CHARS - 1;
    let text: String = text.chars().take(READ_CHARS).collect();
    let n = words(&text);
    let w = n as f64;
    let count = |re: &Regex, t: &str| re.find_iter(t).count() as f64;
    let share = |re: &Regex, times: f64| (times * count(re, &text) / w).min(1.0);
    let voices: Vec<f64> = p.voices.iter().map(|re| count(re, &text)).collect();
    let kinds = (0..voices.len())
        .filter(|&i| i != NOTE && voices[i] > 0.0)
        .count();
    let talk: f64 = voices[NOTE + 1..].iter().sum();
    let half: String = text.chars().skip(text.chars().count() / 2).collect();
    let tail = if n > 80 {
        ((20.0 * count(&p.said, &half) + 8.0 * count(&p.third, &half)) / words(&half) as f64 / 2.0)
            .min(1.0)
    } else {
        0.0
    };
    let yes = |b: bool| if b { 1.0 } else { 0.0 };
    let mut z = BASE;
    for (seen, (_, weight)) in voices.iter().zip(VOICES) {
        z += yes(*seen > 0.0) * weight;
    }
    z += 2.7091 * (8.0 * talk / w).min(1.0);
    z += 0.4734 * kinds.min(5) as f64;
    z += -0.1992 * share(&p.said, 20.0);
    z += -1.6598 * share(&p.third, 8.0);
    z += 0.4861 * share(&p.me, 8.0);
    z += -0.2281 * share(&p.you, 10.0);
    z += -1.1749 * share(&p.quote, 15.0);
    z += -1.9446 * (1.0 + w).ln() / 8.0;
    z += -1.6235 * tail;
    z += 0.8630 * yes(kinds == 0 && n <= 8);
    z += -1.1058 * yes(kinds == 0 && count(&p.dash, &text) * 12.0 >= w);
    z += -0.2836 * yes(repeated);
    z += 0.5818 * yes(at_end);
    z += 0.1536 * yes(long);
    Look {
        chance: 1.0 / (1.0 + (-z).exp()),
        kinds,
        speaks: p.me.is_match(&text) || p.you.is_match(&text),
        told: [&p.said, &p.third, &p.quote]
            .iter()
            .any(|re| re.is_match(&text)),
        label: voices[LABEL] > 0.0,
        words: n,
    }
}

/// The start of a part with only its letters, to know the same note again in another chapter
/// when a number or a date in it has changed.
fn opening(text: &str) -> Option<String> {
    let s: String = text
        .chars()
        .filter(|c| c.is_alphabetic())
        .flat_map(char::to_lowercase)
        .take(60)
        .collect();
    (s.chars().count() >= 12).then_some(s)
}

/// How often a note must have been answered one way, and never the other, to speak for the
/// same note elsewhere in the book.
const SAME_ANSWERS: usize = 2;

/// Goes over the parts for Review. `lengths` are the lengths of the chapters by index.
pub fn look_again(items: &mut [Item], lengths: &HashMap<usize, usize>) {
    // What the person said about each opening: times cut, times kept, and the lengths seen.
    let mut said: HashMap<String, (usize, usize, usize, usize)> = HashMap::new();
    for i in items.iter() {
        let cut = i.reasons.iter().any(|r| r == "answered by you: cut");
        let keep = i.reasons.iter().any(|r| r == "answered by you: keep");
        if cut || keep {
            if let Some(o) = opening(&i.text) {
                let s = said.entry(o).or_insert((0, 0, usize::MAX, 0));
                s.0 += usize::from(cut);
                s.1 += usize::from(keep);
                s.2 = s.2.min(i.text.len());
                s.3 = s.3.max(i.text.len());
            }
        }
    }
    for i in items.iter_mut().filter(|i| i.outcome == Outcome::Review) {
        if i.category == Category::Translation {
            continue;
        }
        // The same start is not enough: this one can hold a piece of the story as well.
        let like = opening(&i.text)
            .and_then(|o| said.get(&o))
            .filter(|s| i.text.len() * 4 >= s.2 * 3 && i.text.len() * 3 <= s.3 * 4);
        match like {
            Some((cut, 0, ..)) if *cut >= SAME_ANSWERS => {
                i.outcome = Outcome::Cut;
                i.reasons
                    .push("you cut the same note in other chapters".into());
                continue;
            }
            Some((0, keep, ..)) if *keep >= SAME_ANSWERS => {
                i.outcome = Outcome::Keep;
                i.reasons
                    .push("you kept the same part in other chapters".into());
                continue;
            }
            _ => {}
        }
        let repeated = i
            .reasons
            .iter()
            .any(|r| r.contains("three or more chapters"));
        let at_end = lengths
            .get(&i.chapter_index)
            .is_some_and(|l| i.start * 2 > *l);
        let l = look(&i.text, repeated, at_end);
        // Who tells the chapter belongs to the story.
        if l.words <= 8 && patterns().pov.is_match(&i.text) {
            i.guess = Some(Outcome::Keep);
            continue;
        }
        // One clue without a label is not enough to cut unasked.
        if l.chance >= SURE && (l.label || l.kinds > 1) && i.text.len() <= SURE_CHARS {
            i.outcome = Outcome::Cut;
            i.reasons.push("reads like the author speaking".into());
        } else {
            i.guess = Some(if l.chance >= 0.5 {
                Outcome::Cut
            } else {
                Outcome::Keep
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chance(t: &str) -> f64 {
        look(t, false, false).chance
    }

    #[test]
    fn an_author_and_a_story_are_told_apart() {
        for note in [
            "Disclaimer: I do not own any of this.",
            "A/N: Thanks for all the reviews! Next chapter is up on Friday.",
            "Sorry for the late update, I had no time for writing.",
        ] {
            assert!(chance(note) >= SURE, "{note} {}", chance(note));
        }
        for story in [
            "She turned from the window and looked at him. \u{201c}You kept the lamp,\u{201d} she said, and he nodded.",
            "Mara walked down to the quay before they woke, and the boats lay still on their ropes.",
        ] {
            assert!(chance(story) < 0.2, "{story} {}", chance(story));
        }
    }
}
