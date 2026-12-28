//! OpenCode Go: how much of your OpenCode Go (Zen) plan is left, and what
//! your local OpenCode sessions are doing right now. The bar chip reports
//! one limit at a glance (a five-hour, weekly or monthly percentage, amber
//! and then coral as it runs out) plus how many sessions are running; the
//! panel splits into Sessions and Quota tabs. Sessions keeps the poster
//! overview: a giant state word over a primary strip carrying the session
//! that matters (its ticking elapsed and wavy context meter), one pill per
//! other session, and a session detail with context buckets, token tiles and
//! estimated cost. Quota keeps the plan poster exactly: the tightest limit's
//! spend, reset and daily headroom over the three limit rows; clicking a
//! limit opens a scrollable usage report with the local session stats
//! (tokens, list-price value, cache savings and hit rate, token mix, daily
//! activity, top models and tools) and each window's pace and projected
//! run-out. Each range keeps its report across page and panel closes and
//! in a small disk cache, so reopening draws the cached report at once
//! while a stale one refreshes quietly.
//!
//! Data comes from the local OpenCode service over direct loopback HTTP
//! (discovered from its registration file or a live private `opencode serve`
//! process; the CLI wrapper is only the fallback transport; the service is
//! never started from here —
//! without a running service the saved-key route
//! `GET https://opencode.ai/zen/go/v1/usage`
//! ([`mandara_services::opencode_go`]) still fills the meters in, with no
//! sessions). One shared poller serves every surface, so ten chips on three
//! monitors still cost one poll cycle, and it only runs while one of them
//! is on screen. A poll is due every `refresh_seconds` on the remote route;
//! the local route answers in about a minute while sessions run (five
//! while none do, since the chip only watches for one to start), and
//! sooner while the panel is open, because a live session's state goes
//! stale in seconds; while any surface is on screen, one held event
//! stream from the local service (direct HTTP, no process spawns)
//! invalidates the snapshot as sessions act, so state lands in about a
//! second and polling only reconciles. When a meter is close to its
//! ceiling the remote cycle shortens, because a stale
//! number there would mislead, and a failing poll backs off instead of
//! hammering a service that may be throttling or down. Settings
//! (`[plugins.settings.opencode-go]`): `refresh_seconds`, `bar_limit`,
//! `alert_poll`. Commands: `opencode-go status`, `opencode-go refresh`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Read as _;
use std::process::{Command, Stdio};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, ClipboardItem, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Task, Window, canvas, div,
    prelude::FluentBuilder as _, px, size,
};
use mandara_core::{FrameClock, SpringConfig, SpringValue, ToGpui as _, oklab_gradient};
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::credentials::{Access, Key, Keyring, Provider, Store as _};
use mandara_services::opencode_go::{self as svc, Fetch, Kind, Window as Meter};
use mandara_services::opencode_local as svc_local;
use mandara_theme::{Color, MandaraPalette};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::bar_chip;
use super::model_view as fn_view;
use super::panel_fx::{self, ANGLE_DOWN_DEG, alpha, empty_state, grouped_rows, meter_flow, on_pastel, pill_button, readable, redraw_in, rim, shape_badge, BadgeFit, BADGE_APP, GROUP_PAD_PX, GROUP_ROW_RADIUS_PX};
use crate::bidi::{Bidi as _, dir_icon, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{icon_button, reveal, text, tokens};

pub const ID: &str = "opencode-go";

//
// Material 3 Expressive: tonal cards with generous radii, no dividers, one
// hero (the limit closest to its ceiling) and one strong tone (the header's
// glyph seat). Everything a person could want to change is a setting; what
// stays fixed is a named constant.

const PANEL_W: f32 = 500.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const BLOCK_GAP: f32 = tokens::SM;
/// The gap between the header, note and content blocks.
const GAP: f32 = tokens::MD;

/// The header row: badge, eyebrow over the supporting line, refresh action.
const HEADER_H: f32 = 44.0;
const HEADER_BADGE_PX: f32 = 28.0;
const HEADER_GAP_PX: f32 = tokens::MD;
const HEADER_TITLE_PX: f32 = 15.0;
const REFRESH_BTN_PX: f32 = 36.0;

/// The eyebrow row above the giant word (and its figure at the right),
/// and the sub-line under the giant word with its pastel ticks.
const EYEBROW_H: f32 = 16.0;
const GIANT_LEADING: f32 = 1.15;
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_MIN_PX: f32 = 24.0;
const GIANT_MAX_PX: f32 = 40.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H: f32 = 18.0;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;

/// The primary strip: Fetch's band, radius, padding and decorative shape,
/// with the wavy meter block inside it (caption row over the meter).
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_EYEBROW_H: f32 = 15.0;
const STRIP_EYEBROW_GAP_PX: f32 = 4.0;
const STRIP_BIG_PX: f32 = 40.0;
const STRIP_BIG_ROW_H: f32 = 48.0;
const STRIP_MAIN_H: f32 = STRIP_EYEBROW_H + STRIP_EYEBROW_GAP_PX + STRIP_BIG_ROW_H;
/// The side eyebrow's cap: a long side label truncates instead of pushing
/// the side column into the strip's main column.
const STRIP_SIDE_EYEBROW_MAX_W: f32 = 132.0;
const STRIP_SIDE_BADGE_PX: f32 = 30.0;
const STRIP_SIDE_BIG_PX: f32 = 30.0;
const STRIP_SIDE_BIG_H: f32 = 38.0;
const STRIP_SIDE_SUB_H: f32 = 13.0;
const STRIP_SIDE_GAP_PX: f32 = 2.0;
const STRIP_SIDE_H: f32 = STRIP_SIDE_BADGE_PX + STRIP_SIDE_GAP_PX + STRIP_SIDE_BIG_H + STRIP_SIDE_GAP_PX + STRIP_SIDE_SUB_H;
/// When the big figure and the pill together outgrow the strip's main
/// column (an hour-plus clock is seven glyphs), the pill drops to its own
/// line under the figure instead of truncating mid-number. The widths are
/// estimates at the set sizes: Unbounded digits and the pill's semibold
/// line, plus the side column's usual width.
const STRIP_BIG_CHAR_W: f32 = 0.78;
const STRIP_PILL_CHAR_W: f32 = 0.48;
const STRIP_SIDE_EST_W: f32 = 140.0;
const STRIP_PILL_ROW_H: f32 = 34.0;
const STRIP_PILL_ROW_GAP: f32 = tokens::SM;
const STRIP_MAIN_WRAPPED_H: f32 = STRIP_MAIN_H + STRIP_PILL_ROW_GAP + STRIP_PILL_ROW_H;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
const STRIP_HOVER_LIFT: f32 = 0.04;
/// The wave block inside the strip: its caption row, the gaps around it
/// and the meter itself (the traveling-wave design, as before).
const STRIP_WAVE_CAP_H: f32 = 13.0;
const STRIP_WAVE_GAP: f32 = 5.0;
const STRIP_WAVE_TOP_GAP: f32 = 10.0;
const STRIP_WAVE_H: f32 = 10.0;
/// Waiting and finished strips' pastels: the amber and the success
/// emerald at strip lightness, each with its dark ink at the same hue.
const STRIP_WAIT_L: f32 = 0.86;
const STRIP_WAIT_C: f32 = 0.09;
const STRIP_WAIT_INK_L: f32 = 0.3;
const STRIP_WAIT_INK_C: f32 = 0.05;
const STRIP_GOOD_L: f32 = 0.85;
const STRIP_GOOD_C: f32 = 0.07;
const STRIP_GOOD_INK_L: f32 = 0.27;
const STRIP_GOOD_INK_C: f32 = 0.05;
/// The failed strip's pastel: the urgent coral at strip lightness, and
/// the dark ink written on it (both at the coral's hue).
const STRIP_BAD_L: f32 = 0.8;
const STRIP_BAD_C: f32 = 0.09;
const STRIP_BAD_INK_L: f32 = 0.27;
const STRIP_BAD_INK_C: f32 = 0.05;

/// Separated pill buttons: sessions on the overview, then the plan limits.
/// The badge seats and the right-hand meta columns.
const SESS_PILL_H: f32 = 64.0;
/// Session rows visible before the overview's list scrolls: three fit, so
/// the common case reads without scrolling while the panel stays clear of
/// the dock at the screen's bottom edge.
const SESS_LIST_MAX_H: f32 = 216.0;
const LIST_FADE_PX: f32 = 22.0;
const PLAN_PILL_H: f32 = 54.0;
const PILL_GAP_PX: f32 = 8.0;
const PILL_BADGE_PX: f32 = 34.0;
const PLAN_BADGE_PX: f32 = 34.0;
const PLAN_WAVE_W: f32 = 128.0;
const PLAN_PCT_W: f32 = 58.0;
const PLAN_METER_H: f32 = 8.0;
const PILL_HOVER: (f32, f32) = (0.06, 0.05);
const LINE_GAP_PX: f32 = 2.0;
const PHASE_DOT_PX: f32 = 7.0;
const CHEVRON_PX: f32 = 15.0;

/// The footer: oversized Fetch pills (tonal Refresh) and the mono hint
/// on their baseline.
const FOOTER_BTN_H: f32 = 38.0;
const FOOTER_BTN_PAD: f32 = 16.0;
const FOOTER_BTN_GAP: f32 = 8.0;
const FOOTER_ICON_PX: f32 = 14.0;
const FOOTER_TEXT_PX: f32 = 13.0;
const FOOTER_HINT_PX: f32 = 11.0;
const FOOTER_HINT_LEADING: f32 = 1.45;

/// State and kind badges: one shape per state or kind, on every surface
/// (running a sunny cookie, waiting a flower, limits the Fetch kinds),
/// filled with the state's pastel at the desktop stats cards' lightness.
const BADGE_RUNNING: BadgeFit = (gpui_m3::ShapeName::Cookie6, 0.52, 0.0);
const BADGE_SUCCEEDED: BadgeFit = (gpui_m3::ShapeName::Cookie4, 0.52, 0.0);
const BADGE_FAILED: BadgeFit = (gpui_m3::ShapeName::Flower, 0.5, 0.0);
const BADGE_IDLE: BadgeFit = (gpui_m3::ShapeName::Square, 0.58, 0.0);
const PASTEL_L: f32 = 0.88;
const PASTEL_C: f32 = 0.07;

/// A failed poll's card: its height, seat and gap.
const NOTE_H: f32 = 44.0;
const NOTE_SEAT: f32 = 28.0;
const NOTE_GAP: f32 = tokens::SM;

const EMPTY_H: f32 = 150.0;
/// Bar chip: the glyph and its gap to the reading.
const CHIP_ICON_PX: f32 = 15.0;
const CHIP_GAP_PX: f32 = 5.0;
const CHIP_MUTED_ALPHA: f32 = 0.5;
/// Room a chip reading may take before it ellipsizes.
const CHIP_LABEL_W_PX: f32 = 64.0;
/// The running dot on the chip and its gap to the count.
const CHIP_DOT_PX: f32 = 7.0;
const SIZE_EPSILON_PX: f32 = 0.5;

/// The detail view's blocks: back row, identity, the strip, the context
/// buckets, the usage tiles with the cost tile and the action pair.
const DETAIL_GAP: f32 = tokens::MD;
const DETAIL_TOP_H: f32 = 36.0;
const DETAIL_BADGE_PX: f32 = 42.0;
const SESS_TITLE_PX: f32 = 20.0;
const SESS_TITLE_H: f32 = 25.0;
/// Characters of a detail title per line at [`SESS_TITLE_PX`] (the identity
/// column's width): the page height is estimated from it, one line high
/// at a time, and a title never shows more than three.
const DETAIL_TITLE_CHARS: usize = 34;
const DETAIL_TITLE_MAX_LINES: usize = 3;
/// The identity sub-line's height (one `BODY_S` line).
const IDENTITY_SUB_H: f32 = 17.0;
const DETAIL_TILE_H: f32 = 50.0;
const DETAIL_TILE_GAP: f32 = tokens::SM;
const DETAIL_COST_H: f32 = 56.0;
/// The cost amount's size.
const DETAIL_BIG_PX: f32 = 23.0;
const DETAIL_ACTION_H: f32 = 28.0;
const DETAIL_SLACK: f32 = tokens::XS;
const DETAIL_SEG_H: f32 = 8.0;
const DETAIL_LEGEND_H: f32 = 15.0;
/// The gap between a card's inner blocks (legend rows, tile rows).
const CARD_GAP: f32 = tokens::SM;
/// Tonal cards (the error note, empty states): radius and padding.
const CARD_RADIUS: f32 = tokens::XL;
const CARD_PAD: f32 = tokens::LG;
/// A tonal seat's corner radius and its glyph's share of the seat.
const SEAT_RADIUS: f32 = tokens::MD;
const SEAT_GLYPH_SHARE: f32 = 0.5;
/// The gap from a badge to its text column.
const ROW_GAP_X: f32 = tokens::MD;
/// The compaction tick on the context meter: a thin rule.
const TRIG_W: f32 = 2.0;
/// Segmented-bar gaps and legend dots.
const SEG_GAP: f32 = crate::kit::metrics::NUDGE;
const LEGEND_DOT: f32 = 7.0;
/// Five palette roles for the context and token-mix segment bars.
const SEG_COLORS: [fn(&MandaraPalette) -> Color; 5] = [
    |p| p.primary,
    |p| p.tertiary,
    |p| p.secondary,
    |p| p.warning_amber,
    |p| p.on_surface_variant,
];

/// The Sessions / Quota tab control under the header: a connected pill
/// track in the M3E button-group shape.
const TAB_H: f32 = 36.0;
const TAB_INSET_PX: f32 = 3.0;
const TAB_PAD_X_PX: f32 = 10.0;
const TAB_ICON_PX: f32 = 14.0;
const TAB_ICON_GAP_PX: f32 = 5.0;
const TAB_TEXT_PX: f32 = text::LABEL + 0.5;
/// The tab pane's M3E swap: a short spatial slide with an effects fade,
/// stopped once both springs rest (under a visible pixel).
const TAB_TRAVEL_PX: f32 = 24.0;
const TAB_REST: f32 = 0.002;
fn tab_slide_spring() -> SpringConfig {
    mandara_core::spring::spatial_default()
}
fn tab_fade_spring() -> SpringConfig {
    mandara_core::spring::effects_fast()
}

/// The quota usage page's scrollable body, top row and refresh action.
const QUOTA_DETAIL_MAX_H: f32 = 460.0;
const USAGE_MODEL_MAX: usize = 4;
const USAGE_TOOL_MAX: usize = 4;
const USAGE_MODEL_ROW_H: f32 = 50.0;
const USAGE_TOOL_ROW_H: f32 = 42.0;
const USAGE_MODEL_BADGE_PX: f32 = 30.0;
const USAGE_LIMIT_PILL_H: f32 = 66.0;
const USAGE_LIMIT_WAVE_W: f32 = 96.0;
const USAGE_LIMIT_PCT_W: f32 = 52.0;
const USAGE_ACTIVITY_H: f32 = 48.0;
const USAGE_ACTIVITY_PAD_PX: f32 = 4.0;
const USAGE_ACTIVITY_GAP_PX: f32 = 2.0;
const USAGE_ACTIVITY_MIN_PX: f32 = 2.0;
const USAGE_ACTIVITY_RADIUS_PX: f32 = 3.0;
const USAGE_BAR_RADIUS_PX: f32 = 8.0;
const USAGE_TOOL_ICON_PX: f32 = 12.0;
const USAGE_BADGE_FIT: BadgeFit = (gpui_m3::ShapeName::Cookie4, 0.52, 0.0);
/// How long a usage report is fresh. The local stats query is expensive, so
/// cached ranges stay instant and refresh quietly in the background after
/// five minutes or when Refresh is pressed.
const USAGE_FRESH: Duration = Duration::from_secs(5 * 60);
/// Pace thresholds from the reference Go usage model: a window that is
/// more than ten percentage points ahead or behind its elapsed time reads
/// as ahead/under, and a run-out is projected only once enough of the
/// window has passed and some of it is spent.
const PACE_AHEAD_PCT: f32 = 10.0;
const PACE_RUNOUT_MIN_USED: f32 = 20.0;
const PACE_RUNOUT_MIN_ELAPSED: f32 = 10.0;
const SECS_PER_HOUR: i64 = 3600;
const ROLLING_WINDOW_SECS: i64 = 5 * SECS_PER_HOUR;
const WEEK_WINDOW_SECS: i64 = 7 * SECS_PER_DAY;
const MS_PER_SEC: i64 = 1000;
const USAGE_DAY_SECS: i64 = SECS_PER_DAY;
const USAGE_WEEK_SECS: i64 = WEEK_WINDOW_SECS;
const USAGE_MONTH_SECS: i64 = 30 * USAGE_DAY_SECS;
const USAGE_QUARTER_SECS: i64 = 90 * USAGE_DAY_SECS;
/// Calendar months in one monthly billing window.
const BILLING_MONTHS: u32 = 1;

/// The height of `n` separated pills of height `pill_h`.
fn pills_h(n: usize, pill_h: f32) -> f32 {
    n as f32 * pill_h + n.saturating_sub(1) as f32 * PILL_GAP_PX
}

/// A grouped surface's height: its rows and the padding around them.
fn grouped_h(n: usize, pill_h: f32) -> f32 {
    pills_h(n, pill_h) + GROUP_PAD_PX * 2.0
}

/// The `refresh_seconds` setting's bounds and its default (30 minutes): the
/// meters move by a few requests' worth, and the route is rate limited, so
/// checking more often buys noise rather than information.
pub const MIN_REFRESH_SECS: i64 = 60;
pub const MAX_REFRESH_SECS: i64 = 86_400;
pub const DEFAULT_REFRESH_SECS: i64 = 1800;
/// The shortest cycle the alert poll uses: a limit about to bite is worth
/// this much, and never more.
const ALERT_EVERY: Duration = Duration::from_secs(300);
/// Opening the panel re-polls data older than this, so a reopened panel is
/// current without letting open/close fidgeting multiply requests.
const PANEL_FRESH: Duration = Duration::from_secs(60);
/// The poller stops after this long with nothing on screen.
const IDLE_GRACE: Duration = Duration::from_secs(5);
/// Countdowns and "checked … ago" are drawn to the minute; the open panel
/// asks for a frame this often, and the cached rows follow.
const PANEL_TICK: Duration = Duration::from_secs(30);
/// The local route's cycle: the meters are on this machine, so a minute is
/// cheap where the remote route's half hour is polite. While the panel is
/// open the sessions refresh a quarter of this often instead, because a
/// live session's state goes stale in seconds.
const LOCAL_EVERY: Duration = PANEL_FRESH;
/// How long a local CLI call may run before the worker gives up on it.
fn api_timeout() -> Duration {
    PANEL_FRESH / 6
}
/// The frame interval for live elapsed readouts while a session runs.
fn live_tick() -> Duration {
    PANEL_TICK / 30
}
/// Model list prices are refetched at most this often (the catalog changes
/// rarely, and the answer is a few hundred kilobytes).
const PRICE_EVERY_SECS: i64 = MAX_REFRESH_SECS;
/// Consecutive failed polls double the wait, up to this many doublings.
const BACKOFF_STEPS: u32 = 5;
/// …and up to this long: a service that is down must not be retried every
/// half hour for a day.
const MAX_BACKOFF: Duration = Duration::from_secs(6 * 3600);
/// A meter above this percentage turns amber (and coral at
/// [`svc::TIGHT_PERCENT`]): a fixed design threshold, like the colours it
/// switches between.
const WARN_PERCENT: f32 = 75.0;
const SECS_PER_DAY: i64 = 86_400;

/// The settings as read, so a change can be noticed for free.
#[derive(Clone, Copy, PartialEq)]
struct Settings {
    refresh: Duration,
    /// Poll sooner while a meter is close to its ceiling.
    alert_poll: bool,
    /// The meter the bar chip reports (`None`: the glyph alone).
    bar_limit: Option<Kind>,
}

fn settings(cfg: &mandara_config::ShellConfig) -> Settings {
    let secs = cfg.plugins.setting(ID, "refresh_seconds", DEFAULT_REFRESH_SECS).clamp(MIN_REFRESH_SECS, MAX_REFRESH_SECS);
    Settings {
        refresh: Duration::from_secs(secs as u64),
        alert_poll: cfg.plugins.setting(ID, "alert_poll", true),
        bar_limit: match cfg.plugins.setting_str(ID, "bar_limit").unwrap_or("5h") {
            "week" => Some(Kind::Weekly),
            "month" => Some(Kind::Monthly),
            "none" => None,
            _ => Some(Kind::Rolling),
        },
    }
}

impl Settings {
    /// The parts a poll's cadence depends on: switching the limit the bar
    /// shows must not cost a request, so it is not in here.
    fn cycle(self) -> (Duration, bool) {
        (self.refresh, self.alert_poll)
    }
}

fn live_settings(cx: &App) -> Settings {
    settings(&crate::state::config(cx).read(cx).snapshot())
}

/// The keyring entry: the endpoint itself scopes the key, so pointing the
/// plugin elsewhere could never reuse it.
fn key() -> Key {
    Key { provider: Provider::OpencodeGo, server: svc::API.to_string() }
}

/// The entry Studio's plugin page saves the key into.
pub fn credential_key() -> Key {
    key()
}

/// What the chip shows for `kind`, before the model has answered.
fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Rolling => t("5h"),
        Kind::Weekly => t("Week"),
        Kind::Monthly => t("Month"),
    }
}

/// A limit's full name in the panel.
fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Rolling => t("5-hour window"),
        Kind::Weekly => t("Weekly window"),
        Kind::Monthly => t("Monthly window"),
    }
}

/// One limit's labels, formatted once per tick rather than per frame.
struct Row {
    label: SharedString,
    used: SharedString,
    reset: SharedString,
    headroom: SharedString,
}

/// Cumulative token counts for one session, as the local service reports
/// them. Reasoning tokens are billed at the output rate.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Tokens {
    input: i64,
    output: i64,
    reasoning: i64,
    cache_read: i64,
    cache_write: i64,
}

impl Tokens {
    fn add(&mut self, other: &Self) {
        self.input += other.input;
        self.output += other.output;
        self.reasoning += other.reasoning;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
    }

    fn processed(&self) -> i64 {
        self.input + self.output + self.reasoning + self.cache_read + self.cache_write
    }

    /// Share of input that hit the prompt cache, 0–100.
    fn cache_hit(&self) -> f32 {
        let denom = self.input + self.cache_read + self.cache_write;
        if denom > 0 { self.cache_read as f32 / denom as f32 * 100.0 } else { 0.0 }
    }
}

/// The two panel tabs; Quota stays the default so the meters poster is
/// still what opening the plugin shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Sessions,
    Quota,
}

impl Tab {
    fn index(self) -> u8 {
        match self {
            Self::Sessions => 0,
            Self::Quota => 1,
        }
    }
}

/// The ranges the usage report can cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum UsageRange {
    Day,
    Week,
    Month,
    Quarter,
}

const USAGE_RANGE_COUNT: usize = 4;

impl UsageRange {
    const ALL: [Self; USAGE_RANGE_COUNT] = [Self::Day, Self::Week, Self::Month, Self::Quarter];

    fn index(self) -> usize {
        match self {
            Self::Day => 0,
            Self::Week => 1,
            Self::Month => 2,
            Self::Quarter => 3,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Quarter => "quarter",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Day => t("24h"),
            Self::Week => t("7d"),
            Self::Month => t("30d"),
            Self::Quarter => t("90d"),
        }
    }

    fn span_secs(self) -> i64 {
        match self {
            Self::Day => USAGE_DAY_SECS,
            Self::Week => USAGE_WEEK_SECS,
            Self::Month => USAGE_MONTH_SECS,
            Self::Quarter => USAGE_QUARTER_SECS,
        }
    }
}

/// One model row in the local usage report, aggregated across variants.
#[derive(Clone, Serialize, Deserialize)]
struct UsageModel {
    provider_id: String,
    model_id: String,
    steps: i64,
    tokens: Tokens,
}

/// One tool row in the local usage report.
#[derive(Clone, Serialize, Deserialize)]
struct UsageTool {
    name: String,
    calls: i64,
    succeeded: i64,
}

/// One day of local OpenCode activity.
#[derive(Clone, Serialize, Deserialize)]
struct UsageDay {
    steps: i64,
}

/// The local usage report for one range, as `/api/experimental/session/stats`
/// answered.
#[derive(Clone, Serialize, Deserialize)]
struct UsageReport {
    range: UsageRange,
    tokens: Tokens,
    sessions: i64,
    steps: i64,
    models: Vec<UsageModel>,
    tool_calls: i64,
    tools: Vec<UsageTool>,
    activity: Vec<UsageDay>,
}

/// One range's cached usage report and fetch state. The report stays on
/// screen while a stale fetch runs in the background, and survives closing
/// the panel.
#[derive(Default)]
struct UsageSlot {
    report: Option<UsageReport>,
    at: Option<Instant>,
    loading: bool,
    error: Option<String>,
}

impl UsageSlot {
    fn finish_ok(&mut self, report: UsageReport, now: Instant) {
        self.loading = false;
        self.report = Some(report);
        self.at = Some(now);
        self.error = None;
    }

    fn finish_err(&mut self, error: String, now: Instant) {
        self.loading = false;
        self.error = Some(error);
        self.at = Some(now);
    }
}

const USAGE_CACHE_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct UsageCacheFile {
    v: u32,
    saved_at: i64,
    report: UsageReport,
}

/// One worker pass for the usage report, with fresh catalog prices when the
/// cache was stale.
struct UsageFetch {
    report: UsageReport,
    prices: Option<PriceMap>,
}

/// A window's standing against its elapsed time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pace {
    Idle,
    Under,
    Even,
    Ahead,
    Limited,
}

impl Pace {
    fn label(self) -> &'static str {
        match self {
            Self::Idle => t("Idle"),
            Self::Under => t("Behind pace"),
            Self::Even => t("On pace"),
            Self::Ahead => t("Ahead of pace"),
            Self::Limited => t("At the limit"),
        }
    }
}

struct WindowPace {
    pace: Pace,
    runs_out_in: Option<i64>,
}

/// One price tier for a model: USD per million tokens. `size` is the
/// context length above which the tier applies (0 for the base tier).
#[derive(Clone, Copy)]
struct PriceTier {
    size: i64,
    input: f64,
    output: f64,
    cache_read: f64,
    cache_write: f64,
}

/// List prices by (provider, model), from `/api/model`.
type PriceMap = HashMap<(String, String), Vec<PriceTier>>;

/// Where a session stands right now, as far as polling can tell: actively
/// executing, blocked on a permission, or finished/idle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessState {
    Running,
    Waiting,
    Idle,
}

/// A pending permission ask for a session.
#[derive(Clone)]
struct Permission {
    id: String,
    action: String,
    resource: String,
}

/// One session's context-window usage, from `context/usage`.
#[derive(Clone)]
struct SessionCtx {
    measured: i64,
    limit: i64,
    trigger: i64,
    compactions: i64,
    /// (bucket id, tokens), largest first as reported.
    buckets: Vec<(String, i64)>,
    steps: usize,
}

impl SessionCtx {
    /// How much of the window is measured, as a fraction.
    fn frac(&self) -> f32 {
        if self.limit > 0 {
            (self.measured as f32 / self.limit as f32).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// One session as the panel shows it.
#[derive(Clone)]
struct SessionCard {
    id: String,
    title: String,
    /// Project directory's last component, for the eyebrow line.
    project: String,
    agent: String,
    model_id: String,
    provider_id: String,
    state: SessState,
    /// `succeeded` / `failed` / `interrupted` once finished.
    outcome: Option<String>,
    tokens: Tokens,
    /// What the service recorded as billed, in USD (0 on a flat plan).
    billed: f64,
    created_ms: i64,
    updated_ms: i64,
    busy_ms: i64,
    permission: Option<Permission>,
    ctx: Option<SessionCtx>,
    /// Estimated cost at list prices, filled in when a poll lands.
    estimate: Option<f64>,
    /// The catalog prices this model at zero everywhere: an estimate of
    /// $0.00 is then a free model, not a missing price.
    free_model: bool,
}

/// Everything one poll cycle learned, from either route.
struct Snapshot {
    meters: Vec<Meter>,
    sessions: Vec<SessionCard>,
    /// Fresh list prices, when this cycle fetched them.
    prices: Option<PriceMap>,
    /// True when the local service answered; false on the remote route.
    local: bool,
}

impl Snapshot {
    fn meters_only(meters: Vec<Meter>) -> Self {
        Self { meters, sessions: Vec::new(), prices: None, local: false }
    }
}

/// What one worker pass found.
enum Outcome {
    Snapshot(Snapshot),
    /// No key is saved yet (and no local service answered).
    KeyMissing,
    /// The key, the network or the service failed; the sentence says which.
    Unavailable(String),
    /// Upstream asked us to wait this many seconds.
    Throttled(u64),
}

struct Model {
    meters: Vec<Meter>,
    /// Live local sessions, busiest first; empty on the remote route.
    sessions: Vec<SessionCard>,
    /// List prices by (provider, model), refetched at most daily.
    prices: PriceMap,
    prices_at: Option<Instant>,
    /// Whether the last good answer came from the local service.
    source_local: bool,
    /// The selected overview tab, its slide direction and transition.
    tab: Tab,
    tab_dir: f32,
    tab_slide: SpringValue<f32>,
    tab_fade: SpringValue<f32>,
    tab_clock: FrameClock,
    /// The session whose detail replaces the overview, while open.
    open_session: Option<String>,
    /// The quota usage report page replaces the overview, while open.
    open_quota: bool,
    usage_range: UsageRange,
    /// Per-range reports, kept across panel close and range switches; also
    /// restored from the small disk cache at startup.
    usage: [UsageSlot; USAGE_RANGE_COUNT],
    /// A session action (interrupt / permission reply) is in flight.
    action_busy: bool,
    /// When the overview/detail swap last happened, for its transition.
    nav_at: Option<Instant>,
    /// True when the swap opened a detail, false when it went back.
    nav_to_detail: bool,
    /// The live event subscription: its stop flag while streaming.
    sse_stop: Option<Arc<AtomicBool>>,
    /// Whether the event stream is currently held.
    sse_on: bool,
    /// Earliest moment a dropped event stream may be restarted.
    sse_retry_at: Option<Instant>,
    rows: Vec<Row>,
    rows_at: Option<Instant>,
    checked_at: Option<Instant>,
    /// Nothing is polled until a key is saved, and the panel says so.
    needs_key: bool,
    /// Why the last poll failed; the meters stay as last seen.
    error: Option<String>,
    /// Consecutive failures, for the backoff.
    failures: u32,
    limited_until: Option<Instant>,
    polling: bool,
    waiters: Vec<async_channel::Sender<Result<String, String>>>,
    /// The settings the current cycle runs on.
    settings: Option<Settings>,
    poller: Option<Task<()>>,
    seen: Option<Instant>,
    close_watch: Rc<Cell<bool>>,
    opened: bool,
    /// The panel height last rendered, so a reopen morphs straight to size.
    panel_h: Option<f32>,
    views: panel_fx::ViewSet,
}

impl Model {
    fn new() -> Self {
        let mut model = Self {
            meters: Vec::new(),
            sessions: Vec::new(),
            prices: HashMap::new(),
            prices_at: None,
            source_local: false,
            tab: Tab::Quota,
            tab_dir: 1.0,
            tab_slide: SpringValue::new(1.0, tab_slide_spring()).with_rest_epsilon(TAB_REST),
            tab_fade: SpringValue::new(1.0, tab_fade_spring()).with_rest_epsilon(TAB_REST),
            tab_clock: FrameClock::new(),
            open_session: None,
            open_quota: false,
            usage_range: UsageRange::Month,
            usage: std::array::from_fn(|_| UsageSlot::default()),
            action_busy: false,
            nav_at: None,
            nav_to_detail: false,
            sse_stop: None,
            sse_on: false,
            sse_retry_at: None,
            rows: Vec::new(),
            rows_at: None,
            checked_at: None,
            needs_key: false,
            error: None,
            failures: 0,
            limited_until: None,
            polling: false,
            waiters: Vec::new(),
            settings: None,
            poller: None,
            seen: None,
            close_watch: Rc::default(),
            opened: false,
            panel_h: None,
            views: panel_fx::ViewSet::default(),
        };
        // Restore the last snapshot so the panel draws data at once; the
        // first poll replaces it, and the subtitle keeps its true age.
        if let Some((meters, sessions, local, checked_at)) = load_cache() {
            model.meters = meters;
            model.sessions = sessions;
            model.source_local = local;
            let age = (svc::now_unix() - checked_at).max(0);
            model.checked_at = Instant::now().checked_sub(Duration::from_secs(age as u64));
        }
        for range in UsageRange::ALL {
            if let Some((report, age)) = load_usage_cache(range) {
                model.usage[range.index()] = UsageSlot {
                    report: Some(report),
                    at: Instant::now().checked_sub(Duration::from_secs(age)),
                    loading: false,
                    error: None,
                };
            }
        }
        model
    }

    /// Any limit is spent or about to be.
    fn tight(&self) -> bool {
        self.meters.iter().any(Meter::tight)
    }

    /// How long the last answer asked us to wait, if it did.
    fn limited(&self) -> Option<Duration> {
        self.limited_until.and_then(|until| until.checked_duration_since(Instant::now()))
    }

    /// The cycle the settings ask for: the interval, shortened while a
    /// limit is close, because that is when being current matters.
    fn cadence(&self, s: Settings) -> Duration {
        if s.alert_poll && self.tight() { s.refresh.min(ALERT_EVERY) } else { s.refresh }
    }

    /// The wait before the next poll: the cycle, doubled for each
    /// consecutive failure, never shorter than upstream asked.
    fn next_wait(&self, s: Settings) -> Duration {
        let mut wait = self.cadence(s);
        if self.failures > 0 {
            wait = wait.saturating_mul(1 << self.failures.min(BACKOFF_STEPS)).min(MAX_BACKOFF);
        }
        if let Some(limited) = self.limited() {
            wait = wait.max(limited);
        }
        wait
    }

    /// Whether a poll is due, or a setting the cycle follows changed. The
    /// local route answers on its own shorter cycle; the remote route
    /// keeps the settings' interval and backoff.
    fn due(&self, s: Settings) -> bool {
        if self.settings.map(Settings::cycle) != Some(s.cycle()) {
            return true;
        }
        if self.source_local && self.error.is_none() {
            // Sessions actually running earn the minute cadence; with
            // none, the chip only watches for one to start, which the
            // panel-open path covers in seconds anyway.
            let every = if self.running() + self.waiting() > 0 { LOCAL_EVERY } else { PANEL_FRESH * 5 };
            return self.checked_at.is_none_or(|at| at.elapsed() >= every);
        }
        self.checked_at.is_none_or(|at| at.elapsed() >= self.next_wait(s))
    }

    /// Whether list prices should be fetched with the next poll.
    fn prices_stale(&self) -> bool {
        self.prices_at.is_none_or(|at| at.elapsed() >= Duration::from_secs(PRICE_EVERY_SECS as u64))
    }

    /// How many sessions are executing right now.
    fn running(&self) -> usize {
        self.sessions.iter().filter(|s| s.state == SessState::Running).count()
    }

    /// How many sessions wait on a permission.
    fn waiting(&self) -> usize {
        self.sessions.iter().filter(|s| s.state == SessState::Waiting).count()
    }

    /// The session whose detail is open, if it is still listed.
    fn open(&self) -> Option<&SessionCard> {
        let id = self.open_session.as_ref()?;
        self.sessions.iter().find(|s| &s.id == id)
    }

    /// Folds one poll in. A failure keeps the last numbers on screen: they
    /// are still the last thing upstream said, and the note dates them.
    fn absorb(&mut self, outcome: Outcome, s: Settings) {
        self.settings = Some(s);
        self.polling = false;
        self.checked_at = Some(Instant::now());
        self.rows_at = None;
        match outcome {
            Outcome::Snapshot(snapshot) => {
                // A local answer that carried no meters (the limits route
                // hiccuped) must not blank meters an earlier poll earned.
                if !snapshot.meters.is_empty() || !snapshot.local {
                    self.meters = snapshot.meters;
                }
                self.sessions = snapshot.sessions;
                if let Some(prices) = snapshot.prices {
                    self.prices = prices;
                    self.prices_at = Some(Instant::now());
                }
                self.source_local = snapshot.local;
                // Estimates are computed here, where the price cache lives.
                for card in &mut self.sessions {
                    let measured = card.ctx.as_ref().map_or(card.tokens.input, |c| c.measured);
                    let tiers = self.prices.get(&(card.provider_id.clone(), card.model_id.clone()));
                    card.free_model = tiers.is_some_and(|ts| {
                        !ts.is_empty()
                            && ts.iter().all(|t| t.input == 0.0 && t.output == 0.0 && t.cache_read == 0.0 && t.cache_write == 0.0)
                    });
                    card.estimate = estimate_cost(&card.tokens, tiers, measured);
                }
                self.needs_key = false;
                self.error = None;
                self.failures = 0;
                self.limited_until = None;
            }
            Outcome::KeyMissing => {
                self.meters.clear();
                self.sessions.clear();
                self.source_local = false;
                self.rows.clear();
                self.needs_key = true;
                self.error = None;
                self.failures = 0;
                self.limited_until = None;
            }
            Outcome::Unavailable(error) => {
                self.needs_key = false;
                self.error = Some(error);
                self.failures = self.failures.saturating_add(1);
            }
            Outcome::Throttled(secs) => {
                self.needs_key = false;
                self.limited_until = Some(Instant::now() + Duration::from_secs(secs));
                self.error = Some(tf("opencode.ai asked to wait {span} before checking again", &[("span", &panel_fx::duration_short(secs as i64))]));
                self.failures = self.failures.saturating_add(1);
            }
        }
    }

    /// The limits' labels, re-formatted when a tick or a poll made them
    /// stale (never per frame).
    fn rows(&mut self, now: i64) -> &[Row] {
        let stale = self.rows_at.is_none_or(|at| at.elapsed() >= PANEL_TICK) || self.rows.len() != self.meters.len();
        if stale {
            self.rows = self.meters.iter().map(|meter| row_of(meter, now)).collect();
            self.rows_at = Some(Instant::now());
        }
        &self.rows
    }

    /// The meter the chip reports.
    fn limit(&self, kind: Kind) -> Option<&Meter> {
        self.meters.iter().find(|m| m.kind == kind)
    }

    fn status_json(&self) -> serde_json::Value {
        json!({
            "needs_key": self.needs_key,
            "source": if self.source_local { "local" } else { "remote" },
            "error": self.error,
            "checked_secs_ago": self.checked_at.map(|at| at.elapsed().as_secs()),
            "next_check_in_s": self.settings.map_or(0, |s| {
                self.next_wait(s).saturating_sub(self.checked_at.map_or(Duration::ZERO, |at| at.elapsed())).as_secs()
            }),
            "meters": self.meters,
            "sessions": sessions_status_json(&self.sessions),
        })
    }
}

/// One limit's labels: how much is spent, when it starts over, and — for
/// the windows that last days — the headroom that leaves per day.
fn row_of(meter: &Meter, now: i64) -> Row {
    let reset = match meter.resets_in(now) {
        Some(secs) if secs > 0 => tf("Resets in {span}", &[("span", &panel_fx::duration_short(secs))]),
        Some(_) => t("Resets now").to_string(),
        None => String::new(),
    };
    let headroom = match (meter.kind, meter.resets_in(now)) {
        (Kind::Weekly | Kind::Monthly, Some(secs)) if secs > 0 => {
            let days = ((secs + SECS_PER_DAY - 1) / SECS_PER_DAY).max(1) as f32;
            tf("{percent}% a day", &[("percent", &format!("{:.0}", meter.remaining() / days))])
        }
        _ => String::new(),
    };
    Row {
        label: kind_name(meter.kind).into(),
        used: panel_fx::percent_text(meter.fraction()),
        reset: reset.into(),
        headroom: headroom.into(),
    }
}

fn now_unix() -> i64 {
    svc::now_unix()
}

type Shared = Rc<RefCell<Model>>;

thread_local! {
    static MODEL: RefCell<Weak<RefCell<Model>>> = const { RefCell::new(Weak::new()) };
}

fn model() -> Shared {
    if let Some(m) = MODEL.with(|w| w.borrow().upgrade()) {
        return m;
    }
    let m = Rc::new(RefCell::new(Model::new()));
    MODEL.with(|w| *w.borrow_mut() = Rc::downgrade(&m));
    m
}

/// One worker pass on the remote route: the key from the desktop keyring,
/// then one request. Meters only — sessions exist only locally.
fn remote_poll_once(key: &Key) -> Outcome {
    match Keyring.read(key, Access::Quiet) {
        Ok(Some(secret)) => match svc::fetch(&secret) {
            Fetch::Meters(meters) => Outcome::Snapshot(Snapshot::meters_only(meters)),
            Fetch::Unauthorized(reason) => Outcome::Unavailable(reason),
            Fetch::NoSubscription => Outcome::Unavailable(t("This key's workspace has no OpenCode Go plan").to_string()),
            Fetch::RateLimited(secs) => Outcome::Throttled(secs),
            Fetch::Failed(error) => Outcome::Unavailable(error),
        },
        Ok(None) => Outcome::KeyMissing,
        // A locked keyring is not a missing key: the key is there, the
        // plugin just cannot read it yet.
        Err(error) => Outcome::Unavailable(error),
    }
}

/// One worker pass: the local service when it is already running (never
/// started from here), else the remote route. A successful answer is
/// written to the small on-disk cache (on this worker thread), so the
/// next start draws the last known meters and sessions at once instead
/// of flashing the loading state while the first poll runs.
fn poll_once_full(key: &Key, fetch_prices: bool) -> Outcome {
    if let Some(snapshot) = poll_local_http(fetch_prices) {
        write_cache(&snapshot);
        return Outcome::Snapshot(snapshot);
    }
    if let Some(snapshot) = poll_local(fetch_prices) {
        write_cache(&snapshot);
        return Outcome::Snapshot(snapshot);
    }
    let outcome = remote_poll_once(key);
    if let Outcome::Snapshot(snapshot) = &outcome {
        write_cache(snapshot);
    }
    outcome
}

/// The snapshot cache file: a few kilobytes of JSON under the app cache.
fn cache_path() -> std::path::PathBuf {
    mandara_config::paths::cache_dir().join("opencode-go-cache.json")
}

fn meters_json(meters: &[Meter]) -> serde_json::Value {
    json!(meters.iter().map(|m| json!({
        "kind": m.kind.id(),
        "percent": m.percent,
        "exhausted": m.exhausted,
        "resets_at": m.resets_at,
    })).collect::<Vec<_>>())
}

/// The sessions as cache JSON (estimates included, as last computed).
fn sessions_json(sessions: &[SessionCard]) -> serde_json::Value {
    json!(sessions.iter().map(|c| json!({
        "id": c.id, "title": c.title, "project": c.project, "agent": c.agent,
        "model_id": c.model_id, "provider_id": c.provider_id,
        "state": match c.state { SessState::Running => "running", SessState::Waiting => "waiting", SessState::Idle => "idle" },
        "outcome": c.outcome,
        "input": c.tokens.input, "output": c.tokens.output, "reasoning": c.tokens.reasoning,
        "cache_read": c.tokens.cache_read, "cache_write": c.tokens.cache_write,
        "billed": c.billed, "created_ms": c.created_ms, "updated_ms": c.updated_ms, "busy_ms": c.busy_ms,
        "estimate": c.estimate, "free": c.free_model,
        "permission": c.permission.as_ref().map(|p| json!({ "id": p.id, "action": p.action, "resource": p.resource })),
        "ctx": c.ctx.as_ref().map(|x| json!({
            "measured": x.measured, "limit": x.limit, "trigger": x.trigger, "compactions": x.compactions,
            "steps": x.steps, "buckets": x.buckets,
        })),
    })).collect::<Vec<_>>())
}

/// Writes one snapshot to the cache (worker thread only), atomically by
/// rename. A remote answer carries no sessions, so it refreshes the
/// meters and keeps the cached sessions beside them.
fn write_cache(snapshot: &Snapshot) {
    let path = cache_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let kept_sessions = if snapshot.local {
        sessions_json(&snapshot.sessions)
    } else {
        load_cache_value().and_then(|v| v.get("sessions").cloned()).unwrap_or_else(|| json!([]))
    };
    let value = json!({
        "v": 1,
        "checked_at": svc::now_unix(),
        "local": snapshot.local,
        "meters": meters_json(&snapshot.meters),
        "sessions": kept_sessions,
    });
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, value.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

/// The cache file as JSON, when it parses.
fn load_cache_value() -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(cache_path()).ok()?).ok()
}

fn usage_cache_path(range: UsageRange) -> std::path::PathBuf {
    mandara_config::paths::cache_dir().join(format!("opencode-go-usage-{}.json", range.id()))
}

fn load_usage_cache(range: UsageRange) -> Option<(UsageReport, u64)> {
    let text = std::fs::read_to_string(usage_cache_path(range)).ok()?;
    let file: UsageCacheFile = serde_json::from_str(&text).ok()?;
    (file.v == USAGE_CACHE_VERSION && file.report.range == range).then(|| {
        let age = (svc::now_unix() - file.saved_at).max(0) as u64;
        (file.report, age)
    })
}

/// Writes one range's usage report on its own thread, atomically by rename.
fn write_usage_cache(range: UsageRange, report: &UsageReport, at: Instant) {
    let elapsed = i64::try_from(at.elapsed().as_secs()).unwrap_or(i64::MAX);
    let saved_at = svc::now_unix().saturating_sub(elapsed);
    let Some(text) = serde_json::to_string(&UsageCacheFile { v: USAGE_CACHE_VERSION, saved_at, report: report.clone() }).ok() else { return };
    let _ = std::thread::Builder::new().name("mandara-opencode-usage-cache".into()).spawn(move || {
        let path = usage_cache_path(range);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    });
}

/// The cached snapshot, restored at startup: meters, sessions, whether
/// they came from the local service, and when they were checked (unix
/// seconds). Anything malformed reads as no cache.
fn load_cache() -> Option<(Vec<Meter>, Vec<SessionCard>, bool, i64)> {
    let value = load_cache_value()?;
    if value.get("v").and_then(|v| v.as_i64()) != Some(1) {
        return None;
    }
    let meters: Vec<Meter> = value
        .get("meters")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|m| {
                    let kind = match m.get("kind")?.as_str()? {
                        "week" => Kind::Weekly,
                        "month" => Kind::Monthly,
                        _ => Kind::Rolling,
                    };
                    Some(Meter {
                        kind,
                        percent: num_f64(m.get("percent")) as f32,
                        exhausted: m.get("exhausted").and_then(|v| v.as_bool()).unwrap_or(false),
                        resets_at: m.get("resets_at").and_then(|v| v.as_i64()),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let sessions: Vec<SessionCard> = value
        .get("sessions")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(parse_cached_session).collect())
        .unwrap_or_default();
    if meters.is_empty() && sessions.is_empty() {
        return None;
    }
    Some((meters, sessions, value.get("local").and_then(|v| v.as_bool()).unwrap_or(false), num_i64(value.get("checked_at"))))
}

/// One cached session object back to a card.
fn parse_cached_session(value: &serde_json::Value) -> Option<SessionCard> {
    let ctx = value.get("ctx").filter(|c| !c.is_null()).map(|c| SessionCtx {
        measured: num_i64(c.get("measured")),
        limit: num_i64(c.get("limit")),
        trigger: num_i64(c.get("trigger")),
        compactions: num_i64(c.get("compactions")),
        steps: num_i64(c.get("steps")).max(0) as usize,
        buckets: c
            .get("buckets")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|b| Some((b.get(0)?.as_str()?.to_string(), num_i64(b.get(1))))).collect())
            .unwrap_or_default(),
    });
    Some(SessionCard {
        id: value.get("id")?.as_str()?.to_string(),
        title: value.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        project: value.get("project").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        agent: value.get("agent").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        model_id: value.get("model_id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        provider_id: value.get("provider_id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        state: match value.get("state").and_then(|v| v.as_str()) {
            Some("running") => SessState::Running,
            Some("waiting") => SessState::Waiting,
            _ => SessState::Idle,
        },
        outcome: value.get("outcome").and_then(|v| v.as_str()).map(str::to_string),
        tokens: Tokens {
            input: num_i64(value.get("input")),
            output: num_i64(value.get("output")),
            reasoning: num_i64(value.get("reasoning")),
            cache_read: num_i64(value.get("cache_read")),
            cache_write: num_i64(value.get("cache_write")),
        },
        billed: num_f64(value.get("billed")),
        created_ms: num_i64(value.get("created_ms")),
        updated_ms: num_i64(value.get("updated_ms")),
        busy_ms: num_i64(value.get("busy_ms")),
        permission: value.get("permission").filter(|p| !p.is_null()).map(|p| Permission {
            id: p.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            action: p.get("action").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            resource: p.get("resource").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        }),
        ctx,
        estimate: value.get("estimate").and_then(|v| v.as_f64()),
        free_model: value.get("free").and_then(|v| v.as_bool()).unwrap_or(false),
    })
}

/// The local CLI the worker talks to. Discovery and auth are the CLI's
/// job (`opencode api` finds the shared background service itself).
const OPENCODE_BIN: &str = "opencode";
/// Tokens per pricing unit: list prices are USD per million tokens.
const TOKENS_PER_MILLION: f64 = 1_000_000.0;
/// Sessions the overview shows at most (the hero plus the grouped rows).
const MAX_SHOWN_SESSIONS: usize = 4;

/// Runs the CLI with a timeout, returning its stdout on success. The
/// output is drained on a side thread so a large answer (the model
/// catalog) cannot deadlock against a full pipe while we wait.
fn run_opencode(args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = Command::new(OPENCODE_BIN).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return None;
                }
                std::thread::sleep(PANEL_TICK / 1500);
            }
            Err(_) => return None,
        }
    };
    let buf = reader.join().ok()?;
    status.success().then(|| String::from_utf8(buf).ok())?
}

/// One `opencode api get`, parsed as JSON.
fn api_get(path: &str) -> Option<serde_json::Value> {
    serde_json::from_str(&run_opencode(&["api", "get", path], api_timeout())?).ok()
}

/// Whether the shared background service is already running, from its
/// registration file (see [`svc_local::discover`]). Reading it costs no
/// CLI spawn (each one is ~200 ms of binary startup), and the plugin
/// never starts the service itself — a widget must not boot a daemon to
/// count sessions.
fn local_running() -> bool {
    svc_local::discover().is_some()
}

/// One local poll over either transport: plan meters, live sessions
/// with their context usage, and — when the cache is stale — the full
/// model price catalog. `get` is direct HTTP when the service answers
/// there, else the CLI wrapper; both speak the same JSON.
fn build_snapshot(fetch_prices: bool, mut get: impl FnMut(&str) -> Option<serde_json::Value>) -> Option<Snapshot> {
    let meters = get("/api/experimental/usage/limits").map(|v| parse_limits_meters(&v)).unwrap_or_default();
    let active: std::collections::HashSet<String> = get("/api/session/active")
        .and_then(|v| v.get("data").and_then(|d| d.as_object()).map(|o| o.keys().cloned().collect()))?;
    let list = get("/api/session?limit=8")?;
    let mut cards: Vec<SessionCard> = list.get("data").and_then(|d| d.as_array()).map(|a| a.iter().filter_map(parse_session_value).collect()).unwrap_or_default();
    // An active session older than the newest page still gets its card.
    for id in &active {
        if !cards.iter().any(|c| &c.id == id)
            && let Some(one) = get(&format!("/api/session/{id}")).and_then(|v| v.get("data").cloned()).and_then(|d| parse_session_value(&d))
        {
            cards.push(one);
        }
    }
    let permissions = get("/api/permission/request").map(|v| parse_permissions(&v)).unwrap_or_default();
    for card in &mut cards {
        if active.contains(&card.id) {
            card.state = SessState::Running;
        }
        if let Some(perm) = permissions.get(&card.id) {
            card.state = SessState::Waiting;
            card.permission = Some(perm.clone());
        }
    }
    // Busiest first: running, then waiting, then the most recently touched.
    cards.sort_by(|a, b| {
        let rank = |s: SessState| match s {
            SessState::Running => 0,
            SessState::Waiting => 1,
            SessState::Idle => 2,
        };
        rank(a.state).cmp(&rank(b.state)).then_with(|| b.updated_ms.cmp(&a.updated_ms))
    });
    cards.truncate(MAX_SHOWN_SESSIONS);
    // Context usage is the expensive answer (every step rides along), so
    // idle sessions past the first skip it: their rows read fine without,
    // and the newest idle keeps its detail's context block.
    let mut idle_ctx_taken = false;
    for card in &mut cards {
        let wanted = card.state != SessState::Idle || !idle_ctx_taken;
        if card.state == SessState::Idle {
            idle_ctx_taken = true;
        }
        if wanted
            && let Some(ctx) = get(&format!("/api/experimental/session/{}/context/usage", card.id)).and_then(|v| v.get("data").cloned()).and_then(|d| parse_ctx(&d))
        {
            card.ctx = Some(ctx);
        }
    }
    let prices = if fetch_prices { get("/api/model").map(|v| parse_prices(&v)) } else { None };
    Some(Snapshot { meters, sessions: cards, prices, local: true })
}

/// One local poll over direct HTTP to the service (milliseconds; no
/// process spawns). `None` when the service is not answering there.
fn poll_local_http(fetch_prices: bool) -> Option<Snapshot> {
    let info = svc_local::discover()?;
    build_snapshot(fetch_prices, |path| svc_local::get(&info, path))
}

/// One local poll through the CLI wrapper (the fallback transport, at
/// ~200 ms of startup per call).
fn poll_local(fetch_prices: bool) -> Option<Snapshot> {
    if !local_running() {
        return None;
    }
    build_snapshot(fetch_prices, api_get)
}

/// A session action to run on the worker: interrupt a run, or answer a
/// permission ask (`once` / `reject`; `always` is deliberately not offered
/// from a widget — that choice belongs in the terminal).
enum LocalAction {
    Interrupt(String),
    Reply { session: String, request: String, decision: &'static str },
}

/// Runs one session action through the local service.
fn run_local_action(job: &LocalAction) -> bool {
    if let Some(info) = svc_local::discover() {
        let done = match job {
            LocalAction::Interrupt(id) => svc_local::post(&info, &format!("/api/session/{id}/interrupt"), None),
            LocalAction::Reply { session, request, decision } => {
                let data = format!("{{\"decision\":\"{decision}\"}}");
                svc_local::post(&info, &format!("/api/session/{session}/permission/{request}/reply"), Some(&data))
            }
        };
        if done {
            return true;
        }
    }
    if !local_running() {
        return false;
    }
    match job {
        LocalAction::Interrupt(id) => run_opencode(&["api", "post", &format!("/api/session/{id}/interrupt")], api_timeout()).is_some(),
        LocalAction::Reply { session, request, decision } => {
            let data = format!("{{\"decision\":\"{decision}\"}}");
            run_opencode(&["api", "post", &format!("/api/session/{session}/permission/{request}/reply"), "--data", &data], api_timeout()).is_some()
        }
    }
}

/// A JSON number as `i64` (the service answers in floats), or 0.
fn num_i64(value: Option<&serde_json::Value>) -> i64 {
    value.and_then(|v| v.as_f64().map(|n| n as i64)).unwrap_or(0)
}

/// A JSON number as `f64`, or 0.
fn num_f64(value: Option<&serde_json::Value>) -> f64 {
    value.and_then(|v| v.as_f64()).unwrap_or(0.0)
}

/// The plan meters in a `/api/experimental/usage/limits` answer:
/// `data.go.{rolling,weekly,monthly}.{percent,limited,resetsAt}` with
/// `resetsAt` in epoch milliseconds.
fn parse_limits_meters(value: &serde_json::Value) -> Vec<Meter> {
    const KEYS: [(Kind, &str); 3] = [(Kind::Rolling, "rolling"), (Kind::Weekly, "weekly"), (Kind::Monthly, "monthly")];
    let Some(go) = value.pointer("/data/go").and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    KEYS.iter()
        .filter_map(|(kind, key)| {
            let entry = go.get(*key)?;
            let percent = num_f64(entry.get("percent")).clamp(0.0, 100.0) as f32;
            let limited = entry.get("limited").and_then(|v| v.as_bool()).unwrap_or(percent >= 100.0);
            let resets_at = {
                let ms = num_i64(entry.get("resetsAt"));
                (ms > 0).then_some(ms / 1000)
            };
            Some(Meter { kind: *kind, percent, exhausted: limited, resets_at })
        })
        .collect()
}

/// One `Session.Info` object (from the list route or by id) to a card.
fn parse_session_value(value: &serde_json::Value) -> Option<SessionCard> {
    let id = value.get("id")?.as_str()?.to_string();
    let model = value.get("model");
    let tokens = value.get("tokens");
    let cache = tokens.and_then(|t| t.get("cache"));
    let time = value.get("time");
    let directory = value.pointer("/location/directory").and_then(|v| v.as_str()).unwrap_or("");
    let project = directory.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
    Some(SessionCard {
        id,
        title: value.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        project,
        agent: value.get("agent").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        model_id: model.and_then(|m| m.get("id")).and_then(|v| v.as_str()).unwrap_or("").to_string(),
        provider_id: model.and_then(|m| m.get("providerID")).and_then(|v| v.as_str()).unwrap_or("").to_string(),
        state: SessState::Idle,
        outcome: value.get("outcome").and_then(|v| v.as_str()).map(str::to_string),
        tokens: Tokens {
            input: num_i64(tokens.and_then(|t| t.get("input"))),
            output: num_i64(tokens.and_then(|t| t.get("output"))),
            reasoning: num_i64(tokens.and_then(|t| t.get("reasoning"))),
            cache_read: num_i64(cache.and_then(|c| c.get("read"))),
            cache_write: num_i64(cache.and_then(|c| c.get("write"))),
        },
        billed: num_f64(value.get("cost")),
        created_ms: num_i64(time.and_then(|t| t.get("created"))),
        updated_ms: num_i64(time.and_then(|t| t.get("updated"))),
        busy_ms: num_i64(time.and_then(|t| t.get("busy"))),
        permission: None,
        ctx: None,
        estimate: None,
        free_model: false,
    })
}

/// Pending permission asks by session, from `/api/permission/request`.
fn parse_permissions(value: &serde_json::Value) -> HashMap<String, Permission> {
    let mut out: HashMap<String, Permission> = HashMap::new();
    if let Some(list) = value.get("data").and_then(|d| d.as_array()) {
        for req in list {
            let (Some(id), Some(session)) = (req.get("id").and_then(|v| v.as_str()), req.get("sessionID").and_then(|v| v.as_str())) else {
                continue;
            };
            out.entry(session.to_string()).or_insert_with(|| Permission {
                id: id.to_string(),
                action: req.get("action").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                resource: req.get("resources").and_then(|v| v.as_array()).and_then(|a| a.first()).and_then(|v| v.as_str()).unwrap_or("").to_string(),
            });
        }
    }
    out
}

/// One session's context usage, from `context/usage`'s `data`.
fn parse_ctx(value: &serde_json::Value) -> Option<SessionCtx> {
    let window = value.get("window");
    let mut buckets: Vec<(String, i64)> = value
        .get("buckets")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|b| Some((b.get("id")?.as_str()?.to_string(), num_i64(b.get("tokens")))))
                .filter(|(_, tokens)| *tokens > 0)
                .collect()
        })
        .unwrap_or_default();
    buckets.sort_by_key(|a| std::cmp::Reverse(a.1));
    Some(SessionCtx {
        measured: num_i64(window.and_then(|w| w.get("measured"))),
        limit: num_i64(window.and_then(|w| w.get("limit"))),
        trigger: num_i64(window.and_then(|w| w.get("compactionTrigger"))),
        compactions: num_i64(value.get("compactionCount")),
        buckets,
        steps: value.get("steps").and_then(|v| v.as_array()).map_or(0, Vec::len),
    })
}

/// Token counts from an OpenCode `tokens` object.
fn parse_tokens_value(value: Option<&serde_json::Value>) -> Tokens {
    let cache = value.and_then(|tokens| tokens.get("cache"));
    Tokens {
        input: num_i64(value.and_then(|tokens| tokens.get("input"))),
        output: num_i64(value.and_then(|tokens| tokens.get("output"))),
        reasoning: num_i64(value.and_then(|tokens| tokens.get("reasoning"))),
        cache_read: num_i64(cache.and_then(|c| c.get("read"))),
        cache_write: num_i64(cache.and_then(|c| c.get("write"))),
    }
}

/// The local usage report for `range` from `/api/experimental/session/stats`.
fn parse_usage_report(value: &serde_json::Value, range: UsageRange) -> Option<UsageReport> {
    let data = value.get("data")?;
    let tokens = parse_tokens_value(data.get("tokens"));
    let mut models_by_key: HashMap<(String, String), (Tokens, i64)> = HashMap::new();
    if let Some(list) = data.get("models").and_then(|v| v.as_array()) {
        for entry in list {
            let Some(model) = entry.get("model") else { continue };
            let provider_id = model.get("providerID").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let model_id = model.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if model_id.is_empty() {
                continue;
            }
            let entry_tokens = parse_tokens_value(entry.get("tokens"));
            let steps = num_i64(entry.get("steps"));
            let (sum, sum_steps) = models_by_key.entry((provider_id, model_id)).or_default();
            sum.add(&entry_tokens);
            *sum_steps += steps;
        }
    }
    let mut models: Vec<UsageModel> = models_by_key
        .into_iter()
        .map(|((provider_id, model_id), (tokens, steps))| UsageModel { provider_id, model_id, steps, tokens })
        .collect();
    models.sort_by(|a, b| b.tokens.processed().cmp(&a.tokens.processed()).then_with(|| a.model_id.cmp(&b.model_id)));
    let mut tools: Vec<UsageTool> = data
        .pointer("/tools/usage")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|tool| {
                    let name = tool.get("name").and_then(|v| v.as_str())?.to_string();
                    let calls = num_i64(tool.get("calls"));
                    let succeeded = num_i64(tool.get("succeeded"));
                    (calls > 0).then_some(UsageTool { name, calls, succeeded })
                })
                .collect()
        })
        .unwrap_or_default();
    tools.sort_by(|a, b| b.calls.cmp(&a.calls).then_with(|| a.name.cmp(&b.name)));
    let tool_calls = data.pointer("/tools/totals/calls").and_then(|v| v.as_i64()).unwrap_or_else(|| tools.iter().map(|tool| tool.calls).sum());
    let mut activity: Vec<(String, i64)> = data
        .get("activity")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|day| Some((day.get("date")?.as_str()?.to_string(), num_i64(day.get("steps")))))
                .collect()
        })
        .unwrap_or_default();
    activity.sort_by(|a, b| a.0.cmp(&b.0));
    Some(UsageReport {
        range,
        tokens,
        sessions: num_i64(data.get("sessions")),
        steps: num_i64(data.get("steps")),
        models,
        tool_calls,
        tools,
        activity: activity.into_iter().map(|(_, steps)| UsageDay { steps }).collect(),
    })
}

/// The base (non-context-tiered) list price for a model.
fn base_tier(tiers: &[PriceTier]) -> Option<&PriceTier> {
    tiers.iter().min_by_key(|tier| tier.size)
}

fn tier_list_value(tokens: &Tokens, tier: &PriceTier) -> f64 {
    let cost = tokens.input as f64 * tier.input
        + (tokens.output + tokens.reasoning) as f64 * tier.output
        + tokens.cache_read as f64 * tier.cache_read
        + tokens.cache_write as f64 * tier.cache_write;
    cost / TOKENS_PER_MILLION
}

fn tier_cache_savings(tokens: &Tokens, tier: &PriceTier) -> f64 {
    tokens.cache_read as f64 * (tier.input - tier.cache_read).max(0.0) / TOKENS_PER_MILLION
}

/// The report's total list-price value, cache savings, and whether any
/// model had a catalog price.
fn usage_priced_totals(report: &UsageReport, prices: &PriceMap) -> (f64, f64, bool) {
    let mut value = 0.0;
    let mut savings = 0.0;
    let mut priced = false;
    for model in &report.models {
        let Some(tier) = prices.get(&(model.provider_id.clone(), model.model_id.clone())).and_then(|tiers| base_tier(tiers)) else {
            continue;
        };
        priced = true;
        value += tier_list_value(&model.tokens, tier);
        savings += tier_cache_savings(&model.tokens, tier);
    }
    (value, savings, priced)
}

/// A model row's label: OpenCode Go's provider is implied by the plugin,
/// every other provider is named beside the model.
fn usage_model_label(model: &UsageModel) -> String {
    if model.provider_id.is_empty() || model.provider_id == "opencode-go" {
        model.model_id.clone()
    } else {
        format!("{} · {}", model.model_id, model.provider_id)
    }
}

/// The model's list-price value and whether it is free in the catalog.
fn usage_model_value(model: &UsageModel, prices: &PriceMap) -> (Option<f64>, bool) {
    let tiers = prices.get(&(model.provider_id.clone(), model.model_id.clone()));
    let free = tiers.is_some_and(|tiers| !tiers.is_empty() && tiers.iter().all(|tier| tier.input == 0.0 && tier.output == 0.0 && tier.cache_read == 0.0 && tier.cache_write == 0.0));
    let value = tiers.and_then(|tiers| base_tier(tiers)).map(|tier| tier_list_value(&model.tokens, tier));
    (value, free)
}

/// List prices from `/api/model`'s `data`, keyed by (provider, model).
/// Zero-priced (free) models are kept: an estimate of $0.00 for a free
/// model is an answer, where a missing model is not.
fn parse_prices(value: &serde_json::Value) -> PriceMap {
    let mut out: PriceMap = HashMap::new();
    if let Some(list) = value.get("data").and_then(|d| d.as_array()) {
        for model in list {
            let (Some(provider), Some(model_id), Some(costs)) = (
                model.get("providerID").and_then(|v| v.as_str()),
                model.get("modelID").and_then(|v| v.as_str()),
                model.get("cost").and_then(|v| v.as_array()),
            ) else {
                continue;
            };
            let mut tiers: Vec<PriceTier> = costs
                .iter()
                .map(|c| PriceTier {
                    size: num_i64(c.pointer("/tier/size")),
                    input: num_f64(c.get("input")),
                    output: num_f64(c.get("output")),
                    cache_read: num_f64(c.pointer("/cache/read")),
                    cache_write: num_f64(c.pointer("/cache/write")),
                })
                .collect();
            if !tiers.is_empty() {
                tiers.sort_by_key(|t| t.size);
                out.insert((provider.to_string(), model_id.to_string()), tiers);
            }
        }
    }
    out
}

/// The estimated cost of a session's tokens at list prices: the tier for
/// the current context size, reasoning billed at the output rate. `None`
/// when the model has no prices in the catalog.
fn estimate_cost(tokens: &Tokens, tiers: Option<&Vec<PriceTier>>, measured: i64) -> Option<f64> {
    let tiers = tiers?;
    let tier = tiers.iter().filter(|t| t.size <= measured.max(0)).max_by_key(|t| t.size).or_else(|| tiers.first())?;
    let total = tokens.input as f64 * tier.input
        + (tokens.output + tokens.reasoning) as f64 * tier.output
        + tokens.cache_read as f64 * tier.cache_read
        + tokens.cache_write as f64 * tier.cache_write;
    Some(total / TOKENS_PER_MILLION)
}

/// One GET against the local OpenCode service (direct HTTP, else the CLI).
fn local_get(path: &str) -> Option<serde_json::Value> {
    if let Some(info) = svc_local::discover()
        && let Some(value) = svc_local::get(&info, path)
    {
        return Some(value);
    }
    if local_running() { api_get(path) } else { None }
}

/// One worker pass for the quota usage report: the stats range and, when
/// the price catalog is stale, fresh list prices from the same service.
fn fetch_usage(range: UsageRange, fetch_prices: bool) -> Result<UsageFetch, String> {
    let now_ms = now_unix().saturating_mul(MS_PER_SEC);
    let from_ms = now_ms.saturating_sub(range.span_secs().saturating_mul(MS_PER_SEC));
    let path = format!("/api/experimental/session/stats?from={from_ms}&to={now_ms}&tools=detail");
    let value = local_get(&path).ok_or_else(|| t("Usage details need OpenCode running locally").to_string())?;
    let report = parse_usage_report(&value, range).ok_or_else(|| t("Couldn't read the usage report").to_string())?;
    let prices = if fetch_prices { local_get("/api/model").map(|value| parse_prices(&value)) } else { None };
    Ok(UsageFetch { report, prices })
}

/// When a limit's current window began, from its reset moment: five hours
/// back, a week back, or one calendar month back for the billing month.
fn window_start(kind: Kind, resets_at: i64) -> Option<i64> {
    match kind {
        Kind::Rolling => Some(resets_at - ROLLING_WINDOW_SECS),
        Kind::Weekly => Some(resets_at - WEEK_WINDOW_SECS),
        Kind::Monthly => {
            let at = chrono::DateTime::from_timestamp(resets_at, 0)?;
            Some(at.checked_sub_months(chrono::Months::new(BILLING_MONTHS))?.timestamp())
        }
    }
}

/// A meter's pace against its window's elapsed share and its projected
/// run-out time before the reset, when the current pace would spend it.
fn window_pace(meter: &Meter, now: i64) -> Option<WindowPace> {
    let resets_at = meter.resets_at?;
    let start = window_start(meter.kind, resets_at)?;
    let length = resets_at - start;
    if length <= 0 || resets_at <= now {
        return None;
    }
    let elapsed_secs = (now - start).clamp(0, length);
    let elapsed_pct = elapsed_secs as f32 / length as f32 * 100.0;
    let used = meter.percent.clamp(0.0, 100.0);
    if meter.exhausted || used >= 100.0 {
        return Some(WindowPace { pace: Pace::Limited, runs_out_in: None });
    }
    let pace = if used < 1.0 {
        Pace::Idle
    } else if used - elapsed_pct > PACE_AHEAD_PCT {
        Pace::Ahead
    } else if used - elapsed_pct < -PACE_AHEAD_PCT {
        Pace::Under
    } else {
        Pace::Even
    };
    let runs_out_in = if used >= PACE_RUNOUT_MIN_USED && elapsed_pct >= PACE_RUNOUT_MIN_ELAPSED {
        let per_sec = used as f64 / elapsed_secs.max(1) as f64;
        let until_spent = ((100.0 - used as f64) / per_sec) as i64;
        (until_spent < resets_at - now).then_some(until_spent)
    } else {
        None
    };
    Some(WindowPace { pace, runs_out_in })
}

/// Polls the meters off the UI thread when due (or `force`d): one request
/// per cycle however many surfaces are open, and none at all without a key.
fn poll(m: &Shared, force: bool, cx: &mut App) {
    let s = live_settings(cx);
    let fetch_prices = {
        let mut mb = m.borrow_mut();
        if mb.polling || !(force || mb.due(s)) {
            return;
        }
        mb.polling = true;
        mb.prices_stale()
    };
    m.borrow().views.notify(cx);
    let m = m.clone();
    let key = key();
    cx.spawn(async move |cx| {
        let (tx, rx) = async_channel::bounded(1);
        let _ = std::thread::Builder::new().name("mandara-opencode-go".into()).spawn(move || {
            let _ = tx.send_blocking(poll_once_full(&key, fetch_prices));
        });
        let Ok(outcome) = rx.recv().await else {
            m.borrow_mut().polling = false;
            return;
        };
        cx.update(|cx| {
            let (waiters, views) = {
                let mut mb = m.borrow_mut();
                mb.absorb(outcome, s);
                (std::mem::take(&mut mb.waiters), mb.views.clone())
            };
            let reply = m.borrow().status_json().to_string();
            for waiter in waiters {
                let _ = waiter.try_send(Ok(reply.clone()));
            }
            views.notify(cx);
        });
    })
    .detach();
}

/// Below this many dollars an estimate reads as "under a cent" rather
/// than a misleading $0.00.
const CENT: f64 = 0.01;

/// A USD amount for the cost tile: cents when they matter, whole dollars
/// once they don't.
fn fmt_money(value: f64) -> String {
    if value <= 0.0 {
        "$0.00".to_string()
    } else if value < CENT {
        "<$0.01".to_string()
    } else if value >= 1000.0 {
        format!("${:.0}", value)
    } else {
        format!("${value:.2}")
    }
}

/// How many thousands/millions a token count is: `950`, `12k`, `35.1M`.
fn fmt_compact(n: i64) -> String {
    let a = n.abs();
    let sign = if n < 0 { "-" } else { "" };
    const KILO: i64 = 1_000;
    const MEGA: i64 = 1_000_000;
    const GIGA: i64 = 1_000_000_000;
    if a < KILO {
        format!("{sign}{a}")
    } else if a < MEGA {
        fmt_scaled(sign, a as f64 / KILO as f64, "k")
    } else if a < GIGA {
        fmt_scaled(sign, a as f64 / MEGA as f64, "M")
    } else {
        fmt_scaled(sign, a as f64 / GIGA as f64, "B")
    }
}

/// One scaled count with its suffix, dropping a trailing `.0`.
fn fmt_scaled(sign: &str, scaled: f64, suffix: &str) -> String {
    let one_decimal = format!("{scaled:.1}");
    let trimmed = one_decimal.strip_suffix(".0").unwrap_or(&one_decimal);
    format!("{sign}{trimmed}{suffix}")
}

/// An integer with thousands separators, for the of-line's full counts.
fn fmt_grouped(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    if n < 0 {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// A duration as a clock readout (`0:42`, `12:41`, `1:02:09`) for the big
/// elapsed numbers; tabular in the UI so it never jitters.
fn fmt_clock(secs: i64) -> String {
    let s = secs.max(0);
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

/// Opens a session's detail in place of the overview.
fn open_session(m: &Shared, id: String, cx: &mut App) {
    let mut mb = m.borrow_mut();
    mb.open_session = Some(id);
    mb.open_quota = false;
    mb.nav_at = Some(Instant::now());
    mb.nav_to_detail = true;
    drop(mb);
    m.borrow().views.notify(cx);
}

/// Returns from a session's detail to the overview.
fn close_session(m: &Shared, cx: &mut App) {
    let mut mb = m.borrow_mut();
    mb.open_session = None;
    mb.nav_at = Some(Instant::now());
    mb.nav_to_detail = false;
    drop(mb);
    m.borrow().views.notify(cx);
}

/// Opens the quota usage report in place of the overview.
fn open_quota_detail(m: &Shared, cx: &mut App) {
    let mut mb = m.borrow_mut();
    mb.open_session = None;
    mb.open_quota = true;
    mb.tab = Tab::Quota;
    mb.nav_at = Some(Instant::now());
    mb.nav_to_detail = true;
    drop(mb);
    m.borrow().views.notify(cx);
}

/// Returns from the quota usage report to the overview.
fn close_quota_detail(m: &Shared, cx: &mut App) {
    {
        let mut mb = m.borrow_mut();
        mb.open_quota = false;
        mb.nav_at = Some(Instant::now());
        mb.nav_to_detail = false;
    }
    m.borrow().views.notify(cx);
}

/// Re-polls the meters and refreshes the open usage range without blanking
/// the cached report.
fn refresh_all(m: &Shared, cx: &mut App) {
    {
        let mut mb = m.borrow_mut();
        let range = mb.usage_range;
        let slot = &mut mb.usage[range.index()];
        slot.at = None;
        slot.error = None;
    }
    poll(m, true, cx);
    ensure_usage(m, cx);
    let views = m.borrow().views.clone();
    views.notify(cx);
}

/// Fetches a range's usage report when it is missing or stale. Cached data
/// stays visible while the request runs, and answers fold into their range
/// even after the page or panel closes.
fn ensure_usage(m: &Shared, cx: &mut App) {
    let (range, fetch_prices) = {
        let mut mb = m.borrow_mut();
        let range = mb.usage_range;
        let fetch_prices = !mb.polling && (mb.prices_stale() || mb.prices.is_empty());
        let slot = &mut mb.usage[range.index()];
        if slot.loading || slot.at.is_some_and(|at| at.elapsed() < USAGE_FRESH) {
            return;
        }
        slot.loading = true;
        slot.error = None;
        (range, fetch_prices)
    };
    let m = m.clone();
    cx.spawn(async move |cx| {
        let (tx, rx) = async_channel::bounded(1);
        let _ = std::thread::Builder::new().name("mandara-opencode-usage".into()).spawn(move || {
            let _ = tx.send_blocking(fetch_usage(range, fetch_prices));
        });
        let Ok(result) = rx.recv().await else {
            m.borrow_mut().usage[range.index()].loading = false;
            return;
        };
        cx.update(|cx| {
            let saved = {
                let mut mb = m.borrow_mut();
                mb.usage[range.index()].loading = false;
                match result {
                    Ok(fetch) => {
                        if let Some(prices) = fetch.prices {
                            mb.prices = prices;
                            mb.prices_at = Some(Instant::now());
                        }
                        let now = Instant::now();
                        mb.usage[range.index()].finish_ok(fetch.report, now);
                        true
                    }
                    Err(error) => {
                        let now = Instant::now();
                        mb.usage[range.index()].finish_err(error, now);
                        false
                    }
                }
            };
            if saved {
                let snapshot = {
                    let mb = m.borrow();
                    let slot = &mb.usage[range.index()];
                    slot.report.clone().zip(slot.at)
                };
                if let Some((report, at)) = snapshot {
                    write_usage_cache(range, &report, at);
                }
            }
            let views = m.borrow().views.clone();
            views.notify(cx);
        });
    })
    .detach();
}

/// The overview/detail swap's travel and duration: a short slide with a
/// fade, in the panel's standard motion.
const NAV_TRAVEL_PX: f32 = 14.0;
fn nav_dur() -> Duration {
    PANEL_TICK / 125
}

/// Wraps a view body with the navigation transition's offset and fade.
fn nav_wrap(el: AnyElement, dx: f32, opacity: f32) -> AnyElement {
    div()
        .relative()
        .when(dx != 0.0, |el| el.left(px(dx)))
        .when(opacity < 1.0, |el| el.opacity(opacity))
        .child(el)
        .into_any_element()
}

/// Runs a session action off the UI thread, then re-polls so the panel
/// shows the new state (a permission answered, a run interrupted).
fn run_action(m: &Shared, job: LocalAction, cx: &mut App) {
    {
        let mut mb = m.borrow_mut();
        if mb.action_busy {
            return;
        }
        mb.action_busy = true;
    }
    m.borrow().views.notify(cx);
    let m = m.clone();
    cx.spawn(async move |cx| {
        let (tx, rx) = async_channel::bounded(1);
        let _ = std::thread::Builder::new().name("mandara-opencode-action".into()).spawn(move || {
            let _ = tx.send_blocking(run_local_action(&job));
        });
        let _ = rx.recv().await;
        cx.update(|cx| {
            m.borrow_mut().action_busy = false;
            poll(&m, true, cx);
            let views = m.borrow().views.clone();
            views.notify(cx);
        });
    })
    .detach();
}

/// Holds the local service's event stream while any surface is on
/// screen, so session state lands in about a second instead of at the
/// next poll. One socket inside this process (a reader thread blocked
/// on read: no extra daemon, ~no idle CPU); relevant events coalesce
/// (bounded channel, drop when full) into at most one reconcile poll
/// every couple of seconds. Stopped when the poller goes idle, and
/// restarted with a short backoff when the stream drops.
fn ensure_sse(m: &Shared, cx: &mut App) {
    {
        let mb = m.borrow();
        if mb.sse_on || mb.sse_retry_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
    }
    if svc_local::discover().is_none() {
        return;
    }
    let (tx, rx) = async_channel::bounded(1);
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut mb = m.borrow_mut();
        if mb.sse_on {
            return;
        }
        mb.sse_on = true;
        mb.sse_stop = Some(stop.clone());
        mb.sse_retry_at = None;
    }
    let thread_stop = stop.clone();
    let _ = std::thread::Builder::new().name("mandara-opencode-events".into()).spawn(move || {
        if let Some(info) = svc_local::discover() {
            svc_local::stream_events(&info, &thread_stop, &mut |value| {
                if svc_local::event_is_relevant(value) {
                    let _ = tx.try_send(());
                }
            });
        }
    });
    let listener = m.clone();
    cx.spawn(async move |cx| {
        let mut last = Instant::now().checked_sub(PANEL_TICK).unwrap_or_else(Instant::now);
        while rx.recv().await.is_ok() {
            let now = Instant::now();
            if now.duration_since(last) < PANEL_TICK / 15 {
                continue;
            }
            last = now;
            cx.update(|cx| poll(&listener, true, cx));
        }
        cx.update(|cx| {
            let mut mb = listener.borrow_mut();
            if mb.sse_stop.as_ref().is_some_and(|s| Arc::ptr_eq(s, &stop)) {
                mb.sse_stop = None;
                mb.sse_on = false;
                mb.sse_retry_at = Some(Instant::now() + PANEL_FRESH / 6);
            }
            drop(mb);
            let views = listener.borrow().views.clone();
            views.notify(cx);
        });
    })
    .detach();
}

/// Marks a view as on screen and keeps polling while any is: the cycle the
/// settings and the last answer ask for, or a backoff after failures.
fn keep_alive(m: &Shared, window: &Window, cx: &mut App) {
    ensure_sse(m, cx);
    let mut mb = m.borrow_mut();
    mb.views.track(window);
    mb.seen = Some(Instant::now());
    if mb.poller.is_some() {
        return;
    }
    let weak = Rc::downgrade(m);
    mb.poller = Some(cx.spawn(async move |cx| {
        let mut slept = Duration::ZERO;
        loop {
            let Some(m) = weak.upgrade() else { return };
            // On screen = rendered since this poller went to sleep (each
            // wake notifies the views, so a visible chip always has).
            if m.borrow().seen.is_none_or(|at| at.elapsed() > slept + IDLE_GRACE) {
                break;
            }
            cx.update(|cx| {
                poll(&m, false, cx);
                let views = m.borrow().views.clone();
                views.notify(cx);
            });
            let wait = {
                let mb = m.borrow();
                mb.settings.map_or(IDLE_GRACE, |s| mb.next_wait(s)).max(IDLE_GRACE)
            };
            cx.background_executor().timer(wait).await;
            slept = wait;
        }
        if let Some(m) = weak.upgrade() {
            let mut mb = m.borrow_mut();
            mb.poller = None;
            // Nothing is on screen any more: release the event stream too.
            if let Some(stop) = mb.sse_stop.take() {
                stop.store(true, AtomicOrdering::SeqCst);
            }
            mb.sse_on = false;
        }
    }));
}

/// A limit's colour: the palette's own ink until it is more than three
/// quarters spent, amber as it runs out, coral once it refuses.
fn tone_of(meter: &Meter, palette: &MandaraPalette) -> Color {
    let raw = if meter.tight() {
        palette.urgent_coral
    } else if meter.percent >= WARN_PERCENT {
        palette.warning_amber
    } else {
        palette.primary
    };
    readable(raw, palette)
}

/// The glyph a limit's row wears.
fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Rolling => "clock",
        Kind::Weekly => "calendar",
        Kind::Monthly => "hourglass",
    }
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in `ink`.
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

/// A tonal card: the shared surface designs over a flat palette fill, with
/// no sheen (the expressive language separates with tone, not glass).
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// The limit the panel sets largest: the one closest to its ceiling (the
/// first of equals), or `None` before any answer.
fn hero_index(meters: &[Meter]) -> Option<usize> {
    meters.iter().enumerate().fold(None, |best, (i, limit)| match best {
        Some(b) if meters[b].fraction() >= limit.fraction() => Some(b),
        _ => Some(i),
    })
}

/// The trailing extra of a limit: its headroom, when the supporting line
/// already carries the reset.
fn headroom_of(row: &Row) -> Option<SharedString> {
    if !row.reset.as_ref().is_empty() && !row.headroom.as_ref().is_empty() { Some(row.headroom.clone()) } else { None }
}

/// A bare filled shape (the strip's decorative sunny), painted into its
/// box without a glyph.
fn shape_div(shape: gpui_m3::ShapeName, side: f32, fill: Color) -> Div {
    div().relative().size(px(side)).flex_none().child(
        canvas(
            move |_, _, _| {},
            move |b, _, window, _| {
                gpui_m3::Morph::still(shape).paint(b, fill.hsla(), window);
            },
        )
        .absolute()
        .inset_0(),
    )
}

/// A glyph fitted into its kind's shape on a chosen fill, with dark ink in
/// both themes (the shared badge drawing, with this fill).
fn badge_in_fit(fit: BadgeFit, fill: Color, icon_name: &'static str, side: f32) -> Div {
    let (shape, share, dy) = fit;
    let glyph = side * share;
    div()
        .relative()
        .size(px(side))
        .flex_none()
        .child(
            canvas(move |_, _, _| {}, move |b, _, window, _| {
                gpui_m3::Morph::still(shape).paint(b, fill.hsla(), window);
            })
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(side * (0.5 + dy) - glyph / 2.0))
                .flex()
                .justify_center()
                .child(icon(icon_name, glyph, on_pastel())),
        )
}

/// A state's pastel: its colour at the desktop stats cards' lightness.
fn state_pastel(s: &SessionCard, palette: &MandaraPalette) -> Color {
    let base = match s.state {
        SessState::Running => palette.primary,
        SessState::Waiting => palette.warning_amber,
        SessState::Idle => match s.outcome.as_deref() {
            Some("succeeded") => palette.success_emerald,
            Some("failed") => palette.urgent_coral,
            Some(_) => palette.warning_amber,
            None => palette.on_surface_variant,
        },
    };
    Color::oklch(PASTEL_L, PASTEL_C, base.hue())
}

/// The shape a session state wears, on every surface.
fn state_fit(s: &SessionCard) -> BadgeFit {
    match s.state {
        SessState::Running => BADGE_RUNNING,
        SessState::Waiting => BADGE_FAILED,
        SessState::Idle => match s.outcome.as_deref() {
            Some("succeeded") => BADGE_SUCCEEDED,
            Some("failed") => BADGE_FAILED,
            _ => BADGE_IDLE,
        },
    }
}

/// A session's state badge: its shape on its state's pastel.
fn state_badge(s: &SessionCard, side: f32, palette: &MandaraPalette) -> Div {
    badge_in_fit(state_fit(s), state_pastel(s, palette), state_icon(s.state), side)
}

/// A limit kind's pastel: its colour at the desktop stats cards' lightness.
fn kind_pastel(kind: Kind, palette: &MandaraPalette) -> Color {
    let base = match kind {
        Kind::Rolling => palette.primary,
        Kind::Weekly => palette.secondary,
        Kind::Monthly => palette.tertiary,
    };
    Color::oklch(PASTEL_L, PASTEL_C, base.hue())
}

/// The shape a limit kind wears, on every surface.
fn kind_fit(kind: Kind) -> BadgeFit {
    match kind {
        Kind::Rolling => BADGE_SUCCEEDED,
        Kind::Weekly => BADGE_IDLE,
        Kind::Monthly => (gpui_m3::ShapeName::Pill, 0.48, 0.0),
    }
}

/// A limit kind's badge: its shape on its pastel.
fn kind_badge(kind: Kind, side: f32, palette: &MandaraPalette) -> Div {
    badge_in_fit(kind_fit(kind), kind_pastel(kind, palette), kind_icon(kind), side)
}

/// A mono eyebrow with its figure at the right (the poster's section row).
fn eyebrow_row(label: String, fig: Option<String>, mono: &SharedString, palette: &MandaraPalette) -> Div {
    div()
        .h(px(EYEBROW_H))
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

/// The pastel tick under a giant word's halves.
fn tick(color: Color) -> Div {
    div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(color.hsla())
}

/// A pastel by hue turn from the accent (the right sub-line's tick).
fn tick_pastel(palette: &MandaraPalette, turn: u32) -> Color {
    Color::oklch(0.82, 0.09, palette.primary.hue() + turn as f32)
}

/// The strip statement pill: contrasting fill, one line naming the thing
/// (truncated inside its slot when the line runs long).
fn strip_pill(text: String, fill: Color, ink: Color) -> Div {
    div()
        .min_w(px(0.0))
        .overflow_hidden()
        .rounded_full()
        .bg(fill.hsla())
        .px(px(FOOTER_BTN_PAD))
        .py(px(tokens::SM))
        .child(div().min_w(px(0.0)).truncate().text_size(px(FOOTER_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).child(text))
}

/// The giant word block: eyebrow row, the word at poster size (white into
/// its state's colour), and the sub-line with its mono caps word.
#[allow(clippy::too_many_arguments)]
fn giant_block(eyebrow: String, fig: String, word: String, right: String, bad: bool, warn: bool, sub_left: String, sub_right: String, mono: &SharedString, palette: &MandaraPalette) -> (AnyElement, f32) {
    let chars = word.chars().count() + right.chars().count() + 4;
    let inner_w = PANEL_W - PAD * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let giant_h = size_px * GIANT_LEADING;
    let right_color = if bad {
        readable(palette.urgent_coral, palette)
    } else if warn {
        readable(palette.warning_amber, palette)
    } else {
        readable(palette.primary, palette)
    };
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(eyebrow, Some(fig), mono, palette))
        .child(
            div()
                .mt(px(BLOCK_GAP))
                .h(px(giant_h))
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .font_family(UNBOUNDED)
                .text_size(px(size_px))
                .line_height(px(giant_h))
                .font_weight(FontWeight::BLACK)
                .child(div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(word))
                .child(div().flex_none().text_color(right_color.hsla()).child("→"))
                .child(div().flex_none().whitespace_nowrap().text_color(right_color.hsla()).child(ltr_isolate(&right))),
        )
        .child(
            div()
                .mt(px(SUBROW_GAP_PX))
                .h(px(SUBROW_H))
                .flex_none()
                .row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(tick(right_color))
                        .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(sub_left)),
                )
                .child(
                    div()
                        .flex_none()
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(tick(tick_pastel(palette, 70)))
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_size(px(text::CAPTION))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.on_surface_variant.hsla())
                                .child(sub_right),
                        ),
                ),
        );
    let h = EYEBROW_H + BLOCK_GAP + giant_h + SUBROW_GAP_PX + SUBROW_H;
    (el.into_any_element(), h)
}

/// The session the overview's strip carries: the first waiting for the
/// person, else the first running. The strip opens the same detail as
/// its pill would, so the pill list below carries every other session
/// and this one is shown once, large.
fn spotlight_index(sessions: &[SessionCard]) -> Option<usize> {
    sessions.iter().position(|s| s.state == SessState::Waiting).or_else(|| sessions.iter().position(|s| s.state == SessState::Running))
}

/// The sessions overview's giant word: a blocked session outranks running
/// ones, and the sub-line names the spotlight session (the strip carries
/// its clock and pill, so neither repeats here).
fn sessions_giant(mb: &Model, mono: &SharedString, palette: &MandaraPalette) -> (AnyElement, f32) {
    let shown = mb.sessions.len();
    let live = mb.running() + mb.waiting();
    let fig = format!("{live:02} / {shown:02}");
    let named = |s: &SessionCard, with_model: bool| {
        let mut parts: Vec<String> = Vec::new();
        if with_model {
            if !s.project.is_empty() {
                parts.push(s.project.clone());
            }
            if !s.agent.is_empty() {
                parts.push(s.agent.clone());
            }
            let model = model_label(s);
            if !model.is_empty() {
                parts.push(model);
            }
        } else {
            if !s.title.is_empty() {
                parts.push(s.title.clone());
            }
            if !s.agent.is_empty() {
                parts.push(s.agent.clone());
            }
        }
        parts.join(" · ")
    };
    if mb.waiting() > 0 {
        let first = mb.sessions.iter().find(|s| s.state == SessState::Waiting);
        let sub_left = first.map(|s| named(s, false)).unwrap_or_default();
        giant_block(
            t("Live sessions").to_string(),
            fig,
            t("Needs you").to_string(),
            format!("{}", mb.waiting()),
            true,
            false,
            sub_left,
            elapsed_label(SessState::Waiting).to_uppercase(),
            mono,
            palette,
        )
    } else if mb.running() > 0 {
        let first = mb.sessions.iter().find(|s| s.state == SessState::Running);
        let sub_left = first.map(|s| named(s, true)).unwrap_or_default();
        giant_block(
            t("Live sessions").to_string(),
            fig,
            t("Running").to_string(),
            tf("{count} live", &[("count", &live)]),
            false,
            false,
            sub_left,
            state_word(SessState::Running).to_uppercase(),
            mono,
            palette,
        )
    } else {
        giant_block(
            t("Live sessions").to_string(),
            fig,
            t("Idle").to_string(),
            format!("{shown}"),
            false,
            false,
            t("No session is working right now").to_string(),
            state_word(SessState::Idle).to_uppercase(),
            mono,
            palette,
        )
    }
}

/// The tightest limit's daily headroom as a percentage ("6% a day"'s 6%),
/// for the meters strip's side figure — its one home on that page.
fn headroom_pct(meter: &Meter, now: i64) -> Option<String> {
    let secs = meter.resets_in(now)?;
    if secs <= 0 {
        return None;
    }
    let days = ((secs + SECS_PER_DAY - 1) / SECS_PER_DAY).max(1) as f32;
    Some(format!("{:.0}%", meter.remaining() / days))
}

/// The meters-only giant word: the tightest limit's spend, with the
/// sub-line saying why it leads (the strip carries its reset and pace).
fn meters_giant(mb: &Model, mono: &SharedString, palette: &MandaraPalette) -> (AnyElement, f32) {
    let hero = hero_index(&mb.meters).unwrap_or(0);
    let (limit, row) = (&mb.meters[hero], &mb.rows[hero]);
    giant_block(
        t("Usage limits").to_string(),
        format!("01 / {:02}", mb.meters.len()),
        t("Quota").to_string(),
        row.used.to_string(),
        limit.exhausted,
        !limit.exhausted && limit.percent >= WARN_PERCENT,
        t("The limit closest to refusing a request").to_string(),
        t("Tightest").to_uppercase(),
        mono,
        palette,
    )
}

/// The strip's colours for a session: primary while it works, the amber
/// pastel while a permission waits, its outcome's pastel once finished
/// (coral when it failed). The pill inverts the pair except on primary,
/// where it is `on_primary` carrying primary text.
fn session_strip_colors(s: &SessionCard, palette: &MandaraPalette) -> (Color, Color, Color, Color) {
    match s.state {
        SessState::Running => (palette.primary, palette.on_primary, palette.on_primary, palette.primary),
        SessState::Waiting => {
            let hue = palette.warning_amber.hue();
            let fill = Color::oklch(STRIP_WAIT_L, STRIP_WAIT_C, hue);
            let ink = Color::oklch(STRIP_WAIT_INK_L, STRIP_WAIT_INK_C, hue);
            (fill, ink, ink, fill)
        }
        SessState::Idle => match s.outcome.as_deref() {
            Some("succeeded") => {
                let hue = palette.success_emerald.hue();
                let fill = Color::oklch(STRIP_GOOD_L, STRIP_GOOD_C, hue);
                let ink = Color::oklch(STRIP_GOOD_INK_L, STRIP_GOOD_INK_C, hue);
                (fill, ink, ink, fill)
            }
            Some("failed") => {
                let hue = palette.urgent_coral.hue();
                let fill = Color::oklch(STRIP_BAD_L, STRIP_BAD_C, hue);
                let ink = Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_INK_C, hue);
                (fill, ink, ink, fill)
            }
            _ => {
                let hue = palette.warning_amber.hue();
                let fill = Color::oklch(STRIP_WAIT_L, STRIP_WAIT_C, hue);
                let ink = Color::oklch(STRIP_WAIT_INK_L, STRIP_WAIT_INK_C, hue);
                (fill, ink, ink, fill)
            }
        },
    }
}

/// The compaction line for a wave caption, when the window compacts.
fn compaction_line(ctx: &SessionCtx) -> String {
    if ctx.trigger <= 0 {
        return String::new();
    }
    let mut line = tf("Compaction at {n}", &[("n", &fmt_compact(ctx.trigger))]);
    if ctx.compactions > 0 {
        line.push_str(" · ");
        line.push_str(&tf("{n} compactions", &[("n", &ctx.compactions)]));
    }
    line
}

/// The primary strip's frame: the sunny bleed over the side figure, a
/// main column (eyebrow, big figure and its pill) and the side column,
/// then the wavy meter block when `wave` is given. Returns the element
/// and its exact height. A clickable strip carries its id, hover fill
/// and click handler on this rounded root itself: on a wrapper they
/// would paint a sharp-cornered hover fill over the strip.
#[allow(clippy::too_many_arguments)]
fn strip_frame(
    eyebrow: String,
    big: String,
    pill_text: String,
    side: Option<(Div, String, String, String)>,
    wave: Option<(f32, String, String, Option<f32>)>,
    wave_key: &str,
    palette: &MandaraPalette,
    fill: Color,
    ink: Color,
    pill_fill: Color,
    pill_ink: Color,
    mono: &SharedString,
    click: Option<(gpui::ElementId, Color, Rc<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>)>,
) -> (AnyElement, f32) {
    let big_w = big.chars().count() as f32 * STRIP_BIG_PX * STRIP_BIG_CHAR_W;
    let pill_w = pill_text.chars().count() as f32 * FOOTER_TEXT_PX * STRIP_PILL_CHAR_W + FOOTER_BTN_PAD * 2.0;
    let inner_w = PANEL_W - PAD * 2.0 - STRIP_PAD_PX * 2.0;
    let side_est = if side.is_some() { STRIP_SIDE_EST_W } else { 0.0 };
    let wrapped = big_w + tokens::MD + pill_w + side_est > inner_w;
    let pill = strip_pill(pill_text, pill_fill, pill_ink);
    let big_el = div()
        .flex_none()
        .font_family(UNBOUNDED)
        .text_size(px(STRIP_BIG_PX))
        .line_height(px(STRIP_BIG_ROW_H))
        .font_weight(FontWeight::BLACK)
        .font_features(tabular_nums())
        .text_color(ink.hsla())
        .child(ltr_isolate(&big));
    let eyebrow_el = div()
        .h(px(STRIP_EYEBROW_H))
        .font_family(mono.clone())
        .text_size(px(text::CAPTION))
        .font_weight(FontWeight::BOLD)
        .text_color(ink.with_alpha(0.62).hsla())
        .child(eyebrow);
    let main_h = if wrapped { STRIP_MAIN_WRAPPED_H } else { STRIP_MAIN_H };
    let (bigrow_children, pill_row): (Vec<AnyElement>, Option<AnyElement>) = if wrapped {
        (
            vec![big_el.into_any_element()],
            Some(
                div()
                    .mt(px(STRIP_PILL_ROW_GAP))
                    .h(px(STRIP_PILL_ROW_H))
                    .row()
                    .items_center()
                    .child(div().flex_1().min_w(px(0.0)).flex().child(pill).into_any_element())
                    .into_any_element(),
            ),
        )
    } else {
        (vec![big_el.into_any_element(), div().flex_1().min_w(px(0.0)).flex().child(pill).into_any_element()], None)
    };
    let mut main_children: Vec<AnyElement> = vec![
        eyebrow_el.into_any_element(),
        div()
            .mt(px(STRIP_EYEBROW_GAP_PX))
            .h(px(STRIP_BIG_ROW_H))
            .row()
            .items_center()
            .gap(px(tokens::MD))
            .children(bigrow_children)
            .into_any_element(),
    ];
    if let Some(row) = pill_row {
        main_children.push(row);
    }
    let main = div().flex_1().min_w(px(0.0)).h(px(main_h)).flex().flex_col().children(main_children);
    let top_h = main_h.max(STRIP_SIDE_H);
    let mut col_children: Vec<AnyElement> = vec![];
    let side_el = side.map(|(badge, side_eyebrow, side_big, side_sub)| {
        div()
            .flex_none()
            .h(px(STRIP_SIDE_H))
            .flex()
            .flex_col()
            .items_end()
            .child(
                div()
                    .h(px(STRIP_SIDE_BADGE_PX))
                    .row()
                    .items_center()
                    .gap(px(tokens::SM))
                    .child(badge)
                    .child(
                        div()
                            .min_w(px(0.0))
                            .max_w(px(STRIP_SIDE_EYEBROW_MAX_W))
                            .truncate()
                            .font_family(mono.clone())
                            .text_size(px(text::CAPTION))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ink.with_alpha(0.62).hsla())
                            .child(side_eyebrow),
                    ),
            )
            .child(
                div()
                    .mt(px(STRIP_SIDE_GAP_PX))
                    .h(px(STRIP_SIDE_BIG_H))
                    .font_family(UNBOUNDED)
                    .text_size(px(STRIP_SIDE_BIG_PX))
                    .line_height(px(STRIP_SIDE_BIG_H))
                    .font_weight(FontWeight::BLACK)
                    .font_features(tabular_nums())
                    .text_color(ink.hsla())
                    .child(ltr_isolate(&side_big)),
            )
            .child(
                div()
                    .mt(px(STRIP_SIDE_GAP_PX))
                    .h(px(STRIP_SIDE_SUB_H))
                    .font_family(mono.clone())
                    .text_size(px(text::CAPTION))
                    .font_weight(FontWeight::BOLD)
                    .text_color(ink.with_alpha(0.62).hsla())
                    .child(side_sub),
            )
            .into_any_element()
    });
    let mut top_children: Vec<AnyElement> = vec![main.into_any_element()];
    if let Some(side_el) = side_el {
        top_children.push(side_el);
    }
    col_children.push(
        div()
            .h(px(top_h))
            .flex_none()
            .row()
            .items_center()
            .gap(px(tokens::MD))
            .children(top_children)
            .into_any_element(),
    );
    let mut wave_block_h = 0.0;
    if let Some((frac, cap_left, cap_right, trig)) = wave {
        let mut meter_stack = div()
            .relative()
            .h(px(STRIP_WAVE_H))
            .flex_none()
            .child(meter_flow(
                panel_fx::named_id("ocg-strip-wave", wave_key),
                frac,
                STRIP_WAVE_H,
                ink,
                ink,
                palette,
            ));
        if let Some(at) = trig {
            meter_stack = meter_stack.child(
                div()
                    .absolute()
                    .left(gpui::relative(at.clamp(0.0, 1.0)))
                    .top(px(-SEG_GAP))
                    .w(px(TRIG_W))
                    .h(px(STRIP_WAVE_H + SEG_GAP * 2.0))
                    .rounded_full()
                    .bg(ink.with_alpha(0.75).hsla()),
            );
        }
        wave_block_h = STRIP_WAVE_TOP_GAP + STRIP_WAVE_CAP_H + STRIP_WAVE_GAP + STRIP_WAVE_H;
        col_children.push(
            div()
                .mt(px(STRIP_WAVE_TOP_GAP))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(STRIP_WAVE_GAP))
                .child(
                    div()
                        .h(px(STRIP_WAVE_CAP_H))
                        .flex_none()
                        .row()
                        .items_center()
                        .justify_between()
                        .child(div().font_family(mono.clone()).text_size(px(text::CAPTION)).font_weight(FontWeight::BOLD).text_color(ink.with_alpha(0.66).hsla()).child(cap_left.to_uppercase()))
                        .child(div().font_family(mono.clone()).text_size(px(text::CAPTION)).font_weight(FontWeight::BOLD).text_color(ink.with_alpha(0.66).hsla()).child(cap_right.to_uppercase())),
                )
                .child(meter_stack)
                .into_any_element(),
        );
    }
    let strip_h = STRIP_PAD_PX * 2.0 + top_h + wave_block_h;
    use crate::style::ClipRounded as _;
    let el = div()
        .relative()
        .clip_rounded()
        .h(px(strip_h))
        .flex_none()
        .rounded(px(crate::style::radius(STRIP_RADIUS_PX)))
        .bg(fill.hsla())
        .child(
            shape_div(gpui_m3::ShapeName::Cookie6, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                .absolute()
                .right(px(-STRIP_SUNNY_BLEED_PX))
                .top(px(-STRIP_SUNNY_BLEED_PX)),
        )
        .child(div().relative().h_full().p(px(STRIP_PAD_PX)).flex().flex_col().children(col_children));
    match click {
        Some((id, hover_fill, on_click)) => (
            el.id(id)
                .cursor_pointer()
                .hover(move |st| st.bg(hover_fill.hsla()))
                .on_click(move |event, window, cx| on_click(event, window, cx))
                .into_any_element(),
            strip_h,
        ),
        None => (el.into_any_element(), strip_h),
    }
}

/// The strip's hover lift: its own fill lightened in OKLCH.
fn strip_hover(fill: Color) -> Color {
    Color::oklch((fill.lightness() + STRIP_HOVER_LIFT).min(0.95), fill.chroma(), fill.hue())
}

/// A session state's word, for eyebrows and status lines.
fn state_word(state: SessState) -> &'static str {
    match state {
        SessState::Running => t("Running"),
        SessState::Waiting => t("Waiting for you"),
        SessState::Idle => t("Idle"),
    }
}

/// The glyph a session state wears.
fn state_icon(state: SessState) -> &'static str {
    match state {
        SessState::Running => "zap",
        SessState::Waiting => "shield",
        SessState::Idle => "check",
    }
}

/// A finished session's outcome as a word.
fn outcome_word(outcome: &str) -> &'static str {
    match outcome {
        "succeeded" => t("Succeeded"),
        "failed" => t("Failed"),
        "interrupted" => t("Interrupted"),
        _ => t("Idle"),
    }
}

/// The status strip's headline for a session.
fn session_headline(s: &SessionCard) -> SharedString {
    match s.state {
        SessState::Waiting => t("Permission needed").into(),
        SessState::Running => t("Working").into(),
        SessState::Idle => outcome_word(s.outcome.as_deref().unwrap_or("")).into(),
    }
}

/// The status strip's supporting line: the step it is on, the permission
/// it waits for, or how long it has been idle.
fn session_sub(s: &SessionCard, now_ms: i64) -> String {
    match s.state {
        SessState::Waiting => match &s.permission {
            Some(p) if !p.resource.is_empty() => tf("{action} · {resource}", &[("action", &p.action), ("resource", &p.resource)]),
            Some(p) => p.action.clone(),
            None => t("Waiting for you").to_string(),
        },
        SessState::Running => match &s.ctx {
            Some(ctx) => tf("Step {n}", &[("n", &ctx.steps)]),
            None => t("Working").to_string(),
        },
        SessState::Idle => {
            let idle = panel_fx::duration_short(((now_ms - s.updated_ms).max(0)) / 1000);
            tf("idle {span}", &[("span", &idle)])
        }
    }
}

/// Seconds for the big readout: the current busy spell while running, the
/// wait while blocked, the whole runtime once done.
fn elapsed_secs(s: &SessionCard, now_ms: i64) -> i64 {
    match s.state {
        SessState::Running => {
            let start = if s.busy_ms > 0 { s.busy_ms } else { s.updated_ms };
            (now_ms - start).max(0) / 1000
        }
        SessState::Waiting => (now_ms - s.updated_ms).max(0) / 1000,
        SessState::Idle => (s.updated_ms - s.created_ms).max(0) / 1000,
    }
}

/// The big readout's caption.
fn elapsed_label(state: SessState) -> &'static str {
    match state {
        SessState::Running => t("Elapsed"),
        SessState::Waiting => t("Waiting"),
        SessState::Idle => t("Runtime"),
    }
}

/// A context bucket's display name: the known ids are translated, the
/// rest read as the service named them.
fn bucket_name(id: &str) -> String {
    match id {
        "files" => t("Files").to_string(),
        "shell" => t("Shell").to_string(),
        "chat" => t("Chat").to_string(),
        "tools" => t("Tools").to_string(),
        "system" => t("System").to_string(),
        "reasoning" => t("Reasoning").to_string(),
        "compaction" => t("Compaction").to_string(),
        "skills" => t("Skills").to_string(),
        "media" => t("Media").to_string(),
        "mcp" => t("MCP").to_string(),
        _ => {
            let mut chars = id.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

/// The cost tile's amount and its two note lines: the estimate at list
/// prices beside what was actually billed.
fn cost_lines(s: &SessionCard) -> (String, String, String) {
    let billed = fmt_money(s.billed);
    let go = s.provider_id == "opencode-go";
    match s.estimate {
        Some(est) if s.free_model => (fmt_money(est), t("Free model").to_string(), tf("billed {amount}", &[("amount", &billed)])),
        Some(est) if go && s.billed == 0.0 => (fmt_money(est), t("at list price").to_string(), tf("billed {amount} · Go included", &[("amount", &billed)])),
        Some(est) => (fmt_money(est), t("at list price").to_string(), tf("billed {amount}", &[("amount", &billed)])),
        None if go => (billed, t("Go included").to_string(), String::new()),
        None => (billed, t("List price unknown").to_string(), String::new()),
    }
}

/// A candle for opening a session's detail from a card or row (the
/// three-argument form GPUI divs take; pill buttons take two below).
fn open_handler(m: &Shared, id: &str) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    let m = m.clone();
    let id = id.to_string();
    move |_, _, cx| {
        cx.stop_propagation();
        open_session(&m, id.clone(), cx);
    }
}

/// The context side of a session strip: its percentage over the token
/// counts, when the service measured the window.
fn ctx_side(s: &SessionCard, palette: &MandaraPalette) -> Option<(Div, String, String, String)> {
    let ctx = s.ctx.as_ref()?;
    Some((
        state_badge(s, STRIP_SIDE_BADGE_PX, palette),
        t("Context").to_uppercase(),
        panel_fx::percent_text(ctx.frac()).to_string(),
        format!("{} / {}", fmt_compact(ctx.measured), fmt_compact(ctx.limit)),
    ))
}

/// The primary strip for one session: its state eyebrow, ticking elapsed
/// and a pill (the title on the overview, the step or permission ask in
/// detail), the context figure at the right and the wavy context meter
/// inside the strip. Clickable on the overview, where it opens the
/// session's detail.
fn session_strip(s: &SessionCard, now_ms: i64, palette: &MandaraPalette, mono: &SharedString, m: Option<&Shared>, detail: bool) -> (AnyElement, f32) {
    let (fill, ink, pill_fill, pill_ink) = session_strip_colors(s, palette);
    let eyebrow = match s.state {
        SessState::Waiting => t("Permission needed").to_uppercase(),
        SessState::Running => t("Working now").to_uppercase(),
        SessState::Idle => session_headline(s).to_uppercase(),
    };
    let pill_text = if detail || s.state == SessState::Waiting || s.title.is_empty() {
        session_sub(s, now_ms)
    } else {
        s.title.clone()
    };
    let side = ctx_side(s, palette);
    let wave = s.ctx.as_ref().map(|ctx| {
        let trig = (ctx.trigger > 0 && ctx.limit > 0).then(|| ctx.trigger as f32 / ctx.limit as f32);
        let cap_left = if detail {
            tf("{used} of {limit} tokens", &[("used", &fmt_compact(ctx.measured)), ("limit", &fmt_grouped(ctx.limit))])
        } else {
            t("Context window").to_string()
        };
        (ctx.frac(), cap_left, compaction_line(ctx), trig)
    });
    let click = match m {
        Some(m) if !detail => {
            let click_m = m.clone();
            let click_id = s.id.clone();
            Some((
                panel_fx::named_id("ocg-strip", &s.id),
                strip_hover(fill),
                Rc::new(move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| open_session(&click_m, click_id.clone(), cx)) as Rc<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>,
            ))
        }
        _ => None,
    };
    strip_frame(
        eyebrow,
        fmt_clock(elapsed_secs(s, now_ms)),
        pill_text,
        side,
        wave,
        &s.id,
        palette,
        fill,
        ink,
        pill_fill,
        pill_ink,
        mono,
        click,
    )
}

/// The meters-only strip: the tightest limit at poster size — its spend,
/// when it resets, its daily pace at the right and its wavy meter inside.
fn meters_strip(meter: &Meter, row: &Row, now: i64, palette: &MandaraPalette, mono: &SharedString, m: Option<&Shared>) -> (AnyElement, f32) {
    let (fill, ink, pill_fill, pill_ink) = if meter.exhausted {
        let hue = palette.urgent_coral.hue();
        let fill = Color::oklch(STRIP_BAD_L, STRIP_BAD_C, hue);
        let ink = Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_INK_C, hue);
        (fill, ink, ink, fill)
    } else if meter.percent >= WARN_PERCENT {
        let hue = palette.warning_amber.hue();
        let fill = Color::oklch(STRIP_WAIT_L, STRIP_WAIT_C, hue);
        let ink = Color::oklch(STRIP_WAIT_INK_L, STRIP_WAIT_INK_C, hue);
        (fill, ink, ink, fill)
    } else {
        (palette.primary, palette.on_primary, palette.on_primary, palette.primary)
    };
    let pill_text = if row.reset.as_ref().is_empty() {
        kind_name(meter.kind).to_string()
    } else {
        row.reset.to_string()
    };
    let (side_eyebrow, side_big, side_sub) = match headroom_pct(meter, now) {
        Some(pct) => (t("Per day").to_uppercase(), pct, t("Left per day").to_uppercase()),
        None => (
            t("Remaining").to_uppercase(),
            format!("{:.0}%", meter.remaining()),
            t("Of this limit").to_uppercase(),
        ),
    };
    let side = Some((kind_badge(meter.kind, STRIP_SIDE_BADGE_PX, palette), side_eyebrow, side_big, side_sub));
    let click = m.map(|m| {
        let click_m = m.clone();
        (
            panel_fx::named_id("ocg-quota-strip", meter.kind.id()),
            strip_hover(fill),
            Rc::new(move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| open_quota_detail(&click_m, cx)) as Rc<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>,
        )
    });
    strip_frame(
        tf("Tightest limit · {kind}", &[("kind", &kind_label(meter.kind))]).to_uppercase(),
        row.used.to_string(),
        pill_text,
        side,
        Some((meter.fraction(), kind_name(meter.kind).to_string(), String::new(), None)),
        meter.kind.id(),
        palette,
        fill,
        ink,
        pill_fill,
        pill_ink,
        mono,
        click,
    )
}

/// One session as a separated pill button on the overview: state badge,
/// title and its one-line facts, the state word and clock (or context)
/// at the right. Clicking opens its detail.
fn session_pill(s: &SessionCard, now_ms: i64, palette: &MandaraPalette, mono: &SharedString, m: &Shared) -> AnyElement {
    let muted = palette.on_surface_variant;
    let sub: String = match s.state {
        SessState::Running => {
            let cost = s.estimate.unwrap_or(s.billed);
            tf(
                "{sub} · {input} in · {output} out · {cost}",
                &[("sub", &session_sub(s, now_ms)), ("input", &fmt_compact(s.tokens.input)), ("output", &fmt_compact(s.tokens.output)), ("cost", &fmt_money(cost))],
            )
        }
        SessState::Waiting => session_sub(s, now_ms),
        SessState::Idle => match s.outcome.as_deref() {
            Some("succeeded") | Some("failed") => tf("{outcome} · {sub}", &[("outcome", &outcome_word(s.outcome.as_deref().unwrap_or(""))), ("sub", &session_sub(s, now_ms))]),
            _ => session_sub(s, now_ms),
        },
    };
    let (word, word_color, below): (String, Color, String) = match s.state {
        SessState::Waiting => (
            t("Needs you").to_uppercase(),
            readable(palette.warning_amber, palette),
            fmt_clock(elapsed_secs(s, now_ms)),
        ),
        SessState::Running => (
            state_word(s.state).to_uppercase(),
            readable(palette.primary, palette),
            fmt_clock(elapsed_secs(s, now_ms)),
        ),
        SessState::Idle => {
            let word = match s.outcome.as_deref() {
                Some("succeeded") => outcome_word("succeeded"),
                Some("failed") => outcome_word("failed"),
                _ => state_word(s.state),
            };
            let below = match &s.ctx {
                Some(ctx) => tf("{percent} ctx", &[("percent", &panel_fx::percent_text(ctx.frac()).to_string())]),
                None => fmt_compact(s.tokens.input),
            };
            (
                word.to_uppercase(),
                match s.outcome.as_deref() {
                    Some("succeeded") => readable(palette.success_emerald, palette),
                    Some("failed") => readable(palette.urgent_coral, palette),
                    _ => muted,
                },
                below,
            )
        }
    };
    let hover = palette.on_surface.with_alpha(alpha(PILL_HOVER, palette));
    div()
        .id(panel_fx::named_id("ocg-pill", &s.id))
        .h(px(SESS_PILL_H))
        .flex_none()
        .px(px(tokens::SM))
        .pr(px(tokens::MD))
        .rounded(px(GROUP_ROW_RADIUS_PX))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .cursor_pointer()
        .hover(move |st| st.bg(hover.hsla()))
        .on_click(open_handler(m, &s.id))
        .child(state_badge(s, PILL_BADGE_PX, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(LINE_GAP_PX))
                .child(
                    div()
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(text::TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .child(s.title.clone()),
                )
                .child(div().min_w(px(0.0)).truncate().font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(muted.hsla()).child(sub)),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(LINE_GAP_PX))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(tokens::XS))
                        .child(div().size(px(PHASE_DOT_PX)).flex_none().rounded_full().bg(word_color.hsla()))
                        .child(div().font_family(mono.clone()).text_size(px(text::CAPTION)).font_weight(FontWeight::BOLD).text_color(word_color.hsla()).child(word)),
                )
                .child(div().flex_none().font_features(tabular_nums()).text_size(px(text::BODY_S)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(ltr_isolate(&below))),
        )
        .child(icon(dir_icon("chevron-right"), CHEVRON_PX, muted))
        .into_any_element()
}

/// One plan limit as a separated pill row: kind badge, name and its reset
/// and daily headroom, a short wavy meter, and the percentage at the
/// right (coral with its word when the limit refuses). `hero_kind`'s
/// headroom is omitted here when set: the meters strip's side already
/// carries it, and a fact has one home.
fn plan_pill(limit: &Meter, row: &Row, hero_kind: Option<Kind>, mono: &SharedString, palette: &MandaraPalette, m: &Shared) -> AnyElement {
    let tone = tone_of(limit, palette);
    let accent = readable(palette.primary, palette);
    let mut parts: Vec<String> = Vec::new();
    if !row.reset.as_ref().is_empty() {
        parts.push(row.reset.to_string());
    }
    if !limit.exhausted && Some(limit.kind) != hero_kind && let Some(headroom) = headroom_of(row) {
        parts.push(headroom.to_string());
    }
    let sub = parts.join(" · ");
    let hover = palette.on_surface.with_alpha(alpha(PILL_HOVER, palette));
    let click_m = m.clone();
    div()
        .id(panel_fx::named_id("ocg-plan", limit.kind.id()))
        .h(px(PLAN_PILL_H))
        .flex_none()
        .px(px(tokens::SM))
        .pr(px(tokens::MD))
        .rounded(px(GROUP_ROW_RADIUS_PX))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .cursor_pointer()
        .hover(move |st| st.bg(hover.hsla()))
        .on_click(move |_, _, cx| open_quota_detail(&click_m, cx))
        .child(kind_badge(limit.kind, PLAN_BADGE_PX, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(LINE_GAP_PX))
                .child(
                    div()
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(text::TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .child(row.label.clone()),
                )
                .child(div().min_w(px(0.0)).truncate().font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(sub)),
        )
        .child(
            div()
                .w(px(PLAN_WAVE_W))
                .flex_none()
                .child(meter_flow(
                    match limit.kind {
                        Kind::Rolling => "ocg-plan-rolling",
                        Kind::Weekly => "ocg-plan-weekly",
                        Kind::Monthly => "ocg-plan-monthly",
                    },
                    limit.fraction(),
                    PLAN_METER_H,
                    accent,
                    tone,
                    palette,
                )),
        )
        .child(
            div()
                .w(px(PLAN_PCT_W))
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(LINE_GAP_PX))
                .child(
                    div()
                        .font_features(tabular_nums())
                        .text_size(px(text::TITLE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(tone.hsla())
                        .child(ltr_isolate(&row.used)),
                )
                .when(limit.exhausted, |el| {
                    el.child(
                        div()
                            .font_family(mono.clone())
                            .text_size(px(text::CAPTION))
                            .font_weight(FontWeight::BOLD)
                            .text_color(tone.hsla())
                            .child(t("At the limit").to_uppercase()),
                    )
                }),
        )
        .into_any_element()
}

/// An oversized footer pill (Fetch's footer pair): tonal for Refresh.
fn footer_pill(id: &'static str, icon_name: &'static str, label: String, fill: Color, ink: Color, on_click: impl Fn(&mut Window, &mut App) + 'static) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .occlude()
        .h(px(FOOTER_BTN_H))
        .px(px(FOOTER_BTN_PAD))
        .rounded_full()
        .bg(fill.hsla())
        .flex()
        .items_center()
        .gap(px(FOOTER_BTN_GAP))
        .cursor_pointer()
        .child(icon(icon_name, FOOTER_ICON_PX, ink))
        .child(div().text_size(px(FOOTER_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).whitespace_nowrap().child(label))
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// A page footer: the mono hint at the left, the pill pair at the right.
fn footer_row(hint: String, mono: &SharedString, palette: &MandaraPalette, buttons: Vec<AnyElement>) -> AnyElement {
    div()
        .h(px(FOOTER_BTN_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .font_family(mono.clone())
                .text_size(px(FOOTER_HINT_PX))
                .line_height(gpui::relative(FOOTER_HINT_LEADING))
                .text_color(palette.on_surface_variant.hsla())
                .child(crate::bidi::paragraph(hint)),
        )
        .children(buttons)
        .into_any_element()
}

/// A Refresh pill (tonal) for a page footer.
fn refresh_pill(id: &'static str, label: String, m: &Shared, palette: &MandaraPalette) -> AnyElement {
    let m = m.clone();
    footer_pill(id, "refresh", label, palette.surface_container_high, palette.on_surface, move |_, cx| poll(&m, true, cx)).into_any_element()
}

/// A column of page blocks, `BLOCK_GAP` apart, with its exact height.
fn column(blocks: Vec<(AnyElement, f32)>) -> (AnyElement, f32) {
    let h: f32 = blocks.iter().map(|b| b.1).sum::<f32>() + BLOCK_GAP * blocks.len().saturating_sub(1) as f32;
    (
        div().flex().flex_col().gap(px(BLOCK_GAP)).children(blocks.into_iter().map(|b| b.0)).into_any_element(),
        h,
    )
}

/// A session's model as the identity line reads it.
fn model_label(s: &SessionCard) -> String {
    if s.provider_id.is_empty() || s.provider_id == "opencode-go" {
        s.model_id.clone()
    } else {
        format!("{} · {}", s.model_id, s.provider_id)
    }
}

/// A session's detail view, replacing the overview: back pill, identity,
/// the live strip (its context facts live there), the context buckets,
/// usage tiles with the cost tile, and the action pair. Returns the view
/// and its exact height.
fn detail_view(s: &SessionCard, now_ms: i64, palette: &MandaraPalette, mono: &SharedString, m: &Shared) -> (AnyElement, f32) {
    let muted = palette.on_surface_variant;
    let mut blocks: Vec<(f32, AnyElement)> = Vec::new();

    let back_m = m.clone();
    blocks.push((
        DETAIL_TOP_H,
        div()
            .h(px(DETAIL_TOP_H))
            .flex_none()
            .row()
            .items_center()
            .child(pill_button("ocg-back", Some("chevron-left"), t("Sessions"), readable(palette.primary, palette), palette, move |_, cx| close_session(&back_m, cx)))
            .into_any_element(),
    ));

    // Identity: agent and project (the strip owns the state), the title
    // wrapped to three lines at most, and model with its start.
    let started = if s.created_ms > 0 {
        let secs = ((now_ms - s.created_ms).max(0)) / 1000;
        format!(" · {}", tf("started {span} ago", &[("span", &panel_fx::duration_short(secs))]))
    } else {
        String::new()
    };
    let title_lines = (s.title.chars().count().div_ceil(DETAIL_TITLE_CHARS)).clamp(1, DETAIL_TITLE_MAX_LINES);
    let eyebrow = {
        let mut parts: Vec<String> = Vec::new();
        if !s.agent.is_empty() {
            parts.push(s.agent.to_uppercase());
        }
        if !s.project.is_empty() {
            parts.push(s.project.to_uppercase());
        }
        if parts.is_empty() {
            state_word(s.state).to_uppercase()
        } else {
            parts.join(" · ")
        }
    };
    let col_h = EYEBROW_H + SESS_TITLE_H * title_lines as f32 + IDENTITY_SUB_H + LINE_GAP_PX * 2.0;
    let identity_h = DETAIL_BADGE_PX.max(col_h);
    blocks.push((
        identity_h,
        div()
            .h(px(identity_h))
            .flex_none()
            .row()
            .items_center()
            .gap(px(ROW_GAP_X))
            .child(state_badge(s, DETAIL_BADGE_PX, palette))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(div().h(px(EYEBROW_H)).truncate().font_family(mono.clone()).text_size(px(text::CAPTION)).font_weight(FontWeight::BOLD).text_color(muted.hsla()).child(eyebrow))
                    .child(
                        div()
                            .mt(px(LINE_GAP_PX))
                            .text_size(px(SESS_TITLE_PX))
                            .line_height(px(SESS_TITLE_H))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.on_surface.hsla())
                            .child(s.title.clone()),
                    )
                    .child(div().mt(px(LINE_GAP_PX)).h(px(IDENTITY_SUB_H)).truncate().font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(muted.hsla()).child(format!("{}{started}", model_label(s)))),
            )
            .into_any_element(),
    ));

    // The live strip: state, ticking elapsed, its step or permission ask,
    // and the context figure with its wavy meter inside.
    {
        let (el, h) = session_strip(s, now_ms, palette, mono, None, true);
        blocks.push((h, el));
    }

    // Context buckets: the segmented bar and its legend (the window's own
    // figures already live in the strip above).
    if let Some(ctx) = &s.ctx {
        let total: i64 = ctx.buckets.iter().map(|b| b.1).sum();
        if total > 0 {
            let mut inner: Vec<(f32, AnyElement)> = vec![(EYEBROW_H, eyebrow_row(t("Context").to_string(), None, mono, palette).into_any_element())];
            inner.push((
                DETAIL_SEG_H,
                div()
                    .h(px(DETAIL_SEG_H))
                    .flex_none()
                    .row()
                    .gap(px(SEG_GAP))
                    .overflow_hidden()
                    .children(ctx.buckets.iter().enumerate().map(|(i, (_, tokens))| {
                        div()
                            .w(gpui::relative((*tokens as f32 / total as f32).clamp(0.0, 1.0)))
                            .min_w(px(SEG_GAP))
                            .h_full()
                            .rounded_full()
                            .bg(readable(SEG_COLORS[i % SEG_COLORS.len()](palette), palette).hsla())
                            .into_any_element()
                    }))
                    .into_any_element(),
            ));
            // The legend wraps four to a row at natural width: squeezing
            // every bucket into one equal row ellipsizes the names away.
            let indexed: Vec<(usize, &(String, i64))> = ctx.buckets.iter().enumerate().collect();
            let legend_rows: Vec<AnyElement> = indexed
                .chunks(4)
                .map(|chunk| {
                    div()
                        .h(px(DETAIL_LEGEND_H))
                        .flex_none()
                        .row()
                        .items_center()
                        .gap(px(CARD_GAP))
                        .children(chunk.iter().map(|(i, (name, tokens))| {
                            let pct = ((*tokens as f32 / total as f32) * 100.0).round() as i64;
                            div()
                                .flex_none()
                                .row()
                                .items_center()
                                .gap(px(tokens::XS))
                                .child(div().size(px(LEGEND_DOT)).flex_none().rounded_full().bg(readable(SEG_COLORS[i % SEG_COLORS.len()](palette), palette).hsla()))
                                .child(
                                    div()
                                        .flex_none()
                                        .whitespace_nowrap()
                                        .font_features(tabular_nums())
                                        .text_size(px(text::LABEL))
                                        .text_color(muted.hsla())
                                        .child(tf("{name} {pct}%", &[("name", &bucket_name(name)), ("pct", &pct)])),
                                )
                                .into_any_element()
                        }))
                        .into_any_element()
                })
                .collect();
            let legend_h = legend_rows.len() as f32 * DETAIL_LEGEND_H + legend_rows.len().saturating_sub(1) as f32 * CARD_GAP;
            inner.push((
                legend_h,
                div().flex_none().flex().flex_col().gap(px(CARD_GAP)).children(legend_rows).into_any_element(),
            ));
            let inner_h: f32 = inner.iter().map(|(h, _)| *h).sum::<f32>() + (inner.len() - 1) as f32 * CARD_GAP;
            blocks.push((
                inner_h,
                div().flex_none().flex().flex_col().gap(px(CARD_GAP)).children(inner.into_iter().map(|(_, el)| el)).into_any_element(),
            ));
        }
    }

    let tiles: [(String, String); 4] = [
        (t("Tokens in").to_string(), fmt_compact(s.tokens.input)),
        (t("Output").to_string(), fmt_compact(s.tokens.output)),
        (t("Reasoning").to_string(), fmt_compact(s.tokens.reasoning)),
        (t("Cache read").to_string(), fmt_compact(s.tokens.cache_read)),
    ];
    let tile_row = |pair: &[(String, String)]| {
        div()
            .h(px(DETAIL_TILE_H))
            .flex_none()
            .row()
            .gap(px(DETAIL_TILE_GAP))
            .children(pair.iter().map(|(label, value)| {
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .rounded(px(crate::style::radius(tokens::LG)))
                    .bg(palette.surface_container_low.hsla())
                    .p(px(tokens::SM))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(div().truncate().text_size(px(text::LABEL)).text_color(muted.hsla()).child(label.clone()))
                    .child(div().truncate().font_features(tabular_nums()).text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(value.clone()))
                    .into_any_element()
            }))
            .into_any_element()
    };
    let mut usage_inner: Vec<(f32, AnyElement)> = vec![
        (EYEBROW_H, eyebrow_row(t("Usage").to_string(), None, mono, palette).into_any_element()),
        (DETAIL_TILE_H, tile_row(&tiles[0..2])),
        (DETAIL_TILE_H, tile_row(&tiles[2..4])),
    ];
    let (amount, note1, note2) = cost_lines(s);
    usage_inner.push((
        DETAIL_COST_H,
        div()
            .h(px(DETAIL_COST_H))
            .flex_none()
            .rounded(px(crate::style::radius(tokens::LG)))
            .bg(palette.surface_container_high.hsla())
            .px(px(ROW_GAP_X))
            .row()
            .items_center()
            .justify_between()
            .gap(px(CARD_GAP))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(text::LABEL)).text_color(muted.hsla()).child(t("Estimated cost")))
                    .child(div().font_features(tabular_nums()).text_size(px(DETAIL_BIG_PX)).line_height(px(DETAIL_BIG_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(amount)),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(div().text_size(px(text::BODY_S)).text_color(muted.hsla()).child(note1))
                    .when(!note2.is_empty(), |el| el.child(div().font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(muted.hsla()).child(note2))),
            )
            .into_any_element(),
    ));
    let usage_h: f32 = usage_inner.iter().map(|(h, _)| *h).sum::<f32>() + (usage_inner.len() - 1) as f32 * CARD_GAP;
    blocks.push((
        usage_h,
        div().flex_none().flex().flex_col().gap(px(CARD_GAP)).children(usage_inner.into_iter().map(|(_, el)| el)).into_any_element(),
    ));

    // Actions.
    let mut actions: Vec<AnyElement> = Vec::new();
    let primary_tint = readable(palette.primary, palette);
    if s.state == SessState::Waiting {
        actions.push(
            div()
                .flex_1()
                .min_w(px(0.0))
                .font_family(mono.clone())
                .text_size(px(FOOTER_HINT_PX))
                .line_height(gpui::relative(FOOTER_HINT_LEADING))
                .text_color(muted.hsla())
                .child(crate::bidi::paragraph(t("Allow once — “always” stays in the terminal").to_string()))
                .into_any_element(),
        );
        if let Some(perm) = &s.permission {
            let deny_m = m.clone();
            let (sess, req) = (s.id.clone(), perm.id.clone());
            actions.push(
                pill_button("ocg-deny", Some("close"), t("Deny"), readable(palette.urgent_coral, palette), palette, move |_, cx| {
                    run_action(&deny_m, LocalAction::Reply { session: sess.clone(), request: req.clone(), decision: "reject" }, cx)
                })
                .into_any_element(),
            );
            let allow_m = m.clone();
            let (sess, req) = (s.id.clone(), perm.id.clone());
            actions.push(
                pill_button("ocg-allow", Some("check"), t("Allow once"), primary_tint, palette, move |_, cx| {
                    run_action(&allow_m, LocalAction::Reply { session: sess.clone(), request: req.clone(), decision: "once" }, cx)
                })
                .into_any_element(),
            );
        }
    } else {
        if s.state == SessState::Running {
            let stop_m = m.clone();
            let sess = s.id.clone();
            actions.push(
                pill_button("ocg-interrupt", Some("stop"), t("Interrupt"), readable(palette.urgent_coral, palette), palette, move |_, cx| {
                    run_action(&stop_m, LocalAction::Interrupt(sess.clone()), cx)
                })
                .into_any_element(),
            );
        }
        actions.push(div().flex_1().min_w(px(0.0)).into_any_element());
        let copy_id = s.id.clone();
        actions.push(
            pill_button("ocg-copy", Some("copy"), t("Copy session ID"), primary_tint, palette, move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy_id.clone()));
            })
            .into_any_element(),
        );
    }
    if !actions.is_empty() {
        let actions_h = if s.state == SessState::Waiting && s.permission.is_some() { FOOTER_BTN_H } else { DETAIL_ACTION_H };
        blocks.push((
            actions_h,
            div().h(px(actions_h)).flex_none().row().items_center().gap(px(CARD_GAP)).children(actions).into_any_element(),
        ));
    }

    let height: f32 = blocks.iter().map(|(h, _)| *h).sum::<f32>() + (blocks.len() - 1) as f32 * DETAIL_GAP + DETAIL_SLACK;
    (
        div().flex_none().flex().flex_col().gap(px(DETAIL_GAP)).children(blocks.into_iter().map(|(_, el)| el)).into_any_element(),
        height,
    )
}

struct SegItem<T> {
    value: T,
    label: String,
    icon: Option<&'static str>,
}

/// A connected M3E pill group: each option is a spring-blended pill on a
/// tonal track, keyboard-activatable like the other panel controls.
fn pill_tabs<T: Copy + PartialEq + 'static>(
    id: &'static str,
    items: Vec<SegItem<T>>,
    current: T,
    palette: &MandaraPalette,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let on_pick: Rc<dyn Fn(T, &mut Window, &mut App)> = Rc::new(on_pick);
    let active_fill = palette.primary_container;
    let active_ink = readable(palette.primary, palette);
    let idle_ink = palette.on_surface_variant;
    let hover_bg = palette.on_surface.with_alpha(alpha(PILL_HOVER, palette));
    let count = items.len().max(1) as f32;
    let selected = items.iter().position(|item| item.value == current).unwrap_or(0) as f32;
    let share = 1.0 / count;
    let indicator = crate::components::motion::spring(
        div().absolute().top_0().bottom_0().rounded_full().bg(active_fill.hsla()),
        panel_fx::named_id("ocg-tab-indicator", id),
        selected,
        crate::components::motion::Feel::FastSpatial,
        move |el, position| {
            let offset = (position / count).clamp(0.0, (1.0 - share).max(0.0));
            el.left(gpui::relative(offset)).w(gpui::relative(share))
        },
    );
    let segments: Vec<AnyElement> = items
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let active = item.value == current;
            let value = item.value;
            let label = item.label;
            let glyph = item.icon;
            let click = on_pick.clone();
            let palette_for_click = palette.clone();
            let base = div()
                .id((id, i))
                .flex_1()
                .h_full()
                .px(px(TAB_PAD_X_PX))
                .rounded_full()
                .row()
                .items_center()
                .justify_center()
                .gap(px(TAB_ICON_GAP_PX))
                .text_size(px(TAB_TEXT_PX))
                .font_weight(FontWeight::MEDIUM);
            crate::components::motion::spring(base, (id, i), if active { 1.0 } else { 0.0 }, crate::components::motion::Feel::FastSpatial, move |el, progress| {
                let ink = idle_ink.mix(active_ink, progress.clamp(0.0, 1.0));
                let el = el
                    .text_color(ink.hsla())
                    .cursor_pointer()
                    .when(!active, |el| el.hover(move |style| style.bg(hover_bg.hsla())))
                    .when_some(glyph, |el, glyph| el.child(icon(glyph, TAB_ICON_PX, ink)))
                    .child(label);
                let click = click.clone();
                super::panel_fx::controls::action(el, &palette_for_click, Rc::new(move |window, cx| click(value, window, cx)))
            })
            .into_any_element()
        })
        .collect();
    div()
        .h(px(TAB_H))
        .w_full()
        .flex_none()
        .p(px(TAB_INSET_PX))
        .rounded_full()
        .bg(palette.surface_container_high.hsla())
        .child(
            div()
                .relative()
                .w_full()
                .h(px(TAB_H - TAB_INSET_PX * 2.0))
                .child(indicator)
                .child(div().size_full().row().items_center().children(segments)),
        )
        .into_any_element()
}

fn tab_bar(m: &Shared, current: Tab, palette: &MandaraPalette) -> AnyElement {
    let items = vec![
        SegItem { value: Tab::Sessions, label: t("Sessions").to_string(), icon: Some("terminal") },
        SegItem { value: Tab::Quota, label: t("Quota").to_string(), icon: Some("gauge") },
    ];
    let pick_m = m.clone();
    pill_tabs("ocg-tabs", items, current, palette, move |tab, _, cx| {
        {
            let mut mb = pick_m.borrow_mut();
            if mb.tab != tab {
                let old = mb.tab;
                mb.tab = tab;
                mb.tab_dir = if tab.index() > old.index() { 1.0 } else { -1.0 };
                if !mb.tab_slide.is_animating() && !mb.tab_fade.is_animating() {
                    mb.tab_slide.snap_to(0.0);
                    mb.tab_fade.snap_to(0.0);
                }
                mb.tab_slide.set_target(1.0);
                mb.tab_fade.set_target(1.0);
                mb.tab_clock.idle();
                mb.open_session = None;
                mb.open_quota = false;
            }
        }
        let views = pick_m.borrow().views.clone();
        views.notify(cx);
    })
}

fn range_bar(m: &Shared, current: UsageRange, palette: &MandaraPalette) -> AnyElement {
    let items = UsageRange::ALL.into_iter().map(|range| SegItem { value: range, label: range.label().to_string(), icon: None }).collect();
    let pick_m = m.clone();
    pill_tabs("ocg-range", items, current, palette, move |range, _, cx| {
        {
            let mut mb = pick_m.borrow_mut();
            mb.usage_range = range;
        }
        let views = pick_m.borrow().views.clone();
        views.notify(cx);
    })
}

/// One session poster overview's blocks (either the live sessions or the
/// quiet empty state).
fn sessions_overview_blocks(mb: &Model, now_ms: i64, palette: &MandaraPalette, mono: &SharedString, m: &Shared) -> Vec<(AnyElement, f32)> {
    let mut blocks: Vec<(AnyElement, f32)> = Vec::new();
    if !mb.sessions.is_empty() {
        blocks.push(sessions_giant(mb, mono, palette));
        let spotlight = spotlight_index(&mb.sessions);
        if let Some(i) = spotlight {
            blocks.push(session_strip(&mb.sessions[i], now_ms, palette, mono, Some(m), false));
        }
        let listed: Vec<usize> = (0..mb.sessions.len()).filter(|i| Some(*i) != spotlight).collect();
        if !listed.is_empty() {
            blocks.push((eyebrow_row(t("Sessions").to_string(), None, mono, palette).into_any_element(), EYEBROW_H));
            let pills: Vec<AnyElement> = listed.iter().map(|&i| session_pill(&mb.sessions[i], now_ms, palette, mono, m)).collect();
            let total = grouped_h(listed.len(), SESS_PILL_H);
            let shown = total.min(SESS_LIST_MAX_H);
            let fill = crate::shell::frame_color(palette);
            let list = div()
                .relative()
                .h(px(shown))
                .flex_none()
                .child(div().id("ocg-sessions").size_full().overflow_y_scroll().flex().flex_col().child(grouped_rows(pills, palette)))
                .when(total > SESS_LIST_MAX_H + SIZE_EPSILON_PX, |el| {
                    el.child(div().absolute().left_0().right_0().bottom_0().h(px(LIST_FADE_PX)).bg(oklab_gradient(ANGLE_DOWN_DEG, fill.with_alpha(0.0), fill)))
                })
                .into_any_element();
            blocks.push((list, shown));
        }
        blocks.push((
            footer_row(
                t("Click a session — or the strip — for its detail").to_string(),
                mono,
                palette,
                vec![refresh_pill("ocg-foot-refresh", t("Refresh").to_string(), m, palette)],
            ),
            FOOTER_BTN_H,
        ));
    } else {
        let card = tonal_card(palette.surface_container_low, palette)
            .h(px(EMPTY_H))
            .flex_none()
            .child(empty_state("terminal", t("No sessions running"), t("Sessions appear here while OpenCode runs locally"), EMPTY_H, palette));
        blocks.push((card.into_any_element(), EMPTY_H));
    }
    blocks
}

/// The quota poster's blocks: the same giant word, strip and limit rows as
/// before, now the Quota tab's own page.
fn quota_overview_blocks(mb: &Model, now: i64, palette: &MandaraPalette, mono: &SharedString, m: &Shared) -> Vec<(AnyElement, f32)> {
    let mut blocks: Vec<(AnyElement, f32)> = Vec::new();
    if !mb.meters.is_empty() {
        let hero = hero_index(&mb.meters).unwrap_or(0);
        let pairs: Vec<(&Meter, &Row)> = mb.meters.iter().zip(&mb.rows).collect();
        let (hero_limit, hero_row) = pairs[hero];
        blocks.push(meters_giant(mb, mono, palette));
        blocks.push(meters_strip(hero_limit, hero_row, now, palette, mono, Some(m)));
        blocks.push((eyebrow_row(t("All limits").to_string(), None, mono, palette).into_any_element(), EYEBROW_H));
        let plan: Vec<AnyElement> = pairs.iter().map(|(limit, row)| plan_pill(limit, row, Some(hero_limit.kind), mono, palette, m)).collect();
        blocks.push((grouped_rows(plan, palette).into_any_element(), grouped_h(mb.meters.len(), PLAN_PILL_H)));
        blocks.push((
            footer_row(
                t("Click a limit for usage details").to_string(),
                mono,
                palette,
                vec![refresh_pill("ocg-foot-refresh", t("Refresh").to_string(), m, palette)],
            ),
            FOOTER_BTN_H,
        ));
    } else {
        let (glyph, title, hint) = if mb.needs_key {
            ("key", t("Add your OpenCode Go key"), t("Studio → Plugins → OpenCode Go"))
        } else if mb.error.is_some() {
            ("alert", t("The meters couldn't be read"), t("Press Refresh to try again"))
        } else {
            ("gauge", t("Reading your plan…"), t("The meters fill in as soon as opencode.ai answers"))
        };
        let card = tonal_card(palette.surface_container_low, palette).h(px(EMPTY_H)).flex_none().child(empty_state(glyph, title, hint, EMPTY_H, palette));
        blocks.push((card.into_any_element(), EMPTY_H));
    }
    blocks
}

/// A row of usage stat tiles (two per row at the panel width).
fn usage_tile_row(pairs: &[(String, String)], palette: &MandaraPalette) -> AnyElement {
    let muted = palette.on_surface_variant;
    div()
        .h(px(DETAIL_TILE_H))
        .flex_none()
        .row()
        .gap(px(DETAIL_TILE_GAP))
        .children(pairs.iter().map(|(label, value)| {
            div()
                .flex_1()
                .min_w(px(0.0))
                .rounded(px(crate::style::radius(tokens::LG)))
                .bg(palette.surface_container_low.hsla())
                .p(px(tokens::SM))
                .flex()
                .flex_col()
                .justify_center()
                .child(div().truncate().text_size(px(text::LABEL)).text_color(muted.hsla()).child(label.clone()))
                .child(div().truncate().font_features(tabular_nums()).text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(value.clone()))
                .into_any_element()
        }))
        .into_any_element()
}

/// The usage report's token mix: a segmented bar and its wrapped legend.
fn usage_tokens_block(tokens: &Tokens, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let entries: Vec<(String, i64)> = vec![
        (t("Input").to_string(), tokens.input),
        (t("Cache read").to_string(), tokens.cache_read),
        (t("Output").to_string(), tokens.output),
        (t("Reasoning").to_string(), tokens.reasoning),
        (t("Cache write").to_string(), tokens.cache_write),
    ]
    .into_iter()
    .filter(|(_, amount)| *amount > 0)
    .collect();
    let total = tokens.processed();
    let mut inner: Vec<(AnyElement, f32)> = vec![(eyebrow_row(t("Tokens by type").to_string(), None, mono, palette).into_any_element(), EYEBROW_H)];
    if total > 0 && !entries.is_empty() {
        inner.push((
            div()
                .h(px(DETAIL_SEG_H))
                .flex_none()
                .row()
                .gap(px(SEG_GAP))
                .overflow_hidden()
                .children(entries.iter().enumerate().map(|(i, (_, amount))| {
                    div()
                        .w(gpui::relative((*amount as f32 / total as f32).clamp(0.0, 1.0)))
                        .min_w(px(SEG_GAP))
                        .h_full()
                        .rounded_full()
                        .bg(readable(SEG_COLORS[i % SEG_COLORS.len()](palette), palette).hsla())
                        .into_any_element()
                }))
                .into_any_element(),
            DETAIL_SEG_H,
        ));
        let indexed: Vec<(usize, &(String, i64))> = entries.iter().enumerate().collect();
        let legend_rows: Vec<AnyElement> = indexed
            .chunks(4)
            .map(|chunk| {
                div()
                    .h(px(DETAIL_LEGEND_H))
                    .flex_none()
                    .row()
                    .items_center()
                    .gap(px(CARD_GAP))
                    .children(chunk.iter().map(|(i, (name, amount))| {
                        let pct = ((*amount as f32 / total as f32) * 100.0).round() as i64;
                        div()
                            .flex_none()
                            .row()
                            .items_center()
                            .gap(px(tokens::XS))
                            .child(div().size(px(LEGEND_DOT)).flex_none().rounded_full().bg(readable(SEG_COLORS[i % SEG_COLORS.len()](palette), palette).hsla()))
                            .child(
                                div()
                                    .flex_none()
                                    .whitespace_nowrap()
                                    .font_features(tabular_nums())
                                    .text_size(px(text::LABEL))
                                    .text_color(palette.on_surface_variant.hsla())
                                    .child(tf("{name} {pct}%", &[("name", name), ("pct", &pct)])),
                            )
                            .into_any_element()
                    }))
                    .into_any_element()
            })
            .collect();
        let legend_h = legend_rows.len() as f32 * DETAIL_LEGEND_H + legend_rows.len().saturating_sub(1) as f32 * CARD_GAP;
        inner.push((div().flex_none().flex().flex_col().gap(px(CARD_GAP)).children(legend_rows).into_any_element(), legend_h));
    } else {
        inner.push((div().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(t("No usage in this range").to_string()).into_any_element(), DETAIL_LEGEND_H));
    }
    let h: f32 = inner.iter().map(|(_, h)| *h).sum::<f32>() + CARD_GAP * inner.len().saturating_sub(1) as f32;
    let el = div().flex().flex_col().gap(px(CARD_GAP)).children(inner.into_iter().map(|(el, _)| el)).into_any_element();
    (el, h)
}

fn usage_model_row(model: &UsageModel, prices: &PriceMap, palette: &MandaraPalette) -> AnyElement {
    let tokens = model.tokens.processed();
    let (value, free) = usage_model_value(model, prices);
    let value_text = if free {
        t("Free").to_string()
    } else if let Some(value) = value {
        fmt_money(value)
    } else {
        t("Unpriced").to_string()
    };
    let sub = tf("{steps} steps · {percent}% cache hit", &[("steps", &model.steps), ("percent", &format!("{:.1}", model.tokens.cache_hit()))]);
    div()
        .h(px(USAGE_MODEL_ROW_H))
        .flex_none()
        .px(px(tokens::SM))
        .pr(px(tokens::MD))
        .rounded(px(GROUP_ROW_RADIUS_PX))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(badge_in_fit(USAGE_BADGE_FIT, kind_pastel(Kind::Rolling, palette), "cpu", USAGE_MODEL_BADGE_PX))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(LINE_GAP_PX))
                .child(div().min_w(px(0.0)).truncate().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(usage_model_label(model)))
                .child(div().min_w(px(0.0)).truncate().font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(sub)),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(LINE_GAP_PX))
                .child(div().font_features(tabular_nums()).text_size(px(text::TITLE)).font_weight(FontWeight::BOLD).text_color(palette.on_surface.hsla()).child(ltr_isolate(&fmt_compact(tokens))))
                .child(div().font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(value_text)),
        )
        .into_any_element()
}

fn usage_tool_row(tool: &UsageTool, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
    let rate = if tool.calls > 0 { tool.succeeded as f32 / tool.calls as f32 * 100.0 } else { 0.0 };
    let ok_color = if rate >= 99.0 {
        readable(palette.success_emerald, palette)
    } else if rate >= 90.0 {
        readable(palette.warning_amber, palette)
    } else {
        readable(palette.urgent_coral, palette)
    };
    div()
        .h(px(USAGE_TOOL_ROW_H))
        .flex_none()
        .px(px(tokens::SM))
        .pr(px(tokens::MD))
        .rounded(px(GROUP_ROW_RADIUS_PX))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::TITLE)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(tool.name.clone()))
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(LINE_GAP_PX))
                .child(div().font_family(mono.clone()).font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(ltr_isolate(&fmt_grouped(tool.calls))))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(tokens::XS))
                        .child(icon("check", USAGE_TOOL_ICON_PX, ok_color))
                        .child(div().font_features(tabular_nums()).text_size(px(text::CAPTION)).text_color(ok_color.hsla()).child(format!("{rate:.1}%"))),
                ),
        )
        .into_any_element()
}

fn usage_activity_chart(report: &UsageReport, palette: &MandaraPalette) -> AnyElement {
    let max = report.activity.iter().map(|day| day.steps).max().unwrap_or(0).max(1);
    let inner_h = USAGE_ACTIVITY_H - USAGE_ACTIVITY_PAD_PX * 2.0;
    let accent = readable(palette.primary, palette);
    let bars = report.activity.iter().map(move |day| {
        let frac = (day.steps as f32 / max as f32).clamp(0.0, 1.0);
        let h = (frac * inner_h).max(USAGE_ACTIVITY_MIN_PX);
        div()
            .flex_1()
            .min_w(px(USAGE_ACTIVITY_MIN_PX))
            .h(px(h))
            .rounded(px(USAGE_ACTIVITY_RADIUS_PX))
            .bg(accent.with_alpha(0.35 + 0.65 * frac).hsla())
            .into_any_element()
    });
    div()
        .h(px(USAGE_ACTIVITY_H))
        .w_full()
        .flex_none()
        .p(px(USAGE_ACTIVITY_PAD_PX))
        .rounded(px(crate::style::radius(USAGE_BAR_RADIUS_PX)))
        .bg(palette.surface_container_low.hsla())
        .row()
        .items_end()
        .gap(px(USAGE_ACTIVITY_GAP_PX))
        .children(bars)
        .into_any_element()
}

fn quota_limit_detail_row(limit: &Meter, row: &Row, now: i64, mono: &SharedString, palette: &MandaraPalette) -> AnyElement {
    let tone = tone_of(limit, palette);
    let accent = readable(palette.primary, palette);
    let pace = window_pace(limit, now);
    let mut parts: Vec<String> = Vec::new();
    if !row.reset.as_ref().is_empty() {
        parts.push(row.reset.to_string());
    }
    if !limit.exhausted && let Some(headroom) = headroom_of(row) {
        parts.push(headroom.to_string());
    }
    if let Some(pace) = &pace {
        parts.push(pace.pace.label().to_string());
    }
    let sub = parts.join(" · ");
    let runout = pace.and_then(|pace| pace.runs_out_in).map(|secs| tf("Runs out in {span}", &[("span", &panel_fx::duration_short(secs))]));
    div()
        .h(px(USAGE_LIMIT_PILL_H))
        .flex_none()
        .px(px(tokens::SM))
        .pr(px(tokens::MD))
        .rounded(px(GROUP_ROW_RADIUS_PX))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(kind_badge(limit.kind, PLAN_BADGE_PX, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(LINE_GAP_PX))
                .child(div().truncate().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(row.label.clone()))
                .when(!sub.is_empty(), |el| {
                    el.child(div().truncate().font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(sub))
                })
                .when_some(runout, |el, text| el.child(div().truncate().font_family(mono.clone()).text_size(px(text::CAPTION)).font_weight(FontWeight::BOLD).text_color(tone.hsla()).child(text))),
        )
        .child(div().w(px(USAGE_LIMIT_WAVE_W)).flex_none().child(meter_flow(panel_fx::named_id("ocg-usage-limit", limit.kind.id()), limit.fraction(), PLAN_METER_H, accent, tone, palette)))
        .child(
            div()
                .w(px(USAGE_LIMIT_PCT_W))
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(LINE_GAP_PX))
                .child(div().font_features(tabular_nums()).text_size(px(text::TITLE)).font_weight(FontWeight::BOLD).text_color(tone.hsla()).child(ltr_isolate(&row.used)))
                .when(limit.exhausted, |el| el.child(div().font_family(mono.clone()).text_size(px(text::CAPTION)).font_weight(FontWeight::BOLD).text_color(tone.hsla()).child(t("At the limit").to_uppercase()))),
        )
        .into_any_element()
}

/// The quota usage report page: local usage rolled up across the selected
/// range, with the limit pace for the plan and per-model/tool detail,
/// scrolling inside the panel when it runs taller than the viewport.
fn quota_detail_view(mb: &Model, now: i64, palette: &MandaraPalette, mono: &SharedString, m: &Shared) -> (AnyElement, f32) {
    let mut blocks: Vec<(AnyElement, f32)> = Vec::new();
    let back_m = m.clone();
    let refresh_m = m.clone();
    blocks.push((
        div()
            .h(px(DETAIL_TOP_H))
            .flex_none()
            .row()
            .items_center()
            .justify_between()
            .child(pill_button("ocg-quota-back", Some(dir_icon("chevron-left")), t("Quota"), readable(palette.primary, palette), palette, move |_, cx| close_quota_detail(&back_m, cx)))
            .child(icon_button("ocg-usage-refresh", "refresh", REFRESH_BTN_PX, palette.on_surface_variant, Some(palette.surface_container_high), move |_, cx| refresh_all(&refresh_m, cx)))
            .into_any_element(),
        DETAIL_TOP_H,
    ));
    blocks.push((range_bar(m, mb.usage_range, palette), TAB_H));

    let slot = &mb.usage[mb.usage_range.index()];
    let mut body: Vec<(AnyElement, f32)> = Vec::new();
    match slot.report.as_ref() {
        Some(report) => {
            let total = report.tokens.processed();
            let hit = report.tokens.cache_hit();
            let sessions_steps = tf("{sessions} sessions · {steps} steps", &[("sessions", &report.sessions), ("steps", &fmt_grouped(report.steps))]);
            let hit_line = tf("{percent}% cache hit", &[("percent", &format!("{hit:.1}"))]);
            body.push(giant_block(
                t("This computer").to_string(),
                report.range.label().to_uppercase(),
                t("Usage").to_string(),
                fmt_compact(total),
                false,
                false,
                sessions_steps,
                hit_line,
                mono,
                palette,
            ));

            let (value, savings, priced) = usage_priced_totals(report, &mb.prices);
            let value_text = if priced { fmt_money(value) } else { "—".to_string() };
            let savings_text = if priced { fmt_money(savings) } else { "—".to_string() };
            let tiles: [(String, String); 4] = [
                (t("Value at list price").to_string(), value_text),
                (t("Cache savings").to_string(), savings_text),
                (t("Cache hit rate").to_string(), format!("{hit:.1}%")),
                (t("Sessions").to_string(), fmt_grouped(report.sessions)),
            ];
            let tiles_h = DETAIL_TILE_H * 2.0 + DETAIL_TILE_GAP;
            body.push((
                div()
                    .flex()
                    .flex_col()
                    .gap(px(DETAIL_TILE_GAP))
                    .child(usage_tile_row(&tiles[0..2], palette))
                    .child(usage_tile_row(&tiles[2..4], palette))
                    .into_any_element(),
                tiles_h,
            ));

            let (mix_el, mix_h) = usage_tokens_block(&report.tokens, palette, mono);
            body.push((mix_el, mix_h));

            if !mb.meters.is_empty() {
                body.push((eyebrow_row(t("Plan").to_string(), Some(format!("{:02}", mb.meters.len())), mono, palette).into_any_element(), EYEBROW_H));
                let rows: Vec<AnyElement> = mb.meters.iter().zip(&mb.rows).map(|(limit, row)| quota_limit_detail_row(limit, row, now, mono, palette)).collect();
                let card_h = GROUP_PAD_PX * 2.0 + USAGE_LIMIT_PILL_H * mb.meters.len() as f32;
                body.push((grouped_rows(rows, palette).into_any_element(), card_h));
            }

            if report.activity.iter().any(|day| day.steps > 0) {
                body.push((eyebrow_row(t("Activity").to_string(), None, mono, palette).into_any_element(), EYEBROW_H));
                body.push((usage_activity_chart(report, palette), USAGE_ACTIVITY_H));
            }

            if !report.models.is_empty() {
                let shown = report.models.len().min(USAGE_MODEL_MAX);
                body.push((eyebrow_row(t("Models").to_string(), Some(format!("{shown:02} / {:02}", report.models.len())), mono, palette).into_any_element(), EYEBROW_H));
                let rows: Vec<AnyElement> = report.models.iter().take(shown).map(|model| usage_model_row(model, &mb.prices, palette)).collect();
                let card_h = GROUP_PAD_PX * 2.0 + USAGE_MODEL_ROW_H * shown as f32;
                body.push((grouped_rows(rows, palette).into_any_element(), card_h));
            }

            if !report.tools.is_empty() {
                let shown = report.tools.len().min(USAGE_TOOL_MAX);
                let fig = tf("{calls} calls", &[("calls", &fmt_grouped(report.tool_calls))]);
                body.push((eyebrow_row(t("Tools").to_string(), Some(fig), mono, palette).into_any_element(), EYEBROW_H));
                let rows: Vec<AnyElement> = report.tools.iter().take(shown).map(|tool| usage_tool_row(tool, palette, mono)).collect();
                let card_h = GROUP_PAD_PX * 2.0 + USAGE_TOOL_ROW_H * shown as f32;
                body.push((grouped_rows(rows, palette).into_any_element(), card_h));
            }
        }
        None => {
            let (glyph, title, hint) = if let Some(error) = &slot.error {
                ("alert", error.clone(), t("Press Refresh to try again").to_string())
            } else {
                ("gauge", t("Checking…").to_string(), t("Reading your plan…").to_string())
            };
            let card = tonal_card(palette.surface_container_low, palette)
                .h(px(EMPTY_H))
                .flex_none()
                .child(empty_state(glyph, title, hint, EMPTY_H, palette));
            body.push((card.into_any_element(), EMPTY_H));
        }
    }
    let (body_el, body_h) = column(body);
    let shown_h = body_h.min(QUOTA_DETAIL_MAX_H);
    let body_el = if body_h > QUOTA_DETAIL_MAX_H + SIZE_EPSILON_PX {
        let fill = crate::shell::frame_color(palette);
        div()
            .relative()
            .h(px(shown_h))
            .flex_none()
            .child(div().id("ocg-usage-scroll").size_full().overflow_y_scroll().child(div().w_full().child(body_el)))
            .child(div().absolute().left_0().right_0().bottom_0().h(px(LIST_FADE_PX)).bg(oklab_gradient(ANGLE_DOWN_DEG, fill.with_alpha(0.0), fill)))
            .into_any_element()
    } else {
        body_el
    };
    blocks.push((body_el, shown_h));
    let height: f32 = blocks.iter().map(|(_, h)| *h).sum::<f32>() + (blocks.len() - 1) as f32 * DETAIL_GAP + DETAIL_SLACK;
    (
        div().flex_none().flex().flex_col().gap(px(DETAIL_GAP)).children(blocks.into_iter().map(|(el, _)| el)).into_any_element(),
        height,
    )
}

/// A quiet card above the content: why the last poll failed.
fn note(message: String, palette: &MandaraPalette) -> AnyElement {
    let tint = readable(palette.urgent_coral, palette);
    tonal_card(palette.surface_container_low, palette)
        .h(px(NOTE_H))
        .flex_none()
        .px(px(CARD_PAD))
        .row()
        .items_center()
        .gap(px(NOTE_GAP))
        .child(seat("alert", NOTE_SEAT, palette.surface_container_high, tint))
        .child(div().flex_1().min_w(px(0.0)).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(message))
        .into_any_element()
}

/// The panel header: a pastel arch badge, the mono eyebrow over the
/// supporting line (source and check age; the counts live in the giant
/// word), and the refresh action.
fn panel_header(subtitle: String, refresh: AnyElement, palette: &MandaraPalette, mono: &SharedString) -> Div {
    div()
        .h(px(HEADER_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(HEADER_GAP_PX))
        .child(shape_badge("gauge", HEADER_BADGE_PX, BADGE_APP, 0, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(t("OpenCode Go").to_uppercase()),
                )
                .child(
                    div()
                        .text_size(px(HEADER_TITLE_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .whitespace_nowrap()
                        .truncate()
                        .text_color(palette.on_surface.hsla())
                        .child(subtitle),
                ),
        )
        .child(refresh)
}

struct View {
    p: PanelCx,
    m: Shared,
    size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>,
}

impl View {
    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        let m = &self.m;
        keep_alive(m, window, cx);
        let reduced = cx.reduce_motion()
            || crate::state::config(cx).read(cx).snapshot().motion.reduced(mandara_core::spring::system_reduced_motion());
        if self.p.progress() > 0.0 {
            let (fresh, needs_key, local_stale) = {
                let mb = m.borrow();
                (
                    mb.checked_at.is_some_and(|at| at.elapsed() < PANEL_FRESH),
                    mb.needs_key,
                    mb.source_local && mb.error.is_none() && mb.checked_at.is_none_or(|at| at.elapsed() > PANEL_FRESH / 4),
                )
            };
            // Opening the panel asks for current numbers, and for a key
            // saved in Studio since the last check; a panel that is already
            // current costs no request. Refresh asks for them now. While
            // open, local sessions re-poll a few times a minute so their
            // state stays live; the cached snapshot keeps the panel
            // filled (never a loading state) in between.
            let first = !std::mem::replace(&mut m.borrow_mut().opened, true);
            poll(m, first && (!fresh || needs_key), cx);
            if local_stale {
                poll(m, true, cx);
            }
            // Warm the current range while the Quota surface is showing so
            // the first click on a limit usually lands on a ready report.
            if m.borrow().open_quota || m.borrow().tab == Tab::Quota {
                ensure_usage(m, cx);
            }
            let watch = m.borrow().close_watch.clone();
            if !watch.get() {
                let closed = m.clone();
                super::processes::on_panel_close(&self.p, &watch, cx, move |_| {
                    let mut mb = closed.borrow_mut();
                    mb.opened = false;
                    mb.open_session = None;
                    mb.open_quota = false;
                    mb.tab_slide.snap_to(1.0);
                    mb.tab_fade.snap_to(1.0);
                    mb.tab_clock.idle();
                    mb.nav_at = None;
                });
            }
            let tab_animating = {
                let mut mb = m.borrow_mut();
                if reduced {
                    mb.tab_slide.snap_to(1.0);
                    mb.tab_fade.snap_to(1.0);
                    mb.tab_clock.idle();
                    false
                } else if mb.tab_slide.is_animating() || mb.tab_fade.is_animating() {
                    let dt = mb.tab_clock.tick(Instant::now());
                    let moving = mb.tab_slide.step(dt) | mb.tab_fade.step(dt);
                    if !moving {
                        mb.tab_clock.idle();
                    }
                    moving
                } else {
                    false
                }
            };
            if tab_animating {
                window.request_animation_frame();
            }
            let (live, animating) = {
                let mb = m.borrow();
                (
                    mb.sessions.iter().any(|s| s.state != SessState::Idle),
                    !reduced && mb.nav_at.is_some_and(|at| at.elapsed() < nav_dur()),
                )
            };
            redraw_in(if animating { live_tick() / 60 } else if live { live_tick() } else { PANEL_TICK }, window, cx);
        }
        let now = now_unix();
        let now_ms = now * 1000;
        // The label cache follows the tick, not the frame rate.
        {
            let mut mb = m.borrow_mut();
            mb.rows(now);
        }
        let mb = m.borrow();
        let checked_secs = mb.checked_at.map(|at| at.elapsed().as_secs() as i64);
        let checked = checked_secs.map(|secs| tf("checked {span} ago", &[("span", &panel_fx::duration_short(secs))]));
        let subtitle = if mb.needs_key {
            t("Add your key in Studio").to_string()
        } else if mb.checked_at.is_none() || (mb.polling && mb.meters.is_empty() && mb.sessions.is_empty()) {
            t("Checking…").to_string()
        } else if mb.source_local {
            tf("Local service · {checked}", &[("checked", &checked.clone().unwrap_or_default())])
        } else {
            tf("Plan meters · {checked}", &[("checked", &checked.clone().unwrap_or_default())])
        };
        let error = mb.error.clone();
        let refresh = {
            let m = m.clone();
            icon_button("opencode-go-refresh", "refresh", REFRESH_BTN_PX, palette.on_surface_variant, Some(palette.surface_container_high), move |_, cx| poll(&m, true, cx))
                .into_any_element()
        };
        let mono = fonts(cx).mono;
        let head = panel_header(subtitle, refresh, palette, &mono);
        let (content, content_h, is_detail) = if let Some(card) = mb.open() {
            // A session's detail replaces the overview wholesale.
            let (el, h) = detail_view(card, now_ms, palette, &mono, m);
            (el, h, true)
        } else if mb.open_quota {
            // The quota usage report replaces the overview wholesale.
            let (el, h) = quota_detail_view(&mb, now, palette, &mono, m);
            (el, h, true)
        } else {
            let tabs = tab_bar(m, mb.tab, palette);
            let blocks = match mb.tab {
                Tab::Sessions => sessions_overview_blocks(&mb, now_ms, palette, &mono, m),
                Tab::Quota => quota_overview_blocks(&mb, now, palette, &mono, m),
            };
            let (tab_el, tab_h) = column(blocks);
            let tab_dx = (1.0 - mb.tab_slide.value()) * TAB_TRAVEL_PX * mb.tab_dir;
            let tab_opacity = mb.tab_fade.value().clamp(0.0, 1.0);
            let content = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(GAP))
                .child(tabs)
                .child(nav_wrap(tab_el, tab_dx, tab_opacity))
                .into_any_element();
            (content, TAB_H + GAP + tab_h, false)
        };
                // A note only fits a panel that has cards to sit above, and never
        // crowds a session's detail.
        let message = (!is_detail && (!mb.meters.is_empty() || !mb.sessions.is_empty())).then_some(error).flatten();
        // The swap transition: the incoming body slides in from the
        // direction it was opened from, fading as it settles.
        let (nav_dx, nav_opacity) = if reduced {
            (0.0, 1.0)
        } else if let Some(at) = mb.nav_at {
            let t = (at.elapsed().as_secs_f32() / nav_dur().as_secs_f32()).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            let dir = if mb.nav_to_detail { 1.0 } else { -1.0 };
            ((1.0 - eased) * NAV_TRAVEL_PX * dir, eased)
        } else {
            (0.0, 1.0)
        };
        drop(mb);
        let note_h = message.as_ref().map_or(0.0, |_| NOTE_H + GAP);
        let height = if is_detail { PAD * 2.0 + content_h } else { PAD * 2.0 + HEADER_H + GAP + content_h + note_h };
        if (f32::from(self.size_cell.get().height) - height).abs() > SIZE_EPSILON_PX {
            self.size_cell.set(size(px(PANEL_W), px(height)));
            m.borrow_mut().panel_h = Some(height);
        }
        let p = &self.p;
        let body: AnyElement = if is_detail {
            reveal(p, 0, content)
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(GAP))
                .child(reveal(p, 0, head))
                .when_some(message, |el, line| el.child(reveal(p, 1, note(line, palette))))
                .child(reveal(p, 2, content))
                .into_any_element()
        };
        div().size_full().p(px(PAD)).child(nav_wrap(body, nav_dx, nav_opacity)).into_any_element()
    }
}

/// The chip: the plan's glyph and the reading of the chosen limit, in the
/// colour that limit has earned. Until an answer arrives it is the glyph
/// alone — and a failed poll keeps the last reading rather than inventing a
/// number, with the glyph amber to say the answer is old.
fn chip(m: &Shared, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    keep_alive(m, window, cx);
    // A settings change (the limit to report, the interval) is noticed here.
    poll(m, false, cx);
    let s = live_settings(cx);
    let mb = m.borrow();
    let muted = palette.on_surface.with_alpha(CHIP_MUTED_ALPHA);
    // A failed poll is worth a colour; nothing to report yet is not.
    let ink = if mb.error.is_some() { readable(palette.warning_amber, palette) } else if mb.meters.is_empty() { muted } else { palette.on_surface };
    let glyph = icon("gauge", crate::style::bar_icon(CHIP_ICON_PX), ink);
    let Some(kind) = s.bar_limit else {
        return glyph.into_any_element();
    };
    let reading = mb.limit(kind).map(|meter| (panel_fx::percent_text(meter.fraction()), tone_of(meter, palette)));
    // A live count rides along when sessions are busy: amber when one
    // waits for the person, emerald while they merely run.
    let live: Option<(Color, String)> = if mb.waiting() > 0 {
        Some((readable(palette.warning_amber, palette), tf("{count} waiting", &[("count", &mb.waiting())])))
    } else if mb.running() > 0 {
        Some((readable(palette.success_emerald, palette), tf("{count} running", &[("count", &mb.running())])))
    } else {
        None
    };
    match reading {
        Some((percent, tone)) => bar_chip::text_row(CHIP_GAP_PX)
            .child(glyph)
            .child(bar_chip::label(kind_label(kind).into(), CHIP_LABEL_W_PX, muted))
            .child(
                div()
                    .flex_none()
                    .font_features(tabular_nums())
                    .text_size(px(text::BODY_S))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tone.hsla())
                    .child(percent),
            )
            .when_some(live, |el, (dot, label)| {
                el.child(div().size(px(CHIP_DOT_PX)).flex_none().rounded_full().bg(dot.hsla()))
                    .child(div().flex_none().font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(muted.hsla()).child(label))
            })
            .into_any_element(),
        None => glyph.into_any_element(),
    }
}

/// The sessions as command JSON: state, model, billed and estimated cost,
/// and context use — the panel's numbers without the panel.
fn sessions_status_json(sessions: &[SessionCard]) -> serde_json::Value {
    json!(sessions.iter().map(|c| json!({
        "id": c.id,
        "title": c.title,
        "agent": c.agent,
        "model": { "provider_id": c.provider_id, "model_id": c.model_id },
        "state": match c.state { SessState::Running => "running", SessState::Waiting => "waiting", SessState::Idle => "idle" },
        "outcome": c.outcome,
        "billed_usd": c.billed,
        "estimated_usd": c.estimate,
        "context_percent": c.ctx.as_ref().filter(|x| x.limit > 0).map(|x| x.measured as f64 * 100.0 / x.limit as f64),
    })).collect::<Vec<_>>())
}

/// The meters and sessions, read once on this thread for a command that
/// has no model.
fn fetch_now() -> Output {
    let key = key();
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("mandara-opencode-go-cmd".into()).spawn(move || {
        let reply = match poll_once_full(&key, true) {
            Outcome::Snapshot(snapshot) => Ok(json!({
                "source": if snapshot.local { "local" } else { "remote" },
                "meters": snapshot.meters,
                "sessions": sessions_status_json(&snapshot.sessions),
            })
            .to_string()),
            Outcome::KeyMissing => Ok(json!({ "needs_key": true, "meters": [], "sessions": [] }).to_string()),
            Outcome::Unavailable(error) => Err(error),
            Outcome::Throttled(secs) => Err(tf("opencode.ai asked to wait {span} before checking again", &[("span", &panel_fx::duration_short(secs as i64))])),
        };
        let _ = tx.send_blocking(reply);
    });
    Output::Pending(rx)
}

pub fn register(r: &mut PluginRegistry) {
    r.register(
        PluginManifest::builtin(
            ID,
            tk("OpenCode Go"),
            tk("How much of your OpenCode Go plan is spent, with reset countdowns"),
            Some(Zone::Right),
        )
        .opt_in(),
        |window, cx, panel_cx| {
            let m = model();
            let bar_model = m.clone();
            let bar = fn_view(None, move |palette, window, cx| chip(&bar_model, palette, window, cx), window, cx);
            // Reopen at the height last rendered, not the empty state's.
            let first_h = m.borrow().panel_h.unwrap_or(PAD * 2.0 + HEADER_H + GAP + EMPTY_H);
            let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(first_h))));
            let view = View { p: panel_cx.clone(), m, size_cell: size_cell.clone() };
            let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
            PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view: panel, size: size_cell }), ..PluginInstance::empty() }
        },
    );
    r.command(
        ID,
        CommandSpec::new_output("opencode-go status", tk("OpenCode Go meters and live local sessions, as last polled"), |_, cx| {
            if let Some(m) = MODEL.with(|w| w.borrow().upgrade()) {
                let mb = m.borrow();
                if mb.checked_at.is_some_and(|at| at.elapsed() < mb.next_wait(live_settings(cx))) {
                    return Ok(Output::Value(mb.status_json()));
                }
            }
            Ok(fetch_now())
        })
        .example("opencode-go status"),
    );
    r.command(
        ID,
        CommandSpec::new_output("opencode-go refresh", tk("Poll the OpenCode Go meters now"), |_, cx| {
            let Some(m) = MODEL.with(|w| w.borrow().upgrade()) else { return Ok(fetch_now()) };
            let (tx, rx) = async_channel::bounded(1);
            m.borrow_mut().waiters.push(tx);
            poll(&m, true, cx);
            Ok(Output::Pending(rx))
        })
        .example("opencode-go refresh"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_i18n::Lang;

    fn meter(kind: Kind, percent: f32, resets_in: Option<i64>) -> Meter {
        Meter { kind, percent, exhausted: percent >= 100.0, resets_at: resets_in.map(|secs| now_unix() + secs) }
    }

    fn meters_outcome(meters: Vec<Meter>) -> Outcome {
        Outcome::Snapshot(Snapshot::meters_only(meters))
    }

    fn base() -> Settings {
        Settings { refresh: Duration::from_secs(DEFAULT_REFRESH_SECS as u64), alert_poll: true, bar_limit: Some(Kind::Rolling) }
    }

    /// The cycle follows the settings; a limit near its ceiling shortens it,
    /// and only then.
    #[test]
    fn a_limit_near_its_ceiling_shortens_the_cycle() {
        let mut m = Model::new();
        let s = base();
        m.absorb(meters_outcome(vec![meter(Kind::Rolling, 10.0, Some(3_600)), meter(Kind::Weekly, 40.0, Some(86_400))]), s);
        assert_eq!(m.cadence(s), Duration::from_secs(DEFAULT_REFRESH_SECS as u64), "normal use keeps the interval");
        m.absorb(meters_outcome(vec![meter(Kind::Rolling, 10.0, Some(3_600)), meter(Kind::Weekly, 95.0, Some(86_400))]), s);
        assert_eq!(m.cadence(s), ALERT_EVERY, "a limit about to bite is worth polling sooner");
        let off = Settings { alert_poll: false, ..s };
        assert_eq!(m.cadence(off), s.refresh, "the setting turns that off");
    }

    /// Failures double the wait up to the cap, and upstream's own request to
    /// wait wins; a good answer clears the backoff.
    #[test]
    fn failures_back_off_and_a_good_answer_clears_it() {
        let mut m = Model::new();
        let s = base();
        m.absorb(meters_outcome(Vec::new()), s);
        assert_eq!(m.next_wait(s), s.refresh);
        m.absorb(Outcome::Unavailable("offline".into()), s);
        assert_eq!(m.next_wait(s), s.refresh * 2);
        m.absorb(Outcome::Unavailable("offline".into()), s);
        assert_eq!(m.next_wait(s), s.refresh * 4);
        for _ in 0..8 {
            m.absorb(Outcome::Unavailable("offline".into()), s);
        }
        assert_eq!(m.next_wait(s), MAX_BACKOFF, "a service that is down is not retried forever on a short cycle");
        m.absorb(Outcome::Throttled(7_200), s);
        assert_eq!(m.next_wait(s), MAX_BACKOFF, "the backoff still caps the wait");
        assert!(m.limited().is_some_and(|wait| wait.as_secs() > 7_000), "upstream's own wait is remembered");
        m.absorb(meters_outcome(vec![meter(Kind::Rolling, 3.0, None)]), s);
        assert_eq!(m.next_wait(s), s.refresh);
        assert!(m.limited().is_none());
    }

    /// A failure keeps the last numbers — they are the last thing upstream
    /// said — while a missing key empties them.
    #[test]
    fn a_failure_keeps_the_numbers_and_a_missing_key_clears_them() {
        let mut m = Model::new();
        let s = base();
        m.absorb(meters_outcome(vec![meter(Kind::Rolling, 12.0, Some(60))]), s);
        m.absorb(Outcome::Unavailable("Couldn't reach opencode.ai".into()), s);
        assert_eq!(m.limit(Kind::Rolling).map(|w| w.percent), Some(12.0));
        assert_eq!(m.error.as_deref(), Some("Couldn't reach opencode.ai"));
        assert!(!m.needs_key);
        m.absorb(Outcome::KeyMissing, s);
        assert!(m.meters.is_empty() && m.needs_key);
        assert!(m.error.is_none(), "a missing key is not an error to report");
    }

    /// Changing a setting the meters depend on makes the next poll due now.
    #[test]
    fn a_new_interval_re_polls_at_once() {
        let mut m = Model::new();
        let s = base();
        m.absorb(meters_outcome(vec![meter(Kind::Rolling, 1.0, None)]), s);
        assert!(!m.due(s), "just polled");
        assert!(!m.due(Settings { bar_limit: Some(Kind::Weekly), ..s }), "the bar's own limit costs no request");
        assert!(m.due(Settings { refresh: Duration::from_secs(120), ..s }), "a shorter interval is a new cycle");
        assert!(m.due(Settings { alert_poll: false, ..s }), "so is the alert poll switch");
    }

    /// Countdowns, headroom and the percentage are formatted for the panel.
    #[test]
    fn rows_read_the_reset_and_the_headroom_left_per_day() {
        let _english = mandara_i18n::scoped(Some(Lang::En));
        let now = now_unix();
        let hour = meter(Kind::Rolling, 12.0, Some(2 * 3_600));
        let row = row_of(&hour, now);
        assert_eq!(row.label.as_ref(), "5-hour window");
        assert_eq!(row.used.as_ref(), "12%");
        assert_eq!(row.reset.as_ref(), "Resets in 2 h 0 min");
        assert_eq!(row.headroom.as_ref(), "", "the 5-hour window has no daily headroom");
        let week = row_of(&meter(Kind::Weekly, 50.0, Some(2 * SECS_PER_DAY)), now);
        assert_eq!(week.headroom.as_ref(), "25% a day", "half the limit over two days");
        let spent = row_of(&Meter { kind: Kind::Monthly, percent: 100.0, exhausted: true, resets_at: Some(now) }, now);
        assert_eq!(spent.reset.as_ref(), "Resets now");
    }

    /// The hero is the limit closest to its ceiling, so the panel leads with
    /// what is most likely to refuse a request.
    #[test]
    fn the_hero_is_the_most_spent_limit() {
        let limits = vec![meter(Kind::Rolling, 10.0, None), meter(Kind::Weekly, 80.0, None), meter(Kind::Monthly, 80.0, None)];
        assert_eq!(hero_index(&limits), Some(1), "the first of equal maxima");
        assert_eq!(hero_index(&[meter(Kind::Monthly, 99.0, None)]), Some(0));
        assert_eq!(hero_index(&[]), None);
    }

    /// The strip carries a waiting session over a running one, and no
    /// session at all when none is live — the pill list skips whichever
    /// index this names, so it never repeats under the strip.
    #[test]
    fn the_spotlight_is_the_waiting_session_over_a_running_one() {
        fn card(state: SessState) -> SessionCard {
            SessionCard {
                id: "ses".into(),
                title: String::new(),
                project: String::new(),
                agent: String::new(),
                model_id: String::new(),
                provider_id: String::new(),
                state,
                outcome: None,
                tokens: Tokens::default(),
                billed: 0.0,
                created_ms: 0,
                updated_ms: 0,
                busy_ms: 0,
                permission: None,
                ctx: None,
                estimate: None,
                free_model: false,
            }
        }
        let sessions = vec![card(SessState::Running), card(SessState::Idle), card(SessState::Waiting), card(SessState::Running)];
        assert_eq!(spotlight_index(&sessions), Some(2), "waiting outranks running");
        let running = vec![card(SessState::Idle), card(SessState::Running)];
        assert_eq!(spotlight_index(&running), Some(1));
        assert_eq!(spotlight_index(&[card(SessState::Idle)]), None, "idle sessions get no strip");
        assert_eq!(spotlight_index(&[]), None);
    }

    /// The settings are clamped and parsed into the limits the chip shows.
    #[test]
    fn settings_choose_the_limit_and_hold_the_interval_in_range() {
        let mut cfg = mandara_config::ShellConfig::default();
        let read = settings(&cfg);
        assert_eq!((read.refresh, read.bar_limit, read.alert_poll), (Duration::from_secs(DEFAULT_REFRESH_SECS as u64), Some(Kind::Rolling), true));
        let stored = cfg.plugins.settings.entry(ID.into()).or_default();
        stored.insert("refresh_seconds".into(), toml::Value::Integer(1));
        stored.insert("bar_limit".into(), toml::Value::String("month".into()));
        stored.insert("alert_poll".into(), toml::Value::Boolean(false));
        let read = settings(&cfg);
        assert_eq!(read.refresh, Duration::from_secs(MIN_REFRESH_SECS as u64), "a too-short interval is clamped up");
        assert_eq!(read.bar_limit, Some(Kind::Monthly));
        assert!(!read.alert_poll);
        cfg.plugins.settings.get_mut(ID).unwrap().insert("bar_limit".into(), toml::Value::String("none".into()));
        assert_eq!(settings(&cfg).bar_limit, None, "the icon alone");
        cfg.plugins.settings.get_mut(ID).unwrap().insert("refresh_seconds".into(), toml::Value::Integer(i64::MAX));
        assert_eq!(settings(&cfg).refresh, Duration::from_secs(MAX_REFRESH_SECS as u64));
    }

    /// The key is scoped to the endpoint, so another route can never reuse it.
    #[test]
    fn the_key_belongs_to_the_usage_route() {
        let key = credential_key();
        assert_eq!(key.provider, Provider::OpencodeGo);
        assert_eq!(key.server, svc::API);
    }

    /// Estimates bill reasoning at the output rate and pick the price tier
    /// for the context size reached.
    #[test]
    fn estimates_use_the_tier_for_the_context_size() {
        let tiers = vec![
            PriceTier { size: 0, input: 1.0, output: 2.0, cache_read: 0.1, cache_write: 0.5 },
            PriceTier { size: 272_000, input: 2.0, output: 4.0, cache_read: 0.2, cache_write: 1.0 },
        ];
        let tokens = Tokens { input: 1_000, output: 100, reasoning: 50, cache_read: 10_000, cache_write: 100 };
        let small = estimate_cost(&tokens, Some(&tiers), 1_000).expect("priced");
        assert!((small - 0.00235).abs() < 1e-9, "base tier: {small}");
        let large = estimate_cost(&tokens, Some(&tiers), 300_000).expect("priced");
        assert!((large - 0.0047).abs() < 1e-9, "context tier: {large}");
        assert_eq!(estimate_cost(&tokens, None, 0), None, "an unpriced model has no estimate");
        let free = vec![PriceTier { size: 0, input: 0.0, output: 0.0, cache_read: 0.0, cache_write: 0.0 }];
        assert_eq!(estimate_cost(&tokens, Some(&free), 0), Some(0.0), "a free model estimates at zero, not unknown");
    }

    /// The local limits route reads into the same meters as the remote one.
    #[test]
    fn local_limits_parse_to_meters() {
        let value = json!({ "data": { "go": {
            "rolling": { "percent": 23, "limited": false, "resetsAt": 1_900_000_000_000_i64 },
            "weekly": { "percent": 41, "limited": false, "resetsAt": 1_900_100_000_000_i64 },
            "monthly": { "percent": 100, "limited": true, "resetsAt": 1_901_000_000_000_i64 },
        } } });
        let meters = parse_limits_meters(&value);
        assert_eq!(meters.len(), 3);
        assert_eq!((meters[0].kind, meters[0].percent, meters[0].resets_at), (Kind::Rolling, 23.0, Some(1_900_000_000)));
        assert!(meters[2].exhausted && meters[2].tight(), "limited means refusing");
        assert!(parse_limits_meters(&json!({ "data": {} })).is_empty(), "no Go plan, no meters");
    }

    /// Prices from `/api/model` price a session's tokens.
    #[test]
    fn catalog_prices_estimate_a_session() {
        let value = json!({ "data": [{ "providerID": "opencode-go", "modelID": "deepseek-v4.1-flash", "cost": [{ "input": 0.15, "output": 0.6, "cache": { "read": 0.003, "write": 0 } }] }] });
        let prices = parse_prices(&value);
        let tiers = prices.get(&("opencode-go".to_string(), "deepseek-v4.1-flash".to_string())).expect("priced model");
        let tokens = Tokens { input: 550_045, output: 38_591, reasoning: 76_788, cache_read: 35_100_000, cache_write: 0 };
        let est = estimate_cost(&tokens, Some(tiers), 612_400).expect("estimate");
        assert!((est - 0.257_034).abs() < 1e-6, "got {est}");
    }

    /// A list-route session and its context usage parse into a card.
    #[test]
    fn sessions_and_context_parse_from_local_answers() {
        let info = json!({
            "id": "ses_test", "agent": "build", "title": "Refactor things", "cost": 0,
            "model": { "id": "m1", "providerID": "opencode-go", "variant": "default" },
            "tokens": { "input": 1000, "output": 100, "reasoning": 50, "cache": { "read": 2000, "write": 10 } },
            "outcome": "succeeded",
            "time": { "created": 1000.0, "updated": 2000.0, "busy": 1500.0 },
            "location": { "directory": "/home/x/Projects/mandara-fork" },
        });
        let card = parse_session_value(&info).expect("a card");
        assert_eq!((card.title.as_str(), card.project.as_str(), card.model_id.as_str()), ("Refactor things", "mandara-fork", "m1"));
        assert_eq!((card.tokens.input, card.tokens.cache_read, card.billed), (1000, 2000, 0.0));

        let ctx = parse_ctx(&json!({
            "measured": 50, "window": { "measured": 50, "limit": 100, "compactionTrigger": 85 },
            "compactionCount": 1,
            "buckets": [{ "id": "chat", "tokens": 10 }, { "id": "files", "tokens": 30 }],
            "steps": [{}, {}, {}],
        }))
        .expect("ctx");
        assert_eq!((ctx.measured, ctx.limit, ctx.trigger, ctx.compactions, ctx.steps), (50, 100, 85, 1, 3));
        assert_eq!(ctx.buckets[0].0, "files", "largest bucket first");
        assert!((ctx.frac() - 0.5).abs() < f32::EPSILON);
    }

    /// The cache round-trips a card through JSON without a file.
    #[test]
    fn cached_sessions_round_trip() {
        let card = SessionCard {
            id: "ses_1".into(),
            title: "Cached run".into(),
            project: "mandara-fork".into(),
            agent: "build".into(),
            model_id: "m1".into(),
            provider_id: "opencode-go".into(),
            state: SessState::Running,
            outcome: None,
            tokens: Tokens { input: 10, output: 2, reasoning: 1, cache_read: 3, cache_write: 0 },
            billed: 0.0,
            created_ms: 1000,
            updated_ms: 2000,
            busy_ms: 1500,
            permission: None,
            ctx: None,
            estimate: Some(0.26),
            free_model: false,
        };
        let value = sessions_json(std::slice::from_ref(&card));
        let back = parse_cached_session(&value[0]).expect("round trip");
        assert_eq!((back.id.as_str(), back.title.as_str(), back.state), ("ses_1", "Cached run", SessState::Running));
        assert_eq!(back.estimate, Some(0.26));
    }

    /// Money, counts and clocks read as the mockups promised.
    #[test]
    fn number_formats_read_as_expected() {
        assert_eq!(fmt_money(0.0), "$0.00");
        assert_eq!(fmt_money(0.004), "<$0.01");
        assert_eq!(fmt_money(0.257), "$0.26");
        assert_eq!(fmt_money(1234.6), "$1235");
        assert_eq!(fmt_compact(950), "950");
        assert_eq!(fmt_compact(12_000), "12k");
        assert_eq!(fmt_compact(550_045), "550k");
        assert_eq!(fmt_compact(35_100_000), "35.1M");
        assert_eq!(fmt_grouped(1_048_576), "1,048,576");
        assert_eq!(fmt_clock(42), "0:42");
        assert_eq!(fmt_clock(761), "12:41");
        assert_eq!(fmt_clock(3729), "1:02:09");
    }

    /// The usage report parses the stats route, folds model variants into
    /// one row, and keeps the sorted tools and activity.
    #[test]
    fn usage_report_aggregates_models_tools_and_activity() {
        let value = json!({ "data": {
            "sessions": 5, "steps": 321,
            "tokens": { "input": 100, "output": 20, "reasoning": 10, "cache": { "read": 300, "write": 5 } },
            "models": [
                { "model": { "id": "m1", "providerID": "opencode-go", "variant": "default" }, "steps": 10,
                  "tokens": { "input": 60, "output": 10, "reasoning": 5, "cache": { "read": 200, "write": 5 } } },
                { "model": { "id": "m1", "providerID": "opencode-go", "variant": "high" }, "steps": 5,
                  "tokens": { "input": 40, "output": 10, "reasoning": 5, "cache": { "read": 100, "write": 0 } } },
                { "model": { "id": "m2", "providerID": "opencode" }, "steps": 3,
                  "tokens": { "input": 900, "output": 0, "reasoning": 0, "cache": { "read": 0, "write": 0 } } }
            ],
            "tools": { "totals": { "calls": 7 }, "usage": [
                { "name": "edit", "calls": 2, "succeeded": 2 },
                { "name": "shell", "calls": 5, "succeeded": 4 }
            ] },
            "activity": [ { "date": "2026-12-02", "steps": 7 }, { "date": "2026-12-01", "steps": 3 } ],
        } });
        let report = parse_usage_report(&value, UsageRange::Week).expect("report");
        assert_eq!((report.sessions, report.steps), (5, 321));
        assert_eq!(report.tokens.processed(), 435);
        assert!((report.tokens.cache_hit() - 300.0 / 405.0 * 100.0).abs() < 0.01);
        assert_eq!(report.models.len(), 2, "two variants of m1 become one model row");
        assert_eq!(report.models[0].model_id, "m2", "rows sort by processed tokens");
        let m1 = report.models.iter().find(|m| m.model_id == "m1").expect("m1");
        assert_eq!((m1.steps, m1.tokens.input, m1.tokens.cache_read), (15, 100, 300));
        assert_eq!(report.tools[0].name, "shell");
        assert_eq!(report.tool_calls, 7);
        assert_eq!(report.activity.iter().map(|day| day.steps).collect::<Vec<_>>(), vec![3, 7]);
    }

    #[test]
    fn usage_reports_round_trip_through_the_cache_file() {
        let value = json!({ "data": {
            "sessions": 1, "steps": 4,
            "tokens": { "input": 10, "output": 5, "reasoning": 2, "cache": { "read": 40, "write": 3 } },
            "models": [{ "model": { "id": "m1", "providerID": "opencode-go" }, "steps": 4,
                "tokens": { "input": 10, "output": 5, "reasoning": 2, "cache": { "read": 40, "write": 3 } } }],
            "tools": { "totals": { "calls": 2 }, "usage": [{ "name": "shell", "calls": 2, "succeeded": 1 }] },
            "activity": [{ "date": "2026-12-01", "steps": 4 }],
        } });
        let report = parse_usage_report(&value, UsageRange::Week).expect("report");
        let text = serde_json::to_string(&UsageCacheFile { v: USAGE_CACHE_VERSION, saved_at: 1_800_000_000, report }).expect("serialize");
        let back: UsageCacheFile = serde_json::from_str(&text).expect("parse");
        assert_eq!(back.v, USAGE_CACHE_VERSION);
        assert_eq!(back.saved_at, 1_800_000_000);
        assert_eq!(back.report.range, UsageRange::Week);
        assert_eq!((back.report.sessions, back.report.tools[0].calls), (1, 2));
        assert_eq!(back.report.activity[0].steps, 4);
        for (i, range) in UsageRange::ALL.into_iter().enumerate() {
            assert_eq!(range.index(), i);
        }
        let ids: std::collections::HashSet<&str> = UsageRange::ALL.iter().map(|range| range.id()).collect();
        assert_eq!(ids.len(), USAGE_RANGE_COUNT, "each range has its own cache file");
    }

    #[test]
    fn a_failed_usage_refresh_keeps_the_cached_report() {
        let mut slots: [UsageSlot; USAGE_RANGE_COUNT] = std::array::from_fn(|_| UsageSlot::default());
        let now = Instant::now();
        let report = UsageReport {
            range: UsageRange::Week,
            tokens: Tokens::default(),
            sessions: 2,
            steps: 3,
            models: Vec::new(),
            tool_calls: 0,
            tools: Vec::new(),
            activity: Vec::new(),
        };
        let slot = &mut slots[UsageRange::Week.index()];
        slot.finish_ok(report, now);
        slot.loading = true;
        slot.finish_err("offline".into(), now);
        assert!(slot.report.is_some(), "a failed background refresh keeps the report on screen");
        assert_eq!(slot.error.as_deref(), Some("offline"));
        assert!(!slot.loading);
        assert!(slots[UsageRange::Day.index()].report.is_none(), "each range has its own slot");
    }

    /// Usage values use the base catalog tier and report whether a price
    /// existed, keeping free models as $0.00 rather than unpriced.
    #[test]
    fn usage_values_pick_the_base_tier() {
        let report = UsageReport {
            range: UsageRange::Month,
            tokens: Tokens::default(),
            sessions: 1,
            steps: 1,
            models: vec![
                UsageModel {
                    provider_id: "opencode-go".into(),
                    model_id: "m1".into(),
                    steps: 2,
                    tokens: Tokens { input: 1_000_000, output: 1_000_000, reasoning: 0, cache_read: 1_000_000, cache_write: 0 },
                },
                UsageModel { provider_id: "opencode".into(), model_id: "free".into(), steps: 1, tokens: Tokens { input: 1_000_000, ..Tokens::default() } },
            ],
            tool_calls: 0,
            tools: Vec::new(),
            activity: Vec::new(),
        };
        let mut prices = PriceMap::new();
        prices.insert(("opencode-go".into(), "m1".into()), vec![PriceTier { size: 0, input: 2.0, output: 4.0, cache_read: 0.5, cache_write: 1.0 }]);
        prices.insert(("opencode".into(), "free".into()), vec![PriceTier { size: 0, input: 0.0, output: 0.0, cache_read: 0.0, cache_write: 0.0 }]);
        let (value, savings, priced) = usage_priced_totals(&report, &prices);
        assert!(priced);
        assert!((value - (2.0 + 4.0 + 0.5)).abs() < 1e-9, "value {value}");
        assert!((savings - 1.5).abs() < 1e-9, "savings {savings}");
        assert_eq!(usage_model_value(&report.models[1], &prices), (Some(0.0), true));
        assert_eq!(usage_model_value(&UsageModel { provider_id: "x".into(), model_id: "y".into(), steps: 0, tokens: Tokens::default() }, &prices), (None, false));
    }

    /// Pace compares spend with elapsed window time and projects a run-out
    /// only when the current rate would spend the window before reset.
    #[test]
    fn pace_projects_a_run_out_before_the_reset() {
        let now = 1_800_000_000_i64;
        let resets = now + 4 * SECS_PER_HOUR;
        let ahead = Meter { kind: Kind::Rolling, percent: 60.0, exhausted: false, resets_at: Some(resets) };
        let pace = window_pace(&ahead, now).expect("pace");
        assert_eq!(pace.pace, Pace::Ahead);
        assert_eq!(pace.runs_out_in, Some(2_400), "60% spent of the first hour leaves 40% at that rate");
        let under = Meter { kind: Kind::Rolling, percent: 5.0, exhausted: false, resets_at: Some(resets) };
        assert_eq!(window_pace(&under, now).expect("pace").pace, Pace::Under);
        let limited = Meter { kind: Kind::Rolling, percent: 100.0, exhausted: true, resets_at: Some(resets) };
        assert_eq!(window_pace(&limited, now).expect("pace").pace, Pace::Limited);
        let idle = Meter { kind: Kind::Rolling, percent: 0.0, exhausted: false, resets_at: Some(resets) };
        assert_eq!(window_pace(&idle, now).expect("pace").pace, Pace::Idle);
        assert!(window_pace(&ahead, resets + 1).is_none(), "an expired reset has no pace");
    }

    /// Weekly windows start seven days before reset; monthly windows one
    /// calendar month before it.
    #[test]
    fn window_starts_match_their_reset_moments() {
        let resets = 1_800_000_000_i64;
        assert_eq!(window_start(Kind::Rolling, resets), Some(resets - 5 * SECS_PER_HOUR));
        assert_eq!(window_start(Kind::Weekly, resets), Some(resets - 7 * SECS_PER_DAY));
        let month = window_start(Kind::Monthly, resets).expect("month start");
        assert!(month < resets);
        assert!(resets - month >= 28 * SECS_PER_DAY && resets - month <= 31 * SECS_PER_DAY);
    }
}
