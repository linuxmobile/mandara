//! Pomodoro plugin: focus / break timer with a progress dial, session dots
//! and notifications at each phase change. Durations come from
//! `[plugins.settings.pomodoro]` (`focus_minutes`, `short_break_minutes`,
//! `long_break_minutes`, `long_break_every`, `auto_continue`).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder as _, px, size,
};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::fn_view;
use super::panel_fx::{CHIP_H_PX, SMALL_ICON_PX, WASH_STRONG, glass_card, glow, readable, wash};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::fonts::{fonts, tabular_nums};
use crate::icons::{icon, ring};
use crate::kit::{alpha, card, icon_button, reveal, text, tokens};
use crate::productivity::{POMODORO_ID as ID, Phase, Pomodoro, PomodoroRules, Productivity, productivity};

// ── Dial ────────────────────────────────────────────────────────────────
/// Ring stroke in the panel and in the sidebar card.
const RING_STROKE_PX: f32 = 8.0;
const CARD_RING_STROKE_PX: f32 = 6.0;
/// Alpha of the ring's track behind the progress arc.
const TRACK_ALPHA: f32 = 0.1;
/// Gap between the ring and the dial's face.
const DIAL_GAP_PX: f32 = 6.0;
/// The countdown's size as a share of the dial, and the smallest it goes.
const CLOCK_FRAC: f32 = 0.22;
const CLOCK_MIN_PX: f32 = 24.0;
/// Alpha of the tonal face inside the ring.
const FACE_ALPHA: f32 = 0.6;
/// The dot riding the end of the progress arc: its size as a share of the
/// stroke, and its soft glow (alpha, blur).
const HEAD_SCALE: f32 = 1.6;
const HEAD_GLOW: (f32, f32) = (0.35, 6.0);
/// The phase pill inside the dial: horizontal padding, icon gap and the
/// alpha of its phase-tinted fill.
const PHASE_PAD_X_PX: f32 = 9.0;
const PHASE_GAP_PX: f32 = 5.0;
const PHASE_FILL_ALPHA: f32 = 0.14;

// ── Session dots ────────────────────────────────────────────────────────
/// One dot per focus session in the cycle, the session in progress wider,
/// and the gap between dots.
const DOT_PX: f32 = 7.0;
const DOT_ACTIVE_W_PX: f32 = 16.0;
const DOT_GAP_PX: f32 = 5.0;
/// Alpha of the upcoming (next) dot.
const DOT_NEXT_ALPHA: f32 = 0.3;

// ── Header ──────────────────────────────────────────────────────────────
/// The glyph seat: a rounded square in the panel and a smaller one in the
/// card, with its glyph and the gap to the titles.
const SEAT_PX: f32 = 40.0;
const CARD_SEAT_PX: f32 = 32.0;
const SEAT_GLYPH_PX: f32 = 20.0;
const CARD_SEAT_GLYPH_PX: f32 = 17.0;
const HEADER_GAP_PX: f32 = 12.0;
const HEADER_TITLE_GAP_PX: f32 = 2.0;
/// The settings action at the header's end.
const SETTINGS_BUTTON_PX: f32 = 36.0;
const CARD_SETTINGS_BUTTON_PX: f32 = 30.0;

// ── Controls ────────────────────────────────────────────────────────────
/// The two tonal side buttons and the filled primary pill between them.
const SIDE_BUTTON_PX: f32 = 44.0;
const CARD_SIDE_BUTTON_PX: f32 = 36.0;
const MAIN_H_PX: f32 = 48.0;
const CARD_MAIN_H_PX: f32 = 40.0;
const MAIN_PAD_X_PX: f32 = 22.0;
const MAIN_ICON_PX: f32 = 18.0;
const CARD_MAIN_ICON_PX: f32 = 16.0;
const CONTROL_GAP_PX: f32 = 8.0;

// ── Surfaces ────────────────────────────────────────────────────────────
/// Dial diameters in the panel and in the sidebar card.
const PANEL_DIAL_PX: f32 = 168.0;
const CARD_DIAL_PX: f32 = 132.0;
/// Panel size and inner rhythm: padding around the column, the gap between
/// blocks, the padding of the hero card and the gap between dial and dots.
const PANEL_W_PX: f32 = 320.0;
const PANEL_H_PX: f32 = 372.0;
const PANEL_GAP_PX: f32 = 12.0;
const HERO_PAD_PX: f32 = 12.0;
const DIAL_GAP_Y_PX: f32 = 10.0;

/// Bar chip.
const BAR_ICON_PX: f32 = 15.0;
const BAR_GAP_PX: f32 = 5.0;

/// Element-id slots of the controls under a surface's id prefix.
const ID_RESET: usize = 0;
const ID_TOGGLE: usize = 1;
const ID_SKIP: usize = 2;
const ID_SETTINGS: usize = 3;

/// Studio's page for this plugin's settings.
const STUDIO_SETTINGS: &str = "plugins/pomodoro/settings";

/// One surface's measurements: the panel is roomy, the sidebar card compact.
#[derive(Copy, Clone)]
struct Look {
    dial: f32,
    ring: f32,
    clock_frac: f32,
    seat: f32,
    seat_glyph: f32,
    settings: f32,
    side: f32,
    main_h: f32,
    main_pad_x: f32,
    main_icon: f32,
    /// Gap between the panel's blocks.
    gap: f32,
    /// The hero sits on its own glass card (the panel) rather than directly
    /// on the sidebar card.
    hero_card: bool,
}

const PANEL_LOOK: Look = Look {
    dial: PANEL_DIAL_PX,
    ring: RING_STROKE_PX,
    clock_frac: CLOCK_FRAC,
    seat: SEAT_PX,
    seat_glyph: SEAT_GLYPH_PX,
    settings: SETTINGS_BUTTON_PX,
    side: SIDE_BUTTON_PX,
    main_h: MAIN_H_PX,
    main_pad_x: MAIN_PAD_X_PX,
    main_icon: MAIN_ICON_PX,
    gap: PANEL_GAP_PX,
    hero_card: true,
};

const CARD_LOOK: Look = Look {
    dial: CARD_DIAL_PX,
    ring: CARD_RING_STROKE_PX,
    clock_frac: CLOCK_FRAC,
    seat: CARD_SEAT_PX,
    seat_glyph: CARD_SEAT_GLYPH_PX,
    settings: CARD_SETTINGS_BUTTON_PX,
    side: CARD_SIDE_BUTTON_PX,
    main_h: CARD_MAIN_H_PX,
    main_pad_x: MAIN_PAD_X_PX,
    main_icon: CARD_MAIN_ICON_PX,
    gap: tokens::SM,
    hero_card: false,
};

fn phase_color(phase: Phase, palette: &MandaraPalette) -> Color {
    match phase {
        Phase::Focus => palette.primary,
        Phase::ShortBreak => palette.success_emerald,
        Phase::LongBreak => palette.tertiary,
    }
}

/// The phase's glyph, so its pill reads as icon and word, not colour alone.
fn phase_icon(phase: Phase) -> &'static str {
    match phase {
        Phase::Focus => "flame",
        Phase::ShortBreak => "coffee",
        Phase::LongBreak => "moon",
    }
}

/// "No sessions yet", "1 session", "N sessions".
fn sessions_label(n: u32) -> String {
    match n {
        0 => t("No sessions yet").to_string(),
        1 => t("1 session").to_string(),
        n => tf("{count} sessions", &[("count", &n)]),
    }
}

/// The hero: a dial with the countdown and the phase's pill inside it.
fn dial(pom: &Pomodoro, palette: &MandaraPalette, look: &Look, mono: &SharedString) -> AnyElement {
    let color = phase_color(pom.phase, palette);
    let ink = readable(color, palette);
    let frac = pom.progress().clamp(0.0, 1.0);
    let d = look.dial;
    let stroke = look.ring;
    let inset = stroke + DIAL_GAP_PX;
    let face = (d - inset * 2.0).max(0.0);
    let head = stroke * HEAD_SCALE;
    let radius = (d - stroke) / 2.0;
    let angle = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac;
    let half = d / 2.0;
    let (head_x, head_y) = (half + radius * angle.cos() - head / 2.0, half + radius * angle.sin() - head / 2.0);
    div()
        .relative()
        .size(px(d))
        .flex_none()
        .child(ring(frac, d, stroke, color, palette.on_surface.with_alpha(TRACK_ALPHA)))
        .child(div().absolute().top(px(inset)).left(px(inset)).size(px(face)).rounded_full().bg(palette.surface_container_high.with_alpha(FACE_ALPHA).hsla()))
        .child(
            div()
                .absolute()
                .left(px(head_x))
                .top(px(head_y))
                .size(px(head))
                .rounded_full()
                .bg(color.hsla())
                .shadow(vec![glow(color.with_alpha(HEAD_GLOW.0), HEAD_GLOW.1, 0.0, 0.0)]),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(DIAL_GAP_PX))
                .child(
                    div()
                        .font_family(mono.clone())
                        .font_features(tabular_nums())
                        .line_height(gpui::relative(1.0))
                        .text_size(px((d * look.clock_frac).max(CLOCK_MIN_PX)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(ltr_isolate(&pom.clock())),
                )
                .child(
                    div()
                        .h(px(CHIP_H_PX))
                        .px(px(PHASE_PAD_X_PX))
                        .rounded_full()
                        .row()
                        .items_center()
                        .gap(px(PHASE_GAP_PX))
                        .bg(color.with_alpha(PHASE_FILL_ALPHA).hsla())
                        .child(icon(phase_icon(pom.phase), SMALL_ICON_PX, ink))
                        .child(div().text_size(px(text::LABEL)).font_weight(FontWeight::MEDIUM).text_color(ink.hsla()).child(pom.phase.label())),
                ),
        )
        .into_any_element()
}

/// Cycle progress: one dot per focus session before the long break, the
/// session in progress drawn wider.
fn session_dots(pom: &Pomodoro, rules: PomodoroRules, palette: &MandaraPalette) -> AnyElement {
    let color = phase_color(pom.phase, palette);
    let in_cycle = pom.completed % rules.long_every;
    div()
        .w_full()
        .row()
        .items_center()
        .justify_center()
        .gap(px(DOT_GAP_PX))
        .children((0..rules.long_every).map(move |i| {
            let (w, fill) = if i < in_cycle {
                (DOT_PX, color)
            } else if i == in_cycle {
                (DOT_ACTIVE_W_PX, color.with_alpha(DOT_NEXT_ALPHA))
            } else {
                (DOT_PX, wash(WASH_STRONG, palette))
            };
            // Flexible with a cap: a long cycle shrinks instead of overflowing.
            div().flex_1().max_w(px(w)).h(px(DOT_PX)).rounded_full().bg(fill.hsla())
        }))
        .into_any_element()
}

/// The settings header: glyph seat, title and session count, settings action.
fn header_row(p: &Productivity, palette: &MandaraPalette, look: &Look, prefix: &'static str) -> AnyElement {
    div()
        .row()
        .items_center()
        .gap(px(HEADER_GAP_PX))
        .child(
            div()
                .size(px(look.seat))
                .flex_none()
                .rounded(px(tokens::MD))
                .bg(palette.primary_container.hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(icon("timer", look.seat_glyph, palette.primary)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(HEADER_TITLE_GAP_PX))
                .text_start()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().child(t("Pomodoro")))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).whitespace_nowrap().truncate().child(sessions_label(p.pomodoro.completed))),
        )
        // Focus and break lengths, in Studio.
        .child(icon_button((prefix, ID_SETTINGS), "sliders", look.settings, palette.on_surface_variant, Some(palette.surface_container_high), |_, cx| {
            crate::state::open_studio_at(Some(STUDIO_SETTINGS.into()), cx)
        }))
        .into_any_element()
}

/// Reset, the one filled action, and skip.
fn controls(pom: &Pomodoro, palette: &MandaraPalette, look: &Look, prefix: &'static str) -> AnyElement {
    let running = pom.running();
    let fill = palette.primary;
    let ink = palette.on_primary;
    let hover = fill.mix(ink, alpha::HOVER_FILLED);
    let label = if running {
        t("Pause")
    } else if pom.left() < pom.length {
        t("Resume")
    } else {
        t("Start")
    };
    div()
        .row()
        .items_center()
        .gap(px(CONTROL_GAP_PX))
        .child(icon_button((prefix, ID_RESET), "refresh", look.side, palette.on_surface_variant, Some(palette.surface_container_high), |_, cx| {
            productivity(cx).update(cx, |p, cx| p.reset(cx))
        }))
        .child(
            div()
                .id((prefix, ID_TOGGLE))
                .flex_1()
                .h(px(look.main_h))
                .px(px(look.main_pad_x))
                .rounded_full()
                .row()
                .items_center()
                .justify_center()
                .gap(px(tokens::SM))
                .cursor_pointer()
                .bg(fill.hsla())
                .text_color(ink.hsla())
                .text_size(px(text::BODY))
                .font_weight(FontWeight::SEMIBOLD)
                .hover(move |s| s.bg(hover.hsla()))
                .child(icon(if running { "pause" } else { "play" }, look.main_icon, ink))
                .child(label)
                .on_click(|_, _, cx| productivity(cx).update(cx, |p, cx| p.toggle(cx))),
        )
        .child(icon_button((prefix, ID_SKIP), "skip", look.side, palette.on_surface_variant, Some(palette.surface_container_high), |_, cx| {
            productivity(cx).update(cx, |p, cx| p.skip(cx))
        }))
        .into_any_element()
}

fn body(p: &Productivity, rules: PomodoroRules, palette: &MandaraPalette, look: &Look, prefix: &'static str, mono: SharedString, reveal_cx: Option<&PanelCx>) -> AnyElement {
    let hero = {
        let content = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(DIAL_GAP_Y_PX))
            .child(dial(&p.pomodoro, palette, look, &mono))
            .child(session_dots(&p.pomodoro, rules, palette));
        if look.hero_card {
            glass_card(palette).w_full().rounded(px(tokens::XL)).p(px(HERO_PAD_PX)).child(content).into_any_element()
        } else {
            content.into_any_element()
        }
    };
    let blocks: [AnyElement; 3] = [header_row(p, palette, look, prefix), hero, controls(&p.pomodoro, palette, look, prefix)];
    div()
        .flex()
        .flex_col()
        .gap(px(look.gap))
        .children(blocks.into_iter().enumerate().map(|(i, b)| match reveal_cx {
            Some(r) => reveal(r, i, b),
            None => b,
        }))
        .into_any_element()
}

fn status(cx: &gpui::App) -> serde_json::Value {
    let p = &productivity(cx).read(cx).pomodoro;
    json!({
        "phase": p.phase,
        "running": p.running(),
        "remaining_secs": p.left().as_secs(),
        "remaining": p.clock(),
        "completed_sessions": p.completed,
    })
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, mandara_i18n::tk("Pomodoro"), mandara_i18n::tk("Focus timer with breaks and session tracking"),Some(Zone::Right)).opt_in(), |window, cx, panel_cx| {
        let bar = fn_view(
            None,
            |palette, _, cx| {
                let pom = &productivity(cx).read(cx).pomodoro;
                let active = pom.running() || pom.left() < pom.length;
                let color = phase_color(pom.phase, palette);
                div()
                    .row()
                    .items_center()
                    .gap(px(BAR_GAP_PX))
                    .child(icon("timer", crate::style::bar_icon(BAR_ICON_PX), if active { color } else { palette.on_surface }))
                    .when(active, |el| {
                        el.child(
                            div()
                                .font_features(tabular_nums())
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if pom.running() { palette.on_surface.hsla() } else { palette.on_surface_variant.hsla() })
                                .child(ltr_isolate(&pom.clock())),
                        )
                    })
                    .into_any_element()
            },
            window,
            cx,
        );
        let pcx = panel_cx.clone();
        let panel = fn_view(
            None,
            move |palette, _, cx| {
                let rules = PomodoroRules::from_config(cx);
                let mono = fonts(cx).mono.clone();
                let p = productivity(cx).read(cx);
                div().size_full().p(px(tokens::LG)).child(body(p, rules, palette, &PANEL_LOOK, "panel-pom", mono, Some(&pcx))).into_any_element()
            },
            window,
            cx,
        );
        let sidebar = fn_view(
            None,
            |palette, _, cx| {
                let rules = PomodoroRules::from_config(cx);
                let mono = fonts(cx).mono.clone();
                let p = productivity(cx).read(cx);
                card(palette).child(body(p, rules, palette, &CARD_LOOK, "card-pom", mono, None)).into_any_element()
            },
            window,
            cx,
        );
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: Rc::new(Cell::new(size(px(PANEL_W_PX), px(PANEL_H_PX)))) }),
            sidebar: Some(sidebar),
            on_click: None,
            // Right-click the bar item to start / pause without opening it.
            on_secondary_click: Some(Rc::new(|_, cx| productivity(cx).update(cx, |p, cx| p.toggle(cx)))),
        }
    });
    // The timer is the productivity model (the bar and panel run it); the card keeps only its view.
    r.sidebar_card(ID, mandara_plugins::CardRelease::Views);
    r.command(
        ID,
        CommandSpec::new("pomodoro", mandara_i18n::tk("Control the focus timer"), |a, cx| {
            let action = a.get(0).unwrap_or("status");
            let p = productivity(cx);
            match action {
                "start" => p.update(cx, |p, cx| p.start(cx)),
                "pause" => p.update(cx, |p, cx| {
                    p.pause();
                    cx.notify();
                }),
                "toggle" => p.update(cx, |p, cx| p.toggle(cx)),
                "reset" => p.update(cx, |p, cx| p.reset(cx)),
                "skip" => p.update(cx, |p, cx| p.skip(cx)),
                "status" => {}
                other => return Err(format!("unknown action {other:?}")),
            }
            Ok(status(cx))
        })
        .arg(ArgSpec::optional("action", ArgKind::Enum, mandara_i18n::tk("what to do (default: status)")).choices(&["start", "pause", "toggle", "reset", "skip", "status"]))
        .example("pomodoro start")
        .example("pomodoro status"),
    );
}
