//! Material 3 Expressive primitives for Studio's settings surfaces.
//!
//! The expressive language is a small set of rules applied everywhere:
//! pressables are pills, containers come from the shape ladder, controls
//! keep a comfortable touch target, and type carries the hierarchy. These
//! helpers are the pieces the settings page and its rows share; page-local
//! designs (a tag board, a wallpaper picker) still draw their own.

use gpui::{AnyElement, Div, IntoElement, ParentElement, SharedString, Styled, div, prelude::FluentBuilder as _, px};
use mandara_core::ToGpui as _;
use mandara_theme::MandaraPalette;
use mandara_ui::bidi::Bidi as _;
use mandara_ui::icons::icon;

use crate::tokens::*;

/// An M3 switch: a 52 × 32 track with a 24 px thumb that carries a check
/// when on. It draws only; the caller wraps it in the click target (a
/// settings row, a tile) so the whole surface toggles.
pub fn switch(on: bool, p: &MandaraPalette) -> Div {
    let track = if on { p.primary } else { p.surface_container_high };
    let thumb = if on { p.on_primary } else { p.outline };
    let check = if on { p.primary } else { p.surface_container_high };
    div()
        .w(px(M3_SWITCH_W_PX))
        .h(px(M3_SWITCH_H_PX))
        .flex_none()
        .rounded_full()
        .p(px(M3_SWITCH_INSET_PX))
        .row()
        .items_center()
        .bg(track.hsla())
        .when(on, |el| el.justify_end())
        // The off track is outlined: its border takes the space the padding
        // gives up, so the thumb keeps its size and inset in both states.
        .when(!on, |el| el.p(px(M3_SWITCH_INSET_PX - BORDER_2_PX)).border_2().border_color(p.outline.hsla()))
        .child(
            div()
                .size(px(M3_SWITCH_THUMB_PX))
                .flex_none()
                .rounded_full()
                .bg(thumb.hsla())
                .row()
                .items_center()
                .justify_center()
                .when(on, |el| el.child(icon("check", M3_SWITCH_ICON_PX, check))),
        )
}

/// A tonal count or status pill, the M3 badge: a short label on a container
/// role with its matching ink.
pub fn badge(text: impl Into<SharedString>, tone: mandara_theme::Color, ink: mandara_theme::Color) -> AnyElement {
    div()
        .h(px(M3_BADGE_H_PX))
        .px(px(SPACE_8_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .bg(tone.hsla())
        .text_color(ink.hsla())
        .text_size(px(M3_LABEL_PX))
        .font_weight(gpui::FontWeight::MEDIUM)
        .font_features(mandara_ui::fonts::tabular_nums())
        .child(text.into())
        .into_any_element()
}
