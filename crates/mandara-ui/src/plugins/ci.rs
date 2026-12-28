//! CI status: GitHub Actions runs of a few repositories, as poster pages.
//! The bar chip is a workflow glyph with a rotating ring of dots while any
//! run is queued or in progress and a success-emerald or urgent-coral mark
//! for the latest finished run (a muted glyph until repositories are set).
//! The panel opens on Fetch's poster: the overall state as one giant word,
//! a primary strip carrying the run that matters (live while it runs, the
//! latest finished run otherwise), and one separated pill button per
//! repository. A repository opens its own page of runs; a run opens its
//! own page with every job and the steps of the job that is running (or
//! failed), in full. ‹ pills return straight to the overview, as does
//! closing the panel — the same page navigation OpenCode Go's
//! session detail uses. A desktop notification says when a run you saw
//! in progress finishes. A live run can be pinned to the bar from its
//! page when the plugin isn't placed there: a Material 3 Expressive chip
//! shows job progress until the run ends, then clears and notifies. When
//! the plugin already has a bar widget, the pinned chip and its work stay
//! off.
//!
//! Data comes from `GET /repos/{owner}/{repo}/actions/runs`
//! ([`mandara_services::ci`]), polled off the UI thread every 30 s while a
//! run is going and every 5 minutes otherwise, only while the chip or the
//! panel is on screen; unchanged lists cost a `304`. A run page's jobs
//! come from `GET .../actions/runs/{id}/jobs` — one request per unfolded
//! run, re-checked on the fast cadence while it runs and once only when
//! it has finished (its jobs never change again). The model lives for
//! the shell's life and the last poll is kept in a small disk cache, so
//! reopening the panel (or restarting the shell) opens on last-known
//! data while a fresh poll runs. Rate limits pause polling until
//! GitHub's reset and say so in the panel. Settings
//! (`[plugins.settings.ci]`): `repos` (comma-separated `owner/name`),
//! `use_gh_token` (use `gh auth token` when the gh CLI is signed in; else
//! `GITHUB_TOKEN`; else anonymous), `notify`. Commands: `ci status`,
//! `ci refresh`, `ci pin`, `ci unpin`.

mod replies;
mod ring;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Div, ElementId, Entity, FontWeight, Global, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, canvas, div, point, prelude::FluentBuilder as _, px, size,
};
use mandara_core::{FrameClock, SpringConfig, SpringValue, ToGpui, oklab_gradient};
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::ci::{self as svc, AuthSource, Fetch, FetchJobs, Job, Phase, Run};
use mandara_theme::{Color, MandaraPalette};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::bar_chip;
use super::extras::caption;
use super::model_view as fn_view;
use super::panel_fx::{
    ANGLE_DOWN_DEG, BADGE_APP, BadgeFit, PILL_H_PX, ViewSet, alpha, empty_state, on_pastel, pill_button, readable, redraw_in, shape_badge,
};
use crate::bidi::{Bidi as _, dir_icon, ltr_isolate};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{format_duration, icon_button, reveal, text, tokens};

pub const ID: &str = "ci";

//
// Material 3 Expressive poster pages: a giant display word, one primary
// strip, separated pill buttons, pastel shape badges, and page
// navigation with a back pill — one expressive hero per page.

const PANEL_W: f32 = 500.0;
const PAD: f32 = tokens::LG;
/// The gap between the blocks inside a page column.
const BLOCK_GAP: f32 = tokens::SM;

/// The overview header row and its trailing refresh action.
const HEADER_ROW_H: f32 = 44.0;
const HEADER_BADGE_PX: f32 = 28.0;
const HEADER_GAP_PX: f32 = tokens::MD;
const REFRESH_BTN_PX: f32 = 36.0;
const HEADER_TITLE_PX: f32 = 15.0;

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

/// The primary strip: Fetch's band, radius, padding and decorative shape.
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_EYEBROW_H: f32 = 15.0;
const STRIP_EYEBROW_GAP_PX: f32 = 4.0;
const STRIP_BIG_PX: f32 = 40.0;
const STRIP_BIG_ROW_H: f32 = 48.0;
const STRIP_MAIN_H: f32 = STRIP_EYEBROW_H + STRIP_EYEBROW_GAP_PX + STRIP_BIG_ROW_H;
/// The side eyebrow's cap: a long repository name truncates instead of
/// pushing the side column into the strip's main column.
const STRIP_SIDE_EYEBROW_MAX_W: f32 = 132.0;
const STRIP_SIDE_BADGE_PX: f32 = 30.0;
const STRIP_SIDE_BIG_PX: f32 = 30.0;
const STRIP_SIDE_BIG_H: f32 = 38.0;
const STRIP_SIDE_SUB_H: f32 = 13.0;
const STRIP_SIDE_GAP_PX: f32 = 2.0;
const STRIP_SIDE_H: f32 = STRIP_SIDE_BADGE_PX + STRIP_SIDE_GAP_PX + STRIP_SIDE_BIG_H + STRIP_SIDE_GAP_PX + STRIP_SIDE_SUB_H;
/// When the clock's digits and the pill together outgrow the strip's
/// main column (an hour-plus clock is seven glyphs), the pill drops to
/// its own line under the clock instead of truncating mid-number. The
/// widths are estimates at the set sizes: Unbounded digits and the
/// pill's semibold line, plus the side column's usual width.
const STRIP_BIG_CHAR_W: f32 = 0.78;
const STRIP_PILL_CHAR_W: f32 = 0.48;
const STRIP_SIDE_EST_W: f32 = 140.0;
const STRIP_PILL_ROW_H: f32 = 34.0;
const STRIP_PILL_ROW_GAP: f32 = tokens::SM;
const STRIP_MAIN_WRAPPED_H: f32 = STRIP_MAIN_H + STRIP_PILL_ROW_GAP + STRIP_PILL_ROW_H;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
/// The failed strip's pastel: the urgent coral at strip lightness, and
/// the dark ink written on it (both at the coral's hue).
const STRIP_BAD_L: f32 = 0.8;
const STRIP_BAD_C: f32 = 0.09;
const STRIP_BAD_INK_L: f32 = 0.27;
const STRIP_BAD_INK_C: f32 = 0.05;
const STRIP_HOVER_LIFT: f32 = 0.04;

/// Separated pill buttons: repositories on the overview, runs on a
/// repository page. The badge seats and the right-hand meta column.
const REPO_PILL_H: f32 = 54.0;
const REPO_PILL_GAP: f32 = 8.0;
const REPO_BADGE_PX: f32 = 34.0;
const RUN_PILL_H: f32 = 58.0;
const RUN_PILL_GAP: f32 = 8.0;
const RUN_BADGE_PX: f32 = 32.0;
const RUN_META_W_PX: f32 = 68.0;
const PILL_HOVER: (f32, f32) = (0.06, 0.05);
const LINE_GAP_PX: f32 = 2.0;
const PHASE_DOT_PX: f32 = 7.0;
const CHEVRON_PX: f32 = 15.0;

/// A page identity block: the big badge, eyebrow, title and sub-line.
const IDENTITY_BADGE_PX: f32 = 42.0;
const IDENTITY_TITLE_PX: f32 = 20.0;
const IDENTITY_LEADING: f32 = 1.25;
const RUN_TITLE_PX: f32 = 18.0;
const RUN_TITLE_LINE_H: f32 = 23.0;
/// Characters of a run title per line at [`RUN_TITLE_PX`] (the identity
/// column's width): the page height is estimated from it, one line high
/// at a time, and a title never shows more than three.
const RUN_TITLE_CHARS: usize = 38;
const RUN_TITLE_MAX_LINES: usize = 3;
/// The identity sub-line's height (one `BODY_S` line).
const IDENTITY_SUB_H: f32 = 17.0;

/// Notes inside a page (an error, the rate limit, loading, no runs).
const NOTE_H: f32 = 32.0;
const NOTE_PAD_X_PX: f32 = tokens::SM;
const NOTE_GAP_PX: f32 = 6.0;
const NOTE_ICON_PX: f32 = 14.0;
const NOTE_RADIUS_PX: f32 = 12.0;
const NOTE_FILL: (f32, f32) = (0.12, 0.1);

/// Job rows and their steps on a run page.
const JOB_ROW_H: f32 = 38.0;
const JOB_GAP: f32 = 4.0;
const JOB_BADGE_PX: f32 = 26.0;
const JOB_INNER_GAP_PX: f32 = 10.0;
const JOB_RADIUS_PX: f32 = 13.0;
const STEP_ROW_H: f32 = 29.0;
const STEP_GLYPH_PX: f32 = 14.0;
const STEP_GAP_PX: f32 = tokens::SM;
const STEP_TOP_GAP_PX: f32 = 2.0;
/// A queued step's ink alpha over the muted colour.
const STEP_PENDING_ALPHA: f32 = 0.7;
/// Steps indent to their job's name (badge plus the row's inner gap).
const STEP_INDENT_PX: f32 = JOB_BADGE_PX + JOB_INNER_GAP_PX;

/// The footer: oversized Fetch pills (tonal Refresh, filled Open) and
/// the mono hint on their baseline.
const FOOTER_BTN_H: f32 = 38.0;
const FOOTER_BTN_PAD: f32 = 16.0;
const FOOTER_BTN_GAP: f32 = 8.0;
const FOOTER_ICON_PX: f32 = 14.0;
const FOOTER_TEXT_PX: f32 = 13.0;
const FOOTER_HINT_PX: f32 = 11.0;
const FOOTER_HINT_LEADING: f32 = 1.45;

/// List rows visible before the page's list scrolls.
const LIST_MAX_H: f32 = 420.0;
const LIST_FADE_PX: f32 = 22.0;
const EMPTY_H: f32 = 170.0;
const FOOTER_H: f32 = 16.0;

/// Phase badges: one shape per state, on every surface (running a sunny
/// cookie, passed a four-sided one, failed a flower burst — the poster
/// kinds' own fits), filled with the state's pastel.
const BADGE_RUNNING: BadgeFit = (gpui_m3::ShapeName::Cookie6, 0.52, 0.0);
const BADGE_PASSED: BadgeFit = (gpui_m3::ShapeName::Cookie4, 0.52, 0.0);
const BADGE_FAILED: BadgeFit = (gpui_m3::ShapeName::Flower, 0.5, 0.0);
const BADGE_QUEUED: BadgeFit = (gpui_m3::ShapeName::Square, 0.58, 0.0);
const BADGE_CANCELLED: BadgeFit = (gpui_m3::ShapeName::Circle, 0.5, 0.0);
/// A phase pastel's lightness and chroma (the desktop stats cards').
const PASTEL_L: f32 = 0.88;
const PASTEL_C: f32 = 0.07;

/// Bar chip: the glyph box, the glyph, the dots of the ring and the mark.
const CHIP_BOX_PX: f32 = 20.0;
const CHIP_ICON_PX: f32 = 13.0;
const CHIP_IDLE_ICON_PX: f32 = 15.0;
const RING_TRACK_ALPHA: f32 = 0.16;
const MARK_PX: f32 = 6.0;
const MARK_OFFSET_PX: f32 = -1.0;
const CHIP_MUTED_ALPHA: f32 = 0.5;
const SIZE_EPSILON_PX: f32 = 0.5;

/// Pinned bar chip: the progress indicator, the glyph inside it, the glyph
/// share, the label cap, and the M3E fast entrance travel.
const PIN_INDICATOR_PX: f32 = 20.0;
const PIN_RING_STROKE_PX: f32 = 2.2;
const PIN_GLYPH_SHARE: f32 = 0.5;
const PIN_LABEL_MAX_W_PX: f32 = 124.0;
const PIN_GAP_PX: f32 = bar_chip::GLYPH_GAP_PX;
const PIN_ENTER_PX: f32 = 8.0;
const PIN_REST: f32 = 0.002;
/// The pinned loader: one M3E morph every 650 ms on a bouncy spring with
/// a quarter turn each, over a full turn every 4.666 s, drawn at 66 ms.
/// `gpui_m3::LoadingIndicator` drops to 4 fps in an inactive window, which
/// is the normal shell state while another app has focus, so the chip
/// drives this M3E sequence itself at the steady rate.
const PIN_LOADER_FRAME: Duration = Duration::from_millis(66);
const PIN_LOADER_SEGMENT_S: f64 = 0.65;
const PIN_LOADER_SPIN_S: f64 = 4.666;
const PIN_LOADER_SHAPE_SCALE: f32 = 38.0 / 48.0;
const PIN_LOADER_SPRING: gpui_m3::motion::Spring = gpui_m3::motion::Spring { stiffness: 200.0, damping_ratio: 0.6 };
const PIN_LOADER_TURNS: usize = 4;
fn pin_slide_spring() -> SpringConfig {
    mandara_core::spring::spatial_fast()
}
fn pin_fade_spring() -> SpringConfig {
    mandara_core::spring::effects_fast()
}

/// Poll cadence while any run is queued or in progress.
const FAST_EVERY: Duration = Duration::from_secs(30);
/// Poll cadence otherwise.
const SLOW_EVERY: Duration = Duration::from_secs(300);
/// An opened panel refreshes data older than this.
const PANEL_FRESH: Duration = FAST_EVERY;
/// A run page's jobs re-check at most this often while its run goes (one
/// request per check, a `304` when nothing moved; a finished run's jobs
/// are fetched once and never again).
const JOBS_FRESH: Duration = FAST_EVERY;
/// The poller stops once no view rendered for this long past a cycle.
const IDLE_GRACE: Duration = Duration::from_secs(5);
/// Running durations in the open panel tick this often.
const PANEL_TICK: Duration = Duration::from_secs(1);
const SECS_PER_MIN: u64 = 60;

/// Page navigation: the slide-and-fade travel and its frame step (the
/// OpenCode Go session detail's own motion).
const NAV_TRAVEL_PX: f32 = 14.0;
const NAV_DUR: Duration = Duration::from_millis(240);
const NAV_STEP: Duration = Duration::from_millis(16);

/// The disk cache: file name under the app cache dir, and its version.
const CACHE_FILE: &str = "ci-cache.json";
const CACHE_VERSION: u32 = 1;

/// The settings as written (`repos` is parsed only when it changed).
struct Settings {
    raw: String,
    use_gh: bool,
}

fn settings(cx: &App) -> Settings {
    let cfg = crate::state::config(cx).read(cx).snapshot();
    Settings { raw: cfg.plugins.setting(ID, "repos", String::new()), use_gh: cfg.plugins.setting(ID, "use_gh_token", true) }
}

/// One run's labels, formatted once per poll.
struct RunRow {
    title: SharedString,
    meta: SharedString,
    status: SharedString,
    when: SharedString,
    duration: SharedString,
}

#[derive(Default)]
struct RepoState {
    runs: Vec<Run>,
    rows: Vec<RunRow>,
    etag: Option<String>,
    error: Option<String>,
}

/// One run page's jobs, as last fetched (a finished run's never change).
#[derive(Default)]
struct JobState {
    jobs: Vec<Job>,
    etag: Option<String>,
    fetched_at: Option<Instant>,
    loading: bool,
    error: Option<String>,
}

/// Which page the panel shows; closing the panel returns to the overview.
#[derive(Clone, Debug, PartialEq)]
enum Page {
    Overview,
    Repo(String),
    Run(String, u64),
}

/// Where a page's back pill goes: always the overview (the panel's
/// home), never an intermediate page.
fn parent_page(_page: &Page) -> Page {
    Page::Overview
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PinnedRun {
    repo: String,
    id: u64,
}

/// Shell-facing pinned-run state; the shell observes this entity and adds or
/// removes the CI bar slot when it changes.
pub(crate) struct PinSignal {
    active: Option<PinnedRun>,
}

struct GlobalPinSignal(Entity<PinSignal>);
impl Global for GlobalPinSignal {}

/// Creates the empty pin signal at hub startup, without touching the CI
/// model or starting any work.
pub(crate) fn init(cx: &mut App) {
    let signal = cx.new(|_| PinSignal { active: None });
    cx.set_global(GlobalPinSignal(signal));
}

pub(crate) fn pin_entity(cx: &App) -> Option<Entity<PinSignal>> {
    cx.try_global::<GlobalPinSignal>().map(|g| g.0.clone())
}

pub(crate) fn pin_active(cx: &App) -> bool {
    pin_entity(cx).is_some_and(|entity| entity.read(cx).active.is_some())
}

/// Whether the CI plugin already sits in a bar or side-bar widget: the
/// pinned chip is then redundant and stays off.
pub(crate) fn plugin_in_bar(cfg: &mandara_config::ShellConfig) -> bool {
    [&cfg.bar.left, &cfg.bar.center, &cfg.bar.right].iter().any(|zone| zone.iter().any(|id| id == ID))
        || [false, true]
            .into_iter()
            .any(|right| cfg.side_bar_on(right) && cfg.side_bars.side(right).zones().iter().any(|zone| zone.iter().any(|id| id == ID)))
}

struct Model {
    /// The `repos` setting as last read (raw, to notice edits cheaply).
    raw: String,
    repos: Vec<String>,
    states: HashMap<String, RepoState>,
    /// Jobs per `(repo, run id)`, fetched only for runs a page shows.
    jobs: HashMap<(String, u64), JobState>,
    auth: Option<AuthSource>,
    polled_at: Option<Instant>,
    polling: bool,
    /// GitHub's rate limit resets then.
    limited_until: Option<Instant>,
    /// Runs seen queued or in progress (notified when they finish).
    watching: HashSet<u64>,
    waiters: Vec<async_channel::Sender<Result<String, String>>>,
    /// The chip ring's phase origin.
    epoch: Instant,
    seen: Option<Instant>,
    poller: Option<Task<()>>,
    close_watch: Rc<Cell<bool>>,
    opened: bool,
    /// The panel height last rendered, so a reopen morphs straight to size.
    panel_h: Option<f32>,
    /// The page on show, and when the last swap happened (its transition).
    page: Page,
    nav_at: Option<Instant>,
    /// True when the last swap opened a page, false when it went back.
    nav_to_page: bool,
    /// A live run pinned to the bar while the plugin isn't placed there.
    pin: Option<PinnedRun>,
    views: ViewSet,
}

impl Model {
    fn new() -> Self {
        Self {
            raw: String::new(),
            repos: Vec::new(),
            states: HashMap::new(),
            jobs: HashMap::new(),
            auth: None,
            polled_at: None,
            polling: false,
            limited_until: None,
            watching: HashSet::new(),
            waiters: Vec::new(),
            epoch: Instant::now(),
            seen: None,
            poller: None,
            close_watch: Rc::default(),
            opened: false,
            panel_h: None,
            page: Page::Overview,
            nav_at: None,
            nav_to_page: false,
            pin: None,
            views: ViewSet::default(),
        }
    }

    fn running(&self) -> usize {
        self.states.values().flat_map(|s| &s.runs).filter(|r| r.phase == Phase::Running).count()
    }

    fn cadence(&self) -> Duration {
        if self.running() > 0 { FAST_EVERY } else { SLOW_EVERY }
    }

    fn limited(&self) -> Option<Duration> {
        self.limited_until.and_then(|u| u.checked_duration_since(Instant::now()))
    }

    /// The most recently finished run of any repository.
    fn latest_finished(&self) -> Option<&Run> {
        self.states.values().flat_map(|s| &s.runs).filter(|r| r.finished()).max_by_key(|r| r.updated_at)
    }

    /// One run by repository and id, with its labels.
    fn run_of(&self, repo: &str, id: u64) -> Option<(&Run, &RunRow)> {
        let st = self.states.get(repo)?;
        st.runs.iter().zip(&st.rows).find(|(r, _)| r.id == id)
    }

    /// The run the overview strip carries: the most recently started one
    /// still going, else the latest finished.
    fn strip_run(&self) -> Option<(String, u64)> {
        let mut best: Option<(String, &Run)> = None;
        for repo in &self.repos {
            if let Some(st) = self.states.get(repo) {
                for r in st.runs.iter().filter(|r| r.phase == Phase::Running) {
                    if best.as_ref().is_none_or(|(_, b)| (r.started_at, r.created_at) >= (b.started_at, b.created_at)) {
                        best = Some((repo.clone(), r));
                    }
                }
            }
        }
        if let Some((repo, r)) = best {
            return Some((repo, r.id));
        }
        let mut best: Option<(String, &Run)> = None;
        for repo in &self.repos {
            if let Some(st) = self.states.get(repo) {
                for r in st.runs.iter().filter(|r| r.finished()) {
                    if best.as_ref().is_none_or(|(_, b)| r.updated_at >= b.updated_at) {
                        best = Some((repo.clone(), r));
                    }
                }
            }
        }
        best.map(|(repo, r)| (repo, r.id))
    }

    /// Folds one poll's answers in; returns the watched runs that finished
    /// (`(repo, run)`). Cached jobs for runs no longer listed are dropped.
    fn absorb(&mut self, auth: AuthSource, results: Vec<(String, Fetch)>) -> Vec<(String, Run)> {
        self.auth = Some(auth);
        let mut finished = Vec::new();
        for (repo, fetch) in results {
            let st = self.states.entry(repo.clone()).or_default();
            match fetch {
                Fetch::NotModified => st.error = None,
                Fetch::Runs { runs, etag } => {
                    finished.extend(runs.iter().filter(|r| r.finished() && self.watching.contains(&r.id)).map(|r| (repo.clone(), r.clone())));
                    st.rows = runs.iter().map(run_row).collect();
                    st.runs = runs;
                    st.etag = etag;
                    st.error = None;
                }
                Fetch::RateLimited(secs) => {
                    self.limited_until = Some(Instant::now() + Duration::from_secs(secs));
                    st.error = None;
                }
                Fetch::Failed(e) => st.error = Some(e),
            }
        }
        let repos = &self.repos;
        self.states.retain(|k, _| repos.contains(k));
        self.watching = self.states.values().flat_map(|s| &s.runs).filter(|r| r.phase == Phase::Running).map(|r| r.id).collect();
        let listed: HashSet<(String, u64)> = self.states.iter().flat_map(|(repo, st)| st.runs.iter().map(move |r| (repo.clone(), r.id))).collect();
        self.jobs.retain(|k, _| listed.contains(k));
        if self.pin.as_ref().is_some_and(|pin| {
            !self.states.get(&pin.repo).is_some_and(|st| st.runs.iter().any(|r| r.id == pin.id && r.phase == Phase::Running))
        }) {
            self.pin = None;
        }
        self.polled_at = Some(Instant::now());
        self.polling = false;
        finished
    }

    /// Folds one jobs answer in.
    fn absorb_jobs(&mut self, key: &(String, u64), fetch: FetchJobs) {
        let st = self.jobs.entry(key.clone()).or_default();
        match fetch {
            FetchJobs::Jobs { jobs, etag } => {
                st.jobs = jobs;
                st.etag = etag;
                st.fetched_at = Some(Instant::now());
                st.error = None;
            }
            FetchJobs::NotModified => {
                st.fetched_at = Some(Instant::now());
                st.error = None;
            }
            FetchJobs::RateLimited(secs) => {
                self.limited_until = Some(Instant::now() + Duration::from_secs(secs));
            }
            FetchJobs::Failed(e) => st.error = Some(e),
        }
        st.loading = false;
    }

    fn status_json(&self) -> serde_json::Value {
        let repos: Vec<serde_json::Value> = self
            .repos
            .iter()
            .map(|r| {
                let st = self.states.get(r);
                json!({ "repo": r, "runs": st.map(|s| s.runs.as_slice()).unwrap_or_default(), "error": st.and_then(|s| s.error.clone()) })
            })
            .collect();
        json!({
            "auth": self.auth,
            "running": self.running(),
            "rate_limited_for_s": self.limited().map(|d| d.as_secs()),
            "pinned": self.pin.as_ref().map(|pin| json!({ "repo": pin.repo, "id": pin.id })),
            "repos": repos,
        })
    }
}

fn phase_label(phase: Phase, conclusion: Option<&str>, in_progress: bool) -> &'static str {
    match phase {
        Phase::Running if in_progress => t("Running"),
        Phase::Running => t("Queued"),
        Phase::Success => t("Passed"),
        Phase::Failure => t("Failed"),
        Phase::Cancelled if conclusion == Some("skipped") => t("Skipped"),
        Phase::Cancelled => t("Cancelled"),
    }
}

fn status_label(r: &Run) -> &'static str {
    phase_label(r.phase, r.conclusion.as_deref(), r.status == "in_progress")
}

fn run_row(r: &Run) -> RunRow {
    let meta = if r.branch.is_empty() { format!("{} · #{}", r.workflow, r.run_number) } else { format!("{} · {} · #{}", r.workflow, r.branch, r.run_number) };
    RunRow {
        title: r.title.clone().into(),
        meta: meta.into(),
        status: status_label(r).into(),
        when: super::notifications::ago(r.created_at).into(),
        duration: format_duration(r.duration(0).max(0) as u64).into(),
    }
}

fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// `m:ss` (or `h:mm:ss`) for a strip clock that ticks every second.
fn clock(secs: i64) -> String {
    let secs = secs.max(0);
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

type Shared = Rc<RefCell<Model>>;

thread_local! {
    /// The one model, held for the shell's life: a panel that closes and
    /// reopens keeps its data (a stale answer revalidates in the
    /// background instead of starting from "Checking…").
    static MODEL: RefCell<Option<Shared>> = const { RefCell::new(None) };
}

fn model() -> Shared {
    MODEL.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some(m) = slot.as_ref() {
            return m.clone();
        }
        let mut fresh = Model::new();
        seed_from_disk(&mut fresh);
        let m = Rc::new(RefCell::new(fresh));
        *slot = Some(m.clone());
        m
    })
}

fn existing_model() -> Option<Shared> {
    MODEL.with(|slot| slot.borrow().clone())
}

/// The disk cache file: the last poll (runs, ETags, jobs) under the app
/// cache dir, written atomically by rename on a worker thread.
fn cache_path() -> std::path::PathBuf {
    mandara_config::paths::cache_dir().join(CACHE_FILE)
}

#[derive(Serialize, Deserialize)]
struct CacheRepo {
    repo: String,
    etag: Option<String>,
    error: Option<String>,
    runs: Vec<Run>,
}

#[derive(Serialize, Deserialize)]
struct CacheJobs {
    repo: String,
    run_id: u64,
    etag: Option<String>,
    jobs: Vec<Job>,
}

#[derive(Serialize, Deserialize)]
struct CacheFile {
    v: u32,
    checked_at: i64,
    auth: Option<AuthSource>,
    repos: Vec<CacheRepo>,
    jobs: Vec<CacheJobs>,
}

/// The model as cache JSON text (repositories in the watched order).
fn cache_text(mb: &Model) -> Option<String> {
    let repos: Vec<CacheRepo> = mb
        .repos
        .iter()
        .map(|repo| {
            let st = mb.states.get(repo);
            CacheRepo {
                repo: repo.clone(),
                etag: st.and_then(|s| s.etag.clone()),
                error: st.and_then(|s| s.error.clone()),
                runs: st.map(|s| s.runs.clone()).unwrap_or_default(),
            }
        })
        .collect();
    let mut jobs: Vec<CacheJobs> = mb
        .jobs
        .iter()
        .filter(|(_, st)| !st.jobs.is_empty())
        .map(|((repo, id), st)| CacheJobs { repo: repo.clone(), run_id: *id, etag: st.etag.clone(), jobs: st.jobs.clone() })
        .collect();
    jobs.sort_by(|a, b| (a.repo.as_str(), a.run_id).cmp(&(b.repo.as_str(), b.run_id)));
    serde_json::to_string(&CacheFile { v: CACHE_VERSION, checked_at: now_unix(), auth: mb.auth, repos, jobs }).ok()
}

fn parse_cache(text: &str) -> Option<CacheFile> {
    let file: CacheFile = serde_json::from_str(text).ok()?;
    if file.v != CACHE_VERSION { None } else { Some(file) }
}

/// Writes the current model to the disk cache on its own thread.
fn write_disk_cache(m: &Shared) {
    let Some(text) = cache_text(&m.borrow()) else { return };
    let _ = std::thread::Builder::new().name("mandara-ci-cache".into()).spawn(move || {
        let path = cache_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    });
}

/// Seeds a fresh model from the disk cache: last-known runs and jobs,
/// with the poll's age restored so the usual staleness rules apply.
fn seed_from_disk(mb: &mut Model) {
    let Some(file) = std::fs::read_to_string(cache_path()).ok().and_then(|text| parse_cache(&text)) else { return };
    let age = (now_unix() - file.checked_at).max(0) as u64;
    let polled = Instant::now().checked_sub(Duration::from_secs(age));
    mb.auth = file.auth;
    if !file.repos.is_empty() {
        mb.polled_at = polled;
    }
    for repo in file.repos {
        mb.states.insert(
            repo.repo.clone(),
            RepoState { rows: repo.runs.iter().map(run_row).collect(), runs: repo.runs, etag: repo.etag, error: repo.error },
        );
    }
    mb.watching = mb.states.values().flat_map(|s| &s.runs).filter(|r| r.phase == Phase::Running).map(|r| r.id).collect();
    for cached in file.jobs {
        let finished = mb.states.get(&cached.repo).and_then(|s| s.runs.iter().find(|r| r.id == cached.run_id)).is_some_and(|r| r.finished());
        mb.jobs.insert(
            (cached.repo, cached.run_id),
            JobState { jobs: cached.jobs, etag: cached.etag, fetched_at: if finished { Some(Instant::now()) } else { polled }, loading: false, error: None },
        );
    }
}

/// Mirrors the model's pin into the shell-facing signal, notifying the shell
/// only when it changes.
fn publish_pin(m: &Shared, cx: &mut App) {
    let active = m.borrow().pin.clone();
    if let Some(entity) = pin_entity(cx) {
        entity.update(cx, |signal, cx| {
            if signal.active != active {
                signal.active = active;
                cx.notify();
            }
        });
    }
}

/// Clears the pin and cancels the poller when no panel needs it.
fn clear_pin(m: &Shared, cx: &mut App) -> bool {
    let (had, open) = {
        let mut mb = m.borrow_mut();
        let had = mb.pin.take().is_some();
        (had, mb.opened)
    };
    if !had {
        return false;
    }
    if !open {
        m.borrow_mut().poller = None;
    }
    publish_pin(m, cx);
    m.borrow().views.notify(cx);
    true
}

fn pin_run(m: &Shared, repo: &str, id: u64, cx: &mut App) -> Result<(), String> {
    if plugin_in_bar(crate::state::config(cx).read(cx).get()) {
        return Err(t("The CI status plugin is already in the bar").to_string());
    }
    {
        let mut mb = m.borrow_mut();
        let Some(run) = mb.states.get(repo).and_then(|st| st.runs.iter().find(|r| r.id == id)) else {
            return Err(tf("No run matches {repo} #{run}", &[("repo", &repo), ("run", &id)]));
        };
        if run.phase != Phase::Running {
            return Err(t("That run is not in progress").to_string());
        }
        mb.pin = Some(PinnedRun { repo: repo.to_string(), id });
    }
    publish_pin(m, cx);
    m.borrow().views.notify(cx);
    fetch_jobs(m, repo, id, false, cx);
    Ok(())
}

fn unpin(m: &Shared, cx: &mut App) -> bool {
    clear_pin(m, cx)
}

/// Drops the pin when the plugin is switched off or placed in a bar, so the
/// injected chip never duplicates a bar widget or keeps work alive.
pub(crate) fn sync_bar(cx: &mut App) {
    if !pin_active(cx) {
        return;
    }
    let in_bar = plugin_in_bar(crate::state::config(cx).read(cx).get());
    if !in_bar && crate::plugins::lifecycle::is_on(ID, cx) {
        return;
    }
    if let Some(m) = existing_model() {
        clear_pin(&m, cx);
    } else if let Some(entity) = pin_entity(cx) {
        entity.update(cx, |signal, cx| {
            if signal.active.take().is_some() {
                cx.notify();
            }
        });
    }
}

/// Average progress across a pinned run's jobs: finished jobs count whole,
/// running jobs by their completed steps.
fn pinned_progress(mb: &Model, repo: &str, id: u64) -> Option<f32> {
    let st = mb.jobs.iter().find(|((job_repo, job_id), _)| *job_id == id && job_repo == repo).map(|(_, st)| st)?;
    if st.jobs.is_empty() {
        return None;
    }
    let mut sum = 0.0;
    for job in &st.jobs {
        let job_fraction = if job.finished() {
            1.0
        } else {
            let (done, total) = job.steps_done();
            if total == 0 { 0.0 } else { done as f32 / total as f32 }
        };
        sum += job_fraction;
    }
    Some(sum / st.jobs.len() as f32)
}

/// Notifies about runs that finished since they were seen running.
fn announce(finished: &[(String, Run)], cx: &mut App) {
    for (repo, run) in finished {
        let summary = match run.phase {
            Phase::Success => tf("{workflow} passed in {repo}", &[("workflow", &run.workflow), ("repo", repo)]),
            Phase::Failure => tf("{workflow} failed in {repo}", &[("workflow", &run.workflow), ("repo", repo)]),
            _ => tf("{workflow} was cancelled in {repo}", &[("workflow", &run.workflow), ("repo", repo)]),
        };
        let body = if run.branch.is_empty() { run.title.clone() } else { format!("{} · {}", run.branch, run.title) };
        super::notifications::send(cx, mandara_services::NotificationCommand::Post { app: t("CI status").into(), icon: "workflow".into(), summary, body });
    }
}

/// Repositories fetched at once in one poll (each on its own thread, one
/// shared agent): a poll's latency is a round-trip or two, not one per
/// repository.
const FETCH_PARALLEL: usize = 8;

/// Fetches every repository off the UI thread, `FETCH_PARALLEL` at a time
/// on one shared agent. `etags` aligns with `repos`; a panicked fetch is
/// reported as that repository's failure, never lost.
fn fetch_all(repos: &[String], etags: &[Option<String>], auth: &svc::Auth) -> Vec<(String, Fetch)> {
    let agent = svc::agent();
    let mut results = Vec::with_capacity(repos.len());
    for (chunk_repos, chunk_etags) in repos.chunks(FETCH_PARALLEL).zip(etags.chunks(FETCH_PARALLEL)) {
        let fetched: Vec<Fetch> = std::thread::scope(|scope| {
            let handles: Vec<_> = chunk_repos.iter().zip(chunk_etags.iter()).map(|(r, etag)| {
                let (auth, agent) = (auth, &agent);
                scope.spawn(move || svc::fetch_with(agent, r, auth, etag.as_deref()))
            }).collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Fetch::Failed(t("Couldn't reach GitHub").into()))).collect()
        });
        results.extend(chunk_repos.iter().cloned().zip(fetched));
    }
    results
}

/// Polls every repository off the UI thread when due (or `force`d).
fn poll(m: &Shared, force: bool, cx: &mut App) {
    let cfg = crate::state::config(cx).read(cx).snapshot();
    let raw = cfg.plugins.settings.get(ID).and_then(|settings| settings.get("repos")).and_then(toml::Value::as_str).unwrap_or_default();
    let (repos, etags): (Vec<String>, Vec<Option<String>>) = {
        let mut mb = m.borrow_mut();
        let changed = mb.raw != raw || mb.polled_at.is_none();
        let due = mb.polled_at.is_none_or(|t| t.elapsed() >= mb.cadence());
        if mb.polling || !(force || changed || due) || (!force && !changed && mb.limited().is_some()) {
            return;
        }
        if changed {
            mb.repos = svc::parse_repos(raw);
            mb.raw.clear();
            mb.raw.push_str(raw);
        }
        let repos = mb.repos.clone();
        if repos.is_empty() {
            mb.states.clear();
            mb.jobs.clear();
            mb.watching.clear();
            let pin_cleared = mb.pin.take().is_some();
            mb.polled_at = Some(Instant::now());
            let waiters = std::mem::take(&mut mb.waiters);
            replies::send(&waiters, || mb.status_json().to_string());
            drop(mb);
            if pin_cleared {
                publish_pin(m, cx);
                m.borrow_mut().poller = None;
            }
            return;
        }
        mb.polling = true;
        let etags = repos.iter().map(|r| mb.states.get(r).and_then(|st| st.etag.clone())).collect();
        (repos, etags)
    };
    let m = m.clone();
    m.borrow().views.notify(cx);
    let use_gh = cfg.plugins.setting(ID, "use_gh_token", true);
    let notify = cfg.plugins.setting(ID, "notify", true);
    cx.spawn(async move |cx| {
        let (tx, rx) = async_channel::bounded(1);
        let _ = std::thread::Builder::new().name("mandara-ci".into()).spawn(move || {
            let auth = svc::auth(use_gh);
            let results = fetch_all(&repos, &etags, &auth);
            let _ = tx.send_blocking((auth.source, results));
        });
        let Ok((source, results)) = rx.recv().await else {
            m.borrow_mut().polling = false;
            return;
        };
        cx.update(|cx| {
            let (finished, views, pin_cleared) = {
                let mut mb = m.borrow_mut();
                let had_pin = mb.pin.is_some();
                let finished = mb.absorb(source, results);
                let waiters = std::mem::take(&mut mb.waiters);
                replies::send(&waiters, || mb.status_json().to_string());
                (finished, mb.views.clone(), had_pin && mb.pin.is_none())
            };
            if notify {
                announce(&finished, cx);
            }
            publish_pin(&m, cx);
            if pin_cleared {
                m.borrow_mut().poller = None;
            }
            write_disk_cache(&m);
            let pinned = m.borrow().pin.clone();
            views.notify(cx);
            if let Some(pin) = pinned {
                fetch_jobs(&m, &pin.repo, pin.id, false, cx);
            }
        });
    })
    .detach();
}

/// Marks a view as on screen and keeps polling while any is: every 30 s
/// while a run is going, every 5 minutes otherwise.
fn keep_alive(m: &Shared, window: &Window, cx: &mut App) {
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
            if m.borrow().seen.is_none_or(|t| t.elapsed() > slept + IDLE_GRACE) {
                break;
            }
            cx.update(|cx| {
                poll(&m, false, cx);
                m.borrow().views.notify(cx);
            });
            // Sleep to the next due poll (or the rate limit's reset).
            let wait = {
                let mb = m.borrow();
                let every = mb.cadence();
                let next = mb.polled_at.map_or(every, |t| every.saturating_sub(t.elapsed()));
                next.max(mb.limited().unwrap_or_default()).max(IDLE_GRACE)
            };
            drop(m);
            cx.background_executor().timer(wait).await;
            slept = wait;
        }
        if let Some(m) = weak.upgrade() {
            m.borrow_mut().poller = None;
        }
    }));
}

/// Fetches one run's jobs off the UI thread when stale (or `force`d): a
/// finished run's jobs are fetched once, a running one's re-check on the
/// fast cadence, each with its `ETag`.
fn fetch_jobs(m: &Shared, repo: &str, id: u64, force: bool, cx: &mut App) {
    let use_gh = settings(cx).use_gh;
    let key = (repo.to_string(), id);
    let etag = {
        let mut mb = m.borrow_mut();
        let finished = mb.states.get(repo).and_then(|s| s.runs.iter().find(|r| r.id == id)).is_some_and(|r| r.finished());
        let st = mb.jobs.entry(key.clone()).or_default();
        if st.loading {
            return;
        }
        if !force && ((finished && st.fetched_at.is_some()) || st.fetched_at.is_some_and(|t| t.elapsed() < JOBS_FRESH)) {
            return;
        }
        st.loading = true;
        st.etag.clone()
    };
    m.borrow().views.notify(cx);
    let m = m.clone();
    let thread_key = key.clone();
    cx.spawn(async move |cx| {
        let (tx, rx) = async_channel::bounded(1);
        let _ = std::thread::Builder::new().name("mandara-ci-jobs".into()).spawn(move || {
            let auth = svc::auth(use_gh);
            let fetch = svc::fetch_jobs_with(&svc::agent(), &thread_key.0, thread_key.1, &auth, etag.as_deref());
            let _ = tx.send_blocking((thread_key, fetch));
        });
        let Ok((key, fetch)) = rx.recv().await else {
            m.borrow_mut().jobs.entry(key).or_default().loading = false;
            return;
        };
        cx.update(|cx| {
            let views = {
                let mut mb = m.borrow_mut();
                mb.absorb_jobs(&key, fetch);
                mb.views.clone()
            };
            write_disk_cache(&m);
            views.notify(cx);
        });
    })
    .detach();
}

/// Opens a repository's page in place of the overview.
fn open_repo(m: &Shared, repo: String, cx: &mut App) {
    let mut mb = m.borrow_mut();
    mb.page = Page::Repo(repo);
    mb.nav_at = Some(Instant::now());
    mb.nav_to_page = true;
    drop(mb);
    m.borrow().views.notify(cx);
}

/// Opens a run's page (fetching its jobs) in place of the current page.
fn open_run(m: &Shared, repo: String, id: u64, cx: &mut App) {
    {
        let mut mb = m.borrow_mut();
        mb.page = Page::Run(repo.clone(), id);
        mb.nav_at = Some(Instant::now());
        mb.nav_to_page = true;
    }
    fetch_jobs(m, &repo, id, false, cx);
    m.borrow().views.notify(cx);
}

/// Returns from the current page to the one above it.
fn go_back(m: &Shared, cx: &mut App) {
    let mut mb = m.borrow_mut();
    mb.page = parent_page(&mb.page);
    mb.nav_at = Some(Instant::now());
    mb.nav_to_page = false;
    drop(mb);
    m.borrow().views.notify(cx);
}

/// Wraps a page body with the navigation transition's offset and fade.
fn nav_wrap(el: AnyElement, dx: f32, opacity: f32) -> AnyElement {
    div()
        .relative()
        .when(dx != 0.0, |el| el.left(px(dx)))
        .when(opacity < 1.0, |el| el.opacity(opacity))
        .child(el)
        .into_any_element()
}

fn phase_color(p: Phase, palette: &MandaraPalette) -> Color {
    readable(
        match p {
            Phase::Running => palette.primary,
            Phase::Success => palette.success_emerald,
            Phase::Failure => palette.urgent_coral,
            Phase::Cancelled => palette.on_surface_variant,
        },
        palette,
    )
}

fn phase_icon(p: Phase) -> &'static str {
    match p {
        Phase::Running => "timer",
        Phase::Success => "check",
        Phase::Failure => "close",
        Phase::Cancelled => "minus",
    }
}

fn phase_fit(p: Phase) -> BadgeFit {
    match p {
        Phase::Running => BADGE_RUNNING,
        Phase::Success => BADGE_PASSED,
        Phase::Failure => BADGE_FAILED,
        Phase::Cancelled => BADGE_CANCELLED,
    }
}

/// A state's pastel: its colour at the desktop stats cards' lightness.
fn phase_pastel(p: Phase, palette: &MandaraPalette) -> Color {
    let base = match p {
        Phase::Running => palette.primary,
        Phase::Success => palette.success_emerald,
        Phase::Failure => palette.urgent_coral,
        Phase::Cancelled => palette.on_surface_variant,
    };
    Color::oklch(PASTEL_L, PASTEL_C, base.hue())
}

/// A glyph fitted into its state's shape on the state's pastel, with dark
/// ink in both themes (the shared badge drawing, with this fill).
fn phase_badge(p: Phase, icon_name: &'static str, side: f32, palette: &MandaraPalette) -> Div {
    badge_in_fit(phase_fit(p), phase_pastel(p, palette), icon_name, side)
}

/// [`phase_badge`] with a chosen fit (a queued job wears the queued
/// square while its phase is still running).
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

/// A quiet tonal line inside a page (an error, the rate limit, loading).
fn note(glyph: &'static str, msg: String, tint: Color, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(NOTE_H))
        .px(px(NOTE_PAD_X_PX))
        .rounded(px(crate::style::radius(NOTE_RADIUS_PX)))
        .row()
        .items_center()
        .gap(px(NOTE_GAP_PX))
        .bg(tint.with_alpha(alpha(NOTE_FILL, palette)).hsla())
        .text_size(px(text::BODY_S))
        .text_color(palette.on_surface_variant.hsla())
        .child(icon(glyph, NOTE_ICON_PX, tint))
        .child(div().min_w(px(0.0)).truncate().child(msg))
        .into_any_element()
}

/// The rate-limit note, while GitHub's reset is still ahead.
fn limit_note(mb: &Model, palette: &MandaraPalette) -> Option<AnyElement> {
    let wait = mb.limited()?;
    let minutes = wait.as_secs().div_ceil(SECS_PER_MIN).max(1);
    Some(note("timer", tf("GitHub's rate limit was reached; checking again in {minutes} min", &[("minutes", &minutes)]), readable(palette.warning_amber, palette), palette))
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

/// The strip's colours for a run: primary (Fetch's band) unless it
/// failed, when the coral at strip lightness carries it.
fn strip_colors(run: &Run, palette: &MandaraPalette) -> (Color, Color, bool) {
    if run.phase == Phase::Failure {
        let hue = palette.urgent_coral.hue();
        (Color::oklch(STRIP_BAD_L, STRIP_BAD_C, hue), Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_INK_C, hue), true)
    } else {
        (palette.primary, palette.on_primary, false)
    }
}

/// The strip statement pill: contrasting fill, one line naming the run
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

/// The primary strip: one run at poster size — its clock or duration,
/// a dark pill naming it, and the figure that matters at the right
/// (job progress while it runs, its number once finished). Clickable on
/// the overview, where it opens the run's page.
fn strip_el(
    repo: &str,
    run: &Run,
    row: &RunRow,
    mb: &Model,
    palette: &MandaraPalette,
    mono: &SharedString,
    now: i64,
    clickable: bool,
    m: &Shared,
) -> (AnyElement, f32) {
    let (fill, ink, bad) = strip_colors(run, palette);
    let on_tint = ink.with_alpha(0.62);
    let jobs = mb.jobs.get(&(repo.to_string(), run.id)).filter(|st| !st.jobs.is_empty());
    let eyebrow = match run.phase {
        Phase::Running => t("Running now").to_uppercase(),
        Phase::Success => if clickable { t("Latest run · passed").to_uppercase() } else { t("Passed").to_uppercase() },
        Phase::Failure => if clickable { t("Latest run · failed").to_uppercase() } else { t("Failed").to_uppercase() },
        Phase::Cancelled => if clickable { t("Latest run · cancelled").to_uppercase() } else { t("Cancelled").to_uppercase() },
    };
    let big = if run.phase == Phase::Running { clock(run.duration(now)) } else { format_duration(run.duration(0).max(0) as u64) };
    // The pill stays short enough for the strip's main column: while
    // running it names the workflow and number (the sub-line under the
    // giant word carries the branch), once finished it just states the
    // verdict and when (the side big shows the number).
    let pill_text = if run.phase == Phase::Running {
        format!("{} · #{}", run.workflow, run.run_number)
    } else if run.phase == Phase::Failure {
        let failed_step = jobs.and_then(|st| st.jobs.iter().find(|j| j.phase == Phase::Failure)).and_then(|j| j.steps.iter().find(|s| s.phase == Phase::Failure));
        match failed_step {
            Some(step) => tf("Failed at {step}", &[("step", &step.name)]),
            None => format!("{} {}", t("Failed"), row.when),
        }
    } else if run.phase == Phase::Success {
        tf("Passed {when}", &[("when", &row.when)])
    } else {
        tf("Cancelled {when}", &[("when", &row.when)])
    };
    let (side_eyebrow, side_big, side_sub) = if run.phase == Phase::Running {
        let progress = jobs.and_then(|st| {
            let running = st.jobs.iter().find(|j| j.phase == Phase::Running)?;
            let (done, total) = running.steps_done();
            let current = running.steps.iter().position(|s| s.phase == Phase::Running).map(|i| i + 1).unwrap_or(done);
            Some((tf("Step {n} of {total}", &[("n", &current), ("total", &total)]), if total == 0 { 0 } else { done * 100 / total.max(1) }))
        });
        match progress {
            Some((sub, pct)) => (t("Job progress").to_uppercase(), format!("{pct}%"), sub.to_uppercase()),
            None => match jobs {
                Some(st) => {
                    let done = st.jobs.iter().filter(|j| j.finished()).count();
                    let total = st.jobs.len();
                    let pct = if total == 0 { 0 } else { done * 100 / total.max(1) };
                    (t("Job progress").to_uppercase(), format!("{pct}%"), tf("{done} of {total} jobs", &[("done", &done), ("total", &total)]).to_uppercase())
                }
                None => (t("Job progress").to_uppercase(), "—".to_string(), t("Reading jobs…").to_uppercase()),
            },
        }
    } else {
        (repo.rsplit('/').next().unwrap_or(repo).to_uppercase(), format!("#{}", run.run_number), tf("{event} event", &[("event", &run.event)]).to_uppercase())
    };
    let big_w = big.chars().count() as f32 * STRIP_BIG_PX * STRIP_BIG_CHAR_W;
    let pill_w = pill_text.chars().count() as f32 * FOOTER_TEXT_PX * STRIP_PILL_CHAR_W + FOOTER_BTN_PAD * 2.0;
    let inner_w = PANEL_W - PAD * 2.0 - STRIP_PAD_PX * 2.0;
    let wrapped = big_w + tokens::MD + pill_w + STRIP_SIDE_EST_W > inner_w;
    let pill = if bad { strip_pill(pill_text, ink, fill) } else { strip_pill(pill_text, palette.on_primary, palette.primary) };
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
        .text_color(on_tint.hsla())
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
                    .child(div().flex_1().min_w(px(0.0)).flex().child(pill))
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
    let strip_h = STRIP_PAD_PX * 2.0 + main_h.max(STRIP_SIDE_H);
    let side = div()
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
                .child(phase_badge(run.phase, phase_icon(run.phase), STRIP_SIDE_BADGE_PX, palette))
                .child(
                    div()
                        .min_w(px(0.0))
                        .max_w(px(STRIP_SIDE_EYEBROW_MAX_W))
                        .truncate()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(on_tint.hsla())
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
                .text_color(on_tint.hsla())
                .child(side_sub),
        );
    let base = div()
        .relative()
        .overflow_hidden()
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
        .child(div().relative().h_full().p(px(STRIP_PAD_PX)).row().items_center().child(main).child(side));
    let el = if clickable {
        let hover_fill = if bad {
            Color::oklch((STRIP_BAD_L + STRIP_HOVER_LIFT).min(0.95), STRIP_BAD_C, palette.urgent_coral.hue())
        } else {
            Color::oklch((palette.primary.lightness() + STRIP_HOVER_LIFT).min(0.95), palette.primary.chroma(), palette.primary.hue())
        };
        let click_m = m.clone();
        let click_repo = repo.to_string();
        let click_id = run.id;
        base.id(named_id("ci-strip", repo, run.id))
            .cursor_pointer()
            .hover(move |s| s.bg(hover_fill.hsla()))
            .on_click(move |_, _, cx| open_run(&click_m, click_repo.clone(), click_id, cx))
            .into_any_element()
    } else {
        base.into_any_element()
    };
    (el, strip_h)
}

/// The overall state as the poster's giant word: the state at the left,
/// its figure at the right, the sub-line underneath saying where the
/// strip's run stands.
fn giant_word(mb: &Model, mono: &SharedString, palette: &MandaraPalette) -> (AnyElement, f32) {
    let total = mb.repos.len();
    let (passing, failing, running) = summary(mb);
    let errored = mb.repos.iter().filter(|repo| mb.states.get(*repo).is_some_and(|s| s.error.is_some())).count();
    let checked = mb.polled_at.map(|t| tf("checked {span} ago", &[("span", &super::panel_fx::duration_short(t.elapsed().as_secs() as i64))]));
    let fig = format!("{passing:02} / {total:02}");
    let strip = mb.strip_run().and_then(|(repo, id)| mb.run_of(&repo, id).map(|(run, row)| (repo, run, row)));
    let (word, right, bad, fig_text, sub_left, sub_right) = if total == 0 {
        ("Nothing watched".to_string(), t("yet").to_string(), false, "00 / 00".to_string(), t("Studio → Plugins → CI status").to_string(), t("Studio").to_uppercase())
    } else if failing > 0 {
        let failed_repo = mb.repos.iter().find(|repo| mb.states.get(*repo).and_then(|s| s.runs.first()).is_some_and(|r| r.phase == Phase::Failure));
        let sub_left = failed_repo
            .and_then(|repo| mb.states.get(repo).and_then(|s| s.rows.first()).map(|row| (repo.clone(), row.when.to_string())))
            .map(|(repo, when)| format!("{repo} · {when}"))
            .unwrap_or_default();
        (
            t("Failing").to_string(),
            tf("{count} of {total}", &[("count", &failing), ("total", &total)]),
            true,
            fig.clone(),
            sub_left,
            tf("{count} failed", &[("count", &failing)]).to_uppercase(),
        )
    } else if errored > 0 {
        let sub_left = mb
            .repos
            .iter()
            .find_map(|repo| mb.states.get(repo).and_then(|s| s.error.clone()))
            .unwrap_or_default();
        (t("Attention").to_string(), fig.clone(), true, fig.clone(), sub_left, t("Attention").to_uppercase())
    } else if running > 0 {
        // The strip already carries the run's name, number and ticking
        // clock; the sub-line says what the run is.
        let sub_left = strip.as_ref().map(|(_, _, row)| row.title.to_string()).unwrap_or_default();
        let repos_running = mb
            .repos
            .iter()
            .filter(|repo| mb.states.get(*repo).is_some_and(|s| s.runs.iter().any(|r| r.phase == Phase::Running)))
            .count();
        (t("Running").to_string(), tf("{count} live", &[("count", &running)]), false, format!("{repos_running:02} / {total:02}"), sub_left, t("Running").to_uppercase())
    } else if mb.polled_at.is_none() {
        (t("Checking…").to_string(), fig.clone(), false, fig.clone(), t("Checking your repositories").to_string(), t("GitHub Actions").to_uppercase())
    } else if passing == total {
        (
            t("All good").to_string(),
            fig.clone(),
            false,
            fig.clone(),
            checked.clone().map(|c| tf("Nothing running · {checked}", &[("checked", &c)])).unwrap_or_else(|| t("Nothing running").to_string()),
            t("Passed").to_uppercase(),
        )
    } else {
        (
            t("Nothing running").to_string(),
            fig.clone(),
            false,
            fig.clone(),
            checked.clone().map(|c| tf("Nothing running · {checked}", &[("checked", &c)])).unwrap_or_else(|| t("Nothing running").to_string()),
            t("Passed").to_uppercase(),
        )
    };
    let chars = word.chars().count() + right.chars().count() + 4;
    let inner_w = PANEL_W - PAD * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let giant_h = size_px * GIANT_LEADING;
    let right_color = if bad { readable(palette.urgent_coral, palette) } else { readable(palette.primary, palette) };
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(t("Overall state").to_string(), Some(fig_text), mono, palette))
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
                        .child(tick(if bad { readable(palette.urgent_coral, palette) } else { readable(palette.primary, palette) }))
                        .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(sub_left)),
                )
                .child(
                    div()
                        .flex_none()
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(tick(pastel(palette, 70)))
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

/// A pastel by hue turn from the accent (the right sub-line's tick).
fn pastel(palette: &MandaraPalette, turn: u32) -> Color {
    mandara_theme::Color::oklch(0.82, 0.09, palette.primary.hue() + turn as f32)
}

/// The repositories' numbers: latest-passed, latest-failed, runs going.
fn summary(mb: &Model) -> (usize, usize, usize) {
    let (mut passing, mut failing) = (0, 0);
    for repo in &mb.repos {
        match mb.states.get(repo).and_then(|s| s.runs.first()).map(|r| r.phase) {
            Some(Phase::Success) => passing += 1,
            Some(Phase::Failure) => failing += 1,
            _ => {}
        }
    }
    (passing, failing, mb.running())
}

/// Stable element ids for the clickable rows (state lives in the model).
fn named_id(prefix: &'static str, key: &str, n: u64) -> ElementId {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (key, n).hash(&mut h);
    ElementId::NamedInteger(SharedString::new_static(prefix), h.finish())
}

/// Opens a URL in the browser, off the UI thread.
fn open_url(url: String) {
    std::thread::spawn(move || {
        if let Err(err) = mandara_services::session::open_uri(&url) {
            tracing::warn!("ci: opening {url}: {err}");
        }
    });
}

/// An oversized footer pill (Fetch's footer pair): tonal for Refresh,
/// filled primary for the page's Open action.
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

/// A page identity: big badge, mono eyebrow, title, sub-line.
#[allow(clippy::too_many_arguments)]
fn identity(
    badge: Div,
    eyebrow: String,
    title: String,
    sub: String,
    mono: &SharedString,
    palette: &MandaraPalette,
    title_px: f32,
    title_line_h: f32,
    lines: usize,
    sub_mono: bool,
) -> (AnyElement, f32) {
    let col_h = EYEBROW_H + BLOCK_GAP / 2.0 + title_line_h * lines as f32 + BLOCK_GAP / 2.0 + IDENTITY_SUB_H;
    let h = IDENTITY_BADGE_PX.max(col_h);
    let sub_el = div()
        .mt(px(BLOCK_GAP / 2.0))
        .h(px(IDENTITY_SUB_H))
        .text_size(px(text::BODY_S))
        .text_color(palette.on_surface_variant.hsla())
        .truncate()
        .when(sub_mono, |el| el.font_family(mono.clone()))
        .child(sub);
    let el = div()
        .h(px(h))
        .flex_none()
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(badge)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(EYEBROW_H))
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(eyebrow.to_uppercase()),
                )
                .child(
                    div()
                        .mt(px(BLOCK_GAP / 2.0))
                        .text_size(px(title_px))
                        .line_height(px(title_line_h))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .child(title),
                )
                .child(sub_el),
        )
        .into_any_element();
    (el, h)
}

/// The back pill row at a detail page's top (OpenCode Go's own shape), with
/// an optional trailing action (the live run's pin toggle).
fn back_row(label: String, trailing: Option<AnyElement>, m: &Shared, palette: &MandaraPalette) -> (AnyElement, f32) {
    let back_m = m.clone();
    let el = div()
        .h(px(PILL_H_PX))
        .flex_none()
        .row()
        .items_center()
        .justify_between()
        .child(pill_button("ci-back", Some(dir_icon("chevron-left")), label, readable(palette.primary, palette), palette, move |_, cx| go_back(&back_m, cx)))
        .when_some(trailing, |el, trailing| el.child(trailing))
        .into_any_element();
    (el, PILL_H_PX)
}

/// One repository as a separated pill button on the overview.
fn repo_pill(repo: &str, mb: &Model, palette: &MandaraPalette, mono: &SharedString, m: &Shared) -> AnyElement {
    let st = mb.states.get(repo);
    let (phase, glyph, word) = match st.and_then(|s| s.runs.first().zip(s.rows.first())) {
        Some((run, row)) => (run.phase, phase_icon(run.phase), row.status.to_string()),
        None => (
            Phase::Cancelled,
            "workflow",
            if mb.polled_at.is_none() {
                t("Checking…").to_string()
            } else if st.is_some_and(|s| s.error.is_some()) {
                t("Couldn't check").to_string()
            } else {
                t("No runs yet").to_string()
            },
        ),
    };
    let (owner, name) = repo.split_once('/').unwrap_or(("", repo));
    let hover = palette.on_surface.with_alpha(alpha(PILL_HOVER, palette));
    let click_m = m.clone();
    let click_repo = repo.to_string();
    div()
        .id(named_id("ci-repo", repo, 0))
        .h(px(REPO_PILL_H))
        .flex_none()
        .px(px(tokens::SM))
        .pr(px(tokens::MD))
        .rounded_full()
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .bg(palette.surface_container_high.hsla())
        .cursor_pointer()
        .hover(move |s| s.bg(hover.hsla()))
        .on_click(move |_, _, cx| open_repo(&click_m, click_repo.clone(), cx))
        .child(phase_badge(phase, glyph, REPO_BADGE_PX, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .ltr_row()
                .items_center()
                .gap(px(tokens::XS))
                .child(div().flex_none().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(format!("{owner}/")))
                .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::TITLE)).font_weight(FontWeight::BOLD).text_color(palette.on_surface.hsla()).child(name.to_string())),
        )
        .child(
            div()
                .flex_none()
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(word.to_uppercase()),
        )
        .child(icon(dir_icon("chevron-right"), CHEVRON_PX, palette.on_surface_variant))
        .into_any_element()
}

/// The status dot and word at a run pill's right (meaning never by
/// colour alone: the word is always there).
fn run_word(phase: Phase, word: &str, mono: &SharedString, palette: &MandaraPalette) -> Div {
    let tint = phase_color(phase, palette);
    div()
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .child(div().size(px(PHASE_DOT_PX)).flex_none().rounded_full().bg(tint.hsla()))
        .child(div().font_family(mono.clone()).text_size(px(text::CAPTION)).font_weight(FontWeight::BOLD).text_color(tint.hsla()).child(word.to_uppercase()))
}

/// One run as a separated pill button on a repository page.
fn run_pill(repo: &str, run: &Run, row: &RunRow, palette: &MandaraPalette, mono: &SharedString, now: i64, m: &Shared) -> AnyElement {
    let hover = palette.on_surface.with_alpha(alpha(PILL_HOVER, palette));
    // Running durations tick in the open panel; finished ones are fixed.
    let duration: SharedString = if run.phase == Phase::Running { clock(run.duration(now)).into() } else { row.duration.clone() };
    let click_m = m.clone();
    let click_repo = repo.to_string();
    let click_id = run.id;
    div()
        .id(named_id("ci-run", repo, run.id))
        .h(px(RUN_PILL_H))
        .flex_none()
        .px(px(tokens::SM))
        .pr(px(tokens::MD))
        .rounded_full()
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .bg(palette.surface_container_high.hsla())
        .cursor_pointer()
        .hover(move |s| s.bg(hover.hsla()))
        .on_click(move |_, _, cx| open_run(&click_m, click_repo.clone(), click_id, cx))
        .child(phase_badge(run.phase, phase_icon(run.phase), RUN_BADGE_PX, palette))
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
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .child(row.title.clone()),
                )
                .child(div().min_w(px(0.0)).truncate().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(row.meta.clone())),
        )
        .child(
            div()
                .w(px(RUN_META_W_PX))
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(LINE_GAP_PX))
                .font_features(tabular_nums())
                .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(ltr_isolate(&duration)))
                .child(run_word(run.phase, &row.status, mono, palette)),
        )
        .child(icon(dir_icon("chevron-right"), CHEVRON_PX, palette.on_surface_variant))
        .into_any_element()
}

/// One step row under its job.
fn step_row(step: &svc::Step, palette: &MandaraPalette, mono: &SharedString, now: i64) -> AnyElement {
    let (glyph, glyph_color, name_color, name_weight, time) = match step.phase {
        Phase::Success => (
            "check",
            readable(palette.success_emerald, palette),
            palette.on_surface_variant,
            FontWeight::NORMAL,
            format_duration(step.duration(now).max(0) as u64),
        ),
        Phase::Failure => (
            "close",
            readable(palette.urgent_coral, palette),
            palette.on_surface,
            FontWeight::SEMIBOLD,
            format_duration(step.duration(now).max(0) as u64),
        ),
        Phase::Running => (
            "timer",
            readable(palette.primary, palette),
            palette.on_surface,
            FontWeight::SEMIBOLD,
            clock(step.duration(now)),
        ),
        Phase::Cancelled => ("minus", palette.on_surface_variant, palette.on_surface_variant.with_alpha(STEP_PENDING_ALPHA), FontWeight::NORMAL, "—".to_string()),
    };
    let time_color = if step.phase == Phase::Running { readable(palette.primary, palette) } else { palette.on_surface_variant };
    div()
        .h(px(STEP_ROW_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(STEP_GAP_PX))
        .child(icon(glyph, STEP_GLYPH_PX, glyph_color))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(text::BODY_S))
                .font_weight(name_weight)
                .text_color(name_color.hsla())
                .child(step.name.clone()),
        )
        .child(
            div()
                .flex_none()
                .font_family(mono.clone())
                .font_features(tabular_nums())
                .text_size(px(text::CAPTION))
                .text_color(time_color.hsla())
                .child(ltr_isolate(&time)),
        )
        .into_any_element()
}

/// A run's jobs: one row per job, steps under the job that is running
/// or failed, with the column's exact height.
fn job_rows(jobs: &[Job], palette: &MandaraPalette, mono: &SharedString, now: i64) -> (AnyElement, f32) {
    let mut blocks: Vec<(AnyElement, f32)> = Vec::with_capacity(jobs.len());
    for job in jobs {
        let dur = if job.started_at == 0 { "—".to_string() } else if job.phase == Phase::Running { clock(job.duration(now)) } else { format_duration(job.duration(now).max(0) as u64) };
        let word = phase_label(job.phase, job.conclusion.as_deref(), job.status == "in_progress");
        let row = div()
            .h(px(JOB_ROW_H))
            .flex_none()
            .px(px(tokens::SM))
            .rounded(px(crate::style::radius(JOB_RADIUS_PX)))
            .row()
            .items_center()
            .gap(px(JOB_INNER_GAP_PX))
            .bg(palette.surface_container_low.hsla())
            .child(if job.status == "queued" {
                badge_in_fit(BADGE_QUEUED, phase_pastel(job.phase, palette), "clock", JOB_BADGE_PX)
            } else {
                phase_badge(job.phase, phase_icon(job.phase), JOB_BADGE_PX, palette)
            })
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_size(px(text::BODY_S))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.on_surface.hsla())
                    .child(job.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .row()
                    .items_baseline()
                    .gap(px(tokens::SM))
                    .child(
                        div()
                            .font_family(mono.clone())
                            .text_size(px(text::CAPTION))
                            .font_weight(FontWeight::BOLD)
                            .text_color(palette.on_surface_variant.hsla())
                            .child(word.to_uppercase()),
                    )
                    .child(
                        div()
                            .font_features(tabular_nums())
                            .text_size(px(text::BODY_S))
                            .text_color(palette.on_surface.hsla())
                            .child(ltr_isolate(&dur)),
                    ),
            )
            .into_any_element();
        if matches!(job.phase, Phase::Running | Phase::Failure) && !job.steps.is_empty() {
            let steps_h = STEP_TOP_GAP_PX + STEP_ROW_H * job.steps.len() as f32;
            let steps = div()
                .ml(px(STEP_INDENT_PX))
                .mt(px(STEP_TOP_GAP_PX))
                .flex()
                .flex_col()
                .children(job.steps.iter().map(|s| step_row(s, palette, mono, now)))
                .into_any_element();
            blocks.push((div().flex().flex_col().child(row).child(steps).into_any_element(), JOB_ROW_H + steps_h));
        } else {
            blocks.push((row, JOB_ROW_H));
        }
    }
    let h: f32 = blocks.iter().map(|b| b.1).sum::<f32>() + JOB_GAP * blocks.len().saturating_sub(1) as f32;
    (
        div().flex().flex_col().gap(px(JOB_GAP)).children(blocks.into_iter().map(|b| b.0)).into_any_element(),
        h,
    )
}

/// The overview page: header, giant word, strip, repositories, footer.
fn overview_view(mb: &Model, palette: &MandaraPalette, mono: &SharedString, now: i64, m: &Shared) -> (AnyElement, f32) {
    let mut blocks: Vec<(AnyElement, f32)> = Vec::new();
    let checked = mb.polled_at.map(|t| tf("checked {span} ago", &[("span", &super::panel_fx::duration_short(t.elapsed().as_secs() as i64))]));
    let subtitle = match (mb.repos.is_empty(), mb.running(), &checked) {
        (true, _, _) => t("No repositories yet").to_string(),
        (false, _, None) => t("Checking…").to_string(),
        (false, 0, Some(c)) => tf("Nothing running · {checked}", &[("checked", c)]),
        (false, n, Some(c)) => tf("{count} running · {checked}", &[("count", &n), ("checked", c)]),
    };
    let refresh_m = m.clone();
    let head = div()
        .h(px(HEADER_ROW_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(HEADER_GAP_PX))
        .child(shape_badge("workflow", HEADER_BADGE_PX, BADGE_APP, 0, palette))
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
                        .child(t("GitHub Actions").to_uppercase()),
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
        .child(icon_button("ci-refresh", "refresh", REFRESH_BTN_PX, palette.on_surface_variant, Some(palette.surface_container_high), move |_, cx| poll(&refresh_m, true, cx)))
        .into_any_element();
    blocks.push((head, HEADER_ROW_H));

    let (giant, giant_h) = giant_word(mb, mono, palette);
    blocks.push((giant, giant_h));

    if let Some((repo, id)) = mb.strip_run()
        && let Some((run, row)) = mb.run_of(&repo, id)
    {
        blocks.push(strip_el(&repo, run, row, mb, palette, mono, now, true, m));
    }
    if let Some(note_el) = limit_note(mb, palette) {
        blocks.push((note_el, NOTE_H));
    }

    if mb.repos.is_empty() {
        blocks.push((empty_state("workflow", t("No repositories to watch"), t("Add owner/name repositories in Studio → Plugins → CI status"), EMPTY_H, palette).into_any_element(), EMPTY_H));
        blocks.push((
            footer_row(t("Repositories come from Studio settings").to_string(), mono, palette, vec![refresh_pill("ci-foot-refresh", t("Refresh").to_string(), m, palette)]),
            FOOTER_BTN_H,
        ));
    } else {
        blocks.push((eyebrow_row(t("Repositories").to_string(), Some(format!("{:02}", mb.repos.len())), mono, palette).into_any_element(), EYEBROW_H));
        let pills: Vec<AnyElement> = mb.repos.iter().map(|repo| repo_pill(repo, mb, palette, mono, m)).collect();
        let total = REPO_PILL_H * pills.len() as f32 + REPO_PILL_GAP * pills.len().saturating_sub(1) as f32;
        let shown = total.min(LIST_MAX_H);
        let fill = crate::shell::frame_color(palette);
        let list = div()
            .relative()
            .h(px(shown))
            .flex_none()
            .child(div().id("ci-repos").size_full().overflow_y_scroll().flex().flex_col().gap(px(REPO_PILL_GAP)).children(pills))
            .when(total > LIST_MAX_H + SIZE_EPSILON_PX, |el| el.child(div().absolute().left_0().right_0().bottom_0().h(px(LIST_FADE_PX)).bg(oklab_gradient(ANGLE_DOWN_DEG, fill.with_alpha(0.0), fill))))
            .into_any_element();
        blocks.push((list, shown));
        blocks.push((
            footer_row(t("Click a repository — or the strip — to open a page").to_string(), mono, palette, vec![refresh_pill("ci-foot-refresh", t("Refresh").to_string(), m, palette)]),
            FOOTER_BTN_H,
        ));
    }
    if let Some(line) = match mb.auth {
        Some(AuthSource::GhCli) => Some(t("Signed in through the gh CLI")),
        Some(AuthSource::Env) => Some(t("Using the GITHUB_TOKEN variable")),
        Some(AuthSource::Anonymous) => Some(t("Anonymous: public repositories, 60 requests an hour")),
        None => None,
    } {
        blocks.push((div().h(px(FOOTER_H)).flex_none().flex().justify_center().child(caption(line, palette)).into_any_element(), FOOTER_H));
    }
    column(blocks)
}

/// A repository's page: back pill, identity, its recent runs as pills.
fn repo_view(mb: &Model, repo: &str, palette: &MandaraPalette, mono: &SharedString, now: i64, m: &Shared) -> (AnyElement, f32) {
    let mut blocks: Vec<(AnyElement, f32)> = Vec::new();
    blocks.push(back_row(t("CI status").to_string(), None, m, palette));
    let st = mb.states.get(repo);
    let latest = st.and_then(|s| s.runs.first().zip(s.rows.first()));
    let (phase, glyph) = latest.map(|(run, _)| (run.phase, phase_icon(run.phase))).unwrap_or((Phase::Cancelled, "workflow"));
    let (owner, name) = repo.split_once('/').unwrap_or(("", repo));
    let sub = match latest {
        Some((run, _)) => tf(
            "{count} recent runs · latest {status}",
            &[("count", &st.map(|s| s.runs.len()).unwrap_or(0)), ("status", &status_label(run).to_lowercase())],
        ),
        None => t("No runs yet").to_string(),
    };
    blocks.push(identity(phase_badge(phase, glyph, IDENTITY_BADGE_PX, palette), owner.to_string(), name.to_string(), sub, mono, palette, IDENTITY_TITLE_PX, IDENTITY_TITLE_PX * IDENTITY_LEADING, 1, false));
    if let Some(note_el) = limit_note(mb, palette) {
        blocks.push((note_el, NOTE_H));
    }
    if let Some(e) = st.and_then(|s| s.error.clone()) {
        blocks.push((note("alert", e, readable(palette.urgent_coral, palette), palette), NOTE_H));
    }
    let count = st.map(|s| s.runs.len()).unwrap_or(0);
    blocks.push((eyebrow_row(t("Recent runs").to_string(), Some(format!("{count:02}")), mono, palette).into_any_element(), EYEBROW_H));
    match st {
        Some(s) if !s.runs.is_empty() => {
            let pills: Vec<AnyElement> = s.runs.iter().zip(&s.rows).map(|(run, row)| run_pill(repo, run, row, palette, mono, now, m)).collect();
            let h = RUN_PILL_H * pills.len() as f32 + RUN_PILL_GAP * pills.len().saturating_sub(1) as f32;
            blocks.push((div().flex().flex_col().gap(px(RUN_PILL_GAP)).children(pills).into_any_element(), h));
        }
        Some(_) => blocks.push((note("workflow", t("No workflow runs yet").into(), palette.on_surface_variant, palette), NOTE_H)),
        None => blocks.push((note("timer", t("Checking…").into(), palette.on_surface_variant, palette), NOTE_H)),
    }
    let repo_url = format!("https://github.com/{repo}/actions");
    blocks.push((
        footer_row(
            t("Click a run to see its jobs and steps").to_string(),
            mono,
            palette,
            vec![
                refresh_pill("ci-repo-refresh", t("Refresh").to_string(), m, palette),
                footer_pill("ci-repo-open", "external", t("Open repository").to_string(), palette.primary, palette.on_primary, move |_, _| open_url(repo_url.clone())).into_any_element(),
            ],
        ),
        FOOTER_BTN_H,
    ));
    column(blocks)
}

/// A run's page: back pill, identity, the run's own strip, and its jobs
/// with the running (or failed) job's steps — fetched on demand, cached
/// once finished.
fn run_view(mb: &Model, repo: &str, id: u64, palette: &MandaraPalette, mono: &SharedString, now: i64, m: &Shared, pin_available: bool) -> (AnyElement, f32) {
    let (run, row) = mb.run_of(repo, id).expect("validated by the caller");
    let mut blocks: Vec<(AnyElement, f32)> = Vec::new();
    let pin_action = if pin_available && run.phase == Phase::Running {
        let pinned = mb.pin.as_ref().is_some_and(|pin| pin.repo == repo && pin.id == id);
        let pin_m = m.clone();
        let pin_repo = repo.to_string();
        let (glyph, label) = if pinned { ("pin-off", t("Unpin from bar")) } else { ("pin", t("Pin to bar")) };
        Some(
            pill_button("ci-pin", Some(glyph), label, readable(palette.primary, palette), palette, move |_, cx| {
                if pinned {
                    unpin(&pin_m, cx);
                } else {
                    let _ = pin_run(&pin_m, &pin_repo, id, cx);
                }
            })
            .into_any_element(),
        )
    } else {
        None
    };
    blocks.push(back_row(t("CI status").to_string(), pin_action, m, palette));
    let title: String = row.title.chars().take(RUN_TITLE_CHARS * RUN_TITLE_MAX_LINES).collect();
    let lines = (row.title.chars().count().div_ceil(RUN_TITLE_CHARS)).clamp(1, RUN_TITLE_MAX_LINES);
    let eyebrow = if run.branch.is_empty() { repo.to_string() } else { format!("{repo} · {}", run.branch) };
    let sub = format!("{} · #{} · {}", run.event, run.run_number, row.when);
    blocks.push(identity(phase_badge(run.phase, phase_icon(run.phase), IDENTITY_BADGE_PX, palette), eyebrow, title, sub, mono, palette, RUN_TITLE_PX, RUN_TITLE_LINE_H, lines, true));
    blocks.push(strip_el(repo, run, row, mb, palette, mono, now, false, m));

    let key = (repo.to_string(), id);
    let entry = mb.jobs.get(&key);
    let summary = entry.and_then(|st| {
        if st.jobs.is_empty() {
            None
        } else {
            let count = |pred: &dyn Fn(&Job) -> bool| st.jobs.iter().filter(|j| pred(j)).count();
            let mut parts: Vec<String> = Vec::new();
            for (n, label) in [
                (count(&|j: &Job| j.phase == Phase::Success), t("Passed")),
                (count(&|j: &Job| j.phase == Phase::Failure), t("Failed")),
                (count(&|j: &Job| j.phase == Phase::Running && j.status != "queued"), t("Running")),
                (count(&|j: &Job| j.phase == Phase::Running && j.status == "queued"), t("Queued")),
                (count(&|j: &Job| j.phase == Phase::Cancelled), t("Cancelled")),
            ] {
                if n > 0 {
                    parts.push(format!("{n} {}", label.to_lowercase()));
                }
            }
            Some(parts.join(" · "))
        }
    });
    blocks.push((eyebrow_row(t("Jobs").to_string(), summary, mono, palette).into_any_element(), EYEBROW_H));

    match entry {
        Some(st) if !st.jobs.is_empty() => {
            let (jobs_el, jobs_h) = job_rows(&st.jobs, palette, mono, now);
            let mut inner: Vec<(AnyElement, f32)> = Vec::new();
            if let Some(e) = &st.error {
                inner.push((note("alert", e.clone(), readable(palette.urgent_coral, palette), palette), NOTE_H));
            }
            if jobs_h > LIST_MAX_H + SIZE_EPSILON_PX {
                let fill = crate::shell::frame_color(palette);
                let list = div()
                    .relative()
                    .h(px(LIST_MAX_H))
                    .flex_none()
                    .child(div().id("ci-jobs").size_full().overflow_y_scroll().child(jobs_el))
                    .child(div().absolute().left_0().right_0().bottom_0().h(px(LIST_FADE_PX)).bg(oklab_gradient(ANGLE_DOWN_DEG, fill.with_alpha(0.0), fill)))
                    .into_any_element();
                inner.push((list, LIST_MAX_H));
            } else {
                inner.push((jobs_el, jobs_h));
            }
            let (el, h) = column(inner);
            blocks.push((el, h));
        }
        Some(st) if st.loading => blocks.push((note("timer", t("Reading jobs…").into(), palette.on_surface_variant, palette), NOTE_H)),
        Some(st) => blocks.push((
            note("alert", st.error.clone().unwrap_or_else(|| t("Couldn't read this run's jobs").to_string()), readable(palette.urgent_coral, palette), palette),
            NOTE_H,
        )),
        None => blocks.push((note("timer", t("Reading jobs…").into(), palette.on_surface_variant, palette), NOTE_H)),
    }

    let refresh_m = m.clone();
    let run_repo = repo.to_string();
    let url = run.html_url.clone();
    blocks.push((
        footer_row(
            t("Jobs load on demand — one request").to_string(),
            mono,
            palette,
            vec![
                footer_pill("ci-run-refresh", "refresh", t("Refresh jobs").to_string(), palette.surface_container_high, palette.on_surface, move |_, cx| fetch_jobs(&refresh_m, &run_repo, id, true, cx)).into_any_element(),
                footer_pill("ci-run-open", "external", t("Open run").to_string(), palette.primary, palette.on_primary, move |_, _| open_url(url.clone())).into_any_element(),
            ],
        ),
        FOOTER_BTN_H,
    ));
    column(blocks)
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
        if self.p.progress() > 0.0 {
            let fresh = m.borrow().polled_at.is_some_and(|t| t.elapsed() < PANEL_FRESH);
            let first_open = {
                let mut mb = m.borrow_mut();
                let first = !std::mem::replace(&mut mb.opened, true);
                if first {
                    let pinned = mb
                        .pin
                        .as_ref()
                        .filter(|pin| mb.states.get(&pin.repo).is_some_and(|st| st.runs.iter().any(|r| r.id == pin.id)))
                        .cloned();
                    if let Some(pin) = pinned {
                        mb.page = Page::Run(pin.repo, pin.id);
                        mb.nav_at = None;
                    }
                }
                first
            };
            if first_open && !fresh {
                poll(m, true, cx);
            } else {
                poll(m, false, cx);
            }
            // The overview strip's live run and an open run page keep
            // their jobs fresh (one request per check, gated inside).
            let want_jobs = {
                let mb = m.borrow();
                match &mb.page {
                    Page::Run(repo, id) => Some((repo.clone(), *id)),
                    Page::Overview => mb.strip_run().filter(|(repo, id)| mb.run_of(repo, *id).is_some_and(|(run, _)| run.phase == Phase::Running)),
                    Page::Repo(_) => None,
                }
            };
            if let Some((repo, id)) = want_jobs {
                fetch_jobs(m, &repo, id, false, cx);
            }
            let watch = m.borrow().close_watch.clone();
            if !watch.get() {
                let closed = m.clone();
                super::processes::on_panel_close(&self.p, &watch, cx, move |_| {
                    let mut mb = closed.borrow_mut();
                    mb.opened = false;
                    mb.page = Page::Overview;
                    mb.nav_at = None;
                });
            }
        }
        let now = now_unix();
        let mono = fonts(cx).mono;
        let mb = m.borrow();
        let reduced = cx.reduce_motion() || crate::state::config(cx).read(cx).get().motion.reduced(mandara_core::spring::system_reduced_motion());
        let pin_available = !plugin_in_bar(crate::state::config(cx).read(cx).get());
        let (content, content_h) = match &mb.page {
            Page::Overview => overview_view(&mb, palette, &mono, now, m),
            Page::Repo(repo) if mb.repos.contains(repo) => repo_view(&mb, repo, palette, &mono, now, m),
            Page::Run(repo, id) if mb.run_of(repo, *id).is_some() => run_view(&mb, repo, *id, palette, &mono, now, m, pin_available),
            Page::Run(repo, _) if mb.repos.contains(repo) => repo_view(&mb, repo, palette, &mono, now, m),
            _ => overview_view(&mb, palette, &mono, now, m),
        };
        let (nav_dx, nav_opacity, animating) = if reduced {
            (0.0, 1.0, false)
        } else if let Some(at) = mb.nav_at {
            let t = (at.elapsed().as_secs_f32() / NAV_DUR.as_secs_f32()).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            let dir = if mb.nav_to_page { 1.0 } else { -1.0 };
            ((1.0 - eased) * NAV_TRAVEL_PX * dir, eased, t < 1.0)
        } else {
            (0.0, 1.0, false)
        };
        let running = mb.running();
        drop(mb);
        if self.p.progress() > 0.0 {
            if animating {
                redraw_in(NAV_STEP, window, cx);
            } else if running > 0 {
                redraw_in(PANEL_TICK, window, cx);
            }
        }
        let height = PAD * 2.0 + content_h;
        if (f32::from(self.size_cell.get().height) - height).abs() > SIZE_EPSILON_PX {
            self.size_cell.set(size(px(PANEL_W), px(height)));
            m.borrow_mut().panel_h = Some(height);
        }
        div()
            .size_full()
            .p(px(PAD))
            .child(nav_wrap(reveal(&self.p, 0, content), nav_dx, nav_opacity))
            .into_any_element()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PinReadingKey {
    Queued,
    Running,
    Percent(u8),
}

/// The pinned chip's entrance springs and cached text; owned by the bar view
/// so it is dropped with the returned chip.
struct PinnedChipView {
    slide: SpringValue<f32>,
    fade: SpringValue<f32>,
    clock: FrameClock,
    pin: Option<(String, u64)>,
    pin_since: Instant,
    label: bar_chip::TextSlot,
    reading_key: Option<PinReadingKey>,
    reading: SharedString,
}

impl PinnedChipView {
    fn new() -> Self {
        let mut slide = SpringValue::new(0.0, pin_slide_spring()).with_rest_epsilon(PIN_REST);
        let mut fade = SpringValue::new(0.0, pin_fade_spring()).with_rest_epsilon(PIN_REST);
        slide.set_target(1.0);
        fade.set_target(1.0);
        Self {
            slide,
            fade,
            clock: FrameClock::new(),
            pin: None,
            pin_since: Instant::now(),
            label: bar_chip::TextSlot::default(),
            reading_key: None,
            reading: SharedString::from(""),
        }
    }

    fn retarget(&mut self, repo: &str, id: u64) {
        if self.pin.as_ref().is_some_and(|(pinned_repo, pinned_id)| pinned_repo == repo && *pinned_id == id) {
            return;
        }
        self.pin = Some((repo.to_string(), id));
        self.pin_since = Instant::now();
        self.slide.snap_to(0.0);
        self.fade.snap_to(0.0);
        self.slide.set_target(1.0);
        self.fade.set_target(1.0);
        self.clock.idle();
        self.reading_key = None;
    }

    fn step(&mut self, reduced: bool) -> bool {
        if reduced {
            self.slide.snap_to(1.0);
            self.fade.snap_to(1.0);
            self.clock.idle();
            return false;
        }
        if !self.slide.is_animating() && !self.fade.is_animating() {
            self.clock.idle();
            return false;
        }
        let dt = self.clock.tick(Instant::now());
        let moving = self.slide.step(dt) | self.fade.step(dt);
        if !moving {
            self.clock.idle();
        }
        moving
    }

    fn reading(&mut self, key: PinReadingKey) -> SharedString {
        if self.reading_key != Some(key) {
            self.reading_key = Some(key);
            self.reading = match key {
                PinReadingKey::Queued => SharedString::from(t("Queued").to_owned()),
                PinReadingKey::Running => SharedString::from(t("Running").to_owned()),
                PinReadingKey::Percent(percent) => SharedString::from(format!("{percent}%")),
            };
        }
        self.reading.clone()
    }
}

fn pin_loader_morph(elapsed: Duration) -> gpui_m3::Morph {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let seconds = elapsed.as_secs_f64();
    let segment = (seconds / PIN_LOADER_SEGMENT_S).floor();
    let local = (seconds - segment * PIN_LOADER_SEGMENT_S) as f32;
    let progress = PIN_LOADER_SPRING.step(local);
    let sequence = gpui_m3::shapes::LOADING_SEQUENCE;
    let index = segment as usize;
    gpui_m3::Morph {
        from: sequence[index % sequence.len()],
        to: sequence[(index + 1) % sequence.len()],
        t: progress,
        rotation: ((index % PIN_LOADER_TURNS) as f32 + progress) * FRAC_PI_2 + ((seconds / PIN_LOADER_SPIN_S).fract() as f32) * TAU,
        toward: None,
    }
}

fn pin_loader(elapsed: Duration, reduced: bool, color: Color, side: f32) -> AnyElement {
    let morph = if reduced { gpui_m3::Morph::still(gpui_m3::shapes::LOADING_SEQUENCE[0]) } else { pin_loader_morph(elapsed) };
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let s = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
            let inner = s * PIN_LOADER_SHAPE_SCALE;
            let offset = (s - inner) / 2.0;
            let shape_bounds = Bounds { origin: bounds.origin + point(px(offset), px(offset)), size: size(px(inner), px(inner)) };
            morph.paint(shape_bounds, color.hsla(), window);
        },
    )
    .size(px(side))
    .flex_none()
    .into_any_element()
}

/// The pinned run's chip: M3E progress ring or morphing loader, its workflow
/// name, and the percent (or queued/running word while progress is unknown).
fn pinned_chip(m: &Shared, state: &Rc<RefCell<PinnedChipView>>, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let (progress, label, reading, ring_id) = {
        let mb = m.borrow();
        let pin = mb.pin.as_ref()?;
        let run = mb.states.get(&pin.repo).and_then(|st| st.runs.iter().find(|r| r.id == pin.id))?;
        let label_source = if run.workflow.is_empty() { pin.repo.as_str() } else { run.workflow.as_str() };
        let progress = if run.status == "queued" { None } else { pinned_progress(&mb, &pin.repo, pin.id) };
        let reading_key = if run.status == "queued" {
            PinReadingKey::Queued
        } else if let Some(fraction) = progress {
            PinReadingKey::Percent((fraction * 100.0).round().clamp(0.0, 100.0) as u8)
        } else {
            PinReadingKey::Running
        };
        let mut view = state.borrow_mut();
        view.retarget(&pin.repo, pin.id);
        let label = view.label.get(label_source);
        let reading = view.reading(reading_key);
        let ring_id = progress.map(|_| named_id("ci-pin-ring", &pin.repo, pin.id));
        (progress, label, reading, ring_id)
    };
    let reduced = cx.reduce_motion() || crate::state::config(cx).read(cx).get().motion.reduced(mandara_core::spring::system_reduced_motion());
    let moving = state.borrow_mut().step(reduced);
    if moving {
        window.request_animation_frame();
    }
    let (slide, fade, pin_since) = {
        let view = state.borrow();
        (view.slide.value(), view.fade.value().clamp(0.0, 1.0), view.pin_since)
    };
    let side = crate::style::bar_icon(PIN_INDICATOR_PX);
    let accent = readable(palette.primary, palette);
    let track = palette.on_surface.with_alpha(RING_TRACK_ALPHA);
    let leading: AnyElement = match progress {
        Some(fraction) => {
            let id = ring_id.unwrap_or_else(|| named_id("ci-pin-ring", "", 0));
            div()
                .relative()
                .size(px(side))
                .flex_none()
                .child(gpui_m3::Ring::new(id, fraction).size(px(side)).stroke(PIN_RING_STROKE_PX).color(accent.hsla()).track_color(track.hsla()))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("workflow", side * PIN_GLYPH_SHARE, palette.on_surface)),
                )
                .into_any_element()
        }
        None => {
            if !reduced {
                redraw_in(PIN_LOADER_FRAME, window, cx);
            }
            pin_loader(pin_since.elapsed(), reduced, accent, side)
        }
    };
    if crate::bar::vertical(cx) {
        return Some(
            div()
                .relative()
                .top(px((1.0 - slide) * PIN_ENTER_PX))
                .opacity(fade)
                .child(leading)
                .into_any_element(),
        );
    }
    let reading_color = if progress.is_some() { accent } else { palette.on_surface_variant };
    let content = bar_chip::text_row(PIN_GAP_PX)
        .child(leading)
        .child(bar_chip::label(label, PIN_LABEL_MAX_W_PX, palette.on_surface))
        .child(
            div()
                .flex_none()
                .font_features(tabular_nums())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(reading_color.hsla())
                .child(reading),
        );
    Some(
        div()
            .relative()
            .left(px((1.0 - slide) * PIN_ENTER_PX))
            .opacity(fade)
            .child(content)
            .into_any_element(),
    )
}

/// The bar chip: the workflow glyph, a rotating ring while runs go, and a
/// mark for the latest finished run; while a run is pinned, its progress chip.
fn chip(m: &Shared, pin_state: &Rc<RefCell<PinnedChipView>>, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    keep_alive(m, window, cx);
    // Notices edits of the `repos` setting (config changes re-render).
    poll(m, false, cx);
    if m.borrow().pin.is_some()
        && let Some(el) = pinned_chip(m, pin_state, palette, window, cx)
    {
        return el;
    }
    let mb = m.borrow();
    if mb.repos.is_empty() {
        return icon("workflow", crate::style::bar_icon(CHIP_IDLE_ICON_PX), palette.on_surface.with_alpha(CHIP_MUTED_ALPHA)).into_any_element();
    }
    let running = mb.running() > 0;
    let mark = mb.latest_finished().map(|r| r.phase).filter(|p| matches!(p, Phase::Success | Phase::Failure)).map(|p| phase_color(p, palette));
    let side = crate::style::bar_icon(CHIP_BOX_PX);
    let mut boxed = div().relative().size(px(side)).flex_none().flex().items_center().justify_center().child(icon("workflow", crate::style::bar_icon(CHIP_ICON_PX), palette.on_surface));
    if running {
        let accent = readable(palette.primary, palette);
        let track = palette.on_surface.with_alpha(RING_TRACK_ALPHA);
        let reduced = cx.reduce_motion() || crate::state::config(cx).read(cx).get().motion.reduced(mandara_core::spring::system_reduced_motion());
        boxed = boxed.child(ring::draw(side, mb.epoch.elapsed(), reduced, accent, track));
        if !reduced {
            redraw_in(ring::STEP, window, cx);
        }
    }
    if let Some(c) = mark {
        boxed = boxed.child(div().absolute().right(px(MARK_OFFSET_PX)).bottom(px(MARK_OFFSET_PX)).size(px(MARK_PX)).rounded_full().bg(c.hsla()).border_1().border_color(crate::shell::frame_color(palette).hsla()));
    }
    boxed.into_any_element()
}

/// Fetches every repository on its own thread (no cached model).
fn fetch_now(cx: &App) -> Output {
    let s = settings(cx);
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("mandara-ci-cmd".into()).spawn(move || {
        let auth = svc::auth(s.use_gh);
        let repos = svc::parse_repos(&s.raw);
        let etags: Vec<Option<String>> = vec![None; repos.len()];
        let fetched = fetch_all(&repos, &etags, &auth);
        let repos: Vec<serde_json::Value> = fetched
            .into_iter()
            .map(|(r, fetch)| match fetch {
                Fetch::Runs { runs, .. } => json!({ "repo": r, "runs": runs, "error": null }),
                Fetch::RateLimited(secs) => json!({ "repo": r, "runs": [], "error": format!("rate limited for {secs} s") }),
                Fetch::Failed(e) => json!({ "repo": r, "runs": [], "error": e }),
                Fetch::NotModified => json!({ "repo": r, "runs": [], "error": null }),
            })
            .collect();
        let _ = tx.send_blocking(Ok(json!({ "auth": auth.source, "repos": repos }).to_string()));
    });
    Output::Pending(rx)
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("CI status"), tk("GitHub Actions runs of your repositories, with a note when a run finishes"), Some(Zone::Right)).opt_in(), |window, cx, panel_cx| {
        let m = model();
        let bar_model = m.clone();
        let pin_view = Rc::new(RefCell::new(PinnedChipView::new()));
        let bar = fn_view(None, move |palette, window, cx| chip(&bar_model, &pin_view, palette, window, cx), window, cx);
        // Reopen at the height last rendered, not the empty state's.
        let first_h = m.borrow().panel_h.unwrap_or(PAD * 2.0 + EMPTY_H);
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(first_h))));
        let view = View { p: panel_cx.clone(), m, size_cell: size_cell.clone() };
        let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
        PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view: panel, size: size_cell }), ..PluginInstance::empty() }
    });
    r.command(
        ID,
        CommandSpec::new_output("ci status", tk("Latest GitHub Actions runs of the watched repositories"), |_, cx| {
            if let Some(m) = existing_model() {
                let mb = m.borrow();
                if mb.polled_at.is_some_and(|t| t.elapsed() < mb.cadence()) && mb.raw == settings(cx).raw {
                    return Ok(Output::Value(mb.status_json()));
                }
            }
            Ok(fetch_now(cx))
        })
        .example("ci status"),
    );
    r.command(
        ID,
        CommandSpec::new_output("ci refresh", tk("Check the watched repositories now"), |_, cx| {
            let Some(m) = existing_model() else { return Ok(fetch_now(cx)) };
            let (tx, rx) = async_channel::bounded(1);
            m.borrow_mut().waiters.push(tx);
            poll(&m, true, cx);
            Ok(Output::Pending(rx))
        })
        .example("ci refresh"),
    );
    r.command(
        ID,
        CommandSpec::new("ci pin", tk("Pin a live GitHub Actions run to the bar as a chip"), |a, cx| {
            let repo = a.str(0)?.to_string();
            let id = u64::try_from(a.int(1)?).map_err(|_| t("Run id must be positive").to_string())?;
            let m = existing_model().unwrap_or_else(model);
            pin_run(&m, &repo, id, cx)?;
            Ok(json!({ "pinned": { "repo": repo, "id": id } }))
        })
        .arg(ArgSpec::required("repo", ArgKind::String, tk("repository as owner/name")))
        .arg(ArgSpec::required("run", ArgKind::Integer, tk("run id from `ci status`")))
        .example("ci pin theHamdiz/mandara 123456789"),
    );
    r.command(
        ID,
        CommandSpec::new("ci unpin", tk("Unpin the run pinned to the bar"), |_, cx| {
            let Some(m) = existing_model() else { return Err(t("No run is pinned to the bar").to_string()) };
            if unpin(&m, cx) {
                Ok(json!({ "pinned": null }))
            } else {
                Err(t("No run is pinned to the bar").to_string())
            }
        })
        .example("ci unpin"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: u64, phase: Phase, updated_at: i64) -> Run {
        Run {
            id,
            workflow: "CI".into(),
            title: "feat: x".into(),
            branch: "main".into(),
            event: "push".into(),
            run_number: id,
            status: if phase == Phase::Running { "in_progress".into() } else { "completed".into() },
            conclusion: match phase {
                Phase::Success => Some("success".into()),
                Phase::Failure => Some("failure".into()),
                Phase::Cancelled => Some("cancelled".into()),
                Phase::Running => None,
            },
            phase,
            html_url: format!("https://github.com/o/r/actions/runs/{id}"),
            created_at: updated_at - 60,
            started_at: updated_at - 60,
            updated_at,
        }
    }

    #[test]
    fn finished_watched_runs_are_reported_once() {
        let mut m = Model::new();
        m.repos = vec!["o/r".into()];
        let none = m.absorb(AuthSource::Anonymous, vec![("o/r".into(), Fetch::Runs { runs: vec![run(2, Phase::Running, 100), run(1, Phase::Success, 50)], etag: Some("\"a\"".into()) })]);
        assert!(none.is_empty(), "nothing was watched yet");
        assert_eq!((m.running(), m.cadence()), (1, FAST_EVERY));
        let done = m.absorb(AuthSource::Anonymous, vec![("o/r".into(), Fetch::Runs { runs: vec![run(2, Phase::Failure, 200), run(1, Phase::Success, 50)], etag: None })]);
        assert_eq!(done.iter().map(|(_, r)| r.id).collect::<Vec<_>>(), [2]);
        assert_eq!(m.latest_finished().map(|r| r.id), Some(2));
        assert_eq!((m.running(), m.cadence()), (0, SLOW_EVERY));
        let again = m.absorb(AuthSource::Anonymous, vec![("o/r".into(), Fetch::NotModified)]);
        assert!(again.is_empty(), "a finished run is announced once");
        assert_eq!(m.states["o/r"].runs.len(), 2, "a 304 keeps the runs");
    }

    #[test]
    fn errors_and_rate_limits_land_in_the_model() {
        let mut m = Model::new();
        m.repos = vec!["o/a".into(), "o/b".into()];
        m.absorb(AuthSource::GhCli, vec![("o/a".into(), Fetch::Failed("Not found".into())), ("o/b".into(), Fetch::RateLimited(120)), ("o/gone".into(), Fetch::NotModified)]);
        assert_eq!(m.states["o/a"].error.as_deref(), Some("Not found"));
        assert!(m.limited().is_some_and(|d| d.as_secs() > 100));
        assert!(!m.states.contains_key("o/gone"), "repositories no longer watched are dropped");
        let j = m.status_json();
        assert_eq!(j["auth"], "gh-cli");
        assert_eq!(j["repos"][0]["error"], "Not found");
    }

    fn job(name: &str, phase: Phase, steps: Vec<svc::Step>) -> Job {
        Job {
            name: name.into(),
            phase,
            status: if phase == Phase::Running { "in_progress".into() } else { "completed".into() },
            conclusion: match phase {
                Phase::Success => Some("success".into()),
                Phase::Failure => Some("failure".into()),
                _ => None,
            },
            html_url: format!("https://github.com/o/r/actions/runs/1/job/{name}"),
            started_at: 100,
            completed_at: if phase == Phase::Running { 0 } else { 190 },
            steps,
        }
    }

    #[test]
    fn jobs_land_in_the_model_and_prune_with_their_run() {
        let mut m = Model::new();
        m.repos = vec!["o/r".into()];
        m.absorb(AuthSource::Anonymous, vec![("o/r".into(), Fetch::Runs { runs: vec![run(2, Phase::Running, 100), run(1, Phase::Success, 50)], etag: None })]);
        let key = ("o/r".to_string(), 1);
        m.absorb_jobs(
            &key,
            FetchJobs::Jobs {
                jobs: vec![job(
                    "test",
                    Phase::Success,
                    vec![svc::Step { name: "cargo test".into(), number: 1, phase: Phase::Success, started_at: 100, completed_at: 190 }],
                )],
                etag: Some("\"j\"".into()),
            },
        );
        let st = &m.jobs[&key];
        assert_eq!(st.jobs[0].steps_done(), (1, 1));
        assert!(st.fetched_at.is_some() && !st.loading && st.error.is_none());
        m.absorb_jobs(&key, FetchJobs::NotModified);
        assert_eq!(m.jobs[&key].jobs.len(), 1, "a 304 keeps the jobs");
        // A later poll without run 1 drops its cached jobs.
        m.absorb(AuthSource::Anonymous, vec![("o/r".into(), Fetch::Runs { runs: vec![run(2, Phase::Running, 100)], etag: None })]);
        assert!(!m.jobs.contains_key(&key), "jobs of unlisted runs are dropped");
    }

    #[test]
    fn back_always_goes_to_the_overview() {
        assert_eq!(parent_page(&Page::Run("o/r".into(), 7)), Page::Overview);
        assert_eq!(parent_page(&Page::Repo("o/r".into())), Page::Overview);
        assert_eq!(parent_page(&Page::Overview), Page::Overview);
    }

    #[test]
    fn the_disk_cache_round_trips_runs_and_jobs() {
        let mut m = Model::new();
        m.repos = vec!["o/r".into()];
        m.absorb(AuthSource::GhCli, vec![("o/r".into(), Fetch::Runs { runs: vec![run(1, Phase::Success, 50)], etag: Some("\"a\"".into()) })]);
        m.absorb_jobs(&("o/r".to_string(), 1), FetchJobs::Jobs { jobs: vec![job("build", Phase::Success, vec![])], etag: Some("\"j\"".into()) });
        let text = cache_text(&m).expect("cache text");
        let file = parse_cache(&text).expect("cache parses");
        assert_eq!(file.v, CACHE_VERSION);
        assert_eq!(file.auth, Some(AuthSource::GhCli));
        assert_eq!(file.repos.len(), 1);
        assert_eq!(file.repos[0].runs[0].id, 1);
        assert_eq!(file.repos[0].etag.as_deref(), Some("\"a\""));
        assert_eq!(file.jobs.len(), 1);
        assert_eq!(file.jobs[0].jobs[0].name, "build");
        assert!(parse_cache("{}").is_none() && parse_cache("<html>").is_none(), "junk reads as no cache");
    }

    #[test]
    fn a_pinned_run_survives_while_running_and_clears_when_it_finishes() {
        let mut m = Model::new();
        m.repos = vec!["o/r".into()];
        m.absorb(AuthSource::Anonymous, vec![("o/r".into(), Fetch::Runs { runs: vec![run(2, Phase::Running, 100)], etag: Some("\"a\"".into()) })]);
        m.pin = Some(PinnedRun { repo: "o/r".into(), id: 2 });
        assert_eq!(m.status_json()["pinned"]["id"], 2);
        m.absorb(AuthSource::Anonymous, vec![("o/r".into(), Fetch::NotModified)]);
        assert!(m.pin.is_some(), "a 304 while the run goes keeps the pin");
        let finished = m.absorb(AuthSource::Anonymous, vec![("o/r".into(), Fetch::Runs { runs: vec![run(2, Phase::Failure, 200)], etag: Some("\"b\"".into()) })]);
        assert_eq!(finished.iter().map(|(_, r)| r.id).collect::<Vec<_>>(), [2]);
        assert!(m.pin.is_none(), "a finished run cleans its pin up");
        assert!(m.status_json()["pinned"].is_null());
    }

    #[test]
    fn pinned_progress_averages_finished_jobs_and_running_steps() {
        let mut m = Model::new();
        let step = |name: &str, phase: Phase| svc::Step { name: name.into(), number: 1, phase, started_at: 100, completed_at: if phase == Phase::Running { 0 } else { 150 } };
        let key = ("o/r".to_string(), 1);
        m.jobs.insert(
            key.clone(),
            JobState {
                jobs: vec![
                    job("build", Phase::Success, vec![step("compile", Phase::Success)]),
                    job("test", Phase::Running, vec![step("unit", Phase::Success), step("integration", Phase::Running)]),
                ],
                ..JobState::default()
            },
        );
        let progress = pinned_progress(&m, "o/r", 1).expect("progress");
        assert!((progress - 0.75).abs() < 1e-6, "finished job is 1.0; running job is 1/2 steps: {progress}");
        assert!(pinned_progress(&m, "o/r", 9).is_none(), "missing jobs have no progress");
        m.jobs.insert(key, JobState::default());
        assert!(pinned_progress(&m, "o/r", 1).is_none(), "empty jobs have no progress");
    }

    #[test]
    fn the_loader_keeps_moving_after_a_long_uptime() {
        let week = Duration::from_secs(7 * 86_400);
        let a = pin_loader_morph(week);
        let b = pin_loader_morph(week + PIN_LOADER_FRAME);
        assert!(a.t.is_finite() && b.t.is_finite());
        assert!(a.rotation.is_finite() && b.rotation.is_finite());
        assert!(
            (a.t - b.t).abs() > 0.01 || (a.rotation - b.rotation).abs() > 0.01 || a.from != b.from || a.to != b.to,
            "a week of uptime must not quantize the morph to a stop"
        );
    }

    #[test]
    fn the_pinned_chip_is_off_when_ci_is_already_in_a_bar() {
        let mut cfg = mandara_config::ShellConfig::default();
        assert!(!plugin_in_bar(&cfg));
        cfg.bar.right.push(ID.into());
        assert!(plugin_in_bar(&cfg), "the main bar already shows CI");
        cfg.bar.right.clear();
        cfg.side_bars.enabled = true;
        cfg.side_bars.left.enabled = true;
        cfg.side_bars.left.top.push(ID.into());
        assert!(plugin_in_bar(&cfg), "a side bar already shows CI");
    }
}
