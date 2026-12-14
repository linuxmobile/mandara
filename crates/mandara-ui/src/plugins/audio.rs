//! Audio plugin: volume icon + level in the bar (scroll to adjust, right
//! click mutes the output, middle click mutes all sound); a poster panel
//! with the output device as one giant word, its level on a primary strip
//! (coral when all sound is muted) with the microphone level at its side,
//! thick output / microphone sliders with full-width device pill buttons
//! opening separated device rows, mute pills, a live spectrum while it is
//! open, and separated per-app cards with each app's own volume, mute and
//! output ([`apps`]); a compact sidebar card.
//!
//! Global mute (`audio mute-all`) mutes every sink — hardware and virtual,
//! e.g. EasyEffects' sink, whose own mute never reaches the speakers — and
//! every app stream, then restores exactly what was muted before
//! (see `mandara_services::audio::mute`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::InteractiveElement as _;
use gpui::{AnyElement, App, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, ParentElement, ScrollDelta, ScrollEvent, SharedString, Styled, canvas, div, prelude::FluentBuilder as _, px, size};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::audio::{AudioCommand, AudioState, Channel, MAX_VOLUME};
use mandara_theme::{Color, MandaraPalette};

mod apps;
mod device_picker;

use apps::{AppsTap, Presence, RowCx};

use super::panel_fx::{BADGE_APP, BadgeFit, SpectrumTap, big_slider, pill_button, readable, redraw_in, rim, shape_badge, spectrum_bars};
use crate::hub::Domains;
use super::{domain_view, domain_view_observing, json};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::hub::hub;
use crate::icons::icon;
use crate::kit::{card, reveal, text, tokens};

pub const ID: &str = "audio";

/// Poster width, as in Fetch / Translator / CI / Clock.
const PANEL_W: f32 = 500.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Panel height before the first layout pass.
const INITIAL_PANEL_H_PX: f32 = 560.0;
// Header: the arch badge and its two title lines.
const HEADER_H_PX: f32 = 36.0;
const HEADER_BADGE_PX: f32 = 32.0;
const HEADER_TURN: u32 = 0;
const HEADER_TITLE_GAP_PX: f32 = 2.0;
/// Outer cards: radius and padding.
const CARD_RADIUS: f32 = 20.0;
const CARD_PAD: f32 = 14.0;
/// Block heads inside the output/microphone cards, their shape badges,
/// the slider and spectrum heights, and the gap between a card's rows.
const HEAD_H_PX: f32 = 44.0;
const BADGE_OUT_PX: f32 = 40.0;
const BADGE_MIC_PX: f32 = 36.0;
/// A glyph seat's corner radius and the glyph's share of its side (the
/// sidebar card's seats).
const SEAT_RADIUS: f32 = 13.0;
const SEAT_GLYPH_SHARE: f32 = 0.48;
const SLIDER_H: f32 = 40.0;
const VIZ_H: f32 = 36.0;
const ROW_GAP: f32 = tokens::SM;
/// Gap between spectrum bars.
const VIZ_BAR_GAP_PX: f32 = 3.0;
/// Apps that process everyone's sound (their own stream always "plays"),
/// never the one the spectrum belongs to.
const EFFECT_APPS: [&str; 6] = ["easyeffects", "pulseeffects", "noisetorch", "jamesdsp", "carla", "pipewire"];

// Poster blocks (giant word, primary strip, eyebrows, footer), sized
// like the shipped posters.
const EYEBROW_H_PX: f32 = 16.0;
const SECTION_GAP_PX: f32 = tokens::SM;
/// The giant word: eyebrow gap, leading, the character-width estimate
/// that sizes it to the panel, and the sub-row under it with its tick.
/// Device names run long, so the giant may shrink below the other
/// posters' floor before truncating.
const GIANT_EYEBROW_GAP_PX: f32 = tokens::SM;
const GIANT_LEADING: f32 = 1.15;
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_MIN_PX: f32 = 20.0;
const GIANT_MAX_PX: f32 = 44.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H_PX: f32 = 18.0;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
/// The strip: padding, radius, its big word row (the bad strip), the
/// statement pill, the side figure, the shape bleeding off its corner
/// clear of the figure, and the bad (all-muted) strip's coral pastel and
/// ink. The spectrum's height is [`VIZ_H`]. Eyebrows and the side eyebrow
/// are written in the ink at this alpha.
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_EYEBROW_H_PX: f32 = 16.0;
const STRIP_BIG_ROW_H_PX: f32 = 44.0;
const STRIP_MAIN_H_PX: f32 = STRIP_EYEBROW_H_PX + tokens::XS + STRIP_BIG_ROW_H_PX;
const STRIP_PILL_TEXT_PX: f32 = 13.0;
const STRIP_PILL_PAD_X_PX: f32 = 14.0;
const STRIP_PILL_ROW_H_PX: f32 = 34.0;
const STRIP_PILL_GAP_PX: f32 = tokens::SM;
const STRIP_SIDE_BIG_PX: f32 = 34.0;
const STRIP_SIDE_SUB_PX: f32 = 9.5;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
const STRIP_BIG_WORD_PX: f32 = 30.0;
/// Word-boundary cap for a shortened device name in the poster chrome
/// (see [`short_device_name`]): the full name stands in the blocks below.
const STRIP_SIDE_NAME_MAX_CHARS: usize = 18;
const STRIP_TINT_ALPHA: f32 = 0.62;
const STRIP_BAD_L: f32 = 0.8;
const STRIP_BAD_C: f32 = 0.09;
const STRIP_BAD_INK_L: f32 = 0.27;
const STRIP_BAD_INK_C: f32 = 0.05;
/// The strip's retarget spring: duration, travel and starting opacity.
const STRIP_ANIM: Duration = Duration::from_millis(420);
const ANIM_OFFSET_PX: f32 = 6.0;
const ANIM_MIN_OPACITY: f32 = 0.35;
/// Footer hint row height.
const FOOTER_H_PX: f32 = 28.0;
/// Spectrum peak caps fall at this rate (levels per second).
const PEAK_DECAY_PER_S: f32 = 0.6;

// Apps section (per-app volume): separated rows under an eyebrow; the list
// scrolls once it would push the panel past MAX_PANEL_H.
const APP_ROW_GAP: f32 = tokens::SM;
const APPS_EMPTY_H: f32 = 64.0;
const APPS_CHROME_H: f32 = EYEBROW_H_PX + SECTION_GAP_PX;
const MAX_PANEL_H: f32 = 720.0;

// Bar item and sidebar card.
const BAR_ICON_PX: f32 = 15.0;
const BAR_GAP_PX: f32 = 6.0;
const SIDEBAR_ROW_GAP_PX: f32 = 6.0;
/// Apps listed in the sidebar card (playing ones; the panel lists all).
const SIDEBAR_MAX_APPS: usize = 3;
/// A sidebar app row: its name line, the gap, then the slider.
const SIDEBAR_LINE_H: f32 = 20.0;
const SIDEBAR_APP_ICON_PX: f32 = 16.0;
const SIDEBAR_APP_ROW_H: f32 = SIDEBAR_LINE_H + SIDEBAR_ROW_GAP_PX + apps::ROW_SLIDER_H;
/// A sidebar channel's identity line (seat, device name, level).
const SIDE_IDENTITY_H: f32 = 32.0;
const SIDE_SEAT_PX: f32 = 32.0;
/// Sidebar card opacity while the audio server is unavailable.
const UNAVAILABLE_OPACITY: f32 = 0.6;

/// Spectrum redraw cadence while bands are live (the FFT runs at ≈ 60 Hz,
/// so drawing faster would repeat frames).
const SPECTRUM_FRAME: Duration = Duration::from_millis(16);
/// While the panel is open but silent, check this often for sound.
const SILENCE_POLL: Duration = Duration::from_millis(400);

/// Element ids (and drag-state keys) of the device sliders: the panel's
/// output and microphone, and the sidebar card's.
const OUT_SLIDER: &str = "audio-out";
const IN_SLIDER: &str = "audio-in";
const SIDE_OUT_SLIDER: &str = "side-out";
const SIDE_IN_SLIDER: &str = "side-in";

/// Volumes at or below this read as silent (mute glyph).
const SILENT_VOLUME: f32 = 0.001;
/// Volumes below this use the low-volume glyph.
const LOW_VOLUME: f32 = 0.5;
/// Volumes are exposed in percent.
const PERCENT: f32 = 100.0;
/// Scroll on the bar item: pixels per notch, dead zone, step per notch.
pub(crate) const SCROLL_PX_PER_LINE: f32 = 20.0;
const SCROLL_DEAD_ZONE: f32 = 0.01;
/// The main menu's volume level column.
const VOLUME_LABEL_W: f32 = 44.0;

/// The bar / header glyph: global mute has its own struck-through speaker.
fn audio_icon(s: &AudioState) -> &'static str {
    if s.all_muted { "volume-off" } else { volume_icon(s.output.volume, s.output.muted) }
}

fn volume_icon(volume: f32, muted: bool) -> &'static str {
    if muted || volume <= SILENT_VOLUME {
        "volume-mute"
    } else if volume < LOW_VOLUME {
        "volume-low"
    } else {
        "volume-high"
    }
}

/// `0%..=150%` labels, formatted once per thread instead of every frame
/// (volume may exceed 100 %, so [`super::panel_fx::percent_text`] doesn't fit).
fn volume_text(volume: f32) -> SharedString {
    // `as` on the rounded, clamped value cannot truncate.
    let max = (MAX_VOLUME * PERCENT).round() as usize;
    thread_local! {
        static LABELS: Vec<SharedString> = (0..=(MAX_VOLUME * PERCENT).round() as usize).map(|p| SharedString::from(format!("{p}%"))).collect();
    }
    let i = (volume.clamp(0.0, MAX_VOLUME) * PERCENT).round() as usize;
    LABELS.with(|l| l[i.min(max)].clone())
}

/// A channel's device name (your label from `[audio] device_labels` when
/// set), or `fallback` when the server reports none.
fn device_name(ch: &Channel, fallback: &'static str, cx: &App) -> SharedString {
    let cfg = crate::state::config(cx).read(cx).get();
    let name = cfg.audio.device_label(&ch.device, &ch.name);
    if name.is_empty() { fallback.into() } else { name.to_string().into() }
}

/// The volume ceiling (`[audio] overamplify`): 100 % or 150 %.
fn limit(cx: &App) -> f32 {
    crate::state::config(cx).read(cx).get().audio.volume_limit()
}

/// The configured volume step, as a fraction.
fn step(cx: &App) -> f32 {
    crate::state::config(cx).read(cx).get().audio.volume_step.max(1) as f32 / PERCENT
}

/// The device after the default one, skipping hidden ones (wrapping).
fn next_device<'a>(list: &'a [mandara_services::audio::Device], cfg: &mandara_config::alerts::AudioConfig) -> Option<&'a mandara_services::audio::Device> {
    let visible: Vec<&mandara_services::audio::Device> = list.iter().filter(|d| !cfg.is_hidden(&d.name)).collect();
    let current = visible.iter().position(|d| d.is_default);
    let next = match current {
        Some(i) => visible.get((i + 1) % visible.len().max(1))?,
        None => visible.first()?,
    };
    (!next.is_default).then_some(*next)
}

/// A non-negative whole stream index from a command argument.
fn stream_index(n: f64) -> Result<u32, String> {
    if n >= 0.0 && n.fract() == 0.0 && n <= f64::from(u32::MAX) { Ok(n as u32) } else { Err(format!("invalid stream index {n}")) }
}

fn request(cx: &mut App, command: AudioCommand) -> Result<Output, String> {
    let service = hub(cx).read(cx).audio_service.clone().ok_or("audio service unavailable")?;
    Ok(Output::Pending(service.request(command)))
}

/// One volume step up or down (scrolling over empty bar space).
pub(crate) fn nudge_volume(up: bool, cx: &mut App) {
    let step = step(cx);
    send(cx, AudioCommand::AdjustVolume(if up { step } else { -step }));
}

fn send(cx: &mut App, command: AudioCommand) {
    if let Some(s) = hub(cx).read(cx).audio_service.clone() {
        s.send(command);
    }
}

/// A slider's write: the command as a request, so the slider sends the
/// next value only once the server has applied this one
/// ([`crate::slider_model`]).
fn write(cx: &mut App, command: AudioCommand) -> crate::slider_model::Write {
    hub(cx).read(cx).audio_service.clone().map(|s| s.request(command))
}

/// A device channel's volume as drawn: the value you are dragging on the
/// slider `key` (a fraction of `lim`), else the server's.
fn shown_volume(key: &'static str, ch: &Channel, lim: f32) -> f32 {
    crate::slider_model::held(&key.into()).map_or(ch.volume, |frac| frac * lim)
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in
/// `ink` at [`SEAT_GLYPH_SHARE`] of its side.
fn seat(icon_name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(SEAT_RADIUS)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill, with no glass sheen.
pub(super) fn tonal_card(fill: Color, radius: f32, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(radius), Fill(fill, None), rim(palette), palette)
}

/// A mono eyebrow with its figure at the right.
fn eyebrow_row(label: String, fig: Option<&str>, mono: &SharedString, palette: &MandaraPalette) -> Div {
    div()
        .h(px(EYEBROW_H_PX))
        .flex_none()
        .row()
        .items_center()
        .justify_between()
        .child(
            div()
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(label.to_uppercase()),
        )
        .when_some(fig, |el, fig| {
            el.child(
                div()
                    .font_family(mono.clone())
                    .font_features(tabular_nums())
                    .text_size(px(text::CAPTION))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.on_surface.hsla())
                    .child(ltr_isolate(fig)),
            )
        })
}

/// The pastel tick under the giant word.
fn tick(color: Color) -> Div {
    div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(color.hsla())
}

/// A bare filled shape (the strip's decorative sunny), painted into its
/// box without a glyph.
fn shape_div(shape: mandara_core::shape::Shape, side: f32, fill: Color) -> Div {
    div().relative().size(px(side)).flex_none().child(
        canvas(
            move |_, _, _| {},
            move |b, _, window, _| {
                if let Some(path) = shape.gpui_path(b.origin, f32::from(b.size.width), f32::from(b.size.height)) {
                    window.paint_path(path, fill.hsla());
                }
            },
        )
        .absolute()
        .inset_0(),
    )
}

/// The strip's statement pill: contrasting fill, one line (truncated
/// inside its slot when the line runs long).
fn strip_pill(text: String, fill: Color, ink: Color) -> Div {
    div()
        .min_w(px(0.0))
        .overflow_hidden()
        .rounded_full()
        .bg(fill.hsla())
        .px(px(STRIP_PILL_PAD_X_PX))
        .py(px(tokens::SM))
        .child(div().min_w(px(0.0)).truncate().text_size(px(STRIP_PILL_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).child(text))
}

/// Cubic ease-out over `t` in 0..=1 (the strip's retarget spring).
fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

/// Spectrum peak caps: each band's recent peak, falling at
/// [`PEAK_DECAY_PER_S`] between frames.
struct PeakHold {
    vals: [f32; mandara_services::spectrum::BANDS],
    at: Instant,
}

impl PeakHold {
    fn new() -> Self {
        Self { vals: [0.0; mandara_services::spectrum::BANDS], at: Instant::now() }
    }

    fn update(&mut self, bands: &[f32]) -> [f32; mandara_services::spectrum::BANDS] {
        let dt = self.at.elapsed().as_secs_f32();
        self.at = Instant::now();
        let decay = dt * PEAK_DECAY_PER_S;
        for (i, peak) in self.vals.iter_mut().enumerate() {
            let level = bands.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            *peak = level.max(*peak - decay).clamp(0.0, 1.0);
        }
        self.vals
    }
}

/// The giant sub-row's tick colour by state.
#[derive(Copy, Clone, PartialEq)]
enum Tick {
    Primary,
    Coral,
}

/// The strip's right-hand figure: the microphone's level (its name stands
/// in the block below, stated once).
#[derive(Clone)]
struct StripSide {
    eyebrow: String,
    big: String,
}

/// What the primary strip spotlights this frame: the live spectrum (with
/// an optional statement pill), or — when all sound is muted — the coral
/// bad strip with its word big.
#[derive(Clone)]
struct StripFacts {
    eyebrow: String,
    /// The spectrum fills the strip's main area (the usual case).
    spectrum: bool,
    /// The bad strip's big word ("Muted"); empty in spectrum mode.
    big: String,
    pill: Option<String>,
    /// The pill wears the coral-dark fill (output muted).
    pill_bad: bool,
    /// The whole strip is the bad coral pastel (all sound muted).
    bad: bool,
    side: StripSide,
    /// Retarget key: the strip springs when the subject changes.
    key: String,
}

/// Every poster fact for one frame, each in exactly one home: the giant
/// (device → level), the sub-row (codec, mute consequence), the strip
/// (output level, mic at its side) and the header (the apps status).
struct PosterFacts {
    eyebrow: String,
    fig: Option<String>,
    word: String,
    right: String,
    right_bad: bool,
    /// The sub-row's line, when there is something to say (codec, mute);
    /// none draws no sub-row at all.
    sub_left: Option<String>,
    sub_right: Option<String>,
    tick: Tick,
    strip: Option<StripFacts>,
}

/// A device name shortened for the poster chrome (the giant word, the
/// sub-row, the strip's side): the generic tail PipeWire descriptions
/// carry ("… Analog Stereo") says nothing a switcher needs, and it is
/// what pushes the name past every width — cut it, then cap at a word
/// boundary so nothing ends mid-word. The full name stands in the blocks
/// below, where the switching decision is made.
fn short_device_name(name: &str) -> String {
    let mut s = name.trim();
    for tail in [" Analog Stereo", " Digital Stereo (HDMI)", " Digital Stereo", " Analog Surround", " Digital Surround", " Stereo", " Analog", " Digital"] {
        if let Some(stripped) = s.strip_suffix(tail).filter(|s| !s.is_empty()) {
            s = stripped;
            break;
        }
    }
    if s.chars().count() <= STRIP_SIDE_NAME_MAX_CHARS {
        return s.to_string();
    }
    let mut out = String::new();
    for word in s.split_whitespace() {
        if out.is_empty() {
            if word.chars().count() > STRIP_SIDE_NAME_MAX_CHARS {
                return word.chars().take(STRIP_SIDE_NAME_MAX_CHARS).collect();
            }
            out.push_str(word);
        } else if out.chars().count() + 1 + word.chars().count() <= STRIP_SIDE_NAME_MAX_CHARS {
            out.push(' ');
            out.push_str(word);
        } else {
            break;
        }
    }
    out
}

fn poster_facts(s: &AudioState, out_name: &str, out_vol: f32, mic_vol: f32, outputs_count: usize, host: Option<(&str, &str)>) -> PosterFacts {
    if !s.available {
        return PosterFacts {
            eyebrow: t("OUTPUT").to_string(),
            fig: None,
            word: t("Sound").to_string(),
            right: t("Off").to_string(),
            right_bad: true,
            sub_left: Some(t("No audio server is running").to_string()),
            sub_right: Some(t("Unavailable").to_uppercase()),
            tick: Tick::Coral,
            strip: None,
        };
    }
    let muted = s.output.muted || s.all_muted;
    let sub_left = if s.all_muted {
        Some(t("All sound muted").to_string())
    } else if s.output.muted {
        Some(t("Output is muted").to_string())
    } else {
        s.output.codec.as_ref().map(|codec| tf("Bluetooth · {codec}", &[("codec", codec)]))
    };
    let side = StripSide { eyebrow: t("MICROPHONE").to_string(), big: volume_text(mic_vol).to_string() };
    let strip = if s.all_muted {
        StripFacts {
            eyebrow: t("All sound").to_string(),
            spectrum: false,
            big: t("Muted").to_string(),
            pill: Some(t("Your own mutes are kept").to_string()),
            pill_bad: false,
            bad: true,
            side,
            key: "all-muted".to_string(),
        }
    } else {
        let pill = if s.output.muted {
            Some(t("Muted").to_string())
        } else if let Some(codec) = &s.output.codec {
            Some(codec.clone())
        } else if let Some((app, media)) = host {
            Some(if media.is_empty() { app.to_string() } else { media.to_string() })
        } else {
            None
        };
        StripFacts {
            eyebrow: host.map_or_else(|| t("Output level").to_string(), |(app, _)| app.to_string()),
            spectrum: true,
            big: String::new(),
            pill: pill.clone(),
            pill_bad: s.output.muted,
            bad: false,
            side,
            key: format!("{}|{}|{:?}", out_name, s.output.muted, pill),
        }
    };
    PosterFacts {
        eyebrow: t("OUTPUT").to_string(),
        fig: Some(tf("{count} OUTPUTS", &[("count", &outputs_count)])),
        word: short_device_name(out_name),
        right: if muted { t("Muted").to_string() } else { volume_text(out_vol).to_string() },
        right_bad: muted,
        sub_left,
        sub_right: if s.all_muted {
            Some(t("All sound muted").to_uppercase())
        } else if s.output.muted {
            Some(t("Muted").to_uppercase())
        } else {
            None
        },
        tick: if muted { Tick::Coral } else { Tick::Primary },
        strip: Some(strip),
    }
}

/// The giant word: the output device → its level (or "Muted"), sized to
/// the panel, with the codec/mute consequence in the sub-row. Returns the
/// element and its exact height. A long device name truncates inside its
/// flex share; an ordinary one hugs its text so the arrow stays beside it.
fn giant_block(facts: &PosterFacts, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let (word, right) = (&facts.word, &facts.right);
    let chars = word.chars().count() + right.chars().count() + 4;
    let inner_w = PANEL_W - PAD * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let giant_h = size_px * GIANT_LEADING;
    let accent = readable(palette.primary, palette);
    let tick_color = match facts.tick {
        Tick::Primary => accent,
        Tick::Coral => readable(palette.urgent_coral, palette),
    };
    let long = chars as f32 * GIANT_MIN_PX * GIANT_CHAR_W > inner_w;
    let word_el = if long {
        div().flex_1().min_w(px(0.0)).truncate().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(word.clone())
    } else {
        div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(word.clone())
    };
    let right_color = if facts.right_bad { readable(palette.urgent_coral, palette) } else { accent };
    let has_subrow = facts.sub_left.is_some();
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(facts.eyebrow.clone(), facts.fig.as_deref(), mono, palette))
        .child(
            div()
                .mt(px(GIANT_EYEBROW_GAP_PX))
                .h(px(giant_h))
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .font_family(UNBOUNDED)
                .text_size(px(size_px))
                .line_height(px(giant_h))
                .font_weight(FontWeight::BLACK)
                .child(word_el)
                .when(!right.is_empty(), |el| {
                    el.child(div().flex_none().text_color(accent.hsla()).child("→"))
                        .child(div().flex_none().whitespace_nowrap().text_color(right_color.hsla()).child(ltr_isolate(right)))
                }),
        )
        .when_some(facts.sub_left.clone(), |el, sub_left| {
            el.child(
                div()
                    .mt(px(SUBROW_GAP_PX))
                    .h(px(SUBROW_H_PX))
                    .flex_none()
                    .row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .row()
                            .items_center()
                            .gap(px(tokens::SM))
                            .child(tick(tick_color))
                            .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(sub_left)),
                    )
                    .when_some(facts.sub_right.clone(), |el, right| {
                        el.child(
                            div()
                                .flex_none()
                                .font_family(mono.clone())
                                .text_size(px(text::CAPTION))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.on_surface_variant.hsla())
                                .child(right),
                        )
                    }),
            )
        });
    let hgt = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + giant_h + if has_subrow { SUBROW_GAP_PX + SUBROW_H_PX } else { 0.0 };
    (el.into_any_element(), hgt)
}

/// The primary strip: the live spectrum under the playing app's name
/// (bottom-aligned bars with peak caps in the strip ink, resting as a
/// quiet tick row when silent), an optional statement pill beneath the
/// bars (track, codec, or Muted), and the microphone level at the right
/// — or, when all sound is muted, the coral bad strip with its word big.
/// Over the primary fill with the shape bleeding off the top-right
/// corner clear of the figure. Returns the element and its exact height.
fn strip_el(facts: &StripFacts, bands: Option<(&[f32], &[f32])>, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let hue = palette.urgent_coral.hue();
    let (fill, ink) = if facts.bad {
        (Color::oklch(STRIP_BAD_L, STRIP_BAD_C, hue), Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_INK_C, hue))
    } else {
        (palette.primary, palette.on_primary)
    };
    let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
    let eyebrow_el = div()
        .h(px(STRIP_EYEBROW_H_PX))
        .flex_none()
        .font_family(mono.clone())
        .text_size(px(text::CAPTION))
        .font_weight(FontWeight::BOLD)
        .text_color(on_tint.hsla())
        .whitespace_nowrap()
        .truncate()
        .child(facts.eyebrow.to_uppercase());
    let pill_el = facts.pill.as_ref().map(|text| {
        if facts.bad {
            strip_pill(text.clone(), ink, fill)
        } else if facts.pill_bad {
            strip_pill(text.clone(), Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_C, hue), Color::oklch(0.92, 0.03, hue))
        } else {
            strip_pill(text.clone(), palette.on_primary, palette.primary)
        }
    });
    let (main_children, main_h): (Vec<AnyElement>, f32) = if facts.spectrum {
        let mut v: Vec<AnyElement> = vec![
            eyebrow_el.into_any_element(),
            div()
                .mt(px(tokens::XS))
                .flex_none()
                .child(spectrum_bars(bands.map(|(b, _)| b).unwrap_or(&[]), bands.map(|(_, p)| p), ink, ink, palette, VIZ_H, VIZ_BAR_GAP_PX))
                .into_any_element(),
        ];
        let mut h = STRIP_EYEBROW_H_PX + tokens::XS + VIZ_H;
        if let Some(pill) = pill_el {
            v.push(
                div()
                    .mt(px(STRIP_PILL_GAP_PX))
                    .h(px(STRIP_PILL_ROW_H_PX))
                    .flex_none()
                    .row()
                    .items_center()
                    .child(div().flex_1().min_w(px(0.0)).flex().child(pill))
                    .into_any_element(),
            );
            h += STRIP_PILL_GAP_PX + STRIP_PILL_ROW_H_PX;
        }
        (v, h)
    } else {
        let big_el = div()
            .flex_none()
            .font_family(UNBOUNDED)
            .text_size(px(STRIP_BIG_WORD_PX))
            .line_height(px(STRIP_BIG_ROW_H_PX))
            .font_weight(FontWeight::BLACK)
            .font_features(tabular_nums())
            .text_color(ink.hsla())
            .whitespace_nowrap()
            .child(ltr_isolate(&facts.big));
        let mut row_children: Vec<AnyElement> = vec![big_el.into_any_element()];
        if let Some(pill) = pill_el {
            row_children.push(div().flex_1().min_w(px(0.0)).flex().child(pill).into_any_element());
        }
        (
            vec![
                eyebrow_el.into_any_element(),
                div()
                    .mt(px(tokens::XS))
                    .h(px(STRIP_BIG_ROW_H_PX))
                    .flex_none()
                    .row()
                    .items_center()
                    .gap(px(tokens::MD))
                    .children(row_children)
                    .into_any_element(),
            ],
            STRIP_MAIN_H_PX,
        )
    };
    let main = div().flex_1().min_w(px(0.0)).h(px(main_h)).flex().flex_col().children(main_children);
    let side_h = STRIP_EYEBROW_H_PX + tokens::XS + STRIP_SIDE_BIG_PX;
    let side_el = div()
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .child(
            div()
                .h(px(STRIP_EYEBROW_H_PX))
                .flex_none()
                .font_family(mono.clone())
                .text_size(px(STRIP_SIDE_SUB_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(on_tint.hsla())
                .whitespace_nowrap()
                .child(facts.side.eyebrow.to_uppercase()),
        )
        .child(
            div()
                .mt(px(tokens::XS))
                .flex_none()
                .font_family(UNBOUNDED)
                .text_size(px(STRIP_SIDE_BIG_PX))
                .line_height(px(STRIP_SIDE_BIG_PX))
                .font_weight(FontWeight::BLACK)
                .font_features(tabular_nums())
                .text_color(ink.hsla())
                .child(ltr_isolate(&facts.side.big)),
        );
    let strip_h = STRIP_PAD_PX * 2.0 + main_h.max(side_h);
    let el = div()
        .relative()
        .overflow_hidden()
        .h(px(strip_h))
        .flex_none()
        .rounded(px(crate::style::radius(STRIP_RADIUS_PX)))
        .bg(fill.hsla())
        .child(
            shape_div(mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                .absolute()
                .right(px(-STRIP_SUNNY_BLEED_PX))
                .top(px(-STRIP_SUNNY_BLEED_PX)),
        )
        .child(div().relative().h_full().p(px(STRIP_PAD_PX)).row().items_center().child(main).child(side_el));
    (el.into_any_element(), strip_h)
}


/// The panel header: the arch badge with the volume glyph, the mono
/// eyebrow, the apps-status line and the trailing action (Mute all).
fn panel_header(glyph: &'static str, subtitle: SharedString, palette: &MandaraPalette, mono: &SharedString, trailing: Option<AnyElement>) -> Div {
    div()
        .h(px(HEADER_H_PX))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(shape_badge(glyph, HEADER_BADGE_PX, BADGE_APP, HEADER_TURN, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(HEADER_TITLE_GAP_PX))
                .text_start()
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(t("Sound").to_uppercase()),
                )
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).whitespace_nowrap().truncate().child(subtitle)),
        )
        .when_some(trailing, |el, trailing| el.child(trailing))
}

/// The output's and microphone's shape badges: a squircle for the output,
/// a circle for the microphone, one hue turn each.
const BADGE_OUT: BadgeFit = (mandara_core::shape::Shape::Squircle, 0.55, 0.0);
const BADGE_MIC: BadgeFit = (mandara_core::shape::Shape::Circle, 0.55, 0.0);
const TURN_OUT: u32 = 0;
const TURN_MIC: u32 = 120;
/// Gap between a block head's badge, device trigger and mute pill.
const HEAD_GAP_PX: f32 = tokens::SM + 2.0;

/// A channel's mute pill: the level held beside it says what is muted.
fn mute_pill(id: &'static str, muted: bool, on_icon: &'static str, off_icon: &'static str, command: AudioCommand, palette: &MandaraPalette) -> gpui::Stateful<Div> {
    pill_button(
        id,
        Some(if muted { off_icon } else { on_icon }),
        if muted { t("Muted") } else { t("Mute") },
        if muted { palette.urgent_coral } else { palette.on_surface_variant },
        palette,
        move |_, cx| send(cx, command.clone()),
    )
}

/// The output block: its device pill button and the level slider (the
/// spectrum lives in the strip now). Returns the element and its height.
fn output_block(s: &AudioState, devices: device_picker::Controls, lim: f32, palette: &MandaraPalette) -> (AnyElement, f32) {
    let o = &s.output;
    let volume = shown_volume(OUT_SLIDER, o, lim);
    let has_list = devices.list.is_some();
    let h = CARD_PAD * 2.0 + HEAD_H_PX + if has_list { ROW_GAP + devices.height } else { 0.0 } + ROW_GAP + SLIDER_H;
    let el = tonal_card(palette.surface_container_low, CARD_RADIUS, palette)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(HEAD_H_PX))
                .row()
                .items_center()
                .gap(px(HEAD_GAP_PX))
                .child(shape_badge(volume_icon(volume, o.muted), BADGE_OUT_PX, BADGE_OUT, TURN_OUT, palette))
                .child(div().flex_1().min_w(px(0.0)).flex().child(devices.name))
                .child(mute_pill("audio-out-mute", o.muted, "volume-high", "volume-mute", AudioCommand::ToggleMute, palette)),
        )
        .when_some(devices.list, |el, list| el.child(div().h(px(ROW_GAP))).child(list))
        .child(div().h(px(ROW_GAP)))
        .child(big_slider(OUT_SLIDER, o.volume / lim, volume_icon(volume, o.muted), o.muted, palette, move |v, _, cx| write(cx, AudioCommand::SetVolume(v * lim))));
    (el.into_any_element(), h)
}

/// The microphone block: its device pill button, mute pill and slider
/// (its level lives in the strip's side figure). Returns the element and
/// its height.
fn mic_block(s: &AudioState, devices: device_picker::Controls, lim: f32, palette: &MandaraPalette) -> (AnyElement, f32) {
    let i = &s.input;
    let has_list = devices.list.is_some();
    let h = CARD_PAD * 2.0 + HEAD_H_PX + if has_list { ROW_GAP + devices.height } else { 0.0 } + ROW_GAP + SLIDER_H;
    let glyph = if i.muted { "mic-off" } else { "mic" };
    let el = tonal_card(palette.surface_container_low, CARD_RADIUS, palette)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(HEAD_H_PX))
                .row()
                .items_center()
                .gap(px(HEAD_GAP_PX))
                .child(shape_badge(glyph, BADGE_MIC_PX, BADGE_MIC, TURN_MIC, palette))
                .child(div().flex_1().min_w(px(0.0)).flex().child(devices.name))
                .child(mute_pill("audio-in-mute", i.muted, "mic", "mic-off", AudioCommand::ToggleMicMute, palette)),
        )
        .when_some(devices.list, |el, list| el.child(div().h(px(ROW_GAP))).child(list))
        .child(div().h(px(ROW_GAP)))
        .child(big_slider(IN_SLIDER, i.volume / lim, glyph, i.muted, palette, move |v, _, cx| write(cx, AudioCommand::SetMicVolume(v * lim))));
    (el.into_any_element(), h)
}

/// Height of the main menu's volume readout pill.
const MENU_READOUT_H: f32 = 24.0;

/// The main menu's volume row: the output slider and its level.
pub fn volume_row(palette: &MandaraPalette, cx: &App) -> AnyElement {
    const KEY: &str = "menu-volume";
    let o = hub(cx).read(cx).audio.output.clone();
    let lim = limit(cx);
    let volume = shown_volume(KEY, &o, lim);
    div()
        .flex()
        .items_center()
        .gap(px(tokens::SM))
        .child(div().flex_1().min_w(px(0.0)).child(big_slider(KEY, o.volume / lim, volume_icon(volume, o.muted), o.muted, palette, move |v, _, cx| write(cx, AudioCommand::SetVolume(v * lim)))))
        .child(
            div()
                .h(px(MENU_READOUT_H))
                .w(px(VOLUME_LABEL_W))
                .flex_none()
                .rounded_full()
                .bg(palette.surface_container_high.hsla())
                .flex()
                .items_center()
                .justify_center()
                .font_features(tabular_nums())
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(ltr_isolate(&volume_text(volume))),
        )
        .into_any_element()
}

/// The header's global mute switch: "Mute all" / coral "Unmute all".
fn mute_all_button(on: bool, palette: &MandaraPalette) -> AnyElement {
    pill_button(
        "audio-mute-all",
        Some(if on { "volume-high" } else { "volume-off" }),
        if on { t("Unmute all") } else { t("Mute all") },
        if on { palette.urgent_coral } else { palette.on_surface_variant },
        palette,
        |_, cx| send(cx, AudioCommand::ToggleMuteAll),
    )
    .into_any_element()
}

/// Outputs an app can be sent to: every output you haven't hidden.
fn visible_outputs<'a>(list: &'a [mandara_services::audio::Device], cx: &App) -> Vec<&'a mandara_services::audio::Device> {
    let cfg = crate::state::config(cx).read(cx).get();
    list.iter().filter(|d| !cfg.audio.is_hidden(&d.name)).collect()
}

/// Height of the app rows at their current presence (rows fold in / out).
fn apps_content_h(rows: &[(apps::AppGroup, f32)], row_h: f32, gap: f32) -> f32 {
    rows.iter().enumerate().map(|(i, (_g, a))| a * (row_h + if i == 0 { 0.0 } else { gap })).sum()
}

/// The app the spectrum shows under: the one playing what the media
/// player shows (by name), else the first app playing at all. Effects
/// processors such as EasyEffects carry everyone's sound, so they never
/// count.
fn spectrum_host<'a>(groups: &'a [apps::AppGroup], player: Option<&str>) -> Option<&'a apps::AppGroup> {
    let playing: Vec<&apps::AppGroup> = groups.iter().filter(|g| !g.corked && !is_effect(g)).collect();
    let player = player.map(|p| p.to_lowercase()).filter(|p| !p.is_empty());
    player.and_then(|p| playing.iter().copied().find(|g| plays_for(g, &p))).or_else(|| playing.first().copied())
}

/// An effects processor such as EasyEffects (it carries everyone's sound).
fn is_effect(g: &apps::AppGroup) -> bool {
    is_effect_app(&g.key, &g.name)
}

/// Whether `g` is the app of the media player named `player` (lowercase).
fn plays_for(g: &apps::AppGroup, player: &str) -> bool {
    plays_for_app(&g.key, &g.name, player)
}

/// Whether the app with mixer `key` (its app id, else its name) and
/// display `name` is an effects processor such as EasyEffects, whose
/// stream carries everyone's sound.
pub fn is_effect_app(key: &str, name: &str) -> bool {
    let (key, name) = (key.to_lowercase(), name.to_lowercase().replace(' ', ""));
    EFFECT_APPS.iter().any(|e| key.contains(e) || name.contains(e))
}

/// Whether the app with lowercase mixer `key` and display `name` is the
/// app of the media player whose identity is `player` (lowercase).
fn plays_for_app(key: &str, name: &str, player: &str) -> bool {
    let name = name.to_lowercase();
    key.contains(player) || name.contains(player) || (!name.is_empty() && player.contains(&name))
}

/// Whether the mixer stream `s` belongs to the media player whose identity
/// is `player` (lowercase), never to an effects processor. Such a player
/// keeps its own volume and puts it back on its stream whenever it plays
/// or pauses, so the slider for its stream sets the player's own level
/// instead: in the shell's sound panel and in Studio's mixer alike.
pub fn stream_is_players(s: &mandara_services::audio::Stream, player: &str) -> bool {
    if player.is_empty() {
        return false;
    }
    let key = apps::group_key(s);
    !is_effect_app(&key, &s.app) && plays_for_app(&key, &s.app, player)
}

/// The app row whose level is the media player's own volume, with that
/// volume: the followed player's app, playing or paused, when the player
/// lets you change its volume. Such a player puts its own level back on
/// its stream whenever it plays or pauses, so its row sets that level
/// instead of the stream's ([`apps::RowCx::player`]).
fn player_level<'a>(groups: &'a [apps::AppGroup], media: Option<&mandara_services::MediaState>) -> Option<(&'a str, f32)> {
    let m = media?;
    let volume = m.volume? as f32;
    let player = m.identity.to_lowercase();
    if player.is_empty() {
        return None;
    }
    groups.iter().find(|g| !is_effect(g) && plays_for(g, &player)).map(|g| (g.key.as_str(), volume))
}

/// The Apps section: separated app rows under an eyebrow, or the empty
/// card; scrolls once it would push the panel past [`MAX_PANEL_H`].
/// Returns the section and its height.
fn apps_card(rows: &[(apps::AppGroup, f32)], rc: &RowCx<'_>, max_list_h: f32, mono: &SharedString, cx: &App) -> (AnyElement, f32) {
    let palette = rc.palette;
    let content_h = if rows.is_empty() { APPS_EMPTY_H } else { apps_content_h(rows, apps::ROW_H, APP_ROW_GAP) };
    let list_h = content_h.min(max_list_h.max(0.0));
    let list = if rows.is_empty() {
        tonal_card(palette.surface_container_low, CARD_RADIUS, palette)
            .p(px(CARD_PAD))
            .child(
                div()
                    .h(px(HEAD_H_PX - tokens::SM))
                    .row()
                    .items_center()
                    .gap(px(tokens::SM))
                    .child(shape_badge("volume-off", BADGE_MIC_PX, BADGE_APP, HEADER_TURN, palette))
                    .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(t("No apps are playing sound"))),
            )
            .into_any_element()
    } else {
        let items = rows.iter().enumerate().map(|(i, (g, a))| {
            let gap = if i == 0 { 0.0 } else { APP_ROW_GAP };
            let h = apps::ROW_H + gap;
            div().flex_none().h(px(a * h)).overflow_hidden().opacity(*a).child(div().pt(px(gap)).child(apps::panel_row(g, rc, cx)))
        });
        let list = div().id("audio-apps-list").h(px(list_h)).flex().flex_col().children(items);
        if content_h > list_h { gpui::StatefulInteractiveElement::overflow_y_scroll(list).into_any_element() } else { list.overflow_hidden().into_any_element() }
    };
    let section = div()
        .flex()
        .flex_col()
        .gap(px(SECTION_GAP_PX))
        .child(eyebrow_row(t("APPS").to_string(), None, mono, palette))
        .child(list)
        .into_any_element();
    (section, APPS_CHROME_H + list_h)
}

fn panel_view(p: PanelCx, size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>, apps_tap: Rc<RefCell<AppsTap>>, picker: Rc<RefCell<device_picker::State>>) -> impl Fn(&MandaraPalette, &mut gpui::Window, &mut App) -> AnyElement {
    let tap = Rc::new(RefCell::new(SpectrumTap::default()));
    let presence = RefCell::new(Presence::default());
    let strip_anim: Rc<RefCell<Option<(String, Instant)>>> = Rc::new(RefCell::new(None));
    let peaks = Rc::new(RefCell::new(PeakHold::new()));
    move |palette, window, cx| {
        let visible = p.progress() > 0.0;
        if !visible { picker.borrow_mut().close(); }
        let hub = hub(cx);
        let (out_muted, all_muted) = {
            let a = &hub.read(cx).audio;
            (a.output.muted, a.all_muted)
        };
        // The capture tap lives only while the panel is on screen.
        let bands = SpectrumTap::bands(&tap, visible && !out_muted && !all_muted, cx);
        if visible {
            redraw_in(if bands.is_some() { SPECTRUM_FRAME } else { SILENCE_POLL }, window, cx);
        }
        let mono = fonts(cx).mono;
        let lim = limit(cx);
        // Apps follow the server only while the panel is on screen.
        let snapshot = if visible { AppsTap::snapshot(&apps_tap, window, cx) } else { Rc::default() };
        let outputs = visible_outputs(&snapshot.outputs, cx);
        let (available, out_name, mic_name, out_vol, mic_vol, glyph) = {
            let s = &hub.read(cx).audio;
            (
                s.available,
                device_name(&s.output, t("Speakers"), cx),
                device_name(&s.input, t("Microphone"), cx),
                shown_volume(OUT_SLIDER, &s.output, lim),
                shown_volume(IN_SLIDER, &s.input, lim),
                audio_icon(s),
            )
        };
        let player_id = hub.read(cx).media.as_ref().filter(|m| m.status == mandara_services::PlaybackStatus::Playing).map(|m| m.identity.clone());
        let host_group = spectrum_host(&snapshot.groups, player_id.as_deref());
        let host_label: Option<(String, String)> = host_group.map(|g| (g.name.to_string(), g.media.to_string()));
        let playing_count = snapshot.groups.iter().filter(|g| !g.corked).count();
        let band_slice: Option<&[f32]> = bands.as_ref().map(|b| &b[..]);
        let peak_vals = {
            let mut pk = peaks.borrow_mut();
            pk.update(band_slice.unwrap_or(&[]))
        };
        let facts = {
            let s = &hub.read(cx).audio;
            poster_facts(s, &out_name, out_vol, mic_vol, outputs.len(), host_label.as_ref().map(|(n, m)| (n.as_str(), m.as_str())))
        };
        // The strip's subject springs once when it changes (a reconnect, a
        // new track, a mute), like Clipboard's retarget.
        let reduced = cx.reduce_motion() || crate::state::config(cx).read(cx).get().motion.reduced(mandara_core::spring::system_reduced_motion());
        let strip_key = facts.strip.as_ref().map(|s| s.key.clone());
        let strip_changed = {
            let mut a = strip_anim.borrow_mut();
            let old = a.as_ref().map(|(k, _)| k.clone());
            if old != strip_key {
                *a = strip_key.clone().map(|k| (k, Instant::now()));
                strip_key.is_some()
            } else {
                false
            }
        };
        if strip_changed && !reduced {
            let view = window.current_view();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(STRIP_ANIM).await;
                cx.update(|cx| cx.notify(view));
            })
            .detach();
        }
        let strip_progress = if reduced {
            1.0
        } else {
            match &*strip_anim.borrow() {
                Some((_, t)) => ease_out(t.elapsed().as_secs_f32() / STRIP_ANIM.as_secs_f32()),
                None => 1.0,
            }
        };
        let (giant_el, giant_h) = giant_block(&facts, palette, &mono);
        let subtitle: SharedString = if !available {
            t("Audio server unavailable").into()
        } else if playing_count == 1 {
            t("1 app is playing sound").into()
        } else if playing_count > 1 {
            tf("{count} apps playing sound", &[("count", &playing_count)]).into()
        } else {
            t("No apps are playing sound").into()
        };
        let footer_el = div()
            .h(px(FOOTER_H_PX))
            .row()
            .items_center()
            .child(
                div()
                    .font_family(mono.clone())
                    .font_features(tabular_nums())
                    .text_size(px(text::CAPTION))
                    .text_color(palette.on_surface_variant.hsla())
                    .truncate()
                    .child(t("Scroll the bar icon for volume · Right-click mutes")),
            )
            .into_any_element();
        if !available {
            // No server, no dead controls: the giant and the hint say it.
            size_cell.set(size(px(PANEL_W), px(PAD * 2.0 + HEADER_H_PX + GAP + giant_h + GAP + FOOTER_H_PX)));
            return div()
                .size_full()
                .p(px(PAD))
                .flex()
                .flex_col()
                .child(reveal(&p, 0, panel_header(glyph, subtitle, palette, &mono, None)))
                .child(div().h(px(GAP)))
                .child(reveal(&p, 1, giant_el))
                .child(div().h(px(GAP)))
                .child(reveal(&p, 2, footer_el))
                .into_any_element();
        }
        let (strip_el_opt, strip_h) = match &facts.strip {
            Some(s) => {
                let (el, h) = strip_el(s, Some((band_slice.unwrap_or(&[]), &peak_vals[..])), palette, &mono);
                let el = if strip_progress < 1.0 {
                    div().relative().top(px((1.0 - strip_progress) * ANIM_OFFSET_PX)).opacity(ANIM_MIN_OPACITY + (1.0 - ANIM_MIN_OPACITY) * strip_progress).child(el).into_any_element()
                } else {
                    el
                };
                (Some(el), h)
            }
            None => (None, 0.0),
        };
        let out_devices = device_picker::controls("audio-out-device", device_picker::Kind::Output, out_name.clone(), &snapshot, &picker, palette, cx);
        let in_devices = device_picker::controls("audio-in-device", device_picker::Kind::Input, mic_name.clone(), &snapshot, &picker, palette, cx);
        let (out_el, out_h, mic_el, mic_h) = {
            let s = &hub.read(cx).audio;
            let (o, oh) = output_block(s, out_devices, lim, palette);
            let (m, mh) = mic_block(s, in_devices, lim, palette);
            (o, oh, m, mh)
        };
        let rows = presence.borrow_mut().frame(&snapshot.groups, window);
        let default_sink = snapshot.outputs.iter().find(|d| d.is_default).map(|d| d.index);
        let player = player_level(&snapshot.groups, hub.read(cx).media.as_ref());
        let rc = RowCx { tap: &apps_tap, limit: lim, all_muted, outputs: &outputs, default_sink, palette, id_prefix: "audio-app", player };
        let fixed_h = PAD * 2.0 + HEADER_H_PX + GAP + giant_h + GAP + strip_h + GAP + out_h + GAP + mic_h + GAP + APPS_CHROME_H + GAP + FOOTER_H_PX;
        let (apps_el, apps_h) = apps_card(&rows, &rc, (MAX_PANEL_H - fixed_h).max(0.0), &mono, cx);
        size_cell.set(size(px(PANEL_W), px(fixed_h + apps_h - APPS_CHROME_H)));
        let trailing = mute_all_button(all_muted, palette);
        div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .child(reveal(&p, 0, panel_header(glyph, subtitle, palette, &mono, Some(trailing))))
            .child(div().h(px(GAP)))
            .child(reveal(&p, 1, giant_el))
            .child(div().h(px(GAP)))
            .when_some(strip_el_opt, |el, s| el.child(reveal(&p, 2, s)).child(div().h(px(GAP))))
            .child(reveal(&p, 3, out_el))
            .child(div().h(px(GAP)))
            .child(reveal(&p, 4, mic_el))
            .child(div().h(px(GAP)))
            .child(reveal(&p, 5, apps_el))
            .child(div().h(px(GAP)))
            .child(reveal(&p, 6, footer_el))
            .into_any_element()
    }
}

/// The sidebar's compact app rows: icon, name and percentage over a slider.
fn sidebar_apps(rows: &[(apps::AppGroup, f32)], rc: &RowCx<'_>) -> AnyElement {
    let palette = rc.palette;
    let items = rows.iter().enumerate().map(|(i, (g, a))| {
        let gap = if i == 0 { 0.0 } else { tokens::MD };
        let (volume, muted) = (apps::shown_volume(g, rc), rc.tap.borrow().muted(g));
        let line = div()
            .h(px(SIDEBAR_LINE_H))
            .row()
            .items_center()
            .gap(px(tokens::SM))
            .child(crate::plugins::workspaces::app_icon(&g.icon_key, SIDEBAR_APP_ICON_PX, palette.on_surface, false, palette))
            .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).child(g.name.clone()))
            .child(div().font_features(tabular_nums()).text_size(px(text::LABEL)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface_variant.hsla()).when(muted || rc.all_muted, |el| el.opacity(UNAVAILABLE_OPACITY)).child(ltr_isolate(&volume_text(volume))));
        div()
            .flex_none()
            .h(px(a * (SIDEBAR_APP_ROW_H + gap)))
            .overflow_hidden()
            .opacity(*a)
            .child(div().pt(px(gap)).flex().flex_col().gap(px(SIDEBAR_ROW_GAP_PX)).child(line).child(apps::app_slider(g, rc)))
    });
    div().flex().flex_col().children(items).into_any_element()
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Audio"), tk("Volume and microphone"), Some(Zone::Right)), |window, cx, panel_cx| {
        let bar = domain_view(Domains::AUDIO.union(Domains::MEDIA),
            None,
            |palette, _, cx| {
                let s = &hub(cx).read(cx).audio;
                if !s.available {
                    return div().into_any_element();
                }
                // `[plugins.settings.audio] bar_level`: the volume beside the icon.
                let level = crate::state::config(cx).read(cx).get().plugins.setting(ID, "bar_level", true);
                let s = &hub(cx).read(cx).audio;
                div()
                    .id("audio-bar")
                    .flex()
                    // A side bar: the icon over the value.
                    .when(crate::bar::vertical(cx), |el| el.flex_col().text_size(px(text::LABEL)))
                    .items_center()
                    .gap(px(BAR_GAP_PX))
                    .font_features(tabular_nums())
                    .child(icon(audio_icon(s), crate::style::bar_icon(BAR_ICON_PX), if s.all_muted { readable(palette.urgent_coral, palette) } else { palette.on_surface }))
                    .when(level, |el| el.child(div().text_color(palette.on_surface_variant.hsla()).when(s.all_muted, |el| el.opacity(UNAVAILABLE_OPACITY)).child(ltr_isolate(&volume_text(s.output.volume)))))
                    .on_mouse_down(MouseButton::Middle, |_: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        send(cx, AudioCommand::ToggleMuteAll);
                    })
                    .on_scroll(|e: &ScrollEvent, _, cx| {
                        let dy = match e.delta {
                            ScrollDelta::Lines(l) => l.y,
                            ScrollDelta::Pixels(p) => f32::from(p.y) / SCROLL_PX_PER_LINE,
                        };
                        if dy.abs() > SCROLL_DEAD_ZONE {
                            let step = step(cx);
                            send(cx, AudioCommand::AdjustVolume(dy.signum() * step));
                        }
                    })
                    .into_any_element()
            },
            window,
            cx,
        );
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(INITIAL_PANEL_H_PX))));
        let apps_tap = AppsTap::shared();
        let picker = Rc::new(RefCell::new(device_picker::State::default()));
        let close_picker = picker.clone();
        let panel = domain_view_observing(Domains::AUDIO.union(Domains::MEDIA), None, move |cx| {
            Some(cx.observe(&crate::state::shell(cx), move |_, shell, cx| {
                if shell.read(cx).panel.as_deref() != Some(ID) && !crate::floating::is_floating(ID, cx) {
                    close_picker.borrow_mut().close();
                }
            }))
        }, panel_view(panel_cx.clone(), size_cell.clone(), apps_tap.clone(), picker), window, cx);
        let side_presence = RefCell::new(Presence::default());
        let side_picker = Rc::new(RefCell::new(device_picker::State::default()));
        let close_side_picker = side_picker.clone();
        let monitor = panel_cx.monitor().to_string();
        let sidebar = domain_view_observing(Domains::AUDIO.union(Domains::MEDIA),
            None,
            move |cx| {
                Some(cx.observe(&crate::state::shell(cx), move |_, shell, cx| {
                    if !shell.read(cx).sidebar_visible_on(&monitor) && !crate::state::config(cx).read(cx).get().sidebar.pinned() {
                        close_side_picker.borrow_mut().close();
                    }
                }))
            },
            move |palette, window, cx| {
                let snapshot = AppsTap::snapshot(&apps_tap, window, cx);
                super::panel_fx::redraw_in(apps::KEEPALIVE, window, cx);
                let playing: Vec<apps::AppGroup> = snapshot.groups.iter().filter(|g| !g.corked).take(SIDEBAR_MAX_APPS).cloned().collect();
                let app_rows = side_presence.borrow_mut().frame(&playing, window);
                let lim = limit(cx);
                let names = {
                    let s = &hub(cx).read(cx).audio;
                    (device_name(&s.output, t("Output"), cx), device_name(&s.input, t("Microphone"), cx))
                };
                let s = &hub(cx).read(cx).audio;
                let row = |id: &'static str, ch: &Channel, devices: device_picker::Controls, set: fn(f32) -> AudioCommand, mic: bool| {
                    let volume = shown_volume(id, ch, lim);
                    let icon_name = match (mic, ch.muted) {
                        (true, true) => "mic-off",
                        (true, false) => "mic",
                        (false, muted) => volume_icon(volume, muted),
                    };
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(SIDEBAR_ROW_GAP_PX))
                        .child(
                            div()
                                .h(px(SIDE_IDENTITY_H))
                                .row()
                                .items_center()
                                .gap(px(tokens::SM))
                                .child(seat(icon_name, SIDE_SEAT_PX, palette.surface_container_high, if ch.muted { palette.urgent_coral } else { palette.primary }))
                                .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).child(devices.name))
                                .child(div().font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(ltr_isolate(&volume_text(volume)))),
                        )
                        .children(devices.list)
                        .child(big_slider(id, ch.volume / lim, icon_name, ch.muted, palette, move |v, _, cx| write(cx, set(v * lim))))
                };
                let out_devices = device_picker::controls("side-out-device", device_picker::Kind::Output, names.0, &snapshot, &side_picker, palette, cx);
                let in_devices = device_picker::controls("side-in-device", device_picker::Kind::Input, names.1, &snapshot, &side_picker, palette, cx);
                let player = player_level(&snapshot.groups, hub(cx).read(cx).media.as_ref());
                let rc = RowCx { tap: &apps_tap, limit: lim, all_muted: s.all_muted, outputs: &[], default_sink: None, palette, id_prefix: "side-app", player };
                let app_list = (!app_rows.is_empty()).then(|| sidebar_apps(&app_rows, &rc));
                card(palette)
                    .flex()
                    .flex_col()
                    .gap(px(tokens::MD))
                    .child(
                        div()
                            .row()
                            .items_center()
                            .gap(px(tokens::SM))
                            .child(seat(audio_icon(s), SIDE_SEAT_PX, palette.primary_container, readable(palette.primary, palette)))
                            .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).child(t("Sound"))),
                    )
                    .child(row(SIDE_OUT_SLIDER, &s.output, out_devices, AudioCommand::SetVolume, false))
                    .child(row(SIDE_IN_SLIDER, &s.input, in_devices, AudioCommand::SetMicVolume, true))
                    .when_some(app_list, |el, list| el.child(list))
                    .when(!s.available, |el| el.opacity(UNAVAILABLE_OPACITY))
                    .into_any_element()
            },
            window,
            cx,
        );
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: size_cell }),
            sidebar: Some(sidebar),
            on_click: None,
            on_secondary_click: Some(Rc::new(|_, cx| send(cx, AudioCommand::ToggleMute))),
        }
    });
    // Its per-app tap stops ~1.6 s after the card stops drawing; the rest is in its view.
    r.sidebar_card(ID, mandara_plugins::CardRelease::Views);

    r.command(ID, CommandSpec::new("audio status", tk("Output / input volume and mute"), |_, cx| Ok(json(&hub(cx).read(cx).audio))));
    // Per-app mixer and device pickers (same calls as Studio → Audio & media).
    r.command(ID, CommandSpec::new("audio streams", tk("Apps playing sound, with their own volume and mute"), |_, _| Ok(json(mandara_services::audio::mixer()?.streams))));
    r.command(ID, CommandSpec::new("audio devices", tk("Output and input devices with your names; the default is marked, hidden ones too"), |_, cx| {
        let m = mandara_services::audio::mixer()?;
        let cfg = crate::state::config(cx).read(cx).get().audio.clone();
        let annotate = |list: &[mandara_services::audio::Device]| -> Vec<serde_json::Value> {
            list.iter()
                .map(|d| {
                    let mut v = serde_json::to_value(d).unwrap_or_default();
                    if let Some(o) = v.as_object_mut() {
                        o.insert("label".into(), cfg.device_label(&d.name, &d.description).into());
                        o.insert("hidden".into(), cfg.is_hidden(&d.name).into());
                    }
                    v
                })
                .collect()
        };
        Ok(serde_json::json!({ "outputs": annotate(&m.outputs), "inputs": annotate(&m.inputs) }))
    }));
    for (path, summary, output) in [("audio output next", tk("Switch to the next output device (skips hidden ones)"), true), ("audio input next", tk("Switch to the next input device (skips hidden ones)"), false)] {
        r.command(
            ID,
            CommandSpec::new(path, summary, move |_, cx| {
                let m = mandara_services::audio::mixer()?;
                let cfg = crate::state::config(cx).read(cx).get().audio.clone();
                let list = if output { &m.outputs } else { &m.inputs };
                let next = next_device(list, &cfg).ok_or_else(|| t("No other device to switch to").to_string())?;
                if output { mandara_services::audio::set_default_output(&next.name)? } else { mandara_services::audio::set_default_input(&next.name)? }
                Ok(serde_json::json!({ "default": next.name, "label": cfg.device_label(&next.name, &next.description) }))
            }),
        );
    }
    r.command(
        ID,
        CommandSpec::new("audio stream volume", tk("Set one app stream's volume in percent (0-150)"), |a, _| {
            let index = stream_index(a.number(0)?)?;
            mandara_services::audio::set_stream_volume(index, a.number(1)? as f32 / PERCENT)?;
            Ok(serde_json::json!({ "stream": index, "volume": a.number(1)? }))
        })
        .arg(ArgSpec::required("stream", ArgKind::Number, tk("index from `audio streams`")))
        .arg(ArgSpec::required("percent", ArgKind::Number, "0-150").range(0.0, f64::from(MAX_VOLUME * PERCENT)))
        .example("audio stream volume 42 60"),
    );
    r.command(
        ID,
        CommandSpec::new_output("audio stream mute", tk("Mute or unmute one app stream"), |a, cx| {
            let index = stream_index(a.number(0)?)?;
            // Your own mute: while everything is muted, kept for its release.
            let muted = mandara_services::audio::mixer()?.streams.into_iter().find(|s| s.index == index).ok_or("no such stream")?.own_muted;
            Ok(Output::Pending(apps::request_then_refresh(AudioCommand::SetStreamMute(vec![index], !muted), cx)?))
        })
        .arg(ArgSpec::required("stream", ArgKind::Number, tk("index from `audio streams`"))),
    );
    r.command(
        ID,
        CommandSpec::new_output("audio stream output", tk("Send one app stream to another output"), |a, cx| {
            let index = stream_index(a.number(0)?)?;
            request(cx, AudioCommand::MoveStreams(vec![index], a.str(1)?.to_string()))
        })
        .arg(ArgSpec::required("stream", ArgKind::Number, tk("index from `audio streams`")))
        .arg(ArgSpec::required("device", ArgKind::String, tk("device name from `audio devices`"))),
    );
    for (path, summary, output) in [("audio output set", tk("Make a device the default output"), true), ("audio input set", tk("Make a device the default input"), false)] {
        r.command(
            ID,
            CommandSpec::new(path, summary, move |a, _| {
                let name = a.str(0)?.to_string();
                if output { mandara_services::audio::set_default_output(&name)? } else { mandara_services::audio::set_default_input(&name)? }
                Ok(serde_json::json!({ "default": name }))
            })
            .arg(ArgSpec::required("device", ArgKind::String, tk("device name from `audio devices`"))),
        );
    }
    r.command(
        ID,
        CommandSpec::new_output("audio volume set", tk("Set output volume in percent (0-150)"), |a, cx| request(cx, AudioCommand::SetVolume(a.number(0)? as f32 / PERCENT)))
            .arg(ArgSpec::required("percent", ArgKind::Number, "0-150").range(0.0, f64::from(MAX_VOLUME * PERCENT)))
            .example("audio volume set 40"),
    );
    for (path, summary, sign) in [("audio volume up", tk("Raise volume"), 1.0), ("audio volume down", tk("Lower volume"), -1.0)] {
        r.command(
            ID,
            CommandSpec::new_output(path, summary, move |a, cx| {
                let step = a.get(0).and_then(|s| s.parse::<f32>().ok()).map(|p| p / PERCENT).unwrap_or_else(|| step(cx));
                request(cx, AudioCommand::AdjustVolume(sign * step))
            })
            .arg(ArgSpec::optional("step", ArgKind::Number, tk("percent, default: Studio → Audio & media → Volume step"))),
        );
    }
    r.command(ID, CommandSpec::new_output("audio mute", tk("Toggle output mute"), |_, cx| request(cx, AudioCommand::ToggleMute)));
    r.command(
        ID,
        CommandSpec::new_output("audio mute-all", tk("Mute all sound: every output and app at once; off restores your own mutes"), |a, cx| match a.str(0)? {
            "on" => request(cx, AudioCommand::SetMuteAll(true)),
            "off" => request(cx, AudioCommand::SetMuteAll(false)),
            "toggle" => request(cx, AudioCommand::ToggleMuteAll),
            _ => {
                let saved = mandara_services::audio::mute::MuteState::load(&mandara_services::audio::mute::state_path());
                Ok(Output::Value(serde_json::json!({
                    "all_muted": hub(cx).read(cx).audio.all_muted,
                    "outputs": saved.sinks.len(),
                    "streams": saved.streams.len(),
                    "pending": saved.pending.len(),
                })))
            }
        })
        .arg(ArgSpec::required("state", ArgKind::Enum, tk("on / off / toggle / status")).choices(&["on", "off", "toggle", "status"]))
        .example("audio mute-all toggle"),
    );
    r.command(ID, CommandSpec::new_output("audio mic mute", tk("Toggle microphone mute"), |_, cx| request(cx, AudioCommand::ToggleMicMute)));
    r.command(
        ID,
        CommandSpec::new_output("audio mic volume set", tk("Set microphone volume in percent"), |a, cx| request(cx, AudioCommand::SetMicVolume(a.number(0)? as f32 / PERCENT)))
            .arg(ArgSpec::required("percent", ArgKind::Number, "0-150").range(0.0, f64::from(MAX_VOLUME * PERCENT))),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The spectrum belongs to the app playing the music, never to
    /// EasyEffects (whose stream carries everyone's sound).
    #[test]
    fn the_spectrum_sits_under_the_app_playing() {
        let g = |key: &str, name: &str, corked: bool| apps::AppGroup { key: key.into(), name: name.to_string().into(), corked, ..Default::default() };
        let groups = [g("com.github.wwmm.easyeffects", "Easy Effects", false), g("firefox", "Firefox", true), g("spotify", "Spotify", false), g("mpv", "mpv", false)];
        assert_eq!(spectrum_host(&groups, Some("Spotify")).map(|g| g.key.as_str()), Some("spotify"));
        assert_eq!(spectrum_host(&groups, Some("mpv")).map(|g| g.key.as_str()), Some("mpv"));
        assert_eq!(spectrum_host(&groups, None).map(|g| g.key.as_str()), Some("spotify"), "the first one playing");
        assert_eq!(spectrum_host(&groups[..2], None), None, "EasyEffects alone, or a paused app, hosts nothing");
    }

    /// A player that keeps its own volume (Rufin) put it back on its
    /// stream at every play or pause, undoing what the app's slider had
    /// set on the stream: its row now sets the player's own level, paused
    /// or playing, and every other row still sets its streams.
    #[test]
    fn the_media_players_row_sets_the_players_own_volume() {
        use mandara_services::{MediaState, PlaybackStatus};
        let g = |key: &str, name: &str, corked: bool| apps::AppGroup { key: key.into(), name: name.to_string().into(), corked, volume: 0.51, ..Default::default() };
        let groups = [g("com.github.wwmm.easyeffects", "Easy Effects", false), g("firefox", "Firefox", false), g("rufin", "Rufin", true)];
        let player = |identity: &str, status: PlaybackStatus, volume: Option<f64>| {
            let mut m = MediaState::default();
            (m.identity, m.status, m.volume) = (identity.into(), status, volume);
            m
        };
        let mut rufin = player("Rufin", PlaybackStatus::Paused, Some(0.25));
        let level = player_level(&groups, Some(&rufin));
        assert_eq!(level, Some(("rufin", 0.25)), "paused too: pausing is exactly when the level used to jump back");
        assert_eq!(apps::player_volume(&groups[2], level), Some(0.25), "the row shows the player's level, not the stream's 51 %");
        assert_eq!(apps::player_volume(&groups[1], level), None, "other apps keep their stream volume");
        rufin.status = PlaybackStatus::Playing;
        assert_eq!(player_level(&groups, Some(&rufin)), Some(("rufin", 0.25)));
        rufin.volume = None;
        assert_eq!(player_level(&groups, Some(&rufin)), None, "a player whose volume you can't change keeps the stream slider");
        assert_eq!(player_level(&groups, None), None);
        let effects = player("Easy Effects", PlaybackStatus::Playing, Some(1.0));
        assert_eq!(player_level(&groups, Some(&effects)), None, "never an effects processor's row");
    }

    #[test]
    fn next_device_skips_hidden_and_wraps() {
        use mandara_services::audio::Device;
        let d = |name: &str, default: bool| Device { name: name.into(), description: name.into(), is_default: default, ..Default::default() };
        let mut cfg = mandara_config::alerts::AudioConfig::default();
        let list = [d("a", false), d("b", true), d("c", false)];
        assert_eq!(next_device(&list, &cfg).map(|d| d.name.as_str()), Some("c"));
        cfg.hidden_devices.push("c".into());
        assert_eq!(next_device(&list, &cfg).map(|d| d.name.as_str()), Some("a"));
        cfg.hidden_devices.push("a".into());
        assert!(next_device(&list, &cfg).is_none(), "nothing else to switch to");
    }

    #[test]
    fn volume_labels_cover_boost_range() {
        assert_eq!(volume_text(0.42).as_ref(), "42%");
        assert_eq!(volume_text(1.37).as_ref(), "137%");
        assert_eq!(volume_text(9.0).as_ref(), format!("{:.0}%", MAX_VOLUME * PERCENT));
        assert_eq!(volume_icon(0.0, false), "volume-mute");
        assert_eq!(volume_icon(0.3, false), "volume-low");
        assert_eq!(volume_icon(0.9, true), "volume-mute");
        let all = AudioState { all_muted: true, ..Default::default() };
        assert_eq!(audio_icon(&all), "volume-off", "global mute has its own glyph");
        assert!(crate::icons::ICON_NAMES.contains(&audio_icon(&all)));
    }

    #[test]
    fn the_giant_names_the_output_and_its_level() {
        let mut s = AudioState { available: true, ..Default::default() };
        s.output.volume = 0.65;
        s.input.volume = 0.4;
        let f = poster_facts(&s, "Speakers", 0.65, 0.4, 3, Some(("Spotify", "Midnight Run — Neovibes")));
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Speakers", "65%"));
        assert_eq!(f.fig.as_deref(), Some("3 OUTPUTS"));
        assert!(f.sub_left.is_none(), "no codec, no mute: no sub-row at all");
        assert!(f.sub_right.is_none());
        let strip = f.strip.expect("an available panel has a strip");
        assert!(strip.spectrum && !strip.bad && !strip.pill_bad);
        assert_eq!(strip.eyebrow, "Spotify", "the strip names the playing app");
        assert_eq!(strip.pill.as_deref(), Some("Midnight Run — Neovibes"));
        assert_eq!(strip.side.big, "40%", "the microphone level, and only there");
    }

    #[test]
    fn muted_and_all_muted_turn_the_giant_and_strip_coral() {
        let mut s = AudioState { available: true, ..Default::default() };
        s.output.volume = 0.65;
        s.output.muted = true;
        let f = poster_facts(&s, "Speakers", 0.65, 0.4, 2, None);
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Speakers", "Muted"));
        assert!(f.right_bad && f.tick == Tick::Coral);
        assert_eq!(f.sub_left.as_deref(), Some("Output is muted"));
        assert_eq!(f.sub_right.as_deref(), Some("MUTED"));
        let strip = f.strip.expect("strip");
        assert_eq!(strip.pill.as_deref(), Some("Muted"));
        assert!(strip.spectrum && strip.pill_bad && !strip.bad);

        s.all_muted = true;
        let f = poster_facts(&s, "Speakers", 0.65, 0.4, 2, None);
        assert_eq!(f.sub_left.as_deref(), Some("All sound muted"));
        assert_eq!(f.sub_right.as_deref(), Some("ALL SOUND MUTED"));
        let strip = f.strip.expect("strip");
        assert!(strip.bad && !strip.spectrum);
        assert_eq!((strip.big.as_str(), strip.pill.as_deref()), ("Muted", Some("Your own mutes are kept")));
    }

    #[test]
    fn codec_rides_the_sub_row_and_the_strip_pill() {
        let mut s = AudioState { available: true, ..Default::default() };
        s.output.volume = 1.37;
        s.output.codec = Some("AAC".to_string());
        s.input.volume = 0.6;
        let f = poster_facts(&s, "WH-1000XM5 Headphones", 1.37, 0.6, 3, Some(("Spotify", "Midnight Run — Neovibes")));
        assert_eq!(f.right, "137%");
        assert_eq!(f.sub_left.as_deref(), Some("Bluetooth · AAC"));
        let strip = f.strip.expect("strip");
        assert_eq!(strip.pill.as_deref(), Some("AAC"), "the codec, not the track, names the link");
    }

    #[test]
    fn long_device_names_are_shortened_once_for_the_chrome() {
        // A real sink's full description.
        let long = "Ryzen HD Audio Controller Analog Stereo";
        let mut s = AudioState { available: true, ..Default::default() };
        s.output.volume = 0.8;
        s.input.volume = 1.0;
        let f = poster_facts(&s, long, 0.8, 1.0, 1, None);
        let strip = f.strip.expect("strip");
        // The chrome names the device short — generic tail cut, capped at
        // a word boundary, never mid-word — while the blocks below keep
        // the full name for the switching decision.
        assert_eq!(f.word, "Ryzen HD Audio");
        assert!(f.sub_left.is_none(), "no codec, no mute: the long name is not repeated in the sub-row");
        // No host, no codec: no pill at all, never the (long) device name.
        assert!(strip.pill.is_none());
        assert_eq!(strip.eyebrow, "Output level");
    }

    #[test]
    fn the_demo_player_still_hosts_the_spectrum() {
        // The sandbox demo player: stream app id org.mandara.demo.music,
        // desktop name "Music", MPRIS identity "Corniche Radio" — no
        // plays_for match, so the first playing app hosts.
        let g = apps::AppGroup { key: "org.mandara.demo.music".into(), name: "Music".to_string().into(), corked: false, ..Default::default() };
        assert_eq!(spectrum_host(std::slice::from_ref(&g), Some("Corniche Radio")).map(|g| g.key.as_str()), Some("org.mandara.demo.music"));
        assert_eq!(spectrum_host(&[g], None).map(|g| g.key.as_str()), Some("org.mandara.demo.music"));
    }

    #[test]
    fn an_unavailable_server_gets_the_short_panel_facts() {
        let s = AudioState::default();
        let f = poster_facts(&s, "Speakers", 0.0, 0.0, 0, None);
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Sound", "Off"));
        assert!(f.strip.is_none() && f.fig.is_none());
        assert_eq!(f.sub_right.as_deref(), Some("UNAVAILABLE"));
    }

    #[test]
    fn peaks_hold_then_fall() {
        let mut pk = PeakHold::new();
        let mut bands = [0.0f32; mandara_services::spectrum::BANDS];
        bands[3] = 0.8;
        let held = pk.update(&bands);
        assert_eq!(held[3], 0.8);
        // A quiet frame holds the peak (decay over one frame is tiny), then
        // silence lets it fall toward the resting level.
        let held = pk.update(&[]);
        assert!(held[3] > 0.5 && held[3] <= 0.8, "{}", held[3]);
        pk.at = Instant::now() - Duration::from_secs(10);
        let held = pk.update(&[]);
        assert!(held[3] < 0.1, "{}", held[3]);
    }

    #[test]
    fn stream_indices_are_validated() {
        assert_eq!(stream_index(42.0), Ok(42));
        assert!(stream_index(-1.0).is_err() && stream_index(1.5).is_err());
    }
}
