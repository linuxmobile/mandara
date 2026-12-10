//! Fitted gallery pictures, rendered at their destination resolution.
//! Sample data belongs to this preview path; live desktop scenes never use it.

use chrono::Local;
use mandara_config::desktop_widgets::{Anchor, DesktopWidget, WidgetKind};
use mandara_theme::MandaraPalette;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

use super::{EventItem, MediaInfo, OutputCx, WidgetScene};
use crate::backdrop::paint::FontNames;
use crate::lock::paint::TextPainter;

pub mod info;

/// Keep the plate, antialiasing and shadows clear of the tile's rim.
const CONTENT_FRACTION: f32 = 0.88;
/// Alpha a pixel needs to count as painted content, above a faint fringe.
const CONTENT_ALPHA: u8 = 8;
/// Tiny labels may need more zoom than a desktop placement permits; cap
/// malformed metrics without imposing the saved placement’s scale limit.
const MAX_FIT_SCALE: f32 = 64.0;
/// Cover art follows tile density, bounded above the widest 4× tile.
const COVER_MAX_PX: u32 = 1024;
/// The sample player is paused a minute into a three-minute track.
const TRACK_MS: i64 = 180_000;
const POSITION_MS: i64 = 60_000;
/// An illustrative slider position, confined to labelled gallery previews.
const SAMPLE_LEVEL: f32 = 0.65;

/// Use labelled preview data without reading the user’s accounts or media history.
fn sample_scene(widget: &DesktopWidget, palette: &MandaraPalette, cover_px: u32) -> WidgetScene {
    let now = Local::now();
    let mut scene = WidgetScene::preview(vec![widget.clone()]);
    scene.on_surface = palette.on_surface;
    scene.surface = palette.surface_container;
    scene.data.palette = super::super::palette_colors(palette);
    info::populate(&mut scene, widget, Some(palette), cover_px);
    if let WidgetKind::Toggles(toggles) = &widget.kind {
        scene.data.toggles = super::toggle_ids(toggles).into_iter().enumerate().map(|(i, id)| (id, i % 2 == 0)).collect();
    }
    if let WidgetKind::Sliders(sliders) = &widget.kind {
        let levels = if sliders.levels.is_empty() { vec!["volume".into(), "brightness".into()] } else { sliders.levels.clone() };
        scene.data.levels = levels.into_iter().map(|id| (id, SAMPLE_LEVEL)).collect();
    }
    if matches!(widget.kind, WidgetKind::Media(_)) {
        let cover_px = cover_px.clamp(1, COVER_MAX_PX);
        let mut cover = Pixmap::new(cover_px, cover_px).unwrap();
        let [r, g, b, a] = palette.primary.to_rgba8();
        cover.fill(tiny_skia::Color::from_rgba8(r, g, b, a));
        if let Some(icon) = crate::backdrop::paint::icon_pixmap("music", cover_px, palette.on_primary) {
            cover.draw_pixmap(0, 0, icon.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        scene.data.media = Some(MediaInfo {
            title: mandara_i18n::t("Example track").into(), artist: mandara_i18n::t("Example artist").into(), playing: false,
            position_ms: POSITION_MS, at_ms: now.timestamp_millis(), rate: 1.0, length_ms: TRACK_MS, live: false,
            art: Some(super::layout::Picture { key: super::key((palette.primary.to_rgba8(), palette.on_primary.to_rgba8(), cover_px)), pixmap: std::sync::Arc::new(cover) }),
            lyrics: vec![(0, mandara_i18n::t("Example track").into()), (POSITION_MS, mandara_i18n::t("Preview").into())], lyrics_loading: false,
        });
    }
    if matches!(widget.kind, WidgetKind::Date(_)) {
        scene.data.events.push(EventItem { day: now.date_naive(), last_day: now.date_naive(), start_ms: now.timestamp_millis(), end_ms: now.timestamp_millis() + TRACK_MS, all_day: true, title: mandara_i18n::t("Preview").into(), color: None });
    }
    if matches!(widget.kind, WidgetKind::Sky(_)) {
        scene.data.place = mandara_services::world_clock::DEFAULT_CITIES.first().and_then(|name| mandara_services::world_clock::resolve(name)).and_then(|city| city.coords);
    }
    scene
}

/// Fit the visible vector bounds while reserving space for paint effects.
fn scale_for(size: (u32, u32), bounds: (f32, f32)) -> Option<f32> {
    if !bounds.0.is_finite() || !bounds.1.is_finite() || bounds.0 <= 0.0 || bounds.1 <= 0.0 { return None; }
    Some(((size.0 as f32 / bounds.0).min(size.1 as f32 / bounds.1) * CONTENT_FRACTION).clamp(MAX_FIT_SCALE.recip(), MAX_FIT_SCALE))
}

// Live painters reserve redraw space with transparent marks. A gallery
// picture fits the visible content, including short lyric samples.
fn visible_layout(mut laid: super::Laid) -> super::Laid {
    laid.comp.marks.retain(|mark| mark.opacity > 0.0);
    laid.comp.normalize();
    let bounds = super::draw::rotated_size((laid.comp.size.0 + 2.0 * laid.margin, laid.comp.size.1 + 2.0 * laid.margin), laid.rotation);
    laid.outer.2 = bounds.0;
    laid.outer.3 = bounds.1;
    laid
}

/// The bounding box `(x, y, w, h)` of a picture's painted content: every
/// pixel with alpha above [`CONTENT_ALPHA`]. `None` when nothing is painted.
fn content_rect(img: &image::RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let (mut min_x, mut min_y) = (u32::MAX, u32::MAX);
    let (mut max_x, mut max_y) = (0, 0);
    let mut found = false;
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] <= CONTENT_ALPHA {
            continue;
        }
        found = true;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    found.then(|| (min_x, min_y, max_x + 1 - min_x, max_y + 1 - min_y))
}

/// `content` fitted inside `target`, keeping aspect within
/// [`CONTENT_FRACTION`] of it in both dimensions. Tiny content scales up,
/// full-bleed content scales down.
fn fit_size(content: (u32, u32), target: (u32, u32)) -> (u32, u32) {
    let max_w = ((target.0 as f32 * CONTENT_FRACTION).round() as u32).max(1);
    let max_h = ((target.1 as f32 * CONTENT_FRACTION).round() as u32).max(1);
    if content.0 == 0 || content.1 == 0 {
        return (max_w, max_h);
    }
    let scale = (max_w as f32 / content.0 as f32).min(max_h as f32 / content.1 as f32);
    (
        ((content.0 as f32 * scale).round() as u32).clamp(1, max_w),
        ((content.1 as f32 * scale).round() as u32).clamp(1, max_h),
    )
}

/// Crops a composed picture to its painted content, scales that to
/// [`CONTENT_FRACTION`] of the picture preserving aspect, and pastes it
/// centred on a transparent picture of the original size. Some painters do
/// not scale with the virtual height the vector fit used, so their bounds
/// mis-measure; normalising the painted pixels makes every gallery picture
/// the same size whatever the painter did. Nothing painted: unchanged.
fn normalize_content(img: image::RgbaImage) -> image::RgbaImage {
    let Some((x, y, w, h)) = content_rect(&img) else { return img; };
    let target = (img.width(), img.height());
    let fitted = fit_size((w, h), target);
    let cropped = image::imageops::crop_imm(&img, x, y, w, h).to_image();
    let resized = image::imageops::resize(&cropped, fitted.0, fitted.1, image::imageops::FilterType::Triangle);
    let mut out = image::RgbaImage::new(target.0, target.1);
    image::imageops::overlay(&mut out, &resized, i64::from((target.0 - fitted.0) / 2), i64::from((target.1 - fitted.1) / 2));
    out
}

/// Measure the widget, fit its vector layout, then paint once. Enlarging a
/// tiny bitmap after painting would enlarge its pixels and glyph edges too.
pub fn thumbnail(widget: &DesktopWidget, size: (u32, u32), fonts: &FontNames, palette: &MandaraPalette, text: &mut TextPainter) -> Option<image::RgbaImage> {
    let mut widget = widget.clone();
    widget.place.anchor = Anchor::Center;
    widget.place.x = 0.0;
    widget.place.y = 0.0;
    widget.place.scale = 1.0;
    widget.place.displays.clear();
    info::prepare(&mut widget);
    let scene = sample_scene(&widget, palette, size.0.max(size.1));
    let [r, g, b, _] = palette.surface_dim.to_rgba8();
    let tone = image::RgbImage::from_pixel(1, 1, image::Rgb([r, g, b]));
    let names: [&str; 0] = [];
    let output = OutputCx { id: 0, names: &names, logical: (size.0 as f32, size.1 as f32), physical: size, scale120: mandara_core::shm_canvas::SCALE_DENOMINATOR, tone: Some(&tone), primary: palette.primary, fonts, depth: false, subject: None, safe: Default::default() };
    let now = Local::now();
    let laid = visible_layout(super::lay_out(&widget, &output, &scene, &now, text)?);
    let bounds = (laid.outer.2, laid.outer.3);
    let fit = scale_for(size, bounds)?;
    let mut canvas = Pixmap::new(size.0, size.1)?;

    // This virtual height changes vector/text scale only; it allocates no
        // full-display bitmap. The actual image remains exactly `size`.
        let fitted = OutputCx { physical: (size.0, (size.1 as f32 * fit).ceil().max(1.0) as u32), ..output };
        let mut laid = visible_layout(super::lay_out(&widget, &fitted, &scene, &now, text)?);
        let (x, y) = ((size.0 as f32 - laid.outer.2) / 2.0, (size.1 as f32 - laid.outer.3) / 2.0);
        laid.origin = (x + (laid.outer.2 - laid.comp.size.0) / 2.0, y + (laid.outer.3 - laid.comp.size.1) / 2.0);
        laid.outer.0 = x;
        laid.outer.1 = y;
        super::compose_laid(&mut canvas.as_mut(), &widget, &output, &scene, &laid, text);
    super::straight(canvas).map(normalize_content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitting_keeps_both_dimensions_in_view_and_rejects_empty_content() {
        assert_eq!(scale_for((528, 396), (264.0, 198.0)), Some(2.0 * CONTENT_FRACTION));
        assert_eq!(scale_for((528, 396), (1056.0, 100.0)), Some(0.5 * CONTENT_FRACTION));
        for bounds in [(0.0, 4.0), (4.0, 0.0), (f32::NAN, 4.0), (4.0, f32::INFINITY)] { assert_eq!(scale_for((528, 396), bounds), None); }
    }

    #[test]
    fn transparent_redraw_reservations_do_not_shrink_the_visible_preview() {
        use super::super::layout::{Composition, InkRole, Mark, MarkKind};
        let rect = |w, h| {
            Mark::new(MarkKind::Rect { x: 0.0, y: 0.0, w, h, radius: 0.0, width: 0.0 }, InkRole::Fg)
        };
        let comp = Composition::of(vec![rect(1000.0, 500.0).dim(0.0), rect(50.0, 30.0)]);
        let laid = super::super::Laid { comp, origin: (0.0, 0.0), k: 1.0, rotation: 0.0, flip: (false, false), outer: (0.0, 0.0, 1000.0, 500.0), margin: 0.0 };
        let visible = visible_layout(laid);
        assert_eq!(visible.comp.size, (50.0, 30.0));
        assert_eq!((visible.outer.2, visible.outer.3), (50.0, 30.0));
    }

    #[test]
    fn only_gallery_scenes_get_sample_media_and_events() {
        use mandara_config::desktop_widgets::{DateWidget, MediaWidget, TasksWidget};
        let palette = mandara_theme::engine::default_palette(true);
        let media = DesktopWidget { kind: WidgetKind::Media(MediaWidget::default()), ..Default::default() };
        let scene = sample_scene(&media, &palette, 540);
        assert!(scene.data.media.as_ref().is_some_and(|m| !m.playing && m.art.as_ref().is_some_and(|art| art.pixmap.width() == 540)));
        assert!(WidgetScene::default().data.media.is_none());
        let date = DesktopWidget { kind: WidgetKind::Date(DateWidget::default()), ..Default::default() };
        assert_eq!(sample_scene(&date, &palette, 540).data.events.len(), 1);
        assert!(WidgetScene::default().data.events.is_empty());
        let tasks = DesktopWidget { id: "tasks-1".into(), kind: WidgetKind::Tasks(TasksWidget::default()), ..Default::default() };
        let scene = sample_scene(&tasks, &palette, 540);
        let sample = scene.data.tasks.get("tasks-1").expect("the gallery card gets its sample");
        assert_eq!((sample.done, sample.total, sample.tasks.len(), sample.notes.len()), (1, 3, 3, 2));
        assert!(WidgetScene::default().data.tasks.is_empty(), "live scenes never get sample tasks");
    }

    #[test]
    fn gallery_controls_have_examples_without_populating_live_scenes() {
        use mandara_config::desktop_widgets::{SlidersWidget, TogglesWidget};
        let palette = mandara_theme::engine::default_palette(false);
        let toggles = DesktopWidget { kind: WidgetKind::Toggles(TogglesWidget::default()), ..Default::default() };
        let scene = sample_scene(&toggles, &palette, 360);
        assert_eq!(scene.data.toggles.len(), 4);
        assert!(scene.data.toggles.iter().any(|(_, on)| *on));
        assert!(scene.data.toggles.iter().any(|(_, on)| !on));
        assert_eq!(scene.data.palette, super::super::super::palette_colors(&palette));
        let sliders = DesktopWidget { kind: WidgetKind::Sliders(SlidersWidget { levels: vec!["volume".into()], ..Default::default() }), ..Default::default() };
        assert_eq!(sample_scene(&sliders, &palette, 360).data.levels, vec![("volume".into(), SAMPLE_LEVEL)]);
        let live = WidgetScene::default();
        assert!(live.data.toggles.is_empty() && live.data.levels.is_empty() && live.data.palette.is_empty());
    }

    #[test]
    fn palette_examples_keep_all_theme_roles_and_the_widgets_own_language() {
        use super::super::layout::{MarkKind, tests::Fixed};
        use mandara_config::desktop_widgets::{PaletteWidget, TextOptions};
        let palette = mandara_theme::engine::default_palette(true);
        let options = PaletteWidget { locale: TextOptions { language: "ar".into(), ..Default::default() }, ..Default::default() };
        let widget = DesktopWidget { kind: WidgetKind::Palette(options.clone()), ..Default::default() };
        let colors = sample_scene(&widget, &palette, 360).data.palette;
        assert_eq!(colors.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), ["Primary", "Secondary", "Tertiary", "Surface", "Text", "Urgent", "Success", "Warning"]);
        assert_eq!(colors[0].1, palette.primary.to_rgba_u32() >> 8);
        let language = super::super::lingo::Lingo::of(&options.locale, false);
        let layout = super::super::identity::palette(&options, &colors, &language, 1.0, &mut Fixed);
        let primary = mandara_i18n::tr_in(mandara_i18n::Lang::Ar, "Primary");
        assert!(layout.marks.iter().any(|mark| matches!(&mark.kind, MarkKind::Text { text, .. } if text == &primary)));
    }

    #[test]
    fn content_rect_bounds_pixels_above_the_fringe() {
        let mut img = image::RgbaImage::new(10, 8);
        img.put_pixel(1, 1, image::Rgba([255, 0, 0, CONTENT_ALPHA]));
        img.put_pixel(3, 2, image::Rgba([255, 0, 0, CONTENT_ALPHA + 1]));
        img.put_pixel(6, 5, image::Rgba([255, 0, 0, 255]));
        assert_eq!(content_rect(&img), Some((3, 2, 4, 4)));
        assert_eq!(content_rect(&image::RgbaImage::new(4, 4)), None);
    }

    #[test]
    fn fitted_content_keeps_aspect_within_the_fraction() {
        // Tiny content upscales until one dimension reaches the fraction.
        assert_eq!(fit_size((10, 10), (200, 100)), (88, 88));
        // Full-bleed content scales down to the fraction.
        assert_eq!(fit_size((200, 100), (200, 100)), (176, 88));
        assert_eq!(fit_size((50, 10), (100, 50)), (88, 18));
    }

    #[test]
    fn normalizing_centres_painted_content_at_the_fraction() {
        let mut img = image::RgbaImage::new(100, 100);
        for y in 40..60u32 {
            for x in 40..60u32 {
                img.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
        let out = normalize_content(img);
        assert_eq!((out.width(), out.height()), (100, 100));
        assert_eq!(content_rect(&out), Some((6, 6, 88, 88)));
        assert_eq!(out.get_pixel(0, 0)[3], 0);
        assert_eq!(out.get_pixel(50, 50)[3], 255);
        // Nothing painted stays unchanged (and is found as nothing).
        let empty = normalize_content(image::RgbaImage::new(20, 10));
        assert_eq!((empty.width(), empty.height()), (20, 10));
        assert_eq!(content_rect(&empty), None);
    }
}
