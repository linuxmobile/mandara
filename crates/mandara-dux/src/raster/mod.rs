//! Bounded, untrusted-safe decoding, sizing and sampling for PNG, JPEG and
//! XPM3 icons.
//!
//! PNG and JPEG go through the `image` crate (the workspace's decoder), after
//! the header is checked against the same side and pixel limits the original
//! engine enforced; XPM3 is parsed here. Everything downstream samples the
//! decoded image on Dux's 96 × 96 canvas grid.

use std::collections::BTreeSet;
use std::io::Cursor;
use std::path::Path;

use base64::Engine as _;
use image::{ImageEncoder as _, RgbaImage};

use crate::color::{self, Slot, fmt_num};
use crate::error::{DuxError, Result};

mod xpm;

pub use xpm::{decode_xpm, xpm_rgba, xpm_size, xpm_to_png};

pub const MAX_SOURCE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_RASTER_SIDE: u32 = 4096;
pub const MAX_DECODE_PIXELS: u64 = 2048 * 2048;
pub const PREFERRED_RASTER_SIDE: u32 = 256;
pub const EMBED_RASTER_SIDE: u32 = 192;
pub const SMALL_RASTER_SIDE: u32 = 48;
pub const SMALL_SAMPLE_COUNT: u32 = 4;
pub const INK_GRID_SIZE: usize = 96;
pub const INK_SAMPLE_COUNT: usize = 2;
pub const ANALYSIS_SIDE: u32 = INK_GRID_SIZE as u32 * INK_SAMPLE_COUNT as u32;
pub const TINT_SAMPLE: usize = 64;
pub const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// A full-bleed raster has at most [`BLEED_CLEAR`] of its edge pixels below
/// [`BLEED_ALPHA`].
pub const BLEED_ALPHA: u8 = 250;
pub const BLEED_CLEAR: f64 = 0.02;

/// A decoded untrusted raster image as straight 8-bit RGBA pixels.
#[derive(Clone, Debug)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub format: &'static str,
    pub image: RgbaImage,
}

/// One sampled pixel luminance paired with its alpha weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub luma: f64,
    pub weight: f64,
}

/// Sampled art on the 96 × 96 canvas grid: alpha and premultiplied RGB per
/// cell.
#[derive(Clone, Debug)]
pub struct InkGrid {
    pub n: usize,
    pub reliable: bool,
    pub alpha: Vec<f64>,
    pub rgb: Vec<[f64; 3]>,
}

impl InkGrid {
    /// An empty grid of side `n` ([`INK_GRID_SIZE`] when `n` is 0).
    pub fn new(n: usize) -> Self {
        let n = if n == 0 { INK_GRID_SIZE } else { n };
        Self { n, reliable: true, alpha: vec![0.0; n * n], rgb: vec![[0.0; 3]; n * n] }
    }

    /// Blends `rgb` (`0..1` channels) at `alpha` over `cells` with
    /// Porter-Duff source-over on premultiplied RGB.
    pub fn paint(&mut self, cells: &[usize], rgb: [f64; 3], alpha: f64) {
        let keep = 1.0 - alpha;
        let [r0, g0, b0] = [rgb[0] * alpha, rgb[1] * alpha, rgb[2] * alpha];
        if alpha == 1.0 {
            for &idx in cells {
                let a = self.alpha[idx];
                self.alpha[idx] = a + (1.0 - a);
                self.rgb[idx] = [r0, g0, b0];
            }
            return;
        }
        for &idx in cells {
            let c = self.rgb[idx];
            self.alpha[idx] += alpha * (1.0 - self.alpha[idx]);
            self.rgb[idx] = [r0 + c[0] * keep, g0 + c[1] * keep, b0 + c[2] * keep];
        }
    }

    /// The un-premultiplied `0..1` RGB colour of cell `index`.
    pub fn color(&self, index: usize) -> [f64; 3] {
        let mut a = self.alpha[index];
        if a == 0.0 {
            a = 1.0;
        }
        let c = self.rgb[index];
        [c[0] / a, c[1] / a, c[2] / a]
    }
}

/// Reads a regular file up to [`MAX_SOURCE_BYTES`], never blocking on FIFOs
/// or special devices.
pub fn read_source(path: &Path) -> Result<Vec<u8>> {
    read_source_limit(path, MAX_SOURCE_BYTES, 0)
}

/// Reads a regular file of at most `limit` bytes, or only its first `head`
/// bytes when `head > 0`.
pub fn read_source_limit(path: &Path, limit: usize, head: usize) -> Result<Vec<u8>> {
    use std::io::Read as _;

    let meta = std::fs::metadata(path).map_err(|_| DuxError::skip("unreadable"))?;
    if !meta.file_type().is_file() {
        return Err(DuxError::skip("unreadable"));
    }
    if head == 0 && meta.len() > limit as u64 {
        return Err(DuxError::skip("too-large"));
    }
    let mut file = std::fs::File::open(path).map_err(|_| DuxError::skip("unreadable"))?;
    let want = if head > 0 { head } else { limit + 1 };
    let mut out = Vec::with_capacity(want.min(meta.len() as usize + 1));
    let mut buf = vec![0u8; want.clamp(1, 1 << 20)];
    while out.len() < want {
        let step = (want - out.len()).min(buf.len());
        match file.read(&mut buf[..step]) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(DuxError::skip("unreadable")),
        }
    }
    if head == 0 && out.len() > limit {
        return Err(DuxError::skip("too-large"));
    }
    Ok(out)
}

fn trim_left<'a>(data: &'a [u8], cutset: &[u8]) -> &'a [u8] {
    let start = data.iter().position(|b| !cutset.contains(b)).unwrap_or(data.len());
    &data[start..]
}

/// The image format of `data` from its leading bytes: `png`, `jpeg`, `xpm`,
/// `svg` or `other`.
pub fn sniff(data: &[u8]) -> &'static str {
    if data.starts_with(PNG_SIGNATURE) {
        return "png";
    }
    if data.len() >= 3 && data[0] == 0xFF && data[1] == 0xD8 && data[2] == 0xFF {
        return "jpeg";
    }
    if data.len() >= 2 && data[0] == 0x1F && data[1] == 0x8B {
        return "svg";
    }
    let head = trim_left(&data[..data.len().min(256)], &[0xef, 0xbb, 0xbf, b' ', b'\t', b'\r', b'\n']);
    if head.starts_with(b"/* XPM */") {
        return "xpm";
    }
    if head.starts_with(b"<") {
        return "svg";
    }
    "other"
}

/// Sniffs `data` and decodes it as PNG, JPEG or XPM3 within the size limits.
pub fn decode_raster(data: &[u8]) -> Result<Raster> {
    match sniff(data) {
        "png" => decode_with_image(data, image::ImageFormat::Png, "png", "bad-png"),
        "jpeg" => decode_with_image(data, image::ImageFormat::Jpeg, "jpeg", "bad-jpeg"),
        "xpm" => {
            let image = decode_xpm(data)?;
            Ok(Raster { width: image.width(), height: image.height(), format: "xpm", image })
        }
        _ => Err(DuxError::skip("unsupported-format")),
    }
}

fn decode_with_image(data: &[u8], format: image::ImageFormat, name: &'static str, bad: &'static str) -> Result<Raster> {
    let reader = image::ImageReader::with_format(Cursor::new(data), format);
    let (width, height) = reader.into_dimensions().map_err(|_| DuxError::skip(bad))?;
    if width == 0 || width > MAX_RASTER_SIDE || height == 0 || height > MAX_RASTER_SIDE || u64::from(width) * u64::from(height) > MAX_DECODE_PIXELS {
        return Err(DuxError::skip("bad-image-size"));
    }
    let decoded = image::load_from_memory_with_format(data, format).map_err(|_| DuxError::skip(bad))?;
    Ok(Raster { width, height, format: name, image: decoded.to_rgba8() })
}

/// A base64-encoded `<image>` element fitted into `slot`.
pub fn image_markup(mime: &str, data: &[u8], width: u32, height: u32, slot: Slot) -> Result<String> {
    if width == 0 || width > MAX_RASTER_SIDE || height == 0 || height > MAX_RASTER_SIDE {
        return Err(DuxError::skip("bad-image-size"));
    }
    let (x, y, w, h) = slot.fit_box(f64::from(width), f64::from(height));
    let encoded = base64::engine::general_purpose::STANDARD.encode(data);
    Ok(format!(
        "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" xlink:href=\"data:{mime};base64,{encoded}\"/>",
        fmt_num(x, 4),
        fmt_num(y, 4),
        fmt_num(w, 4),
        fmt_num(h, 4)
    ))
}

const PNG_DATA_URI: &str = "data:image/png;base64,";

fn base64_run_len(text: &str) -> usize {
    text.bytes().take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')).count()
}

/// Replaces the single embedded PNG data URI in `content` with `data`, or
/// leaves content unchanged.
pub fn swap_small_raster(content: &str, data: &[u8]) -> String {
    if data.is_empty() || content.matches(PNG_DATA_URI).count() != 1 {
        return content.to_string();
    }
    let Some(start) = content.find(PNG_DATA_URI) else { return content.to_string() };
    let payload_start = start + PNG_DATA_URI.len();
    let run = base64_run_len(&content[payload_start..]);
    let encoded = base64::engine::general_purpose::STANDARD.encode(data);
    format!("{}{PNG_DATA_URI}{encoded}{}", &content[..start], &content[payload_start + run..])
}

/// Per-cell pixel column and row indices sampled for a 96 × 96 [`InkGrid`]
/// (`-1` when off the image).
pub fn ink_samples(width: u32, height: u32) -> (Vec<Vec<i64>>, Vec<Vec<i64>>) {
    let unit = color::CANVAS / INK_GRID_SIZE as f64;
    let full = Slot { x: 0.0, y: 0.0, size: color::CANVAS };
    let (bx, by, bw, bh) = full.fit_box(f64::from(width), f64::from(height));
    let offsets: Vec<f64> = (0..INK_SAMPLE_COUNT).map(|k| (k as f64 + 0.5) / INK_SAMPLE_COUNT as f64).collect();
    let axis = |start: f64, span: f64, size: u32| -> Vec<Vec<i64>> {
        (0..INK_GRID_SIZE)
            .map(|i| {
                offsets
                    .iter()
                    .map(|o| {
                        let mut p = ((((i as f64) + o) * unit - start) / span * f64::from(size)) as i64;
                        if p < 0 || p >= i64::from(size) {
                            p = -1;
                        }
                        p
                    })
                    .collect()
            })
            .collect()
    };
    (axis(bx, bw, width), axis(by, bh, height))
}

/// The pixel columns and rows averaged into each output pixel of
/// [`small_raster`].
pub fn small_samples(width: u32, height: u32) -> (Vec<Vec<i64>>, Vec<Vec<i64>>) {
    if width == 0 || height == 0 {
        return (Vec::new(), Vec::new());
    }
    let side = width.max(height);
    let axis = |size: u32| -> Vec<Vec<i64>> {
        let out = ((f64::from(SMALL_RASTER_SIDE) * f64::from(size)) / f64::from(side)).round_ties_even().max(1.0) as u32;
        (0..out)
            .map(|p| {
                (0..SMALL_SAMPLE_COUNT)
                    .map(|s| {
                        let mut idx = ((f64::from(p) + (f64::from(s) + 0.5) / f64::from(SMALL_SAMPLE_COUNT)) * f64::from(size) / f64::from(out)) as i64;
                        if idx >= i64::from(size) {
                            idx = i64::from(size) - 1;
                        }
                        if idx < 0 {
                            idx = 0;
                        }
                        idx
                    })
                    .collect()
            })
            .collect()
    };
    (axis(width), axis(height))
}

/// Alpha and alpha-weighted colour sums per column over `ys`.
struct SampleSums {
    alpha: Vec<u64>,
    red: Vec<u64>,
    green: Vec<u64>,
    blue: Vec<u64>,
}

impl Raster {
    fn sample_sums(&self, cols: &[Vec<i64>], ys: &[i64]) -> SampleSums {
        let n = cols.len();
        let mut sums = SampleSums { alpha: vec![0; n], red: vec![0; n], green: vec![0; n], blue: vec![0; n] };
        let pix = self.image.as_raw();
        let stride = self.width as usize * 4;
        for &y in ys {
            if y < 0 {
                continue;
            }
            let row_off = y as usize * stride;
            for (c, xs) in cols.iter().enumerate() {
                for &x in xs {
                    if x < 0 {
                        continue;
                    }
                    let off = row_off + x as usize * 4;
                    let a = u64::from(pix[off + 3]);
                    if a == 0 {
                        continue;
                    }
                    sums.alpha[c] += a;
                    sums.red[c] += u64::from(pix[off]) * a;
                    sums.green[c] += u64::from(pix[off + 1]) * a;
                    sums.blue[c] += u64::from(pix[off + 2]) * a;
                }
            }
        }
        sums
    }
}

/// Samples `r` on the 96 × 96 canvas grid.
pub fn raster_grid(r: &Raster) -> InkGrid {
    let mut grid = InkGrid::new(INK_GRID_SIZE);
    let (cols, rows) = ink_samples(r.width, r.height);
    let count = (INK_SAMPLE_COUNT * INK_SAMPLE_COUNT) as f64;
    let n = grid.n;
    for (j, row_cell) in rows.iter().enumerate() {
        if !row_cell.iter().any(|&y| y >= 0) {
            continue;
        }
        let sums = r.sample_sums(&cols, row_cell);
        let base = j * n;
        for i in 0..n {
            let a = sums.alpha[i];
            if a == 0 {
                continue;
            }
            grid.alpha[base + i] = a as f64 / 255.0 / count;
            grid.rgb[base + i] = [sums.red[i] as f64 / 65025.0 / count, sums.green[i] as f64 / 65025.0 / count, sums.blue[i] as f64 / 65025.0 / count];
        }
    }
    grid
}

/// Scales `r` down to [`SMALL_RASTER_SIDE`] pixels on its longer side with
/// alpha-weighted box averaging, as PNG bytes.
pub fn small_raster(r: &Raster) -> Result<Vec<u8>> {
    if r.width == 0 || r.height == 0 {
        return Err(DuxError::skip("bad-image-size"));
    }
    let (cols, rows) = small_samples(r.width, r.height);
    let (out_w, out_h) = (cols.len(), rows.len());
    let count = u64::from(SMALL_SAMPLE_COUNT) * u64::from(SMALL_SAMPLE_COUNT);
    let mut rgba = Vec::with_capacity(out_w * out_h * 4);
    for ys in &rows {
        let sums = r.sample_sums(&cols, ys);
        for i in 0..out_w {
            let a = sums.alpha[i];
            if a == 0 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let half = a / 2;
            rgba.push(((sums.red[i] + half) / a) as u8);
            rgba.push(((sums.green[i] + half) / a) as u8);
            rgba.push(((sums.blue[i] + half) / a) as u8);
            rgba.push(((a + count / 2) / count) as u8);
        }
    }
    encode_png(out_w as u32, out_h as u32, &rgba)
}

struct Tap {
    at: u32,
    w: f64,
}

fn make_taps(from: u32, to: u32) -> Vec<Vec<Tap>> {
    let ratio = f64::from(from) / f64::from(to);
    (0..to)
        .map(|i| {
            let (lo, hi) = (f64::from(i) * ratio, f64::from(i + 1) * ratio);
            let mut taps = Vec::new();
            let mut j = lo as u32;
            while j < from && f64::from(j) < hi {
                let w = (hi.min(f64::from(j) + 1.0) - lo.max(f64::from(j))) / ratio;
                if w > 0.0 {
                    taps.push(Tap { at: j, w });
                }
                j += 1;
            }
            taps
        })
        .collect()
}

fn horizontal_row(src: &RgbaImage, x_taps: &[Vec<Tap>], y: u32, row: &mut [[f64; 4]]) {
    let width = src.width() as usize;
    let pix = src.as_raw();
    let row_off = y as usize * width * 4;
    for (x, cols) in x_taps.iter().enumerate() {
        let (mut r, mut g, mut b, mut a) = (0.0, 0.0, 0.0, 0.0);
        for c in cols {
            let off = row_off + c.at as usize * 4;
            let pa = f64::from(pix[off + 3]) / 255.0;
            if pa == 0.0 {
                continue;
            }
            let w = c.w * pa;
            r += f64::from(pix[off]) * w;
            g += f64::from(pix[off + 1]) * w;
            b += f64::from(pix[off + 2]) * w;
            a += w;
        }
        row[x] = [r, g, b, a];
    }
}

/// Area-averages `src` down so its longer side is at most `max_side` pixels,
/// with separable premultiplied-alpha box filtering. Returns `src` unchanged
/// when it is already small enough.
pub fn downsample(src: RgbaImage, max_side: u32) -> RgbaImage {
    let (sw, sh) = src.dimensions();
    let side = sw.max(sh);
    if max_side == 0 || sw == 0 || sh == 0 || side <= max_side {
        return src;
    }
    let scale = f64::from(max_side) / f64::from(side);
    let dw = ((f64::from(sw) * scale).round() as u32).max(1);
    let dh = ((f64::from(sh) * scale).round() as u32).max(1);
    let x_taps = make_taps(sw, dw);
    let y_taps = make_taps(sh, dh);

    let mut row = vec![[0.0; 4]; dw as usize];
    let mut acc = vec![[0.0; 4]; dw as usize];
    let mut last_row: Option<u32> = None;
    let mut dst = RgbaImage::new(dw, dh);
    for (y, rows) in y_taps.iter().enumerate() {
        acc.fill([0.0; 4]);
        for tap in rows {
            if last_row != Some(tap.at) {
                horizontal_row(&src, &x_taps, tap.at, &mut row);
                last_row = Some(tap.at);
            }
            for (x, p) in row.iter().enumerate() {
                acc[x][0] += p[0] * tap.w;
                acc[x][1] += p[1] * tap.w;
                acc[x][2] += p[2] * tap.w;
                acc[x][3] += p[3] * tap.w;
            }
        }
        for (x, p) in acc.iter().enumerate() {
            let (r, g, b, a) = (p[0], p[1], p[2], p[3]);
            if a <= 1e-9 {
                continue;
            }
            let mut oa = (a * 255.0).round() as i64;
            if oa <= 0 {
                continue;
            }
            oa = oa.min(255);
            let channel = |v: f64| (v / a).round().clamp(0.0, 255.0) as u8;
            dst.put_pixel(x as u32, y as u32, image::Rgba([channel(r), channel(g), channel(b), oa as u8]));
        }
    }
    dst
}

/// `(luminance, alpha)` pairs for visible pixels on at most [`TINT_SAMPLE`]
/// samples per axis.
pub fn raster_tones(r: &Raster) -> Vec<Tone> {
    if r.width == 0 || r.height == 0 {
        return Vec::new();
    }
    let (cols, rows) = ink_samples(r.width, r.height);
    let xs = sample_grid_coords(&cols);
    let ys = sample_grid_coords(&rows);
    let pix = r.image.as_raw();
    let stride = r.width as usize * 4;
    let mut tones = Vec::new();
    for y in ys {
        let row_off = y as usize * stride;
        for &x in &xs {
            let off = row_off + x as usize * 4;
            let a = pix[off + 3];
            if a == 0 {
                continue;
            }
            let luma = (0.2126 * f64::from(pix[off]) + 0.7152 * f64::from(pix[off + 1]) + 0.0722 * f64::from(pix[off + 2])) / 255.0;
            tones.push(Tone { luma, weight: f64::from(a) / 255.0 });
        }
    }
    tones
}

/// Whether `r` is opaque out to its edges: a picture with no silhouette of
/// its own.
pub fn full_bleed(r: &Raster) -> bool {
    if r.width == 0 || r.height == 0 {
        return false;
    }
    let (w, h) = (r.width, r.height);
    let pix = r.image.as_raw();
    let alpha_at = |x: u32, y: u32| pix[(y as usize * w as usize + x as usize) * 4 + 3];
    let mut see_through = 0usize;
    let mut total = 0usize;
    let visit = |x: u32, y: u32, see_through: &mut usize, total: &mut usize| {
        *total += 1;
        if alpha_at(x, y) < BLEED_ALPHA {
            *see_through += 1;
        }
    };
    for x in 0..w {
        visit(x, 0, &mut see_through, &mut total);
        visit(x, h - 1, &mut see_through, &mut total);
    }
    for y in 1..h.saturating_sub(1) {
        visit(0, y, &mut see_through, &mut total);
        visit(w - 1, y, &mut see_through, &mut total);
    }
    see_through as f64 <= BLEED_CLEAR * total as f64
}

fn sample_grid_coords(cells: &[Vec<i64>]) -> Vec<i64> {
    let seen: BTreeSet<i64> = cells.iter().flat_map(|cell| cell.iter().copied()).filter(|&p| p >= 0).collect();
    let found: Vec<i64> = seen.into_iter().collect();
    let step = found.len().div_ceil(TINT_SAMPLE).max(1);
    if step == 1 {
        return found;
    }
    found.iter().step_by(step).copied().collect()
}

/// The width and height of a PNG header, without decoding pixels.
pub fn png_size(data: &[u8]) -> Result<(u32, u32)> {
    if data.len() < 33 || !data.starts_with(PNG_SIGNATURE) || &data[12..16] != b"IHDR" {
        return Err(DuxError::skip("bad-png"));
    }
    let width = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
    let height = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    Ok((width, height))
}

/// The dimensions of `path`'s PNG header, if it is a valid PNG.
pub fn png_dims(path: &Path) -> Option<(u32, u32)> {
    let data = read_source_limit(path, MAX_SOURCE_BYTES, 33).ok()?;
    if sniff(&data) != "png" {
        return None;
    }
    png_size(&data).ok()
}

pub fn jpeg_size(data: &[u8]) -> Result<(u32, u32)> {
    image::ImageReader::with_format(Cursor::new(data), image::ImageFormat::Jpeg).into_dimensions().map_err(|_| DuxError::skip("bad-jpeg"))
}

/// The longer side of a PNG, JPEG or XPM file, without decoding pixels.
pub fn raster_side(path: &Path) -> Option<u32> {
    let data = read_source(path).ok()?;
    let (w, h) = match sniff(&data) {
        "png" => png_size(&data).ok()?,
        "jpeg" => jpeg_size(&data).ok()?,
        "xpm" => {
            let (w, h) = xpm_size(&data).ok()?;
            (u32::try_from(w).ok()?, u32::try_from(h).ok()?)
        }
        _ => return None,
    };
    Some(w.max(h))
}

/// Writes an 8-bit RGBA PNG at the best compression.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    encode_png_level(width, height, rgba, image::codecs::png::CompressionType::Best)
}

/// Writes an 8-bit RGBA PNG with filter 0 on every scanline at `compression`.
pub fn encode_png_level(width: u32, height: u32, rgba: &[u8], compression: image::codecs::png::CompressionType) -> Result<Vec<u8>> {
    if width == 0 || height == 0 || width > MAX_RASTER_SIDE || height > MAX_RASTER_SIDE || rgba.len() != width as usize * height as usize * 4 {
        return Err(DuxError::skip("bad-image-size"));
    }
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new_with_quality(&mut out, compression, image::codecs::png::FilterType::NoFilter);
    encoder.write_image(rgba, width, height, image::ExtendedColorType::Rgba8).map_err(|e| DuxError::build(format!("cannot encode PNG: {e}")))?;
    Ok(out)
}

/// Validates a PNG header against the decode limits: nonzero sides, the side cap and the pixel cap.
pub fn png_check(data: &[u8]) -> Result<(u32, u32)> {
    let (w, h) = png_size(data)?;
    if w == 0 || w > MAX_RASTER_SIDE || h == 0 || h > MAX_RASTER_SIDE || u64::from(w) * u64::from(h) > MAX_DECODE_PIXELS {
        return Err(crate::error::DuxError::skip("bad-image-size"));
    }
    Ok((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffing_reads_the_leading_bytes() {
        assert_eq!(sniff(PNG_SIGNATURE), "png");
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), "jpeg");
        assert_eq!(sniff(&[0x1F, 0x8B, 0x08]), "svg");
        assert_eq!(sniff(b"  \n/* XPM */ static char *x[] = {"), "xpm");
        assert_eq!(sniff(b"<?xml version=\"1.0\"?>"), "svg");
        assert_eq!(sniff(b"GIF89a"), "other");
    }

    #[test]
    fn png_header_round_trips() {
        let pixels = [0u8, 128, 255, 255, 10, 20, 30, 40];
        let png = encode_png(2, 1, &pixels).unwrap();
        assert_eq!(png_size(&png).unwrap(), (2, 1));
        let decoded = decode_raster(&png).unwrap();
        assert_eq!((decoded.width, decoded.height, decoded.format), (2, 1, "png"));
        assert_eq!(decoded.image.as_raw(), &pixels);
    }

    #[test]
    fn grid_sampling_keeps_the_canvas() {
        let (cols, _) = ink_samples(64, 64);
        assert_eq!(cols.len(), INK_GRID_SIZE);
        assert_eq!(cols[0][0], 0);
        assert_eq!(cols[INK_GRID_SIZE - 1][INK_SAMPLE_COUNT - 1], 63);
        let (cols, rows) = ink_samples(1000, 10);
        assert_eq!(cols.len(), INK_GRID_SIZE);
        assert!(rows[0].iter().all(|&y| y == -1), "a wide image leaves the top row empty");
    }

    #[test]
    fn downsampling_shrinks_the_longer_side() {
        let mut src = RgbaImage::new(100, 50);
        for (_, _, pixel) in src.enumerate_pixels_mut() {
            *pixel = image::Rgba([200, 100, 50, 255]);
        }
        let small = downsample(src.clone(), 20);
        assert_eq!(small.dimensions(), (20, 10));
        let pixel = small.get_pixel(5, 5);
        assert_eq!((pixel[0], pixel[1], pixel[2], pixel[3]), (200, 100, 50, 255));
        let same = downsample(src, 100);
        assert_eq!(same.dimensions(), (100, 50));
    }
}
