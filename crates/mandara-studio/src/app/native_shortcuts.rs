//! A lazy native shortcut list and a draft that writes only on Save.

mod rows;
mod details;
mod view;

use super::{StudioView, compositor_page, page_tabs::PageTab};
use crate::{ShellQuery, latest::Latest, text_field::TextField, tokens::*};
use gpui::{
    AnyElement, AppContext as _, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ListSizingBehavior, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window,
    div, prelude::FluentBuilder as _, px, uniform_list,
};
use mandara_config::{
    ShellConfig,
    compositor::Keybind,
    keybinds::{Binding, BindingId},
};
use mandara_core::ToGpui as _;
use mandara_i18n::{t, tf, tr};
use mandara_services::shortcuts::{self, Session, Undo};
use mandara_theme::{Color, MandaraPalette};
use mandara_ui::{
    bidi::Bidi as _,
    components::{
        chips::{Place, connected_corners},
        surfaces::Surface as _,
    },
    icons::icon,
};
use std::rc::Rc;

/// Enough room for both a readable action column and the value editor.
const SPLIT_WIDTH: f32 = DIM_380_PX * 2.0;
/// The detail pane stays readable without consuming the action column.
const DETAILS_WIDTH: f32 = DIM_360_PX;
/// A key chord and two text lines, with clear space above and below.
const ROW_HEIGHT: f32 = DIM_64_PX;
/// Minimum page navigation step before the list's first layout.
const PAGE_ROWS: usize = 4;
/// The segmented tab group: each segment is a full touch target.
const SEGMENT_H_PX: f32 = M3_TOUCH_TARGET_PX;
/// The hero's leading icon seat.
const HERO_SEAT_PX: f32 = DIM_48_PX;
/// A key-cap pill: its height, least width and glyph inset.
const KEYCAP_H_PX: f32 = DIM_26_PX;
const KEYCAP_MIN_W_PX: f32 = DIM_26_PX;
const KEYCAP_PAD_X_PX: f32 = SPACE_7_PX;
/// The width of the key column at the start of a binding row.
const CHORD_COL_W_PX: f32 = DIM_150_PX;
/// The round seat of a row's trailing state glyph (conflict, read-only).
const ROW_SEAT_PX: f32 = DIM_28_PX;
/// Empty states: the glyph seat.
const EMPTY_SEAT_PX: f32 = DIM_56_PX;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum WorkspaceLayout { Split, List, Editor }
fn workspace_layout(width: f32, editing: bool) -> WorkspaceLayout {
    if width >= SPLIT_WIDTH { WorkspaceLayout::Split }
    else if editing { WorkspaceLayout::Editor }
    else { WorkspaceLayout::List }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ShortcutsTab {
    #[default]
    Mandara,
    Compositor,
}
impl ShortcutsTab {
    pub const ALL: [Self; 2] = [Self::Mandara, Self::Compositor];
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "mandara" | "shell" => Some(Self::Mandara),
            "compositor" => Some(Self::Compositor),
            _ => None,
        }
    }
}
impl PageTab for ShortcutsTab {
    fn slug(self) -> &'static str {
        match self {
            Self::Mandara => "mandara",
            Self::Compositor => "compositor",
        }
    }
    fn label(self) -> String {
        t(match self {
            Self::Mandara => "Mandara",
            Self::Compositor => "Compositor",
        })
        .into()
    }
    fn icon(self) -> &'static str {
        match self {
            Self::Mandara => "keyboard",
            Self::Compositor => "monitor",
        }
    }
}

struct Data {
    session: Session,
    source_label: SharedString,
    rows: Rc<[rows::Row]>,
}
impl Data {
    fn new(session: Session, rows: Vec<rows::Row>) -> Self {
        let source_label = format!("{} · {}", session.target.name(), session.root.display()).into();
        Self { session, source_label, rows: rows.into() }
    }
}

struct Draft {
    id: BindingId,
    binding: Binding,
    fields: Vec<Option<Entity<TextField>>>,
}

impl Draft {
    fn dirty(&self, cx: &gpui::App) -> bool {
        self.fields.iter().zip(&self.binding.fields).any(|(input, field)| {
            input.as_ref().is_some_and(|input| input.read(cx).value != field.value)
        })
    }
}

enum SaveRequest {
    Values(BindingId, Vec<String>),
    Undo(Undo),
}

#[derive(Default)]
pub(super) struct Editor {
    requests: Latest<Vec<Keybind>>,
    data: Option<Rc<Data>>,
    filtered: Rc<[usize]>,
    query: String,
    search: Option<Entity<TextField>>,
    /// The Mandara tab's own search pill and the filter it drives. Both
    /// tabs keep their filter across switches, like the query above.
    pub(super) mandara_search: Option<Entity<TextField>>,
    pub(super) mandara_query: String,
    draft: Option<Draft>,
    undo: Option<Undo>,
    busy: bool,
    loading: bool,
    message: Option<(bool, String)>,
    visible: bool,
    cursor: usize,
    list_focus: Option<gpui::FocusHandle>,
    scroll: gpui::UniformListScrollHandle,
    detail_scroll: gpui::ScrollHandle,
}
impl Editor {
    fn available_undo(&self) -> Option<&Undo> {
        if self.busy || self.draft.is_some() {
            None
        } else {
            self.undo.as_ref()
        }
    }
    /// User drafts and the compact undo token survive hiding. Scan rows do not.
    pub fn release(&mut self) {
        self.visible = false;
        self.requests.set(None);
        self.data = None;
        self.filtered = Rc::default();
        self.search = None;
        self.mandara_search = None;
        self.loading = false;
        self.list_focus = None;
        self.scroll = Default::default();
        self.detail_scroll = Default::default();
    }
    fn refilter(&mut self) {
        self.filtered = self.data.as_ref().map_or_else(Rc::default, |data| {
            rows::filter(&data.rows, &self.query).into()
        });
        self.cursor = 0;
        self.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
    }
}

fn button(
    id: &'static str,
    glyph: &'static str,
    text: impl Into<SharedString>,
    filled: bool,
    p: &MandaraPalette,
) -> gpui::Stateful<gpui::Div> {
    let focus = p.primary.hsla();
    compositor_page::button(id, glyph, text, filled, p)
        .focusable()
        .tab_index(0)
        .border_2()
        .border_color(gpui::transparent_black())
        .focus_visible(move |style| style.border_color(focus))
}

/// One key of a chord: a key-cap pill in the mono face, with a soft lower
/// edge so it reads as a physical key (shape and tone, not a second colour).
pub(super) fn keycap(
    label: impl Into<SharedString>,
    mono: &SharedString,
    p: &MandaraPalette,
) -> gpui::Div {
    div()
        .h(px(KEYCAP_H_PX))
        .min_w(px(KEYCAP_MIN_W_PX))
        .px(px(KEYCAP_PAD_X_PX))
        .flex_none()
        .rounded(px(SHAPE_SM_PX))
        .bg(p.surface_container_high.hsla())
        .border_b_1()
        .border_color(p.outline.with_alpha(ALPHA_30).hsla())
        .row()
        .items_center()
        .justify_center()
        .font_family(mono.clone())
        .text_size(px(TEXT_11_5_PX))
        .text_color(p.on_surface.hsla())
        .child(label.into())
}

/// The keys of one chord printed as `Mod+…+Key`; a final `++` is the `+`
/// key itself, not an empty key.
fn chord_keys(chord: &str) -> Vec<String> {
    let (body, plus) = match chord.strip_suffix("++") {
        Some(body) => (format!("{body}+"), true),
        None => (chord.to_string(), false),
    };
    let mut keys: Vec<String> = body
        .split('+')
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_string)
        .collect();
    if plus {
        keys.push("+".into());
    }
    keys
}

/// A chord as key-cap pills: alternatives (comma-separated) stay distinct and
/// `+` joins keys. A chord in another syntax (Mango's `SUPER,F1`) stays one
/// cap, so it is never misread as two alternatives. Keys are printed as they
/// are, in every language.
pub(super) fn chord_caps(chord: &str, mono: &SharedString, p: &MandaraPalette) -> gpui::Div {
    let chord = chord.trim();
    // A key chord is a sequence, never mirrored: the same keys in the same
    // order in every language.
    let mut caps = div()
        .ltr_row()
        .items_center()
        .gap(px(SPACE_3_PX))
        .max_w_full()
        .overflow_hidden();
    if chord.is_empty() {
        return caps.child(
            div()
                .h(px(KEYCAP_H_PX))
                .px(px(KEYCAP_PAD_X_PX))
                .flex_none()
                .rounded(px(SHAPE_SM_PX))
                .border_1()
                .border_color(p.outline.with_alpha(ALPHA_30).hsla())
                .row()
                .items_center()
                .text_size(px(TEXT_11_5_PX))
                .text_color(p.on_surface_variant.hsla())
                .child(t("Set shortcut")),
        );
    }
    let alternatives: Vec<&str> = if chord.contains('+') {
        chord.split(',').collect()
    } else {
        vec![chord]
    };
    for (n, alternative) in alternatives.iter().enumerate() {
        if n > 0 {
            caps = caps.child(
                div()
                    .flex_none()
                    .text_size(px(TEXT_11_PX))
                    .text_color(p.on_surface_variant.hsla())
                    .child(","),
            );
        }
        let keys = chord_keys(alternative);
        if keys.is_empty() {
            // A chord that is only a separator (a lone `+`): one cap, never
            // an empty group.
            caps = caps.child(keycap(alternative.trim().to_string(), mono, p));
        }
        for (k, key) in keys.iter().enumerate() {
            if k > 0 {
                caps = caps.child(
                    div()
                        .flex_none()
                        .text_size(px(TEXT_10_PX))
                        .text_color(p.on_surface_variant.hsla())
                        .child("+"),
                );
            }
            caps = caps.child(keycap(key.clone(), mono, p));
        }
    }
    caps
}

/// The M3 search bar both tabs lead with: the field sits bare in a pill.
pub(super) fn search_pill(search: Entity<TextField>, p: &MandaraPalette) -> gpui::Div {
    div()
        .flex_1()
        .min_w(px(DIM_200_PX))
        .h(px(M3_SEARCH_H_PX))
        .px(px(M3_SEARCH_PAD_X_PX))
        .rounded_full()
        .bg(p.surface_container_high.hsla())
        .row()
        .items_center()
        .gap(px(SPACE_10_PX))
        .child(icon("search", ICON_16_PX, p.on_surface_variant))
        .child(div().flex_1().min_w(px(0.0)).child(search))
}

/// The line under the search bar both tabs share: where the bindings come
/// from, and how many are shown.
pub(super) fn source_caption(
    glyph: &'static str,
    label: impl Into<SharedString>,
    mono: &SharedString,
    count: usize,
    p: &MandaraPalette,
) -> AnyElement {
    div()
        .w_full()
        .min_w(px(0.0))
        .row()
        .items_center()
        .justify_between()
        .gap(px(SPACE_14_PX))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .row()
                .items_center()
                .gap(px(SPACE_6_PX))
                .child(icon(glyph, ICON_13_PX, p.on_surface_variant))
                .child(
                    div()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(mono.clone())
                        .text_size(px(TEXT_11_5_PX))
                        .text_color(p.on_surface_variant.hsla())
                        .child(label.into()),
                ),
        )
        .child(super::expressive::badge(
            tf("{count} shortcuts", &[("count", &count)]),
            p.primary_container,
            p.primary,
        ))
        .into_any_element()
}

/// The designed empty state both tabs use: a seated glyph, a title and one
/// line on what to do next.
pub(super) fn empty_state(
    glyph: &'static str,
    title: impl Into<SharedString>,
    caption: impl Into<SharedString>,
    p: &MandaraPalette,
) -> gpui::Div {
    div()
        .w_full()
        .py(px(SPACE_30_PX))
        .rounded(px(SHAPE_XL_PX))
        .bg(p.surface_container_low.hsla())
        .row()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(SPACE_8_PX))
        .child(
            div()
                .flex_none()
                .size(px(EMPTY_SEAT_PX))
                .rounded_full()
                .bg(p.primary_container.hsla())
                .row()
                .items_center()
                .justify_center()
                .child(icon(glyph, ICON_24_PX, p.primary)),
        )
        .child(
            div()
                .max_w(px(TEXT_MEASURE_PX))
                .text_center()
                .text_size(px(M3_TITLE_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(TEXT_MEASURE_PX))
                .text_center()
                .text_size(px(TEXT_12_5_PX))
                .line_height(px(LEADING_17_PX))
                .text_color(p.on_surface_variant.hsla())
                .child(mandara_ui::bidi::paragraph(caption.into())),
        )
}

/// One binding row, the anatomy both tabs share: the chord as key-caps at
/// the start, the action and a meta line, then trailing actions. The caller
/// owns the gutter, press handling and the cell it sits in.
pub(super) struct BindingRow {
    id: gpui::ElementId,
    chord: AnyElement,
    title: AnyElement,
    meta: Option<AnyElement>,
    trailing: Vec<AnyElement>,
    tone: Option<Color>,
    selected: bool,
}

impl BindingRow {
    pub(super) fn new(
        id: impl Into<gpui::ElementId>,
        chord: impl IntoElement,
        title: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            chord: chord.into_any_element(),
            title: title.into_any_element(),
            meta: None,
            trailing: Vec::new(),
            tone: None,
            selected: false,
        }
    }

    /// A second line under the title (a location, a kind, badges).
    pub(super) fn meta(mut self, meta: impl IntoElement) -> Self {
        self.meta = Some(meta.into_any_element());
        self
    }

    /// A control at the row's end.
    pub(super) fn trailing(mut self, el: impl IntoElement) -> Self {
        self.trailing.push(el.into_any_element());
        self
    }

    /// A tinted row: a conflict, a warning.
    pub(super) fn tone(mut self, tone: Color) -> Self {
        self.tone = Some(tone);
        self
    }

    /// The current row of the list gets the accent ring.
    pub(super) fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    pub(super) fn render(self, p: &MandaraPalette) -> gpui::Stateful<gpui::Div> {
        let bg = self
            .tone
            .map_or(p.surface_container, |tone| tone.with_alpha(ALPHA_10));
        div()
            .id(self.id)
            .w_full()
            .min_h(px(M3_ROW_MIN_H_PX))
            .px(px(SPACE_12_PX))
            .py(px(SPACE_8_PX))
            .rounded(px(SHAPE_LG_PX))
            .border_2()
            .border_color(if self.selected {
                p.primary.hsla()
            } else {
                gpui::transparent_black()
            })
            .row()
            .items_center()
            .gap(px(SPACE_12_PX))
            .bg(bg.hsla())
            .hover(|style| style.bg(p.surface_container_high.hsla()))
            .child(
                div()
                    .w(px(CHORD_COL_W_PX))
                    .min_w(px(DIM_120_PX))
                    .max_w(px(DIM_200_PX))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .child(self.chord),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_3_PX))
                    .child(self.title)
                    .children(self.meta),
            )
            .children(self.trailing)
    }
}

impl StudioView {
    pub fn show_shortcuts_tab(&mut self, tab: ShortcutsTab, cx: &mut Context<Self>) {
        self.show(crate::registry::Section::Shortcuts, cx);
        self.shortcuts_tab = tab;
        self.native_shortcuts.release();
        cx.notify();
    }

    /// The page's one expressive moment: a tonal hero whose tab choice is a
    /// connected segmented pill group (the chosen segment becomes a full
    /// pill, its neighbours keep the inner corners of one object).
    fn shortcut_hero(
        &mut self,
        p: &MandaraPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focus = window
            .use_keyed_state(
                SharedString::from("shortcut-tabs-focus"),
                cx,
                |_, cx| cx.focus_handle(),
            )
            .read(cx)
            .clone();
        let rtl = mandara_ui::bidi::rtl();
        let count = ShortcutsTab::ALL.len();
        let mut group = div()
            .w_full()
            .max_w(px(DIM_380_PX))
            .row()
            .gap(px(SPACE_3_PX))
            .p(px(SPACE_3_PX))
            .rounded_full()
            .bg(p.surface_container_low.hsla());
        for (at, tab) in ShortcutsTab::ALL.into_iter().enumerate() {
            let chosen = tab == self.shortcuts_tab;
            let corners =
                connected_corners(Place::in_reading_order(at, count, rtl), chosen, SEGMENT_H_PX);
            group = group.child(
                div()
                    .id(SharedString::from(format!("shortcut-tab-{}", tab.slug())))
                    .h(px(SEGMENT_H_PX))
                    .flex_1()
                    .min_w(px(0.0))
                    .row()
                    .items_center()
                    .justify_center()
                    .gap(px(SPACE_8_PX))
                    .with_corners(corners)
                    .cursor_pointer()
                    .aria_selected(chosen)
                    .aria_position_in_set(at + 1)
                    .aria_size_of_set(count)
                    .text_size(px(TEXT_12_5_PX))
                    .when(chosen, |el| {
                        el.bg(p.primary.hsla())
                            .text_color(p.on_primary.hsla())
                            .font_weight(FontWeight::MEDIUM)
                    })
                    .when(!chosen, |el| {
                        el.text_color(p.on_surface_variant.hsla())
                            .hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_8).hsla()))
                    })
                    .active(|s| s.rounded(px(SHAPE_MD_PX)))
                    .child(icon(
                        tab.icon(),
                        ICON_16_PX,
                        if chosen { p.on_primary } else { p.on_surface_variant },
                    ))
                    .child(tab.label())
                    .on_click(cx.listener(move |view, _: &gpui::ClickEvent, _, cx| {
                        view.shortcuts_tab = tab;
                        view.capturing = None;
                        view.native_shortcuts.release();
                        super::keybind_conflicts::release(cx);
                        cx.notify();
                    })),
            );
        }
        let focus_ring = p.primary.hsla();
        let strip = div()
            .id("shortcut-tabs")
            .track_focus(&focus)
            .tab_index(0)
            .aria_label(t("Keyboard Shortcuts"))
            .rounded_full()
            .border_2()
            .border_color(gpui::transparent_black())
            .focus_visible(move |style| style.border_color(focus_ring))
            // ← → in reading order, Home and End: the same navigation the
            // underlined page tabs offer.
            .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, _, cx| {
                let modifiers = event.keystroke.modifiers;
                if modifiers.control || modifiers.alt || modifiers.platform || modifiers.shift {
                    return;
                }
                let count = ShortcutsTab::ALL.len();
                let at = ShortcutsTab::ALL
                    .iter()
                    .position(|tab| *tab == view.shortcuts_tab)
                    .unwrap_or_default();
                let rtl = mandara_ui::bidi::rtl();
                let next = match event.keystroke.key.as_str() {
                    "left" => Some(if rtl { (at + 1) % count } else { (at + count - 1) % count }),
                    "right" => Some(if rtl { (at + count - 1) % count } else { (at + 1) % count }),
                    "up" => Some((at + count - 1) % count),
                    "down" => Some((at + 1) % count),
                    "home" => Some(0),
                    "end" => Some(count - 1),
                    _ => None,
                };
                let Some(next) = next else { return };
                view.shortcuts_tab = ShortcutsTab::ALL[next];
                view.capturing = None;
                view.native_shortcuts.release();
                super::keybind_conflicts::release(cx);
                cx.notify();
                cx.stop_propagation();
            }))
            .child(group);
        let wash = mandara_core::oklab_gradient(
            M3_HERO_GRADIENT_DEG,
            p.primary_container,
            p.primary_container.mix(p.tertiary, ALPHA_18),
        );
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
                    .flex_col()
                    .gap(px(SPACE_14_PX))
                    .child(
                        div()
                            .row()
                            .items_center()
                            .gap(px(SPACE_12_PX))
                            .child(
                                div()
                                    .flex_none()
                                    .size(px(HERO_SEAT_PX))
                                    .rounded(px(SHAPE_LG_PX))
                                    .bg(p.primary.with_alpha(ALPHA_14).hsla())
                                    .row()
                                    .items_center()
                                    .justify_center()
                                    .child(icon("keyboard", ICON_24_PX, p.primary)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .row()
                                    .flex_col()
                                    .gap(px(SPACE_3_PX))
                                    .child(
                                        div()
                                            .text_size(px(M3_EYEBROW_PX))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.primary.hsla())
                                            .child(t("Keyboard Shortcuts")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(TEXT_12_5_PX))
                                            .line_height(px(LEADING_17_PX))
                                            .text_color(p.on_surface_variant.hsla())
                                            .child(mandara_ui::bidi::paragraph(t(
                                                "Key bindings for Mandara and your compositor",
                                            ))),
                                    ),
                            ),
                    )
                    .child(strip),
            )
            .into_any_element()
    }

    pub(super) fn shortcuts_page(
        &mut self,
        cfg: &ShellConfig,
        p: &MandaraPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hero = self.shortcut_hero(p, window, cx);
        if !window.is_visible() {
            self.native_shortcuts.release();
            super::keybind_conflicts::release(cx);
            return hero;
        }
        let body = match self.shortcuts_tab {
            ShortcutsTab::Mandara => self.shortcuts(cfg, p, cx),
            ShortcutsTab::Compositor => self.compositor_shortcuts(cfg, p, window, cx),
        };
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_18_PX))
            .w_full()
            .min_h(px(0.0))
            .when(self.shortcuts_tab == ShortcutsTab::Compositor, |el| el.flex_1())
            .child(hero)
            .child(body)
            .into_any_element()
    }

    fn native_scan(&mut self, cfg: &ShellConfig, cx: &mut Context<Self>) {
        let state = &mut self.native_shortcuts;
        if !state.visible {
            return;
        }
        if state.requests.desired().map(Vec::as_slice) != Some(cfg.compositor.keybinds.as_slice()) {
            let keys = cfg.compositor.keybinds.clone();
            state.requests.set(Some(keys));
        }
        let Some(request) = state.requests.begin() else {
            return;
        };
        state.loading = true;
        let keys = request.key.clone();
        cx.spawn(async move |view, cx| {
            let result = mandara_services::runtime::unblock(move || {
                let session = shortcuts::load()?;
                let rows = rows::build(&session, &keys);
                Ok::<_, anyhow::Error>((session, rows))
            })
            .await;
            let _ = view.update(cx, |view, cx| {
                let state = &mut view.native_shortcuts;
                if state.requests.finish(request) {
                    state.loading = false;
                    match result {
                        Ok((session, rows)) => {
                            state.data = Some(Rc::new(Data::new(session, rows)));
                            state.refilter();
                        }
                        Err(error) => state.message = Some((false, format!("{error:#}"))),
                    }
                }
                let cfg = mandara_ui::state::config(cx).read(cx).snapshot();
                view.native_scan(&cfg, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn native_select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.native_shortcuts.busy || self.native_shortcuts.draft.as_ref().is_some_and(|draft| draft.dirty(cx)) {
            return;
        }
        let Some(data) = &self.native_shortcuts.data else {
            return;
        };
        let Some(row) = data.rows.get(index) else {
            return;
        };
        let source = &data.session.scan.sources[row.source];
        let binding = source.bindings[row.binding].clone();
        let Some(id) = source.binding_id(row.binding) else {
            return;
        };
        self.native_shortcuts.cursor = self
            .native_shortcuts
            .filtered
            .iter()
            .position(|candidate| *candidate == index)
            .unwrap_or_default();
        let mono = mandara_ui::fonts::fonts(cx).mono.clone();
        let fields = binding
            .fields
            .iter()
            .map(|field| {
                if binding.read_only.is_some() || field.read_only.is_some() {
                    return None;
                }
                let view = cx.entity().downgrade();
                Some(cx.new(|cx| {
                    let mut input = TextField::new(
                        field.value.clone(),
                        t("Value"),
                        true,
                        Rc::new(move |_, _, cx| {
                            let _ = view.update(cx, |_, cx| cx.notify());
                        }),
                        cx,
                    )
                    .parent_commits();
                    input.set_font(Some(mono.clone()), Some(TEXT_12_5_PX));
                    input
                }))
            })
            .collect();
        self.native_shortcuts.detail_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        self.native_shortcuts.draft = Some(Draft {
            id,
            binding,
            fields,
        });
        let first = self
            .native_shortcuts
            .draft
            .as_ref()
            .and_then(|draft| draft.fields.iter().flatten().next())
            .cloned();
        if let Some(input) = first {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    fn native_save(&mut self, undo: bool, cx: &mut Context<Self>) {
        if self.native_shortcuts.busy || undo && self.native_shortcuts.available_undo().is_none() {
            return;
        }
        let Some(query) = cx.try_global::<ShellQuery>().cloned() else {
            self.native_shortcuts.message = Some((
                false,
                t("Connect to the running shell before saving shortcuts.").into(),
            ));
            cx.notify();
            return;
        };
        let request = if undo {
            let Some(edit) = self.native_shortcuts.available_undo() else {
                return;
            };
            SaveRequest::Undo(edit.clone())
        } else {
            let Some(draft) = &self.native_shortcuts.draft else {
                return;
            };
            if draft.binding.read_only.is_some() {
                return;
            }
            SaveRequest::Values(
                draft.id.clone(),
                draft
                    .fields
                    .iter()
                    .zip(&draft.binding.fields)
                    .map(|(input, field)| {
                        input.as_ref().map_or_else(
                            || field.value.clone(),
                            |input| input.read(cx).value.clone(),
                        )
                    })
                    .collect(),
            )
        };
        self.native_shortcuts.busy = true;
        self.native_shortcuts.message = None;
        cx.spawn(async move |view, cx| {
            let result = mandara_services::runtime::unblock(move || {
                let preferences = || {
                    let value = (query.0)(vec![
                        "compositor".into(),
                        "shortcuts".into(),
                        "state".into(),
                    ])
                    .map_err(|error| anyhow::anyhow!("{error}"))?;
                    serde_json::from_value(value).map_err(Into::into)
                };
                match request {
                    SaveRequest::Values(id, values) => shortcuts::save(&id, &values, &preferences),
                    SaveRequest::Undo(edit) => shortcuts::undo(&edit, &preferences),
                }
                .map_err(|error| format!("{error:#}"))
            })
            .await;
            let _ = view.update(cx, |view, cx| {
                let state = &mut view.native_shortcuts;
                state.busy = false;
                match result {
                    Ok(saved) => {
                        state.undo = saved.undo;
                        state.draft = None;
                        state.message = Some((
                            true,
                            if undo {
                                t("Shortcuts restored.")
                            } else {
                                t("Shortcuts saved.")
                            }
                            .into(),
                        ));
                        state.requests.refresh();
                    }
                    Err(error) => state.message = Some((false, error)),
                }
                let cfg = mandara_ui::state::config(cx).read(cx).snapshot();
                view.native_scan(&cfg, cx);
                cx.notify();
            });
        })
        .detach();
    }
}

fn row_target(current: usize, count: usize, page: usize, key: &str) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let page = if page == 0 { PAGE_ROWS } else { page };
    let last = count - 1;
    let current = current.min(last);
    match key {
        "up" => Some(current.saturating_sub(1)),
        "down" => Some((current + 1).min(last)),
        "home" => Some(0),
        "end" => Some(last),
        "pageup" => Some(current.saturating_sub(page)),
        "pagedown" => Some(current.saturating_add(page).min(last)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_config::keybinds;

    #[test]
    fn narrow_windows_keep_the_list_or_editor_at_full_height() {
        assert_eq!(workspace_layout(DIM_1000_PX, false), WorkspaceLayout::Split);
        assert_eq!(workspace_layout(DIM_1000_PX, true), WorkspaceLayout::Split);
        assert_eq!(workspace_layout(DIM_420_PX, false), WorkspaceLayout::List);
        assert_eq!(workspace_layout(DIM_420_PX, true), WorkspaceLayout::Editor);
    }

    #[test]
    fn keyboard_navigation_reaches_offscreen_bindings_and_clamps_after_filtering() {
        assert_eq!(row_target(0, 4096, PAGE_ROWS, "end"), Some(4095));
        assert_eq!(row_target(4095, 4096, PAGE_ROWS, "down"), Some(4095));
        assert_eq!(row_target(4095, 2, PAGE_ROWS, "up"), Some(0));
        assert_eq!(row_target(0, 4096, PAGE_ROWS, "pagedown"), Some(4));
        assert_eq!(row_target(4, 4096, PAGE_ROWS, "pageup"), Some(0));
        assert_eq!(row_target(0, 0, PAGE_ROWS, "home"), None);
        assert_eq!(row_target(0, 4096, 12, "pagedown"), Some(12));
        assert_eq!(row_target(100, 4096, 12, "pageup"), Some(88));
        assert_eq!(row_target(0, 4096, 0, "pagedown"), Some(PAGE_ROWS));
    }

    #[test]
    fn hiding_releases_scan_data_without_cancelling_a_save_or_losing_the_user_draft() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wm.toml");
        std::fs::write(&path, "[keybinds]\nspawn_terminal='Super+T'\n").unwrap();
        let session = Session {
            environment: Default::default(),
            primary_mod_is_alt: false,
            target: mandara_config::compositor::Target::Aqueous,
            root: path.clone(),
            scan: keybinds::scan_from(mandara_config::compositor::Target::Aqueous, &path),
        };
        let id = session.scan.sources[0].binding_id(0).unwrap();
        let binding = session.scan.sources[0].bindings[0].clone();
        let mut editor = Editor {
            data: Some(Rc::new({ let rows = rows::build(&session, &[]); Data::new(session, rows) })),
            draft: Some(Draft {
                id: id.clone(),
                binding,
                fields: vec![None, None],
            }),
            undo: Some(Undo::Native(mandara_config::keybinds::UndoEdit {
                id,
                values: vec!["spawn_terminal".into(), "Super+T".into()],
            })),
            busy: true,
            visible: true,
            ..Default::default()
        };
        editor.requests.set(Some(Vec::new()));
        let reply = editor.requests.begin().unwrap();
        editor.release();
        assert!(editor.data.is_none() && editor.filtered.is_empty() && !editor.visible);
        assert!(editor.draft.is_some() && editor.undo.is_some() && editor.busy);
        assert!(editor.available_undo().is_none());
        assert!(!editor.requests.finish(reply));
        assert!(editor.requests.begin().is_none());
        editor.busy = false;
        assert!(editor.available_undo().is_none());
        assert!(editor.draft.is_some());
        editor.draft = None;
        assert!(editor.available_undo().is_some());
        editor.busy = true;
        assert!(editor.available_undo().is_none());
    }
}
