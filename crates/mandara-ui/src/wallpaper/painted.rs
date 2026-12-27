//! Painted desktop widgets on the GPUI wallpaper path.
//!
//! The software wallpaper canvas (`crate::backdrop`) owns widgets by default.
//! When that canvas is off or unavailable (`MANDARA_WALLPAPER_RENDERER=gpui`,
//! or a fallback after it fails), [`crate::wallpaper::WallpaperView`] is the
//! desktop — and must still show Studio → Desktop → Widgets items. Cards stay
//! on their own surfaces either way; this module paints the wallpaper-plane
//! kinds with the same software painters Studio's preview uses.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui::{AnyElement, App, IntoElement, ObjectFit, RenderImage, Styled as _, StyledImage as _, Window, img, px};
use mandara_config::ShellConfig;
use mandara_config::desktop_widgets::WidgetKind;
use mandara_theme::Color;

use crate::backdrop::paint::FontNames;
use crate::backdrop::widgets::{self, PreviewLayer, content_key};
use crate::lock::paint::TextPainter;

/// Seconds per minute: clocks refresh with the minute.
const SECS_PER_MINUTE: i64 = 60;
/// Milliseconds in one second (seconds-clock wake).
const MS_PER_SECOND: i64 = 1000;
/// Milliseconds in one minute (clock / date wake remainder).
const MS_PER_MINUTE: i64 = SECS_PER_MINUTE * MS_PER_SECOND;

/// One widget's picture on the GPUI wallpaper.
struct Layer {
    key: u64,
    image: Arc<RenderImage>,
    geom: PreviewLayer,
}

/// Cached wallpaper-plane widgets for one GPUI wallpaper output.
#[derive(Default)]
pub(super) struct Host {
    layers: HashMap<String, Layer>,
    painter: Option<TextPainter>,
}

impl Host {
    /// Drops every cached picture (caller must also `drop_image` them).
    pub(super) fn take_retired(&mut self) -> Vec<Arc<RenderImage>> {
        self.layers.drain().map(|(_, layer)| layer.image).collect()
    }

    /// Positions every painted widget on this output, in paint order.
    /// Also returns when to wake again (minute boundary, second).
    pub(super) fn elements(
        &mut self,
        cfg: &ShellConfig,
        monitor: Option<&str>,
        logical: (f32, f32),
        scale: f32,
        primary: Color,
        window: &mut Window,
        cx: &mut App,
    ) -> (Vec<AnyElement>, Option<Duration>) {
        let editing = crate::desktop_edit::active(cx);
        if cfg.desktop.widgets.hidden && !editing {
            return self.clear(window);
        }
        let outputs: Vec<String> = monitor.map(|m| vec![m.to_string()]).unwrap_or_default();
        let scene = crate::backdrop::widget_scene(cfg, &outputs, cx);
        if scene.items.is_empty() {
            return self.clear(window);
        }
        let names: Vec<&str> = outputs.iter().map(String::as_str).collect();
        let physical = ((logical.0 * scale).round().max(1.0) as u32, (logical.1 * scale).round().max(1.0) as u32);
        let frame = (physical.0 as f32, physical.1 as f32);
        let fonts = FontNames::from(&crate::fonts::fonts(cx));
        let lang = mandara_i18n::language();
        let now = chrono::Local::now();
        let minute = now.timestamp().div_euclid(SECS_PER_MINUTE);
        let second = now.timestamp();
        let on_output: Vec<_> = scene.items.iter().filter(|w| w.place.shows_on(&names)).cloned().collect();
        let mut retired = Vec::new();
        self.layers.retain(|id, layer| {
            let keep = on_output.iter().any(|w| w.id == *id);
            if !keep {
                retired.push(layer.image.clone());
            }
            keep
        });
        let text = self.painter.get_or_insert_with(TextPainter::new);
        text.set_arabic_font(&fonts.arabic);
        for w in &on_output {
            let tick = layer_tick(w, &scene, minute, second, now.timestamp_millis());
            let k = cache_key((
                (content_key(w), widgets::data_key(w, &scene, now.timestamp_millis()), tick),
                (primary.to_rgba8(), scene.surface.to_rgba8(), scene.on_surface.to_rgba8(), &fonts, lang, physical),
                (scene.h24, scene.rtl, scene.reduce_motion, scene.week_start, scene.units.is_imperial(), &scene.weather),
            ));
            if self.layers.get(&w.id).is_some_and(|layer| layer.key == k) {
                continue;
            }
            match widgets::live_layer(w, physical, &fonts, primary, &scene, text) {
                Some((rgba, geom)) => {
                    let image = widgets::render_image(rgba);
                    if let Some(old) = self.layers.insert(w.id.clone(), Layer { key: k, image, geom }) {
                        retired.push(old.image);
                    }
                }
                None => {
                    if let Some(old) = self.layers.remove(&w.id) {
                        retired.push(old.image);
                    }
                }
            }
        }
        text.release_glyphs();
        for image in retired {
            let _ = window.drop_image(image);
        }
        let mut front = Vec::new();
        for w in &on_output {
            let Some(layer) = self.layers.get(&w.id) else { continue };
            let (x, y) = layer.geom.at(&w.place, frame);
            let r = &layer.geom.rect;
            let el = img(layer.image.clone())
                .absolute()
                .left(px(x / scale))
                .top(px(y / scale))
                .w(px(r.w as f32 / scale))
                .h(px(r.h as f32 / scale))
                .object_fit(ObjectFit::Fill)
                .into_any_element();
            front.push(el);
        }
        let wake = wake_after(&scene);
        (front, wake)
    }

    fn clear(&mut self, window: &mut Window) -> (Vec<AnyElement>, Option<Duration>) {
        for image in self.take_retired() {
            let _ = window.drop_image(image);
        }
        (Vec::new(), None)
    }
}

fn cache_key(parts: impl std::hash::Hash) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    Hash::hash(&parts, &mut h);
    h.finish()
}

/// When this widget's painted pixels must change on the GPUI path (one
/// image holds both the software canvas's static and live planes). A tab
/// morph ticks per frame bucket while it runs, then falls back to the
/// minute like every other card; the system stats tiles tick per
/// sample bucket while they show.
fn layer_tick(w: &mandara_config::desktop_widgets::DesktopWidget, scene: &widgets::WidgetScene, minute: i64, second: i64, now_ms: i64) -> u64 {
    if let Some(frame) = widgets::tasks_morph_frame(w, scene, now_ms) {
        return cache_key(frame);
    }
    if widgets::widget_animation(w, scene) {
        return cache_key(widgets::wave_frame(now_ms));
    }
    match &w.kind {
        WidgetKind::Clock(c) if widgets::ticks_seconds(c) => cache_key(second),
        WidgetKind::Stats(_) => cache_key(now_ms.div_euclid(widgets::STATS_SAMPLE_MS)),
        WidgetKind::Productivity(_) if scene.data.pomodoro.as_ref().is_some_and(|p| p.running) => cache_key(second),
        _ => cache_key(minute),
    }
}

fn wake_after(scene: &widgets::WidgetScene) -> Option<Duration> {
    let mut soon = None;
    let push = |slot: &mut Option<Duration>, d: Duration| {
        *slot = Some(slot.map_or(d, |cur| cur.min(d)));
    };
    let desktop_seen = !scene.visible.is_empty();
    let now = chrono::Local::now();
    let until_ms = |period: i64| {
        let into = now.timestamp_millis().rem_euclid(period);
        u64::try_from(period - into).unwrap_or(1).max(1)
    };
    // Tick wakes match the software canvas: nothing while this output is hidden.
    if desktop_seen
        && scene.items.iter().any(|w| {
            matches!(
                w.kind,
                WidgetKind::Clock(_)
                    | WidgetKind::WorldClock(_)
                    | WidgetKind::Countdown(_)
                    | WidgetKind::Date(_)
            )
        })
    {
        push(&mut soon, Duration::from_millis(until_ms(MS_PER_MINUTE)));
    }
    if desktop_seen
        && scene.items.iter().any(|w| matches!(&w.kind, WidgetKind::Clock(c) if widgets::ticks_seconds(c)))
    {
        push(&mut soon, Duration::from_millis(until_ms(MS_PER_SECOND)));
    }
    // A tab morph re-renders per frame for its few hundred ms, then never.
    if desktop_seen
        && scene.items.iter().any(|w| widgets::tasks_morph_frame(w, scene, now.timestamp_millis()).is_some())
    {
        push(&mut soon, Duration::from_millis(widgets::productivity::TAB_FRAME_MS as u64));
    }
    // Travelling waves run at Material's 30 fps only while visible.
    if desktop_seen && scene.items.iter().any(|w| widgets::widget_animation(w, scene)) {
        push(&mut soon, Duration::from_millis(u64::try_from(widgets::WAVE_FRAME_MS).unwrap_or(33)));
    }
    // A running Pomodoro updates its clock every second.
    if desktop_seen
        && scene.items.iter().any(|w| matches!(w.kind, WidgetKind::Productivity(_)))
        && scene.data.pomodoro.as_ref().is_some_and(|p| p.running)
    {
        push(&mut soon, Duration::from_millis(until_ms(MS_PER_SECOND)));
    }
    // The system stats tiles re-read on their sample bucket, only while seen.
    if desktop_seen && scene.items.iter().any(|w| matches!(w.kind, WidgetKind::Stats(_))) {
        push(&mut soon, Duration::from_millis(until_ms(widgets::STATS_SAMPLE_MS)));
    }
    soon
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_config::desktop_widgets::{ClockFace, ClockWidget, DesktopWidget, Placement};

    #[test]
    fn live_layer_paints_an_analog_clock_without_a_software_canvas() {
        let fonts = FontNames::default();
        let mut text = TextPainter::new();
        let widget = DesktopWidget {
            id: "clock-1".into(),
            kind: WidgetKind::Clock(ClockWidget::with_face(ClockFace::Analog)),
            place: Placement { anchor: mandara_config::desktop_widgets::Anchor::TopRight, x: -0.06, y: 0.1, ..Default::default() },
            ..Default::default()
        };
        let scene = widgets::WidgetScene::preview(vec![widget.clone()]);
        let (rgba, geom) = widgets::live_layer(&widget, (1280, 720), &fonts, Color::oklch(0.6, 0.12, 220.0), &scene, &mut text).expect("analog clock paints");
        assert!(rgba.width() > 10 && rgba.height() > 10, "{}×{}", rgba.width(), rgba.height());
        assert!(!geom.rect.is_empty());
        let (x, y) = geom.at(&widget.place, (1280.0, 720.0));
        assert!(x > 0.0 && y >= 0.0, "{x},{y}");
    }

    #[test]
    fn wake_after_asks_for_a_minute_tick() {
        let scene = widgets::WidgetScene {
            items: vec![DesktopWidget { kind: WidgetKind::Clock(Default::default()), ..Default::default() }],
            visible: vec!["DP-1".into()],
            ..Default::default()
        };
        let wake = wake_after(&scene).expect("wake");
        assert!(wake <= Duration::from_millis(MS_PER_MINUTE as u64), "{wake:?}");
    }

    #[test]
    fn wake_after_asks_for_a_second_tick_while_a_seconds_clock_shows() {
        let scene = widgets::WidgetScene {
            items: vec![DesktopWidget { kind: WidgetKind::Clock(ClockWidget { face: ClockFace::Analog, seconds: true, ..Default::default() }), ..Default::default() }],
            visible: vec!["DP-1".into()],
            ..Default::default()
        };
        let wake = wake_after(&scene).expect("wake");
        assert!(wake <= Duration::from_millis(MS_PER_SECOND as u64), "{wake:?}");
    }

    #[test]
    fn wake_after_asks_for_a_sample_tick_while_stats_tiles_show() {
        use mandara_config::desktop_widgets::StatsWidget;
        let stats = DesktopWidget { kind: WidgetKind::Stats(StatsWidget::default()), ..Default::default() };
        let scene = widgets::WidgetScene {
            items: vec![stats.clone()],
            visible: vec!["DP-1".into()],
            ..Default::default()
        };
        let wake = wake_after(&scene).expect("wake");
        assert!(wake <= Duration::from_millis(widgets::STATS_SAMPLE_MS as u64), "{wake:?}");
        let hidden = widgets::WidgetScene { items: vec![stats], ..Default::default() };
        assert!(wake_after(&hidden).is_none(), "nor while the desktop is hidden");
    }

    #[test]
    fn wake_after_stays_quiet_while_the_desktop_is_hidden() {
        let scene = widgets::WidgetScene {
            items: vec![
                DesktopWidget { kind: WidgetKind::Clock(Default::default()), ..Default::default() },
                DesktopWidget { kind: WidgetKind::Clock(ClockWidget { face: ClockFace::Analog, seconds: true, ..Default::default() }), ..Default::default() },
            ],
            visible: Vec::new(),
            ..Default::default()
        };
        assert!(wake_after(&scene).is_none());
    }
}
