//! Date tickets and perpetual cards.

use chrono::{Datelike as _, NaiveDate};
use mandara_config::widget_kinds::{DateLayout, DateWidget};

use super::layout::{InkRole, Mark, MarkKind, Measure, face, style};
use super::lingo::Lingo;

/// Reference geometry at 1080 px. All lengths scale with the placement.
const WIDTH: f32 = 360.0;
const HEIGHT: f32 = 190.0;
const PAD: f32 = 20.0;
const DAY: f32 = 102.0;
const LABEL: f32 = 19.0;
const SMALL: f32 = 14.0;
const RULE: f32 = 1.0;
const GAP: f32 = 12.0;
const PERF_PITCH: f32 = 12.0;
const PERF_LENGTH: f32 = 5.0;
const CARD_RADIUS: f32 = 12.0;
const MUTED: f32 = 0.4;

fn label(out: &mut Vec<Mark>, value: String, w: &DateWidget, size: f32, center: f32, y: f32, ink: InkRole, m: &mut dyn Measure) -> f32 {
    let font = style(w.look.font, size, face::MEDIUM);
    let (tw, th) = m.measure(&value, &font);
    out.push(Mark::new(MarkKind::Text { text: value, style: font, x: center - tw / 2.0, y, w: tw, h: th }, ink));
    th
}

#[allow(clippy::too_many_arguments)]
/// Build date-card geometry from the supplied date, calendar and language.
pub fn layout(w: &DateWidget, today: NaiveDate, l: &Lingo, _week_start: u32, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let mut out = Vec::new();
    let (day, month, year) = (l.digits(today.day().to_string()), l.date(&today, "%b"), l.digits(today.year().to_string()));
    if w.layout == DateLayout::Ticket {
        let split = WIDTH * 0.65 * k;
        let steps = (HEIGHT / PERF_PITCH) as usize;
        for n in 0..steps {
            let y = (n as f32 * PERF_PITCH + PAD / 2.0) * k;
            out.push(Mark::new(MarkKind::Line { a: (split, y), b: (split, y + PERF_LENGTH * k), width: RULE * k }, InkRole::Fg).dim(MUTED).flat());
        }
        let main = split / 2.0;
        label(&mut out, l.date(&today, "%A"), w, LABEL * k, main, PAD * k, InkRole::Accent, m);
        label(&mut out, day.clone(), w, DAY * k, main, (PAD + LABEL + GAP) * k, InkRole::Fg, m);
        let stub = split + (WIDTH * k - split) / 2.0;
        let month_width = m.measure(&month, &style(w.look.font, LABEL * k, face::MEDIUM)).0;
        let month_size = LABEL * k * ((WIDTH * k - split - PAD * k) / month_width.max(1.0)).min(1.0);
        let mh = label(&mut out, month.clone(), w, month_size, stub, PAD * k, InkRole::Accent, m);
        label(&mut out, year, w, LABEL * k, stub, PAD * k + mh + GAP * k, InkRole::Fg, m);
        label(&mut out, l.date(&today, "%j"), w, SMALL * k, stub, (HEIGHT - PAD - SMALL) * k, InkRole::Fg, m);
    } else {
        let gap = GAP * k;
        let side = (WIDTH * k - gap * 2.0) / 3.0;
        for (i, value) in [month, day, l.date(&today, "%a")].into_iter().enumerate() {
            let x = i as f32 * (side + gap);
            // One strong tone: the day itself. The month and weekday are
            // quiet tonal cards beside it, without divider lines.
            let hero = i == 1;
            out.push(Mark::new(MarkKind::Rect { x, y: 0.0, w: side, h: HEIGHT * k, radius: CARD_RADIUS * k, width: 0.0 }, if hero { InkRole::Accent } else { InkRole::Plate }).flat());
            let base_size = if hero { DAY * k } else { LABEL * k };
            let measured = m.measure(&value, &style(w.look.font, base_size, face::MEDIUM)).0;
            let font_size = base_size * ((side - PAD * k) / measured.max(1.0)).min(1.0);
            let font = style(w.look.font, font_size, face::MEDIUM);
            let (_, h) = m.measure(&value, &font);
            label(&mut out, value, w, font_size, x + side / 2.0, (HEIGHT * k - h) / 2.0, if hero { InkRole::OnAccent } else { InkRole::OnPlate }, m);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::layout::tests::Fixed;

    #[test]
    fn perpetual_cards_keep_both_digits_of_the_day() {
        let l = Lingo::of(&mandara_config::desktop_widgets::TextOptions { language: "en".into(), ..Default::default() }, false);
        let marks = layout(&DateWidget { layout: DateLayout::Perpetual, ..Default::default() }, NaiveDate::from_ymd_opt(2026, 11, 29).unwrap(), &l, 0, 1.0, &mut Fixed);
        assert!(marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "29")));
    }
    #[test]
    fn date_cards_follow_the_selected_calendar() {
        use mandara_config::desktop_widgets::{Calendar, TextOptions};
        let today = NaiveDate::from_ymd_opt(2026, 11, 4).unwrap();
        for layout_kind in [DateLayout::Ticket, DateLayout::Perpetual] {
            let w = DateWidget { layout: layout_kind, ..Default::default() };
            let l = Lingo::of(&TextOptions { calendar: Calendar::Gregorian, language: "en".into(), ..Default::default() }, false);
            let marks = layout(&w, today, &l, 0, 1.0, &mut Fixed);
            assert!(marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "Nov")), "{layout_kind:?}");
        }
    }

}
