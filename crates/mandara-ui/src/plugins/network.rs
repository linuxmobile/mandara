//! Network plugin (NetworkManager): connectivity icon in the bar (or a chip
//! with the network's name and / or its signal, `bar_style`); a poster panel
//! with the current connection as one giant word (its name → signal), the
//! live throughput on a primary strip, the Wi-Fi radio switch and rescan in
//! the header, saved VPNs as separated pill rows with a connect switch, and
//! nearby networks as pill rows with a shape badge per band and a connect
//! action.
//!
//! The panel follows the shipped posters (Fetch, Translator, CI, Session,
//! Clock, Clipboard): a giant word, a primary strip with the sunny shape
//! bleeding off its corner, separated pill rows and a footer hint — every
//! fact stated once, in one home.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::SharedString;
use gpui::{AnyElement, App, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement, StatefulInteractiveElement as _, Styled, canvas, div, prelude::FluentBuilder as _, px, size};
use mandara_config::ShellConfig;
use mandara_config::bar_display::{BarDisplay, NETWORK_BAR_WIDTH, NETWORK_BAR_WIDTH_RANGE, NetworkBar};
use mandara_core::ToGpui;
use mandara_i18n::{Lang, t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::nm_admin::{self, DbusNm, VpnInfo};
use mandara_services::network::{AccessPoint, Connectivity, NetworkCommand, NetworkState, strength_tier};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::bar_chip;
use super::panel_fx::{self, BADGE_APP, BadgeFit, Cached, GROUP_PAD_PX, GROUP_ROW_RADIUS_PX, empty_state, grouped_rows, percent_text, pill_button, readable, redraw_in, rim, shape_badge, signal_bars};
use super::settings_cache::{ConfigSettings, SettingsCache};
use super::{domain_view, domain_view_observing, json, on_panel_shown};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{UNBOUNDED, tabular_nums};
use crate::hub::Domains;
use crate::hub::hub;
use crate::icons::icon;
use crate::kit::{icon_button, reveal, text, tokens};
use crate::state::update_config;
use crate::widgets::system::format_bytes;

pub const ID: &str = "network";

/// Poster width, as in Fetch / Translator / CI / Clock / Clipboard.
const PANEL_W: f32 = 500.0;
/// Panel height before the first layout pass.
const INITIAL_PANEL_H: f32 = 360.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Opening the panel looks for networks at most this often.
const SCAN_COOLDOWN: Duration = Duration::from_secs(15);

/// An outer tonal card (the empty networks state): its radius and padding.
const CARD_RADIUS_PX: f32 = 20.0;
const CARD_PAD_PX: f32 = tokens::SM;
/// Separated pill rows: height, the gap between them, side padding and the
/// gap between a row's badge, its text and its trailing control. A row's
/// corners are a pill (half its height), morphing to the rounded radius
/// when filled (a connected VPN) and tightening while pressed.
const ROW_H: f32 = 56.0;
const ROW_PRESS_RADIUS_PX: f32 = 12.0;
const LIST_GAP: f32 = tokens::SM;
const ROW_PAD_X_PX: f32 = tokens::SM + 2.0;
const ROW_INNER_GAP_PX: f32 = tokens::MD;
/// Gap between a row's title and its supporting line.
const ROW_TEXT_GAP_PX: f32 = 3.0;
const ROW_TITLE_TEXT_PX: f32 = text::BODY + 0.5;
/// Gap between a small glyph and the text beside it.
const ROW_DETAIL_GAP_PX: f32 = tokens::XS + 1.0;
const LOCK_ICON_PX: f32 = 11.0;
/// The trailing "Connect" pill of a network row, and its tint.
const ROW_ACTION_H_PX: f32 = 26.0;
const ROW_ACTION_PAD_X_PX: f32 = 12.0;
const ACTION_FILL_ALPHA: f32 = 0.14;
/// Ink alpha on a filled-primary row's supporting line.
const SELECTED_META_ALPHA: f32 = 0.72;
/// A row's leading shape badge, and the connecting VPN's dot.
const BADGE_PX: f32 = 36.0;
const DOT_PX: f32 = 7.0;
/// The right column of a network row (strength over band) and its width.
const ROW_RIGHT_W_PX: f32 = 54.0;
const KINDWORD_TEXT_PX: f32 = 9.0;
/// Height of the "no networks" empty state.
const EMPTY_LIST_H: f32 = 112.0;

// Header: the arch badge, its height and the titles' gaps.
const HEADER_H_PX: f32 = 36.0;
const HEADER_BADGE_PX: f32 = 32.0;
const HEADER_TURN: u32 = 0;
const HEADER_GAP_PX: f32 = tokens::MD;
const HEADER_LINE_GAP_PX: f32 = 1.0;
/// The header's control group: a pill holding the rescan button and the
/// Wi-Fi switch, with its padding and the gap between them.
const CONTROLS_H_PX: f32 = 36.0;
const CONTROLS_PAD_PX: f32 = tokens::XS;
const CONTROLS_GAP_PX: f32 = tokens::XS;
/// Side of the rescan button.
const SCAN_BUTTON_PX: f32 = 28.0;

// Poster blocks, sized like the shipped posters (Clock's giant and strip):
// a giant word, a primary strip, section eyebrows and a footer.
const EYEBROW_H_PX: f32 = 16.0;
const SECTION_GAP_PX: f32 = tokens::SM;
/// The giant word: eyebrow gap, leading, the character-width estimate that
/// sizes the word to the panel, and the sub-row under it with its tick.
/// Network names run long (an SSID can be 32 characters), so the giant may
/// shrink below the other posters' floor before truncating.
const GIANT_EYEBROW_GAP_PX: f32 = tokens::SM;
const GIANT_LEADING: f32 = 1.15;
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_MIN_PX: f32 = 20.0;
const GIANT_MAX_PX: f32 = 44.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H_PX: f32 = 18.0;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
/// The strip: padding, radius, its big figure (rates carry units, so it
/// sits smaller than a clock's digits), the statement pill, the side
/// figure, the shape bleeding off its corner clear of the figure, and the
/// width estimates that drop the pill under the figure when a long rate
/// would squeeze it. A ticking rate figure reserves a fixed width (the
/// longest formatted rate, ten characters) and the wrap estimate uses the
/// longest possible pill, so neither the pill's place nor the strip's
/// height moves as the unit rolls B/s → KB/s → MB/s. Eyebrows and the
/// side sub are written in the ink at this alpha.
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_EYEBROW_H_PX: f32 = 16.0;
const STRIP_BIG_PX: f32 = 36.0;
const STRIP_BIG_ROW_H_PX: f32 = 42.0;
const STRIP_MAIN_H_PX: f32 = STRIP_EYEBROW_H_PX + tokens::XS + STRIP_BIG_ROW_H_PX;
const STRIP_PILL_TEXT_PX: f32 = 13.0;
const STRIP_PILL_PAD_X_PX: f32 = 14.0;
const STRIP_PILL_ROW_H_PX: f32 = 34.0;
const STRIP_PILL_GAP_PX: f32 = tokens::SM;
const STRIP_MAIN_WRAPPED_H_PX: f32 = STRIP_MAIN_H_PX + STRIP_PILL_GAP_PX + STRIP_PILL_ROW_H_PX;
const STRIP_SIDE_BIG_PX: f32 = 34.0;
const STRIP_SIDE_SMALL_PX: f32 = 20.0;
const STRIP_SIDE_SUB_PX: f32 = 9.5;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
const STRIP_BIG_CHAR_W: f32 = 0.7;
/// Width reserved for a ticking rate: ten characters ("999.9 MB/s") at
/// the big size.
const STRIP_BIG_FIXED_W_PX: f32 = 216.0;
const STRIP_PILL_CHAR_W: f32 = 0.5;
/// The longest pill the throughput strip can show ("↑ 999.9 MB/s", twelve
/// characters), for the wrap estimate.
const STRIP_PILL_MAX_W_PX: f32 = 12.0 * STRIP_PILL_TEXT_PX * STRIP_PILL_CHAR_W + STRIP_PILL_PAD_X_PX * 2.0;
/// The least room the side figure gets in the wrap estimate.
const STRIP_SIDE_EST_W: f32 = 100.0;
const STRIP_TINT_ALPHA: f32 = 0.62;
/// The strip's retarget spring: duration, travel and starting opacity.
const STRIP_ANIM: Duration = Duration::from_millis(420);
const ANIM_OFFSET_PX: f32 = 6.0;
const ANIM_MIN_OPACITY: f32 = 0.35;
/// Footer: its row height, the filled Turn-on pill (the Wi-Fi-off state's
/// one action), its label size and press/hover treatment.
const FOOTER_H_PX: f32 = 36.0;
const FOOTER_BTN_H_PX: f32 = 32.0;
const FOOTER_BTN_TEXT_PX: f32 = text::LABEL + 0.5;
const TURN_ON_ICON_PX: f32 = 13.0;
const TURN_ON_HOVER_LIFT: f32 = 0.04;
const TURN_ON_PRESS_RADIUS_PX: f32 = 14.0;

/// Bar status glyph and its alpha while disconnected.
const BAR_ICON_PX: f32 = 15.0;
const BAR_OFFLINE_ALPHA: f32 = 0.6;
/// Fixed width of a chip's strength figure, so `9%` → `10%` never shifts
/// its neighbours.
const BAR_STRENGTH_W_PX: f32 = 28.0;
/// Signal strength is reported in percent.
const PERCENT: f32 = 100.0;

/// Other Wi-Fi networks listed (`networks_shown`).
pub const DEFAULT_NETWORKS_SHOWN: i64 = 7;
pub const NETWORKS_SHOWN_RANGE: (i64, i64) = (1, 20);
/// Saved VPNs listed (`vpns_shown`).
pub const DEFAULT_VPNS_SHOWN: i64 = 4;
pub const VPNS_SHOWN_RANGE: (i64, i64) = (1, 20);
/// While the panel is open, saved VPNs are read again this often, so
/// profiles imported or removed elsewhere show up (a change in the
/// connected set reloads at once).
const VPN_REFRESH: Duration = Duration::from_secs(5);

/// Lower bounds of the 6 GHz and 5 GHz Wi-Fi bands.
const BAND_6GHZ_FROM_MHZ: u32 = 5900;
const BAND_5GHZ_FROM_MHZ: u32 = 4900;

/// Throughput sampling cadence while the panel is visible.
const RATE_EVERY: Duration = Duration::from_secs(1);
/// A sample younger than this is not retaken (absorbs timer jitter).
const RATE_MIN_GAP: Duration = Duration::from_millis(900);
/// Shortest interval used to divide byte deltas (guards tiny `dt`).
const RATE_MIN_DT_S: f64 = 0.1;

/// The Wi-Fi glyph for a signal strength (its tier icon).
fn wifi_glyph(strength: u8) -> &'static str {
    const TIERS: [&str; 5] = ["wifi-0", "wifi-1", "wifi-2", "wifi-3", "wifi-4"];
    TIERS[usize::from(strength_tier(strength)).min(TIERS.len() - 1)]
}

pub fn status_icon(state: &NetworkState) -> &'static str {
    match state.connectivity {
        Connectivity::Ethernet => "ethernet",
        Connectivity::Wifi => wifi_glyph(state.strength),
        _ if !state.wifi_enabled => "wifi-off",
        _ => "wifi-0",
    }
}

fn request(cx: &mut App, command: NetworkCommand) -> Result<Output, String> {
    let service = hub(cx).read(cx).network_service.clone().ok_or("network service unavailable")?;
    Ok(Output::Pending(service.request(command)))
}

fn send(cx: &mut App, command: NetworkCommand) {
    if let Some(s) = hub(cx).read(cx).network_service.clone() {
        s.send(command);
    }
}

/// A small pill switch (shared with other plugins).
pub fn switch(on: bool, palette: &MandaraPalette) -> impl IntoElement {
    panel_fx::switch(on, palette)
}

fn band(ap: &AccessPoint) -> &'static str {
    if ap.frequency_mhz > BAND_6GHZ_FROM_MHZ {
        "6 GHz"
    } else if ap.frequency_mhz > BAND_5GHZ_FROM_MHZ {
        "5 GHz"
    } else {
        "2.4 GHz"
    }
}

/// A flat tonal card: the current card design's corners and rim over one
/// palette fill (no gradient sheen).
fn tonal_card(fill: Color, palette: &MandaraPalette) -> gpui::Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS_PX), Fill(fill, None), rim(palette), palette)
}

#[derive(Default)]
struct Rates {
    iface: Option<String>,
    last: Option<(u64, u64, Instant)>,
    down: f64,
    up: f64,
    /// A sysfs read is running on the background executor.
    in_flight: bool,
    down_text: Cached<u64>,
    up_text: Cached<u64>,
}

#[cfg(target_os = "freebsd")]
fn default_iface() -> Option<String> {
    mandara_services::freebsd::net::default_interface()
}

#[cfg(target_os = "freebsd")]
fn counters(iface: &str) -> Option<(u64, u64)> {
    mandara_services::freebsd::net::traffic().into_iter().find(|(name, _, _)| name == iface).map(|(_, rx, tx)| (rx, tx))
}

#[cfg(not(target_os = "freebsd"))]
fn default_iface() -> Option<String> {
    std::fs::read_to_string("/proc/net/route")
        .ok()?
        .lines()
        .skip(1)
        .find(|l| l.split_whitespace().nth(1) == Some("00000000"))
        .and_then(|l| l.split_whitespace().next())
        .map(str::to_string)
}

#[cfg(not(target_os = "freebsd"))]
fn counters(iface: &str) -> Option<(u64, u64)> {
    let read = |f: &str| std::fs::read_to_string(format!("/sys/class/net/{iface}/statistics/{f}")).ok()?.trim().parse::<u64>().ok();
    Some((read("rx_bytes")?, read("tx_bytes")?))
}

/// One blocking read of the default-route interface and its counters.
fn read_counters() -> (Option<String>, Option<(u64, u64)>) {
    let iface = default_iface();
    let counters = iface.as_deref().and_then(counters);
    (iface, counters)
}

impl Rates {
    fn due(&self) -> bool {
        !self.in_flight && self.last.is_none_or(|(_, _, t)| t.elapsed() >= RATE_MIN_GAP)
    }

    /// Folds a read taken at `now` into the rates.
    fn apply(&mut self, (iface, counters): (Option<String>, Option<(u64, u64)>), now: Instant) {
        if iface != self.iface {
            self.iface = iface;
            self.last = None;
        }
        let Some((rx, tx)) = counters else { return };
        if let Some((prx, ptx, at)) = self.last {
            let dt = now.duration_since(at).as_secs_f64().max(RATE_MIN_DT_S);
            self.down = rx.saturating_sub(prx) as f64 / dt;
            self.up = tx.saturating_sub(ptx) as f64 / dt;
        }
        self.last = Some((rx, tx, now));
    }
}

/// Starts a throughput read off the UI thread when one is due; re-renders
/// the calling view when it lands (sysfs reads never block a frame).
fn sample_rates(rates: &Rc<RefCell<Rates>>, window: &gpui::Window, cx: &mut App) {
    if !rates.borrow().due() {
        return;
    }
    rates.borrow_mut().in_flight = true;
    let view = window.current_view();
    let task = cx.background_executor().spawn(async { read_counters() });
    let rates = rates.clone();
    cx.spawn(async move |cx| {
        let read = task.await;
        {
            let mut r = rates.borrow_mut();
            r.in_flight = false;
            r.apply(read, Instant::now());
        }
        cx.update(|cx| cx.notify(view));
    })
    .detach();
}

fn rate(bytes_per_sec: &u64) -> String {
    tf("{size}/s", &[("size", &format_bytes(*bytes_per_sec))])
}

/// The panel's VPN list, read off the UI thread while the panel is open.
#[derive(Default)]
struct Vpns {
    list: Vec<VpnInfo>,
    /// When the list was last read, and the connected VPNs it was read for.
    read: Option<(Instant, Vec<String>)>,
    in_flight: bool,
    /// Profiles (uuids) being switched.
    busy: HashSet<String>,
    /// The last failed switch: `(uuid, message)`, shown on its row.
    error: Option<(String, String)>,
}

/// Runs blocking NetworkManager work on its own thread (as the `network vpn`
/// commands do) and hands the result to `done` on the UI thread.
fn nm_work<T: Send + 'static>(cx: &mut App, f: impl FnOnce(&DbusNm) -> anyhow::Result<T> + Send + 'static, done: impl FnOnce(anyhow::Result<T>, &mut App) + 'static) {
    let (tx, rx) = async_channel::bounded(1);
    // A thread that fails to start drops `tx`, which ends the wait below.
    let _ = std::thread::Builder::new().name("mandara-nm".into()).spawn(move || {
        let _ = tx.send_blocking(DbusNm::connect().and_then(|nm| f(&nm)));
    });
    cx.spawn(async move |cx| {
        let result = rx.recv().await.unwrap_or_else(|_| Err(anyhow::anyhow!(t("The service did not reply"))));
        cx.update(|cx| done(result, cx));
    })
    .detach();
}

/// Reads the saved VPNs when the connected set changed or the list is
/// older than [`VPN_REFRESH`]; re-renders the calling view when it lands.
fn load_vpns(vpns: &Rc<RefCell<Vpns>>, connected: &[String], window: &gpui::Window, cx: &mut App) {
    {
        let mut v = vpns.borrow_mut();
        if v.in_flight || v.read.as_ref().is_some_and(|(at, seen)| seen == connected && at.elapsed() < VPN_REFRESH) {
            return;
        }
        v.in_flight = true;
        v.read = Some((Instant::now(), connected.to_vec()));
    }
    let view = window.current_view();
    let vpns = vpns.clone();
    nm_work(cx, |nm| nm_admin::vpns(nm), move |result, cx| {
        {
            let mut v = vpns.borrow_mut();
            v.in_flight = false;
            // Without NetworkManager the section stays hidden.
            v.list = result.unwrap_or_default();
        }
        cx.notify(view);
    });
}

/// Connects a VPN that is off, or disconnects one that is on or connecting;
/// connecting remembers it for `network vpn up`. Runs from a click, so the
/// panel's `view` is captured at render time: `Window::current_view` only
/// answers while a view renders and panics in an event handler.
fn switch_vpn(vpns: &Rc<RefCell<Vpns>>, vpn: &VpnInfo, view: gpui::EntityId, cx: &mut App) {
    let uuid = vpn.uuid.clone();
    {
        let mut v = vpns.borrow_mut();
        if !v.busy.insert(uuid.clone()) {
            return;
        }
        v.error = None;
    }
    let up = !(vpn.active || vpn.connecting);
    if up {
        let name = vpn.name.clone();
        update_config(cx, move |c| c.network.last_vpn = Some(name));
    }
    // Show "Connecting…" on the row right away.
    cx.notify(view);
    let vpns = vpns.clone();
    let id = uuid.clone();
    nm_work(cx, move |nm| nm_admin::vpn_set(nm, &id, up), move |result, cx| {
        {
            let mut v = vpns.borrow_mut();
            v.busy.remove(&uuid);
            // Read again at once: the profile is now connecting or off.
            v.read = None;
            if let Err(e) = result {
                v.error = Some((uuid, format!("{e:#}")));
            }
        }
        cx.notify(view);
    });
}

/// What a VPN's plugin is called on its row.
fn vpn_kind_label(kind: &str) -> &str {
    match kind {
        "wireguard" => "WireGuard",
        "openvpn" => "OpenVPN",
        other => other,
    }
}

/// One pastel shape per VPN kind: WireGuard a twelve-lobed cookie, the
/// rest a rounded square.
const BADGE_VPN_WIREGUARD: BadgeFit = (gpui_m3::ShapeName::Cookie12, 0.5, 0.0);
const BADGE_VPN_OPENVPN: BadgeFit = (gpui_m3::ShapeName::Square, 0.55, 0.0);
const BADGE_VPN_OTHER: BadgeFit = (gpui_m3::ShapeName::Square, 0.58, 0.0);
const TURN_VPN_WIREGUARD: u32 = 160;
const TURN_VPN_OPENVPN: u32 = 200;
const TURN_VPN_OTHER: u32 = 280;

fn vpn_fit(kind: &str) -> (BadgeFit, u32) {
    match kind {
        "wireguard" => (BADGE_VPN_WIREGUARD, TURN_VPN_WIREGUARD),
        "openvpn" => (BADGE_VPN_OPENVPN, TURN_VPN_OPENVPN),
        _ => (BADGE_VPN_OTHER, TURN_VPN_OTHER),
    }
}

/// A saved VPN as a separated pill row: a shape badge per kind, name and
/// kind · status, and the connect switch. The connected row is the one
/// filled primary row (Session's selected grammar, corners morphed); a
/// connecting one keeps its switch on beside a dot.
fn vpn_row(i: usize, vpn: &VpnInfo, vpns: &Rc<RefCell<Vpns>>, view: gpui::EntityId, palette: &MandaraPalette) -> AnyElement {
    let (busy, error) = {
        let v = vpns.borrow();
        (v.busy.contains(&vpn.uuid), v.error.as_ref().filter(|(u, _)| *u == vpn.uuid).map(|(_, e)| e.clone()))
    };
    let status: SharedString = match (&error, vpn.active, vpn.connecting || busy) {
        (Some(e), _, _) => e.clone().into(),
        (None, true, _) => t("Connected").into(),
        (None, false, true) => t("Connecting…").into(),
        (None, false, false) => t("Off").into(),
    };
    let on = vpn.active || vpn.connecting;
    let filled = vpn.active;
    let accent = readable(palette.primary, palette);
    let (fit, turn) = vpn_fit(&vpn.kind);
    let ink = if filled { palette.on_primary } else { palette.on_surface };
    let meta_ink = if filled {
        palette.on_primary.with_alpha(SELECTED_META_ALPHA)
    } else if error.is_some() {
        palette.urgent_coral
    } else {
        palette.on_surface_variant
    };
    let hover_fill = if filled { palette.primary } else { palette.surface_container_high };
    let (vpn, vpns) = (vpn.clone(), vpns.clone());
    div()
        .id(("vpn", i))
        .h(px(ROW_H))
        .px(px(ROW_PAD_X_PX))
        .rounded(px(GROUP_ROW_RADIUS_PX))
        .row()
        .items_center()
        .gap(px(ROW_INNER_GAP_PX))
        .cursor_pointer()
        .when(filled, |el| el.bg(palette.primary.hsla()))
        .hover(move |s| s.bg(hover_fill.hsla()))
        .active(|s| s.rounded(px(crate::style::radius(ROW_PRESS_RADIUS_PX))))
        .child(shape_badge("shield", BADGE_PX, fit, turn, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(ROW_TEXT_GAP_PX))
                .text_start()
                .child(div().text_size(px(ROW_TITLE_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).truncate().child(vpn.name.clone()))
                .child(div().text_size(px(text::BODY_S)).text_color(meta_ink.hsla()).truncate().child(format!("{} · {status}", vpn_kind_label(&vpn.kind)))),
        )
        .when(vpn.connecting, |el| el.child(div().size(px(DOT_PX)).flex_none().rounded_full().bg(accent.hsla())))
        .child(switch(on, palette))
        .on_click(move |_, _, cx| switch_vpn(&vpns, &vpn, view, cx))
        .into_any_element()
}

fn subtitle(state: &NetworkState) -> &'static str {
    match state.connectivity {
        Connectivity::Wifi => t("Connected · Wi-Fi"),
        Connectivity::Ethernet => t("Connected · Wired"),
        Connectivity::Connecting => t("Connecting…"),
        Connectivity::Disconnected if !state.wifi_enabled => t("Wi-Fi is off"),
        Connectivity::Disconnected => t("Not connected"),
    }
}

/// The panel header: the arch shape badge with the status glyph, the
/// mono eyebrow and the one connectivity sentence, and the Wi-Fi controls.
fn panel_header(state: &NetworkState, palette: &MandaraPalette, mono: &SharedString, controls: Option<AnyElement>) -> gpui::Div {
    div()
        .h(px(HEADER_H_PX))
        .row()
        .items_center()
        .gap(px(HEADER_GAP_PX))
        .child(shape_badge(status_icon(state), HEADER_BADGE_PX, BADGE_APP, HEADER_TURN, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(HEADER_LINE_GAP_PX))
                .text_start()
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(t("Network").to_uppercase()),
                )
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).whitespace_nowrap().truncate().child(subtitle(state))),
        )
        .when_some(controls, |el, c| el.child(c))
}

/// The Wi-Fi controls as one pill group: rescan (while the radio is on)
/// and the radio switch.
fn controls(state: &NetworkState, palette: &MandaraPalette) -> Option<AnyElement> {
    if !(state.wifi_enabled || state.wifi_hardware) {
        return None;
    }
    Some(
        div()
            .h(px(CONTROLS_H_PX))
            .px(px(CONTROLS_PAD_PX))
            .rounded_full()
            .bg(palette.surface_container_high.hsla())
            .row()
            .items_center()
            .gap(px(CONTROLS_GAP_PX))
            .when(state.wifi_enabled, |el| {
                el.child(icon_button("net-scan", "refresh", SCAN_BUTTON_PX, palette.on_surface_variant, None, |_, cx| send(cx, NetworkCommand::Scan)))
            })
            .child(div().id("net-wifi-switch").cursor_pointer().child(switch(state.wifi_enabled, palette)).on_click({
                let on = state.wifi_enabled;
                move |_, _, cx| send(cx, NetworkCommand::SetWifi(!on))
            }))
            .into_any_element(),
    )
}

/// The giant sub-row's tick colour by state.
#[derive(Copy, Clone, PartialEq)]
enum Tick {
    Primary,
    Muted,
    Coral,
}

/// The strip's right-hand figure (band and interface on Wi-Fi, the
/// interface on a wired link, the nearby count offline).
struct StripSide {
    eyebrow: String,
    big: String,
    sub: String,
    small: bool,
}

/// What the primary strip spotlights this frame.
struct StripFacts {
    eyebrow: String,
    big: String,
    pill: String,
    side: StripSide,
    /// Fixed width reserved for the big figure (a ticking rate only, so
    /// its unit rolling never shifts the pill beside it).
    big_fixed_w: Option<f32>,
    /// Retarget key: the strip springs when the subject changes.
    key: String,
}

/// Every poster fact for one state, each in exactly one home: the giant
/// (name → signal), the sub-row (secured and the VPN/hotspot riders), the
/// strip (live rates, or the strongest nearby network offline) and the
/// header (the one connectivity sentence, drawn elsewhere).
struct PosterFacts {
    eyebrow: String,
    fig: Option<String>,
    word: String,
    right: String,
    right_bad: bool,
    sub_left: String,
    sub_right: String,
    tick: Tick,
    strip: Option<StripFacts>,
}

fn secured_word(ap: &AccessPoint) -> &'static str {
    if ap.secured { t("Secured") } else { t("Open") }
}

/// The connection's name, or the kind's word when there is none yet.
fn named_primary(state: &NetworkState, fallback: &'static str) -> String {
    if state.primary.trim().is_empty() { fallback.to_string() } else { state.primary.clone() }
}

/// Active VPNs and the hotspot, as a " · VPN Work · Hotspot on" suffix for
/// the sub-row (empty when neither rides along).
fn riders_suffix(state: &NetworkState) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !state.vpns.is_empty() {
        parts.push(tf("VPN {name}", &[("name", &state.vpns.join(", "))]));
    }
    if state.hotspot {
        parts.push(t("Hotspot on").to_string());
    }
    if parts.is_empty() { String::new() } else { format!(" · {}", parts.join(" · ")) }
}

fn poster_facts(state: &NetworkState, rates: &mut Rates) -> PosterFacts {
    let others_total = state.access_points.iter().filter(|a| !a.active).count();
    let strongest = state.access_points.iter().find(|a| !a.active);
    let active_ap = state.access_points.iter().find(|a| a.active);
    let fig = state.wifi_enabled.then(|| tf("{count} NEARBY", &[("count", &others_total)]));
    let riders = riders_suffix(state);
    // Live rates, dashed until the first sample lands: never a fake zero.
    let (down, up) = if rates.last.is_some() {
        // Formatted only when the whole-byte rate changes.
        let (d, u) = (rates.down as u64, rates.up as u64);
        (rates.down_text.get(d, rate).to_string(), rates.up_text.get(u, rate).to_string())
    } else {
        ("—".to_string(), "—".to_string())
    };
    let iface = rates.iface.clone().unwrap_or_default();
    let throughput = |side: StripSide, name: &str| StripFacts {
        eyebrow: t("Down now").to_string(),
        big: down.clone(),
        pill: ltr_isolate(&format!("↑ {up}")),
        side,
        big_fixed_w: Some(STRIP_BIG_FIXED_W_PX),
        key: format!("down:{name}"),
    };
    match state.connectivity {
        Connectivity::Wifi => {
            let name = named_primary(state, t("Wi-Fi"));
            let access = active_ap.map_or_else(|| t("Wi-Fi").to_string(), |ap| format!("{} · {}", secured_word(ap), ltr_isolate(band(ap))));
            let side = StripSide {
                eyebrow: t("Band").to_string(),
                big: active_ap.map_or_else(|| "—".to_string(), |ap| band(ap).to_string()),
                sub: iface.to_uppercase(),
                small: true,
            };
            PosterFacts {
                eyebrow: t("Current connection").to_string(),
                fig,
                word: name.clone(),
                right: format!("{}%", state.strength),
                right_bad: false,
                sub_left: format!("{access}{riders}"),
                sub_right: t("Wi-Fi").to_uppercase(),
                tick: Tick::Primary,
                strip: Some(throughput(side, &name)),
            }
        }
        Connectivity::Ethernet => {
            let name = named_primary(state, t("Wired"));
            let side = StripSide {
                eyebrow: t("Interface").to_string(),
                big: if iface.is_empty() { "—".to_string() } else { iface },
                sub: t("Default route").to_string(),
                small: true,
            };
            PosterFacts {
                eyebrow: t("Current connection").to_string(),
                fig,
                word: name.clone(),
                right: t("Wired").to_string(),
                right_bad: false,
                sub_left: format!("{}{riders}", t("Wired connection")),
                sub_right: t("Wired").to_uppercase(),
                tick: Tick::Primary,
                strip: Some(throughput(side, &name)),
            }
        }
        Connectivity::Connecting => {
            let target = state.access_points.iter().find(|a| a.ssid == state.primary);
            let access = target.map_or_else(|| t("Wi-Fi").to_string(), |ap| format!("{} · {}", secured_word(ap), ltr_isolate(band(ap))));
            PosterFacts {
                eyebrow: t("Current connection").to_string(),
                fig,
                word: t("Connecting").to_string(),
                right: state.primary.clone(),
                right_bad: false,
                sub_left: format!("{access}{riders}"),
                sub_right: t("Wi-Fi").to_uppercase(),
                tick: Tick::Primary,
                strip: None,
            }
        }
        Connectivity::Disconnected if state.wifi_enabled => PosterFacts {
            eyebrow: t("No connection").to_string(),
            fig,
            word: t("Offline").to_string(),
            right: strongest.map_or_else(|| others_total.to_string(), |ap| ap.ssid.clone()),
            right_bad: false,
            sub_left: t("Pick a network below").to_string(),
            sub_right: t("Wi-Fi on").to_uppercase(),
            tick: Tick::Muted,
            strip: strongest.map(|ap| StripFacts {
                eyebrow: t("Strongest signal").to_string(),
                big: format!("{}%", ap.strength),
                pill: ltr_isolate(&format!("{} · {}", secured_word(ap), ltr_isolate(band(ap)))),
                side: StripSide { eyebrow: t("Nearby").to_string(), big: others_total.to_string(), sub: t("Networks").to_string(), small: false },
                big_fixed_w: None,
                key: format!("strongest:{}", ap.ssid),
            }),
        },
        Connectivity::Disconnected => PosterFacts {
            eyebrow: t("Wi-Fi radio").to_string(),
            fig,
            word: t("Wi-Fi").to_string(),
            right: t("Off").to_string(),
            right_bad: true,
            sub_left: t("Turn it on to see nearby networks").to_string(),
            sub_right: t("Radio off").to_uppercase(),
            tick: Tick::Coral,
            strip: None,
        },
    }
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

/// The giant word: the connection → its signal figure, sized to the panel,
/// with the secured/band line and riders in the sub-row. Returns the
/// element and its exact height. A long name truncates inside its flex
/// share; an ordinary one hugs its text so the arrow stays beside it.
fn giant_block(facts: &PosterFacts, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let (word, right) = (&facts.word, &facts.right);
    let chars = word.chars().count() + right.chars().count() + 4;
    let inner_w = PANEL_W - PAD * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let giant_h = size_px * GIANT_LEADING;
    let accent = readable(palette.primary, palette);
    let tick_color = match facts.tick {
        Tick::Primary => accent,
        Tick::Muted => palette.on_surface_variant,
        Tick::Coral => readable(palette.urgent_coral, palette),
    };
    let long = chars as f32 * GIANT_MIN_PX * GIANT_CHAR_W > inner_w;
    let word_el = if long {
        div().flex_1().min_w(px(0.0)).truncate().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(word.clone())
    } else {
        div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(word.clone())
    };
    let right_color = if facts.right_bad { readable(palette.urgent_coral, palette) } else { accent };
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
        .child(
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
                        .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(facts.sub_left.clone())),
                )
                .child(
                    div()
                        .flex_none()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(facts.sub_right.clone()),
                ),
        );
    let hgt = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + giant_h + SUBROW_GAP_PX + SUBROW_H_PX;
    (el.into_any_element(), hgt)
}

/// The primary strip: the big figure, its statement pill and the side
/// figure, over the primary fill with the shape bleeding off the
/// top-right corner clear of the figure. Returns the element and its
/// exact height; a long figure drops the pill under it.
fn strip_el(facts: &StripFacts, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let fill = palette.primary;
    let ink = palette.on_primary;
    let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
    // A ticking rate reserves its fixed width and the wrap estimate takes
    // the longest pill it can show, so the strip's height and the pill's
    // place never depend on the current sample.
    let big_w = facts.big_fixed_w.unwrap_or_else(|| facts.big.chars().count() as f32 * STRIP_BIG_PX * STRIP_BIG_CHAR_W);
    let pill_w = if facts.big_fixed_w.is_some() {
        STRIP_PILL_MAX_W_PX
    } else {
        facts.pill.chars().count() as f32 * STRIP_PILL_TEXT_PX * STRIP_PILL_CHAR_W + STRIP_PILL_PAD_X_PX * 2.0
    };
    let side_big_px = if facts.side.small { STRIP_SIDE_SMALL_PX } else { STRIP_SIDE_BIG_PX };
    let side_w = (facts.side.big.chars().count() as f32 * side_big_px * STRIP_BIG_CHAR_W)
        .max(facts.side.eyebrow.chars().count() as f32 * STRIP_SIDE_SUB_PX * 0.6)
        .max(facts.side.sub.chars().count() as f32 * STRIP_SIDE_SUB_PX * 0.6)
        .max(STRIP_SIDE_EST_W);
    let inner_w = PANEL_W - PAD * 2.0 - STRIP_PAD_PX * 2.0;
    let wrapped = big_w + tokens::MD + pill_w + side_w > inner_w;
    let pill = strip_pill(facts.pill.clone(), palette.on_primary, palette.primary);
    let mut big_el = div()
        .flex_none()
        .font_family(UNBOUNDED)
        .text_size(px(STRIP_BIG_PX))
        .line_height(px(STRIP_BIG_ROW_H_PX))
        .font_weight(FontWeight::BLACK)
        .font_features(tabular_nums())
        .text_color(ink.hsla())
        .whitespace_nowrap()
        .child(ltr_isolate(&facts.big));
    if let Some(w) = facts.big_fixed_w {
        big_el = big_el.w(px(w));
    }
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
    let side_h = STRIP_EYEBROW_H_PX + tokens::XS + side_big_px + STRIP_SIDE_SUB_PX;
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
                .text_size(px(side_big_px))
                .line_height(px(side_big_px))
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

/// The footer's filled Turn-on pill (the Wi-Fi-off state's one action):
/// corners tighten while pressed, hover lifts its own fill.
fn turn_on_button(palette: &MandaraPalette) -> gpui::Stateful<Div> {
    let hover = palette.primary.with_lightness((palette.primary.lightness() + TURN_ON_HOVER_LIFT).min(1.0));
    div()
        .id("net-on")
        .h(px(FOOTER_BTN_H_PX))
        .px(px(ROW_ACTION_PAD_X_PX))
        .flex_none()
        .rounded_full()
        .bg(palette.primary.hsla())
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .cursor_pointer()
        .hover(move |s| s.bg(hover.hsla()))
        .active(|s| s.rounded(px(crate::style::radius(TURN_ON_PRESS_RADIUS_PX))))
        .child(icon("wifi-4", TURN_ON_ICON_PX, palette.on_primary))
        .child(div().text_size(px(FOOTER_BTN_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_primary.hsla()).child(t("Turn on")))
        .on_click(|_, _, cx| send(cx, NetworkCommand::SetWifi(true)))
}

/// One shape per band: 2.4 GHz a circle, 5 GHz a rounded square, 6 GHz a
/// four-lobed cookie.
const BADGE_BAND_24: BadgeFit = (gpui_m3::ShapeName::Circle, 0.55, 0.0);
const BADGE_BAND_5: BadgeFit = (gpui_m3::ShapeName::Square, 0.55, 0.0);
const BADGE_BAND_6: BadgeFit = (gpui_m3::ShapeName::Cookie4, 0.52, 0.0);
const TURN_BAND_24: u32 = 120;
const TURN_BAND_5: u32 = 0;
const TURN_BAND_6: u32 = 240;

fn band_fit(ap: &AccessPoint) -> (BadgeFit, u32) {
    if ap.frequency_mhz > BAND_6GHZ_FROM_MHZ {
        (BADGE_BAND_6, TURN_BAND_6)
    } else if ap.frequency_mhz > BAND_5GHZ_FROM_MHZ {
        (BADGE_BAND_5, TURN_BAND_5)
    } else {
        (BADGE_BAND_24, TURN_BAND_24)
    }
}

/// One nearby network as a separated pill row: a band-shaped badge holding
/// the signal-tier glyph, the name with its lock and security, the
/// strength over the band at the right, and a connect pill. The whole row
/// connects on click.
fn ap_row(i: usize, ap: &AccessPoint, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let ssid = ap.ssid.clone();
    let (fit, turn) = band_fit(ap);
    div()
        .id(("ap", i))
        .h(px(ROW_H))
        .px(px(ROW_PAD_X_PX))
        .rounded_full()
        .row()
        .items_center()
        .gap(px(ROW_INNER_GAP_PX))
        .cursor_pointer()
        .bg(palette.surface_container_low.hsla())
        .hover(move |s| s.bg(palette.surface_container.hsla()))
        .active(|s| s.rounded(px(crate::style::radius(ROW_PRESS_RADIUS_PX))))
        .child(shape_badge(wifi_glyph(ap.strength), BADGE_PX, fit, turn, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(ROW_TEXT_GAP_PX))
                .text_start()
                .child(div().text_size(px(ROW_TITLE_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).truncate().child(ap.ssid.clone()))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(ROW_DETAIL_GAP_PX))
                        .text_size(px(text::BODY_S))
                        .text_color(palette.on_surface_variant.hsla())
                        .when(ap.secured, |el| el.child(icon("lock", LOCK_ICON_PX, palette.on_surface_variant)))
                        .child(div().truncate().child(secured_word(ap))),
                ),
        )
        .child(
            div()
                .w(px(ROW_RIGHT_W_PX))
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(ROW_TEXT_GAP_PX))
                .child(
                    div()
                        .font_family(mono.clone())
                        .font_features(tabular_nums())
                        .text_size(px(text::BODY_S))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface.hsla())
                        .child(ltr_isolate(&format!("{}%", ap.strength))),
                )
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(KINDWORD_TEXT_PX))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(band(ap).to_uppercase()),
                ),
        )
        .child(
            div()
                .h(px(ROW_ACTION_H_PX))
                .px(px(ROW_ACTION_PAD_X_PX))
                .flex_none()
                .rounded_full()
                .bg(accent.with_alpha(ACTION_FILL_ALPHA).hsla())
                .flex()
                .items_center()
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(accent.hsla())
                .child(t("Connect")),
        )
        .on_click(move |_, _, cx| send(cx, NetworkCommand::Connect { ssid: ssid.clone(), password: None }))
        .into_any_element()
}

fn panel_view(p: PanelCx, size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>) -> impl Fn(&MandaraPalette, &mut gpui::Window, &mut App) -> AnyElement {
    let rates = Rc::new(RefCell::new(Rates::default()));
    let vpns = Rc::new(RefCell::new(Vpns::default()));
    let strip_anim: Rc<RefCell<Option<(String, Instant)>>> = Rc::new(RefCell::new(None));
    move |palette, window, cx| {
        // Borrow this frame's hub state instead of cloning its lists.
        let hub = hub(cx);
        if p.progress() > 0.0 {
            sample_rates(&rates, window, cx);
            let connected = hub.read(cx).network.vpns.clone();
            load_vpns(&vpns, &connected, window, cx);
            redraw_in(RATE_EVERY, window, cx);
        }
        let mono = crate::fonts::fonts(cx).mono;
        let plugins = &crate::state::config(cx).read(cx).snapshot().plugins;
        let limit: i64 = plugins.setting(ID, "networks_shown", DEFAULT_NETWORKS_SHOWN);
        let limit = limit.clamp(NETWORKS_SHOWN_RANGE.0, NETWORKS_SHOWN_RANGE.1) as usize;
        let vpn_limit: i64 = plugins.setting(ID, "vpns_shown", DEFAULT_VPNS_SHOWN);
        let vpn_limit = vpn_limit.clamp(VPNS_SHOWN_RANGE.0, VPNS_SHOWN_RANGE.1) as usize;
        let vpn_list: Vec<VpnInfo> = vpns.borrow().list.iter().take(vpn_limit).cloned().collect();
        let vpn_rows_n = vpn_list.len();
        let state = &hub.read(cx).network;
        let others: Vec<&AccessPoint> = state.access_points.iter().filter(|a| !a.active).take(limit).collect();
        let others_empty = others.is_empty();
        let facts = {
            let mut r = rates.borrow_mut();
            poster_facts(state, &mut r)
        };
        // The strip's subject springs once when it changes (a reconnect, a
        // new strongest network), like Clipboard's retarget.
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
        let (strip_shown, strip_h) = match &facts.strip {
            Some(s) => {
                let (el, h) = strip_el(s, palette, &mono);
                let el = if strip_progress < 1.0 {
                    div().relative().top(px((1.0 - strip_progress) * ANIM_OFFSET_PX)).opacity(ANIM_MIN_OPACITY + (1.0 - ANIM_MIN_OPACITY) * strip_progress).child(el).into_any_element()
                } else {
                    el
                };
                (Some(el), h)
            }
            None => (None, 0.0),
        };
        let vpn_rows: Vec<AnyElement> = if vpn_rows_n > 0 {
            let view = window.current_view();
            vpn_list.iter().enumerate().map(|(i, v)| vpn_row(i, v, &vpns, view, palette)).collect()
        } else {
            Vec::new()
        };
        let on_vpns = vpn_list.iter().filter(|v| v.active).count();
        let net_rows: Vec<AnyElement> = others.iter().enumerate().map(|(i, ap)| ap_row(i, ap, palette, &mono)).collect();
        let rows_h = |n: usize| n as f32 * ROW_H + n.saturating_sub(1) as f32 * LIST_GAP;
        // Grouped rows sit in one card: no gaps between them, the card's
        // padding around them.
        let vpn_block_h = if vpn_rows_n > 0 { EYEBROW_H_PX + SECTION_GAP_PX + vpn_rows_n as f32 * ROW_H + GROUP_PAD_PX * 2.0 } else { 0.0 };
        let nets_content_h = if others_empty { CARD_PAD_PX * 2.0 + EMPTY_LIST_H } else { rows_h(net_rows.len()) };
        let nets_block_h = if state.wifi_enabled { EYEBROW_H_PX + SECTION_GAP_PX + nets_content_h } else { 0.0 };
        let hint: SharedString = if !state.wifi_enabled {
            t("Click a VPN row to toggle it").into()
        } else if others_empty {
            t("Click the scan button to look again").into()
        } else {
            t("Click a network to connect").into()
        };
        let footer_btn: Option<AnyElement> = match state.connectivity {
            Connectivity::Wifi => Some(pill_button("net-disconnect", None, t("Disconnect"), readable(palette.primary, palette), palette, |_, cx| send(cx, NetworkCommand::Disconnect)).into_any_element()),
            Connectivity::Disconnected if !state.wifi_enabled && state.wifi_hardware => Some(turn_on_button(palette).into_any_element()),
            _ => None,
        };
        size_cell.set(size(
            px(PANEL_W),
            px(PAD * 2.0 + HEADER_H_PX + GAP + giant_h + if strip_shown.is_some() { GAP + strip_h } else { 0.0 } + if vpn_rows_n > 0 { GAP + vpn_block_h } else { 0.0 } + if state.wifi_enabled { GAP + nets_block_h } else { 0.0 } + GAP + FOOTER_H_PX),
        ));
        let mut col = div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .child(reveal(&p, 0, panel_header(state, palette, &mono, controls(state, palette))))
            .child(div().h(px(GAP)))
            .child(reveal(&p, 1, giant_el));
        if let Some(el) = strip_shown {
            col = col.child(div().h(px(GAP))).child(reveal(&p, 2, el));
        }
        if vpn_rows_n > 0 {
            col = col.child(div().h(px(GAP))).child(reveal(
                &p,
                3,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SECTION_GAP_PX))
                    .child(eyebrow_row(t("VPN").into(), Some(&format!("{on_vpns} / {vpn_rows_n}")), &mono, palette))
                    .child(grouped_rows(vpn_rows, palette)),
            ));
        }
        if state.wifi_enabled {
            let nets = if others_empty {
                tonal_card(palette.surface_container_low, palette)
                    .p(px(CARD_PAD_PX))
                    .child(empty_state("wifi-0", t("No networks found"), t("Rescan or move closer to an access point"), EMPTY_LIST_H, palette))
                    .into_any_element()
            } else {
                div().flex().flex_col().gap(px(LIST_GAP)).children(net_rows).into_any_element()
            };
            col = col.child(div().h(px(GAP))).child(reveal(
                &p,
                4,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SECTION_GAP_PX))
                    .child(eyebrow_row(t("Networks").into(), None, &mono, palette))
                    .child(nets),
            ));
        }
        col = col.child(div().h(px(GAP))).child(reveal(
            &p,
            5,
            div()
                .h(px(FOOTER_H_PX))
                .row()
                .items_center()
                .justify_between()
                .gap(px(tokens::SM))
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
                .when_some(footer_btn, |el, b| el.child(b)),
        ));
        col.into_any_element()
    }
}

/// The bar item's look (`bar_style`, `bar_width`), resolved once per
/// config snapshot.
#[derive(Copy, Clone, Debug, PartialEq)]
struct BarLook {
    style: NetworkBar,
    width: f32,
}

impl ConfigSettings for BarLook {
    type Scope = ();

    fn resolve(config: &ShellConfig, _: Lang, _: ()) -> Self {
        let p = &config.plugins;
        let w = p.setting(ID, "bar_width", NETWORK_BAR_WIDTH).clamp(NETWORK_BAR_WIDTH_RANGE.0, NETWORK_BAR_WIDTH_RANGE.1);
        Self { style: NetworkBar::parse(p.setting_str(ID, "bar_style")), width: w as f32 }
    }
}

thread_local! {
    static BAR_LOOK: RefCell<SettingsCache<BarLook>> = const { RefCell::new(SettingsCache::new()) };
}

fn bar_look(config: &Arc<ShellConfig>) -> BarLook {
    *BAR_LOOK.with(|l| l.borrow_mut().get(config, mandara_i18n::language(), ()))
}

/// What a chip calls the connection: its name, or the state it is in.
fn bar_name(state: &NetworkState) -> &str {
    let named = |fallback: &'static str| if state.primary.trim().is_empty() { fallback } else { state.primary.trim() };
    match state.connectivity {
        Connectivity::Wifi => named(t("Wi-Fi")),
        Connectivity::Ethernet => named(t("Wired")),
        Connectivity::Connecting => t("Connecting…"),
        Connectivity::Disconnected if !state.wifi_enabled => t("Wi-Fi is off"),
        Connectivity::Disconnected => t("Offline"),
    }
}

fn bar_view(name: &RefCell<bar_chip::TextSlot>, palette: &MandaraPalette, cx: &App) -> AnyElement {
    let hub = hub(cx);
    let state = &hub.read(cx).network;
    let offline = state.connectivity == Connectivity::Disconnected;
    let color = if offline { palette.on_surface_variant.with_alpha(BAR_OFFLINE_ALPHA) } else { palette.on_surface };
    let glyph = || icon(status_icon(state), crate::style::bar_icon(BAR_ICON_PX), color);
    let look = bar_look(&crate::state::config(cx).read(cx).snapshot());
    // A side bar has no room for text: the classic glyph there.
    if look.style == NetworkBar::Icon || crate::bar::vertical(cx) {
        return div().flex().items_center().child(glyph()).into_any_element();
    }
    let wifi = state.connectivity == Connectivity::Wifi;
    let label = name.borrow_mut().get(bar_name(state));
    let ink = if offline { palette.on_surface_variant } else { palette.on_surface };
    // Tabular figures only on the percentage: on names they space out
    // hyphens and letters ("Wi-Fi").
    bar_chip::text_row(bar_chip::GLYPH_GAP_PX)
        .map(|el| match (look.style, wifi) {
            // Bars read left to right in every language.
            (NetworkBar::Signal, true) => el.child(div().ltr_row().child(signal_bars(state.strength, ink, palette))),
            _ => el.child(glyph()),
        })
        // Without Wi-Fi the Signal look names the link or its state instead.
        .when(look.style.name() || !wifi, |el| el.child(bar_chip::label(label, look.width, ink)))
        .when(look.style.strength() && wifi, |el| {
            el.child(div().w(px(BAR_STRENGTH_W_PX)).flex_none().font_features(tabular_nums()).text_color(palette.on_surface_variant.hsla()).child(percent_text(f32::from(state.strength) / PERCENT)))
        })
        .into_any_element()
}

/// When a Network panel last looked for networks: one time for the panels of
/// every bar, which all hear of an opening.
#[derive(Default)]
struct LastScan(Option<Instant>);

impl gpui::Global for LastScan {}

/// The panel opened or closed: opening it looks for networks.
fn panel_shown(open: bool, cx: &mut App) {
    let now = Instant::now();
    if open && hub(cx).read(cx).network.wifi_enabled && scan_due(cx.default_global::<LastScan>().0, now) {
        cx.set_global(LastScan(Some(now)));
        send(cx, NetworkCommand::Scan);
    }
}

fn scan_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|last| now.saturating_duration_since(last) >= SCAN_COOLDOWN)
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Network"), tk("Wi-Fi and wired connectivity"), Some(Zone::Right)), |window, cx, panel_cx| {
        let name = RefCell::new(bar_chip::TextSlot::default());
        let bar = domain_view(Domains::NETWORK, None, move |palette, _, cx| bar_view(&name, palette, cx), window, cx);
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(INITIAL_PANEL_H))));
        let panel = domain_view_observing(Domains::NETWORK, None, move |cx| on_panel_shown(ID, cx, panel_shown), panel_view(panel_cx.clone(), size_cell.clone()), window, cx);
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: size_cell }),
            on_secondary_click: Some(Rc::new(|_, cx| {
                let on = hub(cx).read(cx).network.wifi_enabled;
                send(cx, NetworkCommand::SetWifi(!on));
            })),
            ..PluginInstance::empty()
        }
    });

    r.command(ID, CommandSpec::new("network status", tk("Connectivity, Wi-Fi radio and signal"), |_, cx| {
        let s = &hub(cx).read(cx).network;
        Ok(json!({ "connectivity": s.connectivity, "primary": s.primary, "wifi_enabled": s.wifi_enabled, "strength": s.strength, "interface": default_iface() }))
    }));
    r.command(ID, CommandSpec::new("network wifi list", tk("Nearby Wi-Fi networks"), |_, cx| Ok(json(&hub(cx).read(cx).network.access_points))));
    r.command(
        ID,
        CommandSpec::new_output("network wifi power", tk("Turn the Wi-Fi radio on or off"), |a, cx| request(cx, NetworkCommand::SetWifi(a.bool(0)?)))
            .arg(ArgSpec::required("state", ArgKind::Bool, tk("on / off")))
            .example("network wifi power off"),
    );
    r.command(ID, CommandSpec::new_output("network wifi scan", tk("Rescan for networks"), |_, cx| request(cx, NetworkCommand::Scan)));
    r.command(ID, CommandSpec::new_output("network wifi disconnect", tk("Disconnect Wi-Fi"), |_, cx| request(cx, NetworkCommand::Disconnect)));
    r.command(
        ID,
        CommandSpec::new_output("network wifi connect", tk("Connect to a network (saved profile, or with a password)"), |a, cx| {
            let ssid = a.str(0)?.to_string();
            let password = a.get(1).map(str::to_string);
            request(cx, NetworkCommand::Connect { ssid, password })
        })
        .arg(ArgSpec::required("ssid", ArgKind::String, tk("network name (quote if it has spaces)")))
        .arg(ArgSpec::optional("password", ArgKind::String, tk("WPA passphrase for new networks")))
        .example("network wifi connect Home-5G"),
    );
}

#[cfg(test)]
mod tests {

    #[test]
    fn opening_the_panel_scans_again_after_a_while() {
        let now = Instant::now();
        assert!(scan_due(None, now));
        assert!(!scan_due(Some(now), now + SCAN_COOLDOWN / 2));
        assert!(scan_due(Some(now), now + SCAN_COOLDOWN));
    }
    use super::*;

    #[test]
    fn bands_and_rates() {
        let ap = |f| AccessPoint { ssid: "x".into(), strength: 50, secured: true, active: false, frequency_mhz: f };
        assert_eq!(band(&ap(2412)), "2.4 GHz");
        assert_eq!(band(&ap(5180)), "5 GHz");
        assert_eq!(band(&ap(5955)), "6 GHz");
        let mut r = Rates::default();
        let t0 = Instant::now();
        r.apply((Some("wlan0".into()), Some((1000, 500))), t0);
        r.apply((Some("wlan0".into()), Some((3000, 1500))), t0 + Duration::from_secs(2));
        assert_eq!((r.down, r.up), (1000.0, 500.0));
        assert!(!r.due(), "a fresh sample is not retaken");
        assert_eq!(r.down_text.get(r.down as u64, rate).as_ref(), rate(&1000).as_str());
    }

    fn ap(ssid: &str, strength: u8, secured: bool, active: bool, mhz: u32) -> AccessPoint {
        AccessPoint { ssid: ssid.into(), strength, secured, active, frequency_mhz: mhz }
    }

    #[test]
    fn the_giant_names_the_connection_and_its_signal() {
        let s = NetworkState {
            connectivity: Connectivity::Wifi,
            primary: "Home-5G".into(),
            wifi_enabled: true,
            wifi_hardware: true,
            strength: 72,
            access_points: vec![ap("Home-5G", 72, true, true, 5180), ap("OfficeMesh", 88, true, false, 5955), ap("Cafe Guest", 41, false, false, 2412)],
            vpns: vec!["Work".into()],
            hotspot: true,
            ..Default::default()
        };
        let f = poster_facts(&s, &mut Rates::default());
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Home-5G", "72%"));
        assert_eq!(f.fig.as_deref(), Some("2 NEARBY"));
        assert!(f.sub_left.starts_with("Secured") && f.sub_left.contains("5 GHz"), "{}", f.sub_left);
        assert!(f.sub_left.contains("VPN Work") && f.sub_left.contains("Hotspot on"), "{}", f.sub_left);
        assert_eq!(f.sub_right, "WI-FI");
        // No sample yet: the strip dashes its rates, never a fake zero.
        let strip = f.strip.expect("a connected panel has a strip");
        assert_eq!((strip.big.as_str(), strip.pill.as_str()), ("—", "↑ —"));
        assert_eq!((strip.side.big.as_str(), strip.side.eyebrow.as_str()), ("5 GHz", "Band"));
        // The ticking figure reserves its fixed width, so the unit rolling
        // (B/s → KB/s → MB/s) never shifts the pill beside it.
        assert_eq!(strip.big_fixed_w, Some(STRIP_BIG_FIXED_W_PX));
    }

    #[test]
    fn offline_spotlights_the_strongest_nearby_network() {
        let s = NetworkState {
            connectivity: Connectivity::Disconnected,
            wifi_enabled: true,
            wifi_hardware: true,
            access_points: vec![ap("OfficeMesh", 88, true, false, 5955), ap("Cafe Guest", 41, false, false, 2412)],
            ..Default::default()
        };
        let f = poster_facts(&s, &mut Rates::default());
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Offline", "OfficeMesh"));
        assert_eq!(f.sub_right, "WI-FI ON");
        let strip = f.strip.expect("the strongest network gets the strip");
        assert_eq!(strip.big, "88%");
        assert!(strip.pill.contains("Secured") && strip.pill.contains("6 GHz"), "{}", strip.pill);
        assert_eq!((strip.side.big.as_str(), strip.side.sub.as_str()), ("2", "Networks"));
        assert_eq!(strip.big_fixed_w, None, "a static percentage needs no reserved width");
    }

    #[test]
    fn wired_and_wifi_off_have_their_own_giants() {
        let wired = NetworkState { connectivity: Connectivity::Ethernet, primary: "Office-LAN".into(), ..Default::default() };
        let f = poster_facts(&wired, &mut Rates::default());
        assert_eq!((f.word.as_str(), f.right.as_str(), f.sub_right.as_str()), ("Office-LAN", "Wired", "WIRED"));
        assert!(f.fig.is_none(), "no Wi-Fi, no nearby figure");
        let strip = f.strip.expect("a wired link has live rates too");
        assert_eq!((strip.side.eyebrow.as_str(), strip.side.sub.as_str()), ("Interface", "Default route"));

        let off = NetworkState { connectivity: Connectivity::Disconnected, wifi_hardware: true, ..Default::default() };
        let f = poster_facts(&off, &mut Rates::default());
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Wi-Fi", "Off"));
        assert!(f.right_bad && f.strip.is_none() && f.tick == Tick::Coral);
    }

    #[test]
    fn connecting_names_its_target_and_kind() {
        let s = NetworkState {
            connectivity: Connectivity::Connecting,
            primary: "Cafe Guest".into(),
            wifi_enabled: true,
            wifi_hardware: true,
            access_points: vec![ap("Cafe Guest", 41, false, false, 2412)],
            ..Default::default()
        };
        let f = poster_facts(&s, &mut Rates::default());
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Connecting", "Cafe Guest"));
        assert!(f.sub_left.starts_with("Open") && f.sub_left.contains("2.4 GHz"), "{}", f.sub_left);
        assert!(f.strip.is_none());
    }

    #[test]
    fn ease_out_settles_at_its_ends() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(ease_out(0.5) > 0.5 && ease_out(0.5) < 1.0);
    }

    #[test]
    fn chips_name_the_connection_or_its_state() {
        let mut s = NetworkState { connectivity: Connectivity::Wifi, primary: "Home-5G".into(), wifi_enabled: true, strength: 72, ..Default::default() };
        assert_eq!(bar_name(&s), "Home-5G");
        s.primary = " ".into();
        assert_eq!(bar_name(&s), t("Wi-Fi"));
        s.connectivity = Connectivity::Ethernet;
        assert_eq!(bar_name(&s), t("Wired"));
        s.connectivity = Connectivity::Disconnected;
        assert_eq!(bar_name(&s), t("Offline"));
        s.wifi_enabled = false;
        assert_eq!(bar_name(&s), t("Wi-Fi is off"));
    }

    #[test]
    fn the_bar_keeps_its_glyph_until_a_chip_is_picked() {
        let l = bar_look(&Arc::new(ShellConfig::default()));
        assert_eq!(l, BarLook { style: NetworkBar::Icon, width: NETWORK_BAR_WIDTH as f32 });
        let mut c = ShellConfig::default();
        c.plugins.settings.insert(ID.into(), toml::from_str("bar_style = \"both\"\nbar_width = 1").unwrap());
        assert_eq!(bar_look(&Arc::new(c)), BarLook { style: NetworkBar::Both, width: NETWORK_BAR_WIDTH_RANGE.0 as f32 });
    }
}
