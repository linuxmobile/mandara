//! System tray plugin (StatusNotifierItem + dbusmenu): compact item icons in
//! the bar — left-click activates (or opens the menu for menu-only items),
//! right-click opens the item's menu as a styled dropdown panel, middle-click
//! is the secondary action and the wheel scrolls the item. The panel drills
//! into submenus in place and shows check / radio state, icons, shortcuts
//! and disabled entries; opened from the chip itself it lists every item
//! (passive ones included).
//!
//! The panel is a poster page (the Fetch / CI language): a giant state
//! word from the real status counts, separated pill rows per app with the
//! app's own icon seated on its status shape, and a coral strip only
//! while an app needs attention — the one app the strip spotlights is
//! the one fact allowed to appear twice. Every other fact has one home:
//! the role line in the header, the running share in the eyebrow figure,
//! the attention tooltip in the sub-row, per-app tooltips in their rows.
//! The item page keeps its menu as separated rows (leading seat,
//! shortcut pill, trailing chevron, no dividers).
//!
//! The watcher / host actor starts the first time the plugin is placed.
//! `[plugins.settings.tray] show_icons = false` leaves one arrow in the bar
//! (the tray box, as other desktops call it) whose panel lists every app;
//! `show_passive = true` keeps passive items in the bar.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext as _, Div, Entity, FontWeight, Global, ImageSource, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ObjectFit, ParentElement, RenderImage,
    ScrollDelta, ScrollEvent, SharedString, StatefulInteractiveElement as _, Styled, StyledImage as _, canvas, div, img, prelude::FluentBuilder as _, px, size,
};
use mandara_core::{FrameClock, SpringConfig, SpringValue, ToGpui, oklab_gradient};
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::tray::{ItemStatus, MenuNode, Pixmap, ToggleKind, TrayCommand, TrayItem, TrayMenu, TrayRole, TrayService, TrayState};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::panel_fx::{ANGLE_DOWN_DEG, BADGE_APP, BadgeFit, PILL_H_PX, SMALL_ICON_PX, WASH_FAINT, WASH_SOFT, alpha, empty_state, pill_button, readable, shape_badge, wash};
use super::{FnView, json};
use crate::bidi::{Bidi as _, dir_icon, ltr_isolate};
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::{reveal, text, tokens};
use crate::state::{config, shell};

pub const ID: &str = "tray";

//
// Material 3 Expressive: tonal cards instead of lines, one strong tone,
// pill controls, generous radii (20-24 outer, 12-16 inner) and app seats
// with their labels.

const ICON: f32 = 16.0;
const CELL: f32 = 22.0;
/// Narrower than the other posters' 500: a tray is a list of app
/// names, and at poster width the giant word and pill rows carry
/// air instead of information.
const PANEL_W: f32 = 400.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const BLOCK_GAP: f32 = tokens::SM;

/// Header row: the app badge, the mono eyebrow and the role sub-line.
const HEADER_ROW_H: f32 = 44.0;
const HEADER_BADGE_PX: f32 = 28.0;
const HEADER_GAP_PX: f32 = tokens::MD;
const HEADER_TITLE_PX: f32 = 15.0;

/// The eyebrow row above the giant word (and its figure at the right),
/// and the sub-line under the giant word with its pastel ticks.
const EYEBROW_H: f32 = 16.0;
const GIANT_LEADING: f32 = 1.15;
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_MIN_PX: f32 = 24.0;
const GIANT_MAX_PX: f32 = 40.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H: f32 = 18.0;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;

/// The attention strip: the coral band, its shrink-to-fit name tiers
/// (by character count), the action pill under the name, the app's
/// seat at the right and the decorative shape bleeding off the corner.
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_EYEBROW_H: f32 = 15.0;
const STRIP_EYEBROW_GAP_PX: f32 = 4.0;
const STRIP_NAME_XL_MAX: usize = 8;
const STRIP_NAME_L_MAX: usize = 12;
const STRIP_NAME_M_MAX: usize = 18;
const STRIP_BIG_XL_PX: f32 = 32.0;
const STRIP_BIG_L_PX: f32 = 27.0;
const STRIP_BIG_M_PX: f32 = 22.0;
const STRIP_BIG_S_PX: f32 = 19.0;
const STRIP_BIG_LEADING: f32 = 1.15;
const STRIP_PILL_ROW_H: f32 = 34.0;
const STRIP_PILL_ROW_GAP: f32 = 10.0;
const STRIP_SEAT_PX: f32 = 60.0;
const STRIP_SEAT_ICON_PX: f32 = 36.0;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
/// The strip's pastel: the urgent coral at strip lightness, and the
/// dark ink written on it (both at the coral's hue).
const STRIP_BAD_L: f32 = 0.8;
const STRIP_BAD_C: f32 = 0.09;
const STRIP_BAD_INK_L: f32 = 0.27;
const STRIP_BAD_INK_C: f32 = 0.05;
const STRIP_HOVER_LIFT: f32 = 0.04;

/// Separated app pills on the overview: the app icon's seat shape per
/// status, and the detail line that only carries non-status facts.
const APP_PILL_H: f32 = 54.0;
/// An app with no detail fact gets a one-line pill — no empty second
/// line kept for alignment's sake.
const APP_PILL_COMPACT_H: f32 = 40.0;
const APP_PILL_GAP: f32 = 8.0;
const APP_SEAT_PX: f32 = 38.0;
const APP_ICON_PX: f32 = 22.0;
const APP_DETAIL_ICON_PX: f32 = 12.0;
const APP_DETAIL_GAP_PX: f32 = tokens::XS + 1.0;
const LINE_GAP_PX: f32 = 2.0;
/// A passive app's icon dims on its seat (it is not in the bar).
const PASSIVE_SEAT_ALPHA: f32 = 0.55;
const PILL_HOVER: (f32, f32) = (0.06, 0.05);
/// Status seats: one shape per status (running an arch, needing
/// attention a flower burst, idle a square — the poster kinds' fits).
const BADGE_TRAY_ATTENTION: BadgeFit = (mandara_core::shape::Shape::Flower { petals: 8, depth: 0.35 }, 0.5, 0.0);
const BADGE_TRAY_IDLE: BadgeFit = (mandara_core::shape::Shape::Rect { radius: 9.0 }, 0.58, 0.0);
/// A status pastel's lightness and chroma (the desktop stats cards').
const PASTEL_L: f32 = 0.88;
const PASTEL_C: f32 = 0.07;
/// Rows visible before a list scrolls, and the fade over its end.
const LIST_MAX_H: f32 = 420.0;
const LIST_FADE_PX: f32 = 22.0;

/// The item page's identity block: the big seat, eyebrow, title lines
/// and status sub-line. Titles wrap one estimated line at a time and
/// never show more than three.
const IDENTITY_SEAT_PX: f32 = 48.0;
const IDENTITY_ICON_PX: f32 = 28.0;
const IDENTITY_TITLE_PX: f32 = 20.0;
const IDENTITY_LEADING: f32 = 1.25;
const IDENTITY_TITLE_LINE_H: f32 = IDENTITY_TITLE_PX * IDENTITY_LEADING;
const IDENTITY_TITLE_CHARS: usize = 26;
const IDENTITY_TITLE_MAX_LINES: usize = 3;
const IDENTITY_SUB_H: f32 = 17.0;

/// The footer: oversized poster pills and the mono hint on their line.
const FOOTER_BTN_H: f32 = 38.0;
const FOOTER_BTN_PAD: f32 = 16.0;
const FOOTER_HINT_PX: f32 = 11.0;

/// The back pill (to all apps, and one menu level at a time inside).
const BACK_H: f32 = 36.0;
const BACK_PAD_X: f32 = tokens::MD;
const BACK_GAP: f32 = tokens::SM;

// Menu: a modern context menu.
const ROW_H: f32 = 48.0;
const ROW_RADIUS: f32 = 16.0;
/// Gap between separated menu rows (a separator is one such gap plus its group space).
const ROW_LIST_GAP: f32 = 2.0;
const ROW_PAD_X: f32 = tokens::SM;
const ROW_GAP: f32 = tokens::SM + 2.0;
const LEAD_SLOT: f32 = 28.0;
const LEAD_SEAT_RADIUS: f32 = 9.0;
const LEAD_ICON: f32 = 16.0;
const LEAD_PX: f32 = 18.0;
const CHEVRON_PX: f32 = 14.0;
const SHORTCUT_H: f32 = 20.0;
const SHORTCUT_PAD_X: f32 = 7.0;
/// A separator is a group gap, not a line: M3E tells groups apart by space.
const SEP_H: f32 = 8.0;
/// The height of an empty or loading menu level (one row).
const STATUS_ROW_H: f32 = ROW_H;
/// Disabled entries fade but keep their full size.
const ROW_DISABLED_OPACITY: f32 = 0.42;
/// Gap between an action pill's glyph and its label.
const ACTION_GAP: f32 = tokens::XS + 1.0;

// Bar.
/// Gap between cells, hover / open alphas, attention dot (inset, side).
const BAR_GAP_PX: f32 = 3.0;
const CELL_HOVER_ALPHA: f32 = 0.10;
const CELL_OPEN_ALPHA: f32 = 0.18;
const ATTENTION_INSET_PX: f32 = 1.0;
const ATTENTION_DOT_PX: f32 = 6.0;

// Toggle marks (the classic design).
/// Ring alpha, check box radius and indeterminate fill.
const MARK_RING_ALPHA: f32 = 0.55;
const CHECK_RADIUS_PX: f32 = 5.0;
const MIXED_ALPHA: f32 = 0.35;

// Empty and initial sizes.
/// Height of the menu-less app's empty state.
const EMPTY_H: f32 = 150.0;
/// The overview's empty block: its badge with air above it. Nothing
/// else — the giant already said the state, the sub-row the future.
const EMPTY_BADGE_PX: f32 = 54.0;
const EMPTY_BADGE_BLOCK_H: f32 = 18.0 + EMPTY_BADGE_PX + 26.0;
/// Panel height before the first render sizes it (the empty overview).
const INITIAL_PANEL_H: f32 = PAD * 2.0 + HEADER_ROW_H + BLOCK_GAP + EYEBROW_H + BLOCK_GAP + GIANT_MAX_PX * GIANT_LEADING + SUBROW_GAP_PX + SUBROW_H + BLOCK_GAP + EMPTY_BADGE_BLOCK_H;
/// Panel size changes smaller than this are ignored.
const SIZE_EPSILON_PX: f32 = 0.5;
/// M3E DefaultSpatial (ζ 0.8, stiffness 380): the tray drill-in's slide and
/// height morph may overshoot slightly. Damping is 2 · 0.8 · √380 ≈ 31.2.
fn page_spring() -> SpringConfig { mandara_core::spring::spatial_default() }
/// M3E FastEffects (ζ 1, stiffness 3800): the drill-in's crossfade never
/// overshoots. Critical damping is 2 · √3800 ≈ 123.3, so 124 sits just
/// past it.
fn fade_spring() -> SpringConfig { mandara_core::spring::effects_fast() }
/// A drill-in fraction with no visible slide left (under a pixel on
/// screen), so the springs stop requesting frames there.
const PAGE_REST: f32 = 0.002;
/// The panel's inner width: a drilled-in page travels at most this far.
const PAGE_INNER_W: f32 = PANEL_W - PAD * 2.0;

/// How long after the panel closed the open menu is released (it keeps
/// showing while the panel morphs away).
const MENU_RELEASE_DELAY: Duration = Duration::from_millis(600);
/// Pixels of smooth scrolling per tray scroll step.
const SCROLL_PX_PER_STEP: f32 = 24.0;
/// Smaller wheel deltas still count as one step.
const MIN_SCROLL_STEP: f32 = 0.5;
/// Rendered tray icons kept (animated icons churn pixmaps).
const IMAGE_CACHE_CAP: usize = 96;
/// Icon-theme-path lookups kept.
const THEME_PATH_CACHE_CAP: usize = 256;
/// Directory depth searched inside an item's private icon theme path.
const THEME_PATH_DEPTH: u32 = 4;
/// Score of a scalable icon (beats any raster size).
const SVG_SCORE: u32 = 10_000;
/// Pixels with at least this alpha decide whether an icon is monochrome.
const MONO_ALPHA_MIN: u8 = 48;
/// Mean per-pixel chroma (max − min channel) below this is monochrome.
const MONO_CHROMA_MAX: u64 = 22;
/// Rec. 709 luma weights.
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
/// Recolour coverage ramp: luminance below the floor is transparent and
/// the ramp spans this width.
const COVERAGE_FLOOR: f32 = 0.12;
const COVERAGE_SPAN: f32 = 0.76;
/// Light-on-transparent glyphs average at least this luminance.
const LIGHT_GLYPH_LUM: f32 = 0.5;
const CHANNEL_MAX: f32 = 255.0;
/// RGBA / BGRA bytes per pixel and the alpha byte's index.
const BYTES_PER_PIXEL: usize = 4;
const ALPHA: usize = 3;

/// Tray state shared by every bar surface plus the panel's navigation.
pub struct TrayModel {
    pub state: Rc<TrayState>,
    service: Option<TrayService>,
    /// Item whose menu the panel shows (`None` → the item overview).
    selected: Option<String>,
    /// Submenu drill-down path (menu node ids).
    stack: Vec<i32>,
    /// The panel closed since the last right-click: reopening it from the
    /// chip shows the overview.
    stale: bool,
}

#[derive(Clone)]
struct GlobalTray(Entity<TrayModel>);
impl Global for GlobalTray {}

/// The tray model, starting the actor on first use.
pub fn model(cx: &mut App) -> Entity<TrayModel> {
    if let Some(g) = cx.try_global::<GlobalTray>() {
        return g.0.clone();
    }
    let service = mandara_services::tray::spawn_tray_service();
    let entity = cx.new(|_| TrayModel { state: Rc::default(), service: Some(service.clone()), selected: None, stack: Vec::new(), stale: true });
    cx.set_global(GlobalTray(entity.clone()));
    let updates = service.updates.clone();
    let weak = entity.downgrade();
    cx.spawn(async move |cx| {
        while let Ok(state) = updates.recv().await {
            // Resolve icons from items' private theme paths (a directory
            // walk) off the UI thread before the state reaches a render.
            let missing = missing_theme_icons(&state);
            if !missing.is_empty() {
                let found = cx
                    .background_executor()
                    .spawn(async move { missing.into_iter().map(|(root, name)| { let path = walk_theme_path(&root, &name); ((root, name), path) }).collect::<Vec<_>>() })
                    .await;
                THEME_PATHS.with(|m| {
                    let mut m = m.borrow_mut();
                    if m.len() + found.len() > THEME_PATH_CACHE_CAP {
                        m.clear();
                    }
                    m.extend(found);
                });
            }
            let Some(entity) = weak.upgrade() else { break };
            entity.update(cx, |m, cx| {
                if *m.state == state {
                    return;
                }
                // The open item vanished: fall back to the overview.
                if m.selected.as_ref().is_some_and(|k| !state.items.iter().any(|i| &i.key == k)) {
                    m.selected = None;
                    m.stack.clear();
                }
                m.state = Rc::new(state);
                prune_item_images(&m.state);
                cx.notify();
            });
        }
    })
    .detach();
    entity
}

/// Stops the tray host because the plugin was turned off: the actor ends
/// and releases the StatusNotifierWatcher name. The next [`model`] call
/// (the plugin back on) starts a fresh one.
pub fn stop(cx: &mut App) {
    if let Some(GlobalTray(entity)) = cx.try_global::<GlobalTray>().cloned() {
        entity.update(cx, |m, _| m.service = None);
        cx.remove_global::<GlobalTray>();
    }
}

fn service(cx: &mut App) -> Option<TrayService> {
    model(cx).read(cx).service.clone()
}

fn send(cx: &mut App, command: TrayCommand) {
    if let Some(s) = service(cx) {
        s.send(command);
    }
}

fn request(cx: &mut App, command: TrayCommand) -> Result<Output, String> {
    let s = service(cx).ok_or_else(|| t("The tray service is not running").to_string())?;
    Ok(Output::Pending(s.request(command)))
}

fn show_passive(cx: &App) -> bool {
    config(cx).read(cx).get().plugins.setting(ID, "show_passive", false)
}

/// Whether each item draws its own icon in the bar (`false`: one arrow that
/// opens the tray panel, where every app is listed).
fn show_icons(cx: &App) -> bool {
    config(cx).read(cx).get().plugins.setting(ID, "show_icons", false)
}

/// The chevron pointing the way the panel drops out of the bar.
fn box_arrow(cx: &App) -> &'static str {
    arrow_for(config(cx).read(cx).get().bar.position)
}

fn arrow_for(position: mandara_config::BarPosition) -> &'static str {
    match position {
        mandara_config::BarPosition::Top => "chevron-down",
        mandara_config::BarPosition::Bottom => "chevron-up",
        mandara_config::BarPosition::Left => crate::bidi::dir_icon("chevron-right"),
        mandara_config::BarPosition::Right => crate::bidi::dir_icon("chevron-left"),
    }
}

fn panel_open(cx: &App) -> bool {
    shell(cx).read(cx).panel.as_deref() == Some(ID)
}

/// Shows `key`'s menu in the panel (toggles it closed when it already is).
pub fn open_menu(key: &str, cx: &mut App) {
    let m = model(cx);
    let (same, stale) = { let r = m.read(cx); (r.selected.as_deref() == Some(key), r.stale) };
    if panel_open(cx) && same && !stale {
        close_panel(cx);
        return;
    }
    m.update(cx, |m, cx| {
        m.selected = Some(key.to_string());
        m.stack.clear();
        m.stale = false;
        cx.notify();
    });
    send(cx, TrayCommand::OpenMenu(key.to_string()));
    shell(cx).update(cx, |s, cx| s.set_panel(Some(ID.into()), cx));
}

/// Shows the item overview in the panel, dropping the menu an item view had
/// loaded (and its icons).
pub fn open_overview(cx: &mut App) {
    send(cx, TrayCommand::CloseMenu);
    release_menu_images(cx);
    model(cx).update(cx, |m, cx| {
        m.selected = None;
        m.stack.clear();
        m.stale = false;
        cx.notify();
    });
    shell(cx).update(cx, |s, cx| s.set_panel(Some(ID.into()), cx));
}

fn close_panel(cx: &mut App) {
    shell(cx).update(cx, |s, cx| s.set_panel(None, cx));
}

/// Left-click: `Activate`, or the menu for menu-only items (and for items
/// that turn out not to implement `Activate`).
fn primary(item: &TrayItem, x: f32, y: f32, cx: &mut App) {
    if item.item_is_menu && item.menu.is_some() {
        open_menu(&item.key, cx);
        return;
    }
    let Some(s) = service(cx) else { return };
    let rx = s.request(TrayCommand::Activate { item: item.key.clone(), x: x as i32, y: y as i32 });
    let (key, has_menu) = (item.key.clone(), item.menu.is_some());
    cx.spawn(async move |cx| {
        if let Ok(Err(err)) = rx.recv().await {
            tracing::debug!("tray: activate failed ({err}); showing the menu instead");
            if has_menu {
                cx.update(|cx| open_menu(&key, cx));
            }
        }
    })
    .detach();
}

/// Which image cache a pixmap belongs to: bar / overview icons live as long
/// as their items, menu icons only while a menu is open.
#[derive(Copy, Clone, PartialEq)]
enum IconCache {
    Bar,
    Menu,
}

type ImageCache = HashMap<(u64, u32), Arc<RenderImage>>;

thread_local! {
    /// `(pixmap hash, requested tint)` → GPU image (decoded once, reused by
    /// every frame) for item icons.
    static IMAGES: RefCell<ImageCache> = RefCell::new(HashMap::new());
    /// The same for menu entry icons; emptied when the menu is released.
    static MENU_IMAGES: RefCell<ImageCache> = RefCell::new(HashMap::new());
    /// Images evicted from a full cache, whose GPU textures are released
    /// on the next bar render.
    static EVICTED: RefCell<Vec<Arc<RenderImage>>> = const { RefCell::new(Vec::new()) };
    /// `(theme path, icon name)` → file, filled off the UI thread.
    static THEME_PATHS: RefCell<HashMap<(String, String), Option<PathBuf>>> = RefCell::new(HashMap::new());
}

/// Whether an icon is effectively monochrome (a symbolic-style glyph).
fn is_monochrome(p: &Pixmap) -> bool {
    let (mut n, mut chroma) = (0u64, 0u64);
    for px in p.rgba.as_chunks::<BYTES_PER_PIXEL>().0.iter().filter(|px| px[ALPHA] > MONO_ALPHA_MIN) {
        let (mx, mn) = (px[0].max(px[1]).max(px[2]), px[0].min(px[1]).min(px[2]));
        chroma += u64::from(mx - mn);
        n += 1;
    }
    n > 0 && chroma / n < MONO_CHROMA_MAX
}

/// The pixmap as a GPU image. Monochrome glyphs are recoloured with `tint`
/// (their alpha is the shape) so white-on-transparent icons stay legible on
/// light themes. Cached by the *requested* tint, so a hit costs one hash
/// lookup — the per-pixel monochrome scan only runs when decoding.
fn render_image(p: &Pixmap, tint: Option<Color>, cache: IconCache) -> Arc<RenderImage> {
    let store = if cache == IconCache::Bar { &IMAGES } else { &MENU_IMAGES };
    let key = (p.hash, tint.map_or(0, |c| c.to_rgba_u32()));
    if let Some(hit) = store.with(|m| m.borrow().get(&key).cloned()) {
        return hit;
    }
    let tint = tint.filter(|_| is_monochrome(p));
    let mut bgra = p.rgba.to_vec();
    let rgb = tint.map(|c| c.to_rgba8());
    let lum = |px: &[u8]| (LUMA[0] * f32::from(px[0]) + LUMA[1] * f32::from(px[1]) + LUMA[2] * f32::from(px[2])) / CHANNEL_MAX;
    // Glyph polarity: light-on-transparent (most tray glyphs) keeps its
    // light parts; dark tiles with a light logo keep the tile and cut the
    // logo out, so inner detail survives the recolour.
    let light = {
        let (mut sum, mut weight) = (0.0f32, 0.0f32);
        for px in bgra.as_chunks::<BYTES_PER_PIXEL>().0 {
            let a = f32::from(px[ALPHA]) / CHANNEL_MAX;
            sum += a * lum(px);
            weight += a;
        }
        weight == 0.0 || sum / weight >= LIGHT_GLYPH_LUM
    };
    for px in bgra.as_chunks_mut::<BYTES_PER_PIXEL>().0 {
        match rgb {
            Some([r, g, b, _]) => {
                let l = lum(px);
                let coverage = (((if light { l } else { 1.0 - l }) - COVERAGE_FLOOR) / COVERAGE_SPAN).clamp(0.0, 1.0);
                px[ALPHA] = (f32::from(px[ALPHA]) * coverage).round().clamp(0.0, CHANNEL_MAX) as u8;
                px[0] = b;
                px[1] = g;
                px[2] = r;
            }
            None => px.swap(0, 2),
        }
    }
    let image = image::RgbaImage::from_raw(p.width, p.height, bgra).unwrap_or_else(|| image::RgbaImage::new(1, 1));
    let render = Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(image)]));
    store.with(|m| {
        let mut m = m.borrow_mut();
        // Animated icons churn pixmaps; keep the cache bounded.
        if m.len() >= IMAGE_CACHE_CAP {
            EVICTED.with(|e| e.borrow_mut().extend(m.drain().map(|(_, img)| img)));
        }
        m.insert(key, render.clone());
    });
    render
}

/// Drops cached icons of items (or icon frames) that are gone; their GPU
/// textures are released on the next bar render.
fn prune_item_images(state: &TrayState) {
    let live: Vec<u64> = state.items.iter().flat_map(|i| [i.icon.as_ref(), i.attention_icon.as_ref()]).flatten().map(|p| p.hash).collect();
    IMAGES.with(|m| {
        let mut m = m.borrow_mut();
        let gone: Vec<_> = m.keys().filter(|(hash, _)| !live.contains(hash)).copied().collect();
        if gone.is_empty() {
            return;
        }
        EVICTED.with(|e| e.borrow_mut().extend(gone.iter().filter_map(|k| m.remove(k))));
    });
}

/// Releases the GPU textures of images evicted from a full cache.
fn drop_evicted(window: &mut gpui::Window, cx: &mut App) {
    let evicted = EVICTED.with(|e| std::mem::take(&mut *e.borrow_mut()));
    for img in evicted {
        cx.drop_image(img, Some(window));
    }
}

/// Frees the decoded menu icons (memory and GPU textures) once the menu
/// is released.
fn release_menu_images(cx: &mut App) {
    let images = MENU_IMAGES.with(|m| std::mem::take(&mut *m.borrow_mut()));
    for (_, img) in images {
        cx.drop_image(img, None);
    }
}

/// Looks `name` up in an item's private `IconThemePath` (flat or themed)
/// among the lookups already done off the UI thread; never touches the
/// file system (renders must not block).
fn theme_path_icon(root: &str, name: &str) -> Option<PathBuf> {
    if root.is_empty() || name.is_empty() {
        return None;
    }
    THEME_PATHS.with(|m| m.borrow().get(&(root.to_string(), name.to_string())).cloned().flatten())
}

/// `(theme path, icon name)` pairs of `state` not looked up yet.
fn missing_theme_icons(state: &TrayState) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    THEME_PATHS.with(|m| {
        let m = m.borrow();
        for item in &state.items {
            for name in [&item.icon_name, &item.attention_icon_name] {
                let key = (item.icon_theme_path.clone(), name.clone());
                if !key.0.is_empty() && !key.1.is_empty() && !m.contains_key(&key) && !out.contains(&key) {
                    out.push(key);
                }
            }
        }
    });
    out
}

/// Searches `root` for the best file named `name` (blocking).
fn walk_theme_path(root: &str, name: &str) -> Option<PathBuf> {
    fn walk(dir: &Path, name: &str, depth: u32, best: &mut Option<(u32, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < THEME_PATH_DEPTH {
                    walk(&p, name, depth + 1, best);
                }
            } else if p.file_stem().is_some_and(|s| s == name) {
                // Prefer scalable, then the largest raster size in the path.
                let score = if p.extension().is_some_and(|x| x == "svg") {
                    SVG_SCORE
                } else {
                    p.components().filter_map(|c| c.as_os_str().to_str()?.split('x').next()?.parse::<u32>().ok()).max().unwrap_or(1)
                };
                if best.as_ref().is_none_or(|(s, _)| score > *s) {
                    *best = Some((score, p));
                }
            }
        }
    }
    let mut best = None;
    walk(Path::new(root), name, 0, &mut best);
    best.map(|(_, p)| p)
}

fn file_icon(path: PathBuf, side: f32, tint: Color) -> AnyElement {
    if path.to_string_lossy().contains("-symbolic") {
        gpui::svg().external_path(path.to_string_lossy().to_string()).size(px(side)).flex_none().text_color(tint.hsla()).into_any_element()
    } else {
        div().size(px(side)).flex_none().child(img(crate::icon_raster::sized(&path, side)).size_full().object_fit(ObjectFit::Contain)).into_any_element()
    }
}

fn named_icon(name: &str, theme_path: &str, side: f32, tint: Color, monochrome: bool) -> Option<AnyElement> {
    if name.is_empty() {
        return None;
    }
    if let Some(path) = theme_path_icon(theme_path, name) {
        return Some(file_icon(path, side, tint));
    }
    crate::icon_theme::resolve(name, None, monochrome).map(|r| {
        if r.symbolic {
            gpui::svg().external_path(r.path.to_string_lossy().to_string()).size(px(side)).flex_none().text_color(tint.hsla()).into_any_element()
        } else {
            file_icon(r.path, side, tint)
        }
    })
}

fn pixmap_icon(p: &Pixmap, side: f32, tint: Option<Color>, cache: IconCache) -> AnyElement {
    div().size(px(side)).flex_none().child(img(ImageSource::Render(render_image(p, tint, cache))).size_full().object_fit(ObjectFit::Contain)).into_any_element()
}

/// An item's current icon (attention icon while it needs attention), from
/// its theme path, the icon theme, its pixmap, or a monogram tile.
pub fn item_icon(item: &TrayItem, side: f32, tint: Color, monochrome: bool, palette: &MandaraPalette) -> AnyElement {
    let attention = item.status == ItemStatus::NeedsAttention && (!item.attention_icon_name.is_empty() || item.attention_icon.is_some());
    let (name, pixmap) = if attention { (&item.attention_icon_name, item.attention_icon.as_ref()) } else { (&item.icon_name, item.icon.as_ref()) };
    if let Some(el) = named_icon(name, &item.icon_theme_path, side, tint, monochrome) {
        return el;
    }
    if let Some(p) = pixmap {
        return pixmap_icon(p, side, Some(tint), IconCache::Bar);
    }
    super::workspaces::monogram(&item.display_name(), side, palette)
}

fn scroll_steps(e: &ScrollEvent) -> (i32, bool) {
    let (dx, dy) = match e.delta {
        ScrollDelta::Lines(p) => (p.x, p.y),
        ScrollDelta::Pixels(p) => (f32::from(p.x) / SCROLL_PX_PER_STEP, f32::from(p.y) / SCROLL_PX_PER_STEP),
    };
    let horizontal = dx.abs() > dy.abs();
    let v = if horizontal { dx } else { dy };
    // GPUI's positive y scrolls content up (wheel away); SNI's positive
    // delta means down.
    let steps = if v.abs() < MIN_SCROLL_STEP { v.signum() } else { v.round() };
    ((-steps) as i32, horizontal)
}

/// The coral dot marking an item that needs attention, in a bar cell's
/// corner.
fn attention_dot(palette: &MandaraPalette) -> AnyElement {
    div()
        .absolute()
        .top(px(ATTENTION_INSET_PX))
        .inset_end(px(ATTENTION_INSET_PX))
        .size(px(ATTENTION_DOT_PX))
        .rounded_full()
        .bg(palette.urgent_coral.hsla())
        .border_1()
        .border_color(palette.surface_container.hsla())
        .into_any_element()
}

fn bar_view(palette: &MandaraPalette, window: &mut gpui::Window, cx: &mut App) -> AnyElement {
    drop_evicted(window, cx);
    let m = model(cx);
    // Remember that the panel closed so the chip reopens the overview.
    if !panel_open(cx) && !m.read(cx).stale {
        m.update(cx, |m, _| m.stale = true);
        // Release the menu once the panel has morphed away (it keeps
        // showing it while closing).
        cx.spawn(async move |cx| {
            cx.background_executor().timer(MENU_RELEASE_DELAY).await;
            cx.update(|cx| {
                let m = model(cx);
                if m.read(cx).stale && !panel_open(cx) {
                    // The service drops the menu tree and publishes the
                    // state without it; free the menu's icons and path too.
                    send(cx, TrayCommand::CloseMenu);
                    release_menu_images(cx);
                    m.update(cx, |m, _| m.stack = Vec::new());
                }
            });
        })
        .detach();
    }
    let passive = show_passive(cx);
    let monochrome = config(cx).read(cx).get().appearance.bar_icons == mandara_config::IconStyle::Monochrome;
    // Shared state: no per-frame clone of the items (or their pixmaps).
    let state = m.read(cx).state.clone();
    // Minimized Stash shelves (when they go to the tray).
    let shelves = crate::plugins::stash::tray_cells(palette, CELL, crate::style::bar_icon(ICON), cx);
    let hover = palette.on_surface.with_alpha(CELL_HOVER_ALPHA);
    let active_bg = palette.primary.with_alpha(CELL_OPEN_ALPHA);
    // Icons off: one arrow (the tray box), whose panel lists every app.
    if !show_icons(cx) {
        if state.items.is_empty() && shelves.is_empty() {
            return div().into_any_element();
        }
        let attention = state.items.iter().any(|i| i.status == ItemStatus::NeedsAttention);
        // No background of its own: the bar draws the chip behind it.
        return div()
            .flex()
            .when(crate::bar::vertical(cx), |el| el.flex_col())
            .items_center()
            .gap(px(BAR_GAP_PX))
            .child(
                div()
                    .id("tray-box")
                    .relative()
                    .size(px(CELL))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(icon(box_arrow(cx), crate::style::bar_icon(ICON), palette.on_surface))
                    .when(attention, |el| el.child(attention_dot(palette))),
            )
            .children(shelves)
            .into_any_element();
    }
    let mut items = state.items.iter().filter(|i| passive || i.status != ItemStatus::Passive).peekable();
    if items.peek().is_none() && shelves.is_empty() {
        return div().into_any_element();
    }
    let selected = if panel_open(cx) && !m.read(cx).stale { m.read(cx).selected.clone() } else { None };
    div()
        .flex()
        // A side bar stacks the icons.
        .when(crate::bar::vertical(cx), |el| el.flex_col())
        .items_center()
        .gap(px(BAR_GAP_PX))
        .children(items.enumerate().map(|(i, item)| {
            let is_open = selected.as_deref() == Some(item.key.as_str());
            let attention = item.status == ItemStatus::NeedsAttention;
            let key: Rc<str> = item.key.as_str().into();
            let (k_left, k_right, k_mid, k_scroll) = (key.clone(), key.clone(), key.clone(), key);
            div()
                .id(("tray-item", i))
                .relative()
                .size(px(CELL))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(is_open, |el| el.bg(active_bg.hsla()))
                .hover(move |s| s.bg(hover.hsla()))
                .child(item_icon(item, crate::style::bar_icon(ICON), palette.on_surface, monochrome, palette))
                .when(attention, |el| el.child(attention_dot(palette)))
                .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let item = model(cx).read(cx).state.items.iter().find(|i| *i.key == *k_left).cloned();
                    if let Some(item) = item {
                        primary(&item, f32::from(e.position.x), f32::from(e.position.y), cx);
                    }
                })
                .on_mouse_down(MouseButton::Right, move |_: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    open_menu(&k_right, cx);
                })
                .on_mouse_down(MouseButton::Middle, move |e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    send(cx, TrayCommand::SecondaryActivate { item: k_mid.to_string(), x: f32::from(e.position.x) as i32, y: f32::from(e.position.y) as i32 });
                })
                .on_scroll(move |e: &ScrollEvent, _, cx| {
                    let (delta, horizontal) = scroll_steps(e);
                    if delta != 0 {
                        send(cx, TrayCommand::Scroll { item: k_scroll.to_string(), delta, horizontal });
                    }
                })
        }))
        .children(shelves)
        .into_any_element()
}

/// Check box / radio indicator for toggle entries.
fn toggle_mark(kind: ToggleKind, on: Option<bool>, palette: &MandaraPalette) -> AnyElement {
    // Themes → Components → Toggles: the classic marks are these.
    let design = crate::style::toggle_design();
    if design != crate::components::ToggleDesign::Classic {
        return match kind {
            ToggleKind::Radio => crate::components::toggles::radio(on == Some(true), LEAD_PX, design, palette),
            _ => crate::components::toggles::checkbox(on, LEAD_PX, design, palette),
        };
    }
    let ring = palette.on_surface_variant.with_alpha(MARK_RING_ALPHA);
    let fill = palette.primary;
    let ink = palette.on_primary;
    let base = div().size(px(LEAD_PX)).flex_none().flex().items_center().justify_center();
    match (kind, on) {
        (ToggleKind::Radio, on) => crate::components::toggles::classic_radio(on == Some(true), LEAD_PX, palette),
        (_, Some(true)) => base.rounded(px(crate::style::radius(CHECK_RADIUS_PX))).bg(fill.hsla()).child(icon("check", SMALL_ICON_PX, ink)).into_any_element(),
        (_, None) => base.rounded(px(crate::style::radius(CHECK_RADIUS_PX))).bg(fill.with_alpha(MIXED_ALPHA).hsla()).child(icon("minus", SMALL_ICON_PX, ink)).into_any_element(),
        (_, Some(false)) => base.rounded(px(crate::style::radius(CHECK_RADIUS_PX))).border_1().border_color(ring.hsla()).into_any_element(),
    }
}

/// `interactive` is false on a drill-in's outgoing page (its rows are
/// leaving); `second` selects the suffixed row ids the deeper page of a
/// transition carries so both pages can be on screen at once (the dock
/// menu's per-page row tag). At rest the settled page always uses the
/// canonical ids.
fn menu_row(node: &MenuNode, lead_slot: bool, monochrome: bool, palette: &MandaraPalette, interactive: bool, second: bool) -> AnyElement {
    let hover = palette.on_surface.with_alpha(alpha(PILL_HOVER, palette));
    let enabled = node.enabled;
    let clickable = interactive && enabled;
    let lead: Option<AnyElement> = if node.toggle != ToggleKind::None {
        Some(toggle_mark(node.toggle, node.toggled, palette))
    } else if let Some(p) = &node.icon {
        Some(pixmap_icon(p, LEAD_ICON, Some(palette.on_surface), IconCache::Menu))
    } else {
        named_icon(&node.icon_name, "", LEAD_ICON, palette.on_surface_variant, monochrome)
    };
    let has_lead = lead.is_some();
    let (id, submenu) = (node.id, node.submenu);
    div()
        .id((if second { "tray-row-deep" } else { "tray-row" }, usize::try_from(node.id).unwrap_or(0)))
        .h(px(ROW_H))
        .flex_none()
        .px(px(ROW_PAD_X))
        .rounded(px(crate::style::radius(ROW_RADIUS)))
        // Opaque: a translucent fill lets the compositor's blur halo
        // frame every row against the panel.
        .bg(palette.surface_container_high.with_alpha(1.0).hsla())
        .row()
        .items_center()
        .gap(px(ROW_GAP))
        .when(clickable, |el| el.cursor_pointer().hover(move |s| s.bg(hover.hsla())))
        .when(!enabled, |el| el.opacity(ROW_DISABLED_OPACITY))
        .when(lead_slot, |el| {
            el.child(
                div()
                    .size(px(LEAD_SLOT))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(has_lead && node.toggle == ToggleKind::None, |el| el.rounded(px(crate::style::radius(LEAD_SEAT_RADIUS))).bg(palette.surface_container.hsla()))
                    .when_some(lead, |el, l| el.child(l)),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .text_start()
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).truncate().child(node.label.clone())),
        )
        .when(!node.shortcut.is_empty(), |el| {
            el.child(
                div()
                    .h(px(SHORTCUT_H))
                    .px(px(SHORTCUT_PAD_X))
                    .flex_none()
                    .rounded_full()
                    .bg(palette.surface_container.hsla())
                    .flex()
                    .items_center()
                    .font_features(tabular_nums())
                    .text_size(px(text::LABEL))
                    .text_color(palette.on_surface_variant.hsla())
                    .child(crate::bidi::ltr_isolate(&node.shortcut)),
            )
        })
        .when(submenu, |el| el.child(icon(dir_icon("chevron-right"), CHEVRON_PX, palette.on_surface_variant)))
        .when(clickable, |el| {
            el.on_click(move |_, _, cx| {
                if submenu {
                    send(cx, TrayCommand::MenuAboutToShow { id });
                    model(cx).update(cx, |m, cx| {
                        m.stack.push(id);
                        cx.notify();
                    });
                } else {
                    send(cx, TrayCommand::MenuClick { id });
                    close_panel(cx);
                }
            })
        })
        .into_any_element()
}

/// A menu group boundary. Material 3 Expressive has no dividers: a
/// separator is a short gap between rows.
fn separator() -> AnyElement {
    div().h(px(SEP_H)).flex_none().into_any_element()
}

/// A back row: the leading chevron and `label` name where it goes, as menu
/// drill-downs do.
fn back_row(id: &'static str, id_second: &'static str, label: String, palette: &MandaraPalette, interactive: bool, second: bool, action: impl Fn(&mut App) + 'static) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let hover = wash(WASH_SOFT, palette);
    div()
        .id(if second { id_second } else { id })
        .h(px(BACK_H))
        .flex_none()
        .px(px(BACK_PAD_X))
        .rounded_full()
        .bg(wash(WASH_FAINT, palette).hsla())
        .row()
        .items_center()
        .gap(px(BACK_GAP))
        .when(interactive, |el| el.cursor_pointer().hover(move |s| s.bg(hover.hsla())))
        .child(icon(dir_icon("chevron-left"), CHEVRON_PX, accent))
        .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::SEMIBOLD).text_color(accent.hsla()).truncate().child(label))
        .when(interactive, |el| el.on_click(move |_, _, cx| action(cx)))
        .into_any_element()
}

/// One menu level up, inside the item's menu card.
fn parent_row(label: String, palette: &MandaraPalette, interactive: bool, second: bool) -> AnyElement {
    back_row(
        "tray-back",
        "tray-back-deep",
        label,
        palette,
        interactive,
        second,
        |cx| {
            model(cx).update(cx, |m, cx| {
                m.stack.pop();
                cx.notify();
            });
        },
    )
}

/// The natural height of a menu level's rows (separators tidied as in
/// [`level_rows`]) and whether it has any. Shared so the panel-height
/// arithmetic and the built rows can never disagree.
fn level_rows_height(node: &MenuNode) -> (f32, bool) {
    // Elements (rows and tidied separators) with the separated rows'
    // list gap between them, exactly as [`level_rows`] lays them out.
    let (mut h, mut has_rows, mut pending_sep, mut elems) = (0.0, false, false, 0usize);
    for c in node.children.iter().filter(|c| c.visible) {
        if c.separator {
            pending_sep = has_rows;
            continue;
        }
        if pending_sep {
            h += SEP_H + if elems > 0 { ROW_LIST_GAP } else { 0.0 };
            elems += 1;
            pending_sep = false;
        }
        if elems > 0 {
            h += ROW_LIST_GAP;
        }
        elems += 1;
        has_rows = true;
        h += ROW_H;
    }
    (h, has_rows)
}

/// The visible entries of a menu level with separators tidied (no leading,
/// trailing or doubled separators). Returns rows and their total height.
fn level_rows(node: &MenuNode, monochrome: bool, palette: &MandaraPalette, interactive: bool, second: bool) -> (Vec<AnyElement>, f32) {
    let visible: Vec<&MenuNode> = node.children.iter().filter(|c| c.visible).collect();
    let lead_slot = visible.iter().any(|c| !c.separator && (c.toggle != ToggleKind::None || c.icon.is_some() || !c.icon_name.is_empty()));
    let mut rows = Vec::new();
    let mut pending_sep = false;
    for c in visible {
        if c.separator {
            pending_sep = !rows.is_empty();
            continue;
        }
        if pending_sep {
            rows.push(separator());
            pending_sep = false;
        }
        rows.push(menu_row(c, lead_slot, monochrome, palette, interactive, second));
    }
    let (h, _) = level_rows_height(node);
    (rows, h)
}

/// The tooltip text worth showing under the item's name (not a repeat of it).
fn tooltip_line(item: &TrayItem) -> Option<String> {
    let name = item.display_name();
    let tip = item.tooltip.as_ref()?;
    [tip.title.as_str(), tip.body.as_str()].into_iter().map(str::trim).find(|s| !s.is_empty() && !s.eq_ignore_ascii_case(&name)).map(|s| s.lines().next().unwrap_or(s).to_string())
}

/// The detail line's height, kept fixed so app names align whether or
/// not the app has a detail worth showing.
const DETAIL_LINE_H: f32 = 17.0;

/// One status shape per kind, kept on every surface (the poster fits).
fn status_fit(status: ItemStatus) -> BadgeFit {
    match status {
        ItemStatus::Active => BADGE_APP,
        ItemStatus::NeedsAttention => BADGE_TRAY_ATTENTION,
        ItemStatus::Passive => BADGE_TRAY_IDLE,
    }
}

/// An app pill's height: compact when it has no detail fact.
fn app_pill_h(item: &TrayItem, is_spotlight: bool) -> f32 {
    if app_detail(item, is_spotlight).is_empty() {
        APP_PILL_COMPACT_H
    } else {
        APP_PILL_H
    }
}

/// The app's own icon centred on its status shape in `fill`,
/// recoloured with `tint` when the icon is a monochrome glyph (a
/// light tint on a light pastel would wash it out entirely).
fn seat_with_icon(item: &TrayItem, side: f32, icon_px: f32, fill: Color, tint: Color, monochrome: bool, palette: &MandaraPalette) -> Div {
    let (shape, _, _) = status_fit(item.status);
    let dim = item.status == ItemStatus::Passive;
    div()
        .relative()
        .size(px(side))
        .flex_none()
        .child(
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
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(div().flex_none().when(dim, |el| el.opacity(PASSIVE_SEAT_ALPHA)).child(item_icon(item, icon_px, tint, monochrome, palette))),
        )
}

/// A bare filled shape (the strip's decorative sunny), painted into
/// its box without a glyph.
fn shape_fill(shape: mandara_core::shape::Shape, side: f32, fill: Color) -> Div {
    div().relative().size(px(side)).flex_none().child(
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
}

/// A mono eyebrow with its figure at the right (the poster's section row).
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
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(label.to_uppercase()),
        )
        .when_some(fig, |el, fig| {
            el.child(
                div()
                    .font_family(mono.clone())
                    .font_features(tabular_nums())
                    .text_size(px(text::CAPTION))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.on_surface.hsla())
                    .child(ltr_isolate(&fig)),
            )
        })
}

/// The pastel tick under a giant word's halves.
fn tick(color: Color) -> Div {
    div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(color.hsla())
}

/// The right sub-line's tick: the accent turned by hue.
fn tick_pastel(palette: &MandaraPalette) -> Color {
    Color::oklch(0.82, 0.09, palette.primary.hue() + 70.0)
}

/// A column of page blocks, `BLOCK_GAP` apart, with its exact height.
fn column(blocks: Vec<(AnyElement, f32)>) -> (AnyElement, f32) {
    let h: f32 = blocks.iter().map(|b| b.1).sum::<f32>() + BLOCK_GAP * blocks.len().saturating_sub(1) as f32;
    (div().flex().flex_col().gap(px(BLOCK_GAP)).children(blocks.into_iter().map(|b| b.0)).into_any_element(), h)
}

/// The tray's numbers: total, running, needing attention, idle.
struct TrayCounts {
    total: usize,
    active: usize,
    attention: usize,
    passive: usize,
}

fn counts(state: &TrayState) -> TrayCounts {
    let (mut active, mut attention, mut passive) = (0, 0, 0);
    for item in &state.items {
        match item.status {
            ItemStatus::Active => active += 1,
            ItemStatus::NeedsAttention => attention += 1,
            ItemStatus::Passive => passive += 1,
        }
    }
    TrayCounts { total: state.items.len(), active, attention, passive }
}

/// What the giant word says and carries, decided once from the counts
/// so the builder and the height arithmetic can never disagree. Each
/// fact appears once: the running share is the figure, the attention
/// count is the giant's right word (running needs no right word at
/// all — the figure already carries its count), the spotlight
/// tooltip is the sub-line, and the empty state has neither figure
/// nor right word.
struct GiantWords {
    word: String,
    right: String,
    bad: bool,
    muted: bool,
    fig: Option<String>,
    sub_left: String,
    sub_right: Option<String>,
}

fn giant_words(state: &TrayState) -> GiantWords {
    let c = counts(state);
    if c.total == 0 {
        return GiantWords {
            word: t("Nothing").to_string(),
            right: t("yet").to_string(),
            bad: false,
            muted: false,
            fig: None,
            sub_left: t("Apps that support the system tray appear here").to_string(),
            sub_right: None,
        };
    }
    let fig = Some(format!("{:02} / {:02}", c.active, c.total));
    if c.attention > 0 {
        let first = state.items.iter().find(|i| i.status == ItemStatus::NeedsAttention);
        GiantWords {
            word: t("Attention").to_string(),
            right: format!("{:02}", c.attention),
            bad: true,
            muted: false,
            fig,
            sub_left: first.and_then(tooltip_line).unwrap_or_else(|| t("An app is waiting for you").to_string()),
            sub_right: Some(t("Needs attention").to_uppercase()),
        }
    } else if c.active > 0 {
        GiantWords {
            word: t("Running").to_string(),
            right: String::new(),
            bad: false,
            muted: false,
            fig,
            sub_left: if c.passive > 0 { tf("{count} idle", &[("count", &c.passive)]) } else { t("No app is idle").to_string() },
            sub_right: Some(t("Running").to_uppercase()),
        }
    } else {
        GiantWords {
            word: t("All idle").to_string(),
            right: format!("{:02}", c.passive),
            bad: false,
            muted: true,
            fig,
            sub_left: t("They appear in the bar when they become active").to_string(),
            sub_right: Some(t("Idle").to_uppercase()),
        }
    }
}

fn giant_px(words: &GiantWords) -> f32 {
    let chars = words.word.chars().count() + words.right.chars().count() + 4;
    let inner_w = PANEL_W - PAD * 2.0;
    (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX)
}

fn giant_block_h(words: &GiantWords) -> f32 {
    EYEBROW_H + BLOCK_GAP + giant_px(words) * GIANT_LEADING + SUBROW_GAP_PX + SUBROW_H
}

/// The overall state as the poster's giant word, its sub-line saying
/// the one consequence the figure and strip do not already say.
fn giant_block(words: &GiantWords, mono: &SharedString, palette: &MandaraPalette) -> (AnyElement, f32) {
    let size_px = giant_px(words);
    let giant_h = size_px * GIANT_LEADING;
    let right_color = if words.bad {
        readable(palette.urgent_coral, palette)
    } else if words.muted {
        palette.on_surface_variant
    } else {
        readable(palette.primary, palette)
    };
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(t("Background apps").to_string(), words.fig.clone(), mono, palette))
        .child(
            div()
                .mt(px(BLOCK_GAP))
                .h(px(giant_h))
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .font_family(UNBOUNDED)
                .text_size(px(size_px))
                .line_height(px(giant_h))
                .font_weight(FontWeight::BLACK)
                .child(div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(words.word.clone()))
                .when(!words.right.is_empty(), |el| {
                    el.child(div().flex_none().text_color(right_color.hsla()).child("→"))
                        .child(div().flex_none().whitespace_nowrap().text_color(right_color.hsla()).child(ltr_isolate(&words.right)))
                }),
        )
        .child(
            div()
                .mt(px(SUBROW_GAP_PX))
                .h(px(SUBROW_H))
                .flex_none()
                .row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .row()
                        .items_center()
                        .gap(px(tokens::SM))
                        .child(tick(right_color))
                        .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(words.sub_left.clone())),
                )
                .when_some(words.sub_right.clone(), |el, sub_right| {
                    el.child(
                        div()
                            .flex_none()
                            .row()
                            .items_center()
                            .gap(px(tokens::SM))
                            .child(tick(tick_pastel(palette)))
                            .child(
                                div()
                                    .font_family(mono.clone())
                                    .text_size(px(text::CAPTION))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(palette.on_surface_variant.hsla())
                                    .child(sub_right),
                            ),
                    )
                }),
        );
    (el.into_any_element(), giant_block_h(words))
}

/// The header sub-line: the watcher role, a fact shown nowhere else.
fn role_line(state: &TrayState) -> String {
    match state.role {
        TrayRole::Watcher => t("Hosting the tray for every app").to_string(),
        TrayRole::Host => t("Another watcher hosts the tray").to_string(),
        TrayRole::Offline => t("Not connected to the session bus yet").to_string(),
    }
}

/// The poster header: the app badge, the mono eyebrow, the role line.
fn header_row(state: &TrayState, mono: &SharedString, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(HEADER_ROW_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(HEADER_GAP_PX))
        .child(shape_badge("grid", HEADER_BADGE_PX, BADGE_APP, 0, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(t("System tray").to_uppercase()),
                )
                .child(
                    div()
                        .text_size(px(HEADER_TITLE_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .whitespace_nowrap()
                        .truncate()
                        .text_color(palette.on_surface.hsla())
                        .child(role_line(state)),
                ),
        )
        .into_any_element()
}

/// The strip name's size tier by character count: long names shrink
/// in steps instead of truncating mid-name beside the seat.
fn strip_name_px(chars: usize) -> f32 {
    if chars <= STRIP_NAME_XL_MAX {
        STRIP_BIG_XL_PX
    } else if chars <= STRIP_NAME_L_MAX {
        STRIP_BIG_L_PX
    } else if chars <= STRIP_NAME_M_MAX {
        STRIP_BIG_M_PX
    } else {
        STRIP_BIG_S_PX
    }
}

fn strip_main_h(name_chars: usize) -> f32 {
    STRIP_EYEBROW_H + STRIP_EYEBROW_GAP_PX + strip_name_px(name_chars) * STRIP_BIG_LEADING + STRIP_PILL_ROW_GAP + STRIP_PILL_ROW_H
}

fn strip_h_for(item: &TrayItem) -> f32 {
    STRIP_PAD_PX * 2.0 + strip_main_h(item.display_name().chars().count()).max(STRIP_SEAT_PX)
}

/// The attention strip: the one app that needs you, at poster size —
/// its name, the action pill, its seat — opening its page (or
/// activating it) like its list row does. Shown only while some app
/// needs attention; a quiet tray has no such app to spotlight.
fn strip_el(item: &TrayItem, idx: usize, monochrome: bool, palette: &MandaraPalette, mono: &SharedString, interactive: bool, second: bool) -> (AnyElement, f32) {
    let hue = palette.urgent_coral.hue();
    let fill = Color::oklch(STRIP_BAD_L, STRIP_BAD_C, hue);
    let ink = Color::oklch(STRIP_BAD_INK_L, STRIP_BAD_INK_C, hue);
    let on_tint = ink.with_alpha(0.62);
    let name = item.display_name();
    let chars = name.chars().count();
    let big_px = strip_name_px(chars);
    let pill_text = if item.menu.is_some() { t("Open its menu") } else { t("Open the app") };
    let h = strip_h_for(item);
    let base = div()
        .relative()
        .overflow_hidden()
        .h(px(h))
        .flex_none()
        .rounded(px(crate::style::radius(STRIP_RADIUS_PX)))
        .bg(fill.hsla())
        .child(
            shape_fill(mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                .absolute()
                .right(px(-STRIP_SUNNY_BLEED_PX))
                .top(px(-STRIP_SUNNY_BLEED_PX)),
        )
        .child(
            div()
                .relative()
                .h_full()
                .p(px(STRIP_PAD_PX))
                .row()
                .items_center()
                .gap(px(tokens::MD))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .h(px(STRIP_EYEBROW_H))
                                .font_family(mono.clone())
                                .text_size(px(text::CAPTION))
                                .font_weight(FontWeight::BOLD)
                                .text_color(on_tint.hsla())
                                .child(t("Over to you").to_uppercase()),
                        )
                        .child(
                            div()
                                .mt(px(STRIP_EYEBROW_GAP_PX))
                                .min_w(px(0.0))
                                .truncate()
                                .font_family(UNBOUNDED)
                                .text_size(px(big_px))
                                .line_height(px(big_px * STRIP_BIG_LEADING))
                                .font_weight(FontWeight::BLACK)
                                .text_color(ink.hsla())
                                .child(name),
                        )
                        .child(
                            div()
                                .mt(px(STRIP_PILL_ROW_GAP))
                                .h(px(STRIP_PILL_ROW_H))
                                .row()
                                .items_center()
                                .child(
                                    div()
                                        .min_w(px(0.0))
                                        .overflow_hidden()
                                        .rounded_full()
                                        .bg(ink.hsla())
                                        .px(px(FOOTER_BTN_PAD))
                                        .py(px(tokens::SM))
                                        .child(div().min_w(px(0.0)).truncate().text_size(px(FOOTER_HINT_PX + 2.0)).font_weight(FontWeight::SEMIBOLD).text_color(fill.hsla()).child(pill_text)),
                                ),
                        ),
                )
                .child(seat_with_icon(item, STRIP_SEAT_PX, STRIP_SEAT_ICON_PX, Color::oklch(PASTEL_L, PASTEL_C, hue), crate::plugins::panel_fx::on_pastel(), monochrome, palette)),
        );
    let el = if interactive {
        let hover_fill = Color::oklch((STRIP_BAD_L + STRIP_HOVER_LIFT).min(0.95), STRIP_BAD_C, hue);
        let key = item.key.clone();
        base.id((if second { "tray-strip-deep" } else { "tray-strip" }, idx))
            .cursor_pointer()
            .hover(move |s| s.bg(hover_fill.hsla()))
            .on_click(move |_, _, cx| {
                let item = model(cx).read(cx).state.items.iter().find(|i| i.key == key).cloned();
                if let Some(item) = item {
                    if item.menu.is_some() {
                        open_menu(&item.key, cx);
                    } else {
                        close_panel(cx);
                        primary(&item, 0.0, 0.0, cx);
                    }
                }
            })
            .into_any_element()
    } else {
        base.into_any_element()
    };
    (el, h)
}

/// An app pill's detail line: only facts its mono status word does
/// not already say — a tooltip, or (passive) where it stays hidden.
/// The spotlight app's tooltip lives in the giant sub-row instead.
fn app_detail(item: &TrayItem, is_spotlight: bool) -> String {
    if is_spotlight {
        return String::new();
    }
    match item.status {
        ItemStatus::Passive => tooltip_line(item).unwrap_or_else(|| t("Hidden from the bar").to_string()),
        _ => tooltip_line(item).unwrap_or_default(),
    }
}

/// One app as a separated pill button on the overview.
fn app_pill(i: usize, item: &TrayItem, monochrome: bool, palette: &MandaraPalette, mono: &SharedString, interactive: bool, second: bool, is_spotlight: bool) -> AnyElement {
    let hover = palette.on_surface.with_alpha(alpha(PILL_HOVER, palette));
    let key = item.key.clone();
    let attention = item.status == ItemStatus::NeedsAttention;
    let (glyph, word) = match item.status {
        ItemStatus::NeedsAttention => ("alert", t("Needs attention")),
        ItemStatus::Passive => ("pause", t("Idle")),
        ItemStatus::Active => ("check", t("Running")),
    };
    let glyph_color = if attention { readable(palette.urgent_coral, palette) } else { palette.on_surface_variant };
    let detail = app_detail(item, is_spotlight);
    let pill_h = if detail.is_empty() { APP_PILL_COMPACT_H } else { APP_PILL_H };
    let detail_row = if detail.is_empty() {
        div().into_any_element()
    } else {
        div()
            .h(px(DETAIL_LINE_H))
            .row()
            .items_center()
            .gap(px(APP_DETAIL_GAP_PX))
            .child(icon(glyph, APP_DETAIL_ICON_PX, glyph_color))
            .child(div().min_w(px(0.0)).truncate().child(detail))
            .into_any_element()
    };
    div()
        .id((if second { "tray-overview-deep" } else { "tray-overview" }, i))
        .h(px(pill_h))
        .flex_none()
        .px(px(tokens::SM))
        .pr(px(tokens::MD))
        .rounded_full()
        // Opaque, like the menu rows: no blur halo around the pill.
        .bg(palette.surface_container_high.with_alpha(1.0).hsla())
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .when(interactive, move |el| el.cursor_pointer().hover(move |s| s.bg(hover.hsla())))
        .child(seat_with_icon(item, APP_SEAT_PX, APP_ICON_PX, palette.surface_container_high.with_alpha(1.0), palette.on_surface, monochrome, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(LINE_GAP_PX))
                .text_start()
                .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(item.display_name()))
                .child(div().text_size(px(text::LABEL)).text_color(glyph_color.hsla()).child(detail_row)),
        )
        .child(
            div()
                .flex_none()
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(glyph_color.hsla())
                .child(word.to_uppercase()),
        )
        .when(item.menu.is_some(), |el| el.child(icon(dir_icon("chevron-right"), CHEVRON_PX, palette.on_surface_variant)))
        .when(interactive, |el| {
            el.on_click(move |_, _, cx| {
                let item = model(cx).read(cx).state.items.iter().find(|i| i.key == key).cloned();
                if let Some(item) = item {
                    if item.menu.is_some() {
                        open_menu(&item.key, cx);
                    } else {
                        close_panel(cx);
                        primary(&item, 0.0, 0.0, cx);
                    }
                }
            })
        })
        .into_any_element()
}

/// The one filled action of a panel: a primary pill.
fn primary_pill(id: &'static str, label: &'static str, palette: &MandaraPalette, interactive: bool, on_click: impl Fn(&mut gpui::Window, &mut App) + 'static) -> gpui::Stateful<gpui::Div> {
    let fill = palette.primary;
    let ink = palette.on_primary;
    let hover = fill.mix(ink, crate::kit::alpha::HOVER_FILLED);
    div()
        .id(id)
        .occlude()
        .h(px(FOOTER_BTN_H))
        .px(px(FOOTER_BTN_PAD))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .gap(px(ACTION_GAP))
        .when(interactive, |el| el.cursor_pointer())
        .bg(fill.hsla())
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.hsla())
        .when(interactive, move |el| el.hover(move |s| s.bg(hover.hsla())))
        .child(label)
        .when(interactive, |el| el.on_click(move |_, window, cx| on_click(window, cx)))
}

/// A quiet menu-level note (an empty level, a menu still loading),
/// dressed as one menu row so a level never changes shape around it.
fn status_row(icon_name: &'static str, label: impl Into<gpui::SharedString>, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(STATUS_ROW_H))
        .px(px(ROW_PAD_X))
        .flex_none()
        .rounded(px(crate::style::radius(ROW_RADIUS)))
        // Opaque: a translucent fill lets the compositor's blur halo
        // frame every row against the panel.
        .bg(palette.surface_container_high.with_alpha(1.0).hsla())
        .row()
        .items_center()
        .gap(px(ROW_GAP))
        .text_size(px(text::BODY_S))
        .text_color(palette.on_surface_variant.hsla())
        .child(icon(icon_name, LEAD_ICON, palette.on_surface_variant))
        .child(div().min_w(px(0.0)).truncate().child(label.into()))
        .into_any_element()
}

/// How many lines an identity title takes (estimated, capped).
fn identity_lines(title: &str) -> usize {
    title.chars().count().div_ceil(IDENTITY_TITLE_CHARS).clamp(1, IDENTITY_TITLE_MAX_LINES)
}

fn identity_h_for(title: &str) -> f32 {
    let col_h = EYEBROW_H + BLOCK_GAP / 2.0 + IDENTITY_TITLE_LINE_H * identity_lines(title) as f32 + BLOCK_GAP / 2.0 + IDENTITY_SUB_H;
    IDENTITY_SEAT_PX.max(col_h)
}

/// The item page's identity: big seat, mono eyebrow, title and the
/// status sub-line, with the one filled Open action at the right.
fn identity_block(item: &TrayItem, title: &str, eyebrow: String, mono: &SharedString, monochrome: bool, palette: &MandaraPalette, interactive: bool, second: bool) -> (AnyElement, f32) {
    let attention = item.status == ItemStatus::NeedsAttention;
    let (glyph, status) = match item.status {
        ItemStatus::NeedsAttention => ("alert", t("Needs attention")),
        ItemStatus::Passive => ("pause", t("Idle")),
        ItemStatus::Active => ("check", t("Running")),
    };
    let glyph_color = if attention { readable(palette.urgent_coral, palette) } else { palette.on_surface_variant };
    let phrase = match tooltip_line(item) {
        Some(detail) if detail != status => format!("{status} · {detail}"),
        _ => status.to_string(),
    };
    let shown_title: String = title.chars().take(IDENTITY_TITLE_CHARS * IDENTITY_TITLE_MAX_LINES).collect();
    let h = identity_h_for(title);
    let key = item.key.clone();
    let el = div()
        .h(px(h))
        .flex_none()
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(seat_with_icon(item, IDENTITY_SEAT_PX, IDENTITY_ICON_PX, palette.surface_container_high, palette.on_surface, monochrome, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(EYEBROW_H))
                        .font_family(mono.clone())
                        .text_size(px(text::CAPTION))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .truncate()
                        .child(eyebrow.to_uppercase()),
                )
                .child(
                    div()
                        .mt(px(BLOCK_GAP / 2.0))
                        .text_size(px(IDENTITY_TITLE_PX))
                        .line_height(px(IDENTITY_TITLE_LINE_H))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .child(shown_title),
                )
                .child(
                    div()
                        .mt(px(BLOCK_GAP / 2.0))
                        .h(px(IDENTITY_SUB_H))
                        .row()
                        .items_center()
                        .gap(px(APP_DETAIL_GAP_PX))
                        .child(icon(glyph, APP_DETAIL_ICON_PX, glyph_color))
                        .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(phrase)),
                ),
        )
        .when(!item.item_is_menu, |el| {
            el.child(primary_pill(if second { "tray-open-deep" } else { "tray-open" }, t("Open"), palette, interactive, move |_, cx| {
                send(cx, TrayCommand::Activate { item: key.clone(), x: 0, y: 0 });
                close_panel(cx);
            }))
        })
        .into_any_element();
    (el, h)
}

/// One tray level: the overview (`selected` none), an item's root menu, or
/// a submenu drilled into by `stack` (menu node ids from the root).
#[derive(Clone, PartialEq)]
struct LevelKey {
    selected: Option<String>,
    stack: Vec<i32>,
}

impl LevelKey {
    fn overview() -> Self {
        Self { selected: None, stack: Vec::new() }
    }

    /// Overview 0, an item's menu 1, each drilled-in submenu one deeper.
    fn depth(&self) -> i32 {
        if self.selected.is_none() { 0 } else { 1 + self.stack.len() as i32 }
    }
}

/// Follows the drill-down path as far as it still exists: the level
/// reached and the labels taken to get there.
fn resolved_level<'a>(menu: &'a TrayMenu, stack: &[i32]) -> (&'a MenuNode, Vec<&'a str>) {
    let mut level = &menu.root;
    let mut crumbs: Vec<&str> = Vec::new();
    for id in stack {
        match level.children.iter().find(|c| c.id == *id) {
            Some(next) => {
                crumbs.push(&next.label);
                level = next;
            }
            None => break,
        }
    }
    (level, crumbs)
}

/// A loaded level's full list height: its rows (or the empty note),
/// plus the parent back row and its separator with their list gaps.
fn menu_body_h(level: &MenuNode, drilled: bool) -> f32 {
    let (rows_h, has_rows) = level_rows_height(level);
    let base = if has_rows { rows_h } else { STATUS_ROW_H };
    if drilled {
        base + BACK_H + SEP_H + ROW_LIST_GAP * 2.0
    } else {
        base
    }
}

/// Visible non-separator entries of a level (the Menu eyebrow's figure).
fn menu_entry_count(level: &MenuNode) -> usize {
    level.children.iter().filter(|c| c.visible && !c.separator).count()
}

/// The identity title for a page: the drilled level's label when
/// inside a submenu, else the app's name.
fn identity_title(item: &TrayItem, crumbs: &[&str]) -> String {
    crumbs.last().map_or_else(|| item.display_name(), |s| s.to_string())
}

fn blocks_h(heights: &[f32]) -> f32 {
    heights.iter().sum::<f32>() + BLOCK_GAP * heights.len().saturating_sub(1) as f32
}

/// The natural height of `key`'s page (panel padding included), exactly
/// as [`level_page`] lays it out from the same measurement helpers:
/// long lists scroll at [`LIST_MAX_H`].
fn page_height(key: &LevelKey, state: &TrayState) -> f32 {
    match key.selected.as_ref().and_then(|k| state.items.iter().find(|i| &i.key == k)) {
        None => {
            let c = counts(state);
            let mut hs = vec![HEADER_ROW_H, giant_block_h(&giant_words(state))];
            if c.attention > 0
                && let Some(item) = state.items.iter().find(|i| i.status == ItemStatus::NeedsAttention)
            {
                hs.push(strip_h_for(item));
            }
            if c.total == 0 {
                hs.push(EMPTY_BADGE_BLOCK_H);
            } else {
                let spotlight = state.items.iter().position(|i| i.status == ItemStatus::NeedsAttention);
                let pills_h = state.items.iter().enumerate().map(|(i, it)| app_pill_h(it, Some(i) == spotlight)).sum::<f32>() + c.total.saturating_sub(1) as f32 * APP_PILL_GAP;
                hs.push(EYEBROW_H);
                hs.push(pills_h.min(LIST_MAX_H));
            }
            PAD * 2.0 + blocks_h(&hs)
        }
        Some(item) => {
            let menu = state.menu.as_ref().filter(|mm| mm.key == item.key);
            let (title, body) = match (item.menu.is_none(), menu) {
                (true, _) => (item.display_name(), vec![EMPTY_H, PILL_H_PX]),
                (false, None) => (item.display_name(), vec![STATUS_ROW_H]),
                (false, Some(menu)) => {
                    let (level, crumbs) = resolved_level(menu, &key.stack);
                    let body_h = menu_body_h(level, !crumbs.is_empty()).min(LIST_MAX_H);
                    let title = identity_title(item, &crumbs);
                    (title, vec![EYEBROW_H, body_h])
                }
            };
            let mut hs = vec![BACK_H, identity_h_for(&title)];
            hs.extend(body);
            PAD * 2.0 + blocks_h(&hs)
        }
    }
}

/// The `(shallow, deep)` left offsets of a drill-in's two pages inside the
/// clipped panel viewport.
///
/// Each page keeps the side its own slot owns, as a function of the
/// absolute pair coordinate `slide_t` alone (0 = shallow page home, 1 =
/// deep page home, `dir` mirrors it in RTL): the shallow page sits at
/// `-slide_t` and the deep one at `1 - slide_t`, exactly one page width
/// apart, so they always tile the viewport with no gap and neither ever
/// vanishes first. The destination only decides which page is incoming —
/// never where a page sits. Keying the offsets off incoming/outgoing
/// instead teleports both pages to the opposite sides when turning back
/// (`slide_t` still near its end): the outgoing page vanished fully
/// clipped while the incoming faded in at home, a blank body for the first
/// frames. Reversing mid-flight is continuous here: flipping the
/// destination swaps the roles at the same `slide_t`, moving neither page.
fn page_offsets(slide_t: f32, inner_w: f32, dir: f32) -> (f32, f32) {
    (-slide_t * inner_w * dir, (1.0 - slide_t) * inner_w * dir)
}

/// The height between two pages at pair progress `slide_t`, bounded by
/// the pair's own heights (the height spring's slight overshoot past its
/// target is its own).
fn pair_height(slide_t: f32, shallow_h: f32, deep_h: f32) -> f32 {
    let (lo, hi) = (shallow_h.min(deep_h), shallow_h.max(deep_h));
    (shallow_h + (deep_h - shallow_h) * slide_t).clamp(lo, hi)
}

/// Shifts a spring's value and target by `delta`, keeping its velocity:
/// the pair coordinate is re-based when a drill-in retargets onto a third
/// page, and the pages must not move for it.
fn shift_spring(spring: &mut SpringValue<f32>, delta: f32) {
    if delta == 0.0 {
        return;
    }
    let velocity = spring.velocity()[0];
    spring.snap_to(spring.value() + delta);
    spring.add_velocity([velocity, 0.0, 0.0, 0.0]);
}

/// The drill-in animation between tray levels (the dock menu's pair of
/// springs, for a stack of levels): `slide` carries the shallow→deep pair
/// coordinate on the spatial spring, `fade` the same coordinate on the
/// effects spring for opacity, and `height` springs (spatially) toward
/// the pair's lerped height so a level whose rows arrive late — a menu
/// still loading when its page starts sliding in — grows smoothly
/// instead of jumping. At rest the pair collapses onto the shown level
/// and a single page renders.
struct PageAnim {
    shallow: LevelKey,
    deep: LevelKey,
    /// The level being shown / headed to (the model's current level).
    target: LevelKey,
    target_deep: bool,
    /// Page data frozen when a page starts leaving: going back to the
    /// overview drops the menu (and frees its icons) at once, but the
    /// leaving page must keep its look until it has slid away. The
    /// incoming page's snapshot is refreshed every frame instead.
    shallow_state: Option<Rc<TrayState>>,
    deep_state: Option<Rc<TrayState>>,
    slide: SpringValue<f32>,
    fade: SpringValue<f32>,
    height: SpringValue<f32>,
    clock: FrameClock,
    initialized: bool,
}

impl PageAnim {
    fn new() -> Self {
        Self {
            shallow: LevelKey::overview(),
            deep: LevelKey::overview(),
            target: LevelKey::overview(),
            target_deep: false,
            shallow_state: None,
            deep_state: None,
            slide: SpringValue::new(0.0, page_spring()).with_rest_epsilon(PAGE_REST),
            fade: SpringValue::new(0.0, fade_spring()).with_rest_epsilon(PAGE_REST),
            height: SpringValue::new(INITIAL_PANEL_H, page_spring()).with_rest_epsilon(SIZE_EPSILON_PX),
            clock: FrameClock::new(),
            initialized: false,
        }
    }

    /// Collapses the pair onto `key` at rest, at natural height `h`.
    fn snap_to(&mut self, key: LevelKey, h: f32) {
        self.shallow = key.clone();
        self.deep = key.clone();
        self.target = key;
        self.target_deep = false;
        self.shallow_state = None;
        self.deep_state = None;
        self.slide.snap_to(0.0);
        self.fade.snap_to(0.0);
        self.height.snap_to(h);
        self.clock.idle();
        self.initialized = true;
    }

    /// Heads for `key`, retargeting both springs from wherever they are —
    /// turning back mid-transition reverses from the current position and
    /// velocity instead of restarting, and neither page moves for the
    /// retarget itself. `state` is the model's state at the click.
    fn retarget(&mut self, key: LevelKey, state: &Rc<TrayState>) {
        if key == self.target {
            return;
        }
        if key == self.deep || key == self.shallow {
            // Turning back to (or forward to) the page already paired.
            self.target_deep = key == self.deep;
            self.target = key;
            if self.target_deep {
                self.deep_state = Some(state.clone());
            } else {
                self.shallow_state = Some(state.clone());
            }
            let t = if self.target_deep { 1.0 } else { 0.0 };
            self.slide.set_target(t);
            self.fade.set_target(t);
            return;
        }
        // A third page: re-pair around the page being headed to (the one
        // that can be clicked), shifting the pair coordinate so that page
        // keeps the exact offset it has this frame; the new page abuts it
        // on its far side. A same-depth switch (another item's menu while
        // one is open) goes forward, like a drill-in.
        let incoming_is_deep = self.target_deep;
        let incoming = self.target.clone();
        let deeper = key.depth() >= incoming.depth();
        let (shallow, deep, target_deep, delta) = if deeper {
            (incoming, key.clone(), true, if incoming_is_deep { -1.0 } else { 0.0 })
        } else {
            (key.clone(), incoming, false, if incoming_is_deep { 0.0 } else { 1.0 })
        };
        shift_spring(&mut self.slide, delta);
        shift_spring(&mut self.fade, delta);
        self.shallow = shallow;
        self.deep = deep;
        self.target = key;
        self.target_deep = target_deep;
        // Both pages start from the state at the click; afterwards only
        // the target page's snapshot refreshes (see the field docs).
        self.shallow_state = Some(state.clone());
        self.deep_state = Some(state.clone());
        let t = if target_deep { 1.0 } else { 0.0 };
        self.slide.set_target(t);
        self.fade.set_target(t);
    }

    /// Collapses the pair onto the shown level once every spring rests.
    fn settle(&mut self) {
        self.shallow = self.target.clone();
        self.deep = self.target.clone();
        self.target_deep = false;
        self.shallow_state = None;
        self.deep_state = None;
        self.slide.snap_to(0.0);
        self.fade.snap_to(0.0);
        self.clock.idle();
    }

    /// Advances the springs one frame, asking for the next while any
    /// still moves (nothing is requested at rest). Reduced motion snaps
    /// every spring to its target at once, like the dock menu's.
    fn step(&mut self, shallow_h: f32, deep_h: f32, window: &mut gpui::Window, cx: &mut App) {
        let _motion = mandara_core::spring::MotionScope::new(mandara_config::motion::surface_speed(config(cx).read(cx).get().motion.surfaces.panels));
        let reduce = mandara_core::spring::motion_profile().reduce;
        self.slide.set_instant(reduce);
        self.fade.set_instant(reduce);
        // The height target follows the slide; setting it before the rest
        // check is what starts a height-only morph (a menu loading in
        // place) on the next frame.
        self.height.set_target(pair_height(self.slide.value(), shallow_h, deep_h));
        self.height.set_instant(reduce);
        if !self.slide.is_animating() && !self.fade.is_animating() && !self.height.is_animating() {
            self.settle();
            return;
        }
        let dt = self.clock.tick_vsync(Instant::now(), window.refresh_interval(cx));
        let moving = self.slide.step(dt) | self.fade.step(dt);
        self.height.set_target(pair_height(self.slide.value(), shallow_h, deep_h));
        self.height.set_instant(reduce);
        let moving = moving | self.height.step(dt);
        if moving {
            window.request_animation_frame();
        } else {
            self.clock.idle();
        }
        if !self.slide.is_animating() && !self.fade.is_animating() && !self.height.is_animating() {
            self.settle();
        }
    }
}

/// Air above the empty overview's badge, inside its block.
const EMPTY_BADGE_TOP_PX: f32 = 18.0;

/// One whole level's content (the column under the panel padding): the
/// poster overview, or an item's back pill, identity and current menu
/// level. `interactive` is false on a drill-in's outgoing page;
/// `second` gives the deeper page of a transition its suffixed ids.
fn level_page(
    key: &LevelKey,
    state: &TrayState,
    monochrome: bool,
    palette: &MandaraPalette,
    mono: &SharedString,
    p: &PanelCx,
    interactive: bool,
    second: bool,
) -> AnyElement {
    let item = key.selected.as_ref().and_then(|k| state.items.iter().find(|i| &i.key == k));
    let mut blocks: Vec<(AnyElement, f32)> = Vec::new();
    match item {
        None => {
            let c = counts(state);
            blocks.push((reveal(p, 0, header_row(state, mono, palette)), HEADER_ROW_H));
            let words = giant_words(state);
            let (giant, giant_h) = giant_block(&words, mono, palette);
            blocks.push((reveal(p, 1, giant), giant_h));
            let spotlight = state.items.iter().position(|i| i.status == ItemStatus::NeedsAttention);
            if let Some(idx) = spotlight {
                let (strip, strip_h) = strip_el(&state.items[idx], idx, monochrome, palette, mono, interactive, second);
                blocks.push((reveal(p, 2, strip), strip_h));
            }
            if c.total == 0 {
                blocks.push((
                    div()
                        .h(px(EMPTY_BADGE_BLOCK_H))
                        .flex_none()
                        .flex()
                        .justify_center()
                        .child(div().mt(px(EMPTY_BADGE_TOP_PX)).flex_none().child(shape_badge("grid", EMPTY_BADGE_PX, BADGE_APP, 0, palette)))
                        .into_any_element(),
                    EMPTY_BADGE_BLOCK_H,
                ));
            } else {
                let at = if blocks.len() > 2 { 3 } else { 2 };
                blocks.push((eyebrow_row(t("Apps").to_string(), None, mono, palette).into_any_element(), EYEBROW_H));
                let pills_h = state.items.iter().enumerate().map(|(i, it)| app_pill_h(it, Some(i) == spotlight)).sum::<f32>() + c.total.saturating_sub(1) as f32 * APP_PILL_GAP;
                let shown = pills_h.min(LIST_MAX_H);
                let fill = crate::shell::frame_color(palette);
                let list = div()
                    .relative()
                    .h(px(shown))
                    .flex_none()
                    .child(
                        div()
                            .id(if second { "tray-overview-list-deep" } else { "tray-overview-list" })
                            .size_full()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(APP_PILL_GAP))
                            .children(state.items.iter().enumerate().map(|(i, it)| app_pill(i, it, monochrome, palette, mono, interactive, second, Some(i) == spotlight))),
                    )
                    .when(pills_h > LIST_MAX_H + SIZE_EPSILON_PX, |el| {
                        el.child(div().absolute().left_0().right_0().bottom_0().h(px(LIST_FADE_PX)).bg(oklab_gradient(ANGLE_DOWN_DEG, fill.with_alpha(0.0), fill)))
                    })
                    .into_any_element();
                blocks.push((reveal(p, at, list), shown));
            }
        }
        Some(item) => {
            let accent = readable(palette.primary, palette);
            blocks.push((reveal(
                p,
                0,
                back_row("tray-back-list", "tray-back-list-deep", t("System tray").to_string(), palette, interactive, second, open_overview),
            ), BACK_H));
            let menu = state.menu.as_ref().filter(|mm| mm.key == item.key);
            let (level, crumbs) = match (item.menu.is_none(), menu) {
                (false, Some(menu)) => {
                    let (level, crumbs) = resolved_level(menu, &key.stack);
                    (Some(level), crumbs)
                }
                _ => (None, Vec::new()),
            };
            let (title, eyebrow) = match crumbs.last() {
                Some(label) => (label.to_string(), format!("{} · {}", item.display_name(), t("Menu"))),
                None => (item.display_name(), t("Background app").to_string()),
            };
            let (identity, identity_h) = identity_block(item, &title, eyebrow, mono, monochrome, palette, interactive, second);
            blocks.push((reveal(p, 1, identity), identity_h));
            if item.menu.is_none() {
                let item_key = item.key.clone();
                blocks.push((reveal(p, 2, empty_state("grid", t("No menu"), t("This app doesn't share a menu with the shell"), EMPTY_H, palette)), EMPTY_H));
                blocks.push((
                    div()
                        .h(px(PILL_H_PX))
                        .flex_none()
                        .flex()
                        .justify_center()
                        .child(pill_button(if second { "tray-ctx-deep" } else { "tray-ctx" }, None, t("Ask the app for its menu"), accent, palette, move |_, cx| {
                            if interactive {
                                send(cx, TrayCommand::ContextMenu { item: item_key.clone(), x: 0, y: 0 });
                                close_panel(cx);
                            }
                        }))
                        .into_any_element(),
                    PILL_H_PX,
                ));
            } else if let (Some(level), menu) = (level, menu) {
                let _ = menu;
                blocks.push((eyebrow_row(t("Menu").to_string(), Some(format!("{:02}", menu_entry_count(level))), mono, palette).into_any_element(), EYEBROW_H));
                let (rows, _) = level_rows(level, monochrome, palette, interactive, second);
                let drilled = !crumbs.is_empty();
                let body_h = menu_body_h(level, drilled);
                let shown = body_h.min(LIST_MAX_H);
                let mut elems: Vec<AnyElement> = Vec::new();
                if drilled {
                    let parent = crumbs.iter().rev().nth(1).map_or_else(|| item.display_name(), |s| s.to_string());
                    elems.push(parent_row(parent, palette, interactive, second));
                    elems.push(separator());
                }
                if rows.is_empty() {
                    elems.push(status_row("info", t("Empty"), palette));
                } else {
                    elems.extend(rows);
                }
                let fill = crate::shell::frame_color(palette);
                let list = div()
                    .relative()
                    .h(px(shown))
                    .flex_none()
                    .child(
                        div()
                            .id(if second { "tray-menu-list-deep" } else { "tray-menu-list" })
                            .size_full()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(ROW_LIST_GAP))
                            .children(elems),
                    )
                    .when(body_h > LIST_MAX_H + SIZE_EPSILON_PX, |el| {
                        el.child(div().absolute().left_0().right_0().bottom_0().h(px(LIST_FADE_PX)).bg(oklab_gradient(ANGLE_DOWN_DEG, fill.with_alpha(0.0), fill)))
                    })
                    .into_any_element();
                blocks.push((reveal(p, 2, list), shown));
            } else {
                blocks.push((reveal(p, 2, status_row("refresh", t("Loading menu…"), palette)), STATUS_ROW_H));
            }
        }
    }
    column(blocks).0
}

fn panel_view(p: PanelCx, size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>) -> impl Fn(&MandaraPalette, &mut gpui::Window, &mut App) -> AnyElement {
    let anim = RefCell::new(PageAnim::new());
    move |palette, window, cx| {
        let m = model(cx);
        let monochrome = config(cx).read(cx).get().appearance.bar_icons == mandara_config::IconStyle::Monochrome;
        let (state, selected, stack) = {
            let r = m.read(cx);
            // While closed the content keeps its last look (close morph).
            let selected = if r.stale && panel_open(cx) { None } else { r.selected.clone() };
            (r.state.clone(), selected, r.stack.clone())
        };
        let current = LevelKey { selected, stack };
        // The drill-in state first: detecting the model's level change
        // here (rather than in the click paths) covers every way of
        // getting there — bar, overview rows, commands — unchanged.
        let two: bool;
        let slide_t: f32;
        let fade_t: f32;
        let h: f32;
        let shallow_key: LevelKey;
        let deep_key: LevelKey;
        let shallow_state: Option<Rc<TrayState>>;
        let deep_state: Option<Rc<TrayState>>;
        let target_key: LevelKey;
        let target_deep: bool;
        {
            let mut a = anim.borrow_mut();
            if !a.initialized {
                let h0 = page_height(&current, &state);
                a.snap_to(current.clone(), h0);
            } else if current != a.target {
                a.retarget(current.clone(), &state);
            }
            let shallow_h = page_height(&a.shallow, a.shallow_state.as_deref().unwrap_or(&state));
            let deep_h = page_height(&a.deep, a.deep_state.as_deref().unwrap_or(&state));
            a.step(shallow_h, deep_h, window, cx);
            // The incoming page always shows the freshest state (a menu
            // arriving mid-slide); the outgoing page keeps its frozen one.
            if a.target_deep {
                a.deep_state = Some(state.clone());
            } else {
                a.shallow_state = Some(state.clone());
            }
            two = a.shallow != a.deep && (a.slide.is_animating() || a.fade.is_animating() || a.height.is_animating());
            slide_t = a.slide.value();
            fade_t = a.fade.value();
            h = a.height.value().max(0.0);
            shallow_key = a.shallow.clone();
            deep_key = a.deep.clone();
            shallow_state = a.shallow_state.clone();
            deep_state = a.deep_state.clone();
            target_key = a.target.clone();
            target_deep = a.target_deep;
        }
        // At rest the shown page is the one column, as before. Mid
        // drill-in both pages slide inside a clipped viewport the panel's
        // inner width: going deeper the incoming page comes in from the
        // reading-end side and the outgoing leaves out the start side;
        // coming back the same two page positions run in reverse,
        // crossfading on the effects spring (each page's opacity is its
        // distance from the fade coordinate, so re-pairing onto a third
        // page mid-flight moves no opacity either). The outgoing page is inert;
        // the incoming one already takes clicks, so turning back
        // mid-slide retargets from here.
        let mono = fonts(cx).mono;
        let dir = if crate::bidi::rtl() { -1.0 } else { 1.0 };
        let mut col = div().size_full().p(px(PAD)).flex().flex_col().overflow_hidden();
        if two {
            let (shallow_off, deep_off) = page_offsets(slide_t, PAGE_INNER_W, dir);
            col = col.child(
                div()
                    .relative()
                    .overflow_hidden()
                    .flex_none()
                    .w(px(PAGE_INNER_W))
                    .h(px((h - PAD * 2.0).max(0.0)))
                    .child(
                        div()
                            .absolute()
                            .left(px(shallow_off))
                            .top(px(0.0))
                            .w(px(PAGE_INNER_W))
                            .opacity((1.0 - fade_t.abs()).clamp(0.0, 1.0))
                            .child(level_page(&shallow_key, shallow_state.as_deref().unwrap_or(&state), monochrome, palette, &mono, &p, !target_deep, false)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(deep_off))
                            .top(px(0.0))
                            .w(px(PAGE_INNER_W))
                            .opacity((1.0 - (fade_t - 1.0).abs()).clamp(0.0, 1.0))
                            .child(level_page(&deep_key, deep_state.as_deref().unwrap_or(&state), monochrome, palette, &mono, &p, target_deep, true)),
                    ),
            );
        } else {
            col = col.child(level_page(&target_key, &state, monochrome, palette, &mono, &p, true, false));
        }
        if (f32::from(size_cell.get().height) - h).abs() > SIZE_EPSILON_PX {
            size_cell.set(size(px(PANEL_W), px(h)));
        }
        col.into_any_element()
    }
}

/// An integer argument clamped into `i32` (no silent wrap-around).
fn saturate_i32(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX })
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("System tray"), tk("Status icons and menus of background apps"), Some(Zone::Right)), |window, cx, panel_cx| {
        let m = model(cx);
        let stash = super::stash::entity(cx);
        let bar = cx
            .new(|cx| {
                let v = FnView::new(None, bar_view, window, cx);
                cx.observe(&m, |_, _, cx| cx.notify()).detach();
                // Minimized shelves show here too.
                cx.observe(&stash, |_, _, cx| cx.notify()).detach();
                v
            })
            .into();
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(INITIAL_PANEL_H))));
        let render = panel_view(panel_cx.clone(), size_cell.clone());
        let panel = cx
            .new(|cx| {
                let v = FnView::new(None, render, window, cx);
                cx.observe(&m, |_, _, cx| cx.notify()).detach();
                v
            })
            .into();
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: size_cell }),
            // The chip (outside the icons) shows every item, passive ones too.
            on_click: Some(Rc::new(|_, cx| {
                if panel_open(cx) {
                    close_panel(cx);
                } else {
                    open_overview(cx);
                }
            })),
            ..PluginInstance::empty()
        }
    });

    r.command(ID, CommandSpec::new("tray status", tk("Tray items (role, status, icons, menus)"), |_, cx| Ok(json(&*model(cx).read(cx).state))));
    r.command(
        ID,
        CommandSpec::new_output("tray activate", tk("Activate a tray item (its primary action)"), |a, cx| request(cx, TrayCommand::Activate { item: a.rest(0), x: 0, y: 0 }))
            .arg(ArgSpec::required("item", ArgKind::String, tk("item id, title or key"))),
    );
    r.command(
        ID,
        CommandSpec::new_output("tray secondary", tk("Secondary action of a tray item (middle-click)"), |a, cx| request(cx, TrayCommand::SecondaryActivate { item: a.rest(0), x: 0, y: 0 }))
            .arg(ArgSpec::required("item", ArgKind::String, tk("item id, title or key"))),
    );
    r.command(
        ID,
        CommandSpec::new_output("tray scroll", tk("Scroll a tray item by steps (negative = up)"), |a, cx| {
            let delta = saturate_i32(a.int(1)?);
            request(cx, TrayCommand::Scroll { item: a.str(0)?.to_string(), delta, horizontal: false })
        })
        .arg(ArgSpec::required("item", ArgKind::String, tk("item id, title or key")))
        .arg(ArgSpec::required("delta", ArgKind::Integer, tk("steps"))),
    );
    r.command(
        ID,
        CommandSpec::new_output("tray menu", tk("Load a tray item's menu and print its entries with ids"), |a, cx| request(cx, TrayCommand::OpenMenu(a.rest(0))))
            .arg(ArgSpec::required("item", ArgKind::String, tk("item id, title or key"))),
    );
    r.command(
        ID,
        CommandSpec::new_output("tray click", tk("Click an entry of the loaded tray menu by id"), |a, cx| {
            let id = saturate_i32(a.int(0)?);
            request(cx, TrayCommand::MenuClick { id })
        })
            .arg(ArgSpec::required("id", ArgKind::Integer, tk("menu entry id (from `tray menu`)"))),
    );
    r.command(
        ID,
        CommandSpec::new("tray open", tk("Open the tray panel (an item's menu, or the overview)"), |a, cx| {
            let query = a.rest(0);
            if query.is_empty() {
                open_overview(cx);
                return Ok(json!({ "open": "overview" }));
            }
            let key = model(cx).read(cx).state.find(&query).map(|i| i.key.clone()).ok_or_else(|| tf("No tray item matching \"{query}\"", &[("query", &query)]))?;
            if !(panel_open(cx) && model(cx).read(cx).selected.as_deref() == Some(key.as_str()) && !model(cx).read(cx).stale) {
                open_menu(&key, cx);
            }
            Ok(json!({ "open": key }))
        })
        .arg(ArgSpec::optional("item", ArgKind::String, tk("item id, title or key"))),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monochrome_detection() {
        let white = Pixmap::from_rgba(2, 1, vec![255, 255, 255, 255, 250, 250, 250, 200]).unwrap();
        let color = Pixmap::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 200, 40, 255]).unwrap();
        assert!(is_monochrome(&white));
        assert!(!is_monochrome(&color));
    }

    #[test]
    fn theme_path_lookup_is_graceful() {
        assert!(theme_path_icon("", "x").is_none());
        assert!(theme_path_icon("/nonexistent", "x").is_none());
    }

    /// Regression (the dock menu's lesson): the drill-in offsets are a
    /// function of the pair coordinate alone, never of which page is
    /// incoming — keying them off the roles teleported both pages when
    /// turning back. The shallow page owns the start side, the deep one
    /// the reading-end side, mirrored in RTL, and the pair always abuts.
    #[test]
    fn drill_in_pages_keep_their_sides_when_turning_back() {
        let w = PAGE_INNER_W;
        assert_eq!(page_offsets(0.0, w, 1.0), (0.0, w), "forward start: shallow home, deep one width to the end side");
        assert_eq!(page_offsets(1.0, w, 1.0), (-w, 0.0), "back start: deep still home, shallow one width to the start side");
        let mid = page_offsets(0.5, w, 1.0);
        assert_eq!(mid, (-w / 2.0, w / 2.0));
        assert_eq!(mid.1 - mid.0, w, "the pages abut at every progress");
        assert_eq!(page_offsets(0.0, w, -1.0), (0.0, -w), "RTL mirrors the forward entry");
        assert_eq!(page_offsets(1.0, w, -1.0), (w, 0.0), "RTL mirrors the back entry");
    }

    #[test]
    fn pair_height_stays_between_the_pages() {
        assert_eq!(pair_height(0.0, 200.0, 320.0), 200.0);
        assert_eq!(pair_height(0.5, 200.0, 320.0), 260.0);
        assert_eq!(pair_height(1.0, 200.0, 320.0), 320.0);
        assert_eq!(pair_height(1.2, 200.0, 320.0), 320.0, "slide overshoot does not stretch the panel");
        assert_eq!(pair_height(0.5, 320.0, 320.0), 320.0);
    }

    /// The tray box's arrow points away from the bar edge the panel drops
    /// from.
    #[test]
    fn box_arrow_points_to_the_panel() {
        use mandara_config::BarPosition;
        assert_eq!(arrow_for(BarPosition::Top), "chevron-down");
        assert_eq!(arrow_for(BarPosition::Bottom), "chevron-up");
        // Side bars mirror with the reading direction (English here).
        assert_eq!(arrow_for(BarPosition::Left), "chevron-right");
        assert_eq!(arrow_for(BarPosition::Right), "chevron-left");
    }
}
