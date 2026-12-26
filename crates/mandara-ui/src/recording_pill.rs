//! The floating recording pill: a small chromatic-glass capsule on the
//! display being recorded — red dot, elapsed time, pause and stop — for
//! people who start a recording from the launcher, a shortcut or a slash
//! command and keep the Screenshot plugin off their bar
//! (`[plugins.settings.screenshot] record_indicator = "pill"`).
//!
//! It opens on the display being recorded, beside its frame and clear of
//! the bar's band, and closes when the recording ends: nothing stays mapped
//! while idle, and the pill repaints once a second while it is up. Drag it
//! to any corner of the usable area; it springs magnetically to the nearest
//! one and remembers that corner. Where the Screenshot chip is already on
//! that display's main bar the chip says it instead (see [`chip_in_bar`]).
//!
//! The other kinds of indicator
//! ([`mandara_config::recorder::RecordIndicator`]): `bar` shows the
//! Screenshot chip in the bar until the recording ends (see
//! [`crate::shell`]), `off` leaves the launcher and the shortcut.

use std::time::Instant;

use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, Context, CursorStyle, DispatchPhase, DisplayId, FontWeight, Global, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Point, Render, StatefulInteractiveElement as _, Styled, Window, WindowHandle, canvas, div, point, px,
};
use mandara_config::ShellConfig;
use mandara_config::outputs::SurfaceKind;
use mandara_config::recorder::{RecordIndicator, RecordPillCorner, RecorderSettings};
use mandara_core::{FrameClock, InputMaskRegistry, LayerSurfaceSpec, SpringConfig, SpringValue, SurfaceRole, ToGpui};

use crate::bidi::Bidi as _;
use crate::dismiss::Rect;
use crate::floating::geom;
use crate::icons::icon;
use crate::kit::{alpha, text};
use crate::recorder;
use crate::state::{config, update_config};

/// Dot, glyph and spacing of the pill, logical px.
const DOT_PX: f32 = 9.0;
const BUTTON_PX: f32 = 26.0;
const GLYPH_PX: f32 = 13.0;
const PAD_START_PX: f32 = 15.0;
const PAD_END_PX: f32 = 7.0;
const GAP_PX: f32 = 7.0;
const DOT_GAP_PX: f32 = 8.0;
const PILL_H_PX: f32 = 34.0;
/// Width of the clock column: the pill never widens or narrows as the time
/// passes `9:59`.
const CLOCK_W_PX: f32 = 46.0;
/// Slack the surface keeps around the pill (its anti-aliased edge).
const EDGE_ROOM_PX: f32 = 2.0;
/// Gap between the pill and the display's frame or bar.
const EDGE_GAP_PX: f32 = 10.0;
/// Surface inset from the usable area's corner edges, so the visible pill
/// sits [`EDGE_GAP_PX`] inside.
const CORNER_INSET_PX: f32 = EDGE_GAP_PX - EDGE_ROOM_PX;
/// Layer-shell exclusive zone `-1`: placed against the whole output.
const IGNORE_ZONES: f32 = -1.0;
/// Pointer travel below this is still a click on the pill.
const MOVE_SLOP_PX: f32 = 3.0;
/// Sub-quarter-pixel travel is invisible on the layer margins.
const SNAP_REST_EPSILON_PX: f32 = 0.25;
/// Config key under `[plugins.settings.screenshot]`.
const PILL_CORNER_KEY: &str = "record_pill_corner";
/// The capsule is as round as it is tall.
const CAPSULE_SHARE: f32 = 0.5;
/// Fill and rim of the capsule. No shadow: a soft one drew as a rectangle
/// behind the capsule, and MangoWM blurs translucent shadows into halos.
const FILL_ALPHA: f32 = 0.94;
const RIM_ALPHA: f32 = 0.16;
/// The pause button's tint while the recording is paused.
const PAUSED_TINT_ALPHA: f32 = 0.16;
/// Motion: the pill rises and springs in.
/// The recording pill is a small surface: M3 spatial fast.
fn appear_spring() -> SpringConfig { mandara_core::spring::spatial_fast() }
/// The magnetic settle after a drag travels across the display.
fn snap_spring() -> SpringConfig { mandara_core::spring::spatial_default() }
const RISE_PX: f32 = 10.0;

/// Surface size for the pill and its edge's slack.
fn surface_size() -> (f32, f32) {
    let w = PAD_START_PX + DOT_PX + DOT_GAP_PX + CLOCK_W_PX + GAP_PX * 2.0 + BUTTON_PX * 2.0 + PAD_END_PX;
    ((w + EDGE_ROOM_PX * 2.0).round(), (PILL_H_PX + EDGE_ROOM_PX * 2.0).round())
}

/// Surface top-left for `corner` inside `area`, rounded to whole pixels.
fn corner_origin(corner: RecordPillCorner, size: (f32, f32), area: Rect) -> (f32, f32) {
    let x = if corner.is_right() { area.x + area.w - CORNER_INSET_PX - size.0 } else { area.x + CORNER_INSET_PX };
    let y = if corner.is_bottom() { area.y + area.h - CORNER_INSET_PX - size.1 } else { area.y + CORNER_INSET_PX };
    let (x, y) = geom::clamp_origin((x, y), size, area, 0.0);
    (x.round(), y.round())
}

/// The corner whose resting top-left is nearest `origin`.
fn snap_corner(origin: (f32, f32), size: (f32, f32), area: Rect) -> RecordPillCorner {
    let mut best = RecordPillCorner::default();
    let mut best_dist = f32::INFINITY;
    for corner in RecordPillCorner::ALL {
        let target = corner_origin(corner, size, area);
        let dist = (origin.0 - target.0).powi(2) + (origin.1 - target.1).powi(2);
        if dist < best_dist {
            best_dist = dist;
            best = corner;
        }
    }
    best
}

/// Where the surface goes while dragged from `press` to `pointer`, kept
/// inside `area`. `origin` is the surface origin the pointer coordinates are
/// relative to, so callers pass the last origin committed to the compositor,
/// not a requested one still waiting for the next frame.
fn dragged_origin(origin: (f32, f32), pointer: (f32, f32), press: (f32, f32), size: (f32, f32), area: Rect) -> (f32, f32) {
    let want = (origin.0 + pointer.0 - press.0, origin.1 + pointer.1 - press.1);
    let (x, y) = geom::clamp_origin(want, size, area, 0.0);
    (x.round(), y.round())
}

/// Whether the pill belongs on screen: it is the chosen indicator, a
/// recording is running or counting down, and the Screenshot chip isn't
/// showing in a bar on this display.
pub fn wanted(cx: &App) -> bool {
    let cfg = config(cx).read(cx);
    let cfg = cfg.get();
    recorder::settings(cx).record_indicator == RecordIndicator::Pill && recorder::is_engaged(cx) && !chip_in_bar(cfg, cx)
}

/// Whether the Screenshot chip is on the main bar of the display being
/// recorded: the chip alone then says what is recording. A side bar's
/// column doesn't count (it is easy to miss there), so the pill still
/// shows.
fn chip_in_bar(cfg: &mandara_config::ShellConfig, cx: &App) -> bool {
    let id = crate::plugins::screenshot::ID;
    let on_the_bar = [&cfg.bar.left, &cfg.bar.center, &cfg.bar.right].into_iter().any(|z| z.iter().any(|x| x == id));
    // …of the display being recorded: a bar elsewhere doesn't help there.
    let recorded = recorder::recorder(cx).and_then(|r| r.read(cx).recording_output.clone());
    on_the_bar && recorded.is_none_or(|m| cfg.bar_on_output(&m))
}

/// The output the pill lives on and its logical size.
struct PillTarget {
    output: String,
    display: Option<DisplayId>,
    screen: (f32, f32),
}

/// The display being recorded (the countdown's too), not whichever one
/// happens to have the focus: the pill belongs on the screen it films.
/// Absolute placement needs that output's own logical size.
fn pill_target(cx: &App) -> PillTarget {
    let outputs = crate::outputs::geometries(cx);
    let recorded = recorder::recorder(cx).and_then(|r| r.read(cx).recording_output.clone());
    let cfg = config(cx).read(cx).snapshot();
    let geo = recorded
        .as_deref()
        .and_then(|name| outputs.iter().find(|o| o.has_size() && o.name.eq_ignore_ascii_case(name.trim())))
        .or_else(|| {
            crate::outputs::pick_output(&outputs, crate::outputs::focused_monitor(cx).as_deref(), &cfg.displays, SurfaceKind::Osd)
                .filter(|o| o.has_size())
        });
    let output = geo.map(|g| g.name.clone()).or(recorded).or_else(|| crate::outputs::focused_monitor(cx)).unwrap_or_default();
    let display = geo
        .and_then(|g| crate::outputs::display_for(&g.name, cx))
        .or_else(|| crate::outputs::transient_display(SurfaceKind::Osd, crate::outputs::focused_monitor, cx));
    let screen = geo.map(crate::outputs::logical_size).unwrap_or_else(|| crate::overlays::primary_output_size(cx));
    PillTarget { output, display, screen }
}

/// The open pill surface.
struct PillWindow(Option<WindowHandle<RecordingPillView>>);
impl Global for PillWindow {}

fn is_open(cx: &App) -> bool {
    cx.try_global::<PillWindow>().and_then(|p| p.0.as_ref()).is_some_and(|h| cx.windows().iter().any(|w| w.window_id() == h.window_id()))
}

/// Installs the pill and keeps it in step with the recorder and its
/// setting.
pub fn init(cx: &mut App) {
    cx.set_global(PillWindow(None));
    cx.observe(&config(cx), |_: gpui::Entity<mandara_config::ConfigStore>, cx| sync(cx)).detach();
    if let Some(rec) = recorder::recorder(cx) {
        // Starting, pausing and stopping open or close the pill; it does
        // nothing at all while idle.
        cx.observe(&rec, |_: gpui::Entity<recorder::Recorder>, cx| sync(cx)).detach();
    }
    sync(cx);
}

/// Opens or closes the pill to match [`wanted`] (idempotent).
pub fn sync(cx: &mut App) {
    let open = is_open(cx);
    if wanted(cx) {
        if !open {
            open_pill(cx);
        }
    } else if open {
        close_pill(cx);
    }
}

fn open_pill(cx: &mut App) {
    let (w, h) = surface_size();
    let PillTarget { output, display, screen } = pill_target(cx);
    let cfg = config(cx).read(cx).snapshot();
    let corner = RecorderSettings::from_plugins(&cfg.plugins).pill_corner;
    let zone = crate::shell::ExclusionView::zone_for(cfg.bar.position, &cfg, &output);
    let area = geom::usable_area(screen, cfg.bar.position, zone);
    let origin = corner_origin(corner, (w, h), area);
    let mut spec = LayerSurfaceSpec::overlay(SurfaceRole::Osd, gpui::size(px(w), px(h)), display).with_keyboard(KeyboardInteractivity::None);
    spec.layer = Layer::Overlay;
    spec.anchor = Anchor::TOP | Anchor::LEFT;
    spec.exclusive_zone = Some(px(IGNORE_ZONES));
    spec.margin = (px(origin.1), px(0.0), px(0.0), px(origin.0));
    match cx.open_window(spec.window_options(), move |_, cx| cx.new(|cx| RecordingPillView::new(output, screen, origin, cx))) {
        Ok(handle) => cx.set_global(PillWindow(Some(handle))),
        Err(err) => tracing::warn!("recording pill: {err:#}"),
    }
}

fn close_pill(cx: &mut App) {
    let handle = cx.try_global::<PillWindow>().and_then(|p| p.0);
    let Some(handle) = handle else { return };
    cx.set_global(PillWindow(None));
    let _ = handle.update(cx, |_, window, _| window.remove_window());
}

#[derive(Copy, Clone, Debug)]
struct Drag {
    /// Window-local pointer where the press landed.
    press: (f32, f32),
    moved: bool,
}

struct RecordingPillView {
    appear: SpringValue<f32>,
    clock: FrameClock,
    mask: InputMaskRegistry,
    /// Connector name of the display the pill opens on.
    output: String,
    /// Logical size of that display.
    screen: (f32, f32),
    /// Surface top-left on the display; springs back to its corner after a drag.
    origin: SpringValue<Point<gpui::Pixels>>,
    /// Rounded origin last committed as layer margins. Pointer events are
    /// relative to the surface at this origin, so drags advance it only on
    /// the next frame, never inside a burst of motion events.
    applied: Option<(f32, f32)>,
    drag: Option<Drag>,
}

impl RecordingPillView {
    fn new(output: String, screen: (f32, f32), origin: (f32, f32), cx: &mut Context<Self>) -> Self {
        // The recorder's own second ticks the elapsed time.
        if let Some(rec) = recorder::recorder(cx) {
            let clock = rec.read(cx).clock.clone();
            cx.observe(&clock, |_, _, cx| cx.notify()).detach();
        }
        // A corner picked in Studio (or a bar position change) moves the pill live.
        cx.observe(&config(cx), |_, _, cx| cx.notify()).detach();
        Self {
            appear: SpringValue::new(0.0, appear_spring()),
            clock: FrameClock::default(),
            mask: InputMaskRegistry::new(),
            output,
            screen,
            origin: SpringValue::new(point(px(origin.0), px(origin.1)), snap_spring()).with_rest_epsilon(SNAP_REST_EPSILON_PX),
            applied: Some(origin),
            drag: None,
        }
    }

    /// Where the pill may rest and be dragged: the output less the bar's band.
    fn usable_area(&self, cfg: &ShellConfig) -> Rect {
        let zone = crate::shell::ExclusionView::zone_for(cfg.bar.position, cfg, &self.output);
        geom::usable_area(self.screen, cfg.bar.position, zone)
    }

    fn area(&self, cx: &App) -> Rect {
        let cfg = config(cx).read(cx).snapshot();
        self.usable_area(&cfg)
    }

    /// Commits the surface's top-left to the layer margins when it changed.
    fn place(&mut self, window: &mut Window, origin: (f32, f32)) {
        let origin = (origin.0.round(), origin.1.round());
        if self.applied == Some(origin) {
            return;
        }
        self.applied = Some(origin);
        window.set_layer_margin((px(origin.1), px(0.0), px(0.0), px(origin.0)));
    }

    /// Surface origin on the display, or the rounded origin last committed
    /// to the layer margins.
    fn current_origin(&self) -> (f32, f32) {
        self.applied.unwrap_or_else(|| {
            let p = self.origin.value();
            (f32::from(p.x).round(), f32::from(p.y).round())
        })
    }

    fn start_drag(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) {
        let current = self.current_origin();
        self.origin.snap_to(point(px(current.0), px(current.1)));
        self.drag = Some(Drag { press: (f32::from(e.position.x), f32::from(e.position.y)), moved: false });
        cx.notify();
    }

    fn pointer_moved(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            // A synthetic enter can arrive with no button while the drag is
            // live; only a real release (or a stale click with no travel)
            // ends it, so the pill never snaps mid-drag.
            if self.drag.as_ref().is_some_and(|drag| !drag.moved) {
                self.drag = None;
                cx.notify();
            }
            return;
        }
        let Some(drag) = self.drag.as_mut() else { return };
        let local = (f32::from(e.position.x), f32::from(e.position.y));
        if !drag.moved {
            if (local.0 - drag.press.0).hypot(local.1 - drag.press.1) < MOVE_SLOP_PX {
                return;
            }
            drag.moved = true;
        }
        let press = drag.press;
        // Measure from the last committed origin: several motion events can
        // be read while the compositor has not moved the surface yet, and
        // advancing the origin per event would count their travel repeatedly
        // and fling the pill to a corner. `Render` commits the result.
        let next = dragged_origin(self.current_origin(), local, press, surface_size(), self.area(cx));
        self.origin.snap_to(point(px(next.0), px(next.1)));
        cx.notify();
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else { return };
        if drag.moved {
            let area = self.area(cx);
            let p = self.origin.value();
            let at = (f32::from(p.x).round(), f32::from(p.y).round());
            let corner = snap_corner(at, surface_size(), area);
            let (x, y) = corner_origin(corner, surface_size(), area);
            self.origin.set_target(point(px(x), px(y)));
            if corner != RecorderSettings::from_plugins(&config(cx).read(cx).get().plugins).pill_corner {
                update_config(cx, |c| {
                    c.plugins
                        .settings
                        .entry(crate::plugins::screenshot::ID.to_string())
                        .or_default()
                        .insert(PILL_CORNER_KEY.to_string(), toml::Value::String(corner.id().to_string()));
                });
            }
        }
        cx.notify();
    }
}

impl Render for RecordingPillView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = mandara_core::frame_palette(window, cx);
        let f = crate::fonts::fonts(cx);
        let (clock, paused, counting) = recorder::recorder(cx).map_or((None, false, None), |r| {
            let r = r.read(cx);
            (r.clock(), r.paused(), r.countdown_left())
        });
        let cfg = config(cx).read(cx).snapshot();
        let area = self.usable_area(&cfg);
        let corner = RecorderSettings::from_plugins(&cfg.plugins).pill_corner;
        if self.drag.is_none() {
            let (x, y) = corner_origin(corner, surface_size(), area);
            self.origin.set_target(point(px(x), px(y)));
        }
        self.appear.set_target(1.0);
        let dt = self.clock.tick(Instant::now());
        let appearing = self.appear.step(dt);
        let moving = self.origin.step(dt);
        if appearing || moving {
            window.request_animation_frame();
        } else {
            self.clock.idle();
        }
        let origin = self.origin.value();
        self.place(window, (f32::from(origin.x), f32::from(origin.y)));
        let shown = self.appear.value().clamp(0.0, 1.0);
        let coral = p.urgent_coral;
        let hover = alpha::ICON_BUTTON_HOVER_MIN;
        // A countdown counts down to the start; a recording counts up, and
        // greys out while it is paused.
        let label = match (counting, clock) {
            (Some(left), _) => left.to_string(),
            (None, Some(clock)) => clock,
            (None, None) => String::new(),
        };
        let tint = paused.then_some(p.primary.with_alpha(PAUSED_TINT_ALPHA));
        let pill = div()
            .id("recording-pill")
            .occlude()
            .relative()
            .ltr_row()
            .items_center()
            .gap(px(GAP_PX))
            .h(px(PILL_H_PX))
            .pl(px(PAD_START_PX))
            .pr(px(PAD_END_PX))
            .mt(px((1.0 - shown) * -RISE_PX))
            .opacity(shown)
            .cursor(if self.drag.is_some() { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, _, cx| this.start_drag(e, cx)))
            .rounded(px(crate::style::radius(PILL_H_PX * CAPSULE_SHARE)))
            .overflow_hidden()
            .bg(p.surface_container.with_alpha(FILL_ALPHA).hsla())
            .border_1()
            .border_color(p.outline.with_alpha(RIM_ALPHA).hsla())
            .child(div().size(px(DOT_PX)).flex_none().rounded_full().bg(coral.hsla()))
            .child(
                div()
                    .w(px(CLOCK_W_PX))
                    .flex_none()
                    .font_family(f.mono.clone())
                    .font_features(crate::fonts::tabular_nums())
                    .text_size(px(text::BODY_S))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if paused { p.on_surface_variant.hsla() } else { coral.hsla() })
                    .child(label),
            )
            .child(
                div()
                    .id("recording-pill-pause")
                    .flex_none()
                    .size(px(BUTTON_PX))
                    .rounded_full()
                    .when_some(tint, |el, tint| el.bg(tint.hsla()))
                    // A countdown can't be paused, only stopped.
                    .when(counting.is_none(), |el| {
                        el.cursor_pointer()
                            .hover(move |s| s.bg(p.on_surface.with_alpha(hover).hsla()))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |_, _: &gpui::ClickEvent, _, cx| {
                                let _ = recorder::set_paused(Some(!paused), cx);
                                cx.notify();
                            }))
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(if paused { "play" } else { "pause" }, GLYPH_PX, p.on_surface)),
            )
            .child(
                div()
                    .id("recording-pill-stop")
                    .flex_none()
                    .size(px(BUTTON_PX))
                    .rounded_full()
                    .cursor_pointer()
                    .hover(move |s| s.bg(coral.with_alpha(hover).hsla()))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|_, _: &gpui::ClickEvent, _, cx| {
                        let _ = recorder::stop(cx);
                        cx.notify();
                    }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("stop", GLYPH_PX, coral)),
            )
            .child(self.mask.region());
        let mut root = div()
            .size_full()
            .font_family(f.ui.clone())
            .text_color(p.on_surface.hsla())
            .flex()
            .items_center()
            .justify_center();
        let view = cx.entity().downgrade();
        let moves = view.clone();
        let ups = view;
        root = root.child(
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            let _ = moves.update(cx, |this, cx| this.pointer_moved(e, cx));
                        }
                    });
                    window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                            let _ = ups.update(cx, |this, cx| this.finish_drag(cx));
                        }
                    });
                },
            )
            .absolute()
            .size_0(),
        );
        root.child(pill).child(self.mask.commit()).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f32, f32) = (155.0, 38.0);

    fn area() -> Rect {
        Rect::new(0.0, 40.0, 1920.0, 1040.0)
    }

    #[test]
    fn corners_sit_the_visible_gap_inside_the_usable_area() {
        let a = area();
        assert_eq!(corner_origin(RecordPillCorner::TopLeft, SIZE, a), (CORNER_INSET_PX, a.y + CORNER_INSET_PX));
        assert_eq!(corner_origin(RecordPillCorner::TopRight, SIZE, a), (a.x + a.w - CORNER_INSET_PX - SIZE.0, a.y + CORNER_INSET_PX));
        assert_eq!(corner_origin(RecordPillCorner::BottomLeft, SIZE, a), (CORNER_INSET_PX, a.y + a.h - CORNER_INSET_PX - SIZE.1));
        assert_eq!(
            corner_origin(RecordPillCorner::BottomRight, SIZE, a),
            (a.x + a.w - CORNER_INSET_PX - SIZE.0, a.y + a.h - CORNER_INSET_PX - SIZE.1)
        );
    }

    #[test]
    fn corners_snap_to_the_nearest_one_and_round_trip() {
        let a = area();
        for corner in RecordPillCorner::ALL {
            assert_eq!(snap_corner(corner_origin(corner, SIZE, a), SIZE, a), corner);
        }
        assert_eq!(snap_corner((200.0, 100.0), SIZE, a), RecordPillCorner::TopLeft);
        assert_eq!(snap_corner((1700.0, 100.0), SIZE, a), RecordPillCorner::TopRight);
        assert_eq!(snap_corner((200.0, 1000.0), SIZE, a), RecordPillCorner::BottomLeft);
        assert_eq!(snap_corner((1700.0, 1000.0), SIZE, a), RecordPillCorner::BottomRight);
    }

    #[test]
    fn dragging_follows_the_pointer_and_stays_inside_the_usable_area() {
        let a = area();
        let start = corner_origin(RecordPillCorner::TopLeft, SIZE, a);
        let moved = dragged_origin(start, (120.0, 70.0), (50.0, 20.0), SIZE, a);
        assert_eq!(moved, (start.0 + 70.0, start.1 + 50.0));
        assert_eq!(dragged_origin(start, (-500.0, -500.0), (50.0, 20.0), SIZE, a), (a.x, a.y));
        assert_eq!(
            dragged_origin(start, (5000.0, 5000.0), (50.0, 20.0), SIZE, a),
            (a.x + a.w - SIZE.0, a.y + a.h - SIZE.1)
        );
    }

    #[test]
    fn batched_moves_measure_from_the_committed_origin() {
        let a = area();
        let committed = corner_origin(RecordPillCorner::TopRight, SIZE, a);
        let press = (80.0, 18.0);
        // Two motion events read before the next frame moved the surface:
        // both positions stay relative to `committed`, so the last pointer
        // wins instead of each move adding onto the previous requested one.
        let first = dragged_origin(committed, (70.0, 18.0), press, SIZE, a);
        let second = dragged_origin(committed, (40.0, 18.0), press, SIZE, a);
        assert_eq!(first, (committed.0 - 10.0, committed.1));
        assert_eq!(second, (committed.0 - 40.0, committed.1));
        assert_ne!(second, dragged_origin(first, (40.0, 18.0), press, SIZE, a));
    }

    #[test]
    fn an_area_too_small_for_the_pill_stays_safe() {
        let tiny = Rect::new(0.0, 40.0, 80.0, 20.0);
        for corner in RecordPillCorner::ALL {
            assert_eq!(corner_origin(corner, SIZE, tiny), (tiny.x, tiny.y));
        }
    }
}
