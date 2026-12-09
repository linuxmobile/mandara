//! A focused permission inspector: an overview of the app shelf, grouped
//! native grants with one reversible change each, and a persistent Undo.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Div, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use mandara_core::ToGpui as _;
use mandara_i18n::t;
use mandara_plugins::PanelCx;
use mandara_services::app_permissions::{App as InstalledApp, Capability, Constraint, Key, Session};
use mandara_theme::{Color, MandaraPalette};

use super::super::extras::{monogram, search_box};
use super::super::panel_fx::{PILL_H_PX, SMALL_ICON_PX, chip, controls, empty_state, readable, rim, switch};
use super::{Shared, refresh, select};
use crate::bidi::{Bidi as _, dir_icon, ltr_isolate, paragraph};
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{text, tokens};

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, grouped rows
// without dividers, one strong tone (the header's glyph seat) and a hero
// summary with tabular counts.

/// The panel's inner padding and the gap between its blocks.
const PANEL_PAD: f32 = tokens::LG;
const PANEL_GAP: f32 = tokens::MD;
/// Outer tonal cards: their Material Expressive radius, padding and the
/// gap between a card's parts.
const CARD_RADIUS: f32 = 22.0;
const CARD_PAD: f32 = tokens::LG;
const CARD_GAP: f32 = tokens::SM;
/// A row nested in a card: its radius, height, padding and the gap between
/// its parts.
const ROW_RADIUS: f32 = 14.0;
const ROW_H: f32 = 56.0;
const ROW_PAD: f32 = tokens::MD;
const ROW_GAP: f32 = tokens::MD;
/// Glyph seats: the header's, an app's, a capability's, and the glyph's
/// share of its seat.
const HEADER_SEAT: f32 = 40.0;
const APP_SEAT: f32 = 36.0;
const CAP_SEAT: f32 = 34.0;
const HERO_SEAT: f32 = 44.0;
const SEAT_GLYPH_SHARE: f32 = 0.5;
/// The overview's count and the app hero's name.
const HERO_COUNT_PX: f32 = 44.0;
const HERO_NAME_PX: f32 = 22.0;
/// A pill action: height, horizontal padding, glyph size and label size.
const ACTION_H: f32 = 34.0;
const ACTION_PAD_X: f32 = tokens::MD;
const ACTION_GLYPH_PX: f32 = 14.0;
const ACTION_TEXT_PX: f32 = text::LABEL + 0.5;
/// Gap between a pill's glyph and its label, and between chips.
const INLINE_GAP: f32 = tokens::XS;
const CHIP_GAP: f32 = tokens::XS;
/// A short glyph in a row's trailing controls.
const ROW_GLYPH_PX: f32 = 16.0;
/// The designed empty state's height.
const EMPTY_H: f32 = 180.0;

/// Search reaches all installed apps while each frame builds a small shelf.
const APPS_PER_PAGE: usize = 6;

fn label(capability: &Capability) -> (&'static str, &'static str, &'static str) {
    match (capability.key, capability.value.as_str()) {
        (Key::Shared, "network") => ("globe", t("Network access"), t("Connect to the network")),
        (Key::Shared, "ipc") => ("server", t("Shared IPC"), t("Share the host's IPC namespace")),
        (Key::Sockets, "pulseaudio") => ("headphones", t("Audio and microphone"), t("This grant permits both playback and recording")),
        (Key::Sockets, "wayland") => ("window", "Wayland", t("Connect to the Wayland display")),
        (Key::Sockets, "x11" | "fallback-x11") => ("window", "X11", t("Legacy display access can expose other applications")),
        (Key::Sockets, "ssh-auth") => ("key", t("SSH agent"), t("Use keys through the authentication agent")),
        (Key::Devices, "all") => ("usb", t("All devices"), t("Broad device access includes cameras and graphics devices")),
        (Key::Devices, "dri") => ("monitor", t("Graphics devices"), t("Direct rendering and GPU access")),
        (Key::Filesystems, "home") => ("home", t("Home folder"), t("Direct access to files in your home folder")),
        (Key::Filesystems, "host") => ("disk", t("Host files"), t("Broad access to host files outside protected system paths")),
        (Key::Filesystems, _) => ("folder", t("File access"), t("An explicit filesystem grant")),
        (Key::Sockets, _) => ("plug", t("System connection"), t("An explicit socket grant")),
        (Key::Devices, _) => ("usb", t("Device access"), t("An explicit device grant")),
        (Key::Shared, _) => ("server", t("Shared resources"), t("An explicit shared-resource grant")),
    }
}

// ── Shared pieces ────────────────────────────────────────────────────────

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill, without the sheen of a glass card.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    use crate::components::surfaces::{CardSurface as _, Fill};
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// A glyph on its tonal seat.
fn seat(icon_name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(tokens::MD)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

/// A pill action's emphasis: tonal (secondary) or filled (the one primary).
#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Tonal,
    Filled,
}

/// A pill action with keyboard activation, keeping its element id.
fn pill(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    tone: Tone,
    p: &MandaraPalette,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let (bg, ink, hover) = match tone {
        Tone::Tonal => (p.surface_container_high, p.on_surface, p.surface_container_high.mix(p.on_surface, crate::kit::alpha::HOVER)),
        Tone::Filled => (p.primary, p.on_primary, p.primary.mix(p.on_primary, crate::kit::alpha::HOVER_FILLED)),
    };
    let action: controls::Action = std::rc::Rc::new(action);
    let element = div()
        .id(id)
        .h(px(ACTION_H))
        .px(px(ACTION_PAD_X))
        .rounded_full()
        .row()
        .items_center()
        .gap(px(INLINE_GAP))
        .cursor_pointer()
        .text_size(px(ACTION_TEXT_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.hsla())
        .bg(bg.hsla())
        .hover(move |style| style.bg(hover.hsla()))
        .child(icon(glyph, ACTION_GLYPH_PX, ink))
        .child(label);
    controls::action(element, p, action).into_any_element()
}

/// A quiet status pill: a glyph and its word, never colour alone.
fn status_pill(glyph: &'static str, word: impl Into<SharedString>, p: &MandaraPalette) -> Div {
    div()
        .h(px(PILL_H_PX))
        .px(px(tokens::SM + tokens::XS))
        .rounded_full()
        .bg(p.surface_container_high.hsla())
        .row()
        .items_center()
        .gap(px(INLINE_GAP))
        .flex_none()
        .child(icon(glyph, SMALL_ICON_PX, p.on_surface_variant))
        .child(div().text_size(px(text::LABEL)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface_variant.hsla()).child(word.into()))
}

/// The panel's header: the one strong tone, the title and the supporting
/// line, with an optional status pill.
fn panel_header(subtitle: &str, status: Option<(&'static str, &'static str)>, p: &MandaraPalette) -> Div {
    div()
        .row()
        .items_center()
        .gap(px(PANEL_GAP))
        .child(seat("shield", HEADER_SEAT, p.primary_container, readable(p.primary, p)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(p.on_surface.hsla()).child(t("App permissions")))
                .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).whitespace_nowrap().truncate().child(subtitle.to_string())),
        )
        .when_some(status, |el, (glyph, word)| el.child(status_pill(glyph, word, p)))
}

/// A designed note: a seat, a short title and an optional wrapped line.
fn note_card(glyph: &'static str, ink: Color, title: impl Into<SharedString>, detail: Option<&str>, p: &MandaraPalette) -> AnyElement {
    tonal_card(p.surface_container_low, p)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(ROW_GAP))
                .child(seat(glyph, CAP_SEAT, p.surface_container_high, ink))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface.hsla()).child(title.into())),
        )
        .when_some(detail, |el, line| {
            el.child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).child(paragraph(line)))
        })
        .into_any_element()
}

// ── Overview ─────────────────────────────────────────────────────────────

/// The hero of the app shelf: how many apps there are, what's brokered.
fn overview(apps: Option<usize>, p: &MandaraPalette) -> AnyElement {
    let accent = readable(p.primary, p);
    let count = apps.map_or_else(|| "…".to_string(), |n| n.to_string());
    tonal_card(p.surface_container_low, p)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .child(
            div()
                .row()
                .items_end()
                .gap(px(tokens::MD))
                .child(
                    div()
                        .font_features(tabular_nums())
                        .line_height(gpui::relative(1.0))
                        .text_size(px(HERO_COUNT_PX))
                        .font_weight(FontWeight::BOLD)
                        .text_color(accent.hsla())
                        .child(ltr_isolate(&count)),
                )
                .child(div().pb(px(tokens::XS)).text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface_variant.hsla()).child(t("Apps"))),
        )
        .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).child(paragraph(t("Review network, audio, files and device grants. Each change is backed up and can be undone."))))
        .child(
            div()
                .row()
                .flex_wrap()
                .gap(px(CHIP_GAP))
                .child(chip("globe", t("Network access"), accent, p))
                .child(chip("headphones", t("Audio and microphone"), accent, p))
                .child(chip("folder", t("File access"), accent, p))
                .child(chip("usb", t("Device access"), accent, p)),
        )
        .into_any_element()
}

/// One app in the shelf: its monogram, name, identity and a way in.
fn app_row(row: &super::rows::Row, model: &Shared, p: &MandaraPalette) -> AnyElement {
    let accent = readable(p.primary, p);
    let hover = p.surface_container;
    let app = row.app.clone();
    let shared = model.clone();
    let element = div()
        .id(row.id.clone())
        .h(px(ROW_H))
        .px(px(ROW_PAD))
        .rounded(px(crate::style::radius(ROW_RADIUS)))
        .row()
        .items_center()
        .gap(px(ROW_GAP))
        .hover(move |style| style.bg(hover.hsla()))
        .child(monogram(&row.initials, accent, APP_SEAT))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(tokens::XS))
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface.hsla()).truncate().child(row.name.clone()))
                .child(div().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).truncate().child(ltr_isolate(row.subtitle.as_ref()))),
        )
        .child(status_pill("box", ltr_isolate(&row.app.installation), p))
        .child(icon(dir_icon("chevron-right"), ROW_GLYPH_PX, p.on_surface_variant));
    controls::action(element, p, std::rc::Rc::new(move |_, cx| select(&shared, app.clone(), cx))).into_any_element()
}

/// The shelf: one tonal card, a row per app, no dividers.
fn apps_card(rows: &[&super::rows::Row], model: &Shared, p: &MandaraPalette) -> AnyElement {
    tonal_card(p.surface_container_low, p)
        .p(px(tokens::SM))
        .flex()
        .flex_col()
        .gap(px(tokens::XS))
        .children(rows.iter().map(|row| app_row(row, model, p)))
        .into_any_element()
}

// ── App detail ───────────────────────────────────────────────────────────

/// The selected app's hero: identity, scope and how much it can reach.
fn app_hero(app: &InstalledApp, session: Option<&Session>, p: &MandaraPalette) -> AnyElement {
    let accent = readable(p.primary, p);
    let initials = super::rows::initials(&app.name);
    let counts = session.filter(|session| !session.capabilities.is_empty()).map(|session| (session.capabilities.iter().filter(|row| row.allowed).count(), session.capabilities.len()));
    tonal_card(p.surface_container_low, p)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(ROW_GAP))
                .child(monogram(&initials, accent, HERO_SEAT))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(HERO_NAME_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface.hsla()).truncate().child(app.name.clone()))
                        .child(div().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).truncate().child(ltr_isolate(&app.id))),
                )
                .child(status_pill("box", ltr_isolate(&app.installation), p)),
        )
        .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).child(paragraph(t("Personal overrides apply to this app in every installation. Portals can still grant files you explicitly choose."))))
        .when_some(counts, |el, (allowed, total)| {
            el.child(
                div()
                    .row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(CHIP_GAP))
                    .child(chip("check", t("Access"), accent, p))
                    .child(
                        div()
                            .font_features(tabular_nums())
                            .text_size(px(text::BODY_S))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.on_surface.hsla())
                            .child(ltr_isolate(&format!("{allowed}/{total}"))),
                    ),
            )
        })
        .into_any_element()
}

/// The capability groups in reading order, with the label each shows.
fn groups() -> [(Key, &'static str); 4] {
    [
        (Key::Shared, t("Shared resources")),
        (Key::Sockets, t("System connection")),
        (Key::Devices, t("Device access")),
        (Key::Filesystems, t("File access")),
    ]
}

/// A group's heading: calm, in the accent, above its card.
fn group_label(label: &'static str, p: &MandaraPalette) -> Div {
    div()
        .px(px(tokens::XS))
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(readable(p.primary, p).hsla())
        .child(label)
}

/// One capability: what it reaches, its state as icon + word, and the one
/// switch (or a lock with the reason).
fn grant(row: &Capability, busy: bool, model: &Shared, p: &MandaraPalette) -> AnyElement {
    let (glyph, title, hint) = label(row);
    let accent = readable(p.primary, p);
    let ink = if row.allowed { accent } else { p.on_surface_variant };
    let hover = p.surface_container;
    let status = if row.allowed { chip("check", t("Access"), accent, p) } else { chip("lock", t("Access denied"), p.on_surface_variant, p) };
    let line = div()
        .p(px(ROW_PAD))
        .rounded(px(crate::style::radius(ROW_RADIUS)))
        .row()
        .items_center()
        .gap(px(ROW_GAP))
        .hover(move |style| style.bg(hover.hsla()))
        .child(seat(glyph, CAP_SEAT, p.surface_container_high, ink))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(tokens::XS))
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface.hsla()).child(title))
                .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).child(paragraph(hint)))
                .child(div().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).truncate().child(ltr_isolate(&row.value))),
        )
        .child(
            div()
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(status)
                .child(if row.editable && !busy {
                    let capability = row.clone();
                    let allowed = !row.allowed;
                    let shared = model.clone();
                    controls::action(
                        div()
                            .id(SharedString::from(format!("grant-{}-{}", row.key.name(), row.value)))
                            .cursor_pointer()
                            .aria_label(title)
                            .child(switch(row.allowed, p)),
                        p,
                        std::rc::Rc::new(move |_, cx| super::change(&shared, capability.clone(), allowed, cx)),
                    )
                    .into_any_element()
                } else {
                    icon("lock", ROW_GLYPH_PX, p.on_surface_variant).into_any_element()
                }),
        );
    let reason = (!row.editable).then(|| match row.constraint {
        Some(Constraint::Conditional) => t("Conditional access; the native rule decides at app startup."),
        Some(Constraint::Broader) => t("A broader grant overlaps this access. Review that grant and the native details first."),
        Some(Constraint::Unavailable) => t("The XDG folder is disabled or not configured on this system."),
        _ => t("Advanced or scoped grant; inspect its native details below."),
    });
    match reason {
        Some(reason) => div()
            .flex()
            .flex_col()
            .gap(px(tokens::XS))
            .child(line)
            .child(div().pad_start(px(CAP_SEAT + ROW_GAP + ROW_PAD)).text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(paragraph(reason)))
            .into_any_element(),
        None => line.into_any_element(),
    }
}

/// One group: its label and a tonal card of capability rows.
fn capability_group(rows: &[&Capability], busy: bool, model: &Shared, p: &MandaraPalette) -> AnyElement {
    tonal_card(p.surface_container_low, p)
        .p(px(tokens::SM))
        .flex()
        .flex_col()
        .gap(px(tokens::XS))
        .children(rows.iter().map(|row| grant(row, busy, model, p)))
        .into_any_element()
}

// ── Panel ────────────────────────────────────────────────────────────────

pub(super) fn render(model: &Shared, context: &PanelCx, p: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    if context.progress() <= 0.0 { return div().into_any_element(); }
    model.borrow().visibility.track(context);
    if model.borrow().search.is_none() {
        let weak = std::rc::Rc::downgrade(model);
        let search = cx.new(|cx| crate::text_field::TextField::new(String::new(), t("Search apps…"), true, std::rc::Rc::new(move |value, _, cx| {
            if let Some(model) = weak.upgrade() {
                let mut state = model.borrow_mut(); state.query = value.to_lowercase(); state.page = 0; state.views.notify(cx);
            }
        }), cx));
        model.borrow_mut().search = Some(search);
    }
    model.borrow().views.track(window);
    model.borrow().apps.borrow().views.track(window);
    model.borrow().session.borrow().views.track(window);
    if context.progress() > 0.0 && !model.borrow().opened {
        let mut state = model.borrow_mut();
        state.opened = true;
        state.read_cancel = Arc::new(AtomicBool::new(false));
        let watch = state.close_watch.clone();
        drop(state);
        refresh(model, true, cx);
        let shared = model.clone();
        model.borrow().visibility.on_last_close(&watch, cx, move |_| {
            let mut state = shared.borrow_mut();
            state.opened = false;
            state.read_cancel.store(true, Ordering::Release);
            state.apps.borrow_mut().clear();
            state.session.borrow_mut().clear();
            state.selected = None;
            state.search = None;
            state.query = String::new();
            state.page = 0;
            state.visibility.clear();
        });
    }
    let state = model.borrow();
    let busy = state.active.is_some();
    let apps = state.apps.borrow();
    let session = state.session.borrow();
    let accent = readable(p.primary, p);
    let status = if busy {
        Some(("refresh", t("An action is still running")))
    } else if session.busy() {
        Some(("refresh", t("Reading app permissions…")))
    } else if apps.busy() {
        Some(("refresh", t("Finding installed apps…")))
    } else {
        None
    };
    let mut body = div().size_full().p(px(PANEL_PAD)).flex().flex_col().gap(px(PANEL_GAP))
        .child(panel_header(t("Decide what each app can reach"), status, p));
    if let Some(error) = state.error.as_ref().or(session.error.as_ref()).or(apps.error.as_ref()) {
        body = body.child(note_card("alert", readable(p.warning_amber, p), error.clone(), None, p));
    }
    if state.changed.as_ref().is_some_and(|changed| state.selected.as_ref().is_some_and(|selected| selected.id == changed.id)) {
        body = body.child(note_card("check", readable(p.success_emerald, p), t("Saved. Restart this app for the new permissions to take effect."), None, p));
    }
    let mut list = div().id("permissions-content").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(tokens::SM));
    if let Some(selected) = &state.selected {
        let shared = model.clone();
        list = list
            .child(pill("permissions-back", dir_icon("chevron-left"), t("All apps"), Tone::Tonal, p, move |_, cx| {
                let mut state = shared.borrow_mut();
                if state.active.is_some() { return; }
                state.read_cancel.store(true, Ordering::Release);
                state.apps.borrow_mut().invalidate();
                state.selected = None;
                state.session.borrow_mut().clear();
                state.views.notify(cx);
            }))
            .child(app_hero(selected, session.value.as_deref(), p));
        if let Some(value) = &session.value {
            if value.capabilities.is_empty() {
                list = list.child(note_card(
                    "lock",
                    accent,
                    t("No access beyond its own window"),
                    Some(t("Personal overrides apply to this app in every installation. Portals can still grant files you explicitly choose.")),
                    p,
                ));
            } else {
                for (key, name) in groups() {
                    let rows: Vec<&Capability> = value.capabilities.iter().filter(|row| row.key == key).collect();
                    if rows.is_empty() { continue; }
                    list = list.child(group_label(name, p)).child(capability_group(&rows, busy, model, p));
                }
            }
            let shared = model.clone();
            list = list.child(pill("permissions-details", "info", t("Native permission details"), Tone::Tonal, p, move |_, cx| {
                let mut state = shared.borrow_mut(); state.details = !state.details; state.views.notify(cx);
            }));
            if state.details {
                list = list.child(
                    tonal_card(p.surface_container_low, p)
                        .p(px(CARD_PAD))
                        .flex()
                        .flex_col()
                        .gap(px(CARD_GAP))
                        .child(group_label(t("Native permission details"), p))
                        .child(div().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(paragraph(value.metadata.clone()))),
                );
            }
        } else if session.busy() {
            list = list.child(note_card("refresh", accent, t("Reading app permissions…"), None, p));
        }
    } else {
        let entries = apps.value.as_deref().map_or(&[][..], Vec::as_slice);
        list = list.child(overview(apps.value.as_ref().map(|rows| rows.len()), p));
        if let Some(field) = &state.search {
            list = list.child(div().row().flex_shrink_0().child(search_box("permissions-search-clear", field, &state.query, p, cx)));
        }
        let count = entries.iter().filter(|row| row.matches(&state.query)).count();
        let page = state.page.min(count.saturating_sub(1) / APPS_PER_PAGE);
        if entries.is_empty() {
            if apps.busy() {
                list = list.child(note_card("refresh", accent, t("Finding installed apps…"), None, p));
            } else if apps.error.is_none() {
                list = list.child(empty_state("shield", t("No Flatpak apps found"), t("App permissions are available for Flatpak apps on Linux."), EMPTY_H, p));
            }
        } else if count == 0 {
            list = list.child(empty_state("search", t("No matching apps"), t("App name or pattern, then Enter"), EMPTY_H, p));
        } else {
            let visible: Vec<&super::rows::Row> = entries.iter().filter(|row| row.matches(&state.query)).skip(page * APPS_PER_PAGE).take(APPS_PER_PAGE).collect();
            list = list.child(apps_card(&visible, model, p));
            if count > APPS_PER_PAGE {
                let previous = model.clone(); let next = model.clone();
                let mut pages = div().row().items_center().gap(px(tokens::SM));
                if page > 0 { pages = pages.child(pill("permissions-previous", dir_icon("chevron-left"), t("Previous"), Tone::Tonal, p, move |_, cx| { previous.borrow_mut().page = page - 1; previous.borrow().views.notify(cx); })); }
                if (page + 1) * APPS_PER_PAGE < count { pages = pages.child(pill("permissions-next", dir_icon("chevron-right"), t("Next"), Tone::Tonal, p, move |_, cx| { next.borrow_mut().page = page + 1; next.borrow().views.notify(cx); })); }
                list = list.child(pages);
            }
        }
    }
    let shared = model.clone();
    let undo = model.clone();
    let mut footer = div().row().items_center().gap(px(tokens::SM))
        .child(pill("permissions-refresh", "refresh", t("Refresh"), Tone::Tonal, p, move |_, cx| {
            let selected = shared.borrow().selected.clone();
            if let Some(app) = selected { select(&shared, app, cx); } else { refresh(&shared, true, cx); }
        }));
    if state.undo.is_some() && !busy {
        footer = footer.child(pill("permissions-undo", "undo", t("Undo"), Tone::Filled, p, move |_, cx| super::undo(&undo, cx)));
        if let Some(app) = &state.changed { footer = footer.child(div().min_w(px(0.0)).truncate().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(app.name.clone())); }
    }
    body.child(list).child(footer).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_labels_describe_the_actual_combined_grant() {
        let row = Capability { key: Key::Sockets, value: "pulseaudio".into(), allowed: true, editable: true, constraint: None };
        assert_eq!(label(&row).1, t("Audio and microphone"));
        let row = Capability { key: Key::Devices, value: "all".into(), allowed: true, editable: true, constraint: None };
        assert_eq!(label(&row).1, t("All devices"));
    }

    #[test]
    fn every_native_group_has_a_section() {
        for key in [Key::Shared, Key::Sockets, Key::Devices, Key::Filesystems] {
            assert!(groups().iter().any(|(group, _)| *group == key), "{key:?} is drawn");
        }
    }
}
