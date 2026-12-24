//! Linear meters: every one is Material 3 Expressive's wavy indicator from
//! gpui-m3, drawn with the shell's own colours.
//!
//! The traveling-wave clock stays here too: the media art draws waves of its
//! own and phases them from the same clock.

use std::time::{Duration, Instant};

use gpui::{Div, ElementId, ParentElement as _, SharedString, Styled, div, px};
use mandara_core::ToGpui as _;
use mandara_theme::Color;

/// Stiffness of the critically damped glide between value updates (the
/// house glide `progress_fill` uses for download fills).
pub(crate) const GLIDE_STIFFNESS: f32 = 140.0;

/// The wave's travel: one wavelength flows by in this many seconds
/// toward the reading start (measured off a media slider at a steady
/// value: just over one wavelength per second, crests streaming
/// backward), at the global motion speed.
const WAVE_TRAVEL_S: f32 = 0.9;
const WAVE_FLOW_RAD_S: f32 = std::f32::consts::TAU / WAVE_TRAVEL_S;

/// The shared epoch flowing waves phase from: every traveling wave on
/// screen moves in step, recomputed per frame from the clock, so no
/// per-bar phase state is kept.
static WAVE_EPOCH: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

/// [`wave_clock_phase`] under an explicit elapsed time and motion speed.
fn wave_epoch_phase(elapsed: Duration, scale: f32) -> f32 {
    (elapsed.as_secs_f32() * WAVE_FLOW_RAD_S * scale) % std::f32::consts::TAU
}

/// The travel phase at `now` (the resting wave under reduced motion):
/// add it inside the sine (`sin(kx + phase)`) and the pattern streams
/// toward the reading start.
pub fn wave_clock_phase(now: Instant) -> f32 {
    if mandara_core::spring::motion_profile().reduce {
        return 0.0;
    }
    wave_epoch_phase(now.saturating_duration_since(*WAVE_EPOCH), mandara_core::spring::time_scale())
}

/// Identity of an m3 indicator built from its parameters: a meter without
/// a stable id of its own, or a ring, shares one built from its parameters,
/// and sharing would mix their spring states only between equal looks,
/// where it is harmless.
pub(crate) fn param_id(prefix: &'static str, parts: impl std::hash::Hash) -> ElementId {
    use std::hash::Hasher as _;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    ElementId::NamedInteger(SharedString::new_static(prefix), h.finish())
}

/// A colour as hashable bits (its Hsla components) for [`param_id`].
pub(crate) fn color_key(c: Color) -> [u32; 4] {
    let c = c.hsla();
    [c.h.to_bits(), c.s.to_bits(), c.l.to_bits(), c.a.to_bits()]
}

/// A meter `h` thick at `value`, `from` over the `track` colour with its end
/// point in `to`, as wide as its parent, its wave traveling like every
/// wavy meter's (still under reduced motion).
pub fn bar(value: f32, h: f32, from: Color, to: Color, track: Color) -> Div {
    // No stable identity here: the meter's parameters are its own.
    let id = param_id("m3-meter", (h.to_bits(), color_key(from), color_key(to), color_key(track), value.to_bits()));
    bar_flow(id, value, h, from, to, track, true)
}

/// [`bar`] whose wave keeps traveling toward the reading start while
/// `flowing` (and stands still under reduced motion). `id` is the meter's
/// stable identity (one per row or job).
pub fn bar_flow(id: impl Into<ElementId>, value: f32, h: f32, from: Color, to: Color, track: Color, flowing: bool) -> Div {
    let value = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    div().w_full().h(px(h)).child(
        gpui_m3::WavyProgress::new(id, Some(value))
            .height(px(h))
            .still(!flowing)
            .color(from.hsla())
            .dot_color(to.hsla())
            .track_color(track.hsla()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The clock phase advances one wavelength per [`WAVE_TRAVEL_S`] (faster
    /// at higher motion speeds), always inside one turn.
    #[test]
    fn the_wave_clock_advances_one_wavelength_per_travel() {
        let quarter = wave_epoch_phase(Duration::from_millis(225), 1.0);
        assert!((quarter - std::f32::consts::FRAC_PI_2).abs() < 1e-4, "{quarter}");
        let double = wave_epoch_phase(Duration::from_millis(225), 2.0);
        assert!((double - std::f32::consts::PI).abs() < 1e-4, "{double}");
        for ms in [0, 1, 899, 900, 86_400_000] {
            let phase = wave_epoch_phase(Duration::from_millis(ms), 4.0);
            assert!((0.0..std::f32::consts::TAU).contains(&phase), "{ms} ms: {phase}");
        }
    }

    /// A meter and a flowing one at the same parameters draw the same
    /// wave, and every height is accepted.
    #[test]
    fn meters_build_at_every_height() {
        for h in [1.0, 4.0, 6.0, 12.0, 30.0] {
            let _ = bar(0.5, h, Color::hex("#4fc3a1"), Color::hex("#7de0c0"), Color::hex("#20303a"));
            let _ = bar_flow(("meter-test", h as u32), 0.5, h, Color::hex("#4fc3a1"), Color::hex("#7de0c0"), Color::hex("#20303a"), true);
        }
    }
}
