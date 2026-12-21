//! Cutting a logo down to its mark: the plate stripped, a dark tile's bright
//! marks kept, a full-bleed logo's holes punched out, or an open logo shaded
//! by depth.
//!
//! Adapted from Dux Shell colorseed code, copyright (c) 2025 Avenge Media LLC
//! (MIT). See LICENSE.

use std::cmp::Ordering;

use image::{Rgba, RgbaImage};

use super::constants::*;
use super::plate::{PLATE_IMAGE_MIN_ALPHA, PLATE_IMAGE_SHAPE_ALPHA, measure_image};

/// The logo's own plate was stripped.
pub const STAGE_PLATE_STRIP: &str = "plate-strip";
/// A dark framed tile's bright marks were kept.
pub const STAGE_TILE_LUMA: &str = "tile-luma-sil";
/// A full-bleed logo was cut with its light parts punched out.
pub const STAGE_CUTOUT_SIL: &str = "cutout-sil";
/// An open logo was shaded by its value.
pub const STAGE_DEPTH_SIL: &str = "depth-sil";

/// The side of the square [`cutout`] returns.
pub const CUTOUT_DIM: u32 = 192;
const CUTOUT_WORK_DIM: u32 = 256;
const CUTOUT_MARGIN: f64 = 0.06;
/// Below this alpha a pixel is not part of the mark when cropping.
const CUTOUT_MIN_ALPHA: f64 = 0.25;
const CUTOUT_PLATE_FILL: f64 = 0.72;
const CUTOUT_PLATE_COVER: f64 = 0.3;
const CUTOUT_PLATE_NEAR: f64 = 48.0;

/// plate-strip: RGB distance from the plate where the mark starts, and the
/// range its full alpha is reached over.
const STRIP_NEAR: f64 = 28.0;
const STRIP_FAR_MIN: f64 = 68.0;
const STRIP_FAR_MAX: f64 = 140.0;
const STRIP_FAR_P95: f64 = 0.75;
/// The plate's rim, where bevels and drop shadows sit, as a share of the
/// canvas.
const STRIP_RIM: f64 = 0.03;
/// plate-strip: the lumas and shares of the mark that make it near-black
/// lines over a light body.
const LINE_MAX_LUMA: f64 = 60.0;
const LINE_AA: f64 = 50.0;
const BODY_MIN_LUMA: f64 = 190.0;
const LINE_MIN_SHARE: f64 = 0.08;
const BODY_MIN_SHARE: f64 = 0.3;

/// A full-bleed square tile with a dark, uneven face under bright marks, like
/// Ghostty's screen in its bezel.
const TILE_MIN_SQUARE: f64 = 0.85;
const TILE_MAX_BAND: f64 = 0.6;
const TILE_MAX_MEDIAN: f64 = 70.0;
const TILE_MIN_BRIGHT: f64 = 160.0;
const TILE_LUMA_OFFSET: f64 = 22.0;
const TILE_LUMA_RANGE: f64 = 48.0;
const TILE_INNER_SQUARE: f64 = 0.8;

/// cutout-sil: how light and gray a pixel must be to be a hole in a full-bleed
/// logo.
const HOLE_MIN_LIGHT: f64 = 0.72;
const HOLE_LIGHT_AA: f64 = 0.2;
const HOLE_MAX_SAT: f64 = 0.28;
const HOLE_SAT_AA: f64 = 0.12;
/// cutout-sil: a seam runs where two saturated hues this far apart meet.
const SEAM_MIN_SAT: f64 = 0.35;
const SEAM_MIN_VALUE: f64 = 0.3;
const SEAM_MIN_HUE_STEP: f64 = 35.0;
const SEAM_HALF_WIDTH: i32 = 2;

/// depth-sil: the darkest of the logo keeps this much alpha, its lightest all
/// of it.
const DEPTH_FLOOR: f64 = 0.58;

/// Cuts a logo down to its mark: white, with the mark in alpha, centered in a
/// [`CUTOUT_DIM`] square. Reports which stage cut it, and no image when no
/// mark is left.
pub fn cutout(img: &RgbaImage) -> (Option<RgbaImage>, &'static str) {
    let work = square_of(img, CUTOUT_WORK_DIM);
    let (alpha, stage) = cut_alpha(&work);
    (frame(&alpha, work.width() as usize, work.height() as usize), stage)
}

/// Centers `img` in an n-by-n square while preserving its aspect ratio.
fn square_of(img: &RgbaImage, n: u32) -> RgbaImage {
    let mut dst = RgbaImage::new(n, n);
    let (bw, bh) = img.dimensions();
    if bw == 0 || bh == 0 {
        return dst;
    }
    let scale = f64::from(n) / f64::from(bw.max(bh));
    let w = ((f64::from(bw) * scale).round() as u32).max(1);
    let h = ((f64::from(bh) * scale).round() as u32).max(1);
    let x = (n - w) / 2;
    let y = (n - h) / 2;
    scale_cutout(&mut dst, [x, y, w, h], img);
    dst
}

#[derive(Clone, Copy)]
struct Tap {
    at: usize,
    weight: f64,
}

/// Samples each destination pixel by area when shrinking and by linear
/// interpolation when enlarging.
fn cutout_taps(from: usize, to: usize) -> Vec<Vec<Tap>> {
    if from == 0 || to == 0 {
        return vec![Vec::new(); to];
    }
    let ratio = from as f64 / to as f64;
    let mut taps = Vec::with_capacity(to);
    for i in 0..to {
        let mut row = Vec::new();
        if from <= to {
            let mid = ((i as f64 + 0.5) * ratio - 0.5).clamp(0.0, (from - 1) as f64);
            let lo = mid as usize;
            row.push(Tap { at: lo, weight: 1.0 - mid + lo as f64 });
            if mid > lo as f64 {
                row.push(Tap { at: lo + 1, weight: mid - lo as f64 });
            }
            taps.push(row);
            continue;
        }
        let (lo, hi) = (i as f64 * ratio, (i + 1) as f64 * ratio);
        let mut j = lo as usize;
        while j < from && (j as f64) < hi {
            let weight = (hi.min(j as f64 + 1.0) - lo.max(j as f64)) / ratio;
            row.push(Tap { at: j, weight });
            j += 1;
        }
        taps.push(row);
    }
    taps
}

/// Go's `color.NRGBA.RGBA`: 16-bit alpha-premultiplied channels.
fn rgba16(p: [u8; 4]) -> [u32; 4] {
    let a = u32::from(p[3]);
    let channel = |c: u8| {
        let c = u32::from(c);
        ((c | (c << 8)) * a) / 0xff
    };
    [channel(p[0]), channel(p[1]), channel(p[2]), a | (a << 8)]
}

/// Interpolates premultiplied channels to keep transparent edges clear.
fn scale_cutout(dst: &mut RgbaImage, rect: [u32; 4], src: &RgbaImage) {
    let x_taps = cutout_taps(src.width() as usize, rect[2] as usize);
    let y_taps = cutout_taps(src.height() as usize, rect[3] as usize);
    for (y, rows) in y_taps.iter().enumerate() {
        for (x, cols) in x_taps.iter().enumerate() {
            let (mut red, mut green, mut blue, mut alpha) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            for row in rows {
                for col in cols {
                    let [r, g, b, a] = rgba16(src.get_pixel(col.at as u32, row.at as u32).0);
                    let w = row.weight * col.weight;
                    red += f64::from(r) * w;
                    green += f64::from(g) * w;
                    blue += f64::from(b) * w;
                    alpha += f64::from(a) * w;
                }
            }
            let a = (alpha / 257.0).round();
            if a > 0.0 {
                let px = rect[0] + x as u32;
                let py = rect[1] + y as u32;
                if px < dst.width() && py < dst.height() {
                    let channel = |v: f64| (255.0 * v / alpha).round().clamp(0.0, 255.0) as u8;
                    dst.put_pixel(px, py, Rgba([channel(red), channel(green), channel(blue), a.clamp(0.0, 255.0) as u8]));
                }
            }
        }
    }
}

/// The mark's coverage per pixel, 0–1, row by row, and the stage that made it.
fn cut_alpha(img: &RgbaImage) -> (Vec<f64>, &'static str) {
    let m = measure_image(img);
    // A thin frame is no plate to strip: it frames a face of its own, which
    // tile-luma reads.
    if m.plated && m.cover > CUTOUT_PLATE_COVER {
        return (strip_plate(img, m.plate), STAGE_PLATE_STRIP);
    }
    if m.square >= TILE_MIN_SQUARE && m.outer < TILE_MAX_BAND
        && let Some(alpha) = tile_luma(img)
    {
        return (alpha, STAGE_TILE_LUMA);
    }
    if max_f(m.square, m.round) >= CUTOUT_PLATE_FILL {
        return (punch_holes(img), STAGE_CUTOUT_SIL);
    }
    (depth(img), STAGE_DEPTH_SIL)
}

fn pixel_alpha(img: &RgbaImage, mut f: impl FnMut(f64, f64, f64, f64) -> f64) -> Vec<f64> {
    let mut alpha = Vec::with_capacity((img.width() * img.height()) as usize);
    for y in 0..img.height() {
        for x in 0..img.width() {
            let p = img.get_pixel(x, y).0;
            alpha.push(f(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]), f64::from(p[3]) / 255.0));
        }
    }
    alpha
}

/// Keeps what differs from the plate in RGB, so a mark close to it in
/// lightness but not in color survives.
///
/// The plate is fitted as a plane, so a shaded plate strips as cleanly as a
/// flat one, and its rim, where bevels and shadows sit, goes.
fn strip_plate(img: &RgbaImage, plate: [u8; 3]) -> Vec<f64> {
    let fit = fit_plate(img, plate);
    let inner = inner_mask(img, (STRIP_RIM * f64::from(img.width())).round() as i32);
    let (w, h) = img.dimensions();
    let mut dist = Vec::with_capacity((w * h) as usize);
    let mut lumas = Vec::with_capacity((w * h) as usize);
    let mut drawn: Vec<f64> = Vec::new();
    let mut body: Vec<f64> = Vec::new();
    let (mut lines, mut marked) = (0i64, 0i64);
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y).0;
            let d = fit.distance(x as i32, y as i32, p);
            let l = luma(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
            dist.push(d);
            lumas.push(l);
            if p[3] < 128 {
                continue;
            }
            drawn.push(d);
            if d < STRIP_FAR_MIN {
                continue;
            }
            marked += 1;
            if l <= LINE_MAX_LUMA {
                lines += 1;
            } else if l >= BODY_MIN_LUMA {
                body.push(d);
            }
        }
    }
    // A light body outlined in near-black keeps the body with its lines cut
    // out.
    let outlined = marked > 0 && lines as f64 >= LINE_MIN_SHARE * marked as f64 && body.len() as f64 >= BODY_MIN_SHARE * marked as f64;
    if outlined {
        drawn = body;
    }
    let far = min_f(max_f(STRIP_FAR_P95 * percentile(&drawn, 0.95), STRIP_FAR_MIN), STRIP_FAR_MAX);
    let mut alpha = pixel_alpha(img, |_, _, _, a| a);
    for (i, value) in alpha.iter_mut().enumerate() {
        if !inner[i] {
            *value = 0.0;
            continue;
        }
        *value *= ramp(dist[i], STRIP_NEAR, far);
        if outlined {
            *value *= ramp(lumas[i], LINE_MAX_LUMA, LINE_MAX_LUMA + LINE_AA);
        }
    }
    alpha
}

/// A color per channel as `c0 + c1·x + c2·y`.
#[derive(Clone, Copy, Default)]
struct PlaneFit([[f64; 3]; 3]);

impl PlaneFit {
    fn distance(&self, x: i32, y: i32, p: [u8; 4]) -> f64 {
        let mut sum = 0.0;
        for (ch, v) in [p[0], p[1], p[2]].into_iter().enumerate() {
            let want = self.0[ch][0] + self.0[ch][1] * f64::from(x) + self.0[ch][2] * f64::from(y);
            let delta = f64::from(v) - want.clamp(0.0, 255.0);
            sum += delta * delta;
        }
        sum.sqrt()
    }
}

fn fit_plate(img: &RgbaImage, plate: [u8; 3]) -> PlaneFit {
    let flat = PlaneFit([
        [f64::from(plate[0]), 0.0, 0.0],
        [f64::from(plate[1]), 0.0, 0.0],
        [f64::from(plate[2]), 0.0, 0.0],
    ]);
    let Some([min_x, min_y, max_x, max_y]) = opaque_bounds(img) else { return flat };
    let cx = f64::from(min_x + max_x - 1) / 2.0;
    let cy = f64::from(min_y + max_y - 1) / 2.0;
    let rx = f64::from(max_x - min_x - 1) / 2.0;
    let ry = f64::from(max_y - min_y - 1) / 2.0;
    if rx <= 0.0 || ry <= 0.0 {
        return flat;
    }
    let mut fit = flat;
    // Twice, so the second fit covers shaded ends.
    for _ in 0..2 {
        let mut m = [[0.0f64; 3]; 3];
        let mut rhs = [[0.0f64; 3]; 3];
        let mut n = 0usize;
        for y in min_y..max_y {
            for x in min_x..max_x {
                let p = img.get_pixel(x as u32, y as u32).0;
                let (ex, ey) = ((f64::from(x) - cx) / rx, (f64::from(y) - cy) / ry);
                let (r, rc) = (max_f(ex.abs(), ey.abs()), ex.hypot(ey));
                let in_band = (r > PLATE_SQUARE_BAND[0] && r < PLATE_SQUARE_BAND[1]) || (rc > PLATE_ROUND_BAND[0] && rc < PLATE_ROUND_BAND[1]);
                if p[3] < PLATE_IMAGE_MIN_ALPHA || !in_band || fit.distance(x, y, p) >= CUTOUT_PLATE_NEAR {
                    continue;
                }
                let v = [1.0, f64::from(x), f64::from(y)];
                for i in 0..3 {
                    for j in 0..3 {
                        m[i][j] += v[i] * v[j];
                    }
                    for (ch, c) in [p[0], p[1], p[2]].into_iter().enumerate() {
                        rhs[ch][i] += v[i] * f64::from(c);
                    }
                }
                n += 1;
            }
        }
        let Some(next) = solve_plane(&m, &rhs) else { return fit };
        if n < 16 {
            return fit;
        }
        fit = next;
    }
    fit
}

/// Solves `m·c = rhs` for each channel by Cramer's rule.
fn solve_plane(m: &[[f64; 3]; 3], rhs: &[[f64; 3]; 3]) -> Option<PlaneFit> {
    let det = |a: &[[f64; 3]; 3]| -> f64 {
        a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
            + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
    };
    let d = det(m);
    if d.abs() < 1e-6 {
        return None;
    }
    let mut fit = PlaneFit::default();
    for ch in 0..3 {
        for col in 0..3 {
            let mut a = *m;
            for row in 0..3 {
                a[row][col] = rhs[ch][row];
            }
            fit.0[ch][col] = det(&a) / d;
        }
    }
    Some(fit)
}

/// Marks the pixels at least `k` pixels inside the icon's at least half
/// opaque shape.
fn inner_mask(img: &RgbaImage, k: i32) -> Vec<bool> {
    let (w, h) = img.dimensions();
    let opaque = |x: i32, y: i32| -> bool {
        x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h && img.get_pixel(x as u32, y as u32).0[3] >= 128
    };
    let diag = (f64::from(k) / std::f64::consts::SQRT_2).round() as i32;
    let mut mask = Vec::with_capacity((w * h) as usize);
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            mask.push(
                opaque(x, y)
                    && opaque(x - k, y)
                    && opaque(x + k, y)
                    && opaque(x, y - k)
                    && opaque(x, y + k)
                    && opaque(x - diag, y - diag)
                    && opaque(x + diag, y - diag)
                    && opaque(x - diag, y + diag)
                    && opaque(x + diag, y + diag),
            );
        }
    }
    mask
}

/// Keeps what is well above the tile face's median luma, or nothing for a
/// face that is not dark under bright marks.
fn tile_luma(img: &RgbaImage) -> Option<Vec<f64>> {
    let [min_x, min_y, max_x, max_y] = opaque_bounds(img)?;
    let cx = f64::from(min_x + max_x - 1) / 2.0;
    let cy = f64::from(min_y + max_y - 1) / 2.0;
    let rx = f64::from(max_x - min_x - 1) / 2.0;
    let ry = f64::from(max_y - min_y - 1) / 2.0;
    if rx <= 0.0 || ry <= 0.0 {
        return None;
    }
    let (w, h) = img.dimensions();
    let mut face = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y).0;
            if p[3] < PLATE_IMAGE_MIN_ALPHA || max_f((f64::from(x) - cx).abs() / rx, (f64::from(y) - cy).abs() / ry) >= TILE_INNER_SQUARE {
                continue;
            }
            face.push(luma(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])));
        }
    }
    let median = percentile(&face, 0.5);
    if face.is_empty() || median >= TILE_MAX_MEDIAN || percentile(&face, 0.95) <= TILE_MIN_BRIGHT {
        return None;
    }
    let from = median + TILE_LUMA_OFFSET;
    Some(pixel_alpha(img, |r, g, b, a| ramp(luma(r, g, b), from, from + TILE_LUMA_RANGE) * a))
}

/// Keeps a full-bleed logo's shape and punches out its light grays and the
/// seams between saturated hues, so the parts it is made of stay apart.
fn punch_holes(img: &RgbaImage) -> Vec<f64> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut hues: Vec<f64> = Vec::with_capacity(w * h);
    let mut alpha = pixel_alpha(img, |r, g, b, a| {
        let (v, s) = hsv(r, g, b);
        let mut hue = -1.0;
        if s >= SEAM_MIN_SAT && v >= SEAM_MIN_VALUE && a >= 0.5 {
            hue = hue_of(r, g, b);
        }
        hues.push(hue);
        let hole = ramp(v, HOLE_MIN_LIGHT, HOLE_MIN_LIGHT + HOLE_LIGHT_AA) * (1.0 - ramp(s, HOLE_MAX_SAT, HOLE_MAX_SAT + HOLE_SAT_AA));
        (1.0 - hole) * a
    });
    for y in 0..h {
        for x in 0..w {
            let hue = hues[y * w + x];
            if hue < 0.0 {
                continue;
            }
            'seam: for d in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
                for step in 1..=SEAM_HALF_WIDTH {
                    let nx = x as i32 + d.0 * step;
                    let ny = y as i32 + d.1 * step;
                    if nx < 0 || nx >= w as i32 || ny < 0 || ny >= h as i32 {
                        break;
                    }
                    let other = hues[ny as usize * w + nx as usize];
                    if other >= 0.0 && hue_distance(hue, other) > SEAM_MIN_HUE_STEP {
                        alpha[y * w + x] = 0.0;
                        break 'seam;
                    }
                }
            }
        }
    }
    alpha
}

/// Keeps an open logo's whole shape, its darker parts fainter, so folds and
/// overlaps still show.
fn depth(img: &RgbaImage) -> Vec<f64> {
    let mut values = Vec::new();
    for y in 0..img.height() {
        for x in 0..img.width() {
            let p = img.get_pixel(x, y).0;
            if p[3] >= 128 {
                let (v, _) = hsv(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
                values.push(v);
            }
        }
    }
    let lo = percentile(&values, 0.05);
    let hi = percentile(&values, 0.95);
    pixel_alpha(img, |r, g, b, a| {
        let mut norm = 1.0;
        if hi - lo > 0.05 {
            let (v, _) = hsv(r, g, b);
            norm = ramp(v, lo, hi);
        }
        (DEPTH_FLOOR + (1.0 - DEPTH_FLOOR) * norm) * a
    })
}

/// Crops alpha to the mark plus a margin, squares it about the mark's center
/// and scales it to [`CUTOUT_DIM`].
fn frame(alpha: &[f64], width: usize, height: usize) -> Option<RgbaImage> {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (width as i32, height as i32, -1i32, -1i32);
    for (i, &a) in alpha.iter().enumerate() {
        if a >= CUTOUT_MIN_ALPHA {
            let x = (i % width) as i32;
            let y = (i / width) as i32;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x + 1);
            max_y = max_y.max(y + 1);
        }
    }
    if max_x - min_x < 4 || max_y - min_y < 4 {
        return None;
    }
    let side = ((max_x - min_x).max(max_y - min_y) as f64 * (1.0 + 2.0 * CUTOUT_MARGIN)).ceil() as usize;
    let mut canvas = vec![0u8; side * side];
    let off_x = (side as i32 - (max_x - min_x)) / 2 - min_x;
    let off_y = (side as i32 - (max_y - min_y)) / 2 - min_y;
    for (i, &a) in alpha.iter().enumerate() {
        let px = (i % width) as i32 + off_x;
        let py = (i / width) as i32 + off_y;
        if px >= 0 && py >= 0 && (px as usize) < side && (py as usize) < side {
            canvas[py as usize * side + px as usize] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    let canvas_img = RgbaImage::from_fn(side as u32, side as u32, |x, y| Rgba([0, 0, 0, canvas[y as usize * side + x as usize]]));
    let mut out = RgbaImage::new(CUTOUT_DIM, CUTOUT_DIM);
    scale_cutout(&mut out, [0, 0, CUTOUT_DIM, CUTOUT_DIM], &canvas_img);
    for pixel in out.pixels_mut() {
        pixel[0] = 255;
        pixel[1] = 255;
        pixel[2] = 255;
    }
    Some(out)
}

fn ramp(v: f64, lo: f64, hi: f64) -> f64 {
    if hi <= lo {
        return if v >= hi { 1.0 } else { 0.0 };
    }
    ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
}

fn luma(r: f64, g: f64, b: f64) -> f64 {
    0.299 * r + 0.587 * g + 0.114 * b
}

/// HSV value and saturation, 0–1, from 0–255 channels.
fn hsv(r: f64, g: f64, b: f64) -> (f64, f64) {
    let hi = r.max(g).max(b);
    let lo = r.min(g).min(b);
    if hi == 0.0 {
        return (0.0, 0.0);
    }
    (hi / 255.0, (hi - lo) / hi)
}

/// The HSV hue in degrees of 0–255 channels.
fn hue_of(r: f64, g: f64, b: f64) -> f64 {
    let hi = r.max(g).max(b);
    let lo = r.min(g).min(b);
    if hi == lo {
        return 0.0;
    }
    let mut hue = if hi == r {
        (g - b) / (hi - lo) % 6.0
    } else if hi == g {
        (b - r) / (hi - lo) + 2.0
    } else {
        (r - g) / (hi - lo) + 4.0
    };
    hue *= 60.0;
    if hue < 0.0 {
        hue += 360.0;
    }
    hue
}

fn hue_distance(a: f64, b: f64) -> f64 {
    let d = (a - b).abs();
    d.min(360.0 - d)
}

fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let idx = ((p * (sorted.len() - 1) as f64 + 0.5) as usize).min(sorted.len() - 1);
    sorted[idx]
}

/// The box of the image's at least half opaque pixels as
/// `[min_x, min_y, max_x + 1, max_y + 1]`.
pub(super) fn opaque_bounds(img: &RgbaImage) -> Option<[i32; 4]> {
    let (w, h) = img.dimensions();
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (w as i32, h as i32, -1i32, -1i32);
    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y).0[3] >= PLATE_IMAGE_SHAPE_ALPHA {
                min_x = min_x.min(x as i32);
                min_y = min_y.min(y as i32);
                max_x = max_x.max(x as i32);
                max_y = max_y.max(y as i32);
            }
        }
    }
    if max_x < min_x {
        return None;
    }
    Some([min_x, min_y, max_x + 1, max_y + 1])
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::*;

    fn gray(v: u8) -> [u8; 4] {
        [v, v, v, 255]
    }

    /// Reads the cut-out at a point given as a fraction of its side.
    fn alpha_at(img: &RgbaImage, fx: f64, fy: f64) -> u8 {
        img.get_pixel((fx * f64::from(CUTOUT_DIM)) as u32, (fy * f64::from(CUTOUT_DIM)) as u32).0[3]
    }

    /// The box of the cut-out's at least half opaque pixels as
    /// `[min_x, min_y, max_x, max_y]`.
    fn mark_bounds(img: &RgbaImage) -> [i32; 4] {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for y in 0..CUTOUT_DIM as i32 {
            for x in 0..CUTOUT_DIM as i32 {
                if img.get_pixel(x as u32, y as u32).0[3] >= 128 {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x + 1);
                    max_y = max_y.max(y + 1);
                }
            }
        }
        if max_x < min_x { [0, 0, 0, 0] } else { [min_x, min_y, max_x, max_y] }
    }

    fn paint_cutout(img: &mut RgbaImage, draw: impl Fn(f64, f64) -> Option<[u8; 4]>) {
        let (w, h) = img.dimensions();
        for y in 0..h {
            for x in 0..w {
                let ex = 2.0 * f64::from(x) / f64::from(w - 1) - 1.0;
                let ey = 2.0 * f64::from(y) / f64::from(h - 1) - 1.0;
                if let Some(pixel) = draw(ex, ey) {
                    img.put_pixel(x, y, Rgba(pixel));
                }
            }
        }
    }

    struct CutoutCase {
        name: &'static str,
        draw: Box<dyn Fn(f64, f64) -> Option<[u8; 4]>>,
        stage: &'static str,
        mark: &'static [[f64; 2]],
        clear: &'static [[f64; 2]],
    }

    #[test]
    fn cutout_stages_and_framing() {
        let white = gray(255);
        let red = [0xe5, 0x39, 0x35, 255];
        let green = [0x2e, 0x7d, 0x32, 255];
        let blue = [0x1e, 0x88, 0xe5, 255];
        let plus = |ex: f64, ey: f64| (ex.abs() < 0.4 && ey.abs() < 0.1) || (ex.abs() < 0.1 && ey.abs() < 0.4);
        let cases: [CutoutCase; 5] = [
            CutoutCase {
                name: "a plus on a round plate keeps the plus alone",
                draw: Box::new(move |ex, ey| {
                    if plus(ex, ey) {
                        return Some(white);
                    }
                    if ex.hypot(ey) <= 1.0 { Some(blue) } else { None }
                }),
                stage: STAGE_PLATE_STRIP,
                mark: &[[0.5, 0.5], [0.1, 0.5], [0.5, 0.9]],
                clear: &[[0.2, 0.2], [0.8, 0.8], [0.02, 0.02]],
            },
            CutoutCase {
                // A flat plate color is up to 60 away from the plate at its
                // top and bottom.
                name: "a plate shaded top to bottom strips as cleanly",
                draw: Box::new(move |ex, ey| {
                    if plus(ex, ey) {
                        return Some(white);
                    }
                    let shade = (90.0 + 35.0 * ey) as u8;
                    if ex.hypot(ey) <= 1.0 { Some([shade / 3, shade / 2, shade + 60, 255]) } else { None }
                }),
                stage: STAGE_PLATE_STRIP,
                mark: &[[0.5, 0.5], [0.5, 0.9]],
                clear: &[[0.2, 0.2], [0.8, 0.8], [0.2, 0.8], [0.8, 0.2]],
            },
            CutoutCase {
                name: "an open silhouette keeps its shape, its dark half fainter",
                draw: Box::new(move |ex, ey| {
                    if (ex - ey).abs() < 0.3 {
                        Some(blue)
                    } else if (ex + ey).abs() < 0.3 {
                        Some([0x0b, 0x34, 0x58, 255])
                    } else {
                        None
                    }
                }),
                stage: STAGE_DEPTH_SIL,
                mark: &[[0.5, 0.5], [0.15, 0.15]],
                clear: &[[0.5, 0.1], [0.1, 0.5]],
            },
            CutoutCase {
                name: "a full-bleed circle of two colors loses its white ring and the seam between them",
                draw: Box::new(move |ex, ey| {
                    let r = ex.hypot(ey);
                    if r > 1.0 {
                        None
                    } else if r > 0.35 && r < 0.5 {
                        Some(white)
                    } else if r <= 0.35 {
                        Some(blue)
                    } else if ex < 0.0 {
                        Some(red)
                    } else {
                        Some(green)
                    }
                }),
                stage: STAGE_CUTOUT_SIL,
                mark: &[[0.5, 0.5], [0.2, 0.5], [0.8, 0.5]],
                clear: &[[0.31, 0.5], [0.69, 0.5], [0.5, 0.1], [0.5, 0.9]],
            },
            CutoutCase {
                // Ghostty: a shaded bevel round a dark, dotted screen with a
                // bright ghost.
                name: "a framed dark tile keeps its bright marks and its frame",
                draw: Box::new(move |ex, ey| {
                    if ex.abs().max(ey.abs()) > 0.85 {
                        return Some(gray((120.0 + 100.0 * (ex + ey) / 2.0) as u8));
                    }
                    if ex.abs() < 0.25 && ey.abs() < 0.25 {
                        return Some(white);
                    }
                    if (((ex + 1.0) * 12.0) as i32 + ((ey + 1.0) * 12.0) as i32) % 2 == 0 {
                        return Some([0x08, 0x18, 0x70, 255]);
                    }
                    Some([0x10, 0x18, 0x40u8.wrapping_add(((10.0 * ex) as i32) as u8), 255])
                }),
                stage: STAGE_TILE_LUMA,
                mark: &[[0.5, 0.5]],
                clear: &[[0.25, 0.5], [0.5, 0.75]],
            },
        ];
        for case in cases {
            let mut img = RgbaImage::new(200, 200);
            paint_cutout(&mut img, &*case.draw);
            let (cut, stage) = cutout(&img);
            assert_eq!(stage, case.stage, "{}: wrong stage", case.name);
            let cut = cut.unwrap_or_else(|| panic!("{}: no framed mark", case.name));
            assert_eq!(cut.dimensions(), (CUTOUT_DIM, CUTOUT_DIM), "{}: wrong size", case.name);
            for (i, pixel) in cut.pixels().enumerate() {
                assert_eq!((pixel[0], pixel[1], pixel[2]), (255, 255, 255), "{}: expected white RGB at pixel {i}", case.name);
            }
            for p in case.mark {
                let a = alpha_at(&cut, p[0], p[1]);
                assert!(a > 128, "{}: mark at {p:?} has alpha {a}", case.name);
            }
            for p in case.clear {
                let a = alpha_at(&cut, p[0], p[1]);
                assert!(a < 16, "{}: clear point at {p:?} has alpha {a}", case.name);
            }
            let bounds = mark_bounds(&cut);
            let long = (bounds[2] - bounds[0]).max(bounds[3] - bounds[1]);
            let expected = f64::from(CUTOUT_DIM) / (1.0 + 2.0 * CUTOUT_MARGIN);
            assert!((f64::from(long) - expected).abs() <= 6.0, "{}: mark is not the expected size: {bounds:?}", case.name);
            assert!(((f64::from(bounds[0] + bounds[2]) / 2.0) - f64::from(CUTOUT_DIM) / 2.0).abs() <= 3.0, "{}: mark is not centered: {bounds:?}", case.name);
            assert!(((f64::from(bounds[1] + bounds[3]) / 2.0) - f64::from(CUTOUT_DIM) / 2.0).abs() <= 3.0, "{}: mark is not centered: {bounds:?}", case.name);
        }

        let empty = RgbaImage::new(64, 64);
        assert!(cutout(&empty).0.is_none(), "an empty logo produced a cutout");
    }

    /// The darker of two parts of an open logo keeps less alpha, so a fold
    /// still reads.
    #[test]
    fn cutout_depth_shades() {
        let mut img = RgbaImage::new(200, 200);
        paint_cutout(&mut img, |ex, ey| {
            if (ex - ey).abs() < 0.3 {
                Some([0x1e, 0x88, 0xe5, 255])
            } else if (ex + ey).abs() < 0.3 {
                Some([0x0b, 0x34, 0x58, 255])
            } else {
                None
            }
        });
        let (cut, _) = cutout(&img);
        let cut = cut.expect("could not cut out the logo");
        let light = alpha_at(&cut, 0.15, 0.15);
        let dark = alpha_at(&cut, 0.85, 0.15);
        assert_eq!(light, 255);
        assert!((DEPTH_FLOOR * 255.0 - f64::from(dark)).abs() <= 8.0, "light alpha = {light}, dark alpha = {dark}");
    }

    /// A light body outlined in near-black on a plate cuts to a solid body
    /// with its lines cut out.
    #[test]
    fn cutout_outlined_body_on_plate() {
        let pink = [0xfa, 0xa2, 0xca, 255];
        let mut img = RgbaImage::new(200, 200);
        paint_cutout(&mut img, move |ex, ey| {
            let r = ex.hypot(ey);
            if (ex.abs() - 0.2).hypot(ey + 0.1) < 0.08 {
                Some(gray(0))
            } else if r <= 0.5 {
                Some(gray(255))
            } else if r <= 0.58 {
                Some(gray(0))
            } else if r <= 1.0 {
                Some(pink)
            } else {
                None
            }
        });
        let (cut, stage) = cutout(&img);
        assert_eq!(stage, STAGE_PLATE_STRIP);
        let cut = cut.expect("cutout");
        // The body spans the frame: e maps to 0.5 + e/(1+2·CUTOUT_MARGIN).
        let at = |ex: f64, ey: f64| {
            let s = 1.0 + 2.0 * CUTOUT_MARGIN;
            alpha_at(&cut, 0.5 + ex / s, 0.5 + ey / s)
        };
        for p in [[0.0, 0.0], [0.0, 0.25], [-0.35, 0.2]] {
            let a = at(p[0], p[1]);
            assert!(a >= 250, "body at {p:?} has alpha {a}, want solid");
        }
        for p in [[0.2, -0.1], [-0.2, -0.1]] {
            let a = at(p[0], p[1]);
            assert!(a < 16, "eye at {p:?} has alpha {a}, want clear");
        }
        let a = alpha_at(&cut, 0.01, 0.5);
        assert!(a < 16, "outline has alpha {a}, want clear");
    }

    /// A face one pixel across has no radius to measure the inner square by,
    /// so it is no tile.
    #[test]
    fn tile_luma_needs_a_face() {
        let mut img = RgbaImage::new(3, 10);
        for y in 0..10 {
            let v = if y >= 8 { 255 } else { 0 };
            img.put_pixel(1, y, Rgba(gray(v)));
        }
        assert!(tile_luma(&img).is_none(), "a one-pixel face counted as a tile");
    }
}
