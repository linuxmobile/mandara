//! Wallpaper plugin: a bar button that opens the picker, a quick gallery
//! panel, and documented commands to list, set, randomise and pick
//! wallpapers.
//!
//! The panel is a shortcut, not a second picker: the full-screen picker (the
//! bar button) keeps the carousel, Wallhaven and the generator, while the
//! panel is one calm column for the common job of switching to a wallpaper
//! you can see, changing how it fills the screen and letting the theme follow
//! its colours.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, AsyncApp, Div, EntityId, FontWeight, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Subscription, Window, div, img, prelude::FluentBuilder as _, px, size,
};
use mandara_config::desktop::WallpaperFill;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::fn_view;
use super::panel_fx::{ViewSet, chip, rim, switch};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{icon_button, text, tokens};
use crate::state::{config, shell, update_config};
use crate::style::ClipRounded as _;
use crate::wallpaper::{Preview, Thumbnails, apply, directory, list, preview as load_preview, thumbnails};

pub const ID: &str = "wallpaper";

/// Bar glyph size.
const BAR_ICON_PX: f32 = 15.0;
/// Default `wallpaper render-preview` size in pixels.
const PREVIEW_SIZE: (u32, u32) = (2560, 1440);

// ── Panel layout ─────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, one hero (the
// wallpaper in use), calm grouped rows below it, and one strong tone (the
// selected wallpaper). Tone separates; there are no dividers. Every colour
// is a semantic palette role, so light and dark both work.

/// The panel's width, inner padding and the gap between its blocks.
const PANEL_W: f32 = 360.0;
const INITIAL_H: f32 = 420.0;
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Outer cards: their radius, padding and the gap inside them.
const CARD_RADIUS: f32 = 20.0;
const CARD_PAD: f32 = tokens::LG;
const CARD_GAP: f32 = tokens::SM;
/// Nested blocks: seats, thumbnails and rows.
const INNER_RADIUS: f32 = tokens::MD + 2.0;
const THUMB_RADIUS: f32 = tokens::SM + 2.0;
/// A seat's glyph as a share of the seat's side.
const SEAT_GLYPH_SHARE: f32 = 0.48;
const SMALL_ICON_PX: f32 = 14.0;
const CHECK_PX: f32 = 16.0;

/// The header: its height, glyph seat, gap to the titles and the folder
/// button.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::MD;
const HEADER_BUTTON: f32 = 36.0;

/// The hero: its picture, the name / resolution row and the fit pills.
const HERO_PIC_H: f32 = 144.0;
const HERO_INFO_H: f32 = 40.0;
const FIT_H: f32 = 32.0;
const FIT_INSET: f32 = 3.0;
const HERO_H: f32 = CARD_PAD * 2.0 + HERO_PIC_H + CARD_GAP + HERO_INFO_H + CARD_GAP + FIT_H;
/// A big glyph in an empty or loading picture.
const BIG_GLYPH_PX: f32 = 28.0;
/// The retry button beside a failed preview.
const RETRY_PX: f32 = 28.0;

/// The list card: its padding, a section label, rows and the gap between
/// them.
const LIST_PAD: f32 = tokens::SM;
const LABEL_H: f32 = 18.0;
const ROW_H: f32 = 52.0;
const ROW_GAP: f32 = tokens::XS;
const ROW_SEAT: f32 = 36.0;
const ROW_THUMB_W: f32 = 52.0;
const ROW_THUMB_H: f32 = 32.0;
/// Rows the list shows before it scrolls.
const LIST_ROWS: usize = 3;
/// Wallpapers whose thumbnails the list asks for at once.
const MAX_THUMBS: usize = 12;

/// An option row: its height.
const OPTION_H: f32 = 52.0;

/// A wallpaper's preview: its path and what loading it gave.
type PreviewSlot = (PathBuf, Result<Preview, String>);

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, mandara_i18n::tk("Wallpaper"), mandara_i18n::tk("Wallpaper picker and desktop background"),Some(Zone::Right)), |window, cx, _| {
        let bar = fn_view(None, |palette, _, _| div().flex().items_center().child(icon("image", crate::style::bar_icon(BAR_ICON_PX), palette.on_surface)).into_any_element(), window, cx);
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(INITIAL_H))));
        let view = View { size_cell: size_cell.clone() };
        let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: size_cell }),
            on_click: Some(std::rc::Rc::new(|_, cx| {
                let open = !shell(cx).read(cx).wallpaper_open;
                shell(cx).update(cx, |s, cx| s.set_wallpaper_picker(open, cx));
            })),
            ..PluginInstance::empty()
        }
    });
    r.command(
        ID,
        CommandSpec::new("wallpaper picker", mandara_i18n::tk("Open, close or toggle the wallpaper picker"), |a, cx| {
            if !config(cx).read(cx).get().wallpaper.picker {
                return Err("the wallpaper picker is switched off (Mandara Studio → Wallpaper)".into());
            }
            let open = match a.str(0)? {
                "open" => true,
                "close" => false,
                _ => !shell(cx).read(cx).wallpaper_open,
            };
            shell(cx).update(cx, |s, cx| s.set_wallpaper_picker(open, cx));
            Ok(json!({ "open": open }))
        })
        .arg(ArgSpec::required("action", ArgKind::Enum, mandara_i18n::tk("what to do")).choices(&["open", "close", "toggle"]))
        .example("wallpaper picker toggle"),
    );
    r.command(
        ID,
        CommandSpec::new("wallpaper list", mandara_i18n::tk("Images and videos in the wallpaper folder (optionally filtered)"), |a, cx| {
            let q = a.rest(0).to_lowercase();
            let items: Vec<String> = list(&directory(cx))
                .into_iter()
                .filter(|p| q.is_empty() || p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().contains(&q)))
                .map(|p| p.display().to_string())
                .collect();
            let videos = items.iter().filter(|p| mandara_media::is_video(std::path::Path::new(p))).count();
            Ok(json!({ "directory": directory(cx), "count": items.len(), "videos": videos, "items": items }))
        })
        .arg(ArgSpec::optional("filter", ArgKind::String, mandara_i18n::tk("substring of the file name"))),
    );
    r.command(
        ID,
        CommandSpec::new("wallpaper current", mandara_i18n::tk("The wallpaper Mandara is drawing"), |_, cx| {
            let w = &config(cx).read(cx).get().wallpaper;
            let video = w.path.as_deref().is_some_and(mandara_media::is_video);
            Ok(json!({ "path": w.path, "video": video, "drawing": w.enabled, "match_colors": w.match_colors }))
        }),
    );
    r.command(
        ID,
        CommandSpec::new("wallpaper set", mandara_i18n::tk("Set the wallpaper from an image or video path"), |a, cx| {
            let path = mandara_config::paths::expand_tilde(&a.rest(0));
            if !path.is_file() {
                return Err(format!("no such image: {}", path.display()));
            }
            apply(path.clone(), cx);
            Ok(json!({ "path": path }))
        })
        .arg(ArgSpec::required("path", ArgKind::String, mandara_i18n::tk("image, or AV1 video (.webm, .mkv, .ivf)")))
        .example("wallpaper set ~/Pictures/Wallpapers/dunes.jpg")
        .example("wallpaper set ~/Pictures/Wallpapers/tide.webm"),
    );
    r.command(
        ID,
        CommandSpec::new("wallpaper random", mandara_i18n::tk("Pick a random image or video from the wallpaper folder"), |_, cx| {
            let all = list(&directory(cx));
            if all.is_empty() {
                return Err(format!("no images in {}", directory(cx).display()));
            }
            let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as usize).unwrap_or(0);
            let path = all[n % all.len()].clone();
            apply(path.clone(), cx);
            Ok(json!({ "path": path }))
        }),
    );
    r.command(
        ID,
        CommandSpec::new_output("wallpaper depth-mask", mandara_i18n::tk("Show or regenerate the depth mask of the current wallpaper (the depth plugin's `depth status` / `depth regenerate`)"), |a, cx| {
            let w = config(cx).read(cx).get().wallpaper.clone();
            let path = w.path.clone().ok_or("no wallpaper is set")?;
            let request = crate::depth::Request::of(&w);
            let masks = crate::depth::masks(cx);
            match a.str(0)? {
                "regenerate" => {
                    let request = request.ok_or("the depth effect is off (Mandara Studio → Wallpaper)")?;
                    let (tx, rx) = async_channel::bounded(1);
                    masks.update(cx, |m, cx| m.regenerate(&path, request, Some(tx), cx));
                    Ok(Output::Pending(rx))
                }
                _ => {
                    let status = masks.read(cx).known(&path, request);
                    Ok(Output::Value(match status {
                        Some(crate::depth::MaskStatus::Ready(r)) => json!({ "wallpaper": path, "mask": r.path, "source": r.source, "detail": r.detail }),
                        Some(crate::depth::MaskStatus::Unavailable(why)) => json!({ "wallpaper": path, "mask": null, "reason": why }),
                        Some(crate::depth::MaskStatus::Pending) => json!({ "wallpaper": path, "mask": null, "reason": "generating" }),
                        None => json!({ "wallpaper": path, "mask": null, "reason": if w.desktop_clock { "not requested yet" } else { "desktop clock is off" }, "custom_path": crate::depth::user_mask_path(&path) }),
                    }))
                }
            }
        })
        .arg(ArgSpec::required("action", ArgKind::Enum, mandara_i18n::tk("what to do")).choices(&["status", "regenerate"]))
        .example("wallpaper depth-mask regenerate"),
    );
    r.command(
        ID,
        CommandSpec::new_output("wallpaper render-preview", mandara_i18n::tk("Render the desktop canvas (wallpaper, clock, subject) to a PNG"), |a, cx| {
            let cfg = config(cx).read(cx).snapshot();
            let wallpaper = match a.get(2) {
                Some(p) => mandara_config::paths::expand_tilde(p),
                None => cfg.wallpaper.path.clone().ok_or("no wallpaper is set")?,
            };
            if !wallpaper.is_file() {
                return Err(format!("no such image: {}", wallpaper.display()));
            }
            let out = crate::desktop::preview_path(a.str(0)?);
            let size = match a.get(1) {
                Some(s) => crate::desktop::parse_size(s).ok_or("size must look like 2560x1440")?,
                None => PREVIEW_SIZE,
            };
            let now = chrono::Local::now().naive_local();
            let input = crate::desktop::PreviewInput {
                wallpaper,
                out,
                size,
                // `3840x2160@1.5`: physical size and output scale.
                scale: a.get(1).map(crate::desktop::parse_scale).unwrap_or(1.0),
                cfg: cfg.wallpaper.clone(),
                lines: crate::desktop::clock_lines(&now, cfg.wallpaper.clock_style, cfg.general.clock_24h),
                date: cfg.wallpaper.show_date.then(|| crate::desktop::date_line(&cfg, cfg.wallpaper.show_weather, cx)),
                fonts: crate::fonts::fonts(cx),
                primary: mandara_core::theme_entity(cx).read(cx).sample(std::time::Instant::now()).0.primary,
                widgets: crate::backdrop::widgets::WidgetScene {
                    items: cfg.desktop.widgets.painted().cloned().collect(),
                    on_surface: mandara_core::theme_entity(cx).read(cx).target().on_surface,
                    weather: crate::hub::hub(cx).read(cx).weather.weather.clone().map(|w| (crate::plugins::weather::condition_icon(w.condition, w.is_day), cfg.units().format_degrees(w.temp))),
                    units: cfg.units(),
                    h24: cfg.general.clock_24h,
                    rtl: cfg.general.locale.is_rtl(),
                    ..Default::default()
                },
            };
            let (tx, rx) = async_channel::bounded(1);
            std::thread::Builder::new()
                .name("mandara-preview".into())
                .spawn(move || {
                    let _ = tx.send_blocking(crate::desktop::render_preview(input).map(|v| v.to_string()));
                })
                .map_err(|e| e.to_string())?;
            Ok(Output::Pending(rx))
        })
        .arg(ArgSpec::required("path", ArgKind::String, mandara_i18n::tk("PNG file to write")))
        .arg(ArgSpec::optional("size", ArgKind::String, mandara_i18n::tk("WIDTHxHEIGHT in pixels (default 2560x1440)")))
        .arg(ArgSpec::optional("wallpaper", ArgKind::String, mandara_i18n::tk("another image to preview (default: the current wallpaper)")))
        .example("wallpaper render-preview /tmp/desktop.png 1920x1080"),
    );
}

// ── Panel state ──────────────────────────────────────────────────────────

/// What the panel read and drew, kept across renders (the panel is a
/// `FnView`, so its state lives here, keyed by the view that rendered last).
#[derive(Default)]
struct PanelState {
    /// The view this state belongs to: a new panel entity is a fresh open,
    /// so the last one's session is dropped.
    view: Option<EntityId>,
    /// Bumped on every fresh open: a late task never writes into a newer one.
    generation: u64,
    loading: bool,
    loaded: bool,
    /// The folder the list was read from (a change reloads it).
    dir: Option<PathBuf>,
    /// Every wallpaper in the folder, as last read.
    all: Vec<PathBuf>,
    /// The preview of the wallpaper in use, and the one being loaded.
    preview: Option<PreviewSlot>,
    preview_loading: Option<PathBuf>,
    /// Thumbnails and previews drawn this session, released when it ends.
    drawn: HashSet<PathBuf>,
    views: ViewSet,
}

thread_local! {
    static STATE: Rc<RefCell<PanelState>> = Rc::new(RefCell::new(PanelState::default()));
}

fn state() -> Rc<RefCell<PanelState>> {
    STATE.with(|s| s.clone())
}

fn with_state<T>(f: impl FnOnce(&mut PanelState) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// Drops the decoded bitmaps of everything this session drew.
fn forget_drawn(cx: &mut App) {
    let drawn = with_state(|s| std::mem::take(&mut s.drawn));
    for path in drawn {
        crate::image_cache::forget_path(&path, cx);
    }
}

/// Starts a fresh session when the panel is a new view, so nothing from the
/// last open is drawn again.
fn begin_frame(window: &Window, cx: &mut App) {
    let view = window.current_view();
    with_state(|s| s.views.track(window));
    let fresh = with_state(|s| {
        match s.view {
            Some(previous) if previous == view => return false,
            // Another instance of the panel is still open: share its state.
            Some(previous) if cx.entity_alive(previous) => return false,
            _ => {}
        }
        s.view = Some(view);
        s.generation += 1;
        s.loading = false;
        s.loaded = false;
        s.all.clear();
        s.preview = None;
        s.preview_loading = None;
        true
    });
    if fresh {
        forget_drawn(cx);
    }
}

/// Reads the wallpaper folder once per session (or when it changes), off
/// the UI thread.
fn ensure_list(cx: &mut App) {
    let dir = directory(cx);
    let start = with_state(|s| {
        if s.loading || (s.loaded && s.dir.as_ref() == Some(&dir)) {
            None
        } else {
            s.loading = true;
            s.dir = Some(dir.clone());
            Some(s.generation)
        }
    });
    let Some(generation) = start else { return };
    let read = dir.clone();
    let task = cx.background_executor().spawn(async move { list(&read) });
    let st = state();
    cx.spawn(async move |cx: &mut AsyncApp| {
        let all = task.await;
        cx.update(|cx| {
            let views = {
                let mut s = st.borrow_mut();
                // A newer session: it reset the state already.
                if s.generation != generation {
                    return;
                }
                s.loading = false;
                // The folder changed meanwhile: the next render reads it.
                if s.dir.as_ref() != Some(&dir) {
                    return;
                }
                s.loaded = true;
                s.all = all;
                s.views.clone()
            };
            views.notify(cx);
        });
    })
    .detach();
}

/// Loads the large preview of `path` (and its real resolution) off the UI
/// thread, once per path.
fn ensure_preview(path: &Path, cx: &mut App) {
    let start = with_state(|s| {
        if s.preview.as_ref().is_some_and(|(p, _)| p.as_path() == path) || s.preview_loading.as_deref() == Some(path) {
            return false;
        }
        s.preview = None;
        s.preview_loading = Some(path.to_path_buf());
        true
    });
    if !start {
        return;
    }
    let job = path.to_path_buf();
    let work = job.clone();
    let task = cx.background_executor().spawn(async move { load_preview(&work) });
    let st = state();
    cx.spawn(async move |cx: &mut AsyncApp| {
        let result = task.await;
        cx.update(|cx| {
            let views = {
                let mut s = st.borrow_mut();
                // A newer wallpaper was picked meanwhile: this one is stale.
                if s.preview_loading.as_deref() != Some(job.as_path()) {
                    return;
                }
                s.preview_loading = None;
                if let Ok(p) = &result {
                    s.drawn.insert(p.file.clone());
                }
                s.preview = Some((job.clone(), result));
                s.views.clone()
            };
            views.notify(cx);
        });
    })
    .detach();
}

// ── Thumbnails ──────────────────────────────────────────────────────────

/// Most views remembered as waiting for a picture at once.
const MAX_WAITING_VIEWS: usize = 32;

thread_local! {
    /// The views drawing a picture the thumbnail worker hasn't made yet, and
    /// the one observer that redraws them when it finishes something.
    static WAITING: RefCell<(Option<Subscription>, Vec<EntityId>)> = const { RefCell::new((None, Vec::new())) };
}

/// Redraws the view being rendered once the thumbnail worker finishes a job.
fn redraw_when_made(window: &Window, thumbs: &gpui::Entity<Thumbnails>, cx: &mut App) {
    let view = window.current_view();
    let observing = WAITING.with(|w| {
        let mut w = w.borrow_mut();
        if !w.1.contains(&view) {
            if w.1.len() >= MAX_WAITING_VIEWS {
                w.1.remove(0);
            }
            w.1.push(view);
        }
        w.0.is_some()
    });
    if !observing {
        let subscription = cx.observe(thumbs, |_, cx| {
            let views = WAITING.with(|w| std::mem::take(&mut w.borrow_mut().1));
            for view in views {
                if cx.entity_alive(view) {
                    cx.notify(view);
                }
            }
        });
        WAITING.with(|w| w.borrow_mut().0 = Some(subscription));
    }
}

// ── Panel pieces ────────────────────────────────────────────────────────

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// A glyph on its tonal seat.
fn seat(glyph: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(glyph, side * SEAT_GLYPH_SHARE, ink))
}

/// Ink that reads on a filled tone.
fn ink_on(fill: Color, palette: &MandaraPalette) -> Color {
    fill.best_on(palette.on_surface, palette.on_primary)
}

/// A wallpaper's display name: its file stem, dashes and underscores as
/// spaces (`Dune-Night_01` → `Dune Night 01`).
fn wallpaper_name(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().replace(['-', '_'], " ")).unwrap_or_else(|| path.display().to_string())
}

/// The visible height of the list for `count` wallpapers.
fn list_scroll_h(count: usize) -> f32 {
    let rows = count.clamp(1, LIST_ROWS);
    rows as f32 * ROW_H + rows.saturating_sub(1) as f32 * ROW_GAP
}

/// The panel height for `count` wallpapers: the list shows at most
/// [`LIST_ROWS`] rows, then scrolls.
fn panel_height(count: usize) -> f32 {
    let list_h = LIST_PAD * 2.0 + LABEL_H + ROW_GAP + list_scroll_h(count);
    let options_h = LIST_PAD * 2.0 + OPTION_H * 2.0 + ROW_GAP;
    PAD * 2.0 + HEADER_H + GAP + HERO_H + GAP + list_h + GAP + options_h
}

/// The header: a glyph seat, the title and the folder it browses.
fn header(palette: &MandaraPalette, folder: PathBuf) -> Div {
    let shown = folder.display().to_string();
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("image", HEADER_SEAT, palette.surface_container_high, palette.primary))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(palette.on_surface.hsla()).child(t("Wallpaper")))
                .child(div().text_size(px(text::BODY_S)).truncate().text_color(palette.on_surface_variant.hsla()).child(ltr_isolate(&shown))),
        )
        .child(icon_button("wallpaper-folder", "folder", HEADER_BUTTON, palette.on_surface_variant, Some(palette.surface_container_high), move |_, cx| {
            crate::opener::open_path(&folder, cx)
        }))
}

/// The fit modes the hero offers, in reading order: `(id, label, value)`.
const FIT_MODES: [(&str, &str, WallpaperFill); 5] = [
    ("wallpaper-fit-fill", "Fill", WallpaperFill::Cover),
    ("wallpaper-fit-fit", "Fit", WallpaperFill::Contain),
    ("wallpaper-fit-stretch", "Stretch", WallpaperFill::Stretch),
    ("wallpaper-fit-center", "Center", WallpaperFill::Center),
    ("wallpaper-fit-tile", "Tile", WallpaperFill::Tile),
];

/// One segment per fit mode, in a connected pill track.
fn fit_pills(fill: WallpaperFill, palette: &MandaraPalette) -> Div {
    div()
        .h(px(FIT_H))
        .w_full()
        .flex_none()
        .rounded_full()
        .p(px(FIT_INSET))
        .row()
        .items_center()
        .gap(px(FIT_INSET))
        .bg(palette.surface_container_high.hsla())
        .children(FIT_MODES.map(|(id, label, mode)| {
            let selected = fill == mode;
            div()
                .id(id)
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::MEDIUM)
                .when(selected, |el| el.bg(palette.primary.hsla()).text_color(palette.on_primary.hsla()))
                .when(!selected, |el| {
                    el.cursor_pointer()
                        .text_color(palette.on_surface_variant.hsla())
                        .hover(|s| s.bg(palette.surface_container.hsla()).text_color(palette.on_surface.hsla()))
                        .on_click(move |_, _, cx| update_config(cx, move |c| c.wallpaper.fill = mode))
                })
                .child(t(label))
        }))
}

/// The solid-colour hero of a desktop with no wallpaper.
fn solid_picture(palette: &MandaraPalette) -> Div {
    div()
        .h(px(HERO_PIC_H))
        .w_full()
        .flex_none()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .bg(palette.surface_container_high.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon("image", BIG_GLYPH_PX, palette.primary))
}

/// A quiet glyph and word for a picture that is loading or unreadable.
fn picture_mark(glyph: &'static str, ink: Color, label: &'static str, palette: &MandaraPalette) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(tokens::XS))
        .child(icon(glyph, BIG_GLYPH_PX, ink))
        .child(div().text_size(px(text::LABEL)).text_color(ink.hsla()).child(t(label)))
        .bg(palette.surface_dim.hsla())
}

/// The wallpaper picture: the image when it is ready, else a designed
/// loading or unreadable state, with a video badge.
fn picture(path: &Path, shown: Option<PathBuf>, failed: bool, palette: &MandaraPalette) -> Div {
    let base = div()
        .relative()
        .h(px(HERO_PIC_H))
        .w_full()
        .flex_none()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .clip_rounded()
        .bg(palette.surface_dim.hsla())
        .flex()
        .items_center()
        .justify_center();
    let base = match shown {
        Some(p) => base.child(img(p).size_full().object_fit(ObjectFit::Contain)),
        None if failed => base.child(picture_mark("alert", palette.urgent_coral, "Broken", palette)),
        None => base.child(picture_mark("image", palette.on_surface_variant.with_alpha(crate::kit::alpha::SELECTED), "Loading…", palette)),
    };
    base.when(mandara_media::is_video(path), |el| {
        el.child(div().absolute().top(px(tokens::SM)).inset_start(px(tokens::SM)).child(chip("play", t("Video"), palette.primary, palette)))
    })
}

/// The hero: the wallpaper in use, large, with its name, resolution and fit.
fn hero(path: Option<&Path>, fill: WallpaperFill, preview: Option<&PreviewSlot>, thumb: Option<PathBuf>, thumb_failed: bool, retry: Option<AnyElement>, palette: &MandaraPalette) -> AnyElement {
    let pic = match path {
        None => solid_picture(palette),
        Some(path) => {
            let shown = match preview {
                Some((_, Ok(p))) => Some(p.file.clone()),
                _ => thumb.clone(),
            };
            let failed = preview.is_some_and(|(_, r)| r.is_err()) || (shown.is_none() && thumb_failed);
            picture(path, shown, failed, palette)
        }
    };
    let info = match path {
        None => div()
            .h(px(HERO_INFO_H))
            .row()
            .items_center()
            .gap(px(tokens::SM))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).truncate().text_color(palette.on_surface.hsla()).child(t("No wallpaper yet")))
                    .child(div().text_size(px(text::LABEL)).truncate().text_color(palette.on_surface_variant.hsla()).child(t("Pick one from your folder below; it fades in on the desktop."))),
            ),
        Some(path) => {
            let kind = if mandara_media::is_video(path) { t("Video") } else { t("Image") };
            let (support, ink, trailing) = match preview {
                Some((_, Ok(p))) => (
                    kind.to_string(),
                    palette.on_surface_variant,
                    Some(div().font_features(tabular_nums()).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(ltr_isolate(&format!("{} × {}", p.size.0, p.size.1))).into_any_element()),
                ),
                Some((_, Err(e))) => (e.clone(), palette.urgent_coral, retry),
                None => (t("Loading…").to_string(), palette.on_surface_variant, None),
            };
            div()
                .h(px(HERO_INFO_H))
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).truncate().text_color(palette.on_surface.hsla()).child(wallpaper_name(path)))
                        .child(div().text_size(px(text::LABEL)).truncate().text_color(ink.hsla()).child(support)),
                )
                .when_some(trailing, |el, trailing| el.child(trailing))
        }
    };
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .child(pic)
        .child(info)
        .child(fit_pills(fill, palette))
        .into_any_element()
}

/// A wallpaper row: thumbnail, name, kind and a check when selected.
fn wallpaper_row(ix: usize, path: &Path, thumb: Option<PathBuf>, failed: bool, selected: bool, palette: &MandaraPalette) -> AnyElement {
    let ink = if selected { ink_on(palette.primary_container, palette) } else { palette.on_surface };
    let quiet = if selected { ink.with_alpha(crate::kit::alpha::SECONDARY_TEXT) } else { palette.on_surface_variant };
    let seat_bg = if selected { palette.surface_container_low } else { palette.surface_container_high };
    let kind = if mandara_media::is_video(path) { t("Video") } else { t("Image") };
    let ready = thumb.is_some();
    let target = path.to_path_buf();
    div()
        .id(("wallpaper-row", ix))
        .h(px(ROW_H))
        .flex_none()
        .px(px(tokens::SM))
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .cursor_pointer()
        .bg(if selected { palette.primary_container.hsla() } else { palette.surface_container.hsla() })
        .when(!selected, |el| el.hover(|s| s.bg(palette.surface_container_high.hsla())))
        .child(
            div()
                .w(px(ROW_THUMB_W))
                .h(px(ROW_THUMB_H))
                .flex_none()
                .rounded(px(crate::style::radius(THUMB_RADIUS)))
                .clip_rounded()
                .bg(seat_bg.hsla())
                .flex()
                .items_center()
                .justify_center()
                .when_some(thumb, |el, p| el.child(img(p).size_full().object_fit(ObjectFit::Cover)))
                .when(!ready && failed, |el| el.child(icon("alert", SMALL_ICON_PX, palette.urgent_coral)))
                .when(!ready && !failed, |el| el.child(icon("image", SMALL_ICON_PX, quiet))),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).truncate().text_color(ink.hsla()).child(wallpaper_name(path)))
                .child(div().text_size(px(text::LABEL)).truncate().text_color(quiet.hsla()).child(kind)),
        )
        .when(selected, |el| el.child(icon("check", CHECK_PX, ink)))
        .on_click(move |_, _, cx| apply(target.clone(), cx))
        .into_any_element()
}

/// A quiet, non-clickable row (loading, empty folder).
fn note_row(glyph: &'static str, label: String, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(ROW_H))
        .flex_none()
        .px(px(tokens::SM))
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .bg(palette.surface_container.hsla())
        .child(seat(glyph, ROW_SEAT, palette.surface_container_high, palette.on_surface_variant))
        .child(div().flex_1().min_w(px(0.0)).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).line_clamp(2).child(label))
        .into_any_element()
}

/// A setting row: seat, title, supporting line and a switch.
fn option_row(id: &'static str, glyph: &'static str, title: &'static str, support: &'static str, on: bool, palette: &MandaraPalette, on_click: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    div()
        .id(id)
        .h(px(OPTION_H))
        .flex_none()
        .px(px(tokens::SM))
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .cursor_pointer()
        .hover(|s| s.bg(palette.surface_container.hsla()))
        .child(seat(glyph, ROW_SEAT, palette.surface_container_high, palette.primary))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).truncate().text_color(palette.on_surface.hsla()).child(t(title)))
                .child(div().text_size(px(text::LABEL)).truncate().text_color(palette.on_surface_variant.hsla()).child(t(support))),
        )
        .child(switch(on, palette))
        .on_click(move |_, window, cx| on_click(window, cx))
        .into_any_element()
}

/// The panel's only view: a closure over the shared state above.
struct View {
    size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>,
}

impl View {
    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        begin_frame(window, cx);
        ensure_list(cx);
        let cfg = config(cx).read(cx).snapshot();
        let current = cfg.wallpaper.path.clone();
        if let Some(path) = current.as_deref() {
            ensure_preview(path, cx);
        }
        let (loaded, all) = with_state(|s| (s.loaded, s.all.clone()));
        let preview = with_state(|s| s.preview.clone());

        // Thumbnails: the wallpaper in use and the first rows, nearest first.
        let thumbs = thumbnails(cx);
        let mut wanted: Vec<PathBuf> = all.iter().take(MAX_THUMBS).cloned().collect();
        if let Some(path) = current.clone() {
            wanted.insert(0, path);
        }
        thumbs.update(cx, |t, cx| t.request(wanted, cx));
        let (hero_thumb, hero_failed) = match current.as_deref() {
            Some(path) => {
                let t = thumbs.read(cx);
                (t.get(path).cloned(), t.failed(path))
            }
            None => (None, false),
        };
        let row_thumbs: Vec<(Option<PathBuf>, bool)> = {
            let t = thumbs.read(cx);
            all.iter().map(|p| (t.get(p).cloned(), t.failed(p))).collect()
        };
        let waiting = row_thumbs.iter().take(MAX_THUMBS).any(|(thumb, failed)| thumb.is_none() && !*failed);
        if waiting || (current.is_some() && hero_thumb.is_none() && !hero_failed) {
            redraw_when_made(window, &thumbs, cx);
        }
        // Keep what is drawn this session, to release it when the panel goes.
        with_state(|s| {
            if let Some(p) = &hero_thumb {
                s.drawn.insert(p.clone());
            }
            for (thumb, _) in &row_thumbs {
                if let Some(p) = thumb {
                    s.drawn.insert(p.clone());
                }
            }
            if let Some((_, Ok(p))) = &preview {
                s.drawn.insert(p.file.clone());
            }
        });

        self.size_cell.set(size(px(PANEL_W), px(panel_height(all.len()))));
        let folder = directory(cx);

        // The list: every wallpaper in the folder, the current one in the
        // strong tone with a check.
        let mut rows: Vec<AnyElement> = Vec::with_capacity(all.len().max(1));
        if !loaded {
            rows.push(note_row("refresh", t("Loading…").to_string(), palette));
        } else if all.is_empty() {
            rows.push(note_row("image", tf("No images in {directory}", &[("directory", &folder.display().to_string())]), palette));
        } else {
            for (ix, path) in all.iter().enumerate() {
                let (thumb, failed) = row_thumbs.get(ix).cloned().unwrap_or((None, false));
                let selected = current.as_deref() == Some(path.as_path());
                rows.push(wallpaper_row(ix, path, thumb, failed, selected, palette));
            }
        }

        let retry = preview.as_ref().is_some_and(|(_, r)| r.is_err()).then(|| {
            icon_button("wallpaper-retry", "refresh", RETRY_PX, palette.on_surface, Some(palette.surface_container_high), move |_, cx| {
                let views = with_state(|s| {
                    s.preview = None;
                    s.preview_loading = None;
                    s.views.clone()
                });
                views.notify(cx);
            })
            .into_any_element()
        });

        let count = div().font_features(tabular_nums()).text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(all.len().to_string());
        let list_card = tonal_card(palette.surface_container_low, palette)
            .p(px(LIST_PAD))
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .child(
                div()
                    .h(px(LABEL_H))
                    .row()
                    .items_center()
                    .justify_between()
                    .child(div().text_size(px(text::LABEL)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface_variant.hsla()).child(t("Wallpapers")))
                    .child(count),
            )
            .child(div().id("wallpaper-list").h(px(list_scroll_h(all.len()))).overflow_y_scroll().flex().flex_col().gap(px(ROW_GAP)).children(rows));

        let match_colors = cfg.wallpaper.match_colors;
        let share_login = cfg.wallpaper.share_with_login;
        let options_card = tonal_card(palette.surface_container_low, palette)
            .p(px(LIST_PAD))
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .child(option_row("wallpaper-match", "sun", "Match colors", "Theme follows these colors", match_colors, palette, move |_, cx| update_config(cx, |c| c.wallpaper.match_colors = !c.wallpaper.match_colors)))
            .child(option_row(
                "wallpaper-login",
                "user",
                "Show on the login screen",
                "Mandara Login shows your wallpaper when your account is picked (a copy goes to /var/lib/mandara-login)",
                share_login,
                palette,
                move |_, cx| update_config(cx, |c| c.wallpaper.share_with_login = !c.wallpaper.share_with_login),
            ));

        div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(header(palette, folder))
            .child(hero(current.as_deref(), cfg.wallpaper.fill, preview.as_ref(), hero_thumb, hero_failed, retry, palette))
            .child(list_card)
            .child(options_card)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_read_from_the_file_stem() {
        assert_eq!(wallpaper_name(Path::new("/pics/Dune-Night_01.jpg")), "Dune Night 01");
        assert_eq!(wallpaper_name(Path::new("/pics/tide.webm")), "tide");
    }

    #[test]
    fn every_fit_mode_has_one_segment() {
        for mode in [WallpaperFill::Cover, WallpaperFill::Contain, WallpaperFill::Stretch, WallpaperFill::Center, WallpaperFill::Tile] {
            assert_eq!(FIT_MODES.iter().filter(|(_, _, m)| *m == mode).count(), 1, "{mode:?}");
        }
    }

    #[test]
    fn the_panel_height_follows_the_rows_it_shows() {
        assert_eq!(panel_height(0), panel_height(1), "an empty list still shows one row");
        assert!(panel_height(2) > panel_height(1));
        assert_eq!(panel_height(3), panel_height(40), "the list scrolls past {LIST_ROWS} rows");
    }
}
