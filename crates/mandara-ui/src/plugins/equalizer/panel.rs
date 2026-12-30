//! The equalizer's poster panel: active preset and strongest band, a live
//! response strip with the preamp figure, ten Material 3 Expressive vertical
//! sliders, and a grouped, scrollable presets page with the per-output
//! switch. Every block's height is accounted for in content-box pixels.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, PathBuilder, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, point, prelude::FluentBuilder as _, px, size,
};
use gpui_m3::{Button, ButtonSize, ButtonVariant, LoadingIndicator, Slider, SliderSize, Switch};
use mandara_config::equalizer::{BAND_COUNT, BANDS_HZ, EqualizerSettings, GAIN_RANGE_DB, GAIN_STEP_DB, Gains, PREAMP_RANGE_DB, PresetRef, response};
use mandara_core::{ToGpui as _, oklab_gradient};
use mandara_i18n::{t, tf};
use mandara_plugins::PanelCx;
use mandara_services::equalizer::Status;
use mandara_theme::{Color, MandaraPalette};

use super::super::panel_fx::{ANGLE_DOWN_DEG, BADGE_APP, BadgeFit, ViewSet, alpha, pastel, readable, redraw_in, shape_badge};
use super::super::panel_fx::controls;
use super::{choose, existing, settings, toggle, update_settings};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{reveal, text, tokens};

pub const PANEL_W: f32 = 500.0;
/// The panel's height with nothing but the header (before the first frame).
pub const MIN_H: f32 = PAD * 2.0 + HEADER_H;
const PAD: f32 = 18.0;
const BLOCK_GAP: f32 = tokens::SM;
const ZERO_PX: f32 = 0.0;
const SIZE_EPSILON_PX: f32 = 0.5;

/// Header: badge, titles and the M3E power pill.
const HEADER_H: f32 = 44.0;
const HEADER_BADGE_PX: f32 = 36.0;
const HEADER_GAP_PX: f32 = 12.0;
const HEAD_LINE_GAP_PX: f32 = 1.0;
const HEADER_EYEBROW_PX: f32 = 11.0;
const HEADER_EYEBROW_H: f32 = 15.0;
const HEADER_SUB_PX: f32 = 14.0;
const HEADER_SUB_H: f32 = 19.0;
const HEADER_SPINNER_PX: f32 = 16.0;
const HEADER_SUB_GAP_PX: f32 = 6.0;

/// A problem note under the header (or identity).
const NOTE_H: f32 = 34.0;
const NOTE_RADIUS_PX: f32 = 12.0;
const NOTE_PAD_X_PX: f32 = 12.0;
const NOTE_GAP_PX: f32 = 8.0;
const NOTE_ICON_PX: f32 = 15.0;
const NOTE_FILL: (f32, f32) = (0.14, 0.11);

/// Hero: active preset → strongest gain, with the consequence line below.
const EYEBROW_H: f32 = 16.0;
const EYEBROW_PX: f32 = 10.5;
const GIANT_GAP_PX: f32 = tokens::SM;
const GIANT_H: f32 = 46.0;
const GIANT_MAX_PX: f32 = 40.0;
const GIANT_MIN_PX: f32 = 21.0;
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_ARROW_UNITS: f32 = 2.0;
const GIANT_UNIT_UNITS: f32 = 1.25;
const GIANT_WORD_CHARS: usize = 17;
const GIANT_UNIT_SHARE: f32 = 0.52;
const GIANT_UNIT_GAP_PX: f32 = 3.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H: f32 = 18.0;
const SUBROW_TEXT_PX: f32 = 12.5;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
const SUBROW_GAP_INNER_PX: f32 = tokens::SM;
const HERO_H: f32 = EYEBROW_H + GIANT_GAP_PX + GIANT_H + SUBROW_GAP_PX + SUBROW_H;

/// The primary strip: frequency and band gains above, the response curve below.
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_H: f32 = 154.0;
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_GAP_PX: f32 = 4.0;
const STRIP_TOP_H: f32 = 80.0;
const STRIP_MAIN_GAP_PX: f32 = 10.0;
const STRIP_EYEBROW_H: f32 = 15.0;
const STRIP_EYEBROW_PX: f32 = 10.5;
const STRIP_BIG_GAP_PX: f32 = 4.0;
const STRIP_BIG_ROW_H: f32 = 48.0;
const STRIP_BIG_PX: f32 = 38.0;
const STRIP_UNIT_SHARE: f32 = 0.52;
const STRIP_PILL_H: f32 = 34.0;
const STRIP_PILL_PAD_X_PX: f32 = 16.0;
const STRIP_PILL_GAP_PX: f32 = 12.0;
const STRIP_PILL_TEXT_PX: f32 = 12.5;
const STRIP_SIDE_W: f32 = 126.0;
const STRIP_SIDE_HEAD_H: f32 = 28.0;
const STRIP_SIDE_BADGE_PX: f32 = 28.0;
const STRIP_SIDE_GAP_PX: f32 = 8.0;
const STRIP_SIDE_BIG_MT_PX: f32 = 3.0;
const STRIP_SIDE_BIG_H: f32 = 36.0;
const STRIP_SIDE_BIG_PX: f32 = 27.0;
const STRIP_SIDE_BIG_LONG_PX: f32 = 21.0;
const STRIP_SIDE_BIG_CHARS: usize = 4;
const STRIP_SIDE_UNIT_SHARE: f32 = 0.55;
const STRIP_SIDE_SUB_MT_PX: f32 = 1.0;
const STRIP_SIDE_SUB_H: f32 = 12.0;
const STRIP_SIDE_SUB_PX: f32 = 10.0;
const STRIP_SUNNY_PX: f32 = 210.0;
const STRIP_SUNNY_BLEED_PX: f32 = 56.0;
const STRIP_SUNNY_TOP_BLEED_PX: f32 = 62.0;
const STRIP_SUNNY_ALPHA: f32 = 0.13;
const STRIP_OFF_SUNNY_ALPHA: f32 = 0.055;
const STRIP_BAD_SUNNY_ALPHA: f32 = 0.10;
const STRIP_EYEBROW_ALPHA: f32 = 0.68;
const STRIP_BAD_L: f32 = 0.8;
const STRIP_BAD_C: f32 = 0.09;
const STRIP_BAD_INK_L: f32 = 0.27;
const STRIP_BAD_INK_C: f32 = 0.05;
const STRIP_CURVE_H: f32 = 42.0;
const STRIP_CURVE_PAD_PX: f32 = 4.0;
const STRIP_CURVE_SPAN_DB: f32 = 9.0;
const STRIP_CURVE_LINE_PX: f32 = 2.8;
const STRIP_CURVE_FILL_ALPHA: f32 = 0.22;
const STRIP_CURVE_BASE_ALPHA: f32 = 0.18;
const STRIP_CURVE_DOT_PX: f32 = 4.6;

/// The all-presets doorway row and its little shape deck.
const ALL_PRESETS_RADIUS_PX: f32 = 27.0;
const ALL_PRESETS_H: f32 = 54.0;
const ALL_PRESETS_PAD_L: f32 = 8.0;
const ALL_PRESETS_PAD_R: f32 = 12.0;
const ALL_PRESETS_GAP_PX: f32 = 12.0;
const ALL_PRESETS_BADGE_PX: f32 = 36.0;
const ALL_PRESETS_TITLE_PX: f32 = 15.0;
const ALL_PRESETS_TITLE_H: f32 = 19.0;
const ALL_PRESETS_SUB_PX: f32 = 12.0;
const ALL_PRESETS_SUB_H: f32 = 16.0;
const ALL_PRESETS_CHEVRON_PX: f32 = 20.0;
const DECK_BADGE_PX: f32 = 22.0;
const DECK_OVERLAP_PX: f32 = 8.0;
const ALL_PRESETS_HOVER_LIFT: f32 = 0.04;

/// Bands: section head, then ten vertical M3E sliders.
const SECTION_HEAD_H: f32 = 16.0;
const BANDS_HEAD_GAP_PX: f32 = 6.0;
const CONSOLE_RADIUS_PX: f32 = 24.0;
const CONSOLE_PAD_X_PX: f32 = 10.0;
const CONSOLE_PAD_Y_PX: f32 = 12.0;
const CONSOLE_H: f32 = 176.0;
const BAND_VALUE_H: f32 = 14.0;
const BAND_VALUE_PX: f32 = 10.5;
const BAND_LABEL_GAP_PX: f32 = 4.0;
const FADER_H: f32 = 116.0;
const BAND_HZ_H: f32 = 14.0;
const BAND_HZ_PX: f32 = 10.5;
const BAND_OFF_OPACITY: f32 = 0.58;
const BANDS_BLOCK_H: f32 = SECTION_HEAD_H + BANDS_HEAD_GAP_PX + CONSOLE_H;

/// Preamp card: the switch row, and the manual slider only when fixed.
const PREAMP_RADIUS_PX: f32 = 26.0;
const PREAMP_PAD_T: f32 = 10.0;
const PREAMP_PAD_B: f32 = 10.0;
const PREAMP_PAD_L: f32 = 10.0;
const PREAMP_PAD_R: f32 = 12.0;
const PREAMP_ROW_H: f32 = 34.0;
const PREAMP_GAP_PX: f32 = 10.0;
const PREAMP_BADGE_PX: f32 = 32.0;
const PREAMP_TITLE_PX: f32 = 14.0;
const PREAMP_TITLE_H: f32 = 18.0;
const PREAMP_SUB_PX: f32 = 12.0;
const PREAMP_SUB_H: f32 = 15.0;
const MANUAL_GAP_PX: f32 = 8.0;
const MANUAL_SLIDER_H: f32 = 28.0;
const MANUAL_LINE_GAP_PX: f32 = 2.0;
const MANUAL_ENDS_H: f32 = 12.0;
const MANUAL_ENDS_PX: f32 = 10.0;
const PREAMP_TRACK_W: f32 = PANEL_W - PAD * 2.0 - PREAMP_PAD_L - PREAMP_PAD_R;

/// Footer hint on the home page.
const FOOTER_HINT_H: f32 = 16.0;
const FOOTER_HINT_PX: f32 = 10.5;
const FOOTER_HINT_GAP_PX: f32 = tokens::SM;
const FOOTER_HINT_ICON_PX: f32 = 13.0;

/// Presets page: back pill, identity, grouped scrollable list, output row, Done.
const BACK_H: f32 = 30.0;
const IDENTITY_BADGE_PX: f32 = 42.0;
const IDENTITY_GAP_PX: f32 = tokens::MD;
const IDENTITY_EYEBROW_H: f32 = 16.0;
const IDENTITY_TITLE_PX: f32 = 20.0;
const IDENTITY_TITLE_H: f32 = 25.0;
const IDENTITY_SUB_PX: f32 = 12.5;
const IDENTITY_SUB_H: f32 = 17.0;
const IDENTITY_H: f32 = 16.0 + 1.0 + 25.0 + 1.0 + 17.0;
const LIST_HEAD_GAP_PX: f32 = 4.0;
const LIST_MAX_H: f32 = 420.0;
const LIST_FADE_PX: f32 = 24.0;
const GROUP_HEAD_H: f32 = 16.0;
const GROUP_HEAD_PAD_X_PX: f32 = 6.0;
const GROUP_HEAD_PX: f32 = 10.0;
const GROUP_GAP: f32 = 12.0;
const ROW_H: f32 = 52.0;
const ROW_GAP: f32 = 6.0;
const ROW_RADIUS_PX: f32 = 26.0;
const ROW_PAD_L: f32 = 9.0;
const ROW_PAD_R: f32 = 12.0;
const ROW_GAP_INNER_PX: f32 = 10.0;
const ROW_BADGE_PX: f32 = 34.0;
const ROW_NAME_PX: f32 = 14.0;
const ROW_NAME_H: f32 = 18.0;
const ROW_SUB_PX: f32 = 11.5;
const ROW_SUB_H: f32 = 15.0;
const ROW_HOVER_LIFT: f32 = 0.035;
const ROW_RADIO_PX: f32 = 22.0;
const ROW_CHECK_PX: f32 = 15.0;
const ROW_RADIO_ALPHA: f32 = 0.55;
const OWN_H: f32 = 58.0;
const OWN_RADIUS_PX: f32 = 29.0;
const OWN_PAD_L: f32 = 9.0;
const OWN_PAD_R: f32 = 12.0;
const OWN_GAP_PX: f32 = 10.0;
const OWN_BADGE_PX: f32 = 36.0;
const OWN_TITLE_PX: f32 = 14.0;
const OWN_TITLE_H: f32 = 18.0;
const OWN_SUB_PX: f32 = 11.5;
const OWN_SUB_H: f32 = 15.0;
const FOOTER_H: f32 = 40.0;
const FOOTER_PILL_GAP_PX: f32 = tokens::MD;

/// Page navigation: the slide-and-fade travel and its frame step.
const NAV_TRAVEL_PX: f32 = 14.0;
const NAV_DUR: Duration = Duration::from_millis(240);
const NAV_STEP: Duration = Duration::from_millis(16);

/// The response curve, recomputed only when its gains change.
const CURVE_POINTS: usize = 96;

/// Pastel turns from the accent's hue (degrees): one per preset kind and seat.
const TURN_BUILTIN: u32 = 0;
const TURN_CUSTOM: u32 = 100;
const TURN_YOURS: u32 = 205;
const TURN_NAV: u32 = TURN_CUSTOM;
const TURN_PREAMP: u32 = 275;
const TURN_DEVICE: u32 = TURN_YOURS;

/// Each kind's M3E shape fit, kept on every surface.
const BADGE_BUILTIN: BadgeFit = (gpui_m3::ShapeName::Cookie4, 0.52, 0.0);
const BADGE_CUSTOM: BadgeFit = (gpui_m3::ShapeName::Clover4, 0.5, 0.0);
const BADGE_YOURS: BadgeFit = (gpui_m3::ShapeName::Heart, 0.46, 0.02);
const BADGE_NAV: BadgeFit = (gpui_m3::ShapeName::Clover4, 0.5, 0.0);
const BADGE_PREAMP: BadgeFit = (gpui_m3::ShapeName::Cookie6, 0.5, 0.0);
const BADGE_DEVICE: BadgeFit = (gpui_m3::ShapeName::Cookie12, 0.5, 0.0);

/// Band labels, Hz.
const HZ_LABELS: [&str; BAND_COUNT] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Home,
    Presets,
}

/// The drawn curve, recomputed only when its gains change.
struct CurveCache {
    gains: Option<Gains>,
    points: [f32; CURVE_POINTS],
}

impl CurveCache {
    fn points(&mut self, gains: &Gains) -> [f32; CURVE_POINTS] {
        if self.gains.as_ref() != Some(gains) {
            response::fill(gains, 0.0, &mut self.points);
            self.gains = Some(*gains);
        }
        self.points
    }
}

/// The panel's view state: the open page, its navigation transition, the
/// selected-row scroll reveal and the curve cache. Created once per panel view.
struct PanelState {
    page: Cell<Page>,
    opening: Cell<u32>,
    nav_at: Cell<Option<Instant>>,
    nav_forward: Cell<bool>,
    reveal_selected: Cell<bool>,
    views: ViewSet,
    scroll: ScrollHandle,
    scrollbar: Rc<crate::scrollbar::ScrollbarState>,
    curve: RefCell<CurveCache>,
}

impl PanelState {
    fn new() -> Self {
        Self {
            page: Cell::new(Page::Home),
            opening: Cell::new(u32::MAX),
            nav_at: Cell::new(None),
            nav_forward: Cell::new(true),
            reveal_selected: Cell::new(false),
            views: ViewSet::default(),
            scroll: ScrollHandle::new(),
            scrollbar: crate::scrollbar::ScrollbarState::new(),
            curve: RefCell::new(CurveCache { gains: None, points: [0.0; CURVE_POINTS] }),
        }
    }

    fn open(&self, page: Page, cx: &mut App) {
        self.page.set(page);
        self.nav_at.set(Some(Instant::now()));
        self.nav_forward.set(page == Page::Presets);
        self.reveal_selected.set(page == Page::Presets);
        self.views.notify(cx);
    }
}

fn band_id(i: usize) -> ElementId {
    ElementId::named_usize("eq-band", i)
}

const AUTO_SWITCH_ID: &str = "eq-auto";
const OWN_SWITCH_ID: &str = "eq-own";

/// A signed dB value as written, without bidi isolation. `fixed` keeps one
/// decimal place; otherwise whole values drop the decimal.
fn signed_db(v: f32, fixed: bool) -> String {
    let rounded = (v * 10.0).round() / 10.0;
    let body = if fixed || rounded.fract() != 0.0 { format!("{:.1}", rounded.abs()) } else { format!("{}", rounded.abs()) };
    match rounded {
        v if v > 0.0 => format!("+{body}"),
        v if v < 0.0 => format!("\u{2212}{body}"),
        _ => body,
    }
}

/// A gain as shown: `+3`, `−2.5`, `0` (a true minus sign, kept left to
/// right inside right-to-left text).
pub fn db_text(v: f32) -> String {
    ltr_isolate(&signed_db(v, false))
}

fn db_text_1(v: f32) -> String {
    ltr_isolate(&signed_db(v, true))
}

/// The strongest band: the largest absolute gain, earliest band on a tie.
fn strongest_band(gains: &Gains) -> usize {
    let mut best = 0;
    for i in 1..BAND_COUNT {
        if gains[i].abs() > gains[best].abs() {
            best = i;
        }
    }
    best
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CurveCounts {
    boosted: usize,
    cut: usize,
    flat: bool,
}

fn curve_counts(gains: &Gains) -> CurveCounts {
    let boosted = gains.iter().filter(|g| **g > 0.05).count();
    let cut = gains.iter().filter(|g| **g < -0.05).count();
    CurveCounts { boosted, cut, flat: boosted == 0 && cut == 0 }
}

fn filter_label(i: usize) -> &'static str {
    match i {
        0 => t("Low shelf"),
        i if i + 1 == BAND_COUNT => t("High shelf"),
        _ => t("Peaking"),
    }
}

/// A preset's display name on the giant hero: capped so the arrow and figure
/// always fit beside it at the minimum size; the Presets page keeps the full name.
fn giant_word(name: &str) -> String {
    let mut chars = name.chars();
    let head: String = chars.by_ref().take(GIANT_WORD_CHARS).collect();
    if chars.next().is_some() { format!("{head}…") } else { head }
}

fn giant_px(word_chars: usize, figure_chars: usize) -> f32 {
    let units = word_chars as f32 + GIANT_ARROW_UNITS + figure_chars as f32 + GIANT_UNIT_UNITS;
    let avail = PANEL_W - PAD * 2.0;
    (avail / (GIANT_CHAR_W * units.max(1.0))).clamp(GIANT_MIN_PX, GIANT_MAX_PX)
}

fn strip_preamp_px(preamp: f32) -> f32 {
    if signed_db(preamp, true).chars().count() > STRIP_SIDE_BIG_CHARS { STRIP_SIDE_BIG_LONG_PX } else { STRIP_SIDE_BIG_PX }
}

fn preamp_card_height(auto: bool) -> f32 {
    let manual = if auto { 0.0 } else { MANUAL_GAP_PX + MANUAL_SLIDER_H + MANUAL_LINE_GAP_PX + MANUAL_ENDS_H };
    PREAMP_PAD_T + PREAMP_ROW_H + manual + PREAMP_PAD_B
}

fn preset_icon(preset: PresetRef<'_>) -> &'static str {
    match preset {
        PresetRef::Builtin(b) => match b.id {
            "flat" => "equalizer",
            "bass-boost" => "volume-high",
            "vocal" => "mic",
            "night" => "moon",
            "treble-boost" => "equalizer",
            "loudness" => "waves",
            "rock" => "zap",
            "laptop" => "monitor",
            _ => "equalizer",
        },
        PresetRef::Custom => "sliders",
        PresetRef::User(_) => "bookmark",
    }
}

fn preset_kind(preset: PresetRef<'_>) -> (BadgeFit, u32) {
    match preset {
        PresetRef::Builtin(_) => (BADGE_BUILTIN, TURN_BUILTIN),
        PresetRef::Custom => (BADGE_CUSTOM, TURN_CUSTOM),
        PresetRef::User(_) => (BADGE_YOURS, TURN_YOURS),
    }
}

fn preset_summary(gains: &Gains, with_bands: bool) -> String {
    let c = curve_counts(gains);
    if c.flat {
        if with_bands { t("Flat response · all 10 bands at 0 dB").to_string() } else { t("Flat response").to_string() }
    } else if with_bands {
        tf("{boosted} boosted · {cut} cut · 10 bands", &[("boosted", &c.boosted), ("cut", &c.cut)])
    } else {
        tf("{boosted} boosted · {cut} cut", &[("boosted", &c.boosted), ("cut", &c.cut)])
    }
}

fn hover_lift(c: Color, lift: f32) -> Color {
    Color::oklch((c.lightness() + lift).min(0.95), c.chroma(), c.hue())
}

/// A bare filled M3E shape (the strip's decorative sunny).
fn shape_div(shape: gpui_m3::ShapeName, side: f32, fill: Color) -> Div {
    div().relative().size(px(side)).flex_none().child(
        canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                gpui_m3::Morph::still(shape).paint(b, fill.hsla(), window);
            },
        )
        .absolute()
        .inset_0(),
    )
}

/// A quiet tonal note (a problem or rate limit).
fn note(glyph: &'static str, message: String, tint: Color, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(NOTE_H))
        .px(px(NOTE_PAD_X_PX))
        .rounded(px(crate::style::radius(NOTE_RADIUS_PX)))
        .row()
        .items_center()
        .gap(px(NOTE_GAP_PX))
        .bg(tint.with_alpha(alpha(NOTE_FILL, palette)).hsla())
        .text_size(px(text::BODY_S))
        .text_color(palette.on_surface_variant.hsla())
        .child(icon(glyph, NOTE_ICON_PX, tint))
        .child(div().min_w(px(ZERO_PX)).truncate().child(message))
        .into_any_element()
}

/// A mono eyebrow with its figure at the right.
fn eyebrow_row(label: String, fig: Option<String>, mono: &SharedString, palette: &MandaraPalette) -> Div {
    div()
        .h(px(EYEBROW_H))
        .flex_none()
        .row()
        .items_center()
        .justify_between()
        .child(
            div()
                .font_family(mono.clone())
                .text_size(px(EYEBROW_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(label.to_uppercase()),
        )
        .when_some(fig, |el, fig| {
            el.child(
                div()
                    .font_family(mono.clone())
                    .font_features(tabular_nums())
                    .text_size(px(EYEBROW_PX))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.on_surface.hsla())
                    .child(fig),
            )
        })
}

fn tick(color: Color) -> Div {
    div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(color.hsla())
}

/// The poster header: pastel arch badge, eyebrow, status sub-line, and the
/// M3E power pill. A spinner precedes the sub-line while PipeWire starts.
fn poster_header(s: &EqualizerSettings, status: &Status, problem: Option<&String>, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let starting = s.on && problem.is_none() && !status.running;
    let subtitle = if !s.on {
        t("Off").to_string()
    } else if problem.is_some() {
        t("Needs attention").to_string()
    } else if status.running {
        status.target_name.as_deref().map(|name| tf("Playing to {device}", &[("device", &name)])).unwrap_or_else(|| t("Starting…").to_string())
    } else {
        t("Starting…").to_string()
    };
    let power = Button::new("eq-power", if s.on { t("On") } else { t("Off") })
        .variant(if s.on { ButtonVariant::Filled } else { ButtonVariant::Tonal })
        .size(ButtonSize::Medium)
        .on_click(move |_, _, cx| toggle(cx));
    let el = div()
        .h(px(HEADER_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(HEADER_GAP_PX))
        .child(shape_badge("equalizer", HEADER_BADGE_PX, BADGE_APP, TURN_BUILTIN, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .flex()
                .flex_col()
                .gap(px(HEAD_LINE_GAP_PX))
                .child(
                    div()
                        .h(px(HEADER_EYEBROW_H))
                        .font_family(mono.clone())
                        .text_size(px(HEADER_EYEBROW_PX))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .truncate()
                        .child(t("Equalizer").to_uppercase()),
                )
                .child(
                    div()
                        .h(px(HEADER_SUB_H))
                        .row()
                        .items_center()
                        .gap(px(HEADER_SUB_GAP_PX))
                        .when(starting, |el| el.child(LoadingIndicator::new().size(px(HEADER_SPINNER_PX)).color(palette.primary.hsla())))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(ZERO_PX))
                                .truncate()
                                .text_size(px(HEADER_SUB_PX))
                                .text_color(palette.on_surface_variant.hsla())
                                .child(subtitle),
                        ),
                ),
        )
        .child(power.into_any_element());
    (el.into_any_element(), HEADER_H)
}

/// The hero: active preset → strongest gain, index of all presets at the
/// eyebrow's right, consequence line and shaped/flat word below.
#[allow(clippy::too_many_arguments)]
fn hero_block(
    preset: PresetRef<'_>,
    index: usize,
    total: usize,
    gains: &Gains,
    counts: CurveCounts,
    strong: usize,
    bad: bool,
    on: bool,
    mono: &SharedString,
    palette: &MandaraPalette,
) -> (AnyElement, f32) {
    let name = giant_word(&preset.display());
    let peak = gains[strong];
    let peak_plain = signed_db(peak, false);
    let size_px = giant_px(name.chars().count(), peak_plain.chars().count());
    let accent = if bad { readable(palette.urgent_coral, palette) } else { readable(palette.primary, palette) };
    let fig_text = format!("{:02} / {:02}", index + 1, total);
    let sub_left = preset_summary(gains, true);
    let tick_color = if counts.flat || !on { palette.on_surface_variant } else { accent };
    let caps = if counts.flat { t("Flat") } else { t("Shaped") };

    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(t("Active preset").to_string(), Some(fig_text), mono, palette))
        .child(div().h(px(GIANT_GAP_PX)))
        .child(
            div()
                .h(px(GIANT_H))
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .font_family(UNBOUNDED)
                .text_size(px(size_px))
                .line_height(px(GIANT_H))
                .font_weight(FontWeight::BLACK)
                .child(div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(name))
                .child(div().flex_none().text_color(accent.hsla()).child("→"))
                .child(
                    div()
                        .flex_none()
                        .row()
                        .items_center()
                        .gap(px(GIANT_UNIT_GAP_PX))
                        .child(
                            div()
                                .font_features(tabular_nums())
                                .text_size(px(size_px))
                                .line_height(px(GIANT_H))
                                .text_color(accent.hsla())
                                .child(ltr_isolate(&peak_plain)),
                        )
                        .child(
                            div()
                                .text_size(px(size_px * GIANT_UNIT_SHARE))
                                .line_height(px(GIANT_H))
                                .text_color(accent.hsla())
                                .child("dB"),
                        ),
                ),
        )
        .child(div().h(px(SUBROW_GAP_PX)))
        .child(
            div()
                .h(px(SUBROW_H))
                .flex_none()
                .row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(ZERO_PX))
                        .row()
                        .items_center()
                        .gap(px(SUBROW_GAP_INNER_PX))
                        .child(tick(tick_color))
                        .child(
                            div()
                                .min_w(px(ZERO_PX))
                                .truncate()
                                .text_size(px(SUBROW_TEXT_PX))
                                .text_color(palette.on_surface_variant.hsla())
                                .child(sub_left),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .row()
                        .items_center()
                        .gap(px(SUBROW_GAP_INNER_PX))
                        .child(tick(pastel(palette, 70)))
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_size(px(EYEBROW_PX))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette.on_surface_variant.hsla())
                                .child(caps.to_uppercase()),
                        ),
                ),
        );
    (el.into_any_element(), HERO_H)
}

/// The primary strip: strongest band and gain at the left, preamp at the
/// right, and the live response curve underneath.
#[allow(clippy::too_many_arguments)]
fn strip_block(
    s: &EqualizerSettings,
    gains: &Gains,
    counts: CurveCounts,
    strong: usize,
    preamp: f32,
    points: [f32; CURVE_POINTS],
    bad: bool,
    mono: &SharedString,
    palette: &MandaraPalette,
) -> (AnyElement, f32) {
    let (fill, ink) = if bad {
        let hue = palette.urgent_coral.hue();
        (Color::oklch(STRIP_BAD_L, STRIP_BAD_C, hue), Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_INK_C, hue))
    } else if !s.on {
        (palette.surface_container_high, palette.on_surface)
    } else {
        (palette.primary, palette.on_primary)
    };
    let on_tint = ink.with_alpha(STRIP_EYEBROW_ALPHA);
    let sunny_alpha = if bad { STRIP_BAD_SUNNY_ALPHA } else if !s.on { STRIP_OFF_SUNNY_ALPHA } else { STRIP_SUNNY_ALPHA };

    let (strip_eyebrow, strip_big, strip_unit, pill_text) = if counts.flat {
        (t("Flat curve").to_string(), "0".to_string(), "dB", t("All 10 bands level").to_string())
    } else {
        let gain = db_text_1(gains[strong]);
        (t("Strongest band").to_string(), HZ_LABELS[strong].to_string(), "Hz", tf("{kind} · {gain} dB", &[("kind", &filter_label(strong)), ("gain", &gain)]))
    };
    let pill_bg = if bad || s.on { ink } else { palette.surface_container };
    let pill_fg = if bad || s.on { fill } else { palette.on_surface };
    let preamp_text = db_text_1(preamp);
    let preamp_px = strip_preamp_px(preamp);
    let mode = if s.auto_preamp { t("Auto") } else { t("Fixed level") };
    let curve_ink = ink;

    let el = div()
        .relative()
        .overflow_hidden()
        .h(px(STRIP_H))
        .flex_none()
        .rounded(px(crate::style::radius(STRIP_RADIUS_PX)))
        .bg(fill.hsla())
        .child(
            shape_div(gpui_m3::ShapeName::Cookie6, STRIP_SUNNY_PX, ink.with_alpha(sunny_alpha))
                .absolute()
                .right(px(-STRIP_SUNNY_BLEED_PX))
                .top(px(-STRIP_SUNNY_TOP_BLEED_PX)),
        )
        .child(
            div()
                .relative()
                .h_full()
                .flex()
                .flex_col()
                .gap(px(STRIP_GAP_PX))
                .p(px(STRIP_PAD_PX))
                .child(
                    div()
                        .h(px(STRIP_TOP_H))
                        .flex_none()
                        .row()
                        .items_start()
                        .gap(px(STRIP_MAIN_GAP_PX))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(ZERO_PX))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .h(px(STRIP_EYEBROW_H))
                                        .font_family(mono.clone())
                                        .text_size(px(STRIP_EYEBROW_PX))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(on_tint.hsla())
                                        .truncate()
                                        .child(strip_eyebrow.to_uppercase()),
                                )
                                .child(div().h(px(STRIP_BIG_GAP_PX)))
                                .child(
                                    div()
                                        .h(px(STRIP_BIG_ROW_H))
                                        .row()
                                        .items_center()
                                        .gap(px(STRIP_PILL_GAP_PX))
                                        .child(
                                            div()
                                                .flex_none()
                                                .row()
                                                .items_center()
                                                .font_family(UNBOUNDED)
                                                .font_weight(FontWeight::BLACK)
                                                .text_color(ink.hsla())
                                                .child(
                                                    div()
                                                        .text_size(px(STRIP_BIG_PX))
                                                        .line_height(px(STRIP_BIG_ROW_H))
                                                        .font_features(tabular_nums())
                                                        .whitespace_nowrap()
                                                        .child(strip_big),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(STRIP_BIG_PX * STRIP_UNIT_SHARE))
                                                        .line_height(px(STRIP_BIG_ROW_H))
                                                        .whitespace_nowrap()
                                                        .child(strip_unit),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .min_w(px(ZERO_PX))
                                                .flex()
                                                .items_center()
                                                .child(
                                                    div()
                                                        .h(px(STRIP_PILL_H))
                                                        .min_w(px(ZERO_PX))
                                                        .max_w_full()
                                                        .px(px(STRIP_PILL_PAD_X_PX))
                                                        .rounded_full()
                                                        .flex()
                                                        .items_center()
                                                        .overflow_hidden()
                                                        .bg(pill_bg.hsla())
                                                        .text_size(px(STRIP_PILL_TEXT_PX))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(pill_fg.hsla())
                                                        .child(div().min_w(px(ZERO_PX)).truncate().child(pill_text)),
                                                ),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .w(px(STRIP_SIDE_W))
                                .h(px(STRIP_TOP_H))
                                .flex()
                                .flex_col()
                                .items_end()
                                .child(
                                    div()
                                        .h(px(STRIP_SIDE_HEAD_H))
                                        .row()
                                        .items_center()
                                        .gap(px(STRIP_SIDE_GAP_PX))
                                        .child(shape_badge("sliders", STRIP_SIDE_BADGE_PX, BADGE_PREAMP, TURN_PREAMP, palette))
                                        .child(
                                            div()
                                                .font_family(mono.clone())
                                                .text_size(px(STRIP_EYEBROW_PX))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(on_tint.hsla())
                                                .truncate()
                                                .child(t("Preamp").to_uppercase()),
                                        ),
                                )
                                .child(div().h(px(STRIP_SIDE_BIG_MT_PX)))
                                .child(
                                    div()
                                        .h(px(STRIP_SIDE_BIG_H))
                                        .row()
                                        .items_center()
                                        .font_family(UNBOUNDED)
                                        .font_weight(FontWeight::BLACK)
                                        .text_color(ink.hsla())
                                        .child(
                                            div()
                                                .text_size(px(preamp_px))
                                                .line_height(px(STRIP_SIDE_BIG_H))
                                                .font_features(tabular_nums())
                                                .whitespace_nowrap()
                                                .child(preamp_text),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(preamp_px * STRIP_SIDE_UNIT_SHARE))
                                                .line_height(px(STRIP_SIDE_BIG_H))
                                                .whitespace_nowrap()
                                                .child("dB"),
                                        ),
                                )
                                .child(div().h(px(STRIP_SIDE_SUB_MT_PX)))
                                .child(
                                    div()
                                        .h(px(STRIP_SIDE_SUB_H))
                                        .font_family(mono.clone())
                                        .text_size(px(STRIP_SIDE_SUB_PX))
                                        .line_height(px(STRIP_SIDE_SUB_H))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(on_tint.hsla())
                                        .child(mode.to_uppercase()),
                                ),
                        ),
                )
                .child(response_curve(points, curve_ink)),
        );
    (el.into_any_element(), STRIP_H)
}

/// The response curve: zero baseline, soft area around 0 dB, the line and a
/// dot over each band. The frequency axis always runs low to high to the right.
fn response_curve(points: [f32; CURVE_POINTS], ink: Color) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b: Bounds<gpui::Pixels>, _, window, _| {
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            let mid = y0 + h / 2.0;
            let y_of = |db: f32| mid - (db.clamp(-STRIP_CURVE_SPAN_DB, STRIP_CURVE_SPAN_DB) / STRIP_CURVE_SPAN_DB) * (h / 2.0 - STRIP_CURVE_PAD_PX);
            window.paint_quad(gpui::fill(Bounds::new(point(px(x0), px(mid - 0.5)), size(px(w), px(1.0))), ink.with_alpha(STRIP_CURVE_BASE_ALPHA).hsla()));
            let pts: Vec<(f32, f32)> = points
                .iter()
                .enumerate()
                .map(|(n, db)| (x0 + w * n as f32 / (CURVE_POINTS - 1) as f32, y_of(*db)))
                .collect();
            let mut area = PathBuilder::fill();
            area.move_to(point(px(pts[0].0), px(pts[0].1)));
            for &(x, y) in &pts[1..] {
                area.line_to(point(px(x), px(y)));
            }
            let last_x = pts[CURVE_POINTS - 1].0;
            area.line_to(point(px(last_x), px(mid)));
            area.line_to(point(px(pts[0].0), px(mid)));
            area.close();
            if let Ok(path) = area.build() {
                window.paint_path(path, ink.with_alpha(STRIP_CURVE_FILL_ALPHA).hsla());
            }
            let mut line = PathBuilder::stroke(px(STRIP_CURVE_LINE_PX));
            line.move_to(point(px(pts[0].0), px(pts[0].1)));
            for &(x, y) in &pts[1..] {
                line.line_to(point(px(x), px(y)));
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, ink.hsla());
            }
            for hz in BANDS_HZ {
                let pos = response::position(hz);
                let at = pos * (CURVE_POINTS - 1) as f32;
                let i = (at.floor() as usize).min(CURVE_POINTS - 2);
                let f = at - i as f32;
                let x = x0 + w * pos;
                let y = y_of(points[i] + (points[i + 1] - points[i]) * f);
                let d = STRIP_CURVE_DOT_PX;
                window.paint_quad(
                    gpui::fill(Bounds::new(point(px(x - d / 2.0), px(y - d / 2.0)), size(px(d), px(d))), ink.hsla())
                        .corner_radii(px(d / 2.0)),
                );
            }
        },
    )
    .w_full()
    .h(px(STRIP_CURVE_H))
}

/// The "All presets" doorway: badge, title, a mini deck of the three preset
/// kinds and a chevron. Opens the Presets page.
fn all_presets_row(palette: &MandaraPalette, state: &Rc<PanelState>) -> (AnyElement, f32) {
    let hover = hover_lift(palette.surface_container_high, ALL_PRESETS_HOVER_LIFT);
    let click_state = state.clone();
    let action: controls::Action = Rc::new(move |_, cx| click_state.open(Page::Presets, cx));
    let deck = div()
        .flex_none()
        .row()
        .items_center()
        .child(shape_badge("equalizer", DECK_BADGE_PX, BADGE_BUILTIN, TURN_BUILTIN, palette))
        .child(shape_badge("sliders", DECK_BADGE_PX, BADGE_CUSTOM, TURN_CUSTOM, palette).ml(px(-DECK_OVERLAP_PX)))
        .child(shape_badge("bookmark", DECK_BADGE_PX, BADGE_YOURS, TURN_YOURS, palette).ml(px(-DECK_OVERLAP_PX)));
    let row = div()
        .id("eq-all-presets")
        .h(px(ALL_PRESETS_H))
        .flex_none()
        .pl(px(ALL_PRESETS_PAD_L))
        .pr(px(ALL_PRESETS_PAD_R))
        .rounded(px(crate::style::radius(ALL_PRESETS_RADIUS_PX)))
        .row()
        .items_center()
        .gap(px(ALL_PRESETS_GAP_PX))
        .bg(palette.surface_container_high.hsla())
        .cursor_pointer()
        .hover(move |s| s.bg(hover.hsla()))
        .child(shape_badge("music", ALL_PRESETS_BADGE_PX, BADGE_NAV, TURN_NAV, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(ALL_PRESETS_TITLE_H))
                        .truncate()
                        .text_size(px(ALL_PRESETS_TITLE_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .child(t("All presets")),
                )
                .child(
                    div()
                        .h(px(ALL_PRESETS_SUB_H))
                        .truncate()
                        .text_size(px(ALL_PRESETS_SUB_PX))
                        .text_color(palette.on_surface_variant.hsla())
                        .child(t("Built-in · Custom · yours")),
                ),
        )
        .child(deck)
        .child(icon("chevron-right", ALL_PRESETS_CHEVRON_PX, palette.on_surface_variant));
    let row = controls::action(row, palette, action);
    (row.into_any_element(), ALL_PRESETS_H)
}

/// The bands block: section head and the ten vertical M3E sliders.
fn bands_block(gains: &Gains, on: bool, mono: &SharedString, palette: &MandaraPalette, state: &Rc<PanelState>) -> (AnyElement, f32) {
    let console = div()
        .h(px(CONSOLE_H))
        .flex_none()
        .px(px(CONSOLE_PAD_X_PX))
        .py(px(CONSOLE_PAD_Y_PX))
        .rounded(px(crate::style::radius(CONSOLE_RADIUS_PX)))
        .row()
        .items_center()
        .bg(palette.surface_container_low.hsla())
        .when(!on, |el| el.opacity(BAND_OFF_OPACITY))
        .children((0..BAND_COUNT).map(|i| {
            let gain = gains[i];
            let label_color = if gain > 0.05 { readable(palette.primary, palette) } else { palette.on_surface_variant };
            let state = state.clone();
            let slider = Slider::new(band_id(i), gain, GAIN_RANGE_DB.0..=GAIN_RANGE_DB.1)
                .vertical()
                .size(SliderSize::Standard)
                .height(px(FADER_H))
                .centered()
                .step(GAIN_STEP_DB)
                .value_indicator(true)
                .format(|v| format!("{} dB", db_text(v)))
                .on_change(move |v, _, cx| {
                    let device = super::current_device(cx);
                    update_settings(cx, |s| {
                        let _ = s.set_band(device.as_deref(), i, v);
                    });
                    state.views.notify(cx);
                });
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(BAND_LABEL_GAP_PX))
                .child(
                    div()
                        .h(px(BAND_VALUE_H))
                        .text_size(px(BAND_VALUE_PX))
                        .line_height(px(BAND_VALUE_H))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(tabular_nums())
                        .text_color(label_color.hsla())
                        .whitespace_nowrap()
                        .child(db_text(gain)),
                )
                .child(slider)
                .child(
                    div()
                        .h(px(BAND_HZ_H))
                        .font_family(mono.clone())
                        .text_size(px(BAND_HZ_PX))
                        .line_height(px(BAND_HZ_H))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .whitespace_nowrap()
                        .child(HZ_LABELS[i]),
                )
        }));
    let el = div()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(SECTION_HEAD_H))
                .flex_none()
                .row()
                .items_center()
                .justify_between()
                .font_family(mono.clone())
                .text_size(px(EYEBROW_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(div().child(t("Bands").to_uppercase()))
                .child(div().text_color(palette.on_surface.hsla()).child(t("31 Hz — 16 kHz").to_uppercase())),
        )
        .child(div().h(px(BANDS_HEAD_GAP_PX)))
        .child(console);
    (el.into_any_element(), BANDS_BLOCK_H)
}

/// The preamp card: M3E badge, title, detail, switch and (when fixed) the
/// horizontal M3E preamp slider.
fn preamp_card(s: &EqualizerSettings, preamp: f32, mono: &SharedString, palette: &MandaraPalette, state: &Rc<PanelState>) -> (AnyElement, f32) {
    let auto = s.auto_preamp;
    let switch_state = state.clone();
    let switch = Switch::new(AUTO_SWITCH_ID, auto).on_toggle(move |checked, _, cx| {
        update_settings(cx, |s| s.auto_preamp = checked);
        switch_state.views.notify(cx);
    });
    let detail = if auto { t("Automatic: keeps boosts from clipping") } else { t("Fixed for this preset") };
    let row = div()
        .h(px(PREAMP_ROW_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(PREAMP_GAP_PX))
        .child(shape_badge("sliders", PREAMP_BADGE_PX, BADGE_PREAMP, TURN_PREAMP, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(PREAMP_TITLE_H))
                        .text_size(px(PREAMP_TITLE_PX))
                        .line_height(px(PREAMP_TITLE_H))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .child(t("Preamp")),
                )
                .child(
                    div()
                        .h(px(PREAMP_SUB_H))
                        .truncate()
                        .text_size(px(PREAMP_SUB_PX))
                        .line_height(px(PREAMP_SUB_H))
                        .text_color(palette.on_surface_variant.hsla())
                        .child(detail),
                ),
        )
        .child(switch);
    let manual = if auto {
        None
    } else {
        let state = state.clone();
        let slider = Slider::new("eq-preamp", preamp, PREAMP_RANGE_DB.0..=PREAMP_RANGE_DB.1)
            .size(SliderSize::Standard)
            .width(px(PREAMP_TRACK_W))
            .step(GAIN_STEP_DB)
            .value_indicator(true)
            .format(|v| format!("{} dB", db_text(v)))
            .on_change(move |v, _, cx| {
                let device = super::current_device(cx);
                update_settings(cx, |s| s.edit(device.as_deref(), |c| c.preamp = v));
                state.views.notify(cx);
            });
        Some(
            div()
                .mt(px(MANUAL_GAP_PX))
                .flex()
                .flex_col()
                .gap(px(MANUAL_LINE_GAP_PX))
                .child(div().h(px(MANUAL_SLIDER_H)).flex().items_center().child(slider))
                .child(
                    div()
                        .h(px(MANUAL_ENDS_H))
                        .row()
                        .items_center()
                        .justify_between()
                        .font_family(mono.clone())
                        .font_features(tabular_nums())
                        .text_size(px(MANUAL_ENDS_PX))
                        .line_height(px(MANUAL_ENDS_H))
                        .text_color(palette.on_surface_variant.hsla())
                        .child(tf("{value} dB", &[("value", &db_text(PREAMP_RANGE_DB.0))]))
                        .child(tf("{value} dB", &[("value", &db_text(PREAMP_RANGE_DB.1))])),
                ),
        )
    };
    let h = preamp_card_height(auto);
    let el = div()
        .flex_none()
        .rounded(px(crate::style::radius(PREAMP_RADIUS_PX)))
        .bg(palette.surface_container_high.hsla())
        .pt(px(PREAMP_PAD_T))
        .pb(px(PREAMP_PAD_B))
        .pl(px(PREAMP_PAD_L))
        .pr(px(PREAMP_PAD_R))
        .flex()
        .flex_col()
        .child(row)
        .when_some(manual, |el, manual| el.child(manual));
    (el.into_any_element(), h)
}

/// The home page footer hint.
fn footer_hint(mono: &SharedString, palette: &MandaraPalette) -> (AnyElement, f32) {
    let el = div()
        .h(px(FOOTER_HINT_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(FOOTER_HINT_GAP_PX))
        .font_family(mono.clone())
        .text_size(px(FOOTER_HINT_PX))
        .text_color(palette.on_surface_variant.hsla())
        .child(icon("sliders", FOOTER_HINT_ICON_PX, palette.on_surface_variant))
        .child(div().truncate().child(t("Drag a band · arrow keys nudge 0.1 dB")));
    (el.into_any_element(), FOOTER_HINT_H)
}

/// The Presets page identity: badge, context eyebrow, title and what a tap
/// chooses.
fn identity_block(context: String, title: String, subtitle: String, mono: &SharedString, palette: &MandaraPalette) -> (AnyElement, f32) {
    let el = div()
        .h(px(IDENTITY_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(IDENTITY_GAP_PX))
        .child(shape_badge("equalizer", IDENTITY_BADGE_PX, BADGE_APP, TURN_BUILTIN, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(IDENTITY_EYEBROW_H))
                        .font_family(mono.clone())
                        .text_size(px(EYEBROW_PX))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .truncate()
                        .child(context.to_uppercase()),
                )
                .child(div().h(px(1.0)))
                .child(
                    div()
                        .h(px(IDENTITY_TITLE_H))
                        .truncate()
                        .text_size(px(IDENTITY_TITLE_PX))
                        .line_height(px(IDENTITY_TITLE_H))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .child(title),
                )
                .child(div().h(px(1.0)))
                .child(
                    div()
                        .h(px(IDENTITY_SUB_H))
                        .truncate()
                        .text_size(px(IDENTITY_SUB_PX))
                        .line_height(px(IDENTITY_SUB_H))
                        .text_color(palette.on_surface_variant.hsla())
                        .child(subtitle),
                ),
        );
    (el.into_any_element(), IDENTITY_H)
}

fn group_height(rows: usize) -> f32 {
    GROUP_HEAD_H + ROW_GAP + rows as f32 * ROW_H + rows.saturating_sub(1) as f32 * ROW_GAP
}

/// A preset row on the Presets page.
fn preset_row(preset: PresetRef<'_>, gains: &Gains, selected: bool, palette: &MandaraPalette, state: &Rc<PanelState>) -> (AnyElement, f32) {
    let key = preset.key().to_string();
    let (fit, turn) = preset_kind(preset);
    let name = preset.display();
    let summary = preset_summary(gains, false);
    let fill = if selected { palette.primary } else { palette.surface_container_high };
    let ink = if selected { palette.on_primary } else { palette.on_surface };
    let sub_ink = if selected { palette.on_primary.with_alpha(0.72) } else { palette.on_surface_variant };
    let hover = hover_lift(fill, ROW_HOVER_LIFT);
    let click_state = state.clone();
    let action: controls::Action = Rc::new(move |_, cx| {
        click_state.reveal_selected.set(false);
        choose(&key, cx);
        click_state.views.notify(cx);
    });
    let radio = if selected {
        div()
            .size(px(ROW_RADIO_PX))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(palette.on_primary.hsla())
            .child(icon("check", ROW_CHECK_PX, palette.primary))
    } else {
        div()
            .size(px(ROW_RADIO_PX))
            .flex_none()
            .rounded_full()
            .border_1()
            .border_color(palette.on_surface_variant.with_alpha(ROW_RADIO_ALPHA).hsla())
    };
    let row = div()
        .id(ElementId::NamedInteger(SharedString::new_static("eq-preset"), row_key(&name)))
        .h(px(ROW_H))
        .flex_none()
        .pl(px(ROW_PAD_L))
        .pr(px(ROW_PAD_R))
        .rounded(px(crate::style::radius(ROW_RADIUS_PX)))
        .row()
        .items_center()
        .gap(px(ROW_GAP_INNER_PX))
        .bg(fill.hsla())
        .cursor_pointer()
        .when(!selected, move |el| el.hover(move |s| s.bg(hover.hsla())))
        .child(shape_badge(preset_icon(preset), ROW_BADGE_PX, fit, turn, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(ROW_NAME_H))
                        .truncate()
                        .text_size(px(ROW_NAME_PX))
                        .line_height(px(ROW_NAME_H))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink.hsla())
                        .child(name),
                )
                .child(
                    div()
                        .h(px(ROW_SUB_H))
                        .truncate()
                        .text_size(px(ROW_SUB_PX))
                        .line_height(px(ROW_SUB_H))
                        .text_color(sub_ink.hsla())
                        .child(summary),
                ),
        )
        .child(radio);
    let row = controls::action(row, palette, action);
    (row.into_any_element(), ROW_H)
}

fn row_key(name: &str) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    name.hash(&mut h);
    h.finish()
}

/// The Presets page: back pill, identity, optional problem note, grouped
/// scroll list, per-output switch and footer.
fn presets_view(s: &EqualizerSettings, status: &Status, problem: Option<&String>, palette: &MandaraPalette, mono: &SharedString, state: &Rc<PanelState>) -> (AnyElement, f32) {
    let device = status.target.as_deref();
    let own = device.is_some_and(|d| s.devices.contains_key(d));
    let device_name = status.target_name.clone().or_else(|| device.map(str::to_string));
    let selected_key = s.preset_for(device).key().to_string();
    let total = s.all().count();

    let back_state = state.clone();
    let back = Button::new("eq-back", t("Equalizer"))
        .icon("arrow-left")
        .variant(ButtonVariant::Tonal)
        .size(ButtonSize::Small)
        .on_click(move |_, _, cx| back_state.open(Page::Home, cx));
    let back_row = div().h(px(BACK_H)).flex_none().row().items_center().child(back.into_any_element());

    let context = if own {
        if let Some(name) = &device_name { tf("Presets · {device}", &[("device", name)]) } else { t("Presets · Main").to_string() }
    } else {
        t("Presets · Main").to_string()
    };
    let subtitle = if own {
        device_name.as_ref().map(|name| tf("Choosing for {device} (its own preset)", &[("device", name)])).unwrap_or_else(|| t("Choosing the main preset · every output without its own").to_string())
    } else if let Some(name) = &device_name {
        tf("Choosing the main preset · {device} uses it", &[("device", name)])
    } else {
        t("Choosing the main preset · every output without its own").to_string()
    };
    let (identity, identity_h) = identity_block(context, t("Choose a curve").to_string(), subtitle, mono, palette);

    let mut builtins: Vec<PresetRef<'_>> = Vec::new();
    let mut custom: Vec<PresetRef<'_>> = Vec::new();
    let mut users: Vec<PresetRef<'_>> = Vec::new();
    for preset in s.all() {
        match preset {
            PresetRef::Builtin(_) => builtins.push(preset),
            PresetRef::Custom => custom.push(preset),
            PresetRef::User(_) => users.push(preset),
        }
    }
    let mut groups: Vec<(String, Vec<PresetRef<'_>>)> = Vec::new();
    if !builtins.is_empty() {
        groups.push((t("Built in").to_string(), builtins));
    }
    if !custom.is_empty() {
        groups.push((t("Custom").to_string(), custom));
    }
    if !users.is_empty() {
        groups.push((t("Yours").to_string(), users));
    }
    let group_content_h: f32 = groups.iter().map(|(_, rows)| group_height(rows.len())).sum::<f32>() + GROUP_GAP * groups.len().saturating_sub(1) as f32;
    let list_h = group_content_h.min(LIST_MAX_H);
    let overflowing = group_content_h > LIST_MAX_H + SIZE_EPSILON_PX;

    let mut children: Vec<AnyElement> = Vec::new();
    let mut selected_header_ix = 0usize;
    for (gi, (label, presets)) in groups.iter().enumerate() {
        let header_ix = children.len();
        let has_selected = presets.iter().any(|p| p.key() == selected_key);
        if has_selected {
            selected_header_ix = header_ix;
        }
        let header = div()
            .h(px(GROUP_HEAD_H))
            .w_full()
            .flex_none()
            .row()
            .items_center()
            .justify_between()
            .px(px(GROUP_HEAD_PAD_X_PX))
            .font_family(mono.clone())
            .text_size(px(GROUP_HEAD_PX))
            .font_weight(FontWeight::BOLD)
            .text_color(palette.on_surface_variant.hsla())
            .when(gi > 0, |el| el.mt(px(GROUP_GAP - ROW_GAP)))
            .child(div().child(label.to_uppercase()))
            .child(div().text_color(palette.on_surface.hsla()).child(format!("{:02}", presets.len())))
            .into_any_element();
        children.push(header);
        for preset in presets {
            let gains = s.curve_of(*preset).gains;
            let (row, _) = preset_row(*preset, &gains, preset.key() == selected_key, palette, state);
            children.push(row);
        }
    }
    if state.reveal_selected.replace(false) {
        state.scroll.scroll_to_top_of_item(selected_header_ix);
    }
    let scroller = div()
        .id("eq-presets")
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&state.scroll)
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .children(children);
    let list_wrap = div()
        .relative()
        .w_full()
        .h(px(list_h))
        .child(crate::scrollbar::with_scrollbar(scroller, &state.scroll, &state.scrollbar, palette).size_full())
        .when(overflowing, |el| {
            let fill = crate::shell::frame_color(palette);
            el.child(div().absolute().left_0().right_0().bottom_0().h(px(LIST_FADE_PX)).bg(oklab_gradient(ANGLE_DOWN_DEG, fill.with_alpha(0.0), fill)))
        });
    let list_block = div()
        .flex()
        .flex_col()
        .flex_none()
        .child(
            div()
                .h(px(SECTION_HEAD_H))
                .flex_none()
                .row()
                .items_center()
                .justify_between()
                .font_family(mono.clone())
                .text_size(px(EYEBROW_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(div().child(t("All presets").to_uppercase()))
                .child(div().font_features(tabular_nums()).text_color(palette.on_surface.hsla()).child(format!("{total:02}"))),
        )
        .child(div().h(px(LIST_HEAD_GAP_PX)))
        .child(list_wrap)
        .into_any_element();
    let list_block_h = SECTION_HEAD_H + LIST_HEAD_GAP_PX + list_h;

    let own_row = device.map(|node| {
        let display = device_name.clone().unwrap_or_else(|| node.to_string());
        let switch_state = state.clone();
        let node_key = node.to_string();
        let switch = Switch::new(OWN_SWITCH_ID, own).on_toggle(move |checked, _, cx| {
            let key = node_key.clone();
            update_settings(cx, move |s| {
                let current = s.preset_for(Some(&key)).key().to_string();
                let _ = s.set_device(&key, checked.then_some(current.as_str()));
            });
            switch_state.views.notify(cx);
        });
        let detail = if own { tf("{device} keeps its own curve", &[("device", &display)]) } else { t("Uses the main preset").to_string() };
        let row = div()
            .h(px(OWN_H))
            .flex_none()
            .pl(px(OWN_PAD_L))
            .pr(px(OWN_PAD_R))
            .rounded(px(crate::style::radius(OWN_RADIUS_PX)))
            .row()
            .items_center()
            .gap(px(OWN_GAP_PX))
            .bg(palette.surface_container_high.hsla())
            .child(shape_badge("headphones", OWN_BADGE_PX, BADGE_DEVICE, TURN_DEVICE, palette))
            .child(
                div()
                    .flex_1()
                    .min_w(px(ZERO_PX))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(OWN_TITLE_H))
                            .truncate()
                            .text_size(px(OWN_TITLE_PX))
                            .line_height(px(OWN_TITLE_H))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.on_surface.hsla())
                            .child(tf("Own preset for {device}", &[("device", &display)])),
                    )
                    .child(
                        div()
                            .h(px(OWN_SUB_H))
                            .truncate()
                            .text_size(px(OWN_SUB_PX))
                            .line_height(px(OWN_SUB_H))
                            .text_color(palette.on_surface_variant.hsla())
                            .child(detail),
                    ),
            )
            .child(switch);
        (row.into_any_element(), OWN_H)
    });

    let done_state = state.clone();
    let done = Button::new("eq-done", t("Done"))
        .icon("check")
        .variant(ButtonVariant::Filled)
        .size(ButtonSize::Comfortable)
        .on_click(move |_, _, cx| done_state.open(Page::Home, cx));
    let footer = div()
        .h(px(FOOTER_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(FOOTER_PILL_GAP_PX))
        .child(
            div()
                .flex_1()
                .min_w(px(ZERO_PX))
                .font_family(mono.clone())
                .text_size(px(FOOTER_HINT_PX))
                .text_color(palette.on_surface_variant.hsla())
                .truncate()
                .child(t("Tap a preset to use it right away")),
        )
        .child(done.into_any_element());

    let mut blocks: Vec<(AnyElement, f32)> = vec![(back_row.into_any_element(), BACK_H), (identity, identity_h)];
    if let Some(message) = problem {
        blocks.push((note("alert", message.clone(), readable(palette.urgent_coral, palette), palette), NOTE_H));
    }
    blocks.push((list_block, list_block_h));
    if let Some((row, h)) = own_row {
        blocks.push((row, h));
    }
    blocks.push((footer.into_any_element(), FOOTER_H));
    let content_h: f32 = blocks.iter().map(|(_, h)| *h).sum::<f32>() + BLOCK_GAP * blocks.len().saturating_sub(1) as f32;
    let el = div().flex().flex_col().gap(px(BLOCK_GAP)).children(blocks.into_iter().map(|(el, _)| el)).into_any_element();
    (el, content_h)
}

fn page_body_home(s: &EqualizerSettings, status: &Status, problem: Option<&String>, palette: &MandaraPalette, mono: &SharedString, state: &Rc<PanelState>) -> (AnyElement, f32) {
    let device = status.target.as_deref();
    let preset = s.preset_for(device);
    let (curve, preamp) = s.effective(device);
    let gains = curve.gains;
    let counts = curve_counts(&gains);
    let strong = strongest_band(&gains);
    let bad = problem.is_some();
    let presets_owned = s.all().count();
    let index = s.all().position(|p| p.key() == preset.key()).unwrap_or(0);
    let points = state.curve.borrow_mut().points(&gains);

    let mut blocks: Vec<(AnyElement, f32)> = Vec::new();
    blocks.push(poster_header(s, status, problem, palette, mono));
    if let Some(message) = problem {
        blocks.push((note("alert", message.clone(), readable(palette.urgent_coral, palette), palette), NOTE_H));
    }
    blocks.push(hero_block(preset, index, presets_owned, &gains, counts, strong, bad, s.on, mono, palette));
    blocks.push(strip_block(s, &gains, counts, strong, preamp, points, bad, mono, palette));
    blocks.push(all_presets_row(palette, state));
    blocks.push(bands_block(&gains, s.on, mono, palette, state));
    blocks.push(preamp_card(s, preamp, mono, palette, state));
    blocks.push(footer_hint(mono, palette));
    let content_h: f32 = blocks.iter().map(|(_, h)| *h).sum::<f32>() + BLOCK_GAP * blocks.len().saturating_sub(1) as f32;
    let el = div().flex().flex_col().gap(px(BLOCK_GAP)).children(blocks.into_iter().map(|(el, _)| el)).into_any_element();
    (el, content_h)
}

fn nav_wrap(el: AnyElement, dx: f32, opacity: f32) -> AnyElement {
    div()
        .relative()
        .when(dx != 0.0, |el| el.left(px(dx)))
        .when(opacity < 1.0, |el| el.opacity(opacity))
        .child(el)
        .into_any_element()
}

pub fn view(p: PanelCx, size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>) -> impl Fn(&MandaraPalette, &mut Window, &mut App) -> AnyElement {
    let state = Rc::new(PanelState::new());
    move |palette, window, cx| {
        state.views.track(window);
        let opening = p.opening();
        if state.opening.replace(opening) != opening {
            state.page.set(Page::Home);
            state.nav_at.set(None);
            state.reveal_selected.set(false);
        }
        let s = settings(cx);
        let status = existing(cx).map(|e| e.read(cx).status.clone()).unwrap_or_default();
        let problem = status.problem.as_ref().map(|p| p.message());
        let mono = fonts(cx).mono;
        let (content, content_h) = match state.page.get() {
            Page::Home => page_body_home(&s, &status, problem.as_ref(), palette, &mono, &state),
            Page::Presets => presets_view(&s, &status, problem.as_ref(), palette, &mono, &state),
        };
        let reduced = cx.reduce_motion() || crate::state::config(cx).read(cx).get().motion.reduced(mandara_core::spring::system_reduced_motion());
        let (nav_dx, nav_opacity, animating) = if reduced {
            (0.0, 1.0, false)
        } else if let Some(at) = state.nav_at.get() {
            let t = (at.elapsed().as_secs_f32() / NAV_DUR.as_secs_f32()).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            let dir = if state.nav_forward.get() { 1.0 } else { -1.0 };
            ((1.0 - eased) * NAV_TRAVEL_PX * dir, eased, t < 1.0)
        } else {
            (0.0, 1.0, false)
        };
        if p.progress() > 0.0 && animating {
            redraw_in(NAV_STEP, window, cx);
        }
        let height = PAD * 2.0 + content_h;
        if (f32::from(size_cell.get().height) - height).abs() > SIZE_EPSILON_PX {
            size_cell.set(size(px(PANEL_W), px(height)));
        }
        if p.progress() <= 0.0 {
            return div().into_any_element();
        }
        div()
            .size_full()
            .p(px(PAD))
            .child(nav_wrap(reveal(&p, 0, content), nav_dx, nav_opacity))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gains_read_as_signed_tabular_text() {
        assert_eq!(db_text(3.0), "+3");
        assert_eq!(db_text(-2.5), "\u{2212}2.5");
        assert_eq!(db_text(0.04), "0");
        assert_eq!(db_text(-0.0), "0");
        assert_eq!(db_text(11.96), "+12");
        assert_eq!(signed_db(3.0, true), "+3.0");
        assert_eq!(signed_db(-2.5, true), "\u{2212}2.5");
    }

    #[test]
    fn strongest_band_and_counts_describe_the_curve() {
        let bass = [6.0, 5.0, 4.0, 2.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(strongest_band(&bass), 0);
        assert_eq!(curve_counts(&bass), CurveCounts { boosted: 5, cut: 0, flat: false });
        let night = mandara_config::equalizer::builtin("night").unwrap().gains;
        assert_eq!(strongest_band(&night), 0);
        assert_eq!(curve_counts(&night), CurveCounts { boosted: 2, cut: 6, flat: false });
        let flat = [0.0; BAND_COUNT];
        assert!(curve_counts(&flat).flat);
        let mut tie = flat;
        tie[3] = -4.0;
        tie[7] = 4.0;
        assert_eq!(strongest_band(&tie), 3, "ties keep the earlier band");
    }

    #[test]
    fn the_giant_word_never_overflows_its_figure() {
        assert_eq!(giant_word("Bass boost"), "Bass boost");
        let long = "Late-night studio monitors";
        let cut = giant_word(long);
        assert_eq!(cut.chars().count(), GIANT_WORD_CHARS + 1);
        assert!(cut.ends_with('…'));
        let small = giant_px(cut.chars().count(), 4);
        assert!((GIANT_MIN_PX..=GIANT_MAX_PX).contains(&small));
        assert!(small * GIANT_CHAR_W * (cut.chars().count() as f32 + GIANT_ARROW_UNITS + 4.0 + GIANT_UNIT_UNITS) <= PANEL_W - PAD * 2.0 + 0.01);
        assert_eq!(giant_px(6, 1), GIANT_MAX_PX);
    }

    #[test]
    fn card_heights_keep_the_manual_preamp_inside_the_panel() {
        assert_eq!(preamp_card_height(true), 54.0);
        assert_eq!(preamp_card_height(false), 104.0);
        assert_eq!(preamp_card_height(false) - preamp_card_height(true), MANUAL_GAP_PX + MANUAL_SLIDER_H + MANUAL_LINE_GAP_PX + MANUAL_ENDS_H);
        assert_eq!(strip_preamp_px(-3.0), STRIP_SIDE_BIG_PX);
        assert_eq!(strip_preamp_px(-24.0), STRIP_SIDE_BIG_LONG_PX);
    }

    #[test]
    fn the_curve_is_cached_until_the_gains_change() {
        let mut c = CurveCache { gains: None, points: [0.0; CURVE_POINTS] };
        let flat = [0.0; BAND_COUNT];
        assert!(c.points(&flat).iter().all(|p| p.abs() < 1e-4));
        let mut boost = flat;
        boost[0] = 6.0;
        let a = c.points(&boost);
        assert!(a[0] > 4.0 && a[CURVE_POINTS - 1].abs() < 0.5, "bass up, treble flat");
        c.points[1] = 99.0;
        assert_eq!(c.points(&boost)[1], 99.0);
    }
}
