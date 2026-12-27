//! The To-Do & Notes desktop card, painted: a dark rounded card with two
//! tab segments as one Material 3 Expressive connected button group
//! (2 px apart; the selected segment a full pill, the other keeping small
//! inner corners, morphing between the two on a switch) and a round `+`,
//! tips rows of tasks (tick, delete) or notes
//! (open) under them. Nothing here reads the productivity model: the
//! scene carries a bounded snapshot ([`super::TasksInfo`]) and this only
//! lays it out, so previews and the gallery paint the same face.
//!
//! The card always paints its dark fill and lighter pill rows, so it
//! reads in both themes; the text ink follows the look's tone rule (the
//! hero weather and player cards' rule): automatic keeps the ink that
//! reads on the dark card, a chosen colour puts the text on the
//! foreground ink instead, fills unchanged. Painted widgets cannot take
//! text input, so `+` opens the panel for the tab showing, exactly like
//! the other widgets' panel actions.

use mandara_config::desktop_widgets::{TasksTab, TasksWidget, Tone};
use mandara_core::spring::SpringConfig;
use mandara_i18n::{fill, tk};

use super::actions::Action;
use super::layout::{Composition, Hit, HitFeedback, InkRole, Mark, MarkKind, Measure, face, fit, reads_rtl, style};
use super::lingo::Lingo;
use super::{TabMorph, TasksInfo};

/// The card's least width, reference px (it grows for long pill labels).
const CARD_W_PX: f32 = 360.0;
/// The card's corners: Material 3 Expressive's extra-large shape.
const CARD_RADIUS_PX: f32 = 28.0;
/// Air between the card's edge and everything inside it.
const PAD_PX: f32 = 20.0;
/// The tab pills' height, and the round `+` button's diameter.
const HEADER_H_PX: f32 = 38.0;
const PLUS_PX: f32 = 38.0;
/// The plus glyph inside its disc.
const PLUS_ICON_PX: f32 = 20.0;
/// Side padding inside a pill, and the least gap between the pills and `+`.
const PILL_PAD_X_PX: f32 = 18.0;
const PILL_GAP_PX: f32 = 10.0;
/// Air between the two connected tab segments: Material 3 Expressive's
/// connected button group gap, so the pair reads as one grouped object.
const TAB_GROUP_GAP_PX: f32 = 2.0;
/// An unselected segment's corners facing the selected one: Material 3
/// Expressive's small shape, against the full pill of its outer corners.
const TAB_INNER_RADIUS_PX: f32 = 8.0;
/// How long a tab switch morphs, ms (the spring below has essentially
/// settled by then and the painter snaps to the settled geometry there).
pub(crate) const TAB_MORPH_MS: i64 = 350;
/// Frame period while a morph runs, ms (about 60 fps): wakes and repaint
/// buckets use it, and it stops the moment the morph settles.
pub(crate) const TAB_FRAME_MS: i64 = 16;
/// Pill label size.
const PILL_TEXT_PX: f32 = 16.0;
/// Air between the header and the first row.
const HEADER_GAP_PX: f32 = 16.0;
/// One row's height and the gap between rows.
const ROW_H_PX: f32 = 46.0;
const ROW_GAP_PX: f32 = 8.0;
/// Side padding inside a row.
const ROW_PAD_X_PX: f32 = 14.0;
/// The checkbox circle's diameter and outline weight.
const CHECK_PX: f32 = 24.0;
const CHECK_STROKE_PX: f32 = 2.5;
/// The done check's glyph.
const CHECK_ICON_PX: f32 = 14.0;
/// Lead control wide for a click: the checkbox and delete zones.
const HIT_PX: f32 = 38.0;
/// Gap between a row's lead control and its text, and before its delete.
const BODY_GAP_PX: f32 = 12.0;
const TEXT_END_GAP_PX: f32 = 10.0;
/// The delete glyph.
const DELETE_ICON_PX: f32 = 18.0;
/// A note's topic dot, diameter.
const DOT_PX: f32 = 9.0;
/// Row titles.
const ROW_TEXT_PX: f32 = 16.0;
/// Done tasks read dimmer, and their row fill with them (the to-do
/// panel dims done rows the same way).
const DONE_TEXT_ALPHA: f32 = 0.65;
const DONE_ROW_DIM: f32 = 0.55;
/// How far the alternating row tone turns from the accent, degrees: the
/// same lightness and chroma in a neighbouring hue, so the rows cycle
/// between the plain container tone and a harmonised second tone at a
/// low alpha over the dark card, soft in light and dark themes alike
/// (the countdown year tile's turn).
const ROW_ALT_HUE_TURN: u16 = 130;
/// The row fills' cycle over the dark card: a tonal container and the
/// turned accent, each at an alpha that keeps the row a soft step above
/// the card in both themes, with the light ink on it still reading.
const ROW_TONES: [(InkRole, f32); 2] = [(InkRole::Container, 0.2), (InkRole::AccentAlt(ROW_ALT_HUE_TURN), 0.16)];

/// Whether a tab morph is still running at `now_ms` (Unix ms): from its
/// switch instant until [`TAB_MORPH_MS`] later. A clock moved backwards
/// (negative elapsed) counts as settled, so a morph can never keep waking
/// the renderer while the desktop sits idle.
pub(super) fn morph_active(morph: &TabMorph, now_ms: i64) -> bool {
    (0..TAB_MORPH_MS).contains(&(now_ms - morph.started_ms))
}

/// Morph progress toward the destination tab at `now_ms`: 0 at the switch
/// instant, 1 once [`TAB_MORPH_MS`] has passed, clamped between. The
/// easing is [`SpringConfig::GENTLE`] (mandara-core's softer spring for
/// large geometry morphs) evaluated in closed form from the start state
/// (value 0, target 1, zero velocity) via [`SpringConfig::solve`]: the
/// painter stays a pure function of its snapshot and `now`, replayable
/// identically by previews, the gallery and both render paths, where a
/// stepped `SpringValue` would need live per-widget state and would read
/// the global motion profile, time scale and a thread-local speed. At the
/// duration the value snaps to exactly 1 (the spring's tail there is well
/// under a percent), and the result clamps to `0..=1` so any overshoot is
/// truncated — corner radii and alphas stay inside their settled ranges.
pub(super) fn tab_morph_progress(morph: &TabMorph, now_ms: i64) -> f32 {
    let elapsed_ms = (now_ms - morph.started_ms).clamp(0, TAB_MORPH_MS);
    if elapsed_ms <= 0 {
        return 0.0;
    }
    if elapsed_ms >= TAB_MORPH_MS {
        return 1.0;
    }
    let seconds = elapsed_ms as f32 / 1000.0;
    let (displacement, _) = SpringConfig::GENTLE.solve(-1.0, 0.0, seconds);
    (1.0 + displacement).clamp(0.0, 1.0)
}

/// The next slot from the reading-start edge: its left edge, and the
/// edge after it (plus `gap`). Right to left the slots run from the
/// right edge backwards.
fn next_slot(edge: &mut f32, rtl: bool, width: f32, gap: f32) -> f32 {
    let x = if rtl { *edge - width } else { *edge };
    *edge += if rtl { -(width + gap) } else { width + gap };
    x
}

/// The To-Do & Notes card for `info` (the scene's snapshot for this
/// widget; nothing while it has none beyond the empty states).
pub fn tasks(w: &TasksWidget, info: Option<&TasksInfo>, l: &Lingo, k: f32, now_ms: i64, m: &mut dyn Measure) -> Composition {
    let px = |v: f32| v * k;
    let role = w.look.font;
    // Automatic keeps the ink that reads on the card's dark fill; a
    // chosen colour puts the text on the foreground ink instead.
    let ink = if w.look.tone == Tone::Auto { InkRole::OnDark } else { InkRole::Fg };
    // The unselected segment's label ink: readable on its tonal fill
    // (the container tone) in both themes, the foreground ink when a
    // colour is chosen, like every other text here.
    let plain_ink = if w.look.tone == Tone::Auto { InkRole::OnContainer } else { InkRole::Fg };
    let rtl = l.rtl;
    let (done, total) = info.map_or((0, 0), |i| (i.done, i.total));
    let todo_label = fill(
        &l.word(tk("To-Do {done}/{total}")),
        &[("done", &l.digits(done.to_string())), ("total", &l.digits(total.to_string()))],
    );
    let notes_label = l.word(tk("Notes"));
    let pill_style = style(role, px(PILL_TEXT_PX), face::SEMIBOLD);
    let (todo_tw, todo_th) = m.measure(&todo_label, &pill_style);
    let (notes_tw, notes_th) = m.measure(&notes_label, &pill_style);
    let pill_w = |tw: f32| tw + 2.0 * px(PILL_PAD_X_PX);
    let header_h = px(HEADER_H_PX).max(todo_th).max(notes_th);
    let header_needed = pill_w(todo_tw) + px(TAB_GROUP_GAP_PX) + pill_w(notes_tw) + px(PILL_GAP_PX) + px(PLUS_PX) + 2.0 * px(PAD_PX);
    let card_w = px(CARD_W_PX).max(header_needed);
    let pad = px(PAD_PX);
    let inner_w = card_w - 2.0 * pad;
    let right = pad + inner_w;

    // The rows this tab shows, capped by the widget's own setting.
    let cap = w.rows();
    let shown_tasks: Vec<&super::TaskItem> = if w.tab == TasksTab::Todo {
        info.map_or_else(Vec::new, |i| i.tasks.iter().take(cap).collect())
    } else {
        Vec::new()
    };
    let shown_notes: Vec<&super::NoteItem> = if w.tab == TasksTab::Notes {
        info.map_or_else(Vec::new, |i| i.notes.iter().take(cap).collect())
    } else {
        Vec::new()
    };
    let display_rows = shown_tasks.len().max(shown_notes.len()).max(1);
    let row_h = px(ROW_H_PX);
    let row_gap = px(ROW_GAP_PX);
    let card_h = 2.0 * pad + header_h + px(HEADER_GAP_PX) + display_rows as f32 * row_h + (display_rows.saturating_sub(1) as f32) * row_gap;

    let mut marks: Vec<Mark> = Vec::new();
    let mut hits: Vec<Hit> = Vec::new();
    let radius = px(CARD_RADIUS_PX).min(card_h / 2.0);
    marks.push(Mark::new(MarkKind::Rect { x: 0.0, y: 0.0, w: card_w, h: card_h, radius, width: 0.0 }, InkRole::Dark).flat());

    // The header: the two tab segments as one connected group at the
    // reading start (2 px apart), the round `+` at the end edge. The
    // selected segment is a full pill; the other keeps small corners on
    // the side facing it and full outer corners. On a switch the two
    // morph: inner corners interpolate small/full by each segment's
    // selection amount, the accent and tonal fills crossfade with it,
    // and each label is written in both inks crossfaded by alpha (no
    // midpoint pop, at the cost of a faint frame mid-morph). A morph that
    // names the tab already showing, or has run out, paints the settled
    // geometry. Only the tab not showing (the destination, mid-morph) is
    // a hit, on its settled pill rect throughout (clicking the tab
    // already showing does nothing).
    let full_r = header_h / 2.0;
    let inner_small = px(TAB_INNER_RADIUS_PX);
    let morph_p = info
        .and_then(|i| i.morph)
        .filter(|morph| morph_active(morph, now_ms) && morph.from_notes != (w.tab == TasksTab::Notes))
        .map(|morph| tab_morph_progress(&morph, now_ms));
    let sel_of = |tab: TasksTab| -> f32 {
        let dest = w.tab == tab;
        match morph_p {
            Some(p) => if dest { p } else { 1.0 - p },
            None => if dest { 1.0 } else { 0.0 },
        }
    };
    let mut edge = if rtl { right } else { pad };
    for (first, tab, label, tw) in [(true, TasksTab::Todo, &todo_label, todo_tw), (false, TasksTab::Notes, &notes_label, notes_tw)] {
        let pw = pill_w(tw);
        let x = next_slot(&mut edge, rtl, pw, if first { px(TAB_GROUP_GAP_PX) } else { 0.0 });
        let sel = sel_of(tab);
        let inner_r = inner_small + (full_r - inner_small) * sel;
        // The outer side of the first segment is the reading-start side,
        // of the second the reading-end side; each inner side faces the
        // other segment. Map start/end radii to physical corners by
        // direction (start is the left in LTR, the right in RTL).
        let (start_r, end_r) = if first { (full_r, inner_r) } else { (inner_r, full_r) };
        let corners = if rtl { [end_r, start_r, start_r, end_r] } else { [start_r, end_r, end_r, start_r] };
        let seg = |width: f32| MarkKind::RectCorners { x, y: pad, w: pw, h: header_h, corners, width };
        if sel > 0.0 {
            marks.push(Mark::new(seg(0.0), InkRole::Accent).dim(sel).flat());
        }
        if sel < 1.0 {
            // The unselected segment is a tonal fill (the container
            // tone over the dark card), not an outline: Material 3
            // Expressive's connected group fills its segments.
            marks.push(Mark::new(seg(0.0), InkRole::Container).dim(1.0 - sel).flat());
        }
        let th = todo_th.max(notes_th);
        let text = |ink: InkRole, opacity: f32| Mark::new(MarkKind::Text { text: label.clone(), style: pill_style.clone(), x: x + (pw - tw) / 2.0, y: pad + (header_h - th) / 2.0, w: tw, h: th }, ink).dim(opacity);
        if sel < 1.0 {
            marks.push(text(plain_ink, (1.0 - sel) * face::DIM));
        }
        if sel > 0.0 {
            marks.push(text(InkRole::OnAccent, sel).flat());
        }
        if w.tab != tab {
            hits.push(Hit { rect: (x, pad, pw, header_h), action: Action::TaskTab(tab == TasksTab::Notes), feedback: HitFeedback::None });
        }
    }
    let plus = px(PLUS_PX);
    let (plus_x, plus_icon) = (if rtl { pad } else { right - plus }, px(PLUS_ICON_PX));
    let plus_y = pad + (header_h - plus) / 2.0;
    marks.push(Mark::new(MarkKind::Disc { c: (plus_x + plus / 2.0, plus_y + plus / 2.0), r: plus / 2.0 }, InkRole::Accent).flat());
    marks.push(Mark::new(MarkKind::Icon { name: "plus", x: plus_x + (plus - plus_icon) / 2.0, y: plus_y + (plus - plus_icon) / 2.0, size: plus_icon }, InkRole::OnAccent).flat());
    let panel = if w.tab == TasksTab::Todo { crate::plugins::todo::ID } else { crate::productivity::NOTES_ID };
    hits.push(Hit { rect: (plus_x, plus_y, plus, plus), action: Action::Panel(panel.into()), feedback: HitFeedback::None });

    // The rows' text box: between the lead control at the start and the
    // delete glyph (tasks) or the row's end padding (notes) at the end.
    let lead = px(ROW_PAD_X_PX) + px(CHECK_PX);
    let text_box = |for_tasks: bool| -> (f32, f32) {
        let start_off = lead + px(BODY_GAP_PX);
        let end_off = if for_tasks { px(ROW_PAD_X_PX) + px(DELETE_ICON_PX) + px(TEXT_END_GAP_PX) } else { px(ROW_PAD_X_PX) };
        if rtl { (pad + end_off, right - start_off) } else { (pad + start_off, right - end_off) }
    };
    let text_style = style(role, px(ROW_TEXT_PX), face::MEDIUM);
    let mut y = pad + header_h + px(HEADER_GAP_PX);
    let row_w = inner_w;
    if (w.tab == TasksTab::Todo && shown_tasks.is_empty()) || (w.tab == TasksTab::Notes && shown_notes.is_empty()) {
        // One friendly dim line where the rows would sit: why it is
        // empty, in the panels' own words.
        let text = if w.tab == TasksTab::Todo {
            if total > 0 { l.word(tk("All done")) } else { l.word(tk("No tasks yet")) }
        } else {
            l.word(tk("No notes yet"))
        };
        let (x0, x1) = text_box(w.tab == TasksTab::Todo);
        let fitted = fit(&text, &text_style, (x1 - x0).max(0.0), m);
        let (tw, th) = m.measure(&fitted, &text_style);
        let tx = if rtl { x1 - tw } else { x0 };
        marks.push(Mark::new(MarkKind::Text { text: fitted, style: text_style.clone(), x: tx, y: y + (row_h - th) / 2.0, w: tw, h: th }, ink).dim(face::DIM));
    }
    for (i, t) in shown_tasks.iter().enumerate() {
        let (fill_ink, fill_alpha) = ROW_TONES[i % ROW_TONES.len()];
        let alpha = if t.done { fill_alpha * DONE_ROW_DIM } else { fill_alpha };
        marks.push(Mark::new(MarkKind::Rect { x: pad, y, w: row_w, h: row_h, radius: row_h / 2.0, width: 0.0 }, fill_ink).dim(alpha).flat());
        let cy = y + row_h / 2.0;
        let lead_cx = if rtl { right - px(ROW_PAD_X_PX) - px(CHECK_PX) / 2.0 } else { pad + px(ROW_PAD_X_PX) + px(CHECK_PX) / 2.0 };
        if t.done {
            marks.push(Mark::new(MarkKind::Disc { c: (lead_cx, cy), r: px(CHECK_PX) / 2.0 }, InkRole::Accent).flat());
            let icon = px(CHECK_ICON_PX);
            marks.push(Mark::new(MarkKind::Icon { name: "check", x: lead_cx - icon / 2.0, y: cy - icon / 2.0, size: icon }, InkRole::OnAccent).flat());
        } else {
            let stroke = px(CHECK_STROKE_PX);
            marks.push(Mark::new(MarkKind::Arc { c: (lead_cx, cy), r: (px(CHECK_PX) - stroke) / 2.0, width: stroke, start: 0.0, sweep: std::f32::consts::TAU }, ink).dim(0.9));
        }
        let hit = px(HIT_PX);
        hits.push(Hit { rect: (lead_cx - hit / 2.0, cy - hit / 2.0, hit, hit), action: Action::TaskToggle(t.id), feedback: HitFeedback::None });
        let (x0, x1) = text_box(true);
        let fitted = fit(&t.title, &text_style, (x1 - x0).max(0.0), m);
        let (tw, th) = m.measure(&fitted, &text_style);
        let rtl_text = reads_rtl(&t.title).unwrap_or(rtl);
        let tx = if rtl_text { x1 - tw } else { x0 };
        let mut mark = Mark::new(MarkKind::Text { text: fitted, style: text_style.clone(), x: tx, y: cy - th / 2.0, w: tw, h: th }, ink);
        if t.done {
            mark = mark.dim(DONE_TEXT_ALPHA);
        }
        marks.push(mark);
        // The delete glyph at the end; the row body between the controls
        // does nothing (explicit controls only).
        let del = px(DELETE_ICON_PX);
        let del_x = if rtl { pad + px(ROW_PAD_X_PX) } else { right - px(ROW_PAD_X_PX) - del };
        marks.push(Mark::new(MarkKind::Icon { name: "close", x: del_x, y: cy - del / 2.0, size: del }, ink).dim(face::DIM));
        hits.push(Hit { rect: (del_x + del / 2.0 - hit / 2.0, y, hit, row_h), action: Action::TaskDelete(t.id), feedback: HitFeedback::None });
        y += row_h + row_gap;
    }
    for (i, n) in shown_notes.iter().enumerate() {
        let (fill_ink, fill_alpha) = ROW_TONES[i % ROW_TONES.len()];
        marks.push(Mark::new(MarkKind::Rect { x: pad, y, w: row_w, h: row_h, radius: row_h / 2.0, width: 0.0 }, fill_ink).dim(fill_alpha).flat());
        let cy = y + row_h / 2.0;
        let lead_cx = if rtl { right - px(ROW_PAD_X_PX) - px(CHECK_PX) / 2.0 } else { pad + px(ROW_PAD_X_PX) + px(CHECK_PX) / 2.0 };
        // The note's topic dot, in its topic's colour as the notes panel
        // draws it (a palette tone or hue); no topic, a dim dot.
        let (dot_ink, dot_alpha) = n.color.map_or((InkRole::OnDark, face::DIM), |c| (InkRole::Rgb(c), 1.0));
        marks.push(Mark::new(MarkKind::Disc { c: (lead_cx, cy), r: px(DOT_PX) / 2.0 }, dot_ink).dim(dot_alpha).flat());
        let (x0, x1) = text_box(false);
        let fitted = fit(&n.title, &text_style, (x1 - x0).max(0.0), m);
        let (tw, th) = m.measure(&fitted, &text_style);
        let rtl_text = reads_rtl(&n.title).unwrap_or(rtl);
        let tx = if rtl_text { x1 - tw } else { x0 };
        marks.push(Mark::new(MarkKind::Text { text: fitted, style: text_style.clone(), x: tx, y: cy - th / 2.0, w: tw, h: th }, ink));
        hits.push(Hit { rect: (pad, y, row_w, row_h), action: Action::Read(crate::productivity::NOTES_ID.into(), n.id.to_string()), feedback: HitFeedback::None });
        y += row_h + row_gap;
    }
    Composition::with_hits(marks, hits)
}

#[cfg(test)]
mod tests {
    use super::super::layout::tests::Fixed;
    use super::*;
    use mandara_config::desktop_widgets::Look;

    fn info() -> TasksInfo {
        TasksInfo {
            done: 1,
            total: 3,
            tasks: vec![
                super::super::TaskItem { id: 11, title: "Buy milk".into(), done: false },
                super::super::TaskItem { id: 12, title: "Call the bank about the card".into(), done: false },
                super::super::TaskItem { id: 13, title: "Water the plants".into(), done: true },
            ],
            notes: vec![
                super::super::NoteItem { id: 21, title: "Shopping list".into(), color: Some(0x8fbf6f) },
                super::super::NoteItem { id: 22, title: "Trip ideas".into(), color: None },
            ],
            morph: None,
        }
    }

    fn info_morph(from_notes: bool, started_ms: i64) -> TasksInfo {
        TasksInfo { morph: Some(TabMorph { from_notes, started_ms }), ..info() }
    }

    fn card(tab: TasksTab, rows: u32) -> TasksWidget {
        TasksWidget { tab, rows, ..Default::default() }
    }

    fn lay(w: &TasksWidget, info: Option<&TasksInfo>, rtl: bool) -> Composition {
        layk(w, info, rtl, 1.0, 0)
    }

    fn layk(w: &TasksWidget, info: Option<&TasksInfo>, rtl: bool, k: f32, now_ms: i64) -> Composition {
        let l = Lingo { lang: None, rtl, calendar: Default::default() };
        tasks(w, info, &l, k, now_ms, &mut Fixed)
    }

    /// The header segments as `(x, w, corners [tl, tr, br, bl], width, ink, opacity)`.
    fn segments(c: &Composition) -> Vec<(f32, f32, [f32; 4], f32, InkRole, f32)> {
        c.marks
            .iter()
            .filter_map(|m| match &m.kind {
                MarkKind::RectCorners { x, w, h, corners, width, .. } if (*h - HEADER_H_PX).abs() < 0.01 => Some((*x, *w, *corners, *width, m.ink, m.opacity)),
                _ => None,
            })
            .collect()
    }

    fn text_marks<'a>(c: &'a Composition, text: &str) -> Vec<&'a Mark> {
        c.marks.iter().filter(|m| matches!(&m.kind, MarkKind::Text { text: t, .. } if t == text)).collect()
    }

    fn inside(c: &Composition) -> bool {
        c.marks.iter().all(|m| {
            let b = m.bounds();
            [b.0, b.1, b.2, b.3].iter().all(|v| v.is_finite()) && b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= c.size.0 + 0.01 && b.3 <= c.size.1 + 0.01
        }) && c.hits.iter().all(|h| h.rect.0 >= -0.01 && h.rect.1 >= -0.01 && h.rect.0 + h.rect.2 <= c.size.0 + 0.01 && h.rect.1 + h.rect.3 <= c.size.1 + 0.01)
    }

    fn text_at<'a>(c: &'a Composition, text: &str) -> &'a Mark {
        c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text: t, .. } if t == text)).unwrap_or_else(|| panic!("{text:?} is written"))
    }

    fn centre(m: &Mark) -> (f32, f32) {
        let b = m.bounds();
        ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0)
    }

    #[test]
    fn card_pills_and_count() {
        let data = info();
        let c = lay(&card(TasksTab::Todo, 6), Some(&data), false);
        assert!(inside(&c), "{:?}", c.size);
        // The first mark is the always-dark card, exactly the box.
        assert_eq!(c.marks[0].bounds(), (0.0, 0.0, c.size.0, c.size.1), "card = box");
        assert_eq!(c.marks[0].ink, InkRole::Dark);
        assert!(matches!(&c.marks[0].kind, MarkKind::Rect { radius, width: 0.0, .. } if (*radius - CARD_RADIUS_PX).abs() < 0.01), "extra-large corners");
        // The header counts the shown list, done over total.
        assert!(text_at(&c, "To-Do 1/3").bounds().0 < text_at(&c, "Notes").bounds().0, "to-do pill leads");
        // Active segment filled accent (a full pill), inactive tonal.
        let segs = segments(&c);
        assert_eq!(segs.len(), 2, "one mark per settled segment: {segs:?}");
        let (todo_x, todo_w, todo_c, todo_width, todo_ink, _) = segs[0];
        assert_eq!(todo_ink, InkRole::Accent, "the active to-do segment is filled");
        assert_eq!(todo_width, 0.0);
        assert!(todo_c.iter().all(|r| (*r - HEADER_H_PX / 2.0).abs() < 0.01), "the selected segment is a full pill: {todo_c:?}");
        assert!(text_at(&c, "To-Do 1/3").ink == InkRole::OnAccent, "bold ink on the accent pill");
        let (notes_x, _, notes_c, notes_width, notes_ink, notes_opacity) = segs[1];
        assert_eq!(notes_width, 0.0, "the unselected segment is filled, not outlined");
        assert_eq!(notes_ink, InkRole::Container, "the unselected segment is the container tone");
        assert!((notes_opacity - 1.0).abs() < 0.01);
        assert_eq!(notes_c, [TAB_INNER_RADIUS_PX, HEADER_H_PX / 2.0, HEADER_H_PX / 2.0, TAB_INNER_RADIUS_PX], "small inner (left, facing to-do), full outer corners");
        assert!((notes_x - (todo_x + todo_w) - TAB_GROUP_GAP_PX).abs() < 0.01, "the connected group sits 2 px apart");
        // The notes tab flips both.
        let c2 = lay(&card(TasksTab::Notes, 6), Some(&data), false);
        assert!(inside(&c2));
        let segs2 = segments(&c2);
        assert_eq!(segs2[0].3, 0.0, "now the to-do segment is filled");
        assert_eq!(segs2[0].4, InkRole::Container, "now the to-do segment is the container tone");
        assert_eq!(segs2[0].2, [HEADER_H_PX / 2.0, TAB_INNER_RADIUS_PX, TAB_INNER_RADIUS_PX, HEADER_H_PX / 2.0], "its inner corners face the notes segment");
        assert_eq!(text_at(&c2, "Notes").ink, InkRole::OnAccent);
    }

    #[test]
    fn rows_cap_alternate_and_checkboxes() {
        let data = info();
        let c = lay(&card(TasksTab::Todo, 2), Some(&data), false);
        assert!(inside(&c));
        // Capped at the setting: two task titles show, the third does not,
        // while the header still counts all three.
        assert!(text_at(&c, "To-Do 1/3").bounds().0 >= 0.0);
        assert!(c.marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "Buy milk")));
        assert!(!c.marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "Water the plants")), "under the cap");
        // Alternating row tones, in the named cycle.
        let rows: Vec<(InkRole, f32)> = c.marks.iter().filter_map(|m| match &m.kind { MarkKind::Rect { h, width: 0.0, .. } if (*h - ROW_H_PX).abs() < 0.01 => Some((m.ink, m.opacity)), _ => None }).collect();
        assert_eq!(rows, vec![(ROW_TONES[0].0, ROW_TONES[0].1), (ROW_TONES[1].0, ROW_TONES[1].1)], "row fills alternate");
        // Open task: an outlined circle. Done task (shown at the full
        // cap): a filled accent disc with a check, its title dimmed.
        assert!(c.marks.iter().any(|m| matches!(&m.kind, MarkKind::Arc { sweep, .. } if (*sweep - std::f32::consts::TAU).abs() < 0.01)), "open checkbox ring");
        let all = lay(&card(TasksTab::Todo, 6), Some(&data), false);
        assert!(all.marks.iter().any(|m| matches!(&m.kind, MarkKind::Icon { name: "check", .. }) && m.ink == InkRole::OnAccent), "done check");
        let done = text_at(&all, "Water the plants");
        assert!((done.opacity - DONE_TEXT_ALPHA).abs() < 0.01, "done title dimmed, no strikethrough");
        let done_row = all.marks.iter().find(|m| matches!(&m.kind, MarkKind::Rect { h, width: 0.0, .. } if (*h - ROW_H_PX).abs() < 0.01) && (m.opacity - ROW_TONES[0].1 * DONE_ROW_DIM).abs() < 0.01).expect("the done row, dimmed");
        assert!((done_row.bounds().1 - done.bounds().1).abs() < ROW_H_PX, "dimmed fill behind the done title");
    }

    #[test]
    fn hits_toggle_delete_tabs_plus_and_notes() {
        let data = info();
        let c = lay(&card(TasksTab::Todo, 6), Some(&data), false);
        // Checkbox ring centre toggles its task; the × deletes it.
        let ring = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Arc { .. })).expect("the ring");
        assert_eq!(c.hit(centre(ring)), Some(&Action::TaskToggle(11)));
        let close = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name: "close", .. })).expect("the ×");
        assert_eq!(c.hit(centre(close)), Some(&Action::TaskDelete(11)));
        // The row body between them does nothing.
        let title = text_at(&c, "Buy milk");
        assert_eq!(c.hit(centre(title)), None, "row body is inert");
        // Inactive pill switches tabs; the active pill does nothing.
        assert_eq!(c.hit(centre(text_at(&c, "Notes"))), Some(&Action::TaskTab(true)));
        assert_eq!(c.hit(centre(text_at(&c, "To-Do 1/3"))), None);
        // Plus opens the panel of the tab showing.
        let plus_icon = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name: "plus", .. })).expect("the +");
        assert_eq!(c.hit(centre(plus_icon)), Some(&Action::Panel("todo".into())));
        let cn = lay(&card(TasksTab::Notes, 6), Some(&data), false);
        let plus_icon = cn.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name: "plus", .. })).expect("the +");
        assert_eq!(cn.hit(centre(plus_icon)), Some(&Action::Panel(crate::productivity::NOTES_ID.into())));
        assert_eq!(cn.hit(centre(text_at(&cn, "To-Do 1/3"))), Some(&Action::TaskTab(false)));
        // A note's row opens that note; the topic dot carries its colour.
        assert_eq!(cn.hit(centre(text_at(&cn, "Shopping list"))), Some(&Action::Read(crate::productivity::NOTES_ID.into(), "21".into())));
        assert!(cn.marks.iter().any(|m| m.ink == InkRole::Rgb(0x8fbf6f)), "the topic dot keeps its colour");
    }

    #[test]
    fn empty_states_and_long_titles() {
        let empty = TasksInfo::default();
        let c = lay(&card(TasksTab::Todo, 6), Some(&empty), false);
        assert!(inside(&c));
        assert!(text_at(&c, "No tasks yet").opacity < 1.0, "a dim empty line");
        assert!(text_at(&c, "To-Do 0/0").bounds().0 >= 0.0);
        let cn = lay(&card(TasksTab::Notes, 6), Some(&empty), false);
        assert!(inside(&cn));
        let _ = text_at(&cn, "No notes yet");
        // All done, completed hidden by the fill: says so, not "none yet".
        let done_only = TasksInfo { done: 2, total: 2, tasks: Vec::new(), notes: Vec::new(), morph: None };
        let cd = lay(&card(TasksTab::Todo, 6), Some(&done_only), false);
        let _ = text_at(&cd, "All done");
        // A title longer than the row is fitted with an ellipsis, inside.
        let long = TasksInfo { done: 0, total: 1, tasks: vec![super::super::TaskItem { id: 1, title: "x".repeat(200), done: false }], notes: Vec::new(), morph: None };
        let cl = lay(&card(TasksTab::Todo, 6), Some(&long), false);
        assert!(inside(&cl), "{:?}", cl.size);
        assert!(cl.marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text.ends_with('…'))), "fitted");
    }

    #[test]
    fn rtl_mirrors_pills_checkbox_and_delete() {
        let data = info();
        let c = lay(&card(TasksTab::Todo, 6), Some(&data), true);
        assert!(inside(&c), "{:?}", c.size);
        assert!(text_at(&c, "To-Do 1/3").bounds().2 > text_at(&c, "Notes").bounds().2, "to-do pill at the start (right)");
        let ring = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Arc { .. })).expect("the ring");
        let close = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name: "close", .. })).expect("the ×");
        assert!(ring.bounds().0 > close.bounds().0, "checkbox right, delete left");
    }

    #[test]
    fn a_chosen_tone_puts_text_on_the_foreground_ink() {
        let data = info();
        let w = TasksWidget { look: Look { tone: Tone::Accent, ..Default::default() }, ..card(TasksTab::Todo, 6) };
        let c = lay(&w, Some(&data), false);
        assert_eq!(text_at(&c, "Buy milk").ink, InkRole::Fg);
        assert!(c.marks.iter().any(|m| m.ink == InkRole::Dark), "the fills stay");
        let auto = lay(&card(TasksTab::Todo, 6), Some(&data), false);
        assert_eq!(text_at(&auto, "Buy milk").ink, InkRole::OnDark);
    }

    #[test]
    fn morph_progress_clamps_and_settles() {
        let m = TabMorph { from_notes: false, started_ms: 1000 };
        assert_eq!(tab_morph_progress(&m, 999), 0.0, "before the switch clamps to the start");
        assert_eq!(tab_morph_progress(&m, 1000), 0.0, "zero at the switch instant");
        let mid = tab_morph_progress(&m, 1000 + TAB_MORPH_MS / 2);
        assert!(mid > 0.0 && mid < 1.0, "mid-morph is strictly between: {mid}");
        assert_eq!(tab_morph_progress(&m, 1000 + TAB_MORPH_MS), 1.0, "settled at the duration");
        assert_eq!(tab_morph_progress(&m, 1000 + 10 * TAB_MORPH_MS), 1.0, "and stays settled");
        assert!(!morph_active(&m, 999), "not yet running");
        assert!(morph_active(&m, 1000), "running from the instant");
        assert!(!morph_active(&m, 1000 + TAB_MORPH_MS), "over at the duration");
    }

    #[test]
    fn connected_group_mirrors_its_inner_corners_in_rtl() {
        let data = info();
        let full = HEADER_H_PX / 2.0;
        // RTL, to-do selected: it leads from the right as a full pill;
        // notes (at the left) keeps its small corners on its right side,
        // facing the to-do segment.
        let c = lay(&card(TasksTab::Todo, 6), Some(&data), true);
        assert!(inside(&c), "{:?}", c.size);
        let segs = segments(&c);
        assert_eq!(segs.len(), 2);
        let mut by_x = segs.clone();
        by_x.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        assert!(by_x[1].0 > by_x[0].0, "to-do leads from the right");
        assert!((by_x[1].0 - (by_x[0].0 + by_x[0].1) - TAB_GROUP_GAP_PX).abs() < 0.01, "still 2 px apart");
        assert_eq!(by_x[1].2, [full, full, full, full], "the selected to-do segment is a full pill");
        assert_eq!(by_x[0].2, [full, TAB_INNER_RADIUS_PX, TAB_INNER_RADIUS_PX, full], "notes' inner corners face right, toward to-do");
        // RTL, notes selected: the to-do segment's small corners are on
        // its left side, facing notes.
        let cn = lay(&card(TasksTab::Notes, 6), Some(&data), true);
        let mut by_x = segments(&cn);
        by_x.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        assert_eq!(by_x[1].2, [TAB_INNER_RADIUS_PX, full, full, TAB_INNER_RADIUS_PX], "to-do's inner corners face left, toward notes");
        assert_eq!(by_x[0].2, [full, full, full, full], "the selected notes segment is a full pill");
    }

    #[test]
    fn tab_morph_interpolates_corners_fills_and_ink_then_settles() {
        let started = 10_000;
        let data = info_morph(false, started);
        let w = card(TasksTab::Notes, 6);
        let full = HEADER_H_PX / 2.0;
        let p = tab_morph_progress(&TabMorph { from_notes: false, started_ms: started }, started + TAB_MORPH_MS / 2);
        assert!(p > 0.0 && p < 1.0);
        // At the switch instant the header still wears the from-tab.
        let at_start = layk(&w, Some(&data), false, 1.0, started);
        let start_segs = segments(&at_start);
        assert_eq!(start_segs.len(), 2, "the destination starts unselected: {start_segs:?}");
        assert_eq!(start_segs[0].4, InkRole::Accent, "to-do still filled at t=0");
        assert_eq!(start_segs[1].2, [TAB_INNER_RADIUS_PX, full, full, TAB_INNER_RADIUS_PX], "notes still small-inner at t=0");
        // Mid-morph: inner corners strictly between, accent and tonal
        // fills crossfading, each label in both inks.
        let mid = layk(&w, Some(&data), false, 1.0, started + TAB_MORPH_MS / 2);
        assert!(inside(&mid), "{:?}", mid.size);
        let mid2 = layk(&w, Some(&data), false, 2.0, started + TAB_MORPH_MS / 2);
        assert!(inside(&mid2), "at k=2: {:?}", mid2.size);
        assert!(mid.marks.iter().all(|m| { let b = m.bounds(); [b.0, b.1, b.2, b.3].iter().all(|v| v.is_finite()) }), "every mark finite mid-morph");
        let segs = segments(&mid);
        assert_eq!(segs.len(), 4, "accent and tonal fills per segment mid-morph: {segs:?}");
        let fill_of = |x: f32| segs.iter().find(|s| s.4 == InkRole::Accent && (s.0 - x).abs() < 0.01).expect("the accent fill");
        let tonal_of = |x: f32| segs.iter().find(|s| s.4 == InkRole::Container && (s.0 - x).abs() < 0.01).expect("the tonal fill");
        let (todo_x, _, _, _, _, _) = segs[0];
        let (notes_x, _, _, _, _, _) = segs.iter().map(|s| (s.0, s.1, s.2, s.3, s.4, s.5)).find(|s| s.0 > todo_x).expect("the notes segment");
        let todo_fill = fill_of(todo_x);
        assert!((todo_fill.5 - (1.0 - p)).abs() < 0.01, "the leaving fill fades out: {}", todo_fill.5);
        let todo_inner = todo_fill.2[1];
        assert!(todo_inner > TAB_INNER_RADIUS_PX && todo_inner < full, "to-do's inner corner is mid-way: {todo_inner}");
        assert_eq!([todo_fill.2[0], todo_fill.2[3]], [full, full], "its outer corners stay full");
        assert!((tonal_of(todo_x).5 - p).abs() < 0.01, "its tonal fill fades in");
        let notes_fill = fill_of(notes_x);
        assert!((notes_fill.5 - p).abs() < 0.01, "the arriving fill fades in: {}", notes_fill.5);
        let notes_inner = notes_fill.2[0];
        assert!(notes_inner > TAB_INNER_RADIUS_PX && notes_inner < full, "notes' inner corner is mid-way: {notes_inner}");
        assert_eq!([notes_fill.2[1], notes_fill.2[2]], [full, full], "its outer corners stay full");
        assert!((tonal_of(notes_x).5 - (1.0 - p)).abs() < 0.01, "its tonal fill fades out");
        for (label, arriving) in [("To-Do 1/3", 1.0 - p), ("Notes", p)] {
            let marks = text_marks(&mid, label);
            assert_eq!(marks.len(), 2, "{label} is written in both inks mid-morph");
            let on_accent = marks.iter().find(|m| m.ink == InkRole::OnAccent).expect("the arriving ink");
            let inactive = marks.iter().find(|m| m.ink == InkRole::OnContainer).expect("the leaving ink");
            assert!((on_accent.opacity - arriving).abs() < 0.01, "{label} on-accent alpha follows selection");
            assert!((inactive.opacity - (1.0 - arriving) * face::DIM).abs() < 0.01, "{label} inactive alpha follows the rest");
        }
        // Hits do not shrink or move mid-morph: the destination tab is
        // already the showing one, the leaving segment switches back,
        // and `+` follows the destination.
        assert_eq!(mid.hit(centre(text_at(&mid, "Notes"))), None, "the destination pill does nothing");
        assert_eq!(mid.hit(centre(text_at(&mid, "To-Do 1/3"))), Some(&Action::TaskTab(false)), "the leaving pill switches back");
        let plus_icon = mid.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name: "plus", .. })).expect("the +");
        assert_eq!(mid.hit(centre(plus_icon)), Some(&Action::Panel(crate::productivity::NOTES_ID.into())), "+ follows the destination tab");
        // At and after the duration the morph is the settled card,
        // mark for mark; a morph naming the showing tab is settled too.
        let settled = layk(&w, Some(&info()), false, 1.0, started);
        assert_eq!(layk(&w, Some(&data), false, 1.0, started + TAB_MORPH_MS), settled, "settled at the duration");
        assert_eq!(layk(&w, Some(&data), false, 1.0, started + 50 * TAB_MORPH_MS), settled, "settled long after");
        let same_tab = info_morph(true, started);
        assert_eq!(layk(&w, Some(&same_tab), false, 1.0, started + TAB_MORPH_MS / 2), settled, "from == destination settles instantly");
    }
}
