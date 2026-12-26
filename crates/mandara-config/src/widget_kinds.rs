//! Settings of the desktop widget kinds added with the widget collection,
//! each a [`crate::desktop_widgets::WidgetKind`] variant with the shared
//! [`Look`] and, where it writes words or numbers, [`TextOptions`].

use serde::{Deserialize, Serialize};

use crate::desktop_widgets::{Look, PlateShape, TextOptions};

/// Bounds and defaults (reference px at a 1080 px tall display unless
/// noted).
pub mod ranges {
    /// Media widgets: the cover's size.
    pub const MEDIA_SIZE_PX: (f32, f32) = (80.0, 600.0);
    pub const MEDIA_SIZE_DEFAULT_PX: f32 = 220.0;
    /// Screen time: days of bars and apps listed.
    pub const SCREEN_DAYS: (u32, u32) = (1, 14);
    pub const SCREEN_DAYS_DEFAULT: u32 = 7;
    pub const SCREEN_APPS: (u32, u32) = (0, 8);
    pub const SCREEN_APPS_DEFAULT: u32 = 3;
    /// GitHub: weeks of the calendar.
    pub const WEEKS: (u32, u32) = (4, 53);
    pub const WEEKS_DEFAULT: u32 = 20;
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

/// How a date widget lays out.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DateLayout {
    /// The month as a grid, today marked by a shape. The removed layouts
    /// read as Month, so an older config still loads.
    #[default]
    #[serde(alias = "moon-calendar", alias = "agenda", alias = "tile", alias = "ticket", alias = "perpetual")]
    Month,
    /// This week on one row, today in a pill.
    Week,
}

/// A painted calendar: a month grid or a week strip, with events from
/// Studio → Calendar's sources.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DateWidget {
    pub layout: DateLayout,
    /// The shape that marks today.
    pub marker: PlateShape,
    /// ISO week numbers in front of the month's rows.
    pub week_numbers: bool,
    /// A dot under days with events.
    pub event_dots: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for DateWidget {
    fn default() -> Self {
        Self { layout: DateLayout::Month, marker: PlateShape::Circle, week_numbers: false, event_dots: true, look: Look::default(), locale: TextOptions::default() }
    }
}

/// How a media widget shows what plays.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MediaLayout {
    /// The cover beside the track on a player card. The removed layouts
    /// read as Vinyl, so an older config still loads.
    #[default]
    #[serde(alias = "halftone", alias = "device", alias = "shaped", alias = "side-pill", alias = "lyrics")]
    Vinyl,
}

/// What plays, painted on the desktop (only while a player is loaded).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaWidget {
    pub layout: MediaLayout,
    /// The cover's size (the player card's height), reference px.
    pub size: f32,
    /// Play / pause, previous and next buttons.
    pub controls: bool,
    pub look: Look,
    pub locale: TextOptions,
}

impl Default for MediaWidget {
    fn default() -> Self {
        Self { layout: MediaLayout::Vinyl, size: ranges::MEDIA_SIZE_DEFAULT_PX, controls: true, look: Look::default(), locale: TextOptions::default() }
    }
}

/// One tile of the system stats widget, in the order tiles are laid out.
/// A widget showing one measure is that measure's own card (the CPU load,
/// the temperature…), placed on its own; a widget showing several keeps
/// the row of tiles it always had.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StatsMeasure {
    /// Processor use as a percent.
    Cpu,
    /// Memory use as a percent.
    Memory,
    /// Graphics use as a percent.
    Gpu,
    /// Shared (GTT) graphics memory borrowed from system RAM, as a percent.
    Shared,
    Temperature,
    /// Battery charge as a percent.
    Battery,
}

impl StatsMeasure {
    pub const ALL: [StatsMeasure; 6] = [StatsMeasure::Cpu, StatsMeasure::Memory, StatsMeasure::Gpu, StatsMeasure::Shared, StatsMeasure::Temperature, StatsMeasure::Battery];

    /// The tiles a stats widget shows when none are picked: the trio it
    /// started with, so a config written before the other measures
    /// existed (or stripped of its picks) looks as it always did.
    pub const DEFAULT_TILES: [StatsMeasure; 3] = [StatsMeasure::Cpu, StatsMeasure::Memory, StatsMeasure::Battery];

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

/// Processor, memory, graphics, temperature and battery as tiles: the
/// user picks which measures show. One picked measure is that measure's
/// own card — hero, history and the other readings in its foot — and
/// several picked measures are the row of tiles beside each other. A
/// tile whose reading is unavailable (a battery on a desktop, a GPU
/// load no driver reports) is left out when drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatsWidget {
    /// The measures shown, one tile each (empty = the default trio).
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
    /// The tiles to draw: [`Self::tiles`] with repeats dropped, or the
    /// default trio when none are picked (a stripped or hand-edited
    /// config still shows the trio it always did).
    pub fn measures(&self) -> Vec<StatsMeasure> {
        let mut out: Vec<StatsMeasure> = Vec::new();
        for m in &self.tiles {
            if !out.contains(m) {
                out.push(*m);
            }
        }
        if out.is_empty() { StatsMeasure::DEFAULT_TILES.to_vec() } else { out }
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

/// Which tab of a [`TasksWidget`] shows. Stored on the widget (not in
/// shell memory) so the tab a click switched to is still there after a
/// restart, and Studio's Tab choice edits the same field.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TasksTab {
    /// The to-do list.
    #[default]
    Todo,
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
