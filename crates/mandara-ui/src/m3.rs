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
use mandara_theme::roles::{MaterialRoles, Role};
use mandara_theme::{ContrastLevel, MandaraPalette, PaletteAdjustments};

/// Shadow and scrim are black at these alphas: they darken whatever is behind
/// them in both light and dark themes.
const SHADOW_ALPHA: f32 = 0.28;
const SCRIM_ALPHA: f32 = 0.32;

fn black(alpha: f32) -> Hsla {
    hsla(0.0, 0.0, 0.0, alpha)
}

/// Material 3 color roles from Mandara's palette, at a contrast level. Every
/// role comes from the Material algorithm; the roles the palette owns
/// (`primary`, `surface`, `outline`…) are copied so the widgets and the shell
/// agree on them.
pub fn scheme(p: &MandaraPalette, contrast: ContrastLevel) -> gpui_m3::Scheme {
    let roles = MaterialRoles::for_palette(p, contrast);
    let c = |role: Role| roles.get(role).hsla();
    gpui_m3::Scheme {
        primary: c(Role::Primary),
        on_primary: c(Role::OnPrimary),
        primary_container: c(Role::PrimaryContainer),
        on_primary_container: c(Role::OnPrimaryContainer),
        secondary: c(Role::Secondary),
        on_secondary: c(Role::OnSecondary),
        secondary_container: c(Role::SecondaryContainer),
        on_secondary_container: c(Role::OnSecondaryContainer),
        tertiary: c(Role::Tertiary),
        on_tertiary: c(Role::OnTertiary),
        tertiary_container: c(Role::TertiaryContainer),
        on_tertiary_container: c(Role::OnTertiaryContainer),
        surface: c(Role::Surface),
        surface_dim: c(Role::SurfaceDim),
        surface_bright: c(Role::SurfaceBright),
        surface_container_lowest: c(Role::SurfaceContainerLowest),
        surface_container_low: c(Role::SurfaceContainerLow),
        surface_container: c(Role::SurfaceContainer),
        surface_container_high: c(Role::SurfaceContainerHigh),
        surface_container_highest: c(Role::SurfaceContainerHighest),
        on_surface: c(Role::OnSurface),
        on_surface_variant: c(Role::OnSurfaceVariant),
        outline: c(Role::Outline),
        outline_variant: c(Role::OutlineVariant),
        inverse_surface: c(Role::InverseSurface),
        inverse_on_surface: c(Role::InverseOnSurface),
        inverse_primary: c(Role::InversePrimary),
        scrim: black(SCRIM_ALPHA),
        error: c(Role::Error),
        on_error: c(Role::OnError),
        error_container: c(Role::ErrorContainer),
        on_error_container: c(Role::OnErrorContainer),
        success: p.success_emerald.hsla(),
        warning: p.warning_amber.hsla(),
        shadow: roles.get(Role::Shadow).with_alpha(SHADOW_ALPHA).hsla(),
    }
}

/// The palette being drawn: the engine's target, not the frame's sample.
/// A change notifies at the start of the crossfade (the sample is still the
/// old palette then, and nothing notifies again at its end), while
/// gpui-m3's widgets take the new theme at once.
fn current_palette(cx: &App) -> MandaraPalette {
    mandara_core::theme_entity(cx).read(cx).target().clone()
}

fn current_adjustments(cx: &App) -> PaletteAdjustments {
    *mandara_core::theme_entity(cx).read(cx).adjustments()
}

/// Installs gpui-m3's theme, typeface and motion from `palette`. Call it again
/// whenever the palette or the motion settings change.
pub fn install(palette: &MandaraPalette, adjustments: PaletteAdjustments, cx: &mut App) {
    gpui_m3::theme::set_font_family(crate::fonts::GOOGLE_SANS_FLEX);
    gpui_m3::theme::set_mono_font_family(cx.try_global::<crate::fonts::Fonts>().map(|fonts| fonts.mono.clone()).unwrap_or_else(crate::fonts::system_mono));
    let profile = mandara_core::spring::motion_profile();
    cx.set_global(gpui_m3::MotionSettings { time_scale: mandara_core::spring::time_scale(), reduced: profile.reduce });
    gpui_m3::Theme::set_scheme(scheme(palette, adjustments.contrast), palette.is_dark, cx);
}

/// Installs the bridge now and on every theme change (the process shares one
/// `ThemeEngine`).
pub fn follow_theme(cx: &mut App) {
    let palette = current_palette(cx);
    let adjustments = current_adjustments(cx);
    install(&palette, adjustments, cx);
    cx.observe(&mandara_core::theme_entity(cx), |_, cx| {
        let palette = current_palette(cx);
        let adjustments = current_adjustments(cx);
        install(&palette, adjustments, cx);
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
            let s = scheme(&p, ContrastLevel::Standard);
            assert_eq!(s.primary, p.primary.hsla());
            assert_eq!(s.on_primary, p.on_primary.hsla());
            assert_eq!(s.surface, p.surface_base.hsla());
            assert_eq!(s.on_surface, p.on_surface.hsla());
            assert!(s.error.a > 0.0 && s.on_error != s.error, "the error pair is filled and readable");
            assert_eq!(s.success, p.success_emerald.hsla());
            assert_eq!(s.warning, p.warning_amber.hsla());
            assert!(s.shadow.a > 0.0 && s.scrim.a > 0.0, "overlays darken what is behind them");
        }
    }

    #[test]
    fn every_role_has_a_color_at_every_contrast() {
        let p = palette(true);
        for contrast in ContrastLevel::ALL {
            let s = scheme(&p, contrast);
            for (name, color) in [
                ("surface_container_lowest", s.surface_container_lowest),
                ("surface_container_highest", s.surface_container_highest),
                ("inverse_surface", s.inverse_surface),
                ("on_secondary_container", s.on_secondary_container),
                ("on_error_container", s.on_error_container),
                ("outline_variant", s.outline_variant),
            ] {
                assert!(color.a > 0.0, "{contrast:?}: {name} is transparent");
            }
        }
    }
}
