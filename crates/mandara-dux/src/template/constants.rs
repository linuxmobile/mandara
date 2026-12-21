//! Fixed numbers and shape metrics of the template engine.

use crate::color;

pub const FINISH_STRENGTH: f64 = color::FINISH_STRENGTH;
pub const RING_WIDTH: f64 = color::RING_WIDTH;
pub const HIGHLIGHT_WIDTH: f64 = color::HIGHLIGHT_WIDTH;
pub const HIGHLIGHT_SHADE: f64 = color::HIGHLIGHT_SHADE;
pub const HIGHLIGHT_FADE: f64 = color::HIGHLIGHT_FADE;
pub const HIGHLIGHT_LIGHT_TILE: f64 = color::HIGHLIGHT_LIGHT_TILE;

pub const SHADOW_SCALE: f64 = 0.9;
pub const SHADOW_LIFT: f64 = 2.0;
pub const SHADOW_LAYERS: u32 = 6;
pub const SHADOW_SPREAD: f64 = 0.01;

pub const REACH_MARGIN: f64 = 2.0;
pub const INSET_DEFAULT: f64 = 28.0;

pub const SMALL_FILL: f64 = 0.8;
pub const SMALL_MARGIN: f64 = 1.0;
pub const SMALL_GLYPH_SIZE: f64 = 0.72;

pub const GLASS_SHEEN_BASE: f64 = color::GLASS_SHEEN_BASE;
pub const GLASS_SHEEN_FADE: f64 = color::GLASS_SHEEN_FADE;

pub const GRADIENT_TONES: [f64; 2] = color::GRADIENT_TONES;
pub const HIGHLIGHT_TOP: [f64; 2] = color::HIGHLIGHT_TOP;
pub const HIGHLIGHT_CAP: [f64; 2] = color::HIGHLIGHT_CAP;
pub const SHADOW_DROP: [f64; 2] = [1.5, 3.0];
pub const SHADOW_ALPHA: [f64; 2] = [0.3, 0.55];
pub const REACH_SCALE_RANGE: [f64; 2] = [1.0, 2.0];

/// The largest centred circle radius inside each shipped tile shape.
pub const INSET_RADII: &[(&str, f64)] = &[("circle", 31.0), ("clover", 25.6), ("cookie", 28.8), ("hexagon", 28.3), ("rounded", 32.0), ("square", 32.0), ("squircle", 32.0)];

/// The inset radius of `shape`, [`INSET_DEFAULT`] for an unknown one.
pub fn inset_radius(shape: &str) -> f64 {
    INSET_RADII.iter().find(|(name, _)| *name == shape).map_or(INSET_DEFAULT, |(_, radius)| *radius)
}
