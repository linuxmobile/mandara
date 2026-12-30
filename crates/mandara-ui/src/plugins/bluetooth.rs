//! Bluetooth plugin (BlueZ): status in the bar (or a chip with the
//! connected device and its battery, `bar_style`); a poster panel — the
//! first connected device as one giant word with its battery, a primary
//! strip spotlighting it, then separated pill rows for everything
//! connected, paired and nearby, with the adapter power switch and
//! discovery in the header.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{AnyElement, App, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement, SharedString, StatefulInteractiveElement as _, Styled, Window, canvas, div, prelude::FluentBuilder as _, px, size};
use mandara_config::ShellConfig;
use mandara_config::bar_display::{BLUETOOTH_BAR_WIDTH, BLUETOOTH_BAR_WIDTH_RANGE, BarDisplay, BluetoothBar};
use mandara_core::ToGpui;
use mandara_i18n::{Lang, t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::BluetoothCommand;
use mandara_services::bluetooth::{BluetoothDevice, BluetoothState};
use mandara_theme::{Color, MandaraPalette};

use super::bar_chip;
use super::panel_fx::{self, BADGE_APP, BadgeFit, Cached, percent_text, readable, shape_badge};
use super::settings_cache::{ConfigSettings, SettingsCache};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::hub::Domains;
use super::{domain_view, domain_view_observing, json, on_panel_shown};
use crate::hub::hub;
use crate::icons::{icon, ring};
use crate::kit::{icon_button, reveal, text, tokens};

pub const ID: &str = "bluetooth";

/// Poster width, as in Fetch / Translator / CI / Clock.
const PANEL_W: f32 = 500.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Panel height before the first layout pass.
const INITIAL_PANEL_H_PX: f32 = 420.0;
/// At most this many paired + nearby rows are listed; nearby devices
/// always get at least [`MIN_NEARBY`] rows.
const MAX_LIST: usize = 6;
const MIN_NEARBY: usize = 2;
/// The header: its height, arch badge, the gap to the titles, the gap
/// between its title lines, and the gap between its right-hand controls.
const HEADER_H_PX: f32 = 36.0;
const HEADER_BADGE_PX: f32 = 32.0;
const HEADER_GAP: f32 = tokens::MD;
const HEADER_TITLE_GAP_PX: f32 = 2.0;
const HEADER_CTRL_GAP_PX: f32 = tokens::XS;
const SCAN_BUTTON_PX: f32 = 30.0;
/// Fill behind the scan button while discovering.
const SCANNING_FILL_ALPHA: f32 = 0.14;
// Poster blocks (giant word, primary strip, eyebrows, footer), sized
// like the shipped posters.
const EYEBROW_H_PX: f32 = 16.0;
/// The giant word: eyebrow gap, leading, the character-width estimate
/// that sizes it to the panel, and the sub-row under it with its tick.
const GIANT_EYEBROW_GAP_PX: f32 = tokens::SM;
const GIANT_LEADING: f32 = 1.15;
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_MIN_PX: f32 = 20.0;
const GIANT_MAX_PX: f32 = 44.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H_PX: f32 = 18.0;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
/// The giant names a device by a short form capped at a word boundary
/// (Sound's poster cap), so a long BlueZ name never squeezes the figure
/// off the panel; rows keep the full name, truncated as always.
const GIANT_NAME_MAX_CHARS: usize = 18;
/// The strip: padding, radius, its big figure (width reserved for the
/// longest percent, "100%", so connecting or a charging device never
/// shifts the pill), the statement pill, the side figure, and the shape
/// bleeding off its corner clear of the figure. Eyebrows and the side
/// sub are written in the ink at this alpha. The bad (critical battery)
/// strip is the coral pastel of the urgent role with dark ink.
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_EYEBROW_H_PX: f32 = 16.0;
const STRIP_BIG_PX: f32 = 40.0;
const STRIP_BIG_ROW_H_PX: f32 = 44.0;
const STRIP_MAIN_H_PX: f32 = STRIP_EYEBROW_H_PX + tokens::XS + STRIP_BIG_ROW_H_PX;
const STRIP_PILL_TEXT_PX: f32 = 13.0;
const STRIP_PILL_PAD_X_PX: f32 = 14.0;
const STRIP_PILL_ROW_H_PX: f32 = 34.0;
const STRIP_PILL_GAP_PX: f32 = tokens::SM;
const STRIP_MAIN_WRAPPED_H_PX: f32 = STRIP_MAIN_H_PX + STRIP_PILL_GAP_PX + STRIP_PILL_ROW_H_PX;
const STRIP_SIDE_BIG_PX: f32 = 34.0;
const STRIP_SIDE_SUB_PX: f32 = 9.5;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
const STRIP_BIG_CHAR_W: f32 = 0.7;
const STRIP_BIG_FIXED_W_PX: f32 = 118.0;
const STRIP_PILL_CHAR_W: f32 = 0.5;
const STRIP_SIDE_EST_W: f32 = 100.0;
const STRIP_TINT_ALPHA: f32 = 0.62;
const STRIP_BAD_L: f32 = 0.8;
const STRIP_BAD_C: f32 = 0.09;
const STRIP_BAD_INK_L: f32 = 0.27;
const STRIP_BAD_INK_C: f32 = 0.05;
/// The light ink on the bad strip's dark pill.
const STRIP_PILL_LIGHT_L: f32 = 0.92;
const STRIP_PILL_LIGHT_C: f32 = 0.03;
/// The strip's retarget spring: duration, travel and starting opacity.
const STRIP_ANIM: Duration = Duration::from_millis(420);
const ANIM_OFFSET_PX: f32 = 6.0;
const ANIM_MIN_OPACITY: f32 = 0.35;
/// The footer row: its height (the action pill's, or the hint's line
/// centred in it) and the filled action pill's metrics.
const FOOTER_H_PX: f32 = 38.0;
const FOOTER_BTN_H_PX: f32 = 38.0;
const FOOTER_BTN_PAD_X_PX: f32 = 16.0;
const FOOTER_BTN_ICON_PX: f32 = 14.0;
const FOOTER_BTN_TEXT_PX: f32 = 13.0;
/// Device rows: separated pills, their padding and inner gap, the gap
/// between rows and between a section's eyebrow and its rows, the shape
/// badge, the title size, and the Connect / Disconnect pill inside.
const ROW_H_PX: f32 = 56.0;
const ROW_PAD_X_PX: f32 = 10.0;
const ROW_INNER_GAP_PX: f32 = tokens::MD;
const ROW_GAP_PX: f32 = tokens::SM;
const SECTION_GAP_PX: f32 = tokens::XS;
const BADGE_PX: f32 = 38.0;
const ROW_TITLE_TEXT_PX: f32 = text::BODY + 0.5;
const ROW_PILL_H_PX: f32 = 30.0;
const ROW_PILL_PAD_X_PX: f32 = 13.0;
const ROW_PILL_TEXT_PX: f32 = text::LABEL + 0.5;
/// Meta ink alpha on a filled (connected) row.
const SELECTED_META_ALPHA: f32 = 0.72;
/// Battery ring on a connected row: diameter, stroke, track alpha and
/// gap to the value, and the dark tier inks on the primary fill.
const BATTERY_RING_PX: f32 = 16.0;
const BATTERY_RING_STROKE_PX: f32 = 2.5;
const BATTERY_TRACK_ALPHA: f32 = 0.18;
const BATTERY_GAP_PX: f32 = 5.0;
const ROW_LOW_L: f32 = 0.35;
const ROW_LOW_C: f32 = 0.12;
const ROW_WARN_L: f32 = 0.42;
const ROW_WARN_C: f32 = 0.1;
/// Battery percent at or below which the ring turns coral / amber.
/// Coral at or below Power → peripheral low battery (`power.peripheral_low_percent`);
/// amber at or below `battery_warn_percent`.
pub const DEFAULT_BATTERY_WARN_PERCENT: i64 = 30;
pub const BATTERY_WARN_RANGE: (i64, i64) = (5, 90);

/// `(critical, warn)` battery levels of the device rings.
fn battery_levels(cx: &App) -> (u8, u8) {
    let cfg = crate::state::config(cx).read(cx).snapshot();
    let critical = cfg.power.peripheral_low_percent;
    let warn = cfg.plugins.setting(ID, "battery_warn_percent", DEFAULT_BATTERY_WARN_PERCENT).clamp(BATTERY_WARN_RANGE.0, BATTERY_WARN_RANGE.1) as u8;
    (critical, warn.max(critical))
}
/// Battery levels are reported in percent.
const PERCENT: f32 = 100.0;

// Bar item.
const BAR_ICON_PX: f32 = 15.0;
const BAR_GAP_PX: f32 = 4.0;
const BAR_OFF_ALPHA: f32 = 0.6;
/// A chip's battery ring, its gap to the figure and the figure's fixed
/// width (so `9%` → `10%` never shifts its neighbours).
const BAR_BATTERY_RING_PX: f32 = 12.0;
const BAR_BATTERY_GAP_PX: f32 = 4.0;
const BAR_BATTERY_W_PX: f32 = 28.0;

/// Device-kind keywords (BlueZ `Icon` names) → glyph, first match wins.
const DEVICE_ICONS: &[(&[&str], &str)] = &[
    (&["audio", "headset", "headphone"], "headphones"),
    (&["keyboard"], "keyboard"),
    (&["mouse", "input"], "pointer"),
    (&["phone"], "monitor"),
];

fn request(cx: &mut App, command: BluetoothCommand) -> Result<Output, String> {
    let service = hub(cx).read(cx).bluetooth_service.clone().ok_or("bluetooth service unavailable")?;
    Ok(Output::Pending(service.request(command)))
}

fn send(cx: &mut App, command: BluetoothCommand) {
    if let Some(s) = hub(cx).read(cx).bluetooth_service.clone() {
        s.send(command);
    }
}

/// ASCII case-insensitive substring test (no allocation per row / frame).
fn contains_ci(hay: &str, needle: &str) -> bool {
    hay.as_bytes().windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
}

fn device_icon(kind: &str) -> &'static str {
    DEVICE_ICONS.iter().find(|(keys, _)| keys.iter().any(|k| contains_ci(kind, k))).map_or("bluetooth", |(_, icon)| icon)
}

fn subtitle(s: &BluetoothState) -> SharedString {
    if !s.available {
        t("No adapter found").into()
    } else if !s.powered {
        t("Off").into()
    } else if s.discovering {
        t("Searching for devices…").into()
    } else {
        match s.connected_count() {
            0 => t("On · nothing connected").into(),
            n => tf("{n} connected", &[("n", &n)]).into(),
        }
    }
}

/// The giant sub-row's tick colour by state.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Tick {
    Primary,
    Coral,
}

/// The strip's right-hand figure: how many devices are nearby.
struct StripSide {
    eyebrow: String,
    big: String,
    sub: String,
}

/// What the primary strip spotlights this frame: the first connected
/// device's battery (or, when it reports none, the connected count).
struct StripFacts {
    eyebrow: String,
    big: String,
    /// Reserved big-figure width (the battery mode), so a charging
    /// device never shifts the pill; `None` sizes from the text.
    big_fixed_w: Option<f32>,
    pill: String,
    bad: bool,
    side: StripSide,
    /// Retarget key: the strip springs when the hero device changes.
    key: String,
}

/// Every poster fact for one frame, each in exactly one home: the giant
/// (first connected device → its battery, or the moment when nothing is
/// on), the sub-row (the one consequence), the strip (the hero's battery
/// again — the spotlight — with its kind pill and the nearby count) and
/// the header (today's subtitle sentence).
struct PosterFacts {
    eyebrow: String,
    fig: Option<String>,
    word: String,
    right: String,
    right_bad: bool,
    sub_left: Option<String>,
    sub_right: Option<String>,
    tick: Tick,
    strip: Option<StripFacts>,
}

/// What kind of device this is, from BlueZ's `Icon` name: one shape
/// badge and one kind word per kind, kept consistent everywhere.
#[derive(Clone, Copy, Debug, PartialEq)]
enum DeviceKind {
    Audio,
    Keyboard,
    Mouse,
    Phone,
    Generic,
}

fn device_kind(d: &BluetoothDevice) -> DeviceKind {
    match device_icon(&d.icon) {
        "headphones" => DeviceKind::Audio,
        "keyboard" => DeviceKind::Keyboard,
        "pointer" => DeviceKind::Mouse,
        "monitor" => DeviceKind::Phone,
        _ => DeviceKind::Generic,
    }
}

fn kind_word(kind: DeviceKind) -> String {
    match kind {
        DeviceKind::Audio => t("Headphones").to_string(),
        DeviceKind::Keyboard => t("Keyboard").to_string(),
        DeviceKind::Mouse => t("Mouse").to_string(),
        DeviceKind::Phone => t("Phone").to_string(),
        DeviceKind::Generic => t("Bluetooth device").to_string(),
    }
}

/// One shape per device kind: headphones a twelve-lobed cookie, a
/// keyboard a rounded square, a mouse a circle, a phone a four-lobed
/// cookie, anything else a six-lobed cookie.
const BADGE_AUDIO: BadgeFit = (gpui_m3::ShapeName::Cookie12, 0.5, 0.0);
const BADGE_KEYBOARD: BadgeFit = (gpui_m3::ShapeName::Square, 0.55, 0.0);
const BADGE_MOUSE: BadgeFit = (gpui_m3::ShapeName::Circle, 0.55, 0.0);
const BADGE_PHONE: BadgeFit = (gpui_m3::ShapeName::Cookie4, 0.52, 0.0);
const BADGE_GENERIC: BadgeFit = (gpui_m3::ShapeName::Cookie6, 0.5, 0.0);
const TURN_AUDIO: u32 = 40;
const TURN_KEYBOARD: u32 = 80;
const TURN_MOUSE: u32 = 120;
const TURN_PHONE: u32 = 160;
const TURN_GENERIC: u32 = 200;

fn kind_badge(kind: DeviceKind) -> (BadgeFit, u32, &'static str) {
    match kind {
        DeviceKind::Audio => (BADGE_AUDIO, TURN_AUDIO, "headphones"),
        DeviceKind::Keyboard => (BADGE_KEYBOARD, TURN_KEYBOARD, "keyboard"),
        DeviceKind::Mouse => (BADGE_MOUSE, TURN_MOUSE, "pointer"),
        DeviceKind::Phone => (BADGE_PHONE, TURN_PHONE, "monitor"),
        DeviceKind::Generic => (BADGE_GENERIC, TURN_GENERIC, "bluetooth"),
    }
}

/// A device name shortened for the giant word: capped at a word
/// boundary so nothing ends mid-word (Sound's poster cap). The full
/// name stands in the rows below, where the connection decision is made.
fn short_name(name: &str) -> String {
    let s = name.trim();
    if s.chars().count() <= GIANT_NAME_MAX_CHARS {
        return s.to_string();
    }
    let mut out = String::new();
    for word in s.split_whitespace() {
        if out.is_empty() {
            if word.chars().count() > GIANT_NAME_MAX_CHARS {
                return word.chars().take(GIANT_NAME_MAX_CHARS).collect();
            }
            out.push_str(word);
        } else if out.chars().count() + 1 + word.chars().count() <= GIANT_NAME_MAX_CHARS {
            out.push(' ');
            out.push_str(word);
        } else {
            break;
        }
    }
    out
}

fn poster_facts(s: &BluetoothState, levels: (u8, u8)) -> PosterFacts {
    if !s.available {
        return PosterFacts {
            eyebrow: t("Adapter").to_string(),
            fig: None,
            word: t("Adapter").to_string(),
            right: t("Missing").to_string(),
            right_bad: true,
            sub_left: Some(t("Plug in an adapter or enable it in firmware").to_string()),
            sub_right: Some(t("No adapter found").to_string().to_uppercase()),
            tick: Tick::Coral,
            strip: None,
        };
    }
    if !s.powered {
        return PosterFacts {
            eyebrow: t("Bluetooth").to_string(),
            fig: None,
            word: t("Bluetooth").to_string(),
            right: t("Off").to_string(),
            right_bad: true,
            sub_left: Some(t("Turn it on to connect your devices").to_string()),
            sub_right: Some(t("Radio off").to_string().to_uppercase()),
            tick: Tick::Coral,
            strip: None,
        };
    }
    let connected: Vec<&BluetoothDevice> = s.devices.iter().filter(|d| d.connected).collect();
    let paired_all = s.devices.iter().filter(|d| d.paired).count();
    let nearby_all = s.devices.iter().filter(|d| !d.connected && !d.paired).count();
    let fig = Some(format!("{:02} / {:02}", connected.len(), paired_all.max(connected.len())));
    if s.devices.is_empty() {
        return PosterFacts {
            eyebrow: t("Devices").to_string(),
            fig: Some("00 / 00".to_string()),
            word: t("Nothing").to_string(),
            right: t("connected").to_string(),
            right_bad: false,
            sub_left: Some(t("Put a device in pairing mode, then search").to_string()),
            sub_right: Some(if s.discovering { t("Searching") } else { t("Ready") }.to_string().to_uppercase()),
            tick: Tick::Primary,
            strip: None,
        };
    }
    match connected.first() {
        Some(hero) => {
            let kind = device_kind(hero);
            let battery = hero.battery;
            let critical = battery.is_some_and(|b| b <= levels.0);
            let sub_left = if critical {
                t("Battery is nearly empty").to_string()
            } else {
                match connected.len() {
                    1 => t("The only device connected").to_string(),
                    2 => tf("{name} also connected", &[("name", &short_name(&connected[1].name))]).to_string(),
                    n => tf("{count} devices also connected", &[("count", &(n - 1))]).to_string(),
                }
            };
            PosterFacts {
                eyebrow: t("Connected").to_string(),
                fig,
                word: short_name(&hero.name),
                right: battery.map_or_else(|| t("Connected").to_string(), |b| percent_text(f32::from(b) / PERCENT).to_string()),
                right_bad: critical,
                sub_left: Some(sub_left),
                sub_right: Some(kind_word(kind).to_uppercase()),
                tick: if critical { Tick::Coral } else { Tick::Primary },
                strip: Some(StripFacts {
                    eyebrow: if critical {
                        t("Battery · low").to_string()
                    } else if battery.is_some() {
                        t("Battery").to_string()
                    } else {
                        t("Connected").to_string()
                    },
                    big: battery.map_or_else(|| connected.len().to_string(), |b| percent_text(f32::from(b) / PERCENT).to_string()),
                    big_fixed_w: battery.map(|_| STRIP_BIG_FIXED_W_PX),
                    pill: kind_word(kind),
                    bad: critical,
                    side: StripSide { eyebrow: t("Nearby").to_string(), big: nearby_all.to_string(), sub: t("Found").to_string() },
                    key: format!("{}|{}|{}", hero.address, hero.name, battery.is_some()),
                }),
            }
        }
        None if nearby_all > 0 => PosterFacts {
            eyebrow: t("Nearby").to_string(),
            fig,
            word: t("Nearby").to_string(),
            right: tf("{count} found", &[("count", &nearby_all)]).to_string(),
            right_bad: false,
            sub_left: Some(t("Devices appear here as they're found").to_string()),
            sub_right: s.discovering.then(|| t("Searching").to_string().to_uppercase()),
            tick: Tick::Primary,
            strip: None,
        },
        None => PosterFacts {
            eyebrow: t("Nearby").to_string(),
            fig,
            word: t("Nothing").to_string(),
            right: t("connected").to_string(),
            right_bad: false,
            sub_left: Some(t("Click a paired device to connect it").to_string()),
            sub_right: None,
            tick: Tick::Primary,
            strip: None,
        },
    }
}

/// The panel header: the arch shape badge with the adapter glyph, the
/// mono eyebrow and today's subtitle sentence, and the controls at the
/// right — the scan button while powered, the power switch with an
/// adapter (today's seats and behaviour).
fn panel_header(s: &BluetoothState, palette: &MandaraPalette, mono: &SharedString) -> Div {
    let accent = readable(palette.primary, palette);
    let controls = div()
        .flex()
        .items_center()
        .gap(px(HEADER_CTRL_GAP_PX))
        .when(s.powered, |el| {
            let fill = s.discovering.then(|| accent.with_alpha(SCANNING_FILL_ALPHA));
            el.child(icon_button("bt-scan", "refresh", SCAN_BUTTON_PX, if s.discovering { accent } else { palette.on_surface_variant }, fill, {
                let on = s.discovering;
                move |_, cx| search(!on, cx)
            }))
        })
        .when(s.available, |el| {
            el.child(div().id("bt-power").cursor_pointer().child(panel_fx::switch(s.powered, palette)).on_click({
                let on = s.powered;
                move |_, _, cx| send(cx, BluetoothCommand::SetPower(!on))
            }))
        });
    div()
        .h(px(HEADER_H_PX))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(shape_badge(if s.powered { "bluetooth" } else { "bluetooth-off" }, HEADER_BADGE_PX, BADGE_APP, 0, palette))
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
                        .child(t("Bluetooth").to_uppercase()),
                )
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).whitespace_nowrap().truncate().child(subtitle(s))),
        )
        .child(controls)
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
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(label.to_uppercase()),
        )
        .when_some(fig, |el, fig| {
            el.child(
                div()
                    .flex_none()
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
fn shape_div(shape: gpui_m3::ShapeName, side: f32, fill: Color) -> Div {
    div().relative().size(px(side)).flex_none().child(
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

/// The strip's statement pill: contrasting fill, one line (truncated
/// inside its slot when the line runs long), centred in its height.
fn strip_pill(text: String, fill: Color, ink: Color) -> Div {
    div()
        .min_w(px(0.0))
        .overflow_hidden()
        .rounded_full()
        .bg(fill.hsla())
        .px(px(STRIP_PILL_PAD_X_PX))
        .py(px(tokens::SM))
        .flex()
        .items_center()
        .child(div().min_w(px(0.0)).truncate().text_size(px(STRIP_PILL_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).child(text))
}

/// Cubic ease-out over `t` in 0..=1 (the strip's retarget spring).
fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

/// The giant word: the first connected device → its battery (or the
/// moment when nothing is on), sized to the panel, with the one
/// consequence in the sub-row. Returns the element and its exact
/// height. A long name truncates inside its flex share only past the
/// short-name cap's longest case; ordinary names hug their text so the
/// arrow stays beside them.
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

/// Whether the statement pill drops under the big figure: estimated
/// widths at their set sizes (the reserved big width in battery mode,
/// the pill's text, the side figure's longest line at mono advance plus
/// tracking) against the strip's inner width.
fn strip_wrapped(facts: &StripFacts) -> bool {
    let big_w = facts.big_fixed_w.unwrap_or_else(|| facts.big.chars().count() as f32 * STRIP_BIG_PX * STRIP_BIG_CHAR_W);
    let pill_w = facts.pill.chars().count() as f32 * STRIP_PILL_TEXT_PX * STRIP_PILL_CHAR_W + STRIP_PILL_PAD_X_PX * 2.0;
    let side_w = (facts.side.big.chars().count() as f32 * STRIP_SIDE_BIG_PX * STRIP_BIG_CHAR_W)
        .max(facts.side.eyebrow.chars().count() as f32 * STRIP_SIDE_SUB_PX * 0.85)
        .max(facts.side.sub.chars().count() as f32 * STRIP_SIDE_SUB_PX * 0.85)
        .max(STRIP_SIDE_EST_W);
    let inner_w = PANEL_W - PAD * 2.0 - STRIP_PAD_PX * 2.0;
    big_w + tokens::MD + pill_w + side_w > inner_w
}

/// The primary strip: the first connected device's battery as the big
/// figure (its width reserved, so a charging device never shifts the
/// pill), its kind in the statement pill, and the nearby count at the
/// right, over the primary fill with the shape bleeding off the
/// top-right corner clear of the figure. A critical battery takes the
/// coral pastel. Returns the element and its exact height; a long pill
/// drops under the figure.
fn strip_el(facts: &StripFacts, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let hue = palette.urgent_coral.hue();
    let (fill, ink, pill_fill, pill_ink) = if facts.bad {
        (
            Color::oklch(STRIP_BAD_L, STRIP_BAD_C, hue),
            Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_INK_C, hue),
            Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_C, hue),
            Color::oklch(STRIP_PILL_LIGHT_L, STRIP_PILL_LIGHT_C, hue),
        )
    } else {
        (palette.primary, palette.on_primary, palette.on_primary, palette.primary)
    };
    let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
    let wrapped = strip_wrapped(facts);
    let pill = strip_pill(facts.pill.clone(), pill_fill, pill_ink);
    let big_el = div()
        .flex_none()
        .when_some(facts.big_fixed_w, |el, w| el.w(px(w)))
        .font_family(UNBOUNDED)
        .text_size(px(STRIP_BIG_PX))
        .line_height(px(STRIP_BIG_ROW_H_PX))
        .font_weight(FontWeight::BLACK)
        .font_features(tabular_nums())
        .text_color(ink.hsla())
        .whitespace_nowrap()
        .child(ltr_isolate(&facts.big));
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
    let main_h = if wrapped { STRIP_MAIN_WRAPPED_H_PX } else { STRIP_MAIN_H_PX };
    let (bigrow_children, pill_row): (Vec<AnyElement>, Option<AnyElement>) = if wrapped {
        (
            vec![big_el.into_any_element()],
            Some(
                div()
                    .mt(px(STRIP_PILL_GAP_PX))
                    .h(px(STRIP_PILL_ROW_H_PX))
                    .flex_none()
                    .row()
                    .items_center()
                    .child(div().flex_1().min_w(px(0.0)).flex().child(pill))
                    .into_any_element(),
            ),
        )
    } else {
        (vec![big_el.into_any_element(), div().flex_1().min_w(px(0.0)).flex().child(pill).into_any_element()], None)
    };
    let mut main_children: Vec<AnyElement> = vec![
        eyebrow_el.into_any_element(),
        div()
            .mt(px(tokens::XS))
            .h(px(STRIP_BIG_ROW_H_PX))
            .flex_none()
            .row()
            .items_center()
            .gap(px(tokens::MD))
            .children(bigrow_children)
            .into_any_element(),
    ];
    if let Some(row) = pill_row {
        main_children.push(row);
    }
    let main = div().flex_1().min_w(px(0.0)).h(px(main_h)).flex().flex_col().children(main_children);
    let side_h = STRIP_EYEBROW_H_PX + tokens::XS + STRIP_SIDE_BIG_PX + STRIP_SIDE_SUB_PX;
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
        )
        .child(
            div()
                .mt(px(tokens::XS))
                .flex_none()
                .font_family(mono.clone())
                .text_size(px(STRIP_SIDE_SUB_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(on_tint.hsla())
                .whitespace_nowrap()
                .child(facts.side.sub.to_uppercase()),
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
            shape_div(gpui_m3::ShapeName::Cookie6, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                .absolute()
                .right(px(-STRIP_SUNNY_BLEED_PX))
                .top(px(-STRIP_SUNNY_BLEED_PX)),
        )
        .child(div().relative().h_full().p(px(STRIP_PAD_PX)).row().items_center().child(main).child(side_el));
    (el.into_any_element(), strip_h)
}

/// A device's shape badge: one shape per kind, its glyph fitted in.
fn device_badge(d: &BluetoothDevice, palette: &MandaraPalette) -> Div {
    let (fit, turn, glyph) = kind_badge(device_kind(d));
    shape_badge(glyph, BADGE_PX, fit, turn, palette)
}

/// The small pill at a row's right (Connect / Disconnect): centred
/// label, corners tightening while pressed.
fn row_pill(id: gpui::ElementId, label: &'static str, fill: Color, ink: Color, palette: &MandaraPalette, on_click: impl Fn(&mut Window, &mut App) + 'static) -> gpui::Stateful<Div> {
    let _ = palette;
    div()
        .id(id)
        .h(px(ROW_PILL_H_PX))
        .px(px(ROW_PILL_PAD_X_PX))
        .rounded_full()
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .active(|s| s.rounded(px(crate::style::radius(tokens::MD))))
        .child(
            div()
                .text_size(px(ROW_PILL_TEXT_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink.hsla())
                .child(t(label)),
        )
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// A connected device as a separated filled-primary pill row: badge,
/// name and state, the battery ring and figure when reported, and the
/// Disconnect pill. The one filled row on the panel (Session's grammar).
fn connected_row(i: usize, d: &BluetoothDevice, levels: (u8, u8), palette: &MandaraPalette) -> AnyElement {
    let address = d.address.clone();
    let ink = palette.on_primary;
    let meta_ink = ink.with_alpha(SELECTED_META_ALPHA);
    let sub: SharedString = if d.paired { t("Connected · Paired").into() } else { t("Connected").into() };
    div()
        .id(("bt-connected", i))
        .h(px(ROW_H_PX))
        .px(px(ROW_PAD_X_PX))
        .rounded(px(crate::style::radius(ROW_H_PX / 2.0)))
        .row()
        .items_center()
        .gap(px(ROW_INNER_GAP_PX))
        .bg(palette.primary.hsla())
        .child(device_badge(d, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(HEADER_TITLE_GAP_PX))
                .text_start()
                .child(div().text_size(px(ROW_TITLE_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).truncate().child(d.name.clone()))
                .child(div().text_size(px(text::BODY_S)).text_color(meta_ink.hsla()).truncate().child(sub)),
        )
        .when_some(d.battery, |el, b| {
            let level = f32::from(b) / PERCENT;
            let color = if b <= levels.0 {
                Color::oklch(ROW_LOW_L, ROW_LOW_C, palette.urgent_coral.hue())
            } else if b <= levels.1 {
                Color::oklch(ROW_WARN_L, ROW_WARN_C, palette.warning_amber.hue())
            } else {
                ink
            };
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(BATTERY_GAP_PX))
                    .flex_none()
                    .child(ring(level, BATTERY_RING_PX, BATTERY_RING_STROKE_PX, color, ink.with_alpha(BATTERY_TRACK_ALPHA)))
                    .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).font_features(tabular_nums()).text_color(ink.hsla()).child(percent_text(level))),
            )
        })
        .child(row_pill(("bt-disconnect", i).into(), "Disconnect", palette.on_primary, palette.primary, palette, move |_, cx| {
            send(cx, BluetoothCommand::Disconnect(address.clone()))
        }))
        .into_any_element()
}

/// A paired or nearby device as a separated tonal pill row: badge,
/// name and state (its battery in the sub-line when reported), and the
/// Connect pill. The whole row connects, as today.
fn device_row(key: &'static str, i: usize, d: &BluetoothDevice, palette: &MandaraPalette) -> AnyElement {
    let address = d.address.clone();
    let sub: SharedString = match (d.paired, d.battery) {
        (true, Some(b)) => tf("Paired · {level}%", &[("level", &b)]).into(),
        (true, None) => t("Paired").into(),
        (false, _) => t("Available").into(),
    };
    div()
        .id((key, i))
        .h(px(ROW_H_PX))
        .px(px(ROW_PAD_X_PX))
        .rounded(px(crate::style::radius(ROW_H_PX / 2.0)))
        .row()
        .items_center()
        .gap(px(ROW_INNER_GAP_PX))
        .cursor_pointer()
        .bg(palette.surface_container_low.hsla())
        .hover(move |s| s.bg(palette.surface_container.hsla()))
        .active(|s| s.rounded(px(crate::style::radius(tokens::MD))))
        .child(device_badge(d, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(HEADER_TITLE_GAP_PX))
                .text_start()
                .child(div().text_size(px(ROW_TITLE_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).truncate().child(d.name.clone()))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(sub)),
        )
        .child(row_pill((key, i).into(), "Connect", palette.surface_container_high, palette.on_surface, palette, {
            let pill_address = address.clone();
            move |_, cx| send(cx, BluetoothCommand::Connect(pill_address.clone()))
        }))
        .on_click(move |_, _, cx| send(cx, BluetoothCommand::Connect(address.clone())))
        .into_any_element()
}

/// The footer's filled action pill (Turn on / Search): centred icon
/// and label, corners tightening while pressed.
fn footer_pill(id: &'static str, glyph: &'static str, label: SharedString, palette: &MandaraPalette, on_click: impl Fn(&mut Window, &mut App) + 'static) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .h(px(FOOTER_BTN_H_PX))
        .px(px(FOOTER_BTN_PAD_X_PX))
        .rounded_full()
        .bg(palette.primary.hsla())
        .flex()
        .row()
        .items_center()
        .justify_center()
        .gap(px(tokens::SM))
        .cursor_pointer()
        .active(|s| s.rounded(px(crate::style::radius(tokens::MD))))
        .child(icon(glyph, FOOTER_BTN_ICON_PX, palette.on_primary))
        .child(
            div()
                .text_size(px(FOOTER_BTN_TEXT_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.on_primary.hsla())
                .child(label),
        )
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// One device section: its eyebrow with the shown count, then the
/// separated pill rows. Returns the element and its exact height.
fn section_block(label: String, key: &'static str, devices: &[&BluetoothDevice], connected: bool, levels: (u8, u8), palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let rows: Vec<AnyElement> = devices
        .iter()
        .enumerate()
        .map(|(i, d)| {
            if connected {
                connected_row(i, d, levels, palette)
            } else {
                device_row(key, i, d, palette)
            }
        })
        .collect();
    let n = devices.len() as f32;
    let h = EYEBROW_H_PX + SECTION_GAP_PX + n * ROW_H_PX + (n - 1.0).max(0.0) * ROW_GAP_PX;
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(label, Some(&format!("{:02}", devices.len())), mono, palette))
        .child(
            div()
                .mt(px(SECTION_GAP_PX))
                .flex()
                .flex_col()
                .gap(px(ROW_GAP_PX))
                .children(rows),
        )
        .into_any_element();
    (el, h)
}

/// Whether opening the panel starts a search by itself: only with nothing
/// connected, because searching makes a connected headset stutter.
fn searches_on_open(s: &BluetoothState) -> bool {
    s.powered && !s.discovering && !s.devices.iter().any(|d| d.connected)
}

/// Whether the search running was started by a panel, which ends it as it
/// closes; another program's, or one started by a command, goes on. One
/// answer for the panels of every bar, kept while a bar is rebuilt.
#[derive(Default)]
struct PanelSearch(bool);

impl gpui::Global for PanelSearch {}

/// The panel opened or closed.
fn panel_shown(open: bool, cx: &mut App) {
    let searching = cx.default_global::<PanelSearch>().0;
    if let Some(on) = search_change(open, searching, &hub(cx).read(cx).bluetooth) {
        search(on, cx);
    }
}

/// Whether a panel that opened (`open`) or closed starts or stops a search.
fn search_change(open: bool, searching: bool, s: &BluetoothState) -> Option<bool> {
    match (open, searching) {
        (true, false) => searches_on_open(s).then_some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// Starts or stops a search from the panel.
fn search(on: bool, cx: &mut App) {
    cx.set_global(PanelSearch(on));
    send(cx, BluetoothCommand::SetDiscovery(on));
}

fn panel_view(p: PanelCx, size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>, strip_anim: Rc<RefCell<Option<(String, Instant)>>>) -> impl Fn(&MandaraPalette, &mut Window, &mut App) -> AnyElement {
    move |palette, window, cx| {
        let levels = battery_levels(cx);
        let mono = fonts(cx).mono;
        // Borrow this frame's hub state instead of cloning the device list.
        let hub = hub(cx);
        let s = &hub.read(cx).bluetooth;
        let facts = poster_facts(s, levels);
        // The strip's subject springs once when the hero device changes
        // (a connect, a disconnect), like Brightness's retarget.
        let reduced = cx.reduce_motion() || crate::state::config(cx).read(cx).get().motion.reduced(mandara_core::spring::system_reduced_motion());
        let strip_key = facts.strip.as_ref().map(|st| st.key.clone());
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
        let (strip_el_opt, strip_h) = match &facts.strip {
            Some(st) => {
                let (el, h) = strip_el(st, palette, &mono);
                let el = if strip_progress < 1.0 {
                    div().relative().top(px((1.0 - strip_progress) * ANIM_OFFSET_PX)).opacity(ANIM_MIN_OPACITY + (1.0 - ANIM_MIN_OPACITY) * strip_progress).child(el).into_any_element()
                } else {
                    el
                };
                (Some(el), h)
            }
            None => (None, 0.0),
        };
        // Today's listing, untouched: connected (state order), then
        // paired, then nearby, under the same cap and nearby minimum.
        let show_lists = s.available && s.powered && !s.devices.is_empty();
        let connected: Vec<&BluetoothDevice> = if show_lists { s.devices.iter().filter(|d| d.connected).collect() } else { Vec::new() };
        let paired: Vec<&BluetoothDevice> = if show_lists { s.devices.iter().filter(|d| !d.connected && d.paired).take(MAX_LIST).collect() } else { Vec::new() };
        let nearby: Vec<&BluetoothDevice> = if show_lists {
            s.devices.iter().filter(|d| !d.connected && !d.paired).take(MAX_LIST.saturating_sub(paired.len()).max(MIN_NEARBY)).collect()
        } else {
            Vec::new()
        };
        let mut sections: Vec<(AnyElement, f32)> = Vec::new();
        if !connected.is_empty() {
            sections.push(section_block(t("Connected").to_string(), "bt-connected", &connected, true, levels, palette, &mono));
        }
        if !paired.is_empty() {
            sections.push(section_block(t("Paired").to_string(), "bt-paired", &paired, false, levels, palette, &mono));
        }
        if !nearby.is_empty() {
            sections.push(section_block(t("Nearby").to_string(), "bt-nearby", &nearby, false, levels, palette, &mono));
        }
        // The footer: one real rule per state, and the filled action
        // pill where today had one (Turn on when off, Search when idle
        // with nothing known). No adapter has nothing true to add.
        let footer: Option<(String, Option<AnyElement>)> = if !s.available {
            None
        } else if !s.powered {
            Some((
                t("Right-click the bar icon toggles power").to_string(),
                Some(footer_pill("bt-on", "bluetooth", t("Turn on").into(), palette, |_, cx| send(cx, BluetoothCommand::SetPower(true))).into_any_element()),
            ))
        } else if s.devices.is_empty() {
            if s.discovering {
                None
            } else {
                Some((
                    t("Search looks for devices nearby").to_string(),
                    Some(footer_pill("bt-search", "search", t("Search").into(), palette, |_, cx| search(true, cx)).into_any_element()),
                ))
            }
        } else {
            Some((t("Click a device to connect").to_string(), None))
        };
        let mut h = PAD * 2.0 + HEADER_H_PX + GAP + giant_h;
        if strip_el_opt.is_some() {
            h += GAP + strip_h;
        }
        for (_, sh) in &sections {
            h += GAP + sh;
        }
        if footer.is_some() {
            h += GAP + FOOTER_H_PX;
        }
        size_cell.set(size(px(PANEL_W), px(h)));
        let mut col = div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .child(reveal(&p, 0, panel_header(s, palette, &mono)))
            .child(div().h(px(GAP)))
            .child(reveal(&p, 1, giant_el));
        let mut next = 2;
        if let Some(el) = strip_el_opt {
            col = col.child(div().h(px(GAP))).child(reveal(&p, next, el));
            next += 1;
        }
        for (el, _) in sections {
            col = col.child(div().h(px(GAP))).child(reveal(&p, next, el));
            next += 1;
        }
        if let Some((hint, button)) = footer {
            col = col.child(div().h(px(GAP))).child(reveal(
                &p,
                next,
                div()
                    .h(px(FOOTER_H_PX))
                    .row()
                    .items_center()
                    .gap(px(tokens::MD))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .font_family(mono.clone())
                            .font_features(tabular_nums())
                            .text_size(px(text::CAPTION))
                            .text_color(palette.on_surface_variant.hsla())
                            .truncate()
                            .child(hint),
                    )
                    .when_some(button, |el, b| el.child(b)),
            ));
        }
        col.into_any_element()
    }
}

/// The bar item's look (`bar_style`, `bar_width`), resolved once per
/// config snapshot.
#[derive(Copy, Clone, Debug, PartialEq)]
struct BarLook {
    style: BluetoothBar,
    width: f32,
}

impl ConfigSettings for BarLook {
    type Scope = ();

    fn resolve(config: &ShellConfig, _: Lang, _: ()) -> Self {
        let p = &config.plugins;
        let w = p.setting(ID, "bar_width", BLUETOOTH_BAR_WIDTH).clamp(BLUETOOTH_BAR_WIDTH_RANGE.0, BLUETOOTH_BAR_WIDTH_RANGE.1);
        Self { style: BluetoothBar::parse(p.setting_str(ID, "bar_style")), width: w as f32 }
    }
}

thread_local! {
    static BAR_LOOK: RefCell<SettingsCache<BarLook>> = const { RefCell::new(SettingsCache::new()) };
}

fn bar_look(config: &Arc<ShellConfig>) -> BarLook {
    *BAR_LOOK.with(|l| l.borrow_mut().get(config, mandara_i18n::language(), ()))
}

/// What a chip shows: the one connected device, or how many are.
#[derive(Debug, PartialEq)]
enum Shown<'a> {
    Nothing,
    One(&'a BluetoothDevice),
    Several(usize),
}

fn shown(s: &BluetoothState) -> Shown<'_> {
    let mut connected = s.devices.iter().filter(|d| d.connected);
    match (connected.next(), connected.count()) {
        (None, _) => Shown::Nothing,
        (Some(d), 0) => Shown::One(d),
        (Some(_), more) => Shown::Several(more + 1),
    }
}

/// The text of a chip, kept between renders: re-made only when the
/// device's name or the count changes.
#[derive(Default)]
struct BarText {
    name: bar_chip::TextSlot,
    several: Cached<usize>,
}

fn bar_view(text_slot: &RefCell<BarText>, palette: &MandaraPalette, cx: &App) -> AnyElement {
    let hub = hub(cx);
    let s = &hub.read(cx).bluetooth;
    if !s.available {
        return div().into_any_element();
    }
    let connected = s.connected_count();
    let tint = if connected > 0 {
        palette.primary
    } else if s.powered {
        palette.on_surface
    } else {
        palette.on_surface_variant.with_alpha(BAR_OFF_ALPHA)
    };
    let size = crate::style::bar_icon(BAR_ICON_PX);
    let adapter = icon(if s.powered { "bluetooth" } else { "bluetooth-off" }, size, tint);
    let look = bar_look(&crate::state::config(cx).read(cx).snapshot());
    // A side bar has no room for names: the classic glyph and count there.
    if look.style == BluetoothBar::Icon || crate::bar::vertical(cx) {
        return div()
            .flex()
            .items_center()
            .gap(px(BAR_GAP_PX))
            .child(adapter)
            .when(connected > 0, |el| el.child(div().text_size(px(text::LABEL)).font_features(tabular_nums()).text_color(palette.on_surface_variant.hsla()).child(crate::bar::badge::label(connected))))
            .into_any_element();
    }
    // Tabular figures only where numbers change (the battery figure), not on names.
    let row = bar_chip::text_row(bar_chip::GLYPH_GAP_PX);
    match shown(s) {
        Shown::Nothing => row.child(adapter).into_any_element(),
        Shown::Several(n) => {
            let label = text_slot.borrow_mut().several.get(n, |n| tf("{n} devices", &[("n", n)]));
            row.child(adapter).child(bar_chip::label(label, look.width, palette.on_surface)).into_any_element()
        }
        Shown::One(d) => {
            let name = text_slot.borrow_mut().name.get(d.name.trim());
            let battery = d.battery.filter(|_| look.style == BluetoothBar::Battery);
            let (critical, warn) = battery_levels(cx);
            row.child(icon(device_icon(&d.icon), size, palette.primary))
                .child(bar_chip::label(name, look.width, palette.on_surface))
                .when_some(battery, |el, b| {
                    let color = if b <= critical { palette.urgent_coral } else if b <= warn { palette.warning_amber } else { palette.success_emerald };
                    let frac = f32::from(b) / PERCENT;
                    // Ring and figure read left to right in every language.
                    el.child(
                        div()
                            .ltr_row()
                            .items_center()
                            .gap(px(BAR_BATTERY_GAP_PX))
                            .flex_none()
                            .child(ring(frac, BAR_BATTERY_RING_PX, BATTERY_RING_STROKE_PX, readable(color, palette), palette.on_surface.with_alpha(BATTERY_TRACK_ALPHA)))
                            .child(div().w(px(BAR_BATTERY_W_PX)).font_features(tabular_nums()).text_color(palette.on_surface_variant.hsla()).child(percent_text(frac))),
                    )
                })
                .into_any_element()
        }
    }
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Bluetooth"), tk("Bluetooth devices"), Some(Zone::Right)), |window, cx, panel_cx| {
        let text_slot = RefCell::new(BarText::default());
        let bar = domain_view(Domains::BLUETOOTH, None, move |palette, _, cx| bar_view(&text_slot, palette, cx), window, cx);
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(INITIAL_PANEL_H_PX))));
        let strip_anim = Rc::new(RefCell::new(None));
        let panel = domain_view_observing(Domains::BLUETOOTH, None, move |cx| on_panel_shown(ID, cx, panel_shown), panel_view(panel_cx.clone(), size_cell.clone(), strip_anim), window, cx);
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: size_cell }),
            on_secondary_click: Some(Rc::new(|_, cx| {
                let on = hub(cx).read(cx).bluetooth.powered;
                send(cx, BluetoothCommand::SetPower(!on));
            })),
            ..PluginInstance::empty()
        }
    });

    r.command(ID, CommandSpec::new("bluetooth status", tk("Adapter state and devices"), |_, cx| Ok(json(&hub(cx).read(cx).bluetooth))));
    r.command(ID, CommandSpec::new_output("bluetooth refresh", tk("Refresh Bluetooth state without restarting the shell"), |_, cx| request(cx, BluetoothCommand::Refresh)));
    r.command(
        ID,
        CommandSpec::new_output("bluetooth power", tk("Turn the adapter on or off"), |a, cx| request(cx, BluetoothCommand::SetPower(a.bool(0)?)))
            .arg(ArgSpec::required("state", ArgKind::Bool, tk("on / off"))),
    );
    r.command(
        ID,
        CommandSpec::new_output("bluetooth scan", tk("Start or stop discovery"), |a, cx| request(cx, BluetoothCommand::SetDiscovery(a.bool(0)?)))
            .arg(ArgSpec::required("state", ArgKind::Bool, tk("on / off"))),
    );
    r.command(
        ID,
        CommandSpec::new_output("bluetooth connect", tk("Connect a device by name or address"), |a, cx| request(cx, BluetoothCommand::Connect(a.rest(0))))
            .arg(ArgSpec::required("device", ArgKind::String, tk("device name or MAC address")))
            .example("bluetooth connect WH-1000XM5"),
    );
    r.command(
        ID,
        CommandSpec::new_output("bluetooth disconnect", tk("Disconnect a device by name or address"), |a, cx| request(cx, BluetoothCommand::Disconnect(a.rest(0))))
            .arg(ArgSpec::required("device", ArgKind::String, tk("device name or MAC address"))),
    );
}

#[cfg(test)]
mod tests {

    #[test]
    fn opening_the_panel_searches_only_when_nothing_is_connected() {
        let s = BluetoothState { available: true, powered: true, ..Default::default() };
        assert!(searches_on_open(&s));
        assert_eq!(search_change(true, false, &s), Some(true));
        assert_eq!(search_change(true, true, &s), None, "a second bar's panel");
        assert_eq!(search_change(false, true, &s), Some(false));
        assert_eq!(search_change(false, false, &s), None, "a command's search goes on");
        assert_eq!(search_change(true, false, &BluetoothState { discovering: true, ..s.clone() }), None);
        assert_eq!(search_change(true, false, &BluetoothState { powered: false, ..s }), None);
    }
    use super::*;

    #[test]
    fn device_icons() {
        assert_eq!(device_icon("audio-headset"), "headphones");
        assert_eq!(device_icon("input-keyboard"), "keyboard");
        assert_eq!(device_icon("input-mouse"), "pointer");
        assert_eq!(device_icon(""), "bluetooth");
        assert_eq!(device_icon("Audio-Card"), "headphones");
        assert!(contains_ci("input-Gaming", "gaming") && !contains_ci("ab", "abc"));
    }

    #[test]
    fn chips_show_the_one_device_or_how_many() {
        let device = |name: &str, connected| {
            let mut d = BluetoothDevice::default();
            d.name = name.into();
            d.connected = connected;
            d
        };
        let mut s = BluetoothState { available: true, powered: true, devices: vec![device("Keyboard", false)], ..Default::default() };
        assert_eq!(shown(&s), Shown::Nothing);
        s.devices.push(device("Buds", true));
        assert!(matches!(shown(&s), Shown::One(d) if d.name == "Buds"));
        s.devices.push(device("Mouse", true));
        s.devices.push(device("Pad", true));
        assert_eq!(shown(&s), Shown::Several(3));
    }

    fn device(name: &str, icon: &str, connected: bool, paired: bool, battery: Option<u8>) -> BluetoothDevice {
        let mut d = BluetoothDevice::default();
        d.name = name.into();
        d.icon = icon.into();
        d.connected = connected;
        d.paired = paired;
        d.battery = battery;
        d.address = format!("AA:{name}");
        d
    }

    #[test]
    fn the_giant_names_the_first_connected_device_and_its_battery() {
        let s = BluetoothState {
            available: true,
            powered: true,
            devices: vec![
                device("WH-1000XM5", "audio-headset", true, true, Some(72)),
                device("MX Master 3", "input-mouse", true, true, Some(45)),
                device("K380 Keyboard", "input-keyboard", false, true, Some(88)),
                device("Pixel 9", "phone", false, false, None),
            ],
            ..Default::default()
        };
        let f = poster_facts(&s, (10, 30));
        assert_eq!((f.word.as_str(), f.right.as_str()), ("WH-1000XM5", "72%"));
        assert_eq!(f.fig.as_deref(), Some("02 / 03"));
        assert_eq!(f.sub_left.as_deref(), Some("MX Master 3 also connected"));
        assert_eq!(f.sub_right.as_deref(), Some("HEADPHONES"));
        assert_eq!(f.tick, Tick::Primary);
        let strip = f.strip.expect("a connected device has a strip");
        assert_eq!((strip.big.as_str(), strip.pill.as_str(), strip.bad), ("72%", "Headphones", false));
        assert_eq!(strip.big_fixed_w, Some(STRIP_BIG_FIXED_W_PX));
        assert_eq!((strip.side.big.as_str(), strip.side.sub.as_str()), ("1", "Found"));
    }

    #[test]
    fn no_battery_reports_the_count_never_a_fake_zero() {
        let s = BluetoothState {
            available: true,
            powered: true,
            devices: vec![device("K380 Keyboard", "input-keyboard", true, true, None)],
            ..Default::default()
        };
        let f = poster_facts(&s, (10, 30));
        assert_eq!(f.right.as_str(), "Connected");
        assert_eq!(f.sub_left.as_deref(), Some("The only device connected"));
        let strip = f.strip.expect("a connected device has a strip");
        assert_eq!((strip.big.as_str(), strip.big_fixed_w), ("1", None));
        assert!(!strip.bad);
    }

    #[test]
    fn a_critical_battery_turns_the_giant_and_strip_coral() {
        let s = BluetoothState {
            available: true,
            powered: true,
            devices: vec![device("WH-1000XM5", "audio-headset", true, true, Some(8))],
            ..Default::default()
        };
        let f = poster_facts(&s, (10, 30));
        assert!(f.right_bad);
        assert_eq!(f.tick, Tick::Coral);
        assert_eq!(f.sub_left.as_deref(), Some("Battery is nearly empty"));
        let strip = f.strip.expect("a connected device has a strip");
        assert!(strip.bad);
        assert_eq!(strip.eyebrow.as_str(), "Battery · low");
    }

    #[test]
    fn nothing_on_falls_back_to_the_moment() {
        let searching = BluetoothState {
            available: true,
            powered: true,
            discovering: true,
            devices: vec![device("Pixel 9", "phone", false, false, None), device("Smart Plug", "", false, false, None)],
            ..Default::default()
        };
        let f = poster_facts(&searching, (10, 30));
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Nearby", "2 found"));
        assert_eq!(f.sub_right.as_deref(), Some("SEARCHING"));
        assert!(f.strip.is_none());
        let off = BluetoothState { available: true, powered: false, ..Default::default() };
        let f = poster_facts(&off, (10, 30));
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Bluetooth", "Off"));
        assert!(f.right_bad && f.strip.is_none());
        let gone = BluetoothState::default();
        let f = poster_facts(&gone, (10, 30));
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Adapter", "Missing"));
        assert_eq!(f.tick, Tick::Coral);
        let empty = BluetoothState { available: true, powered: true, ..Default::default() };
        let f = poster_facts(&empty, (10, 30));
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Nothing", "connected"));
        assert_eq!(f.fig.as_deref(), Some("00 / 00"));
    }

    #[test]
    fn long_names_cap_at_a_word_boundary() {
        assert_eq!(short_name("WH-1000XM5 Wireless Noise Cancelling"), "WH-1000XM5");
        assert_eq!(short_name("K380"), "K380");
        assert_eq!(short_name("Supercalifragilisticexpialidocious"), "Supercalifragilistic".chars().take(18).collect::<String>());
    }

    #[test]
    fn the_bar_keeps_its_glyph_until_a_chip_is_picked() {
        let l = bar_look(&Arc::new(ShellConfig::default()));
        assert_eq!(l, BarLook { style: BluetoothBar::Icon, width: BLUETOOTH_BAR_WIDTH as f32 });
        let mut c = ShellConfig::default();
        c.plugins.settings.insert(ID.into(), toml::from_str("bar_style = \"battery\"\nbar_width = 9999").unwrap());
        assert_eq!(bar_look(&Arc::new(c)), BarLook { style: BluetoothBar::Battery, width: BLUETOOTH_BAR_WIDTH_RANGE.1 as f32 });
    }
}
