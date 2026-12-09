//! Icon themes: a gallery of fifty open-source icon themes to install,
//! preview and apply live, plus your own from an archive, a folder or a
//! link (Studio → Themes → Icons and the `icons list|install|apply|remove|
//! import` commands, registered with `system_admin`). Its panel is the
//! quick picker: the theme in use with a strip of its own icons, then the
//! installed themes to switch to.
//!
//! Opt-in: switched off, Mandara leaves icon configuration alone entirely
//! (no downloads, no GTK / Qt / KDE settings, no `gsettings`). Applying a
//! theme sets Mandara's own icons (`appearance.icon_theme`: the launcher,
//! dock and tray) and the desktop's (`mandara_services::icons::apply`);
//! `none` goes back to the desktop's own setting and puts back what
//! Mandara changed.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AsyncApp, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Window, div, img, prelude::FluentBuilder as _, px, size,
};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk, tr};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelSpec, PluginInstance, PluginManifest, PluginRegistry};
use mandara_services::icons::{self, apply, catalog, install};
use mandara_theme::{Color, MandaraPalette};
use serde_json::{Value, json};

use super::fn_view;
use super::panel_fx::{ViewSet, rim};
use crate::bidi::Bidi as _;
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::icons::icon;
use crate::kit::{text, tokens};
use crate::state::{config, update_config};

pub const ID: &str = mandara_config::upgrade::ICONS_ID;

/// Theme names `icons apply` takes for "follow the desktop".
const UNSET: [&str; 4] = ["none", "default", "desktop", "follow"];
/// The flag a pasted link needs (it has no checksum to verify).
const UNVERIFIED_FLAG: &str = "--unverified";

// ── Panel layout ─────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, one hero for the
// theme in use, calm grouped rows below it, and at most one strong tone
// (the selected row). Tone separates; there are no dividers. Every colour
// is a semantic palette role, so light and dark both work.

/// The panel's width, inner padding and the gap between its blocks.
const PANEL_W: f32 = 360.0;
const INITIAL_H: f32 = 460.0;
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Outer cards: their radius, padding and the gap inside them.
const CARD_RADIUS: f32 = 20.0;
const CARD_PAD: f32 = tokens::LG;
const CARD_GAP: f32 = tokens::SM;
/// Nested blocks: seats, the preview strip and rows.
const INNER_RADIUS: f32 = 14.0;
/// A seat's glyph as a share of the seat's side.
const SEAT_GLYPH_SHARE: f32 = 0.5;

/// The header: its height, glyph seat and the gap to the titles.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::MD;

/// The hero: its label row, seat, preview strip and the icons in it.
const HERO_ROW_H: f32 = 56.0;
const HERO_SEAT: f32 = 36.0;
const STRIP_H: f32 = 64.0;
const STRIP_PAD: f32 = tokens::SM;
const PREVIEW_PX: f32 = 26.0;
/// Icons a preview strip shows (of `icons::PREVIEW`).
const PREVIEW_SHOWN: usize = 6;
/// Device size previews are looked up at (sharp at 2×).
const PREVIEW_LOOKUP_PX: u32 = 64;
/// A missing preview's dot as a share of the icon size, and its alpha.
const MISSING_DOT_SHARE: f32 = 0.5;
const MISSING_DOT_ALPHA: f32 = 0.24;
/// The hero's height: padding, the label row, the strip and the gaps.
const HERO_H: f32 = CARD_PAD * 2.0 + HERO_ROW_H + CARD_GAP + STRIP_H;

/// A row: height, seat, inner padding, the gap between rows and the
/// trailing check.
const ROW_H: f32 = 52.0;
const ROW_SEAT: f32 = 36.0;
const ROW_PAD: f32 = tokens::SM;
const ROW_GAP: f32 = tokens::XS;
const LIST_PAD: f32 = tokens::SM;
const CHECK_PX: f32 = 16.0;
/// Theme rows the list shows before it scrolls (under the follow row).
const LIST_ROWS: usize = 3;

/// A status pill in the hero.
const BADGE_H: f32 = 24.0;
const SMALL_ICON_PX: f32 = 12.0;
/// The retry pill in an error card.
const RETRY_H: f32 = 28.0;

/// How long the installed list is trusted before it is read again (Studio
/// may install a theme while the panel stays open).
const LIST_TTL: std::time::Duration = std::time::Duration::from_secs(5);

/// A note's leading, its line height and how many characters fit a line
/// (a conservative average across scripts), for the panel's height.
const NOTE_LEADING: f32 = 1.5;
const NOTE_LINE_H: f32 = 18.0;
const NOTE_CHARS_PER_LINE: f32 = 32.0;
const NOTE_MAX_LINES: usize = 5;

pub fn register(r: &mut PluginRegistry) {
    r.register(
        PluginManifest::builtin(ID, tk("Icon themes"), tk("Install, preview and apply icon themes, live, from a curated gallery or your own files"), None).opt_in(),
        |window, cx, _panel_cx| {
            let size_cell = Rc::new(Cell::new(size(px(PANEL_W), px(INITIAL_H))));
            let view = View { size_cell: size_cell.clone() };
            let panel = fn_view(None, move |palette, window, cx| view.render(palette, window, cx), window, cx);
            PluginInstance { panel: Some(PanelSpec { view: panel, size: size_cell }), ..PluginInstance::empty() }
        },
    );
}

// ── Commands ─────────────────────────────────────────────────────────────

/// Runs `f` on a worker thread; the command resolves to its JSON. With
/// `after`, the result is first handed to the UI thread (config updates).
fn job(cx: &mut App, f: impl FnOnce() -> Result<Value, String> + Send + 'static, after: Option<Box<dyn FnOnce(&Value, &mut App)>>) -> Output {
    let (tx, rx) = async_channel::bounded::<Result<Value, String>>(1);
    let _ = std::thread::Builder::new().name("mandara-icons".into()).spawn(move || {
        let _ = tx.send_blocking(f());
    });
    let (out_tx, out) = async_channel::bounded(1);
    cx.spawn(async move |cx: &mut AsyncApp| {
        let result = rx.recv().await.unwrap_or_else(|_| Err(t("The service did not reply").into()));
        if let (Ok(value), Some(after)) = (&result, after) {
            cx.update(|cx| after(value, cx));
        }
        let _ = out_tx.send(result.map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())).await;
    })
    .detach();
    Output::Pending(out)
}

/// The installed folder name a spec means: a catalog `id[/variant]` or a
/// theme name.
fn theme_name(spec: &str) -> String {
    catalog::resolve(spec).map(|(_, v)| v.theme.to_string()).unwrap_or_else(|| spec.to_string())
}

/// Makes `theme` the icon theme of Mandara and the desktop (`None`: back to
/// the desktop's own). The desktop part runs on a worker thread.
pub fn apply_theme(cx: &mut App, theme: Option<String>) -> Output {
    let next = theme.clone();
    update_config(cx, move |c| c.appearance.icon_theme = next);
    job(
        cx,
        move || {
            let env = apply::ApplyEnv::current();
            let report = match &theme {
                Some(name) => apply::apply(name, &env, &apply::GsettingsCommand)?,
                None => apply::restore(&env, &apply::GsettingsCommand)?,
            };
            Ok(json!({ "theme": theme, "changed": report.changed, "kept": report.kept }))
        },
        None,
    )
}

fn list(cx: &mut App) -> Output {
    let active = config(cx).read(cx).get().appearance.icon_theme.clone();
    job(
        cx,
        move || {
            let roots = mandara_config::input::icon_dirs();
            let found = icons::installed_themes(&roots);
            let ours = install::installed(&install::Env::current());
            let applied = apply::applied(&apply::ApplyEnv::current());
            let is_installed = |name: &str| found.iter().any(|f| f.name == name);
            let catalog: Vec<Value> = catalog::CATALOG
                .iter()
                .map(|t| {
                    let variants: Vec<Value> = t
                        .variants
                        .iter()
                        .map(|v| json!({ "id": format!("{}/{}", t.id, v.id), "theme": v.theme, "dark": v.dark, "installed": is_installed(v.theme), "by_mandara": ours.iter().any(|i| i.theme == v.theme), "active": active.as_deref() == Some(v.theme), "folders": v.dirs.iter().map(|d| d.name).collect::<Vec<_>>() }))
                        .collect();
                    json!({ "id": t.id, "name": t.name, "author": t.author, "license": t.license, "homepage": t.homepage, "stars": t.stars, "style": t.style.slug(), "tone": t.tone.slug(), "download_bytes": t.archive.size, "url": t.archive.url, "sha256": t.archive.sha256, "variants": variants })
                })
                .collect();
            let imported: Vec<Value> = ours.iter().filter(|i| !i.verified).map(|i| json!({ "theme": i.theme, "title": i.title, "source": i.source, "verified": false })).collect();
            let others: Vec<Value> = found.iter().filter(|f| catalog::by_theme_name(&f.name).is_none() && !ours.iter().any(|i| i.theme == f.name)).map(|f| json!({ "theme": f.name, "title": f.title, "dir": f.dir })).collect();
            Ok(json!({ "active": active, "desktop_applied": applied, "catalog": catalog, "imported": imported, "other_installed": others }))
        },
        None,
    )
}

/// `icons list|install|apply|remove|import`: the Studio → Themes → Icons
/// gallery.
pub fn register_commands(r: &mut PluginRegistry) {
    r.command(ID, CommandSpec::new_output("icons list", tk("The icon theme catalog (variants, licence, installed, active), your imports and other installed icon themes"), |_, cx| Ok(list(cx))));
    r.command(
        ID,
        CommandSpec::new_output("icons install", tk("Download a catalog icon theme from its project's GitHub release, verify its SHA-256 and install it to ~/.local/share/icons"), |a, cx| {
            let spec = a.get(0).ok_or("expected a theme id, e.g. papirus/dark (see `icons list`)")?.to_string();
            let (theme, variant) = catalog::resolve(&spec).ok_or_else(|| format!("unknown icon theme {spec:?} (see `icons list`)"))?;
            Ok(job(
                cx,
                move || {
                    let i = install::install(theme, variant, &install::Env::current(), &|_| {}, &std::sync::atomic::AtomicBool::new(false))?;
                    Ok(json!({ "installed": i.theme, "folders": i.dirs, "sha256": i.sha256, "verified": i.verified }))
                },
                None,
            ))
        })
        .arg(ArgSpec::required("id", ArgKind::String, tk("catalog id[/variant] or icon theme name")))
        .example("icons install papirus/dark"),
    );
    r.command(
        ID,
        CommandSpec::new_output("icons apply", tk("Make an installed icon theme Mandara's and the desktop's (GTK, Qt / KDE), live; `none` goes back to the desktop's own"), |a, cx| {
            let spec = a.get(0).ok_or("expected a theme (see `icons list`)")?;
            if UNSET.contains(&spec.to_lowercase().as_str()) {
                return Ok(apply_theme(cx, None));
            }
            let name = theme_name(spec);
            if icons::theme_dir(&name, &mandara_config::input::icon_dirs()).is_none() {
                return Err(format!("{name} isn't installed (run `mandara msg icons install {spec}`)"));
            }
            Ok(apply_theme(cx, Some(name)))
        })
        .arg(ArgSpec::required("theme", ArgKind::String, tk("catalog id[/variant], icon theme name, or none")))
        .example("icons apply papirus/dark"),
    );
    r.command(
        ID,
        CommandSpec::new_output("icons remove", tk("Remove an icon theme Mandara installed (never one from a package or your own folders)"), |a, cx| {
            let spec = a.get(0).ok_or("expected a theme id (see `icons list`)")?;
            let name = theme_name(spec);
            let active = config(cx).read(cx).get().appearance.icon_theme.clone();
            let gone = name.clone();
            Ok(job(
                cx,
                move || {
                    let removed = install::remove(&name, &install::Env::current())?;
                    Ok(json!({ "removed": name, "folders": removed }))
                },
                Some(Box::new(move |_, cx| {
                    // A removed theme can't stay the icon theme.
                    if active.as_deref() == Some(gone.as_str()) {
                        let _ = apply_theme(cx, None);
                    }
                })),
            ))
        })
        .arg(ArgSpec::required("id", ArgKind::String, tk("catalog id[/variant] or icon theme name")))
        .example("icons remove papirus/dark"),
    );
    r.command(
        ID,
        CommandSpec::new_output("icons import", tk("Install icon themes from an archive or folder, or from an https:// link (no checksum exists for those: pass --unverified)"), |a, cx| {
            let target = a.get(0).ok_or("expected a path or an https:// link")?.to_string();
            let source = if target.contains("://") {
                if a.get(1) != Some(UNVERIFIED_FLAG) {
                    return Err(format!("a link can't be checked against a known checksum: add {UNVERIFIED_FLAG} to install it anyway"));
                }
                install::ImportSource::Url(target)
            } else {
                install::ImportSource::Path(mandara_config::paths::expand_tilde(&target))
            };
            Ok(job(
                cx,
                move || {
                    let report = install::import(&source, &install::Env::current(), &|_| {}, &std::sync::atomic::AtomicBool::new(false))?;
                    Ok(json!({ "installed": report.installed.iter().map(|i| &i.theme).collect::<Vec<_>>(), "skipped": report.skipped, "verified": false }))
                },
                None,
            ))
        })
        .arg(ArgSpec::required("source", ArgKind::String, tk("an archive or folder path, or an https:// link")))
        .arg(ArgSpec::optional("flag", ArgKind::String, tk("--unverified, required for a link")).choices(&[UNVERIFIED_FLAG]))
        .example("icons import ~/Downloads/Nordic-icons.tar.xz"),
    );
}

// ── Panel ────────────────────────────────────────────────────────────────

/// What the panel is applying: the desktop's own icons, or one theme.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Choice {
    Follow,
    Theme(String),
}

impl Choice {
    /// The config value this choice writes (`None`: follow the desktop).
    fn theme(&self) -> Option<String> {
        match self {
            Self::Follow => None,
            Self::Theme(name) => Some(name.clone()),
        }
    }
}

/// One loaded preview strip, in `icons::PREVIEW` order.
type PreviewPaths = Rc<[Option<PathBuf>]>;

/// What the panel read and drew, kept across renders.
#[derive(Default)]
struct PanelState {
    /// The view this state belongs to: a new panel entity is a fresh open,
    /// so the last one's caches are dropped.
    view: Option<gpui::EntityId>,
    /// Bumped on every fresh open: a late task never writes into a newer
    /// session.
    generation: u64,
    loading: bool,
    loaded: bool,
    /// When the list was last read, for [`LIST_TTL`].
    read_at: Option<std::time::Instant>,
    themes: Vec<icons::Found>,
    /// Theme folders Mandara installed.
    ours: Vec<String>,
    /// The desktop's own icon theme, and the one Mandara applied.
    desktop: Option<String>,
    applied: Option<String>,
    /// The theme a preview strip belongs to and its paths.
    preview_theme: Option<String>,
    previews: Option<PreviewPaths>,
    /// Icon files drawn (file → device edges), so their bitmaps can go.
    drawn: HashMap<PathBuf, Vec<u32>>,
    /// The apply in flight, and the last one that failed with its reason.
    applying: Option<Choice>,
    error: Option<(Choice, String)>,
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

/// Drops the decoded bitmaps of every preview drawn.
fn forget_drawn(cx: &mut App) {
    let drawn = with_state(|s| std::mem::take(&mut s.drawn));
    for (path, edges) in drawn {
        for edge in edges {
            crate::icon_raster::forget_cached_edge(&path, edge, cx);
        }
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
        s.read_at = None;
        s.themes.clear();
        s.ours.clear();
        s.desktop = None;
        s.applied = None;
        s.preview_theme = None;
        s.previews = None;
        s.applying = None;
        s.error = None;
        true
    });
    if fresh {
        forget_drawn(cx);
    }
}

/// Reads the installed themes once per session, off the UI thread.
fn ensure_loaded(cx: &mut App) {
    let start = with_state(|s| {
        let fresh = s.loaded && s.read_at.is_some_and(|at| at.elapsed() < LIST_TTL);
        if s.loading || fresh {
            None
        } else {
            s.loading = true;
            Some(s.generation)
        }
    });
    let Some(generation) = start else { return };
    let task = cx.background_executor().spawn(async move {
        let roots = mandara_config::input::icon_dirs();
        let themes = icons::installed_themes(&roots);
        let ours = install::installed(&install::Env::current()).into_iter().map(|i| i.theme).collect::<Vec<_>>();
        let desktop = crate::icon_theme::desktop_icon_theme();
        let applied = apply::applied(&apply::ApplyEnv::current());
        (themes, ours, desktop, applied)
    });
    let st = state();
    cx.spawn(async move |cx: &mut AsyncApp| {
        let (themes, ours, desktop, applied) = task.await;
        cx.update(|cx| {
            let views = {
                let mut s = st.borrow_mut();
                if s.generation != generation {
                    return;
                }
                s.loading = false;
                s.loaded = true;
                s.read_at = Some(std::time::Instant::now());
                s.themes = themes;
                s.ours = ours;
                s.desktop = desktop;
                s.applied = applied;
                s.views.clone()
            };
            views.notify(cx);
        });
    })
    .detach();
}

/// Loads the preview strip of `theme`, off the UI thread, once per theme.
fn ensure_previews(theme: &str, cx: &mut App) {
    let start = with_state(|s| {
        if s.preview_theme.as_deref() == Some(theme) {
            return false;
        }
        s.preview_theme = Some(theme.to_string());
        s.previews = None;
        true
    });
    if !start {
        return;
    }
    forget_drawn(cx);
    let roots = mandara_config::input::icon_dirs();
    let name = theme.to_string();
    let task_name = name.clone();
    let task = cx.background_executor().spawn(async move { icons::preview_paths(&task_name, PREVIEW_LOOKUP_PX, &roots) });
    let st = state();
    cx.spawn(async move |cx: &mut AsyncApp| {
        let paths = task.await;
        cx.update(|cx| {
            let views = {
                let mut s = st.borrow_mut();
                // A newer theme was picked meanwhile: this strip is stale.
                if s.preview_theme.as_deref() != Some(name.as_str()) {
                    return;
                }
                s.previews = Some(paths.into());
                s.views.clone()
            };
            views.notify(cx);
        });
    })
    .detach();
}

/// Applies `choice` (Mandara's and the desktop's icons) off the UI thread,
/// keeping the panel's in-flight and error states.
fn apply_choice(cx: &mut App, choice: Choice) {
    let theme = choice.theme();
    let next = theme.clone();
    update_config(cx, move |c| c.appearance.icon_theme = next);
    with_state(|s| {
        s.applying = Some(choice.clone());
        s.error = None;
    });
    let (tx, rx) = async_channel::bounded::<Result<(), String>>(1);
    let work = theme;
    let _ = std::thread::Builder::new().name("mandara-icons-apply".into()).spawn(move || {
        let env = apply::ApplyEnv::current();
        let result = match &work {
            Some(name) => apply::apply(name, &env, &apply::GsettingsCommand).map(|_| ()),
            None => apply::restore(&env, &apply::GsettingsCommand).map(|_| ()),
        };
        let _ = tx.send_blocking(result);
    });
    let st = state();
    cx.spawn(async move |cx: &mut AsyncApp| {
        let result = rx.recv().await.unwrap_or_else(|_| Err(t("The service did not reply").to_string()));
        cx.update(|cx| {
            let views = {
                let mut s = st.borrow_mut();
                s.applying = None;
                match result {
                    Ok(()) => s.applied = choice.theme(),
                    Err(error) => s.error = Some((choice.clone(), error)),
                }
                s.views.clone()
            };
            views.notify(cx);
        });
    })
    .detach();
}

/// The catalog's title for a theme folder (`Papirus · Dark`), else the
/// folder name itself.
fn display_name(theme: &str) -> String {
    catalog::by_theme_name(theme).map(|(t, v)| if t.variants.len() > 1 { format!("{} · {}", t.name, tr(v.label)) } else { t.name.to_string() }).unwrap_or_else(|| theme.to_string())
}

/// The quiet second line of a theme row: its catalog style, or where the
/// folder came from.
fn row_support(found: &icons::Found, ours: &[String]) -> String {
    match catalog::by_theme_name(&found.name) {
        Some((theme, variant)) => format!("{} · {}", tr(theme.style.label()), if variant.dark { t("Dark") } else { t("Light") }),
        None if ours.iter().any(|n| n == &found.name) => t("Installed by Mandara").to_string(),
        None => t("From a package or your folders").to_string(),
    }
}

/// Estimated lines of a note at [`NOTE_CHARS_PER_LINE`].
fn note_lines(body: &str) -> usize {
    ((body.chars().count() as f32 / NOTE_CHARS_PER_LINE).ceil() as usize).clamp(1, NOTE_MAX_LINES)
}

/// The height of a status card for `note`: padding, its title row, the gap
/// and the wrapped lines.
fn status_height(note: &str) -> f32 {
    CARD_PAD * 2.0 + ROW_H + CARD_GAP + note_lines(note) as f32 * NOTE_LINE_H
}

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in
/// `ink` at [`SEAT_GLYPH_SHARE`] of its side.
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

/// Ink that reads on a filled tone: the selected row's check.
fn ink_on(fill: Color, palette: &MandaraPalette) -> Color {
    fill.best_on(palette.on_surface, palette.on_primary)
}

/// A small tonal status pill: icon and word, never colour alone.
fn badge(label: &'static str, glyph: &'static str, palette: &MandaraPalette) -> Div {
    div()
        .h(px(BADGE_H))
        .px(px(tokens::SM))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .bg(palette.surface_container_high.hsla())
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.on_surface_variant.hsla())
        .child(icon(glyph, SMALL_ICON_PX, palette.primary))
        .child(label)
}

/// The panel's header: a glyph seat in the one strong tone, the title and
/// the supporting line.
fn header(palette: &MandaraPalette) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("palette", HEADER_SEAT, palette.primary_container, palette.primary))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(palette.on_surface.hsla()).child(t("Icon themes")))
                .child(div().text_size(px(text::BODY_S)).truncate().text_color(palette.on_surface_variant.hsla()).child(t("Live preview"))),
        )
}

/// A dot where a theme has no icon for one preview slot.
fn missing_icon(side: f32, palette: &MandaraPalette) -> AnyElement {
    div()
        .size(px(side))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(div().size(px(side * MISSING_DOT_SHARE)).rounded_full().bg(palette.on_surface_variant.with_alpha(MISSING_DOT_ALPHA).hsla()))
        .into_any_element()
}

/// The hero's preview strip: a few real icons of `shown`, a loading line,
/// or muted dots when there is no theme at all.
fn preview_strip(shown: Option<&str>, palette: &MandaraPalette, window: &Window) -> Div {
    let strip = div()
        .h(px(STRIP_H))
        .w_full()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .bg(palette.surface_container.hsla())
        .flex()
        .items_center()
        .justify_around()
        .px(px(STRIP_PAD));
    if shown.is_none() {
        return strip.children((0..PREVIEW_SHOWN).map(|_| missing_icon(PREVIEW_PX, palette)));
    }
    match with_state(|s| s.previews.clone()) {
        Some(paths) => {
            let edge = crate::icon_raster::edge_for(PREVIEW_PX, window.scale_factor());
            strip.children((0..PREVIEW_SHOWN.min(icons::PREVIEW.len())).map(|i| {
                let Some(path) = paths.get(i).and_then(|p| p.as_deref()) else { return missing_icon(PREVIEW_PX, palette) };
                with_state(|s| {
                    let edges = s.drawn.entry(path.to_path_buf()).or_default();
                    if !edges.contains(&edge) {
                        edges.push(edge);
                    }
                });
                div()
                    .size(px(PREVIEW_PX))
                    .flex_none()
                    .child(img(crate::icon_raster::source(path, PREVIEW_PX)).size_full().object_fit(gpui::ObjectFit::Contain))
                    .into_any_element()
            }))
        }
        None => strip.child(
            div()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(icon("refresh", text::BODY_S, palette.on_surface_variant))
                .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(t("Loading preview…"))),
        ),
    }
}

/// The hero: the icon theme in use, its status and a strip of its icons.
fn hero(active: Option<&str>, shown: Option<&str>, desktop: Option<&str>, applied: Option<&str>, palette: &MandaraPalette, window: &Window) -> AnyElement {
    let title = match (active, shown) {
        (Some(_), Some(name)) => display_name(name),
        (None, Some(name)) => tf("Your desktop's: {theme}", &[("theme", &display_name(name))]),
        _ => t("Your desktop's icons").to_string(),
    };
    let support = match active {
        Some(_) => t("Mandara's launcher, dock and tray use it.").to_string(),
        None if desktop.is_none() => t("No icon theme is set; apps use their fallback icons.").to_string(),
        None => t("Mandara and your apps follow your desktop's icon theme.").to_string(),
    };
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .child(
            div()
                .h(px(HERO_ROW_H))
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(seat("palette", HERO_SEAT, palette.surface_container_high, palette.primary))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(text::LABEL)).font_weight(FontWeight::SEMIBOLD).text_color(palette.primary.hsla()).child(t("Your icons")))
                        .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).truncate().text_color(palette.on_surface.hsla()).child(title))
                        .child(div().text_size(px(text::BODY_S)).line_height(gpui::relative(NOTE_LEADING)).text_color(palette.on_surface_variant.hsla()).line_clamp(2).child(support)),
                )
                .when(applied.is_some(), |el| el.child(badge(t("Desktop follows"), "check", palette))),
        )
        .child(preview_strip(shown, palette, window))
        .into_any_element()
}

/// A clickable row: preview seat, name, supporting line and trailing state.
#[allow(clippy::too_many_arguments)]
fn theme_row(
    id: SharedString,
    glyph: &'static str,
    title: String,
    support: String,
    selected: bool,
    trailing: Option<AnyElement>,
    palette: &MandaraPalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let bg = if selected { palette.primary_container } else { palette.surface_container };
    let hover = if selected { palette.primary_container } else { palette.surface_container_high };
    let seat_bg = if selected { palette.primary } else { palette.surface_container_high };
    let seat_ink = if selected { palette.on_primary } else { palette.on_surface_variant };
    let mut row = div()
        .id(id)
        .h(px(ROW_H))
        .flex_none()
        .px(px(ROW_PAD))
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .cursor_pointer()
        .bg(bg.hsla())
        .hover(move |s| s.bg(hover.hsla()))
        .child(seat(glyph, ROW_SEAT, seat_bg, seat_ink))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).truncate().text_color(palette.on_surface.hsla()).child(title))
                .child(div().text_size(px(text::LABEL)).truncate().text_color(palette.on_surface_variant.hsla()).child(support)),
        );
    if let Some(trailing) = trailing {
        row = row.child(trailing);
    }
    row.on_click(move |_, window, cx| on_click(window, cx)).into_any_element()
}

/// A quiet, non-clickable row (loading, nothing installed).
fn note_row(glyph: &'static str, label: &'static str, palette: &MandaraPalette) -> AnyElement {
    div()
        .h(px(ROW_H))
        .flex_none()
        .px(px(ROW_PAD))
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .bg(palette.surface_container.hsla())
        .child(seat(glyph, ROW_SEAT, palette.surface_container_high, palette.on_surface_variant))
        .child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(label))
        .into_any_element()
}

/// A designed status card: seat, title, wrapped note and an optional action.
fn status_card(glyph: &'static str, glyph_ink: Color, note_ink: Color, title: String, note: String, trailing: Option<AnyElement>, palette: &MandaraPalette) -> AnyElement {
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP))
        .child(
            div()
                .h(px(ROW_H))
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(seat(glyph, ROW_SEAT, palette.surface_container_high, glyph_ink))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(title))
                .when_some(trailing, |el, trailing| el.child(trailing)),
        )
        .child(div().text_size(px(text::BODY_S)).line_height(gpui::relative(NOTE_LEADING)).text_color(note_ink.hsla()).child(note))
        .into_any_element()
}

/// The retry pill of an error card.
fn retry_button(palette: &MandaraPalette, choice: Choice) -> AnyElement {
    let hover = palette.primary.with_alpha(crate::kit::alpha::SELECTED);
    div()
        .id("icon-themes-retry")
        .h(px(RETRY_H))
        .px(px(tokens::MD))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .cursor_pointer()
        .bg(palette.surface_container_high.hsla())
        .hover(move |s| s.bg(hover.hsla()))
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.on_surface.hsla())
        .child(icon("refresh", SMALL_ICON_PX, palette.on_surface_variant))
        .child(t("Retry"))
        .on_click(move |_, _, cx| apply_choice(cx, choice.clone()))
        .into_any_element()
}

struct View {
    size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>,
}

impl View {
    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        begin_frame(window, cx);
        ensure_loaded(cx);
        let active = config(cx).read(cx).get().appearance.icon_theme.clone();
        let (loaded, desktop, applied, themes) = with_state(|s| (s.loaded, s.desktop.clone(), s.applied.clone(), s.themes.clone()));
        let shown = active.clone().or_else(|| desktop.clone());
        if let Some(name) = shown.as_deref() {
            ensure_previews(name, cx);
        }
        let missing = active
            .as_deref()
            .filter(|name| loaded && !themes.iter().any(|f| f.name == *name))
            .map(|name| tf("Icon theme {theme} is missing; install it or choose another in Themes → Icons", &[("theme", &display_name(name))]));
        let error = with_state(|s| s.error.clone());

        // Height: the follow row, then what the theme list shows, capped so
        // it scrolls instead of growing the panel past the screen.
        let theme_entries = if !loaded || themes.is_empty() { 1 } else { themes.len() };
        let theme_visible = theme_entries.min(LIST_ROWS);
        let scroll_h = theme_visible as f32 * ROW_H + theme_visible.saturating_sub(1) as f32 * ROW_GAP;
        let list_h = LIST_PAD * 2.0 + ROW_H + ROW_GAP + scroll_h;
        let statuses_h: f32 = error.as_ref().map(|(_, note)| GAP + status_height(note)).unwrap_or(0.0) + missing.as_deref().map(|note| GAP + status_height(note)).unwrap_or(0.0);
        let height = PAD * 2.0 + HEADER_H + GAP + HERO_H + GAP + list_h + statuses_h;
        self.size_cell.set(size(px(PANEL_W), px(height)));

        // The list: follow the desktop first, then what is installed.
        let follow_selected = active.is_none();
        let follow_applying = with_state(|s| s.applying == Some(Choice::Follow));
        let follow_trailing = if follow_applying {
            Some(div().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(t("Loading…")).into_any_element())
        } else {
            follow_selected.then(|| icon("check", CHECK_PX, ink_on(palette.primary_container, palette)).into_any_element())
        };
        let follow_support = match desktop.as_deref() {
            Some(name) => tf("Your desktop's: {theme}", &[("theme", &display_name(name))]),
            None => t("Your desktop's icons").to_string(),
        };
        let follow = theme_row(
            SharedString::from("icon-themes-follow"),
            "monitor",
            t("Follow your desktop").to_string(),
            follow_support,
            follow_selected,
            follow_trailing,
            palette,
            move |_, cx| apply_choice(cx, Choice::Follow),
        );
        let mut rows: Vec<AnyElement> = Vec::with_capacity(theme_visible);
        if !loaded {
            rows.push(note_row("refresh", t("Loading…"), palette));
        } else if themes.is_empty() {
            rows.push(note_row("folder", t("No theme matches"), palette));
        } else {
            let ours = with_state(|s| s.ours.clone());
            for found in &themes {
                let name = found.name.clone();
                let selected = active.as_deref() == Some(name.as_str());
                let applying = with_state(|s| s.applying == Some(Choice::Theme(name.clone())));
                let trailing = if applying {
                    Some(div().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(t("Loading…")).into_any_element())
                } else {
                    selected.then(|| icon("check", CHECK_PX, ink_on(palette.primary_container, palette)).into_any_element())
                };
                let choice = Choice::Theme(name.clone());
                rows.push(theme_row(
                    SharedString::from(format!("icon-themes-{name}")),
                    "grid",
                    display_name(&name),
                    row_support(found, &ours),
                    selected,
                    trailing,
                    palette,
                    move |_, cx| apply_choice(cx, choice.clone()),
                ));
            }
        }

        let mut statuses: Vec<AnyElement> = Vec::new();
        if let Some((choice, note)) = &error {
            let title = match choice {
                Choice::Follow => t("Follow your desktop").to_string(),
                Choice::Theme(name) => display_name(name),
            };
            statuses.push(status_card("alert", palette.urgent_coral, palette.urgent_coral, title, note.clone(), Some(retry_button(palette, choice.clone())), palette));
        }
        if let Some(note) = missing {
            statuses.push(status_card("alert", palette.warning_amber, palette.on_surface_variant, t("Not installed").to_string(), note, None, palette));
        }

        div()
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(header(palette))
            .child(hero(active.as_deref(), shown.as_deref(), desktop.as_deref(), applied.as_deref(), palette, window))
            .children(statuses)
            .child(
                tonal_card(palette.surface_container_low, palette)
                    .p(px(LIST_PAD))
                    .flex()
                    .flex_col()
                    .gap(px(ROW_GAP))
                    .child(follow)
                    .child(div().id("icon-themes-list").h(px(scroll_h)).overflow_y_scroll().flex().flex_col().gap(px(ROW_GAP)).children(rows)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_name_installed_folders() {
        assert_eq!(theme_name("papirus/dark"), "Papirus-Dark");
        assert_eq!(theme_name("papirus"), "Papirus");
        assert_eq!(theme_name("My-Theme"), "My-Theme");
        assert!(UNSET.contains(&"none"));
    }

    #[test]
    fn commands_are_registered_under_the_plugin() {
        let mut r = PluginRegistry::default();
        register(&mut r);
        register_commands(&mut r);
        assert!(r.manifest(ID).is_some());
        assert!(!r.is_enabled(ID, &mandara_config::PluginsConfig::default()), "opt-in");
        for c in ["icons list", "icons install", "icons apply", "icons remove", "icons import"] {
            assert!(r.commands.all().iter().any(|s| s.path == c && s.owner == ID), "{c}");
        }
        let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(r.commands.resolve(&words(&["icons", "install", "papirus/dark"])).is_ok());
        assert!(r.commands.resolve(&words(&["icons", "import", "https://example.org/x.tar.gz", "--unverified"])).is_ok());
        assert!(r.commands.resolve(&words(&["icons", "import", "https://example.org/x.tar.gz", "--yes"])).is_err(), "only the one flag");
    }

    #[test]
    fn a_choice_writes_its_theme() {
        assert_eq!(Choice::Follow.theme(), None);
        assert_eq!(Choice::Theme("Papirus-Dark".into()).theme().as_deref(), Some("Papirus-Dark"));
    }

    #[test]
    fn notes_reserve_their_wrapped_height() {
        assert_eq!(note_lines(""), 1);
        assert_eq!(note_lines(&"x".repeat(NOTE_CHARS_PER_LINE as usize)), 1);
        assert_eq!(note_lines(&"x".repeat(NOTE_CHARS_PER_LINE as usize + 1)), 2);
        assert_eq!(note_lines(&"x".repeat(1000)), NOTE_MAX_LINES);
        assert!(status_height(&"x".repeat(1000)) > status_height("short"));
    }
}
