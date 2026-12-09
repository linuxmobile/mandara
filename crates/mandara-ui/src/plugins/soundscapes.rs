//! Soundscapes plugin: an ambient mixer synthesized live in pure Rust —
//! Corniche waves, rain, wind, café murmur, fireplace and white / pink /
//! brown noise — with per-layer and master volume, presets, a sleep timer
//! that fades out, and play / pause. Audio plays as "Mandara Soundscapes"
//! in every mixer; the audio thread exists only while sound is playing.
//!
//! The bar chip breathes gently while playing. Levels persist in
//! `~/.local/state/mandara/soundscapes.toml`. Settings
//! (`[plugins.settings.soundscapes]`): `bar_timer`.
//!
//! The panel is a serene mixer in Material 3 Expressive terms: a header with
//! the one strong tonal seat, a hero card for the current mix and the master
//! level, connected preset pills, a grid of tonal sound tiles (each with its
//! own slider and held readout), and the sleep timer.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{AnyElement, App, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px, size};
use mandara_core::{ToGpui, oklab_gradient};
use mandara_i18n::{Lang, t, tf, tk, tr};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::soundscapes::{self as ss, LAYERS, Layer, PRESETS, Soundscapes};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::extras::{CONTROL_H, Flash, Segment, caption, segmented, toast};
use super::fn_view;
use super::panel_fx::{ANGLE_DIAGONAL_DEG, Cached, PanelShape, alpha, big_slider, glow, partner, percent_text, readable, redraw_in, rim};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::tabular_nums;
use crate::icons::{icon, ring};
use crate::kit::{reveal, slider, text, tokens};

pub const ID: &str = "soundscapes";

/// Panel height changes smaller than this don't resize the surface.
const RESIZE_EPSILON_PX: f32 = 0.5;

// ── Panel layout ─────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards (no dividers), generous radii, pills for
// every control, and one strong tone (the header's glyph seat).

const PANEL_W: f32 = 404.0;
/// Inner padding and the gap between blocks.
const PAD: f32 = 14.0;
const GAP: f32 = 10.0;

// Header.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = 12.0;
/// A seat's glyph as a share of the seat's side.
const SEAT_GLYPH_SHARE: f32 = 0.5;

// Shapes.
/// Outer card radius, nested tile radius, the radius of a header seat and of
/// a tile's seat.
const CARD_RADIUS: f32 = 24.0;
const TILE_RADIUS: f32 = 16.0;
const SEAT_RADIUS: f32 = 10.0;
const TILE_SEAT_RADIUS: f32 = 8.0;
/// Radius inset of a tile from the panel's own concentric radius.
const TILE_INSET: f32 = 4.0;

// Hero: the current mix, its play action and the master level.
const HERO_PAD: f32 = 12.0;
const HERO_GAP: f32 = 4.0;
const HERO_ROW_H: f32 = 44.0;
const HERO_TITLE_GAP: f32 = 2.0;
/// The master value: larger than a title, below a headline.
const HERO_VALUE_PX: f32 = 28.0;
const HERO_VALUE_H: f32 = 30.0;
const HERO_ACTION_H: f32 = 44.0;
const HERO_ACTION_PAD_X: f32 = 16.0;
const HERO_ACTION_GAP: f32 = 6.0;
const HERO_ACTION_ICON: f32 = 18.0;
const STATUS_ICON: f32 = 14.0;
/// Height `big_slider` draws itself at.
const SLIDER_H: f32 = 40.0;
/// The mix dots: one per sound, lit by its level.
const DOT_PX: f32 = 6.0;
const DOT_GAP: f32 = 4.0;
const DOT_ROW_H: f32 = 8.0;
/// A silent sound's dot, and the floor of a playing one's.
const DOT_IDLE_ALPHA: f32 = 0.18;
const HERO_H: f32 = HERO_PAD * 2.0 + HERO_ROW_H + HERO_GAP + HERO_VALUE_H + HERO_GAP + SLIDER_H;

// Presets: a two-column grid of pill buttons.
const PRESET_COLS: usize = 2;
const PRESET_H: f32 = 30.0;
const PRESET_GAP: f32 = 4.0;
const PRESET_PAD_X: f32 = 10.0;
const PRESET_TEXT_PX: f32 = text::LABEL;
const PRESET_ICON: f32 = 11.0;
const PRESET_ICON_GAP: f32 = 4.0;
/// Hover wash over a preset that isn't current.
const PRESET_HOVER_ALPHA: f32 = 0.06;

// Sound tiles.
const LAYER_H: f32 = 64.0;
const LAYER_GAP: f32 = 8.0;
const LAYER_PAD: f32 = 6.0;
const LAYER_ROW_H: f32 = 26.0;
const LAYER_ROW_GAP: f32 = 2.0;
const LAYER_SEAT: f32 = 26.0;
const LAYER_GLYPH: f32 = 14.0;
const LAYER_SWATCH: f32 = 9.0;
const LAYER_NAME_GAP: f32 = 6.0;
/// The readout's width: three digits and a percent sign, so every tile's
/// percentage ends on the same column.
const READOUT_W: f32 = 36.0;
/// Tint behind an active sound's glyph `(dark, light)`.
const LAYER_TINT_ALPHA: (f32, f32) = (0.18, 0.14);
const SWATCH_EDGE_ALPHA: f32 = 0.2;

// Sleep timer.
const TIMER_GAP: f32 = 6.0;
const TIMER_RING: f32 = 14.0;
const TIMER_RING_STROKE: f32 = 2.0;
const TIMER_TRACK_ALPHA: f32 = 0.12;
const TIMER_INFO_H: f32 = 22.0;

// A playback error (no sound server…): a coral note card.
const ERROR_H: f32 = 36.0;
const ERROR_PAD: f32 = 6.0;
const ERROR_SEAT: f32 = 24.0;
const ERROR_GAP: f32 = 6.0;
const ERROR_TINT_ALPHA: (f32, f32) = (0.16, 0.12);

const FOOTER_H: f32 = 16.0;

// ── Bar chip ─────────────────────────────────────────────────────────────

/// Bar chip animation cadence while playing (gentle, not per-frame).
const CHIP_FRAME: Duration = Duration::from_millis(40);
/// Panel animation cadence while playing (the play button glows with the
/// live output level).
const PANEL_FRAME: Duration = Duration::from_millis(33);
/// Panel cadence while only the sleep countdown changes (whole seconds).
const COUNTDOWN_FRAME: Duration = Duration::from_secs(1);
/// Bar chip "breathing" bars.
const CHIP_BARS: usize = 3;
const CHIP_BAR_MAX: f32 = 12.0;
const CHIP_BAR_MIN: f32 = 3.0;
const CHIP_BAR_W_PX: f32 = 3.0;
const CHIP_BAR_GAP_PX: f32 = 2.0;
const CHIP_GAP_PX: f32 = 6.0;
const CHIP_TIMER_TEXT_PX: f32 = 10.5;
const BAR_ICON_PX: f32 = 15.0;
/// Chip bar height follows the output RMS × this gain, kept in this band.
const CHIP_LEVEL_GAIN: f32 = 4.0;
const CHIP_LEVEL_MIN: f32 = 0.15;
/// Chip bars shrink to this share while the mix fades out.
const CHIP_FADING_SCALE: f32 = 0.4;
/// Breathing: base rate (rad/s), per-bar rate spread and phase offset.
const BREATH_RATE: f32 = 0.9;
const BREATH_RATE_STEP: f32 = 0.37;
const BREATH_PHASE_STEP: f32 = 1.7;
/// Breathing amplitude: resting share plus the sine's share.
const BREATH_BASE: f32 = 0.55;
const BREATH_SWING: f32 = 0.45;

// Play button glow: base alpha, level gain, level cap; blur base and gain.
const PLAY_GLOW_ALPHA: f32 = 0.25;
const PLAY_GLOW_LEVEL_CAP: f32 = 0.25;
const PLAY_GLOW_ALPHA_GAIN: f32 = 1.6;
const PLAY_GLOW_BLUR_PX: f32 = 10.0;
const PLAY_GLOW_BLUR_GAIN_PX: f32 = 30.0;

const SECS_PER_HOUR: u64 = 3600;
/// Output RMS is reported rounded to this many steps per unit.
const RMS_STEPS: f64 = 1000.0;

// Sound swatch / tint colours as OKLCH `(lightness, chroma, hue°)`.
const WHITE_NOISE: (f32, f32, f32) = (0.95, 0.0, 0.0);
const PINK_NOISE: (f32, f32, f32) = (0.78, 0.11, 0.0);
const BROWN_NOISE: (f32, f32, f32) = (0.55, 0.08, 55.0);
const SEA_TINT: (f32, f32, f32) = (0.72, 0.11, 215.0);
const RAIN_TINT: (f32, f32, f32) = (0.72, 0.08, 250.0);
const WIND_TINT: (f32, f32, f32) = (0.78, 0.06, 170.0);
const CAFE_TINT: (f32, f32, f32) = (0.72, 0.09, 60.0);
const FIRE_TINT: (f32, f32, f32) = (0.72, 0.15, 40.0);

fn oklch((l, c, h): (f32, f32, f32)) -> Color {
    Color::oklch(l, c, h)
}
/// Sleep timer choices (minutes; 0 = off).
const SLEEP_CHOICES: [u64; 5] = [0, 15, 30, 60, 90];
const SECS_PER_MIN: u64 = 60;
const PERCENT: f32 = 100.0;

/// The master slider's element id, shared by the slider and its readout.
const MASTER_ID: &str = "ss-master";

thread_local! {
    static MIXER: RefCell<Option<Soundscapes>> = const { RefCell::new(None) };
    static STARTED: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn mixer() -> Soundscapes {
    MIXER.with(|m| m.borrow_mut().get_or_insert_with(Soundscapes::new).clone())
}

/// Silences the mixer because the plugin was turned off (no-op when it
/// never played).
pub fn stop() {
    if let Some(m) = MIXER.with(|m| m.borrow().clone())
        && m.params().is_playing()
    {
        m.pause();
        STARTED.with(|s| s.set(None));
    }
}

fn layer_icon(layer: Layer) -> Option<&'static str> {
    match layer {
        Layer::Sea => Some("waves"),
        Layer::Rain => Some("rain"),
        Layer::Wind => Some("wind"),
        Layer::Cafe => Some("coffee"),
        Layer::Fire => Some("flame"),
        Layer::White | Layer::Pink | Layer::Brown => None,
    }
}

/// Swatch colours for the three noise colours.
fn noise_color(layer: Layer) -> Color {
    match layer {
        Layer::White => oklch(WHITE_NOISE),
        Layer::Pink => oklch(PINK_NOISE),
        _ => oklch(BROWN_NOISE),
    }
}

fn layer_tint(layer: Layer, palette: &MandaraPalette) -> Color {
    let c = match layer {
        Layer::Sea => oklch(SEA_TINT),
        Layer::Rain => oklch(RAIN_TINT),
        Layer::Wind => oklch(WIND_TINT),
        Layer::Cafe => oklch(CAFE_TINT),
        Layer::Fire => oklch(FIRE_TINT),
        other => noise_color(other),
    };
    readable(c, palette)
}

fn toggle(flash: Option<&Flash>, cx: &mut App) {
    match mixer().toggle() {
        Ok(playing) => {
            if playing {
                STARTED.with(|s| s.set(Some(Instant::now())));
            }
        }
        Err(e) => {
            if let Some(f) = flash {
                f.show(false, e);
            }
        }
    }
    cx.refresh_windows();
}

fn mmss(d: Duration) -> String {
    let s = d.as_secs();
    if s >= SECS_PER_HOUR {
        format!("{}:{:02}:{:02}", s / SECS_PER_HOUR, (s % SECS_PER_HOUR) / SECS_PER_MIN, s % SECS_PER_MIN)
    } else {
        format!("{}:{:02}", s / SECS_PER_MIN, s % SECS_PER_MIN)
    }
}

thread_local! {
    /// The chip's "Nm" sleep label, formatted only when the minute changes.
    static CHIP_SLEEP: RefCell<Cached<u64>> = RefCell::new(Cached::default());
}

fn bar_view(palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    let m = mixer();
    let p = m.params();
    let playing = p.is_playing() || p.is_running();
    let accent = readable(palette.primary, palette);
    if !playing {
        // Idle: a static glyph, no timer.
        return icon("waves", crate::style::bar_icon(BAR_ICON_PX), palette.on_surface).into_any_element();
    }
    redraw_in(CHIP_FRAME, window, cx);
    let t0 = STARTED.with(|s| s.get()).unwrap_or_else(Instant::now);
    let t = t0.elapsed().as_secs_f32();
    let level = (p.output_level() * CHIP_LEVEL_GAIN).clamp(CHIP_LEVEL_MIN, 1.0) * if p.is_playing() { 1.0 } else { CHIP_FADING_SCALE };
    let bars = (0..CHIP_BARS).map(|i| {
        // Slow, out-of-phase breathing scaled by the real output level.
        let k = i as f32;
        let phase = t * (BREATH_RATE + k * BREATH_RATE_STEP) + k * BREATH_PHASE_STEP;
        let h = CHIP_BAR_MIN + (CHIP_BAR_MAX - CHIP_BAR_MIN) * level * (BREATH_BASE + BREATH_SWING * phase.sin());
        div().w(px(CHIP_BAR_W_PX)).h(px(h)).rounded_full().bg(accent.mix(partner(accent), k / CHIP_BARS as f32).hsla())
    });
    let show_timer = crate::state::config(cx).read(cx).get().plugins.setting(ID, "bar_timer", true);
    let sleep = p
        .sleep_remaining()
        .filter(|_| show_timer)
        .map(|(left, _)| CHIP_SLEEP.with(|c| c.borrow_mut().get(left.as_secs().div_ceil(SECS_PER_MIN), |m| format!("{m}m"))));
    div()
        .flex()
        .items_center()
        .gap(px(CHIP_GAP_PX))
        .child(div().h(px(CHIP_BAR_MAX)).flex().items_center().gap(px(CHIP_BAR_GAP_PX)).children(bars))
        .when_some(sleep, |el, s| el.child(div().font_features(tabular_nums()).text_size(px(CHIP_TIMER_TEXT_PX)).text_color(palette.on_surface_variant.hsla()).child(s)))
        .into_any_element()
}

// ── Panel pieces ─────────────────────────────────────────────────────────

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill, without a glass sheen.
fn tonal_card(fill: Color, radius: f32, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(radius), Fill(fill, None), rim(palette), palette)
}

/// A glyph on its rounded seat.
fn seat(glyph: AnyElement, side: f32, fill: Color, radius: f32) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(radius)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(glyph)
}

/// A named icon on its rounded seat.
fn icon_seat(name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    seat(icon(name, side * SEAT_GLYPH_SHARE, ink).into_any_element(), side, fill, SEAT_RADIUS)
}

/// The panel header: the one strong tonal seat, the title and the supporting
/// line.
fn panel_header(subtitle: impl Into<SharedString>, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(icon_seat("waves", HEADER_SEAT, palette.primary_container, palette.primary))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(palette.on_surface.hsla()).child(t("Soundscapes")))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(subtitle.into())),
        )
        .into_any_element()
}

/// The play / pause action: the panel's one filled primary button.
fn play_button(playing: bool, level: f32, flash: &Flash, palette: &MandaraPalette) -> AnyElement {
    let accent = readable(palette.primary, palette);
    use crate::components::buttons::{Ink, designed};
    let flash = flash.clone();
    // Designed shapes are filled with the gradient's start; the classic
    // button keeps the gradient and its glow that follows the sound.
    let ink = Ink { bg: Some(palette.primary), hover: palette.primary.mix(palette.on_primary, crate::kit::alpha::HOVER_FILLED), outline: None };
    let el = div().id("ss-play").h(px(HERO_ACTION_H)).flex_none();
    designed(el, "ss-play", HERO_ACTION_H, false, ink, Some(palette), |el| {
        el.rounded_full()
            .bg(oklab_gradient(ANGLE_DIAGONAL_DEG, palette.primary, partner(palette.primary).with_lightness(palette.primary.lightness())))
            .when(playing, |el| {
                el.shadow(vec![glow(
                    accent.with_alpha(PLAY_GLOW_ALPHA + level.min(PLAY_GLOW_LEVEL_CAP) * PLAY_GLOW_ALPHA_GAIN),
                    PLAY_GLOW_BLUR_PX + level * PLAY_GLOW_BLUR_GAIN_PX,
                    0.0,
                    1.0,
                )])
            })
    })
    .px(px(HERO_ACTION_PAD_X))
    .cursor_pointer()
    .row()
    .items_center()
    .justify_center()
    .gap(px(HERO_ACTION_GAP))
    .text_size(px(text::BODY))
    .font_weight(FontWeight::SEMIBOLD)
    .text_color(palette.on_primary.hsla())
    .child(icon(if playing { "pause" } else { "play" }, HERO_ACTION_ICON, palette.on_primary))
    .child(if playing { t("Pause") } else { t("Play") })
    .on_click(move |_, _, cx| toggle(Some(&flash), cx))
    .into_any_element()
}

/// Icon of a playback state, so status is an icon and a word.
fn status_icon(playback: Playback) -> &'static str {
    match playback {
        Playback::Playing => "play",
        Playback::Fading => "moon",
        Playback::Paused => "pause",
    }
}

/// The mix at a glance: one dot per sound, lit by its level.
fn mix_dots(levels: &[f32; LAYERS], palette: &MandaraPalette) -> Div {
    div().h(px(DOT_ROW_H)).row().items_center().gap(px(DOT_GAP)).children(Layer::ALL.into_iter().enumerate().map(|(i, layer)| {
        let v = levels[i].clamp(0.0, 1.0);
        let ink = if v > 0.0 { layer_tint(layer, palette).with_alpha(DOT_IDLE_ALPHA + (1.0 - DOT_IDLE_ALPHA) * v) } else { palette.on_surface.with_alpha(DOT_IDLE_ALPHA) };
        div().size(px(DOT_PX)).rounded_full().bg(ink.hsla())
    }))
}

/// The hero card: what is playing, the play action, and the master level as a
/// large tabular value over its slider.
#[allow(clippy::too_many_arguments)]
fn hero(playing: bool, level: f32, master: f32, mix: SharedString, status: Playback, levels: &[f32; LAYERS], palette: &MandaraPalette, flash: &Flash) -> AnyElement {
    let key: gpui::ElementId = MASTER_ID.into();
    let value = crate::slider_model::held(&key).unwrap_or_else(|| crate::slider_model::shown(&key, master));
    let status_ink = if playing { readable(palette.primary, palette) } else { palette.on_surface_variant };
    tonal_card(palette.surface_container_low, CARD_RADIUS, palette)
        .p(px(HERO_PAD))
        .flex()
        .flex_col()
        .gap(px(HERO_GAP))
        .child(
            div()
                .h(px(HERO_ROW_H))
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(HERO_TITLE_GAP))
                        .child(
                            div()
                                .row()
                                .items_center()
                                .gap(px(tokens::XS))
                                .child(icon(status_icon(status), STATUS_ICON, status_ink))
                                .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(mix)),
                        )
                        .child(mix_dots(levels, palette)),
                )
                .child(play_button(playing, level, flash, palette)),
        )
        .child(
            div()
                .h(px(HERO_VALUE_H))
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface_variant.hsla()).child(t("Master")))
                .child(
                    div()
                        .flex_none()
                        .font_features(tabular_nums())
                        .text_size(px(HERO_VALUE_PX))
                        .font_weight(FontWeight::BOLD)
                        .line_height(gpui::relative(1.0))
                        .text_color(palette.on_surface.hsla())
                        .child(ltr_isolate(&percent_text(value))),
                ),
        )
        .child(big_slider(MASTER_ID, master, "volume-high", false, palette, |v, window, _| {
            mixer().set_master(v);
            window.refresh();
        }))
        .into_any_element()
}

/// The preset grid: one pill per mix, the current one checked and in the accent.
fn presets(current: Option<&'static str>, palette: &MandaraPalette) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let hover = palette.on_surface.with_alpha(PRESET_HOVER_ALPHA);
    let rows = PRESETS.chunks(PRESET_COLS).enumerate().map(|(row, pair)| {
        div().row().gap(px(PRESET_GAP)).children(pair.iter().enumerate().map(|(col, preset)| {
            let i = row * PRESET_COLS + col;
            let active = current == Some(preset.key);
            let key = preset.key;
            div()
                .id(("ss-preset", i))
                .h(px(PRESET_H))
                .flex_1()
                .min_w(px(0.0))
                .px(px(PRESET_PAD_X))
                .rounded_full()
                .row()
                .items_center()
                .justify_center()
                .gap(px(PRESET_ICON_GAP))
                .cursor_pointer()
                .text_size(px(PRESET_TEXT_PX))
                .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .when(active, |el| el.bg(palette.surface_container_high.hsla()).text_color(accent.hsla()))
                .when(!active, |el| el.bg(palette.surface_container_low.hsla()).text_color(palette.on_surface_variant.hsla()).hover(move |s| s.bg(hover.hsla())))
                .when(active, |el| el.child(icon("check", PRESET_ICON, accent)))
                .child(div().min_w(px(0.0)).truncate().child(tr(preset.label)))
                .on_click(move |_, window, _| {
                    if let Some(p) = ss::preset(key) {
                        mixer().apply_preset(p);
                    }
                    window.refresh();
                })
        }))
    });
    div().flex().flex_col().gap(px(PRESET_GAP)).children(rows).into_any_element()
}

/// The glyph seat of one sound: its icon, or a noise-colour swatch.
fn layer_seat(layer: Layer, on: bool, tint: Color, palette: &MandaraPalette) -> Div {
    let fill = if on { tint.with_alpha(alpha(LAYER_TINT_ALPHA, palette)) } else { palette.surface_container_high };
    let ink = if on { tint } else { palette.on_surface_variant };
    let glyph: AnyElement = match layer_icon(layer) {
        Some(name) => icon(name, LAYER_GLYPH, ink).into_any_element(),
        None => div()
            .size(px(LAYER_SWATCH))
            .rounded_full()
            .bg(noise_color(layer).hsla())
            .border_1()
            .border_color(palette.on_surface.with_alpha(SWATCH_EDGE_ALPHA).hsla())
            .into_any_element(),
    };
    seat(glyph, LAYER_SEAT, fill, TILE_SEAT_RADIUS)
}

/// One sound tile: its seat and name over its own slider, with the held value
/// read out. An active sound takes the accent tone; a silent one stays calm.
fn layer_card(index: usize, layer: Layer, level: f32, palette: &MandaraPalette, radius: f32) -> AnyElement {
    let tint = layer_tint(layer, palette);
    let on = level > 0.0;
    let key: gpui::ElementId = ("ss-layer", index).into();
    let value = crate::slider_model::shown(&key, level);
    let readout = crate::slider_model::held(&key).unwrap_or(value);
    let ink = if on { tint } else { palette.on_surface_variant };
    let fill = if on { palette.surface_container_high } else { palette.surface_container_low };
    tonal_card(fill, crate::style::concentric(radius, TILE_INSET), palette)
        .flex_1()
        .min_w(px(0.0))
        .h(px(LAYER_H))
        .p(px(LAYER_PAD))
        .flex()
        .flex_col()
        .gap(px(LAYER_ROW_GAP))
        .child(
            div()
                .h(px(LAYER_ROW_H))
                .row()
                .items_center()
                .gap(px(LAYER_NAME_GAP))
                .child(layer_seat(layer, on, tint, palette))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(text::BODY_S))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color((if on { palette.on_surface } else { palette.on_surface_variant }).hsla())
                        .child(tr(layer.label())),
                )
                .child(
                    div()
                        .w(px(READOUT_W))
                        .flex_none()
                        .text_end()
                        .font_features(tabular_nums())
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(ink.hsla())
                        .child(ltr_isolate(&percent_text(readout))),
                ),
        )
        .child(slider(key, value, palette, move |v, window, _| {
            mixer().set_level(layer, v);
            window.refresh();
        }))
        .into_any_element()
}

thread_local! {
    /// "15 m", "30 m"… segment labels (built once; "Off" is translated live).
    static SLEEP_LABELS: Vec<SharedString> = SLEEP_CHOICES.iter().map(|m| SharedString::from(format!("{m} m"))).collect();
}

/// The same remaining second must still translate after a language change.
fn stops_in(countdown: &mut Cached<(Lang, u64)>, seconds: u64) -> SharedString {
    countdown.get((mandara_i18n::language(), seconds), |(_, seconds)| {
        // The clock stays left to right inside a right-to-left sentence.
        tf("Stops in {time}", &[("time", &ltr_isolate(&mmss(Duration::from_secs(*seconds))))])
    })
}

fn timer(flash: &Flash, countdown: &mut Cached<(Lang, u64)>, palette: &MandaraPalette) -> AnyElement {
    let m = mixer();
    let remaining = m.params().sleep_remaining();
    let selected = remaining.map(|(_, total)| total.as_secs() / SECS_PER_MIN);
    let segments = SLEEP_CHOICES
        .iter()
        .enumerate()
        .map(|(i, &mins)| {
            let flash = flash.clone();
            Segment {
                label: if mins == 0 { t("Off").into() } else { SLEEP_LABELS.with(|l| l[i].clone()) },
                icon: None,
                active: if mins == 0 { remaining.is_none() } else { selected == Some(mins) },
                on_click: Rc::new(move |window, _| {
                    let m = mixer();
                    if mins == 0 {
                        m.cancel_sleep();
                    } else {
                        m.set_sleep(Duration::from_secs(mins * SECS_PER_MIN));
                        if !m.params().is_playing() {
                            if let Err(e) = m.play() {
                                flash.show(false, e);
                            } else {
                                STARTED.with(|s| s.set(Some(Instant::now())));
                            }
                        }
                    }
                    window.refresh();
                }),
            }
        })
        .collect();
    let info: AnyElement = match remaining {
        Some((left, total)) => {
            let accent = readable(palette.primary, palette);
            let stops = stops_in(countdown, left.as_secs());
            div()
                .h(px(TIMER_INFO_H))
                .row()
                .items_center()
                .gap(px(TIMER_GAP))
                .child(ring(left.as_secs_f32() / total.as_secs_f32().max(1.0), TIMER_RING, TIMER_RING_STROKE, accent, palette.on_surface.with_alpha(TIMER_TRACK_ALPHA)))
                .child(div().font_features(tabular_nums()).text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).child(stops))
                .child(caption(tf("fades out over the last {n} s", &[("n", &ss::SLEEP_FADE.as_secs())]), palette))
                .into_any_element()
        }
        None => div()
            .h(px(TIMER_INFO_H))
            .row()
            .items_center()
            .gap(px(TIMER_GAP))
            .child(icon("moon", TIMER_RING, palette.on_surface_variant))
            .child(caption(t("Plays until you pause it"), palette))
            .into_any_element(),
    };
    div().flex().flex_col().gap(px(TIMER_GAP)).child(segmented("ss-sleep", segments, palette)).child(info).into_any_element()
}

/// The rows of the preset grid (two columns).
fn preset_rows() -> f32 {
    (PRESETS.len() as f32 / PRESET_COLS as f32).ceil()
}

/// The preset grid's height.
fn presets_h() -> f32 {
    let rows = preset_rows();
    rows * PRESET_H + (rows - 1.0).max(0.0) * PRESET_GAP
}

fn panel_height(error: bool) -> f32 {
    let rows = LAYERS.div_ceil(2) as f32;
    PAD * 2.0
        + HEADER_H
        + GAP
        + HERO_H
        + GAP
        + presets_h()
        + GAP
        + rows * LAYER_H
        + (rows - 1.0) * LAYER_GAP
        + GAP
        + CONTROL_H
        + TIMER_GAP
        + TIMER_INFO_H
        + GAP
        + FOOTER_H
        + if error { GAP + ERROR_H } else { 0.0 }
}

/// A playback problem in the person's words: a coral note card.
fn error_card(message: impl Into<SharedString>, palette: &MandaraPalette) -> AnyElement {
    let coral = readable(palette.urgent_coral, palette);
    tonal_card(palette.surface_container_low, TILE_RADIUS, palette)
        .h(px(ERROR_H))
        .px(px(ERROR_PAD))
        .row()
        .items_center()
        .gap(px(ERROR_GAP))
        .child(seat(icon("alert", ERROR_SEAT * SEAT_GLYPH_SHARE, coral).into_any_element(), ERROR_SEAT, coral.with_alpha(alpha(ERROR_TINT_ALPHA, palette)), TILE_SEAT_RADIUS))
        .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(coral.hsla()).child(message.into()))
        .into_any_element()
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Playback {
    Playing,
    Fading,
    #[default]
    Paused,
}

type SubtitleKey = (Lang, Option<&'static str>, Playback);

/// A locale switch reformats the subtitle without changing or restarting audio.
fn subtitle(cache: &mut Cached<SubtitleKey>, preset: Option<&'static str>, playback: Playback) -> SharedString {
    cache.get((mandara_i18n::language(), preset, playback), |(_, label, playback)| {
        let mix_name = label.map(tr).unwrap_or_else(|| t("Custom mix").to_string());
        let status = match playback {
            Playback::Playing => t("Playing"),
            Playback::Fading => t("Fading out…"),
            Playback::Paused => t("Paused"),
        };
        format!("{mix_name} · {status}")
    })
}

struct View {
    p: PanelCx,
    size_cell: Rc<Cell<gpui::Size<Pixels>>>,
    flash: Flash,
    subtitle: RefCell<Cached<SubtitleKey>>,
    /// "Stops in …" keyed by locale and whole seconds left.
    countdown: RefCell<Cached<(Lang, u64)>>,
}

impl View {
    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        let m = mixer();
        let params = m.params();
        let playing = params.is_playing();
        let visible = self.p.progress() > 0.0;
        if visible && (playing || params.is_running()) {
            redraw_in(PANEL_FRAME, window, cx);
        } else if visible && params.sleep_remaining().is_some() {
            redraw_in(COUNTDOWN_FRAME, window, cx);
        }
        let error = m.error();
        let h = panel_height(error.is_some());
        if (f32::from(self.size_cell.get().height) - h).abs() > RESIZE_EPSILON_PX {
            self.size_cell.set(size(px(PANEL_W), px(h)));
        }
        let radius = PanelShape::of(cx).inner(PAD);
        let preset = m.current_preset();
        let status = if playing { Playback::Playing } else if params.is_running() { Playback::Fading } else { Playback::Paused };
        let mix = subtitle(&mut self.subtitle.borrow_mut(), preset.map(|preset| preset.label), status);
        let levels: [f32; LAYERS] = std::array::from_fn(|i| params.level_of(Layer::ALL[i]));
        let rows = Layer::ALL.chunks(2).enumerate().map(|(row, pair)| {
            div().row().gap(px(LAYER_GAP)).children(pair.iter().enumerate().map(|(col, l)| layer_card(row * 2 + col, *l, params.level_of(*l), palette, radius)))
        });
        let layers = div().flex().flex_col().gap(px(LAYER_GAP)).children(rows);
        let p = &self.p;
        div()
            .relative()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .child(reveal(p, 0, panel_header(t("Ambient"), palette)))
            .child(div().h(px(GAP)))
            .child(reveal(p, 1, hero(playing, params.output_level(), params.master(), mix, status, &levels, palette, &self.flash)))
            .child(div().h(px(GAP)))
            .child(reveal(p, 2, presets(preset.map(|p| p.key), palette)))
            .child(div().h(px(GAP)))
            .child(reveal(p, 3, layers))
            .child(div().h(px(GAP)))
            .child(reveal(p, 4, timer(&self.flash, &mut self.countdown.borrow_mut(), palette)))
            .when_some(error, |el, e| el.child(div().h(px(GAP))).child(error_card(e, palette)))
            .child(div().h(px(GAP)))
            .child(reveal(p, 5, div().h(px(FOOTER_H)).flex().justify_center().child(caption(t("Synthesized live — no audio files · listed as Mandara Soundscapes"), palette).truncate())))
            .when_some(self.flash.current(window, cx), |el, (ok, msg)| el.child(toast(ok, msg, PAD, palette)))
            .into_any_element()
    }
}

fn status_json() -> serde_json::Value {
    let m = mixer();
    let p = m.params();
    json!({
        "playing": p.is_playing(),
        "streaming": p.is_running(),
        "output_rms": (f64::from(p.output_level()) * RMS_STEPS).round() / RMS_STEPS,
        "master": (p.master() * PERCENT).round(),
        "layers": Layer::ALL.iter().map(|l| (l.key(), (p.level_of(*l) * PERCENT).round())).collect::<std::collections::BTreeMap<_, _>>(),
        "preset": m.current_preset().map(|p| p.key),
        "sleep_remaining_s": p.sleep_remaining().map(|(left, _)| left.as_secs()),
        "error": m.error(),
    })
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Soundscapes"), tk("Ambient sea, rain, wind, café, fire and noise — synthesized live"), Some(Zone::Right)).opt_in(), |window, cx, panel_cx| {
        let bar = fn_view(None, bar_view, window, cx);
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(panel_height(false)))));
        let view = View { p: panel_cx.clone(), size_cell: size_cell.clone(), flash: Flash::default(), subtitle: RefCell::default(), countdown: RefCell::default() };
        let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
        PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view: panel, size: size_cell }), sidebar: None, on_click: None, on_secondary_click: Some(Rc::new(|_, cx| toggle(None, cx))) }
    });
    r.command(ID, CommandSpec::new("soundscapes status", tk("Playback state, levels, preset and sleep timer"), |_, _| Ok(status_json())));
    for (path, summary, action) in [("soundscapes play", tk("Start the ambient mix"), 0u8), ("soundscapes pause", tk("Fade the mix out and stop"), 1), ("soundscapes toggle", tk("Play or pause"), 2)] {
        r.command(ID, CommandSpec::new(path, summary, move |_, cx| {
            let m = mixer();
            match action {
                0 => {
                    m.play()?;
                    STARTED.with(|s| s.set(Some(Instant::now())));
                }
                1 => m.pause(),
                _ => {
                    if m.toggle()? {
                        STARTED.with(|s| s.set(Some(Instant::now())));
                    }
                }
            }
            cx.refresh_windows();
            Ok(status_json())
        }));
    }
    r.command(
        ID,
        CommandSpec::new("soundscapes volume", tk("Set a layer's volume or the master volume (0–100)"), |a, cx| {
            let target = a.str(0)?;
            let v = (a.number(1)? as f32 / PERCENT).clamp(0.0, 1.0);
            let m = mixer();
            if target == "master" {
                m.set_master(v);
            } else {
                m.set_level(Layer::parse(target).ok_or_else(|| tf("Unknown layer {name}", &[("name", &target)]))?, v);
            }
            cx.refresh_windows();
            Ok(status_json())
        })
        .arg(ArgSpec::required("layer", ArgKind::String, tk("master or a layer")).choices(&["master", "sea", "rain", "wind", "cafe", "fire", "white", "pink", "brown"]))
        .arg(ArgSpec::required("percent", ArgKind::Number, tk("0–100")))
        .example("soundscapes volume rain 60"),
    );
    r.command(
        ID,
        CommandSpec::new("soundscapes preset", tk("Load a preset mix"), |a, cx| {
            let p = ss::preset(a.str(0)?).ok_or_else(|| t("Unknown preset").to_string())?;
            mixer().apply_preset(p);
            cx.refresh_windows();
            Ok(status_json())
        })
        .arg(ArgSpec::required("name", ArgKind::String, tk("preset")).choices(&["corniche-night", "rainy-study", "deep-focus", "fireside"]))
        .example("soundscapes preset corniche-night"),
    );
    r.command(
        ID,
        CommandSpec::new("soundscapes sleep", tk("Stop after N minutes (fading out), or `off`"), |a, cx| {
            let m = mixer();
            match a.str(0)? {
                "off" | "0" => m.cancel_sleep(),
                mins => {
                    let mins: u64 = mins.parse().map_err(|_| t("Expected minutes or off").to_string())?;
                    m.set_sleep(Duration::from_secs(mins.max(1) * SECS_PER_MIN));
                }
            }
            cx.refresh_windows();
            Ok(status_json())
        })
        .arg(ArgSpec::required("minutes", ArgKind::String, tk("minutes, or off")))
        .example("soundscapes sleep 30"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unchanged audio state and seconds still pick up a live language change.
    #[test]
    fn cached_labels_follow_locale_without_changing_playback() {
        let mut subtitle_cache = Cached::default();
        let mut countdown = Cached::default();
        let (english, english_countdown) = {
            let _language = mandara_i18n::scoped(Some(Lang::En));
            let english = subtitle(&mut subtitle_cache, None, Playback::Playing);
            assert_eq!(english.as_ref(), "Custom mix · Playing");
            assert_eq!(subtitle_cache.get((Lang::En, None, Playback::Playing), |_| panic!("warm subtitle reformatted")), english);
            (english, stops_in(&mut countdown, 61))
        };
        let _language = mandara_i18n::scoped(Some(Lang::Ar));
        assert_ne!(subtitle(&mut subtitle_cache, None, Playback::Playing), english);
        assert_ne!(stops_in(&mut countdown, 61), english_countdown);
        assert_eq!(subtitle_cache.get((Lang::Ar, None, Playback::Playing), |_| panic!("warm Arabic subtitle reformatted")), subtitle(&mut subtitle_cache, None, Playback::Playing));
    }

    #[test]
    fn countdown_text() {
        assert_eq!(mmss(Duration::from_secs(61)), "1:01");
        assert_eq!(mmss(Duration::from_secs(3725)), "1:02:05");
    }

    #[test]
    fn every_layer_has_a_glyph_or_swatch() {
        for l in Layer::ALL {
            assert!(layer_icon(l).is_some() || matches!(l, Layer::White | Layer::Pink | Layer::Brown));
        }
        assert!(panel_height(true) > panel_height(false));
    }
}
