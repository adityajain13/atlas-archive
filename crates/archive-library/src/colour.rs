//! Fandom colours: a fixed palette of dark muted colours, user colours, and the
//! text colour that goes on top of them.

use sha2::{Digest, Sha256};

pub const TEXT_LIGHT: &str = "#ecebe6";
pub const TEXT_DARK: &str = "#0f1110";
/// WCAG AA for normal text.
pub const MIN_CONTRAST: f64 = 4.5;

/// Sixteen muted dark blues, greens, purples, plums, teals and slates. None is red,
/// orange, or close to the link-test accent. Each gives TEXT_LIGHT at least 4.5:1.
pub const PALETTE: [&str; 16] = [
    "#1d2f4a", "#243b6b", "#1b3a57", "#3a4a5a", "#1f3d33", "#23463a", "#1c4a36", "#3b2a57",
    "#46305f", "#4a2a5c", "#4d2a45", "#5a2d4f", "#1b4448", "#1e5558", "#215a5e", "#2e3a46",
];

pub type Rgb = [u8; 3];

/// Parses "#rrggbb" (lower or upper case). Anything else is `None`.
pub fn parse(s: &str) -> Option<Rgb> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([v(0)?, v(2)?, v(4)?])
}

/// Canonical lower-case "#rrggbb", or `None` when the text is not a colour.
pub fn normalize(s: &str) -> Option<String> {
    parse(s.trim()).map(to_hex)
}

pub fn to_hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn channel(v: u8) -> f64 {
    let c = v as f64 / 255.0;
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Relative luminance (WCAG).
pub fn luminance(c: Rgb) -> f64 {
    0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2])
}

/// WCAG contrast ratio, from 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// The palette colour for a fandom name. Stable: the same name always gives the same colour.
pub fn auto_for(name: &str) -> &'static str {
    // The "no fandom" placeholder gets a neutral slate, not a colour that suggests a fandom.
    if name.trim().eq_ignore_ascii_case("No fandom yet") {
        return "#35424f";
    }
    let digest = Sha256::digest(name.trim().to_lowercase().as_bytes());
    let n = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) as usize;
    PALETTE[n % PALETTE.len()]
}

/// The palette colour for a new fandom: the one that looks least like the colours
/// already in use. With none in use, or all of them, the name decides.
pub fn pick_for(name: &str, used: &[String]) -> &'static str {
    let own = auto_for(name);
    let used: Vec<Rgb> = used.iter().filter_map(|c| parse(c)).collect();
    if used.is_empty() || !PALETTE.contains(&own) {
        return own;
    }
    let nearest = |hex: &str| {
        let a = parse(hex).expect("valid palette");
        used.iter().map(|b| distance(a, *b)).min().unwrap_or(0)
    };
    let mut best = own;
    for hex in PALETTE {
        if nearest(hex) > nearest(best) {
            best = hex;
        }
    }
    best
}

fn distance(a: Rgb, b: Rgb) -> i32 {
    let d = |i: usize| (a[i] as i32 - b[i] as i32).pow(2);
    2 * d(0) + 4 * d(1) + 3 * d(2)
}

/// Text colour for the given backgrounds: light text unless dark text does clearly
/// better, and light text falls short of 4.5:1 on one of them.
pub fn text_for(backgrounds: &[Rgb]) -> &'static str {
    let worst = |text: Rgb| {
        backgrounds
            .iter()
            .map(|&b| contrast(text, b))
            .fold(f64::INFINITY, f64::min)
    };
    let light = worst(parse(TEXT_LIGHT).expect("valid constant"));
    let dark = worst(parse(TEXT_DARK).expect("valid constant"));
    if light < MIN_CONTRAST && dark > light {
        TEXT_DARK
    } else {
        TEXT_LIGHT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_auto_colour_passes_contrast_with_light_text() {
        let light = parse(TEXT_LIGHT).unwrap();
        assert_eq!(PALETTE.len(), 16);
        for hex in PALETTE {
            let c = parse(hex).unwrap();
            assert!(contrast(light, c) >= MIN_CONTRAST, "{hex} fails 4.5:1");
        }
    }

    #[test]
    fn a_new_fandom_looks_unlike_the_ones_there() {
        let mut used = vec!["#1b3a57".to_string()];
        for n in 1..8 {
            let c = pick_for(&format!("Fandom {n}"), &used);
            assert!(!used.iter().any(|u| u == c), "{c} is already in use");
            if n == 1 {
                let near = distance(parse(c).unwrap(), parse(&used[0]).unwrap());
                assert!(near > 4000, "{c} is too close, {near}");
            }
            used.push(c.to_string());
        }
        assert_eq!(pick_for("No fandom yet", &used), "#35424f");
    }

    #[test]
    fn palette_has_a_lightness_spread_and_no_reds_or_oranges() {
        let lums: Vec<f64> = PALETTE
            .iter()
            .map(|h| luminance(parse(h).unwrap()))
            .collect();
        let lo = lums.iter().cloned().fold(f64::INFINITY, f64::min);
        let hi = lums.iter().cloned().fold(0.0, f64::max);
        assert!(hi / lo > 2.5, "lightness spread too small: {lo}..{hi}");
        for hex in PALETTE {
            let h = hue(parse(hex).unwrap());
            assert!(
                (150.0..=330.0).contains(&h),
                "{hex} has hue {h:.0}, outside blue-green to plum"
            );
        }
    }

    fn hue(c: Rgb) -> f64 {
        let (r, g, b) = (c[0] as f64, c[1] as f64, c[2] as f64);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        if d == 0.0 {
            return 0.0;
        }
        let h = if max == r {
            60.0 * (((g - b) / d) % 6.0)
        } else if max == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        (h + 360.0) % 360.0
    }

    #[test]
    fn auto_colour_is_stable_by_name() {
        assert_eq!(auto_for("Glass Harbour"), auto_for("  glass harbour "));
        assert!(PALETTE.contains(&auto_for("anything")));
    }

    #[test]
    fn user_colours_switch_to_dark_text_only_when_better() {
        let pale = [parse("#e8e0c8").unwrap()];
        assert_eq!(text_for(&pale), TEXT_DARK);
        assert_eq!(text_for(&[parse("#1d2f4a").unwrap()]), TEXT_LIGHT);
        assert_eq!(normalize(" #ABCDEF "), Some("#abcdef".into()));
        assert_eq!(normalize("red"), None);
        assert_eq!(normalize("#12345"), None);
    }
}
