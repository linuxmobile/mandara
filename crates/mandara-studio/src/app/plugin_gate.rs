//! The screen a Studio tab shows while the opt-in plugin behind it is off
//! (Themes → Cursors, Themes → Icons): a native preview, the plugin's Dux
//! icon tile, name and description, what it will do and what it never
//! touches, and one button that switches it on (the plugin pool's own
//! Enable). Once on, the tab turns into its gallery live.
//!
//! API: describe the plugin with a [`Gate`] (two short lists of `tk`
//! text) and call [`StudioView::plugin_gate`] from the tab's render:
//!
//! ```ignore
//! const GATE: Gate = Gate { will: &[tk("…")], wont: &[tk("…")] };
//! if !cfg.plugins.opted_in(ID) { return self.plugin_gate(ID, &GATE, p, window, cx); }
//! ```
//!
//! The preview is drawn natively from the palette and glyph, with no cover
//! image decoded or kept.

use gpui::{AnyElement, ClickEvent, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, px};
use mandara_core::ToGpui as _;
use mandara_i18n::{t, tf, tr};
use mandara_plugins::PluginRegistry;
use mandara_theme::MandaraPalette;
use mandara_ui::bidi::Bidi as _;
use mandara_ui::icons::icon;
use mandara_ui::plugins::lifecycle::Action;

use super::StudioView;
use super::compositor_page::button;
use super::plugin_modal::ModalView;
use super::plugin_mockup::plugin_mockup;
use crate::tokens::*;

/// What a plugin will do when switched on and what it leaves alone (`tk`
/// text; shown with `tr`).
pub(super) struct Gate {
    pub will: &'static [&'static str],
    pub wont: &'static [&'static str],
}

/// Preview and text sit side by side from this column width.
const SPLIT_MIN_W_PX: f32 = 2.0 * DIM_380_PX;
/// The preview's share of a side-by-side row, its aspect and its widest.
const PREVIEW_SHARE: f32 = 0.46;
const PREVIEW_MAX_W_PX: f32 = 2.0 * DIM_280_PX;
const PREVIEW_ASPECT: f32 = 0.56;
/// The Dux icon tile in the gate's heading.
const TILE_PX: f32 = DIM_56_PX;

impl StudioView {
    /// The gate for opt-in plugin `id` (see the module docs).
    pub(super) fn plugin_gate(&mut self, id: &'static str, gate: &Gate, p: &MandaraPalette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(m) = cx.global::<PluginRegistry>().manifest(id).cloned() else {
            return div().into_any_element();
        };
        let (name, description) = (m.display_name(), m.display_description());
        let fonts = mandara_ui::fonts::fonts(cx);
        let split = self.page.column_w >= SPLIT_MIN_W_PX;
        let preview_w = if split { (self.page.column_w * PREVIEW_SHARE).min(PREVIEW_MAX_W_PX) } else { self.page.column_w.min(PREVIEW_MAX_W_PX) };
        let preview_h = (preview_w * PREVIEW_ASPECT).round();
        let scale = window.scale_factor();
        let tile = super::plugin_tile(&m, TILE_PX, true, scale, p);
        let preview = div()
            .flex_none()
            .w(px(preview_w))
            .h(px(preview_h))
            .rounded(px(RADIUS_20_PX))
            .overflow_hidden()
            .shadow(mandara_core::glass_rim(p.specular_rim_light, p.specular_rim_shadow))
            .child(plugin_mockup(&m, preview_w, preview_h, RADIUS_20_PX, scale, p));
        let list = |title: String, items: &[&'static str], glyph: &'static str, color: mandara_theme::Color| {
            div()
                .flex_1()
                .min_w(px(DIM_200_PX))
                .row()
                .flex_col()
                .gap(px(SPACE_8_PX))
                .child(div().text_size(px(TEXT_12_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface_variant.hsla()).child(title))
                .children(items.iter().map(|item| {
                    div()
                        .row()
                        .items_start()
                        .gap(px(SPACE_8_PX))
                        .child(div().mt(px(SPACE_3_PX)).size(px(DIM_18_PX)).flex_none().rounded_full().bg(color.with_alpha(ALPHA_14).hsla()).row().items_center().justify_center().child(icon(glyph, ICON_11_PX, color)))
                        .child(div().flex_1().min_w(px(0.0)).text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_19_PX)).child(mandara_ui::bidi::paragraph(tr(item))))
                }))
        };
        let text = div()
            .flex_1()
            .min_w(px(0.0))
            .row()
            .flex_col()
            .gap(px(SPACE_14_PX))
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_12_PX))
                    .child(tile)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .row()
                            .flex_col()
                            .gap(px(SPACE_4_PX))
                            .child(
                                div()
                                    .row()
                                    .items_center()
                                    .gap(px(SPACE_6_PX))
                                    .child(div().size(px(DIM_8_PX)).rounded_full().bg(p.on_surface_variant.with_alpha(ALPHA_45).hsla()))
                                    .child(div().text_size(px(TEXT_11_5_PX)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface_variant.hsla()).child(t("Built-in plugin · off"))),
                            )
                            .child(div().font_family(fonts.display.clone()).text_size(px(TEXT_24_PX)).font_weight(FontWeight::SEMIBOLD).child(name.clone())),
                    ),
            )
            .child(div().text_size(px(TEXT_13_5_PX)).line_height(px(LEADING_21_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(description)))
            .child(div().row().flex_wrap().gap(px(SPACE_16_PX)).child(list(t("When it's on").to_string(), gate.will, "check", p.success_emerald)).child(list(t("It never").to_string(), gate.wont, "minus", p.on_surface_variant)))
            .child(
                div()
                    .row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(SPACE_10_PX))
                    .child(button(SharedString::from(format!("gate-{id}-on")), "check", tf("Turn on {plugin}", &[("plugin", &name)]), true, p).tab_index(0).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.plugin_lifecycle(id, Action::Enable, cx))))
                    .child(button(SharedString::from(format!("gate-{id}-details")), "info", t("Details"), false, p).tab_index(0).on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_plugin(id, ModalView::Detail, window, cx)))),
            )
            .child(div().text_size(px(TEXT_11_5_PX)).text_color(p.on_surface_variant.with_alpha(ALPHA_80).hsla()).child(t("You can switch it off again here or in Plugins at any time.")));
        super::theme_galleries::glass_card(SharedString::from(format!("gate-{id}")), p.primary, 0.0, p)
            .p(px(SPACE_18_PX))
            .row()
            .when_flex(split)
            .gap(px(SPACE_22_PX))
            .child(preview)
            .child(text)
            .into_any_element()
    }
}

/// Row when side by side, column otherwise.
trait WhenFlex {
    fn when_flex(self, split: bool) -> Self;
}

impl WhenFlex for gpui::Stateful<gpui::Div> {
    fn when_flex(self, split: bool) -> Self {
        if split { self.items_start() } else { self.flex_col() }
    }
}
