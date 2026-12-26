//! Gallery factories and painters agree on the kept widget styles.

use mandara_config::desktop_widgets::plugin_ids;
use mandara_plugins::PluginRegistry;

/// Each kept style has a distinct configuration and survives the public-screen filter.
#[test]
fn kept_styles_are_distinct_and_eligible_for_public_screens() {
    let mut registry = PluginRegistry::default();
    mandara_ui::desktop_plugins::register(&mut registry);
    let mut widgets = Vec::new();
    for (plugin, id) in [
        (plugin_ids::CLOCKS, "cookie"),
        (plugin_ids::CALENDAR, "month"),
        (plugin_ids::CALENDAR, "week"),
        (plugin_ids::WEATHER, "hero"),
    ] {
        let made = registry.make_desktop_widgets(&format!("{plugin}/{id}")).unwrap_or_else(|| panic!("{plugin}/{id}"));
        assert_eq!(made.len(), 1, "{plugin}/{id}");
        widgets.push(made.into_iter().next().unwrap());
    }
    let distinct: std::collections::BTreeSet<_> = widgets.iter().map(|widget| serde_json::to_string(&widget.kind).unwrap()).collect();
    assert_eq!(distinct.len(), widgets.len());
    for widget in widgets {
        assert!(mandara_config::preauth::copy(&widget).is_some());
    }
}

/// Gallery previews must fill useful bounds and retain antialiased edges at each tested density.
#[test]
fn calendar_and_media_tiles_are_fitted_and_antialiased() {
    let mut registry = PluginRegistry::default();
    mandara_ui::desktop_plugins::register(&mut registry);
    let plugins = [plugin_ids::CALENDAR, plugin_ids::NOW_PLAYING];
    let mut cases = Vec::new();
    for family in registry.desktop_widgets().iter().filter(|kind| plugins.contains(&kind.plugin.as_str())) {
        let widgets = (family.make)();
        if let [widget] = widgets.as_slice() && widget.kind.on_wallpaper_plane() {
            cases.push((family.key().replace('/', "-"), widget.clone()));
        }
    }
    assert_eq!(cases.len(), 3, "two calendar layouts and one media layout, cards excluded");
    let fonts = mandara_ui::backdrop::paint::FontNames::new("Inter", "Inter", "Cairo", "JetBrains Mono");
    let mut text = mandara_ui::lock::paint::TextPainter::new();
    for dark in [false, true] {
        let palette = mandara_theme::engine::default_palette(dark);
        for size in [(360, 270), (540, 405)] {
            for (name, widget) in &cases {
                let image = mandara_ui::backdrop::widgets::gallery::thumbnail(widget, size, &fonts, &palette, &mut text).unwrap();
                assert_eq!(image.dimensions(), size);
                let (mut left, mut top, mut right, mut bottom) = (size.0, size.1, 0, 0);
                let mut partial = false;
                for (x, y, pixel) in image.enumerate_pixels() {
                    if pixel[3] > 0 { left = left.min(x); top = top.min(y); right = right.max(x + 1); bottom = bottom.max(y + 1); }
                    partial |= pixel[3] > 0 && pixel[3] < 255;
                }
                assert!(right > left && bottom > top, "{name} is blank");
                let occupied = ((right - left) as f32 / size.0 as f32).max((bottom - top) as f32 / size.1 as f32);
                assert!(occupied >= 0.45, "{name} is too small: {occupied}");
                assert!(partial, "{name} has no antialiased edges");
                if let Some(dir) = std::env::var_os("MANDARA_GALLERY_ARTIFACTS") {
                    let dir = std::path::PathBuf::from(dir);
                    std::fs::create_dir_all(&dir).unwrap();
                    image.save(dir.join(format!("{name}-{}-{}.png", if dark { "dark" } else { "light" }, size.0))).unwrap();
                }
                text.release_glyphs();
            }
        }
    }
}
