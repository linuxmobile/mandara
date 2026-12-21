//! The tile styles: glass, highlights, deep tiles, owning the artwork's tones,
//! folder and file-type colours.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

use serde_json::{Map, Value};

use crate::error::{DuxError, Result};

use super::constants::*;
use super::{
    Palette, Tile, contrast_ratio, contrasting, darker, darker_by, find_colors, find_stroke_colors, harmonize, lch, lch_of, mono_wrap, paint_tokens,
    parse_hex, replace_colors, rgb01, rgb_to_lab, split_masks, strip_masks, stroke_leads, tint_curve, tint_wrap, to_hex, toned,
};

const MAX_GLASS_CACHE: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct GlassKey {
    tint: String,
    glyph: String,
    strength: u64,
}

#[derive(Clone, Debug)]
struct GlassResult {
    alpha: f64,
    glyph: String,
}

fn lock<T>(cache: &'static Mutex<T>) -> MutexGuard<'static, T> {
    cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn glass_cache() -> &'static Mutex<HashMap<GlassKey, GlassResult>> {
    static CACHE: OnceLock<Mutex<HashMap<GlassKey, GlassResult>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Parsed per-app, shell and Dux tile overrides.
#[derive(Clone, Debug, Default)]
pub struct TilesConfig {
    pub apps: HashMap<String, Tile>,
    pub shell: Option<Tile>,
    pub dux: Option<Tile>,
}

/// How strongly finishes draw at `strength` relative to
/// [`FINISH_STRENGTH`].
pub fn finish_scale(strength: f64) -> f64 {
    strength / FINISH_STRENGTH
}

/// The glass top sheen opacity at `strength`, capped at
/// [`GLASS_SHEEN_CAP`].
pub fn glass_sheen(strength: f64) -> f64 {
    GLASS_SHEEN_CAP.min(GLASS_SHEEN_BASE * finish_scale(strength))
}

/// The minimum opacity of a glass tile at `strength`, rounded to 2 decimals.
pub fn glass_floor(strength: f64) -> f64 {
    let (clear_floor, middle, frosted) = (GLASS_FLOORS[0], GLASS_FLOORS[1], GLASS_FLOORS[2]);
    let scale = finish_scale(strength);
    if scale <= 1.0 {
        ((clear_floor + (middle - clear_floor) * scale) * 100.0).round_ties_even() / 100.0
    } else {
        ((middle + (frosted - middle) * (scale - 1.0).min(1.0)) * 100.0).round_ties_even() / 100.0
    }
}

/// Validates and normalizes one tile specification map, with defaults from
/// `palette`.
pub fn parse_tile(spec: &Map<String, Value>, where_: &str, palette: &Palette) -> Result<Tile> {
    let Some(raw_tile) = spec.get("tile") else {
        return Err(DuxError::build(format!("{where_} needs a tile color")));
    };
    let Some(tile_str) = raw_tile.as_str() else {
        return Err(DuxError::build(format!("{where_}.tile is not a #rgb or #rrggbb color: {raw_tile}")));
    };
    let mut out = Tile { tile: super::normalize_color(tile_str, &format!("{where_}.tile"))?, ..Default::default() };

    out.glyph = match spec.get("glyph") {
        Some(raw) => {
            let Some(glyph) = raw.as_str() else {
                return Err(DuxError::build(format!("{where_}.glyph is not a #rgb or #rrggbb color: {raw}")));
            };
            super::normalize_color(glyph, &format!("{where_}.glyph"))?
        }
        None => super::normalize_color(&palette.glyph, &format!("{where_}.glyph"))?,
    };

    out.back = match spec.get("back") {
        Some(raw) => {
            let Some(back) = raw.as_str() else {
                return Err(DuxError::build(format!("{where_}.back is not a #rgb or #rrggbb color: {raw}")));
            };
            super::normalize_color(back, &format!("{where_}.back"))?
        }
        None => darker(&out.tile)?,
    };

    for key in ["ring", "bare"] {
        if let Some(raw) = spec.get(key) {
            let Some(text) = raw.as_str() else {
                return Err(DuxError::build(format!("{where_}.{key} is not a #rgb or #rrggbb color: {raw}")));
            };
            let normalized = super::normalize_color(text, &format!("{where_}.{key}"))?;
            if key == "ring" {
                out.ring = normalized;
            } else {
                out.bare = normalized;
            }
        }
    }

    if let Some(raw_reach) = spec.get("reach") {
        let Some(reach) = positive_finite_float(raw_reach) else {
            return Err(DuxError::build(format!("{where_}.reach must be a number above 0: {raw_reach}")));
        };
        out.reach = reach;
    }

    if let Some(Value::String(cutout)) = spec.get("cutout") {
        out.cutout.clone_from(cutout);
    }
    Ok(out)
}

fn positive_finite_float(value: &Value) -> Option<f64> {
    let f = value.as_f64()?;
    if !f.is_finite() || f <= 0.0 { None } else { Some(f) }
}

/// The glass style's default tile, glyph, back and bare colours from
/// `palette`.
pub fn glass_colors(palette: &Palette) -> Result<Tile> {
    let tile_lch = lch_of(&palette.tile)?;
    let glyph_lch = lch_of(&palette.glyph)?;
    let tones = if glyph_lch[0] >= tile_lch[0] { [GLASS_TONES[1], GLASS_TONES[0]] } else { GLASS_TONES };
    let tint = lch(tones[0], tile_lch[1].min(GLASS_CHROMA[0]), tile_lch[2]);
    let glyph = lch(tones[1], tile_lch[1].min(GLASS_CHROMA[1]), tile_lch[2]);
    let back = darker(&tint)?;
    Ok(Tile { tile: tint, glyph: glyph.clone(), back, bare: glyph, ..Default::default() })
}

/// The minimum opacity and readable glyph colour for a glass tile of `tint`
/// at `strength`.
pub fn glass_alpha(tint: &str, glyph: &str, strength: Option<f64>) -> Result<(f64, String)> {
    let s = strength.unwrap_or(FINISH_STRENGTH);
    let key = GlassKey { tint: tint.to_string(), glyph: glyph.to_string(), strength: s.to_bits() };
    if let Some(hit) = lock(glass_cache()).get(&key) {
        return Ok((hit.alpha, hit.glyph.clone()));
    }
    let color01 = rgb01(tint)?;
    let glyph01 = rgb01(glyph)?;
    let sheen = glass_sheen(s) * (1.0 - (1.0 - GLYPH_SIZE) / 2.0 / GLASS_SHEEN_FADE).max(0.0);
    let unders = |alpha: f64| -> [[u8; 3]; 4] {
        let mut out = [[0u8; 3]; 4];
        let mut idx = 0;
        for backdrop in [0.0, 1.0] {
            for lit in [0.0, sheen] {
                let mut rgb = [0u8; 3];
                for (i, c) in color01.iter().enumerate() {
                    let v = (255.0 * (lit + (1.0 - lit) * (alpha * c + (1.0 - alpha) * backdrop))).round_ties_even();
                    rgb[i] = v.clamp(0.0, 255.0) as u8;
                }
                out[idx] = rgb;
                idx += 1;
            }
        }
        out
    };
    let low = glass_floor(s);
    let high = GLASS_OPACITY[1].max(low);
    let steps = ((high - low) * 100.0).round_ties_even() as usize;
    let mut result = None;
    for step in 0..=steps {
        let alpha = ((low + step as f64 / 100.0) * 100.0).round_ties_even() / 100.0;
        let min_cr = unders(alpha)
            .iter()
            .map(|under| rgb01(&to_hex(*under)).map(|u| contrast_ratio(glyph01, u)).unwrap_or(0.0))
            .fold(f64::INFINITY, f64::min);
        if min_cr >= GLASS_CONTRAST {
            result = Some(GlassResult { alpha, glyph: glyph.to_string() });
            break;
        }
    }
    let result = match result {
        Some(result) => result,
        None => {
            let under_high = unders(high);
            let backgrounds: Vec<String> = under_high.iter().map(|u| to_hex(*u)).collect();
            GlassResult { alpha: high, glyph: contrasting(glyph, &backgrounds, Some(GLASS_CONTRAST))? }
        }
    };
    let mut cache = lock(glass_cache());
    if cache.len() >= MAX_GLASS_CACHE {
        cache.clear();
    }
    let out = (result.alpha, result.glyph.clone());
    cache.insert(key, result);
    Ok(out)
}

/// Converts `tile` into a glass tile at `strength` (default
/// [`FINISH_STRENGTH`]).
pub fn glass(tile: &Tile, strength: Option<f64>) -> Result<Tile> {
    let s = strength.unwrap_or(FINISH_STRENGTH);
    let (alpha, glyph) = glass_alpha(&tile.tile, &tile.glyph, Some(s))?;
    let glyph_lch = lch_of(&glyph)?;
    let tile_lch = lch_of(&tile.tile)?;
    let gap = if glyph_lch[0] > tile_lch[0] { -GLASS_BACK_GAP } else { GLASS_BACK_GAP };
    let back = toned(&glyph, (glyph_lch[0] + gap).clamp(0.0, 100.0))?;
    Ok(Tile { glyph, back, glass: alpha, has_glass: true, ..tile.clone() })
}

/// Converts every tile in `tiles` (plus the default shell tile from
/// `palette` when missing) into glass tiles.
pub fn glass_tiles(tiles: &TilesConfig, palette: &Palette, strength: Option<f64>) -> Result<TilesConfig> {
    let s = strength.unwrap_or(FINISH_STRENGTH);
    let shell_tile = match &tiles.shell {
        Some(shell) => shell.clone(),
        None => glass_colors(palette)?,
    };
    let mut apps = HashMap::with_capacity(tiles.apps.len());
    for (name, tile) in &tiles.apps {
        apps.insert(name.clone(), glass(tile, Some(s))?);
    }
    let shell = glass(&shell_tile, Some(s))?;
    let dux = match &tiles.dux {
        Some(dux) => Some(glass(dux, Some(s))?),
        None => None,
    };
    Ok(TilesConfig { apps, shell: Some(shell), dux })
}

/// `(top white opacity, bottom black opacity)` for the tile highlight at
/// `strength`.
pub fn highlight_alpha(tile: &str, strength: Option<f64>) -> Result<(f64, f64)> {
    let s = strength.unwrap_or(FINISH_STRENGTH);
    let rgb = parse_hex(tile)?;
    let light = rgb_to_lab(rgb)[0] > HIGHLIGHT_LIGHT_TILE;
    let scale = finish_scale(s);
    let top = if light { HIGHLIGHT_TOP[1] } else { HIGHLIGHT_TOP[0] };
    let top_alpha = (HIGHLIGHT_CAP[0].min(top * scale) * 1000.0).round_ties_even() / 1000.0;
    let bottom_alpha = (HIGHLIGHT_CAP[1].min(HIGHLIGHT_SHADE * scale) * 1000.0).round_ties_even() / 1000.0;
    Ok((top_alpha, bottom_alpha))
}

/// Moves a light tile above [`OWN_LIGHT_TILE`] down to [`OWN_DEEP_TONES`],
/// keeping any ring.
pub fn deep_tile(tile: &Tile) -> Result<Tile> {
    let rgb = parse_hex(&tile.tile)?;
    if rgb_to_lab(rgb)[0] <= OWN_LIGHT_TILE {
        return Ok(tile.clone());
    }
    let (chroma, hue) = if !tile.ring.is_empty() {
        let ring = lch_of(&tile.ring)?;
        (ring[1], ring[2])
    } else {
        let tile_lch = lch_of(&tile.tile)?;
        (tile_lch[1] * OWN_DEEP_CHROMA, tile_lch[2])
    };
    let front = lch(OWN_DEEP_TONES[0], chroma, hue);
    let back = darker(&front)?;
    let glyph = toned(&front, OWN_DEEP_TONES[1])?;
    Ok(Tile { tile: front, back, glyph, ..tile.clone() })
}

/// Shifts the tile at least [`OWN_EDGE_GAP`] L* away from the darkest
/// non-mask stroke in `content`.
pub fn clear_edge(tile: &Tile, content: &str) -> Result<Tile> {
    let art = strip_masks(content);
    let strokes = find_stroke_colors(&art);
    if strokes.is_empty() {
        return Ok(tile.clone());
    }
    let rim = strokes.iter().filter_map(|c| parse_hex(c).ok()).map(|rgb| rgb_to_lab(rgb)[0]).fold(f64::INFINITY, f64::min);
    let front = rgb_to_lab(parse_hex(&tile.tile)?)[0];
    if (front - rim).abs() >= OWN_EDGE_GAP {
        return Ok(tile.clone());
    }
    let mut target = rim - OWN_EDGE_GAP;
    if target < OWN_EDGE_FLOOR {
        target = OWN_TONE_RANGE[1].min(rim + OWN_EDGE_GAP);
    }
    let deep = toned(&tile.tile, target)?;
    let back = darker(&deep)?;
    Ok(Tile { tile: deep, back, ..tile.clone() })
}

/// The darkest stroke (or colour) and the lightest colour of the art.
fn art_tones(content: &str) -> Option<(f64, f64)> {
    let art = strip_masks(content);
    let colors = find_colors(&art);
    if colors.is_empty() {
        return None;
    }
    let mut min_tone = f64::INFINITY;
    let mut max_tone = f64::NEG_INFINITY;
    for c in &colors {
        let lightness = parse_hex(c).map(rgb_to_lab).unwrap_or([0.0; 3])[0];
        min_tone = min_tone.min(lightness);
        max_tone = max_tone.max(lightness);
    }
    let strokes = find_stroke_colors(&art);
    if strokes.is_empty() {
        Some((min_tone, max_tone))
    } else {
        let min_stroke = strokes.iter().filter_map(|c| parse_hex(c).ok()).map(|rgb| rgb_to_lab(rgb)[0]).fold(f64::INFINITY, f64::min);
        Some((min_stroke, max_tone))
    }
}

fn own_theme_tones(front: f64, lightest: Option<f64>) -> [f64; 5] {
    let light_tile = front >= OWN_THEME_LIGHT_TILE;
    let mut has_lightest = lightest.is_some();
    let l_val = lightest.unwrap_or(0.0);
    if has_lightest && !light_tile && l_val < 75.0 {
        has_lightest = false;
    }
    if has_lightest && l_val < 60.0 {
        let body_hi = l_val.max(8.0);
        let body_lo = (l_val - 8.0).max(4.0);
        let rim = (body_lo - 4.0).max(4.0);
        let detail = (front + 18.0).clamp(86.0, 96.0);
        let accent = (detail + 6.0).min(98.0);
        return [body_hi, body_lo, rim, detail, accent];
    }
    let mut body_hi = OWN_BODY_TONES[0];
    let mut body_lo = OWN_BODY_TONES[1];
    if has_lightest {
        body_hi = OWN_BODY_TONES[0].min(l_val);
        body_lo = (body_hi - 8.5).max(50.0);
    }
    let mut rim;
    let mut detail;
    let mut accent;
    if light_tile {
        rim = (front - 45.0).clamp(8.0, 24.0);
        detail = (front - 32.0).clamp(22.0, 38.0);
        accent = (rim - 4.0).max(8.0);
    } else {
        rim = (front - 22.0).max(8.0);
        detail = 48.0;
        accent = (rim + 2.0).max(10.0);
    }
    if has_lightest {
        let mut rim_cap = front - 22.0;
        let mut detail_cap = 48.0;
        if light_tile {
            rim_cap = front - 45.0;
            detail_cap = 38.0;
        }
        rim = (body_lo - 45.0).min(rim_cap).clamp(8.0, 24.0);
        detail = (body_lo - 40.0).max(20.0).min(detail_cap);
        accent = if light_tile { (rim - 4.0).max(8.0) } else { (rim + 2.0).max(8.0) };
    }
    [body_hi, body_lo, rim, detail, accent]
}

fn own_role(orig_l: f64, stroked: bool) -> usize {
    if stroked {
        return 2;
    }
    if orig_l >= 90.0 {
        0
    } else if orig_l >= 72.0 {
        1
    } else if orig_l >= 52.0 {
        3
    } else {
        4
    }
}

/// The source L* → target L* mapping that keeps own art crisp on the tile.
pub fn own_tone_map(content: &str, tile: &str, lightest: Option<f64>, stroke: bool) -> Result<Box<dyn Fn(f64) -> f64>> {
    let rgb = parse_hex(tile)?;
    if art_tones(content).is_none() {
        return Ok(Box::new(|tone| tone));
    }
    let tones = own_theme_tones(rgb_to_lab(rgb)[0], lightest);
    Ok(Box::new(move |orig_l| tones[own_role(orig_l, stroke)]))
}

/// Repaints own art in `tint`'s hue with high-contrast body, rim and detail
/// tones for `tile`.
pub fn retone_for_tile(content: &str, tint: &str, tile: &str, lightest: Option<f64>) -> Result<String> {
    let tile_rgb = parse_hex(tile)?;
    let tint_lch = lch_of(tint)?;
    if art_tones(content).is_none() {
        return Ok(content.to_string());
    }
    let front = rgb_to_lab(tile_rgb)[0];
    let (chroma, hue) = (tint_lch[1], tint_lch[2]);
    let tones = own_theme_tones(front, lightest);
    let chromas = [
        (chroma * OWN_BODY_CHROMA[0]).min(OWN_BODY_CHROMA[1]),
        (chroma * OWN_BODY_CHROMA[2]).min(OWN_BODY_CHROMA[3]),
        chroma.min(OWN_THEME_CHROMA[0]),
        chroma.min(OWN_THEME_CHROMA[1]),
        chroma.min(OWN_THEME_CHROMA[2]),
    ];
    let mut parts = split_masks(content);
    for i in (0..parts.len()).step_by(2) {
        let part = parts[i].clone();
        parts[i] = replace_colors(&part, |matched, start| {
            let lead_start = start.saturating_sub(12);
            let stroked = stroke_leads(&part[lead_start..start]);
            let role = own_role(parse_hex(matched).map(rgb_to_lab).unwrap_or([0.0; 3])[0], stroked);
            lch(tones[role], chromas[role], hue)
        });
    }
    Ok(parts.concat())
}

/// Repaints own art in `tint`'s hue for use without a tile: a light body
/// inside a deep rim and deep details, readable on light and dark panels.
pub fn retone_bare(content: &str, tint: &str) -> Result<String> {
    let reference = toned(tint, OWN_BARE_FRONT)?;
    retone_for_tile(content, tint, &reference, None)
}

/// Wraps framed and bare vendor content in tinted SVG filters that
/// guarantee contrast.
///
/// `bleed` marks art opaque to its edges, which keeps its tone order (see
/// [`tint_curve`]).
#[allow(clippy::too_many_arguments)]
pub fn tint_vendor(
    content: &str,
    bare: &str,
    levels: Option<[f64; 3]>,
    bleed: bool,
    tiled: &Tile,
    palette: &Palette,
    contrast: f64,
    gradient: bool,
    tones: Option<[f64; 2]>,
) -> Result<(String, String)> {
    let t = tones.unwrap_or(GRADIENT_TONES);
    let tile = &tiled.tile;
    let mut backgrounds = vec![tile.clone()];
    if gradient {
        backgrounds.push(darker_by(tile, -t[0])?);
        backgrounds.push(darker_by(tile, t[1])?);
    }
    let glyph = contrasting(&tiled.glyph, &backgrounds, None)?;
    let back = tiled.back.clone();
    let under = palette.glyph.clone();
    let off = contrasting(&palette.tile, std::slice::from_ref(&under), None)?;
    let Some(levels) = levels else {
        let cleared_back = super::clear_end(&back, &glyph, &backgrounds)?;
        let framed = mono_wrap(content, &Palette { tile: tile.clone(), glyph: glyph.clone(), back: cleared_back }, contrast, "back")?;
        let cleared_under = super::clear_end(&under, &off, std::slice::from_ref(&under))?;
        let bare_out = mono_wrap(bare, &Palette { tile: off, glyph: cleared_under, ..Default::default() }, contrast, "tile")?;
        return Ok((framed, bare_out));
    };
    let framed_curve = tint_curve(levels, &glyph, &back, &backgrounds, bleed)?;
    let framed = tint_wrap(content, &glyph, &back, &framed_curve)?;
    let bare_curve = tint_curve(levels, &off, &under, std::slice::from_ref(&under), bleed)?;
    let bare_out = tint_wrap(bare, &off, &under, &bare_curve)?;
    Ok((framed, bare_out))
}

/// The `folder-<color>` suffix for an own folder name, if it is one.
pub fn folder_suffix(name: &str) -> Option<String> {
    if name == "folder" {
        return Some(String::new());
    }
    if name == "user-desktop" {
        return Some("-desktop".to_string());
    }
    name.strip_prefix("folder-").map(|_| name["folder".len()..].to_string())
}

/// The standard-style palette for a folder colour spec.
pub fn folder_palette(palette: &Palette, spec: &FolderSpec) -> Result<Palette> {
    let (tile_l, glyph_l) = match spec.standard_tones {
        Some([tile_l, glyph_l]) => (tile_l, glyph_l),
        None => (rgb_to_lab(parse_hex(&palette.tile)?)[0], rgb_to_lab(parse_hex(&palette.glyph)?)[0]),
    };
    let tile_c = FOLDER_COLOR_CHROMA[0] * spec.chroma_scale;
    let glyph_c = FOLDER_COLOR_CHROMA[1] * spec.chroma_scale;
    let tile = lch(tile_l, tile_c, spec.hue);
    let back = darker(&tile)?;
    Ok(Palette { tile, glyph: lch(glyph_l, glyph_c, spec.hue), back })
}

/// The [`FILE_CATEGORIES`] key for an own mimetype icon name, `text` by
/// default.
pub fn file_category(name: &str) -> &'static str {
    FILE_CATEGORIES
        .iter()
        .find(|(_, cat)| cat.icons.contains(&name))
        .map_or("text", |(key, _)| *key)
}

/// role → hex colour for a color-style icon or folder.
///
/// `table` defaults to [`COLOR_TONES`].
pub fn color_tones_for(
    context: &str,
    name: &str,
    palette: &Palette,
    table: Option<&[(&'static str, [f64; 2])]>,
    tint: Option<&FolderSpec>,
) -> Result<HashMap<&'static str, String>> {
    let table = table.unwrap_or(COLOR_TONES);
    let mut out = HashMap::with_capacity(table.len());
    if let Some(tint) = tint {
        let (low, high) = (FOLDER_COLOR_RANGE[0], FOLDER_COLOR_RANGE[1]);
        for (role, lc) in table {
            let l = (lc[0] + tint.lightness_shift).clamp(low, high);
            out.insert(*role, lch(l, lc[1] * tint.chroma_scale, tint.hue));
        }
        return Ok(out);
    }
    let tile_lch = lch_of(&palette.tile)?;
    let (chroma, mut hue) = (tile_lch[1], tile_lch[2]);
    let mut scale = chroma.min(COLOR_THEME_CHROMA) / COLOR_THEME_CHROMA;
    if context == "mimetypes" {
        let cat = file_category(name);
        if let Some(spec) = file_category_spec(cat) {
            if spec.has_hue {
                scale = spec.chroma;
                if chroma < COLOR_HUELESS {
                    hue = spec.hue;
                } else {
                    hue = harmonize(spec.hue, hue);
                }
            } else {
                scale *= spec.chroma;
            }
        }
    }
    for (role, lc) in table {
        out.insert(*role, lch(lc[0], lc[1] * scale, hue));
    }
    Ok(out)
}

/// Fills `@tile` / `@glyph` / `@back` in `text` from `palette`.
pub fn paint(text: &str, palette: &Palette) -> String {
    paint_tokens(text, &palette.map())
}
