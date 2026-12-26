//! The configurable analog dial (scalloped, dotted, numbered, blade hands).
//!
//! Like [`super::layout`], every function returns marks in physical px for
//! `k` physical px per reference px; only seconds go to the live plane.

use std::f32::consts::{FRAC_PI_2, TAU};

use mandara_config::desktop_widgets::{AnalogOptions, ClockWidget, DateStyle, DialMarks, FontRole, HandStyle, PlateShape, SecondsStyle, Tone};
use mandara_core::shape::rotate;

use super::frame::shape_of;
use super::layout::{ClockStrings, InkRole, Mark, MarkKind, Measure, face, style};

/// Hours on a dial; minutes per hour.
const HOURS: usize = 12;
const MINUTES: f32 = 60.0;

fn at(c: (f32, f32), turn: f32, reach: f32) -> (f32, f32) {
    let a = turn * TAU - FRAC_PI_2;
    (c.0 + reach * a.cos(), c.1 + reach * a.sin())
}

/// A text mark centred on `c`.
fn centred(text: String, s: super::layout::TextStyle, c: (f32, f32), m: &mut dyn Measure, ink: InkRole) -> Mark {
    let (w, h) = m.measure(&text, &s);
    Mark::new(MarkKind::Text { text, style: s, x: c.0 - w / 2.0, y: c.1 - h / 2.0, w, h }, ink)
}

/// A hand from the centre: a rounded line, or a blade (filled or outlined).
fn hand(c: (f32, f32), turn: f32, reach: f32, width: f32, style: HandStyle, ink: InkRole) -> Mark {
    let tip = at(c, turn, reach);
    match style {
        HandStyle::Classic => Mark::new(MarkKind::Line { a: c, b: tip, width }, ink),
        HandStyle::Fill | HandStyle::Hollow => {
            let a = turn * TAU - FRAC_PI_2;
            let (dx, dy) = (a.cos(), a.sin());
            let (nx, ny) = (-dy, dx);
            let half = width * BLADE_WIDTH;
            let base = (c.0 + dx * reach * BLADE_WAIST, c.1 + dy * reach * BLADE_WAIST);
            let tail = (c.0 - dx * width, c.1 - dy * width);
            let pts = vec![tail, (base.0 + nx * half, base.1 + ny * half), tip, (base.0 - nx * half, base.1 - ny * half)];
            if style == HandStyle::Fill {
                Mark::new(MarkKind::Poly { pts }, ink)
            } else {
                let mut closed = pts;
                closed.push(tail);
                Mark::new(MarkKind::Polyline { pts: closed, width: width * HOLLOW_STROKE }, ink)
            }
        }
    }
}

const BLADE_WIDTH: f32 = 1.4;
const BLADE_WAIST: f32 = 0.22;
const HOLLOW_STROKE: f32 = 0.32;

/// Analog dial reference sizes (the classic face's, so its default stays
/// exactly as it was).
mod dial {
    pub const R: f32 = 150.0;
    pub const RIM_W: f32 = 2.0;
    pub const RIM_ALPHA: f32 = 0.28;
    pub const MAJOR_TICK: f32 = 18.0;
    pub const MAJOR_W: f32 = 5.0;
    pub const MINOR_TICK: f32 = 10.0;
    pub const MINOR_W: f32 = 2.5;
    pub const TICK_INSET: f32 = 8.0;
    pub const NUMBER: f32 = 28.0;
    pub const NUMBER_INSET: f32 = 38.0;
    pub const HOUR_REACH: f32 = 0.52;
    pub const MINUTE_REACH: f32 = 0.8;
    pub const HOUR_REACH_NUMBERED: f32 = 0.4;
    pub const MINUTE_REACH_NUMBERED: f32 = 0.6;
    pub const HOUR_TO_MINUTE_W: f32 = 10.0 / 6.0;
    pub const SECOND_REACH: f32 = 0.88;
    pub const SECOND_TAIL: f32 = 0.16;
    pub const SECOND_W: f32 = 2.5;
    pub const SECOND_DOT: f32 = 7.0;
    pub const CAP: f32 = 9.0;
    pub const CAP_HOLE: f32 = 0.45;
    pub const SECOND_CAP: f32 = 5.0;
    pub const DATE: f32 = 24.0;
    pub const DATE_GAP: f32 = 24.0;
    pub const DOT_MAJOR: f32 = 6.0;
    pub const DOT_MINOR: f32 = 3.5;
    pub const BUBBLE: f32 = 26.0;
    pub const BUBBLE_TEXT: f32 = 22.0;
    pub const BUBBLE_AT: f32 = 0.55;
    pub const PILL_TEXT: f32 = 26.0;
    pub const PILL_ICON: f32 = 26.0;
    pub const PILL_PAD_X: f32 = 20.0;
    pub const PILL_PAD_Y: f32 = 10.0;
    pub const PILL_GAP: f32 = 12.0;
    pub const PILL_ICON_GAP: f32 = 6.0;
}

/// The ink for marks on the dial itself. On a filled dial that is
/// [`InkRole::OnContainer`], unless the look names a tone: then the tone's
/// foreground ([`InkRole::Fg`]) is what the dial was asked for, and
/// `OnContainer` would ignore it.
fn dial_ink(c: &ClockWidget) -> InkRole {
    if c.analog.dial_fill && c.look.tone != Tone::Auto {
        InkRole::Fg
    } else if c.analog.dial_fill {
        InkRole::OnContainer
    } else {
        InkRole::Fg
    }
}

/// The analog face with its options. With every option at its default it
/// draws exactly what the first analog face drew.
pub fn analog_face(c: &ClockWidget, s: &ClockStrings, k: f32, role: FontRole, align: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let o = &c.analog;
    let px = |v: f32| v * k;
    let r = px(dial::R);
    let centre = (r, r);
    let mut marks = dial_marks(c, o, s, k, centre, r, role, m);
    let on = dial_ink(c);
    let numbered = o.marks == DialMarks::Numbers || (c.dial_numbers && matches!(o.marks, DialMarks::Dots | DialMarks::Ticks));
    let (hour_reach, minute_reach) = if numbered { (dial::HOUR_REACH_NUMBERED, dial::MINUTE_REACH_NUMBERED) } else { (dial::HOUR_REACH, dial::MINUTE_REACH) };
    let minute_turn = (s.minute as f32 + s.second as f32 / MINUTES) / MINUTES;
    let hour_turn = ((s.hour % HOURS as u32) as f32 + s.minute as f32 / MINUTES) / HOURS as f32;
    let mw = px(o.hand_width());
    marks.push(hand(centre, hour_turn, r * hour_reach, mw * dial::HOUR_TO_MINUTE_W, o.hour_hand, on));
    let minute_ink = if o.two_tone_hands { InkRole::Accent } else { on };
    marks.push(hand(centre, minute_turn, r * minute_reach, mw, if o.hour_hand == HandStyle::Hollow { HandStyle::Hollow } else { HandStyle::Classic }, minute_ink));
    marks.push(Mark::new(MarkKind::Disc { c: centre, r: px(dial::CAP) }, on));
    if o.dial_fill {
        marks.push(Mark::new(MarkKind::Disc { c: centre, r: px(dial::CAP) * dial::CAP_HOLE }, InkRole::Container));
    }
    if c.seconds {
        let turn = s.second as f32 / MINUTES;
        match o.seconds_style {
            SecondsStyle::Hand => {
                let tail = at(centre, turn + 0.5, r * dial::SECOND_TAIL);
                marks.push(Mark::new(MarkKind::Line { a: tail, b: at(centre, turn, r * dial::SECOND_REACH), width: px(dial::SECOND_W) }, InkRole::Accent).live());
                marks.push(Mark::new(MarkKind::Disc { c: centre, r: px(dial::SECOND_CAP) }, InkRole::Accent).live());
            }
            SecondsStyle::Dot => marks.push(Mark::new(MarkKind::Disc { c: at(centre, turn, r * dial::SECOND_REACH), r: px(dial::SECOND_DOT) }, InkRole::Accent).live()),
        }
        marks.push(Mark::new(MarkKind::Disc { c: centre, r: r * dial::SECOND_REACH + px(dial::SECOND_DOT) }, InkRole::Fg).dim(0.0).live());
    }
    match o.date_style {
        DateStyle::Under if c.date => {
            let ds = style(role, px(dial::DATE), face::MEDIUM);
            let date = if s.day_month.is_empty() { s.weekday.clone() } else { format!("{}{}{}", s.weekday, face::SEPARATOR, s.day_month) };
            let (dw, dh) = m.measure(&date, &ds);
            let x = (2.0 * r - dw) * align;
            marks.push(Mark::new(MarkKind::Text { text: date, style: ds, x, y: 2.0 * r + px(dial::DATE_GAP), w: dw, h: dh }, InkRole::Fg).dim(face::DIM));
        }
        DateStyle::Bubble | DateStyle::Box if c.date => {
            let side = if s.rtl { 0.75 } else { 0.25 };
            let c0 = at(centre, side, r * dial::BUBBLE_AT);
            let b = px(dial::BUBBLE);
            let kind = if o.date_style == DateStyle::Bubble {
                MarkKind::Disc { c: c0, r: b }
            } else {
                MarkKind::Rect { x: c0.0 - b, y: c0.1 - b * 0.75, w: 2.0 * b, h: 1.5 * b, radius: b * 0.2, width: px(dial::RIM_W) }
            };
            let filled = o.date_style == DateStyle::Bubble;
            marks.push(Mark::new(kind, if filled { InkRole::Accent } else { on }));
            marks.push(centred(s.day.clone(), style(role, px(dial::BUBBLE_TEXT), face::BOLD), c0, m, if filled { InkRole::OnAccent } else { on }));
        }
        DateStyle::Pill if c.date || c.weather => marks.extend(date_pills(c, s, k, r, align, role, m)),
        _ => {}
    }
    marks
}

fn capsule(mut content: Vec<Mark>, (cw, ch): (f32, f32), pad: (f32, f32), fill: InkRole) -> (Vec<Mark>, (f32, f32)) {
    let (w, h) = (cw + 2.0 * pad.0, ch + 2.0 * pad.1);
    for mk in &mut content {
        mk.shift(pad.0, pad.1);
    }
    let mut marks = vec![Mark::new(MarkKind::Rect { x: 0.0, y: 0.0, w, h, radius: h / 2.0, width: 0.0 }, fill)];
    marks.extend(content);
    (marks, (w, h))
}

/// The Material 3 Expressive pill row under the dial: the date (a light
/// pill, when the date is on) and, when weather is on and known, the
/// weather beside it (an accent pill with its icon). Either pill shows
/// without the other; neither, no row.
fn date_pills(c: &ClockWidget, s: &ClockStrings, k: f32, r: f32, align: f32, role: FontRole, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let pad = (px(dial::PILL_PAD_X), px(dial::PILL_PAD_Y));
    let text = style(role, px(dial::PILL_TEXT), face::BOLD);
    let mut pills = Vec::new();
    if c.date {
        let date = format!("{} {}", s.weekday_short, s.day);
        let (dw, dh) = m.measure(&date, &text);
        let mark = Mark::new(MarkKind::Text { text: date, style: text.clone(), x: 0.0, y: 0.0, w: dw, h: dh }, InkRole::OnPlate);
        pills.push(capsule(vec![mark], (dw, dh), pad, InkRole::Plate));
    }
    if let Some((icon, temp)) = s.weather.as_ref().filter(|_| c.weather) {
        let (tw, th) = m.measure(temp, &text);
        let icon_size = px(dial::PILL_ICON).min(th);
        let content_h = th.max(icon_size);
        let gap = px(dial::PILL_ICON_GAP);
        let content = vec![
            Mark::new(MarkKind::Icon { name: icon, x: 0.0, y: (content_h - icon_size) / 2.0, size: icon_size }, InkRole::OnAccent),
            Mark::new(MarkKind::Text { text: temp.clone(), style: text, x: icon_size + gap, y: (content_h - th) / 2.0, w: tw, h: th }, InkRole::OnAccent),
        ];
        pills.push(capsule(content, (icon_size + gap + tw, content_h), pad, InkRole::Accent));
    }
    if pills.is_empty() {
        return Vec::new();
    }
    if s.rtl {
        pills.reverse();
    }
    let gap = px(dial::PILL_GAP);
    let total: f32 = pills.iter().map(|(_, (w, _))| *w).sum::<f32>() + gap * pills.len().saturating_sub(1) as f32;
    let (mut x, y) = ((2.0 * r - total) * align, 2.0 * r + px(dial::DATE_GAP));
    let mut marks = Vec::new();
    for (mut pill, (w, _)) in pills {
        for mk in &mut pill {
            mk.shift(x, y);
        }
        marks.extend(pill);
        x += w + gap;
    }
    marks
}

/// The dial itself (its rim or filled shape) and its marks.
#[allow(clippy::too_many_arguments)]
fn dial_marks(c: &ClockWidget, o: &AnalogOptions, s: &ClockStrings, k: f32, centre: (f32, f32), r: f32, role: FontRole, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let mut marks = Vec::new();
    let plain = o.dial == PlateShape::Circle && !o.dial_fill && o.dial_turn() == 0.0;
    if plain {
        marks.push(Mark::new(MarkKind::Arc { c: centre, r: r - px(dial::RIM_W) / 2.0, width: px(dial::RIM_W), start: 0.0, sweep: TAU }, InkRole::Fg).dim(dial::RIM_ALPHA));
    } else {
        let shape = shape_of(o.dial, &c.look, k);
        let pts: Vec<(f32, f32)> = shape.outline(2.0 * r, 2.0 * r).into_iter().map(|p| rotate(p, centre, o.dial_turn())).collect();
        if o.dial_fill {
            marks.push(Mark::new(MarkKind::Poly { pts }, InkRole::Container));
        } else {
            let mut closed = pts;
            if let Some(first) = closed.first().copied() {
                closed.push(first);
            }
            marks.push(Mark::new(MarkKind::Polyline { pts: closed, width: px(dial::RIM_W) }, InkRole::Fg).dim(dial::RIM_ALPHA));
        }
    }
    let on = dial_ink(c);
    let inset = match o.dial {
        PlateShape::Cookie | PlateShape::Flower => r * c.look.plate_depth(),
        _ => 0.0,
    };
    for i in 0..HOURS {
        let turn = i as f32 / HOURS as f32;
        let major = i % (HOURS / 4) == 0;
        match o.marks {
            DialMarks::None => {}
            DialMarks::Dots => {
                if major && c.dial_numbers {
                    let text = s.hour_numbers[i / (HOURS / 4)].clone();
                    marks.push(centred(text, style(role, px(dial::NUMBER), face::MEDIUM), at(centre, turn, r - inset - px(dial::NUMBER_INSET)), m, InkRole::Accent));
                } else {
                    let d = if major { px(dial::DOT_MAJOR) } else { px(dial::DOT_MINOR) };
                    marks.push(Mark::new(MarkKind::Disc { c: at(centre, turn, r - inset - px(dial::TICK_INSET) - px(dial::DOT_MAJOR)), r: d }, if major { InkRole::Accent } else { on }).dim(if major { 1.0 } else { face::DIM }));
                }
            }
            DialMarks::Numbers => {
                let text = s.all_hours[i].clone();
                marks.push(centred(text, style(role, px(dial::NUMBER), face::MEDIUM), at(centre, turn, r - inset - px(dial::NUMBER_INSET)), m, if major { InkRole::Accent } else { on }));
            }
            DialMarks::Ticks => {
                if major && c.dial_numbers {
                    let text = s.hour_numbers[i / (HOURS / 4)].clone();
                    marks.push(centred(text, style(role, px(dial::NUMBER), face::MEDIUM), at(centre, turn, r - inset - px(dial::NUMBER_INSET)), m, on));
                    continue;
                }
                let (len, w) = if major { (px(dial::MAJOR_TICK), px(dial::MAJOR_W)) } else { (px(dial::MINOR_TICK), px(dial::MINOR_W)) };
                let outer = r - inset - px(dial::TICK_INSET);
                marks.push(Mark::new(MarkKind::Line { a: at(centre, turn, outer - len), b: at(centre, turn, outer), width: w }, if major { InkRole::Accent } else { on }).dim(if major { 1.0 } else { face::DIM }));
            }
        }
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::super::layout::tests::{Fixed, strings};
    use super::*;
    use mandara_config::desktop_widgets::ClockFace;

    #[test]
    fn the_analog_face_lays_out_inside_its_box() {
        for date_style in [DateStyle::Bubble, DateStyle::Pill] {
            for k in [1.0, 2.0] {
                let mut c = ClockWidget { face: ClockFace::Analog, seconds: true, ..ClockWidget::default() };
                c.analog.marks = DialMarks::Numbers;
                c.analog.date_style = date_style;
                let comp = super::super::layout::clock(&c, &strings(), k, 0.0, false, &mut Fixed);
                assert!(comp.size.0 > 50.0 && comp.size.1 > 50.0, "k={k}: {:?}", comp.size);
                for m in &comp.marks {
                    let b = m.bounds();
                    assert!(b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= comp.size.0 + 0.01 && b.3 <= comp.size.1 + 0.01, "{date_style:?} k={k}: {m:?}");
                }
            }
        }
    }

    #[test]
    fn the_pill_row_writes_the_date_and_the_weather() {
        let capsules = |marks: &[Mark]| marks.iter().filter(|m| matches!(m.kind, MarkKind::Rect { radius, width: 0.0, .. } if radius > 0.0)).count();
        let mut c = ClockWidget { face: ClockFace::Analog, ..ClockWidget::default() };
        c.analog.date_style = DateStyle::Pill;
        let marks = analog_face(&c, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed);
        assert_eq!(capsules(&marks), 2, "the date and the weather pills");
        assert!(marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "Sat 22")));
        assert!(marks.iter().any(|m| matches!(m.kind, MarkKind::Icon { name: "sun", .. })));
        let off = ClockWidget { weather: false, ..c.clone() };
        assert_eq!(capsules(&analog_face(&off, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed)), 1);
        let unknown = ClockStrings { weather: None, ..strings() };
        assert_eq!(capsules(&analog_face(&c, &unknown, 1.0, FontRole::Widgets, 0.0, &mut Fixed)), 1);
        let rtl = ClockStrings { rtl: true, ..strings() };
        let first = analog_face(&c, &rtl, 1.0, FontRole::Widgets, 1.0, &mut Fixed).into_iter().find(|m| matches!(m.kind, MarkKind::Rect { radius, width: 0.0, .. } if radius > 0.0)).expect("a pill");
        assert_eq!(first.ink, InkRole::Accent);
    }

    #[test]
    fn dots_with_hour_numbers_draw_the_quarter_numbers() {
        let mut c = ClockWidget { face: ClockFace::Analog, date: false, weather: false, dial_numbers: true, ..ClockWidget::default() };
        c.analog.marks = DialMarks::Dots;
        let marks = analog_face(&c, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed);
        let numbers: Vec<&str> = marks.iter().filter_map(|m| match &m.kind {
            MarkKind::Text { text, .. } => Some(text.as_str()),
            _ => None,
        }).collect();
        assert_eq!(numbers, ["12", "3", "6", "9"]);
        assert!(marks.iter().filter(|m| matches!(m.kind, MarkKind::Text { .. })).all(|m| m.ink == InkRole::Accent));
        let mut off = c.clone();
        off.dial_numbers = false;
        let marks = analog_face(&off, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed);
        assert!(!marks.iter().any(|m| matches!(m.kind, MarkKind::Text { .. })));
        assert!(marks.iter().any(|m| matches!(&m.kind, MarkKind::Disc { r, .. } if *r == dial::DOT_MAJOR) && m.ink == InkRole::Accent));
    }

    #[test]
    fn the_pill_weather_shows_without_the_date_and_vice_versa() {
        let capsules = |marks: &[Mark]| marks.iter().filter(|m| matches!(m.kind, MarkKind::Rect { radius, width: 0.0, .. } if radius > 0.0)).count();
        let mut c = ClockWidget { face: ClockFace::Analog, date: false, weather: true, ..ClockWidget::default() };
        c.analog.date_style = DateStyle::Pill;
        let marks = analog_face(&c, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed);
        assert_eq!(capsules(&marks), 1, "only the weather pill");
        assert!(marks.iter().any(|m| matches!(m.kind, MarkKind::Icon { name: "sun", .. })));
        assert!(marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "23°")));
        assert!(!marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "Sat 22")));
        let mut date_only = c.clone();
        date_only.date = true;
        date_only.weather = false;
        let marks = analog_face(&date_only, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed);
        assert_eq!(capsules(&marks), 1, "only the date pill");
        assert!(marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "Sat 22")));
        assert!(!marks.iter().any(|m| matches!(m.kind, MarkKind::Icon { .. })));
        let mut neither = c.clone();
        neither.weather = false;
        assert_eq!(capsules(&analog_face(&neither, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed)), 0);
        assert!(date_pills(&neither, &strings(), 1.0, dial::R, 0.0, FontRole::Widgets, &mut Fixed).is_empty());
    }

    #[test]
    fn a_filled_dial_with_a_chosen_tone_puts_the_hands_on_the_foreground_ink() {
        let mut c = ClockWidget { face: ClockFace::Analog, date: false, weather: false, ..ClockWidget::default() };
        c.analog.dial_fill = true;
        c.analog.marks = DialMarks::None;
        c.look.tone = Tone::Accent;
        assert_eq!(dial_ink(&c), InkRole::Fg);
        let hands = |c: &ClockWidget| {
            analog_face(c, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed).into_iter().filter(|m| matches!(m.kind, MarkKind::Line { .. })).map(|m| m.ink).collect::<Vec<_>>()
        };
        assert_eq!(hands(&c).len(), 2, "the hour and minute hands");
        assert!(hands(&c).iter().all(|ink| *ink == InkRole::Fg));
        let mut auto = c.clone();
        auto.look.tone = Tone::Auto;
        assert_eq!(dial_ink(&auto), InkRole::OnContainer);
        assert!(hands(&auto).iter().all(|ink| *ink == InkRole::OnContainer));
    }

    #[test]
    fn both_seconds_styles_and_a_wild_dial_turn_stay_finite() {
        for seconds_style in [SecondsStyle::Hand, SecondsStyle::Dot] {
            let mut c = ClockWidget { face: ClockFace::Analog, seconds: true, ..ClockWidget::default() };
            c.analog.seconds_style = seconds_style;
            c.analog.dial_turn = 720.0;
            let marks = analog_face(&c, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed);
            assert!(marks.iter().any(|m| m.live && m.ink == InkRole::Accent), "{seconds_style:?}");
            assert!(
                marks.iter().all(|m| {
                    let b = m.bounds();
                    b.0.is_finite() && b.1.is_finite() && b.2.is_finite() && b.3.is_finite()
                }),
                "{seconds_style:?}"
            );
        }
    }
}
