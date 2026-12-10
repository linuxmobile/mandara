//! Painted calendars: the month grid with today marked by any shape, this
//! week on one row, what's coming up with date chips, and a big date tile.
//! Events come from Studio → Calendar's sources; a click opens the clock
//! panel's calendar. They redraw with the minute (a new day, an event
//! passing).

use chrono::{DateTime, Datelike as _, Local, NaiveDate, Weekday};
use mandara_config::desktop_widgets::{DateLayout, DateWidget, Tone};
use mandara_config::widget_kinds::{count, ranges};
use mandara_core::shape::Shape;
use mandara_i18n::tk;

use super::actions::Action;
use super::frame::shape_of;
use super::layout::{Composition, Hit, InkRole, Mark, MarkKind, Measure, caps, face, fit, style, tracked};
use super::lingo::Lingo;
use super::EventItem;

/// Reference sizes.
const CELL: f32 = 44.0;
const DAY: f32 = 19.0;
const HEAD: f32 = 24.0;
const HEAD_GAP: f32 = 14.0;
const WEEKDAY: f32 = 13.0;
const WEEKNUM: f32 = 12.0;
const EVENT_DOT: f32 = 2.6;
const OTHER_MONTH_ALPHA: f32 = 0.32;
const WEEKEND_ALPHA: f32 = 0.7;
const WEEK_CELL: f32 = 58.0;
/// The week card's corners: Material 3 Expressive's extra-large shape,
/// the same radius as the other own-face cards.
const WEEK_CARD_RADIUS: f32 = 28.0;
/// Air between the week card's edge and what sits in it.
const WEEK_PAD_X: f32 = 20.0;
const WEEK_PAD_Y: f32 = 18.0;
/// The month pill's text size, bold on the accent fill.
const WEEK_MONTH: f32 = 19.0;
/// Air inside the month pill around its text.
const WEEK_PILL_PAD_X: f32 = 14.0;
const WEEK_PILL_PAD_Y: f32 = 7.0;
/// Gap between the month pill and the weekday row.
const WEEK_HEADER_GAP: f32 = 14.0;
/// Gap between the weekday row and the day numbers.
const WEEK_DAY_GAP: f32 = 8.0;
/// Air around today's number inside its marker tile.
const WEEK_TILE_PAD: f32 = 6.0;
/// Gap between the day row and the event-dot row. The dot row is always
/// reserved, so the columns keep their height with no dots to show.
const WEEK_DOT_GAP: f32 = 6.0;
const AGENDA_W: f32 = 380.0;
const CHIP: f32 = 54.0;
const CHIP_GAP: f32 = 14.0;
const ROW_GAP: f32 = 12.0;
const TITLE: f32 = 19.0;
const WHEN: f32 = 14.0;
const TILE_DAY: f32 = 150.0;
const TILE_SMALL: f32 = 20.0;
const TILE_GAP: f32 = 4.0;
const TRACKING: f32 = 0.16;
const DAYS: usize = 7;
const ROWS: usize = 6;
/// Markers on small cells: their corner radius as a part of the cell.
const MARKER_RADIUS: f32 = 0.3;

/// The marker shape for a cell of `side`.
fn marker(w: &DateWidget, k: f32, side: f32) -> Shape {
    // Small marks keep their corners in proportion to themselves.
    match shape_of(w.marker, &w.look, k) {
        Shape::Rect { .. } => Shape::Rect { radius: side * MARKER_RADIUS },
        Shape::Polygon { sides, .. } => Shape::Polygon { sides, radius: side * MARKER_RADIUS / 3.0 },
        Shape::Skew { degrees, .. } => Shape::Skew { degrees, radius: side * MARKER_RADIUS / 3.0 },
        s => s,
    }
}

/// The first day of the week holding `d`, `week_start` days after Monday.
fn week_first(d: NaiveDate, week_start: u32) -> NaiveDate {
    let back = (d.weekday().num_days_from_monday() + 7 - week_start % 7) % 7;
    d - chrono::Duration::days(i64::from(back))
}

fn weekend(d: NaiveDate) -> bool {
    matches!(d.weekday(), Weekday::Sat | Weekday::Sun)
}

/// A painted calendar at `now`.
#[allow(clippy::too_many_arguments)]
pub fn date_widget(w: &DateWidget, events: &[EventItem], now: &DateTime<Local>, l: &Lingo, week_start: u32, h24: bool, k: f32, align: f32, m: &mut dyn Measure) -> Composition {
    let today = now.date_naive();
    let marks = match w.layout {
        DateLayout::Month => month(w, events, today, l, week_start, k, m),
        DateLayout::Week => week(w, events, today, l, week_start, k, m),
        DateLayout::Agenda => agenda(w, events, now, l, h24, k, m),
        DateLayout::Tile => tile(w, today, l, k, align, m),
        DateLayout::Ticket | DateLayout::Perpetual | DateLayout::MoonCalendar => super::date_cards::layout(w, today, l, week_start, k, m),
    };
    let mut c = Composition::of(marks);
    // The week strip only shows the week: it opens nothing.
    if w.layout != DateLayout::Week {
        c.hits.push(Hit { rect: (0.0, 0.0, c.size.0, c.size.1), action: Action::Panel(crate::plugins::clock::ID.into()) });
    }
    c
}

/// Whether any event touches `d`.
fn busy(events: &[EventItem], d: NaiveDate) -> bool {
    events.iter().any(|e| e.day <= d && d <= e.last_day)
}

/// The month header: `November 2026`.
fn header(l: &Lingo, today: NaiveDate) -> String {
    l.date(&today, tk("%B %Y"))
}

#[allow(clippy::too_many_arguments)]
fn month(w: &DateWidget, events: &[EventItem], today: NaiveDate, l: &Lingo, week_start: u32, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let cell = px(CELL);
    let num_w = if w.week_numbers { cell * 0.8 } else { 0.0 };
    let width = num_w + cell * DAYS as f32;
    let mut marks = Vec::new();
    let hs = style(w.look.font, px(HEAD), face::SEMIBOLD);
    let head = fit(&header(l, today), &hs, width, m);
    let (hw, hh) = m.measure(&head, &hs);
    marks.push(Mark::new(MarkKind::Text { text: head, style: hs, x: if l.rtl { width - hw } else { 0.0 }, y: 0.0, w: hw, h: hh }, InkRole::Fg));
    let first = today.with_day(1).unwrap_or(today);
    let start = week_first(first, week_start);
    let ws = tracked(style(w.look.font, px(WEEKDAY), face::BOLD), TRACKING / 2.0);
    let y0 = hh + px(HEAD_GAP);
    let col_x = |i: usize| {
        let i = if l.rtl { DAYS - 1 - i } else { i };
        (if l.rtl { 0.0 } else { num_w }) + i as f32 * cell
    };
    for i in 0..DAYS {
        let d = start + chrono::Duration::days(i as i64);
        let name = caps(&l.date(&d, "%a"));
        let name: String = name.chars().take(if l.arabic() { 1 } else { 2 }).collect();
        let (nw, nh) = m.measure(&name, &ws);
        marks.push(Mark::new(MarkKind::Text { text: name, style: ws.clone(), x: col_x(i) + (cell - nw) / 2.0, y: y0, w: nw, h: nh }, InkRole::Accent).dim(if weekend(d) { WEEKEND_ALPHA } else { 1.0 }));
    }
    let grid_y = y0 + m.measure("M", &ws).1 + px(HEAD_GAP) / 2.0;
    let ds = style(w.look.font, px(DAY), face::MEDIUM);
    let today_s = style(w.look.font, px(DAY), face::BOLD);
    let ns = style(w.look.font, px(WEEKNUM), face::MEDIUM);
    let side = cell * 0.82;
    for row in 0..ROWS {
        let row_start = start + chrono::Duration::days((row * DAYS) as i64);
        if row > 0 && row_start.month() != first.month() && row_start > first {
            break;
        }
        let y = grid_y + row as f32 * cell;
        if w.week_numbers {
            let n = l.digits(row_start.iso_week().week().to_string());
            let (nw, nh) = m.measure(&n, &ns);
            let x = if l.rtl { width - num_w + (num_w - nw) / 2.0 } else { (num_w - nw) / 2.0 };
            marks.push(Mark::new(MarkKind::Text { text: n, style: ns.clone(), x, y: y + (cell - nh) / 2.0, w: nw, h: nh }, InkRole::Fg).dim(OTHER_MONTH_ALPHA));
        }
        for i in 0..DAYS {
            let d = row_start + chrono::Duration::days(i as i64);
            let x = col_x(i);
            let c = (x + cell / 2.0, y + cell / 2.0);
            let is_today = d == today;
            if is_today {
                marks.push(Mark::new(MarkKind::Shaped { x: c.0 - side / 2.0, y: c.1 - side / 2.0, w: side, h: side, shape: marker(w, k, side), width: 0.0 }, InkRole::Accent));
            }
            let n = l.digits(d.day().to_string());
            let (nw, nh) = m.measure(&n, if is_today { &today_s } else { &ds });
            let alpha = if d.month() != first.month() { OTHER_MONTH_ALPHA } else if weekend(d) { WEEKEND_ALPHA } else { 1.0 };
            marks.push(Mark::new(MarkKind::Text { text: n, style: if is_today { today_s.clone() } else { ds.clone() }, x: c.0 - nw / 2.0, y: c.1 - nh / 2.0, w: nw, h: nh }, if is_today { InkRole::OnAccent } else { InkRole::Fg }).dim(if is_today { 1.0 } else { alpha }));
            if w.event_dots && busy(events, d) {
                marks.push(Mark::new(MarkKind::Disc { c: (c.0, c.1 + side / 2.0 - px(EVENT_DOT) * 1.6), r: px(EVENT_DOT) }, if is_today { InkRole::OnAccent } else { InkRole::Accent }));
            }
        }
    }
    marks
}

fn week(w: &DateWidget, events: &[EventItem], today: NaiveDate, l: &Lingo, week_start: u32, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let cw = px(WEEK_CELL);
    let pad_x = px(WEEK_PAD_X);
    let pad_y = px(WEEK_PAD_Y);
    // Automatic keeps the ink that reads on the card's dark fill; a
    // chosen colour puts the text on the foreground ink instead. The
    // fills (card, pill, today tile) stay dark and accent either way.
    let ink = if w.look.tone == Tone::Auto { InkRole::OnDark } else { InkRole::Fg };
    let start = week_first(today, week_start);
    let days: Vec<NaiveDate> = (0..DAYS).map(|i| start + chrono::Duration::days(i as i64)).collect();
    let card_w = 2.0 * pad_x + DAYS as f32 * cw;
    // The month pill at the reading start. Its text shrinks to fit the
    // card's inner width rather than being cut: a month name is never
    // ellipsised.
    let pill_text = header(l, today);
    let mut pill_style = style(w.look.font, px(WEEK_MONTH), face::BOLD);
    let (pw0, _) = m.measure(&pill_text, &pill_style);
    let avail = (card_w - 2.0 * pad_x - 2.0 * px(WEEK_PILL_PAD_X)).max(1.0);
    if pw0 > avail {
        pill_style.size *= avail / pw0;
    }
    let (pill_tw, pill_th) = m.measure(&pill_text, &pill_style);
    let pill_w = pill_tw + 2.0 * px(WEEK_PILL_PAD_X);
    let pill_h = pill_th + 2.0 * px(WEEK_PILL_PAD_Y);
    // Weekday labels: the short name cut like the month grid's (one
    // character in Arabic, two elsewhere), in plain sentence case.
    let ws = style(w.look.font, px(WEEKDAY), face::MEDIUM);
    let weekdays: Vec<String> = days.iter().map(|d| l.date(d, "%a").chars().take(if l.arabic() { 1 } else { 2 }).collect()).collect();
    let weekday_sizes: Vec<(f32, f32)> = weekdays.iter().map(|t| m.measure(t, &ws)).collect();
    let weekday_h = weekday_sizes.iter().map(|s| s.1).fold(0.0, f32::max);
    // Day numbers first, so today's tile and the row's height are known
    // before anything is placed.
    let ds = style(w.look.font, px(DAY) * 1.25, face::SEMIBOLD);
    let today_ds = style(w.look.font, px(DAY) * 1.25, face::BOLD);
    let numbers: Vec<String> = days.iter().map(|d| l.digits(d.day().to_string())).collect();
    let number_sizes: Vec<(f32, f32)> = days.iter().zip(&numbers).map(|(d, n)| m.measure(n, if *d == today { &today_ds } else { &ds })).collect();
    let today_i = days.iter().position(|d| *d == today).unwrap_or(0);
    let (tw0, th0) = number_sizes[today_i];
    let tile_side = tw0.max(th0) + 2.0 * px(WEEK_TILE_PAD);
    let day_row_h = number_sizes.iter().map(|s| s.1).fold(tile_side, f32::max);
    let weekday_y = pad_y + pill_h + px(WEEK_HEADER_GAP);
    let day_y = weekday_y + weekday_h + px(WEEK_DAY_GAP);
    let dot_row_h = px(WEEK_DOT_GAP) + 2.0 * px(EVENT_DOT);
    let card_h = day_y + day_row_h + dot_row_h + pad_y;
    let mut marks = Vec::new();
    // The card itself: the widget's own face, so no generic plate.
    marks.push(Mark::new(MarkKind::Rect { x: 0.0, y: 0.0, w: card_w, h: card_h, radius: px(WEEK_CARD_RADIUS).min(card_h / 2.0), width: 0.0 }, InkRole::Dark).flat());
    let pill_x = if l.rtl { card_w - pad_x - pill_w } else { pad_x };
    marks.push(Mark::new(MarkKind::Rect { x: pill_x, y: pad_y, w: pill_w, h: pill_h, radius: pill_h / 2.0, width: 0.0 }, InkRole::Accent).flat());
    marks.push(Mark::new(MarkKind::Text { text: pill_text, style: pill_style, x: pill_x + px(WEEK_PILL_PAD_X), y: pad_y + px(WEEK_PILL_PAD_Y), w: pill_tw, h: pill_th }, InkRole::OnAccent));
    for i in 0..DAYS {
        let d = days[i];
        let col = if l.rtl { DAYS - 1 - i } else { i };
        let centre_x = pad_x + col as f32 * cw + cw / 2.0;
        let is_today = d == today;
        let (nw, nh) = weekday_sizes[i];
        marks.push(Mark::new(MarkKind::Text { text: weekdays[i].clone(), style: ws.clone(), x: centre_x - nw / 2.0, y: weekday_y, w: nw, h: nh }, ink).dim(face::DIM));
        let (dw, dh) = number_sizes[i];
        let num_x = centre_x - dw / 2.0;
        let num_y = day_y + (day_row_h - dh) / 2.0;
        if is_today {
            // Only the number sits on the tile, centred on its box; the
            // weekday label above keeps the dim ink of the others.
            marks.push(Mark::new(MarkKind::Shaped { x: centre_x - tile_side / 2.0, y: num_y + dh / 2.0 - tile_side / 2.0, w: tile_side, h: tile_side, shape: marker(w, k, tile_side), width: 0.0 }, InkRole::Accent).flat());
        }
        marks.push(Mark::new(MarkKind::Text { text: numbers[i].clone(), style: if is_today { today_ds.clone() } else { ds.clone() }, x: num_x, y: num_y, w: dw, h: dh }, if is_today { InkRole::OnAccent } else { ink }));
        if w.event_dots && busy(events, d) {
            marks.push(Mark::new(MarkKind::Disc { c: (centre_x, day_y + day_row_h + px(WEEK_DOT_GAP) + px(EVENT_DOT)), r: px(EVENT_DOT) }, InkRole::Accent));
        }
    }
    marks
}

fn agenda(w: &DateWidget, events: &[EventItem], now: &DateTime<Local>, l: &Lingo, h24: bool, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let width = px(AGENDA_W);
    let chip = px(CHIP);
    let ts = style(w.look.font, px(TITLE), face::SEMIBOLD);
    let es = style(w.look.font, px(WHEN), face::MEDIUM);
    let ms = tracked(style(w.look.font, px(WHEN) * 0.85, face::BOLD), TRACKING);
    let ds = style(w.look.font, px(TITLE) * 1.2, face::BOLD);
    let mut marks = vec![Mark::new(MarkKind::Rect { x: 0.0, y: 0.0, w: width, h: 1.0, radius: 0.0, width: 0.0 }, InkRole::Fg).dim(0.0)];
    let upcoming: Vec<&EventItem> = events.iter().filter(|e| e.end_ms > now.timestamp_millis()).take(count(w.rows, ranges::AGENDA_ROWS) as usize).collect();
    if upcoming.is_empty() {
        let text = l.word(tk("Nothing coming up"));
        let (tw, th) = m.measure(&text, &ts);
        marks.push(Mark::new(MarkKind::Text { text, style: ts, x: if l.rtl { width - tw } else { 0.0 }, y: 0.0, w: tw, h: th }, InkRole::Fg).dim(face::DIM));
        return marks;
    }
    let shape = marker(w, k, chip);
    let mut y = 0.0;
    for e in upcoming {
        let (chip_x, text_x, text_w) = if l.rtl { (width - chip, 0.0, width - chip - px(CHIP_GAP)) } else { (0.0, chip + px(CHIP_GAP), width - chip - px(CHIP_GAP)) };
        let ink = e.color.map_or(InkRole::Accent, InkRole::Rgb);
        marks.push(Mark::new(MarkKind::Shaped { x: chip_x, y, w: chip, h: chip, shape, width: 0.0 }, ink).dim(face::DIM));
        let mon = caps(&l.date(&e.day, "%b"));
        let (mw, mh) = m.measure(&mon, &ms);
        let dn = l.digits(e.day.day().to_string());
        let (dw, dh) = m.measure(&dn, &ds);
        let top = y + (chip - mh - dh) / 2.0;
        marks.push(Mark::new(MarkKind::Text { text: mon, style: ms.clone(), x: chip_x + (chip - mw) / 2.0, y: top, w: mw, h: mh }, InkRole::OnAccent));
        marks.push(Mark::new(MarkKind::Text { text: dn, style: ds.clone(), x: chip_x + (chip - dw) / 2.0, y: top + mh, w: dw, h: dh }, InkRole::OnAccent));
        let title = fit(&e.title, &ts, text_w, m);
        let (tw, th) = m.measure(&title, &ts);
        let when = if e.all_day {
            l.word(tk("All day"))
        } else {
            let start = DateTime::from_timestamp_millis(e.start_ms).map(|t| t.with_timezone(&Local)).unwrap_or(*now);
            l.digits(if h24 { start.format("%H:%M").to_string() } else { start.format("%-I:%M %p").to_string() })
        };
        let (ww, wh) = m.measure(&when, &es);
        let tx = |w0: f32| if l.rtl { text_x + text_w - w0 } else { text_x };
        let ty = y + (chip - th - wh) / 2.0;
        marks.push(Mark::new(MarkKind::Text { text: title, style: ts.clone(), x: tx(tw), y: ty, w: tw, h: th }, InkRole::Fg));
        marks.push(Mark::new(MarkKind::Text { text: when, style: es.clone(), x: tx(ww), y: ty + th, w: ww, h: wh }, InkRole::Fg).dim(face::DIM));
        y += chip + px(ROW_GAP);
    }
    marks
}

fn tile(w: &DateWidget, today: NaiveDate, l: &Lingo, k: f32, align: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let ss = tracked(style(w.look.font, px(TILE_SMALL), face::BOLD), TRACKING);
    let ds = style(w.look.font, px(TILE_DAY), face::BLACK);
    let (day, month) = (l.digits(today.day().to_string()), l.date(&today, "%B"));
    let lines = [(caps(&l.date(&today, "%A")), &ss, InkRole::Accent, 1.0, false), (day, &ds, InkRole::Fg, 1.0, true), (caps(&month), &ss, InkRole::Fg, face::DIM, false)];
    let sizes: Vec<(f32, f32)> = lines.iter().map(|(t, s, ..)| m.measure(t, s)).collect();
    let width = sizes.iter().map(|s| s.0).fold(0.0, f32::max);
    let mut y = 0.0;
    let mut marks = Vec::new();
    for ((text, st, ink, alpha, big), (tw, th)) in lines.into_iter().zip(sizes) {
        // Big numerals carry a tall line box: tighten it.
        let h = if big { th * TIGHT } else { th };
        marks.push(Mark::new(MarkKind::Text { text, style: st.clone(), x: (width - tw) * align, y: y - (th - h) / 2.0, w: tw, h: th }, ink).dim(alpha));
        y += h + px(TILE_GAP);
    }
    marks
}

/// How much of a big numeral's line box the tile keeps.
const TIGHT: f32 = 0.84;

#[cfg(test)]
mod tests {
    use super::super::layout::tests::Fixed;
    use super::*;
    use chrono::TimeZone as _;

    fn en() -> Lingo {
        Lingo::of(&mandara_config::desktop_widgets::TextOptions { language: "en".into(), ..Default::default() }, false)
    }

    fn mark_text<'a>(c: &'a Composition, text: &str) -> &'a Mark {
        c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text: t, .. } if t == text)).unwrap_or_else(|| panic!("{text:?} is written"))
    }

    fn pill(c: &Composition) -> &Mark {
        c.marks.iter().find(|m| m.ink == InkRole::Accent && matches!(m.kind, MarkKind::Rect { .. })).expect("the month pill")
    }

    fn tile(c: &Composition) -> &Mark {
        c.marks.iter().find(|m| m.ink == InkRole::Accent && matches!(m.kind, MarkKind::Shaped { .. })).expect("today's tile")
    }

    fn assert_inside(c: &Composition) {
        for m in &c.marks {
            let b = m.bounds();
            assert!([b.0, b.1, b.2, b.3].iter().all(|v| v.is_finite()), "finite bounds: {b:?}");
            assert!(b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= c.size.0 + 0.01 && b.3 <= c.size.1 + 0.01, "inside the card: {b:?} in {:?}", c.size);
        }
    }

    fn week_at(now: &DateTime<Local>, events: &[EventItem], l: &Lingo, w: &DateWidget) -> Composition {
        date_widget(w, events, now, l, 0, true, 1.0, 0.0, &mut Fixed)
    }

    #[test]
    fn every_layout_lays_out() {
        let now = Local.with_ymd_and_hms(2026, 11, 1, 10, 0, 0).unwrap();
        let day = now.date_naive();
        let events = vec![EventItem { day, last_day: day, start_ms: now.timestamp_millis() + 3_600_000, end_ms: now.timestamp_millis() + 7_200_000, all_day: false, title: "Dentist".into(), color: None }];
        let l = Lingo::of(&Default::default(), false);
        for layout in [DateLayout::Month, DateLayout::Week, DateLayout::Agenda, DateLayout::Tile] {
            let w = DateWidget { layout, week_numbers: true, ..Default::default() };
            let c = date_widget(&w, &events, &now, &l, 0, true, 1.0, 0.0, &mut Fixed);
            assert!(c.size.0 > 50.0 && c.size.1 > 50.0, "{layout:?} {:?}", c.size);
            // The week strip opens nothing; the other calendars open the clock panel.
            assert_eq!(c.hits.len(), if layout == DateLayout::Week { 0 } else { 1 }, "{layout:?}");
        }
        assert!(busy(&events, day) && !busy(&events, day.succ_opt().unwrap()));
        assert_eq!(week_first(day, 6), day, "1 Nov 2026 is a Sunday");
    }

    #[test]
    fn the_week_strip_is_a_card_with_a_month_pill_and_a_today_tile() {
        // Wednesday 9 December 2026; the week runs Monday 7th to Sunday 13th.
        let now = Local.with_ymd_and_hms(2026, 12, 9, 10, 0, 0).unwrap();
        let l = en();
        let w = DateWidget { layout: DateLayout::Week, ..Default::default() };
        let c = week_at(&now, &[], &l, &w);
        assert_inside(&c);
        // The card is the first mark and fills the whole box.
        let card = &c.marks[0];
        assert_eq!(card.ink, InkRole::Dark);
        assert!(!card.casts, "the card is flat");
        match &card.kind {
            MarkKind::Rect { radius, .. } => assert!((*radius - WEEK_CARD_RADIUS).abs() < 0.01, "extra-large corners: {radius}"),
            other => panic!("the first mark is the card rect: {other:?}"),
        }
        assert_eq!(card.bounds(), (0.0, 0.0, c.size.0, c.size.1));
        // The pill header: today's month and year, bold on the accent,
        // at the reading start (left in English), fully round.
        let head_text = header(&l, now.date_naive());
        assert_eq!(head_text, "December 2026");
        let head = mark_text(&c, &head_text);
        assert_eq!(head.ink, InkRole::OnAccent);
        assert!(matches!(&head.kind, MarkKind::Text { style, .. } if style.weight == face::BOLD), "the month is bold");
        let (pb, hb) = (pill(&c).bounds(), head.bounds());
        assert!((pb.0 - WEEK_PAD_X).abs() < 0.01, "the pill starts at the card's edge: {pb:?}");
        assert!(pb.0 <= hb.0 && hb.2 <= pb.2 && pb.1 <= hb.1 && hb.3 <= pb.3, "the text sits in the pill");
        assert!((hb.0 - pb.0 - WEEK_PILL_PAD_X).abs() < 0.01 && (pb.2 - hb.2 - WEEK_PILL_PAD_X).abs() < 0.01, "padded inside the pill");
        assert!(matches!(&pill(&c).kind, MarkKind::Rect { radius, .. } if (*radius * 2.0 - (pb.3 - pb.1)).abs() < 0.01), "the pill's ends are fully round");
        // Weekday labels: two characters, sentence case, plain medium,
        // dimmed — today's included, with no highlight of its own.
        for label in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
            let m = mark_text(&c, label);
            assert_eq!(m.ink, InkRole::OnDark, "{label} keeps the base ink");
            assert!((m.opacity - face::DIM).abs() < 0.01, "{label} is dimmed");
            assert!(matches!(&m.kind, MarkKind::Text { style, .. } if style.weight == face::MEDIUM && style.tracking == 0.0), "{label} is plain medium");
        }
        let numbers: Vec<&str> = c.marks.iter().filter_map(|m| match &m.kind {
            MarkKind::Text { text, .. } if text.chars().all(|ch| ch.is_ascii_digit()) => Some(text.as_str()),
            _ => None,
        }).collect();
        assert_eq!(numbers, ["7", "8", "9", "10", "11", "12", "13"], "Monday 7th to Sunday 13th");
        // Today: only its number is tiled, bold on the accent.
        let (tb, nb, wb) = (tile(&c).bounds(), mark_text(&c, "9").bounds(), mark_text(&c, "We").bounds());
        assert!(tb.0 < nb.0 && tb.1 < nb.1 && tb.2 > nb.2 && tb.3 > nb.3, "the tile holds the number: {tb:?} over {nb:?}");
        assert!(tb.1 >= wb.3, "the tile does not reach today's weekday label: {tb:?}, label {wb:?}");
        let today_num = mark_text(&c, "9");
        assert_eq!(today_num.ink, InkRole::OnAccent);
        assert!(matches!(&today_num.kind, MarkKind::Text { style, .. } if style.weight == face::BOLD), "today's number is bold");
        assert_eq!(mark_text(&c, "7").ink, InkRole::OnDark, "other numbers keep the automatic ink");
        // And nothing else is drawn: card, pill and its text, seven labels
        // and numbers, and today's tile.
        assert_eq!(c.marks.len(), 1 + 2 + 7 * 2 + 1, "no other rows or marks");
    }

    #[test]
    fn the_week_strip_puts_a_chosen_tone_on_the_foreground_ink() {
        let now = Local.with_ymd_and_hms(2026, 12, 9, 10, 0, 0).unwrap();
        let w = DateWidget {
            layout: DateLayout::Week,
            look: mandara_config::desktop_widgets::Look { tone: Tone::Accent, ..Default::default() },
            ..Default::default()
        };
        let c = week_at(&now, &[], &en(), &w);
        assert_eq!(mark_text(&c, "7").ink, InkRole::Fg, "a chosen colour puts the numbers on the foreground ink");
        assert_eq!(mark_text(&c, "Mo").ink, InkRole::Fg);
        assert_eq!(mark_text(&c, "9").ink, InkRole::OnAccent, "today still sits on the accent tile");
        assert!(c.marks.iter().any(|m| m.ink == InkRole::Dark && matches!(m.kind, MarkKind::Rect { .. })), "the card fill stays");
        assert_eq!(pill(&c).ink, InkRole::Accent, "the pill fill stays");
    }

    #[test]
    fn week_event_dots_follow_the_toggle_and_busy_days() {
        let now = Local.with_ymd_and_hms(2026, 12, 9, 10, 0, 0).unwrap();
        let busy_day = now.date_naive() - chrono::Duration::days(2);
        let events = [EventItem { day: busy_day, last_day: busy_day, start_ms: now.timestamp_millis(), end_ms: now.timestamp_millis() + 3_600_000, all_day: false, title: "Dentist".into(), color: None }];
        let dots = |on: bool| -> Vec<InkRole> {
            let w = DateWidget { layout: DateLayout::Week, event_dots: on, ..Default::default() };
            let c = week_at(&now, &events, &en(), &w);
            c.marks.iter().filter_map(|m| match m.kind { MarkKind::Disc { .. } => Some(m.ink), _ => None }).collect()
        };
        let shown = dots(true);
        assert_eq!(shown.len(), 1, "one busy day, one dot");
        assert_eq!(shown[0], InkRole::Accent);
        assert!(dots(false).is_empty(), "no dots with the toggle off");
        // The dot row is reserved either way: the card keeps its height.
        let w = DateWidget { layout: DateLayout::Week, event_dots: false, ..Default::default() };
        assert_eq!(week_at(&now, &events, &en(), &w).size, week_at(&now, &[], &en(), &w).size);
    }

    #[test]
    fn the_week_strip_mirrors_in_right_to_left() {
        let now = Local.with_ymd_and_hms(2026, 12, 9, 10, 0, 0).unwrap();
        let w = DateWidget { layout: DateLayout::Week, ..Default::default() };
        let ltr = week_at(&now, &[], &en(), &w);
        let ar = Lingo::of(&mandara_config::desktop_widgets::TextOptions { language: "ar".into(), ..Default::default() }, false);
        assert!(ar.rtl && ar.arabic());
        let rtl = week_at(&now, &[], &ar, &w);
        assert_inside(&rtl);
        // The pill leads from the right, its text right-aligned inside it.
        let (pb, lb) = (pill(&rtl).bounds(), pill(&ltr).bounds());
        assert!((pb.2 - (rtl.size.0 - WEEK_PAD_X)).abs() < 0.01, "the pill ends at the card's right edge: {pb:?}");
        assert!((lb.0 - WEEK_PAD_X).abs() < 0.01, "and at the left in English: {lb:?}");
        let head = rtl.marks.iter().find(|m| m.ink == InkRole::OnAccent && matches!(m.kind, MarkKind::Text { .. })).expect("the pill text").bounds();
        assert!((pb.2 - head.2 - WEEK_PILL_PAD_X).abs() < 0.01, "the month hugs the pill's start edge");
        // Today's column mirrors: Wednesday third from the start either way.
        let centre = |c: &Composition| { let b = mark_text(c, "9").bounds(); (b.0 + b.2) / 2.0 };
        let (cl, cr) = (centre(&ltr), centre(&rtl));
        assert!(cr > cl && (cl + cr - rtl.size.0).abs() < 0.01, "today mirrors: {cl} to {cr} of {}", rtl.size.0);
    }

    #[test]
    fn a_week_straddling_a_month_keeps_todays_month_in_the_pill() {
        // Thursday 31 December 2026; the week runs into January.
        let now = Local.with_ymd_and_hms(2026, 12, 31, 10, 0, 0).unwrap();
        let l = en();
        let w = DateWidget { layout: DateLayout::Week, ..Default::default() };
        let c = week_at(&now, &[], &l, &w);
        assert_inside(&c);
        assert_eq!(header(&l, now.date_naive()), "December 2026");
        assert_eq!(mark_text(&c, "December 2026").ink, InkRole::OnAccent);
        let numbers: Vec<&str> = c.marks.iter().filter_map(|m| match &m.kind {
            MarkKind::Text { text, .. } if text.chars().all(|ch| ch.is_ascii_digit()) => Some(text.as_str()),
            _ => None,
        }).collect();
        assert_eq!(numbers, ["28", "29", "30", "31", "1", "2", "3"]);
        assert_eq!(mark_text(&c, "31").ink, InkRole::OnAccent, "today is the 31st");
    }
}
