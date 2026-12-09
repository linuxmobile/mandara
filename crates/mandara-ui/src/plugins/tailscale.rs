//! Tailscale: a bar glyph tinted by the connection state (with a dot while
//! an exit node is in use) and a panel with this device as its hero (name,
//! connection state as icon + word, address and MagicDNS identity, and the
//! Connect / Disconnect action), the exit-node picker and every peer with its
//! state, OS, address, path and when it was last seen. Data comes from
//! `tailscale status --json` (`mandara_services::tailscale`), read off the UI
//! thread.
//!
//! The panel follows Material 3 Expressive: one hero card, tonal cards
//! instead of lines, a single strong `primary_container` tone (the header
//! seat and the chosen exit node), pill controls and generous radii.
//!
//! No timer runs: a render of the chip asks for fresh data when it is older
//! than 60 s and schedules its own redraw for then, the open panel does the
//! same every 5 s, so nothing is read while neither is on screen. No
//! settings. Commands: `tailscale status|up|down|exit-node`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px, size,
};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{
    ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest,
    PluginRegistry, Zone,
};
use mandara_services::tailscale::{self as ts, Backend, Error, Node, Status};
use mandara_theme::{Color, MandaraPalette};
use serde_json::{Value, json};

use super::extras::{Flash, caption, toast};
use super::model_view as fn_view;
use super::panel_fx::{
    EXPIRY_MARGIN, PILL_H_PX, SECTION_H_PX, ViewSet, WASH_SOFT, empty_state, pill_button, readable,
    redraw_in, rim, wash, duration_short,
};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{alpha, reveal, text, tokens};

pub const ID: &str = "tailscale";
/// Official distribution-specific setup instructions, opened only on request.
const DOWNLOAD_URL: &str = "https://tailscale.com/download/linux";

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: one hero card, grouped tonal rows without dividers,
// a single strong tone and pill controls.

const PANEL_W: f32 = 372.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Height of the shared empty states (logged out, no peers, loading).
const EMPTY_H: f32 = 150.0;

/// An outer tonal card's Material Expressive radius.
const CARD_RADIUS_PX: f32 = 20.0;
/// Padding of a card that groups rows, and the gap between those rows.
const CARD_PAD_PX: f32 = tokens::SM;
const ROW_GAP_PX: f32 = 2.0;
/// Radius of a row nested in a card.
const INNER_RADIUS_PX: f32 = 14.0;

/// The header: its height, the glyph seat, the gap to the titles and
/// between the title and its supporting line.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT_PX: f32 = 40.0;
const HEADER_SEAT_RADIUS_PX: f32 = tokens::MD;
const HEADER_GAP_PX: f32 = tokens::MD;
const HEADER_LINE_GAP_PX: f32 = 1.0;
/// A seat's glyph as a share of the seat's side.
const SEAT_GLYPH_SHARE: f32 = 0.5;

/// The hero card: padding, identity row, glyph seat and the gap between the
/// seat and the text, the gap between stacked parts, the meta row and the
/// primary action.
const HERO_PAD_PX: f32 = 14.0;
const HERO_IDENTITY_H_PX: f32 = 56.0;
const HERO_SEAT_PX: f32 = 52.0;
const HERO_SEAT_RADIUS_PX: f32 = tokens::LG;
const HERO_GAP_PX: f32 = 14.0;
const HERO_TEXT_GAP_PX: f32 = 2.0;
const HERO_TITLE_PX: f32 = text::TITLE + 1.0;
const HERO_INNER_GAP_PX: f32 = tokens::SM;
const HERO_META_H_PX: f32 = 24.0;
const HERO_ACTION_H_PX: f32 = 40.0;
const HERO_ACTION_PAD_X_PX: f32 = tokens::LG;
const HERO_ACTION_ICON_PX: f32 = 17.0;

/// A status note under the hero (a failed action): padding, the gap between
/// its parts, a message line's leading and height (two lines at most), the
/// alert seat, and the operator hint pill.
const NOTE_PAD_PX: f32 = tokens::MD;
const NOTE_GAP_PX: f32 = tokens::SM;
const NOTE_LEADING: f32 = 1.5;
const NOTE_LINE_H_PX: f32 = 18.0;
const NOTE_LINES: f32 = 2.0;
const NOTE_SEAT_PX: f32 = 28.0;
const NOTE_HINT_H_PX: f32 = 26.0;
/// One line of the hint's caption.
const HINT_CAPTION_H_PX: f32 = 16.0;
const NOTE_H: f32 = NOTE_PAD_PX * 2.0 + NOTE_LINES * NOTE_LINE_H_PX;
const NOTE_HINT_H: f32 = NOTE_H + NOTE_GAP_PX * 2.0 + HINT_CAPTION_H_PX + NOTE_HINT_H_PX;
const HINT_PAD_X_PX: f32 = 10.0;

/// The error state's glyph seat.
const ERROR_SEAT_PX: f32 = 44.0;

/// Exit-node rows: height, horizontal padding, the gap between parts, the
/// status dot and the selected check.
const EXIT_ROW_H_PX: f32 = 44.0;
const EXIT_ROW_PAD_X_PX: f32 = tokens::MD;
const EXIT_INNER_GAP_PX: f32 = tokens::SM;
const EXIT_DOT_PX: f32 = 8.0;
const EXIT_CHECK_PX: f32 = 16.0;

/// Peer rows: height, padding, the gap between parts, the icon seat and its
/// glyph, the gap between the title and its supporting line, the status dot
/// on the seat and the rows shown before the list scrolls.
const PEER_ROW_H_PX: f32 = 56.0;
const PEER_PAD_X_PX: f32 = tokens::SM + 2.0;
const PEER_INNER_GAP_PX: f32 = tokens::SM + 2.0;
const PEER_SEAT_PX: f32 = 36.0;
const PEER_SEAT_RADIUS_PX: f32 = 11.0;
const PEER_ICON_PX: f32 = 17.0;
const PEER_TEXT_GAP_PX: f32 = 2.0;
const PEER_DOT_PX: f32 = 9.0;
const PEER_DOT_OFFSET_PX: f32 = -1.0;
const VISIBLE_ROWS: f32 = 5.5;

/// A state glyph beside its word, and a trailing badge (path or last seen).
const STATE_ICON_PX: f32 = 13.0;
const BADGE_H_PX: f32 = 22.0;
const BADGE_PAD_X_PX: f32 = 9.0;
const BADGE_TEXT_PX: f32 = text::LABEL;
const BADGE_ICON_PX: f32 = 11.0;
const BADGE_FILL_ALPHA: f32 = 0.14;
/// The exit-node mark on a peer's title.
const PEER_MARK_PX: f32 = 12.0;
/// A small glyph in a meta pill (the MagicDNS globe).
const META_ICON_PX: f32 = 12.0;

/// Bar chip.
const CHIP_ICON_PX: f32 = 15.0;
const CHIP_DOT_PX: f32 = 6.0;
const CHIP_DOT_OFFSET_PX: f32 = -2.0;
const CHIP_IDLE_ALPHA: f32 = 0.6;

/// Small glyphs: the copy mark beside addresses and the note's alert.
const COPY_ICON_PX: f32 = 10.0;
const ALERT_ICON_PX: f32 = 14.0;

/// Panel height changes smaller than this are ignored.
const SIZE_EPSILON_PX: f32 = 0.5;

/// Gap between a section label and its card.
const SECTION_GAP_PX: f32 = tokens::XS + 2.0;

// ── Timing ───────────────────────────────────────────────────────────────

/// How often the chip refreshes (while it is on screen).
const CHIP_EVERY: Duration = Duration::from_secs(60);
/// How often the open panel refreshes.
const PANEL_EVERY: Duration = Duration::from_secs(5);

// ── Model (one per shell process) ────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
enum Busy {
    Up,
    Down,
    ExitNode(String),
}

/// A failed action: the CLI's message, and whether the operator hint fits.
#[derive(Clone)]
struct Problem {
    message: SharedString,
    operator: bool,
}

#[derive(Default)]
struct Model {
    status: Option<Rc<Result<Status, Error>>>,
    fetched: Option<Instant>,
    fetching: bool,
    busy: Option<Busy>,
    problem: Option<Problem>,
    flash: Flash,
    views: ViewSet,
}

thread_local! {
    static MODEL: Rc<RefCell<Model>> = Rc::new(RefCell::new(Model::default()));
}

fn model() -> Rc<RefCell<Model>> {
    MODEL.with(Rc::clone)
}

fn notify(cx: &mut App) {
    let views = model().borrow().views.clone();
    views.notify(cx);
}

/// Reads `tailscale status` off the UI thread (once at a time).
fn refresh(cx: &mut App) {
    let m = model();
    if std::mem::replace(&mut m.borrow_mut().fetching, true) {
        return;
    }
    cx.spawn(async move |cx| {
        let status = mandara_services::runtime::unblock(ts::status).await;
        let views = {
            let mut mb = m.borrow_mut();
            mb.status = Some(Rc::new(status));
            mb.fetched = Some(Instant::now());
            mb.fetching = false;
            mb.views.clone()
        };
        views.notify_async(cx);
    })
    .detach();
}

/// Marks the rendering view as on screen and refreshes data older than
/// `every`, scheduling the next redraw for when it goes stale.
fn keep_fresh(every: Duration, window: &mut Window, cx: &mut App) {
    let stale = {
        let m = model();
        let mb = m.borrow();
        mb.views.track(window);
        mb.fetched.is_none_or(|at| at.elapsed() >= every)
    };
    if stale {
        refresh(cx);
    }
    redraw_in(every + EXPIRY_MARGIN, window, cx);
}

/// Runs an action off the UI thread, then refreshes; the reply carries the
/// action's JSON (for commands) and failures land on the panel.
fn act(busy: Busy, cx: &mut App) -> async_channel::Receiver<Result<String, String>> {
    let (tx, rx) = async_channel::bounded(1);
    let m = model();
    if m.borrow().busy.is_some() {
        let _ = tx.try_send(Err(t("Tailscale is busy with another change").into()));
        return rx;
    }
    {
        let mut mb = m.borrow_mut();
        mb.busy = Some(busy.clone());
        mb.problem = None;
    }
    notify(cx);
    cx.spawn(async move |cx| {
        let work = busy.clone();
        let result: Result<Value, Error> = mandara_services::runtime::unblock(move || match work {
            Busy::Up => ts::up().map(|url| match url {
                Some(url) => {
                    let _ = mandara_services::session::open_uri(&url);
                    json!({ "connected": false, "login_url": url })
                }
                None => json!({ "connected": true }),
            }),
            Busy::Down => ts::down().map(|_| json!({ "connected": false })),
            Busy::ExitNode(target) => {
                let ip = if target.is_empty() || target == "none" {
                    None
                } else {
                    let status = ts::status()?;
                    let node = ts::resolve_exit_node(&status, &target).map_err(Error::Failed)?;
                    Some(node.ip().unwrap_or_default().to_string())
                };
                ts::set_exit_node(ip.as_deref()).map(|_| json!({ "exit_node": ip }))
            }
        })
        .await;
        {
            let mut mb = m.borrow_mut();
            mb.busy = None;
            match &result {
                Ok(v) if v.get("login_url").is_some() => {
                    mb.flash.show(true, t("Finish logging in in your browser"))
                }
                Ok(_) => {}
                Err(e) => {
                    mb.problem = Some(Problem {
                        message: e.message().into(),
                        operator: matches!(e, Error::NotOperator(_)),
                    })
                }
            }
            mb.fetched = None;
        }
        let _ = tx.try_send(result.map(|v| v.to_string()).map_err(|e| e.message()));
        cx.update(|cx| {
            refresh(cx);
            notify(cx);
        });
    })
    .detach();
    rx
}

fn copy(text: &str, cx: &mut App) {
    let ok = mandara_services::clipboard::serve(text.as_bytes().to_vec(), None);
    let m = model();
    match ok {
        Ok(()) => m
            .borrow()
            .flash
            .show(true, tf("Copied {text}", &[("text", &text)])),
        Err(e) => m.borrow().flash.show(false, e),
    }
    notify(cx);
}

// ── Pieces ───────────────────────────────────────────────────────────────

/// A bundled glyph for an OS name as Tailscale reports it.
fn os_glyph(os: &str) -> &'static str {
    match os.to_ascii_lowercase().as_str() {
        "windows" => "window",
        "macos" | "darwin" => "monitor",
        "ios" | "android" | "ipados" => "pointer",
        "linux" | "freebsd" | "openbsd" => "terminal",
        "" => "globe",
        _ => "server",
    }
}

fn ago(at: i64) -> String {
    tf(
        "seen {span} ago",
        &[("span", &duration_short(chrono::Utc::now().timestamp() - at))],
    )
}

/// The connection state's glyph, so it reads as icon + word, never colour
/// alone.
fn state_icon(backend: &Backend, busy: Option<&Busy>) -> &'static str {
    match (busy, backend) {
        (Some(Busy::Up), _) | (_, Backend::Starting) => "refresh",
        (Some(Busy::Down), _) => "power",
        (_, Backend::Running) => "check",
        (_, Backend::NeedsLogin) => "user",
        (_, Backend::NeedsMachineAuth) => "hourglass",
        (_, Backend::Stopped) => "power",
        (_, Backend::NoState | Backend::Other(_)) => "info",
    }
}

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill, without [`super::panel_fx::glass_card`]'s sheen.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> gpui::Div {
    div().clipped_card_surface(
        crate::style::radius(CARD_RADIUS_PX),
        Fill(fill, None),
        rim(palette),
        palette,
    )
}

/// A glyph on its tonal seat.
fn seat(icon_name: &'static str, side: f32, radius: f32, fill: Color, ink: Color) -> gpui::Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(radius)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

/// A grouped card's height for `n` rows of `row_h`, 2 px apart.
fn grouped_h(n: usize, row_h: f32) -> f32 {
    if n == 0 {
        return 0.0;
    }
    CARD_PAD_PX * 2.0 + n as f32 * row_h + n.saturating_sub(1) as f32 * ROW_GAP_PX
}

/// The hero's height: padding, identity row, the meta row when this device
/// has an address or a DNS identity, and the action.
fn hero_h(meta: bool) -> f32 {
    HERO_PAD_PX * 2.0
        + HERO_IDENTITY_H_PX
        + (if meta {
            HERO_INNER_GAP_PX + HERO_META_H_PX
        } else {
            0.0
        })
        + HERO_INNER_GAP_PX
        + HERO_ACTION_H_PX
}

/// Whether the hero draws its meta row.
fn hero_has_meta(s: &Status) -> bool {
    s.this.as_ref().and_then(Node::ip).is_some() || dns_identity(s).is_some()
}

/// The identity of this device inside its tailnet: its MagicDNS name, else
/// the tailnet's own name.
fn dns_identity(s: &Status) -> Option<&str> {
    s.this
        .as_ref()
        .map(|n| n.dns_name.as_str())
        .filter(|d| !d.is_empty())
        .or(s.tailnet.as_deref())
}

/// A copyable address: tabular monospace isolated left to right, with a copy
/// glyph on hover.
fn address(
    id: impl Into<gpui::ElementId>,
    ip: &str,
    palette: &MandaraPalette,
    cx: &App,
) -> AnyElement {
    let ip_owned = ip.to_string();
    let hover = wash(WASH_SOFT, palette);
    div()
        .id(id)
        .flex_none()
        .px(px(tokens::XS))
        .rounded(px(crate::style::radius(tokens::SM)))
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .cursor_pointer()
        .hover(move |s| s.bg(hover.hsla()))
        .font_family(fonts(cx).mono)
        .font_features(tabular_nums())
        .text_size(px(text::LABEL))
        .text_color(palette.on_surface_variant.hsla())
        .child(ltr_isolate(ip))
        .child(icon("copy", COPY_ICON_PX, palette.on_surface_variant))
        .on_click(move |_, _, cx| copy(&ip_owned, cx))
        .into_any_element()
}

/// The MagicDNS identity as a quiet pill beside the address.
fn dns_pill(name: &str, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(HERO_META_H_PX))
        .px(px(tokens::SM))
        .flex_1()
        .min_w(px(0.0))
        .rounded_full()
        .bg(wash(super::panel_fx::WASH_FAINT, palette).hsla())
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .child(icon("globe", META_ICON_PX, palette.on_surface_variant))
        .child(
            div()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(text::LABEL))
                .text_color(palette.on_surface_variant.hsla())
                .child(ltr_isolate(name)),
        )
        .into_any_element()
}

/// The hero's meta row: the address and the device's identity in the
/// tailnet, or nothing when neither is known.
fn meta_line(
    ip: Option<&str>,
    identity: Option<&str>,
    palette: &MandaraPalette,
    cx: &App,
) -> Option<AnyElement> {
    (ip.is_some() || identity.is_some()).then(|| {
        div()
            .h(px(HERO_META_H_PX))
            .row()
            .items_center()
            .gap(px(HERO_INNER_GAP_PX))
            .when_some(ip, |el, ip| {
                el.child(address("ts-self-ip", ip, palette, cx))
            })
            .when_some(identity, |el, name| el.child(dns_pill(name, palette)))
            .into_any_element()
    })
}

/// The state line of the hero: its glyph and its word.
fn state_line(
    backend: &Backend,
    busy: Option<&Busy>,
    state: &'static str,
    ink: Color,
) -> gpui::Div {
    div()
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .child(icon(state_icon(backend, busy), STATE_ICON_PX, ink))
        .child(
            div()
                .text_size(px(text::BODY_S))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink.hsla())
                .child(state),
        )
}

/// The hero's one action: filled for Connect / Log in, a coral tonal pill
/// for Disconnect (the destructive direction), keeping the `ts-toggle` id.
fn action(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    destructive: bool,
    palette: &MandaraPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let (bg, ink) = if destructive {
        (
            palette.surface_container_high,
            readable(palette.urgent_coral, palette),
        )
    } else {
        (palette.primary, palette.on_primary)
    };
    let hover = bg.mix(ink, alpha::HOVER_FILLED);
    div()
        .id(id)
        .w_full()
        .h(px(HERO_ACTION_H_PX))
        .px(px(HERO_ACTION_PAD_X_PX))
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .gap(px(tokens::SM))
        .cursor_pointer()
        .bg(bg.hsla())
        .text_color(ink.hsla())
        .text_size(px(text::BODY))
        .font_weight(FontWeight::SEMIBOLD)
        .hover(move |s| s.bg(hover.hsla()))
        .child(icon(glyph, HERO_ACTION_ICON_PX, ink))
        .child(label)
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// The hero action while an action is in flight: the same pill, quiet, with
/// no handler (as before).
fn busy_action(palette: &MandaraPalette) -> AnyElement {
    div()
        .w_full()
        .h(px(HERO_ACTION_H_PX))
        .rounded_full()
        .bg(palette.surface_container_high.hsla())
        .row()
        .items_center()
        .justify_center()
        .gap(px(tokens::SM))
        .child(icon(
            "refresh",
            HERO_ACTION_ICON_PX,
            palette.on_surface_variant,
        ))
        .child(
            div()
                .text_size(px(text::BODY))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.on_surface_variant.hsla())
                .child(t("Working…")),
        )
        .into_any_element()
}

fn hero(s: &Status, busy: Option<&Busy>, palette: &MandaraPalette, cx: &App) -> AnyElement {
    let connected = s.connected();
    let accent = readable(
        if connected {
            palette.primary
        } else {
            palette.on_surface_variant
        },
        palette,
    );
    let me = s.this.as_ref();
    let name: SharedString = me
        .map(|n| SharedString::from(n.name.clone()))
        .unwrap_or_else(|| t("This device").into());
    let state = match (busy, &s.backend) {
        (Some(Busy::Up), _) => t("Connecting…"),
        (Some(Busy::Down), _) => t("Disconnecting…"),
        (_, b) => b.label(),
    };
    let primary_action = match busy {
        Some(_) => busy_action(palette),
        None => {
            let (label, glyph, go, destructive) = if connected {
                (t("Disconnect"), "power", Busy::Down, true)
            } else if s.backend == Backend::NeedsLogin {
                (t("Log in"), "user", Busy::Up, false)
            } else {
                (t("Connect"), "power", Busy::Up, false)
            };
            action(
                "ts-toggle",
                glyph,
                label,
                destructive,
                palette,
                move |_, cx| drop(act(go.clone(), cx)),
            )
            .into_any_element()
        }
    };
    let meta = meta_line(me.and_then(Node::ip), dns_identity(s), palette, cx);
    tonal_card(palette.surface_container_low, palette)
        .p(px(HERO_PAD_PX))
        .flex()
        .flex_col()
        .gap(px(HERO_INNER_GAP_PX))
        .child(
            div()
                .h(px(HERO_IDENTITY_H_PX))
                .row()
                .items_center()
                .gap(px(HERO_GAP_PX))
                .child(seat(
                    os_glyph(me.map(|n| n.os.as_str()).unwrap_or_default()),
                    HERO_SEAT_PX,
                    HERO_SEAT_RADIUS_PX,
                    palette.surface_container_high,
                    accent,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(HERO_TEXT_GAP_PX))
                        .text_start()
                        .child(
                            div()
                                .text_size(px(HERO_TITLE_PX))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.on_surface.hsla())
                                .truncate()
                                .child(name),
                        )
                        .child(state_line(&s.backend, busy, state, accent)),
                ),
        )
        .when_some(meta, |el, m| el.child(m))
        .child(primary_action)
        .into_any_element()
}

/// The title of an error state, shared by the header's supporting line and
/// its card.
fn error_title(e: &Error) -> &'static str {
    match e {
        Error::NotInstalled => t("Tailscale isn't installed"),
        Error::Daemon(_) => t("Tailscale isn't running"),
        Error::NotOperator(_) | Error::Failed(_) => t("Couldn't read Tailscale"),
    }
}

/// The error state as a designed card: a tonal container, a tinted seat, the
/// title and the CLI's own words.
fn error_card(e: &Error, palette: &MandaraPalette) -> AnyElement {
    let (glyph, hint, tint): (&'static str, String, Color) = match e {
        Error::NotInstalled => (
            "download",
            t("Install the tailscale package, then start tailscaled").to_string(),
            readable(palette.primary, palette),
        ),
        Error::Daemon(_) => (
            "alert",
            t("Start it with: sudo systemctl enable --now tailscaled").to_string(),
            readable(palette.warning_amber, palette),
        ),
        Error::NotOperator(msg) | Error::Failed(msg) => (
            "alert",
            msg.clone(),
            readable(palette.urgent_coral, palette),
        ),
    };
    tonal_card(palette.surface_container_low, palette)
        .h(px(EMPTY_H))
        .p(px(tokens::LG))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(tokens::SM))
        .child(seat(
            glyph,
            ERROR_SEAT_PX,
            tokens::MD,
            tint.with_alpha(BADGE_FILL_ALPHA),
            tint,
        ))
        .child(
            div()
                .text_size(px(text::BODY))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.on_surface.hsla())
                .child(error_title(e)),
        )
        .child(
            div()
                .max_w_full()
                .text_size(px(text::BODY_S))
                .text_center()
                .line_clamp(3)
                .text_color(palette.on_surface_variant.hsla())
                .child(hint),
        )
        .into_any_element()
}

fn problem_note(p: &Problem, palette: &MandaraPalette, cx: &App) -> AnyElement {
    let coral = readable(palette.urgent_coral, palette);
    let mono = fonts(cx).mono;
    tonal_card(palette.surface_container_low, palette)
        .p(px(NOTE_PAD_PX))
        .flex()
        .flex_col()
        .gap(px(NOTE_GAP_PX))
        .child(
            div()
                .row()
                .items_start()
                .gap(px(tokens::SM))
                .child(
                    div()
                        .size(px(NOTE_SEAT_PX))
                        .flex_none()
                        .rounded(px(crate::style::radius(tokens::SM)))
                        .bg(coral.with_alpha(BADGE_FILL_ALPHA).hsla())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("alert", ALERT_ICON_PX, coral)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(text::BODY_S))
                        .line_height(gpui::relative(NOTE_LEADING))
                        .line_clamp(2)
                        .text_color(palette.on_surface.hsla())
                        .child(p.message.clone()),
                ),
        )
        .when(p.operator, |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(NOTE_GAP_PX))
                    .child(caption(t("Allow your user once:"), palette))
                    .child(
                        div()
                            .id("ts-operator-hint")
                            .h(px(NOTE_HINT_H_PX))
                            .px(px(HINT_PAD_X_PX))
                            .rounded_full()
                            .bg(palette.surface_container_high.hsla())
                            .row()
                            .items_center()
                            .gap(px(tokens::XS))
                            .cursor_pointer()
                            .font_family(mono)
                            .text_size(px(text::LABEL))
                            .text_color(palette.on_surface_variant.hsla())
                            .child(ts::OPERATOR_HINT)
                            .child(icon("copy", COPY_ICON_PX, palette.on_surface_variant))
                            .on_click(|_, _, cx| copy(ts::OPERATOR_HINT, cx)),
                    ),
            )
        })
        .into_any_element()
}

/// One exit-node choice: a grouped tonal row, the selected one in the strong
/// tone, the others on `surface_container_high`.
fn exit_row(
    id: usize,
    label: SharedString,
    online: bool,
    active: bool,
    target: String,
    palette: &MandaraPalette,
) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let hover = wash(WASH_SOFT, palette);
    let ink = if active { accent } else { palette.on_surface };
    let dot = if online {
        readable(palette.success_emerald, palette)
    } else {
        palette.on_surface_variant.with_alpha(CHIP_IDLE_ALPHA)
    };
    div()
        .id(("ts-exit", id))
        .h(px(EXIT_ROW_H_PX))
        .px(px(EXIT_ROW_PAD_X_PX))
        .rounded(px(crate::style::radius(INNER_RADIUS_PX)))
        .row()
        .items_center()
        .gap(px(EXIT_INNER_GAP_PX))
        .cursor_pointer()
        .when(active, |el| el.bg(palette.primary_container.hsla()))
        .when(!active, |el| {
            el.bg(palette.surface_container_high.hsla())
                .hover(move |s| s.bg(hover.hsla()))
        })
        .when(id > 0, |el| {
            el.child(
                div()
                    .size(px(EXIT_DOT_PX))
                    .flex_none()
                    .rounded_full()
                    .bg(dot.hsla()),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(text::BODY_S))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(ink.hsla())
                .child(label),
        )
        .when(active, |el| el.child(icon("check", EXIT_CHECK_PX, accent)))
        .when(!active, |el| {
            el.on_click(move |_, _, cx| drop(act(Busy::ExitNode(target.clone()), cx)))
        })
        .into_any_element()
}

fn exit_picker(s: &Status, busy: Option<&Busy>, palette: &MandaraPalette) -> AnyElement {
    let current = s.exit_node().map(|n| n.id.clone());
    let pending = match busy {
        Some(Busy::ExitNode(t)) => Some(t.clone()),
        _ => None,
    };
    let mut rows = vec![exit_row(
        0,
        t("None").into(),
        true,
        (current.is_none() && pending.is_none()) || pending.as_deref() == Some(""),
        String::new(),
        palette,
    )];
    for (i, n) in s.exit_options().enumerate() {
        let target = n.ip().unwrap_or_default().to_string();
        let active = pending
            .as_deref()
            .map_or(current.as_deref() == Some(n.id.as_str()), |p| p == target);
        rows.push(exit_row(
            i + 1,
            n.name.clone().into(),
            n.online,
            active,
            target,
            palette,
        ));
    }
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD_PX))
        .flex()
        .flex_col()
        .gap(px(ROW_GAP_PX))
        .children(rows)
        .into_any_element()
}

/// The trailing path pill of an online peer: direct, or the relay region.
fn path_badge(n: &Node, palette: &MandaraPalette) -> AnyElement {
    let direct = n.direct();
    let (label, tint) = if direct {
        (
            t("direct").to_string(),
            readable(palette.success_emerald, palette),
        )
    } else {
        (
            tf("relay · {region}", &[("region", &n.relay)]),
            readable(palette.warning_amber, palette),
        )
    };
    div()
        .h(px(BADGE_H_PX))
        .px(px(BADGE_PAD_X_PX))
        .flex_none()
        .rounded_full()
        .bg(tint.with_alpha(BADGE_FILL_ALPHA).hsla())
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .text_size(px(BADGE_TEXT_PX))
        .font_weight(FontWeight::MEDIUM)
        .font_features(tabular_nums())
        .text_color(tint.hsla())
        .child(icon(
            if direct { "bolt" } else { "cloud" },
            BADGE_ICON_PX,
            tint,
        ))
        .child(label)
        .into_any_element()
}

fn peer_row(i: usize, n: &Node, palette: &MandaraPalette, cx: &App) -> AnyElement {
    let emerald = readable(palette.success_emerald, palette);
    let (state_glyph, state_word, state_tint) = if n.online {
        ("check", t("Online"), emerald)
    } else if n.last_seen.is_some() {
        ("clock", t("Offline"), palette.on_surface_variant)
    } else {
        ("circle", t("Offline"), palette.on_surface_variant)
    };
    let seat_tint = if n.online {
        readable(palette.primary, palette)
    } else {
        palette.on_surface_variant
    };
    let dot = if n.online {
        emerald
    } else {
        palette.on_surface_variant.with_alpha(CHIP_IDLE_ALPHA)
    };
    let glyph = div()
        .relative()
        .size(px(PEER_SEAT_PX))
        .flex_none()
        .rounded(px(crate::style::radius(PEER_SEAT_RADIUS_PX)))
        .bg(palette.surface_container_high.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(os_glyph(&n.os), PEER_ICON_PX, seat_tint))
        .child(
            div()
                .absolute()
                .inset_end(px(PEER_DOT_OFFSET_PX))
                .bottom(px(PEER_DOT_OFFSET_PX))
                .size(px(PEER_DOT_PX))
                .rounded_full()
                .border_2()
                .border_color(palette.surface_container_low.hsla())
                .bg(dot.hsla()),
        );
    let trailing: Option<AnyElement> = if n.online {
        Some(path_badge(n, palette))
    } else {
        n.last_seen.map(|at| {
            div()
                .flex_none()
                .font_features(tabular_nums())
                .text_size(px(text::LABEL))
                .text_color(palette.on_surface_variant.hsla())
                .child(ltr_isolate(&ago(at)))
                .into_any_element()
        })
    };
    div()
        .h(px(PEER_ROW_H_PX))
        .flex_none()
        .px(px(PEER_PAD_X_PX))
        .rounded(px(crate::style::radius(INNER_RADIUS_PX)))
        .bg(wash(super::panel_fx::WASH_FAINT, palette).hsla())
        .row()
        .items_center()
        .gap(px(PEER_INNER_GAP_PX))
        .child(glyph)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(PEER_TEXT_GAP_PX))
                .text_start()
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(tokens::XS))
                        .child(
                            div()
                                .min_w(px(0.0))
                                .truncate()
                                .text_size(px(text::BODY))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.on_surface.hsla())
                                .child(n.name.clone()),
                        )
                        .when(n.exit_node, |el| {
                            el.child(icon(
                                "external",
                                PEER_MARK_PX,
                                readable(palette.primary, palette),
                            ))
                        }),
                )
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(tokens::XS + 1.0))
                        .text_size(px(text::LABEL))
                        .child(icon(state_glyph, STATE_ICON_PX, state_tint))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(state_tint.hsla())
                                .child(state_word),
                        )
                        .when(!n.os.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_color(palette.on_surface_variant.hsla())
                                    .child("·"),
                            )
                            .child(
                                div()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_color(palette.on_surface_variant.hsla())
                                    .child(n.os.clone()),
                            )
                        })
                        .when_some(n.ip(), |el, ip| {
                            el.child(address(("ts-peer-ip", i), ip, palette, cx))
                        }),
                ),
        )
        .when_some(trailing, |el, badge| el.child(badge))
        .into_any_element()
}

/// A section label row: a small caps line, with an optional element at the
/// reading end.
fn section_label(
    label: impl Into<SharedString>,
    trailing: Option<AnyElement>,
    palette: &MandaraPalette,
) -> gpui::Div {
    let label: SharedString = label.into();
    div()
        .h(px(SECTION_H_PX))
        .row()
        .items_center()
        .justify_between()
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette.on_surface_variant.hsla())
        .font_features(tabular_nums())
        .child(label)
        .when_some(trailing, |el, t| el.child(t))
}

// ── Views ────────────────────────────────────────────────────────────────

fn bar_view(palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    keep_fresh(CHIP_EVERY, window, cx);
    let m = model();
    let mb = m.borrow();
    let (connected, exit) = match mb.status.as_deref() {
        Some(Ok(s)) => (s.connected(), s.connected() && s.exit_node().is_some()),
        _ => (false, false),
    };
    let tint = if connected {
        readable(palette.primary, palette)
    } else {
        palette.on_surface_variant.with_alpha(CHIP_IDLE_ALPHA)
    };
    div()
        .relative()
        .flex()
        .items_center()
        .child(icon("globe", crate::style::bar_icon(CHIP_ICON_PX), tint))
        .when(exit, |el| {
            let dot = readable(palette.tertiary, palette);
            el.child(
                div()
                    .absolute()
                    .inset_end(px(CHIP_DOT_OFFSET_PX))
                    .bottom(px(CHIP_DOT_OFFSET_PX))
                    .size(px(CHIP_DOT_PX))
                    .rounded_full()
                    .bg(dot.hsla()),
            )
        })
        .into_any_element()
}

/// The header: a glyph seat in the one strong tone, the title and the
/// supporting line.
fn panel_header(subtitle: String, palette: &MandaraPalette) -> gpui::Div {
    let accent = readable(palette.primary, palette);
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP_PX))
        .child(seat(
            "globe",
            HEADER_SEAT_PX,
            HEADER_SEAT_RADIUS_PX,
            palette.primary_container,
            accent,
        ))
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
                        .text_size(px(text::TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .whitespace_nowrap()
                        .truncate()
                        .child(t("Tailscale")),
                )
                .child(
                    div()
                        .text_size(px(text::BODY_S))
                        .text_color(palette.on_surface_variant.hsla())
                        .whitespace_nowrap()
                        .truncate()
                        .child(subtitle),
                ),
        )
}

struct View {
    p: PanelCx,
    size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>,
}

impl View {
    fn set_height(&self, h: f32) {
        if (f32::from(self.size_cell.get().height) - h).abs() > SIZE_EPSILON_PX {
            self.size_cell.set(size(px(PANEL_W), px(h)));
        }
    }

    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        if self.p.progress() > 0.0 {
            keep_fresh(PANEL_EVERY, window, cx);
        } else {
            model().borrow().views.track(window);
        }
        let m = model();
        let (status, busy, problem, flash) = {
            let mb = m.borrow();
            (
                mb.status.clone(),
                mb.busy.clone(),
                mb.problem.clone(),
                mb.flash.clone(),
            )
        };
        let flash = flash.current(window, cx);
        let p = &self.p;
        let accent = readable(palette.primary, palette);
        let mut h = PAD * 2.0 + HEADER_H;
        let (subtitle, body): (String, Vec<AnyElement>) = match status.as_deref() {
            None => {
                h += GAP + EMPTY_H;
                (
                    t("Checking…").into(),
                    vec![
                        empty_state(
                            "globe",
                            t("Checking Tailscale…"),
                            t("Reading tailscale status"),
                            EMPTY_H,
                            palette,
                        )
                        .into_any_element(),
                    ],
                )
            }
            Some(Err(e)) => {
                h += GAP + EMPTY_H;
                let mut blocks = vec![error_card(e, palette)];
                if matches!(e, Error::NotInstalled) {
                    h += GAP + PILL_H_PX;
                    blocks.push(
                        pill_button(
                            "ts-download",
                            Some("download"),
                            t("Download"),
                            accent,
                            palette,
                            |_, cx| {
                                cx.spawn(async move |cx| {
                                    let result = mandara_services::runtime::unblock(|| {
                                        mandara_services::session::open_uri(DOWNLOAD_URL)
                                    })
                                    .await;
                                    if let Err(error) = result {
                                        model().borrow_mut().flash.show(false, error.to_string());
                                        cx.update(notify);
                                    }
                                })
                                .detach();
                            },
                        )
                        .into_any_element(),
                    );
                }
                (error_title(e).to_string(), blocks)
            }
            Some(Ok(s)) => {
                let mut blocks = vec![hero(s, busy.as_ref(), palette, cx)];
                h += GAP + hero_h(hero_has_meta(s));
                if let Some(pr) = &problem {
                    h += GAP + (if pr.operator { NOTE_HINT_H } else { NOTE_H });
                    blocks.push(problem_note(pr, palette, cx));
                }
                let subtitle = match &s.tailnet {
                    Some(net) => net.clone(),
                    None => s.backend.label().to_string(),
                };
                if s.backend == Backend::NeedsLogin {
                    h += GAP + EMPTY_H;
                    blocks.push(
                        empty_state(
                            "user",
                            t("You're logged out"),
                            t("Log in to join your tailnet; the page opens in your browser"),
                            EMPTY_H,
                            palette,
                        )
                        .into_any_element(),
                    );
                } else {
                    let options = s.exit_options().count();
                    if options > 0 {
                        h += GAP
                            + SECTION_H_PX
                            + SECTION_GAP_PX
                            + grouped_h(options + 1, EXIT_ROW_H_PX);
                        blocks.push(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(SECTION_GAP_PX))
                                .child(section_label(t("Exit node"), None, palette))
                                .child(exit_picker(s, busy.as_ref(), palette))
                                .into_any_element(),
                        );
                    }
                    let n = s.peers.len();
                    if n == 0 {
                        h += GAP + EMPTY_H;
                        blocks.push(
                            empty_state(
                                "globe",
                                t("No other devices yet"),
                                t("Devices you add to your tailnet appear here"),
                                EMPTY_H,
                                palette,
                            )
                            .into_any_element(),
                        );
                    } else {
                        let list_h = (n as f32).min(VISIBLE_ROWS) * (PEER_ROW_H_PX + ROW_GAP_PX)
                            - ROW_GAP_PX;
                        h += GAP + SECTION_H_PX + SECTION_GAP_PX + CARD_PAD_PX * 2.0 + list_h;
                        let label = tf(
                            "Devices · {online} of {total} online",
                            &[("online", &s.online_count()), ("total", &n)],
                        );
                        let rows: Vec<AnyElement> = s
                            .peers
                            .iter()
                            .enumerate()
                            .map(|(i, peer)| peer_row(i, peer, palette, cx))
                            .collect();
                        blocks.push(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(SECTION_GAP_PX))
                                .child(section_label(label, None, palette))
                                .child(
                                    tonal_card(palette.surface_container_low, palette)
                                        .p(px(CARD_PAD_PX))
                                        .child(
                                            div().h(px(list_h)).child(
                                                div()
                                                    .id("ts-peers")
                                                    .size_full()
                                                    .overflow_y_scroll()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(ROW_GAP_PX))
                                                    .children(rows),
                                            ),
                                        ),
                                )
                                .into_any_element(),
                        );
                    }
                }
                (subtitle, blocks)
            }
        };
        self.set_height(h);
        let mut col = div().flex().flex_col().gap(px(GAP)).child(reveal(
            p,
            0,
            panel_header(subtitle, palette),
        ));
        for (i, b) in body.into_iter().enumerate() {
            col = col.child(reveal(p, i + 1, b));
        }
        div()
            .relative()
            .size_full()
            .p(px(PAD))
            .child(col)
            .when_some(flash, |el, (ok, msg)| {
                el.child(toast(ok, msg, PAD, palette))
            })
            .into_any_element()
    }
}

// ── Commands ─────────────────────────────────────────────────────────────

fn node_json(n: &Node) -> Value {
    json!({
        "name": n.name, "dns_name": n.dns_name, "ips": n.ips, "os": n.os, "online": n.online,
        "exit_node": n.exit_node, "exit_node_option": n.exit_node_option, "last_seen": n.last_seen,
        "path": if n.direct() { "direct" } else { "relay" }, "relay": n.relay, "cur_addr": n.cur_addr,
        "rx_bytes": n.rx_bytes, "tx_bytes": n.tx_bytes,
    })
}

fn status_json(s: &Status) -> Value {
    json!({
        "backend": s.backend, "connected": s.connected(), "version": s.version, "tailnet": s.tailnet,
        "self": s.this.as_ref().map(node_json), "exit_node": s.exit_node().map(|n| n.name.clone()),
        "online": s.online_count(), "peers": s.peers.iter().map(node_json).collect::<Vec<_>>(),
        "login_url": s.auth_url, "health": s.health,
    })
}

pub fn register(r: &mut PluginRegistry) {
    r.register(
        PluginManifest::builtin(
            ID,
            tk("Tailscale"),
            tk("Your tailnet: this device, exit node and peers with their paths"),
            Some(Zone::Right),
        )
        .opt_in(),
        |window, cx, panel_cx| {
            let bar = fn_view(None, bar_view, window, cx);
            let size_cell = Rc::new(Cell::new(size(
                px(PANEL_W),
                px(PAD * 2.0 + HEADER_H + GAP + EMPTY_H),
            )));
            let view = View {
                p: panel_cx.clone(),
                size_cell: size_cell.clone(),
            };
            let panel = fn_view(
                None,
                move |palette, window, cx| view.render(palette, window, cx),
                window,
                cx,
            );
            PluginInstance {
                bar: Some(bar),
                panel: Some(PanelSpec {
                    view: panel,
                    size: size_cell,
                }),
                ..PluginInstance::empty()
            }
        },
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "tailscale status",
            tk("This device, the exit node in use and every peer (JSON)"),
            |_, _| {
                Ok(crate::powerctl::pending(|| {
                    ts::status()
                        .map(|s| status_json(&s))
                        .map_err(|e| e.message())
                }))
            },
        ),
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "tailscale up",
            tk("Connect to the tailnet (answers with a login link when the device must log in)"),
            |_, cx| Ok(Output::Pending(act(Busy::Up, cx))),
        ),
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "tailscale down",
            tk("Disconnect from the tailnet"),
            |_, cx| Ok(Output::Pending(act(Busy::Down, cx))),
        ),
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "tailscale exit-node",
            tk("Route traffic through a peer, or stop with none"),
            |a, cx| {
                let target = a.rest(0);
                let target = if target.eq_ignore_ascii_case("none") {
                    String::new()
                } else {
                    target
                };
                Ok(Output::Pending(act(Busy::ExitNode(target), cx)))
            },
        )
        .arg(ArgSpec::required(
            "peer",
            ArgKind::String,
            tk("peer name, MagicDNS name or IP, or none"),
        ))
        .example("tailscale exit-node nas")
        .example("tailscale exit-node none"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_names_map_to_bundled_glyphs() {
        assert_eq!(os_glyph("linux"), "terminal");
        assert_eq!(os_glyph("macOS"), "monitor");
        assert_eq!(os_glyph("android"), "pointer");
        assert_eq!(os_glyph("windows"), "window");
        assert_eq!(os_glyph("plan9"), "server");
        for g in [
            "terminal", "monitor", "pointer", "window", "server", "globe",
        ] {
            assert!(crate::icons::svg_source(g).is_some(), "{g} is bundled");
        }
    }
}
