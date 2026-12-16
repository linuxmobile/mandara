//! Audio plugin: volume icon + level in the bar (scroll to adjust, right
//! click mutes the output, middle click mutes all sound); a poster panel
//! with one output hero — the device (its picker trigger), its level
//! stated once, the live spectrum only while something plays, and the
//! output slider inside the same card (coral when all sound is muted) —
//! a compact microphone card carrying its level once, and separated
//! per-app cards with each app's own volume, mute and output ([`apps`])
//! when any app is playing; a compact sidebar card.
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
const BADGE_MIC_PX: f32 = 36.0;
const SLIDER_H: f32 = 40.0;
const VIZ_H: f32 = 36.0;
const ROW_GAP: f32 = tokens::SM;
/// Gap between spectrum bars.
const VIZ_BAR_GAP_PX: f32 = 3.0;
/// Apps that process everyone's sound (their own stream always "plays"),
/// never the one the spectrum belongs to.
const EFFECT_APPS: [&str; 6] = ["easyeffects", "pulseeffects", "noisetorch", "jamesdsp", "carla", "pipewire"];

// The output hero: padding, radius, the word row (device trigger +
// numeral, the numeral's width reserved for the longest "150%"), the
// trigger height the device picker draws at, the microphone readout
// column, and the unavailable card's height (padding, title row, gap,
// one body line). The bad (all-muted) hero's coral pastel and ink, the
// statement pill and the sunny bleeding off the corner come from the
// strip consts below.
const EYEBROW_H_PX: f32 = 16.0;
const SECTION_GAP_PX: f32 = tokens::SM;
const HERO_PAD_PX: f32 = 18.0;
const HERO_RADIUS_PX: f32 = 20.0;
const HERO_WORD_PX: f32 = 36.0;
const HERO_NUM_PX: f32 = 48.0;
const HERO_NUM_W_PX: f32 = 150.0;
const HERO_WORD_ROW_H_PX: f32 = 52.0;
const HERO_TRIGGER_H_PX: f32 = 40.0;
const MIC_READOUT_W_PX: f32 = 64.0;
const UNAVAILABLE_CARD_H_PX: f32 = 92.0;
const STRIP_PILL_TEXT_PX: f32 = 13.0;
const STRIP_PILL_PAD_X_PX: f32 = 14.0;
const STRIP_PILL_ROW_H_PX: f32 = 34.0;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
/// Word-boundary cap for a shortened device name in the poster chrome
/// (see [`short_device_name`]): the full name stands in the picker list.
const STRIP_SIDE_NAME_MAX_CHARS: usize = 18;
const STRIP_TINT_ALPHA: f32 = 0.62;
const STRIP_BAD_L: f32 = 0.8;
const STRIP_BAD_C: f32 = 0.09;
const STRIP_BAD_INK_L: f32 = 0.27;
const STRIP_BAD_INK_C: f32 = 0.05;
/// Footer hint row height.
const FOOTER_H_PX: f32 = 28.0;
/// Spectrum peak caps fall at this rate (levels per second).
const PEAK_DECAY_PER_S: f32 = 0.6;

// Apps section (per-app volume): separated rows under an eyebrow; the list
// scrolls once it would push the panel past MAX_PANEL_H.
const APP_ROW_GAP: f32 = tokens::SM;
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
/// The sidebar output strip (the panel hero compressed): its radius and
/// padding, the device word row and numeral, the head row and the
/// dropped-in trigger row while all sound is muted.
const SIDE_STRIP_RADIUS_PX: f32 = 17.0;
const SIDE_STRIP_PAD_PX: f32 = 14.0;
const SIDE_WORD_PX: f32 = 17.0;
const SIDE_NUMERAL_PX: f32 = 29.0;
const SIDE_NUMERAL_W_PX: f32 = 104.0;
const SIDE_WORD_ROW_H_PX: f32 = 36.0;
const SIDE_HEAD_H_PX: f32 = 28.0;
const SIDE_TRIGGER_H_PX: f32 = 40.0;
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

/// What the output hero states, each fact in its one seat: the device
/// word (the picker trigger's short name, or "Muted" when all sound is
/// muted), the level numeral (the kept percent even then), the output
/// count only when there is a choice to make, and one statement pill —
/// the all-muted consequence, the output's mute, the Bluetooth codec,
/// or the playing track, in that priority. The microphone level is not
/// here: it stands in the microphone card, once.
#[derive(Clone)]
struct HeroFacts {
    word: String,
    fig: Option<String>,
    numeral: String,
    bad: bool,
    pill: Option<String>,
    pill_bad: bool,
    /// The pill is the host app's playing track: that app's row then
    /// omits its media sub-line, so the track is stated once.
    pill_is_media: bool,
    /// Something is playing (and nothing is muted): the spectrum row
    /// earns its place in the hero. Silent, there is no spectrum row.
    show_spectrum: bool,
}

fn hero_facts(s: &AudioState, out_name: &str, out_vol: f32, outputs_count: usize, host: Option<(&str, &str)>) -> HeroFacts {
    let (pill, pill_bad, pill_is_media) = if s.all_muted {
        (Some(t("Your own mutes are kept").to_string()), false, false)
    } else if s.output.muted {
        (Some(t("Muted").to_string()), true, false)
    } else if let Some(codec) = &s.output.codec {
        (Some(codec.clone()), false, false)
    } else if let Some((_, media)) = host.filter(|(_, media)| !media.is_empty()) {
        (Some(media.to_string()), false, true)
    } else {
        (None, false, false)
    };
    HeroFacts {
        word: if s.all_muted { t("Muted").to_string() } else { short_device_name(out_name) },
        fig: (outputs_count > 1).then(|| tf("{count} OUTPUTS", &[("count", &outputs_count)])),
        numeral: volume_text(out_vol).to_string(),
        bad: s.all_muted,
        pill,
        pill_bad,
        pill_is_media,
        show_spectrum: host.is_some() && !s.all_muted && !s.output.muted,
    }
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

/// The microphone's shape badge: a circle, its own hue turn.
const BADGE_MIC: BadgeFit = (mandara_core::shape::Shape::Circle, 0.55, 0.0);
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

/// The output hero: one card carrying the output's facts once — the
/// OUTPUT eyebrow (with the count only when there is a choice), the
/// mute pill, the device (its picker trigger, short name; the picker's
/// list keeps the full names for the switching decision; when all
/// sound is muted the word becomes "Muted" and the trigger drops to
/// its own row below), the level numeral, the spectrum row while
/// something plays, one statement pill, and the output slider.
/// Returns the element and its exact height.
fn output_hero(
    s: &AudioState,
    devices: device_picker::Controls,
    lim: f32,
    facts: &HeroFacts,
    bands: Option<(&[f32], &[f32])>,
    mono: &SharedString,
    palette: &MandaraPalette,
) -> (AnyElement, f32) {
    let o = &s.output;
    let volume = shown_volume(OUT_SLIDER, o, lim);
    let hue = palette.urgent_coral.hue();
    let (fill, ink) = if facts.bad {
        (Color::oklch(STRIP_BAD_L, STRIP_BAD_C, hue), Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_INK_C, hue))
    } else {
        (palette.primary, palette.on_primary)
    };
    let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
    let device_picker::Controls { name: dev_name, list: dev_list, height: list_h } = devices;
    let mut dev_name = Some(dev_name);
    let show_spectrum = facts.show_spectrum;
    let pill_text = facts.pill.clone();
    let has_list = dev_list.is_some();
    let mut h = HERO_PAD_PX * 2.0 + HEAD_H_PX + ROW_GAP + HERO_WORD_ROW_H_PX;
    if facts.bad {
        h += ROW_GAP + HERO_TRIGGER_H_PX;
    }
    if show_spectrum {
        h += ROW_GAP + VIZ_H;
    }
    if pill_text.is_some() {
        h += ROW_GAP + STRIP_PILL_ROW_H_PX;
    }
    if has_list {
        h += ROW_GAP + list_h;
    }
    h += ROW_GAP + SLIDER_H;
    let word_left: AnyElement = if facts.bad {
        div().flex_1().min_w(px(0.0)).truncate().whitespace_nowrap().child(facts.word.clone()).into_any_element()
    } else {
        div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .child(dev_name.take().expect("the device trigger moves into the word row"))
            .into_any_element()
    };
    let mut col = div()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(HEAD_H_PX))
                .flex_none()
                .row()
                .items_center()
                .justify_between()
                .gap(px(HEAD_GAP_PX))
                .child(
                    div()
                        .flex()
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_size(px(text::CAPTION))
                                .font_weight(FontWeight::BOLD)
                                .text_color(on_tint.hsla())
                                .child(t("OUTPUT")),
                        )
                        .when_some(facts.fig.clone(), |el, fig| {
                            el.child(
                                div()
                                    .font_family(mono.clone())
                                    .font_features(tabular_nums())
                                    .text_size(px(text::CAPTION))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(ink.hsla())
                                    .child(ltr_isolate(&fig)),
                            )
                        }),
                )
                .child(pill_button(
                    "audio-out-mute",
                    Some(if o.muted { "volume-mute" } else { "volume-high" }),
                    if o.muted { t("Muted") } else { t("Mute") },
                    ink,
                    palette,
                    move |_, cx| send(cx, AudioCommand::ToggleMute),
                )),
        )
        .child(div().h(px(ROW_GAP)))
        .child(
            div()
                .h(px(HERO_WORD_ROW_H_PX))
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::MD))
                .font_family(UNBOUNDED)
                .text_size(px(HERO_WORD_PX))
                .font_weight(FontWeight::BLACK)
                .text_color(ink.hsla())
                .child(word_left)
                .child(
                    div()
                        .w(px(HERO_NUM_W_PX))
                        .flex_none()
                        .text_end()
                        .font_family(UNBOUNDED)
                        .text_size(px(HERO_NUM_PX))
                        .line_height(px(HERO_WORD_ROW_H_PX))
                        .font_weight(FontWeight::BLACK)
                        .font_features(tabular_nums())
                        .whitespace_nowrap()
                        .child(ltr_isolate(&facts.numeral)),
                ),
        );
    if facts.bad {
        col = col
            .child(div().h(px(ROW_GAP)))
            .child(
                div()
                    .h(px(HERO_TRIGGER_H_PX))
                    .flex_none()
                    .flex()
                    .child(dev_name.take().expect("the device trigger drops below the Muted word")),
            );
    }
    if show_spectrum {
        col = col
            .child(div().h(px(ROW_GAP)))
            .child(spectrum_bars(bands.map(|(b, _)| b).unwrap_or(&[]), bands.map(|(_, p)| p), ink, ink, palette, VIZ_H, VIZ_BAR_GAP_PX));
    }
    if let Some(text) = pill_text {
        let pill = if facts.bad {
            strip_pill(text, ink, fill)
        } else if facts.pill_bad {
            strip_pill(text, Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_C, hue), Color::oklch(0.92, 0.03, hue))
        } else {
            strip_pill(text, palette.on_primary, palette.primary)
        };
        col = col
            .child(div().h(px(ROW_GAP)))
            .child(
                div()
                    .h(px(STRIP_PILL_ROW_H_PX))
                    .flex_none()
                    .row()
                    .child(div().flex_1().min_w(px(0.0)).flex().child(pill)),
            );
    }
    if let Some(list) = dev_list {
        col = col.child(div().h(px(ROW_GAP))).child(list);
    }
    col = col
        .child(div().h(px(ROW_GAP)))
        .child(crate::slider::slider(
            OUT_SLIDER.into(),
            o.volume / lim,
            crate::slider::Size::Large,
            crate::slider::Look { icon: Some(volume_icon(volume, o.muted)), muted: o.muted, fill: Some(ink), ..Default::default() },
            palette,
            move |v, _, cx| write(cx, AudioCommand::SetVolume(v * lim)),
        ));
    let el = tonal_card(fill, HERO_RADIUS_PX, palette)
        .relative()
        .overflow_hidden()
        .child(
            shape_div(mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                .absolute()
                .right(px(-STRIP_SUNNY_BLEED_PX))
                .top(px(-STRIP_SUNNY_BLEED_PX)),
        )
        .child(div().relative().p(px(HERO_PAD_PX)).flex().flex_col().child(col));
    (el.into_any_element(), h)
}

/// The microphone block: its device pill button, its level stated once
/// at the right of the head row, mute pill and slider. Returns the
/// element and its height.
fn mic_block(s: &AudioState, devices: device_picker::Controls, lim: f32, palette: &MandaraPalette) -> (AnyElement, f32) {
    let i = &s.input;
    let volume = shown_volume(IN_SLIDER, i, lim);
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
                .child(
                    div()
                        .w(px(MIC_READOUT_W_PX))
                        .flex_none()
                        .text_end()
                        .font_features(tabular_nums())
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if i.muted { palette.urgent_coral.hsla() } else { palette.on_surface.hsla() })
                        .child(ltr_isolate(&if i.muted { t("Muted").to_string() } else { volume_text(volume).to_string() })),
                )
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

/// The Apps section: separated app rows under an eyebrow, present only
/// when some app has rows — when nothing plays, the header's status
/// line already says so, once, and there is no empty card repeating it.
/// Returns the section and its height (zero when absent).
fn apps_card(rows: &[(apps::AppGroup, f32)], rc: &RowCx<'_>, max_list_h: f32, mono: &SharedString, cx: &App) -> (AnyElement, f32) {
    if rows.is_empty() {
        return (div().into_any_element(), 0.0);
    }
    let palette = rc.palette;
    let content_h = apps_content_h(rows, apps::ROW_H, APP_ROW_GAP);
    let list_h = content_h.min(max_list_h.max(0.0));
    let items = rows.iter().enumerate().map(|(i, (g, a))| {
        let gap = if i == 0 { 0.0 } else { APP_ROW_GAP };
        let h = apps::ROW_H + gap;
        div().flex_none().h(px(a * h)).overflow_hidden().opacity(*a).child(div().pt(px(gap)).child(apps::panel_row(g, rc, cx)))
    });
    let list = div().id("audio-apps-list").h(px(list_h)).flex().flex_col().children(items);
    let list = if content_h > list_h { gpui::StatefulInteractiveElement::overflow_y_scroll(list).into_any_element() } else { list.overflow_hidden().into_any_element() };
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
        let (available, out_name, mic_name, out_vol, glyph) = {
            let s = &hub.read(cx).audio;
            (
                s.available,
                device_name(&s.output, t("Speakers"), cx),
                device_name(&s.input, t("Microphone"), cx),
                shown_volume(OUT_SLIDER, &s.output, lim),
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
            hero_facts(s, &out_name, out_vol, outputs.len(), host_label.as_ref().map(|(n, m)| (n.as_str(), m.as_str())))
        };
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
            // No server, no dead controls: one card says it, with the
            // header's status line — nothing repeats it.
            size_cell.set(size(px(PANEL_W), px(PAD * 2.0 + HEADER_H_PX + GAP + UNAVAILABLE_CARD_H_PX + GAP + FOOTER_H_PX)));
            let card = tonal_card(palette.surface_container_low, CARD_RADIUS, palette)
                .p(px(CARD_PAD))
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .child(
                    div()
                        .h(px(HEAD_H_PX - tokens::SM))
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(shape_badge("volume-off", BADGE_MIC_PX, BADGE_APP, HEADER_TURN, palette))
                        .child(div().text_size(px(text::BODY)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("Sound off"))),
                )
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(t("No audio server is running")));
            return div()
                .size_full()
                .p(px(PAD))
                .flex()
                .flex_col()
                .child(reveal(&p, 0, panel_header(glyph, subtitle, palette, &mono, None)))
                .child(div().h(px(GAP)))
                .child(reveal(&p, 1, card))
                .child(div().h(px(GAP)))
                .child(reveal(&p, 2, footer_el))
                .into_any_element();
        }
        let out_devices = device_picker::controls("audio-out-device", device_picker::Kind::Output, SharedString::from(short_device_name(&out_name)), &snapshot, &picker, palette, cx);
        let in_devices = device_picker::controls("audio-in-device", device_picker::Kind::Input, mic_name.clone(), &snapshot, &picker, palette, cx);
        let (out_el, out_h) = {
            let s = &hub.read(cx).audio;
            output_hero(
                s,
                out_devices,
                lim,
                &facts,
                bands.as_ref().map(|b| (&b[..], &peak_vals[..])),
                &mono,
                palette,
            )
        };
        let (mic_el, mic_h) = {
            let s = &hub.read(cx).audio;
            mic_block(s, in_devices, lim, palette)
        };
        let rows = presence.borrow_mut().frame(&snapshot.groups, window);
        let default_sink = snapshot.outputs.iter().find(|d| d.is_default).map(|d| d.index);
        let player = player_level(&snapshot.groups, hub.read(cx).media.as_ref());
        // The host app's track stands in the hero pill, so its row
        // omits the media sub-line — stated once.
        let hero_host = if facts.pill_is_media { host_group.map(|g| g.key.as_str()) } else { None };
        let rc = RowCx { tap: &apps_tap, limit: lim, all_muted, outputs: &outputs, default_sink, palette, id_prefix: "audio-app", player, hero_host };
        let fixed_h = PAD * 2.0 + HEADER_H_PX + GAP + out_h + GAP + mic_h + GAP + FOOTER_H_PX;
        let (apps_el, apps_h) = apps_card(&rows, &rc, (MAX_PANEL_H - fixed_h - GAP - APPS_CHROME_H).max(0.0), &mono, cx);
        let apps_part_h = if apps_h > 0.0 { GAP + apps_h } else { 0.0 };
        size_cell.set(size(px(PANEL_W), px(fixed_h + apps_part_h)));
        let trailing = mute_all_button(all_muted, palette);
        div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .child(reveal(&p, 0, panel_header(glyph, subtitle, palette, &mono, Some(trailing))))
            .child(div().h(px(GAP)))
            .child(reveal(&p, 1, out_el))
            .child(div().h(px(GAP)))
            .child(reveal(&p, 2, mic_el))
            .when(apps_h > 0.0, |el| el.child(div().h(px(GAP))).child(reveal(&p, 3, apps_el)))
            .child(div().h(px(GAP)))
            .child(reveal(&p, 4, footer_el))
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

/// The sidebar's output strip: the panel hero compressed — the OUTPUT
/// eyebrow (count only when there is a choice) and the output's mute
/// pill, the short device word (its picker trigger; the full name stands
/// in the picker list) beside the level numeral, one statement pill,
/// and the slider inside the strip. While all sound is muted the word
/// becomes "Muted" and the trigger drops to its own row, as on the panel.
fn sidebar_output_strip(s: &AudioState, devices: device_picker::Controls, lim: f32, facts: &HeroFacts, mono: &SharedString, palette: &MandaraPalette) -> Div {
    let o = &s.output;
    let volume = shown_volume(SIDE_OUT_SLIDER, o, lim);
    let hue = palette.urgent_coral.hue();
    let (fill, ink) = if facts.bad {
        (Color::oklch(STRIP_BAD_L, STRIP_BAD_C, hue), Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_INK_C, hue))
    } else {
        (palette.primary, palette.on_primary)
    };
    let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
    let device_picker::Controls { name: dev_name, list: dev_list, .. } = devices;
    let mut dev_name = Some(dev_name);
    let word_left: AnyElement = if facts.bad {
        div().flex_1().min_w(px(0.0)).truncate().whitespace_nowrap().child(facts.word.clone()).into_any_element()
    } else {
        div().flex_1().min_w(px(0.0)).flex().child(dev_name.take().expect("the device trigger moves into the word row")).into_any_element()
    };
    let mut col = div()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(SIDE_HEAD_H_PX))
                .flex_none()
                .row()
                .items_center()
                .justify_between()
                .gap(px(tokens::SM))
                .child(
                    div()
                        .flex()
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_size(px(text::CAPTION))
                                .font_weight(FontWeight::BOLD)
                                .text_color(on_tint.hsla())
                                .child(t("OUTPUT")),
                        )
                        .when_some(facts.fig.clone(), |el, fig| {
                            el.child(
                                div()
                                    .font_family(mono.clone())
                                    .font_features(tabular_nums())
                                    .text_size(px(text::CAPTION))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(ink.hsla())
                                    .child(ltr_isolate(&fig)),
                            )
                        }),
                )
                .child(pill_button(
                    "side-out-mute",
                    Some(if o.muted { "volume-mute" } else { "volume-high" }),
                    if o.muted { t("Muted") } else { t("Mute") },
                    ink,
                    palette,
                    |_, cx| send(cx, AudioCommand::ToggleMute),
                )),
        )
        .child(div().h(px(ROW_GAP)))
        .child(
            div()
                .h(px(SIDE_WORD_ROW_H_PX))
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::MD))
                .font_family(UNBOUNDED)
                .text_size(px(SIDE_WORD_PX))
                .font_weight(FontWeight::BLACK)
                .text_color(ink.hsla())
                .child(word_left)
                .child(
                    div()
                        .w(px(SIDE_NUMERAL_W_PX))
                        .flex_none()
                        .text_end()
                        .font_family(UNBOUNDED)
                        .text_size(px(SIDE_NUMERAL_PX))
                        .line_height(px(SIDE_WORD_ROW_H_PX))
                        .font_weight(FontWeight::BLACK)
                        .font_features(tabular_nums())
                        .whitespace_nowrap()
                        .child(ltr_isolate(&facts.numeral)),
                ),
        );
    if facts.bad {
        col = col
            .child(div().h(px(ROW_GAP)))
            .child(div().h(px(SIDE_TRIGGER_H_PX)).flex_none().flex().child(dev_name.take().expect("the device trigger drops below the Muted word")));
    }
    if let Some(text) = &facts.pill {
        let pill = if facts.bad {
            strip_pill(text.clone(), ink, fill)
        } else if facts.pill_bad {
            strip_pill(text.clone(), Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_C, hue), Color::oklch(0.92, 0.03, hue))
        } else {
            strip_pill(text.clone(), palette.on_primary, palette.primary)
        };
        col = col
            .child(div().h(px(ROW_GAP)))
            .child(div().h(px(STRIP_PILL_ROW_H_PX)).flex_none().row().child(div().flex_1().min_w(px(0.0)).flex().child(pill)));
    }
    if let Some(list) = dev_list {
        col = col.child(div().h(px(ROW_GAP))).child(list);
    }
    col = col
        .child(div().h(px(ROW_GAP)))
        .child(crate::slider::slider(
            SIDE_OUT_SLIDER.into(),
            o.volume / lim,
            crate::slider::Size::Large,
            crate::slider::Look { icon: Some(volume_icon(volume, o.muted)), muted: o.muted, fill: Some(ink), ..Default::default() },
            palette,
            move |v, _, cx| write(cx, AudioCommand::SetVolume(v * lim)),
        ));
    tonal_card(fill, SIDE_STRIP_RADIUS_PX, palette)
        .relative()
        .overflow_hidden()
        .child(
            shape_div(mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                .absolute()
                .right(px(-STRIP_SUNNY_BLEED_PX))
                .top(px(-STRIP_SUNNY_BLEED_PX)),
        )
        .child(div().relative().p(px(SIDE_STRIP_PAD_PX)).flex().flex_col().child(col))
}

/// The sidebar's microphone block: its device trigger, its level stated
/// once at the right of the head row (the word "Muted" while muted, never
/// a percent beside it), and its slider.
fn sidebar_mic_block(s: &AudioState, devices: device_picker::Controls, lim: f32, palette: &MandaraPalette) -> Div {
    let i = &s.input;
    let volume = shown_volume(SIDE_IN_SLIDER, i, lim);
    let glyph = if i.muted { "mic-off" } else { "mic" };
    tonal_card(palette.surface_container_low, CARD_RADIUS, palette)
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
                .child(
                    div()
                        .w(px(MIC_READOUT_W_PX))
                        .flex_none()
                        .text_end()
                        .font_features(tabular_nums())
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if i.muted { palette.urgent_coral.hsla() } else { palette.on_surface.hsla() })
                        .child(ltr_isolate(&if i.muted { t("Muted").to_string() } else { volume_text(volume).to_string() })),
                ),
        )
        .when_some(devices.list, |el, list| el.child(div().h(px(ROW_GAP))).child(list))
        .child(div().h(px(ROW_GAP)))
        .child(big_slider(SIDE_IN_SLIDER, i.volume / lim, glyph, i.muted, palette, move |v, _, cx| write(cx, AudioCommand::SetMicVolume(v * lim))))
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
                let playing_count = snapshot.groups.iter().filter(|g| !g.corked).count();
                let playing: Vec<apps::AppGroup> = snapshot.groups.iter().filter(|g| !g.corked).take(SIDEBAR_MAX_APPS).cloned().collect();
                let app_rows = side_presence.borrow_mut().frame(&playing, window);
                let lim = limit(cx);
                let mono = fonts(cx).mono.clone();
                let s = &hub(cx).read(cx).audio;
                let subtitle: SharedString = if !s.available {
                    t("Audio server unavailable").into()
                } else if playing_count == 1 {
                    t("1 app is playing sound").into()
                } else if playing_count > 1 {
                    tf("{count} apps playing sound", &[("count", &playing_count)]).into()
                } else {
                    t("No apps are playing sound").into()
                };
                let header = panel_header(audio_icon(s), subtitle, palette, &mono, None);
                if !s.available {
                    return card(palette)
                        .flex()
                        .flex_col()
                        .gap(px(tokens::MD))
                        .child(header)
                        .child(
                            tonal_card(palette.surface_container_low, CARD_RADIUS, palette)
                                .p(px(CARD_PAD))
                                .flex()
                                .flex_col()
                                .gap(px(ROW_GAP))
                                .child(
                                    div()
                                        .h(px(HEAD_H_PX - tokens::SM))
                                        .row()
                                        .items_center()
                                        .gap(px(tokens::SM))
                                        .child(shape_badge("volume-off", BADGE_MIC_PX, BADGE_APP, HEADER_TURN, palette))
                                        .child(div().text_size(px(text::BODY)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("Sound off"))),
                                )
                                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(t("No audio server is running"))),
                        )
                        .into_any_element();
                }
                let names = (device_name(&s.output, t("Output"), cx), device_name(&s.input, t("Microphone"), cx));
                let out_vol = shown_volume(SIDE_OUT_SLIDER, &s.output, lim);
                let player_id = hub(cx).read(cx).media.as_ref().filter(|m| m.status == mandara_services::PlaybackStatus::Playing).map(|m| m.identity.clone());
                let host_group = spectrum_host(&snapshot.groups, player_id.as_deref());
                let host_label: Option<(String, String)> = host_group.map(|g| (g.name.to_string(), g.media.to_string()));
                let facts = hero_facts(s, &names.0, out_vol, visible_outputs(&snapshot.outputs, cx).len(), host_label.as_ref().map(|(n, m)| (n.as_str(), m.as_str())));
                let out_devices = device_picker::controls("side-out-device", device_picker::Kind::Output, SharedString::from(short_device_name(&names.0)), &snapshot, &side_picker, palette, cx);
                let in_devices = device_picker::controls("side-in-device", device_picker::Kind::Input, names.1.clone(), &snapshot, &side_picker, palette, cx);
                let player = player_level(&snapshot.groups, hub(cx).read(cx).media.as_ref());
                let rc = RowCx { tap: &apps_tap, limit: lim, all_muted: s.all_muted, outputs: &[], default_sink: None, palette, id_prefix: "side-app", player, hero_host: None };
                let app_fig = format!("{:02}", playing.len());
                card(palette)
                    .flex()
                    .flex_col()
                    .gap(px(tokens::MD))
                    .child(header)
                    .child(sidebar_output_strip(s, out_devices, lim, &facts, &mono, palette))
                    .child(sidebar_mic_block(s, in_devices, lim, palette))
                    .when(!app_rows.is_empty(), |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(SECTION_GAP_PX))
                                .child(eyebrow_row(t("APPS").to_string(), Some(&app_fig), &mono, palette))
                                .child(sidebar_apps(&app_rows, &rc)),
                        )
                    })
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
    fn the_hero_names_the_output_and_its_level_once() {
        let mut s = AudioState { available: true, ..Default::default() };
        s.output.volume = 0.65;
        s.input.volume = 0.4;
        let f = hero_facts(&s, "Speakers", 0.65, 3, Some(("Spotify", "Midnight Run — Neovibes")));
        assert_eq!((f.word.as_str(), f.numeral.as_str()), ("Speakers", "65%"));
        assert_eq!(f.fig.as_deref(), Some("3 OUTPUTS"), "a count when there is a choice");
        assert!(f.show_spectrum && !f.bad && !f.pill_bad);
        assert_eq!(f.pill.as_deref(), Some("Midnight Run — Neovibes"));
        assert!(f.pill_is_media, "the track rides the pill, so the app row omits it");
        // One output needs no count; the microphone level is not the
        // hero's fact at all (it stands in the microphone card).
        let f = hero_facts(&s, "Speakers", 0.65, 1, None);
        assert!(f.fig.is_none());
        assert!(!f.show_spectrum, "nothing playing: no spectrum row");
        assert!(f.pill.is_none());
    }

    #[test]
    fn muted_and_all_muted_turn_the_hero_coral() {
        let mut s = AudioState { available: true, ..Default::default() };
        s.output.volume = 0.65;
        s.output.muted = true;
        let f = hero_facts(&s, "Speakers", 0.65, 2, None);
        assert_eq!((f.word.as_str(), f.numeral.as_str()), ("Speakers", "65%"));
        assert!(!f.bad && f.pill_bad && !f.show_spectrum);
        assert_eq!(f.pill.as_deref(), Some("Muted"));

        s.all_muted = true;
        let f = hero_facts(&s, "Speakers", 0.65, 2, None);
        assert!(f.bad && !f.show_spectrum);
        assert_eq!((f.word.as_str(), f.numeral.as_str()), ("Muted", "65%"), "the kept level stands beside the word");
        assert_eq!(f.pill.as_deref(), Some("Your own mutes are kept"));
    }

    #[test]
    fn codec_rides_the_pill_and_the_track_stays_in_the_row() {
        let mut s = AudioState { available: true, ..Default::default() };
        s.output.volume = 1.37;
        s.output.codec = Some("AAC".to_string());
        s.input.volume = 0.6;
        let f = hero_facts(&s, "WH-1000XM5 Headphones", 1.37, 3, Some(("Spotify", "Midnight Run — Neovibes")));
        assert_eq!(f.numeral, "137%");
        assert_eq!(f.pill.as_deref(), Some("AAC"), "the codec, not the track, names the link");
        assert!(!f.pill_is_media, "the row keeps its media sub-line");
    }

    #[test]
    fn long_device_names_are_shortened_once_for_the_chrome() {
        // A real sink's full description.
        let long = "Ryzen HD Audio Controller Analog Stereo";
        let mut s = AudioState { available: true, ..Default::default() };
        s.output.volume = 0.8;
        s.input.volume = 1.0;
        let f = hero_facts(&s, long, 0.8, 1, None);
        // The chrome names the device short — generic tail cut, capped at
        // a word boundary, never mid-word — while the picker list keeps
        // the full name for the switching decision.
        assert_eq!(f.word, "Ryzen HD Audio");
        assert!(f.pill.is_none(), "no host, no codec: no pill at all");
        assert!(!f.show_spectrum);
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
    fn an_unavailable_server_gets_no_hero() {
        let s = AudioState::default();
        assert!(!s.available, "the panel draws the unavailable card, never a hero with dead controls");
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
