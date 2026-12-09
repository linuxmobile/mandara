//! Cursor themes: pick an installed cursor theme and set its size, with
//! live previews of the pointer decoded from the theme's own XCursor files
//! (the `cursors` plugin's panel; the full gallery to download, import,
//! preview and apply themes is Studio → Themes → Cursors and the
//! `cursor list|install|apply|remove` commands, registered with
//! `system_admin`). Opt-in: switched off, Mandara leaves the cursor
//! configuration alone entirely — no cursor lines in the compositor
//! drop-in (`ShellConfig::effective_compositor`), no `~/.icons/default`,
//! no live `setcursor`.
//!
//! The panel keeps one hero for the cursor in use (its name, pointer
//! preview and size as a tabular value over a slider), a calm grouped list
//! of the installed themes under it, and a designed state for each case:
//! loading, nothing installed, and a failed apply. Previews decode off the
//! UI thread, at the size they are drawn, and are cached per theme and size.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Div, FontWeight, ImageSource, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, RenderImage, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Window, div, img, prelude::FluentBuilder as _, px, size,
};
use mandara_core::ToGpui as _;
use mandara_i18n::{t, tf, tk, tr};
use mandara_plugins::{PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry};
use mandara_services::cursors::catalog::{self, CursorTheme, CursorVariant};
use mandara_services::cursors::{self, Role, install};
use mandara_theme::{Color, MandaraPalette};

use super::fn_view;
use super::panel_fx::{SECTION_H_PX, ViewSet, empty_state, readable, rim, section};
use crate::bidi::{Bidi as _, ltr_isolate, paragraph};
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{alpha, reveal, text, tokens};
use crate::state::{config, open_studio_at, update_config};

pub const ID: &str = mandara_config::upgrade::CURSORS_ID;

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, grouped rows
// without dividers, one strong tone (the selected theme) and a hero for the
// cursor in use.

const PANEL_W: f32 = 360.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Outer cards: their radius, padding and the gap between a card's parts.
const CARD_RADIUS: f32 = 20.0;
const CARD_PAD: f32 = tokens::LG;
const CARD_GAP: f32 = tokens::SM;
/// Radius of a nested block (an icon seat, a row) inside a card.
const INNER_RADIUS: f32 = tokens::MD + 2.0;

/// The header: its height, glyph seat, the gap to the titles and the
/// settings action at its end.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::MD;
const HEADER_ACTION: f32 = 36.0;
/// A seat's glyph as a share of the seat's side.
const SEAT_GLYPH_SHARE: f32 = 0.5;

/// The hero card: its row, the preview seat, the padding around a preview
/// inside its seat, the slider, and the whole card's height.
const HERO_ROW_H: f32 = 72.0;
const HERO_SEAT: f32 = 64.0;
const HERO_PREVIEW_PAD: f32 = tokens::SM;
const SLIDER_H: f32 = 40.0;
const HERO_H: f32 = CARD_PAD * 2.0 + HERO_ROW_H + CARD_GAP + SLIDER_H;
/// The baseline nudge of the unit beside the hero's size.
const UNIT_BASELINE_PX: f32 = 5.0;

/// A theme row: its height, preview seat, padding, gap and radius.
const ROW_H: f32 = 52.0;
const ROW_SEAT: f32 = 36.0;
const ROW_PAD_X: f32 = tokens::SM;
const ROW_GAP: f32 = tokens::MD;
const ROW_RADIUS: f32 = tokens::MD + 2.0;
const ROW_PREVIEW_PX: u32 = 20;
const ROW_PREVIEW_GLYPH: f32 = 18.0;
const CHECK_PX: f32 = 16.0;
/// The grouped list: its padding, the gap between rows, and how many rows
/// it shows before it scrolls.
const GROUP_PAD: f32 = tokens::SM;
const GROUP_GAP: f32 = tokens::XS;
const LIST_MAX_ROWS: usize = 4;
const LIST_MAX_H: f32 =
    GROUP_PAD * 2.0 + LIST_MAX_ROWS as f32 * ROW_H + (LIST_MAX_ROWS - 1) as f32 * GROUP_GAP;

/// The empty and loading bodies, the gap under a section label, and the
/// line metrics shared by wrapped notes.
const EMPTY_H: f32 = 148.0;
const LOADING_H: f32 = 64.0;
const SECTION_GAP: f32 = tokens::SM;
const LINE_H: f32 = 18.0;
const LEADING: f32 = 1.5;
/// A conservative average character count per line across scripts, so a
/// wrapped note reserves enough room.
const NOTE_CHARS_PER_LINE: f32 = 42.0;
const NOTE_MAX_LINES: usize = 4;

/// Tonal fills of the error and note cards, and their glyph.
const ERROR_FILL: f32 = 0.14;
const NOTE_FILL: f32 = 0.14;
const NOTE_ICON: f32 = 18.0;
/// A small action pill inside a card.
const PILL_H: f32 = 28.0;
const PILL_PAD_X: f32 = tokens::MD;
const PILL_ICON: f32 = 13.0;

// ── Previews and reading ─────────────────────────────────────────────────

/// Previews are decoded for screens up to this density (sharp at 1.5× and
/// 2× without decoding per window scale).
const PREVIEW_DENSITY: f32 = 2.0;
/// The size steps the hero preview is decoded at: the slider moves one pixel
/// per pointer event, and every distinct size would decode another image.
const PREVIEW_STEP: u32 = 8;
/// The most decoded previews kept (oldest dropped first).
const MAX_PREVIEWS: usize = 64;
/// How long the installed-theme list is trusted before it is read again
/// (the panel may stay open while Studio installs a theme).
const LIST_TTL: Duration = Duration::from_secs(5);
/// The size shown while the compositor keeps its own (Studio's preview
/// default).
const DEFAULT_SIZE: u32 = 24;
/// The cursor size range: the compositor's own limits.
const SIZE_RANGE: (u32, u32) = mandara_config::input::limits::CURSOR_SIZE;
/// Below this contrast between a cursor's body and its seat, the seat leans
/// this far toward the opposite tone, so dark cursors stay visible on a dark
/// theme (and light ones on a light theme).
const SEAT_MIN_CONTRAST: f32 = 2.2;
const SEAT_LEAN: f32 = 0.5;
/// The supporting line of a selected row, over the strong tone.
const SECONDARY_TEXT_ALPHA: f32 = alpha::SECONDARY_TEXT;

// ── State ────────────────────────────────────────────────────────────────

/// One installed cursor theme.
#[derive(Clone)]
struct ThemeRow {
    /// The XCursor theme name (the folder in the icon dirs).
    name: String,
    /// Its catalog entry, when it is one of the curated themes.
    catalog: Option<(&'static CursorTheme, &'static CursorVariant)>,
    /// Installed by Mandara (so it may be removed there).
    by_mandara: bool,
    /// Checked against the catalog's pinned checksum.
    verified: bool,
}

impl ThemeRow {
    /// Its shown name: the catalog name and variant, else its folder.
    fn title(&self) -> String {
        match self.catalog {
            Some((theme, variant)) => format!("{} · {}", theme.name, tr(variant.label)),
            None => self.name.clone(),
        }
    }
}

/// A decoded preview: the image, the logical size it was decoded for, and
/// its average colour (for the seat).
#[derive(Clone)]
struct Preview {
    image: Arc<RenderImage>,
    w: f32,
    h: f32,
    tint: Option<Color>,
}

/// The panel's state, kept across opens: the installed list, decoded
/// previews and the last apply's outcome.
#[derive(Default)]
struct Live {
    themes: Option<Rc<[ThemeRow]>>,
    read_at: Option<Instant>,
    reading: bool,
    previews: HashMap<(String, u32), Option<Preview>>,
    /// Insertion order of `previews`, for the bound.
    order: VecDeque<(String, u32)>,
    loading: HashSet<(String, u32)>,
    /// Why the last apply failed, and what it could not do elsewhere.
    error: Option<String>,
    note: Option<String>,
    views: ViewSet,
}

thread_local! {
    static LIVE: Rc<RefCell<Live>> = Rc::new(RefCell::new(Live::default()));
}

fn live() -> Rc<RefCell<Live>> {
    LIVE.with(|l| l.clone())
}

// ── Pure helpers ────────────────────────────────────────────────────────

/// The size shown: the configured one, else the compositor's default,
/// clamped to what the emitters accept.
fn effective_size(cfg: &mandara_config::ShellConfig) -> u32 {
    let (lo, hi) = SIZE_RANGE;
    cfg.compositor
        .input
        .cursor
        .size
        .unwrap_or(DEFAULT_SIZE)
        .clamp(lo, hi)
}

/// A size as the slider's `0..=1`.
fn size_fraction(size: u32) -> f32 {
    let (lo, hi) = SIZE_RANGE;
    (size.clamp(lo, hi) - lo) as f32 / (hi - lo) as f32
}

/// The slider's `0..=1` as a whole size in pixels.
fn size_from_fraction(value: f32) -> u32 {
    let (lo, hi) = SIZE_RANGE;
    (lo as f32 + value.clamp(0.0, 1.0) * (hi - lo) as f32).round() as u32
}

/// The decoded size nearest to `size`, on [`PREVIEW_STEP`].
fn quantize(size: u32) -> u32 {
    let (lo, hi) = SIZE_RANGE;
    (size.clamp(lo, hi).div_ceil(PREVIEW_STEP) * PREVIEW_STEP).clamp(lo, hi)
}

/// A theme's shown name: its catalog name and variant, else its folder.
fn display_name(theme: &str) -> String {
    match catalog::by_theme_name(theme) {
        Some((theme, variant)) => format!("{} · {}", theme.name, tr(variant.label)),
        None => theme.to_string(),
    }
}

/// Where a theme came from, in the person's words.
fn supporting_line(row: &ThemeRow) -> String {
    if !row.verified {
        t("Imported · unverified").to_string()
    } else if row.by_mandara {
        t("Installed by Mandara").to_string()
    } else {
        t("From a package or your folders").to_string()
    }
}

/// Ink that reads on `fill`: the palette's surface ink or its primary ink.
fn ink_on(fill: Color, palette: &MandaraPalette) -> Color {
    fill.best_on(palette.on_surface, palette.on_primary)
}

/// The seat fill behind a cursor: the tonal base, leaned toward the opposite
/// tone when the cursor would not contrast with it.
fn seat_bg(base: Color, preview: Option<&Preview>, palette: &MandaraPalette) -> Color {
    match preview.and_then(|p| p.tint) {
        Some(tint) if tint.contrast_ratio(base) < SEAT_MIN_CONTRAST => base.mix(
            tint.best_on(palette.on_surface, palette.surface_base),
            SEAT_LEAN,
        ),
        _ => base,
    }
}

/// Estimated lines of `body` at [`NOTE_CHARS_PER_LINE`].
fn note_lines(body: &str) -> usize {
    ((body.chars().count() as f32 / NOTE_CHARS_PER_LINE).ceil() as usize).clamp(1, NOTE_MAX_LINES)
}

/// The installed themes, read again when the list is missing or old.
fn installed_themes(cx: &mut App) -> Option<Rc<[ThemeRow]>> {
    let stale = {
        let l = live();
        let lb = l.borrow();
        lb.themes.is_none() || lb.read_at.is_none_or(|at| at.elapsed() > LIST_TTL)
    };
    if stale {
        request_themes(cx);
    }
    live().borrow().themes.clone()
}

/// Reads the installed themes off the UI thread and stores them.
fn request_themes(cx: &mut App) {
    {
        let l = live();
        let mut lb = l.borrow_mut();
        if lb.reading {
            return;
        }
        lb.reading = true;
    }
    let task = cx.background_executor().spawn(async move { read_themes() });
    cx.spawn(async move |cx| {
        let themes = task.await;
        cx.update(|cx| {
            let l = live();
            let views = {
                let mut lb = l.borrow_mut();
                lb.themes = Some(themes.into());
                lb.read_at = Some(Instant::now());
                lb.reading = false;
                lb.views.clone()
            };
            views.notify(cx);
        });
    })
    .detach();
}

/// The installed themes with their catalog entry and origin (on a worker).
fn read_themes() -> Vec<ThemeRow> {
    let ours = install::installed(&install::Env::current());
    mandara_config::input::cursor_themes()
        .into_iter()
        .map(|name| {
            let mine = ours.iter().find(|i| i.theme == name);
            ThemeRow {
                catalog: catalog::by_theme_name(&name),
                by_mandara: mine.is_some(),
                verified: mine.is_none_or(|i| i.verified),
                name,
            }
        })
        .collect()
}

/// The preview of `theme` at `at`, if it has been decoded.
fn preview(theme: &str, at: u32) -> Option<Preview> {
    live()
        .borrow()
        .previews
        .get(&(theme.to_string(), at))
        .cloned()
        .flatten()
}

/// Decodes `theme`'s pointer at `at` logical px off the UI thread, once.
fn request_preview(theme: &str, at: u32, window: &Window, cx: &mut App) {
    let key = (theme.to_string(), at);
    {
        let l = live();
        let mut lb = l.borrow_mut();
        lb.views.track(window);
        if lb.previews.contains_key(&key) || !lb.loading.insert(key.clone()) {
            return;
        }
        lb.order.push_back(key.clone());
    }
    let wanted = (at as f32 * PREVIEW_DENSITY).round() as u32;
    let name = theme.to_string();
    let task = cx.background_executor().spawn(async move {
        let dirs = mandara_config::input::icon_dirs();
        let image = cursors::preview(&name, Role::Default, wanted, &dirs)?;
        let tint = image
            .average_rgb()
            .map(|[r, g, b]| Color::from_rgba8(r, g, b, u8::MAX));
        let k = at as f32 / image.nominal.max(1) as f32;
        let (w, h) = (image.width as f32 * k, image.height as f32 * k);
        Some(Preview {
            image: crate::backdrop::widgets::render_image(image.to_rgba_image()?),
            w,
            h,
            tint,
        })
    });
    cx.spawn(async move |cx| {
        let preview = task.await;
        cx.update(|cx| {
            let l = live();
            let (views, dropped) = {
                let mut lb = l.borrow_mut();
                lb.loading.remove(&key);
                lb.previews.insert(key, preview);
                let mut dropped = Vec::new();
                while lb.order.len() > MAX_PREVIEWS {
                    if let Some(old) = lb.order.pop_front()
                        && let Some(Some(p)) = lb.previews.remove(&old)
                    {
                        dropped.push(p.image);
                    }
                }
                (lb.views.clone(), dropped)
            };
            views.notify(cx);
            for image in dropped {
                cx.drop_image(image, None);
            }
        });
    })
    .detach();
}

/// Makes `theme` the cursor (`None`: the compositor's own), optionally setting
/// its size, and notes why the X11 default could not follow.
fn apply(theme: Option<String>, size: Option<u32>, cx: &mut App) {
    let next = theme.clone();
    update_config(cx, move |c| {
        c.compositor.input.cursor.theme = next;
        if size.is_some() {
            c.compositor.input.cursor.size = size;
        }
    });
    let outcome = mandara_config::input::sync_default_cursor(theme.as_deref());
    let l = live();
    {
        let mut lb = l.borrow_mut();
        match outcome {
            Ok(true) => {
                lb.error = None;
                lb.note = None;
            }
            Ok(false) => {
                lb.error = None;
                lb.note = theme
                    .as_deref()
                    .map(|theme| tf("~/.icons/default/index.theme is yours, so X11 apps keep its cursor; change it there for {theme}.", &[("theme", &theme)]));
            }
            Err(e) => {
                lb.error = Some(e.to_string());
                lb.note = None;
            }
        }
    }
    let views = l.borrow().views.clone();
    views.notify(cx);
}

fn set_size(size: u32, cx: &mut App) {
    let (lo, hi) = SIZE_RANGE;
    let size = size.clamp(lo, hi);
    let current = config(cx).read(cx).get().compositor.input.cursor.size;
    if current == Some(size) {
        return;
    }
    update_config(cx, move |c| c.compositor.input.cursor.size = Some(size));
}

/// Applies the configured theme again after a failure.
fn retry(cx: &mut App) {
    let theme = config(cx)
        .read(cx)
        .get()
        .compositor
        .input
        .cursor
        .theme
        .clone();
    apply(theme, None, cx);
}

// ── Panel ────────────────────────────────────────────────────────────────

/// A tonal card: a flat palette fill with the shared specular rim.
fn tonal(fill: Color, palette: &MandaraPalette) -> Div {
    div()
        .rounded(px(crate::style::radius(CARD_RADIUS)))
        .bg(fill.hsla())
        .shadow(rim(palette))
}

/// A glyph on its tonal seat.
fn seat(
    preview: Option<&Preview>,
    side: f32,
    base: Color,
    glyph: f32,
    scale: f32,
    palette: &MandaraPalette,
) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .bg(seat_bg(base, preview, palette).hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(match preview {
            Some(p) => {
                let room = side - HERO_PREVIEW_PAD;
                let k = (room / (p.w * scale).max(p.h * scale)).min(1.0);
                img(ImageSource::Render(p.image.clone()))
                    .w(px(p.w * scale * k))
                    .h(px(p.h * scale * k))
                    .object_fit(ObjectFit::Fill)
                    .into_any_element()
            }
            None => icon("pointer", glyph, palette.on_surface_variant).into_any_element(),
        })
}

fn header(palette: &MandaraPalette) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(
            div()
                .size(px(HEADER_SEAT))
                .flex_none()
                .rounded(px(crate::style::radius(INNER_RADIUS)))
                .bg(palette.surface_container_high.hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(icon(
                    "pointer",
                    HEADER_SEAT * SEAT_GLYPH_SHARE,
                    readable(palette.primary, palette),
                )),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(text::TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .whitespace_nowrap()
                        .truncate()
                        .text_color(palette.on_surface.hsla())
                        .child(t("Cursor themes")),
                )
                .child(
                    div()
                        .text_size(px(text::BODY_S))
                        .text_color(palette.on_surface_variant.hsla())
                        .truncate()
                        .child(t("Applies instantly")),
                ),
        )
        .child(crate::kit::icon_button(
            "cursors-studio",
            "sliders",
            HEADER_ACTION,
            palette.on_surface_variant,
            Some(palette.surface_container_high),
            |_, cx| open_studio_at(Some("themes/cursors".into()), cx),
        ))
}

/// The current theme's name, pointer preview and size, over its slider.
fn hero(
    theme: Option<&str>,
    size: u32,
    at: u32,
    preview: Option<&Preview>,
    palette: &MandaraPalette,
) -> Div {
    let title = theme
        .map(display_name)
        .unwrap_or_else(|| t("Your compositor's cursor").to_string());
    let support = match theme {
        Some(name) => catalog::by_theme_name(name)
            .map(|(theme, _)| theme.author.to_string())
            .unwrap_or_else(|| t("From a package or your folders").to_string()),
        None => t("Your config").to_string(),
    };
    let scale = size as f32 / at.max(1) as f32;
    tonal(palette.surface_container_low, palette)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .child(
            div()
                .h(px(HERO_ROW_H))
                .row()
                .items_center()
                .gap(px(ROW_GAP))
                .child(seat(
                    preview,
                    HERO_SEAT,
                    palette.surface_container_high,
                    HERO_SEAT * SEAT_GLYPH_SHARE,
                    scale,
                    palette,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .gap(px(tokens::XS))
                        .child(
                            div()
                                .text_size(px(text::LABEL))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(readable(palette.primary, palette).hsla())
                                .child(t("Your cursor")),
                        )
                        .child(
                            div()
                                .text_size(px(text::TITLE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .text_color(palette.on_surface.hsla())
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(text::BODY_S))
                                .truncate()
                                .text_color(palette.on_surface_variant.hsla())
                                .child(support),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .row()
                        .items_end()
                        .gap(px(tokens::XS))
                        .font_features(tabular_nums())
                        .child(
                            div()
                                .text_size(px(text::HEADLINE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.on_surface.hsla())
                                .child(ltr_isolate(&size.to_string())),
                        )
                        .child(
                            div()
                                .pb(px(UNIT_BASELINE_PX))
                                .text_size(px(text::LABEL))
                                .text_color(palette.on_surface_variant.hsla())
                                .child("px"),
                        ),
                ),
        )
        .child(super::panel_fx::big_slider(
            "cursors-size",
            size_fraction(size),
            "pointer",
            false,
            palette,
            move |value, window, cx| {
                set_size(size_from_fraction(value), cx);
                // One config write per frame, the latest, however many pointer
                // events the frame brings (each one re-syncs the compositor).
                crate::slider_model::next_frame(window)
            },
        ))
}

/// One installed theme: its preview seat, name, supporting line and, when it
/// is the cursor, a check over the one strong tone.
fn theme_row(row: &ThemeRow, active: Option<&str>, palette: &MandaraPalette) -> AnyElement {
    let selected = active == Some(row.name.as_str());
    let p = preview(&row.name, ROW_PREVIEW_PX);
    let name = row.name.clone();
    let ink = ink_on(palette.primary_container, palette);
    let title = if selected {
        ink.hsla()
    } else {
        palette.on_surface.hsla()
    };
    let support = if selected {
        ink.with_alpha(SECONDARY_TEXT_ALPHA).hsla()
    } else {
        palette.on_surface_variant.hsla()
    };
    div()
        .id(SharedString::from(format!("cursors-theme-{}", row.name)))
        .h(px(ROW_H))
        .px(px(ROW_PAD_X))
        .rounded(px(crate::style::radius(ROW_RADIUS)))
        .row()
        .items_center()
        .gap(px(ROW_GAP))
        .cursor_pointer()
        .when(selected, |el| el.bg(palette.primary_container.hsla()))
        .when(!selected, |el| {
            el.hover(|s| s.bg(palette.on_surface.with_alpha(alpha::HOVER).hsla()))
        })
        .child(seat(
            p.as_ref(),
            ROW_SEAT,
            if selected {
                palette.primary
            } else {
                palette.surface_container_high
            },
            ROW_PREVIEW_GLYPH,
            1.0,
            palette,
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .text_color(title)
                        .child(row.title()),
                )
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .truncate()
                        .text_color(support)
                        .child(supporting_line(row)),
                ),
        )
        .when(selected, |el| {
            el.child(icon(
                "check",
                CHECK_PX,
                ink_on(palette.primary_container, palette),
            ))
        })
        .on_click(move |_, _, cx| apply(Some(name.clone()), None, cx))
        .into_any_element()
}

/// The installed themes as one calm grouped card, or its loading / empty state.
fn theme_list(themes: Option<&[ThemeRow]>, active: Option<&str>, palette: &MandaraPalette) -> Div {
    let block = match themes {
        None => tonal(palette.surface_container_low, palette)
            .h(px(LOADING_H))
            .row()
            .items_center()
            .justify_center()
            .gap(px(tokens::SM))
            .child(
                div().size(px(tokens::SM)).rounded_full().bg(palette
                    .on_surface_variant
                    .with_alpha(alpha::SELECTED)
                    .hsla()),
            )
            .child(
                div()
                    .text_size(px(text::BODY_S))
                    .text_color(palette.on_surface_variant.hsla())
                    .child(t("Loading preview…")),
            ),
        Some([]) => tonal(palette.surface_container_low, palette)
            .p(px(CARD_PAD))
            .child(empty_state(
                "pointer",
                t("Installed cursor themes"),
                t("Cursor theme, size and hiding are in Themes → Cursor"),
                EMPTY_H,
                palette,
            )),
        Some(themes) => {
            let content_h =
                themes.len() as f32 * ROW_H + themes.len().saturating_sub(1) as f32 * GROUP_GAP;
            let scroll_h = content_h.min(LIST_MAX_H - GROUP_PAD * 2.0);
            let rows: Vec<AnyElement> = themes
                .iter()
                .map(|row| theme_row(row, active, palette))
                .collect();
            let list = div()
                .id("cursors-list")
                .h(px(scroll_h))
                .flex()
                .flex_col()
                .gap(px(GROUP_GAP))
                .when(themes.len() > LIST_MAX_ROWS, |el| el.overflow_y_scroll())
                .children(rows);
            return div()
                .flex()
                .flex_col()
                .gap(px(SECTION_GAP))
                .child(section(t("Installed cursor themes"), palette, None))
                .child(
                    tonal(palette.surface_container_low, palette)
                        .p(px(GROUP_PAD))
                        .child(list),
                );
        }
    };
    div().flex().flex_col().child(block)
}

/// The height of the list block (its section label included where it has one).
fn theme_list_h(themes: Option<&[ThemeRow]>) -> f32 {
    match themes {
        None => LOADING_H,
        Some([]) => EMPTY_H + CARD_PAD * 2.0,
        Some(themes) => {
            let content_h =
                themes.len() as f32 * ROW_H + themes.len().saturating_sub(1) as f32 * GROUP_GAP;
            SECTION_H_PX
                + SECTION_GAP
                + GROUP_PAD * 2.0
                + content_h.min(LIST_MAX_H - GROUP_PAD * 2.0)
        }
    }
}

/// Why the last apply failed, with Retry.
fn error_card(error: &str, palette: &MandaraPalette) -> Div {
    div()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .p(px(CARD_PAD))
        .bg(palette.urgent_coral.with_alpha(ERROR_FILL).hsla())
        .row()
        .items_start()
        .gap(px(tokens::SM))
        .child(icon("alert", NOTE_ICON, palette.urgent_coral))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(tokens::SM))
                .child(
                    div()
                        .text_size(px(text::BODY_S))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.urgent_coral.hsla())
                        .child(t("Cursor theme")),
                )
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .line_height(gpui::relative(LEADING))
                        .text_color(palette.on_surface_variant.hsla())
                        .child(paragraph(error)),
                )
                .child(
                    div()
                        .id("cursors-retry")
                        .h(px(PILL_H))
                        .px(px(PILL_PAD_X))
                        .rounded_full()
                        .row()
                        .items_center()
                        .gap(px(tokens::XS))
                        .cursor_pointer()
                        .bg(palette.urgent_coral.with_alpha(alpha::SELECTED).hsla())
                        .hover(|s| {
                            s.bg(palette
                                .urgent_coral
                                .with_alpha(alpha::SELECTED * 2.0)
                                .hsla())
                        })
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.urgent_coral.hsla())
                        .child(icon("refresh", PILL_ICON, palette.urgent_coral))
                        .child(t("Retry"))
                        .on_click(|_, _, cx| retry(cx)),
                ),
        )
}

/// A quiet note (the X11 default cursor is the person's own file).
fn note_card(note: &str, palette: &MandaraPalette) -> Div {
    div()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .p(px(CARD_PAD))
        .bg(palette.warning_amber.with_alpha(NOTE_FILL).hsla())
        .row()
        .items_start()
        .gap(px(tokens::SM))
        .child(icon("info", NOTE_ICON, palette.warning_amber))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(text::LABEL))
                .line_height(gpui::relative(LEADING))
                .text_color(palette.on_surface_variant.hsla())
                .child(paragraph(note)),
        )
}

/// Where a theme and size go: live on a supported compositor, or saved for
/// the next run.
fn footer_line(cx: &mut App) -> String {
    let target = crate::hub::hub(cx)
        .read(cx)
        .compositor
        .as_ref()
        .map(|c| c.target());
    match target {
        Some(target) => tf(
            "Applies live on {compositor}; apps started from now on use it too.",
            &[("compositor", &target.name().to_string())],
        ),
        None => tf(
            "Saved now; applied the next time Mandara runs under a supported compositor ({compositors}).",
            &[(
                "compositors",
                &mandara_config::compositor::Target::ALL
                    .map(mandara_config::compositor::Target::name)
                    .join(", "),
            )],
        ),
    }
}

fn footer(palette: &MandaraPalette, cx: &mut App) -> Div {
    let line = footer_line(cx);
    div()
        .text_size(px(text::LABEL))
        .line_height(gpui::relative(LEADING))
        .text_color(palette.on_surface_variant.hsla())
        .child(paragraph(&line))
}

#[allow(clippy::too_many_arguments)]
fn panel(
    palette: &MandaraPalette,
    window: &mut Window,
    cx: &mut App,
    panel_cx: &PanelCx,
    size_cell: &Rc<Cell<gpui::Size<gpui::Pixels>>>,
) -> AnyElement {
    live().borrow().views.track(window);
    let cfg = config(cx).read(cx).snapshot();
    let active = cfg.compositor.input.cursor.theme.clone();
    let cursor_size = effective_size(&cfg);
    let themes = installed_themes(cx);

    // The hero preview at the current size and one preview per row.
    let shown = active
        .clone()
        .or_else(|| std::env::var("XCURSOR_THEME").ok())
        .unwrap_or_else(|| "default".into());
    let at = quantize(cursor_size);
    request_preview(&shown, at, window, cx);
    if let Some(rows) = themes.as_ref() {
        for row in rows.iter() {
            request_preview(&row.name, ROW_PREVIEW_PX, window, cx);
        }
    }
    let hero_preview = preview(&shown, at);

    let (error, note) = {
        let l = live();
        let lb = l.borrow();
        (lb.error.clone(), lb.note.clone())
    };
    let error_h = error.as_deref().map_or(0.0, |e| {
        CARD_PAD * 2.0 + LINE_H + tokens::SM + note_lines(e) as f32 * LINE_H + tokens::SM + PILL_H
    });
    let note_h = note
        .as_deref()
        .map_or(0.0, |n| CARD_PAD * 2.0 + note_lines(n) as f32 * LINE_H);

    let list_h = theme_list_h(themes.as_deref());
    let footer_lines = note_lines(&footer_line(cx));
    let height = PAD * 2.0
        + HEADER_H
        + GAP
        + HERO_H
        + if error.is_some() { GAP + error_h } else { 0.0 }
        + if note.is_some() { GAP + note_h } else { 0.0 }
        + GAP
        + list_h
        + GAP
        + footer_lines as f32 * LINE_H;
    size_cell.set(size(px(PANEL_W), px(height)));

    let blocks: Vec<AnyElement> = [
        Some(header(palette).into_any_element()),
        Some(
            hero(
                active.as_deref(),
                cursor_size,
                at,
                hero_preview.as_ref(),
                palette,
            )
            .into_any_element(),
        ),
        error
            .as_deref()
            .map(|e| error_card(e, palette).into_any_element()),
        note.as_deref()
            .map(|n| note_card(n, palette).into_any_element()),
        Some(theme_list(themes.as_deref(), active.as_deref(), palette).into_any_element()),
        Some(footer(palette, cx).into_any_element()),
    ]
    .into_iter()
    .flatten()
    .collect();

    div()
        .size_full()
        .p(px(PAD))
        .flex()
        .flex_col()
        .gap(px(GAP))
        .children(
            blocks
                .into_iter()
                .enumerate()
                .map(|(i, block)| reveal(panel_cx, i, block)),
        )
        .into_any_element()
}

// ── Registration ─────────────────────────────────────────────────────────

pub fn register(r: &mut PluginRegistry) {
    r.register(
        PluginManifest::builtin(
            ID,
            tk("Cursor themes"),
            tk("Install, preview and apply cursor themes, live, with size and hiding options"),
            None,
        )
        .opt_in(),
        |window, cx, panel_cx| {
            let size_cell = Rc::new(Cell::new(size(
                px(PANEL_W),
                px(PAD * 2.0 + HEADER_H + GAP + HERO_H + GAP + LOADING_H + GAP + LINE_H),
            )));
            let sc = size_cell.clone();
            let view = fn_view(
                None,
                move |palette, window, cx| panel(palette, window, cx, &panel_cx, &sc),
                window,
                cx,
            );
            PluginInstance {
                panel: Some(PanelSpec {
                    view,
                    size: size_cell,
                }),
                ..PluginInstance::empty()
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_slider_maps_to_the_compositor_limits() {
        assert_eq!(SIZE_RANGE, mandara_config::input::limits::CURSOR_SIZE);
        assert_eq!(size_from_fraction(0.0), SIZE_RANGE.0);
        assert_eq!(size_from_fraction(1.0), SIZE_RANGE.1);
        assert_eq!(size_from_fraction(4.0), SIZE_RANGE.1);
        assert_eq!(size_fraction(SIZE_RANGE.0), 0.0);
        assert_eq!(size_fraction(SIZE_RANGE.1), 1.0);
        for value in [SIZE_RANGE.0, 24, 48, 100, SIZE_RANGE.1] {
            let back = size_from_fraction(size_fraction(value));
            assert!(back.abs_diff(value) <= 1, "{value} -> {back}");
        }
        assert!((SIZE_RANGE.0..=SIZE_RANGE.1).contains(&DEFAULT_SIZE));
    }

    #[test]
    fn previews_are_decoded_at_a_few_sizes() {
        assert_eq!(quantize(24), 24);
        assert_eq!(quantize(25), 32);
        assert_eq!(quantize(8), 8);
        assert_eq!(quantize(SIZE_RANGE.1), SIZE_RANGE.1);
        assert!(quantize(SIZE_RANGE.0) >= SIZE_RANGE.0);
        // The decoded size is a step, so a drag decodes a handful of images.
        assert_eq!(quantize(100) % PREVIEW_STEP, 0);
    }

    #[test]
    fn a_theme_is_named_by_its_catalog_entry_or_its_folder() {
        let (theme, variant) = (&catalog::CATALOG[0], &catalog::CATALOG[0].variants[0]);
        assert_eq!(
            display_name(variant.theme),
            format!("{} · {}", theme.name, tr(variant.label))
        );
        assert_eq!(display_name("My-Own-Cursors"), "My-Own-Cursors");
    }

    #[test]
    fn a_row_says_where_its_theme_came_from() {
        let row = |by_mandara, verified| ThemeRow {
            name: "Mine".into(),
            catalog: None,
            by_mandara,
            verified,
        };
        assert_eq!(supporting_line(&row(true, true)), t("Installed by Mandara"));
        assert_eq!(
            supporting_line(&row(false, true)),
            t("From a package or your folders")
        );
        assert_eq!(
            supporting_line(&row(true, false)),
            t("Imported · unverified")
        );
    }

    #[test]
    fn wrapped_notes_keep_a_bounded_height() {
        assert_eq!(note_lines(""), 1);
        assert_eq!(note_lines(&"x".repeat(60)), 2);
        assert_eq!(note_lines(&"x".repeat(10_000)), NOTE_MAX_LINES);
    }
}
