//! Information on the desktop: a machine card (like a terminal fetch),
//! screen time and an "at a glance" line.

use chrono::{DateTime, Local};
use mandara_config::Units;
use mandara_config::desktop_widgets::{FetchLayout, FetchWidget, GlanceWidget, ScreenTimeWidget, StatsMeasure, StatsWidget, Tone};
use mandara_config::widget_kinds::{count, ranges};
use mandara_core::shape::Shape;
use mandara_i18n::tk;

use super::actions::Action;
use super::layout::{Composition, Hit, InkRole, Mark, MarkKind, Measure, caps, face, fit, style, tracked};
use super::lingo::Lingo;
use super::empty::{self, Empty};
use super::{FetchInfo, GlanceInfo, ScreenInfo, StatsInfo};

/// Reference sizes.
const TEXT: f32 = 17.0;
const SMALL: f32 = 13.0;
const BIG: f32 = 44.0;
const GAP: f32 = 12.0;
const LINE_GAP: f32 = 5.0;
const LOGO: f32 = 110.0;
const ICON: f32 = 20.0;
const SWATCH: f32 = 16.0;
const SWATCH_GAP: f32 = 6.0;
/// The hairline under `user@host`: its gaps, thickness and strength.
const RULE_GAP: f32 = 6.0;
const RULE_H: f32 = 1.5;
const RULE_ALPHA: f32 = 0.35;
/// The tile behind the screen glyph when there's no distribution logo:
/// corner radius and glyph as shares of its side, and its strength.
const LOGO_TILE_RADIUS: f32 = 0.28;
const LOGO_GLYPH: f32 = 0.56;
const LOGO_TILE_ALPHA: f32 = 0.16;
/// Screen time's total: smaller than the other big numbers, so the days
/// and apps under it carry the widget.
const SCREEN_BIG: f32 = 34.0;
/// Widest a machine card's value runs before it is cut with an ellipsis
/// (a long processor name), reference px.
const VALUE_W: f32 = 300.0;
const BAR_W: f32 = 24.0;
const BAR_H: f32 = 72.0;
const BAR_GAP: f32 = 10.0;
const LIST_W: f32 = 260.0;
const TRACK_ALPHA: f32 = 0.18;
const TRACKING: f32 = 0.1;
const SEPARATOR: &str = "·";
/// Swatches in the fetch card's colour row (the palette's roles).
const SWATCHES: usize = 8;
const SECS_PER_MINUTE: i64 = 60;
const MINUTES_PER_HOUR: i64 = 60;

/// The system stats cards: one rounded tonal card per picked measure
/// (like the countdown's tiles), reference px. A card a measure of its
/// own is the wide shape — header, hero number, history line and a foot
/// of the other readings; several measures side by side are the narrower
/// tiles without the foot (each tile there already is another reading).
/// The badge shape is each measure's own (below), its pastel turn too,
/// so the cards tell apart at a glance — the same shapes the panels use
/// for the same measures.
const STATS_TILE_W: f32 = 240.0;
const STATS_CARD_W: f32 = 340.0;
const STATS_TILE_GAP: f32 = 12.0;
const STATS_TILE_RADIUS: f32 = 28.0;
const STATS_TILE_PAD: f32 = 20.0;
const STATS_BADGE: f32 = 34.0;
/// Badge fits per measure (shape parameters and glyph share of the
/// badge), the panels' own: CPU a four-sided cookie, memory a square,
/// graphics a diagonal pill, temperature a sunny six-bump cookie,
/// battery a bun. Glyph shares are fitted to each shape's body (a
/// glyph sized for a square bursts a pinched or domed shape), measured
/// against the M3E shape chart.
const BADGE_COOKIE4_DEPTH: f32 = 0.2;
const BADGE_SQUARE_R: f32 = 9.0;
const BADGE_SUNNY_DEPTH: f32 = 0.15;
const GLYPH_SHARE_COOKIE4: f32 = 0.52;
const GLYPH_SHARE_SQUARE: f32 = 0.58;
const GLYPH_SHARE_PILL: f32 = 0.48;
const GLYPH_SHARE_SUNNY: f32 = 0.46;
const GLYPH_SHARE_BUN: f32 = 0.5;
const GLYPH_SHARE_ARCH: f32 = 0.5;
/// Header row height (the badge's side), and the gap after it.
const STATS_HEADER_H: f32 = 34.0;
const STATS_HEADER_GAP: f32 = 10.0;
/// Gap between the badge and the title beside it.
const STATS_BADGE_GAP: f32 = 10.0;
/// The hero number and the gap between it and its history line.
const STATS_HERO: f32 = 46.0;
const STATS_GRAPH_TOP: f32 = 8.0;
/// History line height and stroke.
const STATS_GRAPH_H: f32 = 34.0;
const STATS_GRAPH_W: f32 = 2.5;
/// Lowest graph ceiling for a load: a history peaking below it draws
/// against it, so a quiet machine's line keeps its shape without
/// magnifying it past 5× (the Resources panel's micro-chart rule).
/// The temperature line is drawn on its absolute span instead.
const STATS_GRAPH_MIN_CEILING: f32 = 0.2;
/// The foot of single-measure cards: its height, the gap above it, the
/// glyph and text sizes and the gap between readings.
const STATS_FOOTER_TOP: f32 = 12.0;
const STATS_FOOTER_H: f32 = 20.0;
const STATS_FOOTER_ICON: f32 = 15.0;
const STATS_FOOTER_TEXT: f32 = 13.0;
const STATS_FOOTER_GAP: f32 = 10.0;
/// The foot's figures shrink toward this floor (by this step) before a
/// reading is dropped from its end.
const STATS_FOOTER_MIN: f32 = 10.5;
const STATS_FOOTER_STEP: f32 = 0.5;
/// The header's corner pill: height, side padding, glyph, the gap
/// between glyph and figure, and text.
const STATS_PILL_H: f32 = 24.0;
const STATS_PILL_PAD_X: f32 = 8.0;
const STATS_PILL_ICON: f32 = 12.0;
const STATS_PILL_GAP: f32 = 6.0;
const STATS_PILL_TEXT: f32 = 11.5;
/// Card title size.
const STATS_LABEL: f32 = 16.0;

/// `9 h 2 min` / `14 min` for a span of minutes.
fn span(minutes: i64, l: &Lingo) -> String {
    let (h, m) = (minutes / MINUTES_PER_HOUR, minutes % MINUTES_PER_HOUR);
    let text = if h > 0 { l.word(tk("{hours} h {minutes} min")).replace("{hours}", &h.to_string()) } else { l.word(tk("{minutes} min")) };
    l.digits(text.replace("{minutes}", &m.to_string()))
}

/// `user@host`, or whichever of the two is known (nothing when neither is).
pub(super) fn fetch_head(f: &FetchInfo) -> Option<String> {
    match (f.user.trim(), f.host.trim()) {
        ("", "") => None,
        (user, "") => Some(user.to_string()),
        ("", host) => Some(host.to_string()),
        (user, host) => Some(format!("{user}@{host}")),
    }
}

/// The machine card's rows `(icon, key, value)`: only what is known. An
/// uptime under a minute (not read yet) and an unknown memory size are
/// left out rather than shown as zero.
pub(super) fn fetch_rows(f: &FetchInfo, l: &Lingo) -> Vec<(&'static str, &'static str, String)> {
    let up_min = (f.uptime_s / SECS_PER_MINUTE.unsigned_abs()) as i64;
    let uptime = if up_min > 0 { span(up_min, l) } else { String::new() };
    let mem = if f.memory.1 > 0 { format!("{} / {}", crate::widgets::system::format_bytes(f.memory.0), crate::widgets::system::format_bytes(f.memory.1)) } else { String::new() };
    [
        ("monitor", tk("OS"), f.os.clone()),
        ("terminal", tk("Kernel"), f.kernel.clone()),
        ("window", tk("Compositor"), f.desktop.clone()),
        ("cpu", tk("CPU"), f.cpu.clone()),
        ("gauge", tk("GPU"), f.gpu.clone()),
        ("memory", tk("Memory"), mem),
        ("timer", tk("Uptime"), uptime),
        ("terminal", tk("Shell"), f.shell.clone()),
        ("maximize", tk("Screen"), f.screen.clone()),
    ]
    .into_iter()
    .filter(|(_, _, v)| !v.trim().is_empty())
    .collect()
}

/// The machine card.
pub fn fetch(w: &FetchWidget, f: &FetchInfo, palette: &[(String, u32)], l: &Lingo, k: f32, m: &mut dyn Measure) -> Composition {
    let px = |v: f32| v * k;
    let rows = fetch_rows(f, l);
    let mut marks = Vec::new();
    let mono = w.layout == FetchLayout::Terminal;
    let font = if mono { mandara_config::desktop_widgets::FontRole::Mono } else { w.look.font };
    let ts = style(font, px(TEXT), face::MEDIUM);
    let ks = style(font, px(TEXT), face::BOLD);
    let logo = px(LOGO);
    let text_x = if w.logo { logo + px(GAP) * 2.0 } else { 0.0 };
    let mut y = 0.0;
    // The text column's width, for the rule and the colour row.
    let mut text_w: f32 = 0.0;
    match w.layout {
        FetchLayout::Terminal => {
            if let Some(head) = fetch_head(f) {
                let (hw, hh) = m.measure(&head, &ks);
                marks.push(Mark::new(MarkKind::Text { text: head, style: ks.clone(), x: text_x, y, w: hw, h: hh }, InkRole::Accent));
                y += hh + px(RULE_GAP);
                // A hairline under `user@host`, as wide as it, with smooth ends.
                marks.push(Mark::new(MarkKind::Rect { x: text_x, y, w: hw, h: px(RULE_H), radius: px(RULE_H) / 2.0, width: 0.0 }, InkRole::Fg).dim(RULE_ALPHA));
                y += px(RULE_H) + px(RULE_GAP);
                text_w = hw;
            }
            // In right-to-left text the key leads from the right and the
            // value follows to its left.
            let sizes: Vec<((String, f32, f32), (String, f32, f32))> = rows
                .iter()
                .map(|(_, key, value)| {
                    let key = if l.rtl { format!(" :{}", l.word(key)) } else { format!("{}: ", l.word(key)) };
                    let (kw, kh) = m.measure(&key, &ks);
                    let value = fit(value, &ts, px(VALUE_W), m);
                    let (vw, vh) = m.measure(&value, &ts);
                    ((key, kw, kh), (value, vw, vh))
                })
                .collect();
            let right = text_x + sizes.iter().map(|((_, kw, _), (_, vw, _))| kw + vw).fold(text_w, f32::max);
            text_w = right - text_x;
            for ((key, kw, kh), (value, vw, vh)) in sizes {
                let (kx, vx) = if l.rtl { (right - kw, right - kw - vw) } else { (text_x, text_x + kw) };
                marks.push(Mark::new(MarkKind::Text { text: key, style: ks.clone(), x: kx, y, w: kw, h: kh }, InkRole::Accent));
                marks.push(Mark::new(MarkKind::Text { text: value, style: ts.clone(), x: vx, y, w: vw, h: vh }, InkRole::Fg));
                y += kh.max(vh);
            }
        }
        FetchLayout::Rows => {
            let label_w = rows.iter().map(|(_, k0, _)| m.measure(&l.word(k0), &ts).0).fold(0.0, f32::max);
            for (icon, key, value) in &rows {
                let (_, rh) = m.measure(value, &ts);
                marks.push(Mark::new(MarkKind::Icon { name: icon, x: text_x, y: y + (rh - px(ICON)) / 2.0, size: px(ICON) }, InkRole::Accent));
                let key = l.word(key);
                let (kw, kh) = m.measure(&key, &ts);
                marks.push(Mark::new(MarkKind::Text { text: key, style: ts.clone(), x: text_x + px(ICON) + px(GAP), y, w: kw, h: kh }, InkRole::Fg).dim(face::DIM));
                let value = fit(value, &ks, px(VALUE_W), m);
                let (vw, vh) = m.measure(&value, &ks);
                marks.push(Mark::new(MarkKind::Text { text: value, style: ks.clone(), x: text_x + px(ICON) + px(GAP) * 2.0 + label_w, y, w: vw, h: vh }, InkRole::Fg));
                y += rh.max(vh) + px(LINE_GAP);
            }
        }
    }
    if w.colors && !palette.is_empty() {
        // The theme's colours as a row of round dots under the text, led
        // from the side the text reads from.
        y += px(GAP) + px(LINE_GAP);
        let n = palette.len().min(SWATCHES);
        let step = px(SWATCH) + px(SWATCH_GAP);
        let row_w = n as f32 * step - px(SWATCH_GAP);
        let x0 = if l.rtl && mono { text_x + text_w.max(row_w) - row_w } else { text_x };
        for (i, (_, rgb)) in palette.iter().take(SWATCHES).enumerate() {
            marks.push(Mark::new(MarkKind::Rect { x: x0 + i as f32 * step, y, w: px(SWATCH), h: px(SWATCH), radius: px(SWATCH) / 2.0, width: 0.0 }, InkRole::Rgb(*rgb)));
        }
        y += px(SWATCH);
    }
    if w.logo {
        // Centred on the text column; never taller than it.
        let size = logo.min(y.max(logo / 2.0));
        let top = ((y - size) / 2.0).max(0.0);
        match &f.logo {
            Some(p) => marks.push(Mark::new(MarkKind::Image { x: logo - size, y: top, w: size, h: size, pic: p.clone(), shape: Shape::SQUARE, turn: 0.0 }, InkRole::Fg)),
            None => {
                // No distribution logo: the screen glyph on a soft tile.
                let x = logo - size;
                marks.push(Mark::new(MarkKind::Rect { x, y: top, w: size, h: size, radius: size * LOGO_TILE_RADIUS, width: 0.0 }, InkRole::Accent).dim(LOGO_TILE_ALPHA));
                let glyph = size * LOGO_GLYPH;
                marks.push(Mark::new(MarkKind::Icon { name: "monitor", x: x + (size - glyph) / 2.0, y: top + (size - glyph) / 2.0, size: glyph }, InkRole::Accent));
            }
        }
    }
    if l.rtl && w.layout != FetchLayout::Terminal {
        let width = marks.iter().map(|m| m.bounds().2).fold(0.0, f32::max);
        for mk in &mut marks {
            let (x0, _, x1, _) = mk.bounds();
            mk.shift(width - x1 - x0, 0.0);
        }
    }
    Composition::of(marks)
}

/// One stats card's part of the layout: its measure, glyph on a pastel
/// badge in the measure's own shape and turn, a corner pill (a
/// second reading: the processor's temperature on the CPU card, the
/// memory's used-and-total, the graphics card's temperature), the hero
/// value, its history line scaled for the graph, and — on a card of its
/// own — the other readings in its foot.
struct StatCard {
    measure: StatsMeasure,
    icon: &'static str,
    shape: Shape,
    glyph_share: f32,
    turn: u16,
    label: String,
    hero: String,
    corner: Option<(&'static str, String)>,
    graph: Vec<f32>,
}

/// The graph values for one history: a load's against a ceiling at its
/// peak (floored, see [`STATS_GRAPH_MIN_CEILING`]) so its shape reads;
/// the temperature's already a share of its span (see `temp_fraction`).
fn graph_values(history: &[f32], measure: StatsMeasure) -> Vec<f32> {
    if measure == StatsMeasure::Temperature {
        return history.to_vec();
    }
    let peak = history.iter().copied().fold(0.0_f32, f32::max);
    let ceiling = peak.max(STATS_GRAPH_MIN_CEILING);
    history.iter().map(|v| (v / ceiling).clamp(0.0, 1.0)).collect()
}

/// Processor, memory, graphics, temperature and battery as cards. One
/// card per picked measure that has a reading, in a row in picked order
/// (mirrored right to left); a single picked measure is that measure's
/// own wider card, its foot carrying the other readings. Each card is a
/// tonal container: its glyph in the measure's own pastel shape at the
/// reading-start top corner beside its title, a corner pill with a
/// second reading at the far corner, the value big under the header and
/// its history line under that. Time runs left to right in every
/// language, like any chart. A measure with no reading leaves no card
/// (no battery on a desktop, no CPU on the first sample); with none at
/// all the widget shows its empty state instead of vanishing.
pub fn stats(w: &StatsWidget, s: &StatsInfo, l: &Lingo, units: Units, k: f32, m: &mut dyn Measure) -> Composition {
    let px = |v: f32| v * k;
    // The battery is an integer percent, written whole (its fraction
    // would floor a hair under through the shared percent formatter);
    // the load fractions go through it, in the widget's digits.
    let temp = |c: f32| l.digits(units.format_temperature(c));
    let cards: Vec<StatCard> = w
        .measures()
        .iter()
        .filter_map(|&measure| match measure {
            StatsMeasure::Cpu => s.cpu.map(|f| StatCard {
                measure,
                icon: "cpu",
                shape: Shape::Cookie { lobes: 4, depth: BADGE_COOKIE4_DEPTH },
                glyph_share: GLYPH_SHARE_COOKIE4,
                turn: 0,
                label: l.word(tk("CPU load")),
                hero: super::progress::percent(f, l),
                corner: s.temp_c.map(|c| ("thermometer", temp(c))),
                graph: graph_values(&s.cpu_history, measure),
            }),
            StatsMeasure::Memory => s.mem.map(|f| StatCard {
                measure,
                icon: "memory",
                shape: Shape::Rect { radius: px(BADGE_SQUARE_R) },
                glyph_share: GLYPH_SHARE_SQUARE,
                turn: 120,
                label: l.word(tk("RAM load")),
                hero: super::progress::percent(f, l),
                // No glyph on this pill: the badge already says memory,
                // and used-of-total is the widest pill there is.
                corner: (s.mem_bytes.1 > 0).then(|| {
                    ("", l.digits(format!("{} / {}", crate::widgets::system::format_bytes(s.mem_bytes.0), crate::widgets::system::format_bytes(s.mem_bytes.1))))
                }),
                graph: graph_values(&s.mem_history, measure),
            }),
            StatsMeasure::Gpu => s.gpu.map(|f| StatCard {
                measure,
                icon: "monitor",
                shape: Shape::Pill,
                glyph_share: GLYPH_SHARE_PILL,
                turn: 240,
                label: l.word(tk("GPU load")),
                hero: super::progress::percent(f, l),
                corner: s.gpu_temp_c.map(|c| ("thermometer", temp(c))),
                graph: graph_values(&s.gpu_history, measure),
            }),
            StatsMeasure::Shared => s.shared.map(|f| StatCard {
                measure,
                icon: "memory",
                shape: Shape::Arch,
                glyph_share: GLYPH_SHARE_ARCH,
                turn: 60,
                label: l.word(tk("Shared GPU memory")),
                hero: super::progress::percent(f, l),
                corner: (s.shared_bytes.1 > 0).then(|| {
                    ("", l.digits(format!("{} / {}", crate::widgets::system::format_bytes(s.shared_bytes.0), crate::widgets::system::format_bytes(s.shared_bytes.1))))
                }),
                graph: graph_values(&s.shared_history, measure),
            }),
            StatsMeasure::Temperature => s.temp_c.map(|c| StatCard {
                measure,
                icon: "thermometer",
                shape: Shape::Cookie { lobes: 6, depth: BADGE_SUNNY_DEPTH },
                glyph_share: GLYPH_SHARE_SUNNY,
                turn: 300,
                label: l.word(tk("Temperature")),
                hero: temp(c),
                corner: None,
                graph: graph_values(&s.temp_history, measure),
            }),
            StatsMeasure::Battery => s.battery.map(|b| StatCard {
                measure,
                icon: "battery",
                shape: Shape::Bun,
                glyph_share: GLYPH_SHARE_BUN,
                turn: 130,
                label: l.word(tk("Battery")),
                hero: l.digits(format!("{b}%")),
                corner: None,
                graph: graph_values(&s.battery_history, measure),
            }),
        })
        .collect();
    let n = cards.len();
    if n == 0 {
        return empty::layout(&Empty::new("gauge", tk("System stats"), tk("None of the readings you picked are available on this machine")), w.look.font, l, k, m);
    }
    // The other readings, for a lone card's foot: glyph and figure, in
    // canonical order, the card's own measure left out.
    let footer_of = |own: StatsMeasure| -> Vec<(&'static str, String)> {
        let item = |measure: StatsMeasure| -> Option<(&'static str, String)> {
            if measure == own {
                return None;
            }
            match measure {
                StatsMeasure::Cpu => s.cpu.map(|f| ("cpu", format!("{} {}", l.word(tk("CPU")), super::progress::percent(f, l)))),
                StatsMeasure::Memory => s.mem.map(|f| ("memory", format!("{} {}", l.word(tk("RAM")), super::progress::percent(f, l)))),
                StatsMeasure::Gpu => s.gpu.map(|f| ("monitor", format!("{} {}", l.word(tk("GPU")), super::progress::percent(f, l)))),
                StatsMeasure::Shared => s.shared.map(|f| ("memory", format!("{} {}", l.word(tk("Shared")), super::progress::percent(f, l)))),
                StatsMeasure::Temperature => s.temp_c.map(|c| ("thermometer", temp(c))),
                StatsMeasure::Battery => s.battery.map(|b| ("battery", l.digits(format!("{b}%")))),
            }
        };
        StatsMeasure::ALL.iter().filter_map(|&measure| item(measure)).collect()
    };
    let single = n == 1;
    let footer = if single { footer_of(cards[0].measure) } else { Vec::new() };
    let tw = px(if single { STATS_CARD_W } else { STATS_TILE_W });
    let gap = px(STATS_TILE_GAP);
    let pad = px(STATS_TILE_PAD);
    let role = w.look.font;
    // Automatic keeps the ink that reads on the tonal cards; a chosen
    // colour puts their text on the foreground ink instead (the
    // countdown tiles' rule).
    let ink = if w.look.tone == Tone::Auto { InkRole::OnContainer } else { InkRole::Fg };
    let badge = px(STATS_BADGE);
    let header_h = px(STATS_HEADER_H);
    let label_style = style(role, px(STATS_LABEL), face::SEMIBOLD);
    let hero_style = style(role, px(STATS_HERO), face::BLACK);
    let (_, hero_h) = m.measure("100%", &hero_style);
    let footer_text = style(role, px(STATS_FOOTER_TEXT), face::MEDIUM);
    let (_, footer_h) = m.measure("100%", &footer_text);
    let show_footer = single && !footer.is_empty();
    let th = 2.0 * pad + header_h + px(STATS_HEADER_GAP) + hero_h + px(STATS_GRAPH_TOP) + px(STATS_GRAPH_H) + if show_footer { px(STATS_FOOTER_TOP) + footer_h.max(px(STATS_FOOTER_H)) } else { 0.0 };
    let mut marks = Vec::new();
    for (i, card) in cards.iter().enumerate() {
        let col = if l.rtl { n - 1 - i } else { i };
        let x = col as f32 * (tw + gap);
        marks.push(Mark::new(MarkKind::Rect { x, y: 0.0, w: tw, h: th, radius: px(STATS_TILE_RADIUS).min(th / 2.0), width: 0.0 }, InkRole::Container));
        let start_x = |wid: f32| if l.rtl { x + tw - pad - wid } else { x + pad };
        // The badge at the reading-start corner, its glyph centred in
        // it: a light pastel fill (the measure's turn) with dark ink.
        let bx = start_x(badge);
        marks.push(Mark::new(MarkKind::Shaped { x: bx, y: pad, w: badge, h: badge, shape: card.shape, width: 0.0 }, InkRole::Pastel(card.turn)));
        let glyph = badge * card.glyph_share;
        marks.push(Mark::new(MarkKind::Icon { name: card.icon, x: bx + (badge - glyph) / 2.0, y: pad + (badge - glyph) / 2.0, size: glyph }, InkRole::OnPaper));
        // The title beside the badge, centred on the header row.
        let (lw, lh) = m.measure(&card.label, &label_style);
        let label_x = if l.rtl { bx - px(STATS_BADGE_GAP) - lw } else { bx + badge + px(STATS_BADGE_GAP) };
        marks.push(Mark::new(MarkKind::Text { text: card.label.clone(), style: label_style.clone(), x: label_x, y: pad + (header_h - lh) / 2.0, w: lw, h: lh }, ink));
        // The corner pill at the far corner, when the title leaves it
        // room: the measure's pastel at the header's height, its glyph
        // and figure in the ink that reads on paper.
        if let Some((pill_icon, pill_text)) = &card.corner {
            let pill_style = style(role, px(STATS_PILL_TEXT), face::SEMIBOLD);
            let (pw_text, ph) = m.measure(pill_text, &pill_style);
            let glyph_w = if pill_icon.is_empty() { 0.0 } else { px(STATS_PILL_ICON) + px(STATS_PILL_GAP) };
            let pill_w = 2.0 * px(STATS_PILL_PAD_X) + glyph_w + pw_text;
            let pill_h = px(STATS_PILL_H);
            let room = tw - 2.0 * pad - badge - px(STATS_BADGE_GAP) - lw - px(STATS_BADGE_GAP);
            if pill_w <= room {
                let pill_x = if l.rtl { x + pad } else { x + tw - pad - pill_w };
                let pill_y = pad + (header_h - pill_h) / 2.0;
                marks.push(Mark::new(MarkKind::Rect { x: pill_x, y: pill_y, w: pill_w, h: pill_h, radius: pill_h / 2.0, width: 0.0 }, InkRole::Pastel(card.turn)));
                // With a glyph, the text follows it in reading order:
                // after it left to right, before it (at the pill's far
                // side) right to left.
                let text_x = if l.rtl && !pill_icon.is_empty() { pill_x + px(STATS_PILL_PAD_X) } else { pill_x + px(STATS_PILL_PAD_X) + glyph_w };
                if !pill_icon.is_empty() {
                    let icon_x = if l.rtl { pill_x + pill_w - px(STATS_PILL_PAD_X) - px(STATS_PILL_ICON) } else { pill_x + px(STATS_PILL_PAD_X) };
                    marks.push(Mark::new(MarkKind::Icon { name: pill_icon, x: icon_x, y: pill_y + (pill_h - px(STATS_PILL_ICON)) / 2.0, size: px(STATS_PILL_ICON) }, InkRole::OnPaper));
                }
                marks.push(Mark::new(MarkKind::Text { text: pill_text.clone(), style: pill_style, x: text_x, y: pill_y + (pill_h - ph) / 2.0, w: pw_text, h: ph }, InkRole::OnPaper));
            }
        }
        // The hero value under the header at the reading start, shrunk
        // until it fits the card's padded width.
        let mut hero = hero_style.clone();
        let (mut bw, mut bh) = m.measure(&card.hero, &hero);
        let avail = tw - 2.0 * pad;
        if bw > avail && avail > 0.0 {
            hero.size *= avail / bw;
            let fitted = m.measure(&card.hero, &hero);
            bw = fitted.0;
            bh = fitted.1;
        }
        let hero_y = pad + header_h + px(STATS_HEADER_GAP);
        marks.push(Mark::new(MarkKind::Text { text: card.hero.clone(), style: hero, x: start_x(bw), y: hero_y, w: bw, h: bh }, ink));
        // Its history line, full width under the hero; a line starts
        // with its second sample, so a fresh card leaves the space.
        let graph_y = hero_y + hero_h + px(STATS_GRAPH_TOP);
        if card.graph.len() >= 2 {
            marks.push(Mark::new(
                MarkKind::Graph { x: x + pad, y: graph_y, w: avail, h: px(STATS_GRAPH_H), values: card.graph.clone(), width: px(STATS_GRAPH_W) },
                InkRole::Accent,
            ));
        }
        // A lone card's foot: the other readings, glyph then figure, in
        // reading order from the start edge. The figures shrink a step
        // at a time until every reading fits the card (a reading left
        // out would look like a machine that hasn't got it); only then
        // is anything dropped, from the end.
        if show_footer {
            let fy = graph_y + px(STATS_GRAPH_H) + px(STATS_FOOTER_TOP);
            let row_h = footer_h.max(px(STATS_FOOTER_H));
            let mut text_style = footer_text.clone();
            let mut widths: Vec<(f32, f32)> = footer.iter().map(|(_, text)| m.measure(text, &text_style)).collect();
            let total = |widths: &[(f32, f32)]| -> f32 {
                widths.iter().map(|(vw, _)| px(STATS_FOOTER_ICON) + px(STATS_BADGE_GAP) + vw).sum::<f32>() + px(STATS_FOOTER_GAP) * widths.len().saturating_sub(1) as f32
            };
            while total(&widths) > avail && text_style.size > px(STATS_FOOTER_MIN) {
                text_style.size = (text_style.size - px(STATS_FOOTER_STEP)).max(px(STATS_FOOTER_MIN));
                widths = footer.iter().map(|(_, text)| m.measure(text, &text_style)).collect();
            }
            let mut cursor = if l.rtl { x + tw - pad } else { x + pad };
            for ((icon, text), (vw, vh)) in footer.iter().zip(&widths) {
                let item_w = px(STATS_FOOTER_ICON) + px(STATS_BADGE_GAP) + vw;
                let room_left = if l.rtl { cursor - x - pad } else { x + tw - pad - cursor };
                if item_w > room_left {
                    break;
                }
                let icon_x = if l.rtl { cursor - px(STATS_FOOTER_ICON) } else { cursor };
                let text_x = if l.rtl { cursor - item_w } else { cursor + px(STATS_FOOTER_ICON) + px(STATS_BADGE_GAP) };
                marks.push(Mark::new(MarkKind::Icon { name: icon, x: icon_x, y: fy + (row_h - px(STATS_FOOTER_ICON)) / 2.0, size: px(STATS_FOOTER_ICON) }, ink).dim(face::DIM));
                marks.push(Mark::new(MarkKind::Text { text: text.clone(), style: text_style.clone(), x: text_x, y: fy + (row_h - vh) / 2.0, w: *vw, h: *vh }, ink).dim(face::DIM));
                cursor += if l.rtl { -(item_w + px(STATS_FOOTER_GAP)) } else { item_w + px(STATS_FOOTER_GAP) };
            }
        }
    }
    Composition::of(marks)
}

/// What screen time shows instead of numbers: the plugin is off (`None`),
/// or nothing was recorded on any of the days shown.
pub(super) fn screen_empty(s: Option<&ScreenInfo>) -> Option<Empty> {
    match s {
        None => Some(Empty::new("timer", tk("Screen time"), tk("Switch on the Screen time plugin to record your day")).setup(format!("plugins/{}", crate::plugins::screen_time::ID))),
        Some(s) if s.days.iter().all(|d| d.1 == 0) && s.top.is_empty() => Some(Empty::new("timer", tk("Nothing recorded yet"), tk("Your time in each app shows up here as you use them"))),
        Some(_) => None,
    }
}

/// The fetch card before the first machine readout lands.
pub(super) fn fetch_waiting() -> Empty {
    Empty::new("monitor", tk("Machine card"), tk("Loading…"))
}

/// Screen time: today's total, a bar per day and the top apps.
pub fn screen_time(w: &ScreenTimeWidget, s: Option<&ScreenInfo>, l: &Lingo, k: f32, m: &mut dyn Measure) -> Composition {
    let px = |v: f32| v * k;
    if let Some(e) = screen_empty(s) {
        let mut c = empty::layout(&e, w.look.font, l, k, m);
        // Recording but nothing yet: a click still opens the panel.
        if s.is_some() {
            c.hits.push(Hit { rect: (0.0, 0.0, c.size.0, c.size.1), action: Action::Panel(crate::plugins::screen_time::ID.into()) });
        }
        return c;
    }
    let Some(s) = s else { return Composition::default() };
    let hm = |secs: u64| span((secs / SECS_PER_MINUTE.unsigned_abs()) as i64, l);
    let mut marks = Vec::new();
    let today = s.days.last().map_or(0, |d| d.1);
    let ls = tracked(style(w.look.font, px(SMALL), face::BOLD), TRACKING);
    let label = caps(&l.word(tk("Screen time today")));
    let (lw, lh) = m.measure(&label, &ls);
    let bs = style(w.look.font, px(SCREEN_BIG), face::SEMIBOLD);
    let total = hm(today);
    let (tw, th) = m.measure(&total, &bs);
    let days: Vec<&(String, u64, bool)> = s.days.iter().rev().take(count(w.days, ranges::SCREEN_DAYS) as usize).collect::<Vec<_>>().into_iter().rev().collect();
    let bars_w = days.len() as f32 * (px(BAR_W) + px(BAR_GAP));
    let width = tw.max(lw).max(bars_w).max(px(LIST_W));
    let ax = |w0: f32| if l.rtl { width - w0 } else { 0.0 };
    marks.push(Mark::new(MarkKind::Text { text: label, style: ls.clone(), x: ax(lw), y: 0.0, w: lw, h: lh }, InkRole::Accent));
    marks.push(Mark::new(MarkKind::Text { text: total, style: bs, x: ax(tw), y: lh, w: tw, h: th }, InkRole::Fg));
    let mut y = lh + th + px(GAP);
    if days.len() > 1 {
        let most = days.iter().map(|d| d.1).max().unwrap_or(1).max(1) as f32;
        let ds = style(w.look.font, px(SMALL), face::MEDIUM);
        for (i, (name, secs, is_today)) in days.iter().enumerate() {
            // Days run left to right like any chart.
            let x = i as f32 * (px(BAR_W) + px(BAR_GAP));
            let h = (px(BAR_H) * *secs as f32 / most).max(px(BAR_W) / 2.0);
            marks.push(Mark::new(MarkKind::Rect { x, y, w: px(BAR_W), h: px(BAR_H), radius: px(BAR_W) / 3.0, width: 0.0 }, InkRole::Fg).dim(TRACK_ALPHA));
            marks.push(Mark::new(MarkKind::Rect { x, y: y + px(BAR_H) - h, w: px(BAR_W), h, radius: px(BAR_W) / 3.0, width: 0.0 }, if *is_today { InkRole::Accent } else { InkRole::Fg }).dim(if *is_today { 1.0 } else { face::DIM }));
            let (nw, nh) = m.measure(name, &ds);
            marks.push(Mark::new(MarkKind::Text { text: name.clone(), style: ds.clone(), x: x + (px(BAR_W) - nw) / 2.0, y: y + px(BAR_H) + px(LINE_GAP), w: nw, h: nh }, InkRole::Fg).dim(face::DIM));
        }
        y += px(BAR_H) + px(LINE_GAP) + m.measure("M", &ds).1 + px(GAP);
    }
    let ts = style(w.look.font, px(TEXT), face::MEDIUM);
    for (name, secs) in s.top.iter().take(count(w.apps, ranges::SCREEN_APPS) as usize) {
        let value = hm(*secs);
        let (vw, vh) = m.measure(&value, &ts);
        let name = fit(name, &ts, width - vw - px(GAP), m);
        let (nw, nh) = m.measure(&name, &ts);
        let (nx, vx) = if l.rtl { (width - nw, 0.0) } else { (0.0, width - vw) };
        marks.push(Mark::new(MarkKind::Text { text: name, style: ts.clone(), x: nx, y, w: nw, h: nh }, InkRole::Fg));
        marks.push(Mark::new(MarkKind::Text { text: value, style: ts.clone(), x: vx, y, w: vw, h: vh }, InkRole::Fg).dim(face::DIM));
        let f = *secs as f32 / today.max(1) as f32;
        let bar_y = y + nh.max(vh) + px(LINE_GAP) / 2.0;
        marks.push(Mark::new(MarkKind::Rect { x: 0.0, y: bar_y, w: width, h: px(LINE_GAP) / 2.0, radius: px(LINE_GAP), width: 0.0 }, InkRole::Fg).dim(TRACK_ALPHA));
        let fw = (width * f).max(px(LINE_GAP));
        marks.push(Mark::new(MarkKind::Rect { x: if l.rtl { width - fw } else { 0.0 }, y: bar_y, w: fw, h: px(LINE_GAP) / 2.0, radius: px(LINE_GAP), width: 0.0 }, InkRole::Accent));
        y = bar_y + px(GAP);
    }
    let mut c = Composition::of(marks);
    c.hits.push(Hit { rect: (0.0, 0.0, c.size.0, c.size.1), action: Action::Panel(crate::plugins::screen_time::ID.into()) });
    c
}

/// At a glance: the date (and the weather) as a quiet label over the one
/// thing worth knowing now.
#[allow(clippy::too_many_arguments)]
pub fn glance(w: &GlanceWidget, g: &GlanceInfo, weather: Option<&(&'static str, String)>, now: &DateTime<Local>, l: &Lingo, k: f32, align: f32, m: &mut dyn Measure) -> Composition {
    let px = |v: f32| v * k;
    // The label is the context; the glance itself is the hero.
    let ds = tracked(style(w.look.font, px(SMALL), face::BOLD), TRACKING);
    let date = l.date(&now.date_naive(), tk("%A, %-d %B"));
    let mut head = date;
    if w.weather
        && let Some((_, temp)) = weather
    {
        head = format!("{head}  {SEPARATOR}  {}", l.digits(temp.clone()));
    }
    let (hw, hh) = m.measure(&head, &ds);
    let ns = style(w.look.font, px(BIG) * 0.55, face::SEMIBOLD);
    let note = g.text.clone();
    let (nw, nh) = m.measure(&note, &ns);
    let icon = px(ICON);
    let width = hw.max(nw + icon + px(GAP));
    let mut marks = vec![Mark::new(MarkKind::Text { text: head, style: ds, x: (width - hw) * align, y: 0.0, w: hw, h: hh }, InkRole::Fg).dim(face::DIM)];
    let row_w = nw + icon + px(GAP);
    let x0 = (width - row_w) * align;
    let (ix, tx) = if l.rtl { (x0 + nw + px(GAP), x0) } else { (x0, x0 + icon + px(GAP)) };
    let y = hh + px(LINE_GAP) * 2.0;
    marks.push(Mark::new(MarkKind::Icon { name: g.icon, x: ix, y: y + (nh - icon) / 2.0, size: icon }, InkRole::Accent));
    marks.push(Mark::new(MarkKind::Text { text: note, style: ns, x: tx, y, w: nw, h: nh }, InkRole::Fg));
    let mut c = Composition::of(marks);
    if let Some(a) = g.action.clone() {
        c.hits.push(Hit { rect: (0.0, 0.0, c.size.0, c.size.1), action: a });
    }
    c
}


#[cfg(test)]
mod tests {
    use super::super::layout::tests::Fixed;
    use super::*;
    use chrono::TimeZone as _;

    fn l() -> Lingo {
        Lingo::of(&Default::default(), false)
    }

    #[test]
    fn info_widgets_lay_out() {
        let now = Local.with_ymd_and_hms(2026, 3, 4, 13, 0, 0).unwrap();
        let f = FetchInfo { user: "demo".into(), host: "mandara-demo".into(), os: "Arch Linux".into(), kernel: "6.1".into(), desktop: "MangoWM".into(), cpu: "Ryzen".into(), gpu: "Radeon".into(), memory: (1 << 30, 1 << 34), uptime_s: 7200, shell: "fish".into(), screen: "1920×1080".into(), logo: None };
        for layout in [FetchLayout::Terminal, FetchLayout::Rows] {
            let c = fetch(&FetchWidget { layout, ..Default::default() }, &f, &[("Primary".into(), 0x123456)], &l(), 1.0, &mut Fixed);
            assert!(c.size.0 > 100.0, "{layout:?}");
        }
        let s = ScreenInfo { days: vec![("Mon".into(), 3600, false), ("Tue".into(), 7200, true)], top: vec![("Browser".into(), 3000)] };
        assert!(screen_time(&ScreenTimeWidget::default(), Some(&s), &l(), 1.0, &mut Fixed).hits.len() == 1);
        let g = GlanceInfo { icon: "calendar", text: "Dentist in 20 min".into(), action: None };
        assert!(glance(&GlanceWidget::default(), &g, Some(&("sun", "23°".into())), &now, &l(), 1.0, 0.0, &mut Fixed).size.0 > 50.0);
    }

    #[test]
    fn long_machine_values_stay_inside_the_card() {
        let long = "AMD Ryzen 9 9950X 16-Core Processor with a much longer name than fits".to_string();
        let f = FetchInfo { user: "demo".into(), host: "mandara-demo".into(), os: "CachyOS".into(), cpu: long.clone(), gpu: long, memory: (1 << 30, 1 << 34), ..Default::default() };
        for rtl in [false, true] {
            let lingo = Lingo::of(&Default::default(), rtl);
            for layout in [FetchLayout::Terminal, FetchLayout::Rows] {
                let w = FetchWidget { layout, ..Default::default() };
                let c = fetch(&w, &f, &[], &lingo, 1.0, &mut Fixed);
                let most = LOGO + 2.0 * GAP + ICON + VALUE_W + 2.0 * GAP + 200.0;
                assert!(c.size.0 <= most, "{layout:?} rtl={rtl}: {} wide", c.size.0);
                assert!(c.marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text.ends_with('…'))), "{layout:?}: the long name is cut");
                for mk in &c.marks {
                    let (x0, _, x1, _) = mk.bounds();
                    assert!(x0 >= -0.01 && x1 <= c.size.0 + 0.01, "{layout:?}: a mark runs outside the card");
                }
            }
        }
    }

    fn texts(c: &Composition) -> Vec<String> {
        c.marks.iter().filter_map(|m| if let MarkKind::Text { text, .. } = &m.kind { Some(text.clone()) } else { None }).collect()
    }

    #[test]
    fn the_machine_card_never_shows_an_empty_login_or_a_zero_uptime() {
        let mut f = FetchInfo { user: "demo".into(), host: "mandara-demo".into(), os: "Arch Linux".into(), uptime_s: 59, ..Default::default() };
        assert_eq!(fetch_head(&f).as_deref(), Some("demo@mandara-demo"));
        assert!(fetch_rows(&f, &l()).iter().all(|(_, key, _)| *key != tk("Uptime")), "under a minute is not shown as 0 min");
        f.uptime_s = 3 * 3600 + 25 * 60;
        assert!(fetch_rows(&f, &l()).iter().any(|(_, key, value)| *key == tk("Uptime") && value == "3 h 25 min"));
        assert!(fetch_rows(&f, &l()).iter().all(|(_, key, _)| *key != tk("Memory")), "an unknown memory size is left out");
        f.host.clear();
        assert_eq!(fetch_head(&f).as_deref(), Some("demo"));
        f.user.clear();
        assert_eq!(fetch_head(&f), None);
        let c = fetch(&FetchWidget::default(), &f, &[], &l(), 1.0, &mut Fixed);
        let shown = texts(&c);
        assert!(shown.iter().all(|t| t != "@" && !t.contains("0 min") && !t.starts_with('─')), "{shown:?}");
    }

    #[test]
    fn the_machine_card_centres_its_logo_and_rounds_its_colours() {
        let f = FetchInfo { user: "demo".into(), host: "mandara-demo".into(), os: "Arch Linux".into(), kernel: "6.12.4".into(), cpu: "Ryzen".into(), uptime_s: 7200, ..Default::default() };
        let palette: Vec<(String, u32)> = (0..10).map(|i| (format!("c{i}"), 0x102030 * i)).collect();
        let c = fetch(&FetchWidget::default(), &f, &palette, &l(), 1.0, &mut Fixed);
        let dots: Vec<&Mark> = c.marks.iter().filter(|m| matches!(m.ink, InkRole::Rgb(_))).collect();
        assert_eq!(dots.len(), SWATCHES);
        assert!(dots.iter().all(|d| matches!(d.kind, MarkKind::Rect { w, h, radius, .. } if (w - h).abs() < 0.01 && (radius - w / 2.0).abs() < 0.01)));
        let glyph = c.marks.iter().find(|m| matches!(m.kind, MarkKind::Icon { name: "monitor", .. })).expect("a logo glyph");
        let (_, y0, _, y1) = glyph.bounds();
        assert!(((y0 + y1) / 2.0 - c.size.1 / 2.0).abs() < 1.0, "the logo sits in the middle of the card's height");
    }

    #[test]
    fn screen_time_explains_why_it_is_empty() {
        let off = screen_empty(None).expect("off");
        assert_eq!(off.setup.as_deref(), Some("plugins/screen-time"));
        let quiet = ScreenInfo { days: vec![("Mon".into(), 0, false), ("Tue".into(), 0, true)], top: Vec::new() };
        let e = screen_empty(Some(&quiet)).expect("nothing recorded");
        assert!(e.setup.is_none() && e.title == tk("Nothing recorded yet"));
        let busy = ScreenInfo { days: vec![("Mon".into(), 0, false), ("Tue".into(), 60, true)], top: vec![("Browser".into(), 60)] };
        assert!(screen_empty(Some(&busy)).is_none());
        let c = screen_time(&ScreenTimeWidget::default(), Some(&quiet), &l(), 1.0, &mut Fixed);
        assert!(!texts(&c).iter().any(|t| t.contains("0 min")), "no zero total on an empty day");
    }

    fn tile_rects(c: &Composition) -> Vec<(f32, f32, f32, f32)> {
        c.marks
            .iter()
            .filter(|mk| mk.ink == InkRole::Container && matches!(mk.kind, MarkKind::Rect { width: 0.0, .. }))
            .map(|mk| mk.bounds())
            .collect()
    }

    fn icon_names(c: &Composition) -> Vec<&'static str> {
        c.marks.iter().filter_map(|mk| match &mk.kind { MarkKind::Icon { name, .. } => Some(*name), _ => None }).collect()
    }

    fn graphs(c: &Composition) -> usize {
        c.marks.iter().filter(|mk| matches!(mk.kind, MarkKind::Graph { .. })).count()
    }

    #[test]
    fn stats_tiles_lay_out_their_readings_in_a_row() {
        let s = StatsInfo {
            cpu: Some(0.01),
            mem: Some(0.20),
            battery: Some(58),
            temp_c: Some(58.0),
            gpu: Some(0.35),
            gpu_temp_c: Some(47.0),
            shared: Some(0.30),
            shared_bytes: (1_200_000_000, 4_000_000_000),
            mem_bytes: (11_400_000_000, 32_000_000_000),
            cpu_history: vec![0.01, 0.05, 0.09],
            mem_history: vec![0.20, 0.20],
            gpu_history: vec![0.30, 0.35],
            shared_history: vec![0.28, 0.30],
            temp_history: vec![0.40, 0.475],
            battery_history: vec![0.58, 0.58],
        };
        for k in [1.0, 2.0] {
            let c = stats(&StatsWidget::default(), &s, &l(), Units::Metric, k, &mut Fixed);
            assert_eq!(tile_rects(&c).len(), 3, "k={k}: three tiles");
            let rects = tile_rects(&c);
            assert!(rects[0].2 < rects[1].0 && rects[1].2 < rects[2].0, "k={k}: increasing x: {rects:?}");
            assert!(rects.iter().all(|r| (r.1 - rects[0].1).abs() < 0.01), "k={k}: one row");
            for wanted in ["CPU load", "RAM load", "Battery", "1%", "20%", "58%", "58°C"] {
                assert!(texts(&c).iter().any(|t| t == wanted), "k={k}: {wanted} in {:?}", texts(&c));
            }
            // The memory tile's used-of-total pill is too wide for a
            // tile in a row and leaves the corner empty (it fits the
            // wide lone card below); in a row there is no foot either.
            assert!(!texts(&c).iter().any(|t| t.contains("32 GB")), "k={k}: {:?}", texts(&c));
            assert_eq!(icon_names(&c), ["cpu", "thermometer", "memory", "battery"], "k={k}");
            assert_eq!(graphs(&c), 3, "k={k}: a history line per tile");
            let badges: Vec<&Mark> = c.marks.iter().filter(|mk| matches!(mk.kind, MarkKind::Shaped { .. })).collect();
            assert_eq!(badges.len(), 3, "k={k}: a badge per tile");
            assert_eq!(badges.iter().map(|b| b.ink).collect::<Vec<_>>(), [InkRole::Pastel(0), InkRole::Pastel(120), InkRole::Pastel(130)], "k={k}: each measure's own pastel turn");
            // Each measure keeps its own badge shape: cookie-4, square, bun.
            let badge_shapes: Vec<Shape> = badges
                .iter()
                .map(|b| match &b.kind {
                    MarkKind::Shaped { shape, .. } => *shape,
                    other => panic!("badge mark is {other:?}"),
                })
                .collect();
            assert_eq!(
                badge_shapes,
                [
                    Shape::Cookie { lobes: 4, depth: BADGE_COOKIE4_DEPTH },
                    Shape::Rect { radius: BADGE_SQUARE_R * k },
                    Shape::Bun,
                ],
                "k={k}: each measure's own badge shape"
            );
            // Every mark is finite and inside the composition.
            assert!(c.size.0 > 0.0 && c.size.1 > 0.0, "k={k}: {:?}", c.size);
            for mk in &c.marks {
                let b = mk.bounds();
                assert!([b.0, b.1, b.2, b.3].iter().all(|v| v.is_finite()), "k={k}: {mk:?}");
                assert!(b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= c.size.0 + 0.01 && b.3 <= c.size.1 + 0.01, "k={k}: {mk:?}");
            }
            // The badge sits at the reading start (left, in English)
            // beside its title, its glyph inside it.
            let cpu_icon = c.marks.iter().find(|mk| matches!(&mk.kind, MarkKind::Icon { name: "cpu", .. })).expect("the cpu glyph");
            let (ic0, _, ic1, _) = cpu_icon.bounds();
            let tile = rects[0];
            assert!(ic0 < (tile.0 + tile.2) / 2.0 && ic0 >= tile.0 + 0.01 && ic1 <= tile.2, "k={k}: badge at the tile's start: {ic0}..{ic1} in {tile:?}");
        }
        // A measure on its own is its own wider card: title, corner
        // pill, hero, and the other readings in its foot.
        let one = StatsWidget { tiles: vec![StatsMeasure::Memory], ..Default::default() };
        let c = stats(&one, &s, &l(), Units::Metric, 1.0, &mut Fixed);
        assert_eq!(tile_rects(&c).len(), 1);
        assert_eq!(texts(&c), ["RAM load", "11.4 GB / 32.0 GB", "20%", "CPU 1%", "GPU 35%", "58°C", "58%"]);
        assert_eq!(icon_names(&c), ["memory", "cpu", "monitor", "thermometer", "battery"]);
        assert_eq!(graphs(&c), 1, "the lone card keeps its history line");
        let (card_w, _) = c.size;
        assert!(card_w > STATS_TILE_W, "the lone card is wider than a tile in a row: {card_w}");
        // The temperature on its own, in imperial units.
        let temp = StatsWidget { tiles: vec![StatsMeasure::Temperature], ..Default::default() };
        let c = stats(&temp, &s, &l(), Units::Imperial, 1.0, &mut Fixed);
        assert!(texts(&c).iter().any(|t| t == "Temperature") && texts(&c).iter().any(|t| t == "136°F"), "{:?}", texts(&c));
        assert_eq!(graphs(&c), 1);
        // No reading, no tile: a desktop has no battery, the first
        // sample has no CPU, and with nothing read at all the widget
        // shows its empty state instead of vanishing.
        let desk = stats(&StatsWidget::default(), &StatsInfo { battery: None, ..s.clone() }, &l(), Units::Metric, 1.0, &mut Fixed);
        assert_eq!(tile_rects(&desk).len(), 2);
        assert!(!texts(&desk).iter().any(|t| t == "Battery"));
        let first = stats(&StatsWidget::default(), &StatsInfo { cpu: None, ..s.clone() }, &l(), Units::Metric, 1.0, &mut Fixed);
        assert!(!texts(&first).iter().any(|t| t == "CPU load"), "no faked first CPU percent: {:?}", texts(&first));
        let none = stats(&StatsWidget::default(), &StatsInfo::default(), &l(), Units::Metric, 1.0, &mut Fixed);
        assert!(none.size.0 > 0.0 && none.size.1 > 0.0, "no readings at all still shows the widget: {:?}", none.size);
        assert!(texts(&none).iter().any(|t| t == "System stats"), "{:?}", texts(&none));
        assert!(none.marks.iter().any(|mk| matches!(&mk.kind, MarkKind::Icon { name: "gauge", .. })), "the empty state's glyph");
        // Right to left the row mirrors and each badge flips to the
        // reading start (the tile's right).
        let rtl = Lingo::of(&Default::default(), true);
        let c = stats(&StatsWidget::default(), &s, &rtl, Units::Metric, 1.0, &mut Fixed);
        let rects = tile_rects(&c);
        assert!(rects[0].0 > rects[2].0, "rtl: the first tile leads from the right: {rects:?}");
        let cpu_tile = rects.iter().copied().reduce(|a, b| if a.0 > b.0 { a } else { b }).expect("the cpu tile");
        let cpu_icon = c.marks.iter().find(|mk| matches!(&mk.kind, MarkKind::Icon { name: "cpu", .. })).expect("the cpu glyph");
        let (ic0, _, ic1, _) = cpu_icon.bounds();
        assert!(ic0 > (cpu_tile.0 + cpu_tile.2) / 2.0 && ic1 <= cpu_tile.2 + 0.01, "rtl: the badge at the reading start: {ic0}..{ic1} in {cpu_tile:?}");
        for mk in &c.marks {
            let b = mk.bounds();
            assert!(b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= c.size.0 + 0.01 && b.3 <= c.size.1 + 0.01, "rtl: {mk:?}");
        }
    }
}
