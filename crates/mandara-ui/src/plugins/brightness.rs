//! Brightness plugin: a sun in the bar and a poster panel — the first
//! display as one giant word with its level, a primary strip spotlighting
//! it, one separated slider card per display (the machine's own panel
//! backlight and every external monitor that answers DDC/CI), plus the
//! reason when DDC/CI can't be reached (the `i2c-dev` module, the `i2c`
//! group).
//!
//! Cost, which is why this plugin owns no sampler of its own:
//!
//! - The bar reads [`crate::osd::brightness_level`], the level the shell
//!   already keeps for the brightness keys and the OSD (fed by the kernel's
//!   sysfs notification, no polling). Scroll and click go through
//!   [`crate::osd::set_brightness`], so the keys, the OSD, quick settings and
//!   this bar item always agree.
//! - A monitor read blocks for about 100 ms (the MCCS reply delays), so the
//!   per-display levels are read only while the panel is on screen: once
//!   when it opens, then every `refresh_s` (default 5 s), off the UI thread,
//!   and never right after a write. Closed, the panel drops the list and its
//!   task, leaving nothing resident.
//! - Sliders write through [`crate::slider_model`]: one write in flight per
//!   display, the newest value queued, so a drag can't flood a monitor.
//!
//! Settings (`[plugins.settings.brightness]`): `bar_level` (the percentage
//! beside the icon) and `refresh_s` (how often an open panel re-reads the
//! external monitors).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{AnyElement, App, Div, FontWeight, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, ScrollDelta, ScrollEvent, SharedString, Styled as _, Task, Window, canvas, div, prelude::FluentBuilder as _, px, size};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::backlight::{self, Backlight};
use mandara_services::ddc::{self, Access, DdcMonitor};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::fn_view;
use super::panel_fx::{BADGE_APP, BadgeFit, ViewSet, big_slider, percent_text, readable, rim, shape_badge};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{reveal, text, tokens};

pub const ID: &str = "brightness";

//
// Material 3 Expressive: tonal cards with generous radii, grouped rows
// without dividers, one strong tone (the header's glyph seat), and a hero
// card for the first display.

/// Poster width, as in Fetch / Translator / CI / Clock.
const PANEL_W: f32 = 500.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Panel height before the first layout pass.
const INITIAL_PANEL_H_PX: f32 = 420.0;
/// Outer cards: their Material Expressive radius and padding, the gap
/// between a card's label row and its slider, and a card's height
/// (padding, label row, gap, slider).
const CARD_RADIUS: f32 = 20.0;
const CARD_PAD: f32 = tokens::MD + 2.0;
const CARD_GAP: f32 = tokens::SM;
const HEAD_H_PX: f32 = 44.0;
/// The height `big_slider` draws itself at.
const SLIDER_H: f32 = 40.0;
const CARD_H_PX: f32 = CARD_PAD * 2.0 + HEAD_H_PX + CARD_GAP + SLIDER_H;
/// A display card's shape badge and title size.
const BADGE_PX: f32 = 36.0;
const ROW_TITLE_TEXT_PX: f32 = text::BODY + 0.5;
/// The header: its height, arch badge and the gap to the titles.
const HEADER_H_PX: f32 = 36.0;
const HEADER_BADGE_PX: f32 = 32.0;
const HEADER_TURN: u32 = 0;
const HEADER_GAP: f32 = tokens::MD;
const HEADER_TITLE_GAP_PX: f32 = 2.0;
// Poster blocks (giant word, primary strip, eyebrows, footer), sized
// like the shipped posters.
const EYEBROW_H_PX: f32 = 16.0;
/// The giant word: eyebrow gap, leading, the character-width estimate
/// that sizes it to the panel, and the sub-row under it with its tick.
const GIANT_EYEBROW_GAP_PX: f32 = tokens::SM;
const GIANT_LEADING: f32 = 1.15;
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_MIN_PX: f32 = 20.0;
const GIANT_MAX_PX: f32 = 44.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H_PX: f32 = 18.0;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
/// The strip: padding, radius, its big figure (width reserved for the
/// longest percent, "100%", so dragging never shifts the pill), the
/// statement pill, the side figure, and the shape bleeding off its
/// corner clear of the figure. Eyebrows and the side sub are written in
/// the ink at this alpha.
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_EYEBROW_H_PX: f32 = 16.0;
const STRIP_BIG_PX: f32 = 40.0;
const STRIP_BIG_ROW_H_PX: f32 = 44.0;
const STRIP_MAIN_H_PX: f32 = STRIP_EYEBROW_H_PX + tokens::XS + STRIP_BIG_ROW_H_PX;
const STRIP_PILL_TEXT_PX: f32 = 13.0;
const STRIP_PILL_PAD_X_PX: f32 = 14.0;
const STRIP_PILL_ROW_H_PX: f32 = 34.0;
const STRIP_PILL_GAP_PX: f32 = tokens::SM;
const STRIP_MAIN_WRAPPED_H_PX: f32 = STRIP_MAIN_H_PX + STRIP_PILL_GAP_PX + STRIP_PILL_ROW_H_PX;
const STRIP_SIDE_BIG_PX: f32 = 34.0;
const STRIP_SIDE_SUB_PX: f32 = 9.5;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
const STRIP_BIG_CHAR_W: f32 = 0.7;
const STRIP_BIG_FIXED_W_PX: f32 = 118.0;
const STRIP_PILL_CHAR_W: f32 = 0.5;
const STRIP_SIDE_EST_W: f32 = 100.0;
const STRIP_TINT_ALPHA: f32 = 0.62;
/// The strip's retarget spring: duration, travel and starting opacity.
const STRIP_ANIM: Duration = Duration::from_millis(420);
const ANIM_OFFSET_PX: f32 = 6.0;
const ANIM_MIN_OPACITY: f32 = 0.35;
/// Footer hint row height.
const FOOTER_H_PX: f32 = 28.0;
/// A BODY_S note line's leading and height, and how many characters fit a
/// line: a conservative average across scripts (Latin fits more, wide
/// scripts fewer), so the panel reserves enough room for a wrapped note.
const NOTE_LEADING: f32 = 1.5;
const NOTE_LINE_H: f32 = 18.0;
const NOTE_CHARS_PER_LINE: f32 = 30.0;
const NOTE_MAX_LINES: usize = 5;

const BAR_ICON_PX: f32 = 15.0;
const BAR_GAP_PX: f32 = 5.0;
/// How often an open panel re-reads the external monitors (`refresh_s`).
pub const REFRESH_S_RANGE: (i64, i64) = (2, 60);
pub const DEFAULT_REFRESH_S: i64 = 5;
/// The percentage beside the bar icon (`bar_level`).
pub const DEFAULT_BAR_LEVEL: bool = true;
/// A monitor read costs about 100 ms on its thread; a write is finishing,
/// so don't read over it (the monitor would see two conversations at once).
const AFTER_WRITE: Duration = Duration::from_millis(1500);
/// The bar's own DDC/CI read for a machine with no backlight: a level that
/// changes elsewhere (the keys) arrives through the shell's own state, so this
/// is a fallback, not a poll.
const FIRST_READ_EVERY: Duration = Duration::from_secs(30);
/// A view that rendered within this window still counts as on screen.
const SEEN: Duration = Duration::from_millis(1500);
/// The backlight's level is re-read from sysfs at most this often, so a
/// slider drag (a render per pointer event) doesn't read a file per frame.
const LEVEL_CACHE: Duration = Duration::from_millis(200);
/// How often a machine without a backlight looks for one again.
const SCAN_EVERY: Duration = Duration::from_secs(10);
/// Percent per whole, and the fraction one step of the scroll wheel moves.
const PERCENT: f32 = 100.0;
const SCROLL_STEP: f32 = 0.05;
/// A wheel notch in logical pixels, so a touchpad's pixels become a step.
const SCROLL_PX_PER_LINE: f32 = 40.0;
const SCROLL_DEAD_ZONE: f32 = 0.01;

/// Which hardware a row drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    BuiltIn,
    External,
}

/// One row of the panel.
#[derive(Clone, Debug, PartialEq)]
struct Display {
    /// The sysfs device name (built-in) or the connector (`DP-1`).
    id: String,
    kind: Kind,
    /// `Built-in display`, or the connector name.
    label: SharedString,
    /// `0..=1`.
    level: f32,
}

/// The brightness panel's hardware view: the backlight device and the
/// external monitors, read while the panel is on screen.
struct Live {
    /// The backlight the brightness keys drive, with the level last read.
    builtin: Option<Backlight>,
    builtin_at: Option<Instant>,
    /// The monitors that answered DDC/CI, read while the panel is open.
    monitors: Vec<DdcMonitor>,
    /// Whether the monitors have been read since the panel opened.
    loaded: bool,
    access: Access,
    /// The panel's poll task (dropped = stopped).
    task: Option<Task<()>>,
    /// When the panel last rendered.
    panel_seen: Option<Instant>,
    /// When a write last went out, so reads don't collide with it.
    wrote_at: Option<Instant>,
    /// When the bar last asked for a level, and whether a read is in flight.
    read_at: Option<Instant>,
    /// When the backlight was last looked for (it may appear later).
    scanned_at: Option<Instant>,
    /// The level last published to the shell, so an unchanged read is silent.
    published: Option<f32>,
    reading: bool,
    views: ViewSet,
}

thread_local! {
    static LIVE: Rc<RefCell<Live>> = Rc::new(RefCell::new(Live {
        builtin: None,
        builtin_at: None,
        monitors: Vec::new(),
        loaded: false,
        access: Access::Ready,
        task: None,
        panel_seen: None,
        wrote_at: None,
        read_at: None,
        scanned_at: None,
        published: None,
        reading: false,
        views: ViewSet::default(),
    }));
}

fn live() -> Rc<RefCell<Live>> {
    LIVE.with(|l| l.clone())
}

impl Live {
    /// The backlight, found once and then re-read from sysfs when the cached
    /// level is stale. A few microseconds per read, so a render can do it.
    fn backlight(&mut self) -> Option<Backlight> {
        if self.builtin_at.is_some_and(|at| at.elapsed() <= LEVEL_CACHE) {
            return self.builtin.clone();
        }
        self.builtin_at = Some(Instant::now());
        match self.builtin.as_ref().map(|b| b.name.clone()) {
            // Known: the same device, re-read (and found again if it moved).
            Some(name) => self.builtin = backlight::read(&name).or_else(backlight::primary),
            // A machine with no backlight is asked again only now and then:
            // docking, a `backlight` module loaded late, a kernel update.
            None if self.scanned_at.is_none_or(|at| at.elapsed() > SCAN_EVERY) => {
                self.scanned_at = Some(Instant::now());
                self.builtin = backlight::primary();
            }
            None => {}
        }
        self.builtin.clone()
    }

    /// Drops what only an open panel shows.
    fn release(&mut self) {
        // The monitors stay: reopening the panel paints the levels it last
        // read instead of waiting for the first one.
        self.loaded = false;
        self.task = None;
    }

    /// The rows to draw: the backlight first, then every monitor.
    fn displays(&mut self) -> Vec<Display> {
        let mut out = Vec::with_capacity(self.monitors.len() + 1);
        if let Some(b) = self.backlight() {
            out.push(Display { id: b.name.clone(), kind: Kind::BuiltIn, label: SharedString::from(t("Built-in display")), level: b.level() });
        }
        for m in &self.monitors {
            out.push(Display { id: m.connector.clone(), kind: Kind::External, label: SharedString::from(m.connector.clone()), level: (m.percent() as f32 / PERCENT).clamp(0.0, 1.0) });
        }
        out
    }
}

/// The monitor read floor (`displays.brightness.min_percent`), capped by the
/// config itself, so a hand-edited 150 % can't become a 1.5 slider value.
fn floor(cx: &App) -> u32 {
    crate::state::config(cx).read(cx).snapshot().displays.brightness.floor_percent()
}

/// Whether DDC/CI should be used at all (`displays.brightness.ddc`).
fn ddc_enabled(cx: &App) -> bool {
    crate::state::config(cx).read(cx).snapshot().displays.brightness.ddc
}

/// How often an open panel re-reads the monitors (`refresh_s`).
fn refresh_every(cx: &App) -> Duration {
    let s: i64 = crate::state::config(cx).read(cx).snapshot().plugins.setting(ID, "refresh_s", DEFAULT_REFRESH_S);
    Duration::from_secs(s.clamp(REFRESH_S_RANGE.0, REFRESH_S_RANGE.1) as u64)
}

/// Marks a view as on screen and reads what it needs: the backlight once,
/// and the monitors when the panel is open.
fn touch(l: &Rc<RefCell<Live>>, window: &Window, panel: bool, cx: &mut App) {
    let running = {
        let mut lb = l.borrow_mut();
        lb.views.track(window);
        if panel {
            lb.panel_seen = Some(Instant::now());
        }
        lb.task.is_some()
    };
    if !running {
        poll(l, cx);
    }
}

/// Starts the panel's poll loop; it ends by itself once no panel rendered
/// for [`SEEN`], dropping the task handle through `task` going `None`.
fn poll(l: &Rc<RefCell<Live>>, cx: &mut App) {
    l.borrow_mut().task = Some(cx.spawn({
        let live = l.clone();
        async move |cx| loop {
            let every = cx.update(|cx| refresh_every(cx));
            // The window is longer than one tick: the panel renders on a
            // notification, so a tick's own gap must not look like closing.
            let open = live.borrow().panel_seen.is_some_and(|at| at.elapsed() <= every + SEEN);
            if !open {
                // Nothing to repaint: a closed panel draws when it opens again.
                live.borrow_mut().release();
                return;
            }
            // A write in flight owns the bus this round.
            let busy = live.borrow().wrote_at.is_some_and(|at| at.elapsed() < AFTER_WRITE);
            if !busy {
                cx.update(|cx| read_monitors(&live, cx));
            }
            cx.background_executor().timer(every).await;
        }
    }));
}

/// Reads the external monitors off the UI thread and applies the result.
fn read_monitors(l: &Rc<RefCell<Live>>, cx: &mut App) {
    let ddc = ddc_enabled(cx);
    let task = cx.background_executor().spawn(async move {
        if !ddc {
            return (Access::Ready, Vec::new());
        }
        let access = ddc::access();
        let monitors = if access == Access::Ready { ddc::monitors() } else { Vec::new() };
        (access, monitors)
    });
    let live = l.clone();
    cx.spawn(async move |cx| {
        let (access, monitors) = task.await;
        let (views, changed, level) = {
            let mut lb = live.borrow_mut();
            let changed = lb.monitors != monitors || lb.access != access;
            lb.access = access;
            lb.monitors = monitors;
            lb.loaded = true;
            lb.reading = false;
            // The level the shell shows (the bar, the OSD, quick settings)
            // only needs publishing when it actually moved.
            let level = lb.monitors.first().map(|m| m.percent() as f32 / PERCENT);
            let published = lb.published != level;
            lb.published = level;
            (lb.views.clone(), changed, published.then_some(level).flatten())
        };
        if let Some(level) = level {
            cx.update(|cx| crate::plugins::displays::note_external_level(level, cx));
        }
        if changed {
            views.notify_async(cx);
        }
    })
    .detach();
}

/// Sets the backlight to `level` (`0..=1`) through logind, and returns the
/// write the slider follows.
fn write_builtin(level: f32, cx: &mut App) -> crate::slider_model::Write {
    let l = live();
    let least = floor(cx) as f32 / PERCENT;
    let (name, raw, max) = {
        let mut lb = l.borrow_mut();
        let device = lb.backlight()?;
        let raw = device.raw_for(level.clamp(least, 1.0));
        (device.name, raw, device.max.max(1))
    };
    let now = Instant::now();
    {
        let mut lb = l.borrow_mut();
        if let Some(b) = lb.builtin.as_mut() {
            b.brightness = raw;
        }
        lb.builtin_at = Some(now);
        lb.wrote_at = Some(now);
    }
    // The OSD, the brightness keys and this panel read one remembered level.
    crate::osd::note_backlight(raw as f32 / max as f32);
    l.borrow().views.notify(cx);
    Some(backlight::set_brightness(&name, raw))
}

/// Sets one monitor to `level` (`0..=1`) over DDC/CI on a thread of its own
/// (the MCCS conversation blocks) and stores what the monitor accepted.
fn write_external(connector: String, level: f32, cx: &mut App) -> crate::slider_model::Write {
    let min = floor(cx);
    let percent = (level.clamp(0.0, 1.0) * PERCENT) as f64;
    let l = live();
    l.borrow_mut().wrote_at = Some(Instant::now());
    let (tx, rx) = async_channel::bounded::<Result<String, String>>(1);
    let name = connector.clone();
    let _ = std::thread::Builder::new().name("mandara-brightness".into()).spawn(move || {
        let result = ddc::set_percent(&name, percent, min).map(|pct| format!("{name} = {pct}"));
        let _ = tx.try_send(result);
    });
    let follow = rx.clone();
    cx.spawn(async move |cx| {
        let result = follow.recv().await.unwrap_or_else(|_| Err(t("the monitor didn't answer").to_string()));
        let applied = result.as_ref().ok().map(|_| percent.round() as u32);
        {
            let mut lb = l.borrow_mut();
            if let Some(pct) = applied
                && let Some(m) = lb.monitors.iter_mut().find(|m| m.connector == connector)
            {
                m.brightness = ((pct as f64 / 100.0) * m.max as f64).round() as u16;
            }
            lb.wrote_at = Some(Instant::now());
        }
        if applied.is_some() {
            cx.update(|cx| crate::plugins::displays::note_external_level(percent as f32 / PERCENT, cx));
        }
        live().borrow().views.notify_async(cx);
    })
    .detach();
    Some(rx)
}

/// The icon for a level: a setting sun dim, full sun bright.
fn level_icon(level: f32) -> &'static str {
    if level <= 0.34 { "sunset" } else { "sun" }
}

/// The level the bar shows: the shell's own (the keys and the OSD keep it),
/// else the backlight read from sysfs, else what DDC/CI reports. A machine
/// with only external monitors has no level until one is read, so the first
/// read is started here — once, and again only every [`FIRST_READ_EVERY`].
fn bar_level(cx: &mut App) -> Option<f32> {
    let level = crate::osd::brightness_level(cx).or_else(|| backlight::primary().map(|b| b.level()));
    if level.is_none() {
        first_read(cx);
    }
    level
}

/// Reads the external monitors once for the bar (they can only be dimmed over
/// DDC/CI, and nothing else reports their level while the panel is closed).
fn first_read(cx: &mut App) {
    let l = live();
    let due = {
        let mut lb = l.borrow_mut();
        // An open panel's poll owns the bus.
        if lb.task.is_some() || lb.reading || !ddc_enabled(cx) {
            return;
        }
        let due = lb.read_at.is_none_or(|at| at.elapsed() > FIRST_READ_EVERY);
        if due {
            lb.read_at = Some(Instant::now());
        }
        due
    };
    if !due {
        return;
    }
    l.borrow_mut().reading = true;
    read_monitors(&l, cx);
}

fn bar_view(palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    live().borrow().views.track(window);
    let level = bar_level(cx);
    let show_level = crate::state::config(cx).read(cx).snapshot().plugins.setting(ID, "bar_level", DEFAULT_BAR_LEVEL);
    div()
        .id("brightness-bar")
        .flex()
        .when(crate::bar::vertical(cx), |el| el.flex_col().text_size(px(text::LABEL)))
        .items_center()
        .gap(px(BAR_GAP_PX))
        .font_features(tabular_nums())
        .child(icon(level.map_or("sun", level_icon), crate::style::bar_icon(BAR_ICON_PX), palette.on_surface))
        .when(show_level && level.is_some(), |el| el.child(div().text_color(palette.on_surface_variant.hsla()).child(ltr_isolate(&percent_text(level.unwrap_or(1.0))))))
        .on_scroll(|e: &ScrollEvent, _, cx| {
            let dy = match e.delta {
                ScrollDelta::Lines(l) => l.y,
                ScrollDelta::Pixels(p) => f32::from(p.y) / SCROLL_PX_PER_LINE,
            };
            if dy.abs() > SCROLL_DEAD_ZONE {
                let current = crate::osd::brightness_level(cx).unwrap_or(1.0);
                let next = (current + dy.signum() * SCROLL_STEP).clamp(0.0, 1.0);
                let _ = crate::osd::set_brightness(next, cx);
            }
        })
        .on_mouse_down(MouseButton::Middle, |_: &MouseDownEvent, _, cx| {
            // Middle click: half brightness, the one level a keyboard has no
            // key for.
            cx.stop_propagation();
            let _ = crate::osd::set_brightness(0.5, cx);
        })
        .into_any_element()
}

struct View {
    size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>,
    panel_cx: PanelCx,
    strip_anim: Rc<RefCell<Option<(String, Instant)>>>,
}

impl View {
    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        let l = live();
        touch(&l, window, true, cx);
        let (access, loaded, monitors) = {
            let lb = l.borrow();
            (lb.access.clone(), lb.loaded, lb.monitors.len())
        };
        let rows = l.borrow_mut().displays();
        let mono = fonts(cx).mono;
        let floor_pct = floor(cx);
        let hero_held = rows.first().map(held_level);
        let facts = poster_facts(&rows, floor_pct, &access, loaded, hero_held);
        // The strip's subject springs once when the first display changes
        // (a dock, a monitor waking), like Clipboard's retarget.
        let reduced = cx.reduce_motion() || crate::state::config(cx).read(cx).get().motion.reduced(mandara_core::spring::system_reduced_motion());
        let strip_key = facts.strip.as_ref().map(|s| s.key.clone());
        let strip_changed = {
            let mut a = self.strip_anim.borrow_mut();
            let old = a.as_ref().map(|(k, _)| k.clone());
            if old != strip_key {
                *a = strip_key.clone().map(|k| (k, Instant::now()));
                strip_key.is_some()
            } else {
                false
            }
        };
        if strip_changed && !reduced {
            let view = window.current_view();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(STRIP_ANIM).await;
                cx.update(|cx| cx.notify(view));
            })
            .detach();
        }
        let strip_progress = if reduced {
            1.0
        } else {
            match &*self.strip_anim.borrow() {
                Some((_, t)) => ease_out(t.elapsed().as_secs_f32() / STRIP_ANIM.as_secs_f32()),
                None => 1.0,
            }
        };
        let (giant_el, giant_h) = giant_block(&facts, palette, &mono);
        let (strip_el_opt, strip_h) = match &facts.strip {
            Some(s) => {
                let (el, h) = strip_el(s, palette, &mono);
                let el = if strip_progress < 1.0 {
                    div().relative().top(px((1.0 - strip_progress) * ANIM_OFFSET_PX)).opacity(ANIM_MIN_OPACITY + (1.0 - ANIM_MIN_OPACITY) * strip_progress).child(el).into_any_element()
                } else {
                    el
                };
                (Some(el), h)
            }
            None => (None, 0.0),
        };
        let subtitle = if monitors > 0 { tf("{count} displays", &[("count", &(rows.len()))]) } else { t("Screen brightness").to_string() };
        let cards: Vec<AnyElement> = rows.iter().enumerate().map(|(i, row)| display_card(row, i == 0, palette)).collect();
        let note = rows.is_empty().then(|| match access {
            Access::Ready if loaded => t("No display can dim: this machine has no backlight and no monitor answers DDC/CI").to_string(),
            Access::Ready => t("Looking for displays…").to_string(),
            _ => access_note(&access),
        });
        let status_h = note.as_deref().map_or(0.0, note_h);
        let total_h = PAD * 2.0 + HEADER_H_PX + GAP + giant_h + if strip_el_opt.is_some() { GAP + strip_h } else { 0.0 } + if cards.is_empty() { GAP + status_h } else { 0.0 } + cards.len() as f32 * (GAP + CARD_H_PX) + GAP + FOOTER_H_PX;
        self.size_cell.set(size(px(PANEL_W), px(total_h)));
        let p = &self.panel_cx;
        let mut col = div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .child(reveal(p, 0, panel_header(subtitle, palette, &mono)))
            .child(div().h(px(GAP)))
            .child(reveal(p, 1, giant_el));
        let mut next = 2;
        if let Some(el) = strip_el_opt {
            col = col.child(div().h(px(GAP))).child(reveal(p, next, el));
            next += 1;
        }
        for card in cards {
            col = col.child(div().h(px(GAP))).child(reveal(p, next, card));
            next += 1;
        }
        if let Some(note) = note {
            col = col.child(div().h(px(GAP))).child(reveal(p, next, status_card(&access, loaded, note, palette)));
            next += 1;
        }
        col.child(div().h(px(GAP)))
            .child(reveal(
                p,
                next,
                div()
                    .h(px(FOOTER_H_PX))
                    .row()
                    .items_center()
                    .child(
                        div()
                            .font_family(mono.clone())
                            .font_features(tabular_nums())
                            .text_size(px(text::CAPTION))
                            .text_color(palette.on_surface_variant.hsla())
                            .truncate()
                            .child(t("Scroll the bar icon to dim · Middle-click for half")),
                    ),
            ))
            .into_any_element()
    }
}

/// The panel header: the arch shape badge with the sun glyph, the mono
/// eyebrow and the supporting line.
fn panel_header(subtitle: String, palette: &MandaraPalette, mono: &SharedString) -> Div {
    div()
        .h(px(HEADER_H_PX))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(shape_badge("sun", HEADER_BADGE_PX, BADGE_APP, HEADER_TURN, palette))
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
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(t("Brightness").to_uppercase()),
                )
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).whitespace_nowrap().truncate().child(subtitle)),
        )
}

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill, without [`super::panel_fx::glass_card`]'s sheen.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// The slider key of a display, shared by the panel and its readout.
fn slider_key(row: &Display) -> gpui::ElementId {
    gpui::ElementId::Name(SharedString::from(format!("brightness-{}", row.id)))
}

/// A display's slider with its write path, and the readout the panel draws
/// for it (your value while you hold it, else the hardware's).
fn slider_row(row: &Display, palette: &MandaraPalette) -> (SharedString, gpui::Stateful<Div>) {
    let key = slider_key(row);
    let value = crate::slider_model::shown(&key, row.level);
    let readout = percent_text(crate::slider_model::held(&key).unwrap_or(value));
    let (id, kind) = (row.id.clone(), row.kind);
    let writer = move |v: f32, _: &mut Window, cx: &mut App| match kind {
        Kind::BuiltIn => write_builtin(v, cx),
        Kind::External => write_external(id.clone(), v, cx),
    };
    let slider = big_slider(key, value, row_icon(row), false, palette, writer);
    (readout, slider)
}

/// A mono eyebrow with its figure at the right.
fn eyebrow_row(label: String, fig: Option<&str>, mono: &SharedString, palette: &MandaraPalette) -> Div {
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
                    .child(ltr_isolate(fig)),
            )
        })
}

/// The pastel tick under the giant word.
fn tick(color: Color) -> Div {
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

/// The strip's statement pill: contrasting fill, one line (truncated
/// inside its slot when the line runs long).
fn strip_pill(text: String, fill: Color, ink: Color) -> Div {
    div()
        .min_w(px(0.0))
        .overflow_hidden()
        .rounded_full()
        .bg(fill.hsla())
        .px(px(STRIP_PILL_PAD_X_PX))
        .py(px(tokens::SM))
        .child(div().min_w(px(0.0)).truncate().text_size(px(STRIP_PILL_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).child(text))
}

/// Cubic ease-out over `t` in 0..=1 (the strip's retarget spring).
fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

/// The giant sub-row's tick colour by state.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Tick {
    Primary,
    Coral,
    Muted,
}

/// The strip's right-hand figure: how many displays can dim.
struct StripSide {
    eyebrow: String,
    big: String,
    sub: String,
}

/// What the primary strip spotlights this frame: the first display.
struct StripFacts {
    eyebrow: String,
    big: String,
    pill: String,
    side: StripSide,
    /// Retarget key: the strip springs when the first display changes.
    key: String,
}

/// Every poster fact for one frame, each in exactly one home: the giant
/// (first display → its held level), the sub-row (the floor when it
/// binds, else the kind sentence), the strip (the first display's level
/// again — the spotlight — with its kind pill and the display count)
/// and the header (today's subtitle sentence).
struct PosterFacts {
    eyebrow: String,
    fig: Option<String>,
    word: String,
    right: String,
    right_bad: bool,
    sub_left: Option<String>,
    sub_right: Option<String>,
    tick: Tick,
    strip: Option<StripFacts>,
}

/// The level a display's slider shows: yours while you hold it, else the
/// hardware's (the same value its readout draws).
fn held_level(row: &Display) -> f32 {
    crate::slider_model::held(&slider_key(row)).unwrap_or(row.level)
}

fn poster_facts(rows: &[Display], floor_pct: u32, access: &Access, loaded: bool, hero_held: Option<f32>) -> PosterFacts {
    let Some(hero) = rows.first() else {
        let (tick, right_bad) = match access {
            Access::Ready if loaded => (Tick::Muted, false),
            Access::Ready => (Tick::Primary, false),
            _ => (Tick::Coral, true),
        };
        return PosterFacts {
            eyebrow: t("Displays").to_string(),
            fig: Some("00 / 00".to_string()),
            word: t("No display").to_string(),
            right: "—".to_string(),
            right_bad,
            sub_left: Some(t("No display can dim").to_string()),
            sub_right: None,
            tick,
            strip: None,
        };
    };
    let held = hero_held.unwrap_or(hero.level).clamp(0.0, 1.0);
    let held_pct = (held * PERCENT).round() as u32;
    let at_floor = floor_pct > 1 && held_pct <= floor_pct;
    let builtin = hero.kind == Kind::BuiltIn;
    PosterFacts {
        eyebrow: if rows.len() > 1 { t("First display").to_string() } else { t("Display").to_string() },
        fig: Some(format!("01 / {:02}", rows.len())),
        word: hero.label.to_string(),
        right: percent_text(held).to_string(),
        right_bad: false,
        sub_left: Some(if at_floor {
            tf("{percent} minimum", &[("percent", &format!("{floor_pct}%"))])
        } else if builtin {
            t("This panel's backlight").to_string()
        } else {
            t("External monitor over DDC/CI").to_string()
        }),
        sub_right: Some(if builtin { t("Backlight").to_string() } else { t("DDC/CI").to_string() }.to_uppercase()),
        tick: if at_floor { Tick::Coral } else { Tick::Primary },
        strip: Some(StripFacts {
            eyebrow: hero.label.to_string(),
            big: percent_text(held).to_string(),
            pill: if builtin { t("Built-in backlight").to_string() } else { t("External monitor").to_string() },
            side: StripSide { eyebrow: t("Displays").to_string(), big: rows.len().to_string(), sub: t("Total").to_string() },
            key: format!("{}|{}", hero.id, hero.label),
        }),
    }
}

/// The giant word: the first display → its held level, sized to the
/// panel, with the floor or kind sentence in the sub-row. Returns the
/// element and its exact height. A long label truncates inside its flex
/// share; an ordinary one hugs its text so the arrow stays beside it.
fn giant_block(facts: &PosterFacts, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let (word, right) = (&facts.word, &facts.right);
    let chars = word.chars().count() + right.chars().count() + 4;
    let inner_w = PANEL_W - PAD * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let giant_h = size_px * GIANT_LEADING;
    let accent = readable(palette.primary, palette);
    let tick_color = match facts.tick {
        Tick::Primary => accent,
        Tick::Muted => palette.on_surface_variant,
        Tick::Coral => readable(palette.urgent_coral, palette),
    };
    let long = chars as f32 * GIANT_MIN_PX * GIANT_CHAR_W > inner_w;
    let word_el = if long {
        div().flex_1().min_w(px(0.0)).truncate().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(word.clone())
    } else {
        div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(word.clone())
    };
    let right_color = if facts.right_bad { readable(palette.urgent_coral, palette) } else { accent };
    let has_subrow = facts.sub_left.is_some();
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(facts.eyebrow.clone(), facts.fig.as_deref(), mono, palette))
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
                .when(!right.is_empty(), |el| {
                    el.child(div().flex_none().text_color(accent.hsla()).child("→"))
                        .child(div().flex_none().whitespace_nowrap().text_color(right_color.hsla()).child(ltr_isolate(right)))
                }),
        )
        .when_some(facts.sub_left.clone(), |el, sub_left| {
            el.child(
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
                            .child(tick(tick_color))
                            .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(sub_left)),
                    )
                    .when_some(facts.sub_right.clone(), |el, right| {
                        el.child(
                            div()
                                .flex_none()
                                .font_family(mono.clone())
                                .text_size(px(text::CAPTION))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.on_surface_variant.hsla())
                                .child(right),
                        )
                    }),
            )
        });
    let hgt = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + giant_h + if has_subrow { SUBROW_GAP_PX + SUBROW_H_PX } else { 0.0 };
    (el.into_any_element(), hgt)
}

/// Whether the statement pill drops under the big figure: estimated
/// widths at their set sizes (the reserved big width, the pill's text,
/// the side figure's longest line at mono advance plus tracking) against
/// the strip's inner width.
fn strip_wrapped(facts: &StripFacts) -> bool {
    let big_w = STRIP_BIG_FIXED_W_PX;
    let pill_w = facts.pill.chars().count() as f32 * STRIP_PILL_TEXT_PX * STRIP_PILL_CHAR_W + STRIP_PILL_PAD_X_PX * 2.0;
    let side_w = (facts.side.big.chars().count() as f32 * STRIP_SIDE_BIG_PX * STRIP_BIG_CHAR_W)
        .max(facts.side.eyebrow.chars().count() as f32 * STRIP_SIDE_SUB_PX * 0.85)
        .max(facts.side.sub.chars().count() as f32 * STRIP_SIDE_SUB_PX * 0.85)
        .max(STRIP_SIDE_EST_W);
    let inner_w = PANEL_W - PAD * 2.0 - STRIP_PAD_PX * 2.0;
    big_w + tokens::MD + pill_w + side_w > inner_w
}

/// The primary strip: the first display's held level as the big figure
/// (its width reserved, so dragging never shifts the pill), its kind in
/// the statement pill, and the display count at the right, over the
/// primary fill with the shape bleeding off the top-right corner clear
/// of the figure. Returns the element and its exact height; a long pill
/// drops under the figure.
fn strip_el(facts: &StripFacts, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let fill = palette.primary;
    let ink = palette.on_primary;
    let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
    let wrapped = strip_wrapped(facts);
    let pill = strip_pill(facts.pill.clone(), palette.on_primary, palette.primary);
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
        .child(ltr_isolate(&facts.big));
    let eyebrow_el = div()
        .h(px(STRIP_EYEBROW_H_PX))
        .flex_none()
        .font_family(mono.clone())
        .text_size(px(text::CAPTION))
        .font_weight(FontWeight::BOLD)
        .text_color(on_tint.hsla())
        .whitespace_nowrap()
        .truncate()
        .child(facts.eyebrow.to_uppercase());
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
            .mt(px(tokens::XS))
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
    let side_h = STRIP_EYEBROW_H_PX + tokens::XS + STRIP_SIDE_BIG_PX + STRIP_SIDE_SUB_PX;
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
                .child(facts.side.eyebrow.to_uppercase()),
        )
        .child(
            div()
                .mt(px(tokens::XS))
                .flex_none()
                .font_family(UNBOUNDED)
                .text_size(px(STRIP_SIDE_BIG_PX))
                .line_height(px(STRIP_SIDE_BIG_PX))
                .font_weight(FontWeight::BLACK)
                .font_features(tabular_nums())
                .text_color(ink.hsla())
                .child(ltr_isolate(&facts.side.big)),
        )
        .child(
            div()
                .mt(px(tokens::XS))
                .flex_none()
                .font_family(mono.clone())
                .text_size(px(STRIP_SIDE_SUB_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(on_tint.hsla())
                .whitespace_nowrap()
                .child(facts.side.sub.to_uppercase()),
        );
    let strip_h = STRIP_PAD_PX * 2.0 + main_h.max(side_h);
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

/// One shape per display kind: the backlight a many-lobed sunny cookie,
/// an external monitor a squircle.
const BADGE_BUILTIN: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 12, depth: 0.3 }, 0.5, 0.0);
const BADGE_EXTERNAL: BadgeFit = (mandara_core::shape::Shape::Squircle, 0.55, 0.0);
const TURN_BUILTIN: u32 = 200;
const TURN_EXTERNAL: u32 = 20;
/// The width of a non-hero card's percentage readout: three digits and a
/// percent sign, so every card's percentage ends on the same column.
const READOUT_W_PX: f32 = 44.0;

fn display_badge(row: &Display) -> (BadgeFit, u32, &'static str) {
    match row.kind {
        Kind::BuiltIn => (BADGE_BUILTIN, TURN_BUILTIN, "sun"),
        Kind::External => (BADGE_EXTERNAL, TURN_EXTERNAL, "monitor"),
    }
}

/// One display's separated card: its shape badge and name over its
/// slider. The first display's card carries no percentage readout — the
/// giant and the strip already state its held level; the others keep
/// theirs at the right.
fn display_card(row: &Display, hero: bool, palette: &MandaraPalette) -> AnyElement {
    let (readout, slider) = slider_row(row, palette);
    let (fit, turn, glyph) = display_badge(row);
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .child(
            div()
                .h(px(HEAD_H_PX))
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(shape_badge(glyph, BADGE_PX, fit, turn, palette))
                .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(ROW_TITLE_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(row.label.clone()))
                .when(!hero, |el| {
                    el.child(
                        div()
                            .w(px(READOUT_W_PX))
                            .flex_none()
                            .text_end()
                            .font_features(tabular_nums())
                            .text_size(px(text::LABEL))
                            .text_color(palette.on_surface_variant.hsla())
                            .child(ltr_isolate(&readout)),
                    )
                }),
        )
        .child(slider)
        .into_any_element()
}

/// A shape badge per status: the sunny sun while looking, a circle for
/// "nothing here", a squircle for the DDC/CI problem.
const BADGE_STATUS_INFO: BadgeFit = (mandara_core::shape::Shape::Circle, 0.55, 0.0);
const TURN_STATUS_INFO: u32 = 120;
const TURN_STATUS_ALERT: u32 = 40;

/// The panel's whole body when nothing can dim: the state's glyph on its
/// shape badge, a short title and the reason in full.
fn status_card(access: &Access, loaded: bool, note: String, palette: &MandaraPalette) -> AnyElement {
    let (glyph, fit, turn) = match access {
        Access::Ready if !loaded => ("sun", BADGE_BUILTIN, TURN_BUILTIN),
        Access::Ready => ("info", BADGE_STATUS_INFO, TURN_STATUS_INFO),
        _ => ("alert", BADGE_EXTERNAL, TURN_STATUS_ALERT),
    };
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .child(
            div()
                .h(px(HEAD_H_PX))
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(shape_badge(glyph, BADGE_PX, fit, turn, palette))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(ROW_TITLE_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("Displays"))),
        )
        .child(div().text_size(px(text::BODY_S)).line_height(gpui::relative(NOTE_LEADING)).text_color(palette.on_surface_variant.hsla()).child(note))
        .into_any_element()
}

/// Estimated lines of a note at [`NOTE_CHARS_PER_LINE`].
fn note_lines(body: &str) -> usize {
    ((body.chars().count() as f32 / NOTE_CHARS_PER_LINE).ceil() as usize).clamp(1, NOTE_MAX_LINES)
}

/// The status card's height for a note: its padding, title row, the gap and
/// the wrapped lines, so the sized panel never cuts the reason off.
fn note_h(body: &str) -> f32 {
    CARD_PAD * 2.0 + HEAD_H_PX + CARD_GAP + note_lines(body) as f32 * NOTE_LINE_H
}

fn row_icon(row: &Display) -> &'static str {
    match (row.kind, row.level) {
        (Kind::BuiltIn, _) => "sun",
        (Kind::External, l) if l <= 0.34 => "sunset",
        (Kind::External, _) => "sun",
    }
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Brightness"), tk("Screen brightness for this panel and external monitors"), Some(Zone::Right)), |window, cx, panel_cx| {
        let bar = fn_view(None, bar_view, window, cx);
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(INITIAL_PANEL_H_PX))));
        let view = View { size_cell: size_cell.clone(), panel_cx: panel_cx.clone(), strip_anim: Rc::new(RefCell::new(None)) };
        let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
        PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view: panel, size: size_cell }), ..PluginInstance::empty() }
    });
    r.command(
        ID,
        CommandSpec::new_output("brightness displays", tk("Every display that can dim, with its brightness in percent"), |_, cx| {
            Ok(Output::Pending(displays_output(cx)))
        }),
    );
    r.command(
        ID,
        CommandSpec::new_output("brightness display", tk("Set one display's brightness in percent (built-in or a connector name)"), |a, cx| {
            let target = a.str(0)?.to_string();
            let percent = a.number(1)?;
            Ok(Output::Pending(display_set(target, percent, cx)))
        })
        .arg(ArgSpec::required("display", ArgKind::String, tk("built-in, a connector such as DP-1, or all")))
        .arg(ArgSpec::required("percent", ArgKind::Number, tk("1-100")))
        .example("brightness display DP-1 60")
        .example("brightness display built-in 80"),
    );
}

/// Reads every display (off the UI thread) and answers with its level.
fn displays_output(cx: &App) -> async_channel::Receiver<Result<String, String>> {
    let ddc = ddc_enabled(cx);
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("brightness-displays".into()).spawn(move || {
        let mut list = Vec::new();
        for device in backlight::devices() {
            list.push(json!({ "display": device.name, "kind": "built-in", "percent": (device.level() * PERCENT).round() }));
        }
        if ddc {
            for m in ddc::monitors() {
                list.push(json!({ "display": m.connector, "kind": "external", "percent": m.percent(), "bus": m.bus }));
            }
        }
        let _ = tx.send_blocking(Ok(json!({ "displays": list }).to_string()));
    });
    rx
}

/// Sets one display (`built-in`, a connector, or `all`) and answers with what
/// the hardware accepted.
fn display_set(target: String, percent: f64, cx: &App) -> async_channel::Receiver<Result<String, String>> {
    let min = floor(cx);
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("brightness-set".into()).spawn(move || {
        let result = if matches!(target.as_str(), "built-in" | "builtin" | "internal") {
            built_in_set(percent)
        } else {
            external_set(&target, percent, min)
        };
        let _ = tx.try_send(result);
    });
    rx
}

/// Writes the machine's own backlight: `raw_for` keeps logind's scale and the
/// floor, and its reply is awaited here (this runs off the UI thread).
fn built_in_set(percent: f64) -> Result<String, String> {
    let b = backlight::primary().ok_or_else(|| t("This machine has no backlight").to_string())?;
    let raw = b.raw_for((percent / PERCENT as f64) as f32);
    backlight::set_brightness(&b.name, raw).recv_blocking().map_err(|_| t("logind didn't answer").to_string())?
}

/// Writes one connector, or every monitor that answers DDC/CI for `all`.
fn external_set(target: &str, percent: f64, min: u32) -> Result<String, String> {
    let access = ddc::access();
    if access != Access::Ready {
        return Err(access_note(&access));
    }
    let connectors: Vec<String> = match target {
        "all" => ddc::monitors().into_iter().map(|m| m.connector).collect(),
        one => vec![one.to_string()],
    };
    let mut set = serde_json::Map::new();
    let mut last = None;
    for connector in connectors {
        match ddc::set_percent(&connector, percent, min) {
            Ok(value) => {
                set.insert(connector, json!(value));
            }
            Err(err) => last = Some(err),
        }
    }
    match (set.is_empty(), last) {
        (false, warning) => {
            if let Some(warning) = warning {
                tracing::warn!("brightness: {warning}");
            }
            Ok(json!({ "brightness": set }).to_string())
        }
        (true, Some(err)) => Err(err),
        (true, None) => Err(t("No DDC/CI monitor answered").to_string()),
    }
}

/// Why DDC/CI can't be reached, in the person's words.
fn access_note(access: &Access) -> String {
    match access {
        Access::Ready => t("No DDC/CI monitor answered").to_string(),
        Access::NoModule => t("External monitors need the i2c-dev kernel module (sudo modprobe i2c-dev)").to_string(),
        Access::NoPermission { group } => match group {
            Some(group) => tf("External monitors need permission for /dev/i2c-*: add yourself to the {group} group", &[("group", group)]),
            None => t("External monitors need permission for /dev/i2c-* (Studio → Displays explains how)").to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(connector: &str, brightness: u16, max: u16) -> DdcMonitor {
        DdcMonitor { connector: connector.into(), bus: 3, brightness, max }
    }

    /// The panel lists the machine's own panel first, then each monitor, and
    /// every level is a `0..=1` fraction of what that hardware reports.
    #[test]
    fn rows_carry_each_display_and_its_level() {
        let mut live = Live {
            builtin: Some(Backlight { name: "intel_backlight".into(), brightness: 480, max: 960 }),
            builtin_at: Some(Instant::now()),
            monitors: vec![monitor("DP-1", 40, 100), monitor("HDMI-A-1", 0, 100)],
            loaded: true,
            access: Access::Ready,
            task: None,
            panel_seen: None,
            wrote_at: None,
            read_at: None,
            scanned_at: None,
            published: None,
            reading: false,
            views: ViewSet::default(),
        };
        let rows = live.displays();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].kind, Kind::BuiltIn);
        assert_eq!(rows[0].level, 0.5);
        assert_eq!(rows[1].id, "DP-1");
        assert_eq!(rows[1].level, 0.4);
        assert_eq!(rows[2].id, "HDMI-A-1");
        assert_eq!(rows[2].level, 0.0);
    }

    /// A machine without a backlight lists its monitors only, and one with
    /// neither lists nothing (the panel shows why).
    #[test]
    fn rows_follow_the_hardware_that_is_there() {
        let mut live = Live {
            builtin: None,
            // Scanned just now: this test is about a machine without one.
            builtin_at: Some(Instant::now()),
            scanned_at: Some(Instant::now()),
            published: None,
            monitors: vec![monitor("DP-1", 70, 100)],
            loaded: true,
            access: Access::Ready,
            task: None,
            panel_seen: None,
            wrote_at: None,
            read_at: None,
            reading: false,
            views: ViewSet::default(),
        };
        assert_eq!(live.displays().len(), 1);
        live.monitors.clear();
        assert!(live.displays().is_empty());
    }

    /// A stale backlight level is re-read, so a value changed by the keys
    /// shows up in the panel without a poll of its own.
    #[test]
    fn a_stale_level_is_read_again() {
        let mut live = Live {
            builtin: Some(Backlight { name: "missing-device".into(), brightness: 100, max: 100 }),
            builtin_at: Some(Instant::now() - LEVEL_CACHE * 2),
            monitors: Vec::new(),
            loaded: false,
            access: Access::Ready,
            task: None,
            panel_seen: None,
            wrote_at: None,
            read_at: None,
            scanned_at: None,
            published: None,
            reading: false,
            views: ViewSet::default(),
        };
        // The device doesn't exist here, so the re-read drops it rather than
        // showing a stale level (a real backlight on this machine may be
        // found instead).
        assert!(live.backlight().is_none_or(|b| b.name != "missing-device"));
    }

    fn live_with(levels: &[(Kind, &str, f32)]) -> Live {
        let mut live = Live {
            builtin: None,
            builtin_at: Some(Instant::now()),
            monitors: Vec::new(),
            loaded: true,
            access: Access::Ready,
            task: None,
            panel_seen: None,
            wrote_at: None,
            read_at: None,
            scanned_at: Some(Instant::now()),
            published: None,
            reading: false,
            views: ViewSet::default(),
        };
        for (kind, label, level) in levels {
            match kind {
                Kind::BuiltIn => live.builtin = Some(Backlight { name: label.to_string(), brightness: (level * 960.0) as u32, max: 960 }),
                Kind::External => live.monitors.push(monitor(label, (level * 100.0) as u16, 100)),
            }
        }
        live
    }

    #[test]
    fn the_giant_and_strip_name_the_first_display() {
        let mut live = live_with(&[(Kind::BuiltIn, "intel_backlight", 0.8), (Kind::External, "DP-1", 0.6), (Kind::External, "HDMI-A-1", 0.35)]);
        let rows = live.displays();
        let f = poster_facts(&rows, 1, &Access::Ready, true, Some(0.8));
        assert_eq!((f.word.as_str(), f.right.as_str()), ("Built-in display", "80%"));
        assert_eq!((f.eyebrow.as_str(), f.fig.as_deref()), ("First display", Some("01 / 03")));
        assert_eq!(f.sub_left.as_deref(), Some("This panel's backlight"));
        assert_eq!(f.sub_right.as_deref(), Some("BACKLIGHT"));
        assert_eq!(f.tick, Tick::Primary);
        let strip = f.strip.expect("a panel with displays has a strip");
        assert_eq!((strip.big.as_str(), strip.pill.as_str()), ("80%", "Built-in backlight"));
        assert_eq!((strip.side.big.as_str(), strip.side.sub.as_str()), ("3", "Total"));
    }

    #[test]
    fn the_minimum_speaks_only_when_it_binds() {
        let mut live = live_with(&[(Kind::BuiltIn, "intel_backlight", 0.25)]);
        let rows = live.displays();
        let at = poster_facts(&rows, 25, &Access::Ready, true, Some(0.25));
        assert_eq!(at.sub_left.as_deref(), Some("25% minimum"));
        assert_eq!(at.tick, Tick::Coral);
        let above = poster_facts(&rows, 25, &Access::Ready, true, Some(0.5));
        assert_eq!(above.sub_left.as_deref(), Some("This panel's backlight"));
        assert_eq!(above.tick, Tick::Primary);
        // The 1% default floor never speaks.
        let quiet = poster_facts(&rows, 1, &Access::Ready, true, Some(0.01));
        assert_eq!(quiet.tick, Tick::Primary);
    }

    #[test]
    fn no_display_facts_by_access() {
        let ready = poster_facts(&[], 1, &Access::Ready, true, None);
        assert_eq!((ready.word.as_str(), ready.right.as_str()), ("No display", "—"));
        assert_eq!(ready.fig.as_deref(), Some("00 / 00"));
        assert_eq!(ready.tick, Tick::Muted);
        assert!(!ready.right_bad && ready.strip.is_none());
        let broken = poster_facts(&[], 1, &Access::NoModule, true, None);
        assert_eq!(broken.tick, Tick::Coral);
        assert!(broken.right_bad);
        let loading = poster_facts(&[], 1, &Access::Ready, false, None);
        assert_eq!(loading.tick, Tick::Primary);
    }

    /// The machine's own panel is looked for on the first render, not only
    /// re-read: an empty list made the panel show external monitors alone.
    #[test]
    fn the_backlight_is_looked_for_once() {
        let mut live = Live {
            builtin: None,
            builtin_at: None,
            monitors: Vec::new(),
            loaded: false,
            access: Access::Ready,
            task: None,
            panel_seen: None,
            wrote_at: None,
            read_at: None,
            scanned_at: None,
            published: None,
            reading: false,
            views: ViewSet::default(),
        };
        let _ = live.backlight();
        assert!(live.scanned_at.is_some(), "the first render looks for a backlight");
        let first = live.scanned_at;
        // And not again on every frame.
        let _ = live.backlight();
        assert_eq!(live.scanned_at, first);
    }

    #[test]
    fn the_icon_settles_with_the_level() {
        assert_eq!(level_icon(0.0), "sunset");
        assert_eq!(level_icon(0.34), "sunset");
        assert_eq!(level_icon(0.35), "sun");
        assert_eq!(level_icon(1.0), "sun");
    }

    /// `refresh_s` is clamped to the documented range, whatever the config says.
    #[test]
    fn the_refresh_interval_stays_in_range() {
        assert_eq!(REFRESH_S_RANGE, (2, 60));
        assert!((REFRESH_S_RANGE.0..=REFRESH_S_RANGE.1).contains(&DEFAULT_REFRESH_S));
    }
}
