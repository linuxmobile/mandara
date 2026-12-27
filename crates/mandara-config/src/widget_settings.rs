//! Which text controls affect a widget's current layout.

use crate::desktop_widgets::{Chrome, ClockFace, DateLayout, DateStyle, Look, Plate, WidgetKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alignment {
    Content,
    Header,
    Fixed,
}

pub trait TextControls {
    fn alignment(&self) -> Alignment;
    fn has_text(&self) -> bool;
    fn has_foreground(&self) -> bool;
    fn has_calendar(&self) -> bool;
}

fn header(look: &Look) -> bool {
    !look.header.trim().is_empty() && matches!(look.chrome, Chrome::None | Chrome::Tape)
}

impl WidgetKind {
    /// This widget draws its own complete face or container (a clock dial,
    /// a media player's body), so the generic plate, outline and chrome
    /// drawn around the whole widget only duplicate it. Frame/shape
    /// settings must not be offered for these.
    pub fn paints_own_face(&self) -> bool {
        match self {
            Self::Clock(clock) => clock.face.own_face(),
            Self::Media(_) => true,
            // Tile widgets: every element already is a filled shape, so a
            // plate drawn around the whole widget only duplicates them.
            Self::Countdown(_) | Self::Stats(_) => true,
            // Cards that paint their whole surface themselves.
            Self::WorldClock(_) | Self::Tasks(_) | Self::Productivity(_) => true,
            // The hero weather paints its own two-pane card.
            Self::Weather(_) => true,
            Self::Date(d) => d.layout == DateLayout::Week,
            _ => false,
        }
    }
}

impl TextControls for WidgetKind {
    fn has_calendar(&self) -> bool {
        // The stacked headline shows no date at all, so it has no calendar
        // control to offer.
        matches!(self, Self::Clock(clock) if clock.face != ClockFace::Headline)
            || matches!(self, Self::Countdown(_))
    }
    fn alignment(&self) -> Alignment {
        // The hero weather card fixes every line in its two panes, the
        // week strip fixes its card, pill and columns, the to-do and
        // notes card fixes its pills and rows (its painter takes no
        // align), and the system stats tiles fix their badge, percent
        // and label (their painter takes no align either), and all of
        // them paint their own face, so no header alignment can reach
        // any of them: always the honest locked control.
        if matches!(self, Self::Weather(_)) || matches!(self, Self::Date(d) if d.layout == DateLayout::Week) || matches!(self, Self::Tasks(_)) || matches!(self, Self::Productivity(_)) || matches!(self, Self::Stats(_)) {
            return Alignment::Fixed;
        }
        let content = match self {
            Self::Clock(clock) => {
                // The analog pill row aligns even with the date off,
                // when it carries the weather alone.
                clock.face == ClockFace::Analog && (clock.date || (clock.analog.date_style == DateStyle::Pill && clock.weather))
            }
            _ => false,
        };
        if content {
            Alignment::Content
        } else if self.look().is_some_and(header) {
            Alignment::Header
        } else {
            Alignment::Fixed
        }
    }

    fn has_foreground(&self) -> bool {
        true
    }

    fn has_text(&self) -> bool {
        let content = !matches!(self, Self::Card(_));
        content
            || self.look().is_some_and(|look| {
                !look.header.trim().is_empty()
                    || (look.chrome == Chrome::Window && look.plate != Plate::None)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop_widgets::{ClockWidget, CountdownWidget, DateWidget, StatsWidget, TasksWidget, WorldClockWidget};
    #[test]
    fn time_only_faces_do_not_offer_a_calendar_that_they_cannot_show() {
        let stacked = WidgetKind::Clock(ClockWidget {
            face: ClockFace::Headline,
            ..Default::default()
        });
        assert!(!stacked.has_calendar(), "the stacked headline shows no calendar date");
        assert!(WidgetKind::Clock(ClockWidget { face: ClockFace::Analog, ..Default::default() }).has_calendar());
        assert!(WidgetKind::Countdown(Default::default()).has_calendar());
    }

    #[test]
    fn the_analog_clock_paints_its_own_face() {
        assert!(WidgetKind::Clock(ClockWidget { face: ClockFace::Analog, ..Default::default() }).paints_own_face());
        assert!(!WidgetKind::Clock(ClockWidget { face: ClockFace::Headline, ..Default::default() }).paints_own_face());
        assert!(!WidgetKind::Clock(ClockWidget { face: ClockFace::Classic, ..Default::default() }).paints_own_face());
    }

    #[test]
    fn the_month_calendar_aligns_by_its_header() {
        assert_eq!(WidgetKind::Date(DateWidget::default()).alignment(), Alignment::Fixed);
        let headed = WidgetKind::Date(DateWidget {
            look: Look { header: "Month".into(), ..Default::default() },
            ..Default::default()
        });
        assert_eq!(headed.alignment(), Alignment::Header);
    }

    #[test]
    fn the_analog_clock_aligns_its_pills() {
        assert!(WidgetKind::Clock(ClockWidget::default()).has_foreground());
        assert_eq!(WidgetKind::Clock(ClockWidget { face: ClockFace::Analog, ..Default::default() }).alignment(), Alignment::Content);
        let mut analog = ClockWidget { face: ClockFace::Analog, date: false, weather: true, ..Default::default() };
        analog.analog.date_style = DateStyle::Pill;
        assert_eq!(WidgetKind::Clock(analog.clone()).alignment(), Alignment::Content, "the weather pill aligns");
        analog.weather = false;
        assert_eq!(WidgetKind::Clock(analog).alignment(), Alignment::Fixed, "no date and no pill: nothing to align");
    }

    #[test]
    fn own_face_widgets_paint_their_own_surface() {
        for kind in [
            WidgetKind::Countdown(CountdownWidget::default()),
            WidgetKind::WorldClock(WorldClockWidget::default()),
            WidgetKind::Weather(Default::default()),
            WidgetKind::Date(DateWidget { layout: DateLayout::Week, ..Default::default() }),
            WidgetKind::Tasks(TasksWidget::default()),
            WidgetKind::Productivity(crate::desktop_widgets::ProductivityWidget::default()),
            WidgetKind::Stats(StatsWidget::default()),
        ] {
            assert!(kind.paints_own_face(), "{kind:?}");
        }
        assert!(!WidgetKind::Date(DateWidget::default()).paints_own_face());
    }

    #[test]
    fn the_hero_weather_card_fixes_its_alignment() {
        assert_eq!(WidgetKind::Weather(Default::default()).alignment(), Alignment::Fixed);
        let headed = WidgetKind::Weather(crate::desktop_widgets::WeatherWidget {
            look: Look { header: "Alexandria".into(), ..Default::default() },
            ..Default::default()
        });
        assert_eq!(headed.alignment(), Alignment::Fixed);
    }

    #[test]
    fn the_week_card_paints_its_own_face_and_fixes_its_alignment() {
        let week = WidgetKind::Date(DateWidget { layout: DateLayout::Week, ..Default::default() });
        assert!(week.paints_own_face());
        assert_eq!(week.alignment(), Alignment::Fixed);
        let headed = WidgetKind::Date(DateWidget {
            layout: DateLayout::Week,
            look: Look { header: "Week".into(), ..Default::default() },
            ..Default::default()
        });
        assert_eq!(headed.alignment(), Alignment::Fixed);
    }

    #[test]
    fn the_tasks_card_paints_its_own_face_and_fixes_its_alignment() {
        let tasks = WidgetKind::Tasks(TasksWidget::default());
        assert!(tasks.paints_own_face(), "its dark card, pills and rows are its container");
        assert_eq!(tasks.alignment(), Alignment::Fixed);
        let headed = WidgetKind::Tasks(TasksWidget {
            look: Look { header: "Today".into(), ..Default::default() },
            ..Default::default()
        });
        assert_eq!(headed.alignment(), Alignment::Fixed);
        assert!(tasks.has_text() && tasks.has_foreground() && !tasks.has_calendar());
    }

    #[test]
    fn the_stats_tiles_paint_their_own_face_and_fix_their_alignment() {
        let stats = WidgetKind::Stats(StatsWidget::default());
        assert!(stats.paints_own_face(), "its tiles are its container");
        assert_eq!(stats.alignment(), Alignment::Fixed);
        let headed = WidgetKind::Stats(StatsWidget {
            look: Look { header: "System".into(), ..Default::default() },
            ..Default::default()
        });
        assert_eq!(headed.alignment(), Alignment::Fixed);
        assert!(stats.has_text() && stats.has_foreground() && !stats.has_calendar());
    }

    #[test]
    fn a_countdown_ignores_alignment_until_a_header_gives_it_some() {
        assert_eq!(WidgetKind::Countdown(CountdownWidget::default()).alignment(), Alignment::Fixed);
    }
}
