//! The clock panel, as a poster: the selected day as one giant word
//! (`Saturday → 12`), the ticking local time on Fetch's primary strip
//! with the event that matters now, a month calendar you can page
//! through, and the selected day's agenda as separated pill rows.
//!
//! - **Giant:** the selected day's weekday and day number, its ISO week
//!   as the eyebrow figure (`52 / 53`) and its first event — or that it
//!   is free — in the sub-row. Each fact appears once: the grid title
//!   carries month and year, the strip counts today's events.
//! - **Strip:** always anchored on now, whatever day is selected: the
//!   ticking clock, the event in progress or next up today in its pill,
//!   today's short date and event count at its right (the day-of-year
//!   until a calendar is set up).
//! - **Calendar:** a fixed six-week grid (so the panel keeps one height),
//!   today filled with the primary, the selected day ringed and squared
//!   off, weekends and the neighbouring months' days set apart, event
//!   dots in each calendar's colour, and optional ISO week numbers.
//!   Months slide in on a spring.
//! - **Navigation:** the header's **Today** pill (whenever another day
//!   is picked), the arrows by the month, the scroll wheel over the
//!   month, a click on any day (one of a neighbouring month turns the
//!   page), the keyboard (arrows by day and week, Page Up / Down by
//!   month, with Shift by year, Home or T for today) and
//!   `calendar goto`.
//! - **Agenda:** today shows what's coming up; any other day lists its
//!   own events, with the one in progress ringed and badged.
//!
//! Labels are cached against what they show (the minute, the selected
//! day, the month on screen, the calendars' generation), so a frame only
//! lays out cached strings. The slide is the only animation and requests
//! frames only while it moves; the panel ticks once a second while it is
//! open and not at all when it is closed.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeDelta, Weekday};
use gpui::{
    AnyElement, App, Div, FocusHandle, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement, Pixels, ScrollDelta,
    ScrollEvent, SharedString, Size, StatefulInteractiveElement as _, Styled, TouchPhase, Window, canvas, div, prelude::FluentBuilder as _,
    px, size,
};
use mandara_config::ShellConfig;
use mandara_core::{FrameClock, SpringConfig, SpringValue, ToGpui};
use mandara_i18n::{t, tf};
use mandara_plugins::PanelCx;
use mandara_services::calendar::Occurrence;
use mandara_theme::{Color, MandaraPalette};
use smallvec::SmallVec;

use super::days::{self, GRID_DAYS, GRID_WEEKS, WEEK_DAYS, YEAR_MONTHS};
use super::{AGENDA_ROWS_RANGE, DEFAULT_AGENDA_ROWS, until_next_tick, week_start_days};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{reveal, text, tokens};
use crate::plugins::panel_fx::{
    BADGE_APP, BadgeFit, TINT_FILL, TINT_HOVER, TURN_MEMORY, ViewSet, WASH_SOFT, alpha, pill_button, readable, redraw_in, rim, shape_badge,
    wash,
};
use crate::widgets::clock as fmt;

//
// Material 3 Expressive in the poster language Fetch, Translator, CI
// and Session speak: one giant word, a primary strip carrying the
// moment, separated pill rows. The month grid keeps its tonal card —
// the grid needs its surface — everything else sits flat on the panel.

/// Panel width, padding and the gap between its blocks.
pub(super) const PANEL_W_PX: f32 = 500.0;
const PAD_PX: f32 = tokens::LG;
const GAP_PX: f32 = tokens::MD;
/// The month card: its Material Expressive radius and inner padding.
const CARD_RADIUS_PX: f32 = 22.0;
const CARD_PAD_PX: f32 = tokens::LG;
/// Nested blocks (the week column, the empty seat).
const INNER_RADIUS_PX: f32 = 14.0;
/// Secondary text alpha (weekdays, week numbers).
const MUTED_ALPHA: f32 = 0.7;

/// Header: the badge's side (the row is as tall) and the sub-line's gap
/// under the eyebrow.
const HEADER_BADGE_PX: f32 = 30.0;
const HEADER_H_PX: f32 = HEADER_BADGE_PX;
const HEADER_SUB_GAP_PX: f32 = 1.0;
/// The giant word: eyebrow row, the gap under it, the display line's
/// leading and the character-width estimate that sizes the word to the
/// panel, and the sub-row under it with its tick.
const EYEBROW_H_PX: f32 = 16.0;
const GIANT_EYEBROW_GAP_PX: f32 = tokens::SM;
const GIANT_LEADING: f32 = 1.15;
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_MIN_PX: f32 = 24.0;
const GIANT_MAX_PX: f32 = 44.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H_PX: f32 = 18.0;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
/// The word's height at its largest size (the panel's minimum height).
const GIANT_MAX_H_PX: f32 = GIANT_MAX_PX * GIANT_LEADING;
/// The whole giant block at its largest (for the minimum height).
const GIANT_BLOCK_MAX_H_PX: f32 = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + GIANT_MAX_H_PX + SUBROW_GAP_PX + SUBROW_H_PX;

/// The strip: padding, radius, its big clock (with the seconds riding
/// small on its baseline), the statement pill, the side figure, the
/// sunny shape bleeding off its corner clear of the figure, and the
/// width estimates that drop the pill under the clock when a long
/// event title would squeeze it. Eyebrows and the side sub are written
/// in the ink at this alpha.
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_EYEBROW_H_PX: f32 = 16.0;
const STRIP_BIG_PX: f32 = 42.0;
const STRIP_BIG_ROW_H_PX: f32 = 46.0;
const STRIP_MAIN_H_PX: f32 = STRIP_EYEBROW_H_PX + tokens::XS + STRIP_BIG_ROW_H_PX;
const STRIP_PILL_TEXT_PX: f32 = 13.0;
const STRIP_PILL_PAD_X_PX: f32 = 14.0;
const STRIP_PILL_ROW_H_PX: f32 = 34.0;
const STRIP_PILL_GAP_PX: f32 = tokens::SM;
const STRIP_MAIN_WRAPPED_H_PX: f32 = STRIP_MAIN_H_PX + STRIP_PILL_GAP_PX + STRIP_PILL_ROW_H_PX;
const STRIP_SIDE_BIG_PX: f32 = 34.0;
const STRIP_SIDE_SUB_PX: f32 = 9.5;
const STRIP_SIDE_H_PX: f32 = STRIP_EYEBROW_H_PX + tokens::XS + STRIP_SIDE_BIG_PX + STRIP_SIDE_SUB_PX;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
const STRIP_BIG_CHAR_W: f32 = 0.78;
const STRIP_SECS_CHAR_W: f32 = 0.6;
const STRIP_PILL_CHAR_W: f32 = 0.5;
const STRIP_SIDE_EST_W: f32 = 120.0;
const STRIP_TINT_ALPHA: f32 = 0.62;
const SECONDS_TEXT_PX: f32 = 18.0;
const SECONDS_BASELINE_PX: f32 = tokens::XS;
const SECONDS_ALPHA: f32 = 0.55;

/// Footer hint: its height and text size.
const FOOTER_H_PX: f32 = 18.0;
const FOOTER_TEXT_PX: f32 = 11.5;

/// Month card: the title row, the navigation group, the weekday header
/// and the gap above it.
const TITLE_ROW_PX: f32 = 34.0;
const NAV_GROUP_H_PX: f32 = 32.0;
const NAV_GROUP_PAD_PX: f32 = 2.0;
const NAV_BTN_PX: f32 = 28.0;
const NAV_ICON_PX: f32 = 14.0;
const NAV_GAP_PX: f32 = 2.0;
const WEEKDAY_ROW_PX: f32 = 26.0;
const HEAD_GAP_PX: f32 = 2.0;
/// Day discs: height (they fill their cell's width) and the gap between
/// weeks.
const DISC_H_PX: f32 = 36.0;
const WEEK_GAP_PX: f32 = 3.0;
/// The selected day disc's corners: a pill morphs to this rounded
/// rectangle when selected (today's disc stays a filled pill).
const SELECTED_RADIUS_PX: f32 = 13.0;
/// Days of the neighbouring months and week numbers are drawn this faint.
const OTHER_MONTH_ALPHA: f32 = 0.34;
const WEEK_NUMBER_ALPHA: f32 = 0.6;
/// The selected day's ring width.
const RING_PX: f32 = 1.5;
/// Event dots: size, gap, distance from the disc's bottom, and how many
/// calendars one day shows at most.
const DOT_PX: f32 = 4.0;
const DOT_GAP_PX: f32 = 2.0;
const DOT_BOTTOM_PX: f32 = 3.5;
const MAX_DOTS: usize = 3;
/// ISO week column width.
const WEEK_COL_PX: f32 = 28.0;
/// The month card.
const MONTH_H_PX: f32 = CARD_PAD_PX * 2.0 + TITLE_ROW_PX + HEAD_GAP_PX + WEEKDAY_ROW_PX + GRID_WEEKS as f32 * DISC_H_PX + (GRID_WEEKS - 1) as f32 * WEEK_GAP_PX;
/// The strip unwrapped, at its smallest (for the minimum height).
const STRIP_MIN_H_PX: f32 = STRIP_PAD_PX * 2.0 + STRIP_MAIN_H_PX;
/// The panel without an agenda: its size before the first frame.
pub(super) const PANEL_MIN_H_PX: f32 =
    PAD_PX * 2.0 + HEADER_H_PX + GAP_PX + GIANT_BLOCK_MAX_H_PX + GAP_PX + STRIP_MIN_H_PX + GAP_PX + MONTH_H_PX + GAP_PX + FOOTER_H_PX;

/// Agenda: the eyebrow's gap above the rows, a pill row's height and the
/// gap between rows, the pill's side padding, its shape badge, the time
/// column and inner gap, the ring on the event in progress, and the
/// empty pill's height and radius.
const AGENDA_GAP_PX: f32 = tokens::MD;
const AGENDA_ROW_PX: f32 = 52.0;
const AGENDA_ROW_GAP_PX: f32 = tokens::SM;
const AGENDA_EMPTY_MIN_PX: f32 = 60.0;
const AGENDA_EMPTY_RADIUS_PX: f32 = 20.0;
const AGENDA_TIME_W_PX: f32 = 84.0;
const AGENDA_TIME_TEXT_PX: f32 = 12.0;
const AGENDA_ROW_PAD_L_PX: f32 = 10.0;
const AGENDA_ROW_PAD_R_PX: f32 = 16.0;
const AGENDA_ROW_INNER_GAP_PX: f32 = tokens::MD;
const AGENDA_BADGE_PX: f32 = 34.0;
const NOW_RING_PX: f32 = 1.5;
/// The empty state's icon seat, its glyph, and the text's leading.
const EMPTY_SEAT_PX: f32 = 36.0;
const EMPTY_SEAT_ICON_PX: f32 = 16.0;
const EMPTY_LEADING: f32 = 1.35;
/// A calendar row's badge fit: a four-sided cookie on the calendar's
/// pastel turn, one shape for every calendar.
const BADGE_CALENDAR: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 4, depth: 0.2 }, 0.52, 0.0);
/// A status / relative-day badge: height, side padding, text size and its
/// leading dot.
const BADGE_H_PX: f32 = 20.0;
const BADGE_PAD_PX: f32 = 8.0;
const BADGE_TEXT_PX: f32 = 10.5;
const BADGE_DOT_PX: f32 = 4.0;

/// The month slide: a soft, barely-underdamped spring, the distance a month
/// travels, how much it fades on the way and when it rests.
fn slide_spring() -> SpringConfig { mandara_core::spring::spatial_default() }
const SLIDE_PX: f32 = 30.0;
const SLIDE_FADE: f32 = 0.9;
const SLIDE_REST: f32 = 0.002;
/// Scroll: pixels per wheel line, the travel that turns a page, and the
/// pause between pages for touchpads (which send a stream of small steps).
const SCROLL_PX_PER_LINE: f32 = 20.0;
const WHEEL_STEP_LINES: f32 = 1.0;
const TOUCHPAD_COOLDOWN: Duration = Duration::from_millis(220);
/// A panel that hasn't drawn for this long was closed: the next frame is a
/// new opening (it ticks every second while open).
const REOPEN_AFTER: Duration = Duration::from_secs(2);
/// A closing panel that shrinks below this morph progress is closed: the
/// next time it grows is a new opening.
const CLOSED_BELOW: f32 = 0.15;

/// Tells a new opening of the panel from the frames of one that is open.
#[derive(Default)]
struct OpenWatch {
    last_frame: Option<Instant>,
    progress: f32,
    /// This opening was already handled.
    seen: bool,
}

impl OpenWatch {
    /// Whether this frame (at `now`, morph `progress`) starts a new opening.
    fn frame(&mut self, now: Instant, progress: f32) -> bool {
        let previous = std::mem::replace(&mut self.progress, progress);
        let gap = self.last_frame.replace(now).is_none_or(|t| now.duration_since(t) > REOPEN_AFTER);
        if gap || (progress < previous && progress < CLOSED_BELOW) {
            self.seen = false;
        }
        if self.seen || progress < previous {
            return false;
        }
        self.seen = true;
        true
    }
}

/// What the calendar shows, shared by every display's panel and by the
/// `calendar goto` command.
pub(crate) struct Nav {
    /// First day of the month on screen.
    view: NaiveDate,
    /// The day whose agenda is shown.
    selected: NaiveDate,
    /// Set by `calendar goto` while the panel is closed: the next opening
    /// keeps that day instead of returning to today.
    hold: bool,
    /// Month slide in months (`±1` easing to `0`).
    slide: SpringValue<f32>,
    clock: FrameClock,
    /// Wheel travel not yet turned into a page, and when the last page
    /// turned.
    wheel: f32,
    wheel_at: Option<Instant>,
    views: ViewSet,
}

thread_local! {
    static NAV: Rc<RefCell<Nav>> = {
        let today = Local::now().date_naive();
        Rc::new(RefCell::new(Nav {
            view: days::month_start(today),
            selected: today,
            hold: false,
            slide: SpringValue::new(0.0, slide_spring()).with_rest_epsilon(SLIDE_REST),
            clock: FrameClock::new(),
            wheel: 0.0,
            wheel_at: None,
            views: ViewSet::default(),
        }))
    };
}

fn nav() -> Rc<RefCell<Nav>> {
    NAV.with(Rc::clone)
}

/// The selected day (`calendar goto` resolves relative targets from it).
pub(crate) fn selected() -> NaiveDate {
    nav().borrow().selected
}

/// Shows `date`: selects it and turns to its month, sliding in from the
/// side the month lies on.
pub(crate) fn go_to(date: NaiveDate, cx: &mut App) {
    let n = nav();
    let views = {
        let mut s = n.borrow_mut();
        s.selected = date;
        let month = days::month_start(date);
        if month != s.view {
            let dir = days::months_between(s.view, month).signum() as f32;
            s.view = month;
            s.slide.snap_to(dir);
            s.slide.set_target(0.0);
            s.clock.idle();
        }
        s.views.clone()
    };
    views.notify(cx);
}

/// [`go_to`] for a closed panel: the next opening shows `date`.
pub(crate) fn hold(date: NaiveDate, cx: &mut App) {
    go_to(date, cx);
    nav().borrow_mut().hold = true;
}

/// Turns `months` pages from the selected day.
fn turn(months: i32, cx: &mut App) {
    go_to(days::add_months(selected(), months), cx);
}

/// Moves the selection by `n` days.
fn step_days(n: i64, cx: &mut App) {
    let to = selected() + TimeDelta::days(n);
    go_to(to, cx);
}

/// A new opening: back to today, unless `calendar goto` asked for a day.
fn opened() {
    let n = nav();
    let mut s = n.borrow_mut();
    if std::mem::take(&mut s.hold) {
        return;
    }
    let today = Local::now().date_naive();
    s.selected = today;
    s.view = days::month_start(today);
    s.slide.snap_to(0.0);
    s.clock.idle();
}

/// Scroll over the month: up for the previous month, down for the next.
fn wheel(e: &ScrollEvent, cx: &mut App) {
    let (lines, touchpad) = match e.delta {
        ScrollDelta::Lines(l) => (l.y, false),
        ScrollDelta::Pixels(p) => (f32::from(p.y) / SCROLL_PX_PER_LINE, true),
    };
    let months = {
        let n = nav();
        let mut s = n.borrow_mut();
        if e.touch_phase == TouchPhase::Started {
            s.wheel = 0.0;
        }
        s.wheel += lines;
        if s.wheel.abs() < WHEEL_STEP_LINES {
            return;
        }
        if touchpad && s.wheel_at.is_some_and(|at| at.elapsed() < TOUCHPAD_COOLDOWN) {
            s.wheel = s.wheel.clamp(-WHEEL_STEP_LINES, WHEEL_STEP_LINES);
            return;
        }
        let months = if s.wheel > 0.0 { -1 } else { 1 };
        s.wheel = 0.0;
        s.wheel_at = Some(Instant::now());
        months
    };
    turn(months, cx);
}

/// A keyboard move on the calendar.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Days(i64),
    Months(i32),
    Today,
}

/// What `key` does: arrows move by day and week (left and right follow the
/// reading direction), Page Up / Down by month (a year with Shift), Home
/// or T back to today.
fn key_step(key: &str, shift: bool, rtl: bool) -> Option<Step> {
    let forward = if rtl { -1 } else { 1 };
    let pages = if shift { YEAR_MONTHS } else { 1 };
    Some(match key {
        "left" => Step::Days(-forward),
        "right" => Step::Days(forward),
        "up" => Step::Days(-(WEEK_DAYS as i64)),
        "down" => Step::Days(WEEK_DAYS as i64),
        "pageup" => Step::Months(-pages),
        "pagedown" => Step::Months(pages),
        "home" | "t" => Step::Today,
        _ => return None,
    })
}

/// Keyboard navigation; `true` when the key was used.
fn key(e: &KeyDownEvent, cx: &mut App) -> bool {
    let Some(step) = key_step(e.keystroke.key.as_str(), e.keystroke.modifiers.shift, crate::bidi::rtl()) else { return false };
    match step {
        Step::Days(n) => step_days(n, cx),
        Step::Months(n) => turn(n, cx),
        Step::Today => go_to(Local::now().date_naive(), cx),
    }
    true
}

/// Display options read once per frame.
#[derive(Clone, Copy, PartialEq)]
struct Opts {
    week_start: u32,
    weekend: [bool; WEEK_DAYS],
    lang: mandara_i18n::Lang,
    locale: chrono::Locale,
}

impl Opts {
    fn of(cfg: &ShellConfig, cx: &App) -> Self {
        let week_start = week_start_days(cx);
        Self {
            week_start,
            weekend: cfg.datetime.weekend.days_from_monday(cfg.general.week_start == mandara_config::WeekStart::Saturday),
            lang: mandara_i18n::language(),
            locale: fmt::locale(),
        }
    }

    fn num(&self, s: &str) -> SharedString {
        s.into()
    }
}

/// The giant word's and strip clock's labels (re-formatted once a
/// minute or when the selected day changes, the seconds once a second).
/// The weekday, day number, week figure and relative word name the
/// selected day; the clock and timezone line stay on now.
#[derive(Default)]
struct HeroText {
    key: Option<(i64, NaiveDate, NaiveDate, Opts, &'static str)>,
    hh_mm: SharedString,
    /// Local timezone, e.g. `CET · UTC+1` (header sub-line).
    tz_line: SharedString,
    weekday: SharedString,
    day_number: SharedString,
    /// The selected day's ISO week as a fraction of its year.
    week_fig: SharedString,
    /// The selected day's distance from today, in words.
    relative: SharedString,
    seconds_key: Option<(i64, Opts)>,
    seconds: SharedString,
}

impl HeroText {
    fn update(&mut self, now: &DateTime<Local>, selected: NaiveDate, o: Opts, big_clock: &'static str) {
        let today = now.date_naive();
        let key = (fmt::local_stamp(now, false), selected, today, o, big_clock);
        if self.key != Some(key) {
            self.key = Some(key);
            self.hh_mm = o.num(&fmt::format_with(now, big_clock, "%H:%M"));
            let tz = now.format("%Z").to_string();
            let off = now.offset().local_minus_utc();
            let sign = if off < 0 { "-" } else { "+" };
            let (hours, mins) = (off.abs() / 3600, (off.abs() % 3600) / 60);
            let suffix = if mins == 0 {
                format!("UTC{sign}{hours}")
            } else {
                format!("UTC{sign}{hours}:{mins:02}")
            };
            // An unnamed zone formats as its offset (`+02:00`): the UTC
            // suffix alone says the same thing without repeating it.
            self.tz_line = if tz.starts_with(['+', '-']) { suffix.into() } else { format!("{tz} · {suffix}").into() };
            self.weekday = fmt::localized(&selected, "%A").into();
            self.day_number = o.num(&selected.day().to_string());
            self.week_fig = o.num(&format!("{} / {}", selected.iso_week().week(), days::weeks_in_iso_year(selected.iso_week().year())));
            self.relative = days::relative_label(today, selected).into();
        }
        let skey = (now.timestamp(), o);
        if self.seconds_key != Some(skey) {
            self.seconds_key = Some(skey);
            self.seconds = o.num(&fmt::seconds(now));
        }
    }
}

/// One day on the grid.
struct GridCell {
    date: NaiveDate,
    label: SharedString,
    in_month: bool,
    weekend: bool,
}

/// The month on screen (rebuilt when it, the week start or a display
/// option changes).
#[derive(Default)]
struct Grid {
    key: Option<(NaiveDate, Opts)>,
    title: SharedString,
    /// Weekday headers with their weekend flag, in grid order.
    weekdays: Vec<(SharedString, bool)>,
    cells: Vec<GridCell>,
    /// ISO week of each grid row.
    weeks: Vec<SharedString>,
}

impl Grid {
    fn update(&mut self, view: NaiveDate, o: Opts) {
        if self.key == Some((view, o)) {
            return;
        }
        self.key = Some((view, o));
        self.title = o.num(&fmt::localized(&view, t("%B %Y")));
        let dates = days::grid_days(view, o.week_start);
        // Weekday headers from the date language's abbreviations; English
        // keeps its single-letter style.
        let english = o.lang == mandara_i18n::Lang::En && fmt::locale_is_default();
        self.weekdays = dates[..WEEK_DAYS]
            .iter()
            .map(|d| {
                let abbr = fmt::localized(d, "%a");
                let label: SharedString = if english { abbr.chars().take(1).collect::<String>().into() } else { abbr.into() };
                (label, o.weekend[d.weekday().num_days_from_monday() as usize])
            })
            .collect();
        self.cells = dates
            .iter()
            .map(|d| GridCell {
                date: *d,
                label: o.num(&d.day().to_string()),
                in_month: d.month() == view.month(),
                weekend: o.weekend[d.weekday().num_days_from_monday() as usize],
            })
            .collect();
        self.weeks = dates
            .chunks(WEEK_DAYS)
            .map(|row| {
                let monday = row.iter().find(|d| d.weekday() == Weekday::Mon).unwrap_or(&row[0]);
                o.num(&monday.iso_week().week().to_string())
            })
            .collect();
    }
}

/// Event dots per grid cell, in each calendar's colour.
#[derive(Default)]
struct Dots {
    key: Option<(u64, NaiveDate, bool, Vec<String>)>,
    cells: Vec<SmallVec<[Option<Color>; MAX_DOTS]>>,
}

/// Midnight starting `day`, local time.
fn local_midnight(day: NaiveDate) -> Option<DateTime<Local>> {
    day.and_hms_opt(0, 0, 0).and_then(|t| t.and_local_timezone(Local).earliest())
}

/// The enabled calendars' colours, in load order (event `source` indexes).
fn source_colors(cfg: &ShellConfig) -> Vec<Option<Color>> {
    cfg.calendar.sources.iter().filter(|s| s.enabled).map(|s| Color::from_hex(s.color.trim()).ok()).collect()
}

impl Dots {
    fn update(&mut self, first: NaiveDate, cfg: &ShellConfig, cx: &App) {
        let generation = crate::calendar::store(cx).map_or(0, |s| s.read(cx).generation);
        let key = (generation, first, cfg.calendar.enabled, cfg.calendar.sources.iter().filter(|s| s.enabled).map(|s| s.color.clone()).collect());
        if self.key.as_ref() == Some(&key) {
            return;
        }
        self.key = Some(key);
        self.cells = vec![SmallVec::new(); GRID_DAYS];
        let Some(store) = crate::calendar::store(cx).filter(|_| cfg.calendar.enabled) else { return };
        let end = first + TimeDelta::days(GRID_DAYS as i64);
        let (Some(from), Some(to)) = (local_midnight(first), local_midnight(end)) else { return };
        let colors = source_colors(cfg);
        for o in store.read(cx).between(from, to) {
            let color = colors.get(o.source).copied().flatten();
            // Every day the event touches (multi-day events too).
            let last = (o.end - TimeDelta::seconds(1)).date_naive().max(o.start.date_naive());
            let mut d = o.start.date_naive().max(first);
            while d <= last && d < end {
                let i = days::days_from(first, d) as usize;
                let dots = &mut self.cells[i];
                if dots.len() < MAX_DOTS && !dots.contains(&color) {
                    dots.push(color);
                }
                let Some(next) = d.succ_opt() else { break };
                d = next;
            }
        }
    }
}

/// One event in the agenda.
struct AgendaRow {
    time: SharedString,
    sub: SharedString,
    title: SharedString,
    detail: SharedString,
    /// The calendar's pastel turn for its row badge.
    turn: u32,
    now: bool,
}

/// The first timed (not all-day) event of a day, in start order.
fn first_timed(events: &[Occurrence]) -> Option<&Occurrence> {
    events.iter().find(|e| !e.all_day)
}

/// The agenda section's content, plus the giant sub-line and the strip
/// (both fed by the same store queries).
#[derive(Default)]
struct Agenda {
    key: Option<(u64, i64, NaiveDate, Opts, (bool, bool, u32, i64))>,
    show: bool,
    title: SharedString,
    rows: Vec<AgendaRow>,
    empty: SharedString,
    /// The giant word's sub-line: the selected day's first event.
    subline: SharedString,
    /// The strip's eyebrow and pill (now-anchored), and its side figure:
    /// today's short date over the event count (or the day-of-year).
    strip_eye: SharedString,
    strip_pill: SharedString,
    strip_side_eye: SharedString,
    strip_side_big: SharedString,
    strip_side_sub: SharedString,
}

impl Agenda {
    fn update(&mut self, now: &DateTime<Local>, selected: NaiveDate, o: Opts, cfg: &ShellConfig, cx: &App) {
        let store = crate::calendar::store(cx);
        let generation = store.as_ref().map_or(0, |s| s.read(cx).generation);
        let limit = cfg.plugins.setting(crate::plugins::clock::ID, "agenda_rows", DEFAULT_AGENDA_ROWS).clamp(AGENDA_ROWS_RANGE.0, AGENDA_ROWS_RANGE.1);
        let opts = (cfg.calendar.enabled, cfg.calendar.hide_past, cfg.calendar.agenda_days, limit);
        let key = (generation, fmt::local_stamp(now, false), selected, o, opts);
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        let today = now.date_naive();
        let is_today = selected == today;
        let has_sources = cfg.calendar.enabled && store.as_ref().is_some_and(|s| s.read(cx).has_sources());
        // Today is "what's next"; any other day is that day.
        let (from, to) = if is_today { (today, today + TimeDelta::days(i64::from(cfg.calendar.agenda_days.max(1)))) } else { (selected, selected + TimeDelta::days(1)) };
        let events: Vec<Occurrence> = match (has_sources, store.clone(), local_midnight(from), local_midnight(to)) {
            (true, Some(store), Some(from), Some(to)) => {
                store.read(cx).between(from, to).into_iter().filter(|e| !(is_today && cfg.calendar.hide_past && e.end <= *now)).take(usize::try_from(limit).unwrap_or(0)).collect()
            }
            _ => Vec::new(),
        };
        let pattern = cfg.datetime.automatic_time(cfg.general.clock_24h, false);
        let time = |at: &DateTime<Local>| o.num(&fmt::format_with(at, &pattern, "%H:%M"));
        self.rows = events
            .iter()
            .map(|e| {
                let day = e.start.date_naive().max(from);
                // Rows of a later day say which; the selected day's say until when.
                let sub: SharedString = if day != selected {
                    if days::days_from(today, day) == 1 { t("Tomorrow").into() } else { o.num(&fmt::localized(&day, t("%a %-d %b"))) }
                } else if e.all_day {
                    SharedString::default()
                } else {
                    time(&e.end)
                };
                AgendaRow {
                    time: if e.all_day { t("All day").into() } else { time(&e.start) },
                    sub,
                    title: e.summary.clone().into(),
                    detail: e.location.clone().into(),
                    turn: e.source as u32 * TURN_MEMORY,
                    now: !e.all_day && e.start <= *now && *now < e.end,
                }
            })
            .collect();
        self.show = has_sources || !is_today;
        if is_today {
            self.title = t("Upcoming").into();
        } else {
            self.title = o.num(&fmt::localized(&selected, t("%A, %-d %B")));
        }
        self.empty = if !has_sources {
            t("No calendars yet: add one in Studio → Date, time & location").into()
        } else if is_today {
            t("Nothing coming up").into()
        } else {
            t("Nothing scheduled").into()
        };
        // The giant sub-line (the selected day's first event) and the
        // strip (anchored on now): today's events, in progress first.
        let during = |from: NaiveDate, to: NaiveDate| -> Vec<Occurrence> {
            match (has_sources, store.clone(), local_midnight(from), local_midnight(to)) {
                (true, Some(store), Some(f), Some(t)) => store.read(cx).between(f, t),
                _ => Vec::new(),
            }
        };
        let today_events = during(today, today + TimeDelta::days(1));
        let selected_events = if selected == today { today_events.clone() } else { during(selected, selected + TimeDelta::days(1)) };
        self.subline = if !has_sources {
            t("No calendars yet").into()
        } else if let Some(ev) = first_timed(&selected_events) {
            tf("First event at {time}", &[("time", &time(&ev.start))]).into()
        } else if !selected_events.is_empty() {
            t("All-day events").into()
        } else {
            t("A free day").into()
        };
        let timed_today: Vec<&Occurrence> = today_events.iter().filter(|e| !e.all_day).collect();
        if !has_sources {
            self.strip_eye = t("Local time").into();
            self.strip_pill = t("Add a calendar in Studio").into();
        } else if let Some(ev) = timed_today.iter().find(|e| e.start <= *now && *now < e.end) {
            self.strip_eye = tf("Now · until {time}", &[("time", &time(&ev.end))]).into();
            self.strip_pill = ev.summary.clone().into();
        } else if let Some(ev) = timed_today.iter().find(|e| e.start > *now) {
            self.strip_eye = tf("Next up · {time}", &[("time", &time(&ev.start))]).into();
            self.strip_pill = ev.summary.clone().into();
        } else {
            self.strip_eye = t("Local time").into();
            self.strip_pill = t("Nothing coming up").into();
        }
        self.strip_side_eye = fmt::localized(&today, "%a %-d %b").into();
        if has_sources {
            self.strip_side_big = today_events.len().to_string().into();
            self.strip_side_sub = t("Events today").into();
        } else {
            self.strip_side_big = today.ordinal().to_string().into();
            self.strip_side_sub = t("Day of year").into();
        }
    }

    /// The section's height: its eyebrow, the gap, and the rows (or the
    /// empty pill).
    fn height(&self) -> f32 {
        let n = self.rows.len();
        let body = if n == 0 { AGENDA_EMPTY_MIN_PX } else { n as f32 * AGENDA_ROW_PX + (n - 1) as f32 * AGENDA_ROW_GAP_PX };
        EYEBROW_H_PX + AGENDA_GAP_PX + body
    }
}

/// Everything one panel caches between frames.
#[derive(Default)]
struct Cache {
    hero: HeroText,
    grid: Grid,
    dots: Dots,
    agenda: Agenda,
}

fn month_height() -> f32 {
    CARD_PAD_PX * 2.0 + TITLE_ROW_PX + HEAD_GAP_PX + WEEKDAY_ROW_PX + GRID_WEEKS as f32 * DISC_H_PX + (GRID_WEEKS - 1) as f32 * WEEK_GAP_PX
}

/// A tonal card: Material's grouped content surface over a flat palette
/// fill, with the shared card corners, elevation and grain.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    use crate::components::surfaces::{CardSurface as _, Fill};
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS_PX), Fill(fill, None), rim(palette), palette)
}

/// A mono eyebrow with its figure at the right (the poster's section row).
fn eyebrow_row(label: String, fig: Option<String>, mono: &SharedString, palette: &MandaraPalette) -> Div {
    div()
        .h(px(EYEBROW_H_PX))
        .flex_none()
        .row()
        .items_center()
        .justify_between()
        .child(
            div()
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(label.to_uppercase()),
        )
        .when_some(fig, |el, fig| {
            el.child(
                div()
                    .font_family(mono.clone())
                    .font_features(tabular_nums())
                    .text_size(px(text::CAPTION))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.on_surface.hsla())
                    .child(ltr_isolate(&fig)),
            )
        })
}

/// The pastel tick under a giant word's halves.
fn tick(color: Color) -> Div {
    div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(color.hsla())
}

/// A bare filled shape (the strip's decorative sunny), painted into its
/// box without a glyph.
fn shape_div(shape: mandara_core::shape::Shape, side: f32, fill: Color) -> Div {
    div().relative().size(px(side)).flex_none().child(
        canvas(
            move |_, _, _| {},
            move |b, _, window, _| {
                if let Some(path) = shape.gpui_path(b.origin, f32::from(b.size.width), f32::from(b.size.height)) {
                    window.paint_path(path, fill.hsla());
                }
            },
        )
        .absolute()
        .inset_0(),
    )
}

/// The strip's statement pill: contrasting fill, one line naming the
/// event (truncated inside its slot when the line runs long).
fn strip_pill(text: String, fill: Color, ink: Color) -> Div {
    div()
        .min_w(px(0.0))
        .overflow_hidden()
        .rounded_full()
        .bg(fill.hsla())
        .px(px(STRIP_PILL_PAD_X_PX))
        .py(px(tokens::SM))
        .child(div().min_w(px(0.0)).truncate().text_size(px(STRIP_PILL_TEXT_PX)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).child(text))
}

/// The header row: the clock badge, the eyebrow with the local timezone
/// under it, and — whenever another day is picked — the way back to
/// today as a pill.
fn header(h: &HeroText, away: bool, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
    let accent = readable(palette.primary, palette);
    div()
        .h(px(HEADER_H_PX))
        .flex_none()
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .child(shape_badge("clock", HEADER_BADGE_PX, BADGE_APP, 0, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .whitespace_nowrap()
                        .truncate()
                        .child(t("Date & time").to_uppercase()),
                )
                .child(
                    div()
                        .mt(px(HEADER_SUB_GAP_PX))
                        .text_size(px(text::BODY_S))
                        .text_color(palette.on_surface_variant.with_alpha(MUTED_ALPHA).hsla())
                        .whitespace_nowrap()
                        .truncate()
                        .child(h.tz_line.clone()),
                ),
        )
        .when(away, |el| {
            el.child(pill_button("cal-today", Some("undo"), t("Today"), accent, palette, |_, cx| {
                go_to(Local::now().date_naive(), cx)
            }))
        })
        .into_any_element()
}

/// The giant word: the selected day's weekday → day number at poster
/// size, its ISO week as the eyebrow figure, and its first event (the
/// agenda's `subline`) in the sub-row against the relative word.
fn giant(h: &HeroText, subline: &str, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let chars = h.weekday.chars().count() + h.day_number.chars().count() + 4;
    let inner_w = PANEL_W_PX - PAD_PX * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let giant_h = size_px * GIANT_LEADING;
    let right = readable(palette.primary, palette);
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(t("Selected day").to_string(), Some(h.week_fig.to_string()), mono, palette))
        .child(
            div()
                .mt(px(GIANT_EYEBROW_GAP_PX))
                .h(px(giant_h))
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .font_family(UNBOUNDED)
                .text_size(px(size_px))
                .line_height(px(giant_h))
                .font_weight(FontWeight::BLACK)
                .child(div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(h.weekday.clone()))
                .child(div().flex_none().text_color(right.hsla()).child("→"))
                .child(div().flex_none().whitespace_nowrap().text_color(right.hsla()).child(ltr_isolate(&h.day_number))),
        )
        .child(
            div()
                .mt(px(SUBROW_GAP_PX))
                .h(px(SUBROW_H_PX))
                .flex_none()
                .row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(tick(right))
                        .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(subline.to_string())),
                )
                .child(
                    div()
                        .flex_none()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(h.relative.to_uppercase()),
                ),
        );
    let hgt = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + giant_h + SUBROW_GAP_PX + SUBROW_H_PX;
    (el.into_any_element(), hgt)
}

/// The primary strip, anchored on now: the ticking clock with its
/// seconds, the event in progress (or next up today) in its pill, and
/// today's event count at the right. A long event title drops the pill
/// under the clock instead of squeezing it.
fn strip_el(a: &Agenda, h: &HeroText, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let fill = palette.primary;
    let ink = palette.on_primary;
    let on_tint = ink.with_alpha(STRIP_TINT_ALPHA);
    let big = h.hh_mm.to_string();
    let big_w = big.chars().count() as f32 * STRIP_BIG_PX * STRIP_BIG_CHAR_W + h.seconds.chars().count() as f32 * SECONDS_TEXT_PX * STRIP_SECS_CHAR_W;
    let pill_w = a.strip_pill.chars().count() as f32 * STRIP_PILL_TEXT_PX * STRIP_PILL_CHAR_W + STRIP_PILL_PAD_X_PX * 2.0;
    let inner_w = PANEL_W_PX - PAD_PX * 2.0 - STRIP_PAD_PX * 2.0;
    let wrapped = big_w + tokens::MD + pill_w + STRIP_SIDE_EST_W > inner_w;
    let pill = strip_pill(a.strip_pill.to_string(), palette.on_primary, palette.primary);
    let big_el = div()
        .flex_none()
        .row()
        .items_end()
        .gap(px(tokens::XS))
        .font_features(tabular_nums())
        .child(
            div()
                .flex_none()
                .font_family(UNBOUNDED)
                .text_size(px(STRIP_BIG_PX))
                .line_height(px(STRIP_BIG_ROW_H_PX))
                .font_weight(FontWeight::BLACK)
                .text_color(ink.hsla())
                .child(ltr_isolate(&big)),
        )
        .child(
            div()
                .pb(px(SECONDS_BASELINE_PX))
                .text_size(px(SECONDS_TEXT_PX))
                .line_height(px(SECONDS_TEXT_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(ink.with_alpha(SECONDS_ALPHA).hsla())
                .child(h.seconds.clone()),
        );
    let eyebrow_el = div()
        .h(px(STRIP_EYEBROW_H_PX))
        .flex_none()
        .font_family(mono.clone())
        .text_size(px(text::CAPTION))
        .font_weight(FontWeight::BOLD)
        .text_color(on_tint.hsla())
        .whitespace_nowrap()
        .truncate()
        .child(a.strip_eye.to_uppercase());
    let main_h = if wrapped { STRIP_MAIN_WRAPPED_H_PX } else { STRIP_MAIN_H_PX };
    let (bigrow_children, pill_row): (Vec<AnyElement>, Option<AnyElement>) = if wrapped {
        (
            vec![big_el.into_any_element()],
            Some(
                div()
                    .mt(px(STRIP_PILL_GAP_PX))
                    .h(px(STRIP_PILL_ROW_H_PX))
                    .flex_none()
                    .row()
                    .items_center()
                    .child(div().flex_1().min_w(px(0.0)).flex().child(pill))
                    .into_any_element(),
            ),
        )
    } else {
        (vec![big_el.into_any_element(), div().flex_1().min_w(px(0.0)).flex().child(pill).into_any_element()], None)
    };
    let mut main_children: Vec<AnyElement> = vec![
        eyebrow_el.into_any_element(),
        div()
            .mt(px(tokens::XS))
            .h(px(STRIP_BIG_ROW_H_PX))
            .flex_none()
            .row()
            .items_center()
            .gap(px(tokens::MD))
            .children(bigrow_children)
            .into_any_element(),
    ];
    if let Some(row) = pill_row {
        main_children.push(row);
    }
    let main = div().flex_1().min_w(px(0.0)).h(px(main_h)).flex().flex_col().children(main_children);
    let side = div()
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .child(
            div()
                .h(px(STRIP_EYEBROW_H_PX))
                .flex_none()
                .font_family(mono.clone())
                .text_size(px(STRIP_SIDE_SUB_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(on_tint.hsla())
                .whitespace_nowrap()
                .child(a.strip_side_eye.to_uppercase()),
        )
        .child(
            div()
                .mt(px(tokens::XS))
                .flex_none()
                .font_family(UNBOUNDED)
                .text_size(px(STRIP_SIDE_BIG_PX))
                .line_height(px(STRIP_SIDE_BIG_PX))
                .font_weight(FontWeight::BLACK)
                .font_features(tabular_nums())
                .text_color(ink.hsla())
                .child(ltr_isolate(&a.strip_side_big)),
        )
        .child(
            div()
                .mt(px(tokens::XS))
                .flex_none()
                .font_family(mono.clone())
                .text_size(px(STRIP_SIDE_SUB_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(on_tint.hsla())
                .whitespace_nowrap()
                .child(a.strip_side_sub.to_uppercase()),
        );
    let strip_h = STRIP_PAD_PX * 2.0 + main_h.max(STRIP_SIDE_H_PX);
    let el = div()
        .relative()
        .overflow_hidden()
        .h(px(strip_h))
        .flex_none()
        .rounded(px(crate::style::radius(STRIP_RADIUS_PX)))
        .bg(fill.hsla())
        .child(
            shape_div(mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                .absolute()
                .right(px(-STRIP_SUNNY_BLEED_PX))
                .top(px(-STRIP_SUNNY_BLEED_PX)),
        )
        .child(div().relative().h_full().p(px(STRIP_PAD_PX)).row().items_center().child(main).child(side));
    (el.into_any_element(), strip_h)
}

/// One segment of the month's connected navigation group: a pill inside the
/// group's track, so the two arrows read as one control.
fn nav_button(id: &'static str, glyph: &'static str, palette: &MandaraPalette, on_click: impl Fn(&mut App) + 'static) -> AnyElement {
    use crate::components::buttons::{Ink, designed};
    let hover = wash(WASH_SOFT, palette);
    let el = div().id(id).size(px(NAV_BTN_PX)).flex_none();
    designed(el, id, NAV_BTN_PX, true, Ink { bg: None, hover, outline: None }, Some(palette), |el| el.rounded_full().hover(move |s| s.bg(hover.hsla())))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(icon(crate::bidi::dir_icon(glyph), NAV_ICON_PX, palette.on_surface_variant))
        .on_click(move |_, _, cx| on_click(cx))
        .into_any_element()
}

/// What the grid needs to draw a frame.
struct GridFrame<'a> {
    grid: &'a Grid,
    dots: &'a Dots,
    today: NaiveDate,
    selected: NaiveDate,
    slide: f32,
    week_numbers: bool,
}

fn month_card(g: GridFrame<'_>, palette: &MandaraPalette, _cx: &App) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let weekend_ink = readable(palette.tertiary, palette);
    let rtl = crate::bidi::rtl();
    let shift = px(g.slide * SLIDE_PX * if rtl { -1.0 } else { 1.0 });
    let fade = (1.0 - g.slide.abs() * SLIDE_FADE).clamp(0.0, 1.0);
    let disc_h = DISC_H_PX;

    // The title row: the month (sliding with the page) and the connected
    // prev / next group. (The way back to today is the header's pill.)
    let title = div()
        .h(px(TITLE_ROW_PX))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .relative()
                .left(shift)
                .opacity(fade)
                .font_features(tabular_nums())
                .text_size(px(text::TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.on_surface.hsla())
                .whitespace_nowrap()
                .truncate()
                .child(g.grid.title.clone()),
        )
        .child(
            div()
                .h(px(NAV_GROUP_H_PX))
                .flex_none()
                .rounded_full()
                .bg(palette.surface_container_high.hsla())
                .p(px(NAV_GROUP_PAD_PX))
                .row()
                .items_center()
                .gap(px(NAV_GAP_PX))
                .child(nav_button("cal-prev", "chevron-left", palette, |cx| turn(-1, cx)))
                .child(nav_button("cal-next", "chevron-right", palette, |cx| turn(1, cx))),
        );
    let header = div()
        .h(px(WEEKDAY_ROW_PX))
        .mt(px(HEAD_GAP_PX))
        .row()
        .items_center()
        .when(g.week_numbers, |el| el.child(div().w(px(WEEK_COL_PX + tokens::XS)).flex_none()))
        .children(g.grid.weekdays.iter().map(|(label, weekend)| {
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .justify_center()
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if *weekend { weekend_ink.with_alpha(MUTED_ALPHA) } else { palette.on_surface_variant.with_alpha(MUTED_ALPHA) }.hsla())
                .whitespace_nowrap()
                .child(label.clone())
        }));

    let selected_fill = palette.surface_container_high;
    let hover_fill = wash(WASH_SOFT, palette);
    let selected_hover = accent.with_alpha(alpha(TINT_HOVER, palette));
    let cells = g.grid.cells.iter().enumerate().map(|(i, c)| {
        let dots: &[Option<Color>] = g.dots.cells.get(i).map_or(&[], |d| d.as_slice());
        let (is_today, is_sel) = (c.date == g.today, c.date == g.selected);
        let ink = if is_today {
            palette.on_primary
        } else if c.weekend {
            weekend_ink
        } else {
            palette.on_surface
        };
        let ink = if c.in_month || is_today { ink } else { ink.with_alpha(OTHER_MONTH_ALPHA) };
        let dot_ink = if is_today { Some(palette.on_primary) } else { None };
        let date = c.date;
        div()
            .id(("cal-day", i))
            .relative()
            .flex_1()
            .min_w(px(0.0))
            .h(px(disc_h))
            .rounded_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .font_features(tabular_nums())
            .text_color(ink.hsla())
            .when(is_today, |el| el.bg(palette.primary.hsla()).font_weight(FontWeight::SEMIBOLD))
            .when(is_sel && !is_today, |el| {
                el.bg(selected_fill.hsla())
                    .border(px(RING_PX))
                    .border_color(accent.hsla())
                    .rounded(px(crate::style::radius(SELECTED_RADIUS_PX)))
                    .font_weight(FontWeight::SEMIBOLD)
                    .hover(move |s| s.bg(selected_hover.hsla()))
            })
            .when(!is_sel && !is_today, |el| el.hover(move |s| s.bg(hover_fill.hsla())))
            .child(div().text_size(px(text::BODY_S)).line_height(px(text::BODY_S + tokens::XS)).child(c.label.clone()))
            .when(!dots.is_empty(), |el| {
                el.child(div().absolute().bottom(px(DOT_BOTTOM_PX)).left_0().right_0().flex().justify_center().gap(px(DOT_GAP_PX)).children(dots.iter().map(|d| {
                    let col = dot_ink.unwrap_or_else(|| d.map_or(accent, |d| readable(d, palette)));
                    div().size(px(DOT_PX)).rounded_full().bg(col.with_alpha(col.alpha() * if c.in_month || is_today { 1.0 } else { OTHER_MONTH_ALPHA }).hsla())
                })))
            })
            .on_click(move |_, _, cx| go_to(date, cx))
    });
    let mut cells = cells.collect::<Vec<_>>().into_iter();
    let rows = (0..GRID_WEEKS).map(|_| div().row().gap(px(WEEK_GAP_PX)).h(px(disc_h)).children(cells.by_ref().take(WEEK_DAYS)));
    let weeks = g.week_numbers.then(|| {
        div()
            .w(px(WEEK_COL_PX))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(WEEK_GAP_PX))
            .rounded(px(crate::style::radius(INNER_RADIUS_PX)))
            .bg(palette.surface_container_high.hsla())
            .children(g.grid.weeks.iter().map(|w| {
                div()
                    .h(px(disc_h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(text::LABEL))
                    .font_features(tabular_nums())
                    .text_color(palette.on_surface_variant.with_alpha(WEEK_NUMBER_ALPHA).hsla())
                    .child(w.clone())
            }))
    });
    let body = div()
        .row()
        .gap(px(tokens::XS))
        .when_some(weeks, |el, w| el.child(w))
        .child(div().flex_1().min_w(px(0.0)).relative().left(shift).opacity(fade).flex().flex_col().gap(px(WEEK_GAP_PX)).children(rows));

    tonal_card(palette.surface_container_low, palette)
        .id("cal-month")
        .p(px(CARD_PAD_PX))
        .flex()
        .flex_col()
        .on_scroll(|e, _, cx| wheel(e, cx))
        .child(title)
        .child(header)
        .child(body)
        .into_any_element()
}

/// The agenda section: a mono eyebrow over separated pill rows (or the
/// empty pill), flat on the panel like the poster's other sections.
fn agenda_section(a: &Agenda, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
    let muted = palette.on_surface_variant.hsla();
    let head = div()
        .h(px(EYEBROW_H_PX))
        .flex_none()
        .row()
        .items_center()
        .child(
            div()
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .whitespace_nowrap()
                .truncate()
                .child(a.title.to_uppercase()),
        );
    let body = if a.rows.is_empty() {
        div()
            .mt(px(AGENDA_GAP_PX))
            .h(px(AGENDA_EMPTY_MIN_PX))
            .flex_none()
            .px(px(AGENDA_ROW_PAD_R_PX))
            .rounded(px(crate::style::radius(AGENDA_EMPTY_RADIUS_PX)))
            .bg(palette.surface_container.hsla())
            .row()
            .items_center()
            .gap(px(tokens::SM))
            .child(
                div()
                    .size(px(EMPTY_SEAT_PX))
                    .flex_none()
                    .rounded(px(crate::style::radius(INNER_RADIUS_PX)))
                    .bg(palette.surface_container_high.hsla())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("calendar", EMPTY_SEAT_ICON_PX, palette.on_surface_variant)),
            )
            .child(div().flex_1().min_w(px(0.0)).text_size(px(text::BODY_S)).line_height(gpui::relative(EMPTY_LEADING)).text_color(muted).child(a.empty.clone()))
            .into_any_element()
    } else {
        div()
            .mt(px(AGENDA_GAP_PX))
            .flex()
            .flex_col()
            .gap(px(AGENDA_ROW_GAP_PX))
            .children(a.rows.iter().map(|r| agenda_row(r, palette, mono)))
            .into_any_element()
    };
    div().flex().flex_col().child(head).child(body).into_any_element()
}

/// A small tonal status pill: a leading dot and its word, so the state never
/// reads by colour alone.
fn badge(label: SharedString, tint: Color, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(BADGE_H_PX))
        .px(px(BADGE_PAD_PX))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .gap(px(tokens::XS))
        .bg(tint.with_alpha(alpha(TINT_FILL, palette)).hsla())
        .text_size(px(BADGE_TEXT_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .font_features(tabular_nums())
        .text_color(tint.hsla())
        .whitespace_nowrap()
        .child(div().size(px(BADGE_DOT_PX)).flex_none().rounded_full().bg(tint.hsla()))
        .child(label)
        .into_any_element()
}

/// One agenda pill row: the calendar's shape badge, the mono time
/// column, the event, and — while it runs — a ring and the Now badge.
fn agenda_row(r: &AgendaRow, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
    let muted = palette.on_surface_variant.hsla();
    let now_tint = readable(palette.success_emerald, palette);
    div()
        .h(px(AGENDA_ROW_PX))
        .flex_none()
        .pl(px(AGENDA_ROW_PAD_L_PX))
        .pr(px(AGENDA_ROW_PAD_R_PX))
        .rounded_full()
        .when(r.now, |el| el.bg(palette.surface_container_high.hsla()).border(px(NOW_RING_PX)).border_color(now_tint.hsla()))
        .when(!r.now, |el| el.bg(palette.surface_container.hsla()))
        .row()
        .items_center()
        .gap(px(AGENDA_ROW_INNER_GAP_PX))
        .child(shape_badge("calendar", AGENDA_BADGE_PX, BADGE_CALENDAR, r.turn, palette))
        .child(
            div()
                .w(px(AGENDA_TIME_W_PX))
                .flex_none()
                .flex()
                .flex_col()
                .cross_start()
                .font_family(mono.clone())
                .font_features(tabular_nums())
                .child(div().text_size(px(AGENDA_TIME_TEXT_PX)).font_weight(FontWeight::BOLD).text_color(palette.on_surface.hsla()).whitespace_nowrap().truncate().child(r.time.clone()))
                .when(!r.sub.is_empty(), |el| el.child(div().text_size(px(text::LABEL)).text_color(muted).whitespace_nowrap().truncate().child(r.sub.clone()))),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).whitespace_nowrap().truncate().child(r.title.clone()))
                .when(!r.detail.is_empty(), |el| el.child(div().text_size(px(text::LABEL)).text_color(muted).whitespace_nowrap().truncate().child(r.detail.clone()))),
        )
        .when(r.now, |el| el.child(badge(t("Now").into(), now_tint, palette)))
        .into_any_element()
}

/// The footer's hint line: the keys in the ink, their words muted.
fn footer(palette: &MandaraPalette) -> AnyElement {
    let ink = palette.on_surface.hsla();
    let muted = palette.on_surface_variant.hsla();
    let key = |label: &'static str| div().flex_none().text_size(px(FOOTER_TEXT_PX)).font_weight(FontWeight::BOLD).text_color(ink).whitespace_nowrap().child(label);
    let word = |label: SharedString| div().flex_none().text_size(px(FOOTER_TEXT_PX)).text_color(muted).whitespace_nowrap().child(label);
    let sep = || div().flex_none().text_size(px(FOOTER_TEXT_PX)).text_color(muted).child("·");
    div()
        .h(px(FOOTER_H_PX))
        .flex_none()
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .child(key("← → ↑ ↓"))
        .child(word(t("move").into()))
        .child(sep())
        .child(key("PgUp/PgDn"))
        .child(word(t("month").into()))
        .child(sep())
        .child(key("T"))
        .child(word(t("today").into()))
        .child(sep())
        .child(key("Esc"))
        .child(word(t("closes").into()))
        .into_any_element()
}

/// Builds the panel's render function. `size` receives the height the
/// content needs (the host morphs to it).
pub(super) fn view(p: PanelCx, size_cell: Rc<Cell<Size<Pixels>>>, focus: FocusHandle) -> impl Fn(&MandaraPalette, &mut Window, &mut App) -> AnyElement + 'static {
    let cache = RefCell::new(Cache::default());
    let watch = RefCell::new(OpenWatch::default());
    move |palette, window, cx| {
        let now = Local::now();
        redraw_in(until_next_tick(&now, true), window, cx);
        let frame = Instant::now();
        // A new opening: back to today, and take the keyboard.
        if watch.borrow_mut().frame(frame, p.progress()) {
            opened();
            focus.focus(window, cx);
        }
        let n = nav();
        let (view, selected, slide) = {
            let mut s = n.borrow_mut();
            s.views.track(window);
            if s.slide.is_animating() {
                let dt = s.clock.tick(frame);
                s.slide.step(dt);
                if s.slide.is_animating() {
                    window.request_animation_frame();
                } else {
                    s.clock.idle();
                }
            }
            (s.view, s.selected, s.slide.value())
        };

        let cfg = crate::state::config(cx).read(cx).snapshot();
        let o = Opts::of(&cfg, cx);
        let big_clock = cfg.datetime.big_clock_pattern(cfg.general.clock_24h);
        let mut c = cache.borrow_mut();
        let c = &mut *c;
        c.hero.update(&now, selected, o, big_clock);
        c.grid.update(view, o);
        c.dots.update(days::grid_start(view, o.week_start), &cfg, cx);
        c.agenda.update(&now, selected, o, &cfg, cx);

        let week_numbers = cfg.datetime.week_numbers;
        let mono = fonts(cx).mono;
        let today = now.date_naive();
        let away = selected != today;
        let (giant_el, giant_h) = giant(&c.hero, &c.agenda.subline, palette, &mono);
        let (strip_el_v, strip_h) = strip_el(&c.agenda, &c.hero, palette, &mono);
        let agenda_h = if c.agenda.show { c.agenda.height() } else { 0.0 };
        let blocks_h = HEADER_H_PX + giant_h + strip_h + month_height() + agenda_h + FOOTER_H_PX;
        let gaps = if c.agenda.show { 5.0 } else { 4.0 } * GAP_PX;
        let want = size(px(PANEL_W_PX + if week_numbers { WEEK_COL_PX } else { 0.0 }), px(PAD_PX * 2.0 + blocks_h + gaps));
        if size_cell.get() != want {
            size_cell.set(want);
        }
        let frame = GridFrame { grid: &c.grid, dots: &c.dots, today, selected, slide, week_numbers };
        div()
            .id("clock-panel")
            .size_full()
            .p(px(PAD_PX))
            .flex()
            .flex_col()
            .gap(px(GAP_PX))
            .track_focus(&focus)
            .on_key_down(|e: &KeyDownEvent, _, cx| {
                if key(e, cx) {
                    cx.stop_propagation();
                }
            })
            .child(reveal(&p, 0, header(&c.hero, away, palette, &mono)))
            .child(reveal(&p, 1, giant_el))
            .child(reveal(&p, 2, strip_el_v))
            .child(reveal(&p, 3, month_card(frame, palette, cx)))
            .when(c.agenda.show, |el| el.child(reveal(&p, 4, agenda_section(&c.agenda, palette, &mono))))
            .child(footer(palette))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_add_up() {
        let mut a = Agenda::default();
        assert_eq!(a.height(), EYEBROW_H_PX + AGENDA_GAP_PX + AGENDA_EMPTY_MIN_PX, "an empty day keeps one line");
        a.rows = (0..3).map(|_| AgendaRow { time: "".into(), sub: "".into(), title: "".into(), detail: "".into(), turn: 0, now: false }).collect();
        assert_eq!(a.height(), EYEBROW_H_PX + AGENDA_GAP_PX + AGENDA_ROW_PX * 3.0 + AGENDA_ROW_GAP_PX * 2.0);
    }

    #[test]
    fn first_timed_event_wins_over_all_day() {
        use chrono::{TimeZone as _, Timelike as _};
        let at = |h: u32, all_day: bool| {
            let t = Local.with_ymd_and_hms(2026, 12, 25, h, 0, 0).single().unwrap();
            Occurrence { uid: String::new(), summary: String::new(), location: String::new(), start: t, end: t, all_day, alarms: Vec::new(), source: 0 }
        };
        let events = vec![at(0, true), at(9, false), at(20, false)];
        assert_eq!(first_timed(&events).map(|e| e.start.hour()), Some(9));
        assert!(first_timed(&[at(0, true)]).is_none());
        assert!(first_timed(&[]).is_none());
    }

    #[test]
    fn giant_follows_the_selected_day() {
        use chrono::TimeZone as _;
        // Saturday 12 December 2026, 17:09 — the day in the screenshot.
        let now = Local.with_ymd_and_hms(2026, 12, 12, 17, 9, 14).single().unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        let picked = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        let mut h = HeroText::default();
        h.update(&now, picked, opts(), "%H:%M");
        assert_eq!(h.weekday.as_ref(), "Friday");
        assert_eq!(h.day_number.as_ref(), "25", "the giant numbers the picked day, not today");
        assert_eq!(h.week_fig.as_ref(), "52 / 53");
        assert_eq!(h.relative.as_ref(), "In 13 days");
        assert_eq!(h.hh_mm.as_ref(), "17:09", "the strip clock itself stays on now");
        // Back to today in the same minute: the cache must not keep Friday.
        h.update(&now, today, opts(), "%H:%M");
        assert_eq!(h.weekday.as_ref(), "Saturday");
        assert_eq!(h.day_number.as_ref(), "12");
        assert_eq!(h.week_fig.as_ref(), "50 / 53");
        assert_eq!(h.relative.as_ref(), "Today");
    }

    #[test]
    fn an_opening_is_seen_once() {
        let mut w = OpenWatch::default();
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        assert!(w.frame(at(0), 0.0), "the first frame opens");
        assert!(!w.frame(at(10), 0.1) && !w.frame(at(20), 0.6) && !w.frame(at(30), 1.0), "the rest of the morph does not");
        assert!(!w.frame(at(1030), 1.0), "nor does the once-a-second tick");
        // Closing, then opening again straight away.
        assert!(!w.frame(at(1040), 0.5) && !w.frame(at(1050), 0.05));
        assert!(w.frame(at(1100), 0.1), "growing again is a new opening");
        assert!(!w.frame(at(1110), 0.3));
        // Closed for a while: the next frame opens even at full size.
        assert!(w.frame(at(9000), 1.0));
    }

    #[test]
    fn keys_follow_the_reading_direction() {
        assert_eq!(key_step("right", false, false), Some(Step::Days(1)));
        assert_eq!(key_step("right", false, true), Some(Step::Days(-1)), "right goes back in a right-to-left calendar");
        assert_eq!(key_step("down", false, false), Some(Step::Days(7)));
        assert_eq!(key_step("pageup", false, false), Some(Step::Months(-1)));
        assert_eq!(key_step("pagedown", true, false), Some(Step::Months(YEAR_MONTHS)));
        assert_eq!(key_step("home", false, false), Some(Step::Today));
        assert_eq!(key_step("escape", false, false), None, "Esc still closes the panel");
    }

    fn opts() -> Opts {
        Opts {
            week_start: 0,
            weekend: mandara_config::desktop::Weekend::Auto.days_from_monday(false),
            lang: mandara_i18n::Lang::En,
            locale: chrono::Locale::en_US,
        }
    }

    #[test]
    fn grid_labels_weeks_and_weekends() {
        let mut g = Grid::default();
        let nov = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
        g.update(nov, opts());
        assert_eq!(g.cells.len(), GRID_DAYS);
        assert_eq!(g.title.as_ref(), "November 2026");
        assert_eq!(g.weekdays.iter().map(|(l, _)| l.as_ref()).collect::<String>(), "MTWTFSS");
        assert_eq!(g.weekdays.iter().filter(|(_, w)| *w).count(), 2);
        // Mon 26 Oct opens the page; Sun 1 Nov closes its first week.
        assert_eq!((g.cells[0].label.as_ref(), g.cells[0].in_month), ("26", false));
        assert!(g.cells[6].in_month && g.cells[6].weekend);
        assert_eq!(g.weeks.first().map(|w| w.as_ref()), Some("44"));
    }

    #[test]
    fn navigation_turns_months_and_holds_for_goto() {
        let n = nav();
        let start = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
        {
            let mut s = n.borrow_mut();
            s.selected = start;
            s.view = days::month_start(start);
        }
        // `go_to` without an App: mirror its state change.
        let next = days::add_months(start, 1);
        {
            let mut s = n.borrow_mut();
            let dir = days::months_between(s.view, days::month_start(next)).signum() as f32;
            s.selected = next;
            s.view = days::month_start(next);
            s.slide.snap_to(dir);
            s.slide.set_target(0.0);
            assert!(s.slide.is_animating(), "a new month slides in");
            s.hold = true;
        }
        opened();
        assert_eq!(selected(), next, "an opening after goto keeps the day");
        opened();
        assert_eq!(selected(), Local::now().date_naive(), "the next opening is back to today");
    }
}
