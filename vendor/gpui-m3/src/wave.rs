//! Pure geometry and clock for the M3 Expressive travelling wave.
//!
//! Shared by the GPUI [`crate::WavyProgress`] and the software-painted
//! desktop widgets, which draw the same wave on a tiny-skia canvas without
//! a window. All lengths are in pixels; [`phase`] takes seconds.

use std::f32::consts::TAU;

/// Material's wave frame rate (30 fps looks smooth and costs half of 60).
pub const FPS: f32 = 30.0;

/// Dimensions of a wavy indicator at one height: Material's 12 px
/// geometry scales its stroke, gap, amplitude and wavelength together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub stroke: f32,
    pub gap: f32,
    pub amplitude: f32,
    pub wavelength: f32,
}

impl Geometry {
    /// Material's 12 px indicator scaled to `height`.
    pub fn at_height(height: f32) -> Self {
        let k = (height / 12.0).max(0.01);
        Self { stroke: 4.0 * k, gap: 4.0 * k, amplitude: 3.0 * k, wavelength: 20.0 * k }
    }

    /// A custom wave with the given wavelength, amplitude and stroke.
    pub fn new(wavelength: f32, amplitude: f32, stroke: f32) -> Self {
        Self { stroke, gap: stroke, amplitude, wavelength }
    }
}

/// Travel phase (radians) after `seconds`: one wavelength per second.
pub fn phase(seconds: f32) -> f32 {
    seconds.rem_euclid(1.0) * TAU
}

/// The wave's height at `x`, centred on `cy`.
pub fn y(x: f32, cy: f32, amplitude: f32, wavelength: f32, phase: f32) -> f32 {
    cy - amplitude * ((x / wavelength) * TAU + phase).sin()
}

/// Points of a wave from `x0` to `x1` inclusive, one point about every
/// `step` pixels (at least two intervals).
pub fn sample(x0: f32, x1: f32, cy: f32, amplitude: f32, wavelength: f32, phase: f32, step: f32) -> Vec<(f32, f32)> {
    let span = x1 - x0;
    if span.abs() < f32::EPSILON {
        return Vec::new();
    }
    let step = step.abs().max(0.25);
    let steps = ((span.abs() / step).ceil() as usize).max(2);
    (0..=steps)
        .map(|i| {
            let x = x0 + span * i as f32 / steps as f32;
            (x, y(x, cy, amplitude, wavelength, phase))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_scales_material_12px_indicator() {
        let g = Geometry::at_height(12.0);
        assert_eq!((g.stroke, g.gap, g.amplitude, g.wavelength), (4.0, 4.0, 3.0, 20.0));
        let half = Geometry::at_height(6.0);
        assert_eq!((half.stroke, half.gap, half.amplitude, half.wavelength), (2.0, 2.0, 1.5, 10.0));
    }

    #[test]
    fn phase_travels_one_wavelength_per_second() {
        assert_eq!(phase(0.0), 0.0);
        assert!((phase(0.25) - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        assert!((phase(1.25) - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    }

    #[test]
    fn sample_spans_the_range() {
        let pts = sample(0.0, 40.0, 10.0, 3.0, 20.0, 0.0, 1.5);
        assert_eq!(pts.first().unwrap().0, 0.0);
        assert_eq!(pts.last().unwrap().0, 40.0);
        assert_eq!(pts[0].1, 10.0);
        for (_, y) in &pts {
            assert!((7.0..=13.0).contains(y));
        }
        assert!(sample(4.0, 4.0, 0.0, 1.0, 20.0, 0.0, 1.0).is_empty());
    }
}
