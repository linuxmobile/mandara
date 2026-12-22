//! Studio → On-Screen Displays: the shell's own OSD card as a preview, over
//! the registry settings that shape it.
//!
//! The preview is a still drawing, not live data: it calls
//! [`mandara_ui::osd::preview`], the same card the shell shows, so it cannot
//! drift from the real OSD. It reads the saved size, background opacity and
//! "show the value" from `/osd`, dims when `/general/osd` is off, and never
//! animates (no timers, no frame loop). Everything below it is the registry's
//! own rows (Display, Show for, Try it), so every control keeps its path, id
//! and behaviour.

use gpui::{App, AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder as _, px};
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

/// The hero's inner padding: a tonal card, generously inset.
const HERO_PAD_PX: f32 = SPACE_20_PX;
/// The level the preview draws (a drawing, not a reading): 60 %.
const PREVIEW_LEVEL: f32 = 0.6;
/// The stage's padding around the card: enough air that it reads as
/// floating over content, not squeezed into the card.
const STAGE_PAD_Y_PX: f32 = SPACE_24_PX;
const STAGE_PAD_X_PX: f32 = SPACE_16_PX;

/// The card over a dim screen: the OSD appears over content, so the preview
/// stands on a soft, wallpaper-tinted stage rather than the card itself.
/// `room` is the width the card may use.
fn stage(cfg: &ShellConfig, on: bool, room: f32, p: &MandaraPalette, cx: &App) -> Div {
    let event = mandara_ui::osd::OsdEvent::new(mandara_ui::osd::OsdKind::Volume, mandara_ui::osd::OsdPayload::level(PREVIEW_LEVEL));
    let card = mandara_ui::osd::preview(cfg, &event, PREVIEW_LEVEL, room - 2.0 * STAGE_PAD_X_PX, p, cx);
    div()
        .w_full()
        .rounded(px(SHAPE_LG_PX))
        .bg(p.surface_dim.hsla())
        .px(px(STAGE_PAD_X_PX))
        .py(px(STAGE_PAD_Y_PX))
        .row()
        .items_center()
        .justify_center()
        .child(div().when(!on, |el| el.opacity(ALPHA_40)).child(card))
}

/// The tonal hero: an eyebrow row (with Off while the OSD is disabled), the
/// card preview and one line on what the OSD is.
fn hero(cfg: &ShellConfig, room: f32, p: &MandaraPalette, cx: &App) -> AnyElement {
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
        .child(stage(cfg, on, room, p, cx))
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
    /// On-screen displays: the card preview first, then every OSD setting.
    pub(super) fn osd_page(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let room = (self.page.column_w - 2.0 * (HERO_PAD_PX + STAGE_PAD_X_PX)).max(0.0);
        let hero = hero(cfg, room, p, cx);
        let rows = self.rows(registry::in_section(Section::Osd), cfg, p, cx);
        div().row().flex_col().gap(px(GROUP_SECTION_GAP_PX)).child(hero).child(rows).into_any_element()
    }
}
