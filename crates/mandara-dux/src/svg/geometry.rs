//! Geometry analysis: transforms, path parsing, drawn extents, glyph fitting
//! and outlines.

use std::collections::HashMap;

use crate::color::{self, Slot};
use crate::error::{DuxError, Result};

use super::css::{Styles, declarations, moves_geometry, props_of};
use super::{CURVE_STEPS, Document, MAX_USE_DEPTH, NodeId, SVG_WORK, is_no_render, parse_length, parse_xml_document};

/// A 2D affine matrix `[a, b, c, d, e, f]` mapping `(x, y)` to
/// `(a*x + c*y + e, b*x + d*y + f)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix(pub [f64; 6]);

impl Matrix {
    pub const IDENTITY: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    /// The composition `self * other`.
    pub fn compose(self, other: Self) -> Self {
        let m = self.0;
        let n = other.0;
        Self([
            m[0] * n[0] + m[2] * n[1],
            m[1] * n[0] + m[3] * n[1],
            m[0] * n[2] + m[2] * n[3],
            m[1] * n[2] + m[3] * n[3],
            m[0] * n[4] + m[2] * n[5] + m[4],
            m[1] * n[4] + m[3] * n[5] + m[5],
        ])
    }

    /// Transforms the point `(x, y)`.
    pub fn apply(self, x: f64, y: f64) -> (f64, f64) {
        let m = self.0;
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }

    /// The square root of the absolute determinant of the linear part.
    pub fn scale_factor(self) -> f64 {
        let m = self.0;
        (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
    }
}

/// The length of the number at the start of `text` (`[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?`), or 0.
fn number_len(text: &str) -> usize {
    let b = text.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let before = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut digits = i - before;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let frac = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if digits == 0 && i == frac {
            return 0;
        }
        digits += i - frac;
    }
    if digits == 0 {
        return 0;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let exp = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp {
            i = j;
        }
    }
    i
}

/// Every number in `text`.
pub(super) fn numbers(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let len = number_len(&text[i..]);
        if len > 0 {
            out.push(&text[i..i + len]);
            i += len;
        } else {
            i += text[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

/// Parses an SVG transform attribute list.
pub fn parse_transform(text: &str) -> Matrix {
    let mut m = Matrix::IDENTITY;
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let Some((kind, at)) = ["matrix", "translate", "scale", "rotate", "skewX", "skewY"]
            .iter()
            .filter_map(|kind| rest.find(kind).map(|at| (*kind, at)))
            .min_by_key(|(_, at)| *at)
        else {
            break;
        };
        i += at + kind.len();
        let rest = &text[i..];
        let rest = rest.trim_start();
        i = text.len() - rest.len();
        if !rest.starts_with('(') {
            continue;
        }
        let Some(close) = rest.find(')') else { break };
        let raw = &rest[1..close];
        i += close + 1;
        let mut v = Vec::new();
        let mut valid = true;
        for s in numbers(raw) {
            match s.parse::<f64>() {
                Ok(f) if f.is_finite() => v.push(f),
                _ => {
                    valid = false;
                    break;
                }
            }
        }
        if !valid || v.is_empty() {
            continue;
        }
        let step = match kind {
            "matrix" => {
                if v.len() != 6 {
                    continue;
                }
                Matrix([v[0], v[1], v[2], v[3], v[4], v[5]])
            }
            "translate" => Matrix([1.0, 0.0, 0.0, 1.0, v[0], v.get(1).copied().unwrap_or(0.0)]),
            "scale" => {
                let sy = v.get(1).copied().unwrap_or(v[0]);
                Matrix([v[0], 0.0, 0.0, sy, 0.0, 0.0])
            }
            "rotate" => {
                let a = v[0] * std::f64::consts::PI / 180.0;
                let (cx, cy) = if v.len() > 2 { (v[1], v[2]) } else { (0.0, 0.0) };
                let (c, s) = (a.cos(), a.sin());
                Matrix([c, s, -s, c, cx - c * cx + s * cy, cy - s * cx - c * cy])
            }
            "skewX" => Matrix([1.0, 0.0, (v[0] * std::f64::consts::PI / 180.0).tan(), 1.0, 0.0, 0.0]),
            "skewY" => Matrix([1.0, (v[0] * std::f64::consts::PI / 180.0).tan(), 0.0, 1.0, 0.0, 0.0]),
            _ => continue,
        };
        m = m.compose(step);
    }
    m
}

/// A `<clipPath>` and the transform from its clipped element to root user
/// space.
#[derive(Clone, Debug)]
pub struct ClipRef {
    pub clip: NodeId,
    pub ctm: Matrix,
}

/// Each clipped element (and its descendants) mapped to the active clips in
/// paint order.
pub type Clips = HashMap<NodeId, Vec<ClipRef>>;

/// Whether `root` draws solely via measurable shapes and paint. When `clips`
/// is given, traceable clip-paths on drawn elements are recorded in it.
pub fn svg_reliable(doc: &Document, mut clips: Option<&mut Clips>) -> bool {
    let root = doc.root();
    let Ok(styles) = Styles::new(doc, root) else { return false };
    if !styles.certain() {
        return false;
    }
    let ids = doc.id_map();
    for el in doc.iter_from(root) {
        if !reliable_element(doc, el, &styles, &ids, root, clips.as_deref_mut()) {
            return false;
        }
    }
    true
}

fn reliable_element(doc: &Document, el: NodeId, styles: &Styles, ids: &HashMap<String, NodeId>, root: NodeId, clips: Option<&mut Clips>) -> bool {
    if el != root && moves_geometry(&declarations(doc.attr(el, "style"))) {
        return false;
    }
    let Ok(mut props) = props_of(doc, el, Some(styles)) else { return false };
    for key in ["mask", "clip-path"] {
        if !props.contains_key(key) {
            let value = doc.attr(el, key);
            props.insert(key.to_string(), if value.is_empty() { "none".to_string() } else { value.to_string() });
        }
    }
    if props["mask"].trim() != "none" {
        return false;
    }
    if props["clip-path"].trim() == "none" {
        return true;
    }
    let Some(clip_id) = super::first_url_ref_id(&props["clip-path"]) else { return false };
    let Some(&clip) = ids.get(&clip_id) else { return false };
    let Some(clips) = clips else { return false };
    if doc.element(el).local == "use" {
        return false;
    }
    let mut chain = vec![el];
    loop {
        let last = *chain.last().expect("non-empty chain");
        let Some(parent) = doc.element(last).parent else { break };
        if parent == root {
            break;
        }
        chain.push(parent);
    }
    if chain.iter().any(|&node| is_no_render(&doc.element(node).local)) {
        return false;
    }
    let mut ctm = Matrix::IDENTITY;
    for &node in chain.iter().rev() {
        ctm = ctm.compose(parse_transform(doc.attr(node, "transform")));
    }
    let reference = ClipRef { clip, ctm };
    for node in doc.iter_from(el) {
        clips.entry(node).or_default().push(reference.clone());
    }
    true
}

/// A drawn SVG element with its local tag name, CTM to root user space and
/// cascaded paint state.
#[derive(Clone, Debug)]
pub struct Shape {
    pub element: NodeId,
    pub local: String,
    pub ctm: Matrix,
    pub state: HashMap<String, String>,
}

#[allow(clippy::too_many_arguments)]
fn walk_shapes(
    doc: &Document,
    styles: &Styles,
    ids: &HashMap<String, NodeId>,
    root: NodeId,
    el: NodeId,
    ctm: Matrix,
    state: &HashMap<String, String>,
    depth: usize,
    budget: &mut i64,
    found: &mut Vec<Shape>,
) -> Result<()> {
    *budget -= 1;
    if *budget < 0 {
        return Err(DuxError::skip("svg-complex"));
    }
    let element = doc.element(el);
    if (!element.space.is_empty() && element.space != color::SVG_NS) || is_no_render(&element.local) {
        return Ok(());
    }
    let props = props_of(doc, el, Some(styles))?;
    if props.get("display").is_some_and(|d| d == "none") || opacity(props.get("opacity").map_or("", String::as_str)) <= 0.0 {
        return Ok(());
    }
    let mut next_state = state.clone();
    for key in super::css::INHERITED_PROPS {
        if let Some(v) = props.get(key) {
            next_state.insert(key.to_string(), v.clone());
        }
    }
    let combined = opacity(state.get("opacity").map_or("", String::as_str)) * opacity(props.get("opacity").map_or("", String::as_str));
    next_state.insert("opacity".to_string(), combined.to_string());
    let ctm = if el != root { ctm.compose(parse_transform(doc.attr(el, "transform"))) } else { ctm };
    let local = doc.element(el).local.clone();
    if el == root || matches!(local.as_str(), "g" | "a" | "switch") {
        for child in doc.element(el).children.clone() {
            walk_shapes(doc, styles, ids, root, child, ctm, &next_state, depth, budget, found)?;
        }
    } else if local == "use" {
        let href = doc.href(el);
        if let Some(target_id) = href.strip_prefix('#')
            && let Some(&target) = ids.get(target_id)
            && depth < MAX_USE_DEPTH
        {
            let x = parse_length(doc.attr(el, "x")).unwrap_or(0.0);
            let y = parse_length(doc.attr(el, "y")).unwrap_or(0.0);
            walk_shapes(doc, styles, ids, root, target, ctm.compose(Matrix([1.0, 0.0, 0.0, 1.0, x, y])), &next_state, depth + 1, budget, found)?;
        }
    } else {
        found.push(Shape { element: el, local, ctm, state: next_state });
    }
    Ok(())
}

/// Walks `root` in paint order, expanding `<use>` up to [`MAX_USE_DEPTH`]
/// within the [`SVG_WORK`] budget.
pub fn shapes(doc: &Document) -> Result<Vec<Shape>> {
    let root = doc.root();
    let ids = doc.id_map();
    let styles = Styles::new(doc, root)?;
    let mut found = Vec::new();
    let mut budget = SVG_WORK as i64;
    let mut init = HashMap::new();
    init.insert("fill".to_string(), "#000".to_string());
    init.insert("stroke".to_string(), "none".to_string());
    init.insert("stroke-width".to_string(), "1".to_string());
    init.insert("visibility".to_string(), "visible".to_string());
    walk_shapes(doc, &styles, &ids, root, root, Matrix::IDENTITY, &init, 0, &mut budget, &mut found)?;
    Ok(found)
}

/// Parses an SVG opacity string (`0..1` or a percentage), defaulting to 1
/// when unset or invalid.
pub fn opacity(value: &str) -> f64 {
    let text = value.trim();
    if text.is_empty() {
        return 1.0;
    }
    let num = match text.strip_suffix('%') {
        Some(percent) => percent.parse::<f64>().map(|n| n / 100.0),
        None => text.parse::<f64>(),
    };
    let Ok(num) = num else { return 1.0 };
    if !num.is_finite() {
        return 1.0;
    }
    num.clamp(0.0, 1.0)
}

/// Whether `state` paints a visible fill and/or stroke.
pub fn paints(state: &HashMap<String, String>) -> (bool, bool) {
    let visibility = state.get("visibility").map_or("", String::as_str);
    if matches!(visibility, "hidden" | "collapse") || opacity(state.get("opacity").map_or("", String::as_str)) <= 0.0 {
        return (false, false);
    }
    let check = |paint: &str, default: &str, op_key: &str| {
        let val = state.get(paint).map_or(default, String::as_str);
        let lower = val.trim().to_lowercase();
        lower != "none" && lower != "transparent" && opacity(state.get(op_key).map_or("", String::as_str)) > 0.0
    };
    (check("fill", "#000", "fill-opacity"), check("stroke", "none", "stroke-opacity"))
}

struct PathScanner<'a> {
    d: &'a str,
    i: usize,
}

impl PathScanner<'_> {
    fn skip(&mut self) {
        while let Some(b) = self.d.as_bytes().get(self.i) {
            match b {
                b' ' | b'\t' | b'\r' | b'\n' | b',' => self.i += 1,
                _ => return,
            }
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let b = *self.d.as_bytes().get(self.i)?;
        if b.is_ascii_alphabetic() {
            self.i += 1;
            Some(b)
        } else {
            None
        }
    }

    fn more(&mut self) -> bool {
        self.skip();
        self.d.as_bytes().get(self.i).is_some_and(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.'))
    }

    fn number(&mut self) -> Result<f64> {
        self.skip();
        let rest = &self.d[self.i..];
        let len = number_len(rest);
        if len == 0 {
            return Err(DuxError::build(format!("invalid path number at {rest:?}")));
        }
        let num: f64 = rest[..len].parse().map_err(|_| DuxError::build(format!("invalid path number {:?}", &rest[..len])))?;
        if !num.is_finite() {
            return Err(DuxError::build(format!("invalid path number {:?}", &rest[..len])));
        }
        self.i += len;
        Ok(num)
    }

    fn flag(&mut self) -> Result<bool> {
        self.skip();
        match self.d.as_bytes().get(self.i) {
            Some(b'0') => {
                self.i += 1;
                Ok(false)
            }
            Some(b'1') => {
                self.i += 1;
                Ok(true)
            }
            _ => Err(DuxError::build(format!("invalid arc flag at {:?}", &self.d[self.i..]))),
        }
    }
}

fn bezier_at(p: &[[f64; 2]], t: f64) -> [f64; 2] {
    let u = 1.0 - t;
    if p.len() == 3 {
        let (w0, w1, w2) = (u * u, 2.0 * u * t, t * t);
        return [w0 * p[0][0] + w1 * p[1][0] + w2 * p[2][0], w0 * p[0][1] + w1 * p[1][1] + w2 * p[2][1]];
    }
    let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    [
        w0 * p[0][0] + w1 * p[1][0] + w2 * p[2][0] + w3 * p[3][0],
        w0 * p[0][1] + w1 * p[1][1] + w2 * p[2][1] + w3 * p[3][1],
    ]
}

fn bezier_extrema(p: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut ts = Vec::new();
    for axis in 0..2 {
        if p.len() == 3 {
            let den = p[0][axis] - 2.0 * p[1][axis] + p[2][axis];
            if den != 0.0 {
                ts.push((p[0][axis] - p[1][axis]) / den);
            }
        } else {
            let a = -p[0][axis] + 3.0 * p[1][axis] - 3.0 * p[2][axis] + p[3][axis];
            let b = 2.0 * (p[0][axis] - 2.0 * p[1][axis] + p[2][axis]);
            let c = p[1][axis] - p[0][axis];
            if a.abs() < 1e-12 {
                if b != 0.0 {
                    ts.push(-c / b);
                }
            } else {
                let disc = b * b - 4.0 * a * c;
                if disc >= 0.0 {
                    let sq = disc.sqrt();
                    ts.push((-b + sq) / (2.0 * a));
                    ts.push((-b - sq) / (2.0 * a));
                }
            }
        }
    }
    ts.into_iter().filter(|t| *t > 0.0 && *t < 1.0).map(|t| bezier_at(p, t)).collect()
}

#[allow(clippy::too_many_arguments)]
fn arc_points(x1: f64, y1: f64, rx: f64, ry: f64, phi: f64, large: bool, sweep: bool, x2: f64, y2: f64) -> Vec<[f64; 2]> {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || (x1 == x2 && y1 == y2) {
        return vec![[x2, y2]];
    }
    let rad = phi * std::f64::consts::PI / 180.0;
    let (cos, sin) = (rad.cos(), rad.sin());
    let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
    let (xp, yp) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let grow = xp * xp / (rx * rx) + yp * yp / (ry * ry);
    if grow > 1.0 {
        let sq = grow.sqrt();
        rx *= sq;
        ry *= sq;
    }
    let num = rx * rx * ry * ry - rx * rx * yp * yp - ry * ry * xp * xp;
    let den = rx * rx * yp * yp + ry * ry * xp * xp;
    let mut co = if den != 0.0 { (0.0f64.max(num / den)).sqrt() } else { 0.0 };
    if large == sweep {
        co = -co;
    }
    let (cxp, cyp) = (co * rx * yp / ry, -co * ry * xp / rx);
    let (cx, cy) = (cos * cxp - sin * cyp + (x1 + x2) / 2.0, sin * cxp + cos * cyp + (y1 + y2) / 2.0);
    let start = ((yp - cyp) / ry).atan2((xp - cxp) / rx);
    let mut turn = ((-yp - cyp) / ry).atan2((-xp - cxp) / rx) - start;
    if sweep && turn < 0.0 {
        turn += 2.0 * std::f64::consts::PI;
    } else if !sweep && turn > 0.0 {
        turn -= 2.0 * std::f64::consts::PI;
    }
    (1..=24)
        .map(|i| {
            let a = start + turn * f64::from(i) / 24.0;
            let (ex, ey) = (rx * a.cos(), ry * a.sin());
            [cx + ex * cos - ey * sin, cy + ex * sin + ey * cos]
        })
        .collect()
}

/// Parses SVG path data.
///
/// With `starts` `None`, returns points whose bounding box equals the drawn
/// extent (curve extrema included). With `starts` given, traces sampled
/// outlines and appends each subpath's start index.
pub fn path_points(d: &str, mut starts: Option<&mut Vec<usize>>) -> Result<Vec<[f64; 2]>> {
    let mut scan = PathScanner { d, i: 0 };
    let mut points: Vec<[f64; 2]> = Vec::new();
    let (mut x, mut y) = (0.0f64, 0.0f64);
    let (mut start_x, mut start_y) = (0.0f64, 0.0f64);
    let mut control: Option<[f64; 2]> = None;
    let mut prev = 0u8;
    loop {
        let Some(cmd) = scan.command() else {
            if !scan.more() {
                break;
            }
            return Err(DuxError::build(format!("unexpected path token in {d:?}")));
        };
        let relative = cmd.is_ascii_lowercase();
        let mut upper = cmd.to_ascii_uppercase();
        if upper == b'Z' {
            x = start_x;
            y = start_y;
            control = None;
            prev = b'Z';
            continue;
        }
        let mut first = true;
        while first || scan.more() {
            let (ox, oy) = if relative { (x, y) } else { (0.0, 0.0) };
            let pair = |scan: &mut PathScanner<'_>| -> Result<[f64; 2]> {
                let px = scan.number()?;
                let py = scan.number()?;
                Ok([px + ox, py + oy])
            };
            match upper {
                b'M' => {
                    let pt = pair(&mut scan)?;
                    x = pt[0];
                    y = pt[1];
                    if first {
                        start_x = x;
                        start_y = y;
                        upper = b'L';
                        if let Some(starts) = starts.as_deref_mut() {
                            starts.push(points.len());
                        }
                    }
                    points.push(pt);
                    control = None;
                }
                b'L' => {
                    let pt = pair(&mut scan)?;
                    x = pt[0];
                    y = pt[1];
                    points.push(pt);
                    control = None;
                }
                b'H' => {
                    x = scan.number()? + ox;
                    points.push([x, y]);
                    control = None;
                }
                b'V' => {
                    y = scan.number()? + oy;
                    points.push([x, y]);
                    control = None;
                }
                b'C' | b'S' | b'Q' | b'T' => {
                    let smooth = upper == b'S' || upper == b'T';
                    let c1 = if smooth {
                        match control {
                            Some(c) if (upper == b'S' && (prev == b'C' || prev == b'S')) || (upper == b'T' && (prev == b'Q' || prev == b'T')) => {
                                [2.0 * x - c[0], 2.0 * y - c[1]]
                            }
                            _ => [x, y],
                        }
                    } else {
                        pair(&mut scan)?
                    };
                    let (curve, end) = if upper == b'C' || upper == b'S' {
                        let c2 = pair(&mut scan)?;
                        let end = pair(&mut scan)?;
                        control = Some(c2);
                        ([[x, y], c1, c2, end], end)
                    } else {
                        let end = pair(&mut scan)?;
                        control = Some(c1);
                        ([[x, y], c1, end, end], end)
                    };
                    let curve = if upper == b'C' || upper == b'S' { &curve[..] } else { &curve[..3] };
                    if starts.is_none() {
                        points.extend(bezier_extrema(curve));
                        points.push(end);
                    } else {
                        for i in 1..CURVE_STEPS {
                            points.push(bezier_at(curve, i as f64 / CURVE_STEPS as f64));
                        }
                        points.push(end);
                    }
                    x = end[0];
                    y = end[1];
                }
                b'A' => {
                    let rx = scan.number()?;
                    let ry = scan.number()?;
                    let phi = scan.number()?;
                    let large = scan.flag()?;
                    let sweep = scan.flag()?;
                    let end = pair(&mut scan)?;
                    points.extend(arc_points(x, y, rx, ry, phi, large, sweep, end[0], end[1]));
                    x = end[0];
                    y = end[1];
                    control = None;
                }
                _ => return Err(DuxError::build(format!("unsupported path command {:?}", cmd as char))),
            }
            prev = upper;
            first = false;
        }
    }
    Ok(points)
}

fn length_attr(doc: &Document, id: NodeId, name: &str, default: f64, has_default: bool) -> (f64, bool) {
    match doc.lookup_attr(id, name) {
        None => (default, has_default),
        Some(value) => parse_length(value).map_or((0.0, false), |v| (v, true)),
    }
}

fn parse_points_pairs(raw: &str) -> Vec<[f64; 2]> {
    let nums = numbers(raw);
    let mut pairs = Vec::with_capacity(nums.len() / 2);
    for chunk in nums.as_chunks::<2>().0 {
        if let (Ok(x), Ok(y)) = (chunk[0].parse::<f64>(), chunk[1].parse::<f64>())
            && x.is_finite()
            && y.is_finite()
        {
            pairs.push([x, y]);
        }
    }
    pairs
}

/// The points of one shape, and whether its geometry is known.
fn shape_points(doc: &Document, id: NodeId, local: &str) -> (Vec<[f64; 2]>, bool) {
    match local {
        "path" => match path_points(doc.attr(id, "d"), None) {
            Ok(pts) => (pts, true),
            Err(_) => (Vec::new(), false),
        },
        "rect" | "image" => {
            let (x, ok_x) = length_attr(doc, id, "x", 0.0, true);
            let (y, ok_y) = length_attr(doc, id, "y", 0.0, true);
            let (w, ok_w) = length_attr(doc, id, "width", 0.0, false);
            let (h, ok_h) = length_attr(doc, id, "height", 0.0, false);
            if !ok_x || !ok_y || !ok_w || !ok_h {
                return (Vec::new(), false);
            }
            if w > 0.0 && h > 0.0 {
                return (vec![[x, y], [x + w, y + h]], true);
            }
            (Vec::new(), true)
        }
        "circle" | "ellipse" => {
            let (cx, ok_cx) = length_attr(doc, id, "cx", 0.0, true);
            let (cy, ok_cy) = length_attr(doc, id, "cy", 0.0, true);
            let r_attr = if local == "circle" { "r" } else { "rx" };
            let (rx, ok_rx) = length_attr(doc, id, r_attr, 0.0, true);
            let (ry, ok_ry) = if local != "circle" { length_attr(doc, id, "ry", 0.0, true) } else { (rx, ok_rx) };
            if !ok_cx || !ok_cy || !ok_rx || !ok_ry {
                return (Vec::new(), false);
            }
            if rx <= 0.0 || ry <= 0.0 {
                return (Vec::new(), true);
            }
            let pts = (0..16)
                .map(|i| {
                    let a = f64::from(i) * std::f64::consts::PI / 8.0;
                    [cx + rx * a.cos(), cy + ry * a.sin()]
                })
                .collect();
            (pts, true)
        }
        "line" => {
            let (x1, ok1) = length_attr(doc, id, "x1", 0.0, true);
            let (y1, ok2) = length_attr(doc, id, "y1", 0.0, true);
            let (x2, ok3) = length_attr(doc, id, "x2", 0.0, true);
            let (y2, ok4) = length_attr(doc, id, "y2", 0.0, true);
            if !ok1 || !ok2 || !ok3 || !ok4 {
                return (Vec::new(), false);
            }
            (vec![[x1, y1], [x2, y2]], true)
        }
        "polyline" | "polygon" => (parse_points_pairs(doc.attr(id, "points")), true),
        _ => (Vec::new(), false),
    }
}

/// `(x0, y0, x1, y1)` of one shape in root user space, stroke included.
///
/// `(None, true)` when the shape draws nothing, `(None, false)` when its
/// geometry is unknown.
pub fn shape_box(doc: &Document, el: NodeId, local: &str, ctm: Matrix, state: &HashMap<String, String>) -> (Option<[f64; 4]>, bool) {
    let (filled, stroked) = paints(state);
    if !filled && !stroked && local != "image" {
        return (None, true);
    }
    let (pts, known) = shape_points(doc, el, local);
    if !known {
        return (None, false);
    }
    let Some(first) = pts.first() else { return (None, true) };
    let (mut x0, mut y0) = ctm.apply(first[0], first[1]);
    let (mut x1, mut y1) = (x0, y0);
    for p in &pts[1..] {
        let (px, py) = ctm.apply(p[0], p[1]);
        x0 = x0.min(px);
        y0 = y0.min(py);
        x1 = x1.max(px);
        y1 = y1.max(py);
    }
    let mut pad = 0.0;
    if stroked && local != "image" {
        let w = parse_length(state.get("stroke-width").map_or("", String::as_str)).unwrap_or(0.0);
        pad = w / 2.0 * ctm.scale_factor();
    }
    (Some([x0 - pad, y0 - pad, x1 + pad, y1 + pad]), true)
}

/// The combined user-space bounding box of all drawn shapes in `root`, or
/// `None` when the document is empty or has shapes of unknown extent.
pub fn svg_extent(doc: &Document) -> Result<Option<[f64; 4]>> {
    let mut extent: Option<[f64; 4]> = None;
    for shape in shapes(doc)? {
        let (bbox, known) = shape_box(doc, shape.element, &shape.local, shape.ctm, &shape.state);
        if !known {
            return Ok(None);
        }
        let Some(bbox) = bbox else { continue };
        extent = Some(match extent {
            None => bbox,
            Some(ext) => [ext[0].min(bbox[0]), ext[1].min(bbox[1]), ext[2].max(bbox[2]), ext[3].max(bbox[3])],
        });
    }
    Ok(extent)
}

/// Renders `root` centred on the 64 × 64 canvas with its longer drawn side
/// spanning `size` of the canvas.
pub fn fit_glyph(doc: &Document, size: f64, clip: bool) -> Result<String> {
    Ok(fit_glyph_sizes(doc, &[size], clip)?.remove(0))
}

/// Renders a glyph at multiple sizes from the same fitted extent.
pub fn fit_glyph_sizes(doc: &Document, sizes: &[f64], clip: bool) -> Result<Vec<String>> {
    let (bbox, share) = glyph_box(doc)?;
    let full = Slot { x: 0.0, y: 0.0, size: color::CANVAS };
    let content = super::inline_svg(doc, full, clip)?;
    Ok(sizes
        .iter()
        .map(|size| {
            let scale = glyph_scale(*size, bbox, share);
            let shift_x = color::CANVAS / 2.0 - scale * (bbox[0] + bbox[2]) / 2.0;
            let shift_y = color::CANVAS / 2.0 - scale * (bbox[1] + bbox[3]) / 2.0;
            format!("<g transform=\"translate({} {}) scale({})\">{content}</g>", color::fmt_num(shift_x, 4), color::fmt_num(shift_y, 4), color::fmt_num(scale, 6))
        })
        .collect())
}

/// How much [`fit_glyph`] at `size` enlarges the unpadded canvas placement.
pub fn glyph_scale_of(doc: &Document, size: f64) -> Result<f64> {
    let (bbox, share) = glyph_box(doc)?;
    Ok(glyph_scale(size, bbox, share))
}

fn glyph_scale(size: f64, bbox: [f64; 4], share: f64) -> f64 {
    color::CANVAS * size / ((bbox[2] - bbox[0]).max(bbox[3] - bbox[1]) * share)
}

fn glyph_box(doc: &Document) -> Result<([f64; 4], f64)> {
    let full = Slot { x: 0.0, y: 0.0, size: color::CANVAS };
    let vp = doc.viewport_map(doc.root(), full)?;
    let (tx, ty, sx, sy) = (vp.tx, vp.ty, vp.sx, vp.sy);
    let (vx0, vy0) = (vp.rect[0], vp.rect[1]);
    let (vx1, vy1) = (vx0 + vp.rect[2], vy0 + vp.rect[3]);
    let extent = svg_extent(doc)?;
    let (mut bbox, mut share) = ([vx0, vy0, vx1, vy1], color::GLYPH_GUESS);
    if let Some(extent) = extent {
        let x0 = vx0.max(tx + sx * extent[0]);
        let y0 = vy0.max(ty + sy * extent[1]);
        let x1 = vx1.min(tx + sx * extent[2]);
        let y1 = vy1.min(ty + sy * extent[3]);
        if x1 > x0 && y1 > y0 {
            bbox = [x0, y0, x1, y1];
            share = 1.0;
        }
    }
    Ok((bbox, share))
}

/// Traces one SVG shape into `(subpath rings, closed, ok)` in its own user
/// space.
pub fn outlines(doc: &Document, el: NodeId, local: &str) -> (Vec<Vec<[f64; 2]>>, bool, bool) {
    match local {
        "path" => {
            let mut starts = Vec::new();
            let Ok(pts) = path_points(doc.attr(el, "d"), Some(&mut starts)) else {
                return (Vec::new(), false, false);
            };
            let rings = starts
                .iter()
                .enumerate()
                .map(|(i, &a)| {
                    let b = starts.get(i + 1).copied().unwrap_or(pts.len());
                    pts[a..b].to_vec()
                })
                .collect();
            (rings, true, true)
        }
        "rect" | "image" => {
            let (x, ok_x) = length_attr(doc, el, "x", 0.0, true);
            let (y, ok_y) = length_attr(doc, el, "y", 0.0, true);
            let (w, ok_w) = length_attr(doc, el, "width", 0.0, false);
            let (h, ok_h) = length_attr(doc, el, "height", 0.0, false);
            if !ok_x || !ok_y || !ok_w || !ok_h || w <= 0.0 || h <= 0.0 {
                return (Vec::new(), false, false);
            }
            let (mut rx, has_rx) = length_attr(doc, el, "rx", 0.0, false);
            let (mut ry, has_ry) = length_attr(doc, el, "ry", 0.0, false);
            if !has_rx {
                rx = ry;
            }
            if !has_ry {
                ry = rx;
            }
            rx = rx.min(w / 2.0);
            ry = ry.min(h / 2.0);
            if local == "image" || rx <= 0.0 || ry <= 0.0 {
                return (vec![vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]], true, true);
            }
            let corners = [[x + w - rx, y + ry, -90.0], [x + w - rx, y + h - ry, 0.0], [x + rx, y + h - ry, 90.0], [x + rx, y + ry, 180.0]];
            let mut ring = Vec::with_capacity(28);
            for c in corners {
                for k in 0..7 {
                    let a = (c[2] + f64::from(15 * k)) * std::f64::consts::PI / 180.0;
                    ring.push([c[0] + rx * a.cos(), c[1] + ry * a.sin()]);
                }
            }
            (vec![ring], true, true)
        }
        "circle" | "ellipse" => {
            let (cx, ok_cx) = length_attr(doc, el, "cx", 0.0, true);
            let (cy, ok_cy) = length_attr(doc, el, "cy", 0.0, true);
            let r_attr = if local == "circle" { "r" } else { "rx" };
            let (rx, ok_rx) = length_attr(doc, el, r_attr, 0.0, true);
            let (ry, ok_ry) = if local != "circle" { length_attr(doc, el, "ry", 0.0, true) } else { (rx, ok_rx) };
            if !ok_cx || !ok_cy || !ok_rx || !ok_ry || rx <= 0.0 || ry <= 0.0 {
                return (Vec::new(), false, false);
            }
            let ring = (0..48)
                .map(|k| {
                    let a = f64::from(k) * std::f64::consts::PI / 24.0;
                    [cx + rx * a.cos(), cy + ry * a.sin()]
                })
                .collect();
            (vec![ring], true, true)
        }
        "line" => {
            let (x1, ok1) = length_attr(doc, el, "x1", 0.0, true);
            let (y1, ok2) = length_attr(doc, el, "y1", 0.0, true);
            let (x2, ok3) = length_attr(doc, el, "x2", 0.0, true);
            let (y2, ok4) = length_attr(doc, el, "y2", 0.0, true);
            if !ok1 || !ok2 || !ok3 || !ok4 {
                return (Vec::new(), false, false);
            }
            (vec![vec![[x1, y1], [x2, y2]]], false, true)
        }
        "polyline" | "polygon" => (vec![parse_points_pairs(doc.attr(el, "points"))], local == "polygon", true),
        _ => (Vec::new(), false, false),
    }
}

/// Parses a single SVG element snippet and returns its outlines and closed
/// flag.
pub fn markup_outlines(markup: &str) -> Result<(Vec<Vec<[f64; 2]>>, bool)> {
    let doc = parse_xml_document(markup.as_bytes())?;
    let root = doc.root();
    let local = doc.element(root).local.clone();
    let (rings, closed, ok) = outlines(&doc, root, &local);
    if !ok {
        return Err(DuxError::build(format!("unknown outline shape: {local}")));
    }
    Ok((rings, closed))
}
