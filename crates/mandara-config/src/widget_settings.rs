//! Which text controls affect a widget's current layout.

use crate::desktop_widgets::{
    Chrome, ClockFace, DateLayout, Look, Plate, SkyLayout, WeatherLayout, WidgetKind,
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
            _ => false,
        }
    }
}

impl TextControls for WidgetKind {
    fn has_calendar(&self) -> bool {
        matches!(self,Self::Clock(clock) if clock.face != ClockFace::Word)
            || matches!(self, Self::Countdown(_))
    }
    fn alignment(&self) -> Alignment {
        let content = match self {
            Self::Clock(clock) => {
                matches!(clock.face, ClockFace::Minimal | ClockFace::DotMatrix | ClockFace::Pixel) || (clock.face == ClockFace::Analog && clock.date)
            }
            Self::Weather(weather) => matches!(
                weather.layout,
                WeatherLayout::Hero | WeatherLayout::Sentence
            ),
            Self::Countdown(_) | Self::Glance(_) => true,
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
    use crate::desktop_widgets::{ClockWidget, DateWidget};
    #[test]
    fn time_only_faces_do_not_offer_a_calendar_that_they_cannot_show() {
        let word = WidgetKind::Clock(ClockWidget {
            face: ClockFace::Word,
            ..Default::default()
        });
        assert!(!word.has_calendar());
        assert!(
            WidgetKind::Clock(ClockWidget {
                face: ClockFace::SplitFlap,
                ..Default::default()
            })
            .has_calendar()
        );
        assert!(WidgetKind::Countdown(Default::default()).has_calendar());
    }
    #[test]
    fn fixed_layouts_explain_alignment_until_an_alignable_header_is_added() {
        assert_eq!(
            WidgetKind::Date(DateWidget::default()).alignment(),
            Alignment::Fixed
        );
        for face in [ClockFace::Minimal, ClockFace::Pixel] {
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
    }
}
