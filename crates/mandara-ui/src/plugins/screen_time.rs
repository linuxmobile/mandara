//! Screen time (built-in `screen-time` plugin, opt-in): how long each app
//! had focus, per day, with a 7-day chart, today's top apps and gentle
//! reminders for daily limits.
//!
//! Focus comes from the window list (compositor-neutral foreign-toplevel
//! events, the compositor's own focus events as a fallback); time stops
//! counting after `[screen_time] idle_minutes` without input
//! (`ext-idle-notify`). Everything stays on this computer, in
//! `~/.local/state/mandara/screen-time.json`; `track = false` stops
//! recording, `screentime reset` forgets.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, NaiveDate};
use gpui::{AnyElement, App, AppContext as _, Div, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder as _, px, size};
use mandara_config::workflow::ScreenTimeConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::toplevels::ToplevelCommand;
use mandara_theme::{Color, MandaraPalette};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::fn_view;
use super::panel_fx::{BADGE_APP, SMALL_ICON_PX, WASH_FAINT, meter, named_id, partner, readable, shape_badge, wash};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{reveal, text, tokens};
use crate::state::{config, update_config};

pub const ID: &str = "screen-time";

/// Time is added to the focused app this often.
const TICK: Duration = Duration::from_secs(10);
/// The store is written at most this often.
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// Elapsed time beyond this between ticks is treated as a suspend gap.
const MAX_STEP: Duration = Duration::from_secs(60);
/// Seconds per minute / hour.
const SECS_PER_MIN: u64 = 60;
const SECS_PER_HOUR: u64 = 3600;
/// Milliseconds per minute (idle timeout).
const MS_PER_MIN: u32 = 60_000;
/// Days in the weekly chart.
const WEEK: usize = 7;
/// Apps listed in the panel.
const TOP_APPS: usize = 6;

//
// Tonal cards with generous radii, one strong tone (the header's glyph
// seat), grouped rows without dividers, and one hero: today's total.

/// Panel width, its inner padding and the gap between its blocks.
const PANEL_W: f32 = 500.0;
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Zero, named so `px()` never carries a bare literal.
const ZERO_PX: f32 = 0.0;

/// The header: its height, badge, the gap to the titles and the live dot.
const HEADER_H: f32 = 36.0;
const HEADER_BADGE_PX: f32 = 36.0;
const HEADER_TURN: u32 = 0;
const HEADER_GAP: f32 = tokens::MD;
const HEAD_LINE_GAP: f32 = 1.0;
const LIVE_DOT_PX: f32 = 7.0;

/// The giant total: eyebrow, leading, the character-width estimate that
/// sizes the word to the panel, and the sub-row under it with its tick.
const EYEBROW_H_PX: f32 = 16.0;
const SECTION_GAP_PX: f32 = tokens::SM;
const GIANT_EYEBROW_GAP_PX: f32 = tokens::SM;
const GIANT_LEADING: f32 = 1.15;
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_MIN_PX: f32 = 20.0;
const GIANT_MAX_PX: f32 = 44.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H_PX: f32 = 18.0;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
/// The giant's first-paint estimate, corrected on the first render.
const GIANT_EST_PX: f32 = 38.0;
const GIANT_EST_H: f32 = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + GIANT_EST_PX * GIANT_LEADING + SUBROW_GAP_PX + SUBROW_H_PX;

/// The top-app strip: padding, radius, its big figure, the app pill, the
/// share figure at the side, the shape bleeding off its corner clear of
/// the figure, and the width estimates that drop the pill under the
/// figure when a long app name would squeeze the side.
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_EYEBROW_H_PX: f32 = 15.0;
const STRIP_EYEBROW_GAP_PX: f32 = tokens::XS;
const STRIP_BIG_PX: f32 = 36.0;
const STRIP_BIG_ROW_H_PX: f32 = 42.0;
const STRIP_MAIN_H_PX: f32 = STRIP_EYEBROW_H_PX + STRIP_EYEBROW_GAP_PX + STRIP_BIG_ROW_H_PX;
const STRIP_PILL_TEXT_PX: f32 = 13.0;
const STRIP_PILL_PAD_X_PX: f32 = 14.0;
const STRIP_PILL_ROW_H_PX: f32 = 34.0;
const STRIP_PILL_GAP_PX: f32 = tokens::SM;
const STRIP_MAIN_WRAPPED_H_PX: f32 = STRIP_MAIN_H_PX + STRIP_PILL_GAP_PX + STRIP_PILL_ROW_H_PX;
const STRIP_SIDE_PX: f32 = 32.0;
const STRIP_SIDE_SUB_PX: f32 = 9.5;
const STRIP_SIDE_SUB_H_PX: f32 = 13.0;
const STRIP_SIDE_H_PX: f32 = STRIP_SIDE_PX + STRIP_EYEBROW_GAP_PX + STRIP_SIDE_SUB_H_PX;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
const STRIP_BIG_CHAR_W: f32 = 0.7;
const STRIP_PILL_CHAR_W: f32 = 0.5;
/// The least room the side share figure gets in the wrap estimate.
const STRIP_SIDE_EST_W: f32 = 110.0;
const STRIP_TINT_ALPHA: f32 = 0.62;
/// First-paint strip estimate (the wrapped form, corrected on first paint).
const STRIP_EST_H: f32 = STRIP_PAD_PX * 2.0 + STRIP_MAIN_WRAPPED_H_PX.max(STRIP_SIDE_H_PX);

/// The weekly chart card: padding, radius, the well's inset, the track
/// height, the gap above the weekday labels, and the bars.
const CHART_CARD_PAD_PX: f32 = 14.0;
const CHART_CARD_RADIUS: f32 = 20.0;
const CHART_WELL_RADIUS: f32 = 12.0;
const CHART_WELL_PAD_X: f32 = 12.0;
const CHART_WELL_TOP_PX: f32 = 10.0;
const CHART_WELL_BOTTOM_PX: f32 = 8.0;
const CHART_TRACK_H: f32 = 84.0;
const DAY_LABEL_H: f32 = 14.0;
const DAY_LABEL_GAP_PX: f32 = 6.0;
const BAR_W: f32 = 22.0;
const BAR_RADIUS: f32 = 6.0;
/// A past day's bar: the accent at this alpha; today is the solid accent.
const BAR_REST_ALPHA: f32 = 0.4;
/// Shortest bar drawn for a day with any time, and the zero-day tick.
const MIN_BAR_PX: f32 = 3.0;
const ZERO_BAR_H: f32 = 4.0;
const ZERO_TICK_ALPHA: f32 = 0.5;
/// The chart section: eyebrow, its gap, then the card (padding, well).
const CHART_SECTION_H: f32 = EYEBROW_H_PX + SECTION_GAP_PX + CHART_CARD_PAD_PX * 2.0 + CHART_WELL_TOP_PX + CHART_TRACK_H + DAY_LABEL_GAP_PX + DAY_LABEL_H + CHART_WELL_BOTTOM_PX;

/// Separated app pill rows: height, the gap between them, side padding,
/// the icon seat and glyph, and the meter under the name.
const APP_ROW_H: f32 = 58.0;
const APP_ROW_GAP: f32 = tokens::SM;
const APP_ROW_PAD_L: f32 = 10.0;
const APP_ROW_PAD_R: f32 = 16.0;
const APP_SEAT: f32 = 36.0;
const APP_SEAT_RADIUS: f32 = tokens::MD + 2.0;
const APP_ICON: f32 = 22.0;
const APP_METER_H: f32 = 4.0;
const APP_METER_GAP_PX: f32 = 7.0;
/// The meter fill's alpha at rest.
const APP_METER_ALPHA: f32 = 0.9;
/// An app-limit state's caps text, beside the row's time.
const APP_STATE_TEXT_PX: f32 = 9.0;
const APP_STATE_GAP_PX: f32 = 3.0;

/// The footer: its height (the track pill), button text, hover lift and
/// pressed corner radius.
const FOOTER_H: f32 = 38.0;
const FOOTER_BTN_TEXT_PX: f32 = text::LABEL + 0.5;
const FOOTER_HOVER_LIFT: f32 = 0.04;
const FOOTER_PRESS_RADIUS_PX: f32 = 14.0;
/// Bar chip glyph.
const BAR_ICON_PX: f32 = 15.0;

/// Seconds of focus per app, per day (`YYYY-MM-DD`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub days: BTreeMap<String, BTreeMap<String, u64>>,
}

impl Store {
    pub fn add(&mut self, day: NaiveDate, app: &str, secs: u64) {
        if secs > 0 && !app.is_empty() {
            *self.days.entry(day.to_string()).or_default().entry(app.to_string()).or_default() += secs;
        }
    }

    pub fn day(&self, day: NaiveDate) -> Option<&BTreeMap<String, u64>> {
        self.days.get(&day.to_string())
    }

    pub fn total(&self, day: NaiveDate) -> u64 {
        self.day(day).map(|d| d.values().sum()).unwrap_or(0)
    }

    /// Apps of `day`, longest first.
    pub fn top(&self, day: NaiveDate) -> Vec<(String, u64)> {
        let mut v: Vec<(String, u64)> = self.day(day).map(|d| d.iter().map(|(k, v)| (k.clone(), *v)).collect()).unwrap_or_default();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }

    /// Totals of the `n` days ending at `today`, oldest first.
    pub fn last_days(&self, today: NaiveDate, n: usize) -> Vec<(NaiveDate, u64)> {
        (0..n).rev().filter_map(|back| today.checked_sub_days(chrono::Days::new(back as u64))).map(|d| (d, self.total(d))).collect()
    }

    /// Drops days older than `keep` days before `today`.
    pub fn prune(&mut self, today: NaiveDate, keep: u32) {
        let Some(cutoff) = today.checked_sub_days(chrono::Days::new(u64::from(keep))) else { return };
        self.days.retain(|d, _| NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok_and(|d| d > cutoff));
    }
}

/// `2h 05m`, `14m`, `<1m`.
pub fn hm(secs: u64) -> String {
    let (h, m) = (secs / SECS_PER_HOUR, (secs % SECS_PER_HOUR) / SECS_PER_MIN);
    match (h, m) {
        (0, 0) if secs > 0 => t("<1m").to_string(),
        (0, m) => tf("{m}m", &[("m", &m)]),
        (h, m) => tf("{h}h {m}m", &[("h", &h), ("m", &format!("{m:02}"))]),
    }
}

fn store_path() -> PathBuf {
    dirs::state_dir().unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".local/state")).join("mandara").join("screen-time.json")
}

fn load() -> Store {
    std::fs::read_to_string(store_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save(store: &Store) {
    let path = store_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_vec(store) {
        let _ = mandara_config::write_atomic(&path, &json);
    }
}

/// Live tracker state (an entity: panel and bar re-render on changes).
pub struct Tracker {
    pub store: Store,
    /// App with focus and since when (`None` while idle / not tracking).
    current: Option<(String, Instant)>,
    idle: bool,
    dirty: bool,
    saved_at: Instant,
    /// Limits already announced today (`date/app` or `date/*`).
    notified: BTreeSet<String>,
}

impl Tracker {
    /// Today's readout borrows recorded history and adds the current interval.
    fn total_today(&self, day: NaiveDate, at: Instant) -> u64 {
        let active = self.current.as_ref().filter(|(app, since)| !self.idle && !app.is_empty() && at.saturating_duration_since(*since) <= MAX_STEP)
            .map(|(_, since)| at.saturating_duration_since(*since).as_secs()).unwrap_or(0);
        self.store.total(day) + active
    }

    /// Books the running interval to the current app.
    fn flush(&mut self, cfg: &ScreenTimeConfig) {
        if let Some((app, since)) = self.current.as_mut() {
            let step = since.elapsed();
            *since = Instant::now();
            if cfg.track && !self.idle && step <= MAX_STEP {
                self.store.add(Local::now().date_naive(), app, step.as_secs());
                self.dirty = true;
            }
        }
    }

    fn focus(&mut self, app: Option<String>, cfg: &ScreenTimeConfig) {
        self.flush(cfg);
        let app = app.filter(|a| !a.is_empty() && !crate::windows::is_shell(a) && !cfg.exclude.iter().any(|x| x.eq_ignore_ascii_case(a)));
        self.current = app.map(|a| (a, Instant::now()));
    }
}

struct GlobalTracker(Entity<Tracker>);
impl gpui::Global for GlobalTracker {}

pub(crate) fn tracker(cx: &App) -> Option<Entity<Tracker>> {
    cx.try_global::<GlobalTracker>().map(|g| g.0.clone())
}

fn notify(summary: String, body: String, cx: &mut App) {
    crate::plugins::notifications::send(cx, mandara_services::NotificationCommand::Post { app: t("Screen time").into(), icon: "timer".into(), summary, body });
}

/// Limits reached and not yet announced today: `(summary, body)` each,
/// marked as announced in `notified`.
pub fn due_limits(store: &Store, notified: &mut BTreeSet<String>, cfg: &ScreenTimeConfig, today: NaiveDate) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if cfg.daily_limit_min > 0 && store.total(today) >= u64::from(cfg.daily_limit_min) * SECS_PER_MIN && notified.insert(format!("{today}/*")) {
        out.push((t("Daily screen time reached").to_string(), tf("{time} today", &[("time", &hm(store.total(today)))])));
    }
    for (app, limit) in &cfg.app_limits {
        let used = store.day(today).and_then(|d| d.iter().find(|(k, _)| k.eq_ignore_ascii_case(app)).map(|(_, v)| *v)).unwrap_or(0);
        if *limit > 0 && used >= u64::from(*limit) * SECS_PER_MIN && notified.insert(format!("{today}/{app}")) {
            let name = super::window::app_name(app);
            out.push((tf("{app}: daily limit reached", &[("app", &name)]), tf("{time} today", &[("time", &hm(used))])));
        }
    }
    out
}

/// Starts tracking (only while the plugin is enabled) and keeps going.
pub fn init(cx: &mut App) {
    let entity = cx.new(|_| Tracker { store: load(), current: None, idle: false, dirty: false, saved_at: Instant::now(), notified: BTreeSet::new() });
    cx.set_global(GlobalTracker(entity.clone()));
    let windows = crate::windows::init(cx);
    // Idle timeout from the settings.
    let apply_idle = |cx: &mut App| {
        let cfg = config(cx).read(cx).snapshot();
        let enabled = cx.global::<PluginRegistry>().is_enabled(ID, &cfg.plugins) && cfg.screen_time.track;
        let ms = if enabled { cfg.screen_time.idle_minutes.saturating_mul(MS_PER_MIN) } else { 0 };
        if let Some(w) = crate::windows::windows(cx) {
            w.read(cx).send(ToplevelCommand::IdleTimeout(ms));
        }
    };
    apply_idle(cx);
    let mut last = config(cx).read(cx).get().screen_time.idle_minutes;
    let mut last_track = config(cx).read(cx).get().screen_time.track;
    let mut last_plugins = config(cx).read(cx).get().plugins.clone();
    let mut last_exclude = config(cx).read(cx).get().screen_time.exclude.clone();
    let excluding = entity.clone();
    cx.observe(&config(cx), move |store, cx| {
        let c = store.read(cx).snapshot();
        // Turning tracking on or off also starts / stops the idle timeout.
        if c.screen_time.idle_minutes != last || c.screen_time.track != last_track || c.plugins != last_plugins {
            last = c.screen_time.idle_minutes;
            last_track = c.screen_time.track;
            last_plugins = c.plugins.clone();
            apply_idle(cx);
            sync_ticker(cx);
        }
        // An app excluded while focused stops counting right away.
        if c.screen_time.exclude != last_exclude {
            last_exclude = c.screen_time.exclude.clone();
            excluding.update(cx, |tr, _| {
                let current = tr.current.as_ref().map(|(a, _)| a.clone());
                tr.focus(current, &c.screen_time);
            });
        }
    })
    .detach();
    let t = entity.clone();
    cx.observe(&windows, move |w, cx| {
        let cfg = config(cx).read(cx).snapshot();
        let enabled = cx.global::<PluginRegistry>().is_enabled(ID, &cfg.plugins);
        let state = w.read(cx).state.clone();
        let app = if state.available { state.active().map(|a| a.app_id.clone()) } else { crate::hub::hub(cx).read(cx).focused.as_ref().map(|c| c.app_id.clone()) };
        t.update(cx, |tr, cx| {
            let idle_changed = tr.idle != state.idle;
            if idle_changed {
                tr.flush(&cfg.screen_time);
                tr.idle = state.idle;
            }
            let current = tr.current.as_ref().map(|(a, _)| a.clone());
            let next = if enabled && cfg.screen_time.track { app } else { None };
            if current != next {
                tr.focus(next, &cfg.screen_time);
                cx.notify();
            }
        });
    })
    .detach();
    sync_ticker(cx);
}

thread_local! {
    /// The periodic booking / limits / saving loop; runs only while the
    /// plugin is on (dropping the task stops it).
    static TICKER: RefCell<Option<gpui::Task<()>>> = const { RefCell::new(None) };
}

/// Starts the periodic loop when the plugin is on; stops it (after booking
/// and saving what was recorded) when it is turned off or removed.
fn sync_ticker(cx: &mut App) {
    let cfg = config(cx).read(cx).snapshot();
    let on = cx.global::<PluginRegistry>().is_enabled(ID, &cfg.plugins);
    let running = TICKER.with(|t| t.borrow().is_some());
    if on && !running {
        let task = cx.spawn(async move |cx| tick_loop(cx).await);
        TICKER.with(|t| *t.borrow_mut() = Some(task));
    } else if !on && running {
        TICKER.with(|t| t.borrow_mut().take());
        let Some(t) = tracker(cx) else { return };
        let pending = t.update(cx, |tr, _| {
            tr.focus(None, &cfg.screen_time);
            tr.flush(&cfg.screen_time);
            std::mem::take(&mut tr.dirty).then(|| {
                tr.saved_at = Instant::now();
                tr.store.clone()
            })
        });
        if let Some(store) = pending {
            cx.background_executor().spawn(async move { save(&store) }).detach();
        }
    }
}

/// Periodic booking, limits and saving.
async fn tick_loop(cx: &mut gpui::AsyncApp) {
    loop {
        cx.background_executor().timer(TICK).await;
        let done = cx.update(|cx| {
            let cfg = config(cx).read(cx).snapshot();
            let Some(t) = tracker(cx) else { return true };
            let mut save_now = None;
            t.update(cx, |tr, cx| {
                tr.flush(&cfg.screen_time);
                if tr.dirty {
                    cx.notify();
                }
                if tr.dirty && tr.saved_at.elapsed() >= SAVE_EVERY {
                    tr.store.prune(Local::now().date_naive(), cfg.screen_time.retention_days);
                    tr.dirty = false;
                    tr.saved_at = Instant::now();
                    save_now = Some(tr.store.clone());
                }
            });
            if cfg.screen_time.track {
                let today = Local::now().date_naive();
                let due = t.update(cx, |tr, _| due_limits(&tr.store, &mut tr.notified, &cfg.screen_time, today));
                for (summary, body) in due {
                    notify(summary, body, cx);
                }
            }
            if let Some(store) = save_now {
                cx.background_executor().spawn(async move { save(&store) }).detach();
            }
            false
        });
        if done {
            break;
        }
    }
}

/// The tracked store with the running interval included.
fn snapshot(cx: &App) -> Store {
    let Some(t) = tracker(cx) else { return load() };
    let tr = t.read(cx);
    let mut s = tr.store.clone();
    if let Some((app, since)) = &tr.current
        && !tr.idle
        && since.elapsed() <= MAX_STEP
    {
        s.add(Local::now().date_naive(), app, since.elapsed().as_secs());
    }
    s
}

fn weekday_short(d: NaiveDate) -> &'static str {
    match d.weekday() {
        chrono::Weekday::Mon => tk("Mon"),
        chrono::Weekday::Tue => tk("Tue"),
        chrono::Weekday::Wed => tk("Wed"),
        chrono::Weekday::Thu => tk("Thu"),
        chrono::Weekday::Fri => tk("Fri"),
        chrono::Weekday::Sat => tk("Sat"),
        chrono::Weekday::Sun => tk("Sun"),
    }
}

/// A mono eyebrow with its figure at the right (the poster's section row).
fn eyebrow_row(label: String, fig: Option<String>, mono: &SharedString, palette: &MandaraPalette) -> Div {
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
                    .child(ltr_isolate(&fig)),
            )
        })
}

/// The pastel tick under the giant word.
fn tick_el(color: Color) -> Div {
    div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(color.hsla())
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

/// The giant word's size for its texts, and whether the word truncates
/// inside its flex share (a long duration still never truncates).
fn giant_px(word: &str, right: &str) -> (f32, bool) {
    let chars = word.chars().count() + right.chars().count() + 4;
    let inner_w = PANEL_W - PAD * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let long = chars as f32 * GIANT_MIN_PX * GIANT_CHAR_W > inner_w;
    (size_px, long)
}

/// What the live header line says: an app gaining time, nothing in
/// focus, or tracking paused.
#[derive(Clone, Copy, Debug, PartialEq)]
enum LiveKind {
    Recording,
    Idle,
    Paused,
}

/// The live header line: the app currently gaining time while recording,
/// or why nothing is counting.
fn live_line(cx: &App, tracking: bool) -> (String, LiveKind) {
    if !tracking {
        return (t("Tracking is paused").to_string(), LiveKind::Paused);
    }
    let now = Instant::now();
    let live = tracker(cx).and_then(|t| {
        let tr = t.read(cx);
        tr.current.as_ref().filter(|(_, since)| !tr.idle && now.saturating_duration_since(*since) <= MAX_STEP).map(|(app, _)| app.clone())
    });
    match live {
        Some(app) => (tf("{app} · recording now", &[("app", &super::window::app_name(&app))]).to_string(), LiveKind::Recording),
        None => (t("No app in focus").to_string(), LiveKind::Idle),
    }
}

/// The header: the arch timer badge, the mono eyebrow and the live line.
fn panel_header(subtitle: String, kind: LiveKind, palette: &MandaraPalette, mono: &SharedString) -> Div {
    let recording = kind == LiveKind::Recording;
    let paused = kind == LiveKind::Paused;
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(shape_badge("timer", HEADER_BADGE_PX, BADGE_APP, HEADER_TURN, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(HEAD_LINE_GAP))
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .whitespace_nowrap()
                        .truncate()
                        .child(t("Screen time").to_uppercase()),
                )
                .child(
                    div()
                        .flex()
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .when(recording, |el| {
                            el.child(div().size(px(LIVE_DOT_PX)).flex_none().rounded_full().bg(readable(palette.primary, palette).hsla()))
                        })
                        .child(
                            div()
                                .min_w(px(ZERO_PX))
                                .truncate()
                                .whitespace_nowrap()
                                .text_size(px(text::BODY_S))
                                .text_color(if paused { readable(palette.urgent_coral, palette).hsla() } else { palette.on_surface_variant.hsla() })
                                .child(subtitle),
                        ),
                ),
        )
}

/// Why the giant's sub-row reads the way it does: recording within the
/// daily limit, paused, or over it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SubState {
    Recording,
    Paused,
    OverLimit,
}

fn sub_state(total: u64, limit_min: u32, tracking: bool) -> SubState {
    if !tracking {
        SubState::Paused
    } else if limit_min > 0 && total >= u64::from(limit_min) * SECS_PER_MIN {
        SubState::OverLimit
    } else {
        SubState::Recording
    }
}

/// The giant: today's total at display scale, with the one consequence
/// line (what is left of the daily limit, or how today stands against
/// the week) and the caps state word. Returns the element and its exact
/// height.
fn giant_block(total: u64, limit_min: u32, tracking: bool, week_avg: u64, today: NaiveDate, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let word = t("Today").to_string();
    let right = hm(total);
    let (size_px, long) = giant_px(&word, &right);
    let giant_h = size_px * GIANT_LEADING;
    let accent = readable(palette.primary, palette);
    let state = sub_state(total, limit_min, tracking);
    let cap = u64::from(limit_min) * SECS_PER_MIN;
    let (sub_left, caps, tick_color, caps_color): (String, String, Color, Color) = match state {
        SubState::Paused => (
            t("Totals won't change while paused").to_string(),
            t("Paused").to_uppercase(),
            readable(palette.warning_amber, palette),
            palette.on_surface_variant,
        ),
        SubState::OverLimit => (
            tf("{time} over today's limit", &[("time", &hm(total - cap))]).to_string(),
            t("Over limit").to_uppercase(),
            readable(palette.urgent_coral, palette),
            readable(palette.urgent_coral, palette),
        ),
        SubState::Recording if total == 0 => (
            t("Nothing recorded yet today").to_string(),
            t("Recording").to_uppercase(),
            palette.on_surface_variant,
            palette.on_surface_variant,
        ),
        SubState::Recording if limit_min > 0 => (
            tf("{time} left of today's limit", &[("time", &hm(cap - total))]).to_string(),
            t("Recording").to_uppercase(),
            accent,
            palette.on_surface_variant,
        ),
        SubState::Recording => (
            if total >= week_avg { t("Above your 7-day average").to_string() } else { t("Below your 7-day average").to_string() },
            t("Recording").to_uppercase(),
            accent,
            palette.on_surface_variant,
        ),
    };
    let word_el = if long {
        div().flex_1().min_w(px(ZERO_PX)).truncate().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(word.clone())
    } else {
        div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(word.clone())
    };
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(t("Today's total").to_string(), Some(crate::widgets::clock::short_date(&today)), mono, palette))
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
                .child(div().flex_none().text_color(accent.hsla()).child("→"))
                .child(div().flex_none().whitespace_nowrap().text_color(accent.hsla()).child(ltr_isolate(&right))),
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
                        .min_w(px(ZERO_PX))
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(tick_el(tick_color))
                        .child(div().min_w(px(ZERO_PX)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(sub_left)),
                )
                .child(
                    div()
                        .flex_none()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(caps_color.hsla())
                        .child(caps),
                ),
        );
    let hgt = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + giant_h + SUBROW_GAP_PX + SUBROW_H_PX;
    (el.into_any_element(), hgt)
}

/// The primary strip: today's top app (its time big, its name as the dark
/// pill, its share of today at the side) over the primary fill — coral
/// when the daily limit is passed — with the sunny shape bleeding off
/// the top-right corner clear of the figure. Returns the element and
/// its exact height; a long app name drops the pill under the figure.
fn strip_el(top_app: &str, top_secs: u64, total: u64, over: bool, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let fill = if over { palette.urgent_coral } else { palette.primary };
    let ink = palette.on_primary;
    let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
    let big_text = hm(top_secs);
    let pill_text = super::window::app_name(top_app).to_string();
    let share = if total > 0 { (top_secs as f64 / total as f64 * 100.0).round() as u64 } else { 0 };
    let inner_w = PANEL_W - PAD * 2.0 - STRIP_PAD_PX * 2.0;
    let big_w = big_text.chars().count() as f32 * STRIP_BIG_PX * STRIP_BIG_CHAR_W;
    let pill_w = pill_text.chars().count() as f32 * STRIP_PILL_TEXT_PX * STRIP_PILL_CHAR_W + STRIP_PILL_PAD_X_PX * 2.0;
    let wrapped = big_w + tokens::MD + pill_w + STRIP_SIDE_EST_W > inner_w;
    let pill_text_ref = &pill_text;
    let make_pill = move || {
        div()
            .min_w(px(ZERO_PX))
            .overflow_hidden()
            .rounded_full()
            .bg(palette.on_primary.hsla())
            .px(px(STRIP_PILL_PAD_X_PX))
            .py(px(tokens::SM))
            .child(div().min_w(px(ZERO_PX)).truncate().text_size(px(STRIP_PILL_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(fill.hsla()).child(pill_text_ref.clone()))
    };
    let big_el = div()
        .flex_none()
        .font_family(UNBOUNDED)
        .text_size(px(STRIP_BIG_PX))
        .line_height(px(STRIP_BIG_ROW_H_PX))
        .font_weight(FontWeight::BLACK)
        .font_features(tabular_nums())
        .text_color(ink.hsla())
        .whitespace_nowrap()
        .child(ltr_isolate(&big_text));
    let eyebrow_el = div()
        .h(px(STRIP_EYEBROW_H_PX))
        .flex_none()
        .font_family(mono.clone())
        .text_size(px(text::CAPTION))
        .font_weight(FontWeight::BOLD)
        .text_color(on_tint.hsla())
        .whitespace_nowrap()
        .truncate()
        .child(t("Top app today").to_uppercase());
    let main_h = if wrapped { STRIP_MAIN_WRAPPED_H_PX } else { STRIP_MAIN_H_PX };
    let mut main_children: Vec<AnyElement> = vec![
        eyebrow_el.into_any_element(),
        div()
            .mt(px(STRIP_EYEBROW_GAP_PX))
            .h(px(STRIP_BIG_ROW_H_PX))
            .flex_none()
            .row()
            .items_center()
            .gap(px(tokens::MD))
            .child(big_el)
            .when(!wrapped, |el| el.child(div().flex_1().min_w(px(ZERO_PX)).flex().child(make_pill())))
            .into_any_element(),
    ];
    if wrapped {
        main_children.push(
            div()
                .mt(px(STRIP_PILL_GAP_PX))
                .h(px(STRIP_PILL_ROW_H_PX))
                .flex_none()
                .row()
                .items_center()
                .child(div().flex_1().min_w(px(ZERO_PX)).flex().child(make_pill()))
                .into_any_element(),
        );
    }
    let main = div().flex_1().min_w(px(ZERO_PX)).h(px(main_h)).flex().flex_col().children(main_children);
    let side_el = div()
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .child(
            div()
                .flex_none()
                .font_family(UNBOUNDED)
                .text_size(px(STRIP_SIDE_PX))
                .line_height(px(STRIP_SIDE_PX))
                .font_weight(FontWeight::BLACK)
                .font_features(tabular_nums())
                .text_color(ink.hsla())
                .child(ltr_isolate(&format!("{share}%"))),
        )
        .child(
            div()
                .mt(px(STRIP_EYEBROW_GAP_PX))
                .flex_none()
                .font_family(mono.clone())
                .text_size(px(STRIP_SIDE_SUB_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(on_tint.hsla())
                .whitespace_nowrap()
                .child(t("Of today").to_uppercase()),
        );
    let strip_h = STRIP_PAD_PX * 2.0 + main_h.max(STRIP_SIDE_H_PX);
    let el = div()
        .relative()
        .overflow_hidden()
        .h(px(strip_h))
        .flex_none()
        .rounded(px(crate::style::radius(STRIP_RADIUS_PX)))
        .bg(fill.hsla())
        .child(
            shape_div(mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                .absolute()
                .right(px(-STRIP_SUNNY_BLEED_PX))
                .top(px(-STRIP_SUNNY_BLEED_PX)),
        )
        .child(div().relative().h_full().p(px(STRIP_PAD_PX)).row().items_center().child(main).child(side_el));
    (el.into_any_element(), strip_h)
}

/// One weekday's label: today's is heavier and in the accent (with the value
/// above its bar), so the day reads as today without relying on colour.
fn day_label(d: NaiveDate, is_today: bool, accent: Color, palette: &MandaraPalette) -> Div {
    div()
        .h(px(DAY_LABEL_H))
        .flex()
        .items_center()
        .justify_center()
        .line_height(gpui::relative(1.0))
        .text_size(px(text::LABEL))
        .font_weight(if is_today { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
        .text_color(if is_today { accent.hsla() } else { palette.on_surface_variant.hsla() })
        .child(mandara_i18n::tr(weekday_short(d)))
}

/// The seven-day chart section: one honest column per day, scaled to the
/// busiest day (never under an hour), today in the accent, zero days a
/// faint baseline tick. Today's total is stated by the giant, so no
/// value sits above its bar; the eyebrow's figure is the daily average.
fn chart_section(days: &[(NaiveDate, u64)], today: NaiveDate, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let max = days.iter().map(|(_, s)| *s).max().unwrap_or(0).max(SECS_PER_HOUR);
    let zero_tick = palette.on_surface_variant.with_alpha(ZERO_TICK_ALPHA);
    let bars = days.iter().map(|(d, secs)| {
        let frac = *secs as f32 / max as f32;
        let zero = *secs == 0;
        let h = if zero { ZERO_BAR_H } else { (frac * CHART_TRACK_H).max(MIN_BAR_PX) };
        let is_today = *d == today;
        let fill = if zero { zero_tick } else if is_today { accent } else { accent.with_alpha(BAR_REST_ALPHA) };
        div()
            .flex_1()
            .min_w(px(ZERO_PX))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .w(px(BAR_W))
                    .h(px(CHART_TRACK_H))
                    .flex_none()
                    .rounded(px(crate::style::radius(BAR_RADIUS)))
                    .bg(wash(WASH_FAINT, palette).hsla())
                    .flex()
                    .flex_col()
                    .justify_end()
                    .child(div().w_full().h(px(h)).rounded(px(crate::style::radius(BAR_RADIUS))).bg(fill.hsla())),
            )
            .child(div().mt(px(DAY_LABEL_GAP_PX)).child(day_label(*d, is_today, accent, palette)))
    });
    let avg = days.iter().map(|(_, s)| *s).sum::<u64>() / days.len().max(1) as u64;
    let avg_fig = if days.iter().all(|(_, s)| *s == 0) {
        t("Avg —").to_string()
    } else {
        tf("Avg {avg}", &[("avg", &hm(avg))]).to_string()
    };
    div()
        .flex()
        .flex_col()
        .child(eyebrow_row(t("Last 7 days").to_string(), Some(avg_fig), mono, palette))
        .child(
            div()
                .mt(px(SECTION_GAP_PX))
                .rounded(px(crate::style::radius(CHART_CARD_RADIUS)))
                .bg(palette.surface_container_low.hsla())
                .p(px(CHART_CARD_PAD_PX))
                .child(
                    div()
                        .rounded(px(crate::style::radius(CHART_WELL_RADIUS)))
                        .bg(palette.surface_container.hsla())
                        .px(px(CHART_WELL_PAD_X))
                        .pt(px(CHART_WELL_TOP_PX))
                        .pb(px(CHART_WELL_BOTTOM_PX))
                        .flex()
                        .items_end()
                        .children(bars),
                ),
        )
        .into_any_element()
}

/// One app's separated pill row: its icon seat, name over a proportional
/// meter, and its time at the right — with the app-limit state beside
/// the time when one is set for this app.
fn app_row(app: &str, secs: u64, max: u64, limit_min: Option<u32>, accent: Color, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
    let cap = limit_min.filter(|&m| m > 0).map(|m| u64::from(m) * SECS_PER_MIN);
    let over = cap.is_some_and(|c| secs > c);
    let meter_from = if over { readable(palette.urgent_coral, palette) } else { accent.with_alpha(APP_METER_ALPHA) };
    let state: Option<(String, Color)> = cap.map(|c| {
        if over {
            (t("Over limit").to_uppercase(), readable(palette.urgent_coral, palette))
        } else {
            (tf("{time} left", &[("time", &hm(c - secs))]).to_uppercase(), palette.on_surface_variant)
        }
    });
    div()
        .h(px(APP_ROW_H))
        .flex_none()
        .rounded_full()
        .bg(palette.surface_container_low.hsla())
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .pl(px(APP_ROW_PAD_L))
        .pr(px(APP_ROW_PAD_R))
        .child(
            div()
                .size(px(APP_SEAT))
                .flex_none()
                .rounded(px(crate::style::radius(APP_SEAT_RADIUS)))
                .bg(palette.surface_container_high.hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(super::workspaces::app_icon(app, APP_ICON, palette.on_surface_variant, false, palette)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .flex()
                .flex_col()
                .child(div().truncate().whitespace_nowrap().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(super::window::app_name(app)))
                .child(div().mt(px(APP_METER_GAP_PX)).child(meter(named_id("screen-app", app), secs as f32 / max as f32, APP_METER_H, meter_from, partner(meter_from), palette))),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .child(div().font_features(tabular_nums()).text_size(px(text::LABEL)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(ltr_isolate(&hm(secs))))
                .when_some(state, |el, (text, color)| {
                    el.mt(px(APP_STATE_GAP_PX)).child(
                        div()
                            .font_family(mono.clone())
                            .text_size(px(APP_STATE_TEXT_PX))
                            .font_weight(FontWeight::BOLD)
                            .text_color(color.hsla())
                            .whitespace_nowrap()
                            .child(text),
                    )
                }),
        )
        .into_any_element()
}

/// The apps section height for `n` shown rows.
fn apps_section_h(n: usize) -> f32 {
    if n == 0 {
        0.0
    } else {
        EYEBROW_H_PX + SECTION_GAP_PX + n as f32 * APP_ROW_H + (n - 1) as f32 * APP_ROW_GAP
    }
}

/// The footer's tracking pill: the one filled primary button while
/// paused (Resume), a tonal pill while recording (Pause); its corners
/// tighten while pressed.
fn track_footer_button(tracking: bool, palette: &MandaraPalette) -> gpui::Stateful<Div> {
    if tracking {
        let hover = palette.surface_container_high.with_lightness((palette.surface_container_high.lightness() + FOOTER_HOVER_LIFT).min(1.0));
        div()
            .id("st-pause")
            .h(px(FOOTER_H))
            .px(px(tokens::LG))
            .flex_none()
            .rounded_full()
            .bg(palette.surface_container_high.hsla())
            .row()
            .items_center()
            .gap(px(tokens::SM))
            .cursor_pointer()
            .hover(move |s| s.bg(hover.hsla()))
            .active(|s| s.rounded(px(crate::style::radius(FOOTER_PRESS_RADIUS_PX))))
            .child(icon("pause", SMALL_ICON_PX, palette.on_surface))
            .child(div().text_size(px(FOOTER_BTN_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("Pause")))
            .on_click(|_, _, cx| update_config(cx, |c| c.screen_time.track = false))
    } else {
        let hover = palette.primary.with_lightness((palette.primary.lightness() + FOOTER_HOVER_LIFT).min(1.0));
        div()
            .id("st-resume")
            .h(px(FOOTER_H))
            .px(px(tokens::LG))
            .flex_none()
            .rounded_full()
            .bg(palette.primary.hsla())
            .row()
            .items_center()
            .gap(px(tokens::SM))
            .cursor_pointer()
            .hover(move |s| s.bg(hover.hsla()))
            .active(|s| s.rounded(px(crate::style::radius(FOOTER_PRESS_RADIUS_PX))))
            .child(icon("play", SMALL_ICON_PX, palette.on_primary))
            .child(div().text_size(px(FOOTER_BTN_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_primary.hsla()).child(t("Resume")))
            .on_click(|_, _, cx| update_config(cx, |c| c.screen_time.track = true))
    }
}

/// The footer: the privacy line, stated once, and the tracking pill.
fn footer_row(tracking: bool, palette: &MandaraPalette) -> Div {
    div()
        .h(px(FOOTER_H))
        .flex_none()
        .row()
        .items_center()
        .justify_between()
        .gap(px(tokens::MD))
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .text_size(px(text::CAPTION))
                .text_color(palette.on_surface_variant.hsla())
                .child(icon("shield", SMALL_ICON_PX, palette.on_surface_variant))
                .child(div().min_w(px(ZERO_PX)).truncate().whitespace_nowrap().child(t("Private · recorded only on this computer"))),
        )
        .child(track_footer_button(tracking, palette))
}

/// The panel's exact height: padding plus every block and the gaps
/// between them (GPUI heights here are content-box, so each block is
/// accounted).
fn panel_height(giant_h: f32, strip_h: Option<f32>, apps: usize) -> f32 {
    let strip = strip_h.map_or(0.0, |h| GAP + h);
    let apps = if apps > 0 { GAP + apps_section_h(apps) } else { 0.0 };
    PAD * 2.0 + HEADER_H + GAP + giant_h + strip + GAP + CHART_SECTION_H + apps + GAP + FOOTER_H
}

fn panel_view(p: mandara_plugins::PanelCx, size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>) -> impl Fn(&MandaraPalette, &mut Window, &mut App) -> AnyElement {
    move |palette, _, cx| {
        let cfg = config(cx).read(cx).snapshot();
        let store = snapshot(cx);
        let today = Local::now().date_naive();
        let total = store.total(today);
        let top: Vec<(String, u64)> = store.top(today).into_iter().take(TOP_APPS).collect();
        let accent = readable(palette.primary, palette);
        let tracking = cfg.screen_time.track;
        let limit = cfg.screen_time.daily_limit_min;
        let days = store.last_days(today, WEEK);
        let week_avg = days.iter().map(|(_, s)| *s).sum::<u64>() / days.len().max(1) as u64;
        let mono = fonts(cx).mono;
        let (sub, live_kind) = live_line(cx, tracking);
        let (giant_el, giant_h) = giant_block(total, limit, tracking, week_avg, today, palette, &mono);
        let over = sub_state(total, limit, tracking) == SubState::OverLimit;
        let strip = top.first().map(|(app, secs)| strip_el(app, *secs, total, over, palette, &mono));
        let strip_h = strip.as_ref().map(|(_, h)| *h);
        size_cell.set(size(px(PANEL_W), px(panel_height(giant_h, strip_h, top.len()))));
        let max_app = top.first().map(|(_, s)| *s).unwrap_or(1).max(1);
        let app_limit = |app: &str| cfg.screen_time.app_limits.iter().find(|(k, _)| k.eq_ignore_ascii_case(app)).map(|(_, m)| *m);
        let mut blocks: Vec<AnyElement> = vec![panel_header(sub, live_kind, palette, &mono).into_any_element(), giant_el];
        if let Some((strip_el, _)) = strip {
            blocks.push(strip_el);
        }
        blocks.push(chart_section(&days, today, palette, &mono));
        if !top.is_empty() {
            let rows: Vec<AnyElement> = top.iter().map(|(app, secs)| app_row(app, *secs, max_app, app_limit(app), accent, palette, &mono)).collect();
            blocks.push(
                div()
                    .flex()
                    .flex_col()
                    .child(eyebrow_row(t("Top apps today").to_string(), Some(format!("{:02}", top.len())), &mono, palette))
                    .child(div().mt(px(SECTION_GAP_PX)).flex().flex_col().gap(px(APP_ROW_GAP)).children(rows))
                    .into_any_element(),
            );
        }
        blocks.push(footer_row(tracking, palette).into_any_element());
        div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .children(blocks.into_iter().enumerate().map(|(i, b)| reveal(&p, i, b)))
            .into_any_element()
    }
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Screen time"), tk("How long you spend in each app, per day, with limits"), Some(Zone::Right)).opt_in(), |window, cx, panel_cx| {
        let bar = fn_view(
            Some(Duration::from_secs(SECS_PER_MIN)),
            |palette, _, cx| {
                let day = Local::now().date_naive();
                let total = tracker(cx).map(|tracker| tracker.read(cx).total_today(day, Instant::now())).unwrap_or_else(|| load().total(day));
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(icon("timer", crate::style::bar_icon(BAR_ICON_PX), palette.on_surface))
                    .when(total >= SECS_PER_MIN, |el| el.child(div().font_features(tabular_nums()).child(hm(total))))
                    .into_any_element()
            },
            window,
            cx,
        );
        if let Some(t) = tracker(cx) {
            super::follow(&bar, &t, cx);
        }
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(panel_height(GIANT_EST_H, Some(STRIP_EST_H), 0)))));
        let panel = fn_view(Some(Duration::from_secs(SECS_PER_MIN)), panel_view(panel_cx.clone(), size_cell.clone()), window, cx);
        // The panel follows the tracker like the bar chip does, so the
        // live line and totals track focus changes and resets at once.
        if let Some(t) = tracker(cx) {
            super::follow(&panel, &t, cx);
        }
        PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view: panel, size: size_cell }), ..PluginInstance::empty() }
    });
    r.command(
        ID,
        CommandSpec::new("screentime today", tk("Today's screen time per app"), |_, cx| {
            let s = snapshot(cx);
            let today = Local::now().date_naive();
            Ok(json!({ "date": today.to_string(), "total_seconds": s.total(today), "total": hm(s.total(today)), "apps": s.top(today).into_iter().map(|(a, secs)| json!({ "app": a, "seconds": secs, "time": hm(secs) })).collect::<Vec<_>>() }))
        }),
    );
    r.command(
        ID,
        CommandSpec::new("screentime week", tk("Screen time of the last seven days"), |_, cx| {
            let s = snapshot(cx);
            let days = s.last_days(Local::now().date_naive(), WEEK);
            Ok(json!(days.into_iter().map(|(d, secs)| json!({ "date": d.to_string(), "seconds": secs, "time": hm(secs) })).collect::<Vec<_>>()))
        }),
    );
    r.command(
        ID,
        CommandSpec::new("screentime app", tk("One app's screen time over the last seven days"), |a, cx| {
            let app = a.rest(0);
            let s = snapshot(cx);
            let today = Local::now().date_naive();
            let days: Vec<serde_json::Value> = (0..WEEK as u64)
                .rev()
                .filter_map(|b| today.checked_sub_days(chrono::Days::new(b)))
                .map(|d| {
                    let secs = s.day(d).and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(app.trim())).map(|(_, v)| *v)).unwrap_or(0);
                    json!({ "date": d.to_string(), "seconds": secs, "time": hm(secs) })
                })
                .collect();
            Ok(json!({ "app": app.trim(), "days": days }))
        })
        .arg(ArgSpec::required("app", ArgKind::String, tk("app id, e.g. firefox"))),
    );
    r.command(
        ID,
        CommandSpec::new("screentime reset", tk("Forget recorded screen time (today, or all)"), |a, cx| {
            let all = a.get(0) == Some("all");
            let Some(t) = tracker(cx) else { return Err(t("Screen time is not running").to_string()) };
            let store = t.update(cx, |tr, cx| {
                if all {
                    tr.store.days.clear();
                } else {
                    tr.store.days.remove(&Local::now().date_naive().to_string());
                }
                tr.notified.clear();
                cx.notify();
                tr.store.clone()
            });
            save(&store);
            Ok(json!({ "reset": if all { "all" } else { "today" } }))
        })
        .arg(ArgSpec::required("scope", ArgKind::Enum, tk("today or all")).choices(&["today", "all"])),
    );
    r.command(
        ID,
        CommandSpec::new("screentime track", tk("Pause or resume recording screen time"), |a, cx| {
            let on = match a.str(0)? {
                "on" => true,
                "off" => false,
                _ => !config(cx).read(cx).get().screen_time.track,
            };
            update_config(cx, |c| c.screen_time.track = on);
            Ok(json!({ "tracking": on }))
        })
        .arg(ArgSpec::required("state", ArgKind::Enum, tk("on, off or toggle")).choices(&["on", "off", "toggle"])),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn store_adds_ranks_and_prunes() {
        let mut s = Store::default();
        s.add(d("2026-10-27"), "zed", 600);
        s.add(d("2026-10-27"), "firefox", 900);
        s.add(d("2026-10-27"), "zed", 600);
        s.add(d("2026-10-20"), "zed", 60);
        s.add(d("2026-10-27"), "", 99);
        assert_eq!(s.total(d("2026-10-27")), 2100);
        assert_eq!(s.top(d("2026-10-27"))[0], ("zed".to_string(), 1200));
        let week = s.last_days(d("2026-10-27"), 7);
        assert_eq!(week.len(), 7);
        assert_eq!(week.last().unwrap().1, 2100);
        assert_eq!(week.first().unwrap().0, d("2026-10-21"));
        s.prune(d("2026-10-27"), 3);
        assert!(s.day(d("2026-10-20")).is_none() && s.day(d("2026-10-27")).is_some());
    }

    #[test]
    fn tracker_books_focus_and_skips_excluded() {
        let cfg = ScreenTimeConfig { exclude: vec!["Secret".into()], ..ScreenTimeConfig::default() };
        let mut tr = Tracker { store: Store::default(), current: None, idle: false, dirty: false, saved_at: Instant::now(), notified: BTreeSet::new() };
        let mut notified = BTreeSet::new();
        let limits = ScreenTimeConfig { daily_limit_min: 1, ..ScreenTimeConfig::default() };
        let mut big = Store::default();
        big.add(Local::now().date_naive(), "zed", 120);
        assert_eq!(due_limits(&big, &mut notified, &limits, Local::now().date_naive()).len(), 1);
        assert!(due_limits(&big, &mut notified, &limits, Local::now().date_naive()).is_empty(), "announced once a day");
        tr.focus(Some("secret".into()), &cfg);
        assert!(tr.current.is_none());
        tr.focus(Some("zed".into()), &cfg);
        tr.current.as_mut().unwrap().1 -= Duration::from_secs(5);
        tr.focus(None, &cfg);
        assert_eq!(tr.store.total(Local::now().date_naive()), 5);
        // Idle time isn't booked.
        tr.focus(Some("zed".into()), &cfg);
        tr.idle = true;
        tr.current.as_mut().unwrap().1 -= Duration::from_secs(30);
        tr.flush(&cfg);
        assert_eq!(tr.store.total(Local::now().date_naive()), 5);
    }

    #[test]
    fn today_readout_borrows_history_and_excludes_idle_or_suspend_gaps() {
        let day = d("2026-10-27");
        let at = Instant::now();
        let mut store = Store::default();
        store.add(day, "editor", 120);
        store.add(d("2026-10-26"), "browser", 900);
        let mut tracker = Tracker { store, current: Some(("editor".into(), at)), idle: false, dirty: false, saved_at: at, notified: BTreeSet::new() };
        assert_eq!(tracker.total_today(day, at + Duration::from_secs(5)), 125);
        assert_eq!(tracker.store.total(day), 120, "a readout must not book time");
        assert_eq!(tracker.store.total(d("2026-10-26")), 900);
        tracker.idle = true;
        assert_eq!(tracker.total_today(day, at + Duration::from_secs(5)), 120);
        tracker.idle = false;
        assert_eq!(tracker.total_today(day, at + MAX_STEP + Duration::from_secs(1)), 120);
        tracker.current = None;
        assert_eq!(tracker.total_today(day, at + Duration::from_secs(5)), 120);
    }

    #[test]
    fn durations_read_well() {
        assert_eq!(hm(0), "0m");
        assert_eq!(hm(30), "<1m");
        assert_eq!(hm(14 * 60), "14m");
        assert_eq!(hm(2 * 3600 + 5 * 60), "2h 05m");
    }

    #[test]
    fn excluding_the_focused_app_stops_counting_at_once() {
        // What the config observer does when `exclude` changes.
        let mut tr = Tracker { store: Store::default(), current: None, idle: false, dirty: false, saved_at: Instant::now(), notified: BTreeSet::new() };
        let open = ScreenTimeConfig::default();
        tr.focus(Some("zed".into()), &open);
        assert!(tr.current.is_some());
        let closed = ScreenTimeConfig { exclude: vec!["Zed".into()], ..ScreenTimeConfig::default() };
        let current = tr.current.as_ref().map(|(a, _)| a.clone());
        tr.focus(current, &closed);
        assert!(tr.current.is_none(), "an excluded app no longer counts");
        // Removing it again resumes on the next focus.
        tr.focus(Some("zed".into()), &open);
        assert!(tr.current.is_some());
    }

    #[test]
    fn panel_height_is_the_sum_of_its_blocks() {
        let bare = panel_height(50.0, None, 0);
        assert_eq!(bare, PAD * 2.0 + HEADER_H + GAP + 50.0 + GAP + CHART_SECTION_H + GAP + FOOTER_H);
        assert_eq!(panel_height(50.0, Some(90.0), 0), bare + GAP + 90.0);
        assert_eq!(panel_height(50.0, None, 1), bare + GAP + apps_section_h(1));
        assert_eq!(panel_height(50.0, None, TOP_APPS), bare + GAP + apps_section_h(TOP_APPS));
        assert_eq!(apps_section_h(0), 0.0);
        assert_eq!(apps_section_h(3), EYEBROW_H_PX + SECTION_GAP_PX + 3.0 * APP_ROW_H + 2.0 * APP_ROW_GAP);
    }

    #[test]
    fn sub_row_state_follows_tracking_and_the_daily_limit() {
        assert_eq!(sub_state(0, 0, false), SubState::Paused);
        assert_eq!(sub_state(u64::MAX, 720, false), SubState::Paused);
        assert_eq!(sub_state(0, 0, true), SubState::Recording);
        assert_eq!(sub_state(3600, 60, true), SubState::OverLimit);
        assert_eq!(sub_state(3599, 60, true), SubState::Recording);
        assert_eq!(sub_state(u64::MAX, 0, true), SubState::Recording);
    }

    #[test]
    fn giant_word_sizes_to_the_panel_and_never_truncates_the_duration() {
        let (px, long) = giant_px("Today", "3h 42m");
        assert!(px > 30.0 && px <= GIANT_MAX_PX && !long);
        let (px, long) = giant_px("Today", "12h 05m");
        assert!(px > 20.0 && !long);
        let (_, long) = giant_px("Today", "1234567890123456h 05m");
        assert!(long);
    }
}
