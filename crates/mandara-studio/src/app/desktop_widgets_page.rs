//! Studio → Desktop → Widgets: add, arrange and style the widgets on the
//! desktop (`[desktop.widgets]`).
//!
//! * The preview is a scaled display: the wallpaper's thumbnail with every
//!   widget drawn by the shell's own painters. Each widget is its own
//!   picture ([`mandara_ui::backdrop::widgets::preview_layer`]), so dragging
//!   one only moves its picture: nothing is repainted or written while the
//!   pointer moves, and the config is written once, on release, when the
//!   widget re-anchors to the nearest of the nine anchors. A setting
//!   repaints only the widget it belongs to.
//! * The gallery lists the widget kinds of the desktop widget plugins that
//!   are on (the registry's [`mandara_plugins::DesktopWidgetType`]s,
//!   third-party plugins' too), with live thumbnails from the same
//!   painters.
//! * Sliders write at most once per frame (`slider_model::next_frame`):
//!   a fast mouse sends many pointer events a frame, each one used to copy,
//!   compare, serialise and mirror the whole config.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, AppContext as _, Bounds, ClickEvent, Context, Entity, FontWeight, Global, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, RenderImage,
    SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, img, prelude::FluentBuilder as _, px,
};
use mandara_config::ShellConfig;
use mandara_config::desktop_cards::{self as dc, PluginCardOptions};
use mandara_config::desktop_widgets::{
    self as dw, Align, Anchor, Chrome, ClockFace, Depth, DesktopWidget, DesktopWidgetsConfig, Effect, FontRole, Placement, Plate, PlateShape, RingProgress, ShadowKind, Tone, WeatherLayout, WidgetKind, ranges,
};
use mandara_config::widget_kinds::ranges as kr;
use mandara_config::widget_settings::{Alignment, TextControls as _};
use mandara_config::widget_style::ranges as style;
use mandara_core::{FrameClock, SpringConfig, SpringValue, ToGpui};
use mandara_i18n::{t, tf, tk, tr};
use mandara_plugins::{DesktopWidgetType, PluginRegistry};
use mandara_theme::MandaraPalette;
use mandara_ui::backdrop::paint::FontNames;
use mandara_ui::backdrop::widgets::{PreviewLayer, render_image};
use mandara_ui::bidi::Bidi as _;
use mandara_ui::desktop_plugins::{self as dp, face_label};
use mandara_ui::lock::paint::TextPainter;
use mandara_ui::state::update_config;

use super::StudioView;
use super::choice::{ChoiceItem, WIDGET_CHOICE, placed};
use super::compositor_page::{button, card, group_title, tip};
use super::font_picker::FontSelect;
use super::launcher_page::page_section;
use super::themes_page::section_head;
use crate::tokens::*;
use mandara_ui::style::ClipRounded as _;

/// The preview is 16:9 like a screen, at most this wide…
const PREVIEW_W_PX: f32 = 640.0;
const PREVIEW_ASPECT: f32 = 9.0 / 16.0;
/// …and rendered at this many physical pixels per preview pixel (crisp on
/// HiDPI).
const PREVIEW_DENSITY: f32 = 2.0;
/// Gallery tiles: an even grid of identical tiles (the picture's aspect,
/// two clamped lines of name), and the display they are rendered on (the
/// widget is shown at a scale that fills the tile).
const TILE_GRID: CardGrid = CardGrid { min_w: 180.0, max_w: 240.0, gap: SPACE_12_PX };
const TILE_ASPECT: f32 = 3.0 / 4.0;
const TILE_PAD_PX: f32 = SPACE_8_PX;
const TILE_LABEL_LINES: usize = 2;
/// The name is label-large (14 px) at its 19 px leading.
const TILE_LABEL_SIZE_PX: f32 = TEXT_14_PX;
const TILE_LABEL_H_PX: f32 = LEADING_19_PX * TILE_LABEL_LINES as f32;
/// Bound unusual display scales while retaining at least 2× raster density.
const TILE_MAX_DENSITY: f32 = 4.0;
/// A style's picture in a widget's Style row (the same rendering, smaller).
const STYLE_TILE_W_PX: f32 = 104.0;
const STYLE_TILE_H_PX: f32 = 58.0;
/// Opacity of the box outlines of unselected widgets on the preview.
const BOX_ALPHA: f32 = 0.35;
/// Opacity of a switched-off widget's chip.
const DISABLED_OPACITY: f32 = 0.55;
/// The placed widgets' list beside the preview: its narrowest, and each row.
const LIST_MIN_W_PX: f32 = DIM_240_PX;
const LIST_ROW_H_PX: f32 = DIM_44_PX;
/// The label column of the editor's rows.
const ROW_LABEL_W_PX: f32 = DIM_150_PX;
/// Track width of the sliders.
const TRACK_W_PX: f32 = DIM_220_PX;
/// The widest the widget settings sheet grows: one settings measure (the
/// plugin settings modal's), so its rows keep a readable measure on
/// ultra-wide windows instead of stretching the label away from the control.
const EDITOR_MAX_W_PX: f32 = 760.0;
/// Height of a face tab in the widget settings sheet.
const EDITOR_TAB_H_PX: f32 = DIM_40_PX;
/// The settings sheet's entrance: lively, a touch of overshoot, like the
/// plugin modal's appear spring.
const SHEET_OPEN_SPRING: SpringConfig = SpringConfig::new(420.0, 30.0, 1.0);
/// The sheet's exit: critically damped at this stiffness, so it never
/// flashes back past zero while fading out.
const SHEET_EXIT_STIFFNESS: f32 = 520.0;
/// How far the sheet rises while it fades in or out.
const SHEET_RISE_PX: f32 = 22.0;
/// How far a face rises while it fades in on a tab or widget change.
const FACE_RISE_PX: f32 = 10.0;
/// Seconds per minute: clocks in the preview are repainted with the minute.
const SECS_PER_MINUTE: i64 = 60;
/// One widget's picture on the preview, and the key it was painted for.
struct Layer {
    key: u64,
    image: Arc<RenderImage>,
    geom: PreviewLayer,
}

/// One face of a widget's settings sheet: its settings behind one tab at a
/// time, instead of every card stacked on one endless page.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
enum EditorTab {
    #[default]
    Place,
    Look,
    Shape,
    Content,
}

impl EditorTab {
    /// The face's name (`t` translates it). Marked with `tk` so the i18n
    /// dump still collects the keys although they are not `t` literals here.
    fn title(self) -> &'static str {
        match self {
            EditorTab::Place => tk("Place"),
            EditorTab::Look => tk("Look"),
            EditorTab::Shape => tk("Shape and frame"),
            EditorTab::Content => tk("Content"),
        }
    }

    /// Stable element-id part.
    fn slug(self) -> &'static str {
        match self {
            EditorTab::Place => "place",
            EditorTab::Look => "look",
            EditorTab::Shape => "shape",
            EditorTab::Content => "content",
        }
    }
}

/// The page's state (kept across renders; one Studio process).
struct PageState {
    selected: Option<String>,
    drag: Option<Drag>,
    painter: Option<TextPainter>,
    /// Each gallery kind's tile (by kind key) and the key it was painted for.
    tiles: HashMap<String, (u64, Arc<RenderImage>)>,
    density: f32,
    /// Each painted widget's picture, by widget id.
    layers: HashMap<String, Layer>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The wallpaper's thumbnail `(wallpaper, thumbnail)`; one that failed
    /// isn't tried again until the wallpaper changes.
    thumb: Option<(PathBuf, PathBuf)>,
    thumb_failed: Option<PathBuf>,
    thumb_loading: bool,
    /// The font picker of the selected widget's own font.
    font_select: Option<(String, Entity<FontSelect>)>,
    /// The room the editor's choices get beside their labels and under
    /// them (`None`: unbounded, a line).
    choice_room: Option<(f32, f32)>,
    /// The selected widget's settings sheet is open (in place of the
    /// preview, list and gallery; Back or Esc closes it).
    editing: bool,
    /// The sheet face showing.
    tab: EditorTab,
    /// Where the master page was scrolled to when the sheet opened,
    /// restored when it closes (`(x, y)` in px).
    list_scroll: Option<(f32, f32)>,
    /// The sheet's appear motion (0 → 1 in, critically damped back out);
    /// kept mounted while it animates out.
    sheet: SpringValue<f32>,
    sheet_clock: FrameClock,
    /// The sheet's target: `true` opening/open, `false` closing.
    sheet_open: bool,
    /// The active face's appear motion, restarted on every face change.
    face: SpringValue<f32>,
    face_clock: FrameClock,
}

impl Default for PageState {
    fn default() -> Self {
        Self {
            selected: None,
            drag: None,
            painter: None,
            tiles: HashMap::new(),
            density: 0.0,
            layers: HashMap::new(),
            bounds: Default::default(),
            thumb: None,
            thumb_failed: None,
            thumb_loading: false,
            font_select: None,
            choice_room: None,
            editing: false,
            tab: EditorTab::default(),
            list_scroll: None,
            sheet: SpringValue::new(0.0, SHEET_OPEN_SPRING),
            sheet_clock: FrameClock::new(),
            sheet_open: false,
            face: SpringValue::new(0.0, SHEET_OPEN_SPRING),
            face_clock: FrameClock::new(),
        }
    }
}

impl Global for PageState {}

/// A widget being dragged: where the pointer holds its box, the box's size
/// (preview px) and where it is now (written on release).
#[derive(Clone)]
struct Drag {
    id: String,
    grab: (f32, f32),
    size: (f32, f32),
    place: Placement,
}

fn key(v: impl std::fmt::Debug) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{v:?}").hash(&mut h);
    h.finish()
}

/// The shell's families as installed (the configured names fall back).
fn fonts(cx: &gpui::App) -> FontNames {
    FontNames::from(&mandara_ui::fonts::fonts(cx))
}

/// Applies `f` to widget `id` (migrating an old config first) and keeps
/// the depth clock's `[wallpaper]` keys in step.
fn edit(cx: &mut gpui::App, id: &str, f: impl FnOnce(&mut DesktopWidget) + 'static) {
    let id = id.to_string();
    update_config(cx, move |c| {
        dw::migrate_depth_clock(c);
        if let Some(w) = c.desktop.widgets.get_mut(&id) {
            f(w);
        }
        dw::sync_depth_clock(c);
    });
}

/// Adds `widgets` on top; returns the last one's id (to select it).
fn add(cx: &mut gpui::App, widgets: Vec<DesktopWidget>) -> Option<String> {
    let last = Rc::new(std::cell::RefCell::new(None::<String>));
    let out = last.clone();
    update_config(cx, move |c| {
        dw::migrate_depth_clock(c);
        for w in widgets {
            if let Some(id) = c.desktop.widgets.add_new(w) {
                *out.borrow_mut() = Some(id);
            }
        }
        dw::sync_depth_clock(c);
    });
    last.take()
}

// ── Labels ───────────────────────────────────────────────────────────────

/// A widget's name in the list.
fn widget_label(w: &DesktopWidget, cx: &gpui::App) -> String {
    match &w.kind {
        WidgetKind::Clock(c) => tr(face_label(c.face)),
        // A plugin's widget: its kind's name.
        WidgetKind::Card(c) if dc::parse_plugin_card(&c.card).is_some() => {
            let (plugin, id) = dc::parse_plugin_card(&c.card).unwrap_or_default();
            cx.try_global::<PluginRegistry>().and_then(|r| r.desktop_widget_type(&format!("{plugin}/{id}"))).map(|t| mandara_ui::desktop_menu::widget_type_name(t, cx)).unwrap_or_else(|| id.to_string())
        }
        _ => tr(dp::label(w).0),
    }
}

const ANCHOR_GLYPHS: [&str; 9] = ["↖", "↑", "↗", "←", "•", "→", "↙", "↓", "↘"];
const TONES: [(Tone, &str); 4] = [(Tone::Auto, tk("Automatic")), (Tone::OnSurface, tk("Text colour")), (Tone::Accent, tk("Accent")), (Tone::Custom, tk("Custom"))];
const FONTS: [(FontRole, &str); 6] =
    [(FontRole::Widgets, tk("Automatic")), (FontRole::Display, tk("Display")), (FontRole::Ui, tk("Interface")), (FontRole::Arabic, tk("Arabic")), (FontRole::Mono, tk("Monospace")), (FontRole::Custom, tk("Choose…"))];
const EFFECTS: [(Effect, &str); 3] = [(Effect::None, tk("None")), (Effect::Shadow, tk("Shadow")), (Effect::Glow, tk("Glow"))];
const ALIGNS: [(Align, &str); 4] = [(Align::Auto, tk("With the anchor")), (Align::Start, tk("Start")), (Align::Center, tk("Centre")), (Align::End, tk("End"))];
const PLATES: [(Plate, &str); 3] = [(Plate::None, tk("None")), (Plate::Glass, tk("Glass")), (Plate::Solid, tk("Solid"))];
const SHAPES: [(PlateShape, &str); 10] = [
    (PlateShape::Rect, tk("Rectangle")),
    (PlateShape::Circle, tk("Circle")),
    (PlateShape::Squircle, tk("Squircle")),
    (PlateShape::Cookie, tk("Cookie")),
    (PlateShape::Flower, tk("Flower")),
    (PlateShape::Pentagon, tk("Pentagon")),
    (PlateShape::Chamfer, tk("Chamfer")),
    (PlateShape::Stadium, tk("Stadium")),
    (PlateShape::Skew, tk("Slanted")),
    (PlateShape::Deckle, tk("Torn paper")),
];
const DIAL_MARKS: [(dw::DialMarks, &str); 4] = [(dw::DialMarks::None, tk("None")), (dw::DialMarks::Dots, tk("Dots")), (dw::DialMarks::Ticks, tk("Ticks")), (dw::DialMarks::Numbers, tk("Numbers"))];
const HANDS: [(dw::HandStyle, &str); 3] = [(dw::HandStyle::Classic, tk("Classic")), (dw::HandStyle::Fill, tk("Blade")), (dw::HandStyle::Hollow, tk("Hollow"))];
const SECONDS_STYLES: [(dw::SecondsStyle, &str); 2] = [(dw::SecondsStyle::Hand, tk("Hand")), (dw::SecondsStyle::Dot, tk("Dot"))];
const DATE_STYLES: [(dw::DateStyle, &str); 4] = [(dw::DateStyle::Under, tk("Under the dial")), (dw::DateStyle::Bubble, tk("Bubble")), (dw::DateStyle::Box, tk("Box")), (dw::DateStyle::Pill, tk("Date and weather pills"))];
const SHADOWS: [(ShadowKind, &str); 3] = [(ShadowKind::None, tk("None")), (ShadowKind::Soft, tk("Soft")), (ShadowKind::Hard, tk("Hard"))];
const CHROMES: [(Chrome, &str); 4] = [(Chrome::None, tk("None")), (Chrome::Window, tk("Window")), (Chrome::Tape, tk("Washi tape")), (Chrome::Polaroid, tk("Polaroid"))];

// ── Page ─────────────────────────────────────────────────────────────────

type Set<T> = Rc<dyn Fn(&mut DesktopWidget, T)>;

impl StudioView {
    /// Opens Desktop → Widgets with the widget `id`'s settings sheet open
    /// (`mandara studio desktop/widgets/<id>`, or the former
    /// `desktop-widgets/<id>`: an empty widget's "Set up in Studio" button).
    pub fn show_desktop_widget(&mut self, id: &str, cx: &mut Context<Self>) {
        self.show_desktop_tab(super::desktop_page::DesktopTab::Widgets, cx);
        if !cx.has_global::<PageState>() {
            cx.set_global(PageState::default());
        }
        // A deep link lands in the sheet itself, at its top (Place).
        self.content_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        let s = cx.global_mut::<PageState>();
        s.selected = Some(id.to_string());
        s.editing = true;
        s.sheet_open = true;
        s.sheet = SpringValue::new(0.0, SHEET_OPEN_SPRING);
        s.face = SpringValue::new(0.0, SHEET_OPEN_SPRING);
        s.tab = EditorTab::Place;
        s.list_scroll = None;
        cx.notify();
    }

    /// Opens `id`'s settings sheet in place of the master page (preview,
    /// list and gallery): the page's scroll is remembered once, the sheet
    /// starts at its top on Place, and Back or Esc returns to the list
    /// exactly where it was left.
    pub(super) fn open_widget_editor(&mut self, id: &str, cx: &mut Context<Self>) {
        let s = cx.global_mut::<PageState>();
        if !s.editing {
            let o = self.content_scroll.offset();
            s.list_scroll = Some((f32::from(o.x), f32::from(o.y)));
        }
        s.selected = Some(id.to_string());
        s.editing = true;
        s.sheet_open = true;
        s.sheet = SpringValue::new(0.0, SHEET_OPEN_SPRING);
        s.face = SpringValue::new(0.0, SHEET_OPEN_SPRING);
        s.tab = EditorTab::Place;
        self.content_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        cx.notify();
    }

    /// Starts closing the settings sheet: its exit animation runs, and the
    /// sheet unmounts in `desktop_widgets_page` once faded out, restoring
    /// the list's scroll there. `false` when no sheet is open.
    pub(super) fn close_widget_editor(&mut self, cx: &mut Context<Self>) -> bool {
        if !cx.has_global::<PageState>() || !cx.global::<PageState>().editing {
            return false;
        }
        let s = cx.global_mut::<PageState>();
        // Already closing: the exit is running, don't restart it.
        if !s.sheet_open {
            return true;
        }
        s.sheet_open = false;
        s.sheet.set_config(SpringConfig::critical(SHEET_EXIT_STIFFNESS));
        cx.notify();
        true
    }

    /// Steps to the neighbouring widget in the list, keeping the sheet's
    /// face open (a face the neighbour hasn't got falls back to Place).
    pub(super) fn step_widget(&mut self, id: &str, dir: i32, cx: &mut Context<Self>) {
        let cfg = mandara_ui::state::config(cx).read(cx).snapshot();
        let items = &cfg.desktop.widgets.items;
        let Some(at) = items.iter().position(|w| w.id == id) else { return };
        let Some(next) = step_index(at, dir, items.len()) else { return };
        let s = cx.global_mut::<PageState>();
        s.selected = Some(items[next].id.clone());
        s.face = SpringValue::new(0.0, SHEET_OPEN_SPRING);
        self.content_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        cx.notify();
    }

    /// Esc from a widget's settings sheet back to its list — but only once
    /// whatever sits above the sheet has had its own Esc: a focused text
    /// field leaves first (Esc commits and blurs it), and a plugin modal
    /// or plugin tab keeps the key. `false`: the key wasn't consumed here.
    pub(super) fn widget_editor_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.section != crate::registry::Section::Desktop || self.desktop_tab != super::desktop_page::DesktopTab::Widgets {
            return false;
        }
        if self.modal_open() || super::page_tabs::plugin_tab_active("desktop-tabs", cx) {
            return false;
        }
        if !cx.has_global::<PageState>() || !cx.global::<PageState>().editing {
            return false;
        }
        let field_focused = self.search.read(cx).is_focused(window)
            || self.icon_search.read(cx).is_focused(window)
            || self.icon_path.read(cx).is_focused(window)
            || self.fields.values().any(|f| f.read(cx).is_focused(window))
            || self.list_fields.values().any(|f| f.read(cx).is_focused(window));
        if field_focused {
            return false;
        }
        self.close_widget_editor(cx)
    }

    /// Preview the configured widgets and offer styles from enabled plugins.
    pub(super) fn desktop_widgets_page(&mut self, cfg: &ShellConfig, p: &MandaraPalette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !cx.has_global::<PageState>() {
            cx.set_global(PageState::default());
        }
        cx.global_mut::<PageState>().density = window.scale_factor();
        let mut cfg = cfg.clone();
        dw::migrate_depth_clock(&mut cfg);
        let items = cfg.desktop.widgets.items.clone();
        let selected = cx.global::<PageState>().selected.clone().filter(|id| items.iter().any(|w| w.id == *id));
        // The sheet and its active face spring in (and the sheet out,
        // critically damped) while the editor is mounted.
        if cx.global::<PageState>().editing {
            let reduce = cfg.motion.reduce_motion;
            let mut moving;
            {
                let s = cx.global_mut::<PageState>();
                s.sheet.set_instant(reduce);
                s.sheet.set_target(if s.sheet_open { 1.0 } else { 0.0 });
                let dt = s.sheet_clock.tick(std::time::Instant::now());
                moving = s.sheet.step(dt);
                if !moving {
                    s.sheet_clock.idle();
                }
            }
            {
                let s = cx.global_mut::<PageState>();
                s.face.set_instant(reduce);
                s.face.set_target(1.0);
                let dt = s.face_clock.tick(std::time::Instant::now());
                let face_moving = s.face.step(dt);
                if !face_moving {
                    s.face_clock.idle();
                }
                moving = moving || face_moving;
            }
            if moving {
                window.request_animation_frame();
            }
            // Faded out: unmount here (once — `editing` now false), and
            // give the master page back the scroll it had when the sheet
            // opened.
            if !cx.global::<PageState>().sheet_open && cx.global::<PageState>().sheet.value() <= f32::EPSILON {
                let saved = cx.global_mut::<PageState>().list_scroll.take();
                cx.global_mut::<PageState>().editing = false;
                if let Some((x, y)) = saved {
                    self.content_scroll.set_offset(gpui::point(px(x), px(y)));
                }
                cx.notify();
            }
        }
        // Editing replaces the master page below; a widget that went away
        // (removed, or a stale deep link) falls back to it — at once, since
        // there is no widget left to fade out — with the list's scroll back.
        if cx.global::<PageState>().editing && selected.is_none() {
            let saved = cx.global_mut::<PageState>().list_scroll.take();
            cx.global_mut::<PageState>().editing = false;
            if let Some((x, y)) = saved {
                self.content_scroll.set_offset(gpui::point(px(x), px(y)));
            }
        }
        if cx.global::<PageState>().editing
            && let Some(w) = selected.as_ref().and_then(|id| items.iter().find(|w| &w.id == id))
        {
            return self.widget_detail(w, &items, &cfg, p, &mandara_ui::fonts::fonts(cx).display.clone(), cx);
        }
        let display = mandara_ui::fonts::fonts(cx).display.clone();
        let preview = self.widgets_preview(&cfg, p, cx);
        let gallery = self.widgets_gallery(&cfg, p, &display, cx);
        let list = self.widgets_list(&items, selected.as_deref(), p, cx);
        // Arrange them on the desktop itself (also: right-click the desktop → Edit desktop).
        let edit_here = button("widgets-edit-on-desktop", "pencil", t("Edit on desktop"), true, p).on_click(|_, _, cx| mandara_ui::desktop_edit::enter(cx)).tooltip(tip(t("Or right-click the desktop and choose Edit desktop"), p));
        let hero = page_section(
            section_head(t("Desktop widgets"), t("Clocks, weather and more on the wallpaper — behind its subject or in front. Each kind comes from a plugin; nothing runs until you add one."), vec![edit_here.into_any_element()], display.clone(), p),
            [card(p)
                .child(div().row().flex_wrap().cross_start().gap(px(SPACE_18_PX)).child(preview).child(div().flex_1().min_w(px(LIST_MIN_W_PX)).child(list)))
                .child(div().row().items_center().gap(px(SPACE_8_PX)).child(mandara_ui::icons::icon("pointer", ICON_12_PX, p.on_surface_variant)).child(div().flex_1().min_w(px(0.0)).text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(t("Or right-click the desktop and choose Edit desktop")))))
                .into_any_element()],
        );
        div().row().flex_col().gap(px(PAGE_SECTION_GAP_PX)).child(hero).child(gallery).into_any_element()
    }

    /// Starts loading the wallpaper's thumbnail (once per wallpaper; a
    /// failed one isn't retried).
    fn load_thumb(&mut self, cfg: &ShellConfig, cx: &mut Context<Self>) {
        let w = &cfg.wallpaper;
        let wall = mandara_config::desktop::effective_wallpaper(w.path.as_ref(), &w.variants, cfg.displays.primary.as_deref(), cfg.theme.mode.is_dark());
        let s = cx.global::<PageState>();
        let Some(path) = wall else { return };
        let have = s.thumb.as_ref().is_some_and(|(w, _)| *w == path);
        if have || s.thumb_loading || s.thumb_failed.as_ref() == Some(&path) {
            return;
        }
        cx.global_mut::<PageState>().thumb_loading = true;
        let task = cx.background_executor().spawn(async move {
            let made = mandara_ui::wallpaper::thumbnail(&path);
            (path, made.ok())
        });
        cx.spawn(async move |this, cx| {
            let (path, thumb) = task.await;
            let _ = this.update(cx, |_, cx| {
                let s = cx.global_mut::<PageState>();
                s.thumb_loading = false;
                match thumb {
                    Some(t) => s.thumb = Some((path, t)),
                    None => s.thumb_failed = Some(path),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Paints the pictures of the widgets that changed (and drops those of
    /// widgets that went away).
    fn refresh_layers(&mut self, painted: &[DesktopWidget], frame: (u32, u32), cx: &mut Context<Self>) {
        let primary = mandara_core::theme_entity(cx).read(cx).target().primary;
        let fonts = fonts(cx);
        let minute = chrono::Local::now().timestamp().div_euclid(SECS_PER_MINUTE);
        let lang = mandara_i18n::language();
        let mut retired = Vec::new();
        let s = cx.global_mut::<PageState>();
        s.layers.retain(|id, layer| {
            let keep = painted.iter().any(|w| w.id == *id);
            if !keep {
                retired.push(layer.image.clone());
            }
            keep
        });
        for w in painted {
            let k = key((mandara_ui::backdrop::widgets::content_key(w), primary.to_rgba8(), &fonts, lang, frame, minute));
            if s.layers.get(&w.id).is_some_and(|l| l.key == k) {
                continue;
            }
            let text = s.painter.get_or_insert_with(TextPainter::new);
            text.set_arabic_font(&fonts.arabic);
            match mandara_ui::backdrop::widgets::preview_layer(w, frame, &fonts, primary, text) {
                Some((rgba, geom)) => {
                    let image = render_image(rgba);
                    if let Some(old) = s.layers.insert(w.id.clone(), Layer { key: k, image, geom }) {
                        retired.push(old.image);
                    }
                }
                None => {
                    if let Some(old) = s.layers.remove(&w.id) {
                        retired.push(old.image);
                    }
                }
            }
        }
        if let Some(text) = s.painter.as_mut() {
            text.release_glyphs();
        }
        // Replaced pictures leave the GPU atlas at once.
        for image in retired {
            cx.drop_image(image, None);
        }
    }

    fn widgets_preview(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let (pw, ph) = (PREVIEW_W_PX, PREVIEW_W_PX * PREVIEW_ASPECT);
        let frame = ((pw * PREVIEW_DENSITY) as u32, (ph * PREVIEW_DENSITY) as u32);
        let frame_f = (frame.0 as f32, frame.1 as f32);
        self.load_thumb(cfg, cx);
        let painted: Vec<DesktopWidget> = cfg.desktop.widgets.items.iter().filter(|w| w.enabled && w.kind.on_wallpaper_plane() && dp::shows(w, cfg, cx)).cloned().collect();
        self.refresh_layers(&painted, frame, cx);
        let s = cx.global::<PageState>();
        let thumb = s.thumb.as_ref().map(|(_, t)| t.clone());
        let (selected, drag, bounds) = (s.selected.clone(), s.drag.clone(), s.bounds.clone());
        let mut pictures = Vec::new();
        let mut boxes = Vec::new();
        for w in &painted {
            let Some(layer) = s.layers.get(&w.id) else { continue;
            };
            // A dragged widget is drawn where the pointer has it.
            let place = drag.as_ref().filter(|d| d.id == w.id).map_or(&w.place, |d| &d.place);
            let (x, y) = layer.geom.at(place, frame_f);
            let r = &layer.geom.rect;
            let (lx, ly, lw, lh) = (x / PREVIEW_DENSITY, y / PREVIEW_DENSITY, r.w as f32 / PREVIEW_DENSITY, r.h as f32 / PREVIEW_DENSITY);
            pictures.push(img(layer.image.clone()).absolute().left(px(lx)).top(px(ly)).w(px(lw)).h(px(lh)).into_any_element());
            let (ow, oh) = (layer.geom.outer.2 / PREVIEW_DENSITY, layer.geom.outer.3 / PREVIEW_DENSITY);
            let on = selected.as_deref() == Some(w.id.as_str());
            let (grab_id, grab_place) = (w.id.clone(), w.place.clone());
            boxes.push(
                div()
                    .id(SharedString::from(format!("dw-box-{}", w.id)))
                    .absolute()
                    .left(px(lx))
                    .top(px(ly))
                    .w(px(lw.max(DIM_8_PX)))
                    .h(px(lh.max(DIM_8_PX)))
                    .rounded(px(RADIUS_6_PX))
                    .border_1()
                    .border_color(if on { p.primary.hsla() } else { p.on_surface.with_alpha(BOX_ALPHA).hsla() })
                    .when(on, |el| el.bg(p.primary.with_alpha(ALPHA_8).hsla()))
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |_, e: &MouseDownEvent, _, cx| {
                            let b = cx.global::<PageState>().bounds.get();
                            let (px_, py_) = (f32::from(e.position.x - b.origin.x), f32::from(e.position.y - b.origin.y));
                            let (ox, oy) = grab_place.origin((pw, ph), (ow, oh));
                            let s = cx.global_mut::<PageState>();
                            s.selected = Some(grab_id.clone());
                            s.drag = Some(Drag { id: grab_id.clone(), grab: (px_ - ox, py_ - oy), size: (ow, oh), place: grab_place.clone() });
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .into_any_element(),
            );
        }
        div()
            .id("dw-preview")
            .relative()
            .w(px(pw))
            .h(px(ph))
            .flex_none()
            .rounded(px(RADIUS_14_PX))
            .overflow_hidden()
            .bg(p.surface_container_high.hsla())
            .child(canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {}).absolute().inset_0())
            .when_some(thumb, |el, t| {
                use gpui::StyledImage as _;
                el.child(img(t).absolute().inset_0().object_fit(gpui::ObjectFit::Cover))
            })
            .children(pictures)
            .children(boxes)
            .on_mouse_move(cx.listener(move |_, e: &MouseMoveEvent, _, cx| {
                // Only the picture moves: nothing is painted or written.
                let Some(mut d) = cx.global::<PageState>().drag.clone() else { return;
                };
                let b = cx.global::<PageState>().bounds.get();
                let left = f32::from(e.position.x - b.origin.x) - d.grab.0;
                let top = f32::from(e.position.y - b.origin.y) - d.grab.1;
                (d.place.x, d.place.y) = d.place.offset_for((pw, ph), d.size, (left, top));
                cx.global_mut::<PageState>().drag = Some(d);
                cx.notify();
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(move |_, _: &MouseUpEvent, _, cx| drop_drag(pw, ph, cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(move |_, _: &MouseUpEvent, _, cx| drop_drag(pw, ph, cx)))
            .into_any_element()
    }

    /// The picture of a gallery tile or of a style (painted kinds) by its
    /// `tile` key, cached.
    fn tile_image(&mut self, tile: &str, widgets: &[DesktopWidget], picture: (f32, f32), p: &MandaraPalette, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        if widgets.is_empty() || widgets.iter().any(|w| !w.kind.on_wallpaper_plane()) {
            return None;
        }
        let primary = p.primary;
        let size = tile_pixels(picture, cx.global::<PageState>().density);
        let fonts = fonts(cx);
        // Tiles that tell the time are painted again with the minute.
        let timed = widgets.iter().any(|w| {
            matches!(w.kind, WidgetKind::Clock(_) | WidgetKind::WorldClock(_) | WidgetKind::Countdown(_) | WidgetKind::Date(_) | WidgetKind::Sky(_))
        });
        let minute = timed.then(|| chrono::Local::now().timestamp().div_euclid(SECS_PER_MINUTE));
        let k = key((tile, size, primary.to_rgba8(), p.on_primary.to_rgba8(), p.on_surface.to_rgba8(), p.surface_dim.to_rgba8(), p.surface_container.to_rgba8(), &fonts, mandara_i18n::language(), minute));
        if let Some((_, img)) = cx.global::<PageState>().tiles.get(tile).filter(|(old, _)| *old == k) {
            return Some(img.clone());
        }
        let s = cx.global_mut::<PageState>();
        let text = s.painter.get_or_insert_with(TextPainter::new);
        text.set_arabic_font(&fonts.arabic);
        let rgba = if let [widget] = widgets {
            mandara_ui::backdrop::widgets::gallery::thumbnail(widget, size, &fonts, p, text)?
        } else {
            let shown: Vec<_> = widgets.iter().enumerate().map(|(i, widget)| {
                let mut widget = widget.clone();
                widget.id = format!("{tile}-{i}");
                widget
            }).collect();
            mandara_ui::backdrop::widgets::preview(&shown, size, &fonts, primary, text)?.0
        };
        text.release_glyphs();
        let image = render_image(rgba);
        // The tile it replaces leaves the GPU atlas.
        if let Some((_, old)) = s.tiles.insert(tile.to_string(), (k, image.clone())) {
            cx.drop_image(old, None);
        }
        Some(image)
    }

    /// Add a widget: the kinds of the plugins that are on, grouped by
    /// plugin, as identical tiles (the same picture size and two clamped
    /// lines of name in every language) on an even grid.
    fn widgets_gallery(&mut self, cfg: &ShellConfig, p: &MandaraPalette, display: &SharedString, cx: &mut Context<Self>) -> AnyElement {
        let fit = super::grid::fit(self.page.column_w, TILE_GRID);
        let pic_w = (fit.card_w - 2.0 * TILE_PAD_PX).max(0.0);
        let pic_h = (pic_w * TILE_ASPECT).floor();
        let kinds: Vec<DesktopWidgetType> = cx.try_global::<PluginRegistry>().map(|r| r.enabled_desktop_widgets(&cfg.plugins).cloned().collect()).unwrap_or_default();
        let has_depth = cfg.desktop.widgets.items.iter().any(|w| matches!(&w.kind, WidgetKind::Clock(c) if c.face.depth_style().is_some()));
        // Grouped by the plugin that offers them, in registration order.
        let mut groups: Vec<(String, Vec<AnyElement>)> = Vec::new();
        for t in kinds {
            let widgets = (t.make)();
            // One depth clock at a time.
            if has_depth && widgets.iter().any(|w| matches!(&w.kind, WidgetKind::Clock(c) if c.face.depth_style().is_some())) {
                continue;
            }
            let tile = self.tile_image(&t.key(), &widgets, (pic_w, pic_h), p, cx);
            let label = mandara_ui::desktop_menu::widget_type_name(&t, cx);
            // Already on the desktop (one widget, same settings): the tile
            // selects it instead of stacking an identical copy on top.
            let existing = match widgets.as_slice() {
                [only] => cfg.desktop.widgets.find_same(&only.kind).map(|w| w.id.clone()),
                _ => None,
            };
            let on_desktop = existing.is_some();
            // Pictures painted from sample data say so.
            let example = widgets.iter().any(|widget| mandara_ui::backdrop::widgets::gallery::info::has_sample(&widget.kind));
            let glyph = mandara_ui::desktop_menu::icon_named(&t.icon);
            let el = div()
                .id(SharedString::from(format!("dw-add-{}", t.key())))
                .w_full()
                .h(px(2.0 * TILE_PAD_PX + pic_h + SPACE_8_PX + TILE_LABEL_H_PX))
                .p(px(TILE_PAD_PX))
                .clip_rounded()
                .rounded(px(SHAPE_XL_PX))
                // Containment by tone, not a hairline: the tile lifts one
                // surface step on hover and tightens its corners while
                // pressed, like every M3E pressable.
                .bg(if on_desktop { p.primary_container.hsla() } else { p.surface_container_low.hsla() })
                .when(!on_desktop, |el| el.hover(|s| s.bg(p.surface_container_high.hsla())))
                .active(|s| s.rounded(px(SHAPE_MD_PX)))
                .row()
                .flex_col()
                .gap(px(SPACE_8_PX))
                .cursor_pointer()
                .child(
                    div()
                        .flex_none()
                        .w(px(pic_w))
                        .h(px(pic_h))
                        .relative()
                        // Concentric with the tile: its radius less the padding.
                        .rounded(px(mandara_ui::style::concentric(SHAPE_XL_PX, TILE_PAD_PX)))
                        .overflow_hidden()
                        .bg(p.surface_dim.hsla())
                        .row()
                        .items_center()
                        .justify_center()
                        .when_some(tile.clone(), |el, t| {
                            use gpui::StyledImage as _;
                            el.child(img(t).absolute().top_0().left_0().w(px(pic_w)).h(px(pic_h)).object_fit(gpui::ObjectFit::Contain))
                        })
                        // Cards are live views: their tile shows their icon.
                        .when(tile.is_none(), |el| {
                            el.child(mandara_ui::icons::icon(glyph, ICON_26_PX, p.primary))
                        })
                        // Pictures painted from sample data say so, on the
                        // picture so the name keeps the whole label width.
                        .when(example, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .bottom(px(SPACE_4_PX))
                                    .inset_start(px(SPACE_4_PX))
                                    .h(px(DIM_18_PX))
                                    .px(px(SPACE_6_PX))
                                    .rounded_full()
                                    .row()
                                    .items_center()
                                    .bg(p.surface_container_high.hsla())
                                    .text_color(p.on_surface_variant.hsla())
                                    .text_size(px(TEXT_10_PX))
                                    .child(mandara_i18n::t("Preview")),
                            )
                        })
                        .when(on_desktop, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .top(px(SPACE_4_PX))
                                    .inset_end(px(SPACE_4_PX))
                                    .h(px(DIM_20_PX))
                                    .px(px(SPACE_4_PX))
                                    .rounded_full()
                                    .row()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(SPACE_4_PX))
                                    .bg(p.primary.hsla())
                                    .child(mandara_ui::icons::icon("check", ICON_11_PX, p.on_primary)),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_none()
                        .h(px(TILE_LABEL_H_PX))
                        .px(px(SPACE_4_PX))
                        .overflow_hidden()
                        .row()
                        .cross_start()
                        .child(div().flex_1().min_w_0()
                            .text_size(px(TILE_LABEL_SIZE_PX)).line_height(px(LEADING_19_PX))
                            .line_clamp(TILE_LABEL_LINES)
                            .text_color(if on_desktop { p.primary.hsla() } else { p.on_surface.hsla() })
                            .child(mandara_ui::bidi::paragraph(if on_desktop { tf("{name} · on the desktop", &[("name", &label)]) } else { label }))),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let id = match &existing {
                        Some(id) => Some(id.clone()),
                        None => add(cx, widgets.clone()),
                    };
                    if let Some(id) = id {
                        this.open_widget_editor(&id, cx);
                    }
                }))
                .into_any_element();
            let plugin_name = cx.try_global::<PluginRegistry>().and_then(|r| r.get(&t.plugin)).map(|f| f.manifest.display_name()).unwrap_or_else(|| t.plugin.clone());
            match groups.iter_mut().find(|(n, _)| *n == plugin_name) {
                Some((_, tiles)) => tiles.push(el),
                None => groups.push((plugin_name, vec![el])),
            }
        }
        let full = cfg.desktop.widgets.items.len() >= ranges::MAX_WIDGETS;
        // No widget kind at all (every desktop widget plugin is off): a
        // designed empty state, not a blank page under the header.
        let groups = if groups.is_empty() {
            vec![empty_state(p)]
        } else {
            groups
                .into_iter()
                .map(|(name, tiles)| {
                    let count = tiles.len();
                    div()
                        .row()
                        .flex_col()
                        .gap(px(SPACE_10_PX))
                        .child(
                            div()
                                .px(px(SPACE_4_PX))
                                .row()
                                .items_center()
                                .gap(px(SPACE_8_PX))
                                .child(div().text_size(px(M3_EYEBROW_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary.hsla()).child(mandara_ui::bidi::paragraph(name)))
                                .child(crate::app::expressive::badge(count.to_string(), p.surface_container_high, p.on_surface_variant)),
                        )
                        .child(fit.render(tiles))
                        .into_any_element()
                })
                .collect()
        };
        // Full: an attention banner above the gallery, not a vanished title.
        let full_note = full.then(|| {
            div()
                .rounded(px(SHAPE_LG_PX))
                .bg(p.urgent_coral.with_alpha(ALPHA_12).hsla())
                .px(px(SPACE_16_PX))
                .py(px(SPACE_12_PX))
                .row()
                .items_center()
                .gap(px(SPACE_10_PX))
                .child(mandara_ui::icons::icon("info", ICON_15_PX, p.urgent_coral))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(TEXT_12_5_PX))
                        .line_height(px(LEADING_17_PX))
                        .text_color(p.on_surface.hsla())
                        .child(mandara_ui::bidi::paragraph(t("The list is full — remove a widget to add another"))),
                )
                .into_any_element()
        });
        page_section(
            section_head(
                t("Add a widget"),
                format!("{} {}", t("Widget kinds come from plugins: switch them on or off in Studio → Plugins (Desktop widgets)."), t("Previews use sample data.")),
                vec![],
                display.clone(),
                p,
            ),
            full_note.into_iter().chain(groups),
        )
    }

    fn widgets_list(&mut self, items: &[DesktopWidget], selected: Option<&str>, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        if items.is_empty() {
            return div().h_full().min_h(px(DIM_120_PX)).rounded(px(RADIUS_16_PX)).border_1().border_color(p.on_surface.with_alpha(ALPHA_10).hsla()).row().items_center().justify_center().text_size(px(TEXT_12_5_PX)).text_color(p.on_surface_variant.hsla()).child(t("No widgets yet.")).into_any_element();
        }
        // Same name more than once: "Clock 2", "Clock 3" tell them apart.
        let mut seen: HashMap<String, usize> = HashMap::new();
        let names: Vec<String> = items
            .iter()
            .map(|w| {
                let base = widget_label(w, cx);
                let n = seen.entry(base.clone()).and_modify(|n| *n += 1).or_insert(1);
                if *n > 1 { format!("{base} {n}") } else { base }
            })
            .collect();
        let cfg = mandara_ui::state::config(cx).read(cx).snapshot();
        let duplicates = DesktopWidgetsConfig { items: items.to_vec(), ..DesktopWidgetsConfig::default() }.duplicates().len();
        let chips: Vec<AnyElement> = items
            .iter()
            .zip(names)
            .map(|(w, name)| {
                let on = selected == Some(w.id.as_str());
                let (sel, tog, del) = (w.id.clone(), w.id.clone(), w.id.clone());
                let enabled = w.enabled;
                // Its plugin is off: listed, not drawn.
                let plugin_off = !dp::shows(w, &cfg, cx);
                div()
                    .id(SharedString::from(format!("dw-item-{}", w.id)))
                    .flex_none()
                    .h(px(LIST_ROW_H_PX))
                    .px(px(SPACE_10_PX))
                    .rounded(px(RADIUS_14_PX))
                    .row()
                    .items_center()
                    .gap(px(SPACE_10_PX))
                    .cursor_pointer()
                    // The chosen widget is a tonal row; the rest sit quiet
                    // on the surface (M3E separates with tone, not lines).
                    .bg(if on { p.primary_container.hsla() } else { p.surface_container_high.with_alpha(ALPHA_60).hsla() })
                    .when(!on, |el| {
                        el.hover(|s| s.bg(p.surface_container_high.hsla()))
                    })
                    .when(!enabled || plugin_off, |el| el.opacity(DISABLED_OPACITY))
                    .child(
                        div()
                            .id(SharedString::from(format!("dw-on-{}", w.id)))
                            .child(crate::app::expressive::switch(enabled, p))
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                edit(cx, &tog, |w| w.enabled = !w.enabled);
                                cx.stop_propagation();
                            })),
                    )
                    .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(TEXT_13_PX)).when(on, |el| el.font_weight(FontWeight::MEDIUM)).child(name))
                    .when(w.place.depth == Depth::Front, |el| {
                        el.child(div().text_size(px(TEXT_10_5_PX)).text_color(p.on_surface_variant.hsla()).child(t("front")))
                    })
                    .when(plugin_off, |el| {
                        el.child(div().text_size(px(TEXT_10_5_PX)).text_color(p.on_surface_variant.hsla()).child(t("plugin off")))
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("dw-del-{}", w.id)))
                            .flex_none()
                            .size(px(DIM_28_PX))
                            .rounded_full()
                            .row()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(p.urgent_coral.with_alpha(ALPHA_14).hsla()))
                            .child(mandara_ui::icons::icon("trash", ICON_12_PX, p.on_surface_variant))
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                let id = del.clone();
                                update_config(cx, move |c| {
                                    dw::migrate_depth_clock(c);
                                    c.desktop.widgets.items.retain(|w| w.id != id);
                                    dw::sync_depth_clock(c);
                                });
                                let s = cx.global_mut::<PageState>();
                                if s.selected.as_deref() == Some(del.as_str()) {
                                    s.selected = None;
                                }
                                cx.stop_propagation();
                            })),
                    )
                    // The row opens the widget's settings sheet.
                    .child(mandara_ui::icons::icon(mandara_ui::bidi::dir_icon("chevron-right"), ICON_14_PX, if on { p.primary } else { p.on_surface_variant }))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.open_widget_editor(&sel, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        let dedupe = (duplicates > 0).then(|| {
            button("dw-remove-duplicates", "trash", tf("Remove duplicates ({n})", &[("n", &duplicates)]), false, p).on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                update_config(cx, |c| {
                    dw::migrate_depth_clock(c);
                    c.desktop.widgets.remove_duplicates();
                    dw::sync_depth_clock(c);
                });
                cx.notify();
            }))
        });
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .child(div().row().flex_wrap().items_center().gap(px(SPACE_10_PX)).child(div().flex_1().min_w(px(0.0)).text_size(px(TEXT_13_PX)).font_weight(FontWeight::SEMIBOLD).child(t("On the desktop (later ones on top)"))).children(dedupe))
            .child(div().row().flex_col().gap(px(SPACE_6_PX)).children(chips))
            .into_any_element()
    }

    // ── Editor ───────────────────────────────────────────────────────────

    /// The selected widget's settings sheet (M3E list-and-detail): Back or
    /// Esc returns to the list where it was left, the arrows step to the
    /// neighbouring widget, and the settings sit behind Place / Look /
    /// Shape / Content tabs — one short face at a time under a live
    /// picture of the widget — instead of one endless editor pushing the
    /// gallery down the page. The Style tiles lead the Look face (a style
    /// sets look, shape and content together), or Place when the widget
    /// has styles but no look rows.
    fn widget_detail(&mut self, w: &DesktopWidget, items: &[DesktopWidget], cfg: &ShellConfig, p: &MandaraPalette, display: &SharedString, cx: &mut Context<Self>) -> AnyElement {
        let id = w.id.clone();
        let at = items.iter().position(|x| x.id == id).unwrap_or(0);
        let detail_w = self.page.column_w.min(EDITOR_MAX_W_PX);
        // The face's width, less the card and row padding and the label
        // column: the room for a choice.
        let under = (detail_w - 2.0 * SPACE_6_PX - 2.0 * M3_ROW_PAD_X_PX).max(0.0);
        cx.global_mut::<PageState>().choice_room = Some(((under - ROW_LABEL_W_PX - SPACE_18_PX).max(0.0), under));
        let place = vec![
            choice_row(t("Depth"), &id, "depth", w.place.depth, &[(Depth::Behind, tk("Behind the subject")), (Depth::Front, tk("In front"))], Rc::new(|w, v| w.place.depth = v), p, cx),
            row(p, t("Anchor"), anchors(&id, w.place.anchor, p)),
            row(p, t("Horizontal offset"), slider(&id, "x", w.place.x, ranges::OFFSET, 0.005, "", Rc::new(|w, v| w.place.x = v), p)),
            row(p, t("Vertical offset"), slider(&id, "y", w.place.y, ranges::OFFSET, 0.005, "", Rc::new(|w, v| w.place.y = v), p)),
            row(p, t("Size"), slider(&id, "scale", w.place.scale, ranges::SCALE, 0.05, "×", Rc::new(|w, v| w.place.scale = v), p)),
            row(p, t("Opacity"), slider(&id, "opacity", w.place.opacity, ranges::OPACITY, 0.05, "", Rc::new(|w, v| w.place.opacity = v), p)),
            row(p, t("Displays"), displays(&id, &w.place.displays, cfg, p, cx)),
        ];
        let mut place = place;
        if w.kind.look().is_some() {
            place.push(row(p, t("Rotation"), slider(&id, "rotation", w.place.rotation, (style::ROTATION_DEG.min, style::ROTATION_DEG.max), style::ROTATION_DEG.step, "°", Rc::new(|w, v| w.place.rotation = v), p)));
            place.push(row(p, t("Mirror left to right"), toggle(&id, "flip-x", w.place.flip_x, Rc::new(|w, v| w.place.flip_x = v), p, cx)));
            place.push(row(p, t("Mirror top to bottom"), toggle(&id, "flip-y", w.place.flip_y, Rc::new(|w, v| w.place.flip_y = v), p, cx)));
        } else {
            place.push(hint(t("Interactive cards stay upright: they can't be turned or mirrored."), p));
        }
        let styles = self.style_row(w, p, cx);
        let content = self.content_rows(w, p, cx);
        let look = match &w.kind {
            WidgetKind::Clock(c) if c.face.depth_style().is_some() => {
                self.font_rows(&id, &c.look, cfg, p, cx)
            }
            k => k.look().map(|_| self.look_rows(w, cfg, p, cx)).unwrap_or_default(),
        };
        let shape = match &w.kind {
            WidgetKind::Clock(c) if c.face.depth_style().is_some() => Vec::new(),
            // A face that draws its own shape has no container to shape:
            // its dial controls are its Shape face.
            WidgetKind::Clock(c) if c.face.own_face() => self.face_shape_rows(&id, c, p, cx),
            // Media and Search also draw their own shape (in Content); a
            // container shape face would only duplicate it.
            k if k.paints_own_face() => Vec::new(),
            k => k.look().map(|l| self.shape_rows(&id, l, p, cx)).unwrap_or_default(),
        };
        // The faces this widget has, in order; Place is always there.
        let mut sections: Vec<(EditorTab, Vec<AnyElement>)> = vec![(EditorTab::Place, place)];
        if !look.is_empty() {
            sections.push((EditorTab::Look, look));
        }
        if !shape.is_empty() {
            sections.push((EditorTab::Shape, shape));
        }
        if !content.is_empty() {
            sections.push((EditorTab::Content, content));
        }
        if let Some(styles) = styles {
            let host = if sections.iter().any(|(tab, _)| *tab == EditorTab::Look) { EditorTab::Look } else { EditorTab::Place };
            if let Some((_, rows)) = sections.iter_mut().find(|(tab, _)| *tab == host) {
                rows.insert(0, row(p, t("Style"), styles));
            }
        }
        let available: Vec<EditorTab> = sections.iter().map(|(tab, _)| *tab).collect();
        let active = editor_tab_for(&available, cx.global::<PageState>().tab);
        let (title, rows) = sections.into_iter().find(|(tab, _)| *tab == active).map(|(_, rows)| (active.title(), rows)).unwrap_or((EditorTab::Place.title(), Vec::new()));
        // ── Header: Back, the widget, its place, stepping, on/off, remove ──
        let back = div()
            .id("dw-back")
            .h(px(M3_TOUCH_TARGET_PX))
            .px(px(SPACE_16_PX))
            .flex_none()
            .rounded_full()
            .row()
            .items_center()
            .gap(px(SPACE_8_PX))
            .cursor_pointer()
            .bg(p.primary_container.hsla())
            .text_color(p.primary.hsla())
            .hover(|s| s.bg(p.primary.with_alpha(ALPHA_14).hsla()))
            .active(|s| s.rounded(px(SHAPE_MD_PX)))
            .child(mandara_ui::icons::icon(mandara_ui::bidi::dir_icon("chevron-left"), ICON_17_PX, p.primary))
            .child(div().text_size(px(TEXT_13_PX)).font_weight(FontWeight::MEDIUM).child(t("Back")))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.close_widget_editor(cx);
            }));
        let tog = id.clone();
        let enabled = w.enabled;
        let on_off = div()
            .row()
            .items_center()
            .gap(px(SPACE_8_PX))
            .flex_none()
            .child(div().text_size(px(TEXT_12_5_PX)).text_color(p.on_surface_variant.hsla()).child(t("Enabled")))
            .child(
                div()
                    .id(SharedString::from(format!("dw-detail-on-{id}")))
                    .cursor_pointer()
                    .child(crate::app::expressive::switch(enabled, p))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        edit(cx, &tog, |w| w.enabled = !w.enabled);
                    })),
            );
        let del = id.clone();
        let delete = div()
            .id("dw-detail-delete")
            .size(px(DIM_40_PX))
            .flex_none()
            .rounded_full()
            .row()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.urgent_coral.with_alpha(ALPHA_14).hsla()))
            .tooltip(tip(t("Remove"), p))
            .child(mandara_ui::icons::icon("trash", ICON_15_PX, p.on_surface_variant))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let id = del.clone();
                update_config(cx, move |c| {
                    dw::migrate_depth_clock(c);
                    c.desktop.widgets.items.retain(|w| w.id != id);
                    dw::sync_depth_clock(c);
                });
                cx.global_mut::<PageState>().selected = None;
                this.close_widget_editor(cx);
            }));
        let head = div()
            .row()
            .items_center()
            .gap(px(SPACE_12_PX))
            .child(back)
            .child(div().flex_1().min_w(px(0.0)).truncate().font_family(display.clone()).text_size(px(TEXT_18_PX)).font_weight(FontWeight::MEDIUM).child(widget_label(w, cx)))
            .child(super::expressive::badge(format!("{} / {}", at + 1, items.len()), p.surface_container_high, p.on_surface_variant))
            .child(step_button(SharedString::from(format!("dw-prev-{id}")), "chevron-up", at > 0, &id, -1, t("Previous"), p, cx))
            .child(step_button(SharedString::from(format!("dw-next-{id}")), "chevron-down", at + 1 < items.len(), &id, 1, t("Next"), p, cx))
            .child(on_off)
            .child(delete);
        // ── The widget itself, pictured as the gallery tiles it ──
        let pic_w = (detail_w - 2.0 * SPACE_12_PX).max(0.0);
        let pic_h = (pic_w * PREVIEW_ASPECT).floor();
        let tile_key = format!("{}#{}#detail", id, mandara_ui::backdrop::widgets::content_key(w));
        let tile = self.tile_image(&tile_key, std::slice::from_ref(w), (pic_w, pic_h), p, cx);
        let has_tile = tile.is_some();
        let hero = div()
            .rounded(px(SHAPE_XL_PX))
            .bg(p.surface_container_low.hsla())
            .p(px(SPACE_12_PX))
            .when(!w.enabled, |el| el.opacity(DISABLED_OPACITY))
            .child(
                div()
                    .relative()
                    .w(px(pic_w))
                    .h(px(pic_h))
                    .rounded(px(mandara_ui::style::concentric(SHAPE_XL_PX, SPACE_12_PX)))
                    .overflow_hidden()
                    .bg(p.surface_dim.hsla())
                    .row()
                    .items_center()
                    .justify_center()
                    .when_some(tile, |el, t| {
                        use gpui::StyledImage as _;
                        el.child(img(t).absolute().top_0().left_0().w(px(pic_w)).h(px(pic_h)).object_fit(gpui::ObjectFit::Contain))
                    })
                    .when(!has_tile, |el| {
                        el.child(div().size(px(DIM_56_PX)).rounded(px(SHAPE_LG_PX)).bg(p.primary_container.hsla()).row().items_center().justify_center().child(mandara_ui::icons::icon(dp::label(w).1, ICON_26_PX, p.primary)))
                    }),
            );
        // ── The faces: a connected pill group, the chosen one a pill ──
        use mandara_ui::components::surfaces::Surface as _;
        let rtl = mandara_i18n::language().is_rtl();
        let count = available.len();
        let mut bar = div().row().flex_wrap().items_center().gap(px(SPACE_3_PX));
        for (n, tab) in available.iter().enumerate() {
            let on = *tab == active;
            let corners = mandara_ui::components::chips::connected_corners(mandara_ui::components::chips::Place::in_reading_order(n, count, rtl), on, EDITOR_TAB_H_PX);
            let wid = id.clone();
            let value = *tab;
            bar = bar.child(
                div()
                    .id(SharedString::from(format!("dw-tab-{}-{wid}", tab.slug())))
                    .h(px(EDITOR_TAB_H_PX))
                    .px(px(SPACE_16_PX))
                    .flex_none()
                    .row()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .with_corners(corners)
                    .when(on, |el| el.bg(p.primary_container.hsla()).text_color(p.primary.hsla()).font_weight(FontWeight::SEMIBOLD))
                    .when(!on, |el| el.bg(p.surface_container_high.hsla()).text_color(p.on_surface_variant.hsla()).hover(|s| s.bg(p.surface_container.hsla())))
                    .active(|s| s.rounded(px(SHAPE_MD_PX)))
                    .text_size(px(TEXT_13_PX))
                    .child(t(tab.title()))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.content_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
                        let s = cx.global_mut::<PageState>();
                        s.tab = value;
                        s.face = SpringValue::new(0.0, SHEET_OPEN_SPRING);
                        cx.notify();
                    })),
            );
        }
        let a = cx.global::<PageState>().sheet.value();
        let face_a = cx.global::<PageState>().face.value().clamp(0.0, 1.0);
        div()
            .w(px(detail_w))
            .relative()
            .opacity(a.clamp(0.0, 1.0))
            .top(px(SHEET_RISE_PX * (1.0 - a)))
            .row()
            .flex_col()
            .gap(px(SPACE_18_PX))
            .child(head)
            .child(hero)
            .child(bar)
            .child(div().relative().opacity(face_a).top(px(FACE_RISE_PX * (1.0 - face_a))).child(section(t(title), rows, p)))
            .into_any_element()
    }

    /// The styles of the widget's family, each with its picture: a click
    /// switches to it and keeps the widget's place and what the user
    /// changed that the style leaves alone. A widget changed since its
    /// style shows the closest one; opening the page never writes.
    fn style_row(&mut self, w: &DesktopWidget, p: &MandaraPalette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = cx.try_global::<PluginRegistry>().and_then(|r| dp::style_of(w, r))?;
        let from = s.presets.get(s.current)?.clone();
        let mut tiles = Vec::new();
        for (i, (style, to)) in s.family.styles.iter().zip(&s.presets).enumerate() {
            let image = self.tile_image(&format!("{}#{}", s.family.key(), style.id), &(style.make)(), (STYLE_TILE_W_PX, STYLE_TILE_H_PX), p, cx);
            let active = i == s.current;
            let name = tr(&style.name);
            let label = if active && !s.exact { tf("{name} · changed", &[("name", &name)]) } else { name };
            let (wid, from, to) = (w.id.clone(), from.clone(), to.clone());
            let unchanged = active && s.exact;
            tiles.push(
                div()
                    .id(SharedString::from(format!("dw-style-{i}-{}", w.id)))
                    .w(px(STYLE_TILE_W_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_4_PX))
                    .cursor_pointer()
                    .child(
                        div()
                            .w(px(STYLE_TILE_W_PX))
                            .h(px(STYLE_TILE_H_PX))
                            .rounded(px(RADIUS_10_PX))
                            .overflow_hidden()
                            .bg(p.surface_dim.hsla())
                            .hover(|s| s.bg(p.surface_base.hsla()))
                            .border_1()
                            .border_color(if active { p.primary.hsla() } else { p.on_surface.with_alpha(ALPHA_8).hsla() })
                            .row()
                            .items_center()
                            .justify_center()
                            .when_some(image, |el, img_| {
                                use gpui::StyledImage as _;
                                el.child(img(img_).w(px(STYLE_TILE_W_PX)).h(px(STYLE_TILE_H_PX)).object_fit(gpui::ObjectFit::Contain))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(TEXT_11_5_PX))
                            .truncate()
                            .when(active, |el| {
                                el.text_color(p.primary.hsla()).font_weight(FontWeight::MEDIUM)
                            })
                            .when(!active, |el| el.text_color(p.on_surface_variant.hsla()))
                            .child(label),
                    )
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        // Already this style, unchanged: nothing to do.
                        if unchanged {
                            return;
                        }
                        let (from, to) = (from.clone(), to.clone());
                        edit(cx, &wid, move |w| w.kind = dp::restyle(&w.kind, &from, &to));
                    }))
                    .into_any_element(),
            );
        }
        Some(div().row().flex_wrap().gap(px(SPACE_10_PX)).children(tiles).into_any_element())
    }

    /// A clock face's own shape: its dial and hands, the shape it turns
    /// into, its dots and boxes — how the face itself is drawn.
    fn face_shape_rows(&mut self, id: &str, c: &dw::ClockWidget, p: &MandaraPalette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let f = &c.face_options;
        let mut rows = Vec::new();
        match c.face {
            ClockFace::Analog | ClockFace::Numerals => {
                let a = &c.analog;
                if c.face == ClockFace::Analog {
                    rows.push(choice_row(t("Dial"), id, "dial", a.dial, &SHAPES, analog_set(|a, v| a.dial = v), p, cx));
                    rows.push(row(p, t("Filled dial"), toggle(id, "dial-fill", a.dial_fill, analog_set(|a, v| a.dial_fill = v), p, cx)));
                    rows.push(row(p, t("Turn the dial"), slider(id, "dial-turn", a.dial_turn, (style::ROTATION_DEG.min, style::ROTATION_DEG.max), style::ROTATION_DEG.step, "°", analog_set(|a, v| a.dial_turn = v), p)));
                    rows.push(choice_row(t("Hour marks"), id, "marks", a.marks, &DIAL_MARKS, analog_set(|a, v| a.marks = v), p, cx));
                    if c.seconds {
                        rows.push(choice_row(t("Seconds as"), id, "secstyle", a.seconds_style, &SECONDS_STYLES, analog_set(|a, v| a.seconds_style = v), p, cx));
                    }
                    // Always offered: the pill style is also how the
                    // weather shows without the date, so hiding the
                    // choice with the date off would strand that path.
                    rows.push(choice_row(t("Date style"), id, "datestyle", a.date_style, &DATE_STYLES, analog_set(|a, v| a.date_style = v), p, cx));
                }
                rows.push(choice_row(t("Hands"), id, "hands", a.hour_hand, &HANDS, analog_set(|a, v| a.hour_hand = v), p, cx));
                rows.push(row(p, t("Hand width"), slider(id, "handw", a.hand_width, ranges::HAND_WIDTH_PX, 0.5, " px", analog_set(|a, v| a.hand_width = v), p)));
                if c.face == ClockFace::Analog {
                    rows.push(row(p, t("Two-tone hands"), toggle(id, "twotone", a.two_tone_hands, analog_set(|a, v| a.two_tone_hands = v), p, cx)));
                }
                if c.face == ClockFace::Numerals {
                    rows.push(row(p, t("Numerals strength"), slider(id, "numerals", f.numerals, ranges::NUMERALS, 0.05, "", face_set(|f, v| f.numerals = v), p)));
                }
            }
            ClockFace::Shape => {
                rows.push(choice_row(t("Shape"), id, "fshape", f.shape, &SHAPES, face_set(|f, v| f.shape = v), p, cx));
            }
            ClockFace::Hud => {
                rows.push(row(p, t("Slant"), slider(id, "slant", f.slant, ranges::SLANT_DEG, 1.0, "°", face_set(|f, v| f.slant = v), p)));
                rows.push(row(p, t("Moon"), toggle(id, "moon", f.moon, face_set(|f, v| f.moon = v), p, cx)));
            }
            _ => {}
        }
        rows
    }

    /// What a clock face shows beyond its shape: for the faces whose date
    /// isn't drawn by the dial itself, whether they carry one.
    fn face_content_rows(&mut self, id: &str, c: &dw::ClockWidget, p: &MandaraPalette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        if matches!(c.face, ClockFace::Shape | ClockFace::Ring | ClockFace::DotMatrix | ClockFace::Hud | ClockFace::Minimal) {
            rows.push(row(p, t("Date"), toggle(id, "date", c.date, clock_set(|c, v| c.date = v), p, cx)));
        }
        rows
    }

    /// The shared shape controls: the plate itself first (without one,
    /// only an outline, shadow or chrome shows the shape), then the
    /// plate's shape and its parameters, an outline, a directional
    /// shadow, a header and a chrome.
    fn shape_rows(&mut self, id: &str, look: &dw::Look, p: &MandaraPalette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = vec![choice_row(t("Plate"), id, "plate", look.plate, &PLATES, look_set(|l, v| l.plate = v), p, cx)];
        if look.plate != Plate::None {
            if look.plate == Plate::Glass {
                rows.push(row(p, t("Plate opacity"), slider(id, "plate-op", look.plate_opacity, ranges::PLATE_OPACITY, 0.05, "", look_f32(|l, v| l.plate_opacity = v), p)));
            }
            rows.push(row(p, t("Plate corners"), slider(id, "plate-r", look.plate_radius, ranges::PLATE_RADIUS_PX, 1.0, " px", look_f32(|l, v| l.plate_radius = v), p)));
            rows.push(row(p, t("Plate padding"), slider(id, "plate-pad", look.plate_padding, ranges::PLATE_PADDING_PX, 1.0, " px", look_f32(|l, v| l.plate_padding = v), p)));
        }
        rows.push(choice_row(t("Shape"), id, "pshape", look.plate_shape, &SHAPES, look_set(|l, v| l.plate_shape = v), p, cx));
        if look.plate == Plate::None && look.outline_width() == 0.0 && look.plate_shape != PlateShape::Rect {
            rows.push(hint(t("Pick a plate or an outline to see the shape."), p));
        }
        if matches!(look.plate_shape, PlateShape::Cookie | PlateShape::Flower) {
            rows.push(row(p, if look.plate_shape == PlateShape::Cookie { t("Lobes") } else { t("Petals") }, slider(id, "lobes", look.plate_lobes as f32, (style::LOBES.min, style::LOBES.max), style::LOBES.step, "", look_f32(|l, v| l.plate_lobes = v as u32), p)));
        }
        if matches!(look.plate_shape, PlateShape::Cookie | PlateShape::Flower | PlateShape::Deckle) {
            rows.push(row(p, t("Depth"), slider(id, "depth", look.plate_depth, (style::DEPTH.min, style::DEPTH.max), style::DEPTH.step, "", look_f32(|l, v| l.plate_depth = v), p)));
        }
        if look.plate_shape == PlateShape::Skew {
            rows.push(row(p, t("Slant"), slider(id, "skew", look.plate_skew, (style::SKEW_DEG.min, style::SKEW_DEG.max), style::SKEW_DEG.step, "°", look_f32(|l, v| l.plate_skew = v), p)));
        }
        if look.plate_shape == PlateShape::Chamfer {
            rows.push(row(p, t("Corner cut"), slider(id, "chamfer", look.plate_chamfer, (style::CHAMFER_PX.min, style::CHAMFER_PX.max), style::CHAMFER_PX.step, " px", look_f32(|l, v| l.plate_chamfer = v), p)));
        }
        rows.push(row(p, t("Outline"), slider(id, "outline", look.outline_width, (style::OUTLINE_PX.min, style::OUTLINE_PX.max), style::OUTLINE_PX.step, " px", look_f32(|l, v| l.outline_width = v), p)));
        if look.outline_width() > 0.0 {
            rows.push(choice_row(t("Outline colour"), id, "otone", look.outline_tone, &TONES, look_set(|l, v| l.outline_tone = v), p, cx));
            if look.outline_tone == Tone::Custom {
                let f = self.list_field(format!("dw-ocolor-{id}"), &look.outline_color, "#1e1a17", Rc::new(edit_field(id, |w, v| {
                        if let Some(l) = w.kind.look_mut() { l.outline_color = v }
                    })), cx);
                rows.push(row(p, t("Custom outline"), div().w(px(TRACK_W_PX)).child(f).into_any_element()));
            }
        }
        rows.push(choice_row(t("Shadow"), id, "shadow", look.shadow, &SHADOWS, look_set(|l, v| l.shadow = v), p, cx));
        if look.shadow != ShadowKind::None {
            rows.push(row(p, t("Shadow across"), slider(id, "sx", look.shadow_x, (style::SHADOW_OFFSET_PX.min, style::SHADOW_OFFSET_PX.max), style::SHADOW_OFFSET_PX.step, " px", look_f32(|l, v| l.shadow_x = v), p)));
            rows.push(row(p, t("Shadow down"), slider(id, "sy", look.shadow_y, (style::SHADOW_OFFSET_PX.min, style::SHADOW_OFFSET_PX.max), style::SHADOW_OFFSET_PX.step, " px", look_f32(|l, v| l.shadow_y = v), p)));
            if look.shadow == ShadowKind::Soft {
                rows.push(row(p, t("Shadow blur"), slider(id, "sblur", look.shadow_blur, (style::SHADOW_BLUR_PX.min, style::SHADOW_BLUR_PX.max), style::SHADOW_BLUR_PX.step, " px", look_f32(|l, v| l.shadow_blur = v), p)));
            }
            rows.push(row(p, t("Shadow opacity"), slider(id, "sop", look.shadow_opacity, (style::SHADOW_OPACITY.min, style::SHADOW_OPACITY.max), style::SHADOW_OPACITY.step, "", look_f32(|l, v| l.shadow_opacity = v), p)));
            rows.push(choice_row(t("Shadow colour"), id, "stone", look.shadow_tone, &TONES, look_set(|l, v| l.shadow_tone = v), p, cx));
            if look.shadow_tone == Tone::Custom {
                let f = self.list_field(format!("dw-scolor-{id}"), &look.shadow_color, "#1f6bff", Rc::new(edit_field(id, |w, v| {
                        if let Some(l) = w.kind.look_mut() { l.shadow_color = v }
                    })), cx);
                rows.push(row(p, t("Custom shadow"), div().w(px(TRACK_W_PX)).child(f).into_any_element()));
            }
        }
        rows.push(choice_row(t("Chrome"), id, "chrome", look.chrome, &CHROMES, look_set(|l, v| l.chrome = v), p, cx));
        if look.chrome == Chrome::Tape {
            rows.push(choice_row(t("Tape colour"), id, "ctone", look.chrome_tone, &TONES, look_set(|l, v| l.chrome_tone = v), p, cx));
            if look.chrome_tone == Tone::Custom {
                let f = self.list_field(format!("dw-ccolor-{id}"), &look.chrome_color, "#ffe08a", Rc::new(edit_field(id, |w, v| {
                        if let Some(l) = w.kind.look_mut() { l.chrome_color = v }
                    })), cx);
                rows.push(row(p, t("Custom tape"), div().w(px(TRACK_W_PX)).child(f).into_any_element()));
            }
            rows.push(row(p, t("Tape angle"), slider(id, "tape", look.tape_angle, (style::TAPE_ANGLE_DEG.min, style::TAPE_ANGLE_DEG.max), style::TAPE_ANGLE_DEG.step, "°", look_f32(|l, v| l.tape_angle = v), p)));
        }
        let header_label = match look.chrome {
            Chrome::Window => tk("Window title"),
            Chrome::Polaroid => tk("Caption"),
            _ => tk("Header"),
        };
        let header = self.list_field(format!("dw-header-{id}"), &look.header, tk("Optional, e.g. SYS.CLOCK // الساعة"), Rc::new(edit_field(id, |w, v| {
                if let Some(l) = w.kind.look_mut() { l.header = v }
            })), cx);
        rows.push(row(p, &tr(header_label), div().w(px(TRACK_W_PX)).child(header).into_any_element()));
        if !look.header.trim().is_empty() && matches!(look.chrome, Chrome::None | Chrome::Tape) {
            rows.push(row(p, t("Header size"), slider(id, "hsize", look.header_size, (style::HEADER_SIZE_PX.min, style::HEADER_SIZE_PX.max), style::HEADER_SIZE_PX.step, " px", look_f32(|l, v| l.header_size = v), p)));
            rows.push(row(p, t("Rule under the header"), toggle(id, "hrule", look.header_rule, look_set(|l, v| l.header_rule = v), p, cx)));
        }
        rows
    }

    /// What the widget shows: its kind's own settings.
    fn content_rows(&mut self, w: &DesktopWidget, p: &MandaraPalette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let id = w.id.clone();
        // The family's styles have their own card (widget_editor).
        let mut rows: Vec<AnyElement> = Vec::new();
        match &w.kind {
            WidgetKind::Clock(c) => {
                // The depth clock's only face is Classic now, so there is
                // no face choice to offer for it.
                if matches!(c.face, ClockFace::Analog | ClockFace::Classic | ClockFace::Headline) {
                    rows.push(row(p, t("Seconds"), toggle(&id, "seconds", c.seconds, clock_set(|c, v| c.seconds = v), p, cx)));
                }
                // Only Headline is offered the row/column choice:
                // Classic in this editor is the depth clock (its
                // live planes stay vertical), so a control there
                // would promise a layout nothing here can show.
                if c.face == ClockFace::Headline {
                    rows.push(choice_row(t("Layout"), &id, "orientation", c.face_options.horizontal, &[(false, tk("Vertical")), (true, tk("Horizontal"))], face_set(|f, v| f.horizontal = v), p, cx));
                }
                // Only the dot and tick marks take quarter numbers from
                // this setting; with no marks, or all twelve numbers,
                // it would switch nothing.
                if c.face == ClockFace::Analog && matches!(c.analog.marks, dw::DialMarks::Dots | dw::DialMarks::Ticks) {
                    rows.push(row(p, t("Hour numbers"), toggle(&id, "dial-numbers", c.dial_numbers, clock_set(|c, v| c.dial_numbers = v), p, cx)));
                }
                if c.face == ClockFace::Ring {
                    rows.push(choice_row(t("Ring shows"), &id, "ring", c.ring_progress, &[(RingProgress::Hour, tk("The hour")), (RingProgress::Day, tk("The day"))], clock_set(|c, v| c.ring_progress = v), p, cx));
                }
                if c.face == ClockFace::Minimal {
                    rows.push(row(p, t("Percent under the time"), toggle(&id, "percent", c.percent, clock_set(|c, v| c.percent = v), p, cx)));
                    if c.percent {
                        rows.push(choice_row(t("Percent shows"), &id, "percentof", c.ring_progress, &[(RingProgress::Hour, tk("The hour")), (RingProgress::Day, tk("The day"))], clock_set(|c, v| c.ring_progress = v), p, cx));
                    }
                }
                if c.face.depth_style().is_some() || c.face == ClockFace::Analog {
                    rows.push(row(p, if c.face == ClockFace::Analog { t("Date") } else { t("Date pill") }, toggle(&id, "date", c.date, clock_set(|c, v| c.date = v), p, cx)));
                }
                // Only the date-and-weather pills style draws weather beside
                // the dial, so only there is the toggle offered.
                if c.face == ClockFace::Analog && c.analog.date_style == dw::DateStyle::Pill {
                    rows.push(row(p, t("Weather"), toggle(&id, "weather", c.weather, clock_set(|c, v| c.weather = v), p, cx)));
                }
                if c.face.depth_style().is_some() {
                    rows.push(row(p, t("Audio ring"), toggle(&id, "ring-audio", c.audio_ring, clock_set(|c, v| c.audio_ring = v), p, cx)));
                }
                if c.face.depth_style().is_some() {
                    rows.push(row(p, t("Weather"), toggle(&id, "weather", c.weather, clock_set(|c, v| c.weather = v), p, cx)));
                }
                rows.extend(self.face_content_rows(&id, c, p, cx));
            }
            WidgetKind::Media(x) => {
                rows.push(choice_row(t("Layout"), &id, "mlayout", x.layout, &[(dw::MediaLayout::Vinyl, tk("Player card")), (dw::MediaLayout::Device, tk("Pocket player")), (dw::MediaLayout::Shaped, tk("Shaped cover")), (dw::MediaLayout::SidePill, tk("Side pill")), (dw::MediaLayout::Halftone, tk("Halftone")), (dw::MediaLayout::Lyrics, tk("Lyrics"))], media_set(|x, v| x.layout = v), p, cx));
                if x.layout != dw::MediaLayout::Lyrics {
                    rows.push(row(p, t("Size"), slider(&id, "msize", x.size, kr::MEDIA_SIZE_PX, 2.0, " px", media_set(|x, v| x.size = v), p)));
                }
                match x.layout {
                    dw::MediaLayout::Shaped => {
                        for (i, label) in [tk("First shape"), tk("Second shape"), tk("Third shape")].into_iter().enumerate() {
                            let current = x.shapes.get(i).copied().unwrap_or(dw::PlateShape::Circle);
                            rows.push(choice_row(&tr(label), &format!("{id}-{i}"), "mshape", current, &SHAPES, Rc::new(move |w, v| {
                                if let WidgetKind::Media(x) = &mut w.kind {
                                    if x.shapes.len() <= i {
                                        x.shapes.resize(i + 1, dw::PlateShape::Circle);
                                    }
                                    x.shapes[i] = v;
                                }
                            }), p, cx));
                        }
                    }
                    dw::MediaLayout::Halftone => {
                        rows.push(row(p, t("Dot pitch"), slider(&id, "mpitch", x.dot_pitch, kr::DOT_PITCH_PX, 0.5, " px", media_set(|x, v| x.dot_pitch = v), p)));
                        rows.push(row(p, t("One-bit dither"), toggle(&id, "mdither", x.dither, media_set(|x, v| x.dither = v), p, cx)));
                    }
                    dw::MediaLayout::Lyrics => rows.push(row(p, t("Lines"), slider(&id, "mlines", x.lines as f32, rng(kr::LYRIC_LINES), 1.0, "", media_set(|x, v: f32| x.lines = as_count(v)), p))),
                    _ => {}
                }
                if !matches!(x.layout, dw::MediaLayout::Lyrics | dw::MediaLayout::Halftone) {
                    rows.push(row(p, t("Buttons"), toggle(&id, "mctl", x.controls, media_set(|x, v| x.controls = v), p, cx)));
                }
                rows.push(hint(t("Shows only while a player is loaded."), p));
            }
            WidgetKind::Fetch(x) => {
                rows.push(choice_row(t("Layout"), &id, "flayout", x.layout, &[(dw::FetchLayout::Terminal, tk("Terminal")), (dw::FetchLayout::Rows, tk("Rows")), (dw::FetchLayout::Grid, tk("Grid"))], fetch_set(|x, v| x.layout = v), p, cx));
                rows.push(row(p, t("Logo"), toggle(&id, "flogo", x.logo, fetch_set(|x, v| x.logo = v), p, cx)));
                rows.push(row(p, t("Colour row"), toggle(&id, "fcolors", x.colors, fetch_set(|x, v| x.colors = v), p, cx)));
            }
            WidgetKind::Stats(x) => {
                // One widget, its tiles picked here: one tile, two side
                // by side, or all three, named as the tiles name them.
                let shown = x.measures();
                let tile_set = |measure: dw::StatsMeasure| -> Set<bool> {
                    Rc::new(move |w, on| {
                        if let WidgetKind::Stats(x) = &mut w.kind {
                            let mut picked = x.measures();
                            if on != picked.contains(&measure) {
                                measure.toggle_in(&mut picked);
                            }
                            // The last tile on screen stays on: an empty
                            // stats group would be no widget at all.
                            if !picked.is_empty() {
                                x.tiles = picked;
                            }
                        }
                    })
                };
                for (measure, label, key) in [
                    (dw::StatsMeasure::Cpu, tk("CPU"), "st-cpu"),
                    (dw::StatsMeasure::Memory, tk("RAM"), "st-memory"),
                    (dw::StatsMeasure::Battery, tk("Battery"), "st-battery"),
                ] {
                    rows.push(row(p, t(label), toggle(&id, key, shown.contains(&measure), tile_set(measure), p, cx)));
                }
                rows.push(hint(t("The battery tile shows only on a machine with a battery."), p));
            }
            WidgetKind::ScreenTime(x) => {
                rows.push(row(p, t("Days"), slider(&id, "sdays", x.days as f32, rng(kr::SCREEN_DAYS), 1.0, "", screen_set(|x, v: f32| x.days = as_count(v)), p)));
                rows.push(row(p, t("Apps"), slider(&id, "sapps", x.apps as f32, rng(kr::SCREEN_APPS), 1.0, "", screen_set(|x, v: f32| x.apps = as_count(v)), p)));
                rows.push(hint(t("Needs the Screen time plugin."), p));
            }
            WidgetKind::Prayer(x) => {
                rows.push(choice_row(t("Layout"), &id, "prlayout", x.layout, &[(dw::PrayerLayout::Ring, tk("Ring")), (dw::PrayerLayout::List, tk("List"))], prayer_set(|x, v| x.layout = v), p, cx));
                rows.push(hint(t("Needs the Prayer times plugin; times follow its settings."), p));
            }
            WidgetKind::Search(x) => {
                rows.push(row(p, t("Width"), slider(&id, "swidth", x.width, kr::WIDTH_PX, 4.0, " px", search_set(|x, v| x.width = v), p)));
                rows.push(choice_row(t("Shape"), &id, "sshape", x.shape, &SHAPES, search_set(|x, v| x.shape = v), p, cx));
                let f = self.list_field(format!("dw-sph-{id}"), &x.placeholder, tk("Your words in the field (optional)"), Rc::new(edit_field(&id, |w, v| {
                        if let WidgetKind::Search(x) = &mut w.kind { x.placeholder = v }
                    })), cx);
                rows.push(row(p, t("Placeholder"), div().w(px(TRACK_W_PX)).child(f).into_any_element()));
            }
            WidgetKind::Glance(x) => {
                rows.push(row(p, t("Weather"), toggle(&id, "gweather", x.weather, glance_set(|x, v| x.weather = v), p, cx)));
                rows.push(hint(t("Shows the most pressing of: an event soon, the next prayer, a low battery, unread notifications, what plays."), p));
            }
            WidgetKind::Github(x) => {
                let f = self.list_field(format!("dw-ghuser-{id}"), &x.user, tk("Your GitHub user name"), Rc::new(edit_field(&id, |w, v| {
                        if let WidgetKind::Github(x) = &mut w.kind { x.user = v.trim().to_string() }
                    })), cx);
                rows.push(row(p, t("User"), div().w(px(TRACK_W_PX)).child(f).into_any_element()));
                rows.push(row(p, t("Fetch from GitHub"), toggle(&id, "ghonline", x.online, github_set(|x, v| x.online = v), p, cx)));
                rows.push(hint(t("Asks github.com for your public contribution calendar every few hours, only while the desktop shows. Nothing is sent but the user name."), p));
                rows.push(row(p, t("Weeks"), slider(&id, "ghweeks", x.weeks as f32, rng(kr::WEEKS), 1.0, "", github_set(|x, v: f32| x.weeks = as_count(v)), p)));
                rows.push(choice_row(t("Cell shape"), &id, "ghcell", x.cell, &SHAPES, github_set(|x, v| x.cell = v), p, cx));
                rows.push(row(p, t("Total and streak"), toggle(&id, "ghsum", x.summary, github_set(|x, v| x.summary = v), p, cx)));
            }
            WidgetKind::Currency(x) => {
                let base = self.list_field(format!("dw-cbase-{id}"), &x.base, "USD", Rc::new(edit_field(&id, |w, v| {
                        if let WidgetKind::Currency(x) = &mut w.kind { x.base = v.trim().to_ascii_uppercase() }
                    })), cx);
                rows.push(row(p, t("Base currency"), div().w(px(TRACK_W_PX)).child(base).into_any_element()));
                let pairs = self.list_field(format!("dw-cpairs-{id}"), &x.pairs.join(", "), "EUR, GBP, EGP", Rc::new(edit_field(&id, |w, v| {
                        if let WidgetKind::Currency(x) = &mut w.kind { x.pairs = v.split([',', ' ']).map(str::trim).filter(|c| !c.is_empty()).map(str::to_ascii_uppercase).collect() }
                    })), cx);
                rows.push(row(p, t("Currencies"), div().w(px(TRACK_W_PX)).child(pairs).into_any_element()));
                rows.push(row(p, t("Decimals"), slider(&id, "cdec", x.decimals as f32, rng(kr::DECIMALS), 1.0, "", currency_set(|x, v: f32| x.decimals = as_count(v)), p)));
                rows.push(row(p, t("Fetch rates"), toggle(&id, "conline", x.online, currency_set(|x, v| x.online = v), p, cx)));
                rows.push(hint(t("Asks open.er-api.com (ExchangeRate-API) twice a day, only while the desktop shows. A click fetches again."), p));
            }
            WidgetKind::AiUsage(x) => {
                rows.push(row(p, t("Read Claude Code's logs"), toggle(&id, "ailogs", x.read_logs, ai_set(|x, v| x.read_logs = v), p, cx)));
                rows.push(hint(t("Counts the tokens in ~/.claude/projects on this computer. Nothing leaves it."), p));
                rows.push(row(p, t("Days"), slider(&id, "aidays", x.days as f32, rng(kr::AI_DAYS), 1.0, "", ai_set(|x, v: f32| x.days = as_count(v)), p)));
                rows.push(row(p, t("Weekly budget"), slider(&id, "aibudget", x.budget_millions, kr::AI_BUDGET_M, 5.0, " M", ai_set(|x, v| x.budget_millions = v), p)));
            }
            WidgetKind::Profile(x) => {
                rows.push(choice_row(t("Picture shape"), &id, "pavatar", x.avatar, &SHAPES, profile_set(|x, v| x.avatar = v), p, cx));
                rows.push(row(p, t("user@host"), toggle(&id, "plogin", x.login, profile_set(|x, v| x.login = v), p, cx)));
                rows.push(row(p, t("Uptime"), toggle(&id, "puptime", x.uptime, profile_set(|x, v| x.uptime = v), p, cx)));
                rows.push(row(p, t("Status"), toggle(&id, "pstatus", x.show_status, profile_set(|x, v| x.show_status = v), p, cx)));
                if x.show_status {
                    let f = self.list_field(format!("dw-pstatus-{id}"), &x.status, tk("Your status (empty: Online / Do not disturb)"), Rc::new(edit_field(&id, |w, v| {
                            if let WidgetKind::Profile(x) = &mut w.kind { x.status = v }
                        })), cx);
                    rows.push(row(p, t("Status text"), div().w(px(TRACK_W_PX)).child(f).into_any_element()));
                }
                rows.push(hint(t("Your picture is ~/.face or your account picture."), p));
            }
            WidgetKind::Shortcuts(x) => {
                let placeholder = if x.folders { tk("Folders, comma separated (empty: your home folders)") } else { tk("Apps (desktop ids) or web addresses, comma separated (empty: your dock's apps)") };
                let f = self.list_field(format!("dw-tiles-{id}"), &x.items.join(", "), placeholder, Rc::new(edit_field(&id, |w, v| {
                        if let WidgetKind::Shortcuts(x) = &mut w.kind { x.items = v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect() }
                    })), cx);
                rows.push(row(p, if x.folders { t("Folders") } else { t("Shortcuts") }, div().w(px(TRACK_W_PX)).child(f).into_any_element()));
                rows.push(row(p, t("Folders"), toggle(&id, "tfolders", x.folders, tiles_set(|x, v| x.folders = v), p, cx)));
                rows.push(choice_row(t("Layout"), &id, "tlayout", x.layout, &[(dw::TileLayout::Grid, tk("Grid")), (dw::TileLayout::List, tk("List"))], tiles_set(|x, v| x.layout = v), p, cx));
                if x.layout == dw::TileLayout::Grid {
                    rows.push(row(p, t("Columns"), slider(&id, "tcols", x.columns as f32, rng(kr::COLUMNS), 1.0, "", tiles_set(|x, v: f32| x.columns = as_count(v)), p)));
                    rows.push(row(p, t("Names"), toggle(&id, "tlabels", x.labels, tiles_set(|x, v| x.labels = v), p, cx)));
                }
                rows.push(choice_row(t("Tile shape"), &id, "ttile", x.tile, &SHAPES, tiles_set(|x, v| x.tile = v), p, cx));
                rows.push(row(p, t("Colourful tiles"), toggle(&id, "tcolor", x.colorful, tiles_set(|x, v| x.colorful = v), p, cx)));
            }
            WidgetKind::Toggles(x) => {
                let f = self.list_field(format!("dw-toggles-{id}"), &x.toggles.join(", "), tk("wifi, bluetooth, dnd, night-light, keep-awake, dark, mute"), Rc::new(edit_field(&id, |w, v| {
                        if let WidgetKind::Toggles(x) = &mut w.kind { x.toggles = v.split(',').map(str::trim).filter(|s| mandara_ui::desktop_actions::TOGGLES.contains(s)).map(String::from).collect() }
                    })), cx);
                rows.push(row(p, t("Toggles"), div().w(px(TRACK_W_PX)).child(f).into_any_element()));
                rows.push(choice_row(t("Shape when off"), &id, "toff", x.shape_off, &SHAPES, toggles_set(|x, v| x.shape_off = v), p, cx));
                rows.push(choice_row(t("Shape when on"), &id, "ton", x.shape_on, &SHAPES, toggles_set(|x, v| x.shape_on = v), p, cx));
                rows.push(row(p, t("Columns"), slider(&id, "tgcols", x.columns as f32, rng(kr::COLUMNS), 1.0, "", toggles_set(|x, v: f32| x.columns = as_count(v)), p)));
                rows.push(row(p, t("Names"), toggle(&id, "tglabels", x.labels, toggles_set(|x, v| x.labels = v), p, cx)));
            }
            WidgetKind::Sliders(x) => {
                rows.push(row(p, t("Upright"), toggle(&id, "svert", x.vertical, sliders_set(|x, v| x.vertical = v), p, cx)));
                rows.push(row(p, t("Length"), slider(&id, "slen", x.length, kr::SLIDER_LENGTH_PX, 2.0, " px", sliders_set(|x, v| x.length = v), p)));
                rows.push(row(p, t("Thickness"), slider(&id, "sthick", x.thickness, kr::SLIDER_THICKNESS_PX, 1.0, " px", sliders_set(|x, v| x.thickness = v), p)));
                for (level, label, control) in [
                    ("volume", t("Volume"), "svol"),
                    ("brightness", t("Brightness"), "sbright"),
                ] {
                    if level_locked(&x.levels, level) {
                        rows.push(locked_control(
                            label,
                            t("Keep at least one level on, or switch off the widget."),
                            p,
                        ));
                    } else {
                        let on = x.levels.is_empty() || x.levels.iter().any(|entry| entry == level);
                        let set: Set<bool> = Rc::new(move |widget, value| {
                            if let WidgetKind::Sliders(sliders) = &mut widget.kind {
                                set_level_list(&mut sliders.levels, level, value)
                            }
                        });
                rows.push(row(p, label, toggle(&id, control, on, set, p, cx)));
                    }
                }
            }
            WidgetKind::Palette(x) => {
                rows.push(choice_row(t("Swatch shape"), &id, "pswatch", x.swatch, &SHAPES, palette_set(|x, v| x.swatch = v), p, cx));
                rows.push(row(p, t("Columns"), slider(&id, "pcols", x.columns as f32, rng(kr::COLUMNS), 1.0, "", palette_set(|x, v: f32| x.columns = as_count(v)), p)));
                rows.push(row(p, t("Names and codes"), toggle(&id, "plabels", x.labels, palette_set(|x, v| x.labels = v), p, cx)));
            }
            WidgetKind::Weather(ww) => {
                rows.push(choice_row(t("Layout"), &id, "wlayout", ww.layout, &[(WeatherLayout::Hero, tk("Large")), (WeatherLayout::Compact, tk("One line")), (WeatherLayout::Sentence, tk("Sentence")), (WeatherLayout::Disc, tk("Disc")), (WeatherLayout::Hourly, tk("Hourly curve")), (WeatherLayout::Ribbon, tk("Weather ribbon")), (WeatherLayout::Thermometer, tk("Thermometer")), (WeatherLayout::HumidityRose, tk("Humidity rose"))], Rc::new(|w, v| {
                        if let WidgetKind::Weather(x) = &mut w.kind { x.layout = v }
                    }), p, cx));
                match ww.layout {
                    WeatherLayout::Hero => {
                        rows.push(row(p, t("Place name"), toggle(&id, "wplace", ww.location, weather_set(|x, v| x.location = v), p, cx)));
                        rows.push(row(p, t("Details"), toggle(&id, "wdetails", ww.details, weather_set(|x, v| x.details = v), p, cx)));
                    }
                    WeatherLayout::Sentence => {
                        rows.push(row(p, t("Place name"), toggle(&id, "wplace", ww.location, weather_set(|x, v| x.location = v), p, cx)));
                        for (i, label) in [tk("Clear"), tk("Partly cloudy"), tk("Cloudy"), tk("Fog"), tk("Drizzle"), tk("Rain"), tk("Snow"), tk("Thunderstorm")].into_iter().enumerate() {
                            let current = ww.sentences.get(i).cloned().unwrap_or_default();
                            let field = self.list_field(format!("dw-wsent-{id}-{i}"), &current, tk("Empty: the built-in sentence"), Rc::new(edit_field(&id, move |w, v| {
                                if let WidgetKind::Weather(x) = &mut w.kind {
                                    if x.sentences.len() <= i {
                                        x.sentences.resize(i + 1, String::new());
                                    }
                                    x.sentences[i] = v;
                                }
                            })), cx);
                            rows.push(row(p, &tr(label), div().w(px(TRACK_W_PX)).child(field).into_any_element()));
                        }
                    }
                    WeatherLayout::Disc => {
                        rows.push(row(p, t("Size"), slider(&id, "wdisc", ww.disc, kr::DISC_PX, 4.0, " px", weather_set(|x, v| x.disc = v), p)));
                        rows.push(row(p, t("Dotted ring"), toggle(&id, "wring", ww.dotted_ring, weather_set(|x, v| x.dotted_ring = v), p, cx)));
                    }
                    WeatherLayout::Hourly => {
                        rows.push(row(p, t("Hours"), slider(&id, "whours", ww.hours as f32, rng(kr::HOURS), 1.0, "", weather_set(|x, v: f32| x.hours = as_count(v)), p)));
                        rows.push(row(p, t("Fill under the curve"), toggle(&id, "wfill", ww.fill, weather_set(|x, v| x.fill = v), p, cx)));
                    }
                    WeatherLayout::Ribbon => {
                        rows.push(row(p, t("Days ahead"), slider(&id, "wdays", ww.days as f32, (ranges::WEATHER_DAYS.0 as f32, ranges::WEATHER_DAYS.1 as f32), 1.0, "", weather_set(|x, v: f32| x.days = as_count(v)), p)));
                        rows.push(row(p, t("Place name"), toggle(&id, "wplace", ww.location, weather_set(|x, v| x.location = v), p, cx)));
                    }
                    WeatherLayout::Compact | WeatherLayout::Thermometer | WeatherLayout::HumidityRose => {}
                }
            }
            WidgetKind::Date(x) => {
                rows.push(choice_row(t("Layout"), &id, "dlayout", x.layout, &[(dw::DateLayout::Month, tk("Month")), (dw::DateLayout::Week, tk("Week strip")), (dw::DateLayout::Agenda, tk("Coming up")), (dw::DateLayout::Tile, tk("Date tile")), (dw::DateLayout::Ticket, tk("Date ticket")), (dw::DateLayout::Perpetual, tk("Perpetual calendar")), (dw::DateLayout::MoonCalendar, tk("Moon calendar"))], date_set(|x, v| x.layout = v), p, cx));
                if matches!(x.layout, dw::DateLayout::Month | dw::DateLayout::Week | dw::DateLayout::Agenda) {
                    rows.push(choice_row(t("Marker shape"), &id, "dmarker", x.marker, &SHAPES, date_set(|x, v| x.marker = v), p, cx));
                }
                match x.layout {
                    dw::DateLayout::Month => {
                        rows.push(row(p, t("Week numbers"), toggle(&id, "dweeks", x.week_numbers, date_set(|x, v| x.week_numbers = v), p, cx)));
                        rows.push(row(p, t("Event dots"), toggle(&id, "ddots", x.event_dots, date_set(|x, v| x.event_dots = v), p, cx)));
                    }
                    dw::DateLayout::Week => rows.push(row(p, t("Event dots"), toggle(&id, "ddots", x.event_dots, date_set(|x, v| x.event_dots = v), p, cx))),
                    dw::DateLayout::Agenda => rows.push(row(p, t("Rows"), slider(&id, "drows", x.rows as f32, rng(kr::AGENDA_ROWS), 1.0, "", date_set(|x, v: f32| x.rows = as_count(v)), p))),
                    dw::DateLayout::Tile | dw::DateLayout::Ticket | dw::DateLayout::Perpetual | dw::DateLayout::MoonCalendar => {}
                }
                rows.push(hint(t("Events come from Studio → Calendar."), p));
            }
            WidgetKind::Sky(x) => {
                rows.push(choice_row(t("Shows"), &id, "slayout", x.layout, &[(dw::SkyLayout::SunArc, tk("Sun arc")), (dw::SkyLayout::Moon, tk("Moon phase")), (dw::SkyLayout::Globe, tk("Day and night globe"))], sky_set(|x, v| x.layout = v), p, cx));
                rows.push(row(p, t("Size"), slider(&id, "ssize", x.size, kr::SKY_SIZE_PX, 4.0, " px", sky_set(|x, v| x.size = v), p)));
                match x.layout {
                    dw::SkyLayout::SunArc => {
                        rows.push(row(p, t("Arc height"), slider(&id, "sarc", x.arc_height, kr::ARC_HEIGHT, 0.01, "", sky_set(|x, v| x.arc_height = v), p)));
                        rows.push(row(p, t("Dashed path"), toggle(&id, "sdash", x.dashed, sky_set(|x, v| x.dashed = v), p, cx)));
                        rows.push(row(p, t("Hour ticks"), toggle(&id, "sticks", x.ticks, sky_set(|x, v| x.ticks = v), p, cx)));
                    }
                    dw::SkyLayout::Moon => rows.push(row(p, t("Shaded"), toggle(&id, "sshade", x.shaded, sky_set(|x, v| x.shaded = v), p, cx))),
                    dw::SkyLayout::Globe => rows.push(row(p, t("Moon"), toggle(&id, "smoon", x.moon, sky_set(|x, v| x.moon = v), p, cx))),
                }
                if x.layout != dw::SkyLayout::Globe {
                    rows.push(row(p, t("Labels"), toggle(&id, "slabels", x.labels, sky_set(|x, v| x.labels = v), p, cx)));
                }
                rows.push(hint(t("Uses your location from Studio → Date, time & location. Nothing is fetched from the network."), p));
            }
            WidgetKind::WorldClock(wc) => {
                // Its own cities, in the order they show: edit a name, move
                // it up or down, or remove it. Empty: the World clock
                // plugin's cities.
                if wc.cities.is_empty() {
                    rows.push(hint(t("No cities of its own: it follows your World clock cities. Add one below to use your own list."), p));
                }
                for (i, city) in wc.cities.iter().enumerate() {
                    let field = self.list_field(format!("dw-city-{id}-{i}"), city, tk("City name or time zone, e.g. Tokyo or Europe/Lisbon"), Rc::new(edit_field(&id, move |w, v| {
                            if let WidgetKind::WorldClock(x) = &mut w.kind && x.cities.len() > i { x.cities[i] = v.trim().to_string(); }
                        })), cx);
                    let total = wc.cities.len();
                    let controls = div()
                        .row()
                        .items_center()
                        .gap(px(SPACE_6_PX))
                        .flex_1()
                        .child(div().flex_1().min_w(px(0.0)).child(field).into_any_element())
                        .child(city_button(CityMove::Up, &id, i, total, p, cx))
                        .child(city_button(CityMove::Down, &id, i, total, p, cx))
                        .child(city_button(CityMove::Remove, &id, i, total, p, cx))
                        .into_any_element();
                    rows.push(row(p, if i == 0 { t("Cities") } else { "" }, controls));
                }
                let add = self.list_field(format!("dw-city-add-{id}"), "", tk("City name or time zone, e.g. Tokyo or Europe/Lisbon"), Rc::new(|_: &mut ShellConfig, _: String| {}), cx);
                let (wid, add_field) = (id.clone(), add.clone());
                let add_button = div()
                    .id(SharedString::from(format!("dw-city-add-btn-{id}")))
                    .h(px(DIM_34_PX))
                    .px(px(SPACE_14_PX))
                    .flex_none()
                    .rounded_full()
                    .row()
                    .items_center()
                    .gap(px(SPACE_6_PX))
                    .cursor_pointer()
                    .bg(p.primary.with_alpha(ALPHA_14).hsla())
                    .text_color(p.primary.hsla())
                    .font_weight(FontWeight::MEDIUM)
                    .child(mandara_ui::icons::icon("plus", ICON_14_PX, p.primary))
                    .child(t("Add"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let value = add_field.read(cx).value.clone();
                        this.list_fields.retain(|k, _| !k.starts_with(&format!("dw-city-{wid}-")));
                        edit(cx, &wid, move |w| {
                            if let WidgetKind::WorldClock(x) = &mut w.kind { add_city(&mut x.cities, &value); }
                        });
                        add_field.update(cx, |f, _| f.set(""));
                    }))
                    .into_any_element();
                let add_row = div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_6_PX))
                    .flex_1()
                    .child(div().flex_1().min_w(px(0.0)).child(add).into_any_element())
                    .child(add_button)
                    .into_any_element();
                rows.push(row(p, t("Add"), add_row));
                rows.push(row(p, t("Max cities"), slider(&id, "wmax", wc.max_cities() as f32, rng(ranges::WORLD_CLOCK_MAX_CITIES), 1.0, "", world_set(|x, v: f32| x.max_cities = as_count(v)), p)));
                rows.push(hint(t("Each city is a name or an IANA time zone. Names it can't find are skipped."), p));
                rows.push(row(p, t("Hours ahead or behind"), toggle(&id, "woffsets", wc.offsets, world_set(|x, v| x.offsets = v), p, cx)));
                rows.push(row(p, t("Side by side"), toggle(&id, "wrow", wc.horizontal, world_set(|x, v| x.horizontal = v), p, cx)));
            }
            WidgetKind::Countdown(c) => {
                // One widget, its tiles picked here: one tile, two side
                // by side, or the four-tile grid.
                let shown = c.measures();
                let tile_set = |measure: dw::CountdownMeasure| -> Set<bool> {
                    Rc::new(move |w, on| {
                        if let WidgetKind::Countdown(x) = &mut w.kind {
                            let mut picked = x.measures();
                            if on {
                                if !picked.contains(&measure) {
                                    picked.push(measure);
                                    picked.sort_by_key(|m| dw::CountdownMeasure::ALL.iter().position(|a| a == m));
                                }
                            } else {
                                picked.retain(|m| *m != measure);
                            }
                            // The last tile on screen stays on: an empty
                            // countdown would be no widget at all.
                            if !picked.is_empty() {
                                x.tiles = picked;
                            }
                        }
                    })
                };
                for (measure, label, key) in [
                    (dw::CountdownMeasure::Minutes, tk("Minutes left"), "ct-minutes"),
                    (dw::CountdownMeasure::Week, tk("Week"), "ct-week"),
                    (dw::CountdownMeasure::Month, tk("Month"), "ct-month"),
                    (dw::CountdownMeasure::Year, tk("Year"), "ct-year"),
                    (dw::CountdownMeasure::Date, tk("Your date"), "ct-date"),
                ] {
                    rows.push(row(p, t(label), toggle(&id, key, shown.contains(&measure), tile_set(measure), p, cx)));
                }
                if shown.contains(&dw::CountdownMeasure::Minutes) {
                    rows.push(choice_row(t("Minutes tile shape"), &id, "cbadge", c.badge_shape, &SHAPES, Rc::new(|w, v| {
                                if let WidgetKind::Countdown(x) = &mut w.kind { x.badge_shape = v }
                            }), p, cx));
                }
                rows.push(hint(t("One tile, two side by side, or all four — the same countdown widget, showing the measures you pick."), p));
                if shown.contains(&dw::CountdownMeasure::Date) {
                    let title = self.list_field(format!("dw-ctitle-{id}"), &c.title, tk("What is coming (empty: New Year)"), Rc::new(edit_field(&id, |w, v| {
                            if let WidgetKind::Countdown(x) = &mut w.kind { x.title = v }
                        })), cx);
                    rows.push(row(p, t("Title"), div().w(px(TRACK_W_PX)).child(title).into_any_element()));
                    let date = self.list_field(format!("dw-cdate-{id}"), &c.date, tk("YYYY-MM-DD (empty: next New Year)"), Rc::new(edit_field(&id, |w, v| {
                            if let WidgetKind::Countdown(x) = &mut w.kind { x.date = v.trim().to_string() }
                        })), cx);
                    rows.push(row(p, t("Date"), div().w(px(TRACK_W_PX)).child(date).into_any_element()));
                    rows.push(row(p, t("Show the date"), toggle(&id, "cshow", c.show_date, Rc::new(|w, v| {
                                if let WidgetKind::Countdown(x) = &mut w.kind { x.show_date = v }
                            }), p, cx)));
                    rows.push(row(p, t("Count the days since"), toggle(&id, "cup", c.count_up, Rc::new(|w, v| {
                                if let WidgetKind::Countdown(x) = &mut w.kind { x.count_up = v }
                            }), p, cx)));
                }
            }
            WidgetKind::Tasks(x) => {
                rows.push(row(p, t("Rows"), slider(&id, "tarows", x.rows as f32, rng(kr::TASKS_ROWS), 1.0, "", tasks_set(|x, v: f32| x.rows = as_count(v)), p)));
                let f = self.list_field(format!("dw-tlist-{id}"), &x.list, tk("List name or id (empty: all lists)"), Rc::new(edit_field(&id, |w, v| {
                        if let WidgetKind::Tasks(x) = &mut w.kind { x.list = v.trim().to_string() }
                    })), cx);
                rows.push(row(p, t("List"), div().w(px(TRACK_W_PX)).child(f).into_any_element()));
                rows.push(row(p, t("Show completed"), toggle(&id, "tcompleted", x.show_completed, tasks_set(|x, v| x.show_completed = v), p, cx)));
                rows.push(choice_row(t("Tab"), &id, "ttab", x.tab, &[(dw::TasksTab::Todo, tk("To-do")), (dw::TasksTab::Notes, tk("Notes"))], tasks_set(|x, v| x.tab = v), p, cx));
                rows.push(hint(t("Tick and delete tasks on the card, or click a note to open it. Adding happens in the panel, with the card's +."), p));
            }
            WidgetKind::Card(c) if dc::parse_plugin_card(&c.card).is_some() => {
                let opts: PluginCardOptions = dc::options(c);
                let set = |f: fn(&mut PluginCardOptions, f32)| -> Set<f32> { Rc::new(move |w, v| plugin_card_edit(w, |o| f(o, v))) };
                rows.push(row(p, t("Width"), slider(&id, "pw", opts.width, (dc::ranges::PLUGIN_CARD_WIDTH.min, dc::ranges::PLUGIN_CARD_WIDTH.max), dc::ranges::PLUGIN_CARD_WIDTH.step, " px", set(|o, v| o.width = v), p)));
                rows.push(row(p, t("Height"), slider(&id, "ph", opts.height, (dc::ranges::PLUGIN_CARD_HEIGHT.min, dc::ranges::PLUGIN_CARD_HEIGHT.max), dc::ranges::PLUGIN_CARD_HEIGHT.step, " px", set(|o, v| o.height = v), p)));
            }
            WidgetKind::Card(_) => rows.push(hint(t("An interactive card — its own settings are with the cards."), p)),
        }
        rows
    }

    /// The font: a role, or a family of its own from the font picker.
    fn font_rows(&mut self, id: &str, look: &dw::Look, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = vec![choice_row(t("Font"), id, "font", look.font, &FONTS, look_set(|l, v| l.font = v), p, cx)];
        if look.font == FontRole::Custom {
            let picker = self.widget_font_picker(id, cx);
            let fallback = mandara_config::TypographyConfig::or(&cfg.typography.widgets_font, &cfg.typography.display_font).to_string();
            picker.update(cx, |f, _| f.sync(&look.font_family, Some(&fallback)));
            rows.push(row(p, t("Family"), picker.into_any_element()));
        }
        rows
    }

    /// The selected widget's font picker (one at a time).
    fn widget_font_picker(&mut self, id: &str, cx: &mut Context<Self>) -> Entity<FontSelect> {
        if let Some((_, f)) = cx.global::<PageState>().font_select.as_ref().filter(|(w, _)| w == id) {
            return f.clone();
        }
        let wid = id.to_string();
        let f = cx.new(|_| {
            FontSelect::new(
                format!("dw-font-{id}"),
                Rc::new(move |family, _, cx| {
                    edit(cx, &wid, move |w| {
                        if let Some(l) = w.kind.look_mut() {
                            l.font_family = family;
                        }
                    })
                }),
            )
        });
        cx.global_mut::<PageState>().font_select = Some((id.to_string(), f.clone()));
        f
    }

    fn look_rows(&mut self,
        widget: &DesktopWidget, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (id, kind) = (widget.id.as_str(), &widget.kind);
        let Some(look) = kind.look() else {
            return Vec::new();
        };
        let mut rows = if kind.has_text() {
            self.font_rows(id, look, cfg, p, cx)
        } else {
            vec![locked_control(
                t("Font"),
                t("Add a header to use text settings with this layout."),
                p,
            )]
        };
        if kind.has_foreground() {
            rows.push(choice_row(t("Colour"), id, "tone", look.tone, &TONES, look_set(|l, v| l.tone = v), p, cx));
        } else {
            rows.push(locked_control(t("Colour"),t("Add a header to use text settings with this layout."),p));
        }
        if kind.has_foreground() && look.tone == Tone::Custom {
            let f = self.list_field(format!("dw-color-{id}"), &look.custom_color, "#e8d9b0 / oklch(0.85 0.06 85)", Rc::new(edit_field(id, |w, v| {
                    if let Some(l) = w.kind.look_mut() { l.custom_color = v }
                })), cx);
            rows.push(row(p, t("Custom colour"), div().w(px(TRACK_W_PX)).child(f).into_any_element()));
        }
        // A palette widget's swatches are fixed data colours: the accent
        // reaches nothing in it, so it isn't offered. The shape clock is
        // one tonal container and its ink: no mark takes an accent
        // colour either, so it isn't offered there.
        let shape_clock = matches!(kind, WidgetKind::Clock(c) if c.face == ClockFace::Shape);
        if !matches!(kind, WidgetKind::Palette(_)) && !shape_clock {
            rows.push(choice_row(t("Accent"), id, "accent", look.accent, &TONES, look_set(|l, v| l.accent = v), p, cx));
            if look.accent == Tone::Custom {
                let f = self.list_field(format!("dw-accent-{id}"), &look.custom_accent, "#4fd1c5 / oklch(0.78 0.12 190)", Rc::new(edit_field(id, |w, v| {
                        if let Some(l) = w.kind.look_mut() { l.custom_accent = v }
                    })), cx);
                rows.push(row(p, t("Custom accent"), div().w(px(TRACK_W_PX)).child(f).into_any_element()));
            }
        }
        match kind.alignment() {
            Alignment::Content => rows.push(choice_row(t("Alignment"), id, "align", look.align, &ALIGNS, look_set(|look, value| look.align = value), p, cx,
            )),
            Alignment::Header => {
                rows.push(choice_row(
                    t("Alignment"),
                    id,
                    "align",
                    look.align,
                    &ALIGNS,
                    look_set(|look, value| look.align = value),
                    p,
                    cx,
                ));
                rows.push(hint(
                    t("Alignment applies to the header in this layout."),
                    p,
                ));
            }
            Alignment::Fixed => rows.push(locked_control(
                t("Alignment"),
                t("This layout fixes its text positions. Add a header to align it separately."),
                p,
            )),
        }
        rows.push(choice_row(t("Effect"), id, "effect", look.effect, &EFFECTS, look_set(|l, v| l.effect = v), p, cx));
        if look.effect != Effect::None {
            rows.push(row(p, t("Effect strength"), slider(id, "strength", look.effect_strength, ranges::EFFECT_STRENGTH, 0.05, "×", look_f32(|l, v| l.effect_strength = v), p)));
        }
        rows
    }
}

/// A titled group of rows in the editor: the title over one tonal surface
/// holding the rows at settings-row height, with no divider lines (M3E
/// separates with tone and containment, like every other Studio page).
fn section(title: &str, rows: Vec<AnyElement>, p: &MandaraPalette) -> AnyElement {
    let mut body = div().row().flex_col();
    for r in rows {
        body = body.child(div().min_h(px(M3_ROW_MIN_H_PX)).px(px(M3_ROW_PAD_X_PX)).py(px(M3_ROW_PAD_Y_PX)).row().items_center().child(r));
    }
    div()
        .row()
        .flex_col()
        .gap(px(GROUP_HEADER_GAP_PX))
        .child(group_title(title, p))
        .child(mandara_ui::components::surfaces::CardSurface::card_surface(div(), SHAPE_XL_PX, mandara_ui::components::surfaces::Fill(p.surface_container_low, None), Vec::new(), p).p(px(SPACE_6_PX)).child(body))
        .into_any_element()
}

/// One round step button in the sheet's header: the neighbouring widget,
/// dimmed at either end of the list.
#[allow(clippy::too_many_arguments)]
fn step_button(id: SharedString, glyph: &'static str, enabled: bool, widget_id: &str, dir: i32, label: &'static str, p: &MandaraPalette, cx: &mut Context<StudioView>) -> AnyElement {
    let wid = widget_id.to_string();
    div()
        .id(id)
        .size(px(DIM_40_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .bg(p.surface_container_high.hsla())
        .when(enabled, |el| el.cursor_pointer().hover(|s| s.bg(p.primary.with_alpha(ALPHA_14).hsla())))
        .when(!enabled, |el| el.opacity(ALPHA_30))
        .tooltip(tip(t(label), p))
        .child(mandara_ui::icons::icon(glyph, ICON_17_PX, p.on_surface_variant))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            if enabled {
                this.step_widget(&wid, dir, cx);
            }
        }))
        .into_any_element()
}

/// The sheet face to show: the remembered one when this widget has it,
/// else Place (the face every widget has).
fn editor_tab_for(available: &[EditorTab], stored: EditorTab) -> EditorTab {
    available.iter().copied().find(|tab| *tab == stored).unwrap_or(EditorTab::Place)
}

/// The index one step from `at` in a list of `len`, if there is one.
fn step_index(at: usize, dir: i32, len: usize) -> Option<usize> {
    let next = at as i64 + i64::from(dir);
    (next >= 0 && (next as usize) < len).then_some(next as usize)
}

fn locked_control(label: &str, reason: &str, p: &MandaraPalette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(SPACE_6_PX))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(SPACE_8_PX))
                .child(mandara_ui::icons::icon(
                    "lock",
                    ICON_12_PX,
                    p.on_surface_variant,
                ))
                .child(div().text_size(px(TEXT_12_PX)).child(label.to_string())),
        )
        .child(hint(reason, p))
        .into_any_element()
}

fn level_locked(levels: &[String], level: &str) -> bool {
    levels.len() == 1 && levels[0] == level
}

fn hint(text: &str, p: &MandaraPalette) -> AnyElement {
    div().text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(text)).into_any_element()
}

/// The gallery with nothing to offer: a tonal shape seat, one sentence and
/// where to bring widget kinds back.
fn empty_state(p: &MandaraPalette) -> AnyElement {
    div()
        .rounded(px(SHAPE_XL_PX))
        .bg(p.surface_container_low.hsla())
        .p(px(SPACE_24_PX))
        .row()
        .flex_col()
        .items_center()
        .gap(px(SPACE_10_PX))
        .child(
            div()
                .size(px(DIM_56_PX))
                .rounded(px(SHAPE_LG_PX))
                .bg(p.primary_container.hsla())
                .row()
                .items_center()
                .justify_center()
                .child(mandara_ui::icons::icon("grid", ICON_24_PX, p.primary)),
        )
        .child(div().text_size(px(M3_TITLE_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface.hsla()).child(t("No widgets yet.")))
        .child(
            div()
                .max_w(px(DIM_420_PX))
                .text_size(px(M3_BODY_PX))
                .line_height(px(M3_BODY_LEADING_PX))
                .text_color(p.on_surface_variant.hsla())
                .child(mandara_ui::bidi::paragraph(t("Widget kinds come from plugins: switch them on or off in Studio → Plugins (Desktop widgets)."))),
        )
        .into_any_element()
}

fn clock_set<T: 'static>(f: fn(&mut mandara_config::desktop_widgets::ClockWidget, T)) -> Set<T> {
    Rc::new(move |w, v| {
        if let WidgetKind::Clock(c) = &mut w.kind {
            f(c, v)
        }
    })
}

/// `fn name<T>(f: fn(&mut Type, T)) -> Set<T>`: edits a widget of kind
/// `Variant`.
macro_rules! kind_setter {
    ($($name:ident: $variant:ident($ty:ty)),* $(,)?) => {$(
        fn $name<T: 'static>(f: fn(&mut $ty, T)) -> Set<T> {
            Rc::new(move |w, v| {
                if let WidgetKind::$variant(x) = &mut w.kind {
                    f(x, v)
                }
            })
        }
    )*};
}

kind_setter!(media_set: Media(dw::MediaWidget), fetch_set: Fetch(dw::FetchWidget), screen_set: ScreenTime(dw::ScreenTimeWidget), prayer_set: Prayer(dw::PrayerWidget), search_set: Search(dw::SearchWidget), glance_set: Glance(dw::GlanceWidget), profile_set: Profile(dw::ProfileWidget), tiles_set: Shortcuts(dw::ShortcutsWidget), toggles_set: Toggles(dw::TogglesWidget), sliders_set: Sliders(dw::SlidersWidget), palette_set: Palette(dw::PaletteWidget), weather_set: Weather(dw::WeatherWidget), date_set: Date(dw::DateWidget), sky_set: Sky(dw::SkyWidget), github_set: Github(dw::GithubWidget), currency_set: Currency(dw::CurrencyWidget), ai_set: AiUsage(dw::AiUsageWidget), world_set: WorldClock(dw::WorldClockWidget), tasks_set: Tasks(dw::TasksWidget));

/// What a world clock city row's buttons do.
#[derive(Copy, Clone)]
enum CityMove {
    Up,
    Down,
    Remove,
}

/// Adds `raw` (trimmed) to `cities` unless it is empty or already there.
/// Returns whether it added.
fn add_city(cities: &mut Vec<String>, raw: &str) -> bool {
    let city = raw.trim();
    if city.is_empty() || cities.iter().any(|c| c.eq_ignore_ascii_case(city)) {
        return false;
    }
    cities.push(city.to_string());
    true
}

/// Moves city `i` one step toward the start (`up`) or the end of `cities`.
fn move_city(cities: &mut [String], i: usize, up: bool) {
    let Some(j) = (if up { i.checked_sub(1) } else { i.checked_add(1) }) else { return };
    if j < cities.len() && i < cities.len() {
        cities.swap(i, j);
    }
}

/// Removes city `i` from `cities`, if there is one.
fn remove_city(cities: &mut Vec<String>, i: usize) {
    if i < cities.len() {
        cities.remove(i);
    }
}

/// One small round button on a city row: move the city up or down, or
/// remove it. Structural edits drop the row fields' cached entities, so
/// every field re-reads the city now at its index.
fn city_button(kind: CityMove, widget_id: &str, index: usize, total: usize, p: &MandaraPalette, cx: &mut Context<StudioView>) -> AnyElement {
    let (icon_name, enabled) = match kind {
        CityMove::Up => ("chevron-up", index > 0),
        CityMove::Down => ("chevron-down", index + 1 < total),
        CityMove::Remove => ("trash", true),
    };
    let wid = widget_id.to_string();
    let what = match kind {
        CityMove::Up => "up",
        CityMove::Down => "down",
        CityMove::Remove => "remove",
    };
    div()
        .id(SharedString::from(format!("dw-city-{what}-{widget_id}-{index}")))
        .size(px(DIM_28_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(p.surface_container_high.hsla()))
        .when(!enabled, |el| el.opacity(DISABLED_OPACITY))
        .child(mandara_ui::icons::icon(icon_name, ICON_14_PX, p.on_surface_variant))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.list_fields.retain(|k, _| !k.starts_with(&format!("dw-city-{wid}-")));
            edit(cx, &wid, move |w| {
                if let WidgetKind::WorldClock(x) = &mut w.kind {
                    match kind {
                        CityMove::Up => move_city(&mut x.cities, index, true),
                        CityMove::Down => move_city(&mut x.cities, index, false),
                        CityMove::Remove => remove_city(&mut x.cities, index),
                    }
                }
            });
        }))
        .into_any_element()
}

/// A count slider's setter (the slider works in `f32`).
/// Adds or removes `level` from a sliders widget's list (empty = both).
fn set_level_list(levels: &mut Vec<String>, level: &str, on: bool) {
    if levels.is_empty() {
        *levels = vec!["volume".into(), "brightness".into()];
    }
    levels.retain(|l| l != level);
    // One of them always shows (an empty list means both).
    if on || levels.is_empty() {
        levels.push(level.into());
        levels.sort();
        levels.reverse();
    }
}

fn rng((lo, hi): (u32, u32)) -> (f32, f32) {
    (lo as f32, hi as f32)
}

fn as_count(v: f32) -> u32 {
    v.round().max(0.0) as u32
}

fn face_set<T: 'static>(f: fn(&mut dw::FaceOptions, T)) -> Set<T> {
    Rc::new(move |w, v| {
        if let WidgetKind::Clock(c) = &mut w.kind {
            f(&mut c.face_options, v)
        }
    })
}

fn analog_set<T: 'static>(f: fn(&mut dw::AnalogOptions, T)) -> Set<T> {
    Rc::new(move |w, v| {
        if let WidgetKind::Clock(c) = &mut w.kind {
            f(&mut c.analog, v)
        }
    })
}

fn look_set<T: 'static>(f: fn(&mut dw::Look, T)) -> Set<T> {
    Rc::new(move |w, v| {
        if let Some(l) = w.kind.look_mut() {
            f(l, v)
        }
    })
}

fn look_f32(f: fn(&mut dw::Look, f32)) -> Set<f32> {
    look_set(f)
}

/// Edits a plugin card's options.
fn plugin_card_edit(w: &mut DesktopWidget, f: impl FnOnce(&mut PluginCardOptions)) {
    if let WidgetKind::Card(c) = &mut w.kind {
        let mut o: PluginCardOptions = dc::options(c);
        f(&mut o);
        dc::set_options(c, &o);
    }
}

/// A labelled choice: beside the label when it fits on one line there,
/// else a balanced grid under it (see [`PageState::choice_room`]).
fn choice_row_of(p: &MandaraPalette, label: &str, items: Vec<ChoiceItem>, cx: &Context<StudioView>) -> AnyElement {
    let (beside, under) = cx.try_global::<PageState>().and_then(|s| s.choice_room).unwrap_or((f32::INFINITY, f32::INFINITY));
    match placed(items, beside, under, &WIDGET_CHOICE, p) {
        (control, false) => row(p, label, control),
        (control, true) => div()
            .row()
            .flex_col()
            .cross_start()
            .gap(px(SPACE_8_PX))
            .child(div().text_size(px(TEXT_13_PX)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface.hsla()).child(mandara_ui::bidi::paragraph(label.to_string())))
            .child(control)
            .into_any_element(),
    }
}

/// Ends a drag: the widget re-anchors to the anchor nearest its centre,
/// keeps its place, and the config is written (once).
fn drop_drag(pw: f32, ph: f32, cx: &mut Context<StudioView>) {
    let Some(d) = cx.global_mut::<PageState>().drag.take() else { return;
    };
    let place = d.place.clone();
    edit(cx, &d.id, move |w| {
        let (left, top) = place.origin((pw, ph), d.size);
        let (cx_f, cy_f) = ((left + d.size.0 / 2.0) / pw, (top + d.size.1 / 2.0) / ph);
        let pick = |f: f32| {
            if f < 1.0 / 3.0 { 0 } else if f > 2.0 / 3.0 { 2 } else { 1
            }
        };
        w.place.anchor = Anchor::ALL[pick(cy_f) * 3 + pick(cx_f)];
        let (x, y) = w.place.offset_for((pw, ph), d.size, (left, top));
        w.place.x = x;
        w.place.y = y;
    });
    cx.notify();
}

fn edit_field(id: &str, f: impl Fn(&mut DesktopWidget, String) + 'static) -> impl Fn(&mut ShellConfig, String) + 'static {
    let id = id.to_string();
    move |c, v| {
        dw::migrate_depth_clock(c);
        if let Some(w) = c.desktop.widgets.get_mut(&id) {
            f(w, v);
        }
        dw::sync_depth_clock(c);
    }
}

/// A setting: its label in a fixed column, then the control at the row's
/// end, as on every Studio settings row (the row's own height and padding
/// come from [`section`]).
fn row(p: &MandaraPalette, label: &str, control: AnyElement) -> AnyElement {
    div()
        .row()
        .items_center()
        .gap(px(SPACE_18_PX))
        .w_full()
        .child(div().w(px(ROW_LABEL_W_PX)).flex_none().text_size(px(TEXT_15_PX)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface.hsla()).child(mandara_ui::bidi::paragraph(label.to_string())))
        .child(div().flex_1().min_w(px(0.0)).row().items_center().justify_end().child(control))
        .into_any_element()
}

fn toggle(id: &str, what: &str, on: bool, set: Set<bool>, p: &MandaraPalette, cx: &mut Context<StudioView>) -> AnyElement {
    let id = id.to_string();
    div()
        .id(SharedString::from(format!("dw-t-{what}-{id}")))
        .cursor_pointer()
        .child(crate::app::expressive::switch(on, p))
        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
            let set = set.clone();
            edit(cx, &id, move |w| set(w, !on));
        }))
        .into_any_element()
}

/// A slider that writes at most once a frame (the latest value).
#[allow(clippy::too_many_arguments)]
fn slider(id: &str, what: &str, value: f32, (min, max): (f32, f32), step: f32, unit: &str, set: Set<f32>, p: &MandaraPalette) -> AnyElement {
    let frac = ((value - min) / (max - min)).clamp(0.0, 1.0);
    let wid = id.to_string();
    let slider_id = SharedString::from(format!("dw-s-{what}-{id}"));
    // The readout follows the fill while the slider is held.
    let snap = move |f: f32| ((min + (max - min) * f) / step).round() * step;
    let text = {
        let unit = unit.to_string();
        move |v: f32| {
            if step >= 1.0 { format!("{v:.0}{unit}") } else if step >= 0.05 { format!("{v:.2}{unit}") } else { format!("{v:.3}{unit}")
            }
        }
    };
    let shown = text(mandara_ui::slider_model::held(&gpui::ElementId::Name(slider_id.clone())).map_or(value, snap));
    div()
        .row()
        .items_center()
        .gap(px(SPACE_12_PX))
        .child(div().w(px(TRACK_W_PX)).child(mandara_ui::kit::slider_with_label(slider_id, frac, p, move |f| text(snap(f)).into(), move |f, window, cx| {
            let v = ((min + (max - min) * f) / step).round() * step;
            let set = set.clone();
            edit(cx, &wid, move |w| set(w, v));
            mandara_ui::slider_model::next_frame(window)
        })))
        .child(div().w(px(DIM_76_PX)).text_end().text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).font_features(mandara_ui::fonts::tabular_nums()).child(shown))
        .into_any_element()
}

fn choice_row<T: Copy + PartialEq + 'static>(label: &str, id: &str, what: &str, current: T, options: &[(T, &'static str)], set: Set<T>, p: &MandaraPalette, cx: &mut Context<StudioView>) -> AnyElement {
    let items = options
        .iter()
        .enumerate()
        .map(|(i, (v, label))| {
            let (v, set, wid) = (*v, set.clone(), id.to_string());
            ChoiceItem::new(
                SharedString::from(format!("dw-c-{what}-{i}-{id}")),
                tr(label),
                v == current,
                cx.listener(move |_, _: &ClickEvent, _, cx| {
                    let set = set.clone();
                    edit(cx, &wid, move |w| set(w, v));
                }),
            )
        })
        .collect();
    choice_row_of(p, label, items, cx)
}

fn anchors(id: &str, current: Anchor, p: &MandaraPalette) -> AnyElement {
    let widget_id = id.to_string();
    anchor_grid(id, current, p, Rc::new(move |anchor, cx| {
            edit(cx, &widget_id, move |w| {
        let (fx, fy) = w.place.anchor.fraction();
        let (nx, ny) = anchor.fraction();
        w.place.x += fx - nx;
        w.place.y += fy - ny;
        w.place.anchor = anchor;
    })
        }))
}

pub(super) fn anchor_grid(id: &str, current: Anchor, p: &MandaraPalette, callback: Rc<dyn Fn(Anchor, &mut gpui::App)>) -> AnyElement {
    let cells = Anchor::ALL.into_iter().zip(ANCHOR_GLYPHS).map(|(a, glyph)| {
        let on = a == current;
        let callback = callback.clone();
        let id = id.to_string();
        div()
            .id(SharedString::from(format!("dw-a-{a:?}-{id}")))
            .size(px(DIM_24_PX))
            .rounded(px(RADIUS_6_PX))
            .row()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(px(TEXT_12_PX))
            .when(on, |el| {
                    el.bg(p.primary.hsla()).text_color(p.on_primary.hsla())
                })
            .when(!on, |el| {
                    el.bg(p.surface_container_high.hsla()).text_color(p.on_surface_variant.hsla())
                })
            .child(glyph)
            .on_click(move |_, _, cx| callback(a, cx))
    });
    div().w(px(DIM_88_PX)).row().flex_wrap().gap(px(SPACE_3_PX)).children(cells).into_any_element()
}

fn displays(id: &str, current: &[String], cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<StudioView>) -> AnyElement {
    let mut names: Vec<String> = cfg.displays.profiles.iter().flat_map(|pr| pr.outputs.iter().map(|o| o.name.clone())).chain(cfg.displays.primary.clone()).collect();
    // The displays connected now, saved display profiles or not.
    names.extend(mandara_ui::outputs::geometries(cx).into_iter().map(|g| g.name).filter(|n| !n.is_empty()));
    names.extend(current.iter().cloned());
    names.sort();
    names.dedup();
    let all = current.is_empty();
    type EditList = Rc<dyn Fn(&mut Vec<String>)>;
    let chip = |label: String, on: bool, idk: String, f: EditList, cx: &mut Context<StudioView>| {
        let id = id.to_string();
        div()
            .id(SharedString::from(format!("dw-d-{idk}-{id}")))
            .px(px(SPACE_10_PX))
            .h(px(DIM_28_PX))
            .rounded_full()
            .row()
            .items_center()
            .cursor_pointer()
            .text_size(px(TEXT_12_PX))
            .when(on, |el| {
                el.bg(p.primary.hsla()).text_color(p.on_primary.hsla())
            })
            .when(!on, |el| {
                el.bg(p.surface_container_high.hsla()).text_color(p.on_surface_variant.hsla())
            })
            .child(label)
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                let f = f.clone();
                edit(cx, &id, move |w| f(&mut w.place.displays));
            }))
            .into_any_element()
    };
    let mut chips = vec![chip(t("Every display").to_string(), all, "all".into(), Rc::new(|d: &mut Vec<String>| d.clear()), cx)];
    for n in names {
        let on = current.iter().any(|c| c == &n);
        let name = n.clone();
        chips.push(chip(n.clone(), on, n, Rc::new(move |d: &mut Vec<String>| {
            if let Some(i) = d.iter().position(|x| *x == name) {
                d.remove(i);
            } else {
                d.push(name.clone());
            }
        }), cx));
    }
    div().row().flex_wrap().gap(px(SPACE_4_PX)).children(chips).into_any_element()
}

/// Fit the painter’s visible bounds and render at the display’s pixel density.
fn tile_pixels(logical: (f32, f32), density: f32) -> (u32, u32) {
    let density = if density.is_finite() { density.clamp(PREVIEW_DENSITY, TILE_MAX_DENSITY) } else { PREVIEW_DENSITY };
    ((logical.0.max(1.0) * density).ceil() as u32, (logical.1.max(1.0) * density).ceil() as u32)
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn thumbnails_follow_display_density_without_upscaling_small_rasters() {
        assert_eq!(tile_pixels((180.0, 135.0), 1.0), (360, 270));
        assert_eq!(tile_pixels((180.0, 135.0), 2.0), (360, 270));
        assert_eq!(tile_pixels((180.0, 135.0), 3.0), (540, 405));
        assert_eq!(tile_pixels((180.0, 135.0), 8.0), (720, 540));
        assert_eq!(tile_pixels((180.0, 135.0), f32::NAN), (360, 270));
    }
}

#[cfg(test)]
mod editor_state_tests {
    use super::*;

    #[test]
    fn stepping_stops_at_both_ends_of_the_list() {
        assert_eq!(step_index(0, -1, 3), None);
        assert_eq!(step_index(0, 1, 3), Some(1));
        assert_eq!(step_index(1, -1, 3), Some(0));
        assert_eq!(step_index(2, 1, 3), None);
        assert_eq!(step_index(0, 1, 0), None);
    }

    #[test]
    fn a_face_the_widget_hasnt_got_falls_back_to_place() {
        let faces = [EditorTab::Place, EditorTab::Content];
        assert_eq!(editor_tab_for(&faces, EditorTab::Content), EditorTab::Content);
        assert_eq!(editor_tab_for(&faces, EditorTab::Shape), EditorTab::Place);
        assert_eq!(editor_tab_for(&[EditorTab::Place], EditorTab::Shape), EditorTab::Place);
    }
}

#[cfg(test)]
mod controls_tests {
    #[test]
    fn the_last_slider_level_is_locked_instead_of_silently_ignoring_its_toggle() {
        assert!(!super::level_locked(&[], "volume"));
        assert!(super::level_locked(&["volume".into()], "volume"));
        assert!(!super::level_locked(&["volume".into()], "brightness"));
    }

    #[test]
    fn world_clock_cities_add_move_and_remove_in_list_order() {
        let mut cities: Vec<String> = Vec::new();
        assert!(super::add_city(&mut cities, " Tokyo "));
        assert!(super::add_city(&mut cities, "London"));
        assert!(!super::add_city(&mut cities, "tokyo"), "a repeat is not added twice");
        assert!(!super::add_city(&mut cities, "  "), "nor is an empty name");
        assert_eq!(cities, ["Tokyo", "London"]);
        super::move_city(&mut cities, 1, true);
        assert_eq!(cities, ["London", "Tokyo"]);
        super::move_city(&mut cities, 0, true);
        super::move_city(&mut cities, 9, false);
        assert_eq!(cities, ["London", "Tokyo"], "moves at the ends do nothing");
        super::remove_city(&mut cities, 0);
        super::remove_city(&mut cities, 9);
        assert_eq!(cities, ["Tokyo"]);
    }
}
