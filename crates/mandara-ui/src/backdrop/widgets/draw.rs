//! Paints a [`Composition`]'s marks into a plane (tiny-skia + the shared
//! text painter), with the widget's colours, opacity and optional soft
//! shadow / glow.

use mandara_config::desktop_widgets::{Effect, FontRole, Look, ShadowKind, Tone};
use mandara_core::shape::Shape;
use mandara_theme::Color;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Stroke, Transform};

use super::layout::{Composition, Cut, InkRole, Mark, MarkKind, Measure, TextStyle};
use crate::backdrop::paint::{WidgetFonts, icon_pixmap};
#[cfg(test)]
use crate::backdrop::paint::FontNames;
use crate::desktop::Ink;
use crate::lock::paint::{self as lp, Font, TextPainter};

mod raster;
pub use raster::RasterEffects;

/// Shadow / glow: blur radius and shadow drop, reference px; their opacity.
const EFFECT_BLUR_PX: f32 = 7.0;
const SHADOW_DROP_PX: f32 = 2.0;
const SHADOW_ALPHA: f32 = 0.5;
const GLOW_ALPHA: f32 = 0.75;
/// A sideways run of vertical text is turned this far.
const QUARTER_TURN_DEG: f32 = 90.0;
/// Box-blur passes (three approximate a Gaussian).
const BLUR_PASSES: usize = 3;
/// Margin a plane keeps around its marks for anti-aliasing, reference px.
pub const AA_MARGIN_PX: f32 = 2.0;
/// Arc segments per full turn.
const ARC_STEPS: f32 = 180.0;
const MIN_ARC_STEPS: usize = 8;
/// Wave polyline points per period.
const WAVE_STEPS_PER_PERIOD: f32 = 24.0;
/// Opacity of the area under a sparkline (of its line's).
const GRAPH_FILL_ALPHA: f32 = 0.16;
/// The glass plate's rim: its bright and dark ends.
const RIM_LIGHT_ALPHA: f32 = 0.38;
const RIM_SHADOW_ALPHA: f32 = 0.22;
/// Accents lighter than this get dark text on them.
const ON_ACCENT_SWITCH: f32 = 0.62;
const ON_ACCENT_DARK: f32 = 0.16;
const ON_ACCENT_LIGHT: f32 = 0.98;
/// Print paper (a polaroid's border) and the ink written on it.
const PAPER_L: f32 = 0.97;
const PAPER_C: f32 = 0.008;
const ON_PAPER_L: f32 = 0.26;
const ON_PAPER_C: f32 = 0.02;
/// Lightness and chroma of the accent's pastels (sticky notes, tabs).
const PASTEL_L: f32 = 0.9;
const PASTEL_C: f32 = 0.07;
/// Hue of the paper's faint warmth, degrees.
const PAPER_HUE: f32 = 85.0;
/// Surface lightness above which a palette is a light theme (its surface
/// sits near white, a dark theme's near black).
const LIGHT_SURFACE_L: f32 = 0.5;
/// How much darker than the surface a dark theme's always-dark pane sits:
/// a step of tone below the container beside it, never a pale flip.
const DARK_PANE_L_SCALE: f32 = 0.55;
/// The resolved colours of one widget.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Inks {
    pub fg: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// Theme primary and its on-colour (weather panels, suns).
    pub primary: Color,
    pub on_primary: Color,
    /// Tonal accent container (weather pastel chips).
    pub primary_container: Color,
    /// Elevated surface tones (weather cards and inner tiles).
    pub surface_low: Color,
    pub surface_high: Color,
    /// Shadow colour (the opposite of the ink's lightness).
    pub shadow: Color,
    /// The plate behind the widget (the theme's surface).
    pub plate: Color,
    /// The outline, the chrome (tape) and a directional shadow.
    pub outline: Color,
    pub chrome: Color,
    pub drop: Color,
    /// The theme's text colour (on shapes filled like the plate).
    pub on_plate: Color,
    /// A tonal container: the bar's surface tone, and its content colour.
    pub container: Color,
    pub on_container: Color,
    /// The always-dark pane tone (the text colour in a light theme, the
    /// surface darkened in a dark one) and the light ink written on it,
    /// so a two-tone card keeps its dark half dark in both themes.
    pub dark: Color,
    pub on_dark: Color,
    /// The theme's warning amber (the sun).
    pub warning: Color,
}

impl Inks {
    fn of(&self, role: InkRole) -> Color {
        match role {
            InkRole::Fg => self.fg,
            InkRole::Accent => self.accent,
            InkRole::OnAccent => self.on_accent,
            InkRole::Plate => self.plate,
            InkRole::Outline => self.outline,
            InkRole::Chrome => self.chrome,
            InkRole::Paper => paper(),
            InkRole::OnPaper => Color::oklch(ON_PAPER_L, ON_PAPER_C, PAPER_HUE),
            InkRole::OnPlate => self.on_plate,
            InkRole::Container => self.container,
            InkRole::OnContainer => self.on_container,
            InkRole::Dark => self.dark,
            InkRole::OnDark => self.on_dark,
            InkRole::AccentAlt(turn) => Color::oklch(self.accent.lightness(), self.accent.chroma(), self.accent.hue() + f32::from(turn)).gamut_mapped(),
            InkRole::OnAccentAlt(turn) => on_accent(Color::oklch(self.accent.lightness(), self.accent.chroma(), self.accent.hue() + f32::from(turn))),
            InkRole::Pastel(turn) => {
                Color::oklch(PASTEL_L, PASTEL_C, self.accent.hue() + f32::from(turn))
            }
            InkRole::Panel => self.primary,
            InkRole::OnPanel => self.on_primary,
            InkRole::Tint(_) => self.surface_low,
            InkRole::Soft(_) => self.primary_container,
            InkRole::Mist(_) => self.primary_container.mix(self.surface_high, 0.35),
            InkRole::Deep(_) => self.on_container,
            InkRole::Cloud => self.surface_high,
            InkRole::Warning => self.warning,
            InkRole::Sun => self.warning,
            InkRole::Fluff => Color::oklch(0.985, 0.004, self.primary.hue()),
            InkRole::Rgb(v) => Color::from_rgba8((v >> 16) as u8, (v >> 8) as u8, v as u8, u8::MAX),
            InkRole::OnRgb(v) => on_accent(Color::from_rgba8((v >> 16) as u8, (v >> 8) as u8, v as u8, u8::MAX)),
        }
    }

    /// Every role in one colour (the flat shadow / glow passes).
    fn flat(color: Color, accent: Color) -> Self {
        Inks { fg: color, accent, on_accent: color, primary: color, on_primary: color, primary_container: color, surface_low: color, surface_high: color, shadow: color, plate: color, outline: color, chrome: color, drop: color, on_plate: color, container: color, on_container: color, dark: color, on_dark: color, warning: color }
    }
}

/// Print paper (a polaroid's border).
pub fn paper() -> Color {
    Color::oklch(PAPER_L, PAPER_C, PAPER_HUE)
}

/// `#rrggbb` or `oklch(L C H)` (L as 0–1 or a percentage).
pub fn parse_color(s: &str) -> Option<Color> {
    let s = s.trim();
    if s.starts_with('#') {
        return Color::from_hex(s).ok();
    }
    let inner = s.strip_prefix("oklch(")?.strip_suffix(')')?;
    let mut it = inner.split([' ', ',', '/']).filter(|p| !p.is_empty());
    let l = it.next()?;
    let l = match l.strip_suffix('%') {
        Some(p) => p.parse::<f32>().ok()? / 100.0,
        None => l.parse::<f32>().ok()?,
    };
    let c = it.next()?.parse::<f32>().ok()?;
    let h = it.next()?.trim_end_matches("deg").parse::<f32>().ok()?;
    Some(Color::oklch(l.clamp(0.0, 1.0), c.max(0.0), h))
}

/// The ink that reads on `acc` (dark on a light accent, light on a dark
/// one), tinted with the accent's own hue.
fn on_accent(acc: Color) -> Color {
    if acc.lightness() > ON_ACCENT_SWITCH { Color::oklch(ON_ACCENT_DARK, acc.chroma() * 0.3, acc.hue()) } else { Color::oklch(ON_ACCENT_LIGHT, acc.chroma() * 0.2, acc.hue()) }
}

/// The theme colours the weather cards draw from.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ThemeColors {
    pub primary: Color,
    pub on_primary: Color,
    pub primary_container: Color,
    pub surface_low: Color,
    pub surface_high: Color,
}

/// Colours for `look` over a backdrop that gave `auto` (light ink over
/// dark wallpaper and vice versa, or over the plate when it has one);
/// `surface` is the theme's surface (the plate's colour).
pub fn inks(look: &Look, auto: &Ink, on_surface: Color, surface: Color, warning: Color, theme: ThemeColors) -> Inks {
    let pick = |tone: Tone, custom: &str, fallback: Color| match tone {
        Tone::Auto => fallback,
        Tone::OnSurface => on_surface,
        Tone::Accent => auto.accent,
        Tone::Custom => parse_color(custom).unwrap_or(fallback),
    };
    let fg = pick(look.tone, &look.custom_color, auto.fg);
    let acc = pick(look.accent, &look.custom_accent, auto.accent);
    let on_accent = on_accent(acc);
    let shadow = if fg.lightness() > 0.5 { Color::oklch(0.08, 0.0, 0.0) } else { Color::oklch(0.98, 0.0, 0.0) };
    let outline = pick(look.outline_tone, &look.outline_color, fg);
    let chrome = pick(look.chrome_tone, &look.chrome_color, acc);
    // A hard shadow defaults to the ink (neo-brutalist), a soft one to the
    // dark of the shadow effect.
    let drop_auto = if look.shadow == ShadowKind::Hard { fg } else { Color::oklch(0.08, 0.0, 0.0) };
    let drop = pick(look.shadow_tone, &look.shadow_color, drop_auto);
    // A tonal container: the bar's own surface tone, untinted. Principal
    // surfaces (a clock's dial, a tile face) sit on the bar colour; the
    // accent is for the small marks on them, not for filling them.
    let container = surface;
    // The always-dark pane: the text colour (near black) on a light
    // surface, the surface darkened on a dark one — dark in both themes,
    // with the light tone as its ink either way.
    let (dark, on_dark) = if surface.lightness() > LIGHT_SURFACE_L {
        (on_surface, surface)
    } else {
        (Color::oklch(surface.lightness() * DARK_PANE_L_SCALE, surface.chroma(), surface.hue()).gamut_mapped(), on_surface)
    };
    Inks { fg, accent: acc, on_accent, primary: theme.primary, on_primary: theme.on_primary, primary_container: theme.primary_container, surface_low: theme.surface_low, surface_high: theme.surface_high, shadow, plate: surface, outline, chrome, drop, on_plate: on_surface, container, on_container: on_surface, dark, on_dark, warning }
}

/// The font family of a role (`fonts.custom` holds the widget's own).
pub fn family<'a>(fonts: &WidgetFonts<'a>, role: FontRole) -> &'a str {
    let role = if fonts.role_override == FontRole::Widgets { role } else { fonts.role_override };
    match role {
        FontRole::Widgets => &fonts.names.widgets,
        FontRole::Display => &fonts.names.display,
        FontRole::Ui => &fonts.names.ui,
        FontRole::Arabic => &fonts.names.arabic,
        FontRole::Mono => &fonts.names.mono,
        FontRole::Scripture if fonts.names.scripture.is_empty() => &fonts.names.arabic,
        FontRole::Scripture => &fonts.names.scripture,
        FontRole::Hadith if fonts.names.hadith.is_empty() => &fonts.names.arabic,
        FontRole::Hadith => &fonts.names.hadith,
        FontRole::Custom if fonts.custom.is_empty() => &fonts.names.widgets,
        FontRole::Custom => fonts.custom,
    }
}

/// [`Measure`] with the real fonts.
pub struct Measurer<'a, 'fonts> {
    pub text: &'a mut TextPainter,
    pub fonts: &'a WidgetFonts<'fonts>,
}

impl Measure for Measurer<'_, '_> {
    fn measure(&mut self, text: &str, s: &TextStyle) -> (f32, f32) {
        let font = Font { family: family(self.fonts, s.role), size: s.size, weight: s.weight, tabular: true, tracking: s.tracking, roundness: s.roundness };
        self.text.measure(text, &font)
    }
}

/// A shadow of the whole widget, physical px.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Drop {
    pub offset: (f32, f32),
    /// 0 = hard.
    pub blur: f32,
    pub opacity: f32,
}

impl Drop {
    /// `look`'s shadow at `k` physical px per reference px.
    pub fn of(look: &Look, k: f32) -> Option<Self> {
        let (x, y) = look.shadow_offset();
        match look.shadow {
            ShadowKind::None => None,
            ShadowKind::Hard => Some(Drop { offset: (x * k, y * k), blur: 0.0, opacity: look.shadow_opacity() }),
            ShadowKind::Soft => Some(Drop { offset: (x * k, y * k), blur: look.shadow_blur() * k, opacity: look.shadow_opacity() }),
        }
    }
}

/// How a plane is painted.
pub struct Style<'a> {
    /// The widget's families ([`crate::backdrop::paint::FontNames::for_look`]).
    pub fonts: WidgetFonts<'a>,
    pub inks: Inks,
    pub opacity: f32,
    pub effect: Effect,
    /// Shadow / glow strength (1 = as designed).
    pub strength: f32,
    /// Physical px per reference px.
    pub k: f32,
    /// The widget's directional shadow.
    pub drop: Option<Drop>,
}

/// Extra margin the effect needs around the marks, physical px.
pub fn effect_margin(effect: Effect, k: f32) -> f32 {
    match effect {
        Effect::None => AA_MARGIN_PX * k,
        Effect::Shadow | Effect::Glow => {
            (EFFECT_BLUR_PX * BLUR_PASSES as f32 + SHADOW_DROP_PX + AA_MARGIN_PX) * k
        }
    }
}

/// Extra margin `look`'s effect and shadow need around the marks,
/// physical px.
pub fn look_margin(look: Option<&Look>, k: f32) -> f32 {
    let effect = effect_margin(look.map(|l| l.effect).unwrap_or_default(), k);
    let drop = look.and_then(|l| Drop::of(l, k)).map_or(0.0, |d| {
        d.offset.0.abs().max(d.offset.1.abs()) + d.blur + AA_MARGIN_PX * k
    });
    effect.max(drop)
}

/// Paints the marks with `live == live` (every mark for `None`) into
/// `pm`, whose top-left is at `origin` in the composition's coordinates.
pub fn paint(pm: &mut PixmapMut<'_>, text: &mut TextPainter, comp: &Composition, live: Option<bool>, origin: (f32, f32), st: &Style<'_>) {
    let marks: Vec<&Mark> = comp.marks.iter().filter(|m| live.is_none_or(|l| m.live == l) && m.opacity > 0.0).collect();
    if marks.is_empty() {
        return;
    }
    let shift = (-origin.0, -origin.1);
    // Shapes on paper or a plate don't cast their own shadow: only what
    // stands on the desktop does.
    let casts = |m: &Mark| {
        !matches!(m.ink, InkRole::OnAccent | InkRole::OnAccentAlt(_) | InkRole::OnPaper | InkRole::OnPlate | InkRole::OnDark | InkRole::OnPanel)
    };
    let drops = |m: &&&Mark| casts(m) && m.casts;
    if let Some(d) = st.drop {
        let flat = Inks::flat(st.inks.drop, st.inks.drop);
        let alpha = d.opacity * st.opacity;
        if d.blur <= 0.0 {
            for m in marks.iter().filter(drops) {
                draw(pm, text, m, (shift.0 + d.offset.0, shift.1 + d.offset.1), &flat, &st.fonts, alpha);
            }
        } else if let Some(mut tmp) = Pixmap::new(pm.width(), pm.height()) {
            for m in marks.iter().filter(drops) {
                draw(&mut tmp.as_mut(), text, m, (shift.0 + d.offset.0, shift.1 + d.offset.1), &flat, &st.fonts, alpha);
            }
            box_blur(&mut tmp.as_mut(), (d.blur / BLUR_PASSES as f32).round().max(1.0) as usize);
            pm.draw_pixmap(0, 0, tmp.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
    }
    if st.effect != Effect::None {
        let (color, alpha, drop) = match st.effect {
            Effect::Shadow => (st.inks.shadow, SHADOW_ALPHA, SHADOW_DROP_PX * st.k),
            _ => (st.inks.fg, GLOW_ALPHA, 0.0),
        };
        let flat = Inks::flat(color, if st.effect == Effect::Glow { st.inks.accent } else { color });
        let alpha = (alpha * st.strength).clamp(0.0, 1.0);
        // Blurred on its own (a drop shadow under it stays as it is).
        let scratch = if st.drop.is_some() { Pixmap::new(pm.width(), pm.height()) } else { None };
        let mut glow_marks = |target: &mut PixmapMut<'_>| {
            for m in &marks {
                // A plate casts a shadow but never glows.
                let glowing_plate = st.effect == Effect::Glow && matches!(m.ink, InkRole::Plate | InkRole::Paper);
                if casts(m) && !glowing_plate {
                    draw(target, text, m, (shift.0, shift.1 + drop), &flat, &st.fonts, alpha * st.opacity);
                }
            }
            box_blur(target, (EFFECT_BLUR_PX * st.k).round().max(1.0) as usize);
        };
        match scratch {
            Some(mut tmp) => {
                glow_marks(&mut tmp.as_mut());
                pm.draw_pixmap(0, 0, tmp.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            }
            None => glow_marks(pm),
        }
    }
    // The stacked cut: back digits are composited erased under the
    // front glyphs (see [`knockout_plane`]) at the first cut mark;
    // front digits then draw over the channel in their turn.
    let mut cut_done = !(marks.iter().any(|m| m.cut == Cut::Back) && marks.iter().any(|m| matches!(m.cut, Cut::Front { .. })));
    for m in &marks {
        if m.cut == Cut::Back {
            if !cut_done {
                cut_done = true;
                let flat = Inks::flat(Color::hex("#ffffff"), Color::hex("#ffffff"));
                let backs: Vec<&Mark> = marks.iter().copied().filter(|m| m.cut == Cut::Back).collect();
                let fronts: Vec<&Mark> = marks.iter().copied().filter(|m| matches!(m.cut, Cut::Front { .. })).collect();
                let gap = fronts.iter().filter_map(|m| if let Cut::Front { cut_gap } = m.cut { Some(cut_gap) } else { None }).fold(0.0, f32::max);
                let digit = fronts.iter().filter_map(|m| if let MarkKind::Text { style, .. } = &m.kind { Some(style.size) } else { None }).fold(0.0, f32::max);
                knockout_plane(
                    pm,
                    &mut |target, phase| match phase {
                        CutPhase::Back => {
                            for b in &backs {
                                draw(target, text, b, shift, &st.inks, &st.fonts, st.opacity);
                            }
                        }
                        CutPhase::FrontMask => {
                            for f in &fronts {
                                draw(target, text, f, shift, &flat, &st.fonts, st.opacity);
                            }
                        }
                    },
                    gap,
                    digit,
                );
            }
            continue;
        }
        draw(pm, text, m, shift, &st.inks, &st.fonts, st.opacity);
    }
}

fn solid(c: Color, opacity: f32) -> Paint<'static> {
    lp::solid(c, opacity)
}

fn stroke(width: f32) -> Stroke {
    Stroke { width: width.max(0.1), line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }
}

fn polyline(pts: impl Iterator<Item = (f32, f32)>, close: bool) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    for (i, (x, y)) in pts.enumerate() {
        if i == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
    }
    if close {
        pb.close();
    }
    pb.finish()
}

fn draw(pm: &mut PixmapMut<'_>, text: &mut TextPainter, m: &Mark, (dx, dy): (f32, f32), inks: &Inks, fonts: &WidgetFonts<'_>, opacity: f32) {
    let color = inks.of(m.ink);
    let alpha = (m.opacity * opacity).clamp(0.0, 1.0);
    let t = Transform::identity();
    match &m.kind {
        MarkKind::Text { text: s, style, x, y, .. } => {
            let font = Font { family: family(fonts, style.role), size: style.size, weight: style.weight, tabular: true, tracking: style.tracking, roundness: style.roundness };
            // `trim_top` (the stacked digits' top leading) lifts the
            // glyphs above the mark's top; every pass through this
            // `draw` — main, shadow and glow alike — follows them.
            text.draw(pm, s, &font, x + dx, y + dy - m.trim_top, color, alpha);
        }
        MarkKind::SlantText { text: s, style, x, y, w, h, slant } => {
            // Shaped upright into a scratch line, then sheared into place.
            let font = Font { family: family(fonts, style.role), size: style.size, weight: style.weight, tabular: true, tracking: style.tracking, roundness: style.roundness };
            let Some(mut line) = Pixmap::new(w.ceil().max(1.0) as u32, h.ceil().max(1.0) as u32) else { return;
            };
            text.draw(&mut line.as_mut(), s, &font, 0.0, 0.0, color, 1.0);
            // Leaning right means the top moves right: x' = x − slant·(y − h).
            let t = Transform::from_row(1.0, 0.0, -slant, 1.0, x + dx + slant * h, y + dy);
            let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, opacity: alpha, ..PixmapPaint::default() };
            pm.draw_pixmap(0, 0, line.as_ref(), &paint, t, None);
        }
        MarkKind::SideText { text: s, style, x, y, w, h, clockwise } => {
            // Shaped upright into a scratch line, then turned into place.
            let font = Font { family: family(fonts, style.role), size: style.size, weight: style.weight, tabular: true, tracking: style.tracking, roundness: style.roundness };
            let Some(mut line) = Pixmap::new(h.ceil().max(1.0) as u32, w.ceil().max(1.0) as u32) else { return;
            };
            // Opaque first, faded as a whole: joined glyphs overlap, and
            // fading each would brighten the joins.
            text.draw(&mut line.as_mut(), s, &font, 0.0, 0.0, color, 1.0);
            let degrees = if *clockwise { QUARTER_TURN_DEG } else { -QUARTER_TURN_DEG };
            draw_rotated(pm, &line, degrees, (x + dx + w / 2.0, y + dy + h / 2.0), alpha);
        }
        MarkKind::Poly { pts } => {
            if let Some(p) = polyline(pts.iter().map(|p| (p.0 + dx, p.1 + dy)), true) {
                pm.fill_path(&p, &solid(color, alpha), FillRule::Winding, t, None);
            }
        }
        MarkKind::Line { a, b, width } => {
            if let Some(p) = polyline([(a.0 + dx, a.1 + dy), (b.0 + dx, b.1 + dy)].into_iter(), false) {
                pm.stroke_path(&p, &solid(color, alpha), &stroke(*width), t, None);
            }
        }
        MarkKind::Arc { c, r, width, start, sweep } => {
            let steps = ((sweep.abs() / std::f32::consts::TAU * ARC_STEPS).ceil() as usize).max(MIN_ARC_STEPS);
            let full = (sweep.abs() - std::f32::consts::TAU).abs() < 1e-4;
            let pts = (0..=steps).map(|i| {
                let a = start + sweep * i as f32 / steps as f32;
                (c.0 + dx + r * a.cos(), c.1 + dy + r * a.sin())
            });
            if let Some(p) = polyline(pts, full) {
                pm.stroke_path(&p, &solid(color, alpha), &stroke(*width), t, None);
            }
        }
        MarkKind::Disc { c, r } => lp::fill(pm, &lp::circle(c.0 + dx, c.1 + dy, *r), &solid(color, alpha)),
        MarkKind::Plate { x, y, w, h, radius, rim, shape } => {
            // A rounded rectangle keeps its exact arcs (as plates always
            // were); any other shape is the shared outline.
            let path = |x: f32, y: f32, w: f32, h: f32, r: f32| {
                if shape.is_rect() { lp::rounded_rect(x, y, w, h, r) } else { shape.skia_path(x, y, w, h) }
            };
            lp::fill(pm, &path(x + dx, y + dy, *w, *h, *radius), &solid(color, alpha));
            // (Not in the flat shadow / glow pass, where every ink is one.)
            if *rim > 0.0 && inks.fg != inks.plate {
                // The chromatic-glass rim: bright top-left fading into a
                // soft bottom-right shadow.
                let inset = rim / 2.0;
                let edge = path(x + dx + inset, y + dy + inset, w - rim, h - rim, (radius - inset).max(0.0));
                let paint = lp::linear((x + dx, y + dy), (x + dx + w, y + dy + h), lp::skia(Color::oklch(1.0, 0.0, 0.0), RIM_LIGHT_ALPHA * alpha), lp::skia(Color::oklch(0.0, 0.0, 0.0), RIM_SHADOW_ALPHA * alpha));
                lp::stroke(pm, &edge, &paint, *rim);
            }
        }
        MarkKind::Shaped { x, y, w, h, shape, width } => {
            let path = shape.skia_path(x + dx, y + dy, *w, *h);
            if *width > 0.0 { lp::stroke(pm, &path, &solid(color, alpha), *width) } else { lp::fill(pm, &path, &solid(color, alpha)) }
        }
        MarkKind::Polyline { pts, width } => {
            if let Some(p) = polyline(pts.iter().map(|p| (p.0 + dx, p.1 + dy)), false) {
                pm.stroke_path(&p, &solid(color, alpha), &stroke(*width), t, None);
            }
        }
        MarkKind::Image { x, y, w, h, pic, shape, turn } => draw_image(pm, &pic.pixmap, (x + dx, y + dy, *w, *h), *shape, *turn, alpha),
        MarkKind::Mask { x, y, w, h, mask } => {
            let src = &mask.pixmap;
            let Some(mut tinted) = Pixmap::new(src.width(), src.height()) else { return;
            };
            let [r, g, b, _] = color.to_rgba8();
            for (out, m) in tinted.pixels_mut().iter_mut().zip(src.pixels()) {
                let a = m.alpha();
                if let Some(p) = tiny_skia::PremultipliedColorU8::from_rgba(mul(r, a), mul(g, a), mul(b, a), a) {
                    *out = p;
                }
            }
            let t = Transform::from_scale(w / src.width() as f32, h / src.height() as f32).post_translate(x + dx, y + dy);
            let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, opacity: alpha, ..PixmapPaint::default() };
            pm.draw_pixmap(0, 0, tinted.as_ref(), &paint, t, None);
        }
        MarkKind::Rect { x, y, w, h, radius, width } => {
            let path = lp::rounded_rect(x + dx, y + dy, *w, *h, *radius);
            if *width > 0.0 { lp::stroke(pm, &path, &solid(color, alpha), *width) } else { lp::fill(pm, &path, &solid(color, alpha)) }
        }
        MarkKind::RectCorners { x, y, w, h, corners, width } => {
            let path = lp::rounded_rect_corners(x + dx, y + dy, *w, *h, *corners);
            if *width > 0.0 { lp::stroke(pm, &path, &solid(color, alpha), *width) } else { lp::fill(pm, &path, &solid(color, alpha)) }
        }
        MarkKind::Wave { x, y, w, amp, waves, width, phase } => {
            let wavelength = if *waves > 0.0 { w / waves } else { *w };
            let pts = gpui_m3::wave::sample(x + dx, x + dx + w, y + dy, *amp, wavelength, *phase, wavelength / WAVE_STEPS_PER_PERIOD);
            if let Some(p) = polyline(pts.into_iter(), false) {
                pm.stroke_path(&p, &solid(color, alpha), &stroke(*width), t, None);
            }
        }
        MarkKind::Icon { name, x, y, size } => {
            if let Some(icon) = icon_pixmap(name, size.round().max(1.0) as u32, color) {
                let paint = PixmapPaint { opacity: alpha, ..PixmapPaint::default() };
                pm.draw_pixmap((x + dx).round() as i32, (y + dy).round() as i32, icon.as_ref(), &paint, t, None);
            }
        }
        MarkKind::Graph { x, y, w, h, values, width } => {
            if values.len() < 2 {
                return;
            }
            let n = values.len() - 1;
            let pt = |i: usize, v: f32| {
                (x + dx + w * i as f32 / n as f32, y + dy + h * (1.0 - v.clamp(0.0, 1.0)))
            };
            let line = values.iter().enumerate().map(|(i, v)| pt(i, *v));
            let area = line.clone().chain([(x + dx + w, y + dy + h), (x + dx, y + dy + h)]);
            if let Some(p) = polyline(area, true) {
                pm.fill_path(&p, &solid(color, alpha * GRAPH_FILL_ALPHA), FillRule::Winding, t, None);
            }
            if let Some(p) = polyline(line, false) {
                pm.stroke_path(&p, &solid(color, alpha), &stroke(*width), t, None);
            }
        }
    }
}

/// `c × a / 255`, rounded.
fn mul(c: u8, a: u8) -> u8 {
    ((u16::from(c) * u16::from(a) + 127) / 255) as u8
}

/// Draws `image` covering `(x, y, w, h)` (cropped to its aspect), clipped
/// to `shape`.
fn draw_image(pm: &mut PixmapMut<'_>, image: &Pixmap, (x, y, w, h): (f32, f32, f32, f32), shape: Shape, turn: f32, alpha: f32) {
    let (iw, ih) = (image.width() as f32, image.height() as f32);
    if iw < 1.0 || ih < 1.0 || w < 1.0 || h < 1.0 {
        return;
    }
    let scale = (w / iw).max(h / ih);
    let (ox, oy) = (x + (w - iw * scale) / 2.0, y + (h - ih * scale) / 2.0);
    let t = Transform::from_scale(scale, scale).post_translate(ox, oy).post_rotate_at(turn, x + w / 2.0, y + h / 2.0);
    let pattern = tiny_skia::Pattern::new(image.as_ref(), tiny_skia::SpreadMode::Pad, tiny_skia::FilterQuality::Bilinear, alpha.clamp(0.0, 1.0), t);
    let paint = Paint { shader: pattern, anti_alias: true, ..Paint::default() };
    let path = if shape.is_rect() { match shape { Shape::Rect { radius } => lp::rounded_rect(x, y, w, h, radius), _ => None } } else { shape.skia_path(x, y, w, h) };
    if let Some(p) = path {
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// In-place separable box blur of a premultiplied plane, `passes` times.
pub fn box_blur(pm: &mut PixmapMut<'_>, radius: usize) {
    box_blur_with(pm, radius, &mut Vec::new());
}

fn box_blur_with(pm: &mut PixmapMut<'_>, radius: usize, line: &mut Vec<[u32; 4]>) {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    if w == 0 || h == 0 || radius == 0 {
        return;
    }
    let data = pm.data_mut();
    line.resize(w.max(h), [0; 4]);
    let win = (2 * radius + 1) as u32;
    let mut blur_1d = |data: &mut [u8], start: usize, stride: usize, len: usize| {
        for (i, px) in line.iter_mut().take(len).enumerate() {
            let o = (start + i * stride) * 4;
            *px = [data[o] as u32, data[o + 1] as u32, data[o + 2] as u32, data[o + 3] as u32];
        }
        let at = |i: isize, line: &[[u32; 4]]| {
            if i < 0 || i as usize >= len { [0; 4] } else { line[i as usize]
            }
        };
        let mut sum = [0u32; 4];
        for i in -(radius as isize)..=(radius as isize) {
            let p = at(i, line);
            for c in 0..4 {
                sum[c] += p[c];
            }
        }
        for i in 0..len {
            let o = (start + i * stride) * 4;
            for c in 0..4 {
                data[o + c] = (sum[c] / win) as u8;
            }
            let add = at(i as isize + radius as isize + 1, line);
            let sub = at(i as isize - radius as isize, line);
            for c in 0..4 {
                sum[c] = sum[c] + add[c] - sub[c];
            }
        }
    };
    for _ in 0..BLUR_PASSES {
        for y in 0..h {
            blur_1d(data, y * w, 1, w);
        }
        for x in 0..w {
            blur_1d(data, x, w, h);
        }
    }
}

/// Opacity of the soft shadow a cut's front digits cast into the
/// channel, and its blur and drop as fractions of the digit size: a
/// whisper under the front edge, never a second shadow of the block.
const CUT_SHADOW_ALPHA: f32 = 0.35;
const CUT_SHADOW_BLUR_FRAC: f32 = 0.015;
const CUT_SHADOW_DY_FRAC: f32 = 0.02;
/// Feather on the cut edge, px: one box-blur radius, so the channel
/// meets the back ink without a hard aliased step.
const CUT_EDGE_FEATHER_PX: usize = 1;

/// Which digits [`knockout_plane`]'s painter draws: the back digits
/// in their colours, or the front digits as a white mask.
#[derive(Copy, Clone, PartialEq)]
pub enum CutPhase {
    Back,
    FrontMask,
}

/// The stacked-digits cut: paints the back digits into a scratch
/// plane, lays the front glyphs' soft shadow over them, erases both
/// where the front glyphs (dilated by `gap_px`) cover, and composites
/// the result over `pm`. The caller draws the front digits over the
/// channel in their own colours. `digit_px` sizes the shadow.
pub(crate) fn knockout_plane(pm: &mut PixmapMut<'_>, paint: &mut dyn FnMut(&mut PixmapMut<'_>, CutPhase), gap_px: f32, digit_px: f32) {
    let (w, h) = (pm.width(), pm.height());
    let (Some(mut back), Some(mut front)) = (Pixmap::new(w, h), Pixmap::new(w, h)) else { return };
    paint(&mut back.as_mut(), CutPhase::Back);
    paint(&mut front.as_mut(), CutPhase::FrontMask);
    // The front glyphs' shadow, dropped a little and blurred, over
    // the back ink; the erase below then clears it from the channel.
    if let Some(mut shadow) = Pixmap::new(w, h) {
        for (s, f) in shadow.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(front.data().as_chunks::<4>().0) {
            s[0] = 0;
            s[1] = 0;
            s[2] = 0;
            s[3] = (f32::from(f[3]) * CUT_SHADOW_ALPHA) as u8;
        }
        let blur = ((digit_px * CUT_SHADOW_BLUR_FRAC).round() as usize).clamp(1, 12);
        box_blur(&mut shadow.as_mut(), blur);
        let dy = (digit_px * CUT_SHADOW_DY_FRAC).round();
        back.draw_pixmap(0, 0, shadow.as_ref(), &PixmapPaint::default(), Transform::from_translate(0.0, dy), None);
    }
    // Erase where the dilated front glyphs cover, feathered a pixel.
    let radius = gap_px.round().max(0.0) as i32;
    dilate_alpha(front.data_mut(), w as usize, h as usize, radius);
    box_blur(&mut front.as_mut(), CUT_EDGE_FEATHER_PX);
    for (b, f) in back.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(front.pixels()) {
        let keep = 255 - u32::from(f.alpha());
        for c in b.iter_mut() {
            *c = ((*c as u32 * keep + 127) / 255) as u8;
        }
    }
    pm.draw_pixmap(0, 0, back.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
}

/// Max-filters the alpha channel (premultiplied planes: alpha is the
/// coverage) with a square window of `radius` px, separably.
fn dilate_alpha(data: &mut [u8], w: usize, h: usize, radius: i32) {
    if radius <= 0 || w == 0 || h == 0 {
        return;
    }
    let r = radius as usize;
    let alpha = |d: &[u8], x: usize, y: usize| d[(y * w + x) * 4 + 3];
    let mut tmp = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            tmp[y * w + x] = (x.saturating_sub(r)..=(x + r).min(w - 1)).map(|xx| alpha(data, xx, y)).max().unwrap_or(0);
        }
    }
    for y in 0..h {
        for x in 0..w {
            let v = (y.saturating_sub(r)..=(y + r).min(h - 1)).map(|yy| tmp[yy * w + x]).max().unwrap_or(0);
            data[(y * w + x) * 4 + 3] = v;
        }
    }
}

/// Draws `src` rotated by `degrees` about its centre into `pm`, centred
/// at `(cx, cy)`, at `opacity` (decorations, sideways text).
pub fn draw_rotated(pm: &mut PixmapMut<'_>, src: &Pixmap, degrees: f32, (cx, cy): (f32, f32), opacity: f32) {
    let (w, h) = (src.width() as f32, src.height() as f32);
    let t = Transform::from_translate(-w / 2.0, -h / 2.0).post_rotate(degrees).post_translate(cx, cy);
    let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, opacity: opacity.clamp(0.0, 1.0), ..PixmapPaint::default() };
    pm.draw_pixmap(0, 0, src.as_ref(), &paint, t, None);
}

/// Draws `src` mirrored (`flip`: left to right, top to bottom) and turned
/// by `degrees` about its centre into `pm`, centred at `(cx, cy)`.
pub fn draw_turned(pm: &mut PixmapMut<'_>, src: &Pixmap, degrees: f32, flip: (bool, bool), (cx, cy): (f32, f32), opacity: f32) {
    let (w, h) = (src.width() as f32, src.height() as f32);
    let (sx, sy) = (if flip.0 { -1.0 } else { 1.0 }, if flip.1 { -1.0 } else { 1.0 });
    let t = Transform::from_translate(-w / 2.0, -h / 2.0).post_scale(sx, sy).post_rotate(degrees).post_translate(cx, cy);
    let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, opacity: opacity.clamp(0.0, 1.0), ..PixmapPaint::default() };
    pm.draw_pixmap(0, 0, src.as_ref(), &paint, t, None);
}

/// Axis-aligned size of a `w × h` box rotated by `degrees`.
pub fn rotated_size((w, h): (f32, f32), degrees: f32) -> (f32, f32) {
    let a = degrees.to_radians();
    let (s, c) = (a.sin().abs(), a.cos().abs());
    (w * c + h * s, w * s + h * c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_widget_fonts_override_fixed_digit_and_caption_roles() {
        let fonts = FontNames::new("Interface","Display","Arabic","Monospace");
        let look = Look::default();
        let automatic = fonts.for_look(Some(&look));
        assert_eq!(family(&automatic,FontRole::Mono),"Monospace");
        assert_eq!(family(&automatic,FontRole::Widgets),"Display");
        for (selected,expected) in [(FontRole::Ui,"Interface"),(FontRole::Display,"Display"),(FontRole::Arabic,"Arabic"),(FontRole::Mono,"Monospace"),(FontRole::Custom,"Personal font")] {
            let look = Look { font:selected,font_family:"Personal font".into(),..Default::default() };
            let resolved = fonts.for_look(Some(&look));
            for role in [FontRole::Mono,FontRole::Widgets,FontRole::Ui,FontRole::Display,FontRole::Custom] { assert_eq!(family(&resolved,role),expected); }
        }
    }

    #[test]
    fn parses_custom_colours() {
        assert!(parse_color("#ff0000").is_some_and(|c| c.to_rgba8()[0] == 255));
        let c = parse_color("oklch(70% 0.1 200)").unwrap();
        assert!((c.lightness() - 0.7).abs() < 0.01);
        assert!(parse_color("oklch(0.5, 0.05, 30deg)").is_some());
        assert!(parse_color("teal").is_none() && parse_color("oklch(1 2)").is_none());
    }

    #[test]
    fn rotation_grows_the_box() {
        let (w, h) = rotated_size((100.0, 20.0), 90.0);
        assert!((w - 20.0).abs() < 1e-3 && (h - 100.0).abs() < 1e-3);
        let (w, _) = rotated_size((100.0, 0.0), 45.0);
        assert!((w - 70.710_68).abs() < 1e-3);
    }

    #[test]
    fn blur_spreads_and_keeps_energy_roughly() {
        let mut pm = Pixmap::new(41, 41).unwrap();
        for y in 14..27 {
            for x in 14..27 {
                let i = (y * 41 + x) * 4;
                pm.data_mut()[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        box_blur(&mut pm.as_mut(), 2);
        let d = pm.data();
        let a = |x: usize, y: usize| d[(y * 41 + x) * 4 + 3];
        assert!(a(14, 20) < 255 && a(11, 20) > 0, "spread past the edge");
        assert!(a(20, 20) > 200, "the middle stays solid");
        assert_eq!(d[3], 0, "far corner untouched");
    }

    #[test]
    fn flagged_text_marks_paint_trim_top_above_their_mark() {
        // The stacked digits' paint-time trim: a flagged mark's
        // glyphs land `trim_top` above an unflagged mark at the same
        // place, x unchanged — and every pass (main, the directional
        // shadow, the glow) reaches the glyphs through this one arm.
        let names = FontNames::new("Inter", "Inter", "Inter", "Inter");
        let white = Color::hex("#ffffff");
        let style = Style { fonts: names.for_look(None), inks: Inks::flat(white, white), opacity: 1.0, effect: Effect::None, strength: 1.0, k: 1.0, drop: None };
        let digit = |trim_top: f32| {
            Mark::new(
                MarkKind::Text {
                    text: "0".into(),
                    style: TextStyle { role: FontRole::Widgets, size: 40.0, weight: 700, tracking: 0.0, roundness: 0.0 },
                    x: 10.0,
                    y: 30.0,
                    w: 24.0,
                    h: 50.0,
                },
                InkRole::Fg,
            )
            .trim_top(trim_top)
        };
        let mut text = TextPainter::new();
        let mut painted = |mark: &Mark| {
            let mut pm = Pixmap::new(120, 90).unwrap();
            paint(&mut pm.as_mut(), &mut text, &Composition { marks: vec![mark.clone()], ..Composition::default() }, None, (0.0, 0.0), &style);
            let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
            for y in 0..pm.height() {
                for x in 0..pm.width() {
                    if pm.pixel(x, y).is_some_and(|p| p.alpha() > 0) {
                        x0 = x0.min(x);
                        y0 = y0.min(y);
                        x1 = x1.max(x);
                        y1 = y1.max(y);
                    }
                }
            }
            assert!(x0 <= x1, "the digit painted somewhere");
            (x0, y0, x1, y1)
        };
        let plain = painted(&digit(0.0));
        let flagged = painted(&digit(12.0));
        assert_eq!(flagged.0, plain.0, "x unchanged: {flagged:?} vs {plain:?}");
        assert_eq!(plain.1 - flagged.1, 12, "glyphs lifted by the trim: {flagged:?} vs {plain:?}");
        assert_eq!(plain.3 - flagged.3, 12, "the whole glyph lifts: {flagged:?} vs {plain:?}");
    }

    #[test]
    fn the_stacked_cut_knocks_the_back_digit_out_around_the_front_one() {
        // Two overlapping digits: the front (accent) tone cuts a
        // channel in the back (foreground) tone along its contour.
        let names = FontNames::new("Inter", "Inter", "Inter", "Inter");
        let back_color = Color::hex("#204060");
        let front_color = Color::hex("#e8b040");
        let mut inks = Inks::flat(back_color, front_color);
        inks.accent = front_color;
        let style = Style { fonts: names.for_look(None), inks, opacity: 1.0, effect: Effect::None, strength: 1.0, k: 1.0, drop: None };
        let digit = |x: f32, ink: InkRole, cut: bool| {
            let mut m = Mark::new(
                MarkKind::Text {
                    text: "0".into(),
                    style: TextStyle { role: FontRole::Widgets, size: 60.0, weight: 700, tracking: 0.0, roundness: 0.0 },
                    x,
                    y: 20.0,
                    w: 36.0,
                    h: 75.0,
                },
                ink,
            );
            if cut {
                m = if ink == InkRole::Fg { m.cut_back() } else { m.cut_front(6.0) };
            }
            m
        };
        let paint_with = |cut: bool| {
            let mut pm = Pixmap::new(140, 110).unwrap();
            let mut painter = TextPainter::new();
            let comp = Composition { marks: vec![digit(10.0, InkRole::Fg, cut), digit(34.0, InkRole::Accent, cut)], ..Composition::default() };
            paint(&mut pm.as_mut(), &mut painter, &comp, None, (0.0, 0.0), &style);
            pm
        };
        let (flat, cut) = (paint_with(false), paint_with(true));
        let opaque_in = |pm: &Pixmap, x0: u32, x1: u32| -> usize {
            (0..pm.height()).map(|y| (x0..x1).filter(|&x| pm.pixel(x, y).is_some_and(|p| p.alpha() > 128)).count()).sum()
        };
        // In the overlap band the cut plane holds strictly less ink:
        // the channel between the glyphs is wallpaper, not back tone.
        assert!(opaque_in(&cut, 30, 52) < opaque_in(&flat, 30, 52), "channel cleared: {} against {}", opaque_in(&cut, 30, 52), opaque_in(&flat, 30, 52));
        // Both tones survive where they do not cross: back ink at the
        // far left, front ink at the far right of the front glyph.
        let near = |pm: &Pixmap, x: u32, y: u32, want: Color| pm.pixel(x, y).is_some_and(|p| p.alpha() > 200 && p.red() == want.to_rgba8()[0] && p.green() == want.to_rgba8()[1]);
        let any_row = |pm: &Pixmap, xs: std::ops::Range<u32>, want: Color| (30..80u32).any(|y| xs.clone().any(|x| near(pm, x, y, want)));
        assert!(any_row(&cut, 10..24, back_color), "back tone clear of the cut");
        assert!(any_row(&cut, 56..72, front_color), "front tone over the channel");
    }
}
