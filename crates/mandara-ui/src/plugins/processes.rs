//! Process hunter: search running processes by name, command line or PID
//! and end them (SIGTERM, with a force-kill follow-up when a process
//! ignores it). Same-name processes can be grouped (`firefox ×12`, click to
//! expand; "End all" signals every member). Live CPU / memory cards with
//! history lines head the panel; sampling runs in the background every 1.5 s
//! only while the panel is open. Opens from the launcher ("Processes") even
//! when it isn't placed in the bar; commands `processes list|kill`.
//!
//! The filtered / grouped / sorted list is derived once per sample (or
//! when the query, sort or grouping changes) and cached, so frames of the
//! open animation and hover redraws never re-scan or re-sort the table.
//! Closing the panel frees only transient state (selection, hover, arming,
//! the toast): the last sample — process table, groups, history lines and
//! the sampler's tick baseline — stays, so a reopen shows the last list at
//! once (at its last height) while a fresh sample runs in the background.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash as _, Hasher as _};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext as _, ElementId, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px, size,
};
use mandara_core::{ToGpui, oklab_gradient};
use mandara_i18n::{t, tf, tk, tr};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry};
use mandara_services::processes::{self, Process, Sampler, SortBy};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::fn_view;
use super::panel_fx::{
    ANGLE_DOWN_DEG, BADGE_APP, BADGE_CPU, BADGE_MEMORY, BadgeFit, EXPIRY_MARGIN, History, PILL_H_PX, SMALL_ICON_PX, TURN_CPU, TURN_MEMORY,
    ViewSet, alpha, empty_state, glow, line_chart, meter, on_pastel, partner, pastel, percent_text, readable, redraw_in, rim, shape_badge,
};
use super::resources::demo;
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{icon_button, reveal, text, tokens};
use crate::text_field::TextField;
use crate::widgets::system::format_bytes;

pub const ID: &str = "processes";

const PANEL_W: f32 = 560.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive, the desktop stats cards' language: tonal cards
// with large corners, grouped rows without dividers, cookie badges on
// pastels, hero summary cards with history lines and pill-shaped
// controls.

/// The header row and its arch badge (the app's front door).
const HEADER_H: f32 = 44.0;
const HEADER_BADGE_PX: f32 = 40.0;
const HEADER_GAP_PX: f32 = tokens::MD;
const HEADER_TITLE_GAP_PX: f32 = 2.0;

// Surfaces.
/// Outer cards (the summary strip and the process list).
const CARD_RADIUS_PX: f32 = 20.0;
/// A row inside the list card, and a child row nested under its group.
const ROW_RADIUS_PX: f32 = 14.0;
const CHILD_RADIUS_PX: f32 = 12.0;
/// Rows sit this far inside the list card, so their hover fill never
/// touches its edge.
const LIST_PAD_PX: f32 = 2.0;

// Summary cards (the panel's heroes): each measure its own tonal card,
// the desktop stats cards' layout — cookie badge and title, the figure
// large, its detail line, and its full-width history line under it.
const HERO_BADGE_PX: f32 = 32.0;
const HERO_VALUE_PX: f32 = 36.0;
const HERO_VALUE_LINE_PX: f32 = 40.0;
const HERO_VALUE_TOP_PX: f32 = tokens::XS;
/// The detail line's height (one BODY_S line).
const DETAIL_H_PX: f32 = 16.0;
const HERO_CHART_TOP_PX: f32 = 6.0;
const HERO_CHART_H_PX: f32 = 26.0;
/// Card height: padding plus the badge row, value, detail and chart, so
/// the panel height and the cards can never drift apart.
const HERO_H: f32 = tokens::MD * 2.0 + HERO_BADGE_PX + HERO_VALUE_TOP_PX + HERO_VALUE_LINE_PX + DETAIL_H_PX + HERO_CHART_TOP_PX + HERO_CHART_H_PX;

const SEARCH_H: f32 = 40.0;
const COLS_H: f32 = 18.0;
const ROW_H: f32 = 52.0;
const CHILD_H: f32 = 44.0;
const ROW_GAP: f32 = 2.0;
/// Rows visible before the list scrolls (a cut row hints at more).
const LIST_ROWS_VISIBLE: f32 = 7.5;
/// Visible list height before it scrolls.
const LIST_MAX_H: f32 = LIST_ROWS_VISIBLE * (ROW_H + ROW_GAP);
const EMPTY_H: f32 = 176.0;
const FOOTER_H: f32 = 26.0;
/// Initial panel height before the first sample sizes it: header, heroes,
/// controls, columns and the empty placeholder list, summed as in the
/// render's own height formula, so the first open morphs straight to
/// placeholder size instead of bouncing through a wrong one.
const INITIAL_H: f32 = PAD * 2.0 + HEADER_H + GAP + HERO_H + GAP + SEARCH_H + CONTROLS_GAP_PX + COLS_H + COLUMNS_GAP_PX + EMPTY_H;
/// Rows (processes or groups) rendered at most.
const ROWS: usize = 40;
/// History samples (≈ 27 s at the hub's 1.5 s cadence).
const HISTORY: usize = 18;
/// Process-table sample period in ms (`refresh_ms`).
pub const DEFAULT_REFRESH_MS: i64 = 1500;
pub const REFRESH_MS_RANGE: (i64, i64) = (500, 10_000);
/// A sample this close to due counts as due (render timers jitter).
const SAMPLE_SLACK: Duration = Duration::from_millis(100);
/// Gap before a second table when the first has no CPU baseline.
const BASELINE_GAP: Duration = Duration::from_millis(250);
/// Sparkline samples are at least this far apart.
const HISTORY_GAP: Duration = Duration::from_millis(1200);
/// A "End" press arms the button; a second press within this sends SIGTERM.
const ARM: Duration = Duration::from_secs(3);
/// After SIGTERM, offer force kill if the process is still alive by then.
const GRACE: Duration = Duration::from_millis(1500);
/// Redraw cadence while an End button is armed or a SIGTERM is pending.
const TRANSIENT_TICK: Duration = Duration::from_millis(500);
/// App names whose icons were pre-resolved off-thread (bounded).
const WARMED_CAP: usize = 1024;
/// Processes returned by `processes list`.
const CLI_LIST_MAX: usize = 50;
/// A process using at least this much CPU (percent of one core) reads hot
/// (`hot_cpu_percent`).
pub const DEFAULT_HOT_CPU_PERCENT: i64 = 50;
pub const HOT_CPU_RANGE: (i64, i64) = (5, 400);

/// CPU meter scale of one render: the busiest row and the hot threshold.
#[derive(Copy, Clone, Debug)]
struct CpuScale {
    max: f32,
    hot: f32,
}

/// Sample period (`refresh_ms`).
fn sample_every(cx: &App) -> Duration {
    let ms: i64 = crate::state::config(cx).read(cx).snapshot().plugins.setting(ID, "refresh_ms", DEFAULT_REFRESH_MS);
    Duration::from_millis(ms.clamp(REFRESH_MS_RANGE.0, REFRESH_MS_RANGE.1) as u64)
}

/// Hot threshold as the rows report it: `hot_cpu_percent` is a percent of
/// one core (the setting says so, and saved values keep that meaning), while
/// a row's CPU is a share of the whole machine, so it is divided by the
/// machine's cores before the two are compared.
fn hot_cpu(cx: &App) -> f32 {
    let pct: i64 = crate::state::config(cx).read(cx).snapshot().plugins.setting(ID, "hot_cpu_percent", DEFAULT_HOT_CPU_PERCENT);
    hot_cpu_value(pct, processes::cpu_capacity())
}
/// Keep the configured per-core threshold on the sampler's host-wide basis.
fn hot_cpu_value(pct: i64, host_cpus: usize) -> f32 {
    pct.clamp(HOT_CPU_RANGE.0, HOT_CPU_RANGE.1) as f32 / host_cpus.max(1) as f32
}
/// CPU meters are scaled to at least the whole machine's 100 percent.
const CPU_SCALE_FLOOR: f32 = 100.0;
/// PIDs previewed in a group's detail line.
const PID_PREVIEW: usize = 4;
/// Calls `on_close` once the panel behind `p` has fully closed (its open
/// progress is back at zero). Arm it from the panel's render; one watch runs
/// per `armed` flag at a time and ends after firing, so a closed panel costs
/// nothing.
pub(super) fn on_panel_close(p: &PanelCx, armed: &Rc<Cell<bool>>, cx: &mut App, on_close: impl FnOnce(&mut App) + 'static) {
    super::panel_fx::visibility::on_close(p, armed, cx, on_close);
}

/// `ink_on`: backgrounds lighter than this get dark ink.
const INK_SWITCH_L: f32 = 0.64;
/// Dark ink `(lightness, chroma)` and light ink lightness (OKLCH).
const DARK_INK: (f32, f32) = (0.2, 0.02);
const LIGHT_INK_L: f32 = 0.99;

// Avatars: a tonal seat with the app glyph, and the run-state dot.
const AVATAR_PX: f32 = 34.0;
const AVATAR_RADIUS_PX: f32 = 12.0;
const AVATAR_GLYPH_FRAC: f32 = 0.64;
const STATE_DOT_PX: f32 = 10.0;
/// The run-state dot hangs this far past the avatar's corner.
const STATE_DOT_OFFSET_PX: f32 = -2.0;
const CHILD_DOT_PX: f32 = 6.0;
/// Guide line of an expanded group's children.
const GUIDE_W_PX: f32 = 2.0;
const GUIDE_ALPHA: f32 = 0.09;

// Badges.
const BADGE_H_PX: f32 = 16.0;
const BADGE_PAD_X_PX: f32 = 6.0;
const BADGE_TEXT_PX: f32 = 10.0;
const BADGE_FILL: (f32, f32) = (0.14, 0.1);

// Columns.
const CPU_COL_W_PX: f32 = 68.0;
const CPU_METER_W_PX: f32 = 52.0;
const CPU_METER_H_PX: f32 = 4.0;
const CPU_CELL_GAP_PX: f32 = 4.0;
const CPU_FROM_ALPHA: f32 = 0.75;
const MEM_COL_W_PX: f32 = 66.0;
const COLUMN_LABEL_ALPHA: f32 = 0.85;

// Action pill.
const ACTION_PAD_X_PX: f32 = 11.0;
const ACTION_GAP_PX: f32 = 5.0;
/// Action label size: the label size, keeping even the longest pill
/// ("Force kill ×N") compact where it floats over the row's end.
const ACTION_TEXT_PX: f32 = text::LABEL;
/// Travel of the End pill while it fades in over the figures.
const ACTION_SLIDE_PX: f32 = 8.0;
/// Spring value under which the pill (and the figures it replaces) is hidden.
const ACTION_SHOW_EPSILON: f32 = 0.002;
const PENDING_FILL_ALPHA: f32 = 0.06;
const ACTION_SOFT: (f32, f32) = (0.16, 0.11);
const ACTION_HOVER: (f32, f32) = (0.26, 0.18);
/// Force-kill fill: darken coral by this much, never below the floor.
const FORCE_DARKEN_L: f32 = 0.08;
const FORCE_MIN_L: f32 = 0.3;
/// Glows `(alpha, blur, dy)` under force-kill and armed buttons.
const FORCE_GLOW: (f32, f32, f32) = (0.35, 8.0, 1.0);
const ARMED_GLOW: (f32, f32, f32) = (0.3, 8.0, 1.0);

// Rows.
const ROW_PAD_X_PX: f32 = 8.0;
const ROW_INNER_GAP_PX: f32 = 10.0;
const ROW_HOVER: (f32, f32) = (0.05, 0.04);
const ROW_SELECTED: (f32, f32) = (0.1, 0.08);
const ROW_ARMED: (f32, f32) = (0.1, 0.07);
const TITLE_GAP_PX: f32 = 6.0;
const CHEVRON_BOX_PX: f32 = 16.0;
const CHEVRON_GAP_PX: f32 = 4.0;

// Search / sort controls.
const SEG_INSET_PX: f32 = 3.0;
const SEG_PAD_X_PX: f32 = 10.0;
const SEG_GAP_PX: f32 = 5.0;
const SEG_TRACK_GAP_PX: f32 = 2.0;
const SEG_HOVER_ALPHA: f32 = 0.05;
const SEARCH_PAD_L_PX: f32 = 12.0;
const SEARCH_PAD_R_PX: f32 = 2.0;
const SEARCH_ICON_PX: f32 = 14.0;
const CLEAR_BUTTON_PX: f32 = 26.0;
/// Gap between the controls row and the column labels.
const CONTROLS_GAP_PX: f32 = 10.0;
const COLUMNS_GAP_PX: f32 = 4.0;
const GROUP_TOGGLE_HOVER_ALPHA: f32 = 0.1;
const GROUP_TOGGLE_OFF_ALPHA: f32 = 0.06;

// List chrome.
const LIST_FADE_PX: f32 = 22.0;
/// The list counts as clipped within this of its maximum height.
const CLIP_EPSILON_PX: f32 = 0.5;
/// Size changes smaller than this don't resize the panel.
const RESIZE_EPSILON_PX: f32 = 0.5;
/// The footer line is this much shorter than its slot.
const FOOTER_INSET_PX: f32 = 4.0;
const FOOTER_GAP_PX: f32 = 6.0;
const FOOTER_ICON_PX: f32 = 11.0;
const BAR_ICON_PX: f32 = 15.0;

// Toast.
const TOAST_H: f32 = 36.0;
const TOAST_PAD_L_PX: f32 = 6.0;
const TOAST_PAD_R_PX: f32 = 14.0;
/// Toast drop shadow: alpha `(dark, light)`, blur and dy.
const TOAST_SHADOW: (f32, f32) = (0.45, 0.14);
const TOAST_SHADOW_BLUR_PX: f32 = 14.0;
const TOAST_SHADOW_DY_PX: f32 = 4.0;
const TOAST_BADGE_PX: f32 = 24.0;
const TOAST_BADGE_ALPHA: f32 = 0.16;
/// The toast keeps this much panel padding clear on each side.
const TOAST_SIDE_PADS: f32 = 4.0;

/// What an action button / selection refers to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Pid(u32),
    Group(String),
}

/// Same-name processes, summed. `members` index the cached results.
#[derive(Clone, Debug)]
struct Group {
    name: String,
    members: Vec<usize>,
    cpu: f32,
    rss: u64,
}

impl Group {
    fn pids(&self, results: &[Process]) -> Vec<u32> {
        self.members.iter().map(|&i| results[i].pid).collect()
    }
}

/// Groups `results` by name. With a query the relevance order (first
/// appearance) is kept; otherwise groups are ordered by their totals.
fn group(results: &[Process], sort: SortBy, ranked: bool) -> Vec<Group> {
    let mut index: HashMap<&str, usize> = HashMap::new();
    let mut out: Vec<Group> = Vec::new();
    for (i, p) in results.iter().enumerate() {
        match index.get(p.name.as_str()) {
            Some(&g) => {
                let g = &mut out[g];
                g.cpu += p.cpu;
                g.rss += p.rss;
                g.members.push(i);
            }
            None => {
                index.insert(&p.name, out.len());
                out.push(Group { name: p.name.clone(), members: vec![i], cpu: p.cpu, rss: p.rss });
            }
        }
    }
    for group in &mut out { group.cpu = group.cpu.min(CPU_SCALE_FLOOR); }
    if !ranked {
        match sort {
            SortBy::Cpu => out.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.rss.cmp(&a.rss))),
            SortBy::Memory => out.sort_by(|a, b| b.rss.cmp(&a.rss).then(b.cpu.total_cmp(&a.cpu))),
            SortBy::Name => out.sort_by_cached_key(|g| g.name.to_lowercase()),
        }
    }
    out
}

#[derive(Clone, Copy, Debug, Default)]
struct Totals {
    mem_used: u64,
    mem_total: u64,
    cores: usize,
    running: usize,
}

/// Kibibytes → bytes (`/proc/meminfo` reports kB).
#[cfg(not(target_os = "freebsd"))]
const BYTES_PER_KIB: u64 = 1024;

fn meminfo() -> (u64, u64) {
    if demo::active() {
        let (used, total, _, _) = demo::meminfo();
        return (used, total);
    }
    #[cfg(target_os = "freebsd")]
    {
        mandara_services::freebsd::host::memory().map(|m| (m.used(), m.total)).unwrap_or_default()
    }
    #[cfg(not(target_os = "freebsd"))]
    {
        linux_meminfo()
    }
}

#[cfg(not(target_os = "freebsd"))]
fn linux_meminfo() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let field = |name: &str| -> u64 { text.lines().find(|l| l.starts_with(name)).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).unwrap_or(0) * BYTES_PER_KIB };
    let total = field("MemTotal:");
    (total.saturating_sub(field("MemAvailable:")), total)
}

/// Logical CPUs on the same host-wide basis as the process sampler.
fn cores() -> usize {
    if demo::active() {
        return demo::threads();
    }
    mandara_services::processes::cpu_capacity()
}

/// This user's uid (asked once, not per row per frame).
fn my_uid() -> u32 {
    static UID: OnceLock<u32> = OnceLock::new();
    *UID.get_or_init(|| rustix::process::getuid().as_raw())
}

/// A stable element id for a name (no per-frame `format!`).
fn name_id(prefix: &'static str, name: &str) -> ElementId {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    name.hash(&mut h);
    ElementId::NamedInteger(SharedString::new_static(prefix), h.finish())
}

/// What the cached list was derived from.
#[derive(Clone, Debug, PartialEq)]
struct ListKey {
    generation: u64,
    query: String,
    sort: SortBy,
    grouping: bool,
}

/// The filtered (and optionally grouped) list for one [`ListKey`].
#[derive(Default)]
struct ListCache {
    key: Option<ListKey>,
    results: Vec<Process>,
    groups: Vec<Group>,
    max_cpu: f32,
}

struct Hunter {
    sampler: Arc<Mutex<Sampler>>,
    procs: Vec<Process>,
    /// Bumped per sample; keys the list cache.
    generation: u64,
    /// Bumped when panel state is freed; samples from an older epoch are
    /// dropped on arrival.
    epoch: u64,
    /// Height of the list block (rows + footer) at the last sample, kept
    /// across a close so the reopen placeholder has the same size.
    placeholder_h: f32,
    /// A close watch is running.
    close_watch: Rc<Cell<bool>>,
    list: ListCache,
    sampled: Option<Instant>,
    in_flight: bool,
    sort: SortBy,
    grouped: bool,
    expanded: HashSet<String>,
    selected: Option<Key>,
    /// The row under the pointer (its End pill and figures crossfade).
    hovered: Option<Key>,
    /// Action → when its End button was armed.
    armed: HashMap<Key, Instant>,
    /// PID → when SIGTERM was sent.
    terminated: HashMap<u32, Instant>,
    /// (ok, message, shown at).
    status: Option<(bool, SharedString, Instant)>,
    totals: Totals,
    cpu: History,
    mem: History,
    /// Names whose icons were already resolved off-thread.
    warmed: HashSet<String>,
    /// The panel view(s); async samples and the search field notify these.
    views: ViewSet,
}

impl Default for Hunter {
    fn default() -> Self {
        Self {
            sampler: Arc::new(Mutex::new(Sampler::new())),
            procs: Vec::new(),
            generation: 0,
            epoch: 0,
            placeholder_h: EMPTY_H,
            close_watch: Rc::default(),
            list: ListCache::default(),
            sampled: None,
            in_flight: false,
            sort: SortBy::Cpu,
            grouped: true,
            expanded: HashSet::new(),
            selected: None,
            hovered: None,
            armed: HashMap::new(),
            terminated: HashMap::new(),
            status: None,
            totals: Totals::default(),
            cpu: History::new(HISTORY),
            mem: History::new(HISTORY),
            warmed: HashSet::new(),
            views: ViewSet::default(),
        }
    }
}

impl Hunter {
    fn absorb(&mut self, procs: Vec<Process>, (mem_used, mem_total): (u64, u64)) {
        let running = procs.iter().filter(|p| p.state == 'R').count();
        self.totals = Totals { mem_used, mem_total, cores: cores(), running };
        // A terminated process is alive while it is still in the table.
        self.terminated.retain(|pid, _| procs.iter().any(|p| p.pid == *pid));
        self.procs = procs;
        self.generation = self.generation.wrapping_add(1);
        self.sampled = Some(Instant::now());
        self.in_flight = false;
        self.armed.retain(|_, t| t.elapsed() < ARM);
        if let Some(Key::Pid(pid)) = self.selected
            && !self.procs.iter().any(|p| p.pid == pid)
        {
            self.selected = None;
        }
        if let Some(Key::Pid(pid)) = self.hovered
            && !self.procs.iter().any(|p| p.pid == pid)
        {
            self.hovered = None;
        }
    }

    /// Frees the transient panel state (the panel closed): selection,
    /// hover, arming, terminated pids and the toast. The last sample
    /// stays — process table, derived list, totals, histories, warmed
    /// icons and the sampler's tick baseline — so a reopen shows the
    /// last list at once while a fresh sample runs in the background
    /// (the sampler's baseline over the closed interval is the more
    /// accurate average anyway). Sort, grouping and placeholder height
    /// survive as before. The epoch bump still discards any sample that
    /// was in flight across the close, and `in_flight` is cleared so the
    /// next open can sample again.
    fn free(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.in_flight = false;
        self.expanded = HashSet::new();
        self.selected = None;
        self.hovered = None;
        self.armed = HashMap::new();
        self.terminated = HashMap::new();
        self.status = None;
    }

    /// Re-derives the list only when the sample, query, sort or grouping
    /// changed (never per frame).
    fn ensure_list(&mut self, query: &str, grouping: bool) {
        let key = ListKey { generation: self.generation, query: query.to_string(), sort: self.sort, grouping };
        if self.list.key.as_ref() == Some(&key) {
            return;
        }
        let results = processes::search(&self.procs, query, self.sort);
        let groups = if grouping { group(&results, self.sort, !query.is_empty()) } else { Vec::new() };
        let max_cpu = if grouping { groups.iter().map(|g| g.cpu).fold(CPU_SCALE_FLOOR, f32::max) } else { results.iter().map(|p| p.cpu).fold(CPU_SCALE_FLOOR, f32::max) };
        self.list = ListCache { key: Some(key), results, groups, max_cpu };
    }

    /// Names not yet warmed (marks them warmed).
    fn names_to_warm(&mut self) -> Vec<String> {
        if self.warmed.len() > WARMED_CAP {
            self.warmed.clear();
        }
        let mut out = Vec::new();
        for p in &self.procs {
            if !self.warmed.contains(&p.name) {
                self.warmed.insert(p.name.clone());
                out.push(p.name.clone());
            }
        }
        out
    }

    fn armed(&self, key: &Key) -> bool {
        self.armed.get(key).is_some_and(|t| t.elapsed() < ARM)
    }

    /// Signals `targets` (`(pid, name)`), recording the outcome as a toast.
    fn end(&mut self, key: &Key, targets: &[(u32, String)], force: bool) {
        let mut ended = 0usize;
        let mut error: Option<String> = None;
        for (pid, _) in targets {
            match processes::kill(*pid, force) {
                Ok(()) => {
                    ended += 1;
                    if !force {
                        self.terminated.insert(*pid, Instant::now());
                    }
                }
                Err(e) => error = Some(tr(&e)),
            }
        }
        self.armed.remove(key);
        let msg = match (targets, ended, &error) {
            ([(pid, name)], 1, _) => {
                let args: [(&str, &dyn std::fmt::Display); 2] = [("name", name), ("pid", pid)];
                if force { tf("Killed {name} ({pid})", &args) } else { tf("Asked to quit: {name} ({pid})", &args) }
            }
            (_, 0, Some(e)) => e.clone(),
            (_, n, None) => {
                let name = targets.first().map(|(_, n)| n.as_str()).unwrap_or_default();
                let args: [(&str, &dyn std::fmt::Display); 2] = [("count", &n), ("name", &name)];
                if force { tf("Force-killed {count} × {name}", &args) } else { tf("Asked {count} × {name} to quit", &args) }
            }
            (_, n, Some(e)) => tf("{failed} of {count} could not be ended: {error}", &[("failed", &(targets.len() - n)), ("count", &targets.len()), ("error", e)]),
        };
        self.status = Some((error.is_none(), msg.into(), Instant::now()));
    }
}

type Shared = Rc<RefCell<Hunter>>;

/// One process-table sample (blocking; runs on the background executor).
fn sample(sampler: &Mutex<Sampler>) -> Vec<Process> {
    sampler.lock().map(|mut s| s.sample()).unwrap_or_default()
}

/// Starts a background sample when one is due (or `force`d); the panel
/// re-renders when it lands. A first table without a CPU baseline is
/// re-sampled after an executor timer (no thread sleeps).
fn refresh(h: &Shared, force: bool, cx: &mut App) {
    let every = sample_every(cx);
    let (sampler, epoch) = {
        let mut hb = h.borrow_mut();
        let due = force || hb.sampled.is_none_or(|t| t.elapsed() >= every.saturating_sub(SAMPLE_SLACK));
        if hb.in_flight || !due {
            return;
        }
        hb.in_flight = true;
        (hb.sampler.clone(), hb.epoch)
    };
    let executor = cx.background_executor().clone();
    let h = h.clone();
    cx.spawn(async move |cx| {
        let first = {
            let sampler = sampler.clone();
            executor.spawn(async move { sample(&sampler) }).await
        };
        let procs = if !first.is_empty() && first.iter().all(|p| p.cpu == 0.0) {
            // No CPU baseline yet: take a second table shortly.
            executor.timer(BASELINE_GAP).await;
            executor.spawn(async move { sample(&sampler) }).await
        } else {
            first
        };
        let mem = executor.spawn(async { meminfo() }).await;
        let (warm, views) = {
            let mut hb = h.borrow_mut();
            if hb.epoch != epoch {
                // The panel closed (state freed) while this sample ran.
                return;
            }
            hb.absorb(procs, mem);
            (hb.names_to_warm(), hb.views.clone())
        };
        // Resolve new app icons off the UI thread so rows never block on
        // an icon-theme search (the resolver caches globally).
        if !warm.is_empty() {
            executor
                .spawn(async move {
                    for name in warm {
                        let _ = crate::apps::icon_for_app_id(&name, false);
                    }
                })
                .detach();
        }
        views.notify_async(cx);
    })
    .detach();
}

// ── Pieces ───────────────────────────────────────────────────────────────

/// A tonal card in the M3E container ladder: a flat fill, the shared corner
/// family and rim, without the chromatic-glass sheen.
fn tonal_card(fill: Color, radius: f32, palette: &MandaraPalette) -> gpui::Div {
    div().clipped_card_surface(radius, Fill(fill, None), rim(palette), palette)
}

/// Legible foreground on a solid `bg` (dark ink on light fills).
fn ink_on(bg: Color) -> Color {
    if bg.lightness() > INK_SWITCH_L { Color::oklch(DARK_INK.0, DARK_INK.1, bg.hue()) } else { Color::oklch(LIGHT_INK_L, 0.0, 0.0) }
}

fn state_dot(state: char, palette: &MandaraPalette) -> Option<Color> {
    match state {
        'R' => Some(palette.success_emerald),
        'D' => Some(palette.warning_amber),
        'Z' | 'X' => Some(palette.urgent_coral),
        'T' | 't' => Some(palette.on_surface_variant),
        _ => None,
    }
}

/// App icon on its tonal seat with an optional run-state dot.
fn avatar(name: &str, side: f32, dot: Option<Color>, palette: &MandaraPalette) -> AnyElement {
    let ring = crate::shell::frame_color(palette);
    div()
        .relative()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(AVATAR_RADIUS_PX)))
        .bg(palette.surface_container_high.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(super::workspaces::app_icon(name, side * AVATAR_GLYPH_FRAC, palette.on_surface_variant, false, palette))
        .when_some(dot, |el, c| {
            el.child(
                div()
                    .absolute()
                    .inset_end(px(STATE_DOT_OFFSET_PX))
                    .bottom(px(STATE_DOT_OFFSET_PX))
                    .size(px(STATE_DOT_PX))
                    .rounded_full()
                    .border_2()
                    .border_color(ring.hsla())
                    .bg(c.hsla()),
            )
        })
        .into_any_element()
}

fn badge(label: impl Into<SharedString>, tint: Color, palette: &MandaraPalette) -> AnyElement {
    div()
        .flex_none()
        .h(px(BADGE_H_PX))
        .px(px(BADGE_PAD_X_PX))
        .rounded_full()
        .flex()
        .items_center()
        .bg(tint.with_alpha(alpha(BADGE_FILL, palette)).hsla())
        .font_features(tabular_nums())
        .text_size(px(BADGE_TEXT_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tint.hsla())
        .child(label.into())
        .into_any_element()
}

/// CPU column: tabular percent over a slim gradient meter.
fn cpu_cell(cpu: f32, scale: CpuScale, primed: bool, palette: &MandaraPalette) -> AnyElement {
    let (max_cpu, hot) = (scale.max, cpu >= scale.hot);
    let (from, to) = if hot {
        (palette.warning_amber, palette.urgent_coral)
    } else {
        let a = readable(palette.primary, palette);
        (a.with_alpha(CPU_FROM_ALPHA), readable(partner(palette.primary), palette))
    };
    let frac = if max_cpu > 0.0 { (cpu / max_cpu).clamp(0.0, 1.0) } else { 0.0 };
    div()
        .w(px(CPU_COL_W_PX))
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .gap(px(CPU_CELL_GAP_PX))
        .child(
            div()
                .font_features(tabular_nums())
                .text_size(px(text::BODY_S))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if hot { readable(palette.urgent_coral, palette).hsla() } else { palette.on_surface.hsla() })
                .child(if primed { SharedString::from(ltr_isolate(&format!("{cpu:.1}%"))) } else { SharedString::new_static("–") }),
        )
        .child(div().w(px(CPU_METER_W_PX)).child(meter(frac, CPU_METER_H_PX, from, to, palette)))
        .into_any_element()
}

/// Memory column: tabular usage over a meter of the machine's memory.
fn mem_cell(rss: u64, total: u64, palette: &MandaraPalette) -> AnyElement {
    let frac = if total > 0 { (rss as f32 / total as f32).clamp(0.0, 1.0) } else { 0.0 };
    let from = readable(palette.tertiary, palette).with_alpha(CPU_FROM_ALPHA);
    let to = readable(partner(palette.tertiary), palette);
    div()
        .w(px(MEM_COL_W_PX))
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .gap(px(CPU_CELL_GAP_PX))
        .child(
            div()
                .font_features(tabular_nums())
                .text_size(px(text::BODY_S))
                .text_color(palette.on_surface_variant.hsla())
                .child(ltr_isolate(&format_bytes(rss))),
        )
        .child(div().w(px(CPU_METER_W_PX)).child(meter(frac, CPU_METER_H_PX, from, to, palette)))
        .into_any_element()
}

/// The End → Confirm → (Ending…) → Force kill button for one process or a
/// whole group (`pids`, all named `name`). `pinned` keeps it visible
/// without hover (selected / armed); the row's hover shows it too. The
/// pill crossfades with the figures (see [`action_overlay`] / [`figures`]).
fn action(key: Key, name: &str, pids: Vec<u32>, h: &Shared, palette: &MandaraPalette, pinned: bool) -> AnyElement {
    let n = pids.len();
    let (armed, pending, sent, hovered) = {
        let hb = h.borrow();
        let mut sent = 0usize;
        let mut pending = false;
        for pid in &pids {
            if let Some(at) = hb.terminated.get(pid) {
                sent += 1;
                pending |= at.elapsed() < GRACE;
            }
        }
        (hb.armed(&key), pending, sent, hb.hovered.as_ref() == Some(&key))
    };
    let offer_force = sent > 0 && !pending;
    let shows = pending || offer_force || pinned || hovered;
    let spring_id = match &key {
        Key::Pid(pid) => ElementId::from(("proc-act-anim", *pid as usize)),
        Key::Group(name) => name_id("grp-act-anim", name),
    };
    let coral = palette.urgent_coral;
    let id = match &key {
        Key::Pid(pid) => ElementId::from(("proc-act", *pid as usize)),
        Key::Group(name) => name_id("grp-act", name),
    };
    let base = div()
        .id(id.clone())
        .h(px(PILL_H_PX))
        .px(px(ACTION_PAD_X_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(ACTION_GAP_PX))
        .whitespace_nowrap()
        .text_size(px(ACTION_TEXT_PX))
        .font_weight(FontWeight::SEMIBOLD);
    if pending {
        return action_overlay(
            base.bg(palette.on_surface.with_alpha(PENDING_FILL_ALPHA).hsla())
                .text_color(palette.on_surface_variant.hsla())
                .child(icon("timer", SMALL_ICON_PX, palette.on_surface_variant))
                .child(t("Ending…"))
                .into_any_element(),
            spring_id.clone(),
            shows,
        );
    }
    let h = h.clone();
    let name = name.to_string();
    let targets = move |alive_only: bool| -> Vec<(u32, String)> {
        pids.iter().filter(|pid| !alive_only || processes::is_alive(**pid)).map(|pid| (*pid, name.clone())).collect()
    };
    if offer_force {
        let deep = coral.with_lightness((coral.lightness() - FORCE_DARKEN_L).max(FORCE_MIN_L));
        let ink = ink_on(deep);
        let label: SharedString = if n > 1 { tf("Force kill ×{count}", &[("count", &sent)]).into() } else { t("Force kill").into() };
        let (glow_alpha, glow_blur, glow_dy) = FORCE_GLOW;
        return action_overlay(
            base.cursor_pointer()
                .bg(deep.hsla())
                .shadow(vec![glow(deep.with_alpha(glow_alpha), glow_blur, 0.0, glow_dy)])
                .text_color(ink.hsla())
                .child(icon("bolt", SMALL_ICON_PX, ink))
                .child(label)
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    // Only still-running members (checked at click time).
                    let alive = targets(true);
                    h.borrow_mut().end(&key, &alive, true);
                    refresh(&h, true, cx);
                    let views = h.borrow().views.clone();
                    views.notify(cx);
                })
                .into_any_element(),
            spring_id.clone(),
            shows,
        );
    }
    let ink = ink_on(coral);
    let soft = readable(coral, palette);
    let label: SharedString = match (armed, n > 1) {
        (true, false) => t("Confirm").into(),
        (true, true) => tf("Confirm ×{count}", &[("count", &n)]).into(),
        (false, false) => t("End").into(),
        (false, true) => t("End all").into(),
    };
    let (soft_fill, hover_fill) = (alpha(ACTION_SOFT, palette), alpha(ACTION_HOVER, palette));
    let (glow_alpha, glow_blur, glow_dy) = ARMED_GLOW;
    action_overlay(
        base.cursor_pointer()
            .when(armed, |el| el.bg(coral.hsla()).text_color(ink.hsla()).shadow(vec![glow(coral.with_alpha(glow_alpha), glow_blur, 0.0, glow_dy)]))
            .when(!armed, |el| {
                el.bg(coral.with_alpha(soft_fill).hsla())
                    .text_color(soft.hsla())
                    .hover(move |s| s.bg(coral.with_alpha(hover_fill).hsla()))
            })
            .child(icon(if armed { "check" } else { "close" }, SMALL_ICON_PX, if armed { ink } else { soft }))
            .child(label)
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                let mut hb = h.borrow_mut();
                if hb.armed(&key) {
                    hb.end(&key, &targets(false), false);
                    drop(hb);
                    refresh(&h, true, cx);
                } else {
                    hb.armed.insert(key.clone(), Instant::now());
                    hb.selected = Some(key.clone());
                    drop(hb);
                }
                let views = h.borrow().views.clone();
                views.notify(cx);
            })
            .into_any_element(),
        spring_id,
        shows,
    )
}

/// The End pill floating over the row's end while `shows` (hovered, pinned,
/// ending or force-kill): it fades and slides in from the end edge on the
/// same spring the figures crossfade with (see [`figures`]), so the name
/// column keeps the row's full width and nothing snaps.
fn action_overlay(pill: AnyElement, id: ElementId, shows: bool) -> AnyElement {
    let overlay = div()
        .absolute()
        .inset_end(px(ROW_PAD_X_PX))
        .top_0()
        .bottom_0()
        .row()
        .items_center()
        .child(pill);
    crate::components::motion::spring(overlay, id, if shows { 1.0 } else { 0.0 }, crate::components::motion::Feel::FastSpatial, move |el, v| {
        let s = v.clamp(0.0, 1.0);
        el.opacity(s)
            .inset_end(px(ROW_PAD_X_PX + (1.0 - s) * ACTION_SLIDE_PX))
            .when(s < ACTION_SHOW_EPSILON, |el| el.invisible())
    })
    .into_any_element()
}

/// The CPU and memory figures, crossfading out while the row's action pill
/// shows (`shows`: hovered or pinned by selection / arming) on the same
/// spring, so the pill floats over clean space instead of doubling up with
/// the numbers under it.
fn figures(shows: bool, id: ElementId, cpu: AnyElement, mem: AnyElement) -> AnyElement {
    let base = div().row().gap(px(ROW_INNER_GAP_PX)).flex_none().child(cpu).child(mem);
    crate::components::motion::spring(base, id, if shows { 1.0 } else { 0.0 }, crate::components::motion::Feel::FastSpatial, move |el, v| {
        let s = v.clamp(0.0, 1.0);
        el.opacity(1.0 - s).when(s > 1.0 - ACTION_SHOW_EPSILON, |el| el.invisible())
    })
    .into_any_element()
}

fn row_shell(id: ElementId, height: f32, radius: f32, selected: bool, armed: bool, palette: &MandaraPalette) -> gpui::Stateful<gpui::Div> {
    let hover = palette.on_surface.with_alpha(alpha(ROW_HOVER, palette));
    let sel = readable(palette.primary, palette).with_alpha(alpha(ROW_SELECTED, palette));
    let warn = palette.urgent_coral.with_alpha(alpha(ROW_ARMED, palette));
    div()
        .id(id)
        .relative()
        .h(px(height))
        .flex_none()
        .px(px(ROW_PAD_X_PX))
        .rounded(px(radius))
        .row()
        .items_center()
        .gap(px(ROW_INNER_GAP_PX))
        .cursor_pointer()
        .when(armed, |el| el.bg(warn.hsla()))
        .when(selected && !armed, |el| el.bg(sel.hsla()))
        .when(!selected && !armed, |el| el.hover(move |s| s.bg(hover.hsla())))
}

/// Name line: name, optional count / owner / PID badges.
fn title_line(name: &str, count: usize, owner: Option<&str>, pid: Option<u32>, palette: &MandaraPalette) -> AnyElement {
    div()
        .row()
        .items_center()
        .gap(px(TITLE_GAP_PX))
        .min_w(px(0.0))
        .child(
            div()
                .min_w(px(0.0))
                .text_size(px(text::BODY))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.on_surface.hsla())
                .truncate()
                .child(ltr_isolate(name)),
        )
        .when(count > 1, |el| el.child(badge(ltr_isolate(&format!("×{count}")), readable(palette.primary, palette), palette)))
        .when_some(owner, |el, u| el.child(badge(u.to_string(), readable(palette.tertiary, palette), palette)))
        .when_some(pid, |el, pid| {
            el.child(
                div()
                    .flex_none()
                    .font_features(tabular_nums())
                    .text_size(px(text::LABEL))
                    .text_color(palette.on_surface_variant.hsla())
                    .child(ltr_isolate(&pid.to_string())),
            )
        })
        .into_any_element()
}

/// Supporting line: the command, at body-small in the quieter ink.
fn sub_line(s: &str, palette: &MandaraPalette) -> AnyElement {
    div()
        .text_start()
        .font_features(tabular_nums())
        .text_size(px(text::BODY_S))
        .text_color(palette.on_surface_variant.hsla())
        .truncate()
        .child(s.to_string())
        .into_any_element()
}

fn single_row(p: &Process, h: &Shared, palette: &MandaraPalette, scale: CpuScale, primed: bool, mem_total: u64, radius: f32, child: bool) -> AnyElement {
    let key = Key::Pid(p.pid);
    let (selected, armed, hovered_row) = {
        let hb = h.borrow();
        (hb.selected.as_ref() == Some(&key), hb.armed(&key), hb.hovered.as_ref() == Some(&key))
    };
    let pinned = selected || armed;
    let shows_fig = pinned || hovered_row;
    let owner = (p.uid != my_uid()).then_some(p.user.as_str());
    let cmd = if p.cmdline.is_empty() { &p.name } else { &p.cmdline };
    let h2 = h.clone();
    let k2 = key.clone();
    let (h3, k3) = (h.clone(), key.clone());
    let lead = if child {
        // Children of an expanded group: a guide line instead of the icon.
        div()
            .w(px(AVATAR_PX))
            .h_full()
            .flex_none()
            .flex()
            .justify_center()
            .child(div().w(px(GUIDE_W_PX)).h_full().rounded_full().bg(palette.on_surface.with_alpha(GUIDE_ALPHA).hsla()))
            .into_any_element()
    } else {
        avatar(&p.name, AVATAR_PX, state_dot(p.state, palette), palette)
    };
    row_shell(ElementId::from(("proc", p.pid as usize)), if child { CHILD_H } else { ROW_H }, radius, selected, armed, palette)
        .child(lead)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(if child {
                    div()
                        .row()
                        .items_center()
                        .gap(px(TITLE_GAP_PX))
                        .child(
                            div()
                                .font_features(tabular_nums())
                                .text_size(px(text::BODY_S))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.on_surface.hsla())
                                .child(tf("PID {pid}", &[("pid", &ltr_isolate(&p.pid.to_string()))])),
                        )
                        .when_some(owner, |el, u| el.child(badge(u.to_string(), readable(palette.tertiary, palette), palette)))
                        .when_some(state_dot(p.state, palette), |el, c| el.child(div().size(px(CHILD_DOT_PX)).rounded_full().bg(c.hsla())))
                        .into_any_element()
                } else {
                    title_line(&p.name, 1, owner, Some(p.pid), palette)
                })
                .child(sub_line(cmd, palette)),
        )
        .child(figures(shows_fig, ElementId::from(("proc-fig", p.pid as usize)), cpu_cell(p.cpu, scale, primed, palette), mem_cell(p.rss, mem_total, palette)))
        .child(action(key, &p.name, vec![p.pid], h, palette, pinned))
        .on_hover(move |hovered, _, cx| {
            let changed = {
                let mut hb = h3.borrow_mut();
                if *hovered {
                    if hb.hovered.as_ref() == Some(&k3) {
                        false
                    } else {
                        hb.hovered = Some(k3.clone());
                        true
                    }
                } else if hb.hovered.as_ref() == Some(&k3) {
                    hb.hovered = None;
                    true
                } else {
                    false
                }
            };
            if changed {
                let views = h3.borrow().views.clone();
                views.notify(cx);
            }
        })
        .on_click(move |_, _, cx| {
            let views = {
                let mut hb = h2.borrow_mut();
                hb.selected = if hb.selected.as_ref() == Some(&k2) { None } else { Some(k2.clone()) };
                hb.views.clone()
            };
            views.notify(cx);
        })
        .into_any_element()
}

fn group_row(g: &Group, results: &[Process], h: &Shared, palette: &MandaraPalette, scale: CpuScale, primed: bool, mem_total: u64, radius: f32, child_radius: f32, rows: &mut Vec<AnyElement>) {
    let key = Key::Group(g.name.clone());
    let (selected, armed, expanded, hovered_row) = {
        let hb = h.borrow();
        (hb.selected.as_ref() == Some(&key), hb.armed(&key), hb.expanded.contains(&g.name), hb.hovered.as_ref() == Some(&key))
    };
    let pinned = selected || armed;
    let shows_fig = pinned || hovered_row;
    let me = my_uid();
    let members = || g.members.iter().map(|&i| &results[i]);
    let owner = members().find(|p| p.uid != me).map(|p| p.user.as_str());
    let pids: Vec<String> = members().take(PID_PREVIEW).map(|p| p.pid.to_string()).collect();
    let more = if g.members.len() > PID_PREVIEW { "…" } else { "" };
    let detail = tf("{count} processes · PIDs {pids}{more}", &[("count", &ltr_isolate(&g.members.len().to_string())), ("pids", &ltr_isolate(&pids.join(", "))), ("more", &more)]);
    let busiest = members().map(|p| p.state).find(|s| *s == 'R').unwrap_or('S');
    let (h2, name) = (h.clone(), g.name.clone());
    let (h3, k3) = (h.clone(), key.clone());
    let chevron_path = if crate::bidi::rtl() { "icons/chevron-left.svg" } else { "icons/chevron-right.svg" };
    let chevron_turn = if crate::bidi::rtl() { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 };
    let chevron = div()
        .size(px(CHEVRON_BOX_PX))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(crate::components::motion::chevron(
            name_id("grp-chevron", &g.name),
            expanded,
            0.0,
            chevron_turn,
            gpui::svg().path(chevron_path).size(px(SMALL_ICON_PX)).flex_none().text_color(palette.on_surface_variant.hsla()),
        ));
    let head = row_shell(name_id("grp", &g.name), ROW_H, radius, selected || expanded, armed, palette)
        .child(avatar(&g.name, AVATAR_PX, state_dot(busiest, palette), palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(div().row().items_center().gap(px(CHEVRON_GAP_PX)).min_w(px(0.0)).child(title_line(&g.name, g.members.len(), owner, None, palette)).child(chevron))
                .child(sub_line(&detail, palette)),
        )
        .child(figures(shows_fig, name_id("proc-fig", &g.name), cpu_cell(g.cpu, scale, primed, palette), mem_cell(g.rss, mem_total, palette)))
        .child(action(key, &g.name, g.pids(results), h, palette, pinned))
        .on_hover(move |hovered, _, cx| {
            let changed = {
                let mut hb = h3.borrow_mut();
                if *hovered {
                    if hb.hovered.as_ref() == Some(&k3) {
                        false
                    } else {
                        hb.hovered = Some(k3.clone());
                        true
                    }
                } else if hb.hovered.as_ref() == Some(&k3) {
                    hb.hovered = None;
                    true
                } else {
                    false
                }
            };
            if changed {
                let views = h3.borrow().views.clone();
                views.notify(cx);
            }
        })
        .on_click(move |_, _, cx| {
            let views = {
                let mut hb = h2.borrow_mut();
                if !hb.expanded.remove(&name) {
                    hb.expanded.insert(name.clone());
                }
                hb.selected = Some(Key::Group(name.clone()));
                hb.views.clone()
            };
            views.notify(cx);
        })
        .into_any_element();
    rows.push(head);
    if expanded {
        rows.extend(members().map(|p| single_row(p, h, palette, scale, primed, mem_total, child_radius, true)));
    }
}

/// One summary measure as its own card: a cookie badge and title, the
/// figure large, its detail line, and its history line under it — the
/// desktop stats cards' layout at this panel's stat size.
#[allow(clippy::too_many_arguments)]
fn hero_card(
    icon_name: &'static str,
    label: &'static str,
    badge: BadgeFit,
    turn: u32,
    frac: f32,
    detail: String,
    history: &History,
    color: Color,
    palette: &MandaraPalette,
    display: SharedString,
    radius: f32,
) -> AnyElement {
    tonal_card(palette.surface_container_low, radius, palette)
        .flex_1()
        .min_w(px(0.0))
        .h(px(HERO_H))
        .p(px(tokens::MD))
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(HERO_BADGE_PX))
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(shape_badge(icon_name, HERO_BADGE_PX, badge, turn, palette))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(text::BODY)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).truncate().child(label)),
        )
        .child(
            div()
                .mt(px(HERO_VALUE_TOP_PX))
                .font_family(display)
                .font_features(tabular_nums())
                .text_size(px(HERO_VALUE_PX))
                .line_height(px(HERO_VALUE_LINE_PX))
                .font_weight(FontWeight::BLACK)
                .text_color(palette.on_surface.hsla())
                .child(percent_text(frac)),
        )
        .child(
            div()
                .h(px(DETAIL_H_PX))
                .line_height(px(DETAIL_H_PX))
                .text_size(px(text::BODY_S))
                .font_features(tabular_nums())
                .text_color(palette.on_surface_variant.hsla())
                .truncate()
                .text_start()
                .child(detail),
        )
        .child(div().mt(px(HERO_CHART_TOP_PX)).child(line_chart(history, HERO_CHART_H_PX, frac, color, palette)))
        .into_any_element()
}

fn segmented(h: &Shared, palette: &MandaraPalette) -> AnyElement {
    let current = h.borrow().sort;
    // The chosen segment is a pastel pill with dark ink, like a stats
    // card's corner pill; the rest stay quiet on the track. Choosing
    // morphs the pill on a spring (fill and ink blend over, as in
    // Studio's choices) instead of snapping; the weight stays medium
    // either way so widths never jump.
    let active_fill = pastel(palette, TURN_CPU);
    let active_ink = on_pastel();
    let idle_ink = palette.on_surface_variant;
    let seg = |label: &'static str, icon_name: &'static str, which: SortBy| {
        let active = current == which;
        let h = h.clone();
        let hover_bg = palette.on_surface.with_alpha(SEG_HOVER_ALPHA);
        let clear_fill = active_fill.with_alpha(0.0);
        let base = div()
            .id(label)
            .h(px(SEARCH_H - SEG_INSET_PX * 2.0))
            .px(px(SEG_PAD_X_PX))
            .rounded_full()
            .row()
            .items_center()
            .gap(px(SEG_GAP_PX))
            .text_size(px(ACTION_TEXT_PX))
            .font_weight(FontWeight::MEDIUM);
        crate::components::motion::spring(base, label, if active { 1.0 } else { 0.0 }, crate::components::motion::Feel::FastSpatial, move |el, v| {
            let s = v.clamp(0.0, 1.0);
            el.bg(clear_fill.mix(active_fill, s).hsla())
                .text_color(idle_ink.mix(active_ink, s).hsla())
                .cursor_pointer()
                .when(!active, |el| el.hover(move |st| st.bg(hover_bg.hsla())))
                .child(icon(icon_name, SMALL_ICON_PX, idle_ink.mix(active_ink, s)))
                .child(crate::bidi::paragraph(tr(label)))
                .on_click(move |_, _, cx| {
                    let views = {
                        let mut hb = h.borrow_mut();
                        hb.sort = which;
                        hb.views.clone()
                    };
                    views.notify(cx);
                })
        })
        .into_any_element()
    };
    div()
        .h(px(SEARCH_H))
        .flex_none()
        .p(px(SEG_INSET_PX))
        .rounded_full()
        .bg(palette.surface_container_high.hsla())
        .row()
        .items_center()
        .gap(px(SEG_TRACK_GAP_PX))
        .child(seg(tk("CPU"), "cpu", SortBy::Cpu))
        .child(seg(tk("Memory"), "memory", SortBy::Memory))
        .child(seg(tk("Name"), "list-check", SortBy::Name))
        .into_any_element()
}

fn search_box(field: &Entity<TextField>, query: &str, views: &ViewSet, palette: &MandaraPalette, cx: &mut App) -> AnyElement {
    let (f, views) = (field.clone(), views.clone());
    let focused = crate::components::inputs::embed(field, cx);
    let frame = crate::components::inputs::search_frame(div(), SEARCH_H / 2.0, focused, palette);
    // The search field is a pill in the M3E layout, whatever the corner
    // scale; the other input designs keep their own shape.
    let frame = if crate::style::input_design() == crate::components::InputDesign::Classic { frame.rounded_full() } else { frame };
    frame
        .flex_1()
        .min_w(px(0.0))
        .h(px(SEARCH_H))
        .pad_start(px(SEARCH_PAD_L_PX))
        .pad_end(px(SEARCH_PAD_R_PX))
        .row()
        .items_center()
        .gap(px(SEG_TRACK_GAP_PX))
        .child(icon("search", SEARCH_ICON_PX, palette.on_surface_variant))
        .child(div().flex_1().min_w(px(0.0)).child(field.clone()))
        .when(!query.is_empty(), |el| {
            el.child(icon_button("proc-clear", "close", CLEAR_BUTTON_PX, palette.on_surface_variant, None, move |_, cx| {
                f.update(cx, |f, _| f.set(""));
                views.notify(cx);
            }))
        })
        .into_any_element()
}

fn toast(ok: bool, msg: SharedString, palette: &MandaraPalette) -> AnyElement {
    let tint = readable(if ok { palette.success_emerald } else { palette.urgent_coral }, palette);
    div()
        .absolute()
        .left(px(PAD))
        .right(px(PAD))
        .bottom(px(PAD))
        .flex()
        .justify_center()
        .child(
            div()
                .max_w(px(PANEL_W - PAD * TOAST_SIDE_PADS))
                .h(px(TOAST_H))
                .pad_start(px(TOAST_PAD_L_PX))
                .pad_end(px(TOAST_PAD_R_PX))
                .rounded_full()
                .bg(palette.surface_container_high.hsla())
                .shadow(vec![glow(Color::oklch(0.0, 0.0, 0.0).with_alpha(alpha(TOAST_SHADOW, palette)), TOAST_SHADOW_BLUR_PX, 0.0, TOAST_SHADOW_DY_PX)])
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(
                    div()
                        .size(px(TOAST_BADGE_PX))
                        .flex_none()
                        .rounded_full()
                        .bg(tint.with_alpha(TOAST_BADGE_ALPHA).hsla())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(if ok { "check" } else { "close" }, SMALL_ICON_PX, tint)),
                )
                .child(div().min_w(px(0.0)).truncate().font_features(tabular_nums()).text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).child(msg)),
        )
        .into_any_element()
}

// ── Panel ────────────────────────────────────────────────────────────────

/// The panel's header: an arch badge in the CPU pastel, the title and
/// the supporting line, and a trailing control.
fn panel_header(subtitle: String, trailing: AnyElement, palette: &MandaraPalette) -> gpui::Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP_PX))
        .child(shape_badge("crosshair", HEADER_BADGE_PX, BADGE_APP, TURN_CPU, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(HEADER_TITLE_GAP_PX))
                .text_start()
                .child(
                    div()
                        .line_height(gpui::relative(1.2))
                        .text_size(px(text::TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .whitespace_nowrap()
                        .truncate()
                        .text_color(palette.on_surface.hsla())
                        .child(t("Process hunter")),
                )
                .child(
                    div()
                        .line_height(gpui::relative(1.2))
                        .font_features(tabular_nums())
                        .text_size(px(text::BODY_S))
                        .text_color(palette.on_surface_variant.hsla())
                        .truncate()
                        .child(subtitle),
                ),
        )
        .child(trailing)
}

struct View {
    p: PanelCx,
    h: Shared,
    field: Entity<TextField>,
    size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>,
}

impl View {
    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        let h = &self.h;
        h.borrow().views.track(window);
        if self.p.progress() > 0.0 {
            refresh(h, false, cx);
            redraw_in(sample_every(cx), window, cx);
            let watch = h.borrow().close_watch.clone();
            if !watch.get() {
                let freed = h.clone();
                on_panel_close(&self.p, &watch, cx, move |_| freed.borrow_mut().free());
            }
        }
        let card_r = crate::style::radius(CARD_RADIUS_PX);
        let row_r = crate::style::radius(ROW_RADIUS_PX);
        let child_r = crate::style::radius(CHILD_RADIUS_PX);
        let query = self.field.read(cx).value.clone();
        let q = query.trim();
        // A PID query always shows the individual process.
        let pid_query = !q.is_empty() && q.chars().all(|c| c.is_ascii_digit());

        // Transient states (arming, grace, toast) and the live cards'
        // history lines (the hub's smoothed system CPU / memory).
        let sys = crate::hub::resources_entity(cx).read(cx).clone();
        let status = {
            let mut hb = h.borrow_mut();
            let grouping = hb.grouped && !pid_query;
            hb.ensure_list(q, grouping);
            let toast_for = crate::state::config(cx).read(cx).snapshot().panels.toast();
            if hb.status.as_ref().is_some_and(|(_, _, at)| at.elapsed() >= toast_for) {
                hb.status = None;
            }
            if !hb.armed.is_empty() || !hb.terminated.is_empty() {
                redraw_in(TRANSIENT_TICK, window, cx);
            }
            let now = Instant::now();
            hb.cpu.push_every(sys.cpu, HISTORY_GAP, now);
            hb.mem.push_every(sys.mem, HISTORY_GAP, now);
            hb.status.clone()
        };
        if let Some((_, _, at)) = &status {
            redraw_in(crate::state::config(cx).read(cx).snapshot().panels.toast().saturating_sub(at.elapsed()) + EXPIRY_MARGIN, window, cx);
        }

        let hb = h.borrow();
        let (total, totals, primed, grouped) = (hb.procs.len(), hb.totals, hb.sampled.is_some(), hb.grouped);
        let grouping = grouped && !pid_query;
        let list_data = &hb.list;
        let (results, groups) = (&list_data.results, &list_data.groups);
        let scale = CpuScale { max: list_data.max_cpu, hot: hot_cpu(cx) };
        let entries = if grouping { groups.len() } else { results.len() };
        let shown = entries.min(ROWS);

        // Rows (and their heights, to size the panel to its content).
        let mut list_h = 0.0;
        let mut rows: Vec<AnyElement> = Vec::with_capacity(shown);
        if grouping {
            for g in groups.iter().take(ROWS) {
                if let [only] = g.members[..] {
                    rows.push(single_row(&results[only], h, palette, scale, primed, totals.mem_total, row_r, false));
                    list_h += ROW_H + ROW_GAP;
                } else {
                    let before = rows.len();
                    group_row(g, results, h, palette, scale, primed, totals.mem_total, row_r, child_r, &mut rows);
                    list_h += ROW_H + ROW_GAP + (rows.len() - before - 1) as f32 * (CHILD_H + ROW_GAP);
                }
            }
        } else {
            for p in results.iter().take(ROWS) {
                rows.push(single_row(p, h, palette, scale, primed, totals.mem_total, row_r, false));
                list_h += ROW_H + ROW_GAP;
            }
        }
        let empty = rows.is_empty();
        let more = entries.saturating_sub(shown);
        let footer_h = if more > 0 { FOOTER_H } else { 0.0 };
        // Until the first sample, hold the last list height (placeholder).
        let placeholder_h = hb.placeholder_h;
        // Height of the scrollable list inside its card.
        let list_view_h = if !primed { placeholder_h } else if empty { EMPTY_H } else { list_h.min(LIST_MAX_H) };
        let list_card_h = if empty { list_view_h } else { list_view_h + LIST_PAD_PX * 2.0 };
        let block_h = if primed { list_card_h + footer_h } else { placeholder_h };
        let height = PAD * 2.0 + HEADER_H + GAP + HERO_H + GAP + SEARCH_H + CONTROLS_GAP_PX + COLS_H + COLUMNS_GAP_PX + block_h;
        if (f32::from(self.size_cell.get().height) - height).abs() > RESIZE_EPSILON_PX {
            self.size_cell.set(size(px(PANEL_W), px(height)));
        }

        // ── Header ───────────────────────────────────────────────────────
        let subtitle = if q.is_empty() {
            if grouping {
                tf("{n} processes · {apps} apps", &[("n", &ltr_isolate(&total.to_string())), ("apps", &ltr_isolate(&groups.len().to_string()))])
            } else {
                tf("{n} processes", &[("n", &ltr_isolate(&total.to_string()))])
            }
        } else {
            tf("{matches} of {total} match", &[("matches", &ltr_isolate(&results.len().to_string())), ("total", &ltr_isolate(&total.to_string()))])
        };
        let group_toggle = {
            let h = h.clone();
            let on = grouped;
            let hover_bg = palette.on_surface.with_alpha(GROUP_TOGGLE_HOVER_ALPHA);
            // On is a pastel pill with dark ink (a selected segment);
            // off is the quiet tonal pill. The change morphs on the
            // same spring as the sort segments.
            let (on_fill, on_ink) = (pastel(palette, TURN_CPU), on_pastel());
            let off_fill = palette.on_surface.with_alpha(GROUP_TOGGLE_OFF_ALPHA);
            let off_ink = palette.on_surface_variant;
            let base = div()
                .id("proc-group")
                .h(px(HEADER_BADGE_PX - tokens::SM))
                .px(px(ACTION_PAD_X_PX))
                .flex_none()
                .rounded_full()
                .row()
                .items_center()
                .gap(px(ACTION_GAP_PX))
                .text_size(px(ACTION_TEXT_PX))
                .font_weight(FontWeight::SEMIBOLD);
            crate::components::motion::spring(base, "proc-group", if on { 1.0 } else { 0.0 }, crate::components::motion::Feel::FastSpatial, move |el, v| {
                let s = v.clamp(0.0, 1.0);
                el.bg(off_fill.mix(on_fill, s).hsla())
                    .text_color(off_ink.mix(on_ink, s).hsla())
                    .cursor_pointer()
                    .when(!on, |el| el.hover(move |st| st.bg(hover_bg.hsla())))
                    .child(icon("grid", SMALL_ICON_PX, off_ink.mix(on_ink, s)))
                    .child(t("Group"))
                    .on_click(move |_, _, cx| {
                        let views = {
                            let mut hb = h.borrow_mut();
                            hb.grouped = !hb.grouped;
                            hb.selected = None;
                            hb.views.clone()
                        };
                        views.notify(cx);
                    })
            })
            .into_any_element()
        };
        let head = panel_header(subtitle, group_toggle.into_any_element(), palette);

        // ── Summary cards ───────────────────────────────────────────────
        let cpu_detail = if primed && totals.cores > 0 {
            tf("{cores} cores · {running} running", &[("cores", &ltr_isolate(&totals.cores.to_string())), ("running", &ltr_isolate(&totals.running.to_string()))])
        } else {
            t("sampling…").to_string()
        };
        let mem_detail = if totals.mem_total > 0 {
            tf(
                "{used} / {total}",
                &[("used", &ltr_isolate(&format_bytes(totals.mem_used))), ("total", &ltr_isolate(&format_bytes(totals.mem_total)))],
            )
        } else {
            t("sampling…").to_string()
        };
        let display = fonts(cx).display;
        let strip = div()
            .h(px(HERO_H))
            .row()
            .gap(px(GAP))
            .child(hero_card("cpu", t("CPU"), BADGE_CPU, TURN_CPU, sys.cpu, cpu_detail, &hb.cpu, readable(palette.primary, palette), palette, display.clone(), card_r))
            .child(hero_card(
                "memory",
                t("Memory"),
                BADGE_MEMORY,
                TURN_MEMORY,
                sys.mem,
                mem_detail,
                &hb.mem,
                readable(palette.tertiary, palette),
                palette,
                display,
                card_r,
            ));
        let views = hb.views.clone();
        drop(hb);
        if primed {
            h.borrow_mut().placeholder_h = block_h;
        }

        // ── Search + sort ────────────────────────────────────────────────
        let controls = div().row().items_center().gap(px(tokens::SM)).child(search_box(&self.field, &query, &views, palette, cx)).child(segmented(h, palette));

        let label = |s: &'static str| div().text_size(px(text::LABEL)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface_variant.with_alpha(COLUMN_LABEL_ALPHA).hsla()).child(s);
        let columns = div()
            .h(px(COLS_H))
            .row()
            .items_center()
            .gap(px(ROW_INNER_GAP_PX))
            .pad_start(px(ROW_PAD_X_PX + LIST_PAD_PX))
            .pad_end(px(ROW_PAD_X_PX + LIST_PAD_PX))
            .child(div().w(px(AVATAR_PX)).flex_none())
            .child(div().flex_1().child(label(if grouping { t("APP") } else { t("PROCESS") })))
            .child(div().w(px(CPU_COL_W_PX)).flex().justify_end().child(label(t("CPU"))))
            .child(div().w(px(MEM_COL_W_PX)).flex().justify_end().child(label(t("MEMORY"))));

        let list: AnyElement = if empty {
            let (icon_name, title, hint) = if !primed {
                ("crosshair", t("Scanning processes…").to_string(), t("Reading the process table").to_string())
            } else if q.is_empty() {
                ("crosshair", t("Nothing running").to_string(), t("Try a name, part of a command line or a PID").to_string())
            } else {
                ("search", tf("No process matches \u{201c}{query}\u{201d}", &[("query", &q)]), t("Try a name, part of a command line or a PID").to_string())
            };
            tonal_card(palette.surface_container_low, card_r, palette)
                .h(px(list_view_h))
                .flex()
                .flex_col()
                .child(empty_state(icon_name, title, hint, list_view_h, palette))
                .into_any_element()
        } else {
            let fade = palette.surface_container_low;
            let clipped = list_h >= LIST_MAX_H - CLIP_EPSILON_PX;
            tonal_card(palette.surface_container_low, card_r, palette)
                .h(px(list_card_h))
                .p(px(LIST_PAD_PX))
                .flex()
                .flex_col()
                .child(
                    div()
                        .relative()
                        .h(px(list_view_h))
                        .child(div().id("proc-list").size_full().overflow_y_scroll().flex().flex_col().gap(px(ROW_GAP)).children(rows))
                        // Soft fade where the list scrolls under the card edge.
                        .when(clipped, |el| {
                            el.child(div().absolute().left_0().right_0().bottom_0().h(px(LIST_FADE_PX)).bg(oklab_gradient(ANGLE_DOWN_DEG, fade.with_alpha(0.0), fade)))
                        }),
                )
                .into_any_element()
        };

        let p = &self.p;
        div()
            .relative()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .child(reveal(p, 0, head))
            .child(div().h(px(GAP)))
            .child(reveal(p, 1, strip))
            .child(div().h(px(GAP)))
            .child(reveal(p, 2, controls))
            .child(div().h(px(CONTROLS_GAP_PX)))
            .child(reveal(
                p,
                3,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(COLUMNS_GAP_PX))
                    .child(columns)
                    .child(list)
                    .when(more > 0, |el| {
                        el.child(
                            div()
                                .h(px(FOOTER_H - FOOTER_INSET_PX))
                                .row()
                                .items_center()
                                .justify_center()
                                .gap(px(FOOTER_GAP_PX))
                                .font_features(tabular_nums())
                                .text_size(px(text::LABEL))
                                .text_color(palette.on_surface_variant.hsla())
                                .child(icon("search", FOOTER_ICON_PX, palette.on_surface_variant))
                                .child(tf("+{count} more — refine the search", &[("count", &ltr_isolate(&more.to_string()))])),
                        )
                    }),
            ))
            .when_some(status, |el, (ok, msg, _)| el.child(toast(ok, msg, palette)))
            .into_any_element()
    }
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Process hunter"), tk("Find running processes by name or PID and end them"), None).opt_in(), |window, cx, panel_cx| {
        let hunter: Shared = Rc::new(RefCell::new(Hunter::default()));
        // Typing re-renders only this panel, not every window.
        let views = hunter.borrow().views.clone();
        let field = cx.new(|cx| TextField::new(String::new(), t("Name, command or PID…"), true, Rc::new(move |_, _, cx| views.notify(cx)), cx));
        let bar = fn_view(None, |palette, _, _| icon("crosshair", crate::style::bar_icon(BAR_ICON_PX), palette.on_surface).into_any_element(), window, cx);
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(INITIAL_H))));
        let view = View { p: panel_cx.clone(), h: hunter, field, size_cell: size_cell.clone() };
        let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
        PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view: panel, size: size_cell }), ..PluginInstance::empty() }
    });
    r.command(
        ID,
        CommandSpec::new("processes list", tk("Running processes matching a name, command or PID (CPU order)"), |a, _| {
            let mut s = Sampler::new();
            s.sample();
            // CPU needs two tables; the command is synchronous by contract.
            std::thread::sleep(BASELINE_GAP);
            let procs = s.sample();
            Ok(json!(processes::search(&procs, &a.rest(0), SortBy::Cpu).into_iter().take(CLI_LIST_MAX).collect::<Vec<_>>()))
        })
        .arg(ArgSpec::optional("query", ArgKind::String, tk("name, command line or PID")))
        .example("processes list firefox"),
    );
    r.command(
        ID,
        CommandSpec::new("processes kill", tk("End a process by PID (SIGTERM; --force sends SIGKILL)"), |a, _| {
            let pid: u32 = a.get(0).and_then(|s| s.parse().ok()).ok_or("expected a PID")?;
            let force = a.get(1) == Some("--force");
            processes::kill(pid, force)?;
            Ok(json!({ "pid": pid, "signal": if force { "KILL" } else { "TERM" } }))
        })
        .arg(ArgSpec::required("pid", ArgKind::Integer, tk("process ID")))
        .arg(ArgSpec::optional("force", ArgKind::String, tk("send SIGKILL instead of SIGTERM")).choices(&["--force"]))
        .example("processes kill 4242"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, name: &str, cpu: f32, rss: u64) -> Process {
        let mut s = Sampler::new();
        // Build from a real process so private fields are initialised, then
        // override the public ones.
        let mut p = s.sample().into_iter().next().expect("at least one process");
        p.pid = pid;
        p.name = name.into();
        p.cpu = cpu;
        p.rss = rss;
        p
    }

    #[test]
    fn groups_sum_and_order() {
        let ps = vec![proc(1, "b", 5.0, 10), proc(2, "a", 1.0, 300), proc(3, "b", 7.0, 20), proc(4, "c", 30.0, 5)];
        let g = group(&ps, SortBy::Cpu, false);
        assert_eq!(g.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["c", "b", "a"]);
        assert_eq!(g[1].members.len(), 2);
        assert!((g[1].cpu - 12.0).abs() < 1e-6);
        assert_eq!(g[1].rss, 30);
        assert_eq!(g[1].pids(&ps), vec![1, 3]);
        let by_mem = group(&ps, SortBy::Memory, false);
        assert_eq!(by_mem[0].name, "a");
        // A query keeps relevance order (first appearance).
        let ranked = group(&ps, SortBy::Cpu, true);
        assert_eq!(ranked.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["b", "a", "c"]);
    }

    #[test]
    fn process_groups_cannot_exceed_the_machine_and_keep_all_members() {
        let ps = vec![proc(1, "browser", 70.0, 10), proc(2, "browser", 80.0, 20)];
        let groups = group(&ps, SortBy::Cpu, false);
        assert_eq!(groups[0].cpu, CPU_SCALE_FLOOR);
        assert_eq!(groups[0].rss, 30);
        assert_eq!(groups[0].pids(&ps), vec![1, 2]);
        assert_eq!(hot_cpu_value(50, 4), 12.5);
        assert_eq!(hot_cpu_value(50, 16), 3.125);
        assert_eq!(hot_cpu_value(50, 0), 50.0);
    }

    #[test]
    fn list_is_derived_once_per_sample_and_query() {
        let mut h = Hunter::default();
        h.absorb(vec![proc(1, "qqbeta", 5.0, 10), proc(2, "qqalpha", 1.0, 300)], (1, 2));
        h.ensure_list("", true);
        let first = h.list.key.clone();
        h.ensure_list("", true);
        assert_eq!(h.list.key, first, "same inputs keep the cache");
        assert_eq!(h.list.groups.len(), 2);
        h.ensure_list("qqalpha", true);
        assert_eq!(h.list.results.len(), 1);
        h.absorb(vec![proc(1, "qqbeta", 5.0, 10)], (1, 2));
        h.ensure_list("qqalpha", true);
        assert!(h.list.results.is_empty(), "a new sample re-derives the list");
        assert!(h.list.max_cpu >= CPU_SCALE_FLOOR);
    }

    #[test]
    fn closing_frees_transient_state_but_keeps_the_last_sample() {
        let mut h = Hunter::default();
        h.absorb(vec![proc(1, "qqbeta", 5.0, 10)], (1, 2));
        h.ensure_list("", true);
        h.placeholder_h = 321.0;
        h.sort = SortBy::Memory;
        h.selected = Some(Key::Pid(1));
        h.hovered = Some(Key::Pid(1));
        h.expanded.insert("qqbeta".into());
        let (epoch, generation) = (h.epoch, h.generation);
        h.free();
        // Transient state is gone...
        assert!(h.selected.is_none() && h.hovered.is_none() && h.expanded.is_empty() && h.armed.is_empty() && h.status.is_none());
        // ...but the last sample stays for an instant reopen.
        assert_eq!(h.procs.len(), 1);
        assert_eq!(h.list.results.len(), 1);
        assert_eq!(h.list.key.as_ref().map(|k| k.generation), Some(generation));
        assert!(h.sampled.is_some(), "the retained sample keeps the panel primed");
        assert!(!h.in_flight, "a discarded in-flight sample must not wedge the next open");
        assert_ne!(h.epoch, epoch, "in-flight samples are discarded");
        assert_eq!((h.placeholder_h, h.sort), (321.0, SortBy::Memory));
    }

    #[test]
    fn ink_contrasts_with_fill() {
        assert!(ink_on(Color::oklch(0.8, 0.12, 30.0)).lightness() < 0.4);
        assert!(ink_on(Color::oklch(0.5, 0.15, 30.0)).lightness() > 0.9);
    }
}
