//! A paired-device companion using the desktop's KDE Connect daemon.
//! Clipboard text leaves this computer only after an explicit Send click.
//!
//! The panel is a Material 3 Expressive hub: the connected phone is the hero
//! (its state as icon and word, its battery as a large tabular figure over a
//! real meter), capabilities are seated rows, and the other devices are quiet
//! grouped cards. Pairing, offline, unknown-battery, no-device and error
//! states each get a designed face.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder as _, px, size,
};
use mandara_config::ShellConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{
    ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone,
};
use mandara_services::phone_connect::{Action, Backend as _, Battery, Device, KdeConnect};
use mandara_theme::{Color, MandaraPalette};

use super::{integration, model_view as fn_view};
use super::panel_fx::{EXPIRY_MARGIN, PILL_H_PX, chip, empty_state, meter, percent_text, pill_button, readable, redraw_in, rim};
use crate::bidi::{Bidi as _, ltr_isolate, paragraph};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{alpha, text, tokens};

pub const ID: &str = "phone-connect";

mod devices;
use devices::visible_devices;

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, grouped rows
// without dividers, one strong tone (the header's glyph seat) and one hero
// card for the connected phone.

const PANEL_W: f32 = 440.0;
const PANEL_H: f32 = 500.0;
const BAR_ICON_PX: f32 = 16.0;
/// The ping action uses the bundled quick-action glyph.
const PING_ICON: &str = "bolt";

/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Outer cards: the M3E large radius.
const CARD_RADIUS: f32 = 20.0;
/// A block nested inside a card (a pairing prompt, a capability group).
const INNER_RADIUS: f32 = tokens::MD + 2.0;
const NESTED_PAD: f32 = tokens::MD;
/// The hero device: its padding, seat, the battery figure, the meter height
/// and the gap between the card's parts.
const HERO_PAD: f32 = tokens::LG;
const HERO_SEAT: f32 = 48.0;
const HERO_NUM_PX: f32 = 34.0;
const HERO_METER_H: f32 = 8.0;
const HERO_GAP: f32 = tokens::MD;
/// A secondary device card: its padding, seat, the header gap and the
/// gap between the rows of a capability group.
const ROW_PAD: f32 = tokens::MD;
const ROW_SEAT: f32 = 36.0;
const ROW_GAP: f32 = tokens::SM + tokens::XS;
const GROUP_GAP: f32 = 2.0;
/// A capability row: its height and glyph seat.
const CAP_H: f32 = 44.0;
const CAP_SEAT: f32 = 32.0;
/// The header: its height, glyph seat and the gap to the titles.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::MD;
const TITLE_GAP: f32 = 2.0;
/// A glyph seat's corner radius and its glyph's share of its side.
const SEAT_RADIUS: f32 = tokens::MD;
const SEAT_GLYPH_SHARE: f32 = 0.5;
/// Small state glyphs beside a word.
const STATE_ICON_PX: f32 = 12.0;
/// The empty state's height and the width its hint wraps in.
const EMPTY_H: f32 = 280.0;
const EMPTY_W: f32 = 320.0;
/// The wash behind an alert seat and the leading of a wrapped note.
const WARNING_SEAT_ALPHA: f32 = 0.16;
const NOTE_LEADING: f32 = 1.4;
/// The filled action's own metrics (the tonal pill's are private to
/// panel_fx): horizontal padding, glyph and label size.
const FILLED_PAD_X: f32 = 14.0;
const FILLED_ICON_PX: f32 = 14.0;
const FILLED_TEXT_PX: f32 = text::LABEL + 1.0;
/// Percent is a fraction of a whole.
const PERCENT: f32 = 100.0;

pub const DEFAULT_REFRESH_SECS: i64 = 15;
pub const MIN_REFRESH_SECS: i64 = 5;
pub const MAX_REFRESH_SECS: i64 = 300;

type PhoneData = Rc<RefCell<integration::Data<(), Vec<Device>>>>;
type PhoneAction = Rc<RefCell<integration::Action<()>>>;
thread_local! {
    static DATA: RefCell<Option<PhoneData>> = const { RefCell::new(None) };
    static ACTIONS: PhoneAction = Rc::default();
}
fn data() -> PhoneData { DATA.with(|slot| slot.borrow_mut().get_or_insert_with(Rc::default).clone()) }

/// Discard a disabled device snapshot without constructing a new cache.
pub(super) fn stop() {
    if let Some(data) = DATA.with(|slot| slot.borrow_mut().take()) { data.borrow_mut().clear(); }
}

fn refresh_interval(cfg: &ShellConfig) -> Duration {
    Duration::from_secs(cfg.plugins.setting(ID, "refresh_seconds", DEFAULT_REFRESH_SECS).clamp(MIN_REFRESH_SECS, MAX_REFRESH_SECS) as u64)
}

/// Read native daemon state on demand; the panel owns the refresh cadence.
fn refresh(force: bool, cfg: &ShellConfig, cx: &mut App) {
    if !super::lifecycle::is_on(ID, cx) { return; }
    integration::load(&data(), (), force, refresh_interval(cfg), |_| KdeConnect.devices(), cx);
}

/// Coalesce explicit device actions and refresh device state on completion.
fn act(id: String, action: Action, cx: &mut App) -> async_channel::Receiver<Result<String, String>> {
    let actions = ACTIONS.with(Rc::clone);
    let views = data().borrow().views.clone();
    integration::act(&actions, (), views, move || KdeConnect.act(&id, action).map(|()| serde_json::json!({"ok":true})), |cx| {
        let cfg = crate::state::config(cx).read(cx).snapshot();
        if super::lifecycle::is_on(ID, cx) {
            data().borrow_mut().invalidate();
            refresh(true, &cfg, cx);
        }
    }, cx)
}

/// Map command names to explicit actions; unknown or destructive actions are refused.
fn command_action(value: &str) -> Option<Action> {
    Some(match value { "ring" => Action::Ring, "ping" => Action::Ping, "pair" => Action::Pair, "accept" => Action::AcceptPair, "reject" => Action::RejectPair, "unpair" => Action::Unpair, _ => return None })
}

// ── Shared pieces ────────────────────────────────────────────────────────

/// A glyph on its tonal seat.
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

/// A tonal card: the shared card designs over a flat palette fill.
fn tonal_card(fill: Color, p: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(p), p)
}

/// The panel's header: a glyph seat in the one strong tone, the title and
/// supporting line, with the settings action at the end.
fn panel_header(p: &MandaraPalette, trailing: Option<AnyElement>) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("phone", HEADER_SEAT, p.primary_container, p.primary))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(TITLE_GAP))
                .text_start()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(p.on_surface.hsla()).child(t("Phone Connect")))
                .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).truncate().child(t("Your devices, within reach"))),
        )
        .when_some(trailing, |el, trailing| el.child(trailing))
}

/// The glyph for a device: a monitor for a desktop peer, a phone otherwise.
fn device_glyph(device: &Device) -> &'static str {
    if device.kind == "desktop" { "monitor" } else { "phone" }
}

/// A device's connection state as glyph, word and ink: never colour alone.
fn state_look(device: &Device, p: &MandaraPalette) -> (&'static str, SharedString, Color) {
    if device.connected() {
        ("check", t("Connected").into(), readable(p.success_emerald, p))
    } else if device.paired {
        ("wifi-off", t("Paired · offline").into(), p.on_surface_variant)
    } else {
        ("plus", t("Available to pair").into(), readable(p.primary, p))
    }
}

/// A battery percentage's ink: coral at or below the device's configured low
/// threshold, emerald while charging, primary otherwise.
fn battery_ink(percent: u8, charging: bool, low: u8, p: &MandaraPalette) -> Color {
    if charging {
        readable(p.success_emerald, p)
    } else if percent <= low {
        readable(p.urgent_coral, p)
    } else {
        readable(p.primary, p)
    }
}

/// The hero's battery: the charge set large in tabular numerals over a real
/// meter, with a charging or low chip; an unknown charge is a quiet line.
fn battery_block(battery: Option<&Battery>, low: u8, p: &MandaraPalette) -> AnyElement {
    let Some(battery) = battery else {
        return div()
            .row()
            .items_center()
            .gap(px(tokens::SM))
            .child(icon("battery", STATE_ICON_PX + tokens::XS, p.on_surface_variant))
            .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).child(t("Battery")))
            .child(div().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(t("Unknown")))
            .into_any_element();
    };
    let level = f32::from(battery.percent) / PERCENT;
    let ink = battery_ink(battery.percent, battery.charging, low, p);
    let status = if battery.charging {
        Some(chip("bolt", t("Charging"), ink, p))
    } else if battery.percent <= low {
        Some(chip("alert", t("Battery low"), ink, p))
    } else {
        None
    };
    div()
        .flex()
        .flex_col()
        .gap(px(tokens::SM))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(tokens::XS))
                .child(
                    div()
                        .flex_none()
                        .font_features(tabular_nums())
                        .text_size(px(HERO_NUM_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(gpui::relative(1.0))
                        .text_color(ink.hsla())
                        .child(ltr_isolate(&percent_text(level))),
                )
                .child(div().flex_1())
                .when_some(status, |el, status| el.child(status)),
        )
        .child(meter(level, HERO_METER_H, ink, ink, p))
        .into_any_element()
}

/// A whole-row action: seated glyph, name, and the row itself is the button.
/// Its id and click path are the ones the old pill had.
fn capability_row(id: SharedString, glyph: &'static str, label: &'static str, p: &MandaraPalette, on_click: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    let hover = p.on_surface.with_alpha(alpha::HOVER);
    div()
        .id(id)
        .h(px(CAP_H))
        .px(px(tokens::SM))
        .rounded(px(crate::style::radius(tokens::MD)))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .cursor_pointer()
        .hover(move |style| style.bg(hover.hsla()))
        .child(seat(glyph, CAP_SEAT, p.surface_container_high, readable(p.primary, p)))
        .child(div().flex_1().min_w_0().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface.hsla()).truncate().child(label))
        .on_click(move |_, window, cx| on_click(window, cx))
        .focusable()
        .tab_index(0)
        .into_any_element()
}

/// A capability row that runs `action` for `device`.
fn capability(device: &Device, action: Action, label: &'static str, glyph: &'static str, p: &MandaraPalette) -> AnyElement {
    let id = device.id.clone();
    capability_row(SharedString::from(format!("phone-{}-{glyph}", device.id)), glyph, label, p, move |_, cx| {
        drop(act(id.clone(), action.clone(), cx));
    })
}

/// The one filled action of a card: primary fill, on-primary ink, and the
/// same id and click path as the tonal pills around it.
fn filled_pill(id: SharedString, glyph: &'static str, label: &'static str, p: &MandaraPalette, on_click: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    let fill = p.primary;
    let ink = p.on_primary;
    let hover = fill.mix(ink, alpha::HOVER_FILLED);
    div()
        .id(id)
        .h(px(PILL_H_PX))
        .px(px(FILLED_PAD_X))
        .flex_none()
        .rounded_full()
        .bg(fill.hsla())
        .hover(move |style| style.bg(hover.hsla()))
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .cursor_pointer()
        .text_size(px(FILLED_TEXT_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.hsla())
        .child(icon(glyph, FILLED_ICON_PX, ink))
        .child(label)
        .on_click(move |_, window, cx| on_click(window, cx))
        .focusable()
        .tab_index(0)
        .into_any_element()
}

/// A pill action for a device: the pairing answer is filled, the rest tonal.
fn action_button(device: &Device, action: Action, label: &'static str, glyph: &'static str, p: &MandaraPalette, filled: bool) -> AnyElement {
    let id = device.id.clone();
    let on_click = move |_: &mut Window, cx: &mut App| { drop(act(id.clone(), action.clone(), cx)); };
    let element_id = SharedString::from(format!("phone-{}-{glyph}", device.id));
    if filled {
        filled_pill(element_id, glyph, label, p, on_click)
    } else {
        pill_button(element_id, Some(glyph), label, readable(p.primary, p), p, on_click).focusable().tab_index(0).into_any_element()
    }
}

/// A pairing request: who is asking, the one thing to check, and the one
/// filled answer beside a tonal reject.
fn pairing_block(device: &Device, pending: bool, p: &MandaraPalette) -> AnyElement {
    let card = tonal_card(p.surface_container_low, p)
        .p(px(HERO_PAD))
        .flex()
        .flex_col()
        .gap(px(HERO_GAP))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(HERO_GAP))
                .child(seat("key", HERO_SEAT, p.primary_container, p.primary))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(TITLE_GAP))
                        .text_start()
                        .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).truncate().text_color(p.on_surface.hsla()).child(device.name.clone()))
                        .child(
                            div()
                                .row()
                                .items_center()
                                .gap(px(tokens::XS))
                                .text_size(px(text::BODY_S))
                                .text_color(p.on_surface_variant.hsla())
                                .child(icon("plus", STATE_ICON_PX, readable(p.primary, p)))
                                .child(t("Available to pair")),
                        ),
                ),
        );
    if pending {
        return card.child(chip("refresh", t("Working…"), p.on_surface_variant, p)).into_any_element();
    }
    card.child(
        div()
            .rounded(px(crate::style::radius(INNER_RADIUS)))
            .bg(p.surface_container_high.hsla())
            .p(px(NESTED_PAD))
            .row()
            .items_start()
            .gap(px(tokens::SM))
            .child(icon("info", STATE_ICON_PX + tokens::XS, p.on_surface_variant))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(text::BODY_S))
                    .line_height(gpui::relative(NOTE_LEADING))
                    .text_color(p.on_surface.hsla())
                    .child(paragraph(t("This device is asking to pair. Check the name on your phone before accepting."))),
            ),
    )
    .child(
        div()
            .row()
            .flex_wrap()
            .gap(px(tokens::SM))
            .child(action_button(device, Action::AcceptPair, t("Accept"), "check", p, true))
            .child(action_button(device, Action::RejectPair, t("Reject"), "close", p, false)),
    )
    .into_any_element()
}

/// One device: the hero (large name, state and battery meter) or a compact
/// card, with every action it supports and the ids they always had.
fn device_block(device: &Device, pending: bool, confirm: &Rc<RefCell<Option<String>>>, low: u8, hero: bool, p: &MandaraPalette) -> AnyElement {
    if device.incoming_pair && !device.paired {
        return pairing_block(device, pending, p);
    }
    let (glyph, state, state_ink) = state_look(device, p);
    let (pad, gap) = if hero { (HERO_PAD, HERO_GAP) } else { (ROW_PAD, tokens::SM) };
    let seat_side = if hero { HERO_SEAT } else { ROW_SEAT };
    let name_size = if hero { text::TITLE } else { text::BODY };
    let mut card = tonal_card(p.surface_container_low, p).p(px(pad)).flex().flex_col().gap(px(gap)).child(
        div()
            .row()
            .items_center()
            .gap(px(if hero { HERO_GAP } else { ROW_GAP }))
            .child(seat(
                device_glyph(device),
                seat_side,
                if device.connected() { p.primary_container } else { p.surface_container_high },
                if device.connected() { p.primary } else { p.on_surface_variant },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(TITLE_GAP))
                    .text_start()
                    .child(div().text_size(px(name_size)).font_weight(FontWeight::SEMIBOLD).truncate().text_color(p.on_surface.hsla()).child(device.name.clone()))
                    .child(
                        div()
                            .row()
                            .items_center()
                            .gap(px(tokens::XS))
                            .text_size(px(text::BODY_S))
                            .text_color(p.on_surface_variant.hsla())
                            .child(icon(glyph, STATE_ICON_PX, state_ink))
                            .child(div().truncate().child(state)),
                    ),
            )
            .when(!hero, |el| {
                el.when_some(device.battery.as_ref(), |el, battery| {
                    let ink = battery_ink(battery.percent, battery.charging, low, p);
                    let glyph = if battery.charging { "bolt" } else if battery.percent <= low { "alert" } else { "battery" };
                    el.child(chip(glyph, percent_text(f32::from(battery.percent) / PERCENT), ink, p))
                })
            }),
    );
    if hero {
        card = card.child(battery_block(device.battery.as_ref(), low, p));
    }
    if pending {
        return card.child(chip("refresh", t("Working…"), p.on_surface_variant, p)).into_any_element();
    }
    if device.reachable && !device.paired {
        card = card.child(div().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(device.id.clone()));
        let pairing = action_button(device, Action::Pair, t("Pair"), "plus", p, hero);
        card = card.child(div().row().flex_wrap().gap(px(tokens::SM)).child(pairing));
    }
    let mut capabilities = Vec::new();
    if device.supports("kdeconnect_findmyphone") {
        capabilities.push(capability(device, Action::Ring, t("Ring"), "bell", p));
    }
    if device.supports("kdeconnect_ping") {
        capabilities.push(capability(device, Action::Ping, t("Ping"), PING_ICON, p));
    }
    if device.supports("kdeconnect_share") {
        let id = device.id.clone();
        capabilities.push(capability_row(SharedString::from(format!("phone-clipboard-{id}")), "clipboard", t("Send clipboard text"), p, move |_, cx| {
            let text = cx.read_from_clipboard().and_then(|clipboard| clipboard.text()).unwrap_or_default();
            drop(act(id.clone(), Action::ShareText(text), cx));
        }));
    }
    if !capabilities.is_empty() {
        card = card.child(
            div()
                .rounded(px(crate::style::radius(INNER_RADIUS)))
                .bg(p.surface_container.hsla())
                .p(px(tokens::XS))
                .flex()
                .flex_col()
                .gap(px(GROUP_GAP))
                .children(capabilities),
        );
    }
    let mut actions = div().row().flex_wrap().gap(px(tokens::SM));
    if device.paired {
        let id = device.id.clone();
        if confirm.borrow().as_ref() == Some(&id) {
            card = card.child(div().text_size(px(text::BODY_S)).text_color(p.on_surface.hsla()).child(t("Forget this paired device?")));
            actions = actions.child(action_button(device, Action::Unpair, t("Forget device"), "close", p, false));
            let confirm = confirm.clone();
            actions = actions.child(
                pill_button(SharedString::from(format!("phone-cancel-{id}")), None, t("Cancel"), p.on_surface_variant, p, move |window, cx| {
                    *confirm.borrow_mut() = None;
                    cx.notify(window.current_view());
                })
                .focusable()
                .tab_index(0),
            );
        } else {
            let confirm = confirm.clone();
            actions = actions.child(
                pill_button(SharedString::from(format!("phone-forget-{id}")), None, t("Forget…"), p.on_surface_variant, p, move |window, cx| {
                    *confirm.borrow_mut() = Some(id.clone());
                    cx.notify(window.current_view());
                })
                .focusable()
                .tab_index(0),
            );
        }
    }
    card.child(actions).into_any_element()
}

/// The error state: an alert seat and the reason in full, wrapped.
fn error_card(error: &str, p: &MandaraPalette) -> AnyElement {
    tonal_card(p.surface_container_low, p)
        .p(px(tokens::MD))
        .row()
        .items_start()
        .gap(px(ROW_GAP))
        .child(seat("alert", ROW_SEAT, p.warning_amber.with_alpha(WARNING_SEAT_ALPHA), readable(p.warning_amber, p)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(text::BODY_S))
                .line_height(gpui::relative(NOTE_LEADING))
                .text_color(p.on_surface.hsla())
                .child(paragraph(error.to_owned())),
        )
        .into_any_element()
}

/// The footer: how many devices are connected (icon and word) and the
/// refresh action.
fn footer(connected: usize, p: &MandaraPalette) -> Div {
    div()
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .when(connected > 0, |el| {
            el.child(chip("check", tf("{count} connected", &[("count", &connected)]), readable(p.success_emerald, p), p))
        })
        .child(div().flex_1())
        .child(
            pill_button("phone-refresh", Some("refresh"), t("Refresh"), readable(p.primary, p), p, |_, cx| {
                let cfg = crate::state::config(cx).read(cx).snapshot();
                refresh(true, &cfg, cx);
            })
            .focusable()
            .tab_index(0),
        )
}

/// Load daemon state on demand and refresh only while the panel is visible.
fn panel(context: &PanelCx, confirm: &Rc<RefCell<Option<String>>>, p: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    let cfg = crate::state::config(cx).read(cx).snapshot();
    let data = data();
    data.borrow().views.track(window);
    if context.progress() > 0.0 {
        refresh(false, &cfg, cx);
        redraw_in(refresh_interval(&cfg) + EXPIRY_MARGIN, window, cx);
    }
    let model = data.borrow();
    let actions = ACTIONS.with(Rc::clone);
    let actions = actions.borrow();
    let accent = readable(p.primary, p);
    let settings = pill_button("phone-settings", Some("sliders"), t("Settings"), accent, p, |_, cx| {
        crate::state::open_studio_at(Some("plugins/phone-connect/settings".into()), cx)
    })
    .focusable()
    .tab_index(0)
    .into_any_element();
    let mut column = div().size_full().p(px(PAD)).flex().flex_col().gap(px(GAP)).child(panel_header(p, Some(settings)));
    let error = model.error.clone().or_else(|| actions.error_for(&()).map(str::to_owned));
    if let Some(error) = &error {
        column = column.child(error_card(error, p));
    }
    let available = cfg.plugins.setting(ID, "show_unpaired", true);
    let devices = model.value.as_deref().map_or(&[][..], Vec::as_slice);
    let visible: Vec<&Device> = visible_devices(devices, available).collect();
    let connected = visible.iter().filter(|device| device.connected()).count();
    let content = if visible.is_empty() {
        let (title, hint) = if model.busy() {
            (t("Looking for your devices…"), t("Check KDE Connect while the phone panel is open"))
        } else {
            (t("No devices yet"), t("Install KDE Connect on your computer and phone, then pair them here."))
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .child(div().max_w(px(EMPTY_W)).child(empty_state("phone", title, hint, EMPTY_H, p)))
            .into_any_element()
    } else {
        // The daemon lists connected devices first; the hero is the first
        // connected one, or the first device while nothing is connected.
        let hero = visible.iter().position(|device| device.connected()).unwrap_or(0);
        div()
            .id("phone-devices")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .row()
            .flex_col()
            .gap(px(GAP))
            .children(visible.iter().enumerate().map(|(i, device)| {
                let low = cfg.power.peripheral_threshold(&device.name, &device.id);
                device_block(device, actions.busy(), confirm, low, i == hero, p)
            }))
            .into_any_element()
    };
    column.child(content).child(footer(connected, p)).into_any_element()
}

/// Register lazy phone views and commands without starting the daemon at startup.
pub fn register(registry: &mut PluginRegistry) {
    registry.register(PluginManifest::builtin(ID, tk("Phone Connect"), tk("Paired devices, phone battery, ringing and text sharing"), Some(Zone::Right)).opt_in(), |window, cx, context| {
        let bar = fn_view(None, |p, _, _| icon("phone", crate::style::bar_icon(BAR_ICON_PX), readable(p.primary, p)).into_any_element(), window, cx);
        let context = context.clone();
        let confirm = Rc::default();
        let view = fn_view(None, move |p, window, cx| panel(&context, &confirm, p, window, cx), window, cx);
        PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view, size: Rc::new(Cell::new(size(px(PANEL_W), px(PANEL_H)))) }), ..PluginInstance::empty() }
    });
    registry.command(ID, CommandSpec::new_output("phone devices", tk("Paired and discovered devices reported by KDE Connect"), |_, _| Ok(crate::powerctl::pending(|| KdeConnect.devices().and_then(|devices| serde_json::to_value(devices).map_err(|error| error.to_string()))))));
    registry.command(ID, CommandSpec::new_output("phone action", tk("Ring, ping or change pairing for a device"), |args, cx| {
        let action = command_action(args.str(1)?).ok_or_else(|| t("Unknown phone action").to_string())?;
        Ok(Output::Pending(act(args.str(0)?.into(), action, cx)))
    }).arg(ArgSpec::required("device", ArgKind::String, tk("Device id from phone devices"))).arg(ArgSpec::required("action", ArgKind::String, tk("Action")).choices(&["ring", "ping", "pair", "accept", "reject", "unpair"])).example("phone action phone_01 ring"));
    registry.command(ID, CommandSpec::new_output("phone send", tk("Send text to a paired, connected device"), |args, cx| Ok(Output::Pending(act(args.str(0)?.into(), Action::ShareText(args.rest(1)), cx))))
        .arg(ArgSpec::required("device", ArgKind::String, tk("Device id from phone devices"))).arg(ArgSpec::required("text", ArgKind::String, tk("Text to send"))).example("phone send phone_01 'Hello from Mandara'"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabling_releases_a_snapshot_even_if_a_request_still_holds_the_data_slot() {
        stop();
        assert!(DATA.with(|slot| slot.borrow().is_none()));
        let held = data();
        let snapshot = std::sync::Arc::new(Vec::<Device>::with_capacity(64));
        let weak = std::sync::Arc::downgrade(&snapshot);
        held.borrow_mut().value = Some(snapshot);
        stop();
        assert!(weak.upgrade().is_none());
        assert!(held.borrow().value.is_none());
        assert!(DATA.with(|slot| slot.borrow().is_none()));
    }

    #[test]
    fn destructive_and_unknown_commands_are_never_implicit() {
        assert_eq!(command_action("ring"), Some(Action::Ring));
        assert_eq!(command_action("unpair"), Some(Action::Unpair));
        assert_eq!(command_action("unknown"), None);
        assert_eq!(refresh_interval(&ShellConfig::default()), Duration::from_secs(DEFAULT_REFRESH_SECS as u64));
    }

    #[test]
    fn ping_uses_a_bundled_icon() {
        assert!(crate::icons::svg_source(PING_ICON).is_some());
    }
}
