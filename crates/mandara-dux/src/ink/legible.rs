//! Legibility: how a one-color glyph reads at dock size.

use super::constants::*;

/// A one-color glyph as it reads at dock size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Legibility {
    /// The glyph's longer side in dock pixels.
    pub side: i32,
    /// The inked share of the glyph's square box.
    pub fill: f64,
    /// The share of the glyph's outline left open inside it.
    pub holes: f64,
    /// The share of drawn pixels too faint or too fine to come out as ink.
    pub blur: f64,
}

impl Legibility {
    /// Whether the glyph reads as a mark: big enough, crisp, and not a
    /// featureless blob.
    pub fn readable(&self) -> bool {
        if self.side < LEGIBLE_MIN_SIDE {
            return false;
        }
        if self.blur > LEGIBLE_MAX_BLUR {
            return false;
        }
        if self.fill > LEGIBLE_BLOB_FILL && self.holes < LEGIBLE_MIN_HOLES {
            return false;
        }
        true
    }
}

/// Resamples an n-by-n glyph coverage map spanning `span` dock pixels and
/// measures it there.
pub fn measure_legibility(alpha: &[f64], n: usize, span: f64) -> Legibility {
    if n == 0 || alpha.len() != n.saturating_mul(n) || span.is_nan() || span <= 0.0 {
        return Legibility::default();
    }
    let m = n.min(LEGIBLE_MIN_GRID.max(span.round() as usize));
    let dock = resample(alpha, n, m);

    let (mut x0, mut y0, mut x1, mut y1) = (m as i32, m as i32, -1i32, -1i32);
    let (mut inked, mut drawn, mut solid) = (0i32, 0i32, 0i32);
    for (i, &a) in dock.iter().enumerate() {
        if a > INK_FAINT {
            drawn += 1;
        }
        if a >= LEGIBLE_SOLID {
            solid += 1;
        }
        if a < INK_ALPHA {
            continue;
        }
        inked += 1;
        let (col, row) = ((i % m) as i32, (i / m) as i32);
        (x0, y0) = (x0.min(col), y0.min(row));
        (x1, y1) = (x1.max(col), y1.max(row));
    }
    if inked == 0 {
        return Legibility { blur: 1.0, ..Legibility::default() };
    }
    let side_cells = (x1 - x0).max(y1 - y0) + 1;

    // Clear pixels in the box that no path from its border reaches are holes.
    let (w, h) = (x1 - x0 + 3, y1 - y0 + 3);
    let mut seen = vec![false; (w * h) as usize];
    let bare = |x: i32, y: i32| -> bool {
        x < 0 || y < 0 || x >= m as i32 || y >= m as i32 || dock[y as usize * m + x as usize] < INK_ALPHA
    };
    let open = |c: i32, r: i32| bare(c + x0 - 1, r + y0 - 1);
    let mut stack = vec![0i32];
    seen[0] = true;
    let mut reached = 0i32;
    while let Some(at) = stack.pop() {
        reached += 1;
        let (c, r) = (at % w, at / w);
        for (dc, dr) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
            let (nc, nr) = (c + dc, r + dr);
            if nc < 0 || nr < 0 || nc >= w || nr >= h {
                continue;
            }
            let k = (nr * w + nc) as usize;
            if !seen[k] && open(nc, nr) {
                seen[k] = true;
                stack.push(nr * w + nc);
            }
        }
    }
    let holes = w * h - inked - reached;

    Legibility {
        side: (f64::from(side_cells) * span / m as f64).round() as i32,
        fill: f64::from(inked) / f64::from(side_cells * side_cells),
        holes: f64::from(holes) / f64::from(holes + inked),
        blur: f64::from(drawn - solid) / f64::from(drawn),
    }
}

/// Box-filters an n-by-n map down to m-by-m by area.
pub fn resample(src: &[f64], n: usize, m: usize) -> Vec<f64> {
    #[derive(Clone, Copy)]
    struct Tap {
        at: usize,
        w: f64,
    }
    if m == n {
        return src.to_vec();
    }
    if n == 0 || m == 0 {
        return vec![0.0; m * m];
    }
    let ratio = n as f64 / m as f64;
    let mut taps: Vec<Vec<Tap>> = Vec::with_capacity(m);
    for t in 0..m {
        let (lo, hi) = (t as f64 * ratio, (t + 1) as f64 * ratio);
        let mut row = Vec::new();
        let mut s = lo as usize;
        while s < n && (s as f64) < hi {
            let w = hi.min(s as f64 + 1.0) - lo.max(s as f64);
            if w > 0.0 {
                row.push(Tap { at: s, w: w / ratio });
            }
            s += 1;
        }
        taps.push(row);
    }
    let mut out = vec![0.0; m * m];
    for (r, row) in out.chunks_exact_mut(m).enumerate() {
        for (c, value) in row.iter_mut().enumerate() {
            let mut sum = 0.0;
            for tr in &taps[r] {
                let base = tr.at * n;
                for tc in &taps[c] {
                    sum += src.get(base + tc.at).copied().unwrap_or(0.0) * tr.w * tc.w;
                }
            }
            *value = sum;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many dock pixels a cut-out's grid spans.
    const CUTOUT_SPAN: f64 = 31.6;

    fn paint(n: usize, inked: impl Fn(f64, f64) -> bool) -> Vec<f64> {
        let mut alpha = vec![0.0; n * n];
        for r in 0..n {
            for c in 0..n {
                if inked(c as f64 + 0.5, r as f64 + 0.5) {
                    alpha[r * n + c] = 1.0;
                }
            }
        }
        alpha
    }

    #[test]
    fn solid_blob_fails() {
        let n = crate::ink::constants::INK_GRID_SIZE;
        let disc = paint(n, |x, y| (x - 48.0).hypot(y - 48.0) < 42.0);
        let l = measure_legibility(&disc, n, CUTOUT_SPAN);
        assert!(!l.readable(), "a solid disc should not read as a glyph: {l:?}");
        assert!(l.fill >= LEGIBLE_BLOB_FILL && l.holes < LEGIBLE_MIN_HOLES, "a solid disc should measure as a full outline with no holes: {l:?}");
    }

    #[test]
    fn mark_with_holes_passes() {
        let n = crate::ink::constants::INK_GRID_SIZE;
        // A disc with a window cut through it, like a camera or a lock.
        let mark = paint(n, |x, y| {
            let d = (x - 48.0).hypot(y - 48.0);
            let window = (x - 48.0).abs() < 14.0 && (y - 48.0).abs() < 10.0;
            d < 42.0 && !window
        });
        let l = measure_legibility(&mark, n, CUTOUT_SPAN);
        assert!(l.readable(), "a disc with a window should read: {l:?}");
        assert!(l.holes >= LEGIBLE_MIN_HOLES, "the window should count as a hole: {l:?}");

        // Open line art with no holes but no bulk either still reads.
        let cross = paint(n, |x, y| ((x - y).abs() < 6.0 || (x + y - 96.0).abs() < 6.0) && x > 8.0 && x < 88.0);
        let l = measure_legibility(&cross, n, CUTOUT_SPAN);
        assert!(l.readable(), "an X should read: {l:?}");
    }

    #[test]
    fn tiny_text_fails() {
        let n = crate::ink::constants::INK_GRID_SIZE;
        // Lines of text a few grid cells tall: under two dock pixels once
        // drawn.
        let text = paint(n, |x, y| {
            let (line, col) = ((y as i32) % 8, (x as i32) % 3);
            x > 6.0 && x < 90.0 && y > 14.0 && y < 82.0 && line < 5 && col < 2 && ((x as i32) / 9 + (y as i32) / 8) % 4 != 0
        });
        let l = measure_legibility(&text, n, CUTOUT_SPAN);
        assert!(!l.readable(), "tiny text should not read as a glyph: {l:?}");
        assert!(l.blur > LEGIBLE_MAX_BLUR, "tiny text should blur into gray at dock size: {l:?}");

        // The same lines drawn large enough are crisp again.
        let l = measure_legibility(&text, n, 4.0 * CUTOUT_SPAN);
        assert!(l.blur <= LEGIBLE_MAX_BLUR, "text four times larger should not blur: {l:?}");
    }

    #[test]
    fn faint_and_small_fail() {
        let n = crate::ink::constants::INK_GRID_SIZE;
        let mut faint = paint(n, |x, y| (x - 48.0).abs() < 30.0 && (y - 48.0).abs() < 30.0 && ((x + y) as i32) % 10 < 5);
        for value in &mut faint {
            *value *= 0.4;
        }
        assert!(!measure_legibility(&faint, n, CUTOUT_SPAN).readable(), "a faint glyph should not read");

        let speck = paint(n, |x, y| {
            let d = (x - 48.0).hypot(y - 48.0);
            d < 12.0 && d > 6.0
        });
        let l = measure_legibility(&speck, n, CUTOUT_SPAN);
        assert!(!l.readable() && l.side < LEGIBLE_MIN_SIDE, "a ring a quarter of the glyph box should be too small: {l:?}");

        let empty = vec![0.0; n * n];
        assert!(!measure_legibility(&empty, n, CUTOUT_SPAN).readable(), "an empty glyph should not read");
    }

    #[test]
    fn side_uses_dock_pixels() {
        let n = crate::ink::constants::INK_GRID_SIZE;
        let ring = paint(n, |x, y| {
            let r = (x - 48.0).hypot(y - 48.0);
            r < 4.5 && r > 2.0
        });
        let l = measure_legibility(&ring, n, 288.0);
        assert_eq!(l.side, 24);
        assert!(l.readable(), "a magnified ring should read at dock size: {l:?}");
    }

    #[test]
    fn deterministic_and_resample_keeps_coverage() {
        let n = crate::ink::constants::INK_GRID_SIZE;
        let mark = paint(n, |x, y| (x - 40.0).hypot(y - 52.0) < 30.0);
        let a = measure_legibility(&mark, n, CUTOUT_SPAN);
        let b = measure_legibility(&mark, n, CUTOUT_SPAN);
        assert_eq!(a, b, "same map measured twice differs");
        let sum = |v: &[f64]| v.iter().sum::<f64>();
        let m = 31;
        let down = resample(&mark, n, m);
        let scale = (n * n) as f64 / (m * m) as f64;
        let (got, want) = (sum(&down) * scale, sum(&mark));
        assert!((got - want).abs() <= 1e-6 * want, "resample lost coverage: {got} vs {want}");
    }
}
