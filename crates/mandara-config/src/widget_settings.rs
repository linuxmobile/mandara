//! Which text controls affect a widget's current layout.

use crate::desktop_widgets::{
    Chrome, ClockFace, DateLayout, DateStyle, Look, Plate, PrayerLayout, SkyLayout, WeatherLayout, WidgetKind,
};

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
    /// a media player's body, a search field's shape), so the generic
    /// plate, outline and chrome drawn around the whole widget only
    /// duplicate it. Frame/shape settings must not be offered for these.
    pub fn paints_own_face(&self) -> bool {
        match self {
            Self::Clock(clock) => clock.face.own_face(),
            Self::Media(_) | Self::Search(_) => true,
            // Tile widgets: every element already is a filled shape, so a
            // plate drawn around the whole widget only duplicates them.
            Self::Countdown(_) | Self::Toggles(_) | Self::Shortcuts(_) | Self::Palette(_) | Self::Stats(_) => true,
            // Cards that paint their whole surface themselves.
            Self::WorldClock(_) | Self::Sky(_) | Self::Tasks(_) => true,
            // Layouts that paint their own tile, disc, ring or card.
            Self::Weather(w) => matches!(w.layout, WeatherLayout::Disc | WeatherLayout::Hero),
            Self::Date(d) => matches!(d.layout, DateLayout::Week | DateLayout::Tile | DateLayout::Ticket),
            Self::Prayer(p) => p.layout == PrayerLayout::Ring,
            _ => false,
        }
    }
}

impl TextControls for WidgetKind {
    fn has_calendar(&self) -> bool {
        // The stacked headline and hands-over-numerals show no date at
        // all, and the digit tiles show no calendar line (only AM / PM
        // chips), so none of them has a calendar control to offer.
        matches!(self,Self::Clock(clock) if !matches!(clock.face, ClockFace::Headline | ClockFace::Boxes | ClockFace::Numerals))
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
        if matches!(self, Self::Weather(w) if w.layout == WeatherLayout::Hero) || matches!(self, Self::Date(d) if d.layout == DateLayout::Week) || matches!(self, Self::Tasks(_)) || matches!(self, Self::Stats(_)) {
            return Alignment::Fixed;
        }
        let content = match self {
            Self::Clock(clock) => {
                // The analog pill row aligns even with the date off,
                // when it carries the weather alone.
                matches!(clock.face, ClockFace::Minimal | ClockFace::DotMatrix)
                    || (clock.face == ClockFace::Analog && (clock.date || (clock.analog.date_style == DateStyle::Pill && clock.weather)))
            }
            Self::Weather(weather) => weather.layout == WeatherLayout::Sentence,
            Self::Glance(_) => true,
            Self::Date(date) => date.layout == DateLayout::Tile,
            Self::Sky(sky) => sky.layout == SkyLayout::Moon && sky.labels,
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
    use crate::desktop_widgets::{
        ClockWidget, CountdownWidget, DateLayout, DateWidget, PaletteWidget, PrayerLayout, PrayerWidget, SkyWidget, StatsWidget, TasksWidget, TogglesWidget, WeatherLayout, WeatherWidget, WorldClockWidget,
    };
    #[test]
    fn time_only_faces_do_not_offer_a_calendar_that_they_cannot_show() {
        let stacked = WidgetKind::Clock(ClockWidget {
            face: ClockFace::Headline,
            ..Default::default()
        });
        assert!(!stacked.has_calendar(), "the stacked headline shows no calendar date");
        assert!(
            !WidgetKind::Clock(ClockWidget {
                face: ClockFace::Boxes,
                ..Default::default()
            })
            .has_calendar(),
            "the digit tiles show no calendar line"
        );
        assert!(
            !WidgetKind::Clock(ClockWidget {
                face: ClockFace::Numerals,
                ..Default::default()
            })
            .has_calendar(),
            "the hands-over-numerals clock shows no date"
        );
        assert!(
            WidgetKind::Clock(ClockWidget {
                face: ClockFace::Ring,
                ..Default::default()
            })
            .has_calendar()
        );
        assert!(WidgetKind::Countdown(Default::default()).has_calendar());
    }

    #[test]
    fn the_minimal_clock_takes_the_generic_plate() {
        // Minimal is a text stack, not a shape of its own: the generic
        // plate (its stadium preset) is its container, so frame settings
        // apply and the plate is actually drawn.
        assert!(!WidgetKind::Clock(ClockWidget { face: ClockFace::Minimal, ..Default::default() }).paints_own_face());
        assert!(WidgetKind::Clock(ClockWidget { face: ClockFace::Ring, ..Default::default() }).paints_own_face());
        assert!(WidgetKind::Clock(ClockWidget { face: ClockFace::Shape, ..Default::default() }).paints_own_face());
    }

    #[test]
    fn fixed_layouts_explain_alignment_until_an_alignable_header_is_added() {
        assert_eq!(
            WidgetKind::Date(DateWidget::default()).alignment(),
            Alignment::Fixed
        );
        for face in [ClockFace::Minimal, ClockFace::DotMatrix] {
            assert_eq!(
                WidgetKind::Clock(ClockWidget {
                    face,
                    ..Default::default()
                })
                .alignment(),
                Alignment::Content
            );
        }
        assert!(WidgetKind::Clock(ClockWidget::default()).has_foreground());
        // The analog clock aligns its date line, and its pill row when
        // the row carries the weather alone; with neither, nothing moves.
        let mut analog = ClockWidget { face: ClockFace::Analog, date: false, weather: true, ..Default::default() };
        analog.analog.date_style = DateStyle::Pill;
        assert_eq!(WidgetKind::Clock(analog.clone()).alignment(), Alignment::Content, "the weather pill aligns");
        analog.analog.date_style = DateStyle::Under;
        assert_eq!(WidgetKind::Clock(analog).alignment(), Alignment::Fixed, "no date and no pill: nothing to align");
    }

    #[test]
    fn tile_and_own_surface_widgets_paint_their_own_face() {
        for kind in [
            WidgetKind::Countdown(CountdownWidget::default()),
            WidgetKind::Toggles(TogglesWidget::default()),
            WidgetKind::Palette(PaletteWidget::default()),
            WidgetKind::Sky(SkyWidget::default()),
            WidgetKind::WorldClock(WorldClockWidget::default()),
            WidgetKind::Weather(WeatherWidget { layout: WeatherLayout::Disc, ..Default::default() }),
            WidgetKind::Weather(WeatherWidget { layout: WeatherLayout::Hero, ..Default::default() }),
            WidgetKind::Date(DateWidget { layout: DateLayout::Ticket, ..Default::default() }),
            WidgetKind::Date(DateWidget { layout: DateLayout::Week, ..Default::default() }),
            WidgetKind::Prayer(PrayerWidget { layout: PrayerLayout::Ring, ..Default::default() }),
            WidgetKind::Tasks(TasksWidget::default()),
            WidgetKind::Stats(StatsWidget::default()),
        ] {
            assert!(kind.paints_own_face(), "{kind:?} paints its own face");
        }
        // Bare-content layouts still take the generic plate.
        assert!(!WidgetKind::Weather(WeatherWidget { layout: WeatherLayout::Compact, ..Default::default() }).paints_own_face());
        assert!(!WidgetKind::Date(DateWidget::default()).paints_own_face());
        assert!(!WidgetKind::Prayer(PrayerWidget { layout: PrayerLayout::List, ..Default::default() }).paints_own_face());
    }

    #[test]
    fn the_hero_weather_card_fixes_its_alignment_while_the_sentence_aligns_content() {
        assert_eq!(
            WidgetKind::Weather(WeatherWidget { layout: WeatherLayout::Hero, ..Default::default() }).alignment(),
            Alignment::Fixed
        );
        assert_eq!(
            WidgetKind::Weather(WeatherWidget { layout: WeatherLayout::Sentence, ..Default::default() }).alignment(),
            Alignment::Content
        );
        // Even a header carried over from another layout aligns nothing.
        let headed = WeatherWidget {
            layout: WeatherLayout::Hero,
            look: Look { header: "Weather".into(), ..Default::default() },
            ..Default::default()
        };
        assert_eq!(WidgetKind::Weather(headed).alignment(), Alignment::Fixed);
    }

    #[test]
    fn the_week_card_paints_its_own_face_and_fixes_its_alignment() {
        let week = WidgetKind::Date(DateWidget { layout: DateLayout::Week, ..Default::default() });
        assert!(week.paints_own_face(), "the week strip's card is its container");
        assert_eq!(week.alignment(), Alignment::Fixed);
        // Even a header carried over from another layout aligns nothing:
        // the generic plate and header are suppressed with the face.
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
        // Even a header carried over from another layout aligns nothing:
        // the generic plate and header are suppressed with the face.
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
        // Even a header carried over from another kind aligns nothing:
        // the generic plate and header are suppressed with the face.
        let headed = WidgetKind::Stats(StatsWidget {
            look: Look { header: "System".into(), ..Default::default() },
            ..Default::default()
        });
        assert_eq!(headed.alignment(), Alignment::Fixed);
        assert!(stats.has_text() && stats.has_foreground() && !stats.has_calendar());
    }

    #[test]
    fn a_countdown_ignores_alignment_until_a_header_gives_it_some() {
        // Its tiles lay out in a fixed grid (the painter takes no align),
        // so only a header line can be aligned.
        assert_eq!(WidgetKind::Countdown(CountdownWidget::default()).alignment(), Alignment::Fixed);
    }
}
