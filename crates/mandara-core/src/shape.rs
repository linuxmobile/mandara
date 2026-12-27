//! Shape outlines shared by every surface that can take a shape other than
//! a rounded rectangle: desktop-widget plates today, bar segments and
//! panels later.
//!
//! [`Shape::outline`] turns a shape and a box into a closed polygon (box
//! coordinates, clockwise in screen space, starting at the top). The
//! polygon is sampled finely enough to look smooth at its size, so the same
//! points can fill a `tiny_skia` path ([`Shape::skia_path`]) on the software
//! canvases or a GPUI path ([`Shape::gpui_path`]) on GPU surfaces.
//!
//! Everything here is pure geometry: deterministic (the deckled edge is
//! seeded), allocation-light and independent of the theme.

use std::f32::consts::{PI, TAU};

/// A shape a surface can take, with its own parameters.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Shape {
    /// A rectangle with circular corners of `radius` (clamped to half the
    /// shorter side).
    Rect { radius: f32 },
    /// An ellipse filling the box (a circle in a square box).
    Circle,
    /// A superellipse: flat sides with continuous-curvature corners.
    Squircle,
    /// A scalloped "cookie": `lobes` round bumps around an ellipse, each
    /// `depth` (fraction of the radius) deep.
    Cookie { lobes: u32, depth: f32 },
    /// A flower: `petals` petals with pinched joins, `depth` deep.
    Flower { petals: u32, depth: f32 },
    /// A regular polygon with `sides` sides (5 = pentagon), point up,
    /// corners rounded by `radius`.
    Polygon { sides: u32, radius: f32 },
    /// A rectangle with its corners cut off at 45° by `cut`.
    Chamfer { cut: f32 },
    /// A stadium (capsule): fully rounded ends, the corner radius half
    /// the shorter side.
    Stadium,
    /// A diagonal capsule leaning up-right (the M3E pill).
    Pill,
    /// A parallelogram leaning by `degrees` (positive leans right),
    /// corners rounded by `radius` (the "slanted" square).
    Skew { degrees: f32, radius: f32 },
    /// A doorway arch: a semicircular top on straight sides, flat
    /// bottom with small rounded corners.
    Arch,
    /// A half-disc: a semicircular top on a flat bottom edge.
    Semicircle,
    /// An arch whose bottom edge waves like a ghost's hem.
    Ghost,
    /// Two stacked lobes pinched at the sides (a bun).
    Bun,
    /// A rectangle with torn ("deckled") paper edges: `depth` is the tear's
    /// amplitude as a fraction of the shorter side, `seed` picks the tear.
    Deckle { depth: f32, seed: u32 },
}

/// Points per full turn of a curve at 100 px radius; scaled with the size
/// so small shapes stay cheap and big ones smooth.
const POINTS_PER_TURN_AT_100: f32 = 96.0;
/// Fewest and most points a curved outline gets.
const MIN_POINTS: usize = 24;
const MAX_POINTS: usize = 720;
/// Superellipse exponent: 2 is an ellipse, higher is squarer. Five reads
/// as a soft "squircle" at any aspect.
const SQUIRCLE_EXPONENT: f32 = 5.0;
/// Points per corner arc of a rounded polygon.
const CORNER_STEPS: usize = 10;
/// Points per lobe of a cookie outline, enough for a smooth raised cosine
/// even on large buttons (16 points per lobe at every lobe count).
const COOKIE_STEPS: usize = 16;
/// Fewest and most sides / lobes a polygon or a cookie can have.
pub const MIN_SIDES: u32 = 3;
pub const MAX_LOBES: u32 = 24;
/// Deepest lobe or tear, as a fraction of the radius / shorter side.
pub const MAX_DEPTH: f32 = 0.45;
/// Steepest lean of a skewed shape, degrees.
pub const MAX_SKEW_DEG: f32 = 45.0;
/// Length of one tear of a deckled edge, px.
const DECKLE_STEP_PX: f32 = 5.0;
/// An arch's bottom corner radius, as a share of the shorter side.
const ARCH_BOTTOM_R_FRAC: f32 = 0.12;
/// A ghost hem's wave amplitude, as a share of the height.
const GHOST_WAVE_FRAC: f32 = 0.17;
/// A semicircle's height as a share of its half-width (a squashed
/// half-ellipse, wider than tall), from the M3E shape chart.
const SEMICIRCLE_ASPECT: f32 = 0.62;
/// A bun's waist width as a share of its full width (two horizontal
/// pills pinched at the centre sides), from the chart.
const BUN_WAIST_FRAC: f32 = 0.626;
/// A bun lobe's vertical radius as a share of the height.
const BUN_LOBE_FRAC: f32 = 0.19;
/// A pill capsule's radius and half-length as shares of the shorter side
/// (measured on the chart: length/width ≈ 1.23, so the capsule is fat).
const PILL_R_FRAC: f32 = 0.42;
const PILL_HALF_LEN_FRAC: f32 = 0.10;

impl Shape {
    /// A plain rectangle (square corners).
    pub const SQUARE: Shape = Shape::Rect { radius: 0.0 };

    /// The closed outline of the shape in a `w × h` box at the origin.
    pub fn outline(&self, w: f32, h: f32) -> Vec<(f32, f32)> {
        if w <= 0.0 || h <= 0.0 {
            return Vec::new();
        }
        let (cx, cy, rx, ry) = (w / 2.0, h / 2.0, w / 2.0, h / 2.0);
        let n = samples(rx.max(ry));
        match *self {
            Shape::Rect { radius } => rounded_polygon(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)], radius.clamp(0.0, w.min(h) / 2.0)),
            Shape::Circle => polar(n, |_| 1.0, (cx, cy, rx, ry)),
            Shape::Squircle => (0..n)
                .map(|i| {
                    let a = i as f32 / n as f32 * TAU - PI / 2.0;
                    let (s, c) = a.sin_cos();
                    let e = 2.0 / SQUIRCLE_EXPONENT;
                    (cx + rx * c.signum() * c.abs().powf(e), cy + ry * s.signum() * s.abs().powf(e))
                })
                .collect(),
            Shape::Cookie { lobes, depth } => {
                let lobes = lobes.clamp(MIN_SIDES, MAX_LOBES);
                let (lobes, d) = (lobes as f32, depth.clamp(0.0, MAX_DEPTH));
                // Round bumps, round valleys: a raised cosine between 1 − d and 1.
                // A four-sided cookie sits on its corners (lobes on the
                // diagonals, dents at the edge midpoints).
                let phase = if lobes == 4.0 { PI / 4.0 } else { 0.0 };
                polar(n.max(lobes as usize * COOKIE_STEPS), |a| 1.0 - d * (1.0 - (lobes * (a - phase)).cos()) / 2.0, (cx, cy, rx, ry))
            }
            Shape::Flower { petals, depth } => {
                let (petals, d) = (petals.clamp(MIN_SIDES, MAX_LOBES) as f32, depth.clamp(0.0, MAX_DEPTH));
                // Full petals that pinch to a point between them.
                polar(n.max(petals as usize * CORNER_STEPS), |a| 1.0 - d + d * (petals * a / 2.0).cos().abs(), (cx, cy, rx, ry))
            }
            Shape::Polygon { sides, radius } => {
                let sides = sides.clamp(MIN_SIDES, MAX_LOBES);
                let corners: Vec<(f32, f32)> = (0..sides)
                    .map(|i| {
                        let a = i as f32 / sides as f32 * TAU - PI / 2.0;
                        (a.cos(), a.sin())
                    })
                    .collect();
                // Stretch the polygon's own bounds to fill the box.
                let (x0, x1) = corners.iter().fold((f32::MAX, f32::MIN), |b, p| (b.0.min(p.0), b.1.max(p.0)));
                let (y0, y1) = corners.iter().fold((f32::MAX, f32::MIN), |b, p| (b.0.min(p.1), b.1.max(p.1)));
                let fit: Vec<(f32, f32)> = corners.iter().map(|p| ((p.0 - x0) / (x1 - x0) * w, (p.1 - y0) / (y1 - y0) * h)).collect();
                rounded_polygon(&fit, radius.max(0.0))
            }
            Shape::Chamfer { cut } => {
                let c = cut.clamp(0.0, w.min(h) / 2.0);
                vec![(c, 0.0), (w - c, 0.0), (w, c), (w, h - c), (w - c, h), (c, h), (0.0, h - c), (0.0, c)]
            }
            Shape::Stadium => rounded_polygon(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)], w.min(h) / 2.0),
            Shape::Skew { degrees, radius } => {
                let lean = h * degrees.clamp(-MAX_SKEW_DEG, MAX_SKEW_DEG).to_radians().tan();
                // Kept inside the box: the slant eats into the width.
                let lean = lean.clamp(-w / 2.0, w / 2.0);
                let (l, r) = (lean.max(0.0), (-lean).max(0.0));
                let pts = [(l, 0.0), (w - r, 0.0), (w - l, h), (r, h)];
                rounded_polygon(&pts, radius.max(0.0))
            }
            Shape::Deckle { depth, seed } => deckle(w, h, depth.clamp(0.0, MAX_DEPTH) * w.min(h), seed),
            Shape::Arch => arch(w, h, rx, false),
            Shape::Ghost => arch(w, h, rx, true),
            Shape::Semicircle => {
                // A squashed half-ellipse (measured 1.606:1 on the M3E
                // chart: full height = 2·rx·aspect), centred in the box
                // on its flat edge.
                let ry = h.min(rx * 2.0 * SEMICIRCLE_ASPECT);
                let y0 = (h - ry) / 2.0;
                let mut pts = Vec::with_capacity(n + 1);
                for i in 0..=n {
                    let t = PI * (1.0 - i as f32 / n as f32);
                    pts.push((cx + rx * t.cos(), y0 + ry - ry * t.sin()));
                }
                pts
            }
            Shape::Bun => bun(w, h),
            Shape::Pill => pill(w, h),
        }
    }

    /// Whether this is a plain rounded rectangle (drawn with exact arcs
    /// by the callers that have them).
    pub fn is_rect(&self) -> bool {
        matches!(self, Shape::Rect { .. })
    }

    /// The outline as a filled `tiny_skia` path at `(x, y)`.
    pub fn skia_path(&self, x: f32, y: f32, w: f32, h: f32) -> Option<tiny_skia::Path> {
        to_skia(self.outline(w, h).into_iter().map(|(px, py)| (x + px, y + py)))
    }

    /// The outline as a filled GPUI path at `origin` (logical px).
    pub fn gpui_path(&self, origin: gpui::Point<gpui::Pixels>, w: f32, h: f32) -> Option<gpui::Path<gpui::Pixels>> {
        let pts = self.outline(w, h);
        let (first, rest) = pts.split_first()?;
        let at = |p: &(f32, f32)| gpui::point(origin.x + gpui::px(p.0), origin.y + gpui::px(p.1));
        let mut pb = gpui::PathBuilder::fill();
        pb.move_to(at(first));
        for p in rest {
            pb.line_to(at(p));
        }
        pb.close();
        pb.build().ok()
    }
}

/// A closed `tiny_skia` path through `pts`.
pub fn to_skia(pts: impl IntoIterator<Item = (f32, f32)>) -> Option<tiny_skia::Path> {
    let mut pb = tiny_skia::PathBuilder::new();
    for (i, (x, y)) in pts.into_iter().enumerate() {
        if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
    }
    pb.close();
    pb.finish()
}

/// Points for a curve of radius `r` px.
fn samples(r: f32) -> usize {
    ((r / 100.0 * POINTS_PER_TURN_AT_100).ceil() as usize).clamp(MIN_POINTS, MAX_POINTS)
}

/// `n` points of the polar curve `radius(angle)` (1 = the box's ellipse),
/// starting at the top and going clockwise on screen.
fn polar(n: usize, radius: impl Fn(f32) -> f32, (cx, cy, rx, ry): (f32, f32, f32, f32)) -> Vec<(f32, f32)> {
    (0..n)
        .map(|i| {
            let t = i as f32 / n as f32 * TAU;
            let a = t - PI / 2.0;
            let r = radius(t);
            (cx + rx * r * a.cos(), cy + ry * r * a.sin())
        })
        .collect()
}

/// `corners` with each corner replaced by a circular arc of `radius`
/// (shrunk where the neighbouring edges are too short).
pub fn rounded_polygon(corners: &[(f32, f32)], radius: f32) -> Vec<(f32, f32)> {
    let n = corners.len();
    if radius <= 0.0 || n < 3 {
        return corners.to_vec();
    }
    let mut out = Vec::with_capacity(n * (CORNER_STEPS + 1));
    for i in 0..n {
        let (p, c, q) = (corners[(i + n - 1) % n], corners[i], corners[(i + 1) % n]);
        let (a, b) = (unit((p.0 - c.0, p.1 - c.1)), unit((q.0 - c.0, q.1 - c.1)));
        let cos = (a.0 * b.0 + a.1 * b.1).clamp(-1.0, 1.0);
        let half = cos.acos() / 2.0;
        if half < 1e-3 {
            out.push(c);
            continue;
        }
        // Distance from the corner to where the arc meets each edge,
        // at most half of either edge.
        let reach = (radius / half.tan()).min(dist(p, c) / 2.0).min(dist(q, c) / 2.0);
        let r = reach * half.tan();
        let (s, e) = ((c.0 + a.0 * reach, c.1 + a.1 * reach), (c.0 + b.0 * reach, c.1 + b.1 * reach));
        // The arc's centre lies on the bisector.
        let bis = unit((a.0 + b.0, a.1 + b.1));
        let d = r / half.sin();
        let o = (c.0 + bis.0 * d, c.1 + bis.1 * d);
        let (a0, mut a1) = ((s.1 - o.1).atan2(s.0 - o.0), (e.1 - o.1).atan2(e.0 - o.0));
        // The short way round.
        while a1 - a0 > PI {
            a1 -= TAU;
        }
        while a0 - a1 > PI {
            a1 += TAU;
        }
        for k in 0..=CORNER_STEPS {
            let t = a0 + (a1 - a0) * k as f32 / CORNER_STEPS as f32;
            out.push((o.0 + r * t.cos(), o.1 + r * t.sin()));
        }
    }
    out
}

/// An arch outline in a `w × h` box: straight sides under a semicircular
/// top (`rx` is half the width). With `wave` the bottom edge scallops
/// instead of running straight (the ghost hem).
fn arch(w: f32, h: f32, rx: f32, wave: bool) -> Vec<(f32, f32)> {
    let (cx, cy) = (w / 2.0, rx.min(h));
    let n = samples(rx);
    let mut pts = Vec::with_capacity(n + 3);
    pts.push((0.0, h));
    pts.push((0.0, cy));
    for i in 1..n {
        let t = PI * (1.0 - i as f32 / n as f32);
        pts.push((cx + rx * t.cos(), cy - cy * t.sin()));
    }
    pts.push((w, cy));
    if wave {
        // Two feet at full depth (corners and quarters), rising in the
        // centre — the chart's ghost hem, squared sine so the corners
        // stay smooth.
        let amp = GHOST_WAVE_FRAC * h;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let s = (PI * t).sin();
            let y = h - amp * s * s * (0.5 + 0.5 * (TAU * 2.0 * t).cos());
            pts.push((w * (1.0 - t), y.max(cy)));
        }
        rounded_polygon(&pts, w.min(h) * ARCH_BOTTOM_R_FRAC)
    } else {
        pts.push((w, h));
        rounded_polygon(&pts, w.min(h) * ARCH_BOTTOM_R_FRAC)
    }
}

/// A bun outline in a `w × h` box: two horizontal pills (elliptical
/// lobes) joined at a pinched waist on both centre sides.
fn bun(w: f32, h: f32) -> Vec<(f32, f32)> {
    let (cx, cy) = (w / 2.0, h / 2.0);
    let rx = w / 2.0;
    let ry = h * BUN_LOBE_FRAC;
    let waist = cx + rx * BUN_WAIST_FRAC;
    let n = samples(rx) / 2;
    let quad = |p0: (f32, f32), c: (f32, f32), p1: (f32, f32), out: &mut Vec<(f32, f32)>| {
        for i in 1..=6 {
            let t = i as f32 / 6.0;
            let (a, b) = (1.0 - t, t);
            out.push((a * a * p0.0 + 2.0 * a * b * c.0 + b * b * p1.0, a * a * p0.1 + 2.0 * a * b * c.1 + b * b * p1.1));
        }
    };
    let mut pts = Vec::with_capacity(4 * n + 24);
    // Top lobe arc, left to right over the top.
    for i in 0..=n {
        let t = PI * (1.0 - i as f32 / n as f32);
        pts.push((cx + rx * t.cos(), ry - ry * t.sin()));
    }
    // Right pinch in to the waist, then out to the bottom lobe.
    quad((w, ry), (w, cy), (waist, cy), &mut pts);
    quad((waist, cy), (w, cy), (w, h - ry), &mut pts);
    // Bottom lobe arc, right to left underneath.
    for i in 1..=n {
        let t = PI * i as f32 / n as f32;
        pts.push((cx + rx * t.cos(), h - ry + ry * t.sin()));
    }
    // Left pinch back up to the top lobe.
    quad((0.0, h - ry), (0.0, cy), (w - waist, cy), &mut pts);
    quad((w - waist, cy), (0.0, cy), (0.0, ry), &mut pts);
    pts
}

/// A diagonal pill capsule in a `w × h` box: straight sides and
/// semicircular ends on an axis leaning up-right at 45°.
fn pill(w: f32, h: f32) -> Vec<(f32, f32)> {
    let m = w.min(h);
    let r = PILL_R_FRAC * m;
    let half = PILL_HALF_LEN_FRAC * m;
    let diag = std::f32::consts::FRAC_1_SQRT_2;
    let (cx, cy) = (w / 2.0, h / 2.0);
    let a = (cx - half * diag, cy + half * diag);
    let b = (cx + half * diag, cy - half * diag);
    let e = (diag, -diag);
    let nv = (diag, diag);
    let n = samples(r).max(8);
    let mut pts = Vec::with_capacity(2 * n + 2);
    // Around the top-right end, then along to the bottom-left end.
    for i in 0..n {
        let t = PI * i as f32 / n as f32;
        pts.push((b.0 + r * (t.cos() * nv.0 + t.sin() * e.0), b.1 + r * (t.cos() * nv.1 + t.sin() * e.1)));
    }
    for i in 0..n {
        let t = PI + PI * i as f32 / n as f32;
        pts.push((a.0 + r * (t.cos() * nv.0 + t.sin() * e.0), a.1 + r * (t.cos() * nv.1 + t.sin() * e.1)));
    }
    pts
}

fn unit((x, y): (f32, f32)) -> (f32, f32) {
    let l = (x * x + y * y).sqrt().max(1e-6);
    (x / l, y / l)
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// A deterministic value in `0..1` for `(seed, i)`.
fn hash01(seed: u32, i: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ i.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x as f32 / u32::MAX as f32
}

/// A rectangle whose edges are torn inwards by up to `amp` px.
fn deckle(w: f32, h: f32, amp: f32, seed: u32) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let mut k = 0u32;
    // Each edge from one corner to the next, the tear pointing inwards.
    let edges = [((0.0, 0.0), (w, 0.0), (0.0, 1.0)), ((w, 0.0), (w, h), (-1.0, 0.0)), ((w, h), (0.0, h), (0.0, -1.0)), ((0.0, h), (0.0, 0.0), (1.0, 0.0))];
    for (a, b, inward) in edges {
        let len = dist(a, b);
        let steps = ((len / DECKLE_STEP_PX).ceil() as usize).max(2);
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            // Corners stay put so the sheet keeps its size.
            let tear = if i == 0 { 0.0 } else { amp * hash01(seed, k) };
            k += 1;
            out.push((a.0 + (b.0 - a.0) * t + inward.0 * tear, a.1 + (b.1 - a.1) * t + inward.1 * tear));
        }
    }
    out
}

/// Rotates `p` by `degrees` (clockwise on screen) about `c`.
pub fn rotate((x, y): (f32, f32), (cx, cy): (f32, f32), degrees: f32) -> (f32, f32) {
    let (s, c) = degrees.to_radians().sin_cos();
    let (dx, dy) = (x - cx, y - cy);
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(pts: &[(f32, f32)]) -> (f32, f32, f32, f32) {
        pts.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)))
    }

    const ALL: [Shape; 15] = [
        Shape::Rect { radius: 12.0 },
        Shape::Circle,
        Shape::Squircle,
        Shape::Cookie { lobes: 12, depth: 0.1 },
        Shape::Flower { petals: 6, depth: 0.2 },
        Shape::Polygon { sides: 5, radius: 8.0 },
        Shape::Chamfer { cut: 10.0 },
        Shape::Stadium,
        Shape::Skew { degrees: -12.0, radius: 4.0 },
        Shape::Deckle { depth: 0.04, seed: 7 },
        Shape::Arch,
        Shape::Semicircle,
        Shape::Ghost,
        Shape::Bun,
        Shape::Pill,
    ];

    #[test]
    fn every_shape_stays_in_its_box_and_closes() {
        for s in ALL {
            let pts = s.outline(200.0, 120.0);
            assert!(pts.len() >= 4, "{s:?}");
            let (x0, y0, x1, y1) = bounds(&pts);
            assert!(x0 >= -0.01 && y0 >= -0.01 && x1 <= 200.01 && y1 <= 120.01, "{s:?}: {x0} {y0} {x1} {y1}");
            // Each fills most of its box (the bun pinches in at its
            // sides, and the diagonal pill reaches less of the width).
            let min_w = if matches!(s, Shape::Bun | Shape::Pill) { 100.0 } else { 150.0 };
            assert!(x1 - x0 > min_w && y1 - y0 > 90.0, "{s:?}");
            assert!(s.skia_path(0.0, 0.0, 200.0, 120.0).is_some(), "{s:?}");
        }
        assert!(Shape::Circle.outline(0.0, 10.0).is_empty());
    }

    #[test]
    fn circles_are_round_and_cookies_have_their_lobes() {
        let pts = Shape::Circle.outline(100.0, 100.0);
        assert!(pts.iter().all(|p| (dist(*p, (50.0, 50.0)) - 50.0).abs() < 0.01));
        // A 12-lobe cookie touches the full radius 12 times.
        let pts = Shape::Cookie { lobes: 12, depth: 0.2 }.outline(100.0, 100.0);
        let r: Vec<f32> = pts.iter().map(|p| dist(*p, (50.0, 50.0))).collect();
        let peaks = (0..r.len()).filter(|&i| r[i] > r[(i + r.len() - 1) % r.len()] && r[i] >= r[(i + 1) % r.len()]).count();
        assert_eq!(peaks, 12);
        assert!(r.iter().cloned().fold(f32::MAX, f32::min) < 41.0);
    }

    #[test]
    fn rounded_rect_radius_and_chamfer_cut_are_exact() {
        let pts = Shape::Rect { radius: 10.0 }.outline(100.0, 60.0);
        // The corner arc passes 10 px from the corner circle's centre.
        let c = (10.0, 10.0);
        let corner: Vec<&(f32, f32)> = pts.iter().filter(|p| p.0 <= 10.0 && p.1 <= 10.0).collect();
        assert!(!corner.is_empty() && corner.iter().all(|p| (dist(**p, c) - 10.0).abs() < 0.05));
        let ch = Shape::Chamfer { cut: 6.0 }.outline(50.0, 50.0);
        assert_eq!(ch[0], (6.0, 0.0));
        assert_eq!(Shape::SQUARE.outline(5.0, 5.0), vec![(0.0, 0.0), (5.0, 0.0), (5.0, 5.0), (0.0, 5.0)]);
        // A stadium's ends are semicircles of half the shorter side.
        let pts = Shape::Stadium.outline(200.0, 80.0);
        assert!(pts.iter().all(|p| p.0 >= 0.0 && p.0 <= 200.0 && p.1 >= 0.0 && p.1 <= 80.0), "{pts:?}");
        assert!(pts.iter().any(|p| (dist(*p, (40.0, 40.0)) - 40.0).abs() < 0.05), "the left cap is a semicircle");
        assert!(pts.iter().any(|p| (dist(*p, (160.0, 40.0)) - 40.0).abs() < 0.05), "the right cap is a semicircle");
    }

    #[test]
    fn skew_leans_and_deckle_is_deterministic() {
        let pts = Shape::Skew { degrees: 45.0, radius: 0.0 }.outline(200.0, 40.0);
        assert!((pts[0].0 - 40.0).abs() < 0.01 && (pts[3].0 - 0.0).abs() < 0.01, "{pts:?}");
        let a = Shape::Deckle { depth: 0.05, seed: 3 }.outline(100.0, 80.0);
        assert_eq!(a, Shape::Deckle { depth: 0.05, seed: 3 }.outline(100.0, 80.0));
        assert_ne!(a, Shape::Deckle { depth: 0.05, seed: 4 }.outline(100.0, 80.0));
    }

    #[test]
    fn arch_semicircle_ghost_and_bun_have_their_edges() {
        // The arch tops out at the middle; its sides run to the bottom.
        let arch = Shape::Arch.outline(100.0, 100.0);
        assert!(arch.iter().any(|p| (p.0 - 50.0).abs() < 0.01 && p.1.abs() < 0.01), "arch top: {arch:?}");
        assert!(arch.iter().any(|p| p.0 < 2.0 && p.1 > 90.0), "arch side reaches the bottom: {arch:?}");
        // The semicircle is a squashed half-ellipse (chart aspect
        // 1.606: a 100-wide one is 62 tall), centred in the box.
        let semi = Shape::Semicircle.outline(100.0, 100.0);
        let (sx0, sy0, sx1, sy1) = bounds(&semi);
        assert!((sx1 - sx0 - 100.0).abs() < 0.01 && (sy1 - sy0 - 62.0).abs() < 2.0, "semicircle bounds: {sx0} {sy0} {sx1} {sy1}");
        assert!(semi.iter().any(|p| (p.0 - 50.0).abs() < 0.01 && (p.1 - 19.0).abs() < 2.0), "semicircle top: {semi:?}");
        let (fx, fy) = semi.first().expect("a first point");
        assert!(fx.abs() < 0.01 && (fy - 81.0).abs() < 2.0, "semicircle starts at the flat edge: {semi:?}");
        let (lx, ly) = semi.last().expect("a last point");
        assert!((lx - 100.0).abs() < 0.01 && (ly - 81.0).abs() < 2.0, "semicircle ends at the flat edge: {semi:?}");
        // The pill leans up-right: its farthest-right point sits in the
        // top half, its farthest-left point in the bottom half.
        let pill = Shape::Pill.outline(100.0, 100.0);
        let rightmost = pill.iter().max_by(|a, b| a.0.total_cmp(&b.0)).expect("a rightmost point");
        let leftmost = pill.iter().min_by(|a, b| a.0.total_cmp(&b.0)).expect("a leftmost point");
        assert!(rightmost.1 < 50.0 && leftmost.1 > 50.0, "pill axis: rightmost {rightmost:?}, leftmost {leftmost:?}");
        // The ghost's hem rises in the middle of the bottom edge.
        let ghost = Shape::Ghost.outline(100.0, 100.0);
        let bottom = ghost.iter().filter(|p| p.1 > 80.0).map(|p| p.1).fold(0.0_f32, f32::max);
        assert!((bottom - 100.0).abs() < 0.01, "ghost feet reach the bottom: {ghost:?}");
        assert!(ghost.iter().any(|p| p.1 > 80.0 && p.1 < 100.0 && (p.0 - 50.0).abs() < 6.0), "ghost hem waves up in the middle: {ghost:?}");
        // The bun pinches in at its sides, mid-height.
        let bun = Shape::Bun.outline(100.0, 100.0);
        let side = bun.iter().filter(|p| (p.1 - 50.0).abs() < 6.0).map(|p| (p.0 - 50.0).abs()).fold(0.0_f32, f32::max);
        assert!(side < 45.0, "bun sides pinch in: {side}");
        assert!(bun.iter().any(|p| p.1.abs() < 0.01), "bun top reaches the box: {bun:?}");
    }

    #[test]
    fn rotation_turns_clockwise() {
        let p = rotate((10.0, 0.0), (0.0, 0.0), 90.0);
        assert!((p.0).abs() < 1e-4 && (p.1 - 10.0).abs() < 1e-4);
    }
}
