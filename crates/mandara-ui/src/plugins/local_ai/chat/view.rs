//! Chat presentation: a pill toolbar, the conversation as the hero (your
//! messages as compact tonal bubbles, the model's replies as editorial
//! blocks) and one composer pill with a single filled action.

use super::{Shared, State, WIDTH, clear, following_tail, load_catalog, model, notify, submit};
use crate::bidi::Bidi as _;
use crate::icons::icon;
use crate::kit::{alpha, text, tokens};
use crate::plugins::panel_fx::{glass_card, readable};
use gpui::{
    AnyElement, App, ClipboardItem, Div, ElementId, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder as _, px,
};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_services::local_ai::chat::{Message, Provider, Role, Settings};
use mandara_theme::{Color, MandaraPalette};
use std::sync::Arc;

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: pill controls, tonal containers instead of lines,
// one filled action per surface, and a single hero: the conversation.

/// The header row, its glyph seat and the gap between its parts.
const HEADER_H: f32 = 40.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::SM;
/// Every pill action.
const CONTROL_H: f32 = 36.0;
const CONTROL_ICON: f32 = 14.0;
/// The model picker row.
const PICKER_H: f32 = 40.0;
/// The composer's text area, its container radius, padding and inner gap.
const COMPOSER_TEXT_H: f32 = 100.0;
const COMPOSER_RADIUS: f32 = 24.0;
const COMPOSER_PAD: f32 = tokens::MD;
const COMPOSER_GAP: f32 = tokens::SM;
/// A long catalog scrolls over the conversation rather than squeezing it.
const CATALOG_H: f32 = 220.0;
/// The catalog floats just under the picker row: the column's padding, the
/// header, the picker and the gaps between them.
const CATALOG_TOP: f32 = tokens::LG + HEADER_H + tokens::SM + PICKER_H + tokens::SM;
const CATALOG_PAD: f32 = tokens::MD;
/// A user message leaves a readable gutter beside the assistant's replies.
const MESSAGE_GUTTER: f32 = 56.0;
const MESSAGE_MAX_W: f32 = WIDTH - tokens::LG * 2.0 - MESSAGE_GUTTER;
const MESSAGE_LINE_H: f32 = 21.0;
const MESSAGE_RADIUS: f32 = 20.0;
const MESSAGE_PAD: f32 = tokens::MD;
/// The assistant's avatar seat, and the share of a seat its glyph and radius take.
const ASSISTANT_SEAT: f32 = 28.0;
const SEAT_GLYPH_SHARE: f32 = 0.5;
const SEAT_RADIUS_SHARE: f32 = 0.3;
/// A rounded note's radius.
const NOTE_RADIUS: f32 = tokens::MD + 2.0;
/// Alpha of a warning note's fill.
const ERROR_FILL: f32 = 0.1;
/// The empty-state mark is static; it holds no images or animation task.
const MARK_SIDE: f32 = 64.0;
const MARK_GLYPH: f32 = 28.0;
const MARK_RADIUS: f32 = 20.0;
const INTRO_W: f32 = 360.0;
const INTRO_LINE_H: f32 = 34.0;
const DISABLED_OPACITY: f32 = 0.45;
/// Search reaches every model; only a small menu is built in one frame.
const VISIBLE_MODELS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ComposerAction {
    Disabled,
    Send,
    Stop,
}
impl ComposerAction {
    fn new(busy: bool, prompt: &str, model: &str) -> Self {
        if busy {
            Self::Stop
        } else if prompt.trim().is_empty() || model.is_empty() {
            Self::Disabled
        } else {
            Self::Send
        }
    }
}

/// How loud a pill action is: one filled action per surface, tonal for the
/// rest, and the destructive coral for stopping a reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Emphasis {
    Filled,
    Tonal,
    Danger,
}

fn action(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: impl Into<SharedString>,
    enabled: bool,
    emphasis: Emphasis,
    p: &MandaraPalette,
    click: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let (foreground, fill, hover) = match emphasis {
        Emphasis::Filled => (
            p.on_primary,
            p.primary,
            p.primary.mix(p.on_primary, alpha::HOVER_FILLED),
        ),
        Emphasis::Tonal => (
            p.on_surface,
            p.surface_container_high,
            p.surface_container_high
                .mix(p.on_surface, alpha::HOVER_FILLED),
        ),
        Emphasis::Danger => {
            let ink = readable(p.urgent_coral, p);
            (
                ink,
                p.urgent_coral.with_alpha(alpha::SELECTED),
                p.urgent_coral.with_alpha(alpha::SELECTED * 2.0),
            )
        }
    };
    div()
        .id(id)
        .h(px(CONTROL_H))
        .px(px(tokens::MD))
        .flex_none()
        .rounded_full()
        .bg(fill.hsla())
        .row()
        .items_center()
        .justify_center()
        .gap(px(tokens::XS))
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(foreground.hsla())
        .when(enabled, |el| {
            el.cursor_pointer()
                .hover(move |style| style.bg(hover.hsla()))
        })
        .when(!enabled, |el| el.opacity(DISABLED_OPACITY))
        .child(icon(glyph, CONTROL_ICON, foreground))
        .child(div().min_w(px(0.0)).truncate().child(label))
        .focusable()
        .tab_index(0)
        .on_click(move |_, window, cx| {
            if enabled {
                click(window, cx);
            }
        })
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in `ink`.
fn seat(icon_name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(side * SEAT_RADIUS_SHARE)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

fn toolbar(state: &State, shared: &Shared, settings: &Settings, p: &MandaraPalette) -> Div {
    let reset = shared.clone();
    let draft = state.input.clone();
    let search = state.search.clone();
    let query = state.query.clone();
    let models = shared.clone();
    let can_manage = settings.provider == Provider::Ollama;
    div()
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .h(px(HEADER_H))
        .flex_none()
        .child(seat(
            "sparkles",
            HEADER_SEAT,
            p.primary_container,
            readable(p.primary, p),
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(text::TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.on_surface.hsla())
                .truncate()
                .child(t("Local AI")),
        )
        .child(action(
            "ai-chat-reset",
            "plus",
            t("New chat"),
            true,
            Emphasis::Tonal,
            p,
            move |_, cx| {
                clear(&mut reset.borrow_mut());
                for field in [&draft, &search] {
                    field.update(cx, |field, cx| {
                        field.set("");
                        cx.notify();
                    });
                }
                *query.borrow_mut() = String::new();
                notify(&reset, cx);
            },
        ))
        .child(action(
            "ai-models-tab",
            "layers",
            t("Models"),
            can_manage,
            Emphasis::Tonal,
            p,
            move |_, cx| {
                models.borrow_mut().models = true;
                notify(&models, cx);
            },
        ))
        .child(action(
            "ai-chat-settings",
            "sliders",
            t("Settings"),
            true,
            Emphasis::Tonal,
            p,
            |_, cx| {
                crate::state::open_studio_at(Some("plugins/local-ai/settings".into()), cx);
            },
        ))
}

fn model_picker(
    state: &State,
    shared: &Shared,
    settings: &Arc<Settings>,
    name: SharedString,
    p: &MandaraPalette,
) -> Div {
    let choose = shared.clone();
    let search = state.search.clone();
    let refresh = shared.clone();
    let refresh_settings = settings.clone();
    let busy = shared.borrow().catalog.borrow().busy();
    let picker_open = choose.borrow().picker;
    let hover = p
        .surface_container_high
        .mix(p.on_surface, alpha::HOVER_FILLED);
    div()
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .flex_none()
        .child(
            div()
                .id("ai-model-picker")
                .flex_1()
                .min_w(px(0.0))
                .h(px(PICKER_H))
                .px(px(tokens::MD))
                .rounded_full()
                .bg(p.surface_container_high.hsla())
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .cursor_pointer()
                .hover(move |style| style.bg(hover.hsla()))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(text::LABEL))
                        .text_color(p.on_surface_variant.hsla())
                        .child(mandara_i18n::tr(settings.provider.name())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(text::BODY_S))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.on_surface.hsla())
                        .truncate()
                        .child(if name.is_empty() {
                            SharedString::from(t("Choose a model or workspace"))
                        } else {
                            name
                        }),
                )
                .child(crate::components::motion::chevron(
                    "ai-model-chevron",
                    picker_open,
                    0.0,
                    std::f32::consts::PI,
                    gpui::svg().path("icons/chevron-down.svg").size(px(CONTROL_ICON)).flex_none().text_color(p.on_surface_variant.hsla()),
                ))
                .focusable()
                .tab_index(0)
                .on_click(move |_, window, cx| {
                    let picker = !choose.borrow().picker;
                    choose.borrow_mut().picker = picker;
                    if picker {
                        search.update(cx, |field, cx| field.focus(window, cx));
                    }
                    notify(&choose, cx);
                }),
        )
        .child(action(
            "ai-models-refresh",
            "refresh",
            t("Refresh"),
            !busy,
            Emphasis::Tonal,
            p,
            move |_, cx| {
                load_catalog(&refresh, refresh_settings.clone(), true, cx);
            },
        ))
}

fn catalog(state: &State, shared: &Shared, p: &MandaraPalette) -> Div {
    let model = shared.borrow();
    let data = model.catalog.borrow();
    let query = state.query.borrow();
    let mut rows = div()
        .id("ai-model-choices")
        .min_h_0()
        .max_h(px(CATALOG_H))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(tokens::XS));
    if let Some(names) = &data.value {
        let mut matches = 0;
        for (index, name) in names
            .iter()
            .filter(|name| name.folded.contains(query.as_str()))
            .take(VISIBLE_MODELS)
            .enumerate()
        {
            matches += 1;
            let choose = shared.clone();
            let name = name.label.clone();
            let input = state.input.clone();
            rows = rows.child(
                action(
                    ("ai-choice", index),
                    "box",
                    name.clone(),
                    true,
                    Emphasis::Tonal,
                    p,
                    move |window, cx| {
                        let mut model = choose.borrow_mut();
                        clear(&mut model);
                        model.selected = Some(name.clone());
                        drop(model);
                        input.update(cx, |field, cx| field.focus(window, cx));
                        notify(&choose, cx);
                    },
                )
                .w_full()
                .justify_start(),
            );
        }
        if matches == 0 {
            rows = rows.child(catalog_note("search", t("No results"), p));
        }
        if names.len() > VISIBLE_MODELS {
            rows = rows.child(
                div()
                    .px(px(tokens::XS))
                    .text_size(px(text::LABEL))
                    .text_color(p.on_surface_variant.hsla())
                    .child(crate::bidi::paragraph(t(
                        "Search to find more models or workspaces",
                    ))),
            );
        }
    }
    if data.value.is_none() && data.busy() {
        rows = rows.child(catalog_note("refresh", t("Loading…"), p));
    }
    if let Some(error) = &data.error {
        rows = rows.child(error_line(error, p));
    }
    glass_card(p)
        .absolute()
        .top(px(CATALOG_TOP))
        .inset_start(px(tokens::LG))
        .inset_end(px(tokens::LG))
        .p(px(CATALOG_PAD))
        .flex()
        .flex_col()
        .gap(px(tokens::SM))
        .occlude()
        .child(state.search.clone())
        .child(rows)
}

/// A quiet line inside the catalog: an icon and a short state.
fn catalog_note(glyph: &'static str, line: &'static str, p: &MandaraPalette) -> Div {
    div()
        .h(px(CONTROL_H))
        .px(px(tokens::SM))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .text_size(px(text::BODY_S))
        .text_color(p.on_surface_variant.hsla())
        .child(icon(glyph, CONTROL_ICON, p.on_surface_variant))
        .child(line)
}

fn introduction(p: &MandaraPalette) -> Div {
    let accent = readable(p.primary, p);
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .justify_center()
        .cross_start()
        .gap(px(tokens::XL))
        .py(px(tokens::XXL))
        .child(
            div()
                .size(px(MARK_SIDE))
                .flex_none()
                .rounded(px(crate::style::radius(MARK_RADIUS)))
                .bg(p.primary_container.hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(icon("sparkles", MARK_GLYPH, accent)),
        )
        .child(
            div()
                .max_w(px(INTRO_W))
                .text_size(px(text::HEADLINE))
                .line_height(px(INTRO_LINE_H))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.on_surface.hsla())
                .child(crate::bidi::paragraph(t("A little room to think"))),
        )
        .child(
            div()
                .max_w(px(INTRO_W))
                .text_size(px(text::BODY))
                .line_height(px(MESSAGE_LINE_H))
                .text_color(p.on_surface_variant.hsla())
                .child(crate::bidi::paragraph(t(
                    "Ask your local model. Mandara clears this chat when you close the panel. Your server may keep its own history.",
                ))),
        )
}

fn error_line(error: &str, p: &MandaraPalette) -> Div {
    div()
        .rounded(px(crate::style::radius(NOTE_RADIUS)))
        .bg(p.warning_amber.with_alpha(ERROR_FILL).hsla())
        .p(px(tokens::MD))
        .row()
        .items_start()
        .gap(px(tokens::SM))
        .child(icon("alert", CONTROL_ICON, readable(p.warning_amber, p)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(text::BODY_S))
                .line_height(px(MESSAGE_LINE_H))
                .text_color(p.on_surface.hsla())
                .child(crate::bidi::paragraph(error.to_owned())),
        )
}

/// The assistant's identity row: its seat, its name and, while a reply
/// streams, the turn of a loading glyph.
fn assistant_head(p: &MandaraPalette, busy: bool) -> Div {
    div()
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .child(seat(
            "sparkles",
            ASSISTANT_SEAT,
            p.surface_container_high,
            readable(p.primary, p),
        ))
        .child(
            div()
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.on_surface_variant.hsla())
                .child(t("Assistant")),
        )
        .when(busy, |el| {
            el.child(super::super::spinner(
                "ai-chat-stream",
                readable(p.primary, p),
            ))
        })
}

/// One assistant block: its identity, the reply in reading type, and an
/// optional trailing action.
fn assistant_block(
    p: &MandaraPalette,
    busy: bool,
    body: AnyElement,
    trailing: Option<AnyElement>,
) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(tokens::SM))
        .child(assistant_head(p, busy))
        .child(body)
        .when_some(trailing, |el, trailing| {
            el.child(div().row().child(trailing))
        })
        .into_any_element()
}

/// One message: your words as a compact tonal bubble at the reading end,
/// the model's as an editorial block across the panel.
fn message_block(index: usize, message: &Message, p: &MandaraPalette) -> AnyElement {
    let text = SharedString::from(message.content.clone());
    if message.role == Role::User {
        return div()
            .w_full()
            .row()
            .child(
                div()
                    .max_w(px(MESSAGE_MAX_W))
                    .p(px(MESSAGE_PAD))
                    .rounded(px(crate::style::radius(MESSAGE_RADIUS)))
                    .bg(p.primary_container.hsla())
                    .push_end()
                    .flex()
                    .flex_col()
                    .gap(px(tokens::XS))
                    .text_size(px(text::BODY))
                    .line_height(px(MESSAGE_LINE_H))
                    .text_color(p.on_surface.hsla())
                    .child(
                        div()
                            .row()
                            .items_center()
                            .gap(px(tokens::XS))
                            .child(icon("user", CONTROL_ICON, readable(p.primary, p)))
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(readable(p.primary, p).hsla())
                                    .child(t("You")),
                            ),
                    )
                    .child(crate::bidi::paragraph(text)),
            )
            .into_any_element();
    }
    let copy = message.content.clone();
    assistant_block(
        p,
        false,
        div()
            .text_size(px(text::BODY))
            .line_height(px(MESSAGE_LINE_H))
            .text_color(p.on_surface.hsla())
            .child(crate::bidi::paragraph(text))
            .into_any_element(),
        Some(
            action(
                ("ai-copy-reply", index),
                "copy",
                t("Copy"),
                true,
                Emphasis::Tonal,
                p,
                move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.to_string()));
                },
            )
            .into_any_element(),
        ),
    )
}

fn transcript(state: &State, shared: &Shared, p: &MandaraPalette) -> Stateful<Div> {
    let model = shared.borrow();
    if following_tail(
        f32::from(state.scroll.offset().y),
        f32::from(state.scroll.max_offset().y),
    ) {
        state.scroll.scroll_to_bottom();
    }
    let mut body = div()
        .id("ai-chat-transcript")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&state.scroll)
        .flex()
        .flex_col()
        .gap(px(tokens::XL))
        .py(px(tokens::SM));
    if model.history.is_empty() {
        body = body.child(introduction(p));
    }
    for (index, message) in model.history.iter().enumerate() {
        body = body.child(message_block(index, message, p));
    }
    if let Some(progress) = &model.progress {
        let mut progress = progress.lock().unwrap_or_else(|error| error.into_inner());
        let waiting = progress.text.is_empty();
        let text: SharedString = if waiting {
            t("Waiting for the model…").into()
        } else {
            progress.display()
        };
        body = body.child(assistant_block(
            p,
            true,
            div()
                .text_size(px(text::BODY))
                .line_height(px(MESSAGE_LINE_H))
                .when(waiting, |el| el.text_color(p.on_surface_variant.hsla()))
                .when(!waiting, |el| el.text_color(p.on_surface.hsla()))
                .child(crate::bidi::paragraph(text))
                .into_any_element(),
            None,
        ));
    }
    if let Some(error) = &model.error {
        body = body.child(error_line(error, p));
    }
    body
}

fn composer(
    state: &State,
    shared: &Shared,
    name: &str,
    p: &MandaraPalette,
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    let input = state.input.read(cx);
    let mode = ComposerAction::new(shared.borrow().running, &input.value, name);
    let focused = input.is_focused(window);
    let bytes = input.value.len();
    let send = shared.clone();
    let send_input = state.input.clone();
    let keyboard = shared.clone();
    let keyboard_input = state.input.clone();
    let hint = if bytes == 0 {
        t("Ctrl+Enter to send · Enter for a new line").to_owned()
    } else {
        tf("{bytes} / 8192 bytes", &[("bytes", &bytes)])
    };
    let stop = mode == ComposerAction::Stop;
    div()
        .id("ai-chat-composer")
        .flex_none()
        .p(px(COMPOSER_PAD))
        .rounded(px(crate::style::radius(COMPOSER_RADIUS)))
        .bg(p.surface_container_low.hsla())
        .border_1()
        .border_color(
            p.primary
                .with_alpha(if focused { alpha::SELECTED } else { 0.0 })
                .hsla(),
        )
        .flex()
        .flex_col()
        .gap(px(COMPOSER_GAP))
        .child(
            div()
                .id("ai-chat-input-scroll")
                .h(px(COMPOSER_TEXT_H))
                .overflow_y_scroll()
                .child(state.input.clone()),
        )
        .child(
            div()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(text::LABEL))
                        .text_color(p.on_surface_variant.hsla())
                        .font_features(crate::fonts::tabular_nums())
                        .child(crate::bidi::paragraph(crate::bidi::ltr_isolate(&hint))),
                )
                .child(action(
                    "ai-chat-submit",
                    if stop { "stop" } else { "arrow-up" },
                    if stop { t("Stop") } else { t("Send") },
                    mode != ComposerAction::Disabled,
                    if stop {
                        Emphasis::Danger
                    } else {
                        Emphasis::Filled
                    },
                    p,
                    move |_, cx| {
                        if mode == ComposerAction::Stop {
                            super::stop(cx);
                        } else {
                            submit(&send, &send_input, cx);
                        }
                    },
                )),
        )
        .capture_key_down(move |event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "enter" && event.keystroke.modifiers.control {
                cx.stop_propagation();
                if mode == ComposerAction::Send {
                    submit(&keyboard, &keyboard_input, cx);
                }
            }
        })
}

pub(super) fn render(
    state: &State,
    p: &MandaraPalette,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let shared = model();
    let settings = super::super::cached_settings(&crate::state::config(cx).read(cx).snapshot());
    if shared.borrow().settings.as_ref() != Some(&settings) {
        let mut model = shared.borrow_mut();
        clear(&mut model);
        model.selected = Some(settings.model.as_str().into());
        model.settings = Some(settings.clone());
        super::super::evict();
    }
    let data = shared.borrow().catalog.clone();
    data.borrow().views.track(window);
    load_catalog(&shared, settings.clone(), false, cx);
    let name = shared.borrow().selected.clone().unwrap_or_default();
    let picker = shared.borrow().picker;
    let mut column = div()
        .relative()
        .size_full()
        .p(px(tokens::LG))
        .flex()
        .flex_col()
        .gap(px(tokens::SM))
        .child(toolbar(state, &shared, &settings, p))
        .child(model_picker(state, &shared, &settings, name.clone(), p));
    if settings.provider != Provider::Ollama {
        column = column.child(
            div()
                .text_size(px(text::LABEL))
                .text_color(p.on_surface_variant.hsla())
                .child(crate::bidi::paragraph(t(
                    "This server manages model loading and memory use.",
                ))),
        );
    }
    if !picker && let Some(error) = &data.borrow().error {
        column = column.child(error_line(error, p));
    }
    let dismiss = shared.clone();
    column
        .child(transcript(state, &shared, p))
        .child(composer(state, &shared, &name, p, window, cx))
        .when(picker, |el| el.child(catalog(state, &shared, p)))
        .capture_key_down(move |event: &KeyDownEvent, _, cx| {
            if picker && event.keystroke.key == "escape" {
                dismiss.borrow_mut().picker = false;
                notify(&dismiss, cx);
                cx.stop_propagation();
            }
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyboard_and_pointer_offer_one_valid_composer_action() {
        for busy in [false, true] {
            for prompt in ["", " \n ", "hello"] {
                for model in ["", "chosen"] {
                    let action = ComposerAction::new(busy, prompt, model);
                    assert_eq!(action == ComposerAction::Stop, busy);
                    assert_eq!(
                        action == ComposerAction::Send,
                        !busy && !prompt.trim().is_empty() && !model.is_empty()
                    );
                }
            }
        }
    }
    #[test]
    fn completed_message_text_reuses_the_service_allocation() {
        let source: std::sync::Arc<str> = "shared message ".repeat(100).into();
        let shown = SharedString::from(source.clone());
        assert_eq!(shown.as_ptr(), source.as_ptr());
    }
}
