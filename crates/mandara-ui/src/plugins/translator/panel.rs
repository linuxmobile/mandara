//! The translation editor and searchable provider language picker.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{Animation, AnimationExt as _, AnyElement, App, AppContext as _, Div, Entity, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, SharedString, StatefulInteractiveElement, Styled, Task, Window, canvas, div, prelude::FluentBuilder as _, px};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_plugins::PanelCx;
use mandara_services::translator::{self as service, Backend as _, Language, Translation};
use mandara_theme::{Color, MandaraPalette};

use super::{Preferences, settings};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{alpha, icon_button, text, tokens};
use crate::plugins::integration::{self, Data};
use crate::plugins::panel_fx::{BadgeFit, pill_button, readable, rim, shape_badge};
use crate::state::shell;
use crate::text_field::TextField;

/// Catalogs change rarely; a failed read has an explicit retry button.
const CATALOG_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// Keep menu construction bounded; search reaches every advertised language.
const VISIBLE_LANGUAGES: usize = 40;
/// The input card's height: card padding (24) + the field's top padding
/// (8) + seven of the field's own 19px lines — whole lines at the fold,
/// and a writing area that matches the strip's scale.
const INPUT_H: f32 = 32.0 + 19.0 * 7.0;

// Fetch's poster stack (see plugins/fetch.rs): a flat column on the surface,
// mono eyebrows, giant display type, and one full-bleed primary strip whose
// translation is the hero. No cards around cards.

/// Page padding and the air between poster sections.
const PAD: f32 = 18.0;
const GAP: f32 = 8.0;
/// The strip's corner and padding; the input field shares the corner.
const CARD_RADIUS: f32 = 17.0;
const STRIP_PAD: f32 = 14.0;
/// Nested corners (glyph seats, list rows): one step past the medium token.
const INNER_RADIUS: f32 = tokens::MD + 2.0;
/// The header arch badge's side (Fetch's header badge).
const HEADER_BADGE: f32 = 28.0;
/// Mono eyebrow size (Fetch's labels) and the hero's leading.
const EYEBROW_PX: f32 = 11.0;
const DISPLAY_LEADING: f32 = 1.08;
/// The language hero: shared display size bounds, Unbounded's average glyph
/// advance as a share of its size, the arrow's share of the name size, and
/// the gaps around it (mirrors Fetch's hostname fitting).
const HERO_MAX_PX: f32 = 42.0;
const HERO_MIN_PX: f32 = 16.0;
const HERO_CHAR_W: f32 = 0.82;
const HERO_ARROW_SHARE: f32 = 0.8;
const HERO_GAP: f32 = 16.0;
const HERO_SUB_GAP: f32 = 7.0;
/// Pastel ticks under the hero names (Fetch's numeral ticks).
const TICK_W: f32 = 26.0;
const TICK_H: f32 = 5.0;
/// Pastel turns: source takes the CPU turn, target the GPU turn, the strip's
/// words block the battery turn (the desktop stats cards' own turns).
const TURN_HEADER: u32 = 0;
const TURN_SOURCE: u32 = 0;
const TURN_TARGET: u32 = 240;
const TURN_WORDS: u32 = 130;
/// Badge fits, one shape per kind: source a four-sided cookie, target a
/// diagonal pill, the strip's words a bun (panel_fx's measured fits).
const BADGE_SOURCE: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 4, depth: 0.2 }, 0.52, 0.0);
const BADGE_TARGET: BadgeFit = (mandara_core::shape::Shape::Pill, 0.48, 0.0);
const BADGE_WORDS: BadgeFit = (mandara_core::shape::Shape::Bun, 0.5, 0.0);
/// The translation strip: text size and leading, the empty dash, the
/// translating skeleton's bars and the decorative sunny's bleed and wash.
const RESULT_TEXT: f32 = 20.0;
const RESULT_LEADING: f32 = 1.35;
/// Lines the strip's scroll body shows at once: a whole number, so the
/// fold lands between lines instead of through one (slack goes below the
/// body, above the pill, where the strip's own fill hides it).
const RESULT_LINES: f32 = 3.0;
const RESULT_BODY_H: f32 = RESULT_TEXT * RESULT_LEADING * RESULT_LINES;
const EMPTY_DASH_PX: f32 = 30.0;
const SKELETON_H: f32 = 13.0;
const SKELETON_GAP: f32 = 9.0;
const SKELETON_W: [f32; 3] = [292.0, 248.0, 171.0];
const SUNNY_PX: f32 = 170.0;
const SUNNY_BLEED_X: f32 = 58.0;
const SUNNY_BLEED_Y: f32 = 66.0;
const SUNNY_ALPHA: f32 = 0.12;
const STRIP_EYEBROW_ALPHA: f32 = 0.72;
const EMPTY_DASH_ALPHA: f32 = 0.42;
const SKELETON_ALPHA: f32 = 0.22;
/// The strip's side block (Fetch's battery slot): width and figure size.
const STRIP_SIDE_W: f32 = 86.0;
const WORDS_FIG_PX: f32 = 32.0;
/// Oversized footer pills (Fetch's action buttons), hint leading, and the
/// opacity of a footer action with nothing to act on yet.
const FOOTER_BTN_H: f32 = 38.0;
const FOOTER_BTN_PAD: f32 = 16.0;
const FOOTER_BTN_GAP: f32 = 8.0;
const FOOTER_ICON: f32 = 14.0;
const FOOTER_TEXT: f32 = 13.0;
const HINT_LEADING: f32 = 1.3;
const DISABLED_OPACITY: f32 = 0.38;
/// The picker sheet: height, M3E extra-large top corner, title size, the
/// scrim's dim and the open animations (spatial for the sheet, effects for
/// the scrim), in milliseconds so no duration is a bare literal.
const SHEET_H: f32 = 438.0;
const SHEET_RADIUS: f32 = 28.0;
const SHEET_MS: u64 = 430;
const SCRIM_MS: u64 = 230;
const SCRIM_ALPHA: f32 = 0.52;
const SHEET_TITLE_PX: f32 = 26.0;
const HANDLE_W: f32 = 32.0;
const HANDLE_H: f32 = 4.0;
/// The picker: its search bar, a language row with its badge and glyphs, and
/// the sheet head's close button.
const SEARCH_H: f32 = 44.0;
const SEARCH_ICON: f32 = 16.0;
const LANGUAGE_ROW_H: f32 = 44.0;
const LANGUAGE_BADGE: f32 = 28.0;
const CHECK_ICON: f32 = 16.0;
const CLOSE_BTN: f32 = 34.0;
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
    /// Enter was pressed in the editor: translate on the next frame.
    submit: bool,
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
    /// The panel opening ([`PanelCx::opening`]) the editor last took the
    /// keyboard on: once per opening, however the panel closed.
    focused: Cell<u32>,
    /// The language picker was open on the last render: the editor takes
    /// the keyboard back once it closes (a language chosen, or Back).
    picking: Cell<bool>,
}

impl State {
    /// Keep editor input and language search independent of network requests.
    pub fn new(cx: &mut App) -> Self {
        let model = Rc::new(RefCell::new(Model { preferences: None, source: None, target: super::DEFAULT_TARGET.into(), picker: None, query: String::new(), catalog: Rc::default(), output: Rc::default(), requested: None, timer: None, paste_after: false }));
        let change = model.clone();
        let input = cx.new(|cx| TextField::new(String::new(), t("Text to translate"), true, Rc::new(move |_, _, cx| notify(&change, cx)), cx).multiline().bare());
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

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// The provider's display name, the header sub-line's one home for it.
fn provider_name(provider: service::Provider) -> &'static str {
    match provider {
        service::Provider::DeepLFree => t("DeepL Free"),
        service::Provider::DeepLPro => t("DeepL Pro"),
        service::Provider::LibreTranslate => t("LibreTranslate"),
    }
}

/// Fetch's header: the arch badge in its pastel, a mono eyebrow over the
/// provider, and the settings action at the end.
fn poster_header(palette: &MandaraPalette, mono: SharedString, provider: &'static str, trailing: Option<AnyElement>) -> Div {
    div()
        .flex_none()
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(shape_badge("translate", HEADER_BADGE, crate::plugins::panel_fx::BADGE_APP, TURN_HEADER, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().font_family(mono.clone()).text_size(px(EYEBROW_PX)).font_weight(FontWeight::BOLD).whitespace_nowrap().truncate().text_color(palette.on_surface_variant.hsla()).child(t("Text translation").to_uppercase()))
                .child(div().text_size(px(text::BODY)).text_color(palette.on_surface_variant.hsla()).truncate().child(provider)),
        )
        .when_some(trailing, |el, action| el.child(action))
}

/// The hero names' shared size: both names shrink together until the pair
/// (arrow and gaps included) fits the panel width, as Fetch fits its
/// hostname to the window.
fn hero_px(source: &str, target: &str) -> f32 {
    let avail = super::PANEL_W - PAD * 2.0 - HERO_GAP * 2.0;
    let ems = (source.chars().count() + target.chars().count()) as f32 * HERO_CHAR_W + HERO_ARROW_SHARE;
    (avail / ems).clamp(HERO_MIN_PX, HERO_MAX_PX)
}

/// Open the picker sheet on `side` with a fresh search, keyboard in it.
fn open_picker(model: &Rc<RefCell<Model>>, search: &Entity<TextField>, side: Side, window: &mut Window, cx: &mut App) {
    { let mut model = model.borrow_mut(); model.picker = Some(side); model.query.clear(); }
    search.update(cx, |field, cx| { field.set(""); field.focus(window, cx); cx.notify(); });
    notify(model, cx);
}

/// One searchable language: a tonal row with its shape badge, name, code
/// and a check when it is the chosen one.
fn language_row(
    id: impl Into<gpui::ElementId>,
    name: String,
    code: Option<String>,
    selected: bool,
    fit: BadgeFit,
    turn: u32,
    palette: &MandaraPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    let accent = readable(palette.primary, palette);
    let fill = if selected { accent.with_alpha(alpha::SELECTED) } else { palette.surface_container };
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
        .child(shape_badge("globe", LANGUAGE_BADGE, fit, turn, palette))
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
        .child(shape_badge("globe", LANGUAGE_BADGE + tokens::XL, BADGE_SOURCE, TURN_SOURCE, palette))
        .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(note.to_string()))
}

/// Fetch's decorative sunny wash bleeding off the strip's top-right corner:
/// a six-lobed cookie in the on-primary ink at low alpha, cropped by the
/// strip's rounded clip.
fn sunny_div(palette: &MandaraPalette) -> Div {
    let fill = palette.on_primary.with_alpha(SUNNY_ALPHA);
    let shape = mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 };
    div().relative().size(px(SUNNY_PX)).flex_none().child(
        canvas(
            move |_, _, _| {},
            move |b, _, window, _| {
                if let Some(path) = shape.gpui_path(b.origin, f32::from(b.size.width), f32::from(b.size.height)) {
                    window.paint_path(path, fill.hsla());
                }
            },
        )
        .absolute()
        .inset_0(),
    )
    .absolute()
    .right(px(-SUNNY_BLEED_X))
    .top(px(-SUNNY_BLEED_Y))
}

/// The sheet's searchable list: a search pill and grouped tonal results.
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
    let (fit, turn) = match side { Side::Source => (BADGE_SOURCE, TURN_SOURCE), Side::Target => (BADGE_TARGET, TURN_TARGET) };
    let mut rows = div().id("translator-languages").flex_1().min_h_0().overflow_y_scroll().row().flex_col().gap(px(tokens::XS));
    if matches!(side, Side::Source) {
        rows = rows.child(language_row("translation-auto", t("Detect automatically").to_string(), None, model.source.is_none(), fit, turn, p, choose(None)));
    }
    for language in matching.iter().take(VISIBLE_LANGUAGES) {
        let selected = match side {
            Side::Source => model.source.as_deref().is_some_and(|code| code.eq_ignore_ascii_case(&language.code)),
            Side::Target => model.target.eq_ignore_ascii_case(&language.code),
        };
        rows = rows.child(language_row(SharedString::from(format!("translation-language-{}", language.code)), language.name.clone(), Some(language.code.clone()), selected, fit, turn, p, choose(Some(language.code.clone()))));
    }
    if matching.is_empty() {
        rows = rows.child(empty_picker(if loading { t("Loading…") } else { t("No matches") }, p));
    } else if matching.len() > VISIBLE_LANGUAGES {
        rows = rows.child(div().px(px(tokens::SM)).text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).child(t("Search to find more languages")));
    }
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
        .into_any_element()
}

/// Paste `work`'s translation now if it has landed; otherwise queue it to
/// paste the moment it does (the Enter key and the Paste pill share this).
fn paste_request(model: &Rc<RefCell<Model>>, output: &Rc<RefCell<Data<Work, Translation>>>, input: &Entity<TextField>, work: &Work, cx: &mut App) {
    if let Some(value) = output.borrow().ready(work) {
        input.update(cx, |field, cx| { field.set(""); cx.notify(); });
        let target = crate::plugins::previous_window(cx);
        paste_translation(value.text.clone(), target, cx);
    } else {
        // The idle timer would only ask for the same text again.
        let mut model = model.borrow_mut();
        model.paste_after = true;
        model.timer = None;
        translate_work(output, work, cx);
    }
}

/// An oversized footer pill action (Fetch's footer pair), dimmed while it
/// has nothing to act on.
fn footer_pill(
    id: &'static str,
    icon_name: &'static str,
    label: &'static str,
    fill: Color,
    ink: Color,
    enabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .occlude()
        .h(px(FOOTER_BTN_H))
        .px(px(FOOTER_BTN_PAD))
        .rounded_full()
        .bg(fill.hsla())
        .flex()
        .items_center()
        .gap(px(FOOTER_BTN_GAP))
        .cursor_pointer()
        .when(!enabled, |el| el.opacity(DISABLED_OPACITY))
        .child(icon(icon_name, FOOTER_ICON, ink))
        .child(div().text_size(px(FOOTER_TEXT)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).child(label))
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// The translation strip: Fetch's full-bleed primary band carrying the
/// result at reading size, its detected-language pill, and the words count
/// in the battery slot. The last result stays up while a new one flies.
fn translation_strip(palette: &MandaraPalette, mono: SharedString, busy: bool, text: Option<String>, pill: Option<String>, words: usize) -> Div {
    let on_tint = palette.on_primary.with_alpha(STRIP_EYEBROW_ALPHA);
    let mut body = div().id("translation-result").h(px(RESULT_BODY_H)).flex_none().overflow_y_scroll().flex().flex_col();
    if let Some(text) = &text {
        body = body.child(div().line_height(gpui::relative(RESULT_LEADING)).text_size(px(RESULT_TEXT)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_primary.hsla()).child(crate::bidi::paragraph(text.clone())));
    } else if busy {
        body = body.child(div().flex().flex_col().gap(px(SKELETON_GAP)).children(SKELETON_W.iter().map(|w| {
            div().w(px(*w)).h(px(SKELETON_H)).rounded_full().bg(palette.on_primary.with_alpha(SKELETON_ALPHA).hsla()).flex_none()
        })));
    } else {
        body = body
            .child(div().font_family(UNBOUNDED).text_size(px(EMPTY_DASH_PX)).line_height(px(EMPTY_DASH_PX * DISPLAY_LEADING)).font_weight(FontWeight::BLACK).text_color(palette.on_primary.with_alpha(EMPTY_DASH_ALPHA).hsla()).child("—"))
            .child(div().mt(px(tokens::XS)).text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(on_tint.hsla()).child(t("Your translation appears here")));
    }
    let mut main = div()
        .flex_1()
        .min_w(px(0.0))
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(tokens::SM))
        .child(div().font_family(mono.clone()).text_size(px(EYEBROW_PX)).font_weight(FontWeight::BOLD).text_color(on_tint.hsla()).child(if busy { t("Translating…").to_uppercase() } else { t("Translation").to_uppercase() }))
        .child(body)
        .child(div().flex_1().min_h_0());
    if text.is_some()
        && let Some(label) = &pill
    {
        main = main.child(
            div().flex().row().child(
                div()
                    .flex_none()
                    .rounded_full()
                    .bg(palette.on_primary.hsla())
                    .px(px(tokens::LG))
                    .py(px(tokens::SM))
                    .flex()
                    .items_center()
                    .gap(px(tokens::SM))
                    .child(div().text_size(px(FOOTER_TEXT)).font_weight(FontWeight::SEMIBOLD).text_color(palette.primary.hsla()).child(label.clone())),
            ),
        );
    }
    div()
        .relative()
        .overflow_hidden()
        .rounded(px(crate::style::radius(CARD_RADIUS)))
        .bg(palette.primary.hsla())
        .flex_1()
        .min_h_0()
        .flex()
        .gap(px(tokens::MD))
        .p(px(STRIP_PAD))
        .child(sunny_div(palette))
        .child(main)
        .child(
            div()
                .w(px(STRIP_SIDE_W))
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(tokens::XS))
                .child(shape_badge("note", HEADER_BADGE, BADGE_WORDS, TURN_WORDS, palette))
                .child(div().font_family(mono.clone()).text_size(px(EYEBROW_PX)).font_weight(FontWeight::BOLD).text_color(on_tint.hsla()).child(t("Words").to_uppercase()))
                .child(div().font_family(UNBOUNDED).text_size(px(WORDS_FIG_PX)).line_height(px(WORDS_FIG_PX * DISPLAY_LEADING)).font_weight(FontWeight::BLACK).font_features(tabular_nums()).text_color(palette.on_primary.hsla()).child(words.to_string()))
                .child(div().font_family(mono).text_size(px(EYEBROW_PX)).font_weight(FontWeight::BOLD).text_color(on_tint.hsla()).child(t("In result").to_uppercase())),
        )
}

/// One hero name: the source or the target, in the display face, opening
/// its picker sheet when clicked.
fn hero_name(id: &'static str, label: String, size: f32, ink: Color, on_click: impl Fn(&mut Window, &mut App) + 'static) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .cursor_pointer()
        .focusable()
        .tab_index(0)
        .occlude()
        .child(
            div()
                .font_family(UNBOUNDED)
                .font_weight(FontWeight::BLACK)
                .text_size(px(size))
                .line_height(px(size * DISPLAY_LEADING))
                .whitespace_nowrap()
                .text_color(ink.hsla())
                .child(label),
        )
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// A hero sub-line: a pastel tick and its mono fact (the mode, or the code).
fn tick_row(tick: Color, label: String, palette: &MandaraPalette, mono: SharedString) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(tokens::SM))
        .child(div().w(px(TICK_W)).h(px(TICK_H)).rounded_full().bg(tick.hsla()).flex_none())
        .child(div().font_family(mono).text_size(px(EYEBROW_PX)).text_color(palette.on_surface_variant.hsla()).child(label))
}

/// Ease-out quint for the sheet's rise: fast, then a long soft settle.
fn sheet_ease(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u * u * u
}

/// Sends `request` to the provider (the Translate button and Enter).
fn translate(output: &Rc<RefCell<Data<Work, Translation>>>, request: Work, cx: &mut App) {
    integration::load(output, request.clone(), true, Duration::ZERO, move |_| super::translate(&request.preferences, &request.text, request.source.as_deref(), &request.target), cx);
}

/// Copies through the clipboard service, which owns the selection itself:
/// a copy from a panel that is closing must not depend on its keyboard
/// focus. Falls back to the surface's own clipboard.
fn copy(text: &str, cx: &mut App) {
    if let Err(error) = mandara_services::clipboard::serve(text.as_bytes().to_vec(), None) {
        tracing::debug!("translator copy through the clipboard service failed: {error}");
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
    }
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
    let mono = fonts(cx).mono;
    let setup = pill_button("translator-settings", Some("sliders"), t("Settings"), accent, p, |_, cx| crate::state::open_studio_at(Some("plugins/translator/settings".into()), cx)).focusable().tab_index(0).into_any_element();
    let mut column = div()
        .size_full()
        .overflow_hidden()
        .p(px(PAD))
        .flex()
        .flex_col()
        .gap(px(GAP))
        .child(poster_header(p, mono.clone(), provider_name(preferences.connection.provider), Some(setup)));

    // The language hero: source pinned left, target right, the arrow between
    // them where the old direction seat sat. Each name opens its sheet.
    let source_name = match source.as_deref() {
        Some(code) => name(&languages, Some(code)),
        None => t("Auto").to_string(),
    };
    let target_name = name(&languages, Some(&target));
    let hero = hero_px(&source_name, &target_name);
    let open_source = {
        let model = state.model.clone();
        let search = state.search.clone();
        move |window: &mut Window, cx: &mut App| open_picker(&model, &search, Side::Source, window, cx)
    };
    let open_target = {
        let model = state.model.clone();
        let search = state.search.clone();
        move |window: &mut Window, cx: &mut App| open_picker(&model, &search, Side::Target, window, cx)
    };
    let source_sub = match source.as_deref() {
        Some(code) => ltr_isolate(&code.to_uppercase()),
        None => t("Detect automatically").to_string(),
    };
    column = column.child(
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(HERO_SUB_GAP))
            .child(
                div()
                    .row()
                    .items_center()
                    .justify_between()
                    .gap(px(HERO_GAP))
                    .child(hero_name("translation-source", source_name, hero, p.on_surface, open_source))
                    .child(
                        div()
                            .flex_none()
                            .font_family(UNBOUNDED)
                            .font_weight(FontWeight::BLACK)
                            .text_size(px(hero * HERO_ARROW_SHARE))
                            .line_height(px(hero * DISPLAY_LEADING))
                            .text_color(p.primary.hsla())
                            .child("→"),
                    )
                    .child(hero_name("translation-target", target_name, hero, p.primary, open_target)),
            )
            .child(
                div()
                    .row()
                    .items_center()
                    .justify_between()
                    .child(tick_row(crate::plugins::panel_fx::pastel(p, TURN_SOURCE), source_sub, p, mono.clone()))
                    .child(tick_row(crate::plugins::panel_fx::pastel(p, TURN_TARGET), ltr_isolate(&target.to_uppercase()), p, mono.clone())),
            ),
    );

    let catalog_error = catalog.borrow().error.clone();
    if let Some(error) = catalog_error {
        let model = state.model.clone();
        let preferences = preferences.clone();
        column = column.child(
            tonal_card(p.surface_container_low, p)
                .flex_none()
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

    column = column.child(
        div()
            .flex_none()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(px(tokens::SM))
            .child(div().font_family(mono.clone()).text_size(px(EYEBROW_PX)).font_weight(FontWeight::BOLD).text_color(p.on_surface_variant.hsla()).child(t("Your text").to_uppercase()))
            .child(
                div()
                    .id("translation-input")
                    .h(px(INPUT_H))
                    .flex_none()
                    .rounded(px(crate::style::radius(CARD_RADIUS)))
                    .bg(p.surface_container_low.hsla())
                    .border_1()
                    .border_color((if state.input.read(cx).is_focused(window) { p.primary } else { p.surface_container_high }).hsla())
                    .p(px(tokens::MD))
                    .pr(px(tokens::LG))
                    .overflow_y_scroll()
                    .child(state.input.clone()),
            ),
    );

    let (error, value, busy) = {
        let result = output.borrow();
        (result.error.clone(), result.value.as_ref().map(|value| (value.text.clone(), value.source.clone())), result.busy())
    };
    if let Some(error) = error {
        column = column.child(
            div()
                .flex_none()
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

    // The detected language the provider reported (or the chosen source):
    // the strip pill's one statement.
    let pill_label = value.as_ref().and_then(|(_, detected)| {
        let code = detected.as_ref().or(source.as_ref())?;
        let lang_name = languages.iter().find(|language| language.code.eq_ignore_ascii_case(code))?;
        Some(tf("Detected: {language}", &[("language", &lang_name.name)]))
    });
    let words = value.as_ref().map_or(0, |(text, _)| text.split_whitespace().count());
    let result_text = value.as_ref().map(|(text, _)| text.clone());
    column = column.child(translation_strip(p, mono.clone(), busy, result_text.clone(), pill_label, words));

    // Footer: the hint sits on the buttons' baseline; Copy is tonal, Paste
    // (Enter's visible twin) is the one filled action.
    let paste_click = {
        let model = state.model.clone();
        let output = output.clone();
        let input = state.input.clone();
        let request = work.clone();
        move |_: &mut Window, cx: &mut App| paste_request(&model, &output, &input, &request, cx)
    };
    let copy_text = result_text.clone();
    column = column.child(
        div()
            .flex_none()
            .row()
            .items_end()
            .gap(px(tokens::MD))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .font_family(mono.clone())
                    .text_size(px(EYEBROW_PX))
                    .line_height(gpui::relative(HINT_LEADING))
                    .text_color(p.on_surface_variant.hsla())
                    .child(crate::bidi::paragraph(t("Translated as you type. Enter pastes back"))),
            )
            .child(footer_pill("translation-copy", "copy", t("Copy"), p.surface_container_high, p.on_surface, result_text.is_some(), move |_, cx| {
                if let Some(text) = &copy_text {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
                }
            }))
            .child(footer_pill("translation-paste", "undo", t("Paste translation"), p.primary, p.on_primary, result_text.is_some(), paste_click)),
    );

    let keys = {
        let model = state.model.clone();
        let output = output.clone();
        let input = state.input.clone();
        let request = work.clone();
        move |event: &KeyDownEvent, _: &mut Window, cx: &mut App| {
            // Esc closes the picker sheet; plain Enter pastes (Shift+Enter
            // stays a new line, and an empty editor never pastes).
            if event.keystroke.key == "escape" && picker_side.is_some() {
                cx.stop_propagation();
                { model.borrow_mut().picker = None; }
                notify(&model, cx);
                return;
            }
            if event.keystroke.key != "enter" || event.keystroke.modifiers.modified() || request.text.trim().is_empty() { return; }
            cx.stop_propagation();
            paste_request(&model, &output, &input, &request, cx);
        }
    };
    column = column.capture_key_down(keys);
    let Some(side) = picker_side else { return column.into_any_element(); };

    // The picker sheet springs over the column's lower half; the hero names
    // stay visible above it under the scrim.
    let loading = { let catalog = catalog.borrow(); catalog.value.is_none() && catalog.busy() };
    let search_focused = state.search.read(cx).is_focused(window);
    let reduce = mandara_core::spring::motion_profile().reduce;
    let sheet_anim = if reduce { Duration::ZERO } else { Duration::from_millis(SHEET_MS) };
    let scrim_anim = if reduce { Duration::ZERO } else { Duration::from_millis(SCRIM_MS) };
    let close_scrim = state.model.clone();
    let scrim = div()
        .id("translator-sheet-scrim")
        .absolute()
        .inset_0()
        .bg(gpui::black().opacity(SCRIM_ALPHA))
        .occlude()
        .on_click(move |_, _, cx| {
            close_scrim.borrow_mut().picker = None;
            notify(&close_scrim, cx);
        })
        .with_animation("translator-scrim", Animation::new(scrim_anim), |el, delta| el.opacity(delta));
    let close_head = state.model.clone();
    let (side_label, side_title) = match side {
        Side::Source => (t("Source language"), match source.as_deref() {
            Some(code) => name(&languages, Some(code)),
            None => t("Auto").to_string(),
        }),
        Side::Target => (t("Target language"), name(&languages, Some(&target))),
    };
    let sheet = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(0.0))
        .h(px(SHEET_H))
        .rounded_t(px(crate::style::radius(SHEET_RADIUS)))
        .bg(p.surface_container_low.hsla())
        .flex()
        .flex_col()
        .gap(px(tokens::SM))
        .p(px(PAD))
        .pt(px(tokens::SM))
        .child(div().w_full().flex().justify_center().child(div().w(px(HANDLE_W)).h(px(HANDLE_H)).rounded_full().bg(p.surface_container_high.hsla())))
        .child(
            div()
                .w_full()
                .row()
                .items_start()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(div().font_family(mono.clone()).text_size(px(EYEBROW_PX)).font_weight(FontWeight::BOLD).text_color(p.on_surface_variant.hsla()).child(side_label.to_uppercase()))
                        .child(div().font_family(UNBOUNDED).font_weight(FontWeight::BLACK).text_size(px(SHEET_TITLE_PX)).line_height(px(SHEET_TITLE_PX * DISPLAY_LEADING)).text_color(p.on_surface.hsla()).child(side_title))
                        .child(div().font_family(mono.clone()).text_size(px(EYEBROW_PX)).text_color(p.on_surface_variant.hsla()).child(provider_name(preferences.connection.provider))),
                )
                .child(icon_button("translator-sheet-close", "close", CLOSE_BTN, p.on_surface_variant, Some(p.surface_container_high), move |_, cx| {
                    close_head.borrow_mut().picker = None;
                    notify(&close_head, cx);
                })),
        )
        .child(picker(state, side, &languages, p, search_focused, loading))
        .with_animation("translator-sheet", Animation::new(sheet_anim).with_easing(sheet_ease), |el, delta| el.bottom(px(-SHEET_H * (1.0 - delta))));
    div().relative().size_full().child(column).child(scrim).child(sheet).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hero_names_shrink_together_and_never_below_the_floor() {
        let short = hero_px("Auto", "Spanish");
        assert!(short <= HERO_MAX_PX && short > HERO_MIN_PX, "{short}");
        let long = hero_px("Portuguese", "Japanese");
        assert!(long < short && long >= HERO_MIN_PX, "{long}");
        assert!(hero_px("Chinese (Simplified)", "Portuguese") >= HERO_MIN_PX);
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
