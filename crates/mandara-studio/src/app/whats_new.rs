//! Studio → About → "What's new": the newest releases' notes from the
//! `CHANGELOG.md` compiled into this build (`mandara_version::changelog`),
//! the running version open. Only [`SHOWN`] releases are parsed, on
//! About's first show, and they leave memory with the page; the full
//! history stays one click away on GitHub and in `mandara changelog`.
//! The update card shows an available release's notes (from GitHub) with
//! the same [`release_notes`].
//!
//! M3E: a tonal release list. Each release is an eyebrow over its version in
//! the display face, with the date and summary as the supporting line; the
//! open one expands into readable, sectioned entries.

use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, ClickEvent, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, px};
use mandara_core::ToGpui;
use mandara_i18n::t;
use mandara_theme::{Color, MandaraPalette};
use mandara_ui::bidi::Bidi as _;
use mandara_ui::icons::icon;
use mandara_version::changelog::{self, Release};

use super::{StudioView, grouped};
use crate::tokens::*;

/// Releases About lists (and keeps in memory while it shows).
pub(super) const SHOWN: usize = 5;

/// The release this build shipped as (opened first). Reads only the
/// newest releases and keeps none of them.
pub(super) fn current_version() -> Option<String> {
    changelog::current(&changelog::recent(SHOWN), mandara_version::version()).map(|r| r.version.clone())
}

/// A section's icon, tone and translated title.
fn section_style(title: &str, p: &MandaraPalette) -> (&'static str, Color, SharedString) {
    match title {
        "New" => ("plus", p.primary, t("New").into()),
        "Improved" => ("arrow-up", p.on_surface_variant, t("Improved").into()),
        "Fixed" => ("check", p.on_surface_variant, t("Fixed").into()),
        "Under the hood" => ("sliders", p.on_surface_variant, t("Under the hood").into()),
        "Changes" => ("list-check", p.on_surface_variant, t("Changes").into()),
        other => ("circle", p.on_surface_variant, SharedString::from(other.to_string())),
    }
}

/// A release's summary and sections.
pub(super) fn release_notes(r: &Release, p: &MandaraPalette) -> AnyElement {
    let summary = (!r.summary.is_empty()).then(|| div().text_size(px(TEXT_13_PX)).line_height(px(LEADING_19_PX)).text_color(p.on_surface.with_alpha(ALPHA_85).hsla()).child(mandara_ui::bidi::paragraph(changelog::plain(&r.summary))));
    let sections = r.sections.iter().filter(|s| !s.items.is_empty()).map(|s| {
        let (glyph, tone, title) = section_style(&s.title, p);
        let items = s.items.iter().map(|item| {
            div()
                .row()
                .items_start()
                .gap(px(SPACE_10_PX))
                .child(div().flex_none().mt(px(SPACE_7_PX)).size(px(DIM_6_PX)).rounded_full().bg(tone.with_alpha(ALPHA_80).hsla()))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_19_PX)).text_color(p.on_surface.with_alpha(ALPHA_85).hsla()).child(mandara_ui::bidi::paragraph(changelog::plain(item))))
        });
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_8_PX))
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_8_PX))
                    .child(
                        div()
                            .flex_none()
                            .size(px(DIM_22_PX))
                            .rounded(px(SHAPE_SM_PX))
                            .bg(tone.with_alpha(ALPHA_12).hsla())
                            .row()
                            .items_center()
                            .justify_center()
                            .child(icon(glyph, ICON_13_PX, tone)),
                    )
                    .child(div().text_size(px(M3_EYEBROW_PX)).font_weight(FontWeight::SEMIBOLD).text_color(tone.hsla()).child(title)),
            )
            .children(items)
    });
    div().row().flex_col().gap(px(SPACE_14_PX)).children(summary).children(sections).into_any_element()
}

impl StudioView {
    /// What's new: a row per recent release, the open one expanded under
    /// its row, and the full history on GitHub.
    pub(super) fn whats_new_card(&mut self, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let display = mandara_ui::fonts::fonts(cx).display.clone();
        let open = self.updates.whats_new.clone();
        let releases = self.updates.changelog.get_or_insert_with(|| changelog::recent(SHOWN));
        let mut rows = Vec::with_capacity(releases.len());
        for r in releases.iter() {
            let expanded = open.as_deref() == Some(r.version.as_str());
            let snap = super::fold::touch(cx, &format!("whatsnew/{}", r.version), expanded);
            let vc = snap.clamped();
            let version = r.version.clone();
            let released = !r.is_unreleased();
            let label = if released { mandara_ui::bidi::ltr_isolate(&r.version) } else { t("Not released yet").to_string() };
            let caption = match (&r.date, expanded) {
                (Some(d), true) => d.clone(),
                (Some(d), false) => format!("{d} · {}", changelog::plain(&r.summary)),
                (None, true) => String::new(),
                (None, false) => changelog::plain(&r.summary),
            };
            let chevron = div()
                .flex_none()
                .size(px(DIM_28_PX))
                .rounded_full()
                .bg(p.surface_container_high.mix(p.primary_container, vc).hsla())
                .row()
                .items_center()
                .justify_center()
                .child(
                    gpui::svg()
                        .path("icons/chevron-right.svg")
                        .size(px(ICON_14_PX))
                        .text_color(p.on_surface_variant.mix(p.primary, vc).hsla())
                        .with_transformation(gpui::Transformation::rotate(gpui::radians(super::fold::chevron_angle(snap.value)))),
                );
            let head = div()
                .w_full()
                .px(px(GROUP_ROW_PAD_X_PX))
                .py(px(GROUP_ROW_PAD_Y_PX))
                .row()
                .items_center()
                .gap(px(GROUP_ROW_GAP_PX))
                .child(grouped::tile("release-notes", expanded, p))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .row()
                        .flex_col()
                        .cross_start()
                        .gap(px(SPACE_3_PX))
                        .child(div().text_size(px(M3_EYEBROW_PX)).font_weight(FontWeight::SEMIBOLD).text_color(if expanded { p.primary } else { p.on_surface_variant }.hsla()).child(mandara_ui::bidi::paragraph(t("Mandara"))))
                        .child(
                            div()
                                .max_w_full()
                                .truncate()
                                .font_family(display.clone())
                                .text_size(px(TEXT_20_PX))
                                .font_weight(FontWeight::SEMIBOLD)
                                .font_features(mandara_ui::fonts::tabular_nums())
                                .text_color(p.on_surface.hsla())
                                .child(label),
                        )
                        .when(!caption.is_empty(), |el| el.child(div().w_full().truncate().text_start().text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(SharedString::from(caption)))),
                )
                .child(chevron);
            rows.push(
                div()
                    .id(SharedString::from(format!("whats-new-{}", r.version)))
                    .w_full()
                    .row()
                    .flex_col()
                    .child(
                        div()
                            .id(SharedString::from(format!("whats-new-head-{}", r.version)))
                            .cursor_pointer()
                            .hover(|s| s.bg(p.primary.with_alpha(ALPHA_5).hsla()))
                            .child(head)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.updates.whats_new = if this.updates.whats_new.as_deref() == Some(version.as_str()) { None } else { Some(version.clone()) };
                                cx.notify();
                            })),
                    )
                    .children(snap.shows().then(|| {
                        super::fold::wrap_body(
                            &snap,
                            div()
                                .px(px(GROUP_ROW_PAD_X_PX))
                                .pb(px(SPACE_16_PX))
                                .child(
                                    div()
                                        .rounded(px(SHAPE_LG_PX))
                                        .bg(p.surface_container_high.with_alpha(ALPHA_60).hsla())
                                        .p(px(SPACE_16_PX))
                                        .child(release_notes(r, p)),
                                )
                                .into_any_element(),
                        )
                    }).flatten())
                    .into_any_element(),
            );
        }
        if rows.is_empty() {
            rows.push(grouped::empty(t("Nothing here yet"), t("The latest releases in plain words. Run mandara changelog to see every release in a terminal."), p));
        }
        let history = div()
            .id("about-history")
            .flex_none()
            .h(px(DIM_40_PX))
            .px(px(SPACE_14_PX))
            .rounded_full()
            .row()
            .items_center()
            .gap(px(SPACE_6_PX))
            .cursor_pointer()
            .text_size(px(TEXT_12_5_PX))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.primary.hsla())
            .hover(|s| s.bg(p.primary.with_alpha(ALPHA_10).hsla()))
            .active(|s| s.rounded(px(SHAPE_SM_PX)))
            .child(t("Full history"))
            .child(icon("external", ICON_13_PX, p.primary))
            .on_click(|_, _, _| super::open_link(super::RELEASES_URL));
        let header = grouped::header(t("What's new"), Some(t("The latest releases in plain words. Run mandara changelog to see every release in a terminal.").into()), vec![history.into_any_element()], p);
        grouped::section(header, grouped::group(rows, true, p)).id("about-whats-new").into_any_element()
    }
}
