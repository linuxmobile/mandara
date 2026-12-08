//! Studio → On-Screen Displays: the OSD pill preview over the registry
//! settings that shape it.
//!
//! The preview is a drawing, not live data: it reads the saved size,
//! background opacity and "show the value" from `/osd`, dims when
//! `/general/osd` is off, and never animates (no timers, no frame loop).
//! Everything below it is the registry's own rows (Display, Show for,
//! Try it), so every control keeps its path, id and behaviour.

use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder as _, px};
use mandara_config::ShellConfig;
use mandara_core::ToGpui as _;
use mandara_i18n::t;
use mandara_theme::MandaraPalette;
use mandara_ui::bidi::Bidi as _;
use mandara_ui::icons::icon;
use mandara_ui::style::ClipRounded as _;

use super::StudioView;
use crate::registry::{self, Section};
use crate::tokens::*;

// ── The hero preview ──────────────────────────────────────────────────

/// The hero's inner padding: a tonal card, generously inset.
const HERO_PAD_PX: f32 = SPACE_20_PX;
/// The preview pill's width at 1× (the shell's OSD is about 300 px).
const PREVIEW_W_PX: f32 = DIM_320_PX;
/// The preview pill's height at 1×.
const PREVIEW_H_PX: f32 = DIM_56_PX;
/// The icon seat's diameter at 1×.
const PREVIEW_SEAT_PX: f32 = DIM_36_PX;
/// The level the preview draws (a drawing, not a reading): 60 %.
const PREVIEW_LEVEL: f32 = 0.6;
/// `/osd/scale`'s slider range: a hand-edited config can't overflow the hero.
const PREVIEW_SCALE: (f32, f32) = (0.6, 1.8);
/// The level bar's gradient runs left to right (CSS angle: 90° points right).
const LEVEL_GRADIENT_DEG: f32 = 90.0;
/// Percent per whole, for the drawn value.
const PERCENT: f32 = 100.0;
/// The soft light under the icon seat, as the shell's OSD draws it.
const CHIP_GLOW_BLUR_PX: f32 = 6.0;
/// The stage's padding around the pill: enough air that the pill reads as
/// floating over content, not squeezed into the card.
const STAGE_PAD_Y_PX: f32 = SPACE_24_PX;
const STAGE_PAD_X_PX: f32 = SPACE_16_PX;

/// The accent pair the OSD paints with: the palette's primary and its
/// partner hue (the same pair the shell's pill uses).
fn accent_pair(p: &MandaraPalette) -> (mandara_theme::Color, mandara_theme::Color) {
    (p.primary, mandara_ui::plugins::panel_fx::partner(p.primary))
}

/// A slim level track with an OKLab fill, the bar the OSD draws for volume.
fn level_bar(s: f32, p: &MandaraPalette) -> Div {
    let track = p.on_surface.with_alpha(ALPHA_12);
    let (from, to) = accent_pair(p);
    div()
        .w_full()
        .h(px(DIM_5_PX * s))
        .rounded_full()
        .bg(track.hsla())
        .child(div().h_full().w(gpui::relative(PREVIEW_LEVEL)).rounded_full().bg(mandara_core::oklab_gradient(LEVEL_GRADIENT_DEG, from, to)))
}

/// The OSD pill as it looks now: gradient speaker seat with its soft light,
/// title, tabular value and level bar, sized by `/osd/scale`, its background
/// as opaque as `/osd/opacity`, the value only with `/osd/show_value`.
/// Dimmed while `/general/osd` is off.
fn preview_pill(cfg: &ShellConfig, on: bool, p: &MandaraPalette) -> Div {
    let s = cfg.osd.scale.clamp(PREVIEW_SCALE.0, PREVIEW_SCALE.1);
    let opacity = cfg.osd.opacity.clamp(0.0, 1.0);
    let value = format!("{}%", (PREVIEW_LEVEL * PERCENT).round() as i32);
    let (from, to) = accent_pair(p);
    div()
        .w(px(PREVIEW_W_PX * s))
        .max_w_full()
        .h(px(PREVIEW_H_PX * s))
        .flex_none()
        .rounded_full()
        .bg(p.surface_container_high.with_alpha(opacity).hsla())
        .border_1()
        .border_color(p.outline.with_alpha(ALPHA_20).hsla())
        .shadow(mandara_core::glass_rim(p.specular_rim_light, p.specular_rim_shadow))
        .pad_start(px(SPACE_8_PX * s))
        .pad_end(px(SPACE_20_PX * s))
        .row()
        .items_center()
        .gap(px(SPACE_12_PX * s))
        .child(
            div()
                .size(px(PREVIEW_SEAT_PX * s))
                .flex_none()
                .rounded_full()
                .bg(mandara_core::oklab_gradient(LEVEL_GRADIENT_DEG, from, to))
                .shadow(vec![mandara_ui::plugins::panel_fx::glow(from.with_alpha(ALPHA_40), CHIP_GLOW_BLUR_PX, 0.0, 0.0)])
                .row()
                .items_center()
                .justify_center()
                .child(icon("volume-high", ICON_17_PX * s, p.on_primary)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .row()
                .flex_col()
                .gap(px(SPACE_6_PX * s))
                .child(
                    div()
                        .row()
                        .items_center()
                        .justify_between()
                        .gap(px(SPACE_8_PX))
                        .child(div().text_size(px(TEXT_12_5_PX * s)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface_variant.hsla()).child(t("Volume")))
                        .when(cfg.osd.show_value, |el| {
                            el.child(
                                div()
                                    .flex_none()
                                    .text_size(px(TEXT_13_PX * s))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .font_features(mandara_ui::fonts::tabular_nums())
                                    .text_color(p.on_surface.hsla())
                                    .child(mandara_ui::bidi::ltr_isolate(&value)),
                            )
                        }),
                )
                .child(level_bar(s, p)),
        )
        .when(!on, |el| el.opacity(ALPHA_40))
}

/// The pill over a dim screen: the OSD appears over content, so the preview
/// stands on a soft, wallpaper-tinted stage rather than the card itself.
fn stage(cfg: &ShellConfig, on: bool, p: &MandaraPalette) -> Div {
    div()
        .w_full()
        .rounded(px(SHAPE_LG_PX))
        .bg(mandara_core::oklab_gradient(M3_HERO_GRADIENT_DEG, p.surface_dim, p.surface_dim.mix(p.primary, ALPHA_8)))
        .px(px(STAGE_PAD_X_PX))
        .py(px(STAGE_PAD_Y_PX))
        .row()
        .items_center()
        .justify_center()
        .child(preview_pill(cfg, on, p))
}

/// The tonal hero: an eyebrow row (with Off while the OSD is disabled), the
/// pill preview and one line on what the OSD is.
fn hero(cfg: &ShellConfig, p: &MandaraPalette) -> AnyElement {
    let on = cfg.general.osd;
    div()
        .clip_rounded()
        .rounded(px(SHAPE_XL_PX))
        .bg(p.surface_container_low.hsla())
        .p(px(HERO_PAD_PX))
        .row()
        .flex_col()
        .gap(px(SPACE_12_PX))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(SPACE_8_PX))
                .child(
                    div()
                        .size(px(DIM_28_PX))
                        .flex_none()
                        .rounded(px(SHAPE_SM_PX))
                        .bg(p.primary.with_alpha(ALPHA_12).hsla())
                        .row()
                        .items_center()
                        .justify_center()
                        .child(icon("sliders", ICON_14_PX, p.primary)),
                )
                .child(div().flex_1().min_w(px(0.0)).text_size(px(M3_EYEBROW_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface.hsla()).child(t("Preview")))
                .when(!on, |el| el.child(super::expressive::badge(t("Off"), p.surface_base.with_alpha(ALPHA_50), p.on_surface))),
        )
        .child(stage(cfg, on, p))
        .child(
            div()
                .text_size(px(M3_BODY_PX))
                .line_height(px(M3_BODY_LEADING_PX))
                .text_color(p.on_surface_variant.hsla())
                .child(mandara_ui::bidi::paragraph(t("A brief pill when volume, brightness, keyboard layout and more change"))),
        )
        .into_any_element()
}

impl StudioView {
    /// On-screen displays: the pill preview first, then every OSD setting.
    pub(super) fn osd_page(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let hero = hero(cfg, p);
        let rows = self.rows(registry::in_section(Section::Osd), cfg, p, cx);
        div().row().flex_col().gap(px(GROUP_SECTION_GAP_PX)).child(hero).child(rows).into_any_element()
    }
}
