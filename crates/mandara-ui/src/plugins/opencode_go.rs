//! OpenCode Go: how much of your OpenCode Go (Zen) plan is left. The bar
//! chip reports one limit at a glance (a five-hour, weekly or monthly
//! percentage, amber and then coral as it runs out); the panel breaks all
//! three down with meters, reset countdowns and the headroom left per day.
//!
//! Data comes from `GET https://opencode.ai/zen/go/v1/usage`
//! ([`mandara_services::opencode_go`]) with the key saved in the desktop
//! keyring. One shared poller serves every surface, so ten chips on three
//! monitors still cost one request per cycle, and it only runs while one of
//! them is on screen. A poll is due every `refresh_seconds`; when a meter is
//! close to its ceiling the cycle shortens, because a stale number there
//! would mislead, and a failing poll backs off instead of hammering a
//! service that may be throttling or down. Settings
//! (`[plugins.settings.opencode-go]`): `refresh_seconds`, `bar_limit`,
//! `alert_poll`. Commands: `opencode-go status`, `opencode-go refresh`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, SharedString, Styled, Task, Window, div, prelude::FluentBuilder as _, px, size,
};
use mandara_core::ToGpui as _;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::credentials::{Access, Key, Keyring, Provider, Store as _};
use mandara_services::opencode_go::{self as svc, Fetch, Kind, Window as Meter};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::bar_chip;
use super::model_view as fn_view;
use super::panel_fx::{self, HEADER_H, empty_state, glass_card, header, readable, redraw_in};
use crate::bidi::Bidi as _;
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{icon_button, reveal, text, tokens};

pub const ID: &str = "opencode-go";

// ── Layout ───────────────────────────────────────────────────────────────

const PANEL_W: f32 = 426.0;
const PAD: f32 = 14.0;
const GAP: f32 = tokens::MD;
/// A limit's card: its padding, the label row, the meter bar and the note
/// row under it, with the two gaps between.
const CARD_PAD_PX: f32 = 12.0;
const CARD_HEAD_H: f32 = 22.0;
const CARD_METER_H: f32 = 6.0;
const CARD_NOTE_H: f32 = 16.0;
const CARD_GAP_PX: f32 = tokens::SM;
const CARD_INNER_GAP_PX: f32 = 8.0;
const CARD_H: f32 = CARD_PAD_PX * 2.0 + CARD_HEAD_H + CARD_METER_H + CARD_NOTE_H + CARD_INNER_GAP_PX * 2.0;
const CARDS_GAP: f32 = tokens::SM;
/// The percentage at the head of a card.
const PERCENT_PX: f32 = 20.0;
/// A failed poll's line.
const NOTE_H: f32 = 32.0;
const NOTE_ICON_PX: f32 = 13.0;
const NOTE_GAP_PX: f32 = 6.0;
const EMPTY_H: f32 = 150.0;
const REFRESH_BTN_PX: f32 = 30.0;
/// Bar chip: the glyph and its gap to the reading.
const CHIP_ICON_PX: f32 = 15.0;
const CHIP_GAP_PX: f32 = 5.0;
const CHIP_MUTED_ALPHA: f32 = 0.5;
/// Room a chip reading may take before it ellipsizes.
const CHIP_LABEL_W_PX: f32 = 64.0;
const SIZE_EPSILON_PX: f32 = 0.5;

// ── Timing ───────────────────────────────────────────────────────────────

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

// ── Settings ─────────────────────────────────────────────────────────────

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

// ── Model ────────────────────────────────────────────────────────────────

/// One limit's labels, formatted once per tick rather than per frame.
struct Row {
    label: SharedString,
    used: SharedString,
    reset: SharedString,
    headroom: SharedString,
}

/// What one worker pass found.
enum Outcome {
    Meters(Vec<Meter>),
    /// No key is saved yet.
    KeyMissing,
    /// The key, the network or the service failed; the sentence says which.
    Unavailable(String),
    /// Upstream asked us to wait this many seconds.
    Throttled(u64),
}

struct Model {
    meters: Vec<Meter>,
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
    views: panel_fx::ViewSet,
}

impl Model {
    fn new() -> Self {
        Self {
            meters: Vec::new(),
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
            views: panel_fx::ViewSet::default(),
        }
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

    /// Whether a poll is due, or a setting the cycle follows changed.
    fn due(&self, s: Settings) -> bool {
        if self.settings.map(Settings::cycle) != Some(s.cycle()) {
            return true;
        }
        self.checked_at.is_none_or(|at| at.elapsed() >= self.next_wait(s))
    }

    /// Folds one poll in. A failure keeps the last numbers on screen: they
    /// are still the last thing upstream said, and the note dates them.
    fn absorb(&mut self, outcome: Outcome, s: Settings) {
        self.settings = Some(s);
        self.polling = false;
        self.checked_at = Some(Instant::now());
        self.rows_at = None;
        match outcome {
            Outcome::Meters(meters) => {
                self.meters = meters;
                self.needs_key = false;
                self.error = None;
                self.failures = 0;
                self.limited_until = None;
            }
            Outcome::KeyMissing => {
                self.meters.clear();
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
            "error": self.error,
            "checked_secs_ago": self.checked_at.map(|at| at.elapsed().as_secs()),
            "next_check_in_s": self.settings.map_or(0, |s| {
                self.next_wait(s).saturating_sub(self.checked_at.map_or(Duration::ZERO, |at| at.elapsed())).as_secs()
            }),
            "meters": self.meters,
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

/// One worker pass: the key from the desktop keyring, then one request.
fn poll_once(key: &Key) -> Outcome {
    match Keyring.read(key, Access::Quiet) {
        Ok(Some(secret)) => match svc::fetch(&secret) {
            Fetch::Meters(meters) => Outcome::Meters(meters),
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

/// Polls the meters off the UI thread when due (or `force`d): one request
/// per cycle however many surfaces are open, and none at all without a key.
fn poll(m: &Shared, force: bool, cx: &mut App) {
    let s = live_settings(cx);
    {
        let mut mb = m.borrow_mut();
        if mb.polling || !(force || mb.due(s)) {
            return;
        }
        mb.polling = true;
    }
    m.borrow().views.notify(cx);
    let m = m.clone();
    let key = key();
    cx.spawn(async move |cx| {
        let (tx, rx) = async_channel::bounded(1);
        let _ = std::thread::Builder::new().name("mandara-opencode-go".into()).spawn(move || {
            let _ = tx.send_blocking(poll_once(&key));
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

/// Marks a view as on screen and keeps polling while any is: the cycle the
/// settings and the last answer ask for, or a backoff after failures.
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
            m.borrow_mut().poller = None;
        }
    }));
}

// ── Pieces ───────────────────────────────────────────────────────────────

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

/// One limit: its name and percentage, its meter, and when it starts over.
fn card(meter: &Meter, row: &Row, palette: &MandaraPalette) -> AnyElement {
    let tone = tone_of(meter, palette);
    let muted = palette.on_surface_variant;
    let accent = readable(palette.primary, palette);
    let state: SharedString = if meter.exhausted { t("At the limit").into() } else { row.headroom.clone() };
    glass_card(palette)
        .h(px(CARD_H))
        .flex_none()
        .p(px(CARD_PAD_PX))
        .flex()
        .flex_col()
        .gap(px(CARD_INNER_GAP_PX))
        .child(
            div()
                .h(px(CARD_HEAD_H))
                .flex_none()
                .row()
                .items_center()
                .gap(px(CARD_GAP_PX))
                .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).child(row.label.clone()))
                .child(
                    div()
                        .flex_none()
                        .row()
                        .items_center()
                        .gap(px(CHIP_GAP_PX))
                        .font_features(tabular_nums())
                        .text_size(px(PERCENT_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .line_height(gpui::relative(1.0))
                        .text_color(tone.hsla())
                        .child(row.used.clone()),
                ),
        )
        .child(panel_fx::meter(meter.fraction(), CARD_METER_H, accent, tone, palette))
        .child(
            div()
                .h(px(CARD_NOTE_H))
                .flex_none()
                .row()
                .items_center()
                .justify_between()
                .gap(px(CARD_GAP_PX))
                .text_size(px(text::LABEL))
                .text_color(muted.hsla())
                .child(div().min_w(px(0.0)).truncate().child(row.reset.clone()))
                .child(
                    div()
                        .flex_none()
                        .when(meter.exhausted, |el| el.text_color(tone.hsla()).font_weight(FontWeight::SEMIBOLD))
                        .child(state),
                ),
        )
        .into_any_element()
}

/// A quiet line above the cards: why the last poll failed.
fn note(message: String, palette: &MandaraPalette) -> AnyElement {
    let tint = readable(palette.urgent_coral, palette);
    div()
        .h(px(NOTE_H))
        .flex_none()
        .px(px(CARD_PAD_PX))
        .row()
        .items_center()
        .gap(px(NOTE_GAP_PX))
        .text_size(px(text::LABEL))
        .text_color(palette.on_surface_variant.hsla())
        .child(icon("alert", NOTE_ICON_PX, tint))
        .child(div().min_w(px(0.0)).truncate().child(message))
        .into_any_element()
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
            let (fresh, needs_key) = {
                let mb = m.borrow();
                (mb.checked_at.is_some_and(|at| at.elapsed() < PANEL_FRESH), mb.needs_key)
            };
            // Opening the panel asks for current numbers, and for a key
            // saved in Studio since the last check; a panel that is already
            // current costs no request. Refresh asks for them now.
            let first = !std::mem::replace(&mut m.borrow_mut().opened, true);
            poll(m, first && (!fresh || needs_key), cx);
            let watch = m.borrow().close_watch.clone();
            if !watch.get() {
                let closed = m.clone();
                super::processes::on_panel_close(&self.p, &watch, cx, move |_| closed.borrow_mut().opened = false);
            }
            redraw_in(PANEL_TICK, window, cx);
        }
        let now = now_unix();
        // The label cache follows the tick, not the frame rate.
        {
            let mut mb = m.borrow_mut();
            mb.rows(now);
        }
        let mb = m.borrow();
        let checked = mb.checked_at.map(|at| tf("checked {span} ago", &[("span", &panel_fx::duration_short(at.elapsed().as_secs() as i64))]));
        let subtitle = if mb.needs_key {
            t("Add your key in Studio").to_string()
        } else if mb.polling || mb.checked_at.is_none() {
            t("Checking…").to_string()
        } else {
            checked.unwrap_or_else(|| t("Checking…").to_string())
        };
        let error = mb.error.clone();
        let accent = if mb.tight() { readable(palette.urgent_coral, palette) } else { readable(palette.primary, palette) };
        let refresh = {
            let m = m.clone();
            icon_button("opencode-go-refresh", "refresh", REFRESH_BTN_PX, palette.on_surface_variant, None, move |_, cx| poll(&m, true, cx)).into_any_element()
        };
        let head = header("gauge", accent, t("OpenCode Go"), subtitle, palette, Some(refresh));
        let (content, content_h) = if mb.meters.is_empty() {
            let (glyph, title, hint) = if mb.needs_key {
                ("key", t("Add your OpenCode Go key"), t("Studio → Plugins → OpenCode Go"))
            } else if error.is_some() {
                ("alert", t("The meters couldn't be read"), t("Press Refresh to try again"))
            } else {
                ("gauge", t("Reading your plan…"), t("The meters fill in as soon as opencode.ai answers"))
            };
            (empty_state(glyph, title, hint, EMPTY_H, palette).into_any_element(), EMPTY_H)
        } else {
            let cards: Vec<AnyElement> = mb.meters.iter().zip(&mb.rows).map(|(meter, row)| card(meter, row, palette)).collect();
            let height = CARD_H * cards.len() as f32 + CARDS_GAP * cards.len().saturating_sub(1) as f32;
            (div().flex().flex_col().gap(px(CARDS_GAP)).children(cards).into_any_element(), height)
        };
        // A note only fits a panel that has cards to sit above.
        let message = (!mb.meters.is_empty()).then_some(error).flatten();
        drop(mb);
        let note_h = message.as_ref().map_or(0.0, |_| NOTE_H + GAP);
        let height = PAD * 2.0 + HEADER_H + GAP + content_h + note_h;
        if (f32::from(self.size_cell.get().height) - height).abs() > SIZE_EPSILON_PX {
            self.size_cell.set(size(px(PANEL_W), px(height)));
        }
        let p = &self.p;
        div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(reveal(p, 0, head))
            .when_some(message, |el, line| el.child(reveal(p, 1, note(line, palette))))
            .child(reveal(p, 2, content))
            .into_any_element()
    }
}

// ── Bar chip ─────────────────────────────────────────────────────────────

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
            .into_any_element(),
        None => glyph.into_any_element(),
    }
}

// ── Commands ─────────────────────────────────────────────────────────────

/// The meters, read once on this thread for a command that has no model.
fn fetch_now() -> Output {
    let key = key();
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("mandara-opencode-go-cmd".into()).spawn(move || {
        let reply = match poll_once(&key) {
            Outcome::Meters(meters) => Ok(json!({ "meters": meters }).to_string()),
            Outcome::KeyMissing => Ok(json!({ "needs_key": true, "meters": [] }).to_string()),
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
            let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(PAD * 2.0 + HEADER_H + GAP + EMPTY_H))));
            let view = View { p: panel_cx.clone(), m, size_cell: size_cell.clone() };
            let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
            PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view: panel, size: size_cell }), ..PluginInstance::empty() }
        },
    );
    r.command(
        ID,
        CommandSpec::new_output("opencode-go status", tk("The OpenCode Go meters, as last polled"), |_, cx| {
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

    fn base() -> Settings {
        Settings { refresh: Duration::from_secs(DEFAULT_REFRESH_SECS as u64), alert_poll: true, bar_limit: Some(Kind::Rolling) }
    }

    /// The cycle follows the settings; a limit near its ceiling shortens it,
    /// and only then.
    #[test]
    fn a_limit_near_its_ceiling_shortens_the_cycle() {
        let mut m = Model::new();
        let s = base();
        m.absorb(Outcome::Meters(vec![meter(Kind::Rolling, 10.0, Some(3_600)), meter(Kind::Weekly, 40.0, Some(86_400))]), s);
        assert_eq!(m.cadence(s), Duration::from_secs(DEFAULT_REFRESH_SECS as u64), "normal use keeps the interval");
        m.absorb(Outcome::Meters(vec![meter(Kind::Rolling, 10.0, Some(3_600)), meter(Kind::Weekly, 95.0, Some(86_400))]), s);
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
        m.absorb(Outcome::Meters(Vec::new()), s);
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
        m.absorb(Outcome::Meters(vec![meter(Kind::Rolling, 3.0, None)]), s);
        assert_eq!(m.next_wait(s), s.refresh);
        assert!(m.limited().is_none());
    }

    /// A failure keeps the last numbers — they are the last thing upstream
    /// said — while a missing key empties them.
    #[test]
    fn a_failure_keeps_the_numbers_and_a_missing_key_clears_them() {
        let mut m = Model::new();
        let s = base();
        m.absorb(Outcome::Meters(vec![meter(Kind::Rolling, 12.0, Some(60))]), s);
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
        m.absorb(Outcome::Meters(vec![meter(Kind::Rolling, 1.0, None)]), s);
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
}
