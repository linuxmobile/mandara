//! One frozen screen buffer shared by the snipping and eyedropper overlays.

use std::sync::Arc;

use gpui::RenderImage;
use mandara_services::screencopy::Capture;

/// Bytes in a tightly packed RGBA/BGRA pixel.
const CHANNELS: usize = 4;

/// Move RGBA into GPUI's BGRA layout without copying the frame.
/// Call off the UI thread; the capture retains only output geometry afterward.
pub(crate) fn freeze(capture: &mut Capture) -> Option<Arc<RenderImage>> {
    if capture.width == 0 || capture.height == 0 { return None; }
    let expected = (capture.width as usize).checked_mul(capture.height as usize)?.checked_mul(CHANNELS)?;
    if capture.rgba.len() != expected { return None; }
    let mut pixels = std::mem::take(&mut capture.rgba);
    for pixel in pixels.as_chunks_mut::<CHANNELS>().0 { pixel.swap(0, 2); }
    let buffer = image::RgbaImage::from_raw(capture.width, capture.height, pixels)?;
    Some(Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)])))
}

/// Output pixel origin and size shared by the snipping badge and export.
pub(crate) fn crop_bounds(capture: &Capture, (x, y, w, h): (f32, f32, f32, f32)) -> (u32, u32, u32, u32) {
    let scale = capture.scale();
    let edge = |v: f32, max: u32| ((v * scale).round().max(0.0) as u32).min(max);
    let (x0, y0) = (edge(x, capture.width), edge(y, capture.height));
    let (x1, y1) = (edge(x + w, capture.width).max(x0), edge(y + h, capture.height).max(y0));
    (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

/// Longest edge of a redaction preview bitmap: the effect only has to read
/// at screen size, and a full-output copy would hold tens of MB per shape.
pub(crate) const REDACTION_PREVIEW_EDGE: u32 = 512;

/// [`crop`], sampled down to at most [`REDACTION_PREVIEW_EDGE`] on its
/// longest edge (nearest neighbour: the preview is stretched back over the
/// rectangle).
pub(crate) fn preview_crop(capture: &Capture, bgra: &[u8], rect: (f32, f32, f32, f32)) -> image::RgbaImage {
    let (x0, y0, width, height) = crop_bounds(capture, rect);
    let step = width.max(height).div_ceil(REDACTION_PREVIEW_EDGE).max(1);
    let mut result = image::RgbaImage::new(width.div_ceil(step), height.div_ceil(step));
    if capture.width == 0 || capture.height == 0 {
        return result;
    }
    let stride = capture.width as usize * CHANNELS;
    for (dx, dy, target) in result.enumerate_pixels_mut() {
        let source_x = (x0 + dx * step).min(capture.width - 1) as usize;
        let source_y = (y0 + dy * step).min(capture.height - 1) as usize;
        if let Some(source) = bgra.get(source_y * stride + source_x * CHANNELS..).and_then(|s| s.get(..CHANNELS)) {
            *target = image::Rgba([source[2], source[1], source[0], source[3]]);
        }
    }
    result
}

/// A GPUI image from straight RGBA (its frames are BGRA): `None` only when
/// the buffer does not match its size, which callers never build.
pub(crate) fn render_image(rgba: image::RgbaImage) -> Option<Arc<RenderImage>> {
    let (width, height) = rgba.dimensions();
    let mut pixels = rgba.into_raw();
    for pixel in pixels.as_chunks_mut::<CHANNELS>().0 {
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(width, height, pixels)?;
    Some(Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(buffer)])))
}

/// Crop an output-local logical rectangle from frozen BGRA into straight RGBA.
/// Only the selected pixels are copied, including at fractional output scales.
pub(crate) fn crop(capture: &Capture, bgra: &[u8], rect: (f32, f32, f32, f32)) -> image::RgbaImage {
    let (x0, y0, width, height) = crop_bounds(capture, rect);
    let mut result = image::RgbaImage::new(width, height);
    if x0 >= capture.width || y0 >= capture.height { return result; }
    let stride = capture.width as usize * CHANNELS;
    let row = width as usize * CHANNELS;
    for (dy, target) in result.chunks_exact_mut(row).enumerate() {
        let offset = (y0 as usize + dy) * stride + x0 as usize * CHANNELS;
        if let Some(source) = bgra.get(offset..offset + row) {
            for (target, source) in target.as_chunks_mut::<CHANNELS>().0.iter_mut().zip(source.as_chunks::<CHANNELS>().0) {
                *target = [source[2], source[1], source[0], source[3]];
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freeze_reuses_the_frame_and_crop_preserves_colour_scale_and_origin() {
        let mut capture = Capture { output: "left".into(), logical: (-100, 0, 100, 50), width: 150, height: 75,
            rgba: (0..150 * 75).flat_map(|i| [(i % 150) as u8, (i / 150) as u8, 20, 128]).collect() };
        let pointer = capture.rgba.as_ptr();
        let reference = capture.crop_logical(10.0, 10.0, 20.0, 10.0);
        let frozen = freeze(&mut capture).unwrap();
        assert!(capture.rgba.is_empty());
        assert_eq!(frozen.as_bytes(0).unwrap().as_ptr(), pointer);
        assert_eq!(frozen.as_bytes(0).unwrap().len(), 150 * 75 * CHANNELS);
        let selected = crop(&capture, frozen.as_bytes(0).unwrap(), (10.0, 10.0, 20.0, 10.0));
        assert_eq!(selected.dimensions(), (30, 15));
        assert_eq!(selected, reference);
        assert_eq!(crop(&capture, frozen.as_bytes(0).unwrap(), (-10.0, -10.0, 20.0, 20.0)).dimensions(), (15, 15));
        assert_eq!(crop(&capture, frozen.as_bytes(0).unwrap(), (100.0, 50.0, 20.0, 20.0)).get_pixel(0, 0).0, [0; CHANNELS]);
    }

    #[test]
    fn redaction_previews_are_capped_and_sample_the_frozen_frame() {
        let capture = Capture { output: String::new(), logical: (0, 0, 1000, 500), width: 2000, height: 1000, rgba: Vec::new() };
        let mut bgra = vec![0u8; 2000 * 1000 * CHANNELS];
        // BGRA at a source pixel aligned with the sampling step (2000 / 512 → 4).
        bgra[(20 * 2000 + 8) * CHANNELS..][..CHANNELS].copy_from_slice(&[1, 2, 3, 4]);
        let preview = preview_crop(&capture, &bgra, (0.0, 0.0, 1000.0, 500.0));
        assert_eq!(preview.dimensions(), (500, 250), "capped to the preview edge, aspect kept");
        assert_eq!(preview.get_pixel(2, 5).0, [3, 2, 1, 4], "sampled source pixel, swapped to RGBA");
        assert_eq!(preview.get_pixel(0, 0).0, [0, 0, 0, 0]);
    }

    #[test]
    fn render_images_take_straight_rgba_and_store_bgra() {
        let rgba = image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 128]).unwrap();
        let render = render_image(rgba).unwrap();
        assert_eq!(render.as_bytes(0).unwrap(), &[0, 0, 255, 255, 0, 255, 0, 128]);
        assert_eq!(render.size(0).width.0, 2);
        assert_eq!(render.size(0).height.0, 1);
    }

    /// Reject malformed frame lengths without taking ownership of the caller's pixels.
    #[test]
    fn freeze_rejects_incomplete_or_oversized_frames_without_consuming_them() {
        for bytes in [3, 5] {
            let mut capture = Capture { output: String::new(), logical: (0, 0, 1, 1), width: 1, height: 1, rgba: vec![0; bytes] };
            assert!(freeze(&mut capture).is_none());
            assert_eq!(capture.rgba.len(), bytes);
        }
    }
}
