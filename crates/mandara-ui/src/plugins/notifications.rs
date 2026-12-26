//! Notification center: bell with unread count in the bar (or a chip with
//! the latest notification, [`bar`]); panel and
//! sidebar card listing notifications grouped by app (app icon, count,
//! per-app clear), glass notification cards with actions and dismiss, a
//! do-not-disturb pill and clear-all. Popups (toasts) are drawn by the
//! shell host from the same state with [`notification_card`].

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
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
/// Preview thumbs decode larger than icon thumbs: a 72px row preview
/// from a 128px decode reads soft, from 256px it stays sharp.
const PREVIEW_DECODE_PX: u32 = 256;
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
const PROGRESS_H_PX: f32 = 6.0;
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
pub(crate) const POSTER_RADIUS_PX: f32 = 20.0;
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

// Poster centre curtain: the triage pill row and separated pill rows.
// No giant word and no spotlight strip: the header sub-line carries the
// totals once, the pills their slice counts, and each row its own facts.
const CENTRE_GAP_PX: f32 = tokens::MD;
const POSTER_HEADER_H_PX: f32 = 36.0;
const POSTER_BANNER_H_PX: f32 = 60.0;
const TRIAGE_PILL_H_PX: f32 = 34.0;
const TRIAGE_PILL_TEXT_PX: f32 = 12.5;
const TRIAGE_CHIP_H_PX: f32 = 18.0;
const TRIAGE_CHIP_ALPHA: f32 = 0.18;
/// Separated pill rows in the centre and the sidebar tab.
const LIST_ROW_RADIUS_PX: f32 = 20.0;
const LIST_ROW_PAD_Y_PX: f32 = 11.0;
const LIST_ROW_PAD_Y_SIDEBAR_PX: f32 = 9.0;
const LIST_ROW_PAD_R_PX: f32 = 14.0;
const LIST_ROW_PAD_L_PX: f32 = 10.0;
const LIST_BADGE_PX: f32 = 38.0;
const LIST_BADGE_SIDEBAR_PX: f32 = 34.0;
/// An image notification's preview thumb, in place of the badge.
const PREVIEW_PX: f32 = 72.0;
const PREVIEW_SIDEBAR_PX: f32 = 52.0;
const LIST_ACTION_H_PX: f32 = 30.0;
const LIST_RIGHT_W_PX: f32 = 64.0;
/// The right column's height: the age-and-dismiss row, its gap and the
/// dot row — it, not the title stack, sets a short row.
const LIST_RIGHT_H_PX: f32 = 26.0 + 6.0 + 7.0;
const LIST_GROUP_HEAD_H_PX: f32 = 26.0;
const LIST_GAP_PX: f32 = tokens::SM;
const FOOTER_PILL_H_PX: f32 = 38.0;
const FOOTER_PILL_TEXT_PX: f32 = 13.0;
const FOOTER_ICON_PX: f32 = 14.0;
/// The empty inbox's giant word, sized like the other posters' giants.
const GIANT_CHAR_W: f32 = 0.86;
const GIANT_MIN_PX: f32 = 20.0;
const GIANT_MAX_PX: f32 = 44.0;
const GIANT_LEADING: f32 = 1.15;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
const SUBROW_GAP_PX: f32 = 6.0;
const SUBROW_H_PX: f32 = 18.0;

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
        async move { decode_thumb(&source, THUMB_PX) }
    }
}

/// Decodes an image file to a bounded BGRA thumbnail at `max` px.
fn decode_thumb(source: &Path, max: u32) -> Result<Arc<gpui::RenderImage>, gpui::ImageCacheError> {
    let fail = |e: String| gpui::ImageCacheError::Asset(SharedString::from(e));
    let decoded = mandara_theme::material::open_image(source).map_err(|e| fail(format!("{}: {e}", source.display())))?;
    let mut thumb = decoded.thumbnail(max, max).into_rgba8();
    // GPUI's renderer expects BGRA.
    for px in thumb.pixels_mut() {
        px.0.swap(0, 2);
    }
    Ok(Arc::new(gpui::RenderImage::new(smallvec::smallvec![image::Frame::new(thumb)])))
}

/// A notification image's preview thumb, decoded at preview size (an
/// icon-sized decode stretched to 72px reads blurred).
struct PreviewThumbnail;

impl gpui::Asset for PreviewThumbnail {
    type Source = Arc<Path>;
    type Output = Result<Arc<gpui::RenderImage>, gpui::ImageCacheError>;

    #[allow(clippy::manual_async_fn, reason = "an `async fn` would borrow the `&mut App` argument; GPUI needs a 'static future")]
    fn load(source: Self::Source, _: &mut App) -> impl std::future::Future<Output = Self::Output> + Send + 'static {
        async move { decode_thumb(&source, PREVIEW_DECODE_PX) }
    }
}

/// A decoded notification image: a raster file as a [`Thumbnail`] or
/// [`PreviewThumbnail`], or a vector icon rendered at the device-pixel edge
/// it is drawn at ([`crate::icon_raster::SizedIcon`]).
#[derive(Clone, Debug, PartialEq, Eq)]
enum ThumbKey {
    Raster(Arc<Path>, bool),
    Vector(Arc<Path>, u32),
}

impl ThumbKey {
    /// The key `path` drawn `size_px` logical px wide on a `scale` output
    /// decodes under. An SVG renders at that size: GPUI's own loader
    /// renders it at twice its canvas (a 512 px app icon became a 4 MiB
    /// bitmap kept for a 38 px card icon).
    fn new(path: &Arc<Path>, size_px: f32, scale: f32, preview: bool) -> Self {
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg") || e.eq_ignore_ascii_case("svgz")) {
            Self::Vector(path.clone(), crate::icon_raster::edge_for(size_px, scale))
        } else {
            Self::Raster(path.clone(), preview)
        }
    }
}

thread_local! {
    /// Thumbnails in use, least recently used first, with their last use.
    static THUMBS: RefCell<VecDeque<(ThumbKey, Instant)>> = RefCell::new(VecDeque::with_capacity(THUMB_CACHE_CAP));
}

/// Drops a thumbnail from GPUI's asset cache and every window's atlas.
fn evict_thumbnail(key: &ThumbKey, cx: &mut App) {
    match key {
        ThumbKey::Raster(path, _) => {
            if let Some(Ok(image)) = cx.fetch_asset::<Thumbnail>(path) {
                cx.drop_image(image, None);
            }
            cx.remove_asset::<Thumbnail>(path);
            if let Some(Ok(image)) = cx.fetch_asset::<PreviewThumbnail>(path) {
                cx.drop_image(image, None);
            }
            cx.remove_asset::<PreviewThumbnail>(path);
        }
        ThumbKey::Vector(path, edge) => crate::icon_raster::forget_cached_edge(path, *edge, cx),
    }
}

/// Marks `key` used now; evicts idle thumbnails and the oldest beyond the cap.
fn touch_thumbnail(key: &ThumbKey, cx: &mut App) {
    let now = Instant::now();
    let evicted: Vec<ThumbKey> = THUMBS.with(|t| {
        let mut t = t.borrow_mut();
        match t.iter().position(|(k, _)| k == key) {
            Some(i) => {
                if let Some(mut entry) = t.remove(i) {
                    entry.1 = now;
                    t.push_back(entry);
                }
            }
            None => t.push_back((key.clone(), now)),
        }
        let mut out = Vec::new();
        while t.len() > THUMB_CACHE_CAP || t.front().is_some_and(|(_, used)| now.duration_since(*used) > THUMB_IDLE) {
            match t.pop_front() {
                Some((k, _)) => out.push(k),
                None => break,
            }
        }
        out
    });
    for k in &evicted {
        evict_thumbnail(k, cx);
    }
}

/// The sidebar closed: with no notification list or popup left on screen,
/// the thumbnails its cards decoded leave the asset cache and the atlas
/// (they would otherwise wait for the next render to age out).
fn release_card(cx: &mut App) {
    if crate::toasts::list_on_screen(cx) || hub(cx).read(cx).notifications.items.iter().any(|n| n.popup) {
        return;
    }
    let all: Vec<ThumbKey> = THUMBS.with(|t| {
        let mut t = t.borrow_mut();
        let all = t.drain(..).map(|(key, _)| key).collect();
        t.shrink_to(THUMB_CACHE_CAP);
        all
    });
    for key in &all {
        evict_thumbnail(key, cx);
    }
}

/// An image source that decodes `path` for `size_px` logical px: a raster
/// file as a bounded thumbnail, an SVG rendered at its drawn size.
fn thumbnail_source(path: Arc<Path>, size_px: f32) -> gpui::ImageSource {
    gpui::ImageSource::Custom(Arc::new(move |window, cx| {
        let key = ThumbKey::new(&path, size_px, window.scale_factor(), false);
        touch_thumbnail(&key, cx);
        match key {
            ThumbKey::Raster(path, _) => window.use_asset::<Thumbnail>(&path, cx),
            ThumbKey::Vector(path, edge) => window.use_asset::<crate::icon_raster::SizedIcon>(&crate::icon_raster::IconKey { path, edge }, cx),
        }
    }))
}

/// A preview image source, decoded at preview size (icon thumbs stay
/// at icon size; both share the usage tracking above).
fn preview_source(path: Arc<Path>, size_px: f32) -> gpui::ImageSource {
    gpui::ImageSource::Custom(Arc::new(move |window, cx| {
        let key = ThumbKey::new(&path, size_px, window.scale_factor(), true);
        touch_thumbnail(&key, cx);
        match key {
            ThumbKey::Raster(path, _) => window.use_asset::<PreviewThumbnail>(&path, cx),
            ThumbKey::Vector(path, edge) => window.use_asset::<crate::icon_raster::SizedIcon>(&crate::icon_raster::IconKey { path, edge }, cx),
        }
    }))
}

/// Icon for a notification: a file path / URI, a theme icon name, or the
/// app's icon, falling back to a bell.
pub fn notification_icon(n: &Notification, size_px: f32, palette: &MandaraPalette) -> AnyElement {
    let path = n.icon.strip_prefix("file://").unwrap_or(&n.icon);
    match resolve_icon(path, &n.app_name) {
        // The image carries the radius itself (parents clip rectangles only).
        Some(p) => img(thumbnail_source(p, size_px)).size(px(size_px)).flex_none().rounded(px(crate::style::radius(size_px * ICON_RADIUS_FRAC))).object_fit(ObjectFit::Cover).into_any_element(),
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
    poster_list_card(n, palette, style, false, false)
}

/// A bare filled shape painted into its box (the critical strip's flower).
pub(crate) fn shape_div(shape: gpui_m3::ShapeName, side: f32, fill: mandara_theme::Color) -> Div {
    div().relative().size(px(side)).flex_none().child(
        canvas(
            move |_, _, _| {},
            move |b, _, window, _| {
                gpui_m3::Morph::still(shape).paint(b, fill.hsla(), window);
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
        Some(p) => img(thumbnail_source(p, size_px))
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
    panel_fx::glass_card_on(palette, palette.surface_container_high)
        .rounded(z(POSTER_RADIUS_PX))
        .text_color(palette.on_surface.hsla())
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
                            gpui_m3::ShapeName::Flower,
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
                    let bar_fill = if critical { coral_ink } else { accent };
                    let bar: AnyElement = div()
                        .child(crate::components::progress::bar_flow(
                            ("notif-progress", n.id as usize),
                            v,
                            f32::from(z(POSTER_PROGRESS_H_PX)),
                            bar_fill,
                            bar_fill,
                            palette.on_surface.with_alpha(COUNT_FILL_ALPHA),
                            true,
                        ))
                        .into_any_element();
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
/// pastel arch badge when there is not — the one fit measured for app
/// glyphs, so the glyph sits centred in its dome.
fn list_badge(n: &Notification, side: f32, palette: &MandaraPalette) -> AnyElement {
    let path = n.icon.strip_prefix("file://").unwrap_or(&n.icon);
    match resolve_icon(path, &n.app_name) {
        Some(p) => img(thumbnail_source(p, side))
            .size(px(side))
            .flex_none()
            .rounded(px(crate::style::radius(side * ICON_RADIUS_FRAC)))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => {
            let glyph = crate::icons::ICON_NAMES.iter().find(|name| **name == path).copied().unwrap_or("bell");
            panel_fx::shape_badge(glyph, side, panel_fx::BADGE_APP, app_turn(&n.app_name), palette).into_any_element()
        }
    }
}

/// The row's leading seat: the notification's own image as a preview
/// thumb when it carries one, else the app badge.
fn list_seat(n: &Notification, sidebar: bool, palette: &MandaraPalette) -> AnyElement {
    if let Some(path) = preview_path(n) {
        let side = if sidebar { PREVIEW_SIDEBAR_PX } else { PREVIEW_PX };
        return img(preview_source(Arc::from(path), side))
            .size(px(side))
            .flex_none()
            .rounded(px(crate::style::radius(side * 0.25)))
            .object_fit(ObjectFit::Cover)
            .into_any_element();
    }
    list_badge(n, if sidebar { LIST_BADGE_SIDEBAR_PX } else { LIST_BADGE_PX }, palette)
}

/// One notification as a separated pill row in the centre (or, tighter, in
/// the sidebar tab): the app's badge, one bold title line, the body, and
/// the age, unread dot and dismiss in a right column. The first action is
/// the row's one filled button (coral on a critical row).
fn poster_list_card(n: &Notification, palette: &MandaraPalette, style: &CardStyle, sidebar: bool, hide_ago: bool) -> AnyElement {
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
    let pad_y = if sidebar { LIST_ROW_PAD_Y_SIDEBAR_PX } else { LIST_ROW_PAD_Y_PX };
    div()
        .id(("notification", id))
        .relative()
        .rounded(px(crate::style::radius(LIST_ROW_RADIUS_PX)))
        .bg(palette.surface_container_low.hsla())
        .text_color(palette.on_surface.hsla())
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
        .child(list_seat(n, sidebar, palette))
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
                    let bar: AnyElement = div()
                        .child(crate::components::progress::bar_flow(("notif-progress", n.id as usize), v, PROGRESS_H_PX, accent, accent, palette.on_surface.with_alpha(COUNT_FILL_ALPHA), true))
                        .into_any_element();
                    el.child(
                        div()
                            .mt(px(TEXT_GAP_PX))
                            .flex()
                            .flex_col()
                            .gap(px(TEXT_GAP_PX))
                            .child(
                                div()
                                    .flex()
                                    .justify_end()
                                    .child(
                                        div()
                                            .font_family(style.mono.clone())
                                            .font_features(tabular_nums())
                                            .text_size(px(text::LABEL))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(accent.hsla())
                                            .child(ltr_isolate(&format!("{pct}%"))),
                                    ),
                            )
                            .child(div().w_full().child(bar)),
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
                        .row()
                        .items_center()
                        .gap(px(ACTION_GAP_PX))
                        .when(!hide_ago, |el| {
                            el.child(
                                div()
                                    .font_family(style.mono.clone())
                                    .font_features(tabular_nums())
                                    .text_size(px(text::CAPTION))
                                    .text_color(palette.on_surface_variant.hsla())
                                    .child(ltr_isolate(&ago(n.timestamp))),
                            )
                        })
                        .child(icon_button(("dismiss", id), "close", DISMISS_PX, palette.on_surface_variant, Some(palette.surface_container_high), move |_, cx| {
                            cx.stop_propagation();
                            send(cx, NotificationCommand::Dismiss(id));
                        })),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(UNREAD_DOT_PX))
                        .flex()
                        .justify_end()
                        .items_center()
                        .when(!n.read, |el| el.child(div().size(px(UNREAD_DOT_PX)).rounded_full().bg(accent.hsla()))),
                ),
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
    let progress = if n.progress.is_some() { TEXT_GAP_PX + PROGRESS_H_PX + 14.0 } else { 0.0 };
    // Vertical padding plus the taller of the title stack, the right
    // column (age, dot, dismiss) and the leading seat.
    let main = EST_TITLE_H + body + progress + actions;
    let main = main.max(if preview_path(n).is_some() { PREVIEW_PX } else { LIST_BADGE_PX });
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

/// The centre's triage filter: which slice of the list is showing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FilterKind {
    #[default]
    All,
    Critical,
    Reply,
    Progress,
}

impl FilterKind {
    fn matches(self, n: &Notification) -> bool {
        match self {
            FilterKind::All => true,
            FilterKind::Critical => n.urgency == Urgency::Critical,
            FilterKind::Reply => n.can_reply(),
            FilterKind::Progress => n.progress.is_some(),
        }
    }
}

/// How many kept notifications each triage pill stands for. Each count
/// lives only in its pill; the header sub-line carries the totals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TriageCounts {
    critical: usize,
    reply: usize,
    progress: usize,
}

fn triage_counts(state: &NotificationsState) -> TriageCounts {
    let mut counts = TriageCounts::default();
    for n in &state.items {
        counts.critical += usize::from(n.urgency == Urgency::Critical);
        counts.reply += usize::from(n.can_reply());
        counts.progress += usize::from(n.progress.is_some());
    }
    counts
}

impl TriageCounts {
    fn any(self) -> bool {
        self.critical > 0 || self.reply > 0 || self.progress > 0
    }

    fn of(self, kind: FilterKind) -> usize {
        match kind {
            FilterKind::All => 0,
            FilterKind::Critical => self.critical,
            FilterKind::Reply => self.reply,
            FilterKind::Progress => self.progress,
        }
    }
}

/// The filter in effect: a slice whose count has fallen to zero (its
/// pill is gone) falls back to showing everything.
fn effective_filter(selected: FilterKind, counts: TriageCounts) -> FilterKind {
    if counts.of(selected) > 0 { selected } else { FilterKind::All }
}

/// The file behind a notification's own image, when it carries one: a
/// screenshot's saved path, or any tool's `image-path` hint. Theme and
/// app icons are badges, not previews.
fn preview_path(n: &Notification) -> Option<PathBuf> {
    let spec = n.icon.strip_prefix("file://").unwrap_or(&n.icon);
    if !spec.starts_with('/') {
        return None;
    }
    let path = Path::new(spec);
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "bmp") {
        return None;
    }
    path.exists().then(|| path.to_path_buf())
}

/// The panel header's supporting line: the quiet sentence while quiet,
/// the sorting sentence while there is a list, and nothing when empty
/// (the empty giant below says that once, on its own).
fn header_sub(state: &NotificationsState) -> String {
    if state.quiet() {
        sidebar_subtitle(state).to_string()
    } else if state.items.is_empty() {
        String::new()
    } else {
        t("Newest first, grouped by app").to_string()
    }
}

/// The giant word's facts: a state word and the one figure that says
/// something new — the attention count when anything needs you, the
/// kept total when calm, quiet while do-not-disturb holds. Empty uses
/// [`empty_giant`] instead.
#[derive(Clone, Debug, PartialEq)]
struct GiantFacts {
    left: String,
    right: String,
    right_coral: bool,
    right_quiet: bool,
    subrow: Option<String>,
    tick_coral: bool,
}

/// Kept notifications needing a decision: critical, or offering a reply
/// (an item that is both counts once).
fn attention_count(state: &NotificationsState) -> usize {
    state.items.iter().filter(|n| n.urgency == Urgency::Critical || n.can_reply()).count()
}

fn giant_facts(state: &NotificationsState) -> GiantFacts {
    let attention = attention_count(state);
    if state.quiet() {
        return GiantFacts {
            left: t("Quiet").to_string(),
            right: t("on").to_string(),
            right_coral: false,
            right_quiet: true,
            subrow: None,
            tick_coral: attention > 0,
        };
    }
    if attention > 0 {
        let mut apps: Vec<&str> = Vec::new();
        for n in &state.items {
            if !apps.contains(&n.app_name.as_str()) {
                apps.push(&n.app_name);
            }
        }
        return GiantFacts {
            left: t("Attention").to_string(),
            right: attention.to_string(),
            right_coral: true,
            right_quiet: false,
            subrow: Some(if apps.len() == 1 {
                tf("{count} kept", &[("count", &state.items.len())])
            } else {
                tf("{total} kept · {apps} apps", &[("total", &state.items.len()), ("apps", &apps.len())])
            }),
            tick_coral: true,
        };
    }
    GiantFacts {
        left: t("Inbox").to_string(),
        right: state.items.len().to_string(),
        right_coral: false,
        right_quiet: false,
        subrow: state.items.first().map(|n| tf("Newest · {ago}", &[("ago", &ago(n.timestamp))])),
        tick_coral: false,
    }
}

/// The giant word (no arrow: the two words are the statement, the
/// figure its weight), with its one-line sub-row when it has one.
/// Returns the element and its exact height.
fn giant_block(facts: &GiantFacts, palette: &MandaraPalette) -> (AnyElement, f32) {
    let chars = facts.left.chars().count() + facts.right.chars().count() + 1;
    let inner_w = PANEL_W - PAD * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let giant_h = size_px * GIANT_LEADING;
    let accent = readable(palette.primary, palette);
    let right_color = if facts.right_coral {
        readable(palette.urgent_coral, palette)
    } else if facts.right_quiet {
        palette.on_surface_variant
    } else {
        accent
    };
    let tick_color = if facts.tick_coral { readable(palette.urgent_coral, palette) } else { accent };
    let sub_h = facts.subrow.as_ref().map_or(0.0, |_| SUBROW_GAP_PX + SUBROW_H_PX);
    let el = div()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(giant_h))
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .font_family(UNBOUNDED)
                .text_size(px(size_px))
                .line_height(px(giant_h))
                .font_weight(FontWeight::BLACK)
                .child(div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(facts.left.clone()))
                .child(div().flex_none().whitespace_nowrap().text_color(right_color.hsla()).child(ltr_isolate(&facts.right))),
        )
        .when_some(facts.subrow.clone(), |el, sentence| {
            el.child(
                div()
                    .mt(px(SUBROW_GAP_PX))
                    .h(px(SUBROW_H_PX))
                    .flex_none()
                    .row()
                    .items_center()
                    .gap(px(tokens::SM))
                    .child(div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(tick_color.hsla()))
                    .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(sentence)),
            )
        });
    (el.into_any_element(), giant_h + sub_h)
}

/// One triage pill: filled primary while selected, tonal otherwise
/// (coral ink on the critical pill), its count in a small chip.
fn triage_pill(
    id: &'static str,
    label: String,
    count: Option<usize>,
    selected: bool,
    critical: bool,
    palette: &MandaraPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    let fill = if selected { palette.primary } else { palette.surface_container_high };
    let ink = if selected {
        palette.on_primary
    } else if critical {
        readable(palette.urgent_coral, palette)
    } else {
        palette.on_surface_variant
    };
    let hover_fill = fill.lighten(POSTER_HOVER_LIFT);
    div()
        .id(id)
        .h(px(TRIAGE_PILL_H_PX))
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
        .text_size(px(TRIAGE_PILL_TEXT_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.hsla())
        .child(label)
        .when_some(count, |el, n| {
            el.child(
                div()
                    .h(px(TRIAGE_CHIP_H_PX))
                    .px(px(tokens::SM))
                    .rounded_full()
                    .bg(ink.with_alpha(TRIAGE_CHIP_ALPHA).hsla())
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_features(tabular_nums())
                    .text_size(px(text::CAPTION))
                    .font_weight(FontWeight::BOLD)
                    .child(ltr_isolate(&n.to_string())),
            )
        })
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// The triage pill row: All always; each slice with anything in it
/// carries its count. Clicking sets the shared filter cell.
fn triage_pills(counts: TriageCounts, effective: FilterKind, palette: &MandaraPalette, cell: &Rc<Cell<FilterKind>>) -> AnyElement {
    let mut row = div().flex().flex_wrap().gap(px(tokens::SM));
    let pill = |id: &'static str, label: String, count: Option<usize>, kind: FilterKind, critical: bool, row: Div| {
        let cell = cell.clone();
        row.child(triage_pill(id, label, count, effective == kind, critical, palette, move |window, _| {
            cell.set(kind);
            window.refresh();
        }))
    };
    row = pill("notif-filter-all", t("All").to_string(), None, FilterKind::All, false, row);
    if counts.critical > 0 {
        row = pill("notif-filter-critical", t("Critical").to_string(), Some(counts.critical), FilterKind::Critical, true, row);
    }
    if counts.reply > 0 {
        row = pill("notif-filter-reply", t("Replies").to_string(), Some(counts.reply), FilterKind::Reply, false, row);
    }
    if counts.progress > 0 {
        row = pill("notif-filter-progress", t("In progress").to_string(), Some(counts.progress), FilterKind::Progress, false, row);
    }
    row.into_any_element()
}

/// The poster panel's header: the arch bell badge (the moon, muted, while
/// quiet), the mono eyebrow and the one supporting sub-line, and clear-all
/// at the trailing edge while anything is kept.
fn poster_header(quiet: bool, sub: String, palette: &MandaraPalette, mono: &SharedString, show_clear: bool) -> Div {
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
                        .child(sub),
                ),
        )
        .when(show_clear, |el| el.child(clear_all_pill(palette)))
}

/// The "another daemon" note: the warning seat and the exact sentence,
/// as a pill in the poster panel and the older block in the sidebar.
fn daemon_banner(palette: &MandaraPalette, poster: bool, radius: f32) -> (AnyElement, f32) {
    let (hgt, rad, pad_x, pad_y) = if poster {
        (POSTER_BANNER_H_PX, tokens::LG, tokens::LG, tokens::MD)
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
/// else the unread or total count; nothing when empty, where the
/// card's own empty state below says it once.
fn sidebar_subtitle(state: &NotificationsState) -> SharedString {
    if state.dnd && let Some(until) = state.dnd_until {
        tf("Do not disturb until {time}", &[("time", &Local.timestamp_opt(until, 0).single().map(|d| d.format("%H:%M").to_string()).unwrap_or_default())]).into()
    } else if state.dnd {
        t("Do not disturb is on").into()
    } else if let Some(reason) = state.auto_dnd.first() {
        auto_reason(*reason).into()
    } else if state.items.is_empty() {
        String::new().into()
    } else if state.unread() > 0 {
        tf("{n} unread", &[("n", &state.unread())]).into()
    } else {
        tf("{n} notifications", &[("n", &state.items.len())]).into()
    }
}

/// The empty inbox's giant word, sized to the panel like the other
/// posters' giants: the caught-up state said once, as the panel's one
/// expressive moment, with nothing under it repeating it. Returns the
/// element and its exact height.
fn empty_giant(palette: &MandaraPalette) -> (AnyElement, f32) {
    let left = t("Inbox");
    let right = t("zero");
    let chars = left.chars().count() + right.chars().count() + 1;
    let inner_w = PANEL_W - PAD * 2.0;
    let size_px = (inner_w / (GIANT_CHAR_W * chars as f32)).clamp(GIANT_MIN_PX, GIANT_MAX_PX);
    let h = size_px * GIANT_LEADING;
    let accent = readable(palette.primary, palette);
    let el = div()
        .h(px(h))
        .flex_none()
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .font_family(UNBOUNDED)
        .text_size(px(size_px))
        .line_height(px(h))
        .font_weight(FontWeight::BLACK)
        .child(div().flex_none().whitespace_nowrap().text_color(palette.on_surface.hsla()).child(left))
        .child(div().flex_none().whitespace_nowrap().text_color(accent.hsla()).child(ltr_isolate(right)));
    (el.into_any_element(), h)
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

/// The header's clear-all: a labeled pill in the urgent tint at the
/// header's own height, so the one destructive command reads as a button
/// (and says what it clears) before the list it empties.
fn clear_all_pill(palette: &MandaraPalette) -> gpui::Stateful<Div> {
    let ink = readable(palette.urgent_coral, palette);
    let fill = palette.urgent_coral.with_alpha(ACTION_FILL_ALPHA);
    let hover_fill = palette.urgent_coral.with_alpha(ACTION_HOVER_ALPHA);
    div()
        .id("notif-clear")
        .h(px(POSTER_HEADER_H_PX))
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
        .child(icon("trash", FOOTER_ICON_PX, ink))
        .child(t("Clear all"))
        .on_click(|_, _, cx| send(cx, NotificationCommand::DismissAll))
}

/// The poster panel's footer: the swipe hint at the left and the
/// do-not-disturb toggle (filled while quiet) at the right. Clear-all
/// sits in the header, where the list it empties begins.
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
                })),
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
/// most `limit` cards in the selected triage slice. The panel's giant
/// carries the one figure that matters now, the pills their slice
/// counts, and each row its own facts; the
/// sidebar keeps its compact header and takes the same pills and rows
/// tighter. Returns the element, its estimated height and whether
/// more cards exist past the limit.
fn center(state: &NotificationsState, palette: &MandaraPalette, mono: &SharedString, p: Option<&PanelCx>, radius: f32, limit: usize, swipe: Option<&swipe::Frame>, filter_cell: &Rc<Cell<FilterKind>>) -> (AnyElement, f32, bool) {
    let is_panel = p.is_some();
    let mut style = CardStyle::list(&mandara_config::alerts::NotificationsConfig::default());
    style.mono = mono.clone();
    let counts = triage_counts(state);
    let effective = effective_filter(filter_cell.get(), counts);
    let mut col = div().flex().flex_col().gap(px(CENTRE_GAP_PX));
    let mut h = 0.0_f32;
    let mut idx = 0_usize;
    if is_panel {
        col = add_block(col, &mut h, poster_header(state.quiet(), header_sub(state), palette, mono, !state.items.is_empty()).into_any_element(), POSTER_HEADER_H_PX, p, idx);
        idx += 1;
        if !state.active {
            let (banner, bh) = daemon_banner(palette, true, radius);
            col = add_block(col, &mut h, banner, bh, p, idx);
            idx += 1;
        }
        if state.items.is_empty() {
            let (giant_el, giant_h) = empty_giant(palette);
            col = add_block(col, &mut h, giant_el, giant_h, p, idx);
            return (col.into_any_element(), h, false);
        }
        let facts = giant_facts(state);
        let (giant_el, giant_h) = giant_block(&facts, palette);
        col = add_block(col, &mut h, giant_el, giant_h, p, idx);
        idx += 1;
        if counts.any() {
            col = add_block(col, &mut h, triage_pills(counts, effective, palette, filter_cell), TRIAGE_PILL_H_PX, p, idx);
            idx += 1;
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
                el.child(icon_button("notif-clear", "trash", CLEAR_ALL_PX, readable(palette.urgent_coral, palette), Some(palette.surface_container_high), |_, cx| send(cx, NotificationCommand::DismissAll)))
            });
        col = add_block(col, &mut h, panel_header(quiet, sidebar_subtitle(state), palette, controls.into_any_element()).into_any_element(), HEADER_H_PX, p, idx);
        idx += 1;
        if !state.active {
            let (banner, bh) = daemon_banner(palette, false, radius);
            col = add_block(col, &mut h, banner, bh, p, idx);
            idx += 1;
        }
        if counts.any() {
            col = add_block(col, &mut h, triage_pills(counts, effective, palette, filter_cell), TRIAGE_PILL_H_PX, p, idx);
            idx += 1;
        }
        if state.items.is_empty() {
            col = add_block(col, &mut h, empty_state("bell", t("Nothing new"), t("Notifications from your apps land here"), EMPTY_H, palette).into_any_element(), EMPTY_H, p, idx);
            return (col.into_any_element(), h, false);
        }
    }
    // Group the filtered slice by app, preserving newest-first order of
    // first appearance within the slice.
    let mut groups: Vec<(&str, Vec<&Notification>)> = Vec::new();
    for n in state.items.iter().filter(|n| effective.matches(n)) {
        match groups.iter_mut().find(|(app, _)| *app == n.app_name) {
            Some((_, list)) => list.push(n),
            None => groups.push((&n.app_name, vec![n])),
        }
    }
    // In the calm state the newest age already sits in the giant's
    // sub-row, so the newest row omits its own — said once.
    let newest_id = state.items.first().map(|n| n.id);
    let calm_age_in_subrow = is_panel && !state.quiet() && attention_count(state) == 0;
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
            let card = poster_list_card(n, palette, &style, !is_panel, calm_age_in_subrow && Some(n.id) == newest_id);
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
        // The triage filter in effect; panel-only state, reset on close.
        let filter = Rc::new(Cell::new(FilterKind::All));
        let fc = filter.clone();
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
                    fc.set(FilterKind::All);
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
                // Borrow this frame's history instead of cloning it.
                let (body, h, more) = center(&hub.read(cx).notifications, palette, &mono, Some(&p), r, page.get(), Some(&frame), &fc);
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
        // The sidebar tab's own triage filter (same pills, tighter).
        let side_filter = Rc::new(Cell::new(FilterKind::All));
        let sfc = side_filter.clone();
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
                    .child(center(&hub.read(cx).notifications, palette, &mono, None, SIDEBAR_RADIUS_PX, SIDEBAR_LIMIT, Some(&frame), &sfc).0)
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
        let toast = CardStyle::toast(&cfg, SharedString::from("Noto Sans Mono"));
        assert!(toast.poster, "popups draw the poster card");
        assert!(!toast.poster_list);
        assert_eq!(toast.mono.as_ref(), "Noto Sans Mono");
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
    fn counts_match_their_slices_and_filter_falls_back_when_empty() {
        let mut critical = note(3, "Mail", "Flight delayed", "", Urgency::Critical, false);
        critical.actions.push((mandara_services::notifications::INLINE_REPLY.to_string(), "Reply".into()));
        let mut uploading = note(2, "Files", "Uploading", "", Urgency::Normal, false);
        uploading.progress = Some(40);
        let state = NotificationsState {
            items: vec![critical.clone(), uploading.clone(), note(1, "Mail", "Price drop", "", Urgency::Normal, true)],
            active: true,
            ..Default::default()
        };
        let counts = triage_counts(&state);
        assert_eq!(counts, TriageCounts { critical: 1, reply: 1, progress: 1 });
        assert!(counts.any());
        assert!(FilterKind::Critical.matches(&critical));
        assert!(FilterKind::Reply.matches(&critical));
        assert!(FilterKind::Progress.matches(&uploading));
        assert!(!FilterKind::Critical.matches(&uploading));
        assert_eq!(effective_filter(FilterKind::Reply, counts), FilterKind::Reply);
        assert_eq!(effective_filter(FilterKind::Critical, TriageCounts::default()), FilterKind::All, "an emptied slice shows everything again");
        assert!(!TriageCounts::default().any());
    }

    #[test]
    fn header_sub_carries_each_fact_once() {
        let busy = NotificationsState {
            items: vec![
                note(2, "Mail", "One", "", Urgency::Normal, false),
                note(1, "Calendar", "Two", "", Urgency::Normal, true),
            ],
            active: true,
            ..Default::default()
        };
        assert_eq!(header_sub(&busy), "Newest first, grouped by app", "totals are trivia the pills and rows make unnecessary");
        let empty = NotificationsState { active: true, ..Default::default() };
        assert_eq!(header_sub(&empty), "", "the empty giant below says it once");
        assert_eq!(sidebar_subtitle(&empty), "", "the sidebar's empty state says it once too");
        let until = Local::now().timestamp() + 3600;
        let quiet = NotificationsState {
            items: vec![note(1, "Mail", "One", "", Urgency::Normal, false)],
            active: true,
            dnd: true,
            dnd_until: Some(until),
            ..Default::default()
        };
        let expect_time = Local.timestamp_opt(until, 0).single().map(|d| d.format("%H:%M").to_string()).unwrap();
        assert_eq!(header_sub(&quiet), format!("Do not disturb until {expect_time}"), "the until-time lives only here");
    }

    #[test]
    fn giant_carries_the_attention_count_or_the_total() {
        let mut critical = note(3, "Mail", "Flight delayed", "", Urgency::Critical, false);
        critical.actions.push((mandara_services::notifications::INLINE_REPLY.to_string(), "Reply".into()));
        let attention = NotificationsState {
            items: vec![critical, note(2, "Mail", "Price drop", "", Urgency::Normal, true), note(1, "Files", "Upload", "", Urgency::Normal, false)],
            active: true,
            ..Default::default()
        };
        let f = giant_facts(&attention);
        assert_eq!((f.left.as_str(), f.right.as_str()), ("Attention", "1"), "critical+reply on one item counts once");
        assert!(f.right_coral && f.tick_coral);
        assert_eq!(f.subrow.as_deref(), Some("3 kept · 2 apps"));
        let one_app = NotificationsState { items: vec![attention.items[0].clone()], ..attention.clone() };
        assert_eq!(giant_facts(&one_app).subrow.as_deref(), Some("1 kept"), "one app reads without a plural");
        let calm = NotificationsState {
            items: vec![note(1, "Mail", "One", "", Urgency::Normal, false)],
            active: true,
            ..Default::default()
        };
        let f = giant_facts(&calm);
        assert_eq!((f.left.as_str(), f.right.as_str()), ("Inbox", "1"));
        assert_eq!(f.subrow.as_deref(), Some("Newest · now"), "the newest age lives in the sub-row, not its row");
        let quiet = NotificationsState { dnd: true, ..attention.clone() };
        let f = giant_facts(&quiet);
        assert_eq!((f.left.as_str(), f.right.as_str()), ("Quiet", "on"));
        assert!(f.right_quiet && f.subrow.is_none(), "the header already carries the quiet sentence");
    }

    #[test]
    fn preview_path_only_for_existing_image_files() {
        let dir = std::env::temp_dir();
        let png = dir.join("mandara-nc-preview-test.png");
        std::fs::write(&png, [0_u8]).expect("temp preview");
        let mut n = note(1, "Screenshot", "Screenshot taken", "", Urgency::Normal, false);
        n.icon = png.display().to_string();
        assert_eq!(preview_path(&n).as_deref(), Some(png.as_path()));
        let _ = std::fs::remove_file(&png);
        n.icon = "/nonexistent/mandara-nc-missing.png".into();
        assert_eq!(preview_path(&n), None, "a missing file previews nothing");
        n.icon = "camera".into();
        assert_eq!(preview_path(&n), None, "a theme icon name is a badge, not a preview");
    }

    #[test]
    fn vector_icons_decode_at_their_drawn_size() {
        let svg: Arc<Path> = Arc::from(Path::new("/usr/share/icons/hicolor/scalable/apps/app.svg"));
        assert_eq!(ThumbKey::new(&svg, LIST_BADGE_PX, 1.5, false), ThumbKey::Vector(svg.clone(), crate::icon_raster::edge_for(LIST_BADGE_PX, 1.5)));
        assert_eq!(ThumbKey::new(&svg, PREVIEW_PX, 1.0, true), ThumbKey::Vector(svg.clone(), crate::icon_raster::edge_for(PREVIEW_PX, 1.0)));
        let png: Arc<Path> = Arc::from(Path::new("/tmp/shot.png"));
        assert_eq!(ThumbKey::new(&png, LIST_BADGE_PX, 1.5, false), ThumbKey::Raster(png.clone(), false), "raster icons stay bounded thumbnails");
        assert_eq!(ThumbKey::new(&png, PREVIEW_PX, 1.5, true), ThumbKey::Raster(png.clone(), true), "raster previews use the preview asset");
    }

    #[test]
    fn ids_are_range_checked() {
        assert_eq!(notification_id(7), Ok(7));
        assert!(notification_id(-1).is_err() && notification_id(i64::from(u32::MAX) + 1).is_err());
    }
}
