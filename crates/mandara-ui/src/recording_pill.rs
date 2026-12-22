//! The floating recording pill: a small chromatic-glass capsule on the
//! display being recorded — red dot, elapsed time, pause and stop — for
//! people who start a recording from the launcher, a shortcut or a slash
//! command and keep the Screenshot plugin off their bar
//! (`[plugins.settings.screenshot] record_indicator = "pill"`).
//!
//! It opens on the display being recorded, beside its frame and clear of
//! the bar's band, and closes when the recording ends: nothing stays mapped
//! while idle, and the pill repaints once a second while it is up. Where
//! the Screenshot chip is already on that display's main bar the chip says
//! it instead (see [`chip_in_bar`]).
//!
//! The other kinds of indicator
//! ([`mandara_config::recorder::RecordIndicator`]): `bar` shows the
//! Screenshot chip in the bar until the recording ends (see
//! [`crate::shell`]), `off` leaves the launcher and the shortcut.

use std::time::Instant;

use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer};
use gpui::prelude::FluentBuilder as _;
use gpui::{App, AppContext as _, Context, FontWeight, Global, InteractiveElement as _, IntoElement, ParentElement, Render, StatefulInteractiveElement as _, Styled, Window, WindowHandle, div, px};
use mandara_config::recorder::RecordIndicator;
use mandara_core::{FrameClock, InputMaskRegistry, LayerSurfaceSpec, SpringConfig, SpringValue, SurfaceRole, ToGpui};

use crate::bidi::Bidi as _;
use crate::icons::icon;
use crate::kit::{alpha, text};
use crate::recorder;
use crate::state::config;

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
const RISE_PX: f32 = 10.0;

/// Surface size for the pill and its edge's slack.
fn surface_size() -> (f32, f32) {
    let w = PAD_START_PX + DOT_PX + DOT_GAP_PX + CLOCK_W_PX + GAP_PX * 2.0 + BUTTON_PX * 2.0 + PAD_END_PX;
    ((w + EDGE_ROOM_PX * 2.0).round(), (PILL_H_PX + EDGE_ROOM_PX * 2.0).round())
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
    // The display being recorded (the countdown's too), not whichever one
    // happens to have the focus: the pill belongs on the screen it films.
    let recorded = recorder::recorder(cx).and_then(|r| r.read(cx).recording_output.clone());
    let display = recorded
        .as_deref()
        .and_then(|name| crate::outputs::display_for(name, cx))
        .or_else(|| crate::outputs::transient_display(mandara_config::outputs::SurfaceKind::Osd, crate::outputs::focused_monitor, cx));
    let mut spec = LayerSurfaceSpec::overlay(SurfaceRole::Osd, gpui::size(px(w), px(h)), display).with_keyboard(KeyboardInteractivity::None);
    spec.layer = Layer::Overlay;
    // The corner away from the bar's edge: top right, top left in Arabic.
    let rtl = crate::bidi::rtl();
    spec.anchor = if rtl { Anchor::TOP | Anchor::LEFT } else { Anchor::TOP | Anchor::RIGHT };
    // Respect exclusive zones: the pill clears the bar's own band.
    spec.exclusive_zone = Some(px(0.0));
    let edge = px(EDGE_ROOM_PX + EDGE_GAP_PX);
    let (start, end) = if rtl { (edge, px(0.0)) } else { (px(0.0), edge) };
    spec.margin = (edge, end, start, px(0.0));
    match cx.open_window(spec.window_options(), |window, cx| cx.new(|cx| RecordingPillView::new(window, cx))) {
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

struct RecordingPillView {
    appear: SpringValue<f32>,
    clock: FrameClock,
    mask: InputMaskRegistry,
}

impl RecordingPillView {
    fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        // The recorder's own second ticks the elapsed time.
        if let Some(rec) = recorder::recorder(cx) {
            let clock = rec.read(cx).clock.clone();
            cx.observe(&clock, |_, _, cx| cx.notify()).detach();
        }
        Self { appear: SpringValue::new(0.0, appear_spring()), clock: FrameClock::default(), mask: InputMaskRegistry::new() }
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
        self.appear.set_target(1.0);
        let dt = self.clock.tick(Instant::now());
        if self.appear.step(dt) {
            window.request_animation_frame();
        } else {
            self.clock.idle();
        }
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
                        el.cursor_pointer().hover(move |s| s.bg(p.on_surface.with_alpha(hover).hsla())).on_click(cx.listener(move |_, _: &gpui::ClickEvent, _, cx| {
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
        div()
            .size_full()
            .font_family(f.ui.clone())
            .text_color(p.on_surface.hsla())
            .flex()
            .items_center()
            .justify_center()
            .child(pill)
            .child(self.mask.commit())
            .into_any_element()
    }
}
