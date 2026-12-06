//! Micro-benchmarks for the per-frame math this crate owns.
//!
//! `cargo bench -p mandara-core` (a release build); each case prints its
//! median time per call. No display, GPU or session is needed: springs,
//! liquid outlines, frame geometry and colour conversion are pure CPU work,
//! so these numbers compare a change against its baseline on the same
//! machine. They are not a whole-frame measurement (that is `mandara msg
//! diagnostics frames` in a real session).

use std::hint::black_box;
use std::time::{Duration, Instant};

use gpui::{Bounds, point, px, size};
use mandara_core::choreo::Choreography;
use mandara_core::liquid::{Capsule, Outline};
use mandara_core::material::ToGpui;
use mandara_core::spring::{MotionProfile, SpringConfig, SpringValue};
use mandara_theme::Color;

/// Samples per case: median of 7 timed runs of `ITERATIONS` calls each.
const ITERATIONS: u32 = 2_000;
const SAMPLES: usize = 7;

fn bench(name: &str, mut run: impl FnMut()) {
    // Warm the caches (and any lazy global) before the clock starts.
    for _ in 0..ITERATIONS / 10 {
        run();
    }
    let mut samples = [Duration::ZERO; SAMPLES];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..ITERATIONS {
            run();
        }
        *sample = start.elapsed();
    }
    samples.sort();
    let per_call = samples[SAMPLES / 2].as_nanos() as f64 / f64::from(ITERATIONS);
    println!("{name:<44} {per_call:>10.1} ns");
}

fn main() {
    println!("mandara-core hot paths (median per call)");
    println!("{}", "-".repeat(58));

    // A panel-sized rect spring: four channels, the most any value has.
    let profile = MotionProfile::default();
    let from = Bounds { origin: point(px(0.0), px(0.0)), size: size(px(0.0), px(0.0)) };
    let to = Bounds { origin: point(px(672.0), px(30.0)), size: size(px(363.0), px(447.0)) };
    let mut bounds = SpringValue::new(from, SpringConfig::new(300.0, 23.0, 1.0));
    bounds.set_target(to);
    bench("spring step, Bounds (4 channels)", || {
        if !bounds.step_in(1.0 / 144.0, &profile) {
            bounds.set_target(if bounds.target() == to { from } else { to });
        }
        black_box(bounds.value());
    });

    let mut scalar = SpringValue::new(0.0_f32, SpringConfig::default());
    scalar.set_target(1.0);
    bench("spring step, f32 (1 channel)", || {
        if !scalar.step_in(1.0 / 144.0, &profile) {
            scalar.set_target(if scalar.target() == 1.0 { 0.0 } else { 1.0 });
        }
        black_box(scalar.value());
    });

    let mut color = SpringValue::new(Color::oklch(0.5, 0.1, 30.0), SpringConfig::GENTLE);
    color.set_target(Color::oklch(0.8, 0.12, 200.0));
    bench("spring step, Color (4 channels)", || {
        if !color.step_in(1.0 / 144.0, &profile) {
            let back = color.target();
            color.set_target(if back.hue() > 180.0 { Color::oklch(0.5, 0.1, 30.0) } else { Color::oklch(0.8, 0.12, 200.0) });
        }
        black_box(color.value());
    });

    // A bar's active-pill indicator: overlapping pills merged into one blob.
    for count in [2_usize, 4, 8, 16] {
        let caps: Vec<Capsule> = (0..count).map(|i| Capsule::from_span(i as f32 * 24.0, i as f32 * 24.0 + 30.0, 11.0)).collect();
        let mut outline = Outline::default();
        outline.trace(&caps, 14.0, 11.0, 0.5);
        bench(&format!("liquid trace, {count} capsules"), || {
            outline.clear();
            outline.trace(black_box(&caps), 14.0, 11.0, 0.5);
            black_box(outline.contours().count());
        });
    }

    // Choreography primitives run per item of every list entrance.
    let choreo = Choreography::new(mandara_core::choreo::Entrance::Drop, 1.0, 1.0, 1.0, 1.0);
    bench("choreography item (cascade + travel)", || {
        black_box(choreo.item(black_box(0.4), 3, (0.0, -1.0), false, 12.0));
    });

    // Colour conversion at the render edge: OKLCH -> sRGB gamut map -> HSLA.
    let token = Color::oklch(0.72, 0.16, 250.0);
    let near_grey = Color::oklch(0.55, 0.03, 30.0);
    bench("color token (wide gamut) -> Hsla", || {
        black_box(black_box(token).hsla());
    });
    bench("color token (near grey) -> Hsla", || {
        black_box(black_box(near_grey).hsla());
    });
    bench("color token (wide gamut) -> sRGB", || {
        black_box(black_box(token).to_srgba());
    });
    bench("color token (near grey) -> sRGB", || {
        black_box(black_box(near_grey).to_srgba());
    });

    // Frame geometry: a bar frame with a panel, rebuilt every animated frame.
    let frame = mandara_core::FrameShape {
        width: 3840.0,
        bar_height: 44.0,
        screen_flare: 18.0,
        panel: Some(mandara_core::PanelShape { x: 1200.0, width: 420.0, height: 520.0, radius: 22.0, flare: 16.0 }),
    };
    bench("frame shape resolved panel", || {
        black_box(black_box(&frame).resolved_panel());
    });
}
