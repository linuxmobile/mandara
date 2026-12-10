//! Media plugin (MPRIS2): now-playing in the bar and an island panel on a
//! plain surface (accents derived from the album-art palette in OKLCH,
//! crossfading between tracks): square art, the track's identity and time,
//! a big flat play seat, and Material 3 Expressive's wavy progress
//! indicator made seekable, flanked by previous / next; a compact sidebar
//! card. The bar item and the dock chip share one mini pill whose bottom
//! carries the live audio visualizer wave (fed by
//! `mandara_services::spectrum`) in the theme accent.
//!
//! Performance notes: every view shares one [`Snap`] of the player (cloned
//! from the hub only when it changes, with its display strings prepared
//! once); the art theme is cached per artwork + palette; album art is
//! decoded once per track off the UI thread at the size it is drawn (never
//! through GPUI's path-keyed image cache, which keeps every cover ever shown
//! decoded); and panel-only state (decoded art, lyrics, labels) is freed a
//! moment after the panel or card stops rendering.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyWindowHandle, App, FontWeight, ImageSource, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, ParentElement, RenderImage, SharedString, StatefulInteractiveElement, Styled, StyledImage as _, Window, canvas,
    div, img, point, prelude::FluentBuilder as _, px, size,
};
use image::imageops::FilterType;
use mandara_core::{ToGpui, oklab_gradient};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_i18n::{t, tf, tk};
use mandara_services::{MediaCommand, MediaState, PlaybackStatus};
use mandara_theme::{Color, MandaraPalette, MiniPalette, SeedColor};
use serde_json::json;

use super::domain_view;
use super::render_image::PreparedImage;
use crate::hub::Domains;
mod jobs;
pub(crate) mod lyrics_view;
mod scrub_state;
use scrub_state::ScrubState;
use lyrics_view::LyricsPane;
use super::panel_fx::{
    ANGLE_DIAGONAL_DEG, ANGLE_DOWN_DEG, ANGLE_RIGHT_DEG, Cached, PanelShape, SpectrumTap, WASH_STRONG, alpha, glow, readable, redraw_in, rim,
    wash,
};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::fonts::tabular_nums;
use crate::hub::hub;
use crate::icons::icon;
use crate::kit::{card, ellipsize, format_duration, reveal, text, tokens};

pub const ID: &str = "media";

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: the track is one tonal hero card, the seek and
// transport a grouped control cluster, every control a pill and every
// surface a rounded rectangle with a generous, concentric radius.

const PANEL_W: f32 = 420.0;
/// The panel's gutter, the gap between its major blocks and above the
/// lyrics pane.
const PAD: f32 = tokens::LG;
const BLOCK_GAP: f32 = tokens::SM;
const HEAD_GAP: f32 = tokens::MD;
const LYRICS_GAP: f32 = tokens::MD;

/// The header row: its height, glyph seat (side, radius, glyph), the gap to
/// the titles and between the title and its supporting status line, and
/// both lines' leading.
const HEAD_H: f32 = 44.0;
const HEAD_SEAT_PX: f32 = 36.0;
const HEAD_SEAT_RADIUS_PX: f32 = tokens::MD;
const HEAD_SEAT_GLYPH_PX: f32 = 18.0;
const HEAD_ROW_GAP_PX: f32 = tokens::MD;
const HEAD_TITLE_GAP_PX: f32 = 2.0;
const HEAD_TITLE_LINE_PX: f32 = 20.0;
const HEAD_STATUS_LINE_PX: f32 = 16.0;
/// The player's own app icon in the seat.
const PLAYER_ICON_PX: f32 = 20.0;
/// The status line's glyph and the gap to its word.
const STATUS_ICON_PX: f32 = 12.0;
const STATUS_GAP_PX: f32 = 5.0;
/// The live level meter's pill: height and horizontal padding.
const LEVEL_CHIP_H_PX: f32 = 24.0;
const LEVEL_CHIP_PAD_PX: f32 = tokens::SM;
/// Level glyph geometry: height, bar width, gap, silence height (share of
/// the glyph) and the shortest bar.
const LEVEL_H_PX: f32 = 12.0;
const LEVEL_BAR_W_PX: f32 = 3.0;
const LEVEL_GAP_PX: f32 = 2.0;
const LEVEL_FLOOR: f32 = 0.25;
const LEVEL_MIN_PX: f32 = 3.0;
/// Level glyph bands: low, mid and high thirds of the spectrum.
const LEVEL_BANDS: usize = 3;

/// Characters kept of the title in the bar pill and of the player name.
const CHIP_TITLE_CHARS: usize = 34;
const PLAYER_NAME_CHARS: usize = 24;
/// The mini now-playing pill (the bar item and the dock chip): shares of
/// the pill's thickness — end padding, the round art, a transport button's
/// hit side, the glyph inside it, the gap from the art to the transport
/// and between the buttons — plus the transport's hover / pressed wash
/// alphas and the optional bar title's width cap.
const MINI_PAD_FRAC: f32 = 0.09;
pub(crate) const MINI_ART_FRAC: f32 = 0.82;
const MINI_BTN_FRAC: f32 = 0.78;
const MINI_GLYPH_FRAC: f32 = 0.5;
const MINI_GAP_FRAC: f32 = 0.12;
const MINI_BTN_GAP_FRAC: f32 = 0.08;
const MINI_HOVER_ALPHA: f32 = 0.14;
const MINI_PRESS_ALPHA: f32 = 0.24;
const MINI_TITLE_MAX_W_PX: f32 = 150.0;
/// The pill's bottom wave: the live audio visualizer as a filled band
/// under the art and transport (the reference pill's wave). Columns it is
/// resampled to, its perceptual curve (the panel wave's), how high a full
/// level rises as a share of the thickness, the silent resting band's
/// share, the echo layer behind the front one (height scale, sample
/// shift, alpha), the front layer's alpha, and the polyline step.
const WAVE_COLS: usize = 96;
/// The pill wave's own smoothing (`pill_wave_smoothing`, Studio → Plugins
/// → Media → Bar item): its default is far calmer than the panel's, so the
/// pill wave drifts like water instead of jumping with every transient.
const WAVE_SMOOTHING_DEFAULT: f32 = 0.8;
const WAVE_SMOOTHING_MAX: f32 = 0.95;
const WAVE_GAMMA: f32 = 0.8;
const WAVE_MAX_FRAC: f32 = 0.36;
const WAVE_REST_FRAC: f32 = 0.06;
const WAVE_ECHO_SCALE: f32 = 1.18;
const WAVE_ECHO_SHIFT: f32 = 2.0;
const WAVE_BACK_ALPHA: f32 = 0.22;
/// The front wave's alpha — solid accent (like the panel's wavy line and
/// the flat play buttons), so it reads as the theme accent, not a muted
/// tint of it. The front layer is one solid fill, not gradient slices: at
/// bar size, slices read as bars.
const WAVE_FRONT_ALPHA: f32 = 0.95;
const WAVE_STEP_PX: f32 = 2.0;
/// Frame for the pill's smoothing (the visualizer's factors are per frame
/// at this rate, rescaled by the real interval).
const WAVE_REFERENCE_HZ: f32 = 60.0;
/// The compact pill's width in pill thicknesses (art, transport and their
/// gaps, no air): the dock sizes its media slot from it, so the bar and
/// the dock stay one shape at any size.
pub(crate) const MINI_PILL_ASPECT: f32 = MINI_PAD_FRAC * 2.0 + MINI_ART_FRAC + MINI_GAP_FRAC + MINI_BTN_FRAC * 3.0 + MINI_BTN_GAP_FRAC * 2.0;
/// The bar pill's stretch (`[plugins.settings.media] bar_pill_stretch`):
/// extra air between its art and its transport, in pill thicknesses, so
/// the bar pill takes the dock pill's long proportions (default) or packs
/// compact (0).
const BAR_PILL_STRETCH_DEFAULT: f32 = 0.9;
const BAR_PILL_STRETCH_MAX: f32 = 1.5;

/// The hero's artwork (decoded at this size), its radius, and the gap
/// between the art and the text column.
const ART: f32 = 128.0;
const ART_RADIUS_PX: f32 = 16.0;
const HERO_GAP_PX: f32 = tokens::MD;
/// Gap between the lines of the hero's text column.
const INFO_TEXT_GAP_PX: f32 = tokens::XS;
/// Track title: size, line height for Latin / Arabic script, and lines kept.
const TITLE_PX: f32 = 19.0;
const TITLE_LINE_PX: f32 = 24.0;
const TITLE_LINE_RTL_PX: f32 = 28.0;
const TITLE_MAX_LINES: usize = 2;
/// Album line: icon gap, icon size and its alpha.
const ALBUM_GAP_PX: f32 = 5.0;
const ALBUM_ICON_PX: f32 = 11.0;
const ALBUM_ICON_ALPHA: f32 = 0.7;
/// Placeholder art: gradient alphas and glyph size share.
const ART_PLACEHOLDER_FILL: (f32, f32) = (0.35, 0.18);
const ART_PLACEHOLDER_GLYPH: f32 = 0.36;

/// The spectrum strip (a nested tonal pill), its radius and side inset.
const VIZ_H: f32 = 32.0;
const VIZ_RADIUS_PX: f32 = 16.0;
const VIZ_PAD_X_PX: f32 = tokens::SM;

/// Scrubber row: track height / knob size (compact, full), label gap,
/// knob headroom, knob colours and glows.
const TRACK_H_PX: (f32, f32) = (6.0, 8.0);
const KNOB_PX: (f32, f32) = (14.0, 18.0);
const SCRUB_LABEL_GAP_PX: (f32, f32) = (3.0, 4.0);
const KNOB_HEADROOM_PX: f32 = 4.0;
/// Knob OKLCH lightness / chroma on dark (tinted by the accent hue) and
/// on light themes.
const KNOB_DARK: (f32, f32) = (0.97, 0.01);
const KNOB_LIGHT_L: f32 = 0.99;
const KNOB_GLOW: (f32, f32) = (0.5, 8.0);
const KNOB_SHADOW: (f32, f32, f32) = (0.2, 3.0, 1.0);
/// The times' line height over the label size.
const TIME_LINE_EXTRA_PX: f32 = 2.0;
/// The panel's curvy seek line (the wavy progress indicator): its height,
/// its stroke (a thick rope, as in the reference indicator), the sine
/// cycles across the whole track width (the played portion shows its
/// share of them), the wave's amplitude as a share of its stroke, the
/// track's thickness and the stop dot's diameter as shares of the stroke,
/// the gap share of the width after the wave, and the progress values
/// where the wave's amplitude flattens toward the ends.
const CURVY_LINE_H: f32 = 32.0;
const CURVY_STROKE_PX: f32 = 6.0;
const CURVY_WAVE_CYCLES: f32 = 7.0;
const CURVY_AMP_STROKES: f32 = 0.85;
const CURVY_TRACK_FRAC: f32 = 0.5;
const CURVY_DOT_FRAC: f32 = 0.85;
const CURVY_GAP_FRAC: f32 = 0.04;
const CURVY_FLAT: (f32, f32) = (0.1, 0.95);
const CURVY_FLAT_EASE: f32 = 0.05;
/// Shown instead of the remaining time when the length is unknown.
const UNKNOWN_TIME: &str = "--:--";
/// The live dot's size, and its gap to "Live", as a share of the text size.
const LIVE_DOT_EM: f32 = 0.5;

/// Transport: side button size, icon share and disabled alphas (text,
/// tonal fill); gaps and play button glow as shares of the play button
/// size; contrast inks.
const SIDE_BUTTON_SCALE: f32 = 0.74;
const BUTTON_ICON_SCALE: f32 = 0.42;
const PLAY_ICON_SCALE: f32 = 0.4;
const DISABLED_ALPHA: f32 = 0.3;
const DISABLED_FILL_ALPHA: f32 = 0.45;
const BUTTON_HOVER_ALPHA: f32 = 0.08;
const TRANSPORT_GAP_SCALE: f32 = 0.32;
/// The panel hero's play seat side, and the sidebar play button's.
const PLAY_PANEL_PX: f32 = 56.0;
/// The hero play seat's corner share of its side (a rounded square seat,
/// not a pill).
const PLAY_SEAT_RADIUS_FRAC: f32 = 0.28;
const PLAY_SIDEBAR_PX: f32 = 40.0;
/// The gap around the panel's curvy row.
const CONTROL_GAP: f32 = tokens::SM;
/// Empty state: the glyph seat (side, radius, glyph), the gap between its
/// parts, the gap above the title, the hint's width cap and leading.
const EMPTY_SEAT_PX: f32 = 64.0;
const EMPTY_SEAT_RADIUS_PX: f32 = tokens::XL;
const EMPTY_ICON_PX: f32 = 28.0;
const EMPTY_GAP_PX: f32 = 6.0;
const EMPTY_TITLE_GAP_PX: f32 = 8.0;
const EMPTY_HINT_MAX_W_PX: f32 = 260.0;
const EMPTY_HINT_LEADING: f32 = 1.5;

/// Sidebar card: art size / radius, the grouped control block's padding,
/// and how far the card's tonal fill leans toward the art tint (top,
/// bottom).
const SIDE_ART_PX: f32 = 52.0;
const SIDE_ART_RADIUS_PX: f32 = 14.0;
const SIDE_GROUP_PAD_PX: f32 = tokens::SM;
const SIDE_GROUP_RADIUS_PX: f32 = tokens::MD;
const SIDE_TINT: (f32, f32) = (0.55, 0.4);

/// The hero row: as tall as the art, fixed so every track state is the
/// same height.
const HERO_H: f32 = ART;
/// The curvy row: as tall as its side buttons (the line itself is
/// [`CURVY_LINE_H`], centred between them).
const CURVY_H: f32 = PLAY_PANEL_PX * SIDE_BUTTON_SCALE;
/// The playing panel without lyrics: every row has a fixed height (the
/// title clamps to [`TITLE_MAX_LINES`], the hero is the art box).
const PLAYING_H: f32 = PAD * 2.0 + HEAD_H + HEAD_GAP + HERO_H + BLOCK_GAP + CURVY_H;
const EMPTY_H: f32 = 216.0;
/// Panel size changes smaller than this are ignored (no relayout jitter).
const SIZE_EPSILON_PX: f32 = 0.5;
/// A media player's full own volume (MPRIS `1.0`) in percent, for `media volume set`.
const PLAYER_PERCENT: f64 = 100.0;

// ── Timing ───────────────────────────────────────────────────────────────

/// Track-change crossfade of the art theme and backdrop.
const FADE: Duration = Duration::from_millis(650);
/// Panel redraw while something moves (spectrum, crossfade, lyrics, drag).
const LIVE_FRAME: Duration = Duration::from_millis(16);
/// Panel redraw while playing without live audio (waits for capture and
/// ticks the time readouts).
const PLAYING_FRAME: Duration = Duration::from_millis(250);
/// Panel redraw while paused.
const PAUSED_FRAME: Duration = Duration::from_secs(1);
/// Sidebar card redraw while playing (its scrubber and times).
const SIDEBAR_TICK: Duration = Duration::from_secs(1);
/// Between tracks some players publish metadata without a title for a
/// moment: the panel keeps showing the last track of the same player that
/// long instead of collapsing to the empty state and growing back.
const TITLE_GAP_HOLD: Duration = Duration::from_millis(1500);
/// How often the release watchdog checks a closed view.
const RELEASE_CHECK: Duration = Duration::from_secs(2);
/// Panel-only state is freed once its view hasn't rendered for this long.
const RELEASE_AFTER: Duration = Duration::from_secs(5);

// ── Art decoding ─────────────────────────────────────────────────────────

/// Backdrop: decoded cover is shrunk to this many pixels a side, then
/// blurred with this sigma; GPU upscaling reads as a deep gaussian blur.
const BACKDROP_PX: u32 = 56;
const BACKDROP_BLUR_SIGMA: f32 = 5.0;

// ── Art theme ────────────────────────────────────────────────────────────

/// Surface tint from the art's dominant colour: `(lightness, chroma share,
/// chroma cap)` of the top and bottom stops on dark and light themes.
const BG_DARK_TOP: (f32, f32, f32) = (0.27, 0.75, 0.085);
const BG_DARK_BOTTOM: (f32, f32, f32) = (0.165, 0.55, 0.06);
const BG_LIGHT_TOP: (f32, f32, f32) = (0.955, 0.35, 0.04);
const BG_LIGHT_BOTTOM: (f32, f32, f32) = (0.9, 0.5, 0.06);
/// Art glow alpha `(dark, light)`.
const ART_GLOW_ALPHA: (f32, f32) = (0.45, 0.35);

pub(crate) fn send(cx: &mut App, command: MediaCommand) {
    if let Some(service) = hub(cx).read(cx).media_service.clone() {
        service.send(command);
    }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Arabic-script text gets the Arabic face and single-line truncation
/// (wrapped right-to-left runs don't lay out reliably).
fn is_arabic(s: &str) -> bool {
    s.chars().any(|c| matches!(c as u32, 0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF))
}

// ── Shared player snapshot ───────────────────────────────────────────────

/// A display string with its script direction, prepared once per change.
#[derive(Clone)]
struct Label {
    text: SharedString,
    arabic: bool,
}

impl Label {
    fn new(s: &str) -> Self {
        Self { text: SharedString::from(s.to_string()), arabic: is_arabic(s) }
    }
}

/// The followed player as every media view draws it: cloned from the hub
/// only when it changed, with its strings prepared once.
struct Snap {
    state: MediaState,
    title: Label,
    artist: Label,
    album: Label,
    /// Ellipsized title for the bar chip.
    chip_title: SharedString,
    /// Ellipsized player name for the panel head.
    player: SharedString,
    /// The player's (non-symbolic) app icon.
    app_icon: Option<PathBuf>,
}

impl Snap {
    fn new(state: &MediaState, previous: Option<&Snap>) -> Self {
        // Icon lookups touch the icon theme on disk: reuse the previous one
        // while the player is the same.
        let app_icon = match previous {
            Some(p) if p.state.identity == state.identity => p.app_icon.clone(),
            _ => crate::apps::icon_for_app_id(&state.identity, false).filter(|r| !r.symbolic).map(|r| r.path),
        };
        Self {
            title: Label::new(&state.title),
            artist: Label::new(&state.artist),
            album: Label::new(&state.album),
            chip_title: ellipsize(&state.title, CHIP_TITLE_CHARS).into(),
            player: ellipsize(&state.identity, PLAYER_NAME_CHARS).into(),
            app_icon,
            state: state.clone(),
        }
    }

    fn playing(&self) -> bool {
        self.state.status == PlaybackStatus::Playing
    }
}

thread_local! {
    static SNAP: RefCell<Option<Rc<Snap>>> = const { RefCell::new(None) };
}

/// The current player snapshot (any title), refreshed only on change.
fn snapshot(cx: &App) -> Option<Rc<Snap>> {
    let live = hub(cx).read(cx).media.as_ref();
    SNAP.with(|s| {
        let mut s = s.borrow_mut();
        match (live, s.as_ref()) {
            (None, _) => {
                *s = None;
                None
            }
            (Some(l), Some(snap)) if snap.state == *l => Some(snap.clone()),
            (Some(l), prev) => {
                let snap = Rc::new(Snap::new(l, prev.map(|p| &**p)));
                *s = Some(snap.clone());
                Some(snap)
            }
        }
    })
}

/// The snapshot when a track with a title is loaded.
fn playing_snapshot(cx: &App) -> Option<Rc<Snap>> {
    snapshot(cx).filter(|s| !s.state.title.is_empty())
}

/// `[plugins.settings.media] lyrics`, read once per config change.
fn lyrics_enabled(cx: &App) -> bool {
    thread_local! {
        static CACHE: RefCell<Option<(Weak<mandara_config::ShellConfig>, bool)>> = const { RefCell::new(None) };
    }
    let cfg = crate::state::config(cx).read(cx).snapshot();
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        match c.as_ref() {
            Some((seen, on)) if Weak::ptr_eq(seen, &Arc::downgrade(&cfg)) => *on,
            _ => {
                let on = cfg.plugins.setting(ID, "lyrics", true);
                *c = Some((Arc::downgrade(&cfg), on));
                on
            }
        }
    })
}

// ── Art theme ────────────────────────────────────────────────────────────

/// Colours of the panel derived from the artwork (or the shell palette when
/// there is none), already tuned for the current light / dark mode.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct ArtTheme {
    /// Vivid accents (artist text, scrubber, play button, visualizer).
    pub(crate) a: Color,
    pub(crate) b: Color,
    /// Coloured glow under the art and play button.
    pub(crate) glow: Color,
    /// Surface tint gradient (from the dominant colour).
    bg_top: Color,
    bg_bottom: Color,
}

impl ArtTheme {
    fn from_seeds(seeds: &[SeedColor], palette: &MandaraPalette) -> Self {
        let mini = MiniPalette::from_seeds(seeds, palette);
        // The surface takes the art's dominant colour; accents its most
        // chromatic one (MiniPalette's lead) and a hue-distinct partner.
        let dominant = seeds.iter().max_by(|x, y| x.proportion.total_cmp(&y.proportion)).map(|s| s.color).unwrap_or(palette.primary);
        let c = dominant.chroma();
        let stop = |(l, share, cap): (f32, f32, f32)| dominant.with_lightness(l).with_chroma((c * share).min(cap));
        let (bg_top, bg_bottom) = if palette.is_dark { (stop(BG_DARK_TOP), stop(BG_DARK_BOTTOM)) } else { (stop(BG_LIGHT_TOP), stop(BG_LIGHT_BOTTOM)) };
        ArtTheme {
            a: readable(mini.gradient_start, palette),
            b: readable(mini.gradient_end, palette),
            glow: mini.gradient_start.with_alpha(alpha(ART_GLOW_ALPHA, palette)),
            bg_top,
            bg_bottom,
        }
    }

    /// The theme for `state`'s artwork, recomputed only when the artwork
    /// clusters or the palette change (palette extraction is not free and
    /// every media view asks every frame).
    pub(crate) fn of(state: &MediaState, palette: &MandaraPalette) -> Self {
        Self::cached(&state.art_seeds, palette)
    }

    fn cached(seeds: &[SeedColor], palette: &MandaraPalette) -> Self {
        thread_local! {
            static CACHE: RefCell<Option<(Vec<SeedColor>, MandaraPalette, ArtTheme)>> = const { RefCell::new(None) };
        }
        CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if let Some((seen, p, theme)) = c.as_ref()
                && seen.as_slice() == seeds
                && p == palette
            {
                return *theme;
            }
            let theme = Self::from_seeds(seeds, palette);
            *c = Some((seeds.to_vec(), palette.clone(), theme));
            theme
        })
    }

    fn lerp(self, o: ArtTheme, t: f32) -> ArtTheme {
        ArtTheme {
            a: self.a.mix(o.a, t),
            b: self.b.mix(o.b, t),
            glow: self.glow.mix(o.glow, t),
            bg_top: self.bg_top.mix(o.bg_top, t),
            bg_bottom: self.bg_bottom.mix(o.bg_bottom, t),
        }
    }
}

// ── Art decoding & lifetime ──────────────────────────────────────────────

/// Album art decoded once: a square cover at the size it is drawn and,
/// optionally, the blurred backdrop colour field.
#[derive(Default)]
struct ArtImages {
    cover: Option<Arc<RenderImage>>,
    backdrop: Option<Arc<RenderImage>>,
}

/// Decodes `path` once (off the UI thread) into a `cover_px`² cover
/// (centre-cropped like `ObjectFit::Cover`) and, when `blur`, the backdrop.
fn decode_art(path: &Path, cover_px: u32, blur: bool) -> ArtImages {
    let cover_header = (cover_px > 0).then(PreparedImage::new);
    let backdrop_header = blur.then(PreparedImage::new);
    let Ok(decoded) = mandara_theme::material::open_image(path) else { return ArtImages::default() };
    let cover = (cover_px > 0).then(|| decoded.resize_to_fill(cover_px, cover_px, FilterType::Triangle).into_rgba8());
    let small = blur.then(|| decoded.thumbnail(BACKDROP_PX, BACKDROP_PX).into_rgba8());
    drop(decoded);
    let cover = cover_header.zip(cover).map(|(header, pixels)| header.finish(pixels));
    let backdrop = backdrop_header.zip(small).map(|(header, small)| header.finish(image::imageops::blur(&small, BACKDROP_BLUR_SIGMA)));
    ArtImages { cover, backdrop }
}

/// Device pixels for a `logical` px image in `window`.
fn device_px(logical: f32, window: &Window) -> u32 {
    (logical * window.scale_factor()).ceil().max(1.0) as u32
}

/// Frees images from the window's sprite atlas (dropping the `Arc` alone
/// would leave them on the GPU).
fn drop_images(window: &mut Window, images: impl IntoIterator<Item = Arc<RenderImage>>) {
    for image in images {
        let _ = window.drop_image(image);
    }
}

/// Frees a view's panel-only state once it hasn't rendered for
/// [`RELEASE_AFTER`] (the panel closed / the card scrolled away). A single
/// watchdog per view runs only while the view is on screen.
#[derive(Default)]
struct IdleRelease {
    last: Cell<Option<Instant>>,
    window: Cell<Option<AnyWindowHandle>>,
    armed: Cell<bool>,
}

impl IdleRelease {
    fn touch(this: &Rc<Self>, window: &Window, cx: &mut App, release: impl FnOnce(&mut Window) + 'static) {
        this.last.set(Some(Instant::now()));
        this.window.set(Some(window.window_handle()));
        if this.armed.replace(true) {
            return;
        }
        let this = this.clone();
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(RELEASE_CHECK).await;
                if this.last.get().is_none_or(|t| t.elapsed() >= RELEASE_AFTER) {
                    break;
                }
            }
            this.armed.set(false);
            if let Some(handle) = this.window.take() {
                let _ = handle.update(cx, |_, window, _| {
                    release(window);
                    mandara_services::memory::request_trim();
                });
            }
        })
        .detach();
    }
}

/// Per-panel art state: the art-theme crossfade and the decoded cover.
struct Fx {
    from: Option<ArtTheme>,
    to: Option<ArtTheme>,
    since: Instant,
    jobs: jobs::Latest<ArtRequest>,
    cover: Option<Arc<RenderImage>>,
}

impl Fx {
    fn new() -> Self {
        Self { from: None, to: None, since: Instant::now(), jobs: jobs::Latest::default(), cover: None }
    }

    /// The displayed theme, easing toward `target`; `true` while animating.
    fn theme(&mut self, target: ArtTheme) -> (ArtTheme, bool) {
        let t = ease(self.since.elapsed().as_secs_f32() / FADE.as_secs_f32());
        let shown = match (self.from, self.to) {
            (Some(f), Some(to)) => f.lerp(to, t),
            _ => target,
        };
        if self.to != Some(target) {
            self.from = Some(if self.to.is_some() { shown } else { target });
            self.to = Some(target);
            self.since = Instant::now();
            return (shown, true);
        }
        (shown, t < 1.0)
    }

    /// Frees the decoded cover (panel closed); the next open re-decodes.
    fn release(&mut self, window: &mut Window) {
        drop_images(window, self.cover.take());
        self.jobs.clear();
        self.from = None;
        self.to = None;
    }
}

/// The panel cover for `path`: new art is decoded once in the background
/// (the old cover stays until it lands); no art frees the old cover.
fn panel_cover(fx: &Rc<RefCell<Fx>>, path: Option<&Path>, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
    {
        let mut f = fx.borrow_mut();
        if request_art(&mut f.jobs, path, device_px(ART, window), false) && path.is_none() {
            drop_images(window, f.cover.take());
        }
    }
    start_art(fx, window.current_view(), window, cx);
    fx.borrow().cover.clone()
}

/// The physical draw size belongs to the request, so a scale change reloads the cover.
#[derive(Clone, PartialEq)]
struct ArtRequest {
    path: PathBuf,
    cover_px: u32,
    blur: bool,
}

fn request_art(jobs: &mut jobs::Latest<ArtRequest>, path: Option<&Path>, cover_px: u32, blur: bool) -> bool {
    let unchanged = match (jobs.wanted(), path) {
        (Some(old), Some(path)) => old.path == path && old.cover_px == cover_px && old.blur == blur,
        (None, None) => true,
        _ => false,
    };
    if unchanged { return false; }
    jobs.request(path.map(|path| ArtRequest { path: path.to_path_buf(), cover_px, blur }));
    true
}

trait ArtTarget {
    fn jobs(&mut self) -> &mut jobs::Latest<ArtRequest>;
    fn receive(&mut self, images: ArtImages, window: &mut Window);
}

impl ArtTarget for Fx {
    fn jobs(&mut self) -> &mut jobs::Latest<ArtRequest> { &mut self.jobs }

    fn receive(&mut self, images: ArtImages, window: &mut Window) {
        let gone = [std::mem::replace(&mut self.cover, images.cover), images.backdrop];
        drop_images(window, gone.into_iter().flatten());
    }
}

/// A completed worker starts only the most recent request, without keeping its view alive.
fn start_art<T: ArtTarget + 'static>(target: &Rc<RefCell<T>>, view: gpui::EntityId, window: &mut Window, cx: &mut App) {
    let Some(job) = target.borrow_mut().jobs().start() else { return };
    let task = cx.background_executor().spawn(async move {
        let images = job.run(|request| decode_art(&request.path, request.cover_px, request.blur));
        if images.is_none() { mandara_services::memory::request_trim(); }
        (job, images)
    });
    let handle = window.window_handle();
    let weak = Rc::downgrade(target);
    cx.spawn(async move |cx| {
        let (job, mut images) = task.await;
        let Some(target) = weak.upgrade() else {
            drop(images);
            mandara_services::memory::request_trim();
            return;
        };
        if !target.borrow_mut().jobs().finish(&job) {
            drop(images.take());
            mandara_services::memory::request_trim();
        }
        if handle.update(cx, |_, window, cx| {
            if let Some(images) = images {
                target.borrow_mut().receive(images, window);
                cx.notify(view);
            }
            start_art(&target, view, window, cx);
        }).is_err() {
            target.borrow_mut().jobs().clear();
            mandara_services::memory::request_trim();
        }
    }).detach();
}

/// A small decoded cover for the sidebar card (its own size and lifetime).
#[derive(Default)]
pub(crate) struct CoverSlot {
    jobs: jobs::Latest<ArtRequest>,
    image: Option<Arc<RenderImage>>,
}

impl ArtTarget for CoverSlot {
    fn jobs(&mut self) -> &mut jobs::Latest<ArtRequest> { &mut self.jobs }

    fn receive(&mut self, images: ArtImages, window: &mut Window) {
        drop_images(window, std::mem::replace(&mut self.image, images.cover));
    }
}

impl CoverSlot {
    pub(crate) fn get(this: &Rc<RefCell<Self>>, path: Option<&Path>, side: f32, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
        {
            let mut slot = this.borrow_mut();
            if request_art(&mut slot.jobs, path, device_px(side, window), false) && path.is_none() {
                drop_images(window, slot.image.take());
            }
        }
        start_art(this, window.current_view(), window, cx);
        this.borrow().image.clone()
    }

    pub(crate) fn release(&mut self, window: &mut Window) {
        drop_images(window, self.image.take());
        self.jobs.clear();
    }

    /// [`Self::release`] from outside a window update: the cover leaves
    /// every window's atlas.
    fn release_everywhere(&mut self, cx: &mut App) {
        if let Some(image) = self.image.take() {
            cx.drop_image(image, None);
        }
        self.jobs.clear();
    }
}

thread_local! {
    /// The sidebar cards' covers, so closing the sidebar frees them at once
    /// rather than when each card's idle watchdog next looks.
    static SIDE_COVERS: RefCell<Vec<std::rc::Weak<RefCell<CoverSlot>>>> = const { RefCell::new(Vec::new()) };
}

/// The sidebar closed: its cards' covers go now (their views are gone).
fn release_card(cx: &mut App) {
    let covers: Vec<Rc<RefCell<CoverSlot>>> = SIDE_COVERS.with(|c| std::mem::take(&mut *c.borrow_mut()).into_iter().filter_map(|w| w.upgrade()).collect());
    for cover in covers {
        cover.borrow_mut().release_everywhere(cx);
    }
}

// ── Pieces ───────────────────────────────────────────────────────────────

/// The cover in a fixed `side` slot; a themed placeholder until (or
/// unless) a decoded cover is ready, so nothing moves when it lands.
pub(crate) fn art(cover: Option<Arc<RenderImage>>, side: f32, radius: f32, m: &ArtTheme) -> AnyElement {
    match cover {
        // The image itself carries the radius: the slot has no clipping
        // container of its own.
        Some(image) => img(ImageSource::Render(image)).size(px(side)).flex_none().rounded(px(radius)).object_fit(ObjectFit::Cover).into_any_element(),
        None => div()
            .size(px(side))
            .flex_none()
            .rounded(px(radius))
            .bg(oklab_gradient(ANGLE_DIAGONAL_DEG, m.a.with_alpha(ART_PLACEHOLDER_FILL.0), m.b.with_alpha(ART_PLACEHOLDER_FILL.1)))
            .flex()
            .items_center()
            .justify_center()
            .child(icon("music", side * ART_PLACEHOLDER_GLYPH, m.a))
            .into_any_element(),
    }
}

/// Small live level glyph for the header: low / mid / high band averages.
fn level_glyph(bands: &[f32], color: Color) -> impl IntoElement {
    let n = bands.len();
    let level = |k: usize| -> f32 {
        let s = &bands[k * n / LEVEL_BANDS..(k + 1) * n / LEVEL_BANDS];
        if s.is_empty() { 0.0 } else { s.iter().sum::<f32>() / s.len() as f32 }
    };
    div().h(px(LEVEL_H_PX)).flex().items_end().gap(px(LEVEL_GAP_PX)).children((0..LEVEL_BANDS).map(move |k| {
        let v = level(k).clamp(0.0, 1.0).sqrt();
        div().w(px(LEVEL_BAR_W_PX)).h(px((LEVEL_H_PX * (LEVEL_FLOOR + (1.0 - LEVEL_FLOOR) * v)).max(LEVEL_MIN_PX))).rounded_full().bg(color.hsla())
    }))
}

/// The panel's header: the player's glyph seat, its name and playback
/// status, and the live level meter while sound is playing.
fn head(snap: &Snap, bands: Option<&[f32]>, m: &ArtTheme, palette: &MandaraPalette) -> impl IntoElement {
    let playing = snap.playing();
    let (status, status_icon) = match snap.state.status {
        PlaybackStatus::Playing => (t("Now playing"), "play"),
        PlaybackStatus::Paused => (t("Paused"), "pause"),
        PlaybackStatus::Stopped => (t("Stopped"), "stop"),
    };
    let accent = readable(palette.primary, palette);
    let status_ink = if playing { m.a } else { palette.on_surface_variant };
    div()
        .h(px(HEAD_H))
        .row()
        .items_center()
        .gap(px(HEAD_ROW_GAP_PX))
        .child(
            div()
                .size(px(HEAD_SEAT_PX))
                .flex_none()
                .rounded(px(crate::style::radius(HEAD_SEAT_RADIUS_PX)))
                .bg(palette.primary_container.hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(match &snap.app_icon {
                    Some(path) => img(path.clone()).size(px(PLAYER_ICON_PX)).object_fit(ObjectFit::Contain).into_any_element(),
                    None => icon("music", HEAD_SEAT_GLYPH_PX, accent).into_any_element(),
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(HEAD_TITLE_GAP_PX))
                .child(
                    div()
                        .text_size(px(text::TITLE))
                        .line_height(px(HEAD_TITLE_LINE_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .whitespace_nowrap()
                        .truncate()
                        .child(snap.player.clone()),
                )
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(STATUS_GAP_PX))
                        .line_height(px(HEAD_STATUS_LINE_PX))
                        .child(icon(status_icon, STATUS_ICON_PX, status_ink))
                        .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface_variant.hsla()).child(status)),
                ),
        )
        .when_some(bands.filter(|_| playing), |el, b| {
            el.child(
                div()
                    .h(px(LEVEL_CHIP_H_PX))
                    .px(px(LEVEL_CHIP_PAD_PX))
                    .flex_none()
                    .rounded_full()
                    .bg(palette.surface_container_high.hsla())
                    .flex()
                    .items_center()
                    .child(level_glyph(b, m.a)),
            )
        })
}

fn script_text(label: &Label, arabic_font: &SharedString) -> gpui::Div {
    let el = div().min_w(px(0.0)).child(label.text.clone());
    if label.arabic { el.font_family(arabic_font.clone()).truncate() } else { el }
}

/// The panel's one hero, plain (the end4 player card's shape): the square
/// artwork beside the track's identity and its time, with the big play
/// seat at the end. No card, no backdrop — the row is as tall as the art
/// whatever the metadata.
fn hero(snap: &Snap, cover: Option<Arc<RenderImage>>, m: &ArtTheme, palette: &MandaraPalette, arabic: &SharedString) -> impl IntoElement {
    let rtl_title = snap.title.arabic;
    let state = &snap.state;
    let seat = PLAY_PANEL_PX;
    let time_row = if state.is_live() {
        live_label(text::BODY_S, palette)
    } else {
        let now = Instant::now();
        let elapsed = format_duration(state.position_now(now).as_secs());
        let length = state.length.map_or_else(|| UNKNOWN_TIME.to_string(), |len| format_duration(len.as_secs()));
        div()
            .ltr_row()
            .items_center()
            .gap(px(ALBUM_GAP_PX))
            .font_features(tabular_nums())
            .text_size(px(text::BODY_S))
            .text_color(palette.on_surface_variant.hsla())
            .child(ltr_isolate(&elapsed))
            .child(div().child("/"))
            .child(ltr_isolate(&length))
            .into_any_element()
    };
    div()
        .row()
        .items_center()
        .gap(px(HERO_GAP_PX))
        .child(art(cover, ART, crate::style::radius(ART_RADIUS_PX), m))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(INFO_TEXT_GAP_PX))
                .child(
                    script_text(&snap.title, arabic)
                        .text_size(px(TITLE_PX))
                        .line_height(px(if rtl_title { TITLE_LINE_RTL_PX } else { TITLE_LINE_PX }))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .when(!rtl_title, |el| el.line_clamp(TITLE_MAX_LINES).text_ellipsis()),
                )
                .when(!snap.state.artist.is_empty(), |el| {
                    el.child(script_text(&snap.artist, arabic).text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(m.a.hsla()).truncate())
                })
                .when(!snap.state.album.is_empty(), |el| {
                    el.child(
                        div()
                            .row()
                            .items_center()
                            .gap(px(ALBUM_GAP_PX))
                            .min_w(px(0.0))
                            .child(icon("disk", ALBUM_ICON_PX, palette.on_surface_variant.with_alpha(ALBUM_ICON_ALPHA)))
                            .child(script_text(&snap.album, arabic).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate()),
                    )
                })
                .child(time_row),
        )
        .child(
            div()
                .id("media-play")
                .size(px(seat))
                .flex_none()
                .rounded(px(crate::style::radius(seat * PLAY_SEAT_RADIUS_FRAC)))
                // The M3E filled button: flat accent, no gradient or glow.
                .bg(palette.primary.hsla())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(palette.primary.mix(palette.on_primary, BUTTON_HOVER_ALPHA).hsla()))
                .child(icon(if snap.playing() { "pause" } else { "play" }, seat * PLAY_ICON_SCALE, palette.on_primary))
                .on_click(|_, _, cx| send(cx, MediaCommand::PlayPause)),
        )
}

/// The scrubber's elapsed / remaining labels, formatted only when the
/// displayed second changes.
#[derive(Default)]
struct ScrubLabels {
    elapsed: Cached<u64>,
    remaining: Cached<Option<u64>>,
}

/// Seek scrubber: click or drag (the knob previews while dragging; the seek
/// is sent on release).
fn scrubber(
    id: &'static str,
    state: &MediaState,
    m: &ArtTheme,
    palette: &MandaraPalette,
    drag: Rc<ScrubState>,
    labels: &RefCell<ScrubLabels>,
    compact: bool,
) -> AnyElement {
    if state.is_live() {
        // No progress, no times: a live stream only says it's live.
        let row = if compact { KNOB_PX.0 } else { KNOB_PX.1 } + KNOB_HEADROOM_PX;
        return div().w_full().h_full().min_h(px(row)).flex().items_center().justify_center().child(live_label(text::LABEL, palette)).into_any_element();
    }
    let now = Instant::now();
    let length = state.length;
    let seekable = state.can_seek && length.is_some();
    let frac = drag.drag.get().filter(|_| seekable).unwrap_or_else(|| state.progress(now));
    let shown_pos = match (drag.drag.get(), length) {
        (Some(t), Some(len)) if seekable => len.mul_f32(t),
        _ => state.position_now(now),
    };
    let bounds = drag.clone();
    let pick = {
        let drag = drag.clone();
        move |x: gpui::Pixels| drag.fraction(x)
    };
    let (pick_down, pick_move, pick_up, pick_out) = (pick.clone(), pick.clone(), pick.clone(), pick);
    let (d_down, d_move, d_up, d_out) = (drag.clone(), drag.clone(), drag.clone(), drag);
    let commit = move |t: f32, cx: &mut App| {
        if let (Some(len), true) = (length, seekable) {
            send(cx, MediaCommand::SeekTo(len.mul_f32(t)));
        }
    };
    let pick_size = |(small, big): (f32, f32)| if compact { small } else { big };
    let track_h = pick_size(TRACK_H_PX);
    let knob = pick_size(KNOB_PX);
    let knob_color = if palette.is_dark { Color::oklch(KNOB_DARK.0, KNOB_DARK.1, m.a.hue()) } else { Color::oklch(KNOB_LIGHT_L, 0.0, 0.0) };
    let (elapsed, remaining) = {
        let mut l = labels.borrow_mut();
        let elapsed = l.elapsed.get(shown_pos.as_secs(), |s| format_duration(*s));
        let remaining = l.remaining.get(length.map(|len| len.saturating_sub(shown_pos).as_secs()), |r| match r {
            Some(r) => format!("-{}", format_duration(*r)),
            None => UNKNOWN_TIME.into(),
        });
        (elapsed, remaining)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(pick_size(SCRUB_LABEL_GAP_PX)))
        .child(
            div()
                .id(id)
                .relative()
                .h(px(knob + KNOB_HEADROOM_PX))
                .flex()
                .items_center()
                .when(seekable, |el| el.cursor_pointer())
                .child(
                    div()
                        .w_full()
                        .h(px(track_h))
                        .rounded_full()
                        // A wash, not a container tone: the track sits on
                        // cards and pods of both tones (panel and sidebar).
                        .bg(wash(WASH_STRONG, palette).hsla())
                        .child(div().h_full().w(gpui::relative(frac)).min_w(px(track_h)).rounded_full().bg(oklab_gradient(ANGLE_RIGHT_DEG, m.a, m.b))),
                )
                .when(length.is_some(), |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(gpui::relative(frac))
                            .ml(px(-knob / 2.0))
                            .size(px(knob))
                            .rounded_full()
                            .bg(knob_color.hsla())
                            .shadow(vec![
                                glow(m.b.with_alpha(KNOB_GLOW.0), KNOB_GLOW.1, 0.0, 0.0),
                                glow(Color::oklch(0.0, 0.0, 0.0).with_alpha(KNOB_SHADOW.0), KNOB_SHADOW.1, 0.0, KNOB_SHADOW.2),
                            ]),
                    )
                })
                .child(canvas(move |b, _, _| bounds.bounds.set(b), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
                .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, _| {
                    if seekable {
                        d_down.drag.set(Some(pick_down(e.position.x)));
                        window.refresh();
                    }
                })
                .on_mouse_move(move |e: &MouseMoveEvent, window, _| {
                    if d_move.drag.get().is_some() && e.pressed_button == Some(MouseButton::Left) {
                        d_move.drag.set(Some(pick_move(e.position.x)));
                        window.refresh();
                    }
                })
                .on_mouse_up(MouseButton::Left, move |e: &MouseUpEvent, _, cx| {
                    if d_up.drag.take().is_some() {
                        commit(pick_up(e.position.x), cx);
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |e: &MouseUpEvent, _, cx| {
                    if d_out.drag.take().is_some() {
                        commit(pick_out(e.position.x), cx);
                    }
                }),
        )
        .child(
            div()
                // The times read left to right in every language, like the
                // track they belong to.
                .ltr_row()
                .justify_between()
                .font_features(tabular_nums())
                .line_height(px(text::LABEL + TIME_LINE_EXTRA_PX))
                .text_size(px(text::LABEL))
                .text_color(palette.on_surface_variant.hsla())
                .child(ltr_isolate(&elapsed))
                .child(ltr_isolate(&remaining)),
        )
        .into_any_element()
}

/// The panel's curvy row: previous, the curvy seek line, next. The line is
/// Material 3 Expressive's wavy progress indicator made seekable — the
/// played portion a sine wave in the theme accent (flattened near empty
/// and full), then a gap, the straight track and its stop dot — click or
/// drag seeks, sent on release. It shows position, not levels: the
/// visualizer wave lives in the bar and dock pills.
fn curvy_row(state: &MediaState, palette: &MandaraPalette, drag: Rc<ScrubState>) -> AnyElement {
    let now = Instant::now();
    let length = state.length;
    let seekable = state.can_seek && length.is_some();
    let frac = if length.is_some() { drag.drag.get().filter(|_| seekable).unwrap_or_else(|| state.progress(now)) } else { 0.0 };
    let accent = palette.primary;
    let track = wash(WASH_STRONG, palette);
    let bounds = drag.clone();
    let pick = {
        let drag = drag.clone();
        move |x: gpui::Pixels| drag.fraction(x)
    };
    let (pick_down, pick_move, pick_up, pick_out) = (pick.clone(), pick.clone(), pick.clone(), pick);
    let (d_down, d_move, d_up, d_out) = (drag.clone(), drag.clone(), drag.clone(), drag);
    let commit = move |t: f32, cx: &mut App| {
        if let (Some(len), true) = (length, seekable) {
            send(cx, MediaCommand::SeekTo(len.mul_f32(t)));
        }
    };
    let side = PLAY_PANEL_PX * SIDE_BUTTON_SCALE;
    div()
        .row()
        .items_center()
        .gap(px(CONTROL_GAP))
        .child(transport_button("media-prev", "previous", side, state.can_go_previous, palette, MediaCommand::Previous))
        .child(
            div()
                .id("media-curvy")
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .h(px(CURVY_LINE_H))
                .flex()
                .items_center()
                .when(seekable, |el| el.cursor_pointer())
                .child(
                    canvas(
                        move |b, _, _| bounds.bounds.set(b),
                        move |b, _, window, _| {
                            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
                            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                            if w <= 0.0 || h <= 0.0 {
                                return;
                            }
                            // The wavy indicator, drawn for a track this wide:
                            // the shared wavelength (a share of the height)
                            // is too long here — one partial cycle reads as a
                            // dip, not a wave — so cycles count across the
                            // width instead. Amplitude flattens near empty
                            // and full, as Material's does.
                            let stroke = CURVY_STROKE_PX;
                            let cy = y0 + h / 2.0;
                            let ease = |v: f32| v.clamp(0.0, 1.0);
                            let amp = stroke * CURVY_AMP_STROKES * ease((frac - CURVY_FLAT.0) / CURVY_FLAT_EASE) * ease((CURVY_FLAT.1 - frac) / CURVY_FLAT_EASE);
                            let end_x = x0 + w * frac;
                            if frac > 0.0 && end_x > x0 {
                                let steps = ((end_x - x0) / WAVE_STEP_PX).ceil().max(1.0) as usize;
                                let mut pb = gpui::PathBuilder::stroke(px(stroke));
                                for i in 0..=steps {
                                    let x = x0 + (end_x - x0) * i as f32 / steps as f32;
                                    let y = cy + amp * (std::f32::consts::TAU * CURVY_WAVE_CYCLES * (x - x0) / w).sin();
                                    let p = point(px(x), px(y));
                                    if i == 0 { pb.move_to(p) } else { pb.line_to(p) }
                                }
                                if let Ok(path) = pb.build() {
                                    window.paint_path(path, accent.hsla());
                                }
                                // Round caps (the stroke builder has none):
                                // a disc of the stroke's diameter at each end.
                                let r = stroke / 2.0;
                                for ex in [x0, end_x] {
                                    let ey = cy + amp * (std::f32::consts::TAU * CURVY_WAVE_CYCLES * (ex - x0) / w).sin();
                                    let cap = gpui::Bounds::new(point(px(ex - r), px(ey - r)), size(px(stroke), px(stroke)));
                                    window.paint_quad(gpui::fill(cap, accent.hsla()).corner_radii(px(r)));
                                }
                            }
                            if frac < CURVY_FLAT.1 {
                                let tx = if frac > 0.0 { end_x + w * CURVY_GAP_FRAC } else { x0 };
                                if tx < x0 + w {
                                    let th = stroke * CURVY_TRACK_FRAC;
                                    let track_bounds = gpui::Bounds::new(point(px(tx), px(cy - th / 2.0)), size(px(x0 + w - tx), px(th)));
                                    window.paint_quad(gpui::fill(track_bounds, track.hsla()).corner_radii(px(th / 2.0)));
                                    let d = stroke * CURVY_DOT_FRAC;
                                    let r = d / 2.0;
                                    let dot = gpui::Bounds::new(point(px(x0 + w - d), px(cy - r)), size(px(d), px(d)));
                                    window.paint_quad(gpui::fill(dot, accent.hsla()).corner_radii(px(r)));
                                }
                            }
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
                .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, _| {
                    if seekable {
                        d_down.drag.set(Some(pick_down(e.position.x)));
                        window.refresh();
                    }
                })
                .on_mouse_move(move |e: &MouseMoveEvent, window, _| {
                    if d_move.drag.get().is_some() && e.pressed_button == Some(MouseButton::Left) {
                        d_move.drag.set(Some(pick_move(e.position.x)));
                        window.refresh();
                    }
                })
                .on_mouse_up(MouseButton::Left, move |e: &MouseUpEvent, _, cx| {
                    if d_up.drag.take().is_some() {
                        commit(pick_up(e.position.x), cx);
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |e: &MouseUpEvent, _, cx| {
                    if d_out.drag.take().is_some() {
                        commit(pick_out(e.position.x), cx);
                    }
                }),
        )
        .child(transport_button("media-next", "next", side, state.can_go_next, palette, MediaCommand::Next))
        .into_any_element()
}

/// "Live" with a coral dot, in place of a live stream's progress and times
/// (the media panel, the sidebar and the now-playing card).
pub(crate) fn live_label(size: f32, palette: &MandaraPalette) -> AnyElement {
    let dot = size * LIVE_DOT_EM;
    div()
        .flex()
        .items_center()
        .gap(px(dot))
        .text_size(px(size))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette.on_surface_variant.hsla())
        .child(div().flex_none().size(px(dot)).rounded_full().bg(readable(palette.urgent_coral, palette).hsla()))
        .child(t("Live"))
        .into_any_element()
}

/// A secondary transport action: a tonal icon pill beside the filled play
/// button (a flat wash when the player can't do it).
fn transport_button(id: &'static str, icon_name: &'static str, side: f32, enabled: bool, palette: &MandaraPalette, command: MediaCommand) -> impl IntoElement {
    let fg = if enabled { palette.on_surface } else { palette.on_surface.with_alpha(DISABLED_ALPHA) };
    use crate::components::buttons::{Ink, designed};
    let fill = palette.surface_container_high.with_alpha(if enabled { 1.0 } else { DISABLED_FILL_ALPHA });
    let hover = palette.surface_container_high.mix(palette.on_surface, BUTTON_HOVER_ALPHA);
    // Disabled it shows no hover (a clear one in the designed shapes).
    let ink = Ink { bg: Some(fill), hover: if enabled { hover } else { hover.with_alpha(0.0) }, outline: None };
    let el = div().id(id).size(px(side)).flex_none();
    designed(el, id, side, true, ink, Some(palette), move |el| {
        let el = el.rounded_full().bg(fill.hsla());
        if enabled { el.hover(move |s| s.bg(hover.hsla())) } else { el }
    })
    .flex()
    .items_center()
    .justify_center()
    .when(enabled, |el| el.cursor_pointer())
    .child(icon(icon_name, side * BUTTON_ICON_SCALE, fg))
    .on_click(move |_, _, cx| {
        if enabled {
            send(cx, command.clone());
        }
    })
}

/// Which transport row (their element ids must differ).
#[derive(Copy, Clone)]
pub(crate) enum Transport {
    Sidebar,
    /// The desktop now-playing card.
    Card,
}

pub(crate) fn transport(which: Transport, state: &MediaState, palette: &MandaraPalette, big: f32) -> impl IntoElement {
    let playing = state.status == PlaybackStatus::Playing;
    let (prev_id, play_id, next_id) = match which {
        Transport::Sidebar => ("media-prev-s", "media-play-s", "media-next-s"),
        Transport::Card => ("media-prev-c", "media-play-c", "media-next-c"),
    };
    div()
        // Media transport keeps its physical order in every language.
        .ltr_row()
        .items_center()
        .justify_center()
        .gap(px(big * TRANSPORT_GAP_SCALE))
        .child(transport_button(prev_id, "previous", big * SIDE_BUTTON_SCALE, state.can_go_previous, palette, MediaCommand::Previous))
        .child(
            div()
                .id(play_id)
                .size(px(big))
                .flex_none()
                .rounded_full()
                // The M3E filled button: flat accent, no gradient or glow.
                .bg(palette.primary.hsla())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(palette.primary.mix(palette.on_primary, BUTTON_HOVER_ALPHA).hsla()))
                .child(icon(if playing { "pause" } else { "play" }, big * PLAY_ICON_SCALE, palette.on_primary))
                .on_click(|_, _, cx| send(cx, MediaCommand::PlayPause)),
        )
        .child(transport_button(next_id, "next", big * SIDE_BUTTON_SCALE, state.can_go_next, palette, MediaCommand::Next))
}

// ── The mini now-playing pill ─────────────────────────────────────────────
//
// One compact pill for the bar item and the dock chip: the round artwork
// at the start, the transport at the end, on a plain tonal fill (no
// artwork backdrop — the art and the accent wave carry the colour, like
// the panel's liquid-wave strip). The bar adds its optional title between
// the art and the transport; the dock leaves the air to a spacer. The
// transport buttons own their clicks: they stop every press from reaching
// the bar chip (which opens the panel) or the dock tile (which toggles
// playback and drags).

/// The pill's plain fill and the ink that reads on it.
fn mini_tones(palette: &MandaraPalette) -> (Color, Color) {
    (palette.surface_container_high, palette.on_surface)
}

/// One mini transport glyph: borderless, with a state-layer wash on hover
/// and press, dimmed when the player can't do it.
fn mini_button(id: &'static str, glyph: &'static str, side: f32, enabled: bool, ink: Color, command: MediaCommand) -> impl IntoElement {
    let fg = if enabled { ink } else { ink.with_alpha(DISABLED_ALPHA) };
    div()
        .id(id)
        .size(px(side))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |el| {
            el.cursor_pointer()
                .hover(move |s| s.bg(ink.with_alpha(MINI_HOVER_ALPHA).hsla()))
                .active(move |s| s.bg(ink.with_alpha(MINI_PRESS_ALPHA).hsla()))
        })
        .child(icon(glyph, side * MINI_GLYPH_FRAC, fg))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            if enabled {
                send(cx, command.clone());
            }
        })
}

/// Previous, play / pause, next in physical order at `side` a button.
fn mini_transport(state: &MediaState, ink: Color, side: f32, gap: f32, ids: (&'static str, &'static str, &'static str)) -> impl IntoElement {
    let playing = state.status == PlaybackStatus::Playing;
    div()
        .ltr_row()
        .items_center()
        .gap(px(gap))
        .child(mini_button(ids.0, "previous", side, state.can_go_previous, ink, MediaCommand::Previous))
        .child(mini_button(ids.1, if playing { "pause" } else { "play" }, side, true, ink, MediaCommand::PlayPause))
        .child(mini_button(ids.2, "next", side, state.can_go_next, ink, MediaCommand::Next))
}

/// What the mini pill's wave is drawn from: the live spectrum bands
/// (`None` = paused / silent / no capture) and the pill wave's own
/// smoothing (Studio → Audio & media → Visualizer), read by the caller.
#[derive(Copy, Clone)]
pub(crate) struct MiniLevels {
    pub bands: Option<[f32; mandara_services::spectrum::BANDS]>,
    pub smoothing: f32,
}

/// `[plugins.settings.media] pill_wave_smoothing`, clamped to the
/// visualizer's range: how calmly the pill wave follows the music.
pub(crate) fn mini_wave_smoothing(cx: &App) -> f32 {
    crate::state::config(cx)
        .read(cx)
        .snapshot()
        .plugins
        .setting::<f64>(ID, "pill_wave_smoothing", f64::from(WAVE_SMOOTHING_DEFAULT))
        .clamp(0.0, f64::from(WAVE_SMOOTHING_MAX)) as f32
}

/// `[plugins.settings.media] bar_pill_stretch`, clamped: how long the bar
/// pill stretches between its art and its transport (in pill thicknesses;
/// 0 packs it compact).
fn bar_pill_stretch(cx: &App) -> f32 {
    crate::state::config(cx)
        .read(cx)
        .snapshot()
        .plugins
        .setting::<f64>(ID, "bar_pill_stretch", f64::from(BAR_PILL_STRETCH_DEFAULT))
        .clamp(0.0, f64::from(BAR_PILL_STRETCH_MAX)) as f32
}

/// The pill wave's smoothed levels between frames (its own state, so the
/// bar and dock pills never fight the panel visualizer's).
struct MiniWaveLive {
    levels: Vec<f32>,
    scratch: Vec<f32>,
    last: Option<Instant>,
}

thread_local! {
    static MINI_WAVE: RefCell<MiniWaveLive> = const { RefCell::new(MiniWaveLive { levels: Vec::new(), scratch: Vec::new(), last: None }) };
}

/// `bands` resampled to the wave's columns and smoothed with the real
/// frame interval (empty while silent — the resting baseline, never
/// fake motion).
fn mini_wave_levels(wave: &MiniLevels) -> Vec<f32> {
    MINI_WAVE.with(|live| {
        let mut live = live.borrow_mut();
        let MiniWaveLive { levels, scratch, last } = &mut *live;
        match &wave.bands {
            None => {
                levels.clear();
                *last = None;
            }
            Some(bands) => {
                let now = Instant::now();
                let dt = last.map_or(1.0 / WAVE_REFERENCE_HZ, |t| now.saturating_duration_since(t).as_secs_f32());
                *last = Some(now);
                super::visualizer::resample_into(bands, WAVE_COLS, scratch);
                super::visualizer::smooth_dt(levels, scratch, wave.smoothing, dt);
            }
        }
        levels.clone()
    })
}

/// Smooth sample of `levels` at fractional index `x`: the panel wave's
/// Catmull-Rom spline through the levels, so the pill wave curves like
/// water instead of joining the columns with straight segments.
fn mini_wave_at(levels: &[f32], x: f32) -> f32 {
    if levels.is_empty() {
        0.0
    } else {
        super::visualizer::spline(levels, x)
    }
}

/// The wave band's top edge at `x_frac` across the pill: `(y, level)`,
/// the level after the perceptual curve.
fn mini_wave_top(levels: &[f32], x_frac: f32, shift: f32, scale: f32, y0: f32, h: f32) -> (f32, f32) {
    let rest = h * WAVE_REST_FRAC;
    let rise = h * WAVE_MAX_FRAC * scale;
    let at = if levels.is_empty() { 0.0 } else { x_frac * (levels.len() - 1) as f32 + shift };
    let v = mini_wave_at(levels, at).powf(WAVE_GAMMA);
    (y0 + h - rest - (rise - rest).max(0.0) * v, v)
}

/// The pill's bottom wave, live: a filled band along the pill's end whose
/// top edge follows the audio levels — an echo layer behind the front
/// one, both solid fills in the artwork's accents, layered under the art
/// and transport on the plain fill. Silence (no bands) draws the thin
/// resting band.
fn mini_waves(wave: &MiniLevels, accent: Color) -> AnyElement {
    let levels = mini_wave_levels(wave);
    let front = accent.with_alpha(WAVE_FRONT_ALPHA);
    let back = accent.with_alpha(WAVE_BACK_ALPHA);
    canvas(move |_, _, _| {}, move |b, _, window, _| {
        let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let mut layer = |scale: f32, shift: f32, color: Color| {
            let steps = (w / WAVE_STEP_PX).ceil().max(1.0) as usize;
            let mut pb = gpui::PathBuilder::fill();
            for i in 0..=steps {
                let xf = i as f32 / steps as f32;
                let (y, _) = mini_wave_top(&levels, xf, shift, scale, y0, h);
                let p = point(px(x0 + w * xf), px(y));
                if i == 0 { pb.move_to(p) } else { pb.line_to(p) }
            }
            pb.line_to(point(px(x0 + w), px(y0 + h)));
            pb.line_to(point(px(x0), px(y0 + h)));
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, color.hsla());
            }
        };
        if !levels.is_empty() {
            layer(WAVE_ECHO_SCALE, WAVE_ECHO_SHIFT, back);
        }
        layer(1.0, 0.0, front);
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The horizontal mini pill, `cross` thick: round art, an optional title,
/// then the transport. `width` fixes the pill (the dock's slot, its air
/// going to a flexible spacer before the transport); without it the
/// pill is as wide as its content plus `spacer` of fixed air (the bar,
/// stretched — its width still grows for the optional title).
pub(crate) fn mini_pill(
    state: &MediaState,
    cover: Option<Arc<RenderImage>>,
    m: &ArtTheme,
    palette: &MandaraPalette,
    cross: f32,
    width: Option<f32>,
    title: Option<SharedString>,
    ids: (&'static str, &'static str, &'static str),
    wave: &MiniLevels,
    spacer: Option<f32>,
) -> AnyElement {
    let (fill, ink) = mini_tones(palette);
    let pad = cross * MINI_PAD_FRAC;
    let art_side = cross * MINI_ART_FRAC;
    let btn = cross * MINI_BTN_FRAC;
    div()
        .h(px(cross))
        .when_some(width, |el, w| el.w(px(w)))
        .rounded_full()
        .overflow_hidden()
        .bg(fill.hsla())
        .shadow(rim(palette))
        .relative()
        .flex()
        .items_center()
        .px(px(pad))
        .gap(px(cross * MINI_GAP_FRAC))
        .child(mini_waves(wave, palette.primary))
        .child(art(cover, art_side, art_side / 2.0, m))
        .when_some(title, |el, title| {
            el.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .max_w(px(MINI_TITLE_MAX_W_PX))
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(ink.hsla())
                    .child(title),
            )
        })
        .when(width.is_some(), |el| el.child(div().flex_1().min_w(px(0.0))))
        .when_some(spacer, |el, w| el.child(div().w(px(w)).flex_none()))
        .child(mini_transport(state, ink, btn, cross * MINI_BTN_GAP_FRAC, ids))
        .into_any_element()
}

/// The mini pill down a side bar: the same pill stood on end — round art
/// over the transport, `cross` wide.
pub(crate) fn mini_pill_column(
    state: &MediaState,
    cover: Option<Arc<RenderImage>>,
    m: &ArtTheme,
    palette: &MandaraPalette,
    cross: f32,
    ids: (&'static str, &'static str, &'static str),
    wave: &MiniLevels,
) -> AnyElement {
    let (fill, ink) = mini_tones(palette);
    let pad = cross * MINI_PAD_FRAC;
    let art_side = cross * MINI_ART_FRAC;
    let btn = cross - pad * 2.0;
    let playing = state.status == PlaybackStatus::Playing;
    div()
        .w(px(cross))
        .rounded_full()
        .overflow_hidden()
        .bg(fill.hsla())
        .shadow(rim(palette))
        .relative()
        .flex()
        .flex_col()
        .items_center()
        .p(px(pad))
        .gap(px(cross * MINI_BTN_GAP_FRAC))
        .child(mini_waves(wave, palette.primary))
        .child(art(cover, art_side, art_side / 2.0, m))
        .child(mini_button(ids.0, "previous", btn, state.can_go_previous, ink, MediaCommand::Previous))
        .child(mini_button(ids.1, if playing { "pause" } else { "play" }, btn, true, ink, MediaCommand::PlayPause))
        .child(mini_button(ids.2, "next", btn, state.can_go_next, ink, MediaCommand::Next))
        .into_any_element()
}

/// The bar pill's thickness: the room across the bar's chips, beside a
/// side bar the side bar's own room, so the pill fills its chip exactly.
fn bar_pill_cross(cfg: &mandara_config::ShellConfig, vertical: bool) -> f32 {
    let m = if vertical && !cfg.bar.position.is_vertical() {
        crate::bar::side::metrics(cfg, false, 1.0)
    } else {
        crate::bar::layout::Metrics::of(cfg, 1.0)
    };
    (m.height - 2.0 * m.chip_inset()).max(1.0)
}

fn empty(p: &PanelCx, palette: &MandaraPalette, idle_player: Option<&str>) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let seat = div()
        .size(px(EMPTY_SEAT_PX))
        .flex_none()
        .rounded(px(crate::style::radius(EMPTY_SEAT_RADIUS_PX)))
        .bg(palette.primary_container.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon("music", EMPTY_ICON_PX, accent));
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(EMPTY_GAP_PX))
        .child(reveal(p, 0, seat))
        .child(reveal(
            p,
            1,
            div().mt(px(EMPTY_TITLE_GAP_PX)).text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("Nothing playing")),
        ))
        .child(reveal(
            p,
            2,
            div()
                .max_w(px(EMPTY_HINT_MAX_W_PX))
                .text_center()
                .text_size(px(text::BODY_S))
                .line_height(gpui::relative(EMPTY_HINT_LEADING))
                .text_color(palette.on_surface_variant.hsla())
                .child(match idle_player {
                    Some(name) => tf("{name} is idle — start something to see it here", &[("name", &name)]),
                    None => t("Play music or video in any MPRIS player").to_string(),
                }),
        ))
        .into_any_element()
}

fn active_audio(p: &PanelCx, palette: &MandaraPalette, bands: &[f32], cx: &App) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let accent_end = readable(palette.secondary, palette);
    div()
        .size_full()
        .p(px(PAD))
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(HEAD_GAP))
        .child(reveal(
            p,
            0,
            div()
                .row()
                .items_center()
                .gap(px(HEAD_ROW_GAP_PX))
                .child(
                    div()
                        .size(px(HEAD_SEAT_PX))
                        .flex_none()
                        .rounded(px(crate::style::radius(HEAD_SEAT_RADIUS_PX)))
                        .bg(palette.primary_container.hsla())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("volume-high", HEAD_SEAT_GLYPH_PX, accent)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(EMPTY_GAP_PX))
                        .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("Live audio")))
                        .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(t("Visualizing sound from apps and games"))),
                ),
        ))
        .child(reveal(p, 1, spectrum_strip(bands, None, accent, accent_end, palette, cx)))
        .into_any_element()
}

/// The live spectrum in a nested tonal pill (its resting baseline when
/// nothing is playing).
fn spectrum_strip(bands: &[f32], art: Option<ImageSource>, from: Color, to: Color, palette: &MandaraPalette, cx: &App) -> AnyElement {
    use crate::style::ClipRounded as _;
    div()
        .h(px(VIZ_H))
        .w_full()
        .px(px(VIZ_PAD_X_PX))
        .rounded(px(crate::style::radius(VIZ_RADIUS_PX)))
        .clip_rounded()
        .bg(palette.surface_container_high.hsla())
        .flex()
        .items_center()
        .child(super::visualizer::media_visualizer(bands, art, from, to, palette, VIZ_H, cx))
        .into_any_element()
}

/// A full-bleed layer cut to the panel's rounded silhouette.
fn layer(shape: PanelShape) -> gpui::Div {
    shape.clip(div().absolute().top_0().left_0().size_full())
}

/// What the panel is showing, as far as its size is concerned.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum PanelState {
    /// No player, or one with nothing loaded.
    Empty,
    /// A track (whatever of its metadata, art or lyrics has arrived).
    Track,
}

/// The panel's height. It depends only on whether a track is shown and
/// on the lyrics setting (`Some(rows)` when lyrics are on) — never on the
/// track's metadata, its art, the playback status or the lyrics lookup —
/// so a track change, late metadata or a press on play / pause never
/// resizes the panel under the pointer.
fn panel_height(state: PanelState, lyrics_rows: Option<u32>) -> f32 {
    match state {
        PanelState::Empty => EMPTY_H,
        PanelState::Track => PLAYING_H + lyrics_rows.map_or(0.0, |rows| LYRICS_GAP + lyrics_view::pane_height(rows)),
    }
}

/// Holds the last titled track over a brief title gap of the same player
/// ([`TITLE_GAP_HOLD`]).
#[derive(Default)]
struct TitleGap {
    last: Option<Rc<Snap>>,
    since: Option<Instant>,
}

impl TitleGap {
    /// The snapshot to draw (`None`: the empty state), and how long a held
    /// track stays up unless a title arrives first.
    fn resolve(&mut self, live: Option<Rc<Snap>>, now: Instant) -> (Option<Rc<Snap>>, Option<Duration>) {
        match live {
            Some(snap) if !snap.state.title.is_empty() => {
                self.last = Some(snap.clone());
                self.since = None;
                (Some(snap), None)
            }
            live => {
                let same_player = match (&live, &self.last) {
                    (Some(l), Some(last)) => l.state.bus_name == last.state.bus_name,
                    _ => false,
                };
                let since = *self.since.get_or_insert(now);
                let left = TITLE_GAP_HOLD.saturating_sub(now.saturating_duration_since(since));
                if same_player && !left.is_zero() {
                    return (self.last.clone(), Some(left));
                }
                self.last = None;
                (live.filter(|s| !s.state.title.is_empty()), None)
            }
        }
    }
}

fn set_size(cell: &Cell<gpui::Size<gpui::Pixels>>, height: f32) {
    if (f32::from(cell.get().height) - height).abs() > SIZE_EPSILON_PX {
        cell.set(size(px(PANEL_W), px(height)));
    }
}

fn panel_view(p: PanelCx, size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>, drag: Rc<ScrubState>) -> impl Fn(&MandaraPalette, &mut Window, &mut App) -> AnyElement {
    let fx = Rc::new(RefCell::new(Fx::new()));
    let tap = Rc::new(RefCell::new(SpectrumTap::default()));
    let lyrics = LyricsPane::new();
    let labels = Rc::new(RefCell::new(ScrubLabels::default()));
    let keeper = Rc::new(IdleRelease::default());
    let gap = Rc::new(RefCell::new(TitleGap::default()));
    move |palette, window, cx| {
        let visible = p.progress() > 0.0;
        if visible {
            let (fx, lyrics, labels, gap) = (fx.clone(), lyrics.clone(), labels.clone(), gap.clone());
            IdleRelease::touch(&keeper, window, cx, move |window| {
                fx.borrow_mut().release(window);
                lyrics.borrow_mut().release();
                *labels.borrow_mut() = ScrubLabels::default();
                *gap.borrow_mut() = TitleGap::default();
            });
        }
        let (snap, held) = gap.borrow_mut().resolve(snapshot(cx), Instant::now());
        if let Some(left) = held.filter(|_| visible) {
            redraw_in(left, window, cx);
        }
        let audio_active = crate::wallpaper::audio_playing(cx);
        let Some(snap) = snap else {
            set_size(&size_cell, panel_height(PanelState::Empty, None));
            if audio_active {
                let bands = SpectrumTap::bands(&tap, visible, cx);
                if visible {
                    redraw_in(if bands.is_some() { LIVE_FRAME } else { PLAYING_FRAME }, window, cx);
                }
                return active_audio(&p, palette, bands.as_ref().map_or(&[][..], |b| &b[..]), cx);
            }
            SpectrumTap::bands(&tap, false, cx);
            let idle = snapshot(cx);
            return empty(&p, palette, idle.as_ref().map(|s| s.state.identity.as_str()));
        };
        let state = &snap.state;
        let playing = snap.playing();
        // Synced lyrics (`plugins.settings.media.lyrics`): fetched only
        // while the panel is open.
        let show_lyrics = lyrics_enabled(cx);
        let lyrics_rows = show_lyrics.then(|| {
            let rows = crate::state::config(cx).read(cx).get().plugins.setting(ID, "lyrics_rows", f64::from(lyrics_view::DEFAULT_ROWS));
            rows.round().clamp(0.0, f64::from(lyrics_view::MAX_ROWS)) as u32
        });
        if let Some(rows) = lyrics_rows {
            lyrics.borrow_mut().set_rows(rows);
            LyricsPane::sync(&lyrics, state, visible, window, cx);
        }
        set_size(&size_cell, panel_height(PanelState::Track, lyrics_rows));
        let shape = PanelShape::of(cx);

        let (m, theme_moving) = fx.borrow_mut().theme(ArtTheme::of(state, palette));
        let fonts = crate::fonts::fonts(cx);
        let (lyrics_el, lyrics_moving) = if show_lyrics {
            let (el, moving) = lyrics.borrow_mut().element(state, (m.a, m.b), palette, &fonts.ui, &fonts.arabic, PANEL_W - PAD * 2.0);
            (Some(el), moving)
        } else {
            (None, false)
        };
        let cover = panel_cover(&fx, state.art_path.as_deref(), window, cx);
        let bands = SpectrumTap::bands(&tap, visible && (playing || audio_active), cx);
        if visible {
            let frame = if bands.is_some() || theme_moving || lyrics_moving || drag.drag.get().is_some() {
                LIVE_FRAME
            } else if playing {
                // Waiting for sound (or no capture): poll gently, tick time.
                PLAYING_FRAME
            } else {
                PAUSED_FRAME
            };
            redraw_in(frame, window, cx);
        }

        shape
            .clip(div().size_full().relative().overflow_hidden())
            // 1 · plain surface (no artwork backdrop: the art and the
            // accent wave carry the colour)
            .child(layer(shape).bg(palette.surface_container_low.hsla()))
            // 2 · anti-banding grain
            .child(shape.clip(img(ImageSource::Render(mandara_core::material::grain_image())).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Fill)))
            .child(
                div()
                    .size_full()
                    .relative()
                    .p(px(PAD))
                    .flex()
                    .flex_col()
                    .child(reveal(&p, 0, head(&snap, bands.as_ref().map(|b| &b[..]), &m, palette)))
                    .child(div().h(px(HEAD_GAP)))
                    .child(reveal(&p, 1, hero(&snap, cover, &m, palette, &fonts.arabic)))
                    .when_some(lyrics_el, |el, lyr| el.child(div().h(px(LYRICS_GAP))).child(reveal(&p, 2, lyr)))
                    .child(div().h(px(BLOCK_GAP)))
                    .child(reveal(&p, 3, div().h(px(CURVY_H)).child(curvy_row(state, palette, drag.clone())))),
            )
            .into_any_element()
    }
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Media"), tk("MPRIS now playing and controls"), Some(Zone::Center)), |window, cx, panel_cx| {
        // The bar pill's own cover, decoded at the pill's art size like the
        // sidebar card's, and its spectrum tap for the wave (capture runs
        // only while the pill is playing, like the panel's).
        let bar_cover = Rc::new(RefCell::new(CoverSlot::default()));
        let bar_tap = Rc::new(RefCell::new(SpectrumTap::default()));
        let bar = domain_view(Domains::MEDIA,
            None,
            move |palette, window, cx| {
                // `[plugins.settings.media]`: the title inside the pill, and
                // whether a paused player keeps its bar item. The pill's
                // thickness is the chip's room across the bar.
                let vertical = crate::bar::vertical(cx);
                let (title, keep_paused, cross) = {
                    let store = crate::state::config(cx);
                    let read = store.read(cx);
                    let cfg = read.get();
                    let settings = &cfg.plugins;
                    (
                        settings.setting(ID, "bar_title", false),
                        !settings.setting(ID, "hide_when_paused", false),
                        bar_pill_cross(cfg, vertical),
                    )
                };
                let smoothing = mini_wave_smoothing(cx);
                let stretch = bar_pill_stretch(cx);
                let art_side = cross * MINI_ART_FRAC;
                let Some(snap) = playing_snapshot(cx) else {
                    SpectrumTap::bands(&bar_tap, false, cx);
                    CoverSlot::get(&bar_cover, None, art_side, window, cx);
                    return div().into_any_element();
                };
                if !snap.playing() && !keep_paused {
                    SpectrumTap::bands(&bar_tap, false, cx);
                    CoverSlot::get(&bar_cover, None, art_side, window, cx);
                    return div().into_any_element();
                }
                // The wave ticks only while something is actually playing
                // (live bands at frame rate, otherwise polling for capture).
                let playing = snap.playing();
                let bands = SpectrumTap::bands(&bar_tap, playing, cx);
                if playing {
                    redraw_in(if bands.is_some() { LIVE_FRAME } else { PLAYING_FRAME }, window, cx);
                }
                let wave = MiniLevels { bands, smoothing };
                let m = ArtTheme::of(&snap.state, palette);
                let cover = CoverSlot::get(&bar_cover, snap.state.art_path.as_deref(), art_side, window, cx);
                let ids = ("media-bar-prev", "media-bar-play", "media-bar-next");
                if vertical {
                    mini_pill_column(&snap.state, cover, &m, palette, cross, ids, &wave)
                } else {
                    // Stretched to the dock pill's long proportions: fixed
                    // air before the transport, the pill's width still
                    // growing for the optional title.
                    mini_pill(&snap.state, cover, &m, palette, cross, None, title.then(|| snap.chip_title.clone()), ids, &wave, Some(cross * stretch))
                }
            },
            window,
            cx,
        );
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(PLAYING_H))));
        let panel = domain_view(Domains::MEDIA.union(Domains::AUDIO), None, panel_view(panel_cx.clone(), size_cell.clone(), Rc::default()), window, cx);
        let side_drag: Rc<ScrubState> = Rc::default();
        let side_labels = Rc::new(RefCell::new(ScrubLabels::default()));
        let side_cover = Rc::new(RefCell::new(CoverSlot::default()));
        SIDE_COVERS.with(|c| {
            let mut c = c.borrow_mut();
            c.retain(|w| w.strong_count() > 0);
            c.push(Rc::downgrade(&side_cover));
        });
        let side_keeper = Rc::new(IdleRelease::default());
        let sidebar = domain_view(Domains::MEDIA,
            None,
            move |palette, window, cx| {
                let Some(snap) = playing_snapshot(cx) else { return div().into_any_element() };
                let state = &snap.state;
                {
                    let (cover, labels) = (side_cover.clone(), side_labels.clone());
                    IdleRelease::touch(&side_keeper, window, cx, move |window| {
                        cover.borrow_mut().release(window);
                        *labels.borrow_mut() = ScrubLabels::default();
                    });
                }
                // Only the scrubber and times move: tick while playing
                // (a live stream shows neither).
                if snap.playing() && !state.is_live() {
                    redraw_in(SIDEBAR_TICK, window, cx);
                }
                let m = ArtTheme::of(state, palette);
                let cover = CoverSlot::get(&side_cover, state.art_path.as_deref(), SIDE_ART_PX, window, cx);
                let arabic = crate::fonts::fonts(cx).arabic;
                card(palette)
                    .bg(oklab_gradient(ANGLE_DOWN_DEG, palette.surface_container.mix(m.bg_top, SIDE_TINT.0), palette.surface_container.mix(m.bg_bottom, SIDE_TINT.1)))
                    .flex()
                    .flex_col()
                    .gap(px(tokens::MD))
                    .child(
                        div()
                            .row()
                            .gap(px(tokens::MD))
                            .items_center()
                            .child(art(cover, SIDE_ART_PX, crate::style::radius(SIDE_ART_RADIUS_PX), &m))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(HEAD_TITLE_GAP_PX))
                                    .child(
                                        script_text(&snap.title, &arabic)
                                            .text_size(px(text::BODY))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.on_surface.hsla())
                                            .truncate(),
                                    )
                                    .child(script_text(&snap.artist, &arabic).text_size(px(text::LABEL)).text_color(m.a.hsla()).truncate()),
                            ),
                    )
                    // Seek and transport as one grouped control pod.
                    .child(
                        div()
                            .p(px(SIDE_GROUP_PAD_PX))
                            .rounded(px(crate::style::radius(SIDE_GROUP_RADIUS_PX)))
                            // One step under the tonal transport pills.
                            .bg(palette.surface_container_low.hsla())
                            .flex()
                            .flex_col()
                            .gap(px(tokens::SM))
                            .child(scrubber("media-progress-s", state, &m, palette, side_drag.clone(), &side_labels, true))
                            .child(transport(Transport::Sidebar, state, palette, PLAY_SIDEBAR_PX)),
                    )
                    .into_any_element()
            },
            window,
            cx,
        );
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: size_cell }),
            sidebar: Some(sidebar),
            on_click: None,
            on_secondary_click: Some(Rc::new(|_, cx| send(cx, MediaCommand::PlayPause))),
        }
    });
    // The card's cover is decoded for it alone: freed when the sidebar closes.
    r.sidebar_card(ID, mandara_plugins::CardRelease::shared(release_card));

    for (path, summary, command) in [
        ("media play-pause", tk("Toggle playback"), MediaCommand::PlayPause),
        ("media next", tk("Next track"), MediaCommand::Next),
        ("media previous", tk("Previous track"), MediaCommand::Previous),
    ] {
        r.command(ID, CommandSpec::new(path, summary, move |_, cx| {
            send(cx, command.clone());
            Ok(json!("ok"))
        }));
    }
    r.command(
        ID,
        CommandSpec::new("media seek", tk("Seek to a position in seconds"), |a, cx| {
            let secs = a.number(0)?.max(0.0);
            send(cx, MediaCommand::SeekTo(Duration::from_secs_f64(secs)));
            Ok(json!({ "position": secs }))
        })
        .arg(ArgSpec::required("seconds", ArgKind::Number, tk("absolute position")))
        .example("media seek 90"),
    );
    r.command(ID, CommandSpec::new("media status", tk("Now-playing information"), |_, cx| {
        Ok(match hub(cx).read(cx).media.clone() {
            None => json!(null),
            Some(m) => json!({
                "player": m.identity,
                "status": format!("{:?}", m.status).to_lowercase(),
                "title": m.title,
                "artist": m.artist,
                "album": m.album,
                "position": m.position_now(Instant::now()).as_secs_f64(),
                "length": m.length.map(|l| l.as_secs_f64()),
                "art": m.art_path,
                // The player's own volume (0–1) when it lets you change it.
                "volume": m.volume,
            }),
        })
    }));
    r.command(
        ID,
        CommandSpec::new_output("media volume set", tk("Set the media player's own volume in percent (0-100)"), |a, cx| {
            let percent = a.number(0)?.clamp(0.0, PLAYER_PERCENT);
            let h = hub(cx).read(cx);
            if h.media.as_ref().and_then(|m| m.volume).is_none() {
                return Err(t("This player doesn't let you change its volume").into());
            }
            let service = h.media_service.clone().ok_or_else(|| t("Nothing playing").to_string())?;
            Ok(Output::Pending(service.request(MediaCommand::SetVolume(percent / PLAYER_PERCENT))))
        })
        .arg(ArgSpec::required("percent", ArgKind::Number, "0-100").range(0.0, PLAYER_PERCENT))
        .example("media volume set 40"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_theme::SeedColor;

    #[test]
    fn blurred_backdrop_is_small_bgra() {
        let dir = std::env::temp_dir().join(format!("mandara-media-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("art.png");
        image::RgbaImage::from_fn(200, 200, |x, _| image::Rgba([if x < 100 { 255 } else { 0 }, 0, 40, 255])).save(&path).unwrap();
        let art = decode_art(&path, 64, true);
        let img = art.backdrop.expect("decodes");
        let bytes = img.as_bytes(0).unwrap();
        // Top-left pixel was pure red (RGBA) → stored as BGRA: blue byte last.
        assert_eq!(bytes.len(), (BACKDROP_PX * BACKDROP_PX * 4) as usize);
        assert!(bytes[2] > 150 && bytes[0] < 100, "{:?}", &bytes[..4]);
        let cover = art.cover.expect("cover decoded at the drawn size");
        assert_eq!(cover.as_bytes(0).unwrap().len(), 64 * 64 * 4);
        let missing = decode_art(&dir.join("missing.png"), 64, true);
        assert!(missing.cover.is_none() && missing.backdrop.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Moving decode buffers preserves channels, transparency and filtering for PNG variants.
    #[test]
    fn consumed_album_art_matches_the_previous_cover_and_blur_pixels() {
        let directory = tempfile::tempdir().unwrap();
        let rgba = image::RgbaImage::from_fn(9, 5, |x, y| image::Rgba([(x * 23) as u8, (y * 47) as u8, 71, ((x + y) * 17) as u8]));
        let source = image::DynamicImage::ImageRgba8(rgba);
        let variants = [source.clone(), image::DynamicImage::ImageRgb8(source.to_rgb8()), image::DynamicImage::ImageLuma8(source.to_luma8()), image::DynamicImage::ImageLumaA8(source.to_luma_alpha8())];
        let bgra = |image: &image::RgbaImage| image.pixels().flat_map(|pixel| [pixel[2], pixel[1], pixel[0], pixel[3]]).collect::<Vec<_>>();
        for (index, variant) in variants.iter().enumerate() {
            let path = directory.path().join(format!("art-{index}.png"));
            variant.save(&path).unwrap();
            let decoded = mandara_theme::material::open_image(&path).unwrap();
            for (side, blur) in [(0, false), (4, false), (0, true), (4, true)] {
                let actual = decode_art(&path, side, blur);
                if side > 0 {
                    let expected = decoded.resize_to_fill(side, side, FilterType::Triangle).to_rgba8();
                    assert_eq!(actual.cover.unwrap().as_bytes(0).unwrap(), bgra(&expected));
                } else { assert!(actual.cover.is_none()); }
                if blur {
                    let small = decoded.thumbnail(BACKDROP_PX, BACKDROP_PX).to_rgba8();
                    let expected = image::imageops::blur(&small, BACKDROP_BLUR_SIGMA);
                    assert_eq!(actual.backdrop.unwrap().as_bytes(0).unwrap(), bgra(&expected));
                } else { assert!(actual.backdrop.is_none()); }
            }
        }
        let rgba = source.into_rgba8();
        let pointer = rgba.as_ptr();
        let rendered = PreparedImage::new().finish(rgba);
        assert_eq!(rendered.as_bytes(0).unwrap().as_ptr(), pointer, "BGRA conversion keeps the owned allocation");
    }

    #[test]
    fn art_requests_include_physical_size_and_backdrop_mode() {
        let mut jobs = jobs::Latest::default();
        let path = Path::new("art.png");
        assert!(request_art(&mut jobs, Some(path), 52, false));
        let first = jobs.start().unwrap();
        assert!(!request_art(&mut jobs, Some(path), 52, false));
        assert!(request_art(&mut jobs, Some(path), 104, false));
        assert!(!jobs.finish(&first));
        let scaled = jobs.start().unwrap();
        assert_eq!(scaled.run(|request| request.cover_px), Some(104));
        assert!(request_art(&mut jobs, Some(path), 104, true));
        assert!(!jobs.finish(&scaled));
        assert!(request_art(&mut jobs, None, 104, true));
        assert!(jobs.start().is_none());
    }

    #[test]
    fn detects_arabic_script() {
        assert!(is_arabic("أبا هندٍ فلا تعجل علينا"));
        assert!(is_arabic("Live: ذات المجد"));
        assert!(!is_arabic("Sea Breeze (Extended Mix)"));
    }

    #[test]
    fn art_theme_follows_the_artwork() {
        let dark = mandara_theme::catalog::find(mandara_theme::DEFAULT_THEME).unwrap().palette(true);
        let seed = |hex: &str, proportion: f32| {
            let color = Color::hex(hex);
            SeedColor { color, proportion, hue: color.hue(), chroma: color.chroma() * 300.0, tone: color.lightness() * 100.0 }
        };
        // A mostly red cover with a teal detail.
        let t = ArtTheme::from_seeds(&[seed("#c0392b", 0.7), seed("#1abc9c", 0.3)], &dark);
        let red = Color::hex("#c0392b").hue();
        assert!(mandara_theme::color::shortest_hue_delta(t.bg_top.hue(), red).abs() < 20.0, "surface follows the dominant hue");
        assert!(t.bg_top.lightness() < 0.35, "dark mode keeps a deep surface");
        // No art → the theme's own accent.
        let none = ArtTheme::from_seeds(&[], &dark);
        assert!(mandara_theme::color::shortest_hue_delta(none.bg_top.hue(), dark.primary.hue()).abs() < 1.0);
        // Crossfade endpoints.
        assert_eq!(t.lerp(none, 0.0), t);
        assert!(t.lerp(none, 1.0).bg_top.lightness() - none.bg_top.lightness() < 1e-4);
    }

    #[test]
    fn theme_tween_eases_between_tracks() {
        let p = mandara_theme::catalog::find(mandara_theme::DEFAULT_THEME).unwrap().palette(true);
        let a = ArtTheme::from_seeds(&[], &p);
        let b = ArtTheme { bg_top: Color::hex("#402020"), ..a };
        let mut fx = Fx::new();
        assert_eq!(fx.theme(a).0, a);
        let (shown, moving) = fx.theme(b);
        assert!(moving);
        assert_eq!(shown, a, "a new target starts from what is on screen");
    }

    #[test]
    fn art_theme_is_cached_per_artwork_and_palette() {
        let p = mandara_theme::catalog::find(mandara_theme::DEFAULT_THEME).unwrap().palette(true);
        assert_eq!(ArtTheme::cached(&[], &p), ArtTheme::from_seeds(&[], &p));
        let light = mandara_theme::catalog::find(mandara_theme::DEFAULT_THEME).unwrap().palette(false);
        assert_eq!(ArtTheme::cached(&[], &light), ArtTheme::from_seeds(&[], &light), "a palette change recomputes");
    }

    #[test]
    fn the_mini_pill_fits_its_thickness() {
        // The end padding and the round art exactly fill the thickness, so
        // the art is a circle inset by the padding in both orientations.
        const { assert!((MINI_PAD_FRAC * 2.0 + MINI_ART_FRAC - 1.0).abs() < 1e-6) };
        // The compact pill's width is its parts in a row; the dock adds air.
        const PARTS: f32 = MINI_PAD_FRAC * 2.0 + MINI_ART_FRAC + MINI_GAP_FRAC + MINI_BTN_FRAC * 3.0 + MINI_BTN_GAP_FRAC * 2.0;
        const { assert!((MINI_PILL_ASPECT - PARTS).abs() < 1e-6) };
        const { assert!(MINI_PILL_ASPECT > 3.0, "art plus three transport buttons") };
    }

    #[test]
    fn the_pill_wave_curves_through_its_levels() {
        // Silence and a single level have no curve to draw wrong.
        assert_eq!(mini_wave_at(&[], 3.0), 0.0);
        assert!((mini_wave_at(&[0.7], 5.0) - 0.7).abs() < 1e-6);
        // The spline passes through its control points...
        let levels = [0.0, 1.0, 0.0, 0.5];
        for (i, v) in levels.iter().enumerate() {
            assert!((mini_wave_at(&levels, i as f32) - v).abs() < 1e-5, "through point {i}");
        }
        // ...and stays in range between them (no overshoot past silence).
        for k in 0..30 {
            let y = mini_wave_at(&levels, k as f32 * 0.1);
            assert!((0.0..=1.0).contains(&y), "in range at {k}: {y}");
        }
    }

    #[test]
    fn panel_heights_fit_content() {
        const { assert!(PLAYING_H > EMPTY_H) };
        const { assert!(PLAYING_H < 420.0) };
        // The rows a playing panel stacks, all fixed: it can't be taller
        // than this sum, nor shorter.
        assert_eq!(panel_height(PanelState::Track, None), PLAYING_H);
        assert!(TITLE_MAX_LINES as f32 * TITLE_LINE_PX + text::BODY + text::BODY_S + 2.0 * INFO_TEXT_GAP_PX < ART, "the info text fits the art box");
    }

    fn snap(bus: &str, title: &str) -> Rc<Snap> {
        let mut state = MediaState::default();
        (state.bus_name, state.identity, state.title) = (bus.into(), "Demo".into(), title.into());
        Rc::new(Snap {
            title: Label::new(&state.title),
            artist: Label::new(&state.artist),
            album: Label::new(&state.album),
            chip_title: SharedString::default(),
            player: SharedString::default(),
            app_icon: None,
            state,
        })
    }

    /// The panel's height through everything that happens around a track
    /// change: late metadata, art arriving, play / pause, a stop.
    #[test]
    fn panel_height_is_constant_across_track_states() {
        for rows in [None, Some(lyrics_view::DEFAULT_ROWS), Some(lyrics_view::MAX_ROWS)] {
            let expected = panel_height(PanelState::Track, rows);
            let base = snap("org.mpris.MediaPlayer2.demo", "Short One");
            let mut states = vec![base.state.clone()];
            let mut s = base.state.clone();
            // Title first, the rest later (slow players).
            s.artist = "Nobody Known".into();
            states.push(s.clone());
            s.album = "An Album With A Title Long Enough To Need Truncating Twice Over".into();
            s.length = Some(Duration::from_secs(187));
            states.push(s.clone());
            s.art_path = Some(PathBuf::from("/nonexistent/art.png"));
            states.push(s.clone());
            s.title = "A Title So Long It Wraps Onto A Second Line And Then Some More Words Past The Clamp".into();
            states.push(s.clone());
            s.title = "أبا هندٍ فلا تعجل علينا".into();
            states.push(s.clone());
            for status in [PlaybackStatus::Playing, PlaybackStatus::Paused, PlaybackStatus::Stopped] {
                s.status = status;
                states.push(s.clone());
            }
            for st in &states {
                let shown = if st.title.is_empty() { PanelState::Empty } else { PanelState::Track };
                assert_eq!(panel_height(shown, rows), expected, "{:?} / {:?}", st.title, st.status);
            }
        }
        assert!(panel_height(PanelState::Track, Some(lyrics_view::DEFAULT_ROWS)) > panel_height(PanelState::Track, None));
    }

    #[test]
    fn a_brief_title_gap_keeps_the_track_up() {
        let t0 = Instant::now();
        let mut gap = TitleGap::default();
        let a = snap("org.mpris.MediaPlayer2.demo", "Short One");
        assert!(gap.resolve(Some(a.clone()), t0).0.is_some_and(|s| Rc::ptr_eq(&s, &a)));
        // The next track's metadata arrives without a title first.
        let untitled = snap("org.mpris.MediaPlayer2.demo", "");
        let (shown, left) = gap.resolve(Some(untitled.clone()), t0);
        assert!(shown.is_some_and(|s| Rc::ptr_eq(&s, &a)), "the last track stays up");
        assert_eq!(left, Some(TITLE_GAP_HOLD));
        let b = snap("org.mpris.MediaPlayer2.demo", "Montaza Garden Walk");
        assert!(gap.resolve(Some(b.clone()), t0 + TITLE_GAP_HOLD / 2).0.is_some_and(|s| Rc::ptr_eq(&s, &b)));
        // A gap that lasts is a real stop.
        gap.resolve(Some(untitled.clone()), t0);
        assert!(gap.resolve(Some(untitled.clone()), t0 + TITLE_GAP_HOLD).0.is_none(), "after the hold: empty state");
        // Another player, or none at all, shows the empty state at once.
        let mut gap = TitleGap::default();
        gap.resolve(Some(a.clone()), t0);
        assert!(gap.resolve(Some(snap("org.mpris.MediaPlayer2.other", "")), t0).0.is_none());
        let mut gap = TitleGap::default();
        gap.resolve(Some(a), t0);
        assert!(gap.resolve(None, t0).0.is_none(), "the player quit");
    }
}
