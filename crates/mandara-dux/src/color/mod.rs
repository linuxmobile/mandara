//! Colour math: sRGB ↔ CIELAB ↔ LCH conversions, tone mapping, SVG colour
//! scanning and the SVG filter wrappers that tint app artwork.
//!
//! Every conversion is cached the way the original engine cached it: the
//! same handful of palette colours are converted thousands of times per
//! build, and LCH gamut search is a 24-step binary search.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::error::{DuxError, Result};

mod constants;
mod styles;
mod types;

pub use constants::*;
pub use styles::*;
pub use types::*;

/// Largest entry count of each colour cache before it is cleared.
const MAX_COLOR_CACHE: usize = 4096;
const MAX_CONTRAST_CACHE: usize = 256;

const D65: [f64; 3] = [0.95047, 1.0, 1.08883];

/// Default tone drop of [`darker`] and its clamp.
pub const DARKER_TONES: f64 = 12.0;
pub const DARKER_FLOOR: f64 = 10.0;
pub const DARKER_CEILING: f64 = 98.0;

fn lock<T>(cache: &'static Mutex<T>) -> MutexGuard<'static, T> {
    cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn lab_cache() -> &'static Mutex<HashMap<[u8; 3], [f64; 3]>> {
    static CACHE: OnceLock<Mutex<HashMap<[u8; 3], [f64; 3]>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn lch_cache() -> &'static Mutex<HashMap<[u64; 3], String>> {
    static CACHE: OnceLock<Mutex<HashMap<[u64; 3], String>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn contrast_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// The core theme colour tokens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Palette {
    pub tile: String,
    pub glyph: String,
    pub back: String,
}

impl Palette {
    /// The tokens keyed by name (`tile`, `glyph`, `back`), for
    /// [`paint_tokens`].
    pub fn map(&self) -> HashMap<&'static str, String> {
        let mut map = HashMap::with_capacity(3);
        if !self.tile.is_empty() {
            map.insert("tile", self.tile.clone());
        }
        if !self.glyph.is_empty() {
            map.insert("glyph", self.glyph.clone());
        }
        if !self.back.is_empty() {
            map.insert("back", self.back.clone());
        }
        map
    }
}

/// Per-app or per-group tile colours and optional ring/reach/glass/cutout
/// settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub tile: String,
    pub glyph: String,
    pub back: String,
    pub ring: String,
    pub bare: String,
    pub cutout: String,
    pub tint: String,
    pub reach: f64,
    pub glass: f64,
    pub has_glass: bool,
}

impl Tile {
    /// The core tile/glyph/back palette.
    pub fn palette(&self) -> Palette {
        Palette { tile: self.tile.clone(), glyph: self.glyph.clone(), back: self.back.clone() }
    }

    /// The colour tokens keyed by name.
    pub fn map(&self) -> HashMap<&'static str, String> {
        self.palette().map()
    }
}

fn is_hex(text: &str) -> bool {
    let digits = text.strip_prefix('#').unwrap_or("");
    (digits.len() == 3 || digits.len() == 6) && digits.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Parses a `#rgb` or `#rrggbb` hex string into 8-bit sRGB channels.
pub fn parse_hex(value: &str) -> Result<[u8; 3]> {
    let text = value.trim();
    if !is_hex(text) {
        return Err(DuxError::build(format!("invalid hex color: {value:?}")));
    }
    let digits = &text[1..];
    if digits.len() == 3 {
        let b = digits.as_bytes();
        return Ok([hex_nibble(b[0]) * 17, hex_nibble(b[1]) * 17, hex_nibble(b[2]) * 17]);
    }
    let pair = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).unwrap_or(0);
    Ok([pair(0), pair(2), pair(4)])
}

fn hex_nibble(ch: u8) -> u8 {
    match ch {
        b'0'..=b'9' => ch - b'0',
        b'a'..=b'f' => ch - b'a' + 10,
        _ => ch - b'A' + 10,
    }
}

/// Formats 8-bit sRGB channels as lowercase `#rrggbb`.
pub fn to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// Validates and normalizes a `#rgb` or `#rrggbb` value to lowercase
/// `#rrggbb`.
pub fn normalize_color(value: &str, what: &str) -> Result<String> {
    parse_hex(value).map(to_hex).map_err(|_| DuxError::build(format!("{what} is not a #rgb or #rrggbb color: {value:?}")))
}

/// Parses a hex colour into sRGB channel floats in `[0, 1]`.
pub fn rgb01(color: &str) -> Result<[f64; 3]> {
    let rgb = parse_hex(color)?;
    Ok([rgb[0] as f64 / 255.0, rgb[1] as f64 / 255.0, rgb[2] as f64 / 255.0])
}

/// The perceptual Rec.709 sRGB channel luma in `[0, 1]`, without gamma
/// linearization.
pub fn luma(rgb: [u8; 3]) -> f64 {
    (0.2126 * rgb[0] as f64 + 0.7152 * rgb[1] as f64 + 0.0722 * rgb[2] as f64) / 255.0
}

fn to_linear(channel: f64) -> f64 {
    if channel <= 0.04045 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
}

fn from_linear(channel: f64) -> f64 {
    if channel <= 0.0031308 { channel * 12.92 } else { 1.055 * channel.powf(1.0 / 2.4) - 0.055 }
}

/// WCAG relative luminance for `0..1` sRGB channels.
pub fn relative_luminance(rgb: [f64; 3]) -> f64 {
    0.2126 * to_linear(rgb[0]) + 0.7152 * to_linear(rgb[1]) + 0.0722 * to_linear(rgb[2])
}

/// The WCAG contrast ratio between two `0..1` sRGB colours.
pub fn contrast_ratio(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (lo, hi) = if la > lb { (lb, la) } else { (la, lb) };
    (hi + 0.05) / (lo + 0.05)
}

/// Converts an 8-bit sRGB color to CIELAB (L*, a*, b*).
pub fn rgb_to_lab(rgb: [u8; 3]) -> [f64; 3] {
    if let Some(hit) = lock(lab_cache()).get(&rgb) {
        return *hit;
    }
    let r = to_linear(rgb[0] as f64 / 255.0);
    let g = to_linear(rgb[1] as f64 / 255.0);
    let b = to_linear(rgb[2] as f64 / 255.0);
    let x = 0.4124564 * r + 0.3575761 * g + 0.1804375 * b;
    let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
    let z = 0.0193339 * r + 0.1191920 * g + 0.9503041 * b;
    let f = |t: f64| if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 };
    let (fx, fy, fz) = (f(x / D65[0]), f(y / D65[1]), f(z / D65[2]));
    let lab = [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)];
    let mut cache = lock(lab_cache());
    if cache.len() >= MAX_COLOR_CACHE {
        cache.clear();
    }
    cache.insert(rgb, lab);
    lab
}

/// Converts CIELAB (L*, a*, b*) to unclamped sRGB channel floats.
pub fn lab_to_rgb_float(lab: [f64; 3]) -> [f64; 3] {
    let fy = (lab[0] + 16.0) / 116.0;
    let fx = fy + lab[1] / 500.0;
    let fz = fy - lab[2] / 200.0;
    let inv = |t: f64| {
        let t3 = t * t * t;
        if t3 > 216.0 / 24389.0 { t3 } else { (116.0 * t - 16.0) / (24389.0 / 27.0) }
    };
    let x = inv(fx) * D65[0];
    let y = inv(fy) * D65[1];
    let z = inv(fz) * D65[2];
    [
        from_linear(3.2404542 * x - 1.5371385 * y - 0.4985314 * z),
        from_linear(-0.9692660 * x + 1.8760108 * y + 0.0415560 * z),
        from_linear(0.0556434 * x - 0.2040259 * y + 1.0572252 * z),
    ]
}

/// Whether `text` is a valid icon or shape name
/// (`[A-Za-z0-9_+][A-Za-z0-9_.+@-]*`).
pub fn valid_name(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else { return false };
    (first.is_ascii_alphanumeric() || first == '_' || first == '+') && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+' | '@' | '-'))
}

fn mod360(deg: f64) -> f64 {
    let mut m = deg % 360.0;
    if m < 0.0 {
        m += 360.0;
    }
    if m == 360.0 { 0.0 } else { m }
}

/// Converts CIELAB (L*, C*, hue in degrees) to the nearest in-gamut sRGB hex
/// colour, lowering chroma by binary search when needed.
pub fn lch(lightness: f64, chroma: f64, hue: f64) -> String {
    let cacheable = !lightness.is_nan() && !chroma.is_nan() && !hue.is_nan();
    let key = [lightness.to_bits(), chroma.to_bits(), hue.to_bits()];
    if cacheable && let Some(hit) = lock(lch_cache()).get(&key) {
        return hit.clone();
    }
    let angle = hue * std::f64::consts::PI / 180.0;
    let (sin_a, cos_a) = (angle.sin(), angle.cos());
    let at = |c: f64| lab_to_rgb_float([lightness, c * cos_a, c * sin_a]);
    let in_gamut = |rgb: [f64; 3]| rgb.iter().all(|v| (-0.0005..=1.0005).contains(v));
    let mut rgb = at(chroma);
    if !in_gamut(rgb) {
        let (mut low, mut high) = (0.0, chroma);
        for _ in 0..24 {
            let mid = (low + high) / 2.0;
            if in_gamut(at(mid)) { low = mid } else { high = mid }
        }
        rgb = at(low);
    }
    let mut out = [0u8; 3];
    for (i, v) in rgb.iter().enumerate() {
        out[i] = (v * 255.0).round_ties_even().clamp(0.0, 255.0) as u8;
    }
    let hex = to_hex(out);
    if cacheable {
        let mut cache = lock(lch_cache());
        if cache.len() >= MAX_COLOR_CACHE {
            cache.clear();
        }
        cache.insert(key, hex.clone());
    }
    hex
}

/// `(L*, C*, hue in degrees [0, 360))` of a hex colour.
pub fn lch_of(color: &str) -> Result<[f64; 3]> {
    let rgb = parse_hex(color)?;
    let lab = rgb_to_lab(rgb);
    let hue = mod360(lab[2].atan2(lab[1]) * 180.0 / std::f64::consts::PI);
    Ok([lab[0], lab[1].hypot(lab[2]), hue])
}

/// `color` shifted to CIELAB lightness `target`, keeping hue and the maximum
/// in-gamut chroma.
pub fn toned(color: &str, target: f64) -> Result<String> {
    let values = lch_of(color)?;
    Ok(lch(target, values[1], values[2]))
}

/// Lowers CIELAB L* by `tones` (negative tones lighten), clamped to
/// `floor..=ceiling`.
pub fn darker_to(color: &str, tones: f64, floor: f64, ceiling: f64) -> Result<String> {
    let rgb = parse_hex(color)?;
    let lightness = rgb_to_lab(rgb)[0];
    toned(color, (lightness - tones).clamp(floor, ceiling))
}

/// Lowers L* by 12 tones (floor 10, ceiling 98); a negative drop lightens.
pub fn darker(color: &str) -> Result<String> {
    darker_to(color, DARKER_TONES, DARKER_FLOOR, DARKER_CEILING)
}

/// Lowers L* by `tones` with [`darker`]'s clamp.
pub fn darker_by(color: &str, tones: f64) -> Result<String> {
    darker_to(color, tones, DARKER_FLOOR, DARKER_CEILING)
}

/// Shifts `hue` toward `source` by half the angular difference, capped at
/// [`HARMONIZE_MAX`].
pub fn harmonize(hue: f64, source: f64) -> f64 {
    let diff = mod360(source - hue + 180.0) - 180.0;
    let turn = (diff.abs() / 2.0).min(HARMONIZE_MAX);
    mod360(hue + turn.copysign(diff))
}

/// Replaces `@tile`, `@glyph` and `@back` tokens in `text` from `palette`.
pub fn paint_tokens(text: &str, palette: &HashMap<&'static str, String>) -> String {
    paint_tokens_with(text, |token| palette.get(token).cloned())
}

/// Replaces `@tile`, `@glyph` and `@back` tokens in `text` with `lookup`'s
/// values; a token it does not resolve is left in place.
pub fn paint_tokens_with(text: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    const TOKENS: [&str; 3] = ["tile", "glyph", "back"];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('@') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        let token = TOKENS.iter().find(|token| tail.starts_with(**token));
        match token {
            Some(token) if tail[token.len()..].chars().next().is_none_or(|c| !is_word_char(c)) => {
                match lookup(token) {
                    Some(replacement) => out.push_str(&replacement),
                    None => {
                        out.push('@');
                        out.push_str(token);
                    }
                }
                rest = &tail[token.len()..];
            }
            _ => {
                out.push('@');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Word characters as the original regular expressions mean them: ASCII
/// only, like `\b`.
fn is_word_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn is_word_or_amp(ch: char) -> bool {
    ch == '&' || ch == '_' || ch.is_alphabetic() || ch.is_numeric()
}

fn is_stray_tail(ch: char) -> bool {
    ch == '-' || ch == '_' || ch.is_alphabetic() || ch.is_numeric()
}

/// All unresolved `@name` tokens not immediately preceded by a word rune or
/// `&`.
pub fn find_stray_tokens(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let Some(idx) = text[i..].find('@') else { break };
        let at = i + idx;
        if at > 0
            && let Some(prev) = text[..at].chars().next_back()
            && is_word_or_amp(prev)
        {
            i = at + 1;
            continue;
        }
        let Some(next) = text[at + 1..].chars().next() else { break };
        if !next.is_ascii_alphabetic() {
            i = at + 1;
            continue;
        }
        let mut end = at + 2;
        for (offset, ch) in text[end..].char_indices() {
            if !is_stray_tail(ch) {
                break;
            }
            end = at + 2 + offset + ch.len_utf8();
        }
        found.push(text[at..end].to_string());
        i = end;
    }
    found
}

/// Byte spans of `<mask>` elements (self-closing or paired), which keep
/// their own colours when art is retoned.
fn mask_spans(content: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0;
    while let Some(idx) = content[i..].find("<mask") {
        let at = i + idx;
        let after = at + "<mask".len();
        if content[after..].chars().next().is_some_and(is_word_char) {
            i = after;
            continue;
        }
        let Some(gt) = content[after..].find('>') else { break };
        let tag_end = after + gt;
        if content[..tag_end].ends_with('/') {
            spans.push((at, tag_end + 1));
            i = tag_end + 1;
            continue;
        }
        let Some(close) = content[tag_end..].find("</mask>") else { break };
        let end = tag_end + close + "</mask>".len();
        spans.push((at, end));
        i = end;
    }
    spans
}

/// Splits content into alternating segments outside and inside `<mask>`
/// elements: even indices are art outside masks, odd indices are masks.
pub fn split_masks(content: &str) -> Vec<String> {
    let spans = mask_spans(content);
    if spans.is_empty() {
        return vec![content.to_string()];
    }
    let mut parts = Vec::with_capacity(spans.len() * 2 + 1);
    let mut pos = 0;
    for (start, end) in spans {
        parts.push(content[pos..start].to_string());
        parts.push(content[start..end].to_string());
        pos = end;
    }
    parts.push(content[pos..].to_string());
    parts
}

/// Content with every `<mask>` element removed.
pub fn strip_masks(content: &str) -> String {
    let parts = split_masks(content);
    if parts.len() == 1 {
        return parts[0].clone();
    }
    parts.iter().step_by(2).cloned().collect()
}

fn is_color_lead(ch: char) -> bool {
    matches!(ch, '"' | '\'' | ':') || ch.is_whitespace()
}

fn is_color_trail(ch: char) -> bool {
    matches!(ch, '"' | '\'' | ';' | ')' | '}') || ch.is_whitespace()
}

/// The end index of a `#rgb` / `#rrggbb` colour at `hash`, if it is a colour
/// (a `#` led by a quote, colon or space and followed by a delimiter): the
/// `#` of `url(#id)` is neither.
fn match_color_at(s: &str, hash: usize) -> Option<usize> {
    if hash == 0 || hash + 4 >= s.len() {
        return None;
    }
    let prev = s[..hash].chars().next_back()?;
    if !is_color_lead(prev) {
        return None;
    }
    for n in [6usize, 3] {
        let end = hash + 1 + n;
        if end >= s.len() {
            continue;
        }
        if !s.as_bytes()[hash + 1..end].iter().all(u8::is_ascii_hexdigit) {
            continue;
        }
        if s[end..].chars().next().is_some_and(is_color_trail) {
            return Some(end);
        }
    }
    None
}

/// All `#rgb` and `#rrggbb` colour values in `s`, excluding `url(#id)`.
pub fn find_colors(s: &str) -> Vec<String> {
    let mut colors = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let Some(idx) = s[i..].find('#') else { break };
        let hash = i + idx;
        match match_color_at(s, hash) {
            Some(end) => {
                colors.push(s[hash..end].to_string());
                i = end;
            }
            None => i = hash + 1,
        }
    }
    colors
}

/// Replaces every colour in `s` with `replace(match, original byte start)`.
pub fn replace_colors(s: &str, replace: impl Fn(&str, usize) -> String) -> String {
    let mut out = String::new();
    let mut last = 0;
    let mut i = 0;
    while i < s.len() {
        let Some(idx) = s[i..].find('#') else { break };
        let hash = i + idx;
        match match_color_at(s, hash) {
            Some(end) => {
                out.push_str(&s[last..hash]);
                out.push_str(&replace(&s[hash..end], hash));
                last = end;
                i = end;
            }
            None => i = hash + 1,
        }
    }
    if out.is_empty() && last == 0 {
        return s.to_string();
    }
    out.push_str(&s[last..]);
    out
}

/// The end of a `#rgb` / `#rrggbb` colour at `hash` for the stroke scanner,
/// which matches Go's `\b` after the digits.
fn hex_color_at(s: &str, hash: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.get(hash) != Some(&b'#') {
        return None;
    }
    for n in [6usize, 3] {
        let end = hash + 1 + n;
        if end > bytes.len() || !bytes[hash + 1..end].iter().all(u8::is_ascii_hexdigit) {
            continue;
        }
        if s[end..].chars().next().is_none_or(|c| !is_word_char(c)) {
            return Some(end);
        }
    }
    None
}

/// All `#rgb` / `#rrggbb` colours following `stroke=` or `stroke:` in `s`.
pub fn find_stroke_colors(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(idx) = s[i..].find("stroke") {
        let at = i + idx;
        let mut j = at + "stroke".len();
        let rest = &s[j..];
        if rest.starts_with("=\"") || rest.starts_with("='") {
            j += 2;
        } else if rest.starts_with(':') {
            j += 1;
            while let Some(ch) = s[j..].chars().next() {
                if ch.is_whitespace() { j += ch.len_utf8() } else { break }
            }
        } else {
            i = at + 1;
            continue;
        }
        match hex_color_at(s, j) {
            Some(end) => {
                out.push(s[j..end].to_string());
                i = end;
            }
            None => i = at + 1,
        }
    }
    out
}

/// Whether `prefix` (the text right before a colour) ends with a stroke
/// attribute or CSS property: `stroke="`, `stroke='` or `stroke:` + spaces.
fn stroke_leads(prefix: &str) -> bool {
    let prefix = prefix.trim_end_matches(char::is_whitespace);
    let Some(before) = prefix.strip_suffix(':').or_else(|| prefix.strip_suffix("=\"")).or_else(|| prefix.strip_suffix("='")) else {
        return false;
    };
    before.ends_with("stroke")
}

/// Moves every non-mask colour in `content` onto `tile`'s hue, keeping each
/// colour's L*.
///
/// With `lightest`, all lightnesses shift uniformly so the lightest colour
/// lands there, clamped to [`OWN_TONE_RANGE`].
pub fn retone(content: &str, tile: &str, lightest: Option<f64>) -> Result<String> {
    parse_hex(tile)?;
    let mut parts = split_masks(content);
    let mut shift = 0.0;
    let (mut floor, mut ceiling) = (f64::NEG_INFINITY, f64::INFINITY);
    if let Some(lightest) = lightest {
        let mut has_max = false;
        let mut max_tone = 0.0;
        for part in parts.iter().step_by(2) {
            for color in find_colors(part) {
                let tone = parse_hex(&color).map(rgb_to_lab).unwrap_or([0.0; 3])[0];
                if !has_max || tone > max_tone {
                    max_tone = tone;
                    has_max = true;
                }
            }
        }
        if has_max {
            shift = lightest - max_tone;
        }
        floor = OWN_TONE_RANGE[0];
        ceiling = OWN_TONE_RANGE[1];
    }
    for i in (0..parts.len()).step_by(2) {
        let retoned = replace_colors(&parts[i], |matched, _| {
            let tone = parse_hex(matched).map(rgb_to_lab).unwrap_or([0.0; 3])[0] + shift;
            toned(tile, tone.clamp(floor, ceiling)).unwrap_or_default()
        });
        parts[i] = retoned;
    }
    Ok(parts.concat())
}

/// `feColorMatrix` values mapping content luminance onto the tile-to-glyph
/// line.
pub fn mono_matrix(tile: &str, glyph: &str) -> Result<String> {
    let b = rgb01(tile)?;
    let g = rgb01(glyph)?;
    let luma = |c: [f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let (dark, light) = if luma(g) > luma(b) { (b, g) } else { (g, b) };
    let mut rows = [String::new(), String::new(), String::new(), "0 0 0 1 0".to_string()];
    for i in 0..3 {
        let span = light[i] - dark[i];
        rows[i] = format!("{} {} {} 0 {}", fmt_num(span * 0.2126, 5), fmt_num(span * 0.7152, 5), fmt_num(span * 0.0722, 5), fmt_num(dark[i], 5));
    }
    Ok(rows.join(" "))
}

/// `feColorMatrix` values pushing luminance away from 0.5 by `contrast`.
pub fn contrast_matrix(contrast: f64) -> String {
    let row = format!("{} {} {} 0 {}", fmt_num(contrast * 0.2126, 5), fmt_num(contrast * 0.7152, 5), fmt_num(contrast * 0.0722, 5), fmt_num(0.5 - contrast / 2.0, 5));
    format!("{row} {row} {row} 0 0 0 1 0")
}

/// Wraps content in a duotone filter mapping luminance between `near`
/// (default `tile`) and `palette.glyph`.
pub fn mono_wrap(content: &str, palette: &Palette, contrast: f64, near: &str) -> Result<String> {
    let near_color = match near {
        "" | "tile" => &palette.tile,
        "back" => &palette.back,
        "glyph" => &palette.glyph,
        _ => &palette.tile,
    };
    let matrix = mono_matrix(near_color, &palette.glyph)?;
    let size = fmt_num(CANVAS, 4);
    let stretch = if contrast != 1.0 { format!("<feColorMatrix type=\"matrix\" values=\"{}\"/>", contrast_matrix(contrast)) } else { String::new() };
    Ok(format!(
        "<filter id=\"{MONO_ID}\" filterUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{size}\" height=\"{size}\" \
         color-interpolation-filters=\"sRGB\">{stretch}<feColorMatrix type=\"matrix\" \
         values=\"{matrix}\"/></filter><g filter=\"url(#{MONO_ID})\">{content}</g>"
    ))
}

/// Wraps content in a solid glyph filter painted in `color_hex` using
/// `alpha_row` (defaults to [`SOLID_ALPHA`]).
pub fn glyph_wrap(content: &str, color_hex: &str, alpha_row: Option<[f64; 5]>) -> Result<String> {
    let rgb = parse_hex(color_hex)?;
    let row = alpha_row.unwrap_or(SOLID_ALPHA);
    let size = fmt_num(CANVAS, 4);
    let rgb_str = format!(
        "0 0 0 0 {} 0 0 0 0 {} 0 0 0 0 {}",
        fmt_num(rgb[0] as f64 / 255.0, 5),
        fmt_num(rgb[1] as f64 / 255.0, 5),
        fmt_num(rgb[2] as f64 / 255.0, 5)
    );
    let alpha_str = format!("{} {} {} {} {}", fmt_num(row[0], 5), fmt_num(row[1], 5), fmt_num(row[2], 5), fmt_num(row[3], 5), fmt_num(row[4], 5));
    let edge = if row != SOLID_ALPHA { "<feComposite in2=\"SourceGraphic\" operator=\"in\"/>" } else { "" };
    Ok(format!(
        "<filter id=\"{GLYPH_ID}\" filterUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{size}\" height=\"{size}\" \
         color-interpolation-filters=\"sRGB\"><feColorMatrix type=\"matrix\" values=\"{rgb_str} {alpha_str}\"/>{edge}</filter>\
         <g filter=\"url(#{GLYPH_ID})\">{content}</g>"
    ))
}

/// `color`, or the nearest tone achieving at least `ratio` (default
/// [`TINT_CONTRAST`]) against every background colour.
pub fn contrasting(color: &str, backgrounds: &[String], ratio: Option<f64>) -> Result<String> {
    let target = ratio.unwrap_or(TINT_CONTRAST);
    if backgrounds.is_empty() {
        return Ok(color.to_string());
    }
    let key = format!("{color}|{}|{target}", backgrounds.join(","));
    if let Some(hit) = lock(contrast_cache()).get(&key) {
        return Ok(hit.clone());
    }
    let mut under = Vec::with_capacity(backgrounds.len());
    let mut sum_l = 0.0;
    for bg in backgrounds {
        under.push(rgb01(bg)?);
        sum_l += lch_of(bg).map(|v| v[0]).unwrap_or(0.0);
    }
    let clear_contrast = |candidate: &str| -> Result<f64> {
        let c01 = rgb01(candidate)?;
        let mut min = f64::INFINITY;
        for u in &under {
            min = min.min(contrast_ratio(c01, *u));
        }
        Ok(min)
    };
    let result = if clear_contrast(color)? >= target {
        color.to_string()
    } else {
        let lightness = lch_of(color).map(|v| v[0]).unwrap_or(0.0);
        let above = lightness >= sum_l / backgrounds.len() as f64;
        let passes = [(above, color.to_string()), (!above, backgrounds[0].clone())];
        let mut found = None;
        for (up, source) in passes {
            for step in 1..=200 {
                let delta = if up { step as f64 / 2.0 } else { -(step as f64) / 2.0 };
                let target_light = (lightness + delta).clamp(0.0, 100.0);
                let candidate = toned(&source, target_light)?;
                if clear_contrast(&candidate)? >= target {
                    found = Some(candidate);
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        found.unwrap_or_else(|| {
            let black = clear_contrast("#000000").unwrap_or(0.0);
            let white = clear_contrast("#ffffff").unwrap_or(0.0);
            if white > black { "#ffffff".to_string() } else { "#000000".to_string() }
        })
    };
    let mut cache = lock(contrast_cache());
    if cache.len() >= MAX_CONTRAST_CACHE {
        cache.clear();
    }
    cache.insert(key, result.clone());
    Ok(result)
}

/// `color` or its nearest tone achieving [`TINT_CONTRAST`] against every
/// background, preferring the side opposite `glyph` and falling back to
/// `glyph` itself.
pub fn clear_end(color: &str, glyph: &str, backgrounds: &[String]) -> Result<String> {
    if backgrounds.is_empty() {
        return Ok(color.to_string());
    }
    let mut under = Vec::with_capacity(backgrounds.len());
    let mut sum_l = 0.0;
    for bg in backgrounds {
        under.push(rgb01(bg)?);
        sum_l += lch_of(bg).map(|v| v[0]).unwrap_or(0.0);
    }
    let is_clear = |candidate: &str| -> Result<bool> {
        let c01 = rgb01(candidate)?;
        Ok(under.iter().all(|u| contrast_ratio(c01, *u) >= TINT_CONTRAST))
    };
    if is_clear(color)? {
        return Ok(color.to_string());
    }
    let lightness = lch_of(color)?[0];
    let glyph_l = lch_of(glyph).map(|v| v[0]).unwrap_or(0.0);
    let signs = if glyph_l >= sum_l / backgrounds.len() as f64 { [-1.0, 1.0] } else { [1.0, -1.0] };
    for sign in signs {
        for step in 1..=200 {
            let target = lightness + sign * step as f64 / 2.0;
            if !(0.0..=100.0).contains(&target) {
                break;
            }
            let candidate = toned(color, target)?;
            if is_clear(&candidate)? {
                return Ok(candidate);
            }
        }
    }
    Ok(glyph.to_string())
}

/// A (luminance, glyph-colour share) control point on a tint ramp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TintPoint {
    pub luma: f64,
    pub share: f64,
}

/// The piecewise luminance-to-colour mix curve from `near` toward `glyph`
/// across `levels`.
///
/// Full-bleed art (`bleed`) keeps its own tone order on a straight ramp
/// instead of lifting its body to the glyph.
pub fn tint_curve(levels: [f64; 3], glyph: &str, near: &str, backgrounds: &[String], bleed: bool) -> Result<Vec<TintPoint>> {
    let (low, body, high) = (levels[0], levels[1], levels[2]);
    if high - low < TONE_SPREAD {
        return Ok(vec![TintPoint { luma: 0.0, share: 1.0 }]);
    }
    let mut tiles = Vec::with_capacity(backgrounds.len());
    for bg in backgrounds {
        tiles.push(rgb01(bg)?);
    }
    let g = rgb01(glyph)?;
    let n = rgb01(near)?;
    let mut rising = relative_luminance(g) > relative_luminance(n);
    if bleed {
        return Ok(if rising {
            vec![TintPoint { luma: low, share: 0.0 }, TintPoint { luma: high, share: 1.0 }]
        } else {
            vec![TintPoint { luma: low, share: 1.0 }, TintPoint { luma: high, share: 0.0 }]
        });
    }
    let share = (body - low) / (high - low);
    let mut at_body = if rising { share } else { 1.0 - share };
    if at_body < 0.5 {
        rising = !rising;
        at_body = if rising { share } else { 1.0 - share };
    }
    let mixed = |u: f64| [n[0] + (g[0] - n[0]) * u, n[1] + (g[1] - n[1]) * u, n[2] + (g[2] - n[2]) * u];
    let mut need = 1.0;
    for step in (0..=100).rev() {
        let u = step as f64 / 100.0;
        let m = mixed(u);
        let min_cr = tiles.iter().map(|t| contrast_ratio(m, *t)).fold(f64::INFINITY, f64::min);
        if min_cr < TINT_CONTRAST {
            break;
        }
        need = u;
    }
    at_body = at_body.max(need.max(TINT_BODY));
    let ends = if rising { [0.0, 1.0] } else { [1.0, 0.0] };
    if (body - low).min(high - body) < 1e-3 {
        return Ok(vec![TintPoint { luma: low, share: ends[0] }, TintPoint { luma: high, share: ends[1] }]);
    }
    Ok(vec![TintPoint { luma: low, share: ends[0] }, TintPoint { luma: body, share: at_body }, TintPoint { luma: high, share: ends[1] }])
}

/// Wraps content in a two-step `feColorMatrix` filter mixing `near` toward
/// `glyph` along `points`.
pub fn tint_wrap(content: &str, glyph: &str, near: &str, points: &[TintPoint]) -> Result<String> {
    if points.is_empty() {
        return Err(DuxError::build("tint points cannot be empty"));
    }
    let g = rgb01(glyph)?;
    let n = rgb01(near)?;
    let size = fmt_num(CANVAS, 4);
    let segments = points.len() - 1;
    let mut rows: Vec<String> = Vec::with_capacity(4);
    let mut steps = [0.0f64; 3];
    for i in 0..segments {
        let (x0, x1) = (points[i].luma, points[i + 1].luma);
        let a = 1.0 / (x1 - x0);
        rows.push(format!("{} {} {} 0 {}", fmt_num(0.2126 * a, 5), fmt_num(0.7152 * a, 5), fmt_num(0.0722 * a, 5), fmt_num(-x0 * a, 5)));
        if i < 3 {
            steps[i] = points[i + 1].share - points[i].share;
        }
    }
    while rows.len() < 3 {
        rows.push("0 0 0 0 0".to_string());
    }
    rows.push("0 0 0 1 0".to_string());
    let mut mix = Vec::with_capacity(4);
    for i in 0..3 {
        let w = [fmt_num((g[i] - n[i]) * steps[0], 5), fmt_num((g[i] - n[i]) * steps[1], 5), fmt_num((g[i] - n[i]) * steps[2], 5)];
        let offset = fmt_num(n[i] + (g[i] - n[i]) * points[0].share, 5);
        mix.push(format!("{} {} {} 0 {}", w[0], w[1], w[2], offset));
    }
    mix.push("0 0 0 1 0".to_string());
    let measure = if segments > 0 { format!("<feColorMatrix type=\"matrix\" values=\"{}\"/>", rows.join(" ")) } else { String::new() };
    Ok(format!(
        "<filter id=\"{MONO_ID}\" filterUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{size}\" height=\"{size}\" \
         color-interpolation-filters=\"sRGB\">{measure}<feColorMatrix type=\"matrix\" values=\"{}\"/></filter>\
         <g filter=\"url(#{MONO_ID})\">{content}</g>",
        mix.join(" ")
    ))
}
