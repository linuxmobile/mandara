//! Power: battery, charge history and power-profiles-daemon switcher.
//!
//! The bar chip is the battery (level + charging bolt, tabular percent) on
//! machines that have one, otherwise the active profile's glyph tinted with
//! its accent; right-click cycles the profile. While the battery charges the
//! chip breathes gently (`power.charging_pulse`, never with reduced motion);
//! while it is critical it pulses coral (`power.critical_pulse`).
//!
//! The panel has two styles (`power.panel_style`). **Classic**, the
//! default, is drawn by [`classic`]: profile cards first, then a battery
//! card with a dotted ring, stats and charge-history bars; it names no CPU
//! scaling driver. **Poster**, drawn here, leads with the charge as one
//! giant display figure (emerald while charging, coral when critical),
//! the estimate and the state under it, then a primary strip
//! spotlighting the active profile — its one-line hint in a pill, battery
//! health and capacity at the strip's side (coral when the battery is
//! critical, or its health worn). Below, the profiles that exist are
//! separated pill buttons, followed by the "performance degraded" reason
//! and the apps holding a profile, the charge history, the charge limit
//! (only when UPower can switch it) and peripheral batteries (mice,
//! keyboards, headsets); every fact is shown in exactly one seat, the
//! strip's spotlight of the selected profile being the poster's one
//! deliberate duplication. Technical readouts — rate, energy, voltage,
//! cycles, temperature, the profile and CPU scaling drivers, a
//! firmware-set charge limit — sit in a collapsed *Details* fold. A
//! desktop without a battery gets a "No battery" giant instead. A config
//! written for the former Modern style (`"modern"`) reads as Poster.
//!
//! One actor is shared by every bar instance (thread-local `Weak`); it
//! follows `PropertiesChanged` from both daemons and stops when the last
//! chip or panel is dropped. History is fetched only while the panel is
//! open. Commands: `power status|profile|cycle|battery|history|charge-limit`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash as _, Hasher as _};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, fill, point, prelude::FluentBuilder as _, px, size,
};
use mandara_core::{ToGpui, oklab_gradient};
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry};
use mandara_services::power::{self, ChargeState, DeviceKind, HistoryPoint, PowerCommand, PowerDevice, PowerService, PowerState, Profiles};
use mandara_config::power::PowerPanelStyle;
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::fn_view;
use super::panel_fx::{
    ANGLE_DOWN_DEG, BADGE_APP, BADGE_MEMORY, BadgeFit, EXPIRY_MARGIN, PARTNER_HUE_DEG, PERCENT_STEP, PanelShape, SECTION_H_PX, SMALL_ICON_PX,
    ViewSet, WASH_FAINT, alpha, empty_state, glow, meter, named_id, partner, percent_text, readable, redraw_in, rim, section, shape_badge,
    switch, wash,
};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{reveal, text, tokens};

mod classic;

pub const ID: &str = "power";

/// Defaults for `plugins.settings.power.*`.
const DEFAULT_SHOW_PERIPHERALS: bool = true;
const DEFAULT_HISTORY_HOURS: i64 = 12;
const HISTORY_HOURS_RANGE: (i64, i64) = (1, 48);

/// Panel width of the Poster and the Classic style (three profile pills
/// side by side need the room; so do the Classic profile cards).
const POSTER_W: f32 = 500.0;
const CLASSIC_W: f32 = 468.0;
const PAD: f32 = 14.0;
const GAP: f32 = tokens::MD;
const SECTION_H: f32 = SECTION_H_PX;
const SECTION_GAP: f32 = tokens::SM;
const HOLD_H: f32 = 34.0;
const NOTICE_H: f32 = 34.0;
const ERROR_H: f32 = 74.0;
const PERIPHERAL_H: f32 = 52.0;
const LOADING_H: f32 = 180.0;
/// UPower history resolution (samples requested).
const HISTORY_RESOLUTION: u32 = 240;
/// History is re-read this often while the panel is open.
const HISTORY_REFRESH: Duration = Duration::from_secs(60);
/// The charge (percent) below which a discharging battery reads as low:
/// the battery alert's threshold (`power.low_percent`), so the chip turns
/// amber exactly when the "Battery low" warning fires.
fn low_percent(cx: &App) -> f64 {
    f64::from(crate::state::config(cx).read(cx).get().power.low_percent)
}

/// The same for mice, keyboards and headsets (`power.peripheral_low_percent`).
fn peripheral_low_percent(cx: &App) -> f64 {
    f64::from(crate::state::config(cx).read(cx).get().power.peripheral_low_percent)
}
/// Health below this is called out.
const WORN_HEALTH: f64 = 0.8;
/// A "switching…" state without a reply is dropped after this.
const SWITCH_TIMEOUT: Duration = Duration::from_secs(30);
const TOAST_H: f32 = 36.0;
/// Live readouts (time estimates) tick at this cadence while open.
const TICK: Duration = Duration::from_secs(5);
const SECS_PER_MIN: i64 = 60;
const MINS_PER_HOUR: i64 = 60;
const SECS_PER_HOUR: u64 = 3600;
/// UPower reports charge in percent.
const PERCENT_FULL: f64 = 100.0;

//
// Tonal cards with generous radii, grouped rows without dividers, one
// strong tone (the header's glyph seat), and a hero per battery.

/// A glyph seat and the share of its side the glyph takes.
const SEAT_GLYPH_SHARE: f32 = 0.5;
const SEAT_RADIUS_SHARE: f32 = 0.36;
/// The header's glyph seat (inside the shared header height).
const HEADER_SEAT_PX: f32 = 36.0;
/// The header is a little taller than the shared one: a 36 px glyph seat
/// and two lines of expressive type need the room.
const POWER_HEADER_H: f32 = 44.0;

// The Poster: a giant charge figure, a primary strip, separated pills.
const POSTER_EYEBROW_H: f32 = 16.0;
const POSTER_GIANT_GAP_PX: f32 = tokens::SM;
/// The giant percent: figure size, its line, the raised percent's size
/// and drop, and the no-battery word's size and line.
const POSTER_GIANT_PX: f32 = 64.0;
const POSTER_GIANT_LINE_PX: f32 = 68.0;
const POSTER_GIANT_PCT_PX: f32 = 20.0;
const POSTER_GIANT_PCT_DROP_PX: f32 = 12.0;
const POSTER_WORD_PX: f32 = 40.0;
const POSTER_WORD_LINE_PX: f32 = 46.0;
/// The sub-row under the giant (the tick, the estimate, the state) and
/// the tick itself.
const POSTER_SUBROW_GAP_PX: f32 = tokens::SM;
const POSTER_SUBROW_H: f32 = 18.0;
const POSTER_TICK_W_PX: f32 = 26.0;
const POSTER_TICK_H_PX: f32 = 5.0;
/// A second battery's compact row, and the gap between profile pills.
const OTHER_BATTERY_H: f32 = 52.0;
const PROFILE_PILL_GAP_PX: f32 = 8.0;
/// Profile pill buttons: one horizontal row of separated pills spanning
/// the panel width, the selected pill's corners tightened, padding and
/// the marks at their right.
const PROFILE_PILL_H: f32 = 48.0;
const PROFILE_PILL_SELECTED_RADIUS_PX: f32 = 16.0;
const PROFILE_PILL_PAD_L_PX: f32 = 12.0;
const PROFILE_PILL_PAD_R_PX: f32 = 10.0;
const PROFILE_PILL_INNER_GAP_PX: f32 = 8.0;
/// The plain glyph at a pill's left (no shape badge: the icons share
/// one baseline, which badge-dwelling glyphs did not).
const PROFILE_PILL_ICON_PX: f32 = 19.0;
const PROFILE_MARK_PX: f32 = 14.0;
const PROFILE_PIN_PX: f32 = 13.0;
/// Hover lifts a pill's own fill by this lightness (never a new colour).
const PROFILE_PILL_HOVER_LIFT: f32 = 0.04;
/// The strip: Fetch's band at poster padding, its rows and side figure,
/// and the decorative shape bleeding off its top-right corner.
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_EYEBROW_H: f32 = 15.0;
const STRIP_EYEBROW_GAP_PX: f32 = 4.0;
const STRIP_BIG_PX: f32 = 30.0;
const STRIP_BIG_ROW_H: f32 = 36.0;
const STRIP_PILL_ROW_H: f32 = 34.0;
const STRIP_PILL_ROW_GAP_PX: f32 = tokens::SM;
const STRIP_MAIN_H: f32 = STRIP_EYEBROW_H + STRIP_EYEBROW_GAP_PX + STRIP_BIG_ROW_H + STRIP_PILL_ROW_GAP_PX + STRIP_PILL_ROW_H;
const STRIP_SIDE_BADGE_PX: f32 = 30.0;
const STRIP_SIDE_BIG_PX: f32 = 30.0;
const STRIP_SIDE_BIG_H: f32 = 38.0;
const STRIP_SIDE_SUB_H: f32 = 13.0;
const STRIP_SIDE_GAP_PX: f32 = 2.0;
const STRIP_SIDE_H: f32 = STRIP_SIDE_BADGE_PX + STRIP_SIDE_GAP_PX + STRIP_SIDE_BIG_H + STRIP_SIDE_GAP_PX + STRIP_SIDE_SUB_H;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
/// The critical strip's pastel: the urgent coral at strip lightness, and
/// the dark ink written on it (both at the coral's hue).
const STRIP_BAD_L: f32 = 0.8;
const STRIP_BAD_C: f32 = 0.09;
const STRIP_BAD_INK_L: f32 = 0.27;
const STRIP_BAD_INK_C: f32 = 0.05;
/// A worn health figure on the strip: this dark coral ink, legible on
/// either strip fill.
const HEALTH_WORN_INK_L: f32 = 0.38;
const HEALTH_WORN_INK_C: f32 = 0.12;
/// Pastel turns per profile and for health / peripherals (the accent's
/// hue turned, at the desktop stats cards' lightness).
const TURN_PROFILE_BALANCED: u32 = 0;
const TURN_HEALTH: u32 = 330;
const TURN_PERIPHERAL: u32 = 120;
const BADGE_COOKIE4: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 4, depth: 0.2 }, 0.52, 0.0);
/// The footer hint's line height.
const POSTER_FOOTER_H: f32 = 16.0;
/// The poster header's supporting line size.
const HEADER_TITLE_PX: f32 = 15.0;

/// The mains hero (a desktop with no battery) and its glyph seat.
const MAINS_H: f32 = 156.0;
const MAINS_SEAT_PX: f32 = 56.0;
/// Charge gauge: diameter and stroke.
const GAUGE_D: f32 = 172.0;
const GAUGE_STROKE: f32 = 12.0;
/// Distance between the arc's overlapping dots, as a share of the stroke
/// (small enough that the union reads as one smooth stroke).
const GAUGE_DOT_STEP: f32 = 0.18;
/// Below this charge the arc is a single dot (no zero-length sweep).
const GAUGE_MIN_FRAC: f32 = 0.005;
/// Head marker: diameter as a share of the stroke.
const GAUGE_HEAD: f32 = 0.42;
/// Track ring alpha `(dark, light)`.
const GAUGE_TRACK: (f32, f32) = (0.09, 0.08);
/// The inner disc sits this far inside the stroke.
const GAUGE_DISC_INSET_PX: f32 = 10.0;
/// Inner disc fill and its inset accent halo: alpha `(dark, light)`, blur.
const GAUGE_DISC_FILL: (f32, f32) = (0.025, 0.03);
const GAUGE_DISC_HALO: (f32, f32) = (0.16, 0.12);
const GAUGE_DISC_HALO_BLUR_PX: f32 = 26.0;
/// Charge history graph: plot height and axis labels.
const GRAPH_H: f32 = 56.0;
const AXIS_GAP: f32 = 6.0;
const AXIS_H: f32 = 14.0;
/// Samples the history is resampled to before drawing.
const GRAPH_SAMPLES: usize = 96;
/// Width of one area column (whole logical pixels keep columns seamless).
const GRAPH_COL_PX: f32 = 2.0;
/// Area fill alpha at the top of a full column, line width, the "now" dot
/// and its halo.
const GRAPH_AREA_ALPHA: f32 = 0.34;
const GRAPH_LINE_PX: f32 = 2.0;
const GRAPH_NOW_PX: f32 = 6.0;
const GRAPH_NOW_HALO_PX: f32 = 14.0;
const GRAPH_NOW_HALO_ALPHA: f32 = 0.22;
/// Faint well shown while the first history read runs.
const GRAPH_WELL_RADIUS_PX: f32 = 8.0;

// Notice / hold rows.
/// Rows are this much shorter than their slot.
const ROW_INSET_PX: f32 = 4.0;
const ROW_PAD_X_PX: f32 = 10.0;
const ROW_RADIUS_PX: f32 = 12.0;
const ROW_ICON_PX: f32 = 13.0;
const NOTICE_FILL: (f32, f32) = (0.12, 0.09);

// Info cards.
const INFO_PAD_X_PX: f32 = 14.0;
const INFO_CHIP_PX: f32 = 38.0;
const INFO_LINE_GAP_PX: f32 = 2.0;

// Charge limit card.
const LIMIT_H: f32 = 64.0;
const LIMIT_PAD_X_PX: f32 = 18.0;
const LIMIT_CHIP_PX: f32 = 36.0;
const LIMIT_BUSY_OPACITY: f32 = 0.6;

// Peripheral rows.
const PERIPH_PAD_X_PX: f32 = 10.0;
const PERIPH_GLYPH_BOX_PX: f32 = 34.0;
const PERIPH_METER_W_PX: f32 = 72.0;
const PERIPH_METER_H_PX: f32 = 5.0;
const PERIPH_VALUE_W_PX: f32 = 40.0;
const PERIPH_GAP_PX: f32 = 10.0;
/// Inner padding of the Classic peripherals card and the gap between
/// its rows; the Poster separates its rows by the wider gap.
const PERIPH_CARD_PAD_PX: f32 = 6.0;
const PERIPH_ROW_GAP_PX: f32 = 2.0;
const PERIPH_SEPARATED_GAP_PX: f32 = 8.0;

// Details fold.
const FOLD_H: f32 = 44.0;
const FOLD_PAD_X_PX: f32 = 12.0;
const FOLD_CHEVRON_PX: f32 = 14.0;
const FOLD_SEAT_PX: f32 = 28.0;
const FOLD_HOVER: (f32, f32) = (0.05, 0.04);
const DETAILS_PAD_PX: f32 = 12.0;
const DETAIL_GROUP_GAP: f32 = 14.0;
const DETAIL_EYEBROW_GAP_PX: f32 = tokens::SM;
/// A spec tile: padding, the mono label's line, the gap and the value's
/// line (its text size), for three-across rows of stat tiles.
const DETAIL_TILE_PAD_X_PX: f32 = 12.0;
const DETAIL_TILE_PAD_T_PX: f32 = 11.0;
const DETAIL_TILE_PAD_B_PX: f32 = 12.0;
const DETAIL_LABEL_H: f32 = 13.0;
const DETAIL_VALUE_PX: f32 = 18.0;
const DETAIL_VALUE_H: f32 = 24.0;
const DETAIL_VALUE_GAP_PX: f32 = 4.0;
const DETAIL_TILE_H: f32 = DETAIL_TILE_PAD_T_PX + DETAIL_LABEL_H + DETAIL_VALUE_GAP_PX + DETAIL_VALUE_H + DETAIL_TILE_PAD_B_PX;
const DETAIL_TILE_ROW_GAP_PX: f32 = 8.0;
/// A value longer than this takes a tile row of its own, full width,
/// rather than ellipsis-truncating into a third of one.
const DETAIL_TILE_LONG_CHARS: usize = 24;

// Toast.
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

// Bar chip.
const CHIP_GAP_PX: f32 = 5.0;
const CHIP_BOLT_PX: f32 = 11.0;
const CHIP_GLYPH_PX: f32 = 15.0;
const CHIP_OUTLINE_ALPHA: f32 = 0.7;
/// Profile glyph alpha before / after the daemon answered.
const CHIP_IDLE_ALPHA: (f32, f32) = (0.7, 0.45);

/// Size changes smaller than this don't resize the panel.
const RESIZE_EPSILON_PX: f32 = 0.5;
/// Devices listed without a heap allocation per render.
const INLINE_BATTERIES: usize = 2;
const INLINE_PERIPHERALS: usize = 4;

/// A stable element id for a device path or profile (no per-frame `format!`).
fn hashed_id(prefix: &'static str, key: &str) -> ElementId {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut h);
    ElementId::NamedInteger(SharedString::new_static(prefix), h.finish())
}

struct Model {
    service: PowerService,
    state: PowerState,
    /// Profile being switched to (until the daemon reports it).
    switching: Option<(String, Instant)>,
    limit_busy: bool,
    /// (ok, message, shown at).
    status: Option<(bool, SharedString, Instant)>,
    /// Device path → (fetched at, span, samples).
    history: HashMap<String, (Instant, Duration, Vec<HistoryPoint>)>,
    history_in_flight: bool,
    /// Bumped when the panel closes and the history is freed; a fetch from
    /// an older epoch is dropped on arrival.
    history_epoch: u64,
    close_watch: Rc<Cell<bool>>,
    /// The *Details* fold is open (kept for the session).
    details_open: bool,
    /// The chip(s) and panel showing this model.
    views: ViewSet,
}

impl Model {
    /// Frees panel-only state (charge history samples, the toast) once
    /// the panel has closed; the chip only needs `state`.
    fn free_panel(&mut self) {
        self.history = HashMap::new();
        self.history_in_flight = false;
        self.history_epoch = self.history_epoch.wrapping_add(1);
        self.status = None;
    }
}

type Shared = Rc<RefCell<Model>>;

thread_local! {
    static SHARED: RefCell<Weak<RefCell<Model>>> = const { RefCell::new(Weak::new()) };
}

/// The shared model, starting the power actor on first use. It stops once
/// every chip and panel holding it is gone.
fn shared(cx: &mut App) -> Shared {
    if let Some(m) = SHARED.with(|s| s.borrow().upgrade()) {
        return m;
    }
    let service = power::spawn_power_service();
    let updates = service.updates.clone();
    let m = Rc::new(RefCell::new(Model {
        service,
        state: PowerState::default(),
        switching: None,
        limit_busy: false,
        status: None,
        history: HashMap::new(),
        history_in_flight: false,
        history_epoch: 0,
        close_watch: Rc::default(),
        details_open: false,
        views: ViewSet::default(),
    }));
    SHARED.with(|s| *s.borrow_mut() = Rc::downgrade(&m));
    let weak = Rc::downgrade(&m);
    cx.spawn(async move |cx| {
        while let Ok(state) = updates.recv().await {
            let Some(m) = weak.upgrade() else { break };
            let views = {
                let mut mb = m.borrow_mut();
                if mb.switching.as_ref().is_some_and(|(p, _)| state.profiles.as_ref().is_some_and(|ps| &ps.active == p)) {
                    mb.switching = None;
                }
                mb.state = state;
                mb.views.clone()
            };
            drop(m);
            views.notify_async(cx);
        }
    })
    .detach();
    m
}

fn show_peripherals(cx: &App) -> bool {
    crate::state::config(cx).read(cx).get().plugins.setting(ID, "show_peripherals", DEFAULT_SHOW_PERIPHERALS)
}

/// Hours → span, clamped to the supported range (so the cast is lossless).
fn hours_span(hours: i64) -> Duration {
    Duration::from_secs(hours.clamp(HISTORY_HOURS_RANGE.0, HISTORY_HOURS_RANGE.1).unsigned_abs() * SECS_PER_HOUR)
}

fn history_span(cx: &App) -> Duration {
    hours_span(crate::state::config(cx).read(cx).get().plugins.setting(ID, "history_hours", DEFAULT_HISTORY_HOURS))
}

fn set_profile(m: &Shared, name: String, cx: &mut App) {
    let (rx, views) = {
        let mut mb = m.borrow_mut();
        if mb.state.profiles.as_ref().is_some_and(|p| p.active == name) {
            return;
        }
        mb.switching = Some((name.clone(), Instant::now()));
        (mb.service.request(PowerCommand::SetProfile(name)), mb.views.clone())
    };
    views.notify(cx);
    let m = m.clone();
    cx.spawn(async move |cx| {
        let result = rx.recv().await.unwrap_or_else(|_| Err(t("The service did not reply").into()));
        let failed = {
            let mut mb = m.borrow_mut();
            match result {
                Err(e) => {
                    mb.switching = None;
                    mb.status = Some((false, e.into(), Instant::now()));
                    true
                }
                // Success shows once the daemon reports the new profile.
                Ok(_) => false,
            }
        };
        if failed {
            views.notify_async(cx);
        }
    })
    .detach();
}

fn set_limit(m: &Shared, device: String, enabled: bool, cx: &mut App) {
    let (rx, views) = {
        let mut mb = m.borrow_mut();
        mb.limit_busy = true;
        (mb.service.request(PowerCommand::SetChargeLimit { device, enabled }), mb.views.clone())
    };
    views.notify(cx);
    let m = m.clone();
    cx.spawn(async move |cx| {
        let result = rx.recv().await.unwrap_or_else(|_| Err(t("The service did not reply").into()));
        {
            let mut mb = m.borrow_mut();
            mb.limit_busy = false;
            mb.status = Some(match result {
                Ok(msg) => (true, msg.into(), Instant::now()),
                Err(e) => (false, e.into(), Instant::now()),
            });
        }
        views.notify_async(cx);
    })
    .detach();
}

/// Reads the charge history of every battery off-thread when it is due.
fn refresh_history(m: &Shared, span: Duration, cx: &mut App) {
    let (due, epoch): (Vec<String>, u64) = {
        let mb = m.borrow();
        if mb.history_in_flight {
            return;
        }
        let due = mb
            .state
            .batteries()
            .filter(|b| mb.history.get(&b.path).is_none_or(|(at, s, _)| at.elapsed() >= HISTORY_REFRESH || *s != span))
            .map(|b| b.path.clone())
            .collect();
        (due, mb.history_epoch)
    };
    if due.is_empty() {
        return;
    }
    m.borrow_mut().history_in_flight = true;
    let task = cx.background_executor().spawn(async move {
        due.into_iter()
            .map(|path| {
                let points = power::history(&path, "charge", span, HISTORY_RESOLUTION).unwrap_or_default();
                (path, points)
            })
            .collect::<Vec<_>>()
    });
    let m = m.clone();
    cx.spawn(async move |cx| {
        let results = task.await;
        let views = {
            let mut mb = m.borrow_mut();
            if mb.history_epoch != epoch {
                // The panel closed while this fetch ran: keep it freed.
                return;
            }
            mb.history_in_flight = false;
            for (path, points) in results {
                mb.history.insert(path, (Instant::now(), span, points));
            }
            // Forget batteries that went away (bounded by present devices).
            let present: Vec<String> = mb.state.batteries().map(|b| b.path.clone()).collect();
            mb.history.retain(|path, _| present.contains(path));
            mb.views.clone()
        };
        views.notify_async(cx);
    })
    .detach();
}

/// `2 h 05 min`, `45 min`, `< 1 min`.
fn duration_text(secs: i64) -> String {
    // Round up to whole minutes.
    let mins = (secs.max(0) + SECS_PER_MIN - 1) / SECS_PER_MIN;
    let (h, m) = (mins / MINS_PER_HOUR, mins % MINS_PER_HOUR);
    if h > 0 {
        tf("{h} h {m} min", &[("h", &h), ("m", &format!("{m:02}"))])
    } else if m > 0 {
        tf("{m} min", &[("m", &m)])
    } else {
        t("< 1 min").into()
    }
}

/// The state in one word, for the gauge's ring: a sentence there wraps and
/// crowds the figure ([`state_text`] is the long form, for prose).
fn state_short(d: &PowerDevice) -> String {
    match d.state {
        ChargeState::Charging => t("Charging").into(),
        ChargeState::Discharging => t("On battery").into(),
        ChargeState::FullyCharged => t("Full").into(),
        ChargeState::Empty => t("Empty").into(),
        ChargeState::PendingCharge => t("Not charging").into(),
        ChargeState::PendingDischarge => t("Waiting").into(),
        ChargeState::Unknown => t("Unknown").into(),
    }
}

fn state_text(d: &PowerDevice) -> String {
    match d.state {
        ChargeState::Charging => t("Charging").into(),
        ChargeState::Discharging => t("On battery").into(),
        ChargeState::FullyCharged => t("Fully charged").into(),
        ChargeState::Empty => t("Empty").into(),
        ChargeState::PendingCharge => t("Plugged in, not charging").into(),
        ChargeState::PendingDischarge => t("Waiting to discharge").into(),
        ChargeState::Unknown => t("Unknown state").into(),
    }
}

/// `Full in 1 h 20 min` / `3 h 10 min left` (empty when unknown).
fn estimate_text(d: &PowerDevice) -> Option<String> {
    let secs = d.time_left()?;
    let span = duration_text(secs);
    Some(if d.state.is_charging() { tf("Full in {time}", &[("time", &span)]) } else { tf("{time} left", &[("time", &span)]) })
}

/// The line under the gauge: the estimate, "Estimating…" while UPower is
/// still working it out, "On mains power" when full or held; nothing for
/// an unknown state.
fn time_line(d: &PowerDevice) -> Option<String> {
    match d.state {
        ChargeState::Charging | ChargeState::Discharging => Some(estimate_text(d).unwrap_or_else(|| t("Estimating…").into())),
        ChargeState::FullyCharged | ChargeState::PendingCharge => Some(t("On mains power").into()),
        _ => None,
    }
}

fn profile_label(name: &str) -> String {
    match name {
        "performance" => t("Performance").into(),
        "balanced" => t("Balanced").into(),
        "power-saver" => t("Power saver").into(),
        other => other.to_string(),
    }
}

fn profile_icon(name: &str) -> &'static str {
    match name {
        "performance" => "zap",
        "power-saver" => "leaf",
        _ => "gauge",
    }
}

/// Gradient pair of a profile (warm for speed, green for saving).
fn profile_accent(name: &str, palette: &MandaraPalette) -> (Color, Color) {
    match name {
        "performance" => (palette.warning_amber, palette.urgent_coral),
        "power-saver" => (palette.success_emerald, palette.success_emerald.rotate_hue(PARTNER_HUE_DEG)),
        _ => (palette.primary, partner(palette.primary)),
    }
}

fn degraded_text(reason: &str) -> String {
    match reason {
        "lap-detected" => t("On your lap — performance is limited").into(),
        "high-operating-temperature" => t("Running hot — performance is limited").into(),
        other => tf("Performance limited: {reason}", &[("reason", &other)]),
    }
}

fn kind_icon(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Mouse | DeviceKind::Touchpad | DeviceKind::Pen => "pointer",
        DeviceKind::Keyboard => "keyboard",
        DeviceKind::Headset | DeviceKind::Headphones | DeviceKind::Speakers | DeviceKind::OtherAudio => "headphones",
        DeviceKind::GamingInput | DeviceKind::Toy => "grid",
        DeviceKind::Phone | DeviceKind::Tablet | DeviceKind::Pda | DeviceKind::MediaPlayer | DeviceKind::Wearable => "monitor",
        DeviceKind::BluetoothGeneric => "bluetooth",
        _ => "battery",
    }
}

fn kind_label(kind: DeviceKind) -> String {
    match kind {
        DeviceKind::Mouse => t("Mouse").into(),
        DeviceKind::Keyboard => t("Keyboard").into(),
        DeviceKind::Touchpad => t("Touchpad").into(),
        DeviceKind::Pen => t("Pen").into(),
        DeviceKind::Headset => t("Headset").into(),
        DeviceKind::Headphones => t("Headphones").into(),
        DeviceKind::Speakers => t("Speakers").into(),
        DeviceKind::GamingInput => t("Controller").into(),
        DeviceKind::Phone => t("Phone").into(),
        DeviceKind::Tablet => t("Tablet").into(),
        DeviceKind::Ups => t("UPS").into(),
        _ => t("Device").into(),
    }
}

/// Charge colours: coral when low, emerald while charging, else the accent.
fn level_colors(d: &PowerDevice, low_percent: f64, palette: &MandaraPalette) -> (Color, Color) {
    if d.state.is_charging() || d.state == ChargeState::FullyCharged {
        (readable(palette.success_emerald, palette), readable(palette.success_emerald.rotate_hue(PARTNER_HUE_DEG), palette))
    } else if d.percentage <= low_percent {
        (readable(palette.warning_amber, palette), readable(palette.urgent_coral, palette))
    } else {
        (readable(palette.primary, palette), readable(partner(palette.primary), palette))
    }
}

/// `"{value} Wh"` with one decimal.
fn wh(v: f64) -> String {
    format!("{v:.1} Wh")
}

/// The charge limit as one sentence: `Stops at 80%, resumes below 60%`.
fn limit_text(start: Option<u32>, end: Option<u32>) -> String {
    match (start, end) {
        (Some(s), Some(e)) => tf("Stops at {end}%, resumes below {start}%", &[("end", &e), ("start", &s)]),
        (None, Some(e)) => tf("Stops charging at {end}%", &[("end", &e)]),
        _ => t("Stops charging early to slow wear").into(),
    }
}

fn now_unix() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| u32::try_from(d.as_secs()).unwrap_or(u32::MAX)).unwrap_or(0)
}

/// The charge over the last `span`, resampled to `samples` evenly spaced
/// points (oldest first, `0..=1`). UPower's samples are joined linearly and
/// the live `current` charge anchors the end at `now`; times before the
/// first sample stay `None` (never invented). Empty without any sample.
fn charge_curve(points: &[HistoryPoint], now: u32, span: Duration, samples: usize, current: Option<f64>) -> Vec<Option<f32>> {
    let now = f64::from(now);
    let mut anchors: Vec<(f64, f64)> = points.iter().map(|p| (f64::from(p.time), p.value)).filter(|(t, _)| *t <= now).collect();
    if anchors.is_empty() || samples == 0 {
        return Vec::new();
    }
    if let Some(c) = current {
        anchors.push((now, c));
    }
    let span_s = span.as_secs().max(1) as f64;
    let start = now - span_s;
    let last = (samples - 1).max(1) as f64;
    (0..samples)
        .map(|i| {
            let at = start + span_s * i as f64 / last;
            let after = anchors.partition_point(|(t, _)| *t <= at);
            let v = match (after.checked_sub(1).map(|i| anchors[i]), anchors.get(after).copied()) {
                (None, _) => return None,
                (Some((_, v)), None) => v,
                (Some((t0, v0)), Some((t1, v1))) => {
                    let k = if t1 > t0 { (at - t0) / (t1 - t0) } else { 1.0 };
                    v0 + (v1 - v0) * k
                }
            };
            Some((v / PERCENT_FULL).clamp(0.0, 1.0) as f32)
        })
        .collect()
}

/// `curve` read at `x` (`0..=1` across it), linearly between neighbours;
/// `None` in gaps.
fn curve_at(curve: &[Option<f32>], x: f32) -> Option<f32> {
    let n = curve.len();
    if n == 0 {
        return None;
    }
    let pos = x.clamp(0.0, 1.0) * (n - 1) as f32;
    let i = (pos.floor() as usize).min(n - 1);
    let k = pos - i as f32;
    match (curve[i], curve.get(i + 1).copied().flatten()) {
        (Some(a), Some(b)) => Some(a + (b - a) * k),
        (Some(a), None) => Some(a),
        (None, Some(b)) if k > 0.5 => Some(b),
        _ => None,
    }
}

fn dot_bounds(x: f32, y: f32, d: f32) -> Bounds<Pixels> {
    Bounds { origin: point(px(x - d / 2.0), px(y - d / 2.0)), size: size(px(d), px(d)) }
}

/// A round dot (an SDF quad).
fn paint_dot(window: &mut Window, x: f32, y: f32, d: f32, c: Color) {
    window.paint_subpixel_quad(fill(dot_bounds(x, y, d), c.hsla()).corner_radii(px(d / 2.0)));
}

/// The charge gauge: a soft track ring (an SDF border) and the charge arc
/// from 12 o'clock clockwise, painted as overlapping round dots coloured
/// `from → to` along the arc, with a small marker at its head. `inner` is
/// centred over an inner disc with an ambient halo of the charge colour.
pub fn charge_gauge(frac: f32, (from, to): (Color, Color), palette: &MandaraPalette, inner: AnyElement) -> AnyElement {
    let frac = frac.clamp(0.0, 1.0);
    let track = palette.on_surface.with_alpha(alpha(GAUGE_TRACK, palette));
    let head_ink = palette.surface_container;
    let disc = GAUGE_D - (GAUGE_STROKE + GAUGE_DISC_INSET_PX) * 2.0;
    let halo = gpui::BoxShadow {
        color: from.with_alpha(alpha(GAUGE_DISC_HALO, palette)).hsla(),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(GAUGE_DISC_HALO_BLUR_PX),
        spread_radius: px(0.0),
        inset: true,
    };
    let arc = canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let side = f32::from(b.size.width).min(f32::from(b.size.height));
            let (cx, cy) = (f32::from(b.origin.x) + side / 2.0, f32::from(b.origin.y) + side / 2.0);
            let r = (side - GAUGE_STROKE) / 2.0;
            let at = |a: f32| (cx + r * a.cos(), cy + r * a.sin());
            let top = -std::f32::consts::FRAC_PI_2;
            if frac < GAUGE_MIN_FRAC {
                return;
            }
            let sweep = std::f32::consts::TAU * frac;
            let steps = ((sweep * r) / (GAUGE_STROKE * GAUGE_DOT_STEP)).ceil().max(1.0) as usize;
            for i in 0..=steps {
                let k = i as f32 / steps as f32;
                let (x, y) = at(top + sweep * k);
                paint_dot(window, x, y, GAUGE_STROKE, from.mix(to, k));
            }
            let (hx, hy) = at(top + sweep);
            paint_dot(window, hx, hy, GAUGE_STROKE * GAUGE_HEAD, head_ink);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    div()
        .relative()
        .size(px(GAUGE_D))
        .flex_none()
        .child(div().absolute().top_0().left_0().size_full().rounded_full().border(px(GAUGE_STROKE)).border_color(track.hsla()))
        .child(
            div()
                .absolute()
                .left(px((GAUGE_D - disc) / 2.0))
                .top(px((GAUGE_D - disc) / 2.0))
                .size(px(disc))
                .rounded_full()
                .bg(wash(GAUGE_DISC_FILL, palette).hsla())
                .shadow(vec![halo]),
        )
        .child(arc)
        .child(div().absolute().top_0().left_0().size_full().flex().flex_col().items_center().justify_center().child(inner))
        .into_any_element()
}

/// The charge history as an area graph: whole-pixel columns whose fill
/// fades toward the baseline (alpha linear in height, so neighbouring
/// columns share one gradient), a line of overlapping dots along the top
/// and a dot at "now". Time runs left to right in every language.
fn charge_graph(curve: Vec<Option<f32>>, (from, to): (Color, Color)) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let (x0, y0) = (f32::from(b.origin.x).round(), f32::from(b.origin.y));
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            // The line's dots must stay inside the plot.
            let (top, plot) = (y0 + GRAPH_LINE_PX / 2.0, h - GRAPH_LINE_PX);
            let cols = (w / GRAPH_COL_PX).floor().max(1.0) as usize;
            let mut prev: Option<(f32, f32)> = None;
            let mut last: Option<(f32, f32, Color)> = None;
            for c in 0..cols {
                let x01 = (c as f32 + 0.5) / cols as f32;
                let Some(v) = curve_at(&curve, x01) else {
                    prev = None;
                    continue;
                };
                let tint = from.mix(to, x01);
                let x = x0 + c as f32 * GRAPH_COL_PX;
                let y = top + (1.0 - v) * plot;
                let column = Bounds { origin: point(px(x), px(y)), size: size(px(GRAPH_COL_PX), px(y0 + h - y)) };
                window.paint_quad(fill(column, oklab_gradient(ANGLE_DOWN_DEG, tint.with_alpha(GRAPH_AREA_ALPHA * v), tint.with_alpha(0.0))));
                let cx = x + GRAPH_COL_PX / 2.0;
                // Steep steps get extra dots so the line never breaks.
                if let Some((px0, py0)) = prev {
                    let extra = ((y - py0).abs() / (GRAPH_LINE_PX / 2.0)).ceil() as usize;
                    for i in 1..extra {
                        let k = i as f32 / extra as f32;
                        paint_dot(window, px0 + (cx - px0) * k, py0 + (y - py0) * k, GRAPH_LINE_PX, tint);
                    }
                }
                paint_dot(window, cx, y, GRAPH_LINE_PX, tint);
                prev = Some((cx, y));
                last = Some((cx, y, tint));
            }
            if let Some((x, y, c)) = last {
                paint_dot(window, x, y, GRAPH_NOW_HALO_PX, c.with_alpha(GRAPH_NOW_HALO_ALPHA));
                paint_dot(window, x, y, GRAPH_NOW_PX, c);
            }
        },
    )
    .w_full()
    .h(px(GRAPH_H))
}

/// A tonal M3E card: a flat palette fill under the shared card design
/// (corners, elevation, grain), without the glass sheen.
fn tonal_card(fill: Color, radius: f32, palette: &MandaraPalette) -> gpui::Div {
    use crate::components::surfaces::{CardSurface as _, Fill};
    div().clipped_card_surface(radius, Fill(fill, None), rim(palette), palette)
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in
/// `ink` at [`SEAT_GLYPH_SHARE`] of its side.
fn glyph_seat(name: &'static str, side: f32, fill: Color, ink: Color) -> gpui::Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(side * SEAT_RADIUS_SHARE)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(name, side * SEAT_GLYPH_SHARE, ink))
}

/// Whether a battery is critical: at or below the low threshold while
/// discharging (or empty). The giant figure and the strip turn coral.
fn critical_low(d: &PowerDevice, low_percent: f64) -> bool {
    d.percentage <= low_percent && matches!(d.state, ChargeState::Discharging | ChargeState::Empty)
}

/// The giant figure's ink and the sub-row tick's colour: emerald while
/// charging, coral when critical, the surface ink and the primary
/// otherwise (the same reading the charge colours take, in one colour).
fn charge_colors(d: &PowerDevice, low_percent: f64, palette: &MandaraPalette) -> (Color, Color) {
    if d.state == ChargeState::Charging {
        let c = readable(palette.success_emerald, palette);
        (c, c)
    } else if critical_low(d, low_percent) {
        let c = readable(palette.urgent_coral, palette);
        (c, c)
    } else {
        (palette.on_surface, readable(palette.primary, palette))
    }
}

/// The giant eyebrow's right figure: the chemistry, or the cycle count
/// when UPower reports no chemistry (the stats well's old choice).
fn battery_fig(d: &PowerDevice) -> Option<String> {
    if !d.technology.is_empty() {
        Some(d.technology.clone())
    } else {
        d.charge_cycles.map(|c| tf("{cycles} cycles", &[("cycles", &c)]))
    }
}

/// The strip side's sub-line: the capacity against its design (or the
/// capacity alone), with the worn word when health has fallen below
/// [`WORN_HEALTH`]. Empty when UPower reports no capacity.
fn health_sub(d: &PowerDevice) -> String {
    let capacity = if d.energy_full > 0.0 {
        if d.energy_full_design > 0.0 {
            format!("{:.1} / {:.1} Wh", d.energy_full, d.energy_full_design)
        } else {
            wh(d.energy_full)
        }
    } else {
        String::new()
    };
    let worn = d.health().is_some_and(|h| h < WORN_HEALTH);
    match (worn, capacity.is_empty()) {
        (true, true) => t("Worn").into(),
        (true, false) => tf("Worn · {capacity}", &[("capacity", &capacity)]),
        (false, _) => capacity,
    }
}

/// The Poster's header: a pastel arch badge, the plugin's name as a mono
/// eyebrow and the one supporting line (the first battery's model).
fn poster_header(subtitle: String, mono: &SharedString, palette: &MandaraPalette) -> Div {
    div()
        .h(px(POWER_HEADER_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(shape_badge("battery", HEADER_SEAT_PX, BADGE_APP, TURN_PROFILE_BALANCED, palette))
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
                        .child(t("Power").to_uppercase()),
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
}

/// A mono eyebrow with its figure at the right (the poster's section row).
fn eyebrow_row(label: String, fig: Option<String>, mono: &SharedString, palette: &MandaraPalette) -> Div {
    div()
        .h(px(POSTER_EYEBROW_H))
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

/// The pastel tick under the giant figure.
fn poster_tick(color: Color) -> Div {
    div().w(px(POSTER_TICK_W_PX)).h(px(POSTER_TICK_H_PX)).flex_none().rounded_full().bg(color.hsla())
}

/// The giant: the charge as one display figure (or, on a desktop, the
/// words "No battery"), the estimate at the left of the sub-row and the
/// state in mono caps at its right — each fact in this block alone.
fn poster_giant(first: Option<&PowerDevice>, low_percent: f64, mono: &SharedString, palette: &MandaraPalette) -> (AnyElement, f32) {
    let fig = first.and_then(battery_fig);
    let (giant_el, giant_line) = match first {
        Some(d) => {
            let (ink, _) = charge_colors(d, low_percent, palette);
            let figure = (level_fraction(d.percentage) / PERCENT_STEP).round() as i32;
            (
                div()
                    .row()
                    .items_start()
                    .child(
                        div()
                            .font_family(UNBOUNDED)
                            .font_features(tabular_nums())
                            .text_size(px(POSTER_GIANT_PX))
                            .line_height(px(POSTER_GIANT_LINE_PX))
                            .font_weight(FontWeight::BLACK)
                            .text_color(ink.hsla())
                            .child(ltr_isolate(&figure.to_string())),
                    )
                    .child(
                        div()
                            .mt(px(POSTER_GIANT_PCT_DROP_PX))
                            .font_family(UNBOUNDED)
                            .text_size(px(POSTER_GIANT_PCT_PX))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ink.hsla())
                            .child("%"),
                    )
                    .into_any_element(),
                POSTER_GIANT_LINE_PX,
            )
        }
        None => (
            div()
                .flex_none()
                .font_family(UNBOUNDED)
                .text_size(px(POSTER_WORD_PX))
                .line_height(px(POSTER_WORD_LINE_PX))
                .font_weight(FontWeight::BLACK)
                .text_color(palette.on_surface.hsla())
                .child(t("No battery"))
                .into_any_element(),
            POSTER_WORD_LINE_PX,
        ),
    };
    let (tick_color, sub_left, sub_right) = match first {
        Some(d) => {
            let (_, tick) = charge_colors(d, low_percent, palette);
            let right = if critical_low(d, low_percent) {
                format!("{} · {}", state_short(d).to_uppercase(), t("Low").to_uppercase())
            } else {
                state_short(d).to_uppercase()
            };
            (tick, time_line(d).unwrap_or_default(), right)
        }
        None => (readable(palette.primary, palette), t("This computer runs on mains power").into(), t("Mains").to_uppercase()),
    };
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(t("Charge").to_string(), fig, mono, palette))
        .child(div().mt(px(POSTER_GIANT_GAP_PX)).h(px(giant_line)).flex_none().child(giant_el))
        .child(
            div()
                .mt(px(POSTER_SUBROW_GAP_PX))
                .h(px(POSTER_SUBROW_H))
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
                        .child(poster_tick(tick_color))
                        .child(
                            div()
                                .min_w(px(0.0))
                                .truncate()
                                .font_features(tabular_nums())
                                .text_size(px(text::BODY_S))
                                .text_color(palette.on_surface_variant.hsla())
                                .child(sub_left),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .ml(px(tokens::MD))
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(sub_right),
                ),
        )
        .into_any_element();
    let h = POSTER_EYEBROW_H + POSTER_GIANT_GAP_PX + giant_line + POSTER_SUBROW_GAP_PX + POSTER_SUBROW_H;
    (el, h)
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

/// The strip statement pill: contrasting fill, one line (the profile's
/// hint, or "Switching…" while the switch is in flight).
fn strip_pill(text: String, fill: Color, ink: Color) -> Div {
    div()
        .min_w(px(0.0))
        .overflow_hidden()
        .rounded_full()
        .bg(fill.hsla())
        .px(px(tokens::LG))
        .py(px(tokens::SM))
        .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).child(text))
}

/// The primary strip: the active profile as the big word, its hint in a
/// dark pill under it, and battery health with its capacity at the side.
/// Coral when the (first) battery is critical. Without a healthful first
/// battery the side falls away and the pill is the strip's second line.
fn poster_strip(
    profiles: &Profiles,
    switching: Option<&str>,
    first: Option<&PowerDevice>,
    low_percent: f64,
    mono: &SharedString,
    palette: &MandaraPalette,
) -> (AnyElement, f32) {
    let shown = switching.filter(|s| profiles.available.iter().any(|p| p.name == *s)).unwrap_or(&profiles.active);
    let pending = switching == Some(shown);
    let hint = classic::profile_hint(shown);
    let pill_text = if pending {
        t("Switching…").to_string()
    } else if hint.is_empty() {
        shown.to_string()
    } else {
        hint
    };
    let critical = first.is_some_and(|d| critical_low(d, low_percent));
    let (fill, ink) = if critical {
        let hue = palette.urgent_coral.hue();
        (Color::oklch(STRIP_BAD_L, STRIP_BAD_C, hue), Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_INK_C, hue))
    } else {
        (palette.primary, palette.on_primary)
    };
    let on_tint = ink.with_alpha(0.62);
    let pill = if critical { strip_pill(pill_text, ink, fill) } else { strip_pill(pill_text, palette.on_primary, palette.primary) };
    let main = div()
        .flex_1()
        .min_w(px(0.0))
        .h(px(STRIP_MAIN_H))
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(STRIP_EYEBROW_H))
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(on_tint.hsla())
                .child(t("Active profile").to_uppercase()),
        )
        .child(
            div()
                .mt(px(STRIP_EYEBROW_GAP_PX))
                .h(px(STRIP_BIG_ROW_H))
                .flex_none()
                .row()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            div()
                                .truncate()
                                .font_family(UNBOUNDED)
                                .text_size(px(STRIP_BIG_PX))
                                .line_height(px(STRIP_BIG_ROW_H))
                                .font_weight(FontWeight::BLACK)
                                .text_color(ink.hsla())
                                .child(profile_label(shown)),
                        ),
                ),
        )
        .child(
            div()
                .mt(px(STRIP_PILL_ROW_GAP_PX))
                .h(px(STRIP_PILL_ROW_H))
                .flex_none()
                .row()
                .items_center()
                .child(div().flex_1().min_w(px(0.0)).flex().child(pill))
                .into_any_element(),
        );
    let side = first.and_then(|d| d.health().map(|h| (d, h)));
    let (side_el, side_h) = match side {
        Some((d, health)) => {
            let worn = health < WORN_HEALTH;
            let big_ink = if worn {
                let hue = palette.urgent_coral.hue();
                Color::oklch(HEALTH_WORN_INK_L, HEALTH_WORN_INK_C, hue)
            } else {
                ink
            };
            let el = div()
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
                        .child(shape_badge("heart", STRIP_SIDE_BADGE_PX, BADGE_COOKIE4, TURN_HEALTH, palette))
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_size(px(text::CAPTION))
                                .font_weight(FontWeight::BOLD)
                                .text_color(on_tint.hsla())
                                .child(t("Health").to_uppercase()),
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
                        .text_color(big_ink.hsla())
                        .child(ltr_isolate(&percent_text(health as f32))),
                )
                .child(
                    div()
                        .mt(px(STRIP_SIDE_GAP_PX))
                        .h(px(STRIP_SIDE_SUB_H))
                        .font_family(mono.clone())
                        .font_features(tabular_nums())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(on_tint.hsla())
                        .child(health_sub(d).to_uppercase()),
                )
                .into_any_element();
            (Some(el), STRIP_SIDE_H)
        }
        None => (None, 0.0),
    };
    let strip_h = STRIP_PAD_PX * 2.0 + STRIP_MAIN_H.max(side_h);
    let mut content = div().relative().h_full().p(px(STRIP_PAD_PX)).row().items_center().gap(px(tokens::MD)).child(main);
    if let Some(side_el) = side_el {
        content = content.child(side_el);
    }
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
        .child(content)
        .into_any_element();
    (el, strip_h)
}

/// One profile as a separated pill button: its shape badge and name,
/// a timer while it is switching to, a pin while an app holds it, and
/// a check when it is the selected profile (the one filled primary).
fn profile_pill(name: &str, profiles: &Profiles, switching: Option<&str>, m: &Shared, palette: &MandaraPalette) -> AnyElement {
    let shown = switching.filter(|s| profiles.available.iter().any(|p| p.name == *s)).unwrap_or(&profiles.active);
    let selected = name == shown;
    let pending = switching == Some(name);
    let held = profiles.holds.iter().any(|h| h.profile == name);
    let fill = if selected { palette.primary } else { palette.surface_container_high };
    let ink = if selected { palette.on_primary } else { palette.on_surface };
    let hover = Color::oklch((fill.lightness() + PROFILE_PILL_HOVER_LIFT).min(0.95), fill.chroma(), fill.hue());
    let mark_color = if selected { ink.with_alpha(0.7) } else { palette.on_surface_variant };
    let (m2, target) = (m.clone(), name.to_string());
    let mut pill = div()
        .id(hashed_id("power-profile", name))
        .flex_1()
        .min_w(px(0.0))
        .h(px(PROFILE_PILL_H))
        .flex_none()
        .pl(px(PROFILE_PILL_PAD_L_PX))
        .pr(px(PROFILE_PILL_PAD_R_PX))
        .row()
        .items_center()
        .gap(px(PROFILE_PILL_INNER_GAP_PX))
        .bg(fill.hsla())
        .cursor_pointer()
        .child(icon(profile_icon(name), PROFILE_PILL_ICON_PX, if selected { palette.on_primary } else { readable(profile_accent(name, palette).0, palette) }))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(text::BODY_S))
                .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(ink.hsla())
                .child(profile_label(name)),
        );
    pill = if pending {
        pill.child(icon("timer", PROFILE_MARK_PX, ink))
    } else if held {
        pill.child(icon("pin", PROFILE_PIN_PX, mark_color))
    } else if selected {
        pill.child(icon("check", PROFILE_MARK_PX, ink))
    } else {
        pill
    };
    let pill = if selected {
        pill.rounded(px(crate::style::radius(PROFILE_PILL_SELECTED_RADIUS_PX)))
    } else {
        pill.rounded_full().hover(move |s| s.bg(hover.hsla()))
    };
    pill.on_click(move |_, _, cx| {
        cx.stop_propagation();
        set_profile(&m2, target.clone(), cx);
    })
    .into_any_element()
}

/// The profiles that exist as separated pill buttons, the "performance
/// degraded" reason and the apps holding a profile. Returns the block
/// and its height.
fn poster_profiles(profiles: &Profiles, switching: Option<&str>, m: &Shared, palette: &MandaraPalette) -> (AnyElement, f32) {
    let pills: Vec<AnyElement> = profiles.available.iter().map(|p| profile_pill(&p.name, profiles, switching, m, palette)).collect();
    let mut col = div()
        .flex()
        .flex_col()
        .gap(px(SECTION_GAP))
        .child(section(t("Power profile"), palette, None))
        .child(div().flex().gap(px(PROFILE_PILL_GAP_PX)).children(pills));
    let mut h = SECTION_H + SECTION_GAP + PROFILE_PILL_H;
    if !profiles.degraded.is_empty() {
        col = col.child(notice("thermometer", degraded_text(&profiles.degraded), palette.warning_amber, palette));
        h += SECTION_GAP + NOTICE_H - ROW_INSET_PX;
    }
    for hold in &profiles.holds {
        col = col.child(hold_row(&hold.application_id, &hold.reason, &hold.profile, palette));
        h += SECTION_GAP + HOLD_H - ROW_INSET_PX;
    }
    (col.into_any_element(), h)
}

/// A second (or later) battery under the giant one: its name, state,
/// meter and percent, each once, in a separated row.
fn other_battery_row(d: &PowerDevice, low_percent: f64, radius: f32, mono: &SharedString, palette: &MandaraPalette) -> AnyElement {
    let (from, to) = level_colors(d, low_percent, palette);
    let frac = level_fraction(d.percentage);
    tonal_card(palette.surface_container_low, radius, palette)
        .h(px(OTHER_BATTERY_H))
        .px(px(PERIPH_PAD_X_PX))
        .row()
        .items_center()
        .gap(px(PERIPH_GAP_PX))
        .child(shape_badge(kind_icon(d.kind), PERIPH_GLYPH_BOX_PX, BADGE_MEMORY, TURN_PERIPHERAL, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(text::BODY))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.on_surface.hsla())
                .child(d.display_name()),
        )
        .child(
            div()
                .flex_none()
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(state_short(d).to_uppercase()),
        )
        .child(div().w(px(PERIPH_METER_W_PX)).flex_none().child(meter(named_id("power-other", &d.path), frac, PERIPH_METER_H_PX, from, to, palette)))
        .child(
            div()
                .w(px(PERIPH_VALUE_W_PX))
                .flex_none()
                .flex()
                .justify_end()
                .font_features(tabular_nums())
                .text_size(px(text::BODY_S))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.on_surface.hsla())
                .child(ltr_isolate(&percent_text(frac))),
        )
        .into_any_element()
}

/// The first battery's charge history as its own card: a quiet well
/// while the first read runs, the graph once samples arrive, and
/// nothing when UPower keeps no history for the span.
fn history_card(
    d: &PowerDevice,
    history: Option<&(Instant, Duration, Vec<HistoryPoint>)>,
    span: Duration,
    radius: f32,
    low_percent: f64,
    palette: &MandaraPalette,
) -> Option<(AnyElement, f32)> {
    let colors = level_colors(d, low_percent, palette);
    let plot = match history {
        None => Some(div().h(px(GRAPH_H)).w_full().rounded(px(crate::style::radius(GRAPH_WELL_RADIUS_PX))).bg(wash(WASH_FAINT, palette).hsla()).into_any_element()),
        Some((_, _, points)) => {
            let curve = charge_curve(points, now_unix(), span, GRAPH_SAMPLES, Some(d.percentage));
            curve.iter().any(Option::is_some).then(|| charge_graph(curve, colors).into_any_element())
        }
    }?;
    let hours = span.as_secs() / SECS_PER_HOUR;
    let axis = div()
        .mt(px(AXIS_GAP))
        .h(px(AXIS_H))
        .ltr_row()
        .items_center()
        .justify_between()
        .font_features(tabular_nums())
        .text_size(px(text::LABEL))
        .text_color(palette.on_surface_variant.hsla())
        .child(tf("{hours} h ago", &[("hours", &hours)]))
        .child(t("Now"));
    let card = tonal_card(palette.surface_container_low, radius, palette)
        .p(px(DETAILS_PAD_PX))
        .flex()
        .flex_col()
        .child(plot)
        .child(axis)
        .into_any_element();
    Some((card, DETAILS_PAD_PX * 2.0 + GRAPH_H + AXIS_GAP + AXIS_H))
}

/// The panel header: the glyph seat in the one strong tone, the title and
/// the supporting line.
fn power_header(glyph: &'static str, subtitle: String, palette: &MandaraPalette) -> gpui::Div {
    div()
        .h(px(POWER_HEADER_H))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(glyph_seat(glyph, HEADER_SEAT_PX, palette.primary_container, palette.primary))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).whitespace_nowrap().truncate().child(t("Power")))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(subtitle)),
        )
}

/// The hero of a desktop with no battery: the mains plug in the one strong
/// tone, saying the machine runs on mains power.
fn mains_hero(radius: f32, palette: &MandaraPalette) -> AnyElement {
    tonal_card(palette.surface_container_low, radius, palette)
        .h(px(MAINS_H))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(tokens::SM))
        .child(glyph_seat("plug", MAINS_SEAT_PX, palette.primary_container, palette.primary))
        .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("No battery")))
        .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(t("This computer runs on mains power")))
        .into_any_element()
}

fn hold_row(app: &str, reason: &str, profile: &str, palette: &MandaraPalette) -> AnyElement {
    let (from, _) = profile_accent(profile, palette);
    let tint = readable(from, palette);
    div()
        .h(px(HOLD_H - ROW_INSET_PX))
        .px(px(ROW_PAD_X_PX))
        .rounded(px(crate::style::radius(ROW_RADIUS_PX)))
        .bg(palette.surface_container_high.hsla())
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .child(icon("pin", SMALL_ICON_PX, tint))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(text::BODY_S))
                .child(if reason.is_empty() { tf("{app} holds {profile}", &[("app", &app), ("profile", &profile_label(profile))]) } else { tf("{app} holds {profile} · {reason}", &[("app", &app), ("profile", &profile_label(profile)), ("reason", &reason)]) }),
        )
        .into_any_element()
}

fn notice(icon_name: &'static str, msg: String, tint: Color, palette: &MandaraPalette) -> AnyElement {
    let tint = readable(tint, palette);
    div()
        .h(px(NOTICE_H - ROW_INSET_PX))
        .px(px(ROW_PAD_X_PX))
        .rounded(px(crate::style::radius(ROW_RADIUS_PX)))
        .bg(tint.with_alpha(alpha(NOTICE_FILL, palette)).hsla())
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .child(icon(icon_name, ROW_ICON_PX, tint))
        .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).text_color(tint.hsla()).child(msg))
        .into_any_element()
}

/// A compact explanatory card (missing daemon, no battery).
fn info_card(icon_name: &'static str, title: &'static str, hint: impl Into<SharedString>, height: f32, tint: Color, radius: f32, palette: &MandaraPalette) -> AnyElement {
    tonal_card(palette.surface_container_low, radius, palette)
        .h(px(height))
        .px(px(INFO_PAD_X_PX))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(glyph_seat(icon_name, INFO_CHIP_PX, palette.surface_container_high, readable(tint, palette)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(INFO_LINE_GAP_PX))
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(title))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(hint.into())),
        )
        .into_any_element()
}

/// The charge-limit switch, for a battery whose limit UPower can switch.
fn limit_card(d: &PowerDevice, m: &Shared, busy: bool, radius: f32, palette: &MandaraPalette) -> Option<AnyElement> {
    let th = d.threshold.as_ref().filter(|th| th.supported)?;
    let (m, path, on) = (m.clone(), d.path.clone(), th.enabled);
    Some(
        tonal_card(palette.surface_container_low, radius, palette)
            .id(hashed_id("power-limit", &d.path))
            .h(px(LIMIT_H))
            .px(px(LIMIT_PAD_X_PX))
            .row()
            .items_center()
            .gap(px(tokens::MD))
            .cursor_pointer()
            .when(busy, |el| el.opacity(LIMIT_BUSY_OPACITY))
            .child(shape_badge("heart", LIMIT_CHIP_PX, BADGE_COOKIE4, TURN_HEALTH, palette))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(INFO_LINE_GAP_PX))
                    .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(t("Charge limit")))
                    .child(div().font_features(tabular_nums()).text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).truncate().child(limit_text(th.start, th.end))),
            )
            .child(switch(on, palette))
            .on_click(move |_, _, cx| {
                if !m.borrow().limit_busy {
                    set_limit(&m, path.clone(), !on, cx);
                }
            })
            .into_any_element(),
    )
}

fn peripheral_row(d: &PowerDevice, low_percent: f64, palette: &MandaraPalette) -> AnyElement {
    let (from, to) = level_colors(d, low_percent, palette);
    let frac = level_fraction(d.percentage);
    div()
        .h(px(PERIPHERAL_H))
        .px(px(PERIPH_PAD_X_PX))
        .row()
        .items_center()
        .gap(px(PERIPH_GAP_PX))
        .child(glyph_seat(kind_icon(d.kind), PERIPH_GLYPH_BOX_PX, palette.surface_container_high, palette.on_surface_variant))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).truncate().child(d.display_name()))
                .child(div().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).truncate().child(if d.state.is_charging() { tf("{kind} · charging", &[("kind", &kind_label(d.kind))]) } else { kind_label(d.kind) })),
        )
        .child(div().w(px(PERIPH_METER_W_PX)).flex_none().child(meter(named_id("power-periph", &d.path), frac, PERIPH_METER_H_PX, from, to, palette)))
        .child(
            div()
                .w(px(PERIPH_VALUE_W_PX))
                .flex_none()
                .flex()
                .justify_end()
                .font_features(tabular_nums())
                .text_size(px(text::BODY_S))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.on_surface.hsla())
                .child(ltr_isolate(&percent_text(frac))),
        )
        .into_any_element()
}

fn poster_peripheral_row(d: &PowerDevice, low_percent: f64, radius: f32, palette: &MandaraPalette) -> AnyElement {
    let (from, to) = level_colors(d, low_percent, palette);
    let frac = level_fraction(d.percentage);
    let pct_ink = if d.percentage <= low_percent && !d.state.is_charging() {
        readable(palette.warning_amber, palette)
    } else {
        palette.on_surface
    };
    tonal_card(palette.surface_container_low, radius, palette)
        .h(px(PERIPHERAL_H))
        .px(px(PERIPH_PAD_X_PX))
        .row()
        .items_center()
        .gap(px(PERIPH_GAP_PX))
        .child(shape_badge(kind_icon(d.kind), PERIPH_GLYPH_BOX_PX, BADGE_MEMORY, TURN_PERIPHERAL, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).truncate().child(d.display_name()))
                .child(div().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).truncate().child(if d.state.is_charging() { tf("{kind} · charging", &[("kind", &kind_label(d.kind))]) } else { kind_label(d.kind) })),
        )
        .child(div().w(px(PERIPH_METER_W_PX)).flex_none().child(meter(named_id("power-periph", &d.path), frac, PERIPH_METER_H_PX, from, to, palette)))
        .child(
            div()
                .w(px(PERIPH_VALUE_W_PX))
                .flex_none()
                .flex()
                .justify_end()
                .font_features(tabular_nums())
                .text_size(px(text::BODY_S))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pct_ink.hsla())
                .child(ltr_isolate(&percent_text(frac))),
        )
        .into_any_element()
}

/// One group of the *Details* fold: a heading and label / value rows.
struct DetailGroup {
    title: String,
    rows: Vec<(&'static str, String)>,
}

/// Technical readouts kept out of the main view: per battery its rate,
/// energy, voltage, cycles, temperature and a firmware-set charge limit;
/// the active profile's drivers (the CPU scaling driver such as
/// `intel_pstate` or `amd_pstate`, the platform driver).
fn detail_groups(batteries: &[&PowerDevice], profiles: Option<&Profiles>) -> Vec<DetailGroup> {
    let mut groups = Vec::new();
    for b in batteries {
        let mut rows: Vec<(&'static str, String)> = Vec::new();
        if b.energy_rate > 0.0 {
            rows.push((if b.state.is_charging() { t("Charging rate") } else { t("Power draw") }, format!("{:.1} W", b.energy_rate)));
        }
        if b.energy > 0.0 {
            rows.push((t("Energy now"), wh(b.energy)));
        }
        // The strip's side already carries the capacity against its
        // design; this row stays only when health (and with it the
        // strip figure) is missing, so the design value keeps a seat.
        if b.energy_full_design > 0.0 && b.health().is_none() {
            rows.push((t("Design capacity"), wh(b.energy_full_design)));
        }
        if b.voltage > 0.0 {
            rows.push((t("Voltage"), format!("{:.1} V", b.voltage)));
        }
        if let Some(c) = b.charge_cycles {
            rows.push((t("Cycles"), c.to_string()));
        }
        if let Some(c) = b.temperature {
            rows.push((t("Temperature"), format!("{c:.0} °C")));
        }
        // A limit set by firmware or root, which UPower can't switch.
        if let Some(th) = b.threshold.as_ref().filter(|th| !th.supported) {
            let state = if th.enabled { limit_text(th.start, th.end) } else { t("Off").into() };
            rows.push((t("Charge limit"), tf("{limit} · set by firmware or root (read-only)", &[("limit", &state)])));
        }
        if !rows.is_empty() {
            let title = if batteries.len() > 1 { b.display_name() } else { t("Battery").into() };
            groups.push(DetailGroup { title, rows });
        }
    }
    if let Some(p) = profiles.and_then(|ps| ps.available.iter().find(|x| x.name == ps.active)) {
        let mut rows: Vec<(&'static str, String)> = Vec::new();
        if let Some(cpu) = p.cpu_driver.as_deref() {
            rows.push((t("CPU scaling driver"), cpu.to_string()));
        }
        if let Some(platform) = p.platform_driver.as_deref() {
            rows.push((t("Platform driver"), platform.to_string()));
        }
        if !p.driver.is_empty() && p.cpu_driver.as_deref() != Some(p.driver.as_str()) {
            rows.push((t("Profile driver"), p.driver.clone()));
        }
        if !rows.is_empty() {
            groups.push(DetailGroup { title: tf("Power profile · {profile}", &[("profile", &profile_label(&p.name))]), rows });
        }
    }
    groups
}

/// How far the *Details* chevron turns: none when closed; a quarter turn
/// when open, clockwise for the right-pointing chevron and anticlockwise
/// for the left-pointing one right-to-left languages get, so it points
/// down either way.
fn fold_chevron_turn(open: bool, rtl: bool) -> f32 {
    match (open, rtl) {
        (false, _) => 0.0,
        (true, false) => std::f32::consts::FRAC_PI_2,
        (true, true) => -std::f32::consts::FRAC_PI_2,
    }
}

/// Tile rows for one group: three short readouts across, a long value
/// (a sentence, a driver list) alone on its own full-width row.
fn tile_chunks<'a>(rows: &'a [(&'static str, String)]) -> Vec<Vec<&'a (&'static str, String)>> {
    let mut out: Vec<Vec<&'a (&'static str, String)>> = Vec::new();
    let mut cur: Vec<&'a (&'static str, String)> = Vec::new();
    for row in rows {
        if row.1.chars().count() > DETAIL_TILE_LONG_CHARS {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            out.push(vec![row]);
        } else {
            cur.push(row);
            if cur.len() == 3 {
                out.push(std::mem::take(&mut cur));
            }
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The *Details* fold: a header pill, and when open each group's
/// readouts as spec tiles (a mono label over its value) under a mono
/// eyebrow — Fetch's stat columns, for the technical facts.
fn details(groups: &[DetailGroup], open: bool, m: &Shared, radius: f32, mono: &SharedString, palette: &MandaraPalette) -> (AnyElement, f32) {
    let muted = palette.on_surface_variant;
    let hover = palette.on_surface.with_alpha(alpha(FOLD_HOVER, palette));
    let toggle = m.clone();
    let chevron = crate::components::motion::chevron(
        "power-details-chevron",
        open,
        0.0,
        fold_chevron_turn(true, crate::bidi::rtl()),
        gpui::svg().path(format!("icons/{}.svg", crate::bidi::dir_icon("chevron-right"))).size(px(FOLD_CHEVRON_PX)).flex_none().text_color(muted.hsla()),
    );
    let head = div()
        .id("power-details")
        .h(px(FOLD_H))
        .px(px(FOLD_PAD_X_PX))
        .rounded_full()
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .cursor_pointer()
        .hover(move |s| s.bg(hover.hsla()))
        .child(shape_badge("list", FOLD_SEAT_PX, BADGE_MEMORY, TURN_PERIPHERAL, palette))
        .child(div().flex_1().text_size(px(text::BODY_S)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("Details")))
        .child(chevron)
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            let views = {
                let mut mb = toggle.borrow_mut();
                mb.details_open = !mb.details_open;
                mb.views.clone()
            };
            views.notify(cx);
        });
    let mut height = FOLD_H;
    let mut col = div().flex().flex_col().child(head);
    if open {
        let mut body = div().flex().flex_col().gap(px(DETAIL_GROUP_GAP));
        let mut body_h = DETAIL_GROUP_GAP * groups.len().saturating_sub(1) as f32;
        for g in groups {
            let chunks = tile_chunks(&g.rows);
            let tiles = div()
                .flex()
                .flex_col()
                .gap(px(DETAIL_TILE_ROW_GAP_PX))
                .children(
                    chunks.iter().map(|chunk| {
                        div()
                            .flex()
                            .gap(px(DETAIL_TILE_ROW_GAP_PX))
                            .children(chunk.iter().map(|(label, value)| {
                                tonal_card(palette.surface_container_low, radius, palette)
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .px(px(DETAIL_TILE_PAD_X_PX))
                                    .pt(px(DETAIL_TILE_PAD_T_PX))
                                    .pb(px(DETAIL_TILE_PAD_B_PX))
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .h(px(DETAIL_LABEL_H))
                                            .flex_none()
                                            .truncate()
                                            .font_family(mono.clone())
                                            .text_size(px(text::CAPTION))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(muted.hsla())
                                            .child(label.to_uppercase()),
                                    )
                                    .child(
                                        div()
                                            .mt(px(DETAIL_VALUE_GAP_PX))
                                            .h(px(DETAIL_VALUE_H))
                                            .flex_none()
                                            .truncate()
                                            .font_features(tabular_nums())
                                            .text_size(px(DETAIL_VALUE_PX))
                                            .line_height(px(DETAIL_VALUE_H))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.on_surface.hsla())
                                            .child(ltr_isolate(value)),
                                    )
                                    .into_any_element()
                            }))
                            .into_any_element()
                    }),
                );
            let tile_rows = chunks.len();
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(DETAIL_EYEBROW_GAP_PX))
                    .child(eyebrow_row(g.title.clone(), None, mono, palette))
                    .child(tiles),
            );
            body_h += POSTER_EYEBROW_H + DETAIL_EYEBROW_GAP_PX + DETAIL_TILE_H * tile_rows as f32 + DETAIL_TILE_ROW_GAP_PX * tile_rows.saturating_sub(1) as f32;
        }
        col = col.child(div().mt(px(SECTION_GAP)).child(body));
        height += SECTION_GAP + body_h;
    }
    (col.into_any_element(), height)
}

fn toast(ok: bool, msg: SharedString, width: f32, palette: &MandaraPalette) -> AnyElement {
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
                .max_w(px(width - PAD * TOAST_SIDE_PADS))
                .h(px(TOAST_H))
                .pl(px(TOAST_PAD_L_PX))
                .pr(px(TOAST_PAD_R_PX))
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
                .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).child(msg)),
        )
        .into_any_element()
}

/// Whether a battery is doing nothing: plugged in and neither charging nor
/// discharging — full, or held at a charge limit. Nothing changes while so,
/// and `[plugins.settings.power] hide_when_charged` takes the chip out of
/// the bar.
fn charged(b: &PowerDevice) -> bool {
    matches!(b.state, ChargeState::FullyCharged | ChargeState::PendingCharge)
}

/// Critical-battery "breathing": one cycle per period, redrawn at a gentle
/// frame rate (the battery is nearly empty — no 144 Hz animation then).
const PULSE_PERIOD_S: f32 = 1.6;
const PULSE_FRAME: Duration = Duration::from_millis(50);
const PULSE_MIN_ALPHA: f32 = 0.35;
/// Charging "breathing": slower and softer than the critical pulse, and as
/// cheap — the chip alone redraws, at this cadence, only while charging.
const CHARGE_PULSE_PERIOD_S: f32 = 2.4;
const CHARGE_PULSE_FRAME: Duration = Duration::from_millis(40);
const CHARGE_PULSE_MIN_ALPHA: f32 = 0.45;

/// A breath: `1` at the start of each `period`, easing down to `min` half
/// way and back (a raised cosine, so it never jerks).
fn breath(secs: f32, period: f32, min: f32) -> f32 {
    let wave = 0.5 + 0.5 * (std::f32::consts::TAU * secs / period.max(f32::EPSILON)).cos();
    min + (1.0 - min) * wave
}

fn wall_secs() -> f32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| (d.as_secs_f64() % f64::from(u16::MAX)) as f32).unwrap_or(0.0)
}

/// The chip's alpha while the charge is critical (`power.critical_pulse`).
fn critical_pulse(window: &mut Window, cx: &mut App) -> Option<f32> {
    if !crate::powerctl::battery::critical(cx) {
        return None;
    }
    redraw_in(PULSE_FRAME, window, cx);
    Some(breath(wall_secs(), PULSE_PERIOD_S, PULSE_MIN_ALPHA))
}

/// The charge fill's alpha while the battery charges (`power.charging_pulse`):
/// off with reduced motion, while the bar is put away, and once the battery
/// stops taking charge (full, held at its limit).
fn charging_pulse(m: &Shared, window: &mut Window, cx: &mut App) -> Option<f32> {
    let cfg = crate::state::config(cx).read(cx).get();
    if !cfg.power.charging_pulse || cfg.motion.reduced(mandara_core::spring::system_reduced_motion()) || crate::bar::autohide::hidden_by_command() {
        return None;
    }
    if !m.borrow().state.batteries().next().is_some_and(|b| b.state == ChargeState::Charging) {
        return None;
    }
    redraw_in(CHARGE_PULSE_FRAME, window, cx);
    Some(breath(wall_secs(), CHARGE_PULSE_PERIOD_S, CHARGE_PULSE_MIN_ALPHA))
}

/// How the chip breathes this frame.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Pulse {
    /// Coral, while critical (the alpha of this frame).
    Critical(f32),
    /// The charge colour, while charging.
    Charging(f32),
}

fn chip_view(m: &Shared, palette: &MandaraPalette, window: &Window, pulse: Option<Pulse>, low_percent: f64, show_percent: bool) -> AnyElement {
    let mb = m.borrow();
    mb.views.track(window);
    if let Some(b) = mb.state.batteries().next() {
        let (from, _) = level_colors(b, low_percent, palette);
        let low = b.percentage <= low_percent && !b.state.is_charging();
        let from = match pulse {
            Some(Pulse::Critical(alpha)) => palette.urgent_coral.with_alpha(alpha),
            Some(Pulse::Charging(alpha)) => from.with_alpha(alpha),
            None => from,
        };
        let fill = if low || b.state.is_charging() || pulse.is_some() { from } else { palette.on_surface };
        let frac = level_fraction(b.percentage);
        return div()
            .flex()
            .items_center()
            .gap(px(CHIP_GAP_PX))
            .child(crate::icons::battery(frac, b.state.is_charging(), fill, palette.on_surface.with_alpha(CHIP_OUTLINE_ALPHA)))
            .when(b.state.is_charging(), |el| el.child(icon("zap", CHIP_BOLT_PX, from)))
            .when(show_percent, |el| el.child(div().font_features(tabular_nums()).text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).child(ltr_isolate(&percent_text(frac)))))
            .into_any_element();
    }
    match mb.state.profiles.as_ref() {
        Some(p) => {
            let name = mb.switching.as_ref().map(|(s, _)| s.as_str()).unwrap_or(&p.active);
            let tint = if name == "balanced" { palette.on_surface } else { readable(profile_accent(name, palette).0, palette) };
            icon(profile_icon(name), crate::style::bar_icon(CHIP_GLYPH_PX), tint).into_any_element()
        }
        None => {
            let (waiting, answered) = CHIP_IDLE_ALPHA;
            icon("gauge", crate::style::bar_icon(CHIP_GLYPH_PX), palette.on_surface.with_alpha(if mb.state.ready { answered } else { waiting })).into_any_element()
        }
    }
}

/// UPower percent (`0..=100`) → fraction (`0..=1`).
fn level_fraction(percentage: f64) -> f32 {
    (percentage.clamp(0.0, PERCENT_FULL) / PERCENT_FULL) as f32
}

struct View {
    p: PanelCx,
    m: Shared,
    size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>,
    /// The body's scroll position and its overlay bar.
    scroll: (gpui::ScrollHandle, Rc<crate::scrollbar::ScrollbarState>),
}

impl View {
    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        let m = &self.m;
        m.borrow().views.track(window);
        let span = history_span(cx);
        let peripherals_on = show_peripherals(cx);
        let (low, peripheral_low) = (low_percent(cx), peripheral_low_percent(cx));
        let classic = crate::state::config(cx).read(cx).get().power.panel_style == PowerPanelStyle::Classic;
        let width = if classic { CLASSIC_W } else { POSTER_W };
        if self.p.progress() > 0.0 {
            refresh_history(m, span, cx);
            redraw_in(TICK, window, cx);
            let watch = m.borrow().close_watch.clone();
            if !watch.get() {
                let freed = m.clone();
                super::processes::on_panel_close(&self.p, &watch, cx, move |_| freed.borrow_mut().free_panel());
            }
        }
        let shape = PanelShape::of(cx);
        let card_r = shape.inner(PAD);
        let status = {
            let mut mb = m.borrow_mut();
            let toast_for = crate::state::config(cx).read(cx).snapshot().panels.toast();
            if mb.status.as_ref().is_some_and(|(_, _, at)| at.elapsed() >= toast_for) {
                mb.status = None;
            }
            if mb.switching.as_ref().is_some_and(|(_, at)| at.elapsed() >= SWITCH_TIMEOUT) {
                mb.switching = None;
            }
            mb.status.clone()
        };
        if let Some((_, _, at)) = &status {
            redraw_in(crate::state::config(cx).read(cx).snapshot().panels.toast().saturating_sub(at.elapsed()) + EXPIRY_MARGIN, window, cx);
        }
        let mb = m.borrow();
        let state = &mb.state;
        let batteries: smallvec::SmallVec<[&PowerDevice; INLINE_BATTERIES]> = state.batteries().collect();
        let peripherals: smallvec::SmallVec<[&PowerDevice; INLINE_PERIPHERALS]> = if peripherals_on { state.peripherals().collect() } else { smallvec::SmallVec::new() };

        let subtitle: String = if classic {
            classic::subtitle(batteries.first().copied(), state.profiles.as_ref().map(|p| p.active.as_str()), state.ready)
        } else {
            match batteries.first() {
                Some(b) => b.display_name(),
                None if !state.ready => t("Reading power state…").into(),
                None if state.upower => t("On mains power").into(),
                None => state.profiles.as_ref().map(|p| profile_label(&p.active)).unwrap_or_default(),
            }
        };
        let glyph = if classic || batteries.is_empty() { "gauge" } else { "battery" };
        let mono = fonts(cx).mono;
        let head = if classic {
            power_header(glyph, subtitle, palette)
        } else {
            poster_header(subtitle, &mono, palette)
        };

        let mut blocks: Vec<AnyElement> = Vec::new();
        let mut height = PAD * 2.0 + POWER_HEADER_H;
        let mut push = |el: AnyElement, h: f32, blocks: &mut Vec<AnyElement>| {
            blocks.push(el);
            height += GAP + h;
        };

        if !state.ready {
            push(empty_state("gauge", t("Reading power state…"), t("Asking power-profiles-daemon and UPower"), LOADING_H, palette).into_any_element(), LOADING_H, &mut blocks);
        } else {
            let switching = mb.switching.as_ref().map(|(s, _)| s.as_str());
            let profiles = state.profiles.as_ref().filter(|p| !p.available.is_empty());
            let unavailable = || {
                let hint = if cfg!(target_os = "freebsd") {
                    t("FreeBSD has no power-profiles-daemon; powerd(8) sets the processor's speed there")
                } else if state.profiles_error.as_ref().is_some_and(|e| !e.is_empty()) {
                    t("Install and enable power-profiles-daemon to switch profiles")
                } else {
                    t("No profiles reported by the daemon")
                };
                (info_card("gauge", t("Power profiles unavailable"), hint, ERROR_H, palette.warning_amber, card_r, palette), ERROR_H)
            };
            // Classic: the profiles lead.
            if classic {
                let (el, h) = match profiles {
                    Some(p) => classic::profiles_block(p, switching, m, card_r, palette),
                    None => unavailable(),
                };
                push(el, h, &mut blocks);
            }

            if !state.upower {
                push(info_card("battery", t("UPower is not running"), t("Battery details need the upower service"), ERROR_H, palette.warning_amber, card_r, palette), ERROR_H, &mut blocks);
            } else if batteries.is_empty() && classic {
                push(mains_hero(card_r, palette), MAINS_H, &mut blocks);
            } else if classic {
                let (el, h) = classic::batteries_block(&batteries, &mb.history, span, m, mb.limit_busy, card_r, low, palette);
                push(el, h, &mut blocks);
            } else {
                let (giant, gh) = poster_giant(batteries.first().copied(), low, &mono, palette);
                push(giant, gh, &mut blocks);
                for b in batteries.iter().skip(1) {
                    push(other_battery_row(b, low, card_r, &mono, palette), OTHER_BATTERY_H, &mut blocks);
                }
            }

            match (profiles, classic) {
                _ if classic => {}
                (Some(profiles), _) => {
                    let (strip, strip_h) = poster_strip(profiles, switching, batteries.first().copied(), low, &mono, palette);
                    push(strip, strip_h, &mut blocks);
                    let (el, h) = poster_profiles(profiles, switching, m, palette);
                    push(el, h, &mut blocks);
                }
                _ => {
                    let (el, h) = unavailable();
                    push(el, h, &mut blocks);
                }
            }

            for b in batteries.iter().filter(|_| !classic) {
                if let Some(card) = limit_card(b, m, mb.limit_busy, card_r, palette) {
                    push(card, LIMIT_H, &mut blocks);
                }
            }

            if !classic
                && let Some(first) = batteries.first().copied()
                && let Some((card, ch)) = history_card(first, mb.history.get(&first.path), span, card_r, low, palette)
            {
                let col = div()
                    .flex()
                    .flex_col()
                    .gap(px(SECTION_GAP))
                    .child(section(t("Charge history"), palette, None))
                    .child(card);
                push(col.into_any_element(), SECTION_H + SECTION_GAP + ch, &mut blocks);
            }

            if !peripherals.is_empty() {
                let n = peripherals.len();
                let (list, list_h) = if classic {
                    let list = tonal_card(palette.surface_container_low, card_r, palette)
                        .p(px(PERIPH_CARD_PAD_PX))
                        .flex()
                        .flex_col()
                        .gap(px(PERIPH_ROW_GAP_PX))
                        .children(peripherals.iter().map(|d| peripheral_row(d, peripheral_low, palette)));
                    (list, PERIPH_CARD_PAD_PX * 2.0 + PERIPHERAL_H * n as f32 + PERIPH_ROW_GAP_PX * n.saturating_sub(1) as f32)
                } else {
                    let list = div()
                        .flex()
                        .flex_col()
                        .gap(px(PERIPH_SEPARATED_GAP_PX))
                        .children(peripherals.iter().map(|d| poster_peripheral_row(d, peripheral_low, card_r, palette)));
                    (list, PERIPHERAL_H * n as f32 + PERIPH_SEPARATED_GAP_PX * n.saturating_sub(1) as f32)
                };
                push(
                    div().flex().flex_col().gap(px(SECTION_GAP)).child(section(t("Devices"), palette, None)).child(list).into_any_element(),
                    SECTION_H + SECTION_GAP + list_h,
                    &mut blocks,
                );
            }

            let groups = if classic { Vec::new() } else { detail_groups(&batteries, state.profiles.as_ref()) };
            if !groups.is_empty() {
                let (el, h) = details(&groups, mb.details_open, m, card_r, &mono, palette);
                push(el, h, &mut blocks);
            }

            if !classic && profiles.is_some() {
                push(
                    div()
                        .h(px(POSTER_FOOTER_H))
                        .flex_none()
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .min_w(px(0.0))
                                .truncate()
                                .font_family(mono.clone())
                                .text_size(px(text::CAPTION))
                                .text_color(palette.on_surface_variant.hsla())
                                .child(t("Right-click the bar battery to cycle profiles")),
                        )
                        .into_any_element(),
                    POSTER_FOOTER_H,
                    &mut blocks,
                );
            }
        }
        drop((batteries, peripherals));
        drop(mb);
        let shown = self.size_cell.get();
        if (f32::from(shown.height) - height).abs() > RESIZE_EPSILON_PX || (f32::from(shown.width) - width).abs() > RESIZE_EPSILON_PX {
            self.size_cell.set(size(px(width), px(height)));
        }

        // Under the fixed header the blocks scroll when the screen is too
        // short for them (a small laptop, the open *Details*); they keep
        // their size while the panel springs open instead of squeezing.
        let p = &self.p;
        let mut body = div().flex_none().w_full().flex().flex_col();
        for (i, b) in blocks.into_iter().enumerate() {
            body = body.child(div().flex_none().h(px(GAP))).child(div().flex_none().child(reveal(p, i + 1, b)));
        }
        let (handle, bar) = &self.scroll;
        let scroller = div().id("power-scroll").flex_1().min_h(px(0.0)).overflow_y_scroll().track_scroll(handle).child(body);
        div()
            .relative()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .child(div().flex_none().child(reveal(p, 0, head)))
            .child(crate::scrollbar::with_scrollbar(scroller, handle, bar, palette).flex_1().min_h(px(0.0)).flex().flex_col())
            .when_some(status, |el, (ok, msg, _)| el.child(toast(ok, msg, width, palette)))
            .into_any_element()
    }
}

/// Runs blocking work on its own thread and hands the JSON back as text.
fn pending(f: impl FnOnce() -> Result<serde_json::Value, String> + Send + 'static) -> Output {
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("mandara-power-cmd".into()).spawn(move || {
        let _ = tx.send_blocking(f().map(|v| serde_json::to_string_pretty(&v).unwrap_or_default()));
    });
    Output::Pending(rx)
}

fn battery_json(d: &PowerDevice) -> serde_json::Value {
    json!({
        "name": d.display_name(),
        "path": d.path,
        "percentage": d.percentage,
        "state": d.state,
        "rate_w": d.energy_rate,
        "seconds_left": d.time_left(),
        "health": d.health(),
        "energy_full_wh": d.energy_full,
        "energy_full_design_wh": d.energy_full_design,
        "cycles": d.charge_cycles,
        "temperature_c": d.temperature,
        "technology": d.technology,
        "charge_limit": d.threshold,
    })
}

fn switch_profile(target: Option<String>) -> Result<serde_json::Value, String> {
    let state = power::snapshot();
    let profiles = state.profiles.ok_or_else(|| state.profiles_error.unwrap_or_else(|| t("power-profiles-daemon is not running").into()))?;
    let name = match target {
        Some(n) => n,
        None => profiles.next().map(str::to_string).ok_or_else(|| t("No profiles reported by the daemon").to_string())?,
    };
    if profiles.active != name {
        power::execute(power::plan_set_profile(&profiles, &name)?)?;
    }
    Ok(json!({ "previous": profiles.active, "active": name }))
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Power"), tk("Power profiles, battery health and charge history"), None), |window, cx, panel_cx| {
        let m = shared(cx);
        let bar_m = m.clone();
        let bar = fn_view(
            None,
            move |palette, window, cx| {
                let pulse = critical_pulse(window, cx).map(Pulse::Critical).or_else(|| charging_pulse(&bar_m, window, cx).map(Pulse::Charging));
                // `[plugins.settings.power]`: the charge beside the battery, and
                // whether a battery that needs nothing keeps its chip.
                let (show_percent, hide_charged) = {
                    let settings = &crate::state::config(cx).read(cx).get().plugins;
                    (settings.setting(ID, "bar_percent", true), settings.setting(ID, "hide_when_charged", false))
                };
                if hide_charged && bar_m.borrow().state.batteries().next().is_some_and(charged) {
                    return div().into_any_element();
                }
                chip_view(&bar_m, palette, window, pulse, low_percent(cx), show_percent)
            },
            window,
            cx,
        );
        let first_w = if crate::state::config(cx).read(cx).get().power.panel_style == PowerPanelStyle::Classic { CLASSIC_W } else { POSTER_W };
        let size_cell = Rc::new(Cell::new(size(px(first_w), px(PAD * 2.0 + POWER_HEADER_H + GAP + LOADING_H))));
        let view = View { p: panel_cx.clone(), m: m.clone(), size_cell: size_cell.clone(), scroll: (gpui::ScrollHandle::new(), crate::scrollbar::ScrollbarState::new()) };
        let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
        let cycle_m = m.clone();
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: size_cell }),
            on_secondary_click: Some(Rc::new(move |_, cx| {
                let next = cycle_m.borrow().state.profiles.as_ref().and_then(|p| p.next().map(str::to_string));
                if let Some(next) = next {
                    set_profile(&cycle_m, next, cx);
                }
            })),
            ..PluginInstance::empty()
        }
    });
    r.command(
        ID,
        CommandSpec::new_output("power status", tk("Power profile, batteries and peripheral batteries (JSON)"), |_, _| Ok(pending(|| Ok(super::json(power::snapshot()))))),
    );
    r.command(
        ID,
        CommandSpec::new_output("power profile", tk("Show the power profile, or switch to one (polkit may ask)"), |a, _| {
            let target = a.get(0).map(str::to_string);
            Ok(pending(move || match target {
                None => {
                    let s = power::snapshot();
                    let p = s.profiles.ok_or_else(|| s.profiles_error.unwrap_or_default())?;
                    Ok(json!({ "active": p.active, "available": p.available, "holds": p.holds, "degraded": p.degraded }))
                }
                Some(name) => switch_profile(Some(name)),
            }))
        })
        .arg(ArgSpec::optional("profile", ArgKind::String, tk("profile to switch to")).choices(&["performance", "balanced", "power-saver"]))
        .example("power profile balanced"),
    );
    r.command(ID, CommandSpec::new_output("power cycle", tk("Switch to the next power profile"), |_, _| Ok(pending(|| switch_profile(None)))));
    r.command(
        ID,
        CommandSpec::new_output("power battery", tk("Battery health, cycles, rate and time estimates (JSON)"), |_, _| {
            Ok(pending(|| Ok(serde_json::Value::Array(power::snapshot().batteries().map(battery_json).collect()))))
        }),
    );
    r.command(
        ID,
        CommandSpec::new_output("power history", tk("Charge history of the first battery (JSON samples)"), |a, _| {
            let hours = match a.get(0) {
                Some(_) => a.int(0)?,
                None => DEFAULT_HISTORY_HOURS,
            }
            .clamp(HISTORY_HOURS_RANGE.0, HISTORY_HOURS_RANGE.1);
            Ok(pending(move || {
                let s = power::snapshot();
                let b = s.batteries().next().ok_or_else(|| t("No battery").to_string())?;
                let points = power::history(&b.path, "charge", hours_span(hours), HISTORY_RESOLUTION)?;
                Ok(json!({ "battery": b.display_name(), "hours": hours, "samples": points }))
            }))
        })
        .arg(ArgSpec::optional("hours", ArgKind::Integer, tk("time span in hours (1–48)")))
        .example("power history 6"),
    );
    r.command(
        ID,
        CommandSpec::new_output("power charge-limit", tk("Turn the battery charge limit on or off (UPower 1.90+, polkit may ask)"), |a, _| {
            let enabled = a.bool(0)?;
            Ok(pending(move || {
                let s = power::snapshot();
                let b = s.batteries().find(|b| b.threshold.is_some()).or_else(|| s.batteries().next()).ok_or_else(|| t("No battery").to_string())?;
                power::execute(power::plan_charge_limit(b, enabled)?)?;
                Ok(json!({ "battery": b.display_name(), "charge_limit": enabled }))
            }))
        })
        .arg(ArgSpec::required("state", ArgKind::Bool, tk("on / off")))
        .example("power charge-limit on"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_services::power::{Profile, Threshold};

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration_text(30), "1 min");
        assert_eq!(duration_text(0), "< 1 min");
        assert_eq!(duration_text(45 * 60), "45 min");
        assert_eq!(duration_text(2 * 3600 + 5 * 60), "2 h 05 min");
    }

    #[test]
    fn the_ring_names_the_state_in_one_word() {
        let state = |state| PowerDevice { state, ..Default::default() };
        assert_eq!(state_short(&state(ChargeState::PendingCharge)), "Not charging");
        assert_eq!(state_short(&state(ChargeState::FullyCharged)), "Full");
        assert_eq!(state_short(&state(ChargeState::Discharging)), "On battery");
        // Every word fits the ring's inner width at the gauge's text size.
        for st in [ChargeState::Charging, ChargeState::Discharging, ChargeState::FullyCharged, ChargeState::Empty, ChargeState::PendingCharge, ChargeState::PendingDischarge, ChargeState::Unknown] {
            let word = state_short(&state(st));
            assert!(word.chars().count() <= 12, "{word:?} is longer than the ring holds");
        }
    }

    #[test]
    fn a_battery_doing_nothing_is_charged_but_one_at_work_is_not() {
        let state = |state| PowerDevice { state, ..Default::default() };
        assert!(charged(&state(ChargeState::FullyCharged)));
        assert!(charged(&state(ChargeState::PendingCharge)), "plugged in, held at its charge limit: nothing moves");
        assert!(!charged(&state(ChargeState::Charging)));
        assert!(!charged(&state(ChargeState::Discharging)));
        assert!(!charged(&state(ChargeState::Empty)));
    }

    #[test]
    fn estimates_follow_direction() {
        let mut d = PowerDevice { state: ChargeState::Discharging, time_to_empty: 3600, time_to_full: 600, ..Default::default() };
        assert_eq!(estimate_text(&d).as_deref(), Some("1 h 00 min left"));
        d.state = ChargeState::Charging;
        assert_eq!(estimate_text(&d).as_deref(), Some("Full in 10 min"));
        d.time_to_full = 0;
        assert_eq!(estimate_text(&d), None);
    }

    #[test]
    fn the_time_line_never_shows_a_made_up_estimate() {
        let mut d = PowerDevice { state: ChargeState::Discharging, ..Default::default() };
        assert_eq!(time_line(&d).as_deref(), Some("Estimating…"));
        d.time_to_empty = 3 * 3600 + 49 * 60;
        assert_eq!(time_line(&d).as_deref(), Some("3 h 49 min left"));
        d.state = ChargeState::FullyCharged;
        assert_eq!(time_line(&d).as_deref(), Some("On mains power"));
        // Held at the charge limit with no estimate: mains power, never
        // "Estimating…" (both styles show this line).
        d = PowerDevice { state: ChargeState::PendingCharge, ..Default::default() };
        assert_eq!(time_line(&d).as_deref(), Some("On mains power"));
        d.state = ChargeState::Unknown;
        assert_eq!(time_line(&d), None);
    }

    #[test]
    fn the_open_details_chevron_points_down_in_both_directions() {
        // Screen coordinates (y grows down): the closed chevron points to
        // the reading end, the open one down.
        let turned = |(x, y): (f32, f32), a: f32| (x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos());
        for (rtl, closed) in [(false, (1.0, 0.0)), (true, (-1.0, 0.0))] {
            assert_eq!(fold_chevron_turn(false, rtl), 0.0);
            let (x, y) = turned(closed, fold_chevron_turn(true, rtl));
            assert!(x.abs() < 1e-6 && (y - 1.0).abs() < 1e-6, "rtl={rtl}: ({x}, {y})");
        }
    }

    #[test]
    fn profiles_have_labels_and_icons() {
        assert_eq!(profile_label("power-saver"), "Power saver");
        assert_eq!(profile_icon("performance"), "zap");
        assert_eq!(profile_icon("custom"), "gauge");
        assert_eq!(profile_label("custom"), "custom");
        assert!(degraded_text("lap-detected").contains("lap"));
    }

    fn profiles(names: &[&str], active: &str) -> Profiles {
        let p = |n: &&str| Profile { name: n.to_string(), driver: "multiple".into(), cpu_driver: Some("intel_pstate".into()), platform_driver: Some("platform_profile".into()) };
        Profiles { active: active.into(), available: names.iter().map(p).collect(), ..Default::default() }
    }

    #[test]
    fn drivers_live_in_the_details() {
        let b = PowerDevice { kind: DeviceKind::Battery, state: ChargeState::Discharging, energy_rate: 9.6, energy: 38.8, energy_full_design: 61.8, voltage: 12.4, charge_cycles: Some(214), temperature: Some(31.5), ..Default::default() };
        let p = profiles(&["power-saver", "balanced", "performance"], "balanced");
        let groups = detail_groups(&[&b], Some(&p));
        assert_eq!(groups.len(), 2);
        let battery: Vec<&str> = groups[0].rows.iter().map(|(l, _)| *l).collect();
        assert_eq!(battery, ["Power draw", "Energy now", "Design capacity", "Voltage", "Cycles", "Temperature"]);
        let values: Vec<&str> = groups[1].rows.iter().map(|(_, v)| v.as_str()).collect();
        assert_eq!(values, ["intel_pstate", "platform_profile", "multiple"]);
        // A desktop: drivers only.
        assert_eq!(detail_groups(&[], Some(&p)).len(), 1);
        assert!(detail_groups(&[], None).is_empty());
    }

    #[test]
    fn a_read_only_limit_is_a_detail_and_a_switchable_one_is_not() {
        let mut b = PowerDevice { kind: DeviceKind::Battery, threshold: Some(Threshold { supported: false, enabled: true, start: None, end: Some(80) }), ..Default::default() };
        let rows = &detail_groups(&[&b], None)[0].rows;
        assert_eq!(rows[0].0, "Charge limit");
        assert!(rows[0].1.contains("80%") && rows[0].1.contains("read-only"));
        b.threshold = Some(Threshold { supported: true, enabled: true, start: Some(60), end: Some(80) });
        assert!(detail_groups(&[&b], None).is_empty());
        assert_eq!(limit_text(Some(60), Some(80)), "Stops at 80%, resumes below 60%");
    }

    fn pt(time: u32, value: f64) -> HistoryPoint {
        HistoryPoint { time, value, state: ChargeState::Discharging }
    }

    #[test]
    fn the_curve_joins_samples_and_ends_at_the_live_charge() {
        let span = Duration::from_secs(400);
        // Samples at 600 (80 %) and 800 (60 %); now = 1000 with 50 % live.
        let c = charge_curve(&[pt(600, 80.0), pt(800, 60.0)], 1000, span, 5, Some(50.0));
        assert_eq!(c, vec![Some(0.8), Some(0.7), Some(0.6), Some(0.55), Some(0.5)]);
        // Nothing before the first sample is invented.
        let c = charge_curve(&[pt(900, 40.0)], 1000, span, 5, None);
        assert_eq!(c, vec![None, None, None, Some(0.4), Some(0.4)]);
        // No history, no curve.
        assert!(charge_curve(&[], 1000, span, 5, Some(50.0)).is_empty());
        // Samples from the future (clock skew) are ignored.
        assert!(charge_curve(&[pt(2000, 40.0)], 1000, span, 5, None).is_empty());
    }

    #[test]
    fn the_curve_reads_between_samples_and_respects_gaps() {
        let c = [None, Some(0.2), Some(0.6)];
        assert_eq!(curve_at(&c, 0.0), None);
        assert_eq!(curve_at(&c, 0.5), Some(0.2));
        assert!((curve_at(&c, 0.75).unwrap() - 0.4).abs() < 1e-6);
        assert_eq!(curve_at(&c, 1.0), Some(0.6));
        assert_eq!(curve_at(&[], 0.5), None);
    }

    #[test]
    fn breathing_is_gentle_and_periodic() {
        assert!((breath(0.0, 2.4, 0.45) - 1.0).abs() < 1e-6);
        assert!((breath(1.2, 2.4, 0.45) - 0.45).abs() < 1e-6);
        assert!((breath(2.4, 2.4, 0.45) - 1.0).abs() < 1e-5);
        for i in 0..100 {
            let a = breath(i as f32 * 0.07, 2.4, 0.45);
            assert!((0.45..=1.0).contains(&a));
        }
    }

    #[test]
    fn spec_tiles_chunk_three_across_with_long_values_alone() {
        let row = |v: &str| ("Label", v.to_string());
        let rows: Vec<(&'static str, String)> = ["a", "b", "c", "d", "e"].into_iter().map(row).collect();
        let chunks = tile_chunks(&rows);
        assert_eq!(chunks.iter().map(|c| c.len()).collect::<Vec<_>>(), [3, 2]);
        let long = "Stops at 80%, resumes below 60% · set by firmware or root (read-only)";
        let rows: Vec<(&'static str, String)> = vec![row("a"), row("b"), row(long), row("c")];
        let chunks = tile_chunks(&rows);
        assert_eq!(chunks.iter().map(|c| c.len()).collect::<Vec<_>>(), [2, 1, 1]);
        assert_eq!(chunks[1][0].1, long);
    }

    #[test]
    fn critical_is_low_only_while_discharging() {
        let mut d = PowerDevice { percentage: 12.0, state: ChargeState::Discharging, ..Default::default() };
        assert!(critical_low(&d, 20.0));
        d.state = ChargeState::Charging;
        assert!(!critical_low(&d, 20.0), "charging low is not critical");
        d.state = ChargeState::Discharging;
        d.percentage = 79.0;
        assert!(!critical_low(&d, 20.0));
    }

    #[test]
    fn the_health_line_carries_capacity_and_the_worn_word() {
        let worn = PowerDevice { energy_full: 31.2, energy_full_design: 42.0, technology: "Li-ion".into(), ..Default::default() };
        assert_eq!(health_sub(&worn), "Worn · 31.2 / 42.0 Wh");
        assert_eq!(battery_fig(&worn).as_deref(), Some("Li-ion"));
        let healthy = PowerDevice { energy_full: 38.9, energy_full_design: 42.0, charge_cycles: Some(412), ..Default::default() };
        assert_eq!(health_sub(&healthy), "38.9 / 42.0 Wh");
        assert_eq!(battery_fig(&healthy).as_deref(), Some("412 cycles"));
        assert_eq!(health_sub(&PowerDevice::default()), "");
    }
}
