//! Ink analysis: paint normalisation, tone extraction, grid filling and the
//! SVG ink grid.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::color::{self, Slot};
use crate::error::{DuxError, Result};
use crate::raster::{self, InkGrid, Tone};

use super::clip::referenced_ids;
use super::geometry::{Matrix, numbers, outlines, parse_transform, shape_box, shapes, svg_reliable};
use super::css::declarations;
use super::{Clips, Document, MAX_USE_DEPTH, NodeId, SVG_GRID_WORK, is_drop_element, is_no_render, parse_length};


const PAINT_PROPS: [&str; 6] = ["fill", "stroke", "color", "stop-color", "flood-color", "lighting-color"];

fn find_ignore_case(haystack: &str, needle: &str) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() {
        return Some(0);
    }
    if n.len() > h.len() {
        return None;
    }
    (0..=h.len() - n.len()).find(|&i| h[i..i + n.len()].eq_ignore_ascii_case(n))
}

fn replace_alternatives(text: &str, alternatives: &[&str], replacement: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((at, alt)) = alternatives.iter().filter_map(|alt| find_ignore_case(rest, alt).map(|at| (at, *alt))).min_by_key(|(at, _)| *at) {
        out.push_str(&rest[..at]);
        out.push_str(replacement);
        rest = &rest[at + alt.len()..];
    }
    out.push_str(rest);
    out
}

fn is_prop_rune(ch: char) -> bool {
    ch == '_' || ch == '-' || ch.is_alphabetic() || ch.is_numeric()
}

/// The first `prop: value` occurrence at or after `from`: `(prop start, value start, value end)`.
fn find_paint_prop(css: &str, from: usize) -> Option<(usize, usize, usize)> {
    let bytes = css.as_bytes();
    let mut best: Option<(usize, usize)> = None;
    for prop in PAINT_PROPS {
        let mut i = from;
        while let Some(at) = find_ignore_case(&css[i..], prop) {
            let start = i + at;
            let after = start + prop.len();
            let rest = &css[after..];
            let colon = after + (rest.len() - rest.trim_start().len());
            if bytes.get(colon) == Some(&b':') {
                let mut value = colon + 1;
                while bytes.get(value).is_some_and(|b| b.is_ascii_whitespace()) {
                    value += 1;
                }
                if best.is_none_or(|(seen, _)| start < seen) {
                    best = Some((start, value));
                }
                break;
            }
            i = start + 1;
        }
    }
    best.map(|(start, value_start)| {
        let mut end = value_start;
        while end < css.len() && !matches!(bytes[end], b';' | b'}' | b'!') {
            end += 1;
        }
        (start, value_start, end)
    })
}

/// Rewrites paint values a renderer cannot resolve (currentColor, context
/// paints, solid colours) to `#000`, and context opacities to 1.
pub fn replace_css_paint(css: &str) -> String {
    let mut out = String::new();
    let mut last = 0;
    let mut pos = 0;
    let mut changed = false;
    while pos < css.len() {
        let Some((start, value_start, value_end)) = find_paint_prop(css, pos) else { break };
        if start > 0 {
            let prev = css[..start].chars().next_back().unwrap_or('\0');
            if is_prop_rune(prev) {
                pos = start + 1;
                continue;
            }
        }
        let value = css[value_start..value_end].trim();
        if value.eq_ignore_ascii_case("currentcolor") || value.eq_ignore_ascii_case("context-fill") || value.eq_ignore_ascii_case("context-stroke") || solid_rgb(value).is_some() {
            out.push_str(&css[last..start]);
            out.push_str(&css[start..value_start]);
            out.push_str("#000");
            last = value_end;
            changed = true;
        }
        pos = value_end;
    }
    let out = if changed {
        out.push_str(&css[last..]);
        out
    } else {
        css.to_string()
    };
    replace_context_opacity(&out)
}

fn replace_context_opacity(css: &str) -> String {
    let mut out = String::new();
    let mut rest = css;
    while let Some((at, prop)) = ["fill-opacity", "stroke-opacity"].iter().filter_map(|p| find_ignore_case(rest, p).map(|at| (at, *p))).min_by_key(|(at, _)| *at) {
        out.push_str(&rest[..at]);
        let after = &rest[at + prop.len()..];
        let tail = after.trim_start();
        if let Some(after_colon) = tail.strip_prefix(':') {
            let value = after_colon.trim_start();
            let token = ["context-fill-opacity", "context-stroke-opacity"].into_iter().find(|token| value.len() >= token.len() && value[..token.len()].eq_ignore_ascii_case(token));
            if let Some(token) = token {
                out.push_str(prop);
                out.push_str(&after[..after.len() - tail.len()]);
                out.push(':');
                out.push_str(&after_colon[..after_colon.len() - value.len()]);
                out.push('1');
                rest = &value[token.len()..];
                continue;
            }
        }
        out.push_str(prop);
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Rewrites `context-(fill|stroke)` paint values to `#000` and their
/// opacities to 1.
pub fn replace_css_context_paint(css: &str) -> String {
    let mut out = String::new();
    let mut last = 0;
    let mut pos = 0;
    while pos < css.len() {
        let Some((_, value_start, _)) = find_paint_prop(css, pos) else { break };
        let value = &css[value_start..];
        let after = value.strip_prefix("context-").or_else(|| value.get(..8).filter(|head| head.eq_ignore_ascii_case("context-")).map(|_| &value[8..]));
        let alt = after.and_then(|after| ["fill", "stroke"].into_iter().find(|alt| after.len() >= alt.len() && after[..alt.len()].eq_ignore_ascii_case(alt)));
        match alt {
            Some(alt) => {
                out.push_str(&css[last..value_start]);
                out.push_str("#000");
                last = value_start + "context-".len() + alt.len();
                pos = last;
            }
            None => pos = value_start,
        }
    }
    out.push_str(&css[last..]);
    replace_context_opacity(&out)
}

fn replace_context_paint(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = find_ignore_case(rest, "context-") {
        out.push_str(&rest[..at]);
        let after = &rest[at + "context-".len()..];
        let alt = ["fill", "stroke"].iter().find(|alt| after.len() >= alt.len() && after[..alt.len()].eq_ignore_ascii_case(alt));
        match alt {
            Some(alt) => {
                out.push_str("#000");
                rest = &after[alt.len()..];
            }
            None => {
                out.push_str("context-");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn is_paint_attr(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "fill" | "stroke" | "color" | "stop-color" | "flood-color" | "lighting-color" | "fill-opacity" | "stroke-opacity" | "stop-opacity" | "flood-opacity" | "opacity" | "style"
    )
}

/// Rewrites Mozilla-proprietary `context-fill`/`context-stroke` and
/// `context-*-opacity` values to `#000` and 1.
pub fn normalize_context_paint(doc: &mut Document) {
    let ids = doc.iter();
    for id in ids {
        if doc.element(id).local == "style" {
            let css = doc.iter_text(id);
            let replaced = replace_css_context_paint(&css);
            if replaced != css {
                let el = doc.element_mut(id);
                el.children.clear();
                el.text = replaced;
            }
        }
        let count = doc.element(id).attrs.len();
        for i in 0..count {
            let attr = doc.element(id).attrs[i].clone();
            if !is_paint_attr(&attr.name) || !attr.value.to_lowercase().contains("context-") {
                continue;
            }
            let val = if attr.name.eq_ignore_ascii_case("style") {
                replace_css_context_paint(&attr.value)
            } else {
                replace_context_paint(&replace_context_opacity(&attr.value))
            };
            if val != attr.value {
                doc.element_mut(id).attrs[i].value = val;
            }
        }
    }
}

/// Converts `currentColor`, Mozilla `context-fill`/`context-stroke` and
/// stylesheet paint colours to solid black.
pub fn clean_symbolic(doc: &mut Document) {
    let ids = doc.iter();
    for id in ids {
        if doc.element(id).local == "style" {
            let css = doc.iter_text(id);
            let el = doc.element_mut(id);
            el.children.clear();
            el.text = replace_css_paint(&css);
        }
        let count = doc.element(id).attrs.len();
        for i in 0..count {
            let attr = doc.element(id).attrs[i].clone();
            if !is_paint_attr(&attr.name) {
                continue;
            }
            let lower = attr.value.to_lowercase();
            if !lower.contains("currentcolor") && !lower.contains("context-") {
                continue;
            }
            let val = if attr.name.eq_ignore_ascii_case("style") {
                replace_css_paint(&attr.value)
            } else {
                replace_alternatives(&replace_context_opacity(&attr.value), &["currentcolor", "context-fill", "context-stroke"], "#000")
            };
            if val != attr.value {
                doc.element_mut(id).attrs[i].value = val;
            }
        }
    }
}

fn named_rgb(name: &str) -> Option<[u8; 3]> {
    Some(match name {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [255, 0, 0],
        "green" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "cyan" => [0, 255, 255],
        "magenta" => [255, 0, 255],
        "gray" | "grey" => [190, 190, 190],
        _ => return None,
    })
}

/// Parses a solid CSS/SVG paint colour (hex, `rgb(...)` or a basic named
/// colour).
pub fn solid_rgb(value: &str) -> Option<[u8; 3]> {
    let text = value.trim().to_lowercase();
    if text.is_empty() {
        return None;
    }
    if text.starts_with("rgb(") {
        let nums = numbers(&text);
        if nums.len() < 3 {
            return None;
        }
        let scale = if text.contains('%') { 2.55 } else { 1.0 };
        let mut out = [0u8; 3];
        for i in 0..3 {
            let f: f64 = nums[i].parse().ok()?;
            if !f.is_finite() {
                return None;
            }
            out[i] = (f * scale).round_ties_even().clamp(0.0, 255.0) as u8;
        }
        return Some(out);
    }
    if let Some(rgb) = named_rgb(&text) {
        return Some(rgb);
    }
    color::parse_hex(&text).ok()
}

/// Removes a solid backing plate (first drawn rect/circle/ellipse covering at
/// least [`color::PLATE_COVER`] of the canvas) when more art follows and
/// removing it breaks no references or non-rendered containers.
pub fn strip_svg_plate(doc: &mut Document) -> Result<bool> {
    let root = doc.root();
    let Some(canvas) = doc.document_box(root) else { return Ok(false) };
    let all = shapes(doc)?;
    let drawn: Vec<(super::Shape, Option<[f64; 4]>)> = all
        .into_iter()
        .filter_map(|shape| {
            let (bbox, known) = shape_box(doc, shape.element, &shape.local, shape.ctm, &shape.state);
            (bbox.is_some() || !known).then_some((shape, bbox))
        })
        .collect();
    if drawn.len() < 2 {
        return Ok(false);
    }
    let (first, first_box) = &drawn[0];
    let Some(first_box) = first_box else { return Ok(false) };
    if !matches!(first.local.as_str(), "rect" | "circle" | "ellipse") {
        return Ok(false);
    }
    if solid_rgb(first.state.get("fill").map_or("", String::as_str)).is_none() {
        return Ok(false);
    }
    let w = first_box[2].min(canvas[2]) - first_box[0].max(canvas[0]);
    let h = first_box[3].min(canvas[3]) - first_box[1].max(canvas[1]);
    let area = (canvas[2] - canvas[0]) * (canvas[3] - canvas[1]);
    if w <= 0.0 || h <= 0.0 || w * h < color::PLATE_COVER * area {
        return Ok(false);
    }
    let referenced = referenced_ids(doc);
    let mut node = first.element;
    while node != root {
        let Some(parent) = doc.element(node).parent else { return Ok(false) };
        let node_id = doc.attr(node, "id");
        if (!node_id.is_empty() && referenced.contains(node_id)) || is_no_render(&doc.element(parent).local) {
            return Ok(false);
        }
        node = parent;
    }
    let parent = doc.element(first.element).parent.ok_or_else(|| DuxError::skip("mark"))?;
    doc.remove_child(parent, first.element);
    Ok(true)
}

/// Resolves a paint string to its sRGB colours (a plain colour, gradient
/// stops or pattern tiles).
pub fn paint_colors(doc: &Document, value: &str, ids: &HashMap<String, NodeId>) -> Vec<[u8; 3]> {
    let Some(reference) = super::first_url_ref_id(value) else {
        return solid_rgb(value).map(|rgb| vec![rgb]).unwrap_or_default();
    };
    let mut target = ids.get(&reference).copied();
    let mut seen = HashSet::new();
    while let Some(node) = target {
        if !doc.element(node).children.is_empty() || !seen.insert(node) {
            break;
        }
        let href = doc.href(node);
        target = href.strip_prefix('#').and_then(|id| ids.get(id).copied());
    }
    let Some(target) = target else { return Vec::new() };
    let mut colors = Vec::new();
    for el in doc.iter_from(target) {
        let props = super::props_of(doc, el, None).unwrap_or_default();
        let paints = [doc.attr(el, "stop-color").to_string(), props.get("stop-color").cloned().unwrap_or_default(), props.get("fill").cloned().unwrap_or_default()];
        for paint in paints {
            if let Some(rgb) = solid_rgb(&paint) {
                colors.push(rgb);
            }
        }
    }
    colors
}

/// Weighted paint luminances across all drawn shapes.
pub fn svg_tones(doc: &Document, outlines: bool) -> Result<Vec<Tone>> {
    Ok(svg_paints(doc, outlines)?.into_iter().map(|p| Tone { luma: color::luma(p.rgb), weight: p.weight }).collect())
}

struct PaintTone {
    rgb: [u8; 3],
    weight: f64,
}

fn svg_paints(doc: &Document, outlines: bool) -> Result<Vec<PaintTone>> {
    let root = doc.root();
    let ids = doc.id_map();
    let canvas = doc.document_box(root);
    let mut paints = Vec::new();
    for shape in shapes(doc)? {
        let (bbox, known) = shape_box(doc, shape.element, &shape.local, shape.ctm, &shape.state);
        let mut area = 0.0;
        if let (Some(bbox), true, Some(canvas)) = (bbox, known, canvas) {
            let w = bbox[2].min(canvas[2]) - bbox[0].max(canvas[0]);
            let h = bbox[3].min(canvas[3]) - bbox[1].max(canvas[1]);
            area = w.max(0.0) * h.max(0.0);
        }
        let (filled, stroked) = super::paints(&shape.state);
        for (key, on, op_key) in [("fill", filled, "fill-opacity"), ("stroke", stroked, "stroke-opacity")] {
            if !on {
                continue;
            }
            let colors = paint_colors(doc, shape.state.get(key).map_or("", String::as_str), &ids);
            let mut painted = area;
            if outlines && key == "stroke" && known && let Some(bbox) = bbox {
                let mut stroke_w = parse_length(shape.state.get("stroke-width").map_or("", String::as_str)).unwrap_or(0.0);
                if stroke_w == 0.0 {
                    stroke_w = 1.0;
                }
                painted = area.min(2.0 * (bbox[2] - bbox[0] + bbox[3] - bbox[1]) * stroke_w * shape.ctm.scale_factor());
            }
            let count = colors.len().max(1);
            let weight = painted * super::opacity(shape.state.get("opacity").map_or("", String::as_str)) * super::opacity(shape.state.get(op_key).map_or("", String::as_str)) / count as f64;
            for rgb in colors {
                paints.push(PaintTone { rgb, weight });
            }
        }
    }
    Ok(paints)
}

/// Selects the monochrome glyph tint mode (`solid`, `luma-holes` or `depth`)
/// and `feColorMatrix` alpha row.
pub fn svg_tint(doc: &Document) -> Result<(&'static str, [f64; 5])> {
    let paints = svg_paints(doc, false)?;
    let mut tones = Vec::with_capacity(paints.len());
    let mut lumas: Vec<f64> = Vec::with_capacity(paints.len());
    for p in &paints {
        let luma = color::luma(p.rgb);
        tones.push(Tone { luma, weight: p.weight });
        lumas.push(luma);
    }
    lumas.sort_by(f64::total_cmp);
    lumas.dedup();
    if lumas.is_empty() || lumas[lumas.len() - 1] - lumas[0] < color::TONE_SPREAD {
        return Ok(("solid", color::SOLID_ALPHA));
    }
    let mut gap_idx = 0;
    let mut max_gap = -1.0;
    for i in 0..lumas.len() - 1 {
        let gap = lumas[i + 1] - lumas[i];
        if gap > max_gap {
            max_gap = gap;
            gap_idx = i;
        }
    }
    let (low, high) = (lumas[gap_idx], lumas[gap_idx + 1]);
    let cut = (low + high) / 2.0;
    if splits_hues(&paints, cut) {
        return Ok(("solid", color::SOLID_ALPHA));
    }
    let k = color::TINT_RAMP_MIN.max(2.0 / (high - low));
    let mut dark = 0.0;
    let mut light = 0.0;
    for t in &tones {
        if t.luma < cut {
            dark += t.weight;
        } else if t.luma > cut {
            light += t.weight;
        }
    }
    let (w0, w1, w2) = (0.2126 * k, 0.7152 * k, 0.0722 * k);
    if dark >= light {
        Ok(("luma-holes", [-w0, -w1, -w2, k * cut, 0.0]))
    } else {
        Ok(("depth", [w0, w1, w2, -k * cut, 0.0]))
    }
}

/// Whether the chromatic paints darker and lighter than `cut` each span
/// [`color::TINT_HUE_SPREAD`] of hue.
fn splits_hues(paints: &[PaintTone], cut: f64) -> bool {
    let mut sides: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
    for p in paints {
        let lab = color::rgb_to_lab(p.rgb);
        if lab[1].hypot(lab[2]) < color::TINT_HUE_CHROMA {
            continue;
        }
        let side = usize::from(color::luma(p.rgb) > cut);
        sides[side].push(lab[2].atan2(lab[1]) * 180.0 / std::f64::consts::PI);
    }
    let spread = |mut hues: Vec<f64>| -> f64 {
        if hues.len() < 2 {
            return 0.0;
        }
        hues.sort_by(f64::total_cmp);
        let mut gap = hues[0] + 360.0 - hues[hues.len() - 1];
        for i in 1..hues.len() {
            gap = gap.max(hues[i] - hues[i - 1]);
        }
        360.0 - gap
    };
    let [dark, light] = sides;
    spread(dark) >= color::TINT_HUE_SPREAD && spread(light) >= color::TINT_HUE_SPREAD
}

/// `(low, body, high)` weighted luminance percentiles at
/// [`color::TINT_LEVELS`] and the median.
pub fn tone_levels(tones: &[Tone]) -> Option<[f64; 3]> {
    let mut ranked: Vec<Tone> = tones.iter().copied().filter(|t| t.weight > 0.0).collect();
    let total: f64 = ranked.iter().map(|t| t.weight).sum();
    if ranked.is_empty() || total <= 0.0 {
        return None;
    }
    ranked.sort_by(|a, b| a.luma.total_cmp(&b.luma).then(a.weight.total_cmp(&b.weight)));
    let at = |share: f64| -> f64 {
        let target = share * total;
        let mut seen = 0.0;
        for t in &ranked {
            seen += t.weight;
            if seen >= target {
                return t.luma;
            }
        }
        ranked[ranked.len() - 1].luma
    };
    Some([at(color::TINT_LEVELS[0]), at(0.5), at(color::TINT_LEVELS[1])])
}

/// A masked `<rect>` painted in `color_hex` using the PNG at `path` as its
/// alpha mask.
pub fn cutout_markup(path: &Path, size: f64, color_hex: &str) -> Result<String> {
    if !path.is_absolute() {
        return Err(DuxError::skip("cutout-unreadable"));
    }
    let data = raster::read_source(path).map_err(|_| DuxError::skip("cutout-unreadable"))?;
    let (w, h) = raster::png_size(&data)?;
    Ok(CutoutMask::new(&data, w, h).markup(size, color_hex))
}

/// An encoded PNG and its dimensions, reusable across slots.
#[derive(Clone, Debug)]
pub struct CutoutMask {
    encoded: String,
    width: u32,
    height: u32,
}

impl CutoutMask {
    /// Encodes an already validated PNG as a luminance mask.
    pub fn new(data: &[u8], width: u32, height: u32) -> Self {
        use base64::Engine as _;
        Self { encoded: base64::engine::general_purpose::STANDARD.encode(data), width, height }
    }

    /// Paints the mask as a single-colour glyph at `size`.
    pub fn markup(&self, size: f64, color_hex: &str) -> String {
        let side = color::CANVAS * size / (1.0 - 2.0 * color::CUTOUT_MARGIN);
        let max_side = f64::from(self.width.max(self.height));
        let (fw, fh) = (side * f64::from(self.width) / max_side, side * f64::from(self.height) / max_side);
        let x = color::fmt_num((color::CANVAS - fw) / 2.0, 4);
        let y = color::fmt_num((color::CANVAS - fh) / 2.0, 4);
        let (ws, hs) = (color::fmt_num(fw, 4), color::fmt_num(fh, 4));
        format!(
            "<mask id=\"{}\" maskUnits=\"userSpaceOnUse\" x=\"{x}\" y=\"{y}\" width=\"{ws}\" height=\"{hs}\">\
             <image x=\"{x}\" y=\"{y}\" width=\"{ws}\" height=\"{hs}\" preserveAspectRatio=\"none\" \
             xlink:href=\"data:image/png;base64,{}\"/></mask>\
             <rect x=\"{x}\" y=\"{y}\" width=\"{ws}\" height=\"{hs}\" fill=\"{}\" mask=\"url(#{})\"/>",
            color::CUT_ID,
            self.encoded,
            color::esc_attr(color_hex),
            color::CUT_ID,
        )
    }
}

fn clamp_grid_bound(v: f64, ceil: bool, n: usize) -> usize {
    let nf = n as f64;
    if v <= 0.0 {
        return 0;
    }
    if v >= nf {
        return n;
    }
    let rounded = if ceil { v.ceil() } else { v.floor() };
    (rounded as i64).clamp(0, n as i64) as usize
}

/// Cell indices of an `n × n` grid enclosed by `rings` using nonzero or
/// even-odd winding.
pub fn fill_cells(rings: &[Vec<[f64; 2]>], n: usize, even_odd: bool) -> Vec<usize> {
    let mut crossings: BTreeMap<usize, Vec<(f64, i32)>> = BTreeMap::new();
    for ring in rings {
        let m = ring.len();
        for i in 0..m {
            let (p0, p1) = (ring[i], ring[(i + 1) % m]);
            let (x0, y0, x1, y1) = (p0[0], p0[1], p1[0], p1[1]);
            if y0 == y1 || ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
                continue;
            }
            let first = clamp_grid_bound(y0.min(y1) - 0.5, true, n);
            let last = clamp_grid_bound(y0.max(y1) - 0.5, true, n);
            let turn = if y1 > y0 { 1 } else { -1 };
            for row in first..last {
                let x = x0 + (row as f64 + 0.5 - y0) * (x1 - x0) / (y1 - y0);
                crossings.entry(row).or_default().push((x, turn));
            }
        }
    }
    let mut cells = Vec::new();
    for (row, found) in &mut crossings {
        if found.len() < 2 {
            continue;
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut winding = 0;
        for i in 0..found.len() - 1 {
            winding += found[i].1;
            let inside = if even_odd { winding % 2 != 0 } else { winding != 0 };
            if inside {
                let c0 = clamp_grid_bound(found[i].0 - 0.5, true, n);
                let c1 = clamp_grid_bound(found[i + 1].0 - 0.5, true, n);
                let base = row * n;
                for col in c0..c1 {
                    cells.push(base + col);
                }
            }
        }
    }
    cells
}

/// Cell indices of an `n × n` grid whose centres lie within `half` of
/// `rings`' segments.
pub fn stroke_cells(rings: &[Vec<[f64; 2]>], closed: bool, half: f64, n: usize) -> HashSet<usize> {
    let mut cells = HashSet::new();
    let half = half.max(0.5);
    for ring in rings {
        let m = ring.len();
        if m == 0 {
            continue;
        }
        let limit = if closed { m } else { m - 1 };
        for i in 0..limit {
            let (p0, p1) = (ring[i], ring[(i + 1) % m]);
            let (x0, y0, x1, y1) = (p0[0], p0[1], p1[0], p1[1]);
            if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
                continue;
            }
            let (dx, dy) = (x1 - x0, y1 - y0);
            let span = dx * dx + dy * dy;
            let r0 = clamp_grid_bound(y0.min(y1) - half, false, n);
            let r1 = clamp_grid_bound(y0.max(y1) + half, true, n);
            let c0 = clamp_grid_bound(x0.min(x1) - half, false, n);
            let c1 = clamp_grid_bound(x0.max(x1) + half, true, n);
            for row in r0..r1 {
                let py = row as f64 + 0.5;
                let base = row * n;
                for col in c0..c1 {
                    let px = col as f64 + 0.5;
                    let t = if span != 0.0 { (((px - x0) * dx + (py - y0) * dy) / span).clamp(0.0, 1.0) } else { 0.0 };
                    if (px - x0 - t * dx).hypot(py - y0 - t * dy) <= half {
                        cells.insert(base + col);
                    }
                }
            }
        }
    }
    cells
}

/// Estimated cell visits [`fill_cells`] (`half == 0`) or [`stroke_cells`]
/// performs on an `n × n` grid.
pub fn grid_work(rings: &[Vec<[f64; 2]>], half: f64, n: usize) -> i64 {
    let mut work = 0i64;
    let nf = n as f64;
    for ring in rings {
        let m = ring.len();
        for i in 0..m {
            let (p0, p1) = (ring[i], ring[(i + 1) % m]);
            let (x0, y0, x1, y1) = (p0[0], p0[1], p1[0], p1[1]);
            if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
                continue;
            }
            let rows_span = nf.min(y0.max(y1) + half + 1.0) - 0.0f64.max(y0.min(y1) - half - 1.0);
            let rows = if rows_span > 0.0 { rows_span.ceil() as i64 } else { 0 };
            let mut cols = 1i64;
            if half != 0.0 {
                let cols_span = nf.min(x0.max(x1) + half + 1.0) - 0.0f64.max(x0.min(x1) - half - 1.0);
                if cols_span > 1.0 {
                    cols = cols_span.ceil() as i64;
                }
            }
            work += 1 + rows * cols;
        }
    }
    work
}

fn transform_rings(rings: &[Vec<[f64; 2]>], m: Matrix) -> Vec<Vec<[f64; 2]>> {
    rings
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|p| {
                    let (px, py) = m.apply(p[0], p[1]);
                    [px, py]
                })
                .collect()
        })
        .collect()
}

/// The grid cells kept by a clipPath, or `None` when it cannot be traced.
pub fn clip_cells(doc: &Document, clip: NodeId, ids: &HashMap<String, NodeId>, matrix: Matrix, n: usize) -> Option<HashSet<usize>> {
    if doc.attr(clip, "clipPathUnits") == "objectBoundingBox" {
        return None;
    }
    let clip_rule = |id: NodeId| -> String {
        let rule = declarations(doc.attr(id, "style")).get("clip-rule").cloned().unwrap_or_default();
        if rule.is_empty() {
            return doc.attr(id, "clip-rule").trim().to_string();
        }
        rule.trim().to_string()
    };
    let base = matrix.compose(parse_transform(doc.attr(clip, "transform")));
    let base_rule = clip_rule(clip);
    let mut cells = HashSet::new();
    for &child in &doc.element(clip).children {
        if is_drop_element(&doc.element(child).local) {
            continue;
        }
        let mut node = child;
        let mut m = base.compose(parse_transform(doc.attr(node, "transform")));
        let mut rule = base_rule.clone();
        let mut depth = 0;
        loop {
            let r = clip_rule(node);
            if !r.is_empty() && r != "inherit" {
                rule = r;
            }
            if doc.element(node).local != "use" {
                break;
            }
            let href = doc.href(node);
            let target = href.strip_prefix('#').and_then(|id| ids.get(id).copied());
            if depth >= MAX_USE_DEPTH || target.is_none() {
                return None;
            }
            let x = parse_length(doc.attr(node, "x")).unwrap_or(0.0);
            let y = parse_length(doc.attr(node, "y")).unwrap_or(0.0);
            node = target?;
            m = m.compose(Matrix([1.0, 0.0, 0.0, 1.0, x, y])).compose(parse_transform(doc.attr(node, "transform")));
            depth += 1;
        }
        let local = doc.element(node).local.clone();
        if local == "image" || local == "line" {
            return None;
        }
        let (rings, _, ok) = outlines(doc, node, &local);
        if !ok {
            return None;
        }
        for cell in fill_cells(&transform_rings(&rings, m), n, rule == "evenodd") {
            cells.insert(cell);
        }
    }
    Some(cells)
}

fn matrix_bits(m: Matrix) -> [u64; 6] {
    m.0.map(f64::to_bits)
}

/// Renders `root` onto an [`InkGrid`] matching the unpadded inlined placement.
pub fn svg_grid(doc: &Document) -> Result<InkGrid> {
    let root = doc.root();
    let mut grid = InkGrid::new(raster::INK_GRID_SIZE);
    let mut clips: Clips = Clips::new();
    grid.reliable = svg_reliable(doc, Some(&mut clips));
    let mut kept: HashMap<(NodeId, [u64; 6]), Option<HashSet<usize>>> = HashMap::new();
    let n = grid.n;
    let k = n as f64 / color::CANVAS;
    let full = Slot { x: 0.0, y: 0.0, size: color::CANVAS };
    let vp = doc.viewport_map(root, full)?;
    let place = Matrix([vp.sx * k, 0.0, 0.0, vp.sy * k, vp.tx * k, vp.ty * k]);
    let clip_box = [vp.rect[0] * k - 0.5, vp.rect[1] * k - 0.5, (vp.rect[0] + vp.rect[2]) * k - 0.5, (vp.rect[1] + vp.rect[3]) * k - 0.5];
    let ids = doc.id_map();
    let all_shapes = shapes(doc)?;
    let visible = |cells: Vec<usize>| -> Vec<usize> {
        if clip_box[0] <= 0.0 && clip_box[1] <= 0.0 && clip_box[2] >= (n - 1) as f64 && clip_box[3] >= (n - 1) as f64 {
            return cells;
        }
        cells
            .into_iter()
            .filter(|&c| {
                let (col, row) = ((c % n) as f64, (c / n) as f64);
                clip_box[0] <= col && col <= clip_box[2] && clip_box[1] <= row && row <= clip_box[3]
            })
            .collect()
    };
    let mut work = SVG_GRID_WORK as i64;
    let mut spend = |rings: &[Vec<[f64; 2]>], half: f64| -> Result<()> {
        work -= grid_work(rings, half, n);
        if work < 0 { Err(DuxError::skip("svg-complex")) } else { Ok(()) }
    };
    let paint_rgb = |value: &str| -> [f64; 3] {
        let mut colors = paint_colors(doc, value, &ids);
        if colors.is_empty() {
            colors = vec![[128, 128, 128]];
        }
        let mut sum = [0.0; 3];
        for c in &colors {
            for i in 0..3 {
                sum[i] += f64::from(c[i]);
            }
        }
        let count = colors.len() as f64 * 255.0;
        [sum[0] / count, sum[1] / count, sum[2] / count]
    };
    for shape in all_shapes {
        let (mut filled, stroked) = super::paints(&shape.state);
        filled = filled || shape.local == "image";
        let (mut rings, mut closed, mut ok) = (Vec::new(), false, false);
        if filled || stroked {
            (rings, closed, ok) = outlines(doc, shape.element, &shape.local);
        }
        if shape.local == "image" || (!ok && (filled || stroked)) {
            grid.reliable = false;
        }
        if !ok {
            continue;
        }
        let m = place.compose(shape.ctm);
        let placed = transform_rings(&rings, m);
        let shape_opacity = super::opacity(shape.state.get("opacity").map_or("", String::as_str));
        if filled && shape.local != "line" {
            let mut alpha = 1.0;
            if shape.local != "image" {
                alpha = shape_opacity * super::opacity(shape.state.get("fill-opacity").map_or("", String::as_str));
            }
            let even_odd = shape.state.get("fill-rule").is_some_and(|r| r.trim() == "evenodd");
            spend(&placed, 0.0)?;
            let cells = visible(fill_cells(&placed, n, even_odd));
            let fill_val = if shape.local == "image" { "" } else { shape.state.get("fill").map_or("", String::as_str) };
            draw(doc, &mut grid, &clips, &mut kept, &ids, place, n, shape.element, cells, paint_rgb(fill_val), alpha);
        }
        if stroked && shape.local != "image" {
            let width = parse_length(shape.state.get("stroke-width").map_or("", String::as_str));
            if width.is_none() {
                grid.reliable = false;
            }
            let width = width.filter(|w| *w != 0.0).unwrap_or(1.0);
            let half = width / 2.0 * m.scale_factor();
            let alpha = shape_opacity * super::opacity(shape.state.get("stroke-opacity").map_or("", String::as_str));
            spend(&placed, half)?;
            let cell_set = stroke_cells(&placed, closed, half, n);
            let mut sorted: Vec<usize> = cell_set.into_iter().collect();
            sorted.sort_unstable();
            let stroke_val = shape.state.get("stroke").map_or("", String::as_str).to_string();
            draw(doc, &mut grid, &clips, &mut kept, &ids, place, n, shape.element, visible(sorted), paint_rgb(&stroke_val), alpha);
        }
    }
    Ok(grid)
}

#[allow(clippy::too_many_arguments)]
fn draw(
    doc: &Document,
    grid: &mut InkGrid,
    clips: &Clips,
    kept: &mut HashMap<(NodeId, [u64; 6]), Option<HashSet<usize>>>,
    ids: &HashMap<String, NodeId>,
    place: Matrix,
    n: usize,
    el: NodeId,
    mut cells: Vec<usize>,
    rgb: [f64; 3],
    alpha: f64,
) {
    if let Some(refs) = clips.get(&el) {
        for reference in refs {
            let key = (reference.clip, matrix_bits(reference.ctm));
            let mask = kept.entry(key).or_insert_with(|| clip_cells(doc, reference.clip, ids, place.compose(reference.ctm), n));
            match mask {
                None => grid.reliable = false,
                Some(mask) => cells.retain(|c| mask.contains(c)),
            }
        }
    }
    grid.paint(&cells, rgb, alpha);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(markup: &str) -> Document {
        Document::parse(markup.as_bytes()).unwrap()
    }

    #[test]
    fn solid_colors_parse() {
        assert_eq!(solid_rgb("#ABC"), Some([0xaa, 0xbb, 0xcc]));
        assert_eq!(solid_rgb("red"), Some([255, 0, 0]));
        assert_eq!(solid_rgb("rgb(255, 0, 0)"), Some([255, 0, 0]));
        assert_eq!(solid_rgb("rgb(100%, 0%, 0%)"), Some([255, 0, 0]));
        assert_eq!(solid_rgb("url(#x)"), None);
    }

    #[test]
    fn fills_a_square_ring() {
        let ring = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let cells = fill_cells(&[ring], 10, false);
        assert!(cells.contains(&55));
        assert_eq!(cells.len(), 100);
        let reversed: Vec<[f64; 2]> = vec![[0.0, 0.0], [0.0, 10.0], [10.0, 10.0], [10.0, 0.0]];
        assert_eq!(fill_cells(&[reversed], 10, true).len(), 100);
        let open = vec![vec![[0.0, 0.0], [10.0, 10.0]]];
        assert!(fill_cells(&open, 10, false).is_empty(), "a hairline diagonal encloses no cells");
    }

    #[test]
    fn stroke_marks_near_the_line() {
        let line = vec![[0.0, 5.0], [10.0, 5.0]];
        let cells = stroke_cells(&[line], false, 0.5, 10);
        assert!(cells.contains(&55));
        assert!(!cells.contains(&5));
        assert_eq!(grid_work(&[vec![[0.0, 0.0], [10.0, 10.0]]], 0.5, 10), 2 * (1 + 10 * 10));
    }

    #[test]
    fn tone_levels_rank_by_weight() {
        let tones = vec![Tone { luma: 0.2, weight: 1.0 }, Tone { luma: 0.8, weight: 3.0 }];
        let levels = tone_levels(&tones).unwrap();
        assert!(levels[0] <= levels[1] && levels[1] <= levels[2]);
        assert!(tone_levels(&[]).is_none());
    }

    #[test]
    fn tints_a_single_color_solid() {
        let doc = doc(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect x="8" y="8" width="48" height="48" fill="#336699"/></svg>"##);
        let (mode, row) = svg_tint(&doc).unwrap();
        assert_eq!(mode, "solid");
        assert_eq!(row, color::SOLID_ALPHA);
    }

    #[test]
    fn grid_draws_the_rect() {
        let doc = doc(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect x="0" y="0" width="64" height="64" fill="#000"/></svg>"##);
        let grid = svg_grid(&doc).unwrap();
        assert!(grid.reliable);
        let middle = (grid.n / 2) * grid.n + grid.n / 2;
        assert!(grid.alpha[middle] > 0.9, "{}", grid.alpha[middle]);
        assert_eq!(grid.alpha[0], 1.0);
    }

    #[test]
    fn normalising_context_paints() {
        let mut doc = doc(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect fill="context-fill" style="fill-opacity:context-stroke-opacity"/><style>.a{fill:context-fill;stroke-opacity:context-fill-opacity}</style></svg>"##);
        normalize_context_paint(&mut doc);
        let ids = doc.iter();
        let rect = ids.iter().copied().find(|&id| doc.element(id).local == "rect").unwrap();
        assert_eq!(doc.attr(rect, "fill"), "#000");
        assert_eq!(doc.attr(rect, "style"), "fill-opacity:1");
        let style = ids.iter().copied().find(|&id| doc.element(id).local == "style").unwrap();
        assert_eq!(doc.iter_text(style), ".a{fill:#000;stroke-opacity:1}");
    }
}
