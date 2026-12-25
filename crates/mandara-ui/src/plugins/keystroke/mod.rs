//! Keystroke visualizer (built-in `keystroke` plugin, opt-in): every key you
//! press floats over your windows as Material 3 Expressive key caps, in the
//! spirit of Hibiki's keystroke mode.
//!
//! The listener reads the session's keyboards through evdev without grabbing
//! them, so keys still reach the focused app, and translates each code with
//! the session's xkb layout. It runs only while the plugin is enabled; the
//! overlay surface exists only while something is shown.
//!
//! A press is drawn as a combination (held modifiers, then the key); releasing
//! it dims the cap and it fades out after the display duration. Repeated keys
//! are separate caps by default (or one cap with a count), held modifiers can
//! combine into one cap, and typed characters can fold into one cap per word.
//!
//! Super+Alt+K (the compositor bind), `mandara msg keystroke toggle` and
//! the bar icon show and hide it, with an OSD saying which.
//!
//! Font: only the bundled Google Sans Flex. Its weight, width, optical size,
//! grade, roundness and slant axes are settings, as are its own OpenType
//! features.
//!
//! Settings (`[plugins.settings.keystroke]`): `position`, `margin`,
//! `opacity`, `corner_radius`, `display_seconds`, `key_size`, `font_weight`,
//! `italic`, `width`, `optical_size`, `grade`, `roundness`, `slant`,
//! `tabular_numbers`, `slashed_zero`, `stylistic_set`, `ligatures`,
//! `features`, `max_keys`, `max_combo_keys`, `max_word_length`,
//! `separate_duplicate_keys`, `combine_modifier_keys`, `unify_words`.
//!
//! Commands: `keystroke toggle`, `keystroke show`, `keystroke hide`,
//! `keystroke preview`, `keystroke clear`, `keystroke status`.

mod input;
mod keys;
mod settings;

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer};
use gpui::{
    AnyElement, App, AppContext as _, BoxShadow, Context, ElementId, Entity, FontVariations, FontWeight, Global, Hsla, IntoElement, ParentElement, Render, Styled, Subscription, Task, Window, WindowHandle, div,
    linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px,
};
use mandara_config::ShellConfig;
use mandara_core::SurfaceRole;
use mandara_i18n::{t, tk};
use mandara_plugins::{CommandSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_theme::MandaraPalette;
use serde_json::json;

use self::input::{Layout, Listener};
use self::keys::{Entry, Input, KeyCap, KeyCode, KeyLog, Modifier, Press, Release};
pub use self::settings::ID;
use self::settings::Settings;
use super::fn_view;
use super::placement::Position;
use crate::bidi::Bidi as _;
use crate::fonts::{GOOGLE_SANS_FLEX, MATERIAL_SYMBOLS};
use crate::icons::icon;
use crate::state::config;

const BAR_ICON_PX: f32 = 15.0;
/// Exclusive zone `-1`: the overlay spans the whole output and ignores the
/// bar's reserved strip, like the floating cards.
const IGNORE_ZONES: f32 = -1.0;
/// Shortest wait before an expiry wake (a zero timer would spin).
const MIN_WAIT: Duration = Duration::from_millis(4);
/// The queue between the listener thread and the shell.
const QUEUE: usize = 256;

/// Gap between two entries and between the caps of one combination.
const ENTRY_GAP_PX: f32 = 10.0;
const CAP_GAP_PX: f32 = 4.0;
/// The "+" between the caps of a combination, as a share of the cap height.
const SEPARATOR_SHARE: f32 = 0.42;
/// The repeat badge's text size, as a share of the cap height.
const BADGE_SHARE: f32 = 0.24;
/// How far a new cap rises into place and how deep a held one sinks.
const RISE_PX: f32 = 10.0;
const PRESS_DEPTH_PX: f32 = 1.5;
/// Each cap of one combination starts this much later than the one before.
const CAP_STAGGER: f32 = 0.025;
/// The rim around a key's face, as a share of the cap height.
const RIM_SHARE: f32 = 0.10;
/// Horizontal padding inside the face, as a share of the cap height.
const FACE_PAD_SHARE: f32 = 0.26;
/// The face's corner, as a share of the cap's radius.
const FACE_RADIUS_SHARE: f32 = 0.76;
/// A text legend's and an icon legend's share of the cap height.
const LEGEND_SHARE: f32 = 0.36;
const ICON_SHARE: f32 = 0.48;

fn settings(cfg: &ShellConfig) -> Settings {
    Settings::from_config(cfg)
}

fn current_settings(cx: &App) -> Settings {
    settings(&config(cx).read(cx).snapshot())
}

/// One shown entry with the settings each frame needs.
struct Shown<'a> {
    entry: &'a Entry,
    settings: &'a Settings,
    scheme: &'a gpui_m3::Scheme,
}

/// The plugin's model, one per shell process.
pub struct KeystrokeModel {
    log: KeyLog,
    visible: bool,
    keyboards: usize,
    window: Option<WindowHandle<KeystrokeView>>,
    /// The output `window` was opened on, so a move to another monitor
    /// reopens it there instead of leaving the caps behind.
    window_output: Option<String>,
    input: Option<Listener>,
    pump: Option<Task<()>>,
    timer: Option<Task<()>>,
}

struct GlobalKeystroke(Entity<KeystrokeModel>);
impl Global for GlobalKeystroke {}

/// The plugin's model, created on first use.
pub fn model(cx: &mut App) -> Entity<KeystrokeModel> {
    if let Some(global) = cx.try_global::<GlobalKeystroke>() {
        return global.0.clone();
    }
    let entity = cx.new(|_| KeystrokeModel { log: KeyLog::default(), visible: false, keyboards: 0, window: None, window_output: None, input: None, pump: None, timer: None });
    cx.set_global(GlobalKeystroke(entity.clone()));
    entity
}

fn window_alive(id: gpui::WindowId, cx: &App) -> bool {
    cx.windows().iter().any(|w| w.window_id() == id)
}

impl KeystrokeModel {
    pub fn is_open(&self, cx: &App) -> bool {
        self.window.as_ref().is_some_and(|h| window_alive(h.window_id(), cx))
    }

    /// Starts the keyboard listener (idempotent).
    fn start(&mut self, cx: &mut Context<Self>) {
        if self.input.is_some() {
            return;
        }
        let (sender, receiver) = async_channel::bounded::<Input>(QUEUE);
        self.input = input::spawn(sender, layout(cx));
        self.pump = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = receiver.recv().await {
                if this.update(cx, |model, cx| model.event(event, cx)).is_err() {
                    break;
                }
            }
        }));
    }

    /// Stops the listener and clears the overlay.
    fn stop(&mut self, cx: &mut Context<Self>) {
        self.input = None;
        self.pump = None;
        self.timer = None;
        self.visible = false;
        self.log.clear();
        self.drop_window(cx);
        cx.notify();
    }

    fn set_visible(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.visible {
            return;
        }
        self.visible = on;
        osd(on, cx);
        if !on {
            self.timer = None;
            self.log.clear();
            self.drop_window(cx);
        }
        cx.notify();
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        self.set_visible(!self.visible, cx);
    }

    fn event(&mut self, event: Input, cx: &mut Context<Self>) {
        let s = current_settings(cx);
        let now = Instant::now();
        match event {
            Input::Keyboards(count) => {
                if self.keyboards != count {
                    self.keyboards = count;
                    cx.notify();
                }
            }
            Input::Press(press) => {
                if !self.visible {
                    if let Some(modifier) = press.modifier {
                        self.log.hold(modifier);
                    }
                    return;
                }
                if self.log.press(&press, now, &s.rules()) {
                    self.relocate(cx);
                    self.request_surface(cx);
                    cx.notify();
                    self.reschedule(cx);
                }
            }
            Input::Release(release) => {
                if self.log.release(&release, now) && self.visible {
                    cx.notify();
                    self.reschedule(cx);
                }
            }
        }
    }

    /// Adds a cap of text (the preview command).
    fn preview(&mut self, cx: &mut Context<Self>) {
        self.visible = true;
        self.log.clear();
        let rules = current_settings(cx).rules();
        let now = Instant::now();
        let ctrl = Press { key: KeyCode::LEFTCTRL, label: String::new(), text: None, modifier: Some(Modifier::Ctrl), repeat: false, icon: None };
        self.log.press(&ctrl, now, &rules);
        let c = Press { key: KeyCode::C, label: "C".into(), text: Some('c'), modifier: None, repeat: false, icon: None };
        self.log.press(&c, now, &rules);
        self.log.release(&Release { key: KeyCode::C, modifier: None }, now);
        self.log.release(&Release { key: KeyCode::LEFTCTRL, modifier: Some(Modifier::Ctrl) }, now);
        let shift = Press { key: KeyCode::LEFTSHIFT, label: String::new(), text: None, modifier: Some(Modifier::Shift), repeat: false, icon: None };
        self.log.press(&shift, now, &rules);
        let at = Press { key: KeyCode::TWO, label: "@".into(), text: Some('@'), modifier: None, repeat: false, icon: None };
        self.log.press(&at, now, &rules);
        self.log.release(&Release { key: KeyCode::TWO, modifier: None }, now);
        self.log.release(&Release { key: KeyCode::LEFTSHIFT, modifier: Some(Modifier::Shift) }, now);
        let enter = Press { key: KeyCode::ENTER, label: keys::named_label(KeyCode::ENTER).unwrap_or("Enter").to_string(), text: None, modifier: None, repeat: false, icon: None };
        self.log.press(&enter, now, &rules);
        self.log.release(&Release { key: KeyCode::ENTER, modifier: None }, now);
        self.request_surface(cx);
        cx.notify();
        self.reschedule(cx);
    }

    fn status(&self, cx: &App) -> serde_json::Value {
        json!({
            "visible": self.visible,
            "open": self.is_open(cx),
            "keyboards": self.keyboards,
            "held": self.log.held().iter().map(|m| m.token()).collect::<Vec<_>>(),
            "entries": self.log.entries().iter().map(Entry::label).collect::<Vec<_>>(),
        })
    }

    fn request_surface(&mut self, cx: &mut Context<Self>) {
        if self.is_open(cx) {
            return;
        }
        cx.defer(open_surface);
    }

    fn drop_window(&mut self, cx: &mut App) {
        self.window_output = None;
        if let Some(handle) = self.window.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    /// Closes the surface when the monitor you're on is no longer the one it
    /// opened on, so the next press reopens it where you now are.
    fn relocate(&mut self, cx: &mut App) {
        if self.window.is_some()
            && self.is_open(cx)
            && let Some(target) = crate::outputs::overlay_target_with_output(cx).2
            && self.window_output.as_deref() != Some(target.as_str())
        {
            self.drop_window(cx);
        }
    }

    /// Sleeps until the next entry can expire (dropping the old task
    /// cancels it).
    fn reschedule(&mut self, cx: &mut Context<Self>) {
        self.timer = None;
        let s = current_settings(cx);
        let Some(wait) = self.log.next_expiry(Instant::now(), s.rules().duration) else { return };
        let wait = wait.max(MIN_WAIT);
        self.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| this.expire(cx));
        }));
    }

    fn expire(&mut self, cx: &mut Context<Self>) {
        let s = current_settings(cx);
        let now = Instant::now();
        if self.log.remove_expired(now, s.rules().duration) {
            cx.notify();
        }
        if self.log.is_empty() {
            self.drop_window(cx);
            return;
        }
        self.reschedule(cx);
    }
}

/// Shows the new state on the OSD.
fn osd(on: bool, cx: &mut App) {
    use crate::osd::{OsdEvent, OsdKind, OsdPayload};
    let label = if on { t("Shown") } else { t("Hidden") };
    let payload = OsdPayload::default().with_title(t("Keystroke visualizer")).with_label(label).with_icon("keyboard");
    crate::osd::show(OsdEvent::new(OsdKind::Custom, payload), cx);
}

/// The xkb names to translate keys with.
fn layout(cx: &App) -> Layout {
    let store = config(cx).read(cx);
    let cfg = store.snapshot();
    let (layouts, variants) = cfg.compositor.input.keyboard.xkb_layouts().unwrap_or_default();
    // Lifecycle sync runs before the hub exists, so this may be empty; the
    // first layout group is used then.
    let active = crate::hub::try_hub(cx).map(|hub| hub.read(cx).keyboard_layout.clone()).unwrap_or_default();
    Layout { layouts, variants, options: cfg.compositor.input.keyboard.xkb_options(), active }
}

/// Starts the listener when the plugin is enabled (from [`super::lifecycle`]).
pub fn start(cx: &mut App) {
    let model = model(cx);
    model.update(cx, |model, cx| model.start(cx));
}

/// Stops the listener and closes the overlay (from [`super::lifecycle`]).
pub fn stop(cx: &mut App) {
    let Some(model) = cx.try_global::<GlobalKeystroke>().map(|global| global.0.clone()) else { return };
    model.update(cx, |model, cx| model.stop(cx));
}

/// The overlay surface: transparent, full-output, click-through.
pub struct KeystrokeView {
    model: Entity<KeystrokeModel>,
    _observe: [Subscription; 2],
}

impl KeystrokeView {
    fn new(model: Entity<KeystrokeModel>, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model_changed = cx.observe(&model, |_, _, cx| cx.notify());
        let config_changed = cx.observe(&config(cx), |_, _, cx| cx.notify());
        Self { model, _observe: [model_changed, config_changed] }
    }
}

impl Render for KeystrokeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_input_region(Some(&[]));
        let s = current_settings(cx);
        let scheme = *gpui_m3::Theme::of(cx);
        let keep = s.rules().max_keys;
        let entries: Vec<Entry> = self.model.read(cx).log.entries().iter().rev().take(keep).rev().cloned().collect();
        let position = s.position();
        let root = div().size_full().p(px(s.margin as f32)).flex().flex_col().gap(px(ENTRY_GAP_PX)).font_family(crate::fonts::GOOGLE_SANS_FLEX);
        let root = match position {
            Position::TopLeft => root.justify_start().items_start(),
            Position::TopCenter => root.justify_start().items_center(),
            Position::TopRight => root.justify_start().items_end(),
            Position::MiddleLeft => root.justify_center().items_start(),
            Position::Center => root.justify_center().items_center(),
            Position::MiddleRight => root.justify_center().items_end(),
            Position::BottomLeft => root.justify_end().items_start(),
            Position::BottomCenter => root.justify_end().items_center(),
            Position::BottomRight => root.justify_end().items_end(),
        };
        let stack = div().ltr_row().flex_wrap().items_center().w_full().gap(px(ENTRY_GAP_PX));
        let stack = match position {
            Position::TopLeft | Position::MiddleLeft | Position::BottomLeft => stack.justify_start(),
            Position::TopCenter | Position::Center | Position::BottomCenter => stack.justify_center(),
            Position::TopRight | Position::MiddleRight | Position::BottomRight => stack.justify_end(),
        };
        root.child(stack.children(entries.iter().map(|entry| entry_view(Shown { entry, settings: &s, scheme: &scheme }, window, cx))))
    }
}

/// One entry: the caps of a combination (with a repeat count) or a word, on a
/// spring entrance that rises into place.
fn entry_view(shown: Shown<'_>, window: &mut Window, cx: &mut App) -> AnyElement {
    let Shown { entry, settings: s, scheme } = shown;
    let serial = entry.serial as usize;
    let progress = gpui_m3::motion::entrance(("ks-entry", serial), gpui_m3::Spring::spatial_fast(), 0.0, window, cx);
    let leaving = gpui_m3::motion::presence(("ks-leave", serial), !entry.fading, window, cx);
    let fade = leaving.unwrap_or(if entry.fading { 0.0 } else { 1.0 });
    let opacity = s.opacity as f32 * fade;
    let offset = (1.0 - progress) * RISE_PX;
    let mut row = div().ltr_row().items_center().gap(px(CAP_GAP_PX));
    if let Some(word) = &entry.text {
        let word = KeyCap { key: KeyCode(0), label: word.clone(), icon: None, modifier: None };
        row = row.child(cap(&word, s, false, Tone::Word, None, serial, 0, window, cx));
    } else {
        for (index, key) in entry.keys.iter().enumerate() {
            if index > 0 {
                row = row.child(separator(s, scheme));
            }
            let tone = if key.icon.is_some() { Tone::Accent } else { Tone::Neutral };
            let badge = (index + 1 == entry.keys.len() && entry.count > 1).then_some(entry.count);
            row = row.child(cap(key, s, entry.held, tone, badge, serial, index, window, cx));
        }
    }
    div().relative().top(px(offset)).opacity(progress.clamp(0.0, 1.0) * opacity).child(row).into_any_element()
}

/// The key cap's tonal voice: a character, an important key, or a word.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Tone {
    Neutral,
    Accent,
    Word,
}

/// The three tones a cap paints: its rim, its face and its legend.
struct CapColors {
    base: Hsla,
    face: Hsla,
    legend: Hsla,
}

/// Material roles for a cap, pressed toward `primary` as it is held. The rim
/// is the skirt (darker), the face catches the light, and an important key
/// wears the accent pair (`primary` rim, `primary_container` face) so it
/// reads as the theme's accent at a glance, in either theme.
fn cap_colors(scheme: &gpui_m3::Scheme, dark: bool, tone: Tone, press: f32) -> CapColors {
    let lifted = scheme.on_surface;
    let lit = scheme.surface_container_lowest;
    let (base, face, legend) = match tone {
        Tone::Neutral => {
            let base = if dark { scheme.surface_container } else { scheme.surface_container_high };
            let face = if dark { toward(base, lifted, 0.18) } else { toward(base, lit, 0.65) };
            (base, face, scheme.on_surface)
        }
        Tone::Accent => {
            if dark {
                // `primary` and `primary_container` can land at the same
                // lightness in a palette, leaving no skirt. Derive both from
                // the container: face deepened so its pale legend reads
                // solid, skirt darkened further, so the separation holds in
                // every palette.
                let face = toward(scheme.primary_container, scheme.shadow, 0.18);
                let base = toward(scheme.primary_container, scheme.shadow, 0.50);
                (base, face, scheme.on_primary_container)
            } else {
                let face = toward(scheme.primary_container, lit, 0.18);
                (scheme.primary, face, scheme.on_primary_container)
            }
        }
        Tone::Word => {
            if dark {
                let face = toward(scheme.tertiary_container, scheme.shadow, 0.18);
                let base = toward(scheme.tertiary_container, scheme.shadow, 0.50);
                (base, face, scheme.on_tertiary_container)
            } else {
                let face = toward(scheme.tertiary_container, lit, 0.18);
                (scheme.tertiary, face, scheme.on_tertiary_container)
            }
        }
    };
    // Pure `primary` at full press, so its legend keeps the guaranteed
    // `on_primary` pairing instead of fading toward it.
    CapColors {
        base: toward(base, scheme.primary, press),
        face: toward(face, scheme.primary, press),
        legend: toward(legend, scheme.on_primary, press),
    }
}

/// Inset shadow offset that lifts each cap off its tonal rim.
const CAP_SHADOW_INSET_Y_PX: f32 = -2.0;

/// The cap's outer lift and rim shading, shallower while pressed. Kept tight:
/// MangoWM blurs layer surfaces wherever alpha is above zero, so a wide soft
/// shadow would show as a halo around every cap.
fn cap_shadows(scheme: &gpui_m3::Scheme, press: f32) -> Vec<BoxShadow> {
    let lift = 1.0 - press * 0.7;
    vec![
        BoxShadow::new(px(0.0), px(CAP_SHADOW_INSET_Y_PX), scheme.on_surface.opacity(0.25)).inset(),
        BoxShadow::new(px(0.0), px(1.0), scheme.surface_container_lowest.opacity(0.35)).inset(),
        BoxShadow::new(px(0.0), px(2.0 * lift), scheme.shadow.opacity(0.16)).blur_radius(px(3.0 * lift)),
    ]
}

/// `mix` blends `a * t + b * (1 - t)`; this names the share of `b` instead, so
/// a call site reads as the move it makes.
fn toward(a: Hsla, b: Hsla, share: f32) -> Hsla {
    gpui_m3::theme::mix(a, b, 1.0 - share)
}

/// The face's inner bevel: a top edge and a distinct light line along the
/// bottom, where the face meets the skirt. `on_surface` at these alphas
/// reads as light over a dark cap and as shadow over a light one, so every
/// tone gets the same contrast strip.
fn face_shadows(scheme: &gpui_m3::Scheme) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(1.0), scheme.on_surface.opacity(0.18)).inset(),
        BoxShadow::new(px(0.0), px(CAP_SHADOW_INSET_Y_PX), scheme.on_surface.opacity(0.38)).blur_radius(px(1.0)).inset(),
    ]
}

/// One M3E key cap: a tonal rim around an inset face, with the legend in it.
/// A one-glyph legend (a letter, a digit, an icon) gets a square cap exactly
/// `key_size` wide, so modifiers and characters line up; longer text grows
/// with its legend and never spills out. It presses into the surface while
/// held.
fn cap(key: &KeyCap, s: &Settings, held: bool, tone: Tone, badge: Option<usize>, serial: usize, index: usize, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = gpui_m3::Theme::get(cx);
    let scheme = theme.scheme;
    let height = s.key_size as f32;
    let radius = s.corner_radius as f32;
    let rim = height * RIM_SHARE;
    let square = key.icon.is_some() || key.label.chars().count() <= 1;
    let pad = if square { height * 0.18 } else { height * FACE_PAD_SHARE };
    let progress = gpui_m3::motion::entrance(ElementId::named_usize(format!("ks-cap-{serial}"), index), gpui_m3::Spring::spatial_fast(), index as f32 * CAP_STAGGER, window, cx);
    let press = gpui_m3::motion::animate_f32(ElementId::named_usize(format!("ks-press-{serial}"), index), gpui_m3::Spring::effects_fast(), if held { 1.0 } else { 0.0 }, window, cx);
    let colors = cap_colors(&scheme, theme.dark, tone, press);
    let light_target = if theme.dark { scheme.on_surface } else { scheme.surface_container_lowest };
    let base_top = toward(colors.base, light_target, if theme.dark { 0.05 } else { 0.12 });
    let base_bottom = toward(colors.base, scheme.shadow, 0.12);
    let face_top = toward(colors.face, light_target, if theme.dark { 0.04 } else { 0.15 });
    let face_bottom = toward(colors.face, scheme.shadow, 0.06);
    let legend = legend(key, s, colors.legend);
    div()
        .flex_none()
        .h(px(height))
        .when(square, |el| el.w(px(height)))
        .min_w(px(height))
        .p(px(rim))
        .rounded(px(radius))
        .relative()
        .top(px((1.0 - progress) * RISE_PX + press * PRESS_DEPTH_PX))
        .opacity(progress.clamp(0.0, 1.0))
        .bg(linear_gradient(180.0, linear_color_stop(base_top, 0.0), linear_color_stop(base_bottom, 1.0)))
        .shadow(cap_shadows(&scheme, press))
        .child(
            div()
                .h_full()
                .px(px(pad))
                .rounded(px(radius * FACE_RADIUS_SHARE))
                .flex()
                .items_center()
                .justify_center()
                .bg(linear_gradient(180.0, linear_color_stop(face_top, 0.0), linear_color_stop(face_bottom, 1.0)))
                .shadow(face_shadows(&scheme))
                .child(legend),
        )
        .when_some(badge, |el, n| {
            el.child(badge_view(n, serial, height, colors.legend, window, cx))
        })
        .into_any_element()
}

/// The repeat count, small in the cap's top-right corner. Absolutely
/// positioned, so the centred legend never moves when it appears.
fn badge_view(n: usize, serial: usize, height: f32, color: Hsla, window: &mut Window, cx: &mut App) -> AnyElement {
    let progress = gpui_m3::motion::entrance(("ks-count", serial * 100 + n), gpui_m3::Spring::spatial_fast(), 0.0, window, cx);
    div()
        .absolute()
        .top(px(height * 0.07))
        .right(px(height * 0.10))
        .font_weight(FontWeight(600.0))
        .text_size(px(height * BADGE_SHARE))
        .text_color(color.opacity(0.9))
        .opacity(progress.clamp(0.0, 1.0))
        .child(format!("×{n}"))
        .into_any_element()
}

/// The legend: a Material Symbols glyph for modifiers and named keys, else the
/// typed text in Google Sans Flex with the plugin's axes and features.
fn legend(key: &KeyCap, s: &Settings, color: Hsla) -> AnyElement {
    let height = s.key_size as f32;
    match key.icon {
        Some(icon) => div()
            .font_family(MATERIAL_SYMBOLS)
            // Filled and heavier: the outline instance is too thin to read at
            // key-cap size.
            .font_variations(FontVariations::new(vec![("FILL".into(), 1.0), ("wght".into(), 500.0)]))
            .text_size(px(height * ICON_SHARE))
            .line_height(px(height * ICON_SHARE))
            .text_color(color)
            .child(icon.glyph().to_string())
            .into_any_element(),
        None => div()
            .font_family(GOOGLE_SANS_FLEX)
            .font_weight(FontWeight(s.font_weight as f32))
            .font_features(s.features())
            .font_variations(s.variations())
            .text_size(px(height * LEGEND_SHARE))
            .line_height(px(height * LEGEND_SHARE))
            .text_color(color)
            .whitespace_nowrap()
            .child(key.label.clone())
            .into_any_element(),
    }
}

fn separator(s: &Settings, scheme: &gpui_m3::Scheme) -> impl IntoElement {
    div().flex_none().font_weight(FontWeight(600.0)).text_size(px(s.key_size as f32 * SEPARATOR_SHARE)).text_color(scheme.on_surface).child("+")
}

/// Opens the overlay surface on the overlay target unless it is open.
fn open_surface(cx: &mut App) {
    let model = model(cx);
    if model.read(cx).is_open(cx) {
        return;
    }
    let (display, (w, h), output) = crate::outputs::overlay_target_with_output(cx);
    let options = super::dock::layer_options(
        SurfaceRole::Floating,
        Layer::Top,
        Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
        (w, h),
        Some(IGNORE_ZONES),
        KeyboardInteractivity::None,
        display,
    );
    let me = model.clone();
    match cx.open_window(options, move |window, cx| cx.new(|cx| KeystrokeView::new(me, window, cx))) {
        Ok(handle) => {
            model.update(cx, |model, _| {
                model.window = Some(handle);
                model.window_output = output;
            });
        }
        Err(error) => tracing::warn!("keystroke visualizer: no surface: {error:#}"),
    }
}

fn status(cx: &mut App) -> serde_json::Value {
    let model = model(cx);
    model.read(cx).status(cx)
}

fn toggle(cx: &mut App) -> serde_json::Value {
    let model = model(cx);
    model.update(cx, |model, cx| model.toggle(cx));
    status(cx)
}

fn show(cx: &mut App) -> serde_json::Value {
    let model = model(cx);
    model.update(cx, |model, cx| model.set_visible(true, cx));
    status(cx)
}

fn hide(cx: &mut App) -> serde_json::Value {
    let model = model(cx);
    model.update(cx, |model, cx| model.set_visible(false, cx));
    status(cx)
}

fn preview(cx: &mut App) -> serde_json::Value {
    open_surface(cx);
    let model = model(cx);
    model.update(cx, |model, cx| model.preview(cx));
    status(cx)
}

fn clear(cx: &mut App) -> serde_json::Value {
    let model = model(cx);
    model.update(cx, |model, cx| {
        if model.log.clear() {
            model.drop_window(cx);
        }
        cx.notify();
    });
    status(cx)
}

fn bar_view(palette: &MandaraPalette, _: &mut Window, _: &mut App) -> AnyElement {
    icon("keyboard", crate::style::bar_icon(BAR_ICON_PX), palette.on_surface).into_any_element()
}

pub fn register(r: &mut PluginRegistry) {
    r.register(
        PluginManifest::builtin(ID, tk("Keystroke visualizer"), tk("Every key you press, as key caps; reads your keyboards without grabbing them"), Some(Zone::Right)).opt_in(),
        |window, cx, _| {
            let bar = fn_view(None, bar_view, window, cx);
            PluginInstance {
                bar: Some(bar),
                on_click: Some(Rc::new(|_, cx| {
                    toggle(cx);
                })),
                ..PluginInstance::empty()
            }
        },
    );

    r.command(ID, CommandSpec::new("keystroke toggle", tk("Show or hide the keystroke visualizer"), |_, cx| Ok(toggle(cx))).example("keystroke toggle"));
    r.command(ID, CommandSpec::new("keystroke show", tk("Show the keystroke visualizer"), |_, cx| Ok(show(cx))).example("keystroke show"));
    r.command(ID, CommandSpec::new("keystroke hide", tk("Hide the keystroke visualizer and empty it"), |_, cx| Ok(hide(cx))).example("keystroke hide"));
    r.command(ID, CommandSpec::new("keystroke preview", tk("Show a sample of keys without reading the keyboard"), |_, cx| Ok(preview(cx))).example("keystroke preview"));
    r.command(ID, CommandSpec::new("keystroke clear", tk("Empty the keystroke visualizer"), |_, cx| Ok(clear(cx))).example("keystroke clear"));
    r.command(ID, CommandSpec::new("keystroke status", tk("Whether the visualizer is shown, its keyboards and entries (JSON)"), |_, cx| Ok(status(cx))));
}
