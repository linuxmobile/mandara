//! Presentation mode (built-in `presentation` plugin, opt-in): one switch
//! for screen sharing and talks. While on, notifications are held (do not
//! disturb), the screen stays awake (the keep-awake inhibitor) and the
//! desktop widgets are hidden; turning it off puts back exactly what was
//! there before (do not disturb you had on stays on).
//!
//! The bookkeeping (what was saved, what to restore, when screen sharing
//! decides) is [`mandara_services::presentation`]. While the mode is on its
//! session is also kept in `~/.local/state/mandara/presentation.json`, so a
//! shell that restarts mid-talk resumes it and still knows what to put
//! back. Nothing ticks while it is off; while it is on, the bar chip redraws
//! once a minute for its elapsed time.
//!
//! Settings (`[plugins.settings.presentation]`): `auto_screen_share` (turn
//! on by itself while the privacy monitor reports screen sharing, and off
//! again when sharing stops, if it turned itself on; default off).
//!
//! Commands: `presentation on`, `presentation off`, `presentation toggle`,
//! `presentation status`.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyElement, App, AppContext as _, Div, Entity, FontWeight, Global, InteractiveElement as _, IntoElement, ParentElement, SharedString, StatefulInteractiveElement as _, Styled, Window, div, prelude::FluentBuilder as _, px, size};
use mandara_config::ShellConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{CommandSpec, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::NotificationCommand;
use mandara_services::presentation::{self as pm, Plan, Session, Switches};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::panel_fx::{EXPIRY_MARGIN, SECTION_H_PX, readable, redraw_in, rim, section, switch};
use super::{fn_view, follow};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::components::tonal::Tonal;
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{alpha, reveal, text, tokens};
use crate::state::{config, update_config};

pub const ID: &str = "presentation";

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, grouped rows
// without dividers, one strong tone on the state that matters (the hero
// while presenting), and exactly one filled action.

/// The panel's width.
const PANEL_W: f32 = 348.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Outer cards: their Expressive radius, padding, and the gap between a
/// card's parts.
const CARD_RADIUS: f32 = 20.0;
const CARD_PAD: f32 = tokens::LG;
const CARD_GAP: f32 = tokens::SM;
/// Radius of a nested block (an icon seat) inside a card.
const INNER_RADIUS: f32 = tokens::MD + 2.0;
/// A seat's glyph as a share of the seat's side.
const SEAT_GLYPH_SHARE: f32 = 0.48;
/// A text block's leading as a multiple of its size (GPUI's default is the
/// golden ratio, too airy for a header's two lines).
const TEXT_LEADING: f32 = 1.2;
/// The hero timer's leading: its digits stay tight beside the title.
const TIMER_LEADING: f32 = 1.1;

/// The header: its height, glyph seat, gap to the titles and between them.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::MD;
const HEADER_TITLE_GAP: f32 = 2.0;

/// The hero: its seat, the row, the gap inside the row, the timer, the
/// filled action and the wash of its seat while presenting.
const HERO_SEAT: f32 = 44.0;
const HERO_ROW_H: f32 = 52.0;
const HERO_GAP: f32 = tokens::MD;
const HERO_TITLE_GAP: f32 = 2.0;
const HERO_TIMER_PX: f32 = text::HEADLINE;
const HERO_ACTION_H: f32 = 44.0;
const HERO_ACTION_ICON: f32 = 18.0;
const SEAT_WASH_ALPHA: f32 = 0.14;
/// The hero's whole height: padding, the row, the gap, the action.
const HERO_H: f32 = CARD_PAD * 2.0 + HERO_ROW_H + CARD_GAP + HERO_ACTION_H;

/// A toggle row: height, glyph seat, side padding, gap to the text, gap
/// between its title and supporting line, and the state's glyph.
const ROW_H: f32 = 48.0;
const ROW_SEAT: f32 = 32.0;
const ROW_PAD_X: f32 = tokens::SM;
const ROW_GAP: f32 = tokens::MD;
const ROW_TEXT_GAP: f32 = 2.0;
const ROW_STATE_GAP: f32 = tokens::XS;
const ROW_STATE_ICON: f32 = 12.0;
/// The grouped card: its padding and the gap between its rows.
const GROUP_PAD: f32 = tokens::SM;
const GROUP_GAP: f32 = 2.0;
/// Rows in "what it changes".
const ROWS: usize = 4;

/// Bar chip: height, padding, gap, fill and glyph.
const BAR_H_PX: f32 = 20.0;
const BAR_PAD_X_PX: f32 = 8.0;
const BAR_GAP_PX: f32 = 5.0;
const BAR_FILL_ALPHA: f32 = 0.16;
const BAR_ICON_PX: f32 = 12.0;

const MS_PER_S: i64 = 1000;
const SECS_PER_MIN: i64 = 60;
const MINUTE_MS: i64 = 60 * MS_PER_S;

// ── Model ────────────────────────────────────────────────────────────────

pub struct Presentation {
    pub session: Option<Session>,
    /// Turned off by hand while the screen is shared (stays off until the
    /// share ends).
    declined: bool,
    /// Why keeping the screen awake failed last time, shown in the panel
    /// until a later attempt succeeds.
    keep_awake_error: Option<SharedString>,
}

struct GlobalPresentation(Entity<Presentation>);
impl Global for GlobalPresentation {}

pub fn model(cx: &mut App) -> Entity<Presentation> {
    if let Some(g) = cx.try_global::<GlobalPresentation>() {
        return g.0.clone();
    }
    let entity = cx.new(|_| Presentation { session: None, declined: false, keep_awake_error: None });
    cx.set_global(GlobalPresentation(entity.clone()));
    entity
}

/// Presentation mode is on.
pub fn active(cx: &App) -> bool {
    cx.try_global::<GlobalPresentation>().is_some_and(|g| g.0.read(cx).session.is_some())
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn enabled(cfg: &ShellConfig, cx: &App) -> bool {
    cx.try_global::<PluginRegistry>().is_some_and(|r| r.is_enabled(ID, &cfg.plugins))
}

fn auto_setting(cfg: &ShellConfig) -> bool {
    cfg.plugins.setting(ID, "auto_screen_share", false)
}

/// Only enablement and automatic sharing affect the config observer's decision.
fn watch_key(cfg: &ShellConfig, registry: Option<&PluginRegistry>) -> (bool, bool) {
    (registry.is_some_and(|registry| registry.is_enabled(ID, &cfg.plugins)), auto_setting(cfg))
}

/// Screen sharing should be watched for presentation mode (the privacy
/// monitor runs for it even when the privacy plugin is off).
pub fn watches_screen_share(cfg: &ShellConfig, cx: &App) -> bool {
    enabled(cfg, cx) && auto_setting(cfg)
}

/// An app shares the screen (the privacy monitor's view).
fn sharing(cx: &App) -> bool {
    !crate::alerts::privacy_state(cx).screen_share.is_empty()
}

/// The switches as they are now.
fn current(cx: &App) -> Switches {
    Switches {
        dnd: crate::hub::hub(cx).read(cx).notifications.dnd,
        keep_awake: super::quick_settings::keep_awake_active(cx),
        widgets_hidden: config(cx).read(cx).get().desktop.widgets.hidden,
    }
}

fn apply(plan: Plan, cx: &mut App) {
    if let Some(on) = plan.dnd {
        super::notifications::send(cx, NotificationCommand::SetDnd(on));
    }
    if let Some(on) = plan.keep_awake {
        let result = super::quick_settings::set_keep_awake(on, cx);
        // The panel shows a failed inhibitor (and why) instead of only
        // logging it; a later success clears it.
        let m = model(cx);
        match result {
            Ok(_) => m.update(cx, |p, cx| {
                if p.keep_awake_error.take().is_some() {
                    cx.notify();
                }
            }),
            Err(e) => {
                tracing::warn!("presentation: keep awake: {e}");
                m.update(cx, |p, cx| {
                    p.keep_awake_error = Some(e.into());
                    cx.notify();
                });
            }
        }
    }
    if let Some(hidden) = plan.widgets_hidden {
        update_config(cx, |c| c.desktop.widgets.hidden = hidden);
    }
}

/// Writes the session (or its absence) off the UI thread.
fn persist(session: Option<Session>, cx: &mut App) {
    cx.background_executor()
        .spawn(async move {
            if let Err(e) = pm::store(&pm::state_path(), session.as_ref()) {
                tracing::warn!("presentation: saving the session: {e}");
            }
        })
        .detach();
}

/// Turns the mode on or off (`auto`: screen sharing did it).
pub fn set(on: bool, auto: bool, cx: &mut App) {
    let m = model(cx);
    let before = m.read(cx).session;
    set_inner(on, auto, cx);
    let after = m.read(cx).session;
    if after != before {
        persist(after, cx);
    }
}

fn set_inner(on: bool, auto: bool, cx: &mut App) {
    let m = model(cx);
    let session = m.read(cx).session;
    match (on, session) {
        (true, None) => {
            let (session, plan) = pm::turn_on(current(cx), now_ms(), auto);
            apply(plan, cx);
            m.update(cx, |p, cx| {
                p.session = Some(session);
                cx.notify();
            });
        }
        (false, Some(session)) => {
            let plan = pm::turn_off(&session, current(cx));
            apply(plan, cx);
            // Turned off by hand mid-share: screen sharing doesn't turn it
            // straight back on.
            let declined = !auto && sharing(cx);
            m.update(cx, |p, cx| {
                p.session = None;
                p.declined = declined;
                p.keep_awake_error = None;
                cx.notify();
            });
        }
        // Switched by hand while on by itself: it is yours now.
        (true, Some(s)) if s.auto && !auto => m.update(cx, |p, cx| {
            if let Some(s) = p.session.as_mut() {
                s.auto = false;
            }
            cx.notify();
        }),
        _ => {}
    }
}

fn toggle(cx: &mut App) {
    let on = active(cx);
    set(!on, false, cx);
}

/// Follows screen sharing when `auto_screen_share` is on, and turns the
/// mode off if the plugin is switched off while it is on.
fn sync(cx: &mut App) {
    let cfg = config(cx).read(cx).snapshot();
    let session = model(cx).read(cx).session;
    if session.is_some() && !enabled(&cfg, cx) {
        set(false, false, cx);
        return;
    }
    let sharing = sharing(cx);
    let m = model(cx);
    let declined = m.read(cx).declined;
    if declined && !sharing {
        m.update(cx, |p, _| p.declined = false);
    }
    match pm::follow_sharing(watches_screen_share(&cfg, cx), sharing, session.as_ref(), declined && sharing) {
        Some(true) => set(true, true, cx),
        Some(false) => set(false, true, cx),
        None => {}
    }
}

/// Watches screen sharing and the plugin switch (call after the alerts).
pub fn init(cx: &mut App) {
    let m = model(cx);
    // A previous run was presenting when it stopped: carry on, and keep
    // what to restore.
    let cfg = config(cx).read(cx).snapshot();
    if let Some(session) = pm::load(&pm::state_path()) {
        if enabled(&cfg, cx) {
            apply(pm::resume(current(cx)), cx);
            m.update(cx, |p, cx| {
                p.session = Some(session);
                cx.notify();
            });
        } else {
            // Switched off since: just put things back.
            apply(pm::turn_off(&session, current(cx)), cx);
            persist(None, cx);
        }
    }
    if let Some(privacy) = crate::alerts::privacy_entity(cx) {
        cx.observe(&privacy, |_, cx| sync(cx)).detach();
    }
    let mut last = watch_key(&config(cx).read(cx).snapshot(), cx.try_global::<PluginRegistry>());
    cx.observe(&config(cx), move |c, cx| {
        let key = watch_key(c.read(cx).get(), cx.try_global::<PluginRegistry>());
        if key != last {
            last = key;
            sync(cx);
        }
    })
    .detach();
}

fn status_json(cx: &App) -> serde_json::Value {
    let session = cx.try_global::<GlobalPresentation>().and_then(|g| g.0.read(cx).session);
    json!({
        "on": session.is_some(),
        "since_ms": session.map(|s| s.since_ms),
        "elapsed_s": session.map(|s| (now_ms() - s.since_ms).max(0) / MS_PER_S),
        "auto": session.is_some_and(|s| s.auto),
        "restores": session.map(|s| s.saved),
        "now": current(cx),
        "auto_screen_share": auto_setting(&config(cx).read(cx).snapshot()),
    })
}

// ── Look ─────────────────────────────────────────────────────────────────

/// `0:05` / `1:12` (hours:minutes on).
fn elapsed_label(ms: i64) -> String {
    let m = ms.max(0) / MINUTE_MS;
    format!("{}:{:02}", m / SECS_PER_MIN, m % SECS_PER_MIN)
}

/// Delay until the elapsed label next changes.
fn until_next_minute(since_ms: i64, now: i64) -> Duration {
    let into = (now - since_ms).max(0) % MINUTE_MS;
    Duration::from_millis(u64::try_from(MINUTE_MS - into).unwrap_or(0)) + EXPIRY_MARGIN
}

fn bar_view(palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    let Some(session) = model(cx).read(cx).session else { return div().into_any_element() };
    let now = now_ms();
    redraw_in(until_next_minute(session.since_ms, now), window, cx);
    let coral = readable(palette.urgent_coral, palette);
    div()
        .h(px(BAR_H_PX))
        .px(px(BAR_PAD_X_PX))
        .rounded_full()
        .bg(coral.with_alpha(BAR_FILL_ALPHA).hsla())
        .row()
        .items_center()
        .gap(px(BAR_GAP_PX))
        .child(icon("monitor", BAR_ICON_PX, coral))
        .child(div().font_features(tabular_nums()).font_weight(FontWeight::SEMIBOLD).text_color(coral.hsla()).child(ltr_isolate(&elapsed_label(now - session.since_ms))))
        .into_any_element()
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in `ink`
/// at [`SEAT_GLYPH_SHARE`] of its side.
fn seat(icon_name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill, without the glass sheen.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// The header: a glyph seat in the one strong tone, the title and the
/// supporting line.
fn panel_header(subtitle: SharedString, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("monitor", HEADER_SEAT, palette.primary_container, readable(palette.primary, palette)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(HEADER_TITLE_GAP))
                .child(
                    div()
                        .line_height(gpui::relative(TEXT_LEADING))
                        .text_size(px(text::TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .whitespace_nowrap()
                        .truncate()
                        .text_color(palette.on_surface.hsla())
                        .child(t("Presentation mode")),
                )
                .child(div().line_height(gpui::relative(TEXT_LEADING)).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(subtitle)),
        )
        .into_any_element()
}

/// The hero's one filled action: Start, or Stop while presenting.
fn hero_action(on: bool, palette: &MandaraPalette) -> Div {
    let fill = palette.primary;
    let ink = palette.on_primary;
    let hover = fill.mix(ink, alpha::HOVER_FILLED);
    div()
        .h(px(HERO_ACTION_H))
        .w_full()
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .gap(px(tokens::SM))
        .bg(fill.hsla())
        .text_color(ink.hsla())
        .text_size(px(text::BODY))
        .font_weight(FontWeight::SEMIBOLD)
        .hover(move |s| s.bg(hover.hsla()))
        .child(icon(if on { "stop" } else { "play" }, HERO_ACTION_ICON, ink))
        .child(if on { t("Stop") } else { t("Start") })
}

/// The mode's state as the panel's hero: what it is now (icon and word), the
/// elapsed time while presenting, and the one filled action.
fn hero(session: Option<Session>, now: i64, error: Option<&SharedString>, palette: &MandaraPalette) -> AnyElement {
    let on = session.is_some();
    let tonal = Tonal::of(palette);
    let (fill, ink) = if on {
        (tonal.primary_container, tonal.on_primary_container)
    } else {
        (palette.surface_container_low, palette.on_surface)
    };
    let seat_fill = if on { ink.with_alpha(SEAT_WASH_ALPHA) } else { palette.surface_container_high };
    let note = match (session, error) {
        (Some(_), Some(error)) => tf("Could not keep the screen awake: {error}", &[("error", error)]),
        (Some(_), None) => t("Click to end and put everything back").to_string(),
        (None, _) => t("Quiet, awake and tidy in one click").to_string(),
    };
    let note_ink = match (on, error.is_some()) {
        (true, true) => readable(palette.warning_amber, palette),
        (true, false) => ink,
        (false, _) => palette.on_surface_variant,
    };
    tonal_card(fill, palette)
        .id("presentation-toggle")
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .cursor_pointer()
        .child(
            div()
                .h(px(HERO_ROW_H))
                .row()
                .items_center()
                .gap(px(HERO_GAP))
                .child(seat("monitor", HERO_SEAT, seat_fill, if on { ink } else { readable(palette.primary, palette) }))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(HERO_TITLE_GAP))
                        .child(
                            div()
                                .row()
                                .items_center()
                                .gap(px(tokens::SM))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .truncate()
                                        .text_size(px(text::TITLE))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if on { ink.hsla() } else { palette.on_surface.hsla() })
                                        .child(if on { t("Presenting") } else { t("Ready to present") }),
                                )
                                .when_some(session.map(|s| elapsed_label(now - s.since_ms)), |el, timer| {
                                    el.child(
                                        div()
                                            .flex_none()
                                            .font_features(tabular_nums())
                                            .line_height(gpui::relative(TIMER_LEADING))
                                            .text_size(px(HERO_TIMER_PX))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(ink.hsla())
                                            .child(ltr_isolate(&timer)),
                                    )
                                }),
                        )
                        .child(div().truncate().text_size(px(text::BODY_S)).text_color(note_ink.hsla()).child(note)),
                ),
        )
        .child(hero_action(on, palette))
        .on_click(|_, _, cx| toggle(cx))
        .into_any_element()
}

/// A row's state: its word, the glyph beside it and its tone.
struct RowState {
    word: SharedString,
    glyph: &'static str,
    tone: Color,
}

/// One toggle row: its seat, what it is, the state it is in and the switch.
fn change_row(glyph: &'static str, title: &'static str, supporting: SharedString, state: RowState, on: bool, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(ROW_H))
        .px(px(ROW_PAD_X))
        .row()
        .items_center()
        .gap(px(ROW_GAP))
        .child(seat(glyph, ROW_SEAT, palette.surface_container_high, palette.on_surface_variant))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(ROW_TEXT_GAP))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(ROW_STATE_GAP))
                        .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(title))
                        .child(
                            div()
                                .flex_none()
                                .row()
                                .items_center()
                                .gap(px(ROW_STATE_GAP))
                                .text_size(px(text::LABEL))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(state.tone.hsla())
                                .child(icon(state.glyph, ROW_STATE_ICON, state.tone))
                                .child(state.word),
                        ),
                )
                .child(div().truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(supporting)),
        )
        .child(switch(on, palette))
        .into_any_element()
}

/// The switches presentation mode drives, grouped in one tonal card; each
/// row names its state (and the inhibitor's failure is its own state).
fn changes_card(switches: Switches, auto: bool, presenting: bool, palette: &MandaraPalette) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let muted = palette.on_surface_variant;
    let warning = readable(palette.warning_amber, palette);
    let named = |on: bool, on_word: SharedString, off_word: SharedString| RowState {
        word: if on { on_word } else { off_word },
        glyph: if on { "check" } else { "minus" },
        tone: if on { accent } else { muted },
    };
    let keep_awake = if presenting && !switches.keep_awake {
        RowState { word: t("Unavailable").into(), glyph: "alert", tone: warning }
    } else {
        named(switches.keep_awake, t("On").into(), t("Off").into())
    };
    let rows = [
        change_row(
            "bell",
            t("Do not disturb"),
            if switches.dnd { t("Quiet in do not disturb").into() } else { t("Notifications").into() },
            named(switches.dnd, t("On").into(), t("Off").into()),
            switches.dnd,
            palette,
        ),
        change_row("coffee", t("Keep the screen awake"), t("Idle & sleep").into(), keep_awake, switches.keep_awake, palette),
        change_row(
            "eye-off",
            t("Hide desktop widgets"),
            t("Desktop widgets").into(),
            RowState {
                word: if switches.widgets_hidden { t("Hidden").into() } else { t("Shown").into() },
                glyph: if switches.widgets_hidden { "eye-off" } else { "eye" },
                tone: if switches.widgets_hidden { accent } else { muted },
            },
            switches.widgets_hidden,
            palette,
        ),
        change_row("monitor", t("Start when sharing the screen"), t("Screen sharing").into(), named(auto, t("Auto").into(), t("Off").into()), auto, palette),
    ];
    tonal_card(palette.surface_container_low, palette).p(px(GROUP_PAD)).flex().flex_col().gap(px(GROUP_GAP)).children(rows).into_any_element()
}

/// The grouped card's height for every switch row.
fn group_height() -> f32 {
    GROUP_PAD * 2.0 + ROWS as f32 * ROW_H + (ROWS as f32 - 1.0) * GROUP_GAP
}

fn panel_height() -> f32 {
    PAD * 2.0 + HEADER_H + GAP + HERO_H + GAP + SECTION_H_PX + tokens::XS + group_height()
}

fn panel_view(p: &PanelCx, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    let m = model(cx);
    let (session, error) = {
        let m = m.read(cx);
        (m.session, m.keep_awake_error.clone())
    };
    let now = now_ms();
    if let Some(s) = session
        && p.progress() > 0.0
    {
        redraw_in(until_next_minute(s.since_ms, now), window, cx);
    }
    let sw = current(cx);
    let auto = auto_setting(&config(cx).read(cx).snapshot());
    let subtitle: SharedString = match session {
        Some(s) if s.auto => tf("On for {time} · started by screen sharing", &[("time", &super::panel_fx::duration_short((now - s.since_ms) / MS_PER_S))]).into(),
        Some(s) => tf("On for {time}", &[("time", &super::panel_fx::duration_short((now - s.since_ms) / MS_PER_S))]).into(),
        None => t("Off").into(),
    };
    div()
        .size_full()
        .p(px(PAD))
        .flex()
        .flex_col()
        .gap(px(GAP))
        .child(reveal(p, 0, panel_header(subtitle, palette)))
        .child(reveal(p, 1, hero(session, now, error.as_ref(), palette)))
        .child(reveal(p, 2, div().flex().flex_col().gap(px(tokens::XS)).child(section(t("WHAT IT CHANGES"), palette, None)).child(changes_card(sw, auto, session.is_some(), palette))))
        .into_any_element()
}

// ── Registration ─────────────────────────────────────────────────────────

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Presentation mode"), tk("One switch for talks and screen sharing: quiet, awake and tidy"), Some(Zone::Right)).opt_in(), |window, cx, panel_cx| {
        let m = model(cx);
        let bar = fn_view(None, bar_view, window, cx);
        follow(&bar, &m, cx);
        let p = panel_cx.clone();
        let panel = fn_view(None, move |palette, window, cx| panel_view(&p, palette, window, cx), window, cx);
        follow(&panel, &m, cx);
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: Rc::new(Cell::new(size(px(PANEL_W), px(panel_height())))) }),
            sidebar: None,
            // The chip shows only while presenting: a click ends it.
            on_click: Some(Rc::new(|_, cx| {
                if active(cx) {
                    set(false, false, cx);
                } else {
                    crate::state::shell(cx).update(cx, |s, cx| s.toggle_panel(ID, cx));
                }
            })),
            on_secondary_click: Some(Rc::new(|_, cx| crate::state::shell(cx).update(cx, |s, cx| s.toggle_panel(ID, cx)))),
        }
    });
    r.command(
        ID,
        CommandSpec::new("presentation on", tk("Turn presentation mode on: do not disturb, keep awake, hide desktop widgets"), |_, cx| {
            set(true, false, cx);
            Ok(status_json(cx))
        })
        .example("presentation on"),
    );
    r.command(
        ID,
        CommandSpec::new("presentation off", tk("Turn presentation mode off and put everything back as it was"), |_, cx| {
            set(false, false, cx);
            Ok(status_json(cx))
        })
        .example("presentation off"),
    );
    r.command(
        ID,
        CommandSpec::new("presentation toggle", tk("Turn presentation mode on or off"), |_, cx| {
            toggle(cx);
            Ok(status_json(cx))
        })
        .example("presentation toggle"),
    );
    r.command(
        ID,
        CommandSpec::new("presentation status", tk("Whether presentation mode is on, for how long, and what it will restore (JSON)"), |_, cx| Ok(status_json(cx))).example("presentation status"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unrelated settings do not refollow sharing; enablement and auto edits do.
    #[test]
    fn config_watch_ignores_settings_outside_its_presentation_flags() {
        let mut registry = PluginRegistry::default();
        register(&mut registry);
        let mut config = ShellConfig::default();
        let initial = watch_key(&config, Some(&registry));
        assert_eq!(initial, (false, false));
        config.plugins.settings.entry("feeds".into()).or_default().insert("subscriptions".into(), toml::Value::String("https://example.org/feed".into()));
        assert_eq!(watch_key(&config, Some(&registry)), initial);
        config.plugins.enabled.push(ID.into());
        assert_eq!(watch_key(&config, Some(&registry)), (true, false));
        config.plugins.settings.entry(ID.into()).or_default().insert("auto_screen_share".into(), toml::Value::Boolean(true));
        assert_eq!(watch_key(&config, Some(&registry)), (true, true));
        config.plugins.disabled.push(ID.into());
        assert_eq!(watch_key(&config, Some(&registry)), (false, true));
        assert_eq!(watch_key(&config, None), (false, true));
    }

    #[test]
    fn elapsed_reads_hours_and_minutes() {
        assert_eq!(elapsed_label(0), "0:00");
        assert_eq!(elapsed_label(5 * MINUTE_MS + 59 * MS_PER_S), "0:05");
        assert_eq!(elapsed_label(72 * MINUTE_MS), "1:12");
        let d = until_next_minute(0, 90 * MS_PER_S);
        assert_eq!(d, Duration::from_secs(30) + EXPIRY_MARGIN);
    }
}
