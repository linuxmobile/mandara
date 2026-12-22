//! The complete Material 3 color role set, generated from HCT dynamic
//! schemes.
//!
//! [`MaterialRoles`] holds one color per [`Role`](material_colors::dynamic_color::Role),
//! including the 2026 dim accents, so the shell's Material widgets read the
//! exact role relationships Material defines instead of approximations
//! derived from a handful of Mandara tokens. Mandara's own semantic tokens
//! are derived from these roles in [`crate::material`].

use material_colors::color::Rgb;
use material_colors::dynamic_color::{DynamicScheme, Platform, SpecVersion, Variant};
pub use material_colors::dynamic_color::Role;
use material_colors::hct::Hct;
use material_colors::palette::{Palette, TonalPalette};
use material_colors::scheme::variant::SchemeCmf;

use crate::color::Color;
use crate::palette::ContrastLevel;

/// The Material spec version the generator follows. The 2026 spec is the
/// Material 3 Expressive color spec; `DynamicScheme` falls back per variant
/// where a variant was not updated (for example Tonal Spot uses the 2025
/// rules).
pub const SPEC_VERSION: SpecVersion = SpecVersion::Spec2026;

/// Every Material color role, resolved to one OKLCH color.
#[derive(Clone, PartialEq)]
pub struct MaterialRoles {
    roles: [Color; Role::COUNT],
}

impl std::fmt::Debug for MaterialRoles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MaterialRoles").field("roles", &Role::COUNT).finish_non_exhaustive()
    }
}

/// Mandara's [`Color`] as the RGB the Material algorithm works in.
pub(crate) fn to_rgb(c: Color) -> Rgb {
    let [r, g, b, _] = c.to_rgba8();
    Rgb::new(r, g, b)
}

fn from_rgb(rgb: Rgb) -> Color {
    Color::from_rgba8(rgb.red, rgb.green, rgb.blue, 255)
}

impl MaterialRoles {
    /// Reads every role out of a resolved dynamic scheme.
    pub fn from_dynamic(scheme: &DynamicScheme) -> Self {
        let mut roles = [Color::TRANSPARENT; Role::COUNT];
        for role in Role::ALL {
            roles[role as usize] = from_rgb(scheme.get_rgb(role.color()));
        }
        Self { roles }
    }

    /// A dynamic scheme from one source color, in `variant`, at `contrast`.
    ///
    /// `secondary` is the optional second source color: the CMF variant uses
    /// it for its tertiary family, and the 2026 spec uses it for tertiary
    /// roles in the other variants.
    pub fn from_source(seed: Color, secondary: Option<Color>, variant: Variant, dark: bool, contrast: ContrastLevel) -> Self {
        let source: Hct = to_rgb(seed).into();
        let second = secondary.map(|c| -> Hct { to_rgb(c).into() });
        let level = Some(contrast.material());
        if variant == Variant::Cmf {
            return Self::from_dynamic(&SchemeCmf::with_sources(source, second, dark, level, Platform::Phone).scheme);
        }
        let scheme = DynamicScheme::from_spec(source, variant, dark, level, Platform::Phone, SPEC_VERSION).with_secondary_source_color_hct(second);
        Self::from_dynamic(&scheme)
    }

    /// A scheme built from explicit family colors, the way a custom baseline
    /// scheme is defined: each input sets the hue and chroma of one Material
    /// palette, and the algorithm assigns its tones.
    #[allow(clippy::too_many_arguments)]
    pub fn from_palettes(
        primary: Color,
        secondary: Color,
        tertiary: Color,
        neutral: Color,
        neutral_variant: Color,
        error: Color,
        variant: Variant,
        dark: bool,
        contrast: ContrastLevel,
    ) -> Self {
        let source: Hct = to_rgb(primary).into();
        let mut scheme = DynamicScheme::from_spec(source, variant, dark, Some(contrast.material()), Platform::Phone, SPEC_VERSION);
        let palette = |c: Color, family: Palette| {
            let hct: Hct = to_rgb(c).into();
            TonalPalette::by_variant(&hct, &variant, &family)
        };
        scheme.primary_palette = palette(primary, Palette::Primary);
        scheme.secondary_palette = palette(secondary, Palette::Secondary);
        scheme.tertiary_palette = palette(tertiary, Palette::Tertiary);
        scheme.neutral_palette = palette(neutral, Palette::Neutral);
        scheme.neutral_variant_palette = palette(neutral_variant, Palette::NeutralVariant);
        scheme.error_palette = palette(error, Palette::Error);
        Self::from_dynamic(&scheme)
    }

    /// The scheme for an existing Mandara palette: its accents and surfaces
    /// define the Material palettes, and the roles the palette owns are
    /// copied over so shell and widgets agree on them.
    pub fn for_palette(palette: &crate::palette::MandaraPalette, contrast: ContrastLevel) -> Self {
        let variant = Variant::TonalSpot;
        let mut roles = Self::from_palettes(
            palette.primary,
            palette.secondary,
            palette.tertiary,
            palette.surface_base,
            palette.surface_container,
            palette.urgent_coral,
            variant,
            palette.is_dark,
            contrast,
        );
        for (role, color) in [
            (Role::Primary, palette.primary),
            (Role::OnPrimary, palette.on_primary),
            (Role::Surface, palette.surface_base),
            (Role::SurfaceDim, palette.surface_dim),
            (Role::SurfaceContainerLow, palette.surface_container_low),
            (Role::SurfaceContainer, palette.surface_container),
            (Role::SurfaceContainerHigh, palette.surface_container_high),
            (Role::OnSurface, palette.on_surface),
            (Role::OnSurfaceVariant, palette.on_surface_variant),
            (Role::Outline, palette.outline),
        ] {
            roles.roles[role as usize] = color;
        }
        roles
    }

    /// One role's color.
    pub fn get(&self, role: Role) -> Color {
        self.roles[role as usize]
    }

    /// Sets one role, for a scheme assembled by hand.
    pub fn set(&mut self, role: Role, color: Color) {
        self.roles[role as usize] = color;
    }

    /// `(token_name, color)` for every role, in Material's order.
    pub fn tokens(&self) -> impl Iterator<Item = (&'static str, Color)> + '_ {
        Role::ALL.into_iter().map(|role| (role.name(), self.get(role)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::SchemeVariant;

    #[test]
    fn every_role_resolves_for_every_variant_and_contrast() {
        let seed = Color::hex("#1f8a9e");
        for variant in SchemeVariant::ALL {
            for contrast in ContrastLevel::ALL {
                for dark in [true, false] {
                    let roles = MaterialRoles::from_source(seed, Some(Color::hex("#c98b4a")), variant.to_material(), dark, contrast);
                    assert_eq!(roles.tokens().count(), Role::COUNT);
                    for (name, color) in roles.tokens() {
                        assert!(color.alpha() > 0.0, "{variant:?} {contrast:?} dark={dark}: {name} is transparent");
                    }
                }
            }
        }
    }

    #[test]
    fn content_pairs_stay_readable_at_every_contrast() {
        let seed = Color::hex("#1f8a9e");
        for contrast in ContrastLevel::ALL {
            for dark in [true, false] {
                let r = MaterialRoles::from_source(seed, None, Variant::TonalSpot, dark, contrast);
                for (fg, bg) in [
                    (Role::OnPrimary, Role::Primary),
                    (Role::OnPrimaryContainer, Role::PrimaryContainer),
                    (Role::OnSecondary, Role::Secondary),
                    (Role::OnSecondaryContainer, Role::SecondaryContainer),
                    (Role::OnTertiary, Role::Tertiary),
                    (Role::OnTertiaryContainer, Role::TertiaryContainer),
                    (Role::OnError, Role::Error),
                    (Role::OnErrorContainer, Role::ErrorContainer),
                    (Role::OnSurface, Role::Surface),
                    (Role::OnSurfaceVariant, Role::SurfaceContainerHigh),
                    (Role::InverseOnSurface, Role::InverseSurface),
                ] {
                    let ratio = r.get(fg).contrast_ratio(r.get(bg));
                    assert!(ratio >= 3.0, "{contrast:?} dark={dark}: {fg:?} on {bg:?} is {ratio:.2}");
                }
            }
        }
    }

    #[test]
    fn for_palette_keeps_the_roles_mandara_owns() {
        let p = crate::catalog::find(crate::catalog::DEFAULT_THEME).unwrap().palette(true);
        let r = MaterialRoles::for_palette(&p, ContrastLevel::Standard);
        assert_eq!(r.get(Role::Primary), p.primary);
        assert_eq!(r.get(Role::OnPrimary), p.on_primary);
        assert_eq!(r.get(Role::Surface), p.surface_base);
        assert_eq!(r.get(Role::OnSurface), p.on_surface);
        assert_eq!(r.get(Role::Outline), p.outline);
    }

    #[test]
    fn higher_contrast_separates_text_from_surface() {
        let seed = Color::hex("#6a8d3a");
        let separated = |level| {
            let r = MaterialRoles::from_source(seed, None, Variant::TonalSpot, false, level);
            r.get(Role::OnSurface).contrast_ratio(r.get(Role::Surface))
        };
        assert!(separated(ContrastLevel::High) >= separated(ContrastLevel::Medium));
        assert!(separated(ContrastLevel::Medium) >= separated(ContrastLevel::Standard));
    }
}
