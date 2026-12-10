//! The desktop widgets as first-party plugins.
//!
//! Every kind of desktop widget comes from a plugin registered here, like
//! any other built-in: clocks, the now-playing and calendar cards, weather,
//! world clocks and the countdown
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
use mandara_config::desktop_cards::{self as dc, CALENDAR, NOW_PLAYING};
use mandara_config::desktop_widgets::{
    AnalogOptions, Anchor, ClockFace, ClockWidget, CountdownMeasure, CountdownWidget, DateStyle, DesktopWidget, DialMarks, Effect, FontRole, HandStyle, Plate, PlateShape, SecondsStyle, ShadowKind, Look, MediaLayout, MediaWidget,
    FetchWidget, FetchLayout, StatsWidget, ScreenTimeWidget, PrayerWidget, PrayerLayout, SearchWidget, GlanceWidget, GithubWidget, CurrencyWidget, AiUsageWidget, TasksWidget, ProfileWidget, ShortcutsWidget, TileLayout, TogglesWidget, SlidersWidget, PaletteWidget, DateLayout,
    DateWidget, SkyLayout, SkyWidget, WeatherLayout, WeatherWidget, WidgetKind, WorldClockWidget, plugin_ids as ids,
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
        WidgetKind::Clock(c) if c.face.depth_style().is_some() => (tk("Depth clock"), "clock"),
        WidgetKind::Clock(c) if c.face == ClockFace::Analog => (tk("Analog clock"), "clock"),
        WidgetKind::Clock(_) => (tk("Clock"), "clock"),
        WidgetKind::Weather(_) => (tk("Weather"), "cloud-sun"),
        WidgetKind::WorldClock(_) => (tk("World clock"), "globe"),
        WidgetKind::Countdown(_) => (tk("Countdown"), "timer"),
        WidgetKind::Date(d) => match d.layout {
            DateLayout::Month => (tk("Month"), "calendar"),
            DateLayout::Week => (tk("Week strip"), "calendar"),
            DateLayout::Agenda => (tk("Coming up"), "calendar"),
            DateLayout::Tile => (tk("Date tile"), "calendar"),
            DateLayout::Ticket => (tk("Date ticket"), "calendar"),
            DateLayout::Perpetual => (tk("Perpetual calendar"), "calendar"),
            DateLayout::MoonCalendar => (tk("Moon calendar"), "calendar"),
        },
        WidgetKind::Media(m) => match m.layout {
            MediaLayout::Vinyl => (tk("Player card"), "music"),
            MediaLayout::Device => (tk("Pocket player"), "music"),
            MediaLayout::Shaped => (tk("Shaped cover"), "music"),
            MediaLayout::SidePill => (tk("Side pill"), "music"),
            MediaLayout::Halftone => (tk("Halftone cover"), "music"),
            MediaLayout::Lyrics => (tk("Lyrics"), "music"),
        },
        WidgetKind::Fetch(_) => (tk("Machine card"), "monitor"),
        WidgetKind::Stats(_) => (tk("System stats"), "gauge"),
        WidgetKind::ScreenTime(_) => (tk("Screen time"), "timer"),
        WidgetKind::Prayer(_) => (tk("Prayer times"), "crescent"),
        WidgetKind::Search(_) => (tk("Search field"), "search"),
        WidgetKind::Glance(_) => (tk("At a glance"), "clock"),
        WidgetKind::Github(_) => (tk("GitHub contributions"), "grid"),
        WidgetKind::Currency(_) => (tk("Exchange rates"), "globe"),
        WidgetKind::AiUsage(_) => (tk("AI usage"), "sparkles"),
        WidgetKind::Tasks(_) => (tk("To-Do & Notes"), "list-check"),
        WidgetKind::Profile(_) => (tk("Profile card"), "user"),
        WidgetKind::Shortcuts(s) if s.folders => (tk("Folders"), "folder"),
        WidgetKind::Shortcuts(_) => (tk("Shortcuts"), "grid"),
        WidgetKind::Toggles(_) => (tk("Quick toggles"), "sliders"),
        WidgetKind::Sliders(_) => (tk("Volume and brightness"), "sliders"),
        WidgetKind::Palette(_) => (tk("Palette"), "palette"),
        WidgetKind::Sky(sk) => match sk.layout {
            SkyLayout::SunArc => (tk("Sun arc"), "sunset"),
            SkyLayout::Moon => (tk("Moon phase"), "crescent"),
            SkyLayout::Globe => (tk("Day and night globe"), "globe"),
        },
        WidgetKind::Card(c) => match c.card.as_str() {
            NOW_PLAYING => (tk("Now playing"), "music"),
            CALENDAR => (tk("Calendar"), "calendar"),
            _ => (tk("Plugin widget"), "package"),
        },
    }
}

/// The name of a clock face.
pub fn face_label(f: ClockFace) -> &'static str {
    match f {
        ClockFace::Classic => tk("Depth · classic"),
        ClockFace::Headline => tk("Stacked digits"),
        ClockFace::Ring => tk("Ring"),
        ClockFace::Minimal => tk("Minimal"),
        ClockFace::Analog => tk("Analog"),
        ClockFace::Shape => tk("Time in a shape"),
        ClockFace::DotMatrix => tk("Dot matrix"),
        ClockFace::Boxes => tk("Digit boxes"),
        ClockFace::Hud => tk("Slanted HUD"),
        ClockFace::Numerals => tk("Hands over numerals"),
    }
}

fn plugin(r: &mut PluginRegistry, id: &str, name: &'static str, description: &'static str) {
    r.register(PluginManifest::builtin(id, name, description, None), |_, _, _| PluginInstance::empty());
}

/// Registers the desktop widget plugins and the kinds they offer.
pub fn register(r: &mut PluginRegistry) {
    plugin(r, ids::CLOCKS, tk("Desktop clocks"), tk("Hero clocks on the desktop: analog and cookie dials, dot matrix, digit boxes, a slanted HUD, and the depth clock behind the wallpaper's subject"));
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
    // The depth clock (Classic) behind the wallpaper's subject is not a
    // gallery family; it stays the wallpaper's own clock.
    r.desktop_widget(
        family(tk("Analog"), vec![face(ClockFace::Analog, tk("Dial card")), look("cookie", tk("Cookie"), cookie_clock), face(ClockFace::Numerals, tk("Hands over numerals"))]).in_menu(),
    );
    r.desktop_widget(
        family(
            tk("Digital"),
            vec![
                face(ClockFace::Minimal, tk("Clock")),
                face(ClockFace::Headline, tk("Stacked digits")),
                face(ClockFace::Ring, tk("Ring")),
                face(ClockFace::Shape, tk("Time in a shape")),
                face(ClockFace::DotMatrix, tk("Dot matrix")),
                face(ClockFace::Boxes, tk("Digit boxes")),
                face(ClockFace::Hud, tk("Slanted HUD")),
            ],
        )
        .in_menu(),
    );
    plugin(r, ids::NOW_PLAYING, tk("Now playing card"), tk("Album art, a wavy progress line and synced lyrics on the desktop while music plays"));
    r.desktop_widget(DesktopWidgetType::new(ids::NOW_PLAYING, "card", tk("Now playing"), tk("Shown while a player is active"), "music", || vec![dc::new_card(NOW_PLAYING, Anchor::Center)]).in_menu());

    let media: [(&str, &'static str, &'static str, MediaLayout, bool); 6] = [
        ("vinyl", tk("Player card"), tk("The cover beside the track and its buttons"), MediaLayout::Vinyl, true),
        ("device", tk("Pocket player"), tk("A little player with an LCD and buttons"), MediaLayout::Device, false),
        ("shaped", tk("Shaped cover"), tk("The cover cut to a new shape for every track"), MediaLayout::Shaped, false),
        ("side-pill", tk("Side pill"), tk("A tall pill with the track down its side"), MediaLayout::SidePill, false),
        ("halftone", tk("Halftone cover"), tk("The cover as a screen of dots"), MediaLayout::Halftone, false),
        ("lyrics", tk("Lyrics"), tk("Synced lyrics, the current line lit"), MediaLayout::Lyrics, false),
    ];
    for (id, name, description, layout, menu) in media {
        let kind = DesktopWidgetType::new(ids::NOW_PLAYING, id, name, description, "music", move || one(WidgetKind::Media(MediaWidget { layout, ..MediaWidget::default() })));
        r.desktop_widget(if menu { kind.in_menu() } else { kind });
    }

    plugin(r, ids::INFO, tk("Desktop info"), tk("Your machine at a glance, screen time, the next prayer, a search field, your GitHub year, exchange rates and AI usage"));
    let info: [(&str, &'static str, &'static str, &'static str, fn() -> WidgetKind, bool); 11] = [
        ("fetch", tk("Machine card"), tk("System, kernel, processor, graphics, memory, uptime, like a terminal fetch"), "monitor", || WidgetKind::Fetch(FetchWidget::default()), true),
        ("stats", tk("System stats"), tk("Processor, memory and battery as three tiles"), "gauge", || WidgetKind::Stats(StatsWidget::default()), true),
        ("fetch-grid", tk("Machine tiles"), tk("The same as a grid of tiles"), "monitor", || WidgetKind::Fetch(FetchWidget { layout: FetchLayout::Grid, logo: false, colors: false, ..FetchWidget::default() }), false),
        ("screen-time", tk("Screen time"), tk("Today's total, the last days and your top apps (needs the Screen time plugin)"), "timer", || WidgetKind::ScreenTime(ScreenTimeWidget::default()), false),
        ("prayer", tk("Prayer times"), tk("The next prayer and the time to it (needs the Prayer times plugin)"), "crescent", || WidgetKind::Prayer(PrayerWidget::default()), false),
        ("prayer-list", tk("Prayer times list"), tk("Every prayer time today, the next one lit"), "crescent", || WidgetKind::Prayer(PrayerWidget { layout: PrayerLayout::List, ..PrayerWidget::default() }), false),
        ("search", tk("Search field"), tk("A click opens the launcher"), "search", || WidgetKind::Search(SearchWidget::default()), true),
        ("glance", tk("At a glance"), tk("The date, the weather and the one thing worth knowing now"), "clock", || WidgetKind::Glance(GlanceWidget::default()), true),
        ("github", tk("GitHub contributions"), tk("Your contribution calendar (fetched from github.com once you switch it on)"), "grid", || WidgetKind::Github(GithubWidget::default()), false),
        ("currency", tk("Exchange rates"), tk("What one unit of your currency buys (fetched twice a day once you switch it on)"), "globe", || WidgetKind::Currency(CurrencyWidget::default()), false),
        ("ai-usage", tk("AI usage"), tk("Claude Code's tokens today and this week, read from its local logs once you switch it on"), "sparkles", || WidgetKind::AiUsage(AiUsageWidget::default()), false),
    ];
    for (id, name, description, icon, make, menu) in info {
        let kind = DesktopWidgetType::new(ids::INFO, id, name, description, icon, move || one(make()));
        r.desktop_widget(if menu { kind.in_menu() } else { kind });
    }

    plugin(r, ids::CALENDAR, tk("Calendar card"), tk("This month on the desktop, with your events"));
    r.desktop_widget(DesktopWidgetType::new(ids::CALENDAR, "card", tk("Calendar"), tk("This month at a glance"), "calendar", || vec![dc::new_card(CALENDAR, Anchor::Center)]).in_menu());

    for (id, layout, name, plate) in [
        ("month", DateLayout::Month, tk("Month"), true),
        ("week", DateLayout::Week, tk("Week strip"), false),
        ("agenda", DateLayout::Agenda, tk("Coming up"), false),
        ("tile", DateLayout::Tile, tk("Date tile"), true),
        ("ticket", DateLayout::Ticket, tk("Date ticket"), true),
        ("perpetual", DateLayout::Perpetual, tk("Perpetual calendar"), false),
        ("moon-calendar", DateLayout::MoonCalendar, tk("Moon calendar"), false),
    ] {
        r.desktop_widget(DesktopWidgetType::new(ids::CALENDAR, id, name, tk("Painted on the desktop, with your events"), "calendar", move || {
            let look = if plate { Look { plate: Plate::Solid, plate_radius: DATE_RADIUS_PX, ..Look::default() } } else { Look::default() };
            // The week strip's card tiles today on a rounded square out
            // of the box; the marker choice still drives it afterwards.
            let marker = if layout == DateLayout::Week { PlateShape::Squircle } else { DateWidget::default().marker };
            one(WidgetKind::Date(DateWidget { layout, look, marker, ..DateWidget::default() }))
        }));
    }

    plugin(r, ids::SKY, tk("Desktop sky"), tk("The sun's arc from sunrise to sunset, tonight's moon and a globe lit where the sun is now, worked out for your location"));
    for (id, layout, name, description) in [
        ("sun-arc", SkyLayout::SunArc, tk("Sun arc"), tk("The sun on its path, sunrise, sunset and what comes next")),
        ("moon", SkyLayout::Moon, tk("Moon phase"), tk("Tonight's moon and how much of it is lit")),
        ("globe", SkyLayout::Globe, tk("Day and night globe"), tk("Day and night where they are right now, your place and the moon")),
    ] {
        let kind = DesktopWidgetType::new(ids::SKY, id, name, description, "sunset", move || one(WidgetKind::Sky(SkyWidget { layout, ..SkyWidget::default() })));
        r.desktop_widget(if layout == SkyLayout::SunArc { kind.in_menu() } else { kind });
    }

    plugin(r, ids::IDENTITY, tk("Desktop shortcuts and you"), tk("A profile card, launch tiles for apps, folders and links, quick toggles, volume and brightness sliders and your theme's palette on the desktop"));
    let identity: [(&str, &'static str, &'static str, &'static str, fn() -> WidgetKind, bool); 7] = [
        ("profile", tk("Profile card"), tk("Your picture, name, user@host, uptime and a status"), "user", || WidgetKind::Profile(ProfileWidget::default()), true),
        ("apps", tk("Shortcuts"), tk("Your dock's apps, or any apps and links, as tiles"), "grid", || WidgetKind::Shortcuts(ShortcutsWidget::default()), true),
        ("folders", tk("Folders"), tk("Your home folders; a click opens one"), "folder", || WidgetKind::Shortcuts(ShortcutsWidget { folders: true, layout: TileLayout::List, colorful: false, ..ShortcutsWidget::default() }), false),
        ("toggles", tk("Quick toggles"), tk("Wi-Fi, Bluetooth, do not disturb and more; shapes that change when on"), "sliders", || WidgetKind::Toggles(TogglesWidget::default()), true),
        ("sliders", tk("Volume and brightness"), tk("Click or scroll to set them"), "sliders", || WidgetKind::Sliders(SlidersWidget::default()), false),
        ("palette", tk("Palette"), tk("Your theme's colours; a click copies one"), "palette", || WidgetKind::Palette(PaletteWidget::default()), false),
        ("social", tk("Link tiles"), tk("Web addresses as colourful tiles"), "globe", || WidgetKind::Shortcuts(ShortcutsWidget { items: vec!["https://github.com".into(), "https://www.openstreetmap.org".into(), "https://en.wikipedia.org".into()], columns: LINK_COLUMNS, ..ShortcutsWidget::default() }), false),
    ];
    for (id, name, description, icon, make, menu) in identity {
        let kind = DesktopWidgetType::new(ids::IDENTITY, id, name, description, icon, move || one(make()));
        r.desktop_widget(if menu { kind.in_menu() } else { kind });
    }

    plugin(r, ids::WEATHER, tk("Desktop weather"), tk("The weather on the desktop: the temperature, the sky, the place and the days ahead"));
    for (id, layout, name) in [("hero", WeatherLayout::Hero, tk("Weather")), ("compact", WeatherLayout::Compact, tk("Weather line")), ("sentence", WeatherLayout::Sentence, tk("Weather sentence")), ("disc", WeatherLayout::Disc, tk("Weather disc")), ("hourly", WeatherLayout::Hourly, tk("Hourly curve")), ("ribbon", WeatherLayout::Ribbon, tk("Weather ribbon")), ("thermometer", WeatherLayout::Thermometer, tk("Thermometer")), ("humidity-rose", WeatherLayout::HumidityRose, tk("Humidity rose"))] {
        let kind = DesktopWidgetType::new(ids::WEATHER, id, name, tk("Needs the Weather plugin's location"), "cloud-sun", move || one(WidgetKind::Weather(weather_preset(layout))));
        r.desktop_widget(if layout == WeatherLayout::Hero { kind.in_menu() } else { kind });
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

    // The to-do plugin's card (opt-in, like the plugin itself): its kind
    // is registered under the plugin that owns its data, so the gallery
    // tile and the widget appear only while that plugin is on. A cheap
    // table entry only — no task or note is read until a card is placed.
    r.desktop_widget(DesktopWidgetType::new(crate::plugins::todo::ID, "tasks", tk("To-Do & Notes"), tk("Your to-do list and recent notes: tick, delete and open one where it sits"), "list-check", || one(WidgetKind::Tasks(TasksWidget::default()))).in_menu());
}

/// A new clock with `face`, styled as the face is meant to be seen.
pub fn clock_preset(face: ClockFace) -> ClockWidget {
    let mut c = ClockWidget::with_face(face);
    // M3E: a widget is a tonal container around one hero, with a shape from
    // the library (a dial is a circle, a card a squircle). The depth clock
    // is the exception: it lives inside the wallpaper's subject.
    if face.depth_style().is_none() {
        c.look.plate = Plate::Solid;
        // Even a round face keeps the squircle card: its art already fills
        // a square box (the ring and the numerals round their dial), and a
        // circle plate is grown to that box's diagonal,
        // which would make the plate over 40% wider than the face itself.
        c.look.plate_shape = PlateShape::Squircle;
        c.look.plate_radius = CLOCK_CARD_RADIUS_PX;
        c.look.plate_padding = CLOCK_CARD_PADDING_PX;
    }
    match face {
        ClockFace::Analog => {
            // The dial itself is the tonal container (a scalloped M3E
            // shape), so nothing sits behind it: dots mark the hours, the
            // hands are two-tone capsules round a pinned centre, and the
            // date and weather sit in pills under it.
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
        ClockFace::Minimal => {
            // The simple pill: a stadium plate sized by the stack
            // inside it (date, huge time, percent), like the other
            // digital clocks' cards but fully rounded at the ends.
            c.look.plate = Plate::Solid;
            c.look.plate_shape = PlateShape::Stadium;
            c.look.plate_padding = MINIMAL_PADDING_PX;
        }
        ClockFace::Classic => {
            // The bare interlocked digits: no plate behind them, only
            // the soft shadow that lifts them off the wallpaper. (The
            // depth branch above already leaves the plate off; say it
            // here so the face's own look stays legible.)
            c.look.plate = Plate::None;
            c.look.effect = Effect::Shadow;
        }
        ClockFace::Headline => {
            // Bare stacked digits, like the Classic arm above: no
            // plate behind them, only the soft shadow that lifts them
            // off the wallpaper (the effect pass shadows every mark).
            // A plate stays available in Studio's Shape face for
            // anyone who wants the card; the preset simply doesn't
            // put one behind the digits.
            c.look.plate = Plate::None;
            c.look.effect = Effect::Shadow;
        }
        ClockFace::Shape => {
            // The filled shape is its own tonal container, like the
            // analog dial: no generic plate behind it (and none sampling
            // the date under it against the surface instead of the
            // wallpaper it sits on).
            c.look.plate = Plate::None;
        }
        ClockFace::Boxes | ClockFace::DotMatrix => c.look.font = FontRole::Mono,
        ClockFace::Hud => {
            // Bare slanted type, like the Classic and Headline arms:
            // no plate behind it, no hard offset shadow — only the soft
            // shadow that lifts the time off the wallpaper. The slant
            // itself (the face's own setting) is the expression.
            c.look.plate = Plate::None;
            c.look.effect = Effect::Shadow;
            c.look.shadow = ShadowKind::None;
        }
        _ => {}
    }
    c
}

/// A new weather widget of `layout`, styled as the layout is meant to be
/// seen.
pub fn weather_preset(layout: WeatherLayout) -> WeatherWidget {
    let mut w = WeatherWidget { layout, ..WeatherWidget::default() };
    if layout == WeatherLayout::Hero {
        // M3E: the hero weather paints its own two-pane card, so no
        // plate sits behind it.
        w.look.plate = Plate::None;
        w.days = 0;
    }
    w
}

/// A new clock card's corners and padding (M3E's extra-large shape), reference px.
const CLOCK_CARD_RADIUS_PX: f32 = 28.0;
const CLOCK_CARD_PADDING_PX: f32 = 22.0;
/// The analog clock's hand width, reference px.
const ANALOG_HAND_PX: f32 = 9.0;

/// Link tiles per row.
const LINK_COLUMNS: u32 = 3;
/// A painted month's and a date tile's plate corners, reference px.
const DATE_RADIUS_PX: f32 = 28.0;
/// Plate padding of the simple pill clock, reference px.
const MINIMAL_PADDING_PX: f32 = 26.0;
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

// ── Styles ───────────────────────────────────────────────────────────────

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
/// face, dial, frame, font…) with what the user changed that `to` leaves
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
    use mandara_config::desktop_widgets::Tone;

    #[test]
    fn every_widget_kind_comes_from_a_registered_plugin() {
        let mut r = PluginRegistry::default();
        register(&mut r);
        for id in ids::ALL {
            assert!(r.get(id).is_some(), "{id} is registered");
            assert!(r.desktop_widgets().iter().any(|w| w.plugin == id), "{id} offers a widget");
        }
        // Every kind a plugin makes names that plugin.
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
    }

    #[test]
    fn twins_are_one_family_and_old_ids_still_add_them() {
        let mut r = PluginRegistry::default();
        register(&mut r);
        let count = |plugin: &str| r.desktop_widgets().iter().filter(|t| t.plugin == plugin).count();
        // The analog and digital clock families.
        assert_eq!(count(ids::CLOCKS), 2);
        // Every kind a family replaced still adds what it added.
        let clock = |key: &str| match r.make_desktop_widgets(&format!("{}/{key}", ids::CLOCKS)).as_deref() {
            Some([w]) => w.kind.clone(),
            other => panic!("{key}: {other:?}"),
        };
        for f in ClockFace::ALL.into_iter().filter(|f| f.depth_style().is_none()) {
            assert_eq!(clock(f.id()), WidgetKind::Clock(clock_preset(f)), "{}", f.id());
        }
        assert_eq!(clock("cookie"), WidgetKind::Clock(cookie_clock()));
        assert!(r.make_desktop_widgets("desktop-clocks/nope").is_none());
        // Style ids are unique within a plugin, and a family adds its first.
        for t in r.desktop_widgets().iter().filter(|t| !t.styles.is_empty()) {
            assert_eq!(t.id, t.styles[0].id);
            assert_eq!((t.make)(), (t.styles[0].make)());
        }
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
        // The family adds the column; the row is its other style.
        let column = r.make_desktop_widgets("desktop-world-clock/column").expect("the column");
        let row = r.make_desktop_widgets("desktop-world-clock/row").expect("the row, by its old kind id");
        assert!(matches!(&column[0].kind, WidgetKind::WorldClock(w) if !w.horizontal));
        assert!(matches!(&row[0].kind, WidgetKind::WorldClock(w) if w.horizontal));
        // A placed row finds its family and style, and switching to the
        // column keeps the user's cities and cap.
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
        // Unchanged: exactly its style.
        let s = style_of(&placed(WidgetKind::Clock(cookie_clock())), &r).expect("a family");
        assert_eq!((s.family.id.as_str(), s.family.styles[s.current].id.as_str(), s.exact), ("analog", "cookie", true));
        // Changed: the closest style, not rewritten.
        let mut c = cookie_clock();
        c.look.tone = Tone::Accent;
        c.look.font = FontRole::Display;
        let mut w = placed(WidgetKind::Clock(c));
        let s = style_of(&w, &r).expect("a family");
        assert_eq!((s.family.styles[s.current].id.as_str(), s.exact), ("cookie", false));
        // To the numerals clock: its face and dial, the user's colour
        // and font kept.
        let numerals = s.family.styles.iter().position(|x| x.id == "numerals").expect("numerals");
        let place = w.place.clone();
        w.kind = restyle(&w.kind, &s.presets[s.current], &s.presets[numerals]);
        assert_eq!(w.place, place);
        let WidgetKind::Clock(c) = &w.kind else { panic!("a clock") };
        assert_eq!((c.face, c.analog.dial, c.look.tone, c.look.font), (ClockFace::Numerals, PlateShape::Circle, Tone::Accent, FontRole::Display));
        // A font the style sets wins over the user's.
        let digital = style_of(&placed(WidgetKind::Clock(ClockWidget { look: Look { font: FontRole::Display, ..Look::default() }, ..clock_preset(ClockFace::Minimal) })), &r).expect("a family");
        let dots = digital.family.styles.iter().position(|x| x.id == "dot-matrix").expect("dot matrix");
        let WidgetKind::Clock(c) = restyle(&placed(WidgetKind::Clock(clock_preset(ClockFace::Minimal))).kind, &digital.presets[digital.current], &digital.presets[dots]) else { panic!("a clock") };
        assert_eq!((c.face, c.look.font), (ClockFace::DotMatrix, FontRole::Mono));
        // Kinds without styles have no Style row (the depth clock is one).
        assert!(style_of(&placed(WidgetKind::Clock(clock_preset(ClockFace::Classic))), &r).is_none());
    }

    /// One widget of every gallery entry that became a style (#23), as
    /// v0.7.0 wrote them: `(widget id, its TOML, family, style)`.
    const OLD_ENTRIES: [(&str, &str, &str, &str); 9] = [
        ("analog", "kind = \"clock\"\nface = \"analog\"", "analog", "analog"),
        ("cookie", "kind = \"clock\"\nface = \"analog\"\n[desktop.widgets.items.analog]\ndial = \"cookie\"\ndial_fill = true\nmarks = \"dots\"\nhour_hand = \"fill\"\nseconds_style = \"dot\"\ndate_style = \"bubble\"\n[desktop.widgets.items.look]\nplate_lobes = 14\nplate_depth = 0.07", "analog", "cookie"),
        ("numerals", "kind = \"clock\"\nface = \"numerals\"", "analog", "numerals"),
        ("minimal", "kind = \"clock\"\nface = \"minimal\"", "minimal", "minimal"),
        ("ring", "kind = \"clock\"\nface = \"ring\"\nring_progress = \"day\"", "minimal", "ring"),
        ("shape", "kind = \"clock\"\nface = \"shape\"", "minimal", "shape"),
        ("dot-matrix", "kind = \"clock\"\nface = \"dot-matrix\"\n[desktop.widgets.items.look]\nfont = \"mono\"", "minimal", "dot-matrix"),
        ("boxes", "kind = \"clock\"\nface = \"boxes\"\n[desktop.widgets.items.look]\nfont = \"mono\"", "minimal", "boxes"),
        ("hud", "kind = \"clock\"\nface = \"hud\"\n[desktop.widgets.items.look]\nshadow = \"hard\"\nshadow_tone = \"accent\"\nshadow_x = 6.0\nshadow_y = 6.0\nshadow_opacity = 1.0", "minimal", "hud"),
    ];

    /// Widgets placed from the old gallery load, survive a save and find
    /// their family and style: nobody's desktop breaks over the folding.
    #[test]
    fn widgets_of_every_old_gallery_entry_load_and_find_their_style() {
        let mut r = PluginRegistry::default();
        register(&mut r);
        // Each widget's own keys, its place, then its sub-tables.
        let text = OLD_ENTRIES.iter().fold(String::from("[desktop.widgets]\nmigrated = true\n"), |mut out, (id, body, _, _)| {
            let (head, tables) = body.split_once("\n[").map_or((*body, String::new()), |(h, t)| (h, format!("\n[{t}")));
            out.push_str(&format!("\n[[desktop.widgets.items]]\nid = \"{id}\"\n{head}\n[desktop.widgets.items.place]\nanchor = \"top-right\"\nx = -0.03\nscale = 1.2\ndisplays = [\"DP-1\"]{tables}\n"));
            out
        });
        let mut cfg: ShellConfig = toml::from_str(&text).expect("an old widget list parses");
        mandara_config::upgrade::upgrade(&mut cfg);
        assert_eq!(cfg.desktop.widgets.items.len(), OLD_ENTRIES.len());
        // Saved and read back, nothing changes.
        let saved = toml::to_string(&cfg).expect("it saves");
        let back: ShellConfig = toml::from_str(&saved).expect("and reads back");
        assert_eq!(back.desktop.widgets, cfg.desktop.widgets);
        for (w, (id, _, family, style)) in cfg.desktop.widgets.items.iter().zip(OLD_ENTRIES) {
            assert_eq!(w.id, id);
            assert_eq!((w.place.anchor, w.place.scale, w.place.displays.as_slice()), (Anchor::TopRight, 1.2, ["DP-1".to_string()].as_slice()), "{id}: its place");
            match style_of(w, &r) {
                Some(s) => {
                    assert_eq!((s.family.id.as_str(), s.family.styles[s.current].id.as_str()), (family, style), "{id}");
                    // Every switch from it works.
                    for to in &s.presets {
                        let _ = restyle(&w.kind, &s.presets[s.current], to);
                    }
                }
                None => assert_eq!(family, "", "{id} has a family"),
            }
        }
        // As the old gallery added them (all of each preset written), they
        // are exactly their style.
        for (id, _, family, style) in OLD_ENTRIES {
            let key = ids::CLOCKS;
            let made = r.make_desktop_widgets(&format!("{key}/{id}")).expect("the old id adds it").remove(0);
            let mut cfg = ShellConfig::default();
            cfg.desktop.widgets.items.push(DesktopWidget { id: id.into(), ..made });
            let read: ShellConfig = toml::from_str(&toml::to_string(&cfg).expect("it saves")).expect("it reads back");
            assert_eq!(read.desktop.widgets.items, cfg.desktop.widgets.items, "{id} round-trips");
            match style_of(&read.desktop.widgets.items[0], &r) {
                Some(s) => assert_eq!((s.family.id.as_str(), s.family.styles[s.current].id.as_str(), s.exact), (family, style, true), "{id}"),
                None => assert_eq!(family, "", "{id}"),
            }
        }
    }

    #[test]
    fn the_removed_pixel_face_loads_as_the_dot_matrix_style() {
        // `face = "pixel"` is the removed square-pixel twin: it reads as
        // DotMatrix (the serde alias) and finds that style, so a desktop
        // saved with it keeps its place and shows the dot face.
        let mut r = PluginRegistry::default();
        register(&mut r);
        let text = "[desktop.widgets]\nmigrated = true\n\n[[desktop.widgets.items]]\nid = \"pixel\"\nkind = \"clock\"\nface = \"pixel\"\n";
        let cfg: ShellConfig = toml::from_str(text).expect("an old pixel widget parses");
        let w = &cfg.desktop.widgets.items[0];
        assert!(matches!(&w.kind, WidgetKind::Clock(c) if c.face == ClockFace::DotMatrix));
        let s = style_of(w, &r).expect("the digital family");
        assert_eq!(s.family.styles[s.current].id, "dot-matrix");
        assert!(r.make_desktop_widgets("desktop-clocks/pixel").is_none(), "the pixel style itself is gone");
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
