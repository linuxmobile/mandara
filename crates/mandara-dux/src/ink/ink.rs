//! Ink measurement: the drawn bounding box, fill cover, center of ink, row
//! runs, backing plate and cached optical placements of vendor art.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

use base64::Engine as _;

use crate::color::CANVAS;
use crate::error::{DuxError, Result};
use crate::raster::InkGrid;

use super::constants::*;
use super::fit::{FitEntry, FitKey};
use super::plate::{box_of, find_plate, pack_cells, pack_runs, run_edge, runs_of, unpack_runs};

/// Vendor art measured on the 64 × 64 canvas.
pub struct Ink {
    pub box_: [f64; 4],
    pub cover: f64,
    pub center: Point,
    pub runs: BTreeMap<i32, Run>,
    pub unit: f64,
    pub plate: Option<super::plate::Plate>,
    pub reliable: bool,
    pub(super) places: i32,
    edge: OnceLock<Vec<Point>>,
    pub(super) fits: Mutex<HashMap<FitKey, FitEntry>>,
}

impl Ink {
    /// Measures `grid`, or skips with `no-ink` when nothing is drawn.
    pub fn new(grid: &InkGrid) -> Result<Self> {
        if grid.n == 0 || grid.alpha.len() != grid.n.saturating_mul(grid.n) {
            return Err(DuxError::skip("no-ink"));
        }
        let n = grid.n;
        let unit = CANVAS / n as f64;
        let flags: Vec<bool> = grid.alpha.iter().map(|&a| a >= INK_ALPHA).collect();
        let runs = runs_of(&flags, n);
        if runs.is_empty() {
            return Err(DuxError::skip("no-ink"));
        }
        let box_ = box_of(&runs, unit);
        let (mut weight, mut wx, mut wy) = (0.0, 0.0, 0.0);
        for (index, &a) in grid.alpha.iter().enumerate() {
            if a >= INK_FAINT {
                weight += a;
                wx += a * ((index % n) as f64 + 0.5);
                wy += a * ((index / n) as f64 + 0.5);
            }
        }
        let area = (box_[2] - box_[0]) * (box_[3] - box_[1]) / unit / unit;
        let cover = min_f(1.0, weight / area);
        let center = [wx / weight * unit, wy / weight * unit];
        Ok(Self {
            box_,
            cover,
            center,
            runs,
            unit,
            plate: find_plate(grid),
            reliable: grid.reliable,
            places: -1,
            edge: OnceLock::new(),
            fits: Mutex::new(HashMap::new()),
        })
    }

    /// The outer corner points of the ink's drawn runs in canvas units.
    pub fn edge(&self) -> &[Point] {
        self.edge.get_or_init(|| run_edge(&self.runs, self.unit, self.places))
    }

    /// The measurements as JSON-ready data, rounded the way the cache stores them.
    pub fn dump(&self) -> InkData {
        let mut data = InkData {
            box_: round_box3(self.box_),
            cover: round4(self.cover),
            center: [round3(self.center[0]), round3(self.center[1])],
            runs: pack_runs(&self.runs, INK_GRID_SIZE),
            reliable: None,
            plate: None,
        };
        if !self.reliable {
            data.reliable = Some(false);
        }
        if let Some(plate) = &self.plate {
            let bits = if !plate.cells_bits.is_empty() { plate.cells_bits.clone() } else { pack_cells(plate.cells()) };
            data.plate = Some(PlateData {
                box_: round_box3(plate.box_),
                cover: round4(plate.cover),
                color: plate.color.clone(),
                runs: pack_runs(&plate.runs, INK_GRID_SIZE),
                marks: pack_runs(&plate.marks, INK_GRID_SIZE),
                cells: base64::engine::general_purpose::STANDARD.encode(&bits),
            });
        }
        data
    }
}

/// Rounds to `places` decimals, turning negative zero into zero.
pub(super) fn round_to(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    let rounded = (value * scale).round() / scale;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn round3(value: f64) -> f64 {
    round_to(value, 3)
}

fn round4(value: f64) -> f64 {
    round_to(value, 4)
}

fn round_box3(box_: [f64; 4]) -> [f64; 4] {
    [round3(box_[0]), round3(box_[1]), round3(box_[2]), round3(box_[3])]
}

fn finite_floats(values: &[f64]) -> bool {
    values.iter().all(|value| value.is_finite())
}

/// Rebuilds an [`Ink`] from serialized data, validating runs and plate cells.
pub fn load_ink(data: InkData) -> Result<Ink> {
    if !finite_floats(&[data.box_[0], data.box_[1], data.box_[2], data.box_[3], data.cover, data.center[0], data.center[1]]) {
        return Err(DuxError::build("ink: non-finite measurement"));
    }
    if data.box_[2] <= data.box_[0] || data.box_[3] <= data.box_[1] || data.cover < 0.0 {
        return Err(DuxError::build("ink: invalid box or cover"));
    }
    let runs = unpack_runs(&data.runs, INK_GRID_SIZE)?;
    if runs.is_empty() {
        return Err(DuxError::build("ink: empty runs"));
    }
    let reliable = data.reliable.unwrap_or(true);
    let mut ink = Ink {
        box_: data.box_,
        cover: data.cover,
        center: data.center,
        runs,
        unit: CANVAS / INK_GRID_SIZE as f64,
        plate: None,
        reliable,
        places: 3,
        edge: OnceLock::new(),
        fits: Mutex::new(HashMap::new()),
    };
    if let Some(plate_data) = data.plate {
        if !finite_floats(&[plate_data.box_[0], plate_data.box_[1], plate_data.box_[2], plate_data.box_[3], plate_data.cover]) {
            return Err(DuxError::build("plate: non-finite measurement"));
        }
        if plate_data.box_[2] <= plate_data.box_[0] || plate_data.box_[3] <= plate_data.box_[1] || plate_data.cover < 0.0 || plate_data.color.is_empty() {
            return Err(DuxError::build("plate: invalid box, cover, or color"));
        }
        if plate_data.cells.contains('\r') || plate_data.cells.contains('\n') {
            return Err(DuxError::build("plate cells: invalid base64"));
        }
        let cell_bytes = base64::engine::general_purpose::STANDARD
            .decode(&plate_data.cells)
            .map_err(|e| DuxError::build(format!("plate cells: {e}")))?;
        let count = INK_GRID_SIZE * INK_GRID_SIZE;
        if cell_bytes.len() != count / 8 + 1 || (cell_bytes[0] >> (count % 8)) != 0 {
            return Err(DuxError::build("plate cells: invalid length or overflow bits"));
        }
        let runs = unpack_runs(&plate_data.runs, INK_GRID_SIZE)?;
        let marks = unpack_runs(&plate_data.marks, INK_GRID_SIZE)?;
        ink.plate = Some(super::plate::Plate::loaded(plate_data.box_, plate_data.cover, runs, marks, plate_data.color, INK_GRID_SIZE, 3, cell_bytes));
    }
    Ok(ink)
}

/// Whether two measurements share matching row outlines and plate boxes
/// within [`SMALL_ALIKE_SLACK`].
pub fn same_outline(a: Option<&Ink>, b: Option<&Ink>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return false };
    if a.plate.is_some() != b.plate.is_some() || a.unit != b.unit {
        return false;
    }
    let slack = SMALL_ALIKE_SLACK;
    if let (Some(pa), Some(pb)) = (&a.plate, &b.plate) {
        for i in 0..4 {
            if (pa.box_[i] - pb.box_[i]).abs() > f64::from(slack) * a.unit {
                return false;
            }
        }
    }
    let covered = |one: &BTreeMap<i32, Run>, other: &BTreeMap<i32, Run>| -> bool {
        for (&row, r) in one {
            let mut found = false;
            let (mut min_first, mut max_last) = (0, 0);
            for cand in row - slack..=row + slack {
                if let Some(o) = other.get(&cand) {
                    let first_seen = !found;
                    found = true;
                    min_first = if first_seen { o.first } else { min_first.min(o.first) };
                    max_last = if first_seen { o.last } else { max_last.max(o.last) };
                }
            }
            if !found || r.first < min_first - slack || r.last > max_last + slack {
                return false;
            }
        }
        true
    };
    covered(&a.runs, &b.runs) && covered(&b.runs, &a.runs)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};

    use super::*;
    use crate::assets::Assets;
    use crate::color::{self, Slot, Tile};
    use crate::ink::fit::*;
    use crate::raster::InkGrid;
    use crate::template::{self, Templates};

    fn rgba_grid(size: u32, paint: impl Fn(i32, i32) -> [u8; 4]) -> InkGrid {
        let mut pix = Vec::with_capacity((size * size * 4) as usize);
        for y in 0..size as i32 {
            for x in 0..size as i32 {
                pix.extend_from_slice(&paint(x, y));
            }
        }
        let png = crate::raster::encode_png(size, size, &pix).expect("encode png");
        let raster = crate::raster::decode_raster(&png).expect("decode raster");
        crate::raster::raster_grid(&raster)
    }

    fn rounded(x: i32, y: i32, size: i32, inset: f64, radius: f64) -> bool {
        let (x, y, size) = (f64::from(x), f64::from(y), f64::from(size));
        if x < inset || x >= size - inset || y < inset || y >= size - inset {
            return false;
        }
        let lo = inset + radius;
        let hi = size - inset - radius;
        let (px, py) = (x + 0.5, y + 0.5);
        let cx = px.clamp(lo, hi);
        let cy = py.clamp(lo, hi);
        (px - cx).hypot(py - cy) <= radius
    }

    fn plated_paint(size: i32, plate: [u8; 4], mark: [u8; 4], half: f64, inset: f64) -> impl Fn(i32, i32) -> [u8; 4] {
        move |x, y| {
            if !rounded(x, y, size, inset, 12.0) {
                return [0, 0, 0, 0];
            }
            if (f64::from(x) + 0.5 - f64::from(size) / 2.0).abs() <= half && (f64::from(y) + 0.5 - f64::from(size) / 2.0).abs() <= half {
                return mark;
            }
            plate
        }
    }

    fn parse_transform(content: &str) -> (f64, f64, f64) {
        let start = content.find("translate(").expect("translate") + "translate(".len();
        let rest = &content[start..];
        let end = rest.find(')').expect("translate end");
        let mut nums = rest[..end].split_whitespace().map(|n| n.parse::<f64>().expect("number"));
        let tx = nums.next().expect("tx");
        let ty = nums.next().expect("ty");
        let rest = &rest[end + 1..];
        let start = rest.find("scale(").expect("scale") + "scale(".len();
        let rest = &rest[start..];
        let end = rest.find(')').expect("scale end");
        let scale = rest[..end].parse::<f64>().expect("scale value");
        (tx, ty, scale)
    }

    fn make_hexagon_template(r: f64) -> String {
        let mut pts = Vec::new();
        for k in 0..6 {
            let ang = k as f64 * std::f64::consts::PI / 3.0;
            pts.push(format!("{:.4},{:.4}", 32.0 + r * ang.cos(), 32.0 + r * ang.sin()));
        }
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 64 64"><polygon points="{}" fill="@tile"/>@content</svg>"#,
            pts.join(" ")
        )
    }

    fn make_template_with_text(shape: &str, svg_text: &str) -> (Templates, Vec<f64>) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("mandara-dux-ink-{}-{id}", std::process::id()));
        let tmpl_dir = dir.join("src/templates");
        std::fs::create_dir_all(&tmpl_dir).expect("template dir");
        std::fs::write(tmpl_dir.join(format!("{shape}.svg")), svg_text).expect("template file");
        let assets = Assets::from_dir(dir.clone());
        let tmpls = Templates::new(&assets, shape, false).expect("templates");
        let outliner: &dyn Fn(&str) -> Result<(Vec<Vec<[f64; 2]>>, bool)> = &crate::svg::markup_outlines;
        let zone = tile_zone(tmpls.text(), Some(outliner));
        std::fs::remove_dir_all(&dir).ok();
        (tmpls, zone)
    }

    fn load_shipped_template(shape: &str) -> (Templates, Vec<f64>) {
        let assets = Assets::from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"));
        let tmpls = Templates::new(&assets, shape, false).expect("templates");
        let outliner: &dyn Fn(&str) -> Result<(Vec<Vec<[f64; 2]>>, bool)> = &crate::svg::markup_outlines;
        let zone = tile_zone(tmpls.text(), Some(outliner));
        (tmpls, zone)
    }

    #[test]
    fn ink_disc_and_empty_grid() {
        let grid = rgba_grid(64, |x, y| {
            if (f64::from(x) + 0.5 - 32.0).hypot(f64::from(y) + 0.5 - 32.0) <= 30.0 {
                [0, 0, 0, 255]
            } else {
                [0, 0, 0, 0]
            }
        });
        let ink = Ink::new(&grid).expect("disc ink");
        assert!((ink.cover - std::f64::consts::PI / 4.0).abs() <= 0.03, "disc cover = {}", ink.cover);
        assert!((ink.center[0] - 32.0).abs() <= 0.5 && (ink.center[1] - 32.0).abs() <= 0.5, "disc center = {:?}", ink.center);
        let want_box = [2.0, 2.0, 62.0, 62.0];
        for (i, want) in want_box.into_iter().enumerate() {
            assert!((ink.box_[i] - want).abs() <= 1.0, "disc box[{i}] = {}", ink.box_[i]);
        }
        assert!(ink.reliable);
        assert!(!ink.edge().is_empty());

        // Empty or faint-only grids skip with "no-ink".
        let empty = InkGrid::new(INK_GRID_SIZE);
        let Err(err) = Ink::new(&empty) else { panic!("expected no-ink for empty grid") };
        assert_eq!(err.skip_reason(), Some("no-ink"));
        let malformed = InkGrid { n: 0, reliable: true, alpha: Vec::new(), rgb: Vec::new() };
        assert!(Ink::new(&malformed).is_err());

        // Sub-alpha cells below INK_ALPHA are skipped even if above INK_FAINT.
        let mut faint = InkGrid::new(INK_GRID_SIZE);
        faint.alpha[0] = INK_ALPHA - 0.01;
        assert!(Ink::new(&faint).is_err());
    }

    #[test]
    fn optical_fit_behaviors() {
        let (squircle_tmpl, squircle_zone) = load_shipped_template("squircle");
        let (circle_tmpl, circle_zone) = load_shipped_template("circle");
        let (rounded_tmpl, rounded_zone) = load_shipped_template("rounded");
        let (hex_tmpl, hex_zone) = make_template_with_text("hexagon", &make_hexagon_template(31.0));

        let slot = Slot::new(0.09, [0.0, 0.0]).expect("slot");

        let square_ink = Ink::new(&rgba_grid(64, |x, y| {
            if (2..62).contains(&x) && (2..62).contains(&y) {
                [200, 30, 30, 255]
            } else {
                [0, 0, 0, 0]
            }
        }))
        .expect("square ink");
        let (dense, how) = fit_vendor("<g/>", Some(&square_ink), slot, None, Some(&squircle_tmpl), &squircle_zone, "color", true, true, None);
        assert_eq!(how, "optical");
        assert_eq!(dense, r#"<g transform="translate(3.2974 3.2974) scale(0.896956)"><g/></g>"#);
        let (_, _, sc) = parse_transform(&dense);
        assert!(sc < 0.95, "dense square scale = {sc}");

        let bar_ink = Ink::new(&rgba_grid(64, |x, y| {
            if (2..62).contains(&x) && (28..36).contains(&y) && x % 6 < 3 {
                [30, 30, 200, 255]
            } else {
                [0, 0, 0, 0]
            }
        }))
        .expect("bar ink");
        let (thin, how) = fit_vendor("<g/>", Some(&bar_ink), slot, None, Some(&squircle_tmpl), &squircle_zone, "color", true, true, None);
        assert_eq!(how, "optical");
        assert_eq!(thin, r#"<g transform="translate(-4.2758 -4.0364) scale(1.126137)"><g/></g>"#);
        let (_, _, sc) = parse_transform(&thin);
        assert!(sc > 1.0, "thin bar scale = {sc}");

        // Marks stay inside every tile shape.
        let wide_ink = Ink::new(&rgba_grid(64, |x, y| {
            if (22..42).contains(&y) && (x / 4) % 2 != 0 {
                [0, 0, 0, 255]
            } else {
                [0, 0, 0, 0]
            }
        }))
        .expect("wide ink");
        let wide_slot = Slot::new(0.18, [0.0, 0.0]).expect("wide slot");
        let shapes: [(&str, &Templates, &[f64]); 4] = [
            ("squircle", &squircle_tmpl, squircle_zone.as_slice()),
            ("circle", &circle_tmpl, circle_zone.as_slice()),
            ("rounded", &rounded_tmpl, rounded_zone.as_slice()),
            ("hexagon", &hex_tmpl, hex_zone.as_slice()),
        ];
        for (name, tmpl, zone) in shapes {
            let (content, _) = fit_vendor("<g/>", Some(&wide_ink), wide_slot, None, Some(tmpl), zone, "color", true, true, None);
            let (tx, ty, sc) = parse_transform(&content);
            let k = wide_slot.size / color::CANVAS;
            for &p in wide_ink.edge() {
                let x = tx + sc * (wide_slot.x + k * p[0]);
                let y = ty + sc * (wide_slot.y + k * p[1]);
                let (dx, dy) = (x - 32.0, y - 32.0);
                let got = dx.hypot(dy);
                let limit = zone_radius(zone, dx, dy) - OPTICAL_MARGIN + 1e-3;
                assert!(got <= limit, "{name}: placed edge point ({x:.2}, {y:.2}) dist {got:.4} > limit {limit:.4}");
            }
            let (_, _, _, outline) = optical_fit(&wide_ink, wide_slot, None, zone);
            for p in outline {
                let (dx, dy) = (p[0] - 32.0, p[1] - 32.0);
                let got = dx.hypot(dy);
                let limit = zone_radius(zone, dx, dy) - OPTICAL_MARGIN + 1e-6;
                assert!(got <= limit, "{name}: outline point ({:.2}, {:.2}) dist {got:.4} > limit {limit:.4}", p[0], p[1]);
            }
        }

        // Off-center ink moves toward the middle, clamped by OPTICAL_SHIFT.
        let wedge_ink = Ink::new(&rgba_grid(64, |x, y| {
            if (8..56).contains(&x) && (8..56).contains(&y) && x < y {
                [0, 0, 0, 255]
            } else {
                [0, 0, 0, 0]
            }
        }))
        .expect("wedge ink");
        let (wedge_out, _) = fit_vendor("<g/>", Some(&wedge_ink), slot, None, Some(&squircle_tmpl), &squircle_zone, "color", true, true, None);
        assert_eq!(wedge_out, r#"<g transform="translate(-3.8326 -9.5715) scale(1.209439)"><g/></g>"#);
        let (tx, _, sc) = parse_transform(&wedge_out);
        let mid_x = tx + sc * (slot.x + slot.size / color::CANVAS * (wedge_ink.box_[0] + wedge_ink.box_[2]) / 2.0);
        assert!(mid_x > 32.0, "wedge midX = {mid_x}");
        assert!(mid_x - 32.0 <= OPTICAL_SHIFT * color::CANVAS * sc + 1e-6);

        // Switched off, absent, or unreliable ink is left alone.
        let (out, how) = fit_vendor("<g/>", None, slot, None, Some(&squircle_tmpl), &squircle_zone, "color", true, true, None);
        assert_eq!((out.as_str(), how), ("<g/>", "none"));
        let mut half_grid = rgba_grid(64, |x, _| if x > 20 { [0, 0, 0, 255] } else { [0, 0, 0, 0] });
        let half_ink = Ink::new(&half_grid).expect("half ink");
        let (out, how) = fit_vendor("<g/>", Some(&half_ink), slot, None, Some(&squircle_tmpl), &squircle_zone, "color", false, false, None);
        assert_eq!((out.as_str(), how), ("<g/>", "none"));
        half_grid.reliable = false;
        let unreliable_ink = Ink::new(&half_grid).expect("unreliable ink");
        let blue_tile = Tile { tile: "#0000ff".into(), ..Tile::default() };
        let (out, how) = fit_vendor("<g/>", Some(&unreliable_ink), slot, Some(&blue_tile), Some(&squircle_tmpl), &squircle_zone, "color", true, true, None);
        assert_eq!((out.as_str(), how), ("<g/>", "none"));

        // Reach keeps growing art without a plate.
        let no_plate_ink = Ink::new(&rgba_grid(64, |x, y| {
            if (f64::from(x) - 32.0).hypot(f64::from(y) - 32.0) < 28.0 {
                [9, 9, 9, 255]
            } else {
                [0, 0, 0, 0]
            }
        }))
        .expect("disc ink");
        assert!(no_plate_ink.plate.is_none());
        let reach_tile = Tile { tile: "#000000".into(), reach: 0.9, ..Tile::default() };
        let want_reach = template::grow("<g/>", template::reach_scale(0.9, slot, squircle_tmpl.inset(), false));
        let (out, how) = fit_vendor("<g/>", Some(&no_plate_ink), slot, Some(&reach_tile), Some(&squircle_tmpl), &squircle_zone, "color", true, true, None);
        assert_eq!((out.as_str(), how), (want_reach.as_str(), "reach"));

        // A ring keeps its width clear.
        let plain_tile = Tile { tile: "#333333".into(), ..Tile::default() };
        let plain = fit_vendor("<g/>", Some(&wide_ink), slot, Some(&plain_tile), Some(&squircle_tmpl), &squircle_zone, "color", true, true, None).0;
        let (_, _, plain_sc) = parse_transform(&plain);
        let ring_tile = Tile { tile: "#333333".into(), ring: "#ff0000".into(), ..Tile::default() };
        let ringed = fit_vendor("<g/>", Some(&wide_ink), slot, Some(&ring_tile), Some(&squircle_tmpl), &squircle_zone, "color", true, true, None).0;
        let (_, _, ring_sc) = parse_transform(&ringed);
        assert!(ring_sc < plain_sc, "ring scale {ring_sc} should be < plain scale {plain_sc}");
    }

    #[test]
    fn plate_detection_serialization_and_outline() {
        let plated_ink = Ink::new(&rgba_grid(64, plated_paint(64, [90, 90, 96, 255], [250, 250, 250, 255], 8.0, 4.0))).expect("plated ink");
        let plate = plated_ink.plate.as_ref().expect("detected plate");
        assert_eq!(plate.color, "#5a5a60");
        for (i, want) in [4.0, 4.0, 60.0, 60.0].into_iter().enumerate() {
            assert!((plate.box_[i] - want).abs() <= 1.0, "plate box[{i}] = {}", plate.box_[i]);
        }
        assert!(!plate.mark().is_empty() && !plate.edge().is_empty());

        // The dump preserves plate cells, color, box, edge and reliable flag.
        let dumped = plated_ink.dump();
        assert_eq!(dumped.box_, [4.0, 4.0, 60.0, 60.0]);
        assert_eq!(dumped.cover, 0.9592);
        assert_eq!(dumped.center, [32.0, 32.0]);
        let plate_data = dumped.plate.as_ref().expect("plate data");
        assert_eq!(plate_data.box_, [4.0, 4.0, 60.0, 60.0]);
        assert_eq!(plate_data.cover, 0.9637);
        assert_eq!(plate_data.cells.len(), 1540);
        assert_eq!(plate_data.runs.len(), 256);
        assert!(dumped.runs.starts_with("AAAAAAAAAAAAAAAAE00PUQ9RDVMMVAxU"), "plated runs prefix = {}", &dumped.runs[..32]);
        assert_eq!(dumped.reliable, None);
        let raw_json = dumped.to_json_string();
        assert!(!raw_json.contains("\"reliable\""), "JSON unexpectedly contains reliable when true: {raw_json}");
        let decoded_data = InkData::from_json_str(&raw_json).expect("decode ink data");
        let back = load_ink(decoded_data).expect("load ink");
        assert!(back.reliable);
        let back_plate = back.plate.as_ref().expect("back plate");
        assert_eq!(back_plate.color, plate.color);
        assert_eq!(back_plate.cells().len(), plate.cells().len());
        for (i, want) in plate.cells().iter().enumerate() {
            assert_eq!(back_plate.cells()[i], *want, "cells[{i}]");
        }
        assert_eq!(back.edge().len(), plated_ink.edge().len());
        assert_eq!(back_plate.mark().len(), plate.mark().len());
        // Covers agrees with Cells on the loaded plate.
        assert!(back_plate.covers(32.0, 32.0));
        assert!(!back_plate.covers(1.0, 1.0));
        assert!(!back_plate.covers(-1.0, 32.0));
        assert!(!back_plate.covers(65.0, 32.0));
        assert!(same_outline(Some(&plated_ink), Some(&back)));

        // Unreliable ink round-trips as "reliable":false.
        let mut unrel_grid = rgba_grid(64, |x, y| {
            if (10..54).contains(&x) && (10..54).contains(&y) {
                [0, 0, 255, 255]
            } else {
                [0, 0, 0, 0]
            }
        });
        unrel_grid.reliable = false;
        let unrel_ink = Ink::new(&unrel_grid).expect("unreliable ink");
        let unrel_json = unrel_ink.dump().to_json_string();
        assert!(unrel_json.contains("\"reliable\":false"), "expected reliable:false in {unrel_json}");
        let unrel_data = InkData::from_json_str(&unrel_json).expect("decode unreliable");
        let unrel_back = load_ink(unrel_data).expect("load unreliable");
        assert!(!unrel_back.reliable);

        // A shaded bezel is one plate (plane fit across L*).
        let bezel_ink = Ink::new(&rgba_grid(64, |x, y| {
            let shade = (150 + y) as u8;
            plated_paint(64, [shade, shade, shade, 255], [20, 40, 200, 255], 8.0, 4.0)(x, y)
        }))
        .expect("bezel ink");
        assert!(bezel_ink.plate.is_some());

        // A rim around the plate is not its color.
        let ringed_ink = Ink::new(&rgba_grid(64, |x, y| {
            let d = (f64::from(x) + 0.5 - 32.0).hypot(f64::from(y) + 0.5 - 32.0);
            if d > 30.0 {
                [0, 0, 0, 0]
            } else if d > 27.0 {
                [246, 248, 250, 255]
            } else if d < 10.0 {
                [240, 240, 240, 255]
            } else {
                [37, 41, 46, 255]
            }
        }))
        .expect("ringed ink");
        let ringed_plate = ringed_ink.plate.as_ref().expect("ringed plate");
        assert_eq!(ringed_plate.color, "#25292e");
        assert!(ringed_plate.covers(32.0, 32.0 - 24.0));
        assert!(!ringed_plate.covers(32.0, 32.0 - 28.6));

        // A frame around a multi-color face is detected via the rim band.
        let framed_ink = Ink::new(&rgba_grid(64, |x, y| {
            if !rounded(x, y, 64, 4.0, 10.0) {
                return [0, 0, 0, 0];
            }
            if !rounded(x, y, 64, 10.0, 4.0) {
                return [181, 181, 181, 255];
            }
            [((x * 37) % 256) as u8, ((y * 91) % 256) as u8, (((x + y) * 53) % 256) as u8, 255]
        }))
        .expect("framed ink");
        assert_eq!(framed_ink.plate.as_ref().expect("framed plate").color, "#b5b5b5");

        // Logos that are not plates.
        let non_plates: [(&str, Box<dyn Fn(i32, i32) -> [u8; 4]>); 4] = [
            ("plain", Box::new(plated_paint(64, [90, 90, 96, 255], [90, 90, 96, 255], 8.0, 4.0))),
            (
                "quadrants",
                Box::new(|x, y| {
                    if !rounded(x, y, 64, 4.0, 12.0) {
                        return [0, 0, 0, 0];
                    }
                    if (f64::from(x) - 32.0).hypot(f64::from(y) - 32.0) <= 9.0 {
                        return [255, 255, 255, 255];
                    }
                    let colors = [[230, 40, 40, 255], [40, 180, 60, 255], [250, 200, 30, 255], [40, 90, 230, 255]];
                    let mut idx = 0;
                    if x >= 32 {
                        idx += 1;
                    }
                    if y >= 32 {
                        idx += 2;
                    }
                    colors[idx]
                }),
            ),
            (
                "small",
                Box::new(|x, y| {
                    if (8..56).contains(&x) && (8..56).contains(&y) {
                        plated_paint(64, [90, 90, 96, 255], [250, 250, 250, 255], 8.0, 4.0)(x * 2 - 16, y * 2 - 16)
                    } else {
                        [0, 0, 0, 0]
                    }
                }),
            ),
            (
                "outline",
                Box::new(|x, y| {
                    if rounded(x, y, 64, 4.0, 12.0) && !rounded(x, y, 64, 10.0, 6.0) {
                        [0, 0, 0, 255]
                    } else {
                        [0, 0, 0, 0]
                    }
                }),
            ),
        ];
        for (name, paint) in non_plates {
            let got = Ink::new(&rgba_grid(64, paint)).expect("non-plate ink");
            assert!(got.plate.is_none(), "{name}: expected no plate");
        }

        // SameOutline: plate vs non-plate, shifted within slack, shifted beyond.
        assert!(!same_outline(Some(&plated_ink), Some(&unrel_ink)));
        let shifted_within = Ink::new(&rgba_grid(64, |x, y| {
            if (11..55).contains(&x) && (10..54).contains(&y) {
                [0, 0, 255, 255]
            } else {
                [0, 0, 0, 0]
            }
        }))
        .expect("shifted ink");
        assert!(same_outline(Some(&unrel_ink), Some(&shifted_within)));
        let shifted_far = Ink::new(&rgba_grid(64, |x, y| {
            if (16..60).contains(&x) && (10..54).contains(&y) {
                [0, 0, 255, 255]
            } else {
                [0, 0, 0, 0]
            }
        }))
        .expect("far ink");
        assert!(!same_outline(Some(&unrel_ink), Some(&shifted_far)));
    }

    #[test]
    fn load_ink_validation_errors() {
        let plated_ink = Ink::new(&rgba_grid(64, plated_paint(64, [90, 90, 96, 255], [250, 250, 250, 255], 8.0, 4.0))).expect("plated ink");
        let valid = plated_ink.dump();

        // A JSON box of the wrong type fails to decode.
        assert!(InkData::from_json_str(r#"{"box":"bad"}"#).is_err());

        let cases: [(&str, Box<dyn Fn(&mut InkData)>); 13] = [
            ("bad runs base64", Box::new(|d| d.runs = "not-base64!".to_string())),
            (
                "runs with newline",
                Box::new(|d| {
                    d.runs.insert(10, '\n');
                }),
            ),
            ("wrong runs length", Box::new(|d| d.runs = base64::engine::general_purpose::STANDARD.encode([1u8, 2]))),
            (
                "invalid run span",
                Box::new(|d| {
                    let mut raw = vec![0u8; 2 * INK_GRID_SIZE];
                    raw[0] = 10;
                    raw[1] = 5; // first >= end
                    d.runs = base64::engine::general_purpose::STANDARD.encode(raw);
                }),
            ),
            (
                "empty runs",
                Box::new(|d| d.runs = base64::engine::general_purpose::STANDARD.encode(vec![0u8; 2 * INK_GRID_SIZE])),
            ),
            ("inverted box", Box::new(|d| d.box_ = [10.0, 10.0, 10.0, 20.0])),
            ("negative cover", Box::new(|d| d.cover = -0.1)),
            ("nan center", Box::new(|d| d.center[0] = f64::NAN)),
            (
                "bad plate cells length",
                Box::new(|d| d.plate.as_mut().expect("plate").cells = base64::engine::general_purpose::STANDARD.encode([0u8, 1])),
            ),
            (
                "overflow bit in plate cells",
                Box::new(|d| {
                    let plate = d.plate.as_mut().expect("plate");
                    let mut raw = base64::engine::general_purpose::STANDARD.decode(&plate.cells).expect("cells");
                    raw[0] = 1; // bit >= 9216 set!
                    plate.cells = base64::engine::general_purpose::STANDARD.encode(raw);
                }),
            ),
            ("bad plate runs", Box::new(|d| d.plate.as_mut().expect("plate").runs = "bad".to_string())),
            ("bad plate marks", Box::new(|d| d.plate.as_mut().expect("plate").marks = "bad".to_string())),
            ("empty plate color", Box::new(|d| d.plate.as_mut().expect("plate").color.clear())),
        ];

        for (name, mutate) in cases {
            let mut data = valid.clone();
            mutate(&mut data);
            assert!(load_ink(data).is_err(), "{name}: expected a load error");
        }
    }

    #[test]
    fn bleed_mark_and_small_growth() {
        let (squircle_tmpl, squircle_zone) = load_shipped_template("squircle");
        let (circle_tmpl, circle_zone) = load_shipped_template("circle");
        let (hex_tmpl, hex_zone) = make_template_with_text("hexagon", &make_hexagon_template(31.0));

        let slot = Slot::new(0.09, [0.0, 0.0]).expect("slot");

        let plated_ink = Ink::new(&rgba_grid(64, plated_paint(64, [90, 90, 96, 255], [250, 250, 250, 255], 8.0, 4.0))).expect("plated ink");
        let plated_plate = plated_ink.plate.as_ref().expect("plate");
        for tile in [Tile { tile: "#5a5a60".into(), reach: 1.3, ..Tile::default() }, Tile { tile: "#223344".into(), ..Tile::default() }] {
            let (content, how) = fit_vendor("<g/>", Some(&plated_ink), slot, Some(&tile), Some(&squircle_tmpl), &squircle_zone, "color", true, true, None);
            assert_eq!(how, "bleed", "tile {tile:?}");
            let needle = format!(r#"mask="url(#{BLEED_ID})""#);
            assert!(content.contains(needle.as_str()), "missing bleed mask in {content}");
            let (tx, ty, sc) = parse_transform(&content);
            let k = slot.size / color::CANVAS;
            for degree in (0..360).step_by(3) {
                let r = squircle_zone[degree];
                let rad = degree as f64 * std::f64::consts::PI / 180.0;
                let x = 32.0 + r * rad.cos();
                let y = 32.0 + r * rad.sin();
                let px = ((x - tx) / sc - slot.x) / k;
                let py = ((y - ty) / sc - slot.y) / k;
                assert!(plated_plate.covers(px, py), "degree {degree} mapped ({px:.2}, {py:.2}) outside plate");
            }
        }

        // No bleed on the theme tile, a ring tile, the tinted style, or with
        // bleed off.
        let no_bleed: [(Option<Tile>, &str, bool); 4] = [
            (None, "color", true),
            (Some(Tile { tile: "#223344".into(), ring: "#ff0000".into(), ..Tile::default() }), "color", true),
            (Some(Tile { tile: "#223344".into(), ..Tile::default() }), "tinted", true),
            (Some(Tile { tile: "#223344".into(), ..Tile::default() }), "color", false),
        ];
        for (tile, style, bleed) in no_bleed {
            let (content, how) = fit_vendor("<g/>", Some(&plated_ink), slot, tile.as_ref(), Some(&squircle_tmpl), &squircle_zone, style, true, bleed, None);
            assert_eq!(how, "plate", "case {tile:?} {style} {bleed}");
            assert!(!content.contains(BLEED_ID), "case {tile:?} unexpectedly contains BLEED_ID");
        }

        // Plates on the theme tile share one margin.
        let (content, how) = fit_vendor("<g/>", Some(&plated_ink), slot, None, Some(&squircle_tmpl), &squircle_zone, "color", true, true, None);
        assert_eq!((content.as_str(), how), (r#"<g transform="translate(0.9618 0.9618) scale(0.969944)"><g/></g>"#, "plate"));
        let bigger_ink = Ink::new(&rgba_grid(64, plated_paint(64, [90, 90, 96, 255], [250, 250, 250, 255], 8.0, 0.0))).expect("bigger ink");
        let mut plate_widths = [0.0f64; 2];
        for (i, p_ink) in [&plated_ink, &bigger_ink].into_iter().enumerate() {
            let (content, _) = fit_vendor("<g/>", Some(p_ink), slot, None, Some(&squircle_tmpl), &squircle_zone, "color", true, true, None);
            let (_, _, sc) = parse_transform(&content);
            let plate = p_ink.plate.as_ref().expect("plate");
            plate_widths[i] = sc * (plate.box_[2] - plate.box_[0]) * slot.size / color::CANVAS;
        }
        assert!((plate_widths[0] - plate_widths[1]).abs() <= 0.6, "plate widths {:?} differ by more than 0.6", plate_widths);

        // A round plate on a squircle tile keeps its reach; on a circle tile
        // it bleeds.
        let disc_plate_ink = Ink::new(&rgba_grid(64, |x, y| {
            let d = (f64::from(x) + 0.5 - 32.0).hypot(f64::from(y) + 0.5 - 32.0);
            if d <= 6.0 {
                [10, 10, 10, 255]
            } else if d <= 30.0 {
                [30, 200, 90, 255]
            } else {
                [0, 0, 0, 0]
            }
        }))
        .expect("disc plate ink");
        assert!(disc_plate_ink.plate.is_some());
        let reach_tile = Tile { tile: "#1ec85a".into(), reach: 0.95, ..Tile::default() };
        assert_eq!(fit_vendor("<g/>", Some(&disc_plate_ink), slot, Some(&reach_tile), Some(&squircle_tmpl), &squircle_zone, "color", true, true, None).1, "reach");
        assert_eq!(fit_vendor("<g/>", Some(&disc_plate_ink), slot, Some(&reach_tile), Some(&circle_tmpl), &circle_zone, "color", true, true, None).1, "bleed");

        // A mark the tile would crop stops the bleed.
        let wide_mark_ink = Ink::new(&rgba_grid(64, |x, y| {
            if rounded(x, y, 64, 4.0, 12.0) && (f64::from(x) + 0.5 - 32.0).abs() <= 27.0 && (f64::from(y) + 0.5 - 32.0).abs() <= 6.0 {
                [10, 20, 160, 255]
            } else {
                plated_paint(64, [90, 90, 96, 255], [250, 250, 250, 255], 8.0, 4.0)(x, y)
            }
        }))
        .expect("wide mark ink");
        assert!(wide_mark_ink.plate.is_some());
        let tile = Tile { tile: "#223344".into(), ..Tile::default() };
        assert_eq!(fit_vendor("<g/>", Some(&wide_mark_ink), slot, Some(&tile), Some(&squircle_tmpl), &squircle_zone, "color", true, true, None).1, "plate");

        // Mark-alone path when the plate matches the tile color and the tile
        // cannot bleed.
        let in_tri = |px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64| -> bool {
            let s1 = (px - bx) * (ay - by) - (ax - bx) * (py - by);
            let s2 = (px - cx) * (by - cy) - (bx - cx) * (py - cy);
            let s3 = (px - ax) * (cy - ay) - (cx - ax) * (py - ay);
            let has_neg = s1 < 0.0 || s2 < 0.0 || s3 < 0.0;
            let has_pos = s1 > 0.0 || s2 > 0.0 || s3 > 0.0;
            !(has_neg && has_pos)
        };
        let is_mark_a = |x: i32, y: i32| -> bool {
            let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            in_tri(px, py, 32.0, 11.0, 48.0, 53.0, 16.0, 53.0) && !in_tri(px, py, 32.0, 28.0, 41.0, 53.0, 23.0, 53.0)
        };
        let framed_art_ink = Ink::new(&rgba_grid(64, |x, y| {
            if !rounded(x, y, 64, 2.0, 6.0) {
                return [0, 0, 0, 0];
            }
            if is_mark_a(x, y) {
                return [255, 122, 0, 255];
            }
            if (8..56).contains(&x) && (8..56).contains(&y) {
                return [0x20, 0x30, 0x40, 255];
            }
            [0x8a, 0x8a, 0x8a, 255]
        }))
        .expect("framed art ink");
        assert!(framed_art_ink.plate.is_some());
        let mark_grid = rgba_grid(64, |x, y| if is_mark_a(x, y) { [255, 122, 0, 255] } else { [0, 0, 0, 0] });
        let mark_fn = || Some((String::from(r##"<path fill="#ff7a00"/>"##), Ink::new(&mark_grid).expect("mark ink")));
        let mark_tile = Tile { tile: "#203040".into(), ..Tile::default() };
        let mark_shapes: [(&str, &Templates, &[f64]); 3] =
            [("squircle", &squircle_tmpl, squircle_zone.as_slice()), ("circle", &circle_tmpl, circle_zone.as_slice()), ("hexagon", &hex_tmpl, hex_zone.as_slice())];
        for (name, tmpl, zone) in mark_shapes {
            let (content, how) = fit_vendor("<g/>", Some(&framed_art_ink), slot, Some(&mark_tile), Some(tmpl), zone, "color", true, true, Some(&mark_fn));
            assert_eq!(how, "mark", "{name}");
            let needle = format!(r#"mask="url(#{BLEED_ID})""#);
            assert!(content.contains(needle.as_str()) && content.contains("#ff7a00"), "{name}: mark output malformed: {content}");
            let (tx, ty, sc) = parse_transform(&content);
            assert!(sc > 1.0, "{name}: mark scale = {sc}");
            let k = slot.size / color::CANVAS;
            for &p in Ink::new(&mark_grid).expect("mark ink").edge() {
                let dx = tx + sc * (slot.x + k * p[0]) - 32.0;
                let dy = ty + sc * (slot.y + k * p[1]) - 32.0;
                let limit = zone_radius(zone, dx, dy) - OPTICAL_MARGIN + 1e-3;
                assert!(dx.hypot(dy) <= limit, "{name}: mark edge dist {} > limit {limit}", dx.hypot(dy));
            }
        }
        // A far tile color skips markFn and falls back to the plate.
        let far_tile = Tile { tile: "#b03040".into(), ..Tile::default() };
        assert_eq!(fit_vendor("<g/>", Some(&framed_art_ink), slot, Some(&far_tile), Some(&squircle_tmpl), &squircle_zone, "color", true, true, Some(&mark_fn)).1, "plate");
        // A declined markFn falls back to the plate.
        let declined = || None::<(String, Ink)>;
        assert_eq!(fit_vendor("<g/>", Some(&framed_art_ink), slot, Some(&mark_tile), Some(&squircle_tmpl), &squircle_zone, "color", true, true, Some(&declined)).1, "plate");

        // SmallGrowth respects ring width and cap.
        let mut ring_pts: Vec<Point> = Vec::new();
        for a in 0..63 {
            let ang = a as f64 / 10.0;
            ring_pts.push([32.0 + 20.0 * ang.cos(), 32.0 + 20.0 * ang.sin()]);
        }
        let plain_growth = small_growth(&ring_pts, &circle_zone, false, 2.0);
        let ringed_growth = small_growth(&ring_pts, &circle_zone, true, 2.0);
        assert!((plain_growth - (31.0 - template::SMALL_MARGIN) / 20.0).abs() <= 0.01, "plain SmallGrowth = {plain_growth}");
        assert!((ringed_growth - (31.0 - template::SMALL_MARGIN - template::RING_WIDTH) / 20.0).abs() <= 0.01, "ringed SmallGrowth = {ringed_growth}");
        assert_eq!(small_growth(&ring_pts, &circle_zone, false, 1.1), 1.1);
    }

    #[test]
    fn tile_zone_and_zone_scale_edge_cases() {
        // Caching calls the outliner once per unique template text.
        let calls = AtomicI32::new(0);
        let unique_tmpl = r#"<svg viewBox="0 0 64 64"><circle cx="32" cy="32" r="29.5" fill="@tile"/>@content</svg>"#;
        let counting: &dyn Fn(&str) -> Result<(Vec<Vec<[f64; 2]>>, bool)> = &|markup: &str| {
            calls.fetch_add(1, Ordering::Relaxed);
            crate::svg::markup_outlines(markup)
        };
        let z1 = tile_zone(unique_tmpl, Some(counting));
        let z2 = tile_zone(unique_tmpl, Some(counting));
        assert_eq!(calls.load(Ordering::Relaxed), 1, "TileZone should cache");
        assert_eq!(z1.len(), 360);
        assert_eq!(z1, z2);
        // Radius at cardinal and negative-angle directions.
        assert!((zone_radius(&z1, -1.0, -1.0) - 29.5).abs() <= 0.25);

        // A missing @tile shape or a nil outliner falls back to INSET_DEFAULT.
        let fallback_zone = tile_zone(r#"<svg viewBox="0 0 64 64">@content</svg>"#, Some(counting));
        for (degree, r) in fallback_zone.iter().enumerate() {
            assert_eq!(*r, template::INSET_DEFAULT, "fallbackZone[{degree}]");
        }
        let nil_out_zone = tile_zone(r#"<svg viewBox="0 0 64 64"><circle cx="32" cy="32" r="30" fill="@tile"/></svg>"#, None);
        assert_eq!(nil_out_zone[0], template::INSET_DEFAULT);

        // Off-center target binary search in ZoneScale.
        let (_, circle_zone) = load_shipped_template("circle");
        let pts = [[22.0, 22.0], [42.0, 22.0], [42.0, 42.0], [22.0, 42.0]];
        let anchor = [32.0, 32.0];
        let off_target = [36.0, 32.0];
        let sc = zone_scale(&circle_zone, &pts, anchor, off_target, OPTICAL_MARGIN);
        for p in pts {
            let dx = off_target[0] + sc * (p[0] - anchor[0]) - 32.0;
            let dy = off_target[1] + sc * (p[1] - anchor[1]) - 32.0;
            assert!(dx.hypot(dy) <= zone_radius(&circle_zone, dx, dy) - OPTICAL_MARGIN + 1e-4, "off-center scaled point outside margin: dist={}", dx.hypot(dy));
        }
        // A very high scale caps at OPTICAL_SCALE[1] * 4.
        let big = zone_scale(&circle_zone, &[[32.1, 32.1]], [32.0, 32.0], [33.0, 32.0], 0.0);
        assert_eq!(big, OPTICAL_SCALE[1] * 4.0);
    }

    #[test]
    fn concurrency_safety() {
        let (circle_tmpl, _) = load_shipped_template("circle");
        let (squircle_tmpl, _) = load_shipped_template("squircle");
        let (race_tmpl, _) = make_template_with_text(
            "racecircle",
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 64 64"><circle cx="32" cy="32" r="30" fill="@tile"/>@content</svg>"#,
        );
        // A template whose TileZone is not yet cached, so every thread races
        // to compute or read it.
        let uncached_text =
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 64 64"><circle cx="32" cy="32" r="28.5" fill="@tile"/>@content</svg>"#;
        let plated_ink = Ink::new(&rgba_grid(64, plated_paint(64, [90, 90, 96, 255], [250, 250, 250, 255], 8.0, 4.0))).expect("plated ink");
        let loaded_ink = load_ink(plated_ink.dump()).expect("loaded ink");
        let plain_ink = Ink::new(&rgba_grid(64, |x, y| {
            if (10..50).contains(&x) && (12..48).contains(&y) {
                [20, 120, 220, 255]
            } else {
                [0, 0, 0, 0]
            }
        }))
        .expect("plain ink");
        let slot = Slot::new(0.09, [0.0, 0.0]).expect("slot");
        let slot2 = Slot::new(0.16, [1.0, -1.0]).expect("slot2");
        let circle = &circle_tmpl;
        let squircle = &squircle_tmpl;
        let race = &race_tmpl;
        let loaded = &loaded_ink;
        let plain = &plain_ink;

        std::thread::scope(|scope| {
            for id in 0..16i32 {
                scope.spawn(move || {
                    let tmpl = match id % 3 {
                        1 => squircle,
                        2 => race,
                        _ => circle,
                    };
                    for i in 0..20i32 {
                        let outliner: &dyn Fn(&str) -> Result<(Vec<Vec<[f64; 2]>>, bool)> = &crate::svg::markup_outlines;
                        let _ = tile_zone(uncached_text, Some(outliner));
                        let z = tile_zone(tmpl.text(), Some(outliner));
                        let _ = zone_radius(&z, f64::from(id - 8), f64::from(i - 10));
                        let _ = loaded.edge();
                        let plate = loaded.plate.as_ref().expect("plate");
                        let _ = plate.edge();
                        let _ = plate.mark();
                        let _ = plate.cells();
                        let _ = plate.covers(10.0 + f64::from(i), 20.0 + f64::from(id));
                        let s = if i % 2 == 1 { slot2 } else { slot };
                        let (_, _, _, outline) = optical_fit(plain, s, None, &z);
                        let _ = small_growth(&outline, &z, i % 3 == 0, 1.5);
                        let tile = Tile { tile: "#223344".into(), ..Tile::default() };
                        let _ = fit_vendor("<g/>", Some(loaded), s, Some(&tile), Some(tmpl), &z, "color", true, true, None);
                    }
                });
            }
        });
    }
}
