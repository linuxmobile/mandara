//! Studio → Window switcher: the Alt-Tab switcher's options (registry
//! rows, with "Bind Alt+Tab" and a non-grabbing preview), then Screen time:
//! the plugin switch, its options and per-app daily reminders.
//!
//! M3E: a tonal hero names the switcher and its chord, each block opens with
//! a seated section title, and the reminders are a grouped list with a
//! designed empty state and a pill for adding an app.

use mandara_ui::bidi::Bidi as _;
use std::rc::Rc;

use gpui::{AnyElement, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px};
use mandara_config::ShellConfig;
use mandara_core::ToGpui;
use mandara_i18n::t;
use mandara_theme::MandaraPalette;
use mandara_ui::icons::icon;
use mandara_ui::state::update_config;

use super::StudioView;
use super::compositor_page::{card, group_title, heading};
use super::dock_page::plugin_switch;
use super::expressive;
use crate::registry::{self, Section, workflow_settings};
use crate::tokens::*;

/// Default reminder for an app added to the limits list, minutes.
const DEFAULT_APP_LIMIT_MIN: u32 = 60;

/// A keycap in the switcher hero: one key of a chord (keys stay as they are
/// printed, in every language).
fn keycap(label: &str, p: &MandaraPalette) -> Div {
    div()
        .h(px(DIM_36_PX))
        .min_w(px(DIM_36_PX))
        .px(px(SPACE_10_PX))
        .flex_none()
        .rounded(px(SHAPE_SM_PX))
        .bg(p.surface_container_low.hsla())
        .row()
        .items_center()
        .justify_center()
        .text_size(px(M3_TITLE_PX))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.on_surface.hsla())
        .child(label.to_string())
}

/// A block's title with its glyph seat: the M3E header over a section.
fn section_title(glyph: &'static str, title: impl Into<SharedString>, p: &MandaraPalette) -> Div {
    div()
        .row()
        .items_center()
        .gap(px(SPACE_8_PX))
        .child(
            div()
                .flex_none()
                .size(px(DIM_28_PX))
                .rounded(px(SHAPE_SM_PX))
                .bg(p.primary_container.hsla())
                .row()
                .items_center()
                .justify_center()
                .child(icon(glyph, ICON_15_PX, p.primary)),
        )
        .child(group_title(title, p))
}

/// The reminders' empty state: a glyph seat beside the title and hint.
fn limits_empty(p: &MandaraPalette) -> Div {
    div()
        .p(px(SPACE_16_PX))
        .rounded(px(SHAPE_LG_PX))
        .bg(p.surface_container_low.hsla())
        .row()
        .items_center()
        .gap(px(SPACE_14_PX))
        .child(
            div()
                .flex_none()
                .size(px(DIM_44_PX))
                .rounded(px(SHAPE_LG_PX))
                .bg(p.primary_container.hsla())
                .row()
                .items_center()
                .justify_center()
                .child(icon("hourglass", ICON_22_PX, p.primary)),
        )
        .child(div().flex_1().min_w(px(0.0)).child(heading(t("Daily limits per app"), t("A gentle notification once an app has had this much of your day."), p)))
}

impl StudioView {
    /// The switcher's tonal hero: what it is and the chord that drives it.
    fn switcher_hero(&self, p: &MandaraPalette) -> AnyElement {
        let wash = mandara_core::oklab_gradient(M3_HERO_GRADIENT_DEG, p.primary_container, p.primary_container.mix(p.tertiary, ALPHA_18));
        div()
            .relative()
            .overflow_hidden()
            .rounded(px(SHAPE_XL_PX))
            .bg(p.primary_container.hsla())
            .child(div().absolute().inset_0().bg(wash))
            .child(
                div()
                    .relative()
                    .p(px(SPACE_20_PX))
                    .row()
                    .items_center()
                    .gap(px(SPACE_16_PX))
                    .child(
                        div()
                            .flex_none()
                            .size(px(DIM_52_PX))
                            .rounded(px(SHAPE_LG_PX))
                            .bg(p.primary.with_alpha(ALPHA_14).hsla())
                            .row()
                            .items_center()
                            .justify_center()
                            .child(icon("layers", ICON_26_PX, p.primary)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .row()
                            .flex_col()
                            .cross_start()
                            .gap(px(SPACE_6_PX))
                            .child(div().text_size(px(M3_EYEBROW_PX)).font_weight(FontWeight::MEDIUM).text_color(p.primary.hsla()).child(t("Window switcher")))
                            .child(
                                div()
                                    .ltr_row()
                                    .items_center()
                                    .gap(px(SPACE_6_PX))
                                    .child(keycap("Alt", p))
                                    .child(div().text_size(px(TEXT_14_PX)).text_color(p.on_surface_variant.hsla()).child("+"))
                                    .child(keycap("Tab", p)),
                            )
                            .child(
                                div()
                                    .max_w(px(TEXT_MEASURE_PX))
                                    .text_size(px(TEXT_12_5_PX))
                                    .line_height(px(LEADING_17_PX))
                                    .text_color(p.on_surface_variant.hsla())
                                    .child(mandara_ui::bidi::paragraph(t("Alt+Tab runs `mandara msg switcher next`, Alt+Shift+Tab `switcher prev`"))),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// One app's daily reminder: its icon seat, name, minutes and a round
    /// delete target.
    fn limit_row(&mut self, app: &str, minutes: u32, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let (app_set, app_del) = (app.to_string(), app.to_string());
        let field = self.list_field(
            format!("limit-{app}"),
            &minutes.to_string(),
            t("minutes"),
            Rc::new(move |c, v| {
                if let Ok(m) = v.trim().parse::<u32>() {
                    c.screen_time.app_limits.insert(app_set.clone(), m);
                }
            }),
            cx,
        );
        div()
            .min_h(px(M3_ROW_MIN_H_PX))
            .px(px(GROUP_ROW_PAD_X_PX))
            .py(px(GROUP_ROW_PAD_Y_PX))
            .row()
            .items_center()
            .gap(px(SPACE_10_PX))
            .child(
                div()
                    .flex_none()
                    .size(px(DIM_36_PX))
                    .rounded(px(SHAPE_SM_PX))
                    .bg(p.surface_container_high.hsla())
                    .row()
                    .items_center()
                    .justify_center()
                    .child(mandara_ui::plugins::workspaces::app_icon(app, ICON_22_PX, p.on_surface, false, p)),
            )
            .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(TEXT_15_PX)).font_weight(FontWeight::MEDIUM).child(mandara_ui::plugins::window::app_name(app)))
            // The field keeps its own inset box; the column bounds it to the
            // minutes slot instead of letting it run under the caption.
            .child(div().w(px(DIM_90_PX)).flex_none().overflow_hidden().child(field))
            .child(div().flex_none().text_size(px(TEXT_12_5_PX)).text_color(p.on_surface_variant.hsla()).child(t("min a day")))
            .child(
                div()
                    .id(SharedString::from(format!("limit-del-{app}")))
                    .flex_none()
                    .size(px(DIM_40_PX))
                    .rounded_full()
                    .row()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.urgent_coral.with_alpha(ALPHA_14).hsla()))
                    .child(icon("trash", ICON_17_PX, p.on_surface_variant))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.list_fields.retain(|k, _| !k.starts_with("limit-"));
                        let app = app_del.clone();
                        update_config(cx, move |c| {
                            c.screen_time.app_limits.remove(&app);
                        });
                    })),
            )
            .into_any_element()
    }

    pub(super) fn switcher_page(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let switcher = self.rows(registry::in_section(Section::WindowSwitcher).filter(|s| s.group != workflow_settings::SCREEN_TIME), cfg, p, cx);
        let screen_time_switch = plugin_switch("screen-time", t("Screen time"), t("A bar item and panel with today's time per app and the last seven days. Recorded only on this computer."), cfg, p, cx);
        let screen_time = self.rows(registry::in_section(Section::WindowSwitcher).filter(|s| s.group == workflow_settings::SCREEN_TIME), cfg, p, cx);

        // Per-app daily reminders: one grouped list of rows.
        let entries: Vec<(String, u32)> = cfg.screen_time.app_limits.iter().map(|(k, v)| (k.clone(), *v)).collect();
        let empty = entries.is_empty();
        let mut rows = div().row().flex_col();
        for (app, minutes) in &entries {
            rows = rows.child(self.limit_row(app, *minutes, p, cx));
        }
        let list = div().rounded(px(SHAPE_LG_PX)).bg(p.surface_container_low.hsla()).py(px(SPACE_6_PX)).row().flex_col().child(rows);
        let add = self.add_field(
            "limit-add",
            t("Add an app id (e.g. firefox), then Enter"),
            Rc::new(|value, cx| {
                let app = value.trim().to_string();
                update_config(cx, move |c| {
                    c.screen_time.app_limits.entry(app).or_insert(DEFAULT_APP_LIMIT_MIN);
                });
            }),
            cx,
        );
        // The add field in a pill, led by its plus seat.
        let add_pill = div()
            .h(px(M3_TOUCH_TARGET_PX))
            .w_full()
            .rounded_full()
            .bg(p.surface_container_high.hsla())
            .row()
            .items_center()
            .gap(px(SPACE_8_PX))
            .px(px(SPACE_6_PX))
            .child(
                div()
                    .flex_none()
                    .size(px(DIM_36_PX))
                    .rounded_full()
                    .bg(p.primary_container.hsla())
                    .row()
                    .items_center()
                    .justify_center()
                    .child(icon("plus", ICON_17_PX, p.primary)),
            )
            .child(div().flex_1().min_w(px(0.0)).child(add));
        let limits = if empty {
            card(p).child(limits_empty(p)).child(add_pill)
        } else {
            card(p).child(heading(t("Daily limits per app"), t("A gentle notification once an app has had this much of your day."), p)).child(list).child(add_pill)
        };
        let reminders_title = section_title("timer", t("App reminders"), p).when(!empty, |el| el.child(expressive::badge(entries.len().to_string(), p.primary_container, p.primary)));

        div()
            .row()
            .flex_col()
            .gap(px(GROUP_SECTION_GAP_PX))
            .child(div().row().flex_col().gap(px(SPACE_14_PX)).child(self.switcher_hero(p)).child(switcher))
            .child(div().row().flex_col().gap(px(SPACE_10_PX)).child(section_title("clock", t("Screen time"), p)).child(screen_time_switch).child(screen_time))
            .child(div().row().flex_col().gap(px(SPACE_10_PX)).child(reminders_title).child(limits))
            .into_any_element()
    }
}
