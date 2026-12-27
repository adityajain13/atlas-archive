//! Reads the text of each page with its position, font and style. The content streams are
//! walked for the operators that place text (BT, Tf, Td, Tm, T*, Tj, TJ, ', ", cm, q, Q,
//! Do on form XObjects). Paths and images are skipped. Decoding uses the font's ToUnicode
//! map first, then its encoding with any Differences, then WinAnsi.

use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::HashMap;
use std::rc::Rc;

/// Largest nesting of form XObjects followed. Deeper ones are skipped.
const MAX_FORM_DEPTH: usize = 6;
/// Longest code range read from one ToUnicode entry. Longer ones are cut.
const MAX_RANGE: u32 = 65_536;

pub type Matrix = [f64; 6];
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `a` then `b`, in the PDF row-vector convention.
pub fn mul(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

/// One piece of text as drawn: where it starts on the page and how wide it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub text: String,
    pub x: f64,
    pub y: f64,
    /// Horizontal advance in page units.
    pub adv: f64,
    /// Font size in page units.
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
}

/// All the text of one page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageText {
    pub width: f64,
    pub height: f64,
    pub glyphs: Vec<Glyph>,
}

/// A font as the walker needs it.
pub struct Font {
    unicode: HashMap<u32, String>,
    /// One name per byte code, for simple fonts.
    single: Vec<String>,
    two_byte: bool,
    /// Width of each code as a fraction of the text size (the PDF value over 1000).
    widths: HashMap<u32, f64>,
    default_width: f64,
    pub bold: bool,
    pub italic: bool,
}

impl Font {
    fn fallback() -> Font {
        Font {
            unicode: HashMap::new(),
            single: winansi(),
            two_byte: false,
            widths: HashMap::new(),
            default_width: 0.5,
            bold: false,
            italic: false,
        }
    }

    fn load(doc: &Document, dict: &Dictionary) -> Font {
        let base_name = name_of(dict.get(b"BaseFont").ok().and_then(|o| deref(doc, o)));
        let subtype = name_of(dict.get(b"Subtype").ok().and_then(|o| deref(doc, o)));
        let mut unicode = HashMap::new();
        let mut cmap_two_byte = false;
        if let Some(stream) = dict
            .get(b"ToUnicode")
            .ok()
            .and_then(|o| deref(doc, o))
            .and_then(|o| o.as_stream().ok())
        {
            if let Ok(data) = stream.decompressed_content() {
                let (map, two) = parse_cmap(&data);
                unicode = map;
                cmap_two_byte = two;
            }
        }

        let mut single = winansi();
        if let Some(enc) = dict.get(b"Encoding").ok().and_then(|o| deref(doc, o)) {
            if let Ok(d) = enc.as_dict() {
                if let Some(diffs) = d
                    .get(b"Differences")
                    .ok()
                    .and_then(|o| deref(doc, o))
                    .and_then(|o| o.as_array().ok())
                {
                    let mut code = 0usize;
                    for item in diffs {
                        let item = deref(doc, item);
                        match item {
                            Some(Object::Integer(n)) => code = (*n).max(0) as usize,
                            Some(Object::Name(n)) => {
                                if code < 256 {
                                    single[code] =
                                        glyph_name(&String::from_utf8_lossy(n)).unwrap_or_default();
                                }
                                code += 1;
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        let first = dict
            .get(b"FirstChar")
            .ok()
            .and_then(|o| deref(doc, o))
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0)
            .max(0) as u32;
        let mut widths = HashMap::new();
        let mut default_width = 0.5;
        // A composite (Type0) font keeps its widths in the descendant font: /W and /DW.
        if let Some(desc) = dict
            .get(b"DescendantFonts")
            .ok()
            .and_then(|o| deref(doc, o))
            .and_then(|o| o.as_array().ok())
            .and_then(|a| a.first())
            .and_then(|o| dict_of(doc, o))
        {
            default_width = desc
                .get(b"DW")
                .ok()
                .and_then(|o| deref(doc, o))
                .and_then(|o| o.as_float_f64().ok())
                .unwrap_or(1000.0)
                / 1000.0;
            if let Some(w) = desc
                .get(b"W")
                .ok()
                .and_then(|o| deref(doc, o))
                .and_then(|o| o.as_array().ok())
            {
                cid_widths(doc, w, &mut widths);
            }
        }
        if let Some(arr) = dict
            .get(b"Widths")
            .ok()
            .and_then(|o| deref(doc, o))
            .and_then(|o| o.as_array().ok())
        {
            for (i, w) in arr.iter().enumerate() {
                if let Some(v) = deref(doc, w).and_then(|o| o.as_float_f64().ok()) {
                    widths.insert(first + i as u32, v / 1000.0);
                }
            }
        }

        let descriptor = dict
            .get(b"FontDescriptor")
            .ok()
            .and_then(|o| deref(doc, o))
            .and_then(|o| o.as_dict().ok());
        let italic_angle = descriptor
            .and_then(|d| d.get(b"ItalicAngle").ok())
            .and_then(|o| deref(doc, o))
            .and_then(|o| o.as_float_f64().ok())
            .unwrap_or(0.0);
        let lower = base_name.to_ascii_lowercase();
        let bold = ["bold", "black", "heavy", "semibold", "demi"]
            .iter()
            .any(|k| lower.contains(k));
        let italic = ["italic", "oblique"].iter().any(|k| lower.contains(k)) || italic_angle != 0.0;

        Font {
            unicode,
            single,
            two_byte: cmap_two_byte || subtype == "Type0",
            widths,
            default_width,
            bold,
            italic,
        }
    }

    /// Splits a string into codes. Two-byte fonts read two bytes a code.
    fn codes(&self, bytes: &[u8]) -> Vec<(u32, bool)> {
        if self.two_byte {
            bytes
                .chunks(2)
                .map(|c| {
                    let v = c.iter().fold(0u32, |a, b| (a << 8) | *b as u32);
                    (v, c.len() == 1)
                })
                .collect()
        } else {
            bytes.iter().map(|b| (*b as u32, true)).collect()
        }
    }

    fn decode(&self, code: u32) -> String {
        if let Some(s) = self.unicode.get(&code) {
            return s.clone();
        }
        if !self.two_byte && code < 256 {
            return self.single[code as usize].clone();
        }
        String::new()
    }

    fn width(&self, code: u32) -> f64 {
        self.widths
            .get(&code)
            .copied()
            .unwrap_or(self.default_width)
    }
}

/// Reads every page of the document, in page order.
pub fn pages_text(doc: &Document) -> Vec<PageText> {
    let mut walker = Walker {
        doc,
        cache: HashMap::new(),
        fallback: Rc::new(Font::fallback()),
    };
    let mut out = Vec::new();
    for (_, id) in doc.get_pages() {
        let (width, height) = media_box(doc, id);
        let mut glyphs = Vec::new();
        let content = doc.get_page_content(id);
        let resources = inherited(doc, id, b"Resources");
        if let Some(res) = resources.as_ref().and_then(|o| dict_of(doc, o)) {
            let state = State::new(walker.fallback.clone());
            walker.run(&content, res, state, 0, &mut glyphs);
        }
        out.push(PageText {
            width,
            height,
            glyphs,
        });
    }
    out
}

#[derive(Clone)]
struct State {
    ctm: Matrix,
    tm: Matrix,
    tlm: Matrix,
    fs: f64,
    th: f64,
    tc: f64,
    tw: f64,
    tl: f64,
    rise: f64,
    font: Rc<Font>,
}

impl State {
    fn new(font: Rc<Font>) -> State {
        State {
            ctm: IDENTITY,
            tm: IDENTITY,
            tlm: IDENTITY,
            fs: 1.0,
            th: 1.0,
            tc: 0.0,
            tw: 0.0,
            tl: 0.0,
            rise: 0.0,
            font,
        }
    }
}

struct Walker<'a> {
    doc: &'a Document,
    cache: HashMap<ObjectId, Rc<Font>>,
    fallback: Rc<Font>,
}

impl Walker<'_> {
    fn font(&mut self, res: &Dictionary, name: &[u8]) -> Rc<Font> {
        let entry = res
            .get(b"Font")
            .ok()
            .and_then(|o| dict_of(self.doc, o))
            .and_then(|fonts| fonts.get(name).ok());
        let Some(entry) = entry else {
            return self.fallback.clone();
        };
        if let Object::Reference(id) = entry {
            if let Some(f) = self.cache.get(id) {
                return f.clone();
            }
            let font = dict_of(self.doc, entry)
                .map(|d| Rc::new(Font::load(self.doc, d)))
                .unwrap_or_else(|| self.fallback.clone());
            self.cache.insert(*id, font.clone());
            return font;
        }
        dict_of(self.doc, entry)
            .map(|d| Rc::new(Font::load(self.doc, d)))
            .unwrap_or_else(|| self.fallback.clone())
    }

    fn run(
        &mut self,
        content: &[u8],
        res: &Dictionary,
        mut st: State,
        depth: usize,
        out: &mut Vec<Glyph>,
    ) {
        let Ok(content) = Content::decode(content) else {
            return;
        };
        let mut stack: Vec<State> = Vec::new();
        for op in &content.operations {
            let nums: Vec<f64> = op
                .operands
                .iter()
                .filter_map(|o| o.as_float_f64().ok())
                .collect();
            match op.operator.as_str() {
                "q" => stack.push(st.clone()),
                "Q" => {
                    if let Some(prev) = stack.pop() {
                        st = prev;
                    }
                }
                "cm" if nums.len() == 6 => {
                    st.ctm = mul(
                        [nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]],
                        st.ctm,
                    );
                }
                "BT" => {
                    st.tm = IDENTITY;
                    st.tlm = IDENTITY;
                }
                "Tf" => {
                    if let Some(name) = op.operands.first().and_then(|o| o.as_name().ok()) {
                        st.font = self.font(res, name);
                    }
                    if let Some(size) = nums.last() {
                        st.fs = *size;
                    }
                }
                "Tc" if !nums.is_empty() => st.tc = nums[0],
                "Tw" if !nums.is_empty() => st.tw = nums[0],
                "Tz" if !nums.is_empty() => st.th = nums[0] / 100.0,
                "TL" if !nums.is_empty() => st.tl = nums[0],
                "Ts" if !nums.is_empty() => st.rise = nums[0],
                "Td" if nums.len() == 2 => {
                    st.tlm = mul([1.0, 0.0, 0.0, 1.0, nums[0], nums[1]], st.tlm);
                    st.tm = st.tlm;
                }
                "TD" if nums.len() == 2 => {
                    st.tl = -nums[1];
                    st.tlm = mul([1.0, 0.0, 0.0, 1.0, nums[0], nums[1]], st.tlm);
                    st.tm = st.tlm;
                }
                "Tm" if nums.len() == 6 => {
                    st.tlm = [nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]];
                    st.tm = st.tlm;
                }
                "T*" => next_line(&mut st),
                "Tj" => {
                    if let Some(s) = op.operands.first().and_then(string_bytes) {
                        self.show(&s, &mut st, out);
                    }
                }
                "'" => {
                    next_line(&mut st);
                    if let Some(s) = op.operands.first().and_then(string_bytes) {
                        self.show(&s, &mut st, out);
                    }
                }
                "\"" => {
                    if nums.len() >= 2 {
                        st.tw = nums[0];
                        st.tc = nums[1];
                    }
                    next_line(&mut st);
                    if let Some(s) = op.operands.get(2).and_then(string_bytes) {
                        self.show(&s, &mut st, out);
                    }
                }
                "TJ" => {
                    if let Some(items) = op.operands.first().and_then(|o| o.as_array().ok()) {
                        for item in items {
                            match item {
                                Object::String(bytes, _) => self.show(bytes, &mut st, out),
                                other => {
                                    if let Ok(n) = other.as_float_f64() {
                                        let tx = -n / 1000.0 * st.fs * st.th;
                                        st.tm = mul([1.0, 0.0, 0.0, 1.0, tx, 0.0], st.tm);
                                    }
                                }
                            }
                        }
                    }
                }
                "Do" if depth < MAX_FORM_DEPTH => {
                    if let Some(name) = op.operands.first().and_then(|o| o.as_name().ok()) {
                        self.form(res, name, &st, depth, out);
                    }
                }
                _ => {}
            }
        }
    }

    /// Runs a form XObject with its own matrix and resources.
    fn form(
        &mut self,
        res: &Dictionary,
        name: &[u8],
        st: &State,
        depth: usize,
        out: &mut Vec<Glyph>,
    ) {
        let stream = res
            .get(b"XObject")
            .ok()
            .and_then(|o| dict_of(self.doc, o))
            .and_then(|xo| xo.get(name).ok())
            .and_then(|o| deref(self.doc, o))
            .and_then(|o| o.as_stream().ok());
        let Some(stream) = stream else {
            return;
        };
        let is_form = stream
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(|o| o.as_name().ok())
            .is_some_and(|n| n == b"Form");
        if !is_form {
            return;
        }
        let matrix = stream
            .dict
            .get(b"Matrix")
            .ok()
            .and_then(|o| deref(self.doc, o))
            .and_then(|o| o.as_array().ok())
            .map(|a| {
                let v: Vec<f64> = a.iter().filter_map(|o| o.as_float_f64().ok()).collect();
                if v.len() == 6 {
                    [v[0], v[1], v[2], v[3], v[4], v[5]]
                } else {
                    IDENTITY
                }
            })
            .unwrap_or(IDENTITY);
        let form_res = stream
            .dict
            .get(b"Resources")
            .ok()
            .and_then(|o| dict_of(self.doc, o))
            .cloned()
            .unwrap_or_else(|| res.clone());
        let Ok(data) = stream.decompressed_content() else {
            return;
        };
        let mut inner = st.clone();
        inner.ctm = mul(matrix, st.ctm);
        self.run(&data, &form_res, inner, depth + 1, out);
    }

    fn show(&mut self, bytes: &[u8], st: &mut State, out: &mut Vec<Glyph>) {
        let font = st.font.clone();
        for (code, single) in font.codes(bytes) {
            let text = font.decode(code);
            let w = font.width(code);
            let c = mul(st.tm, st.ctm);
            let scale = c[0].hypot(c[1]);
            if !text.is_empty() && !text.chars().all(char::is_control) {
                out.push(Glyph {
                    text,
                    x: c[2] * st.rise + c[4],
                    y: c[3] * st.rise + c[5],
                    adv: (w * st.fs + st.tc) * st.th * scale,
                    size: st.fs * c[2].hypot(c[3]),
                    bold: font.bold,
                    italic: font.italic,
                });
            }
            let word_space = if single && code == 32 { st.tw } else { 0.0 };
            let adv_text = (w * st.fs + st.tc + word_space) * st.th;
            st.tm = mul([1.0, 0.0, 0.0, 1.0, adv_text, 0.0], st.tm);
        }
    }
}

fn next_line(st: &mut State) {
    st.tlm = mul([1.0, 0.0, 0.0, 1.0, 0.0, -st.tl], st.tlm);
    st.tm = st.tlm;
}

fn string_bytes(o: &Object) -> Option<Vec<u8>> {
    match o {
        Object::String(bytes, _) => Some(bytes.clone()),
        _ => None,
    }
}

fn deref<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    match o {
        Object::Reference(id) => doc.get_object(*id).ok(),
        other => Some(other),
    }
}

/// The dictionary a value names. A stream gives its dictionary.
fn dict_of<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Dictionary> {
    let o = deref(doc, o)?;
    match o {
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

fn name_of(o: Option<&Object>) -> String {
    o.and_then(|o| o.as_name().ok())
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .unwrap_or_default()
}

/// A page's value for a key, looked up through the page tree (Resources, MediaBox).
fn inherited(doc: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut id = Some(page);
    for _ in 0..32 {
        let current = id?;
        let dict = doc.get_dictionary(current).ok()?;
        if let Ok(v) = dict.get(key) {
            return deref(doc, v).cloned();
        }
        id = dict.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }
    None
}

fn media_box(doc: &Document, page: ObjectId) -> (f64, f64) {
    let default = (612.0, 792.0);
    let Some(arr) = inherited(doc, page, b"MediaBox").and_then(|o| o.as_array().ok().cloned())
    else {
        return default;
    };
    let v: Vec<f64> = arr
        .iter()
        .filter_map(|o| deref(doc, o).and_then(|o| o.as_float_f64().ok()))
        .collect();
    if v.len() == 4 {
        let w = (v[2] - v[0]).abs();
        let h = (v[3] - v[1]).abs();
        if w > 0.0 && h > 0.0 {
            return (w, h);
        }
    }
    default
}

/// The /W array of a composite font: `c [w1 w2 ...]` gives widths from code c on, and
/// `cfirst clast w` gives one width for a range. Widths are kept as fractions of 1000.
fn cid_widths(doc: &Document, w: &[Object], out: &mut HashMap<u32, f64>) {
    let num = |o: &Object| deref(doc, o).and_then(|o| o.as_float_f64().ok());
    let mut i = 0;
    while i < w.len() {
        let Some(first) = num(&w[i]) else { break };
        let first = first.max(0.0) as u32;
        match w.get(i + 1).and_then(|o| deref(doc, o)) {
            Some(Object::Array(list)) => {
                for (k, v) in list.iter().enumerate() {
                    if let Some(v) = num(v) {
                        out.insert(first + k as u32, v / 1000.0);
                    }
                }
                i += 2;
            }
            Some(_) => {
                let Some(last) = num(&w[i + 1]) else { break };
                let last = last.max(0.0) as u32;
                let Some(v) = w.get(i + 2).and_then(num) else {
                    break;
                };
                if last >= first && last - first < MAX_RANGE {
                    for c in first..=last {
                        out.insert(c, v / 1000.0);
                    }
                }
                i += 3;
            }
            None => break,
        }
    }
}

/// ToUnicode entries: the code-to-text map, and whether the codes are two bytes long.
fn parse_cmap(data: &[u8]) -> (HashMap<u32, String>, bool) {
    let text = String::from_utf8_lossy(data).into_owned();
    let mut map = HashMap::new();
    let mut two = false;
    for (begin, end, is_range) in [
        ("beginbfchar", "endbfchar", false),
        ("beginbfrange", "endbfrange", true),
    ] {
        let mut rest = text.as_str();
        while let Some(start) = rest.find(begin) {
            let after = &rest[start + begin.len()..];
            let Some(stop) = after.find(end) else {
                break;
            };
            let toks = tokens(&after[..stop]);
            if is_range {
                parse_ranges(&toks, &mut map, &mut two);
            } else {
                for pair in toks.chunks(2) {
                    if let [Tok::Hex(src), Tok::Hex(dst)] = pair {
                        two |= src.len() == 2;
                        map.insert(code_of(src), utf16(dst));
                    }
                }
            }
            rest = &after[stop + end.len()..];
        }
    }
    (map, two)
}

enum Tok {
    Hex(Vec<u8>),
    Open,
    Close,
}

fn tokens(s: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '<' => {
                let hex: String = chars.by_ref().take_while(|c| *c != '>').collect();
                out.push(Tok::Hex(unhex(&hex)));
            }
            '[' => out.push(Tok::Open),
            ']' => out.push(Tok::Close),
            _ => {}
        }
    }
    out
}

fn parse_ranges(toks: &[Tok], map: &mut HashMap<u32, String>, two: &mut bool) {
    let mut i = 0;
    while i + 2 < toks.len() {
        let (Tok::Hex(lo), Tok::Hex(hi)) = (&toks[i], &toks[i + 1]) else {
            break;
        };
        *two |= lo.len() == 2;
        let (lo, hi) = (code_of(lo), code_of(hi));
        if hi < lo || hi - lo >= MAX_RANGE {
            i += 3;
            continue;
        }
        match &toks[i + 2] {
            Tok::Hex(dst) => {
                let base = utf16(dst);
                for (k, c) in (lo..=hi).enumerate() {
                    map.insert(c, offset_text(&base, k as u32));
                }
                i += 3;
            }
            Tok::Open => {
                let mut j = i + 3;
                let mut k = 0u32;
                while j < toks.len() {
                    match &toks[j] {
                        Tok::Hex(dst) => {
                            if lo + k <= hi {
                                map.insert(lo + k, utf16(dst));
                            }
                            k += 1;
                        }
                        Tok::Close => break,
                        Tok::Open => {}
                    }
                    j += 1;
                }
                i = j + 1;
            }
            Tok::Close => i += 3,
        }
    }
}

fn code_of(bytes: &[u8]) -> u32 {
    bytes.iter().take(4).fold(0u32, |a, b| (a << 8) | *b as u32)
}

fn unhex(s: &str) -> Vec<u8> {
    let digits: Vec<u8> = s
        .bytes()
        .filter(|b| b.is_ascii_hexdigit())
        .map(|b| (b as char).to_digit(16).unwrap_or(0) as u8)
        .collect();
    digits
        .chunks(2)
        .map(|c| c[0] << 4 | c.get(1).copied().unwrap_or(0))
        .collect()
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_be_bytes(*c))
        .collect();
    if units.is_empty() {
        // A one-byte target is a plain character code.
        return bytes.iter().map(|b| char::from(*b)).collect();
    }
    String::from_utf16_lossy(&units)
}

/// Adds `k` to the last character of a mapped text, as a bfrange does.
fn offset_text(base: &str, k: u32) -> String {
    let mut units: Vec<u16> = base.encode_utf16().collect();
    if let Some(last) = units.last_mut() {
        *last = last.wrapping_add(k as u16);
    }
    String::from_utf16_lossy(&units)
}

/// Encoding of a simple font: WinAnsi for the ASCII and Latin-1 range, and the common
/// punctuation in 0x80 to 0x9F. MacRoman is read the same way, so accented letters
/// above ASCII can come out wrong in MacRoman files.
fn winansi() -> Vec<String> {
    let mut t = vec![String::new(); 256];
    for (c, slot) in t.iter_mut().enumerate().take(0x7F).skip(0x20) {
        *slot = char::from(c as u8).to_string();
    }
    let high = [
        (0x80, '\u{20AC}'),
        (0x82, '\u{201A}'),
        (0x83, '\u{0192}'),
        (0x84, '\u{201E}'),
        (0x85, '\u{2026}'),
        (0x86, '\u{2020}'),
        (0x87, '\u{2021}'),
        (0x88, '\u{02C6}'),
        (0x89, '\u{2030}'),
        (0x8A, '\u{0160}'),
        (0x8B, '\u{2039}'),
        (0x8C, '\u{0152}'),
        (0x8E, '\u{017D}'),
        (0x91, '\u{2018}'),
        (0x92, '\u{2019}'),
        (0x93, '\u{201C}'),
        (0x94, '\u{201D}'),
        (0x95, '\u{2022}'),
        (0x96, '\u{2013}'),
        (0x97, '\u{2014}'),
        (0x98, '\u{02DC}'),
        (0x99, '\u{2122}'),
        (0x9A, '\u{0161}'),
        (0x9B, '\u{203A}'),
        (0x9C, '\u{0153}'),
        (0x9E, '\u{017E}'),
        (0x9F, '\u{0178}'),
    ];
    for (c, ch) in high {
        t[c] = ch.to_string();
    }
    for (c, slot) in t.iter_mut().enumerate().skip(0xA0) {
        *slot = char::from_u32(c as u32)
            .map(|c| c.to_string())
            .unwrap_or_default();
    }
    t[0x09] = "\t".into();
    t[0x0A] = "\n".into();
    t[0x0D] = "\n".into();
    t
}

/// The character for a glyph name, for the names a Differences array usually gives.
fn glyph_name(name: &str) -> Option<String> {
    let known = [
        ("space", " "),
        ("period", "."),
        ("comma", ","),
        ("colon", ":"),
        ("semicolon", ";"),
        ("exclam", "!"),
        ("question", "?"),
        ("hyphen", "-"),
        ("endash", "\u{2013}"),
        ("emdash", "\u{2014}"),
        ("quoteleft", "\u{2018}"),
        ("quoteright", "\u{2019}"),
        ("quotedblleft", "\u{201C}"),
        ("quotedblright", "\u{201D}"),
        ("quotesingle", "'"),
        ("quotedbl", "\""),
        ("ellipsis", "\u{2026}"),
        ("bullet", "\u{2022}"),
        ("parenleft", "("),
        ("parenright", ")"),
        ("ampersand", "&"),
        ("asterisk", "*"),
        ("slash", "/"),
        ("at", "@"),
        ("dollar", "$"),
        ("percent", "%"),
        ("numbersign", "#"),
        ("fi", "\u{FB01}"),
        ("fl", "\u{FB02}"),
        ("zero", "0"),
        ("one", "1"),
        ("two", "2"),
        ("three", "3"),
        ("four", "4"),
        ("five", "5"),
        ("six", "6"),
        ("seven", "7"),
        ("eight", "8"),
        ("nine", "9"),
        ("underscore", "_"),
        ("plus", "+"),
        ("equal", "="),
    ];
    if let Some((_, s)) = known.iter().find(|(n, _)| *n == name) {
        return Some((*s).to_string());
    }
    if name.len() == 1 && name.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Some(name.to_string());
    }
    let hex = name
        .strip_prefix("uni")
        .or_else(|| name.strip_prefix('u'))?;
    let v = u32::from_str_radix(hex.get(..4.min(hex.len()))?, 16).ok()?;
    char::from_u32(v).map(|c| c.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_unicode_maps_single_and_range_entries() {
        let cmap = b"2 begincodespacerange <00> <FF> endcodespacerange
            3 beginbfchar <01> <0041> <02> <00620063> <0003> <0043> endbfchar
            1 beginbfrange <10> <12> <0061> endbfrange
            1 beginbfrange <20> <21> [<0058> <0059>] endbfrange";
        let (map, two) = parse_cmap(cmap);
        assert!(two);
        assert_eq!(map.get(&1).map(String::as_str), Some("A"));
        assert_eq!(map.get(&0x11).map(String::as_str), Some("b"));
        assert_eq!(map.get(&0x21).map(String::as_str), Some("Y"));
    }

    #[test]
    fn differences_names_resolve() {
        assert_eq!(glyph_name("quoteright").as_deref(), Some("\u{2019}"));
        assert_eq!(glyph_name("uni00E9").as_deref(), Some("\u{e9}"));
        assert_eq!(glyph_name("Q").as_deref(), Some("Q"));
        assert_eq!(glyph_name("notAGlyph"), None);
    }

    #[test]
    fn matrices_compose() {
        let m = mul(
            [1.0, 0.0, 0.0, 1.0, 10.0, 0.0],
            [2.0, 0.0, 0.0, 2.0, 0.0, 0.0],
        );
        assert_eq!(m[4], 20.0);
    }
}
