//! Cover art: one layout for every fic, rendered to PNG with resvg and Inter.
//! Left aligned, 68 px margins on an 800 x 1200 canvas: fandom names at the top,
//! the title below them, a full-width band of seeded line art at y 580 to 940,
//! then the author and the word count. The band is clipped, so the art never
//! runs behind text.

use crate::colour::{self, Rgb};
use crate::error::{Error, Result};
use resvg::tiny_skia;
use resvg::usvg;
use sha2::{Digest, Sha256};
use std::f64::consts::PI;
use std::sync::{Arc, OnceLock};

pub const WIDTH: f32 = 800.0;
pub const HEIGHT: f32 = 1200.0;
/// The pattern band, top and bottom edges in cover pixels.
pub const BAND_TOP: f32 = 580.0;
pub const BAND_BOTTOM: f32 = 940.0;
const MARGIN: f32 = 68.0;
const TEXT_WIDTH: f32 = WIDTH - 2.0 * MARGIN;
const FANDOM_SIZE: f32 = 42.0;
const FANDOM_LINE: f32 = 48.0;
const FANDOM_BASELINE: f32 = 104.0;
const TITLE_GAP: f32 = 44.0;
const TITLE_MAX_SIZE: f32 = 104.0;
const TITLE_MIN_SIZE: f32 = 60.0;
const TITLE_MAX_LINES: usize = 4;
const TITLE_BOTTOM: f32 = 560.0;
const TITLE_SPACING_EM: f32 = -0.02;
const LINE_HEIGHT: f32 = 1.12;
const BIG_SIZE: f32 = 46.0;
const AUTHOR_BASELINE: f32 = 1030.0;
const WORDS_BASELINE: f32 = 1098.0;
const PATTERN_STROKE: f32 = 4.5;
const PATTERN_OPACITY: f32 = 0.42;

const FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-400.ttf");
const FONT_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-500.ttf");
const FONT_REGULAR_EXT: &[u8] = include_bytes!("../assets/fonts/Inter-latin-ext-400.ttf");
const FONT_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-600.ttf");

/// What goes on one cover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverInput {
    /// Fandom name and "#rrggbb". Two are drawn split at 115 degrees; more use the first two.
    pub fandoms: Vec<(String, String)>,
    pub title: String,
    pub author: String,
    pub words: i64,
    /// Seeds the pattern: sha256 of site and number, or of title and author.
    pub seed: String,
}

/// A text line as laid out. `top` and `bottom` estimate its ink box.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub text: String,
    pub size: f32,
    pub baseline: f32,
    pub top: f32,
    pub bottom: f32,
    pub width: f32,
    pub weight: u16,
    /// Letter spacing in em.
    pub spacing_em: f32,
}

/// The text placement for one cover.
#[derive(Debug, Clone, PartialEq)]
pub struct CoverLayout {
    pub texts: Vec<Placed>,
}

/// Words label: "940 words", "187k words", "1.2m words".
pub fn words_label(n: i64) -> String {
    let n = n.max(0);
    if n < 1000 {
        format!("{n} words")
    } else if n < 1_000_000 {
        format!("{}k words", (n + 500) / 1000)
    } else {
        format!("{:.1}m words", n as f64 / 1_000_000.0)
    }
}

/// A short version tag for the cover's inputs. It changes when any drawn value changes.
pub fn version(input: &CoverInput) -> String {
    let json = serde_json::json!({
        "fandoms": input.fandoms,
        "title": input.title,
        "author": input.author,
        "words": words_label(input.words),
        "seed": input.seed,
        "layout": 2,
    })
    .to_string();
    let digest = Sha256::digest(json.as_bytes());
    digest[..6].iter().map(|b| format!("{b:02x}")).collect()
}

fn wide(c: char) -> bool {
    (c as u32) >= 0x2E80
}

/// Rough advance width. Inter's Latin averages about 0.56 em; CJK and wider glyphs take a full em.
fn est_width(s: &str, size: f32, spacing_em: f32) -> f32 {
    s.chars()
        .map(|c| (if wide(c) { 1.0 } else { 0.56 } + spacing_em) * size)
        .sum()
}

/// Greedy wrap at spaces. A word wider than the line is split between characters
/// only when `break_long` is set; otherwise the text does not fit at this size.
fn wrap(
    text: &str,
    size: f32,
    max_w: f32,
    spacing_em: f32,
    break_long: bool,
) -> Option<Vec<String>> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if est_width(word, size, spacing_em) > max_w {
            if !break_long {
                return None;
            }
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            let mut chunk = String::new();
            for c in word.chars() {
                chunk.push(c);
                if est_width(&chunk, size, spacing_em) > max_w && chunk.chars().count() > 1 {
                    chunk.pop();
                    lines.push(std::mem::take(&mut chunk));
                    chunk.push(c);
                }
            }
            cur = chunk;
            continue;
        }
        let candidate = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        if est_width(&candidate, size, spacing_em) <= max_w {
            cur = candidate;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    Some(lines)
}

/// Cuts a line back until it fits with an ellipsis after it.
fn ellipsize(line: &str, size: f32, max_w: f32, spacing_em: f32) -> String {
    if est_width(line, size, spacing_em) <= max_w {
        return line.to_string();
    }
    let mut s: String = line.trim_end().to_string();
    while !s.is_empty() && est_width(&format!("{s}…"), size, spacing_em) > max_w {
        s.pop();
    }
    format!("{}…", s.trim_end())
}

/// Ends a line with an ellipsis, always. Used when whole lines were dropped.
fn force_ellipsis(line: &str, size: f32, max_w: f32, spacing_em: f32) -> String {
    let mut s: String = line.trim_end().to_string();
    while !s.is_empty() && est_width(&format!("{s}…"), size, spacing_em) > max_w {
        s.pop();
    }
    format!("{}…", s.trim_end())
}

/// Lines of the fandom names: one line at 42 px when it fits, else up to two, then an ellipsis.
fn fandom_lines(text: &str) -> Vec<String> {
    let mut lines = wrap(text, FANDOM_SIZE, TEXT_WIDTH, 0.0, true).unwrap_or_default();
    if lines.len() > 2 {
        lines.truncate(2);
        if let Some(last) = lines.last_mut() {
            *last = force_ellipsis(last, FANDOM_SIZE, TEXT_WIDTH, 0.0);
        }
    }
    lines
}

/// The title: the largest size from 104 px down to 60 px that breaks at spaces into at
/// most four lines ending above y 560. At 60 px a single word too wide for the line is
/// broken; if it still does not fit, the last line ends with an ellipsis.
fn fit_title(text: &str, top: f32) -> (f32, Vec<String>) {
    let mut size = TITLE_MAX_SIZE;
    while size >= TITLE_MIN_SIZE {
        let last = size <= TITLE_MIN_SIZE;
        if let Some(lines) = wrap(text, size, TEXT_WIDTH, TITLE_SPACING_EM, last) {
            let fits = lines.len() <= TITLE_MAX_LINES
                && top + lines.len() as f32 * size * LINE_HEIGHT <= TITLE_BOTTOM;
            if fits {
                return (size, lines);
            }
        }
        size -= 4.0;
    }
    let mut lines =
        wrap(text, TITLE_MIN_SIZE, TEXT_WIDTH, TITLE_SPACING_EM, true).unwrap_or_default();
    if lines.len() > TITLE_MAX_LINES {
        lines.truncate(TITLE_MAX_LINES);
        if let Some(last) = lines.last_mut() {
            *last = force_ellipsis(last, TITLE_MIN_SIZE, TEXT_WIDTH, TITLE_SPACING_EM);
        }
    } else if let Some(last) = lines.last_mut() {
        *last = ellipsize(last, TITLE_MIN_SIZE, TEXT_WIDTH, TITLE_SPACING_EM);
    }
    (TITLE_MIN_SIZE, lines)
}

/// One line at a fixed size, ellipsis when it is too long.
fn one_line(text: &str, size: f32) -> String {
    ellipsize(&text.replace('\n', " "), size, TEXT_WIDTH, 0.0)
}

/// Lays out the text. Pure: no rendering.
pub fn layout(input: &CoverInput) -> CoverLayout {
    let mut texts = Vec::new();
    let names: Vec<&str> = input.fandoms.iter().map(|(n, _)| n.as_str()).collect();
    let fandom_text = if names.is_empty() {
        "No fandom yet".to_string()
    } else {
        names.join(" / ")
    };
    let mut baseline = FANDOM_BASELINE;
    for line in fandom_lines(&fandom_text) {
        texts.push(place(line, FANDOM_SIZE, baseline, 500, 0.0));
        baseline += FANDOM_LINE;
    }
    let title_top = baseline - FANDOM_LINE + TITLE_GAP;

    let title = if input.title.trim().is_empty() {
        "Untitled".to_string()
    } else {
        input.title.clone()
    };
    let (size, lines) = fit_title(&title, title_top);
    let mut y = title_top;
    for line in lines {
        texts.push(place(line, size, y + size * 0.9, 600, TITLE_SPACING_EM));
        y += size * LINE_HEIGHT;
    }

    let author = if input.author.trim().is_empty() {
        "Unknown author".to_string()
    } else {
        input.author.clone()
    };
    texts.push(place(
        one_line(&author, BIG_SIZE),
        BIG_SIZE,
        AUTHOR_BASELINE,
        400,
        0.0,
    ));
    texts.push(place(
        one_line(&words_label(input.words), BIG_SIZE),
        BIG_SIZE,
        WORDS_BASELINE,
        400,
        0.0,
    ));
    CoverLayout { texts }
}

fn place(text: String, size: f32, baseline: f32, weight: u16, spacing_em: f32) -> Placed {
    let width = est_width(&text, size, spacing_em);
    Placed {
        width,
        top: baseline - size * 0.8,
        bottom: baseline + size * 0.2,
        size,
        baseline,
        weight,
        spacing_em,
        text,
    }
}

/// xorshift64*, seeded from a sha256 so one fic always gets the same pattern.
struct Rng(u64);

impl Rng {
    fn new(seed: &str) -> Rng {
        let d = Sha256::digest(seed.as_bytes());
        let s = u64::from_be_bytes(d[..8].try_into().expect("8 bytes"));
        Rng(s | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn polyline(points: &[(f64, f64)]) -> String {
    let mut d = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        d.push_str(if i == 0 { "M" } else { " L" });
        d.push_str(&format!("{x:.1} {y:.1}"));
    }
    d
}

fn path(d: &str) -> String {
    format!("<path d=\"{d}\"/>")
}

/// Ten line-art families. The family and its parameters come from the seed.
fn pattern(seed: &str, ink: &str) -> String {
    let mut r = Rng::new(seed);
    let (bt, bb) = (BAND_TOP as f64, BAND_BOTTOM as f64);
    let (w, mut out) = (WIDTH as f64, String::new());
    match r.below(10) {
        0 => {
            // waves
            let n = 6 + r.below(6);
            let period = 140.0 + r.below(160) as f64;
            let amp = 8.0 + r.below(18) as f64;
            for i in 0..n {
                let y0 = bt + (i as f64 + 0.5) * (bb - bt) / n as f64;
                let phase = r.unit() * 2.0 * PI;
                let pts: Vec<_> = (0..=100)
                    .map(|k| {
                        let x = k as f64 * 8.0;
                        (
                            x,
                            y0 + amp * (2.0 * PI * x / period + phase + i as f64 * 0.3).sin(),
                        )
                    })
                    .collect();
                out.push_str(&path(&polyline(&pts)));
            }
        }
        1 => {
            // rings
            let cx = 300.0 + r.below(200) as f64;
            let cy = (bt + bb) / 2.0 + (r.below(41) as f64 - 20.0);
            let step = 26.0 + r.below(12) as f64;
            for k in 1..=16 {
                let rad = k as f64 * step;
                let pts: Vec<_> = (0..=72)
                    .map(|j| {
                        let t = j as f64 * 2.0 * PI / 72.0;
                        (cx + rad * t.cos(), cy + rad * t.sin())
                    })
                    .collect();
                out.push_str(&path(&polyline(&pts)));
            }
        }
        2 => {
            // rays
            let ox = 300.0 + r.below(200) as f64;
            let oy = bb + 80.0;
            let n = 18 + r.below(12);
            for i in 0..n {
                let tx = i as f64 * w / (n - 1) as f64;
                out.push_str(&path(&format!("M{ox:.1} {oy:.1} L{tx:.1} {bt:.1}")));
            }
        }
        3 => {
            // diagonals
            let spacing = 18.0 + r.below(20) as f64;
            let slant = 0.5 + r.below(100) as f64 / 100.0;
            let mut x0 = -220.0;
            while x0 < w {
                out.push_str(&path(&format!(
                    "M{x0:.1} {bt:.1} L{:.1} {bb:.1}",
                    x0 + 220.0 * slant
                )));
                x0 += spacing;
            }
        }
        4 => {
            // zigzag
            let rows = 5 + r.below(6);
            let amp = 10.0 + r.below(16) as f64;
            let period = 24.0 + r.below(30) as f64;
            for i in 0..rows {
                let y0 = bt + (i as f64 + 0.5) * (bb - bt) / rows as f64;
                let mut pts = Vec::new();
                let mut x = -period;
                let mut up = true;
                while x <= w + period {
                    pts.push((x, if up { y0 } else { y0 + amp }));
                    up = !up;
                    x += period / 2.0;
                }
                out.push_str(&path(&polyline(&pts)));
            }
        }
        5 => {
            // diamonds
            let s = 22.0 + r.below(26) as f64;
            let mut row = 0;
            let mut y = bt;
            while y <= bb {
                let offset = if row % 2 == 0 { 0.0 } else { s / 2.0 };
                let mut x = -s + offset;
                while x <= w + s {
                    out.push_str(&path(&format!(
                        "M{x:.1} {:.1} L{:.1} {y:.1} L{x:.1} {:.1} L{:.1} {y:.1} Z",
                        y - s,
                        x + s,
                        y + s,
                        x - s
                    )));
                    x += s * 2.0;
                }
                y += s;
                row += 1;
            }
        }
        6 => {
            // bars
            let spacing = 8.0 + r.below(12) as f64;
            let mut x = 4.0;
            while x < w {
                let h = 20.0 + r.below(200) as f64;
                out.push_str(&path(&format!(
                    "M{x:.1} {bb:.1} L{x:.1} {:.1}",
                    (bb - h).max(bt)
                )));
                x += spacing;
            }
        }
        7 => {
            // arcs
            let (cx, cy) = (400.0, bb + 40.0);
            let step = 30.0 + r.below(20) as f64;
            for k in 1..=16 {
                let rad = k as f64 * step;
                let pts: Vec<_> = (0..=48)
                    .map(|j| {
                        let t = PI + j as f64 * PI / 48.0;
                        (cx + rad * t.cos(), cy + rad * t.sin())
                    })
                    .collect();
                out.push_str(&path(&polyline(&pts)));
            }
        }
        8 => {
            // dot grid
            let spacing = 16.0 + r.below(14) as f64;
            let radius = 1.2 + r.below(30) as f64 / 10.0;
            let mut y = bt + spacing / 2.0;
            while y < bb {
                let mut x = spacing / 2.0;
                while x < w {
                    out.push_str(&format!(
                        "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{radius:.1}\" fill=\"{ink}\" stroke=\"none\"/>"
                    ));
                    x += spacing;
                }
                y += spacing;
            }
        }
        _ => {
            // contour lines
            let (cx, cy) = (400.0, (bt + bb) / 2.0);
            let step = 18.0 + r.below(10) as f64;
            let phase = r.unit() * 2.0 * PI;
            for k in 1..=10 {
                let rad = k as f64 * step;
                let pts: Vec<_> = (0..=60)
                    .map(|j| {
                        let t = j as f64 * 2.0 * PI / 60.0;
                        let rr = rad * (1.0 + 0.12 * (3.0 * t + phase + k as f64 * 0.4).sin());
                        (cx + rr * t.cos(), cy + 0.45 * rr * t.sin())
                    })
                    .collect();
                out.push_str(&path(&polyline(&pts)));
            }
        }
    }
    out
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn parse_colour(hex: &str) -> Rgb {
    colour::parse(hex).unwrap_or_else(|| colour::parse(colour::PALETTE[0]).expect("palette"))
}

/// Points of the two split polygons: the first fandom on one side of a line at 115
/// degrees through the centre, the second on the other side.
fn split_polygons() -> (String, String) {
    let (cx, cy) = (WIDTH as f64 / 2.0, HEIGHT as f64 / 2.0);
    let a = 115f64.to_radians();
    let d = (a.cos(), a.sin());
    let n = (d.1, -d.0);
    let far = 3000.0;
    let p1 = (cx - 2000.0 * d.0, cy - 2000.0 * d.1);
    let p2 = (cx + 2000.0 * d.0, cy + 2000.0 * d.1);
    let pts = [
        p1,
        p2,
        (p2.0 - far * n.0, p2.1 - far * n.1),
        (p1.0 - far * n.0, p1.1 - far * n.1),
    ];
    let s: Vec<String> = pts.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect();
    (s.join(" "), String::new())
}

/// The SVG source of a cover at its own size: 800 x 1200, or 400 x 600 for the small one.
pub fn svg_at(input: &CoverInput, small: bool) -> String {
    let backgrounds: Vec<Rgb> = input
        .fandoms
        .iter()
        .take(2)
        .map(|(_, c)| parse_colour(c))
        .collect();
    let fallback = [parse_colour(colour::PALETTE[0])];
    let tc = colour::text_for(if backgrounds.is_empty() {
        &fallback
    } else {
        &backgrounds
    });
    let (w, h) = if small {
        (WIDTH / 2.0, HEIGHT / 2.0)
    } else {
        (WIDTH, HEIGHT)
    };
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {WIDTH} {HEIGHT}\">"
    );
    match backgrounds.len() {
        0 => s.push_str(&format!(
            "<rect x=\"0\" y=\"0\" width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"{}\"/>",
            colour::to_hex(fallback[0])
        )),
        1 => s.push_str(&format!(
            "<rect x=\"0\" y=\"0\" width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"{}\"/>",
            colour::to_hex(backgrounds[0])
        )),
        _ => {
            let (left, _) = split_polygons();
            s.push_str(&format!(
                "<rect x=\"0\" y=\"0\" width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"{}\"/>",
                colour::to_hex(backgrounds[1])
            ));
            s.push_str(&format!(
                "<polygon points=\"{left}\" fill=\"{}\"/>",
                colour::to_hex(backgrounds[0])
            ));
        }
    }
    s.push_str(&format!(
        "<defs><clipPath id=\"band\"><rect x=\"0\" y=\"{BAND_TOP}\" width=\"{WIDTH}\" height=\"{}\"/></clipPath></defs>",
        BAND_BOTTOM - BAND_TOP
    ));
    s.push_str(&format!(
        "<g clip-path=\"url(#band)\" fill=\"none\" stroke=\"{tc}\" stroke-opacity=\"{PATTERN_OPACITY}\" stroke-width=\"{PATTERN_STROKE}\">{}</g>",
        pattern(&input.seed, tc)
    ));
    for p in layout(input).texts {
        s.push_str(&format!(
            "<text x=\"{MARGIN}\" y=\"{:.1}\" font-family=\"Inter\" font-size=\"{}\" font-weight=\"{}\" letter-spacing=\"{:.2}\" fill=\"{tc}\">{}</text>",
            p.baseline,
            p.size,
            p.weight,
            p.spacing_em * p.size,
            escape(&p.text)
        ));
    }
    s.push_str("</svg>");
    s
}

/// The full-size SVG source.
#[cfg(test)]
pub fn svg(input: &CoverInput) -> String {
    svg_at(input, false)
}

fn fontdb() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        for bytes in [FONT_REGULAR, FONT_MEDIUM, FONT_REGULAR_EXT, FONT_SEMIBOLD] {
            db.load_font_data(bytes.to_vec());
        }
        db.set_sans_serif_family("Inter");
        db.set_serif_family("Inter");
        Arc::new(db)
    })
    .clone()
}

fn render_svg(source: &str, w: u32, h: u32, scale: f32) -> Result<Vec<u8>> {
    let db = fontdb();
    let opt = usvg::Options {
        font_family: "Inter".into(),
        ..Default::default()
    };
    let font = usvg::FontdbResolver::new(move || db);
    let resolvers = usvg::Resolvers {
        font: &font,
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(source, &opt, &resolvers)
        .map_err(|e| Error::Invalid(format!("the cover could not be drawn: {e}")))?;
    let mut pixmap = tiny_skia::Pixmap::new(w, h)
        .ok_or_else(|| Error::Invalid("the cover size is not valid".into()))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap
        .encode_png()
        .map_err(|e| Error::Invalid(format!("the cover could not be saved as PNG: {e}")))
}

/// Full size (800x1200) and small (400x600) PNG bytes. The small one is drawn from
/// its own 400 x 600 SVG, so its lines are as sharp as the size allows.
pub fn render_pair(input: &CoverInput) -> Result<(Vec<u8>, Vec<u8>)> {
    let big = render_svg(&svg_at(input, false), WIDTH as u32, HEIGHT as u32, 1.0)?;
    let small = render_svg(
        &svg_at(input, true),
        (WIDTH / 2.0) as u32,
        (HEIGHT / 2.0) as u32,
        1.0,
    )?;
    Ok((big, small))
}

/// Which of the ten pattern families a seed draws.
#[cfg(test)]
pub fn pattern_family(seed: &str) -> u64 {
    Rng::new(seed).below(10)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour::{auto_for, normalize};

    fn input(title: &str, fandoms: &[&str], words: i64) -> CoverInput {
        CoverInput {
            fandoms: fandoms
                .iter()
                .map(|n| (n.to_string(), auto_for(n).to_string()))
                .collect(),
            title: title.into(),
            author: "Invented Writer".into(),
            words,
            seed: "fixture".into(),
        }
    }

    fn title_lines(l: &CoverLayout) -> Vec<&Placed> {
        l.texts.iter().filter(|p| p.weight == 600).collect()
    }

    #[test]
    fn words_labels_match_the_range_on_the_cards() {
        assert_eq!(words_label(940), "940 words");
        assert_eq!(words_label(187_000), "187k words");
        assert_eq!(words_label(1_200_000), "1.2m words");
    }

    #[test]
    fn text_never_overlaps_the_band() {
        let titles = [
            "Tide Notes",
            "A Reasonable Amount of Dragons",
            "Seven Winters at Hollow Keep and the Long Road Back to the Sea at Last, Again",
            "Supercalifragilisticexpialidociousandmoreletterswithoutanybreaksatallhere",
            "x ".repeat(250)
                .as_str()
                .to_string()
                .as_str()
                .to_owned()
                .leak(),
        ];
        for t in titles {
            let l = layout(&input(t, &["Tidewatch"], 940));
            for p in &l.texts {
                if p.weight == 600 {
                    assert!(
                        p.bottom <= 560.0 + 0.01,
                        "title ink ends at {} for {t:?}",
                        p.bottom
                    );
                } else {
                    assert!(
                        p.top >= BAND_BOTTOM || p.bottom <= BAND_TOP,
                        "{:?} at {}..{} overlaps the band",
                        p.text,
                        p.top,
                        p.bottom
                    );
                }
            }
            assert!(
                title_lines(&l).len() <= TITLE_MAX_LINES,
                "at most four title lines"
            );
        }
    }

    #[test]
    fn long_titles_end_with_an_ellipsis_and_never_cut_silently() {
        let long = "word ".repeat(120);
        let l = layout(&input(&long, &["Tidewatch"], 1));
        let lines = title_lines(&l);
        assert_eq!(lines.len(), TITLE_MAX_LINES);
        assert!(lines.last().unwrap().text.ends_with('…'));
        let short = layout(&input("Short Title Here", &["Tidewatch"], 1));
        assert!(!title_lines(&short).iter().any(|p| p.text.ends_with('…')));
    }

    #[test]
    fn title_starts_under_the_fandom_and_uses_the_size_steps() {
        let l = layout(&input("Tide Notes", &["Tidewatch"], 1));
        let fandom = l.texts.iter().find(|p| p.weight == 500).unwrap();
        assert!((fandom.baseline - 104.0).abs() < 0.01);
        let title = title_lines(&l)[0];
        assert!(title.top >= fandom.baseline + 40.0);
        assert!(title.size <= TITLE_MAX_SIZE && title.size >= TITLE_MIN_SIZE);
    }

    #[test]
    fn two_fandoms_show_both_colours_and_three_use_the_first_two() {
        let two = svg(&input("T", &["Tidewatch", "Saltroad"], 1));
        assert!(two.contains("<polygon"), "split drawn");
        let three = svg(&input("T", &["Tidewatch", "Saltroad", "Kestrel Ward"], 1));
        assert_eq!(three.matches("<polygon").count(), 1);
    }

    #[test]
    fn no_fandom_yet_gets_the_slate() {
        assert_eq!(auto_for("No fandom yet"), "#35424f");
    }

    #[test]
    fn same_inputs_give_the_same_version_and_pattern() {
        let a = input("Tide Notes", &["Tidewatch"], 940);
        assert_eq!(version(&a), version(&a.clone()));
        assert_ne!(
            version(&a),
            version(&input("Tide Notes", &["Tidewatch"], 941))
        );
        assert_eq!(svg(&a), svg(&a.clone()));
    }

    #[test]
    fn render_pair_gives_full_and_small_png() {
        let (big, small) = render_pair(&input("Tide Notes", &["Tidewatch"], 940)).expect("renders");
        assert_eq!(&big[1..4], b"PNG");
        assert_eq!(&small[1..4], b"PNG");
    }

    /// Writes 12 sample covers across the real range. Runs only when
    /// ATLAS_SAMPLE_COVERS names an empty or new folder to write into.
    #[test]
    fn save_sample_covers() {
        let Some(dir) = std::env::var_os("ATLAS_SAMPLE_COVERS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("sample folder");
        // One seed per pattern family, found by search, so all ten appear.
        let seeds: Vec<String> = (0..10u64)
            .map(|f| {
                (0..)
                    .map(|k| format!("sample-{k}"))
                    .find(|s| pattern_family(s) == f)
                    .expect("seed")
            })
            .collect();
        let light = normalize("#e8e0c8").expect("colour");
        let over_long = "A Very Long Invented Title That Goes On And On ".repeat(7);
        type Spec<'a> = (&'a str, &'a str, Vec<(&'a str, Option<String>)>, i64);
        let specs: Vec<Spec> = vec![
            ("Tide Notes", "Ada Quill", vec![("Tidewatch", None)], 940),
            (
                "The Lighthouse Accord",
                "saltmarsh_owl",
                vec![("Tidewatch", None)],
                187_000,
            ),
            (
                "A Reasonable Amount of Dragons",
                "quillfeather",
                vec![("Nine Lanterns", None)],
                54_000,
            ),
            (
                "Borrowed Weather",
                "ninth_lantern",
                vec![("Hollow Keep", None), ("Saltroad", None)],
                129_000,
            ),
            ("Tin Crown", "marrowgate", vec![("Saltroad", None)], 298_000),
            (
                "Seven Winters at Hollow Keep and the Long Road Back to the Sea at Last",
                "brackenfold",
                vec![("Hollow Keep", None)],
                212_000,
            ),
            (
                "Supercalifragilisticexpialidociousandmoreletterswithoutanybreaks",
                "Ilse Brandt",
                vec![("Marrow Lane", None)],
                1_200_000,
            ),
            (
                "Ménage à Trois, Déjà Vu Café",
                "Renée Ashdown",
                vec![("Kestrel Ward", None)],
                61_000,
            ),
            (
                over_long.as_str(),
                "Oren Vale",
                vec![("Brackenfold", None), ("Glasshouse Rules", None)],
                2_000,
            ),
            (
                "Paper Harbour",
                "inkandtide",
                vec![("Glasshouse Rules", Some(light.clone()))],
                112_000,
            ),
            ("Short", "Ila Brandt", vec![("Kestrel Ward", None)], 3_400),
            (
                "What the Cartographer Left Out",
                "inkandtide",
                vec![("Nine Lanterns", None)],
                88_000,
            ),
        ];
        let mut colours = std::collections::HashSet::new();
        for (i, (title, author, fandoms, words)) in specs.iter().enumerate() {
            let fandoms: Vec<(String, String)> = fandoms
                .iter()
                .map(|(n, custom)| {
                    let c = custom.clone().unwrap_or_else(|| auto_for(n).to_string());
                    colours.insert(c.clone());
                    (n.to_string(), c)
                })
                .collect();
            let input = CoverInput {
                fandoms,
                title: title.to_string(),
                author: author.to_string(),
                words: *words,
                seed: seeds[i % 10].clone(),
            };
            let (big, _small) = render_pair(&input).expect("renders");
            std::fs::write(dir.join(format!("sample-{:02}.png", i + 1)), big)
                .expect("write sample");
        }
        assert!(colours.len() >= 7, "auto colours vary: {}", colours.len());
    }
}
