//! The clock faces added after the first ten: the time in a shape,
//! dot-matrix digits, a digit per tile, a slanted HUD and hands over
//! giant numerals — plus the configurable analog dial (scalloped,
//! dotted, numbered, blade hands).
//!
//! Like [`super::layout`], every function returns marks in physical px for
//! `k` physical px per reference px; only seconds go to the live plane.

use std::f32::consts::{FRAC_PI_2, TAU};

use mandara_config::desktop_widgets::{AnalogOptions, ClockWidget, DateStyle, DialMarks, FontRole, HandStyle, PlateShape, SecondsStyle, Tone};
use mandara_core::shape::rotate;

use super::frame::shape_of;
use super::layout::{ClockStrings, InkRole, Mark, MarkKind, Measure, caps, face, style, tracked};

/// Reference sizes (px at a 1080 px tall display).
mod size {
    pub const SHAPE_BOX: f32 = 300.0;
    pub const SHAPE_TIME: f32 = 84.0;
    /// The widest the hero time may be, fraction of the shape's side:
    /// lobed shapes pull in at the edges, so the time shrinks to fit
    /// inside the shape instead of spilling over its rim.
    pub const SHAPE_TIME_MAX_FRAC: f32 = 0.68;
    pub const SHAPE_DATE: f32 = 22.0;
    pub const SHAPE_DATE_GAP: f32 = 16.0;
    pub const DOT_PITCH: f32 = 18.0;
    pub const DOT_RADIUS: f32 = 0.44;
    /// Opacity of an unlit dot: a faint tonal tile in the accent, so the
    /// whole 5 × 7 field reads as one textured hero on the plate without
    /// competing with the lit dots.
    pub const UNLIT_ALPHA: f32 = 0.16;
    pub const GLYPH_GAP: f32 = 1.0;
    pub const MATRIX_DATE: f32 = 15.0;
    pub const MATRIX_DATE_GAP: f32 = 18.0;
    pub const MATRIX_TRACKING: f32 = 0.22;
    pub const BOX_W: f32 = 92.0;
    pub const BOX_H: f32 = 124.0;
    pub const BOX_GAP: f32 = 10.0;
    pub const BOX_PAIR_GAP: f32 = 30.0;
    pub const BOX_DIGIT: f32 = 92.0;
    pub const BOX_RIM: f32 = 2.0;
    /// Connected digit tiles: the outer corners of each hour/minute pair
    /// take Material 3 Expressive's extra-large shape (28 px), the corners
    /// between paired tiles a small radius, so each pair reads as one
    /// grouped shape.
    pub const BOX_OUTER_RADIUS: f32 = 28.0;
    pub const BOX_INNER_RADIUS: f32 = 8.0;
    pub const CHIP: f32 = 15.0;
    pub const CHIP_PAD_X: f32 = 9.0;
    pub const CHIP_PAD_Y: f32 = 3.0;
    pub const CHIP_GAP: f32 = 6.0;
    pub const HUD_TIME: f32 = 150.0;
    pub const HUD_META_SMALL: f32 = 18.0;
    pub const HUD_META_DAY: f32 = 40.0;
    pub const HUD_META_PART: f32 = 26.0;
    pub const HUD_GAP: f32 = 22.0;
    pub const HUD_MOON: f32 = 34.0;
    pub const HUD_TRACKING: f32 = 0.15;
    pub const NUMERALS_SIZE: f32 = 250.0;
    pub const NUMERALS_R: f32 = 150.0;
    pub const MOON_DARK_ALPHA: f32 = 0.2;
}

/// Points along a moon's lit limb and terminator.
const MOON_STEPS: usize = 32;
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

/// The moon at `phase` (0 new … ½ full) as a dark disc and its lit part.
pub fn moon(c: (f32, f32), r: f32, phase: f32, lit: InkRole) -> Vec<Mark> {
    let mut marks = vec![Mark::new(MarkKind::Disc { c, r }, lit).dim(size::MOON_DARK_ALPHA)];
    let waxing = phase < 0.5;
    let side = if waxing { 1.0 } else { -1.0 };
    let k = (phase * TAU).cos();
    let mut pts = Vec::with_capacity(MOON_STEPS * 2 + 2);
    for i in 0..=MOON_STEPS {
        let t = -FRAC_PI_2 + std::f32::consts::PI * i as f32 / MOON_STEPS as f32;
        pts.push((c.0 + side * r * t.cos(), c.1 + r * t.sin()));
    }
    for i in (0..=MOON_STEPS).rev() {
        let t = -FRAC_PI_2 + std::f32::consts::PI * i as f32 / MOON_STEPS as f32;
        pts.push((c.0 + side * r * k * t.cos(), c.1 + r * t.sin()));
    }
    marks.push(Mark::new(MarkKind::Poly { pts }, lit));
    marks
}

// ── Shape ────────────────────────────────────────────────────────────────

/// The time centred in one filled expressive shape, the date under
/// it. The shape stays in one orientation and the hero time shrinks
/// to fit inside it, so the time never spills over a lobe. Automatic
/// ink is the container pair ([`InkRole::OnContainer`] on
/// [`InkRole::Container`]); a chosen colour puts the time on the
/// foreground ink instead, as on the filled analog dial.
pub fn shape_face(c: &ClockWidget, s: &ClockStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    use size::*;
    let px = |v: f32| v * k;
    let side = px(SHAPE_BOX);
    let shape = shape_of(c.face_options.shape, &c.look, k);
    let centre = (side / 2.0, side / 2.0);
    let pts = shape.outline(side, side);
    let mut marks = vec![Mark::new(MarkKind::Poly { pts }, InkRole::Container)];
    let mut ts = style(c.look.font, px(SHAPE_TIME), face::BOLD);
    let (tw, _) = m.measure(&s.time, &ts);
    let max_w = side * SHAPE_TIME_MAX_FRAC;
    if tw > max_w {
        ts.size *= max_w / tw;
    }
    let ink = if c.look.tone == Tone::Auto { InkRole::OnContainer } else { InkRole::Fg };
    marks.push(centred(s.time.clone(), ts, centre, m, ink));
    if c.date {
        let ds = style(c.look.font, px(SHAPE_DATE), face::MEDIUM);
        let date = if s.day_month.is_empty() { s.weekday.clone() } else { format!("{}{}{}", s.weekday, face::SEPARATOR, s.day_month) };
        let (dw, dh) = m.measure(&date, &ds);
        marks.push(Mark::new(MarkKind::Text { text: date, style: ds, x: (side - dw) / 2.0, y: side + px(SHAPE_DATE_GAP), w: dw, h: dh }, InkRole::Fg).dim(face::DIM));
    }
    marks
}

// ── Dot matrix ───────────────────────────────────────────────────────────

/// 5 × 7 dot-matrix digits, row by row, `1` lit.
fn dot_glyph(ch: char) -> Option<&'static [&'static str]> {
    Some(match ch {
        '0' => &["01110", "10001", "10011", "10101", "11001", "10001", "01110"],
        '1' => &["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
        '2' => &["01110", "10001", "00001", "00010", "00100", "01000", "11111"],
        '3' => &["11111", "00010", "00100", "00010", "00001", "10001", "01110"],
        '4' => &["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
        '5' => &["11111", "10000", "11110", "00001", "00001", "10001", "01110"],
        '6' => &["00110", "01000", "10000", "11110", "10001", "10001", "01110"],
        '7' => &["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
        '8' => &["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
        '9' => &["01110", "10001", "10001", "01111", "00001", "00010", "01100"],
        ':' => &["0", "0", "1", "0", "1", "0", "0"],
        _ => return None,
    })
}

/// The time as round dots on the widget's plate: lit discs in the
/// foreground ink (the colon in the accent), unlit ones as faint tonal
/// accent tiles, and the date in small caps under it. The face draws no
/// container of its own, so the generic plate is its tonal containment.
pub fn matrix_face(c: &ClockWidget, s: &ClockStrings, k: f32, align: f32, m: &mut dyn Measure) -> Vec<Mark> {
    use size::*;
    let px = |v: f32| v * k;
    let pitch = px(DOT_PITCH);
    let mut marks = Vec::new();
    let mut x = 0.0;
    // Digits stay left to right (a time), whatever the language.
    let text = format!("{}:{}", s.hours, s.minutes);
    for ch in text.chars() {
        let Some(rows) = dot_glyph(ch) else { continue };
        let colon = ch == ':';
        for (r, row) in rows.iter().enumerate() {
            for (col, bit) in row.chars().enumerate() {
                let lit = bit == '1';
                let (cx, cy) = (x + (col as f32 + 0.5) * pitch, (r as f32 + 0.5) * pitch);
                let kind = MarkKind::Disc { c: (cx, cy), r: pitch * DOT_RADIUS };
                let (ink, opacity) = if lit {
                    if colon { (InkRole::Accent, 1.0) } else { (InkRole::Fg, 1.0) }
                } else {
                    (InkRole::Accent, UNLIT_ALPHA)
                };
                marks.push(Mark::new(kind, ink).dim(opacity));
            }
        }
        x += (rows[0].len() as f32 + GLYPH_GAP) * pitch;
    }
    let width = x - GLYPH_GAP * pitch;
    let height = 7.0 * pitch;
    if c.date {
        let ds = tracked(style(FontRole::Mono, px(MATRIX_DATE), face::MEDIUM), MATRIX_TRACKING);
        let date = caps(&format!("{}{}{}", s.weekday, face::SEPARATOR, s.day_month));
        let (dw, dh) = m.measure(&date, &ds);
        let dx = (width - dw).max(0.0) * align - (dw - width).max(0.0) * (1.0 - align);
        marks.push(Mark::new(MarkKind::Text { text: date, style: ds, x: dx, y: height + px(MATRIX_DATE_GAP), w: dw, h: dh }, InkRole::Fg).dim(face::DIM));
    }
    marks
}

// ── Boxes ────────────────────────────────────────────────────────────────

/// Each digit in its own connected tile, an AM / PM pair of chips under
/// them. The hour pair and the minute pair are each one grouped shape:
/// big expressive corners on the pair's outside, small corners between
/// its tiles, no rim line around the fill.
pub fn boxes_face(c: &ClockWidget, s: &ClockStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    use size::*;
    let px = |v: f32| v * k;
    let role = c.look.font;
    let (bw, bh) = (px(BOX_W), px(BOX_H));
    let ds = style(role, px(BOX_DIGIT), face::BOLD);
    let mut marks = Vec::new();
    let mut x = 0.0;
    let digits: Vec<char> = s.hours.chars().chain(s.minutes.chars()).collect();
    for (i, d) in digits.iter().enumerate() {
        if i == 2 {
            x += px(BOX_PAIR_GAP) - px(BOX_GAP);
            marks.push(Mark::new(MarkKind::Disc { c: (x - px(BOX_PAIR_GAP) / 2.0 + px(BOX_GAP) / 2.0, bh * 0.36), r: px(BOX_RIM) * 2.0 }, InkRole::Accent).flat());
            marks.push(Mark::new(MarkKind::Disc { c: (x - px(BOX_PAIR_GAP) / 2.0 + px(BOX_GAP) / 2.0, bh * 0.64), r: px(BOX_RIM) * 2.0 }, InkRole::Accent).flat());
        }
        // Corners clockwise from the top-left. The first tile of a pair
        // takes the big radius on its left, the second on its right; the
        // corners facing each other inside the pair stay small.
        let (outer, inner) = (px(BOX_OUTER_RADIUS), px(BOX_INNER_RADIUS));
        let corners = if i.is_multiple_of(2) { [outer, inner, inner, outer] } else { [inner, outer, outer, inner] };
        marks.push(Mark::new(MarkKind::RectCorners { x, y: 0.0, w: bw, h: bh, corners, width: 0.0 }, InkRole::Plate));
        marks.push(centred(d.to_string(), ds.clone(), (x + bw / 2.0, bh / 2.0), m, InkRole::OnPlate));
        x += bw + px(BOX_GAP);
    }
    let width = x - px(BOX_GAP);
    let y = bh;
    if s.meridiem.is_some() {
        let y = y + px(CHIP_GAP) * 2.0;
        let cs = style(role, px(CHIP), face::SEMIBOLD);
        let pm = s.hour >= HOURS as u32;
        let chips: Vec<(String, bool)> = s.meridiem_pair.iter().cloned().zip([!pm, pm]).collect();
        let sizes: Vec<(f32, f32)> = chips.iter().map(|(t, _)| m.measure(t, &cs)).collect();
        let total: f32 = sizes.iter().map(|(w, _)| w + 2.0 * px(CHIP_PAD_X)).sum::<f32>() + px(CHIP_GAP);
        // The chips trail the time: at the end edge in reading order
        // (right to left, that edge is the left).
        let mut cx = if s.rtl { 0.0 } else { width - total };
        for ((t, on), (tw, th)) in chips.into_iter().zip(sizes) {
            let (w, h) = (tw + 2.0 * px(CHIP_PAD_X), th + 2.0 * px(CHIP_PAD_Y));
            let pill = MarkKind::Rect { x: cx, y, w, h, radius: h / 2.0, width: if on { 0.0 } else { px(BOX_RIM) / 2.0 } };
            marks.push(Mark::new(pill, if on { InkRole::Accent } else { InkRole::Fg }).dim(if on { 1.0 } else { face::DIM }));
            marks.push(Mark::new(MarkKind::Text { text: t, style: cs.clone(), x: cx + px(CHIP_PAD_X), y: y + px(CHIP_PAD_Y), w: tw, h: th }, if on { InkRole::OnAccent } else { InkRole::Fg }).dim(if on { 1.0 } else { face::DIM }));
            cx += w + px(CHIP_GAP);
        }
    }
    marks
}

// ── HUD ──────────────────────────────────────────────────────────────────

/// Heavy slanted time, then a slanted column: the part of the day, the
/// weekday, the date, and the moon.
pub fn hud_face(c: &ClockWidget, s: &ClockStrings, k: f32, rtl: bool, m: &mut dyn Measure) -> Vec<Mark> {
    use size::*;
    let px = |v: f32| v * k;
    let role = c.look.font;
    let slant = c.face_options.slant().to_radians().tan();
    let ts = style(role, px(HUD_TIME), face::BLACK);
    let (tw, th) = m.measure(&s.time, &ts);
    let mut marks = vec![Mark::new(MarkKind::SlantText { text: s.time.clone(), style: ts, x: 0.0, y: 0.0, w: tw, h: th, slant }, InkRole::Fg)];
    let mut col = Vec::new();
    let mut y = th * 0.12;
    for (text, size, weight, ink, tracking) in [
        (caps(&s.day_part), HUD_META_SMALL, face::BOLD, InkRole::Fg, HUD_TRACKING),
        (s.weekday_short.clone(), HUD_META_DAY, face::BLACK, InkRole::Fg, 0.0),
        (caps(&s.day_month), HUD_META_PART, face::BOLD, InkRole::Accent, 0.0),
    ] {
        if !c.date && ink == InkRole::Accent {
            continue;
        }
        let st = tracked(style(role, px(size), weight), tracking);
        let (w, h) = m.measure(&text, &st);
        col.push((Mark::new(MarkKind::SlantText { text, style: st, x: 0.0, y, w, h, slant }, ink).flat(), w));
        y += h;
    }
    let col_w = col.iter().map(|(_, w)| *w).fold(0.0, f32::max);
    let gap = px(HUD_GAP);
    let col_x = tw + th * slant.max(0.0) + gap;
    for (mut mk, _) in col {
        mk.shift(col_x, 0.0);
        marks.push(mk);
    }
    if c.face_options.moon {
        let r = px(HUD_MOON);
        marks.extend(moon((col_x + col_w + gap + r, th * 0.5), r, s.moon_phase, InkRole::Accent).into_iter().map(Mark::flat));
    }
    if rtl {
        // The time stays where reading starts: on the right.
        let width = marks.iter().map(|m| m.bounds().2).fold(0.0, f32::max);
        for mk in &mut marks {
            let (x0, _, x1, _) = mk.bounds();
            mk.shift(width - x1 - x0, 0.0);
        }
    }
    marks
}

// ── Analog dials ─────────────────────────────────────────────────────────

/// A hand from the centre: a rounded line, or a blade (filled or outlined).
fn hand(c: (f32, f32), turn: f32, reach: f32, width: f32, style: HandStyle, ink: InkRole) -> Mark {
    let tip = at(c, turn, reach);
    match style {
        HandStyle::Classic => Mark::new(MarkKind::Line { a: c, b: tip, width }, ink),
        HandStyle::Fill | HandStyle::Hollow => {
            // A blade: widest a fifth of the way out, a rounded tail.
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

/// How much wider than the line width a blade hand gets, where its widest
/// point sits along it, and the outline of a hollow one.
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
    /// The hour hand is this much wider than the minute hand.
    pub const HOUR_TO_MINUTE_W: f32 = 10.0 / 6.0;
    pub const SECOND_REACH: f32 = 0.88;
    pub const SECOND_TAIL: f32 = 0.16;
    pub const SECOND_W: f32 = 2.5;
    pub const SECOND_DOT: f32 = 7.0;
    pub const CAP: f32 = 9.0;
    /// The hole in the centre pin, of the cap's radius.
    pub const CAP_HOLE: f32 = 0.45;
    pub const SECOND_CAP: f32 = 5.0;
    pub const DATE: f32 = 24.0;
    pub const DATE_GAP: f32 = 24.0;
    pub const DOT_MAJOR: f32 = 6.0;
    pub const DOT_MINOR: f32 = 3.5;
    pub const BUBBLE: f32 = 26.0;
    pub const BUBBLE_TEXT: f32 = 22.0;
    pub const BUBBLE_AT: f32 = 0.55;
    /// The pill row under the dial: its text, icon, padding and gap.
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
    // Material 3 Expressive's two-tone hands: the minute hand in the accent.
    let minute_ink = if o.two_tone_hands { InkRole::Accent } else { on };
    marks.push(hand(centre, minute_turn, r * minute_reach, mw, if o.hour_hand == HandStyle::Hollow { HandStyle::Hollow } else { HandStyle::Classic }, minute_ink));
    // The centre pin, with a hole when the dial is filled (a donut).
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
        // The live plane covers the whole sweep (the hand moves inside it).
        marks.push(Mark::new(MarkKind::Disc { c: centre, r: r * dial::SECOND_REACH + px(dial::SECOND_DOT) }, InkRole::Fg).dim(0.0).live());
    }
    // The pill row carries the weather as well as the date, so it shows
    // when either is on; the other styles are the date alone.
    match o.date_style {
        DateStyle::Under if c.date => {
            let ds = style(role, px(dial::DATE), face::MEDIUM);
            let date = if s.day_month.is_empty() { s.weekday.clone() } else { format!("{}{}{}", s.weekday, face::SEPARATOR, s.day_month) };
            let (dw, dh) = m.measure(&date, &ds);
            let x = (2.0 * r - dw) * align;
            marks.push(Mark::new(MarkKind::Text { text: date, style: ds, x, y: 2.0 * r + px(dial::DATE_GAP), w: dw, h: dh }, InkRole::Fg).dim(face::DIM));
        }
        DateStyle::Bubble | DateStyle::Box if c.date => {
            // The day at three o'clock (nine in right-to-left text).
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

/// A capsule behind content laid out at the origin: the content shifted by
/// the padding, the capsule's marks and its `(width, height)`.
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
        // "Mon 11": the short weekday and the day, in the clock's digits.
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
    // Right to left, the row mirrors: the weather leads.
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
    // Shapes with lobes pull in at the edge: marks sit a lobe deeper.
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

// ── Numerals ─────────────────────────────────────────────────────────────

/// Analog hands over the hour and the minute written as giant numerals:
/// the numerals are the hero (their strength is the face's own setting),
/// and the hands are two-tone like the analog dial's — the hour in the
/// foreground ink, the minute in the accent, round a foreground pin.
pub fn numerals_face(c: &ClockWidget, s: &ClockStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    use size::*;
    let px = |v: f32| v * k;
    let r = px(NUMERALS_R);
    let centre = (r, r);
    let ns = style(c.look.font, px(NUMERALS_SIZE), face::BLACK);
    let alpha = c.face_options.numerals();
    let (hw, hh) = m.measure(&s.hours, &ns);
    let (mw, mh) = m.measure(&s.minutes, &ns);
    // The hours up and to the start, the minutes down and to the end,
    // overlapping in the middle.
    let mut marks = vec![
        Mark::new(MarkKind::Text { text: s.hours.clone(), style: ns.clone(), x: r - hw * 0.8, y: r - hh * 0.86, w: hw, h: hh }, InkRole::Fg).dim(alpha),
        Mark::new(MarkKind::Text { text: s.minutes.clone(), style: ns, x: r - mw * 0.2, y: r - mh * 0.14, w: mw, h: mh }, InkRole::Accent).dim(alpha),
    ];
    let o = &c.analog;
    let minute_turn = s.minute as f32 / MINUTES;
    let hour_turn = ((s.hour % HOURS as u32) as f32 + s.minute as f32 / MINUTES) / HOURS as f32;
    let mw = px(o.hand_width());
    marks.push(hand(centre, hour_turn, r * dial::HOUR_REACH, mw * dial::HOUR_TO_MINUTE_W, o.hour_hand, InkRole::Fg));
    marks.push(hand(centre, minute_turn, r * dial::MINUTE_REACH, mw, if o.hour_hand == HandStyle::Hollow { HandStyle::Hollow } else { HandStyle::Classic }, InkRole::Accent));
    marks.push(Mark::new(MarkKind::Disc { c: centre, r: px(dial::CAP) }, InkRole::Fg));
    marks
}

#[cfg(test)]
mod tests {
    use super::super::layout::tests::{Fixed, strings};
    use super::*;
    use mandara_config::desktop_widgets::ClockFace;

    #[test]
    fn every_glyph_has_its_rows() {
        for ch in "0123456789:".chars() {
            let d = dot_glyph(ch).unwrap();
            assert_eq!(d.len(), 7, "{ch}");
            assert!(d.iter().all(|r| r.len() == d[0].len()), "{ch}");
        }
    }

    #[test]
    fn the_moon_is_dark_at_new_and_lit_at_full() {
        let area = |pts: &[(f32, f32)]| (0..pts.len()).map(|i| pts[i].0 * pts[(i + 1) % pts.len()].1 - pts[(i + 1) % pts.len()].0 * pts[i].1).sum::<f32>().abs() / 2.0;
        let lit = |phase: f32| match &moon((0.0, 0.0), 10.0, phase, InkRole::Fg)[1].kind {
            MarkKind::Poly { pts } => area(pts),
            _ => unreachable!(),
        };
        let disc = std::f32::consts::PI * 100.0;
        assert!(lit(0.0) < disc * 0.02 && lit(0.5) > disc * 0.97 && (lit(0.25) - disc / 2.0).abs() < disc * 0.03);
    }

    #[test]
    fn every_new_face_lays_out_inside_its_box() {
        for face in [ClockFace::Shape, ClockFace::DotMatrix, ClockFace::Boxes, ClockFace::Hud, ClockFace::Numerals, ClockFace::Analog] {
            for date_style in [DateStyle::Bubble, DateStyle::Pill] {
                for k in [1.0, 2.0] {
                    let mut c = ClockWidget { face, seconds: true, ..ClockWidget::default() };
                    c.analog.marks = DialMarks::Numbers;
                    c.analog.date_style = date_style;
                    let comp = super::super::layout::clock(&c, &strings(), k, 0.0, false, &mut Fixed);
                    assert!(comp.size.0 > 50.0 && comp.size.1 > 50.0, "{face:?} k={k}: {:?}", comp.size);
                    for m in &comp.marks {
                        let b = m.bounds();
                        assert!(b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= comp.size.0 + 0.01 && b.3 <= comp.size.1 + 0.01, "{face:?} {date_style:?} k={k}: {m:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_shape_face_fits_its_hero_time_inside_the_shape() {
        use mandara_config::desktop_widgets::PlateShape;
        for shape in [PlateShape::Cookie, PlateShape::Flower, PlateShape::Pentagon, PlateShape::Circle] {
            for k in [1.0, 2.0] {
                let mut c = ClockWidget { face: ClockFace::Shape, ..ClockWidget::default() };
                c.face_options.shape = shape;
                for rtl in [false, true] {
                    let s = ClockStrings { rtl, ..strings() };
                    let marks = shape_face(&c, &s, k, &mut Fixed);
                    // The filled shape first, in the container tone.
                    assert!(matches!(marks[0].kind, MarkKind::Poly { .. }) && marks[0].ink == InkRole::Container, "{shape:?} k={k}");
                    let time = marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "12:35")).expect("the hero time");
                    let tb = time.bounds();
                    let side = size::SHAPE_BOX * k;
                    assert!(tb.2 - tb.0 <= side * size::SHAPE_TIME_MAX_FRAC * 1.01 + 1.0, "{shape:?} k={k} rtl={rtl}: time {tb:?} wider than its shape");
                    assert_eq!(time.ink, InkRole::OnContainer, "automatic ink on the container");
                    assert!(!time.live, "no seconds plane");
                }
            }
        }
        // A chosen colour reaches the time; the date under the shape
        // follows its toggle and never leaves a trailing separator.
        let mut chosen = ClockWidget { face: ClockFace::Shape, ..ClockWidget::default() };
        chosen.look.tone = Tone::Accent;
        let marks = shape_face(&chosen, &strings(), 1.0, &mut Fixed);
        assert_eq!(marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "12:35")).unwrap().ink, InkRole::Fg);
        let no_month = ClockStrings { day_month: String::new(), ..strings() };
        let marks = shape_face(&chosen, &no_month, 1.0, &mut Fixed);
        assert!(marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "Saturday")), "weekday alone");
        assert!(!marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text.ends_with(face::SEPARATOR.trim_end()))), "no trailing separator");
        let no_date = ClockWidget { date: false, ..chosen.clone() };
        let marks = shape_face(&no_date, &strings(), 1.0, &mut Fixed);
        assert!(!marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text.contains("Saturday"))), "no date when off");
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
        // Weather off: only the date pill.
        let off = ClockWidget { weather: false, ..c.clone() };
        assert_eq!(capsules(&analog_face(&off, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed)), 1);
        // No weather known: only the date pill.
        let unknown = ClockStrings { weather: None, ..strings() };
        assert_eq!(capsules(&analog_face(&c, &unknown, 1.0, FontRole::Widgets, 0.0, &mut Fixed)), 1);
        // Right to left, the weather leads.
        let rtl = ClockStrings { rtl: true, ..strings() };
        let first = analog_face(&c, &rtl, 1.0, FontRole::Widgets, 1.0, &mut Fixed).into_iter().find(|m| matches!(m.kind, MarkKind::Rect { radius, width: 0.0, .. } if radius > 0.0)).expect("a pill");
        assert_eq!(first.ink, InkRole::Accent);
    }

    #[test]
    fn clock_presets_stay_close_to_their_bare_size() {
        // A preset's plate may pad and grow its card a little, never remake
        // the clock: at most 35% wider than the bare face, and at most 55%
        // taller (the same fixed padding weighs more on a short face).
        // A circle plate grown to a square box's diagonal broke both for
        // the round faces (the numerals clock came out 767 px square at
        // k = 1 instead of its bare 480 × 516).
        const MAX_WIDTH_GROWTH: f32 = 1.35;
        const MAX_HEIGHT_GROWTH: f32 = 1.55;
        for face in ClockFace::ALL {
            let c = crate::desktop_plugins::clock_preset(face);
            let bare = ClockWidget::with_face(face);
            let framed = super::super::layout::with_plate(super::super::layout::clock(&c, &strings(), 1.0, 0.0, false, &mut Fixed), &c.look, 1.0, 0.0, &mut Fixed);
            let bare_framed = super::super::layout::with_plate(super::super::layout::clock(&bare, &strings(), 1.0, 0.0, false, &mut Fixed), &bare.look, 1.0, 0.0, &mut Fixed);
            assert!(framed.size.0 <= bare_framed.size.0 * MAX_WIDTH_GROWTH, "{face:?}: {} wide against bare {}", framed.size.0, bare_framed.size.0);
            assert!(framed.size.1 <= bare_framed.size.1 * MAX_HEIGHT_GROWTH, "{face:?}: {} tall against bare {}", framed.size.1, bare_framed.size.1);
            for m in &framed.marks {
                let b = m.bounds();
                assert!(b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= framed.size.0 + 0.01 && b.3 <= framed.size.1 + 0.01, "{face:?}: {m:?}");
            }
        }
        // The round faces in particular: never wider than their art by
        // more than the card's padding and growth, in either dimension.
        for face in [ClockFace::Numerals, ClockFace::Ring] {
            let c = crate::desktop_plugins::clock_preset(face);
            let bare = ClockWidget::with_face(face);
            let framed = super::super::layout::with_plate(super::super::layout::clock(&c, &strings(), 1.0, 0.0, false, &mut Fixed), &c.look, 1.0, 0.0, &mut Fixed);
            let bare_framed = super::super::layout::with_plate(super::super::layout::clock(&bare, &strings(), 1.0, 0.0, false, &mut Fixed), &bare.look, 1.0, 0.0, &mut Fixed);
            assert!(framed.size.0 <= bare_framed.size.0 * MAX_WIDTH_GROWTH && framed.size.1 <= bare_framed.size.1 * MAX_WIDTH_GROWTH, "{face:?}: {:?} against bare {:?}", framed.size, bare_framed.size);
        }
    }

    #[test]
    fn the_digit_tiles_are_connected_tonal_tiles_without_a_rim_or_week_row() {
        let c = ClockWidget { face: ClockFace::Boxes, ..ClockWidget::default() };
        for k in [1.0, 2.0] {
            let comp = super::super::layout::clock(&c, &strings(), k, 0.0, false, &mut Fixed);
            let tiles: Vec<([f32; 4], InkRole)> = comp
                .marks
                .iter()
                .filter_map(|m| match &m.kind {
                    MarkKind::RectCorners { corners, width: 0.0, .. } => Some((*corners, m.ink)),
                    _ => None,
                })
                .collect();
            assert_eq!(tiles.len(), 4, "k={k}: four digit tiles");
            let (outer, inner) = (size::BOX_OUTER_RADIUS * k, size::BOX_INNER_RADIUS * k);
            assert_eq!(tiles[0].0, [outer, inner, inner, outer], "k={k}: hour pair opens left");
            assert_eq!(tiles[1].0, [inner, outer, outer, inner], "k={k}: hour pair opens right");
            assert_eq!(tiles[2].0, [outer, inner, inner, outer], "k={k}: minute pair opens left");
            assert_eq!(tiles[3].0, [inner, outer, outer, inner], "k={k}: minute pair opens right");
            assert!(tiles.iter().all(|t| t.1 == InkRole::Plate), "k={k}: tonal tiles");
            assert!(!comp.marks.iter().any(|m| matches!(m.kind, MarkKind::Shaped { .. })), "k={k}: no rim outline round the fill");
            let texts: Vec<&str> = comp
                .marks
                .iter()
                .filter_map(|m| match &m.kind {
                    MarkKind::Text { text, .. } => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            assert!(texts.iter().all(|t| matches!(*t, "1" | "2" | "3" | "5" | "AM" | "PM")), "k={k}: digits and meridiem chips only, no week row: {texts:?}");
            for m in &comp.marks {
                let b = m.bounds();
                assert!(b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= comp.size.0 + 0.01 && b.3 <= comp.size.1 + 0.01, "k={k}: {m:?}");
            }
        }
        // The meridiem chips trail the time: at the right in left-to-right
        // text, at the left when the text reads right to left.
        let chip_x = |rtl: bool| {
            let s = ClockStrings { rtl, ..strings() };
            let comp = super::super::layout::clock(&c, &s, 1.0, 0.0, rtl, &mut Fixed);
            comp.marks
                .iter()
                .find_map(|m| match &m.kind {
                    MarkKind::Rect { x, width: 0.0, .. } => Some(*x),
                    _ => None,
                })
                .expect("the selected meridiem pill")
        };
        assert!(chip_x(false) > 0.0, "ltr chips trail at the end");
        assert!(chip_x(true).abs() < 0.01, "rtl chips trail at the left");
    }

    #[test]
    fn the_dot_matrix_is_round_tonal_dots() {
        let c = ClockWidget { face: ClockFace::DotMatrix, ..ClockWidget::default() };
        for k in [1.0, 2.0] {
            let comp = super::super::layout::clock(&c, &strings(), k, 0.0, false, &mut Fixed);
            assert!(!comp.marks.iter().any(|m| matches!(m.kind, MarkKind::Rect { .. } | MarkKind::Shaped { .. })), "k={k}: no square pixels");
            let discs: Vec<&Mark> = comp.marks.iter().filter(|m| matches!(m.kind, MarkKind::Disc { .. })).collect();
            assert!(!discs.is_empty(), "k={k}: dots");
            let r = size::DOT_PITCH * size::DOT_RADIUS * k;
            assert!(discs.iter().all(|m| matches!(&m.kind, MarkKind::Disc { r: dr, .. } if (*dr - r).abs() < 0.01)), "k={k}: every dot one round size");
            assert!(discs.iter().any(|m| m.ink == InkRole::Fg && m.opacity == 1.0), "k={k}: lit digits in the foreground ink");
            assert!(discs.iter().any(|m| m.ink == InkRole::Accent && m.opacity == 1.0), "k={k}: the colon in the accent");
            assert!(discs.iter().any(|m| m.ink == InkRole::Accent && (m.opacity - size::UNLIT_ALPHA).abs() < 0.01), "k={k}: unlit dots are faint tonal tiles");
            for m in &comp.marks {
                let b = m.bounds();
                assert!(b.1 >= -0.01 && b.2 <= comp.size.0 + 0.01 && b.3 <= comp.size.1 + 0.01, "k={k}: {m:?}");
            }
        }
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
        // The numbers stand where the major dots were, in the majors' accent.
        assert!(marks.iter().filter(|m| matches!(m.kind, MarkKind::Text { .. })).all(|m| m.ink == InkRole::Accent));
        // Numbers off: the major dots themselves, in the accent, and no text.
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
        // Date off, weather on: only the weather pill.
        let marks = analog_face(&c, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed);
        assert_eq!(capsules(&marks), 1, "only the weather pill");
        assert!(marks.iter().any(|m| matches!(m.kind, MarkKind::Icon { name: "sun", .. })));
        assert!(marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "23°")));
        assert!(!marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "Sat 22")));
        // Date on, weather off: only the date pill.
        let mut date_only = c.clone();
        date_only.date = true;
        date_only.weather = false;
        let marks = analog_face(&date_only, &strings(), 1.0, FontRole::Widgets, 0.0, &mut Fixed);
        assert_eq!(capsules(&marks), 1, "only the date pill");
        assert!(marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "Sat 22")));
        assert!(!marks.iter().any(|m| matches!(m.kind, MarkKind::Icon { .. })));
        // Both off: no row at all, and the pill row itself is empty too.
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
        // Automatic tone keeps the on-container ink, for contrast on the fill.
        let mut auto = c.clone();
        auto.look.tone = Tone::Auto;
        assert_eq!(dial_ink(&auto), InkRole::OnContainer);
        assert!(hands(&auto).iter().all(|ink| *ink == InkRole::OnContainer));
    }

    #[test]
    fn the_numerals_clock_keeps_its_numerals_hero_and_two_tone_hands() {
        let c = ClockWidget { face: ClockFace::Numerals, ..ClockWidget::default() };
        let marks = numerals_face(&c, &strings(), 1.0, &mut Fixed);
        // The strength setting reaches both giant numerals.
        let strength = c.face_options.numerals();
        let shown: Vec<f32> = marks.iter().filter(|m| matches!(m.kind, MarkKind::Text { .. })).map(|m| m.opacity).collect();
        assert_eq!(shown, [strength, strength]);
        // Two-tone hands like the analog dial's: the hour in the
        // foreground ink, the minute in the accent, round a foreground pin.
        let hands: Vec<InkRole> = marks.iter().filter(|m| matches!(m.kind, MarkKind::Line { .. })).map(|m| m.ink).collect();
        assert_eq!(hands, [InkRole::Fg, InkRole::Accent]);
        assert!(marks.iter().any(|m| matches!(m.kind, MarkKind::Disc { .. }) && m.ink == InkRole::Fg));
        // A stronger setting draws stronger numerals.
        let mut bold = c.clone();
        bold.face_options.numerals = 0.9;
        let marks = numerals_face(&bold, &strings(), 1.0, &mut Fixed);
        assert!(marks.iter().filter(|m| matches!(m.kind, MarkKind::Text { .. })).all(|m| m.opacity == 0.9));
    }

    #[test]
    fn both_seconds_styles_and_a_wild_dial_turn_stay_finite() {
        for seconds_style in [SecondsStyle::Hand, SecondsStyle::Dot] {
            let mut c = ClockWidget { face: ClockFace::Analog, seconds: true, ..ClockWidget::default() };
            c.analog.seconds_style = seconds_style;
            // A hand-written turn far past a full turn clamps, so the
            // dial's points stay finite.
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
