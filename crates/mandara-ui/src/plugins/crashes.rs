//! Crash reports: apps that crashed in the last 7 days, from
//! systemd-coredump. The bar chip is a bug glyph with an urgent-coral count
//! of crashes you haven't seen, hidden when nothing is new. The panel puts
//! the newest crash first as a report card (app, when, the signal in plain
//! words, PID, core file and the Copy report / Debug in terminal actions)
//! and groups the older ones as calm rows; each row carries its Copy report
//! action and opens to reveal Debug in terminal and the executable's path.
//! "Mark all as seen" clears the badge. A desktop notification announces
//! each new crash.
//!
//! Data comes from `coredumpctl --json=short list --since=-7d`
//! ([`mandara_services::crashes`]) on a background thread, every 60 s while
//! the chip is on screen and when the panel opens; nothing runs off screen.
//! The "seen up to" mark lives in `~/.local/state/mandara/crashes.json`.
//! Settings (`[plugins.settings.crashes]`): `notify`. Commands:
//! `crashes list`, `crashes info <pid>`, `crashes seen`.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder as _, px, size,
};
use mandara_core::{ToGpui, oklab_gradient};
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::crashes::{self as svc, Crash, Listing};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::extras::{Flash, toast};
use super::model_view as fn_view;
use super::panel_fx::{ANGLE_DOWN_DEG, PanelShape, ViewSet, alpha, empty_state, pill_button, readable, rim};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{reveal, text, tokens};

pub const ID: &str = "crashes";

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, grouped rows
// without dividers, one strong tone (the header's glyph seat), and the
// newest crash as the panel's hero.

const PANEL_W: f32 = 500.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;

/// Header: its height, the glyph seat, and the gap to the titles.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::MD;

/// A glyph seat nested in a card: its radius as a share of its side, the
/// glyph as a share of its side (an app icon reads larger than the bug),
/// and the tonal fill behind it (`(dark, light)` alphas of the seat's tint).
const SEAT_RADIUS_SHARE: f32 = 0.32;
const SEAT_GLYPH_SHARE: f32 = 0.5;
const SEAT_APP_GLYPH_SHARE: f32 = 0.58;
const SEAT_BUG_GLYPH_SHARE: f32 = 0.47;
const SEAT_TINT: (f32, f32) = (0.18, 0.14);

/// Cards: the outer padding and the gap between what a card stacks.
const CARD_PAD: f32 = tokens::LG;
const CARD_GAP: f32 = tokens::SM;
/// Rows nest inside a card: their radius is the card's less this inset.
const ROW_RADIUS_INSET: f32 = 2.0;
const ROW_MIN_RADIUS: f32 = 10.0;

/// The hero report card: its top row, the reason's two lines, the meta line,
/// the actions and the week's most-often line.
const HERO_TOP_H: f32 = 40.0;
const HERO_SEAT: f32 = 40.0;
const REASON_H: f32 = 34.0;
const REASON_LEADING: f32 = 1.35;
const META_H: f32 = 18.0;
const SUMMARY_H: f32 = 18.0;
/// Pill actions: height, horizontal padding, the gap between them and their
/// glyph.
const ACTION_H: f32 = 32.0;
const ACTION_PAD_X: f32 = 13.0;
const ACTION_GAP: f32 = 6.0;
const ACTION_GLYPH: f32 = 14.0;
/// The executable path under an opened crash.
const DETAIL_H: f32 = 18.0;
const HERO_H: f32 = CARD_PAD * 2.0 + HERO_TOP_H + CARD_GAP + REASON_H + CARD_GAP + META_H + CARD_GAP + ACTION_H + CARD_GAP + SUMMARY_H;
/// The extra height of the hero's path line when its details are open.
const HERO_DETAIL_H: f32 = CARD_GAP + DETAIL_H;

/// The relative-time pill: height, side padding, gap and glyph.
const CHIP_H: f32 = 24.0;
const CHIP_PAD_X: f32 = 9.0;
const CHIP_GAP: f32 = 5.0;
const CHIP_ICON: f32 = 12.0;

/// Grouped rows: the row, the gap between rows, the card's padding around
/// them, and the row's own side padding / inner gaps / seat / glyph.
const ROW_H: f32 = 52.0;
const ROW_GAP: f32 = 2.0;
const GROUP_PAD: f32 = tokens::SM;
const ROW_PAD_X: f32 = tokens::SM;
const ROW_INNER_GAP: f32 = tokens::SM + 2.0;
const ROW_SEAT: f32 = 34.0;
const ROW_GLYPH: f32 = 16.0;
const LINE_GAP: f32 = 2.0;
const INLINE_GAP: f32 = 6.0;
/// Hover wash on a row, `(dark, light)`.
const ROW_HOVER: (f32, f32) = (0.06, 0.05);
/// Secondary ink (a path, a saved value) kept a little quieter than the role.
const MUTED_ALPHA: f32 = 0.85;

/// An opened row's actions: its height, the gap inside, and the path's size.
const ROW_ACTIONS_H: f32 = 60.0;
const ROW_ACTIONS_GAP: f32 = tokens::SM;
const PATH_TEXT: f32 = text::CAPTION;

/// The signal chip beside an app's name: height, padding, text and fill
/// (`(dark, light)` alpha of the signal's tint).
const BADGE_H: f32 = 20.0;
const BADGE_PAD_X: f32 = 8.0;
const BADGE_TEXT: f32 = text::LABEL;
const BADGE_FILL: (f32, f32) = (0.16, 0.12);

/// The "new" dot on a crash's seat: its side and its inset from the corners.
const NEW_DOT: f32 = 10.0;
const NEW_DOT_OFFSET: f32 = -2.0;

/// Rows visible before the list scrolls, and the fade at its edge.
const VISIBLE_ROWS: f32 = 4.5;
const LIST_MAX_H: f32 = VISIBLE_ROWS * (ROW_H + ROW_GAP);
const LIST_FADE: f32 = 22.0;
const EMPTY_H: f32 = 180.0;
/// Sizes below half a pixel are the same layout.
const SIZE_EPSILON: f32 = 0.5;

/// Bar chip: its glyph and the glow round its count (`crate::bar::badge`).
const CHIP_ICON_PX: f32 = 15.0;
const CHIP_GLOW: (f32, f32) = (0.45, 6.0);
/// `ink_on`: fills lighter than this get dark ink.
const INK_SWITCH_L: f32 = 0.64;
const DARK_INK: (f32, f32) = (0.2, 0.02);
const LIGHT_INK_L: f32 = 0.99;

// ── Timing ───────────────────────────────────────────────────────────────

/// Poll cadence while the chip is on screen.
const POLL_EVERY: Duration = Duration::from_secs(60);
/// An opened panel refreshes data older than this.
const PANEL_FRESH: Duration = Duration::from_secs(10);
/// The poller stops once no view rendered for this long past a cycle.
const IDLE_GRACE: Duration = Duration::from_secs(5);
/// Exe names whose app-icon lookup is remembered (bounded).
const ICON_CACHE_CAP: usize = 256;

fn notify_enabled(cx: &App) -> bool {
    crate::state::config(cx).read(cx).snapshot().plugins.setting(ID, "notify", true)
}

// ── Model ────────────────────────────────────────────────────────────────

/// What the last read found.
#[derive(Clone, Debug, PartialEq)]
enum Source {
    Loading,
    Ready,
    /// coredumpctl isn't installed.
    Missing,
    Failed(String),
}

/// A crash's labels, formatted once per poll.
struct Row {
    name: SharedString,
    signal: SharedString,
    /// The whole supporting line: `Aborted · PID 1 · 2m · core stored`.
    detail: SharedString,
    /// `PID 1 · core stored`, for the layouts that show the time apart.
    meta: SharedString,
    /// `now`, `2m`, `3h`, `04 Dec`.
    when: SharedString,
    exe: SharedString,
}

struct Model {
    crashes: Vec<Crash>,
    rows: Vec<Row>,
    source: Source,
    /// systemd-coredump receives the kernel's crashes.
    collecting: bool,
    /// Crashes at or before this time (µs) are seen (`None` until read).
    seen_up_to: Option<u64>,
    /// The newest crash already known (no notification for it again).
    announced: Option<u64>,
    /// Exe name → it has an app icon (looked up off the UI thread).
    icons: HashMap<String, bool>,
    polled_at: Option<Instant>,
    polling: bool,
    /// The row whose actions are revealed: `(time, pid)`.
    selected: Option<(u64, u32)>,
    copying: HashSet<u32>,
    flash: Flash,
    opened: bool,
    seen: Option<Instant>,
    poller: Option<Task<()>>,
    close_watch: Rc<Cell<bool>>,
    views: ViewSet,
}

impl Model {
    fn new() -> Self {
        Self {
            crashes: Vec::new(),
            rows: Vec::new(),
            source: Source::Loading,
            collecting: true,
            seen_up_to: None,
            announced: None,
            icons: HashMap::new(),
            polled_at: None,
            polling: false,
            selected: None,
            copying: HashSet::new(),
            flash: Flash::default(),
            opened: false,
            seen: None,
            poller: None,
            close_watch: Rc::default(),
            views: ViewSet::default(),
        }
    }

    fn unseen(&self) -> usize {
        self.seen_up_to.map_or(0, |s| svc::unseen(&self.crashes, s))
    }

    fn is_new(&self, c: &Crash) -> bool {
        self.seen_up_to.is_some_and(|s| c.time > s)
    }

    /// Folds a read in; returns the crashes that appeared since the last
    /// one (none on the first read, which only sets the baseline).
    fn absorb(&mut self, listing: Listing, collecting: bool, seen: Option<u64>) -> Vec<Crash> {
        if self.seen_up_to.is_none() {
            self.seen_up_to = seen;
        }
        self.collecting = collecting;
        self.polled_at = Some(Instant::now());
        self.polling = false;
        let crashes = match listing {
            Listing::Crashes { crashes } => {
                self.source = Source::Ready;
                crashes
            }
            Listing::Missing => {
                self.source = Source::Missing;
                self.crashes = Vec::new();
                self.rows = Vec::new();
                self.selected = None;
                return Vec::new();
            }
            Listing::Failed { error } => {
                self.source = Source::Failed(error);
                return Vec::new();
            }
        };
        let newest = crashes.iter().map(|c| c.time).max();
        let fresh: Vec<Crash> = match self.announced {
            Some(a) => crashes.iter().filter(|c| c.time > a && self.seen_up_to.is_none_or(|s| c.time > s)).cloned().collect(),
            None => Vec::new(),
        };
        self.announced = self.announced.max(newest).or(Some(0));
        self.rows = crashes.iter().map(row_labels).collect();
        if self.selected.is_some_and(|(t, p)| !crashes.iter().any(|c| c.time == t && c.pid == p)) {
            self.selected = None;
        }
        self.crashes = crashes;
        fresh
    }

    /// Marks everything up to now as seen; returns the mark to save.
    fn mark_seen(&mut self) -> u64 {
        let up_to = self.crashes.iter().map(|c| c.time).max().unwrap_or(0).max(now_micros());
        self.seen_up_to = Some(up_to);
        up_to
    }

    /// The index of the crash whose details are open.
    fn selected_index(&self) -> Option<usize> {
        self.selected.and_then(|key| self.crashes.iter().position(|c| (c.time, c.pid) == key))
    }
}

fn now_micros() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_micros() as u64).unwrap_or(0)
}

/// A plain-words name for the common crash signals.
fn signal_meaning(sig: i32) -> Option<&'static str> {
    Some(match sig {
        11 => t("Segmentation fault"),
        6 => t("Aborted"),
        7 => t("Bus error"),
        8 => t("Arithmetic error"),
        4 => t("Illegal instruction"),
        5 => t("Trace trap"),
        31 => t("Bad system call"),
        3 => t("Quit"),
        _ => return None,
    })
}

fn row_labels(c: &Crash) -> Row {
    let core = if c.has_core() { t("core stored") } else { t("no core") };
    let pid = tf("PID {pid}", &[("pid", &c.pid)]);
    let when = super::notifications::ago(c.unix());
    let mut parts: Vec<String> = Vec::new();
    if let Some(m) = signal_meaning(c.sig) {
        parts.push(m.into());
    }
    parts.push(pid.clone());
    parts.push(when.clone());
    parts.push(core.into());
    Row {
        name: c.name().to_string().into(),
        signal: c.signal().into(),
        detail: parts.join(" · ").into(),
        meta: format!("{pid} · {core}").into(),
        when: when.into(),
        exe: c.exe.clone().into(),
    }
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

/// Runs blocking work on its own thread (coredumpctl reads the journal,
/// which can take a moment).
fn off_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> async_channel::Receiver<T> {
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("mandara-crashes".into()).spawn(move || {
        let _ = tx.send_blocking(f());
    });
    rx
}

/// Announces new crashes (one notification, or a summary for several).
fn announce(fresh: &[Crash], cx: &mut App) {
    let (summary, body) = match fresh {
        [] => return,
        [c] => (tf("{app} crashed", &[("app", &c.name())]), format!("{} · {}", c.signal(), tf("PID {pid}", &[("pid", &c.pid)]))),
        many => {
            let mut names: Vec<&str> = many.iter().map(Crash::name).collect();
            names.dedup();
            (tf("{count} apps crashed", &[("count", &many.len())]), names.join(", "))
        }
    };
    super::notifications::send(cx, mandara_services::NotificationCommand::Post { app: t("Crash reports").into(), icon: "bug".into(), summary, body });
}

/// Reads the crash list off the UI thread when due (or `force`d).
fn poll(m: &Shared, force: bool, cx: &mut App) {
    let (need_seen, known) = {
        let mut mb = m.borrow_mut();
        let due = mb.polled_at.is_none_or(|t| t.elapsed() + IDLE_GRACE >= POLL_EVERY);
        if mb.polling || !(force || due) {
            return;
        }
        mb.polling = true;
        if mb.icons.len() > ICON_CACHE_CAP {
            mb.icons.clear();
        }
        (mb.seen_up_to.is_none(), mb.icons.keys().cloned().collect::<HashSet<String>>())
    };
    let notify = notify_enabled(cx);
    let m = m.clone();
    cx.spawn(async move |cx| {
        let rx = off_thread(move || {
            let listing = svc::list();
            let seen = need_seen.then(svc::load_seen);
            let icons: Vec<(String, bool)> = match &listing {
                Listing::Crashes { crashes } => {
                    let names: HashSet<&str> = crashes.iter().map(Crash::name).filter(|n| !known.contains(*n)).collect();
                    names.into_iter().map(|n| (n.to_string(), crate::apps::icon_for_app_id(n, false).is_some())).collect()
                }
                _ => Vec::new(),
            };
            (listing, svc::collecting(), seen, icons)
        });
        let Ok((listing, collecting, seen, icons)) = rx.recv().await else {
            m.borrow_mut().polling = false;
            return;
        };
        cx.update(|cx| {
            let (fresh, views) = {
                let mut mb = m.borrow_mut();
                mb.icons.extend(icons);
                (mb.absorb(listing, collecting, seen), mb.views.clone())
            };
            if notify {
                announce(&fresh, cx);
            }
            views.notify(cx);
        });
    })
    .detach();
}

/// Marks a view as on screen and keeps the 60 s poll running while any is.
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
            drop(m);
            cx.background_executor().timer(POLL_EVERY).await;
            slept = POLL_EVERY;
        }
        if let Some(m) = weak.upgrade() {
            m.borrow_mut().poller = None;
        }
    }));
}

/// Marks every crash as seen and saves the mark off the UI thread.
fn mark_all_seen(m: &Shared, cx: &mut App) -> u64 {
    let (up_to, views) = {
        let mut mb = m.borrow_mut();
        (mb.mark_seen(), mb.views.clone())
    };
    let _ = off_thread(move || {
        if let Err(e) = svc::save_seen(up_to) {
            tracing::warn!("crashes: saving the seen mark: {e}");
        }
    });
    views.notify(cx);
    up_to
}

// ── Actions ──────────────────────────────────────────────────────────────

fn copy_report(m: &Shared, pid: u32, cx: &mut App) {
    if !m.borrow_mut().copying.insert(pid) {
        return;
    }
    m.borrow().views.notify(cx);
    let m = m.clone();
    cx.spawn(async move |cx| {
        let rx = off_thread(move || svc::info(pid).and_then(|report| mandara_services::clipboard::serve(report.into_bytes(), None)));
        let result = rx.recv().await.unwrap_or_else(|_| Err(t("The service did not reply").into()));
        let views = {
            let mut mb = m.borrow_mut();
            mb.copying.remove(&pid);
            match result {
                Ok(()) => mb.flash.show(true, tf("Copied the report of PID {pid}", &[("pid", &pid)])),
                Err(e) => mb.flash.show(false, e),
            }
            mb.views.clone()
        };
        views.notify_async(cx);
    })
    .detach();
}

fn debug_in_terminal(m: &Shared, pid: u32, cx: &mut App) {
    let term = crate::state::config(cx).read(cx).get().apps.terminal_command().unwrap_or_default();
    let result = match mandara_services::updates::resolve_terminal(&term) {
        None => Err(t("No terminal found — choose one in Studio → Applications").to_string()),
        Some(_) => mandara_services::updates::open_terminal(&term, &svc::debug_command(pid)),
    };
    if let Err(e) = result {
        m.borrow().flash.show(false, e);
        m.borrow().views.notify(cx);
    }
}

// ── Pieces ───────────────────────────────────────────────────────────────

fn ink_on(bg: Color) -> Color {
    if bg.lightness() > INK_SWITCH_L { Color::oklch(DARK_INK.0, DARK_INK.1, bg.hue()) } else { Color::oklch(LIGHT_INK_L, 0.0, 0.0) }
}

fn signal_color(sig: i32, palette: &MandaraPalette) -> Color {
    readable(if matches!(sig, 11 | 6 | 7 | 4 | 8) { palette.urgent_coral } else { palette.warning_amber }, palette)
}

fn crash_id(prefix: &'static str, c: &Crash) -> ElementId {
    ElementId::NamedInteger(SharedString::new_static(prefix), c.time ^ (u64::from(c.pid) << 1))
}

/// A tonal card: the shared surface designs over a flat palette fill, with
/// the specular rim. `radius` is already final (panel- or row-concentric).
fn tonal_card(fill: Color, radius: f32, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(radius, Fill(fill, None), rim(palette), palette)
}

/// A glyph on its rounded tonal seat.
fn seat(glyph: AnyElement, side: f32, fill: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(side * SEAT_RADIUS_SHARE)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(glyph)
}

/// A crash's leading seat: its app icon (or the bug), tinted by severity, with
/// the "new" dot when it is unseen. `under` is the surface it sits on, so the
/// dot's ring reads as a cutout.
fn crash_seat(c: &Crash, has_icon: bool, side: f32, tint: Color, new: bool, under: Color, palette: &MandaraPalette) -> Div {
    let dot = readable(palette.urgent_coral, palette);
    let inner: AnyElement = if has_icon {
        super::workspaces::app_icon(c.name(), side * SEAT_APP_GLYPH_SHARE, tint, false, palette)
    } else {
        icon("bug", side * SEAT_BUG_GLYPH_SHARE, tint).into_any_element()
    };
    seat(inner, side, tint.with_alpha(alpha(SEAT_TINT, palette)))
        .relative()
        .when(new, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_end(px(NEW_DOT_OFFSET))
                    .top(px(NEW_DOT_OFFSET))
                    .size(px(NEW_DOT))
                    .rounded_full()
                    .border_2()
                    .border_color(under.hsla())
                    .bg(dot.hsla()),
            )
        })
}

/// The relative time as a tonal pill with a clock, in tabular numerals.
fn time_chip(when: &SharedString, palette: &MandaraPalette) -> Div {
    div()
        .h(px(CHIP_H))
        .px(px(CHIP_PAD_X))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(CHIP_GAP))
        .bg(palette.surface_container_high.hsla())
        .font_features(tabular_nums())
        .text_size(px(text::LABEL))
        .text_color(palette.on_surface_variant.hsla())
        .child(icon("clock", CHIP_ICON, palette.on_surface_variant))
        .child(ltr_isolate(when))
}

/// The signal's name in a tinted chip (the reason line below spells out what
/// it means, so the meaning never rests on colour alone).
fn signal_badge(signal: &SharedString, tint: Color, palette: &MandaraPalette) -> Div {
    div()
        .h(px(BADGE_H))
        .px(px(BADGE_PAD_X))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .bg(tint.with_alpha(alpha(BADGE_FILL, palette)).hsla())
        .text_size(px(BADGE_TEXT))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(tint.hsla())
        .child(signal.clone())
}

/// How a pill action reads: the one filled primary action, a tonal
/// secondary one, or a quiet one that is working.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pill {
    Filled,
    Tonal,
    Quiet,
}

fn action_pill(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: SharedString,
    kind: Pill,
    palette: &MandaraPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, ink) = match kind {
        Pill::Filled => (palette.primary, palette.on_primary),
        Pill::Tonal => (palette.surface_container_high, palette.on_surface),
        Pill::Quiet => (palette.surface_container_high, palette.on_surface_variant),
    };
    let hover = bg.mix(ink, crate::kit::alpha::HOVER_FILLED);
    div()
        .id(id)
        .h(px(ACTION_H))
        .px(px(ACTION_PAD_X))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .gap(px(ACTION_GAP))
        .cursor_pointer()
        .bg(bg.hsla())
        .hover(move |s| s.bg(hover.hsla()))
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.hsla())
        .child(icon(glyph, ACTION_GLYPH, ink))
        .child(label)
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Copy report, or the same pill busy while the report is being read.
/// `stop` keeps the click from also toggling the row it sits in.
fn copy_pill(c: &Crash, m: &Shared, kind: Pill, stop: bool, palette: &MandaraPalette) -> AnyElement {
    let pid = c.pid;
    if m.borrow().copying.contains(&pid) {
        return action_pill(crash_id("crash-copying", c), "timer", t("Copying…").into(), Pill::Quiet, palette, move |_, cx| {
            if stop {
                cx.stop_propagation();
            }
        })
        .into_any_element();
    }
    let m = m.clone();
    action_pill(crash_id("crash-copy", c), "copy", t("Copy report").into(), kind, palette, move |_, cx| {
        if stop {
            cx.stop_propagation();
        }
        copy_report(&m, pid, cx)
    })
    .into_any_element()
}

/// Debug in a terminal, or the reason it can't be offered.
fn debug_pill(c: &Crash, m: &Shared, kind: Pill, palette: &MandaraPalette) -> AnyElement {
    if !c.has_core() {
        return div().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(t("No core file to debug")).into_any_element();
    }
    let pid = c.pid;
    let m = m.clone();
    action_pill(crash_id("crash-debug", c), "terminal", t("Debug in terminal").into(), kind, palette, move |_, cx| debug_in_terminal(&m, pid, cx)).into_any_element()
}

/// The reason the crash happened: the signal's meaning, else its name, in
/// the severity's ink, wrapped to two lines.
fn reason_line(c: &Crash, palette: &MandaraPalette) -> Div {
    let tint = signal_color(c.sig, palette);
    let reason: SharedString = match signal_meaning(c.sig) {
        Some(meaning) => meaning.into(),
        None => c.signal().into(),
    };
    div()
        .h(px(REASON_H))
        .flex_none()
        .whitespace_normal()
        .line_height(gpui::relative(REASON_LEADING))
        .line_clamp(2)
        .text_size(px(text::BODY_S))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tint.hsla())
        .child(reason)
}

/// PID and core-file state in tabular numerals.
fn meta_line(row: &Row, palette: &MandaraPalette) -> Div {
    div()
        .h(px(META_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(INLINE_GAP))
        .font_features(tabular_nums())
        .text_size(px(text::LABEL))
        .text_color(palette.on_surface_variant.with_alpha(MUTED_ALPHA).hsla())
        .child(div().truncate().child(row.meta.clone()))
}

/// The week's summary, kept as a quiet line in the hero: which app crashed
/// most often.
fn most_often_line(crashes: &[Crash], palette: &MandaraPalette) -> Div {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for c in crashes {
        *counts.entry(c.name()).or_default() += 1;
    }
    let top = counts.into_iter().max_by(|x, y| x.1.cmp(&y.1).then(y.0.cmp(x.0)));
    let most = top.map(|(name, n)| tf("Most often: {app} ×{count}", &[("app", &name), ("count", &n)])).unwrap_or_default();
    div()
        .h(px(SUMMARY_H))
        .flex_none()
        .row()
        .items_center()
        .text_size(px(text::LABEL))
        .text_color(palette.on_surface_variant.hsla())
        .child(div().truncate().child(most))
}

/// Opens / closes a crash's details, keeping the scroll position of the list.
fn toggle_selected(m: &Shared, key: (u64, u32), cx: &mut App) {
    let views = {
        let mut mb = m.borrow_mut();
        mb.selected = if mb.selected == Some(key) { None } else { Some(key) };
        mb.views.clone()
    };
    views.notify(cx);
}

/// The hero: the newest crash as a report card, with its actions always in
/// reach and its executable path when the details are open.
fn hero_card(i: usize, m: &Shared, palette: &MandaraPalette, radius: f32, cx: &App) -> AnyElement {
    let mb = m.borrow();
    let (c, row) = (&mb.crashes[i], &mb.rows[i]);
    let selected = mb.selected == Some((c.time, c.pid));
    let new = mb.is_new(c);
    let has_icon = mb.icons.get(c.name()).copied().unwrap_or(false);
    let tint = signal_color(c.sig, palette);
    let muted = palette.on_surface_variant;
    let key = (c.time, c.pid);
    let m2 = m.clone();
    let height = HERO_H + if selected { HERO_DETAIL_H } else { 0.0 };
    tonal_card(palette.surface_container_low, radius, palette)
        .h(px(height))
        .flex_none()
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .child(
            div()
                .id(crash_id("crash-row", c))
                .h(px(HERO_TOP_H))
                .flex_none()
                .row()
                .items_center()
                .gap(px(ROW_INNER_GAP))
                .cursor_pointer()
                .child(crash_seat(c, has_icon, HERO_SEAT, tint, new, palette.surface_container_low, palette))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .row()
                        .items_center()
                        .gap(px(INLINE_GAP))
                        .child(div().min_w(px(0.0)).truncate().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(row.name.clone()))
                        .child(signal_badge(&row.signal, tint, palette)),
                )
                .child(time_chip(&row.when, palette))
                .on_click(move |_, _, cx| toggle_selected(&m2, key, cx)),
        )
        .child(reason_line(c, palette))
        .child(meta_line(row, palette))
        .child(
            div()
                .h(px(ACTION_H))
                .flex_none()
                .row()
                .items_center()
                .gap(px(ACTION_GAP))
                .child(copy_pill(c, m, Pill::Filled, false, palette))
                .child(debug_pill(c, m, Pill::Tonal, palette)),
        )
        .when(selected, |el| {
            el.child(
                div()
                    .h(px(DETAIL_H))
                    .flex_none()
                    .truncate()
                    .font_family(fonts(cx).mono)
                    .text_size(px(PATH_TEXT))
                    .text_color(muted.with_alpha(MUTED_ALPHA).hsla())
                    .child(row.exe.clone()),
            )
        })
        .child(most_often_line(&mb.crashes, palette))
        .into_any_element()
}

/// The actions under an opened crash row: copy, debug and the executable.
fn row_actions(c: &Crash, row: &Row, m: &Shared, palette: &MandaraPalette, cx: &App) -> AnyElement {
    div()
        .h(px(ROW_ACTIONS_H))
        .flex_none()
        .px(px(ROW_PAD_X))
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(ROW_ACTIONS_GAP))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(ACTION_GAP))
                .child(debug_pill(c, m, Pill::Tonal, palette)),
        )
        .child(
            div()
                .truncate()
                .font_family(fonts(cx).mono)
                .text_size(px(PATH_TEXT))
                .text_color(palette.on_surface_variant.with_alpha(MUTED_ALPHA).hsla())
                .child(row.exe.clone()),
        )
        .into_any_element()
}

/// One crash in the grouped list: severity seat, app, signal, time and the
/// chevron that opens its actions.
fn crash_row(i: usize, m: &Shared, palette: &MandaraPalette, radius: f32, cx: &App) -> AnyElement {
    let mb = m.borrow();
    let (c, row) = (&mb.crashes[i], &mb.rows[i]);
    let selected = mb.selected == Some((c.time, c.pid));
    let new = mb.is_new(c);
    let has_icon = mb.icons.get(c.name()).copied().unwrap_or(false);
    let muted = palette.on_surface_variant;
    let tint = signal_color(c.sig, palette);
    let hover = palette.on_surface.with_alpha(alpha(ROW_HOVER, palette));
    let key = (c.time, c.pid);
    let m2 = m.clone();
    let head = div()
        .id(crash_id("crash-row", c))
        .h(px(ROW_H))
        .flex_none()
        .px(px(ROW_PAD_X))
        .row()
        .items_center()
        .gap(px(ROW_INNER_GAP))
        .cursor_pointer()
        .when(!selected, |el| el.rounded(px(radius)).hover(move |s| s.bg(hover.hsla())))
        .child(crash_seat(c, has_icon, ROW_SEAT, tint, new, if selected { palette.surface_container } else { palette.surface_container_low }, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(LINE_GAP))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(INLINE_GAP))
                        .min_w(px(0.0))
                        .child(
                            div()
                                .min_w(px(0.0))
                                .truncate()
                                .text_size(px(text::BODY))
                                .font_weight(if new { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                                .text_color(palette.on_surface.hsla())
                                .child(row.name.clone()),
                        )
                        .child(signal_badge(&row.signal, tint, palette)),
                )
                .child(div().min_w(px(0.0)).truncate().font_features(tabular_nums()).text_size(px(text::LABEL)).text_color(muted.hsla()).child(row.detail.clone())),
        )
        .child(copy_pill(c, m, Pill::Tonal, true, palette))
        .child(crate::components::motion::chevron(
            ("crash-chevron", i),
            selected,
            0.0,
            std::f32::consts::PI,
            gpui::svg().path("icons/chevron-down.svg").size(px(ROW_GLYPH)).flex_none().text_color(muted.hsla()),
        ))
        .on_click(move |_, _, cx| toggle_selected(&m2, key, cx));
    if !selected {
        return head.into_any_element();
    }
    div()
        .flex_none()
        .rounded(px(radius))
        .bg(palette.surface_container.hsla())
        .flex()
        .flex_col()
        .child(head)
        .child(row_actions(c, row, m, palette, cx))
        .into_any_element()
}

/// The grouped card of older crashes, scrolling with a fade once they no
/// longer fit.
fn older_group(count: usize, content_h: f32, inner_h: f32, m: &Shared, palette: &MandaraPalette, row_r: f32, card_r: f32, cx: &App) -> AnyElement {
    let rows: Vec<AnyElement> = (1..count).map(|i| crash_row(i, m, palette, row_r, cx)).collect();
    let clipped = content_h > inner_h + SIZE_EPSILON;
    let fill = palette.surface_container_low;
    tonal_card(fill, card_r, palette)
        .p(px(GROUP_PAD))
        .child(
            div()
                .relative()
                .h(px(inner_h))
                .child(div().id("crash-list").size_full().overflow_y_scroll().flex().flex_col().gap(px(ROW_GAP)).children(rows))
                .when(clipped, |el| {
                    el.child(div().absolute().left_0().right_0().bottom_0().h(px(LIST_FADE)).bg(oklab_gradient(ANGLE_DOWN_DEG, fill.with_alpha(0.0), fill)))
                }),
        )
        .into_any_element()
}

/// A designed state card: the shared empty state on a tonal surface.
fn state_card(icon_name: &'static str, title: SharedString, hint: SharedString, palette: &MandaraPalette, radius: f32) -> AnyElement {
    tonal_card(palette.surface_container_low, radius, palette)
        .h(px(EMPTY_H))
        .child(empty_state(icon_name, title, hint, EMPTY_H, palette))
        .into_any_element()
}

/// The panel header: the one strong tone on its glyph seat, the title, the
/// supporting line and a trailing pill.
fn panel_header(subtitle: SharedString, trailing: Option<AnyElement>, palette: &MandaraPalette) -> Div {
    let primary = readable(palette.primary, palette);
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat(icon("bug", HEADER_SEAT * SEAT_GLYPH_SHARE, primary).into_any_element(), HEADER_SEAT, palette.primary_container))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(palette.on_surface.hsla()).child(t("Crash reports")))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(subtitle)),
        )
        .when_some(trailing, |el, t| el.child(t))
}

// ── Panel ────────────────────────────────────────────────────────────────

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
            let stale = m.borrow().polled_at.is_none_or(|t| t.elapsed() > PANEL_FRESH);
            if !std::mem::replace(&mut m.borrow_mut().opened, true) && stale {
                poll(m, true, cx);
            }
            let watch = m.borrow().close_watch.clone();
            if !watch.get() {
                let closed = m.clone();
                super::processes::on_panel_close(&self.p, &watch, cx, move |_| {
                    let mut mb = closed.borrow_mut();
                    mb.opened = false;
                    mb.selected = None;
                });
            }
        }
        let flash = m.borrow().flash.current(window, cx);
        let shape = PanelShape::of(cx);
        let card_r = shape.inner(PAD);
        let row_r = (card_r - ROW_RADIUS_INSET).max(ROW_MIN_RADIUS);
        let (count, unseen, source, collecting, selected_index) = {
            let mb = m.borrow();
            (mb.crashes.len(), mb.unseen(), mb.source.clone(), mb.collecting, mb.selected_index())
        };
        let subtitle = match (&source, count) {
            (Source::Loading, _) => t("Reading the crash log…").to_string(),
            (Source::Ready, 0) => t("No crashes in the last 7 days").to_string(),
            (Source::Ready, n) if unseen > 0 => tf("{count} in the last 7 days · {new} new", &[("count", &n), ("new", &unseen)]),
            (Source::Ready, n) => tf("{count} in the last 7 days", &[("count", &n)]),
            (Source::Missing, _) => t("systemd-coredump isn't available").to_string(),
            (Source::Failed(_), _) => t("Couldn't read the crash log").to_string(),
        };
        let mark: Option<AnyElement> = (unseen > 0).then(|| {
            let m = m.clone();
            pill_button("crash-seen", Some("check"), t("Mark all as seen"), readable(palette.primary, palette), palette, move |_, cx| {
                mark_all_seen(&m, cx);
            })
            .into_any_element()
        });
        let head = panel_header(subtitle.into(), mark, palette);

        let ready = source == Source::Ready;
        let hero = (ready && count > 0).then(|| hero_card(0, m, palette, card_r, cx));
        let hero_h = hero.as_ref().map_or(0.0, |_| HERO_H + if selected_index == Some(0) { HERO_DETAIL_H } else { 0.0 });
        let older_content = if ready && count > 1 {
            (count - 1) as f32 * (ROW_H + ROW_GAP) + if selected_index.is_some_and(|i| i > 0) { ROW_ACTIONS_H } else { 0.0 }
        } else {
            0.0
        };
        let group_inner_h = older_content.min(LIST_MAX_H);
        let list_h = if !ready || count == 0 {
            EMPTY_H
        } else if count > 1 {
            GROUP_PAD * 2.0 + group_inner_h
        } else {
            0.0
        };
        let list: Option<AnyElement> = (list_h > 0.0).then(|| match (&source, count) {
            (Source::Loading, _) => state_card("bug", t("Reading the crash log…").into(), t("Asking coredumpctl").into(), palette, card_r),
            (Source::Missing, _) => state_card(
                "bug",
                t("Crashes aren't being collected").into(),
                t("coredumpctl isn't installed, so systemd-coredump isn't collecting crashes").into(),
                palette,
                card_r,
            ),
            (Source::Failed(e), _) => state_card("alert", t("Couldn't read the crash log").into(), e.clone().into(), palette, card_r),
            (Source::Ready, 0) if !collecting => state_card(
                "bug",
                t("Crashes aren't being collected").into(),
                t("systemd-coredump isn't set as the kernel's core handler").into(),
                palette,
                card_r,
            ),
            (Source::Ready, 0) => state_card("check", t("No crashes this week").into(), t("Apps that crash show up here").into(), palette, card_r),
            (Source::Ready, _) => older_group(count, older_content, group_inner_h, m, palette, row_r, card_r, cx),
        });

        let mut height = PAD * 2.0 + HEADER_H;
        if hero.is_some() {
            height += GAP + hero_h;
        }
        if list_h > 0.0 {
            height += GAP + list_h;
        }
        if (f32::from(self.size_cell.get().height) - height).abs() > SIZE_EPSILON {
            self.size_cell.set(size(px(PANEL_W), px(height)));
        }
        let p = &self.p;
        div()
            .relative()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(reveal(p, 0, head))
            .when_some(hero, |el, h| el.child(reveal(p, 1, h)))
            .when_some(list, |el, l| el.child(reveal(p, 2, l)))
            .when_some(flash, |el, (ok, msg)| el.child(toast(ok, msg, PAD, palette)))
            .into_any_element()
    }
}

fn chip(m: &Shared, palette: &MandaraPalette, window: &Window, cx: &mut App) -> AnyElement {
    keep_alive(m, window, cx);
    poll(m, false, cx);
    let n = m.borrow().unseen();
    if n == 0 {
        return div().into_any_element();
    }
    let coral = palette.urgent_coral;
    let size = crate::style::bar_icon(CHIP_ICON_PX);
    let badge = crate::bar::badge::Badge { fill: coral, ink: ink_on(coral), glow: Some((coral.with_alpha(CHIP_GLOW.0), CHIP_GLOW.1)) };
    crate::bar::badge::counted(icon("bug", size, readable(coral, palette)), size, n, badge, ID, palette, cx)
}

// ── Commands ─────────────────────────────────────────────────────────────

/// Runs `f` on its own thread; the CLI receives its JSON.
fn pending(f: impl FnOnce() -> Result<serde_json::Value, String> + Send + 'static) -> Output {
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("mandara-crashes-cmd".into()).spawn(move || {
        let _ = tx.send_blocking(f().map(|v| serde_json::to_string_pretty(&v).unwrap_or_default()));
    });
    Output::Pending(rx)
}

fn list_json(listing: Listing, seen_up_to: u64) -> serde_json::Value {
    match listing {
        Listing::Crashes { crashes } => {
            let items: Vec<serde_json::Value> = crashes
                .iter()
                .map(|c| json!({ "time": c.time, "unix": c.unix(), "pid": c.pid, "uid": c.uid, "exe": c.exe, "name": c.name(), "signal": c.signal(), "sig": c.sig, "corefile": c.corefile, "size": c.size, "unseen": c.time > seen_up_to }))
                .collect();
            json!({ "state": "ok", "collecting": svc::collecting(), "since": svc::SINCE, "seen_up_to": seen_up_to, "unseen": svc::unseen(&crashes, seen_up_to), "crashes": items })
        }
        Listing::Missing => json!({ "state": "missing", "collecting": false, "crashes": [] }),
        Listing::Failed { error } => json!({ "state": "failed", "error": error, "crashes": [] }),
    }
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Crash reports"), tk("Apps that crashed this week, from systemd-coredump, with reports and a debugger a click away"), Some(Zone::Right)).opt_in(), |window, cx, panel_cx| {
        let m = model();
        let bar_model = m.clone();
        let bar = fn_view(None, move |palette, window, cx| chip(&bar_model, palette, window, cx), window, cx);
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(PAD * 2.0 + HEADER_H + GAP + EMPTY_H))));
        let view = View { p: panel_cx.clone(), m, size_cell: size_cell.clone() };
        let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
        PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view: panel, size: size_cell }), ..PluginInstance::empty() }
    });
    r.command(
        ID,
        CommandSpec::new_output("crashes list", tk("Crashes of the last 7 days from systemd-coredump, newest first, with which are unseen"), |_, _| {
            Ok(pending(|| Ok(list_json(svc::list(), svc::load_seen()))))
        })
        .example("crashes list"),
    );
    r.command(
        ID,
        CommandSpec::new_output("crashes info", tk("The full coredumpctl report of a crash (with a stack trace when the core is stored)"), |a, _| {
            let pid = u32::try_from(a.int(0)?).map_err(|_| t("expected a PID").to_string())?;
            Ok(pending(move || svc::info(pid).map(|report| json!({ "pid": pid, "report": report }))))
        })
        .arg(ArgSpec::required("pid", ArgKind::Integer, tk("PID of the crashed process")))
        .example("crashes info 4242"),
    );
    r.command(
        ID,
        CommandSpec::new_output("crashes seen", tk("Mark every crash as seen (clears the bar badge)"), |_, cx| {
            let up_to = match MODEL.with(|w| w.borrow().upgrade()) {
                Some(m) => mark_all_seen(&m, cx),
                None => {
                    let up_to = now_micros();
                    return Ok(pending(move || svc::save_seen(up_to).map(|()| json!({ "seen_up_to": up_to }))));
                }
            };
            Ok(Output::Value(json!({ "seen_up_to": up_to })))
        })
        .example("crashes seen"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crash(time: u64, pid: u32, sig: i32, exe: &str) -> Crash {
        Crash { time, pid, uid: 1000, sig, corefile: "present".into(), exe: exe.into(), size: Some(1) }
    }

    #[test]
    fn first_read_sets_a_baseline_and_later_crashes_are_announced() {
        let mut m = Model::new();
        let first = m.absorb(Listing::Crashes { crashes: vec![crash(200, 2, 11, "/usr/bin/a"), crash(100, 1, 6, "/usr/bin/b")] }, true, Some(150));
        assert!(first.is_empty(), "crashes from before the shell started aren't announced");
        assert_eq!(m.unseen(), 1);
        let second = m.absorb(Listing::Crashes { crashes: vec![crash(300, 3, 11, "/usr/bin/c"), crash(200, 2, 11, "/usr/bin/a"), crash(100, 1, 6, "/usr/bin/b")] }, true, None);
        assert_eq!(second.iter().map(|c| c.pid).collect::<Vec<_>>(), [3]);
        assert_eq!(m.unseen(), 2);
        let third = m.absorb(Listing::Crashes { crashes: m.crashes.clone() }, true, None);
        assert!(third.is_empty(), "announced once");
        assert!(m.mark_seen() >= 300);
        assert_eq!(m.unseen(), 0);
    }

    #[test]
    fn missing_coredumpctl_and_failures_are_states() {
        let mut m = Model::new();
        m.absorb(Listing::Missing, false, Some(0));
        assert_eq!((m.source.clone(), m.crashes.len()), (Source::Missing, 0));
        m.absorb(Listing::Failed { error: "journal unavailable".into() }, true, None);
        assert_eq!(m.source, Source::Failed("journal unavailable".into()));
        let j = list_json(Listing::Missing, 0);
        assert_eq!(j["state"], "missing");
    }

    #[test]
    fn labels_name_the_signal() {
        let r = row_labels(&crash(1_793_259_987_887_410, 2966, 6, "/usr/bin/easyeffects"));
        assert_eq!((r.name.as_ref(), r.signal.as_ref()), ("easyeffects", "SIGABRT"));
        assert!(r.detail.starts_with("Aborted · PID 2966 · "), "{}", r.detail);
        assert!(r.detail.ends_with("core stored"));
        assert_eq!(signal_meaning(11), Some("Segmentation fault"));
        assert_eq!(signal_meaning(42), None);
    }
}
