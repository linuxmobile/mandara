//! The gpui-m3 bridge: Material 3 Expressive widgets drawn with Mandara's
//! palette and interface face.
//!
//! gpui-m3 reads its colours from its own `Theme` global and its motion from
//! `MotionSettings`. The shell installs both from the live [`MandaraPalette`]
//! ([`follow_theme`]) instead of calling `gpui_m3::init`, which would also
//! register Inter / Roboto and gpui-m3's key bindings. Its widgets are then
//! ordinary elements: Mandara's own designs stay the default, and gpui-m3
//! backs the Material 3 Expressive ones.

use gpui::{App, Hsla, hsla};
use mandara_core::ToGpui as _;
use mandara_theme::{Color, MandaraPalette};

/// Share of the neutral container left in a tonal container (the rest is the
/// accent): a light tint, like Material 3's containers.
const CONTAINER_NEUTRAL: f32 = 0.82;
/// How far the strongest container is lifted from the next one toward the
/// content colour, so the two stay distinct on a palette with few surface steps.
const HIGHEST_LIFT: f32 = 0.08;
/// Mix of the outline into the surface for the subtle border role.
const OUTLINE_VARIANT_NEUTRAL: f32 = 0.6;
/// Shadow and scrim are black at these alphas: they darken whatever is behind
/// them in both light and dark themes.
const SHADOW_ALPHA: f32 = 0.28;
const SCRIM_ALPHA: f32 = 0.32;

fn black(alpha: f32) -> Hsla {
    hsla(0.0, 0.0, 0.0, alpha)
}

/// Material 3 colour roles from Mandara's palette. Roles the palette has no
/// token for are derived: tonal containers from their accent, content colours
/// by contrast, so a widget never draws unreadable text.
pub fn scheme(p: &MandaraPalette) -> gpui_m3::Scheme {
    let container = |tone: Color| tone.mix(p.surface_container, CONTAINER_NEUTRAL);
    let on = |bg: Color| bg.best_on(p.on_surface, p.surface_base);
    let secondary_container = container(p.secondary);
    let tertiary_container = container(p.tertiary);
    let error_container = container(p.urgent_coral);
    gpui_m3::Scheme {
        primary: p.primary.hsla(),
        on_primary: p.on_primary.hsla(),
        primary_container: p.primary_container.hsla(),
        on_primary_container: on(p.primary_container).hsla(),
        secondary: p.secondary.hsla(),
        on_secondary: on(p.secondary).hsla(),
        secondary_container: secondary_container.hsla(),
        on_secondary_container: on(secondary_container).hsla(),
        tertiary: p.tertiary.hsla(),
        on_tertiary: on(p.tertiary).hsla(),
        tertiary_container: tertiary_container.hsla(),
        on_tertiary_container: on(tertiary_container).hsla(),
        surface: p.surface_base.hsla(),
        surface_dim: p.surface_dim.hsla(),
        // The side of the surface scale away from the base: brighter in a dark
        // theme, the base itself in a light one (Material's light
        // `surface_bright` equals `surface`).
        surface_bright: if p.is_dark { p.surface_container_high } else { p.surface_base }.hsla(),
        // A field inside a card: the base in a light theme, the dimmest in dark.
        surface_container_lowest: if p.is_dark { p.surface_dim } else { p.surface_base }.hsla(),
        surface_container_low: p.surface_container_low.hsla(),
        surface_container: p.surface_container.hsla(),
        surface_container_high: p.surface_container_high.hsla(),
        surface_container_highest: p.surface_container_high.mix(p.on_surface, HIGHEST_LIFT).hsla(),
        on_surface: p.on_surface.hsla(),
        on_surface_variant: p.on_surface_variant.hsla(),
        outline: p.outline.hsla(),
        outline_variant: p.outline.mix(p.surface_base, OUTLINE_VARIANT_NEUTRAL).hsla(),
        inverse_surface: p.on_surface.hsla(),
        inverse_on_surface: p.surface_base.hsla(),
        inverse_primary: p.primary.hsla(),
        scrim: black(SCRIM_ALPHA),
        error: p.urgent_coral.hsla(),
        on_error: on(p.urgent_coral).hsla(),
        error_container: error_container.hsla(),
        on_error_container: on(error_container).hsla(),
        success: p.success_emerald.hsla(),
        warning: p.warning_amber.hsla(),
        shadow: black(SHADOW_ALPHA),
    }
}

/// The palette of the frame being rendered.
/// The palette being drawn: the engine's target, not the frame's sample.
/// A change notifies at the start of the crossfade (the sample is still the
/// old palette then, and nothing notifies again at its end), while
/// gpui-m3's widgets take the new theme at once.
fn current_palette(cx: &App) -> MandaraPalette {
    mandara_core::theme_entity(cx).read(cx).target().clone()
}

/// Installs gpui-m3's theme, typeface and motion from `palette`. Call it again
/// whenever the palette or the motion settings change.
pub fn install(palette: &MandaraPalette, cx: &mut App) {
    gpui_m3::theme::set_font_family(crate::fonts::GOOGLE_SANS_FLEX);
    gpui_m3::theme::set_mono_font_family(cx.try_global::<crate::fonts::Fonts>().map(|fonts| fonts.mono.clone()).unwrap_or_else(crate::fonts::system_mono));
    let profile = mandara_core::spring::motion_profile();
    cx.set_global(gpui_m3::MotionSettings { time_scale: mandara_core::spring::time_scale(), reduced: profile.reduce });
    gpui_m3::Theme::set_scheme(scheme(palette), palette.is_dark, cx);
}

/// Installs the bridge now and on every theme change (the process shares one
/// `ThemeEngine`).
pub fn follow_theme(cx: &mut App) {
    let palette = current_palette(cx);
    install(&palette, cx);
    cx.observe(&mandara_core::theme_entity(cx), |_, cx| {
        let palette = current_palette(cx);
        install(&palette, cx);
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette(dark: bool) -> MandaraPalette {
        mandara_theme::catalog::builtin()[0].palette(dark)
    }

    #[test]
    fn scheme_keeps_mandara_roles() {
        for dark in [false, true] {
            let p = palette(dark);
            let s = scheme(&p);
            assert_eq!(s.primary, p.primary.hsla());
            assert_eq!(s.on_primary, p.on_primary.hsla());
            assert_eq!(s.surface, p.surface_base.hsla());
            assert_eq!(s.on_surface, p.on_surface.hsla());
            assert_eq!(s.error, p.urgent_coral.hsla());
            assert_eq!(s.success, p.success_emerald.hsla());
            assert_eq!(s.warning, p.warning_amber.hsla());
            assert!(s.shadow.a > 0.0 && s.scrim.a > 0.0, "overlays darken what is behind them");
        }
    }
}
