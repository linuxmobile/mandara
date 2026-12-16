//! Network speed plugin: live download / upload rates in the bar; a poster
//! panel whose giant word names the current link, with the live totals on
//! a primary strip (the peaks at its side), the mirrored 60 s / 10 min
//! history, per-interface pill rows with local addresses, session totals,
//! the public address (looked up when the panel opens) and an on-demand
//! Cloudflare download speed test with an animated gauge.
//!
//! Counters are sampled once a second off the UI thread, only while the
//! bar chip or the panel is on screen: one sampler task runs while a view
//! rendered recently and stops (dropping its handle) once none has. Every
//! derived label is formatted once per sample, not per frame. Settings
//! (`[plugins.settings.net-speed]`): `unit` (`bytes` / `bits`),
//! `public_ip_url`, `speed_test_mb`, `bar_upload`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::net::IpAddr;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, Task, Window,
    canvas, div, prelude::FluentBuilder as _, px, size,
};
use mandara_config::ShellConfig;
use mandara_core::{FrameClock, SpringConfig, SpringValue, ToGpui};
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::net_speed::{self as ns, IfaceRate, LinkKind, LocalAddr, RateHistory, Sample, SpeedProgress, SpeedResult, Unit};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::extras::{CONTROL_H, Flash, Segment, caption, segmented, toast};
use super::fn_view;
use super::panel_fx::{
    BADGE_APP, BadgeFit, Cached, SMALL_ICON_PX, ViewSet, WASH_FAINT, glow, partner, readable, redraw_in, rim, shape_badge, wash,
};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{reveal, text, tokens};

pub const ID: &str = "net-speed";

mod chart_samples;
use chart_samples::{chart_columns, chart_samples};

//
// Material 3 Expressive: tonal cards with generous radii, one strong tone
// (the header's glyph seat), one hero (the download rate over its history)
// and grouped rows without dividers.

const PANEL_W: f32 = 500.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;

/// Header: badge, titles and their gaps.
const HEADER_H: f32 = 36.0;
const HEADER_BADGE_PX: f32 = 32.0;
const HEADER_TURN: u32 = 0;
const HEADER_GAP: f32 = tokens::MD;
const HEAD_LINE_GAP: f32 = 1.0;
/// The public-address chip: height, maximum width and side padding (a long
/// IPv6 address truncates inside it; the copy always takes the full text).
const IP_CHIP_H: f32 = 30.0;
const IP_CHIP_MAX_W: f32 = 230.0;
const IP_CHIP_PAD_X: f32 = tokens::MD;

/// Radius of the panel's tonal cards and cells.
const CARD_RADIUS: f32 = 20.0;

/// The giant word (the current link): eyebrow, its gap, leading, the
/// character-width estimate that sizes the word to the panel, and the
/// sub-row under it with its tick.
const EYEBROW_H_PX: f32 = 16.0;
const GIANT_EYEBROW_GAP_PX: f32 = tokens::SM;
const GIANT_LEADING: f32 = 1.15;
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_MIN_PX: f32 = 20.0;
const GIANT_MAX_PX: f32 = 44.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H_PX: f32 = 18.0;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
/// The giant's first-paint estimate ("Measuring → —"), corrected on the
/// first render once the real word is known.
const GIANT_EST_PX: f32 = 38.0;
const GIANT_EST_H: f32 = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + GIANT_EST_PX * GIANT_LEADING + SUBROW_GAP_PX + SUBROW_H_PX;

/// The strip: padding, radius, its big figure (a ticking rate reserves the
/// longest formatted rate's width, nine characters, so its unit rolling
/// never shifts the pill beside it), the statement pill, the side peak
/// figure, the shape bleeding off its corner clear of the figure, and the
/// width estimates that drop the pill under the figure when the side's
/// peak line would squeeze it.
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
const STRIP_SIDE_H_PX: f32 = STRIP_EYEBROW_H_PX + STRIP_EYEBROW_GAP_PX + STRIP_SIDE_PX + STRIP_SIDE_SUB_H_PX;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
const STRIP_BIG_CHAR_W: f32 = 0.7;
/// Width reserved for a ticking rate: nine characters ("99.9 MB/s").
const STRIP_BIG_FIXED_W_PX: f32 = 9.0 * STRIP_BIG_PX * STRIP_BIG_CHAR_W;
const STRIP_PILL_CHAR_W: f32 = 0.5;
/// The longest pill the strip can show ("↑ 99.9 MB/s", eleven characters).
const STRIP_PILL_MAX_W_PX: f32 = 11.0 * STRIP_PILL_TEXT_PX * STRIP_PILL_CHAR_W + STRIP_PILL_PAD_X_PX * 2.0;
/// The least room the side peak figure gets in the wrap estimate.
const STRIP_SIDE_EST_W: f32 = 110.0;
const STRIP_TINT_ALPHA: f32 = 0.62;
/// First-paint strip estimate (the wrapped form, corrected on first paint).
const STRIP_EST_H: f32 = STRIP_PAD_PX * 2.0 + STRIP_MAIN_WRAPPED_H_PX.max(STRIP_SIDE_H_PX);

/// The mirrored history card: height, chart height, inner padding, corner
/// radius, column gap / radius, the gap at the midline, and the fade of its
/// oldest columns.
const CHART_H: f32 = 68.0;
/// The history block: eyebrow, its gap, then the card (padding, header row,
/// gap, chart).
const CHART_CARD_PAD_PX: f32 = 14.0;
const HISTORY_H: f32 = EYEBROW_H_PX + SECTION_GAP_PX + CHART_CARD_PAD_PX * 2.0 + CONTROL_H + tokens::SM + CHART_H;
const CHART_PAD_PX: f32 = 3.0;
const CHART_RADIUS_PX: f32 = 12.0;
const CHART_COL_GAP_PX: f32 = 2.0;
const CHART_COL_RADIUS_PX: f32 = 1.5;
const CHART_MIDLINE_PX: f32 = tokens::XS;
const CHART_AGE_FADE: f32 = 0.55;
/// Height of an idle (≈ 0) chart column and its tick alpha.
const IDLE_BAR: f32 = 1.0;
const IDLE_TICK_ALPHA: f32 = 0.12;
/// Graph legend: dot size and gap; width of the 60 s / 10 min toggle.
const LEGEND_DOT_PX: f32 = 7.0;
const LEGEND_GAP_PX: f32 = 5.0;
const WINDOW_TOGGLE_W_PX: f32 = 116.0;

/// Separated interface pill rows: height, the gap between them (the pitch
/// between rows is [`IFACE_H`]), side padding, the gap between badge, text
/// and rates, and the fixed width of the right rate column.
const ROW_H: f32 = 56.0;
const LIST_GAP: f32 = tokens::SM;
#[cfg(test)]
const IFACE_H: f32 = ROW_H + LIST_GAP;
const ROW_PAD_X_PX: f32 = tokens::SM + 2.0;
const BADGE_PX: f32 = 36.0;
const ROW_INNER_GAP_PX: f32 = tokens::MD;
const ROW_TEXT_GAP_PX: f32 = 3.0;
const ROW_TITLE_TEXT_PX: f32 = text::BODY + 0.5;
const ROW_RATES_W_PX: f32 = 108.0;

/// Gap between a section eyebrow and its content.
const SECTION_GAP_PX: f32 = tokens::SM;
/// Gap inside a row's label line (icon · text).
const ROW_GAP_PX: f32 = 6.0;
/// Rate arrow glyph next to interface / totals figures, and the gap between
/// an arrow and its figure.
const RATE_ICON_PX: f32 = 11.0;
const RATE_ICON_GAP_PX: f32 = 3.0;

/// One pastel shape per interface kind: Wi-Fi a four-sided cookie, Ethernet
/// a squircle, a tunnel a sunny cookie, anything else a rounded square,
/// each with its pastel turn from the accent's hue.
const BADGE_WIFI: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 4, depth: 0.2 }, 0.52, 0.0);
const BADGE_ETHERNET: BadgeFit = (mandara_core::shape::Shape::Squircle, 0.55, 0.0);
const BADGE_TUNNEL: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, 0.5, 0.0);
const BADGE_OTHER: BadgeFit = (mandara_core::shape::Shape::Rect { radius: 9.0 }, 0.58, 0.0);
const TURN_WIFI: u32 = 0;
const TURN_ETHERNET: u32 = 120;
const TURN_TUNNEL: u32 = 240;
const TURN_OTHER: u32 = 150;

/// Totals cells: their height and the gap between a cell's label and its
/// figures.
const TOTALS_H: f32 = 62.0;
const STAT_GAP: f32 = 6.0;

/// Gauge: diameter, dot count / size, dot inset (× dot size) from the rim,
/// head glow (alpha, blur), track alpha `(dark, light)`.
const GAUGE_D: f32 = 96.0;
const GAUGE_DOTS: usize = 34;
const GAUGE_DOT_PX: f32 = 4.0;
const GAUGE_DOT_INSET: f32 = 1.4;
const GAUGE_HEAD_GLOW: (f32, f32) = (0.6, 9.0);
const GAUGE_TRACK_ALPHA: (f32, f32) = (0.12, 0.10);
/// The gauge spans 270° (from 7:30 to 4:30 on a clock face).
const GAUGE_SWEEP: f32 = 0.75;
/// Gauge scale: log from 1 Mb/s to 1 Gb/s (bytes per second).
const GAUGE_MIN_BPS: f64 = 125_000.0;
const GAUGE_MAX_BPS: f64 = 125_000_000.0;
/// Below the minimum the gauge creeps linearly up to this fraction.
const GAUGE_FLOOR_FRAC: f64 = 0.04;
/// Gauge figure size / line height and its unit size.
const GAUGE_VALUE_PX: f32 = 20.0;
const GAUGE_VALUE_LINE_PX: f32 = 22.0;
const GAUGE_UNIT_PX: f32 = 10.0;
/// The speed-test card: height (the gauge plus its vertical padding) and
/// the gap between the gauge and the text.
const TEST_PAD_Y_PX: f32 = 14.0;
const TEST_H: f32 = GAUGE_D + TEST_PAD_Y_PX * 2.0;
const TEST_GAP_PX: f32 = 16.0;
/// Footer: its row height, the action pill's text size, hover lift and
/// pressed corner radius.
const FOOTER_H: f32 = 38.0;
const FOOTER_BTN_TEXT_PX: f32 = text::LABEL + 0.5;
const FOOTER_HOVER_LIFT: f32 = 0.04;
const FOOTER_PRESS_RADIUS_PX: f32 = 14.0;
/// Bar chip: gap between the two readouts, the fixed width of a rate
/// readout (no jitter as digits change), and the gap before its unit.
const BAR_GAP_PX: f32 = 8.0;
const BAR_VALUE_W: f32 = 62.0;
const BAR_UNIT_GAP_PX: f32 = 3.0;
/// Panel size changes smaller than this are ignored.
const SIZE_EPSILON_PX: f32 = 0.5;
/// Single-line leading for text in a fixed compact row (loose enough for
/// Arabic descenders, tighter than GPUI's golden-ratio default).
const TIGHT_LINE: f32 = 1.2;

/// Counter sampling cadence in seconds (`interval_s`).
pub const DEFAULT_INTERVAL_S: i64 = 1;
pub const INTERVAL_S_RANGE: (i64, i64) = (1, 10);
/// The sampler stops once no view has rendered for this long (plus one
/// sampling interval).
const SAMPLER_IDLE: Duration = Duration::from_millis(2500);
/// Local addresses refresh at most this often (while the panel shows).
const ADDR_EVERY: Duration = Duration::from_secs(10);
/// The panel counts as on screen for this long after its last render
/// (plus one sampling interval).
const PANEL_SEEN: Duration = Duration::from_millis(1500);
/// The public address is looked up again after this long.
const PUBLIC_IP_TTL: Duration = Duration::from_secs(600);
/// The speed-test gauge spring.
const GAUGE_SPRING: SpringConfig = SpringConfig::new(140.0, 18.0, 1.0);
/// Interfaces listed at most.
const MAX_IFACES: usize = 5;
/// Speed test redraw cadence while running (panel visible only).
const TEST_FRAME: Duration = Duration::from_millis(50);
/// Window of the two samples `net-speed status` takes when nothing is live.
const PROBE: Duration = Duration::from_millis(300);
/// Bytes in a (decimal) megabyte, bits in a byte and in a megabit.
const BYTES_PER_MB: u64 = 1_000_000;
const BITS_PER_BYTE: f64 = 8.0;
const BITS_PER_MBIT: f64 = 1e6;
/// Fraction → percent.
const PERCENT: f32 = 100.0;

fn unit(cfg: &ShellConfig) -> Unit {
    Unit::parse(cfg.plugins.setting_str(ID, "unit").unwrap_or("bytes"))
}

fn endpoint(cfg: &ShellConfig) -> String {
    let url = cfg.plugins.setting_str(ID, "public_ip_url").unwrap_or(ns::DEFAULT_PUBLIC_IP_URL);
    if url.trim().is_empty() { ns::DEFAULT_PUBLIC_IP_URL.into() } else { url.trim().to_string() }
}

fn test_megabytes(cfg: &ShellConfig) -> u64 {
    let mb = cfg.plugins.setting(ID, "speed_test_mb", i64::try_from(ns::DEFAULT_TEST_MEGABYTES).unwrap_or(i64::MAX));
    u64::try_from(mb).unwrap_or(1).clamp(1, ns::MAX_TEST_MEGABYTES)
}

#[derive(Clone, Debug, PartialEq)]
enum PublicIp {
    Idle,
    Loading,
    Done(IpAddr, Instant),
    Failed(String, Instant),
}

#[derive(Clone)]
enum SpeedTest {
    Idle,
    Running(Arc<SpeedProgress>),
    Done(SpeedResult),
    Failed(String),
}

/// What the live link is doing, so the panel names it with an icon and a
/// word (never colour alone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinkState {
    /// No counter sample yet.
    Measuring,
    /// No interface to count traffic on.
    Disconnected,
    /// Interfaces are up but nothing moved this second.
    Idle,
    /// Traffic is flowing.
    Active,
}

/// What the speed-test texts were formatted from.
#[derive(Clone, Debug, Default, PartialEq)]
enum TestKey {
    #[default]
    Idle,
    Running(u64, u64),
    Done(u64, u64),
    Failed,
}

/// Labels and series derived from one sample, rebuilt only when a sample,
/// the addresses, the graph window or the unit change.
struct Derived {
    key: (u64, Unit),
    ifaces: Vec<IfaceRate>,
    iface_text: Vec<IfaceText>,
    virtuals: Option<SharedString>,
    subtitle: SharedString,
    /// The primary link's state and kind, for the header and the giant.
    state: LinkState,
    kind: Option<LinkKind>,
    /// Peak (rx, tx) rates of the 60 s window and of the 10-minute buckets,
    /// in bytes per second: the strip's side figure follows the chart window.
    peak_short: (f64, f64),
    peak_long: (f64, f64),
    capacity: usize,
    gpeak: f64,
    session: (SharedString, SharedString),
    boot: (SharedString, SharedString),
}

struct IfaceText {
    addr: SharedString,
    rx: SharedString,
    tx: SharedString,
}

struct Live {
    /// The sampling interval in use (`interval_s`).
    every: Duration,
    last: Option<Sample>,
    /// Interfaces listed by the latest counters (sizes the panel before
    /// the first rates exist).
    iface_hint: usize,
    rates: Vec<IfaceRate>,
    total: (f64, f64),
    /// Rate history for the panel's graphs: accumulated whenever sampling
    /// runs (bar chip or panel), so the chart is full on open. Bounded
    /// (sixty samples / buckets) and aged out by gaps in `RateHistory`.
    history: Option<RateHistory>,
    /// Bytes moved while sampled (rx, tx).
    session: (f64, f64),
    addresses: Vec<LocalAddr>,
    addresses_at: Option<Instant>,
    addresses_loading: bool,
    public_ip: PublicIp,
    test: SpeedTest,
    long_window: bool,
    /// Bumped whenever the data behind [`Derived`] changes.
    generation: u64,
    derived: Option<Derived>,
    test_status: Cached<TestKey>,
    test_detail: Cached<TestKey>,
    gauge: (SpringValue<f32>, FrameClock),
    /// The 1 Hz sampler (dropped = cancelled) and the last view render.
    sampler: Option<Task<()>>,
    seen: Option<Instant>,
    panel_seen: Option<Instant>,
    views: ViewSet,
}

/// Counter sampling cadence (`interval_s`).
fn sample_every(cx: &App) -> Duration {
    let s: i64 = crate::state::config(cx).read(cx).snapshot().plugins.setting(ID, "interval_s", DEFAULT_INTERVAL_S);
    Duration::from_secs(s.clamp(INTERVAL_S_RANGE.0, INTERVAL_S_RANGE.1) as u64)
}

impl Live {
    fn new() -> Self {
        Self {
            every: Duration::from_secs(DEFAULT_INTERVAL_S as u64),
            last: None,
            iface_hint: 0,
            rates: Vec::new(),
            total: (0.0, 0.0),
            history: None,
            session: (0.0, 0.0),
            addresses: Vec::new(),
            addresses_at: None,
            addresses_loading: false,
            public_ip: PublicIp::Idle,
            test: SpeedTest::Idle,
            long_window: false,
            generation: 0,
            derived: None,
            test_status: Cached::default(),
            test_detail: Cached::default(),
            gauge: (SpringValue::new(0.0, GAUGE_SPRING), FrameClock::new()),
            sampler: None,
            seen: None,
            panel_seen: None,
            views: ViewSet::default(),
        }
    }

    /// Frees the derived labels and speed-test texts once the panel has
    /// closed. The graph history and local addresses stay: both are
    /// bounded (a capped window, a few entries), the history ages itself
    /// out on the next push after a long gap, and keeping them lets a
    /// reopen show the last window at once while sampling resumes.
    fn release_panel(&mut self) {
        self.derived = None;
        self.test_status = Cached::default();
        self.test_detail = Cached::default();
        self.generation += 1;
    }

    /// Frees the counter snapshot and rates once no view is on screen.
    fn release_all(&mut self) {
        self.release_panel();
        self.last = None;
        self.rates = Vec::new();
    }

    /// Folds a counter sample taken off the UI thread into the rates and
    /// the graph history.
    fn apply(&mut self, next: Sample) {
        self.iface_hint = iface_hint(&next);
        if let Some(prev) = &self.last {
            self.rates = ns::rates(prev, &next, LinkKind::classify);
            self.total = ns::total(&self.rates);
            let dt = next.at.saturating_duration_since(prev.at).as_secs_f64();
            // Only count continuous sampling toward the session.
            if dt < ns::SHORT_GAP.as_secs_f64() {
                self.session.0 += self.total.0 * dt;
                self.session.1 += self.total.1 * dt;
            }
            self.history.get_or_insert_with(RateHistory::default).push(self.total.0, self.total.1, next.at);
        }
        self.last = Some(next);
        self.generation += 1;
    }
}

/// Interfaces the panel will list for a counter snapshot.
fn iface_hint(sample: &Sample) -> usize {
    sample.counters.iter().filter(|c| LinkKind::classify(&c.name) != LinkKind::Virtual).count().min(MAX_IFACES)
}

thread_local! {
    static LIVE: Rc<RefCell<Live>> = Rc::new(RefCell::new(Live::new()));
}

fn live() -> Rc<RefCell<Live>> {
    LIVE.with(|l| l.clone())
}

/// Marks a view as on screen and keeps the 1 Hz sampler running while any
/// is. The sampler reads `/proc/net/dev` (and, while the panel shows, the
/// local addresses) on the background executor, applies the result and
/// notifies just this plugin's views; it ends — and its handle drops —
/// once no view has rendered for [`SAMPLER_IDLE`].
fn keep_sampling(l: &Rc<RefCell<Live>>, window: &Window, cx: &mut App) {
    let mut lb = l.borrow_mut();
    lb.views.track(window);
    lb.seen = Some(Instant::now());
    if lb.sampler.is_some() {
        return;
    }
    let live = l.clone();
    lb.sampler = Some(cx.spawn(async move |cx| {
        loop {
            let every = cx.update(|cx| sample_every(cx));
            let (idle, panel, want_addr) = {
                let mut lb = live.borrow_mut();
                lb.every = every;
                let idle = lb.seen.is_none_or(|t| t.elapsed() > SAMPLER_IDLE + every);
                let panel = lb.panel_seen.is_some_and(|t| t.elapsed() < PANEL_SEEN + every);
                (idle, panel, panel && !lb.addresses_loading && lb.addresses_at.is_none_or(|t| t.elapsed() > ADDR_EVERY))
            };
            if idle {
                break;
            }
            if !panel {
                live.borrow_mut().release_panel();
            }
            if want_addr {
                live.borrow_mut().addresses_loading = true;
            }
            let next = cx.background_executor().spawn(async move { (Sample::now(), want_addr.then(ns::local_addresses)) }).await;
            let views = {
                let mut lb = live.borrow_mut();
                lb.apply(next.0);
                if let Some(addresses) = next.1 {
                    lb.addresses = addresses;
                    lb.addresses_at = Some(Instant::now());
                    lb.addresses_loading = false;
                }
                lb.views.clone()
            };
            views.notify_async(cx);
            cx.background_executor().timer(every).await;
        }
        let mut lb = live.borrow_mut();
        lb.release_all();
        lb.sampler = None;
    }));
}

/// Starts the public IP lookup if it's missing or stale.
fn ensure_public_ip(cx: &mut App) {
    let l = live();
    let due = match &l.borrow().public_ip {
        PublicIp::Idle => true,
        PublicIp::Loading => false,
        PublicIp::Done(_, at) | PublicIp::Failed(_, at) => at.elapsed() > PUBLIC_IP_TTL,
    };
    if !due {
        return;
    }
    l.borrow_mut().public_ip = PublicIp::Loading;
    let url = endpoint(&crate::state::config(cx).read(cx).snapshot());
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("mandara-public-ip".into()).spawn(move || {
        let _ = tx.send_blocking(ns::public_ip(&url));
    });
    cx.spawn(async move |cx| {
        let result = rx.recv().await.unwrap_or_else(|_| Err(t("lookup failed").into()));
        let views = {
            let mut lb = l.borrow_mut();
            lb.public_ip = match result {
                Ok(ip) => PublicIp::Done(ip, Instant::now()),
                Err(e) => PublicIp::Failed(e, Instant::now()),
            };
            lb.views.clone()
        };
        views.notify_async(cx);
    })
    .detach();
}

fn start_test(cx: &mut App) {
    let l = live();
    if matches!(l.borrow().test, SpeedTest::Running(_)) {
        return;
    }
    let mb = test_megabytes(&crate::state::config(cx).read(cx).snapshot());
    let progress = Arc::new(SpeedProgress::default());
    l.borrow_mut().test = SpeedTest::Running(progress.clone());
    let (tx, rx) = async_channel::bounded(1);
    let p = progress.clone();
    let _ = std::thread::Builder::new().name("mandara-speed-test".into()).spawn(move || {
        let _ = tx.send_blocking(ns::speed_test(mb, p));
    });
    cx.spawn(async move |cx| {
        let result = rx.recv().await.unwrap_or_else(|_| Err(t("The speed test stopped").into()));
        let views = {
            let mut lb = l.borrow_mut();
            lb.test = match result {
                Ok(r) => SpeedTest::Done(r),
                Err(e) => SpeedTest::Failed(e),
            };
            lb.views.clone()
        };
        views.notify_async(cx);
    })
    .detach();
}

fn cancel_test() {
    if let SpeedTest::Running(p) = &live().borrow().test {
        p.cancel.store(true, Ordering::Relaxed);
    }
}

/// Re-renders this plugin's views (click handlers).
fn notify_views(cx: &mut App) {
    let views = live().borrow().views.clone();
    views.notify(cx);
}

/// Single-line leading: a text box exactly as tall as its text, for rows
/// with a fixed compact height.
fn tight<E: Styled>(el: E) -> E {
    el.line_height(gpui::relative(TIGHT_LINE))
}

/// A flat tonal card: the card radius and rim over one palette fill.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> gpui::Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

fn colors(palette: &MandaraPalette) -> ((Color, Color), (Color, Color)) {
    let pair = |c: Color| (readable(c, palette), readable(partner(c), palette));
    (pair(palette.primary), pair(palette.tertiary))
}

fn rate_text(bps: f64, unit: Unit) -> String {
    let (v, u) = ns::format_rate(bps, unit);
    format!("{v} {u}")
}

fn link_icon(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::Wifi => "wifi-4",
        LinkKind::Ethernet => "ethernet",
        LinkKind::Tunnel => "shield",
        LinkKind::Virtual => "box",
        LinkKind::Other => "globe",
    }
}

fn link_label(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::Wifi => t("Wi-Fi"),
        LinkKind::Ethernet => t("Ethernet"),
        LinkKind::Tunnel => t("VPN / tunnel"),
        LinkKind::Virtual => t("Virtual"),
        LinkKind::Other => t("Network"),
    }
}

fn state_icon(state: LinkState, kind: Option<LinkKind>) -> &'static str {
    match state {
        LinkState::Measuring => "gauge",
        LinkState::Disconnected => "wifi-off",
        LinkState::Idle => "pause",
        LinkState::Active => kind.map_or("globe", link_icon),
    }
}

fn bar_view(palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    let l = live();
    keep_sampling(&l, window, cx);
    let cfg = crate::state::config(cx).read(cx).snapshot();
    let unit = unit(&cfg);
    let show_up = cfg.plugins.setting(ID, "bar_upload", true);
    let ((down, _), (up, _)) = colors(palette);
    let (rx, tx) = l.borrow().total;
    let value = |icon_name: &'static str, tint: Color, bps: f64| {
        let (v, u) = ns::format_rate(bps, unit);
        // The figure and its unit stay left to right in every language.
        div()
            .ltr_row()
            .items_center()
            .gap(px(BAR_UNIT_GAP_PX))
            .child(icon(icon_name, SMALL_ICON_PX, tint))
            .child(
                div()
                    .min_w(px(BAR_VALUE_W))
                    .flex()
                    .items_baseline()
                    .gap(px(BAR_UNIT_GAP_PX))
                    .child(div().font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(ltr_isolate(&v)))
                    .child(div().text_color(palette.on_surface_variant.hsla()).child(u)),
            )
    };
    div()
        .row()
        .items_center()
        .gap(px(BAR_GAP_PX))
        .font_features(tabular_nums())
        .child(value("arrow-down", down, rx))
        .when(show_up, |el| el.child(value("arrow-up", up, tx)))
        .into_any_element()
}

/// Mirrored columns: download grows up from the midline, upload down.
fn mirrored_chart(samples: &VecDeque<(f64, f64)>, capacity: usize, peak: f64, palette: &MandaraPalette) -> AnyElement {
    let ((down, down2), (up, up2)) = colors(palette);
    let half = (CHART_H - CHART_MIDLINE_PX) / 2.0;
    let idle_tick = palette.on_surface.with_alpha(IDLE_TICK_ALPHA);
    let column = |sample: Option<(f64, f64)>, age: f32| {
        let col = div().flex_1().min_w(px(1.0)).h_full().flex().flex_col();
        match sample {
            Some((rx, tx)) => {
                let (a, b) = if peak > 0.0 { ((rx / peak) as f32, (tx / peak) as f32) } else { (0.0, 0.0) };
                let fade = 1.0 - age * CHART_AGE_FADE;
                // Idle seconds leave a faint baseline tick, not a bar.
                let bar = |v: f32, from: Color, to: Color| {
                    let idle = v * half < IDLE_BAR;
                    div()
                        .w_full()
                        .h(px(if idle { IDLE_BAR } else { v * half }))
                        .rounded(px(crate::style::radius(CHART_COL_RADIUS_PX)))
                        .bg(if idle { idle_tick } else { from.mix(to, v).with_alpha(fade) }.hsla())
                };
                col.child(div().flex_1().flex().flex_col().justify_end().child(bar(a, down, down2)))
                    .child(div().h(px(CHART_MIDLINE_PX)))
                    .child(div().flex_1().child(bar(b, up, up2)))
            }
            // Slots the history has not reached yet leave the same faint
            // baseline tick, so a filling chart reads as a timeline being
            // recorded rather than an empty well with stray bars.
            None => {
                let tick = || {
                    div()
                        .w_full()
                        .h(px(IDLE_BAR))
                        .rounded(px(crate::style::radius(CHART_COL_RADIUS_PX)))
                        .bg(idle_tick.hsla())
                };
                col.child(div().flex_1().flex().flex_col().justify_end().child(tick()))
                    .child(div().h(px(CHART_MIDLINE_PX)))
                    .child(div().flex_1().child(tick()))
            }
        }
    };
    let cols = chart_columns(samples, capacity).enumerate().map(|(slot, sample)| column(sample, 1.0 - slot as f32 / capacity.max(1) as f32));
    div()
        .relative()
        .h(px(CHART_H))
        .w_full()
        .p(px(CHART_PAD_PX))
        .rounded(px(crate::style::radius(CHART_RADIUS_PX)))
        .bg(wash(WASH_FAINT, palette).hsla())
        .flex()
        .gap(px(CHART_COL_GAP_PX))
        .children(cols)
        .into_any_element()
}

/// Interfaces worth listing: physical links and tunnels (busiest first);
/// bridges and container veths are summarised, not listed.
fn listed(rates: &[IfaceRate]) -> Vec<&IfaceRate> {
    let mut v: Vec<&IfaceRate> = rates.iter().filter(|r| r.kind != LinkKind::Virtual).collect();
    v.sort_by(|a, b| {
        a.kind.counts_toward_total().cmp(&b.kind.counts_toward_total()).reverse().then((b.rx + b.tx).total_cmp(&(a.rx + a.tx))).then(b.rx_total.cmp(&a.rx_total))
    });
    v.truncate(MAX_IFACES);
    v
}

fn virtual_count(rates: &[IfaceRate]) -> usize {
    rates.iter().filter(|r| r.kind == LinkKind::Virtual).count()
}

/// Rebuilds the per-sample labels and series when their inputs changed.
fn derive(l: &mut Live, unit: Unit) {
    let key = (l.generation, unit);
    if l.derived.as_ref().is_some_and(|d| d.key == key) {
        return;
    }
    let ifaces: Vec<IfaceRate> = listed(&l.rates).into_iter().cloned().collect();
    let addr_of = |name: &str| l.addresses.iter().find(|a| a.iface == name).map(|a| a.addr);
    let iface_text = ifaces
        .iter()
        .map(|r| IfaceText {
            addr: addr_of(&r.name).map_or_else(|| SharedString::from(t("no address")), |a| a.to_string().into()),
            rx: ltr_isolate(&rate_text(r.rx, unit)).into(),
            tx: ltr_isolate(&rate_text(r.tx, unit)).into(),
        })
        .collect();
    let virtuals = virtual_count(&l.rates);
    let subtitle: SharedString = match ifaces.iter().find(|r| r.kind.counts_toward_total()) {
        Some(r) => match addr_of(&r.name) {
            Some(a) => format!("{} · {a}", r.name).into(),
            None => r.name.clone().into(),
        },
        None if l.last.is_none() => t("Measuring…").into(),
        None => t("Disconnected").into(),
    };
    // One state for the whole panel: measuring until a sample exists, then
    // whether a link is up and whether anything moves over it.
    let state = if l.last.is_none() {
        LinkState::Measuring
    } else if ifaces.is_empty() {
        LinkState::Disconnected
    } else if l.total.0 + l.total.1 > 0.0 {
        LinkState::Active
    } else {
        LinkState::Idle
    };
    let kind = ifaces.first().map(|r| r.kind);
    let empty;
    let history = match &l.history {
        Some(h) => h,
        None => {
            empty = RateHistory::default();
            &empty
        }
    };
    let peak = history.peak_seconds();
    let peak_short = history.seconds.iter().fold((0.0f64, 0.0f64), |(a, b), (r, t)| (a.max(*r), b.max(*t)));
    let peak_long = history.buckets.iter().fold((0.0f64, 0.0f64), |(a, b), (r, t)| (a.max(*r), b.max(*t)));
    let (capacity, gpeak) = if l.long_window { (ns::LONG_BUCKETS, history.peak_buckets()) } else { (ns::SHORT_WINDOW, peak) };
    let (boot_rx, boot_tx) = l.rates.iter().filter(|r| r.kind.counts_toward_total()).fold((0u64, 0u64), |(a, b), r| (a + r.rx_total, b + r.tx_total));
    l.derived = Some(Derived {
        key,
        iface_text,
        virtuals: (virtuals > 0).then(|| tf("+{n} virtual", &[("n", &virtuals)]).into()),
        subtitle,
        state,
        kind,
        peak_short,
        peak_long,
        capacity,
        gpeak,
        session: (ltr_isolate(&ns::format_amount(l.session.0 as u64)).into(), ltr_isolate(&ns::format_amount(l.session.1 as u64)).into()),
        boot: (ltr_isolate(&ns::format_amount(boot_rx)).into(), ltr_isolate(&ns::format_amount(boot_tx)).into()),
        ifaces,
    });
}

fn kind_fit(kind: LinkKind) -> (BadgeFit, u32) {
    match kind {
        LinkKind::Wifi => (BADGE_WIFI, TURN_WIFI),
        LinkKind::Ethernet => (BADGE_ETHERNET, TURN_ETHERNET),
        LinkKind::Tunnel => (BADGE_TUNNEL, TURN_TUNNEL),
        _ => (BADGE_OTHER, TURN_OTHER),
    }
}

/// One interface as a separated pill row: a kind-shaped badge, the name over
/// its kind and local address, and its two rates as a right column.
fn iface_row(r: &IfaceRate, txt: &IfaceText, palette: &MandaraPalette) -> AnyElement {
    let ((down, _), (up, _)) = colors(palette);
    let (fit, turn) = kind_fit(r.kind);
    let rate = |icon_name: &'static str, c: Color, tc: Color, v: SharedString| {
        div()
            .row()
            .items_center()
            .justify_end()
            .gap(px(RATE_ICON_GAP_PX))
            .child(icon(icon_name, RATE_ICON_PX, c))
            .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::BOLD).text_color(tc.hsla()).child(v))
    };
    div()
        .h(px(ROW_H))
        .px(px(ROW_PAD_X_PX))
        .rounded_full()
        .row()
        .items_center()
        .gap(px(ROW_INNER_GAP_PX))
        .bg(palette.surface_container_low.hsla())
        .font_features(tabular_nums())
        .child(shape_badge(link_icon(r.kind), BADGE_PX, fit, turn, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(ROW_TEXT_GAP_PX))
                .child(div().text_size(px(ROW_TITLE_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).truncate().child(SharedString::from(r.name.clone())))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(format!("{} · {}", link_label(r.kind), txt.addr))),
        )
        .child(
            div()
                .w(px(ROW_RATES_W_PX))
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(ROW_TEXT_GAP_PX))
                .child(rate("arrow-down", down, palette.on_surface, txt.rx.clone()))
                .child(rate("arrow-up", up, palette.on_surface_variant, txt.tx.clone())),
        )
        .into_any_element()
}

fn totals(d: &Derived, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
    let ((down, _), (up, _)) = colors(palette);
    let cell = |label: &'static str, (rx, tx): (SharedString, SharedString)| {
        let figure = |name: &'static str, c: Color, tc: Color, v: SharedString| {
            div()
                .row()
                .items_center()
                .gap(px(RATE_ICON_GAP_PX))
                .child(icon(name, RATE_ICON_PX, c))
                .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::BOLD).text_color(tc.hsla()).child(v))
        };
        div()
            .flex_1()
            .min_w(px(0.0))
            .h(px(TOTALS_H))
            .rounded(px(crate::style::radius(CARD_RADIUS)))
            .bg(palette.surface_container_low.hsla())
            .px(px(tokens::MD))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(STAT_GAP))
            .child(
                div()
                    .font_family(mono.clone())
                    .text_size(px(text::CAPTION))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.on_surface_variant.hsla())
                    .child(t(label).to_uppercase()),
            )
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(tokens::MD))
                    .font_features(tabular_nums())
                    .child(figure("arrow-down", down, palette.on_surface, rx))
                    .child(figure("arrow-up", up, palette.on_surface_variant, tx)),
            )
    };
    div()
        .flex()
        .gap(px(tokens::SM))
        .child(cell(t("This session"), d.session.clone()))
        .child(cell(t("Since the link came up"), d.boot.clone()))
        .into_any_element()
}

/// Log position of a rate on the gauge (`0..=1`).
fn gauge_fraction(bps: f64) -> f32 {
    if bps <= GAUGE_MIN_BPS {
        return (bps / GAUGE_MIN_BPS * GAUGE_FLOOR_FRAC).clamp(0.0, GAUGE_FLOOR_FRAC) as f32;
    }
    ((bps / GAUGE_MIN_BPS).ln() / (GAUGE_MAX_BPS / GAUGE_MIN_BPS).ln()).clamp(0.0, 1.0) as f32
}

/// A 270° arc of dots lit up to `frac`, the head dot glowing.
fn gauge(frac: f32, inner: AnyElement, palette: &MandaraPalette) -> AnyElement {
    let ((from, _), (to, _)) = colors(palette);
    let track = palette.on_surface.with_alpha(super::panel_fx::alpha(GAUGE_TRACK_ALPHA, palette));
    let half = GAUGE_D / 2.0;
    let r = half - GAUGE_DOT_PX * GAUGE_DOT_INSET;
    let steps = (GAUGE_DOTS - 1) as f32;
    let lit = (frac.clamp(0.0, 1.0) * steps).round() as usize;
    let start = std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * (1.0 - GAUGE_SWEEP) / 2.0;
    let dots = (0..GAUGE_DOTS).map(move |i| {
        let a = start + std::f32::consts::TAU * GAUGE_SWEEP * i as f32 / steps;
        let on = frac > 0.0 && i <= lit;
        let head = on && i == lit;
        let d = if head { GAUGE_DOT_PX * 2.0 } else { GAUGE_DOT_PX };
        let c = if on { from.mix(to, i as f32 / GAUGE_DOTS as f32) } else { track };
        div()
            .absolute()
            .left(px(half + r * a.cos() - d / 2.0))
            .top(px(half + r * a.sin() - d / 2.0))
            .size(px(d))
            .rounded_full()
            .bg(c.hsla())
            .when(head, |el| el.shadow(vec![glow(c.with_alpha(GAUGE_HEAD_GLOW.0), GAUGE_HEAD_GLOW.1, 1.0, 0.0)]))
    });
    div()
        .relative()
        .size(px(GAUGE_D))
        .flex_none()
        .children(dots)
        .child(div().absolute().top_0().left_0().size_full().flex().flex_col().items_center().justify_center().child(inner))
        .into_any_element()
}

fn speed_card(l: &mut Live, unit: Unit, mb: u64, palette: &MandaraPalette, display: SharedString, visible: bool, window: &mut Window) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let (target, key, _running) = match &l.test {
        SpeedTest::Idle => (0.0, TestKey::Idle, false),
        SpeedTest::Running(p) => (p.rate(), TestKey::Running(p.bytes.load(Ordering::Relaxed), p.expected.load(Ordering::Relaxed)), true),
        SpeedTest::Done(r) => (r.rate, TestKey::Done(r.bytes, r.seconds.to_bits()), false),
        SpeedTest::Failed(_) => (0.0, TestKey::Failed, false),
    };
    let test = l.test.clone();
    let status = l.test_status.get(key.clone(), |_| match &test {
        SpeedTest::Idle => t("Download speed test").to_string(),
        SpeedTest::Running(p) => tf("Testing… {percent}%", &[("percent", &format!("{:.0}", p.fraction() * PERCENT))]),
        SpeedTest::Done(_) => t("Download speed").to_string(),
        SpeedTest::Failed(_) => t("Speed test failed").to_string(),
    });
    let detail = l.test_detail.get(key, |k| match (&test, k) {
        (SpeedTest::Running(_), TestKey::Running(done, total)) => tf("{done} of {total}", &[("done", &ns::format_amount(*done)), ("total", &ns::format_amount(*total))]),
        (SpeedTest::Done(r), _) => tf(
            "{size} in {secs} s · first byte {ms} ms",
            &[("size", &ns::format_amount(r.bytes)), ("secs", &format!("{:.1}", r.seconds)), ("ms", &format!("{:.0}", r.first_byte_ms))],
        ),
        (SpeedTest::Failed(e), _) => e.clone(),
        _ => tf("Downloads {size} from speed.cloudflare.com", &[("size", &ns::format_amount(mb.saturating_mul(BYTES_PER_MB)))]),
    });
    let (spring, clock) = (&mut l.gauge.0, &mut l.gauge.1);
    spring.set_target(gauge_fraction(target));
    let dt = clock.tick(Instant::now());
    if spring.step(dt) && visible {
        window.request_animation_frame();
    } else {
        clock.idle();
    }
    let frac = spring.value();
    let (v, u) = ns::format_rate(target, unit);
    let has_value = target > 0.0;
    let inner = div()
        .flex()
        .flex_col()
        .items_center()
        .font_family(display)
        .font_features(tabular_nums())
        .child(div().text_size(px(GAUGE_VALUE_PX)).line_height(px(GAUGE_VALUE_LINE_PX)).font_weight(FontWeight::MEDIUM).child(if has_value { v } else { "–".into() }))
        .child(tight(div().text_size(px(GAUGE_UNIT_PX)).text_color(palette.on_surface_variant.hsla())).child(u))
        .into_any_element();
    let failed = matches!(l.test, SpeedTest::Failed(_));
    let (status_icon, status_tint) = match &test {
        SpeedTest::Idle => ("arrow-down", accent),
        SpeedTest::Running(_) => ("gauge", accent),
        SpeedTest::Done(_) => ("check", readable(palette.success_emerald, palette)),
        SpeedTest::Failed(_) => ("alert", readable(palette.urgent_coral, palette)),
    };
    tonal_card(palette.surface_container_low, palette)
        .h(px(TEST_H))
        .px(px(tokens::LG))
        .py(px(TEST_PAD_Y_PX))
        .row()
        .items_center()
        .gap(px(TEST_GAP_PX))
        .child(gauge(frac, inner, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(tokens::XS))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(ROW_GAP_PX))
                        .child(icon(status_icon, SMALL_ICON_PX, status_tint))
                        .child(div().text_size(px(text::BODY)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(status)),
                )
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .font_features(tabular_nums())
                        .text_color(if failed { readable(palette.urgent_coral, palette).hsla() } else { palette.on_surface_variant.hsla() })
                        .child(detail),
                ),
        )
        .into_any_element()
}

/// The panel's exact height: padding plus every block and the gaps between
/// them (GPUI heights here are content-box, so each block is accounted).
fn panel_height(ifaces: usize, giant_h: f32, strip_h: Option<f32>) -> f32 {
    let rows = ifaces.max(1) as f32;
    let ifaces_h = EYEBROW_H_PX + SECTION_GAP_PX + rows * ROW_H + (rows - 1.0) * LIST_GAP;
    let strip = strip_h.map_or(0.0, |h| GAP + h);
    PAD * 2.0 + HEADER_H + GAP + giant_h + strip + GAP + HISTORY_H + GAP + ifaces_h + GAP + TOTALS_H + GAP + TEST_H + GAP + FOOTER_H
}

struct View {
    p: PanelCx,
    size_cell: Rc<Cell<gpui::Size<Pixels>>>,
    flash: Flash,
}

impl View {
    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        let visible = self.p.progress() > 0.0;
        let l = live();
        if visible {
            l.borrow_mut().panel_seen = Some(Instant::now());
            keep_sampling(&l, window, cx);
            ensure_public_ip(cx);
            if matches!(l.borrow().test, SpeedTest::Running(_)) {
                redraw_in(TEST_FRAME, window, cx);
            }
        }
        let cfg = crate::state::config(cx).read(cx).snapshot();
        let unit = unit(&cfg);
        let mb = test_megabytes(&cfg);
        let display = fonts(cx).display;
        let mono = fonts(cx).mono;
        let mut lb = l.borrow_mut();
        derive(&mut lb, unit);
        let test = speed_card(&mut lb, unit, mb, palette, display.clone(), visible, window);
        let test_running = matches!(lb.test, SpeedTest::Running(_));
        let test_idle = matches!(lb.test, SpeedTest::Idle);
        let measured = lb.last.is_some();
        let iface_hint = lb.iface_hint;
        let long = lb.long_window;
        let samples = chart_samples(lb.history.as_ref(), long);
        let public_ip = lb.public_ip.clone();
        let (total_rx, total_tx) = lb.total;
        let Some(d) = lb.derived.as_ref() else { return div().into_any_element() };

        // The giant word: the current link (its interface → its kind).
        let primary = d.ifaces.iter().find(|r| r.kind.counts_toward_total()).or_else(|| d.ifaces.first());
        let (word, right): (SharedString, String) = match d.state {
            LinkState::Disconnected => (t("No link").into(), "—".into()),
            LinkState::Measuring => (t("Measuring").into(), "—".into()),
            _ => (
                primary.map_or_else(|| t("Network").into(), |r| SharedString::from(r.name.clone())),
                primary.map_or_else(String::new, |r| link_label(r.kind).to_string()),
            ),
        };
        let fig = (!d.ifaces.is_empty()).then(|| tf("{count} interfaces", &[("count", &d.ifaces.len())]).to_uppercase());
        let (giant, giant_h) = giant_block(d.state, &word, &right, fig, palette, &mono);
        let strip = (d.state != LinkState::Disconnected).then(|| {
            let peaks = if long { d.peak_long } else { d.peak_short };
            strip_el(d.state == LinkState::Measuring, total_rx, total_tx, peaks.0, peaks.1, unit, palette, &mono)
        });
        // Rows are reserved for every listed interface from the first
        // counter read, so the panel never grows once rates arrive.
        let rows = d.ifaces.len().max(iface_hint);
        let h = panel_height(rows, giant_h, strip.as_ref().map(|(_, sh)| *sh));
        if (f32::from(self.size_cell.get().height) - h).abs() > SIZE_EPSILON_PX {
            self.size_cell.set(size(px(PANEL_W), px(h)));
        }

        let head = panel_header(d.state, d.kind, d.subtitle.clone(), ip_chip(&public_ip, palette, &mono, self.flash.clone()), palette, &mono);

        let (dc, uc) = colors(palette);
        let set_window = |long: bool| -> Rc<dyn Fn(&mut Window, &mut App)> {
            Rc::new(move |_, cx| {
                {
                    let l = live();
                    let mut lb = l.borrow_mut();
                    lb.long_window = long;
                    lb.generation += 1;
                }
                notify_views(cx);
            })
        };
        let window_toggle = segmented(
            "ns-window",
            vec![
                Segment { label: "60 s".into(), icon: None, active: !long, on_click: set_window(false) },
                Segment { label: "10 min".into(), icon: None, active: long, on_click: set_window(true) },
            ],
            palette,
        );
        let legend = |c: Color, s: &'static str| div().row().items_center().gap(px(LEGEND_GAP_PX)).child(div().size(px(LEGEND_DOT_PX)).rounded_full().bg(c.hsla())).child(tight(caption(s, palette)));
        let chart_el: AnyElement = if let Some(samples) = samples.filter(|samples| !samples.is_empty()) {
            mirrored_chart(samples, d.capacity, d.gpeak, palette)
        } else {
            let empty_text = if d.state == LinkState::Disconnected {
                t("No active connection")
            } else if long {
                t("Collecting 10-second averages…")
            } else {
                t("Measuring…")
            };
            div()
                .h(px(CHART_H))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(text::BODY_S))
                .text_color(palette.on_surface_variant.hsla())
                .child(empty_text)
                .into_any_element()
        };
        let history = div()
            .flex()
            .flex_col()
            .gap(px(SECTION_GAP_PX))
            .child(eyebrow_row(t("History").into(), None, &mono, palette))
            .child(
                tonal_card(palette.surface_container_low, palette)
                    .p(px(CHART_CARD_PAD_PX))
                    .flex()
                    .flex_col()
                    .gap(px(tokens::SM))
                    .child(
                        div()
                            .h(px(CONTROL_H))
                            .row()
                            .items_center()
                            .gap(px(tokens::MD))
                            .child(legend(dc.0, t("Download")))
                            .child(legend(uc.0, t("Upload")))
                            .child(div().flex_1())
                            .child(div().w(px(WINDOW_TOGGLE_W_PX)).child(window_toggle)),
                    )
                    .child(chart_el),
            );

        let iface_rows: Vec<AnyElement> = if d.ifaces.is_empty() {
            let none = measured && iface_hint == 0;
            vec![
                div()
                    .h(px(ROW_H))
                    .px(px(ROW_PAD_X_PX))
                    .rounded_full()
                    .row()
                    .items_center()
                    .gap(px(ROW_INNER_GAP_PX))
                    .bg(palette.surface_container_low.hsla())
                    .child(shape_badge(if none { "wifi-off" } else { "gauge" }, BADGE_PX, BADGE_ETHERNET, TURN_TUNNEL, palette))
                    .child(
                        div()
                            .text_size(px(text::BODY_S))
                            .text_color(palette.on_surface_variant.hsla())
                            .child(if none { t("No network interfaces with traffic") } else { t("Measuring…") }),
                    )
                    .into_any_element(),
            ]
        } else {
            d.ifaces.iter().zip(&d.iface_text).map(|(r, txt)| iface_row(r, txt, palette)).collect()
        };
        let ifaces_block = div()
            .flex()
            .flex_col()
            .gap(px(SECTION_GAP_PX))
            .child(eyebrow_row(t("INTERFACES").into(), d.virtuals.as_ref().map(|v| v.to_uppercase()), &mono, palette))
            .child(div().flex().flex_col().gap(px(LIST_GAP)).children(iface_rows));

        let totals_el = totals(d, palette, &mono);
        let hint = footer_hint(d.state, &public_ip, sample_every(cx).as_secs());
        let foot = div()
            .h(px(FOOTER_H))
            .row()
            .items_center()
            .gap(px(tokens::MD))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .font_family(mono.clone())
                    .text_size(px(text::CAPTION))
                    .text_color(palette.on_surface_variant.hsla())
                    .child(hint),
            )
            .child(test_footer_button(test_running, test_idle, palette));

        drop(lb);
        let p = &self.p;
        let mut blocks: Vec<AnyElement> = vec![head, giant];
        if let Some((strip_el, _)) = strip {
            blocks.push(strip_el);
        }
        blocks.push(history.into_any_element());
        blocks.push(ifaces_block.into_any_element());
        blocks.push(totals_el);
        blocks.push(test);
        blocks.push(foot.into_any_element());
        let flash = self.flash.current(window, cx);
        div()
            .relative()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .children(blocks.into_iter().enumerate().map(|(i, b)| reveal(p, i, b)))
            .when_some(flash, |el, (ok, msg)| el.child(toast(ok, msg, PAD, palette)))
            .into_any_element()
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

/// The giant word's size for its texts, and whether a long word truncates
/// inside its flex share (interface names run long).
fn giant_px(word: &str, right: &str) -> (f32, bool) {
    let chars = word.chars().count() + right.chars().count() + 4;
    let inner_w = PANEL_W - PAD * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let long = chars as f32 * GIANT_MIN_PX * GIANT_CHAR_W > inner_w;
    (size_px, long)
}

/// The giant word: the current link (its interface → its kind, or the state
/// while there is none), with the state consequence and caps word in the
/// sub-row. Returns the element and its exact height.
fn giant_block(state: LinkState, word: &str, right: &str, fig: Option<String>, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let (size_px, long) = giant_px(word, right);
    let giant_h = size_px * GIANT_LEADING;
    let accent = readable(palette.primary, palette);
    let (sub_left, caps, tick_color): (SharedString, String, Color) = match state {
        LinkState::Active => (t("Traffic flowing").into(), t("Connected").to_uppercase(), accent),
        LinkState::Idle => (t("Link up · nothing moving this second").into(), t("Idle").to_uppercase(), palette.on_surface_variant),
        LinkState::Measuring => (t("Waiting for the first sample").into(), t("Measuring").to_uppercase(), palette.on_surface_variant),
        LinkState::Disconnected => (t("No active connection").into(), t("No link").to_uppercase(), readable(palette.warning_amber, palette)),
    };
    let word_el = if long {
        div().flex_1().min_w(px(0.0)).truncate().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(word.to_string())
    } else {
        div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(word.to_string())
    };
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(t("Current link").into(), fig, mono, palette))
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
                .child(div().flex_none().whitespace_nowrap().text_color(accent.hsla()).child(ltr_isolate(right))),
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
                        .min_w(px(0.0))
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(tick_el(tick_color))
                        .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(sub_left)),
                )
                .child(
                    div()
                        .flex_none()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(caps),
                ),
        );
    let hgt = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + giant_h + SUBROW_GAP_PX + SUBROW_H_PX;
    (el.into_any_element(), hgt)
}

/// The primary strip: the live download rate, its upload pill and the peak
/// figure at the side, over the primary fill with the shape bleeding off
/// the top-right corner clear of the figure. Returns the element and its
/// exact height; a wide peak line drops the pill under the figure.
fn strip_el(measuring: bool, down_bps: f64, up_bps: f64, peak_down_bps: f64, peak_up_bps: f64, unit: Unit, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let fill = palette.primary;
    let ink = palette.on_primary;
    let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
    let (big_text, pill_text) = if measuring {
        ("—".to_string(), "↑ —".to_string())
    } else {
        (rate_text(down_bps, unit), ltr_isolate(&format!("↑ {}", rate_text(up_bps, unit))))
    };
    let (peak_num, peak_unit) = ns::format_rate(peak_down_bps, unit);
    let inner_w = PANEL_W - PAD * 2.0 - STRIP_PAD_PX * 2.0;
    let wrapped = STRIP_BIG_FIXED_W_PX + tokens::MD + STRIP_PILL_MAX_W_PX + STRIP_SIDE_EST_W > inner_w;
    let pill = div()
        .min_w(px(0.0))
        .overflow_hidden()
        .rounded_full()
        .bg(palette.on_primary.hsla())
        .px(px(STRIP_PILL_PAD_X_PX))
        .py(px(tokens::SM))
        .child(div().min_w(px(0.0)).truncate().text_size(px(STRIP_PILL_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.primary.hsla()).child(pill_text));
    let big_el = div()
        .flex_none()
        .w(px(STRIP_BIG_FIXED_W_PX))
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
        .child(t("Down now").to_uppercase());
    let main_h = if wrapped { STRIP_MAIN_WRAPPED_H_PX } else { STRIP_MAIN_H_PX };
    let (bigrow_children, pill_row): (Vec<AnyElement>, Option<AnyElement>) = if wrapped {
        (
            vec![big_el.into_any_element()],
            Some(
                div()
                    .mt(px(STRIP_PILL_GAP_PX))
                    .h(px(STRIP_PILL_ROW_H_PX))
                    .flex_none()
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
            .h(px(STRIP_BIG_ROW_H_PX))
            .flex_none()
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
    let side_sub = if measuring {
        t("Last 60 s").to_uppercase()
    } else {
        format!("{} · ↑ {}", peak_unit, rate_text(peak_up_bps, unit)).to_uppercase()
    };
    let side_el = div()
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .child(
            div()
                .h(px(STRIP_EYEBROW_H_PX))
                .flex_none()
                .font_family(mono.clone())
                .text_size(px(STRIP_SIDE_SUB_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(on_tint.hsla())
                .whitespace_nowrap()
                .child(t("Peak down").to_uppercase()),
        )
        .child(
            div()
                .mt(px(STRIP_EYEBROW_GAP_PX))
                .flex_none()
                .font_family(UNBOUNDED)
                .text_size(px(STRIP_SIDE_PX))
                .line_height(px(STRIP_SIDE_PX))
                .font_weight(FontWeight::BLACK)
                .font_features(tabular_nums())
                .text_color(ink.hsla())
                .child(ltr_isolate(if measuring { "—" } else { &peak_num })),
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
                .child(side_sub),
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

/// The panel header: the arch shape badge with the state glyph, the mono
/// eyebrow and the one link sentence, and the public address chip.
fn panel_header(state: LinkState, kind: Option<LinkKind>, subtitle: SharedString, trailing: AnyElement, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(shape_badge(state_icon(state, kind), HEADER_BADGE_PX, BADGE_APP, HEADER_TURN, palette))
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
                        .child(t("Network speed").to_uppercase()),
                )
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).whitespace_nowrap().truncate().child(subtitle)),
        )
        .child(trailing)
        .into_any_element()
}

/// The public address as a header pill: copying on click once looked up,
/// muted while loading, amber when the lookup failed.
fn ip_chip(public_ip: &PublicIp, palette: &MandaraPalette, mono: &SharedString, flash: Flash) -> AnyElement {
    let (tint, label): (Color, SharedString) = match public_ip {
        PublicIp::Done(ip, _) => (readable(palette.primary, palette), ip.to_string().into()),
        PublicIp::Failed(..) => (readable(palette.warning_amber, palette), t("Public IP unavailable").into()),
        PublicIp::Loading | PublicIp::Idle => (palette.on_surface_variant, t("Public IP…").into()),
    };
    let pill = div()
        .h(px(IP_CHIP_H))
        .max_w(px(IP_CHIP_MAX_W))
        .flex_none()
        .px(px(IP_CHIP_PAD_X))
        .rounded_full()
        .bg(palette.surface_container_high.hsla())
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .font_features(tabular_nums())
        .child(icon("globe", SMALL_ICON_PX, tint))
        .child(
            div()
                .min_w(px(0.0))
                .truncate()
                .font_family(mono.clone())
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::BOLD)
                .text_color(tint.hsla())
                .child(label),
        );
    match public_ip {
        PublicIp::Done(ip, _) => {
            let ip_text = ip.to_string();
            pill.id("ns-public-ip")
                .cursor_pointer()
                .hover(move |s| s.bg(palette.surface_container_high.with_lightness((palette.surface_container_high.lightness() + FOOTER_HOVER_LIFT).min(1.0)).hsla()))
                .on_click(move |_, _, cx| {
                    match mandara_services::clipboard::serve(ip_text.clone().into_bytes(), None) {
                        Ok(()) => flash.show(true, t("Public IP copied")),
                        Err(e) => flash.show(false, e),
                    }
                    notify_views(cx);
                })
                .into_any_element()
        }
        _ => pill.into_any_element(),
    }
}

/// The footer's hint: copying the public address when there is one,
/// otherwise what the panel is doing instead. `interval_s` is the sampling
/// cadence in seconds.
fn footer_hint(state: LinkState, public_ip: &PublicIp, interval_s: u64) -> SharedString {
    match public_ip {
        PublicIp::Done(..) => t("Click the public address to copy it").into(),
        _ if state == LinkState::Disconnected => t("No interfaces to measure right now").into(),
        _ => tf("Rates sample every {count} s while this panel is open", &[("count", &interval_s)]).into(),
    }
}

/// The footer's speed-test action: the one filled primary pill at rest,
/// a tonal Cancel while a test runs.
fn test_footer_button(running: bool, idle: bool, palette: &MandaraPalette) -> gpui::Stateful<Div> {
    if running {
        let hover = palette.surface_container_high.with_lightness((palette.surface_container_high.lightness() + FOOTER_HOVER_LIFT).min(1.0));
        div()
            .id("ns-cancel")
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
            .child(icon("close", SMALL_ICON_PX, palette.on_surface))
            .child(div().text_size(px(FOOTER_BTN_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("Cancel")))
            .on_click(|_, _, _| cancel_test())
    } else {
        let hover = palette.primary.with_lightness((palette.primary.lightness() + FOOTER_HOVER_LIFT).min(1.0));
        let label = if idle { t("Run test") } else { t("Run again") };
        div()
            .id("ns-run")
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
            .child(icon("gauge", SMALL_ICON_PX, palette.on_primary))
            .child(div().text_size(px(FOOTER_BTN_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_primary.hsla()).child(label))
            .on_click(|_, _, cx| {
                start_test(cx);
                notify_views(cx);
            })
    }
}

fn pending<T: serde::Serialize + Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Output {
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("mandara-net-speed-cmd".into()).spawn(move || {
        let _ = tx.send_blocking(work().map(|v| serde_json::to_string(&v).unwrap_or_default()));
    });
    Output::Pending(rx)
}

/// `net-speed status`: the live rates when fresh, otherwise two quick
/// samples [`PROBE`] apart taken on a worker thread (never on the UI one).
fn status_output() -> Output {
    let l = live();
    let recent = {
        let lb = l.borrow();
        (lb.last.as_ref().is_some_and(|s| s.at.elapsed() < lb.every * 2) && !lb.rates.is_empty()).then(|| lb.rates.clone())
    };
    let report = |rates: Vec<IfaceRate>| {
        let (rx, tx) = ns::total(&rates);
        json!({ "download_bps": rx, "upload_bps": tx, "interfaces": rates })
    };
    match recent {
        Some(rates) => Output::Value(report(rates)),
        None => pending(move || {
            let a = Sample::now();
            std::thread::sleep(PROBE);
            Ok(report(ns::rates(&a, &Sample::now(), LinkKind::classify)))
        }),
    }
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Network speed"), tk("Live upload and download rates, public IP and a speed test"), Some(Zone::Right)).opt_in(), |window, cx, panel_cx| {
        let bar = fn_view(None, bar_view, window, cx);
        // Open at the interface count last sampled, when there is one.
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(panel_height(live().borrow().iface_hint.max(1), GIANT_EST_H, Some(STRIP_EST_H))))));
        // Learn how many interfaces the panel lists (off the UI thread) so
        // it opens at its final height.
        {
            let (task, size_cell) = (cx.background_executor().spawn(async { iface_hint(&Sample::now()) }), size_cell.clone());
            cx.spawn(async move |_| {
                let hint = task.await;
                let l = live();
                let mut lb = l.borrow_mut();
                if lb.last.is_none() {
                    lb.iface_hint = hint;
                    size_cell.set(size(px(PANEL_W), px(panel_height(hint, GIANT_EST_H, Some(STRIP_EST_H)))));
                }
            })
            .detach();
        }
        let view = View { p: panel_cx.clone(), size_cell: size_cell.clone(), flash: Flash::default() };
        let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
        PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view: panel, size: size_cell }), ..PluginInstance::empty() }
    });
    r.command(ID, CommandSpec::new_output("net-speed status", tk("Current download / upload rates (bytes per second) and per-interface figures"), |_, _| Ok(status_output())));
    r.command(
        ID,
        CommandSpec::new_output("net-speed addresses", tk("Local IP addresses by interface"), |_, _| Ok(pending(|| Ok(json!(ns::addresses_by_iface(&ns::local_addresses())))))),
    );
    r.command(
        ID,
        CommandSpec::new_output("net-speed public-ip", tk("Look up the public IP address (one request to the configured endpoint)"), |_, cx| {
            let url = endpoint(&crate::state::config(cx).read(cx).snapshot());
            Ok(pending(move || ns::public_ip(&url).map(|ip| json!({ "ip": ip.to_string(), "endpoint": url }))))
        }),
    );
    r.command(
        ID,
        CommandSpec::new_output("net-speed test", tk("Run a download speed test against speed.cloudflare.com"), |a, cx| {
            let mb = match a.get(0) {
                Some(_) => u64::try_from(a.int(0)?).unwrap_or(1).clamp(1, ns::MAX_TEST_MEGABYTES),
                None => test_megabytes(&crate::state::config(cx).read(cx).snapshot()),
            };
            Ok(pending(move || {
                ns::speed_test(mb, Arc::new(SpeedProgress::default())).map(|r| {
                    json!({ "bytes": r.bytes, "seconds": r.seconds, "download_bps": r.rate, "mbit_per_s": r.rate * BITS_PER_BYTE / BITS_PER_MBIT, "first_byte_ms": r.first_byte_ms })
                })
            }))
        })
        .arg(ArgSpec::optional("megabytes", ArgKind::Integer, tk("download size in MB (default from settings)")))
        .example("net-speed test 10"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Borrowed settings retain unit parsing and trimmed endpoint fallback behavior.
    #[test]
    fn borrowed_string_settings_preserve_unit_and_endpoint_policy() {
        let mut config = ShellConfig::default();
        assert_eq!(unit(&config), Unit::Bytes);
        assert_eq!(endpoint(&config), ns::DEFAULT_PUBLIC_IP_URL);
        let settings = config.plugins.settings.entry(ID.into()).or_default();
        settings.insert("unit".into(), toml::Value::String("BiTs".into()));
        settings.insert("public_ip_url".into(), toml::Value::String("  https://example.org/ip  ".into()));
        assert_eq!(unit(&config), Unit::Bits);
        assert_eq!(endpoint(&config), "https://example.org/ip");
        let settings = config.plugins.settings.get_mut(ID).unwrap();
        settings.insert("unit".into(), toml::Value::Boolean(true));
        settings.insert("public_ip_url".into(), toml::Value::String("  ".into()));
        assert_eq!(unit(&config), Unit::Bytes);
        assert_eq!(endpoint(&config), ns::DEFAULT_PUBLIC_IP_URL);
    }

    #[test]
    fn gauge_is_logarithmic_and_bounded() {
        assert_eq!(gauge_fraction(0.0), 0.0);
        assert!(gauge_fraction(GAUGE_MIN_BPS * 0.5) <= 0.04);
        assert!((gauge_fraction(GAUGE_MAX_BPS) - 1.0).abs() < 1e-6);
        assert_eq!(gauge_fraction(GAUGE_MAX_BPS * 10.0), 1.0);
        // 10× the minimum lands a third of the way on a 1000× scale.
        assert!((gauge_fraction(GAUGE_MIN_BPS * 10.0) - 1.0 / 3.0).abs() < 1e-3);
    }

    #[test]
    fn listing_prefers_physical_links_and_summarises_bridges() {
        let r = |name: &str, rx: f64| IfaceRate { name: name.into(), kind: LinkKind::from_name(name), rx, tx: 0.0, rx_total: 0, tx_total: 0 };
        let rates = vec![r("wg0", 500.0), r("docker0", 0.0), r("wlan0", 10.0), r("veth9", 3.0)];
        let names: Vec<&str> = listed(&rates).iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["wlan0", "wg0"]);
        assert_eq!(virtual_count(&rates), 2);
    }

    #[test]
    fn panel_grows_with_interfaces() {
        assert_eq!(panel_height(3, GIANT_EST_H, Some(STRIP_EST_H)) - panel_height(2, GIANT_EST_H, Some(STRIP_EST_H)), IFACE_H);
        assert_eq!(panel_height(0, GIANT_EST_H, Some(STRIP_EST_H)), panel_height(1, GIANT_EST_H, Some(STRIP_EST_H)));
    }

    #[test]
    fn panel_height_is_the_sum_of_its_blocks() {
        // PAD·2 + header + gap + giant + gap + strip + gap + history + gap
        // + interfaces (eyebrow, gap, one row) + gap + totals + gap + test
        // + gap + footer.
        let ifaces = EYEBROW_H_PX + SECTION_GAP_PX + ROW_H;
        let expected = PAD * 2.0 + HEADER_H + GAP + GIANT_EST_H + GAP + STRIP_EST_H + GAP + HISTORY_H + GAP + ifaces + GAP + TOTALS_H + GAP + TEST_H + GAP + FOOTER_H;
        assert_eq!(panel_height(1, GIANT_EST_H, Some(STRIP_EST_H)), expected);
        // Without the strip (disconnected) the panel loses its gap and height.
        assert_eq!(panel_height(1, GIANT_EST_H, None), expected - GAP - STRIP_EST_H);
    }
}
