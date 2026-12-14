//! Notification center: bell with unread count in the bar (or a chip with
//! the latest notification, [`bar`]); panel and
//! sidebar card listing notifications grouped by app (app icon, count,
//! per-app clear), glass notification cards with actions and dismiss, a
//! do-not-disturb pill and clear-all. Popups (toasts) are drawn by the
//! shell host from the same state with [`notification_card`].

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Local, TimeZone};
use gpui::{
    AnyElement, App, AppContext as _, ElementId, Entity, FontStyle, FontWeight, HighlightStyle, InteractiveElement, IntoElement, ObjectFit, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, StyledImage as _, UnderlineStyle, Window, canvas, div, Div, img, prelude::FluentBuilder as _, px, size,
};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::notifications::AutoDnd;
use mandara_services::{Notification, NotificationCommand, NotificationsState, Urgency};
use mandara_theme::MandaraPalette;

use super::panel_fx::{
    self, EXPIRY_MARGIN, LINK_H_PX, LINK_HOVER_ALPHA, PanelShape, SMALL_ICON_PX, empty_state, pill_button, readable,
    redraw_in,
};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::hub::Domains;
use super::{domain_view, domain_view_observing, json};
use crate::fonts::{UNBOUNDED, tabular_nums};
use crate::hub::hub;
use crate::icons::icon;
use crate::kit::{card, icon_button, reveal, text, tokens};

mod activation;
mod bar;
mod swipe;

pub const ID: &str = "notifications";

const PANEL_W: f32 = 500.0;
/// The panel's inner padding (a Material 3 Expressive panel breathes).
const PAD: f32 = tokens::LG;
const EMPTY_H: f32 = 180.0;
/// Panel height before the first layout pass, and its cap (it scrolls).
const INITIAL_PANEL_H: f32 = 300.0;
const MAX_PANEL_H: f32 = 660.0;
/// Corner radius of the sidebar card's inner blocks.
const SIDEBAR_RADIUS_PX: f32 = 14.0;
/// Cards shown per app group.
const MAX_PER_GROUP: usize = 6;
/// Action buttons shown per notification.
const MAX_ACTIONS: usize = 3;
/// Opening progress past which the panel counts as seen / below which it
/// counts as closed again.
const SEEN_PROGRESS: f32 = 0.5;
const CLOSED_PROGRESS: f32 = 0.1;

// Relative timestamps ("now", "5m", "3h", then a date).
const SECS_PER_MIN: i64 = 60;
const SECS_PER_HOUR: i64 = 3600;
const SECS_PER_DAY: i64 = 86_400;

/// Resolved notification / app icons kept (cleared when full).
const ICON_CACHE_CAP: usize = 128;
/// Cards the notification center shows per page ("Show more" adds a page;
/// the count resets when the panel closes).
const PAGE_SIZE: usize = 12;
/// Cards on the sidebar card (no paging there).
const SIDEBAR_LIMIT: usize = 6;
/// Height of the "Show more" row.
const MORE_H: f32 = 36.0;
/// Height of the inline-reply composer.
const REPLY_H: f32 = 100.0;
/// Notification images are decoded as thumbnails at most this many pixels
/// on a side (the 40 px card icon at up to 3× scale) — never full size: an
/// `image-path` hint can point at a whole screenshot.
const THUMB_PX: u32 = 128;
/// Thumbnails kept decoded (LRU; the oldest is dropped, CPU and GPU).
const THUMB_CACHE_CAP: usize = 48;
/// Thumbnails unused for this long are dropped on the next sweep.
const THUMB_IDLE: Duration = Duration::from_secs(300);

//
// Material 3 Expressive: tonal cards with generous radii, grouped rows
// without dividers, one strong tone (the header's glyph seat) and pills for
// every control.

// Notification card.
const CARD_PAD_PX: f32 = 12.0;
const CARD_GAP_PX: f32 = 10.0;
/// App icon corner radius as a fraction of its side; glyph fallback size.
const ICON_RADIUS_FRAC: f32 = 0.3;
const ICON_GLYPH_FRAC: f32 = 0.5;
/// Fallback icon fill: the accent at this alpha on the card surface.
const ICON_FILL: f32 = 0.2;
const TEXT_GAP_PX: f32 = 3.0;
const TITLE_GAP_PX: f32 = 8.0;
const UNREAD_DOT_PX: f32 = 7.0;
const BODY_LINE_PX: f32 = 17.0;
const BODY_LINES_COMPACT: usize = 2;
const BODY_LINES_FULL: usize = 5;
/// Toast body lines in compact mode.
const BODY_LINES_TOAST_COMPACT: usize = 1;
/// Toast size multiplier bounds.
pub const TOAST_SCALE: (f32, f32) = (0.75, 1.5);
/// `value` hint progress bar.
const PROGRESS_H_PX: f32 = 4.0;
const PERCENT: f32 = 100.0;
const ACTIONS_TOP_PX: f32 = 4.0;
const ACTION_GAP_PX: f32 = 6.0;
const ACTION_PAD_X_PX: f32 = 12.0;
/// Action button size: half a step above the label size.
const ACTION_TEXT_PX: f32 = text::LABEL + 0.5;
const ACTION_FILL_ALPHA: f32 = 0.14;
const ACTION_HOVER_ALPHA: f32 = 0.22;
const DISMISS_PX: f32 = 26.0;

/// Poster popup (toasts): shape-xl corners at toast scale, roomier pads.
const POSTER_RADIUS_PX: f32 = 20.0;
const POSTER_PAD_PX: f32 = 14.0;
/// Poster popup: the app icon seat.
const POSTER_ICON_PX: f32 = 44.0;
/// Poster title: the text TITLE stepped up — emphasized, still one line.
const POSTER_TITLE_PX: f32 = text::TITLE + 1.5;
/// Poster body line height at BODY size.
const POSTER_BODY_LINE_PX: f32 = 19.0;
/// Poster action pill height: PILL_H stepped up for a thumb-first surface.
const POSTER_ACTION_H_PX: f32 = 32.0;
/// Poster `value` bar height, and the dismiss button's side.
const POSTER_PROGRESS_H_PX: f32 = 6.0;
const POSTER_DISMISS_PX: f32 = 28.0;
/// Critical strip: padding, and the flower bleeding off its top-right
/// corner (clipped by the card's own rounded clip).
const POSTER_STRIP_PAD_X_PX: f32 = 14.0;
const POSTER_STRIP_PAD_Y_PX: f32 = 9.0;
const POSTER_STRIP_SHAPE_PX: f32 = 64.0;
const POSTER_STRIP_SHAPE_BLEED_PX: f32 = 22.0;
const POSTER_STRIP_SHAPE_ALPHA: f32 = 0.15;
/// The critical strip's pastel fill and its dark ink, at the urgent hue
/// (CI's bad-strip values): `readable(coral)` would wash out on the band.
const POSTER_STRIP_FILL_L: f32 = 0.8;
const POSTER_STRIP_CHROMA: f32 = 0.09;
const POSTER_STRIP_INK_L: f32 = 0.27;
/// Hover lift for a filled action: OKLCH lightness added to its own fill.
const POSTER_HOVER_LIFT: f32 = 0.04;
/// The no-icon fallback badge's pastel turn: one kind, one pastel.
const POSTER_BADGE_TURN: u32 = 0;

// Poster centre panel (the curtain): the giant word, the newest-arrival
// strip and separated pill rows, in the shipped posters' anatomy.
const CENTRE_GAP_PX: f32 = tokens::MD;
const POSTER_HEADER_H_PX: f32 = 36.0;
const POSTER_BANNER_H_PX: f32 = 60.0;
const GIANT_EYEBROW_GAP_PX: f32 = tokens::SM;
const GIANT_LEADING: f32 = 1.15;
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_MIN_PX: f32 = 20.0;
const GIANT_MAX_PX: f32 = 44.0;
const EYEBROW_H_PX: f32 = 16.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H_PX: f32 = 18.0;
const STRIP_PAD_PX: f32 = 14.0;
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_EYEBROW_H_PX: f32 = 16.0;
/// The strip's big word by kind: a summary wraps, an until-time is a numeral.
const STRIP_BIG_TEXT_PX: f32 = 27.0;
const STRIP_BIG_TEXT_ROW_H_PX: f32 = 34.0;
const STRIP_BIG_TIME_PX: f32 = 44.0;
const STRIP_BIG_TIME_ROW_H_PX: f32 = 50.0;
const STRIP_BIG_REASON_PX: f32 = 23.0;
const STRIP_BIG_REASON_ROW_H_PX: f32 = 30.0;
const STRIP_PILL_H_PX: f32 = 32.0;
const STRIP_PILL_PAD_X_PX: f32 = 14.0;
const STRIP_PILL_TEXT_PX: f32 = 12.5;
const STRIP_PILL_CHAR_W: f32 = 0.55;
const STRIP_BIG_CHAR_W: f32 = 0.72;
const STRIP_SIDE_BIG_PX: f32 = 34.0;
const STRIP_SIDE_SUB_PX: f32 = 9.5;
const STRIP_SIDE_EST_W_PX: f32 = 96.0;
const STRIP_TINT_ALPHA: f32 = 0.62;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
/// The bad strip's pill: dark coral fill, pale ink (the popup strip's pair).
const STRIP_BAD_PILL_L: f32 = 0.3;
const STRIP_BAD_PILL_INK_L: f32 = 0.92;
/// Separated pill rows in the centre and the sidebar tab.
const LIST_ROW_RADIUS_PX: f32 = 20.0;
const LIST_ROW_PAD_Y_PX: f32 = 11.0;
const LIST_ROW_PAD_Y_SIDEBAR_PX: f32 = 9.0;
const LIST_ROW_PAD_R_PX: f32 = 14.0;
const LIST_ROW_PAD_L_PX: f32 = 10.0;
const LIST_BADGE_PX: f32 = 38.0;
const LIST_BADGE_SIDEBAR_PX: f32 = 34.0;
const LIST_ACTION_H_PX: f32 = 30.0;
const LIST_RIGHT_W_PX: f32 = 52.0;
/// The right column's height: its ago line, the dot row and the dismiss
/// button with their gaps — it, not the title stack, sets a short row.
const LIST_RIGHT_H_PX: f32 = 14.0 + 6.0 + 7.0 + 6.0 + 26.0;
const LIST_GROUP_HEAD_H_PX: f32 = 26.0;
const LIST_GAP_PX: f32 = tokens::SM;
const EMPTY_ROW_H_PX: f32 = 78.0;
const FOOTER_PILL_H_PX: f32 = 38.0;
const FOOTER_PILL_TEXT_PX: f32 = 13.0;
/// The strip's retarget spring, and how far it travels while settling.
const STRIP_ANIM: Duration = Duration::from_millis(420);
const ANIM_OFFSET_PX: f32 = 6.0;
const ANIM_MIN_OPACITY: f32 = 0.35;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
const EMPTY_BADGE_PX: f32 = 46.0;
const FOOTER_ICON_PX: f32 = 14.0;
const STRIP_PILL_GAP_PX: f32 = tokens::SM;

// Card height estimate (sizes the panel before layout).
const EST_TITLE_H: f32 = 20.0;
const EST_BODY_GAP_H: f32 = 3.0;
/// Characters per body line at the card width.
const EST_CHARS_PER_LINE: f32 = 44.0;
const EST_MIN_CARD_H: f32 = 64.0;

// Header.
/// The header row, its glyph seat and the gaps around them.
const HEADER_H_PX: f32 = 44.0;
const HEADER_SEAT_PX: f32 = 40.0;
const HEADER_GAP_PX: f32 = 12.0;
const HEADER_TITLE_GAP_PX: f32 = 1.0;
/// A glyph seat: its corner radius and glyph as shares of its side.
const SEAT_RADIUS_SHARE: f32 = 0.32;
const SEAT_GLYPH_SHARE: f32 = 0.5;

// App group eyebrow.
const GROUP_HEAD_GAP_PX: f32 = 8.0;
const GROUP_HEAD_PAD_X_PX: f32 = 4.0;
const COUNT_PAD_X_PX: f32 = 7.0;
const COUNT_H_PX: f32 = 18.0;
const COUNT_TEXT_PX: f32 = text::CAPTION;
const COUNT_FILL_ALPHA: f32 = 0.07;
const CLEAR_PAD_X_PX: f32 = 8.0;

// Header controls and the "another daemon" banner.
const CONTROLS_GAP_PX: f32 = 8.0;
const CLEAR_ALL_PX: f32 = 32.0;
const BANNER_H: f32 = 64.0;
const BANNER_PAD_X_PX: f32 = 12.0;
const BANNER_PAD_Y_PX: f32 = 9.0;
const BANNER_GAP_PX: f32 = 10.0;
/// The banner's warning wash and the seat inside it.
const BANNER_FILL_ALPHA: f32 = 0.12;
const BANNER_SEAT_PX: f32 = 30.0;
const BANNER_SEAT_ALPHA: f32 = 0.18;
const BANNER_ICON_PX: f32 = 15.0;

// Reply composer.
/// The seat beside the reply's label.
const REPLY_SEAT_PX: f32 = 30.0;

// Bar item (its unread count: `crate::bar::badge`).
const BAR_ICON_PX: f32 = 15.0;

pub fn send(cx: &mut App, command: NotificationCommand) {
    if let Some(s) = hub(cx).read(cx).notification_service.clone() {
        s.send(command);
    }
}

/// A notification id from a command argument (ids are `u32` on D-Bus).
fn notification_id(n: i64) -> Result<u32, String> {
    u32::try_from(n).map_err(|_| format!("invalid notification id {n}"))
}

fn request(cx: &mut App, command: NotificationCommand) -> Result<Output, String> {
    let s = hub(cx).read(cx).notification_service.clone().ok_or("notification service unavailable")?;
    Ok(Output::Pending(s.request(command)))
}

pub fn ago(ts: i64) -> String {
    let secs = Local::now().timestamp() - ts;
    match secs {
        ..SECS_PER_MIN => t("now").to_string(),
        SECS_PER_MIN..SECS_PER_HOUR => tf("{n}m", &[("n", &(secs / SECS_PER_MIN))]),
        SECS_PER_HOUR..SECS_PER_DAY => tf("{n}h", &[("n", &(secs / SECS_PER_HOUR))]),
        _ => Local.timestamp_opt(ts, 0).single().map(|d| d.format("%d %b").to_string()).unwrap_or_default(),
    }
}

/// Seconds until the [`ago`] label of a notification `age` seconds old
/// next changes (`None` once it shows a date, which never ticks).
fn next_label_change(age: i64) -> Option<i64> {
    match age.max(0) {
        a @ ..SECS_PER_HOUR => Some(SECS_PER_MIN - a % SECS_PER_MIN),
        a @ SECS_PER_HOUR..SECS_PER_DAY => Some(SECS_PER_HOUR - a % SECS_PER_HOUR),
        _ => None,
    }
}

/// How long until the soonest relative timestamp in `items` changes. Views
/// re-render then (only while visible) instead of on a fixed timer that
/// also runs while hidden.
fn relabel_delay(items: &[Notification]) -> Option<Duration> {
    let now = Local::now().timestamp();
    items.iter().filter_map(|n| next_label_change(now - n.timestamp)).min().map(|secs| Duration::from_secs(secs.unsigned_abs()) + EXPIRY_MARGIN)
}

thread_local! {
    /// `(icon, app)` hash → resolved image path. Theme lookups read files
    /// (GTK settings, icon dirs), so they must not run per card per frame.
    static ICONS: RefCell<HashMap<u64, Option<Arc<Path>>>> = RefCell::new(HashMap::new());
}

/// Cached icon resolution for a notification icon spec and its app.
fn resolve_icon(spec: &str, app: &str) -> Option<Arc<Path>> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (spec, app).hash(&mut h);
    let key = h.finish();
    if let Some(hit) = ICONS.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let found = if spec.starts_with('/') {
        Path::new(spec).exists().then(|| Arc::from(Path::new(spec)))
    } else {
        crate::icon_theme::resolve(spec, None, false).or_else(|| crate::apps::icon_for_app_id(app, false)).map(|r| Arc::from(r.path.as_path()))
    };
    // A file that is not there yet (a screenshot tool posts `image-path`
    // before writing it) is looked up again next time: a stat is cheap, and
    // a cached miss would hide the icon until the cache wraps.
    if found.is_none() && spec.starts_with('/') {
        return None;
    }
    ICONS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= ICON_CACHE_CAP {
            c.clear();
        }
        c.insert(key, found.clone());
    });
    found
}

/// Decodes an image file into a small BGRA thumbnail (runs on GPUI's
/// background executor through the asset cache).
struct Thumbnail;

impl gpui::Asset for Thumbnail {
    type Source = Arc<Path>;
    type Output = Result<Arc<gpui::RenderImage>, gpui::ImageCacheError>;

    #[allow(clippy::manual_async_fn, reason = "an `async fn` would borrow the `&mut App` argument; GPUI needs a 'static future")]
    fn load(source: Self::Source, _: &mut App) -> impl std::future::Future<Output = Self::Output> + Send + 'static {
        async move {
            let fail = |e: String| gpui::ImageCacheError::Asset(SharedString::from(e));
            let decoded = mandara_theme::material::open_image(&source).map_err(|e| fail(format!("{}: {e}", source.display())))?;
            let mut thumb = decoded.thumbnail(THUMB_PX, THUMB_PX).into_rgba8();
            // GPUI's renderer expects BGRA.
            for px in thumb.pixels_mut() {
                px.0.swap(0, 2);
            }
            Ok(Arc::new(gpui::RenderImage::new(smallvec::smallvec![image::Frame::new(thumb)])))
        }
    }
}

thread_local! {
    /// Thumbnails in use, least recently used first, with their last use.
    static THUMBS: RefCell<VecDeque<(Arc<Path>, Instant)>> = RefCell::new(VecDeque::with_capacity(THUMB_CACHE_CAP));
}

/// Drops a thumbnail from GPUI's asset cache and every window's atlas.
fn evict_thumbnail(path: &Arc<Path>, cx: &mut App) {
    if let Some(Ok(image)) = cx.fetch_asset::<Thumbnail>(path) {
        cx.drop_image(image, None);
    }
    cx.remove_asset::<Thumbnail>(path);
}

/// Marks `path` used now; evicts idle thumbnails and the oldest beyond the cap.
fn touch_thumbnail(path: &Arc<Path>, cx: &mut App) {
    let now = Instant::now();
    let evicted: Vec<Arc<Path>> = THUMBS.with(|t| {
        let mut t = t.borrow_mut();
        match t.iter().position(|(p, _)| p == path) {
            Some(i) => {
                if let Some(mut entry) = t.remove(i) {
                    entry.1 = now;
                    t.push_back(entry);
                }
            }
            None => t.push_back((path.clone(), now)),
        }
        let mut out = Vec::new();
        while t.len() > THUMB_CACHE_CAP || t.front().is_some_and(|(_, used)| now.duration_since(*used) > THUMB_IDLE) {
            match t.pop_front() {
                Some((p, _)) => out.push(p),
                None => break,
            }
        }
        out
    });
    for p in &evicted {
        evict_thumbnail(p, cx);
    }
}

/// The sidebar closed: with no notification list or popup left on screen,
/// the thumbnails its cards decoded leave the asset cache and the atlas
/// (they would otherwise wait for the next render to age out).
fn release_card(cx: &mut App) {
    if crate::toasts::list_on_screen(cx) || hub(cx).read(cx).notifications.items.iter().any(|n| n.popup) {
        return;
    }
    let all: Vec<Arc<Path>> = THUMBS.with(|t| {
        let mut t = t.borrow_mut();
        let all = t.drain(..).map(|(path, _)| path).collect();
        t.shrink_to(THUMB_CACHE_CAP);
        all
    });
    for path in &all {
        evict_thumbnail(path, cx);
    }
}

/// An image source that decodes `path` as a bounded thumbnail (SVGs are
/// vector: GPUI rasterizes those at their drawn size already).
fn thumbnail_source(path: Arc<Path>) -> gpui::ImageSource {
    let vector = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    if vector {
        return path.into();
    }
    gpui::ImageSource::Custom(Arc::new(move |window, cx| {
        touch_thumbnail(&path, cx);
        window.use_asset::<Thumbnail>(&path, cx)
    }))
}

/// Icon for a notification: a file path / URI, a theme icon name, or the
/// app's icon, falling back to a bell.
pub fn notification_icon(n: &Notification, size_px: f32, palette: &MandaraPalette) -> AnyElement {
    let path = n.icon.strip_prefix("file://").unwrap_or(&n.icon);
    match resolve_icon(path, &n.app_name) {
        // The image carries the radius itself (parents clip rectangles only).
        Some(p) => img(thumbnail_source(p)).size(px(size_px)).flex_none().rounded(px(crate::style::radius(size_px * ICON_RADIUS_FRAC))).object_fit(ObjectFit::Cover).into_any_element(),
        // Shell-posted notifications name a Mandara icon (e.g. "timer").
        None => {
            let accent = readable(palette.primary, palette);
            div()
                .size(px(size_px))
                .flex_none()
                .rounded(px(crate::style::radius(size_px * ICON_RADIUS_FRAC)))
                .bg(accent.with_alpha(ICON_FILL).hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(icon(crate::icons::ICON_NAMES.iter().find(|n| **n == path).copied().unwrap_or("bell"), size_px * ICON_GLYPH_FRAC, accent))
                .into_any_element()
        }
    }
}

/// How a card draws: the panel and sidebar list, or a popup toast.
#[derive(Clone, Debug, PartialEq)]
pub struct CardStyle {
    /// Body lines before it clamps.
    pub body_lines: usize,
    /// Size multiplier (toasts follow `notifications.scale`).
    pub scale: f32,
    pub show_actions: bool,
    pub show_app_name: bool,
    /// Bold / italic / links from `body-markup`.
    pub markup: bool,
    /// Privacy mode: the body stays hidden (toasts).
    pub hide_body: bool,
    /// Clicking the body invokes the sender's default action or opens its app.
    pub click_action: bool,
    /// The poster popup layout (toasts only).
    pub poster: bool,
    /// The poster list row layout (centre and sidebar; toasts use `poster`).
    pub poster_list: bool,
    /// The configured mono family, for the poster's eyebrows (toasts only).
    pub mono: SharedString,
}

impl CardStyle {
    /// The notification center and sidebar.
    pub fn list(cfg: &mandara_config::alerts::NotificationsConfig) -> Self {
        Self {
            body_lines: BODY_LINES_COMPACT,
            scale: 1.0,
            show_actions: true,
            show_app_name: false,
            markup: cfg.markup,
            hide_body: false,
            click_action: true,
            poster: false,
            poster_list: true,
            mono: SharedString::default(),
        }
    }

    /// Popup toasts: the poster layout, with the shell's mono family.
    pub fn toast(cfg: &mandara_config::alerts::NotificationsConfig, mono: SharedString) -> Self {
        Self {
            body_lines: if cfg.compact { BODY_LINES_TOAST_COMPACT } else { BODY_LINES_COMPACT },
            scale: cfg.scale.clamp(TOAST_SCALE.0, TOAST_SCALE.1),
            show_actions: cfg.show_actions,
            show_app_name: cfg.show_app_name,
            markup: cfg.markup,
            hide_body: cfg.privacy,
            click_action: cfg.click_action,
            poster: true,
            poster_list: false,
            mono,
        }
    }
}

/// The body with its markup spans as GPUI highlights; links are tinted and
/// underlined. Clicking the body opens the app or its advertised default
/// target, where the user can follow the link.
fn body_text(n: &Notification, accent: mandara_theme::Color, markup: bool) -> AnyElement {
    if !markup || n.markup.is_empty() {
        return crate::bidi::paragraph(n.body.clone());
    }
    let len = n.body.len();
    let highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = n
        .markup
        .iter()
        .filter(|s| s.start < s.end && s.end <= len && n.body.is_char_boundary(s.start) && n.body.is_char_boundary(s.end))
        .map(|s| {
            let mut style = HighlightStyle::default();
            if s.bold {
                style.font_weight = Some(FontWeight::BOLD);
            }
            if s.italic {
                style.font_style = Some(FontStyle::Italic);
            }
            if s.underline || s.link.is_some() {
                style.underline = Some(UnderlineStyle { thickness: px(1.0), color: None, wavy: false });
            }
            if s.link.is_some() {
                style.color = Some(accent.hsla());
            }
            (s.start..s.end, style)
        })
        .collect();
    crate::bidi::styled_paragraph(n.body.clone(), highlights)
}

/// One notification card (shared by the panel and the sidebar).
pub fn notification_card(n: &Notification, palette: &MandaraPalette, compact: bool) -> AnyElement {
    let cfg = mandara_config::alerts::NotificationsConfig::default();
    let mut style = CardStyle::list(&cfg);
    if !compact {
        style.body_lines = BODY_LINES_FULL;
    }
    notification_card_styled(n, palette, &style)
}

/// One notification card drawn with `style` (toasts use their settings).
pub fn notification_card_styled(n: &Notification, palette: &MandaraPalette, style: &CardStyle) -> AnyElement {
    if style.poster {
        return poster_card(n, palette, style);
    }
    poster_list_card(n, palette, style, false)
}

/// A bare filled shape painted into its box (the critical strip's flower).
pub(crate) fn shape_div(shape: mandara_core::shape::Shape, side: f32, fill: mandara_theme::Color) -> Div {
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

/// The poster popup's app seat: the real app icon when there is one (identity
/// is never replaced by a random shape); a shell glyph on its pastel arch
/// badge when there is not.
fn poster_icon(n: &Notification, size_px: f32, palette: &MandaraPalette) -> AnyElement {
    let path = n.icon.strip_prefix("file://").unwrap_or(&n.icon);
    match resolve_icon(path, &n.app_name) {
        Some(p) => img(thumbnail_source(p))
            .size(px(size_px))
            .flex_none()
            .rounded(px(crate::style::radius(size_px * ICON_RADIUS_FRAC)))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => {
            let glyph = crate::icons::ICON_NAMES.iter().find(|name| **name == path).copied().unwrap_or("bell");
            panel_fx::shape_badge(glyph, size_px, panel_fx::BADGE_APP, POSTER_BADGE_TURN, palette).into_any_element()
        }
    }
}

/// The popup as a poster: an eyebrow masthead over one emphasized title line,
/// tonal containment, separated pill actions — and, for a critical
/// notification only, the coral strip across the top. A toast gets one
/// second of attention and a stack of four must never shout, so there is no
/// giant word here; the strip is the one loud moment, reserved for critical.
fn poster_card(n: &Notification, palette: &MandaraPalette, style: &CardStyle) -> AnyElement {
    let id = n.id;
    let s = style.scale;
    let z = |v: f32| px(v * s);
    let critical = n.urgency == Urgency::Critical;
    let accent = readable(palette.primary, palette);
    let coral_ink = readable(palette.urgent_coral, palette);
    let strip_fill = mandara_theme::Color::oklch(POSTER_STRIP_FILL_L, POSTER_STRIP_CHROMA, palette.urgent_coral.hue());
    let strip_ink = mandara_theme::Color::oklch(POSTER_STRIP_INK_L, POSTER_STRIP_CHROMA, palette.urgent_coral.hue());
    let mut actions = div().row().flex_wrap().gap(z(ACTION_GAP_PX));
    let reply = n.can_reply();
    for (i, (key, label)) in n.actions.iter().filter(|(k, _)| k != "default" && k != mandara_services::notifications::INLINE_REPLY).take(MAX_ACTIONS).enumerate() {
        let key = key.clone();
        let action_id = ElementId::NamedChild(Arc::new(ElementId::from(("act", id))), SharedString::from(i.to_string()));
        // The one filled button per toast is a critical toast's first action
        // (dark coral); every other pill stays tonal in its own ink.
        let (fill, hover, ink) = if critical && i == 0 {
            (palette.urgent_coral, palette.urgent_coral.lighten(POSTER_HOVER_LIFT), coral_ink)
        } else if critical {
            (palette.urgent_coral.with_alpha(ACTION_FILL_ALPHA), palette.urgent_coral.with_alpha(ACTION_HOVER_ALPHA), coral_ink)
        } else {
            (accent.with_alpha(ACTION_FILL_ALPHA), accent.with_alpha(ACTION_HOVER_ALPHA), accent)
        };
        let el = div().id(action_id.clone()).px(z(ACTION_PAD_X_PX)).h(z(POSTER_ACTION_H_PX));
        let button_ink = crate::components::buttons::Ink { bg: Some(fill), hover, outline: None };
        let el = crate::components::buttons::designed(el, action_id, f32::from(z(POSTER_ACTION_H_PX)), false, button_ink, Some(palette), |el| el.rounded_full());
        actions = actions.child(
            el.flex()
                .items_center()
                .cursor_pointer()
                .text_color(ink.hsla())
                .text_size(z(ACTION_TEXT_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label.clone())
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    send(cx, NotificationCommand::Invoke { id, action: key.clone() })
                }),
        );
    }
    if reply {
        // Inline replies are typed in the notification center; the poster
        // keeps Reply outlined, as the classic card does.
        let reply_id = ElementId::from(("reply", id));
        let outline_ink = if critical { coral_ink } else { accent };
        let ink = crate::components::buttons::Ink {
            bg: None,
            hover: (if critical { palette.urgent_coral } else { accent }).with_alpha(ACTION_FILL_ALPHA),
            outline: Some(outline_ink.with_alpha(ACTION_HOVER_ALPHA)),
        };
        let el = div().id(reply_id.clone()).px(z(ACTION_PAD_X_PX)).h(z(POSTER_ACTION_H_PX));
        let el = crate::components::buttons::designed(el, reply_id, f32::from(z(POSTER_ACTION_H_PX)), false, ink, Some(palette), |el| el.rounded_full());
        actions = actions.child(
            el.flex()
                .items_center()
                .gap(z(TITLE_GAP_PX / 2.0))
                .cursor_pointer()
                .text_color(outline_ink.hsla())
                .text_size(z(ACTION_TEXT_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .child(t("Reply"))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    begin_reply(id, cx);
                }),
        );
    }
    let has_actions = style.show_actions && (reply || n.actions.iter().any(|(k, _)| k != "default"));
    let can_open = style.click_action && activation::available(n);
    let target = activation::Source::from(n);
    let show_body = !n.body.is_empty() && !style.hide_body;
    let mono = style.mono.clone();
    let eyebrow_ago = ago(n.timestamp);
    panel_fx::glass_card(palette)
        .rounded(z(POSTER_RADIUS_PX))
        .id(("notification", id))
        .relative()
        .flex()
        .flex_col()
        .when(can_open, |el| el.cursor_pointer())
        .on_click(move |_, _, cx| {
            if can_open {
                activation::open(target.clone(), cx);
            }
        })
        .when(critical, |el| {
            el.child(
                div()
                    .relative()
                    .overflow_hidden()
                    .bg(strip_fill.hsla())
                    .px(z(POSTER_STRIP_PAD_X_PX))
                    .py(z(POSTER_STRIP_PAD_Y_PX))
                    .row()
                    .items_center()
                    .justify_between()
                    .gap(z(TITLE_GAP_PX))
                    .child(
                        shape_div(
                            mandara_core::shape::Shape::Flower { petals: 8, depth: 0.35 },
                            POSTER_STRIP_SHAPE_PX * s,
                            strip_ink.with_alpha(POSTER_STRIP_SHAPE_ALPHA),
                        )
                        .absolute()
                        .right(z(-POSTER_STRIP_SHAPE_BLEED_PX))
                        .top(z(-POSTER_STRIP_SHAPE_BLEED_PX)),
                    )
                    .child(
                        div()
                            .row()
                            .items_center()
                            .gap(z(TITLE_GAP_PX / 2.0))
                            .child(icon("alert", SMALL_ICON_PX * s, strip_ink))
                            .child(
                                div()
                                    .font_family(style.mono.clone())
                                    .text_size(z(text::CAPTION))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(strip_ink.hsla())
                                    .child(t("Critical · needs attention").to_uppercase()),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_family(mono.clone())
                            .font_features(tabular_nums())
                            .text_size(z(text::CAPTION))
                            .font_weight(FontWeight::BOLD)
                            .text_color(strip_ink.hsla())
                            .child(ltr_isolate(&eyebrow_ago)),
                    ),
            )
        })
        .child(
            div()
                .p(z(POSTER_PAD_PX))
                .flex()
                .flex_col()
                .child(
                    div()
                        .row()
                        .items_start()
                        .gap(z(CARD_GAP_PX))
                        .child(poster_icon(n, POSTER_ICON_PX * s, palette))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .when(style.show_app_name && !n.app_name.is_empty(), |el| {
                                    el.child(
                                        div()
                                            .pt(z(POSTER_STRIP_PAD_Y_PX))
                                            .truncate()
                                            .font_family(style.mono.clone())
                                            .text_size(z(text::CAPTION))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(palette.on_surface_variant.hsla())
                                            .child(n.app_name.to_uppercase()),
                                    )
                                }),
                        )
                        .when(!critical, |el| {
                            el.child(
                                div()
                                    .flex_none()
                                    .pt(z(POSTER_STRIP_PAD_Y_PX))
                                    .font_family(style.mono.clone())
                                    .font_features(tabular_nums())
                                    .text_size(z(text::LABEL))
                                    .text_color(palette.on_surface_variant.hsla())
                                    .child(ltr_isolate(&ago(n.timestamp))),
                            )
                        })
                        .child(icon_button(
                            ("dismiss", id),
                            "close",
                            POSTER_DISMISS_PX * s,
                            palette.on_surface_variant,
                            Some(palette.surface_container_high),
                            move |_, cx| {
                                cx.stop_propagation();
                                send(cx, NotificationCommand::Dismiss(id));
                            },
                        )),
                )
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(z(TITLE_GAP_PX))
                        .mt(z(TITLE_GAP_PX))
                        .when(!n.read, |el| el.child(div().size(z(UNREAD_DOT_PX)).flex_none().rounded_full().bg(accent.hsla())))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .font_weight(FontWeight::BOLD)
                                .text_size(z(POSTER_TITLE_PX))
                                .text_color(palette.on_surface.hsla())
                                .child(n.summary.clone()),
                        )
                        .when(n.repeats > 0, |el| {
                            el.child(
                                div()
                                    .flex_none()
                                    .px(z(COUNT_PAD_X_PX))
                                    .rounded_full()
                                    .bg(palette.on_surface.with_alpha(COUNT_FILL_ALPHA).hsla())
                                    .text_size(z(COUNT_TEXT_PX))
                                    .font_features(tabular_nums())
                                    .child(ltr_isolate(&format!("×{}", n.repeats + 1))),
                            )
                        }),
                )
                .when(show_body, |el| {
                    el.child(
                        div()
                            .mt(z(TEXT_GAP_PX))
                            .text_size(z(text::BODY))
                            .line_height(z(POSTER_BODY_LINE_PX))
                            .text_color(palette.on_surface_variant.hsla())
                            .line_clamp(style.body_lines)
                            .child(body_text(n, accent, style.markup)),
                    )
                })
                .when(style.hide_body && !n.body.is_empty(), |el| {
                    el.child(
                        div()
                            .row()
                            .items_center()
                            .gap(z(TITLE_GAP_PX / 2.0))
                            .mt(z(TEXT_GAP_PX))
                            .child(icon("lock", SMALL_ICON_PX * s, palette.on_surface_variant))
                            .child(
                                div()
                                    .text_size(z(text::BODY_S))
                                    .text_color(palette.on_surface_variant.hsla())
                                    .child(t("Body hidden")),
                            ),
                    )
                })
                .when_some(n.progress, |el, pct| {
                    let v = f32::from(pct) / PERCENT;
                    let design = crate::style::progress_design();
                    let bar_fill = if critical { coral_ink } else { accent };
                    let bar: AnyElement = if design != crate::components::ProgressDesign::Classic {
                        div()
                            .child(crate::components::progress::bar_flow(
                                ("notif-progress", n.id as usize),
                                v,
                                f32::from(z(POSTER_PROGRESS_H_PX)),
                                bar_fill,
                                bar_fill,
                                palette.on_surface.with_alpha(COUNT_FILL_ALPHA),
                                design,
                                true,
                            ))
                            .into_any_element()
                    } else {
                        div()
                            .h(z(POSTER_PROGRESS_H_PX))
                            .rounded_full()
                            .bg(palette.on_surface.with_alpha(COUNT_FILL_ALPHA).hsla())
                            .child(div().h_full().w(gpui::relative(v)).rounded_full().bg(bar_fill.hsla()))
                            .into_any_element()
                    };
                    el.child(
                        div()
                            .mt(z(TEXT_GAP_PX))
                            .flex()
                            .flex_col()
                            .gap(z(TEXT_GAP_PX))
                            .child(
                                div()
                                    .flex()
                                    .justify_end()
                                    .child(
                                        div()
                                            .font_family(style.mono.clone())
                                            .font_features(tabular_nums())
                                            .text_size(z(text::LABEL))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(bar_fill.hsla())
                                            .child(ltr_isolate(&format!("{}%", pct))),
                                    ),
                            )
                            .child(div().w_full().child(bar)),
                    )
                })
                .when(has_actions, |el| el.child(div().pt(z(ACTIONS_TOP_PX)).child(actions))),
        )
        .into_any_element()
}

/// One shape per app kind for the list rows' fallback badges, rotated by
/// the app's own turn below.
const LIST_BADGE_FITS: [panel_fx::BadgeFit; 4] = [
    panel_fx::BADGE_APP,
    (mandara_core::shape::Shape::Cookie { lobes: 4, depth: 0.2 }, 0.52, 0.0),
    (mandara_core::shape::Shape::Squircle, 0.55, 0.0),
    (mandara_core::shape::Shape::Cookie { lobes: 12, depth: 0.3 }, 0.5, 0.0),
];

/// An app's stable badge turn: a small byte hash of its name, so the same
/// app keeps the same pastel turn on every surface without stored state.
fn app_turn(app: &str) -> u32 {
    let mut h: u32 = 0;
    for b in app.bytes() {
        h = h.wrapping_mul(31).wrapping_add(u32::from(b));
    }
    (h % 9) * 40
}

/// The list row's app seat: the real app icon when there is one (identity
/// is never replaced by a random shape); a shell glyph on the app's own
/// pastel shape badge when there is not.
fn list_badge(n: &Notification, side: f32, palette: &MandaraPalette) -> AnyElement {
    let path = n.icon.strip_prefix("file://").unwrap_or(&n.icon);
    match resolve_icon(path, &n.app_name) {
        Some(p) => img(thumbnail_source(p))
            .size(px(side))
            .flex_none()
            .rounded(px(crate::style::radius(side * ICON_RADIUS_FRAC)))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => {
            let glyph = crate::icons::ICON_NAMES.iter().find(|name| **name == path).copied().unwrap_or("bell");
            let turn = app_turn(&n.app_name);
            let fit = LIST_BADGE_FITS[(turn / 40) as usize % LIST_BADGE_FITS.len()];
            panel_fx::shape_badge(glyph, side, fit, turn, palette).into_any_element()
        }
    }
}

/// One notification as a separated pill row in the centre (or, tighter, in
/// the sidebar tab): the app's badge, one bold title line, the body, and
/// the age, unread dot and dismiss in a right column. The first action is
/// the row's one filled button (coral on a critical row).
fn poster_list_card(n: &Notification, palette: &MandaraPalette, style: &CardStyle, sidebar: bool) -> AnyElement {
    let id = n.id;
    let critical = n.urgency == Urgency::Critical;
    let accent = readable(palette.primary, palette);
    let coral_ink = readable(palette.urgent_coral, palette);
    let reply = n.can_reply();
    let sender: Vec<(String, String)> = n
        .actions
        .iter()
        .filter(|(k, _)| k != "default" && k != mandara_services::notifications::INLINE_REPLY)
        .take(MAX_ACTIONS)
        .cloned()
        .collect();
    let has_actions = style.show_actions && (reply || !sender.is_empty());
    // Reply first, then the sender's actions; the first pill is filled.
    let mut buttons: Vec<AnyElement> = Vec::new();
    let pill = |label: String, filled: bool, action_id: ElementId, on_click: Box<dyn Fn(&mut Window, &mut App)>| {
        let (fill, hover, ink) = if filled && critical {
            (palette.urgent_coral, palette.urgent_coral.lighten(POSTER_HOVER_LIFT), coral_ink)
        } else if filled {
            (palette.primary, palette.primary.lighten(POSTER_HOVER_LIFT), palette.on_primary)
        } else {
            (accent.with_alpha(ACTION_FILL_ALPHA), accent.with_alpha(ACTION_HOVER_ALPHA), accent)
        };
        let ink_spec = crate::components::buttons::Ink { bg: Some(fill), hover, outline: None };
        let el = div().id(action_id.clone()).px(px(ACTION_PAD_X_PX)).h(px(LIST_ACTION_H_PX));
        let el = crate::components::buttons::designed(el, action_id, LIST_ACTION_H_PX, false, ink_spec, Some(palette), |el| el.rounded_full());
        el.flex()
            .items_center()
            .cursor_pointer()
            .text_size(px(ACTION_TEXT_PX))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(ink.hsla())
            .child(label)
            .on_click(move |_, window, cx| on_click(window, cx))
            .into_any_element()
    };
    if reply {
        let on_reply = move |_: &mut Window, cx: &mut App| begin_reply(id, cx);
        buttons.push(pill(t("Reply").to_string(), true, ElementId::from(("reply", id)), Box::new(on_reply)));
    }
    for (i, (key, label)) in sender.into_iter().enumerate() {
        let filled = !reply && i == 0;
        let action_id = ElementId::NamedChild(Arc::new(ElementId::from(("act", id))), SharedString::from(i.to_string()));
        let invoke = move |_: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            send(cx, NotificationCommand::Invoke { id, action: key.clone() });
        };
        buttons.push(pill(label, filled, action_id, Box::new(invoke)));
    }
    let can_open = style.click_action && activation::available(n);
    let target = activation::Source::from(n);
    let show_body = !n.body.is_empty() && !style.hide_body;
    let badge_side = if sidebar { LIST_BADGE_SIDEBAR_PX } else { LIST_BADGE_PX };
    let pad_y = if sidebar { LIST_ROW_PAD_Y_SIDEBAR_PX } else { LIST_ROW_PAD_Y_PX };
    div()
        .id(("notification", id))
        .relative()
        .rounded(px(crate::style::radius(LIST_ROW_RADIUS_PX)))
        .bg(palette.surface_container_low.hsla())
        .hover(move |s| s.bg(palette.surface_container.hsla()))
        .active(|s| s.rounded(px(crate::style::radius(tokens::MD))))
        .pt(px(pad_y))
        .pb(px(pad_y))
        .pl(px(LIST_ROW_PAD_L_PX))
        .pr(px(LIST_ROW_PAD_R_PX))
        .row()
        .items_start()
        .gap(px(tokens::MD))
        .when(can_open, |el| el.cursor_pointer())
        .on_click(move |_, _, cx| {
            if can_open {
                activation::open(target.clone(), cx);
            }
        })
        .child(list_badge(n, badge_side, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(TEXT_GAP_PX))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(TITLE_GAP_PX))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .font_weight(if n.read { FontWeight::SEMIBOLD } else { FontWeight::BOLD })
                                .text_size(px(if sidebar { text::BODY_S } else { text::BODY }))
                                .text_color(if n.read { palette.on_surface_variant } else { palette.on_surface }.hsla())
                                .child(n.summary.clone()),
                        )
                        .when(n.repeats > 0, |el| {
                            el.child(
                                div()
                                    .flex_none()
                                    .px(px(COUNT_PAD_X_PX))
                                    .h(px(COUNT_H_PX))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .bg(palette.on_surface.with_alpha(COUNT_FILL_ALPHA).hsla())
                                    .text_size(px(COUNT_TEXT_PX))
                                    .font_features(tabular_nums())
                                    .text_color(palette.on_surface_variant.hsla())
                                    .child(ltr_isolate(&format!("×{}", n.repeats + 1))),
                            )
                        })
                        .when(critical, |el| {
                            el.child(
                                div()
                                    .flex_none()
                                    .font_family(style.mono.clone())
                                    .font_features(tabular_nums())
                                    .text_size(px(text::CAPTION))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(readable(palette.urgent_coral, palette).hsla())
                                    .child(t("Critical").to_uppercase()),
                            )
                        }),
                )
                .when(show_body, |el| {
                    el.child(div().text_size(px(text::BODY_S)).line_height(px(BODY_LINE_PX)).text_color(palette.on_surface_variant.hsla()).line_clamp(style.body_lines).child(body_text(n, accent, style.markup)))
                })
                .when_some(n.progress, |el, pct| {
                    let v = f32::from(pct) / PERCENT;
                    let design = crate::style::progress_design();
                    if design != crate::components::ProgressDesign::Classic {
                        return el.child(div().mt(px(TEXT_GAP_PX)).w_full().child(crate::components::progress::bar_flow(("notif-progress", n.id as usize), v, PROGRESS_H_PX, accent, accent, palette.on_surface.with_alpha(COUNT_FILL_ALPHA), design, true)));
                    }
                    el.child(
                        div()
                            .mt(px(TEXT_GAP_PX))
                            .w_full()
                            .h(px(PROGRESS_H_PX))
                            .rounded_full()
                            .bg(palette.on_surface.with_alpha(COUNT_FILL_ALPHA).hsla())
                            .child(div().h_full().w(gpui::relative(v)).rounded_full().bg(accent.hsla())),
                    )
                })
                .when(has_actions, |el| {
                    el.child(
                        div()
                            .pt(px(ACTIONS_TOP_PX))
                            .child(div().row().flex_wrap().gap(px(ACTION_GAP_PX)).children(buttons)),
                    )
                }),
        )
        .child(
            div()
                .w(px(LIST_RIGHT_W_PX))
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(ACTION_GAP_PX))
                .child(
                    div()
                        .font_family(style.mono.clone())
                        .font_features(tabular_nums())
                        .text_size(px(text::CAPTION))
                        .text_color(palette.on_surface_variant.hsla())
                        .child(ltr_isolate(&ago(n.timestamp))),
                )
                .child(
                    div()
                        .h(px(UNREAD_DOT_PX))
                        .flex()
                        .items_center()
                        .when(!n.read, |el| el.child(div().size(px(UNREAD_DOT_PX)).rounded_full().bg(accent.hsla()))),
                )
                .child(icon_button(("dismiss", id), "close", DISMISS_PX, palette.on_surface_variant, Some(palette.surface_container_high), move |_, cx| {
                    cx.stop_propagation();
                    send(cx, NotificationCommand::Dismiss(id));
                })),
        )
        .into_any_element()
}

/// Rough rendered height of a poster list row (for sizing the panel).
fn card_height(n: &Notification) -> f32 {
    /// A body takes at least one and at most the compact clamp of lines.
    const BODY_LINES: (f32, f32) = (1.0, BODY_LINES_COMPACT as f32);
    let body = if n.body.is_empty() {
        0.0
    } else {
        EST_BODY_GAP_H + BODY_LINE_PX * (n.body.chars().count() as f32 / EST_CHARS_PER_LINE).ceil().clamp(BODY_LINES.0, BODY_LINES.1)
    };
    let actions = if n.can_reply() || n.actions.iter().any(|(k, _)| k != "default") {
        ACTIONS_TOP_PX + LIST_ACTION_H_PX
    } else {
        0.0
    };
    let progress = if n.progress.is_some() { TEXT_GAP_PX + PROGRESS_H_PX } else { 0.0 };
    // Vertical padding plus the taller of the title stack and the right
    // column (age, dot, dismiss), which sets every short row's height.
    let main = EST_TITLE_H + body + progress + actions;
    (LIST_ROW_PAD_Y_PX * 2.0 + main.max(LIST_RIGHT_H_PX)).max(EST_MIN_CARD_H)
}

/// One app group's eyebrow over its separated rows: the app's name in mono
/// caps, how many it has, and Clear for the whole group.
fn group_eyebrow(gi: usize, app: &str, count: usize, palette: &MandaraPalette, mono: &SharedString) -> impl IntoElement {
    let app_clear = app.to_string();
    let accent = readable(palette.primary, palette);
    div()
        .h(px(LIST_GROUP_HEAD_H_PX))
        .row()
        .items_center()
        .gap(px(GROUP_HEAD_GAP_PX))
        .px(px(GROUP_HEAD_PAD_X_PX))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .font_family(mono.clone())
                .font_features(tabular_nums())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(if app.is_empty() {
                    t("System").to_uppercase()
                } else {
                    app.to_uppercase()
                }),
        )
        .child(
            div()
                .h(px(COUNT_H_PX))
                .px(px(COUNT_PAD_X_PX))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .bg(palette.on_surface.with_alpha(COUNT_FILL_ALPHA).hsla())
                .text_size(px(COUNT_TEXT_PX))
                .font_features(tabular_nums())
                .text_color(palette.on_surface_variant.hsla())
                .child(ltr_isolate(&count.to_string())),
        )
        .child(
            div()
                .id(("clear-app", gi))
                .px(px(CLEAR_PAD_X_PX))
                .h(px(LINK_H_PX))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .text_color(accent.hsla())
                .hover(move |s| s.bg(accent.with_alpha(LINK_HOVER_ALPHA).hsla()))
                .child(t("Clear"))
                .on_click(move |_, _, cx| send(cx, NotificationCommand::DismissApp(app_clear.clone()))),
        )
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in `ink`.
fn seat(icon_name: &'static str, side: f32, fill: mandara_theme::Color, ink: mandara_theme::Color) -> gpui::Div {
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

/// Which moment the strip carries: the newest arrival, the time quiet
/// ends, or the reason quiet holds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum StripKind {
    Newest,
    QuietUntil,
    QuietReason,
}

/// The strip's facts: one item (or the quiet state) spotlit, the side
/// figure that belongs with it. Every fact here appears nowhere else in
/// the panel; the hero row below repeats the item, as posters do.
#[derive(Clone, Debug, PartialEq)]
struct StripFacts {
    kind: StripKind,
    bad: bool,
    eyebrow: String,
    big: String,
    pill: String,
    side_label: String,
    side_big: String,
    side_sub: Option<String>,
}

/// The centre panel's chrome facts: the giant word, its sub-row and the
/// strip, each fact in exactly one seat.
#[derive(Clone, Debug, PartialEq)]
struct PosterFacts {
    giant_left: String,
    giant_right: String,
    giant_quiet: bool,
    fig_apps: String,
    subrow_sentence: String,
    tick_coral: bool,
    strip: Option<StripFacts>,
}

/// What the strip's dark pill offers on the newest arrival: a reply when
/// one is possible, else its first action, its progress, else its app.
fn newest_pill(n: &Notification) -> String {
    if n.can_reply() {
        return t("Reply available").to_string();
    }
    if let Some((_, label)) = n.actions.iter().find(|(k, _)| k != "default" && k != mandara_services::notifications::INLINE_REPLY) {
        return label.clone();
    }
    if let Some(pct) = n.progress {
        return format!("{pct}%");
    }
    if n.app_name.is_empty() {
        t("System").to_string()
    } else {
        n.app_name.clone()
    }
}

/// The strip retargets (and springs) when its subject changes: the newest
/// arrival, or the quiet state it swaps to.
fn strip_key(state: &NotificationsState) -> String {
    format!(
        "{}|{}|{}|{:?}",
        state.items.first().map_or(0, |n| n.id),
        if state.quiet() { "q" } else { "" },
        state.dnd_until.unwrap_or(0),
        state.auto_dnd.first()
    )
}

fn poster_facts(state: &NotificationsState) -> PosterFacts {
    let total = state.items.len();
    let unread = state.unread();
    let mut apps: Vec<&str> = Vec::new();
    for n in &state.items {
        if !apps.contains(&n.app_name.as_str()) {
            apps.push(&n.app_name);
        }
    }
    // Kept criticals, not unread ones: opening the panel marks all read,
    // so an unread figure here would always fall to zero under the reader.
    let critical_kept = state.items.iter().filter(|n| n.urgency == Urgency::Critical).count();
    let fig_apps = tf("{count} apps", &[("count", &format!("{:02}", apps.len()))]);
    let newest = state.items.first();
    let snippet = newest
        .and_then(|n| n.body.lines().next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    // An empty body leaves the unread count as the sub-row's only sentence.
    let snippet_or_unread = snippet.clone().unwrap_or_else(|| tf("{n} unread", &[("n", &unread)]));
    let kept_sub = tf("{count} kept", &[("count", &total)]);
    if state.quiet() {
        if let Some(until) = state.dnd_until {
            let time = Local.timestamp_opt(until, 0).single().map(|d| d.format("%H:%M").to_string()).unwrap_or_default();
            let pill = state.auto_dnd.first().map(|r| auto_reason(*r)).unwrap_or_else(|| t("Do not disturb").to_string());
            let strip = StripFacts {
                kind: StripKind::QuietUntil,
                bad: false,
                eyebrow: t("Quiet until").to_string(),
                big: time,
                pill,
                side_label: t("Critical").to_string(),
                side_big: critical_kept.to_string(),
                side_sub: Some(kept_sub),
            };
            return PosterFacts {
                giant_left: t("Quiet").to_string(),
                giant_right: t("on").to_string(),
                giant_quiet: true,
                fig_apps,
                subrow_sentence: t("Do not disturb is on").to_string(),
                tick_coral: critical_kept > 0,
                strip: Some(strip),
            };
        }
        let big = state.auto_dnd.first().map(|r| auto_reason(*r)).unwrap_or_else(|| t("Do not disturb").to_string());
        let strip = StripFacts {
            kind: StripKind::QuietReason,
            bad: false,
            eyebrow: t("Quiet now").to_string(),
            big,
            pill: t("Held silent").to_string(),
            side_label: t("Critical").to_string(),
            side_big: critical_kept.to_string(),
            side_sub: Some(kept_sub),
        };
        let sentence = if newest.is_some() {
            snippet_or_unread
        } else {
            t("Do not disturb is on").to_string()
        };
        return PosterFacts {
            giant_left: t("Quiet").to_string(),
            giant_right: t("on").to_string(),
            giant_quiet: true,
            fig_apps,
            subrow_sentence: sentence,
            tick_coral: critical_kept > 0,
            strip: Some(strip),
        };
    }
    let Some(n) = newest else {
        return PosterFacts {
            giant_left: t("All caught").to_string(),
            giant_right: t("Done").to_string(),
            giant_quiet: false,
            fig_apps,
            subrow_sentence: t("You're all caught up").to_string(),
            tick_coral: false,
            strip: None,
        };
    };
    let app_display = if n.app_name.is_empty() {
        t("System").to_string()
    } else {
        n.app_name.clone()
    };
    let pill = newest_pill(n);
    let side_sub = (pill != app_display).then_some(app_display);
    let strip = StripFacts {
        kind: StripKind::Newest,
        bad: n.urgency == Urgency::Critical,
        eyebrow: tf("Newest · {ago}", &[("ago", &ago(n.timestamp))]),
        big: n.summary.clone(),
        pill,
        side_label: t("Critical").to_string(),
        side_big: critical_kept.to_string(),
        side_sub,
    };
    PosterFacts {
        giant_left: t("Kept").to_string(),
        giant_right: total.to_string(),
        giant_quiet: false,
        fig_apps,
        subrow_sentence: snippet_or_unread,
        tick_coral: critical_kept > 0,
        strip: Some(strip),
    }
}

/// The pastel tick under the giant word.
fn tick(color: mandara_theme::Color) -> Div {
    div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(color.hsla())
}

/// The eyebrow row over the giant word: its label at the left, the
/// figure at the right.
fn eyebrow_row(label: &str, fig: &str, mono: &SharedString, palette: &MandaraPalette) -> Div {
    div()
        .h(px(EYEBROW_H_PX))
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
        .child(
            div()
                .flex_none()
                .font_family(mono.clone())
                .font_features(tabular_nums())
                .text_size(px(text::CAPTION))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface.hsla())
                .child(ltr_isolate(&fig.to_uppercase())),
        )
}

/// The giant word: the kept total (or the quiet / caught-up word) sized
/// to the panel, with its sub-row. Returns the element and its height.
fn giant_block(facts: &PosterFacts, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let chars = facts.giant_left.chars().count() + facts.giant_right.chars().count() + 4;
    let inner_w = PANEL_W - PAD * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let giant_h = size_px * GIANT_LEADING;
    let accent = readable(palette.primary, palette);
    let tick_color = if facts.tick_coral {
        readable(palette.urgent_coral, palette)
    } else if facts.giant_quiet {
        palette.on_surface_variant
    } else {
        accent
    };
    let right_color = if facts.giant_quiet { palette.on_surface_variant } else { accent };
    let el = div()
        .flex()
        .flex_col()
        .child(eyebrow_row(t("Inbox"), &facts.fig_apps, mono, palette))
        .child(
            div()
                .mt(px(GIANT_EYEBROW_GAP_PX))
                .h(px(giant_h))
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .font_family(UNBOUNDED)
                .text_size(px(size_px))
                .line_height(px(giant_h))
                .font_weight(FontWeight::BLACK)
                .child(div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(facts.giant_left.clone()))
                .child(div().flex_none().text_color(accent.hsla()).child("→"))
                .child(div().flex_none().whitespace_nowrap().text_color(right_color.hsla()).child(ltr_isolate(&facts.giant_right))),
        )
        .child(
            div()
                .mt(px(SUBROW_GAP_PX))
                .h(px(SUBROW_H_PX))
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
                        .child(tick(tick_color))
                        .child(div().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(facts.subrow_sentence.clone())),
                ),
        );
    let hgt = EYEBROW_H_PX + GIANT_EYEBROW_GAP_PX + giant_h + SUBROW_GAP_PX + SUBROW_H_PX;
    (el.into_any_element(), hgt)
}

/// Cubic ease-out over `t` in 0..=1 (the strip's retarget spring).
fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// The strip's statement pill: contrasting fill, one line.
fn strip_pill_centre(text: String, fill: mandara_theme::Color, ink: mandara_theme::Color) -> Div {
    div()
        .h(px(STRIP_PILL_H_PX))
        .flex_none()
        .rounded_full()
        .bg(fill.hsla())
        .px(px(STRIP_PILL_PAD_X_PX))
        .flex()
        .items_center()
        .child(
            div()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(STRIP_PILL_TEXT_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink.hsla())
                .child(text),
        )
}

/// The primary strip: the newest arrival (or the quiet state) spotlit,
/// its offer in the dark pill, the unread count at the right, over the
/// primary fill (coral pastel when the newest is critical) with the
/// sunny shape bleeding off the top-right corner clear of the figure.
/// Returns the element and its estimated height; a long big word drops
/// the pill under it at full width instead of squeezing either.
fn strip_el(facts: &StripFacts, palette: &MandaraPalette, mono: &SharedString) -> (AnyElement, f32) {
    let hue = palette.urgent_coral.hue();
    let (fill, ink, pill_fill, pill_ink) = if facts.bad {
        (
            mandara_theme::Color::oklch(POSTER_STRIP_FILL_L, POSTER_STRIP_CHROMA, hue),
            mandara_theme::Color::oklch(POSTER_STRIP_INK_L, 0.05, hue),
            mandara_theme::Color::oklch(STRIP_BAD_PILL_L, POSTER_STRIP_CHROMA, hue),
            mandara_theme::Color::oklch(STRIP_BAD_PILL_INK_L, 0.04, hue),
        )
    } else {
        (palette.primary, palette.on_primary, palette.on_primary, palette.primary)
    };
    let tint = ink.with_alpha(STRIP_TINT_ALPHA);
    let (big_px, row_h, nowrap) = match facts.kind {
        StripKind::QuietUntil => (STRIP_BIG_TIME_PX, STRIP_BIG_TIME_ROW_H_PX, true),
        StripKind::QuietReason => (STRIP_BIG_REASON_PX, STRIP_BIG_REASON_ROW_H_PX, false),
        StripKind::Newest => (STRIP_BIG_TEXT_PX, STRIP_BIG_TEXT_ROW_H_PX, false),
    };
    let inner_w = PANEL_W - PAD * 2.0 - STRIP_PAD_PX * 2.0 - STRIP_SIDE_EST_W_PX - tokens::MD;
    let big_w = facts.big.chars().count() as f32 * big_px * STRIP_BIG_CHAR_W;
    let pill_w = facts.pill.chars().count() as f32 * STRIP_PILL_TEXT_PX * STRIP_PILL_CHAR_W + STRIP_PILL_PAD_X_PX * 2.0;
    let beside = big_w + pill_w + tokens::MD <= inner_w;
    let avail = if beside { inner_w - pill_w - tokens::MD } else { inner_w }.max(1.0);
    let lines = if nowrap { 1.0 } else { (big_w / avail).ceil().clamp(1.0, 3.0) };
    let main_h = STRIP_EYEBROW_H_PX + tokens::XS + lines * row_h + if beside { 0.0 } else { STRIP_PILL_GAP_PX + STRIP_PILL_H_PX };
    let side_h = STRIP_EYEBROW_H_PX + tokens::XS + STRIP_SIDE_BIG_PX + facts.side_sub.as_ref().map_or(0.0, |_| tokens::XS + STRIP_SIDE_SUB_PX);
    let est_h = STRIP_PAD_PX * 2.0 + main_h.max(side_h);
    let make_pill = || strip_pill_centre(facts.pill.clone(), pill_fill, pill_ink);
    let big_el = div()
        .font_family(UNBOUNDED)
        .text_size(px(big_px))
        .line_height(px(row_h))
        .font_weight(FontWeight::BLACK)
        .text_color(ink.hsla())
        .when(nowrap, |el| el.flex_none().whitespace_nowrap().font_features(tabular_nums()).child(ltr_isolate(&facts.big)))
        .when(!nowrap, |el| el.flex_1().min_w(px(0.0)).child(facts.big.clone()));
    let mut main_children: Vec<AnyElement> = vec![
        div()
            .h(px(STRIP_EYEBROW_H_PX))
            .flex_none()
            .font_family(mono.clone())
            .text_size(px(text::CAPTION))
            .font_weight(FontWeight::BOLD)
            .text_color(tint.hsla())
            .whitespace_nowrap()
            .truncate()
            .child(facts.eyebrow.to_uppercase())
            .into_any_element(),
        div()
            .mt(px(tokens::XS))
            .flex_none()
            .row()
            .items_center()
            .gap(px(tokens::MD))
            .child(big_el)
            .when(beside, |el| el.child(make_pill()))
            .into_any_element(),
    ];
    if !beside {
        main_children.push(
            div()
                .mt(px(STRIP_PILL_GAP_PX))
                .h(px(STRIP_PILL_H_PX))
                .flex_none()
                .row()
                .items_center()
                .child(div().flex_1().min_w(px(0.0)).flex().child(make_pill()))
                .into_any_element(),
        );
    }
    let main = div().flex_1().min_w(px(0.0)).flex().flex_col().children(main_children);
    let side = div()
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .child(
            div()
                .h(px(STRIP_EYEBROW_H_PX))
                .flex_none()
                .font_family(mono.clone())
                .text_size(px(STRIP_SIDE_SUB_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(tint.hsla())
                .whitespace_nowrap()
                .child(facts.side_label.to_uppercase()),
        )
        .child(
            div()
                .mt(px(tokens::XS))
                .flex_none()
                .font_family(UNBOUNDED)
                .text_size(px(STRIP_SIDE_BIG_PX))
                .line_height(px(STRIP_SIDE_BIG_PX))
                .font_weight(FontWeight::BLACK)
                .text_color(ink.hsla())
                .child(ltr_isolate(&facts.side_big)),
        )
        .when_some(facts.side_sub.clone(), |el, sub| {
            el.child(
                div()
                    .mt(px(tokens::XS))
                    .flex_none()
                    .font_family(mono.clone())
                    .text_size(px(STRIP_SIDE_SUB_PX))
                    .font_weight(FontWeight::BOLD)
                    .text_color(tint.hsla())
                    .whitespace_nowrap()
                    .child(sub.to_uppercase()),
            )
        });
    let el = div()
        .relative()
        .overflow_hidden()
        .flex_none()
        .rounded(px(crate::style::radius(STRIP_RADIUS_PX)))
        .bg(fill.hsla())
        .child(
            shape_div(mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                .absolute()
                .right(px(-STRIP_SUNNY_BLEED_PX))
                .top(px(-STRIP_SUNNY_BLEED_PX)),
        )
        .child(div().relative().p(px(STRIP_PAD_PX)).row().items_start().gap(px(tokens::MD)).child(main).child(side));
    (el.into_any_element(), est_h)
}

/// The poster panel's header: the arch bell badge (the moon, muted, while
/// quiet), the mono eyebrow and the one sorting sub-line.
fn poster_header(quiet: bool, palette: &MandaraPalette, mono: &SharedString) -> Div {
    let badge: AnyElement = if quiet {
        div()
            .size(px(POSTER_HEADER_H_PX))
            .flex_none()
            .rounded(px(crate::style::radius(tokens::MD)))
            .bg(palette.surface_container_high.hsla())
            .flex()
            .items_center()
            .justify_center()
            .child(icon("moon", POSTER_HEADER_H_PX * 0.5, palette.on_surface_variant))
            .into_any_element()
    } else {
        panel_fx::shape_badge("bell", POSTER_HEADER_H_PX, panel_fx::BADGE_APP, POSTER_BADGE_TURN, palette).into_any_element()
    };
    div()
        .h(px(POSTER_HEADER_H_PX))
        .flex_none()
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(badge)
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
                        .child(t("Notifications").to_uppercase()),
                )
                .child(
                    div()
                        .text_size(px(text::BODY_S))
                        .text_color(palette.on_surface_variant.hsla())
                        .truncate()
                        .child(t("Newest first, grouped by app")),
                ),
        )
}

/// The "another daemon" note: the warning seat and the exact sentence,
/// as a pill in the poster panel and the older block in the sidebar.
fn daemon_banner(palette: &MandaraPalette, poster: bool, radius: f32) -> (AnyElement, f32) {
    let (hgt, rad, pad_x, pad_y) = if poster {
        (POSTER_BANNER_H_PX, tokens::LG, STRIP_PAD_PX, tokens::MD)
    } else {
        (BANNER_H, radius, BANNER_PAD_X_PX, BANNER_PAD_Y_PX)
    };
    let el = div()
        .flex_none()
        .px(px(pad_x))
        .py(px(pad_y))
        .rounded(px(crate::style::radius(rad)))
        .bg(palette.warning_amber.with_alpha(BANNER_FILL_ALPHA).hsla())
        .row()
        .items_center()
        .gap(px(BANNER_GAP_PX))
        .child(
            div()
                .size(px(BANNER_SEAT_PX))
                .flex_none()
                .rounded(px(crate::style::radius(BANNER_SEAT_PX * SEAT_RADIUS_SHARE)))
                .bg(palette.warning_amber.with_alpha(BANNER_SEAT_ALPHA).hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(icon("bell", BANNER_ICON_PX, readable(palette.warning_amber, palette))),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(text::BODY_S))
                .text_color(palette.on_surface_variant.hsla())
                .child(crate::bidi::paragraph(t("Another notification daemon (e.g. mako) is running. Mandara takes over app notifications as soon as it exits."))),
        );
    (el.into_any_element(), hgt)
}

/// The sidebar card's supporting line: the quiet sentence while quiet,
/// else the unread or total count, as the centre has always said it.
fn sidebar_subtitle(state: &NotificationsState) -> SharedString {
    if state.dnd && let Some(until) = state.dnd_until {
        tf("Do not disturb until {time}", &[("time", &Local.timestamp_opt(until, 0).single().map(|d| d.format("%H:%M").to_string()).unwrap_or_default())]).into()
    } else if state.dnd {
        t("Do not disturb is on").into()
    } else if let Some(reason) = state.auto_dnd.first() {
        auto_reason(*reason).into()
    } else if state.items.is_empty() {
        t("You're all caught up").into()
    } else if state.unread() > 0 {
        tf("{n} unread", &[("n", &state.unread())]).into()
    } else {
        tf("{n} notifications", &[("n", &state.items.len())]).into()
    }
}

/// The panel's empty row: the bell badge with the nothing-new pair of
/// lines, in one separated pill.
fn empty_row(palette: &MandaraPalette) -> AnyElement {
    div()
        .flex_none()
        .rounded(px(crate::style::radius(LIST_ROW_RADIUS_PX)))
        .bg(palette.surface_container_low.hsla())
        .px(px(STRIP_PAD_PX))
        .py(px(tokens::MD))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(panel_fx::shape_badge("bell", EMPTY_BADGE_PX, panel_fx::BADGE_APP, POSTER_BADGE_TURN, palette))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::BOLD).text_size(px(POSTER_TITLE_PX)).text_color(palette.on_surface.hsla()).child(t("Nothing new")))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(t("Notifications from your apps land here"))),
        )
        .into_any_element()
}

/// A footer pill button, flex-centred: filled primary while its state
/// holds, tonal otherwise, corners tightening on press.
fn footer_pill(
    id: &'static str,
    icon_name: &'static str,
    label: String,
    filled: bool,
    palette: &MandaraPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    let fill = if filled { palette.primary } else { palette.surface_container_high };
    let ink = if filled { palette.on_primary } else { palette.on_surface };
    let hover_fill = fill.lighten(POSTER_HOVER_LIFT);
    div()
        .id(id)
        .h(px(FOOTER_PILL_H_PX))
        .px(px(tokens::LG))
        .flex_none()
        .rounded_full()
        .bg(fill.hsla())
        .hover(move |s| s.bg(hover_fill.hsla()))
        .active(|s| s.rounded(px(crate::style::radius(tokens::MD))))
        .row()
        .items_center()
        .justify_center()
        .gap(px(tokens::SM))
        .cursor_pointer()
        .text_size(px(FOOTER_PILL_TEXT_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.hsla())
        .child(icon(icon_name, FOOTER_ICON_PX, ink))
        .child(label)
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// The poster panel's footer: the swipe hint at the left, the
/// do-not-disturb toggle (filled while quiet) and clear-all at the right.
fn panel_footer(state: &NotificationsState, palette: &MandaraPalette, mono: &SharedString) -> AnyElement {
    let dnd = state.dnd;
    let quiet = state.quiet();
    let empty = state.items.is_empty();
    div()
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .font_family(mono.clone())
                .text_size(px(text::CAPTION))
                .text_color(palette.on_surface_variant.hsla())
                .truncate()
                .child(if empty { String::new() } else { t("Drag sideways to dismiss").to_string() }),
        )
        .child(
            div()
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(footer_pill("notif-dnd", "moon", t("Do not disturb").to_string(), quiet, palette, move |_, cx| {
                    send(cx, NotificationCommand::SetDnd(!dnd));
                }))
                .when(!empty, |el| {
                    el.child(footer_pill("notif-clear", "trash", t("Clear all").to_string(), false, palette, |_, cx| {
                        send(cx, NotificationCommand::DismissAll);
                    }))
                }),
        )
        .into_any_element()
}

/// Append one block to a centre column, keeping its height account in
/// step (one centre gap before every block after the first).
fn add_block(col: Div, h: &mut f32, el: AnyElement, bh: f32, p: Option<&PanelCx>, idx: usize) -> Div {
    if *h > 0.0 {
        *h += CENTRE_GAP_PX;
    }
    *h += bh;
    col.child(match p {
        Some(p) => reveal(p, idx, el),
        None => el,
    })
}

/// The header: the glyph seat in the panel's one strong tone, the title and
/// the supporting line, then the controls as pills.
fn panel_header(quiet: bool, subtitle: SharedString, palette: &MandaraPalette, controls: AnyElement) -> gpui::Div {
    let accent = readable(palette.primary, palette);
    div()
        .h(px(HEADER_H_PX))
        .row()
        .items_center()
        .gap(px(HEADER_GAP_PX))
        .child(seat(if quiet { "moon" } else { "bell" }, HEADER_SEAT_PX, palette.primary_container, accent))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(HEADER_TITLE_GAP_PX))
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(palette.on_surface.hsla()).child(t("Notifications")))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(subtitle)),
        )
        .child(controls)
}

/// The grouped list used by the panel and the sidebar card, showing at
/// most `limit` cards. The panel is the poster (header, giant, strip,
/// grouped pill rows); the sidebar keeps its compact header and takes
/// the same rows tighter. Returns the element, its estimated height
/// and whether more cards exist past the limit.
fn center(state: &NotificationsState, palette: &MandaraPalette, mono: &SharedString, p: Option<&PanelCx>, radius: f32, limit: usize, swipe: Option<&swipe::Frame>, strip_progress: f32) -> (AnyElement, f32, bool) {
    let is_panel = p.is_some();
    let mut style = CardStyle::list(&mandara_config::alerts::NotificationsConfig::default());
    style.mono = mono.clone();
    let mut col = div().flex().flex_col().gap(px(CENTRE_GAP_PX));
    let mut h = 0.0_f32;
    let mut idx = 0_usize;
    if is_panel {
        let facts = poster_facts(state);
        col = add_block(col, &mut h, poster_header(state.quiet(), palette, mono).into_any_element(), POSTER_HEADER_H_PX, p, idx);
        idx += 1;
        if !state.active {
            let (banner, bh) = daemon_banner(palette, true, radius);
            col = add_block(col, &mut h, banner, bh, p, idx);
            idx += 1;
        }
        let (giant_el, giant_h) = giant_block(&facts, palette, mono);
        col = add_block(col, &mut h, giant_el, giant_h, p, idx);
        idx += 1;
        if let Some(strip) = &facts.strip {
            let (strip_el, strip_h) = strip_el(strip, palette, mono);
            let strip_el = if strip_progress < 1.0 {
                div().relative().top(px((1.0 - strip_progress) * ANIM_OFFSET_PX)).opacity(ANIM_MIN_OPACITY + (1.0 - ANIM_MIN_OPACITY) * strip_progress).child(strip_el).into_any_element()
            } else {
                strip_el
            };
            col = add_block(col, &mut h, strip_el, strip_h, p, idx);
            idx += 1;
        }
        if state.items.is_empty() {
            col = add_block(col, &mut h, empty_row(palette), EMPTY_ROW_H_PX, p, idx);
            return (col.into_any_element(), h, false);
        }
    } else {
        let dnd = state.dnd;
        let quiet = state.quiet();
        let accent = readable(palette.primary, palette);
        let controls = div()
            .row()
            .items_center()
            .gap(px(CONTROLS_GAP_PX))
            .child(icon_button("notif-dnd", "moon", CLEAR_ALL_PX, if quiet { accent } else { palette.on_surface_variant }, Some(palette.surface_container_high), move |_, cx| {
                send(cx, NotificationCommand::SetDnd(!dnd))
            }))
            .when(!state.items.is_empty(), |el| {
                el.child(icon_button("notif-clear", "trash", CLEAR_ALL_PX, palette.on_surface_variant, Some(palette.surface_container_high), |_, cx| send(cx, NotificationCommand::DismissAll)))
            });
        col = add_block(col, &mut h, panel_header(quiet, sidebar_subtitle(state), palette, controls.into_any_element()).into_any_element(), HEADER_H_PX, p, idx);
        idx += 1;
        if !state.active {
            let (banner, bh) = daemon_banner(palette, false, radius);
            col = add_block(col, &mut h, banner, bh, p, idx);
            idx += 1;
        }
        if state.items.is_empty() {
            col = add_block(col, &mut h, empty_state("bell", t("Nothing new"), t("Notifications from your apps land here"), EMPTY_H, palette).into_any_element(), EMPTY_H, p, idx);
            return (col.into_any_element(), h, false);
        }
    }
    // Group by app, preserving newest-first order of first appearance.
    let mut groups: Vec<(&str, Vec<&Notification>)> = Vec::new();
    for n in &state.items {
        match groups.iter_mut().find(|(app, _)| *app == n.app_name) {
            Some((_, list)) => list.push(n),
            None => groups.push((&n.app_name, vec![n])),
        }
    }
    let mut budget = limit;
    let mut hidden = false;
    for (gi, (app, list)) in groups.into_iter().enumerate() {
        let take = list.len().min(MAX_PER_GROUP).min(budget);
        hidden |= take < list.len().min(MAX_PER_GROUP);
        if take == 0 {
            continue;
        }
        budget -= take;
        let shown = &list[..take];
        let rows_h: f32 = shown.iter().map(|n| card_height(n)).sum();
        let gaps_h = LIST_GAP_PX * (shown.len().saturating_sub(1) as f32);
        let group_h = LIST_GROUP_HEAD_H_PX + LIST_GAP_PX + rows_h + gaps_h;
        let mut group = div().flex().flex_col().gap(px(LIST_GAP_PX)).child(group_eyebrow(gi, app, list.len(), palette, mono));
        for n in shown {
            let card = poster_list_card(n, palette, &style, !is_panel);
            group = group.child(match swipe {
                Some(swipe) => swipe.card(n.id, card),
                None => card,
            });
        }
        col = add_block(col, &mut h, group.into_any_element(), group_h, p, idx);
        idx += 1;
    }
    (col.into_any_element(), h, hidden)
}

/// The "Show more" row under a paged list: one tonal pill the width of the
/// list.
fn show_more(shown: Rc<Cell<usize>>, palette: &MandaraPalette) -> AnyElement {
    let accent = readable(palette.primary, palette);
    div()
        .h(px(MORE_H))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .id("notif-more")
                .w_full()
                .h(px(MORE_H - tokens::XS))
                .rounded_full()
                .row()
                .items_center()
                .justify_center()
                .gap(px(tokens::XS))
                .cursor_pointer()
                .bg(palette.surface_container_high.hsla())
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.on_surface.hsla())
                .hover(move |s| s.bg(accent.with_alpha(LINK_HOVER_ALPHA).hsla()))
                .child(t("Show more"))
                .child(icon("chevron-down", SMALL_ICON_PX, palette.on_surface_variant))
                .on_click(move |_, window, _| {
                    shown.set(shown.get() + PAGE_SIZE);
                    window.refresh();
                }),
        )
        .into_any_element()
}

/// Why do not disturb switched itself on, for the panel subtitle.
fn auto_reason(reason: AutoDnd) -> String {
    match reason {
        AutoDnd::ScreenShare => t("Quiet while your screen is shared").to_string(),
        AutoDnd::Fullscreen => t("Quiet while a fullscreen app is focused").to_string(),
        AutoDnd::QuietHours => t("Quiet hours").to_string(),
    }
}

thread_local! {
    /// The notification being replied to, its draft, and the field.
    static REPLY: RefCell<Option<Reply>> = const { RefCell::new(None) };
}

struct Reply {
    id: u32,
    draft: Rc<RefCell<String>>,
    field: Option<Entity<crate::text_field::TextField>>,
    focused: bool,
}

/// Starts an inline reply: opens the notification center with a composer.
pub fn begin_reply(id: u32, cx: &mut App) {
    REPLY.with(|r| *r.borrow_mut() = Some(Reply { id, draft: Rc::default(), field: None, focused: false }));
    crate::state::shell(cx).update(cx, |s, cx| s.set_panel(Some(ID.into()), cx));
}

fn end_reply() {
    REPLY.with(|r| *r.borrow_mut() = None);
}

fn send_reply(cx: &mut App) {
    let target = REPLY.with(|r| r.borrow().as_ref().map(|r| (r.id, r.draft.borrow().trim().to_string())));
    if let Some((id, text)) = target
        && !text.is_empty()
    {
        send(cx, NotificationCommand::Reply { id, text });
        end_reply();
    }
}

/// The inline-reply composer shown at the top of the notification center.
fn reply_composer(state: &NotificationsState, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let id = REPLY.with(|r| r.borrow().as_ref().map(|r| r.id))?;
    let Some(n) = state.items.iter().find(|n| n.id == id && n.can_reply()) else {
        end_reply();
        return None;
    };
    let (field, focus_now) = REPLY.with(|r| {
        let mut r = r.borrow_mut();
        let reply = r.as_mut()?;
        let draft = reply.draft.clone();
        let field = reply
            .field
            .get_or_insert_with(|| {
                cx.new(|cx| {
                    crate::text_field::TextField::new(String::new(), t("Write a reply…"), true, Rc::new(move |value, _, _| *draft.borrow_mut() = value), cx)
                })
            })
            .clone();
        let focus_now = !reply.focused;
        reply.focused = true;
        Some((field, focus_now))
    })?;
    if focus_now {
        field.update(cx, |f, cx| f.focus(window, cx));
    }
    let accent = readable(palette.primary, palette);
    Some(
        panel_fx::glass_card(palette)
            .id("notif-reply")
            .p(px(CARD_PAD_PX))
            .flex()
            .flex_col()
            .gap(px(tokens::SM))
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(tokens::SM))
                    .child(seat("message", REPLY_SEAT_PX, palette.surface_container_high, palette.on_surface_variant))
                    .child(div().flex_1().min_w(px(0.0)).text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).truncate().child(tf("Reply to {app}: {summary}", &[("app", &n.app_name), ("summary", &n.summary)]))),
            )
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(ACTION_GAP_PX))
                    .on_key_down(|ev: &gpui::KeyDownEvent, _, cx| {
                        if ev.keystroke.key == "enter" {
                            send_reply(cx);
                        } else if ev.keystroke.key == "escape" {
                            end_reply();
                        }
                    })
                    .child(div().flex_1().min_w(px(0.0)).child(field))
                    .child(pill_button("notif-reply-send", Some("arrow-up"), t("Send"), accent, palette, |_, cx| send_reply(cx)))
                    .child(icon_button("notif-reply-cancel", "close", DISMISS_PX, palette.on_surface_variant, Some(palette.surface_container_high), |_, _| end_reply())),
            )
            .into_any_element(),
    )
}

/// A duration such as `30m`, `2h`, `1h30m` or `90` (minutes).
fn parse_duration(s: &str) -> Option<i64> {
    let s = s.trim().to_lowercase();
    if let Ok(minutes) = s.parse::<i64>() {
        return (minutes > 0).then_some(minutes * SECS_PER_MIN);
    }
    let (mut total, mut num) = (0i64, String::new());
    for c in s.chars() {
        match c {
            '0'..='9' => num.push(c),
            'h' | 'm' | 's' | 'd' => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                total += n * match c {
                    'd' => SECS_PER_DAY,
                    'h' => SECS_PER_HOUR,
                    'm' => SECS_PER_MIN,
                    _ => 1,
                };
            }
            _ => return None,
        }
    }
    (num.is_empty() && total > 0).then_some(total)
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Notifications"), tk("Notification center with history and do-not-disturb"), Some(Zone::Right)), |window, cx, panel_cx| {
        // The bell and badge, or the latest notification's chip ([`bar`]).
        let latest = RefCell::new(bar::Latest::default());
        let bar = domain_view(Domains::NOTIFICATIONS, None, move |palette, _, cx| bar::render(&latest, palette, cx), window, cx);
        let p = panel_cx.clone();
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(INITIAL_PANEL_H))));
        let sc = size_cell.clone();
        let marked = Rc::new(Cell::new(false));
        // Cards shown in the panel; panel-only state, reset on close.
        let page = Rc::new(Cell::new(PAGE_SIZE));
        // The strip's subject springs once when it changes (a new arrival,
        // or quiet starting and ending), panel-only state.
        let strip_anim: Rc<RefCell<Option<(String, Instant)>>> = Rc::new(RefCell::new(None));
        let sa = strip_anim.clone();
        // The history's overlay scroll bar (per panel instance).
        let (scroll, scroll_bar) = (gpui::ScrollHandle::new(), crate::scrollbar::ScrollbarState::new());
        let swipe = swipe::Controller::new(cx);
        let observed = swipe.clone();
        let panel = domain_view_observing(Domains::NOTIFICATIONS,
            None,
            move |cx| Some(cx.observe(&observed, |_, _, cx| cx.notify())),
            move |palette, window, cx| {
                // Opening the panel marks everything read.
                let unread = hub(cx).read(cx).notifications.unread();
                if p.progress() > SEEN_PROGRESS && unread > 0 && !marked.get() {
                    marked.set(true);
                    send(cx, NotificationCommand::MarkAllRead);
                } else if p.progress() < CLOSED_PROGRESS {
                    marked.set(false);
                    page.set(PAGE_SIZE);
                }
                let hub = hub(cx);
                if p.progress() > 0.0
                    && let Some(delay) = relabel_delay(&hub.read(cx).notifications.items)
                {
                    redraw_in(delay, window, cx);
                }
                let r = PanelShape::of(cx).inner(PAD);
                if p.progress() < CLOSED_PROGRESS {
                    end_reply();
                    swipe.update(cx, |s, _| { s.clear(); });
                }
                let composer = reply_composer(&hub.read(cx).notifications.clone(), palette, window, cx);
                let alive = swipe.read(cx).id().is_none_or(|id| hub.read(cx).notifications.items.iter().any(|n| n.id == id));
                let frame = swipe::Controller::frame(&swipe, alive, window, cx);
                let mono = crate::fonts::fonts(cx).mono;
                let reduced = cx.reduce_motion() || crate::state::config(cx).read(cx).get().motion.reduced(mandara_core::spring::system_reduced_motion());
                let key = strip_key(&hub.read(cx).notifications);
                let changed = {
                    let mut a = sa.borrow_mut();
                    if a.as_ref().map(|(k, _)| k.as_str()) != Some(key.as_str()) {
                        *a = Some((key, Instant::now()));
                        true
                    } else {
                        false
                    }
                };
                if changed && !reduced {
                    let view = window.current_view();
                    cx.spawn(async move |cx| {
                        cx.background_executor().timer(STRIP_ANIM).await;
                        cx.update(|cx| cx.notify(view));
                    })
                    .detach();
                }
                let strip_progress = if reduced {
                    1.0
                } else {
                    match &*sa.borrow() {
                        Some((_, t)) => ease_out(t.elapsed().as_secs_f32() / STRIP_ANIM.as_secs_f32()),
                        None => 1.0,
                    }
                };
                // Borrow this frame's history instead of cloning it.
                let (body, h, more) = center(&hub.read(cx).notifications, palette, &mono, Some(&p), r, page.get(), Some(&frame), strip_progress);
                let h = if more { h + MORE_H } else { h } + CENTRE_GAP_PX + FOOTER_PILL_H_PX + if composer.is_some() { REPLY_H + tokens::MD } else { 0.0 };
                sc.set(size(px(PANEL_W), px((PAD * 2.0 + h).min(MAX_PANEL_H))));
                let list = div()
                    .id("notif-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .when_some(composer, |el, c| el.child(div().pb(px(tokens::MD)).child(c)))
                    .child(body)
                    .when(more, |el| el.child(show_more(page.clone(), palette)));
                // The footer pins under the scroll area, so the toggles
                // stay reachable however long the history grows.
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .p(px(PAD))
                    .child(div().flex_1().min_h(px(0.0)).child(crate::scrollbar::with_scrollbar(list, &scroll, &scroll_bar, palette).size_full()))
                    .child(div().pt(px(CENTRE_GAP_PX)).child(panel_footer(&hub.read(cx).notifications, palette, &mono)))
                    .children(frame.listeners())
                    .into_any_element()
            },
            window,
            cx,
        );
        let swipe = swipe::Controller::new(cx);
        let observed = swipe.clone();
        let sidebar = domain_view_observing(Domains::NOTIFICATIONS,
            None,
            move |cx| Some(cx.observe(&observed, |_, _, cx| cx.notify())),
            move |palette, window, cx| {
                let hub = hub(cx);
                // Only rendered while the sidebar shows: tick then, not on a timer.
                if let Some(delay) = relabel_delay(&hub.read(cx).notifications.items) {
                    redraw_in(delay, window, cx);
                }
                let alive = swipe.read(cx).id().is_none_or(|id| hub.read(cx).notifications.items.iter().any(|n| n.id == id));
                let frame = swipe::Controller::frame(&swipe, alive, window, cx);
                let mono = crate::fonts::fonts(cx).mono;
                card(palette).relative()
                    .child(center(&hub.read(cx).notifications, palette, &mono, None, SIDEBAR_RADIUS_PX, SIDEBAR_LIMIT, Some(&frame), 1.0).0)
                    .children(frame.listeners()).into_any_element()
            },
            window,
            cx,
        );
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: size_cell }),
            sidebar: Some(sidebar),
            on_click: None,
            on_secondary_click: Some(Rc::new(|_, cx| {
                let dnd = hub(cx).read(cx).notifications.dnd;
                send(cx, NotificationCommand::SetDnd(!dnd));
            })),
        }
    });
    // Cards decode app pictures into the shared thumbnail cache.
    r.sidebar_card(ID, mandara_plugins::CardRelease::shared(release_card));

    r.command(ID, CommandSpec::new("notifications list", tk("Notification history, newest first"), |_, cx| Ok(json(&hub(cx).read(cx).notifications.items))));
    r.command(
        ID,
        CommandSpec::new_output("notifications clear", tk("Clear all, or one app's notifications"), |a, cx| {
            match a.get(0) {
                Some(_) => request(cx, NotificationCommand::DismissApp(a.rest(0))),
                None => request(cx, NotificationCommand::DismissAll),
            }
        })
        .arg(ArgSpec::optional("app", ArgKind::String, tk("app name"))),
    );
    r.command(
        ID,
        CommandSpec::new_output("notifications dismiss", tk("Dismiss one notification by id"), |a, cx| request(cx, NotificationCommand::Dismiss(notification_id(a.int(0)?)?)))
            .arg(ArgSpec::required("id", ArgKind::Integer, tk("notification id"))),
    );
    r.command(
        ID,
        CommandSpec::new_output("notifications invoke", tk("Invoke a notification action"), |a, cx| {
            let action = a.get(1).unwrap_or("default").to_string();
            request(cx, NotificationCommand::Invoke { id: notification_id(a.int(0)?)?, action })
        })
        .arg(ArgSpec::required("id", ArgKind::Integer, tk("notification id")))
        .arg(ArgSpec::optional("action", ArgKind::String, tk("action key (default: \"default\")"))),
    );
    r.command(
        ID,
        CommandSpec::new_output("notifications dnd", tk("Do not disturb on / off / toggle, optionally for a while (30m, 2h, 1h30m)"), |a, cx| {
            let current = hub(cx).read(cx).notifications.dnd;
            let on = match a.str(0)? {
                "on" => true,
                "off" => false,
                _ => !current,
            };
            match a.get(1) {
                Some(d) if on => {
                    let secs = parse_duration(d).ok_or_else(|| tf("\"{value}\" isn't a duration like 30m, 2h or 1h30m", &[("value", &d)]))?;
                    request(cx, NotificationCommand::DndUntil(Local::now().timestamp() + secs))
                }
                _ => request(cx, NotificationCommand::SetDnd(on)),
            }
        })
        .arg(ArgSpec::required("state", ArgKind::Enum, tk("on / off / toggle")).choices(&["on", "off", "toggle"]))
        .arg(ArgSpec::optional("for", ArgKind::String, tk("how long, e.g. 45m or 2h")))
        .example("notifications dnd on 1h"),
    );
    r.command(
        ID,
        CommandSpec::new("notifications status", tk("Do not disturb state, server status and counts"), |_, cx| {
            let st = &hub(cx).read(cx).notifications;
            Ok(serde_json::json!({
                "serving": st.active,
                "dnd": st.dnd,
                "dnd_until": st.dnd_until,
                "auto_dnd": st.auto_dnd,
                "quiet": st.quiet(),
                "total": st.items.len(),
                "unread": st.unread(),
                "popups": st.items.iter().filter(|n| n.popup).count(),
            }))
        }),
    );
    r.command(
        ID,
        CommandSpec::new_output("notifications send", tk("Post a notification from the shell (--low / --critical for urgency)"), |a, cx| {
            let mut words: Vec<&str> = Vec::new();
            let mut urgency = Urgency::Normal;
            let mut i = 0;
            while let Some(w) = a.get(i) {
                match w {
                    "--low" => urgency = Urgency::Low,
                    "--critical" => urgency = Urgency::Critical,
                    other => words.push(other),
                }
                i += 1;
            }
            let summary = words.first().ok_or_else(|| t("A title is needed").to_string())?.to_string();
            let body = words[1..].join(" ");
            request(cx, NotificationCommand::PostUrgent { app: "Mandara".into(), icon: String::new(), summary, body, urgency })
        })
        .arg(ArgSpec::required("summary", ArgKind::String, tk("title")))
        .arg(ArgSpec::optional("body", ArgKind::String, tk("text")))
        .example("notifications send Hello \"from Mandara\"")
        .example("notifications send --critical Disk almost full"),
    );
    r.command(
        ID,
        CommandSpec::new_output("notifications reply", tk("Answer a notification that offers an inline reply"), |a, cx| {
            request(cx, NotificationCommand::Reply { id: notification_id(a.int(0)?)?, text: a.rest(1) })
        })
        .arg(ArgSpec::required("id", ArgKind::Integer, tk("notification id")))
        .arg(ArgSpec::required("text", ArgKind::String, tk("the reply"))),
    );
    r.command(
        ID,
        CommandSpec::new("notifications rules list", tk("Per-app notification rules, in order"), |_, cx| {
            Ok(json(&crate::state::config(cx).read(cx).get().notifications.rules))
        }),
    );
    r.command(
        ID,
        CommandSpec::new("notifications rules add", tk("Add a rule for an app: mute, silent, no-history, allow-dnd, low, critical"), |a, cx| {
            let effect = a.str(0)?.to_string();
            let app = a.rest(1);
            if app.trim().is_empty() {
                return Err(t("Name the app the rule is for").to_string());
            }
            let rule = rule_for(&effect, app.trim()).ok_or_else(|| tf("Unknown effect \"{effect}\"", &[("effect", &effect)]))?;
            crate::state::update_config(cx, |c| c.notifications.rules.push(rule));
            Ok(serde_json::json!({ "rules": crate::state::config(cx).read(cx).get().notifications.rules.len() }))
        })
        .arg(ArgSpec::required("effect", ArgKind::Enum, tk("what the rule does")).choices(RULE_EFFECTS))
        .arg(ArgSpec::required("app", ArgKind::String, tk("app name (a regular expression)")))
        .example("notifications rules add silent Spotify"),
    );
    r.command(
        ID,
        CommandSpec::new("notifications rules remove", tk("Remove a rule by its position (from 1)"), |a, cx| {
            let n = a.int(0)?;
            let len = crate::state::config(cx).read(cx).get().notifications.rules.len();
            let i = usize::try_from(n).ok().filter(|i| (1..=len).contains(i)).ok_or_else(|| tf("There is no rule {n}", &[("n", &n)]))? - 1;
            crate::state::update_config(cx, |c| {
                c.notifications.rules.remove(i);
            });
            Ok(serde_json::json!({ "rules": len - 1 }))
        })
        .arg(ArgSpec::required("position", ArgKind::Integer, tk("rule number from `notifications rules list`"))),
    );
}

/// Effects `notifications rules add` understands.
const RULE_EFFECTS: &[&str] = &["mute", "silent", "no-history", "allow-dnd", "no-sound", "low", "critical"];

fn rule_for(effect: &str, app: &str) -> Option<mandara_config::alerts::NotificationRule> {
    use mandara_config::alerts::{NotificationRule, UrgencyLevel};
    let base = NotificationRule::for_app(app);
    Some(match effect {
        "mute" => NotificationRule { block: true, ..base },
        "silent" => NotificationRule { popup: false, sound: false, ..base },
        "no-history" => NotificationRule { history: false, ..base },
        "allow-dnd" => NotificationRule { bypass_dnd: true, ..base },
        "no-sound" => NotificationRule { sound: false, ..base },
        "low" => NotificationRule { set_urgency: Some(UrgencyLevel::Low), ..base },
        "critical" => NotificationRule { set_urgency: Some(UrgencyLevel::Critical), ..base },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_labels_tick_at_their_granularity() {
        assert_eq!(next_label_change(0), Some(60));
        assert_eq!(next_label_change(59), Some(1));
        assert_eq!(next_label_change(61), Some(59));
        assert_eq!(next_label_change(3600), Some(3600));
        assert_eq!(next_label_change(3601 + 1800), Some(1799));
        assert_eq!(next_label_change(90_000), None);
        assert_eq!(next_label_change(-5), Some(60), "clock skew reads as now");
    }

    #[test]
    fn durations_and_rule_effects_parse() {
        assert_eq!(parse_duration("30m"), Some(1800));
        assert_eq!(parse_duration("1h30m"), Some(5400));
        assert_eq!(parse_duration("90"), Some(5400));
        assert_eq!(parse_duration("2d"), Some(172_800));
        assert_eq!(parse_duration("soon"), None);
        assert_eq!(parse_duration("0"), None);
        assert_eq!(parse_duration("5x"), None);
        for e in RULE_EFFECTS {
            assert!(rule_for(e, "app").is_some(), "{e}");
        }
        assert!(rule_for("mute", "x").unwrap().block);
    }

    #[test]
    fn toast_style_is_the_poster_and_lists_are_the_poster_row() {
        let cfg = mandara_config::alerts::NotificationsConfig::default();
        let toast = CardStyle::toast(&cfg, SharedString::from("JetBrains Mono"));
        assert!(toast.poster, "popups draw the poster card");
        assert!(!toast.poster_list);
        assert_eq!(toast.mono.as_ref(), "JetBrains Mono");
        let list = CardStyle::list(&cfg);
        assert!(!list.poster, "lists are not popups");
        assert!(list.poster_list, "the center and sidebar draw poster list rows");
    }

    fn note(id: u32, app: &str, summary: &str, body: &str, urgency: Urgency, read: bool) -> Notification {
        Notification {
            id,
            app_name: app.into(),
            summary: summary.into(),
            body: body.into(),
            urgency,
            read,
            timestamp: Local::now().timestamp(),
            ..Default::default()
        }
    }

    #[test]
    fn busy_facts_give_each_fact_one_seat() {
        let mut newest = note(2, "Mail", "Flight delayed", "Gate changed to B12.\nBoarding soon.", Urgency::Critical, false);
        newest.actions.push((mandara_services::notifications::INLINE_REPLY.to_string(), "Reply".into()));
        let state = NotificationsState {
            items: vec![newest, note(1, "Calendar", "Review moved", "Room 4.", Urgency::Normal, true)],
            active: true,
            ..Default::default()
        };
        let f = poster_facts(&state);
        assert_eq!((f.giant_left.as_str(), f.giant_right.as_str()), ("Kept", "2"));
        assert_eq!(f.fig_apps, "02 apps");
        assert_eq!(f.subrow_sentence, "Gate changed to B12.");
        assert!(f.tick_coral, "a kept critical turns the tick coral");
        let strip = f.strip.expect("busy has a strip");
        assert_eq!(strip.kind, StripKind::Newest);
        assert!(strip.bad, "a critical newest arrival wears the coral strip");
        assert_eq!(strip.eyebrow, "Newest · now");
        assert_eq!(strip.big, "Flight delayed");
        assert_eq!(strip.pill, "Reply available");
        assert_eq!(strip.side_label, "Critical");
        assert_eq!(strip.side_big, "1", "one kept critical (unread would clear on open)");
        assert_eq!(strip.side_sub.as_deref(), Some("Mail"));
    }

    #[test]
    fn dnd_until_facts_carry_the_time_only_in_the_strip() {
        let until = Local::now().timestamp() + 3600;
        let state = NotificationsState {
            items: vec![note(1, "Mail", "Flight delayed", "Gate B12.", Urgency::Normal, false)],
            active: true,
            dnd: true,
            dnd_until: Some(until),
            auto_dnd: vec![AutoDnd::QuietHours],
            ..Default::default()
        };
        let f = poster_facts(&state);
        assert_eq!((f.giant_left.as_str(), f.giant_right.as_str()), ("Quiet", "on"));
        assert_eq!(f.subrow_sentence, "Do not disturb is on", "no time repeated beside the strip");
        assert!(!f.tick_coral);
        let strip = f.strip.expect("quiet has a strip");
        assert_eq!(strip.kind, StripKind::QuietUntil);
        let expect_time = Local.timestamp_opt(until, 0).single().map(|d| d.format("%H:%M").to_string()).unwrap();
        assert_eq!(strip.big, expect_time);
        assert_eq!(strip.pill, "Quiet hours");
        assert_eq!(strip.side_label, "Critical");
        assert_eq!(strip.side_big, "0");
        assert_eq!(strip.side_sub.as_deref(), Some("1 kept"));
    }

    #[test]
    fn dnd_indefinite_facts_carry_the_reason_only_in_the_strip() {
        let state = NotificationsState {
            items: vec![note(1, "Mail", "Flight delayed", "Gate B12.", Urgency::Normal, false)],
            active: true,
            dnd: true,
            ..Default::default()
        };
        let f = poster_facts(&state);
        assert_eq!((f.giant_left.as_str(), f.giant_right.as_str()), ("Quiet", "on"));
        assert_eq!(f.subrow_sentence, "Gate B12.", "the sub-row keeps the newest body line");
        let strip = f.strip.expect("quiet has a strip");
        assert_eq!(strip.kind, StripKind::QuietReason);
        assert_eq!(strip.big, "Do not disturb");
        assert_eq!(strip.pill, "Held silent");
    }

    #[test]
    fn empty_facts_are_all_caught_up_without_a_strip() {
        let state = NotificationsState { active: true, ..Default::default() };
        let f = poster_facts(&state);
        assert_eq!((f.giant_left.as_str(), f.giant_right.as_str()), ("All caught", "Done"));
        assert_eq!(f.fig_apps, "00 apps");
        assert_eq!(f.subrow_sentence, "You're all caught up");
        assert!(f.strip.is_none());
    }

    #[test]
    fn the_strip_key_retargets_on_a_new_arrival_or_quiet() {
        let mut state = NotificationsState {
            items: vec![note(1, "Mail", "One", "", Urgency::Normal, false)],
            active: true,
            ..Default::default()
        };
        let first = strip_key(&state);
        state.items.insert(0, note(2, "Mail", "Two", "", Urgency::Normal, false));
        assert_ne!(strip_key(&state), first, "a newer arrival retargets the strip");
        state.dnd = true;
        assert_ne!(strip_key(&state), first, "quiet swaps the strip");
    }

    #[test]
    fn ids_are_range_checked() {
        assert_eq!(notification_id(7), Ok(7));
        assert!(notification_id(-1).is_err() && notification_id(i64::from(u32::MAX) + 1).is_err());
    }
}
