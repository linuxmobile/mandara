//! Updates: checks every detected package manager (pacman via
//! `checkupdates`, AUR helpers, APT, DNF, Zypper, Flatpak) read-only on a
//! configurable interval while the chip is in the bar, and on demand. The
//! chip carries a count badge; the panel lists packages grouped by source
//! with old → new versions (the changed part lit with the accent), per-source
//! errors and hints and the latest Arch news headline (fetched only while the
//! panel is open).
//!
//! "Update" runs the system update itself ([`system`]): the distribution's
//! own package manager through Mandara's password dialog (polkit and the
//! root-owned admin helper), with live phases, progress and log, then on
//! Arch the AUR helper as you (its `sudo` asks through the same dialog),
//! then Flatpak as you. On NixOS the panel manages generations instead.
//! Image-based systems stay in the panel. An AUR failure that needs a
//! person can still open a terminal; Update all never does.
//! Commands: `updates list|check|sources|run|apply|job|cancel|news` and
//! `updates nixos …`.

mod system;

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Div, ElementId, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder as _, px, size,
};
use mandara_core::{ToGpui, oklab_gradient};
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{
    ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest,
    PluginRegistry,
};
use mandara_services::sysupdate::aur::AurHelper;
use mandara_services::sysupdate::job::Request;
use mandara_services::sysupdate::nixos::{self as nix, NixAction};
use mandara_services::sysupdate::{self, System};
use mandara_services::updates::{
    self, CargoTarget, CheckOptions, CheckResult, NewsItem, Package, SourceKind, SourceReport,
};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::model_view as fn_view;
use super::panel_fx::{
    ANGLE_DOWN_DEG, BADGE_APP, BadgeFit, EXPIRY_MARGIN, PILL_H_PX, SMALL_ICON_PX, TINT_FILL, TINT_HOVER, ViewSet, alpha, glow, readable, redraw_in,
    rim, shape_badge,
};
use crate::bidi::{Bidi as _, dir_icon, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{icon_button, reveal, text, tokens};
use crate::text_field::TextField;

pub const ID: &str = "updates";

/// Default check interval (`plugins.settings.updates.interval_hours`).
pub const DEFAULT_INTERVAL_HOURS: i64 = 3;
const MIN_INTERVAL_HOURS: i64 = 1;
const MAX_INTERVAL_HOURS: i64 = 24;
const SECS_PER_MIN: i64 = 60;
const SECS_PER_HOUR: i64 = 60 * SECS_PER_MIN;
const SECS_PER_DAY: i64 = 24 * SECS_PER_HOUR;
/// First check after the chip appears (keeps shell start-up light).
const DEFAULT_FIRST_CHECK_DELAY_S: u64 = 20;
/// Longest first-check delay accepted (`first_check_delay_s`).
const MAX_FIRST_CHECK_DELAY_S: u64 = 600;
/// News headlines shown by default (`news_count`) and at most.
const DEFAULT_NEWS_COUNT: usize = 1;
const MAX_NEWS_COUNT: usize = 5;
/// How often the scheduler looks whether a check is due.
const SCHEDULER_TICK: Duration = Duration::from_secs(60);
/// The news feed is refetched at most this often.
const NEWS_TTL: Duration = Duration::from_secs(3600);
/// One turn of the "checking" spinner.
const SPIN: Duration = Duration::from_millis(900);
/// Search appears once there are more packages than this.
const SEARCH_MIN: usize = 12;
/// Package rows rendered at most (per group).
const ROWS_PER_GROUP: usize = 150;
/// Log lines `updates job` returns.
const JOB_LOG_LINES: usize = 20;
/// `run_in` values: Mandara runs the update (default), or a terminal.
const RUN_IN_MANDARA: &str = "mandara";
const RUN_IN_TERMINAL: &str = "terminal";
/// `aur_helper`: pick the installed one (paru first).
pub const AUR_HELPER_AUTO: &str = "auto";
/// Cached last result (survives shell restarts so it isn't re-announced).
const CACHE_FILE: &str = "updates.json";

const PANEL_W: f32 = 500.0;
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Zero, named so `px()` never carries a bare literal.
const ZERO_PX: f32 = 0.0;
const BUTTON_H: f32 = PILL_H_PX;
const OLD_VERSION_MAX_W: f32 = 120.0;
/// Height changes smaller than this don't resize the panel.
const SIZE_EPSILON_PX: f32 = 0.5;

/// The header: height, badge, the gap to the titles, and the circular
/// check button.
const HEADER_H: f32 = 36.0;
const HEADER_BADGE_PX: f32 = 36.0;
const HEADER_TURN: u32 = 0;
const HEADER_GAP: f32 = tokens::MD;
const HEAD_LINE_GAP: f32 = 1.0;
const CHECK_CIRCLE_PX: f32 = 36.0;
const CHECK_CIRCLE_PRESS_RADIUS_PX: f32 = 12.0;
/// The check glyph dims while a check runs.
const CHECKING_OPACITY: f32 = 0.85;
/// Hover lift for tonal fills (OKLCH lightness).
const FOOTER_HOVER_LIFT: f32 = 0.04;

/// The giant count: eyebrow, leading, the character-width estimate that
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
const GIANT_EST_PX: f32 = 42.0;
const GIANT_EST_H: f32 = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + GIANT_EST_PX * GIANT_LEADING + SUBROW_GAP_PX + SUBROW_H_PX;

/// The strip: padding, radius, its big figure, the statement pill, the
/// side figure, the shape bleeding off its corner clear of the figure,
/// and the width estimates that drop the pill under the figure.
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
/// The least room the side figure gets in the wrap estimate.
const STRIP_SIDE_EST_W: f32 = 110.0;
const STRIP_TINT_ALPHA: f32 = 0.62;
/// Gap above a strip's bottom meter (a running job's progress).
const STRIP_BOTTOM_GAP_PX: f32 = tokens::SM;
/// First-paint strip estimate (the wrapped form, corrected on first paint).
const STRIP_EST_H: f32 = STRIP_PAD_PX * 2.0 + STRIP_MAIN_WRAPPED_H_PX.max(STRIP_SIDE_H_PX);

/// Separated source pill rows: height, the gap between rows, side
/// padding, the badge, and the state caps beside the count.
const SRC_ROW_H: f32 = 60.0;
const SRC_GAP: f32 = tokens::SM;
const SRC_SEAT_PX: f32 = 38.0;
const SRC_PAD_L: f32 = 10.0;
const SRC_PAD_R: f32 = 12.0;
const SRC_STATE_TEXT_PX: f32 = 9.0;
const SRC_STATE_GAP_PX: f32 = 2.0;

/// Expanded package rows: the block's padding and radius, each row's
/// height, radius and gap.
const PKG_BLOCK_PAD_PX: f32 = 6.0;
const PKG_BLOCK_RADIUS: f32 = 20.0;
const PKG_ROW_H: f32 = 42.0;
const PKG_RADIUS: f32 = 12.0;
const PKG_GAP: f32 = 2.0;
const PKG_PAD_X: f32 = 12.0;

/// The news pill row and the search pill.
const NEWS_ROW_H: f32 = 58.0;
const NEWS_BADGE_PX: f32 = 38.0;
const SEARCH_H: f32 = 44.0;

/// The designed empty block: a disc alone, or disc, title and hint.
const DISC_PX: f32 = 52.0;
const DISC_BLOCK_PAD: f32 = 34.0;
const DISC_TEXT_GAP_PX: f32 = 10.0;
const DISC_TITLE_H: f32 = 20.0;
const DISC_LINE_GAP_PX: f32 = 6.0;
/// The hint wraps to at most two lines inside the block.
const DISC_HINT_H: f32 = 36.0;
const DISC_BLOCK_H: f32 = DISC_BLOCK_PAD * 2.0 + DISC_PX;
const DISC_TEXT_BLOCK_H: f32 = DISC_BLOCK_H + DISC_TEXT_GAP_PX + DISC_TITLE_H + DISC_LINE_GAP_PX + DISC_HINT_H;

/// Visible list height before it scrolls (the cut row hints at more).
const LIST_MAX_H: f32 = 345.0;
/// The list still gives up rows while job blocks show, so the panel
/// stays within the screen.
const LIST_MIN_H: f32 = 150.0;
/// The footer row (hint and action pills).
const FOOTER_H: f32 = 38.0;

// Visual tokens of this panel (px unless noted; alpha pairs are
// `(dark, light)`).
/// A glyph seat's corner as a share of its side, and its glyph.
const SEAT_RADIUS_SHARE: f32 = 0.34;
const SEAT_GLYPH_SHARE: f32 = 0.5;
/// Small tinted label badge (repo names, counts).
const BADGE_H_PX: f32 = 18.0;
const BADGE_PAD_X_PX: f32 = 7.0;
const BADGE_TEXT_PX: f32 = text::CAPTION;
const BADGE_TINT: (f32, f32) = (0.14, 0.1);
/// Label size of buttons: half a step above the label size.
const BUTTON_TEXT_PX: f32 = text::LABEL + 0.5;
const BUTTON_PAD_X_PX: f32 = 12.0;
const BUTTON_GAP_PX: f32 = 6.0;
/// Update buttons dim while a system update runs.
const BUSY_OPACITY: f32 = 0.5;
/// Old version text alpha and the arrow glyph between versions.
const OLD_VERSION_ALPHA: f32 = 0.85;
const ARROW_ICON_PX: f32 = 11.0;
/// The gap between a row's parts, and a row's hover wash.
const ROW_INNER_GAP_PX: f32 = 10.0;
const ROW_HOVER: (f32, f32) = (0.05, 0.04);
const LINE_GAP_PX: f32 = 1.0;
const INLINE_GAP_PX: f32 = 6.0;
/// Chevron box.
const CHEVRON_BOX_PX: f32 = 16.0;
/// News row: hover wash and external-link glyph.
const NEWS_HOVER_ALPHA: f32 = 0.03;
const NEWS_LINK_ICON_PX: f32 = 13.0;
/// Search field: start / end padding, glyph, clear button and the gap
/// between its parts.
const SEARCH_PAD_L_PX: f32 = 12.0;
const SEARCH_PAD_R_PX: f32 = 4.0;
const SEARCH_GAP_PX: f32 = 4.0;
const SEARCH_ICON_PX: f32 = 14.0;
const CLEAR_BUTTON_PX: f32 = 28.0;
/// Toast: height, padding, shadow (alpha pair, blur, y), icon disc.
const TOAST_H_PX: f32 = 36.0;
const TOAST_PAD_L_PX: f32 = 6.0;
const TOAST_PAD_R_PX: f32 = 14.0;
const TOAST_SHADOW: (f32, f32) = (0.45, 0.14);
const TOAST_SHADOW_BLUR_PX: f32 = 14.0;
const TOAST_SHADOW_DY_PX: f32 = 4.0;
const TOAST_GAP_PX: f32 = 8.0;
const TOAST_ICON_DISC_PX: f32 = 24.0;
const TOAST_ICON_FILL_ALPHA: f32 = 0.16;
/// The toast stays this many paddings narrower than the panel.
const TOAST_SIDE_PADS: f32 = 4.0;
/// Height of the fade over a clipped list's last row.
const LIST_FADE_H_PX: f32 = 22.0;
/// Chip: glyph, dim alphas while a check runs (its count:
/// `crate::bar::badge`).
const CHIP_ICON_PX: f32 = 15.0;
const CHIP_CHECKING_ICON_ALPHA: f32 = 0.5;
const CHIP_CHECKING_BADGE_ALPHA: f32 = 0.55;

#[derive(Default)]
struct Model {
    /// The full last result, shared so renders borrow it instead of
    /// cloning every package. Held only while a panel is open; reloaded
    /// from the cache file on the next open.
    result: Option<Rc<CheckResult>>,
    /// Pending updates of the last check (what the bar chip shows).
    count: usize,
    /// When the last check ran (drives the scheduler while `result` is
    /// freed).
    checked_at: Option<i64>,
    /// A cache reload for a reopened panel is in flight.
    reloading: bool,
    /// Panels of this plugin currently open (any monitor).
    open_panels: usize,
    /// The AUR helper that updates the AUR (the preferred one when it is
    /// installed), resolved off the UI thread with each check (looking it
    /// up walks `$PATH`).
    helper: Option<AurHelper>,
    checking: bool,
    /// CLI callers waiting for the running check.
    waiters: Vec<async_channel::Sender<Result<String, String>>>,
    /// Total that was last announced (notifications only fire on growth).
    announced: usize,
    news: Option<Result<Vec<NewsItem>, String>>,
    news_at: Option<Instant>,
    news_loading: bool,
    /// Expanded groups; `None` until the user touches one (then the first
    /// non-empty source is open).
    expanded: Option<HashSet<SourceKind>>,
    status: Option<(bool, String, Instant)>,
    /// The chip and panel views; async results notify only these.
    views: ViewSet,
    /// How this system updates (detected off the UI thread).
    system: Option<System>,
    /// The job card's log is open, and its visible lines (copied only when
    /// the job's revision changes).
    log_open: bool,
    log_cache: (u64, Vec<SharedString>),
    /// System restart warning kept while a Cargo follow-up replaces the
    /// finished system card.
    held_restart: Option<String>,
    /// NixOS generations view.
    nix: system::NixState,
}

impl Model {
    /// Records `r` as the latest result; the package lists are only kept
    /// while a panel shows them.
    fn set_result(&mut self, r: CheckResult) {
        self.count = r.total();
        self.checked_at = Some(r.checked_at);
        self.result = (self.open_panels > 0).then(|| Rc::new(r));
    }

    /// Drops panel-only data once no panel is open (the chip keeps its
    /// count; only the headlines the news cards can show are kept).
    fn free_panel_data(&mut self) {
        self.result = None;
        self.status = None;
        self.nix.free();
        self.log_cache = (u64::MAX, Vec::new());
        if let Some(Ok(items)) = &mut self.news {
            items.truncate(MAX_NEWS_COUNT);
            items.shrink_to_fit();
        }
    }
}

/// Reloads the cached result for a reopened panel (off the UI thread).
fn reload_result(m: &Shared, cx: &mut App) {
    {
        let mut mb = m.borrow_mut();
        if mb.reloading || mb.result.is_some() {
            return;
        }
        mb.reloading = true;
    }
    let task = cx.background_executor().spawn(async { load_cache() });
    let weak = Rc::downgrade(m);
    cx.spawn(async move |cx| {
        let cached = task.await;
        let Some(m) = weak.upgrade() else { return };
        {
            let mut mb = m.borrow_mut();
            mb.reloading = false;
            // A check that finished meanwhile is newer than the cache.
            if mb.result.is_none()
                && mb.open_panels > 0
                && let Some(r) = cached
            {
                mb.result = Some(Rc::new(r));
            }
        }
        cx.update(|cx| notify(&m, cx));
    })
    .detach();
}

/// Re-renders the views of `m` (never every window).
fn notify(m: &Shared, cx: &mut App) {
    let views = m.borrow().views.clone();
    views.notify(cx);
}

type Shared = Rc<RefCell<Model>>;

thread_local! {
    /// One checker shared by every bar instance; dropped (stopping the
    /// scheduler) when the last chip / panel goes away.
    static SHARED: RefCell<Weak<RefCell<Model>>> = const { RefCell::new(Weak::new()) };
}

fn alive() -> Option<Shared> {
    SHARED.with(|s| s.borrow().upgrade())
}

fn cache_path() -> std::path::PathBuf {
    mandara_config::paths::cache_dir().join(CACHE_FILE)
}

fn load_cache() -> Option<CheckResult> {
    serde_json::from_slice(&std::fs::read(cache_path()).ok()?).ok()
}

fn save_cache(r: &CheckResult) {
    let path = cache_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec(r) {
        let _ = std::fs::write(path, bytes);
    }
}

struct Settings {
    interval_secs: i64,
    opts: CheckOptions,
    notify: bool,
    news: bool,
    /// News headlines shown (`news_count`, 1–5).
    news_count: usize,
    /// Wait after login before the first check (`first_check_delay_s`).
    first_check_delay: Duration,
    terminal: String,
    /// Run updates in Mandara (with progress) rather than a terminal.
    in_mandara: bool,
    /// The AUR helper chosen in Studio (`aur_helper`; `None`: automatic).
    aur_helper: Option<AurHelper>,
    /// NixOS: generations a clean-up keeps by default (`nixos_keep`).
    nixos_keep: u32,
}

fn settings(cx: &App) -> Settings {
    let cfg = crate::state::config(cx).read(cx).snapshot();
    let s = &cfg.plugins;
    Settings {
        interval_secs: s
            .setting(ID, "interval_hours", DEFAULT_INTERVAL_HOURS)
            .clamp(MIN_INTERVAL_HOURS, MAX_INTERVAL_HOURS)
            * SECS_PER_HOUR,
        opts: CheckOptions {
            aur: s.setting(ID, "aur", true),
            flatpak: s.setting(ID, "flatpak", true),
            cargo: s.setting(ID, "cargo", true),
        },
        notify: s.setting(ID, "notify", true),
        news: s.setting(ID, "arch_news", true),
        news_count: (s
            .setting(ID, "news_count", DEFAULT_NEWS_COUNT as f64)
            .round()
            .max(1.0) as usize)
            .min(MAX_NEWS_COUNT),
        first_check_delay: Duration::from_secs(
            (s.setting(
                ID,
                "first_check_delay_s",
                DEFAULT_FIRST_CHECK_DELAY_S as f64,
            )
            .round()
            .max(0.0) as u64)
                .min(MAX_FIRST_CHECK_DELAY_S),
        ),
        // The plugin's own terminal, else Studio → Applications' choice.
        terminal: Some(s.setting(ID, "terminal", String::new()))
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| cfg.apps.terminal_command().unwrap_or_default()),
        in_mandara: s.setting(ID, "run_in", String::from(RUN_IN_MANDARA)) != RUN_IN_TERMINAL,
        aur_helper: AurHelper::from_id(&s.setting(ID, "aur_helper", String::from(AUR_HELPER_AUTO))),
        nixos_keep: (s
            .setting(ID, "nixos_keep", f64::from(system::DEFAULT_KEEP))
            .round()
            .max(1.0) as u32)
            .min(*nix::KEEP_RANGE.end()),
    }
}

fn now_secs() -> i64 {
    chrono::Local::now().timestamp()
}

/// The shared model, created (with its scheduler) on first use.
fn shared(cx: &mut App) -> Shared {
    if let Some(m) = alive() {
        return m;
    }
    let m: Shared = Rc::new(RefCell::new(Model::default()));
    SHARED.with(|s| *s.borrow_mut() = Rc::downgrade(&m));
    // The cached result (file read + JSON parse) and the AUR helper lookup
    // stay off the UI thread.
    let preferred = settings(cx).aur_helper;
    let load = cx.background_executor().spawn(async move {
        (
            load_cache(),
            updates::aur_helper_preferring(preferred),
            sysupdate::current_system(),
        )
    });
    let weak = Rc::downgrade(&m);
    cx.spawn(async move |cx| {
        let (cached, helper, system) = load.await;
        if let Some(m) = weak.upgrade() {
            {
                let mut mb = m.borrow_mut();
                mb.helper = helper;
                mb.system = Some(system);
                if mb.checked_at.is_none()
                    && let Some(r) = cached
                {
                    mb.announced = r.total();
                    mb.set_result(r);
                }
            }
            cx.update(|cx| notify(&m, cx));
        }
        let delay = cx.update(|cx| settings(cx).first_check_delay);
        cx.background_executor().timer(delay).await;
        loop {
            let Some(m) = weak.upgrade() else { break };
            cx.update(|cx| {
                let interval = settings(cx).interval_secs;
                let due = {
                    let mb = m.borrow();
                    !mb.checking && mb.checked_at.is_none_or(|at| now_secs() - at >= interval)
                };
                if due {
                    start_check(&m, None, cx);
                }
            });
            drop(m);
            cx.background_executor().timer(SCHEDULER_TICK).await;
        }
    })
    .detach();
    m
}

fn result_json(r: &CheckResult) -> String {
    serde_json::to_string_pretty(r).unwrap_or_default()
}

/// Starts a check unless one is running; `reply` receives the result.
fn start_check(
    m: &Shared,
    reply: Option<async_channel::Sender<Result<String, String>>>,
    cx: &mut App,
) {
    {
        let mut mb = m.borrow_mut();
        mb.waiters.extend(reply);
        if mb.checking {
            return;
        }
        mb.checking = true;
        mb.nix.free();
    }
    let Settings {
        opts,
        aur_helper: preferred,
        ..
    } = settings(cx);
    // Check, cache write and helper lookup all run off the UI thread.
    let task = cx.background_executor().spawn(async move {
        let result = updates::check(opts);
        save_cache(&result);
        (result, updates::aur_helper_preferring(preferred))
    });
    let weak = Rc::downgrade(m);
    cx.spawn(async move |cx| {
        let (result, helper) = task.await;
        cx.update(|cx| {
            if let Some(m) = weak.upgrade() {
                m.borrow_mut().helper = helper;
                absorb(&m, result, cx);
                notify(&m, cx);
            }
        });
    })
    .detach();
    notify(m, cx);
}

fn absorb(m: &Shared, result: CheckResult, cx: &mut App) {
    let total = result.total();
    let grew = {
        let mut mb = m.borrow_mut();
        mb.checking = false;
        let grew = total > mb.announced;
        mb.announced = total;
        let json = result_json(&result);
        for w in std::mem::take(&mut mb.waiters) {
            let _ = w.try_send(Ok(json.clone()));
        }
        grew
    };
    let body = (grew && settings(cx).notify).then(|| {
        result
            .sources
            .iter()
            .filter(|s| !s.packages.is_empty())
            .map(|s| format!("{} {}", s.kind.label(), s.packages.len()))
            .collect::<Vec<_>>()
            .join(" · ")
    });
    m.borrow_mut().set_result(result);
    if let Some(body) = body {
        crate::plugins::notifications::send(
            cx,
            mandara_services::NotificationCommand::Post {
                app: t("Updates").into(),
                icon: "package".into(),
                summary: tf("{count} updates available", &[("count", &total)]),
                body,
            },
        );
    }
}

/// Opens a terminal for an AUR failure that needs a person. Update all
/// never uses this.
fn run_in_terminal(m: Option<&Shared>, command: &str, cx: &mut App) -> Result<String, String> {
    let result = updates::open_terminal(&settings(cx).terminal, command);
    if let Some(m) = m {
        let msg = match &result {
            Ok(term) => tf(
                "Opened {terminal}: {command}",
                &[("terminal", term), ("command", &command)],
            ),
            Err(e) => e.clone(),
        };
        m.borrow_mut().status = Some((result.is_ok(), msg, Instant::now()));
    }
    result
}

fn fetch_news(m: &Shared, cx: &mut App) {
    {
        let mut mb = m.borrow_mut();
        if mb.news_loading || mb.news_at.is_some_and(|t| t.elapsed() < NEWS_TTL) {
            return;
        }
        mb.news_loading = true;
    }
    let task = cx
        .background_executor()
        .spawn(async move { updates::fetch_news() });
    let weak = Rc::downgrade(m);
    cx.spawn(async move |cx| {
        let news = task.await;
        if let Some(m) = weak.upgrade() {
            {
                let mut mb = m.borrow_mut();
                mb.news = Some(news);
                mb.news_at = Some(Instant::now());
                mb.news_loading = false;
            }
            cx.update(|cx| notify(&m, cx));
        }
    })
    .detach();
}

/// "Checked just now / 5 min ago / 3 h ago / 27 Oct".
fn checked_label(ts: i64) -> String {
    let secs = (now_secs() - ts).max(0);
    match secs {
        ..SECS_PER_MIN => t("Checked just now").to_string(),
        SECS_PER_MIN..SECS_PER_HOUR => tf("Checked {n} min ago", &[("n", &(secs / SECS_PER_MIN))]),
        SECS_PER_HOUR..SECS_PER_DAY => tf("Checked {n} h ago", &[("n", &(secs / SECS_PER_HOUR))]),
        _ => {
            use chrono::TimeZone as _;
            let date = chrono::Local
                .timestamp_opt(ts, 0)
                .single()
                .map(|d| d.format("%d %b").to_string())
                .unwrap_or_default();
            tf("Checked {date}", &[("date", &date)])
        }
    }
}

fn source_icon(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::Aur => "globe",
        SourceKind::Flatpak => "box",
        SourceKind::Cargo => "package",
        _ => "package",
    }
}

/// Packages of `report` matching `q` (name or repo, case-insensitive).
/// An empty query lowercases nothing.
fn matching<'a>(report: &'a SourceReport, q: &str) -> Vec<&'a Package> {
    if q.is_empty() {
        return report.packages.iter().collect();
    }
    let q = q.to_lowercase();
    report
        .packages
        .iter()
        .filter(|p| {
            p.name.to_lowercase().contains(&q)
                || p.repo
                    .as_deref()
                    .is_some_and(|r| r.to_lowercase().contains(&q))
        })
        .collect()
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in
/// `ink` at [`SEAT_GLYPH_SHARE`] of its side.
fn seat(icon_name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(side * SEAT_RADIUS_SHARE)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill, without `glass_card`'s sheen. `radius` is already in
/// panel scale (concentric with the panel or a nested shape).
fn tonal_card(fill: Color, radius: f32, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(radius, Fill(fill, None), rim(palette), palette)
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
pub(super) fn shape_div(shape: gpui_m3::ShapeName, side: f32, fill: Color) -> Div {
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

/// The giant word's size for its texts, and whether the word truncates
/// inside its flex share (the count figure never truncates).
fn giant_px(word: &str, right: &str) -> (f32, bool) {
    let chars = word.chars().count() + right.chars().count() + 4;
    let inner_w = PANEL_W - PAD * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let long = chars as f32 * GIANT_MIN_PX * GIANT_CHAR_W > inner_w;
    (size_px, long)
}

/// The giant's texts, computed by the render from the check state.
struct GiantParts {
    eyebrow: String,
    fig: Option<String>,
    word: String,
    right: String,
    right_bad: bool,
    sub: String,
    caps: String,
    tick: Color,
    caps_bad: bool,
}

/// The giant word with its consequence sub-row. Returns the element and
/// its exact height.
fn giant_block(parts: GiantParts, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let (size_px, long) = giant_px(&parts.word, &parts.right);
    let giant_h = size_px * GIANT_LEADING;
    let accent = readable(palette.primary, palette);
    let word_el = if long {
        div().flex_1().min_w(px(ZERO_PX)).truncate().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(parts.word.clone())
    } else {
        div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(parts.word.clone())
    };
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(parts.eyebrow, parts.fig, mono, palette))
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
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_color(if parts.right_bad { readable(palette.urgent_coral, palette).hsla() } else { accent.hsla() })
                        .child(ltr_isolate(&parts.right)),
                ),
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
                        .child(tick_el(parts.tick))
                        .child(div().min_w(px(ZERO_PX)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(parts.sub)),
                )
                .when(!parts.caps.is_empty(), |el| {
                    el.child(
                        div()
                            .flex_none()
                            .font_family(mono.clone())
                            .text_size(px(text::CAPTION))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if parts.caps_bad { readable(palette.urgent_coral, palette).hsla() } else { palette.on_surface_variant.hsla() })
                            .child(parts.caps.to_uppercase()),
                    )
                }),
        );
    let hgt = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + giant_h + SUBROW_GAP_PX + SUBROW_H_PX;
    (el.into_any_element(), hgt)
}

/// The strip's texts and fills, computed by its builder.
pub(super) struct StripParts {
    fill: Color,
    ink: Color,
    eyebrow: String,
    big: String,
    pill: Option<String>,
    side_big: String,
    side_sub: String,
    bottom: Option<AnyElement>,
    bottom_h: f32,
}

/// The primary strip: the big figure, its dark pill and the side figure
/// over a pastel fill, with the sunny shape bleeding off the top-right
/// corner clear of the figure. Returns the element and its exact
/// height; a long pill drops under the figure.
pub(super) fn strip_shell(parts: StripParts, _palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let ink = parts.ink;
    let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
    let inner_w = PANEL_W - PAD * 2.0 - STRIP_PAD_PX * 2.0;
    let big_w = parts.big.chars().count() as f32 * STRIP_BIG_PX * STRIP_BIG_CHAR_W;
    let pill_w = parts.pill.as_ref().map_or(0.0, |p| p.chars().count() as f32 * STRIP_PILL_TEXT_PX * STRIP_PILL_CHAR_W + STRIP_PILL_PAD_X_PX * 2.0);
    let wrapped = parts.pill.is_some() && big_w + tokens::MD + pill_w + STRIP_SIDE_EST_W > inner_w;
    let make_pill = |text: String| {
        div()
            .min_w(px(ZERO_PX))
            .overflow_hidden()
            .rounded_full()
            .bg(parts.ink.hsla())
            .px(px(STRIP_PILL_PAD_X_PX))
            .py(px(tokens::SM))
            .child(
                div()
                    .min_w(px(ZERO_PX))
                    .truncate()
                    .text_size(px(STRIP_PILL_TEXT_PX))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(parts.fill.hsla())
                    .child(text),
            )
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
        .child(ltr_isolate(&parts.big));
    let eyebrow_el = div()
        .h(px(STRIP_EYEBROW_H_PX))
        .flex_none()
        .font_family(mono.clone())
        .text_size(px(text::CAPTION))
        .font_weight(FontWeight::BOLD)
        .text_color(on_tint.hsla())
        .whitespace_nowrap()
        .truncate()
        .child(parts.eyebrow.to_uppercase());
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
            .when(!wrapped, |el| {
                el.when_some(parts.pill.clone(), |el, text| el.child(div().flex_1().min_w(px(ZERO_PX)).flex().child(make_pill(text))))
            })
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
                .child(div().flex_1().min_w(px(ZERO_PX)).flex().child(make_pill(parts.pill.clone().unwrap_or_default())))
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
                .child(ltr_isolate(&parts.side_big)),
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
                .child(parts.side_sub.to_uppercase()),
        );
    let bottom_h = parts.bottom.as_ref().map_or(0.0, |_| STRIP_BOTTOM_GAP_PX + parts.bottom_h);
    let strip_h = STRIP_PAD_PX * 2.0 + main_h.max(STRIP_SIDE_H_PX) + bottom_h;
    let el = div()
        .relative()
        .overflow_hidden()
        .h(px(strip_h))
        .flex_none()
        .rounded(px(crate::style::radius(STRIP_RADIUS_PX)))
        .bg(parts.fill.hsla())
        .child(
            shape_div(gpui_m3::ShapeName::Cookie6, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                .absolute()
                .right(px(-STRIP_SUNNY_BLEED_PX))
                .top(px(-STRIP_SUNNY_BLEED_PX)),
        )
        .child(
            div()
                .relative()
                .h_full()
                .p(px(STRIP_PAD_PX))
                .flex()
                .flex_col()
                .child(div().flex_1().row().items_center().child(main).child(side_el))
                .when_some(parts.bottom, |el, bottom| el.child(div().mt(px(STRIP_BOTTOM_GAP_PX)).h(px(parts.bottom_h)).flex_none().child(bottom))),
        );
    (el.into_any_element(), strip_h)
}

/// A source kind's badge fit and pastel turn: one shape and tint per
/// kind, kept consistent on every surface.
fn kind_badge(kind: SourceKind) -> (BadgeFit, u32) {
    use gpui_m3::ShapeName;
    match kind {
        SourceKind::Pacman => ((ShapeName::Cookie4, 0.52, 0.0), 0),
        SourceKind::Aur => ((ShapeName::Cookie6, 0.5, 0.0), 150),
        SourceKind::Flatpak => ((ShapeName::Square, 0.54, 0.0), 270),
        SourceKind::Apt => ((ShapeName::Square, 0.54, 0.0), 60),
        SourceKind::Dnf => ((ShapeName::Square, 0.58, 0.0), 180),
        SourceKind::Zypper => ((ShapeName::Pentagon, 0.52, 0.0), 210),
        SourceKind::Xbps => ((ShapeName::Square, 0.56, 0.0), 90),
        SourceKind::Apk => ((ShapeName::Square, 0.54, 0.0), 120),
        SourceKind::Pkg => ((ShapeName::Pill, 0.48, 0.0), 300),
    }
}

/// The circular check action: refresh while idle, a spinning inert
/// glyph while a check runs.
fn check_circle_button(m: &Shared, checking: bool, palette: &MandaraPalette) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let hovering = palette.surface_container_high.with_lightness((palette.surface_container_high.lightness() + FOOTER_HOVER_LIFT).min(1.0));
    let m = m.clone();
    let glyph = if checking {
        gpui::svg()
            .path("icons/refresh.svg")
            .size(px(SMALL_ICON_PX + 2.0))
            .flex_none()
            .text_color(accent.hsla())
            .with_animation("upd-spin", Animation::new(SPIN).repeat(), |svg, delta| svg.with_transformation(gpui::Transformation::rotate(gpui::radians(delta * std::f32::consts::TAU))))
            .into_any_element()
    } else {
        icon("refresh", SMALL_ICON_PX + 2.0, accent).into_any_element()
    };
    div()
        .id("upd-check")
        .size(px(CHECK_CIRCLE_PX))
        .flex_none()
        .rounded_full()
        .bg(palette.surface_container_high.hsla())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hovering.hsla()))
        .active(|s| s.rounded(px(crate::style::radius(CHECK_CIRCLE_PRESS_RADIUS_PX))))
        .when(checking, |el| el.opacity(CHECKING_OPACITY))
        .child(glyph)
        .when(!checking, |el| {
            el.on_click(move |_, _, cx| start_check(&m, None, cx))
        })
        .into_any_element()
}

/// The panel header: the arch package badge, the mono eyebrow, the one
/// checked line, and the circular check action.
fn panel_header(subtitle: String, trailing: AnyElement, palette: &MandaraPalette, mono: &SharedString) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(shape_badge("package", HEADER_BADGE_PX, BADGE_APP, HEADER_TURN, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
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
                        .child(t("Updates").to_uppercase()),
                )
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).whitespace_nowrap().truncate().child(subtitle)),
        )
        .child(trailing)
}

fn badge(label: impl Into<SharedString>, tint: Color, palette: &MandaraPalette) -> AnyElement {
    div()
        .flex_none()
        .h(px(BADGE_H_PX))
        .px(px(BADGE_PAD_X_PX))
        .rounded_full()
        .flex()
        .items_center()
        .bg(tint.with_alpha(alpha(BADGE_TINT, palette)).hsla())
        .font_features(tabular_nums())
        .text_size(px(BADGE_TEXT_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tint.hsla())
        .child(label.into())
        .into_any_element()
}

/// What an Update button does.
#[derive(Clone, Debug, PartialEq)]
enum UpdateAction {
    /// Mandara runs it, with progress and its own password dialog.
    Job(Request),
    /// The system job, then cargo-installed crates in the same panel.
    JobThenCargo {
        request: Request,
        packages: Vec<CargoTarget>,
    },
    /// Nothing Mandara can run here; the panel explains why. Never a terminal.
    Blocked(String),
}

/// Whether Mandara's own update job updates `kind` on `system`: Flatpak
/// always, a package manager only when it is the system's own (so `dnf` on
/// a Debian system goes to the terminal), the AUR on Arch when an AUR
/// helper (`aur`) is installed.
fn job_covers(kind: SourceKind, system: Option<System>, aur: Option<AurHelper>) -> bool {
    use mandara_services::sysupdate::plan::BackendId as B;
    match (kind, system) {
        (SourceKind::Flatpak, _) => true,
        (SourceKind::Aur, Some(System::Managed(B::Pacman))) => aur.is_some(),
        (_, Some(System::Managed(backend))) => matches!(
            (kind, backend),
            (SourceKind::Pacman, B::Pacman)
                | (SourceKind::Apt, B::Apt)
                | (SourceKind::Dnf, B::Dnf)
                | (SourceKind::Zypper, B::ZypperDup | B::ZypperUpdate)
                | (SourceKind::Xbps, B::Xbps)
                | (SourceKind::Apk, B::Apk)
                | (SourceKind::Pkg, B::Pkg)
        ),
        _ => false,
    }
}

/// The action of one source's Update button: just that source.
fn source_action(
    kind: SourceKind,
    command: &str,
    system: Option<System>,
    _in_mandara: bool,
    aur: Option<AurHelper>,
) -> UpdateAction {
    match (kind, aur) {
        (SourceKind::Flatpak, _) => UpdateAction::Job(Request::Flatpak),
        (SourceKind::Aur, Some(helper)) if job_covers(kind, system, aur) => {
            UpdateAction::Job(Request::Aur {
                helper,
                flatpak: false,
            })
        }
        (SourceKind::Cargo, _) => UpdateAction::Blocked(
            t("Cargo updates run in Mandara from Update or Update all").into(),
        ),
        _ if job_covers(kind, system, aur) => UpdateAction::Job(Request::System { flatpak: false }),
        _ => UpdateAction::Blocked(blocked_reason(kind, system, aur, command)),
    }
}

fn blocked_reason(
    kind: SourceKind,
    system: Option<System>,
    aur: Option<AurHelper>,
    command: &str,
) -> String {
    if kind == SourceKind::Aur && aur.is_none() {
        return t("No AUR helper is installed (paru, yay, pikaur, Aura, trizen or Shelly)").into();
    }
    if let Some(explanation) = system.and_then(System::explanation) {
        return explanation;
    }
    tf(
        "Mandara can't run this update here ({command})",
        &[("command", &command)],
    )
}

/// The action of "Update all": one job in Mandara when it covers every
/// pending source (on Arch: pacman, then the AUR helper, then Flatpak).
/// Cargo alone runs as its own rootless job; mixed with a package manager
/// the system job runs first, then Cargo. A source Mandara cannot update
/// here stays blocked in the panel.
fn all_action(
    kinds: &[SourceKind],
    cargo_packages: &[CargoTarget],
    aur: Option<AurHelper>,
    system: Option<System>,
    in_mandara: bool,
) -> UpdateAction {
    let _ = in_mandara;
    // Cargo-only: its own rootless job updates exactly the outdated crates.
    if kinds == [SourceKind::Cargo] {
        return UpdateAction::Job(Request::Cargo {
            packages: cargo_packages.to_vec(),
        });
    }
    let cargo = kinds.contains(&SourceKind::Cargo);
    let rest: Vec<SourceKind> = kinds
        .iter()
        .copied()
        .filter(|k| *k != SourceKind::Cargo)
        .collect();
    let flatpak = rest.contains(&SourceKind::Flatpak);
    let covered = rest.iter().all(|&k| job_covers(k, system, aur));
    let aur_pending = aur.filter(|_| rest.contains(&SourceKind::Aur));
    // Only AUR packages (and Flatpak) pending: the repositories are
    // current, so the AUR step needs no root step (and no second password).
    let system_pending = rest
        .iter()
        .any(|k| !matches!(k, SourceKind::Aur | SourceKind::Flatpak));
    let request = system.filter(|_| covered).and_then(|s| match aur_pending {
        Some(helper) if system_pending => Some(Request::SystemAur { flatpak, helper }),
        Some(helper) => Some(Request::Aur { helper, flatpak }),
        // Repositories are current: Flatpak alone needs no system upgrade
        // and no password.
        None if !system_pending && flatpak => Some(Request::Flatpak),
        None => system::system_request(s, flatpak),
    });
    match request {
        Some(r) if cargo => UpdateAction::JobThenCargo {
            request: r,
            packages: cargo_packages.to_vec(),
        },
        Some(r) => UpdateAction::Job(r),
        None if rest.is_empty() && cargo => UpdateAction::Job(Request::Cargo {
            packages: cargo_packages.to_vec(),
        }),
        None if rest.iter().all(|k| matches!(k, SourceKind::Flatpak)) && flatpak && !cargo => {
            UpdateAction::Job(Request::Flatpak)
        }
        None if rest
            .iter()
            .all(|k| matches!(k, SourceKind::Flatpak | SourceKind::Cargo))
            && flatpak
            && cargo =>
        {
            UpdateAction::JobThenCargo {
                request: Request::Flatpak,
                packages: cargo_packages.to_vec(),
            }
        }
        None => UpdateAction::Blocked(
            system
                .and_then(System::explanation)
                .unwrap_or_else(|| t("Mandara can't update every pending source here").into()),
        ),
    }
}


/// Starts `action`; records a toast on `m` when it can't start.
fn run_action(m: &Shared, action: &UpdateAction, cx: &mut App) {
    match action {
        UpdateAction::Job(r) => {
            if let Err(e) = system::start(r.clone(), cx) {
                m.borrow_mut().status = Some((false, e, Instant::now()));
            } else {
                system::clear_follow_up_cargo();
            }
        }
        UpdateAction::JobThenCargo { request, packages } => {
            if let Err(e) = system::start(request.clone(), cx) {
                m.borrow_mut().status = Some((false, e, Instant::now()));
            } else {
                system::set_follow_up_cargo(packages.clone());
            }
        }
        UpdateAction::Blocked(reason) => {
            m.borrow_mut().status = Some((false, reason.clone(), Instant::now()));
        }
    }
    notify(m, cx);
}

/// An "Update" button (runs the update, or explains why it can't): the one
/// filled action in the hero, a tonal pill beside a group.
fn update_button(id: ElementId, label: &'static str, action: UpdateAction, m: &Shared, palette: &MandaraPalette, filled: bool) -> AnyElement {
    use crate::components::buttons::{Ink, designed};
    let accent = readable(palette.primary, palette);
    let (bg, ink) = if filled { (palette.primary, palette.on_primary) } else { (accent.with_alpha(alpha(TINT_FILL, palette)), accent) };
    let hover = if filled { bg.mix(ink, crate::kit::alpha::HOVER_FILLED) } else { accent.with_alpha(alpha(TINT_HOVER, palette)) };
    let m = m.clone();
    let runs = matches!(action, UpdateAction::Job(_) | UpdateAction::JobThenCargo { .. });
    let busy = runs && system::running();
    let glyph = if runs { "download" } else { "info" };
    let el = div().id(id.clone()).h(px(BUTTON_H)).px(px(BUTTON_PAD_X_PX)).flex_none();
    designed(el, id, BUTTON_H, false, Ink { bg: Some(bg), hover, outline: None }, Some(palette), |el| {
        el.rounded_full().bg(bg.hsla()).hover(move |s| s.bg(hover.hsla()))
    })
        .row()
        .items_center()
        .gap(px(BUTTON_GAP_PX))
        .cursor_pointer()
        .text_size(px(BUTTON_TEXT_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.hsla())
        .child(icon(glyph, SMALL_ICON_PX, ink))
        .child(label)
        .when(busy, |el| el.opacity(BUSY_OPACITY))
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            if !busy {
                run_action(&m, &action, cx);
            }
        })
        .into_any_element()
}

/// `old → new`, the changed tail of `new` lit with the accent. Versions stay
/// left to right in every language, so they are laid out (and isolated) as
/// such inside a right-to-left row.
fn version_cell(p: &Package, palette: &MandaraPalette) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let dim = palette.on_surface_variant;
    let cell = div().flex_none().ltr_row().items_center().gap(px(INLINE_GAP_PX)).font_features(tabular_nums()).text_size(px(text::BODY_S));
    if p.old.is_empty() && p.new.is_empty() {
        return cell
            .text_color(dim.hsla())
            .child(t("update available"))
            .into_any_element();
    }
    let (same, changed) = updates::version_split(&p.old, &p.new);
    cell.when(!p.old.is_empty(), |el| {
        el.child(div().max_w(px(OLD_VERSION_MAX_W)).truncate().text_color(dim.with_alpha(OLD_VERSION_ALPHA).hsla()).child(ltr_isolate(&p.old))).child(icon("arrow", ARROW_ICON_PX, dim))
    })
    .child(
        div()
            .ltr_row()
            .whitespace_nowrap()
            .child(div().text_color(palette.on_surface.hsla()).child(ltr_isolate(same)))
            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(accent.hsla()).child(ltr_isolate(changed))),
    )
    .into_any_element()
}

/// One package row inside its source's block; `index` is its position
/// in the list (a cheap element id instead of formatting the name into
/// one on every frame).
fn package_row(index: usize, p: &Package, palette: &MandaraPalette) -> AnyElement {
    let bg = palette.surface_container;
    let hover = bg.mix(palette.on_surface, alpha(ROW_HOVER, palette));
    div()
        .id(ElementId::named_usize("upd-pkg", index))
        .h(px(PKG_ROW_H))
        .flex_none()
        .px(px(PKG_PAD_X))
        .rounded(px(crate::style::radius(PKG_RADIUS)))
        .bg(bg.hsla())
        .row()
        .items_center()
        .gap(px(ROW_INNER_GAP_PX))
        .hover(move |s| s.bg(hover.hsla()))
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .flex()
                .items_center()
                .gap(px(INLINE_GAP_PX))
                .child(div().min_w(px(ZERO_PX)).truncate().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).child(p.name.clone()))
                .when_some(p.repo.clone(), |el, r| el.child(badge(r, readable(palette.tertiary, palette), palette))),
        )
        .child(version_cell(p, palette))
        .into_any_element()
}

fn chevron(expanded: bool, kind: SourceKind, palette: &MandaraPalette) -> AnyElement {
    let rtl = crate::bidi::rtl();
    div()
        .size(px(CHEVRON_BOX_PX))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(crate::components::motion::chevron(
            SharedString::from(format!("updates-chevron-{kind:?}")),
            expanded,
            0.0,
            if rtl { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 },
            gpui::svg().path(format!("icons/{}.svg", dir_icon("chevron-right"))).size(px(SMALL_ICON_PX)).flex_none().text_color(palette.on_surface_variant.hsla()),
        ))
        .into_any_element()
}

/// One source as a separated pill row: its kind badge, name over the
/// state detail (the command, or the error/hint), the count with a
/// state caps word only where pending isn't already implied, its
/// Update pill and chevron. Clicking toggles its package block.
fn source_row(report: &SourceReport, shown: usize, expanded: bool, action: UpdateAction, m: &Shared, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
    let kind = report.kind;
    let n = report.packages.len();
    // The sub-line: the command (in mono, left-to-right in every
    // language), or the problem in its voice.
    let (tint, detail, command_font): (Color, String, bool) = if let Some(e) = &report.error {
        (readable(palette.urgent_coral, palette), e.clone(), false)
    } else if let Some(h) = &report.hint {
        (readable(palette.warning_amber, palette), h.clone(), false)
    } else {
        (palette.on_surface_variant, ltr_isolate(&report.command), true)
    };
    let (count_text, state_caps, state_color): (String, Option<String>, Color) = if report.error.is_some() {
        ("–".to_string(), Some(t("Failed").to_uppercase()), readable(palette.urgent_coral, palette))
    } else if report.hint.is_some() {
        ("–".to_string(), Some(t("Needs pacman-contrib").to_uppercase()), readable(palette.warning_amber, palette))
    } else if n == 0 {
        ("0".to_string(), Some(t("Up to date").to_uppercase()), readable(palette.success_emerald, palette))
    } else if shown < n {
        (format!("{shown}/{n}"), None, palette.on_surface_variant)
    } else {
        (n.to_string(), None, palette.on_surface_variant)
    };
    let hover = palette.surface_container_low.mix(palette.on_surface, alpha(ROW_HOVER, palette));
    let m2 = m.clone();
    let open = expanded && n > 0;
    let (fit, turn) = kind_badge(kind);
    div()
        .id(ElementId::Name(SharedString::new_static(kind.id())))
        .h(px(SRC_ROW_H))
        .flex_none()
        .pl(px(SRC_PAD_L))
        .pr(px(SRC_PAD_R))
        .rounded_full()
        .bg(if open { palette.surface_container_high.hsla() } else { palette.surface_container_low.hsla() })
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .when(n > 0, |el| el.cursor_pointer())
        .when(!open, |el| el.when(n > 0, |el| el.hover(move |s| s.bg(hover.hsla()))))
        .child(shape_badge(source_icon(kind), SRC_SEAT_PX, fit, turn, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .flex()
                .flex_col()
                .gap(px(LINE_GAP_PX))
                .child(div().min_w(px(ZERO_PX)).truncate().whitespace_nowrap().text_size(px(text::BODY)).font_weight(FontWeight::SEMIBOLD).child(kind.label()))
                .child(
                    div()
                        .min_w(px(ZERO_PX))
                        .truncate()
                        .whitespace_nowrap()
                        .text_size(px(text::BODY_S))
                        .text_color(tint.hsla())
                        .when(command_font, |el| el.font_family(mono.clone()))
                        .child(detail),
                ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .child(div().font_features(tabular_nums()).text_size(px(text::LABEL + 1.0)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(ltr_isolate(&count_text)))
                .when_some(state_caps, |el, caps| {
                    el.mt(px(SRC_STATE_GAP_PX)).child(
                        div()
                            .font_family(mono.clone())
                            .text_size(px(SRC_STATE_TEXT_PX))
                            .font_weight(FontWeight::BOLD)
                            .text_color(state_color.hsla())
                            .whitespace_nowrap()
                            .child(caps),
                    )
                }),
        )
        .when(n > 0, |el| el.child(update_button("upd-run".into(), t("Update"), action, m, palette, false)).child(chevron(expanded, kind, palette)))
        .on_click(move |_, window, _| {
            if n == 0 {
                return;
            }
            let mut mb = m2.borrow_mut();
            let first = first_open(mb.result.as_deref());
            let set = mb
                .expanded
                .get_or_insert_with(|| first.into_iter().collect());
            if !set.remove(&kind) {
                set.insert(kind);
            }
            window.refresh();
        })
        .into_any_element()
}

/// The expanded package block under an open source row.
fn package_block(rows: Vec<AnyElement>, palette: &MandaraPalette) -> AnyElement {
    div()
        .rounded(px(crate::style::radius(PKG_BLOCK_RADIUS)))
        .bg(palette.surface_container_low.hsla())
        .p(px(PKG_BLOCK_PAD_PX))
        .flex()
        .flex_col()
        .gap(px(PKG_GAP))
        .children(rows)
        .into_any_element()
}

/// The group open by default: the first source with packages.
fn first_open(result: Option<&CheckResult>) -> Option<SourceKind> {
    result?
        .sources
        .iter()
        .find(|s| !s.packages.is_empty())
        .map(|s| s.kind)
}

/// News cards shown for up to `count` headlines (one card while loading,
/// on errors or with no news).
fn news_shown(m: &Shared, count: usize) -> usize {
    match &m.borrow().news {
        Some(Ok(items)) => items.len().clamp(1, count.max(1)),
        _ => 1,
    }
}

/// The `i`-th news pill row (the section eyebrow carries the feed's
/// name, so the sub-line is just the date).
fn news_row(m: &Shared, i: usize, palette: &MandaraPalette) -> AnyElement {
    let (item, loading, error) = {
        let mb = m.borrow();
        match &mb.news {
            Some(Ok(items)) => (items.get(i).cloned(), mb.news_loading, None),
            Some(Err(e)) => (None, mb.news_loading, Some(e.clone())),
            None => (None, true, None),
        }
    };
    let (title, sub) = match (&item, &error) {
        (Some(n), _) => {
            let when = n.published.map(|ts| {
                use chrono::TimeZone as _;
                chrono::Local
                    .timestamp_opt(ts, 0)
                    .single()
                    .map(|d| d.format("%d %b %Y").to_string())
                    .unwrap_or_default()
            });
            (n.title.clone(), when.unwrap_or_default())
        }
        (None, Some(e)) => (t("News unavailable").to_string(), e.clone()),
        (None, None) if loading => (
            t("Loading Arch news…").to_string(),
            "archlinux.org".to_string(),
        ),
        (None, None) => (t("No news").to_string(), "archlinux.org".to_string()),
    };
    let link = item.map(|n| n.link).filter(|l| !l.is_empty());
    let hover = palette.surface_container_low.mix(palette.on_surface, NEWS_HOVER_ALPHA);
    // The bell seat takes the tertiary hue's pastel turn.
    let turn = (palette.tertiary.hue() - palette.primary.hue()).rem_euclid(360.0) as u32;
    const NEWS_FIT: BadgeFit = (gpui_m3::ShapeName::Square, 0.54, 0.0);
    div()
        .id(("upd-news", i))
        .h(px(NEWS_ROW_H))
        .flex_none()
        .pl(px(SRC_PAD_L))
        .pr(px(tokens::LG))
        .rounded_full()
        .bg(palette.surface_container_low.hsla())
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .when(link.is_some(), |el| el.cursor_pointer().hover(move |s| s.bg(hover.hsla())))
        .child(shape_badge("bell", NEWS_BADGE_PX, NEWS_FIT, turn, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .flex()
                .flex_col()
                .gap(px(LINE_GAP_PX))
                .child(div().min_w(px(ZERO_PX)).truncate().whitespace_nowrap().text_size(px(text::BODY_S)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(title))
                .child(div().min_w(px(ZERO_PX)).truncate().whitespace_nowrap().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(sub)),
        )
        .when(link.is_some(), |el| {
            el.child(icon(
                "external",
                NEWS_LINK_ICON_PX,
                palette.on_surface_variant,
            ))
        })
        .on_click(move |_, _, _| {
            if let Some(link) = link.clone() {
                std::thread::spawn(move || {
                    if let Err(e) = mandara_services::session::open_uri(&link) {
                        tracing::warn!("updates: {e}");
                    }
                });
            }
        })
        .into_any_element()
}

/// The designed empty block: a tinted disc alone, or with its title and
/// hint where those facts live nowhere else. Returns the element and
/// its exact height.
fn disc_block(icon_name: &'static str, title: Option<String>, hint: Option<String>, spinning: bool, palette: &MandaraPalette) -> (AnyElement, f32) {
    let accent = readable(palette.primary, palette);
    let glyph: AnyElement = if spinning {
        gpui::svg()
            .path("icons/refresh.svg")
            .size(px(DISC_PX * 0.42))
            .flex_none()
            .text_color(accent.hsla())
            .with_animation("upd-spin-disc", Animation::new(SPIN).repeat(), |svg, delta| svg.with_transformation(gpui::Transformation::rotate(gpui::radians(delta * std::f32::consts::TAU))))
            .into_any_element()
    } else {
        icon(icon_name, DISC_PX * 0.42, accent).into_any_element()
    };
    let with_text = title.is_some();
    let h = if with_text { DISC_TEXT_BLOCK_H } else { DISC_BLOCK_H };
    let el = div()
        .h(px(h))
        .rounded(px(crate::style::radius(PKG_BLOCK_RADIUS)))
        .bg(palette.surface_container_low.hsla())
        .p(px(DISC_BLOCK_PAD))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(div().size(px(DISC_PX)).flex_none().rounded_full().bg(palette.surface_container_high.hsla()).flex().items_center().justify_center().child(glyph))
        .when_some(title, |el, title| {
            el.child(div().mt(px(DISC_TEXT_GAP_PX)).h(px(DISC_TITLE_H)).flex_none().min_w(px(ZERO_PX)).truncate().whitespace_nowrap().text_size(px(text::BODY)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(title))
        })
        .when_some(hint, |el, hint| {
            el.child(div().mt(px(DISC_LINE_GAP_PX)).h(px(DISC_HINT_H)).flex_none().min_w(px(ZERO_PX)).line_clamp(2).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).text_center().child(hint))
        })
        .into_any_element();
    (el, h)
}


fn search_box(field: &Entity<TextField>, query: &str, palette: &MandaraPalette, cx: &mut App) -> AnyElement {
    let f = field.clone();
    let focused = crate::components::inputs::embed(field, cx);
    crate::components::inputs::search_frame(div(), SEARCH_H / 2.0, focused, palette)
        .flex_1()
        .min_w(px(0.0))
        .h(px(SEARCH_H))
        .pad_start(px(SEARCH_PAD_L_PX))
        .pad_end(px(SEARCH_PAD_R_PX))
        .row()
        .items_center()
        .gap(px(SEARCH_GAP_PX))
        .child(icon("search", SEARCH_ICON_PX, palette.on_surface_variant))
        .child(div().flex_1().min_w(px(0.0)).child(field.clone()))
        .when(!query.is_empty(), |el| {
            el.child(icon_button(
                "upd-clear",
                "close",
                CLEAR_BUTTON_PX,
                palette.on_surface_variant,
                None,
                move |window, cx| {
                    f.update(cx, |f, _| f.set(""));
                    window.refresh();
                },
            ))
        })
        .into_any_element()
}

fn toast(ok: bool, msg: String, palette: &MandaraPalette) -> AnyElement {
    let tint = readable(
        if ok {
            palette.success_emerald
        } else {
            palette.urgent_coral
        },
        palette,
    );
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
                .h(px(TOAST_H_PX))
                .pl(px(TOAST_PAD_L_PX))
                .pr(px(TOAST_PAD_R_PX))
                .rounded_full()
                .bg(palette.surface_container_high.hsla())
                .shadow(vec![glow(Color::oklch(0.0, 0.0, 0.0).with_alpha(alpha(TOAST_SHADOW, palette)), TOAST_SHADOW_BLUR_PX, 0.0, TOAST_SHADOW_DY_PX)])
                .row()
                .items_center()
                .gap(px(TOAST_GAP_PX))
                .child(
                    div()
                        .size(px(TOAST_ICON_DISC_PX))
                        .flex_none()
                        .rounded_full()
                        .bg(tint.with_alpha(TOAST_ICON_FILL_ALPHA).hsla())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(if ok { "check" } else { "alert" }, SMALL_ICON_PX, tint)),
                )
                .child(
                    div()
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(text::BODY_S))
                        .font_weight(FontWeight::MEDIUM)
                        .child(msg),
                ),
        )
        .into_any_element()
}


/// How often an open panel checks (without re-rendering) whether the
/// host has closed it.
const CLOSE_POLL: Duration = Duration::from_secs(1);

/// Runs a panel's clean-up once the host has fully closed it: armed by
/// the first visible render, it polls the host-set progress (no renders)
/// and stops itself after `on_close`.
#[derive(Clone, Default)]
struct CloseWatch(Rc<Cell<bool>>);

impl CloseWatch {
    /// Starts watching `p` unless already watching; reports whether it did.
    fn arm(&self, p: &PanelCx, on_close: impl FnOnce(&mut App) + 'static, cx: &mut App) -> bool {
        if self.0.replace(true) {
            return false;
        }
        let (flag, p) = (self.0.clone(), p.clone());
        cx.spawn(async move |cx| {
            while p.progress() > 0.0 {
                cx.background_executor().timer(CLOSE_POLL).await;
            }
            flag.set(false);
            cx.update(on_close);
        })
        .detach();
        true
    }
}

struct View {
    p: PanelCx,
    m: Shared,
    field: Entity<TextField>,
    size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>,
    watch: CloseWatch,
}

impl View {
    /// Frees the package lists when the last panel closes.
    fn watch_close(&self, cx: &mut App) {
        let m = self.m.clone();
        let armed = self.watch.arm(
            &self.p,
            move |_| {
                let mut mb = m.borrow_mut();
                mb.open_panels = mb.open_panels.saturating_sub(1);
                if mb.open_panels == 0 {
                    mb.free_panel_data();
                }
            },
            cx,
        );
        if armed {
            self.m.borrow_mut().open_panels += 1;
        }
    }

    /// The reopened panel while its result reloads: the header and a
    /// placeholder disc at the last height (no reflow when it lands).
    fn reloading(&self, checked_at: i64, checking: bool, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
        let body_h = (f32::from(self.size_cell.get().height) - PAD * 2.0 - HEADER_H - GAP).max(DISC_BLOCK_H);
        let head = panel_header(checked_label(checked_at), check_circle_button(&self.m, checking, palette), palette, mono);
        let accent = readable(palette.primary, palette);
        div()
            .relative()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(reveal(&self.p, 0, head))
            .child(
                reveal(
                    &self.p,
                    1,
                    div()
                        .h(px(body_h))
                        .rounded(px(crate::style::radius(PKG_BLOCK_RADIUS)))
                        .bg(palette.surface_container_low.hsla())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().size(px(DISC_PX)).flex_none().rounded_full().bg(palette.surface_container_high.hsla()).flex().items_center().justify_center().child(icon("package", DISC_PX * 0.42, accent))),
                ),
            )
            .into_any_element()
    }

    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        let m = &self.m;
        m.borrow().views.track(window);
        let s = settings(cx);
        let visible = self.p.progress() > 0.0;
        if visible {
            self.watch_close(cx);
        }
        let mono = fonts(cx).mono;
        let (freed_at, checking) = {
            let mb = m.borrow();
            (mb.checked_at.filter(|_| mb.result.is_none()), mb.checking)
        };
        if let Some(at) = freed_at {
            if visible {
                reload_result(m, cx);
            }
            return self.reloading(at, checking, palette, &mono);
        }
        let query = self.field.read(cx).value.clone();
        let q = query.trim().to_string();

        // Toast lifetime.
        let status = {
            let mut mb = m.borrow_mut();
            let toast_for = crate::state::config(cx).read(cx).snapshot().panels.toast();
            if mb
                .status
                .as_ref()
                .is_some_and(|(_, _, at)| at.elapsed() >= toast_for)
            {
                mb.status = None;
            }
            mb.status.clone()
        };
        if let Some((_, _, at)) = &status {
            redraw_in(
                crate::state::config(cx)
                    .read(cx)
                    .snapshot()
                    .panels
                    .toast()
                    .saturating_sub(at.elapsed())
                    + EXPIRY_MARGIN,
                window,
                cx,
            );
        }

        let (result, checking, expanded, helper, system) = {
            let mb = m.borrow();
            (
                mb.result.clone(),
                mb.checking,
                mb.expanded.clone(),
                mb.helper,
                mb.system,
            )
        };
        let reports: &[SourceReport] = result.as_ref().map_or(&[], |r| &r.sources);
        let total: usize = reports.iter().map(|r| r.packages.len()).sum();
        let has_pacman = reports.iter().any(|r| r.kind == SourceKind::Pacman);
        let nixos = system == Some(System::NixOs);
        let show_news = s.news && has_pacman && !nixos;
        let failed_count = reports.iter().filter(|r| r.error.is_some() || r.hint.is_some()).count();
        let pending_kinds: Vec<SourceKind> = reports.iter().filter(|r| !r.packages.is_empty()).map(|r| r.kind).collect();
        let accent = readable(palette.primary, palette);

        let job = system::job_parts(m, palette, cx, &mono);
        let nix_view = nixos.then(|| {
            if visible {
                system::load_nix(m, cx);
            }
            m.borrow_mut().nix.keep.get_or_insert(s.nixos_keep);
            system::nix_view(m, palette, &mono)
        });
        if visible && show_news {
            fetch_news(m, cx);
        }

        let subtitle = if nixos {
            system::nix_setup_title(m)
        } else {
            match (&result, checking) {
                (_, true) => t("Checking for updates…").to_string(),
                (Some(r), false) => checked_label(r.checked_at),
                (None, false) => t("Not checked yet").to_string(),
            }
        };
        let head = panel_header(subtitle, check_circle_button(m, checking, palette), palette, &mono);

        // The giant's texts, by state. Each fact is stated once here or
        // in the header.
        let fig_sources = |n: usize| if n == 1 { t("1 source").to_string() } else { tf("{count} sources", &[("count", &n)]) };
        let giant_parts = if nixos {
            let (current, loaded) = system::nix_headline(m);
            match current {
                Some((num, version, kernel)) => GiantParts {
                    eyebrow: t("NixOS").to_string(),
                    fig: None,
                    word: t("Generation").to_string(),
                    right: num.to_string(),
                    right_bad: false,
                    sub: tf("NixOS {version} · kernel {kernel}", &[("version", &version), ("kernel", &kernel)]),
                    caps: t("Current").to_string(),
                    tick: accent,
                    caps_bad: false,
                },
                None => GiantParts {
                    eyebrow: t("NixOS").to_string(),
                    fig: None,
                    word: t("Generation").to_string(),
                    right: "—".to_string(),
                    right_bad: false,
                    sub: if loaded { t("No system generations found").to_string() } else { t("Reading generations…").to_string() },
                    caps: String::new(),
                    tick: palette.on_surface_variant,
                    caps_bad: false,
                },
            }
        } else if checking && result.is_none() {
            GiantParts {
                eyebrow: t("Checking now").to_string(),
                fig: Some("—".to_string()),
                word: t("Updates").to_string(),
                right: "—".to_string(),
                right_bad: false,
                sub: t("Asking each package manager").to_string(),
                caps: t("Checking").to_string(),
                tick: accent,
                caps_bad: false,
            }
        } else if let Some((sub_text, tone)) = job.as_ref().and_then(|j| j.finished.clone()) {
            let (caps, tick, caps_bad) = match tone {
                system::FinishedTone::Done => (t("Done").to_string(), readable(palette.success_emerald, palette), false),
                system::FinishedTone::Cancelled => (t("Cancelled").to_string(), palette.on_surface_variant, false),
                system::FinishedTone::Failed => (t("Failed").to_string(), readable(palette.urgent_coral, palette), true),
            };
            GiantParts {
                eyebrow: t("Last update").to_string(),
                fig: Some(fig_sources(reports.len())),
                word: t("Updates").to_string(),
                right: total.to_string(),
                right_bad: false,
                sub: sub_text,
                caps,
                tick,
                caps_bad,
            }
        } else if result.is_none() {
            GiantParts {
                eyebrow: t("Update state").to_string(),
                fig: Some("—".to_string()),
                word: t("Updates").to_string(),
                right: "—".to_string(),
                right_bad: false,
                sub: t("Press Check now to look for updates").to_string(),
                caps: t("Not checked").to_string(),
                tick: palette.on_surface_variant,
                caps_bad: false,
            }
        } else if total > 0 {
            let joined = pending_kinds.iter().map(|k| k.label()).collect::<Vec<_>>().join(", ");
            GiantParts {
                eyebrow: t("Update state").to_string(),
                fig: Some(fig_sources(pending_kinds.len())),
                word: t("Updates").to_string(),
                right: total.to_string(),
                right_bad: false,
                sub: tf("Pending in {sources}", &[("sources", &joined)]),
                caps: t("Pending").to_string(),
                tick: if failed_count > 0 { readable(palette.urgent_coral, palette) } else { accent },
                caps_bad: false,
            }
        } else if failed_count > 0 {
            GiantParts {
                eyebrow: t("Update state").to_string(),
                fig: Some(fig_sources(reports.len())),
                word: t("Updates").to_string(),
                right: "0".to_string(),
                right_bad: true,
                sub: if failed_count == 1 { t("1 source couldn't be checked").to_string() } else { tf("{count} sources couldn't be checked", &[("count", &failed_count)]) },
                caps: t("Check failed").to_string(),
                tick: readable(palette.urgent_coral, palette),
                caps_bad: true,
            }
        } else {
            GiantParts {
                eyebrow: t("Update state").to_string(),
                fig: Some(fig_sources(reports.len())),
                word: t("Updates").to_string(),
                right: "0".to_string(),
                right_bad: false,
                sub: t("Everything is up to date").to_string(),
                caps: t("Current").to_string(),
                tick: readable(palette.success_emerald, palette),
                caps_bad: false,
            }
        };
        let (giant_el, giant_h) = giant_block(giant_parts, palette, &mono);

        // The strip: the job while one shows, else the failed source,
        // else the biggest pending source.
        let mut below: Vec<(AnyElement, f32)> = Vec::new();
        let mut job_footer: Vec<AnyElement> = Vec::new();
        let strip: Option<(AnyElement, f32)> = if let Some(parts) = job {
            job_footer = parts.footer;
            below = parts.below;
            Some((parts.strip, parts.strip_h))
        } else if failed_count > 0 && !nixos {
            let bad = reports.iter().find(|r| r.error.is_some()).or_else(|| reports.iter().find(|r| r.hint.is_some())).expect("a failed source");
            Some(strip_shell(
                StripParts {
                    fill: palette.urgent_coral,
                    ink: palette.on_primary,
                    eyebrow: t("Check failed").to_string(),
                    big: "–".to_string(),
                    pill: Some(bad.kind.label().to_string()),
                    side_big: failed_count.to_string(),
                    side_sub: if failed_count == 1 { t("Source failed").to_string() } else { t("Sources failed").to_string() },
                    bottom: None,
                    bottom_h: 0.0,
                },
                palette,
                &mono,
            ))
        } else if total > 0 && !nixos {
            let top = reports.iter().max_by_key(|r| r.packages.len()).expect("pending packages");
            let share = (top.packages.len() as f64 / total as f64 * 100.0).round() as u64;
            Some(strip_shell(
                StripParts {
                    fill: palette.primary,
                    ink: palette.on_primary,
                    eyebrow: t("Biggest source").to_string(),
                    big: top.packages.len().to_string(),
                    pill: Some(top.kind.label().to_string()),
                    side_big: format!("{share}%"),
                    side_sub: t("Of all pending").to_string(),
                    bottom: None,
                    bottom_h: 0.0,
                },
                palette,
                &mono,
            ))
        } else {
            None
        };
        let strip_h = strip.as_ref().map(|(_, h)| *h);
        let below_h: f32 = below.iter().map(|(_, h)| GAP + *h).sum();

        // Sources and their packages (today's expand/search semantics).
        let searching = !q.is_empty();
        let open = expanded.unwrap_or_else(|| first_open(result.as_deref()).into_iter().collect());
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut content_h = 0.0f32;
        let mut matches = 0usize;
        let mut package_index = 0usize;
        let push_row = |el: AnyElement, h: f32, rows: &mut Vec<AnyElement>, content_h: &mut f32| {
            if !rows.is_empty() {
                *content_h += SRC_GAP;
            }
            *content_h += h;
            rows.push(el);
        };
        for r in reports {
            let hits = matching(r, &q);
            matches += hits.len();
            if searching && hits.is_empty() {
                continue;
            }
            let is_open = !r.packages.is_empty() && (searching || open.contains(&r.kind));
            let action = match r.kind {
                SourceKind::Cargo => UpdateAction::Job(Request::Cargo { packages: r.packages.iter().map(CargoTarget::from_package).collect() }),
                _ => source_action(r.kind, &r.command, system, true, helper),
            };
            let row_el = source_row(r, hits.len(), is_open, action, m, palette, &mono);
            push_row(row_el, SRC_ROW_H, &mut rows, &mut content_h);
            if is_open {
                let shown: Vec<AnyElement> = hits.iter().take(ROWS_PER_GROUP).map(|p| {
                    let el = package_row(package_index, p, palette);
                    package_index += 1;
                    el
                }).collect();
                let n = shown.len() as f32;
                let block_h = PKG_BLOCK_PAD_PX * 2.0 + n * PKG_ROW_H + (n - 1.0).max(0.0) * PKG_GAP;
                let block = package_block(shown, palette);
                push_row(block, block_h, &mut rows, &mut content_h);
            }
        }
        enum EmptyKind {
            Disc,
            DiscText(String, String),
        }
        let empty_kind: Option<(&'static str, EmptyKind)> = if result.is_none() {
            Some(if checking { ("refresh", EmptyKind::Disc) } else { ("package", EmptyKind::Disc) })
        } else if reports.is_empty() {
            Some(("package", EmptyKind::DiscText(t("No package manager found").to_string(), t("Supports pacman, AUR helpers, APT, DNF, Zypper, XBPS, apk, Cargo and Flatpak").to_string())))
        } else if searching && matches == 0 {
            Some(("search", EmptyKind::DiscText(tf("No package matches \u{201c}{query}\u{201d}", &[("query", &q)]), t("Try another name or repository").to_string())))
        } else {
            None
        };
        let (list_el, list_h): (Option<AnyElement>, f32) = match &empty_kind {
            Some((glyph, EmptyKind::Disc)) => {
                let (el, h) = disc_block(glyph, None, None, *glyph == "refresh", palette);
                (Some(el), h)
            }
            Some((glyph, EmptyKind::DiscText(title, hint))) => {
                let (el, h) = disc_block(glyph, Some(title.clone()), Some(hint.clone()), false, palette);
                (Some(el), h)
            }
            None => {
                let list_cap = if below_h > 0.0 { (LIST_MAX_H - below_h).max(LIST_MIN_H) } else { LIST_MAX_H };
                let clipped_h = content_h.min(list_cap);
                let fill = crate::shell::frame_color(palette);
                let clipped = content_h > list_cap + SIZE_EPSILON_PX;
                let el = div()
                    .relative()
                    .h(px(clipped_h))
                    .child(div().id("upd-list").size_full().overflow_y_scroll().flex().flex_col().gap(px(SRC_GAP)).children(rows))
                    .when(clipped, |el| el.child(div().absolute().left_0().right_0().bottom_0().h(px(LIST_FADE_H_PX)).bg(oklab_gradient(ANGLE_DOWN_DEG, fill.with_alpha(0.0), fill))))
                    .into_any_element();
                (Some(el), clipped_h)
            }
        };
        // On NixOS the generations view replaces the package list; only
        // pending Flatpak updates are listed below it.
        let show_list = !nixos || total > 0;
        let sources_el: Option<AnyElement> = if empty_kind.is_some() {
            list_el
        } else {
            list_el.map(|list| {
                div()
                    .flex()
                    .flex_col()
                    .child(eyebrow_row(t("Sources").to_string(), None, &mono, palette))
                    .child(div().mt(px(SECTION_GAP_PX)).child(list))
                    .into_any_element()
            })
        };
        let sources_h = if show_list {
            if empty_kind.is_some() { list_h } else { EYEBROW_H_PX + SECTION_GAP_PX + list_h }
        } else {
            0.0
        };

        let show_search = total > SEARCH_MIN;
        let news_n = if show_news { news_shown(m, s.news_count) } else { 0 };
        let news_h = if news_n > 0 { EYEBROW_H_PX + SECTION_GAP_PX + news_n as f32 * NEWS_ROW_H + (news_n - 1) as f32 * SRC_GAP } else { 0.0 };
        let nix_h = nix_view.as_ref().map_or(0.0, |(_, h)| *h);

        let height = panel_height(giant_h, strip_h, below_h, show_search, news_h, if show_list { sources_h } else { 0.0 }, nix_h);
        if (f32::from(self.size_cell.get().height) - height).abs() > SIZE_EPSILON_PX {
            self.size_cell.set(size(px(PANEL_W), px(height)));
        }

        let kinds: Vec<SourceKind> = pending_kinds.iter().copied().filter(|k| s.opts.cargo || *k != SourceKind::Cargo).collect();
        let cargo_packages: Vec<CargoTarget> = if s.opts.cargo {
            reports.iter().find(|r| r.kind == SourceKind::Cargo).map(|r| r.packages.iter().map(CargoTarget::from_package).collect()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let footer_el = {
            let hint: AnyElement = if job_footer.is_empty() {
                div()
                    .flex_1()
                    .min_w(px(ZERO_PX))
                    .truncate()
                    .whitespace_nowrap()
                    .font_family(mono.clone())
                    .text_size(px(text::CAPTION))
                    .text_color(palette.on_surface_variant.hsla())
                    .child(t("Right-click the chip to check again"))
                    .into_any_element()
            } else {
                div().flex_1().min_w(px(ZERO_PX)).into_any_element()
            };
            let mut btns: Vec<AnyElement> = job_footer;
            if btns.is_empty() && total > 0 && !nixos {
                btns.push(update_button("upd-run-all".into(), t("Update all"), all_action(&kinds, &cargo_packages, helper, system, true), m, palette, true));
            }
            div()
                .h(px(FOOTER_H))
                .flex_none()
                .row()
                .items_center()
                .justify_between()
                .gap(px(tokens::MD))
                .child(hint)
                .child(div().flex().flex_none().row().items_center().gap(px(tokens::SM)).children(btns))
                .into_any_element()
        };

        let mut blocks: Vec<AnyElement> = vec![head.into_any_element(), giant_el];
        if let Some((strip_el, _)) = strip {
            blocks.push(strip_el);
        }
        for (el, _) in below {
            blocks.push(el);
        }
        if let Some((parts, _)) = nix_view {
            blocks.push(div().flex().flex_col().gap(px(GAP)).children(parts).into_any_element());
        }
        if show_search {
            blocks.push(search_box(&self.field, &query, palette, cx));
        }
        if show_list && let Some(el) = sources_el {
            blocks.push(el);
        }
        if news_n > 0 {
            blocks.push(
                div()
                    .flex()
                    .flex_col()
                    .child(eyebrow_row(t("Arch Linux news").to_string(), None, &mono, palette))
                    .child(div().mt(px(SECTION_GAP_PX)).flex().flex_col().gap(px(SRC_GAP)).children((0..news_n).map(|i| news_row(m, i, palette))))
                    .into_any_element(),
            );
        }
        blocks.push(footer_el);

        let p = &self.p;
        div()
            .relative()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .children(blocks.into_iter().enumerate().map(|(i, b)| reveal(p, i, b)))
            .when_some(status, |el, (ok, msg, _)| el.child(toast(ok, msg, palette)))
            .into_any_element()
    }
}

/// The panel's exact height: padding plus every block and the gaps
/// between them (GPUI heights here are content-box, so each block is
/// accounted). `below_h` already carries its own leading gaps.
fn panel_height(giant_h: f32, strip_h: Option<f32>, below_h: f32, search: bool, news_h: f32, list_h: f32, nix_h: f32) -> f32 {
    let mut h = PAD * 2.0 + HEADER_H + GAP + giant_h + below_h;
    if let Some(s) = strip_h {
        h += GAP + s;
    }
    if search {
        h += GAP + SEARCH_H;
    }
    if news_h > 0.0 {
        h += GAP + news_h;
    }
    if nix_h > 0.0 {
        h += GAP + nix_h;
    }
    if list_h > 0.0 {
        h += GAP + list_h;
    }
    h + GAP + FOOTER_H
}

fn chip(m: &Shared, palette: &MandaraPalette, window: &Window, cx: &App) -> AnyElement {
    let (count, checking) = {
        let mb = m.borrow();
        mb.views.track(window);
        (mb.count, mb.checking)
    };
    let fg = if checking {
        palette.on_surface.with_alpha(CHIP_CHECKING_ICON_ALPHA)
    } else if count > 0 {
        palette.primary
    } else {
        palette.on_surface
    };
    let size = crate::style::bar_icon(CHIP_ICON_PX);
    // While checking, the old count stays, faded (over the bar's own colour,
    // so the badge stays one solid tone on the item's shape).
    let fill = if checking {
        palette
            .primary
            .with_alpha(CHIP_CHECKING_BADGE_ALPHA)
            .over(crate::shell::frame_color(palette))
    } else {
        palette.primary
    };
    crate::bar::badge::counted(
        icon("package", size, fg),
        size,
        count,
        crate::bar::badge::Badge {
            fill,
            ink: palette.on_primary,
            glow: None,
        },
        ID,
        palette,
        cx,
    )
}

/// A blocking job on a thread, answered as a pending JSON text result.
fn pending(job: impl FnOnce() -> Result<String, String> + Send + 'static) -> Output {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.try_send(job());
    });
    Output::Pending(rx)
}

fn check_now(cx: &mut App) -> Output {
    match alive() {
        Some(m) => {
            let (tx, rx) = async_channel::bounded(1);
            start_check(&m, Some(tx), cx);
            Output::Pending(rx)
        }
        None => {
            let opts = settings(cx).opts;
            pending(move || {
                let r = updates::check(opts);
                save_cache(&r);
                Ok(result_json(&r))
            })
        }
    }
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Updates"), tk("Pending package updates from pacman, the AUR, APT, DNF, Zypper, XBPS, apk, Cargo and Flatpak, installed with live progress; NixOS generations"), None).opt_in(), |window, cx, panel_cx| {
        let m = shared(cx);
        // Typing re-renders this plugin's views only.
        let views = m.borrow().views.clone();
        let field = cx.new(|cx| TextField::new(String::new(), t("Filter packages…"), true, Rc::new(move |_, _, cx| views.notify(cx)), cx));
        let bar_m = m.clone();
        let bar = fn_view(None, move |palette, window, cx| chip(&bar_m, palette, window, cx), window, cx);
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(panel_height(GIANT_EST_H, Some(STRIP_EST_H), 0.0, false, 0.0, DISC_BLOCK_H, 0.0)))));
        let secondary_m = m.clone();
        let view = View { p: panel_cx.clone(), m, field, size_cell: size_cell.clone(), watch: CloseWatch::default() };
        let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: size_cell }),
            // Right-click the chip: check now.
            on_secondary_click: Some(Rc::new(move |_, cx| start_check(&secondary_m, None, cx))),
            ..PluginInstance::empty()
        }
    });
    r.command(
        ID,
        CommandSpec::new_output(
            "updates list",
            tk("Pending updates by source (the last check; runs one if there is none)"),
            |_, cx| {
                if let Some(r) = alive().and_then(|m| m.borrow().result.clone()) {
                    return Ok(Output::Value(super::json(&*r)));
                }
                if let Some(r) = load_cache() {
                    return Ok(Output::Value(super::json(r)));
                }
                Ok(check_now(cx))
            },
        ),
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "updates check",
            tk("Check every package source now (read-only)"),
            |_, cx| Ok(check_now(cx)),
        ),
    );
    r.command(
        ID,
        CommandSpec::new("updates sources", tk("Detected package sources, their checkers and update commands"), |_, cx| {
            let s = settings(cx);
            // `recorded`: the sandbox's recorded-output fake runs updates (never in a release).
            // `aur_helper`: the one AUR updates run with (the preferred one when installed).
            Ok(json!({ "sources": updates::detect(s.opts), "terminal": updates::resolve_terminal(&s.terminal), "system": sysupdate::current_system(), "recorded": sysupdate::fake_active(), "run_in_mandara": s.in_mandara, "aur_helper": updates::aur_helper_preferring(s.aur_helper), "aur_helpers": updates::installed_aur_helpers() }))
        }),
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "updates run",
            tk("Update in Mandara (all sources with updates, or one); never opens a terminal"),
            |a, cx| {
                let what = a.get(0).unwrap_or("all");
                if what == "all" {
                    start_run_all(cx)
                } else {
                    start_run_source(what, cx)
                }
            },
        )
        .arg(
            ArgSpec::optional("source", ArgKind::String, tk("one source only")).choices(&[
                "pacman", "aur", "apt", "dnf", "zypper", "xbps", "apk", "flatpak", "cargo",
            ]),
        )
        .example("updates run flatpak"),
    );
    r.command(
        ID,
        CommandSpec::new_output("updates apply", tk("Update the system in Mandara, with progress and Mandara's password dialog (system, AUR, Flatpak; Cargo is a separate job)"), |a, cx| {
            let what = a.get(0).unwrap_or("all").to_string();
            start_apply(&what, cx)
        })
        .arg(ArgSpec::optional("what", ArgKind::String, tk("all (default: system sources), system, aur, flatpak or cargo")).choices(&["all", "system", "aur", "flatpak", "cargo"]))
        .example("updates apply"),
    );
    r.command(
        ID,
        CommandSpec::new("updates job", tk("The running or last system update: phase, progress, recent log lines and summary"), |_, _| {
            let Some(job) = system::active() else { return Ok(json!({ "job": null })) };
            Ok(job.with(|s| {
                json!({
                    "request": s.request,
                    "backend": s.backend,
                    "phase": s.phase(),
                    "step": s.step,
                    "steps": s.steps,
                    "counts": s.tracker.counts(),
                    "progress": s.overall(),
                    "current": s.tracker.current,
                    "cancellable": s.cancellable(),
                    "elapsed_secs": s.started.elapsed().as_secs(),
                    "log": s.log.iter().skip(s.log.len().saturating_sub(JOB_LOG_LINES)).collect::<Vec<_>>(),
                    "finished": s.finished,
                })
            }))
        }),
    );
    r.command(
        ID,
        CommandSpec::new("updates cancel", tk("Stop the running system update (only while it is refreshing, downloading or building)"), |_, _| {
            let job = system::active().ok_or_else(|| t("No system update is running").to_string())?;
            if job.cancel() { Ok(json!({ "cancelling": true })) } else { Err(t("It can't be stopped now: packages are being installed").into()) }
        }),
    );
    r.command(
        ID,
        CommandSpec::new_output("updates nixos generations", tk("NixOS system generations (and home-manager's), newest first"), |_, _| {
            Ok(pending(|| {
                let paths = sysupdate::nix_paths();
                let value = json!({ "setup": nix::setup(&paths), "system": nix::generations(&paths), "home_manager": nix::home_generations(&sysupdate::home_profile_dirs()) });
                Ok(serde_json::to_string_pretty(&value).unwrap_or_default())
            }))
        }),
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "updates nixos diff",
            tk("What changed between two NixOS generations (packages and closure size)"),
            |a, _| {
                let num = |i: usize| {
                    a.get(i)
                        .and_then(|n| n.parse::<u32>().ok())
                        .ok_or_else(|| t("Expected a number").to_string())
                };
                let (from, to) = (num(0)?, num(1)?);
                Ok(pending(move || {
                    let paths = sysupdate::nix_paths();
                    nix::closure_diff(&paths.generation_link(from), &paths.generation_link(to))
                        .map(|d| serde_json::to_string_pretty(&d).unwrap_or_default())
                }))
            },
        )
        .arg(ArgSpec::required(
            "from",
            ArgKind::Integer,
            tk("older generation"),
        ))
        .arg(ArgSpec::required(
            "to",
            ArgKind::Integer,
            tk("newer generation"),
        ))
        .example("updates nixos diff 41 44"),
    );
    r.command(
        ID,
        CommandSpec::new("updates nixos run", tk("A NixOS action through Mandara's password dialog: update|rebuild <switch|boot|test|build>, rollback, switch-to <n>, clean keep <n>, clean older-than <days>"), |a, cx| {
            if sysupdate::current_system() != System::NixOs {
                return Err(t("This isn't NixOS").into());
            }
            let words: Vec<&str> = (0..).map_while(|i| a.get(i)).collect();
            let action = NixAction::parse(&words)?;
            system::start(Request::Nix { action }, cx)?;
            if let Some(m) = alive() {
                notify(&m, cx);
            }
            Ok(json!({ "started": action }))
        })
        .arg(ArgSpec::required("action", ArgKind::String, tk("update, rebuild, rollback, switch-to or clean")))
        .arg(ArgSpec::optional("value", ArgKind::String, tk("mode, generation, keep or older-than")))
        .arg(ArgSpec::optional("count", ArgKind::String, tk("the count for clean")))
        .example("updates nixos run update switch"),
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "updates news",
            tk("Latest Arch Linux news headlines"),
            |_, _| {
                Ok(pending(|| {
                    updates::fetch_news()
                        .map(|items| serde_json::to_string_pretty(&items).unwrap_or_default())
                }))
            },
        ),
    );
}

/// `updates run` with no source: the same choice as the panel's Update all.
/// A last check that shows only Cargo starts the rootless Cargo job.
fn start_run_all(cx: &mut App) -> Result<Output, String> {
    let cached = alive()
        .and_then(|m| m.borrow().result.clone())
        .or_else(|| load_cache().map(std::rc::Rc::new));
    let Some(result) = cached else {
        return start_run_all_uncached(cx);
    };
    let s = settings(cx);
    let kinds: Vec<SourceKind> = result
        .sources
        .iter()
        .filter(|r| !r.packages.is_empty())
        .map(|r| r.kind)
        .filter(|k| s.opts.cargo || *k != SourceKind::Cargo)
        .collect();
    if kinds.is_empty() {
        return Err(t("Everything is up to date").into());
    }
    let cargo_packages: Vec<CargoTarget> = if s.opts.cargo {
        result
            .sources
            .iter()
            .find(|r| r.kind == SourceKind::Cargo)
            .map(|r| r.packages.iter().map(CargoTarget::from_package).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let helper = updates::aur_helper_preferring(s.aur_helper).filter(|_| s.opts.aur);
    let system = sysupdate::current_system();
    match all_action(&kinds, &cargo_packages, helper, Some(system), true) {
        UpdateAction::Job(request @ Request::Cargo { .. }) => {
            system::start(request.clone(), cx)?;
            system::clear_follow_up_cargo();
            if let Some(m) = alive() {
                notify(&m, cx);
            }
            Ok(Output::Value(
                json!({ "started": request, "log": mandara_services::sysupdate::job::log_path() }),
            ))
        }
        UpdateAction::Job(request) => {
            system::start(request.clone(), cx)?;
            system::clear_follow_up_cargo();
            if let Some(m) = alive() {
                notify(&m, cx);
            }
            Ok(Output::Value(
                json!({ "started": request, "log": mandara_services::sysupdate::job::log_path() }),
            ))
        }
        UpdateAction::JobThenCargo { request, packages } => {
            system::start(request.clone(), cx)?;
            queue_cargo_follow_up(packages);
            if let Some(m) = alive() {
                notify(&m, cx);
            }
            Ok(Output::Value(
                json!({ "started": request, "log": mandara_services::sysupdate::job::log_path() }),
            ))
        }
        UpdateAction::Blocked(reason) => Err(reason),
    }
}

/// `updates run <source>`: only that source, and only when this machine has it.
fn start_run_source(what: &str, cx: &mut App) -> Result<Output, String> {
    let kind = SourceKind::from_id(what)
        .ok_or_else(|| tf("Unknown source `{source}`", &[("source", &what)]))?;
    if kind == SourceKind::Cargo {
        return start_apply("cargo", cx);
    }
    let s = settings(cx);
    if !updates::detect(s.opts).iter().any(|d| d.kind == kind) {
        return Err(tf(
            "{source} is not available here",
            &[("source", &kind.label())],
        ));
    }
    let helper = updates::aur_helper_preferring(s.aur_helper).filter(|_| s.opts.aur);
    match source_action(
        kind,
        "",
        Some(sysupdate::current_system()),
        true,
        helper,
    ) {
        UpdateAction::Job(request) => {
            system::start(request.clone(), cx)?;
            system::clear_follow_up_cargo();
            if let Some(m) = alive() {
                notify(&m, cx);
            }
            Ok(Output::Value(
                json!({ "started": request, "log": mandara_services::sysupdate::job::log_path() }),
            ))
        }
        UpdateAction::Blocked(reason) => Err(reason),
        UpdateAction::JobThenCargo { .. } => {
            Err(t("Mandara can't update every pending source here").into())
        }
    }
}

/// No cached check. A managed system still updates every system source;
/// an image or NixOS host still updates Flatpak and Cargo.
fn start_run_all_uncached(cx: &mut App) -> Result<Output, String> {
    let s = settings(cx);
    let flatpak = s.opts.flatpak && updates::find_program("flatpak").is_some();
    let aur = updates::aur_helper_preferring(s.aur_helper).filter(|_| s.opts.aur);
    let system = sysupdate::current_system();
    if apply_request("all", system, flatpak, aur).is_ok() {
        return start_apply_with_cargo("all", cx);
    }
    if flatpak && s.opts.cargo {
        system::reserve()?;
        if let Some(m) = alive() {
            notify(&m, cx);
        }
        let (tx, rx) = async_channel::bounded(1);
        cx.spawn(async move |cx| {
            let packages = match cx
                .background_executor()
                .spawn(async { cargo_follow_up() })
                .await
            {
                Ok(found) => found,
                Err(e) => {
                    system::cancel_reservation();
                    let _ = tx.send_blocking(Err(e));
                    return;
                }
            };
            let reply = cx.update(|cx| {
                system::start_reserved(Request::Flatpak, cx)?;
                queue_cargo_follow_up(packages);
                if let Some(m) = alive() {
                    notify(&m, cx);
                }
                Ok(json!({ "started": Request::Flatpak, "log": mandara_services::sysupdate::job::log_path() }).to_string())
            });
            if reply.is_err() {
                system::clear_follow_up_cargo();
            }
            system::cancel_reservation();
            let _ = tx.send_blocking(reply);
        })
        .detach();
        return Ok(Output::Pending(rx));
    }
    if flatpak {
        return start_apply("flatpak", cx);
    }
    if s.opts.cargo {
        return start_apply("cargo", cx);
    }
    Err(system
        .explanation()
        .unwrap_or_else(|| t("Mandara can't update every pending source here").into()))
}

/// Starts an in-UI update. `updates apply all` is system sources only.
fn start_apply(what: &str, cx: &mut App) -> Result<Output, String> {
    start_apply_inner(what, false, cx)
}

/// `updates run` with no cached check still updates Cargo after the system job.
fn start_apply_with_cargo(what: &str, cx: &mut App) -> Result<Output, String> {
    start_apply_inner(what, true, cx)
}

fn start_apply_inner(what: &str, follow_cargo: bool, cx: &mut App) -> Result<Output, String> {
    if what == "cargo" {
        system::reserve()?;
        if let Some(m) = alive() {
            notify(&m, cx);
        }
        let (tx, rx) = async_channel::bounded(1);
        cx.spawn(async move |cx| {
            let reply = match cx.background_executor().spawn(async { updates::cargo_outdated() }).await {
                Ok(packages) => {
                    let packages: Vec<CargoTarget> = packages.iter().map(CargoTarget::from_package).collect();
                    cx.update(|cx| {
                        let request = Request::Cargo { packages };
                        system::start_reserved(request.clone(), cx)?;
                        if let Some(m) = alive() {
                            notify(&m, cx);
                        }
                        Ok(json!({ "started": request, "log": mandara_services::sysupdate::job::log_path() }).to_string())
                    })
                }
                Err(e) => Err(e),
            };
            let failed = reply.is_err();
            system::cancel_reservation();
            if failed {
                cx.update(|cx| {
                    if let Some(m) = alive() {
                        notify(&m, cx);
                    }
                });
            }
            let _ = tx.send_blocking(reply);
        })
        .detach();
        return Ok(Output::Pending(rx));
    }
    let s = settings(cx);
    let flatpak = s.opts.flatpak && updates::find_program("flatpak").is_some();
    let aur = updates::aur_helper_preferring(s.aur_helper).filter(|_| s.opts.aur);
    let request = apply_request(what, sysupdate::current_system(), flatpak, aur)?;
    if follow_cargo && what == "all" && s.opts.cargo {
        if let Some(packages) = cached_cargo_packages() {
            system::start(request.clone(), cx)?;
            queue_cargo_follow_up(packages);
            if let Some(m) = alive() {
                notify(&m, cx);
            }
            return Ok(Output::Value(
                json!({ "started": request, "log": mandara_services::sysupdate::job::log_path() }),
            ));
        }
        // No check yet: look the crates up before the system job, so an
        // Update all with an empty cache still updates Cargo afterwards.
        system::reserve()?;
        if let Some(m) = alive() {
            notify(&m, cx);
        }
        let (tx, rx) = async_channel::bounded(1);
        cx.spawn(async move |cx| {
            let packages = match cx
                .background_executor()
                .spawn(async { cargo_follow_up() })
                .await
            {
                Ok(found) => found,
                Err(e) => {
                    tracing::warn!("updates: cargo lookup: {e}");
                    system::cancel_reservation();
                    let _ = tx.send_blocking(Err(e));
                    return;
                }
            };
            let reply = cx.update(|cx| {
                system::start_reserved(request.clone(), cx)?;
                queue_cargo_follow_up(packages);
                if let Some(m) = alive() {
                    notify(&m, cx);
                }
                Ok(json!({ "started": request, "log": mandara_services::sysupdate::job::log_path() }).to_string())
            });
            let failed = reply.is_err();
            system::cancel_reservation();
            if failed {
                system::clear_follow_up_cargo();
                cx.update(|cx| {
                    if let Some(m) = alive() {
                        notify(&m, cx);
                    }
                });
            }
            let _ = tx.send_blocking(reply);
        })
        .detach();
        return Ok(Output::Pending(rx));
    }
    system::start(request.clone(), cx)?;
    system::clear_follow_up_cargo();
    if let Some(m) = alive() {
        notify(&m, cx);
    }
    Ok(Output::Value(
        json!({ "started": request, "log": mandara_services::sysupdate::job::log_path() }),
    ))
}

/// Cargo crates from the last check, when that check included Cargo.
fn cached_cargo_packages() -> Option<Vec<CargoTarget>> {
    alive()
        .and_then(|m| m.borrow().result.clone())
        .or_else(|| load_cache().map(Rc::new))
        .and_then(|r| {
            r.sources
                .iter()
                .find(|src| src.kind == SourceKind::Cargo)
                .map(|src| src.packages.iter().map(CargoTarget::from_package).collect())
        })
}

/// Outdated Cargo crates for Update all. No install list means no Cargo
/// work, so a missing `~/.cargo/.crates2.json` does not stop the system
/// or Flatpak job. A list that exists but cannot be checked is still an error.
fn cargo_follow_up() -> Result<Vec<CargoTarget>, String> {
    updates::cargo_outdated_for_all()
        .map(|found| found.iter().map(CargoTarget::from_package).collect())
}

fn queue_cargo_follow_up(packages: Vec<CargoTarget>) {
    if packages.is_empty() {
        system::clear_follow_up_cargo();
    } else {
        system::set_follow_up_cargo(packages);
    }
}

/// What `updates apply <what>` starts on `system` (`aur`: the AUR helper,
/// on Arch). Systems Mandara doesn't update are explained here, before the
/// helper is prepared or a password is asked for.
fn apply_request(
    what: &str,
    system: System,
    flatpak: bool,
    aur: Option<AurHelper>,
) -> Result<Request, String> {
    use mandara_services::sysupdate::plan::BackendId;
    let arch = system == System::Managed(BackendId::Pacman);
    match (what, system) {
        ("flatpak", _) => Ok(Request::Flatpak),
        ("aur", _) => match aur.filter(|_| arch) {
            Some(helper) => Ok(Request::Aur {
                helper,
                flatpak: false,
            }),
            None if arch => Err(t(
                "No AUR helper is installed (paru, yay, pikaur, Aura, trizen or Shelly)",
            )
            .into()),
            None => Err(t("AUR packages are for Arch Linux").into()),
        },
        ("system" | "all", System::NixOs) => Err(t("On NixOS, use `updates nixos update`").into()),
        ("all", System::Managed(_)) if arch && aur.is_some() => Ok(Request::SystemAur {
            flatpak,
            helper: aur.unwrap_or(AurHelper::Paru),
        }),
        (_, System::Managed(_)) => Ok(Request::System {
            flatpak: flatpak && what != "system",
        }),
        (_, other) => Err(other.explanation().unwrap_or_default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_counts_fill_rows_evenly() {
        assert_eq!(tile_counts(0), Vec::<usize>::new());
        assert_eq!(tile_counts(1), vec![1]);
        assert_eq!(tile_counts(3), vec![3]);
        assert_eq!(tile_counts(4), vec![4]);
        assert_eq!(tile_counts(5), vec![3, 2]);
        assert_eq!(tile_counts(6), vec![3, 3]);
        assert_eq!(tile_counts(7), vec![4, 3]);
        assert_eq!(tile_counts(8), vec![4, 4]);
        for n in 1..=20 {
            let rows = tile_counts(n);
            assert_eq!(rows.iter().sum::<usize>(), n);
            assert!(rows.iter().all(|&c| c > 0 && c <= TILE_MAX_COLS));
            assert!(rows.iter().max().unwrap() - rows.iter().min().unwrap() <= 1);
        }
    }

    #[test]
    fn tile_widths_share_the_panel_evenly() {
        assert_eq!(tile_width(1), PANEL_W - PAD * 2.0);
        assert_eq!(tile_width(2), (PANEL_W - PAD * 2.0 - TILE_GAP) / 2.0);
        assert_eq!(tile_width(4), (PANEL_W - PAD * 2.0 - 3.0 * TILE_GAP) / 4.0);
    }

    #[test]
    fn update_all_runs_in_mandara_only_when_the_job_covers_every_source() {
        use SourceKind::*;
        use mandara_services::sysupdate::ImageTool;
        let pacman = Some(System::Managed(
            mandara_services::sysupdate::plan::BackendId::Pacman,
        ));
        let paru = Some(AurHelper::Paru);
        assert_eq!(
            all_action(&[Pacman, Flatpak], &[], paru, pacman, true),
            UpdateAction::Job(Request::System { flatpak: true })
        );
        // pacman as root, then the AUR helper as you, then Flatpak: one job.
        assert_eq!(
            all_action(&[Pacman, Aur, Flatpak], &[], paru, pacman, true),
            UpdateAction::Job(Request::SystemAur {
                flatpak: true,
                helper: AurHelper::Paru
            })
        );
        assert_eq!(
            all_action(&[Pacman, Aur], &[], Some(AurHelper::Shelly), pacman, true),
            UpdateAction::Job(Request::SystemAur {
                flatpak: false,
                helper: AurHelper::Shelly
            })
        );
        // Only the AUR pending: no root step, one password.
        assert_eq!(
            all_action(&[Aur], &[], paru, pacman, true),
            UpdateAction::Job(Request::Aur {
                helper: AurHelper::Paru,
                flatpak: false
            })
        );
        assert_eq!(
            all_action(&[Aur, Flatpak], &[], Some(AurHelper::Yay), pacman, true),
            UpdateAction::Job(Request::Aur {
                helper: AurHelper::Yay,
                flatpak: true
            })
        );
        // Without an installed helper, nothing can update the AUR in Mandara.
        let both = [Pacman, Aur];
        assert!(matches!(all_action(&both, &[], None, pacman, true), UpdateAction::Blocked(_)));
        // An image-based system's own update isn't a Flatpak-only job.
        let ostree = Some(System::ImageBased(ImageTool::RpmOstree));
        let pending = [Dnf, Flatpak];
        assert!(matches!(all_action(&pending, &[], None, ostree, true), UpdateAction::Blocked(_)));
        assert_eq!(all_action(&[Flatpak], &[], None, ostree, true), UpdateAction::Job(Request::Flatpak));
        // The Terminal setting still forces the terminal, AUR included.
        assert!(matches!(all_action(&[Pacman], &[], None, pacman, false), UpdateAction::Job(_)), "Update all stays in the panel");
        assert_eq!(all_action(&both, &[], paru, pacman, false), UpdateAction::Job(Request::SystemAur { flatpak: false, helper: AurHelper::Paru }));
    }

    #[test]
    fn the_aur_button_updates_only_the_aur() {
        let pacman = Some(System::Managed(mandara_services::sysupdate::plan::BackendId::Pacman));
        assert_eq!(source_action(SourceKind::Aur, "paru -Sua", pacman, true, Some(AurHelper::Paru)), UpdateAction::Job(Request::Aur { helper: AurHelper::Paru, flatpak: false }));
        assert_eq!(source_action(SourceKind::Pacman, "paru", pacman, true, Some(AurHelper::Paru)), UpdateAction::Job(Request::System { flatpak: false }), "pacman's button runs no AUR step");
        assert_eq!(source_action(SourceKind::Aur, "paru -Sua", pacman, false, Some(AurHelper::Shelly)), UpdateAction::Job(Request::Aur { helper: AurHelper::Shelly, flatpak: false }), "the AUR button stays in Mandara");
        assert_eq!(source_action(SourceKind::Aur, "paru -Sua", pacman, true, None), UpdateAction::Blocked(String::new()));
        assert!(job_covers(SourceKind::Aur, pacman, Some(AurHelper::Yay)));
        assert!(!job_covers(SourceKind::Aur, pacman, None));
        assert!(
            !job_covers(
                SourceKind::Aur,
                Some(System::Managed(
                    mandara_services::sysupdate::plan::BackendId::Apt
                )),
                Some(AurHelper::Paru)
            ),
            "the AUR only on Arch"
        );
    }

    #[test]
    fn only_the_systems_own_package_manager_runs_in_mandara() {
        use mandara_services::sysupdate::plan::BackendId;
        let debian = Some(System::Managed(BackendId::Apt));
        assert_eq!(source_action(SourceKind::Apt, "sudo apt upgrade", debian, true, None), UpdateAction::Job(Request::System { flatpak: false }));
        assert_eq!(matches!(source_action(SourceKind::Dnf, "sudo dnf upgrade", debian, true, None), UpdateAction::Blocked(_)), "dnf on Debian isn't the system's manager");
        assert_eq!(source_action(SourceKind::Flatpak, "flatpak update", debian, true, None), UpdateAction::Job(Request::Flatpak));
        let pending = [SourceKind::Apt, SourceKind::Dnf];
        assert!(matches!(all_action(&pending, &[], None, debian, true), UpdateAction::Blocked(_)));
        let suse = Some(System::Managed(BackendId::ZypperDup));
        assert_eq!(
            source_action(SourceKind::Zypper, "sudo zypper dup", suse, true, None),
            UpdateAction::Job(Request::System { flatpak: false })
        );
    }

    #[test]
    fn apply_asks_for_no_password_on_systems_mandara_doesnt_update() {
        use mandara_services::sysupdate::ImageTool;
        let pacman = System::Managed(mandara_services::sysupdate::plan::BackendId::Pacman);
        assert_eq!(
            apply_request("system", pacman, true, None),
            Ok(Request::System { flatpak: false })
        );
        assert_eq!(
            apply_request("all", pacman, true, None),
            Ok(Request::System { flatpak: true })
        );
        assert_eq!(
            apply_request("all", pacman, false, None),
            Ok(Request::System { flatpak: false })
        );
        assert_eq!(
            apply_request("all", pacman, true, Some(AurHelper::Yay)),
            Ok(Request::SystemAur {
                flatpak: true,
                helper: AurHelper::Yay
            })
        );
        assert_eq!(
            apply_request("system", pacman, true, Some(AurHelper::Yay)),
            Ok(Request::System { flatpak: false }),
            "system means the repositories only"
        );
        assert_eq!(
            apply_request("aur", pacman, true, Some(AurHelper::Paru)),
            Ok(Request::Aur {
                helper: AurHelper::Paru,
                flatpak: false
            })
        );
        assert!(
            apply_request("aur", pacman, true, None).is_err(),
            "no helper installed"
        );
        for other in [
            System::ImageBased(ImageTool::RpmOstree),
            System::Unsupported,
        ] {
            for what in ["system", "all"] {
                assert_eq!(
                    apply_request(what, other, true, None),
                    Err(other.explanation().unwrap()),
                    "{what} on {other:?}"
                );
            }
            assert_eq!(
                apply_request("flatpak", other, true, None),
                Ok(Request::Flatpak),
                "Flatpak needs no root"
            );
            assert!(
                apply_request("aur", other, true, Some(AurHelper::Paru)).is_err(),
                "the AUR is Arch's"
            );
        }
        assert!(apply_request("system", System::NixOs, true, None).is_err());
    }

    fn report(kind: SourceKind, names: &[&str]) -> SourceReport {
        SourceReport {
            kind,
            packages: names
                .iter()
                .map(|n| Package {
                    name: (*n).into(),
                    old: "1.0".into(),
                    new: "1.1".into(),
                    repo: Some("extra".into()),
                    cargo: None,
                })
                .collect(),
            error: None,
            hint: None,
            command: String::new(),
        }
    }

    #[test]
    fn filters_by_name_and_repo() {
        let r = report(SourceKind::Pacman, &["linux", "Linux-firmware", "mesa"]);
        assert_eq!(matching(&r, "LINUX").len(), 2);
        assert_eq!(matching(&r, "").len(), 3);
        assert_eq!(matching(&r, "extra").len(), 3);
        assert!(matching(&r, "zzz").is_empty());
    }

    #[test]
    fn first_group_with_packages_opens() {
        let result = CheckResult {
            sources: vec![
                report(SourceKind::Pacman, &[]),
                report(SourceKind::Flatpak, &["org.gnome.Platform"]),
            ],
            checked_at: 0,
        };
        assert_eq!(first_open(Some(&result)), Some(SourceKind::Flatpak));
        assert_eq!(first_open(None), None);
    }

    #[test]
    fn checked_label_buckets() {
        let now = now_secs();
        assert_eq!(checked_label(now), t("Checked just now"));
        assert!(checked_label(now - 5 * 60).contains('5'));
        assert!(checked_label(now - 2 * SECS_PER_HOUR).contains('2'));
    }

    #[test]
    fn panel_height_is_the_sum_of_its_blocks() {
        let bare = panel_height(50.0, None, 0.0, false, 0.0, 0.0, 0.0);
        assert_eq!(bare, PAD * 2.0 + HEADER_H + GAP + 50.0 + GAP + FOOTER_H);
        assert_eq!(panel_height(50.0, Some(90.0), 0.0, false, 0.0, 0.0, 0.0), bare + GAP + 90.0);
        assert_eq!(panel_height(50.0, None, 30.0, false, 0.0, 0.0, 0.0), bare + 30.0);
        assert_eq!(panel_height(50.0, None, 0.0, true, 0.0, 0.0, 0.0), bare + GAP + SEARCH_H);
        assert_eq!(panel_height(50.0, None, 0.0, false, 120.0, 0.0, 0.0), bare + GAP + 120.0);
        assert_eq!(panel_height(50.0, None, 0.0, false, 0.0, 200.0, 0.0), bare + GAP + 200.0);
        assert_eq!(panel_height(50.0, None, 0.0, false, 0.0, 0.0, 300.0), bare + GAP + 300.0);
    }

    #[test]
    fn cache_round_trips() {
        let r = CheckResult {
            sources: vec![report(SourceKind::Aur, &["paru"])],
            checked_at: 42,
        };
        let bytes = serde_json::to_vec(&r).unwrap();
        let back: CheckResult = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(back, r);
        assert_eq!(back.total(), 1);
    }
}
