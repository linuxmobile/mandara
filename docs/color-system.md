# The Material color system

Mandara's colors follow the Material 3 color system, and Material 3 Expressive keeps that system unchanged. This page explains where a scheme comes from, what every role means, and how Mandara turns a wallpaper or a theme file into the colors you see. [Color science](color-science.md) is the short version, and [App themes](app-themes.md) covers sending the result to other apps.

The sources are Google's Material Design 3 pages at <https://m3.material.io/styles/color> (overview, roles, choosing a scheme, baseline, dynamic source, advanced customization and resources), plus the open-source [Material Color Utilities](https://github.com/material-foundation/material-color-utilities) that implement the algorithm.

## What dynamic color is

Dynamic color takes one **source color** and generates a whole accessible color scheme from it. If the source changes, the interface changes with it. A source can be:

- **User-generated:** a color quantized from your wallpaper.
- **Content-based:** a color quantized from in-app content, such as album art or a podcast cover.
- **Hand-picked:** a brand color chosen by a designer.

The alternative is **static color**, where every value is fixed. Material ships a **baseline** static scheme as its default, and a product can also define a **custom brand** scheme from its own colors.

Either way the interface is painted by number: each element asks for a **color role** such as `primary` or `on_surface`, and the scheme decides which color that role holds. Roles are the contract. Hex values are the implementation.

## HCT: hue, chroma, tone

Material defines colors in **HCT**, a space built from CAM16 hue and chroma plus L* tone.

| Dimension | Range | Meaning |
| --- | --- | --- |
| Hue | 0 to 360 degrees, circular | The color family: red, orange, yellow, green, blue, violet |
| Chroma | 0 to about 120 | Colorfulness. 0 is grey, black or white; higher is more vivid |
| Tone | 0 to 100 | Lightness. 0 is black, 100 is white |

Tone matters most for accessibility because it drives contrast: two colors with a large tone difference contrast strongly. HCT is not interchangeable with HSL or HSV. The same perceived brightness has one tone but can have different HSL lightness values, so convert instead of comparing numbers across spaces.

A tonal palette is one hue and chroma sampled at fixed tones: 0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 95, 98, 99 and 100. Some palettes carry more steps. Tone 40 of the primary palette is written `primary40`.

## From source to roles

1. **Pick a source color.** Quantize an image with the Celebi quantizer (Wu's color space with weighted k-means), score the clusters by chroma and population, and take the winner. Or use a color the designer chose.
2. **Generate key colors.** The algorithm adjusts hue and chroma to make five families: primary, secondary, tertiary, neutral and neutral variant. Error is a sixth, mostly fixed family.
3. **Build tonal palettes.** Each family becomes a palette of tones.
4. **Assign tones to roles.** A role such as `primary` takes a defined tone from a defined palette. Light and dark themes are two assignments of the same roles.
5. **Paint the UI.** Components ask for roles, never raw tones.

Because the tone assignments are designed as pairs, `on_primary` is guaranteed to be readable on `primary`, and `on_surface` on every surface. Mixing roles from different pairs is what breaks contrast.

## Color roles

There are 26 core roles in six groups, plus optional add-on roles. The full Material set is larger: 49 named roles in the current scheme, and the 2026 Expressive spec adds dim accent roles.

### Primary

Use primary for the most prominent components: the FAB, high-emphasis buttons and active states.

| Role | Use |
| --- | --- |
| `primary` | High-emphasis fills, text and icons against surface |
| `on_primary` | Text and icons on `primary` |
| `primary_container` | Standout fill for key components, such as the FAB |
| `on_primary_container` | Text and icons on `primary_container` |

### Secondary

Use secondary for less prominent components, such as filter chips and tonal buttons.

| Role | Use |
| --- | --- |
| `secondary` | Less prominent fills, text and icons against surface |
| `on_secondary` | Text and icons on `secondary` |
| `secondary_container` | Recessive fill for tonal buttons and selected states |
| `on_secondary_container` | Text and icons on `secondary_container` |

### Tertiary

Use tertiary for contrasting accents that balance primary and secondary, or that draw attention to a small element such as a badge or an input field.

| Role | Use |
| --- | --- |
| `tertiary` | Complementary fills, text and icons against surface |
| `on_tertiary` | Text and icons on `tertiary` |
| `tertiary_container` | Complementary container fill |
| `on_tertiary_container` | Text and icons on `tertiary_container` |

### Error

Use error for mistakes and destructive states, such as a wrong password. Error is static by default: it keeps its meaning in dynamic schemes, but still adapts to light and dark.

| Role | Use |
| --- | --- |
| `error` | Urgent fills, icons and text against surface |
| `on_error` | Text and icons on `error` |
| `error_container` | Attention-grabbing fill against surface |
| `on_error_container` | Text and icons on `error_container` |

### Surface

Surfaces are the neutral backgrounds. Containers create hierarchy above them, from lowest to highest emphasis. Text and icons use `on_surface` or `on_surface_variant` on all of them.

| Role | Use |
| --- | --- |
| `surface` | Default background of screens and sheets |
| `on_surface` | Text and icons on any surface or container |
| `on_surface_variant` | Lower-emphasis text and icons on any surface or container |
| `surface_dim` | The dimmest surface, for large quiet areas |
| `surface_bright` | The brightest surface, for areas that should stay bright in both themes |
| `surface_container_lowest` | Lowest-emphasis container |
| `surface_container_low` | Low-emphasis container, for cards and elevated buttons |
| `surface_container` | Default container, for navigation and app bars |
| `surface_container_high` | High-emphasis container, for drawers |
| `surface_container_highest` | Highest-emphasis container, for dialogs |
| `surface_variant` | Older variant surface role, still exported |
| `inverse_surface` | Fill for elements that contrast with the surrounding surface, such as snackbars |
| `inverse_on_surface` | Text and icons on `inverse_surface` |
| `surface_tint` | The primary tone used to tint elevated surfaces |
| `background` | Legacy page background, equal to `surface` in current schemes |
| `on_background` | Legacy content color on `background` |
| `shadow` | Shadow color |
| `scrim` | The black veil behind modals |

### Outline

| Role | Use |
| --- | --- |
| `outline` | Important boundaries, such as a text field border |
| `outline_variant` | Decorative boundaries and dividers, where other elements already provide contrast |

Do not swap them. `outline` is too strong for dividers, and `outline_variant` is too weak to define a target's boundary unless the target's own content carries the contrast.

### Fixed accent roles

Fixed roles keep the same tone in light and dark themes, unlike containers, which change. Use them when a color must stay put, such as a FAB that should look the same in both themes.

| Role | Use |
| --- | --- |
| `primary_fixed`, `secondary_fixed`, `tertiary_fixed` | Fill colors that stay fixed across themes |
| `primary_fixed_dim`, `secondary_fixed_dim`, `tertiary_fixed_dim` | A stronger, deeper version of the fixed color |
| `on_primary_fixed`, `on_secondary_fixed`, `on_tertiary_fixed` | Text and icons on the fixed color |
| `on_primary_fixed_variant`, `on_secondary_fixed_variant`, `on_tertiary_fixed_variant` | Lower-emphasis text and icons on the fixed color |

Avoid fixed roles where contrast matters: because they do not adapt to the theme, they can fail on one of them.

### Inverse and dim roles

`inverse_primary` is an action color on `inverse_surface`, such as a snackbar's text button. The 2026 spec also exposes `primary_dim`, `secondary_dim`, `tertiary_dim` and `error_dim`, deeper accents for moments that need less glow than the main accent.

## Static and dynamic schemes

| Scheme | Source | Changes with the user | Best for |
| --- | --- | --- | --- |
| Baseline | Material's hand-picked default | No | Starting a design, migrating an M2 app, enterprise products, iOS |
| Custom brand | Your brand colors | No | Products that must look the same everywhere |
| Dynamic user-generated | The user's wallpaper | Yes | Personalization, and products that want the latest Material behavior |
| Dynamic content-based | In-app imagery | Yes, as the content changes | Media players, feeds, photo tools, contained content areas |

You can mix them. A common pattern is a user-generated scheme for the shell and a content-based scheme for one contained area, such as the media controls next to album art. Limit a screen to two scheme sources, keep content-based color next to the content it comes from, and never replace a semantic color such as error.

Choosing is a product decision:

- Choose **static** when consistency matters more than personalization, when you are not ready for dynamic color, or when you are on a platform without it.
- Choose **dynamic** when personalization is the point, when colors should follow wallpaper or content, or when you want user-controlled contrast.

## Contrast levels

Color roles support three contrast levels, in both light and dark themes:

- **Standard** is the default. It mixes high and low contrast to express hierarchy and keep cognitive load low.
- **Medium** raises the minimum to about 3:1 for people who need more separation but find the highest level uncomfortable.
- **High** pushes essential content toward 7:1 (WCAG AAA) for the people who need it most.

Contrast is applied by the algorithm, not by hand. Components that use proper role pairs get it automatically. In Mandara this is the **Contrast** setting in Studio, stored at `/theme/adjustments/contrast`; an older `high_contrast` toggle is still read as high contrast.

## Advanced customization

Material's advanced color tools cover four ideas.

**Apply colors differently.** Combine two schemes on one screen, or remap a component's roles. Map roles by what the color does, not by what it looks like.

**Define static colors.** Add a semantic color, such as Success, and Material derives four roles from it: `success`, `on_success`, `success_container`, `on_success_container`. Harmonize it with the scheme if you want it to sit well; skip harmonization for brand or real-world colors that must stay exact.

**Define custom roles.** If the standard roles do not fit, define a new role from a Material palette, a light and dark tone, its pairings and its contrast rules. Prefer standard roles first.

**Adjust the algorithm.** You can supply your own baseline colors, define your own dynamic scheme by setting each family's hue and chroma, enable color fidelity so tones better match an input color, or harmonize a static color toward the primary hue.

Two practical rules from the guidelines:

- Pair roles as intended. `on_*` roles are guaranteed to work on their parent role; other combinations are not.
- Test a dynamic design under several sources (red, yellow, green, blue) and both themes, not one pretty wallpaper.

## How Mandara applies the system

Mandara generates a complete Material scheme in HCT with the Material Color Utilities algorithm, using the 2026 Expressive spec on the phone profile. The shell's palette then takes its values from those roles:

- **Surfaces** come from `surface`, `surface_dim`, `surface_container_low`, `surface_container` and `surface_container_high`. The surface ladder keeps Material's tone order: ascending in dark themes, descending in light ones.
- **Content** comes from `on_surface`, `on_surface_variant` and `outline`.
- **Accents** come from `primary`, `on_primary`, `primary_container`, `secondary` and `tertiary`.
- **Status colors** come from the error family, with Mandara's coral, emerald and amber signature hues harmonized toward the primary so they stay legible and keep their meaning.
- **The gpui-m3 widgets** receive a complete Material role set generated from the same colors, including the container and inverse pairs, rather than approximating each role from a handful of tokens.

Mandara offers the nine classic Material scheme styles plus CMF, which pairs the wallpaper's lead color with a second source color.

A few tokens are Mandara's own and have no Material role: the glass tint, the two specular rim colors, the primary glow and the accent gradient's end stop. They are the chromatic-glass material, not part of the Material scheme.

Wallpaper colors are re-ranked before the scheme is generated so a vivid color leads. A large muted sky should not flatten the desktop to grey. Theme changes crossfade in OKLCH, which is separate from the HCT generation step: HCT chooses the colors, OKLCH blends between them without passing through muddy greys.

Preset themes are authored as a handful of seeds per appearance in TOML. Mandara maps them onto a custom baseline scheme (primary, secondary, tertiary, neutral, neutral variant and error), then generates the same full role set, so presets and wallpaper schemes go through one pipeline.
