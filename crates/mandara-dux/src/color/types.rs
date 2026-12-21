//! Small shared types: number formatting, XML escaping, view boxes and the
//! slot icon content is fitted into.

use crate::error::{DuxError, Result};

use super::constants::CANVAS;

/// Formats a float to up to `places` decimals without trailing zeros or
/// `-0`.
pub fn fmt_num(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text };
    if text.is_empty() || text == "-0" { "0".to_string() } else { text }
}

/// Escapes XML character data.
pub fn esc_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Escapes an XML attribute value delimited by double quotes.
pub fn esc_attr(text: &str) -> String {
    esc_text(text).replace('"', "&quot;")
}

/// Parses an SVG viewBox string `minX minY width height`.
pub fn parse_view_box(value: &str) -> Option<[f64; 4]> {
    let normalized = value.replace(',', " ");
    let fields: Vec<&str> = normalized.split_whitespace().collect();
    if fields.len() != 4 {
        return None;
    }
    let mut view_box = [0.0; 4];
    for (i, field) in fields.iter().enumerate() {
        view_box[i] = field.parse().ok()?;
    }
    if view_box[2] < 0.0 || view_box[3] < 0.0 {
        return None;
    }
    Some(view_box)
}

/// The square region inside the 64 × 64 canvas where icon content is
/// placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub x: f64,
    pub y: f64,
    pub size: f64,
}

impl Slot {
    /// A slot from a padding fraction and a canvas-unit offset.
    pub fn new(padding: f64, offset: [f64; 2]) -> Result<Self> {
        let inset = CANVAS * padding;
        let size = CANVAS - 2.0 * inset;
        if size <= 0.0 {
            return Err(DuxError::build(format!("padding {padding} leaves no room for content")));
        }
        Ok(Self { x: inset + offset[0], y: inset + offset[1], size })
    }

    /// The largest centred rectangle with the given aspect ratio.
    pub fn fit_box(&self, width: f64, height: f64) -> (f64, f64, f64, f64) {
        let longest = width.max(height);
        let k = self.size / longest;
        let (w, h) = (width * k, height * k);
        (self.x + (self.size - w) / 2.0, self.y + (self.size - h) / 2.0, w, h)
    }
}
