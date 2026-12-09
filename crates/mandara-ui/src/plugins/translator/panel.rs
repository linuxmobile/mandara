//! The translation editor and searchable provider language picker.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyElement, App, AppContext as _, Div, Entity, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, SharedString, StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder as _, px};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_plugins::PanelCx;
use mandara_services::translator::{self as service, Backend as _, Language, Translation};
use mandara_theme::{Color, MandaraPalette};

use super::{Preferences, settings};
use crate::bidi::{Bidi as _, dir_icon, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{alpha, text, tokens};
use crate::plugins::integration::{self, Data};
use crate::plugins::panel_fx::{pill_button, readable, rim};
use crate::state::shell;
use crate::text_field::TextField;

/// Catalogs change rarely; a failed read has an explicit retry button.
const CATALOG_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// Keep menu construction bounded; search reaches every advertised language.
const VISIBLE_LANGUAGES: usize = 40;
/// The input keeps room for several lines without pushing the result away.
const INPUT_H: f32 = 140.0;

// ── Layout ──────────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, grouped content
// without dividers, one strong tone (the header's glyph seat) and the
// translation itself as the hero.

/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Outer cards (language pair, editor, result): the M3E large corner.
const CARD_RADIUS: f32 = tokens::XL;
/// Nested corners (glyph seats, list rows): one step past the medium token.
const INNER_RADIUS: f32 = tokens::MD + 2.0;
/// A glyph seat's glyph as a share of the seat's side.
const SEAT_GLYPH_SHARE: f32 = 0.48;
/// The header's height, glyph seat and the gap to its titles.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::MD;
/// The language pair: each picker's height, the direction seat between them
/// and that seat's glyph.
const LANG_PILL_H: f32 = 40.0;
const DIRECTION_SEAT: f32 = 28.0;
const DIRECTION_GLYPH: f32 = 14.0;
/// The picker: its search bar, and a language row with its seat and glyphs.
const SEARCH_H: f32 = 44.0;
const SEARCH_ICON: f32 = 16.0;
const LANGUAGE_ROW_H: f32 = 44.0;
const LANGUAGE_SEAT: f32 = 32.0;
const LANGUAGE_GLYPH: f32 = 16.0;
const CHECK_ICON: f32 = 16.0;
/// The result: a whisper of the accent marks it as the hero; its text is
/// larger than body copy with a generous leading, and its header seat.
const RESULT_TINT: f32 = 0.05;
const RESULT_TEXT: f32 = 20.0;
const RESULT_LEADING: f32 = 1.4;
const RESULT_SEAT: f32 = 28.0;
/// The empty result's seat.
const EMPTY_SEAT: f32 = 44.0;
/// The status line's height and glyph, the hint's glyph and an error's.
const STATUS_H: f32 = 22.0;
const STATUS_ICON: f32 = 13.0;
const HINT_ICON: f32 = 13.0;
const ERROR_ICON: f32 = 16.0;

#[derive(Clone, Copy)]
enum Side { Source, Target }

#[derive(Clone, PartialEq, Eq)]
struct Work { preferences: Preferences, text: String, source: Option<String>, target: String }

struct Model {
    preferences: Option<Preferences>,
    source: Option<String>,
    target: String,
    picker: Option<Side>,
    query: String,
    catalog: Rc<RefCell<Data<Preferences, Vec<Language>>>>,
    output: Rc<RefCell<Data<Work, Translation>>>,
    /// The work the timer or the last request was for.
    requested: Option<Work>,
    /// Replaced on every keystroke: the text settles, then translates.
    timer: Option<Task<()>>,
    /// Enter arrived mid-flight: paste the translation when it lands.
    paste_after: bool,
}

pub(super) struct State {
    model: Rc<RefCell<Model>>,
    input: Entity<TextField>,
    search: Entity<TextField>,
}

impl State {
    /// Keep editor input and language search independent of network requests.
    pub fn new(cx: &mut App) -> Self {
        let model = Rc::new(RefCell::new(Model { preferences: None, source: None, target: super::DEFAULT_TARGET.into(), picker: None, query: String::new(), catalog: Rc::default(), output: Rc::default(), requested: None, timer: None, paste_after: false }));
        let change = model.clone();
        let input = cx.new(|cx| TextField::new(String::new(), t("Text to translate"), true, Rc::new(move |_, _, cx| notify(&change, cx)), cx).multiline());
        let change = model.clone();
        let search = cx.new(|cx| TextField::new(String::new(), t("Search languages"), true, Rc::new(move |value, _, cx| {
            change.borrow_mut().query = value;
            notify(&change, cx);
        }), cx).bare().min_width(0.0));
        Self { model, input, search }
    }

    /// Take the keyboard as the panel opens: the launcher's closed search
    /// field would otherwise keep it and the typing would go nowhere.
    fn focus_on_open(&self, window: &mut Window, cx: &mut App) {
        let elsewhere = window.focused(cx).filter(|handle| handle.is_focused(window));
        if elsewhere.is_none() && !self.input.read(cx).is_focused(window) {
            self.input.update(cx, |field, cx| field.focus(window, cx));
        }
    }
}

fn notify(model: &Rc<RefCell<Model>>, cx: &mut App) { model.borrow().output.borrow().views.notify(cx); }

/// Translate `work` into the panel's output.
fn translate_work(output: &Rc<RefCell<Data<Work, Translation>>>, work: &Work, cx: &mut App) {
    let request = work.clone();
    integration::load(output, request.clone(), true, Duration::ZERO, move |_| super::translate(&request.preferences, &request.text, request.source.as_deref(), &request.target), cx);
}

/// Close the panel and paste `text` into the window you came from.
fn paste_translation(text: String, target: Option<u64>, cx: &mut App) {
    shell(cx).update(cx, |s, cx| s.close_panel_now(cx));
    crate::plugins::hand_over(target, move || mandara_services::clipboard::paste_text(text), cx);
}

/// Respect provider source-to-target pairs and omit source-only languages.
fn targets<'a>(languages: &'a [Language], source: Option<&str>) -> impl Iterator<Item = &'a Language> {
    let allowed = source.and_then(|code| languages.iter().find(|language| language.code.eq_ignore_ascii_case(code))).map(|language| &language.targets);
    languages.iter().filter(move |language| language.target && allowed.is_none_or(|allowed| allowed.is_empty() || allowed.iter().any(|code| code.eq_ignore_ascii_case(&language.code))))
}

/// Keep a valid choice; otherwise prefer the default target before the first result.
fn normalize(model: &mut Model, languages: &[Language]) {
    if model.source.as_ref().is_some_and(|source| !languages.iter().any(|language| language.source && language.code.eq_ignore_ascii_case(source))) { model.source = None; }
    let available: Vec<_> = targets(languages, model.source.as_deref()).collect();
    if let Some(current) = available.iter().find(|language| language.code.eq_ignore_ascii_case(&model.target)) {
        model.target = current.code.clone();
    } else if let Some(default) = available.iter().find(|language| language.code.eq_ignore_ascii_case(super::DEFAULT_TARGET))
        .or_else(|| available.iter().find(|language| language.code.split('-').next().is_some_and(|base| base.eq_ignore_ascii_case(super::DEFAULT_TARGET))))
        .or_else(|| available.first()) {
        model.target = default.code.clone();
    }
}

/// Cache the selected provider’s catalog and permit an explicit retry.
fn load_languages(model: &Rc<RefCell<Model>>, preferences: Preferences, force: bool, cx: &mut App) {
    let catalog = model.borrow().catalog.clone();
    let request = preferences.clone();
    integration::load(&catalog, preferences, force, CATALOG_AGE, move |_| {
        let key = super::api_key(&request)?;
        service::Http::new().languages(&request.connection, key.as_ref())
    }, cx);
}

/// Use the provider’s display name, with an explicit automatic-source label.
fn name(languages: &[Language], code: Option<&str>) -> String {
    code.map(|code| languages.iter().find(|language| language.code.eq_ignore_ascii_case(code)).map(|language| language.name.clone()).unwrap_or_else(|| code.into()))
        .unwrap_or_else(|| t("Detect automatically").into())
}

// ── Pieces ──────────────────────────────────────────────────────────────

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in `ink`
/// at [`SEAT_GLYPH_SHARE`] of its side.
fn seat(icon_name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// The panel's header: the glyph seat in the one strong tone, the title and
/// the supporting line, and the settings action at the end.
fn panel_header(accent: Color, palette: &MandaraPalette, trailing: Option<AnyElement>) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("translate", HEADER_SEAT, palette.primary_container, accent))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(palette.on_surface.hsla()).child(t("Translator")))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(t("Text translation"))),
        )
        .when_some(trailing, |el, action| el.child(action))
}

/// The reading-direction arrow between the two language pickers.
fn direction_seat(palette: &MandaraPalette) -> Div {
    div()
        .size(px(DIRECTION_SEAT))
        .flex_none()
        .rounded_full()
        .bg(palette.surface_container_high.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(dir_icon("chevron-right"), DIRECTION_GLYPH, palette.on_surface_variant))
}

/// One searchable language: a tonal row with its seat, name, code and a
/// check when it is the chosen one.
fn language_row(
    id: impl Into<gpui::ElementId>,
    name: String,
    code: Option<String>,
    selected: bool,
    glyph: &'static str,
    palette: &MandaraPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    let accent = readable(palette.primary, palette);
    let fill = if selected { accent.with_alpha(alpha::SELECTED) } else { palette.surface_container_high };
    let hover = palette.on_surface.with_alpha(alpha::HOVER);
    div()
        .id(id)
        .h(px(LANGUAGE_ROW_H))
        .w_full()
        .px(px(tokens::SM))
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .bg(fill.hsla())
        .hover(move |s| if selected { s } else { s.bg(hover.hsla()) })
        .cursor_pointer()
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .child(
            div()
                .size(px(LANGUAGE_SEAT))
                .flex_none()
                .rounded(px(crate::style::radius(INNER_RADIUS)))
                .bg((if selected { accent.with_alpha(alpha::SELECTED) } else { palette.surface_container }).hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(icon(glyph, LANGUAGE_GLYPH, if selected { accent } else { palette.on_surface_variant })),
        )
        .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY)).font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).text_color((if selected { accent } else { palette.on_surface }).hsla()).child(name))
        .when_some(code, |el, code| el.child(div().flex_none().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(ltr_isolate(&code.to_uppercase()))))
        .when(selected, |el| el.child(icon("check", CHECK_ICON, accent)))
        .focusable()
        .tab_index(0)
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// A quiet note for an empty language list.
fn empty_picker(note: &str, palette: &MandaraPalette) -> Div {
    div()
        .py(px(tokens::XL))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(tokens::SM))
        .child(seat("globe", EMPTY_SEAT, palette.surface_container_high, palette.on_surface_variant))
        .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(note.to_string()))
}

/// The result card before anything is translated: a quiet glyph and the
/// promise of where the text will appear.
fn result_empty(palette: &MandaraPalette) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(tokens::SM))
        .child(seat("translate", EMPTY_SEAT, palette.surface_container_high, palette.on_surface_variant))
        .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(t("Your translation appears here")))
}

/// The searchable language list: a search pill, grouped tonal results and
/// the way back.
fn picker(state: &State, side: Side, languages: &[Language], p: &MandaraPalette, search_focused: bool, loading: bool) -> AnyElement {
    let accent = readable(p.primary, p);
    let model = state.model.borrow();
    let query = model.query.to_lowercase();
    let matching: Vec<_> = match side { Side::Source => languages.iter().filter(|language| language.source).collect(), Side::Target => targets(languages, model.source.as_deref()).collect() };
    let matching: Vec<_> = matching.into_iter().filter(|language| language.name.to_lowercase().contains(&query) || language.code.to_lowercase().contains(&query)).collect();
    let choose = |code: Option<String>| {
        let model = state.model.clone();
        move |_: &mut Window, cx: &mut App| {
            { let mut model = model.borrow_mut(); match side { Side::Source => model.source = code.clone(), Side::Target => model.target = code.clone().unwrap_or_default() } model.picker = None; }
            notify(&model, cx);
        }
    };
    let mut rows = div().id("translator-languages").flex_1().min_h_0().overflow_y_scroll().row().flex_col().gap(px(tokens::XS));
    if matches!(side, Side::Source) {
        rows = rows.child(language_row("translation-auto", t("Detect automatically").to_string(), None, model.source.is_none(), "sparkles", p, choose(None)));
    }
    for language in matching.iter().take(VISIBLE_LANGUAGES) {
        let selected = match side {
            Side::Source => model.source.as_deref().is_some_and(|code| code.eq_ignore_ascii_case(&language.code)),
            Side::Target => model.target.eq_ignore_ascii_case(&language.code),
        };
        rows = rows.child(language_row(SharedString::from(format!("translation-language-{}", language.code)), language.name.clone(), Some(language.code.clone()), selected, "globe", p, choose(Some(language.code.clone()))));
    }
    if matching.is_empty() {
        rows = rows.child(empty_picker(if loading { t("Loading…") } else { t("No matches") }, p));
    } else if matching.len() > VISIBLE_LANGUAGES {
        rows = rows.child(div().px(px(tokens::SM)).text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).child(t("Search to find more languages")));
    }
    let close = state.model.clone();
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(tokens::SM))
        .child(
            div()
                .h(px(SEARCH_H))
                .w_full()
                .rounded_full()
                .bg((if search_focused { p.surface_container_high } else { p.surface_container }).hsla())
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .px(px(tokens::MD))
                .child(icon("search", SEARCH_ICON, if search_focused { accent } else { p.on_surface_variant }))
                .child(div().flex_1().min_w(px(0.0)).child(state.search.clone())),
        )
        .child(
            div()
                .row()
                .items_center()
                .justify_between()
                .child(div().text_size(px(text::LABEL)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface_variant.hsla()).child(t("Languages")))
                .child(div().font_features(tabular_nums()).text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(ltr_isolate(&matching.len().to_string()))),
        )
        .child(rows)
        .child(pill_button("translation-picker-close", Some("close"), t("Back"), accent, p, move |_, cx| { close.borrow_mut().picker = None; notify(&close, cx); }).focusable().tab_index(0))
        .into_any_element()
}

/// Count Unicode characters against the provider's limit as one counter value.
fn counter(text: &str) -> String {
    tf("{counter}", &[("counter", &format!("{} / {}", text.chars().count(), service::MAX_TEXT_CHARS))])
}

/// Preserve typed input while service work runs and submit only from explicit controls.
pub(super) fn render(state: &State, context: &PanelCx, p: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    state.focus_on_open(window, cx);
    // Closing drops the request the idle timer was about to make.
    if context.progress() <= 0.0 { state.model.borrow_mut().timer = None; }
    let preferences = settings(&crate::state::config(cx).read(cx).snapshot());
    let (catalog, output, picker_side) = {
        let mut model = state.model.borrow_mut();
        if model.preferences.as_ref() != Some(&preferences) {
            model.source = None; model.target = preferences.target.clone(); model.picker = None; model.requested = None; model.preferences = Some(preferences.clone());
        }
        (model.catalog.clone(), model.output.clone(), model.picker)
    };
    catalog.borrow_mut().select(preferences.clone());
    catalog.borrow().views.track(window);
    output.borrow().views.track(window);
    if context.progress() > 0.0 { load_languages(&state.model, preferences.clone(), false, cx); }
    let languages = catalog.borrow().value.clone().unwrap_or_default();
    if !languages.is_empty() { normalize(&mut state.model.borrow_mut(), &languages); }
    let (work, source, target) = {
        let model = state.model.borrow();
        (Work { preferences: preferences.clone(), text: state.input.read(cx).value.clone(), source: model.source.clone(), target: model.target.clone() }, model.source.clone(), model.target.clone())
    };
    // Typing translates: every change restarts the idle timer, which drops the
    // request before it runs. The last translation stays up meanwhile.
    let delay = preferences.delay;
    {
        let mut model = state.model.borrow_mut();
        if model.requested.as_ref() != Some(&work) {
            model.requested = Some(work.clone());
            model.timer = None;
            if work.text.trim().is_empty() {
                output.borrow_mut().select(work.clone());
            } else {
                let weak = Rc::downgrade(&state.model);
                let send = output.clone();
                let request = work.clone();
                model.timer = Some(cx.spawn(async move |cx| {
                    cx.background_executor().timer(delay).await;
                    if !send.borrow().busy() && weak.upgrade().is_some_and(|model| model.borrow().requested.as_ref() == Some(&request)) {
                        cx.update(|cx| translate_work(&send, &request, cx));
                    }
                }));
            }
        }
    }
    // Enter pastes as soon as its translation lands.
    if state.model.borrow().paste_after
        && let Some(value) = output.borrow().ready(&work)
    {
        state.model.borrow_mut().paste_after = false;
        let text = value.text.clone();
        // Pasting hands the text over: the panel starts empty next time.
        state.input.update(cx, |field, cx| { field.set(""); cx.notify(); });
        let target = crate::plugins::previous_window(cx);
        cx.defer(move |cx| paste_translation(text, target, cx));
    }
    let accent = readable(p.primary, p);
    let setup = pill_button("translator-settings", Some("sliders"), t("Settings"), accent, p, |_, cx| crate::state::open_studio_at(Some("plugins/translator/settings".into()), cx)).focusable().tab_index(0).into_any_element();
    let mut column = div().size_full().p(px(PAD)).flex().flex_col().gap(px(GAP)).child(panel_header(accent, p, Some(setup)));
    if let Some(side) = picker_side {
        let loading = { let catalog = catalog.borrow(); catalog.value.is_none() && catalog.busy() };
        let search_focused = state.search.read(cx).is_focused(window);
        return column.child(picker(state, side, &languages, p, search_focused, loading)).into_any_element();
    }
    let catalog_error = catalog.borrow().error.clone();
    // The language pair: two pill pickers joined by the reading-direction
    // arrow, in one tonal group.
    let choices = [(Side::Source, "translation-source", name(&languages, source.as_deref())), (Side::Target, "translation-target", name(&languages, Some(&target)))];
    let mut selectors = div().row().items_center().gap(px(tokens::XS));
    for (index, (side, id, label)) in choices.into_iter().enumerate() {
        if index > 0 {
            selectors = selectors.child(direction_seat(p));
        }
        let model = state.model.clone();
        let search = state.search.clone();
        selectors = selectors.child(pill_button(id, Some("globe"), label, accent, p, move |window, cx| {
            { let mut model = model.borrow_mut(); model.picker = Some(side); model.query.clear(); }
            search.update(cx, |field, cx| { field.set(""); field.focus(window, cx); cx.notify(); });
            notify(&model, cx);
        }).h(px(LANG_PILL_H)).flex_1().min_w_0().truncate().focusable().tab_index(0));
    }
    column = column.child(tonal_card(p.surface_container_low, p).p(px(tokens::SM)).child(selectors));
    if let Some(error) = catalog_error {
        let model = state.model.clone();
        let preferences = preferences.clone();
        column = column.child(
            tonal_card(p.surface_container_low, p)
                .p(px(tokens::MD))
                .flex()
                .flex_col()
                .gap(px(tokens::SM))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(icon("alert", ERROR_ICON, readable(p.warning_amber, p)))
                        .child(div().flex_1().min_w(px(0.0)).text_size(px(text::BODY_S)).text_color(readable(p.warning_amber, p).hsla()).child(crate::bidi::paragraph(error))),
                )
                .child(pill_button("translator-reload", Some("refresh"), t("Reload languages"), accent, p, move |_, cx| load_languages(&model, preferences.clone(), true, cx)).focusable().tab_index(0)),
        );
    }
    column = column.child(tonal_card(p.surface_container_low, p).id("translation-input").h(px(INPUT_H)).flex_none().p(px(tokens::SM)).overflow_y_scroll().child(state.input.clone()));
    let (error, value, busy) = {
        let result = output.borrow();
        (result.error.clone(), result.value.as_ref().map(|value| value.text.clone()), result.busy())
    };
    if let Some(error) = error {
        column = column.child(
            div()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .px(px(tokens::MD))
                .py(px(tokens::SM))
                .rounded(px(crate::style::radius(INNER_RADIUS)))
                .bg(readable(p.warning_amber, p).with_alpha(alpha::SELECTED).hsla())
                .child(icon("alert", ERROR_ICON, readable(p.warning_amber, p)))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(text::BODY_S)).text_color(p.on_surface.hsla()).child(crate::bidi::paragraph(error))),
        );
    }
    // The result is the hero: a tonal card tinted by the accent, its text set
    // large, with the copy action in its header.
    let mut result_head = div()
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .child(seat("translate", RESULT_SEAT, p.surface_container_high, p.on_surface_variant))
        .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface_variant.hsla()).child(t("Translation")));
    let mut result_body = div().id("translation-result-scroll").flex_1().min_h_0().overflow_y_scroll().flex().flex_col();
    if let Some(text) = value {
        let copy = text.clone();
        result_head = result_head.child(pill_button("translation-copy", Some("copy"), t("Copy"), accent, p, move |_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()))).focusable().tab_index(0));
        result_body = result_body.child(div().line_height(gpui::relative(RESULT_LEADING)).text_size(px(RESULT_TEXT)).text_color(p.on_surface.hsla()).child(crate::bidi::paragraph(text)));
    } else {
        result_body = result_body.child(result_empty(p));
    }
    column = column.child(
        tonal_card(p.surface_container_low.mix(p.primary, RESULT_TINT), p)
            .id("translation-result")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(tokens::SM))
            .p(px(tokens::MD))
            .child(result_head)
            .child(result_body),
    );
    // Where the work shows: what is going out, and how much of it.
    let status = if busy {
        div()
            .h(px(STATUS_H))
            .row()
            .items_center()
            .gap(px(tokens::XS))
            .rounded_full()
            .px(px(tokens::SM))
            .bg(accent.with_alpha(alpha::SELECTED).hsla())
            .child(icon("translate", STATUS_ICON, accent))
            .child(div().text_size(px(text::LABEL)).font_weight(FontWeight::MEDIUM).text_color(accent.hsla()).child(t("Translating…")))
    } else {
        div().h(px(STATUS_H))
    };
    column = column.child(div().row().items_center().justify_between().child(status).child(div().font_features(tabular_nums()).text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(ltr_isolate(&counter(&work.text)))));
    column = column.child(
        div()
            .row()
            .items_start()
            .gap(px(tokens::XS))
            .child(icon("keyboard", HINT_ICON, p.on_surface_variant))
            .child(div().flex_1().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(crate::bidi::paragraph(t("Translated as you type. Enter pastes it into the window you came from.")))),
    );
    let enter = {
        let model = state.model.clone();
        let output = output.clone();
        let input = state.input.clone();
        let request = work.clone();
        move |event: &KeyDownEvent, _: &mut Window, cx: &mut App| {
            // Shift+Enter is a new line; plain Enter pastes.
            if event.keystroke.key != "enter" || event.keystroke.modifiers.modified() || request.text.trim().is_empty() { return; }
            cx.stop_propagation();
            if let Some(value) = output.borrow().ready(&request) {
                input.update(cx, |field, cx| { field.set(""); cx.notify(); });
                let target = crate::plugins::previous_window(cx);
                paste_translation(value.text.clone(), target, cx);
            } else {
                // The idle timer would only ask for the same text again.
                let mut model = model.borrow_mut();
                model.paste_after = true;
                model.timer = None;
                translate_work(&output, &request, cx);
            }
        }
    };
    column.capture_key_down(enter).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counter_counts_characters_and_fills_its_single_placeholder() {
        let _language = mandara_i18n::scoped(Some(mandara_i18n::Lang::En));
        assert_eq!(counter("Hi مرحبا"), "8 / 5000");
        assert_eq!(counter(""), "0 / 5000");
        assert!(!counter("界").contains('{'));
    }

    #[test]
    fn target_choices_respect_provider_pairs_and_ignore_source_only_variants() {
        let languages = vec![
            Language { code: "en".into(), name: "English".into(), source: true, target: true, targets: vec!["ar".into()] },
            Language { code: "ar".into(), name: "Arabic".into(), source: true, target: true, targets: vec!["en".into()] },
            Language { code: "XX".into(), name: "Source only".into(), source: true, target: false, targets: vec![] },
        ];
        assert_eq!(targets(&languages, Some("EN")).map(|language| language.code.as_str()).collect::<Vec<_>>(), ["ar"]);
        assert_eq!(targets(&languages, None).count(), 2);
        let mut model = Model { preferences: None, source: Some("en".into()), target: "EN".into(), picker: None, query: String::new(), catalog: Rc::default(), output: Rc::default(), requested: None, timer: None, paste_after: false };
        normalize(&mut model, &languages);
        assert_eq!(model.target, "ar");
        model.source = Some("missing".into());
        normalize(&mut model, &languages);
        assert_eq!(model.source, None);
    }
}
