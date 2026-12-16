//! Quick settings: a poster card of stateful toggle tiles for the sidebar
//! (Wi-Fi, Bluetooth, light/dark appearance, keep-awake, night light, mute
//! all sound, presentation mode when its plugin is on, and
//! KeePassXC when it's installed), the screen brightness (laptop
//! backlight or DDC/CI monitors) as its primary strip, an optional
//! brightness chip for the bar, plus the keep-awake command.
//!
//! The layout follows the shipped posters at sidebar width: a badge
//! header whose sub-line is the Wi-Fi identity, the on-count in the
//! toggles eyebrow, at most one consequence sub-row, then the tiles — on is the
//! filled primary tile with a check, off carries no state word, and a
//! detail line survives only where it informs (recipients, Warm,
//! Unlocked, Connecting…). A tile's visible surface is a child of its
//! interactive frame, so a containing surface (the main menu's decorated
//! tiles) can paint its own frame behind it without overriding the tile's
//! tone.

use std::rc::Rc;

use gpui::{
    App, Bounds, Div, FontWeight, Global, InteractiveElement as _, IntoElement, ParentElement, ScrollDelta, ScrollEvent, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled, Window, canvas, div, point, prelude::FluentBuilder as _, px,
};
use mandara_core::ToGpui as _;
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, PluginInstance, PluginManifest, PluginRegistry};
use mandara_services::{BluetoothCommand, NetworkCommand};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::fn_view;
use super::panel_fx::{BADGE_APP, BADGE_CPU, BADGE_GPU, BADGE_MEMORY, BadgeFit, readable, rim, shape_badge};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{fonts, tabular_nums};
use crate::hub::hub;
use crate::icons::icon;
use crate::kit::{alpha, metrics, text, tokens};
use crate::state::{config, update_config};

pub const ID: &str = "quick-settings";

/// The brightness slider's id (its drag state in [`crate::slider_model`]).
const BRIGHTNESS_SLIDER: &str = "qs-brightness";
const PERCENT: f32 = 100.0;
/// Scrolling on the bar chip moves the brightness by this much a notch,
/// like the brightness keys' default step.
const CHIP_SCROLL_STEP: f32 = 0.05;
/// The bar chip's brightness writes, coalesced like a slider's.
const CHIP_SCROLL_KEY: &str = "quick-settings-brightness-chip";
/// Scroll smaller than this (a touchpad's settle) changes nothing.
const CHIP_SCROLL_DEAD_ZONE: f32 = 0.01;
/// Ink of the band over the software part of the brightness track: visible
/// against both the fill and the rest of the track without hiding either.
const SOFTWARE_BAND_ALPHA: f32 = 0.14;
/// Width of the hairline where hardware dimming ends and the overlay starts.
const SOFTWARE_TICK_W_PX: f32 = 2.0;
/// The bar chip's icon size and its gap to the percentage.
const BAR_ICON_PX: f32 = 15.0;
const BAR_GAP_PX: f32 = 5.0;

/// Radius of the sidebar card, its outermost container.
const CARD_RADIUS_PX: f32 = 20.0;
/// A glyph seat's corner radius as a share of its side, and its glyph's.
const SEAT_RADIUS_SHARE: f32 = 0.36;
const SEAT_GLYPH_SHARE: f32 = 0.5;
/// The narrowest a toggle tile gets: below two of them the grid wraps to
/// one column, so a tile never squeezes its label away.
const TILE_MIN_W_PX: f32 = 118.0;
/// A toggle tile's glyph seat.
const TILE_SEAT_PX: f32 = 30.0;
/// Opacity of a tile whose hardware isn't available here.
const UNAVAILABLE_OPACITY: f32 = 0.6;
/// Poster anatomy at sidebar width: the header's arch badge, the eyebrow
/// row's height and the pending dot.
const HEADER_BADGE_PX: f32 = 32.0;
const EYEBROW_H_PX: f32 = 16.0;
const DOT_PX: f32 = 8.0;
/// The tile shape badge's side and its check glyph.
const TILE_BADGE_PX: f32 = 30.0;
const TILE_CHECK_PX: f32 = 16.0;
/// Corner radii: an on tile tightens from the pill (the Session selection
/// morph), at the strip's radius scale.
const ON_TILE_RADIUS_PX: f32 = 20.0;
const TILE_PILL_RADIUS_PX: f32 = metrics::TILE_H / 2.0;
/// A detail line on a filled (on) tile, at this alpha of its ink.
const DETAIL_ON_ALPHA: f32 = 0.62;
/// The bad strip's coral (Mute all on): the posters' failed-strip coral at
/// strip lightness, with its dark ink.
const BAD_L: f32 = 0.8;
const BAD_C: f32 = 0.09;
const BAD_INK_L: f32 = 0.27;
const BAD_INK_C: f32 = 0.05;
/// One shape per tile kind, kept on every surface, and its pastel turn.
const BADGE_CIRCLE: BadgeFit = (mandara_core::shape::Shape::Circle, 0.55, 0.0);
const BADGE_SUNNY6: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, 0.52, 0.0);
const BADGE_BURST: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.3 }, 0.5, 0.0);
const BADGE_FLOWER5: BadgeFit = (mandara_core::shape::Shape::Flower { petals: 5, depth: 0.18 }, 0.5, 0.0);
const TURN_WIFI: u32 = 140;
const TURN_BLUETOOTH: u32 = 260;
const TURN_APPEARANCE: u32 = 40;
const TURN_AWAKE: u32 = 90;
const TURN_NIGHT: u32 = 20;
const TURN_MUTE: u32 = 300;
const TURN_PRESENT: u32 = 120;
const TURN_KEEPASS: u32 = 200;
const TURN_SUN: u32 = 320;
/// The brightness strip: padding, the big figure, its side badge and the
/// software pill's side padding; the sunny shape bleeding off its corner.
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_BIG_PX: f32 = 40.0;
const STRIP_BADGE_PX: f32 = 26.0;
const STRIP_PILL_PAD_X_PX: f32 = 14.0;
const STRIP_TINT_ALPHA: f32 = 0.62;
const STRIP_SUNNY_PX: f32 = 170.0;
const STRIP_SUNNY_BLEED_PX: f32 = 44.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
/// The sub-row's tick under the giant word.
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;

/// X offsets of a slider's software zone, from value 0 to `zone`, measured
/// from the slider's start. Mirrored with the track in right-to-left layouts.
fn software_zone_x(track: crate::slider_model::Track, zone: f32, width: f32, rtl: bool) -> (f32, f32) {
    (track.position_of(0.0, 0.0, width, rtl), track.position_of(zone, 0.0, width, rtl))
}

/// Percent of the current dimming the overlay supplies, when the displayed
/// value is inside the software zone. Derived from `shown` so a drag shows
/// the chip at once, without waiting for the write's echo, and hides it as
/// soon as the value is back above the ceiling. This is the same continuous
/// overlay opacity the shell paints, not the width of the software range.
fn software_chip(shown: f32, zone: Option<f32>, floor: f32) -> Option<u32> {
    zone.and_then(|z| (shown < z).then(|| (crate::soft_brightness::alpha_for(shown, floor, z) * PERCENT).round() as u32))
}

/// Holds the logind idle/sleep inhibitor while keep-awake is on.
#[derive(Default)]
pub struct KeepAwake(Option<mandara_services::session::Inhibitor>);
impl Global for KeepAwake {}

pub fn keep_awake_active(cx: &App) -> bool {
    cx.try_global::<KeepAwake>().is_some_and(|k| k.0.is_some())
}

pub fn set_keep_awake(on: bool, cx: &mut App) -> Result<bool, String> {
    if !cx.has_global::<KeepAwake>() {
        cx.set_global(KeepAwake::default());
    }
    if on && !keep_awake_active(cx) {
        let inhibitor = mandara_services::session::inhibit_idle("Keep awake")?;
        cx.global_mut::<KeepAwake>().0 = Some(inhibitor);
    } else if !on {
        // Dropping the inhibitor's fd releases the lock.
        cx.global_mut::<KeepAwake>().0 = None;
    }
    cx.refresh_windows();
    Ok(on)
}

/// How a quick toggle reads: what its fill, seat and state word say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TileState {
    On,
    /// Mute all is on: the one bad state, in the posters' coral.
    BadOn,
    Off,
    /// A command is on its way (Wi-Fi connecting): the change isn't done yet.
    Pending,
    /// The hardware isn't here (Bluetooth without BlueZ).
    Unavailable,
}

fn tile_state(active: bool, pending: bool, available: bool) -> TileState {
    if !available {
        TileState::Unavailable
    } else if pending {
        TileState::Pending
    } else if active {
        TileState::On
    } else {
        TileState::Off
    }
}

/// A glyph on its rounded seat.
fn seat(icon_name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(side * SEAT_RADIUS_SHARE)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill, with no sheen of its own.
fn tonal_card(fill: Color, radius: f32, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(radius), Fill(fill, None), rim(palette), palette)
}

/// A quick toggle: a pill tile with one shape badge per kind, its label
/// and — only where the word carries information beyond on/off — a detail
/// line. On is the filled primary tile with a check (never the word
/// "On"); off is tonal with no state word at all. The visible surface is
/// a child of the interactive frame so a decorating container can paint
/// its frame behind the tile without overriding the tile's own tone (and
/// its own hover).
#[allow(clippy::too_many_arguments)]
fn quick_tile(
    id: &'static str,
    icon_name: &'static str,
    label: SharedString,
    detail: Option<String>,
    state: TileState,
    fit: BadgeFit,
    turn: u32,
    palette: &MandaraPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let hue = palette.urgent_coral.hue();
    let bad_fill = Color::oklch(BAD_L, BAD_C, hue);
    let bad_ink = Color::oklch(BAD_INK_L, BAD_INK_C, hue);
    let (fill, label_ink, detail_ink) = match state {
        TileState::On => (palette.primary, palette.on_primary, palette.on_primary.with_alpha(DETAIL_ON_ALPHA)),
        TileState::BadOn => (bad_fill, bad_ink, bad_ink.with_alpha(DETAIL_ON_ALPHA)),
        TileState::Pending | TileState::Off | TileState::Unavailable => (
            palette.surface_container_high,
            palette.on_surface,
            palette.on_surface_variant,
        ),
    };
    let radius = match state {
        TileState::On | TileState::BadOn => ON_TILE_RADIUS_PX,
        TileState::Pending | TileState::Off | TileState::Unavailable => TILE_PILL_RADIUS_PX,
    };
    let hover = fill.mix(label_ink, alpha::HOVER_FILLED);
    let filled = matches!(state, TileState::On | TileState::BadOn);
    div()
        .id(id)
        .relative()
        .flex_basis(px(TILE_MIN_W_PX))
        .flex_grow_1()
        .flex_shrink_1()
        .min_w(px(0.0))
        .h(px(metrics::TILE_H))
        .pad_start(px(tokens::MD))
        .pad_end(px(tokens::SM))
        .rounded(px(crate::style::radius(radius)))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .when(state == TileState::Unavailable, |el| el.opacity(UNAVAILABLE_OPACITY))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(crate::style::radius(radius)))
                .bg(fill.hsla())
                .hover(move |s| s.bg(hover.hsla())),
        )
        .child(if filled || state == TileState::Pending {
            shape_badge(icon_name, TILE_BADGE_PX, fit, turn, palette)
        } else {
            seat(icon_name, TILE_SEAT_PX, palette.surface_container, palette.on_surface_variant)
        })
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::SEMIBOLD).text_color(label_ink.hsla()).truncate().child(label))
                .when_some(detail, |el, d| el.child(div().text_size(px(text::CAPTION)).text_color(detail_ink.hsla()).truncate().child(d))),
        )
        .when(filled, |el| el.child(icon("check", TILE_CHECK_PX, label_ink)))
        .when(state == TileState::Pending, |el| {
            el.child(div().size(px(DOT_PX)).flex_none().rounded_full().bg(readable(palette.primary, palette).hsla()))
        })
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Keep toggle behavior shared while a menu supplies only its frame.
#[allow(clippy::too_many_arguments)]
fn decorated_toggle(
    decorate: &impl Fn(Stateful<Div>, &'static str, bool) -> Stateful<Div>,
    id: &'static str,
    icon: &'static str,
    label: impl Into<SharedString>,
    detail: Option<String>,
    state: TileState,
    fit: BadgeFit,
    turn: u32,
    palette: &MandaraPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let active = matches!(state, TileState::On | TileState::BadOn);
    decorate(quick_tile(id, icon, label.into(), detail, state, fit, turn, palette, on_click), id, active)
}

/// The header's summary: how many of the toggles are on.
fn active_count(cx: &App) -> usize {
    let mut on = {
        let h = hub(cx).read(cx);
        usize::from(h.network.wifi_enabled) + usize::from(h.bluetooth.powered) + usize::from(h.audio.all_muted)
    };
    on += usize::from(config(cx).read(cx).get().theme.mode.is_dark());
    on += usize::from(keep_awake_active(cx));
    on += usize::from(crate::night_light::active(cx));
    on += usize::from(presentation_enabled(cx) && super::presentation::active(cx));
    on += usize::from(crate::keepassxc_prompt::available(cx) && crate::keepassxc_prompt::unlocked(cx));
    on
}

/// Whether Presentation mode's plugin is on (its tile and the count
/// follow it).
fn presentation_enabled(cx: &App) -> bool {
    let cfg = config(cx).read(cx).snapshot();
    cx.global::<mandara_plugins::PluginRegistry>().is_enabled(super::presentation::ID, &cfg.plugins)
}

/// The header's sub-line: the Wi-Fi identity, stated here once instead of
/// in the Wi-Fi tile.
fn wifi_subline(cx: &App) -> SharedString {
    let net = &hub(cx).read(cx).network;
    if net.connectivity == mandara_services::network::Connectivity::Connecting {
        mandara_i18n::t("Connecting to Wi-Fi…").into()
    } else if net.wifi_enabled && !net.primary.is_empty() {
        mandara_i18n::tf("{name} · connected", &[("name", &net.primary)]).into()
    } else if net.wifi_enabled {
        mandara_i18n::t("Wi-Fi is on").into()
    } else {
        mandara_i18n::t("Wi-Fi is off").into()
    }
}

/// The one consequence the tiles themselves do not state, when there is
/// one: the sub-row under the giant speaks only then, never as filler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Consequence {
    MutedAll,
    BluetoothUnavailable,
    SoftwareDimming,
    NoBrightness,
}

fn pick_consequence(all_muted: bool, bt_available: bool, software: bool, has_brightness: bool) -> Option<Consequence> {
    if all_muted {
        Some(Consequence::MutedAll)
    } else if !bt_available {
        Some(Consequence::BluetoothUnavailable)
    } else if software {
        Some(Consequence::SoftwareDimming)
    } else if !has_brightness {
        Some(Consequence::NoBrightness)
    } else {
        None
    }
}

fn consequence_text(c: Consequence) -> SharedString {
    match c {
        Consequence::MutedAll => mandara_i18n::t("All sound muted · your own mutes are kept").into(),
        Consequence::BluetoothUnavailable => mandara_i18n::t("Bluetooth isn't available here").into(),
        Consequence::SoftwareDimming => mandara_i18n::t("Below the hardware floor, dimming is software-based").into(),
        Consequence::NoBrightness => mandara_i18n::t("No display brightness on this machine").into(),
    }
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

/// The sidebar card, as a poster at sidebar width: the arch badge header
/// (its sub-line is the Wi-Fi identity), the toggles eyebrow with the
/// on-count, the one consequence sub-row, then the toggles and the
/// brightness strip.
pub fn tiles(palette: &MandaraPalette, cx: &mut App) -> gpui::AnyElement {
    let on = active_count(cx);
    let all_muted = hub(cx).read(cx).audio.all_muted;
    let consequence = pick_consequence(
        all_muted,
        !cfg!(target_os = "freebsd"),
        crate::soft_brightness::software(cx),
        crate::osd::brightness_level(cx).is_some(),
    );
    let bad = matches!(consequence, Some(Consequence::MutedAll));
    let mono = fonts(cx).mono.clone();
    let tick_ink = if bad { readable(palette.urgent_coral, palette) } else { readable(palette.primary, palette) };
    let fig_ink = if bad { tick_ink } else { palette.on_surface };
    tonal_card(palette.surface_container_low, CARD_RADIUS_PX, palette)
        .p(px(tokens::LG))
        .flex()
        .flex_col()
        .gap(px(tokens::MD))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(tokens::MD))
                .child(shape_badge("grid", HEADER_BADGE_PX, BADGE_APP, 0, palette))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_size(px(text::CAPTION))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.on_surface_variant.hsla())
                                .child(mandara_i18n::t("Quick settings").to_uppercase()),
                        )
                        .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).whitespace_nowrap().truncate().child(wifi_subline(cx))),
                ),
        )
        .child(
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
                        .child(mandara_i18n::t("Toggles").to_uppercase()),
                )
                .child(
                    div()
                        .font_family(mono.clone())
                        .font_features(tabular_nums())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(fig_ink.hsla())
                        .child(ltr_isolate(&mandara_i18n::tf("{count} on", &[("count", &on)]))),
                ),
        )
        .when_some(consequence, |el, c| {
            el.child(
                div()
                    .row()
                    .items_center()
                    .gap(px(tokens::SM))
                    .child(div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(tick_ink.hsla()))
                    .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(consequence_text(c))),
            )
        })
        .child(tiles_with(palette, cx, |tile, _, _| tile))
        .into_any_element()
}

/// Reuse the same controls with the containing surface's card decoration.
/// Sidebar callers retain the ordinary quick-toggle appearance.
pub(super) fn tiles_with(
    palette: &MandaraPalette,
    cx: &mut App,
    decorate: impl Fn(Stateful<Div>, &'static str, bool) -> Stateful<Div>,
) -> gpui::AnyElement {
    let hub = hub(cx).read(cx);
    let (net, bt) = (&hub.network, &hub.bluetooth);
    let (wifi_on, bt_on) = (net.wifi_enabled, bt.powered);
    // While the connection is being made the tile says so with its seat,
    // without claiming the change is done.
    let wifi_pending = net.connectivity == mandara_services::network::Connectivity::Connecting;
    // FreeBSD has no BlueZ: the tile says so and does nothing.
    let bt_available = !cfg!(target_os = "freebsd");
    let dark = config(cx).read(cx).get().theme.mode.is_dark();
    let awake = keep_awake_active(cx);
    let night = crate::night_light::active(cx);
    let all_muted = hub.audio.all_muted;
    let mut grid: Vec<Stateful<Div>> = Vec::new();
    grid.push(decorated_toggle(
        &decorate,
        "qs-wifi",
        super::network::status_icon(net),
        mandara_i18n::t("Wi-Fi"),
        wifi_pending.then(|| mandara_i18n::t("Connecting…").to_string()),
        tile_state(wifi_on, wifi_pending, true),
        BADGE_CPU,
        TURN_WIFI,
        palette,
        move |_, cx| {
            if let Some(s) = super::hub_network(cx) {
                s.send(NetworkCommand::SetWifi(!wifi_on));
            }
        },
    ));
    grid.push(decorated_toggle(
        &decorate,
        "qs-bt",
        if bt.powered { "bluetooth" } else { "bluetooth-off" },
        mandara_i18n::t("Bluetooth"),
        if cfg!(target_os = "freebsd") {
            Some(mandara_i18n::t("Not available here").to_string())
        } else if bt.connected_count() > 0 {
            Some(mandara_i18n::tf("{count} connected", &[("count", &bt.connected_count())]).to_string())
        } else {
            None
        },
        tile_state(bt.powered, false, bt_available),
        BADGE_MEMORY,
        TURN_BLUETOOTH,
        palette,
        move |_, cx| {
            if let Some(s) = super::hub_bluetooth(cx).filter(|_| !cfg!(target_os = "freebsd")) {
                s.send(BluetoothCommand::SetPower(!bt_on));
            }
        },
    ));
    grid.push(decorated_toggle(
        &decorate,
        "qs-theme",
        if dark { "moon" } else { "sun" },
        if dark { mandara_i18n::t("Dark") } else { mandara_i18n::t("Light") },
        None,
        tile_state(dark, false, true),
        BADGE_CIRCLE,
        TURN_APPEARANCE,
        palette,
        |_, cx| {
            let mode = config(cx).read(cx).get().theme.mode.toggled();
            update_config(cx, |c| c.theme.mode = mode);
        },
    ));
    grid.push(decorated_toggle(
        &decorate,
        "qs-awake",
        "coffee",
        mandara_i18n::t("Keep awake"),
        None,
        tile_state(awake, false, true),
        BADGE_GPU,
        TURN_AWAKE,
        palette,
        move |_, cx| {
            let _ = set_keep_awake(!awake, cx);
        },
    ));
    grid.push(decorated_toggle(
        &decorate,
        "qs-night-light",
        "sunset",
        mandara_i18n::t("Night light"),
        night.then(|| mandara_i18n::t("Warm").to_string()),
        tile_state(night, false, true),
        BADGE_SUNNY6,
        TURN_NIGHT,
        palette,
        |_, cx| {
            crate::night_light::toggle(cx);
            cx.refresh_windows();
        },
    ));
    // Global mute (every output and app; `audio mute-all`).
    grid.push(decorated_toggle(
        &decorate,
        "qs-mute-all",
        if all_muted { "volume-off" } else { "volume-high" },
        mandara_i18n::t("Mute all"),
        None,
        if all_muted { TileState::BadOn } else { TileState::Off },
        BADGE_BURST,
        TURN_MUTE,
        palette,
        |_, cx| {
            if let Some(s) = crate::hub::hub(cx).read(cx).audio_service.clone() {
                s.send(mandara_services::AudioCommand::ToggleMuteAll);
            }
        },
    ));
    // Presentation mode (when its plugin is on) and KeePassXC (when
    // it's installed and Mandara's dialog is on) join the grid.
    let presentation = presentation_enabled(cx).then(|| {
        let on = super::presentation::active(cx);
        decorated_toggle(
            &decorate,
            "qs-presentation",
            "monitor",
            mandara_i18n::t("Presenting"),
            None,
            tile_state(on, false, true),
            BADGE_APP,
            TURN_PRESENT,
            palette,
            move |_, cx| super::presentation::set(!on, false, cx),
        )
    });
    let keepass = crate::keepassxc_prompt::available(cx).then(|| {
        let open = crate::keepassxc_prompt::unlocked(cx);
        decorated_toggle(
            &decorate,
            "qs-keepassxc",
            if open { "lock-open" } else { "key" },
            mandara_i18n::t("KeePassXC"),
            open.then(|| mandara_i18n::t("Unlocked").to_string()),
            tile_state(open, false, true),
            BADGE_FLOWER5,
            TURN_KEEPASS,
            palette,
            |_, cx| {
                if let Err(e) = crate::keepassxc_prompt::open(None, cx) {
                    tracing::warn!("keepassxc: {e}");
                }
            },
        )
    });
    grid.extend(presentation);
    grid.extend(keepass);
    // Screen brightness, when this machine can change it: the primary
    // strip, its percentage stated once, the slider inside it.
    let mono = fonts(cx).mono.clone();
    let display = fonts(cx).display.clone();
    let brightness = crate::osd::brightness_level(cx).map(|level| {
        let shown = crate::slider_model::held(&BRIGHTNESS_SLIDER.into()).unwrap_or(level);
        let zone = crate::soft_brightness::software_zone(cx);
        let chip = software_chip(shown, zone, crate::soft_brightness::effective_floor(cx));
        // A tint over the software part of the track and a tick at
        // the hardware floor: the one slider reads as two ranges.
        let marker = zone.map(|zone| {
            let track = crate::slider::Size::Large.track();
            let d = crate::slider::Size::Large.dims();
            let rtl = crate::bidi::rtl();
            let band = palette.primary.with_alpha(SOFTWARE_BAND_ALPHA).hsla();
            let tick = palette.primary.hsla();
            canvas(|_, _, _| {}, move |bounds, _, window, _| {
                let (a, b) = software_zone_x(track, zone, f32::from(bounds.size.width), rtl);
                let (left, right) = (a.min(b), a.max(b));
                let y = (d.h - d.track_h) / 2.0;
                window.paint_quad(gpui::fill(
                    Bounds::new(point(bounds.origin.x + px(left), bounds.origin.y + px(y)), gpui::size(px(right - left), px(d.track_h))),
                    band,
                ).corner_radii(px(d.track_h / 2.0)));
                window.paint_quad(gpui::fill(
                    Bounds::new(point(bounds.origin.x + px(b - SOFTWARE_TICK_W_PX / 2.0), bounds.origin.y + px(y)), gpui::size(px(SOFTWARE_TICK_W_PX), px(d.track_h))),
                    tick,
                ).corner_radii(px(SOFTWARE_TICK_W_PX / 2.0)));
            })
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        });
        let ink = palette.on_primary;
        let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
        div()
            .relative()
            .overflow_hidden()
            .rounded(px(crate::style::radius(STRIP_RADIUS_PX)))
            .bg(palette.primary.hsla())
            .child(
                shape_div(mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                    .absolute()
                    .right(px(-STRIP_SUNNY_BLEED_PX))
                    .top(px(-STRIP_SUNNY_BLEED_PX)),
            )
            .child(
                div()
                    .relative()
                    .p(px(STRIP_PAD_PX))
                    .flex()
                    .flex_col()
                    .gap(px(tokens::SM))
                    .child(
                        div()
                            .row()
                            .items_center()
                            .justify_between()
                            .gap(px(tokens::MD))
                            .child(
                                div()
                                    .font_family(mono.clone())
                                    .text_size(px(text::CAPTION))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(on_tint.hsla())
                                    .child(mandara_i18n::t("Display brightness").to_uppercase()),
                            )
                            .child(
                                div()
                                    .row()
                                    .items_center()
                                    .gap(px(tokens::SM))
                                    .child(shape_badge("sun", STRIP_BADGE_PX, BADGE_CPU, TURN_SUN, palette))
                                    .child(
                                        div()
                                            .font_family(mono.clone())
                                            .text_size(px(text::CAPTION))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(on_tint.hsla())
                                            .child(if chip.is_some() { mandara_i18n::t("Software") } else { mandara_i18n::t("Backlight") }.to_uppercase()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .font_family(display.clone())
                            .text_size(px(STRIP_BIG_PX))
                            .line_height(px(STRIP_BIG_PX))
                            .font_weight(FontWeight::BLACK)
                            .font_features(tabular_nums())
                            .text_color(ink.hsla())
                            .child(ltr_isolate(&format!("{}%", (shown * PERCENT).round()))),
                    )
                    .child(
                        crate::slider::slider(
                            BRIGHTNESS_SLIDER.into(),
                            level,
                            crate::slider::Size::Large,
                            crate::slider::Look { icon: None, muted: false, fill: Some(ink), ..Default::default() },
                            palette,
                            |v, _, cx| crate::osd::set_brightness(v, cx),
                        )
                        .children(marker),
                    )
                    .children(chip.map(|amount| {
                        div()
                            .rounded_full()
                            .bg(ink.hsla())
                            .px(px(STRIP_PILL_PAD_X_PX))
                            .py(px(tokens::SM))
                            .text_size(px(text::BODY_S))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.primary.hsla())
                            .child(mandara_i18n::tf("Software dimming {amount}%", &[("amount", &amount)]))
                    })),
            )
    });
    div()
        .flex()
        .flex_col()
        .gap(px(tokens::MD))
        .child(div().row().flex_wrap().gap(px(tokens::SM)).children(grid))
        .children(brightness)
        .into_any_element()
}

/// The bar chip's readout, kept pure for the test.
fn brightness_chip_text(level: f32) -> String {
    format!("{}%", (level * PERCENT).round())
}

/// The brightness after scrolling `notches` (up is brighter) from `level`.
fn scrolled_brightness(level: f32, notches: f32) -> Option<f32> {
    (notches.abs() > CHIP_SCROLL_DEAD_ZONE).then(|| (level + notches.signum() * CHIP_SCROLL_STEP).clamp(0.0, 1.0))
}

/// A small bar chip so brightness is reachable without opening the sidebar:
/// scroll on it to change the brightness. The sun turns accent-coloured
/// while part of the dimming is software-based.
fn brightness_chip(palette: &MandaraPalette, cx: &App) -> gpui::AnyElement {
    // The level scrolled to while the hardware catches up.
    let level = crate::slider_model::shown(&gpui::ElementId::from(CHIP_SCROLL_KEY), crate::osd::brightness_level(cx).unwrap_or(0.0));
    let soft = crate::soft_brightness::software(cx);
    let ink = if soft { palette.primary } else { palette.on_surface };
    div()
        .flex()
        .items_center()
        .gap(px(BAR_GAP_PX))
        .child(crate::icons::icon("sun", BAR_ICON_PX, ink))
        .child(div().font_features(tabular_nums()).text_size(px(text::LABEL)).text_color(palette.on_surface.hsla()).child(ltr_isolate(&brightness_chip_text(level))))
        .on_scroll(|e: &ScrollEvent, window, cx| {
            let notches = match e.delta {
                ScrollDelta::Lines(l) => l.y,
                ScrollDelta::Pixels(p) => f32::from(p.y) / super::audio::SCROLL_PX_PER_LINE,
            };
            let key = gpui::ElementId::from(CHIP_SCROLL_KEY);
            // From the level last stepped to, so notches faster than the
            // hardware reports back still add up.
            let current = crate::osd::brightness_level(cx).map(|level| crate::slider_model::target(&key, level));
            if let Some(level) = current.and_then(|level| scrolled_brightness(level, notches)) {
                crate::slider_model::nudge(&key, level, Rc::new(|level, _, cx| crate::osd::set_brightness(level, cx)), window, cx);
            }
        })
        .into_any_element()
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, mandara_i18n::tk("Quick settings"), mandara_i18n::tk("Toggles for the sidebar"),None), |window, cx, _| {
        // The bar view reads only statics and the config snapshot; `set_level`
        // refreshes windows, so no timer is needed to keep it current.
        let bar = fn_view(None, |palette, _, cx| brightness_chip(palette, cx), window, cx);
        let sidebar = fn_view(None, |palette, _, cx| tiles(palette, cx), window, cx);
        PluginInstance {
            bar: Some(bar),
            sidebar: Some(sidebar),
            on_click: Some(Rc::new(|_, cx| crate::state::shell(cx).update(cx, |s, cx| s.set_sidebar(true, cx)))),
            ..PluginInstance::empty()
        }
    });
    // The tiles read the hub and settings; nothing outside the view.
    r.sidebar_card(ID, mandara_plugins::CardRelease::Views);
    r.command(
        ID,
        CommandSpec::new("keep-awake", mandara_i18n::tk("Block idle and sleep (logind inhibitor)"), |a, cx| {
            let on = match a.str(0)? {
                "toggle" => !keep_awake_active(cx),
                other => matches!(other, "on" | "true" | "1"),
            };
            Ok(json!({ "keep_awake": set_keep_awake(on, cx)? }))
        })
        .arg(ArgSpec::required("state", ArgKind::Enum, mandara_i18n::tk("on / off / toggle")).choices(&["on", "off", "toggle"])),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_chip_rounds_the_brightness_percentage() {
        assert_eq!(brightness_chip_text(0.5), "50%");
        assert_eq!(brightness_chip_text(0.0), "0%");
        assert_eq!(brightness_chip_text(1.0), "100%");
    }

    #[test]
    fn scrolling_the_chip_steps_the_brightness() {
        let percent = |level: f32, notches: f32| scrolled_brightness(level, notches).map(|v| (v * PERCENT).round());
        assert_eq!(percent(0.5, 1.0), Some(55.0));
        assert_eq!(percent(0.5, -3.0), Some(45.0), "one step per scroll event, whatever its size");
        assert_eq!(percent(0.98, 1.0), Some(100.0));
        assert_eq!(percent(0.02, -1.0), Some(0.0));
        assert_eq!(scrolled_brightness(0.5, 0.005), None, "a touchpad's settle changes nothing");
    }

    /// The chip tracks the displayed value, not a delayed hardware echo.
    #[test]
    fn the_chip_follows_the_displayed_value() {
        let floor = 0.2 / 3.0;
        assert_eq!(software_chip(0.1, Some(0.2), floor), Some(25));
        assert_eq!(software_chip(0.0, Some(0.2), floor), Some(100));
        assert_eq!(software_chip(0.2, Some(0.2), floor), None);
        assert_eq!(software_chip(0.3, Some(0.2), floor), None);
        assert_eq!(software_chip(0.1, None, floor), None);
    }

    #[test]
    fn the_sub_row_speaks_only_with_a_consequence_in_priority() {
        assert_eq!(pick_consequence(false, true, false, true), None, "the calm state has no filler line");
        assert_eq!(pick_consequence(true, false, true, false), Some(Consequence::MutedAll));
        assert_eq!(pick_consequence(false, false, true, false), Some(Consequence::BluetoothUnavailable));
        assert_eq!(pick_consequence(false, true, true, false), Some(Consequence::SoftwareDimming));
        assert_eq!(pick_consequence(false, true, false, false), Some(Consequence::NoBrightness));
    }

    /// The marker follows the handle's travel and mirrors with the slider.
    #[test]
    fn the_software_zone_follows_the_track_and_its_mirror() {
        let track = crate::slider::Size::Large.track();
        let width = 260.0;
        let (start, end) = software_zone_x(track, 0.2, width, false);
        assert!((start - track.start_inset).abs() < 1e-3);
        assert!((end - track.position_of(0.2, 0.0, width, false)).abs() < 1e-3);
        let (rtl_start, rtl_end) = software_zone_x(track, 0.2, width, true);
        assert!((width - rtl_start - track.start_inset).abs() < 1e-3);
        assert!(((rtl_start - rtl_end).abs() - (start - end).abs()).abs() < 1e-3);
    }
}
