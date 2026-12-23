//! Bubble chat (built-in `bubble` plugin, opt-in): what you type floats over
//! your windows as stacked chat bubbles, in the spirit of Hibiki's bubble
//! mode.
//!
//! The bubble is its own transparent, full-output layer surface on the Top
//! layer. It never takes the keyboard itself (`KeyboardInteractivity::None`)
//! so it can stay on screen without touching your window's focus: while the
//! bubble is *focused*, a one-pixel bridge surface with exclusive keyboard
//! exists and forwards every key to the bubble (the same trick as
//! [`crate::floating::bridge`]). Escape, a hotkey bound to
//! `mandara msg bubble unfocus`, or another window taking the keyboard ends
//! typing; the bubble stays visible and every typed character goes back to
//! your window. Each focus change shows an OSD ("Focused" / "Unfocused").
//!
//! Typing appends to the newest bubble, Backspace edits it (and steps back
//! into the previous bubble when one empties), Enter starts a new bubble
//! and Shift+Enter breaks the line. Bubbles fade out after the display
//! duration; the newest one stays while you are focused.
//!
//! Font: only the bundled Google Sans Flex. Its weight, size, line height,
//! width, optical size, grade, roundness and slant axes are settings, as are
//! its own OpenType features (tabular figures, slashed zero, the stylistic
//! sets, ligatures, or any other tag typed in).
//!
//! Settings (`[plugins.settings.bubble]`): `position`, `margin`,
//! `max_width`, `max_bubbles`, `opacity`, `corner_radius`,
//! `display_seconds`, `font_size`, `font_weight`, `italic`, `line_height`,
//! `width`, `optical_size`, `grade`, `roundness`, `slant`,
//! `tabular_numbers`, `slashed_zero`, `stylistic_set`, `ligatures`,
//! `features`.
//!
//! Commands: `bubble toggle`, `bubble show`, `bubble preview`, `bubble hide`,
//! `bubble focus`, `bubble unfocus`, `bubble clear`, `bubble send <text>`,
//! `bubble status`.

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer};
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Context, Entity, FocusHandle, FontFeatures, FontVariations, FontWeight, Global, InteractiveElement, IntoElement, KeyDownEvent, Keystroke, ParentElement, Render, Styled, Subscription, Task,
    Window, WindowHandle, div, prelude::FluentBuilder as _, px,
};
use mandara_config::ShellConfig;
use mandara_core::SurfaceRole;
use mandara_i18n::{t, tk};
use mandara_plugins::{CommandSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_theme::MandaraPalette;
use serde_json::json;

use super::fn_view;
use crate::fonts::GOOGLE_SANS_FLEX;
use crate::icons::icon;
use crate::state::config;

pub const ID: &str = "bubble";

const BAR_ICON_PX: f32 = 15.0;
/// Exclusive zone `-1`: the bubble surface spans the whole output and
/// ignores the bar's reserved strip, like the floating cards.
const IGNORE_ZONES: f32 = -1.0;
/// The bridge's side (a layer surface is never 0 wide).
const BRIDGE_PX: f32 = 1.0;
/// Shortest wait before an expiry wake (a zero timer would spin).
const MIN_WAIT: Duration = Duration::from_millis(4);

const MARGIN_DEFAULT: f64 = 32.0;
const MARGIN_RANGE: (f64, f64) = (0.0, 240.0);
const MAX_WIDTH_DEFAULT: f64 = 560.0;
const MAX_WIDTH_RANGE: (f64, f64) = (180.0, 1400.0);
const MAX_BUBBLES_DEFAULT: i64 = 8;
const MAX_BUBBLES_RANGE: (i64, i64) = (1, 20);
const OPACITY_DEFAULT: f64 = 0.94;
const OPACITY_RANGE: (f64, f64) = (0.1, 1.0);
const CORNER_DEFAULT: f64 = 18.0;
const CORNER_RANGE: (f64, f64) = (0.0, 40.0);
const DISPLAY_DEFAULT: f64 = 4.0;
const DISPLAY_RANGE: (f64, f64) = (0.5, 30.0);
const FONT_SIZE_DEFAULT: f64 = 17.0;
const FONT_SIZE_RANGE: (f64, f64) = (8.0, 48.0);
const WEIGHT_DEFAULT: f64 = 420.0;
const WEIGHT_RANGE: (f64, f64) = (100.0, 1000.0);
const LINE_HEIGHT_DEFAULT: f64 = 1.35;
const LINE_HEIGHT_RANGE: (f64, f64) = (1.0, 2.0);
const WIDTH_DEFAULT: f64 = 100.0;
const WIDTH_RANGE: (f64, f64) = (25.0, 151.0);
const OPTICAL_DEFAULT: f64 = 18.0;
const OPTICAL_RANGE: (f64, f64) = (1.0, 144.0);
const GRADE_DEFAULT: f64 = 0.0;
const GRADE_RANGE: (f64, f64) = (-200.0, 200.0);
const ROUNDNESS_DEFAULT: f64 = 0.0;
const ROUNDNESS_RANGE: (f64, f64) = (0.0, 100.0);
const SLANT_DEFAULT: f64 = 0.0;
const SLANT_RANGE: (f64, f64) = (-10.0, 0.0);
/// The slant the Italic switch asks for (Google Sans Flex's `slnt` limit).
const ITALIC_SLANT: f64 = -10.0;
/// Share of the opacity the typing pulse starts at.
const PULSE_FROM: f32 = 0.6;
/// Google Sans Flex's own defaults: axes left there are not sent, so most
/// text keeps the shared font instance.
const WIDTH_FONT_DEFAULT: f64 = 100.0;
const OPTICAL_FONT_DEFAULT: f64 = 18.0;

/// Bubble padding around its text, as shares of the font size.
const PAD_X_SHARE: f32 = 0.72;
const PAD_Y_SHARE: f32 = 0.42;
const STACK_GAP_PX: f32 = 6.0;

/// Where the stack sits on the output.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Position {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    Center,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    #[default]
    BottomRight,
}

impl Position {
    pub const ALL: [Position; 9] =
        [Position::TopLeft, Position::TopCenter, Position::TopRight, Position::MiddleLeft, Position::Center, Position::MiddleRight, Position::BottomLeft, Position::BottomCenter, Position::BottomRight];

    pub fn id(self) -> &'static str {
        match self {
            Position::TopLeft => "top-left",
            Position::TopCenter => "top-center",
            Position::TopRight => "top-right",
            Position::MiddleLeft => "middle-left",
            Position::Center => "center",
            Position::MiddleRight => "middle-right",
            Position::BottomLeft => "bottom-left",
            Position::BottomCenter => "bottom-center",
            Position::BottomRight => "bottom-right",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }
}

/// The stylistic set a bubble may turn on: Google Sans Flex's `ss01`,
/// `ss02` and `ss09`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum StylisticSet {
    #[default]
    Off,
    Ss01,
    Ss02,
    Ss09,
}

impl StylisticSet {
    pub const ALL: [StylisticSet; 4] = [StylisticSet::Off, StylisticSet::Ss01, StylisticSet::Ss02, StylisticSet::Ss09];

    pub fn id(self) -> &'static str {
        match self {
            StylisticSet::Off => "off",
            StylisticSet::Ss01 => "ss01",
            StylisticSet::Ss02 => "ss02",
            StylisticSet::Ss09 => "ss09",
        }
    }

    pub fn from_id(id: &str) -> Self {
        Self::ALL.into_iter().find(|s| s.id() == id).unwrap_or_default()
    }

    pub fn feature(self) -> Option<(&'static str, u32)> {
        match self {
            StylisticSet::Off => None,
            StylisticSet::Ss01 => Some(("ss01", 1)),
            StylisticSet::Ss02 => Some(("ss02", 1)),
            StylisticSet::Ss09 => Some(("ss09", 1)),
        }
    }
}

/// The bubble's settings, read from `[plugins.settings.bubble]` and clamped.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub position: String,
    pub margin: f64,
    pub max_width: f64,
    pub max_bubbles: i64,
    pub opacity: f64,
    pub corner_radius: f64,
    pub display_seconds: f64,
    pub font_size: f64,
    pub font_weight: f64,
    pub italic: bool,
    pub line_height: f64,
    pub width: f64,
    pub optical_size: f64,
    pub grade: f64,
    pub roundness: f64,
    pub slant: f64,
    pub tabular_numbers: bool,
    pub slashed_zero: bool,
    pub stylistic_set: String,
    pub ligatures: bool,
    pub features: String,
}

impl Settings {
    pub fn from_config(cfg: &ShellConfig) -> Self {
        let get = |key: &str, default: f64| cfg.plugins.setting::<f64>(ID, key, default);
        let raw = Self {
            position: cfg.plugins.setting_str(ID, "position").unwrap_or("bottom-right").to_string(),
            margin: get("margin", MARGIN_DEFAULT),
            max_width: get("max_width", MAX_WIDTH_DEFAULT),
            max_bubbles: cfg.plugins.setting::<i64>(ID, "max_bubbles", MAX_BUBBLES_DEFAULT),
            opacity: get("opacity", OPACITY_DEFAULT),
            corner_radius: get("corner_radius", CORNER_DEFAULT),
            display_seconds: get("display_seconds", DISPLAY_DEFAULT),
            font_size: get("font_size", FONT_SIZE_DEFAULT),
            font_weight: get("font_weight", WEIGHT_DEFAULT),
            italic: cfg.plugins.setting(ID, "italic", false),
            line_height: get("line_height", LINE_HEIGHT_DEFAULT),
            width: get("width", WIDTH_DEFAULT),
            optical_size: get("optical_size", OPTICAL_DEFAULT),
            grade: get("grade", GRADE_DEFAULT),
            roundness: get("roundness", ROUNDNESS_DEFAULT),
            slant: get("slant", SLANT_DEFAULT),
            tabular_numbers: cfg.plugins.setting(ID, "tabular_numbers", false),
            slashed_zero: cfg.plugins.setting(ID, "slashed_zero", false),
            stylistic_set: cfg.plugins.setting_str(ID, "stylistic_set").unwrap_or("off").to_string(),
            ligatures: cfg.plugins.setting(ID, "ligatures", true),
            features: cfg.plugins.setting_str(ID, "features").unwrap_or_default().to_string(),
        };
        raw.sanitized()
    }

    fn sanitized(mut self) -> Self {
        self.margin = self.margin.clamp(MARGIN_RANGE.0, MARGIN_RANGE.1);
        self.max_width = self.max_width.clamp(MAX_WIDTH_RANGE.0, MAX_WIDTH_RANGE.1);
        self.max_bubbles = self.max_bubbles.clamp(MAX_BUBBLES_RANGE.0, MAX_BUBBLES_RANGE.1);
        self.opacity = self.opacity.clamp(OPACITY_RANGE.0, OPACITY_RANGE.1);
        self.corner_radius = self.corner_radius.clamp(CORNER_RANGE.0, CORNER_RANGE.1);
        self.display_seconds = self.display_seconds.clamp(DISPLAY_RANGE.0, DISPLAY_RANGE.1);
        self.font_size = self.font_size.clamp(FONT_SIZE_RANGE.0, FONT_SIZE_RANGE.1);
        self.font_weight = self.font_weight.clamp(WEIGHT_RANGE.0, WEIGHT_RANGE.1);
        self.line_height = self.line_height.clamp(LINE_HEIGHT_RANGE.0, LINE_HEIGHT_RANGE.1);
        self.width = self.width.clamp(WIDTH_RANGE.0, WIDTH_RANGE.1);
        self.optical_size = self.optical_size.clamp(OPTICAL_RANGE.0, OPTICAL_RANGE.1);
        self.grade = self.grade.clamp(GRADE_RANGE.0, GRADE_RANGE.1);
        self.roundness = self.roundness.clamp(ROUNDNESS_RANGE.0, ROUNDNESS_RANGE.1);
        self.slant = self.slant.clamp(SLANT_RANGE.0, SLANT_RANGE.1);
        self
    }

    fn position(&self) -> Position {
        Position::from_id(&self.position).unwrap_or_default()
    }

    fn duration(&self) -> Duration {
        Duration::from_secs_f64(self.display_seconds)
    }

    fn max_bubbles(&self) -> usize {
        usize::try_from(self.max_bubbles).unwrap_or(1)
    }

    fn features(&self) -> FontFeatures {
        let mut list: Vec<(String, u32)> = Vec::new();
        if self.tabular_numbers {
            list.push(("tnum".into(), 1));
        }
        if self.slashed_zero {
            list.push(("zero".into(), 1));
        }
        if let Some((tag, value)) = StylisticSet::from_id(&self.stylistic_set).feature() {
            list.push((tag.into(), value));
        }
        if !self.ligatures {
            list.push(("liga".into(), 0));
            list.push(("calt".into(), 0));
        }
        list.extend(parse_features(&self.features));
        FontFeatures(Arc::new(list))
    }

    /// The variable-font axes that differ from Google Sans Flex's defaults.
    fn variations(&self) -> FontVariations {
        let mut list: Vec<(String, f32)> = Vec::new();
        if (self.width - WIDTH_FONT_DEFAULT).abs() > f64::EPSILON {
            list.push(("wdth".into(), self.width as f32));
        }
        if (self.optical_size - OPTICAL_FONT_DEFAULT).abs() > f64::EPSILON {
            list.push(("opsz".into(), self.optical_size as f32));
        }
        if self.grade.abs() > f64::EPSILON {
            list.push(("GRAD".into(), self.grade as f32));
        }
        if self.roundness > f64::EPSILON {
            list.push(("ROND".into(), self.roundness as f32));
        }
        // Italic is the slant axis: the font's own italic, not a fake skew.
        let slant = if self.slant < -f64::EPSILON {
            self.slant
        } else if self.italic {
            ITALIC_SLANT
        } else {
            0.0
        };
        if slant < -f64::EPSILON {
            list.push(("slnt".into(), slant as f32));
        }
        FontVariations::new(list)
    }
}

/// OpenType tags typed in the extended features setting: `frac`, `-dlig`,
/// `ss03=2`, separated by commas or spaces.
fn parse_features(text: &str) -> Vec<(String, u32)> {
    text.split([',', ' '])
        .filter_map(|part| {
            let part = part.trim();
            if part.is_empty() {
                return None;
            }
            let (name, value) = match part.split_once('=') {
                Some((name, value)) => (name.trim(), value.trim().parse().ok()?),
                None => match part.strip_prefix('-') {
                    Some(name) => (name, 0),
                    None => (part, 1),
                },
            };
            let name = name.trim_start_matches('+');
            (name.len() == 4 && name.chars().all(|c| c.is_ascii_alphanumeric())).then(|| (name.to_string(), value))
        })
        .collect()
}

fn settings(cfg: &ShellConfig) -> Settings {
    Settings::from_config(cfg)
}

fn current_settings(cx: &App) -> Settings {
    settings(&config(cx).read(cx).snapshot())
}

/// One bubble: its text, when it last changed, and a serial that keeps its
/// entrance animation (and any other keyed state) its own.
#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    pub touched: Instant,
    pub serial: u64,
}

impl Line {
    fn new(text: String, touched: Instant, serial: u64) -> Self {
        Self { text, touched, serial }
    }

    fn stale(&self, now: Instant, duration: Duration) -> bool {
        now.saturating_duration_since(self.touched) >= duration
    }
}

/// The bubbles and the typing rules, kept free of GPUI so they test on their
/// own.
#[derive(Default)]
pub struct Draft {
    lines: VecDeque<Line>,
    next_serial: u64,
}

impl Draft {
    fn line(&mut self, now: Instant) -> Line {
        self.next_serial += 1;
        Line::new(String::new(), now, self.next_serial)
    }

    pub fn lines(&self) -> &VecDeque<Line> {
        &self.lines
    }

    pub fn clear(&mut self) -> bool {
        let changed = !self.lines.is_empty();
        self.lines.clear();
        changed
    }

    /// Appends text to the newest bubble (a fresh one after a pause), as a
    /// whole line of its own.
    pub fn push_text(&mut self, text: &str, now: Instant, duration: Duration, max: usize) -> bool {
        let text = text.trim_end();
        if text.is_empty() {
            return false;
        }
        self.fresh_line(now, duration, max);
        if let Some(line) = self.lines.back_mut() {
            line.text.push_str(text);
            line.touched = now;
        }
        true
    }

    /// Applies one keystroke. Returns whether the transcript changed.
    pub fn key(&mut self, key: &Keystroke, now: Instant, duration: Duration, max: usize) -> bool {
        if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return false;
        }
        match key.key.as_str() {
            "backspace" | "delete" => return self.backspace(now),
            "enter" => {
                if key.modifiers.shift {
                    return self.push_char('\n', now, duration, max);
                }
                return self.new_line(max);
            }
            "tab" => return self.push_char(' ', now, duration, max),
            _ => {}
        }
        let Some(text) = key.key_char.as_ref() else { return false };
        let Some(c) = text.chars().next() else { return false };
        if c.is_control() {
            return false;
        }
        self.push_char(c, now, duration, max)
    }

    fn push_char(&mut self, c: char, now: Instant, duration: Duration, max: usize) -> bool {
        self.fresh_line(now, duration, max);
        if let Some(line) = self.lines.back_mut() {
            line.text.push(c);
            line.touched = now;
        }
        true
    }

    /// A bubble to append to: the newest one, or a new one after a pause or a
    /// finished line.
    fn fresh_line(&mut self, now: Instant, duration: Duration, max: usize) {
        let stale = self.lines.back().is_some_and(|l| !l.text.is_empty() && l.stale(now, duration));
        if self.lines.back().is_none() || stale {
            let line = self.line(now);
            self.lines.push_back(line);
            let max = max.max(1);
            while self.lines.len() > max {
                self.lines.pop_front();
            }
        }
    }

    fn new_line(&mut self, max: usize) -> bool {
        if self.lines.back().is_some_and(|l| !l.text.is_empty()) {
            let line = self.line(Instant::now());
            self.lines.push_back(line);
            let max = max.max(1);
            while self.lines.len() > max {
                self.lines.pop_front();
            }
            return true;
        }
        false
    }

    fn backspace(&mut self, now: Instant) -> bool {
        let Some(last) = self.lines.back_mut() else { return false };
        if last.text.pop().is_some() {
            last.touched = now;
            return true;
        }
        self.lines.pop_back();
        if let Some(previous) = self.lines.back_mut() {
            previous.text.pop();
            previous.touched = now;
        }
        true
    }

    /// Drops stale bubbles, keeping the newest one while focused so typing
    /// continues where it left off. Returns whether anything went.
    pub fn expire(&mut self, now: Instant, duration: Duration, focused: bool) -> bool {
        let before = self.lines.len();
        let keep = usize::from(focused);
        while self.lines.len() > keep && self.lines.front().is_some_and(|l| l.stale(now, duration)) {
            self.lines.pop_front();
        }
        self.lines.retain(|l| !l.text.is_empty());
        self.lines.len() != before
    }

    /// How long until the next bubble can expire (`None`: nothing can).
    pub fn next_expiry(&self, now: Instant, duration: Duration, focused: bool) -> Option<Duration> {
        let last = self.lines.len().saturating_sub(1);
        self.lines
            .iter()
            .enumerate()
            .filter(|(i, _)| !(focused && *i == last))
            .map(|(_, l)| duration.saturating_sub(now.saturating_duration_since(l.touched)))
            .min()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The bubbles to draw: non-empty, and either fresh or the newest while
    /// focused.
    pub fn visible(&self, now: Instant, duration: Duration, focused: bool) -> Vec<&Line> {
        let last = self.lines.len().saturating_sub(1);
        self.lines
            .iter()
            .enumerate()
            .filter(|(i, l)| !l.text.is_empty() && (!l.stale(now, duration) || (focused && *i == last)))
            .map(|(_, l)| l)
            .collect()
    }
}

/// The whole plugin's state, one per shell process.
pub struct BubbleModel {
    draft: Draft,
    focused: bool,
    window: Option<WindowHandle<BubbleView>>,
    bridge: Option<AnyWindowHandle>,
    timer: Option<Task<()>>,
}

struct GlobalBubble(Entity<BubbleModel>);
impl Global for GlobalBubble {}

/// The plugin's model, created on first use.
pub fn model(cx: &mut App) -> Entity<BubbleModel> {
    if let Some(global) = cx.try_global::<GlobalBubble>() {
        return global.0.clone();
    }
    let entity = cx.new(|_| BubbleModel { draft: Draft::default(), focused: false, window: None, bridge: None, timer: None });
    cx.set_global(GlobalBubble(entity.clone()));
    entity
}

fn window_alive(id: gpui::WindowId, cx: &App) -> bool {
    cx.windows().iter().any(|w| w.window_id() == id)
}

impl BubbleModel {
    /// Whether the bubble is on screen.
    pub fn is_open(&self, cx: &App) -> bool {
        self.window.as_ref().is_some_and(|h| window_alive(h.window_id(), cx))
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// Takes the keyboard back to your window, keeping the bubble visible.
    pub fn unfocus(&mut self, cx: &mut Context<Self>) {
        self.set_focused(false, true, cx);
    }

    /// Closes the bubble and its keyboard bridge.
    pub fn hide(&mut self, cx: &mut Context<Self>) {
        self.set_focused(false, false, cx);
        self.timer = None;
        self.drop_window(cx);
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if self.draft.clear() {
            cx.notify();
        }
        self.reschedule(cx);
    }

    /// Adds a bubble of text (the surface is opened by the caller).
    pub fn add_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let s = current_settings(cx);
        if self.draft.push_text(text, Instant::now(), s.duration(), s.max_bubbles()) {
            cx.notify();
            self.reschedule(cx);
        }
    }

    pub fn status(&self, cx: &App) -> serde_json::Value {
        json!({
            "open": self.is_open(cx),
            "focused": self.focused,
            "bubbles": self.draft.lines().iter().filter(|l| !l.text.is_empty()).count(),
            "text": self.draft.lines().iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n"),
        })
    }

    /// Gives up the keyboard without touching the bridge window: the bridge
    /// removes itself after this key, so a window is never updated from
    /// inside its own event.
    fn leave_keyboard(&mut self, cx: &mut Context<Self>) {
        self.focused = false;
        self.bridge = None;
        osd(false, cx);
        cx.notify();
        self.reschedule(cx);
    }

    /// One keystroke from the bridge. Returns whether typing may continue in
    /// the bridge (false ends it).
    fn key(&mut self, key: Keystroke, cx: &mut Context<Self>) -> bool {
        if key.key == "escape" {
            self.leave_keyboard(cx);
            return false;
        }
        let s = current_settings(cx);
        if self.draft.key(&key, Instant::now(), s.duration(), s.max_bubbles()) {
            cx.notify();
            self.reschedule(cx);
        }
        true
    }

    /// The bridge lost the keyboard to something else.
    fn keyboard_lost(&mut self, cx: &mut Context<Self>) {
        if self.focused {
            self.leave_keyboard(cx);
        }
    }

    fn set_focused(&mut self, on: bool, announce: bool, cx: &mut Context<Self>) {
        if self.focused != on {
            self.focused = on;
            if on {
                self.ensure_bridge(cx);
            } else {
                self.drop_bridge(cx);
            }
            if announce {
                osd(on, cx);
            }
            cx.notify();
        } else if on {
            self.ensure_bridge(cx);
        }
        self.reschedule(cx);
    }

    fn ensure_bridge(&mut self, cx: &mut Context<Self>) {
        if self.bridge.as_ref().is_some_and(|h| window_alive(h.window_id(), cx)) {
            return;
        }
        self.bridge = None;
        let (display, _) = crate::outputs::overlay_target(cx);
        let options = super::dock::layer_options(
            SurfaceRole::Floating,
            Layer::Top,
            Anchor::TOP | Anchor::LEFT,
            (BRIDGE_PX, BRIDGE_PX),
            Some(IGNORE_ZONES),
            KeyboardInteractivity::Exclusive,
            display,
        );
        let me = cx.entity();
        match cx.open_window(options, move |window, cx| cx.new(|cx| BridgeView::new(me, window, cx))) {
            Ok(handle) => self.bridge = Some(handle.into()),
            Err(error) => tracing::warn!("bubble chat: no keyboard bridge: {error:#}"),
        }
    }

    fn drop_bridge(&mut self, cx: &mut App) {
        if let Some(handle) = self.bridge.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    fn drop_window(&mut self, cx: &mut App) {
        if let Some(handle) = self.window.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    /// Sleeps until the next bubble can expire (dropping the old task
    /// cancels it).
    fn reschedule(&mut self, cx: &mut Context<Self>) {
        self.timer = None;
        let s = current_settings(cx);
        let Some(wait) = self.draft.next_expiry(Instant::now(), s.duration(), self.focused) else { return };
        let wait = wait.max(MIN_WAIT);
        self.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| this.expire(cx));
        }));
    }

    fn expire(&mut self, cx: &mut Context<Self>) {
        let s = current_settings(cx);
        if self.draft.expire(Instant::now(), s.duration(), self.focused) {
            cx.notify();
        }
        if self.draft.is_empty() && !self.focused {
            self.drop_window(cx);
            return;
        }
        self.reschedule(cx);
    }
}

/// Shows the focus state on the OSD.
fn osd(focused: bool, cx: &mut App) {
    use crate::osd::{OsdEvent, OsdKind, OsdPayload};
    let (title, label, icon) = if focused {
        (t("Bubble chat"), t("Focused"), "message")
    } else {
        (t("Bubble chat"), t("Unfocused"), "close")
    };
    let payload = OsdPayload::default().with_title(title).with_label(label).with_icon(icon);
    crate::osd::show(OsdEvent::new(OsdKind::Custom, payload), cx);
}

/// Closes the bubble when the plugin is switched off (from [`super::lifecycle`]).
pub fn stop(cx: &mut App) {
    let Some(model) = cx.try_global::<GlobalBubble>().map(|global| global.0.clone()) else { return };
    model.update(cx, |model, cx| model.hide(cx));
}

/// The bubble stack's surface: transparent, full-output, click-through.
pub struct BubbleView {
    model: Entity<BubbleModel>,
    _observe: [Subscription; 2],
}

impl BubbleView {
    fn new(model: Entity<BubbleModel>, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model_changed = cx.observe(&model, |_, _, cx| cx.notify());
        let config_changed = cx.observe(&config(cx), |_, _, cx| cx.notify());
        Self { model, _observe: [model_changed, config_changed] }
    }
}

impl Render for BubbleView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Nothing on this surface takes a click: focus comes from the bridge.
        window.set_input_region(Some(&[]));
        let s = current_settings(cx);
        let scheme = *gpui_m3::Theme::of(cx);
        let now = Instant::now();
        let duration = s.duration();
        let focused = self.model.read(cx).focused;
        let visible = self.model.read(cx).draft.visible(now, duration, focused);
        let position = s.position();
        let root = div().size_full().p(px(s.margin as f32)).flex().flex_col().gap(px(STACK_GAP_PX));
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
        let left = matches!(position, Position::TopLeft | Position::MiddleLeft | Position::BottomLeft);
        let lines: Vec<(String, usize, u64)> = visible.into_iter().map(|line| (line.text.clone(), line.text.len(), line.serial)).collect();
        let count = lines.len();
        // The newest bubble's text springs back in after each key, so typing
        // reads as motion rather than a jump.
        let pulse = if focused {
            lines.last().map(|(_, len, serial)| {
                let id = gpui::ElementId::named_usize(format!("bubble-pulse-{serial}"), *len);
                gpui_m3::motion::entrance(id, gpui_m3::Spring::spatial_fast(), 0.0, window, cx)
            })
        } else {
            None
        };
        root.children(lines.into_iter().enumerate().map(|(i, (text, _, serial))| bubble_card(&text, serial as usize, left, s.opacity as f32, (i + 1 == count).then_some(pulse).flatten(), &s, &scheme)))
    }
}

/// One M3E message bubble: the expressive `gpui-m3` bubble (its squared tail
/// corner, spring entrance) in Google Sans Flex, with the plugin's corner,
/// opacity and font settings. `pulse` fades the text in on each keystroke.
fn bubble_card(text: &str, serial: usize, left: bool, alpha: f32, pulse: Option<f32>, s: &Settings, scheme: &gpui_m3::Scheme) -> impl IntoElement + use<> {
    let size = s.font_size as f32;
    let kind = if left { gpui_m3::BubbleKind::Notice } else { gpui_m3::BubbleKind::User };
    let text = div()
        .text_size(px(size))
        .font_family(GOOGLE_SANS_FLEX)
        .font_weight(FontWeight(s.font_weight as f32))
        .line_height(px(size * s.line_height as f32))
        .font_features(s.features())
        .font_variations(s.variations())
        .when_some(pulse, |el, pulse| el.opacity(PULSE_FROM + (1.0 - PULSE_FROM) * pulse.clamp(0.0, 1.0)))
        .text_color(scheme.on_primary_container)
        .child(text.to_string());
    gpui_m3::Bubble::custom(kind)
        .max_w(px(s.max_width as f32))
        .padding(px(size * PAD_X_SHARE), px(size * PAD_Y_SHARE))
        .radius(px(s.corner_radius as f32))
        .bg(scheme.primary_container.opacity(alpha))
        .entrance(("bubble", serial), 0.0)
        .child(text)
}

/// The one-pixel surface that holds the keyboard while the bubble is
/// focused and hands each key to it.
struct BridgeView {
    model: Entity<BubbleModel>,
    focus: FocusHandle,
    settle: Option<Task<()>>,
    masked: bool,
}

impl BridgeView {
    fn new(model: Entity<BubbleModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.observe_window_activation(window, |this: &mut Self, window, cx| {
            if window.is_window_active() {
                this.settle = None;
                return;
            }
            this.settle = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(crate::dismiss::DEACTIVATE_SETTLE).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.settle = None;
                    if window.is_window_active() {
                        return;
                    }
                    this.model.update(cx, BubbleModel::keyboard_lost);
                    window.remove_window();
                });
            }));
        })
        .detach();
        Self { model, focus, settle: None, masked: false }
    }
}

impl Render for BridgeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.masked {
            // Never takes a click: only the keyboard.
            window.set_input_region(Some(&[]));
            self.masked = true;
        }
        div().size_full().track_focus(&self.focus).on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            cx.stop_propagation();
            let key = event.keystroke.clone();
            let keep = this.model.update(cx, |model, cx| model.key(key, cx));
            if !keep {
                window.remove_window();
            }
        }))
    }
}

/// The bubble's surface, opened on the overlay target unless it is open.
///
/// Opening a window draws its view at once, and the view reads the model:
/// this runs from the command (App) context, never from inside the model's
/// own update.
fn open_surface(cx: &mut App) -> bool {
    let model = model(cx);
    if model.read(cx).is_open(cx) {
        return true;
    }
    let (display, (w, h)) = crate::outputs::overlay_target(cx);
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
    match cx.open_window(options, move |window, cx| cx.new(|cx| BubbleView::new(me, window, cx))) {
        Ok(handle) => {
            model.update(cx, |model, _| model.window = Some(handle));
            true
        }
        Err(error) => {
            tracing::warn!("bubble chat: no surface: {error:#}");
            false
        }
    }
}

fn status(cx: &mut App) -> serde_json::Value {
    let model = model(cx);
    model.read(cx).status(cx)
}

/// Opens the bubble focused.
fn show(cx: &mut App) -> serde_json::Value {
    if open_surface(cx) {
        let model = model(cx);
        model.update(cx, |model, cx| model.set_focused(true, true, cx));
    }
    status(cx)
}

/// Shows sample bubbles without taking the keyboard.
fn preview(cx: &mut App) -> serde_json::Value {
    open_surface(cx);
    let model = model(cx);
    model.update(cx, |model, cx| {
        model.add_text(t("This is the bubble by Mandara"), cx);
        let max = current_settings(cx).max_bubbles();
        model.draft.new_line(max);
        model.add_text(t("Start typing…"), cx);
    });
    model.read(cx).status(cx)
}

fn hide(cx: &mut App) -> serde_json::Value {
    let model = model(cx);
    model.update(cx, |model, cx| model.hide(cx));
    model.read(cx).status(cx)
}

/// Opens the bubble focused, or closes it.
fn toggle(cx: &mut App) -> serde_json::Value {
    let open = {
        let model = model(cx);
        model.read(cx).is_open(cx)
    };
    if open { hide(cx) } else { show(cx) }
}

/// Gives the keyboard to the bubble (opening it if needed), or gives it back.
fn toggle_focus(cx: &mut App) -> serde_json::Value {
    let focused = {
        let model = model(cx);
        model.read(cx).is_focused()
    };
    if focused { unfocus(cx) } else { show(cx) }
}

fn unfocus(cx: &mut App) -> serde_json::Value {
    let model = model(cx);
    model.update(cx, |model, cx| model.unfocus(cx));
    model.read(cx).status(cx)
}

fn clear(cx: &mut App) -> serde_json::Value {
    let model = model(cx);
    model.update(cx, |model, cx| model.clear(cx));
    model.read(cx).status(cx)
}

fn send(text: &str, cx: &mut App) -> serde_json::Value {
    open_surface(cx);
    let model = model(cx);
    model.update(cx, |model, cx| model.add_text(text, cx));
    model.read(cx).status(cx)
}

fn bar_view(palette: &MandaraPalette, _: &mut Window, _: &mut App) -> AnyElement {
    icon("message", crate::style::bar_icon(BAR_ICON_PX), palette.on_surface).into_any_element()
}

pub fn register(r: &mut PluginRegistry) {
    r.register(
        PluginManifest::builtin(ID, tk("Bubble chat"), tk("What you type, in floating chat bubbles that keep the keyboard without taking it from your window"), Some(Zone::Right)).opt_in(),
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

    r.command(ID, CommandSpec::new("bubble toggle", tk("Open the bubble chat focused, or close it"), |_, cx| Ok(toggle(cx))).example("bubble toggle"));
    r.command(ID, CommandSpec::new("bubble show", tk("Open the bubble chat with the keyboard"), |_, cx| Ok(show(cx))).example("bubble show"));
    r.command(ID, CommandSpec::new("bubble preview", tk("Show sample bubbles without taking the keyboard"), |_, cx| Ok(preview(cx))).example("bubble preview"));
    r.command(ID, CommandSpec::new("bubble hide", tk("Close the bubble chat"), |_, cx| Ok(hide(cx))).example("bubble hide"));
    r.command(ID, CommandSpec::new("bubble focus", tk("Give the keyboard to the bubble chat (opening it if needed), or give it back"), |_, cx| Ok(toggle_focus(cx))).example("bubble focus"));
    r.command(ID, CommandSpec::new("bubble unfocus", tk("Give the keyboard back to your window, keeping the bubble on screen"), |_, cx| Ok(unfocus(cx))).example("bubble unfocus"));
    r.command(ID, CommandSpec::new("bubble clear", tk("Empty the bubble chat"), |_, cx| Ok(clear(cx))).example("bubble clear"));
    r.command(
        ID,
        CommandSpec::new("bubble send", tk("Add a line to the bubble chat"), |a, cx| {
            let text = a.rest(0);
            if text.trim().is_empty() {
                return Err(t("Type something to add").to_string());
            }
            Ok(send(&text, cx))
        })
        .arg(mandara_plugins::ArgSpec::required("text", mandara_plugins::ArgKind::String, tk("what to show")))
        .example("bubble send On my way!"),
    );
    r.command(ID, CommandSpec::new("bubble status", tk("Whether the bubble chat is open and focused, and its text (JSON)"), |_, cx| Ok(status(cx))));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, key_char: Option<&str>, shift: bool) -> Keystroke {
        let mut ks = Keystroke { key: name.into(), key_char: key_char.map(Into::into), modifiers: Default::default() };
        ks.modifiers.shift = shift;
        ks
    }

    fn type_text(draft: &mut Draft, text: &str, now: Instant) {
        for c in text.chars() {
            draft.push_char(c, now, Duration::from_secs(4), 8);
        }
    }

    #[test]
    fn typing_fills_one_bubble_and_a_pause_starts_another() {
        let now = Instant::now();
        let mut draft = Draft::default();
        type_text(&mut draft, "hello", now);
        assert_eq!(draft.lines().len(), 1);
        assert_eq!(draft.lines().back().map(|l| l.text.as_str()), Some("hello"));
        // A pause longer than the display duration starts a fresh bubble.
        let later = now + Duration::from_secs(5);
        draft.push_char('!', later, Duration::from_secs(4), 8);
        assert_eq!(draft.lines().len(), 2);
    }

    #[test]
    fn backspace_edits_then_steps_back() {
        let now = Instant::now();
        let mut draft = Draft::default();
        type_text(&mut draft, "ab", now);
        draft.new_line(8);
        type_text(&mut draft, "c", now);
        assert_eq!(draft.lines().len(), 2);
        for _ in 0..2 {
            assert!(draft.backspace(now));
        }
        assert_eq!(draft.lines().len(), 1);
        assert_eq!(draft.lines().back().map(|l| l.text.as_str()), Some("a"), "the empty bubble went and the previous one lost a character");
    }

    #[test]
    fn bubbles_cap_at_the_maximum() {
        let now = Instant::now();
        let mut draft = Draft::default();
        for _ in 0..12 {
            draft.push_char('x', now, Duration::from_secs(4), 3);
            draft.new_line(3);
        }
        assert!(draft.lines().len() <= 3);
    }

    #[test]
    fn expiry_keeps_the_newest_while_focused() {
        let now = Instant::now();
        let then = now - Duration::from_secs(10);
        let mut draft = Draft::default();
        draft.lines.push_back(Line::new("old".into(), then, 1));
        draft.lines.push_back(Line::new("new".into(), then, 2));
        assert!(draft.expire(now, Duration::from_secs(4), true));
        assert_eq!(draft.lines().len(), 1, "the newest stays while focused");
        assert!(draft.expire(now, Duration::from_secs(4), false));
        assert!(draft.is_empty());
    }

    #[test]
    fn command_modifiers_do_not_type() {
        let now = Instant::now();
        let mut draft = Draft::default();
        let mut ctrl = key("c", Some("c"), false);
        ctrl.modifiers.control = true;
        assert!(!draft.key(&ctrl, now, Duration::from_secs(4), 8));
        assert!(draft.is_empty());
    }

    #[test]
    fn enter_starts_a_bubble_and_shift_enter_breaks_the_line() {
        let now = Instant::now();
        let mut draft = Draft::default();
        type_text(&mut draft, "one", now);
        assert!(draft.key(&key("enter", None, false), now, Duration::from_secs(4), 8));
        assert_eq!(draft.lines().len(), 2);
        draft.push_char('a', now, Duration::from_secs(4), 8);
        assert!(draft.key(&key("enter", Some("\n"), true), now, Duration::from_secs(4), 8));
        assert_eq!(draft.lines().back().map(|l| l.text.as_str()), Some("a\n"));
    }

    #[test]
    fn settings_are_clamped() {
        let mut cfg = ShellConfig::default();
        let mut table = toml::Table::new();
        table.insert("opacity".into(), toml::Value::Float(9.0));
        table.insert("font_size".into(), toml::Value::Integer(400));
        table.insert("position".into(), toml::Value::String("nowhere".into()));
        cfg.plugins.settings.insert(ID.into(), table);
        let s = settings(&cfg);
        assert_eq!(s.opacity, OPACITY_RANGE.1);
        assert_eq!(s.font_size, FONT_SIZE_RANGE.1);
        assert_eq!(s.position(), Position::BottomRight, "an unknown position falls back");
    }

    #[test]
    fn every_position_round_trips() {
        for position in Position::ALL {
            assert_eq!(Position::from_id(position.id()), Some(position));
        }
    }

    #[test]
    fn extra_feature_tags_parse() {
        let expected: Vec<(String, u32)> = vec![("frac".into(), 1), ("sups".into(), 1), ("dlig".into(), 0), ("ss03".into(), 2), ("ordn".into(), 1)];
        assert_eq!(parse_features("frac, sups -dlig ss03=2 no +ordn"), expected);
        assert!(parse_features("").is_empty());
    }

    #[test]
    fn variations_send_only_changed_axes() {
        let mut cfg = ShellConfig::default();
        assert!(settings(&cfg).variations().is_empty(), "the font's own defaults send nothing");
        let mut table = toml::Table::new();
        table.insert("roundness".into(), toml::Value::Integer(100));
        table.insert("width".into(), toml::Value::Integer(75));
        cfg.plugins.settings.insert(ID.into(), table);
        let variations = settings(&cfg).variations();
        assert_eq!(variations.0.as_slice(), [("wdth".to_string(), 75.0), ("ROND".to_string(), 100.0)]);
    }

    #[test]
    fn font_features_follow_the_settings() {
        let cfg = ShellConfig::default();
        let plain = settings(&cfg);
        assert_eq!(plain.features().0.len(), 0);
        let mut cfg = ShellConfig::default();
        let mut table = toml::Table::new();
        table.insert("tabular_numbers".into(), toml::Value::Boolean(true));
        table.insert("slashed_zero".into(), toml::Value::Boolean(true));
        table.insert("stylistic_set".into(), toml::Value::String("ss02".into()));
        table.insert("ligatures".into(), toml::Value::Boolean(false));
        cfg.plugins.settings.insert(ID.into(), table);
        let tags: Vec<String> = settings(&cfg).features().0.iter().map(|(tag, _)| tag.clone()).collect();
        assert_eq!(tags, ["tnum", "zero", "ss02", "liga", "calt"]);
    }
}
