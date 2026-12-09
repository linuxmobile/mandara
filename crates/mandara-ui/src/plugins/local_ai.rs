//! Local AI chat connects to an existing server. Ollama also provides a
//! model panel with memory use, installed models and load / unload actions.
//! HTTP work stays off the UI thread; chat streams and transcripts belong
//! to visible views and are released when the last one closes.
//!
//! No timer runs: a chip render refreshes data older than 30 s and
//! schedules its own redraw for then, the open panel does the same every
//! 3 s, so nothing is read while neither is on screen. Chat has no polling.
//! Provider, server and chat limits live in Studio; credentials use the
//! keyring. Commands: `ai models|loaded|load|unload|chat`.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Div, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement as _, Styled, Window, div, prelude::FluentBuilder as _, px, size,
};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{
    ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest,
    PluginRegistry, Zone,
};
use mandara_services::local_ai::{self as ai, Installed, Loaded, Snapshot};
use mandara_theme::{Color, MandaraPalette};
use serde_json::{Value, json};

mod chat;

use super::settings_cache::{ConfigSettings, SettingsCache};

use mandara_services::credentials::{Access, Key, Keyring, Secret, Store as _};
use mandara_services::local_ai::chat::{Provider, Settings};

pub fn settings(config: &mandara_config::ShellConfig) -> Settings {
    let provider = config.plugins.setting(ID, "provider", Provider::Ollama);
    let mut server = config
        .plugins
        .setting_str(ID, "server")
        .unwrap_or("")
        .trim()
        .to_owned();
    if server.is_empty() && provider == Provider::Ollama {
        server = config
            .plugins
            .setting_str(ID, "url")
            .unwrap_or("")
            .trim()
            .to_owned();
    }
    Settings {
        provider,
        server,
        model: config
            .plugins
            .setting_str(ID, "model")
            .unwrap_or("")
            .trim()
            .to_owned(),
        use_api_key: config.plugins.setting(ID, "use_api_key", false),
        context_bytes: config
            .plugins
            .setting(ID, "context_bytes", ai::chat::DEFAULT_CONTEXT_BYTES)
            .clamp(
                *ai::chat::CONTEXT_RANGE.start(),
                *ai::chat::CONTEXT_RANGE.end(),
            ),
        reply_tokens: config
            .plugins
            .setting(ID, "reply_tokens", ai::chat::DEFAULT_REPLY_TOKENS)
            .clamp(*ai::chat::TOKEN_RANGE.start(), *ai::chat::TOKEN_RANGE.end()),
    }
}

struct SharedSettings {
    preferences: Arc<Settings>,
    server: SharedString,
}
impl ConfigSettings for SharedSettings {
    type Scope = ();
    fn resolve(config: &mandara_config::ShellConfig, _: mandara_i18n::Lang, (): ()) -> Self {
        let preferences = settings(config);
        let server = preferences.server().unwrap_or_default().into();
        Self { preferences: Arc::new(preferences), server }
    }
}
thread_local! {
    static SETTINGS: RefCell<SettingsCache<SharedSettings>> = const { RefCell::new(SettingsCache::new()) };
}
fn prepared_settings(config: &Arc<mandara_config::ShellConfig>) -> Rc<SharedSettings> {
    SETTINGS.with(|cache| cache.borrow_mut().get(config, mandara_i18n::language(), ()))
}
fn cached_settings(config: &Arc<mandara_config::ShellConfig>) -> Arc<Settings> {
    prepared_settings(config).preferences.clone()
}

pub fn credential_key(config: &mandara_config::ShellConfig) -> Result<Option<Key>, String> {
    settings(config).credential_key()
}

fn api_key(settings: &Settings) -> Result<Option<Secret>, String> {
    settings
        .credential_key()?
        .map(|key| {
            Keyring
                .read(&key, Access::Quiet)?
                .ok_or_else(|| t("Add your AI server's API key in Studio").to_string())
        })
        .transpose()
}

use super::extras::{Flash, caption, toast};
use super::model_view as fn_view;
use super::panel_fx::{
    EXPIRY_MARGIN, PILL_H_PX, SECTION_H_PX, SMALL_ICON_PX, ViewSet, alpha, dot_ring,
    duration_short, empty_state, partner, percent_text, pill_button, readable, redraw_in, rim,
    section,
};
use crate::bidi::Bidi as _;
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{reveal, text, tokens};

pub const ID: &str = "local-ai";

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards instead of lines, generous radii,
// grouped rows with small inner gaps, and one strong tone in the header's
// glyph seat. Nothing here is louder than the models it describes.

const PANEL_W: f32 = 420.0;
/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
const EMPTY_H: f32 = 150.0;
const SECTION_GAP_PX: f32 = tokens::XS + 2.0;

/// The header: its height, glyph seat and the gap to the titles.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT_PX: f32 = 40.0;
const HEADER_GAP_PX: f32 = tokens::MD;

/// Card radii: the outer container and a nested row.
const CARD_RADIUS_PX: f32 = 20.0;
const ROW_RADIUS_PX: f32 = 14.0;
/// A glyph's share of its seat's side, and a seat inside a card.
const SEAT_GLYPH_SHARE: f32 = 0.48;
const ROW_SEAT_PX: f32 = 32.0;

/// Loaded-model cards: height, gap, padding, name size and line gap.
const CARD_H: f32 = 96.0;
const CARD_GAP_PX: f32 = 8.0;
const CARD_PAD_PX: f32 = tokens::MD;
const NAME_PX: f32 = text::BODY;
const LINE_GAP_PX: f32 = 2.0;
/// A model card's lines sit tighter than GPUI's golden-ratio default, so
/// four lines (name, meta, memory, expiry) fit beside the ring.
const MODEL_LINE_HEIGHT: f32 = 1.2;

/// The GPU ring: diameter, dots, dot size, readout and the unlit track.
const RING_D_PX: f32 = 64.0;
const RING_DOTS: usize = 28;
const RING_DOT_PX: f32 = 3.5;
const RING_TEXT_PX: f32 = 14.0;
/// The unlit (CPU) part of the ring: `(dark, light)` alpha.
const RING_TRACK: (f32, f32) = (0.35, 0.3);

/// The "nothing loaded" row: height and its seat.
const IDLE_H: f32 = 52.0;
const IDLE_SEAT_PX: f32 = 32.0;

/// Installed rows: row height, inner gap, side padding, the grouped card's
/// padding and the rows visible before the list scrolls.
const ROW_H: f32 = 52.0;
const ROW_GAP_PX: f32 = 4.0;
const ROW_PAD_X_PX: f32 = tokens::SM;
const GROUP_PAD_PX: f32 = tokens::SM;
/// A half row peeks below the last full one, so the list reads as scrollable.
const VISIBLE_ROWS: f32 = 4.5;
const SIZE_W_PX: f32 = 56.0;

/// Spinner turn and the padding of busy / status pills.
const SPIN: Duration = Duration::from_millis(900);
const BUSY_PAD_X_PX: f32 = tokens::MD;

/// A note card's wrapped body: leading, line height, a conservative line of
/// characters across scripts, and the lines it may reserve.
const NOTE_LEADING: f32 = 1.5;
const NOTE_LINE_H: f32 = 18.0;
const NOTE_CHARS_PER_LINE: f32 = 34.0;
const NOTE_MAX_LINES: usize = 8;

/// Bar chip.
const CHIP_ICON_PX: f32 = 15.0;
const CHIP_GAP_PX: f32 = 5.0;
const CHIP_IDLE_ALPHA: f32 = 0.6;
const SIZE_EPSILON_PX: f32 = 0.5;
/// Bytes per GiB.
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
/// Fraction → percent.
const PERCENT: f32 = 100.0;

// ── Timing ───────────────────────────────────────────────────────────────

const CHIP_EVERY: Duration = Duration::from_secs(30);
const PANEL_EVERY: Duration = Duration::from_secs(3);

fn url(cx: &App) -> SharedString {
    prepared_settings(&crate::state::config(cx).read(cx).snapshot()).server.clone()
}

// ── Model (one per shell process) ────────────────────────────────────────

/// Labels formatted once per fetch.
struct Labels {
    chip: Option<SharedString>,
    subtitle: SharedString,
}

#[derive(Default)]
struct Model {
    data: Option<Rc<Result<Snapshot, String>>>,
    labels: Option<Labels>,
    /// The address the data came from (a new `url` refetches).
    from: SharedString,
    fetched: Option<Instant>,
    fetching: bool,
    generation: u64,
    action_busy: bool,
    expanded: bool,
    language: Option<mandara_i18n::Lang>,
    authenticated: bool,
    loading: BTreeSet<String>,
    unloading: BTreeSet<String>,
    flash: Flash,
    views: ViewSet,
}

thread_local! {
    static MODEL: OnceCell<Rc<RefCell<Model>>> = const { OnceCell::new() };
}

fn model() -> Rc<RefCell<Model>> {
    MODEL.with(|cell| cell.get_or_init(|| Rc::new(RefCell::new(Model::default()))).clone())
}

fn evict() -> bool {
    SETTINGS.with(|cache| cache.borrow_mut().clear());
    MODEL.with(|cell| {
        let Some(model) = cell.get() else { return false };
        let mut state = model.borrow_mut();
        state.generation = state.generation.wrapping_add(1);
        state.data = None;
        state.labels = None;
        state.from = SharedString::default();
        state.loading = BTreeSet::new();
        state.unloading = BTreeSet::new();
        state.flash = Flash::default();
        state.fetched = None;
        state.expanded = false;
        state.views = ViewSet::default();
        true
    })
}

pub(super) fn stop() {
    let chat = chat::discard();
    if evict() || chat { mandara_services::memory::request_trim(); }
}

fn notify(cx: &mut App) {
    let views = model().borrow().views.clone();
    views.notify(cx);
}

pub fn gib(bytes: u64) -> String {
    tf(
        "{value} GiB",
        &[("value", &format!("{:.1}", bytes as f64 / GIB))],
    )
}

/// `100% GPU`, `38% GPU / 62% CPU` or `100% CPU`.
fn split_label(share: f32) -> String {
    let gpu = (share * PERCENT).round() as i64;
    match gpu {
        100 => t("100% GPU").into(),
        0 => t("100% CPU").into(),
        g => tf(
            "{gpu}% GPU / {cpu}% CPU",
            &[("gpu", &g), ("cpu", &(100 - g))],
        ),
    }
}

fn labels(data: &Result<Snapshot, String>) -> Labels {
    match data {
        Ok(s) => Labels {
            chip: (!s.loaded.is_empty()).then(|| gib(s.vram()).into()),
            subtitle: match s.loaded.len() {
                0 => tf(
                    "Ollama {version} · nothing loaded",
                    &[("version", &s.version)],
                ),
                n => tf(
                    "Ollama {version} · {count} loaded",
                    &[("version", &s.version), ("count", &n)],
                ),
            }
            .into(),
        },
        Err(_) => Labels {
            chip: None,
            // The status pill names the failure; the note card below gives
            // the reason, so the supporting line stays the server's name.
            subtitle: t("Ollama").into(),
        },
    }
}

fn refresh(cx: &mut App) {
    let m = model();
    if std::mem::replace(&mut m.borrow_mut().fetching, true) {
        return;
    }
    let base = url(cx);
    let generation = m.borrow().generation;
    let catalog = m.borrow().expanded;
    let preferences = cached_settings(&crate::state::config(cx).read(cx).snapshot());
    cx.spawn(async move |cx| {
        let from = base.clone();
        let data = mandara_services::runtime::unblock(move || {
            let base = preferences.server()?;
            let key = api_key(&preferences)?;
            ai::fetch_authenticated(&base, key.as_ref(), catalog)
        })
        .await;
        let views = {
            let mut mb = m.borrow_mut();
            if mb.generation == generation {
                mb.labels = Some(labels(&data));
                mb.data = Some(Rc::new(data));
                mb.from = from;
                mb.fetched = Some(Instant::now());
            }
            mb.fetching = false;
            mb.views.clone()
        };
        views.notify_async(cx);
    })
    .detach();
}

fn keep_fresh(every: Duration, window: &mut Window, cx: &mut App) {
    let base = url(cx);
    let authenticated = cached_settings(&crate::state::config(cx).read(cx).snapshot()).use_api_key;
    let stale = {
        let m = model();
        let mut mb = m.borrow_mut();
        mb.views.track(window);
        if mb.from != base || mb.authenticated != authenticated {
            mb.authenticated = authenticated;
            mb.from.clone_from(&base);
            mb.generation = mb.generation.wrapping_add(1);
            mb.data = None;
            mb.labels = None;
            mb.fetched = None;
        }
        let language = mandara_i18n::language();
        if mb.language != Some(language) {
            mb.labels = mb.data.as_deref().map(labels);
            mb.language = Some(language);
        }
        mb.fetched.is_none_or(|at| at.elapsed() >= every)
    };
    if stale {
        refresh(cx);
    }
    redraw_in(every + EXPIRY_MARGIN, window, cx);
}

#[derive(Clone, Debug)]
enum Action {
    Load(String),
    Unload(String),
    UnloadAll,
}

/// Loads or unloads off the UI thread, then refreshes. The reply carries
/// the JSON for commands; the outcome also shows as a toast.
fn act(action: Action, cx: &mut App) -> async_channel::Receiver<Result<String, String>> {
    let (tx, rx) = async_channel::bounded(1);
    let m = model();
    if cached_settings(&crate::state::config(cx).read(cx).snapshot()).provider != Provider::Ollama
        || m.borrow().action_busy
    {
        let error: String = t(
            "Model memory controls require Ollama and one action at a time",
        ).into();
        m.borrow_mut().flash.show(false, error.clone());
        notify(cx);
        let _ = tx.try_send(Err(error));
        return rx;
    }
    {
        let mut mb = m.borrow_mut();
        mb.action_busy = true;
        match &action {
            Action::Load(n) => drop(mb.loading.insert(n.clone())),
            Action::Unload(n) => drop(mb.unloading.insert(n.clone())),
            Action::UnloadAll => {}
        }
    }
    notify(cx);
    let preferences = cached_settings(&crate::state::config(cx).read(cx).snapshot());
    cx.spawn(async move |cx| {
        let work = action.clone();
        let result: Result<Value, String> = mandara_services::runtime::unblock(move || {
            let base = preferences.server()?;
            let key = api_key(&preferences)?;
            let snap = ai::fetch_authenticated(&base, key.as_ref(), true)?;
            match work {
                Action::Load(q) => {
                    let name = ai::resolve(snap.installed.iter().map(|m| m.name.as_str()), &q)?;
                    ai::load_authenticated(&base, &name, key.as_ref())
                        .map(|_| json!({ "loaded": name, "keep_alive": ai::WARM_KEEP_ALIVE }))
                }
                Action::Unload(q) => {
                    let name = ai::resolve(snap.loaded.iter().map(|m| m.name.as_str()), &q)?;
                    ai::unload_authenticated(&base, &name, key.as_ref())
                        .map(|_| json!({ "unloaded": [name] }))
                }
                Action::UnloadAll => {
                    let names: Vec<String> = snap.loaded.iter().map(|m| m.name.clone()).collect();
                    for n in &names {
                        ai::unload_authenticated(&base, n, key.as_ref())?;
                    }
                    Ok(json!({ "unloaded": names }))
                }
            }
        })
        .await;
        {
            let mut mb = m.borrow_mut();
            mb.action_busy = false;
            match &action {
                Action::Load(n) => drop(mb.loading.remove(n)),
                Action::Unload(n) => drop(mb.unloading.remove(n)),
                Action::UnloadAll => {}
            }
            match (&result, &action) {
                (Ok(_), Action::Load(n)) => {
                    mb.flash.show(true, tf("{model} is ready", &[("model", n)]))
                }
                (Ok(_), Action::Unload(n)) => {
                    mb.flash.show(true, tf("Unloaded {model}", &[("model", n)]))
                }
                (Ok(_), Action::UnloadAll) => mb.flash.show(true, t("Unloaded every model")),
                (Err(e), _) => mb.flash.show(false, e.clone()),
            }
            mb.fetched = None;
        }
        let _ = tx.try_send(result.map(|v| v.to_string()));
        cx.update(|cx| {
            if super::lifecycle::is_on(ID, cx) { refresh(cx); notify(cx); }
            else { stop(); }
        });
    })
    .detach();
    rx
}

// ── Pieces ───────────────────────────────────────────────────────────────

pub(super) fn spinner(id: &'static str, tint: mandara_theme::Color) -> AnyElement {
    gpui::svg()
        .path("icons/refresh.svg")
        .size(px(SMALL_ICON_PX))
        .flex_none()
        .text_color(tint.hsla())
        .with_animation(id, Animation::new(SPIN).repeat(), |svg, delta| {
            svg.with_transformation(gpui::Transformation::rotate(gpui::radians(
                delta * std::f32::consts::TAU,
            )))
        })
        .into_any_element()
}

/// A muted pill with a spinner (an action in flight).
fn busy_pill(id: &'static str, label: &'static str, palette: &MandaraPalette) -> AnyElement {
    let accent = readable(palette.primary, palette);
    div()
        .h(px(PILL_H_PX))
        .px(px(BUSY_PAD_X_PX))
        .flex_none()
        .rounded_full()
        .bg(palette.surface_container_high.hsla())
        .row()
        .items_center()
        .gap(px(SECTION_GAP_PX))
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.on_surface_variant.hsla())
        .child(spinner(id, accent))
        .child(label)
        .into_any_element()
}

/// A tonal card in the current card designs: a flat palette fill, no sheen.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    use crate::components::surfaces::{CardSurface as _, Fill};
    div().clipped_card_surface(
        crate::style::radius(CARD_RADIUS_PX),
        Fill(fill, None),
        rim(palette),
        palette,
    )
}

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in `ink`.
fn seat(icon_name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(tokens::MD)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

/// A small tonal pill naming a state: icon and word, never colour alone.
fn status_pill(
    glyph: &'static str,
    label: impl Into<SharedString>,
    ink: Color,
    palette: &MandaraPalette,
) -> Div {
    let label: SharedString = label.into();
    div()
        .h(px(PILL_H_PX))
        .px(px(BUSY_PAD_X_PX))
        .flex_none()
        .rounded_full()
        .bg(palette.surface_container_high.hsla())
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .child(icon(glyph, SMALL_ICON_PX, ink))
        .child(
            div()
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink.hsla())
                .child(label),
        )
}

/// A model's metadata (parameter size, quantization, family) as one
/// supporting line, in reading order but with its Latin names kept LTR.
fn meta_line(parts: &[&str], palette: &MandaraPalette) -> Div {
    let line = parts
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ");
    if line.is_empty() {
        return div();
    }
    div()
        .truncate()
        .text_size(px(text::BODY_S))
        .line_height(gpui::relative(MODEL_LINE_HEIGHT))
        .text_color(palette.on_surface_variant.hsla())
        .child(crate::bidi::ltr_isolate(&line))
}

/// Lines a note's body reserves at [`NOTE_CHARS_PER_LINE`].
fn note_lines(body: &str) -> usize {
    ((body.chars().count() as f32 / NOTE_CHARS_PER_LINE).ceil() as usize).clamp(1, NOTE_MAX_LINES)
}

/// The height of a [`note_card`] for `body`: padding, title row, the gap and
/// the wrapped lines, so the sized panel never cuts the reason off.
fn note_h(body: &str) -> f32 {
    CARD_PAD_PX * 2.0 + ROW_H + CARD_GAP_PX + note_lines(body) as f32 * NOTE_LINE_H
}

/// A designed state card (looking, unreachable): a glyph seat, a short title
/// and the reason in full, wrapped.
fn note_card(
    glyph: &'static str,
    ink: Color,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    palette: &MandaraPalette,
) -> AnyElement {
    let (title, body): (SharedString, SharedString) = (title.into(), body.into());
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD_PX))
        .flex()
        .flex_col()
        .gap(px(CARD_GAP_PX))
        .child(
            div()
                .h(px(ROW_H))
                .row()
                .items_center()
                .gap(px(tokens::MD))
                .child(seat(glyph, ROW_SEAT_PX, palette.surface_container_high, ink))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.on_surface.hsla())
                        .child(title),
                ),
        )
        .child(
            div()
                .text_size(px(text::BODY_S))
                .line_height(gpui::relative(NOTE_LEADING))
                .text_color(palette.on_surface_variant.hsla())
                .child(crate::bidi::paragraph(body)),
        )
        .into_any_element()
}

fn countdown(expires_at: Option<i64>) -> String {
    match expires_at {
        None => t("stays loaded").into(),
        Some(at) => {
            let left = at - chrono::Utc::now().timestamp();
            if left <= 0 {
                t("unloading…").into()
            } else {
                tf("unloads in {span}", &[("span", &duration_short(left))])
            }
        }
    }
}

fn loaded_card(i: usize, m: &Loaded, unloading: bool, palette: &MandaraPalette) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let cpu = readable(palette.tertiary, palette);
    let share = m.gpu_share();
    let ring = dot_ring(
        share,
        RING_D_PX,
        RING_DOTS,
        RING_DOT_PX,
        accent,
        partner(accent),
        cpu.with_alpha(alpha(RING_TRACK, palette)),
        div()
            .text_size(px(RING_TEXT_PX))
            .font_weight(FontWeight::SEMIBOLD)
            .font_features(tabular_nums())
            .child(percent_text(share))
            .into_any_element(),
    );
    let name = m.name.clone();
    let action = if unloading {
        busy_pill("ai-unloading", t("Unloading…"), palette)
    } else {
        pill_button(
            ("ai-unload", i),
            Some("eject"),
            t("Unload"),
            readable(palette.urgent_coral, palette),
            palette,
            move |_, cx| drop(act(Action::Unload(name.clone()), cx)),
        )
        .into_any_element()
    };
    tonal_card(palette.surface_container_low, palette)
        .h(px(CARD_H))
        .p(px(CARD_PAD_PX))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(ring)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(LINE_GAP_PX))
                .child(
                    div()
                        .truncate()
                        .text_size(px(NAME_PX))
                        .line_height(gpui::relative(MODEL_LINE_HEIGHT))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .child(m.name.clone()),
                )
                .child(meta_line(
                    &[m.parameter_size.as_str(), m.quantization.as_str()],
                    palette,
                ))
                .child(
                    div()
                        .text_size(px(text::BODY_S))
                        .line_height(gpui::relative(MODEL_LINE_HEIGHT))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(accent.hsla())
                        .font_features(tabular_nums())
                        .child(crate::bidi::ltr_isolate(&tf(
                            "{split} · {memory}",
                            &[("split", &split_label(share)), ("memory", &gib(m.size))],
                        ))),
                )
                .child(
                    caption(countdown(m.expires_at), palette)
                        .line_height(gpui::relative(MODEL_LINE_HEIGHT))
                        .font_features(tabular_nums()),
                ),
        )
        .child(action)
        .into_any_element()
}

fn installed_row(
    i: usize,
    m: &Installed,
    loaded: bool,
    loading: bool,
    palette: &MandaraPalette,
) -> AnyElement {
    let accent = readable(palette.primary, palette);
    let name = m.name.clone();
    let action = if loading {
        busy_pill("ai-loading", t("Loading…"), palette)
    } else if loaded {
        status_pill(
            "check",
            t("Loaded"),
            readable(palette.success_emerald, palette),
            palette,
        )
        .into_any_element()
    } else {
        pill_button(
            ("ai-load", i),
            Some("play"),
            t("Load"),
            accent,
            palette,
            move |_, cx| drop(act(Action::Load(name.clone()), cx)),
        )
        .into_any_element()
    };
    div()
        .h(px(ROW_H))
        .flex_none()
        .px(px(ROW_PAD_X_PX))
        .rounded(px(crate::style::radius(ROW_RADIUS_PX)))
        .bg(palette.surface_container.hsla())
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .child(seat(
            "box",
            ROW_SEAT_PX,
            palette.surface_container_high,
            accent,
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(LINE_GAP_PX))
                .child(
                    div()
                        .truncate()
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.on_surface.hsla())
                        .child(m.name.clone()),
                )
                .child(meta_line(
                    &[
                        m.parameter_size.as_str(),
                        m.quantization.as_str(),
                        m.family.as_str(),
                    ],
                    palette,
                )),
        )
        .child(
            div()
                .w(px(SIZE_W_PX))
                .flex_none()
                .text_end()
                .font_features(tabular_nums())
                .text_size(px(text::LABEL))
                .text_color(palette.on_surface_variant.hsla())
                .child(crate::bidi::ltr_isolate(&gib(m.size))),
        )
        .child(action)
        .into_any_element()
}

/// The "nothing loaded" row: a quiet tonal line, not an empty hole.
fn idle_line(palette: &MandaraPalette) -> AnyElement {
    tonal_card(palette.surface_container_low, palette)
        .h(px(IDLE_H))
        .px(px(CARD_PAD_PX))
        .row()
        .items_center()
        .gap(px(tokens::MD))
        .child(seat(
            "moon",
            IDLE_SEAT_PX,
            palette.surface_container_high,
            palette.on_surface_variant,
        ))
        .child(caption(
            t("No model in memory: Load one below to warm it up"),
            palette,
        ))
        .into_any_element()
}

// ── Views ────────────────────────────────────────────────────────────────

/// The panel's header: the glyph seat in the one strong tone, the title and
/// the server line, then the status and the way back to the chat.
fn panel_header(
    subtitle: SharedString,
    status: AnyElement,
    trailing: AnyElement,
    palette: &MandaraPalette,
) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP_PX))
        .child(seat(
            "sparkles",
            HEADER_SEAT_PX,
            palette.primary_container,
            readable(palette.primary, palette),
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(text::TITLE))
                        .line_height(gpui::relative(MODEL_LINE_HEIGHT))
                        .font_weight(FontWeight::SEMIBOLD)
                        .whitespace_nowrap()
                        .truncate()
                        .text_color(palette.on_surface.hsla())
                        .child(t("Local AI")),
                )
                .child(
                    div()
                        .text_size(px(text::BODY_S))
                        .line_height(gpui::relative(MODEL_LINE_HEIGHT))
                        .text_color(palette.on_surface_variant.hsla())
                        .truncate()
                        .child(subtitle),
                ),
        )
        .child(status)
        .child(trailing)
}

fn bar_view(palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    if cached_settings(&crate::state::config(cx).read(cx).snapshot()).provider != Provider::Ollama {
        if model().borrow().data.is_some() {
            evict();
        }
        return icon(
            "sparkles",
            crate::style::bar_icon(CHIP_ICON_PX),
            readable(palette.primary, palette),
        )
        .into_any_element();
    }
    keep_fresh(CHIP_EVERY, window, cx);
    let m = model();
    let mb = m.borrow();
    let reachable = matches!(mb.data.as_deref(), Some(Ok(_)));
    let chip = mb.labels.as_ref().and_then(|l| l.chip.clone());
    let tint = if chip.is_some() {
        readable(palette.primary, palette)
    } else if reachable {
        palette.on_surface
    } else {
        palette.on_surface_variant.with_alpha(CHIP_IDLE_ALPHA)
    };
    div()
        .flex()
        .items_center()
        .gap(px(CHIP_GAP_PX))
        .child(icon("sparkles", crate::style::bar_icon(CHIP_ICON_PX), tint))
        .when_some(chip, |el, label| {
            el.child(
                div()
                    .font_features(tabular_nums())
                    .text_size(px(text::BODY_S))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label),
            )
        })
        .into_any_element()
}

struct View {
    p: PanelCx,
    size_cell: Rc<Cell<gpui::Size<gpui::Pixels>>>,
    chat: chat::State,
}

impl View {
    fn set_height(&self, h: f32) {
        if (f32::from(self.size_cell.get().height) - h).abs() > SIZE_EPSILON_PX {
            self.size_cell.set(size(px(PANEL_W), px(h)));
        }
    }

    fn render(&self, palette: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
        if self.p.progress() <= 0.0 {
            return div().into_any_element();
        }
        chat::track(&self.chat, &self.p, window, cx);
        if !chat::show_models()
            || cached_settings(&crate::state::config(cx).read(cx).snapshot()).provider != Provider::Ollama
        {
            self.size_cell.set(size(px(chat::WIDTH), px(chat::HEIGHT)));
            return chat::render(&self.chat, palette, window, cx);
        }
        if !model().borrow().expanded {
            let m = model();
            let mut state = m.borrow_mut();
            state.expanded = true;
            state.fetched = None;
        }
        if self.p.progress() > 0.0 {
            keep_fresh(PANEL_EVERY, window, cx);
        } else {
            model().borrow().views.track(window);
        }
        let m = model();
        let (data, subtitle, loading, unloading, flash) = {
            let mb = m.borrow();
            (
                mb.data.clone(),
                mb.labels.as_ref().map(|l| l.subtitle.clone()),
                mb.loading.clone(),
                mb.unloading.clone(),
                mb.flash.clone(),
            )
        };
        let flash = flash.current(window, cx);
        let accent = readable(palette.primary, palette);
        let (status_glyph, status_word, status_ink) = match data.as_deref() {
            None => ("refresh", t("Loading…"), palette.on_surface_variant),
            Some(Err(_)) => (
                "alert",
                t("Not reachable"),
                readable(palette.warning_amber, palette),
            ),
            Some(Ok(_)) => (
                "check",
                t("Ready"),
                readable(palette.success_emerald, palette),
            ),
        };
        let mut h = PAD * 2.0 + HEADER_H;
        let mut blocks: Vec<AnyElement> = Vec::new();
        match data.as_deref() {
            None => {
                let address = url(cx);
                h += GAP + note_h(address.as_ref());
                blocks.push(note_card(
                    "refresh",
                    accent,
                    t("Looking for Ollama…"),
                    address,
                    palette,
                ));
            }
            Some(Err(error)) => {
                h += GAP + note_h(error);
                blocks.push(note_card(
                    "alert",
                    readable(palette.warning_amber, palette),
                    t("Ollama isn't reachable"),
                    error.clone(),
                    palette,
                ));
            }
            Some(Ok(s)) => {
                let loaded_h = if s.loaded.is_empty() {
                    IDLE_H
                } else {
                    s.loaded.len() as f32 * (CARD_H + CARD_GAP_PX) - CARD_GAP_PX
                };
                h += GAP + SECTION_H_PX + SECTION_GAP_PX + loaded_h;
                let vram = (!s.loaded.is_empty()).then(|| {
                    div()
                        .text_size(px(text::LABEL))
                        .font_features(tabular_nums())
                        .text_color(accent.hsla())
                        .child(gib(s.vram()))
                        .into_any_element()
                });
                let loaded: AnyElement = if s.loaded.is_empty() {
                    idle_line(palette)
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(CARD_GAP_PX))
                        .children(s.loaded.iter().enumerate().map(|(i, l)| {
                            loaded_card(i, l, unloading.contains(&l.name), palette)
                        }))
                        .into_any_element()
                };
                blocks.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(SECTION_GAP_PX))
                        .child(section(t("Loaded now"), palette, vram))
                        .child(loaded)
                        .into_any_element(),
                );
                if s.installed.is_empty() {
                    h += GAP + EMPTY_H;
                    blocks.push(
                        empty_state(
                            "download",
                            t("No models installed"),
                            t("Pull one with: ollama pull llama3.2"),
                            EMPTY_H,
                            palette,
                        )
                        .into_any_element(),
                    );
                } else {
                    let list_h = (s.installed.len() as f32).min(VISIBLE_ROWS)
                        * (ROW_H + ROW_GAP_PX)
                        - ROW_GAP_PX;
                    h += GAP
                        + SECTION_H_PX
                        + SECTION_GAP_PX
                        + GROUP_PAD_PX * 2.0
                        + list_h;
                    let rows: Vec<AnyElement> = s
                        .installed
                        .iter()
                        .enumerate()
                        .map(|(i, im)| {
                            installed_row(
                                i,
                                im,
                                s.is_loaded(&im.name),
                                loading.contains(&im.name),
                                palette,
                            )
                        })
                        .collect();
                    blocks.push(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(SECTION_GAP_PX))
                            .child(section(t("Installed"), palette, None))
                            .child(
                                tonal_card(palette.surface_container_low, palette)
                                    .p(px(GROUP_PAD_PX))
                                    .child(div().h(px(list_h)).child(
                                        div()
                                            .id("ai-installed")
                                            .size_full()
                                            .overflow_y_scroll()
                                            .flex()
                                            .flex_col()
                                            .gap(px(ROW_GAP_PX))
                                            .children(rows),
                                    )),
                            )
                            .into_any_element(),
                    );
                }
            }
        }
        self.set_height(h);
        let subtitle = subtitle.unwrap_or_else(|| t("Ollama").into());
        let status = status_pill(status_glyph, status_word, status_ink, palette).into_any_element();
        let back = pill_button(
            "ai-chat-tab",
            Some(crate::bidi::dir_icon("chevron-left")),
            t("Chat"),
            palette.on_surface_variant,
            palette,
            |_, cx| chat::open_chat(cx),
        )
        .into_any_element();
        let mut col = div().flex().flex_col().gap(px(GAP)).child(reveal(
            &self.p,
            0,
            panel_header(subtitle, status, back, palette),
        ));
        for (i, b) in blocks.into_iter().enumerate() {
            col = col.child(reveal(&self.p, i + 1, b));
        }
        div()
            .relative()
            .size_full()
            .p(px(PAD))
            .child(col)
            .when_some(flash, |el, (ok, msg)| {
                el.child(toast(ok, msg, PAD, palette))
            })
            .into_any_element()
    }
}

// ── Commands ─────────────────────────────────────────────────────────────

pub fn register(r: &mut PluginRegistry) {
    r.register(
        PluginManifest::builtin(
            ID,
            tk("Local AI"),
            tk("Chat with local AI servers, with Ollama model and memory controls"),
            Some(Zone::Right),
        )
        .opt_in(),
        |window, cx, panel_cx| {
            let bar = fn_view(None, bar_view, window, cx);
            let size_cell = Rc::new(Cell::new(size(
                px(PANEL_W),
                px(PAD * 2.0 + HEADER_H + GAP + EMPTY_H),
            )));
            let view = View {
                p: panel_cx.clone(),
                size_cell: size_cell.clone(),
                chat: chat::State::new(cx),
            };
            let panel = fn_view(
                None,
                move |palette, window, cx| view.render(palette, window, cx),
                window,
                cx,
            );
            PluginInstance {
                bar: Some(bar),
                panel: Some(PanelSpec {
                    view: panel,
                    size: size_cell,
                }),
                ..PluginInstance::empty()
            }
        },
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "ai chat send",
            tk("Send a message to your configured AI server"),
            |args, cx| chat::send(args.rest(0), cx).map(Output::Pending),
        )
        .arg(ArgSpec::required(
            "message",
            ArgKind::String,
            tk("Message to send"),
        ))
        .example("ai chat send Explain this idea"),
    );
    r.command(
        ID,
        CommandSpec::new("ai chat stop", tk("Stop the current AI reply"), |_, cx| {
            Ok(json!({"stopped":chat::stop(cx)}))
        }),
    );
    r.command(
        ID,
        CommandSpec::new(
            "ai chat new",
            tk("Clear the current chat and start a new server session"),
            |_, cx| {
                chat::reset(cx);
                Ok(json!({"cleared":true}))
            },
        ),
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "ai models",
            tk("Available models or workspaces on your configured AI server (JSON)"),
            |_, cx| {
                let preferences = cached_settings(&crate::state::config(cx).read(cx).snapshot());
                Ok(crate::powerctl::pending(move || {
                    let key = api_key(&preferences)?;
                    if preferences.provider == Provider::Ollama {
                        ai::fetch_authenticated(&preferences.server()?, key.as_ref(), true).map(|snapshot| json!({"version":snapshot.version,"models":snapshot.installed}))
                    } else { ai::chat::catalog(&preferences, key.as_ref()).map(|models| json!({"provider":preferences.provider.id(),"models":models})) }
                }))
            },
        ),
    );
    r.command(
        ID,
        CommandSpec::new_output("ai loaded", tk("Models loaded in memory with their VRAM share and unload time (JSON)"), |_, cx| {
            let preferences = cached_settings(&crate::state::config(cx).read(cx).snapshot());
            if preferences.provider != Provider::Ollama { return Err(t("This server manages model loading and memory use.").into()); }
            Ok(crate::powerctl::pending(move || {
                let key = api_key(&preferences)?;
                ai::fetch_authenticated(&preferences.server()?, key.as_ref(), false).map(|s| {
                    let models: Vec<Value> = s.loaded.iter().map(|m| json!({ "name": m.name, "size": m.size, "size_vram": m.size_vram, "gpu_share": m.gpu_share(), "expires_at": m.expires_at, "parameter_size": m.parameter_size, "quantization": m.quantization, "family": m.family })).collect();
                    json!({ "version": s.version, "vram": s.vram(), "models": models })
                })
            }))
        }),
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "ai load",
            tk("Load a model into memory to warm it up (kept for 10 minutes)"),
            |a, cx| Ok(Output::Pending(act(Action::Load(a.rest(0)), cx))),
        )
        .arg(ArgSpec::required(
            "model",
            ArgKind::String,
            tk("installed model name, e.g. llama3.2:3b"),
        ))
        .example("ai load llama3.2"),
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "ai unload",
            tk("Unload a model from memory now, or every model with all"),
            |a, cx| {
                let q = a.rest(0);
                let action = if q == "all" {
                    Action::UnloadAll
                } else {
                    Action::Unload(q)
                };
                Ok(Output::Pending(act(action, cx)))
            },
        )
        .arg(ArgSpec::required(
            "model",
            ArgKind::String,
            tk("loaded model name, or all"),
        ))
        .example("ai unload qwen2.5:32b")
        .example("ai unload all"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_settings_are_shared_and_follow_live_configuration_without_owning_it() {
        let original = Arc::new(mandara_config::ShellConfig::default());
        let first = cached_settings(&original);
        assert!(Arc::ptr_eq(&first, &cached_settings(&original)));
        assert_eq!(Arc::strong_count(&original), 1);
        let mut changed = (*original).clone();
        changed.plugins.settings.entry(ID.into()).or_default().insert("provider".into(), "jan".into());
        let changed = Arc::new(changed);
        assert_eq!(cached_settings(&changed).provider, Provider::Jan);
        let weak = Arc::downgrade(&changed); drop(changed);
        assert!(weak.upgrade().is_none());
        stop();
        assert!(!Arc::ptr_eq(&first, &cached_settings(&original)));
        stop();
    }

    #[test]
    fn server_presets_preserve_an_existing_ollama_address_and_keys_follow_servers() {
        let mut config = mandara_config::ShellConfig::default();
        config
            .plugins
            .settings
            .entry(ID.into())
            .or_default()
            .insert("url".into(), "http://127.0.0.1:9999".into());
        assert_eq!(settings(&config).server().unwrap(), "http://127.0.0.1:9999");
        config.plugins.settings.get_mut(ID).unwrap().insert("server".into(), "http://127.0.0.1:11435".into());
        assert_eq!(settings(&config).server().unwrap(), "http://127.0.0.1:11435", "the Studio control supersedes the old address");
        config.plugins.settings.get_mut(ID).unwrap().remove("server");
        config
            .plugins
            .settings
            .get_mut(ID)
            .unwrap()
            .insert("provider".into(), "jan".into());
        assert_eq!(settings(&config).server().unwrap(), Provider::Jan.server());
        assert!(credential_key(&config).unwrap().is_none());
        config
            .plugins
            .settings
            .get_mut(ID)
            .unwrap()
            .insert("use_api_key".into(), true.into());
        assert_eq!(
            credential_key(&config).unwrap().unwrap().server,
            Provider::Jan.server()
        );
        config
            .plugins
            .settings
            .get_mut(ID)
            .unwrap()
            .insert("provider".into(), "anything-llm".into());
        assert_eq!(settings(&config).provider, Provider::AnythingLlm);
        assert!(credential_key(&config).unwrap().is_some());
    }

    #[test]
    fn gpu_splits_read_naturally() {
        assert_eq!(split_label(1.0), "100% GPU");
        assert_eq!(split_label(0.38), "38% GPU / 62% CPU");
        assert_eq!(split_label(0.0), "100% CPU");
        assert_eq!(gib(6 * 1024 * 1024 * 1024 + 214_748_364), "6.2 GiB");
    }

    #[test]
    fn chip_label_shows_vram_only_while_loaded() {
        let loaded = Loaded {
            name: "m".into(),
            size: 4 << 30,
            size_vram: 3 << 30,
            expires_at: None,
            family: String::new(),
            parameter_size: String::new(),
            quantization: String::new(),
        };
        let l = labels(&Ok(Snapshot {
            version: "0.12.3".into(),
            loaded: vec![loaded],
            installed: Vec::new(),
        }));
        assert_eq!(l.chip.as_deref(), Some("3.0 GiB"));
        assert!(labels(&Ok(Snapshot::default())).chip.is_none());
        assert!(labels(&Err("down".into())).chip.is_none());
    }
}
