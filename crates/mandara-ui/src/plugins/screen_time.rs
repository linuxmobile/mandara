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
use gpui::{AnyElement, App, AppContext as _, Div, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::FluentBuilder as _, px, size};
use mandara_config::workflow::ScreenTimeConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::toplevels::ToplevelCommand;
use mandara_theme::{Color, MandaraPalette};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::fn_view;
use super::panel_fx::{SECTION_H_PX, SMALL_ICON_PX, WASH_FAINT, empty_state, meter, partner, readable, rim, section, wash};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::tabular_nums;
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

// ── Layout (Material 3 Expressive) ───────────────────────────────────────
//
// Tonal cards with generous radii, one strong tone (the header's glyph
// seat), grouped rows without dividers, and one hero: today's total.

/// Panel width, its inner padding and the gap between its blocks.
const PANEL_W: f32 = 360.0;
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Outer cards: their corner radius.
const CARD_RADIUS: f32 = 20.0;
/// Padding inside the hero + chart card and inside the app list card.
const HERO_PAD: f32 = 12.0;
const APPS_PAD: f32 = 10.0;
/// Radius of a nested block (an icon seat, the chart well) inside a card.
const INNER_RADIUS: f32 = tokens::MD + 2.0;
/// A seat's glyph as a share of the seat's side.
const SEAT_GLYPH_SHARE: f32 = 0.5;

/// The header: its height, the glyph seat and the gap to the titles.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = 14.0;

/// The hero: the duration set large, the fixed block it shares with the
/// busiest app row, and that row's icon.
const HERO_TEXT: f32 = 34.0;
const HERO_LINE: f32 = 38.0;
const HERO_APP_H: f32 = 20.0;
const HERO_APP_ICON: f32 = 18.0;
/// The number, 14 px of air and the busiest app row.
const HERO_BLOCK_H: f32 = HERO_LINE + 14.0 + HERO_APP_H;
/// The daily-limit block (its 6 px margin above, meter, gap and label).
const LIMIT_METER_H: f32 = 5.0;
const LIMIT_GAP: f32 = 4.0;
const LIMIT_LABEL_H: f32 = 14.0;
const LIMIT_H: f32 = 6.0 + LIMIT_METER_H + LIMIT_GAP + LIMIT_LABEL_H;

/// The weekly chart: the plot (value, bars and weekday rows) and the gap
/// between them, the bar width and radius, and the well's inset.
const CHART_H: f32 = 96.0;
const DAY_VALUE_H: f32 = 14.0;
const DAY_LABEL_H: f32 = 16.0;
const COLUMN_GAP: f32 = 4.0;
const CHART_TRACK_H: f32 = CHART_H - DAY_VALUE_H - DAY_LABEL_H - COLUMN_GAP * 2.0;
const BAR_W: f32 = 20.0;
const BAR_RADIUS: f32 = 6.0;
/// A past day's bar: the accent at this alpha; today is the solid accent.
const BAR_REST_ALPHA: f32 = 0.4;
/// The chart well: the plot plus an 8 px inset.
const CHART_INSET: f32 = 8.0;
const CHART_WELL_H: f32 = CHART_H + CHART_INSET * 2.0;
/// Gap between a card's blocks and its section label.
const CARD_GAP: f32 = tokens::SM;
/// Shortest bar drawn for a day with any time, logical px.
const MIN_BAR_PX: f32 = 3.0;

/// An app row: its height, icon seat and glyph, meter, the gap between rows
/// and the card's inner rhythm.
const APP_ROW_H: f32 = 44.0;
const APP_SEAT: f32 = 32.0;
const APP_ICON: f32 = 22.0;
const APP_METER_H: f32 = 4.0;
const APP_ROW_GAP: f32 = 2.0;
const APPS_GAP: f32 = 6.0;

/// The panel's shortest body (the empty state) and its footer.
const EMPTY_H: f32 = 150.0;
const FOOTER_H: f32 = 22.0;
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

// ── Panel ────────────────────────────────────────────────────────────────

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

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill, without [`super::panel_fx::glass_card`]'s sheen.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in `ink`
/// at [`SEAT_GLYPH_SHARE`] of its side.
fn seat(icon_name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div().size(px(side)).flex_none().rounded(px(crate::style::radius(INNER_RADIUS))).bg(fill.hsla()).flex().items_center().justify_center().child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

/// The header: the glyph seat in the one strong tone, the title, the
/// supporting line and the tracking action.
fn panel_header(subtitle: SharedString, toggle: gpui::Stateful<Div>, palette: &MandaraPalette) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("timer", HEADER_SEAT, palette.primary_container, readable(palette.primary, palette)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(palette.on_surface.hsla()).child(t("Screen time")))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(subtitle)),
        )
        .child(toggle)
}

/// Today's total set large over the busiest app (or why there is nothing)
/// and, when one is set, the daily-limit meter.
fn hero_block(total: u64, top: Option<(&str, u64)>, limit: u32, tracking: bool, accent: Color, palette: &MandaraPalette) -> Div {
    let app = div().h(px(HERO_APP_H)).row().items_center().gap(px(tokens::SM));
    let app = match top {
        Some((id, secs)) => app
            .child(super::workspaces::app_icon(id, HERO_APP_ICON, palette.on_surface_variant, false, palette))
            .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(super::window::app_name(id)))
            .child(div().flex_none().font_features(tabular_nums()).text_size(px(text::LABEL)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(ltr_isolate(&hm(secs)))),
        None => app.child(icon("timer", HERO_APP_ICON, palette.on_surface_variant)).child(
            div()
                .text_size(px(text::BODY_S))
                .text_color(palette.on_surface_variant.hsla())
                .child(if tracking { t("Nothing yet today") } else { t("Tracking is paused") }),
        ),
    };
    let mut block = div().flex().flex_col().child(
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(div().font_features(tabular_nums()).line_height(gpui::relative(1.1)).text_size(px(HERO_TEXT)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(ltr_isolate(&hm(total))))
            .child(app),
    );
    if limit > 0 {
        let cap = u64::from(limit) * SECS_PER_MIN;
        block = block.child(
            div()
                .mt(px(6.0))
                .flex()
                .flex_col()
                .gap(px(LIMIT_GAP))
                .child(meter(total as f32 / cap as f32, LIMIT_METER_H, accent, partner(accent), palette))
                .child(
                    div()
                        .h(px(LIMIT_LABEL_H))
                        .line_height(gpui::relative(1.2))
                        .text_size(px(text::LABEL))
                        .text_color(palette.on_surface_variant.hsla())
                        .child(tf("of {limit} daily limit", &[("limit", &hm(cap))])),
                ),
        );
    }
    block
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

/// The seven-day chart: one honest column per day, scaled to the busiest day
/// (never under an hour), today in the accent with its value above the bar.
fn week_chart(days: &[(NaiveDate, u64)], today: NaiveDate, palette: &MandaraPalette) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let max = days.iter().map(|(_, s)| *s).max().unwrap_or(0).max(SECS_PER_HOUR);
    let bars = days.iter().map(|(d, secs)| {
        let frac = *secs as f32 / max as f32;
        let h = if *secs == 0 { 0.0 } else { (frac * CHART_TRACK_H).max(MIN_BAR_PX) };
        let is_today = *d == today;
        let fill = if is_today { accent } else { accent.with_alpha(BAR_REST_ALPHA) };
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .child(
                div()
                    .h(px(DAY_VALUE_H))
                    .line_height(gpui::relative(1.0))
                    .font_features(tabular_nums())
                    .text_size(px(text::LABEL))
                    .text_color(palette.on_surface_variant.hsla())
                    .when(is_today, |el| el.child(ltr_isolate(&hm(*secs)))),
            )
            .child(
                div()
                    .w(px(BAR_W))
                    .flex_1()
                    .rounded(px(crate::style::radius(BAR_RADIUS)))
                    .bg(wash(WASH_FAINT, palette).hsla())
                    .flex()
                    .flex_col()
                    .justify_end()
                    .child(div().w_full().h(px(h)).rounded(px(crate::style::radius(BAR_RADIUS))).bg(fill.hsla())),
            )
            .child(day_label(*d, is_today, accent, palette))
    });
    div().h(px(CHART_H)).flex().items_end().children(bars).into_any_element()
}

/// The chart inside its inset well.
fn chart_well(days: &[(NaiveDate, u64)], today: NaiveDate, palette: &MandaraPalette) -> AnyElement {
    div().p(px(8.0)).rounded(px(crate::style::radius(INNER_RADIUS))).bg(palette.surface_container.hsla()).child(week_chart(days, today, palette)).into_any_element()
}

/// One app's row: its icon seat, name and duration over a proportional
/// meter.
fn app_row(app: &str, secs: u64, max: u64, accent: Color, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(APP_ROW_H))
        .row()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .size(px(APP_SEAT))
                .flex_none()
                .rounded(px(crate::style::radius(INNER_RADIUS)))
                .bg(palette.surface_container_high.hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(super::workspaces::app_icon(app, APP_ICON, palette.on_surface_variant, false, palette)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .row()
                        .items_center()
                        .justify_between()
                        .child(div().truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface.hsla()).child(super::window::app_name(app)))
                        .child(div().flex_none().font_features(tabular_nums()).text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(ltr_isolate(&hm(secs)))),
                )
                .child(meter(secs as f32 / max as f32, APP_METER_H, accent.with_alpha(0.9), partner(accent), palette)),
        )
        .into_any_element()
}

/// The top apps today, grouped in one tonal card.
fn apps_card(top: &[(String, u64)], accent: Color, palette: &MandaraPalette) -> AnyElement {
    let max = top.first().map(|(_, s)| *s).unwrap_or(1).max(1);
    tonal_card(palette.surface_container_low, palette)
        .p(px(APPS_PAD))
        .flex()
        .flex_col()
        .gap(px(APPS_GAP))
        .child(section(t("TOP APPS TODAY"), palette, None))
        .child(div().flex().flex_col().gap(px(APP_ROW_GAP)).children(top.iter().map(|(app, secs)| app_row(app, *secs, max, accent, palette))))
        .into_any_element()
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
        let subtitle: SharedString = if tracking { t("Today · stays on this computer").into() } else { t("Tracking is paused").into() };
        let toggle = super::panel_fx::pill_button("st-track", Some(if tracking { "pause" } else { "play" }), if tracking { t("Pause") } else { t("Resume") }, accent, palette, move |_, cx| {
            update_config(cx, |c| c.screen_time.track = !tracking);
        });
        let limit = cfg.screen_time.daily_limit_min;
        let days = store.last_days(today, WEEK);
        let empty = total == 0 && days.iter().all(|(_, s)| *s == 0);
        let busiest = top.first().map(|(app, secs)| (app.as_str(), *secs));
        let hero_h = HERO_PAD * 2.0 + HERO_BLOCK_H + if limit > 0 { LIMIT_H } else { 0.0 };
        let chart_h = hero_h + CARD_GAP + SECTION_H_PX + CARD_GAP + CHART_WELL_H;
        let apps_h = APPS_PAD * 2.0 + SECTION_H_PX + APPS_GAP + top.len() as f32 * APP_ROW_H + top.len().saturating_sub(1) as f32 * APP_ROW_GAP;
        let body_h = if empty {
            EMPTY_H
        } else if top.is_empty() {
            chart_h
        } else {
            chart_h + GAP + apps_h
        };
        size_cell.set(size(px(PANEL_W), px(PAD * 2.0 + HEADER_H + GAP + body_h + GAP + FOOTER_H)));
        let body = if empty {
            tonal_card(palette.surface_container_low, palette)
                .child(empty_state("timer", if tracking { t("Nothing yet today") } else { t("Tracking is paused") }, t("Time spent in each app shows up here"), EMPTY_H, palette))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(GAP))
                .child(
                    tonal_card(palette.surface_container_low, palette)
                        .p(px(HERO_PAD))
                        .flex()
                        .flex_col()
                        .gap(px(CARD_GAP))
                        .child(hero_block(total, busiest, limit, tracking, accent, palette))
                        .child(section(t("LAST 7 DAYS"), palette, None))
                        .child(chart_well(&days, today, palette)),
                )
                .when(!top.is_empty(), |el| el.child(apps_card(&top, accent, palette)))
                .into_any_element()
        };
        div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .child(reveal(&p, 0, panel_header(subtitle, toggle, palette)))
            .child(div().h(px(GAP)))
            .child(reveal(&p, 1, body))
            .child(div().h(px(GAP)))
            .child(
                div()
                    .h(px(FOOTER_H))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(text::LABEL))
                    .text_color(palette.on_surface_variant.hsla())
                    .child(icon("shield", SMALL_ICON_PX, palette.on_surface_variant))
                    .child(t("Private: recorded only on this computer")),
            )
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
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(PAD * 2.0 + HEADER_H + GAP + EMPTY_H + GAP + FOOTER_H))));
        let panel = fn_view(Some(Duration::from_secs(SECS_PER_MIN)), panel_view(panel_cx.clone(), size_cell.clone()), window, cx);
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
}
