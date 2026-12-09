//! Privacy indicators: a bar chip that appears only while an app uses the
//! microphone, the camera or shares the screen (a glowing coral dot per
//! device), and a panel listing which apps. The data comes from
//! [`crate::alerts`] (the privacy monitor runs only while `[privacy]`
//! indicators are enabled).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Div, FontWeight, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder as _, px, size};
use mandara_core::ToGpui;
use mandara_i18n::{t, tk};
use mandara_plugins::{CommandSpec, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::privacy::{AppUse, PrivacyState};
use mandara_theme::{Color, MandaraPalette};

use super::fn_view;
use super::json;
use super::panel_fx::{TINT_FILL, WASH_SOFT, alpha, glow, readable, rim};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::tabular_nums;
use crate::icons::{any_icon, icon};
use crate::kit::{ellipsize, reveal, text, tokens};

pub const ID: &str = "privacy";

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, grouped rows
// without dividers, one hero for the overall state, and coral kept for what
// is actually in use (calm, never alarmist: the words carry the meaning).

/// Panel width and its inner padding, with the gap between its blocks.
const PANEL_W: f32 = 348.0;
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Outer cards: their Material Expressive radius and padding.
const CARD_RADIUS: f32 = 20.0;
const CARD_PAD: f32 = tokens::MD;
/// A grouped card's inner gap between its blocks (and inside a block).
const BLOCK_GAP_PX: f32 = tokens::SM;
/// Radius of a nested block (an icon seat) inside a card.
const INNER_RADIUS_PX: f32 = tokens::MD + 2.0;
/// A seat's glyph as a share of the seat's side.
const SEAT_GLYPH_SHARE: f32 = 0.5;

/// The header: its height, glyph seat and the gap to the titles.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT_PX: f32 = 40.0;
const HEADER_GAP_PX: f32 = tokens::MD;

/// The hero: its glyph seat, the gap under the status word, the status
/// word's line height and the leading of the supporting line.
const HERO_SEAT_PX: f32 = 48.0;
const HERO_TEXT_GAP_PX: f32 = 2.0;
const HERO_TITLE_LEADING: f32 = 1.2;
const HERO_TITLE_H_PX: f32 = text::HEADLINE * HERO_TITLE_LEADING;
const HERO_HINT_LEADING: f32 = 1.5;
const HERO_HINT_LINE_H_PX: f32 = text::BODY_S * HERO_HINT_LEADING;
/// Characters that fit one line of the hero's supporting text: a
/// conservative average across scripts, so the panel reserves enough room
/// for a wrapped line.
const HERO_CHARS_PER_LINE: f32 = 30.0;
const HERO_HINT_MAX_LINES: usize = 5;

/// A capability row: its height, icon seat and the gap between its parts.
const ROW_H_PX: f32 = 44.0;
const ROW_SEAT_PX: f32 = 36.0;
const ROW_GAP_PX: f32 = tokens::MD;

/// The state pill on a capability row.
const STATE_H_PX: f32 = 24.0;
const STATE_PAD_X_PX: f32 = 9.0;
const STATE_GAP_PX: f32 = 5.0;
const STATE_GLYPH_PX: f32 = 12.0;

/// App chips: their height, padding, glyph and gaps, and the average
/// advance of a character at their label size (a conservative estimate
/// across scripts, so a chip never outgrows the card).
const CHIP_H_PX: f32 = 32.0;
const CHIP_PAD_X_PX: f32 = 10.0;
const CHIP_GLYPH_PX: f32 = 14.0;
const CHIP_GLYPH_GAP_PX: f32 = 6.0;
const CHIP_GAP_PX: f32 = 6.0;
const CHIP_PID_GAP_PX: f32 = 6.0;
const CHIP_CHAR_PX: f32 = 8.0;
const CHIP_PID_CHAR_PX: f32 = 6.5;
const CHIP_SLACK_PX: f32 = 6.0;
/// Longest app name drawn whole in a chip (the rest is ellipsized).
const APP_NAME_MAX_CHARS: usize = 28;
/// The process id's label prefix (`PID 1234`).
const PID_PREFIX: &str = "PID ";

// ── Bar ──────────────────────────────────────────────────────────────────
//
// The bar chip only appears while something is in use: device glyphs and
// the live dot.

/// Bar chip: device glyphs and the live dot.
const BAR_ICON_PX: f32 = 14.0;
const BAR_GAP_PX: f32 = 5.0;
const BAR_PAD_X_PX: f32 = 8.0;
const BAR_H_PX: f32 = 20.0;
const BAR_FILL_ALPHA: f32 = 0.16;
const DOT_PX: f32 = 6.0;
const DOT_GLOW_BLUR_PX: f32 = 6.0;
const DOT_GLOW_ALPHA: f32 = 0.6;

/// The three device categories in display order.
fn categories(st: &PrivacyState) -> [(&'static str, &'static str, &[AppUse]); 3] {
    [("mic", t("Microphone"), &st.microphone), ("camera", t("Camera"), &st.camera), ("monitor", t("Screen sharing"), &st.screen_share)]
}

// ── Shared parts ─────────────────────────────────────────────────────────

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in
/// `ink` at [`SEAT_GLYPH_SHARE`] of its side.
fn seat(glyph: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(INNER_RADIUS_PX)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(glyph, side * SEAT_GLYPH_SHARE, ink))
}

// ── Panel ────────────────────────────────────────────────────────────────

/// The panel's header: a glyph seat in the one strong tone, the title and
/// the supporting line.
fn panel_header(subtitle: String, palette: &MandaraPalette) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP_PX))
        .child(seat("shield", HEADER_SEAT_PX, palette.primary_container, readable(palette.primary, palette)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(palette.on_surface.hsla()).child(t("Privacy")))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(subtitle)),
        )
}

/// The line under the hero's status: what the indicators watch, or where
/// idle apps will show up.
fn hero_hint(st: &PrivacyState) -> &'static str {
    if st.any() { t("Apps using the microphone, camera or screen right now") } else { t("Apps using your microphone, camera or screen show up here") }
}

/// Estimated lines of the hero hint at [`HERO_CHARS_PER_LINE`].
fn hint_lines(hint: &str) -> usize {
    ((hint.chars().count() as f32 / HERO_CHARS_PER_LINE).ceil() as usize).clamp(1, HERO_HINT_MAX_LINES)
}

/// The hero card's height for its hint, so the sized panel never cuts it.
fn hero_h(hint: &str) -> f32 {
    CARD_PAD * 2.0 + HERO_TITLE_H_PX + HERO_TEXT_GAP_PX + hint_lines(hint) as f32 * HERO_HINT_LINE_H_PX
}

/// The hero: the overall privacy state as icon and word.
fn hero(st: &PrivacyState, palette: &MandaraPalette) -> Div {
    let active = st.any();
    let accent = readable(if active { palette.urgent_coral } else { palette.success_emerald }, palette);
    let (glyph, word, hint) = if active {
        ("shield", t("In use"), hero_hint(st))
    } else {
        ("check", t("All clear"), hero_hint(st))
    };
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(seat(glyph, HERO_SEAT_PX, accent.with_alpha(alpha(TINT_FILL, palette)), accent))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(HERO_TEXT_GAP_PX))
                .child(div().text_size(px(text::HEADLINE)).line_height(gpui::relative(HERO_TITLE_LEADING)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(word))
                .child(div().text_size(px(text::BODY_S)).line_height(gpui::relative(HERO_HINT_LEADING)).text_color(palette.on_surface_variant.hsla()).child(hint)),
        )
}

/// The state pill of a capability: icon and word, never colour alone.
fn state_pill(glyph: &'static str, active: bool, palette: &MandaraPalette) -> Div {
    let ink = if active { readable(palette.urgent_coral, palette) } else { palette.on_surface_variant };
    let fill = if active { palette.urgent_coral.with_alpha(alpha(TINT_FILL, palette)) } else { palette.on_surface.with_alpha(alpha(WASH_SOFT, palette)) };
    let word = if active { palette.on_surface } else { palette.on_surface_variant };
    div()
        .h(px(STATE_H_PX))
        .px(px(STATE_PAD_X_PX))
        .rounded_full()
        .flex_none()
        .bg(fill.hsla())
        .row()
        .items_center()
        .gap(px(STATE_GAP_PX))
        .child(icon(glyph, STATE_GLYPH_PX, ink))
        .child(div().text_size(px(text::LABEL)).font_weight(FontWeight::SEMIBOLD).text_color(word.hsla()).child(if active { t("In use") } else { t("Idle") }))
}

/// The longest app name a chip draws before ellipsizing it.
fn chip_name(app: &AppUse) -> String {
    ellipsize(&app.name, APP_NAME_MAX_CHARS)
}

/// The width a chip may use inside a capability card.
fn chip_available() -> f32 {
    PANEL_W - PAD * 2.0 - CARD_PAD * 2.0
}

/// The width a `PID n` label needs, from the digits of `pid`.
fn pid_width(pid: u32) -> f32 {
    let digits = if pid == 0 { 1 } else { pid.ilog10() + 1 };
    CHIP_PID_GAP_PX + (PID_PREFIX.chars().count() + digits as usize) as f32 * CHIP_PID_CHAR_PX
}

/// A chip's width: its glyph, its (possibly ellipsized) name and its pid
/// label, never wider than the card.
fn chip_width(app: &AppUse) -> f32 {
    let name = chip_name(app).chars().count() as f32 * CHIP_CHAR_PX;
    let pid = app.pid.map_or(0.0, pid_width);
    (CHIP_PAD_X_PX * 2.0 + CHIP_GLYPH_PX + CHIP_GLYPH_GAP_PX + name + pid + CHIP_SLACK_PX).min(chip_available())
}

/// One line of app chips: the apps and the width each is drawn at. Rows are
/// decided here (not by the layout engine) so the reserved height is exact.
fn chip_lines(apps: &[AppUse]) -> Vec<Vec<(&AppUse, f32)>> {
    let available = chip_available();
    let mut lines: Vec<Vec<(&AppUse, f32)>> = Vec::new();
    let mut used = 0.0;
    for app in apps {
        let width = chip_width(app);
        if !lines.is_empty() && used + CHIP_GAP_PX + width <= available {
            used += CHIP_GAP_PX + width;
            if let Some(line) = lines.last_mut() {
                line.push((app, width));
            }
        } else {
            used = width;
            lines.push(vec![(app, width)]);
        }
    }
    lines
}

/// One app using a device: its own glyph when it announced one, its name,
/// and its process id.
fn app_chip(app: &AppUse, fallback: &'static str, tint: Color, width: f32, palette: &MandaraPalette) -> Div {
    let glyph = app.icon.as_deref().unwrap_or(fallback);
    div()
        .h(px(CHIP_H_PX))
        .w(px(width))
        .px(px(CHIP_PAD_X_PX))
        .rounded_full()
        .flex_none()
        .bg(tint.with_alpha(alpha(TINT_FILL, palette)).hsla())
        .row()
        .items_center()
        .gap(px(CHIP_GLYPH_GAP_PX))
        .child(any_icon(glyph, CHIP_GLYPH_PX, tint))
        .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(chip_name(app)))
        .when_some(app.pid, |el, pid| {
            el.child(
                div()
                    .flex_none()
                    .font_features(tabular_nums())
                    .text_size(px(text::LABEL))
                    .text_color(palette.on_surface_variant.hsla())
                    .child(ltr_isolate(&format!("{PID_PREFIX}{pid}"))),
            )
        })
}

/// The app chips of one capability, in the rows [`chip_lines`] decided.
fn app_chips(apps: &[AppUse], fallback: &'static str, palette: &MandaraPalette) -> Div {
    let tint = readable(palette.urgent_coral, palette);
    let mut column = div().flex().flex_col().gap(px(CHIP_GAP_PX));
    for line in chip_lines(apps) {
        let mut row = div().row().gap(px(CHIP_GAP_PX));
        for (app, width) in line {
            row = row.child(app_chip(app, fallback, tint, width, palette));
        }
        column = column.child(row);
    }
    column
}

/// One capability: seated glyph, name, state (icon and word), and the apps
/// using it as chips.
fn capability(glyph: &'static str, label: &'static str, apps: &[AppUse], palette: &MandaraPalette) -> Div {
    let active = !apps.is_empty();
    let accent = readable(if active { palette.urgent_coral } else { palette.on_surface_variant }, palette);
    let seat_fill = if active { palette.urgent_coral.with_alpha(alpha(TINT_FILL, palette)) } else { palette.surface_container_high };
    div()
        .flex()
        .flex_col()
        .gap(px(BLOCK_GAP_PX))
        .child(
            div()
                .h(px(ROW_H_PX))
                .row()
                .items_center()
                .gap(px(ROW_GAP_PX))
                .child(seat(glyph, ROW_SEAT_PX, seat_fill, accent))
                .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(label))
                .child(state_pill(glyph, active, palette)),
        )
        .when(active, |el| el.child(app_chips(apps, glyph, palette)))
}

/// A capability block's height: its row, plus its chip lines.
fn block_h(apps: &[AppUse]) -> f32 {
    if apps.is_empty() {
        return ROW_H_PX;
    }
    let lines = chip_lines(apps).len() as f32;
    ROW_H_PX + BLOCK_GAP_PX + lines * CHIP_H_PX + (lines - 1.0) * CHIP_GAP_PX
}

/// The grouped card's height for the three capabilities.
fn card_h(st: &PrivacyState) -> f32 {
    let blocks = categories(st);
    let count = blocks.len();
    let content: f32 = blocks.into_iter().map(|(_, _, apps)| block_h(apps)).sum();
    CARD_PAD * 2.0 + content + BLOCK_GAP_PX * (count - 1) as f32
}

/// The whole panel's height for the current state.
fn panel_h(st: &PrivacyState) -> f32 {
    PAD * 2.0 + HEADER_H + GAP + hero_h(hero_hint(st)) + GAP + card_h(st)
}

// ── Registration ─────────────────────────────────────────────────────────

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Privacy"), tk("Shows when apps use your microphone, camera or screen"), Some(Zone::Right)).opt_in(), |window, cx, panel_cx| {
        let bar = fn_view(
            None,
            |palette, _, cx| {
                let st = crate::alerts::privacy_state(cx);
                if !st.any() {
                    return div().into_any_element();
                }
                let coral = readable(palette.urgent_coral, palette);
                let mut chip = div().h(px(BAR_H_PX)).px(px(BAR_PAD_X_PX)).rounded_full().bg(coral.with_alpha(BAR_FILL_ALPHA).hsla()).flex().items_center().gap(px(BAR_GAP_PX));
                chip = chip.child(div().size(px(DOT_PX)).rounded_full().bg(coral.hsla()).shadow(vec![glow(coral.with_alpha(DOT_GLOW_ALPHA), DOT_GLOW_BLUR_PX, 0.0, 0.0)]));
                for (glyph, _, apps) in categories(&st) {
                    if !apps.is_empty() {
                        chip = chip.child(icon(glyph, crate::style::bar_icon(BAR_ICON_PX), coral));
                    }
                }
                chip.into_any_element()
            },
            window,
            cx,
        );
        let p: PanelCx = panel_cx.clone();
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(panel_h(&PrivacyState::default())))));
        let sc = size_cell.clone();
        let panel = fn_view(
            None,
            move |palette, _, cx| {
                let st = crate::alerts::privacy_state(cx);
                let subtitle = crate::alerts::privacy_summary(&st);
                sc.set(size(px(PANEL_W), px(panel_h(&st))));
                let capabilities = tonal_card(palette.surface_container_low, palette)
                    .p(px(CARD_PAD))
                    .flex()
                    .flex_col()
                    .gap(px(BLOCK_GAP_PX))
                    .children(categories(&st).into_iter().map(|(glyph, label, apps)| capability(glyph, label, apps, palette)));
                div()
                    .size_full()
                    .p(px(PAD))
                    .flex()
                    .flex_col()
                    .gap(px(GAP))
                    .child(reveal(&p, 0, panel_header(subtitle, palette)))
                    .child(reveal(&p, 1, hero(&st, palette)))
                    .child(reveal(&p, 2, capabilities))
                    .into_any_element()
            },
            window,
            cx,
        );
        PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view: panel, size: size_cell }), sidebar: None, on_click: None, on_secondary_click: None }
    });
    r.command(ID, CommandSpec::new("privacy status", tk("Apps using the microphone, camera or screen right now"), |_, cx| Ok(json(crate::alerts::privacy_state(cx)))));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, pid: Option<u32>) -> AppUse {
        AppUse { name: name.into(), pid, icon: None }
    }

    /// Chips wrap instead of overflowing the card, and the height reserved
    /// for a capability counts exactly the lines they are drawn in.
    #[test]
    fn chips_wrap_within_the_card() {
        let apps = [app("Firefox", Some(4242)), app("OBS Studio", None), app("A very long application name that needs room", Some(7))];
        let lines = chip_lines(&apps);
        assert_eq!(lines.iter().map(Vec::len).sum::<usize>(), apps.len());
        for line in &lines {
            let width: f32 = line.iter().map(|(_, w)| *w).sum::<f32>() + CHIP_GAP_PX * (line.len() - 1) as f32;
            assert!(width <= chip_available() + 0.01, "{width} > {}", chip_available());
        }
    }

    /// A single chip never grows past the card, however long the name or pid.
    #[test]
    fn a_chip_is_capped_at_the_card_width() {
        let long = app(&"x".repeat(200), Some(u32::MAX));
        assert_eq!(chip_width(&long), chip_available());
        assert_eq!(chip_lines(&[long]).len(), 1);
    }

    /// The panel always has room for its header, hero and three capability
    /// rows, and a capability grows by a chip line when an app appears.
    #[test]
    fn the_panel_reserves_its_content() {
        let empty = PrivacyState::default();
        let one = PrivacyState { camera: vec![app("Firefox", Some(1))], ..PrivacyState::default() };
        let least = PAD * 2.0 + HEADER_H + GAP * 2.0 + CARD_PAD * 2.0 + HERO_SEAT_PX + ROW_H_PX * 3.0 + BLOCK_GAP_PX * 2.0;
        assert!(panel_h(&empty) >= least, "{} < {least}", panel_h(&empty));
        assert_eq!(card_h(&one), card_h(&empty) + CHIP_H_PX + BLOCK_GAP_PX);
    }
}
