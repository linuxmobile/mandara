//! Settings of the desktop widget kinds added with the widget collection,
//! each a [`crate::desktop_widgets::WidgetKind`] variant with the shared
//! [`Look`] and, where it writes words or numbers, [`TextOptions`].

use serde::{Deserialize, Serialize};

use crate::desktop_widgets::{Look, PlateShape, TextOptions};

/// Bounds and defaults (reference px at a 1080 px tall display unless
/// noted).
pub mod ranges {
    /// Agenda rows.
    pub const AGENDA_ROWS: (u32, u32) = (1, 8);
    pub const AGENDA_ROWS_DEFAULT: u32 = 4;
    /// Sky widgets' size, reference px, and the sun arc's height (of its
    /// width).
    pub const SKY_SIZE_PX: (f32, f32) = (120.0, 900.0);
    pub const SKY_SIZE_DEFAULT_PX: f32 = 420.0;
    pub const ARC_HEIGHT: (f32, f32) = (0.15, 0.6);
    pub const ARC_HEIGHT_DEFAULT: f32 = 0.38;
    /// Hourly weather: hours shown.
    pub const HOURS: (u32, u32) = (4, 24);
    pub const HOURS_DEFAULT: u32 = 12;
    /// Weather disc diameter, reference px.
    pub const DISC_PX: (f32, f32) = (120.0, 480.0);
    pub const DISC_DEFAULT_PX: f32 = 220.0;
    /// Tile columns.
    pub const COLUMNS: (u32, u32) = (1, 8);
    pub const COLUMNS_DEFAULT: u32 = 4;
    pub const TOGGLE_COLUMNS_DEFAULT: u32 = 2;
    pub const PALETTE_COLUMNS_DEFAULT: u32 = 4;
    /// Sliders' length and thickness, reference px.
    pub const SLIDER_LENGTH_PX: (f32, f32) = (80.0, 600.0);
    pub const SLIDER_LENGTH_DEFAULT_PX: f32 = 180.0;
    pub const SLIDER_THICKNESS_PX: (f32, f32) = (12.0, 90.0);
    pub const SLIDER_THICKNESS_DEFAULT_PX: f32 = 44.0;
    /// Media widgets: the cover's size, the halftone dot pitch and the
    /// lyric lines. `GROOVES` stays for configs written while the record
    /// face showed them; no layout draws grooves now.
    pub const MEDIA_SIZE_PX: (f32, f32) = (80.0, 600.0);
    pub const MEDIA_SIZE_DEFAULT_PX: f32 = 220.0;
    pub const GROOVES: (u32, u32) = (0, 40);
    pub const GROOVES_DEFAULT: u32 = 14;
    pub const DOT_PITCH_PX: (f32, f32) = (2.0, 16.0);
    pub const DOT_PITCH_DEFAULT_PX: f32 = 5.0;
    pub const LYRIC_LINES: (u32, u32) = (1, 9);
    pub const LYRIC_LINES_DEFAULT: u32 = 5;
    /// Screen time: days of bars and apps listed.
    pub const SCREEN_DAYS: (u32, u32) = (1, 14);
    pub const SCREEN_DAYS_DEFAULT: u32 = 7;
    pub const SCREEN_APPS: (u32, u32) = (0, 8);
    pub const SCREEN_APPS_DEFAULT: u32 = 3;
    /// The search field's width, reference px.
    pub const WIDTH_PX: (f32, f32) = (160.0, 900.0);
    pub const SEARCH_W_DEFAULT_PX: f32 = 520.0;
    /// GitHub: weeks of the calendar.
    pub const WEEKS: (u32, u32) = (4, 53);
    pub const WEEKS_DEFAULT: u32 = 20;
    /// Currency: decimals shown.
    pub const DECIMALS: (u32, u32) = (0, 6);
    pub const DECIMALS_DEFAULT: u32 = 2;
    /// AI usage: days of bars, and the budget's range (millions of tokens).
    pub const AI_DAYS: (u32, u32) = (1, 30);
    pub const AI_DAYS_DEFAULT: u32 = 7;
    pub const AI_BUDGET_M: (f32, f32) = (0.0, 2_000.0);
    /// To-Do & Notes card: task and note rows shown.
    pub const TASKS_ROWS: (u32, u32) = (1, 10);
    pub const TASKS_ROWS_DEFAULT: u32 = 6;
}

/// `v` inside `(lo, hi)`, or `fallback` when it isn't a number.
pub fn within(v: f32, (lo, hi): (f32, f32), fallback: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { fallback }
}

/// A count inside `(lo, hi)`.
pub fn count(v: u32, (lo, hi): (u32, u32)) -> u32 {
    v.clamp(lo, hi)
}

// ── Calendar ─────────────────────────────────────────────────────────────

/// How a date widget lays out.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DateLayout {
    /// The month as a grid, today marked by a shape.
    #[default]
    Month,
    /// This week on one row, today in a pill.
    Week,
    /// The next events, each with a date chip.
    Agenda,
    /// A big tile: the weekday, the day's numeral, the month.
    Tile,
    /// A perforated date ticket.
    Ticket,
    /// Month, day and weekday on separate mechanical cards.
    Perpetual,
    /// Every day of this month with its calculated lunar phase.
    MoonCalendar,
}

/// A painted calendar: a month grid, a week strip, what's coming up or a
/// big date tile, with events from Studio → Calendar's sources.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DateWidget {
    pub layout: DateLayout,
    /// The shape that marks today (and the agenda's date chips).
    pub marker: PlateShape,
    /// ISO week numbers in front of the month's rows.
    pub week_numbers: bool,
    /// A dot under days with events.
    pub event_dots: bool,
    /// Agenda rows.
    pub rows: u32,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for DateWidget {
    fn default() -> Self {
        Self { layout: DateLayout::Month, marker: PlateShape::Circle, week_numbers: false, event_dots: true, rows: ranges::AGENDA_ROWS_DEFAULT, look: Look::default(), locale: TextOptions::default() }
    }
}

// ── Sky ──────────────────────────────────────────────────────────────────

/// What a sky widget shows.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SkyLayout {
    /// The sun on its path from sunrise to sunset (the moon at night).
    #[default]
    SunArc,
    /// Tonight's moon: its phase and how much is lit.
    Moon,
    /// The Earth with day and night where they really are, your place and
    /// the moon over it.
    Globe,
}

/// The sky over your location, worked out from the time (no network).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkyWidget {
    pub layout: SkyLayout,
    /// Size (the arc's width, the moon's or the globe's diameter),
    /// reference px.
    pub size: f32,
    /// Sun arc: dashed path, hour ticks, its height (fraction of the
    /// width).
    pub dashed: bool,
    pub ticks: bool,
    pub arc_height: f32,
    /// Times and names under it.
    pub labels: bool,
    /// Moon: the dark side faintly lit and a soft terminator.
    pub shaded: bool,
    /// Globe: the moon over the place it stands above.
    pub moon: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for SkyWidget {
    fn default() -> Self {
        Self { layout: SkyLayout::SunArc, size: ranges::SKY_SIZE_DEFAULT_PX, dashed: true, ticks: false, arc_height: ranges::ARC_HEIGHT_DEFAULT, labels: true, shaded: true, moon: true, look: Look::default(), locale: TextOptions::default() }
    }
}

// ── Identity ─────────────────────────────────────────────────────────────

/// A profile card: your picture, name, `user@host`, uptime and a status.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileWidget {
    pub avatar: PlateShape,
    /// `user@host` under the name.
    pub login: bool,
    /// How long the computer has been up.
    pub uptime: bool,
    /// A status pill: your own words (empty = "Online", or "Do not
    /// disturb" while it's on).
    pub status: String,
    pub show_status: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for ProfileWidget {
    fn default() -> Self {
        Self { avatar: PlateShape::Circle, login: true, uptime: true, status: String::new(), show_status: true, look: Look::default(), locale: TextOptions::default() }
    }
}

/// How shortcut tiles are laid out.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TileLayout {
    #[default]
    Grid,
    /// One under another, the name beside the icon.
    List,
}

/// Launch tiles: apps (desktop ids), folders or web addresses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShortcutsWidget {
    /// `firefox.desktop`, `~/Documents`, `https://…`; empty = your dock's
    /// apps (or, for folders, your home folders).
    pub items: Vec<String>,
    /// Folders (opened in the file manager) rather than apps.
    pub folders: bool,
    pub layout: TileLayout,
    pub columns: u32,
    pub tile: PlateShape,
    /// Each tile in its own pastel.
    pub colorful: bool,
    pub labels: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for ShortcutsWidget {
    fn default() -> Self {
        Self { items: Vec::new(), folders: false, layout: TileLayout::Grid, columns: ranges::COLUMNS_DEFAULT, tile: PlateShape::Squircle, colorful: true, labels: true, look: Look::default(), locale: TextOptions::default() }
    }
}

/// Quick toggles on the desktop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TogglesWidget {
    /// `wifi`, `bluetooth`, `dnd`, `night-light`, `keep-awake`, `dark`,
    /// `mute` (empty = Wi-Fi, Bluetooth, do not disturb, night light).
    pub toggles: Vec<String>,
    /// The shape while off, and the one it turns into when on.
    pub shape_off: PlateShape,
    pub shape_on: PlateShape,
    pub columns: u32,
    pub labels: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for TogglesWidget {
    fn default() -> Self {
        Self { toggles: Vec::new(), shape_off: PlateShape::Circle, shape_on: PlateShape::Squircle, columns: ranges::TOGGLE_COLUMNS_DEFAULT, labels: true, look: Look::default(), locale: TextOptions::default() }
    }
}

/// Volume and brightness as sliders you click or scroll.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SlidersWidget {
    /// `volume`, `brightness` (empty = both).
    pub levels: Vec<String>,
    /// Upright bars (else lying down).
    pub vertical: bool,
    pub length: f32,
    pub thickness: f32,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for SlidersWidget {
    fn default() -> Self {
        Self { levels: Vec::new(), vertical: true, length: ranges::SLIDER_LENGTH_DEFAULT_PX, thickness: ranges::SLIDER_THICKNESS_DEFAULT_PX, look: Look::default(), locale: TextOptions::default() }
    }
}

/// The theme's colours as swatches; a click copies one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaletteWidget {
    pub swatch: PlateShape,
    /// The roles' names and hex codes under the swatches.
    pub labels: bool,
    pub columns: u32,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for PaletteWidget {
    fn default() -> Self {
        Self { swatch: PlateShape::Circle, labels: true, columns: ranges::PALETTE_COLUMNS_DEFAULT, look: Look::default(), locale: TextOptions::default() }
    }
}

// ── Media ────────────────────────────────────────────────────────────────

/// How a media widget shows what plays.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MediaLayout {
    /// The cover beside the track on a player card.
    #[default]
    Vinyl,
    /// A pocket player: a body with an LCD and buttons.
    Device,
    /// The cover cut to a shape that changes with every track.
    Shaped,
    /// A tall pill: the cover on top, the track written down its side.
    SidePill,
    /// The cover as a dot screen (or one-bit dither).
    Halftone,
    /// Synced lyrics, the current line lit.
    Lyrics,
}

/// What plays, painted on the desktop (only while a player is loaded).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaWidget {
    pub layout: MediaLayout,
    /// The cover's size (the player card's height), reference px.
    pub size: f32,
    /// Kept for old configs: the face that turned and showed grooves is a
    /// static player card now, and no layout reads these.
    pub spin: bool,
    pub grooves: u32,
    /// Shaped: the shapes it picks from, one per track.
    pub shapes: Vec<PlateShape>,
    /// Halftone: the dot pitch (reference px) and one-bit dither instead
    /// of dots.
    pub dot_pitch: f32,
    pub dither: bool,
    /// Lyrics: lines shown.
    pub lines: u32,
    /// Play / pause, previous and next buttons.
    pub controls: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for MediaWidget {
    fn default() -> Self {
        Self {
            layout: MediaLayout::Vinyl,
            size: ranges::MEDIA_SIZE_DEFAULT_PX,
            spin: true,
            grooves: ranges::GROOVES_DEFAULT,
            shapes: vec![PlateShape::Cookie, PlateShape::Flower, PlateShape::Squircle, PlateShape::Pentagon, PlateShape::Circle],
            dot_pitch: ranges::DOT_PITCH_DEFAULT_PX,
            dither: false,
            lines: ranges::LYRIC_LINES_DEFAULT,
            controls: true,
            look: Look::default(),
            locale: TextOptions::default(),
        }
    }
}

// ── Information ──────────────────────────────────────────────────────────

/// How the machine card lays out.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FetchLayout {
    /// Like a terminal fetch: `user@host`, then `key: value` lines.
    #[default]
    Terminal,
    /// Rows with an icon each.
    Rows,
    /// Tiles in a grid.
    Grid,
}

/// Your machine at a glance: system, kernel, compositor, processor,
/// graphics, memory, uptime, shell, screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FetchWidget {
    pub layout: FetchLayout,
    /// The distribution's logo.
    pub logo: bool,
    /// A row of the theme's colours under it.
    pub colors: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for FetchWidget {
    fn default() -> Self {
        Self { layout: FetchLayout::Terminal, logo: true, colors: true, look: Look::default(), locale: TextOptions::default() }
    }
}

/// One tile of the system stats widget, in the order tiles are laid out.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StatsMeasure {
    /// Processor use as a percent.
    Cpu,
    /// Memory use as a percent.
    Memory,
    /// Battery charge as a percent.
    Battery,
}

impl StatsMeasure {
    pub const ALL: [StatsMeasure; 3] = [StatsMeasure::Cpu, StatsMeasure::Memory, StatsMeasure::Battery];

    /// Switches `self` in `tiles` on or off, keeping the display order.
    pub fn toggle_in(self, tiles: &mut Vec<StatsMeasure>) {
        if let Some(i) = tiles.iter().position(|r| *r == self) {
            tiles.remove(i);
        } else {
            tiles.push(self);
            tiles.sort_by_key(|r| Self::ALL.iter().position(|a| a == r));
        }
    }
}

/// Processor, memory and battery as a group of tiles: the user picks
/// which measures show (one tile, two side by side, or all three), never
/// a different kind of widget. A tile whose reading is unavailable (a
/// battery on a desktop) is left out when drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatsWidget {
    /// The measures shown, one tile each (empty = all three).
    pub tiles: Vec<StatsMeasure>,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for StatsWidget {
    fn default() -> Self {
        Self { tiles: vec![StatsMeasure::Cpu, StatsMeasure::Memory, StatsMeasure::Battery], look: Look::default(), locale: TextOptions::default() }
    }
}

impl StatsWidget {
    /// The tiles to draw: [`Self::tiles`] with repeats dropped, or all
    /// three when none are picked (a stripped or hand-edited config
    /// still shows the trio).
    pub fn measures(&self) -> Vec<StatsMeasure> {
        let mut out: Vec<StatsMeasure> = Vec::new();
        for m in &self.tiles {
            if !out.contains(m) {
                out.push(*m);
            }
        }
        if out.is_empty() { StatsMeasure::ALL.to_vec() } else { out }
    }
}

/// Today's screen time from the Screen time plugin: the total, the last
/// days as bars and the top apps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenTimeWidget {
    /// Days of bars (1 = today only).
    pub days: u32,
    pub apps: u32,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for ScreenTimeWidget {
    fn default() -> Self {
        Self { days: ranges::SCREEN_DAYS_DEFAULT, apps: ranges::SCREEN_APPS_DEFAULT, look: Look::default(), locale: TextOptions::default() }
    }
}

/// How the prayer times widget lays out.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PrayerLayout {
    /// The next prayer and the time to it inside a ring of the day.
    #[default]
    Ring,
    /// Every time of the day, the next one lit.
    List,
}

/// The next prayer with a countdown, from the Prayer times plugin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrayerWidget {
    pub layout: PrayerLayout,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for PrayerWidget {
    fn default() -> Self {
        Self { layout: PrayerLayout::Ring, look: Look::default(), locale: TextOptions::default() }
    }
}

/// A search field on the desktop: a click opens the launcher.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchWidget {
    pub width: f32,
    pub shape: PlateShape,
    /// Your own words in the field (empty = "Search apps, files and more").
    pub placeholder: String,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for SearchWidget {
    fn default() -> Self {
        Self { width: ranges::SEARCH_W_DEFAULT_PX, shape: PlateShape::Rect, placeholder: String::new(), look: Look::default(), locale: TextOptions::default() }
    }
}

/// At a glance: the date, the weather and the one thing worth knowing now
/// (an event soon, the next prayer, a low battery, unread notifications,
/// what plays).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlanceWidget {
    pub weather: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for GlanceWidget {
    fn default() -> Self {
        Self { weather: true, look: Look::default(), locale: TextOptions::default() }
    }
}

// ── Online and local feeds ───────────────────────────────────────────────

/// GitHub's public contribution calendar for a user (asks github.com
/// only when `online` is on; cached).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GithubWidget {
    pub user: String,
    /// Fetch from github.com (off until you switch it on).
    pub online: bool,
    pub weeks: u32,
    pub cell: PlateShape,
    /// The total and the current streak under the grid.
    pub summary: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for GithubWidget {
    fn default() -> Self {
        Self { user: String::new(), online: false, weeks: ranges::WEEKS_DEFAULT, cell: PlateShape::Rect, summary: true, look: Look::default(), locale: TextOptions::default() }
    }
}

/// Exchange rates (asks the rates service only when `online` is on;
/// cached for the day).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CurrencyWidget {
    /// The currency the others are priced in (`USD`).
    pub base: String,
    /// Currencies shown (`EGP`, `EUR`, …).
    pub pairs: Vec<String>,
    pub decimals: u32,
    pub online: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for CurrencyWidget {
    fn default() -> Self {
        Self { base: "USD".into(), pairs: vec!["EUR".into(), "GBP".into(), "EGP".into()], decimals: ranges::DECIMALS_DEFAULT, online: false, look: Look::default(), locale: TextOptions::default() }
    }
}

/// Claude Code's token use from its local session logs (read only when
/// `read_logs` is on).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiUsageWidget {
    pub read_logs: bool,
    pub days: u32,
    /// A weekly budget in millions of tokens for a meter (0 = none).
    pub budget_millions: f32,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for AiUsageWidget {
    fn default() -> Self {
        Self { read_logs: false, days: ranges::AI_DAYS_DEFAULT, budget_millions: 0.0, look: Look::default(), locale: TextOptions::default() }
    }
}

// ── To-Do & Notes ────────────────────────────────────────────────────────

/// Which tab of a [`TasksWidget`] shows. Stored on the widget (not in
/// shell memory) so the tab a click switched to is still there after a
/// restart, and Studio's Tab choice edits the same field.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TasksTab {
    /// The to-do list.
    #[default]
    Todo,
    /// The recent notes.
    Notes,
}

impl TasksTab {
    pub const ALL: [TasksTab; 2] = [TasksTab::Todo, TasksTab::Notes];
}

/// Your to-dos and recent notes on one dark card with two tabs: tick and
/// delete tasks where they sit, and open a note from its row. Adding
/// happens in the to-do or notes panel (the card's `+` button), because a
/// painted widget cannot take text input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TasksWidget {
    /// Task and note rows shown (1 … 10, default 6).
    pub rows: u32,
    /// Which to-do list the to-do tab shows: a list name or id, as the
    /// to-do plugin's own settings take one (empty = every list).
    pub list: String,
    /// Completed tasks under the open ones (as the to-do panel shows
    /// them, after the open tasks of their list).
    pub show_completed: bool,
    /// The tab showing; a click on the other pill switches it.
    pub tab: TasksTab,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for TasksWidget {
    fn default() -> Self {
        Self { rows: ranges::TASKS_ROWS_DEFAULT, list: String::new(), show_completed: true, tab: TasksTab::Todo, look: Look::default(), locale: TextOptions::default() }
    }
}

impl TasksWidget {
    /// Task and note rows shown, clamped to its range.
    pub fn rows(&self) -> usize {
        count(self.rows, ranges::TASKS_ROWS) as usize
    }
}
