//! Studio → About: the app's product page. The brand over a soft accent
//! wash, an info strip of tonal stat tiles (plugins, commands, languages,
//! compositor), the update card, What's new, and grouped details, links and
//! support.
//!
//! M3E: the page is a detail screen. The hero is an identity block (brand,
//! display name, one-line pitch, quiet meta pills and the link group), the
//! info strip is a row of tonal stat tiles, the update card is the second
//! expressive moment, and the rest are calm grouped lists on tonal surfaces
//! separated by tone rather than hairlines.

use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, px};
use mandara_config::ShellConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_plugins::{PluginOrigin, PluginRegistry};
use mandara_theme::MandaraPalette;
use mandara_ui::bidi::Bidi as _;
use mandara_ui::components::surfaces::{CardSurface as _, Fill};
use mandara_ui::icons::icon;

use super::{HIDDEN_PLUGINS, ISSUES_URL, LICENSE, PLUGIN_GUIDE_URL, PROJECT_URL, RELEASES_URL, SUPPORT_URL, StudioView, grid, grouped, open_link};
use crate::tokens::*;

/// Direction of the hero's accent wash, degrees.
const WASH_ANGLE: f32 = 135.0;
/// The brand mark on the hero (smaller on a narrow page).
const BRAND_PX: f32 = 88.0;
const BRAND_SMALL_PX: f32 = 64.0;
/// The info strip's tiles: as many as fit at this width, widened to fill.
const INFO_GRID: CardGrid = CardGrid { min_w: 150.0, max_w: 1000.0, gap: SPACE_10_PX };
/// An info tile's value.
const INFO_VALUE_PX: f32 = 22.0;
/// The glyph seat on an info tile.
const INFO_SEAT_PX: f32 = DIM_30_PX;
/// The hero's quiet fact pills.
const META_H_PX: f32 = DIM_26_PX;

/// One tonal stat tile of the info strip: its glyph and label, the value as
/// the tile's one large figure (tabular, so it never jitters), and a caption
/// saying what it counts. At most one tile is `strong` (the accent tone).
fn stat_tile(glyph: &'static str, label: SharedString, value: SharedString, caption: SharedString, strong: bool, display: &SharedString, p: &MandaraPalette) -> AnyElement {
    let (bg, ink) = if strong { (p.primary_container, p.primary) } else { (p.surface_container_high, p.on_surface_variant) };
    div()
        .min_w(px(0.0))
        .flex_1()
        .rounded(px(SHAPE_LG_PX))
        .bg(bg.hsla())
        .p(px(SPACE_16_PX))
        .row()
        .flex_col()
        .cross_start()
        .gap(px(SPACE_4_PX))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(SPACE_8_PX))
                .child(
                    div()
                        .flex_none()
                        .size(px(INFO_SEAT_PX))
                        .rounded(px(SHAPE_SM_PX))
                        .bg(if strong { p.primary.with_alpha(ALPHA_12) } else { p.on_surface.with_alpha(ALPHA_6) }.hsla())
                        .row()
                        .items_center()
                        .justify_center()
                        .child(icon(glyph, ICON_15_PX, ink)),
                )
                .child(div().text_size(px(TEXT_11_PX)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).child(label)),
        )
        .child(
            div()
                .max_w_full()
                .truncate()
                .font_family(display.clone())
                .text_size(px(INFO_VALUE_PX))
                .font_weight(FontWeight::BOLD)
                .font_features(mandara_ui::fonts::tabular_nums())
                .text_color(if strong { p.primary } else { p.on_surface }.hsla())
                .child(value),
        )
        .child(div().text_size(px(TEXT_11_5_PX)).text_color(p.on_surface_variant.hsla()).child(caption))
        .into_any_element()
}

/// One quiet fact in the hero's meta line: a small glyph and a short fact.
fn meta(glyph: &'static str, text: impl Into<SharedString>, p: &MandaraPalette) -> AnyElement {
    div()
        .h(px(META_H_PX))
        .px(px(SPACE_10_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(SPACE_6_PX))
        .bg(p.on_surface.with_alpha(ALPHA_6).hsla())
        .text_size(px(TEXT_11_5_PX))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.on_surface_variant.hsla())
        .child(icon(glyph, ICON_13_PX, p.on_surface_variant))
        .child(text.into())
        .into_any_element()
}

impl StudioView {
    /// Show the installed build, update state and project links in one page.
    pub(super) fn about(&mut self, cfg: &ShellConfig, p: &MandaraPalette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let updates = self.updates_card(cfg, p, window, cx);
        let header_links = self.about_header_links(cfg, p, window, cx);
        let build = mandara_core::build_info(cx);
        let fonts = mandara_ui::fonts::fonts(cx);
        let display = fonts.display.clone();
        let column = self.page.column_w;
        let stack = self.stack_rows;
        let registry = cx.global::<PluginRegistry>();
        let commands = registry.commands.all().len();
        let first_party = registry.manifests().filter(|m| m.origin == PluginOrigin::Builtin && !HIDDEN_PLUGINS.contains(&m.id.as_str())).count();
        let compositor = mandara_compositor::detected().map(|k| format!("{k:?}")).unwrap_or_else(|| t("none").into());

        // Hero: the mark and the name over the accent wash, then the facts as
        // quiet meta pills instead of a run-on line, and the link group.
        let brand = if stack { BRAND_SMALL_PX } else { BRAND_PX };
        let facts = div()
            .row()
            .flex_wrap()
            .items_center()
            .max_w_full()
            .gap(px(SPACE_6_PX))
            .child(meta("package", tf("Version {version}", &[("version", &mandara_ui::bidi::ltr_isolate(&build.version))]), p))
            .child(meta("note", mandara_ui::bidi::ltr_isolate(LICENSE), p))
            .child(meta("cpu", t("100% Rust"), p));
        let hero = div()
            .relative()
            .clipped_card_surface(grouped::radius(), Fill(p.surface_container, None), Vec::new(), p)
            .child(div().absolute().inset_0().bg(mandara_core::oklab_gradient(WASH_ANGLE, p.accent_gradient_start.with_alpha(ALPHA_25), p.accent_gradient_end.with_alpha(ALPHA_5))))
            .child(
                div()
                    .relative()
                    .p(px(if stack { SPACE_20_PX } else { SPACE_28_PX }))
                    .row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(SPACE_24_PX))
                    .child(gpui::img(gpui::ImageSource::from(mandara_ui::plugin_art::brand_icon())).size(px(brand)).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(DIM_220_PX))
                            .row()
                            .flex_col()
                            .cross_start()
                            .gap(px(SPACE_8_PX))
                            .child(div().font_family(display.clone()).text_size(px(TEXT_26_PX)).font_weight(FontWeight::SEMIBOLD).child(t("Mandara Shell")))
                            .child(div().max_w(px(TEXT_MEASURE_PX)).text_size(px(TEXT_14_PX)).line_height(px(LEADING_21_PX)).text_color(p.on_surface.with_alpha(ALPHA_85).hsla()).child(mandara_ui::bidi::paragraph(t("A design-first Wayland desktop shell, written entirely in Rust."))))
                            .child(facts),
                    )
                    .child(header_links),
            );

        // The info strip: tonal stat tiles (one strong tone), no hairlines.
        let cells = [
            ("layers", t("Plugins"), first_party.to_string(), t("built in")),
            ("terminal", t("Commands"), commands.to_string(), t("documented")),
            ("translate", t("Languages"), mandara_i18n::Lang::ALL.len().to_string(), t("translated")),
            ("monitor", t("Compositor"), compositor, t("running")),
        ];
        let fit = grid::fit(column, INFO_GRID).balanced(cells.len());
        let tiles = cells.into_iter().enumerate().map(|(i, (glyph, label, value, caption))| {
            stat_tile(glyph, label.into(), value.into(), caption.into(), i == 0, &display, p)
        });
        let info = fit.render(tiles);

        let whats_new = self.whats_new_card(p, cx);

        // Details and links: grouped rows, side by side on a wide page.
        let mono = fonts.mono.clone();
        let theme = SharedString::from(&mandara_core::theme_entity(cx).read(cx).target().name);
        let details = grouped::group(
            vec![
                grouped::row(Some("package"), t("Build")).value(build.long.clone()).render(stack, mono.clone(), p),
                grouped::row(Some("droplet"), t("Theme")).trailing(div().text_color(p.on_surface_variant.hsla()).child(theme)).render(stack, mono.clone(), p),
                grouped::row(Some(if cfg.theme.mode.is_dark() { "moon" } else { "sun" }), t("Appearance")).trailing(div().text_color(p.on_surface_variant.hsla()).child(if cfg.theme.mode.is_dark() { t("Dark") } else { t("Light") })).render(stack, mono.clone(), p),
                grouped::row(Some("note"), t("Config")).value(mandara_config::paths::config_file().display().to_string()).render(stack, mono.clone(), p),
            ],
            true,
            p,
        );
        let link = |id: &'static str, glyph: &'static str, label: &'static str, caption: &'static str, url: &'static str| {
            div()
                .id(id)
                .role(gpui::Role::Link)
                .cursor_pointer()
                .rounded(px(SHAPE_LG_PX))
                .hover(|s| s.bg(p.primary.with_alpha(ALPHA_8).hsla()))
                .active(|s| s.rounded(px(SHAPE_MD_PX)).bg(p.primary.with_alpha(ALPHA_12).hsla()))
                .child(
                    grouped::row(Some(glyph), label)
                        .caption(caption)
                        .trailing(
                            div()
                                .flex_none()
                                .size(px(DIM_24_PX))
                                .rounded_full()
                                .bg(p.surface_container_high.hsla())
                                .row()
                                .items_center()
                                .justify_center()
                                .child(icon("external", ICON_12_PX, p.on_surface_variant)),
                        )
                        .render(false, mono.clone(), p),
                )
                .on_click(move |_, _, _| open_link(url))
                .into_any_element()
        };
        let links = grouped::group(
            vec![
                link("about-source", "github", t("Source code"), t("Read it, build it, fork it"), PROJECT_URL),
                link("about-issues", "alert", t("Report a problem"), t("Bugs and ideas on GitHub"), ISSUES_URL),
                link("about-plugins", "book", t("Plugin guide"), t("Write a plugin in Rust"), PLUGIN_GUIDE_URL),
                link("about-releases", "download", t("Releases"), t("Every version and its notes"), RELEASES_URL),
            ],
            true,
            p,
        );
        let details = grouped::section(grouped::header(t("This installation"), None, Vec::new(), p), details);
        let links = grouped::section(grouped::header(t("Project"), None, Vec::new(), p), links);
        let pair = if column >= TWO_COLUMNS_FROM_PX {
            div().row().cross_start().gap(px(BENTO_GAP_PX)).child(details.flex_1()).child(links.flex_1()).into_any_element()
        } else {
            div().row().flex_col().gap(px(GROUP_SECTION_GAP_PX)).child(details).child(links).into_any_element()
        };

        // Support: optional, friendly, never in the way — one warm quiet row.
        let coffee = super::compositor_page::button("about-support", "coffee", t("Buy me a coffee on Ko-fi"), false, p).on_click(|_, _, _| open_link(SUPPORT_URL));
        let support = grouped::group(
            vec![grouped::row(Some("heart"), t("Enjoying Mandara?"))
                .accent(true)
                .caption(t("Mandara is free and always will be. If it makes your desktop a little nicer and you'd like to say thanks, you can chip in toward the AI credits and developer time behind it. Completely optional: using it, sharing it and reporting bugs help just as much."))
                .wrap()
                .trailing(coffee)
                .render(stack || column < TWO_COLUMNS_FROM_PX, mono, p)],
            true,
            p,
        );

        div()
            .row()
            .flex_col()
            .gap(px(GROUP_SECTION_GAP_PX))
            .child(div().row().flex_col().gap(px(BENTO_GAP_PX)).child(hero).child(info).child(updates))
            .child(whats_new)
            .child(pair)
            .child(support)
            .into_any_element()
    }
}
