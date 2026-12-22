//! Brightness plugin: a sun in the bar and a poster panel — the first
//! display as a light hero (its name, kind and held level stated once,
//! on a card whose own surface brightens with the level), one compact
//! slider card per remaining display (the machine's own panel backlight
//! and every external monitor that answers DDC/CI), plus the reason
//! when DDC/CI can't be reached (the `i2c-dev` module, the `i2c`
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
use super::panel_fx::{BADGE_APP, BadgeFit, ViewSet, big_slider, percent_text, rim, shape_badge};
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
// The light hero: padding, its top lines (name eyebrow + kind sub), the
// numeral row, the sun seat and the glow bleeding off its corner. The
// hero's fill mixes from the surface role to primary by the level, so
// the card brightens as the screen does; ink flips to dark once the
// level passes the split (or the fill is already light, in light themes).
const EYEBROW_H_PX: f32 = 16.0;
const HERO_KIND_GAP_PX: f32 = 2.0;
const HERO_SUB_H_PX: f32 = 18.0;
const HERO_TOP_H_PX: f32 = EYEBROW_H_PX + HERO_KIND_GAP_PX + HERO_SUB_H_PX;
const HERO_NUM_PX: f32 = 64.0;
const HERO_NUM_ROW_H_PX: f32 = 72.0;
const HERO_SUN_PX: f32 = 56.0;
const HERO_SUNNY_PX: f32 = 220.0;
const HERO_SUNNY_BLEED_PX: f32 = 60.0;
const HERO_GLOW_ALPHA: f32 = 0.22;
const HERO_GLOW_FLOOR: f32 = 0.25;
const HERO_INK_SPLIT_LEVEL: f32 = 0.5;
const HERO_INK_SPLIT_LIGHTNESS: f32 = 0.62;
const HERO_DARK_INK_L: f32 = 0.24;
const HERO_DARK_INK_C: f32 = 0.04;
const HERO_FLOOR_PILL_ALPHA: f32 = 0.16;
const HERO_H_PX: f32 = PAD * 2.0 + HERO_TOP_H_PX + tokens::SM + HERO_NUM_ROW_H_PX + tokens::SM + SLIDER_H;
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
    crate::brightness_memory::note_builtin(raw as f32 / max as f32);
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
        if let Some(pct) = applied {
            crate::brightness_memory::note_monitor(&connector, pct as f32 / PERCENT);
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
}

impl View {
    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        let l = live();
        touch(&l, window, true, cx);
        let (access, loaded) = {
            let lb = l.borrow();
            (lb.access.clone(), lb.loaded)
        };
        let rows = l.borrow_mut().displays();
        let mono = fonts(cx).mono;
        let floor_pct = floor(cx);
        // The hero spotlights the first display: its name and held level
        // stated once, there. Every other display keeps its own compact
        // card below, stating its name and level once, there.
        let hero = rows.first().map(|row| hero_facts(row, floor_pct, held_level(row)));
        let (hero_el, hero_h) = match (&hero, rows.first()) {
            (Some(facts), Some(row)) => {
                let (el, h) = hero_el(facts, row, palette, &mono);
                (Some(el), h)
            }
            _ => (None, 0.0),
        };
        let cards: Vec<AnyElement> = rows.iter().skip(1).map(|row| display_card(row, palette, &mono)).collect();
        let note = rows.is_empty().then(|| match access {
            Access::Ready if loaded => t("No display can dim: this machine has no backlight and no monitor answers DDC/CI").to_string(),
            Access::Ready => t("Looking for displays…").to_string(),
            _ => access_note(&access),
        });
        let status_h = note.as_deref().map_or(0.0, note_h);
        let head_h = if hero_el.is_some() { hero_h } else { status_h };
        let total_h = PAD * 2.0 + HEADER_H_PX + GAP + head_h + cards.len() as f32 * (GAP + CARD_H_PX) + GAP + FOOTER_H_PX;
        self.size_cell.set(size(px(PANEL_W), px(total_h)));
        let p = &self.panel_cx;
        let mut col = div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .child(reveal(p, 0, panel_header(palette, &mono)))
            .child(div().h(px(GAP)));
        let mut next = 1;
        if let Some(el) = hero_el {
            col = col.child(reveal(p, next, el));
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

/// The panel header: the arch shape badge with the sun glyph and the
/// mono eyebrow. No subtitle: how many displays there are is visible in
/// the list itself, so it is stated nowhere.
fn panel_header(palette: &MandaraPalette, mono: &SharedString) -> Div {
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
                .text_start()
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(t("Brightness").to_uppercase()),
                ),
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
    slider_row_fill(row, palette, None)
}

/// As [`slider_row`], with the fill inked for a ground of its own: the
/// light hero's fill runs toward primary, where the primary slider
/// fill would vanish into the card.
fn slider_row_fill(row: &Display, palette: &MandaraPalette, fill: Option<Color>) -> (SharedString, gpui::Stateful<Div>) {
    let key = slider_key(row);
    let value = crate::slider_model::shown(&key, row.level);
    let readout = percent_text(crate::slider_model::held(&key).unwrap_or(value));
    let (id, kind) = (row.id.clone(), row.kind);
    let writer = move |v: f32, _: &mut Window, cx: &mut App| match kind {
        Kind::BuiltIn => write_builtin(v, cx),
        Kind::External => write_external(id.clone(), v, cx),
    };
    let slider = match fill {
        Some(fill) => crate::slider::slider(key, value, crate::slider::Size::Large, crate::slider::Look { icon: Some(row_icon(row)), fill: Some(fill), ..Default::default() }, palette, writer),
        None => big_slider(key, value, row_icon(row), false, palette, writer),
    };
    (readout, slider)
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

/// What the light hero states for the first display, each fact in its
/// one seat: the name (eyebrow), the kind or the floor consequence
/// (sub-line), the held level (numeral). No percent elsewhere.
struct HeroFacts {
    name: String,
    sub: String,
    percent: String,
    level: f32,
    at_floor: bool,
}

/// The kind word a display's compact card carries at its right.
fn kind_word(row: &Display) -> String {
    match row.kind {
        Kind::BuiltIn => t("Backlight").to_string(),
        Kind::External => t("DDC/CI").to_string(),
    }
    .to_uppercase()
}

/// The level a display's slider shows: yours while you hold it, else the
/// hardware's (the same value its readout draws).
fn held_level(row: &Display) -> f32 {
    crate::slider_model::held(&slider_key(row)).unwrap_or(row.level)
}

fn hero_facts(row: &Display, floor_pct: u32, held: f32) -> HeroFacts {
    let level = held.clamp(0.0, 1.0);
    let at_floor = floor_pct > 1 && (level * PERCENT).round() as u32 <= floor_pct;
    HeroFacts {
        name: row.label.to_string(),
        sub: if at_floor {
            t("At the minimum").to_string()
        } else {
            match row.kind {
                Kind::BuiltIn => t("Backlight").to_string(),
                Kind::External => t("External monitor over DDC/CI").to_string(),
            }
        },
        percent: percent_text(level).to_string(),
        level,
        at_floor,
    }
}

/// The hero's fill: the surface role mixed toward primary by the level
/// in OKLCH, so the card itself brightens as the screen does. Returns
/// the fill and the ink that reads on it (dark once the level passes
/// the split or the fill is already light, as in light themes).
fn hero_fill(level: f32, palette: &MandaraPalette) -> (Color, Color) {
    let fill = palette.surface_container_high.mix(palette.primary, level);
    let ink = if level >= HERO_INK_SPLIT_LEVEL || fill.lightness() > HERO_INK_SPLIT_LIGHTNESS {
        Color::oklch(HERO_DARK_INK_L, HERO_DARK_INK_C, palette.primary.hue())
    } else {
        palette.on_surface
    };
    (fill, ink)
}

/// The sun seat's shape by level: a many-lobed cookie dim, a rounder
/// cookie mid, the full sunny bright — the glyph morphs with the level
/// on top of it ([`level_icon`]).
const BADGE_SUN_LOW: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 8, depth: 0.25 }, 0.5, 0.0);
const BADGE_SUN_MID: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, 0.5, 0.0);

fn sun_fit(level: f32) -> BadgeFit {
    if level <= 0.34 {
        BADGE_SUN_LOW
    } else if level >= 0.8 {
        BADGE_BUILTIN
    } else {
        BADGE_SUN_MID
    }
}

/// The light hero: name eyebrow and kind sub-line at the top, the held
/// level as the numeral (with the floor pill beside it when the floor
/// binds), the sun seat at the top right morphing with the level, a
/// glow bleeding off that corner, and this display's own slider at the
/// bottom — the numeral is its readout, so no card repeats it.
/// Returns the element and its exact height ([`HERO_H_PX`]).
fn hero_el(facts: &HeroFacts, row: &Display, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let (fill, ink) = hero_fill(facts.level, palette);
    let glow_alpha = HERO_GLOW_ALPHA * (HERO_GLOW_FLOOR + (1.0 - HERO_GLOW_FLOOR) * facts.level);
    let (_, slider) = slider_row_fill(row, palette, Some(ink));
    let el = div()
        .relative()
        .overflow_hidden()
        .h(px(HERO_H_PX))
        .flex_none()
        .rounded(px(crate::style::radius(CARD_RADIUS)))
        .bg(fill.hsla())
        .child(
            shape_div(mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, HERO_SUNNY_PX, ink.with_alpha(glow_alpha))
                .absolute()
                .right(px(-HERO_SUNNY_BLEED_PX))
                .top(px(-HERO_SUNNY_BLEED_PX)),
        )
        .child(
            div()
                .relative()
                .h_full()
                .p(px(PAD))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(HERO_TOP_H_PX))
                        .flex_none()
                        .row()
                        .items_start()
                        .justify_between()
                        .gap(px(tokens::MD))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(
                                    div()
                                        .h(px(EYEBROW_H_PX))
                                        .font_family(mono.clone())
                                        .text_size(px(text::CAPTION))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(ink.with_alpha(0.66).hsla())
                                        .truncate()
                                        .child(facts.name.to_uppercase()),
                                )
                                .child(
                                    div()
                                        .mt(px(HERO_KIND_GAP_PX))
                                        .h(px(HERO_SUB_H_PX))
                                        .text_size(px(text::BODY_S))
                                        .text_color(ink.with_alpha(0.8).hsla())
                                        .truncate()
                                        .child(facts.sub.clone()),
                                ),
                        )
                        .child(shape_badge(level_icon(facts.level), HERO_SUN_PX, sun_fit(facts.level), TURN_BUILTIN, palette)),
                )
                .child(
                    div()
                        .mt(px(tokens::SM))
                        .h(px(HERO_NUM_ROW_H_PX))
                        .flex_none()
                        .row()
                        .items_center()
                        .gap(px(tokens::MD))
                        .child(
                            div()
                                .flex_none()
                                .font_family(UNBOUNDED)
                                .text_size(px(HERO_NUM_PX))
                                .line_height(px(HERO_NUM_ROW_H_PX))
                                .font_weight(FontWeight::BLACK)
                                .font_features(tabular_nums())
                                .text_color(ink.hsla())
                                .whitespace_nowrap()
                                .child(ltr_isolate(&facts.percent)),
                        )
                        .when(facts.at_floor, |el| {
                            el.child(
                                div()
                                    .flex_none()
                                    .rounded_full()
                                    .bg(ink.with_alpha(HERO_FLOOR_PILL_ALPHA).hsla())
                                    .px(px(tokens::MD))
                                    .py(px(tokens::SM))
                                    .child(
                                        div()
                                            .text_size(px(text::BODY_S))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(ink.hsla())
                                            .whitespace_nowrap()
                                            .child(t("At the minimum")),
                                    ),
                            )
                        }),
                )
                .child(div().mt(px(tokens::SM)).child(slider)),
        );
    (el.into_any_element(), HERO_H_PX)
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

/// One display's separated card: its shape badge, name, kind word and
/// level over its slider. The hero display has no card — the hero
/// already states its name and level once, with its slider inside.
fn display_card(row: &Display, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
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
                .child(
                    div()
                        .flex_none()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(kind_word(row)),
                )
                .child(
                    div()
                        .w(px(READOUT_W_PX))
                        .flex_none()
                        .text_end()
                        .font_features(tabular_nums())
                        .text_size(px(text::LABEL))
                        .text_color(palette.on_surface_variant.hsla())
                        .child(ltr_isolate(&readout)),
                ),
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
        let view = View { size_cell: size_cell.clone(), panel_cx: panel_cx.clone() };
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
    let reply = backlight::set_brightness(&b.name, raw).recv_blocking().map_err(|_| t("logind didn't answer").to_string())??;
    crate::brightness_memory::note_builtin(raw as f32 / b.max.max(1) as f32);
    Ok(reply)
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
                crate::brightness_memory::note_monitor(&connector, (percent / f64::from(PERCENT)) as f32);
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
    fn the_hero_names_the_first_display_and_its_level_once() {
        let mut live = live_with(&[(Kind::BuiltIn, "intel_backlight", 0.8), (Kind::External, "DP-1", 0.6), (Kind::External, "HDMI-A-1", 0.35)]);
        let rows = live.displays();
        let f = hero_facts(&rows[0], 1, 0.8);
        assert_eq!((f.name.as_str(), f.percent.as_str()), ("Built-in display", "80%"));
        assert_eq!(f.sub, "Backlight");
        assert!(!f.at_floor);
        assert_eq!(kind_word(&rows[0]), "BACKLIGHT");
        let ext = hero_facts(&rows[1], 1, 0.6);
        assert_eq!((ext.name.as_str(), ext.sub.as_str()), ("DP-1", "External monitor over DDC/CI"));
        assert_eq!(kind_word(&rows[1]), "DDC/CI");
    }

    #[test]
    fn the_minimum_speaks_only_when_it_binds() {
        let mut live = live_with(&[(Kind::BuiltIn, "intel_backlight", 0.25)]);
        let rows = live.displays();
        let at = hero_facts(&rows[0], 25, 0.25);
        assert!(at.at_floor);
        assert_eq!(at.sub, "At the minimum");
        let above = hero_facts(&rows[0], 25, 0.5);
        assert!(!above.at_floor);
        assert_eq!(above.sub, "Backlight");
        // The 1% default floor never speaks.
        let quiet = hero_facts(&rows[0], 1, 0.01);
        assert!(!quiet.at_floor);
    }

    #[test]
    fn the_hero_fill_runs_from_surface_to_primary() {
        for theme in mandara_theme::catalog::builtin() {
            for dark in [false, true] {
                let palette = theme.palette(dark);
                let lo = hero_fill(0.0, &palette).0;
                let hi = hero_fill(1.0, &palette).0;
                assert!((lo.lightness() - palette.surface_container_high.lightness()).abs() < 0.001, "{} dark={dark} lo endpoint", theme.id);
                assert!((hi.lightness() - palette.primary.lightness()).abs() < 0.001, "{} dark={dark} hi endpoint", theme.id);
                if dark {
                    assert!(hi.lightness() > lo.lightness(), "{} dark: the card brightens with the level", theme.id);
                }
            }
        }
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
