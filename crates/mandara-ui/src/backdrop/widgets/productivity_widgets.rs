//! The five Productivity cards: Clipboard, Focus Session, Color Code,
//! Paste and the vertical Pomodoro capsule. Every card paints its own
//! tonal Material 3 Expressive face from the theme's surface and accent
//! tokens (no weather palette), and sizes itself from reference pixels
//! scaled by `k`. Live data comes from the scene snapshot; previews use
//! the labelled samples in [`super::gallery::info`].

use mandara_config::desktop_widgets::{ColorFormat, PomodoroDisplay, PomodoroProgress, ProductivityLayout, ProductivityWidget};
use mandara_i18n::{fill, tk};

use super::actions::Action;
use super::layout::{Composition, Hit, HitFeedback, InkRole, Mark, MarkKind, Measure, TextStyle, face, fit, m3e_outline, reads_rtl, style};
use super::lingo::Lingo;
use super::{ClipItem, ClipboardInfo, FocusPhase, PomodoroInfo, WidgetScene};

/// Reference corners of the cards and their rows.
const CARD_R: f32 = 28.0;
const ROW_R: f32 = 16.0;
/// Extra-large paste rows.
const PASTE_ROW_R: f32 = 18.0;
/// Clipboard card geometry, reference px.
const CLIP_W: f32 = 400.0;
/// Header and padding above the first row, reference px.
const CLIP_HEADER_ALLOWANCE: f32 = 68.0;
/// Vertical pitch of a clipboard row (row height plus gap), reference px.
const CLIP_ROW_PITCH: f32 = 59.0;
const CLIP_PAD: f32 = 14.0;
const CLIP_HEADER_H: f32 = 44.0;
const CLIP_HEADER_GAP: f32 = 4.0;
const CLIP_PLUS: f32 = 40.0;
const CLIP_TITLE_PAD: f32 = 22.0;
const CLIP_ROW_H: f32 = 48.0;
const CLIP_ROW_GAP: f32 = 11.0;
const CLIP_ROW_PAD: f32 = 16.0;
const CLIP_ICON: f32 = 18.0;
const CLIP_TITLE_PX: f32 = 20.0;
const CLIP_COUNT_PX: f32 = 13.0;
const CLIP_HEADER_SIDE_GAP: f32 = 12.0;
const CLIP_COUNT_GAP: f32 = 8.0;
const CLIP_ICON_GAP: f32 = 12.0;
/// Least comfortable tap target for an icon button, reference px.
const TAP_PX: f32 = 40.0;
const CLIP_ROW_PX: f32 = 16.0;
const CLIP_PLUS_ICON: f32 = 18.0;
/// Paste card geometry, reference px.
const PASTE_W: f32 = 400.0;
const PASTE_H: f32 = 184.0;
/// Height of the Paste card with only one of its rows shown, reference px.
const PASTE_SINGLE_H: f32 = 152.0;
const PASTE_PAD: f32 = 14.0;
const PASTE_COL_W: f32 = 118.0;
const PASTE_COOKIE: f32 = 72.0;
const PASTE_COOKIE_Y: f32 = 36.0;
const PASTE_LABEL_Y: f32 = 128.0;
const PASTE_LABEL_PX: f32 = 15.0;
const PASTE_COOKIE_ICON: f32 = 32.0;
const PASTE_ROW_X: f32 = 118.0;
const PASTE_ROW_PAD_R: f32 = 15.0;
const PASTE_ROW_TOP: f32 = 15.0;
const PASTE_ROW_H: f32 = 71.0;
const PASTE_ROW_GAP: f32 = 12.0;
const PASTE_ROW_PAD: f32 = 14.0;
const PASTE_LABEL_PX_SMALL: f32 = 12.0;
const PASTE_VALUE_PX: f32 = 15.0;
const PASTE_COPY_ICON: f32 = 18.0;
const PASTE_COPY_GAP: f32 = 10.0;
const PASTE_LABEL_TOP: f32 = 12.0;
const PASTE_VALUE_TOP: f32 = 34.0;
const PASTE_VALUE_LINE: f32 = 22.0;
/// Focus Session card geometry, reference px.
const FOCUS_W: f32 = 180.0;
const FOCUS_H: f32 = 178.0;
const FOCUS_PAD: f32 = 14.0;
const FOCUS_LABEL_Y: f32 = 10.0;
const FOCUS_LABEL_PX: f32 = 12.0;
const FOCUS_TIME_Y: f32 = 24.0;
const FOCUS_TIME_PX: f32 = 35.0;
const FOCUS_WAVE_Y: f32 = 88.0;
const FOCUS_WAVE_AMP: f32 = 3.5;
const FOCUS_WAVE_WAVELENGTH: f32 = 15.5;
const FOCUS_WAVE_STROKE: f32 = 5.0;
const FOCUS_WAVE_GAP: f32 = 4.0;
const FOCUS_ROUND_Y: f32 = 132.0;
const FOCUS_ROUND_PX: f32 = 11.0;
const FOCUS_ROUND_GAP: f32 = 8.0;
const FOCUS_WAVE_MIN_ACTIVE: f32 = 1.0;
const FOCUS_WAVE_MIN_TRACK: f32 = 0.5;
const FOCUS_BUTTON: f32 = 68.0;
const FOCUS_BUTTON_INSET: f32 = 13.0;
const FOCUS_BUTTON_BOTTOM: f32 = 10.0;
const FOCUS_STOP: f32 = 18.0;
const FOCUS_STOP_R: f32 = 4.0;
const FOCUS_PLAY: f32 = 22.0;
/// Color Code card geometry, reference px.
const COLOR_W: f32 = 178.0;
const COLOR_H: f32 = 176.0;
const COLOR_PILL_W: f32 = 150.0;
const COLOR_PILL_H: f32 = 76.0;
const COLOR_PILL_Y: f32 = 14.0;
const COLOR_PILL_PAD: f32 = 10.0;
const COLOR_HEX_PX: f32 = 23.0;
/// Size of RGB, HSL and OKLCH strings so they stay inside the pill.
const COLOR_FORMAT_PX: f32 = 12.0;
const COLOR_EMPTY_PX: f32 = 14.0;
const COLOR_EMPTY_PAD: f32 = 12.0;
const COLOR_COOKIE: f32 = 64.0;
const COLOR_COOKIE_GAP: f32 = 10.0;
const COLOR_COOKIE_ICON: f32 = 24.0;
/// Pomodoro capsule geometry, reference px.
const POMO_W: f32 = 74.0;
const POMO_H: f32 = 172.0;
const POMO_TEXT_Y: f32 = 14.0;
const POMO_TEXT_PX: f32 = 17.0;
const POMO_TRACK_TOP: f32 = 50.0;
const POMO_BOTTOM: f32 = 17.0;
const POMO_THUMB_W: f32 = 34.0;
const POMO_THUMB_MIN_H: f32 = 34.0;
const POMO_TRACK_W: f32 = 9.0;
const POMO_TRACK_GAP: f32 = 3.0;
/// Opacity of secondary labels and of the unfilled progress track.
const MUTED: f32 = 0.82;
const DIM: f32 = 0.55;

fn tint() -> InkRole {
    InkRole::Tint(0)
}

fn cloud() -> InkRole {
    InkRole::Cloud
}

fn panel() -> InkRole {
    InkRole::Panel
}

fn on_panel() -> InkRole {
    InkRole::OnPanel
}

fn soft() -> InkRole {
    InkRole::Soft(0)
}

fn deep() -> InkRole {
    InkRole::Deep(0)
}

fn cookie(out: &mut Vec<Mark>, cx: f32, cy: f32, d: f32, ink: InkRole, alpha: f32) {
    out.push(Mark::new(MarkKind::Poly { pts: m3e_outline(gpui_m3::ShapeName::Cookie9, cx - d / 2.0, cy - d / 2.0, d, d) }, ink).flat().dim(alpha));
}

fn rect(out: &mut Vec<Mark>, x: f32, y: f32, w: f32, h: f32, radius: f32, ink: InkRole, alpha: f32) {
    out.push(Mark::new(MarkKind::Rect { x, y, w, h, radius, width: 0.0 }, ink).flat().dim(alpha));
}

fn icon(out: &mut Vec<Mark>, name: &'static str, size: f32, cx: f32, cy: f32, ink: InkRole, alpha: f32) {
    out.push(Mark::new(MarkKind::Icon { name, x: cx - size / 2.0, y: cy - size / 2.0, size }, ink).flat().dim(alpha));
}

/// Text placed in a `width`-wide region from `x`, aligned from the reading
/// start (`align = 0`), centre (`0.5`) or end (`1`), fitted with an ellipsis.
fn label(
    out: &mut Vec<Mark>,
    m: &mut dyn Measure,
    value: &str,
    st: TextStyle,
    x: f32,
    y: f32,
    width: f32,
    ink: InkRole,
    align: f32,
    rtl: bool,
    alpha: f32,
) -> (f32, f32) {
    let value = fit(value, &st, width.max(0.0), m);
    let (w, h) = m.measure(&value, &st);
    let a = if rtl { 1.0 - align } else { align };
    let tx = x + (width - w).max(0.0) * a;
    out.push(Mark::new(MarkKind::Text { text: value, style: st, x: tx, y, w, h }, ink).flat().dim(alpha));
    (w, h)
}

/// One widget face for `w` at `now_ms`.
pub fn productivity_widget(w: &ProductivityWidget, scene: &WidgetScene, k: f32, now_ms: i64, m: &mut dyn Measure) -> Composition {
    let l = Lingo::of(&w.locale, scene.rtl);
    match w.layout {
        ProductivityLayout::Clipboard => clipboard(w, &l, scene.data.clipboard.as_ref(), k, m),
        ProductivityLayout::FocusSession => focus(w, &l, scene.data.pomodoro.as_ref(), scene.reduce_motion, k, now_ms, m),
        ProductivityLayout::ColorCode => color_code(w, &l, scene.data.color, k, m),
        ProductivityLayout::Paste => paste(w, &l, scene.data.clipboard.as_ref(), k, m),
        ProductivityLayout::Pomodoro => pomodoro(w, &l, scene.data.pomodoro.as_ref(), k, m),
    }
}

fn clip_id() -> &'static str {
    crate::plugins::clipboard::ID
}

fn clipboard(w: &ProductivityWidget, l: &Lingo, data: Option<&ClipboardInfo>, k: f32, m: &mut dyn Measure) -> Composition {
    let px = |v: f32| v * k;
    let rtl = l.rtl;
    let role = w.look.font;
    let rows = w.rows.clamp(mandara_config::desktop_widgets::ranges::PRODUCTIVITY_ROWS.0, mandara_config::desktop_widgets::ranges::PRODUCTIVITY_ROWS.1) as usize;
    let (w_px, h) = (px(CLIP_W), px(CLIP_HEADER_ALLOWANCE + rows as f32 * CLIP_ROW_PITCH));
    let mut out = Vec::new();
    let mut hits = Vec::new();
    rect(&mut out, 0.0, 0.0, w_px, h, px(CARD_R), tint(), 1.0);

    let pad = px(CLIP_PAD);
    let plus = px(CLIP_PLUS);
    let plus_x = if rtl { pad } else { w_px - pad - plus };
    let plus_y = pad + (px(CLIP_HEADER_H) - plus) / 2.0;
    cookie(&mut out, plus_x + plus / 2.0, plus_y + plus / 2.0, plus, panel(), 1.0);
    icon(&mut out, "plus", px(CLIP_PLUS_ICON), plus_x + plus / 2.0, plus_y + plus / 2.0, on_panel(), 1.0);
    hits.push(Hit { rect: (plus_x, plus_y, plus, plus), action: Action::Panel(clip_id().into()), feedback: HitFeedback::Cookie { ink: on_panel() } });

    let total = data.map_or(0, |c| c.total);
    let count = fill(&l.word(tk("{count} saved")), &[("count", &l.digits(total.to_string()))]);
    let count_style = style(role, px(CLIP_COUNT_PX), face::MEDIUM);
    let (count_w, count_h) = if w.show_count { m.measure(&count, &count_style) } else { (0.0, 0.0) };
    let title_style = style(role, px(CLIP_TITLE_PX), face::SEMIBOLD);
    let header_w = w_px - px(CLIP_TITLE_PAD) - pad - plus - px(CLIP_HEADER_SIDE_GAP);
    let count_room = if w.show_count { count_w + px(CLIP_COUNT_GAP) } else { 0.0 };
    let title = fit(&l.word(tk("Clipboard")), &title_style, header_w - count_room, m);
    let (_, title_h) = m.measure(&title, &title_style);
    let tx = if rtl { plus + pad + px(CLIP_HEADER_SIDE_GAP) } else { px(CLIP_TITLE_PAD) };
    let header_center = pad + px(CLIP_HEADER_H) / 2.0;
    label(&mut out, m, &title, title_style, tx, header_center - title_h / 2.0, header_w, deep(), 0.0, rtl, 1.0);
    if w.show_count {
        label(&mut out, m, &count, count_style, tx, header_center - count_h / 2.0, header_w, panel(), 1.0, rtl, MUTED);
    }

    let row_x = pad;
    let row_w = w_px - 2.0 * pad;
    let first_y = pad + px(CLIP_HEADER_H) + px(CLIP_HEADER_GAP);
    let icon_side = px(CLIP_ICON);
    let text_style = style(role, px(CLIP_ROW_PX), face::SEMIBOLD);
    for i in 0..rows {
        let y = first_y + i as f32 * (px(CLIP_ROW_H) + px(CLIP_ROW_GAP));
        rect(&mut out, row_x, y, row_w, px(CLIP_ROW_H), px(ROW_R), cloud(), 1.0);
        let item = data.and_then(|c| c.entries.get(i));
        let icon_x = if rtl { row_x + px(CLIP_ROW_PAD) } else { row_x + row_w - px(CLIP_ROW_PAD) - icon_side };
        let (text_l, text_r) = if w.show_copy {
            if rtl {
                (icon_x + icon_side + px(CLIP_ICON_GAP), row_x + row_w - px(CLIP_ROW_PAD))
            } else {
                (row_x + px(CLIP_ROW_PAD), icon_x - px(CLIP_ICON_GAP))
            }
        } else {
            (row_x + px(CLIP_ROW_PAD), row_x + row_w - px(CLIP_ROW_PAD))
        };
        let text_x = text_l;
        let text_w = (text_r - text_l).max(0.0);
        match item {
            Some(item) => {
                let value = fit(&item.text, &text_style, text_w, m);
                let (tw, th) = m.measure(&value, &text_style);
                let text_rtl = reads_rtl(&item.text).unwrap_or(rtl);
                let left = if text_rtl { text_r - tw } else { text_l };
                out.push(Mark::new(MarkKind::Text { text: value, style: text_style.clone(), x: left, y: y + (px(CLIP_ROW_H) - th) / 2.0, w: tw, h: th }, deep()).flat());
                let cy = y + px(CLIP_ROW_H) / 2.0;
                if w.show_copy {
                    icon(&mut out, "copy", icon_side, icon_x + icon_side / 2.0, cy, deep(), 0.72);
                    let hit_px = px(TAP_PX);
                    hits.push(Hit { rect: (icon_x + icon_side / 2.0 - hit_px / 2.0, cy - hit_px / 2.0, hit_px, hit_px), action: Action::ClipCopy(item.id), feedback: HitFeedback::Circle { ink: panel() } });
                }
            }
            None => {
                let value = l.word(tk("Nothing copied yet"));
                let (_, eh) = m.measure(&value, &text_style);
                label(&mut out, m, &value, text_style.clone(), text_x, y + (px(CLIP_ROW_H) - eh) / 2.0, text_w, deep(), 0.0, rtl, DIM);
            }
        }
    }
    Composition::with_hits(out, hits)
}

fn paste(w: &ProductivityWidget, l: &Lingo, data: Option<&ClipboardInfo>, k: f32, m: &mut dyn Measure) -> Composition {
    let px = |v: f32| v * k;
    let rtl = l.rtl;
    let role = w.look.font;
    let rows: Vec<(&'static str, Option<&ClipItem>)> = [
        (tk("Text"), if w.show_text { data.and_then(|c| c.text.as_ref()) } else { None }),
        (tk("Link"), if w.show_link { data.and_then(|c| c.link.as_ref()) } else { None }),
    ].into_iter().filter(|(k, _)| match *k { "Text" => w.show_text, "Link" => w.show_link, _ => true }).collect();
    let n = rows.len();
    let card_h = if n == 2 { px(PASTE_H) } else { px(PASTE_SINGLE_H) };
    let card_w = px(PASTE_W);
    let mut out = Vec::new();
    let mut hits = Vec::new();
    rect(&mut out, 0.0, 0.0, card_w, card_h, px(CARD_R), tint(), 1.0);

    let cookie_side = px(PASTE_COOKIE);
    let col_cx = if rtl { card_w - px(PASTE_COL_W) / 2.0 } else { px(PASTE_COL_W) / 2.0 };
    let cookie_cy = px(PASTE_COOKIE_Y) + cookie_side / 2.0;
    cookie(&mut out, col_cx, cookie_cy, cookie_side, panel(), 1.0);
    icon(&mut out, "clipboard", px(PASTE_COOKIE_ICON), col_cx, cookie_cy, on_panel(), 1.0);
    let label_style = style(role, px(PASTE_LABEL_PX), face::SEMIBOLD);
    let label_text = l.word(tk("Paste"));
    let (_, lh) = m.measure(&label_text, &label_style);
    let col_x = if rtl { card_w - px(PASTE_COL_W) } else { 0.0 };
    label(&mut out, m, &label_text, label_style, col_x, px(PASTE_LABEL_Y) - lh / 2.0, px(PASTE_COL_W), deep(), 0.5, rtl, 1.0);
    hits.push(Hit { rect: (col_cx - cookie_side / 2.0, cookie_cy - cookie_side / 2.0, cookie_side, cookie_side), action: Action::Panel(clip_id().into()), feedback: HitFeedback::Cookie { ink: on_panel() } });

    let row_w = px(PASTE_W - PASTE_ROW_X - PASTE_ROW_PAD_R);
    let row_x = if rtl { px(PASTE_PAD) } else { px(PASTE_ROW_X) };
    let label_small = style(role, px(PASTE_LABEL_PX_SMALL), face::MEDIUM);
    let value_style = style(role, px(PASTE_VALUE_PX), face::SEMIBOLD);
    let copy_w = px(PASTE_COPY_ICON);
    let pad = px(PASTE_ROW_PAD);
    let row_y = |i: usize| if n == 2 { px(PASTE_ROW_TOP) + i as f32 * (px(PASTE_ROW_H) + px(PASTE_ROW_GAP)) } else { (card_h - px(PASTE_ROW_H)) / 2.0 };
    for (i, (key, item)) in rows.into_iter().enumerate() {
        let y = row_y(i);
        let row_h = px(PASTE_ROW_H);
        rect(&mut out, row_x, y, row_w, row_h, px(PASTE_ROW_R), cloud(), 1.0);
        let icon_x = if rtl { row_x + pad } else { row_x + row_w - pad - copy_w };
        let (content_x, content_w) = if w.show_copy {
            if rtl { (icon_x + copy_w + px(PASTE_COPY_GAP), row_w - 2.0 * pad - copy_w - px(PASTE_COPY_GAP)) } else { (row_x + pad, row_w - 2.0 * pad - copy_w - px(PASTE_COPY_GAP)) }
        } else {
            (if rtl { row_x + row_w - pad - (row_w - 2.0 * pad) } else { row_x + pad }, row_w - 2.0 * pad)
        };
        let lab = l.word(key);
        label(&mut out, m, &lab, label_small.clone(), content_x, y + px(PASTE_LABEL_TOP), content_w, panel(), 0.0, rtl, 1.0);
        match item {
            Some(item) => {
                let val = fit(&item.text, &value_style, content_w.max(0.0), m);
                let (vw, vh) = m.measure(&val, &value_style);
                let ty = y + px(PASTE_VALUE_TOP) + (px(PASTE_VALUE_LINE) - vh).max(0.0) / 2.0;
                let tx = if rtl { content_x + content_w - vw } else { content_x };
                out.push(Mark::new(MarkKind::Text { text: val, style: value_style.clone(), x: tx, y: ty, w: vw, h: vh }, deep()).flat());
                if w.show_copy {
                    let cy = y + row_h / 2.0;
                    icon(&mut out, "copy", copy_w, icon_x + copy_w / 2.0, cy, panel(), 1.0);
                    let hit_px = px(TAP_PX);
                    hits.push(Hit { rect: (icon_x + copy_w / 2.0 - hit_px / 2.0, cy - hit_px / 2.0, hit_px, hit_px), action: Action::ClipCopy(item.id), feedback: HitFeedback::Circle { ink: panel() } });
                }
            }
            None => {
                let empty = l.word(tk("Nothing copied yet"));
                label(&mut out, m, &empty, value_style.clone(), content_x, y + px(PASTE_VALUE_TOP), content_w, deep(), 0.0, rtl, DIM);
            }
        }
    }
    Composition::with_hits(out, hits)
}

fn focus(w: &ProductivityWidget, l: &Lingo, data: Option<&PomodoroInfo>, reduce_motion: bool, k: f32, now_ms: i64, m: &mut dyn Measure) -> Composition {
    let px = |v: f32| v * k;
    let rtl = l.rtl;
    let role = w.look.font;
    let (w_px, h) = (px(FOCUS_W), px(FOCUS_H));
    let mut out = Vec::new();
    let mut hits = Vec::new();
    rect(&mut out, 0.0, 0.0, w_px, h, px(CARD_R), InkRole::Container, 1.0);
    let pad = px(FOCUS_PAD);
    let region_w = w_px - 2.0 * pad;
    if w.show_phase {
        let phase_key = match data.map_or(FocusPhase::Focus, |p| p.phase) {
            FocusPhase::Focus => tk("Focus"),
            FocusPhase::ShortBreak => tk("Short break"),
            FocusPhase::LongBreak => tk("Long break"),
        };
        let phase = l.word(phase_key);
        let label_style = style(role, px(FOCUS_LABEL_PX), face::MEDIUM);
        label(&mut out, m, &phase, label_style, pad, px(FOCUS_LABEL_Y), region_w, panel(), 0.0, rtl, 1.0);
    }

    let clock = data.map_or_else(|| "--:--".to_string(), |p| l.digits(p.clock.clone()));
    let time_style = style(role, px(FOCUS_TIME_PX), face::BOLD);
    let time = fit(&clock, &time_style, region_w, m);
    label(&mut out, m, &time, time_style, pad, px(FOCUS_TIME_Y), region_w, deep(), 0.0, rtl, 1.0);

    let remaining = data.map_or(1.0, |p| p.remaining).clamp(0.0, 1.0);
    let running = data.is_some_and(|p| p.running);
    if w.show_progress {
        let line_w = region_w;
        let gap = px(FOCUS_WAVE_GAP);
        let active_w = if remaining >= 1.0 { line_w } else { (line_w - gap) * remaining };
        let track_w = if remaining <= 0.0 { line_w } else { (line_w - gap - active_w).max(0.0) };
        let wave_phase = if !reduce_motion && w.animate { super::wave_phase_at(now_ms, false) } else { 0.0 };
        if active_w > px(FOCUS_WAVE_MIN_ACTIVE) {
            let waves = (active_w / px(FOCUS_WAVE_WAVELENGTH)).max(0.25);
            out.push(
                Mark::new(
                    MarkKind::Wave { x: pad, y: px(FOCUS_WAVE_Y), w: active_w, amp: px(FOCUS_WAVE_AMP), waves, width: px(FOCUS_WAVE_STROKE), phase: wave_phase },
                    panel(),
                )
                .flat()
                .live(),
            );
        }
        if track_w > px(FOCUS_WAVE_MIN_TRACK) {
            let track_x = if remaining >= 1.0 { pad + line_w } else if remaining <= 0.0 { pad } else { pad + active_w + gap };
            out.push(Mark::new(MarkKind::Line { a: (track_x, px(FOCUS_WAVE_Y)), b: (track_x + track_w, px(FOCUS_WAVE_Y)), width: px(FOCUS_WAVE_STROKE) }, panel()).flat().dim(0.5));
        }
    }

    let button = px(FOCUS_BUTTON);
    let button_x = w_px - px(FOCUS_BUTTON_INSET) - button;
    let button_y = h - px(FOCUS_BUTTON_BOTTOM) - button;
    if w.show_rounds {
        let default_round = PomodoroInfo { round: 1, rounds: 4, ..PomodoroInfo::default() };
        let round = data.unwrap_or(&default_round);
        let round_text = fill(
            &l.word(tk("Round {round} of {total}")),
            &[("round", &l.digits(round.round.to_string())), ("total", &l.digits(round.rounds.to_string()))],
        );
        let round_style = style(role, px(FOCUS_ROUND_PX), face::MEDIUM);
        let round_w = (button_x - pad - px(FOCUS_ROUND_GAP)).max(0.0);
        label(&mut out, m, &round_text, round_style, pad, px(FOCUS_ROUND_Y), round_w, panel(), 0.0, rtl, MUTED);
    }

    let cx = button_x + button / 2.0;
    let cy = button_y + button / 2.0;
    cookie(&mut out, cx, cy, button, panel(), 1.0);
    if running {
        let side = px(FOCUS_STOP);
        out.push(Mark::new(MarkKind::Rect { x: cx - side / 2.0, y: cy - side / 2.0, w: side, h: side, radius: px(FOCUS_STOP_R), width: 0.0 }, on_panel()).flat());
    } else {
        icon(&mut out, "play", px(FOCUS_PLAY), cx, cy, on_panel(), 1.0);
    }
    hits.push(Hit { rect: (button_x, button_y, button, button), action: Action::PomodoroToggle, feedback: HitFeedback::Cookie { ink: on_panel() } });

    Composition::with_hits(out, hits)
}

/// The card's colour string in the chosen format, and how it copies.
fn color_text(rgb: u32, format: ColorFormat) -> String {
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    match format {
        ColorFormat::Hex => format!("#{rgb:06X}"),
        ColorFormat::Rgb => format!("rgb({r},{g},{b})"),
        ColorFormat::Hsl => {
            let (rf, gf, bf) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
            let max = rf.max(gf).max(bf);
            let min = rf.min(gf).min(bf);
            let l = (max + min) / 2.0;
            let d = max - min;
            let s = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
            let mut h = if d == 0.0 {
                0.0
            } else if max == rf {
                60.0 * ((gf - bf) / d).rem_euclid(6.0)
            } else if max == gf {
                60.0 * ((bf - rf) / d + 2.0)
            } else {
                60.0 * ((rf - gf) / d + 4.0)
            };
            h = h.rem_euclid(360.0);
            format!("hsl({h:.0},{:.0}%,{:.0}%)", s * 100.0, l * 100.0)
        }
        ColorFormat::Oklch => {
            let c = mandara_theme::Color::from_rgba8(r as u8, g as u8, b as u8, 255);
            format!("oklch({:.0}% {:.2} {:.0})", c.lightness() * 100.0, c.chroma(), c.hue())
        }
    }
}

fn color_code(w: &ProductivityWidget, l: &Lingo, color: Option<u32>, k: f32, m: &mut dyn Measure) -> Composition {
    let px = |v: f32| v * k;
    let role = w.look.font;
    let (w_px, h) = (px(COLOR_W), px(COLOR_H));
    let mut out = Vec::new();
    let mut hits = Vec::new();
    rect(&mut out, 0.0, 0.0, w_px, h, px(CARD_R), tint(), 1.0);

    let pill_w = px(COLOR_PILL_W);
    let pill_h = px(COLOR_PILL_H);
    let pill_x = (w_px - pill_w) / 2.0;
    let pill_y = px(COLOR_PILL_Y);
    match color {
        Some(rgb) => {
            rect(&mut out, pill_x, pill_y, pill_w, pill_h, pill_h / 2.0, InkRole::Rgb(rgb), 1.0);
            let text = color_text(rgb, w.color_format);
            let size = if w.color_format == ColorFormat::Hex { COLOR_HEX_PX } else { COLOR_FORMAT_PX };
            let st = style(role, px(size), face::BOLD);
            let (_, th) = m.measure(&text, &st);
            label(&mut out, m, &text, st, pill_x + px(COLOR_PILL_PAD), pill_y + (pill_h - th) / 2.0, pill_w - 2.0 * px(COLOR_PILL_PAD), InkRole::OnRgb(rgb), 0.5, l.rtl, 1.0);
        }
        None => {
            rect(&mut out, pill_x, pill_y, pill_w, pill_h, pill_h / 2.0, cloud(), 1.0);
            let text = l.word(tk("No color picked"));
            let st = style(role, px(COLOR_EMPTY_PX), face::SEMIBOLD);
            let (_, th) = m.measure(&text, &st);
            label(&mut out, m, &text, st, pill_x + px(COLOR_EMPTY_PAD), pill_y + (pill_h - th) / 2.0, pill_w - 2.0 * px(COLOR_EMPTY_PAD), deep(), 0.5, l.rtl, MUTED);
        }
    }

    let side = px(COLOR_COOKIE);
    let gap = px(COLOR_COOKIE_GAP);
    let slots = usize::from(w.show_copy) + usize::from(w.show_picker);
    let total = slots as f32 * side + slots.saturating_sub(1) as f32 * gap;
    let cy = px(COLOR_H - 14.0) - side / 2.0;
    let mut x = (w_px - total) / 2.0;
    if w.show_copy {
        let cx = x + side / 2.0;
        let copy_text = color.map(|rgb| color_text(rgb, w.color_format));
        if let Some(text) = copy_text {
            cookie(&mut out, cx, cy, side, panel(), 1.0);
            icon(&mut out, "copy", px(COLOR_COOKIE_ICON), cx, cy, on_panel(), 1.0);
            hits.push(Hit { rect: (x, cy - side / 2.0, side, side), action: Action::Copy(text), feedback: HitFeedback::Cookie { ink: on_panel() } });
        } else {
            cookie(&mut out, cx, cy, side, panel(), 0.45);
            icon(&mut out, "copy", px(COLOR_COOKIE_ICON), cx, cy, on_panel(), 0.55);
        }
        x += side + gap;
    }
    if w.show_picker {
        let cx = x + side / 2.0;
        cookie(&mut out, cx, cy, side, soft(), 1.0);
        icon(&mut out, "eyedropper", px(COLOR_COOKIE_ICON), cx, cy, deep(), 1.0);
        hits.push(Hit { rect: (x, cy - side / 2.0, side, side), action: Action::ColorPick, feedback: HitFeedback::Cookie { ink: deep() } });
    }
    Composition::with_hits(out, hits)
}

fn pomodoro(w: &ProductivityWidget, l: &Lingo, data: Option<&PomodoroInfo>, k: f32, m: &mut dyn Measure) -> Composition {
    let px = |v: f32| v * k;
    let role = w.look.font;
    let (w_px, h) = (px(POMO_W), px(POMO_H));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w_px, h, w_px / 2.0, tint(), 1.0);
    let minutes = data.map_or(0, |p| p.minutes);
    let text = match w.display {
        PomodoroDisplay::Minutes => l.word(tk("{n}m")).replace("{n}", &l.digits(minutes.to_string())),
        PomodoroDisplay::Clock => data.map_or_else(|| "--:--".to_string(), |p| l.digits(p.clock.clone())),
    };
    let st = style(role, px(POMO_TEXT_PX), face::BOLD);
    let (_, th) = m.measure(&text, &st);
    label(&mut out, m, &text, st, 0.0, px(POMO_TEXT_Y) - th / 2.0 + px(POMO_TEXT_PX) / 2.0, w_px, deep(), 0.5, l.rtl, 1.0);

    let remaining = data.map_or(0.0, |p| p.remaining).clamp(0.0, 1.0);
    let fraction = match w.progress {
        PomodoroProgress::Remaining => remaining,
        PomodoroProgress::Elapsed => 1.0 - remaining,
    };
    let (top, bottom) = (px(POMO_TRACK_TOP), h - px(POMO_BOTTOM));
    let range = (bottom - top).max(0.0);
    let thumb_w = px(POMO_THUMB_W);
    let min_h = px(POMO_THUMB_MIN_H);
    let filled_h = if fraction > 0.0 { (range * fraction).max(min_h).min(range) } else { 0.0 };
    let filled = filled_h > 0.0;
    if filled {
        let x = (w_px - thumb_w) / 2.0;
        let y = bottom - filled_h;
        let r = (thumb_w / 2.0).min(filled_h / 2.0);
        rect(&mut out, x, y, thumb_w, filled_h, r, panel(), 1.0);
    }
    let track_bottom = if !filled { bottom } else { bottom - filled_h - px(POMO_TRACK_GAP) };
    let track_h = track_bottom - top;
    if track_h > px(POMO_TRACK_W) * 0.5 {
        let tw = px(POMO_TRACK_W);
        let x = (w_px - tw) / 2.0;
        let r = (tw / 2.0).min(track_h / 2.0);
        rect(&mut out, x, top, tw, track_h, r, panel(), 0.5);
    }
    Composition::with_hits(out, vec![Hit { rect: (0.0, 0.0, w_px, h), action: Action::PomodoroToggle, feedback: HitFeedback::Round { radius: w_px / 2.0, ink: deep() } }])
}

#[cfg(test)]
mod tests {
    use super::super::layout::tests::Fixed;
    use super::super::{ClipItem, ClipboardInfo, FocusPhase, PomodoroInfo, WidgetScene};
    use super::*;

    fn card(layout: ProductivityLayout) -> ProductivityWidget {
        ProductivityWidget { layout, ..ProductivityWidget::default() }
    }

    fn sample_scene(layout: ProductivityLayout) -> WidgetScene {
        let mut scene = WidgetScene::default();
        match layout {
            ProductivityLayout::Clipboard | ProductivityLayout::Paste => {
                let text = ClipItem { id: 1, text: "Meeting notes, Friday 3 PM".into(), link: false };
                let link = ClipItem { id: 2, text: "example.com/phone".into(), link: true };
                scene.data.clipboard = Some(ClipboardInfo { total: 2, entries: vec![text.clone(), link.clone()], text: Some(text), link: Some(link) });
            }
            ProductivityLayout::FocusSession | ProductivityLayout::Pomodoro => {
                scene.data.pomodoro = Some(PomodoroInfo { clock: "14:32".into(), minutes: 16, phase: FocusPhase::Focus, round: 3, rounds: 4, remaining: 0.65, running: true });
            }
            ProductivityLayout::ColorCode => scene.data.color = Some(0xD81921),
        }
        scene
    }

    fn actions(c: &Composition) -> Vec<Action> {
        c.hits.iter().map(|h| h.action.clone()).collect()
    }

    #[test]
    fn every_productivity_face_renders_its_sample_and_controls() {
        for layout in ProductivityLayout::ALL {
            let scene = sample_scene(layout);
            let c = productivity_widget(&card(layout), &scene, 1.0, 1_000_000, &mut Fixed);
            assert!(c.size.0 > 60.0 && c.size.1 > 60.0, "{layout:?}: {:?}", c.size);
            assert!(c.marks.iter().any(|m| matches!(m.kind, MarkKind::Text { .. })), "{layout:?} writes text");
            assert!(!c.hits.is_empty(), "{layout:?} is interactive");
            if layout == ProductivityLayout::Pomodoro {
                assert!(matches!(c.marks.first().map(|m| &m.kind), Some(MarkKind::Rect { w, radius, .. }) if (*radius - w / 2.0).abs() < 1e-4), "the capsule is a full pill");
            } else {
                assert!(
                    c.marks.iter().any(|m| matches!(&m.kind, MarkKind::Poly { pts } if pts.len() == gpui_m3::ShapeName::Cookie9.unit_points().len())),
                    "{layout:?} uses the M3E Cookie9 shape"
                );
            }
        }
        let clipboard = productivity_widget(&card(ProductivityLayout::Clipboard), &sample_scene(ProductivityLayout::Clipboard), 1.0, 0, &mut Fixed);
        let a = actions(&clipboard);
        assert!(a.contains(&Action::Panel(crate::plugins::clipboard::ID.into())));
        assert!(a.contains(&Action::ClipCopy(1)) && a.contains(&Action::ClipCopy(2)));
        let paste = productivity_widget(&card(ProductivityLayout::Paste), &sample_scene(ProductivityLayout::Paste), 1.0, 0, &mut Fixed);
        let a = actions(&paste);
        assert!(a.contains(&Action::Panel(crate::plugins::clipboard::ID.into())));
        assert!(a.contains(&Action::ClipCopy(1)) && a.contains(&Action::ClipCopy(2)));
        let focus = productivity_widget(&card(ProductivityLayout::FocusSession), &sample_scene(ProductivityLayout::FocusSession), 1.0, 0, &mut Fixed);
        assert!(actions(&focus).contains(&Action::PomodoroToggle));
        let color = productivity_widget(&card(ProductivityLayout::ColorCode), &sample_scene(ProductivityLayout::ColorCode), 1.0, 0, &mut Fixed);
        let a = actions(&color);
        assert!(a.contains(&Action::Copy("#D81921".into())) && a.contains(&Action::ColorPick));
        let pomodoro = productivity_widget(&card(ProductivityLayout::Pomodoro), &sample_scene(ProductivityLayout::Pomodoro), 1.0, 0, &mut Fixed);
        assert!(actions(&pomodoro).contains(&Action::PomodoroToggle));
    }

    #[test]
    fn missing_live_data_shows_its_empty_state_without_fake_values() {
        let scene = WidgetScene::default();
        let clipboard = productivity_widget(&card(ProductivityLayout::Clipboard), &scene, 1.0, 0, &mut Fixed);
        assert!(!clipboard.marks.iter().any(|m| matches!(m.kind, MarkKind::Icon { name: "copy", .. })));
        let color = productivity_widget(&card(ProductivityLayout::ColorCode), &scene, 1.0, 0, &mut Fixed);
        assert!(actions(&color) == [Action::ColorPick], "copy is disabled until there is a color");
    }

    #[test]
    fn productivity_settings_change_what_each_card_paints() {
        let display = |c: &Composition| -> Vec<String> {
            c.marks.iter().filter_map(|m| match &m.kind { MarkKind::Text { text, .. } => Some(text.clone()), _ => None }).collect()
        };
        // Clipboard: rows, header count and copy buttons.
        let mut widget = card(ProductivityLayout::Clipboard);
        let scene = sample_scene(ProductivityLayout::Clipboard);
        let full = productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed);
        widget.rows = 1;
        let one = productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed);
        assert!(one.size.1 < full.size.1 && display(&one).len() + 1 == display(&full).len(), "rows change the card height and item count");
        widget.show_count = false;
        let uncounted = productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed);
        assert_eq!(display(&uncounted).len() + 1, display(&one).len(), "the saved count is gone");
        widget.show_copy = false;
        let no_copy = productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed);
        assert!(!actions(&no_copy).iter().any(|a| matches!(a, Action::ClipCopy(_))), "copy buttons are gone");

        // Paste: the Text and Link rows and the copy buttons.
        let mut widget = card(ProductivityLayout::Paste);
        let scene = sample_scene(ProductivityLayout::Paste);
        widget.show_text = false;
        let link_only = productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed);
        assert_eq!(display(&link_only).len(), 3, "Paste, Link, value: no Text row: {:?}", display(&link_only));
        assert!(actions(&link_only).contains(&Action::ClipCopy(2)) && !actions(&link_only).contains(&Action::ClipCopy(1)));
        widget.show_copy = false;
        let no_copy = productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed);
        assert!(!actions(&no_copy).iter().any(|a| matches!(a, Action::ClipCopy(_))));

        // Focus Session: phase, round count, progress line and motion.
        let mut widget = card(ProductivityLayout::FocusSession);
        let mut scene = sample_scene(ProductivityLayout::FocusSession);
        let full = productivity_widget(&widget, &scene, 1.0, 1_000_000, &mut Fixed);
        widget.show_phase = false;
        let no_phase = productivity_widget(&widget, &scene, 1.0, 1_000_000, &mut Fixed);
        assert_eq!(display(&no_phase).len() + 1, display(&full).len(), "the phase label is gone");
        widget.show_rounds = false;
        let no_rounds = productivity_widget(&widget, &scene, 1.0, 1_000_000, &mut Fixed);
        assert_eq!(display(&no_rounds).len() + 1, display(&no_phase).len(), "the round count is gone");
        widget.show_progress = false;
        let no_progress = productivity_widget(&widget, &scene, 1.0, 1_000_000, &mut Fixed);
        assert!(!no_progress.marks.iter().any(|m| matches!(m.kind, MarkKind::Wave { .. })), "the progress line is gone");
        widget.show_progress = true;
        let wave_phase = |now: i64, widget: &ProductivityWidget, scene: &WidgetScene| {
            productivity_widget(widget, scene, 1.0, now, &mut Fixed).marks.into_iter().find_map(|m| match m.kind { MarkKind::Wave { phase, .. } => Some(phase), _ => None }).unwrap()
        };
        widget.animate = false;
        assert_eq!(wave_phase(1_000_000, &widget, &scene), 0.0, "motion off holds the wave still");
        widget.animate = true;
        assert_ne!(wave_phase(1_000_000, &widget, &scene), wave_phase(1_000_000 + super::super::WAVE_FRAME_MS * 3, &widget, &scene), "motion on travels");
        scene.reduce_motion = true;
        assert_eq!(wave_phase(1_000_000, &widget, &scene), 0.0, "reduced motion holds it still");

        // Color Code: the format drives both the pill text and the copied value.
        let mut widget = card(ProductivityLayout::ColorCode);
        let scene = sample_scene(ProductivityLayout::ColorCode);
        for (format, expected, prefix) in [
            (ColorFormat::Hex, "#D81921", "#D81921"),
            (ColorFormat::Rgb, "rgb(216,25,33)", "rgb(216,25,33)"),
            (ColorFormat::Hsl, "hsl(357,79%,47%)", "hsl(357,79%,47%)"),
            (ColorFormat::Oklch, "oklch(56% 0.22 27)", "oklch(56% 0.22 27)"),
        ] {
            widget.color_format = format;
            let c = productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed);
            let texts = display(&c);
            assert!(texts.iter().any(|t| t == expected), "{format:?}: {texts:?}");
            assert!(actions(&c).contains(&Action::Copy(prefix.into())), "{format:?} copies its format");
        }
        widget.show_copy = false;
        let c = productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed);
        assert!(!actions(&c).iter().any(|a| matches!(a, Action::Copy(_))) && actions(&c).contains(&Action::ColorPick), "copy off keeps the picker");
        widget.show_picker = false;
        let c = productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed);
        assert!(actions(&c).is_empty(), "both buttons off");

        // Pomodoro: display and which side of the timer fills the capsule.
        let mut widget = card(ProductivityLayout::Pomodoro);
        let scene = sample_scene(ProductivityLayout::Pomodoro);
        let minutes = productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed);
        assert!(display(&minutes).iter().any(|t| t == "16m"));
        widget.display = PomodoroDisplay::Clock;
        let clock = productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed);
        assert!(display(&clock).iter().any(|t| t == "14:32"));
        let fill_h = |c: &Composition| -> f32 {
            c.marks.iter().filter_map(|m| match &m.kind { MarkKind::Rect { w, h, radius, .. } if m.ink == InkRole::Panel && *radius > 0.0 && *w > 20.0 => Some(*h), _ => None }).fold(0.0, f32::max)
        };
        widget.progress = PomodoroProgress::Remaining;
        let remaining_h = fill_h(&productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed));
        widget.progress = PomodoroProgress::Elapsed;
        let elapsed_h = fill_h(&productivity_widget(&widget, &scene, 1.0, 0, &mut Fixed));
        assert!(remaining_h > elapsed_h, "remaining {remaining_h} fills more than elapsed {elapsed_h}");
    }

    #[test]
    fn the_focus_wave_is_live_and_animates_while_shown() {
        let mut scene = sample_scene(ProductivityLayout::FocusSession);
        let mut card = card(ProductivityLayout::FocusSession);
        let wave = |now: i64, card: &ProductivityWidget, scene: &WidgetScene| {
            let c = productivity_widget(card, scene, 1.0, now, &mut Fixed);
            c.marks.into_iter().find_map(|m| match m.kind {
                MarkKind::Wave { phase, .. } => Some((m.live, phase)),
                _ => None,
            }).expect("a wave")
        };
        let (live, early) = wave(1_000_000, &card, &scene);
        assert!(live, "the wave lives on the live plane");
        let (_, later) = wave(1_000_000 + super::super::WAVE_FRAME_MS * 3, &card, &scene);
        assert_ne!(early, later, "the focus wave travels whether running or paused");
        scene.data.pomodoro.as_mut().unwrap().running = false;
        let (_, a) = wave(1_000_000, &card, &scene);
        let (_, b) = wave(1_000_000 + super::super::WAVE_FRAME_MS * 3, &card, &scene);
        assert_ne!(a, b, "a paused timer still travels its wave");
        card.animate = false;
        let (_, a) = wave(1_000_000, &card, &scene);
        let (_, b) = wave(1_000_000 + super::super::WAVE_FRAME_MS * 3, &card, &scene);
        assert_eq!((a, b), (0.0, 0.0), "motion off holds it still");
        card.animate = true;
        scene.reduce_motion = true;
        let (_, a) = wave(1_000_000, &card, &scene);
        let (_, b) = wave(1_000_000 + super::super::WAVE_FRAME_MS * 3, &card, &scene);
        assert_eq!((a, b), (0.0, 0.0), "reduced motion holds it still");
    }
}
