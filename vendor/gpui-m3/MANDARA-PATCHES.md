# Mandara patches to `gpui-m3`

Vendored from [gpui-m3](https://github.com/chrx3/gpui-m3) `0.2.4` (crates.io,
MIT OR Apache-2.0, `LICENSE-MIT` / `LICENSE-APACHE`) and ported to the GPUI
revision the workspace pins (`vendor/gpui`): gpui-m3 is written against the
published `gpui 0.2.2`, which shares its version number with Mandara's zed
revision but not its API. Mandara depends on it through
`[workspace.dependencies]`, and the workspace's `[patch.crates-io]` resolves
gpui-m3's own `gpui` dependency to the same vendored copy, so the binary has
one GPUI (two copies' types do not mix).

Not vendored: examples, docs, dev-dependencies and profiles. The published
manifest was reduced to the library's dependencies and features in
`Cargo.toml` (its own empty `[workspace]`, `publish = false`); the root
workspace excludes it like the other vendored roots.

## 1. Google Sans Flex instead of Inter and Roboto

Mandara bundles and registers its own faces
(`crates/mandara-ui/assets/fonts`), so gpui-m3 must not bring or register
fonts of its own:

- `theme::FONT_FAMILY` and `theme::ROBOTO_FONT_FAMILY` are both
  `"Google Sans Flex"` (Roboto was the display face; one family keeps headings
  and body text consistent).
- `theme::MONO_FONT_FAMILY` is `theme::mono_font_family()`, set by the app
  with `set_mono_font_family`: Mandara picks it from the desktop's own
  monospace (fontconfig), not a hard-coded DejaVu / Consolas / Menlo.
- `init` no longer loads font bytes; it registers the baseline theme, the
  motion settings and the key bindings only.
- `assets/fonts/` (Inter and Roboto with their OFL files) is removed.

## 2. Material Symbols Rounded for icons

`Icon` draws a glyph of Material Symbols Rounded instead of an SVG whenever the
icon is still:

- `components/icon.rs` reads the font's own name → codepoint table
  (`assets/icons/material-symbols.codepoints`, from the same
  google/material-design-icons tree as the font), mapping a library name to
  its symbol: the name with `-` as `_`, or an alias where Material has no
  symbol of that name (`material_alias`: `alert` → `warning`, `trash` →
  `delete`, …). A name with no symbol falls back to its SVG.
- A rotated or scaled icon keeps its SVG: GPUI 0.2 transforms SVG sprites only
  (`Svg::with_transformation`), not text. The same applies to a full
  `*.svg` asset path, which stays the app's own icon.
- The SVG set is still vendored as that fallback, and `MandaraAssets`
  (`crates/mandara-ui/src/icons.rs`) serves its `m3/icons/…` paths.
- The variable font's `FILL` axis is not exposed by GPUI, so `star-fill` draws
  the same outline as `star`.

## 3. Port to the pinned GPUI revision

Mechanical adaptations to the API of `vendor/gpui` (each keeps gpui-m3's
behaviour; the pinned revision's signature is named):

- `window.focus(&handle)` → `window.focus(&handle, cx)` and
  `window.blur()` → `window.blur(cx)` (`Window::focus` / `blur` take the app).
  The `focus` methods of `TextField`, `TextArea`, `CodeEditor` and
  `ImageCropper` take `cx` for the same reason.
- `ElementId::NamedChild(Box::new(id), part)` → the same with `.into()`: the
  variant holds an `Arc<ElementId>`.
- `ContentMask { bounds }` → `ContentMask::rect(bounds)` (Mandara's rounded
  content masks add a `corner_radii` field, zero for a rectangle).
- `BoxShadow { … }` gains `inset: false`.
- `window.paint_image(bounds, radii, image, frame, grayscale)` →
  `paint_image(bounds, bounds, radii, image, frame, grayscale)`: the pinned
  revision paints a sub-rectangle of an image, and the same bounds keep the
  old placement.
- `line.paint(origin, line_height, window, cx)` →
  `line.paint(origin, line_height, TextAlign::Left, None, window, cx)`.
- `flex_shrink()` → `flex_shrink(1.0)` (the factor is explicit now).
- `cx.update(…)` returns the closure's value instead of a `Result`: the
  `.ok()` and `.unwrap_or(…)` around it are gone.
- `gpui::Corner` → `gpui::Anchor` (imported `as Corner` where the code reads
  `Corner::TopLeft`); the match on it covers the four extra center variants
  (`Top*` opens down, `Bottom*` up).
- `handle.max_offset().height` → `.y` (`max_offset` returns a `Point`).
- `Shaper::secondary()` → `secondary(cx)`.
- `UniformList::track_scroll(self.scroll.clone())` →
  `track_scroll(&self.scroll)`.
- `KeyBinding::new` takes a `&'static str`: the six `ctrl-`/`alt-` word
  bindings of the code editor leak their names once per process.
- `.font_size(…)` on a `Div` → `.text_size(…)`.
- `ScrollWheelEvent` → `ScrollEvent`, `.on_scroll_wheel(…)` → `.on_scroll(…)`.
- `text_area::Layout` is not `Clone` (`WrappedLine` is not): it is taken out of
  the prepaint state with `mem::take`.
- `Keystroke::parse` takes a `&'static str`: the suggestion test's helper takes
  `&'static str` too.

## 4. Colours on `LinearProgress`, `WavyProgress`'s end point

`LinearProgress` took only a height and drew the scheme's `primary` on
`secondary_container`. Mandara's meters pass their own fill and track colours
(a media gradient's start colour, a translucent track over glass), so it gains
`color` / `track_color` setters, like `WavyProgress`. `WavyProgress` also
gains `dot_color` for its end point (the same colour by default): Mandara's
meters give the point their second accent colour.

## 5. Height on `WavyProgress`

Its wave was fixed at Material's 12 px. Mandara's meters are 4–8 px thick and
keep an exact height, so changing a progress design never moves the layout
around it. It gains `height`, and the stroke, gap, amplitude and wavelength
scale with it (identical at 12 px).

## 6. Motion scheme from the shell

Mandara has one motion setting for the whole desktop. gpui-m3's spring helpers
(`Spring::spatial*`, `effects*`) now read a process-wide scheme
(`motion::set_scheme`, wired from `mandara-ui`'s style application), so the
Material widgets switch between Expressive and Standard with the rest of the
shell instead of always playing Expressive springs. Effects springs are the
same in both schemes, and the original constants remain as the Expressive
values (and for tests).

## 7. No shadow on grouped menu cards

A grouped `Menu` gives every group its own card with `shadow_pop`. In
Mandara's Poster context menu those cards sit inside a card that already
carries the panel elevation, with 4 px between groups: the groups' 28 px
blurred shadows overlap into a dark, muddy band and the stack reads as
several floating layers. The groups keep their tonal
`s.surface_container` fill and radius, and the one outer surface keeps the
elevation (the same flat groups the launcher's Poster look draws by hand).

## 8. Shared wave geometry

`wave` exposes the pure geometry and clock of `WavyProgress` (Material's
12 px stroke/gap/amplitude/wavelength scaled to a height, the wave height
at `x` and the one-wavelength-per-second travel phase). `WavyProgress`
uses it for its active wave, and Mandara's software-painted desktop
widgets call the same functions on their tiny-skia canvas so the wavy
progress in Studio and on the wallpaper is the same Material Expressive
wave (same geometry, speed and frame rate). Behaviour is unchanged.

## Updating

Re-vendoring a newer gpui-m3 means replaying these sections against the new
source; the GPUI API section shrinks as GPUI's API converges.

## 3. No X11 in the workspace

`Cargo.toml` depends on `gpui` with `default-features = false` (the workspace
patches it to the vendored pure-Wayland build), so gpui-m3 does not pull X11
crates into `Cargo.lock`.
