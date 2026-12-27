//! Desktop widgets (`[desktop.widgets]`): things drawn on the wallpaper
//! layer — hero clocks, weather, calendars and cards — plus interactive
//! cards hosted on small layer surfaces.
//!
//! The model is shared by every kind of desktop widget so Studio's
//! "Desktop widgets" gallery can add, remove and arrange them in one place:
//!
//! * [`DesktopWidget`] — one placed widget: a stable `id`, `enabled`, a
//!   [`Placement`] (displays, anchor, offset, scale, opacity) and its
//!   [`WidgetKind`] with the kind's own settings;
//! * [`DesktopWidgetsConfig::items`] — the list, in paint order (later on
//!   top), for every display; a widget lists the displays it shows on
//!   (empty = every display that shows the wallpaper).
//!
//! In TOML every widget is one `[[desktop.widgets.items]]` table whose
//! `kind` names the variant; the variant's fields sit beside the common
//! ones:
//!
//! ```toml
//! [[desktop.widgets.items]]
//! id = "clock-1"
//! kind = "clock"
//! face = "minimal"
//! [desktop.widgets.items.place]
//! anchor = "top-left"
//! x = 0.04
//! y = 0.08
//! ```
//!
//! Everything is off by default: an empty list costs nothing. The classic
//! clock that predates this model (`[wallpaper] desktop_clock`, its style,
//! position and date pill) is moved in as the first clock widget by
//! [`migrate_classic_clock`]; from then on the widget is the source and the
//! old `[wallpaper]` keys are kept in step for older readers
//! ([`sync_classic_clock`]).
//!
//! Kinds may be added; existing names and fields are never renamed (other
//! surfaces — e.g. the interactive cards — build on them).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::widget_style::ranges as style;
pub use crate::widget_kinds::*;
pub use crate::widget_style::{Chrome, PlateShape, ShadowKind};
use crate::{ClockStyle, ShellConfig};

/// Bounds and defaults of the widget settings, in one place.
pub mod ranges {
    /// Most widgets in the list (each paints into one or two planes).
    pub const MAX_WIDGETS: usize = 24;
    /// Widget scale (1 = designed for a 1080 px tall display).
    pub const SCALE: (f32, f32) = (0.25, 4.0);
    /// Offset from the anchor, as a fraction of the display's width / height.
    pub const OFFSET: (f32, f32) = (-1.0, 1.0);
    pub const OPACITY: (f32, f32) = (0.0, 1.0);
    /// Height every widget is designed for; sizes are reference pixels at it.
    pub const REFERENCE_HEIGHT_PX: f32 = 1080.0;
    /// Rotation, degrees.
    pub const ANGLE_DEG: (f32, f32) = (-180.0, 180.0);
    /// Shadow / glow strength (1 = as designed).
    pub const EFFECT_STRENGTH: (f32, f32) = (0.1, 2.0);
    pub const EFFECT_STRENGTH_DEFAULT: f32 = 1.0;
    /// The plate behind a widget: opacity, corner radius and padding
    /// (reference px).
    pub const PLATE_OPACITY: (f32, f32) = (0.05, 1.0);
    pub const PLATE_OPACITY_DEFAULT: f32 = 0.55;
    pub const PLATE_RADIUS_PX: (f32, f32) = (0.0, 64.0);
    pub const PLATE_RADIUS_DEFAULT_PX: f32 = 24.0;
    pub const PLATE_PADDING_PX: (f32, f32) = (0.0, 96.0);
    pub const PLATE_PADDING_DEFAULT_PX: f32 = 24.0;
    /// World clock: most cities one widget can ever show.
    pub const WORLD_CLOCK_CITIES: usize = 8;
    /// World clock: how many of its cities show (the user-facing cap,
    /// between one and [`WORLD_CLOCK_CITIES`]).
    pub const WORLD_CLOCK_MAX_CITIES: (u32, u32) = (1, WORLD_CLOCK_CITIES as u32);
    /// World clock: cities shown by default.
    pub const WORLD_CLOCK_MAX_CITIES_DEFAULT: u32 = 4;
    /// Weather: forecast days shown.
    pub const WEATHER_DAYS: (u32, u32) = (0, 7);
    pub const WEATHER_DAYS_DEFAULT: u32 = 4;
    /// Productivity clipboard card rows.
    pub const PRODUCTIVITY_ROWS: (u32, u32) = (1, 4);
    pub const PRODUCTIVITY_ROWS_DEFAULT: u32 = 2;
    /// Analog hands' width, reference px.
    pub const HAND_WIDTH_PX: (f32, f32) = (2.0, 24.0);
    pub const HAND_WIDTH_DEFAULT_PX: f32 = 5.0;
    /// Stacked faces: corner roundness of the digits, the variable
    /// font's `ROND` axis value (0 is the face's own square corners;
    /// fonts without the axis ignore it).
    pub const ROUNDED: (f32, f32) = (0.0, 100.0);
    pub const ROUNDED_DEFAULT: f32 = 60.0;
}

/// The `[desktop.widgets]` defaults this build ships (see
/// [`crate::upgrade`]): since version 1 a widget's numerals, calendar and
/// font are its own settings (numerals and font follow the language and the
/// widgets font by default); an older list is upgraded to show exactly
/// what it showed before.
pub const WIDGETS_VERSION: u32 = 1;

/// `[desktop]`: the desktop (wallpaper layer) beyond the image itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopConfig {
    pub widgets: DesktopWidgetsConfig,
    /// `[desktop.menu]`: the right-click menu ([`crate::desktop_menu`]).
    pub menu: crate::desktop_menu::DesktopMenuConfig,
}

/// `[desktop.widgets]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopWidgetsConfig {
    /// The defaults this list was written for ([`WIDGETS_VERSION`]);
    /// missing in older files.
    #[serde(default)]
    pub version: u32,
    /// The `[wallpaper]` classic clock has been moved into [`Self::items`].
    pub migrated: bool,
    /// Every widget (the classic clock and the cards too) is hidden for now,
    /// without switching any off: the desktop menu's "Hide desktop widgets"
    /// (`mandara msg desktop widgets hide`). Edit mode shows them anyway.
    pub hidden: bool,
    /// Keep the desktop's widgets (and the spectrum tap) live while windows
    /// cover it: off by default, which freezes them on their last frame.
    #[serde(default)]
    pub animate_while_covered: bool,
    /// Widgets in paint order (later ones on top).
    pub items: Vec<DesktopWidget>,
}

impl Default for DesktopWidgetsConfig {
    fn default() -> Self {
        Self { version: WIDGETS_VERSION, migrated: false, hidden: false, animate_while_covered: false, items: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopWidget {
    /// Stable id (`clock-1`, `monitor-2`, …), unique in the list.
    pub id: String,
    pub enabled: bool,
    pub place: Placement,
    #[serde(flatten)]
    pub kind: WidgetKind,
}

impl Default for DesktopWidget {
    fn default() -> Self {
        Self { id: String::new(), enabled: true, place: Placement::default(), kind: WidgetKind::Clock(ClockWidget::default()) }
    }
}

/// Where a widget sits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Placement {
    /// Connector names (`DP-1`) it shows on; empty = every display.
    pub displays: Vec<String>,
    /// The point of the display — and of the widget's box — that are
    /// pinned together.
    pub anchor: Anchor,
    /// Offset from the anchor, fractions of the display's width / height.
    pub x: f32,
    pub y: f32,
    /// 1 = designed size on a 1080 px tall display (scales with height).
    pub scale: f32,
    pub opacity: f32,
    /// Turned about its centre, degrees clockwise.
    pub rotation: f32,
    /// Mirrored left to right / top to bottom.
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Self { displays: Vec::new(), anchor: Anchor::Center, x: 0.0, y: 0.0, scale: 1.0, opacity: 1.0, rotation: 0.0, flip_x: false, flip_y: false }
    }
}

impl Placement {
    /// Whether the widget shows on an output known by any of `names`.
    pub fn shows_on(&self, names: &[&str]) -> bool {
        self.displays.is_empty() || self.displays.iter().any(|d| names.iter().any(|n| n.eq_ignore_ascii_case(d)))
    }

    pub fn scale(&self) -> f32 {
        self.scale.clamp(ranges::SCALE.0, ranges::SCALE.1)
    }

    pub fn opacity(&self) -> f32 {
        self.opacity.clamp(ranges::OPACITY.0, ranges::OPACITY.1)
    }

    pub fn rotation(&self) -> f32 {
        crate::widget_style::ranges::ROTATION_DEG.clamp(self.rotation, 0.0)
    }

    /// Turned or mirrored (drawn through a transform).
    pub fn transformed(&self) -> bool {
        self.rotation() != 0.0 || self.flip_x || self.flip_y
    }

    /// Top-left of a `w × h` box on a `out_w × out_h` display (same units),
    /// kept fully on the display.
    pub fn origin(&self, out: (f32, f32), size: (f32, f32)) -> (f32, f32) {
        self.origin_in(out, size, Insets::default())
    }

    /// [`Self::origin`], kept inside the display less `safe` (the bar's
    /// exclusive zone, the screen frame): whatever the offsets, resolution
    /// or scale, the whole box stays visible and clear of the bar.
    pub fn origin_in(&self, (out_w, out_h): (f32, f32), (w, h): (f32, f32), safe: Insets) -> (f32, f32) {
        let (fx, fy) = self.anchor.fraction();
        let (ox, oy) = (self.x.clamp(ranges::OFFSET.0, ranges::OFFSET.1) * out_w, self.y.clamp(ranges::OFFSET.0, ranges::OFFSET.1) * out_h);
        let (x, y) = (fx * out_w + ox - fx * w, fy * out_h + oy - fy * h);
        (fit(x, w, safe.left, out_w - safe.right), fit(y, h, safe.top, out_h - safe.bottom))
    }

    /// The offset that puts a `w × h` box's top-left at `(left, top)`
    /// (dragging on Studio's preview), keeping the anchor. The box is kept
    /// on the display, as [`Self::origin`] shows it.
    pub fn offset_for(&self, (out_w, out_h): (f32, f32), (w, h): (f32, f32), (left, top): (f32, f32)) -> (f32, f32) {
        let (fx, fy) = self.anchor.fraction();
        let (left, top) = (fit(left, w, 0.0, out_w), fit(top, h, 0.0, out_h));
        let x = (left + fx * w - fx * out_w) / out_w.max(1.0);
        let y = (top + fy * h - fy * out_h) / out_h.max(1.0);
        (x.clamp(ranges::OFFSET.0, ranges::OFFSET.1), y.clamp(ranges::OFFSET.0, ranges::OFFSET.1))
    }
}

/// Start of a `len` long span placed at `at`, moved inside `lo..hi`
/// (centred on it when it can't fit).
fn fit(at: f32, len: f32, lo: f32, hi: f32) -> f32 {
    if len > hi - lo { lo + (hi - lo - len) / 2.0 } else { at.clamp(lo, hi - len) }
}

/// Room kept free along each edge of a display (same units as its size).
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Insets {
    pub fn scaled(self, k: f32) -> Self {
        Self { top: self.top * k, right: self.right * k, bottom: self.bottom * k, left: self.left * k }
    }
}

/// Nine anchor points.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Anchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

/// Where a new widget goes when the centre is taken: the corners, then the
/// edges' middles.
pub const FREE_ANCHORS: [Anchor; 8] = [Anchor::TopLeft, Anchor::TopRight, Anchor::BottomLeft, Anchor::BottomRight, Anchor::Left, Anchor::Right, Anchor::Top, Anchor::Bottom];
/// Inset from the screen edges for a widget placed on a free anchor
/// (fractions of the output; the renderer's clamp keeps it clear of the bar).
const FREE_INSET: f32 = 0.04;

impl Anchor {
    pub const ALL: [Anchor; 9] = [Self::TopLeft, Self::Top, Self::TopRight, Self::Left, Self::Center, Self::Right, Self::BottomLeft, Self::Bottom, Self::BottomRight];

    /// Offsets ([`Placement::x`] / `y`) that pull a widget on this anchor
    /// [`FREE_INSET`] in from the edges it touches.
    pub fn inset(self) -> (f32, f32) {
        let (fx, fy) = self.fraction();
        let toward = |f: f32| if f < 0.5 { FREE_INSET } else if f > 0.5 { -FREE_INSET } else { 0.0 };
        (toward(fx), toward(fy))
    }

    /// `(fx, fy)`, each 0, ½ or 1.
    pub fn fraction(self) -> (f32, f32) {
        let i = Self::ALL.iter().position(|a| *a == self).unwrap_or(4);
        ((i % 3) as f32 * 0.5, (i / 3) as f32 * 0.5)
    }
}

/// A widget's kind and its own settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum WidgetKind {
    /// Removed kinds read as a clock, so a saved widget of one loads as
    /// the kept stacked-digits clock.
    #[serde(
        alias = "progress",
        alias = "decoration",
        alias = "profile",
        alias = "toggles",
        alias = "sliders",
        alias = "shortcuts",
        alias = "glance",
        alias = "quote",
        alias = "prayer",
        alias = "search"
    )]
    Clock(ClockWidget),
    /// Removed `sky` reads as the weather card (the sky over your
    /// location).
    #[serde(alias = "sky")]
    Weather(WeatherWidget),
    WorldClock(WorldClockWidget),
    /// Removed `pomodoro` reads as the countdown (the timer that stayed).
    #[serde(alias = "pomodoro")]
    Countdown(CountdownWidget),
    /// Removed `todo`, `note` and `notebook` read as the calendar widget.
    #[serde(alias = "todo", alias = "note", alias = "notebook")]
    Date(DateWidget),
    /// Removed `visualizer`, `pet`, `bubbles`, `photo`, `sticker` and
    /// `games` read as the media widget (the player card).
    #[serde(alias = "visualizer", alias = "pet", alias = "bubbles", alias = "photo", alias = "sticker", alias = "games")]
    Media(MediaWidget),
    #[serde(alias = "fetch", alias = "monitor", alias = "palette", alias = "currency", alias = "ai-usage")]
    Stats(StatsWidget),
    ScreenTime(ScreenTimeWidget),
    Github(GithubWidget),
    /// The to-do list and recent notes on one card. Named `tasks`, not
    /// `todo`: the removed `todo` / `note` / `notebook` spellings above
    /// still read as the calendar widget, and this kind must not steal them.
    Tasks(TasksWidget),
    /// A Productivity collection card: clipboard history, focus timer,
    /// colour code, paste card or the vertical Pomodoro capsule.
    Productivity(ProductivityWidget),
    /// An interactive card (a third-party plugin's widget) on its own small
    /// layer surface, drawn by the shell's card host: `card` names it,
    /// `options` holds its settings.
    Card(CardWidget),
}

impl WidgetKind {
    /// Whether this kind draws forecast data when it is enabled and visible.
    pub fn uses_weather(&self) -> bool {
        match self {
            Self::Weather(_) => true,
            Self::Clock(clock) => clock.shows_weather(),
            _ => false,
        }
    }

    /// Stable kind id (`clock`, `monitor`, …), as in TOML.
    pub fn id(&self) -> &'static str {
        match self {
            WidgetKind::Clock(_) => "clock",
            WidgetKind::Weather(_) => "weather",
            WidgetKind::WorldClock(_) => "world-clock",
            WidgetKind::Countdown(_) => "countdown",
            WidgetKind::Date(_) => "date",
            WidgetKind::Media(_) => "media",
            WidgetKind::Stats(_) => "stats",
            WidgetKind::ScreenTime(_) => "screen-time",
            WidgetKind::Github(_) => "github",
            WidgetKind::Tasks(_) => "tasks",
            WidgetKind::Productivity(_) => "productivity",
            WidgetKind::Card(_) => "card",
        }
    }

    /// Painted by the software wallpaper renderer (cards are not).
    pub fn on_wallpaper_plane(&self) -> bool {
        !matches!(self, WidgetKind::Card(_))
    }

    /// The painted look, for every kind that has one.
    pub fn look(&self) -> Option<&Look> {
        match self {
            WidgetKind::Clock(c) => Some(&c.look),
            WidgetKind::Weather(w) => Some(&w.look),
            WidgetKind::WorldClock(w) => Some(&w.look),
            WidgetKind::Countdown(c) => Some(&c.look),
            WidgetKind::Date(x) => Some(&x.look),
            WidgetKind::Media(x) => Some(&x.look),
            WidgetKind::Stats(x) => Some(&x.look),
            WidgetKind::ScreenTime(x) => Some(&x.look),
            WidgetKind::Github(x) => Some(&x.look),
            WidgetKind::Tasks(x) => Some(&x.look),
            WidgetKind::Productivity(x) => Some(&x.look),
            WidgetKind::Card(_) => None,
        }
    }

    pub fn look_mut(&mut self) -> Option<&mut Look> {
        match self {
            WidgetKind::Clock(c) => Some(&mut c.look),
            WidgetKind::Weather(w) => Some(&mut w.look),
            WidgetKind::WorldClock(w) => Some(&mut w.look),
            WidgetKind::Countdown(c) => Some(&mut c.look),
            WidgetKind::Date(x) => Some(&mut x.look),
            WidgetKind::Media(x) => Some(&mut x.look),
            WidgetKind::Stats(x) => Some(&mut x.look),
            WidgetKind::ScreenTime(x) => Some(&mut x.look),
            WidgetKind::Github(x) => Some(&mut x.look),
            WidgetKind::Tasks(x) => Some(&mut x.look),
            WidgetKind::Productivity(x) => Some(&mut x.look),
            WidgetKind::Card(_) => None,
        }
    }

    /// Digits, calendar and language, for every kind that writes them.
    pub fn locale(&self) -> Option<&TextOptions> {
        match self {
            WidgetKind::Clock(c) => Some(&c.locale),
            WidgetKind::Weather(w) => Some(&w.locale),
            WidgetKind::WorldClock(w) => Some(&w.locale),
            WidgetKind::Countdown(c) => Some(&c.locale),
            WidgetKind::Date(x) => Some(&x.locale),
            WidgetKind::Media(x) => Some(&x.locale),
            WidgetKind::Stats(x) => Some(&x.locale),
            WidgetKind::ScreenTime(x) => Some(&x.locale),
            WidgetKind::Github(x) => Some(&x.locale),
            WidgetKind::Tasks(x) => Some(&x.locale),
            WidgetKind::Productivity(x) => Some(&x.locale),
            WidgetKind::Card(_) => None,
        }
    }

    pub fn locale_mut(&mut self) -> Option<&mut TextOptions> {
        match self {
            WidgetKind::Clock(c) => Some(&mut c.locale),
            WidgetKind::Weather(w) => Some(&mut w.locale),
            WidgetKind::WorldClock(w) => Some(&mut w.locale),
            WidgetKind::Countdown(c) => Some(&mut c.locale),
            WidgetKind::Date(x) => Some(&mut x.locale),
            WidgetKind::Media(x) => Some(&mut x.locale),
            WidgetKind::Stats(x) => Some(&mut x.locale),
            WidgetKind::ScreenTime(x) => Some(&mut x.locale),
            WidgetKind::Github(x) => Some(&mut x.locale),
            WidgetKind::Tasks(x) => Some(&mut x.locale),
            WidgetKind::Productivity(x) => Some(&mut x.locale),
            WidgetKind::Card(_) => None,
        }
    }

    /// The first-party plugin that provides this kind (see
    /// [`crate::desktop_cards::card_plugin`] for cards).
    pub fn plugin(&self) -> &str {
        match self {
            WidgetKind::Clock(_) => plugin_ids::CLOCKS,
            WidgetKind::Weather(_) => plugin_ids::WEATHER,
            WidgetKind::WorldClock(_) => plugin_ids::WORLD_CLOCK,
            WidgetKind::Countdown(_) => plugin_ids::COUNTDOWN,
            WidgetKind::Date(_) => plugin_ids::CALENDAR,
            WidgetKind::Media(_) => plugin_ids::NOW_PLAYING,
            WidgetKind::Stats(_) | WidgetKind::ScreenTime(_) | WidgetKind::Github(_) => plugin_ids::INFO,
            WidgetKind::Tasks(_) => plugin_ids::TODO,
            WidgetKind::Productivity(_) => plugin_ids::PRODUCTIVITY,
            WidgetKind::Card(c) => crate::desktop_cards::card_plugin(&c.card),
        }
    }
}

/// Ids of the first-party plugins that provide the desktop widgets. A
/// widget whose plugin is switched off isn't drawn (it stays in the list).
pub mod plugin_ids {
    pub const CLOCKS: &str = "desktop-clocks";
    pub const NOW_PLAYING: &str = "desktop-now-playing";
    pub const CALENDAR: &str = "desktop-calendar";
    pub const WEATHER: &str = "desktop-weather";
    pub const WORLD_CLOCK: &str = "desktop-world-clock";
    pub const COUNTDOWN: &str = "desktop-countdown";
    pub const INFO: &str = "desktop-info";
    pub const PRODUCTIVITY: &str = "desktop-productivity";
    /// The to-do plugin, which owns the [`super::WidgetKind::Tasks`] card.
    /// Not a `desktop-*` plugin, so it is not in [`ALL`].
    pub const TODO: &str = "todo";
    /// Every desktop widget plugin of them.
    pub const ALL: [&str; 8] = [CLOCKS, NOW_PLAYING, CALENDAR, WEATHER, WORLD_CLOCK, COUNTDOWN, INFO, PRODUCTIVITY];
}

/// The current weather, painted (needs the weather plugin and a location).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherWidget {
    pub layout: WeatherLayout,
    /// The place name.
    pub location: bool,
    /// Secondary details (humidity, wind, feels-like, labels), where the
    /// card draws them.
    pub details: bool,
    /// Forecast days shown, where the card has a day list.
    pub days: u32,
    /// The condition sentence ("Partly cloudy").
    pub condition: bool,
    /// High and low temperatures.
    pub high_low: bool,
    /// Rain chance and precipitation.
    pub precipitation: bool,
    /// The next calendar event (Weather and Calendar).
    pub events: bool,
    /// The last-updated line (Weather Card 3).
    pub updated: bool,
    /// Animate the Vertical Forecast Tower wave or the sunrise/sunset flowers.
    pub animate: bool,
    pub look: Look,
    pub locale: TextOptions,
}

/// Weather widget layouts.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WeatherLayout {
    /// A two-pane card: the temperature and its icon in one tone, the
    /// place, condition, humidity and wind in the other. The removed
    /// layouts read as Hero, so an older config still loads.
    #[default]
    #[serde(alias = "compact", alias = "sentence", alias = "disc", alias = "hourly", alias = "ribbon", alias = "thermometer")]
    Hero,
    WeatherClockBar,
    VerticalForecastTower,
    WeatherForecast4Days,
    WeatherAndCalendar,
    MaterialWeatherCard,
    MaterialWeatherCompact,
    WeatherForecastWeekly,
    MaterialWeatherRounded,
    MaterialAirQuality,
    WeatherForecastHourly,
    MaterialUvIndex,
    MaterialSunrise,
    MaterialWeatherBar,
    MaterialSunset,
    MaterialSunriseSunset,
    MaterialWeatherForecast4Days,
    CloverAirQuality,
    CloverUvIndex,
    TriCellRibbon,
    QuatrefoilNight,
    ConditionsBento,
    FourHourStrip,
    TriHourSquare,
    Moonphase,
    WeatherCard3,
    WindSpeedDirection,
    MaterialWeatherPill,
    WeatherBento,
    HourlyCurve,
    DailyRangeStrip,
    WeatherForecast7Days,
    WeatherSummary,
    FeelsLikeTile,
    WindCompass,
    RainForecast,
    PressureCard,
    MoonriseCard,
    SunriseArc,
    SunsetArc,
    WeatherMosaic,
    ForecastTimeline,
    AirQualityBars,
    UvDial,
}

impl WeatherLayout {
    /// Whether this layout has an animation (the tower's wave or the
    /// sunrise/sunset flower fans).
    pub fn animates(self) -> bool {
        matches!(self, WeatherLayout::VerticalForecastTower | WeatherLayout::MaterialSunrise | WeatherLayout::MaterialSunset | WeatherLayout::MaterialSunriseSunset)
    }

    pub const ALL: [WeatherLayout; 44] = [
        WeatherLayout::Hero,
        WeatherLayout::WeatherClockBar,
        WeatherLayout::VerticalForecastTower,
        WeatherLayout::WeatherForecast4Days,
        WeatherLayout::WeatherAndCalendar,
        WeatherLayout::MaterialWeatherCard,
        WeatherLayout::MaterialWeatherCompact,
        WeatherLayout::WeatherForecastWeekly,
        WeatherLayout::MaterialWeatherRounded,
        WeatherLayout::MaterialAirQuality,
        WeatherLayout::WeatherForecastHourly,
        WeatherLayout::MaterialUvIndex,
        WeatherLayout::MaterialSunrise,
        WeatherLayout::MaterialWeatherBar,
        WeatherLayout::MaterialSunset,
        WeatherLayout::MaterialSunriseSunset,
        WeatherLayout::MaterialWeatherForecast4Days,
        WeatherLayout::CloverAirQuality,
        WeatherLayout::CloverUvIndex,
        WeatherLayout::TriCellRibbon,
        WeatherLayout::QuatrefoilNight,
        WeatherLayout::ConditionsBento,
        WeatherLayout::FourHourStrip,
        WeatherLayout::TriHourSquare,
        WeatherLayout::Moonphase,
        WeatherLayout::WeatherCard3,
        WeatherLayout::WindSpeedDirection,
        WeatherLayout::MaterialWeatherPill,
        WeatherLayout::WeatherBento,
        WeatherLayout::HourlyCurve,
        WeatherLayout::DailyRangeStrip,
        WeatherLayout::WeatherForecast7Days,
        WeatherLayout::WeatherSummary,
        WeatherLayout::FeelsLikeTile,
        WeatherLayout::WindCompass,
        WeatherLayout::RainForecast,
        WeatherLayout::PressureCard,
        WeatherLayout::MoonriseCard,
        WeatherLayout::SunriseArc,
        WeatherLayout::SunsetArc,
        WeatherLayout::WeatherMosaic,
        WeatherLayout::ForecastTimeline,
        WeatherLayout::AirQualityBars,
        WeatherLayout::UvDial,
    ];

    /// The layout for a stable id, when known.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|layout| layout.id() == id)
    }

    /// The stable kebab-case id used by the widget registry and config.
    pub fn id(self) -> &'static str {
        match self {
            WeatherLayout::Hero => "hero",
            WeatherLayout::WeatherClockBar => "weather-clock-bar",
            WeatherLayout::VerticalForecastTower => "vertical-forecast-tower",
            WeatherLayout::WeatherForecast4Days => "weather-forecast4-days",
            WeatherLayout::WeatherAndCalendar => "weather-and-calendar",
            WeatherLayout::MaterialWeatherCard => "material-weather-card",
            WeatherLayout::MaterialWeatherCompact => "material-weather-compact",
            WeatherLayout::WeatherForecastWeekly => "weather-forecast-weekly",
            WeatherLayout::MaterialWeatherRounded => "material-weather-rounded",
            WeatherLayout::MaterialAirQuality => "material-air-quality",
            WeatherLayout::WeatherForecastHourly => "weather-forecast-hourly",
            WeatherLayout::MaterialUvIndex => "material-uv-index",
            WeatherLayout::MaterialSunrise => "material-sunrise",
            WeatherLayout::MaterialWeatherBar => "material-weather-bar",
            WeatherLayout::MaterialSunset => "material-sunset",
            WeatherLayout::MaterialSunriseSunset => "material-sunrise-sunset",
            WeatherLayout::MaterialWeatherForecast4Days => "material-weather-forecast4-days",
            WeatherLayout::CloverAirQuality => "clover-air-quality",
            WeatherLayout::CloverUvIndex => "clover-uv-index",
            WeatherLayout::TriCellRibbon => "tri-cell-ribbon",
            WeatherLayout::QuatrefoilNight => "quatrefoil-night",
            WeatherLayout::ConditionsBento => "conditions-bento",
            WeatherLayout::FourHourStrip => "four-hour-strip",
            WeatherLayout::TriHourSquare => "tri-hour-square",
            WeatherLayout::Moonphase => "moonphase",
            WeatherLayout::WeatherCard3 => "weather-card3",
            WeatherLayout::WindSpeedDirection => "wind-speed-direction",
            WeatherLayout::MaterialWeatherPill => "material-weather-pill",
            WeatherLayout::WeatherBento => "weather-bento",
            WeatherLayout::HourlyCurve => "hourly-curve",
            WeatherLayout::DailyRangeStrip => "daily-range-strip",
            WeatherLayout::WeatherForecast7Days => "weather-forecast7-days",
            WeatherLayout::WeatherSummary => "weather-summary",
            WeatherLayout::FeelsLikeTile => "feels-like-tile",
            WeatherLayout::WindCompass => "wind-compass",
            WeatherLayout::RainForecast => "rain-forecast",
            WeatherLayout::PressureCard => "pressure-card",
            WeatherLayout::MoonriseCard => "moonrise-card",
            WeatherLayout::SunriseArc => "sunrise-arc",
            WeatherLayout::SunsetArc => "sunset-arc",
            WeatherLayout::WeatherMosaic => "weather-mosaic",
            WeatherLayout::ForecastTimeline => "forecast-timeline",
            WeatherLayout::AirQualityBars => "air-quality-bars",
            WeatherLayout::UvDial => "uv-dial",
        }
    }

    /// The real content settings of this layout.
    pub fn controls(self) -> WeatherControls {
        use WeatherLayout::*;
        let mut c = WeatherControls::default();
        let place = |c: &mut WeatherControls| c.place = true;
        let condition = |c: &mut WeatherControls| c.condition = true;
        let details = |c: &mut WeatherControls| c.details = true;
        let high_low = |c: &mut WeatherControls| c.high_low = true;
        match self {
            Hero => {
                place(&mut c);
                condition(&mut c);
                details(&mut c);
            }
            WeatherClockBar => condition(&mut c),
            VerticalForecastTower => {
                place(&mut c);
                condition(&mut c);
                c.days = Some((1, 4));
                c.animate = true;
            }
            WeatherForecast4Days => c.days = Some((1, 4)),
            WeatherAndCalendar => {
                condition(&mut c);
                high_low(&mut c);
                c.events = true;
            }
            MaterialWeatherCard => place(&mut c),
            MaterialWeatherCompact => condition(&mut c),
            WeatherForecastWeekly => {
                place(&mut c);
                condition(&mut c);
            }
            MaterialWeatherRounded => condition(&mut c),
            MaterialAirQuality | MaterialUvIndex => {
                place(&mut c);
                details(&mut c);
            }
            WeatherForecastHourly => {
                place(&mut c);
                condition(&mut c);
            }
            MaterialSunrise | MaterialSunset | MaterialSunriseSunset => details(&mut c),
            MaterialWeatherBar => {
                place(&mut c);
                condition(&mut c);
            }
            MaterialWeatherForecast4Days => {
                place(&mut c);
                condition(&mut c);
                c.days = Some((1, 4));
            }
            CloverAirQuality | CloverUvIndex => details(&mut c),
            TriCellRibbon => {
                condition(&mut c);
                high_low(&mut c);
            }
            QuatrefoilNight => {
                place(&mut c);
                condition(&mut c);
                c.precipitation = true;
            }
            ConditionsBento => {
                place(&mut c);
                condition(&mut c);
                details(&mut c);
                c.precipitation = true;
            }
            FourHourStrip => details(&mut c),
            TriHourSquare => {
                condition(&mut c);
                details(&mut c);
            }
            Moonphase => details(&mut c),
            WeatherCard3 => {
                place(&mut c);
                condition(&mut c);
                details(&mut c);
                c.precipitation = true;
                c.updated = true;
            }
            WindSpeedDirection | WindCompass => details(&mut c),
            MaterialWeatherPill => condition(&mut c),
            WeatherBento => {
                place(&mut c);
                condition(&mut c);
                details(&mut c);
                high_low(&mut c);
            }
            HourlyCurve => {
                place(&mut c);
                condition(&mut c);
            }
            DailyRangeStrip => c.days = Some((1, 5)),
            WeatherForecast7Days => c.days = Some((1, 7)),
            WeatherSummary => {
                place(&mut c);
                condition(&mut c);
                details(&mut c);
                high_low(&mut c);
            }
            FeelsLikeTile => {
                place(&mut c);
                condition(&mut c);
            }
            RainForecast => place(&mut c),
            PressureCard => {
                place(&mut c);
                condition(&mut c);
            }
            MoonriseCard => details(&mut c),
            SunriseArc | SunsetArc => place(&mut c),
            WeatherMosaic => {
                place(&mut c);
                condition(&mut c);
                details(&mut c);
            }
            ForecastTimeline => {
                place(&mut c);
                condition(&mut c);
                c.days = Some((2, 5));
            }
            AirQualityBars | UvDial => {
                place(&mut c);
                details(&mut c);
            }
        }
        c.animate = self.animates();
        c
    }
}

impl Default for WeatherWidget {
    fn default() -> Self {
        Self {
            layout: WeatherLayout::Hero,
            location: true,
            details: true,
            days: ranges::WEATHER_DAYS_DEFAULT,
            condition: true,
            high_low: true,
            precipitation: true,
            events: true,
            updated: true,
            animate: true,
            look: Look::default(),
            locale: TextOptions::default(),
        }
    }
}

/// Which content controls a weather layout actually draws, so Studio
/// offers only settings that change the card.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct WeatherControls {
    pub place: bool,
    pub condition: bool,
    pub details: bool,
    pub high_low: bool,
    pub precipitation: bool,
    pub events: bool,
    pub updated: bool,
    pub animate: bool,
    /// Inclusive day-count range, for cards with a day list.
    pub days: Option<(u32, u32)>,
}

impl WeatherWidget {
    pub fn days(&self) -> u32 {
        self.days.clamp(ranges::WEATHER_DAYS.0, ranges::WEATHER_DAYS.1)
    }
}

/// How the Color Code card writes and copies its color.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorFormat {
    #[default]
    Hex,
    Rgb,
    Hsl,
    Oklch,
}

/// How the Pomodoro capsule writes its time.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PomodoroDisplay {
    #[default]
    Minutes,
    Clock,
}

/// Which part of the timer the Pomodoro capsule's fill shows.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PomodoroProgress {
    #[default]
    Remaining,
    Elapsed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProductivityWidget {
    pub layout: ProductivityLayout,
    /// Clipboard: how many recent items show (1–4).
    pub rows: u32,
    /// Clipboard: the "N saved" header count.
    pub show_count: bool,
    /// Clipboard, Paste and Color Code: copy buttons.
    pub show_copy: bool,
    /// Focus Session: the phase label ("Focus", "Short break"…).
    pub show_phase: bool,
    /// Focus Session: "Round 3 of 4".
    pub show_rounds: bool,
    /// Focus Session: the wavy progress line and its track.
    pub show_progress: bool,
    /// Focus Session: travel the wavy progress line while running.
    pub animate: bool,
    /// Paste: the Text row.
    pub show_text: bool,
    /// Paste: the Link row.
    pub show_link: bool,
    /// Color Code: the eyedropper button.
    pub show_picker: bool,
    pub color_format: ColorFormat,
    pub display: PomodoroDisplay,
    pub progress: PomodoroProgress,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for ProductivityWidget {
    fn default() -> Self {
        Self {
            layout: ProductivityLayout::default(),
            rows: ranges::PRODUCTIVITY_ROWS_DEFAULT,
            show_count: true,
            show_copy: true,
            show_phase: true,
            show_rounds: true,
            show_progress: true,
            animate: true,
            show_text: true,
            show_link: true,
            show_picker: true,
            color_format: ColorFormat::default(),
            display: PomodoroDisplay::default(),
            progress: PomodoroProgress::default(),
            look: Look::default(),
            locale: TextOptions::default(),
        }
    }
}

/// The Productivity collection cards (clipboard, focus timer, colour code,
/// paste and the vertical Pomodoro capsule).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProductivityLayout {
    #[default]
    Clipboard,
    FocusSession,
    ColorCode,
    Paste,
    Pomodoro,
}

impl ProductivityLayout {
    pub const ALL: [ProductivityLayout; 5] = [
        ProductivityLayout::Clipboard,
        ProductivityLayout::FocusSession,
        ProductivityLayout::ColorCode,
        ProductivityLayout::Paste,
        ProductivityLayout::Pomodoro,
    ];

    /// The layout for a stable id, when known.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|layout| layout.id() == id)
    }

    /// The stable kebab-case id used by the widget registry and config.
    pub fn id(self) -> &'static str {
        match self {
            ProductivityLayout::Clipboard => "clipboard",
            ProductivityLayout::FocusSession => "focus-session",
            ProductivityLayout::ColorCode => "color-code",
            ProductivityLayout::Paste => "paste",
            ProductivityLayout::Pomodoro => "pomodoro",
        }
    }
}

/// Times in other cities.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldClockWidget {
    /// Cities or IANA time zones (`Tokyo`, `America/New_York`); empty =
    /// the World clock plugin's cities.
    pub cities: Vec<String>,
    /// How many of them show, in list order (1 … 8, default 4); the rest
    /// stay in the list for when the cap grows. A config from before this
    /// setting existed reads as the default.
    pub max_cities: u32,
    /// Hours ahead or behind here, and "tomorrow" / "yesterday".
    pub offsets: bool,
    /// Side by side instead of one under another.
    pub horizontal: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for WorldClockWidget {
    fn default() -> Self {
        Self { cities: Vec::new(), max_cities: ranges::WORLD_CLOCK_MAX_CITIES_DEFAULT, offsets: true, horizontal: false, look: Look::default(), locale: TextOptions::default() }
    }
}

impl WorldClockWidget {
    /// [`Self::max_cities`] clamped to its range: how many cities show.
    pub fn max_cities(&self) -> usize {
        self.max_cities.clamp(ranges::WORLD_CLOCK_MAX_CITIES.0, ranges::WORLD_CLOCK_MAX_CITIES.1) as usize
    }
}

/// One tile of the countdown, in the order tiles are laid out.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CountdownMeasure {
    /// Minutes left today, in a scalloped badge.
    Minutes,
    /// Days to the weekend.
    Week,
    /// Days to the first of next month.
    Month,
    /// Days to the next New Year's Day.
    Year,
    /// Days until (or since) [`CountdownWidget::date`].
    #[default]
    Date,
}

impl CountdownMeasure {
    pub const ALL: [CountdownMeasure; 5] = [Self::Minutes, Self::Week, Self::Month, Self::Year, Self::Date];

    /// Switches `self` in `tiles` on or off, keeping the display order.
    pub fn toggle_in(self, tiles: &mut Vec<CountdownMeasure>) {
        if let Some(i) = tiles.iter().position(|r| *r == self) {
            tiles.remove(i);
        } else {
            tiles.push(self);
            tiles.sort_by_key(|r| Self::ALL.iter().position(|a| a == r));
        }
    }
}

/// Days until (or since) a date, and the time left in the day, the week,
/// the month and the year — one widget made of tiles: the user picks
/// which measures show (one tile, two side by side, or the four-tile
/// grid), never a different kind of widget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CountdownWidget {
    /// The measures shown, one tile each (empty = the single
    /// [`CountdownMeasure::Date`] tile, as every countdown saved before
    /// tiles existed showed).
    pub tiles: Vec<CountdownMeasure>,
    pub badge_shape: PlateShape,
    /// What is coming (empty = "New Year" when counting to it).
    pub title: String,
    /// `YYYY-MM-DD` (empty = the next New Year's Day).
    pub date: String,
    /// The target date under the count.
    pub show_date: bool,
    /// After the date: days since it (otherwise the widget shows "today"
    /// on the day and nothing after).
    pub count_up: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for CountdownWidget {
    fn default() -> Self {
        Self { tiles: Vec::new(), badge_shape: PlateShape::Cookie, title: String::new(), date: String::new(), show_date: true, count_up: true, look: Look::default(), locale: TextOptions::default() }
    }
}

impl CountdownWidget {
    /// The tiles to draw: [`Self::tiles`] with repeats dropped, or the
    /// single date tile of a countdown saved before tiles existed.
    pub fn measures(&self) -> Vec<CountdownMeasure> {
        let mut out: Vec<CountdownMeasure> = Vec::new();
        for m in &self.tiles {
            if !out.contains(m) {
                out.push(*m);
            }
        }
        if out.is_empty() { vec![CountdownMeasure::Date] } else { out }
    }

    /// Whether the countdown to [`Self::date`] shows as a tile.
    pub fn shows_date(&self) -> bool {
        self.measures().contains(&CountdownMeasure::Date)
    }
}

/// An interactive card's settings (owned by the card host).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardWidget {
    pub card: String,
    pub options: BTreeMap<String, toml::Value>,
}

/// A colour role.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    /// Light or dark, whichever reads best over the wallpaper behind it.
    #[default]
    Auto,
    /// The theme's text colour.
    OnSurface,
    /// The theme's accent.
    Accent,
    /// `custom_color` (`#rrggbb` or `oklch(L C H)`).
    Custom,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FontRole {
    /// The layout's font roles; ordinary text follows Typography → Desktop widgets.
    #[default]
    Widgets,
    /// Display face (Google Sans Flex by default).
    Display,
    /// Interface face (Google Sans Flex).
    Ui,
    /// Arabic-script content face (Noto Sans Arabic, when installed).
    Arabic,
    /// Monospace face (empty: the desktop's monospace).
    Mono,
    /// A Qur'anic Naskh for scripture (Amiri Quran, then Amiri, Noto Naskh
    /// Arabic or the Arabic face).
    Scripture,
    /// A Naskh for hadith (Amiri, then Amiri Quran, Noto Naskh Arabic or
    /// the Arabic face).
    Hadith,
    /// The widget's own family ([`Look::font_family`]).
    Custom,
}

/// Which digits numbers are written with.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Numerals {
    /// Follows the widget's language (Western digits in every language).
    #[default]
    Auto,
    /// 0123456789. The removed `eastern-arabic` spelling reads as Western,
    /// so an older config still loads.
    #[serde(alias = "eastern-arabic")]
    Western,
}

impl Numerals {
    pub const ALL: [Numerals; 2] = [Numerals::Auto, Numerals::Western];
}

/// Which calendar a widget's date is in.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Calendar {
    /// The removed `hijri` and `both` spellings read as Gregorian, so an
    /// older config still loads.
    #[default]
    #[serde(alias = "hijri", alias = "both")]
    Gregorian,
    /// No date (where the widget can go without one).
    None,
}

impl Calendar {
    pub const ALL: [Calendar; 2] = [Calendar::Gregorian, Calendar::None];

    pub fn gregorian(self) -> bool {
        matches!(self, Calendar::Gregorian)
    }
}

/// How lines of a widget line up.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Align {
    /// With the side of the screen the widget is anchored to.
    #[default]
    Auto,
    /// Where reading starts (left, or right in right-to-left text).
    Start,
    Center,
    End,
}

impl Align {
    pub const ALL: [Align; 4] = [Align::Auto, Align::Start, Align::Center, Align::End];

    /// 0 (left) … 1 (right) for a widget anchored at `anchor_x` (0, ½, 1)
    /// whose text runs right to left when `rtl`.
    pub fn fraction(self, anchor_x: f32, rtl: bool) -> f32 {
        match (self, rtl) {
            (Align::Auto, _) => anchor_x,
            (Align::Center, _) => HALF,
            (Align::Start, false) | (Align::End, true) => 0.0,
            (Align::Start, true) | (Align::End, false) => 1.0,
        }
    }
}

/// A plate behind the widget, so it reads over any wallpaper.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Plate {
    #[default]
    None,
    /// Translucent theme surface with a 1 px specular rim.
    Glass,
    /// The theme surface, opaque.
    Solid,
}

/// Soft shadow or glow behind text and shapes.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Effect {
    #[default]
    None,
    /// A soft dark (or light, over bright wallpapers) shadow.
    Shadow,
    /// A glow in the ink's own colour.
    Glow,
}

/// Colours and effect of a painted widget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub tone: Tone,
    /// Secondary details (weekday, seconds, graphs).
    pub accent: Tone,
    pub custom_color: String,
    pub custom_accent: String,
    pub font: FontRole,
    /// The family when `font = "custom"` (any name; one that isn't
    /// installed falls back like the Typography families).
    pub font_family: String,
    pub effect: Effect,
    /// Shadow / glow strength, 1 = as designed.
    pub effect_strength: f32,
    /// How the lines line up.
    pub align: Align,
    pub plate: Plate,
    pub plate_opacity: f32,
    /// Corner radius and padding of the plate, reference px.
    pub plate_radius: f32,
    pub plate_padding: f32,
    /// The plate's outline shape, and its parameters: lobes (cookie,
    /// flower), lobe or tear depth, lean (skew) and corner cut (chamfer).
    pub plate_shape: PlateShape,
    pub plate_lobes: u32,
    pub plate_depth: f32,
    pub plate_skew: f32,
    pub plate_chamfer: f32,
    /// A line around the plate's shape (drawn even without a plate),
    /// reference px (0 = none), and its colour.
    pub outline_width: f32,
    pub outline_tone: Tone,
    pub outline_color: String,
    /// A shadow of the whole widget: soft or hard, its offset, blur,
    /// opacity and colour.
    pub shadow: ShadowKind,
    pub shadow_x: f32,
    pub shadow_y: f32,
    pub shadow_blur: f32,
    pub shadow_opacity: f32,
    pub shadow_tone: Tone,
    pub shadow_color: String,
    /// A header line above the content (empty = none), its size, and a
    /// rule under it.
    pub header: String,
    pub header_size: f32,
    pub header_rule: bool,
    /// A frame around the widget, its colour (tape) and the tape's angle.
    pub chrome: Chrome,
    pub chrome_tone: Tone,
    pub chrome_color: String,
    pub tape_angle: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            tone: Tone::Auto,
            accent: Tone::Accent,
            custom_color: String::new(),
            custom_accent: String::new(),
            font: FontRole::Widgets,
            font_family: String::new(),
            effect: Effect::None,
            effect_strength: ranges::EFFECT_STRENGTH_DEFAULT,
            align: Align::Auto,
            plate: Plate::None,
            plate_opacity: ranges::PLATE_OPACITY_DEFAULT,
            plate_radius: ranges::PLATE_RADIUS_DEFAULT_PX,
            plate_padding: ranges::PLATE_PADDING_DEFAULT_PX,
            plate_shape: PlateShape::Rect,
            plate_lobes: style::LOBES_DEFAULT,
            plate_depth: style::DEPTH_DEFAULT,
            plate_skew: style::SKEW_DEFAULT_DEG,
            plate_chamfer: style::CHAMFER_DEFAULT_PX,
            outline_width: 0.0,
            outline_tone: Tone::Auto,
            outline_color: String::new(),
            shadow: ShadowKind::None,
            shadow_x: style::SHADOW_X_DEFAULT_PX,
            shadow_y: style::SHADOW_Y_DEFAULT_PX,
            shadow_blur: style::SHADOW_BLUR_DEFAULT_PX,
            shadow_opacity: style::SHADOW_OPACITY_DEFAULT,
            shadow_tone: Tone::Auto,
            shadow_color: String::new(),
            header: String::new(),
            header_size: style::HEADER_SIZE_DEFAULT_PX,
            header_rule: true,
            chrome: Chrome::None,
            chrome_tone: Tone::Accent,
            chrome_color: String::new(),
            tape_angle: style::TAPE_ANGLE_DEFAULT_DEG,
        }
    }
}

impl Look {
    pub fn effect_strength(&self) -> f32 {
        self.effect_strength.clamp(ranges::EFFECT_STRENGTH.0, ranges::EFFECT_STRENGTH.1)
    }

    pub fn plate_opacity(&self) -> f32 {
        self.plate_opacity.clamp(ranges::PLATE_OPACITY.0, ranges::PLATE_OPACITY.1)
    }

    pub fn plate_radius(&self) -> f32 {
        self.plate_radius.clamp(ranges::PLATE_RADIUS_PX.0, ranges::PLATE_RADIUS_PX.1)
    }

    pub fn plate_padding(&self) -> f32 {
        self.plate_padding.clamp(ranges::PLATE_PADDING_PX.0, ranges::PLATE_PADDING_PX.1)
    }

    pub fn outline_width(&self) -> f32 {
        style::OUTLINE_PX.clamp(self.outline_width, 0.0)
    }

    pub fn shadow_offset(&self) -> (f32, f32) {
        (style::SHADOW_OFFSET_PX.clamp(self.shadow_x, style::SHADOW_X_DEFAULT_PX), style::SHADOW_OFFSET_PX.clamp(self.shadow_y, style::SHADOW_Y_DEFAULT_PX))
    }

    pub fn shadow_blur(&self) -> f32 {
        style::SHADOW_BLUR_PX.clamp(self.shadow_blur, style::SHADOW_BLUR_DEFAULT_PX)
    }

    pub fn shadow_opacity(&self) -> f32 {
        style::SHADOW_OPACITY.clamp(self.shadow_opacity, style::SHADOW_OPACITY_DEFAULT)
    }

    pub fn header_size(&self) -> f32 {
        style::HEADER_SIZE_PX.clamp(self.header_size, style::HEADER_SIZE_DEFAULT_PX)
    }

    pub fn plate_depth(&self) -> f32 {
        style::DEPTH.clamp(self.plate_depth, style::DEPTH_DEFAULT)
    }

    pub fn plate_skew(&self) -> f32 {
        style::SKEW_DEG.clamp(self.plate_skew, style::SKEW_DEFAULT_DEG)
    }

    pub fn plate_chamfer(&self) -> f32 {
        style::CHAMFER_PX.clamp(self.plate_chamfer, style::CHAMFER_DEFAULT_PX)
    }

    pub fn tape_angle(&self) -> f32 {
        style::TAPE_ANGLE_DEG.clamp(self.tape_angle, style::TAPE_ANGLE_DEFAULT_DEG)
    }

    /// Something is drawn around or behind the content: a plate, an
    /// outline or a chrome (the automatic ink then reads against the
    /// plate).
    pub fn framed(&self) -> bool {
        self.plate != Plate::None || self.chrome != Chrome::None
    }
}

/// Language-dependent text of a widget: digits, calendar and the language
/// names and words are written in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextOptions {
    pub numerals: Numerals,
    pub calendar: Calendar,
    /// A language code (`en`, `ar`, …) for day and month names and words;
    /// empty = the interface language (or Studio's date language).
    pub language: String,
}

impl Default for TextOptions {
    fn default() -> Self {
        Self { numerals: Numerals::Auto, calendar: Calendar::Gregorian, language: String::new() }
    }
}

/// Clock layouts. The first is the classic clock that predates desktop
/// widgets (with its glow, date pill and audio ring).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClockFace {
    /// Classic clock: the hour over the minute as huge stacked digits in
    /// two tones. The removed `arabic` and `stacked` spellings read as
    /// Classic, so an older config still loads.
    #[default]
    #[serde(alias = "arabic", alias = "stacked")]
    Classic,
    /// Stacked digits: the hours over the minutes as huge woven digits
    /// with no colon and no date, on the widget's plate. Removed layouts
    /// and older spellings read as Headline, so an older config still
    /// loads.
    #[serde(
        alias = "word",
        alias = "split-flap",
        alias = "nixie",
        alias = "binary",
        alias = "minimal",
        alias = "ring",
        alias = "shape",
        alias = "dot-matrix",
        alias = "pixel",
        alias = "boxes",
        alias = "hud",
        alias = "superscript",
        alias = "day-block",
        alias = "greeting",
        alias = "day-numeral",
        alias = "stack",
        alias = "template"
    )]
    Headline,
    /// A dial with hands: hour marks (dots, ticks or numbers), optional
    /// seconds, the date under it (or in Material 3 Expressive pills with
    /// the weather). The removed `orbit` and `numerals` spellings read as
    /// Analog, so an older config still loads.
    #[serde(alias = "orbit", alias = "numerals")]
    Analog,
}

impl ClockFace {
    pub const ALL: [ClockFace; 3] = [Self::Classic, Self::Headline, Self::Analog];

    /// The classic clock's own faces (drawn by its dedicated planes).
    pub fn legacy_style(self) -> Option<ClockStyle> {
        match self {
            ClockFace::Classic => Some(ClockStyle::Classic),
            _ => None,
        }
    }

    /// This face draws its own complete shape (a dial), so a container
    /// plate, outline or chrome drawn around the whole widget only
    /// duplicates it: frame settings don't apply.
    pub fn own_face(self) -> bool {
        matches!(self, ClockFace::Analog)
    }

    pub fn from_legacy_style(s: ClockStyle) -> Self {
        match s {
            ClockStyle::Classic => ClockFace::Classic,
        }
    }

    /// Stable id, as in TOML.
    pub fn id(self) -> &'static str {
        match self {
            ClockFace::Classic => "classic",
            ClockFace::Headline => "headline",
            ClockFace::Analog => "analog",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClockWidget {
    pub face: ClockFace,
    pub look: Look,
    /// Seconds (faces that show them; only that small plane redraws each
    /// second, and only while the desktop is visible).
    pub seconds: bool,
    /// The date line (and, for the classic face, the date pill).
    pub date: bool,
    /// Current weather where the face has room for it (needs the weather
    /// plugin and a location).
    pub weather: bool,
    /// Classic face: the audio ring around the clock.
    pub audio_ring: bool,
    /// Analog face: the hour numbers around the dial.
    pub dial_numbers: bool,
    /// Digits, calendar and language.
    pub locale: TextOptions,
    /// The analog face: the dial and the hands.
    pub analog: AnalogOptions,
    /// The stacked faces' own shape and sizes.
    pub face_options: FaceOptions,
}

impl Default for ClockWidget {
    fn default() -> Self {
        Self {
            face: ClockFace::Headline,
            look: Look::default(),
            seconds: false,
            date: true,
            weather: true,
            audio_ring: false,
            dial_numbers: true,
            locale: TextOptions::default(),
            analog: AnalogOptions::default(),
            face_options: FaceOptions::default(),
        }
    }
}

impl ClockWidget {
    /// Only the analog clock's pill row displays the optional weather
    /// caption.
    pub fn shows_weather(&self) -> bool {
        self.weather && self.face == ClockFace::Analog && self.analog.date_style == DateStyle::Pill
    }

    /// A new clock with `face`.
    pub fn with_face(face: ClockFace) -> Self {
        Self { face, ..Self::default() }
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DialMarks {
    None,
    /// A dot at every hour.
    Dots,
    /// Hour ticks (numbers at the quarters with "hour numbers" on).
    #[default]
    Ticks,
    /// The twelve hour numbers.
    Numbers,
}

/// Analog hand shapes.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HandStyle {
    /// A rounded line.
    #[default]
    Classic,
    /// A wide filled blade.
    Fill,
    /// A blade drawn as an outline.
    Hollow,
}

/// How the analog clock shows the seconds.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SecondsStyle {
    #[default]
    Hand,
    /// A dot running round the rim.
    Dot,
}

/// How the analog clock writes the date.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DateStyle {
    /// A line under the dial.
    #[default]
    Under,
    /// The day in a round bubble on the dial.
    Bubble,
    /// The day in a small box on the dial.
    Box,
    /// Material 3 Expressive pills under the dial: the date, and the
    /// weather beside it when it is on and known.
    Pill,
}

/// The analog face's dial and hands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalogOptions {
    /// The dial's outline (a scalloped cookie, a flower, …).
    pub dial: PlateShape,
    /// The dial filled with the tonal container colour (else only its rim).
    pub dial_fill: bool,
    pub marks: DialMarks,
    pub hour_hand: HandStyle,
    /// Width of the minute hand (and the hour hand with it), reference px.
    pub hand_width: f32,
    pub seconds_style: SecondsStyle,
    pub date_style: DateStyle,
    /// Turns the dial's shape, degrees.
    pub dial_turn: f32,
    /// The minute hand in the accent colour (Material 3 Expressive's
    /// two-tone hands: the hour in the strong ink, the minute lighter).
    pub two_tone_hands: bool,
}

impl Default for AnalogOptions {
    fn default() -> Self {
        Self {
            dial: PlateShape::Circle,
            dial_fill: false,
            marks: DialMarks::Ticks,
            hour_hand: HandStyle::Classic,
            hand_width: ranges::HAND_WIDTH_DEFAULT_PX,
            seconds_style: SecondsStyle::Hand,
            date_style: DateStyle::Under,
            dial_turn: 0.0,
            two_tone_hands: false,
        }
    }
}

impl AnalogOptions {
    pub fn hand_width(&self) -> f32 {
        self.hand_width.clamp(ranges::HAND_WIDTH_PX.0, ranges::HAND_WIDTH_PX.1)
    }

    /// The dial's turn, clamped to a full turn either way.
    pub fn dial_turn(&self) -> f32 {
        self.dial_turn.clamp(ranges::ANGLE_DEG.0, ranges::ANGLE_DEG.1)
    }
}

/// The stacked faces' own shapes and sizes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FaceOptions {
    /// Stacked-digits faces (Classic, Headline): the time in one row
    /// (hours, an accent colon, minutes) instead of hours over
    /// minutes. Older configs omit it and stay vertical.
    pub horizontal: bool,
    /// Stacked-digits faces: how rounded the digits' corners are
    /// (the face's `ROND` axis, see [`ranges::ROUNDED`]).
    pub rounded: f32,
}

impl Default for FaceOptions {
    fn default() -> Self {
        Self { horizontal: false, rounded: ranges::ROUNDED_DEFAULT }
    }
}

impl FaceOptions {
    /// The stacked digits' roundness, clamped to the axis range.
    pub fn rounded(&self) -> f32 {
        self.rounded.clamp(ranges::ROUNDED.0, ranges::ROUNDED.1)
    }
}

/// The middle of the display, as a fraction.
const HALF: f32 = 0.5;

impl DesktopWidgetsConfig {
    /// A new id for a widget of `kind` (`clock-3`): one more than the
    /// largest number in use.
    pub fn next_id(&self, kind: &str) -> String {
        let n = self.items.iter().filter_map(|w| w.id.strip_prefix(kind)?.strip_prefix('-')?.parse::<u32>().ok()).max().unwrap_or(0);
        format!("{kind}-{}", n + 1)
    }

    /// Adds `widget` (fresh id, at the top) unless the list is full;
    /// returns its id.
    pub fn add(&mut self, mut widget: DesktopWidget) -> Option<String> {
        if self.items.len() >= ranges::MAX_WIDGETS {
            return None;
        }
        widget.id = self.next_id(widget.kind.id());
        let id = widget.id.clone();
        self.items.push(widget);
        Some(id)
    }

    /// Adds a widget the user just created: when it asks for the centre
    /// and something already sits there, on the first free anchor
    /// ([`FREE_ANCHORS`]) rather than on top of it.
    pub fn add_new(&mut self, mut widget: DesktopWidget) -> Option<String> {
        let centred = widget.place.anchor == Anchor::Center && widget.place.x == 0.0 && widget.place.y == 0.0;
        let card = matches!(widget.kind, WidgetKind::Card(_));
        if centred && !card {
            let taken: Vec<Anchor> = self.items.iter().filter(|w| w.enabled && !matches!(w.kind, WidgetKind::Card(_))).map(|w| w.place.anchor).collect();
            if taken.contains(&Anchor::Center)
                && let Some(free) = FREE_ANCHORS.into_iter().find(|a| !taken.contains(a))
            {
                widget.place.anchor = free;
                (widget.place.x, widget.place.y) = free.inset();
            }
        }
        self.add(widget)
    }

    /// Ids of widgets that repeat an earlier one exactly (same kind and
    /// settings), in list order: what "Remove duplicates" takes away.
    pub fn duplicates(&self) -> Vec<String> {
        self.items.iter().enumerate().filter(|(i, w)| self.items[..*i].iter().any(|e| e.kind == w.kind)).map(|(_, w)| w.id.clone()).collect()
    }

    /// Removes every widget that repeats an earlier one exactly; returns
    /// how many went.
    pub fn remove_duplicates(&mut self) -> usize {
        let gone = self.duplicates();
        self.items.retain(|w| !gone.contains(&w.id));
        gone.len()
    }

    /// The first widget with exactly this kind and settings.
    pub fn find_same(&self, kind: &WidgetKind) -> Option<&DesktopWidget> {
        self.items.iter().find(|w| &w.kind == kind)
    }

    pub fn get(&self, id: &str) -> Option<&DesktopWidget> {
        self.items.iter().find(|w| w.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut DesktopWidget> {
        self.items.iter_mut().find(|w| w.id == id)
    }

    /// Enabled widgets the wallpaper renderer paints (no cards), capped at
    /// [`ranges::MAX_WIDGETS`]. The classic clock face is excluded (it
    /// has its own planes, see [`Self::classic_clock`]).
    pub fn painted(&self) -> impl Iterator<Item = &DesktopWidget> {
        self.items
            .iter()
            .take(ranges::MAX_WIDGETS)
            .filter(|w| w.enabled && w.kind.on_wallpaper_plane() && !matches!(&w.kind, WidgetKind::Clock(c) if c.face.legacy_style().is_some()))
    }

    /// The classic clock: the first enabled clock with the classic face.
    pub fn classic_clock(&self) -> Option<(&DesktopWidget, &ClockWidget)> {
        self.items.iter().filter(|w| w.enabled).find_map(|w| match &w.kind {
            WidgetKind::Clock(c) if c.face.legacy_style().is_some() => Some((w, c)),
            _ => None,
        })
    }

    /// Repairs hand edits: unique, non-empty ids, and the removed
    /// built-in cards become the surviving painted widgets where they sat.
    pub fn normalize(&mut self) {
        for item in &mut self.items {
            if let WidgetKind::Card(c) = &item.kind {
                item.kind = match c.card.as_str() {
                    "now-playing" | "wave" | "framed-bars" | "mirrored-bars" => WidgetKind::Media(MediaWidget::default()),
                    "calendar" => WidgetKind::Date(DateWidget::default()),
                    _ => continue,
                };
            }
        }
        let mut seen = std::collections::HashSet::new();
        for i in 0..self.items.len() {
            let id = self.items[i].id.trim().to_string();
            if id.is_empty() || !seen.insert(id.clone()) {
                let kind = self.items[i].kind.id();
                let mut n = i + 1;
                let fresh = loop {
                    let c = format!("{kind}-{n}");
                    if !seen.contains(&c) && !self.items.iter().any(|w| w.id == c) {
                        break c;
                    }
                    n += 1;
                };
                seen.insert(fresh.clone());
                self.items[i].id = fresh;
            } else {
                self.items[i].id = id;
            }
        }
    }
}

/// Position / scale differences below this are rounding, not edits.
const SYNC_EPSILON: f32 = 1e-5;

/// Id of the migrated classic clock.
pub const CLASSIC_CLOCK_ID: &str = "depth-clock";

/// Moves the `[wallpaper]` classic clock into `[desktop.widgets]` as the
/// first clock widget (once; disabled when the clock was off, so it can be
/// switched back on in the gallery). Returns whether anything changed.
pub fn migrate_classic_clock(cfg: &mut ShellConfig) -> bool {
    let w = &mut cfg.desktop.widgets;
    if w.migrated {
        return false;
    }
    w.migrated = true;
    let wp = &cfg.wallpaper;
    let clock = DesktopWidget {
        id: CLASSIC_CLOCK_ID.into(),
        enabled: wp.desktop_clock,
        place: Placement {
            anchor: Anchor::Center,
            x: wp.clock_x.clamp(0.0, 1.0) - 0.5,
            y: wp.clock_y.clamp(0.0, 1.0) - 0.5,
            scale: wp.clock_scale,
            ..Placement::default()
        },
        kind: WidgetKind::Clock(ClockWidget {
            date: wp.show_date,
            weather: wp.show_weather,
            audio_ring: wp.audio_ring,
            ..ClockWidget::with_face(ClockFace::from_legacy_style(wp.clock_style))
        }),
    };
    if !w.items.iter().any(|i| i.id == CLASSIC_CLOCK_ID) {
        w.items.insert(0, clock);
    }
    true
}

/// Brings a list written before [`WIDGETS_VERSION`] 1 forward: digits the
/// old way (the language never chose them; the removed Eastern Arabic
/// choice now reads as Western), and the display face as the widgets font
/// (Typography → Desktop widgets falls back to it, so nothing changes
/// until a widgets font is chosen). Returns whether anything changed.
pub fn upgrade(w: &mut DesktopWidgetsConfig) -> bool {
    if w.version >= WIDGETS_VERSION {
        return false;
    }
    for item in &mut w.items {
        if let WidgetKind::Clock(c) = &mut item.kind {
            c.locale.numerals = Numerals::Western;
        }
        if let Some(look) = item.kind.look_mut()
            && look.font == FontRole::Display
        {
            look.font = FontRole::Widgets;
        }
    }
    w.version = WIDGETS_VERSION;
    true
}

/// Everything a loaded config needs: the classic clock moved in (once),
/// widget ids repaired and the old `[wallpaper]` keys brought in step.
/// Run by [`crate::ConfigStore`] on every load; returns whether anything
/// changed.
pub fn migrate(cfg: &mut ShellConfig) -> bool {
    let moved = migrate_classic_clock(cfg);
    let before = cfg.desktop.widgets.items.iter().map(|w| w.id.clone()).collect::<Vec<_>>();
    cfg.desktop.widgets.normalize();
    let renamed = cfg.desktop.widgets.items.iter().map(|w| &w.id).ne(before.iter());
    sync_classic_clock(cfg) | moved | renamed
}

/// Writes the classic clock widget back into the `[wallpaper]` keys its
/// renderer (and older tools) read. No-op before migration. Returns
/// whether anything changed.
pub fn sync_classic_clock(cfg: &mut ShellConfig) -> bool {
    if !cfg.desktop.widgets.migrated {
        return false;
    }
    let before = cfg.wallpaper.clone();
    let wp = &mut cfg.wallpaper;
    match cfg.desktop.widgets.classic_clock() {
        Some((w, c)) => {
            let (fx, fy) = w.place.anchor.fraction();
            wp.desktop_clock = true;
            wp.clock_style = c.face.legacy_style().unwrap_or_default();
            // Rounding noise (0.5 + (0.32 − 0.5)) is not a change.
            let set = |v: &mut f32, to: f32| {
                if (*v - to).abs() > SYNC_EPSILON {
                    *v = to;
                }
            };
            set(&mut wp.clock_x, (fx + w.place.x).clamp(0.0, 1.0));
            set(&mut wp.clock_y, (fy + w.place.y).clamp(0.0, 1.0));
            set(&mut wp.clock_scale, w.place.scale);
            wp.show_date = c.date;
            wp.show_weather = c.weather;
            wp.audio_ring = c.audio_ring;
        }
        None => wp.desktop_clock = false,
    }
    *wp != before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_round_trip_through_toml() {
        let mut cfg = DesktopWidgetsConfig::default();
        cfg.add(DesktopWidget { kind: WidgetKind::Clock(ClockWidget { face: ClockFace::Headline, ..Default::default() }), ..Default::default() });
        cfg.add(DesktopWidget { kind: WidgetKind::Stats(StatsWidget::default()), place: Placement { anchor: Anchor::TopRight, x: -0.02, ..Default::default() }, ..Default::default() });
        cfg.add(DesktopWidget { kind: WidgetKind::Weather(WeatherWidget::default()), ..Default::default() });
        cfg.add(DesktopWidget { kind: WidgetKind::Media(MediaWidget::default()), ..Default::default() });
        cfg.add(DesktopWidget { kind: WidgetKind::Card(CardWidget { card: "plugin:demo/card".into(), ..Default::default() }), ..Default::default() });
        let text = toml::to_string(&cfg).unwrap();
        assert!(text.contains("face = \"headline\""), "{text}");
        let back: DesktopWidgetsConfig = toml::from_str(&text).unwrap();
        assert_eq!(back, cfg);
        assert_eq!(cfg.items.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["clock-1", "stats-1", "weather-1", "media-1", "card-1"]);
    }

    #[test]
    fn hand_written_widgets_fill_in_defaults() {
        let w: DesktopWidgetsConfig = toml::from_str("[[items]]\nkind = \"clock\"\nface = \"analog\"\n[items.place]\nanchor = \"bottom-left\"\n\n[[items]]\nkind = \"stats\"\n").unwrap();
        let WidgetKind::Clock(c) = &w.items[0].kind else { panic!() };
        assert_eq!(c.face, ClockFace::Analog);
        let row: ClockWidget = toml::from_str("face = \"headline\"\n[face_options]\nhorizontal = true\n").unwrap();
        assert!(row.face_options.horizontal, "the stacked faces' horizontal row loads");
        let written = toml::to_string(&row).unwrap();
        let back: ClockWidget = toml::from_str(&written).unwrap();
        assert_eq!(back, row, "the horizontal choice round-trips:\n{written}");
        assert!(w.items[0].enabled && w.items[0].place.anchor == Anchor::BottomLeft && w.items[0].place.scale == 1.0);
        assert!(matches!(&w.items[1].kind, WidgetKind::Stats(_)));
    }

    #[test]
    fn removed_kinds_and_faces_load_as_their_kept_replacements() {
        let w: DesktopWidgetsConfig = toml::from_str(concat!(
            "[[items]]\nid = \"a\"\nkind = \"monitor\"\nrows = [\"cpu\"]\n",
            "[[items]]\nid = \"b\"\nkind = \"progress\"\nperiod = \"week\"\nstyle = \"bar\"\n",
            "[[items]]\nid = \"c\"\nkind = \"visualizer\"\nshape = \"radial\"\n",
            "[[items]]\nid = \"d\"\nkind = \"todo\"\nrows = 3\n",
            "[[items]]\nid = \"e\"\nkind = \"pomodoro\"\n",
            "[[items]]\nid = \"f\"\nkind = \"profile\"\n",
            "[[items]]\nid = \"g\"\nkind = \"clock\"\nface = \"day-block\"\n",
            "[[items]]\nid = \"h\"\nkind = \"clock\"\nface = \"numerals\"\n",
            "[[items]]\nid = \"i\"\nkind = \"clock\"\nface = \"pixel\"\n",
            "[[items]]\nid = \"j\"\nkind = \"card\"\ncard = \"wave\"\n",
            "[[items]]\nid = \"k\"\nkind = \"weather\"\nlayout = \"thermometer\"\n",
            "[[items]]\nid = \"l\"\nkind = \"date\"\nlayout = \"ticket\"\n",
            "[[items]]\nid = \"m\"\nkind = \"media\"\nlayout = \"lyrics\"\n",
        ))
        .unwrap();
        assert!(matches!(&w.items[0].kind, WidgetKind::Stats(_)), "monitor -> stats");
        assert!(matches!(&w.items[1].kind, WidgetKind::Clock(c) if c.face == ClockFace::Headline), "progress -> headline");
        assert!(matches!(&w.items[2].kind, WidgetKind::Media(_)), "visualizer -> media");
        assert!(matches!(&w.items[3].kind, WidgetKind::Date(_)), "todo -> date");
        assert!(matches!(&w.items[4].kind, WidgetKind::Countdown(_)), "pomodoro -> countdown");
        assert!(matches!(&w.items[5].kind, WidgetKind::Clock(_)), "profile -> clock");
        assert!(matches!(&w.items[6].kind, WidgetKind::Clock(c) if c.face == ClockFace::Headline));
        assert!(matches!(&w.items[7].kind, WidgetKind::Clock(c) if c.face == ClockFace::Analog), "numerals -> analog");
        assert!(matches!(&w.items[8].kind, WidgetKind::Clock(c) if c.face == ClockFace::Headline), "pixel -> headline");
        assert!(matches!(&w.items[9].kind, WidgetKind::Card(_)));
        assert!(matches!(&w.items[10].kind, WidgetKind::Weather(x) if x.layout == WeatherLayout::Hero));
        assert!(matches!(&w.items[11].kind, WidgetKind::Date(x) if x.layout == DateLayout::Month));
        assert!(matches!(&w.items[12].kind, WidgetKind::Media(x) if x.layout == MediaLayout::Vinyl));
        let mut w = w;
        w.normalize();
        assert!(matches!(&w.items[9].kind, WidgetKind::Media(_)), "wave card -> player card");
        let text = toml::to_string(&w).unwrap();
        for gone in ["\"monitor\"", "\"day-block\"", "\"pixel\"", "\"profile\"", "face = \"numerals\"", "layout = \"thermometer\"", "layout = \"ticket\"", "layout = \"lyrics\""] {
            assert!(!text.contains(gone), "{gone} in:\n{text}");
        }
    }

    #[test]
    fn removed_card_kinds_become_painted_widgets() {
        let mut w: DesktopWidgetsConfig = toml::from_str(concat!(
            "[[items]]\nid = \"a\"\nkind = \"card\"\ncard = \"now-playing\"\n",
            "[[items]]\nid = \"b\"\nkind = \"card\"\ncard = \"calendar\"\n",
        ))
        .unwrap();
        w.normalize();
        assert!(matches!(&w.items[0].kind, WidgetKind::Media(_)));
        assert!(matches!(&w.items[1].kind, WidgetKind::Date(_)));
    }

    #[test]
    fn dial_turn_and_roundness_clamp_to_their_ranges() {
        assert_eq!(AnalogOptions { dial_turn: 720.0, ..AnalogOptions::default() }.dial_turn(), ranges::ANGLE_DEG.1);
        assert_eq!(AnalogOptions { dial_turn: -720.0, ..AnalogOptions::default() }.dial_turn(), ranges::ANGLE_DEG.0);
        assert_eq!(AnalogOptions { dial_turn: 45.0, ..AnalogOptions::default() }.dial_turn(), 45.0);
        assert_eq!(FaceOptions { rounded: -5.0, ..FaceOptions::default() }.rounded(), ranges::ROUNDED.0);
        assert_eq!(FaceOptions { rounded: 145.0, ..FaceOptions::default() }.rounded(), ranges::ROUNDED.1);
        assert_eq!(FaceOptions::default().rounded(), ranges::ROUNDED_DEFAULT);
    }

    #[test]
    fn classic_clock_moves_in_as_the_first_clock() {
        let mut cfg: ShellConfig = toml::from_str("[wallpaper]\nclock_style = \"classic\"\nclock_x = 0.25\nclock_y = 0.7\nclock_scale = 1.5\nshow_weather = false\n").unwrap();
        assert!(migrate(&mut cfg));
        assert!(!migrate(&mut cfg), "once");
        assert!(cfg.desktop.widgets.migrated);
        let first = &cfg.desktop.widgets.items[0];
        assert_eq!(first.id, CLASSIC_CLOCK_ID);
        assert!(first.enabled);
        let WidgetKind::Clock(c) = &first.kind else { panic!() };
        assert_eq!(c.face, ClockFace::Classic);
        assert!(c.date && !c.weather && c.audio_ring);
        assert!((first.place.x + 0.25).abs() < 1e-6 && (first.place.y - 0.2).abs() < 1e-6 && first.place.scale == 1.5);
        let (x, y) = first.place.origin((100.0, 100.0), (0.0, 0.0));
        assert!((x - 25.0).abs() < 1e-4 && (y - 70.0).abs() < 1e-4);
        cfg.desktop.widgets.items[0].place.x = 0.1;
        assert!(sync_classic_clock(&mut cfg));
        assert!((cfg.wallpaper.clock_x - 0.6).abs() < 1e-6);
        cfg.desktop.widgets.items[0].enabled = false;
        sync_classic_clock(&mut cfg);
        assert!(!cfg.wallpaper.desktop_clock, "no enabled classic clock");
        let mut off: ShellConfig = toml::from_str("[wallpaper]\ndesktop_clock = false\n").unwrap();
        migrate(&mut off);
        assert_eq!(off.desktop.widgets.items.len(), 1);
        assert!(!off.desktop.widgets.items[0].enabled);
        assert!(!sync_classic_clock(&mut off), "still off");
        assert_eq!(off.desktop.widgets.painted().count(), 0, "new widgets are all off by default");
    }

    #[test]
    fn migration_keeps_existing_widgets_and_runs_once() {
        let mut cfg = ShellConfig::default();
        cfg.desktop.widgets.add(DesktopWidget { kind: WidgetKind::Weather(WeatherWidget::default()), ..Default::default() });
        assert!(migrate_classic_clock(&mut cfg));
        assert_eq!(cfg.desktop.widgets.items.len(), 2);
        assert_eq!(cfg.desktop.widgets.items[0].id, CLASSIC_CLOCK_ID);
        assert!(!migrate_classic_clock(&mut cfg));
        assert_eq!(cfg.desktop.widgets.items.len(), 2);
        assert_eq!(cfg.desktop.widgets.painted().map(|w| w.kind.id()).collect::<Vec<_>>(), ["weather"]);
        assert_eq!(cfg.desktop.widgets.classic_clock().map(|(w, _)| w.id.as_str()), Some(CLASSIC_CLOCK_ID));
    }

    #[test]
    fn placement_anchors_and_drag_offsets() {
        let p = Placement { anchor: Anchor::BottomRight, x: -0.1, y: -0.1, ..Default::default() };
        let (x, y) = p.origin((1000.0, 500.0), (200.0, 100.0));
        assert_eq!((x, y), (700.0, 350.0));
        let back = p.offset_for((1000.0, 500.0), (200.0, 100.0), (x, y));
        assert!((back.0 + 0.1).abs() < 1e-6 && (back.1 + 0.1).abs() < 1e-6);
        let c = Placement::default();
        assert_eq!(c.origin((1000.0, 500.0), (200.0, 100.0)), (400.0, 200.0), "centred");
        assert!(c.shows_on(&["DP-1"]));
        let only = Placement { displays: vec!["HDMI-A-1".into()], ..Default::default() };
        assert!(!only.shows_on(&["DP-1", "Dell U2720Q"]) && only.shows_on(&["hdmi-a-1"]));
    }

    #[test]
    fn placement_keeps_the_box_on_screen_and_clear_of_the_bar() {
        let bar = Insets { top: 40.0, ..Default::default() };
        let up = Placement { anchor: Anchor::Top, y: -0.2, ..Default::default() };
        for (out, size) in [((1920.0, 1080.0), (400.0, 200.0)), ((3840.0, 2160.0), (800.0, 400.0))] {
            let (x, y) = up.origin_in(out, size, bar.scaled(out.1 / 1080.0));
            assert!((y - 40.0 * out.1 / 1080.0).abs() < 1e-3, "{out:?}: {y}");
            assert!(x >= 0.0 && x + size.0 <= out.0);
        }
        for anchor in Anchor::ALL {
            for (dx, dy) in [(-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (0.0, 0.0)] {
                let p = Placement { anchor, x: dx, y: dy, ..Default::default() };
                let (x, y) = p.origin_in((1920.0, 1080.0), (300.0, 120.0), bar);
                assert!(x >= 0.0 && x + 300.0 <= 1920.0 && y >= 40.0 && y + 120.0 <= 1080.0, "{anchor:?} {dx},{dy}: {x},{y}");
            }
        }
        let (_, y) = Placement::default().origin_in((100.0, 100.0), (10.0, 140.0), bar);
        assert!((y - (40.0 + (60.0 - 140.0) / 2.0)).abs() < 1e-4);
        let p = Placement { anchor: Anchor::TopLeft, ..Default::default() };
        let off = p.offset_for((1000.0, 500.0), (200.0, 100.0), (-50.0, 450.0));
        assert_eq!(Placement { x: off.0, y: off.1, ..p }.origin((1000.0, 500.0), (200.0, 100.0)), (0.0, 400.0));
    }

    #[test]
    fn new_widgets_avoid_a_taken_centre() {
        let mut ws = DesktopWidgetsConfig::default();
        let clock = || DesktopWidget { kind: WidgetKind::Clock(ClockWidget::default()), ..DesktopWidget::default() };
        let first = ws.add_new(clock()).unwrap();
        let first = ws.get(&first).unwrap();
        assert_eq!(first.place.anchor, Anchor::Center);
        let second = ws.add_new(DesktopWidget { kind: WidgetKind::Weather(WeatherWidget::default()), ..DesktopWidget::default() }).unwrap();
        let second = ws.get(&second).unwrap();
        assert_eq!(second.place.anchor, FREE_ANCHORS[0], "the centre is taken: the first free corner");
        assert_eq!((second.place.x, second.place.y), FREE_ANCHORS[0].inset());
    }

    #[test]
    fn a_countdown_saved_before_tiles_still_counts_to_its_date() {
        let old: CountdownWidget = toml::from_str("title = \"Holiday\"\ndate = \"2026-12-25\"\n").unwrap();
        assert_eq!(old.measures(), [CountdownMeasure::Date]);
        assert!(old.shows_date());
        assert_eq!(old.badge_shape, PlateShape::Cookie);
        let tiles = CountdownWidget { tiles: vec![CountdownMeasure::Minutes, CountdownMeasure::Week, CountdownMeasure::Month, CountdownMeasure::Year], badge_shape: PlateShape::Flower, ..Default::default() };
        let text = toml::to_string(&tiles).unwrap();
        assert!(text.contains("\"minutes\"") && text.contains("\"year\"") && text.contains("\"flower\""), "{text}");
        assert_eq!(toml::from_str::<CountdownWidget>(&text).unwrap(), tiles);
        let repeated = CountdownWidget { tiles: vec![CountdownMeasure::Week, CountdownMeasure::Week], ..Default::default() };
        assert_eq!(repeated.measures(), [CountdownMeasure::Week]);
        let mut picked = vec![CountdownMeasure::Year];
        CountdownMeasure::Minutes.toggle_in(&mut picked);
        assert_eq!(picked, [CountdownMeasure::Minutes, CountdownMeasure::Year]);
    }

    #[test]
    fn duplicates_are_exact_repeats_and_go_in_one_step() {
        let mut ws = DesktopWidgetsConfig::default();
        let clock = || DesktopWidget { kind: WidgetKind::Clock(ClockWidget::default()), ..DesktopWidget::default() };
        let a = ws.add(clock()).unwrap();
        let b = ws.add(clock()).unwrap();
        let c = ws.add(DesktopWidget { kind: WidgetKind::Weather(WeatherWidget::default()), ..DesktopWidget::default() }).unwrap();
        let d = ws.add(clock()).unwrap();
        assert_eq!(ws.duplicates(), vec![b.clone(), d.clone()]);
        assert_eq!(ws.remove_duplicates(), 2);
        assert_eq!(ws.items.iter().map(|w| w.id.clone()).collect::<Vec<_>>(), vec![a, c], "the first of each stays");
        assert!(ws.duplicates().is_empty());
    }

    #[test]
    fn world_clock_max_cities_defaults_and_clamps() {
        let old: DesktopWidget = toml::from_str("id = \"wc-1\"\nkind = \"world-clock\"\ncities = [\"Tokyo\"]\n").expect("an old world clock parses");
        let WidgetKind::WorldClock(w) = &old.kind else { panic!("a world clock") };
        assert_eq!(w.cities, ["Tokyo"]);
        assert_eq!(w.max_cities(), ranges::WORLD_CLOCK_MAX_CITIES_DEFAULT as usize);
        for (given, shown) in [(0, 1), (2, 2), (4, 4), (8, 8), (99, 8)] {
            let w = WorldClockWidget { max_cities: given, ..WorldClockWidget::default() };
            assert_eq!(w.max_cities(), shown, "max_cities = {given}");
        }
        let saved = toml::to_string(&WorldClockWidget { max_cities: 2, ..WorldClockWidget::default() }).expect("it saves");
        let back: WorldClockWidget = toml::from_str(&saved).expect("and reads back");
        assert_eq!(back.max_cities(), 2);
    }

    #[test]
    fn the_tasks_card_reads_its_tab_rows_and_list_and_keeps_the_old_todo_spelling() {
        let old: DesktopWidgetsConfig = toml::from_str("[[items]]\nid = \"old\"\nkind = \"todo\"\n").unwrap();
        assert!(matches!(&old.items[0].kind, WidgetKind::Date(_)), "todo -> date, as before");
        let w: DesktopWidget = toml::from_str("id = \"tasks-1\"\nkind = \"tasks\"\nrows = 3\nlist = \"Work\"\nshow_completed = false\ntab = \"notes\"\n").expect("a tasks card parses");
        let WidgetKind::Tasks(t) = &w.kind else { panic!("a tasks card") };
        assert_eq!((t.rows(), t.list.as_str(), t.show_completed, t.tab), (3, "Work", false, TasksTab::Notes));
        assert_eq!(w.kind.id(), "tasks");
        assert_eq!(w.kind.plugin(), "todo");
        let plain: DesktopWidget = toml::from_str("id = \"tasks-2\"\nkind = \"tasks\"\n").unwrap();
        let WidgetKind::Tasks(t) = &plain.kind else { panic!("a tasks card") };
        assert_eq!((t.rows(), t.tab, t.show_completed), (6, TasksTab::Todo, true));
        assert_eq!(TasksWidget { rows: 99, ..Default::default() }.rows(), 10);
        assert_eq!(TasksWidget { rows: 0, ..Default::default() }.rows(), 1);
        let text = toml::to_string(&w).unwrap();
        assert!(text.contains("kind = \"tasks\"") && text.contains("tab = \"notes\""), "{text}");
        assert_eq!(toml::from_str::<DesktopWidget>(&text).unwrap(), w, "round-trips");
    }

    #[test]
    fn stats_tiles_dedupe_default_to_the_trio_and_round_trip() {
        assert_eq!(StatsWidget::default().measures(), [StatsMeasure::Cpu, StatsMeasure::Memory, StatsMeasure::Battery]);
        assert_eq!(StatsWidget::default().measures(), StatsMeasure::DEFAULT_TILES);
        assert_eq!(StatsWidget { tiles: Vec::new(), ..Default::default() }.measures(), StatsMeasure::DEFAULT_TILES.to_vec());
        assert_eq!(StatsWidget { tiles: vec![StatsMeasure::Battery, StatsMeasure::Battery, StatsMeasure::Cpu], ..Default::default() }.measures(), [StatsMeasure::Battery, StatsMeasure::Cpu]);
        let w: DesktopWidget = toml::from_str("id = \"stats-3\"\nkind = \"stats\"\ntiles = [\"gpu\", \"temperature\"]\n").expect("gpu and temperature tiles parse");
        let WidgetKind::Stats(s) = &w.kind else { panic!("a stats widget") };
        assert_eq!(s.measures(), [StatsMeasure::Gpu, StatsMeasure::Temperature]);
        let mut picked = vec![StatsMeasure::Battery];
        StatsMeasure::Cpu.toggle_in(&mut picked);
        assert_eq!(picked, [StatsMeasure::Cpu, StatsMeasure::Battery]);
        StatsMeasure::Cpu.toggle_in(&mut picked);
        assert_eq!(picked, [StatsMeasure::Battery]);
        let mut picked = vec![StatsMeasure::Temperature];
        StatsMeasure::Gpu.toggle_in(&mut picked);
        assert_eq!(picked, [StatsMeasure::Gpu, StatsMeasure::Temperature]);
        assert_eq!(w.kind.plugin(), "desktop-info");
    }
    #[test]
    fn every_weather_style_offers_at_least_one_real_control() {
        for layout in WeatherLayout::ALL {
            let c = layout.controls();
            let any = c.place || c.condition || c.details || c.high_low || c.precipitation || c.events || c.updated || c.animate || c.days.is_some();
            assert!(any, "{layout:?} would show an empty Content tab");
            assert_eq!(c.animate, layout.animates(), "{layout:?}: Animate is offered exactly when the card animates");
            if let Some((lo, hi)) = c.days {
                assert!(lo >= 1 && lo <= hi && hi <= ranges::WEATHER_DAYS.1, "{layout:?}: {lo}..{hi}");
            }
        }
        assert!(WeatherLayout::Hero.controls().days.is_none(), "the hero draws no day list");
        let old: DesktopWidget = toml::from_str("id = \"w\"\nkind = \"weather\"\nlayout = \"vertical-forecast-tower\"\n").expect("an old weather widget still parses");
        let WidgetKind::Weather(w) = &old.kind else { panic!("a weather widget") };
        assert_eq!(w.layout, WeatherLayout::VerticalForecastTower);
        assert!(w.location && w.condition && w.details && w.high_low && w.precipitation && w.events && w.updated && w.animate, "new switches default on");
    }

    #[test]
    fn productivity_switches_default_on_and_old_cards_still_load() {
        let p = ProductivityWidget::default();
        assert!(p.show_count && p.show_copy && p.show_phase && p.show_rounds && p.show_progress && p.animate && p.show_text && p.show_link && p.show_picker);
        assert_eq!((p.rows, p.color_format, p.display, p.progress), (ranges::PRODUCTIVITY_ROWS_DEFAULT, ColorFormat::Hex, PomodoroDisplay::Minutes, PomodoroProgress::Remaining));
        let old: DesktopWidget = toml::from_str("id = \"p\"\nkind = \"productivity\"\nlayout = \"focus-session\"\n").expect("an old productivity widget still parses");
        let WidgetKind::Productivity(w) = &old.kind else { panic!("a productivity widget") };
        assert_eq!(w.layout, ProductivityLayout::FocusSession);
        assert_eq!(w, &ProductivityWidget { layout: ProductivityLayout::FocusSession, ..p });
    }

}
