//! Studio → Themes → Icons: Dux Icons, the icon theme generated from your
//! palette, and the icon themes already installed.
//!
//! * **Dux Icons** - what it draws, the settings it is drawn with, and the
//!   actions: generate (and use it), apply it to your apps, or go back to
//!   your desktop's icons.
//! * **Your icons** - the theme in use, drawn from its own files.
//! * **Also installed** - themes from packages, your own folders or imports,
//!   with their own previews.
//!
//! The lists are read off the UI thread once per visit (and after every
//! install or removal); preview icons are found off the UI thread and
//! decoded at their drawn size, and leaving the tab drops them.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{AnyElement, App, ClickEvent, Context, FontWeight, Global, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, img, prelude::FluentBuilder as _, px};
use mandara_config::ShellConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk, tr};
use mandara_services::icons::dux::{self, DuxSettings};
use mandara_services::icons::{self, apply, install};
use mandara_theme::{Color, MandaraPalette};
use mandara_ui::bidi::Bidi as _;
use mandara_ui::icons::icon;
use mandara_ui::state::update_config;

use super::compositor_page::{badge, button, chip};
use super::plugin_gate::Gate;
use super::theme_galleries::{self as g, ImportKind};
use super::themes_page::section_head;
use super::{DUX_SETTINGS_PREFIX, ICON_SETTINGS_GROUP, StudioView, grid};
use crate::registry::{self, Section};
use crate::tokens::*;

/// Theme cards.
const ICON_GRID: CardGrid = CardGrid { min_w: 270.0, max_w: 400.0, gap: SPACE_16_PX };
/// A card's preview strip: its height and icon size.
const STRIP_H_PX: f32 = DIM_76_PX;
const STRIP_ICON_PX: f32 = DIM_30_PX;
/// Icons a card's strip shows (of [`icons::PREVIEW`]).
const STRIP_ICONS: usize = 6;
/// "Your icons": icon size.
const HERO_ICON_PX: f32 = DIM_44_PX;
/// Preview icons are looked up for this device size (sharp at 2×).
const LOOKUP_PX: u32 = 64;
/// How often the Icons tab looks for a rebuilt Dux theme: the shell writes it
/// in its own process, so the tab can only watch its build stamp.
const DUX_STAMP_CHECK: std::time::Duration = std::time::Duration::from_millis(500);

const GATE: Gate = Gate {
    will: &[
        tk("Draws your icon theme from your palette with Dux Icons: apps on Material tiles, folders and file types in your colors"),
        tk("Keeps it in step with your theme and settings, and points Mandara's launcher and dock at it"),
        tk("Can set it for GTK, Qt and KDE apps too, one setting at a time, and puts back what was there when you follow your desktop again"),
    ],
    wont: &[
        tk("Change your icons until you ask it to"),
        tk("Run any script that comes with a theme"),
        tk("Touch your settings while it is off"),
    ],
};

/// Mandara's own record of one installed theme.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ours {
    theme: String,
    verified: bool,
}

/// What the tab reads from disk, off the UI thread.
#[derive(Clone, Debug, Default)]
struct Lists {
    installed: Rc<[icons::Found]>,
    ours: Rc<[Ours]>,
    /// The theme Mandara made the desktop's, if any.
    applied: Option<String>,
    /// The desktop's own icon theme (GTK / KDE settings).
    desktop: Option<String>,
}

#[derive(Default)]
struct IconStudio {
    lists: Option<Lists>,
    loading_lists: bool,
    /// Bumped by refreshes, so a late read never replaces a newer one.
    generation: u64,
    /// Preview files per theme ([`icons::PREVIEW`] order).
    previews: HashMap<String, Rc<[Option<PathBuf>]>>,
    loading: HashSet<String>,
    /// Icons drawn (file → device edges): their bitmaps go on release.
    drawn: HashMap<PathBuf, Vec<u32>>,
    /// The Dux build stamp the previews were drawn from, and when it was
    /// last read.
    dux_stamp: Option<String>,
    dux_checked: Option<std::time::Instant>,
    /// The last action's outcome (an error, or files left as you changed them).
    note: Option<(String, bool)>,
}
impl Global for IconStudio {}

fn st(cx: &mut App) -> &mut IconStudio {
    cx.default_global::<IconStudio>()
}

/// Drops what the tab read and drew (on leaving it or Themes).
pub(super) fn release(cx: &mut App) {
    let s = st(cx);
    s.lists = None;
    s.previews = HashMap::new();
    s.loading.clear();
    s.generation += 1;
    let drawn = std::mem::take(&mut s.drawn);
    for (path, edges) in drawn {
        for edge in edges {
            mandara_ui::icon_raster::forget_cached_edge(&path, edge, cx);
        }
    }
}

impl StudioView {
    /// The lists, read off the UI thread on first use (`None` until ready).
    fn icon_lists(cx: &mut Context<Self>) -> Option<Lists> {
        if let Some(l) = &st(cx).lists {
            return Some(l.clone());
        }
        if std::mem::replace(&mut st(cx).loading_lists, true) {
            return None;
        }
        let generation = st(cx).generation;
        super::form::job(
            cx,
            || {
                let roots = mandara_config::input::icon_dirs();
                let installed = icons::installed_themes(&roots);
                let ours = install::installed(&install::Env::current()).into_iter().map(|i| Ours { theme: i.theme, verified: i.verified }).collect::<Vec<_>>();
                Ok::<_, String>((installed, ours, apply::applied(&apply::ApplyEnv::current()), mandara_ui::icon_theme::desktop_icon_theme()))
            },
            move |_, result, cx| {
                let s = st(cx);
                s.loading_lists = false;
                if s.generation != generation {
                    return;
                }
                if let Ok((installed, ours, applied, desktop)) = result {
                    s.lists = Some(Lists { installed: installed.into(), ours: ours.into(), applied, desktop });
                }
            },
        );
        None
    }

    pub(super) fn icons_refresh(cx: &mut App) {
        {
            let s = st(cx);
            s.lists = None;
            s.loading_lists = false;
            s.dux_checked = None;
            s.generation += 1;
            s.previews.clear();
            s.drawn.clear();
        }
        // Icons can't be cached across changes: the lookup and the files
        // may both change.
        mandara_ui::icon_raster::forget_all(cx);
        mandara_ui::icon_theme::set_theme_override(mandara_ui::dux_icons::effective_icon_theme(mandara_ui::state::config(cx).read(cx).get()));
        mandara_ui::icon_theme::refresh();
    }

    /// Drops the previews and their bitmaps when Dux rebuilt the theme under
    /// them: the shell does it in its own process, so the tab watches the
    /// build stamp instead of being told.
    fn icons_follow_dux_build(cx: &mut App) {
        {
            let s = st(cx);
            if s.dux_checked.is_some_and(|at| at.elapsed() < DUX_STAMP_CHECK) {
                return;
            }
            let first = s.dux_checked.is_none();
            s.dux_checked = Some(std::time::Instant::now());
            let stamp = dux::theme_dir().and_then(|dir| dux::build_stamp(&dir));
            if first {
                s.dux_stamp = stamp;
                return;
            }
            if stamp == s.dux_stamp {
                return;
            }
            s.dux_stamp = stamp;
            s.previews.clear();
            s.drawn.clear();
            s.generation += 1;
        }
        mandara_ui::icon_raster::forget_all(cx);
    }

    /// The preview files of installed theme `name`, found off the UI thread
    /// on first use (`None` until ready).
    fn icon_previews(name: &str, cx: &mut Context<Self>) -> Option<Rc<[Option<PathBuf>]>> {
        if let Some(p) = st(cx).previews.get(name) {
            return Some(p.clone());
        }
        if !st(cx).loading.insert(name.to_string()) {
            return None;
        }
        let theme = name.to_string();
        let task = cx.background_executor().spawn(async move { icons::preview_paths(&theme, LOOKUP_PX, &mandara_config::input::icon_dirs()) });
        let key = name.to_string();
        cx.spawn(async move |this, cx| {
            let paths = task.await;
            let _ = this.update(cx, |_, cx| {
                // Left since: the late result stays out.
                if st(cx).loading.remove(&key) {
                    st(cx).previews.insert(key, paths.into());
                    cx.notify();
                }
            });
        })
        .detach();
        None
    }

    /// `count` preview icons of `name` at `size`, drawn at their size.
    fn icon_row(&mut self, name: &str, count: usize, size: f32, labels: bool, p: &MandaraPalette, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let Some(paths) = Self::icon_previews(name, cx) else {
            return div().row().items_center().justify_center().child(div().text_size(px(TEXT_11_5_PX)).text_color(p.on_surface_variant.hsla()).child(t("Loading preview…")));
        };
        let edge = mandara_ui::icon_raster::edge_for(size, window.scale_factor());
        let mut cells = Vec::with_capacity(count);
        for (i, (label, _)) in icons::PREVIEW.iter().enumerate().take(count) {
            // A theme without this icon shows nothing for it: empty dots
            // read as broken icons.
            let Some(path) = paths.get(i).and_then(|p| p.as_deref()) else { continue };
            // Recorded once per file and size (no allocation on later frames).
            let drawn = &mut st(cx).drawn;
            match drawn.get_mut(path) {
                Some(edges) if edges.contains(&edge) => {}
                Some(edges) => edges.push(edge),
                None => {
                    drawn.insert(path.to_path_buf(), vec![edge]);
                }
            }
            let art = img(mandara_ui::icon_raster::source(path, size)).size(px(size)).flex_none().into_any_element();
            let cell = div()
                .id(SharedString::from(format!("icon-{name}-{i}")))
                .row()
                .flex_col()
                .items_center()
                .gap(px(SPACE_4_PX))
                .child(div().size(px(size)).row().items_center().justify_center().child(art))
                .when(labels, |el| el.child(div().text_size(px(TEXT_10_5_PX)).text_color(p.on_surface_variant.hsla()).truncate().child(tr(label))))
                .when(!labels, |el| el.tooltip(super::compositor_page::tip(tr(label), p)));
            cells.push(cell);
        }
        if cells.is_empty() {
            return div().row().items_center().justify_center().child(div().text_size(px(TEXT_11_5_PX)).text_color(p.on_surface_variant.hsla()).child(t("No preview")));
        }
        div().row().items_center().justify_around().px(px(SPACE_8_PX)).children(cells)
    }

    /// Makes `theme` the icon theme of Mandara and the desktop (`None`: back
    /// to the desktop's own).
    fn icons_apply(&mut self, theme: Option<String>, cx: &mut Context<Self>) {
        let next = theme.clone();
        update_config(cx, move |c| {
            // Dux overrides the icon theme while it is on: picking another
            // theme (or following the desktop) turns it off.
            if next.as_deref() != Some(dux::THEME_NAME) {
                c.appearance.dux_icons.enabled = false;
            }
            c.appearance.icon_theme = next;
        });
        st(cx).note = None;
        super::form::job(
            cx,
            move || {
                let env = apply::ApplyEnv::current();
                match &theme {
                    Some(name) => apply::apply(name, &env, &apply::GsettingsCommand),
                    None => apply::restore(&env, &apply::GsettingsCommand),
                }
            },
            |_, result, cx| {
                st(cx).note = match result {
                    Ok(r) if !r.kept.is_empty() => Some((tf("You changed {files} since Mandara did, so they stay as you set them.", &[("files", &r.kept.join(", "))]), false)),
                    Ok(_) => None,
                    Err(e) => Some((e, true)),
                };
                Self::icons_refresh(cx);
            },
        );
        cx.notify();
    }

    /// Generates the Dux theme from the palette (and turns it on).
    fn icons_dux_generate(&mut self, palette: MandaraPalette, settings: DuxSettings, cx: &mut Context<Self>) {
        update_config(cx, |c| {
            c.appearance.dux_icons.enabled = true;
            c.appearance.icon_theme = Some(dux::THEME_NAME.to_string());
        });
        st(cx).note = None;
        super::form::job(
            cx,
            move || dux::generate(&palette, &settings).map(|_| ()),
            |_, result, cx| {
                st(cx).note = result.err().map(|err| (err, true));
                Self::icons_refresh(cx);
            },
        );
        cx.notify();
    }

    /// Sets the generated theme for GTK, Qt and KDE apps too.
    fn icons_dux_apply(&mut self, cx: &mut Context<Self>) {
        st(cx).note = None;
        super::form::job(
            cx,
            || {
                let env = apply::ApplyEnv::current();
                apply::apply(dux::THEME_NAME, &env, &apply::GsettingsCommand)
            },
            |_, result, cx| {
                st(cx).note = match result {
                    Ok(r) if !r.kept.is_empty() => Some((tf("You changed {files} since Mandara did, so they stay as you set them.", &[("files", &r.kept.join(", "))]), false)),
                    Ok(_) => None,
                    Err(e) => Some((e, true)),
                };
                Self::icons_refresh(cx);
            },
        );
        cx.notify();
    }

    /// Back to the desktop's icons: Dux off, no Mandara override, the
    /// desktop's settings restored.
    fn icons_follow_desktop(&mut self, cx: &mut Context<Self>) {
        update_config(cx, |c| {
            c.appearance.dux_icons.enabled = false;
            c.appearance.icon_theme = None;
        });
        self.icons_apply(None, cx);
    }

    /// The Icons tab of the Themes page.
    pub(super) fn icons_section(&mut self, cfg: &ShellConfig, p: &MandaraPalette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // Icon themes are an opt-in plugin: off, the tab offers it and
        // nothing here reads or writes icon settings.
        if !cfg.icons_enabled() {
            return self.plugin_gate(mandara_ui::plugins::icon_themes::ID, &GATE, p, window, cx);
        }
        Self::icons_follow_dux_build(cx);
        g::step_lifts(cfg, window, cx);
        let display = mandara_ui::fonts::fonts(cx).display.clone();
        let lists = Self::icon_lists(cx).unwrap_or_default();
        let follow = chip("icons-follow-desktop", t("Follow your desktop"), cfg.appearance.icon_theme.is_none() && !cfg.appearance.dux_icons.enabled, p)
            .tab_index(0)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.icons_follow_desktop(cx)))
            .into_any_element();
        let head = section_head(
            t("Icons"),
            t("Dux Icons draws your icon theme from your palette: apps on Material tiles, folders and file types in your colors. It follows your theme live, and the launcher and dock with it."),
            vec![follow],
            display,
            p,
        );
        let dux = self.icons_dux(cfg, &lists, p, window, cx);
        // The Dux card previews the theme when it is in use; another theme
        // keeps its own card.
        let yours = (!dux_in_use(cfg, &lists)).then(|| self.icons_yours(cfg, &lists, p, window, cx));
        let settings = self.rows(registry::in_section(Section::Themes).filter(|s| s.group == ICON_SETTINGS_GROUP || s.path.starts_with(DUX_SETTINGS_PREFIX)), cfg, p, cx);
        let import = self.import_panel(ImportKind::Icons, p, cx);
        let others = self.icons_others(&lists, p, window, cx);
        div().row().flex_col().gap(px(SPACE_16_PX)).child(head).child(dux).children(yours).child(settings).child(import).children(others).into_any_element()
    }

    /// The Dux Icons card: what it looks like when in use, what it draws
    /// with, and what it can do.
    fn icons_dux(&mut self, cfg: &ShellConfig, lists: &Lists, p: &MandaraPalette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let fonts = mandara_ui::fonts::fonts(cx);
        let dux_cfg = cfg.appearance.dux_icons.clone();
        let settings = mandara_ui::dux_icons::settings(cfg);
        let on = dux_cfg.enabled;
        let own = mandara_ui::dux_icons::effective_icon_theme(cfg);
        let shown = own.clone().or_else(|| lists.desktop.clone());
        let dux_shown = shown.as_deref() == Some(dux::THEME_NAME);
        let desktop_follows = shown.is_some() && lists.applied == shown;
        let palette = p.clone();
        let settings_for_button = settings.clone();
        let primary_label = if on { t("Regenerate") } else { t("Use Dux icons") };
        let primary = button("dux-generate", "refresh", primary_label, !on, p)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.icons_dux_generate(palette.clone(), settings_for_button.clone(), cx)));
        let apply = on.then(|| {
            button("dux-apply", "check", t("Apply to my apps"), false, p)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.icons_dux_apply(cx)))
                .into_any_element()
        });
        let summary = div()
            .row()
            .flex_wrap()
            .gap(px(SPACE_6_PX))
            .child(badge(tf("Shape: {shape}", &[("shape", &cap(&dux_cfg.shape))]), p.secondary))
            .child(badge(tf("Apps: {style}", &[("style", &cap(&dux_cfg.app_style))]), p.on_surface_variant))
            .child(badge(tf("Files: {style}", &[("style", &cap(&dux_cfg.files_style))]), p.on_surface_variant))
            .when(dux_cfg.gradient || dux_cfg.highlight || dux_cfg.shadow, |el| el.child(badge(t("Finishes"), p.tertiary)));
        let preview = dux_shown.then(|| {
            div()
                .py(px(SPACE_8_PX))
                .child(self.icon_row(dux::THEME_NAME, icons::PREVIEW.len(), HERO_ICON_PX, true, p, window, cx))
                .into_any_element()
        });
        let status = dux_shown.then(|| {
            div()
                .text_size(px(TEXT_11_5_PX))
                .line_height(px(LEADING_16_PX))
                .text_color(p.on_surface_variant.hsla())
                .child(mandara_ui::bidi::paragraph(icons_status(&own, desktop_follows)))
                .into_any_element()
        });
        let note = st(cx).note.clone();
        div()
            .rounded(px(RADIUS_22_PX))
            .bg(p.surface_container.mix(p.primary, ALPHA_10).hsla())
            .shadow(mandara_core::glass_rim(p.specular_rim_light, p.specular_rim_shadow))
            .p(px(SPACE_16_PX))
            .row()
            .flex_col()
            .gap(px(SPACE_12_PX))
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_10_PX))
                    .child(icon("image", ICON_22_PX, p.primary))
                    .child(div().flex_1().min_w(px(0.0)).row().flex_col().gap(px(SPACE_3_PX)).child(div().truncate().font_family(fonts.display.clone()).text_size(px(TEXT_20_PX)).font_weight(FontWeight::SEMIBOLD).child(t("Dux Icons")))
                        .child(div().text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).child(t("Your icon theme, drawn from your colors"))))
                    .when(on, |el| el.child(badge(t("In use"), p.success_emerald))),
            )
            .child(summary)
            .children(preview)
            .children(status)
            .child(div().row().items_center().gap(px(SPACE_6_PX)).child(primary).children(apply))
            .children(note.map(|(n, error)| div().text_size(px(TEXT_11_5_PX)).line_height(px(LEADING_16_PX)).text_color(if error { p.urgent_coral.hsla() } else { p.warning_amber.hsla() }).child(mandara_ui::bidi::paragraph(n))))
            .into_any_element()
    }

    /// "Your icons": the theme in use when it isn't Dux's, drawn large, and
    /// where it applies.
    fn icons_yours(&mut self, cfg: &ShellConfig, lists: &Lists, p: &MandaraPalette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let fonts = mandara_ui::fonts::fonts(cx);
        let own = mandara_ui::dux_icons::effective_icon_theme(cfg);
        let shown = own.clone().or_else(|| lists.desktop.clone());
        let title = match (&own, &shown) {
            (Some(name), _) => name.clone(),
            (None, Some(name)) => tf("Your desktop's: {theme}", &[("theme", name)]),
            (None, None) => t("Your desktop's icons").to_string(),
        };
        let row = match &shown {
            Some(name) => self.icon_row(name, icons::PREVIEW.len(), HERO_ICON_PX, true, p, window, cx).into_any_element(),
            None => div().text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).child(t("No icon theme is set; apps use their fallback icons.")).into_any_element(),
        };
        let desktop_follows = shown.is_some() && lists.applied == shown;
        let status = icons_status(&own, desktop_follows);
        div()
            .rounded(px(RADIUS_22_PX))
            .bg(p.surface_container.hsla())
            .shadow(mandara_core::glass_rim(p.specular_rim_light, p.specular_rim_shadow))
            .p(px(SPACE_16_PX))
            .row()
            .flex_col()
            .gap(px(SPACE_14_PX))
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_10_PX))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .row()
                            .flex_col()
                            .gap(px(SPACE_3_PX))
                            .child(div().text_size(px(TEXT_12_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary.hsla()).child(t("Your icons")))
                            .child(div().truncate().font_family(fonts.display.clone()).text_size(px(TEXT_20_PX)).font_weight(FontWeight::SEMIBOLD).child(title)),
                    )
                    .when(desktop_follows, |el| el.child(badge(t("Desktop follows"), p.success_emerald))),
            )
            .child(div().py(px(SPACE_8_PX)).child(row))
            .child(div().text_size(px(TEXT_11_5_PX)).line_height(px(LEADING_16_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(status)))
            .into_any_element()
    }

    /// Installed themes outside the generated one (packages, your own
    /// folders, imports).
    fn icons_others(&mut self, lists: &Lists, p: &MandaraPalette, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let others: Vec<icons::Found> = lists.installed.iter().filter(|f| f.name != dux::THEME_NAME).cloned().collect();
        if others.is_empty() {
            return None;
        }
        let display = mandara_ui::fonts::fonts(cx).display.clone();
        let fit = grid::fit(self.page.column_w, ICON_GRID);
        let mut cards = Vec::with_capacity(others.len());
        for found in others {
            let name = found.name.clone();
            let card_id = SharedString::from(format!("icons-other-{name}"));
            let amount = g::lift(&card_id, cx);
            let strip_inner = self.icon_row(&name, STRIP_ICONS, STRIP_ICON_PX, false, p, window, cx);
            let dark = name.to_lowercase().contains("dark");
            let strip = div().h(px(STRIP_H_PX)).rounded(px(RADIUS_16_PX)).bg(strip_bg(p, dark)).overflow_hidden().child(strip_inner.size_full());
            let mine = lists.ours.iter().find(|o| o.theme == name).map(|o| o.verified);
            let origin = match mine {
                Some(false) => g::tag(t("Imported · unverified"), p.warning_amber),
                Some(true) => g::tag(t("Installed by Mandara"), p.primary),
                None => g::tag(t("From a package or your folders"), p.on_surface_variant),
            };
            let apply_name = name.clone();
            let action = button(SharedString::from(format!("icons-other-act-{name}")), "check", t("Use"), true, p)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.icons_apply(Some(apply_name.clone()), cx)));
            let subtitle = (found.title != name).then(|| div().truncate().text_size(px(TEXT_11_5_PX)).text_color(p.on_surface_variant.hsla()).child(found.title.clone()));
            let hover_id = card_id.clone();
            cards.push(
                g::lift_frame(&card_id)
                    .on_hover(cx.listener(move |_, h: &bool, _, cx| {
                        g::set_hover(hover_id.clone(), *h, cx);
                        cx.notify();
                    }))
                    .child(
                        g::glass_card(card_id, p.secondary, amount, p)
                            .flex_1()
                            .p(px(SPACE_8_PX))
                            .row()
                            .flex_col()
                            .gap(px(SPACE_10_PX))
                            .child(strip)
                            .child(div().px(px(SPACE_6_PX)).row().flex_col().gap(px(SPACE_6_PX)).child(div().truncate().text_start().font_family(display.clone()).text_size(px(TEXT_15_PX)).font_weight(FontWeight::SEMIBOLD).child(name.clone())).children(subtitle).child(div().row().child(origin)))
                            .child(div().px(px(SPACE_4_PX)).pb(px(SPACE_4_PX)).row().items_center().gap(px(SPACE_6_PX)).child(action)),
                    )
                    .into_any_element(),
            );
        }
        Some(
            div()
                .row()
                .flex_col()
                .gap(px(SPACE_10_PX))
                .child(div().px(px(SPACE_4_PX)).text_size(px(TEXT_12_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary.hsla()).child(t("Also installed")))
                .child(fit.render(cards))
                .into_any_element(),
        )
    }
}

/// Whether the theme in use is the generated Dux one.
fn dux_in_use(cfg: &ShellConfig, lists: &Lists) -> bool {
    mandara_ui::dux_icons::effective_icon_theme(cfg).or_else(|| lists.desktop.clone()).as_deref() == Some(dux::THEME_NAME)
}

/// Where the icon theme in use applies: Mandara, and the desktop's apps.
fn icons_status(own: &Option<String>, desktop_follows: bool) -> &'static str {
    match (own.is_some(), desktop_follows) {
        (true, true) => t("Mandara's launcher, dock and tray use it, and GTK, Qt and KDE apps follow (apps already open may need a restart)."),
        (true, false) => t("Mandara's launcher, dock and tray use it."),
        (false, _) => t("Mandara and your apps follow your desktop's icon theme."),
    }
}

/// A generated status name, capitalised for a badge.
fn cap(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().chain(chars).collect(),
    }
}

/// The strip backdrop for a theme: dark variants on a dark strip, light ones
/// on a light one, as they are meant to be seen.
fn strip_bg(p: &MandaraPalette, dark: bool) -> gpui::Background {
    let base = if dark { p.surface_dim.mix(Color::from_rgba8(0, 0, 0, u8::MAX), 0.35) } else { p.surface_container_high.mix(Color::from_rgba8(u8::MAX, u8::MAX, u8::MAX, u8::MAX), 0.35) };
    base.hsla().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_capitalise() {
        assert_eq!(cap("squircle"), "Squircle");
        assert_eq!(cap("color"), "Color");
        assert_eq!(cap(""), "");
    }

    #[test]
    fn strips_follow_the_tone() {
        let palette = mandara_theme::engine::default_palette(true);
        assert_ne!(format!("{:?}", strip_bg(&palette, true)), format!("{:?}", strip_bg(&palette, false)));
        assert!(STRIP_ICONS <= icons::PREVIEW.len());
        assert!(GATE.will.len() >= 2 && !GATE.wont.is_empty());
    }
}
