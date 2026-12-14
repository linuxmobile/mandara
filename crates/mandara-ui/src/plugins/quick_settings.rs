//! Quick settings: a tonal card of stateful toggle tiles for the sidebar
//! (Wi-Fi, Bluetooth, light/dark appearance, keep-awake, night light, mute
//! all sound, presentation mode when its plugin is on, and
//! KeePassXC when it's installed), a screen brightness slider (laptop
//! backlight or DDC/CI monitors) in a nested card, an optional brightness
//! chip for the bar, plus the keep-awake command.
//!
//! The layout follows Material 3 Expressive: tonal containers instead of
//! lines, a seated glyph over the state word in every tile, a grid that
//! wraps to one column when the card is narrow, and one strong tone (the
//! header's and the slider's glyph seats). A tile's visible surface is a
//! child of its interactive frame, so a containing surface (the main menu's
//! decorated tiles) can paint its own frame behind it without overriding
//! the tile's tone.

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
use super::panel_fx::{readable, rim};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::tabular_nums;
use crate::hub::hub;
use crate::icons::icon;
use crate::kit::{alpha, metrics, text, tokens};
use crate::state::{config, update_config};

pub const ID: &str = "quick-settings";

/// The brightness slider's id (its drag state in [`crate::slider_model`]).
const BRIGHTNESS_SLIDER: &str = "qs-brightness";
/// Gap between the brightness label line and its slider.
const BRIGHTNESS_ROW_GAP_PX: f32 = 6.0;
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
/// Radius of a block nested in the card: a toggle tile, the brightness card.
const BLOCK_RADIUS_PX: f32 = 16.0;
/// A glyph seat's corner radius as a share of its side, and its glyph's.
const SEAT_RADIUS_SHARE: f32 = 0.36;
const SEAT_GLYPH_SHARE: f32 = 0.5;
/// The header's glyph seat.
const HEADER_SEAT_PX: f32 = 40.0;
/// The brightness row's glyph seat.
const BRIGHTNESS_SEAT_PX: f32 = 28.0;
/// The narrowest a toggle tile gets: below two of them the grid wraps to
/// one column, so a tile never squeezes its label away.
const TILE_MIN_W_PX: f32 = 118.0;
/// A toggle tile's glyph seat.
const TILE_SEAT_PX: f32 = 30.0;
/// Opacity of a tile whose hardware isn't available here.
const UNAVAILABLE_OPACITY: f32 = 0.6;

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

/// A quick toggle: a rounded tonal tile with a seated glyph, its label and
/// the state named under it. The visible surface is a child of the
/// interactive frame so a decorating container can paint its frame behind
/// the tile without overriding the tile's own tone (and its own hover).
#[allow(clippy::too_many_arguments)]
fn quick_tile(
    id: &'static str,
    icon_name: &'static str,
    label: SharedString,
    detail: Option<String>,
    state: TileState,
    palette: &MandaraPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (fill, label_ink, detail_ink, seat_fill, seat_ink) = match state {
        TileState::On => (palette.primary_container, palette.on_surface, readable(palette.primary, palette), palette.primary, palette.on_primary),
        TileState::Pending => (
            palette.surface_container_high,
            palette.on_surface,
            palette.on_surface_variant,
            palette.primary.with_alpha(alpha::SELECTED),
            readable(palette.primary, palette),
        ),
        TileState::Off | TileState::Unavailable => (
            palette.surface_container_high,
            palette.on_surface,
            palette.on_surface_variant,
            palette.surface_container,
            palette.on_surface_variant,
        ),
    };
    let hover = fill.mix(label_ink, alpha::HOVER_FILLED);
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
        .rounded(px(crate::style::radius(BLOCK_RADIUS_PX)))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .when(state == TileState::Unavailable, |el| el.opacity(UNAVAILABLE_OPACITY))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(crate::style::radius(BLOCK_RADIUS_PX)))
                .bg(fill.hsla())
                .hover(move |s| s.bg(hover.hsla())),
        )
        .child(seat(icon_name, TILE_SEAT_PX, seat_fill, seat_ink))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::SEMIBOLD).text_color(label_ink.hsla()).truncate().child(label))
                .when_some(detail, |el, d| el.child(div().text_size(px(text::CAPTION)).text_color(detail_ink.hsla()).truncate().child(d))),
        )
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
    palette: &MandaraPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    decorate(quick_tile(id, icon, label.into(), detail, state, palette, on_click), id, state == TileState::On)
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
    let presentation = {
        let cfg = config(cx).read(cx).snapshot();
        cx.global::<mandara_plugins::PluginRegistry>().is_enabled(super::presentation::ID, &cfg.plugins)
    };
    on += usize::from(presentation && super::presentation::active(cx));
    on += usize::from(crate::keepassxc_prompt::available(cx) && crate::keepassxc_prompt::unlocked(cx));
    on
}

/// The sidebar card: a header with the one strong tone, then the toggles
/// and the brightness slider.
pub fn tiles(palette: &MandaraPalette, cx: &mut App) -> gpui::AnyElement {
    let on = active_count(cx);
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
                .child(seat("grid", HEADER_SEAT_PX, palette.primary_container, readable(palette.primary, palette)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).truncate().child(mandara_i18n::t("Quick settings")))
                        .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(mandara_i18n::tf("{count} on", &[("count", &on)]))),
                ),
        )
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
        Some(if wifi_pending {
            mandara_i18n::t("Connecting…").into()
        } else if net.wifi_enabled && !net.primary.is_empty() {
            net.primary.clone()
        } else if net.wifi_enabled {
            mandara_i18n::t("On").into()
        } else {
            mandara_i18n::t("Off").into()
        }),
        tile_state(wifi_on, wifi_pending, true),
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
        Some(if cfg!(target_os = "freebsd") {
            mandara_i18n::t("Not available here").into()
        } else if !bt.powered {
            mandara_i18n::t("Off").into()
        } else if bt.connected_count() > 0 {
            mandara_i18n::tf("{count} connected", &[("count", &bt.connected_count())])
        } else {
            mandara_i18n::t("On").into()
        }),
        tile_state(bt.powered, false, bt_available),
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
        Some(mandara_i18n::t("Appearance").into()),
        tile_state(dark, false, true),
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
        Some(if awake { mandara_i18n::t("On").into() } else { mandara_i18n::t("Off").into() }),
        tile_state(awake, false, true),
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
        Some(if night { mandara_i18n::t("Warm").into() } else { mandara_i18n::t("Off").into() }),
        tile_state(night, false, true),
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
        Some(if all_muted { mandara_i18n::t("All sound muted").into() } else { mandara_i18n::t("Off").into() }),
        tile_state(all_muted, false, true),
        palette,
        |_, cx| {
            if let Some(s) = crate::hub::hub(cx).read(cx).audio_service.clone() {
                s.send(mandara_services::AudioCommand::ToggleMuteAll);
            }
        },
    ));
    // Presentation mode (when its plugin is on) and KeePassXC (when
    // it's installed and Mandara's dialog is on) join the grid.
    let presentation = {
        let cfg = config(cx).read(cx).snapshot();
        cx.global::<mandara_plugins::PluginRegistry>().is_enabled(super::presentation::ID, &cfg.plugins)
    }
    .then(|| {
        let on = super::presentation::active(cx);
        decorated_toggle(
            &decorate,
            "qs-presentation",
            "monitor",
            mandara_i18n::t("Presenting"),
            Some(if on { mandara_i18n::t("On").into() } else { mandara_i18n::t("Off").into() }),
            tile_state(on, false, true),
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
            Some(if open { mandara_i18n::t("Unlocked").into() } else { mandara_i18n::t("Unlock").into() }),
            tile_state(open, false, true),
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
    // Screen brightness, when this machine can change it.
    let brightness = crate::osd::brightness_level(cx).map(|level| {
        let shown = crate::slider_model::held(&BRIGHTNESS_SLIDER.into()).unwrap_or(level);
        let soft = crate::soft_brightness::software(cx);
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
        tonal_card(palette.surface_container, BLOCK_RADIUS_PX, palette)
            .p(px(tokens::SM))
            .flex()
            .flex_col()
            .gap(px(BRIGHTNESS_ROW_GAP_PX))
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(tokens::SM))
                    .child(seat("sun", BRIGHTNESS_SEAT_PX, palette.primary_container, readable(palette.primary, palette)))
                    .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(mandara_i18n::t("Brightness")))
                    .child(div().flex_none().font_features(tabular_nums()).text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(readable(palette.primary, palette).hsla()).child(ltr_isolate(&format!("{}%", (shown * PERCENT).round())))),
            )
            .child(super::panel_fx::big_slider(BRIGHTNESS_SLIDER, level, "sun", false, palette, |v, _, cx| crate::osd::set_brightness(v, cx)).children(marker))
            .children(chip.map(|amount| {
                super::panel_fx::chip(
                    "sun",
                    format!("{} {}", mandara_i18n::t("Software dimming"), ltr_isolate(&format!("{amount}%"))),
                    readable(palette.primary, palette),
                    palette,
                )
            }))
            .children(zone.map(|z| div().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(format!("{} {}", mandara_i18n::t("Software dimming"), ltr_isolate(&format!("0–{}%", (z * PERCENT).round()))))))
            .when(soft, |el| el.child(div().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(mandara_i18n::t("Below the hardware floor, dimming is software-based"))))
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
