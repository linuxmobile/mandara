//! Backing plate detection: outline depth, CIELAB band fitting and the
//! plate's cell mask, measured from vendor art or from a raster image.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use base64::Engine as _;
use image::RgbaImage;

use crate::color;
use crate::error::{DuxError, Result};
use crate::raster::InkGrid;

use super::constants::*;
use super::cutout::opaque_bounds;
use super::ink::round_to;

/// Spread buckets split the eighth of a turn from an axis to a diagonal that
/// [`spread`] measures.
pub const SPREAD_BUCKETS: usize = 9;

pub(super) const PLATE_IMAGE_MIN_ALPHA: u8 = 250;
pub(super) const PLATE_IMAGE_SHAPE_ALPHA: u8 = 128;

/// Whether an image is drawn on a backing plate, with its band and cover
/// metrics.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlateMeasure {
    pub plate: [u8; 3],
    pub plated: bool,
    pub rim: bool,
    pub square: f64,
    pub round: f64,
    pub band: f64,
    pub cover: f64,
    pub outer: f64,
}

/// A solid backing shape detected under vendor art.
pub struct Plate {
    pub box_: [f64; 4],
    pub cover: f64,
    pub runs: BTreeMap<i32, Run>,
    pub marks: BTreeMap<i32, Run>,
    pub color: String,
    pub n: usize,
    pub(super) places: i32,
    pub(super) cells_bits: Vec<u8>,
    edge: OnceLock<Vec<Point>>,
    mark: OnceLock<Vec<Point>>,
    cells: OnceLock<Vec<bool>>,
}

impl Plate {
    pub(super) fn loaded(
        box_: [f64; 4],
        cover: f64,
        runs: BTreeMap<i32, Run>,
        marks: BTreeMap<i32, Run>,
        color: String,
        n: usize,
        places: i32,
        cells_bits: Vec<u8>,
    ) -> Self {
        Self { box_, cover, runs, marks, color, n, places, cells_bits, edge: OnceLock::new(), mark: OnceLock::new(), cells: OnceLock::new() }
    }

    /// The outer corner points of the plate's row runs in canvas units.
    pub fn edge(&self) -> &[Point] {
        self.edge.get_or_init(|| run_edge(&self.runs, color::CANVAS / self.n as f64, self.places))
    }

    /// The outer corner points of the plate's interior mark runs in canvas
    /// units.
    pub fn mark(&self) -> &[Point] {
        self.mark.get_or_init(|| run_edge(&self.marks, color::CANVAS / self.n as f64, self.places))
    }

    /// The flat row-major cell mask covered by the plate.
    pub fn cells(&self) -> &[bool] {
        self.cells.get_or_init(|| {
            if self.cells_bits.is_empty() { Vec::new() } else { unpack_cells(&self.cells_bits, self.n * self.n) }
        })
    }

    /// Whether canvas coordinate (x, y) lies inside a cell covered by the
    /// plate.
    pub fn covers(&self, x: f64, y: f64) -> bool {
        if self.n == 0 || x.is_nan() || y.is_nan() {
            return false;
        }
        let col = (x * self.n as f64 / color::CANVAS).floor() as i64;
        let row = (y * self.n as f64 / color::CANVAS).floor() as i64;
        if col < 0 || col >= self.n as i64 || row < 0 || row >= self.n as i64 {
            return false;
        }
        if !self.cells_bits.is_empty() {
            let count = self.n * self.n;
            let bit = count - 1 - row as usize * self.n - col as usize;
            let Some(byte_idx) = self.cells_bits.len().checked_sub(1 + (bit >> 3)) else { return false };
            return (self.cells_bits[byte_idx] >> (bit & 7)) & 1 != 0;
        }
        match self.cells.get() {
            None => false,
            Some(cells) => cells[row as usize * self.n + col as usize],
        }
    }
}

pub(super) fn runs_of(flags: &[bool], n: usize) -> BTreeMap<i32, Run> {
    let mut runs = BTreeMap::new();
    for row in 0..n {
        let base = row * n;
        let (mut first, mut last, mut count) = (-1i32, -1i32, 0i32);
        for col in 0..n {
            if flags.get(base + col).copied().unwrap_or(false) {
                if first < 0 {
                    first = col as i32;
                }
                last = col as i32;
                count += 1;
            }
        }
        if count > 0 {
            runs.insert(row as i32, Run { first, last, count });
        }
    }
    runs
}

fn sorted_run_rows(runs: &BTreeMap<i32, Run>) -> Vec<i32> {
    runs.keys().copied().collect()
}

pub(super) fn run_edge(runs: &BTreeMap<i32, Run>, unit: f64, places: i32) -> Vec<Point> {
    if runs.is_empty() {
        return Vec::new();
    }
    let rows = sorted_run_rows(runs);
    let mut top = 0i32;
    for &row in &rows {
        top = top.max(row + 1);
        top = top.max(runs[&row].last + 1);
    }
    let mut at = vec![0.0; (top + 1) as usize];
    for (k, value) in at.iter_mut().enumerate() {
        let mut v = k as f64 * unit;
        if places >= 0 {
            v = round_to(v, places);
        }
        *value = v;
    }
    let mut edge = Vec::with_capacity(rows.len() * 4);
    for &row in &rows {
        let r = runs[&row];
        let (y0, y1) = (at[row as usize], at[row as usize + 1]);
        for x in [at[r.first as usize], at[r.last as usize + 1]] {
            edge.push([x, y0]);
            edge.push([x, y1]);
        }
    }
    edge
}

pub(super) fn box_of(runs: &BTreeMap<i32, Run>, unit: f64) -> [f64; 4] {
    let mut first_row = true;
    let (mut x0, mut x1, mut y0, mut y1) = (0i32, 0i32, 0i32, 0i32);
    for (&row, r) in runs {
        if first_row {
            (x0, x1, y0, y1) = (r.first, r.last + 1, row, row + 1);
            first_row = false;
            continue;
        }
        x0 = x0.min(r.first);
        x1 = x1.max(r.last + 1);
        y0 = y0.min(row);
        y1 = y1.max(row + 1);
    }
    [f64::from(x0) * unit, f64::from(y0) * unit, f64::from(x1) * unit, f64::from(y1) * unit]
}

pub(super) fn pack_runs(runs: &BTreeMap<i32, Run>, n: usize) -> String {
    let mut data = vec![0u8; 2 * n];
    for (&row, r) in runs {
        if row >= 0 && (row as usize) < n {
            data[2 * row as usize] = r.first as u8;
            data[2 * row as usize + 1] = (r.last + 1) as u8;
        }
    }
    base64::engine::general_purpose::STANDARD.encode(data)
}

pub(super) fn unpack_runs(text: &str, n: usize) -> Result<BTreeMap<i32, Run>> {
    if text.contains('\r') || text.contains('\n') {
        return Err(DuxError::build("runs: invalid base64"));
    }
    let data = base64::engine::general_purpose::STANDARD.decode(text).map_err(|e| DuxError::build(format!("runs: {e}")))?;
    if data.len() != 2 * n {
        return Err(DuxError::build(format!("runs: expected {} bytes, got {}", 2 * n, data.len())));
    }
    let mut runs = BTreeMap::new();
    for row in 0..n {
        let first = i32::from(data[2 * row]);
        let end = i32::from(data[2 * row + 1]);
        if end != 0 {
            if first >= end || end > n as i32 {
                return Err(DuxError::build(format!("runs: invalid span ({first}, {end}) at row {row}")));
            }
            runs.insert(row as i32, Run { first, last: end - 1, count: end - first });
        }
    }
    Ok(runs)
}

pub(super) fn pack_cells(cells: &[bool]) -> Vec<u8> {
    let count = cells.len();
    let byte_len = count / 8 + 1;
    let mut bits = vec![0u8; byte_len];
    for (idx, &cell) in cells.iter().enumerate() {
        if cell {
            let bit = count - 1 - idx;
            bits[byte_len - 1 - (bit >> 3)] |= 1 << (bit & 7);
        }
    }
    bits
}

pub(super) fn unpack_cells(bits: &[u8], count: usize) -> Vec<bool> {
    let mut out = vec![false; count];
    let byte_len = bits.len();
    for (idx, value) in out.iter_mut().enumerate() {
        let bit = count - 1 - idx;
        let Some(byte) = byte_len.checked_sub(1 + (bit >> 3)).and_then(|at| bits.get(at)) else { break };
        if (*byte >> (bit & 7)) & 1 != 0 {
            *value = true;
        }
    }
    out
}

fn outline_depth(shape: &[bool], w: usize, h: usize) -> Vec<f64> {
    let pw = w + 2;
    let mut depth = vec![0.0; pw * (h + 2)];
    for row in 0..h {
        let start = (row + 1) * pw + 1;
        let s_off = row * w;
        for col in 0..w {
            if shape[s_off + col] {
                depth[start + col] = f64::INFINITY;
            }
        }
    }
    let diag = std::f64::consts::SQRT_2;
    for i in pw + 1..pw * (h + 1) - 1 {
        if depth[i] != 0.0 {
            let mut d = depth[i];
            d = d.min(depth[i - 1] + 1.0);
            d = d.min(depth[i - pw] + 1.0);
            d = d.min(depth[i - pw - 1] + diag);
            d = d.min(depth[i - pw + 1] + diag);
            depth[i] = d;
        }
    }
    for i in (pw + 1..pw * (h + 1) - 1).rev() {
        if depth[i] != 0.0 {
            let mut d = depth[i];
            d = d.min(depth[i + 1] + 1.0);
            d = d.min(depth[i + pw] + 1.0);
            d = d.min(depth[i + pw + 1] + diag);
            d = d.min(depth[i + pw - 1] + diag);
            depth[i] = d;
        }
    }
    let mut out = vec![0.0; w * h];
    for row in 0..h {
        out[row * w..(row + 1) * w].copy_from_slice(&depth[(row + 1) * pw + 1..(row + 1) * pw + 1 + w]);
    }
    out
}

#[derive(Clone, Copy, Debug)]
struct PlateCell {
    index: usize,
    x: f64,
    y: f64,
    rgb: [u8; 3],
    lab: [f64; 3],
}

type LabPlane = [[f64; 3]; 3];

fn cell_near_plane(plane: &LabPlane, c: &PlateCell) -> bool {
    if (c.lab[0] - (plane[0][0] + plane[0][1] * c.x + plane[0][2] * c.y)).abs() >= PLATE_LIGHT_NEAR {
        return false;
    }
    let da = c.lab[1] - (plane[1][0] + plane[1][1] * c.x + plane[1][2] * c.y);
    let db = c.lab[2] - (plane[2][0] + plane[2][1] * c.x + plane[2][2] * c.y);
    da * da + db * db < PLATE_CHROMA_NEAR * PLATE_CHROMA_NEAR
}

fn near_plane(plane: &LabPlane, cells: &[PlateCell]) -> Vec<PlateCell> {
    cells.iter().filter(|c| cell_near_plane(plane, c)).copied().collect()
}

fn det3(a: &[[f64; 3]; 3]) -> f64 {
    a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
}

fn fit_plane(cells: &[PlateCell]) -> Option<LabPlane> {
    if cells.len() < PLATE_MIN_FITTED {
        return None;
    }
    let (mut sx, mut sy, mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut sums = [[0.0f64; 3]; 3];
    for c in cells {
        sx += c.x;
        sy += c.y;
        sxx += c.x * c.x;
        sxy += c.x * c.y;
        syy += c.y * c.y;
        for (ch, &val) in c.lab.iter().enumerate() {
            sums[ch][0] += val;
            sums[ch][1] += c.x * val;
            sums[ch][2] += c.y * val;
        }
    }
    let m = [[cells.len() as f64, sx, sy], [sx, sxx, sxy], [sy, sxy, syy]];
    let d = det3(&m);
    if d.abs() < 1e-6 {
        return None;
    }
    let mut out = LabPlane::default();
    for ch in 0..3 {
        let rhs = sums[ch];
        for col in 0..3 {
            let mut sub = m;
            sub[0][col] = rhs[0];
            sub[1][col] = rhs[1];
            sub[2][col] = rhs[2];
            out[ch][col] = det3(&sub) / d;
        }
    }
    Some(out)
}

fn same_cell_slice(a: &[PlateCell], b: &[PlateCell]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.index == b.index)
}

#[derive(Clone, Copy)]
struct BandBucket {
    key: i32,
    count: i32,
    sum_l: f64,
    sum_a: f64,
    sum_b: f64,
}

struct BandFit {
    plane: LabPlane,
    members: Vec<PlateCell>,
}

fn read_band(band: &[PlateCell], shape: &[PlateCell]) -> (LabPlane, f64, Vec<PlateCell>, [u8; 3], bool) {
    if band.is_empty() {
        return (LabPlane::default(), 0.0, Vec::new(), [0, 0, 0], false);
    }
    let mut buckets_map: HashMap<i32, BandBucket> = HashMap::new();
    for c in band {
        let key = (i32::from(c.rgb[0] >> 4) << 8) | (i32::from(c.rgb[1] >> 4) << 4) | i32::from(c.rgb[2] >> 4);
        let bucket = buckets_map.entry(key).or_insert(BandBucket { key, count: 0, sum_l: 0.0, sum_a: 0.0, sum_b: 0.0 });
        bucket.count += 1;
        bucket.sum_l += c.lab[0];
        bucket.sum_a += c.lab[1];
        bucket.sum_b += c.lab[2];
    }
    let mut buckets: Vec<BandBucket> = buckets_map.into_values().collect();
    buckets.sort_by(|a, b| b.count.cmp(&a.count).then(a.key.cmp(&b.key)));
    buckets.truncate(PLATE_STARTS);
    let mut fits: Vec<BandFit> = Vec::with_capacity(buckets.len());
    for bucket in &buckets {
        let cnt = f64::from(bucket.count);
        let mut plane = [[bucket.sum_l / cnt, 0.0, 0.0], [bucket.sum_a / cnt, 0.0, 0.0], [bucket.sum_b / cnt, 0.0, 0.0]];
        let mut members = near_plane(&plane, band);
        for _ in 0..PLATE_FIT_STEPS {
            let Some(fitted) = fit_plane(&members) else { break };
            let found = near_plane(&fitted, band);
            plane = fitted;
            if same_cell_slice(&found, &members) {
                break;
            }
            members = found;
        }
        fits.push(BandFit { plane, members });
    }
    let mut order: Vec<usize> = (0..fits.len()).collect();
    order.sort_by(|&a, &b| fits[b].members.len().cmp(&fits[a].members.len()).then(a.cmp(&b)));
    let mut plane = LabPlane::default();
    let mut best_members: Vec<PlateCell> = Vec::new();
    let mut covered: Vec<PlateCell> = Vec::new();
    let mut has_best = false;
    for idx in order {
        let found = near_plane(&fits[idx].plane, shape);
        let small = (found.len() as f64) < PLATE_MAX_COVER * shape.len() as f64;
        if !has_best {
            plane = fits[idx].plane;
            best_members = fits[idx].members.clone();
            covered = found.clone();
            has_best = true;
        }
        if small {
            plane = fits[idx].plane;
            best_members = fits[idx].members.clone();
            covered = found;
            break;
        }
    }
    if best_members.is_empty() {
        return (LabPlane::default(), 0.0, Vec::new(), [0, 0, 0], false);
    }
    let mut sorted_members = best_members.clone();
    sorted_members.sort_by(|a, b| a.lab[0].partial_cmp(&b.lab[0]).unwrap_or(Ordering::Equal));
    let middle = sorted_members[sorted_members.len() / 2];
    (plane, best_members.len() as f64 / band.len() as f64, covered, middle.rgb, true)
}

fn band_fill_shares(opaque: impl Fn(i32, i32) -> bool, x0: i32, y0: i32, x1: i32, y1: i32) -> (f64, f64) {
    let cx = f64::from(x0 + x1 - 1) / 2.0;
    let cy = f64::from(y0 + y1 - 1) / 2.0;
    let rx = f64::from(x1 - x0 - 1) / 2.0;
    let ry = f64::from(y1 - y0 - 1) / 2.0;
    if rx <= 0.0 || ry <= 0.0 {
        return (0.0, 0.0);
    }
    let (mut sq_total, mut sq_opaque, mut rd_total, mut rd_opaque) = (0i32, 0i32, 0i32, 0i32);
    for y in y0..y1 {
        let ey = (f64::from(y) - cy).abs() / ry;
        for x in x0..x1 {
            let ex = (f64::from(x) - cx).abs() / rx;
            let outer = max_f(ex, ey);
            let op = if opaque(x, y) { 1 } else { 0 };
            if PLATE_SQUARE_BAND[0] < outer && outer < PLATE_SQUARE_BAND[1] {
                sq_total += 1;
                sq_opaque += op;
            }
            let r = ex.hypot(ey);
            if PLATE_ROUND_BAND[0] < r && r < PLATE_ROUND_BAND[1] {
                rd_total += 1;
                rd_opaque += op;
            }
        }
    }
    (f64::from(sq_opaque) / f64::from(sq_total.max(1)), f64::from(rd_opaque) / f64::from(rd_total.max(1)))
}

fn band_fill(alpha: &[f64], n: usize, box_: [i32; 4]) -> f64 {
    let (square, round) = band_fill_shares(
        |x, y| alpha.get(y as usize * n + x as usize).copied().unwrap_or(0.0) >= PLATE_ALPHA,
        box_[0],
        box_[1],
        box_[2],
        box_[3],
    );
    max_f(square, round)
}

/// Detects whether `img` sits on a backing plate and reports its band fill
/// and coverage metrics.
pub fn measure_image(img: &RgbaImage) -> PlateMeasure {
    if img.width() == 0 || img.height() == 0 {
        return PlateMeasure::default();
    }
    let Some([min_x, min_y, max_x, max_y]) = opaque_bounds(img) else { return PlateMeasure::default() };
    let cx = f64::from(min_x + max_x - 1) / 2.0;
    let cy = f64::from(min_y + max_y - 1) / 2.0;
    let rx = f64::from(max_x - min_x - 1) / 2.0;
    let ry = f64::from(max_y - min_y - 1) / 2.0;
    if rx <= 0.0 || ry <= 0.0 {
        return PlateMeasure::default();
    }

    let (sq_share, rd_share) =
        band_fill_shares(|x, y| img.get_pixel(x as u32, y as u32).0[3] >= PLATE_IMAGE_MIN_ALPHA, min_x, min_y, max_x, max_y);

    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut flags = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            flags[y * w + x] = img.get_pixel(x as u32, y as u32).0[3] >= PLATE_IMAGE_SHAPE_ALPHA;
        }
    }
    let depth = outline_depth(&flags, w, h);
    let half = max_f(rx, ry);
    let mut labs: HashMap<[u8; 3], [f64; 3]> = HashMap::new();
    let (mut shape, mut outer, mut edge) = (Vec::new(), Vec::new(), Vec::new());
    for y in 0..h {
        let row_off = y * w;
        for x in 0..w {
            let p = img.get_pixel(x as u32, y as u32).0;
            if p[3] < PLATE_IMAGE_SHAPE_ALPHA {
                continue;
            }
            let rgb = [p[0], p[1], p[2]];
            let lab = *labs.entry(rgb).or_insert_with(|| color::rgb_to_lab(rgb));
            let idx = row_off + x;
            let cell = PlateCell { index: idx, x: (x as f64 - cx) / half, y: (y as f64 - cy) / half, rgb, lab };
            shape.push(cell);
            if p[3] < PLATE_IMAGE_MIN_ALPHA {
                continue;
            }
            let d = depth[idx] / half;
            if PLATE_OUTER[0] < d && d <= PLATE_OUTER[1] {
                outer.push(cell);
            } else if d <= PLATE_RIM {
                edge.push(cell);
            }
        }
    }

    let shape_len = shape.len().max(1) as f64;
    let (_, inner_share, inner_covered, inner_rgb, inner_ok) = read_band(&outer, &shape);
    let inner_cover = inner_covered.len() as f64 / shape_len;
    let (_, rim_share, rim_covered, rim_rgb, rim_ok) = read_band(&edge, &shape);
    let rim_cover = rim_covered.len() as f64 / shape_len;

    let mut measure = PlateMeasure { square: sq_share, round: rd_share, outer: inner_share, ..PlateMeasure::default() };
    let fill = max_f(sq_share, rd_share);
    if inner_ok && fill >= PLATE_BAND_FILL && inner_share > PLATE_BAND_SHARE[0] && inner_cover > PLATE_ART_COVER[0] && inner_cover < PLATE_MAX_COVER {
        measure.plate = inner_rgb;
        measure.plated = true;
        measure.rim = false;
        measure.band = inner_share;
        measure.cover = inner_cover;
        return measure;
    }
    if rim_ok && fill >= PLATE_BAND_FILL && rim_share > PLATE_BAND_SHARE[1] && rim_cover > PLATE_ART_COVER[1] && rim_cover < PLATE_MAX_COVER {
        measure.plate = rim_rgb;
        measure.plated = true;
        measure.rim = true;
        measure.band = rim_share;
        measure.cover = rim_cover;
        return measure;
    }
    measure.plate = inner_rgb;
    measure.band = inner_share;
    measure.cover = inner_cover;
    measure
}

/// How far the art reaches in each of [`SPREAD_BUCKETS`] equal slices
/// between an axis and a diagonal.
pub fn spread(img: &RgbaImage) -> [f64; SPREAD_BUCKETS] {
    let mut spread = [0.0; SPREAD_BUCKETS];
    let (w, h) = (img.width(), img.height());
    let half = f64::from(w.max(h)) / 2.0;
    if half == 0.0 {
        return spread;
    }
    let cx = f64::from(w) / 2.0;
    let cy = f64::from(h) / 2.0;
    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y).0[3] < PLATE_IMAGE_SHAPE_ALPHA {
                continue;
            }
            let dx = max_f((f64::from(x) - cx).abs(), (f64::from(x + 1) - cx).abs());
            let dy = max_f((f64::from(y) - cy).abs(), (f64::from(y + 1) - cy).abs());
            let along = max_f(dx, dy);
            let across = min_f(dx, dy);
            let slice = ((across.atan2(along) / (std::f64::consts::PI / 4.0) * SPREAD_BUCKETS as f64) as usize).min(SPREAD_BUCKETS - 1);
            spread[slice] = max_f(spread[slice], dx.hypot(dy) / half);
        }
    }
    spread
}

/// How far the icon's at least half-opaque pixels reach from center in
/// half-side units.
pub fn reach(img: &RgbaImage) -> f64 {
    spread(img).into_iter().fold(f64::NEG_INFINITY, max_f)
}

fn grid_box_coords(runs: &BTreeMap<i32, Run>, unit: f64) -> [i32; 4] {
    let b = box_of(runs, unit);
    [
        (b[0] / unit).round_ties_even() as i32,
        (b[1] / unit).round_ties_even() as i32,
        (b[2] / unit).round_ties_even() as i32,
        (b[3] / unit).round_ties_even() as i32,
    ]
}

struct CellCache<'a> {
    grid: &'a InkGrid,
    n: usize,
    cx: f64,
    cy: f64,
    half: f64,
    labs: HashMap<[u8; 3], [f64; 3]>,
    cells: HashMap<usize, PlateCell>,
}

impl CellCache<'_> {
    fn cell_of(&mut self, index: usize) -> PlateCell {
        if let Some(cell) = self.cells.get(&index) {
            return *cell;
        }
        let mut a = self.grid.alpha[index];
        if a == 0.0 {
            a = 1.0;
        }
        let k = 255.0 / a;
        let rgb_f = self.grid.rgb[index];
        let channel = |v: f64| (v * k).round_ties_even().clamp(0.0, 255.0) as u8;
        let rgb = [channel(rgb_f[0]), channel(rgb_f[1]), channel(rgb_f[2])];
        let lab = *self.labs.entry(rgb).or_insert_with(|| color::rgb_to_lab(rgb));
        let n = self.n;
        let cell = PlateCell {
            index,
            x: ((index % n) as f64 - self.cx) / self.half,
            y: ((index / n) as f64 - self.cy) / self.half,
            rgb,
            lab,
        };
        *self.cells.entry(index).or_insert(cell)
    }
}

/// Detects and returns the backing plate under `grid`, if the art has one.
pub fn find_plate(grid: &InkGrid) -> Option<Plate> {
    let cells = grid.n.checked_mul(grid.n);
    if grid.n < 2 || Some(grid.alpha.len()) != cells || Some(grid.rgb.len()) != cells {
        return None;
    }
    let n = grid.n;
    let unit = color::CANVAS / n as f64;
    let flags: Vec<bool> = grid.alpha.iter().map(|&a| a >= INK_ALPHA).collect();
    let drawn = runs_of(&flags, n);
    if drawn.is_empty() {
        return None;
    }
    let [x0, y0, x1, y1] = grid_box_coords(&drawn, unit);
    if f64::from((x1 - x0).min(y1 - y0)) < PLATE_SPAN * n as f64 {
        return None;
    }
    let m = n / 2;
    let mut half_alpha = vec![0.0; m * m];
    for (i, value) in half_alpha.iter_mut().enumerate() {
        *value = grid.alpha[2 * (i / m) * n + 2 * (i % m)];
    }
    if band_fill(&half_alpha, m, [x0 / 2, y0 / 2, x1 / 2, y1 / 2]) < PLATE_BAND_FILL {
        return None;
    }
    let cx = f64::from(x0 + x1 - 1) / 2.0;
    let cy = f64::from(y0 + y1 - 1) / 2.0;
    let half = f64::from((x1 - x0 - 1).max(y1 - y0 - 1)) / 2.0;
    if half <= 0.0 {
        return None;
    }
    let depth = outline_depth(&flags, n, n);
    let mut cache = CellCache { grid, n, cx, cy, half, labs: HashMap::new(), cells: HashMap::new() };

    let mut sampled: Vec<usize> = Vec::new();
    let mut bands: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
    for (index, &inside) in flags.iter().enumerate() {
        if !inside || !index.is_multiple_of(2) || !(index / n).is_multiple_of(2) {
            continue;
        }
        sampled.push(index);
        if grid.alpha[index] >= PLATE_ALPHA {
            let deep = depth[index] / half;
            if PLATE_OUTER[0] < deep && deep <= PLATE_OUTER[1] {
                bands[0].push(index);
            } else if deep <= PLATE_RIM {
                bands[1].push(index);
            }
        }
    }
    let shape: Vec<PlateCell> = sampled.iter().map(|&index| cache.cell_of(index)).collect();
    for (kind, band_indices) in bands.iter().enumerate() {
        let band_cells: Vec<PlateCell> = band_indices.iter().map(|&index| cache.cell_of(index)).collect();
        let (plane, share, covered, rgb, ok) = read_band(&band_cells, &shape);
        if !ok {
            continue;
        }
        let cover_share = covered.len() as f64 / shape.len() as f64;
        if share > PLATE_BAND_SHARE[kind] && PLATE_ART_COVER[kind] < cover_share && cover_share < PLATE_MAX_COVER {
            let mut near_sampled = vec![false; n * n];
            for c in &covered {
                near_sampled[c.index] = true;
            }
            let near = |index: usize| -> bool {
                if !index.is_multiple_of(2) || !(index / n).is_multiple_of(2) {
                    cell_near_plane(&plane, &cache.cell_of(index))
                } else {
                    near_sampled[index]
                }
            };
            return plate_shape(grid, &flags, near, rgb);
        }
    }
    None
}

fn plate_shape(grid: &InkGrid, shape_flags: &[bool], mut near: impl FnMut(usize) -> bool, rgb: [u8; 3]) -> Option<Plate> {
    let n = grid.n;
    let unit = color::CANVAS / n as f64;
    let mut cells = vec![false; n * n];
    for row in 0..n as i32 {
        let start = row as usize * n;
        let mut first = -1i32;
        for col in 0..n as i32 {
            if shape_flags[start + col as usize] && near(start + col as usize) {
                first = col;
                break;
            }
        }
        if first < 0 {
            continue;
        }
        let mut last = first;
        for col in (first..n as i32).rev() {
            if shape_flags[start + col as usize] && near(start + col as usize) {
                last = col;
                break;
            }
        }
        let from = start + first as usize;
        let to = start + last as usize + 1;
        cells[from..to].copy_from_slice(&shape_flags[from..to]);
    }
    let rows = runs_of(&cells, n);
    if rows.is_empty() {
        return None;
    }
    let raw_box = box_of(&rows, unit);
    let [x0, y0, x1, y1] = grid_box_coords(&rows, unit);
    if f64::from((x1 - x0).min(y1 - y0)) < PLATE_SPAN * n as f64 {
        return None;
    }
    let mut solid = 0i32;
    for row in y0..y1 {
        if let Some(r) = rows.get(&row)
            && r.count == r.last - r.first + 1
        {
            solid += 1;
        }
    }
    let mut area = 0i32;
    for r in rows.values() {
        area += r.count;
    }
    if f64::from(solid) < PLATE_SOLID * f64::from(y1 - y0) || f64::from(area) < PLATE_FILL * f64::from((x1 - x0) * (y1 - y0)) {
        return None;
    }

    let mut band = vec![false; n * n];
    for (&row, r) in &rows {
        for col in r.first.max(0)..(r.first + PLATE_BAND).min(n as i32) {
            band[row as usize * n + col as usize] = true;
        }
        for col in r.last.saturating_sub(PLATE_BAND - 1)..=r.last.min(n as i32 - 1) {
            band[row as usize * n + col as usize] = true;
        }
    }
    for col in x0..x1 {
        let mut top = -1i32;
        for row in 0..n as i32 {
            if cells[row as usize * n + col as usize] {
                top = row;
                break;
            }
        }
        if top < 0 {
            continue;
        }
        let mut bottom = -1i32;
        for row in (top..n as i32).rev() {
            if cells[row as usize * n + col as usize] {
                bottom = row;
                break;
            }
        }
        for row in top.max(0)..(top + PLATE_BAND).min(n as i32) {
            band[row as usize * n + col as usize] = true;
        }
        for row in bottom.saturating_sub(PLATE_BAND - 1)..=bottom.min(n as i32 - 1) {
            band[row as usize * n + col as usize] = true;
        }
    }

    let mut marked = vec![false; n * n];
    let mut mark_count = 0i32;
    let mut row = y0 - (y0 % 2);
    while row < y1 {
        if let Some(r) = rows.get(&row) {
            let mut col = r.first + (r.first % 2);
            while col <= r.last {
                let idx = row as usize * n + col as usize;
                if cells[idx] && !band[idx] && !near(idx) {
                    for dr in 0..2 {
                        if row + dr >= n as i32 {
                            break;
                        }
                        for dc in 0..2 {
                            if col + dc >= n as i32 {
                                break;
                            }
                            let b_idx = (row + dr) as usize * n + (col + dc) as usize;
                            if !marked[b_idx] {
                                marked[b_idx] = true;
                                mark_count += 1;
                            }
                        }
                    }
                }
                col += 2;
            }
        }
        row += 2;
    }
    if f64::from(mark_count) < PLATE_MARK * f64::from(area) {
        return None;
    }
    let cover = f64::from(area) / f64::from((x1 - x0) * (y1 - y0));
    Some(Plate {
        box_: raw_box,
        cover,
        runs: rows,
        marks: runs_of(&marked, n),
        color: color::to_hex(rgb),
        n,
        places: -1,
        cells_bits: Vec::new(),
        edge: OnceLock::new(),
        mark: OnceLock::new(),
        cells: OnceLock::from(cells),
    })
}
