//! Authenticator plugin: TOTP / HOTP two-factor codes. Accounts live in the
//! Secret Service keyring (never in plaintext on disk); the panel leads with
//! the first account's code as its hero (very large grouped digits, service,
//! account and a real countdown), then lists the rest with monograms,
//! grouped codes and circular countdown rings. It searches, copies a code
//! with a click (flagged as a secret and wiped from the clipboard after a
//! timeout) and adds accounts from a pasted `otpauth://` link or a QR code
//! scanned from a screen region.
//!
//! The keyring is opened only when the panel opens or a command needs it.
//! Settings (`[plugins.settings.authenticator]`): `clear_seconds`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, App, AppContext as _, Div, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder as _, px, size,
};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::authenticator::{self as otp, Account, AuthCommand, AuthService, AuthState, AuthStatus, OtpKind};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::extras::{CONTROL_H, Flash, caption, monogram, name_color, search_box, toast};
use super::fn_view;
use super::panel_fx::{Cached, PanelShape, ViewSet, chip, empty_state, meter, pill_button, readable, redraw_in, rim};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{fonts, tabular_nums};
use crate::icons::{icon, ring};
use crate::kit::{alpha, icon_button, reveal, text, tokens};
use crate::text_field::TextField;

pub const ID: &str = "authenticator";

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, no dividers, one
// hero (the first account's code) and one strong tone (the header's glyph
// seat). Everything a person could want to change is a setting; what stays
// fixed is a named constant.

const PANEL_W: f32 = 404.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = 14.0;
const GAP: f32 = 12.0;
/// Gap between the hero and the grouped list under it.
const BLOCK_GAP: f32 = 8.0;

const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = 12.0;
/// The glyph's share of its seat.
const SEAT_GLYPH_SHARE: f32 = 0.5;
/// Radius of a seat nested in a card.
const SEAT_RADIUS: f32 = tokens::MD;

/// Padding and inner rhythm of a card.
const CARD_PAD: f32 = tokens::LG;
const INNER_GAP: f32 = tokens::SM;

// ── Hero ────────────────────────────────────────────────────────────────

/// The hero card's top row (monogram, names, delete).
const HERO_TOP_H: f32 = 40.0;
/// The code: very large, in the monospace face, with its line box.
const HERO_CODE_PX: f32 = 36.0;
const HERO_CODE_LINE_PX: f32 = 44.0;
const HERO_TITLE_LINE_PX: f32 = 18.0;
/// The gap around the code line.
const HERO_GAP: f32 = tokens::SM;
/// The countdown bar and the row that holds it, the seconds and the copy pill.
const HERO_BAR_H: f32 = 8.0;
const HERO_FOOT_H: f32 = 32.0;
/// The hero's whole height: padding, top row, code line, foot.
const HERO_H: f32 = CARD_PAD * 2.0 + HERO_TOP_H + HERO_GAP * 2.0 + HERO_CODE_LINE_PX + HERO_FOOT_H;

// ── List rows ────────────────────────────────────────────────────────────

const ROW_H: f32 = 56.0;
const ROW_GAP: f32 = 4.0;
const ROW_PAD_X: f32 = 10.0;
/// Rows are this much tighter than the card's concentric radius.
const ROW_RADIUS_INSET: f32 = 4.0;
const ROW_GAP_X: f32 = 8.0;
const ROW_HOVER_ALPHA: f32 = 0.05;
/// Line boxes of a row's three lines, so they fit its height.
const ROW_TITLE_LINE_PX: f32 = 17.0;
const ROW_SUB_LINE_PX: f32 = 14.0;
const ROW_CODE_LINE_PX: f32 = 20.0;
const ROW_CODE_PX: f32 = 17.0;
const MONOGRAM_PX: f32 = 36.0;
const TITLE_GAP_PX: f32 = 6.0;
const CHECK_ICON_PX: f32 = 12.0;
/// Inner padding of the grouped list card.
const LIST_PAD_PX: f32 = 4.0;

/// The countdown ring and the counter pill.
const RING_D: f32 = 26.0;
const RING_STROKE_PX: f32 = 2.5;
const RING_TRACK_ALPHA: f32 = 0.12;
const RING_TEXT_PX: f32 = 9.5;
const COUNTER_TEXT_PX: f32 = 9.5;

/// Countdown turns coral in the last seconds.
const URGENT_SECONDS: f64 = 6.0;
/// Countdown repaint cadence.
const TICK: Duration = Duration::from_millis(250);
/// Ticks land just after the boundary they wait for.
const TICK_MARGIN: Duration = Duration::from_millis(5);

// ── Controls ─────────────────────────────────────────────────────────────

const ACTION_H: f32 = 32.0;
const ACTION_PAD_X: f32 = 14.0;
const ACTION_GAP: f32 = 6.0;
const ACTION_GLYPH_PX: f32 = 14.0;
/// A compact copy seat in a row.
const COPY_SEAT_PX: f32 = 24.0;
const COPY_GLYPH_PX: f32 = 12.0;
const COPIED_FILL_ALPHA: f32 = 0.16;
const DELETE_PX: f32 = 24.0;
const ARMED_FILL_ALPHA: f32 = 0.14;

// ── Add-account card ─────────────────────────────────────────────────────

const ADD_PAD: f32 = tokens::LG;
const ADD_GAP: f32 = tokens::MD;
const ADD_TITLE_H: f32 = 18.0;
const ADD_ICON_PX: f32 = 14.0;
const ADD_BUTTONS_GAP: f32 = tokens::SM;
/// The card's height: its padding, title row, field and action row.
const ADD_H: f32 = ADD_PAD * 2.0 + ADD_TITLE_H + ADD_GAP * 2.0 + CONTROL_H + ACTION_H;

// ── Behaviour ────────────────────────────────────────────────────────────

/// Panel height changes smaller than this don't resize the surface.
const RESIZE_EPSILON_PX: f32 = 0.5;
const EMPTY_H: f32 = 200.0;
const FOOTER_H: f32 = 18.0;
/// Room under a status empty state for its action button.
const STATUS_ACTION_H: f32 = 40.0;
/// A delete needs a second click within this window.
const ARM_FOR: Duration = Duration::from_secs(3);
/// A copied row shows its check this long.
const COPIED_FOR: Duration = Duration::from_millis(1600);
const MAX_CLEAR_SECONDS: i64 = 600;
/// Wait for the panel to slide away before freezing the screen for a scan.
const PANEL_CLEAR_DELAY: Duration = Duration::from_millis(280);
/// Codes cached per account and time step (cleared when exceeded).
const CODE_CACHE_CAP: usize = 64;
/// Show the search box from this many accounts.
const SEARCH_FROM: usize = 4;
/// Rows visible before the list scrolls (`visible_rows`).
pub const DEFAULT_VISIBLE_ROWS: i64 = 6;
pub const VISIBLE_ROWS_RANGE: (i64, i64) = (2, 16);

const BAR_ICON_PX: f32 = 15.0;

#[derive(Default)]
struct Model {
    service: Option<AuthService>,
    state: AuthState,
    search: Option<Entity<TextField>>,
    uri: Option<Entity<TextField>>,
    adding: bool,
    copied: Option<(String, Instant)>,
    armed: Option<(String, Instant)>,
    busy: bool,
    /// Grouped code per account id, keyed by its time step / counter: the
    /// HMAC runs once per step instead of on every frame.
    codes: HashMap<String, (u64, SharedString)>,
}

thread_local! {
    static MODEL: Rc<RefCell<Model>> = Rc::new(RefCell::new(Model::default()));
    /// The panel: keyring results notify just this view.
    static VIEWS: ViewSet = ViewSet::default();
}

fn model() -> Rc<RefCell<Model>> {
    MODEL.with(|m| m.clone())
}

fn views() -> ViewSet {
    VIEWS.with(ViewSet::clone)
}

/// Rows visible before the list scrolls (`visible_rows`).
fn visible_rows(cx: &App) -> usize {
    crate::state::config(cx).read(cx).snapshot().plugins.setting(ID, "visible_rows", DEFAULT_VISIBLE_ROWS).clamp(VISIBLE_ROWS_RANGE.0, VISIBLE_ROWS_RANGE.1) as usize
}

/// The step a code is valid for: the TOTP window or the HOTP counter.
fn code_step(a: &Account, unix_secs: u64) -> u64 {
    match a.kind {
        OtpKind::Totp { period } => unix_secs / period.max(1),
        OtpKind::Hotp { counter } => counter,
    }
}

/// The grouped code of `a` at `unix_secs`, computed once per step.
fn cached_code(codes: &mut HashMap<String, (u64, SharedString)>, a: &Account, unix_secs: u64) -> SharedString {
    let step = code_step(a, unix_secs);
    if let Some((s, code)) = codes.get(&a.id)
        && *s == step
    {
        return code.clone();
    }
    if codes.len() >= CODE_CACHE_CAP {
        codes.clear();
    }
    let code = SharedString::from(otp::group_code(&a.code(unix_secs)));
    codes.insert(a.id.clone(), (step, code.clone()));
    code
}

/// The actor (spawned on first use; it stays idle until asked).
fn service(cx: &mut App) -> AuthService {
    let m = model();
    if let Some(s) = m.borrow().service.clone() {
        return s;
    }
    let s = otp::spawn_authenticator_service();
    m.borrow_mut().service = Some(s.clone());
    let updates = s.updates.clone();
    cx.spawn(async move |cx| {
        while let Ok(state) = updates.recv().await {
            model().borrow_mut().state = state;
            views().notify_async(cx);
        }
    })
    .detach();
    s
}

fn clear_after(cx: &App) -> Option<Duration> {
    let default = i64::try_from(otp::DEFAULT_CLEAR_SECONDS).unwrap_or(MAX_CLEAR_SECONDS);
    let secs = crate::state::config(cx).read(cx).get().plugins.setting(ID, "clear_seconds", default).clamp(0, MAX_CLEAR_SECONDS);
    (secs > 0).then(|| Duration::from_secs(secs.unsigned_abs()))
}

fn unix_now() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}

/// Sends a command; failures surface as a toast.
fn send(command: AuthCommand, flash: Option<Flash>, cx: &mut App) {
    let rx = service(cx).request(command);
    cx.spawn(async move |cx| {
        if let Ok(result) = rx.recv().await {
            if let (Some(flash), Err(e)) = (flash, &result) {
                flash.show(false, e.clone());
            }
            views().notify_async(cx);
        }
    })
    .detach();
}

fn copy_code(account: &Account, flash: &Flash, cx: &mut App) {
    let code = account.code(unix_now().as_secs());
    let clear = clear_after(cx);
    match otp::copy_secret(&code, clear) {
        Ok(()) => {
            model().borrow_mut().copied = Some((account.id.clone(), Instant::now()));
            flash.show(true, match clear {
                Some(d) => tf("Code copied · clears in {n} s", &[("n", &d.as_secs())]),
                None => t("Code copied").to_string(),
            });
            // HOTP codes are single-use: advance the counter.
            if matches!(account.kind, OtpKind::Hotp { .. }) {
                send(AuthCommand::NextCounter(account.id.clone()), Some(flash.clone()), cx);
            }
        }
        Err(e) => flash.show(false, e),
    }
    views().notify(cx);
}

/// Adds every account found in a scanned image.
fn add_from_image(image: image::RgbaImage, flash: Flash, cx: &mut App) {
    let (w, h) = image.dimensions();
    let task = cx.background_executor().spawn(async move { otp::accounts_from_image(w, h, image.as_raw()) });
    cx.spawn(async move |cx| {
        match task.await {
            Ok(accounts) => {
                let n = accounts.len();
                cx.update(|cx| {
                    for a in accounts {
                        send(AuthCommand::Add(a), Some(flash.clone()), cx);
                    }
                    flash.show(true, tf("Added {n} accounts from the QR code", &[("n", &n)]));
                    model().borrow_mut().adding = false;
                    crate::state::shell(cx).update(cx, |s, cx| s.set_panel(Some(ID.into()), cx));
                    views().notify(cx);
                });
            }
            Err(e) => {
                flash.show(false, e);
                cx.update(|cx| {
                    crate::state::shell(cx).update(cx, |s, cx| s.set_panel(Some(ID.into()), cx));
                    views().notify(cx);
                });
            }
        }
    })
    .detach();
}

fn scan(flash: Flash, cx: &mut App) {
    crate::state::shell(cx).update(cx, |s, cx| s.set_panel(None, cx));
    cx.spawn(async move |cx| {
        cx.background_executor().timer(PANEL_CLEAR_DELAY).await;
        cx.update(|cx| super::screen_pick::pick_region(cx, move |image, cx| add_from_image(image, flash, cx)));
    })
    .detach();
}

// ── Views ────────────────────────────────────────────────────────────────

/// A tonal card: the shared surface designs over a flat palette fill. The
/// radius is already final (panel-concentric or row-concentric), so it is
/// not scaled again.
fn tonal_card(fill: Color, radius: f32, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(radius, Fill(fill, None), rim(palette), palette)
}

/// A glyph on its rounded seat.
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

/// The panel header: the one strong tone on its glyph seat, the title, the
/// supporting line and a trailing pill.
fn panel_header(subtitle: SharedString, trailing: AnyElement, palette: &MandaraPalette) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("shield", HEADER_SEAT, palette.primary_container, readable(palette.primary, palette)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(text::TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .whitespace_nowrap()
                        .truncate()
                        .text_color(palette.on_surface.hsla())
                        .child(t("Authenticator")),
                )
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(subtitle)),
        )
        .child(trailing)
}

fn status_view(status: &AuthStatus, flash: &Flash, palette: &MandaraPalette) -> Option<AnyElement> {
    let accent = readable(palette.primary, palette);
    let retry = |label: &'static str| {
        let flash = flash.clone();
        pill_button("auth-retry", Some("refresh"), label, accent, palette, move |_, cx| send(AuthCommand::Load, Some(flash.clone()), cx)).into_any_element()
    };
    let (icon_name, title, hint, action): (&'static str, &'static str, SharedString, Option<AnyElement>) = match status {
        AuthStatus::Idle | AuthStatus::Loading => ("lock-open", t("Opening your keyring…"), t("Your keyring may ask you to unlock it").into(), None),
        AuthStatus::Locked => ("lock", t("The keyring is locked"), t("Unlock it to see your codes").into(), Some(retry(t("Unlock")))),
        AuthStatus::Unavailable(e) => ("alert", t("No keyring service"), tf("Install gnome-keyring or KeePassXC (Secret Service) · {error}", &[("error", e)]).into(), Some(retry(t("Retry")))),
        AuthStatus::Error(e) => ("alert", t("Couldn't read the keyring"), e.clone().into(), Some(retry(t("Retry")))),
        AuthStatus::Ready => return None,
    };
    Some(
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(empty_state(icon_name, title, hint, EMPTY_H - STATUS_ACTION_H, palette))
            .when_some(action, |el, a| el.child(div().h(px(STATUS_ACTION_H)).flex().items_center().child(a)))
            .into_any_element(),
    )
}

/// What is left of a TOTP code's step.
#[derive(Clone, Copy)]
struct Remaining {
    /// Share of the period still left (`0..=1`).
    fraction: f32,
    seconds: u64,
    /// In the last seconds before the code rolls.
    urgent: bool,
}

/// The remaining time of `a`, or `None` for HOTP (which counts uses, not
/// time): the countdown is only ever drawn from real data.
fn remaining(a: &Account, now_ms: u64) -> Option<Remaining> {
    let OtpKind::Totp { period } = a.kind else { return None };
    let left = otp::seconds_left(now_ms, period.max(1));
    Some(Remaining { fraction: (left / period.max(1) as f64).clamp(0.0, 1.0) as f32, seconds: left.ceil() as u64, urgent: left <= URGENT_SECONDS })
}

/// The countdown ring of a row: the arc is the share of the step left, the
/// number the whole seconds; a HOTP account shows its counter instead.
fn countdown(account: &Account, now_ms: u64, palette: &MandaraPalette) -> AnyElement {
    match account.kind {
        OtpKind::Totp { period } => {
            let left = otp::seconds_left(now_ms, period);
            let frac = (left / period.max(1) as f64) as f32;
            let urgent = left <= URGENT_SECONDS;
            let tint = readable(if urgent { palette.urgent_coral } else { palette.primary }, palette);
            div()
                .relative()
                .size(px(RING_D))
                .flex_none()
                .child(ring(frac, RING_D, RING_STROKE_PX, tint, palette.on_surface.with_alpha(RING_TRACK_ALPHA)))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_features(tabular_nums())
                        .text_size(px(RING_TEXT_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tint.hsla())
                        // `left` is in (0, period]: the cast cannot truncate.
                        .child(seconds_text(left.ceil() as u64)),
                )
                .into_any_element()
        }
        OtpKind::Hotp { counter } => div()
            .size(px(RING_D))
            .flex_none()
            .rounded_full()
            .bg(palette.on_surface.with_alpha(ROW_HOVER_ALPHA).hsla())
            .flex()
            .items_center()
            .justify_center()
            .font_features(tabular_nums())
            .text_size(px(COUNTER_TEXT_PX))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette.on_surface_variant.hsla())
            .child(ltr_isolate(&format!("#{counter}")))
            .into_any_element(),
    }
}

/// Countdown seconds `0..=MAX` as shared labels, formatted once per thread.
fn seconds_text(secs: u64) -> SharedString {
    /// Labels kept; longer TOTP periods format on demand.
    const LABELS: u64 = 121;
    thread_local! {
        static TEXT: Vec<SharedString> = (0..LABELS).map(|s| SharedString::from(s.to_string())).collect();
    }
    if secs < LABELS {
        // `secs < LABELS`: the cast cannot truncate.
        TEXT.with(|t| t[secs as usize].clone())
    } else {
        secs.to_string().into()
    }
}

/// A chip with the clock and the seconds left; coral in the last seconds.
fn seconds_chip(secs: u64, urgent: bool, palette: &MandaraPalette) -> Div {
    let ink = readable(if urgent { palette.urgent_coral } else { palette.on_surface_variant }, palette);
    let fill = if urgent { palette.urgent_coral.with_alpha(COPIED_FILL_ALPHA) } else { palette.surface_container_high };
    div()
        .h(px(ACTION_H))
        .px(px(ACTION_PAD_X))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(ACTION_GAP))
        .bg(fill.hsla())
        .font_features(tabular_nums())
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink.hsla())
        .child(icon(if urgent { "hourglass" } else { "clock" }, COPY_GLYPH_PX, ink))
        .child(tf("{count} s", &[("count", &ltr_isolate(&secs.to_string()))]))
}

/// The HOTP counter as a pill (`#3`), where a TOTP account has its bar.
fn counter_chip(counter: u64, palette: &MandaraPalette) -> Div {
    div()
        .h(px(ACTION_H))
        .px(px(ACTION_PAD_X))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(ACTION_GAP))
        .bg(palette.surface_container_high.hsla())
        .font_features(tabular_nums())
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.on_surface_variant.hsla())
        .child(icon("key", COPY_GLYPH_PX, palette.on_surface_variant))
        .child(ltr_isolate(&format!("#{counter}")))
}

/// The delete control: a bin that only shows on the row's hover and asks
/// for a second click (coral, filled) before removing the account.
fn delete_control(id: String, armed: bool, flash: &Flash, palette: &MandaraPalette) -> Div {
    let coral = readable(palette.urgent_coral, palette);
    let flash = flash.clone();
    div()
        .w(px(DELETE_PX))
        .flex_none()
        .when(!armed, |el| el.invisible().group_hover("auth-row", |s| s.visible()))
        .child(icon_button(
            "auth-del",
            "trash",
            DELETE_PX,
            if armed { coral } else { palette.on_surface_variant },
            armed.then(|| coral.with_alpha(ARMED_FILL_ALPHA)),
            move |_, cx| {
                cx.stop_propagation();
                let m = model();
                let confirm = m.borrow().armed.as_ref().is_some_and(|(i, at)| *i == id && at.elapsed() < ARM_FOR);
                if confirm {
                    m.borrow_mut().armed = None;
                    send(AuthCommand::Remove(id.clone()), Some(flash.clone()), cx);
                    flash.show(true, t("Account removed from the keyring"));
                } else {
                    m.borrow_mut().armed = Some((id.clone(), Instant::now()));
                    flash.show(false, t("Click the bin again to remove this account"));
                }
                views().notify(cx);
            },
        ))
}

/// The copy control: a pill with the clipboard glyph (and its word when
/// `labeled`) that becomes an emerald check while the code is copied. It
/// copies the same code the row's click does, without also firing the row.
fn copy_control(index: usize, a: &Account, copied: bool, flash: &Flash, palette: &MandaraPalette, labeled: bool) -> AnyElement {
    let account = a.clone();
    let flash = flash.clone();
    let emerald = readable(palette.success_emerald, palette);
    let ink = if copied { emerald } else { palette.on_surface_variant };
    let bg = if copied { emerald.with_alpha(COPIED_FILL_ALPHA) } else { palette.surface_container_high };
    let hover = bg.mix(ink, alpha::HOVER_FILLED);
    div()
        .id(("auth-copy", index))
        .h(px(if labeled { ACTION_H } else { COPY_SEAT_PX }))
        .when(labeled, |el| el.px(px(ACTION_PAD_X)))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .gap(px(ACTION_GAP))
        .cursor_pointer()
        .bg(bg.hsla())
        .hover(move |s| s.bg(hover.hsla()))
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(ink.hsla())
        .child(icon(if copied { "check" } else { "copy" }, if labeled { ACTION_GLYPH_PX } else { COPY_GLYPH_PX }, ink))
        .when(labeled, |el| el.child(if copied { t("Copied") } else { t("Copy") }))
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            copy_code(&account, &flash, cx);
        })
        .into_any_element()
}

/// The hero: the first account's code, set very large, with its service,
/// account, countdown and copy action. It is the same row (same id, same
/// click to copy, same armed delete) drawn for one.
#[allow(clippy::too_many_arguments)]
fn hero_row(index: usize, a: &Account, code: SharedString, now: Duration, copied: bool, armed: bool, flash: &Flash, mono: SharedString, palette: &MandaraPalette, radius: f32) -> AnyElement {
    let tint = name_color(if a.issuer.is_empty() { &a.label } else { &a.issuer }, palette);
    let (title, sub) = if a.issuer.is_empty() { (a.label.clone(), String::new()) } else { (a.issuer.clone(), a.label.clone()) };
    let emerald = readable(palette.success_emerald, palette);
    let ink = if copied { emerald } else { palette.on_surface };
    let left = remaining(a, u64::try_from(now.as_millis()).unwrap_or(u64::MAX));
    let account = a.clone();
    let flash_copy = flash.clone();
    tonal_card(palette.surface_container_low, radius, palette)
        .id(("auth-row", index))
        .group("auth-row")
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(HERO_GAP))
        .cursor_pointer()
        .child(
            div()
                .h(px(HERO_TOP_H))
                .row()
                .items_center()
                .gap(px(ROW_GAP_X))
                .child(monogram(&a.initials(), tint, MONOGRAM_PX))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(text::BODY))
                                .line_height(px(HERO_TITLE_LINE_PX))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .text_color(palette.on_surface.hsla())
                                .child(title),
                        )
                        .when(!sub.is_empty(), |el| {
                            el.child(div().text_size(px(text::CAPTION)).line_height(px(ROW_SUB_LINE_PX)).text_color(palette.on_surface_variant.hsla()).truncate().child(sub))
                        }),
                )
                .child(delete_control(a.id.clone(), armed, flash, palette)),
        )
        .child(
            div()
                .row()
                .items_center()
                .gap(px(INNER_GAP))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_start()
                        .font_family(mono)
                        .font_features(tabular_nums())
                        .text_size(px(HERO_CODE_PX))
                        .line_height(px(HERO_CODE_LINE_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink.hsla())
                        .child(ltr_isolate(&code)),
                ),
        )
        .child(
            div()
                .h(px(HERO_FOOT_H))
                .row()
                .items_center()
                .gap(px(INNER_GAP))
                .child(match left {
                    Some(r) => {
                        let tint = readable(if r.urgent { palette.urgent_coral } else { palette.primary }, palette);
                        div().flex_1().min_w(px(0.0)).child(meter(r.fraction, HERO_BAR_H, tint, tint, palette)).into_any_element()
                    }
                    None => match a.kind {
                        OtpKind::Hotp { counter } => counter_chip(counter, palette).into_any_element(),
                        OtpKind::Totp { .. } => div().into_any_element(),
                    },
                })
                .when_some(left, |el, r| el.child(seconds_chip(r.seconds, r.urgent, palette)))
                .child(copy_control(index, a, copied, flash, palette, true)),
        )
        .on_click(move |_, _, cx| copy_code(&account, &flash_copy, cx))
        .into_any_element()
}

/// One account in the grouped list: monogram, service and account, grouped
/// tabular code, honest countdown and copy/delete controls.
#[allow(clippy::too_many_arguments)]
fn account_row(index: usize, a: &Account, code: SharedString, now: Duration, copied: bool, armed: bool, flash: &Flash, mono: SharedString, palette: &MandaraPalette, radius: f32) -> AnyElement {
    let tint = name_color(if a.issuer.is_empty() { &a.label } else { &a.issuer }, palette);
    let (title, sub) = if a.issuer.is_empty() { (a.label.clone(), String::new()) } else { (a.issuer.clone(), a.label.clone()) };
    let emerald = readable(palette.success_emerald, palette);
    let account = a.clone();
    let flash_copy = flash.clone();
    div()
        .id(("auth-row", index))
        .group("auth-row")
        .h(px(ROW_H))
        .px(px(ROW_PAD_X))
        .rounded(px(crate::style::concentric(radius, ROW_RADIUS_INSET)))
        .row()
        .items_center()
        .gap(px(ROW_GAP_X))
        .cursor_pointer()
        .hover(|s| s.bg(palette.on_surface.with_alpha(ROW_HOVER_ALPHA).hsla()))
        .child(monogram(&a.initials(), tint, MONOGRAM_PX))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(TITLE_GAP_PX))
                        .child(
                            div()
                                .text_size(px(text::BODY))
                                .line_height(px(ROW_TITLE_LINE_PX))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .text_color(palette.on_surface.hsla())
                                .child(title),
                        )
                        .when(copied, |el| el.child(icon("check", CHECK_ICON_PX, emerald))),
                )
                .when(!sub.is_empty(), |el| {
                    el.child(div().text_size(px(text::CAPTION)).line_height(px(ROW_SUB_LINE_PX)).text_color(palette.on_surface_variant.hsla()).truncate().child(sub))
                })
                .child(
                    div()
                        .font_family(mono)
                        .font_features(tabular_nums())
                        .text_size(px(ROW_CODE_PX))
                        .line_height(px(ROW_CODE_LINE_PX))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if copied { emerald.hsla() } else { palette.on_surface.hsla() })
                        .child(ltr_isolate(&code)),
                ),
        )
        .child(countdown(a, u64::try_from(now.as_millis()).unwrap_or(u64::MAX), palette))
        .child(copy_control(index, a, copied, flash, palette, false))
        .child(delete_control(a.id.clone(), armed, flash, palette))
        .on_click(move |_, _, cx| copy_code(&account, &flash_copy, cx))
        .into_any_element()
}

/// How a pill action reads: the one filled primary action, or a tonal one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pill {
    Filled,
    Tonal,
}

/// A pill action with a glyph and a word at the panel's own height (the
/// shared `pill_button` is a step smaller).
fn action_pill(id: impl Into<gpui::ElementId>, glyph: &'static str, label: SharedString, kind: Pill, palette: &MandaraPalette, on_click: impl Fn(&mut Window, &mut App) + 'static) -> Stateful<Div> {
    let (bg, ink) = match kind {
        Pill::Filled => (palette.primary, palette.on_primary),
        Pill::Tonal => (palette.surface_container_high, palette.on_surface),
    };
    let hover = bg.mix(ink, alpha::HOVER_FILLED);
    div()
        .id(id)
        .h(px(ACTION_H))
        .px(px(ACTION_PAD_X))
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .gap(px(ACTION_GAP))
        .cursor_pointer()
        .bg(bg.hsla())
        .hover(move |s| s.bg(hover.hsla()))
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.hsla())
        .child(icon(glyph, ACTION_GLYPH_PX, ink))
        .child(label)
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// The add-account card: a labelled field row and the two actions, the
/// filled Add link and the tonal QR scan.
fn add_card(uri: &Entity<TextField>, flash: &Flash, palette: &MandaraPalette, radius: f32) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let field = uri.clone();
    let flash_add = flash.clone();
    let flash_scan = flash.clone();
    tonal_card(palette.surface_container_low, radius, palette)
        .p(px(ADD_PAD))
        .flex()
        .flex_col()
        .gap(px(ADD_GAP))
        .child(
            div()
                .h(px(ADD_TITLE_H))
                .row()
                .items_center()
                .gap(px(INNER_GAP))
                .child(icon("plus", ADD_ICON_PX, accent))
                .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("Add an account")))
                .child(div().flex_1())
                .child(caption(t("Ctrl+V pastes"), palette)),
        )
        .child(div().h(px(CONTROL_H)).child(uri.clone()))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(ADD_BUTTONS_GAP))
                .child(
                    action_pill("auth-add", "check", t("Add link").into(), Pill::Filled, palette, move |_, cx| {
                        let text = field.read(cx).value.clone();
                        match otp::parse_uri(&text) {
                            Ok(account) => {
                                let title = account.title();
                                send(AuthCommand::Add(account), Some(flash_add.clone()), cx);
                                field.update(cx, |f, _| f.set(""));
                                model().borrow_mut().adding = false;
                                flash_add.show(true, tf("Added {account}", &[("account", &title)]));
                            }
                            Err(e) => flash_add.show(false, e),
                        }
                        views().notify(cx);
                    })
                    .flex_1(),
                )
                .child(action_pill("auth-scan", "crop", t("Scan QR from screen").into(), Pill::Tonal, palette, move |_, cx| scan(flash_scan.clone(), cx))),
        )
        .into_any_element()
}

/// The grouped list card: one tonal surface, a scrollable stack of rows and
/// no dividers. The scroll area is at most `visible` rows tall (the hero
/// holds one of the panel's row slots), so the card matches the height the
/// panel reserved for it.
fn list_card(rows: Vec<AnyElement>, visible: usize, palette: &MandaraPalette, radius: f32) -> AnyElement {
    let n = rows.len().min(visible.max(1));
    tonal_card(palette.surface_container_low, radius, palette)
        .p(px(LIST_PAD_PX))
        .child(div().id("auth-list").h(px(rows_inner_h(n))).overflow_y_scroll().flex().flex_col().gap(px(ROW_GAP)).children(rows))
        .into_any_element()
}

/// Height of a list card's rows for `n` accounts.
fn rows_inner_h(n: usize) -> f32 {
    n as f32 * (ROW_H + ROW_GAP)
}

/// Height of a grouped list card holding `n` rows.
fn list_h(n: usize) -> f32 {
    LIST_PAD_PX * 2.0 + rows_inner_h(n)
}

/// Height of the body for `rows` accounts: the hero, then the grouped list
/// of the rest (only as many as fit before it scrolls).
fn body_h(rows: usize, visible: usize) -> f32 {
    let shown = rows.min(visible.max(1));
    if shown > 1 { HERO_H + BLOCK_GAP + list_h(shown - 1) } else { HERO_H }
}

fn panel_height(rows: usize, visible: usize, adding: bool, search: bool, status: bool) -> f32 {
    let head = PAD * 2.0 + HEADER_H;
    let add = if adding { GAP + ADD_H } else { 0.0 };
    let search_h = if search { GAP + CONTROL_H } else { 0.0 };
    let body = if status || rows == 0 { EMPTY_H } else { body_h(rows, visible) };
    head + add + search_h + GAP + body + GAP + FOOTER_H
}

struct View {
    p: PanelCx,
    size_cell: Rc<Cell<gpui::Size<Pixels>>>,
    flash: Flash,
    /// Footer hint keyed by the clipboard clear timeout.
    footer: RefCell<Cached<Option<u64>>>,
}

/// Creates the panel's text fields on first render; returns `(search, uri)`.
fn fields(m: &Rc<RefCell<Model>>, cx: &mut App) -> (Entity<TextField>, Entity<TextField>) {
    let mut mm = m.borrow_mut();
    let search = mm
        .search
        .get_or_insert_with(|| cx.new(|cx| TextField::new(String::new(), t("Search accounts…"), true, Rc::new(|_, _, cx| views().notify(cx)), cx)))
        .clone();
    let uri = mm.uri.get_or_insert_with(|| cx.new(|cx| TextField::new(String::new(), t("otpauth://totp/…"), true, Rc::new(|_, _, cx| views().notify(cx)), cx))).clone();
    (search, uri)
}

impl View {
    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        views().track(window);
        let on_screen = self.p.progress() > 0.0;
        let m = model();
        if on_screen {
            service(cx);
            if m.borrow().state.status == AuthStatus::Idle && !m.borrow().busy {
                m.borrow_mut().busy = true;
                let rx = service(cx).request(AuthCommand::Load);
                cx.spawn(async move |cx| {
                    let _ = rx.recv().await;
                    model().borrow_mut().busy = false;
                    views().notify_async(cx);
                })
                .detach();
            }
            // Repaint the countdown rings on tick boundaries, only while open.
            let tick_ms = TICK.as_millis();
            let into_tick = Duration::from_millis(u64::try_from(unix_now().as_millis() % tick_ms).unwrap_or(0));
            redraw_in(TICK.saturating_sub(into_tick) + TICK_MARGIN, window, cx);
        }
        let (search, uri) = fields(&m, cx);
        {
            let mut mm = m.borrow_mut();
            if mm.copied.as_ref().is_some_and(|(_, at)| at.elapsed() >= COPIED_FOR) {
                mm.copied = None;
            }
            if mm.armed.as_ref().is_some_and(|(_, at)| at.elapsed() >= ARM_FOR) {
                mm.armed = None;
            }
        }
        let mut mm = m.borrow_mut();
        let query = search.read(cx).value.clone();
        let Model { state, codes, adding, copied, armed, .. } = &mut *mm;
        let adding = *adding;
        let ready = state.status == AuthStatus::Ready;
        // `(index in the full list, account)`: indices give rows stable ids.
        let accounts: Vec<(usize, &Account)> = state.accounts.iter().enumerate().filter(|(_, a)| a.matches(&query)).collect();
        let show_search = ready && state.accounts.len() >= SEARCH_FROM;
        let visible = visible_rows(cx);
        let h = panel_height(accounts.len(), visible, adding, show_search, !ready);
        if (f32::from(self.size_cell.get().height) - h).abs() > RESIZE_EPSILON_PX {
            self.size_cell.set(size(px(PANEL_W), px(h)));
        }
        let radius = PanelShape::of(cx).inner(PAD);
        let f = fonts(cx);
        let accent = readable(palette.primary, palette);
        let subtitle: SharedString = if state.demo {
            t("Demo data — not your accounts").into()
        } else if ready {
            tf("{n} accounts · {backend}", &[("n", &state.accounts.len()), ("backend", &state.backend)]).into()
        } else {
            t("Secret Service keyring").into()
        };
        let trailing: AnyElement = if state.demo {
            chip("alert", t("Demo"), readable(palette.warning_amber, palette), palette).into_any_element()
        } else {
            pill_button("auth-toggle-add", Some(if adding { "close" } else { "plus" }), if adding { t("Close") } else { t("Add") }, accent, palette, move |_, cx| {
                let m = model();
                let open = !m.borrow().adding;
                m.borrow_mut().adding = open;
                views().notify(cx);
            })
            .into_any_element()
        };
        let head = panel_header(subtitle, trailing, palette);
        let p = &self.p;
        let mut col = div().relative().size_full().p(px(PAD)).flex().flex_col().child(reveal(p, 0, head));
        if adding && !state.demo {
            col = col.child(div().h(px(GAP))).child(reveal(p, 1, add_card(&uri, &self.flash, palette, radius)));
        }
        if show_search {
            col = col.child(div().h(px(GAP))).child(reveal(p, 2, div().flex().child(search_box("auth-search-clear", &search, &query, palette, cx))));
        }
        let body: AnyElement = if let Some(s) = status_view(&state.status, &self.flash, palette) {
            s
        } else if state.accounts.is_empty() {
            empty_state("shield", t("No accounts yet"), t("Add one from an otpauth:// link or a QR code"), EMPTY_H, palette).into_any_element()
        } else if accounts.is_empty() {
            empty_state("search", tf("Nothing matches \u{201c}{query}\u{201d}", &[("query", &query.trim())]), t("Search by service or account name"), EMPTY_H, palette).into_any_element()
        } else {
            let now = unix_now();
            let copied = copied.as_ref().map(|(id, _)| id.as_str());
            let armed = armed.as_ref().map(|(id, _)| id.as_str());
            let mut list = accounts.iter();
            let hero = list.next().map(|(i, a)| {
                let code = cached_code(codes, a, now.as_secs());
                hero_row(*i, a, code, now, copied == Some(a.id.as_str()), armed == Some(a.id.as_str()), &self.flash, f.mono.clone(), palette, radius)
            });
            let rows: Vec<AnyElement> = list
                .map(|(i, a)| {
                    let code = cached_code(codes, a, now.as_secs());
                    account_row(*i, a, code, now, copied == Some(a.id.as_str()), armed == Some(a.id.as_str()), &self.flash, f.mono.clone(), palette, radius)
                })
                .collect();
            let mut stack = div().flex().flex_col().gap(px(BLOCK_GAP));
            if let Some(hero) = hero {
                stack = stack.child(hero);
            }
            if !rows.is_empty() {
                stack = stack.child(list_card(rows, visible.saturating_sub(1), palette, radius));
            }
            stack.into_any_element()
        };
        let clear = clear_after(cx);
        let footer = caption(
            self.footer.borrow_mut().get(clear.map(|d| d.as_secs()), |secs| match secs {
                Some(n) => tf("Click a code to copy it · the clipboard clears after {n} s", &[("n", n)]),
                None => t("Click a code to copy it").to_string(),
            }),
            palette,
        );
        drop(mm);
        col.child(div().h(px(GAP)))
            .child(reveal(p, 3, body))
            .child(div().h(px(GAP)))
            .child(reveal(p, 4, div().h(px(FOOTER_H)).flex().items_center().justify_center().child(footer)))
            .when_some(self.flash.current(window, cx), |el, (ok, msg)| el.child(toast(ok, msg, PAD, palette)))
            .into_any_element()
    }
}

/// A command whose reply comes from the actor.
fn request(command: AuthCommand, cx: &mut App) -> Output {
    Output::Pending(service(cx).request(command))
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Authenticator"), tk("Two-factor codes (TOTP / HOTP) stored in your keyring"), Some(Zone::Right)).opt_in(), |window, cx, panel_cx| {
        let bar = fn_view(None, |palette, _, _| icon("shield", crate::style::bar_icon(BAR_ICON_PX), palette.on_surface).into_any_element(), window, cx);
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(panel_height(0, DEFAULT_VISIBLE_ROWS as usize, false, false, true)))));
        let view = View { p: panel_cx.clone(), size_cell: size_cell.clone(), flash: Flash::default(), footer: RefCell::default() };
        let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
        PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view: panel, size: size_cell }), ..PluginInstance::empty() }
    });
    r.command(
        ID,
        CommandSpec::new_output("authenticator list", tk("Accounts in the keyring (issuer, label, type — never secrets); may prompt to unlock"), |_, cx| Ok(request(AuthCommand::Load, cx))),
    );
    r.command(
        ID,
        CommandSpec::new_output("authenticator code", tk("Current codes of accounts matching a query"), |a, cx| Ok(request(AuthCommand::Codes(a.rest(0)), cx)))
            .arg(ArgSpec::required("query", ArgKind::String, tk("issuer or account name")))
            .example("authenticator code github"),
    );
    r.command(
        ID,
        CommandSpec::new_output("authenticator copy", tk("Copy the first matching account's code (cleared from the clipboard after the timeout)"), |a, cx| {
            let rx = service(cx).request(AuthCommand::Codes(a.rest(0)));
            let clear = clear_after(cx);
            let (tx, out) = async_channel::bounded(1);
            cx.background_executor()
                .spawn(async move {
                    let result = match rx.recv().await {
                        Ok(Ok(body)) => serde_json::from_str::<serde_json::Value>(&body).map_err(|e| e.to_string()).and_then(|v| {
                            let first = v.get(0).cloned().unwrap_or_default();
                            let code = first["code"].as_str().unwrap_or_default().to_string();
                            otp::copy_secret(&code, clear).map(|_| json!({ "issuer": first["issuer"], "label": first["label"], "copied": true, "clears_after_s": clear.map(|d| d.as_secs()) }).to_string())
                        }),
                        Ok(Err(e)) => Err(e),
                        Err(_) => Err(t("The service did not reply").into()),
                    };
                    let _ = tx.send(result).await;
                })
                .detach();
            Ok(Output::Pending(out))
        })
        .arg(ArgSpec::required("query", ArgKind::String, tk("issuer or account name")))
        .example("authenticator copy github"),
    );
    r.command(
        ID,
        CommandSpec::new_output("authenticator add", tk("Add an account from an otpauth:// link (stored in the keyring)"), |a, cx| {
            let account = otp::parse_uri(&a.rest(0))?;
            Ok(request(AuthCommand::Add(account), cx))
        })
        .arg(ArgSpec::required("uri", ArgKind::String, tk("otpauth://totp/Issuer:name?secret=…")))
        .example("authenticator add otpauth://totp/Example:me?secret=JBSWY3DPEHPK3PXP&issuer=Example"),
    );
    r.command(
        ID,
        CommandSpec::new_output("authenticator remove", tk("Remove an account (by id from `authenticator list`) from the keyring"), |a, cx| Ok(request(AuthCommand::Remove(a.str(0)?.to_string()), cx)))
            .arg(ArgSpec::required("id", ArgKind::String, tk("account id")))
            .example("authenticator remove 3f2a9c0d1b2e4f56"),
    );
    r.command(
        ID,
        CommandSpec::new("authenticator scan", tk("Select a screen region with a QR code and add the account it holds"), |_, cx| {
            let flash = Flash::default();
            scan(flash, cx);
            Ok(json!("opened"))
        }),
    );
    r.command(
        ID,
        CommandSpec::new_output("authenticator demo", tk("Show clearly-labelled demo accounts instead of the keyring (on/off)"), |a, cx| {
            let on = match a.get(0) {
                Some(_) => a.bool(0)?,
                None => !model().borrow().state.demo,
            };
            Ok(request(AuthCommand::Demo(on), cx))
        })
        .arg(ArgSpec::optional("on", ArgKind::Bool, tk("on or off (default: toggle)")))
        .example("authenticator demo on"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_height_scrolls_after_visible_rows() {
        let a = panel_height(6, 6, false, true, false);
        assert_eq!(panel_height(6 + 5, 6, false, true, false), a);
        assert!(panel_height(2, 6, true, false, false) > panel_height(2, 6, false, false, false));
        assert_eq!(panel_height(0, 6, false, false, true), panel_height(0, 6, false, false, false));
    }

    #[test]
    fn countdown_labels_are_shared() {
        assert_eq!(seconds_text(7).as_ref(), "7");
        assert_eq!(seconds_text(500).as_ref(), "500");
    }
}
