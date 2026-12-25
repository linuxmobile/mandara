//! On-screen displays: a small `mandara-osd` layer surface showing a
//! compact tonal card whose background *is* the level meter — a wave
//! fill along the card's length to the value (amber past 100 %, dim
//! grey while muted), a shape seat per kind, a mono eyebrow and one
//! display-face figure. It springs in, follows live changes, fades out
//! after `osd.hold_ms` and then the surface is destroyed (nothing stays
//! mapped, and the wave only travels while it is on screen).
//!
//! Kinds: volume, microphone, brightness, keyboard layout, Caps / Num /
//! Scroll Lock, keyboard backlight, now playing, power profile, do not
//! disturb, night light, privacy (microphone / camera / screen sharing),
//! audio output switches, battery alerts and custom ones from scripts
//! (`mandara msg osd show …`). Each kind has its own switch in
//! `[osd.kinds]`; `general.osd` switches all of it off.
//!
//! Placement: `general.osd_position` (bottom / top / centre, or a vertical
//! pill on the left / right edge), `osd.offset_*`, `osd.scale`; the output
//! follows `[displays.surfaces.osd]` (the focused one when allowed).
//! The surface respects exclusive zones, so the pill always clears the bar.
//!
//! Other modules call [`show`] with an [`OsdEvent`] (or [`show_kind`] with
//! a kind and an [`OsdPayload`]).
//!
//! On-screen displays are a first-party plugin, on by default. It owns
//! Studio → On-Screen Displays and the `osd …` commands. Switched off or
//! removed (or with `general.osd` off), no pill shows, an open one closes,
//! the shell stops comparing audio and keyboard-layout changes for pills,
//! and the keyboard-light sampling thread ends ([`follow`]). The brightness
//! level, its keys, the `brightness …` commands, the software dimming that
//! follows them and the brightness sound belong to the core and carry on;
//! so do low-battery alerts, and one set to show only as a pill posts a
//! notification instead. The `osd …` commands keep answering, with nothing
//! shown, so a script, hook or skill with a pill step carries on. Nothing
//! saved changes, and switching it on again shows only what changes from then on.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer};
use gpui::{App, AppContext as _, Context, Div, Entity, FontWeight, Global, IntoElement, ParentElement, PathBuilder, Render, SharedString, Styled, Window, WindowHandle, canvas, div, point, prelude::FluentBuilder as _, px};
use mandara_config::{OsdPosition, PluginsConfig, ShellConfig};
use mandara_core::{FrameClock, InputMaskRegistry, LayerSurfaceSpec, SpringValue, SurfaceRole, ToGpui};
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PluginInstance, PluginManifest, PluginRegistry};
use mandara_services::AudioState;
use mandara_services::backlight;
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use crate::bidi::{Bidi as _, ltr_isolate};
use crate::fonts::{fonts, tabular_nums};
use crate::hub::Hub;
use crate::icons::{ICON_NAMES, icon};
use crate::kit::text;
use crate::plugins::panel_fx::{elevation, readable, surface_edge};
use crate::state::config;
use crate::style::ClipRounded as _;

/// The plugin's id.
pub const ID: &str = "osd";
/// Owner of the brightness commands: the brightness keys use them, so they
/// work whether pills are on or off.
const CORE: &str = "core";

/// Volume changes smaller than this (fraction of 100 %) don't pop the OSD.
const VOLUME_EPSILON: f32 = 0.004;
/// The surface counts as configured once within this many px of its size.
const SIZE_TOLERANCE_PX: f32 = 2.0;
/// Presence below which a hidden OSD closes its surface.
const CLOSE_PRESENCE: f32 = 0.01;
/// Largest presence overshoot honoured, and the travel toward the edge
/// while entering / leaving (px; half of it for a centred OSD).
const PRESENCE_OVERSHOOT_MAX: f32 = 1.2;
const ENTER_TRAVEL_PX: f32 = 18.0;
const CENTER_TRAVEL_FACTOR: f32 = 0.5;
/// The floating card's metrics at scale 1: the outer corner radius
/// (Material 3 Expressive's rounded-rectangle card) and the glyph seat's
/// side (the glyph inside it is fitted per shape, see `seat_fit`).
const CARD_RADIUS_PX: f32 = 24.0;
const SEAT_PX: f32 = 38.0;
/// Levels above 100 % (+ this slack) render as "boosted" (amber).
const BOOST_THRESHOLD: f32 = 1.0005;
/// Highest level drawn (boosted volume).
const MAX_LEVEL: f32 = 1.5;
/// The wave meter: shore amplitude and wavelength at scale 1, the
/// sampling step along the shore, how fast the phase travels while the
/// OSD is on screen (radians per second: a full wavelength passes in
/// under a second, so the travel reads as motion, not drift), and how
/// quickly
/// the shore's amplitude grows with the level
/// (full amplitude by a third, flat into the edge below that).
const WAVE_AMP_PX: f32 = 3.5;
const WAVE_WAVELENGTH_PX: f32 = 38.0;
const WAVE_STEP_PX: f32 = 1.5;
const WAVE_PHASE_SPEED: f32 = 7.2;
const WAVE_GROWTH_PER_LEVEL: f32 = 3.0;
/// Muted wave tint and the furthest the boosted flood mixes the primary
/// container toward amber (past 100 %, by overage): capped so the card
/// stays a container tone the on-surface ink reads on.
const WAVE_MUTED_ALPHA: f32 = 0.30;
const BOOST_WAVE_MIX_MAX: f32 = 0.55;
/// The hero numeral (Unbounded): horizontal size, the vertical pill's
/// smaller figure, and the smaller share a word value ("Muted") takes in
/// the same seat.
const NUMERAL_PX: f32 = 25.0;
const VNUMERAL_PX: f32 = 16.0;
const NUMERAL_WORD_SHARE: f32 = 0.6;
const NUMERAL_MIN_W_PX: f32 = 80.0;
const NUMERAL_LEADING: f32 = 1.0;
/// The seat to the text column gap and the title/detail gaps, in px.
const SEAT_GAP_PX: f32 = 12.0;
const TITLE_GAP_PX: f32 = 1.0;
const BODY_GAP_PX: f32 = 4.0;
/// Stacked lines use a tighter leading than GPUI's default golden one
/// so headline-size text fits the card beside its detail.
const COMPACT_LEADING: f32 = 1.25;
/// Card padding (seat side / far side), in px.
const PILL_PAD_START_PX: f32 = 8.0;
const PILL_PAD_END_PX: f32 = 16.0;
/// State pill metrics: height, side padding, status glyph and its gap, and
/// the text bump over a label.
const BADGE_H_PX: f32 = 24.0;
const BADGE_PAD_PX: f32 = 9.0;
const BADGE_ICON_PX: f32 = 12.0;
const BADGE_GAP_PX: f32 = 4.0;
const BADGE_TEXT_BUMP_PX: f32 = 0.5;
/// Default brightness step and percent scale for the commands.
const DEFAULT_STEP_PERCENT: f32 = 5.0;
const PERCENT: f32 = 100.0;
/// Slack after the hold so the fade-out wake lands after the deadline.
const FADE_WAKE_SLACK: Duration = Duration::from_millis(16);
/// Shortest hold accepted (so a typo can't make the OSD flash invisibly).
const MIN_HOLD_MS: u64 = 300;
/// Horizontal pill.
const PILL_W: f32 = 300.0;
const PILL_H: f32 = 54.0;
/// Vertical pill (left / right positions, level kinds).
const VPILL_W: f32 = 54.0;
const VPILL_H: f32 = 212.0;
const VPILL_PAD_PX: f32 = 8.0;
const VPILL_GAP_PX: f32 = 10.0;
/// Room around the pill for its shadow and the entrance travel.
const MARGIN_X: f32 = 24.0;
const MARGIN_Y: f32 = 26.0;
/// Gap between the screen edge (or the bar's reserved band) and the pill.
const EDGE_GAP: f32 = 30.0;
/// Scale bounds.
const SCALE_RANGE: (f32, f32) = (0.6, 1.8);
/// Icon for custom OSDs that name no (known) icon.
const CUSTOM_ICON: &str = "bell";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OsdKind {
    Volume,
    Mic,
    Brightness,
    Layout,
    CapsLock,
    NumLock,
    ScrollLock,
    KeyboardBacklight,
    Media,
    PowerProfile,
    DoNotDisturb,
    NightLight,
    Privacy,
    OutputDevice,
    Battery,
    Custom,
}

impl OsdKind {
    pub const ALL: [OsdKind; 16] = [
        OsdKind::Volume,
        OsdKind::Mic,
        OsdKind::Brightness,
        OsdKind::Layout,
        OsdKind::CapsLock,
        OsdKind::NumLock,
        OsdKind::ScrollLock,
        OsdKind::KeyboardBacklight,
        OsdKind::Media,
        OsdKind::PowerProfile,
        OsdKind::DoNotDisturb,
        OsdKind::NightLight,
        OsdKind::Privacy,
        OsdKind::OutputDevice,
        OsdKind::Battery,
        OsdKind::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            OsdKind::Volume => "volume",
            OsdKind::Mic => "mic",
            OsdKind::Brightness => "brightness",
            OsdKind::Layout => "layout",
            OsdKind::CapsLock => "capslock",
            OsdKind::NumLock => "numlock",
            OsdKind::ScrollLock => "scrolllock",
            OsdKind::KeyboardBacklight => "kbd-backlight",
            OsdKind::Media => "media",
            OsdKind::PowerProfile => "power-profile",
            OsdKind::DoNotDisturb => "dnd",
            OsdKind::NightLight => "night-light",
            OsdKind::Privacy => "privacy",
            OsdKind::OutputDevice => "output-device",
            OsdKind::Battery => "battery",
            OsdKind::Custom => "custom",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "mic" | "microphone" => OsdKind::Mic,
            "layout" | "keyboard" => OsdKind::Layout,
            "capslock" | "caps" => OsdKind::CapsLock,
            "numlock" | "num" => OsdKind::NumLock,
            "scrolllock" | "scroll" => OsdKind::ScrollLock,
            other => return OsdKind::ALL.into_iter().find(|k| k.id() == other),
        })
    }

    /// Whether `[osd.kinds]` lets this kind show.
    pub fn enabled_in(self, cfg: &ShellConfig) -> bool {
        let k = &cfg.osd.kinds;
        match self {
            OsdKind::Volume => k.volume,
            OsdKind::Mic => k.microphone,
            OsdKind::Brightness => k.brightness,
            OsdKind::Layout => k.keyboard_layout,
            OsdKind::CapsLock | OsdKind::NumLock | OsdKind::ScrollLock => k.lock_keys,
            OsdKind::KeyboardBacklight => k.keyboard_backlight,
            OsdKind::Media => k.media,
            OsdKind::PowerProfile => k.power_profile,
            OsdKind::DoNotDisturb => k.do_not_disturb,
            OsdKind::NightLight => k.night_light,
            OsdKind::Privacy => k.privacy,
            OsdKind::OutputDevice => k.output_device,
            OsdKind::Battery => true,
            OsdKind::Custom => k.custom,
        }
    }

    /// On / off kinds (drawn with a state badge).
    fn is_toggle(self) -> bool {
        matches!(self, OsdKind::CapsLock | OsdKind::NumLock | OsdKind::ScrollLock | OsdKind::DoNotDisturb | OsdKind::NightLight | OsdKind::Privacy)
    }
}

/// What a caller hands [`show_kind`]: a level, an on/off state and text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OsdPayload {
    /// `0..=1` (volume may reach 1.5); `None` draws no level bar.
    pub level: Option<f32>,
    /// Off / muted (dims the chip; toggles show "Off").
    pub off: bool,
    /// Main text (layout name, profile, track…) or the toggle's detail.
    pub label: String,
    /// Replaces the kind's title.
    pub title: Option<String>,
    /// A bundled icon name replacing the kind's icon.
    pub icon: Option<String>,
}

impl OsdPayload {
    pub fn level(level: f32) -> Self {
        Self { level: Some(level), ..Default::default() }
    }

    pub fn toggle(on: bool) -> Self {
        Self { off: !on, ..Default::default() }
    }

    pub fn text(label: impl Into<String>) -> Self {
        Self { label: label.into(), ..Default::default() }
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }
}

/// One thing to display.
#[derive(Clone, Debug, PartialEq)]
pub struct OsdEvent {
    pub kind: OsdKind,
    /// `0..=1` (volume may go to 1.5 when boosted); `None` hides the bar.
    pub level: Option<f32>,
    pub muted: bool,
    /// Free text (keyboard layout name, track, profile…).
    pub label: String,
    /// Title override (custom OSDs, the track title).
    pub title: Option<String>,
    /// Icon override (a bundled icon name).
    pub icon: Option<String>,
}

impl OsdEvent {
    pub fn new(kind: OsdKind, payload: OsdPayload) -> Self {
        Self { kind, level: payload.level, muted: payload.off, label: payload.label, title: payload.title, icon: payload.icon }
    }

    pub fn volume(audio: &AudioState) -> Self {
        Self::new(OsdKind::Volume, OsdPayload { level: Some(audio.output.volume), off: audio.output.muted, ..Default::default() })
    }

    /// Global mute ("Mute all sound") switched on / off.
    pub fn mute_all(on: bool) -> Self {
        let label = if on { t("Every output and app is silent") } else { t("Restored as it was") };
        Self::new(OsdKind::Volume, OsdPayload { off: on, ..Default::default() }.with_title(t("All sound")).with_label(label).with_icon(if on { "volume-off" } else { "volume-high" }))
    }

    pub fn mic(audio: &AudioState) -> Self {
        Self::new(OsdKind::Mic, OsdPayload { level: Some(audio.input.volume), off: audio.input.muted, ..Default::default() })
    }

    pub fn brightness(level: f32) -> Self {
        Self::new(OsdKind::Brightness, OsdPayload::level(level))
    }

    pub fn layout(name: &str) -> Self {
        Self::new(OsdKind::Layout, OsdPayload::text(name))
    }

    pub fn caps(on: bool) -> Self {
        Self::new(OsdKind::CapsLock, OsdPayload::toggle(on))
    }

    pub fn num_lock(on: bool) -> Self {
        Self::new(OsdKind::NumLock, OsdPayload::toggle(on))
    }

    pub fn scroll_lock(on: bool) -> Self {
        Self::new(OsdKind::ScrollLock, OsdPayload::toggle(on))
    }

    pub fn keyboard_backlight(level: f32) -> Self {
        Self::new(OsdKind::KeyboardBacklight, OsdPayload::level(level))
    }

    /// Now playing: `title` by `artist`.
    pub fn media(title: &str, artist: &str) -> Self {
        Self::new(OsdKind::Media, OsdPayload::text(artist).with_title(title))
    }

    pub fn power_profile(profile: &str) -> Self {
        Self::new(OsdKind::PowerProfile, OsdPayload::text(profile_label(profile)))
    }

    pub fn dnd(on: bool) -> Self {
        Self::new(OsdKind::DoNotDisturb, OsdPayload::toggle(on))
    }

    /// Night light on / off, with the temperature in kelvin when known.
    pub fn night_light(on: bool, kelvin: Option<u32>) -> Self {
        Self::new(OsdKind::NightLight, OsdPayload::toggle(on).with_label(kelvin.map(|k| format!("{k} K")).unwrap_or_default()))
    }

    /// `what` ("Microphone", "Camera", "Screen sharing") started / stopped
    /// by `apps`.
    pub fn privacy(icon: &str, what: String, on: bool, apps: &str) -> Self {
        Self::new(OsdKind::Privacy, OsdPayload::toggle(on).with_title(what).with_label(apps).with_icon(icon))
    }

    pub fn output_device(name: &str) -> Self {
        Self::new(OsdKind::OutputDevice, OsdPayload::text(name))
    }

    /// Battery level `0..=1`, plugged in or not; at or below `low`
    /// (Power → low battery) it reads as low (amber, "off" chip).
    pub fn battery(level: f32, charging: bool, low: f32) -> Self {
        Self::new(OsdKind::Battery, OsdPayload { level: Some(level), off: !charging && level <= low, ..Default::default() })
    }

    fn icon(&self) -> &'static str {
        if let Some(name) = self.icon.as_deref() {
            return ICON_NAMES.iter().copied().find(|n| *n == name).unwrap_or(CUSTOM_ICON);
        }
        let level = self.level.unwrap_or(0.0);
        match self.kind {
            OsdKind::Volume if self.muted || level <= 0.001 => "volume-mute",
            OsdKind::Volume if level < 0.5 => "volume-low",
            OsdKind::Volume => "volume-high",
            OsdKind::Mic if self.muted => "mic-off",
            OsdKind::Mic => "mic",
            OsdKind::Brightness => "sun",
            OsdKind::Layout | OsdKind::KeyboardBacklight => "keyboard",
            OsdKind::CapsLock | OsdKind::NumLock | OsdKind::ScrollLock if self.muted => "lock-open",
            OsdKind::CapsLock | OsdKind::NumLock | OsdKind::ScrollLock => "lock",
            OsdKind::Media => "music",
            OsdKind::PowerProfile => "gauge",
            OsdKind::DoNotDisturb => "moon",
            OsdKind::NightLight => "sunset",
            OsdKind::Privacy => "shield",
            OsdKind::OutputDevice => "headphones",
            OsdKind::Battery => "battery",
            OsdKind::Custom => CUSTOM_ICON,
        }
    }

    fn title(&self) -> String {
        if let Some(title) = &self.title {
            return title.clone();
        }
        match self.kind {
            OsdKind::Volume => t("Volume").to_string(),
            OsdKind::Mic => t("Microphone").to_string(),
            OsdKind::Brightness => t("Brightness").to_string(),
            OsdKind::Layout => t("Keyboard layout").to_string(),
            OsdKind::CapsLock => t("Caps Lock").to_string(),
            OsdKind::NumLock => t("Num Lock").to_string(),
            OsdKind::ScrollLock => t("Scroll Lock").to_string(),
            OsdKind::KeyboardBacklight => t("Keyboard backlight").to_string(),
            OsdKind::Media => t("Now playing").to_string(),
            OsdKind::PowerProfile => t("Power mode").to_string(),
            OsdKind::DoNotDisturb => t("Do not disturb").to_string(),
            OsdKind::NightLight => t("Night light").to_string(),
            OsdKind::Privacy => t("Privacy").to_string(),
            OsdKind::OutputDevice => t("Sound output").to_string(),
            OsdKind::Battery => t("Battery").to_string(),
            OsdKind::Custom => String::new(),
        }
    }

    /// The right-hand readout (tabular numerals).
    fn value(&self) -> String {
        match self.kind {
            OsdKind::Volume | OsdKind::Mic if self.muted => t("Muted").to_string(),
            // Global mute: an on / off pill without a level.
            OsdKind::Volume if self.level.is_none() => t("On").to_string(),
            k if k.is_toggle() => if self.muted { t("Off") } else { t("On") }.to_string(),
            _ if self.level.is_none() => String::new(),
            _ => format!("{}%", (self.level.unwrap_or(0.0) * PERCENT).round() as i32),
        }
    }

    /// The body shape this event uses.
    fn body(&self) -> Body {
        if self.level.is_some() {
            Body::Level
        } else if self.kind.is_toggle() || self.kind == OsdKind::Volume {
            Body::Toggle
        } else {
            Body::Label
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Body {
    Level,
    Toggle,
    Label,
}

/// A readable name for a power-profiles-daemon profile.
pub fn profile_label(profile: &str) -> String {
    match profile {
        "power-saver" => t("Power saver").to_string(),
        "balanced" => t("Balanced").to_string(),
        "performance" => t("Performance").to_string(),
        other => other.to_string(),
    }
}

/// Shared OSD state (one per shell).
pub struct Osd {
    event: Option<OsdEvent>,
    shown_at: Option<Instant>,
    window: Option<WindowHandle<OsdView>>,
    /// The geometry the open surface was created with.
    geometry: Option<Geometry>,
    /// The automatic triggers, held only while pills are wanted.
    listening: Option<Listening>,
    /// The single pending wake-up that fades the OSD out after the hold;
    /// replaced (not stacked) by every new event, so a burst of volume
    /// steps leaves one timer instead of one per step.
    fade_wake: Option<gpui::Task<()>>,
}

/// What pops pills by itself; dropping it stops the work.
struct Listening {
    /// Compares audio and keyboard-layout changes from the hub.
    _hub: gpui::Subscription,
    /// Whether the keyboard lights are followed.
    leds_wanted: bool,
    /// Receives the keyboard lights (its sampling thread ends with it);
    /// `None` too on a keyboard without any.
    _leds: Option<gpui::Task<()>>,
}

#[derive(Clone)]
struct GlobalOsd(Entity<Osd>);
impl Global for GlobalOsd {}

fn osd(cx: &App) -> Option<Entity<Osd>> {
    cx.try_global::<GlobalOsd>().map(|g| g.0.clone())
}

/// Whether the plugin is on in `plugins`, readable where the registry
/// isn't. It ships switched on, so only switching it off or removing it
/// turns it off.
pub fn on(plugins: &PluginsConfig) -> bool {
    !plugins.disabled.iter().any(|d| d == ID) && !plugins.is_removed(ID)
}

/// Whether pills may show at all: the plugin and `general.osd`.
fn active(c: &ShellConfig) -> bool {
    c.general.osd && on(&c.plugins)
}

fn enabled(cx: &App) -> bool {
    active(config(cx).read(cx).get())
}

/// Whether any keyboard light has an on-screen display.
fn wants_leds(c: &ShellConfig) -> bool {
    active(c) && (c.osd.kinds.lock_keys || c.osd.kinds.keyboard_backlight)
}

fn hold(cfg: &ShellConfig) -> Duration {
    Duration::from_millis(cfg.osd.hold_ms.max(MIN_HOLD_MS))
}

/// Surface and pill sizes for the current settings.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Geometry {
    position: OsdPosition,
    scale: f32,
    offset: (f32, f32),
    surface: (f32, f32),
}

impl Geometry {
    fn of(cfg: &ShellConfig) -> Self {
        let scale = cfg.osd.scale.clamp(SCALE_RANGE.0, SCALE_RANGE.1);
        let position = cfg.general.osd_position;
        let w = (PILL_W + MARGIN_X * 2.0) * scale;
        let h = if position.is_vertical() { (VPILL_H + MARGIN_Y * 2.0) * scale } else { (PILL_H + MARGIN_Y * 2.0) * scale };
        Self { position, scale, offset: (cfg.osd.offset_x, cfg.osd.offset_y), surface: (w.round(), h.round()) }
    }
}

/// Shows `kind` with `payload` (respecting the plugin, `general.osd` and
/// the kind's switch). Returns whether it is shown.
pub fn show_kind(kind: OsdKind, payload: OsdPayload, cx: &mut App) -> bool {
    show(OsdEvent::new(kind, payload), cx)
}

/// Shows `event` (respecting the plugin, `general.osd` and `[osd.kinds]`). Returns
/// whether it is shown.
pub fn show(event: OsdEvent, cx: &mut App) -> bool {
    let Some(entity) = osd(cx) else { return false };
    let cfg = config(cx).read(cx).snapshot();
    if !active(&cfg) || !event.kind.enabled_in(&cfg) {
        return false;
    }
    entity.update(cx, |o, cx| {
        o.event = Some(event);
        o.shown_at = Some(Instant::now());
        cx.notify();
    });
    let geometry = Geometry::of(&cfg);
    let (open, stale) = {
        let o = entity.read(cx);
        let open = o.window.as_ref().is_some_and(|h| cx.windows().iter().any(|w| w.window_id() == h.window_id()));
        (open, o.geometry != Some(geometry))
    };
    if open && stale {
        // Position / scale changed since it opened: reopen in the new place.
        if let Some(h) = entity.update(cx, |o, _| o.window.take()) {
            let _ = h.update(cx, |_, window, _| window.remove_window());
        }
    }
    if !open || stale {
        let spec = surface_spec(&cfg, geometry, cx);
        match cx.open_window(spec.window_options(), |window, cx| cx.new(|cx| OsdView::new(window, cx))) {
            Ok(handle) => entity.update(cx, |o, _| {
                o.window = Some(handle);
                o.geometry = Some(geometry);
            }),
            Err(err) => tracing::warn!("osd: {err:#}"),
        }
    }
    // Wake the view once the hold expires so it can fade out.
    let wait = hold(&cfg) + FADE_WAKE_SLACK;
    entity.update(cx, |o, cx| {
        o.fade_wake = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |o, cx| {
                o.fade_wake = None;
                cx.notify();
            });
        }));
    });
    true
}

fn surface_spec(cfg: &ShellConfig, g: Geometry, cx: &App) -> LayerSurfaceSpec {
    let s = g.scale;
    let gap = (EDGE_GAP - MARGIN_Y) * s;
    let (ox, oy) = g.offset;
    // Offsets push away from the anchored edge (and nudge centred pills).
    let (anchor, margin) = match g.position {
        OsdPosition::Bottom => (Anchor::BOTTOM, (px(0.0), px(0.0), px(gap + oy), px(0.0))),
        OsdPosition::Top => (Anchor::TOP, (px(gap + oy), px(0.0), px(0.0), px(0.0))),
        OsdPosition::Center => (Anchor::empty(), (px(oy.max(0.0)), px(0.0), px((-oy).max(0.0)), px(0.0))),
        OsdPosition::Left => (Anchor::LEFT, (px(0.0), px(0.0), px(0.0), px(gap + ox))),
        OsdPosition::Right => (Anchor::RIGHT, (px(0.0), px(gap + ox), px(0.0), px(0.0))),
    };
    let _ = cfg;
    LayerSurfaceSpec {
        role: SurfaceRole::Osd,
        layer: Layer::Overlay,
        anchor,
        size: gpui::size(px(g.surface.0), px(g.surface.1)),
        margin,
        // Respect exclusive zones: the pill always clears the bar's band.
        exclusive_zone: Some(px(0.0)),
        keyboard: KeyboardInteractivity::None,
        display: crate::outputs::transient_display(mandara_config::outputs::SurfaceKind::Osd, crate::outputs::focused_monitor, cx),
    }
}

/// Installs the OSD and its automatic triggers.
pub fn init(hub: &Entity<Hub>, cx: &mut App) {
    let entity = cx.new(|_| Osd { event: None, shown_at: None, window: None, geometry: None, listening: None, fade_wake: None });
    cx.set_global(GlobalOsd(entity));
    follow(hub, cx);
    let hub = hub.clone();
    cx.observe(&config(cx), move |_, cx| follow(&hub, cx)).detach();

    if let Some(b) = backlight::primary() {
        remember_backlight(b.level());
    }
    if let Some(rx) = backlight::watch_backlight() {
        cx.spawn(async move |cx| {
            while let Ok(b) = rx.recv().await {
                remember_backlight(b.level());
                cx.update(|cx| {
                    crate::soft_brightness::external_change(b.level(), cx);
                    let shown = crate::soft_brightness::level(cx).unwrap_or(b.level());
                    show(brightness_event(shown, cx), cx);
                    crate::alerts::play_sound(mandara_services::sounds::SoundEvent::BrightnessChange, cx);
                    // The quick settings slider follows the brightness keys.
                    cx.refresh_windows();
                });
            }
        })
        .detach();
    }
}

/// Starts or stops the automatic triggers to match the plugin,
/// `general.osd` and the keyboard-light switches.
fn follow(hub: &Entity<Hub>, cx: &mut App) {
    let Some(entity) = osd(cx) else { return };
    let (on, leds) = {
        let c = config(cx).read(cx).get();
        (active(c), wants_leds(c))
    };
    if !on {
        stop(cx);
        return;
    }
    if entity.read(cx).listening.is_none() {
        let hub = watch_hub(hub, cx);
        entity.update(cx, |o, _| o.listening = Some(Listening { _hub: hub, leds_wanted: false, _leds: None }));
    }
    if entity.read(cx).listening.as_ref().is_some_and(|l| l.leds_wanted) != leds {
        let task = if leds { watch_leds(cx) } else { None };
        entity.update(cx, |o, _| {
            if let Some(l) = &mut o.listening {
                l.leds_wanted = leds;
                l._leds = task;
            }
        });
    }
}

/// Lets go of everything pills need: the triggers, the pending fade, the
/// last event and an open pill.
pub(crate) fn stop(cx: &mut App) {
    let Some(entity) = osd(cx) else { return };
    let window = entity.update(cx, |o, _| {
        o.listening = None;
        o.fade_wake = None;
        o.event = None;
        o.shown_at = None;
        o.geometry = None;
        o.window.take()
    });
    if let Some(h) = window {
        let _ = h.update(cx, |_, window, _| window.remove_window());
    }
}

/// Starts the triggers again after [`stop`] when the plugin is on (a
/// restart from Studio).
pub(crate) fn resume(cx: &mut App) {
    let Some(hub) = crate::hub::try_hub(cx) else { return };
    follow(&hub, cx);
}

/// Audio and keyboard layout, from the hub. The present state is the
/// baseline, so switching pills on shows none for what changed before.
fn watch_hub(hub: &Entity<Hub>, cx: &mut App) -> gpui::Subscription {
    let (mut last_audio, mut last_layout) = {
        let h = hub.read(cx);
        (h.audio.clone(), h.keyboard_layout.clone())
    };
    cx.observe(hub, move |hub, cx| {
        let h = hub.read(cx);
        let audio = (h.audio != last_audio).then(|| std::mem::replace(&mut last_audio, h.audio.clone()));
        let layout = (h.keyboard_layout != last_layout).then(|| std::mem::replace(&mut last_layout, h.keyboard_layout.clone()));
        if let Some(prev) = audio
            && let Some(event) = audio_change(&prev, &last_audio, &config(cx).read(cx).get().audio)
        {
            show(event, cx);
        }
        if let Some(prev) = layout
            && !prev.is_empty()
            && !last_layout.is_empty()
        {
            show(OsdEvent::layout(&last_layout), cx);
        }
    })
}

/// Pills for the lock keys and the keyboard backlight.
fn watch_leds(cx: &mut App) -> Option<gpui::Task<()>> {
    use mandara_services::leds::LedChange;
    let rx = mandara_services::leds::watch()?;
    Some(cx.spawn(async move |cx| {
        while let Ok(change) = rx.recv().await {
            let event = match change {
                LedChange::CapsLock(on) => OsdEvent::caps(on),
                LedChange::NumLock(on) => OsdEvent::num_lock(on),
                LedChange::ScrollLock(on) => OsdEvent::scroll_lock(on),
                LedChange::KeyboardBacklight(level) => OsdEvent::keyboard_backlight(level),
            };
            cx.update(|cx| show(event, cx));
        }
    }))
}

/// What changed between two audio samples, if worth an OSD. A different
/// default output is an output-device OSD, never a volume one.
/// The device popup shows the name given in Studio → Audio, and tells
/// devices apart by their server key (two devices may share a description).
fn audio_change(prev: &AudioState, next: &AudioState, labels: &mandara_config::alerts::AudioConfig) -> Option<OsdEvent> {
    if !prev.available || !next.available {
        return None;
    }
    // Global mute also mutes the default output: one OSD for the switch.
    if prev.all_muted != next.all_muted {
        return Some(OsdEvent::mute_all(next.all_muted));
    }
    let key = |c: &mandara_services::audio::Channel| if c.device.is_empty() { c.name.clone() } else { c.device.clone() };
    let out_same_device = key(&prev.output) == key(&next.output);
    if !out_same_device && !key(&next.output).is_empty() && !key(&prev.output).is_empty() {
        return Some(OsdEvent::output_device(labels.device_label(&next.output.device, &next.output.name)));
    }
    if out_same_device && ((prev.output.volume - next.output.volume).abs() > VOLUME_EPSILON || prev.output.muted != next.output.muted) {
        return Some(OsdEvent::volume(next));
    }
    if prev.input.name == next.input.name && prev.input.muted != next.input.muted {
        return Some(OsdEvent::mic(next));
    }
    None
}

pub struct OsdView {
    presence: SpringValue<f32>,
    level: SpringValue<f32>,
    clock: FrameClock,
    mask: InputMaskRegistry,
    last_kind: Option<OsdKind>,
    /// The wave shore's phase, advanced only while the OSD is visible
    /// (the surface is destroyed when hidden, so nothing animates idle).
    wave_phase: f32,
}

impl OsdView {
    fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        if let Some(o) = osd(cx) {
            cx.observe(&o, |_, _, cx| cx.notify()).detach();
        }
        cx.observe(&mandara_core::theme_entity(cx), |_, _, cx| cx.notify()).detach();
        Self { presence: SpringValue::new(0.0, mandara_core::spring::spatial_default()), level: SpringValue::new(0.0, mandara_core::spring::spatial_fast()), clock: FrameClock::new(), mask: InputMaskRegistry::new(), last_kind: None, wave_phase: 0.0 }
    }
}

fn settled(window: &Window, g: Geometry) -> bool {
    let vp = window.viewport_size();
    (f32::from(vp.width) - g.surface.0).abs() < SIZE_TOLERANCE_PX && (f32::from(vp.height) - g.surface.1).abs() < SIZE_TOLERANCE_PX
}

impl Render for OsdView {
    /// Paint an active OSD using its own motion speed while leaving input transparent.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Clicks always pass through: the input region stays empty.
        let commit = self.mask.commit();
        let Some(entity) = osd(cx) else { return div().into_any_element() };
        let (event, shown_at, geometry) = {
            let o = entity.read(cx);
            (o.event.clone(), o.shown_at, o.geometry)
        };
        let Some(g) = geometry else { return div().size_full().child(commit).into_any_element() };
        if !settled(window, g) {
            window.request_animation_frame();
            return div().size_full().child(commit).into_any_element();
        }
        let Some(event) = event else { return div().size_full().child(commit).into_any_element() };
        let cfg = config(cx).read(cx).snapshot();
        let _motion = mandara_core::spring::MotionScope::new(mandara_config::motion::surface_speed(cfg.motion.surfaces.osd));
        let visible = shown_at.is_some_and(|t| t.elapsed() < hold(&cfg)) && active(&cfg);
        let reduce = mandara_core::spring::motion_profile().reduce;
        self.presence.set_instant(reduce);
        self.level.set_instant(reduce);
        self.presence.set_target(if visible { 1.0 } else { 0.0 });
        // A different kind starts its bar from its own value, not a slide
        // from the previous kind's.
        let target = event.level.unwrap_or(0.0).clamp(0.0, MAX_LEVEL);
        if self.last_kind != Some(event.kind) {
            self.last_kind = Some(event.kind);
            self.level.snap_to(target);
        } else {
            self.level.set_target(target);
        }
        let dt = self.clock.tick(Instant::now());
        let a = self.presence.step(dt);
        let b = self.level.step(dt);
        if reduce {
            self.wave_phase = 0.0;
        } else if visible {
            self.wave_phase += dt * WAVE_PHASE_SPEED;
        }
        if !visible && self.presence.value() <= CLOSE_PRESENCE && !a {
            entity.update(cx, |o, _| {
                o.window = None;
                o.geometry = None;
            });
            window.remove_window();
            return div().into_any_element();
        }
        if a || b || (visible && !reduce) {
            window.request_animation_frame();
        } else {
            self.clock.idle();
        }
        let palette = mandara_core::frame_palette(window, cx);
        let p = self.presence.value();
        // Travel toward the nearest edge while entering / leaving.
        let travel = (1.0 - p.clamp(0.0, PRESENCE_OVERSHOOT_MAX)) * ENTER_TRAVEL_PX * g.scale;
        let (dx, dy) = match g.position {
            OsdPosition::Bottom => (0.0, travel),
            OsdPosition::Top => (0.0, -travel),
            OsdPosition::Center => (0.0, travel * CENTER_TRAVEL_FACTOR),
            OsdPosition::Left => (-travel, 0.0),
            OsdPosition::Right => (travel, 0.0),
        };
        // A choreography's entrance comes from its own direction instead
        // (within the surface's margin: the overshoot is bounded).
        let choreo = mandara_core::choreo::choreography();
        let (dx, dy) = if choreo.entrance == mandara_core::choreo::Entrance::Anchor {
            (dx, dy)
        } else {
            choreo.entrance_offset(p, (0.0, 0.0), crate::bidi::rtl(), ENTER_TRAVEL_PX * g.scale)
        };
        let vertical = g.position.is_vertical() && event.body() == Body::Level;
        let s = g.scale;
        let (pw, ph) = if vertical { (VPILL_W * s, VPILL_H * s) } else { (PILL_W * s, PILL_H * s) };
        // Centre the pill in the surface (left / right pills hug their edge).
        let left = match g.position {
            OsdPosition::Left => MARGIN_X * s,
            OsdPosition::Right => g.surface.0 - MARGIN_X * s - pw,
            _ => (g.surface.0 - pw) / 2.0,
        };
        let top = (g.surface.1 - ph) / 2.0;
        let f = fonts(cx);
        let look = Look { scale: s, opacity: cfg.osd.opacity.clamp(0.0, 1.0), show_value: cfg.osd.show_value, rim: cfg.theme.adjustments.rim_intensity, mono: f.mono.clone(), display: f.display.clone() };
        let rtl = crate::bidi::rtl();
        let phase = self.wave_phase;
        let body = if vertical { vertical_pill(&event, self.level.value(), p, &palette, look, phase, rtl).into_any_element() } else { pill(&event, self.level.value(), p, &palette, look, phase, rtl).into_any_element() };
        div()
            .size_full()
            .font_family(f.ui.clone())
            .font_weight(crate::style::body_weight())
            .text_color(palette.on_surface.hsla())
            .child(div().absolute().left(px(left + dx)).top(px(top + dy)).opacity(p.clamp(0.0, 1.0)).child(body))
            .child(commit)
            .into_any_element()
    }
}

/// Look settings shared by both card shapes.
#[derive(Clone)]
struct Look {
    scale: f32,
    opacity: f32,
    show_value: bool,
    rim: f32,
    mono: SharedString,
    display: SharedString,
}

/// Whether this battery event reads as low (not charging, at or below
/// the low threshold): its `muted` flag carries the warning.
fn low_battery(event: &OsdEvent) -> bool {
    event.kind == OsdKind::Battery && event.muted
}

/// Whether a level reads as a warning: boosted past 100 %, or a low battery.
fn level_warn(event: &OsdEvent, level: f32) -> bool {
    level > BOOST_THRESHOLD || low_battery(event)
}

/// The seat's shape per kind (one shape per kind of thing, kept
/// consistent): `(shape, glyph share of the seat, glyph centre offset)`.
/// Brightness is the one seat whose shape morphs with its level
/// (setting sun → sun → sunny), as in the Brightness panel; every other
/// glyph is static — kind lives in the shape, never re-stated by the icon.
fn seat_fit(event: &OsdEvent, level: f32) -> (gpui_m3::ShapeName, f32, f32) {
    use gpui_m3::ShapeName;
    match event.kind {
        OsdKind::Volume => (ShapeName::Cookie9, 0.52, 0.0),
        OsdKind::Mic => (ShapeName::Pill, 0.5, 0.0),
        OsdKind::Brightness => {
            if level < 0.25 {
                (ShapeName::Flower, 0.48, 0.0)
            } else if level < 0.65 {
                (ShapeName::Cookie12, 0.5, 0.0)
            } else {
                (ShapeName::Sunny, 0.5, 0.0)
            }
        }
        OsdKind::Layout | OsdKind::KeyboardBacklight => (ShapeName::Square, 0.58, 0.0),
        OsdKind::CapsLock | OsdKind::NumLock | OsdKind::ScrollLock => (ShapeName::Arch, 0.5, 0.05),
        OsdKind::Media => (ShapeName::Square, 0.55, 0.0),
        OsdKind::PowerProfile => (ShapeName::Pentagon, 0.5, 0.0),
        OsdKind::DoNotDisturb => (ShapeName::Circle, 0.55, 0.0),
        OsdKind::NightLight => (ShapeName::Flower, 0.5, 0.0),
        OsdKind::Privacy => (ShapeName::Diamond, 0.5, 0.0),
        OsdKind::OutputDevice => (ShapeName::Pill, 0.48, 0.0),
        OsdKind::Battery => (ShapeName::Pill, 0.6, 0.0),
        OsdKind::Custom => (ShapeName::Cookie6, 0.5, 0.0),
    }
}

/// The glyph seat: the kind's shape filled with solid primary (the
/// card's one strong tone, and the only fill that stays distinct from
/// the wave's container tint behind it) while the OSD is on, and a
/// quiet high surface when it is off or muted (the state is said in
/// words beside it). A low battery keeps the strong seat: its warning
/// is the figure's.
fn seat(event: &OsdEvent, level: f32, palette: &MandaraPalette, s: f32) -> impl IntoElement {
    let (shape, share, dy) = seat_fit(event, level);
    let quiet = event.muted && !low_battery(event);
    let (fill, ink) = if quiet {
        (palette.surface_container_high, palette.on_surface_variant)
    } else {
        (palette.primary, palette.on_primary)
    };
    let side = SEAT_PX * s;
    let glyph = side * share;
    div()
        .relative()
        .size(px(side))
        .flex_none()
        .child(
            canvas(move |_, _, _| {}, move |b, _, window, _| {
                gpui_m3::Morph::still(shape).paint(b, fill.hsla(), window);
            })
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(side * (0.5 + dy) - glyph / 2.0))
                .flex()
                .justify_center()
                .child(icon(event.icon(), glyph, ink)),
        )
}

/// The wave meter along the card's length: boundary points in local
/// coordinates (the filled region runs from the reading-start edge to
/// the shore). Horizontal fills from the start edge across `w`; vertical
/// rises from the bottom across `h`. The shore is a sine whose amplitude
/// grows with the level and whose phase travels while visible.
fn wave_points(level: f32, vertical: bool, phase: f32, s: f32, rtl: bool, w: f32, h: f32) -> Vec<(f32, f32)> {
    let lv = level.clamp(0.0, 1.0);
    let amp = WAVE_AMP_PX * s * (lv * WAVE_GROWTH_PER_LEVEL).min(1.0);
    let wl = WAVE_WAVELENGTH_PX * s;
    let step = WAVE_STEP_PX * s;
    let tau = std::f32::consts::TAU;
    let mut pts = Vec::new();
    if vertical {
        let by = h * (1.0 - lv);
        pts.push((0.0, h));
        let steps = ((w / step).ceil() as usize).max(1);
        for i in 0..=steps {
            let x = w * i as f32 / steps as f32;
            let y = (by + (x / wl * tau + phase).sin() * amp).clamp(0.0, h);
            pts.push((x, y));
        }
        pts.push((w, h));
    } else {
        let bx = if rtl { w * (1.0 - lv) } else { w * lv };
        let edge = if rtl { w } else { 0.0 };
        pts.push((edge, 0.0));
        let steps = ((h / step).ceil() as usize).max(1);
        for i in 0..=steps {
            let y = h * i as f32 / steps as f32;
            let x = (bx + (y / wl * tau + phase).sin() * amp).clamp(0.0, w);
            pts.push((x, y));
        }
        pts.push((edge, h));
    }
    pts
}

/// The wave's fill: the primary container, warming toward amber past
/// 100 % by overage (capped), dim grey while muted. A low battery keeps
/// the calm primary — its warning is the figure's and the eyebrow's.
fn wave_color(event: &OsdEvent, level: f32, palette: &MandaraPalette) -> Color {
    if level > BOOST_THRESHOLD {
        let over = ((level - 1.0) / (MAX_LEVEL - 1.0)).clamp(0.0, 1.0) * BOOST_WAVE_MIX_MAX;
        palette.primary_container.mix(palette.warning_amber, over)
    } else if event.muted && !low_battery(event) {
        palette.on_surface_variant.with_alpha(WAVE_MUTED_ALPHA)
    } else {
        palette.primary_container
    }
}

/// The wave-filled region behind the card's content, clipped to the
/// card's rounded shape by the caller.
fn wave_fill(event: &OsdEvent, level: f32, phase: f32, s: f32, rtl: bool, vertical: bool, palette: &MandaraPalette) -> impl IntoElement {
    let fill = wave_color(event, level, palette);
    canvas(move |_, _, _| {}, move |bounds, _, window, _| {
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        let pts = wave_points(level, vertical, phase, s, rtl, w, h);
        if pts.len() < 2 {
            return;
        }
        let mut builder = PathBuilder::fill();
        builder.move_to(point(bounds.origin.x + px(pts[0].0), bounds.origin.y + px(pts[0].1)));
        for &(x, y) in &pts[1..] {
            builder.line_to(point(bounds.origin.x + px(x), bounds.origin.y + px(y)));
        }
        builder.close();
        if let Ok(path) = builder.build() {
            window.paint_path(path, fill.hsla());
        }
    })
    .absolute()
    .inset_0()
}

/// The hero numeral in the display face: a figure and its percent as one
/// run at one size, so the percent matches the digits and shares their
/// baseline; a word value ("Muted") takes the same seat at a smaller
/// share. `min_w` holds the figure's column so stepping never shifts
/// what precedes it.
fn numeral(value: &str, ink: Color, look: &Look, s: f32, main_px: f32, min_w: Option<f32>) -> Div {
    let main = if value.ends_with('%') && value.len() > 1 {
        div().child(
            div()
                .font_family(look.display.clone())
                .font_weight(FontWeight::BLACK)
                .font_features(tabular_nums())
                .line_height(gpui::relative(NUMERAL_LEADING))
                .text_size(px(main_px * s))
                .text_color(ink.hsla())
                .child(value.to_string()),
        )
    } else {
        div().child(
            div()
                .font_family(look.display.clone())
                .font_weight(FontWeight::BLACK)
                .line_height(gpui::relative(NUMERAL_LEADING))
                .text_size(px(main_px * NUMERAL_WORD_SHARE * s))
                .text_color(ink.hsla())
                .child(value.to_string()),
        )
    };
    let mut wrap = div().flex_none().flex().row();
    if let Some(w) = min_w {
        wrap = wrap.min_w(px(w * s)).justify_end();
    }
    wrap.child(main)
}

/// The card's fill: the low tonal surface at the person's opacity.
fn pill_fill(palette: &MandaraPalette, opacity: f32) -> Color {
    palette.surface_container_low.with_alpha(opacity.clamp(0.0, 1.0))
}

/// The wave's phase in a still preview: a frame of the travelling wave, since
/// Studio never animates (no timers, no frame loop).
const PREVIEW_WAVE_PHASE: f32 = 1.4;

/// The OSD card as the shell draws it, for Studio's preview: `event` at
/// `level`, fully present, at a still phase of the wave. The card is the
/// configured scale, reduced when it would not fit `max_width`.
pub fn preview(cfg: &ShellConfig, event: &OsdEvent, level: f32, max_width: f32, p: &MandaraPalette, cx: &App) -> gpui::AnyElement {
    let scale = cfg.osd.scale.max(0.0).min((max_width / PILL_W).max(0.0));
    let f = fonts(cx);
    let look = Look {
        scale,
        opacity: cfg.osd.opacity.clamp(0.0, 1.0),
        show_value: cfg.osd.show_value,
        rim: cfg.theme.adjustments.rim_intensity,
        mono: f.mono.clone(),
        display: f.display.clone(),
    };
    pill(event, level, 1.0, p, look, PREVIEW_WAVE_PHASE, crate::bidi::rtl()).into_any_element()
}

fn pill(event: &OsdEvent, level: f32, presence: f32, palette: &MandaraPalette, look: Look, phase: f32, rtl: bool) -> impl IntoElement {
    let s = look.scale;
    let sz = |v: f32| px(v * s);
    let body = match event.body() {
        Body::Label => label_body(event, palette, s),
        Body::Toggle => toggle_body(event, palette, &look, s),
        Body::Level => level_body(event, level, palette, &look, s),
    };
    let fill_level = event.body() == Body::Level;
    let fill = pill_fill(palette, look.opacity);
    let mut card = div()
        .w(sz(PILL_W))
        .h(sz(PILL_H))
        .rounded(px(crate::style::radius(CARD_RADIUS_PX) * s))
        .bg(fill.hsla())
        .border(px(crate::plugins::panel_fx::edge_px()))
        .border_color(surface_edge(palette, look.rim).hsla())
        .shadow(elevation(palette, presence.clamp(0.0, 1.0)))
        .pad_start(sz(PILL_PAD_START_PX))
        .pad_end(sz(PILL_PAD_END_PX))
        .row()
        .items_center()
        .gap(sz(SEAT_GAP_PX))
        .clip_rounded();
    if fill_level {
        card = card.child(wave_fill(event, level, phase, s, rtl, false, palette));
    }
    card.child(seat(event, level, palette, s)).child(body)
}

/// A title and its detail: the detail is the hero, except for now playing,
/// where the track leads and the artist follows.
fn label_body(event: &OsdEvent, palette: &MandaraPalette, s: f32) -> Div {
    let (overline, hero) = match event.kind {
        OsdKind::Media => (event.label.clone(), event.title()),
        // A custom OSD's title is its message: show it whole, without an
        // "Unknown" detail, when the script gave no text.
        OsdKind::Custom if event.label.is_empty() => (String::new(), event.title()),
        _ => (event.title(), if event.label.is_empty() { t("Unknown").to_string() } else { event.label.clone() }),
    };
    // A custom OSD switched off says so in words, not only through its
    // dimmed seat: a small icon-and-word tag beside the text.
    let off = event.kind == OsdKind::Custom && event.muted;
    div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(TITLE_GAP_PX * s))
        .text_start()
        .when(!overline.is_empty(), |el| {
            el.child(
                div()
                    .line_height(gpui::relative(COMPACT_LEADING))
                    .text_size(px(text::LABEL * s))
                    .text_color(palette.on_surface_variant.hsla())
                    .truncate()
                    .child(overline),
            )
        })
        .child(
            div()
                .row()
                .items_center()
                .gap(px(BODY_GAP_PX * s))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .line_height(gpui::relative(COMPACT_LEADING))
                        .text_size(px(text::TITLE * s))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .truncate()
                        .child(hero),
                )
                .when(off, |el| {
                    el.child(
                        div()
                            .flex_none()
                            .row()
                            .items_center()
                            .gap(px(BADGE_GAP_PX * s))
                            .text_size(px(text::LABEL * s))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.on_surface_variant.hsla())
                            .child(icon("minus", BADGE_ICON_PX * s, palette.on_surface_variant))
                            .child(t("Off")),
                    )
                }),
        )
}

/// A title, an optional detail and the state as an icon-and-word pill.
fn toggle_body(event: &OsdEvent, palette: &MandaraPalette, look: &Look, s: f32) -> Div {
    div()
        .flex_1()
        .min_w(px(0.0))
        .row()
        .items_center()
        .justify_between()
        .gap(px(BODY_GAP_PX * s))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(TITLE_GAP_PX * s))
                .text_start()
                .child(
                    div()
                        .font_family(look.mono.clone())
                        .line_height(gpui::relative(COMPACT_LEADING))
                        .text_size(px(text::LABEL * s))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface.hsla())
                        .truncate()
                        .child(event.title().to_uppercase()),
                )
                .when(!event.label.is_empty(), |el| {
                    // The night light's temperature is a number with a unit:
                    // keep it left to right inside a right-to-left card.
                    let supporting = if event.kind == OsdKind::NightLight { ltr_isolate(&event.label) } else { event.label.clone() };
                    el.child(
                        div()
                            .line_height(gpui::relative(COMPACT_LEADING))
                            .text_size(px(text::LABEL * s))
                            .text_color(palette.on_surface_variant.hsla())
                            .truncate()
                            .child(supporting),
                    )
                }),
        )
        .child(state_badge(event.value(), !event.muted, palette, s))
}

/// The kind as a mono eyebrow, the hero numeral at the right; the wave
/// behind the card is the meter. A low battery's eyebrow carries the
/// warning word in amber (no pill wedged into the line); a muted level
/// without the numeric readout keeps its small word pill.
fn level_body(event: &OsdEvent, level: f32, palette: &MandaraPalette, look: &Look, s: f32) -> Div {
    let warn = level_warn(event, level);
    let low = low_battery(event);
    let eyebrow = if low { format!("{} · {}", t("Battery"), t("Low")) } else { event.title() };
    let eyebrow_ink = if low { readable(palette.warning_amber, palette) } else { palette.on_surface_variant };
    let ink = if warn && !event.muted { readable(palette.warning_amber, palette) } else { palette.on_surface };
    let value = event.value();
    let state = if event.muted && !low && !look.show_value {
        Some(state_word(value.clone(), palette.surface_container_high, palette.on_surface_variant, s))
    } else {
        None
    };
    div()
        .flex_1()
        .min_w(px(0.0))
        .row()
        .items_center()
        .justify_between()
        .gap(px(BODY_GAP_PX * s))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .row()
                .items_center()
                .gap(px(BODY_GAP_PX * s))
                .child(
                    div()
                        .font_family(look.mono.clone())
                        .text_size(px(text::LABEL * s))
                        .font_weight(FontWeight::BOLD)
                        .text_color(eyebrow_ink.hsla())
                        .text_start()
                        .truncate()
                        .child(ltr_isolate(&eyebrow.to_uppercase())),
                )
                .when_some(state, |el, chip| el.child(chip)),
        )
        .when(look.show_value, |el| el.child(numeral(&value, ink, look, s, NUMERAL_PX, Some(NUMERAL_MIN_W_PX))))
}

/// Left / right: the seat on top, the wave rising from the bottom to
/// the level along the card's height, the figure at the foot.
fn vertical_pill(event: &OsdEvent, level: f32, presence: f32, palette: &MandaraPalette, look: Look, phase: f32, rtl: bool) -> impl IntoElement {
    let s = look.scale;
    let warn = level_warn(event, level);
    let fill = pill_fill(palette, look.opacity);
    let ink = if warn && !event.muted { readable(palette.warning_amber, palette) } else { palette.on_surface };
    let mut card = div()
        .w(px(VPILL_W * s))
        .h(px(VPILL_H * s))
        .rounded(px(crate::style::radius(CARD_RADIUS_PX) * s))
        .bg(fill.hsla())
        .border(px(crate::plugins::panel_fx::edge_px()))
        .border_color(surface_edge(palette, look.rim).hsla())
        .shadow(elevation(palette, presence.clamp(0.0, 1.0)))
        .py(px(VPILL_PAD_PX * s))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(VPILL_GAP_PX * s))
        .clip_rounded();
    card = card.child(wave_fill(event, level, phase, s, rtl, true, palette));
    card = card.child(seat(event, level, palette, s));
    card = card.child(div().flex_1().min_h(px(0.0)));
    if look.show_value {
        card = card.child(numeral(&event.value(), ink, &look, s, VNUMERAL_PX, None));
    }
    card
}

/// The on / off state as an icon and a word in a tonal pill (never colour
/// alone).
fn state_badge(label: String, on: bool, palette: &MandaraPalette, s: f32) -> impl IntoElement {
    let ink = if on { palette.on_surface } else { palette.on_surface_variant };
    div()
        .h(px(BADGE_H_PX * s))
        .px(px(BADGE_PAD_PX * s))
        .flex_none()
        .rounded_full()
        .bg(palette.surface_container_high.hsla())
        .row()
        .items_center()
        .gap(px(BADGE_GAP_PX * s))
        .text_size(px((text::LABEL + BADGE_TEXT_BUMP_PX) * s))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.hsla())
        .child(icon(if on { "check" } else { "minus" }, BADGE_ICON_PX * s, ink))
        .child(label)
}

/// A small word pill for a state the meter can't say on its own.
fn state_word(label: String, fill: Color, ink: Color, s: f32) -> Div {
    div()
        .h(px(BADGE_H_PX * s))
        .px(px(BADGE_PAD_PX * s))
        .flex_none()
        .rounded_full()
        .bg(fill.hsla())
        .flex()
        .items_center()
        .text_size(px((text::LABEL + BADGE_TEXT_BUMP_PX) * s))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.hsla())
        .child(label)
}

/// A brightness pill that says when part of the dimming is software-based.
fn brightness_event(level: f32, cx: &App) -> OsdEvent {
    let payload = OsdPayload::level(level);
    let payload = if crate::soft_brightness::software(cx) {
        payload.with_title(format!("{} · {}", t("Brightness"), t("Software dimming")))
    } else {
        payload
    };
    OsdEvent::new(OsdKind::Brightness, payload)
}

fn event_for(kind: OsdKind, cx: &App) -> Result<OsdEvent, String> {
    let hub = crate::hub::hub(cx);
    let h = hub.read(cx);
    let leds = || mandara_services::leds::current();
    Ok(match kind {
        OsdKind::Volume if h.audio.available => OsdEvent::volume(&h.audio),
        OsdKind::Mic if h.audio.available => OsdEvent::mic(&h.audio),
        OsdKind::OutputDevice if h.audio.available => OsdEvent::output_device(&h.audio.output.name),
        OsdKind::Volume | OsdKind::Mic | OsdKind::OutputDevice => return Err(t("No audio server").into()),
        OsdKind::Brightness => {
            let level = crate::soft_brightness::level(cx)
                .or_else(|| backlight::primary().map(|b| b.level()))
                .or_else(|| crate::plugins::displays::ddc_level(cx))
                .ok_or_else(|| t("This machine has no backlight").to_string())?;
            brightness_event(level, cx)
        }
        OsdKind::Layout => OsdEvent::layout(if h.keyboard_layout.is_empty() { t("Unknown") } else { &h.keyboard_layout }),
        OsdKind::CapsLock => OsdEvent::caps(leds().caps),
        OsdKind::NumLock => OsdEvent::num_lock(leds().num),
        OsdKind::ScrollLock => OsdEvent::scroll_lock(leds().scroll),
        OsdKind::KeyboardBacklight => OsdEvent::keyboard_backlight(leds().kbd_backlight.ok_or_else(|| t("This keyboard has no backlight"))?),
        OsdKind::Media => match &h.media {
            Some(m) => OsdEvent::media(&m.title, &m.artist),
            None => return Err(t("Nothing is playing").into()),
        },
        OsdKind::DoNotDisturb => OsdEvent::dnd(h.notifications.quiet()),
        OsdKind::Privacy => {
            let st = crate::alerts::privacy_state(cx);
            OsdEvent::privacy("shield", t("Privacy").to_string(), st.any(), &crate::alerts::privacy_summary(&st))
        }
        OsdKind::NightLight => {
            let on = crate::night_light::active(cx);
            OsdEvent::night_light(on, on.then(|| crate::state::config(cx).read(cx).get().night_light.night_temperature))
        }
        OsdKind::PowerProfile | OsdKind::Battery | OsdKind::Custom => return Err(tf("Use `osd show {kind} …` for this one", &[("kind", &kind.id())])),
    })
}

/// The primary backlight's level (`0..=1`, as `f32` bits) as last read or
/// set; `u32::MAX` while unknown or on a machine without one.
static BACKLIGHT_LEVEL: AtomicU32 = AtomicU32::new(u32::MAX);

fn remember_backlight(level: f32) {
    BACKLIGHT_LEVEL.store(level.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

/// Records a backlight level written elsewhere (the brightness panel), so the
/// brightness keys, the OSD and every slider read the level the hardware has.
pub fn note_backlight(level: f32) {
    remember_backlight(level);
}

/// The screen brightness (`0..=1`) for sliders: the laptop backlight, else
/// the external monitors' DDC/CI level. `None` when neither can be changed.
pub fn brightness_level(cx: &App) -> Option<f32> {
    crate::soft_brightness::level(cx).or_else(|| match BACKLIGHT_LEVEL.load(Ordering::Relaxed) {
        u32::MAX => crate::plugins::displays::ddc_level(cx),
        bits => Some(f32::from_bits(bits)),
    })
}

/// Sets the brightness from a slider (`0..=1`); the slider sends its next
/// value once logind has applied this one ([`crate::slider_model`]).
pub fn set_brightness(level: f32, cx: &mut App) -> crate::slider_model::Write {
    match set_level(level, cx) {
        Ok(Output::Pending(rx)) => Some(rx),
        Ok(Output::Value(_)) => None,
        Err(e) => {
            tracing::warn!("brightness: {e}");
            None
        }
    }
}

/// Sets the primary backlight to `level` (`0..=1`) via logind and shows the
/// OSD right away.
fn set_level(level: f32, cx: &mut App) -> Result<Output, String> {
    // One slider: the requested level is remembered separately from hardware.
    // Hardware ramps continuously from the floor to the software ceiling and
    // follows the request above it, so it never jumps when the overlay ends.
    let requested = level.clamp(0.0, 1.0);
    let floor = crate::plugins::displays::min_level(cx);
    let soft = crate::soft_brightness::enabled(cx);
    crate::soft_brightness::set_requested(requested);
    let hardware = if soft {
        crate::soft_brightness::hardware_for_request(requested, cx)
    } else {
        requested.clamp(floor, 1.0)
    };
    // Floor from Studio → Displays; external monitors follow over DDC/CI
    // when asked to (and always on desktops without a backlight).
    let primary = backlight::primary();
    let external = crate::plugins::displays::sync_external(hardware, primary.is_some(), cx);
    cx.refresh_windows();
    let shown = if soft { requested } else { hardware };
    let Some(b) = primary else {
        show(brightness_event(shown, cx), cx);
        return match external {
            // Monitors driven over DDC/CI alone: the write finishes when the
            // monitors answer, so a slider or the bar chip sends its next
            // value only then instead of flooding the display queue.
            Some(pending @ Output::Pending(_)) if !soft => Ok(pending),
            // With software dimming the overlay already took the level, so
            // the request succeeds either way, but still only once the
            // monitors have answered.
            Some(Output::Pending(ddc)) => {
                let (tx, rx) = async_channel::bounded(1);
                let reply = json!({ "brightness": hardware }).to_string();
                cx.background_spawn(async move {
                    let _ = ddc.recv().await;
                    let _ = tx.send(Ok(reply)).await;
                })
                .detach();
                Ok(Output::Pending(rx))
            }
            Some(_) => Ok(Output::Value(json!({ "brightness": hardware }))),
            None if soft => Ok(Output::Value(json!({ "brightness": hardware }))),
            None => Err(t("This machine has no backlight").to_string()),
        };
    };
    let raw = b.raw_for(hardware);
    let written = raw as f32 / b.max.max(1) as f32;
    crate::soft_brightness::note_own_write(written);
    remember_backlight(written);
    crate::brightness_memory::note_builtin(written);
    show(brightness_event(shown, cx), cx);
    let backlight = backlight::set_brightness(&b.name, raw);
    Ok(Output::Pending(match external {
        // Monitors following the backlight over DDC/CI: the write finishes
        // only once both have answered, so quick steps can't outrun the
        // slower monitors and fill the display queue.
        Some(Output::Pending(ddc)) => {
            let (tx, rx) = async_channel::bounded(1);
            cx.background_spawn(async move {
                // A backlight service gone closes the reply, as it would alone.
                if let Some(reply) = first_after_both(backlight, ddc).await {
                    let _ = tx.send(reply).await;
                }
            })
            .detach();
            rx
        }
        _ => backlight,
    }))
}

/// The first reply once both have come (or their senders are gone): the
/// backlight's answer, held until the DDC/CI monitors have answered too.
async fn first_after_both<T>(first: async_channel::Receiver<T>, then: async_channel::Receiver<T>) -> Option<T> {
    let reply = first.recv().await.ok();
    let _ = then.recv().await;
    reply
}

/// Whether `kind` is read from the keyboard's lights.
fn from_leds(kind: OsdKind) -> bool {
    matches!(kind, OsdKind::CapsLock | OsdKind::NumLock | OsdKind::ScrollLock | OsdKind::KeyboardBacklight)
}

/// `osd <what>`: shows `kind` as it is now and says what that is. The
/// keyboard's lights are read only while their pills are on; without them
/// the answer has no value.
fn show_live(kind: OsdKind, cx: &mut App) -> Result<serde_json::Value, String> {
    let on = {
        let cfg = config(cx).read(cx).get();
        active(cfg) && kind.enabled_in(cfg)
    };
    if from_leds(kind) && !on {
        return Ok(json!({ "shown": false, "value": null, "muted": null, "label": null, "enabled": enabled(cx) }));
    }
    let event = event_for(kind, cx)?;
    let shown = show(event.clone(), cx);
    Ok(json!({ "shown": shown, "value": event.level, "muted": event.muted, "label": event.label, "enabled": enabled(cx) }))
}

/// Kinds `osd <what>` reads live.
const LIVE_KINDS: &[&str] = &["volume", "mic", "brightness", "layout", "capslock", "numlock", "scrolllock", "kbd-backlight", "media", "dnd", "privacy", "output-device"];

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("On-screen displays"), tk("A brief pill for volume, brightness, keyboard layout, lock keys and more"), None), |_, _, _| PluginInstance::empty());
    r.command(
        ID,
        CommandSpec::new("osd", tk("Show an on-screen display with the current value"), |a, cx| {
            let what = a.str(0)?;
            let kind = OsdKind::parse(what).ok_or_else(|| tf("Unknown OSD \"{name}\"", &[("name", &what)]))?;
            show_live(kind, cx)
        })
        .arg(ArgSpec::required("what", ArgKind::Enum, tk("which display")).choices(LIVE_KINDS))
        .example("osd volume")
        .works_when_off(),
    );
    r.command(
        ID,
        CommandSpec::new("osd show", tk("Show a custom on-screen display (scripts, plugins)"), |a, cx| {
            let title = a.str(0)?.to_string();
            let mut payload = OsdPayload::default().with_title(title);
            // Remaining words: `--icon <name>`, `--level <0-100>`, `--on`, `--off`, text.
            let mut words: Vec<String> = Vec::new();
            let mut i = 1;
            while let Some(w) = a.get(i) {
                match w {
                    "--icon" => {
                        payload.icon = a.get(i + 1).map(str::to_string);
                        i += 1;
                    }
                    "--level" => {
                        let v = a.get(i + 1).and_then(|v| v.parse::<f32>().ok()).ok_or_else(|| t("--level takes a number from 0 to 100").to_string())?;
                        payload.level = Some((v / PERCENT).clamp(0.0, MAX_LEVEL));
                        i += 1;
                    }
                    "--off" => payload.off = true,
                    "--on" => payload.off = false,
                    other => words.push(other.to_string()),
                }
                i += 1;
            }
            payload.label = words.join(" ");
            let shown = show(OsdEvent::new(OsdKind::Custom, payload), cx);
            Ok(json!({ "shown": shown }))
        })
        .arg(ArgSpec::required("title", ArgKind::String, tk("title")))
        .arg(ArgSpec::optional("text", ArgKind::String, tk("text, plus --icon <name> --level <0-100> --on / --off")))
        .example("osd show Backup --icon check done")
        .works_when_off(),
    );
    r.command(
        ID,
        CommandSpec::new("osd kinds", tk("Every on-screen display kind and whether it is on"), |_, cx| {
            let cfg = config(cx).read(cx).snapshot();
            Ok(json!(OsdKind::ALL.iter().map(|k| json!({ "kind": k.id(), "enabled": active(&cfg) && k.enabled_in(&cfg) })).collect::<Vec<_>>()))
        })
        .works_when_off(),
    );
    r.command(
        CORE,
        CommandSpec::new("brightness status", tk("Backlight devices and levels"), |_, cx| {
            let devices = backlight::devices();
            let primary = backlight::primary().map(|b| b.name);
            Ok(json!({ "primary": primary, "devices": devices, "soft_brightness": crate::soft_brightness::status(cx) }))
        }),
    );
    for (path, summary, sign) in [("brightness up", tk("Raise the screen brightness (percent step, default 5)"), 1.0_f32), ("brightness down", tk("Lower the screen brightness (percent step, default 5)"), -1.0)] {
        r.command(
            CORE,
            CommandSpec::new_output(path, summary, move |a, cx| {
                let step = a.get(0).map(|s| s.parse::<f32>().map_err(|_| t("Step must be a number").to_string())).transpose()?.unwrap_or(DEFAULT_STEP_PERCENT);
                let current = crate::soft_brightness::level(cx)
                    .or_else(|| backlight::primary().map(|b| b.level()))
                    .or_else(|| crate::plugins::displays::ddc_level(cx))
                    .ok_or_else(|| t("This machine has no backlight").to_string())?;
                set_level(current + sign * step / PERCENT, cx)
            })
            .arg(ArgSpec::optional("step", ArgKind::Number, tk("percent"))),
        );
    }
    r.command(
        CORE,
        CommandSpec::new_output("brightness set", tk("Set the screen brightness in percent"), |a, cx| set_level(a.number(0)? as f32 / PERCENT, cx))
            .arg(ArgSpec::required("percent", ArgKind::Number, "1-100"))
            .example("brightness set 60"),
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_backlight_write_with_ddc_monitors_ends_when_both_answer() {
        use std::time::Duration;
        let (backlight_tx, backlight) = async_channel::bounded(1);
        let (ddc_tx, ddc) = async_channel::bounded::<u8>(1);
        let (done_tx, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = done_tx.send(mandara_services::runtime::block_on(super::first_after_both(backlight, ddc)));
        });
        backlight_tx.try_send(1).unwrap();
        assert!(done.recv_timeout(Duration::from_millis(100)).is_err(), "the backlight alone doesn't end the write");
        ddc_tx.try_send(2).unwrap();
        assert_eq!(done.recv_timeout(Duration::from_secs(5)).unwrap(), Some(1), "the backlight's answer, once DDC answered too");
        // A DDC job whose reply is gone still ends it (a rejection answers like any reply).
        let (backlight_tx, backlight) = async_channel::bounded(1);
        let (ddc_tx, ddc) = async_channel::bounded::<u8>(1);
        backlight_tx.try_send(1).unwrap();
        drop(ddc_tx);
        assert_eq!(mandara_services::runtime::block_on(super::first_after_both(backlight, ddc)), Some(1));
    }

    use super::*;
    use mandara_services::audio::Channel;

    fn audio(volume: f32, muted: bool, mic_muted: bool) -> AudioState {
        AudioState {
            available: true,
            output: Channel { volume, muted, name: "sink".into(), ..Default::default() },
            input: Channel { volume: 0.8, muted: mic_muted, name: "source".into(), ..Default::default() },
            ..Default::default()
        }
    }

    #[test]
    fn detects_volume_mute_and_device_changes() {
        let cfg = mandara_config::alerts::AudioConfig::default();
        let audio_change_d = |a: &AudioState, b: &AudioState| audio_change(a, b, &cfg);
        let a = audio(0.5, false, false);
        assert!(audio_change(&a, &a, &cfg).is_none());
        assert_eq!(audio_change_d(&a, &audio(0.55, false, false)).map(|e| e.kind), Some(OsdKind::Volume));
        assert_eq!(audio_change_d(&a, &audio(0.5, true, false)).map(|e| e.kind), Some(OsdKind::Volume));
        assert_eq!(audio_change_d(&a, &audio(0.5, false, true)).map(|e| e.kind), Some(OsdKind::Mic));
        // Switching devices is a device OSD, not a volume one.
        let mut other = audio(0.9, false, false);
        other.output.name = "headphones".into();
        let e = audio_change(&a, &other, &cfg).unwrap();
        assert_eq!((e.kind, e.label.as_str()), (OsdKind::OutputDevice, "headphones"));
        // Global mute is one toggle OSD, not a volume "Muted".
        let all = AudioState { all_muted: true, ..audio(0.5, true, false) };
        let e = audio_change(&a, &all, &cfg).unwrap();
        assert_eq!((e.body(), e.icon(), e.value()), (Body::Toggle, "volume-off", t("Muted").to_string()));
        assert_eq!(audio_change(&all, &a, &cfg).map(|e| (e.icon(), e.value())), Some(("volume-high", t("On").to_string())));
    }

    /// Studio → Audio renames reach the device popup; two devices with
    /// the same description still count as a switch.
    #[test]
    fn device_popup_uses_renamed_labels_and_server_keys() {
        let mut cfg = mandara_config::alerts::AudioConfig::default();
        cfg.device_labels.insert("bluez_output.AA".into(), "My buds".into());
        let on = |device: &str| AudioState { output: Channel { volume: 0.5, name: "Headset".into(), device: device.into(), ..Default::default() }, ..audio(0.5, false, false) };
        let e = audio_change(&on("alsa_output.usb"), &on("bluez_output.AA"), &cfg).unwrap();
        assert_eq!((e.kind, e.label.as_str()), (OsdKind::OutputDevice, "My buds"));
        let back = audio_change(&on("bluez_output.AA"), &on("alsa_output.usb"), &cfg).unwrap();
        assert_eq!((back.kind, back.label.as_str()), (OsdKind::OutputDevice, "Headset"), "no label: the description");
        assert!(audio_change(&on("alsa_output.usb"), &on("alsa_output.usb"), &cfg).is_none());
    }

    #[test]
    fn readouts_icons_and_bodies() {
        let v = OsdEvent::new(OsdKind::Volume, OsdPayload::level(0.64));
        assert_eq!(v.value(), "64%");
        assert_eq!(v.icon(), "volume-high");
        let m = OsdEvent { muted: true, ..v.clone() };
        assert_eq!(m.icon(), "volume-mute");
        assert_eq!(OsdEvent::caps(true).icon(), "lock");
        assert_eq!(OsdEvent::num_lock(false).value(), t("Off"));
        assert_eq!(OsdEvent::dnd(true).body(), Body::Toggle);
        assert_eq!(OsdEvent::power_profile("power-saver").body(), Body::Label);
        assert_eq!(OsdEvent::keyboard_backlight(0.5).body(), Body::Level);
        // Unknown custom icons fall back; known ones are used.
        let c = OsdEvent::new(OsdKind::Custom, OsdPayload::text("x").with_icon("no-such-icon"));
        assert_eq!(c.icon(), CUSTOM_ICON);
        assert_eq!(OsdEvent::new(OsdKind::Custom, OsdPayload::default().with_icon("check")).icon(), "check");
        for k in OsdKind::ALL {
            assert_eq!(OsdKind::parse(k.id()), Some(k));
        }
        assert_eq!(OsdKind::parse("caps"), Some(OsdKind::CapsLock));
        assert_eq!(OsdKind::parse("nope"), None);
        assert!(LIVE_KINDS.iter().all(|k| OsdKind::parse(k).is_some()));
    }

    #[test]
    fn it_is_on_until_switched_off_or_removed() {
        let mut plugins = PluginsConfig::default();
        assert!(on(&plugins));
        plugins.disabled.push(ID.into());
        assert!(!on(&plugins));
        plugins.disabled.clear();
        plugins.removed.push(ID.into());
        assert!(!on(&plugins));
    }

    /// The pill commands are the plugin's, and answer while it is off
    /// (nothing shows) so a script's next step still runs; the brightness
    /// keys' commands are the core's, so no switch can take them away.
    #[test]
    fn it_owns_the_pills_but_not_the_brightness_keys() {
        let mut r = PluginRegistry::default();
        crate::plugins::register_builtin(&mut r);
        assert!(r.is_enabled(ID, &PluginsConfig::default()));
        let owner = |path: &str| r.commands.all().iter().find(|c| c.path == path).map(|c| (c.owner.clone(), c.works_when_off));
        for path in ["osd", "osd show", "osd kinds"] {
            assert_eq!(owner(path), Some((ID.into(), true)), "{path}");
        }
        for path in ["brightness status", "brightness up", "brightness down", "brightness set"] {
            assert_eq!(owner(path), Some((CORE.into(), false)), "{path}");
        }
        assert!(r.manifest(CORE).is_none(), "the core has no switch");
    }

    #[test]
    fn switching_it_off_stops_the_pills_and_keeps_their_settings() {
        let mut cfg = ShellConfig::default();
        cfg.osd.scale = 1.3;
        cfg.osd.kinds.media = true;
        let saved = cfg.osd.clone();
        assert!(active(&cfg) && wants_leds(&cfg));
        mandara_plugins::lifecycle::set_enabled(&mut cfg, ID, "On-screen displays", false, None).unwrap();
        assert!(!active(&cfg) && !wants_leds(&cfg), "nothing shows and no light is sampled");
        assert!(cfg.osd == saved && cfg.general.osd, "the settings stay as they were");
        mandara_plugins::lifecycle::set_enabled(&mut cfg, ID, "On-screen displays", true, None).unwrap();
        assert!(active(&cfg) && wants_leds(&cfg));
        mandara_plugins::lifecycle::remove(&mut cfg, ID, "On-screen displays").unwrap();
        assert!(!active(&cfg));
        assert!(cfg.osd == saved);
        // The page's own master switch stops the work the same way.
        let mut cfg = ShellConfig::default();
        cfg.general.osd = false;
        assert!(!active(&cfg) && !wants_leds(&cfg));
        // And without any keyboard-light pill, nothing samples the lights.
        cfg.general.osd = true;
        cfg.osd.kinds.lock_keys = false;
        cfg.osd.kinds.keyboard_backlight = false;
        assert!(active(&cfg) && !wants_leds(&cfg));
    }

    /// Changes the keyboard layout in the hub, as the compositor does.
    fn type_in(layout: &str, cx: &mut App) {
        crate::hub::hub(cx).update(cx, |hub, cx| {
            hub.keyboard_layout = layout.into();
            cx.notify();
        });
    }

    fn held(cx: &App) -> (bool, Option<String>, usize) {
        let entity = osd(cx).expect("the pills' state");
        let o = entity.read(cx);
        assert_eq!(o.window.is_some(), !cx.windows().is_empty(), "the open pill is the only window");
        assert_eq!(o.event.is_some(), o.fade_wake.is_some(), "a pill is waiting to fade");
        (o.listening.is_some(), o.event.as_ref().map(|e| e.label.clone()), cx.windows().len())
    }

    /// Letting go ends the listeners, the pill's window and its timer; the
    /// next change then shows nothing until the plugin starts again.
    #[test]
    fn stopping_lets_go_of_the_listeners_and_the_pill_and_resuming_takes_them_up() {
        crate::test_app::run(&[
            |cx| {
                // This machine's own lock keys stay out of the test.
                config(cx).update(cx, |store, _| {
                    store.update(|c| {
                        c.osd.kinds.lock_keys = false;
                        c.osd.kinds.keyboard_backlight = false;
                    })
                });
                type_in("English", cx);
                let entity = cx.new(|_| Osd { event: None, shown_at: None, window: None, geometry: None, listening: None, fade_wake: None });
                cx.set_global(GlobalOsd(entity));
                resume(cx);
            },
            |cx| {
                assert_eq!(held(cx), (true, None, 0), "listening, nothing to show yet");
                type_in("Arabic", cx);
            },
            |cx| {
                assert_eq!(held(cx), (true, Some("Arabic".into()), 1));
                stop(cx);
            },
            |cx| {
                assert_eq!(held(cx), (false, None, 0), "nothing is held");
                type_in("French", cx);
            },
            |cx| {
                assert_eq!(held(cx), (false, None, 0), "nobody listens");
                resume(cx);
            },
            |cx| {
                assert_eq!(held(cx), (true, None, 0), "what changed meanwhile shows no pill");
                type_in("German", cx);
            },
            |cx| {
                assert_eq!(held(cx), (true, Some("German".into()), 1));
                crate::test_app::switch(ID, false, cx);
                resume(cx);
            },
            |cx| {
                assert_eq!(held(cx), (false, None, 0), "switched off: resuming lets go instead");
                assert!(!show(OsdEvent::layout("Greek"), cx), "a script's pill isn't shown");
                assert_eq!(held(cx), (false, None, 0));
            },
        ]);
    }

    /// What it says it does: the lights are read "only while their pills
    /// are on". An answer without a label is one that wasn't read.
    #[test]
    fn the_keyboard_lights_are_read_only_while_their_pills_are_on() {
        const LOCKS: [OsdKind; 3] = [OsdKind::CapsLock, OsdKind::NumLock, OsdKind::ScrollLock];
        fn label(kind: OsdKind, cx: &mut App) -> Option<String> {
            show_live(kind, cx).expect("an answer")["label"].as_str().map(str::to_string)
        }
        crate::test_app::run(&[|cx| {
            for kind in LOCKS {
                assert!(label(kind, cx).is_some(), "{kind:?}: on, so it is read");
            }
            config(cx).update(cx, |store, _| store.update(|c| c.osd.kinds.lock_keys = false));
            for kind in LOCKS {
                assert_eq!(label(kind, cx), None, "{kind:?}: its pill is off");
            }
            config(cx).update(cx, |store, _| store.update(|c| c.osd.kinds.lock_keys = true));
            crate::test_app::switch(ID, false, cx);
            for kind in LOCKS.into_iter().chain([OsdKind::KeyboardBacklight]) {
                assert_eq!(label(kind, cx), None, "{kind:?}: the plugin is off");
            }
        }]);
    }

    #[test]
    fn kinds_follow_their_switches() {
        let mut cfg = ShellConfig::default();
        assert!(OsdKind::Volume.enabled_in(&cfg) && !OsdKind::Media.enabled_in(&cfg));
        cfg.osd.kinds.lock_keys = false;
        assert!(!OsdKind::NumLock.enabled_in(&cfg) && !OsdKind::CapsLock.enabled_in(&cfg));
    }

    #[test]
    fn geometry_fits_the_pill() {
        let mut cfg = ShellConfig::default();
        let g = Geometry::of(&cfg);
        assert!(g.surface.0 > PILL_W && g.surface.1 > PILL_H);
        const { assert!(EDGE_GAP >= MARGIN_Y) };
        cfg.general.osd_position = OsdPosition::Right;
        cfg.osd.scale = 1.5;
        let v = Geometry::of(&cfg);
        assert!(v.surface.1 >= VPILL_H * 1.5 && v.surface.0 >= PILL_W * 1.5);
        cfg.osd.scale = 99.0;
        assert_eq!(Geometry::of(&cfg).scale, SCALE_RANGE.1);
    }

    #[test]
    fn every_kind_switch_gates_its_osd() {
        // Studio → On-screen displays: each `[osd.kinds]` switch silences
        // exactly its kind (lock keys share one; battery alerts can't be).
        let switches: [(OsdKind, fn(&mut ShellConfig, bool)); 12] = [
            (OsdKind::Volume, |c, on| c.osd.kinds.volume = on),
            (OsdKind::Mic, |c, on| c.osd.kinds.microphone = on),
            (OsdKind::Brightness, |c, on| c.osd.kinds.brightness = on),
            (OsdKind::Layout, |c, on| c.osd.kinds.keyboard_layout = on),
            (OsdKind::CapsLock, |c, on| c.osd.kinds.lock_keys = on),
            (OsdKind::KeyboardBacklight, |c, on| c.osd.kinds.keyboard_backlight = on),
            (OsdKind::Media, |c, on| c.osd.kinds.media = on),
            (OsdKind::PowerProfile, |c, on| c.osd.kinds.power_profile = on),
            (OsdKind::DoNotDisturb, |c, on| c.osd.kinds.do_not_disturb = on),
            (OsdKind::NightLight, |c, on| c.osd.kinds.night_light = on),
            (OsdKind::Privacy, |c, on| c.osd.kinds.privacy = on),
            (OsdKind::OutputDevice, |c, on| c.osd.kinds.output_device = on),
        ];
        for (kind, set) in switches {
            let mut cfg = ShellConfig::default();
            set(&mut cfg, true);
            assert!(kind.enabled_in(&cfg), "{kind:?} on");
            set(&mut cfg, false);
            assert!(!kind.enabled_in(&cfg), "{kind:?} off");
        }
        assert!(OsdKind::Battery.enabled_in(&ShellConfig::default()));
        let on = OsdEvent::night_light(true, Some(4000));
        assert_eq!(on.kind, OsdKind::NightLight);
    }

    #[test]
    fn wave_shore_sits_at_the_level_and_travels() {
        // LTR, half level: the shore oscillates around the card's middle.
        let pts = wave_points(0.5, false, 0.0, 1.0, false, 300.0, 54.0);
        assert_eq!(pts.first(), Some(&(0.0, 0.0)));
        assert_eq!(pts.last(), Some(&(0.0, 54.0)));
        let shore: Vec<f32> = pts[1..pts.len() - 1].iter().map(|p| p.0).collect();
        assert!(shore.iter().all(|x| (x - 150.0).abs() <= WAVE_AMP_PX + 0.01), "shore hugs the half: {shore:?}");
        assert!(shore.iter().max_by(|a, b| a.partial_cmp(b).unwrap()) > shore.iter().min_by(|a, b| a.partial_cmp(b).unwrap()), "the sine actually swings");
        // A later phase moves the shore.
        let later = wave_points(0.5, false, 1.7, 1.0, false, 300.0, 54.0);
        assert_ne!(pts, later);
        // Zero level: no amplitude, the region collapses onto the edge.
        let zero = wave_points(0.0, false, 0.9, 1.0, false, 300.0, 54.0);
        assert!(zero.iter().all(|p| p.0 == 0.0));
        // RTL fills from the right edge.
        let rtl = wave_points(0.25, false, 0.0, 1.0, true, 300.0, 54.0);
        assert_eq!(rtl.first(), Some(&(300.0, 0.0)));
        assert!(rtl[1..rtl.len() - 1].iter().all(|p| (p.0 - 225.0).abs() <= WAVE_AMP_PX + 0.01));
        // Vertical rises from the bottom: a quarter level shores a quarter from the foot.
        let vert = wave_points(0.25, true, 0.0, 1.0, false, 54.0, 212.0);
        assert_eq!(vert.first(), Some(&(0.0, 212.0)));
        assert!(vert[1..vert.len() - 1].iter().all(|p| (p.1 - 159.0).abs() <= WAVE_AMP_PX + 0.01));
        // Boosted clamps to the full card.
        let full = wave_points(1.5, false, 0.0, 1.0, false, 300.0, 54.0);
        assert!(full.iter().all(|p| p.0 <= 300.0));
    }

    #[test]
    fn low_battery_is_the_warning_not_the_muted_seat() {
        let low = OsdEvent::battery(0.1, false, 0.2);
        assert!(low_battery(&low) && level_warn(&low, 0.1));
        assert_eq!(low.value(), "10%");
        let charging = OsdEvent::battery(0.1, true, 0.2);
        assert!(!low_battery(&charging) && !level_warn(&charging, 0.1));
        let boosted = OsdEvent::volume(&AudioState { output: mandara_services::audio::Channel { volume: 1.2, ..Default::default() }, ..AudioState::default() });
        assert!(level_warn(&boosted, 1.2));
    }
}
