//! Desktop widgets on the software wallpaper canvas (`[desktop.widgets]`,
//! [`mandara_config::desktop_widgets`]): hero clocks, weather, the calendar
//! and the rest of the placed collection.
//!
//! Each widget owns two planes of its output's canvas, sized to what it
//! draws: a *static* plane (repainted when its content key changes — the
//! minute for clocks) and a *live* plane for what changes in between
//! (seconds, a moving progress line). Widgets set `behind` sit between the
//! wallpaper and the depth subject, the others above it.
//!
//! Nothing here runs without enabled widgets: an empty list adds no plane
//! and no wake-up. Live work also waits for the desktop to be visible on
//! that output (no fullscreen / tiled window over it, not locked).

mod cache_key;
pub mod actions;
pub mod date_cards;
pub mod datecal;
pub mod draw;
pub mod empty;
pub mod faces;
pub mod feeds;
pub mod frame;
pub mod gallery;
pub mod identity;
pub mod info;
pub mod layout;
pub mod lingo;
pub mod media_view;
pub mod passive;
pub mod productivity;
pub mod progress;
pub mod sky;
pub mod texts;
pub mod weather_cards;
pub mod weather_more;

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike as _, Local, Timelike as _};
use image::RgbImage;
use mandara_config::Units;
use mandara_config::desktop_widgets::{ClockFace, ClockWidget, Depth, DesktopWidget, Insets, WidgetKind, ranges};
use mandara_core::shm_canvas::{Place, Planes, Rect, snap};
use mandara_i18n::tk;
use mandara_theme::Color;
use tiny_skia::Pixmap;

use self::draw::{Inks, Measurer, Style};
use self::layout::{ClockStrings, Composition};
use self::lingo::Lingo;
use crate::backdrop::paint::FontNames;
use crate::lock::paint::TextPainter;

/// Plane index of widget `i`'s static plane (its live plane is the next).
/// The depth clock uses the planes below.
pub const PLANE_BASE: usize = super::video::FILL_PLANE + 1;
/// Slack after a second / minute boundary before redrawing, so the new
/// value is current.
const TICK_SLACK: Duration = Duration::from_millis(15);
const MS_PER_SECOND: i64 = 1000;
const MS_PER_MINUTE: i64 = 60_000;
/// How often the system stats tiles re-read the machine (glanceable, not
/// a monitor; the mini stats bar reads on the same beat). The repaint
/// bucket is this long in epoch milliseconds, so a settled tile repaints
/// when its bucket rolls over and never wakes the renderer in between.
pub(crate) const STATS_SAMPLE_EVERY: Duration = Duration::from_secs(2);
pub(crate) const STATS_SAMPLE_MS: i64 = 2_000;
/// Samples of history each stats card keeps for its line (about a minute
/// and a quarter at the sample beat) — enough to see a load arrive and
/// settle, small enough to hold in the session cache unseen.
const STATS_HISTORY: usize = 36;
/// The temperature line's ends: a reading at or below the cool end draws
/// on the baseline, at or above the hot end at the top — the same span
/// the heat bars use (20 °C empty, a little past hot full).
const TEMP_GRAPH_LO_C: f32 = 20.0;
const TEMP_GRAPH_HI_C: f32 = 100.0;

/// A temperature as its graph share (`0..=1` between [`TEMP_GRAPH_LO_C`]
/// and [`TEMP_GRAPH_HI_C`]).
fn temp_fraction(celsius: f32) -> f32 {
    ((celsius - TEMP_GRAPH_LO_C) / (TEMP_GRAPH_HI_C - TEMP_GRAPH_LO_C)).clamp(0.0, 1.0)
}
/// Share of a widget the subject may cover before the widget is drawn in
/// front of it instead of behind.
const HIDDEN_BEHIND_COVERAGE: f32 = 0.6;
/// Region around a widget sampled for its automatic ink, as a fraction of
/// the box (centre ± half).
const TONE_HALF: f32 = 0.5;
/// Hours where the part of the day changes.
const MORNING_FROM: u32 = 5;
const AFTERNOON_FROM: u32 = 12;
const EVENING_FROM: u32 = 17;
const NIGHT_FROM: u32 = 21;
const SECONDS_PER_DAY: f32 = 86_400.0;
const SECONDS_PER_HOUR: f32 = 3_600.0;
/// Hours on a 12-hour clock.
const HALF_DAY: u32 = 12;

pub fn planes(i: usize) -> (usize, usize) {
    (PLANE_BASE + 2 * i, PLANE_BASE + 2 * i + 1)
}

pub(crate) fn key(parts: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

/// What the renderer needs from the shell for the widgets.
#[derive(Clone, Debug, PartialEq)]
pub struct WidgetScene {
    /// Enabled widgets the canvas paints, in order.
    pub items: Vec<DesktopWidget>,
    pub on_surface: Color,
    /// `(icon, temperature)` of the current weather, when known.
    pub weather: Option<(&'static str, String)>,
    /// Outputs where the desktop is visible; hidden widgets never schedule ticks.
    pub visible: Vec<String>,
    pub units: Units,
    pub h24: bool,
    pub rtl: bool,
    /// The widget being dragged in edit mode: its planes move with the
    /// pointer as they are (a subsurface move, no repaint) and are painted
    /// once more where it lands.
    pub moving: Option<String>,
    /// The theme's surface (widget plates).
    pub surface: Color,
    /// The weather in full, while a weather widget shows.
    pub forecast: Option<Forecast>,
    /// The World clock plugin's cities (a world clock widget without its
    /// own list shows them).
    pub world_cities: Vec<String>,
    /// The week's first day, days after Monday.
    pub week_start: u32,
    /// What the newer widgets show, filled only while one needs it.
    pub data: WidgetData,
}

/// Data of the widget collection's kinds, from the shell's services.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WidgetData {
    /// Calendar events from today on, soonest first.
    pub events: Vec<EventItem>,
    /// You (the profile card).
    pub me: Option<MeInfo>,
    /// Quick toggles and whether each is on, volume and brightness.
    pub toggles: Vec<(String, bool)>,
    pub levels: Vec<(String, f32)>,
    /// The theme's colours: role name (a catalog key) and `0xRRGGBB`.
    pub palette: Vec<(String, u32)>,
    /// What plays (while a player is loaded and a media widget shows).
    pub media: Option<MediaInfo>,
    pub fetch: Option<FetchInfo>,
    /// Processor, memory and battery for the system stats tiles, sampled
    /// at most every [`STATS_SAMPLE_EVERY`] while one is placed.
    pub stats: Option<StatsInfo>,
    pub screen: Option<ScreenInfo>,
    pub glance: Option<GlanceInfo>,
    /// Each GitHub, exchange rate and AI usage widget's feed, by widget id.
    pub github: std::collections::BTreeMap<String, Feed<Vec<mandara_services::desktop_feeds::ContributionDay>>,
    >,
    pub rates: std::collections::BTreeMap<String, Feed<mandara_services::desktop_feeds::Rates>>,
    pub ai_usage: std::collections::BTreeMap<String, Feed<std::collections::BTreeMap<chrono::NaiveDate, mandara_services::desktop_feeds::DayTokens,
            >,
        >,
    >,
    /// Each To-Do & Notes card's snapshot, by widget id: its list's
    /// counts and shown tasks, and the recent notes.
    pub tasks: std::collections::BTreeMap<String, TasksInfo>,
}

/// One task a To-Do & Notes card shows (its stable id, title and state).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskItem {
    pub id: u64,
    pub title: String,
    pub done: bool,
}

/// One note a To-Do & Notes card shows: its stable id (the `Read`
/// reference), title and its topic's colour (`0xRRGGBB`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoteItem {
    pub id: u64,
    pub title: String,
    pub color: Option<u32>,
}

/// What one To-Do & Notes card shows: how much of its list is done, the
/// tasks to paint (open first, completed after them when shown) and the
/// recent notes, newest first — already capped and truncated by the
/// fill, so painting only lays it out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TasksInfo {
    pub done: usize,
    pub total: usize,
    pub tasks: Vec<TaskItem>,
    pub notes: Vec<NoteItem>,
    /// A tab switch still morphing when this snapshot was filled (the
    /// tab it came from and the switch instant, Unix ms). `None` paints
    /// the settled tabs: previews, the gallery and restarts never morph.
    pub morph: Option<TabMorph>,
}

/// One tab switch of a To-Do & Notes card, for its header morph: the tab
/// it came from (`from_notes`: Notes, else To-Do) toward the widget's
/// current tab, switched at `started_ms` (Unix ms).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct TabMorph {
    pub from_notes: bool,
    pub started_ms: i64,
}

/// Tab switches in flight, by widget id, recorded when a click switches
/// a card's tab ([`crate::desktop_actions`]) and read when the scene
/// fills that card's snapshot. Session-only and pruned on expiry, so a
/// restart settles instantly and nothing is persisted: the tab itself
/// stays on the widget in config.
fn task_morphs() -> &'static Mutex<HashMap<String, TabMorph>> {
    static MORPHS: OnceLock<Mutex<HashMap<String, TabMorph>>> = OnceLock::new();
    MORPHS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Remembers a tab switch of `widget` (from `from_notes`) at `started_ms`
/// (Unix ms), dropping switches that have already settled.
pub fn note_task_tab_switch(widget: &str, from_notes: bool, started_ms: i64) {
    let mut morphs = task_morphs().lock().unwrap_or_else(|e| e.into_inner());
    morphs.retain(|_, m| productivity::morph_active(m, started_ms));
    morphs.insert(widget.into(), TabMorph { from_notes, started_ms });
}

/// The tab switch of `widget` still morphing at `now_ms` (Unix ms), if
/// any; an expired one is forgotten.
pub(crate) fn task_morph(widget: &str, now_ms: i64) -> Option<TabMorph> {
    let mut morphs = task_morphs().lock().unwrap_or_else(|e| e.into_inner());
    let morph = morphs.get(widget).copied()?;
    if productivity::morph_active(&morph, now_ms) { Some(morph) } else { morphs.remove(widget); None }
}

/// The system stats tiles' session sample, kept between scene fills
/// (mirroring [`task_morphs`]): the last readings, when they were taken
/// and the CPU counters they were differenced against. One entry, never
/// persisted, so a restart starts with no CPU tile until its second
/// sample (never a faked `0%`).
#[derive(Debug, Default)]
struct StatsCache {
    sampled_at: Option<Instant>,
    prev_cpu: Option<crate::widgets::system::CpuTimes>,
    readings: StatsInfo,
    /// Recent samples per measure, oldest first, dropped past
    /// [`STATS_HISTORY`]; fractions for the loads and battery, the
    /// [`temp_fraction`] share for the temperature.
    cpu_history: Vec<f32>,
    mem_history: Vec<f32>,
    gpu_history: Vec<f32>,
    temp_history: Vec<f32>,
    battery_history: Vec<f32>,
}

/// One fresh stats read, already differenced where that needs a previous
/// sample (the demo's CPU and memory need none).
#[derive(Clone, Copy, Debug, Default)]
struct StatsRaw {
    /// Processor use, or `None` to difference the CPU counters.
    cpu: Option<f32>,
    mem: Option<f32>,
    /// Memory used and total, bytes (`(0, 0)` when unknown).
    mem_bytes: (u64, u64),
    battery: Option<u8>,
    /// Processor temperature, Celsius.
    temp_c: Option<f32>,
    /// GPU load fraction, when a GPU reports one.
    gpu: Option<f32>,
    /// That GPU's temperature, Celsius.
    gpu_temp_c: Option<f32>,
}

fn stats_cache() -> &'static Mutex<StatsCache> {
    static CACHE: OnceLock<Mutex<StatsCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(StatsCache::default()))
}

impl StatsCache {
    /// Whether a fresh read is due at `now` (no sample yet, or the last
    /// one is at least [`STATS_SAMPLE_EVERY`] old).
    fn due(&self, now: Instant) -> bool {
        self.sampled_at.is_none_or(|t| now.saturating_duration_since(t) >= STATS_SAMPLE_EVERY)
    }

    /// Folds one fresh read into the readings: CPU is the busy fraction
    /// since the previous read (`None` on the first, with nothing to
    /// difference against), unless the read carries one (the demo's);
    /// a failed CPU read keeps the previous counters, so the next good
    /// read still differences over its whole gap. Each reading that is
    /// there joins its card's history; one that isn't leaves the line
    /// where it was. Pure given its inputs, so the interval logic is
    /// testable without `/proc`.
    fn refresh(&mut self, now: Instant, cpu: Option<crate::widgets::system::CpuTimes>, raw: StatsRaw) -> StatsInfo {
        let cpu_pct = raw.cpu.or(match (self.prev_cpu, cpu) {
            (Some(prev), Some(cur)) => Some(crate::widgets::system::cpu_usage(prev, cur)),
            _ => None,
        });
        if cpu.is_some() {
            self.prev_cpu = cpu;
        }
        push_history(&mut self.cpu_history, cpu_pct);
        push_history(&mut self.mem_history, raw.mem);
        push_history(&mut self.gpu_history, raw.gpu);
        push_history(&mut self.temp_history, raw.temp_c.map(temp_fraction));
        push_history(&mut self.battery_history, raw.battery.map(|b| f32::from(b) / 100.0));
        self.readings = StatsInfo {
            cpu: cpu_pct,
            mem: raw.mem,
            battery: raw.battery,
            temp_c: raw.temp_c,
            gpu: raw.gpu,
            gpu_temp_c: raw.gpu_temp_c,
            mem_bytes: raw.mem_bytes,
            cpu_history: self.cpu_history.clone(),
            mem_history: self.mem_history.clone(),
            gpu_history: self.gpu_history.clone(),
            temp_history: self.temp_history.clone(),
            battery_history: self.battery_history.clone(),
        };
        self.sampled_at = Some(now);
        self.readings.clone()
    }
}

/// Appends one sample to a card's history, dropping the oldest past
/// [`STATS_HISTORY`].
fn push_history(history: &mut Vec<f32>, value: Option<f32>) {
    if let Some(v) = value {
        history.push(v.clamp(0.0, 1.0));
        if history.len() > STATS_HISTORY {
            history.drain(..history.len() - STATS_HISTORY);
        }
    }
}

/// The system stats readings at `now`: the cached sample while it is
/// younger than [`STATS_SAMPLE_EVERY`], else a fresh tiny `/proc` +
/// sysfs read (the machine card already reads system info on the thread
/// that fills the scene, and nothing reads while no stats tile is
/// placed). Temperatures come from the same hwmon grouping as the
/// Resources panel; the GPU load is the shared feed's first card that
/// reports one, read without blocking this thread (a stale answer is
/// refreshed in the background for the next sample). Under
/// `MANDARA_RESOURCES_DEMO=1` the readings are the demo's, like the
/// panel's.
pub(crate) fn stats_snapshot(now: Instant) -> StatsInfo {
    let mut cache = stats_cache().lock().unwrap_or_else(|e| e.into_inner());
    if !cache.due(now) {
        return cache.readings.clone();
    }
    let cpu = crate::widgets::system::read_cpu_times();
    let gpu_snap = crate::widgets::gpu_feed::latest(STATS_SAMPLE_EVERY);
    let gpu_pick = gpu_snap.gpus.iter().find(|g| g.load.is_some());
    let (raw_cpu, mem, mem_bytes, temp_c) = if crate::plugins::resources::demo::active() {
        use crate::plugins::resources::demo;
        let (used, total, _, _) = demo::meminfo();
        (Some(demo::cpu_now()), Some(demo::mem_fraction()), (used, total), Some(demo::cpu_temp_c()))
    } else {
        let temps = crate::widgets::sensors::read_temperatures(std::path::Path::new("/"));
        (
            None,
            crate::widgets::system::read_mem_usage(),
            crate::widgets::system::read_mem_used_total(),
            crate::widgets::sensors::cpu_temperature(&temps),
        )
    };
    let battery = crate::widgets::battery::read_battery().map(|b| b.percent);
    cache.refresh(
        now,
        cpu,
        StatsRaw { cpu: raw_cpu, mem, mem_bytes, battery, temp_c, gpu: gpu_pick.and_then(|g| g.load), gpu_temp_c: gpu_pick.and_then(|g| g.temp_c) },
    )
}

/// The frame bucket of `w`'s tab morph at `now_ms` (Unix ms) while it
/// runs, else `None`: repaint keys and wake scheduling name the bucket,
/// so a morphing card repaints per frame and a settled one never wakes
/// (`None` again — one last settled repaint, then idle).
pub(crate) fn tasks_morph_frame(w: &DesktopWidget, scene: &WidgetScene, now_ms: i64) -> Option<i64> {
    if !matches!(w.kind, WidgetKind::Tasks(_)) {
        return None;
    }
    let morph = scene.data.tasks.get(&w.id)?.morph?;
    productivity::morph_active(&morph, now_ms).then(|| now_ms.div_euclid(productivity::TAB_FRAME_MS))
}

/// Something fetched for a widget: what came, why it didn't, or that it's
/// on its way.
#[derive(Clone, Debug, PartialEq)]
pub struct Feed<T> {
    pub value: Option<T>,
    pub error: Option<String>,
    pub loading: bool,
}

impl<T> Default for Feed<T> {
    fn default() -> Self {
        Self { value: None, error: None, loading: false }
    }
}

/// The machine, for the fetch card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FetchInfo {
    pub user: String,
    pub host: String,
    pub os: String,
    pub kernel: String,
    pub desktop: String,
    pub cpu: String,
    pub gpu: String,
    /// Memory used and total, bytes.
    pub memory: (u64, u64),
    pub uptime_s: u64,
    pub shell: String,
    pub screen: String,
    pub logo: Option<layout::Picture>,
}

/// The system stats tiles' readings: processor, memory and graphics as
/// fractions (`0..1`, as the mini stats bar samples them), the battery
/// charge as a percent, temperatures in Celsius and each card's recent
/// history (oldest first; the temperature's as a [`temp_fraction`] share).
/// `None` is a reading that isn't there yet (the first CPU sample has no
/// previous to difference against) or isn't there at all (no battery, no
/// GPU load); the tile is then left out rather than faked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatsInfo {
    pub cpu: Option<f32>,
    pub mem: Option<f32>,
    pub battery: Option<u8>,
    /// Processor package temperature, Celsius.
    pub temp_c: Option<f32>,
    /// Load fraction of the first GPU reporting one.
    pub gpu: Option<f32>,
    /// That GPU's temperature, Celsius.
    pub gpu_temp_c: Option<f32>,
    /// Memory used and total, bytes (`(0, 0)` when unknown).
    pub mem_bytes: (u64, u64),
    pub cpu_history: Vec<f32>,
    pub mem_history: Vec<f32>,
    pub gpu_history: Vec<f32>,
    pub temp_history: Vec<f32>,
    pub battery_history: Vec<f32>,
}

/// Screen time: day names with their totals (today last, flagged) and
/// today's top apps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenInfo {
    pub days: Vec<(String, u64, bool)>,
    pub top: Vec<(String, u64)>,
}

/// The one thing worth knowing now: an icon, a sentence and what a click
/// does.
#[derive(Clone, Debug, PartialEq)]
pub struct GlanceInfo {
    pub icon: &'static str,
    pub text: String,
    pub action: Option<actions::Action>,
}

/// The track a media widget shows.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Position at `at_ms` (Unix ms), the playback rate and the length.
    pub position_ms: i64,
    pub at_ms: i64,
    pub rate: f64,
    pub length_ms: i64,
    /// A live stream: no progress line, and "Live" for the time.
    pub live: bool,
    pub art: Option<layout::Picture>,
    /// Synced lyric lines (ms, text), when a lyrics widget asked.
    pub lyrics: Vec<(i64, String)>,
    pub lyrics_loading: bool,
}

/// You, for the profile card.
#[derive(Clone, Debug, PartialEq)]
pub struct MeInfo {
    pub name: String,
    pub login: String,
    pub host: String,
    pub uptime_s: u64,
    pub avatar: Option<layout::Picture>,
    pub dnd: bool,
}

/// A calendar event.
#[derive(Clone, Debug, PartialEq)]
pub struct EventItem {
    /// Its first and last day (local).
    pub day: chrono::NaiveDate,
    pub last_day: chrono::NaiveDate,
    /// Unix ms.
    pub start_ms: i64,
    pub end_ms: i64,
    pub all_day: bool,
    pub title: String,
    /// Its calendar's colour (`0xRRGGBB`).
    pub color: Option<u32>,
}

/// What the weather widget shows, from the weather plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct Forecast {
    pub icon: &'static str,
    /// °C.
    pub temp: f32,
    pub feels_like: f32,
    pub humidity: u8,
    /// km/h.
    pub wind: f32,
    /// The condition (an English catalog key).
    pub condition: String,
    pub place: String,
    /// Coming days: date, icon, min and max °C.
    pub days: Vec<(chrono::NaiveDate, &'static str, f32, f32)>,
    /// The coming hours: hour of the day, icon, °C.
    pub hours: Vec<(u32, &'static str, f32)>,
    /// The condition as an index (clear, partly cloudy, cloudy, fog,
    /// drizzle, rain, snow, thunder) and whether the sun is up.
    pub kind: usize,
    pub is_day: bool,
    /// The forecast's date boundary; unknown zones follow the local clock.
    pub timezone: Option<mandara_services::world_clock::Tz>,
}

impl Forecast {
    /// Shared projection of the weather actor for desktop and public widgets.
    pub fn from_weather(w: &mandara_services::weather::Weather, place: &str) -> Self {
        Self {
            icon: crate::plugins::weather::condition_icon(w.condition, w.is_day),
            temp: w.temp, feels_like: w.feels_like, humidity: w.humidity, wind: w.wind,
            condition: mandara_i18n::untranslate(w.condition.label()), place: place.into(),
            days: w.days.iter().filter_map(|d| {
                    Some((chrono::NaiveDate::parse_from_str(&d.date, "%Y-%m-%d").ok()?, crate::plugins::weather::condition_icon(d.condition, true), d.min, d.max))
                }).collect(),
            hours: w.hours.iter().map(|h| {
                    (h.hour, crate::plugins::weather::condition_icon(h.condition, h.is_day), h.temp)
                }).collect(),
            kind: w.condition as usize, is_day: w.is_day, timezone: w.timezone.parse().ok(),
        }
    }
}

impl Default for WidgetScene {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            on_surface: Color::oklch(0.95, 0.0, 0.0),
            weather: None,
            visible: Vec::new(),
            units: Units::default(),
            h24: true,
            rtl: false,
            moving: None,
            surface: Color::oklch(0.22, 0.02, 250.0),
            forecast: None,
            world_cities: Vec::new(),
            week_start: 0,
            data: WidgetData::default(),
        }
    }
}

/// What changes a widget's pixels: its settings and size, not where it
/// sits (moving it moves its planes). The anchor stays in (it sets the
/// text alignment).
pub fn content_key(w: &DesktopWidget) -> u64 {
    let place = &w.place;
    key((
        (&w.id,w.enabled,cache_key::debug(&w.kind),cache_key::debug(&place.anchor)),
        (place.scale.to_bits(),place.opacity.to_bits(),place.rotation.to_bits(),place.flip_x,place.flip_y),
    ))
}

/// Physical px a placed box may drift from where it was painted before it
/// counts as moved.
const MOVE_EPSILON_PX: f32 = 0.01;

/// `r` moved by `(dx, dy)` rounded to the canvas grid (subsurfaces sit on
/// whole logical pixels).
fn shifted(r: Rect, (dx, dy): (f32, f32), scale120: u32) -> Rect {
    let g = mandara_core::shm_canvas::grid_step(scale120).max(1) as f32;
    let step = |d: f32| ((d / g).round() * g) as i32;
    Rect { x: r.x + step(dx), y: r.y + step(dy), ..r }
}

impl WidgetScene {
    /// A scene for previews and Studio's gallery: `items` with example
    /// weather, the default world cities and the information widgets'
    /// examples ([`gallery::info`]; nothing is read).
    pub fn preview(items: Vec<DesktopWidget>) -> Self {
        let today = Local::now().date_naive();
        let mut scene = Self {
            items,
            weather: Some(("sun", "23°".into())),
            forecast: Some(texts::sample_forecast(today)),
            world_cities: mandara_services::world_clock::DEFAULT_CITIES.iter().map(|c| c.to_string()).collect(),
            rtl: mandara_i18n::language().is_rtl(),
            ..Self::default()
        };
        let items = std::mem::take(&mut scene.items);
        for w in &items {
            gallery::info::populate(&mut scene, w, None, 0);
        }
        scene.items = items;
        scene
    }

    /// Any widget below the depth subject (the depth mask is needed).
    pub fn any_behind(&self) -> bool {
        self.items.iter().any(|w| w.place.depth == Depth::Behind)
    }

    pub fn set_visibility(&mut self, outputs: &[String], screens_off: bool, locked: bool, visible: impl Fn(&str) -> bool) {
        self.visible.clear();
        if !screens_off && !locked {
            self.visible.extend(outputs.iter().filter(|output| visible(output)).cloned());
        }
    }

}

/// The toggles a widget shows (its own list, else four common ones).
pub fn toggle_ids(w: &mandara_config::desktop_widgets::TogglesWidget) -> Vec<String> {
    if w.toggles.is_empty() { ["wifi", "bluetooth", "dnd", "night-light"].map(String::from).to_vec() } else { w.toggles.clone() }
}


/// What else `w` shows from the scene (the forecast, the cities), hashed
/// at `now_ms` (Unix ms): the system stats tiles fold their sample
/// bucket in, so a settled tile repaints when its bucket rolls over
/// (the tab-morph bucket's twin, on the sample beat instead of frames).
pub(crate) fn data_key(w: &DesktopWidget, scene: &WidgetScene, now_ms: i64) -> u64 {
    match &w.kind {
        WidgetKind::Weather(_) => cache_key::debug(&scene.forecast),
        WidgetKind::WorldClock(_) => key(&scene.world_cities),
        WidgetKind::Date(_) => cache_key::debug(&scene.data.events),
        WidgetKind::Profile(_) => cache_key::debug(&scene.data.me),
        WidgetKind::Toggles(_) => cache_key::debug(&scene.data.toggles),
        WidgetKind::Sliders(_) => cache_key::debug(&scene.data.levels),
        WidgetKind::Fetch(_) => cache_key::debug(&(&scene.data.fetch,&scene.data.palette)),
        WidgetKind::Stats(_) => key((cache_key::debug(&scene.data.stats), now_ms.div_euclid(STATS_SAMPLE_MS))),
        WidgetKind::ScreenTime(_) => cache_key::debug(&scene.data.screen),
        WidgetKind::Glance(_) => cache_key::debug(&(&scene.data.glance,&scene.weather)),
        WidgetKind::Github(_) => cache_key::debug(&scene.data.github.get(&w.id)),
        WidgetKind::Currency(_) => cache_key::debug(&scene.data.rates.get(&w.id)),
        WidgetKind::AiUsage(_) => cache_key::debug(&scene.data.ai_usage.get(&w.id)),
        WidgetKind::Tasks(_) => cache_key::debug(&scene.data.tasks.get(&w.id)),
        // The track, the art and the lyrics; not the moving position.
        WidgetKind::Media(_) => cache_key::debug(&scene.data.media.as_ref().map(|m| (&m.title, &m.artist, m.playing, &m.art, &m.lyrics, m.lyrics_loading, m.length_ms, m.live))),
        _ => 0,
    }
}

/// A clock face that shows seconds (its live plane redraws each second):
/// the analog dial's hands and the small live superscript of the
/// classic and stacked-digits faces.
pub(crate) fn ticks_seconds(c: &ClockWidget) -> bool {
    c.seconds && matches!(c.face, ClockFace::Analog | ClockFace::Classic | ClockFace::Headline)
}

/// One widget's planes on one output.
#[derive(Default)]
struct State {
    id: String,
    /// [`content_key`]: everything that changes the pixels (not where the
    /// widget sits).
    cfg: u64,
    static_key: Option<u64>,
    live_key: Option<u64>,
    rect: Rect,
    live_rect: Rect,
    /// Where the planes were painted: the placed box's top-left (physical
    /// px) and the two rectangles, before any [`Planes::move_plane`].
    painted_at: (f32, f32),
    painted_rects: (Rect, Rect),
    /// Where the plane content may reach (grows; the depth cut covers it).
    envelope: Rect,
    behind: bool,
    /// The box [`mandara_config::desktop_widgets::Placement::origin_in`]
    /// placed (physical `x, y, w, h`): edit mode moves it.
    outer: (f32, f32, f32, f32),
    inks: Option<Inks>,
    /// Where a click does something, as last painted.
    hits: Option<HitMap>,
}

/// A painted widget's clickable areas and how it was placed and turned.
#[derive(Clone, Debug)]
struct HitMap {
    hits: Vec<layout::Hit>,
    origin: (f32, f32),
    size: (f32, f32),
    rotation: f32,
    flip: (bool, bool),
}

impl HitMap {
    fn of(l: &Laid) -> Option<Self> {
        (!l.comp.hits.is_empty()).then(|| HitMap { hits: l.comp.hits.clone(), origin: l.origin, size: l.comp.size, rotation: l.rotation, flip: l.flip })
    }

    fn hit(&self, p: (f32, f32)) -> Option<&actions::Action> {
        let laid = Laid { comp: Composition { hits: self.hits.clone(), size: self.size, ..Composition::default() }, origin: self.origin, k: 1.0, rotation: self.rotation, flip: self.flip, outer: (0.0, 0.0, 0.0, 0.0), margin: 0.0 };
        let found = laid.hit(p)?.clone();
        self.hits.iter().map(|h| &h.action).find(|a| **a == found)
    }
}

/// The widgets of one output.
#[derive(Default)]
pub struct OutWidgets {
    states: Vec<State>,
}

impl OutWidgets {
    pub fn clear(&mut self) {
        self.states = Vec::new();
    }

    /// The current painted bounds, without building an edit-mode inventory.
    pub fn bounds(&self, id: &str) -> Option<Rect> {
        self.states.iter().find(|state| state.id == id).map(|state| state.rect.union(&state.live_rect)).filter(|rect| !rect.is_empty())
    }

    /// Each shown widget's id, painted bounds and placed box (physical
    /// px), for edit mode.
    pub fn geometry(&self) -> Vec<(String, Rect, (f32, f32, f32, f32))> {
        self.states
            .iter()
            .filter(|st| !st.id.is_empty())
            .map(|st| (st.id.clone(), st.rect.union(&st.live_rect), st.outer))
            .filter(|(_, r, _)| !r.is_empty())
            .collect()
    }

    /// How many Widgets-tab items currently have at least one mapped plane
    /// on this output (static and/or live). Differs from [`Self::geometry`]
    /// when a layout exists but `paint` has not attached a buffer yet (#268).
    pub fn mapped_count(&self, host: &impl Planes, id: u32) -> usize {
        self.states
            .iter()
            .enumerate()
            .filter(|(i, st)| {
                if st.id.is_empty() {
                    return false;
                }
                let (a, b) = planes(*i);
                host.is_mapped(id, a) || host.is_mapped(id, b)
            })
            .count()
    }

    /// The widget and action under `p` (physical px), the topmost widget
    /// first.
    pub fn hit(&self, p: (f32, f32)) -> Option<(String, actions::Action)> {
        self.states.iter().rev().filter(|st| !st.id.is_empty()).find_map(|st| st.hits.as_ref()?.hit(p).map(|a| (st.id.clone(), a.clone())))
    }

    /// Removes every widget plane of output `id` (buffers and surfaces)
    /// and forgets the widgets.
    pub fn remove_all(&mut self, host: &mut impl Planes, id: u32) {
        remove_unused(host, id, &Layers::default());
        self.states = Vec::new();
    }
}

/// Removes every widget plane of output `id` that `layers` doesn't stack:
/// the plane set then matches the shown widgets exactly, whatever changed
/// (a widget removed, disabled, moved to another display or index, or
/// turned into a kind that uses fewer planes), and removed planes keep no
/// buffer or surface.
fn remove_unused(host: &mut impl Planes, id: u32, layers: &Layers) {
    for i in 0..ranges::MAX_WIDGETS {
        let (a, b) = planes(i);
        for p in [a, b] {
            if !layers.behind.contains(&p) && !layers.front.contains(&p) && host.has_plane(id, p) {
                host.remove_plane(id, p);
            }
        }
    }
}

/// Planes the widgets of an output contribute to its stacking order and
/// the area the depth subject must cover.
#[derive(Default)]
pub struct Layers {
    pub behind: Vec<usize>,
    pub front: Vec<usize>,
    pub reach: Rect,
}

/// An output as the widgets see it.
pub struct OutputCx<'a> {
    pub id: u32,
    pub names: &'a [&'a str],
    pub logical: (f32, f32),
    pub physical: (u32, u32),
    pub scale120: u32,
    /// Small copy of the wallpaper for automatic ink.
    pub tone: Option<&'a RgbImage>,
    pub primary: Color,
    pub fonts: &'a FontNames,
    /// Depth effect available (a subject cut-out is drawn).
    pub depth: bool,
    /// The shown subject's coverage map (output fractions), once cut out.
    pub subject: Option<&'a image::GrayImage>,
    /// Edges widgets keep clear of (the bar, the screen frame), physical px.
    pub safe: Insets,
}

impl OutputCx<'_> {
    fn output_rect(&self) -> Rect {
        Rect::new(0, 0, self.physical.0, self.physical.1)
    }

    /// Physical px per reference px at `scale`.
    fn k(&self, scale: f32) -> f32 {
        self.physical.1 as f32 / ranges::REFERENCE_HEIGHT_PX * scale
    }
}

/// Gap kept between desktop widgets and the bar / screen edges, logical px.
const SAFE_MARGIN_PX: f32 = 8.0;

/// What the desktop clock and widgets keep clear of on an output, logical
/// px: the bar's exclusive zone and the screen frame (where the bar shows),
/// plus a small margin from every edge.
pub fn safe_insets(cfg: &mandara_config::ShellConfig, bar_here: bool) -> Insets {
    use mandara_config::BarPosition;
    let mut i = Insets::default();
    if bar_here {
        let m = crate::bar::layout::Metrics::of(cfg, 1.0);
        let frame = m.screen_frame.max(0.0);
        i = Insets { top: frame, right: frame, bottom: frame, left: frame };
        let zone = crate::bar::layout::exclusive_zone(&m);
        match cfg.bar.position {
            BarPosition::Top => i.top = zone,
            BarPosition::Bottom => i.bottom = zone,
            BarPosition::Left => i.left = zone,
            BarPosition::Right => i.right = zone,
        }
        // Pinned side bars (`[side_bars]`) keep their edges too.
        for right in [false, true] {
            if cfg.side_bar_on(right) && cfg.side_bars.side(right).pinned {
                let depth = crate::bar::layout::exclusive_zone(&crate::bar::side::metrics(cfg, right, 1.0));
                if right { i.right = i.right.max(depth) } else { i.left = i.left.max(depth) }
            }
        }
    }
    Insets { top: i.top + SAFE_MARGIN_PX, right: i.right + SAFE_MARGIN_PX, bottom: i.bottom + SAFE_MARGIN_PX, left: i.left + SAFE_MARGIN_PX }
}

fn shows(w: &DesktopWidget, o: &OutputCx<'_>) -> bool {
    w.place.shows_on(o.names)
}

// ── Strings ──────────────────────────────────────────────────────────────

/// Every string of a clock at `now`, in the clock's language, digits and
/// calendar.
#[allow(clippy::too_many_arguments)]
pub fn clock_strings(now: &DateTime<Local>, c: &ClockWidget, h24: bool, weather: Option<&(&'static str, String)>, ui_rtl: bool, week_start: u32) -> ClockStrings {
    let l = Lingo::of(&c.locale, ui_rtl);
    let (h, m, s) = (now.hour(), now.minute(), now.second());
    let h12 = match h % HALF_DAY {
        0 => HALF_DAY,
        v => v,
    };
    // These faces' hours balance better as two digits (the stacked
    // headline's two rows want the same width at every morning hour).
    let padded = matches!(c.face, ClockFace::DotMatrix | ClockFace::Boxes | ClockFace::Numerals | ClockFace::Headline);
    let hours = if h24 { format!("{h:02}") } else if padded { format!("{h12:02}") } else { h12.to_string() };
    let minutes = format!("{m:02}");
    let date = now.date_naive();
    let secs = now.num_seconds_from_midnight() as f32;
    let (day, month) = (l.digits(date.day().to_string()), l.date(&date, "%B"));
    let hour_fraction = (m as f32 * 60.0 + s as f32) / SECONDS_PER_HOUR;
    let day_fraction = secs / SECONDS_PER_DAY;
    // The minimal face's percent line: the same fraction its ring
    // cousin arcs, in this clock's digits.
    let percent = progress::percent(
        match c.ring_progress {
            mandara_config::desktop_widgets::RingProgress::Hour => hour_fraction,
            mandara_config::desktop_widgets::RingProgress::Day => day_fraction,
        },
        &l,
    );
    ClockStrings {
        time: l.digits(format!("{hours}:{minutes}")),
        hours: l.digits(hours),
        minutes: l.digits(minutes),
        seconds: l.digits(format!("{s:02}")),
        meridiem: (!h24).then(|| l.word(if h < HALF_DAY { tk("AM") } else { tk("PM") })),
        weekday: l.date(&date, "%A"),
        weekday_short: l.date(&date, "%a"),
        day,
        month,
        numeric_date: lingo::dated(&l, &date, tk("%d/%m")),
        day_month: lingo::dated(&l, &date, tk("%-d %B")),
        weather: if c.weather { weather.map(|(i, temp)| (*i, l.digits(temp.clone()))) } else { None },
        hour_fraction,
        day_fraction,
        percent,
        rtl: l.rtl,
        hour: h,
        minute: m,
        second: s,
        hour_numbers: ANALOG_NUMBERS.map(|n| l.digits(n)),
        all_hours: std::array::from_fn(|i| {
            l.digits(if i == 0 { HALF_DAY } else { i as u32 }.to_string())
        }),
        meridiem_pair: [l.word(tk("AM")), l.word(tk("PM"))],
        year: l.digits(date.year().to_string()),
        month_short: l.date(&date, "%b"),
        month_number: l.digits(format!("{:02}", date.month())),
        day_part: l.word(day_part(h)),
        moon_phase: sky::moon_phase(now.timestamp()),
        week: week_of(&l, date, week_start),
    }
}

/// The part of the day of `hour` (an English catalog key).
pub fn day_part(hour: u32) -> &'static str {
    match hour {
        h if (MORNING_FROM..AFTERNOON_FROM).contains(&h) => tk("Morning"),
        h if (AFTERNOON_FROM..EVENING_FROM).contains(&h) => tk("Afternoon"),
        h if (EVENING_FROM..NIGHT_FROM).contains(&h) => tk("Evening"),
        _ => tk("Night"),
    }
}

/// The hours an analog dial numbers: the quarters.
const ANALOG_NUMBERS: [&str; 4] = ["12", "3", "6", "9"];

/// This week's short day names from its first day (`week_start` days
/// after Monday), and whether each is `today`.
fn week_of(l: &Lingo, today: chrono::NaiveDate, week_start: u32) -> Vec<(String, bool)> {
    let from_start = (today.weekday().num_days_from_monday() + 7 - week_start % 7) % 7;
    let first = today - chrono::Duration::days(i64::from(from_start));
    (0..7).map(|i| first + chrono::Duration::days(i)).map(|d| (l.date(&d, "%a"), d == today)).collect()
}

// ── Layout of one widget ─────────────────────────────────────────────────

/// A widget laid out on an output: its composition, where its box goes
/// (physical, absolute) and how it is turned.
pub struct Laid {
    pub comp: Composition,
    pub origin: (f32, f32),
    pub k: f32,
    /// Degrees clockwise (the placement's turn).
    pub rotation: f32,
    /// Mirrored left to right / top to bottom.
    pub flip: (bool, bool),
    /// The placed (possibly rotated) outer box, `x, y, w, h`.
    pub outer: (f32, f32, f32, f32),
    /// Margin the look's effect and shadow need, physical px.
    pub margin: f32,
}

/// Lays out content and its shared frame at `now`.
pub fn lay_out(w: &DesktopWidget, o: &OutputCx<'_>, scene: &WidgetScene, now: &DateTime<Local>, text: &mut TextPainter) -> Option<Laid> {
    let k = o.k(w.place.scale());
    let look = w.kind.look();
    let fonts = o.fonts.for_look(look);
    let rtl_of = |opts: Option<&mandara_config::desktop_widgets::TextOptions>| {
        opts.map_or(scene.rtl, |opts| Lingo::of(opts, scene.rtl).rtl)
    };
    let rtl = rtl_of(w.kind.locale());
    let align = look.map_or(mandara_config::desktop_widgets::Align::Auto, |l| l.align).fraction(w.place.anchor.fraction().0, rtl);
    let mut m = Measurer { text, fonts: &fonts };
    let (comp, own_turn) = match &w.kind {
        WidgetKind::Clock(c) => {
            let s = clock_strings(now, c, scene.h24, scene.weather.as_ref(), scene.rtl, scene.week_start);
            (layout::clock(c, &s, k, align, s.rtl, &mut m), 0.0)
        }
        WidgetKind::Weather(ww) => {
            use mandara_config::desktop_widgets::WeatherLayout;
            let s = texts::weather(ww, scene, now);
            let l = Lingo::of(&ww.locale, scene.rtl);
            let comp = match ww.layout {
                WeatherLayout::Sentence => {
                    let text = scene.forecast.as_ref().map(|f| weather_more::sentence(ww, f, &l)).unwrap_or_default();
                    Composition::of(weather_more::sentence_layout(ww, &s, &text, k, align, &mut m))
                }
                WeatherLayout::Disc => Composition::of(weather_more::disc_layout(ww, &s, &l, scene.units, k, &mut m)),
                WeatherLayout::Hourly => Composition::of(weather_more::hourly_layout(ww, scene.forecast.as_ref(), &l, scene.units, scene.h24, k, &mut m)),
                WeatherLayout::Ribbon | WeatherLayout::Thermometer | WeatherLayout::HumidityRose => Composition::of(weather_cards::layout(ww, &s, scene.forecast.as_ref(), &l, scene.units, k, &mut m)),
                _ => layout::weather_widget(ww, &s, k, align, &mut m),
            };
            (comp, 0.0)
        }
        WidgetKind::WorldClock(wc) => (layout::world_clock(wc, &w.id, &texts::world_title(wc, scene), &texts::cities(wc, scene, now), k, rtl, &mut m), 0.0),
        WidgetKind::Countdown(c) => {
            let s = texts::countdown(c, scene, now);
            (layout::countdown(c, &s, k, align, &mut m), 0.0)
        }
        WidgetKind::Date(d) => (datecal::date_widget(d, &scene.data.events, now, &Lingo::of(&d.locale, scene.rtl), scene.week_start, scene.h24, k, align, &mut m), 0.0),
        WidgetKind::Profile(p) => {
            let me = scene.data.me.clone().unwrap_or_else(|| MeInfo { name: String::new(), login: String::new(), host: String::new(), uptime_s: 0, avatar: None, dnd: false });
            (identity::profile(p, &me, &Lingo::of(&p.locale, scene.rtl), k, &mut m), 0.0)
        }
        WidgetKind::Toggles(tw) => {
            let states: Vec<(String, bool)> = toggle_ids(tw).into_iter().filter_map(|id| scene.data.toggles.iter().find(|(t, _)| *t == id).cloned()).collect();
            (identity::toggles(tw, &states, &Lingo::of(&tw.locale, scene.rtl), k, &mut m), 0.0)
        }
        WidgetKind::Sliders(sw) => {
            let wanted = if sw.levels.is_empty() { vec!["volume".to_string(), "brightness".to_string()] } else { sw.levels.clone() };
            let levels: Vec<(String, f32)> = wanted.into_iter().filter_map(|id| scene.data.levels.iter().find(|(t, _)| *t == id).cloned()).collect();
            (identity::sliders(sw, &levels, &Lingo::of(&sw.locale, scene.rtl), k, &mut m), 0.0)
        }
        WidgetKind::Media(mw) => (media_view::media(mw, scene.data.media.as_ref(), now, &Lingo::of(&mw.locale, scene.rtl), k, &mut m), 0.0),
        // The machine is read once in the background. Until then show the
        // loading empty state — skipping the plane made `desktop_widgets`
        // count the item while nothing appeared on the desktop (#268).
        WidgetKind::Fetch(f) => {
            let l = Lingo::of(&f.locale, scene.rtl);
            match scene.data.fetch.as_ref() {
                Some(info) => (info::fetch(f, info, &scene.data.palette, &l, k, &mut m), 0.0),
                None => (empty::layout(&info::fetch_waiting(), f.look.font, &l, k, &mut m), 0.0),
            }
        }
        WidgetKind::Stats(sw) => {
            let empty = StatsInfo::default();
            let s = scene.data.stats.as_ref().unwrap_or(&empty);
            (info::stats(sw, s, &Lingo::of(&sw.locale, scene.rtl), scene.units, k, &mut m), 0.0)
        }
        WidgetKind::ScreenTime(st) => (info::screen_time(st, scene.data.screen.as_ref(), &Lingo::of(&st.locale, scene.rtl), k, &mut m), 0.0),
        WidgetKind::Glance(g) => {
            let gi = scene.data.glance.clone().unwrap_or(GlanceInfo { icon: "clock", text: String::new(), action: None });
            (info::glance(g, &gi, scene.weather.as_ref(), now, &Lingo::of(&g.locale, scene.rtl), k, align, &mut m), 0.0)
        }
        WidgetKind::Github(gw) => (feeds::github(gw, &w.id, scene.data.github.get(&w.id).unwrap_or(&Feed::default()), &Lingo::of(&gw.locale, scene.rtl), k, &mut m), 0.0),
        WidgetKind::Currency(cw) => (feeds::currency(cw, &w.id, scene.data.rates.get(&w.id).unwrap_or(&Feed::default()), &Lingo::of(&cw.locale, scene.rtl), k, &mut m), 0.0),
        WidgetKind::AiUsage(aw) => (feeds::ai_usage(aw, &w.id, scene.data.ai_usage.get(&w.id).unwrap_or(&Feed::default()), &Lingo::of(&aw.locale, scene.rtl), k, &mut m), 0.0),
        WidgetKind::Tasks(tw) => (productivity::tasks(tw, scene.data.tasks.get(&w.id), &Lingo::of(&tw.locale, scene.rtl), k, now.timestamp_millis(), &mut m), 0.0),
        WidgetKind::Card(_) => return None,
    };
    // A widget that paints its own face already is its own container: the
    // generic plate, outline and chrome around it would only duplicate it
    // (a giant plate ellipse around an analog dial and its pills). Its
    // tone, accent, font and effect still apply through the inks and style.
    let comp = match look {
        Some(l) if !w.kind.paints_own_face() => layout::with_plate(comp, l, k, align, &mut m),
        _ => comp,
    };
    let rotation = own_turn + w.place.rotation();
    let flip = (w.place.flip_x, w.place.flip_y);
    let margin = draw::look_margin(look, k);
    let boxed = (comp.size.0 + 2.0 * margin, comp.size.1 + 2.0 * margin);
    let outer = if rotation != 0.0 { draw::rotated_size(boxed, rotation) } else { boxed };
    let (x, y) = w.place.origin_in((o.physical.0 as f32, o.physical.1 as f32), outer, o.safe);
    // The composition's origin inside the (possibly rotated) outer box.
    let origin = (x + (outer.0 - comp.size.0) / 2.0, y + (outer.1 - comp.size.1) / 2.0);
    Some(Laid { comp, origin, k, rotation, flip, outer: (x, y, outer.0, outer.1), margin })
}

fn look_of(k: &WidgetKind) -> Option<&mandara_config::desktop_widgets::Look> {
    k.look()
}

/// How `w`'s planes are painted: its fonts, colours, effect and shadow.
fn style_for<'a>(w: &'a DesktopWidget, fonts: &'a FontNames, inks: Inks, opacity: f32, k: f32) -> Style<'a> {
    let look = look_of(&w.kind);
    Style {
        fonts: fonts.for_look(look),
        inks,
        opacity,
        effect: look.map(|l| l.effect).unwrap_or_default(),
        strength: look.map_or(ranges::EFFECT_STRENGTH_DEFAULT, |l| l.effect_strength()),
        k,
        drop: look.and_then(|l| draw::Drop::of(l, k)),
    }
}

impl Laid {
    /// Turned or mirrored: the whole widget is drawn through a transform,
    /// into one plane (the live one when anything in it changes between
    /// minutes).
    pub fn transformed(&self) -> bool {
        self.rotation != 0.0 || self.flip.0 || self.flip.1
    }

    /// The plane rectangle holding the marks with `live == live`.
    pub fn rect(&self, live: bool, scale120: u32, output: Rect) -> Rect {
        let margin = self.margin;
        if self.transformed() {
            if live != self.comp.bounds(true).is_some() {
                return Rect::default();
            }
            let (w, h) = draw::rotated_size((self.comp.size.0 + 2.0 * margin, self.comp.size.1 + 2.0 * margin), self.rotation);
            let (cx, cy) = (self.origin.0 + self.comp.size.0 / 2.0, self.origin.1 + self.comp.size.1 / 2.0);
            return snap(Rect::from_edges(cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0), scale120).intersect(&output);
        }
        match self.comp.bounds(live) {
            Some((x0, y0, x1, y1)) => snap(Rect::from_edges(self.origin.0 + x0 - margin, self.origin.1 + y0 - margin, self.origin.0 + x1 + margin, self.origin.1 + y1 + margin), scale120).intersect(&output),
            None => Rect::default(),
        }
    }

    /// Paints into a plane at `rect`.
    pub fn paint(&self, pm: &mut tiny_skia::PixmapMut<'_>, text: &mut TextPainter, live: bool, rect: Rect, st: &Style) {
        if !self.transformed() {
            draw::paint(pm, text, &self.comp, Some(live), (rect.x as f32 - self.origin.0, rect.y as f32 - self.origin.1), st);
            return;
        }
        let margin = self.margin;
        let (w, h) = ((self.comp.size.0 + 2.0 * margin).ceil() as u32, (self.comp.size.1 + 2.0 * margin).ceil() as u32);
        let Some(mut tmp) = Pixmap::new(w.max(1), h.max(1)) else { return;
        };
        draw::paint(&mut tmp.as_mut(), text, &self.comp, None, (-margin, -margin), st);
        let c = (self.origin.0 + self.comp.size.0 / 2.0 - rect.x as f32, self.origin.1 + self.comp.size.1 / 2.0 - rect.y as f32);
        draw::draw_turned(pm, &tmp, self.rotation, self.flip, c, 1.0);
    }

    /// The action at `p` (physical px on the output), if the widget has
    /// one there.
    pub fn hit(&self, p: (f32, f32)) -> Option<&actions::Action> {
        let c = (self.origin.0 + self.comp.size.0 / 2.0, self.origin.1 + self.comp.size.1 / 2.0);
        let mut q = mandara_core::shape::rotate(p, c, -self.rotation);
        if self.flip.0 {
            q.0 = 2.0 * c.0 - q.0;
        }
        if self.flip.1 {
            q.1 = 2.0 * c.1 - q.1;
        }
        self.comp.hit((q.0 - self.origin.0, q.1 - self.origin.1))
    }
}

/// The widget's colours over the wallpaper under `rect`.
fn inks_for(w: &DesktopWidget, o: &OutputCx<'_>, scene: &WidgetScene, rect: Rect) -> Inks {
    let (pw, ph) = (o.physical.0.max(1) as f32, o.physical.1.max(1) as f32);
    let tone = o.tone.map(|t| {
        let c = ((rect.x as f32 + rect.w as f32 / 2.0) / pw, (rect.y as f32 + rect.h as f32 / 2.0) / ph);
        crate::desktop::region_tone(t, c, (rect.w as f32 / pw * TONE_HALF, rect.h as f32 / ph * TONE_HALF))
    });
    let default = mandara_config::desktop_widgets::Look::default();
    let look = look_of(&w.kind).unwrap_or(&default);
    // On a plate the automatic ink reads against the plate, not the
    // wallpaper (on a polaroid, against its paper).
    let tone = match (look.chrome, look.framed()) {
        (mandara_config::desktop_widgets::Chrome::Polaroid, _) => Some(draw::paper()),
        (_, true) => Some(scene.surface),
        _ => tone,
    };
    let auto = crate::desktop::ink_for(tone, o.primary);
    draw::inks(look, &auto, scene.on_surface, scene.surface)
}

// ── Static pass (from the clock layer, every wake) ───────────────────────

/// Paints every widget's static plane whose content changed (and, after a
/// layout change, its live plane), and returns the stacking / depth
/// information. Cheap when nothing changed: one hash per widget.
#[allow(clippy::too_many_arguments)]
pub fn step_static(host: &mut impl Planes, ws: &mut OutWidgets, o: &OutputCx<'_>, scene: &WidgetScene, text: &mut TextPainter, now: DateTime<Local>, wallpaper_key: u64) -> anyhow::Result<Layers> {
    let mut layers = Layers::default();
    // Forget widgets that went away or moved index (their planes are
    // removed at the end, with every other plane no shown widget stacks).
    for (i, st) in ws.states.iter_mut().enumerate() {
        if scene.items.get(i).is_none_or(|widget|!shows(widget,o)) {
            *st = State::default();
        }
    }
    ws.states.resize_with(scene.items.len().min(ranges::MAX_WIDGETS), State::default);
    let output = o.output_rect();
    let minute = crate::widgets::clock::local_stamp(&now, false);
    for (i, w) in scene.items.iter().enumerate().take(ranges::MAX_WIDGETS).filter(|(_,widget)|shows(widget,o)) {
        let (p_static, p_live) = planes(i);
        let st = &mut ws.states[i];
        let cfg = content_key(w);
        if st.id != w.id || st.cfg != cfg {
            *st = State { id: w.id.clone(), cfg, ..State::default() };
        }
        let moving = scene.moving.as_deref() == Some(w.id.as_str());
        let opacity = w.place.opacity();
        let tick = match &w.kind {
            WidgetKind::Clock(_) | WidgetKind::Weather(_) | WidgetKind::WorldClock(_) | WidgetKind::Countdown(_) | WidgetKind::Date(_) | WidgetKind::Glance(_) => minute,
            _ => 0,
        };
        // A tab morph repaints per frame bucket until it settles (then
        // the bucket is gone and the settled card paints once more).
        let morph_tick = tasks_morph_frame(w, scene, now.timestamp_millis());
        let skey = key((
            (cfg, tick, o.physical, o.scale120, wallpaper_key),
            (scene.on_surface.to_rgba8(), scene.surface.to_rgba8(), o.primary.to_rgba8(), o.fonts, &scene.weather),
            (scene.h24, scene.rtl, mandara_i18n::language()),
            (cache_key::debug(&scene.units),scene.week_start),
            data_key(w, scene, now.timestamp_millis()),
            morph_tick,
        ));
        if st.static_key == Some(skey) {
            // Same pixels: has the widget moved?
            let size = (st.outer.2, st.outer.3);
            let at = w.place.origin_in((o.physical.0 as f32, o.physical.1 as f32), size, o.safe);
            let delta = (at.0 - st.painted_at.0, at.1 - st.painted_at.1);
            if delta.0.abs() > MOVE_EPSILON_PX || delta.1.abs() > MOVE_EPSILON_PX {
                let (r0, l0) = st.painted_rects;
                let (r1, l1) = (shifted(r0, delta, o.scale120), shifted(l0, delta, o.scale120));
                // While dragged, the planes slide as they are; once it lands
                // (or when moved from Studio) it is painted where it is.
                let slid = moving && (r1.is_empty() || host.move_plane(o.id, p_static, r1)) && (l1.is_empty() || host.move_plane(o.id, p_live, l1));
                if slid {
                    (st.rect, st.live_rect) = (r1, l1);
                    st.outer = (at.0, at.1, size.0, size.1);
                    st.envelope = st.envelope.union(&r1).union(&l1);
                } else {
                    st.static_key = None;
                }
            }
        }
        if st.static_key != Some(skey) {
            let Some(laid) = lay_out(w, o, scene, &now, text) else { continue;
            };
            let rect = laid.rect(false, o.scale120, output);
            let live_rect = laid.rect(true, o.scale120, output);
            st.outer = laid.outer;
            st.hits = HitMap::of(&laid);
            st.painted_at = (laid.outer.0, laid.outer.1);
            st.painted_rects = (rect, live_rect);
            let inks = inks_for(w, o, scene, rect.union(&live_rect));
            let style = style_for(w, o.fonts, inks, opacity, laid.k);
            if rect.is_empty() {
                host.hide(o.id, p_static);
                st.static_key = Some(skey);
            // Keep the shm buffer after the compositor releases it: some
            // setups blank a subsurface once the client drops the only copy
            // (wallpaper planes are fine because the root keeps a picture).
            // Live planes already keep theirs; static Widgets-tab items must
            // too, or they vanish after the first paint (#268).
            } else if host.paint(o.id, p_static, Place::Rect(rect), None, true, true, |pm| {
                laid.paint(pm, text, false, rect, &style)
            })? {
                st.static_key = Some(skey);
            }
            st.rect = rect;
            // What changed the static part (the language, the data, the
            // look) may change the live part too.
            st.live_key = None;
            st.live_rect = live_rect;
            st.inks = Some(inks);
            if live_rect.is_empty() {
                host.hide(o.id, p_live);
            } else if st.live_key.is_none() {
                // Paint the live part now (the live pass keeps it current).
                if host.paint(o.id, p_live, Place::Rect(live_rect), None, true, true, |pm| laid.paint(pm, text, true, live_rect, &style))? {
                    st.live_key = Some(live_tick_key(w, scene, &now));
                }
            }
            st.envelope = st.envelope.union(&rect).union(&live_rect);
        }
        st.behind = behind_subject(w, o, &st.envelope);
        let live = (!st.live_rect.is_empty()).then_some(p_live);
        push_layers(&mut layers, st, (!st.rect.is_empty()).then_some(p_static), live);
    }
    remove_unused(host, o.id, &layers);
    Ok(layers)
}

/// Whether `w` is drawn under the wallpaper's subject: set to `behind`,
/// with a subject to go behind — unless the subject would hide most of it
/// (then it goes in front, as the depth clock fades a subject that covers
/// its digits): a widget behind a landscape that fills the lower screen
/// was invisible.
fn behind_subject(w: &DesktopWidget, o: &OutputCx<'_>, area: &Rect) -> bool {
    if w.place.depth != Depth::Behind || !o.depth {
        return false;
    }
    let Some(map) = o.subject else { return true };
    if area.w == 0 || area.h == 0 {
        return true;
    }
    let (pw, ph) = (o.physical.0.max(1) as f32, o.physical.1.max(1) as f32);
    let fraction = (area.x as f32 / pw, area.y as f32 / ph, (area.x as f32 + area.w as f32) / pw, (area.y as f32 + area.h as f32) / ph);
    crate::depth::coverage(map, fraction) < HIDDEN_BEHIND_COVERAGE
}

fn push_layers(layers: &mut Layers, st: &State, a: Option<usize>, b: Option<usize>) {
    let list = if st.behind { &mut layers.behind } else { &mut layers.front };
    list.extend(a);
    list.extend(b);
    if st.behind {
        layers.reach = layers.reach.union(&st.envelope);
    }
}

/// The live content's tick: the second (seconds clocks, progress lines).
fn live_tick_key(w: &DesktopWidget, scene: &WidgetScene, now: &DateTime<Local>) -> u64 {
    match &w.kind {
        // Paused: the position stays.
        WidgetKind::Media(_) if !scene.data.media.as_ref().is_some_and(|m| m.playing) => key(("paused", scene.data.media.as_ref().map(|m| m.position_ms))),
        _ => key(("second", now.timestamp())),
    }
}

// ── Live pass (seconds) ──────────────────────────────────────────────────

/// Repaints the live planes that are due on output `o`. Returns whether
/// anything was painted (the caller commits).
#[allow(clippy::too_many_arguments)]
pub fn step_live(host: &mut impl Planes, ws: &mut OutWidgets, o: &OutputCx<'_>, scene: &WidgetScene, text: &mut TextPainter, now: DateTime<Local>, _at: Instant) -> anyhow::Result<bool> {
    if !o.names.iter().any(|n| scene.visible.iter().any(|v| v == n)) {
        return Ok(false);
    }
    let mut painted = false;
    for (i, w) in scene.items.iter().enumerate().take(ranges::MAX_WIDGETS) {
        let Some(st) = ws.states.get_mut(i) else { break;
        };
        if st.id != w.id || st.live_rect.is_empty() || !shows(w, o) {
            continue;
        }
        let (_, p_live) = planes(i);
        let rect = st.live_rect;
        let opacity = w.place.opacity();
        match &w.kind {
            WidgetKind::Clock(_) | WidgetKind::Media(_) => {
                let k = live_tick_key(w, scene, &now);
                if st.live_key == Some(k) {
                    continue;
                }
                let Some(laid) = lay_out(w, o, scene, &now, text) else { continue;
                };
                let Some(inks) = st.inks else { continue };
                let style = style_for(w, o.fonts, inks, opacity, laid.k);
                if host.paint(o.id, p_live, Place::Rect(rect), None, true, true, |pm| {
                    laid.paint(pm, text, true, rect, &style)
                })? {
                    st.live_key = Some(k);
                    painted = true;
                }
            }
            _ => {}
        }
    }
    Ok(painted)
}

/// When the widgets of an output next need the renderer.
pub fn next_wake(_ws: &OutWidgets, o_names: &[&str], scene: &WidgetScene, now: DateTime<Local>, _at: Instant) -> Option<Duration> {
    if !o_names.iter().any(|name|scene.visible.iter().any(|visible|visible == name)) {
        return None;
    }
    let mut wake: Option<Duration> = None;
    let mut soon = |d: Duration| wake = Some(wake.map_or(d, |w| w.min(d)));
    let ms = now.timestamp_millis();
    let until = |period: i64| {
        Duration::from_millis((period - ms.rem_euclid(period)).unsigned_abs()) + TICK_SLACK
    };
    let visible = o_names.iter().any(|n| scene.visible.iter().any(|v| v == n));
    for (_, w) in scene.items.iter().enumerate().take(ranges::MAX_WIDGETS) {
        if !w.enabled || !w.place.shows_on(o_names) {
            continue;
        }
        match &w.kind {
            WidgetKind::Clock(c) => {
                soon(until(MS_PER_MINUTE));
                if visible && ticks_seconds(c) {
                    soon(until(MS_PER_SECOND));
                }
            }
            WidgetKind::Weather(_) if w.enabled && visible => soon(until(MS_PER_MINUTE)),
            // Their times and the day count change with the minute.
            WidgetKind::WorldClock(_) | WidgetKind::Countdown(_) | WidgetKind::Date(_) | WidgetKind::Glance(_) => soon(until(MS_PER_MINUTE)),
            // The other faces' progress lines move each second; the player
            // card has nothing that moves, so it never asks.
            WidgetKind::Media(mw) if visible && mw.layout != mandara_config::desktop_widgets::MediaLayout::Vinyl && scene.data.media.as_ref().is_some_and(|m| m.playing) =>
            {
                soon(until(MS_PER_SECOND))
            }
            // A tab morph runs for a few hundred ms of frames, then never.
            WidgetKind::Tasks(_) if visible && tasks_morph_frame(w, scene, ms).is_some() => soon(until(productivity::TAB_FRAME_MS)),
            // The stats tiles re-read on their sample bucket, only while seen.
            WidgetKind::Stats(_) if visible => soon(until(STATS_SAMPLE_MS)),
            _ => {}
        }
    }
    wake
}

// ── Offscreen (preview, Studio thumbnails) ───────────────────────────────

/// Paints `w` (static and live parts) over `canvas` (a full output at
/// `o.physical`), as the live canvas would show it.
#[allow(clippy::too_many_arguments)]
pub fn compose(canvas: &mut tiny_skia::PixmapMut<'_>, w: &DesktopWidget, o: &OutputCx<'_>, scene: &WidgetScene, text: &mut TextPainter, now: &DateTime<Local>) {
    let Some(laid) = lay_out(w, o, scene, now, text) else { return;
    };
    compose_laid(canvas, w, o, scene, &laid, text);
}

/// Paint a laid-out widget into its fitted preview canvas.
fn compose_laid(canvas: &mut tiny_skia::PixmapMut<'_>, w: &DesktopWidget, o: &OutputCx<'_>, scene: &WidgetScene, laid: &Laid, text: &mut TextPainter) {
    let output = o.output_rect();
    let opacity = w.place.opacity();
    let (rect, live) = (laid.rect(false, o.scale120, output), laid.rect(true, o.scale120, output));
    let inks = inks_for(w, o, scene, rect.union(&live));
    let style = style_for(w, o.fonts, inks, opacity, laid.k);
    for (r, is_live) in [(rect, false), (live, true)] {
        if r.is_empty() {
            continue;
        }
        let Some(mut pm) = Pixmap::new(r.w, r.h) else { continue;
        };
        laid.paint(&mut pm.as_mut(), text, is_live, r, &style);
        crate::backdrop::paint::compose(canvas, &pm, r, 1.0);
    }
}

/// Paints every widget shown on `o` on one side of the depth subject
/// (`behind` it or in front), as the live canvas stacks them, over
/// `canvas`; returns the area the ones behind reach (the subject covers
/// it). A wallpaper crossfade bakes the incoming desktop with this.
#[allow(clippy::too_many_arguments)]
pub fn compose_side(canvas: &mut tiny_skia::PixmapMut<'_>, o: &OutputCx<'_>, scene: &WidgetScene, text: &mut TextPainter, now: &DateTime<Local>, behind: bool) -> Rect {
    let mut reach = Rect::default();
    for w in scene.items.iter().take(ranges::MAX_WIDGETS).filter(|w| shows(w, o)) {
        let Some(area) = widget_rect(w, o, scene, text, now) else { continue;
        };
        if behind_subject(w, o, &area) != behind {
            continue;
        }
        compose(canvas, w, o, scene, text, now);
        if behind {
            reach = reach.union(&area);
        }
    }
    reach
}

/// Where `w` draws on output `o` (physical px), for Studio's drag boxes.
pub fn widget_rect(w: &DesktopWidget, o: &OutputCx<'_>, scene: &WidgetScene, text: &mut TextPainter, now: &DateTime<Local>) -> Option<Rect> {
    let output = o.output_rect();
    let laid = lay_out(w, o, scene, now, text)?;
    Some(laid.rect(false, o.scale120, output).union(&laid.rect(true, o.scale120, output)))
}

/// A widget's id and box as fractions of a preview frame `[x, y, w, h]`.
pub type WidgetBox = (String, [f32; 4]);

/// One widget of a preview drawn on its own: its pixels (straight RGBA,
/// `rect`'s size) and, in frame pixels, the rectangle they cover and the
/// box its placement positions. Moving the widget moves the picture
/// (`rect` keeps its offset from the box), so a drag never repaints it.
pub struct PreviewLayer {
    pub rect: Rect,
    /// `x, y, w, h` of the placed box.
    pub outer: (f32, f32, f32, f32),
}

impl PreviewLayer {
    /// Where the picture goes when the widget is placed at `place` on a
    /// `frame` (frame px, top-left).
    pub fn at(&self, place: &mandara_config::desktop_widgets::Placement, frame: (f32, f32)) -> (f32, f32) {
        let (x, y) = place.origin(frame, (self.outer.2, self.outer.3));
        (x + self.rect.x as f32 - self.outer.0, y + self.rect.y as f32 - self.outer.1)
    }
}

/// `w` alone on a transparent `size` frame, cropped to what it draws (see
/// [`PreviewLayer`]). Studio and gallery tiles use example scene data.
pub fn preview_layer(w: &DesktopWidget, size: (u32, u32), fonts: &FontNames, primary: Color, text: &mut TextPainter) -> Option<(image::RgbaImage, PreviewLayer)> {
    let scene = WidgetScene::preview(vec![w.clone()]);
    live_layer(w, size, fonts, primary, &scene, text)
}

/// Like [`preview_layer`], but with a live [`WidgetScene`] — what the GPUI
/// wallpaper draws when the software canvas is unavailable
/// (`MANDARA_WALLPAPER_RENDERER=gpui` or a fallback).
pub fn live_layer(
    w: &DesktopWidget,
    size: (u32, u32),
    fonts: &FontNames,
    primary: Color,
    scene: &WidgetScene,
    text: &mut TextPainter,
) -> Option<(image::RgbaImage, PreviewLayer)> {
    let names: [&str; 0] = [];
    let o = OutputCx {
        id: 0,
        names: &names,
        logical: (size.0 as f32, size.1 as f32),
        physical: size,
        scale120: mandara_core::shm_canvas::SCALE_DENOMINATOR,
        tone: None,
        primary,
        fonts,
        depth: false,
        subject: None,
        safe: Insets::default(),
    };
    let now = Local::now();
    let output = o.output_rect();
    let opacity = w.place.opacity();
    let (union, outer, parts): (Rect, (f32, f32, f32, f32), Vec<(Rect, Pixmap)>) = {
        let laid = lay_out(w, &o, scene, &now, text)?;
        let (rect, live) = (laid.rect(false, o.scale120, output), laid.rect(true, o.scale120, output));
        let inks = inks_for(w, &o, scene, rect.union(&live));
        let style = style_for(w, o.fonts, inks, opacity, laid.k);
        let mut parts = Vec::new();
        for (r, is_live) in [(rect, false), (live, true)] {
            if r.is_empty() {
                continue;
            }
            let mut pm = Pixmap::new(r.w, r.h)?;
            laid.paint(&mut pm.as_mut(), text, is_live, r, &style);
            parts.push((r, pm));
        }
        (rect.union(&live), laid.outer, parts)
    };
    if union.is_empty() {
        return None;
    }
    let mut canvas = Pixmap::new(union.w, union.h)?;
    for (r, pm) in &parts {
        crate::backdrop::paint::compose(&mut canvas.as_mut(), pm, Rect::new(r.x - union.x, r.y - union.y, r.w, r.h), 1.0);
    }
    Some((straight(canvas)?, PreviewLayer { rect: union, outer }))
}

/// A widget preview (all of `items` on a transparent `size` frame, as
/// straight RGBA) and each widget's box as fractions of the frame.
pub fn preview(items: &[DesktopWidget], size: (u32, u32), fonts: &FontNames, primary: Color, text: &mut TextPainter) -> Option<(image::RgbaImage, Vec<WidgetBox>)> {
    let mut canvas = Pixmap::new(size.0.max(1), size.1.max(1))?;
    let names: [&str; 0] = [];
    let o = OutputCx { id: 0, names: &names, logical: (size.0 as f32, size.1 as f32), physical: size, scale120: mandara_core::shm_canvas::SCALE_DENOMINATOR, tone: None, primary, fonts, depth: false, subject: None, safe: Insets::default() };
    let scene = WidgetScene::preview(items.to_vec());
    let now = Local::now();
    let mut boxes = Vec::new();
    let (fw, fh) = (size.0.max(1) as f32, size.1.max(1) as f32);
    for w in items {
        compose(&mut canvas.as_mut(), w, &o, &scene, text, &now);
        if let Some(r) = widget_rect(w, &o, &scene, text, &now) {
            boxes.push((w.id.clone(), [r.x as f32 / fw, r.y as f32 / fh, r.w as f32 / fw, r.h as f32 / fh]));
        }
    }
    Some((straight(canvas)?, boxes))
}

/// Straight RGBA → a GPUI image (BGRA), for Studio.
pub fn render_image(mut rgba: image::RgbaImage) -> std::sync::Arc<gpui::RenderImage> {
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    std::sync::Arc::new(gpui::RenderImage::new(smallvec::smallvec![image::Frame::new(rgba)]))
}

fn straight(canvas: Pixmap) -> Option<image::RgbaImage> {
    let (w, h) = (canvas.width(), canvas.height());
    let mut img = image::RgbaImage::from_raw(w, h, canvas.take())?;
    for p in img.pixels_mut() {
        let a = p.0[3] as u32;
        if a > 0 && a < 255 {
            for channel in &mut p.0[..3] {
                *channel = ((u32::from(*channel) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some(img)
}

/// A thumbnail of `w` alone on a transparent `w × h` frame (Studio's
/// gallery), as straight RGBA.
pub fn thumbnail(w: &DesktopWidget, size: (u32, u32), fonts: &FontNames, primary: Color, text: &mut TextPainter) -> Option<image::RgbaImage> {
    let mut canvas = Pixmap::new(size.0.max(1), size.1.max(1))?;
    let names: [&str; 0] = [];
    let o = OutputCx { id: 0, names: &names, logical: (size.0 as f32, size.1 as f32), physical: size, scale120: mandara_core::shm_canvas::SCALE_DENOMINATOR, tone: None, primary, fonts, depth: false, subject: None, safe: Insets::default() };
    let scene = WidgetScene::preview(Vec::new());
    compose(&mut canvas.as_mut(), w, &o, &scene, text, &Local::now());
    straight(canvas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_config::desktop_widgets::Placement;

    fn scene(items: Vec<DesktopWidget>) -> WidgetScene {
        WidgetScene { items, visible: vec!["DP-1".into()], ..Default::default() }
    }

    #[test]
    fn preview_pixels_keep_alpha_and_unpremultiply_each_color_channel() {
        let mut canvas = Pixmap::new(2, 1).unwrap();
        canvas.data_mut().copy_from_slice(&[64, 32, 16, 128, 0, 0, 0, 0]);
        assert_eq!(straight(canvas).unwrap().as_raw(), &[128, 64, 32, 128, 0, 0, 0, 0]);
    }

    #[test]
    fn covered_desktops_and_disabled_clocks_do_not_schedule_widget_timers() {
        let mut scene = scene(vec![DesktopWidget::default(),DesktopWidget { kind:WidgetKind::Date(Default::default()),..Default::default() }]);
        let widgets = OutWidgets::default();
        let now = Local::now();let at = Instant::now();
        assert!(next_wake(&widgets,&["DP-1"],&scene,now,at).is_some());
        scene.visible.clear();
        assert!(next_wake(&widgets,&["DP-1"],&scene,now,at).is_none());
        scene.visible.push("DP-1".into());
        for widget in &mut scene.items { widget.enabled = false; }
        assert!(next_wake(&widgets,&["DP-1"],&scene,now,at).is_none());
    }

    #[test]
    fn shared_calendar_and_unit_settings_invalidate_cached_widget_planes_immediately() {
        let fonts = FontNames::default();
        let names = ["DP-1"];
        let output = OutputCx { id:1,names:&names,logical:(1920.0,1080.0),physical:(1920,1080),scale120:120,tone:None,primary:Color::hex("#0088ff"),fonts:&fonts,depth:false,subject:None,safe:Insets::default() };
        let mut scene = scene(vec![DesktopWidget { id:"date".into(),kind:WidgetKind::Date(Default::default()),..Default::default() }]);
        let mut host = Recorder::default();
        let mut widgets = OutWidgets::default();
        let mut text = TextPainter::new();
        let now = Local::now();
        step_static(&mut host,&mut widgets,&output,&scene,&mut text,now,0).unwrap();
        let first = host.paints;
        step_static(&mut host,&mut widgets,&output,&scene,&mut text,now,0).unwrap();
        assert_eq!(host.paints,first);
        scene.week_start = 6;
        step_static(&mut host,&mut widgets,&output,&scene,&mut text,now,0).unwrap();
        assert!(host.paints > first);
        let second = host.paints;
        scene.units = Units::Imperial;
        step_static(&mut host,&mut widgets,&output,&scene,&mut text,now,0).unwrap();
        assert!(host.paints > second);
    }

    #[test]
    fn clock_strings_respect_hours_and_numerals() {
        use chrono::TimeZone as _;
        let now = Local.with_ymd_and_hms(2026, 8, 22, 0, 9, 5).unwrap();
        let c = ClockWidget { face: ClockFace::Minimal, ..Default::default() };
        let s = clock_strings(&now, &c, false, None, false, 0);
        assert_eq!((s.hours.as_str(), s.minutes.as_str(), s.time.as_str()), ("12", "09", "12:09"));
        assert_eq!(s.meridiem.as_deref(), Some("AM"));
        // Western digits in every language, Eastern Arabic included.
        let h24 = clock_strings(&now, &ClockWidget { locale: mandara_config::desktop_widgets::TextOptions { language: "ar".into(), ..Default::default() }, ..c.clone() }, true, Some(&("sun", "23°".into())), false, 0);
        assert_eq!(h24.time, "00:09");
        assert!(h24.meridiem.is_none());
        assert_eq!(h24.weather.as_ref().map(|w| w.1.as_str()), Some("23°"));
        assert!((s.day_fraction - (9.0 * 60.0 + 5.0) / SECONDS_PER_DAY).abs() < 1e-6);
        // The percent follows ring_progress (here: of the hour), in the
        // clock's own digits.
        assert_eq!(s.percent, "15%");
        let day = clock_strings(&now, &ClockWidget { ring_progress: mandara_config::desktop_widgets::RingProgress::Day, ..c.clone() }, false, None, false, 0);
        assert_eq!(day.percent, "0%");
        assert_eq!(h24.percent, "15%");
        // The stacked headline's hours are two digits even at nine in
        // the morning, so its two rows always balance.
        let morning = Local.with_ymd_and_hms(2026, 8, 22, 9, 5, 0).unwrap();
        let stacked = clock_strings(&morning, &ClockWidget { face: ClockFace::Headline, ..Default::default() }, false, None, false, 0);
        assert_eq!((stacked.hours.as_str(), stacked.minutes.as_str()), ("09", "05"));
        let plain = clock_strings(&morning, &c, false, None, false, 0);
        assert_eq!(plain.hours, "9", "unpadded faces keep their one-digit hour");
    }

    /// A compositor stand-in: which planes exist, which are mapped, the
    /// bytes their buffers hold and the rect each was last painted at.
    #[derive(Default)]
    struct Recorder {
        exists: std::collections::BTreeSet<usize>,
        bytes: std::collections::BTreeMap<usize, u64>,
        rects: std::collections::BTreeMap<usize, Rect>,
        /// Last `keep` flag passed to each plane's paint (#268).
        keeps: std::collections::BTreeMap<usize, bool>,
        /// Paints and plane moves so far.
        paints: usize,
        moves: usize,
    }

    impl Planes for Recorder {
        fn paint(&mut self, _id: u32, index: usize, place: Place, _damage: Option<Rect>, keep: bool, _clear: bool, paint: impl FnOnce(&mut tiny_skia::PixmapMut<'_>)) -> anyhow::Result<bool> {
            let Place::Rect(r) = place else { panic!("widgets paint plain rects") };
            let mut pm = Pixmap::new(r.w.max(1), r.h.max(1)).expect("plane pixmap");
            paint(&mut pm.as_mut());
            self.exists.insert(index);
            self.bytes.insert(index, u64::from(r.w.max(1)) * u64::from(r.h.max(1)) * 4);
            self.rects.insert(index, r);
            self.keeps.insert(index, keep);
            self.paints += 1;
            Ok(true)
        }

        fn hide(&mut self, _id: u32, index: usize) {
            self.bytes.remove(&index);
            self.rects.remove(&index);
        }

        fn remove_plane(&mut self, id: u32, index: usize) {
            self.hide(id, index);
            self.exists.remove(&index);
        }

        fn has_plane(&self, _id: u32, index: usize) -> bool {
            self.exists.contains(&index)
        }

        fn is_mapped(&self, _id: u32, index: usize) -> bool {
            self.bytes.contains_key(&index)
        }

        fn frame_ready(&self, _id: u32) -> bool {
            true
        }

        fn move_plane(&mut self, _id: u32, index: usize, to: Rect) -> bool {
            match self.rects.get_mut(&index) {
                Some(r) if r.w == to.w && r.h == to.h => {
                    *r = to;
                    self.moves += 1;
                    true
                }
                _ => false,
            }
        }
    }

    impl Recorder {
        fn mapped(&self) -> Vec<usize> {
            self.bytes.keys().copied().collect()
        }
    }

    fn clock_at(id: &str, anchor: mandara_config::desktop_widgets::Anchor) -> DesktopWidget {
        DesktopWidget { id: id.into(), place: Placement { anchor, ..Default::default() }, kind: WidgetKind::Clock(ClockWidget { face: ClockFace::Minimal, ..Default::default() }), ..Default::default() }
    }

    /// Dragging a widget in edit mode slides its planes (no repaint per
    /// pointer event); where it lands it is painted once more, exactly.
    #[test]
    fn weather_repaints_at_date_boundaries_without_a_clock_or_refresh() {
        use mandara_config::desktop_widgets::{WeatherLayout, WeatherWidget};
        let fonts = FontNames::default();
        let names = ["DP-1"];
        let output = OutputCx { id: 1, names: &names, logical: (1920.0, 1080.0), physical: (1920, 1080), scale120: mandara_core::shm_canvas::SCALE_DENOMINATOR, tone: None, primary: Color::oklch(0.6, 0.15, 200.0), fonts: &fonts, depth: false, subject: None, safe: Insets::default() };
        let widget = DesktopWidget { kind: WidgetKind::Weather(WeatherWidget { layout: WeatherLayout::Thermometer, ..Default::default() }), ..Default::default() };
        let mut scene = scene(vec![widget]);
        let before = DateTime::parse_from_rfc3339("2026-11-05T23:59:59Z").unwrap().with_timezone(&Local);
        let after = before + chrono::Duration::seconds(1);
        let mut forecast = texts::sample_forecast(before.with_timezone(&chrono::Utc).date_naive());
        forecast.timezone = Some("UTC".parse().unwrap());
        scene.forecast = Some(forecast);
        let mut text = TextPainter::new();
        let mut host = Recorder::default();
        let mut widgets = OutWidgets::default();
        step_static(&mut host, &mut widgets, &output, &scene, &mut text, before, 0).unwrap();
        let painted = host.paints;
        step_static(&mut host, &mut widgets, &output, &scene, &mut text, before, 0).unwrap();
        assert_eq!(host.paints, painted);
        step_static(&mut host, &mut widgets, &output, &scene, &mut text, after, 0).unwrap();
        assert!(host.paints > painted);
        let at = Instant::now();
        assert!(next_wake(&widgets, &names, &scene, before, at).is_some());
        scene.items[0].enabled = false;
        assert!(next_wake(&widgets, &names, &scene, before, at).is_none());
        scene.items[0].enabled = true;
        scene.visible.clear();
        assert!(next_wake(&widgets, &names, &scene, before, at).is_none());
    }

    #[test]
    fn a_dragged_widget_slides_and_is_painted_once_where_it_lands() {
        use mandara_config::desktop_widgets::Anchor;
        let fonts = FontNames::default();
        let names = ["DP-1"];
        let o = OutputCx { id: 1, names: &names, logical: (1920.0, 1080.0), physical: (1920, 1080), scale120: mandara_core::shm_canvas::SCALE_DENOMINATOR, tone: None, primary: Color::oklch(0.6, 0.15, 200.0), fonts: &fonts, depth: false, subject: None, safe: Insets::default() };
        let mut text = TextPainter::new();
        let mut host = Recorder::default();
        let mut ws = OutWidgets::default();
        let now = Local::now();
        let mut disc = clock_at("clock-1", Anchor::TopLeft);
        let (d0, _) = planes(0);
        step_static(&mut host, &mut ws, &o, &scene(vec![disc.clone()]), &mut text, now, 0).expect("step");
        let (painted, first) = (host.paints, host.rects[&d0]);
        let mut dragging = scene(vec![]);
        dragging.moving = Some(disc.id.clone());
        for step in 1..=10 {
            disc.place.x = step as f32 * 0.01;
            dragging.items = vec![disc.clone()];
            step_static(&mut host, &mut ws, &o, &dragging, &mut text, now, 0).expect("step");
        }
        assert_eq!(host.paints, painted, "no repaint while dragged");
        assert_eq!(host.rects[&d0].x - first.x, (0.1_f32 * 1920.0).round() as i32, "the plane followed");
        assert_eq!(host.moves, 10);
        // Released: painted once at the exact place.
        step_static(&mut host, &mut ws, &o, &scene(vec![disc.clone()]), &mut text, now, 0).expect("step");
        assert_eq!(host.paints, painted + 1);
        step_static(&mut host, &mut ws, &o, &scene(vec![disc.clone()]), &mut text, now, 0).expect("step");
        assert_eq!(host.paints, painted + 1, "and left alone after that");
    }

    /// Studio → Desktop → Widgets items must paint without a wallpaper tone
    /// (no loaded slot yet, failed load, or Mandara not owning the picture).
    /// Dropping them when `tone` is `None` left the live desktop empty while
    /// Studio's own preview (which paints alone) still looked fine (#268).
    #[test]
    fn widgets_tab_items_paint_without_a_wallpaper_tone() {
        let fonts = FontNames::default();
        let names = ["DP-1"];
        let o = OutputCx {
            id: 1,
            names: &names,
            logical: (1920.0, 1080.0),
            physical: (1920, 1080),
            scale120: mandara_core::shm_canvas::SCALE_DENOMINATOR,
            tone: None,
            primary: Color::oklch(0.6, 0.15, 200.0),
            fonts: &fonts,
            depth: false,
            subject: None,
            safe: Insets::default(),
        };
        let mut host = Recorder::default();
        let mut ws = OutWidgets::default();
        let mut text = TextPainter::new();
        let now = Local::now();
        let clock = DesktopWidget { id: "clock-1".into(), kind: WidgetKind::Clock(Default::default()), ..Default::default() };
        let profile = DesktopWidget { id: "profile-1".into(), kind: WidgetKind::Profile(Default::default()), ..Default::default() };
        step_static(&mut host, &mut ws, &o, &scene(vec![clock, profile]), &mut text, now, 0).expect("step");
        assert_eq!(ws.geometry().len(), 2, "both widgets get hit geometry without a tone");
        assert_eq!(host.mapped().len(), 2, "both static planes are mapped");
        assert_eq!(ws.mapped_count(&host, 1), 2, "mapped_count follows attached planes, not only layout rects");
        assert!(host.keeps.values().all(|k| *k), "static Widgets-tab planes keep their shm buffers (#268)");
    }

    /// A Fetch widget with no machine readout used to vanish entirely
    /// (`lay_out` returned `None`). The scene still counted it in
    /// `desktop_widgets` while the plane never appeared (#268).
    #[test]
    fn fetch_without_machine_info_still_maps_a_loading_plane() {
        let fonts = FontNames::default();
        let names = ["DP-1"];
        let o = OutputCx {
            id: 1,
            names: &names,
            logical: (1920.0, 1080.0),
            physical: (1920, 1080),
            scale120: mandara_core::shm_canvas::SCALE_DENOMINATOR,
            tone: None,
            primary: Color::oklch(0.6, 0.15, 200.0),
            fonts: &fonts,
            depth: false,
            subject: None,
            safe: Insets::default(),
        };
        let mut host = Recorder::default();
        let mut ws = OutWidgets::default();
        let mut text = TextPainter::new();
        let now = Local::now();
        let fetch = DesktopWidget { id: "fetch-1".into(), kind: WidgetKind::Fetch(Default::default()), ..Default::default() };
        let mut s = scene(vec![fetch]);
        step_static(&mut host, &mut ws, &o, &s, &mut text, now, 0).expect("step");
        assert_eq!(ws.geometry().len(), 1, "loading empty state still maps a plane");
        assert_eq!(host.mapped().len(), 1);
        assert_eq!(host.keeps.get(&host.mapped()[0]), Some(&true));
        s.data.fetch = Some(FetchInfo {
            user: "u".into(),
            host: "h".into(),
            os: "Linux".into(),
            kernel: "6".into(),
            desktop: "mango".into(),
            cpu: "cpu".into(),
            ..Default::default()
        });
        let before = host.paints;
        step_static(&mut host, &mut ws, &o, &s, &mut text, now, 0).expect("step");
        assert!(host.paints > before, "real fetch data repaints the plane");
        assert_eq!(ws.geometry().len(), 1);
    }

    #[test]
    fn plane_set_matches_the_enabled_widgets_after_every_change() {
        use mandara_config::desktop_widgets::{Anchor, DateWidget, DesktopWidgetsConfig};
        let fonts = FontNames::default();
        let names = ["DP-1"];
        let o = OutputCx { id: 1, names: &names, logical: (1920.0, 1080.0), physical: (1920, 1080), scale120: mandara_core::shm_canvas::SCALE_DENOMINATOR, tone: None, primary: Color::oklch(0.6, 0.15, 200.0), fonts: &fonts, depth: false, subject: None, safe: Insets::default() };
        let mut text = TextPainter::new();
        let mut host = Recorder::default();
        let mut ws = OutWidgets::default();
        let now = Local::now();
        let mut cfg = DesktopWidgetsConfig::default();
        // What the renderer is given: the enabled, painted widgets.
        let mut step = |cfg: &DesktopWidgetsConfig, host: &mut Recorder, ws: &mut OutWidgets| {
            let items: Vec<DesktopWidget> = cfg.painted().cloned().collect();
            step_static(host, ws, &o, &scene(items), &mut text, now, 0).expect("step");
        };
        let first = clock_at("clock-1", Anchor::TopLeft);
        let second = clock_at("clock-2", Anchor::BottomRight);
        let (d0, _) = planes(0);
        let (d1, _) = planes(1);

        // Add: each widget gets exactly the planes it draws.
        cfg.items = vec![first.clone(), second.clone()];
        step(&cfg, &mut host, &mut ws);
        assert_eq!(host.mapped(), [d0, d1], "static planes painted");
        assert!(host.exists.iter().all(|p| [d0, d1].contains(p)));
        let first_rect = host.rects[&d0];
        let second_rect = host.rects[&d1];
        assert_ne!(first_rect, second_rect, "the two corners paint apart");

        // Remove: the second goes, its plane holds no buffer.
        cfg.items = vec![first.clone()];
        step(&cfg, &mut host, &mut ws);
        assert_eq!(host.mapped(), [d0], "the removed clock's plane is gone");
        assert!(!host.has_plane(1, d1) && !host.bytes.contains_key(&d1), "and holds no buffer");

        // Disable: switched off widgets leave the canvas too.
        cfg.items = vec![first.clone(), second.clone()];
        step(&cfg, &mut host, &mut ws);
        assert_eq!(host.mapped(), [d0, d1]);
        cfg.items[0].enabled = false;
        step(&cfg, &mut host, &mut ws);
        // The renderer is given the enabled widgets only: the second clock
        // takes the first planes, the second pair goes.
        assert_eq!(host.mapped(), [d0], "the disabled clock's plane is gone");
        assert_eq!(host.rects[&d0], second_rect);
        assert!(!host.has_plane(1, d1));

        // Change kind: a clock turned into the calendar keeps its plane.
        cfg.items[0].enabled = true;
        cfg.items[1].kind = WidgetKind::Date(DateWidget::default());
        step(&cfg, &mut host, &mut ws);
        assert_eq!(host.mapped(), [d0, d1], "the calendar paints where the clock was");
        assert!(host.exists.iter().all(|p| [d0, d1].contains(p)));

        // Reorder: each plane shows the widget now at its index.
        cfg.items = vec![second.clone(), first.clone()];
        step(&cfg, &mut host, &mut ws);
        assert_eq!(host.mapped(), [d0, d1]);
        assert_eq!((host.rects[&d0], host.rects[&d1]), (second_rect, first_rect), "planes repainted for their new owners");

        // Remove everything (a look with only the depth clock): no plane,
        // no buffer left.
        cfg.items.clear();
        step(&cfg, &mut host, &mut ws);
        assert!(host.exists.is_empty() && host.bytes.values().sum::<u64>() == 0, "{:?}", host.exists);
        assert!(ws.states.is_empty());
    }
    #[test]
    fn tab_morph_registry_and_frame_bucket_expire() {
        use mandara_config::desktop_widgets::TasksWidget;
        let started = 1_000_000;
        note_task_tab_switch("morph-test-card", false, started);
        assert_eq!(task_morph("morph-test-card", started), Some(TabMorph { from_notes: false, started_ms: started }), "running at the switch instant");
        assert!(task_morph("morph-test-card", started + productivity::TAB_MORPH_MS - 1).is_some(), "still running just before the end");
        assert_eq!(task_morph("morph-test-card", started + productivity::TAB_MORPH_MS), None, "settled at the end, and forgotten");
        // The frame bucket follows the same life: present while morphing.
        let w = DesktopWidget { id: "morph-test-card".into(), kind: WidgetKind::Tasks(TasksWidget::default()), ..Default::default() };
        let mut s = scene(vec![w.clone()]);
        s.data.tasks.insert(w.id.clone(), TasksInfo { morph: Some(TabMorph { from_notes: false, started_ms: started }), ..Default::default() });
        assert_eq!(tasks_morph_frame(&w, &s, started), Some(started.div_euclid(productivity::TAB_FRAME_MS)), "a bucket at the switch");
        assert_eq!(tasks_morph_frame(&w, &s, started + productivity::TAB_MORPH_MS), None, "no bucket once settled");
        assert_eq!(tasks_morph_frame(&DesktopWidget::default(), &s, started), None, "only a tasks card morphs");
    }

    #[test]
    fn a_running_tab_morph_wakes_per_frame_and_a_settled_one_never() {
        use chrono::TimeZone as _;
        use mandara_config::desktop_widgets::TasksWidget;
        let started_ms = 3_000_000;
        let w = DesktopWidget { id: "morph-wake-card".into(), kind: WidgetKind::Tasks(TasksWidget::default()), ..Default::default() };
        let mut s = scene(vec![w.clone()]);
        s.data.tasks.insert(w.id.clone(), TasksInfo { morph: Some(TabMorph { from_notes: false, started_ms }), ..Default::default() });
        let widgets = OutWidgets::default();
        let at = Instant::now();
        let during = Local.timestamp_millis_opt(started_ms + 100).single().expect("a time");
        let wake = next_wake(&widgets, &["DP-1"], &s, during, at).expect("a morph asks for frame wakes");
        assert!(wake <= Duration::from_millis(productivity::TAB_FRAME_MS as u64) + TICK_SLACK, "wakes within a frame: {wake:?}");
        let after = Local.timestamp_millis_opt(started_ms + productivity::TAB_MORPH_MS + 1000).single().expect("a time");
        assert!(next_wake(&widgets, &["DP-1"], &s, after, at).is_none(), "a settled card never wakes the renderer");
        s.visible.clear();
        assert!(next_wake(&widgets, &["DP-1"], &s, during, at).is_none(), "nor does a hidden desktop morph");
    }

    #[test]
    fn a_minute_only_clock_schedules_updates_only_on_an_unlocked_visible_desktop() {
        let clock = DesktopWidget { kind: WidgetKind::Clock(Default::default()), ..Default::default() };
        let mut scene = scene(vec![clock]);
        let outputs = ["DP-1".to_string()];
        let now = chrono::Local::now(); let at = Instant::now();
        for (off, locked, visible, ticks) in [(false, false, true, true), (true, false, true, false), (false, true, true, false), (false, false, false, false)] {
            scene.set_visibility(&outputs, off, locked, |_| visible);
            assert_eq!(next_wake(&OutWidgets::default(), &["DP-1"], &scene, now, at).is_some(), ticks);
        }
    }

    #[test]
    fn stats_cache_cpu_needs_two_reads_and_reuses_within_the_interval() {
        use crate::widgets::system::CpuTimes;
        let t0 = Instant::now();
        let mut cache = StatsCache::default();
        assert!(cache.due(t0), "nothing sampled yet: due");
        let raw = |mem: f32, battery: Option<u8>| StatsRaw { mem: Some(mem), battery, temp_c: Some(58.0), gpu: Some(0.35), gpu_temp_c: Some(47.0), ..StatsRaw::default() };
        let first = cache.refresh(t0, Some(CpuTimes { busy: 200, total: 1_000 }), raw(0.5, Some(80)));
        assert_eq!(first.cpu, None, "the first sample has no previous to difference against (never a faked 0%)");
        assert_eq!((first.mem, first.battery), (Some(0.5), Some(80)));
        assert_eq!((first.temp_c, first.gpu), (Some(58.0), Some(0.35)));
        // The first sample joins each history; the missing CPU adds none.
        assert!(first.cpu_history.is_empty() && first.mem_history == [0.5] && first.battery_history == [0.8]);
        assert!((first.temp_history[0] - temp_fraction(58.0)).abs() < 1e-6);
        assert!(!cache.due(t0 + Duration::from_millis(1_000)), "inside the interval the cached readings stand");
        assert!(cache.due(t0 + STATS_SAMPLE_EVERY), "due again on the sample beat");
        // A quarter of the next thousand jiffies busy: 250 / 1000.
        let second = cache.refresh(t0 + STATS_SAMPLE_EVERY, Some(CpuTimes { busy: 450, total: 2_000 }), raw(0.6, None));
        assert!((second.cpu.expect("a second read differences") - 0.25).abs() < 1e-6);
        assert_eq!(second.mem, Some(0.6));
        assert_eq!(second.battery, None, "a machine with no battery reads as none, not a number");
        assert_eq!(second.cpu_history, [0.25], "the CPU line starts at its first real sample");
        assert_eq!(second.battery_history, [0.8], "a missing reading leaves the line where it was");
        assert!(!cache.due(t0 + STATS_SAMPLE_EVERY + Duration::from_millis(1_000)));
        // A read that carries its CPU (the demo's) needs no differencing.
        let demo = cache.refresh(t0 + STATS_SAMPLE_EVERY * 2, None, StatsRaw { cpu: Some(0.1), ..StatsRaw::default() });
        assert_eq!(demo.cpu, Some(0.1));
        assert_eq!(demo.cpu_history, [0.25, 0.1]);
    }

    #[test]
    fn stats_tiles_wake_on_the_sample_bucket_only_while_seen() {
        use chrono::TimeZone as _;
        use mandara_config::desktop_widgets::StatsWidget;
        let w = DesktopWidget { id: "stats-1".into(), kind: WidgetKind::Stats(StatsWidget::default()), ..Default::default() };
        let mut s = scene(vec![w]);
        let widgets = OutWidgets::default();
        let at = Instant::now();
        let during = Local.timestamp_millis_opt(3_000_100).single().expect("a time");
        let wake = next_wake(&widgets, &["DP-1"], &s, during, at).expect("a seen stats tile asks for sample wakes");
        assert!(wake <= Duration::from_millis(STATS_SAMPLE_MS as u64) + TICK_SLACK, "wakes within a sample bucket: {wake:?}");
        s.visible.clear();
        assert!(next_wake(&widgets, &["DP-1"], &s, during, at).is_none(), "nor does a hidden desktop sample");
    }

}
