//! The theme's own SVG templates: tile shapes painted in the palette with an
//! optional gradient, edge ring, highlight rim, glass sheen and drop shadow.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use crate::assets::Assets;
use crate::color::{self, Tile};
use crate::error::{DuxError, Result};

mod coloricon;
mod constants;

pub use coloricon::*;
pub use constants::*;

fn lock<T>(cache: &Mutex<T>) -> MutexGuard<'_, T> {
    cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn word_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// The byte range of the root `<svg …>` element, if any.
fn svg_head(text: &str) -> Option<std::ops::Range<usize>> {
    let mut from = 0;
    while let Some(idx) = text[from..].find("<svg") {
        let start = from + idx;
        let after = start + 4;
        if text[after..].chars().next().is_none_or(|c| !word_char(c))
            && let Some(gt) = text[after..].find('>')
        {
            return Some(start..after + gt + 1);
        }
        from = start + 4;
    }
    None
}

/// The `viewBox` attribute value of an `<svg …>` head.
fn view_box_attr(head: &str) -> Option<String> {
    let start = head.find("viewBox=\"")? + "viewBox=\"".len();
    let end = start + head[start..].find('"')?;
    Some(head[start..end].to_string())
}

fn name_matches(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else { return false };
    let head_ok = first.is_ascii_alphanumeric() || first == '_' || first == '+';
    head_ok && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+' | '@' | '-'))
}

fn has_reserved_id(text: &str) -> bool {
    let mut from = 0;
    while let Some(idx) = text[from..].find("id=\"") {
        let at = from + idx;
        let boundary = at == 0 || text[..at].chars().next_back().is_none_or(|c| !word_char(c));
        let rest = &text[at + 4..];
        if boundary && (rest.starts_with("c-") || rest.starts_with("dx-")) {
            return true;
        }
        from = at + 4;
    }
    false
}

/// Self-closing elements whose attributes contain ` fill="@tile"`.
pub fn tile_shapes(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(idx) = text[i..].find('<') {
        let start = i + idx;
        let Some(first) = text[start + 1..].chars().next() else { break };
        if !first.is_ascii_alphabetic() {
            i = start + 1;
            continue;
        }
        let Some(gt) = text[start..].find('>') else { break };
        let end = start + gt + 1;
        let tag = &text[start..end];
        let inside = &tag[1..tag.len() - 1];
        if !inside.contains('<') && inside.ends_with('/') && has_tile_fill(tag) {
            out.push(tag);
        }
        i = end;
    }
    out
}

fn has_tile_fill(tag: &str) -> bool {
    const NEEDLE: &str = "fill=\"@tile\"";
    let mut from = 0;
    while let Some(idx) = tag[from..].find(NEEDLE) {
        let at = from + idx;
        if at > 0 && tag[..at].chars().next_back().is_some_and(char::is_whitespace) {
            return true;
        }
        from = at + 1;
    }
    false
}

/// The sorted template shape names under `src/templates`.
pub fn shapes(assets: &Assets) -> Vec<String> {
    assets.read_dir("src/templates").into_iter().filter_map(|name| name.strip_suffix(".svg").map(str::to_string)).collect()
}

/// Reads and validates a template SVG under `src/templates/<name>.svg`,
/// keeping its tokens intact. Returns its path and text.
pub fn read_template(assets: &Assets, name: &str) -> Result<(String, String)> {
    if !name_matches(name) {
        return Err(DuxError::build(format!("bad shape name: {name:?}")));
    }
    let rel = format!("src/templates/{name}.svg");
    let Some(text) = assets.read_text(&rel) else {
        let available = shapes(assets);
        let available_text = if available.is_empty() { "none".to_string() } else { available.join(", ") };
        return Err(DuxError::build(format!("no shape '{name}'; there is {available_text}")));
    };
    if text.matches("@content").count() != 1 {
        return Err(DuxError::build(format!("{rel} must contain @content exactly once")));
    }
    let Some(head) = svg_head(&text) else {
        return Err(DuxError::build(format!("{rel}: the root <svg> must declare xmlns:xlink")));
    };
    let head = &text[head];
    if !head.contains("xmlns:xlink=") {
        return Err(DuxError::build(format!("{rel}: the root <svg> must declare xmlns:xlink")));
    }
    let canvas_error = || DuxError::build(format!("{rel}: the template canvas must be viewBox=\"0 0 64 64\""));
    let Some(view_box) = view_box_attr(head) else { return Err(canvas_error()) };
    let Some(view_box) = color::parse_view_box(&view_box) else { return Err(canvas_error()) };
    if view_box != [0.0, 0.0, color::CANVAS, color::CANVAS] {
        return Err(canvas_error());
    }
    if has_reserved_id(&text) {
        return Err(DuxError::build(format!("{rel}: ids starting with c- or dx- are reserved for content")));
    }
    Ok((rel, text))
}

/// Renders a template from [`read_template`] in `palette`'s colours, with an
/// optional tile gradient.
pub fn paint_template(path: &str, text: &str, palette: &HashMap<String, String>, gradient: bool, tones: Option<[f64; 2]>) -> Result<String> {
    let tones = tones.unwrap_or(GRADIENT_TONES);
    let mut palette = palette.clone();
    let mut text = text.to_string();
    if gradient {
        let Some(head) = svg_head(&text) else {
            return Err(DuxError::build(format!("{path}: missing <svg> root element")));
        };
        let tile = palette.get("tile").cloned().unwrap_or_default();
        let top = color::darker_by(&tile, -tones[0])?;
        let bottom = color::darker_by(&tile, tones[1])?;
        let gradient = format!(
            "<linearGradient id=\"{}\" gradientUnits=\"userSpaceOnUse\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"{}\"><stop offset=\"0\" stop-color=\"{top}\"/><stop offset=\"1\" stop-color=\"{bottom}\"/></linearGradient>",
            color::FILL_ID,
            color::fmt_num(color::CANVAS, 4)
        );
        text.insert_str(head.end, &gradient);
        palette.insert("tile".to_string(), format!("url(#{})", color::FILL_ID));
    }
    let painted = color::paint_tokens_with(text.trim(), |token| palette.get(token).cloned());
    let stray: Vec<String> = color::find_stray_tokens(&painted)
        .into_iter()
        .filter(|token| token != "@content")
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if !stray.is_empty() {
        return Err(DuxError::build(format!("{path}: unresolved tokens: {}", stray.join(", "))));
    }
    Ok(format!("{painted}\n"))
}

/// Reads, validates and paints template `name` in one step.
pub fn load_template(assets: &Assets, name: &str, palette: &HashMap<String, String>, gradient: bool) -> Result<String> {
    let (path, text) = read_template(assets, name)?;
    paint_template(&path, &text, palette, gradient, None)
}

/// A [`RING_WIDTH`] line in `ring_color` masked inside the template's tile
/// shape.
pub fn ring_markup(path: &str, text: &str, ring_color: &str) -> Result<String> {
    edge_markup(path, text, ring_color, None, false)
}

/// An optional inner ring and/or highlight rim masked to the template's tile
/// shape.
///
/// Uses `<mask>` rather than `clip-path` because QtSvg ignores `clip-path`.
pub fn edge_markup(path: &str, text: &str, ring: &str, highlight: Option<[f64; 2]>, light: bool) -> Result<String> {
    let shapes = tile_shapes(text);
    if shapes.is_empty() {
        return Err(DuxError::build(format!("{path}: a ring needs the tile drawn by self-closing elements with fill=\"@tile\"")));
    }
    let fill: String = shapes.iter().map(|s| s.replace("fill=\"@tile\"", "fill=\"#fff\"")).collect();
    let mut lines = String::new();
    if !ring.is_empty() {
        let stroke = format!("fill=\"none\" stroke=\"{ring}\" stroke-width=\"{}\"", color::fmt_num(2.0 * RING_WIDTH, 4));
        for shape in &shapes {
            lines.push_str(&shape.replace("fill=\"@tile\"", &stroke));
        }
    }
    if let Some(highlight) = highlight {
        let (top, bottom) = (highlight[0], highlight[1]);
        let mut middle = String::new();
        if !light {
            let fade = color::fmt_num(HIGHLIGHT_FADE, 4);
            middle = format!("<stop offset=\"{fade}\" stop-color=\"#fff\" stop-opacity=\"0\"/><stop offset=\"{fade}\" stop-color=\"#000\" stop-opacity=\"0\"/>");
        }
        let end_color = if light { "#fff" } else { "#000" };
        lines.push_str(&format!(
            "<linearGradient id=\"{}\" gradientUnits=\"userSpaceOnUse\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"{}\"><stop offset=\"0\" stop-color=\"#fff\" stop-opacity=\"{}\"/>{middle}<stop offset=\"1\" stop-color=\"{end_color}\" stop-opacity=\"{}\"/></linearGradient>",
            color::HIGHLIGHT_ID,
            color::fmt_num(color::CANVAS, 4),
            color::fmt_num(top, 4),
            color::fmt_num(bottom, 4)
        ));
        let stroke = format!("fill=\"none\" stroke=\"url(#{})\" stroke-width=\"{}\"", color::HIGHLIGHT_ID, color::fmt_num(2.0 * HIGHLIGHT_WIDTH, 4));
        for shape in &shapes {
            lines.push_str(&shape.replace("fill=\"@tile\"", &stroke));
        }
    }
    let size = color::fmt_num(color::CANVAS, 4);
    Ok(format!(
        "<mask id=\"{}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{size}\" height=\"{size}\">{fill}</mask><g mask=\"url(#{})\">{lines}</g>",
        color::SHAPE_ID,
        color::SHAPE_ID
    ))
}

/// `(before, open, close)` SVG markup for the 3D drop shadow finish: the
/// shadow layers, then the group the tile goes in.
pub fn shadow_markup(path: &str, text: &str, strength: f64, cut: bool) -> Result<(String, String, String)> {
    let shapes = tile_shapes(text);
    if shapes.is_empty() {
        return Err(DuxError::build(format!("{path}: a shadow needs the tile drawn by self-closing elements with fill=\"@tile\"")));
    }
    let scale = color::finish_scale(strength);
    let drop = (SHADOW_DROP[0] * scale).min(SHADOW_DROP[1]);
    let alpha = (SHADOW_ALPHA[0] * scale).min(SHADOW_ALPHA[1]);
    let layer_opacity = 1.0 - (1.0 - alpha).powf(1.0 / f64::from(SHADOW_LAYERS));
    let middle = color::CANVAS / 2.0;
    let top = middle - SHADOW_LIFT;
    let placed = |size: f64, y: f64| {
        format!(
            "translate({} {}) scale({}) translate({} {})",
            color::fmt_num(middle, 4),
            color::fmt_num(y, 4),
            color::fmt_num(size, 4),
            color::fmt_num(-middle, 4),
            color::fmt_num(-middle, 4)
        )
    };
    let black: String = shapes.iter().map(|s| s.replace("fill=\"@tile\"", "fill=\"#000\"")).collect();
    let mut layers = String::new();
    if layer_opacity > 0.0 {
        let opacity = color::fmt_num(layer_opacity, 4);
        for i in 0..SHADOW_LAYERS {
            layers.push_str(&format!("<g transform=\"{}\" opacity=\"{opacity}\">{black}</g>", placed(SHADOW_SCALE + f64::from(i + 1) * SHADOW_SPREAD, top + drop)));
        }
    }
    if cut && !layers.is_empty() {
        let size = color::fmt_num(color::CANVAS, 4);
        let hole = format!("<g transform=\"{}\">{black}</g>", placed(SHADOW_SCALE, top));
        layers = format!(
            "<mask id=\"{}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{size}\" height=\"{size}\"><rect width=\"{size}\" height=\"{size}\" fill=\"#fff\"/>{hole}</mask><g mask=\"url(#{})\">{layers}</g>",
            color::SHADOW_ID,
            color::SHADOW_ID
        );
    }
    Ok((layers, format!("<g transform=\"{}\">", placed(SHADOW_SCALE, top)), "</g>".to_string()))
}

/// A painted variation of one tile shape, cached by its visual parameters.
pub struct Templates {
    path: String,
    text: String,
    gradient: bool,
    highlight: bool,
    flat: bool,
    shadow: bool,
    strength: f64,
    inset: f64,
    painted: Mutex<HashMap<TemplateCacheKey, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct TemplateCacheKey {
    tile: String,
    glyph: String,
    back: String,
    ring: String,
    gradient: bool,
    has_glass: bool,
    glass: u64,
}

impl Templates {
    /// Loads and validates template `name` from `assets`.
    pub fn new(assets: &Assets, name: &str, gradient: bool) -> Result<Self> {
        let (path, text) = read_template(assets, name)?;
        Ok(Self { path, text, gradient, highlight: false, flat: false, shadow: false, strength: FINISH_STRENGTH, inset: inset_radius(name), painted: Mutex::new(HashMap::new()) })
    }

    pub fn with_highlight(mut self, on: bool) -> Self {
        self.highlight = on;
        self
    }

    /// Marks the template flat, disabling the 3D shadow and glass finishes.
    pub fn with_flat(mut self, on: bool) -> Self {
        self.flat = on;
        if on {
            self.shadow = false;
        }
        self
    }

    /// Enables the 3D drop shadow finish (ignored when flat).
    pub fn with_shadow(mut self, on: bool) -> Self {
        self.shadow = on && !self.flat;
        self
    }

    /// Sets the finish strength (`0..=100`, [`FINISH_STRENGTH`] by default).
    pub fn with_strength(mut self, strength: f64) -> Self {
        self.strength = strength;
        self
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn gradient(&self) -> bool {
        self.gradient
    }

    pub fn highlight(&self) -> bool {
        self.highlight
    }

    pub fn flat(&self) -> bool {
        self.flat
    }

    pub fn shadow(&self) -> bool {
        self.shadow
    }

    pub fn strength(&self) -> f64 {
        self.strength
    }

    /// The gradient tone pair scaled by the finish strength.
    pub fn tones(&self) -> [f64; 2] {
        let scale = color::finish_scale(self.strength);
        [GRADIENT_TONES[0] * scale, GRADIENT_TONES[1] * scale]
    }

    pub fn inset(&self) -> f64 {
        self.inset
    }

    /// The painted template SVG for `tile`, cached by effective visual
    /// parameters.
    pub fn get(&self, tile: &Tile) -> Result<String> {
        let ring = tile.ring.clone();
        let gradient = self.gradient && tile.reach == 0.0;
        let is_glass = tile.has_glass || tile.glass > 0.0;
        let key = TemplateCacheKey {
            tile: tile.tile.clone(),
            glyph: tile.glyph.clone(),
            back: tile.back.clone(),
            ring: ring.clone(),
            gradient,
            has_glass: is_glass,
            glass: tile.glass.to_bits(),
        };
        if let Some(hit) = lock(&self.painted).get(&key) {
            return Ok(hit.clone());
        }
        let mut painted = if is_glass {
            self.render_glass(tile, &ring)?
        } else {
            let mut text = self.text.clone();
            let shine = if self.highlight {
                let (top, bottom) = color::highlight_alpha(&tile.tile, Some(self.strength))?;
                Some([top, bottom])
            } else {
                None
            };
            if !ring.is_empty() || shine.is_some() {
                let edge = edge_markup(&self.path, &text, &ring, shine, false)?;
                text = text.replace("@content", &format!("@content{edge}"));
            }
            paint_template(&self.path, &text, &palette_map(tile), gradient, Some(self.tones()))?
        };
        if self.shadow {
            painted = self.raised(&painted, is_glass)?;
        }
        let mut cache = lock(&self.painted);
        if let Some(existing) = cache.get(&key) {
            return Ok(existing.clone());
        }
        cache.insert(key, painted.clone());
        Ok(painted)
    }

    fn raised(&self, painted: &str, glass: bool) -> Result<String> {
        let (before, start, end) = shadow_markup(&self.path, &self.text, self.strength, glass)?;
        let Some(head) = svg_head(painted) else {
            return Err(DuxError::build(format!("{}: invalid painted template markup", self.path)));
        };
        let Some(tail) = painted.rfind("</svg>") else {
            return Err(DuxError::build(format!("{}: invalid painted template markup", self.path)));
        };
        Ok(format!("{}{before}{start}{}{end}{}", &painted[..head.end], &painted[head.end..tail], &painted[tail..]))
    }

    fn render_glass(&self, tile: &Tile, ring: &str) -> Result<String> {
        let mut text = self.text.clone();
        let (mut under, mut over) = (String::new(), String::new());
        if !self.flat {
            let shapes = tile_shapes(&text);
            if shapes.is_empty() {
                return Err(DuxError::build(format!("{}: a glass tile needs the tile drawn by self-closing elements with fill=\"@tile\"", self.path)));
            }
            let scale = color::finish_scale(self.strength);
            under.push_str(&format!(
                "<linearGradient id=\"{}\" gradientUnits=\"userSpaceOnUse\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"{}\"><stop offset=\"0\" stop-color=\"#fff\" stop-opacity=\"{}\"/><stop offset=\"{}\" stop-color=\"#fff\" stop-opacity=\"0\"/></linearGradient>",
                color::GLASS_SHEEN_ID,
                color::fmt_num(color::CANVAS, 4),
                color::fmt_num(color::glass_sheen(self.strength), 3),
                color::fmt_num(GLASS_SHEEN_FADE, 4)
            ));
            let sheen_fill = format!("fill=\"url(#{})\"", color::GLASS_SHEEN_ID);
            for shape in &shapes {
                under.push_str(&shape.replace("fill=\"@tile\"", &sheen_fill));
            }
            let specular = color::GLASS_SPECULAR_CAP.min(color::GLASS_SPECULAR_BASE * scale);
            under.push_str(&format!(
                "<linearGradient id=\"{}\" gradientUnits=\"userSpaceOnUse\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"{}\"><stop offset=\"0\" stop-color=\"#fff\" stop-opacity=\"{}\"/><stop offset=\"{}\" stop-color=\"#fff\" stop-opacity=\"0\"/></linearGradient>",
                color::GLASS_SPECULAR_ID,
                color::fmt_num(color::CANVAS, 4),
                color::fmt_num(specular, 3),
                color::fmt_num(color::GLASS_SPECULAR_FADE, 4)
            ));
            let specular_fill = format!("fill=\"url(#{})\"", color::GLASS_SPECULAR_ID);
            for shape in &shapes {
                under.push_str(&shape.replace("fill=\"@tile\"", &specular_fill));
            }

            let rim0 = (color::GLASS_RIM_CAP[0].min(color::GLASS_RIM[0] * scale) * 1000.0).round_ties_even() / 1000.0;
            let rim1 = (color::GLASS_RIM_CAP[1].min(color::GLASS_RIM[1] * scale) * 1000.0).round_ties_even() / 1000.0;
            let rim = (rim0 > 0.0).then_some([rim0, rim1]);
            over = edge_markup(&self.path, &text, ring, rim, false)?;
        } else if !ring.is_empty() {
            over = edge_markup(&self.path, &text, ring, None, false)?;
        }
        let fill_opacity = format!("fill=\"@tile\" fill-opacity=\"{}\"", color::fmt_num(tile.glass, 4));
        text = text.replace("fill=\"@tile\"", &fill_opacity);
        text = text.replace("@content", &format!("{under}@content{over}"));
        paint_template(&self.path, &text, &palette_map(tile), false, None)
    }
}

fn palette_map(tile: &Tile) -> HashMap<String, String> {
    tile.map().into_iter().map(|(key, value)| (key.to_string(), value)).collect()
}

/// Growth about the canvas centre taking content spanning `share` of the
/// canvas to its small-icon target span inside a tile shape of `inset`
/// radius.
pub fn small_scale(share: f64, inset: f64, glyph: bool) -> f64 {
    let target = if glyph { SMALL_GLYPH_SIZE } else { SMALL_FILL };
    let room = 2.0 * (inset - SMALL_MARGIN) / color::CANVAS;
    (target.min(room) / share).max(1.0)
}

/// Growth about the canvas centre placing content of `reach` at
/// [`REACH_MARGIN`] inside the tile inset (minus [`RING_WIDTH`] when
/// `ring`).
pub fn reach_scale(reach: f64, slot: color::Slot, inset: f64, ring: bool) -> f64 {
    let half = slot.size / 2.0;
    let off = (slot.x + half - color::CANVAS / 2.0).hypot(slot.y + half - color::CANVAS / 2.0);
    let mut room = inset - REACH_MARGIN;
    if ring {
        room -= RING_WIDTH;
    }
    (room / (reach * half + off)).clamp(REACH_SCALE_RANGE[0], REACH_SCALE_RANGE[1])
}

/// Wraps content in a scale transform centred on the 64 × 64 canvas.
pub fn grow(content: &str, scale: f64) -> String {
    if scale == 1.0 {
        return content.to_string();
    }
    let shift = color::fmt_num(color::CANVAS / 2.0 * (1.0 - scale), 4);
    format!("<g transform=\"translate({shift} {shift}) scale({})\">{content}</g>", color::fmt_num(scale, 6))
}

/// Inserts content at the `@content` placeholder in `tmpl`.
pub fn assemble(tmpl: &str, content: &str) -> String {
    tmpl.replace("@content", content)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> Assets {
        Assets::from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"))
    }

    fn palette() -> HashMap<String, String> {
        HashMap::from([("tile".to_string(), "#9ecaff".to_string()), ("glyph".to_string(), "#003258".to_string()), ("back".to_string(), "#7ba7db".to_string())])
    }

    #[test]
    fn shapes_are_sorted_and_named() {
        let shapes = shapes(&assets());
        assert_eq!(shapes, ["circle", "clover", "cookie", "hexagon", "rounded", "square", "squircle"]);
        assert_eq!(inset_radius("circle"), 31.0);
        assert_eq!(inset_radius("unknown"), INSET_DEFAULT);
    }

    #[test]
    fn read_template_validates() {
        let assets = assets();
        let (path, text) = read_template(&assets, "squircle").unwrap();
        assert_eq!(path, "src/templates/squircle.svg");
        assert_eq!(text.matches("@content").count(), 1);
        assert!(read_template(&assets, "nope").is_err());
        assert!(read_template(&assets, "../x").is_err());
    }

    #[test]
    fn painting_fills_the_palette() {
        let assets = assets();
        let (path, text) = read_template(&assets, "circle").unwrap();
        let painted = paint_template(&path, &text, &palette(), false, None).unwrap();
        assert!(painted.contains("#9ecaff"), "painted: {painted}");
        assert!(!painted.contains("@tile") && !painted.contains("@glyph"));
        assert!(painted.ends_with('\n'));
        let gradient = paint_template(&path, &text, &palette(), true, Some([4.0, 5.0])).unwrap();
        assert!(gradient.contains("url(#dx-fill)"));
        assert!(gradient.contains("<linearGradient id=\"dx-fill\""));
    }

    #[test]
    fn edge_and_shadow_follow_the_shape() {
        let assets = assets();
        let (path, text) = read_template(&assets, "rounded").unwrap();
        let edge = edge_markup(&path, &text, "#112233", Some([0.2, 0.1]), false).unwrap();
        assert!(edge.contains("<mask id=\"dx-shape\""));
        assert!(edge.contains("stroke=\"#112233\""));
        assert!(edge.contains("<linearGradient id=\"dx-shine\""));
        let (layers, open, close) = shadow_markup(&path, &text, 50.0, true).unwrap();
        assert_eq!(layers.matches("<g transform=").count(), 7);
        assert!(layers.contains("<mask id=\"dx-drop\""));
        assert!(open.starts_with("<g transform=") && close == "</g>");
    }

    #[test]
    fn templates_cache_painted_variants() {
        let templates = Templates::new(&assets(), "squircle", true).unwrap().with_highlight(true).with_shadow(true);
        let tile = Tile { tile: "#9ecaff".into(), glyph: "#003258".into(), back: "#7ba7db".into(), ..Default::default() };
        let first = templates.get(&tile).unwrap();
        let second = templates.get(&tile).unwrap();
        assert_eq!(first, second, "cached result");
        assert!(first.contains("dx-shine") && first.contains("opacity="), "highlight and shadow layers");
        let other = templates.get(&Tile { tile: "#ffb4ab".into(), ..tile }).unwrap();
        assert_ne!(first, other);
        assert_eq!(lock(&templates.painted).len(), 2);
    }

    #[test]
    fn scales_fit_the_shape() {
        assert!((small_scale(0.1, 31.0, false) - SMALL_FILL / 0.1).abs() < 1e-9, "small content grows to the target");
        assert_eq!(small_scale(0.9, 31.0, false), 1.0, "content larger than the target is not shrunk");
        let slot = color::Slot { x: 16.0, y: 16.0, size: 32.0 };
        assert!((reach_scale(1.0, slot, 31.0, false) - (31.0 - REACH_MARGIN) / 16.0).abs() < 1e-9);
        assert_eq!(reach_scale(10.0, slot, 31.0, false), REACH_SCALE_RANGE[0]);
        assert_eq!(grow("x", 1.0), "x");
        assert_eq!(grow("x", 2.0), "<g transform=\"translate(-32 -32) scale(2)\">x</g>");
        assert_eq!(assemble("<svg>@content</svg>", "art"), "<svg>art</svg>");
    }
}
