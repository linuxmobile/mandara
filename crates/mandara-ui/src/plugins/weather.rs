//! Weather plugin: a poster panel opening on an animated sky card for
//! the current conditions (sun rays, drifting clouds, rain, snow,
//! lightning, fog, twinkling stars) — temperature as the giant figure
//! over the scene, the wettest hour on a primary strip, then the
//! hourly strip and the 5-day forecast as pill rows. Data from
//! Open-Meteo.
//!
//! Settings (`[plugins.settings.weather]`): `latitude`, `longitude`,
//! `location_name`, `animate` (bool). Location falls back to the
//! shared location, then El-Mandara. Temperatures and wind follow the
//! global `[general] units` (the old per-plugin `fahrenheit = true` still
//! reads as Imperial, see [`ShellConfig::units`]).
//!
//! The scene repaints at [`SCENE_FRAME`] only while it is painted, and
//! only the view that painted it is notified. Because each scene frame
//! re-renders that view, every label is formatted once per weather update
//! (or units / language / config change) and the scene's colours are
//! parsed once.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, ContentMask, Div, EntityId, FontWeight, Global, IntoElement, ParentElement, PathBuilder, Pixels, SharedString, Styled, Window,
    canvas, div, fill, linear_color_stop, linear_gradient, point, prelude::FluentBuilder as _, px, size,
};
use mandara_config::desktop::WindUnit;
use mandara_config::{ShellConfig, Units};
use mandara_core::ToGpui;
use mandara_i18n::{Lang, tk};
use mandara_plugins::{CommandSpec, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::weather::{Day, Hour, Weather};
use mandara_services::{Condition, WeatherCommand, WeatherQuery, WeatherState};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::domain_view;
use crate::hub::Domains;
use super::panel_fx::{ANGLE_DIAGONAL_DEG, ANGLE_DOWN_DEG, ANGLE_RIGHT_DEG, BadgeFit, empty_state, on_pastel, pastel, pill_button, readable, shape_badge};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{fonts, tabular_nums};
use crate::hub::hub;
use crate::icons::icon;
use crate::kit::{icon_button, reveal, text, tokens};
use crate::state::config;

pub const ID: &str = "weather";

/// Scene frame interval: drifting weather reads smoothly at 30 fps and
/// costs a fraction of a full-rate redraw.
const SCENE_FRAME: Duration = Duration::from_millis(33);

//
// Material 3 Expressive: tonal cards with generous radii, grouped rows
// without dividers, one strong tone (the header's glyph seat), and the
// current conditions as the hero.

const PANEL_W_PX: f32 = 500.0;
/// Before the first measurement.
const PANEL_H_PX: f32 = 600.0;
/// Size changes smaller than this don't resize the panel.
const SIZE_EPSILON_PX: f32 = 0.5;
/// Outer card radius (Material Expressive large) and the radius of a
/// nested block (a stat tile, a highlighted row).
const CARD_RADIUS_PX: f32 = 20.0;
const INNER_RADIUS_PX: f32 = 14.0;

/// The poster panel's sky section (Fetch/CI language at 500 px): the
/// animated scene as a card inset exactly like the strip below it
/// (same side margins, rounded on every corner), its height
/// content-driven and measured by the panel probe. The art keeps the
/// scale it was drawn at for the 180 px hero: in the taller sky the
/// celestial anchor's fractions move it down and clear of the header,
/// where a scaled-up sun would burst out of the top corner and under
/// the header's action. Legibility scrims (fading dark bands over the
/// scene, under the content) keep the header and sub-row ink readable
/// where drifting cloud or the gradient's pale bottom passes behind
/// them — the art itself is untouched.
const SKY_INSET_X_PX: f32 = tokens::LG;
const SKY_PAD_BOTTOM_PX: f32 = tokens::MD;
const SKY_GAP_PX: f32 = tokens::SM;
const SKY_ART_SCALE: f32 = 1.0;
const SKY_TOP_SCRIM_H_PX: f32 = 72.0;
const SKY_TOP_SCRIM_ALPHA: f32 = 0.35;
const SKY_BOTTOM_SCRIM_H_PX: f32 = 64.0;
const SKY_BOTTOM_SCRIM_ALPHA: f32 = 0.3;
const SKY_HEADER_BADGE_PX: f32 = 32.0;
const SKY_ACTION_PX: f32 = 32.0;
const SKY_EYEBROW_ALPHA: f32 = 0.66;
const SKY_SUB_ALPHA: f32 = 0.82;
const SKY_SENTENCE_ALPHA: f32 = 0.92;
const SKY_HL_ALPHA: f32 = 0.78;
const COND_PILL_BG_ALPHA: f32 = 0.92;
/// The temperature giant: big enough for a four-glyph extreme (104°,
/// −40°) beside the condition pill in the 500 px panel.
const PANEL_TEMP_PX: f32 = 84.0;
const TEMP_LEADING: f32 = 1.02;
const COND_PILL_H_PX: f32 = 36.0;
const COND_PILL_PAD_X_PX: f32 = tokens::MD;
const COND_PILL_ICON_PX: f32 = 17.0;
const EYEBROW_H_PX: f32 = 16.0;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
/// The primary strip (Fetch's band at poster proportions): the wettest
/// hour, wind at its right over the cropped sunny shape.
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_EYEBROW_H_PX: f32 = 15.0;
const STRIP_EYEBROW_GAP_PX: f32 = 4.0;
const STRIP_TINT_ALPHA: f32 = 0.62;
const STRIP_BIG_PX: f32 = 46.0;
const STRIP_BIG_ROW_H_PX: f32 = 52.0;
const STRIP_PILL_PAD_X_PX: f32 = 14.0;
const STRIP_SIDE_BADGE_PX: f32 = 26.0;
const STRIP_SIDE_BIG_PX: f32 = 30.0;
const STRIP_SIDE_BIG_H_PX: f32 = 38.0;
const STRIP_SIDE_GAP_PX: f32 = 2.0;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
/// The thunderstorm strip's coral: the urgent coral at strip lightness
/// with its dark ink, the same coral CI's failed strip wears.
const STRIP_BAD_L: f32 = 0.8;
const STRIP_BAD_C: f32 = 0.09;
const STRIP_BAD_INK_L: f32 = 0.27;
const STRIP_BAD_INK_C: f32 = 0.05;
/// The footer hint's line height relative to its size.
const FOOTER_HINT_LEADING: f32 = 1.5;
/// The height of the panel's no-data state (its old hero height).
const PANEL_EMPTY_H_PX: f32 = 188.0;
/// Sidebar sky temperature size: the panel's giant figure at sidebar width.
const SIDEBAR_TEMP_PX: f32 = 58.0;
/// Sidebar placeholder height (its empty state's height under the header).
const SIDEBAR_PLACEHOLDER_H_PX: f32 = 120.0;

/// Hours in the panel strip and in the sidebar strip.
const PANEL_HOURS: usize = 8;
const SIDEBAR_HOURS: usize = 6;
/// Hourly strip: the gap between columns and inside one, its padding, the
/// icon and the precipitation line.
const HOUR_GAP_PX: f32 = tokens::XS;
const HOUR_INNER_GAP_PX: f32 = tokens::XS;
const HOUR_PAD_Y_PX: f32 = tokens::SM - 2.0;
const HOUR_PAD_X_PX: f32 = tokens::XS;
const HOUR_ICON_PX: f32 = 18.0;
const PRECIP_LINE_H_PX: f32 = 14.0;
const PRECIP_TEXT_PX: f32 = text::LABEL;
/// Precipitation chances below this percentage aren't shown.
const PRECIP_SHOWN_PCT: u8 = 20;
/// The precipitation line's ink alpha on the filled "Now" column.
const NOW_PRECIP_ALPHA: f32 = 0.75;

/// Daily rows: height, gaps, columns and the range track.
const DAY_H_PX: f32 = 54.0;
const DAY_ROW_GAP_PX: f32 = tokens::SM;
const DAY_COL_GAP_PX: f32 = tokens::SM;
const DAY_PAD_X_PX: f32 = tokens::SM;
const DAY_NAME_W_PX: f32 = 52.0;
/// The day row's condition shape badge, and today's row corner radius
/// (rows are display, not buttons: today keeps a tonal highlight rather
/// than a filled "selected" pill).
const DAY_BADGE_PX: f32 = 34.0;
const DAY_TODAY_RADIUS_PX: f32 = 20.0;
const DAY_PRECIP_W_PX: f32 = 34.0;
const DAY_PRECIP_TEXT_PX: f32 = text::LABEL;
const DAY_TEMP_W_PX: f32 = 30.0;
const RANGE_TRACK_H_PX: f32 = 6.0;
/// The narrowest a day's range fill gets, as a share of the track.
const RANGE_MIN_FRAC: f32 = 0.06;
/// Range track ink (same on dark and light themes).
const RANGE_TRACK_ALPHA: f32 = 0.08;
/// Gradient angle of the range fill: along the reading direction.
const ANGLE_LEFT_DEG: f32 = 270.0;

/// Padding of the grouped cards, and the hourly card's vertical padding.
const CARD_PAD_PX: f32 = tokens::MD;
const HOURLY_PAD_Y_PX: f32 = tokens::SM;

/// Bar chip: icon and gap.
const CHIP_ICON_PX: f32 = 15.0;
const CHIP_GAP_PX: f32 = 5.0;

/// The settings button's backdrop over the art.
const SETTINGS_BUTTON_BG: f32 = 0.22;
/// The settings actions of the panel header and the sidebar hero.
const SETTINGS_ID_PANEL: &str = "weather-panel-settings";
const SETTINGS_ID_SIDEBAR: &str = "weather-sidebar-settings";

/// Panel reveal order.
const REVEAL_SKY: usize = 0;
const REVEAL_STRIP: usize = 1;
const REVEAL_HOURLY: usize = 2;
const REVEAL_DAILY: usize = 3;
const REVEAL_FOOTER: usize = 4;

/// Scene time used when animation is off (a pleasant still frame), s.
const STILL_TIME_S: f32 = 2.0;
/// Celestial body anchor as fractions of the scene (upper-right).
const BODY_X_FRAC: f32 = 0.78;
const BODY_Y_FRAC: f32 = 0.36;
/// Cloud bobbing: rate (rad/s) and amplitude (px).
const BOB_RATE: f32 = 0.35;
const BOB_PX: f32 = 3.0;
/// Drifting clouds: start spacing (fraction of width), wrap margin.
const DRIFT_SPACING: f32 = 2.6;
const DRIFT_MARGIN_PX: f32 = 60.0;
/// Clear sky: sun / moon radius, star count.
const CLEAR_SUN_R_PX: f32 = 26.0;
const CLEAR_MOON_R_PX: f32 = 20.0;
const CLEAR_STARS: u32 = 34;
/// Partly cloudy: body offset / radii, star count, main and drifting cloud.
const PARTLY_BODY_DX_PX: f32 = 10.0;
const PARTLY_BODY_DY_PX: f32 = -8.0;
const PARTLY_SUN_R_PX: f32 = 22.0;
const PARTLY_MOON_R_PX: f32 = 17.0;
const PARTLY_STARS: u32 = 22;
const PARTLY_CLOUD: (f32, f32, f32) = (-12.0, 18.0, 34.0);
const PARTLY_CLOUD_ALPHA: f32 = 0.96;
const PARTLY_DRIFT: (f32, f32, f32, f32) = (1.0, 7.0, 0.2, 16.0);
const PARTLY_DRIFT_ALPHA: f32 = 0.5;
/// Overcast: drifting cloud (phase, speed, y fraction, size), two banks.
const OVERCAST_DRIFT: (f32, f32, f32, f32) = (0.0, 5.0, 0.22, 20.0);
const OVERCAST_DRIFT_ALPHA: f32 = 0.7;
const OVERCAST_BACK: (f32, f32, f32, f32) = (1.0, -30.0, -4.0, 30.0);
const OVERCAST_FRONT: (f32, f32, f32, f32) = (2.0, 8.0, 14.0, 36.0);
const OVERCAST_ALPHA: f32 = 0.95;
/// Rain / thunder: drop counts, drifting cloud, two banks, tones.
const RAIN_DROPS_HEAVY: u32 = 46;
const RAIN_DROPS_LIGHT: u32 = 22;
const RAIN_DRIFT: (f32, f32, f32, f32) = (0.5, 6.0, 0.2, 18.0);
const RAIN_DRIFT_ALPHA: f32 = 0.75;
const RAIN_BACK: (f32, f32, f32, f32) = (1.0, -24.0, -2.0, 32.0);
const RAIN_FRONT: (f32, f32, f32, f32) = (2.5, 14.0, 12.0, 30.0);
const RAIN_CLOUD_ALPHA: f32 = 0.97;
const RAIN_FRONT_LIFT: f32 = 0.06;
/// Snow: flake count and its cloud.
const SNOW_FLAKES: u32 = 38;
const SNOW_CLOUD: (f32, f32, f32) = (-14.0, 0.0, 34.0);
const SNOW_CLOUD_ALPHA: f32 = 0.92;
/// Cloud lobes `(dx, dy, radius)` and base `(x, y, w, h, radius)` as
/// fractions of the cloud size; shadow drop and alpha.
const CLOUD_BASE: (f32, f32, f32, f32, f32) = (-1.1, -0.05, 2.2, 0.7, 0.35);
const CLOUD_LOBES: [(f32, f32, f32); 3] = [(-0.5, 0.0, 0.46), (0.08, -0.28, 0.62), (0.62, 0.06, 0.4)];
const CLOUD_SHADOW_DY: f32 = 0.1;
const CLOUD_SHADOW_ALPHA: f32 = 0.16;
/// Sun: halo radii / alphas (with a slow pulse), ray count, spin, reach.
const SUN_HALO_OUTER: f32 = 2.3;
const SUN_HALO_INNER: f32 = 1.65;
const SUN_HALO_ALPHA: f32 = 0.08;
const SUN_HALO_PULSE: (f32, f32) = (0.02, 1.3);
const SUN_HALO_INNER_ALPHA: f32 = 0.16;
const SUN_RAYS: u32 = 10;
const SUN_RAY_SPIN: f32 = 0.18;
const SUN_RAY_START: f32 = 1.22;
const SUN_RAY_REACH: f32 = 1.55;
const SUN_RAY_FLICKER: (f32, f32) = (0.12, 2.0);
const SUN_RAY_WIDTH: f32 = 0.11;
const SUN_RAY_ALPHA: f32 = 0.85;
/// Moon: halo radii / alphas (with a pulse) and the crescent bite.
const MOON_HALO_OUTER: f32 = 2.0;
const MOON_HALO_INNER: f32 = 1.45;
const MOON_HALO_ALPHA: f32 = 0.06;
const MOON_HALO_PULSE: (f32, f32) = (0.015, 0.9);
const MOON_HALO_INNER_ALPHA: f32 = 0.1;
const MOON_BITE: (f32, f32, f32) = (0.42, -0.28, 0.86);
/// Stars: band height, twinkle rate range, radius range, alpha range.
const STAR_BAND: f32 = 0.62;
const STAR_TWINKLE: (f32, f32) = (0.8, 2.2);
const STAR_R_PX: (f32, f32) = (0.7, 0.9);
const STAR_ALPHA: (f32, f32) = (0.25, 0.7);
/// Rain drops: fall speed (heavy / light) plus random extra, length
/// (heavy / light) plus random extra, slant, side margin, stroke, alpha.
const DROP_SPEED_PX_S: (f32, f32, f32) = (260.0, 150.0, 90.0);
const DROP_LEN_PX: (f32, f32, f32) = (11.0, 7.0, 6.0);
const DROP_SLANT: f32 = 0.25;
const DROP_DRIFT: f32 = 0.18;
const DROP_MARGIN_PX: f32 = 10.0;
const DROP_STROKE_PX: (f32, f32) = (1.6, 1.2);
const DROP_ALPHA: (f32, f32) = (0.35, 0.35);
/// Snow: fall speed range, sway rate / amplitude, radius and alpha ranges.
const FLAKE_SPEED_PX_S: (f32, f32) = (16.0, 26.0);
const FLAKE_SWAY_RATE: f32 = 0.6;
const FLAKE_SWAY_PX: f32 = 9.0;
const FLAKE_R_PX: (f32, f32) = (1.3, 1.8);
const FLAKE_ALPHA: (f32, f32) = (0.55, 0.4);
/// Fog: bank count, first bank / spacing (fractions of height), sway,
/// height range and alpha range.
const FOG_BANKS: u32 = 5;
const FOG_TOP: f32 = 0.28;
const FOG_SPACING: f32 = 0.15;
const FOG_LEFT: f32 = 0.25;
const FOG_WIDTH: f32 = 1.5;
const FOG_SWAY_RATE: (f32, f32) = (0.18, 0.04);
const FOG_SWAY_PX: f32 = 26.0;
const FOG_H_PX: (f32, f32) = (9.0, 8.0);
const FOG_ALPHA: (f32, f32) = (0.13, 0.12);
/// Lightning: period, flash length, the dim gap inside it, flash alpha,
/// bolt start, segments, jitter, stroke and alpha.
const BOLT_PERIOD_S: f32 = 4.6;
const BOLT_FLASH_S: f32 = 0.32;
const BOLT_GAP_S: (f32, f32) = (0.1, 0.16);
const BOLT_GAP_DIM: f32 = 0.4;
const BOLT_SKY_ALPHA: f32 = 0.22;
const BOLT_X: (f32, f32) = (0.45, 0.3);
const BOLT_TOP: f32 = 0.32;
const BOLT_SEGMENTS: u32 = 5;
const BOLT_SEGMENT_H: f32 = 0.11;
const BOLT_JITTER_PX: f32 = 18.0;
const BOLT_STROKE_PX: f32 = 2.6;
const BOLT_ALPHA: f32 = 0.95;
/// Sky gradient tint toward the theme accent (top, bottom).
const SKY_TINT: (f32, f32) = (0.1, 0.08);

/// Hash multipliers / resolution of the deterministic particle noise.
const HASH_A: u32 = 0x9E37_79B9;
const HASH_B: u32 = 0x85EB_CA6B;
const HASH_C: u32 = 0x2C1B_3C6D;
const HASH_SHIFT_A: u32 = 15;
const HASH_SHIFT_B: u32 = 12;
const HASH_RESOLUTION: u32 = 10_000;

/// A plugin's own coordinates: only when it has them and "Use one location
/// everywhere" is off. Everything else follows the shared location (Studio
/// → Date, time & location).
pub fn own_location(cfg: &ShellConfig, plugin: &str) -> Option<(f64, f64)> {
    if cfg.location.shared {
        return None;
    }
    let own = cfg.plugins.settings.get(plugin)?;
    (own.contains_key("latitude") && own.contains_key("longitude")).then(|| (cfg.plugins.setting(plugin, "latitude", cfg.location.latitude), cfg.plugins.setting(plugin, "longitude", cfg.location.longitude)))
}

pub fn query(cfg: &ShellConfig) -> WeatherQuery {
    // The weather's own place, else the shared one.
    let (latitude, longitude) = own_location(cfg, ID).unwrap_or((cfg.location.latitude, cfg.location.longitude));
    WeatherQuery { latitude, longitude, refresh_minutes: cfg.weather.refresh_minutes }
}

pub fn location_name(cfg: &ShellConfig) -> String {
    if own_location(cfg, ID).is_none() {
        return cfg.location.name.clone();
    }
    // An empty name (a cleared Studio field) falls back like a missing one.
    Some(cfg.plugins.setting(ID, "location_name", String::new())).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| mandara_config::desktop::defaults::PLACE.to_string())
}

#[derive(Default)]
struct LastQuery(Option<WeatherQuery>);
impl Global for LastQuery {}

pub fn last_query(cx: &App) -> Option<WeatherQuery> {
    cx.try_global::<LastQuery>().and_then(|q| q.0)
}

pub fn remember_query(q: WeatherQuery, cx: &mut App) {
    cx.set_global(LastQuery(Some(q)));
}

/// Forgets the query (the service was stopped).
pub fn forget_query(cx: &mut App) {
    cx.set_global(LastQuery(None));
}

fn clock() -> f32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

thread_local! {
    /// Views with a scene frame pending.
    static PENDING: RefCell<HashSet<EntityId>> = RefCell::new(HashSet::new());
}

/// Re-renders the view painting a scene one scene frame from now
/// (coalesced per view). Only called while a scene is being painted, so
/// hidden scenes cost nothing, and only that view redraws.
fn schedule_frame(window: &mut Window, cx: &mut App) {
    let view = window.current_view();
    if !PENDING.with(|p| p.borrow_mut().insert(view)) {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(SCENE_FRAME).await;
        PENDING.with(|p| p.borrow_mut().remove(&view));
        cx.update(|cx| cx.notify(view));
    })
    .detach();
}

/// Deterministic pseudo-random in `0..1` for particle `i`, channel `k`.
fn rand(i: u32, k: u32) -> f32 {
    let mut x = i.wrapping_mul(HASH_A) ^ k.wrapping_mul(HASH_B);
    x ^= x >> HASH_SHIFT_A;
    x = x.wrapping_mul(HASH_C);
    x ^= x >> HASH_SHIFT_B;
    (x % HASH_RESOLUTION) as f32 / HASH_RESOLUTION as f32
}

/// The scene's fixed inks, parsed from hex once instead of per particle
/// per frame.
struct Ink {
    white: Color,
    cloud_day: Color,
    cloud_night: Color,
    dark_day: Color,
    dark_night: Color,
    thunder: Color,
    shadow: Color,
    sun_warm: Color,
    sun_core: (Color, Color),
    moon: Color,
    drop: Color,
    flash: Color,
    bolt: Color,
}

fn ink() -> &'static Ink {
    static INK: OnceLock<Ink> = OnceLock::new();
    INK.get_or_init(|| Ink {
        white: Color::hex("#ffffff"),
        cloud_day: Color::hex("#ffffff"),
        cloud_night: Color::hex("#c9cfdf"),
        dark_day: Color::hex("#c9d1dc"),
        dark_night: Color::hex("#5a6075"),
        thunder: Color::hex("#6c6787"),
        shadow: Color::hex("#0b1020"),
        sun_warm: Color::hex("#ffd36b"),
        sun_core: (Color::hex("#fff1b8"), Color::hex("#ffb547")),
        moon: Color::hex("#f2ecd9"),
        drop: Color::hex("#d8e8ff"),
        flash: Color::hex("#e9e6ff"),
        bolt: Color::hex("#fff6c9"),
    })
}

/// `(top, bottom)` sky colors, tinted toward the theme's primary.
fn sky(condition: Condition, day: bool, palette: &MandaraPalette) -> (Color, Color) {
    let (a, b) = match (condition, day) {
        (Condition::Clear, true) => ("#2f86d6", "#8fcaf0"),
        (Condition::Clear, false) => ("#0b1230", "#2b2662"),
        (Condition::PartlyCloudy, true) => ("#4a8bc6", "#a8cae6"),
        (Condition::PartlyCloudy, false) => ("#121937", "#363c66"),
        (Condition::Cloudy, true) => ("#66788d", "#a6b2c0"),
        (Condition::Cloudy, false) => ("#1a2030", "#3a4151"),
        (Condition::Fog, true) => ("#878f9c", "#c6cad1"),
        (Condition::Fog, false) => ("#252933", "#4b505b"),
        (Condition::Drizzle | Condition::Rain, true) => ("#465a71", "#7e90a4"),
        (Condition::Drizzle | Condition::Rain, false) => ("#121926", "#2e3848"),
        (Condition::Thunder, _) => ("#24213a", "#4a4365"),
        (Condition::Snow, true) => ("#8aa6c3", "#dce7f1"),
        (Condition::Snow, false) => ("#1c293c", "#45576f"),
    };
    (Color::hex(a).mix(palette.primary, SKY_TINT.0), Color::hex(b).mix(palette.primary, SKY_TINT.1))
}

fn circle(window: &mut Window, x: f32, y: f32, r: f32, color: Color) {
    window.paint_quad(fill(Bounds::new(point(px(x - r), px(y - r)), size(px(r * 2.0), px(r * 2.0))), color.hsla()).corner_radii(px(r)));
}

fn line(window: &mut Window, from: (f32, f32), to: (f32, f32), width: f32, color: Color) {
    let mut b = PathBuilder::stroke(px(width));
    b.move_to(point(px(from.0), px(from.1)));
    b.line_to(point(px(to.0), px(to.1)));
    if let Ok(path) = b.build() {
        window.paint_path(path, color.hsla());
    }
}

/// A soft cloud of overlapping lobes on a rounded base, with a faint
/// shadow underneath for depth.
fn cloud(window: &mut Window, x: f32, y: f32, s: f32, color: Color) {
    let shape = |window: &mut Window, dy: f32, c: Color| {
        let (bx, by, bw, bh, br) = CLOUD_BASE;
        window.paint_quad(fill(Bounds::new(point(px(x + bx * s), px(y + by * s + dy)), size(px(bw * s), px(bh * s))), c.hsla()).corner_radii(px(br * s)));
        for (lx, ly, lr) in CLOUD_LOBES {
            circle(window, x + lx * s, y + ly * s + dy, lr * s, c);
        }
    };
    shape(window, CLOUD_SHADOW_DY * s, ink().shadow.with_alpha(color.alpha() * CLOUD_SHADOW_ALPHA));
    shape(window, 0.0, color);
}

fn sun(window: &mut Window, x: f32, y: f32, r: f32, t: f32) {
    let ink = ink();
    let warm = ink.sun_warm;
    circle(window, x, y, r * SUN_HALO_OUTER, warm.with_alpha(SUN_HALO_ALPHA + SUN_HALO_PULSE.0 * (t * SUN_HALO_PULSE.1).sin()));
    circle(window, x, y, r * SUN_HALO_INNER, warm.with_alpha(SUN_HALO_INNER_ALPHA));
    let ray = warm.with_alpha(SUN_RAY_ALPHA);
    for i in 0..SUN_RAYS {
        let a = t * SUN_RAY_SPIN + i as f32 * TAU / SUN_RAYS as f32;
        let reach = r * (SUN_RAY_REACH + SUN_RAY_FLICKER.0 * (t * SUN_RAY_FLICKER.1 + i as f32).sin());
        line(window, (x + a.cos() * r * SUN_RAY_START, y + a.sin() * r * SUN_RAY_START), (x + a.cos() * reach, y + a.sin() * reach), r * SUN_RAY_WIDTH, ray);
    }
    window.paint_quad(
        fill(
            Bounds::new(point(px(x - r), px(y - r)), size(px(r * 2.0), px(r * 2.0))),
            linear_gradient(ANGLE_DIAGONAL_DEG, linear_color_stop(ink.sun_core.0.hsla(), 0.0), linear_color_stop(ink.sun_core.1.hsla(), 1.0)),
        )
        .corner_radii(px(r)),
    );
}

fn moon(window: &mut Window, x: f32, y: f32, r: f32, sky_top: Color, t: f32) {
    let pale = ink().moon;
    circle(window, x, y, r * MOON_HALO_OUTER, pale.with_alpha(MOON_HALO_ALPHA + MOON_HALO_PULSE.0 * (t * MOON_HALO_PULSE.1).sin()));
    circle(window, x, y, r * MOON_HALO_INNER, pale.with_alpha(MOON_HALO_INNER_ALPHA));
    circle(window, x, y, r, pale);
    // Crescent: the sky's colour bites out the upper-right.
    let (bx, by, br) = MOON_BITE;
    circle(window, x + r * bx, y + r * by, r * br, sky_top);
}

fn stars(window: &mut Window, b: (f32, f32, f32, f32), t: f32, count: u32) {
    let (ox, oy, w, h) = b;
    let white = ink().white;
    for i in 0..count {
        let x = ox + rand(i, 1) * w;
        let y = oy + rand(i, 2) * h * STAR_BAND;
        let tw = 0.5 + 0.5 * (t * (STAR_TWINKLE.0 + rand(i, 3) * STAR_TWINKLE.1) + rand(i, 4) * TAU).sin();
        circle(window, x, y, STAR_R_PX.0 + rand(i, 5) * STAR_R_PX.1, white.with_alpha(STAR_ALPHA.0 + STAR_ALPHA.1 * tw));
    }
}

fn precipitation(window: &mut Window, b: (f32, f32, f32, f32), t: f32, count: u32, heavy: bool) {
    let (ox, oy, w, h) = b;
    let drop = ink().drop;
    for i in 0..count {
        let speed = if heavy { DROP_SPEED_PX_S.0 } else { DROP_SPEED_PX_S.1 } + rand(i, 1) * DROP_SPEED_PX_S.2;
        let len = if heavy { DROP_LEN_PX.0 } else { DROP_LEN_PX.1 } + rand(i, 2) * DROP_LEN_PX.2;
        let span = h + len;
        let y = oy + (rand(i, 3) * span + t * speed) % span - len;
        let x = ox + rand(i, 4) * (w + DROP_MARGIN_PX * 2.0) - DROP_MARGIN_PX - (y - oy) * DROP_DRIFT;
        let stroke = if heavy { DROP_STROKE_PX.0 } else { DROP_STROKE_PX.1 };
        line(window, (x, y), (x - len * DROP_SLANT, y + len), stroke, drop.with_alpha(DROP_ALPHA.0 + rand(i, 5) * DROP_ALPHA.1));
    }
}

fn snow(window: &mut Window, b: (f32, f32, f32, f32), t: f32, count: u32) {
    let (ox, oy, w, h) = b;
    let white = ink().white;
    for i in 0..count {
        let speed = FLAKE_SPEED_PX_S.0 + rand(i, 1) * FLAKE_SPEED_PX_S.1;
        let y = oy + (rand(i, 2) * h + t * speed) % h;
        let x = ox + rand(i, 3) * w + (t * (FLAKE_SWAY_RATE + rand(i, 4)) + rand(i, 5) * TAU).sin() * FLAKE_SWAY_PX;
        circle(window, x, y, FLAKE_R_PX.0 + rand(i, 6) * FLAKE_R_PX.1, white.with_alpha(FLAKE_ALPHA.0 + rand(i, 7) * FLAKE_ALPHA.1));
    }
}

fn fog(window: &mut Window, b: (f32, f32, f32, f32), t: f32) {
    let (ox, oy, w, h) = b;
    let white = ink().white;
    for i in 0..FOG_BANKS {
        let y = oy + h * (FOG_TOP + i as f32 * FOG_SPACING);
        let x = ox - w * FOG_LEFT + (t * (FOG_SWAY_RATE.0 + i as f32 * FOG_SWAY_RATE.1) + i as f32).sin() * FOG_SWAY_PX;
        let bh = FOG_H_PX.0 + rand(i, 1) * FOG_H_PX.1;
        window.paint_quad(
            fill(Bounds::new(point(px(x), px(y)), size(px(w * FOG_WIDTH), px(bh))), white.with_alpha(FOG_ALPHA.0 + rand(i, 2) * FOG_ALPHA.1).hsla()).corner_radii(px(bh / 2.0)),
        );
    }
}

/// Lightning: a flash every few seconds with a jagged bolt.
fn lightning(window: &mut Window, b: (f32, f32, f32, f32), t: f32) {
    let (ox, oy, w, h) = b;
    let phase = t % BOLT_PERIOD_S;
    // Whole periods elapsed: small and non-negative, so the cast is exact.
    let strike = (t / BOLT_PERIOD_S).floor().max(0.0) as u32;
    if phase > BOLT_FLASH_S {
        return;
    }
    let ink = ink();
    let flash = (1.0 - phase / BOLT_FLASH_S).powi(2) * if phase > BOLT_GAP_S.0 && phase < BOLT_GAP_S.1 { BOLT_GAP_DIM } else { 1.0 };
    window.paint_quad(fill(Bounds::new(point(px(ox), px(oy)), size(px(w), px(h))), ink.flash.with_alpha(BOLT_SKY_ALPHA * flash).hsla()));
    let mut x = ox + w * (BOLT_X.0 + rand(strike, 1) * BOLT_X.1);
    let mut y = oy + h * BOLT_TOP;
    let mut b = PathBuilder::stroke(px(BOLT_STROKE_PX));
    b.move_to(point(px(x), px(y)));
    // Channels past the particle channels pick the bolt's segments.
    const SEGMENT_CHANNEL: u32 = 10;
    for k in 0..BOLT_SEGMENTS {
        x += (rand(strike, SEGMENT_CHANNEL + k) - 0.5) * BOLT_JITTER_PX;
        y += h * BOLT_SEGMENT_H;
        b.line_to(point(px(x), px(y)));
    }
    if let Ok(path) = b.build() {
        window.paint_path(path, ink.bolt.with_alpha(BOLT_ALPHA * flash).hsla());
    }
}

/// A cloud placed relative to the celestial anchor: `(bob phase, dx, dy,
/// size)` in art px.
fn anchored_cloud(window: &mut Window, anchor: (f32, f32), (phase, dx, dy, side): (f32, f32, f32, f32), s: f32, bob: impl Fn(f32) -> f32, color: Color) {
    cloud(window, anchor.0 + dx * s + bob(phase), anchor.1 + dy * s, side * s, color);
}

/// The animated sky for a condition, filling its parent.
fn scene(condition: Condition, day: bool, palette: &MandaraPalette, animate: bool, art_scale: f32) -> impl IntoElement {
    let (top, bottom) = sky(condition, day, palette);
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, cx| {
            let t = if animate { clock() } else { STILL_TIME_S };
            let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let area = (ox, oy, w, h);
            let s = art_scale;
            let ink = ink();
            window.with_content_mask(Some(ContentMask::rect(bounds)), |window| {
                let clouds = if day { ink.cloud_day } else { ink.cloud_night };
                let dark = if day { ink.dark_day } else { ink.dark_night };
                let bob = |i: f32| (t * BOB_RATE + i).sin() * BOB_PX;
                let drift = |i: f32, speed: f32| ox + (t * speed + i * w / DRIFT_SPACING) % (w + DRIFT_MARGIN_PX * 2.0 * s) - DRIFT_MARGIN_PX * s;
                let drifting = |window: &mut Window, (phase, speed, y, side): (f32, f32, f32, f32), color: Color| {
                    cloud(window, drift(phase, speed), oy + h * y, side * s, color);
                };
                // Celestial body sits upper-right, clear of the temperature text.
                let anchor = (ox + w * BODY_X_FRAC, oy + h * BODY_Y_FRAC);
                match condition {
                    Condition::Clear => {
                        if day {
                            sun(window, anchor.0, anchor.1, CLEAR_SUN_R_PX * s, t);
                        } else {
                            stars(window, area, t, CLEAR_STARS);
                            moon(window, anchor.0, anchor.1, CLEAR_MOON_R_PX * s, top, t);
                        }
                    }
                    Condition::PartlyCloudy => {
                        let (bx, by) = (anchor.0 + PARTLY_BODY_DX_PX * s, anchor.1 + PARTLY_BODY_DY_PX * s);
                        if day {
                            sun(window, bx, by, PARTLY_SUN_R_PX * s, t);
                        } else {
                            stars(window, area, t, PARTLY_STARS);
                            moon(window, bx, by, PARTLY_MOON_R_PX * s, top, t);
                        }
                        let (dx, dy, side) = PARTLY_CLOUD;
                        anchored_cloud(window, anchor, (0.0, dx, dy, side), s, bob, clouds.with_alpha(PARTLY_CLOUD_ALPHA));
                        drifting(window, PARTLY_DRIFT, clouds.with_alpha(PARTLY_DRIFT_ALPHA));
                    }
                    Condition::Cloudy | Condition::Fog => {
                        drifting(window, OVERCAST_DRIFT, dark.with_alpha(OVERCAST_DRIFT_ALPHA));
                        anchored_cloud(window, anchor, OVERCAST_BACK, s, bob, dark.with_alpha(OVERCAST_ALPHA));
                        anchored_cloud(window, anchor, OVERCAST_FRONT, s, bob, clouds.with_alpha(OVERCAST_ALPHA));
                        if condition == Condition::Fog {
                            fog(window, area, t);
                        }
                    }
                    Condition::Drizzle | Condition::Rain | Condition::Thunder => {
                        let heavy = condition != Condition::Drizzle;
                        precipitation(window, area, t, if heavy { RAIN_DROPS_HEAVY } else { RAIN_DROPS_LIGHT }, heavy);
                        let tone = if condition == Condition::Thunder { ink.thunder } else { dark };
                        drifting(window, RAIN_DRIFT, tone.with_alpha(RAIN_DRIFT_ALPHA));
                        anchored_cloud(window, anchor, RAIN_BACK, s, bob, tone.with_alpha(RAIN_CLOUD_ALPHA));
                        anchored_cloud(window, anchor, RAIN_FRONT, s, bob, tone.lighten(RAIN_FRONT_LIFT).with_alpha(RAIN_CLOUD_ALPHA));
                        if condition == Condition::Thunder {
                            lightning(window, area, t);
                        }
                    }
                    Condition::Snow => {
                        snow(window, area, t, SNOW_FLAKES);
                        let (dx, dy, side) = SNOW_CLOUD;
                        anchored_cloud(window, anchor, (0.0, dx, dy, side), s, bob, clouds.with_alpha(SNOW_CLOUD_ALPHA));
                    }
                }
            });
            if animate {
                schedule_frame(window, cx);
            }
        },
    )
    .absolute()
    .inset_0()
    .rounded(px(crate::style::radius(CARD_RADIUS_PX)))
    .bg(linear_gradient(ANGLE_DOWN_DEG, linear_color_stop(top.hsla(), 0.0), linear_color_stop(bottom.hsla(), 1.0)))
}

pub fn condition_icon(condition: Condition, day: bool) -> &'static str {
    match condition {
        Condition::Clear if day => "sun",
        Condition::Clear => "moon",
        Condition::PartlyCloudy if day => "cloud-sun",
        Condition::PartlyCloudy => "cloud-moon",
        Condition::Cloudy => "cloud",
        Condition::Fog => "fog",
        Condition::Drizzle | Condition::Rain => "rain",
        Condition::Snow => "snow",
        Condition::Thunder => "bolt",
    }
}

fn icon_color(condition: Condition, day: bool, palette: &MandaraPalette) -> Color {
    match condition {
        Condition::Clear | Condition::PartlyCloudy if day => palette.warning_amber,
        Condition::Thunder => palette.warning_amber,
        Condition::Drizzle | Condition::Rain => palette.primary,
        _ => palette.on_surface_variant,
    }
}

/// One shape per condition kind, kept on every surface (the poster's
/// day rows): a six-lobed cookie for clear skies and the header's
/// sunny badge, a four-lobed cookie for partly cloudy, a circle for
/// cloud, a pill for fog, an arch for wet, a flower for snow and a
/// deep cookie (a burst) for thunder. Pastel turns space the kinds
/// around the primary's hue.
const BADGE_SKY: BadgeFit = (gpui_m3::ShapeName::Cookie6, 0.6, 0.0);
const BADGE_CLEAR: BadgeFit = (gpui_m3::ShapeName::Cookie6, 0.52, 0.0);
const BADGE_PARTLY: BadgeFit = (gpui_m3::ShapeName::Cookie4, 0.58, 0.0);
const BADGE_CLOUDY: BadgeFit = (gpui_m3::ShapeName::Circle, 0.55, 0.0);
const BADGE_FOG: BadgeFit = (gpui_m3::ShapeName::Pill, 0.5, 0.0);
const BADGE_WET: BadgeFit = (gpui_m3::ShapeName::Arch, 0.5, 0.05);
const BADGE_SNOW: BadgeFit = (gpui_m3::ShapeName::Flower, 0.52, 0.0);
const BADGE_THUNDER: BadgeFit = (gpui_m3::ShapeName::Cookie6, 0.5, 0.0);
const TURN_CLEAR: u32 = 40;
const TURN_PARTLY: u32 = 90;
const TURN_CLOUDY: u32 = 180;
const TURN_FOG: u32 = 225;
const TURN_DRIZZLE: u32 = 260;
const TURN_RAIN: u32 = 300;
const TURN_SNOW: u32 = 150;
const TURN_THUNDER: u32 = 20;
const TURN_WIND: u32 = 180;

/// `(fit, pastel turn)` for a condition's badge.
fn condition_badge(condition: Condition) -> (BadgeFit, u32) {
    match condition {
        Condition::Clear => (BADGE_CLEAR, TURN_CLEAR),
        Condition::PartlyCloudy => (BADGE_PARTLY, TURN_PARTLY),
        Condition::Cloudy => (BADGE_CLOUDY, TURN_CLOUDY),
        Condition::Fog => (BADGE_FOG, TURN_FOG),
        Condition::Drizzle => (BADGE_WET, TURN_DRIZZLE),
        Condition::Rain => (BADGE_WET, TURN_RAIN),
        Condition::Snow => (BADGE_SNOW, TURN_SNOW),
        Condition::Thunder => (BADGE_THUNDER, TURN_THUNDER),
    }
}

/// The sub-row tick's colour: the scene ink that names the condition
/// (the sun's warm, the moon's pale, rain's drop blue), so the tick
/// reads as the sky's own accent in both themes.
fn tick_color(condition: Condition, day: bool) -> Color {
    let ink = ink();
    match condition {
        Condition::Clear | Condition::PartlyCloudy => {
            if day {
                ink.sun_warm
            } else {
                ink.moon
            }
        }
        Condition::Cloudy | Condition::Fog => {
            if day {
                ink.cloud_day
            } else {
                ink.cloud_night
            }
        }
        Condition::Drizzle | Condition::Rain => ink.drop,
        Condition::Snow => ink.white,
        Condition::Thunder => ink.bolt,
    }
}

/// A Celsius reading as a compact `23°` in the user's units.
fn deg(units: Units, celsius: f32) -> SharedString {
    units.format_degrees(celsius).into()
}

/// A km/h wind speed in the user's units: how it is written, and the number
/// in it, rounded as temperatures are.
pub(crate) fn wind_parts(units: Units, kmh: f32, unit: WindUnit) -> (&'static str, String) {
    let (speed, _) = unit.convert(kmh).unwrap_or_else(|| units.speed(kmh));
    let written = match (unit, units) {
        (WindUnit::MetersPerSecond, _) => tk("{speed} m/s"),
        (WindUnit::Knots, _) => tk("{speed} kn"),
        (WindUnit::Auto, Units::Metric) => tk("{speed} km/h"),
        (WindUnit::Auto, Units::Imperial) => tk("{speed} mph"),
    };
    (written, (speed.round() as i32).to_string())
}

fn wind(units: Units, kmh: f32, unit: WindUnit) -> String {
    let (written, speed) = wind_parts(units, kmh, unit);
    mandara_i18n::tf(written, &[("speed", &speed)])
}

fn weekday(date: &str, index: usize) -> String {
    if index == 0 {
        return mandara_i18n::t("Today").into();
    }
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").map(|d| crate::widgets::clock::localized(&d, "%a")).unwrap_or_else(|_| date.to_string())
}

fn precip_text(pct: u8) -> Option<SharedString> {
    (pct >= PRECIP_SHOWN_PCT).then(|| ltr_value(format!("{pct}%").into()))
}

/// A numeric readout kept left to right inside a right-to-left sentence
/// (a no-op in left-to-right languages).
fn ltr_value(s: SharedString) -> SharedString {
    SharedString::from(ltr_isolate(&s))
}

struct HourLabels {
    time: SharedString,
    temp: SharedString,
    precip: Option<SharedString>,
}

struct DayLabels {
    weekday: SharedString,
    precip: Option<SharedString>,
    min: SharedString,
    max: SharedString,
}

/// Everything the weather views print, formatted once per weather update,
/// units / language / config change — the scene re-renders its view at
/// 30 fps, which must not re-format (or re-parse dates) every frame.
struct Labels {
    key: (i64, Lang),
    /// The config the labels were formatted for. Weak: it holds the
    /// allocation (so its address is never reused) but not the settings,
    /// which a hidden view kept alive after every reload.
    config: std::sync::Weak<ShellConfig>,
    animate: bool,
    place: SharedString,
    /// The poster header's sub-line: the place and when it was fetched
    /// (the fetch clock time, truthful without a ticking age).
    header_sub: SharedString,
    temp: SharedString,
    hi_lo: Option<SharedString>,
    /// The poster sub-row sentence: feels-like, humidity and the next
    /// sun event as one line (the old stat tiles' facts, distributed).
    sentence: SharedString,
    /// The sidebar sky's sub-row sentence: feels-like and humidity only
    /// (the sun event stays on the panel).
    sidebar_sentence: SharedString,
    wind: SharedString,
    /// The strip's spotlight: the wettest of the panel's hours. Empty
    /// when the forecast carries no hours (the strip is then absent).
    strip_eyebrow: SharedString,
    strip_pct: SharedString,
    strip_pill: SharedString,
    strip_bad: bool,
    hours: Vec<HourLabels>,
    days: Vec<DayLabels>,
}

type SharedLabels = Rc<RefCell<Option<Labels>>>;

/// The labels for `w` under `cfg`, rebuilt only when either changed.
fn labels<'a>(cache: &'a mut Option<Labels>, w: &Weather, cfg: &Arc<ShellConfig>) -> &'a Labels {
    let key = (w.fetched_at, mandara_i18n::language());
    if cache.as_ref().is_none_or(|l| l.key != key || !std::ptr::eq(l.config.as_ptr(), Arc::as_ptr(cfg))) {
        *cache = Some(build_labels(key, w, cfg));
    }
    cache.get_or_insert_with(|| build_labels(key, w, cfg))
}

/// Format one bounded forecast for the current units, language and weather snapshot.
fn build_labels(key: (i64, Lang), w: &Weather, cfg: &Arc<ShellConfig>) -> Labels {
    let units = cfg.units();
    let hours = w
        .hours
        .iter()
        .take(PANEL_HOURS.max(SIDEBAR_HOURS))
        .enumerate()
        .map(|(i, h)| HourLabels {
            // "Now" is a word and keeps the sentence's direction; an hour is
            // a number and stays left to right.
            time: if i == 0 { mandara_i18n::t("Now").into() } else { ltr_value(format!("{:02}", h.hour).into()) },
            temp: ltr_value(deg(units, h.temp)),
            precip: precip_text(h.precip),
        })
        .collect();
    let days = w
        .days
        .iter()
        .enumerate()
        .map(|(i, d)| DayLabels { weekday: weekday(&d.date, i).into(), precip: precip_text(d.precip), min: ltr_value(deg(units, d.min)), max: ltr_value(deg(units, d.max)) })
        .collect();
    let place = location_name(cfg);
    let checked = if w.fetched_at > 0 {
        chrono::DateTime::from_timestamp(w.fetched_at, 0).map_or_else(String::new, |t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
    } else {
        String::new()
    };
    let header_sub: SharedString = if checked.is_empty() {
        place.clone().into()
    } else {
        mandara_i18n::tf("{place} · checked {time}", &[("place", &place), ("time", &checked)]).into()
    };
    let sun_time = ltr_value((if w.is_day { w.sunset.clone() } else { w.sunrise.clone() }).into());
    let sun_word = if w.is_day { mandara_i18n::t("Sunset") } else { mandara_i18n::t("Sunrise") };
    let feels = ltr_value(deg(units, w.feels_like));
    let humidity = ltr_value(format!("{}%", w.humidity).into());
    // Each reading is isolated; the template's own words order the line.
    let sentence: SharedString = mandara_i18n::tf("Feels like {feels} · Humidity {humidity} · {sun} {time}", &[("feels", &feels), ("humidity", &humidity), ("sun", &sun_word), ("time", &sun_time)]).into();
    let sidebar_sentence: SharedString = mandara_i18n::tf("Feels like {feels} · Humidity {humidity}", &[("feels", &feels), ("humidity", &humidity)]).into();
    // The wettest hour in the panel's strip range (`max_by_key` keeps
    // the last peak on a tie: the hour by which it has arrived).
    let (strip_eyebrow, strip_pct, strip_pill, strip_bad): (SharedString, SharedString, SharedString, bool) = match w.hours.iter().take(PANEL_HOURS).max_by_key(|h| h.precip) {
        Some(peak) => {
            let time = format!("{:02}:00", peak.hour);
            let chance = match peak.condition {
                Condition::Snow => mandara_i18n::t("Snow chance"),
                Condition::Drizzle | Condition::Rain | Condition::Thunder => mandara_i18n::t("Rain chance"),
                _ => mandara_i18n::t("Precipitation chance"),
            };
            let temp = ltr_value(deg(units, peak.temp));
            (
                mandara_i18n::tf("{chance} · peak {time}", &[("chance", &chance), ("time", &time)]).into(),
                ltr_value(format!("{}%", peak.precip).into()),
                mandara_i18n::tf("{time} · {temp}", &[("time", &time), ("temp", &temp)]).into(),
                peak.condition == Condition::Thunder,
            )
        }
        None => (SharedString::default(), SharedString::default(), SharedString::default(), false),
    };
    Labels {
        key,
        config: Arc::downgrade(cfg),
        animate: !cfg.motion.reduced(mandara_core::spring::system_reduced_motion()) && cfg.plugins.setting(ID, "animate", true),
        place: place.into(),
        header_sub,
        temp: ltr_value(deg(units, w.temp)),
        // Each reading is isolated; the template's own words order the line.
        hi_lo: w.days.first().map(|d| {
            mandara_i18n::tf("H {high}  L {low}", &[("high", &ltr_value(deg(units, d.max))), ("low", &ltr_value(deg(units, d.min)))]).into()
        }),
        sentence,
        sidebar_sentence,
        wind: wind(units, w.wind, cfg.weather.wind_unit).into(),
        strip_eyebrow,
        strip_pct,
        strip_pill,
        strip_bad,
        hours,
        days,
    }
}

/// Opens Studio on every weather setting (place, units, refresh, bar).
fn open_weather_settings(cx: &mut App) {
    crate::state::open_studio_at(Some(format!("search/{}", mandara_i18n::t("Weather"))), cx);
}

/// A flat tonal card: the current card design's corners over one palette
/// fill (no gradient sheen), so nested blocks read as tone, not lines.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS_PX), Fill(fill, None), Vec::new(), palette)
}

/// The hero's ink over the animated sky: white in both themes, the art being
/// its own surface.
fn hero_ink() -> Color {
    Color::from_rgba8(255, 255, 255, 255)
}

/// The dark scrim behind the hero's settings action.
fn hero_scrim() -> Color {
    Color::from_rgba8(0, 0, 0, 255).with_alpha(SETTINGS_BUTTON_BG)
}

/// A bare shape of one fill (the strip's cropped sunny shape), drawn
/// from the shared core outline.
fn shape_div(shape: gpui_m3::ShapeName, side: f32, fill: Color) -> Div {
    div()
        .relative()
        .size(px(side))
        .flex_none()
        .child(
            canvas(
                move |_, _, _| {},
                move |b, _, window, _| {
                    gpui_m3::Morph::still(shape).paint(b, fill.hsla(), window);
                },
            )
            .absolute()
            .inset_0(),
        )
}

/// The poster header row: a sunny shape badge with the condition glyph,
/// the mono eyebrow and its sub-line, and the settings action. On the
/// sky (`on_sky`) the ink is the hero's white over its scrim button;
/// on the panel surface it is the palette's tonal pair.
fn poster_header(glyph: &'static str, subline: SharedString, mono: &SharedString, palette: &MandaraPalette, on_sky: bool, settings_id: &'static str) -> Div {
    let (eyebrow_ink, sub_ink, action_ink, action_bg) = if on_sky {
        (hero_ink().with_alpha(SKY_EYEBROW_ALPHA), hero_ink().with_alpha(SKY_SUB_ALPHA), hero_ink(), hero_scrim())
    } else {
        (palette.on_surface_variant, palette.on_surface_variant, palette.on_surface_variant, palette.surface_container_high)
    };
    div()
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(shape_badge(glyph, SKY_HEADER_BADGE_PX, BADGE_SKY, 0, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .text_start()
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(eyebrow_ink.hsla())
                        .child(mandara_i18n::t("Weather").to_uppercase()),
                )
                .child(div().text_size(px(text::BODY_S)).text_color(sub_ink.hsla()).whitespace_nowrap().truncate().child(subline)),
        )
        .child(icon_button(settings_id, "sliders", SKY_ACTION_PX, action_ink, Some(action_bg), |_, cx| open_weather_settings(cx)))
}

/// The sky card: the animated sky with the header over it,
/// the temperature as the giant figure with the condition as a light
/// pill at its baseline (the pill drops under the temperature when a
/// long label in some language will not fit beside it — numbers that
/// carry identity are never truncated), and the sub-row: the condition
/// tick, feels/humidity/sun as one sentence, today's high/low as the
/// mono figure at the right.
fn sky_section(w: &Weather, l: &Labels, palette: &MandaraPalette, mono: &SharedString, display: &SharedString) -> Div {
    let ink = hero_ink();
    let glyph = condition_icon(w.condition, w.is_day);
    div()
        .relative()
        .overflow_hidden()
        .rounded(px(crate::style::radius(CARD_RADIUS_PX)))
        .child(scene(w.condition, w.is_day, palette, l.animate, SKY_ART_SCALE))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(SKY_TOP_SCRIM_H_PX))
                .bg(linear_gradient(
                    ANGLE_DOWN_DEG,
                    linear_color_stop(Color::from_rgba8(0, 0, 0, 255).with_alpha(SKY_TOP_SCRIM_ALPHA).hsla(), 0.0),
                    linear_color_stop(Color::from_rgba8(0, 0, 0, 255).with_alpha(0.0).hsla(), 1.0),
                )),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(SKY_BOTTOM_SCRIM_H_PX))
                .bg(linear_gradient(
                    ANGLE_DOWN_DEG,
                    linear_color_stop(Color::from_rgba8(0, 0, 0, 255).with_alpha(0.0).hsla(), 0.0),
                    linear_color_stop(Color::from_rgba8(0, 0, 0, 255).with_alpha(SKY_BOTTOM_SCRIM_ALPHA).hsla(), 1.0),
                )),
        )
        .child(
            div()
                .relative()
                .px(px(SKY_INSET_X_PX))
                .pt(px(SKY_INSET_X_PX))
                .pb(px(SKY_PAD_BOTTOM_PX))
                .flex()
                .flex_col()
                .gap(px(SKY_GAP_PX))
                .child(poster_header(glyph, l.header_sub.clone(), mono, palette, true, SETTINGS_ID_PANEL))
                .child(
                    div()
                        .h(px(EYEBROW_H_PX))
                        .flex_none()
                        .flex()
                        .items_center()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ink.with_alpha(SKY_EYEBROW_ALPHA).hsla())
                        .child(mandara_i18n::t("Current conditions").to_uppercase()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_end()
                        .gap(px(tokens::MD))
                        .child(
                            div()
                                .flex_none()
                                .font_family(display.clone())
                                .text_size(px(PANEL_TEMP_PX))
                                .line_height(px(PANEL_TEMP_PX * TEMP_LEADING))
                                .font_weight(FontWeight::BLACK)
                                .font_features(tabular_nums())
                                .text_color(ink.hsla())
                                .child(l.temp.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(tokens::SM))
                                .h(px(COND_PILL_H_PX))
                                .px(px(COND_PILL_PAD_X_PX))
                                .rounded_full()
                                .bg(ink.with_alpha(COND_PILL_BG_ALPHA).hsla())
                                .child(icon(glyph, COND_PILL_ICON_PX, on_pastel()))
                                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::SEMIBOLD).text_color(on_pastel().hsla()).child(w.condition.label())),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(tick_color(w.condition, w.is_day).hsla()))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_size(px(text::BODY_S))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ink.with_alpha(SKY_SENTENCE_ALPHA).hsla())
                                .child(l.sentence.clone()),
                        )
                        .when_some(l.hi_lo.clone(), |el, hl| {
                            el.child(
                                div()
                                    .flex_none()
                                    .font_family(mono.clone())
                                    .text_size(px(text::CAPTION))
                                    .font_weight(FontWeight::BOLD)
                                    .font_features(tabular_nums())
                                    .text_color(ink.with_alpha(SKY_HL_ALPHA).hsla())
                                    .child(hl.to_uppercase()),
                            )
                        }),
                ),
        )
}

/// The primary strip: the wettest of the panel's next hours — its
/// percentage big, a dark pill naming its hour and temperature, wind
/// at the right over the cropped sunny shape. Coral while the peak
/// hour itself thunders (CI's failed-strip coral), primary otherwise.
/// The peak hour also appears in the hourly row below: the one
/// sanctioned duplication, as in Fetch and CI.
fn strip_section(l: &Labels, palette: &MandaraPalette, mono: &SharedString, display: &SharedString) -> Option<Div> {
    if l.strip_pct.is_empty() {
        return None;
    }
    let (fill, ink) = if l.strip_bad {
        let hue = palette.urgent_coral.hue();
        (Color::oklch(STRIP_BAD_L, STRIP_BAD_C, hue), Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_INK_C, hue))
    } else {
        (palette.primary, palette.on_primary)
    };
    let (pill_fill, pill_ink) = if l.strip_bad { (ink, fill) } else { (palette.on_primary, palette.primary) };
    let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
    let main = div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(STRIP_EYEBROW_H_PX))
                .flex_none()
                .flex()
                .items_center()
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(on_tint.hsla())
                .child(l.strip_eyebrow.to_uppercase()),
        )
        .child(
            div()
                .mt(px(STRIP_EYEBROW_GAP_PX))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(tokens::MD))
                .child(
                    div()
                        .flex_none()
                        .font_family(display.clone())
                        .text_size(px(STRIP_BIG_PX))
                        .line_height(px(STRIP_BIG_ROW_H_PX))
                        .font_weight(FontWeight::BLACK)
                        .font_features(tabular_nums())
                        .text_color(ink.hsla())
                        .child(l.strip_pct.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .rounded_full()
                        .bg(pill_fill.hsla())
                        .px(px(STRIP_PILL_PAD_X_PX))
                        .py(px(tokens::SM))
                        .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::SEMIBOLD).text_color(pill_ink.hsla()).child(l.strip_pill.clone())),
                ),
        );
    let side = div()
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(tokens::SM))
                .child(shape_badge("wind", STRIP_SIDE_BADGE_PX, BADGE_CLEAR, TURN_WIND, palette))
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(on_tint.hsla())
                        .child(mandara_i18n::t("Wind").to_uppercase()),
                ),
        )
        .child(
            div()
                .mt(px(STRIP_SIDE_GAP_PX))
                .h(px(STRIP_SIDE_BIG_H_PX))
                .flex()
                .items_center()
                .font_family(display.clone())
                .text_size(px(STRIP_SIDE_BIG_PX))
                .line_height(px(STRIP_SIDE_BIG_H_PX))
                .font_weight(FontWeight::BLACK)
                .font_features(tabular_nums())
                .text_color(ink.hsla())
                .child(l.wind.clone()),
        );
    Some(
        div()
            .relative()
            .overflow_hidden()
            .flex_none()
            .rounded(px(crate::style::radius(STRIP_RADIUS_PX)))
            .bg(fill.hsla())
            .child(
                shape_div(gpui_m3::ShapeName::Cookie6, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                    .absolute()
                    .right(px(-STRIP_SUNNY_BLEED_PX))
                    .top(px(-STRIP_SUNNY_BLEED_PX)),
            )
            .child(div().relative().flex().items_center().gap(px(tokens::MD)).p(px(STRIP_PAD_PX)).child(main).child(side)),
    )
}

/// A section eyebrow row: the mono label at the left, a figure at the
/// right (how many hours, how many days).
fn section_head(left: String, right: String, mono: &SharedString, palette: &MandaraPalette) -> Div {
    div()
        .h(px(EYEBROW_H_PX))
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(left.to_uppercase()),
        )
        .child(
            div()
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .font_features(tabular_nums())
                .text_color(palette.on_surface_variant.hsla())
                .child(ltr_isolate(&right)),
        )
}

/// Fetches fresh weather now (the `weather refresh` command's action).
fn refresh_weather(cx: &mut App) {
    let Some(service) = hub(cx).read(cx).weather_service.clone() else {
        return;
    };
    drop(service.request(WeatherCommand::Refresh));
}

/// The poster footer: the data line at the left (the real refresh
/// setting, like CI's rate-limit note) and the Refresh pill.
fn panel_footer(refresh_minutes: u32, palette: &MandaraPalette, mono: &SharedString) -> Div {
    let minutes = refresh_minutes.to_string();
    let hint = mandara_i18n::tf("Open-Meteo · every {minutes} min", &[("minutes", &minutes)]);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(tokens::MD))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .line_height(gpui::relative(FOOTER_HINT_LEADING))
                .text_color(palette.on_surface_variant.hsla())
                .child(crate::bidi::paragraph(hint)),
        )
        .child(pill_button("weather-panel-refresh", Some("refresh"), mandara_i18n::t("Refresh"), palette.on_surface, palette, |_, cx| refresh_weather(cx)))
}

/// The sidebar hero: the animated sky as a card in the panel sky's
/// anatomy, compressed to sidebar height — the badge header (place and
/// checked time), the temperature figure with its condition pill, and
/// the sub-row (the feels/humidity sentence, today's range at the
/// right). Legibility scrims keep the ink readable over the art, as on
/// the panel sky.
fn hero(settings_id: &'static str, w: &Weather, l: &Labels, palette: &MandaraPalette, display: SharedString, mono: &SharedString) -> AnyElement {
    let ink = hero_ink();
    let glyph = condition_icon(w.condition, w.is_day);
    div()
        .relative()
        .w_full()
        .rounded(px(crate::style::radius(CARD_RADIUS_PX)))
        .overflow_hidden()
        .child(scene(w.condition, w.is_day, palette, l.animate, SKY_ART_SCALE))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(SKY_TOP_SCRIM_H_PX))
                .bg(linear_gradient(
                    ANGLE_DOWN_DEG,
                    linear_color_stop(Color::from_rgba8(0, 0, 0, 255).with_alpha(SKY_TOP_SCRIM_ALPHA).hsla(), 0.0),
                    linear_color_stop(Color::from_rgba8(0, 0, 0, 255).with_alpha(0.0).hsla(), 1.0),
                )),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .right_0()
                .h(px(SKY_BOTTOM_SCRIM_H_PX))
                .bg(linear_gradient(
                    ANGLE_DOWN_DEG,
                    linear_color_stop(Color::from_rgba8(0, 0, 0, 255).with_alpha(0.0).hsla(), 0.0),
                    linear_color_stop(Color::from_rgba8(0, 0, 0, 255).with_alpha(SKY_BOTTOM_SCRIM_ALPHA).hsla(), 1.0),
                )),
        )
        .child(
            div()
                .relative()
                .px(px(SKY_INSET_X_PX))
                .pt(px(SKY_INSET_X_PX))
                .pb(px(SKY_PAD_BOTTOM_PX))
                .flex()
                .flex_col()
                .gap(px(SKY_GAP_PX))
                .child(poster_header(glyph, l.header_sub.clone(), mono, palette, true, settings_id))
                .child(
                    div()
                        .h(px(EYEBROW_H_PX))
                        .flex_none()
                        .flex()
                        .items_center()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ink.with_alpha(SKY_EYEBROW_ALPHA).hsla())
                        .child(mandara_i18n::t("Current conditions").to_uppercase()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(tokens::MD))
                        .child(
                            div()
                                .flex_none()
                                .font_family(display)
                                .text_size(px(SIDEBAR_TEMP_PX))
                                .line_height(px(SIDEBAR_TEMP_PX * TEMP_LEADING))
                                .font_weight(FontWeight::BLACK)
                                .font_features(tabular_nums())
                                .text_color(ink.hsla())
                                .child(l.temp.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(tokens::SM))
                                .h(px(COND_PILL_H_PX))
                                .px(px(COND_PILL_PAD_X_PX))
                                .rounded_full()
                                .bg(ink.with_alpha(COND_PILL_BG_ALPHA).hsla())
                                .flex_none()
                                .child(icon(glyph, COND_PILL_ICON_PX, on_pastel()))
                                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::SEMIBOLD).text_color(on_pastel().hsla()).child(w.condition.label())),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(tick_color(w.condition, w.is_day).hsla()))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_size(px(text::BODY_S))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ink.with_alpha(SKY_SENTENCE_ALPHA).hsla())
                                .child(l.sidebar_sentence.clone()),
                        )
                        .when_some(l.hi_lo.clone(), |el, hl| {
                            el.child(
                                div()
                                    .flex_none()
                                    .font_family(mono.clone())
                                    .text_size(px(text::CAPTION))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(ink.with_alpha(SKY_HL_ALPHA).hsla())
                                    .child(hl.to_uppercase()),
                            )
                        }),
                ),
        )
        .into_any_element()
}

/// The next hours as equal columns; the hour in progress is the one
/// filled primary-pastel column (the poster's selection fill, with the
/// dark on-pastel ink), so the row has one clear starting point. The
/// precipitation line is reserved only when some hour needs it.
fn hourly(hours: &[Hour], labels: &[HourLabels], count: usize, palette: &MandaraPalette) -> impl IntoElement {
    let wet = labels.iter().take(count).any(|l| l.precip.is_some());
    let accent = readable(palette.primary, palette);
    div().row().w_full().gap(px(HOUR_GAP_PX)).children(hours.iter().zip(labels).take(count).enumerate().map(move |(i, (h, l))| {
        let now = i == 0;
        let now_ink = on_pastel();
        let time_ink = if now { now_ink } else { palette.on_surface_variant };
        let precip_ink = if now { now_ink.with_alpha(NOW_PRECIP_ALPHA) } else { accent };
        div()
            .flex_1()
            .min_w(px(0.0))
            .px(px(HOUR_PAD_X_PX))
            .py(px(HOUR_PAD_Y_PX))
            .rounded(px(crate::style::radius(INNER_RADIUS_PX)))
            .when(now, |el| el.bg(pastel(palette, 0).hsla()))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(HOUR_INNER_GAP_PX))
            .child(div().text_size(px(text::LABEL)).text_color(time_ink.hsla()).font_features(tabular_nums()).child(l.time.clone()))
            .child(icon(condition_icon(h.condition, h.is_day), HOUR_ICON_PX, if now { now_ink } else { icon_color(h.condition, h.is_day, palette) }))
            .child(
                div()
                    .text_size(px(text::BODY_S))
                    .font_weight(FontWeight::MEDIUM)
                    .font_features(tabular_nums())
                    .when(now, |el| el.text_color(now_ink.hsla()))
                    .child(l.temp.clone()),
            )
            .when(wet, |el| {
                el.child(div().h(px(PRECIP_LINE_H_PX)).text_size(px(PRECIP_TEXT_PX)).text_color(precip_ink.hsla()).children(l.precip.clone()))
            })
    }))
}

/// 5-day pill rows with a temperature-range bar on a shared week scale,
/// the fill blended cool → warm in OKLCH along the reading direction.
/// One pastel shape badge per condition kind; today's row keeps its
/// tonal highlight (rows are display, not a selection).
fn daily(days: &[Day], labels: &[DayLabels], palette: &MandaraPalette) -> impl IntoElement {
    let lo = days.iter().map(|d| d.min).fold(f32::INFINITY, f32::min);
    let hi = days.iter().map(|d| d.max).fold(f32::NEG_INFINITY, f32::max);
    let span = (hi - lo).max(1.0);
    let cool = palette.primary;
    let warm = palette.warning_amber;
    let track = palette.on_surface.with_alpha(RANGE_TRACK_ALPHA);
    let accent = readable(palette.primary, palette);
    let angle = if crate::bidi::rtl() { ANGLE_LEFT_DEG } else { ANGLE_RIGHT_DEG };
    div()
        .flex()
        .flex_col()
        .gap(px(DAY_ROW_GAP_PX))
        .children(days.iter().zip(labels).enumerate().map(move |(i, (d, l))| {
            let (a, b) = ((d.min - lo) / span, (d.max - lo) / span);
            let today = i == 0;
            let (fit, turn) = condition_badge(d.condition);
            let row_fill = if today { palette.surface_container_high } else { palette.surface_container_low };
            div()
                .h(px(DAY_H_PX))
                .px(px(DAY_PAD_X_PX))
                .rounded_full()
                .when(today, |el| el.rounded(px(crate::style::radius(DAY_TODAY_RADIUS_PX))))
                .bg(row_fill.hsla())
                .row()
                .items_center()
                .gap(px(DAY_COL_GAP_PX))
                .child(
                    div()
                        .w(px(DAY_NAME_W_PX))
                        .truncate()
                        .text_size(px(text::BODY_S))
                        .font_weight(if today { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                        .child(l.weekday.clone()),
                )
                .child(shape_badge(condition_icon(d.condition, true), DAY_BADGE_PX, fit, turn, palette))
                .child(div().w(px(DAY_PRECIP_W_PX)).text_size(px(DAY_PRECIP_TEXT_PX)).text_color(accent.hsla()).children(l.precip.clone()))
                .child(
                    div()
                        .w(px(DAY_TEMP_W_PX))
                        .text_end()
                        .text_size(px(text::BODY_S))
                        .text_color(palette.on_surface_variant.hsla())
                        .font_features(tabular_nums())
                        .child(l.min.clone()),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w(px(0.0))
                        .h(px(RANGE_TRACK_H_PX))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(track.hsla())
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .inset_start(gpui::relative(a))
                                .w(gpui::relative((b - a).max(RANGE_MIN_FRAC)))
                                .rounded_full()
                                .bg(linear_gradient(angle, linear_color_stop(cool.mix(warm, a).hsla(), 0.0), linear_color_stop(cool.mix(warm, b).hsla(), 1.0))),
                        ),
                )
                .child(div().w(px(DAY_TEMP_W_PX)).text_end().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).font_features(tabular_nums()).child(l.max.clone()))
        }))
}

/// The waiting / error state's glyph, title and hint: what is
/// happening and where.
fn placeholder_text(state: &WeatherState, place: SharedString) -> (&'static str, SharedString, SharedString) {
    if state.loading {
        ("cloud", mandara_i18n::t("Fetching the weather…").into(), place)
    } else {
        let hint = state.error.as_deref().map_or_else(|| SharedString::from(mandara_i18n::t("Weather unavailable")), |e| mandara_i18n::tr(e).into());
        ("alert", mandara_i18n::t("Weather").into(), hint)
    }
}

/// The sidebar's designed waiting / error state: the poster header over
/// the shared ringed empty state on its tonal card. The header's
/// sub-line carries the place, so the empty state's hint (the place
/// again, in the panel's placeholder) is dropped here.
fn placeholder(state: &WeatherState, palette: &MandaraPalette, height: f32, place: SharedString, settings_id: &'static str, mono: &SharedString) -> AnyElement {
    let (glyph, title, _) = placeholder_text(state, place.clone());
    div()
        .w_full()
        .rounded(px(crate::style::radius(CARD_RADIUS_PX)))
        .bg(palette.surface_container_low.hsla())
        .px(px(tokens::LG))
        .py(px(tokens::MD))
        .flex()
        .flex_col()
        .gap(px(tokens::MD))
        .child(poster_header(glyph, place, mono, palette, false, settings_id))
        .child(empty_state(glyph, title, "", height, palette))
        .into_any_element()
}

/// The panel's no-data state: the poster header over the panel surface
/// (no sky to ground it in), then the ringed empty state and the
/// footer, whose Refresh pill is the retry.
fn panel_empty(state: &WeatherState, palette: &MandaraPalette, mono: &SharedString, place: SharedString, refresh_minutes: u32) -> Div {
    let (glyph, title, hint) = placeholder_text(state, place.clone());
    div()
        .flex()
        .flex_col()
        .gap(px(tokens::MD))
        .child(poster_header(glyph, place, mono, palette, false, SETTINGS_ID_PANEL))
        .child(empty_state(glyph, title, hint, PANEL_EMPTY_H_PX, palette))
        .child(panel_footer(refresh_minutes, palette, mono))
}

pub fn register(r: &mut PluginRegistry) {
    r.register(
        PluginManifest::builtin(ID, mandara_i18n::tk("Weather"), mandara_i18n::tk("Animated current conditions, hourly and 5-day forecast"), Some(Zone::Right)),
        |window, cx, panel_cx| {
            let cache: SharedLabels = Rc::default();
            let bar_cache = cache.clone();
            let bar = domain_view(Domains::WEATHER,
                None,
                move |palette, _, cx| {
                    let cx: &App = cx;
                    let Some(w) = hub(cx).read(cx).weather.weather.as_ref() else {
                        return div().flex().items_center().child(icon("cloud", crate::style::bar_icon(CHIP_ICON_PX), palette.on_surface_variant)).into_any_element();
                    };
                    let cfg = config(cx).read(cx).snapshot();
                    let mut cache = bar_cache.borrow_mut();
                    let l = labels(&mut cache, w, &cfg);
                    div()
                        .row()
                        .items_center()
                        .gap(px(CHIP_GAP_PX))
                        .child(icon(condition_icon(w.condition, w.is_day), crate::style::bar_icon(CHIP_ICON_PX), icon_color(w.condition, w.is_day, palette)))
                        .child(div().font_features(tabular_nums()).child(l.temp.clone()))
                        .when_some(l.hi_lo.clone().filter(|_| cfg.weather.show_high_low_in_bar), |el, hl| {
                            el.child(div().font_features(tabular_nums()).text_color(palette.on_surface_variant.hsla()).child(hl))
                        })
                        .when(cfg.weather.show_location_in_bar, |el| el.child(div().text_color(palette.on_surface_variant.hsla()).child(l.place.clone())))
                        .into_any_element()
                },
                window,
                cx,
            );
            let pcx: PanelCx = panel_cx.clone();
            let panel_cache = cache.clone();
            // The panel is as tall as what it shows (measured each frame).
            let panel_size = Rc::new(Cell::new(size(px(PANEL_W_PX), px(PANEL_H_PX))));
            let measured = panel_size.clone();
            let panel = domain_view(Domains::WEATHER,
                None,
                move |palette, _, cx| {
                    let cx: &App = cx;
                    let state = &hub(cx).read(cx).weather;
                    let cfg = config(cx).read(cx).snapshot();
                    let place: SharedString = location_name(&cfg).into();
                    let fit = measured.clone();
                    let probe = canvas(
                        move |b, _, _| {
                            let h = f32::from(b.size.height);
                            if (f32::from(fit.get().height) - h).abs() > SIZE_EPSILON_PX {
                                fit.set(size(px(PANEL_W_PX), px(h)));
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full();
                    // Every block carries the panel padding itself, so
                    // the sky card's sides align with the strip below.
                    let mut col = div().relative().flex().flex_col().gap(px(tokens::MD)).child(probe);
                    match &state.weather {
                        Some(w) => {
                            let mut cache = panel_cache.borrow_mut();
                            let l = labels(&mut cache, w, &cfg);
                            let display = fonts(cx).display.clone();
                            let mono = fonts(cx).mono.clone();
                            let hours_shown = w.hours.len().min(PANEL_HOURS).to_string();
                            let days_shown = w.days.len().to_string();
                            let mut body = div().flex().flex_col().gap(px(tokens::MD)).px(px(tokens::LG)).pb(px(tokens::LG));
                            if let Some(strip) = strip_section(l, palette, &mono, &display) {
                                body = body.child(reveal(&pcx, REVEAL_STRIP, strip));
                            }
                            body = body
                                .child(reveal(
                                    &pcx,
                                    REVEAL_HOURLY,
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(tokens::SM))
                                        .child(section_head(mandara_i18n::t("Next hours").into(), mandara_i18n::tf("{count} hours", &[("count", &hours_shown)]), &mono, palette))
                                        .child(hourly(&w.hours, &l.hours, PANEL_HOURS, palette)),
                                ))
                                .child(reveal(
                                    &pcx,
                                    REVEAL_DAILY,
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(tokens::SM))
                                        .child(section_head(mandara_i18n::t("5-day forecast").into(), mandara_i18n::tf("{count} days", &[("count", &days_shown)]), &mono, palette))
                                        .child(daily(&w.days, &l.days, palette)),
                                ))
                                .child(reveal(&pcx, REVEAL_FOOTER, panel_footer(cfg.weather.refresh_minutes, palette, &mono)));
                            col = col
                                .child(div().px(px(tokens::LG)).pt(px(tokens::LG)).child(reveal(&pcx, REVEAL_SKY, sky_section(w, l, palette, &mono, &display))))
                                .child(body);
                        }
                        None => {
                            let mono = fonts(cx).mono.clone();
                            col = col.child(
                                div()
                                    .px(px(tokens::LG))
                                    .pt(px(tokens::LG))
                                    .pb(px(tokens::LG))
                                    .child(reveal(&pcx, REVEAL_SKY, panel_empty(state, palette, &mono, place, cfg.weather.refresh_minutes))),
                            );
                        }
                    }
                    div().size_full().child(col).into_any_element()
                },
                window,
                cx,
            );
            let side_cache = cache;
            let sidebar = domain_view(Domains::WEATHER,
                None,
                move |palette, _, cx| {
                    let cx: &App = cx;
                    let state = &hub(cx).read(cx).weather;
                    let cfg = config(cx).read(cx).snapshot();
                    let place: SharedString = location_name(&cfg).into();
                    let mono = fonts(cx).mono.clone();
                    match &state.weather {
                        Some(w) => {
                            let mut cache = side_cache.borrow_mut();
                            let l = labels(&mut cache, w, &cfg);
                            let display = fonts(cx).display.clone();
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(tokens::SM))
                                .child(hero(SETTINGS_ID_SIDEBAR, w, l, palette, display, &mono))
                                .child(tonal_card(palette.surface_container_low, palette).px(px(CARD_PAD_PX)).py(px(HOURLY_PAD_Y_PX)).child(hourly(&w.hours, &l.hours, SIDEBAR_HOURS, palette)))
                                .into_any_element()
                        }
                        None => placeholder(state, palette, SIDEBAR_PLACEHOLDER_H_PX, place, SETTINGS_ID_SIDEBAR, &mono),
                    }
                },
                window,
                cx,
            );
            PluginInstance {
                bar: Some(bar),
                panel: Some(PanelSpec { view: panel, size: panel_size }),
                sidebar: Some(sidebar),
                ..PluginInstance::empty()
            }
        },
    );
    // The forecast is the hub's weather service (shared with the bar, lock screen and desktop); the card keeps only its view.
    r.sidebar_card(ID, mandara_plugins::CardRelease::Views);
    r.command(
        ID,
        CommandSpec::new("weather", mandara_i18n::tk("Current conditions and forecast as JSON"), |_, cx| {
            let hub = hub(cx).read(cx);
            if hub.weather_service.is_none() {
                return Err("the weather plugin isn't placed in the bar or sidebar".into());
            }
            // Values stay metric (°C, km/h); `units` is the display preference.
            let cfg = config(cx).read(cx).get();
            Ok(json!({ "location": location_name(cfg), "units": cfg.units(), "temperature_unit": "celsius", "wind_unit": "km/h", "state": hub.weather }))
        })
        .example("weather"),
    );
    r.command(
        ID,
        CommandSpec::new_output("weather refresh", mandara_i18n::tk("Fetch fresh weather now"), |_, cx| {
            let service = hub(cx).read(cx).weather_service.clone().ok_or("the weather plugin isn't placed in the bar or sidebar")?;
            Ok(mandara_plugins::Output::Pending(service.request(WeatherCommand::Refresh)))
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The config's weather checks (`ShellConfig::shows_weather`, which a
    /// plugin's settings write is held to) name this plugin.
    #[test]
    fn the_configs_weather_plugin_is_this_one() {
        assert_eq!(ID, "weather");
    }

    #[test]
    fn labels_follow_the_config_without_keeping_it_alive() {
        let w = Weather {
            temp: 20.0,
            feels_like: 19.0,
            humidity: 40,
            wind: 10.0,
            condition: Condition::default(),
            is_day: true,
            sunrise: "06:00".into(),
            sunset: "18:00".into(),
            hours: Vec::new(),
            days: Vec::new(),
            wind_direction: 0,
            uv_index: 0.0,
            precipitation: 0.0,
            pressure: 1013.0,
            air_quality: None,
            fetched_at: 1,
            timezone: String::new(),
        };
        let mut cache = None;
        let first = Arc::new(ShellConfig::default());
        let place = labels(&mut cache, &w, &first).place.clone();
        assert_eq!(Arc::strong_count(&first), 1, "the cache holds no strong reference");
        drop(first);
        let mut renamed = ShellConfig::default();
        renamed.location.name = "Alexandria".into();
        let second = Arc::new(renamed);
        let rebuilt = labels(&mut cache, &w, &second).place.clone();
        assert_ne!(place, rebuilt, "a reloaded config rebuilds the labels");
        assert_eq!(rebuilt.as_ref(), "Alexandria");
    }

    #[test]
    fn the_shared_location_is_the_default_and_a_plugins_own_place_overrides_it() {
        let mut cfg = ShellConfig::default();
        cfg.location.latitude = 52.52;
        cfg.location.longitude = 13.40;
        cfg.location.name = "Berlin".into();
        // No place of its own: the weather follows the shared location,
        // even with "Use one location everywhere" off.
        assert!(!cfg.location.shared);
        assert_eq!((query(&cfg).latitude, query(&cfg).longitude), (52.52, 13.40));
        assert_eq!(location_name(&cfg), "Berlin");
        // Its own place wins…
        let own = toml::toml! { latitude = 31.2
        longitude = 29.92
        location_name = "Alexandria" };
        cfg.plugins.settings.insert(ID.into(), own);
        assert_eq!((query(&cfg).latitude, query(&cfg).longitude), (31.2, 29.92));
        assert_eq!(location_name(&cfg), "Alexandria");
        // …unless one location is forced everywhere.
        cfg.location.shared = true;
        assert_eq!((query(&cfg).latitude, query(&cfg).longitude), (52.52, 13.40));
        assert_eq!(location_name(&cfg), "Berlin");
        // Half a place (only a latitude) isn't a place.
        cfg.location.shared = false;
        cfg.plugins.settings.insert(ID.into(), toml::toml! { latitude = 1.0 });
        assert_eq!(own_location(&cfg, ID), None);
    }

    #[test]
    fn particle_noise_is_deterministic_and_in_range() {
        for i in 0..64 {
            for k in 0..8 {
                let v = rand(i, k);
                assert!((0.0..1.0).contains(&v));
                assert_eq!(v, rand(i, k));
            }
        }
    }

    #[test]
    fn precipitation_shows_from_threshold() {
        assert!(precip_text(PRECIP_SHOWN_PCT - 1).is_none());
        assert_eq!(precip_text(PRECIP_SHOWN_PCT).as_deref(), Some("20%"));
    }
}
