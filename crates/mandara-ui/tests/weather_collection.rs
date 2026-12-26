//! Every weather widget face registers and paints in a headless preview.

use mandara_config::desktop_widgets::{WeatherLayout, WidgetKind, plugin_ids};
use mandara_plugins::PluginRegistry;

#[test]
fn all_forty_four_weather_widgets_register_and_render_headless() {
    let mut registry = PluginRegistry::default();
    mandara_ui::desktop_plugins::register(&mut registry);
    let weather: Vec<_> = registry
        .desktop_widgets()
        .iter()
        .filter(|t| t.plugin == plugin_ids::WEATHER)
        .cloned()
        .collect();
    assert_eq!(weather.len(), 44, "the weather collection has forty-four styles");
    let mut layouts = std::collections::BTreeSet::new();
    for kind in &weather {
        let widgets = (kind.make)();
        assert_eq!(widgets.len(), 1, "{}", kind.key());
        let WidgetKind::Weather(w) = &widgets[0].kind else {
            panic!("{} is not a weather widget", kind.key());
        };
        assert!(layouts.insert(format!("{:?}", w.layout)), "{} duplicates another style", kind.key());
        assert_eq!(w.layout.id(), kind.id, "{} matches its stable layout id", kind.key());
        assert_eq!(WeatherLayout::from_id(w.layout.id()), Some(w.layout), "{} round-trips", kind.key());
    }
    assert_eq!(layouts.len(), WeatherLayout::ALL.len());

    let fonts = mandara_ui::backdrop::paint::FontNames::new("Google Sans Flex", "Google Sans Flex", "Cairo", "JetBrains Mono");
    let mut text = mandara_ui::lock::paint::TextPainter::new();
    let out_dir = std::env::var_os("MANDARA_WEATHER_PREVIEWS").map(std::path::PathBuf::from);
    if let Some(dir) = &out_dir {
        std::fs::create_dir_all(dir).unwrap();
    }
    for dark in [false, true] {
        let palette = mandara_theme::engine::default_palette(dark);
        for kind in &weather {
            let widget = (kind.make)().into_iter().next().unwrap();
            let image = mandara_ui::backdrop::widgets::gallery::thumbnail(&widget, (360, 270), &fonts, &palette, &mut text)
                .unwrap_or_else(|| panic!("{} painted nothing", kind.key()));
            assert_eq!(image.dimensions(), (360, 270));
            let painted = image.pixels().filter(|p| p[3] > 0).count();
            let min = 360 * 270 / 10;
            assert!(painted > min, "{} ({}) paints only {painted} pixels", kind.key(), kind.name);
            if let Some(dir) = &out_dir {
                let mode = if dark { "dark" } else { "light" };
                image.save(dir.join(format!("{}-{mode}.png", kind.id))).unwrap();
            }
            text.release_glyphs();
        }
    }
}
