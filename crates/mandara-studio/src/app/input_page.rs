//! Studio → Input: keyboard layouts (order, variants, the switch shortcut,
//! the bar's short labels), repeat and Num Lock, mouse and touchpad
//! (acceleration, speed, natural scrolling, tapping…) and
//! focus-follows-pointer. The cursor theme, size and hiding moved to
//! Themes → Cursor (`cursor_page.rs`); a card here links there.
//!
//! Everything is written to the compositor drop-in Mandara owns
//! (`[compositor.input]` → `mango.conf` / `niri.kdl` `input {}` /
//! `hyprland.conf` `input {}`), never to your own compositor file; "Your
//! config" keeps whatever your file says.
//!
//! M3E: the keyboard layouts are the page's one expressive moment, a tonal
//! hero of keycaps (the default filled in the accent, every layout with its
//! bar label) over a search pill that adds another; the settings below are
//! calm sections (Keyboard, Pointer, Focus) of grouped cards.

use mandara_ui::bidi::Bidi as _;
use std::rc::Rc;

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, Global, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use mandara_config::ShellConfig;
use mandara_config::compositor::Target;
use mandara_config::input::{self, KeyboardLayout, XkbCatalog};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk, tr};
use mandara_theme::MandaraPalette;
use mandara_ui::icons::icon;
use mandara_ui::plugins::input_devices;
use mandara_ui::plugins::lifecycle::is_on;
use mandara_ui::state::update_config;
use serde_json::Value;

use super::StudioView;
use super::choice;
use super::compositor_page::{badge, button, chip, heading, target_name, tip};
use super::expressive;
use super::form;
use crate::registry::system_settings::{FOCUS, KEYBOARD, MOUSE, TOUCHPAD};
use crate::registry::{self, Control, Section, Setting};
use crate::tokens::*;

/// Layout search results shown at once.
const SEARCH_RESULTS: usize = 8;
/// Common layout-switch shortcuts first (the rest via search).
const SWITCH_SHORTCUTS: &[(&str, &str)] = &[
    ("grp:alt_shift_toggle", tk("Alt+Shift")),
    ("grp:win_space_toggle", tk("Super+Space")),
    ("grp:ctrl_shift_toggle", tk("Ctrl+Shift")),
    ("grp:caps_toggle", tk("Caps Lock")),
    ("grp:alt_space_toggle", tk("Alt+Space")),
    ("grp:shifts_toggle", tk("Both Shift keys")),
];
/// The bar label field's width.
const LABEL_FIELD_W_PX: f32 = 90.0;
/// A tonal settings card's inner padding.
const CARD_PAD_PX: f32 = SPACE_16_PX;
/// A setting row's side padding inside its card.
const ROW_PAD_X_PX: f32 = SPACE_8_PX;
/// Below this control room a slider (or a text field) stacks under its
/// label: the label's least width, the slider, its readout and the gaps
/// between them don't fit beside each other.
const BESIDE_MIN_PX: f32 = DIM_200_PX + SPACE_16_PX + DIM_220_PX + SPACE_12_PX + DIM_76_PX;
/// Keys of the bar label fields (`kb-label-<n>`) and the layout search.
const LABEL_FIELD_KEY: &str = "kb-label-";
const SEARCH_KEY: &str = "kb-search";

const INPUT_GATE: super::plugin_gate::Gate = super::plugin_gate::Gate {
    will: &[
        tk("Lets you add and order keyboard layouts, and set key repeat and Num Lock"),
        tk("Sets the speed, scrolling and taps of your mouse and touchpad"),
    ],
    wont: &[tk("Change how your keyboard, mouse or touchpad behaves when you switch it off")],
};

/// The xkb catalog with its lower-case search text, built once on the
/// page's first open.
struct LayoutIndex {
    catalog: XkbCatalog,
    /// Per layout: its name and description.
    heads: Vec<String>,
    /// Per layout: its variants' names and descriptions (finds
    /// “ergoarabic” under Arabic).
    variants: Vec<String>,
}

impl LayoutIndex {
    fn new(catalog: XkbCatalog) -> LayoutIndex {
        let heads = catalog.layouts.iter().map(|l| format!("{}\n{}", l.name, l.description).to_lowercase()).collect();
        let variants = catalog
            .layouts
            .iter()
            .map(|l| {
                let mut text = String::new();
                for v in &l.variants {
                    text.push_str(&v.name);
                    text.push('\n');
                    text.push_str(&v.description);
                    text.push('\n');
                }
                text.to_lowercase()
            })
            .collect();
        LayoutIndex { catalog, heads, variants }
    }

    /// Layouts matching `q` (lower case): by name or description first,
    /// then by one of their variants.
    fn search<'a>(&'a self, q: &'a str) -> impl Iterator<Item = &'a input::XkbLayout> + 'a {
        let by = move |keys: &'a [String], skip: Option<&'a [String]>| {
            keys.iter().enumerate().filter(move |(i, k)| k.contains(q) && skip.is_none_or(|s| !s[*i].contains(q))).map(|(i, _)| &self.catalog.layouts[i])
        };
        by(&self.heads, None).chain(by(&self.variants, Some(&self.heads)))
    }
}

#[derive(Default)]
struct InputStudio {
    catalog: Option<Rc<LayoutIndex>>,
    /// Layout picked in the search, choosing its variant.
    picking: Option<String>,
    /// The Mouse card's fold, once the user chose: `None` follows whether a
    /// mouse is attached.
    mouse_folded: Option<bool>,
}
impl Global for InputStudio {}

fn st(cx: &mut gpui::App) -> &mut InputStudio {
    cx.default_global::<InputStudio>()
}

fn running() -> Option<Target> {
    mandara_compositor::detected().map(mandara_compositor::CompositorKind::target)
}

/// A section eyebrow: the small primary label naming a block above its
/// cards (M3's label-small).
fn eyebrow(label: impl Into<SharedString>, p: &MandaraPalette) -> Div {
    div().px(px(SPACE_4_PX)).text_size(px(M3_EYEBROW_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary.hsla()).child(mandara_ui::bidi::paragraph(label.into()))
}

/// Whether `setting` is the On / Off / Your config choice, drawn as a switch.
fn is_tri(setting: &Setting) -> bool {
    matches!(&setting.control, Control::Choice(options) if options.len() == 3 && options[0].0 == "null" && options[1].0 == "true" && options[2].0 == "false")
}

/// A tonal card of settings rows, optionally with a header (the Pointer
/// cards' title, state and controls) at its top.
fn input_card(header: Option<AnyElement>, rows: AnyElement, p: &MandaraPalette) -> Div {
    div()
        .w_full()
        .rounded(px(SHAPE_XL_PX))
        .bg(p.surface_container_low.hsla())
        .p(px(CARD_PAD_PX))
        .row()
        .flex_col()
        .gap(px(SPACE_4_PX))
        .when_some(header, |el, header| el.child(header))
        .child(rows)
}

/// Where the settings are written as the shell runs now: a quiet caption,
/// not a card, so it never competes with the hero.
fn status_note(text: String, p: &MandaraPalette) -> Div {
    div()
        .w_full()
        .px(px(SPACE_4_PX))
        .row()
        .items_center()
        .gap(px(SPACE_8_PX))
        .child(icon("info", ICON_14_PX, p.on_surface_variant))
        .child(div().flex_1().min_w(px(0.0)).text_size(px(TEXT_12_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(text)))
}

impl StudioView {
    fn input_catalog(cx: &mut Context<Self>) -> Rc<LayoutIndex> {
        if let Some(c) = st(cx).catalog.clone() {
            return c;
        }
        let c = Rc::new(LayoutIndex::new(input::xkb_catalog()));
        st(cx).catalog = Some(c.clone());
        c
    }

    /// The Input devices plugin was switched off or removed: let go of the
    /// layout catalog, a half-made choice and the layout fields.
    pub(super) fn release_input(&mut self, cx: &mut Context<Self>) {
        *st(cx) = InputStudio::default();
        self.list_fields.retain(|k, _| !k.starts_with(LABEL_FIELD_KEY));
        form::discard(SEARCH_KEY, cx);
    }

    pub(super) fn input_page(&mut self, cfg: &ShellConfig, p: &MandaraPalette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !is_on(input_devices::ID, cx) {
            let gate = self.plugin_gate(input_devices::ID, &INPUT_GATE, p, window, cx);
            // The cursor is the Cursor themes plugin's: its link stays.
            let cursor = self.input_cursor_link(cfg, p, cx);
            return div().row().flex_col().gap(px(SPACE_26_PX)).child(gate).child(cursor).into_any_element();
        }
        let group = |g: &str| -> Vec<&'static Setting> { registry::in_section(Section::Input).filter(|s| s.group == g).collect() };
        let live = running();
        let status = match (live, live.and_then(Target::settings_elsewhere)) {
            (_, Some(note)) => tr(note),
            (Some(t), None) => tf("Written to Mandara's {compositor} drop-in; “Your config” keeps your own setting.", &[("compositor", &target_name(t))]),
            (None, _) => {
                let targets = Target::ALL.into_iter().filter(|t| mandara_config::input::INPUT_OPTIONS.iter().any(|(_, support)| support[t.index()]));
                tf("Saved now; applied the next time Mandara runs under a supported compositor ({compositors}).", &[("compositors", &targets.map(Target::name).collect::<Vec<_>>().join(", "))])
            }
        };
        // The width a row's control works with: its card, less both paddings.
        let room = |card_w: f32| (card_w - 2.0 * (CARD_PAD_PX + ROW_PAD_X_PX)).max(0.0);
        let column = self.page.column_w;
        let layouts = self.input_layouts(cfg, p, cx);
        let keyboard_list = group(KEYBOARD);
        let keyboard = self.input_section(KEYBOARD, &keyboard_list, room(column), cfg, p, cx);
        // Mouse and touchpad in one column, each card full width (two columns
        // squeezed them in a narrow window). The mouse card folds away on a
        // machine without a mouse, unless the user unfolded it.
        let has_mouse = mandara_services::input_devices::mouse_connected();
        let folded = st(cx).mouse_folded.unwrap_or(!has_mouse);
        let mouse_list = group(MOUSE);
        let touchpad_list = group(TOUCHPAD);
        let mouse = self.input_device_card(MOUSE, &mouse_list, room(column), Some((folded, has_mouse)), cfg, p, cx);
        let touchpad = self.input_device_card(TOUCHPAD, &touchpad_list, room(column), None, cfg, p, cx);
        let pointing = div().w_full().row().flex_col().gap(px(SPACE_14_PX)).child(mouse).child(touchpad);
        let cursor = self.input_cursor_link(cfg, p, cx);
        let focus_list = group(FOCUS);
        let focus = self.input_section(FOCUS, &focus_list, room(column), cfg, p, cx);
        div()
            .row()
            .flex_col()
            .gap(px(GROUP_SECTION_GAP_PX))
            .child(status_note(status, p))
            .child(layouts)
            .child(keyboard)
            .child(div().w_full().row().flex_col().gap(px(GROUP_HEADER_GAP_PX)).child(eyebrow(t("Pointer"), p)).child(pointing).child(cursor))
            .child(focus)
            .into_any_element()
    }

    /// One settings block: its eyebrow (with the group's Reset when anything
    /// changed) over a calm tonal card of rows.
    fn input_section(&mut self, title: &'static str, list: &[&Setting], width: f32, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> Div {
        let reset = self.group_reset(title, list, cfg, p, cx);
        let rows = self.input_rows(list, width, cfg, p, cx).into_any_element();
        div()
            .w_full()
            .row()
            .flex_col()
            .gap(px(GROUP_HEADER_GAP_PX))
            .child(div().row().items_center().gap(px(SPACE_8_PX)).child(eyebrow(t(title), p)).child(div().flex_1()).children(reset))
            .child(input_card(None, rows, p))
    }

    /// A Pointer card (Mouse / Touchpad): its title, the group's Reset and its
    /// rows. `fold` (the mouse) adds a fold button and, with no mouse
    /// attached, says so; a folded card keeps only its header.
    fn input_device_card(&mut self, title: &'static str, list: &[&Setting], width: f32, fold: Option<(bool, bool)>, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> Div {
        let reset = self.group_reset(title, list, cfg, p, cx);
        let has_mouse = fold.is_none_or(|(_, has_mouse)| has_mouse);
        let folded = fold.is_some_and(|(folded, _)| folded);
        let rows = if folded { div().into_any_element() } else { self.input_rows(list, width, cfg, p, cx).into_any_element() };
        let header = div()
            .row()
            .items_center()
            .gap(px(SPACE_8_PX))
            .pb(px(SPACE_4_PX))
            .child(div().text_size(px(M3_TITLE_PX)).font_weight(FontWeight::SEMIBOLD).child(tr(title)))
            .when(!has_mouse, |el| el.child(div().text_size(px(TEXT_12_5_PX)).text_color(p.on_surface_variant.hsla()).child(t("No mouse connected"))))
            .child(div().flex_1())
            .children(reset)
            .when_some(fold, |el, (folded, _)| {
                el.child(
                    div()
                        .id("input-mouse-fold")
                        .size(px(DIM_32_PX))
                        .flex_none()
                        .rounded_full()
                        .row()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_8).hsla()))
                        .child(icon(if folded { "chevron-down" } else { "chevron-up" }, ICON_16_PX, p.on_surface_variant))
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            st(cx).mouse_folded = Some(!folded);
                            cx.notify();
                        })),
                )
            });
        input_card(Some(header.into_any_element()), rows, p)
    }

    /// A group's registry rows as one column.
    fn input_rows(&mut self, list: &[&Setting], width: f32, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> Div {
        let mut rows = div().row().flex_col().gap(px(SPACE_3_PX));
        for &setting in list {
            rows = rows.child(self.input_row(setting, width, cfg, p, cx));
        }
        rows
    }

    /// One setting row: label and help at the reading start, its control at
    /// the end. A switch makes the whole row the target; choices and the
    /// wide controls on a narrow card sit under the label, full width.
    fn input_row(&mut self, setting: &Setting, width: f32, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let locked = registry::locked(setting, cfg);
        let help = registry::note(setting, cfg).unwrap_or(setting.help);
        let text = |lock: Option<&'static str>| {
            div()
                .flex_1()
                .min_w(px(DIM_200_PX))
                .max_w(px(TEXT_MEASURE_PX))
                .row()
                .flex_col()
                .gap(px(SPACE_3_PX))
                .child(div().text_size(px(TEXT_15_PX)).font_weight(FontWeight::MEDIUM).child(mandara_ui::bidi::paragraph(tr(setting.label))))
                .when(!help.is_empty(), |el| {
                    el.child(div().text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(tr(help))))
                })
                .when_some(lock, |el, note| {
                    el.child(div().text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(tr(note))))
                })
        };
        // A binary setting (a plain toggle, or On / Off / Your config): one
        // switch, and the whole row toggles it.
        if matches!(&setting.control, Control::Toggle) || is_tri(setting) {
            let value = registry::get(cfg, setting);
            let on = value.as_bool().unwrap_or(false);
            let next = match locked {
                Some(_) => on.then_some(false),
                None => Some(!on),
            };
            let toggle = next.map(|next| {
                let setting = setting.clone();
                cx.listener(move |this, _: &ClickEvent, _, cx| this.apply(&setting, Value::from(next), cx))
            });
            // A set row can go back to "Your config" (its default) without
            // resetting the whole group: a quiet ×, as the sliders have.
            let reset = (!value.is_null() && registry::default_value(setting).is_null()).then(|| {
                let setting = setting.clone();
                div()
                    .id(SharedString::from(format!("rs{}", setting.path)))
                    .size(px(DIM_32_PX))
                    .flex_none()
                    .rounded_full()
                    .row()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_8).hsla()))
                    .tooltip(tip(t("Your config"), p))
                    .child(icon("close", ICON_14_PX, p.on_surface_variant))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.apply(&setting, Value::Null, cx);
                    }))
            });
            return div()
                .id(SharedString::from(format!("input-row-{}", setting.path)))
                .w_full()
                .min_h(px(M3_ROW_MIN_H_PX))
                .px(px(ROW_PAD_X_PX))
                .py(px(SPACE_10_PX))
                .rounded(px(SHAPE_MD_PX))
                .row()
                .items_center()
                .justify_between()
                .gap(px(SPACE_16_PX))
                .when(toggle.is_some(), |el| el.cursor_pointer().hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_6).hsla())))
                .when_some(toggle, |el, toggle| el.on_click(toggle))
                .child(text(locked))
                .child(
                    div()
                        .flex_none()
                        .row()
                        .items_center()
                        .gap(px(SPACE_4_PX))
                        .child(
                            div()
                                // The same id a Toggle at this path has: it is one now.
                                .id(SharedString::from(format!("t{}", setting.path)))
                                .flex_none()
                                .when(locked.is_some(), |el| el.opacity(ALPHA_45))
                                // The inherited state has no pill of its own: a tooltip says it.
                                .when(value.is_null(), |el| el.tooltip(tip(t("Your config"), p)))
                                .child(expressive::switch(on, p)),
                        )
                        .children(reset),
                )
                .into_any_element();
        }
        let under = self.stack_rows || matches!(&setting.control, Control::Choice(_)) || width < BESIDE_MIN_PX;
        // An unset optional number: one Override pill, no "Your config"
        // prefix (the note above the page says where values come from).
        let override_pill = match &setting.control {
            Control::OptionalSlider { default, .. } if registry::get(cfg, setting).is_null() => {
                let default = *default;
                let setting = setting.clone();
                Some(
                    div()
                        .id(SharedString::from(format!("ov{}", setting.path)))
                        .h(px(DIM_32_PX))
                        .px(px(SPACE_12_PX))
                        .rounded_full()
                        .row()
                        .items_center()
                        .gap(px(SPACE_6_PX))
                        .cursor_pointer()
                        .bg(p.primary.with_alpha(ALPHA_14).hsla())
                        .text_color(p.primary.hsla())
                        .text_size(px(TEXT_12_5_PX))
                        .font_weight(FontWeight::MEDIUM)
                        .hover(|s| s.bg(p.primary.with_alpha(ALPHA_22).hsla()))
                        .child(icon("plus", ICON_12_PX, p.primary))
                        .child(t("Override"))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.apply(&setting, Value::from(default), cx))),
                )
            }
            _ => None,
        };
        let control = match locked {
            Some(reason) => {
                div().max_w(px(DIM_260_PX)).text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.with_alpha(ALPHA_45).hsla()).child(mandara_ui::bidi::paragraph(tr(reason))).into_any_element()
            }
            None => match override_pill {
                Some(pill) => pill.into_any_element(),
                None => self.control(setting, choice::Room::under(width), cfg, p, cx),
            },
        };
        let row = div().id(SharedString::from(format!("input-row-{}", setting.path))).w_full().min_h(px(M3_ROW_MIN_H_PX)).px(px(ROW_PAD_X_PX)).py(px(SPACE_10_PX)).rounded(px(SHAPE_MD_PX));
        if under {
            row.flex_col().cross_start().gap(px(SPACE_8_PX)).child(text(None).w_full()).child(div().w_full().child(control)).into_any_element()
        } else {
            row.row().items_center().justify_between().gap(px(SPACE_16_PX)).child(text(None)).child(div().flex_none().child(control)).into_any_element()
        }
    }

    /// Keyboard layouts as the page's tonal hero: one keycap tile per layout
    /// (the default filled in the accent, every one with its bar label and
    /// its reorder / remove targets), the switch shortcut, and a search pill
    /// that adds another layout or one of its variants.
    fn input_layouts(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        if let Some(note) = running().and_then(Target::settings_elsewhere) {
            return div()
                .w_full()
                .rounded(px(SHAPE_XL_PX))
                .bg(p.surface_container_low.hsla())
                .p(px(SPACE_16_PX))
                .row()
                .items_center()
                .gap(px(SPACE_12_PX))
                .child(icon("info", ICON_16_PX, p.on_surface_variant))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(tr(note))))
                .into_any_element();
        }
        let kb = cfg.compositor.input.keyboard.clone();
        let index = Self::input_catalog(cx);
        let catalog = &index.catalog;
        let describe = |name: &str, variant: &str| -> String {
            let l = catalog.layouts.iter().find(|l| l.name == name);
            let base = l.map(|l| l.description.clone()).unwrap_or_else(|| name.to_string());
            if variant.is_empty() { base } else { l.and_then(|l| l.variants.iter().find(|v| v.name == variant).map(|v| v.description.clone())).unwrap_or_else(|| format!("{base} ({variant})")) }
        };
        let stack = self.stack_rows;
        let count = kb.layouts.len();

        // The active layouts: a keycap each, with its bar label and controls.
        let mut keys = div().row().flex_col().gap(px(SPACE_8_PX));
        if kb.layouts.is_empty() {
            let seat = div().size(px(DIM_48_PX)).flex_none().rounded(px(SHAPE_LG_PX)).bg(p.surface_container_high.hsla()).row().items_center().justify_center().child(icon(
                "keyboard",
                ICON_22_PX,
                p.on_surface_variant,
            ));
            keys = keys.child(
                div()
                    .w_full()
                    .rounded(px(SHAPE_LG_PX))
                    .bg(p.surface_container_low.hsla())
                    .p(px(SPACE_16_PX))
                    .row()
                    .items_center()
                    .gap(px(SPACE_14_PX))
                    .child(seat)
                    .child(div().flex_1().min_w(px(0.0)).child(heading(t("Your compositor's layouts"), t("Add a layout to manage them here; the first one is the default."), p))),
            );
        }
        for (i, l) in kb.layouts.iter().enumerate() {
            let label_key = l.layout.clone();
            let label = self.list_field(
                format!("{LABEL_FIELD_KEY}{i}"),
                kb.labels.get(&l.layout).map(String::as_str).unwrap_or_default(),
                t("Bar label"),
                Rc::new(move |c, v| {
                    let v = v.trim().to_string();
                    if v.is_empty() {
                        c.compositor.input.keyboard.labels.remove(&label_key);
                    } else {
                        c.compositor.input.keyboard.labels.insert(label_key.clone(), v);
                    }
                }),
                cx,
            );
            // A round pressable: reorder, or remove (the last one).
            let mover = |id: String, glyph: &'static str, to: Option<usize>, cx: &mut Context<Self>| {
                div()
                    .id(SharedString::from(id))
                    .size(px(M3_TOUCH_TARGET_PX))
                    .flex_none()
                    .rounded_full()
                    .row()
                    .items_center()
                    .justify_center()
                    .when(to.is_some(), |el| {
                        el.cursor_pointer()
                            .hover(move |s| s.bg(if glyph == "close" { p.urgent_coral.with_alpha(ALPHA_14).hsla() } else { p.on_surface.with_alpha(ALPHA_8).hsla() }))
                            .active(|s| s.bg(p.on_surface.with_alpha(ALPHA_12).hsla()))
                    })
                    .when(to.is_none(), |el| el.opacity(ALPHA_30))
                    .child(icon(glyph, ICON_16_PX, p.on_surface_variant))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Some(to) = to {
                            update_config(cx, move |c| {
                                let list = &mut c.compositor.input.keyboard.layouts;
                                match to {
                                    usize::MAX => {
                                        list.remove(i);
                                    }
                                    j => list.swap(i, j),
                                }
                            });
                            this.list_fields.retain(|k, _| !k.starts_with(LABEL_FIELD_KEY));
                        }
                    }))
            };
            let keycap = div()
                .flex_none()
                .h(px(M3_TOUCH_TARGET_PX))
                .min_w(px(DIM_48_PX))
                .max_w(px(DIM_96_PX))
                .px(px(SPACE_10_PX))
                .rounded(px(RADIUS_12_PX))
                .bg(if i == 0 { p.primary.hsla() } else { p.surface_container_high.hsla() })
                .border_b_1()
                .border_color(if i == 0 { p.on_primary.with_alpha(ALPHA_20).hsla() } else { p.on_surface.with_alpha(ALPHA_10).hsla() })
                .row()
                .items_center()
                .justify_center()
                .text_size(px(TEXT_17_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if i == 0 { p.on_primary.hsla() } else { p.on_surface.hsla() })
                .child(div().min_w(px(0.0)).truncate().child(l.layout.to_uppercase()));
            let text = div().flex_1().min_w(px(DIM_140_PX)).row().flex_col().cross_start().gap(px(SPACE_3_PX)).child(
                div()
                    .w_full()
                    .row()
                    .items_center()
                    .gap(px(SPACE_6_PX))
                    .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(TEXT_14_PX)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface.hsla()).child(describe(&l.layout, &l.variant)))
                    .when(i == 0, |el| el.child(expressive::badge(t("Default"), p.primary, p.on_primary))),
            );
            let label_pill = div()
                .id(SharedString::from(format!("kb-label-wrap-{i}")))
                .tooltip(tip(t("What the bar shows for this layout, e.g. EN or ع"), p))
                .h(px(M3_TOUCH_TARGET_PX))
                .px(px(SPACE_6_PX))
                .rounded_full()
                .bg(p.surface_container_high.hsla())
                .row()
                .items_center()
                .child(div().w(px(LABEL_FIELD_W_PX)).overflow_hidden().child(label));
            let controls = div()
                .flex_none()
                .max_w_full()
                .row()
                .flex_wrap()
                .items_center()
                .gap(px(SPACE_6_PX))
                .child(label_pill)
                .child(mover(format!("kb-up-{i}"), "arrow-up", (i > 0).then(|| i - 1), cx))
                .child(mover(format!("kb-down-{i}"), "arrow-down", (i + 1 < count).then_some(i + 1), cx))
                .child(mover(format!("kb-rm-{i}"), "close", Some(usize::MAX), cx));
            keys = keys.child(
                div()
                    .w_full()
                    .rounded(px(SHAPE_LG_PX))
                    .bg(p.surface_container_low.hsla())
                    .p(px(SPACE_8_PX))
                    .row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(SPACE_8_PX))
                    .when(stack, |el| el.flex_col().cross_start())
                    .child(keycap)
                    .child(text)
                    .child(controls),
            );
        }

        // Switch shortcut: the common chords as chips, "Your config" first.
        let current = kb.switch_shortcut.clone();
        let mut shortcuts: Vec<(String, String)> = SWITCH_SHORTCUTS.iter().map(|(o, l)| (o.to_string(), tr(l))).collect();
        if let Some(c) = current.as_ref().filter(|c| !shortcuts.iter().any(|(o, _)| o == *c)) {
            let d = catalog.switch_options.iter().find(|(o, _)| o == c).map(|(_, d)| d.clone()).unwrap_or_else(|| c.clone());
            shortcuts.push((c.clone(), d));
        }
        let switch_row = div()
            .w_full()
            .rounded(px(SHAPE_LG_PX))
            .bg(p.surface_container_low.hsla())
            .p(px(SPACE_12_PX))
            .row()
            .flex_col()
            .gap(px(SPACE_8_PX))
            .child(div().text_size(px(TEXT_12_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface_variant.hsla()).child(t("Switch layouts with")))
            .child(
                div()
                    .row()
                    .flex_wrap()
                    .gap(px(SPACE_6_PX))
                    .child(
                        chip("kb-switch-none", t("Your config"), current.is_none(), p)
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| update_config(cx, |c| c.compositor.input.keyboard.switch_shortcut = None))),
                    )
                    .children(shortcuts.into_iter().map(|(opt, label)| {
                        let active = current.as_deref() == Some(opt.as_str());
                        let o = opt.clone();
                        chip(SharedString::from(format!("kb-switch-{opt}")), label, active, p).on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            let o = o.clone();
                            update_config(cx, move |c| c.compositor.input.keyboard.switch_shortcut = Some(o));
                        }))
                    })),
            );

        // Add a layout: the search pill, then the layout (or its variants).
        let search = form::input("kb-search", t("Add a layout: search “arabic”, “german”, “dvorak”…"), false, cx);
        let query = form::value("kb-search", cx);
        let q = query.to_lowercase();
        let search_pill = div()
            .h(px(M3_SEARCH_H_PX))
            .px(px(M3_SEARCH_PAD_X_PX))
            .rounded_full()
            .bg(p.surface_container_high.hsla())
            .row()
            .items_center()
            .gap(px(SPACE_10_PX))
            .child(icon("search", ICON_16_PX, p.on_surface_variant))
            .child(div().flex_1().min_w(px(0.0)).child(search))
            .when(!query.is_empty(), |el| {
                el.child(
                    div()
                        .id("kb-search-clear")
                        .size(px(DIM_32_PX))
                        .flex_none()
                        .rounded_full()
                        .row()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_8).hsla()))
                        .child(icon("close", ICON_14_PX, p.on_surface_variant))
                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                            form::clear("kb-search", cx);
                            cx.notify();
                        })),
                )
            });
        let picking = st(cx).picking.clone();
        let mut results = div().row().flex_col().gap(px(SPACE_4_PX));
        if let Some(name) = picking {
            if let Some(l) = catalog.layouts.iter().find(|l| l.name == name) {
                // Variants only xkeyboard-config's extras list say so.
                let variants = std::iter::once((String::new(), t("Standard").to_string()))
                    .chain(l.variants.iter().map(|v| (v.name.clone(), if v.extra { tf("{variant} · extra", &[("variant", &v.description)]) } else { v.description.clone() })));
                results = results.child(
                    div()
                        .w_full()
                        .rounded(px(SHAPE_LG_PX))
                        .bg(p.surface_container_low.hsla())
                        .p(px(SPACE_12_PX))
                        .row()
                        .flex_col()
                        .gap(px(SPACE_8_PX))
                        .child(div().text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).child(tf("{layout}: choose a variant", &[("layout", &l.description)])))
                        .child(div().row().flex_wrap().gap(px(SPACE_6_PX)).children(variants.map(|(v, d)| {
                            let (name, v2) = (name.clone(), v.clone());
                            chip(SharedString::from(format!("kb-var-{name}-{v}")), d, false, p).on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                let entry = KeyboardLayout { layout: name.clone(), variant: v2.clone() };
                                update_config(cx, move |c| {
                                    if !c.compositor.input.keyboard.layouts.contains(&entry) {
                                        c.compositor.input.keyboard.layouts.push(entry);
                                    }
                                });
                                st(cx).picking = None;
                                form::clear("kb-search", cx);
                            }))
                        }))),
                );
            }
        } else if !q.is_empty() {
            let hits: Vec<&input::XkbLayout> = index.search(&q).take(SEARCH_RESULTS).collect();
            if !hits.is_empty() {
                let rows: Vec<AnyElement> = hits
                    .into_iter()
                    .map(|l| {
                        let name = l.name.clone();
                        div()
                            .id(SharedString::from(format!("kb-add-{}", l.name)))
                            .min_h(px(M3_ROW_MIN_H_PX))
                            .px(px(SPACE_12_PX))
                            .py(px(SPACE_6_PX))
                            .rounded(px(SHAPE_SM_PX))
                            .row()
                            .items_center()
                            .gap(px(SPACE_10_PX))
                            .cursor_pointer()
                            .hover(|s| s.bg(p.primary.with_alpha(ALPHA_8).hsla()))
                            .active(|s| s.rounded(px(SHAPE_MD_PX)))
                            .child(badge(l.name.clone(), p.on_surface_variant))
                            .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(TEXT_13_5_PX)).child(l.description.clone()))
                            .when(l.extra, |el| el.child(badge(t("Extra"), p.on_surface_variant)))
                            .when(!l.variants.is_empty(), |el| {
                                el.child(div().flex_none().text_size(px(TEXT_11_5_PX)).text_color(p.on_surface_variant.hsla()).child(tf("{count} variants", &[("count", &l.variants.len())])))
                            })
                            .child(icon("plus", ICON_14_PX, p.primary))
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                st(cx).picking = Some(name.clone());
                                cx.notify();
                            }))
                            .into_any_element()
                    })
                    .collect();
                results = results.child(div().w_full().rounded(px(SHAPE_LG_PX)).bg(p.surface_container_low.hsla()).p(px(SPACE_4_PX)).row().flex_col().children(rows));
            }
        }

        // The hero: a tonal card with an accent wash, the layouts inside.
        div()
            .relative()
            .overflow_hidden()
            .w_full()
            .rounded(px(SHAPE_XL_PX))
            .bg(p.primary_container.hsla())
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
                                    .size(px(DIM_44_PX))
                                    .flex_none()
                                    .rounded(px(SHAPE_LG_PX))
                                    .bg(p.primary.with_alpha(ALPHA_14).hsla())
                                    .row()
                                    .items_center()
                                    .justify_center()
                                    .child(icon("keyboard", ICON_22_PX, p.primary)),
                            )
                            .child(div().flex_1().min_w(px(0.0)).text_size(px(TEXT_18_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface.hsla()).child(t("Keyboard layouts")))
                            .when(count > 0, |el| el.child(expressive::badge(count.to_string(), p.primary, p.on_primary))),
                    )
                    .child(keys)
                    .when(kb.layouts.len() > 1 || current.is_some(), |el| el.child(switch_row))
                    .child(search_pill)
                    .child(results),
            )
            .into_any_element()
    }

    /// The cursor moved to Themes → Cursor: what is set now, and a link.
    fn input_cursor_link(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let c = &cfg.compositor.input.cursor;
        let now = match (&c.theme, c.size) {
            (Some(theme), Some(size)) => tf("{theme} at {size} px", &[("theme", theme), ("size", &size)]),
            (Some(theme), None) => theme.clone(),
            (None, Some(size)) => tf("Your compositor's cursor at {size} px", &[("size", &size)]),
            (None, None) => t("Your compositor's cursor").to_string(),
        };
        div()
            .w_full()
            .rounded(px(SHAPE_XL_PX))
            .bg(p.surface_container_low.hsla())
            .p(px(SPACE_16_PX))
            .row()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_14_PX))
            .child(
                div()
                    .size(px(M3_TOUCH_TARGET_PX))
                    .flex_none()
                    .rounded(px(SHAPE_LG_PX))
                    .bg(p.primary_container.hsla())
                    .row()
                    .items_center()
                    .justify_center()
                    .child(icon("pointer", ICON_22_PX, p.primary)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(DIM_200_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_3_PX))
                    .child(div().text_size(px(M3_TITLE_PX)).font_weight(FontWeight::SEMIBOLD).child(t("Cursor theme, size and hiding are in Themes → Cursor")))
                    .child(div().text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(now))),
            )
            .child(button("input-cursor-open", "arrow", t("Open"), true, p).tab_index(0).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.show_cursor_section(cx))))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_input_group_has_rows() {
        for g in [KEYBOARD, MOUSE, TOUCHPAD, FOCUS] {
            assert!(registry::in_section(Section::Input).any(|s| s.group == g), "{g}");
        }
        assert!(!registry::in_section(Section::Input).any(|s| s.path.starts_with("/compositor/input/cursor/")), "the cursor lives on Themes");
        assert!(SWITCH_SHORTCUTS.iter().all(|(o, _)| o.starts_with("grp:")));
    }

    #[test]
    fn layout_search_finds_variants_after_direct_matches() {
        use mandara_config::input::{XkbLayout, XkbVariant};
        let variant = |name: &str, description: &str| XkbVariant { name: name.into(), description: description.into(), extra: true };
        let catalog = XkbCatalog {
            layouts: vec![
                XkbLayout { name: "ara".into(), description: "Arabic".into(), variants: vec![variant("ergoarabic", "Arabic (ErgoArabic)")], extra: false },
                XkbLayout { name: "iq".into(), description: "Iraqi".into(), variants: vec![variant("ku_ara", "Kurdish (Iraq, Arabic-Latin)")], extra: false },
                XkbLayout { name: "us".into(), description: "English (US)".into(), variants: Vec::new(), extra: false },
            ],
            switch_options: Vec::new(),
        };
        let index = LayoutIndex::new(catalog);
        let names = |q: &str| index.search(q).map(|l| l.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("ergo"), ["ara"]);
        // A layout's own match comes first, and no layout is listed twice.
        assert_eq!(names("arabic"), ["ara", "iq"]);
        assert_eq!(names("english"), ["us"]);
        assert!(names("klingon").is_empty());
    }
}
