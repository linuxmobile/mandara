//! The desktop widgets as first-party plugins.
//!
//! Every kind of desktop widget comes from a plugin registered here, like
//! any other built-in: clocks, the player card, calendars, weather, world
//! clocks and the countdown
//! ([`mandara_config::desktop_widgets::plugin_ids`]).
//! Each plugin offers its widget kinds through the registry
//! ([`PluginRegistry::desktop_widget`]); Studio's gallery and the desktop's
//! Add widget menu list the kinds of the plugins that are on. Switching a
//! plugin off hides its widgets (they stay in the list, ready to come back)
//! and takes its kinds out of the menus. Third-party WebAssembly plugins
//! offer theirs the same way ([`crate::plugins::external`]).
//!
//! Registration only stores these small tables: a plugin draws nothing and
//! costs nothing until one of its widgets is placed.

use gpui::App;
use mandara_config::ShellConfig;
use mandara_config::desktop_widgets::{
    AnalogOptions, ClockFace, ClockWidget, CountdownMeasure, CountdownWidget, DateLayout, DateStyle, DesktopWidget, DialMarks, Effect, HandStyle, Plate, PlateShape, SecondsStyle, Look, MediaLayout, MediaWidget,
    StatsMeasure, StatsWidget, ScreenTimeWidget, GithubWidget, TasksWidget, DateWidget, WeatherLayout, WeatherWidget, ProductivityLayout, ProductivityWidget, WidgetKind, WorldClockWidget, plugin_ids as ids,
};
use mandara_i18n::tk;
use mandara_plugins::{DesktopWidgetStyle, DesktopWidgetType, PluginInstance, PluginManifest, PluginRegistry};

/// Whether the plugin `id` is on (always, outside a shell or Studio with a
/// registry, e.g. in tests).
pub fn enabled(id: &str, cfg: &ShellConfig, cx: &App) -> bool {
    cx.try_global::<PluginRegistry>().is_none_or(|r| r.get(id).is_none() || r.is_enabled(id, &cfg.plugins))
}

/// Whether `w` is drawn: its plugin is on.
pub fn shows(w: &DesktopWidget, cfg: &ShellConfig, cx: &App) -> bool {
    enabled(w.kind.plugin(), cfg, cx)
}

/// One widget of `kind`, at the default place.
fn one(kind: WidgetKind) -> Vec<DesktopWidget> {
    vec![DesktopWidget { kind, ..DesktopWidget::default() }]
}

/// The name and icon of a widget in the list (the kind that made it).
pub fn label(w: &DesktopWidget) -> (&'static str, &'static str) {
    match &w.kind {
        WidgetKind::Clock(c) if c.face.legacy_style().is_some() => (tk("Classic clock"), "clock"),
        WidgetKind::Clock(c) if c.face == ClockFace::Analog => (tk("Analog clock"), "clock"),
        WidgetKind::Clock(_) => (tk("Stacked digits"), "clock"),
        WidgetKind::Weather(_) => (tk("Weather"), "cloud-sun"),
        WidgetKind::WorldClock(_) => (tk("World clock"), "globe"),
        WidgetKind::Countdown(_) => (tk("Countdown"), "timer"),
        WidgetKind::Date(d) => match d.layout {
            DateLayout::Month => (tk("Month"), "calendar"),
            DateLayout::Week => (tk("Week strip"), "calendar"),
        },
        WidgetKind::Media(_) => (tk("Player card"), "music"),
        // A stats widget of one measure is that measure's own card.
        WidgetKind::Stats(s) => match s.measures().as_slice() {
            [StatsMeasure::Cpu] => (tk("CPU load"), "cpu"),
            [StatsMeasure::Memory] => (tk("RAM load"), "memory"),
            [StatsMeasure::Gpu] => (tk("GPU load"), "gauge"),
            [StatsMeasure::Shared] => (tk("Shared GPU memory"), "layers"),
            [StatsMeasure::Temperature] => (tk("Temperature"), "thermometer"),
            [StatsMeasure::Battery] => (tk("Battery"), "battery"),
            _ => (tk("System stats"), "gauge"),
        },
        WidgetKind::ScreenTime(_) => (tk("Screen time"), "timer"),
        WidgetKind::Github(_) => (tk("GitHub contributions"), "grid"),
        WidgetKind::Tasks(_) => (tk("To-Do & Notes"), "list-check"),
        WidgetKind::Productivity(p) => match p.layout {
            ProductivityLayout::Clipboard => (tk("Clipboard Widget"), "clipboard"),
            ProductivityLayout::FocusSession => (tk("Focus Session"), "timer"),
            ProductivityLayout::ColorCode => (tk("Color Code"), "palette"),
            ProductivityLayout::Paste => (tk("Paste"), "copy"),
            ProductivityLayout::Pomodoro => (tk("Pomodoro"), "flame"),
        },
        WidgetKind::Card(_) => (tk("Plugin widget"), "package"),
    }
}

/// The name of a clock face.
pub fn face_label(f: ClockFace) -> &'static str {
    match f {
        ClockFace::Classic => tk("Classic"),
        ClockFace::Headline => tk("Stacked digits"),
        ClockFace::Analog => tk("Analog"),
    }
}

fn plugin(r: &mut PluginRegistry, id: &str, name: &'static str, description: &'static str) {
    r.register(PluginManifest::builtin(id, name, description, None), |_, _, _| PluginInstance::empty());
}

/// Registers the desktop widget plugins and the kinds they offer.
pub fn register(r: &mut PluginRegistry) {
    plugin(r, ids::CLOCKS, tk("Desktop clocks"), tk("Hero clocks on the desktop: an analog dial and stacked digits"));
    // One entry per family; a placed widget switches between the family's
    // styles in Studio. Each family's id is its first style's (and each
    // style's id the kind it used to be), so the old ids still add the same
    // widgets ([`PluginRegistry::make_desktop_widgets`]).
    let face = |face: ClockFace, name: &'static str| DesktopWidgetStyle::new(face.id(), name, move || one(WidgetKind::Clock(clock_preset(face))));
    let look = |id: &str, name: &'static str, make: fn() -> ClockWidget| DesktopWidgetStyle::new(id, name, move || one(WidgetKind::Clock(make())));
    let family = |name: &'static str, styles: Vec<DesktopWidgetStyle>| {
        let id = styles.first().map(|s| s.id.clone()).unwrap_or_default();
        DesktopWidgetType::family(ids::CLOCKS, &id, name, tk("A clock on the desktop"), "clock", styles)
    };
    // The classic clock (Classic face) is not a gallery family; it stays
    // the wallpaper's own clock.
    r.desktop_widget(
        family(tk("Analog"), vec![face(ClockFace::Analog, tk("Dial card")), look("cookie", tk("Cookie"), cookie_clock)]).in_menu(),
    );
    r.desktop_widget(
        family(
            tk("Digital"),
            vec![face(ClockFace::Headline, tk("Stacked digits"))],
        )
        .in_menu(),
    );

    plugin(r, ids::NOW_PLAYING, tk("Now playing"), tk("The track on the desktop while a player is loaded"));
    r.desktop_widget(DesktopWidgetType::new(ids::NOW_PLAYING, "vinyl", tk("Player card"), tk("The cover beside the track and its buttons"), "music", || {
        one(WidgetKind::Media(MediaWidget { layout: MediaLayout::Vinyl, ..MediaWidget::default() }))
    })
    .in_menu());

    plugin(r, ids::INFO, tk("Desktop info"), tk("System stats, screen time and your GitHub year"));
    let info: [(&str, &'static str, &'static str, &'static str, fn() -> WidgetKind, bool); 3] = [
        ("stats", tk("System stats"), tk("Processor, memory and battery as three tiles"), "gauge", || WidgetKind::Stats(StatsWidget::default()), false),
        ("screen-time", tk("Screen time"), tk("Today's total, the last days and your top apps (needs the Screen time plugin)"), "timer", || WidgetKind::ScreenTime(ScreenTimeWidget::default()), false),
        ("github", tk("GitHub contributions"), tk("Your contribution calendar (fetched from github.com once you switch it on)"), "grid", || WidgetKind::Github(GithubWidget::default()), false),
    ];
    for (id, name, description, icon, make, menu) in info {
        let kind = DesktopWidgetType::new(ids::INFO, id, name, description, icon, move || one(make()));
        r.desktop_widget(if menu { kind.in_menu() } else { kind });
    }
    // Each measure on its own card, placed separately — the CPU load
    // here, the temperature there — rather than only as the stats row
    // above. The row stays in the gallery for those who want it, and a
    // card can still pick more measures in Studio.
    for (id, name, description, icon, measure) in [
        ("stats-cpu", tk("CPU load"), tk("Processor use as a percent, with its recent history"), "cpu", StatsMeasure::Cpu),
        ("stats-memory", tk("RAM load"), tk("Memory use as a percent, with its recent history"), "memory", StatsMeasure::Memory),
        ("stats-gpu", tk("GPU load"), tk("Graphics use as a percent, with its recent history"), "gauge", StatsMeasure::Gpu),
        ("stats-shared", tk("Shared GPU memory"), tk("Shared graphics memory borrowed from RAM, as a percent, with its recent history"), "layers", StatsMeasure::Shared),
        ("stats-temperature", tk("Temperature"), tk("Processor temperature, with its recent history"), "thermometer", StatsMeasure::Temperature),
        ("stats-battery", tk("Battery"), tk("Battery charge as a percent, with its recent history"), "battery", StatsMeasure::Battery),
    ] {
        let kind = DesktopWidgetType::new(ids::INFO, id, name, description, icon, move || one(WidgetKind::Stats(StatsWidget { tiles: vec![measure], ..StatsWidget::default() })));
        r.desktop_widget(kind.in_menu());
    }

    plugin(r, ids::CALENDAR, tk("Desktop calendar"), tk("This month and this week on the desktop, with your events"));
    for (id, layout, name, plate) in [
        ("month", DateLayout::Month, tk("Month"), true),
        ("week", DateLayout::Week, tk("Week strip"), false),
    ] {
        r.desktop_widget(DesktopWidgetType::new(ids::CALENDAR, id, name, tk("Painted on the desktop, with your events"), "calendar", move || {
            let look = if plate { Look { plate: Plate::Solid, plate_radius: DATE_RADIUS_PX, ..Look::default() } } else { Look::default() };
            let marker = if layout == DateLayout::Week { PlateShape::Squircle } else { DateWidget::default().marker };
            one(WidgetKind::Date(DateWidget { layout, look, marker, ..DateWidget::default() }))
        }));
    }

    plugin(r, ids::WEATHER, tk("Desktop weather"), tk("The weather on the desktop: the temperature, the sky, the place and the days ahead"));
    let weather_styles: [(WeatherLayout, &'static str); 44] = [
        (WeatherLayout::Hero, tk("Weather")),
        (WeatherLayout::WeatherClockBar, tk("Weather Clock Bar")),
        (WeatherLayout::VerticalForecastTower, tk("Vertical Forecast Tower")),
        (WeatherLayout::WeatherForecast4Days, tk("Weather Forecast 4 Days")),
        (WeatherLayout::WeatherAndCalendar, tk("Weather and Calendar")),
        (WeatherLayout::MaterialWeatherCard, tk("Material Weather Card")),
        (WeatherLayout::MaterialWeatherCompact, tk("Material Weather Compact")),
        (WeatherLayout::WeatherForecastWeekly, tk("Weather Forecast Weekly")),
        (WeatherLayout::MaterialWeatherRounded, tk("Material Weather Rounded")),
        (WeatherLayout::MaterialAirQuality, tk("Material Air Quality")),
        (WeatherLayout::WeatherForecastHourly, tk("Weather Forecast Hourly")),
        (WeatherLayout::MaterialUvIndex, tk("Material UV Index")),
        (WeatherLayout::MaterialSunrise, tk("Material Sunrise")),
        (WeatherLayout::MaterialWeatherBar, tk("Material Weather Bar")),
        (WeatherLayout::MaterialSunset, tk("Material Sunset")),
        (WeatherLayout::MaterialSunriseSunset, tk("Material Sunrise-Sunset")),
        (WeatherLayout::MaterialWeatherForecast4Days, tk("Material Weather Forecast 4 Days")),
        (WeatherLayout::CloverAirQuality, tk("8-Leaf Clover Air Quality")),
        (WeatherLayout::CloverUvIndex, tk("8-Leaf Clover UV Index")),
        (WeatherLayout::TriCellRibbon, tk("Tri-Cell Ribbon")),
        (WeatherLayout::QuatrefoilNight, tk("Quatrefoil Night")),
        (WeatherLayout::ConditionsBento, tk("Conditions Bento")),
        (WeatherLayout::FourHourStrip, tk("Four-Hour Strip")),
        (WeatherLayout::TriHourSquare, tk("Tri-Hour Square")),
        (WeatherLayout::Moonphase, tk("Moonphase")),
        (WeatherLayout::WeatherCard3, tk("Weather Card 3")),
        (WeatherLayout::WindSpeedDirection, tk("Wind Speed-Direction")),
        (WeatherLayout::MaterialWeatherPill, tk("Material Weather Pill")),
        (WeatherLayout::WeatherBento, tk("Weather Bento")),
        (WeatherLayout::HourlyCurve, tk("Hourly Curve")),
        (WeatherLayout::DailyRangeStrip, tk("Daily Range Strip")),
        (WeatherLayout::WeatherForecast7Days, tk("Weather Forecast 7 Days")),
        (WeatherLayout::WeatherSummary, tk("Weather Summary")),
        (WeatherLayout::FeelsLikeTile, tk("Feels Like Tile")),
        (WeatherLayout::WindCompass, tk("Wind Compass")),
        (WeatherLayout::RainForecast, tk("Rain Forecast")),
        (WeatherLayout::PressureCard, tk("Pressure Card")),
        (WeatherLayout::MoonriseCard, tk("Moonrise Card")),
        (WeatherLayout::SunriseArc, tk("Sunrise Arc")),
        (WeatherLayout::SunsetArc, tk("Sunset Arc")),
        (WeatherLayout::WeatherMosaic, tk("Weather Mosaic")),
        (WeatherLayout::ForecastTimeline, tk("Forecast Timeline")),
        (WeatherLayout::AirQualityBars, tk("Air Quality Bars")),
        (WeatherLayout::UvDial, tk("UV Dial")),
    ];
    for (layout, name) in weather_styles {
        let kind = DesktopWidgetType::new(ids::WEATHER, layout.id(), name, tk("Needs the Weather plugin's location"), "cloud-sun", move || one(WidgetKind::Weather(weather_preset(layout))));
        // The menu carries the hero; the full collection lives in Studio's gallery.
        let kind = if layout == WeatherLayout::Hero { kind.in_menu() } else { kind };
        r.desktop_widget(kind);
    }

    plugin(r, ids::WORLD_CLOCK, tk("Desktop world clock"), tk("The time in other cities on the desktop, with how far ahead or behind they are"));
    // One family, two looks: the card list and the same cities side by
    // side. Each style keeps the id it used to be a kind of its own, so
    // `desktop-world-clock/row` still adds a row.
    let world_style = |id: &str, name: &'static str, horizontal: bool| DesktopWidgetStyle::new(id, name, move || one(WidgetKind::WorldClock(WorldClockWidget { horizontal, ..WorldClockWidget::default() })));
    r.desktop_widget(
        DesktopWidgetType::family(
            ids::WORLD_CLOCK,
            "column",
            tk("World clock"),
            tk("Your World clock cities, or a list of its own"),
            "globe",
            vec![world_style("column", tk("World clock"), false), world_style("row", tk("World clock row"), true)],
        )
        .in_menu(),
    );

    plugin(r, ids::COUNTDOWN, tk("Countdown"), tk("Minutes left today, days to the weekend, the month and the year — pick one tile, two, or all four"));
    r.desktop_widget(DesktopWidgetType::new(ids::COUNTDOWN, "days", tk("Countdown"), tk("Days until (or since) a date"), "timer", || one(WidgetKind::Countdown(countdown_tiles()))).in_menu());

    plugin(r, ids::PRODUCTIVITY, tk("Desktop productivity"), tk("Clipboard, focus timer, colour code and paste cards for the desktop"));
    let productivity: [(ProductivityLayout, &'static str, &'static str, &'static str); 5] = [
        (ProductivityLayout::Clipboard, tk("Clipboard Widget"), tk("Your recent clipboard items, with copy buttons"), "clipboard"),
        (ProductivityLayout::FocusSession, tk("Focus Session"), tk("Your focus timer with a wavy progress line and round count"), "timer"),
        (ProductivityLayout::ColorCode, tk("Color Code"), tk("The last color you picked, with copy and eyedropper buttons"), "palette"),
        (ProductivityLayout::Paste, tk("Paste"), tk("Your latest clipboard text and link, ready to paste"), "copy"),
        (ProductivityLayout::Pomodoro, tk("Pomodoro"), tk("The focus timer as a vertical progress capsule"), "flame"),
    ];
    for (layout, name, description, icon) in productivity {
        r.desktop_widget(DesktopWidgetType::new(ids::PRODUCTIVITY, layout.id(), name, description, icon, move || one(WidgetKind::Productivity(productivity_preset(layout)))).in_menu());
    }

    // The to-do plugin's card (opt-in, like the plugin itself): its kind
    // is registered under the plugin that owns its data, so the gallery
    // tile and the widget appear only while that plugin is on. A cheap
    // table entry only — no task or note is read until a card is placed.
    r.desktop_widget(DesktopWidgetType::new(crate::plugins::todo::ID, "tasks", tk("To-Do & Notes"), tk("Your to-do list and recent notes: tick, delete and open one where it sits"), "list-check", || one(WidgetKind::Tasks(TasksWidget::default()))).in_menu());
}

/// A new clock with `face`, styled as the face is meant to be seen.
pub fn clock_preset(face: ClockFace) -> ClockWidget {
    let mut c = ClockWidget::with_face(face);
    // The classic and stacked digits sit bare on the wallpaper; the analog
    // dial is its own tonal container.
    match face {
        ClockFace::Analog => {
            c.look.plate = Plate::None;
            c.analog = AnalogOptions {
                dial: PlateShape::Cookie,
                dial_fill: true,
                marks: DialMarks::Dots,
                hour_hand: HandStyle::Classic,
                hand_width: ANALOG_HAND_PX,
                date_style: DateStyle::Pill,
                two_tone_hands: true,
                ..AnalogOptions::default()
            };
        }
        ClockFace::Classic => {
            c.look.plate = Plate::None;
            c.look.effect = Effect::Shadow;
        }
        ClockFace::Headline => {
            c.look.plate = Plate::None;
            c.look.effect = Effect::Shadow;
        }
    }
    c
}

/// A new weather widget of `layout`, styled as the layout is meant to be
/// seen.
/// A new Productivity card of `layout`, painting its own tonal face.
pub fn productivity_preset(layout: ProductivityLayout) -> ProductivityWidget {
    ProductivityWidget { layout, look: Look { plate: Plate::None, ..Look::default() }, ..ProductivityWidget::default() }
}

pub fn weather_preset(layout: WeatherLayout) -> WeatherWidget {
    let mut w = WeatherWidget { layout, ..WeatherWidget::default() };
    // Every weather face paints its own tonal surface, so the generic
    // plate sits behind none of them.
    w.look.plate = Plate::None;
    w.days = match layout {
        WeatherLayout::Hero => 0,
        WeatherLayout::WeatherForecast7Days => 7,
        WeatherLayout::DailyRangeStrip | WeatherLayout::ForecastTimeline => 5,
        _ => 4,
    };
    w
}

/// The analog clock's hand width, reference px.
const ANALOG_HAND_PX: f32 = 9.0;

/// A painted month's plate corners, reference px.
const DATE_RADIUS_PX: f32 = 28.0;
/// The cookie analog clock: its lobes and their depth.
const COOKIE_LOBES: u32 = 14;
const COOKIE_DEPTH: f32 = 0.07;

/// The countdown's minutes badge: its lobes and their depth (a clear
/// scallop, deeper than the plate default).
const COUNTDOWN_LOBES: u32 = 12;
const COUNTDOWN_DEPTH: f32 = 0.16;

/// A new countdown: all four period tiles in a 2×2 grid. The user picks
/// which of them show in Studio — one tile, two, or all four, the same
/// widget. A countdown saved before tiles existed has none picked and
/// keeps showing its single date tile.
fn countdown_tiles() -> CountdownWidget {
    CountdownWidget {
        tiles: vec![CountdownMeasure::Minutes, CountdownMeasure::Week, CountdownMeasure::Month, CountdownMeasure::Year],
        look: Look { plate_lobes: COUNTDOWN_LOBES, plate_depth: COUNTDOWN_DEPTH, ..Look::default() },
        ..CountdownWidget::default()
    }
}

/// The cookie analog clock: a scalloped dial, hour ticks and numbers,
/// outlined hands and the day in a bubble.
fn cookie_clock() -> ClockWidget {
    let mut c = clock_preset(ClockFace::Analog);
    c.analog = AnalogOptions { dial: PlateShape::Cookie, dial_fill: true, marks: DialMarks::Ticks, hour_hand: HandStyle::Hollow, seconds_style: SecondsStyle::Dot, date_style: DateStyle::Bubble, ..AnalogOptions::default() };
    c.look.plate_lobes = COOKIE_LOBES;
    c.look.plate_depth = COOKIE_DEPTH;
    c
}

/// What every style a widget could have come from shares with it: its
/// kind, a clock's face.
fn shape(kind: &WidgetKind) -> String {
    match kind {
        WidgetKind::Clock(c) => format!("clock/{}", c.face.id()),
        k => serde_json::to_value(k).ok().and_then(|v| v.get("kind").and_then(|x| x.as_str()).map(String::from)).unwrap_or_default(),
    }
}

/// How many of `preset`'s settings `kind` has the same.
fn agreement(preset: &serde_json::Value, kind: &serde_json::Value) -> usize {
    match (preset, kind) {
        (serde_json::Value::Object(a), serde_json::Value::Object(b)) => a.iter().map(|(k, v)| b.get(k).map_or(0, |w| agreement(v, w))).sum(),
        (a, b) => usize::from(a == b),
    }
}

/// A placed widget's family and the style it has.
pub struct StyleOf {
    /// The family (a kind with styles).
    pub family: DesktopWidgetType,
    /// Each style's kind, as it adds it.
    pub presets: Vec<WidgetKind>,
    /// The style it matches, or the closest one when it was changed since.
    pub current: usize,
    /// Whether it is that style unchanged.
    pub exact: bool,
}

/// The family `w` belongs to (one of `r`'s kinds with styles) and the
/// style it has: the one it equals, else the closest of those with its
/// face. Nothing for widgets of a kind without styles.
pub fn style_of(w: &DesktopWidget, r: &PluginRegistry) -> Option<StyleOf> {
    let shape_w = shape(&w.kind);
    let json_w = serde_json::to_value(&w.kind).ok()?;
    r.desktop_widgets().iter().filter(|t| t.plugin == w.kind.plugin() && t.styles.len() > 1).find_map(|t| {
        let presets: Vec<WidgetKind> = t.styles.iter().map(|s| (s.make)().into_iter().next().map(|w| w.kind)).collect::<Option<_>>()?;
        let (current, _) = presets
            .iter()
            .enumerate()
            .filter(|(_, k)| shape(k) == shape_w)
            .map(|(i, k)| (i, serde_json::to_value(k).map_or(0, |v| agreement(&v, &json_w))))
            // The first of equally close styles.
            .rev()
            .max_by_key(|(_, score)| *score)?;
        let exact = presets[current] == w.kind;
        Some(StyleOf { family: t.clone(), presets, current, exact })
    })
}

/// Merges, setting by setting: the user's value where the styles `from`
/// and `to` agree and the user changed it, `to`'s otherwise.
fn merge(user: &serde_json::Value, from: &serde_json::Value, to: &serde_json::Value) -> serde_json::Value {
    match to {
        serde_json::Value::Object(t) => serde_json::Value::Object(
            t.iter()
                .map(|(k, tv)| {
                    let v = match (user.get(k), from.get(k)) {
                        (Some(u), Some(f)) => merge(u, f, tv),
                        _ => tv.clone(),
                    };
                    (k.clone(), v)
                })
                .collect(),
        ),
        _ if user != from && to == from => user.clone(),
        _ => to.clone(),
    }
}

/// `kind` (of style `from`) switched to style `to`: what `to` sets (its
/// dial, frame, font…) with what the user changed that `to` leaves
/// as `from` had it (colours, digits, rows…). The placement isn't part of
/// a kind: a restyled widget stays where it is.
pub fn restyle(kind: &WidgetKind, from: &WidgetKind, to: &WidgetKind) -> WidgetKind {
    let json = |k: &WidgetKind| serde_json::to_value(k).ok();
    let (Some(user), Some(f), Some(t)) = (json(kind), json(from), json(to)) else { return to.clone() };
    serde_json::from_value(merge(&user, &f, &t)).unwrap_or_else(|_| to.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_config::desktop_widgets::{FontRole, Tone};

    #[test]
    fn every_widget_kind_comes_from_a_registered_plugin() {
        let mut r = PluginRegistry::default();
        register(&mut r);
        for id in ids::ALL {
            assert!(r.get(id).is_some(), "{id} is registered");
            assert!(r.desktop_widgets().iter().any(|w| w.plugin == id), "{id} offers a widget");
        }
        for t in r.desktop_widgets() {
            for w in (t.make)() {
                assert_eq!(w.kind.plugin(), t.plugin, "{}", t.key());
            }
        }
        let keys: Vec<String> = r.desktop_widgets().iter().map(DesktopWidgetType::key).collect();
        let mut unique = keys.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(keys.len(), unique.len(), "unique keys");
        assert!(r.desktop_widgets().iter().filter(|w| w.menu).count() >= ids::ALL.len());
        // Removed kinds are gone from the gallery.
        for gone in ["desktop-clocks/minimal", "desktop-clocks/ring", "desktop-clocks/numerals", "desktop-about/dummy", "desktop-identity/profile", "desktop-weather/disc", "desktop-info/glance", "desktop-calendar/agenda", "desktop-now-playing/lyrics"] {
            assert!(r.make_desktop_widgets(gone).is_none(), "{gone} is gone");
        }
    }

    #[test]
    fn clock_styles_and_old_ids_still_add_them() {
        let mut r = PluginRegistry::default();
        register(&mut r);
        let count = |plugin: &str| r.desktop_widgets().iter().filter(|t| t.plugin == plugin).count();
        assert_eq!(count(ids::CLOCKS), 2);
        let clock = |key: &str| match r.make_desktop_widgets(&format!("{}/{key}", ids::CLOCKS)).as_deref() {
            Some([w]) => w.kind.clone(),
            other => panic!("{key}: {other:?}"),
        };
        for f in ClockFace::ALL.into_iter().filter(|f| f.legacy_style().is_none()) {
            assert_eq!(clock(f.id()), WidgetKind::Clock(clock_preset(f)), "{}", f.id());
        }
        assert_eq!(clock("cookie"), WidgetKind::Clock(cookie_clock()));
        assert!(r.make_desktop_widgets("desktop-clocks/nope").is_none());
        let mut style_ids: Vec<String> = r.desktop_widgets().iter().flat_map(|t| t.styles.iter().map(move |s| format!("{}/{}", t.plugin, s.id))).collect();
        let n = style_ids.len();
        style_ids.sort();
        style_ids.dedup();
        assert_eq!(n, style_ids.len());
    }

    #[test]
    fn world_clock_column_and_row_are_one_family() {
        let mut r = PluginRegistry::default();
        register(&mut r);
        let column = r.make_desktop_widgets("desktop-world-clock/column").expect("the column");
        let row = r.make_desktop_widgets("desktop-world-clock/row").expect("the row, by its old kind id");
        assert!(matches!(&column[0].kind, WidgetKind::WorldClock(w) if !w.horizontal));
        assert!(matches!(&row[0].kind, WidgetKind::WorldClock(w) if w.horizontal));
        let mut placed = row[0].clone();
        placed.id = "wc-1".into();
        if let WidgetKind::WorldClock(w) = &mut placed.kind {
            w.cities = vec!["Tokyo".into()];
            w.max_cities = 2;
        }
        let s = style_of(&placed, &r).expect("the world clock family");
        assert_eq!((s.family.id.as_str(), s.family.styles[s.current].id.as_str()), ("column", "row"));
        let WidgetKind::WorldClock(switched) = restyle(&placed.kind, &s.presets[s.current], &s.presets[0]) else { panic!("a world clock") };
        assert_eq!((switched.horizontal, switched.max_cities), (false, 2));
        assert_eq!(switched.cities.iter().map(String::as_str).collect::<Vec<_>>(), ["Tokyo"], "the user's cities survive the switch");
    }

    #[test]
    fn a_style_switch_keeps_the_place_and_what_the_user_changed() {
        let mut r = PluginRegistry::default();
        register(&mut r);
        let placed = |kind: WidgetKind| DesktopWidget { id: "w".into(), kind, place: mandara_config::desktop_widgets::Placement { x: 0.3, scale: 1.4, displays: vec!["DP-1".into()], ..mandara_config::desktop_widgets::Placement::default() }, ..DesktopWidget::default() };
        let s = style_of(&placed(WidgetKind::Clock(cookie_clock())), &r).expect("a family");
        assert_eq!((s.family.id.as_str(), s.family.styles[s.current].id.as_str(), s.exact), ("analog", "cookie", true));
        let mut c = cookie_clock();
        c.look.tone = Tone::Accent;
        c.look.font = FontRole::Display;
        let mut w = placed(WidgetKind::Clock(c));
        let s = style_of(&w, &r).expect("a family");
        assert_eq!((s.family.styles[s.current].id.as_str(), s.exact), ("cookie", false));
        let dial = s.family.styles.iter().position(|x| x.id == "analog").expect("analog");
        let place = w.place.clone();
        w.kind = restyle(&w.kind, &s.presets[s.current], &s.presets[dial]);
        assert_eq!(w.place, place);
        let WidgetKind::Clock(c) = &w.kind else { panic!("a clock") };
        assert_eq!((c.face, c.analog.dial, c.look.tone, c.look.font), (ClockFace::Analog, PlateShape::Cookie, Tone::Accent, FontRole::Display));
        assert!(style_of(&placed(WidgetKind::Clock(clock_preset(ClockFace::Classic))), &r).is_none());
    }

    #[test]
    fn switching_a_plugin_off_takes_its_kinds_out() {
        let mut r = PluginRegistry::default();
        register(&mut r);
        let mut cfg = mandara_config::PluginsConfig::default();
        let all = r.enabled_desktop_widgets(&cfg).count();
        cfg.disabled.push(ids::WEATHER.into());
        assert!(r.enabled_desktop_widgets(&cfg).count() < all);
        assert!(r.enabled_desktop_widgets(&cfg).all(|w| w.plugin != ids::WEATHER));
    }
}
