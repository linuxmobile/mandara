//! Sound themes: a gallery of open sound themes to install, preview and
//! apply (Studio → Themes → Sounds and the `sound
//! list|install|apply|remove|import|play` commands, registered with
//! `system_admin`). Mandara's own event sounds follow the applied theme
//! (`[sounds] theme`); with "Apply to apps" (`[sounds] desktop_sync`) so do
//! GTK, KDE and libcanberra apps (`mandara_services::sound_themes::desktop`).
//!
//! Opt-in: switched off, Mandara installs nothing and leaves the desktop's
//! sound settings alone; switching it off puts back what it changed there.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Mutex;
use std::time::SystemTime;

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString, Size, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder as _, px, size,
};
use mandara_config::ShellConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk, tr};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry};
use mandara_services::sound_themes::{self, ThemeInfo, catalog, install};
use mandara_services::sounds::{self, SoundEvent};
use mandara_theme::{Color, MandaraPalette};
use serde_json::{Value, json};

use super::fn_view;
use super::panel_fx::{SECTION_H_PX, chip, rim, section};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::fonts;
use crate::icons::icon;
use crate::kit::{alpha, text, tokens};
use crate::state::{config, update_config};

pub const ID: &str = mandara_config::upgrade::SOUND_THEMES_ID;

/// Names `sound apply` takes for "back to your desktop's own".
const UNSET: [&str; 4] = ["none", "default", "system", "your-desktop"];
/// The flag a pasted link needs (it isn't pinned to a checksum).
const UNVERIFIED_FLAG: &str = "--unverified";

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("Sound themes"), tk("Install, preview and apply desktop sound themes for Mandara and your apps"), None).opt_in(), |window, cx, panel_cx| {
        let picker = Picker { panel: panel_cx, size: Rc::new(Cell::new(size(px(PANEL_W), px(panel_height(1, 0))))), themes: RefCell::default(), note: Rc::default() };
        let size = picker.size.clone();
        let panel = fn_view(None, move |palette, _, cx| picker.render(palette, cx), window, cx);
        PluginInstance { panel: Some(PanelSpec { view: panel, size }), ..PluginInstance::empty() }
    });
}

/// The theme apps should have under `cfg` (`None`: their own).
fn desktop_wish(cfg: &ShellConfig) -> Option<String> {
    let theme = cfg.sounds.theme.trim();
    (cfg.sound_themes_enabled() && cfg.sounds.desktop_sync && !theme.is_empty()).then(|| theme.to_string())
}

/// The newest desktop change not yet made, and whether a thread is making
/// them (changes in a row are folded into the last one).
static PENDING: Mutex<(Option<Option<String>>, bool)> = Mutex::new((None, false));

/// Sets the theme for apps off the UI thread, one change at a time.
fn sync_desktop(wish: Option<String>) {
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    p.0 = Some(wish);
    if p.1 {
        return;
    }
    p.1 = true;
    drop(p);
    let started = std::thread::Builder::new().name("mandara-sound-desktop".into()).spawn(|| loop {
        let next = {
            let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            match p.0.take() {
                Some(w) => w,
                None => {
                    p.1 = false;
                    return;
                }
            }
        };
        if let Err(err) = sound_themes::apply_desktop(next.as_deref(), &install::Env::current()) {
            tracing::warn!("sound themes: setting the theme for apps: {err}");
        }
    });
    if started.is_err() {
        PENDING.lock().unwrap_or_else(|e| e.into_inner()).1 = false;
    }
}

/// Follows the config: the sounds kept ready go when the theme changes, and
/// apps get the theme when it (or the plugin, or "Apply to apps") changes.
/// Nothing runs at startup or while nothing changes.
pub fn init(cx: &mut App) {
    let cfg = config(cx).read(cx).snapshot();
    let mut theme = cfg.sounds.theme.clone();
    let mut wish = desktop_wish(&cfg);
    cx.observe(&config(cx), move |c, cx| {
        let cfg = c.read(cx).snapshot();
        if cfg.sounds.theme != theme {
            theme = cfg.sounds.theme.clone();
            sounds::release();
        }
        let next = desktop_wish(&cfg);
        if next != wish {
            wish = next.clone();
            sync_desktop(next);
        }
    })
    .detach();
}

/// Runs `f` on a thread; the command resolves to its JSON. `after` runs on
/// the UI thread with the result first (sounds, config).
fn job(cx: &mut App, f: impl FnOnce() -> Result<Value, String> + Send + 'static, after: impl FnOnce(&Result<Value, String>, &mut App) + 'static) -> Output {
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new().name("mandara-sound-theme".into()).spawn(move || {
        let _ = tx.send_blocking(f());
    });
    let (out_tx, out) = async_channel::bounded(1);
    cx.spawn(async move |cx| {
        let result = rx.recv().await.unwrap_or_else(|_| Err(t("The service did not reply").to_string()));
        cx.update(|cx| after(&result, cx));
        let _ = out_tx.send(result.map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())).await;
    })
    .detach();
    Output::Pending(out)
}

/// A finished install: the "Finished" sound.
fn installed(result: &Result<Value, String>, cx: &mut App) {
    if result.is_ok() {
        crate::alerts::play_sound(SoundEvent::Complete, cx);
    }
}

fn apply(cx: &mut App, theme: Option<String>) -> Value {
    let next = theme.clone().unwrap_or_default();
    update_config(cx, move |c| c.sounds.theme = next);
    let cfg = config(cx).read(cx).get().sounds.clone();
    json!({ "theme": theme, "sounds_on": cfg.enabled, "apps_follow": cfg.desktop_sync })
}

/// A catalog id / folder name to the installed theme name it means.
fn theme_name(spec: &str) -> String {
    catalog::resolve(spec).map(|t| t.theme.to_string()).unwrap_or_else(|| spec.to_string())
}

/// `sound list|install|apply|remove|import|play`: the Studio → Themes →
/// Sounds gallery.
pub fn register_commands(r: &mut PluginRegistry) {
    r.command(
        ID,
        CommandSpec::new("sound list", tk("The sound theme catalog (licence, installed, active), other installed themes, and the active theme's sound for each event"), |_, cx| {
            let installed = sound_themes::installed();
            let ours: Vec<String> = install::installed(&install::Env::current()).into_iter().map(|i| i.theme).collect();
            let cfg = config(cx).read(cx).get().sounds.clone();
            let active = if cfg.theme.trim().is_empty() { None } else { Some(cfg.theme.trim().to_string()) };
            let catalog: Vec<Value> = catalog::CATALOG
                .iter()
                .map(|t| {
                    let have = installed.iter().find(|i| i.name == t.theme);
                    json!({ "id": t.id, "name": t.name, "theme": t.theme, "author": t.author, "license": t.license, "homepage": t.homepage, "origin": mandara_i18n::tr(t.origin), "installed": have.is_some(), "system": have.is_some_and(|i| !i.user), "by_mandara": ours.iter().any(|o| o == t.theme), "active": active.as_deref() == Some(t.theme), "download_bytes": t.asset.size, "url": t.asset.url, "sha256": t.asset.sha256 })
                })
                .collect();
            let others: Vec<&sound_themes::ThemeInfo> = installed.iter().filter(|i| catalog::by_theme_name(&i.name).is_none()).collect();
            let shown = active.clone().unwrap_or_else(sounds::system_theme);
            let events: serde_json::Map<String, Value> = SoundEvent::CONFIGURABLE.iter().map(|e| (e.key().to_string(), json!({ "on": e.enabled_in(&cfg), "file": sounds::resolve(e, &cfg) }))).collect();
            Ok(json!({ "active": active, "playing_from": shown, "catalog": catalog, "other_installed": others, "events": events }))
        }),
    );
    r.command(
        ID,
        CommandSpec::new_output("sound install", tk("Download a catalog sound theme from its upstream release, verify its SHA-256 and install it to ~/.local/share/sounds"), |a, cx| {
            let spec = a.get(0).ok_or("expected a theme id, e.g. ocean (see `sound list`)")?.to_string();
            let theme = catalog::resolve(&spec).ok_or_else(|| format!("unknown sound theme {spec:?} (see `sound list`)"))?;
            Ok(job(
                cx,
                move || {
                    let i = install::install(theme, &install::Env::current(), &|_| {}, &std::sync::atomic::AtomicBool::new(false))?;
                    Ok(json!({ "installed": i.theme, "dir": i.dir, "sha256": i.sha256 }))
                },
                installed,
            ))
        })
        .arg(ArgSpec::required("id", ArgKind::String, tk("catalog id or theme name")))
        .example("sound install ocean"),
    );
    r.command(
        ID,
        CommandSpec::new("sound apply", tk("Make an installed sound theme Mandara's (and, with Apply to apps, your apps'); `none` returns to your desktop's own"), |a, cx| {
            let spec = a.get(0).ok_or("expected a theme (see `sound list`)")?;
            if UNSET.contains(&spec.to_lowercase().as_str()) {
                return Ok(apply(cx, None));
            }
            let name = theme_name(spec);
            if !sound_themes::installed().iter().any(|i| i.name == name) {
                return Err(format!("{name} isn't installed (run `mandara msg sound install {spec}`)"));
            }
            Ok(apply(cx, Some(name)))
        })
        .arg(ArgSpec::required("theme", ArgKind::String, tk("catalog id, theme name, or none")))
        .example("sound apply ocean"),
    );
    r.command(
        ID,
        CommandSpec::new("sound remove", tk("Remove a sound theme Mandara installed (never one from a package or your own folders)"), |a, cx| {
            let name = theme_name(a.get(0).ok_or("expected a theme (see `sound list`)")?);
            install::remove(&name, &install::Env::current())?;
            // A removed theme can't stay the one playing.
            if config(cx).read(cx).get().sounds.theme.trim() == name {
                apply(cx, None);
            }
            Ok(json!({ "removed": name }))
        })
        .arg(ArgSpec::required("theme", ArgKind::String, tk("catalog id or theme name")))
        .example("sound remove ocean"),
    );
    r.command(
        ID,
        CommandSpec::new_output("sound import", tk("Install a sound theme from a folder, an archive, or an https:// link (links aren't verified: add --unverified)"), |a, cx| {
            let source = a.get(0).ok_or("expected a folder, an archive or an https:// link")?.to_string();
            let unverified = a.0.iter().skip(1).any(|f| f == UNVERIFIED_FLAG);
            if let Some(bad) = a.0.iter().skip(1).find(|f| f.as_str() != UNVERIFIED_FLAG) {
                return Err(tf("Unknown option {option}; expected {options}", &[("option", bad), ("options", &UNVERIFIED_FLAG)]));
            }
            let is_link = source.contains("://");
            if is_link && !unverified {
                return Err(tf("{url} isn't pinned to a checksum, so Mandara can't vouch for it. Run the command again with {flag} to install it anyway.", &[("url", &source), ("flag", &UNVERIFIED_FLAG)]));
            }
            Ok(job(
                cx,
                move || {
                    let env = install::Env::current();
                    let no = std::sync::atomic::AtomicBool::new(false);
                    let i = if is_link { install::import_url(&source, &env, &|_| {}, &no)? } else { install::import(&mandara_config::paths::expand_tilde(&source), &env, &|_| {}, &no)? };
                    Ok(json!({ "installed": i.theme, "dir": i.dir, "sha256": i.sha256, "source": i.source }))
                },
                installed,
            ))
        })
        .arg(ArgSpec::required("source", ArgKind::String, tk("a folder, a .tar.* / .zip archive, or an https:// link")))
        .arg(ArgSpec::optional("options", ArgKind::String, tk("--unverified (needed for links)")))
        .example("sound import ~/Downloads/my-sounds.tar.gz"),
    );
    r.command(
        ID,
        CommandSpec::new_output("sound play", tk("Play one event's sound from a theme (the active one by default), even while sounds are off; answers with its length and level outline"), |a, cx| {
            let event = SoundEvent::parse(a.str(0)?);
            let cfg = config(cx).read(cx).get().sounds.clone();
            let theme = match a.get(1) {
                Some(spec) => theme_name(spec),
                None if cfg.theme.trim().is_empty() => sounds::system_theme(),
                None => cfg.theme.trim().to_string(),
            };
            let (tx, rx) = async_channel::bounded(1);
            let reply_tx = tx.clone();
            let file = sounds::preview_theme(&event, &theme, cfg.volume.max(PREVIEW_MIN_VOLUME), Some(Box::new(move |played| {
                let _ = reply_tx.send_blocking(played.map(|p| serde_json::to_string(&p).unwrap_or_default()));
            })));
            if file.is_none() {
                return Err(tf("No sound for \"{event}\" in {theme}", &[("event", &event.key()), ("theme", &theme)]));
            }
            drop(tx);
            Ok(Output::Pending(rx))
        })
        .arg(ArgSpec::required("event", ArgKind::String, tk("notification, notification-critical, volume-change, device-added, login, lock… or a sound name")))
        .arg(ArgSpec::optional("theme", ArgKind::String, tk("catalog id or theme name")))
        .example("sound play notification ocean"),
    );
}

/// Previews stay audible with the volume slider low.
const PREVIEW_MIN_VOLUME: f32 = 0.3;

// ── Panel: pick and preview a sound theme ────────────────────────────────
//
// M3E: a header seat, one hero (the theme in use, its big preview pill and
// a mark drawn from the theme's name), then the installed themes as rows
// grouped in one card, the selected row in the strong tone. Studio keeps
// the gallery, the installs and the per-event switches; this panel only
// picks and previews, through the same config write the commands use.

/// The panel's width.
const PANEL_W: f32 = 360.0;
/// Padding around the panel's column.
const PANEL_PAD: f32 = tokens::LG;
/// Gap between the panel's blocks.
const BLOCK_GAP: f32 = tokens::MD;
/// A changed size smaller than this is not worth a resize request.
const RESIZE_EPSILON: f32 = 0.5;
/// Line height of text in a fixed-height block: tight, but never clipped.
const TEXT_LEADING: f32 = 1.2;

/// The header's glyph seat, its glyph and the gap to the titles.
const SEAT_PX: f32 = 40.0;
const SEAT_GLYPH_PX: f32 = 20.0;
const SEAT_RADIUS_PX: f32 = tokens::MD;
const HEADER_GAP_PX: f32 = tokens::MD;
const HEADER_TITLE_GAP_PX: f32 = 2.0;

/// The hero card's padding, rhythm and fixed line heights (so the panel's
/// size is exact).
const HERO_PAD: f32 = tokens::LG;
const HERO_GAP: f32 = tokens::SM;
const HERO_TOP_H: f32 = 24.0;
const HERO_NAME_H: f32 = 32.0;
const HERO_LINE_H: f32 = 16.0;
/// The hero's height: padding, the four lines and the gaps between them.
const HERO_H: f32 = HERO_PAD * 2.0 + HERO_TOP_H + HERO_NAME_H + HERO_LINE_H + PLAY_H + HERO_GAP * 3.0;

/// The hero's preview pill: height, padding, glyph seat and glyph.
const PLAY_H: f32 = 52.0;
const PLAY_PAD: f32 = tokens::SM;
const PLAY_SEAT: f32 = 36.0;
const PLAY_GLYPH: f32 = 16.0;
const PLAY_GAP: f32 = tokens::SM;
/// Alpha of the play glyph's seat inside the filled pill.
const PLAY_SEAT_ALPHA: f32 = 0.18;

/// The mark inside the pill: bars, their width and gap, their height range
/// and the ink alphas at the shortest and tallest bar.
const WAVE_BARS: usize = 7;
const WAVE_BAR_W: f32 = 3.0;
const WAVE_GAP: f32 = 3.0;
const WAVE_MIN_H: f32 = 5.0;
const WAVE_MAX_H: f32 = 20.0;
const WAVE_INK_LOW: f32 = 0.5;
const WAVE_INK_HIGH: f32 = 0.95;
/// The mark's shape: how much the edge bars give up to the middle one, the
/// quietest share of the range every bar keeps, how much the name's hash
/// varies it, and the hash's step count.
const WAVE_TAPER: f32 = 0.5;
const WAVE_FLOOR: f32 = 0.55;
const WAVE_RANGE: f32 = 0.45;
const WAVE_STEPS: u32 = 100;

/// A theme row: height, padding, radius, the seat and its glyph, and the
/// gap between the name and its supporting line.
const ROW_H: f32 = 50.0;
const ROW_PAD: f32 = tokens::SM;
const ROW_GAP: f32 = tokens::SM;
const ROW_RADIUS: f32 = tokens::MD + tokens::XS;
const ROW_SEAT_PX: f32 = 32.0;
const ROW_SEAT_RADIUS_PX: f32 = 10.0;
const ROW_GLYPH_PX: f32 = 16.0;
const ROW_GAP_Y: f32 = 2.0;
/// The row's preview pill.
const ROW_PLAY_H: f32 = 28.0;
const ROW_PLAY_PAD: f32 = tokens::SM;
const ROW_PLAY_GAP: f32 = tokens::XS;
const ROW_PLAY_GLYPH: f32 = 12.0;
/// The selected row's check.
const CHECK_PX: f32 = 16.0;

/// The card around the rows.
const LIST_PAD: f32 = tokens::XS;
const LIST_GAP: f32 = tokens::XS;
/// Rows shown here; the rest are one tap away in Studio.
const MAX_ROWS: usize = 5;

/// The footer's Studio pill.
const FOOTER_H: f32 = 32.0;
const FOOTER_PAD: f32 = tokens::MD;
const FOOTER_GAP: f32 = tokens::SM;
const FOOTER_GLYPH_PX: f32 = 13.0;

/// A warning line under the hero.
const NOTE_H: f32 = 18.0;
const NOTE_GAP: f32 = tokens::SM;
const NOTE_GLYPH_PX: f32 = 13.0;

/// The installed theme lists and their folder stamp.
type Stamp = (Option<SystemTime>, Option<SystemTime>);

/// The panel's view state: the cached theme list (re-read only when a
/// sounds folder changes) and the last preview that found nothing.
struct Picker {
    panel: PanelCx,
    size: Rc<Cell<Size<Pixels>>>,
    themes: RefCell<Option<(Stamp, Rc<[ThemeInfo]>)>>,
    note: Rc<RefCell<Option<String>>>,
}

/// One theme row.
struct Entry {
    /// The folder to apply, `None` for the desktop's own theme.
    theme: Option<String>,
    name: String,
    line: String,
    glyph: &'static str,
    selected: bool,
}

fn panel_height(rows: usize, notes: usize) -> f32 {
    let list = LIST_PAD * 2.0 + rows as f32 * ROW_H + rows.saturating_sub(1) as f32 * LIST_GAP;
    let blocks = if notes > 0 { 6 } else { 5 };
    PANEL_PAD * 2.0 + SEAT_PX + HERO_H + notes as f32 * NOTE_H + SECTION_H_PX + list + FOOTER_H + BLOCK_GAP * (blocks - 1) as f32
}

/// A tonal card with the shell's specular rim, shaped by the roundness
/// setting.
fn tonal_card(fill: Color, radius: f32, palette: &MandaraPalette) -> gpui::Div {
    div().clipped_card_surface(crate::style::radius(radius), Fill(fill, None), rim(palette), palette)
}

impl Picker {
    /// Every installed theme, with its index.theme names, re-read only when
    /// a sounds folder changed (installs from Studio show up next open).
    fn installed(&self) -> Rc<[ThemeInfo]> {
        let env = install::Env::current();
        let mtime = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let stamp: Stamp = (mtime(&env.manifest), mtime(&env.sounds));
        let mut cache = self.themes.borrow_mut();
        if cache.as_ref().is_none_or(|(s, _)| s != &stamp) {
            *cache = Some((stamp, sound_themes::installed().into()));
        }
        cache.as_ref().map(|(_, themes)| themes.clone()).unwrap_or_else(|| Rc::from(Vec::new()))
    }

    fn render(&self, palette: &MandaraPalette, cx: &mut App) -> AnyElement {
        let cfg = config(cx).read(cx).get().sounds.clone();
        let installed = self.installed();
        let active = cfg.theme.trim().to_string();
        let system = sounds::system_theme();
        let shown = if active.is_empty() { system.clone() } else { active.clone() };
        let info = installed.iter().find(|i| i.name == shown);
        let known = catalog::by_theme_name(&shown);
        let title = known
            .map(|t| t.name.to_string())
            .or_else(|| info.map(|i| i.title.clone()).filter(|s| !s.is_empty()))
            .unwrap_or_else(|| shown.clone());
        let line = if active.is_empty() {
            tf("Following your desktop ({theme})", &[("theme", &system)])
        } else {
            known
                .map(|t| tr(t.origin))
                .or_else(|| info.map(|i| i.comment.clone()).filter(|s| !s.is_empty()))
                .unwrap_or_else(|| t("Sound theme").to_string())
        };

        let mut entries = Vec::with_capacity(installed.len() + 1);
        entries.push(Entry { theme: None, name: t("Your desktop's").to_string(), line: system.clone(), glyph: "monitor", selected: active.is_empty() });
        for theme in installed.iter() {
            let known = catalog::by_theme_name(&theme.name);
            entries.push(Entry {
                theme: Some(theme.name.clone()),
                name: known.map(|t| t.name.to_string()).unwrap_or_else(|| theme.title.clone()),
                line: known
                    .map(|t| tr(t.origin))
                    .or_else(|| (!theme.comment.is_empty()).then(|| theme.comment.clone()))
                    .unwrap_or_else(|| if theme.user { t("Yours").to_string() } else { t("From your system").to_string() }),
                glyph: "music",
                selected: !active.is_empty() && active == theme.name,
            });
        }
        // The theme in use follows the desktop's own, so its check is never
        // below the fold.
        if let Some(pos) = entries.iter().position(|e| e.selected && e.theme.is_some()).filter(|&pos| pos > 1) {
            let entry = entries.remove(pos);
            entries.insert(1, entry);
        }
        let total = entries.len();
        let hidden = total.saturating_sub(MAX_ROWS);
        entries.truncate(MAX_ROWS);

        let note = self.note.clone();
        let mut notes = Vec::new();
        if !mandara_services::audio::sound_server_running() {
            notes.push(t("No sound server (PulseAudio / PipeWire) found").to_string());
        }
        if let Some(last) = self.note.borrow().clone() {
            notes.push(last);
        }
        let h = panel_height(entries.len(), notes.len());
        if (f32::from(self.size.get().height) - h).abs() > RESIZE_EPSILON {
            self.size.set(size(px(PANEL_W), px(h)));
        }

        let head = div()
            .row()
            .items_center()
            .gap(px(HEADER_GAP_PX))
            .child(
                div()
                    .size(px(SEAT_PX))
                    .flex_none()
                    .rounded(px(crate::style::radius(SEAT_RADIUS_PX)))
                    .bg(palette.primary_container.hsla())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("volume-high", SEAT_GLYPH_PX, palette.primary)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(HEADER_TITLE_GAP_PX))
                    .text_start()
                    .child(div().truncate().line_height(gpui::relative(TEXT_LEADING)).text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("Sound themes")))
                    .child(div().truncate().line_height(gpui::relative(TEXT_LEADING)).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).child(if active.is_empty() { t("Your desktop's").to_string() } else { title.clone() })),
            )
            .child(chip("music", ltr_isolate(&installed.len().to_string()), palette.primary, palette));

        let hero = tonal_card(palette.surface_container_low, tokens::XL, palette)
            .p(px(HERO_PAD))
            .flex()
            .flex_col()
            .gap(px(HERO_GAP))
            .child(
                div()
                    .h(px(HERO_TOP_H))
                    .row()
                    .items_center()
                    .gap(px(tokens::SM))
                    .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::LABEL)).font_weight(FontWeight::SEMIBOLD).text_color(palette.primary.hsla()).child(t("Your sound theme")))
                    .child(if active.is_empty() { chip("monitor", t("Your desktop's"), palette.on_surface_variant, palette) } else { chip("check", t("Active"), palette.primary, palette) }),
            )
            .child(
                div()
                    .h(px(HERO_NAME_H))
                    .flex()
                    .items_center()
                    .font_family(fonts(cx).display.clone())
                    .line_height(gpui::relative(TEXT_LEADING))
                    .text_size(px(text::HEADLINE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.on_surface.hsla())
                    .truncate()
                    .child(title.clone()),
            )
            .child(div().h(px(HERO_LINE_H)).flex().items_center().line_height(gpui::relative(TEXT_LEADING)).text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(line))
            .child(play_pill("sound-theme-hero", t("Preview").to_string(), shown.clone(), cfg.volume, note.clone(), palette));

        let warnings = (!notes.is_empty()).then(|| {
            div().flex().flex_col().children(notes.into_iter().map(|line| {
                div()
                    .h(px(NOTE_H))
                    .row()
                    .items_center()
                    .gap(px(NOTE_GAP))
                    .child(icon("alert", NOTE_GLYPH_PX, palette.warning_amber))
                    .child(div().flex_1().min_w(px(0.0)).truncate().line_height(gpui::relative(TEXT_LEADING)).text_size(px(text::BODY_S)).text_color(palette.warning_amber.hsla()).child(line))
            }))
        });

        let section_head = section(t("Themes"), palette, None);

        let list = tonal_card(palette.surface_container, tokens::XL, palette)
            .p(px(LIST_PAD))
            .flex()
            .flex_col()
            .gap(px(LIST_GAP))
            .children(entries.iter().enumerate().map(|(i, entry)| entry_row(i, entry, cfg.volume, &note, palette)));

        let foot_hover = palette.on_surface.with_alpha(alpha::HOVER);
        let foot = div()
            .id("sound-theme-studio")
            .h(px(FOOTER_H))
            .px(px(FOOTER_PAD))
            .rounded_full()
            .bg(palette.surface_container_high.hsla())
            .hover(move |s| s.bg(foot_hover.hsla()))
            .cursor_pointer()
            .tab_index(0)
            .row()
            .items_center()
            .gap(px(FOOTER_GAP))
            .child(icon("external", FOOTER_GLYPH_PX, palette.primary))
            .child(div().text_size(px(text::BODY_S)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(t("Open in Studio")))
            .child(div().flex_1())
            .when(hidden > 0, |el| {
                el.child(div().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(tf("+{count} more", &[("count", &hidden)])))
            })
            .on_click(|_, _, cx| crate::state::open_studio_at(Some("themes/sounds".into()), cx));

        div()
            .size_full()
            .p(px(PANEL_PAD))
            .flex()
            .flex_col()
            .gap(px(BLOCK_GAP))
            .child(crate::kit::reveal(&self.panel, 0, head))
            .child(crate::kit::reveal(&self.panel, 1, hero))
            .when_some(warnings, |el, warnings| el.child(crate::kit::reveal(&self.panel, 2, warnings)))
            .child(crate::kit::reveal(&self.panel, 3, section_head))
            .child(crate::kit::reveal(&self.panel, 4, list))
            .child(crate::kit::reveal(&self.panel, 5, foot))
            .into_any_element()
    }
}

/// The hero's big preview pill: a play seat, its label and the theme's mark.
fn play_pill(id: &'static str, label: String, theme: String, volume: f32, note: Rc<RefCell<Option<String>>>, palette: &MandaraPalette) -> impl IntoElement {
    let hover = palette.primary.mix(palette.on_primary, alpha::HOVER_FILLED);
    div()
        .id(id)
        .h(px(PLAY_H))
        .w_full()
        .px(px(PLAY_PAD))
        .rounded_full()
        .bg(palette.primary.hsla())
        .hover(move |s| s.bg(hover.hsla()))
        .cursor_pointer()
        .tab_index(0)
        .row()
        .items_center()
        .gap(px(PLAY_GAP))
        .child(
            div()
                .size(px(PLAY_SEAT))
                .flex_none()
                .rounded_full()
                .bg(palette.on_primary.with_alpha(PLAY_SEAT_ALPHA).hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(icon("play", PLAY_GLYPH, palette.on_primary)),
        )
        .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_primary.hsla()).child(label))
        .child(wave(&theme, palette.on_primary))
        .on_click(move |_, window, _| {
            preview(&theme, volume, &note);
            window.refresh();
        })
}

/// One installed theme: seat, name and origin, the selected check and a
/// preview pill. Pressing the row applies it.
fn entry_row(index: usize, entry: &Entry, volume: f32, note: &Rc<RefCell<Option<String>>>, palette: &MandaraPalette) -> AnyElement {
    let selected = entry.selected;
    let hover = palette.on_surface.with_alpha(alpha::HOVER);
    let seat_bg = if selected { palette.primary.with_alpha(alpha::SELECTED) } else { palette.surface_container_high };
    let seat_ink = if selected { palette.primary } else { palette.on_surface_variant };
    let play_hover = palette.on_surface.with_alpha(alpha::HOVER);
    let apply_to = entry.theme.clone();
    let preview_theme = entry.theme.clone().unwrap_or_else(sounds::system_theme);
    let note = note.clone();
    div()
        .id(SharedString::from(format!("sound-theme-row-{index}")))
        .h(px(ROW_H))
        .px(px(ROW_PAD))
        .rounded(px(crate::style::radius(ROW_RADIUS)))
        .when(selected, |el| el.bg(palette.primary_container.hsla()))
        .when(!selected, move |el| el.hover(move |s| s.bg(hover.hsla())))
        .cursor_pointer()
        .tab_index(0)
        .row()
        .items_center()
        .gap(px(ROW_GAP))
        .child(
            div()
                .size(px(ROW_SEAT_PX))
                .flex_none()
                .rounded(px(ROW_SEAT_RADIUS_PX))
                .bg(seat_bg.hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(icon(entry.glyph, ROW_GLYPH_PX, seat_ink)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(ROW_GAP_Y))
                .text_start()
                .child(div().truncate().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).child(entry.name.clone()))
                .child(div().truncate().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(entry.line.clone())),
        )
        .when(selected, |el| el.child(div().flex_none().child(icon("check", CHECK_PX, palette.primary))))
        .child(
            div()
                .id(SharedString::from(format!("sound-theme-play-{index}")))
                .h(px(ROW_PLAY_H))
                .px(px(ROW_PLAY_PAD))
                .rounded_full()
                .bg(palette.surface_container_high.hsla())
                .hover(move |s| s.bg(play_hover.hsla()))
                .cursor_pointer()
                .tab_index(0)
                .row()
                .items_center()
                .gap(px(ROW_PLAY_GAP))
                .child(icon("play", ROW_PLAY_GLYPH, palette.primary))
                .child(div().text_size(px(text::LABEL)).font_weight(FontWeight::SEMIBOLD).text_color(palette.on_surface.hsla()).child(t("Play")))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    preview(&preview_theme, volume, &note);
                    window.refresh();
                }),
        )
        .on_click(move |_, window, cx| {
            let _ = apply(cx, apply_to.clone());
            window.refresh();
        })
        .into_any_element()
}

/// Plays the theme's signature sound (even while shell sounds are off) and
/// notes it when the theme has nothing to play for it.
fn preview(theme: &str, volume: f32, note: &Rc<RefCell<Option<String>>>) {
    let event = SoundEvent::Notification;
    let played = sounds::preview_theme(&event, theme, volume.max(PREVIEW_MIN_VOLUME), None);
    *note.borrow_mut() = played.is_none().then(|| tf("No sound for \"{event}\" in {theme}", &[("event", &event.key()), ("theme", &theme)]));
}

/// A theme's mark: symmetric equaliser bars drawn from its name alone, the
/// same every frame. It never moves, so it never pretends to be live audio.
fn wave(seed: &str, ink: Color) -> gpui::Div {
    div()
        .h(px(WAVE_MAX_H))
        .flex_none()
        .row()
        .items_center()
        .gap(px(WAVE_GAP))
        .children(wave_heights(seed).into_iter().map(move |h| {
            let k = (h - WAVE_MIN_H) / (WAVE_MAX_H - WAVE_MIN_H);
            div().w(px(WAVE_BAR_W)).h(px(h)).rounded_full().bg(ink.with_alpha(WAVE_INK_LOW + (WAVE_INK_HIGH - WAVE_INK_LOW) * k).hsla())
        }))
}

/// The bar heights of [`wave`]: tallest in the middle, mirrored, varied a
/// little by the name's hash.
fn wave_heights(seed: &str) -> [f32; WAVE_BARS] {
    let mut hash = 7u32;
    for b in seed.bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(u32::from(b));
    }
    let mut out = [0.0; WAVE_BARS];
    let mid = (WAVE_BARS - 1) as f32 / 2.0;
    // The index runs from the outer pair inward; the center is the tall one.
    for i in 0..WAVE_BARS.div_ceil(2) {
        hash = hash.wrapping_mul(17).wrapping_add(11);
        let jitter = (hash % WAVE_STEPS) as f32 / WAVE_STEPS as f32;
        let taper = WAVE_TAPER + (i as f32 / mid.max(1.0)) * WAVE_TAPER;
        let h = WAVE_MIN_H + (WAVE_MAX_H - WAVE_MIN_H) * taper * (WAVE_FLOOR + WAVE_RANGE * jitter);
        out[i] = h.clamp(WAVE_MIN_H, WAVE_MAX_H);
        out[WAVE_BARS - 1 - i] = out[i];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_follows_only_when_asked() {
        let mut cfg = ShellConfig::default();
        cfg.sounds.theme = "ocean".into();
        assert_eq!(desktop_wish(&cfg), None, "plugin off: apps are left alone");
        cfg.plugins.enabled.push(ID.into());
        assert_eq!(desktop_wish(&cfg).as_deref(), Some("ocean"));
        cfg.sounds.desktop_sync = false;
        assert_eq!(desktop_wish(&cfg), None);
        cfg.sounds.desktop_sync = true;
        cfg.sounds.theme = " ".into();
        assert_eq!(desktop_wish(&cfg), None, "no theme: apps get their own back");
    }

    #[test]
    fn specs_name_installed_folders() {
        assert_eq!(theme_name("cosmic"), "COSMIC");
        assert_eq!(theme_name("ocean"), "ocean");
        assert_eq!(theme_name("My Own"), "My Own");
        assert!(UNSET.contains(&"none"));
    }

    #[test]
    fn the_wave_is_bounded_deterministic_and_mirrored() {
        let ocean = wave_heights("ocean");
        assert_eq!(ocean, wave_heights("ocean"), "the same name draws the same mark");
        assert!(ocean.iter().all(|h| (WAVE_MIN_H..=WAVE_MAX_H).contains(h)), "bars stay in the designed range");
        for i in 0..WAVE_BARS / 2 {
            assert_eq!(ocean[i], ocean[WAVE_BARS - 1 - i], "mirrored around the middle");
        }
        assert!(ocean[WAVE_BARS / 2] >= ocean[0], "the middle bar is the tallest");
    }

    #[test]
    fn the_panel_grows_with_its_rows_and_warnings() {
        assert!(panel_height(5, 0) > panel_height(1, 0));
        assert!(panel_height(5, 2) > panel_height(5, 0));
        assert_eq!(panel_height(5, 0), panel_height(1, 0) + 4.0 * ROW_H + 4.0 * LIST_GAP);
    }
}
