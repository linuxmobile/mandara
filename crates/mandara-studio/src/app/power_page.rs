//! Studio → Power & idle: what happens when you step away, how the screen
//! locks, battery alerts and power profiles, the power / session menu and
//! event hooks.
//!
//! * **Status** — one tonal hero: the battery's charge and state and the
//!   idle summary, live from the shell (`mandara msg idle status` and
//!   `mandara msg power alerts`), with the idle switch, the stages ahead on
//!   a timeline and the keep-awake / fade-preview actions.
//! * **Timeouts** — mains power and battery side by side, one chip row per
//!   stage (lock, screens off, sleep).
//! * **Your idle commands**, the **session menu** (order, visibility,
//!   labels, custom commands, boot entries, a live miniature) and **hooks**
//!   (event, command, test run, recent results) are list editors; every
//!   scalar option is a registry row (`Section::Power`).
//!
//! M3E: one expressive moment (the tonal status hero), then calm grouped
//! lists on tonal surfaces, pill controls and tonal status badges.

use mandara_ui::bidi::Bidi as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Div, FontWeight, Global, InteractiveElement,
    IntoElement, ParentElement, Pixels, SharedString, Stateful, StatefulInteractiveElement, Styled,
    canvas, div, point, prelude::FluentBuilder as _, px,
};
use mandara_config::ShellConfig;
use mandara_config::power::{
    HookEvent, HookRule, IdleBehavior, IdleTimeouts, PowerSource, SessionCardsLayout, SessionEntry,
    SessionEntryKind, SessionMenuPosition, SessionMenuStyle,
};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk, tr};
use mandara_theme::{Color, MandaraPalette};
use mandara_ui::icons::{any_icon, icon};
use mandara_ui::plugins::lifecycle::is_on;
use mandara_ui::powerctl::hooks;
use mandara_ui::powerctl::session_menu::{entry_icon, entry_label, kind_label};
use mandara_ui::state::update_config;
use serde_json::Value;

use super::StudioView;
use super::compositor_page::{badge, button, card, chip, group_title};
use super::{expressive, grouped};
use crate::registry::{self, Section};
use crate::tokens::*;

/// Live status refresh while the page shows.
const STATUS_REFRESH: Duration = Duration::from_secs(1);
/// The same, while the shell does not answer: nothing changes until it is
/// back, so ask less often.
const STATUS_REFRESH_SHELL_DOWN: Duration = Duration::from_secs(5);
/// Battery summary refresh: the charge moves slowly, the idle status is
/// what needs the fast loop.
const BATTERY_REFRESH: Duration = Duration::from_secs(5);
/// Hook history refresh.
const HOOKS_REFRESH: Duration = Duration::from_secs(4);
/// Duration chips of the timeout rows, seconds (0 = never).
const TIMEOUT_CHOICES_S: &[u32] = &[0, 60, 120, 300, 600, 900, 1800, 3600];
/// Keep-awake button duration, minutes.
const KEEP_AWAKE_MIN: &str = "60";
/// Two timeout cards side by side above this width each.
const TIMEOUT_CARD_MIN_W_PX: f32 = 320.0;
/// The hero's battery seat and its glyph.
const DISC_PX: f32 = 56.0;
const DISC_ICON_PX: f32 = 26.0;
/// The hero's charge number: the M3E numeral-large role, the page's one
/// focal point.
const HERO_NUMERAL_PX: f32 = 56.0;
/// Percent per whole: a charge of 84 fills 84 % of the meter.
const PERCENT: f32 = 100.0;
/// A section header's glyph seat.
const TITLE_SEAT_PX: f32 = DIM_28_PX;
/// A round secondary control (reorder, delete) and the field beside it.
const CONTROL_SEAT_PX: f32 = DIM_40_PX;
/// Timeline rail, the marker seat around each stage's dot, and the dot.
const TRACK_H_PX: f32 = 6.0;
const MARK_SEAT_PX: f32 = DIM_18_PX;
const MARK_DOT_PX: f32 = DIM_10_PX;
/// Session-menu miniature tiles.
const MINI_TILE_PX: f32 = 34.0;
const MINI_ICON_PX: f32 = 15.0;
/// The poster miniature's pill-button rows (everyday and demoted).
const MINI_POSTER_ROW_W_PX: f32 = 168.0;
const MINI_POSTER_ROW_H_PX: f32 = 24.0;
const MINI_POSTER_ROW_SMALL_H_PX: f32 = 19.0;
const MINI_POSTER_ICON_PX: f32 = 12.0;
/// The preview's cards wrap after this many to a line.
const MINI_CARDS_PER_LINE: usize = 5;
/// Hook runs listed.
const RECENT_RUNS: usize = 5;
/// Seconds per minute / hour (duration labels).
const SECS_PER_MIN: u32 = 60;
const SECS_PER_HOUR: u32 = 3600;
/// Hook events by theme, for the event picker.
const EVENT_GROUPS: &[(&str, &[HookEvent])] = &[
    (
        tk("Session"),
        &[
            HookEvent::Started,
            HookEvent::Locked,
            HookEvent::Unlocked,
            HookEvent::BeforeLogout,
            HookEvent::BeforeReboot,
            HookEvent::BeforeShutdown,
        ],
    ),
    (
        tk("Idle & sleep"),
        &[
            HookEvent::Idle,
            HookEvent::Resumed,
            HookEvent::ScreensOff,
            HookEvent::ScreensOn,
            HookEvent::BeforeSleep,
            HookEvent::AfterSleep,
        ],
    ),
    (
        tk("Power"),
        &[
            HookEvent::PluggedIn,
            HookEvent::Unplugged,
            HookEvent::BatteryLevel,
            HookEvent::BatteryLow,
            HookEvent::BatteryCritical,
            HookEvent::BatteryFull,
            HookEvent::PowerProfileChanged,
        ],
    ),
    (
        tk("Look"),
        &[
            HookEvent::WallpaperChanged,
            HookEvent::ColorsChanged,
            HookEvent::ThemeModeChanged,
            HookEvent::TemplatesRendered,
        ],
    ),
    (
        tk("Connections"),
        &[
            HookEvent::WifiOn,
            HookEvent::WifiOff,
            HookEvent::BluetoothOn,
            HookEvent::BluetoothOff,
        ],
    ),
];

/// Registry groups shown under each bespoke part of the page.
const IDLE_GROUPS: &[&str] = &[tk("When idle"), tk("Locking")];
const POWER_GROUPS: &[&str] = &[tk("Battery alerts"), tk("Power profiles")];
const MENU_GROUPS: &[&str] = &[tk("Session menu")];
const HOOK_GROUPS: &[&str] = &[tk("Hooks")];
/// Keys of the hook command fields (`hook-<n>`, `tpl-<template>`).
const HOOK_FIELD_KEYS: [&str; 2] = ["hook-", "tpl-"];

/// What the shell reported last.
#[derive(Default)]
struct PowerStudio {
    status: Option<Result<Value, String>>,
    status_at: Option<Instant>,
    /// The power policy's battery summary and alert thresholds.
    battery: Option<Result<Value, String>>,
    battery_at: Option<Instant>,
    hooks: Option<Value>,
    hooks_at: Option<Instant>,
    /// Grows each time Automations is switched off: a list of runs asked
    /// for before then is dropped when it arrives.
    hooks_epoch: u64,
    boot: Option<mandara_services::sleep::RebootTargets>,
    /// Hook rule whose event picker is open.
    picking_event: Option<usize>,
    /// Result of the last button (test run, preview…): (text, ok).
    message: Option<(String, bool)>,
    alive: bool,
    /// Where each part of the page was painted (deep links scroll there).
    anchors: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    /// A deep-linked part to scroll to, and frames waited for its anchor.
    pending_scroll: Option<(&'static str, u8)>,
}
impl Global for PowerStudio {}

/// Parts `mandara studio power/<part>` can scroll to.
pub(crate) const PARTS: &[&str] = &[
    "status", "timeouts", "idle", "commands", "battery", "menu", "hooks",
];
/// Frames to let pass before trusting recorded anchors, and the re-check
/// delay meanwhile.
const ANCHOR_FRAMES: u8 = 2;
const ANCHOR_SETTLE: Duration = Duration::from_millis(32);
/// Space kept above a part scrolled to.
const SCROLL_MARGIN_PX: f32 = 12.0;

fn st(cx: &mut gpui::App) -> &mut PowerStudio {
    cx.default_global::<PowerStudio>()
}

/// `90` → "1 min 30 s", `600` → "10 min", `0` → "Never".
pub(crate) fn duration_label(s: u32) -> String {
    match s {
        0 => t("Never").to_string(),
        s if s >= SECS_PER_HOUR && s % SECS_PER_HOUR == 0 => {
            tf("{count} h", &[("count", &(s / SECS_PER_HOUR))])
        }
        s if s >= SECS_PER_MIN && s % SECS_PER_MIN == 0 => {
            tf("{count} min", &[("count", &(s / SECS_PER_MIN))])
        }
        s if s > SECS_PER_MIN => tf(
            "{min} min {sec} s",
            &[("min", &(s / SECS_PER_MIN)), ("sec", &(s % SECS_PER_MIN))],
        ),
        s => tf("{count} s", &[("count", &s)]),
    }
}

/// `125` → "2:05".
fn clock_label(s: u64) -> String {
    format!(
        "{}:{:02}",
        s / u64::from(SECS_PER_MIN),
        s % u64::from(SECS_PER_MIN)
    )
}

fn stage_label(stage: &Value) -> &'static str {
    match stage.as_str().unwrap_or_default() {
        "fade" => t("Fade"),
        "lock" => t("Lock"),
        "screens-off" => t("Screens off"),
        "suspend" => t("Sleep"),
        "locked-screens-off" => t("Screens off (locked)"),
        _ => t("Your command"),
    }
}

/// The charge state beside the hero's percentage: what the battery is doing.
fn battery_state(charging: bool, full: bool, on_battery: bool) -> &'static str {
    if charging {
        t("Charging")
    } else if full {
        t("Fully charged")
    } else if on_battery {
        t("On battery")
    } else {
        t("Plugged in, not charging")
    }
}

impl StudioView {
    fn power_loop(cx: &mut Context<Self>) {
        if st(cx).alive {
            return;
        }
        st(cx).alive = true;
        cx.spawn(async move |this, cx| {
            loop {
                let on_page = this
                    .update(cx, |v, _| v.section == Section::Power && v.query.is_empty())
                    .unwrap_or(false);
                if !on_page {
                    let _ = this.update(cx, |_, cx| {
                        // Keep a deep link that is about to open the page.
                        let pending = st(cx).pending_scroll;
                        *st(cx) = PowerStudio {
                            pending_scroll: pending,
                            ..Default::default()
                        };
                    });
                    return;
                }
                let status = this
                    .update(cx, |_, cx| crate::perf::query(&["idle", "status"], cx))
                    .ok()
                    .flatten();
                if let Some(task) = status {
                    let result = task.await;
                    let _ = this.update(cx, |_, cx| {
                        let s = st(cx);
                        s.status = Some(result);
                        s.status_at = Some(Instant::now());
                        cx.notify();
                    });
                }
                let battery_due = this
                    .update(cx, |_, cx| {
                        st(cx)
                            .battery_at
                            .is_none_or(|t| t.elapsed() >= BATTERY_REFRESH)
                    })
                    .unwrap_or(false);
                if battery_due
                    && let Some(task) = this
                        .update(cx, |_, cx| crate::perf::query(&["power", "alerts"], cx))
                        .ok()
                        .flatten()
                {
                    let result = task.await;
                    let _ = this.update(cx, |_, cx| {
                        let s = st(cx);
                        s.battery = Some(result);
                        s.battery_at = Some(Instant::now());
                        cx.notify();
                    });
                }
                let hooks_due = this
                    .update(cx, |_, cx| {
                        let on = is_on(hooks::ID, cx);
                        let s = st(cx);
                        (on && s.hooks_at.is_none_or(|t| t.elapsed() >= HOOKS_REFRESH)).then_some(s.hooks_epoch)
                    })
                    .ok()
                    .flatten();
                if let Some(epoch) = hooks_due
                    && let Some(task) = this
                        .update(cx, |_, cx| crate::perf::query(&["hooks", "status"], cx))
                        .ok()
                        .flatten()
                {
                    let result = task.await.ok();
                    let _ = this.update(cx, |_, cx| {
                        let s = st(cx);
                        if s.hooks_epoch != epoch {
                            return;
                        }
                        s.hooks = result;
                        s.hooks_at = Some(Instant::now());
                        cx.notify();
                    });
                }
                let shell_down = this
                    .update(cx, |_, cx| {
                        st(cx).status.as_ref().is_some_and(|status| status.is_err())
                    })
                    .unwrap_or(false);
                cx.background_executor()
                    .timer(if shell_down {
                        STATUS_REFRESH_SHELL_DOWN
                    } else {
                        STATUS_REFRESH
                    })
                    .await;
            }
        })
        .detach();
        // Restart targets come straight from logind (no shell needed).
        cx.spawn(async move |this, cx| {
            let targets = cx
                .background_executor()
                .spawn(async { mandara_services::sleep::reboot_targets() })
                .await;
            let _ = this.update(cx, |_, cx| {
                st(cx).boot = Some(targets);
                cx.notify();
            });
        })
        .detach();
    }

    /// Automations was switched off or removed: let go of the recent runs,
    /// an open event picker and the command fields.
    pub(super) fn release_automations(&mut self, cx: &mut Context<Self>) {
        let s = st(cx);
        (s.hooks, s.hooks_at, s.picking_event) = (None, None, None);
        s.hooks_epoch += 1;
        self.list_fields.retain(|k, _| !HOOK_FIELD_KEYS.iter().any(|prefix| k.starts_with(prefix)));
    }

    /// Runs a shell command from a button and shows its outcome.
    fn power_command(args: &[&str], done: &'static str, cx: &mut Context<Self>) {
        let Some(task) = crate::perf::query(args, cx) else {
            st(cx).message = Some((t("Mandara Shell isn't running").into(), false));
            cx.notify();
            return;
        };
        cx.spawn(async move |_, cx| {
            let result = task.await;
            cx.update(|cx| {
                st(cx).message = Some(match result {
                    Ok(_) => (tr(done), true),
                    Err(e) => (e, false),
                });
                cx.refresh_windows();
            });
        })
        .detach();
    }

    /// Opens the page scrolled to `part` (one of [`PARTS`]).
    pub fn show_power_part(&mut self, part: &str, cx: &mut Context<Self>) {
        if let Some(part) = PARTS.iter().copied().find(|p| *p == part) {
            self.section = Section::Power;
            st(cx).pending_scroll = Some((part, 0));
            cx.notify();
        }
    }

    fn power_scroll(&mut self, cx: &mut Context<Self>) {
        let Some((part, frames)) = st(cx).pending_scroll else {
            return;
        };
        let anchor = st(cx).anchors.borrow().get(part).copied();
        let viewport = self.content_scroll.bounds();
        match anchor {
            Some(b) if frames >= ANCHOR_FRAMES && viewport.size.height > px(0.0) => {
                let offset = self.content_scroll.offset();
                let max = self.content_scroll.max_offset();
                let y = (offset.y - (b.top() - viewport.top()) + px(SCROLL_MARGIN_PX))
                    .min(px(0.0))
                    .max(-max.y);
                self.content_scroll.set_offset(point(offset.x, y));
                st(cx).pending_scroll = None;
                cx.notify();
            }
            _ => {
                st(cx).pending_scroll = Some((part, frames.saturating_add(1)));
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(ANCHOR_SETTLE).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        }
    }

    pub(super) fn power_page(
        &mut self,
        cfg: &ShellConfig,
        p: &MandaraPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        Self::power_loop(cx);
        self.power_scroll(cx);
        let anchors = st(cx).anchors.clone();
        let anchored = move |part: &'static str, el: AnyElement| {
            let anchors = anchors.clone();
            div().relative().child(el).child(
                canvas(
                    move |bounds, _, _| {
                        anchors.borrow_mut().insert(part, bounds);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
        };
        let in_groups = |groups: &'static [&'static str]| {
            registry::in_section(Section::Power).filter(move |s| groups.contains(&s.group))
        };
        let status = div()
            .row()
            .flex_col()
            .gap(px(SPACE_14_PX))
            .child(self.battery_hero(cfg, p, cx))
            .child(self.idle_section(cfg, p, cx))
            .into_any_element();
        let timeouts = self.idle_timeouts(cfg, p, cx);
        let idle_rows = self.rows(in_groups(IDLE_GROUPS), cfg, p, cx);
        let behaviors = self.idle_behaviors(cfg, p, cx);
        let power_rows = self.rows(in_groups(POWER_GROUPS), cfg, p, cx);
        let menu = self.session_menu_editor(cfg, p, cx);
        let menu_rows = self.rows(in_groups(MENU_GROUPS), cfg, p, cx);
        let (hook_rows, hooks) = if is_on(hooks::ID, cx) {
            let editor = self.hooks_editor(cfg, p, cx);
            (self.rows(in_groups(HOOK_GROUPS), cfg, p, cx), Some(editor))
        } else {
            // Off, the offer takes the section's place.
            let offer = self.plugin_offer(hooks::ID, p, cx);
            (div().row().flex_col().gap(px(SPACE_10_PX)).child(group_title(t("Your hooks").to_string(), p)).child(offer).into_any_element(), None)
        };
        div()
            .row()
            .flex_col()
            .gap(px(GROUP_SECTION_GAP_PX))
            .child(anchored("status", status))
            .child(anchored("timeouts", timeouts))
            .child(anchored("idle", idle_rows))
            .child(anchored("commands", behaviors))
            .child(anchored("battery", power_rows))
            .child(anchored("menu", menu_rows))
            .child(menu)
            .child(anchored("hooks", hook_rows))
            .children(hooks)
            .into_any_element()
    }

    /// The page's one expressive moment: the battery's charge, state and
    /// meter on a tonal card.
    fn battery_hero(
        &mut self,
        cfg: &ShellConfig,
        p: &MandaraPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = st(cx);
        let status = s.status.clone();
        let battery = s.battery.clone();
        let get = |k: &str| {
            status
                .as_ref()
                .and_then(|r| r.as_ref().ok())
                .and_then(|v| v.get(k))
                .cloned()
                .unwrap_or(Value::Null)
        };
        let shell_down = status.as_ref().is_some_and(Result::is_err);
        let on_battery = get("power_source").as_str() == Some("battery");
        // Battery facts from `power alerts`: the same summary the alerts use.
        let summary = battery
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .and_then(|v| v.get("summary"))
            // The policy writes `null` until it has a first reading.
            .filter(|s| !s.is_null());
        let known = summary.is_some();
        let present = summary
            .and_then(|s| s.get("present"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let percent = summary
            .and_then(|s| s.get("percent"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let charging = summary
            .and_then(|s| s.get("charging"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let full = summary
            .and_then(|s| s.get("full"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let limit = summary.and_then(|s| s.get("limit")).and_then(Value::as_u64);
        let source_battery = summary
            .and_then(|s| s.get("on_battery"))
            .and_then(Value::as_bool)
            .unwrap_or(on_battery);
        // The charge turns amber at the low threshold and coral at the
        // critical one: the same numbers the alerts fire at.
        let tone = if present && percent <= u64::from(cfg.power.critical_percent) {
            p.urgent_coral
        } else if present && percent <= u64::from(cfg.power.low_percent) {
            p.warning_amber
        } else {
            p.primary
        };
        let head = div()
            .row()
            .items_center()
            .gap(px(SPACE_8_PX))
            .child(
                div()
                    .text_size(px(M3_EYEBROW_PX))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.primary.hsla())
                    .child(t("Battery")),
            )
            .child(div().flex_1())
            .when(get("dry_run").as_bool() == Some(true), |el| {
                el.child(grouped::status(t("Dry run"), p.tertiary, p))
            });
        let fallback = || {
            let source_known = status.as_ref().is_some_and(Result::is_ok);
            let battery_answered = battery.as_ref().is_some_and(Result::is_ok);
            let (glyph, title, caption) = if known {
                ("battery", t("No battery"), None)
            } else if battery_answered {
                (
                    "battery",
                    t("Battery level"),
                    Some(t("Battery details need the upower service")),
                )
            } else if source_known {
                if on_battery {
                    ("battery", t("On battery"), None)
                } else {
                    ("plug", t("Mains power"), None)
                }
            } else {
                ("battery", t("Battery level"), None)
            };
            div()
                .row()
                .items_center()
                .gap(px(SPACE_16_PX))
                .child(
                    div()
                        .flex_none()
                        .size(px(DISC_PX))
                        .rounded(px(SHAPE_LG_PX))
                        .bg(p.on_surface.with_alpha(ALPHA_8).hsla())
                        .row()
                        .items_center()
                        .justify_center()
                        .child(icon(glyph, DISC_ICON_PX, p.on_surface_variant)),
                )
                .child(
                    div()
                        .row()
                        .flex_col()
                        .gap(px(SPACE_3_PX))
                        .child(
                            div()
                                .text_size(px(M3_HEADLINE_PX))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.on_surface.hsla())
                                .child(title),
                        )
                        .when_some(caption, |el, caption| {
                            el.child(
                                div()
                                    .max_w(px(TEXT_MEASURE_PX))
                                    .text_size(px(TEXT_12_PX))
                                    .line_height(px(LEADING_16_PX))
                                    .text_color(p.on_surface_variant.hsla())
                                    .child(mandara_ui::bidi::paragraph(caption)),
                            )
                        }),
                )
        };
        let gauge = div()
            // A battery gauge is a chart, not prose: it keeps its terminal
            // on the right in every language.
            .ltr_row()
            .items_center()
            .gap(px(SPACE_4_PX))
            .child(
                div()
                    .flex_1()
                    .h(px(DIM_28_PX))
                    .rounded(px(SHAPE_SM_PX))
                    .border_2()
                    .border_color(p.on_surface.with_alpha(ALPHA_20).hsla())
                    .p(px(SPACE_3_PX))
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(percent as f32 / PERCENT))
                            .rounded(px(SHAPE_XS_PX))
                            .bg(tone.hsla()),
                    ),
            )
            .child(
                div()
                    .w(px(SPACE_4_PX))
                    .h(px(DIM_12_PX))
                    .flex_none()
                    .rounded_r(px(SHAPE_XS_PX))
                    .bg(p.on_surface.with_alpha(ALPHA_20).hsla()),
            );
        let body = if known && present {
            div()
                .row()
                .items_start()
                .gap(px(SPACE_16_PX))
                .child(
                    div()
                        .flex_none()
                        .size(px(DISC_PX))
                        .rounded(px(SHAPE_LG_PX))
                        .bg(tone.with_alpha(ALPHA_14).hsla())
                        .row()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            if charging { "zap" } else { "battery" },
                            DISC_ICON_PX,
                            tone,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .row()
                        .flex_col()
                        .gap(px(SPACE_8_PX))
                        .child(
                            div()
                                .row()
                                .flex_wrap()
                                .items_center()
                                .gap(px(SPACE_10_PX))
                                .child(
                                    div()
                                        .text_size(px(HERO_NUMERAL_PX))
                                        .font_weight(FontWeight::BOLD)
                                        .font_features(mandara_ui::fonts::tabular_nums())
                                        .text_color(p.on_surface.hsla())
                                        // A charge reads left to right in every language.
                                        .child(mandara_ui::bidi::ltr_isolate(&format!(
                                            "{percent}%"
                                        ))),
                                )
                                .child(state_pill(
                                    battery_state(charging, full, source_battery),
                                    tone,
                                    p,
                                ))
                                .child(div().flex_1())
                                .when_some(limit, |el, end| {
                                    el.child(
                                        div()
                                            .text_size(px(TEXT_12_PX))
                                            .text_color(p.on_surface_variant.hsla())
                                            .child(tf(
                                                "Stops charging at {end}%",
                                                &[("end", &end)],
                                            )),
                                    )
                                }),
                        )
                        .child(gauge),
                )
        } else {
            fallback()
        };
        let support = (!shell_down).then(|| {
            let (glyph, text) = if !cfg.idle.enabled {
                if source_battery {
                    ("battery", t("Battery"))
                } else {
                    ("plug", t("Mains power"))
                }
            } else if source_battery {
                ("battery", t("On battery — the battery timeouts apply"))
            } else {
                ("plug", t("On mains power — the mains timeouts apply"))
            };
            div()
                .row()
                .items_center()
                .gap(px(SPACE_6_PX))
                .child(icon(glyph, ICON_14_PX, p.on_surface_variant))
                .child(
                    div()
                        .text_size(px(TEXT_12_5_PX))
                        .text_color(p.on_surface_variant.hsla())
                        .child(mandara_ui::bidi::paragraph(text)),
                )
        });
        div()
            .relative()
            .overflow_hidden()
            .rounded(px(SHAPE_XL_PX))
            .bg(p.primary_container.hsla())
            .child(
                div()
                    .relative()
                    .p(px(SPACE_20_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_16_PX))
                    .child(head)
                    .child(body)
                    .children(support),
            )
            .into_any_element()
    }

    /// Idle handling in its own calm card: the live state, the stages ahead,
    /// the switch and the actions.
    fn idle_section(
        &mut self,
        cfg: &ShellConfig,
        p: &MandaraPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = st(cx);
        let status = s.status.clone();
        let message = s.message.clone();
        let enabled = cfg.idle.enabled;
        let get = |k: &str| {
            status
                .as_ref()
                .and_then(|r| r.as_ref().ok())
                .and_then(|v| v.get(k))
                .cloned()
                .unwrap_or(Value::Null)
        };
        let idle_for = get("idle_for_s").as_u64();
        let inhibited: Vec<String> = get("inhibited_by")
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let keep_awake = inhibited.iter().any(|i| i == "keep-awake");
        let shell_down = status.as_ref().is_some_and(Result::is_err);
        let (glyph, title) = match (&status, enabled) {
            (Some(Err(_)), _) => ("alert", t("Mandara Shell isn't running").to_string()),
            (_, false) => ("moon", t("Idle handling is off").to_string()),
            _ if keep_awake => ("coffee", t("Kept awake").to_string()),
            _ if inhibited.iter().any(|i| i == "media") => {
                ("music", t("Awake while media plays").to_string())
            }
            _ => match idle_for {
                Some(secs) => (
                    "moon",
                    tf("Idle for {time}", &[("time", &clock_label(secs))]),
                ),
                None => ("sun", t("Active").to_string()),
            },
        };
        // One accent in the card: the state seat, with the switch as its
        // one control.
        let accent = if shell_down {
            p.urgent_coral
        } else if enabled {
            p.primary
        } else {
            p.on_surface_variant
        };
        let detail = (!enabled).then(|| t("Turn it on to fade, lock, turn the screens off and sleep after the times below. Leave it off if hypridle or swayidle handles this."));
        let caps = get("capabilities");
        let cap = |k: &str| caps.get(k).and_then(Value::as_bool).unwrap_or(false);
        let capabilities = (!shell_down && enabled && caps.is_object()).then(|| {
            div()
                .row()
                .flex_wrap()
                .items_center()
                .gap(px(SPACE_12_PX))
                .child(grouped::status(
                    if cap("idle_notify") {
                        t("Idle detection ✓")
                    } else {
                        t("No idle detection")
                    },
                    if cap("idle_notify") {
                        p.success_emerald
                    } else {
                        p.urgent_coral
                    },
                    p,
                ))
                .child(grouped::status(
                    if cap("output_power") {
                        t("Screen power ✓")
                    } else {
                        t("Screens via compositor")
                    },
                    if cap("output_power") {
                        p.success_emerald
                    } else {
                        p.warning_amber
                    },
                    p,
                ))
        });
        let toggle = div()
            .row()
            .flex_col()
            .cross_end()
            .gap(px(SPACE_3_PX))
            .child(switch_target("idle-enabled", enabled, p, move |cx| {
                update_config(cx, move |c| c.idle.enabled = !enabled)
            }))
            .child(
                div()
                    .text_size(px(TEXT_11_PX))
                    .text_color(p.on_surface_variant.hsla())
                    .child(t("Mandara handles idle")),
            );
        let head = div()
            .row()
            .items_center()
            .gap(px(SPACE_12_PX))
            .child(
                div()
                    .flex_none()
                    .size(px(CONTROL_SEAT_PX))
                    .rounded(px(SHAPE_LG_PX))
                    .bg(accent.with_alpha(ALPHA_16).hsla())
                    .row()
                    .items_center()
                    .justify_center()
                    .child(icon(glyph, ICON_22_PX, accent)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_3_PX))
                    .child(
                        div()
                            .text_size(px(TEXT_18_PX))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.on_surface.hsla())
                            .child(title),
                    )
                    .when_some(detail, |el, d| {
                        el.child(
                            div()
                                .max_w(px(TEXT_MEASURE_PX))
                                .text_size(px(TEXT_12_5_PX))
                                .line_height(px(LEADING_17_PX))
                                .text_color(p.on_surface_variant.hsla())
                                .child(mandara_ui::bidi::paragraph(d)),
                        )
                    }),
            )
            .child(toggle);
        let timeline = if enabled {
            self.timeline(&get("stages"), idle_for, p)
        } else {
            None
        };
        let actions = div()
            .w_full()
            .rounded(px(SHAPE_LG_PX))
            // A whisper of the card's accent, so the tonal buttons on it
            // keep their own step.
            .bg(p.primary.with_alpha(ALPHA_6).hsla())
            .p(px(SPACE_12_PX))
            .row()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_8_PX))
            .child(
                button("idle-preview", "sun", t("Preview the fade"), false, p).on_click(
                    cx.listener(|_, _: &ClickEvent, _, cx| {
                        Self::power_command(
                            &["idle", "fade-preview"],
                            tk("Fading — move the mouse to end it"),
                            cx,
                        )
                    }),
                ),
            )
            .child(if keep_awake {
                button("idle-awake", "coffee", t("Stop keeping awake"), true, p).on_click(
                    cx.listener(|_, _: &ClickEvent, _, cx| {
                        Self::power_command(
                            &["idle", "keep-awake", "0"],
                            tk("Idle stages are back on"),
                            cx,
                        )
                    }),
                )
            } else {
                button(
                    "idle-awake",
                    "coffee",
                    t("Keep awake for an hour"),
                    false,
                    p,
                )
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                    Self::power_command(
                        &["idle", "keep-awake", KEEP_AWAKE_MIN],
                        tk("Kept awake for an hour"),
                        cx,
                    )
                }))
            })
            .when_some(message, |el, (text, ok)| {
                el.child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(SPACE_6_PX))
                        .text_size(px(TEXT_12_PX))
                        .text_color(if ok {
                            p.on_surface_variant.hsla()
                        } else {
                            p.urgent_coral.hsla()
                        })
                        .child(icon(
                            if ok { "check" } else { "alert" },
                            ICON_13_PX,
                            if ok {
                                p.success_emerald
                            } else {
                                p.urgent_coral
                            },
                        ))
                        .child(text),
                )
            });
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .child(eyebrow(t("Idle"), p))
            .child(
                card(p)
                    .gap(px(SPACE_16_PX))
                    .child(head)
                    .when_some(capabilities, |el, caps| el.child(caps))
                    .when_some(timeline, |el, tl| el.child(tl))
                    .child(actions),
            )
            .into_any_element()
    }

    /// The stages ahead: one marker per stage on a proportional track, the
    /// time already idle as the fill, the next stage's remaining time stated
    /// once, and a wrapping legend so labels never overlap. Time runs left to
    /// right in every language, so the track keeps physical offsets.
    fn timeline(
        &self,
        stages: &Value,
        idle_for: Option<u64>,
        p: &MandaraPalette,
    ) -> Option<AnyElement> {
        let stages: Vec<(&'static str, u64, u64)> = stages
            .as_array()?
            .iter()
            // The fade is the transition into locking and the locked
            // screen-off is a second copy of screens off: neither is a
            // stage you wait in.
            .filter(|s| {
                !matches!(
                    s.get("stage").and_then(Value::as_str),
                    Some("fade" | "locked-screens-off")
                )
            })
            .filter_map(|s| {
                Some((
                    stage_label(s.get("stage")?),
                    s.get("after_s")?.as_u64()?,
                    s.get("in_s")?.as_u64()?,
                ))
            })
            .collect();
        let end = stages.iter().map(|s| s.1).max().filter(|e| *e > 0)?;
        let now = idle_for.unwrap_or(0).min(end);
        let next = stages.iter().position(|(_, _, in_s)| *in_s > 0);
        let rail_y = (MARK_SEAT_PX - TRACK_H_PX) / 2.0;
        let mut track = div()
            .relative()
            .w_full()
            .h(px(MARK_SEAT_PX))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(rail_y))
                    .h(px(TRACK_H_PX))
                    .rounded_full()
                    .bg(p.on_surface.with_alpha(ALPHA_12).hsla()),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(rail_y))
                    .h(px(TRACK_H_PX))
                    .w(gpui::relative(now as f32 / end as f32))
                    .rounded_full()
                    .bg(p.primary.hsla()),
            );
        for (i, (_, after, in_s)) in stages.iter().enumerate() {
            let passed = *in_s == 0 && idle_for.is_some();
            let is_next = next == Some(i);
            let at = (*after as f32 / end as f32).clamp(0.0, 1.0);
            track = track.child(
                div()
                    .absolute()
                    .left(gpui::relative(at))
                    .ml(px(-MARK_SEAT_PX / 2.0))
                    .top_0()
                    .size(px(MARK_SEAT_PX))
                    .rounded_full()
                    .when(is_next, |el| el.bg(p.primary.with_alpha(ALPHA_16).hsla()))
                    .row()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(px(MARK_DOT_PX))
                            .rounded_full()
                            .border_2()
                            .border_color(p.primary.hsla())
                            .bg(if passed || is_next {
                                p.primary.hsla()
                            } else {
                                p.surface_container_high.hsla()
                            }),
                    ),
            );
        }
        let next_line = next
            .and_then(|i| stages.get(i))
            .copied()
            .map(|(label, _, in_s)| {
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_8_PX))
                    .child(
                        div()
                            .text_size(px(TEXT_11_PX))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.primary.hsla())
                            .child(t("Coming up")),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT_12_PX))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.on_surface.hsla())
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT_12_PX))
                            .font_features(mandara_ui::fonts::tabular_nums())
                            .text_color(p.on_surface_variant.hsla())
                            .child(duration_label(u32::try_from(in_s).unwrap_or(u32::MAX))),
                    )
            });
        // The legend follows the track (a chart stays left to right), so its
        // items keep the stages' order in every language.
        let mut legend = div()
            .ltr_row()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_12_PX));
        for (i, (label, after, in_s)) in stages.iter().enumerate() {
            let passed = *in_s == 0 && idle_for.is_some();
            let is_next = next == Some(i);
            legend = legend.child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_6_PX))
                    .child(div().size(px(DIM_6_PX)).flex_none().rounded_full().bg(
                        if passed || is_next {
                            p.primary.hsla()
                        } else {
                            p.on_surface_variant.with_alpha(ALPHA_40).hsla()
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(TEXT_11_PX))
                            .when(is_next, |el| el.font_weight(FontWeight::SEMIBOLD))
                            .text_color(if is_next {
                                p.primary.hsla()
                            } else {
                                p.on_surface_variant.hsla()
                            })
                            .child(*label),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT_11_PX))
                            .font_features(mandara_ui::fonts::tabular_nums())
                            .text_color(p.on_surface_variant.hsla())
                            .child(duration_label(u32::try_from(*after).unwrap_or(u32::MAX))),
                    ),
            );
        }
        Some(
            div()
                .w_full()
                .row()
                .flex_col()
                .gap(px(SPACE_8_PX))
                .when_some(next_line, |el, line| el.child(line))
                .child(track)
                .child(legend)
                .into_any_element(),
        )
    }

    fn idle_timeouts(
        &mut self,
        cfg: &ShellConfig,
        p: &MandaraPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let side = |battery: bool, t_: IdleTimeouts, cx: &mut Context<Self>| {
            let row = |stage: &'static str,
                       label: &'static str,
                       current: u32,
                       set: fn(&mut IdleTimeouts, u32),
                       cx: &mut Context<Self>| {
                let mut chips = div().row().flex_wrap().gap(px(SPACE_4_PX));
                let mut choices = TIMEOUT_CHOICES_S.to_vec();
                if !choices.contains(&current) {
                    choices.push(current);
                    choices.sort_unstable();
                }
                for secs in choices {
                    let id = SharedString::from(format!(
                        "idle-{}-{stage}-{secs}",
                        if battery { "bat" } else { "ac" }
                    ));
                    chips =
                        chips.child(chip(id, duration_label(secs), secs == current, p).on_click(
                            cx.listener(move |_, _: &ClickEvent, _, cx| {
                                update_config(cx, move |c| {
                                    set(
                                        if battery {
                                            &mut c.idle.battery
                                        } else {
                                            &mut c.idle.ac
                                        },
                                        secs,
                                    )
                                });
                            }),
                        ));
                }
                div()
                    .row()
                    .flex_col()
                    .gap(px(SPACE_6_PX))
                    .child(
                        div()
                            .text_size(px(TEXT_12_5_PX))
                            .font_weight(FontWeight::MEDIUM)
                            .child(mandara_ui::bidi::paragraph(tr(label))),
                    )
                    .child(chips)
            };
            let lock = row("lock", tk("Lock after"), t_.lock_s, |t, v| t.lock_s = v, cx);
            let screens = match registry::screen_off_locked() {
                None => row(
                    "screens",
                    tk("Turn screens off after"),
                    t_.screen_off_s,
                    |t, v| t.screen_off_s = v,
                    cx,
                ),
                Some(reason) => div()
                    .row()
                    .flex_col()
                    .gap(px(SPACE_6_PX))
                    .child(
                        div()
                            .text_size(px(TEXT_12_5_PX))
                            .font_weight(FontWeight::MEDIUM)
                            .child(mandara_ui::bidi::paragraph(t("Turn screens off after"))),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT_11_5_PX))
                            .text_color(p.on_surface_variant.hsla())
                            .child(mandara_ui::bidi::paragraph(tr(reason))),
                    ),
            };
            let sleep = row(
                "sleep",
                tk("Sleep after"),
                t_.suspend_s,
                |t, v| t.suspend_s = v,
                cx,
            );
            card(p)
                .flex_1()
                .gap(px(SPACE_14_PX))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(SPACE_12_PX))
                        .child(
                            div()
                                .flex_none()
                                .size(px(CONTROL_SEAT_PX))
                                .rounded_full()
                                .bg(if battery {
                                    p.primary_container.hsla()
                                } else {
                                    p.surface_container_high.hsla()
                                })
                                .row()
                                .items_center()
                                .justify_center()
                                .child(icon(
                                    if battery { "battery" } else { "plug" },
                                    ICON_17_PX,
                                    p.primary,
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(TEXT_15_PX))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(if battery {
                                    t("On battery")
                                } else {
                                    t("On mains power")
                                }),
                        ),
                )
                .child(lock)
                .child(screens)
                .child(sleep)
        };
        let ac = side(false, cfg.idle.ac, cx);
        let bat = side(true, cfg.idle.battery, cx);
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .child(section_title("timer", t("Timeouts"), p))
            .child(super::grid::pair(
                self.page.column_w,
                TIMEOUT_CARD_MIN_W_PX,
                SPACE_14_PX,
                ac,
                bat,
            ))
            .into_any_element()
    }

    fn idle_behaviors(
        &mut self,
        cfg: &ShellConfig,
        p: &MandaraPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut list = div().row().flex_col().gap(px(SPACE_10_PX));
        for (i, b) in cfg.idle.behaviors.iter().enumerate() {
            let name = self.list_field(
                format!("idle-b-{i}-name"),
                &b.name,
                t("Name"),
                Rc::new(move |c, v| {
                    if let Some(b) = c.idle.behaviors.get_mut(i) {
                        b.name = v
                    }
                }),
                cx,
            );
            let after = self.list_field(
                format!("idle-b-{i}-after"),
                &b.timeout_s.to_string(),
                t("seconds"),
                Rc::new(move |c, v| {
                    if let (Some(b), Ok(n)) = (c.idle.behaviors.get_mut(i), v.trim().parse::<u32>())
                    {
                        b.timeout_s = n;
                    }
                }),
                cx,
            );
            let command = self.list_field(
                format!("idle-b-{i}-cmd"),
                &b.command,
                t("command, e.g. brightnessctl set 10%"),
                Rc::new(move |c, v| {
                    if let Some(b) = c.idle.behaviors.get_mut(i) {
                        b.command = v
                    }
                }),
                cx,
            );
            let resume = self.list_field(
                format!("idle-b-{i}-resume"),
                &b.resume_command,
                t("on return (optional), e.g. brightnessctl -r"),
                Rc::new(move |c, v| {
                    if let Some(b) = c.idle.behaviors.get_mut(i) {
                        b.resume_command = v
                    }
                }),
                cx,
            );
            let mut sources = div().row().flex_wrap().gap(px(SPACE_4_PX));
            for (src, label) in [
                (PowerSource::Any, tk("Always")),
                (PowerSource::Ac, tk("Mains")),
                (PowerSource::Battery, tk("Battery")),
            ] {
                sources = sources.child(
                    chip(
                        SharedString::from(format!("idle-b-{i}-src-{label}")),
                        tr(label),
                        b.power == src,
                        p,
                    )
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        update_config(cx, move |c| {
                            if let Some(b) = c.idle.behaviors.get_mut(i) {
                                b.power = src;
                            }
                        })
                    })),
                );
            }
            let on = b.enabled;
            list = list.child(
                div()
                    .rounded(px(SHAPE_LG_PX))
                    .bg(p.surface_container_low.hsla())
                    .p(px(SPACE_16_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_12_PX))
                    .child(
                        div()
                            .row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(SPACE_10_PX))
                            .child(switch_target(
                                SharedString::from(format!("idle-b-{i}-on")),
                                on,
                                p,
                                move |cx| {
                                    update_config(cx, move |c| {
                                        if let Some(b) = c.idle.behaviors.get_mut(i) {
                                            b.enabled = !on;
                                        }
                                    })
                                },
                            ))
                            .child(div().w(px(DIM_180_PX)).child(name))
                            .child(
                                div()
                                    .row()
                                    .items_center()
                                    .gap(px(SPACE_6_PX))
                                    .child(
                                        div()
                                            .text_size(px(TEXT_12_PX))
                                            .text_color(p.on_surface_variant.hsla())
                                            .child(t("after")),
                                    )
                                    .child(div().w(px(DIM_76_PX)).child(after))
                                    .child(
                                        div()
                                            .text_size(px(TEXT_12_PX))
                                            .text_color(p.on_surface_variant.hsla())
                                            .child(t("s idle")),
                                    ),
                            )
                            .child(sources)
                            .child(div().flex_1())
                            .child(
                                delete_button(SharedString::from(format!("idle-b-{i}-del")), p)
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.list_fields.clear();
                                        update_config(cx, move |c| {
                                            if i < c.idle.behaviors.len() {
                                                c.idle.behaviors.remove(i);
                                            }
                                        });
                                    })),
                            ),
                    )
                    .child(command)
                    .child(resume),
            );
        }
        list = list.child(div().row().child(
            add_button("idle-b-add", t("Add an idle command"), p).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.list_fields.clear();
                    update_config(cx, |c| {
                        c.idle.behaviors.push(IdleBehavior {
                            name: t("Dim the keyboard").into(),
                            timeout_s: 120,
                            command: "brightnessctl --device='*::kbd_backlight' set 0".into(),
                            resume_command: "brightnessctl --device='*::kbd_backlight' -r".into(),
                            ..Default::default()
                        })
                    });
                },
            )),
        ));
        let count = cfg.idle.behaviors.len();
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .child(section_title("coffee", t("Your idle commands"), p).when(count > 0, |el| el.child(expressive::badge(count.to_string(), p.primary_container, p.primary))))
            .child(help(
                t("Run anything after some idle time, and something else when you're back. Commands run directly, without a shell — write sh -c '…' for pipes."),
                p,
            ))
            .child(list)
            .into_any_element()
    }

    fn session_menu_editor(
        &mut self,
        cfg: &ShellConfig,
        p: &MandaraPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entries = cfg.session_menu.entries.clone();
        let n = entries.len();
        let boot = st(cx).boot.clone();
        let mut list = div().row().flex_col();
        for (i, e) in entries.iter().enumerate() {
            let label = self.list_field(
                format!("menu-{i}-label"),
                &e.label,
                kind_label(e.kind),
                Rc::new(move |c, v| {
                    if let Some(e) = c.session_menu.entries.get_mut(i) {
                        e.label = v
                    }
                }),
                cx,
            );
            let on = e.enabled;
            let arrow = |id: String,
                         glyph: &'static str,
                         enabled: bool,
                         to: usize,
                         cx: &mut Context<Self>| {
                let el = icon_control(
                    SharedString::from(id),
                    glyph,
                    p.on_surface_variant,
                    p.on_surface.with_alpha(ALPHA_8),
                );
                if enabled {
                    el.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.list_fields.clear();
                        update_config(cx, move |c| {
                            if i < c.session_menu.entries.len() && to < c.session_menu.entries.len()
                            {
                                c.session_menu.entries.swap(i, to);
                            }
                        });
                    }))
                } else {
                    el.opacity(ALPHA_30)
                }
            };
            let up = arrow(
                format!("menu-{i}-up"),
                "arrow-up",
                i > 0,
                i.saturating_sub(1),
                cx,
            );
            let down = arrow(format!("menu-{i}-down"), "arrow-down", i + 1 < n, i + 1, cx);
            let removable = matches!(
                e.kind,
                SessionEntryKind::Custom | SessionEntryKind::BootEntry
            );
            let head = div()
                .w_full()
                .min_h(px(GROUP_ROW_MIN_H_PX))
                .px(px(GROUP_ROW_PAD_X_PX))
                .py(px(GROUP_ROW_PAD_Y_PX))
                .row()
                .flex_wrap()
                .items_center()
                .gap(px(SPACE_8_PX))
                .child(div().row().gap(px(SPACE_3_PX)).child(up).child(down))
                .child(
                    div()
                        .size(px(DIM_36_PX))
                        .flex_none()
                        .rounded(px(SHAPE_SM_PX))
                        .bg(if e.kind.is_destructive() {
                            p.urgent_coral.with_alpha(ALPHA_14).hsla()
                        } else {
                            p.primary.with_alpha(ALPHA_14).hsla()
                        })
                        .row()
                        .items_center()
                        .justify_center()
                        .child(any_icon(
                            &entry_icon(e),
                            ICON_17_PX,
                            if e.kind.is_destructive() {
                                p.urgent_coral
                            } else {
                                p.primary
                            },
                        )),
                )
                .child(div().flex_1().min_w(px(DIM_120_PX)).child(label))
                // Renamed entries keep showing what they do.
                .when(!e.label.trim().is_empty(), |el| {
                    el.child(badge(tr(kind_label(e.kind)), p.on_surface_variant))
                })
                .child(switch_target(
                    SharedString::from(format!("menu-{i}-on")),
                    on,
                    p,
                    move |cx| {
                        update_config(cx, move |c| {
                            if let Some(e) = c.session_menu.entries.get_mut(i) {
                                e.enabled = !on;
                            }
                        })
                    },
                ))
                .when(removable, |el| {
                    el.child(
                        delete_button(SharedString::from(format!("menu-{i}-del")), p).on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.list_fields.clear();
                                update_config(cx, move |c| {
                                    if i < c.session_menu.entries.len() {
                                        c.session_menu.entries.remove(i);
                                    }
                                });
                            }),
                        ),
                    )
                });
            let extra = if e.kind == SessionEntryKind::Custom {
                let command = self.list_field(
                    format!("menu-{i}-cmd"),
                    &e.command,
                    t("command, e.g. systemctl --user restart pipewire"),
                    Rc::new(move |c, v| {
                        if let Some(e) = c.session_menu.entries.get_mut(i) {
                            e.command = v
                        }
                    }),
                    cx,
                );
                Some(
                    div()
                        .w_full()
                        .px(px(GROUP_ROW_PAD_X_PX))
                        .pb(px(GROUP_ROW_PAD_Y_PX))
                        .child(command)
                        .into_any_element(),
                )
            } else if e.kind == SessionEntryKind::BootEntry {
                let field = self.list_field(
                    format!("menu-{i}-boot"),
                    &e.boot_entry,
                    t("boot entry id, e.g. windows.conf"),
                    Rc::new(move |c, v| {
                        if let Some(e) = c.session_menu.entries.get_mut(i) {
                            e.boot_entry = v.trim().to_string()
                        }
                    }),
                    cx,
                );
                let mut options = div().row().flex_wrap().gap(px(SPACE_4_PX));
                for id in boot
                    .as_ref()
                    .map(|b| b.boot_entries.clone())
                    .unwrap_or_default()
                {
                    let active = id == e.boot_entry;
                    let pick = id.clone();
                    options = options.child(
                        chip(
                            SharedString::from(format!("menu-{i}-boot-{id}")),
                            id.clone(),
                            active,
                            p,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.list_fields.clear();
                                let pick = pick.clone();
                                update_config(cx, move |c| {
                                    if let Some(e) = c.session_menu.entries.get_mut(i) {
                                        e.boot_entry = pick;
                                    }
                                });
                            },
                        )),
                    );
                }
                Some(
                    div()
                        .w_full()
                        .px(px(GROUP_ROW_PAD_X_PX))
                        .pb(px(GROUP_ROW_PAD_Y_PX))
                        .row()
                        .flex_col()
                        .gap(px(SPACE_8_PX))
                        .child(field)
                        .child(options)
                        .into_any_element(),
                )
            } else {
                None
            };
            list = list.child(div().row().flex_col().child(head).children(extra));
        }
        let list = (!entries.is_empty()).then(|| grouped_surface(list, p));
        let firmware = boot
            .as_ref()
            .map(|b| b.firmware.clone())
            .unwrap_or_default();
        let entries_supported = boot.as_ref().is_some_and(|b| !b.boot_entries.is_empty());
        let adds = div()
            .row()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_8_PX))
            .child(
                add_button("menu-add-cmd", t("Add a command"), p).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.list_fields.clear();
                        update_config(cx, |c| {
                            c.session_menu.entries.push(SessionEntry {
                                kind: SessionEntryKind::Custom,
                                enabled: true,
                                label: t("My command").into(),
                                ..Default::default()
                            })
                        });
                    },
                )),
            )
            .when(entries_supported, |el| {
                el.child(
                    add_button("menu-add-boot", t("Add a boot entry"), p).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.list_fields.clear();
                            update_config(cx, |c| {
                                c.session_menu
                                    .entries
                                    .push(SessionEntry::new(SessionEntryKind::BootEntry, true))
                            });
                        },
                    )),
                )
            })
            .child(
                div()
                    .row()
                    .items_center()
                    .text_size(px(TEXT_12_PX))
                    .text_color(p.on_surface_variant.hsla())
                    .child(match firmware.as_str() {
                        "yes" | "challenge" => {
                            t("Firmware setup restarts are supported here").to_string()
                        }
                        "" => String::new(),
                        _ => t("This machine can't restart into the firmware setup").to_string(),
                    }),
            );
        let preview = self.menu_preview(cfg, p);
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .child(section_title("power", t("Menu entries"), p).when(n > 0, |el| el.child(expressive::badge(n.to_string(), p.primary_container, p.primary))))
            .child(help(t("Choose what the power menu offers and in which order. Built-in entries can be hidden or renamed; your own commands and boot entries can be removed."), p))
            .child(preview)
            .when_some(list, |el, l| el.child(l))
            .child(adds)
            .into_any_element()
    }

    /// A miniature of the menu as it will open.
    fn menu_preview(&self, cfg: &ShellConfig, p: &MandaraPalette) -> AnyElement {
        let menu = &cfg.session_menu;
        let visible: Vec<&SessionEntry> = menu.visible().collect();
        let tiles = visible.iter().enumerate().map(|(i, e)| {
            let selected = e.kind.id() == menu.default_action;
            let (bg, fg) = if selected {
                if e.kind.is_destructive() {
                    (p.urgent_coral, p.on_primary)
                } else {
                    (p.primary, p.on_primary)
                }
            } else {
                (p.surface_container_high, p.on_surface)
            };
            div()
                .relative()
                .size(px(MINI_TILE_PX))
                .flex_none()
                .rounded(px(RADIUS_10_PX))
                .bg(bg.hsla())
                .row()
                .items_center()
                .justify_center()
                .child(any_icon(&entry_icon(e), MINI_ICON_PX, fg))
                .when(menu.show_shortcuts && i < 9, |el| {
                    el.child(
                        div()
                            .absolute()
                            .top(px(1.0))
                            .inset_end(px(SPACE_3_PX))
                            .text_size(px(TEXT_9_5_PX))
                            .text_color(fg.with_alpha(ALPHA_70).hsla())
                            .child((i + 1).to_string()),
                    )
                })
        });
        // Poster: separated pill rows — tonal for the everyday kinds,
        // outlined and shorter for the rest, the default entry filled.
        let poster_rows: Vec<_> = visible
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let selected = e.kind.id() == menu.default_action;
                let everyday = matches!(e.kind, SessionEntryKind::Lock | SessionEntryKind::Suspend | SessionEntryKind::Logout | SessionEntryKind::Reboot | SessionEntryKind::Shutdown);
                let (bg, fg, edge) = if selected {
                    (p.primary, p.on_primary, p.primary.with_alpha(0.0))
                } else if everyday {
                    (p.surface_container_high, p.on_surface, p.surface_container_high.with_alpha(0.0))
                } else {
                    (p.surface_container_low.with_alpha(0.0), p.on_surface_variant, p.outline)
                };
                div()
                    .w(px(MINI_POSTER_ROW_W_PX))
                    .h(px(if everyday { MINI_POSTER_ROW_H_PX } else { MINI_POSTER_ROW_SMALL_H_PX }))
                    .flex_none()
                    .px(px(SPACE_6_PX))
                    .rounded_full()
                    .bg(bg.hsla())
                    .border_1()
                    .border_color(edge.hsla())
                    .row()
                    .items_center()
                    .gap(px(SPACE_4_PX))
                    .child(any_icon(&entry_icon(e), MINI_POSTER_ICON_PX, fg))
                    .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(TEXT_12_PX)).font_weight(FontWeight::MEDIUM).text_color(fg.hsla()).child(entry_label(e)))
                    .when(menu.show_shortcuts && i < 9, |el| el.child(div().text_size(px(TEXT_11_PX)).text_color(fg.hsla()).child((i + 1).to_string())))
            })
            .collect();
        let grid = menu.style == SessionMenuStyle::Grid;
        let cards = menu.style == SessionMenuStyle::Cards;
        let poster = menu.style == SessionMenuStyle::Poster;
        let cols = usize::from(menu.grid_columns).clamp(1, visible.len().max(1));
        // Cards: separate tiles with wider gaps, up to five to a line.
        let per_line = visible.len().clamp(1, MINI_CARDS_PER_LINE);
        let line_px = |count: usize| count as f32 * (MINI_TILE_PX + SPACE_10_PX) - SPACE_10_PX;
        let body = match menu.style {
            SessionMenuStyle::Grid => div()
                .w(px(cols as f32 * (MINI_TILE_PX + SPACE_6_PX)))
                .row()
                .flex_wrap()
                .gap(px(SPACE_6_PX))
                .children(tiles),
            SessionMenuStyle::Cards if menu.cards_layout == SessionCardsLayout::Row => div()
                .w(px(line_px(per_line)))
                .row()
                .flex_wrap()
                .justify_center()
                .gap(px(SPACE_10_PX))
                .children(tiles),
            SessionMenuStyle::Cards => div()
                .h(px(line_px(per_line)))
                .row()
                .flex_col()
                .flex_wrap()
                .justify_center()
                .gap(px(SPACE_10_PX))
                .children(tiles),
            SessionMenuStyle::Dock => div().row().flex_col().gap(px(SPACE_6_PX)).children(tiles),
            SessionMenuStyle::Poster => div().row().flex_col().gap(px(SPACE_6_PX)).children(poster_rows),
        };
        let hint = match visible.iter().find(|e| e.kind.id() == menu.default_action) {
            Some(e) => tf("Opens on “{entry}”", &[("entry", &entry_label(e))]),
            None => t("Opens on the first entry").to_string(),
        };
        let title = if grid {
            t("Grid").to_string()
        } else if cards {
            let layout = registry::MENU_CARD_LAYOUTS
                .iter()
                .find(|(id, _)| *id == menu.cards_layout.id())
                .map_or("", |(_, label)| t(label));
            format!("{} · {layout}", t("Cards"))
        } else if poster {
            t("Poster").to_string()
        } else {
            let position = registry::MENU_POSITIONS
                .iter()
                .find(|(id, _)| *id == menu.position.id())
                .map_or("", |(_, label)| t(label));
            format!("{} · {position}", t("Edge dock"))
        };
        let place = (menu.style == SessionMenuStyle::Dock)
            .then(|| position_note(cfg, menu.position))
            .flatten();
        div()
            .rounded(px(SHAPE_LG_PX))
            .bg(p.surface_container_low.hsla())
            .p(px(SPACE_16_PX))
            .row()
            .items_center()
            .gap(px(SPACE_18_PX))
            .when(self.stack_rows, |el| el.flex_col().cross_start())
            .child(
                div()
                    .p(px(SPACE_10_PX))
                    .rounded(px(RADIUS_16_PX))
                    .bg(p.surface_dim.hsla())
                    .child(body),
            )
            .child(
                div()
                    .row()
                    .flex_col()
                    .gap(px(SPACE_4_PX))
                    .child(
                        div()
                            .text_size(px(TEXT_13_PX))
                            .font_weight(FontWeight::MEDIUM)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT_12_PX))
                            .text_color(p.on_surface_variant.hsla())
                            .child(hint),
                    )
                    .when_some(place, |el, note| {
                        el.child(
                            div()
                                .text_size(px(TEXT_12_PX))
                                .text_color(p.on_surface_variant.hsla())
                                .child(t(note)),
                        )
                    })
                    .when(menu.hold_to_confirm, |el| {
                        el.child(
                            div()
                                .text_size(px(TEXT_12_PX))
                                .text_color(p.on_surface_variant.hsla())
                                .child(tf(
                                    "Hold {ms} ms to log out, restart or shut down",
                                    &[("ms", &menu.hold_ms)],
                                )),
                        )
                    }),
            )
            .into_any_element()
    }

    fn hooks_editor(
        &mut self,
        cfg: &ShellConfig,
        p: &MandaraPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let picking = st(cx).picking_event;
        let history = st(cx).hooks.clone();
        let mono = mandara_ui::fonts::fonts(cx).mono.clone();
        let mut list = div().row().flex_col().gap(px(SPACE_10_PX));
        for (i, rule) in cfg.hooks.rules.iter().enumerate() {
            let snap = super::fold::touch(cx, &format!("power/hook-{i}"), picking == Some(i));
            let command = self.list_field(
                format!("hook-{i}-cmd"),
                &rule.command,
                t("command — e.g. notify-send Locked, mandara:theme mode dark or skill:Focus"),
                Rc::new(move |c, v| {
                    if let Some(r) = c.hooks.rules.get_mut(i) {
                        r.command = v
                    }
                }),
                cx,
            );
            let on = rule.enabled;
            let event = rule.event;
            list = list.child(
                div()
                    .rounded(px(SHAPE_LG_PX))
                    .bg(p.surface_container_low.hsla())
                    .p(px(SPACE_16_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_12_PX))
                    .child(
                        div()
                            .row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(SPACE_10_PX))
                            .child(switch_target(
                                SharedString::from(format!("hook-{i}-on")),
                                on,
                                p,
                                move |cx| {
                                    update_config(cx, move |c| {
                                        if let Some(r) = c.hooks.rules.get_mut(i) {
                                            r.enabled = !on;
                                        }
                                    })
                                },
                            ))
                            .child(
                                div()
                                    .text_size(px(TEXT_12_PX))
                                    .text_color(p.on_surface_variant.hsla())
                                    .child(t("When")),
                            )
                            .child(
                                chip(
                                    SharedString::from(format!("hook-{i}-event")),
                                    event.id(),
                                    picking == Some(i),
                                    p,
                                )
                                .child(icon(
                                    mandara_ui::bidi::dir_icon("chevron-right"),
                                    ICON_11_PX,
                                    p.on_surface_variant,
                                ))
                                .on_click(cx.listener(
                                    move |_, _: &ClickEvent, _, cx| {
                                        let s = st(cx);
                                        s.picking_event = if s.picking_event == Some(i) {
                                            None
                                        } else {
                                            Some(i)
                                        };
                                        cx.notify();
                                    },
                                )),
                            )
                            .when(event.blocks(), |el| {
                                el.child(badge(t("waits for it"), p.tertiary))
                            })
                            .child(div().flex_1())
                            .child(
                                button(
                                    SharedString::from(format!("hook-{i}-test")),
                                    "play",
                                    t("Test"),
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(
                                    move |_, _: &ClickEvent, _, cx| {
                                        // This row's rule only, even while it's switched off.
                                        let index = i.to_string();
                                        Self::power_command(
                                            &["hooks", "test", event.id(), &index],
                                            tk("Hook ran — see recent runs"),
                                            cx,
                                        );
                                        st(cx).hooks_at = None;
                                    },
                                )),
                            )
                            .child(
                                delete_button(SharedString::from(format!("hook-{i}-del")), p)
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.list_fields.clear();
                                        st(cx).picking_event = None;
                                        update_config(cx, move |c| {
                                            if i < c.hooks.rules.len() {
                                                c.hooks.rules.remove(i);
                                            }
                                        });
                                    })),
                            ),
                    )
                    .children(snap.shows().then(|| super::fold::wrap_body(&snap, self.event_picker(i, event, p, cx))).flatten())
                    .child(command),
            );
        }
        list = list.child(
            div().row().child(
                add_button("hook-add", t("Add a hook"), p).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| {
                        this.list_fields.clear();
                        update_config(cx, |c| {
                            c.hooks.rules.push(HookRule {
                                event: HookEvent::Locked,
                                command: "notify-send Mandara Locked".into(),
                                ..Default::default()
                            })
                        });
                        // Open the new rule's event picker right away.
                        let len = mandara_ui::state::config(cx)
                            .read(cx)
                            .get()
                            .hooks
                            .rules
                            .len();
                        st(cx).picking_event = len.checked_sub(1);
                    },
                )),
            ),
        );

        // After app themes are written: one command per template.
        let mut template_rows: Vec<AnyElement> = Vec::new();
        for (key, command) in cfg.hooks.template_post.clone() {
            let k = key.clone();
            let field = self.list_field(
                format!("tpl-{key}"),
                &command,
                t("command, e.g. pkill -USR1 kitty"),
                Rc::new(move |c, v| {
                    c.hooks.template_post.insert(k.clone(), v);
                }),
                cx,
            );
            let k = key.clone();
            template_rows.push(
                div()
                    .w_full()
                    .min_h(px(GROUP_ROW_MIN_H_PX))
                    .px(px(GROUP_ROW_PAD_X_PX))
                    .py(px(GROUP_ROW_PAD_Y_PX))
                    .row()
                    .items_center()
                    .gap(px(SPACE_8_PX))
                    .child(
                        div()
                            .w(px(DIM_90_PX))
                            .flex_none()
                            .child(badge(key.clone(), p.primary)),
                    )
                    .child(div().flex_1().min_w(px(0.0)).child(field))
                    .child(
                        delete_button(SharedString::from(format!("tpl-{key}-del")), p).on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.list_fields.clear();
                                let k = k.clone();
                                update_config(cx, move |c| {
                                    c.hooks.template_post.remove(&k);
                                });
                            }),
                        ),
                    )
                    .into_any_element(),
            );
        }
        let mut unused = div().row().flex_wrap().gap(px(SPACE_4_PX));
        for key in hooks::TEMPLATE_KEYS
            .iter()
            .copied()
            .filter(|k| !cfg.hooks.template_post.contains_key(*k))
        {
            unused = unused.child(
                chip(SharedString::from(format!("tpl-add-{key}")), key, false, p)
                    .child(icon("plus", ICON_11_PX, p.primary))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.list_fields.clear();
                        update_config(cx, move |c| {
                            c.hooks.template_post.insert(key.to_string(), String::new());
                        });
                    })),
            );
        }
        let templates = div()
            .row()
            .flex_col()
            .gap(px(SPACE_8_PX))
            .child(subhead(t("After app themes are written"), p))
            .when(!template_rows.is_empty(), |el| {
                el.child(grouped::group(template_rows, false, p))
            })
            .child(unused);

        let runs: Vec<Value> = history
            .as_ref()
            .and_then(Value::as_array)
            .map(|a| a.iter().take(RECENT_RUNS).cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        let recent = (!runs.is_empty()).then(|| {
            let mut rows: Vec<AnyElement> = Vec::new();
            for r in runs {
                let ok = r.get("code").and_then(Value::as_i64) == Some(0);
                let timed_out = r.get("timed_out").and_then(Value::as_bool).unwrap_or(false);
                let (glyph, color, note) = if ok {
                    ("check", p.success_emerald, String::new())
                } else if timed_out {
                    ("timer", p.warning_amber, t("timed out").to_string())
                } else {
                    (
                        "alert",
                        p.urgent_coral,
                        r.get("error")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .unwrap_or_else(|| {
                                tf(
                                    "exit {code}",
                                    &[("code", &r.get("code").cloned().unwrap_or(Value::Null))],
                                )
                            }),
                    )
                };
                rows.push(
                    div()
                        .w_full()
                        .min_h(px(GROUP_ROW_MIN_H_PX))
                        .px(px(GROUP_ROW_PAD_X_PX))
                        .py(px(GROUP_ROW_PAD_Y_PX))
                        .row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(SPACE_10_PX))
                        .text_size(px(TEXT_12_PX))
                        .child(
                            div()
                                .size(px(DIM_28_PX))
                                .flex_none()
                                .rounded(px(SHAPE_SM_PX))
                                .bg(color.with_alpha(ALPHA_12).hsla())
                                .row()
                                .items_center()
                                .justify_center()
                                .child(icon(glyph, ICON_14_PX, color)),
                        )
                        .child(
                            div()
                                .w(px(DIM_150_PX))
                                .flex_none()
                                .text_color(p.on_surface_variant.hsla())
                                .child(
                                    r.get("event")
                                        .and_then(Value::as_str)
                                        .unwrap_or_default()
                                        .to_string(),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .font_family(mono.clone())
                                .child(
                                    r.get("command")
                                        .and_then(Value::as_str)
                                        .unwrap_or_default()
                                        .to_string(),
                                ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .font_features(mandara_ui::fonts::tabular_nums())
                                .text_color(p.on_surface_variant.hsla())
                                .child(format!(
                                    "{} ms",
                                    r.get("duration_ms").and_then(Value::as_u64).unwrap_or(0)
                                )),
                        )
                        .when(!note.is_empty(), |el| el.child(badge(note, color)))
                        .into_any_element(),
                );
            }
            div()
                .row()
                .flex_col()
                .gap(px(SPACE_8_PX))
                .child(subhead(t("Recent runs"), p))
                .child(grouped::group(rows, false, p))
        });

        let count = cfg.hooks.rules.len();
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .child(section_title("zap", t("Your hooks"), p).when(count > 0, |el| el.child(expressive::badge(count.to_string(), p.primary_container, p.primary))))
            .child(help(
                t("Run a command when something happens. Event details arrive as environment variables (MANDARA_EVENT, MANDARA_WALLPAPER, MANDARA_BATTERY_PERCENT…), never inside the command line. Before-logout, restart, shutdown and sleep hooks finish before the action."),
                p,
            ))
            .child(list)
            .child(templates)
            .when_some(recent, |el, r| el.child(r))
            .into_any_element()
    }

    fn event_picker(
        &mut self,
        i: usize,
        current: HookEvent,
        p: &MandaraPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut col = div()
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .p(px(SPACE_12_PX))
            .rounded(px(SHAPE_LG_PX))
            .bg(p.surface_container.hsla());
        for (group, events) in EVENT_GROUPS {
            let mut chips = div().row().flex_wrap().gap(px(SPACE_4_PX));
            for e in events.iter().copied() {
                chips = chips.child(
                    chip(
                        SharedString::from(format!("hook-{i}-pick-{}", e.id())),
                        e.id(),
                        e == current,
                        p,
                    )
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        st(cx).picking_event = None;
                        update_config(cx, move |c| {
                            if let Some(r) = c.hooks.rules.get_mut(i) {
                                r.event = e;
                            }
                        });
                    })),
                );
            }
            col = col.child(
                div()
                    .row()
                    .flex_col()
                    .gap(px(SPACE_4_PX))
                    .child(
                        div()
                            .text_size(px(TEXT_11_PX))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.on_surface_variant.hsla())
                            .child(mandara_ui::bidi::paragraph(tr(group))),
                    )
                    .child(chips),
            );
        }
        col.into_any_element()
    }
}

/// A section title with its glyph seat: the M3E header above a block.
fn section_title(glyph: &'static str, title: impl Into<SharedString>, p: &MandaraPalette) -> Div {
    div()
        .row()
        .items_center()
        .gap(px(SPACE_8_PX))
        .child(
            div()
                .flex_none()
                .size(px(TITLE_SEAT_PX))
                .rounded(px(SHAPE_SM_PX))
                .bg(p.primary_container.hsla())
                .row()
                .items_center()
                .justify_center()
                .child(icon(glyph, ICON_15_PX, p.primary)),
        )
        .child(group_title(title, p))
}

/// A section's help line, under its title and above its content.
fn help(text: impl Into<SharedString>, p: &MandaraPalette) -> Div {
    div()
        .px(px(SPACE_4_PX))
        .max_w(px(TEXT_MEASURE_PX))
        .text_size(px(TEXT_12_5_PX))
        .line_height(px(LEADING_17_PX))
        .text_color(p.on_surface_variant.hsla())
        .child(mandara_ui::bidi::paragraph(text))
}

/// A small heading inside a section (a list's label).
fn subhead(text: impl Into<SharedString>, p: &MandaraPalette) -> Div {
    div()
        .text_size(px(M3_LABEL_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.on_surface_variant.hsla())
        .child(mandara_ui::bidi::paragraph(text))
}

/// A section's eyebrow: the M3 label-small naming a block, in the accent.
fn eyebrow(label: impl Into<SharedString>, p: &MandaraPalette) -> Div {
    div()
        .px(px(SPACE_4_PX))
        .text_size(px(M3_EYEBROW_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.primary.hsla())
        .child(mandara_ui::bidi::paragraph(label))
}

/// A tonal state pill: the accent at a tint, a dot of it and the label in
/// the readable ink (an accent bright enough for a dot is not always
/// readable as text).
fn state_pill(label: &'static str, tone: Color, p: &MandaraPalette) -> Div {
    div()
        .h(px(DIM_28_PX))
        .px(px(SPACE_10_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(SPACE_6_PX))
        .bg(tone.with_alpha(ALPHA_14).hsla())
        .text_color(p.on_surface.hsla())
        .text_size(px(TEXT_12_PX))
        .font_weight(FontWeight::MEDIUM)
        .child(
            div()
                .size(px(DIM_6_PX))
                .flex_none()
                .rounded_full()
                .bg(tone.hsla()),
        )
        .child(label)
}

/// A switch with a full touch target around it: focusable, activated by
/// Enter or Space as well as a click. `toggle` writes the field.
fn switch_target(
    id: impl Into<SharedString>,
    on: bool,
    p: &MandaraPalette,
    toggle: impl Fn(&mut gpui::App) + Clone + 'static,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let key = toggle.clone();
    div()
        .id(id)
        .h(px(M3_TOUCH_TARGET_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .cursor_pointer()
        .focusable()
        .tab_index(0)
        .focus_visible(|s| s.bg(p.primary.with_alpha(ALPHA_8).hsla()))
        .hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_6).hsla()))
        .child(expressive::switch(on, p))
        .on_click(move |_: &ClickEvent, _, cx| toggle(cx))
        .on_key_down(move |event: &gpui::KeyDownEvent, _, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                key(cx);
                cx.stop_propagation();
            }
        })
}

/// A round icon control (reorder, delete): the caller attaches the click.
fn icon_control(id: SharedString, glyph: &'static str, ink: Color, hover: Color) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(CONTROL_SEAT_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .active(|s| s.rounded(px(SHAPE_MD_PX)))
        .hover(move |s| s.bg(hover.hsla()))
        .child(icon(glyph, ICON_16_PX, ink))
}

/// One tonal surface holding a column of rows.
fn grouped_surface(rows: Div, p: &MandaraPalette) -> Div {
    div()
        .rounded(px(SHAPE_LG_PX))
        .bg(p.surface_container_low.hsla())
        .py(px(GROUP_PAD_Y_PX))
        .row()
        .flex_col()
        .child(rows)
}

fn delete_button(id: SharedString, p: &MandaraPalette) -> Stateful<Div> {
    use mandara_ui::components::buttons::{Ink, designed};
    let hover = p.urgent_coral.with_alpha(ALPHA_14);
    let id = gpui::ElementId::from(id);
    let el = div().id(id.clone()).size(px(CONTROL_SEAT_PX)).flex_none();
    designed(
        el,
        id,
        CONTROL_SEAT_PX,
        true,
        Ink {
            bg: None,
            hover,
            outline: None,
        },
        Some(p),
        |el| el.rounded_full().hover(move |s| s.bg(hover.hsla())),
    )
    .row()
    .items_center()
    .justify_center()
    .cursor_pointer()
    .child(icon("trash", ICON_16_PX, p.on_surface_variant))
}

fn add_button(id: &'static str, label: &str, p: &MandaraPalette) -> Stateful<Div> {
    use mandara_ui::components::buttons::{Ink, designed};
    let fill = p.primary.with_alpha(ALPHA_14);
    // The classic button has no hover; the designs deepen its tint.
    let el = div().id(id).h(px(DIM_40_PX)).px(px(SPACE_16_PX));
    designed(
        el,
        id,
        DIM_40_PX,
        false,
        Ink {
            bg: Some(fill),
            hover: fill.mix(p.primary, ALPHA_8),
            outline: None,
        },
        Some(p),
        |el| el.rounded_full().bg(fill.hsla()),
    )
    .row()
    .items_center()
    .gap(px(SPACE_6_PX))
    .cursor_pointer()
    .text_color(p.primary.hsla())
    .font_weight(FontWeight::MEDIUM)
    .child(icon("plus", ICON_14_PX, p.primary))
    .child(label.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration_label(0), "Never");
        assert_eq!(duration_label(45), "45 s");
        assert_eq!(duration_label(600), "10 min");
        assert_eq!(duration_label(90), "1 min 30 s");
        assert_eq!(duration_label(7200), "2 h");
        assert_eq!(clock_label(125), "2:05");
    }

    #[test]
    fn every_hook_event_is_pickable_once() {
        let mut seen: Vec<HookEvent> = EVENT_GROUPS
            .iter()
            .flat_map(|(_, e)| e.iter().copied())
            .collect();
        let total = seen.len();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), total, "an event is listed twice");
        assert_eq!(
            total,
            HookEvent::ALL.len(),
            "an event is missing from the picker"
        );
    }

    #[test]
    fn timeout_chips_are_sorted_and_start_with_never() {
        assert_eq!(TIMEOUT_CHOICES_S[0], 0);
        assert!(TIMEOUT_CHOICES_S.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn the_battery_state_names_every_state() {
        assert_eq!(battery_state(true, false, false), "Charging");
        assert_eq!(battery_state(false, true, false), "Fully charged");
        assert_eq!(battery_state(false, false, true), "On battery");
        assert_eq!(
            battery_state(false, false, false),
            "Plugged in, not charging"
        );
    }
}

/// How a top or bottom dock meets `cfg`'s bar (`tk` text for the preview),
/// so the choice explains itself when the bar can't take it: joined, a card
/// under a floating bar, or the bare screen edge when the bar is elsewhere.
fn position_note(cfg: &ShellConfig, position: SessionMenuPosition) -> Option<&'static str> {
    use mandara_config::BarPosition;
    let edge = match position {
        SessionMenuPosition::Top => BarPosition::Top,
        SessionMenuPosition::Bottom => BarPosition::Bottom,
        _ => return None,
    };
    Some(
        if edge == BarPosition::Bottom && cfg.dock_bottom_clearance().is_some() {
            tk("The dock holds the bottom edge; popups there stay cards")
        } else if cfg.bar.position != edge {
            if edge == BarPosition::Top {
                tk("The bar isn't at the top, so the dock hangs from the screen edge")
            } else {
                tk("The bar isn't at the bottom, so the dock rises from the screen edge")
            }
        } else if cfg.bar_layout().is_attached() {
            tk("Joined to the bar, as one piece with it")
        } else {
            tk("A floating bar has no edge to join, so the dock opens as a card next to it")
        },
    )
}

#[cfg(test)]
mod position_tests {
    use super::*;
    use mandara_config::{BarLayout, BarPosition};

    #[test]
    fn the_preview_says_how_a_centred_dock_meets_the_bar() {
        let mut cfg = ShellConfig::default();
        cfg.bar.position = BarPosition::Top;
        cfg.bar.layout = BarLayout::MinimalEdge;
        assert_eq!(position_note(&cfg, SessionMenuPosition::Side), None);
        assert_eq!(
            position_note(&cfg, SessionMenuPosition::Top),
            Some("Joined to the bar, as one piece with it")
        );
        assert_eq!(
            position_note(&cfg, SessionMenuPosition::Bottom),
            Some("The bar isn't at the bottom, so the dock rises from the screen edge")
        );
        cfg.bar.layout = BarLayout::FloatingPills;
        assert_eq!(
            position_note(&cfg, SessionMenuPosition::Top),
            Some("A floating bar has no edge to join, so the dock opens as a card next to it")
        );
        cfg.bar.position = BarPosition::Left;
        assert_eq!(
            position_note(&cfg, SessionMenuPosition::Top),
            Some("The bar isn't at the top, so the dock hangs from the screen edge")
        );
        cfg.bar.position = BarPosition::Bottom;
        cfg.bar.layout = BarLayout::MinimalEdge;
        cfg.plugins.enabled.push("dock".into());
        assert_eq!(
            position_note(&cfg, SessionMenuPosition::Bottom),
            Some("The dock holds the bottom edge; popups there stay cards")
        );
        // Every position has a label in the Studio choice.
        for p in SessionMenuPosition::ALL {
            assert!(
                registry::MENU_POSITIONS.iter().any(|(id, _)| *id == p.id()),
                "{p:?}"
            );
        }
    }

    #[test]
    fn the_cards_style_locks_the_position_and_unlocks_its_layout() {
        use mandara_config::power::SessionCardsLayout;
        let setting = |path: &str| {
            registry::settings()
                .iter()
                .find(|s| s.path == path)
                .unwrap_or_else(|| panic!("{path}"))
        };
        let (position, layout) = (
            setting("/session_menu/position"),
            setting("/session_menu/cards_layout"),
        );
        let mut cfg = ShellConfig::default();
        assert_eq!(
            registry::locked(position, &cfg),
            None,
            "the dock picks its position"
        );
        assert_eq!(registry::locked(layout, &cfg), Some("For the Cards style"));
        cfg.session_menu.style = SessionMenuStyle::Cards;
        assert_eq!(
            registry::locked(position, &cfg),
            Some("The cards always open in the middle of the screen")
        );
        assert_eq!(registry::locked(layout, &cfg), None);
        cfg.session_menu.style = SessionMenuStyle::Grid;
        assert_eq!(
            registry::locked(position, &cfg),
            Some("The grid always opens in the middle")
        );
        for l in SessionCardsLayout::ALL {
            assert!(
                registry::MENU_CARD_LAYOUTS
                    .iter()
                    .any(|(id, _)| *id == l.id()),
                "{l:?}"
            );
        }
    }
}
