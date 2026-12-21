//! Optical fitting: tile edge zones, placement scales and fitting vendor art
//! into a slot.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::color::{self, Slot, Tile};
use crate::error::Result;
use crate::template::{self, Templates};

use super::constants::*;
use super::ink::Ink;
use super::plate::Plate;

const MAX_ZONE_CACHE: usize = 256;
const MAX_ZONE_NEAR_CACHE: usize = 256;

/// Cache key of one optical fit: the slot, whether the tile has a ring, and
/// the zone's content.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct FitKey {
    x: u64,
    y: u64,
    size: u64,
    ring: bool,
    zone: Option<[u64; 360]>,
}

/// One cached optical placement.
#[derive(Clone, Debug)]
pub(super) struct FitEntry {
    pub(super) scale: f64,
    pub(super) anchor: Point,
    pub(super) target: Point,
    pub(super) outline: Vec<Point>,
}

fn lock<T>(cache: &Mutex<T>) -> MutexGuard<'_, T> {
    cache.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn zone_cache() -> &'static Mutex<HashMap<String, Vec<f64>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Vec<f64>>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn zone_near_cache() -> &'static Mutex<HashMap<[u64; 360], [f64; 360]>> {
    static CACHE: OnceLock<Mutex<HashMap<[u64; 360], [f64; 360]>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn norm_bits(value: f64) -> u64 {
    if value == 0.0 { 0 } else { value.to_bits() }
}

fn zone_bits(zone: &[f64]) -> [u64; 360] {
    let mut key = [0u64; 360];
    for (slot, &value) in key.iter_mut().zip(zone.iter()) {
        *slot = norm_bits(value);
    }
    key
}

fn deg_index(dx: f64, dy: f64) -> usize {
    let d = (dy.atan2(dx) * 180.0 / std::f64::consts::PI).floor() as i64;
    (((d % 360) + 360) % 360) as usize
}

fn default_zone(inset: f64) -> Vec<f64> {
    vec![inset; 360]
}

/// The 360-degree distance from the canvas center to the tile shape edge in
/// `template_text`, using `outliner` to trace each matched tile shape element.
pub fn tile_zone(template_text: &str, outliner: Option<&dyn Fn(&str) -> Result<(Vec<Vec<[f64; 2]>>, bool)>>) -> Vec<f64> {
    if let Some(cached) = lock(zone_cache()).get(template_text) {
        return cached.clone();
    }
    let Some(outliner) = outliner else { return default_zone(template::INSET_DEFAULT) };

    let mut radii = [0.0f64; 360];
    let half = color::CANVAS / 2.0;
    for markup in template::tile_shapes(template_text) {
        let Ok((rings, _)) = outliner(markup) else { continue };
        if rings.is_empty() {
            continue;
        }
        let mut mine = [f64::INFINITY; 360];
        for ring in &rings {
            if ring.is_empty() {
                continue;
            }
            for j in 0..ring.len() {
                let p0 = ring[j];
                let p1 = ring[(j + 1) % ring.len()];
                let (dx, dy) = (p1[0] - p0[0], p1[1] - p0[1]);
                let steps = ((dx.hypot(dy) / 0.25).ceil() as i64).max(1);
                for i in 0..steps {
                    let frac = i as f64 / steps as f64;
                    let x = p0[0] + dx * frac - half;
                    let y = p0[1] + dy * frac - half;
                    let deg = deg_index(x, y);
                    let d = x.hypot(y);
                    if d < mine[deg] {
                        mine[deg] = d;
                    }
                }
            }
        }
        for degree in 0..360 {
            if mine[degree].is_infinite() {
                mine[degree] = mine[(degree + 359) % 360].min(mine[(degree + 1) % 360]);
            }
            let mut val = mine[degree];
            if val.is_infinite() {
                val = 0.0;
            }
            if val > radii[degree] {
                radii[degree] = val;
            }
        }
    }
    if !radii.iter().any(|&r| r != 0.0) {
        radii = [template::INSET_DEFAULT; 360];
    }
    let radii = radii.to_vec();
    let mut cache = lock(zone_cache());
    if let Some(existing) = cache.get(template_text) {
        return existing.clone();
    }
    if cache.len() >= MAX_ZONE_CACHE {
        cache.clear();
    }
    cache.insert(template_text.to_string(), radii.clone());
    radii
}

/// The tile edge's distance from the canvas center toward (dx, dy), taking
/// the nearer of the two adjacent whole degrees.
pub fn zone_radius(zone: &[f64], dx: f64, dy: f64) -> f64 {
    if zone.len() < 360 {
        return template::INSET_DEFAULT;
    }
    let deg = deg_index(dx, dy);
    min_f(zone[deg], zone[(deg + 1) % 360])
}

fn zone_near(zone: &[f64]) -> [f64; 360] {
    if zone.len() < 360 {
        return [template::INSET_DEFAULT; 360];
    }
    let key = zone_bits(zone);
    if let Some(cached) = lock(zone_near_cache()).get(&key) {
        return *cached;
    }
    let mut computed = [0.0; 360];
    for (degree, value) in computed.iter_mut().enumerate() {
        *value = min_f(zone[degree], zone[(degree + 1) % 360]);
    }
    let mut cache = lock(zone_near_cache());
    if let Some(existing) = cache.get(&key) {
        return *existing;
    }
    if cache.len() >= MAX_ZONE_NEAR_CACHE {
        cache.clear();
    }
    cache.insert(key, computed);
    computed
}

fn dedup_points(points: &[Point]) -> Vec<Point> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for &p in points {
        if !out.iter().any(|q| q[0] == p[0] && q[1] == p[1]) {
            out.push(p);
        }
    }
    out
}

/// The largest scale about `anchor`, moved onto `target`, keeping every point
/// at least `margin` inside the tile edge defined by `zone`.
pub fn zone_scale(zone: &[f64], points: &[Point], anchor: Point, target: Point, margin: f64) -> f64 {
    let (cx, cy) = (color::CANVAS / 2.0, color::CANVAS / 2.0);
    let near = zone_near(zone);
    let (ax, ay) = (anchor[0], anchor[1]);
    let unique = dedup_points(points);
    if (target[0] - cx).hypot(target[1] - cy) < 1e-9 {
        let mut scale = f64::INFINITY;
        for p in &unique {
            let (dx, dy) = (p[0] - ax, p[1] - ay);
            if dx != 0.0 || dy != 0.0 {
                let fits = (near[deg_index(dx, dy)] - margin) / dx.hypot(dy);
                if fits < scale {
                    scale = fits;
                }
            }
        }
        return max_f(scale, 0.0);
    }
    let (tx, ty) = (target[0], target[1]);
    let inside = |scale: f64| -> bool {
        for p in &unique {
            let dx = tx + scale * (p[0] - ax) - cx;
            let dy = ty + scale * (p[1] - ay) - cy;
            if dx.hypot(dy) > near[deg_index(dx, dy)] - margin {
                return false;
            }
        }
        true
    };
    let (mut low, mut high) = (0.0, OPTICAL_SCALE[1] * 4.0);
    if inside(high) {
        return high;
    }
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if inside(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// Wraps `content` in a transform scaling by `scale` about `anchor` and
/// translating `anchor` onto `target`.
pub fn placed(content: &str, scale: f64, anchor: Point, target: Point) -> String {
    let tx = target[0] - scale * anchor[0];
    let ty = target[1] - scale * anchor[1];
    format!(
        r#"<g transform="translate({} {}) scale({})">{content}</g>"#,
        color::fmt_num(tx, 4),
        color::fmt_num(ty, 4),
        color::fmt_num(scale, 6)
    )
}

/// `(limit, least, ok)` scales about `anchor`: [`BLEED_RATIO`] times the scale
/// where the plate's sides meet the zone, and the smallest scale up to `limit`
/// covering the zone plus [`BLEED_OVER`].
pub fn cover_scale(plate: Option<&Plate>, zone: &[f64], at: impl Fn(Point) -> Point, anchor: Point) -> (f64, f64, bool) {
    let Some(plate) = plate else { return (0.0, 0.0, false) };
    if zone.len() < 360 {
        return (0.0, 0.0, false);
    }
    let center = [color::CANVAS / 2.0, color::CANVAS / 2.0];
    let (x0, y0, x1, y1) = (plate.box_[0], plate.box_[1], plate.box_[2], plate.box_[3]);
    let sides = [
        at([(x0 + x1) / 2.0, y0]),
        at([x1, (y0 + y1) / 2.0]),
        at([(x0 + x1) / 2.0, y1]),
        at([x0, (y0 + y1) / 2.0]),
    ];
    let touch = zone_scale(zone, &sides, anchor, center, 0.0);
    let corner = at([0.0, 0.0]);
    let k = (at([color::CANVAS, color::CANVAS])[0] - corner[0]) / color::CANVAS;
    if k == 0.0 {
        return (touch * BLEED_RATIO, 0.0, false);
    }
    let covered = |scale: f64| -> bool {
        for degree in (0..360).step_by(2) {
            let r = zone[degree] + BLEED_OVER;
            let rad = degree as f64 * std::f64::consts::PI / 180.0;
            let px = anchor[0] + r * rad.cos() / scale;
            let py = anchor[1] + r * rad.sin() / scale;
            if !plate.covers((px - corner[0]) / k, (py - corner[1]) / k) {
                return false;
            }
        }
        true
    };
    let (mut low, mut high) = (touch, touch * BLEED_RATIO);
    if touch == 0.0 || !covered(high) {
        return (high, 0.0, false);
    }
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if covered(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    (touch * BLEED_RATIO, high, true)
}

/// [`cover_scale`]'s least bleed scale, or `None` when unachievable or when it
/// would crop the mark.
pub fn bleed_scale(plate: Option<&Plate>, zone: &[f64], at: impl Fn(Point) -> Point, anchor: Point) -> Option<f64> {
    let plate = plate?;
    let (_, scale, ok) = cover_scale(Some(plate), zone, &at, anchor);
    if !ok {
        return None;
    }
    let pts: Vec<Point> = plate.mark().iter().map(|&p| at(p)).collect();
    let center = [color::CANVAS / 2.0, color::CANVAS / 2.0];
    if zone_scale(zone, &pts, anchor, center, BLEED_MARGIN) < scale {
        return None;
    }
    Some(scale)
}

/// The placement scale about `anchor` for a plate's mark drawn alone without
/// its plate.
pub fn mark_scale(plate: &Plate, mark: &Ink, zone: &[f64], at: impl Fn(Point) -> Point, anchor: Point) -> f64 {
    let (limit, least, ok) = cover_scale(Some(plate), zone, &at, anchor);
    let use_ = if ok { least } else { limit };
    let pts: Vec<Point> = mark.edge().iter().map(|&p| at(p)).collect();
    let center = [color::CANVAS / 2.0, color::CANVAS / 2.0];
    let safe = zone_scale(zone, &pts, anchor, center, OPTICAL_MARGIN);
    min_f(use_, safe)
}

/// Wraps `content` in an SVG mask matching the tile shapes of `tmpl` under
/// [`BLEED_ID`].
pub fn masked(content: &str, tmpl: Option<&Templates>) -> String {
    let text = tmpl.map(Templates::text).unwrap_or("");
    let shapes: String = template::tile_shapes(text)
        .iter()
        .map(|m| m.replace("fill=\"@tile\"", "fill=\"#fff\""))
        .collect::<Vec<_>>()
        .concat();
    let size = color::fmt_num(color::CANVAS, 4);
    format!(
        "<mask id=\"{BLEED_ID}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{size}\" height=\"{size}\">{shapes}</mask><g mask=\"url(#{BLEED_ID})\">{content}</g>"
    )
}

fn lab_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (d0, d1, d2) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    (d0 * d0 + d1 * d1 + d2 * d2).sqrt()
}

/// Places vendor art `content` inside `slot` on `tile` according to the ink,
/// style, optical and bleed switches and `mark_fn`.
///
/// Returns the transformed SVG markup and the fit mode (`bleed`, `mark`,
/// `reach`, `plate`, `optical` or `none`).
pub fn fit_vendor<'a>(
    content: &str,
    ink: Option<&Ink>,
    slot: Slot,
    tile: Option<&Tile>,
    tmpl: Option<&Templates>,
    zone: &[f64],
    style: &str,
    optical: bool,
    bleed: bool,
    mark_fn: Option<&dyn Fn() -> Option<(String, &'a Ink)>>,
) -> (String, &'static str) {
    let inset = tmpl.map_or(template::INSET_DEFAULT, Templates::inset);
    let fallback;
    let zone: &[f64] = if zone.len() < 360 {
        fallback = default_zone(inset);
        &fallback
    } else {
        zone
    };
    let has_reach = tile.is_some_and(|t| t.reach > 0.0);
    let has_ring = tile.is_some_and(|t| !t.ring.is_empty());
    let ink = ink.filter(|ink| ink.reliable);
    let plate = ink.and_then(|ink| ink.plate.as_ref());
    let k = slot.size / color::CANVAS;
    let at = |p: Point| [slot.x + k * p[0], slot.y + k * p[1]];

    if let Some(plate) = plate {
        let anchor = at([(plate.box_[0] + plate.box_[2]) / 2.0, (plate.box_[1] + plate.box_[3]) / 2.0]);
        if bleed
            && style == "color"
            && let Some(tile) = tile
            && !has_ring
        {
            let center = [color::CANVAS / 2.0, color::CANVAS / 2.0];
            if let Some(scale) = bleed_scale(Some(plate), zone, at, anchor) {
                return (masked(&placed(content, scale, anchor, center), tmpl), "bleed");
            }
            if let Some(mark_fn) = mark_fn
                && let (Ok(tile_rgb), Ok(plate_rgb)) = (color::parse_hex(&tile.tile), color::parse_hex(&plate.color))
            {
                let near = lab_distance(color::rgb_to_lab(tile_rgb), color::rgb_to_lab(plate_rgb));
                if near <= MARK_NEAR[0]
                    && let Some((alone_content, alone_ink)) = mark_fn()
                {
                    let scale = mark_scale(plate, alone_ink, zone, at, anchor);
                    return (masked(&placed(&alone_content, scale, anchor, center), tmpl), "mark");
                }
            }
        }
    }

    if has_reach {
        let reach = tile.map_or(0.0, |t| t.reach);
        return (template::grow(content, template::reach_scale(reach, slot, inset, has_ring)), "reach");
    }
    let Some(ink) = ink.filter(|_| optical) else { return (content.to_string(), "none") };
    let (scale, anchor, target, _) = optical_fit(ink, slot, tile, zone);
    let how = if plate.is_some() { "plate" } else { "optical" };
    (placed(content, scale, anchor, target), how)
}

/// Computes and caches `(scale, anchor, target, outline)` for placing ink
/// inside `slot` and the tile shape `zone`.
pub fn optical_fit(ink: &Ink, slot: Slot, tile: Option<&Tile>, zone: &[f64]) -> (f64, Point, Point, Vec<Point>) {
    let ring = tile.is_some_and(|t| !t.ring.is_empty());
    let key_zone = if zone.len() >= 360 { Some(zone_bits(zone)) } else { None };
    let fallback;
    let zone: &[f64] = if zone.len() >= 360 {
        zone
    } else {
        fallback = default_zone(template::INSET_DEFAULT);
        &fallback
    };
    let key = FitKey { x: norm_bits(slot.x), y: norm_bits(slot.y), size: norm_bits(slot.size), ring, zone: key_zone };
    if key_zone.is_some()
        && let Some(entry) = lock(&ink.fits).get(&key)
    {
        return (entry.scale, entry.anchor, entry.target, entry.outline.clone());
    }

    let plate = ink.plate.as_ref();
    let k = slot.size / color::CANVAS;
    let target = [slot.x + slot.size / 2.0, slot.y + slot.size / 2.0];
    let (box_, cover) = match plate {
        Some(plate) => (plate.box_, plate.cover),
        None => (ink.box_, ink.cover),
    };
    let edge = ink.edge();
    let mid = [(box_[0] + box_[2]) / 2.0, (box_[1] + box_[3]) / 2.0];
    let anchor = if plate.is_some() {
        [slot.x + k * mid[0], slot.y + k * mid[1]]
    } else {
        let limit = OPTICAL_SHIFT * color::CANVAS;
        let ax = mid[0] + max_f(-limit, min_f(limit, OPTICAL_PULL * (ink.center[0] - mid[0])));
        let ay = mid[1] + max_f(-limit, min_f(limit, OPTICAL_PULL * (ink.center[1] - mid[1])));
        [slot.x + k * ax, slot.y + k * ay]
    };
    let area = (box_[2] - box_[0]) * (box_[3] - box_[1]) * k * k;
    let span = max_f(box_[2] - box_[0], box_[3] - box_[1]) * k;
    if area <= 0.0 || span <= 0.0 {
        return (1.0, target, target, Vec::new());
    }
    let mut scale = slot.size / area.sqrt() * (OPTICAL_COVER / max_f(cover, 0.01)).powf(OPTICAL_DENSITY);
    scale = min_f(scale, slot.size * OPTICAL_SPAN / span);
    let (low, high) = (OPTICAL_SCALE[0], OPTICAL_SCALE[1]);
    let mut margin = OPTICAL_MARGIN;
    if ring {
        margin += template::RING_WIDTH;
    }
    let (x0, y0) = (slot.x, slot.y);
    let unique_edge = dedup_points(edge);
    let points: Vec<Point> = unique_edge.iter().map(|&p| [x0 + k * p[0], y0 + k * p[1]]).collect();
    scale = max_f(low, min_f(high, min_f(scale, zone_scale(zone, &points, anchor, target, margin))));
    let outline: Vec<Point> =
        points.iter().map(|&p| [target[0] + scale * (p[0] - anchor[0]), target[1] + scale * (p[1] - anchor[1])]).collect();

    if key_zone.is_some() {
        let mut fits = lock(&ink.fits);
        if let Some(existing) = fits.get(&key) {
            return (existing.scale, existing.anchor, existing.target, existing.outline.clone());
        }
        fits.insert(key, FitEntry { scale, anchor, target, outline: outline.clone() });
    }
    (scale, anchor, target, outline)
}

/// Growth about the canvas center up to `cap` for fitted art at small sizes,
/// keeping `outline` [`SMALL_MARGIN`](template::SMALL_MARGIN) (plus
/// [`RING_WIDTH`](template::RING_WIDTH) if `ring`) inside `zone`.
pub fn small_growth(outline: &[Point], zone: &[f64], ring: bool, cap: f64) -> f64 {
    let center = [color::CANVAS / 2.0, color::CANVAS / 2.0];
    let mut margin = template::SMALL_MARGIN;
    if ring {
        margin += template::RING_WIDTH;
    }
    max_f(1.0, min_f(cap, zone_scale(zone, outline, center, center, margin)))
}
