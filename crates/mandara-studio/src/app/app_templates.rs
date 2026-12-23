//! Imported app templates and the user's own template document.

mod native;
mod review;
mod layout;

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight, IntoElement,
    ParentElement, SharedString, InteractiveElement as _, StatefulInteractiveElement as _, Styled, Task,
    Window, div, prelude::FluentBuilder as _, px,
};
use mandara_config::ShellConfig;
use mandara_config::app_themes::{CatalogKind, CatalogSource, TemplateFolder, TemplateFolderKind};
use mandara_core::ToGpui as _;
use mandara_i18n::{t, tf, tk, tr};
use mandara_services::app_themes::{catalog::Entry, folders, jobs, paths::Locations};
use mandara_theme::{Color, MandaraPalette, templates::custom::CustomColor};
use mandara_ui::bidi::Bidi as _;
use mandara_ui::icons::icon;
use mandara_ui::state::update_config;

use super::{StudioView, form};
use crate::{text_field::TextField, tokens::*};

fn button(id: impl Into<SharedString>, icon: &'static str, label: impl Into<SharedString>, filled: bool, p: &MandaraPalette) -> gpui::Stateful<gpui::Div> {
    let focus = if filled { p.on_primary } else { p.primary }.hsla();
    super::compositor_page::button(id, icon, label, filled, p)
        .focusable()
        .tab_index(0)
        .border_2()
        .border_color(gpui::transparent_black())
        .focus_visible(move |style| style.border_color(focus))
}

/// A setting rendered with Studio's shared switch, as in Settings: a label in
/// reading order followed by the small toggle, never a filled action button.
fn switch(id: impl Into<SharedString>, label: impl Into<SharedString>, on: bool, p: &MandaraPalette) -> gpui::Stateful<gpui::Div> {
    let focus = p.primary.hsla();
    layout::controls_row()
        .id(id.into())
        .cursor_pointer()
        .focusable()
        .tab_index(0)
        .rounded(px(RADIUS_10_PX))
        .border_2()
        .border_color(gpui::transparent_black())
        .focus_visible(move |style| style.border_color(focus))
        .items_center()
        .child(div().text_size(px(TEXT_12_PX)).child(Into::<SharedString>::into(label)))
        .child(crate::app::expressive::switch(on, p))
}

struct Job {
    cancel: Arc<AtomicBool>,
    _task: Task<()>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

#[derive(Clone)]
struct Row {
    entry: Entry,
    search: String,
}

impl Row {
    fn new(entry: Entry) -> Self {
        let aliases = entry.aliases.join(" ");
        let search = format!("{} {} {} {} {aliases}", entry.name, entry.id, entry.source, entry.category).to_lowercase();
        Self { entry, search }
    }
}

/// Keep catalog cards aligned with Studio's compact app tiles.
const TEMPLATE_CARD_MIN_PX: f32 = 200.0;
const TEMPLATE_CARD_MAX_PX: f32 = 320.0;

/// The category a catalog row belongs to, with a label for uncategorized
/// templates that need no translation of their own.
fn category_key(entry: &Entry) -> String {
    let category = entry.category.trim();
    if category.is_empty() { t("Other").to_string() } else { category.to_string() }
}

fn category_label(category: &str) -> SharedString {
    let mut chars = category.chars();
    match chars.next() {
        Some(first) => SharedString::from(format!("{}{}", first.to_uppercase(), chars.as_str())),
        None => t("All").into(),
    }
}

fn normalized_id(value: &str) -> String {
    value.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect()
}

/// A catalog entry already provided by a disabled user template has no remote
/// files to install; opening it there is the only sensible action. An enabled
/// catalog entry keeps its own disable and update controls.
fn has_local_template(cfg: &ShellConfig, entry: &Entry) -> bool {
    if cfg.integrations.app_themes.enabled.contains(&entry.qualified_id()) {
        return false;
    }
    let id = normalized_id(&entry.id);
    let name = normalized_id(&entry.name);
    cfg.integrations.app_themes.user.keys().any(|key| {
        let local = normalized_id(key);
        local == id || local == name
    })
}

/// The four views of the Templates page. They share one toolbar, so a
/// document is never hidden below a long catalog.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
enum TemplatesPanel {
    #[default]
    Native,
    Catalog,
    Own,
    Sources,
}

impl TemplatesPanel {
    const ALL: [TemplatesPanel; 4] = [TemplatesPanel::Native, TemplatesPanel::Catalog, TemplatesPanel::Own, TemplatesPanel::Sources];

    fn slug(self) -> &'static str {
        match self {
            TemplatesPanel::Catalog => "catalog",
            TemplatesPanel::Native => "native",
            TemplatesPanel::Own => "own",
            TemplatesPanel::Sources => "sources",
        }
    }

    /// Translation key; [`PageTab::label`] translates it at display time.
    fn title(self) -> &'static str {
        match self {
            TemplatesPanel::Catalog => tk("Browse app templates"),
            TemplatesPanel::Native => tk("Mandara apps"),
            TemplatesPanel::Own => tk("Your templates"),
            TemplatesPanel::Sources => tk("Template sources"),
        }
    }
}

impl super::page_tabs::PageTab for TemplatesPanel {
    fn slug(self) -> &'static str {
        TemplatesPanel::slug(self)
    }
    fn label(self) -> String {
        tr(self.title())
    }
    fn icon(self) -> &'static str {
        match self {
            TemplatesPanel::Catalog => "grid",
            TemplatesPanel::Native => "window",
            TemplatesPanel::Own => "note",
            TemplatesPanel::Sources => "globe",
        }
    }
}

/// The catalog source form open below its card; `target` is `None` for a
/// new one.
#[derive(Clone)]
struct SourceEdit {
    target: Option<String>,
    kind: CatalogKind,
}

/// The template folder form open below the folder list.
#[derive(Clone)]
struct FolderEdit {
    target: Option<String>,
    kind: TemplateFolderKind,
    enabled: bool,
    auto_update: bool,
}

#[derive(Default)]
pub(super) struct Templates {
    panel: TemplatesPanel,
    rows: Arc<[Row]>,
    terms: Vec<String>,
    search: Option<Entity<TextField>>,
    job: Option<Job>,
    busy: bool,
    /// The template being switched on: its switch reads on at once and the
    /// card says what is happening, so a download never looks like a revert.
    pending: Option<String>,
    error: Option<String>,
    review: Option<review::Pending>,
    review_focus: Option<FocusHandle>,
    category: Option<String>,
    loaded: bool,
    source_edit: Option<SourceEdit>,
    folder_edit: Option<FolderEdit>,
}

fn matches(row: &Row, terms: &[String]) -> bool {
    terms.iter().all(|term| row.search.contains(term))
}

impl StudioView {
    /// Entering the Templates page opens the catalog straight away, so there
    /// is no browse step left to discover.
    pub(super) fn enter_templates(&mut self, cx: &mut Context<Self>) {
        if !self.app_templates.loaded {
            self.load_app_templates(false, cx);
        }
        cx.notify();
    }

    fn set_template_panel(
        &mut self,
        panel: TemplatesPanel,
        _how: super::page_tabs::TabActivation,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.app_templates.panel != panel {
            if panel == TemplatesPanel::Catalog && !self.app_templates.loaded && !self.app_templates.busy {
                self.load_app_templates(false, cx);
            }
            self.app_templates.panel = panel;
        }
        cx.notify();
    }

    /// The page's four views as Studio's underlined page tabs (same bar as
    /// Themes, Desktop and Login screen).
    fn template_panel_bar(&mut self, current: TemplatesPanel, p: &MandaraPalette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        super::page_tabs::bar(
            "templates-tabs",
            &TemplatesPanel::ALL,
            current,
            p,
            |view, panel, how, window, cx| view.set_template_panel(panel, how, window, cx),
            window,
            cx,
        )
    }

    /// Category filters keep a large catalog to one short list: Material
    /// filter chips that wrap, each only as wide as its name.
    fn template_category_bar(&self, rows: &[Row], p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let mut categories: BTreeSet<String> = BTreeSet::new();
        for row in rows {
            categories.insert(category_key(&row.entry));
        }
        let view = cx.entity().downgrade();
        let all = super::compositor_page::chip("app-template-category-all", t("All"), self.app_templates.category.is_none(), p).on_click({
            let view = view.clone();
            move |_, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.app_templates.category = None;
                    cx.notify();
                });
            }
        });
        let mut bar = div().row().flex_wrap().items_center().gap(px(SPACE_6_PX)).child(all);
        for category in categories {
            let active = self.app_templates.category.as_deref() == Some(category.as_str());
            let id = SharedString::from(format!("app-template-category-{category}"));
            let label = category_label(&category);
            let selected = category.clone();
            let view = view.clone();
            bar = bar.child(super::compositor_page::chip(id, label, active, p).on_click(move |_, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.app_templates.category = Some(selected.clone());
                    cx.notify();
                });
            }));
        }
        bar.into_any_element()
    }

    pub(super) fn app_templates(
        &mut self,
        cfg: &ShellConfig,
        p: &MandaraPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let panel = self.app_templates.panel;
        let tabs = self.template_panel_bar(panel, p, window, cx);
        let mut content = div().flex().flex_col().gap(px(SPACE_12_PX));
        content = content.child(
            layout::controls_row()
                .items_center()
                .child(
                    switch(
                        "app-templates-hooks",
                        t("Run template setup commands"),
                        cfg.integrations.app_themes.run_hooks,
                        p,
                    )
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                        update_config(cx, |config| {
                            config.integrations.app_themes.run_hooks =
                                !config.integrations.app_themes.run_hooks
                        });
                    })),
                )
                .child(div().flex_1())
                .child(
                    super::compositor_page::chip("app-templates-apply", t("Apply app themes now"), false, p)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        if this.app_templates.busy {
                            return;
                        }
                        let palette = mandara_core::theme_entity(cx).read(cx).target().clone();
                        let report = mandara_ui::state::export_app_themes_report(palette, cx);
                        let cancel = Arc::new(AtomicBool::new(false));
                        let token = cancel.clone();
                        this.app_templates.busy = true;
                        let task = cx.spawn(async move |view, cx| {
                            let report = report.await;
                            let _ = view.update(cx, |this, cx| {
                                if token.load(Ordering::Acquire) {
                                    return;
                                }
                                this.app_templates.error = (!report.errors.is_empty()).then(|| {
                                    report
                                        .errors
                                        .iter()
                                        .map(|(id, error)| format!("{id}: {error}"))
                                        .collect::<Vec<_>>()
                                        .join("\n")
                                });
                                this.app_templates.busy = false;
                                cx.notify();
                            });
                        });
                        this.app_templates.job = Some(Job {
                            cancel,
                            _task: task,
                        });
                        cx.notify();
                    })),
                ),
        );
        let status = mandara_ui::state::app_theme_status(cx);
        let automatic_error = (!status.errors.is_empty()).then(|| {
            status
                .errors
                .iter()
                .map(|(id, error)| format!("{id}: {error}"))
                .collect::<Vec<_>>()
                .join("\n")
        });
        if let Some(error) = self
            .app_templates
            .error
            .as_ref()
            .or(automatic_error.as_ref())
        {
            content = content.child(
                div()
                    .text_size(px(TEXT_12_PX))
                    .text_color(p.urgent_coral.hsla())
                    .child(error.clone()),
            );
        }
        match panel {
            TemplatesPanel::Catalog => {
                if !self.app_templates.loaded && !self.app_templates.busy {
                    self.load_app_templates(false, cx);
                }
                if self.app_templates.search.is_none() {
                    let view = cx.entity().downgrade();
                    self.app_templates.search = Some(cx.new(|cx| {
                        TextField::new(
                            String::new(),
                            t("Search app templates"),
                            true,
                            Rc::new(move |query, _, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.app_templates.terms =
                                        query.split_whitespace().map(str::to_lowercase).collect();
                                    cx.notify();
                                });
                            }),
                            cx,
                        )
                    }));
                }
                content = content.child(
                    layout::controls_row()
                        .child(
                            div()
                                .flex_1()
                                .child(self.app_templates.search.as_ref().unwrap().clone()),
                        )
                        .child(
                            div()
                                .id("app-templates-refresh")
                                .size(px(DIM_40_PX))
                                .flex_none()
                                .rounded_full()
                                .row()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .bg(p.surface_container_high.hsla())
                                .hover(|s| s.bg(p.primary.with_alpha(ALPHA_12).hsla()))
                                .child(icon("refresh", ICON_17_PX, p.primary))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.load_app_templates(true, cx)
                                })),
                        ),
                );
                let mut rows: Vec<Row> = self
                    .app_templates
                    .rows
                    .iter()
                    .filter(|row| !has_local_template(cfg, &row.entry))
                    .cloned()
                    .collect();
                // The catalog arrives in its own order: show it by category,
                // then by name, so the list reads like the filter bar.
                rows.sort_by(|a, b| {
                    category_key(&a.entry)
                        .to_lowercase()
                        .cmp(&category_key(&b.entry).to_lowercase())
                        .then_with(|| a.entry.name.to_lowercase().cmp(&b.entry.name.to_lowercase()))
                });
                content = content.child(self.template_category_bar(&rows, p, cx));
                if self.app_templates.busy {
                    content = content.child(div().text_size(px(TEXT_12_PX)).child(t("Loading…")));
                }
                let terms = self.app_templates.terms.clone();
                let category = self.app_templates.category.clone();
                let fit = super::grid::fit(
                    self.page.column_w,
                    CardGrid {
                        min_w: TEMPLATE_CARD_MIN_PX,
                        max_w: TEMPLATE_CARD_MAX_PX,
                        gap: SPACE_8_PX,
                    },
                );
                let cards: Vec<AnyElement> = rows
                    .iter()
                    .filter(|row| matches(row, &terms) && category.as_deref().is_none_or(|selected| category_key(&row.entry) == selected))
                    .map(|row| {
                        let entry = row.entry.clone();
                        let id = entry.qualified_id();
                        let pending = self.app_templates.pending.as_deref() == Some(id.as_str());
                        let on = pending || cfg.integrations.app_themes.enabled.contains(&id);
                        let focus = p.primary.hsla();
                        let switch = {
                            let id = id.clone();
                            let entry = entry.clone();
                            div()
                                .id(SharedString::from(format!("app-template-switch-{id}")))
                                .cursor_pointer()
                                .flex_none()
                                .p(px(SPACE_3_PX))
                                .rounded_full()
                                .focusable()
                                .tab_index(0)
                                .border_2()
                                .border_color(gpui::transparent_black())
                                .focus_visible(move |style| style.border_color(focus))
                                .child(crate::app::expressive::switch(on, p))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if this.app_templates.busy {
                                        return;
                                    }
                                    if on {
                                        update_config(cx, |config| {
                                            config.integrations.app_themes.disable_catalog(&id);
                                        });
                                    } else {
                                        this.enable_app_template(entry.clone(), cx);
                                    }
                                    cx.notify();
                                }))
                        };
                        let mut card = div()
                            .rounded(px(SHAPE_XL_PX))
                            .p(px(SPACE_14_PX))
                            .row()
                            .flex_col()
                            .gap(px(SPACE_8_PX))
                            .bg(if on { p.primary_container.hsla() } else { p.surface_container_low.hsla() })
                            .child(
                                div()
                                    .row()
                                    .items_center()
                                    .gap(px(SPACE_8_PX))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .truncate()
                                            .line_height(px(LEADING_16_PX))
                                            .text_size(px(TEXT_13_5_PX))
                                            .child(entry.name.clone()),
                                    )
                                    .child(switch),
                            );
                        card = card.child(
                            div()
                                .text_size(px(TEXT_11_5_PX))
                                .text_color(p.on_surface_variant.hsla())
                                .child(format!("{} · {}", entry.source, entry.category)),
                        );
                        let action_entry = entry.clone();
                        let action = if pending {
                            super::compositor_page::chip(SharedString::from(format!("app-template-update-{id}")), t("Applying…"), false, p)
                        } else if on {
                            super::compositor_page::chip(SharedString::from(format!("app-template-update-{id}")), t("Update template"), false, p)
                        } else {
                            super::compositor_page::chip(SharedString::from(format!("app-template-review-{id}")), t("Review"), true, p)
                        };
                        card.child(action.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if this.app_templates.busy {
                                return;
                            }
                            if on {
                                this.enable_app_template(action_entry.clone(), cx);
                            } else {
                                this.install_app_template(action_entry.clone(), cx);
                            }
                        })))
                        .into_any_element()
                    })
                    .collect();
                content = content.child(fit.render(cards));
            }
            TemplatesPanel::Native => {
                content = content.child(self.native_app_section(cfg, p, cx));
            }
            TemplatesPanel::Own => {
                content = content.child(self.template_folders_section(cfg, p, cx));
            }
            TemplatesPanel::Sources => {
                content = content.child(self.template_sources_section(cfg, p, cx));
            }
        }
        div().row().flex_col().gap(px(SPACE_22_PX)).child(tabs).child(content).into_any_element()
    }

    fn load_app_templates(&mut self, refresh: bool, cx: &mut Context<Self>) {
        if self.app_templates.busy {
            return;
        }
        let locations = match Locations::current() {
            Ok(value) => value,
            Err(error) => {
                // Mark loaded so Catalog / enter_templates stop retrying every
                // frame; Refresh still calls this with busy clear and retries.
                self.app_templates.error = Some(error.to_string());
                self.app_templates.loaded = true;
                cx.notify();
                return;
            }
        };
        let sources = mandara_ui::state::config(cx)
            .read(cx)
            .get()
            .integrations
            .app_themes
            .sources
            .clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        self.app_templates.busy = true;
        self.app_templates.error = None;
        let task = cx.spawn(async move |view, cx| {
            let result = jobs::discover(sources, locations.catalogs(), refresh, token).await;
            let _ = view.update(cx, |this, cx| {
                this.app_templates.rows = result
                    .entries
                    .into_iter()
                    .map(Row::new)
                    .collect();
                this.app_templates.error =
                    (!result.errors.is_empty()).then(|| result.errors.join("\n"));
                this.app_templates.loaded = true;
                this.app_templates.busy = false;
                cx.notify();
            });
        });
        self.app_templates.job = Some(Job {
            cancel,
            _task: task,
        });
        cx.notify();
    }

    fn enable_app_template(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let source = mandara_ui::state::config(cx)
            .read(cx)
            .get()
            .integrations
            .app_themes
            .sources
            .iter()
            .find(|source| source.id == entry.source)
            .cloned();
        let Some(source) = source else {
            self.app_templates.error = Some(tf("Could not install app template: {error}", &[("error", &format!("no source for {}", entry.qualified_id()))]));
            return;
        };
        let locations = match Locations::current() {
            Ok(value) => value,
            Err(error) => {
                self.app_templates.error = Some(error.to_string());
                return;
            }
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        self.app_templates.busy = true;
        self.app_templates.error = None;
        self.app_templates.pending = Some(entry.qualified_id());
        let task = cx.spawn(async move |view, cx| {
            let result = jobs::install_review(source, entry, locations, token).await;
            let _ = view.update(cx, |this, cx| {
                this.app_templates.pending = None;
                match result {
                    Ok(review) if review.shared_palette => {
                        this.app_templates.review = Some(review::Pending::for_approval(review));
                        this.app_templates.review_focus = None;
                        this.app_templates.busy = false;
                        cx.notify();
                    }
                    Ok(review) => this.approve_review(review.into(), cx),
                    Err(error) => {
                        this.app_templates.error = Some(tf("Could not install app template: {error}", &[("error", &format!("{error:#}"))]));
                        this.app_templates.busy = false;
                        cx.notify();
                    }
                }
            });
        });
        self.app_templates.job = Some(Job {
            cancel,
            _task: task,
        });
        cx.notify();
    }

    fn install_app_template(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let source = mandara_ui::state::config(cx)
            .read(cx)
            .get()
            .integrations
            .app_themes
            .sources
            .iter()
            .find(|source| source.id == entry.source)
            .cloned();
        let Some(source) = source else { return };
        let locations = match Locations::current() {
            Ok(value) => value,
            Err(error) => {
                self.app_templates.error = Some(error.to_string());
                return;
            }
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        self.app_templates.busy = true;
        self.app_templates.error = None;
        self.app_templates.review = None;
        self.app_templates.review_focus = None;
        let task = cx.spawn(async move |view, cx| {
            let result = jobs::install_review(source, entry, locations, token).await;
            let _ = view.update(cx, |this, cx| {
                match result {
                    Ok(review) if review.shared_palette => {
                        this.app_templates.review = Some(review::Pending::for_approval(review));
                        this.app_templates.review_focus = None;
                    }
                    Ok(review) => this.app_templates.review = Some(review.into()),
                    Err(error) => this.app_templates.error = Some(tf("Could not install app template: {error}", &[("error", &format!("{error:#}"))])),
                }
                this.app_templates.busy = false;
                cx.notify();
            });
        });
        self.app_templates.job = Some(Job { cancel, _task: task });
        cx.notify();
    }

    // ── Template sources ──────────────────────────────────────────────────

    fn template_sources_section(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let add = super::compositor_page::button("template-source-add", "plus", t("Add source"), true, p)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_source_editor(None, cx)));
        let mut column = div()
            .row()
            .flex_col()
            .gap(px(SPACE_12_PX))
            .child(
                div()
                    .row()
                    .items_end()
                    .gap(px(SPACE_12_PX))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .row()
                            .flex_col()
                            .gap(px(SPACE_3_PX))
                            .child(super::compositor_page::group_title(t("Template sources"), p))
                            .child(div().text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).child(t(
                                "Catalogs that appear in Browse app templates. Switch one off to hide it without deleting it.",
                            ))),
                    )
                    .child(add),
            );
        for source in cfg.integrations.app_themes.sources.clone() {
            column = column.child(self.source_card(&source, p, cx));
        }
        if self.app_templates.source_edit.as_ref().is_some_and(|edit| edit.target.is_none()) {
            column = column.child(
                div()
                    .rounded(px(super::compositor_page::card_radius()))
                    .p(px(SPACE_14_PX))
                    .bg(p.surface_container_low.hsla())
                    .child(self.source_editor(p, cx)),
            );
        }
        column.into_any_element()
    }

    fn source_card(&mut self, source: &CatalogSource, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let id = source.id.clone();
        let builtin = source.kind == CatalogKind::Builtin;
        let open = self.app_templates.source_edit.as_ref().is_some_and(|edit| edit.target.as_deref() == Some(id.as_str()));
        let enabled = source.enabled;
        let switch = toggle(SharedString::from(format!("template-source-switch-{id}")), enabled, p).on_click({
            let id = id.clone();
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                update_config(cx, |config| {
                    if let Some(source) = config.integrations.app_themes.sources.iter_mut().find(|source| source.id == id) {
                        source.enabled = !source.enabled;
                    }
                });
                this.app_templates.rows = Arc::default();
                this.app_templates.loaded = false;
                if this.app_templates.panel == TemplatesPanel::Catalog {
                    this.load_app_templates(false, cx);
                }
                cx.notify();
            })
        });
        let edit = super::compositor_page::chip(
            SharedString::from(format!("template-source-edit-{id}")),
            if open { t("Close") } else { t("Edit") },
            open,
            p,
        )
        .on_click({
            let id = id.clone();
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                if this.app_templates.source_edit.as_ref().is_some_and(|edit| edit.target.as_deref() == Some(id.as_str())) {
                    this.app_templates.source_edit = None;
                } else {
                    this.open_source_editor(Some(id.clone()), cx);
                }
                cx.notify();
            })
        });
        let mut card = div()
            .rounded(px(super::compositor_page::card_radius()))
            .p(px(SPACE_14_PX))
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .bg(p.surface_container_low.hsla());
        if !enabled {
            card = card.opacity(ALPHA_70);
        }
        card = card.child(
            div()
                .row()
                .items_center()
                .gap(px(SPACE_10_PX))
                .child(glyph(if builtin { "package" } else { "globe" }, enabled, p))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .row()
                        .flex_col()
                        .gap(px(SPACE_3_PX))
                        .child(
                            div()
                                .row()
                                .items_center()
                                .gap(px(SPACE_8_PX))
                                .child(div().truncate().text_size(px(TEXT_13_5_PX)).font_weight(FontWeight::MEDIUM).child(source.name.clone()))
                                .when(!enabled, |row| row.child(status_badge(t("Disabled"), p))),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(TEXT_11_5_PX))
                                .text_color(p.on_surface_variant.hsla())
                                .child(if builtin { t("Built in to Mandara").to_string() } else { source.index_url.clone() }),
                        ),
                )
                .child(edit)
                .child(switch),
        );
        if open {
            if builtin {
                card = card.child(
                    div()
                        .rounded(px(RADIUS_12_PX))
                        .p(px(SPACE_12_PX))
                        .bg(p.surface_container.hsla())
                        .text_size(px(TEXT_11_5_PX))
                        .text_color(p.on_surface_variant.hsla())
                        .child(t("This catalog ships with Mandara and is read from its snapshot. It has no URLs to edit.")),
                );
            } else {
                card = card.child(self.source_editor(p, cx));
            }
        }
        card.into_any_element()
    }

    fn source_editor(&mut self, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.app_templates.source_edit.as_ref().map_or(CatalogKind::Index, |edit| edit.kind);
        let removable = self.app_templates.source_edit.as_ref().is_some_and(|edit| edit.target.is_some() && edit.kind != CatalogKind::Builtin);
        let name = form::input("template-source-name", t("Name"), false, cx);
        let index = form::input("template-source-index", t("Index URL"), false, cx);
        let files = form::input("template-source-files", t("Files URL"), false, cx);
        let directory = form::input("template-source-directory", t("Directory URL (optional)"), false, cx);
        let mut kinds = div().row().gap(px(SPACE_6_PX));
        for (n, value) in [CatalogKind::Index, CatalogKind::Manifest].into_iter().enumerate() {
            let label = match value {
                CatalogKind::Index => t("Index"),
                CatalogKind::Manifest => t("Manifest"),
                CatalogKind::Builtin => t("Built in"),
            };
            kinds = kinds.child(
                super::compositor_page::chip(SharedString::from(format!("template-source-kind-{n}")), label, kind == value, p).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Some(edit) = this.app_templates.source_edit.as_mut() {
                            edit.kind = value;
                        }
                        cx.notify();
                    }),
                ),
            );
        }
        let remove = removable.then(|| {
            let id = self.app_templates.source_edit.as_ref().and_then(|edit| edit.target.clone()).unwrap_or_default();
            super::compositor_page::chip(SharedString::from(format!("template-source-remove-{id}")), t("Remove"), false, p).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let id = id.clone();
                    update_config(cx, |config| config.integrations.app_themes.sources.retain(|source| source.id != id));
                    this.app_templates.source_edit = None;
                    this.app_templates.rows = Arc::default();
                    this.app_templates.loaded = false;
                    cx.notify();
                }),
            )
        });
        let cancel = super::compositor_page::chip("template-source-cancel", t("Cancel"), false, p)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.app_templates.source_edit = None;
                cx.notify();
            }));
        let save = super::compositor_page::button("template-source-save", "check", t("Save"), true, p)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_source(cx)));
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .child(field(t("Name"), name, p))
            .child(field(t("Catalog type"), kinds, p))
            .child(field(t("Index URL"), index, p))
            .child(field(t("Files URL"), files, p))
            .child(field(t("Directory URL · optional"), directory, p))
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_8_PX))
                    .children(remove)
                    .child(div().flex_1())
                    .child(cancel)
                    .child(save),
            )
            .into_any_element()
    }

    fn open_source_editor(&mut self, target: Option<String>, cx: &mut Context<Self>) {
        let source = target.as_ref().and_then(|id| {
            mandara_ui::state::config(cx)
                .read(cx)
                .get()
                .integrations
                .app_themes
                .sources
                .iter()
                .find(|source| &source.id == id)
                .cloned()
        });
        for (key, placeholder) in [
            ("template-source-name", t("Name")),
            ("template-source-index", t("Index URL")),
            ("template-source-files", t("Files URL")),
            ("template-source-directory", t("Directory URL (optional)")),
        ] {
            form::input(key, placeholder, false, cx);
        }
        form::fill("template-source-name", source.as_ref().map_or("", |source| source.name.as_str()), cx);
        form::fill("template-source-index", source.as_ref().map_or("", |source| source.index_url.as_str()), cx);
        form::fill("template-source-files", source.as_ref().map_or("", |source| source.files_url.as_str()), cx);
        form::fill("template-source-directory", source.as_ref().map_or("", |source| source.directory_url.as_str()), cx);
        let kind = source.as_ref().map_or(CatalogKind::Index, |source| source.kind);
        self.app_templates.source_edit = Some(SourceEdit { target, kind });
        cx.notify();
    }

    fn save_source(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.app_templates.source_edit.clone() else {
            return;
        };
        let name = form::value("template-source-name", cx);
        let index_url = form::value("template-source-index", cx);
        let files_url = form::value("template-source-files", cx);
        let directory_url = form::value("template-source-directory", cx);
        let result = (|| -> anyhow::Result<()> {
            anyhow::ensure!(!name.trim().is_empty(), "a source needs a name");
            anyhow::ensure!(index_url.starts_with("https://"), "the index URL must use HTTPS");
            anyhow::ensure!(files_url.starts_with("https://"), "the files URL must use HTTPS");
            anyhow::ensure!(
                directory_url.is_empty() || directory_url.starts_with("https://"),
                "the directory URL must use HTTPS"
            );
            let mut app = mandara_ui::state::config(cx).read(cx).get().integrations.app_themes.clone();
            let id = match &edit.target {
                Some(id) => id.clone(),
                None => unique_source_id(&app.sources, &name),
            };
            let source = CatalogSource {
                id,
                name,
                kind: edit.kind,
                enabled: true,
                index_url,
                files_url,
                directory_url,
            };
            match &edit.target {
                Some(target) => {
                    let existing = app
                        .sources
                        .iter_mut()
                        .find(|source| &source.id == target)
                        .ok_or_else(|| anyhow::anyhow!("source not found"))?;
                    let enabled = existing.enabled;
                    *existing = CatalogSource { enabled, ..source };
                }
                None => app.sources.push(source),
            }
            app.validate()?;
            update_config(cx, |config| config.integrations.app_themes.sources = app.sources);
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.app_templates.source_edit = None;
                self.app_templates.error = None;
                self.app_templates.rows = Arc::default();
                self.app_templates.loaded = false;
                if self.app_templates.panel == TemplatesPanel::Catalog {
                    self.load_app_templates(false, cx);
                }
            }
            Err(error) => {
                self.app_templates.error = Some(tf(
                    "Could not save app templates: {error}",
                    &[("error", &error.to_string())],
                ))
            }
        }
        cx.notify();
    }

    // ── Your templates ────────────────────────────────────────────────────

    fn template_folders_section(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let add_folder = super::compositor_page::button("template-folder-add", "plus", t("Add folder"), false, p)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_folder_editor(None, TemplateFolderKind::Local, cx)));
        let add_repo = super::compositor_page::button("template-repo-add", "plus", t("Add repository"), true, p)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_folder_editor(None, TemplateFolderKind::Repository, cx)));
        let mut column = div()
            .row()
            .flex_col()
            .gap(px(SPACE_14_PX))
            .child(
                div()
                    .row()
                    .items_end()
                    .gap(px(SPACE_12_PX))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .row()
                            .flex_col()
                            .gap(px(SPACE_3_PX))
                            .child(super::compositor_page::group_title(t("Your templates"), p))
                            .child(div().text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).child(t(
                                "Read from folders on this machine. Add your own folder, or sync one from a git repository.",
                            ))),
                    )
                    .child(div().row().gap(px(SPACE_8_PX)).child(add_folder).child(add_repo)),
            );
        for folder in cfg.integrations.app_themes.folders.clone() {
            column = column.child(self.folder_card(&folder, cfg, p, cx));
        }
        if self.app_templates.folder_edit.is_some() {
            column = column.child(
                div()
                    .rounded(px(super::compositor_page::card_radius()))
                    .p(px(SPACE_14_PX))
                    .bg(p.surface_container_low.hsla())
                    .child(self.folder_editor(p, cx)),
            );
        }
        column.child(self.user_template_list(cfg, p, cx)).child(self.custom_color_list(cfg, p, cx)).into_any_element()
    }

    fn folder_card(&mut self, folder: &TemplateFolder, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let id = folder.id.clone();
        let enabled = folder.enabled;
        let prefix = format!("{id}_");
        let count = cfg.integrations.app_themes.user.keys().filter(|key| key.starts_with(&prefix)).count();
        let count_text = count.to_string();
        let switch = toggle(SharedString::from(format!("template-folder-switch-{id}")), enabled, p).on_click({
            let id = id.clone();
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                update_config(cx, |config| {
                    if let Some(folder) = config.integrations.app_themes.folders.iter_mut().find(|folder| folder.id == id) {
                        folder.enabled = !folder.enabled;
                    }
                });
                this.refresh_folders(cx);
            })
        });
        let edit = super::compositor_page::chip(SharedString::from(format!("template-folder-edit-{id}")), t("Edit"), false, p).on_click({
            let id = id.clone();
            let kind = folder.kind;
            cx.listener(move |this, _: &ClickEvent, _, cx| this.open_folder_editor(Some(id.clone()), kind, cx))
        });
        let reload = super::compositor_page::chip(SharedString::from(format!("template-folder-reload-{id}")), t("Reload"), false, p)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_folders(cx)));
        let detail = match folder.kind {
            TemplateFolderKind::Local => folder.path.clone(),
            TemplateFolderKind::Repository => format!(
                "{} · {} · {}",
                folder.url,
                folder.branch,
                if folder.subfolder.trim().is_empty() { t("root") } else { folder.subfolder.trim() }
            ),
        };
        let mut card = div()
            .rounded(px(super::compositor_page::card_radius()))
            .p(px(SPACE_14_PX))
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .bg(p.surface_container_low.hsla());
        if !enabled {
            card = card.opacity(ALPHA_70);
        }
        card.child(
            div()
                .row()
                .items_center()
                .gap(px(SPACE_10_PX))
                .child(glyph(
                    match folder.kind {
                        TemplateFolderKind::Local => "folder",
                        TemplateFolderKind::Repository => "git-branch",
                    },
                    enabled,
                    p,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .row()
                        .flex_col()
                        .gap(px(SPACE_3_PX))
                        .child(
                            div()
                                .row()
                                .items_center()
                                .gap(px(SPACE_8_PX))
                                .child(div().truncate().text_size(px(TEXT_13_5_PX)).font_weight(FontWeight::MEDIUM).child(folder.name.clone()))
                                .when(!enabled, |row| row.child(status_badge(t("Disabled"), p))),
                        )
                        .child(div().truncate().text_size(px(TEXT_11_5_PX)).text_color(p.on_surface_variant.hsla()).child(detail))
                        .child(
                            div()
                                .text_size(px(TEXT_10_5_PX))
                                .text_color(p.on_surface_variant.hsla())
                                .child(tf("{count} templates", &[("count", &count_text)])),
                        ),
                )
                .child(switch),
        )
        .child(div().row().items_center().gap(px(SPACE_8_PX)).child(reload).child(edit))
        .into_any_element()
    }

    fn folder_editor(&mut self, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let Some(edit) = self.app_templates.folder_edit.clone() else {
            return div().into_any_element();
        };
        let kind = edit.kind;
        let enabled = edit.enabled;
        let name = form::input("template-folder-name", t("Name"), false, cx);
        let path = form::input("template-folder-path", t("Folder"), false, cx);
        let url = form::input("template-folder-url", t("Repository URL"), false, cx);
        let branch = form::input("template-folder-branch", t("Branch"), false, cx);
        let subfolder = form::input("template-folder-subfolder", t("Subfolder (optional)"), false, cx);
        let mut kinds = div().row().gap(px(SPACE_6_PX));
        for (n, value) in [TemplateFolderKind::Local, TemplateFolderKind::Repository].into_iter().enumerate() {
            let label = match value {
                TemplateFolderKind::Local => t("Local folder"),
                TemplateFolderKind::Repository => t("Git repository"),
            };
            kinds = kinds.child(
                super::compositor_page::chip(SharedString::from(format!("template-folder-kind-{n}")), label, kind == value, p).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Some(edit) = this.app_templates.folder_edit.as_mut() {
                            edit.kind = value;
                        }
                        cx.notify();
                    }),
                ),
            );
        }
        let enabled_switch = switch(
            "template-folder-enabled",
            t("Enabled"),
            enabled,
            p,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            if let Some(edit) = this.app_templates.folder_edit.as_mut() {
                edit.enabled = !edit.enabled;
            }
            cx.notify();
        }));
        let update_switch = switch(
            "template-folder-auto",
            t("Update automatically"),
            edit.auto_update,
            p,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            if let Some(edit) = this.app_templates.folder_edit.as_mut() {
                edit.auto_update = !edit.auto_update;
            }
            cx.notify();
        }));
        let remove = edit.target.as_ref().map(|id| {
            let id = id.clone();
            super::compositor_page::chip(SharedString::from(format!("template-folder-remove-{id}")), t("Remove"), false, p).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let id = id.clone();
                    update_config(cx, |config| {
                        config.integrations.app_themes.folders.retain(|folder| folder.id != id);
                        let prefix = format!("{id}_");
                        config.integrations.app_themes.user.retain(|key, _| !key.starts_with(&prefix));
                    });
                    this.app_templates.folder_edit = None;
                    cx.notify();
                }),
            )
        });
        let cancel = super::compositor_page::chip("template-folder-cancel", t("Cancel"), false, p)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.app_templates.folder_edit = None;
                cx.notify();
            }));
        let save = super::compositor_page::button("template-folder-save", "check", t("Save"), true, p)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_folder(cx)));
        let mut form_column = div()
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .child(field(t("Name"), name, p))
            .child(field(t("Folder type"), kinds, p));
        if kind == TemplateFolderKind::Local {
            form_column = form_column.child(field(t("Folder"), path, p));
        } else {
            form_column = form_column
                .child(field(t("Repository URL"), url, p))
                .child(
                    div()
                        .row()
                        .gap(px(SPACE_8_PX))
                        .child(field(t("Branch"), branch, p))
                        .child(field(t("Subfolder · optional"), subfolder, p)),
                );
        }
        form_column
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_12_PX))
                    .child(enabled_switch)
                    .when(kind == TemplateFolderKind::Repository, |row| row.child(update_switch))
                    .child(div().flex_1())
                    .children(remove)
                    .child(cancel)
                    .child(save),
            )
            .into_any_element()
    }

    fn open_folder_editor(&mut self, target: Option<String>, kind: TemplateFolderKind, cx: &mut Context<Self>) {
        let folder = target.as_ref().and_then(|id| {
            mandara_ui::state::config(cx)
                .read(cx)
                .get()
                .integrations
                .app_themes
                .folders
                .iter()
                .find(|folder| &folder.id == id)
                .cloned()
        });
        for (key, placeholder) in [
            ("template-folder-name", t("Name")),
            ("template-folder-path", t("Folder")),
            ("template-folder-url", t("Repository URL")),
            ("template-folder-branch", t("Branch")),
            ("template-folder-subfolder", t("Subfolder (optional)")),
        ] {
            form::input(key, placeholder, false, cx);
        }
        form::fill("template-folder-name", folder.as_ref().map_or("", |folder| folder.name.as_str()), cx);
        form::fill("template-folder-path", folder.as_ref().map_or("", |folder| folder.path.as_str()), cx);
        form::fill("template-folder-url", folder.as_ref().map_or("", |folder| folder.url.as_str()), cx);
        form::fill(
            "template-folder-branch",
            folder.as_ref().map_or("main", |folder| if folder.branch.is_empty() { "main" } else { folder.branch.as_str() }),
            cx,
        );
        form::fill("template-folder-subfolder", folder.as_ref().map_or("", |folder| folder.subfolder.as_str()), cx);
        let kind = folder.as_ref().map_or(kind, |folder| folder.kind);
        let enabled = folder.as_ref().is_none_or(|folder| folder.enabled);
        let auto_update = folder.as_ref().is_none_or(|folder| folder.auto_update);
        self.app_templates.folder_edit = Some(FolderEdit { target, kind, enabled, auto_update });
        cx.notify();
    }

    fn save_folder(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.app_templates.folder_edit.clone() else {
            return;
        };
        let name = form::value("template-folder-name", cx);
        let path = form::value("template-folder-path", cx);
        let url = form::value("template-folder-url", cx);
        let branch = form::value("template-folder-branch", cx);
        let subfolder = form::value("template-folder-subfolder", cx);
        let result = (|| -> anyhow::Result<()> {
            anyhow::ensure!(!name.trim().is_empty(), "a folder needs a name");
            let mut app = mandara_ui::state::config(cx).read(cx).get().integrations.app_themes.clone();
            let id = match &edit.target {
                Some(id) => id.clone(),
                None => unique_folder_id(&app.folders, &name),
            };
            let folder = TemplateFolder {
                id,
                name,
                enabled: edit.enabled,
                kind: edit.kind,
                path,
                url,
                branch: if branch.trim().is_empty() { "main".into() } else { branch },
                subfolder,
                auto_update: edit.auto_update,
            };
            match &edit.target {
                Some(target) => {
                    let existing = app
                        .folders
                        .iter_mut()
                        .find(|folder| &folder.id == target)
                        .ok_or_else(|| anyhow::anyhow!("folder not found"))?;
                    *existing = folder;
                }
                None => app.folders.push(folder),
            }
            app.validate()?;
            update_config(cx, |config| config.integrations.app_themes.folders = app.folders);
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.app_templates.folder_edit = None;
                self.app_templates.error = None;
                self.refresh_folders(cx);
            }
            Err(error) => {
                self.app_templates.error = Some(tf(
                    "Could not save app templates: {error}",
                    &[("error", &error.to_string())],
                ));
                cx.notify();
            }
        }
    }

    fn refresh_folders(&mut self, cx: &mut Context<Self>) {
        let locations = match Locations::current() {
            Ok(locations) => locations,
            Err(error) => {
                self.app_templates.error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        let mut app = mandara_ui::state::config(cx).read(cx).get().integrations.app_themes.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        self.app_templates.busy = true;
        let work = cx.background_executor().spawn(async move {
            let report = folders::refresh(&mut app, &locations, &token);
            (app.user, report)
        });
        let task = cx.spawn(async move |view, cx| {
            let (user, report) = work.await;
            let _ = view.update(cx, |this, cx| {
                update_config(cx, |config| config.integrations.app_themes.user = user);
                this.app_templates.error = (!report.errors.is_empty()).then(|| report.errors.join("\n"));
                this.app_templates.busy = false;
                cx.notify();
            });
        });
        self.app_templates.job = Some(Job { cancel, _task: task });
        cx.notify();
    }

    fn user_template_list(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let folders = &cfg.integrations.app_themes.folders;
        let title = div()
            .row()
            .items_center()
            .gap(px(SPACE_8_PX))
            .child(super::compositor_page::group_title(t("Templates"), p))
            .child(
                div()
                    .text_size(px(TEXT_10_5_PX))
                    .text_color(p.on_surface_variant.hsla())
                    .child(cfg.integrations.app_themes.user.len().to_string()),
            );
        let entries: Vec<(String, String, bool, String, String)> = cfg
            .integrations
            .app_themes
            .user
            .iter()
            .map(|(key, template)| {
                let origin = folders.iter().find(|folder| key.starts_with(&format!("{}_", folder.id)));
                let label = origin
                    .and_then(|folder| key.strip_prefix(&format!("{}_", folder.id)))
                    .unwrap_or(key)
                    .replace('_', " ");
                let folder = origin.map_or_else(|| t("Manual template").to_string(), |folder| folder.name.clone());
                let input = if template.input_path.as_os_str().is_empty() {
                    t("Inline template").to_string()
                } else {
                    template.input_path.display().to_string()
                };
                let output = template.output_path.iter().next().map(|path| path.display().to_string()).unwrap_or_default();
                (key.clone(), label, template.enabled, format!("{folder} · {input}"), output)
            })
            .collect();
        let mut list = div().row().flex_col().gap(px(SPACE_8_PX)).child(title);
        if entries.is_empty() {
            list = list.child(
                div()
                    .rounded(px(super::compositor_page::card_radius()))
                    .p(px(SPACE_16_PX))
                    .bg(p.surface_container_low.hsla())
                    .text_size(px(TEXT_12_PX))
                    .text_color(p.on_surface_variant.hsla())
                    .child(t("No templates yet. Add a folder or repository above.")),
            );
        }
        for (key, label, enabled, meta, output) in entries {
            let switch = toggle(SharedString::from(format!("template-user-switch-{key}")), enabled, p).on_click({
                let key = key.clone();
                cx.listener(move |_, _: &ClickEvent, _, cx| {
                    update_config(cx, |config| {
                        if let Some(entry) = config.integrations.app_themes.user.get_mut(&key) {
                            entry.enabled = !entry.enabled;
                        }
                    });
                    cx.notify();
                })
            });
            let remove = super::compositor_page::chip(SharedString::from(format!("template-user-remove-{key}")), t("Remove"), false, p).on_click({
                let key = key.clone();
                cx.listener(move |_, _: &ClickEvent, _, cx| {
                    update_config(cx, |config| {
                        config.integrations.app_themes.user.remove(&key);
                    });
                    cx.notify();
                })
            });
            list = list.child(
                div()
                    .rounded(px(super::compositor_page::card_radius()))
                    .p(px(SPACE_12_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_8_PX))
                    .bg(p.surface_container_low.hsla())
                    .child(
                        div()
                            .row()
                            .items_center()
                            .gap(px(SPACE_10_PX))
                            .child(glyph("note", enabled, p))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .row()
                                    .flex_col()
                                    .gap(px(SPACE_3_PX))
                                    .child(div().truncate().text_size(px(TEXT_13_PX)).font_weight(FontWeight::MEDIUM).child(label))
                                    .child(div().truncate().text_size(px(TEXT_11_PX)).text_color(p.on_surface_variant.hsla()).child(meta))
                                    .when(!output.is_empty(), |row| {
                                        row.child(div().truncate().text_size(px(TEXT_10_5_PX)).text_color(p.on_surface_variant.hsla()).child(output))
                                    }),
                            )
                            .child(switch),
                    )
                    .child(div().row().items_center().child(div().flex_1()).child(remove)),
            );
        }
        list.into_any_element()
    }

    fn custom_color_list(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let name = form::input("template-color-name", t("Color name"), false, cx);
        let hex = form::input("template-color-hex", "#rrggbb", false, cx);
        let add = super::compositor_page::chip("template-color-add", t("Add"), false, p)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.add_custom_color(cx)));
        let mut column = div()
            .row()
            .flex_col()
            .gap(px(SPACE_8_PX))
            .child(super::compositor_page::group_title(t("Custom colors"), p));
        for (key, color) in &cfg.integrations.app_themes.custom_colors {
            let (swatch, value) = match color {
                CustomColor::Hex(hex) => (Color::from_hex(hex).unwrap_or(p.primary), hex.clone()),
                CustomColor::Options { color, color_dark, color_light, .. } => (
                    p.primary,
                    color.clone().or_else(|| color_dark.clone()).or_else(|| color_light.clone()).unwrap_or_default(),
                ),
            };
            let remove = super::compositor_page::chip(SharedString::from(format!("template-color-remove-{key}")), t("Remove"), false, p).on_click({
                let key = key.clone();
                cx.listener(move |_, _: &ClickEvent, _, cx| {
                    update_config(cx, |config| {
                        config.integrations.app_themes.custom_colors.remove(&key);
                    });
                    cx.notify();
                })
            });
            column = column.child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_10_PX))
                    .rounded(px(RADIUS_12_PX))
                    .p(px(SPACE_10_PX))
                    .bg(p.surface_container_low.hsla())
                    .child(div().size(px(DIM_22_PX)).rounded(px(RADIUS_6_PX)).bg(swatch.hsla()))
                    .child(div().text_size(px(TEXT_12_PX)).font_weight(FontWeight::MEDIUM).child(key.clone()))
                    .child(div().text_size(px(TEXT_10_5_PX)).text_color(p.on_surface_variant.hsla()).child(value))
                    .child(div().flex_1())
                    .child(remove),
            );
        }
        column
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_8_PX))
                    .child(div().flex_1().child(name))
                    .child(div().w(px(DIM_140_PX)).child(hex))
                    .child(add),
            )
            .into_any_element()
    }

    fn add_custom_color(&mut self, cx: &mut Context<Self>) {
        let name = form::value("template-color-name", cx);
        let hex = form::value("template-color-hex", cx);
        let result = (|| -> anyhow::Result<()> {
            anyhow::ensure!(!name.trim().is_empty(), "a color needs a name");
            Color::from_hex(&hex)?;
            update_config(cx, |config| {
                config.integrations.app_themes.custom_colors.insert(name.clone(), CustomColor::Hex(hex.clone()));
            });
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.app_templates.error = None;
                form::clear("template-color-name", cx);
                form::clear("template-color-hex", cx);
            }
            Err(error) => self.app_templates.error = Some(error.to_string()),
        }
        cx.notify();
    }
}

/// A switch with a focus ring, the same target the catalog cards use.
fn toggle(id: impl Into<SharedString>, on: bool, p: &MandaraPalette) -> gpui::Stateful<Div> {
    let focus = p.primary.hsla();
    div()
        .id(id.into())
        .cursor_pointer()
        .flex_none()
        .p(px(SPACE_3_PX))
        .rounded_full()
        .focusable()
        .tab_index(0)
        .border_2()
        .border_color(gpui::transparent_black())
        .focus_visible(move |style| style.border_color(focus))
        .child(crate::app::expressive::switch(on, p))
}

fn glyph(name: &'static str, on: bool, p: &MandaraPalette) -> Div {
    div()
        .size(px(DIM_34_PX))
        .flex_none()
        .rounded(px(RADIUS_10_PX))
        .row()
        .items_center()
        .justify_center()
        .bg(if on { p.primary.with_alpha(ALPHA_12).hsla() } else { p.on_surface.with_alpha(ALPHA_6).hsla() })
        .child(icon(name, ICON_16_PX, if on { p.primary } else { p.on_surface_variant }))
}

fn status_badge(text: impl Into<SharedString>, p: &MandaraPalette) -> Div {
    div()
        .px(px(SPACE_8_PX))
        .h(px(DIM_22_PX))
        .rounded_full()
        .row()
        .items_center()
        .flex_none()
        .bg(p.on_surface.with_alpha(ALPHA_8).hsla())
        .text_color(p.on_surface_variant.hsla())
        .text_size(px(TEXT_10_5_PX))
        .child(text.into())
}

fn field(label: impl Into<SharedString>, input: impl IntoElement, p: &MandaraPalette) -> Div {
    div()
        .flex_1()
        .min_w(px(0.0))
        .row()
        .flex_col()
        .gap(px(SPACE_4_PX))
        .child(
            div()
                .text_size(px(TEXT_10_5_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.on_surface_variant.hsla())
                .child(label.into()),
        )
        .child(input)
}

fn unique_source_id(sources: &[CatalogSource], name: &str) -> String {
    unique_id(sources.iter().map(|source| source.id.as_str()), name, "source")
}

fn unique_folder_id(folders: &[TemplateFolder], name: &str) -> String {
    unique_id(folders.iter().map(|folder| folder.id.as_str()), name, "folder")
}

/// A readable id from a name, unique among `used` and never `user` (the
/// reserved package id).
fn unique_id<'a>(used: impl Iterator<Item = &'a str>, name: &str, fallback: &str) -> String {
    let slug: String = name
        .chars()
        .map(|character| if character.is_ascii_alphanumeric() { character.to_ascii_lowercase() } else { '_' })
        .collect();
    let slug = slug.trim_matches('_');
    let base: String = if slug.is_empty() { fallback.to_string() } else { slug.chars().take(100).collect() };
    let used: Vec<&str> = used.collect();
    let mut id = base.clone();
    let mut suffix = 2;
    while used.contains(&id.as_str()) || id == "user" {
        id = format!("{base}_{suffix}");
        suffix += 1;
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_services::app_themes::manifest::Manifest;

    #[test]
    fn a_suffixed_user_template_does_not_hide_a_catalog_entry() {
        let entry = Entry {
            id: "rofi".into(),
            source: "community".into(),
            name: "Rofi".into(),
            aliases: Vec::new(),
            category: "launcher".into(),
            documentation_url: String::new(),
            files: Vec::new(),
            manifest: None,
            folder: "rofi".into(),
        };
        let mut config = ShellConfig::default();
        config.integrations.app_themes.user.insert(
            "rofi_backup".into(),
            mandara_theme::templates::custom::Template::default(),
        );
        assert!(!has_local_template(&config, &entry));
        config.integrations.app_themes.user.insert(
            "rofi".into(),
            mandara_theme::templates::custom::Template::default(),
        );
        assert!(has_local_template(&config, &entry));
        config
            .integrations
            .app_themes
            .enabled
            .push(entry.qualified_id());
        assert!(!has_local_template(&config, &entry));
    }

    #[test]
    fn catalog_search_matches_all_terms_without_changing_app_identity() {
        let row = Row::new(Entry {
            id: "editor".into(),
            source: "community".into(),
            name: "Example Editor".into(),
            aliases: vec!["Helium".into()],
            category: "editor".into(),
            documentation_url: String::new(),
            files: Vec::new(),
            manifest: None,
            folder: "editor".into(),
        });
        assert!(matches(&row, &["editor".into(), "community".into()]));
        assert!(!matches(&row, &["terminal".into()]));
        assert!(matches(&row, &["helium".into()]));
        assert_eq!(row.entry.qualified_id(), "community:editor");
        assert_eq!(Templates::default().panel, TemplatesPanel::Native);
        assert!(
            Manifest::parse_user("[templates]")
                .unwrap()
                .templates
                .is_empty()
        );
    }

    #[test]
    fn templates_page_tabs_have_stable_slugs_and_icons() {
        use super::super::page_tabs::PageTab;
        let mut slugs = std::collections::BTreeSet::new();
        for tab in TemplatesPanel::ALL {
            assert!(slugs.insert(tab.slug()), "duplicate slug {}", tab.slug());
            assert!(!tab.label().is_empty());
            assert!(mandara_ui::icons::ICON_NAMES.contains(&tab.icon()), "unknown icon {}", tab.icon());
        }
        assert_eq!(slugs.len(), TemplatesPanel::ALL.len());
    }

}
