//! Studio → Audio & media: per-app volume mixer, output / input device
//! pickers (PulseAudio protocol, pure Rust; works on PipeWire) and the
//! media panel's visualizer style with a live preview, plus the shell's
//! global "Mute all sound" switch. Devices can be
//! renamed and hidden (`[audio]`), apps sent to their own output
//! (`[[audio.routes]]`), media players ignored (`[media]`), and shell
//! sounds (`[sounds]`) previewed.
//!
//! The mixer subscribes to stream / device events only while this page is
//! open; the preview taps the shared spectrum capture only while sound is
//! playing and the page is visible.

use mandara_ui::bidi::Bidi as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::{AnyElement, ClickEvent, Context, Div, FontWeight, Global, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledImage as _, div, prelude::FluentBuilder as _, px};
use mandara_config::ShellConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_services::audio::{self, Device, Mixer, Stream};
use mandara_theme::MandaraPalette;
use mandara_ui::icons::icon;
use mandara_ui::plugins::visualizer;

use super::StudioView;
use super::compositor_page::{card, group_title, heading};
use super::{expressive, grouped};
use crate::registry::{self, Section};
use crate::tokens::*;

/// What Audio → Listen does.
const LISTEN_HELP: &str = mandara_i18n::tk("Plays each sound from your theme at the volume above (even while shell sounds are off). Your own files: `[sounds.files]` in config.toml.");

#[derive(Default)]
struct AudioStudio {
    mixer: Option<Result<Mixer, String>>,
    /// The watcher + refresh loop run while this is set and true.
    alive: Option<Arc<AtomicBool>>,
    tap: Option<mandara_services::spectrum::Spectrum>,
    smoothed: Vec<f32>,
    /// Volume being dragged per stream (shown until the server confirms).
    dragging: Option<(u32, f32)>,
    /// The media player the shell follows, when it lets you change its own
    /// volume: its streams' sliders set that level ([`player_volume`]).
    player: Option<PlayerLevel>,
    /// The device (server name) whose label is being edited.
    renaming: Option<String>,
}
impl Global for AudioStudio {}

fn state(cx: &mut gpui::App) -> &mut AudioStudio {
    cx.default_global::<AudioStudio>()
}

/// Runs a mixer call off the UI thread; failures are logged.
fn run(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(err) = f() {
            tracing::warn!("audio: {err}");
        }
    });
}

/// [`run`] for a slider: the write ends when the call returns, so the
/// slider keeps one write in flight and sends only your latest value next
/// ([`mandara_ui::slider_model`]).
fn run_write(f: impl FnOnce() -> Result<(), String> + Send + 'static) -> mandara_ui::slider_model::Write {
    let (done, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let result = f();
        if let Err(err) = &result {
            tracing::warn!("audio: {err}");
        }
        let _ = done.try_send(result.map(|()| String::new()));
    });
    Some(rx)
}

/// The media player the shell follows (`media status`) when it lets you
/// change its own volume.
#[derive(Clone, Debug, PartialEq)]
struct PlayerLevel {
    /// Its identity, lowercase (matched against the mixer's apps).
    identity: String,
    /// Its own volume, `0..=1`.
    volume: f32,
}

/// The player in a `media status` reply whose own volume you can change:
/// the shell reports `volume` only when the player accepts control and
/// declares it writable.
fn player_level(status: &serde_json::Value) -> Option<PlayerLevel> {
    let volume = status.get("volume")?.as_f64().filter(|v| v.is_finite())?;
    let identity = status.get("player")?.as_str()?.to_lowercase();
    (!identity.is_empty()).then_some(PlayerLevel { identity, volume: (volume as f32).max(0.0) })
}

/// The player's own volume when `s` is the followed player's stream. Such
/// a player puts its own level back on its stream whenever it plays or
/// pauses, undoing a change to the stream's volume, so its slider sets the
/// player's level instead (as the shell's sound panel does).
fn player_volume(s: &Stream, player: Option<&PlayerLevel>) -> Option<f32> {
    player.filter(|p| mandara_ui::plugins::audio::stream_is_players(s, &p.identity)).map(|p| p.volume)
}

/// The top of a player's own volume (MPRIS: `1.0` is its full level).
const PLAYER_LIMIT: f32 = 1.0;
/// Volumes in `mandara msg` commands are percents.
const PERCENT: f32 = 100.0;

/// A slider position (`0..=1`) as a volume up to `limit`, snapped to
/// hundredths.
fn snap_volume(frac: f32, limit: f32) -> f32 {
    ((frac.clamp(0.0, 1.0) * limit * VOLUME_STEPS).round() / VOLUME_STEPS).clamp(0.0, limit)
}

/// Sets the followed player's own volume through the shell, which is the
/// one following it (`media volume set`); `None` without the shell.
fn set_player_volume(level: f32, cx: &gpui::App) -> mandara_ui::slider_model::Write {
    let ipc = cx.try_global::<crate::perf::ShellIpc>()?.clone();
    let words = vec!["media".to_string(), "volume".to_string(), "set".to_string(), format!("{:.0}", level * PERCENT)];
    run_write(move || (ipc.0)(words))
}

/// Size of an app's icon in the mixer.
const APP_ICON_PX: f32 = 30.0;
/// Volume sliders snap to hundredths.
const VOLUME_STEPS: f32 = 100.0;
/// The media panel's visualizer width and its horizontal padding, so the
/// preview is true to size.
const MEDIA_PANEL_W_PX: f32 = 384.0;
const MEDIA_PANEL_PAD_PX: f32 = 32.0;
/// Height of the visualizer preview.
const VISUALIZER_H_PX: f32 = 40.0;
/// Refresh while the live spectrum tap runs (≈ 30 fps).
const TAP_REFRESH: Duration = Duration::from_millis(33);
/// How often the mixer checks for PipeWire events otherwise.
const EVENT_POLL: Duration = Duration::from_millis(150);
/// Full mixer re-read every this many polls (≈ 6 s) as a safety net.
const SAFETY_REFRESH_TICKS: u32 = 40;
/// The hero's level rail: the OSD's own six-pixel track.
const HERO_LEVEL_H_PX: f32 = DIM_6_PX;
/// The OSD's level gradient runs left to right (CSS angle: 90° points right).
const LEVEL_GRADIENT_DEG: f32 = 90.0;
/// The OSD's speaker seat is lit from its top-leading corner.
const CHIP_GRADIENT_DEG: f32 = 135.0;
/// The hero's speaker seat, and the soft light under it, as the shell's OSD
/// draws them.
const HERO_CHIP_PX: f32 = DIM_44_PX;
const HERO_CHIP_GLOW_BLUR_PX: f32 = SPACE_6_PX;
/// A round icon action's touch target, and the tonal seat drawn inside it
/// (M3's 48 px target around a 36 px control).
const ACTION_TARGET_PX: f32 = M3_TOUCH_TARGET_PX;
const ACTION_SEAT_PX: f32 = DIM_36_PX;
/// A mixer row's app-art seat.
const APP_SEAT_PX: f32 = DIM_40_PX;

/// The accent pair the OSD paints with: the palette's primary and its
/// partner hue (the same pair the shell's pill uses).
fn accent_pair(p: &MandaraPalette) -> (mandara_theme::Color, mandara_theme::Color) {
    (p.primary, mandara_ui::plugins::panel_fx::partner(p.primary))
}

/// The OSD's level rail: a slim rounded track with an OKLab gradient fill.
/// `fraction` is the real level (`0..=1`), so the hero never shows a made-up
/// value; a muted level greys out like the shell's pill.
fn level_bar(fraction: f32, muted: bool, p: &MandaraPalette) -> Div {
    let fraction = fraction.clamp(0.0, 1.0);
    let track = p.on_surface.with_alpha(if p.is_dark { ALPHA_10 } else { ALPHA_8 });
    let (from, to) = if muted { (p.on_surface_variant.with_alpha(ALPHA_40), p.on_surface_variant.with_alpha(ALPHA_28)) } else { accent_pair(p) };
    div().w_full().h(px(HERO_LEVEL_H_PX)).rounded_full().bg(track.hsla()).when(fraction > 0.0, |el| el.child(div().h_full().w(gpui::relative(fraction)).rounded_full().bg(mandara_core::oklab_gradient(LEVEL_GRADIENT_DEG, from, to))))
}

/// A block's title with its glyph seat: the M3E header over a section.
fn section_title(glyph: &'static str, title: impl Into<SharedString>, p: &MandaraPalette) -> Div {
    div().row().items_center().gap(px(SPACE_8_PX)).child(div().flex_none().size(px(DIM_28_PX)).rounded(px(SHAPE_SM_PX)).bg(p.primary_container.hsla()).row().items_center().justify_center().child(icon(glyph, ICON_15_PX, p.primary))).child(group_title(title, p))
}

/// A tonal status pill: a dot, a short label and the tone they share
/// (Material's badge, as the shell's OSD draws its state).
fn status_pill(label: impl Into<SharedString>, tone: mandara_theme::Color) -> AnyElement {
    let label: SharedString = label.into();
    div()
        .h(px(M3_BADGE_H_PX))
        .px(px(SPACE_8_PX))
        .flex_none()
        .rounded_full()
        .bg(tone.with_alpha(ALPHA_15).hsla())
        .text_color(tone.hsla())
        .row()
        .items_center()
        .gap(px(SPACE_6_PX))
        .text_size(px(M3_LABEL_PX))
        .font_weight(FontWeight::MEDIUM)
        .child(div().size(px(DIM_6_PX)).flex_none().rounded_full().bg(tone.hsla()))
        .child(label)
        .into_any_element()
}

/// A quiet empty state inside a grouped surface: a glyph seat and one line.
fn empty_line(glyph: &'static str, title: impl Into<SharedString>, p: &MandaraPalette) -> AnyElement {
    let title: SharedString = title.into();
    div()
        .px(px(GROUP_ROW_PAD_X_PX))
        .py(px(SPACE_16_PX))
        .row()
        .items_center()
        .gap(px(GROUP_ROW_GAP_PX))
        .child(div().size(px(GROUP_TILE_PX)).flex_none().rounded(px(GROUP_TILE_RADIUS_PX)).bg(p.surface_container_high.hsla()).row().items_center().justify_center().child(icon(glyph, ICON_17_PX, p.on_surface_variant)))
        .child(div().text_size(px(TEXT_13_5_PX)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface_variant.hsla()).child(title))
        .into_any_element()
}

/// The page's tonal hero: the current output as the shell's OSD draws it
/// (gradient speaker seat, tabular value and level rail), or the page's
/// loading / error / no-device state in the same voice. Every number is the
/// mixer's own reading.
fn output_hero(mixer: Option<&Result<Mixer, String>>, cfg: &ShellConfig, p: &MandaraPalette) -> AnyElement {
    let loaded = mixer.and_then(|m| m.as_ref().ok());
    let output = loaded.and_then(|m| m.outputs.iter().find(|d| d.is_default).or_else(|| m.outputs.first()));
    let all_muted = loaded.is_some_and(|m| m.all_muted);
    let muted = all_muted || output.is_some_and(|d| d.muted);
    let title: SharedString = match (mixer, output) {
        (None, _) => t("Reading audio devices…").into(),
        (Some(Err(_)), _) => t("The audio server isn't reachable").into(),
        (Some(Ok(_)), None) => t("No output devices").into(),
        (Some(Ok(_)), Some(d)) => cfg.audio.device_label(&d.name, &d.description).to_string().into(),
    };
    let detail: Option<SharedString> = match mixer {
        Some(Err(e)) => Some(tf("PipeWire (pipewire-pulse) or PulseAudio must be running: {error}", &[("error", e)]).into()),
        _ => None,
    };
    let level = output.map(|d| d.volume);
    let percent = output.map(|d| format!("{:.0}%", d.volume * PERCENT));
    let boosted = output.is_some_and(|d| d.volume > 1.0);
    let chip_icon = if muted || level.is_none() {
        "volume-off"
    } else if level.unwrap_or(0.0) < 0.5 {
        "volume-low"
    } else {
        "volume-high"
    };
    let (from, to) = if muted { (p.on_surface_variant.with_alpha(ALPHA_22), p.on_surface_variant.with_alpha(ALPHA_14)) } else { accent_pair(p) };
    let chip_ink = if muted { p.on_surface_variant } else { p.on_primary };
    let wash = mandara_core::oklab_gradient(M3_HERO_GRADIENT_DEG, p.primary_container, p.primary_container.mix(p.tertiary, ALPHA_18));
    div()
        .relative()
        .overflow_hidden()
        .rounded(px(SHAPE_XL_PX))
        .bg(p.primary_container.hsla())
        .child(div().absolute().inset_0().bg(wash))
        .child(
            div()
                .relative()
                .p(px(SPACE_20_PX))
                .row()
                .flex_col()
                .gap(px(SPACE_14_PX))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(SPACE_14_PX))
                        .child(
                            div()
                                .size(px(HERO_CHIP_PX))
                                .flex_none()
                                .rounded_full()
                                .bg(mandara_core::oklab_gradient(CHIP_GRADIENT_DEG, from, to))
                                .when(!muted, |el| el.shadow(vec![mandara_ui::plugins::panel_fx::glow(from.with_alpha(ALPHA_40), HERO_CHIP_GLOW_BLUR_PX, 0.0, 0.0)]))
                                .row()
                                .items_center()
                                .justify_center()
                                .child(icon(chip_icon, ICON_22_PX, chip_ink)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .row()
                                .flex_col()
                                .cross_start()
                                .gap(px(SPACE_3_PX))
                                .child(
                                    div()
                                        .row()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(SPACE_8_PX))
                                        .child(div().text_size(px(M3_EYEBROW_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary.hsla()).child(t("Output device")))
                                        .when(matches!(mixer, Some(Err(_))), |el| el.child(expressive::badge(t("Unavailable"), p.warning_amber.with_alpha(ALPHA_15), p.warning_amber)))
                                        .when(all_muted, |el| el.child(expressive::badge(t("All sound muted"), p.urgent_coral.with_alpha(ALPHA_15), p.urgent_coral)))
                                        .when(!all_muted && output.is_some_and(|d| d.muted), |el| el.child(expressive::badge(t("Muted"), p.urgent_coral.with_alpha(ALPHA_15), p.urgent_coral))),
                                )
                                .child(div().w_full().truncate().text_size(px(TEXT_20_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface.hsla()).child(title)),
                        )
                        .when_some(percent, |el, percent| {
                            el.child(
                                div().flex_none().text_size(px(TEXT_26_PX)).font_weight(FontWeight::SEMIBOLD).font_features(mandara_ui::fonts::tabular_nums()).text_color((if boosted { p.warning_amber } else { p.on_surface }).hsla()).child(mandara_ui::bidi::ltr_isolate(&percent)),
                            )
                        }),
                )
                .when_some(level, |el, level| el.child(level_bar(level, muted, p)))
                .when_some(detail, |el, detail| el.child(div().max_w(px(TEXT_MEASURE_PX)).text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(detail)))),
        )
        .into_any_element()
}

impl StudioView {
    /// Starts the event watcher and the refresh loop (once per visit).
    fn ensure_mixer(cx: &mut Context<Self>) {
        if state(cx).alive.as_ref().is_some_and(|a| a.load(Ordering::Relaxed)) {
            return;
        }
        let alive = Arc::new(AtomicBool::new(true));
        let dirty = Arc::new(AtomicBool::new(true));
        state(cx).alive = Some(alive.clone());
        {
            let (alive, dirty) = (alive.clone(), dirty.clone());
            let alive2 = alive.clone();
            audio::watch_mixer(
                move || alive2.load(Ordering::Relaxed),
                move || {
                    dirty.store(true, Ordering::Relaxed);
                    alive.load(Ordering::Relaxed)
                },
            );
        }
        cx.spawn(async move |this, cx| {
            let mut tick = 0u32;
            loop {
                let fast = this.update(cx, |_, cx| state(cx).tap.as_ref().is_some_and(|t| t.is_active())).unwrap_or(false);
                cx.background_executor().timer(if fast { TAP_REFRESH } else { EVENT_POLL }).await;
                tick = tick.wrapping_add(1);
                let on_page = this.update(cx, |view, _| view.section == Section::Audio && view.query.is_empty()).unwrap_or(false);
                if !on_page {
                    alive.store(false, Ordering::Relaxed);
                    let _ = this.update(cx, |_, cx| {
                        let st = state(cx);
                        st.alive = None;
                        st.tap = None;
                        st.smoothed.clear();
                    });
                    return;
                }
                // Safety net: refresh every few seconds even without events.
                if dirty.swap(false, Ordering::Relaxed) || tick.is_multiple_of(SAFETY_REFRESH_TICKS) {
                    // The player the shell follows, read alongside the mixer
                    // (none when Studio runs without the shell).
                    let media = this.update(cx, |_, cx| crate::perf::query(&["media", "status"], cx)).ok().flatten();
                    let result = cx.background_executor().spawn(async { audio::mixer() }).await;
                    let player = match media {
                        Some(task) => task.await.ok().as_ref().and_then(player_level),
                        None => None,
                    };
                    let _ = this.update(cx, |_, cx| {
                        let st = state(cx);
                        st.mixer = Some(result);
                        st.player = player;
                        st.dragging = None;
                        cx.notify();
                    });
                } else if fast {
                    let _ = this.update(cx, |_, cx| cx.notify());
                }
            }
        })
        .detach();
    }

    pub(super) fn audio_page(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        Self::ensure_mixer(cx);
        let mixer = state(cx).mixer.clone();
        let hero = output_hero(mixer.as_ref(), cfg, p);
        // Everything that needs the audio server: global mute, the per-app
        // mixer, the device pickers and the routing rules.
        let mixer_body: Option<AnyElement> = match mixer {
            None | Some(Err(_)) => None,
            Some(Ok(m)) => {
                let apps = self.streams(&m.streams, p, cx);
                let outputs = self.devices("out", &m.outputs, true, cfg, p, cx);
                let inputs = self.devices("in", &m.inputs, false, cfg, p, cx);
                let routes = self.routes(cfg, &m.outputs, p, cx);
                let mute_all = self.mute_all(m.all_muted, p, cx);
                fn count(n: usize, p: &MandaraPalette) -> AnyElement {
                    expressive::badge(n.to_string(), p.surface_container_high, p.on_surface_variant)
                }
                let devices = super::grid::fit(self.page.column_w, PANEL_GRID).at_most(2).render([
                    grouped::section(section_title("headphones", t("Output device"), p).when(!m.outputs.is_empty(), |el| el.child(count(m.outputs.len(), p))).into_any_element(), outputs),
                    grouped::section(section_title("mic", t("Input device"), p).when(!m.inputs.is_empty(), |el| el.child(count(m.inputs.len(), p))).into_any_element(), inputs),
                ]);
                Some(
                    div()
                        .row()
                        .flex_col()
                        .gap(px(GROUP_SECTION_GAP_PX))
                        .child(mute_all)
                        .child(grouped::section(section_title("grid", t("Apps"), p).when(!m.streams.is_empty(), |el| el.child(count(m.streams.len(), p))).into_any_element(), apps))
                        .child(devices)
                        .child(grouped::section(section_title("sliders", t("Per-app output"), p).when(!cfg.audio.routes.is_empty(), |el| el.child(count(cfg.audio.routes.len(), p))).into_any_element(), routes))
                        .into_any_element(),
                )
            }
        };
        use crate::registry::alert_settings::{PLAYERS, SOUND_EVENTS, SOUNDS, VOLUME};
        let mine = [VOLUME, PLAYERS, SOUNDS, SOUND_EVENTS];
        let preview = self.visualizer_preview(cfg, p, cx);
        let rows = self.rows(registry::in_section(Section::Audio).filter(|s| !mine.contains(&s.group)), cfg, p, cx);
        let volume = self.rows(registry::in_section(Section::Audio).filter(|s| s.group == VOLUME), cfg, p, cx);
        let players = self.rows(registry::in_section(Section::Audio).filter(|s| s.group == PLAYERS), cfg, p, cx);
        let ignore = self.ignore_list("players", mandara_i18n::tk("Never follow these players"), &cfg.media.ignore_players, |c| &mut c.media.ignore_players, p, cx);
        let sounds = self.rows(registry::in_section(Section::Audio).filter(|s| s.group == SOUNDS || s.group == SOUND_EVENTS), cfg, p, cx);
        let previews = self.fold("Listen", super::fold::FoldHead { icon: None, title: t("Listen").into(), preview: t(LISTEN_HELP).to_string(), badge: None, trailing: None, closed: true }, p, cx, |this, cx| this.sound_previews(p, cx));
        div()
            .row()
            .flex_col()
            .gap(px(GROUP_SECTION_GAP_PX))
            .child(hero)
            .children(mixer_body)
            .child(volume)
            .child(preview)
            .child(rows)
            .child(
                div()
                    .row()
                    .flex_col()
                    .gap(px(SPACE_10_PX))
                    .child(section_title("music", t("Media"), p))
                    .child(players)
                    .child(card(p).child(heading(t("Ignored players"), t("Identity or bus name, e.g. firefox or kdeconnect; the media panel and lock screen never follow them."), p)).child(ignore)),
            )
            .child(div().row().flex_col().gap(px(SPACE_10_PX)).child(sounds).child(previews))
            .into_any_element()
    }

    fn devices(&mut self, kind: &'static str, list: &[Device], output: bool, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let mut rows: Vec<AnyElement> = Vec::new();
        if list.is_empty() {
            rows.push(empty_line(if output { "headphones" } else { "mic" }, if output { t("No output devices") } else { t("No input devices") }, p));
        }
        let renaming = state(cx).renaming.clone();
        for (n, d) in list.iter().enumerate() {
            let name = d.name.clone();
            let picked = d.index;
            let active = d.is_default;
            let hidden = cfg.audio.is_hidden(&d.name);
            let label = cfg.audio.device_label(&d.name, &d.description).to_string();
            let device_actions = self.device_actions(kind, n, d, hidden, p, cx);
            // The state of a device is supporting text under its name, so a
            // long list of badges never squeezes the name out of the row.
            let mut meta = div().row().flex_wrap().items_center().gap(px(SPACE_6_PX));
            if active {
                meta = meta.child(expressive::badge(t("Default"), p.primary_container, p.primary));
            }
            if hidden {
                meta = meta.child(expressive::badge(t("Hidden"), p.surface_container_high, p.on_surface_variant));
            }
            if d.muted {
                meta = meta.child(expressive::badge(t("Muted"), p.urgent_coral.with_alpha(ALPHA_15), p.urgent_coral));
            }
            let percent = format!("{:.0}%", d.volume * PERCENT);
            rows.push(
                div()
                    .id(SharedString::from(format!("dev-{kind}-{n}")))
                    .min_h(px(M3_ROW_MIN_H_PX))
                    .px(px(GROUP_ROW_PAD_X_PX))
                    .py(px(GROUP_ROW_PAD_Y_PX))
                    .row()
                    .items_center()
                    .gap(px(GROUP_ROW_GAP_PX))
                    .cursor_pointer()
                    .when(active, |el| el.bg(p.primary.with_alpha(ALPHA_12).hsla()))
                    .when(!active, |el| el.hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_5).hsla())))
                    .child(div().size(px(GROUP_TILE_PX)).flex_none().rounded(px(GROUP_TILE_RADIUS_PX)).bg(if active { p.primary_container.hsla() } else { p.surface_container_high.hsla() }).row().items_center().justify_center().child(icon(
                        if output { "headphones" } else { "mic" },
                        ICON_17_PX,
                        if active { p.primary } else { p.on_surface_variant },
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .row()
                            .flex_col()
                            .cross_start()
                            .gap(px(SPACE_3_PX))
                            .when(hidden && !active, |el| el.opacity(ALPHA_60))
                            .child(div().w_full().truncate().font_weight(if active { FontWeight::MEDIUM } else { FontWeight::NORMAL }).child(label))
                            .child(meta),
                    )
                    .child(div().w(px(DIM_48_PX)).flex_none().text_end().text_size(px(TEXT_12_PX)).font_features(mandara_ui::fonts::tabular_nums()).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::ltr_isolate(&percent)))
                    .child(device_actions)
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        if active {
                            return;
                        }
                        let name = name.clone();
                        run(move || if output { audio::set_default_output(&name) } else { audio::set_default_input(&name) });
                        // Optimistic: mark it default right away.
                        if let Some(Ok(m)) = state(cx).mixer.as_mut() {
                            for d in if output { &mut m.outputs } else { &mut m.inputs } {
                                d.is_default = d.index == picked;
                            }
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            if renaming.as_deref() == Some(d.name.as_str()) {
                let key = d.name.clone();
                let field = self.list_field(
                    format!("rename-{key}"),
                    cfg.audio.device_labels.get(&key).map(String::as_str).unwrap_or_default(),
                    t("Your name for this device (empty: its own name)"),
                    std::rc::Rc::new(move |c: &mut ShellConfig, v: String| {
                        let v = v.trim().to_string();
                        if v.is_empty() {
                            c.audio.device_labels.remove(&key);
                        } else {
                            c.audio.device_labels.insert(key.clone(), v);
                        }
                    }),
                    cx,
                );
                rows.push(div().px(px(GROUP_ROW_PAD_X_PX)).pb(px(SPACE_12_PX)).child(field).into_any_element());
            }
        }
        grouped::group(rows, true, p).into_any_element()
    }

    /// Rename / hide buttons on a device row: a 48 px touch target around a
    /// 36 px round seat.
    fn device_actions(&mut self, kind: &'static str, n: usize, d: &Device, hidden: bool, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let small = |id: String, glyph: &'static str, tip: &'static str, p: &MandaraPalette| {
            div()
                .id(SharedString::from(id))
                .size(px(ACTION_TARGET_PX))
                .flex_none()
                .row()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(div().size(px(ACTION_SEAT_PX)).rounded_full().row().items_center().justify_center().hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_8).hsla())).child(icon(glyph, ICON_15_PX, p.on_surface_variant)))
                .tooltip(super::compositor_page::tip(t(tip), p))
        };
        let (rename_name, hide_name) = (d.name.clone(), d.name.clone());
        div()
            .row()
            .flex_none()
            .items_center()
            .child(small(format!("dev-{kind}-{n}-rename"), "note", mandara_i18n::tk("Rename"), p).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.list_fields.clear();
                let st = state(cx);
                st.renaming = if st.renaming.as_deref() == Some(rename_name.as_str()) { None } else { Some(rename_name.clone()) };
                cx.notify();
            })))
            .child(small(format!("dev-{kind}-{n}-hide"), if hidden { "plus" } else { "minus" }, if hidden { mandara_i18n::tk("Show again") } else { mandara_i18n::tk("Hide from lists and switching") }, p).on_click(move |_: &ClickEvent, _, cx| {
                cx.stop_propagation();
                let name = hide_name.clone();
                mandara_ui::update_config(cx, move |c| {
                    if c.audio.is_hidden(&name) {
                        c.audio.hidden_devices.retain(|h| *h != name);
                    } else {
                        c.audio.hidden_devices.push(name);
                    }
                });
            }))
            .into_any_element()
    }

    /// `[[audio.routes]]`: send an app's new streams to a chosen output.
    fn routes(&mut self, cfg: &ShellConfig, outputs: &[Device], p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let mut list = div().row().flex_col().gap(px(SPACE_8_PX));
        for (i, route) in cfg.audio.routes.iter().enumerate() {
            let app = self.list_field(
                format!("route-{i}-app"),
                &route.app,
                t("App, binary or role (music, phone, game…)"),
                std::rc::Rc::new(move |c: &mut ShellConfig, v: String| {
                    if let Some(r) = c.audio.routes.get_mut(i) {
                        r.app = v.trim().to_string();
                    }
                }),
                cx,
            );
            let mut picks = div().row().flex_wrap().gap(px(SPACE_6_PX));
            for (n, o) in outputs.iter().filter(|o| !cfg.audio.is_hidden(&o.name) || o.name == route.output).enumerate() {
                let name = o.name.clone();
                picks = picks.child(super::compositor_page::chip(SharedString::from(format!("route-{i}-o{n}")), cfg.audio.device_label(&o.name, &o.description).to_string(), route.output == o.name, p).on_click(move |_: &ClickEvent, _, cx| {
                    let name = name.clone();
                    mandara_ui::update_config(cx, move |c| {
                        if let Some(r) = c.audio.routes.get_mut(i) {
                            r.output = name;
                        }
                    });
                }));
            }
            let delete = div()
                .id(SharedString::from(format!("route-{i}-del")))
                .size(px(ACTION_TARGET_PX))
                .flex_none()
                .row()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(div().size(px(ACTION_SEAT_PX)).rounded_full().row().items_center().justify_center().hover(|s| s.bg(p.urgent_coral.with_alpha(ALPHA_14).hsla())).child(icon("trash", ICON_15_PX, p.on_surface_variant)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.list_fields.clear();
                    mandara_ui::update_config(cx, |c| {
                        if i < c.audio.routes.len() {
                            c.audio.routes.remove(i);
                        }
                    });
                }));
            list = list
                .child(div().p(px(SPACE_12_PX)).rounded(px(SHAPE_LG_PX)).bg(p.surface_container_high.hsla()).row().flex_col().gap(px(SPACE_10_PX)).child(div().row().items_center().gap(px(SPACE_8_PX)).child(div().flex_1().min_w(px(0.0)).child(app)).child(delete)).child(picks));
        }
        let add = super::compositor_page::button("route-add", "plus", t("Add app"), false, p).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.list_fields.clear();
            mandara_ui::update_config(cx, |c| c.audio.routes.push(mandara_config::alerts::AudioRoute::default()));
        }));
        card(p).child(heading(t("Send apps to their own output"), t("New sound from a matching app goes to the chosen device, e.g. calls to a headset and music to the speakers."), p)).child(list).child(div().row().child(add)).into_any_element()
    }

    /// Global mute ("Mute all sound"): state + switch. The shell owns it
    /// (`audio mute-all`), so the switch goes over IPC.
    fn mute_all(&mut self, on: bool, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let tint = if on { p.urgent_coral } else { p.on_surface_variant };
        let row = div()
            .id("audio-mute-all")
            .min_h(px(M3_ROW_MIN_H_PX))
            .px(px(GROUP_ROW_PAD_X_PX))
            .py(px(GROUP_ROW_PAD_Y_PX))
            .row()
            .items_center()
            .gap(px(SPACE_14_PX))
            .cursor_pointer()
            .hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_5).hsla()))
            .child(div().size(px(DIM_40_PX)).flex_none().rounded(px(SHAPE_SM_PX)).bg(tint.with_alpha(ALPHA_16).hsla()).row().items_center().justify_center().child(icon(if on { "volume-off" } else { "volume-high" }, ICON_17_PX, tint)))
            .child(div().flex_1().min_w(px(0.0)).child(heading(
                t("Mute all sound"),
                t("Silences every output (speakers, HDMI and virtual devices such as EasyEffects) and every app at once. Switching it off restores your own mutes. Also: middle-click the bar's sound icon, or `mandara msg audio mute-all toggle`."),
                p,
            )))
            .when(on, |el| el.child(expressive::badge(t("All sound muted"), p.urgent_coral.with_alpha(ALPHA_15), p.urgent_coral)))
            .child(div().h(px(M3_TOUCH_TARGET_PX)).flex_none().row().items_center().child(super::form::switch(on, p)))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                if let Some(ipc) = cx.try_global::<crate::perf::ShellIpc>().cloned() {
                    let words = ["audio", "mute-all", if on { "off" } else { "on" }].map(String::from).to_vec();
                    std::thread::spawn(move || {
                        if let Err(err) = (ipc.0)(words) {
                            tracing::warn!("audio mute-all: {err}");
                        }
                    });
                }
                // Optimistic until the next mixer read.
                if let Some(Ok(m)) = state(cx).mixer.as_mut() {
                    m.all_muted = !on;
                }
                cx.notify();
            }));
        grouped::group(vec![row.into_any_element()], true, p).into_any_element()
    }

    /// Preview buttons for each shell sound (plays even while sounds are off).
    fn sound_previews(&mut self, p: &MandaraPalette, _cx: &mut Context<Self>) -> AnyElement {
        use mandara_services::sounds::SoundEvent;
        let mut row = div().row().flex_wrap().gap(px(SPACE_6_PX));
        for (n, e) in SoundEvent::CONFIGURABLE.iter().enumerate() {
            let key = e.key().to_string();
            row = row.child(super::compositor_page::chip(SharedString::from(format!("sound-try-{n}")), t(e.label()), false, p).child(icon("play", ICON_12_PX, p.primary)).on_click(move |_: &ClickEvent, _, cx| {
                if let Some(ipc) = cx.try_global::<crate::perf::ShellIpc>().cloned() {
                    let words = vec!["sounds".to_string(), "preview".to_string(), key.clone()];
                    std::thread::spawn(move || {
                        if let Err(err) = (ipc.0)(words) {
                            tracing::warn!("sound preview: {err}");
                        }
                    });
                }
            }));
        }
        div().row().flex_col().gap(px(SPACE_12_PX)).p(px(SPACE_12_PX)).child(div().text_size(px(TEXT_12_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(t(LISTEN_HELP)))).child(row).into_any_element()
    }

    fn streams(&mut self, list: &[Stream], p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        if list.is_empty() {
            return grouped::group(vec![grouped::empty(t("No apps are playing sound"), t("Apps appear here with their own volume while they play."), p)], true, p).into_any_element();
        }
        let stacked = self.stack_rows;
        let (dragging, player) = {
            let st = state(cx);
            (st.dragging, st.player.clone())
        };
        // "Allow above 100 %" sets the slider's top, as in the shell.
        let limit = mandara_ui::state::config(cx).read(cx).get().audio.volume_limit();
        let mut rows: Vec<AnyElement> = Vec::new();
        for s in list {
            let index = s.index;
            // The followed player's stream sets the player's own volume
            // (which lasts across play and pause); every other one its own.
            let (slider, volume) = match player_volume(s, player.as_ref()) {
                Some(level) => {
                    // Its own id: a player's level and a stream's are
                    // different scales and never share a held value.
                    let id = gpui::ElementId::from(SharedString::from(format!("stream-pvol-{index}")));
                    let shown = mandara_ui::slider_model::held(&id).map_or(level, |f| snap_volume(f, PLAYER_LIMIT));
                    let slider = mandara_ui::kit::slider(id, (level / PLAYER_LIMIT).min(1.0), p, |f, _, cx| set_player_volume(snap_volume(f, PLAYER_LIMIT), cx));
                    (slider.into_any_element(), shown)
                }
                None => {
                    let volume = dragging.filter(|(i, _)| *i == index).map(|(_, v)| v).unwrap_or(s.volume);
                    let slider = mandara_ui::kit::slider(SharedString::from(format!("stream-{index}")), (volume / limit).min(1.0), p, move |f, _, cx| {
                        let v = snap_volume(f, limit);
                        state(cx).dragging = Some((index, v));
                        run_write(move || audio::set_stream_volume(index, v))
                    });
                    (slider.into_any_element(), volume)
                }
            };
            // The stream's own icon name, else its app id / binary / name as
            // a window app id would be resolved; a monogram otherwise.
            let candidates: Vec<String> = [s.app_id.clone(), s.binary.clone(), Some(s.app.clone()), Some(s.app.to_lowercase())].into_iter().flatten().filter(|k| !k.is_empty()).collect();
            let found = s.icon.as_deref().and_then(|name| mandara_ui::icon_theme::resolve(name, None, false)).or_else(|| candidates.iter().find_map(|k| mandara_ui::apps::icon_for_app_id(k, false)));
            let art = match found {
                Some(found) if found.symbolic => gpui::svg().external_path(found.path.to_string_lossy().to_string()).size(px(DIM_30_PX)).flex_none().text_color(p.on_surface.hsla()).into_any_element(),
                Some(found) => div().size(px(DIM_30_PX)).flex_none().child(gpui::img(found.path).size_full().object_fit(gpui::ObjectFit::Contain)).into_any_element(),
                None => mandara_ui::plugins::workspaces::app_icon(candidates.first().map(String::as_str).unwrap_or("audio"), APP_ICON_PX, p.on_surface, false, p),
            };
            let art = div().size(px(APP_SEAT_PX)).flex_none().rounded(px(SHAPE_SM_PX)).bg(p.surface_container_high.hsla()).row().items_center().justify_center().child(art);
            let muted = s.muted;
            let name_col = div()
                .min_w(px(0.0))
                .row()
                .flex_col()
                .when(stacked, |el| el.flex_1())
                .when(!stacked, |el| el.w(gpui::relative(MIXER_NAME_SHARE)).max_w(px(MIXER_NAME_MAX_W_PX)).flex_none())
                .child(div().font_weight(FontWeight::MEDIUM).overflow_hidden().text_ellipsis().whitespace_nowrap().child(s.app.clone()))
                .when(!s.media.is_empty() || s.corked, |el| el.child(div().text_size(px(TEXT_11_5_PX)).text_color(p.on_surface_variant.hsla()).overflow_hidden().text_ellipsis().whitespace_nowrap().child(if s.corked { t("Paused").to_string() } else { s.media.clone() })));
            let percent = div()
                .h(px(M3_BADGE_H_PX))
                .min_w(px(DIM_46_PX))
                .px(px(SPACE_6_PX))
                .flex_none()
                .rounded_full()
                .bg(p.surface_container_high.hsla())
                .row()
                .items_center()
                .justify_center()
                .text_size(px(M3_LABEL_PX))
                .font_weight(FontWeight::MEDIUM)
                .font_features(mandara_ui::fonts::tabular_nums())
                .text_color(if volume > 1.0 { p.warning_amber.hsla() } else { p.on_surface_variant.hsla() })
                .child(mandara_ui::bidi::ltr_isolate(&format!("{:.0}%", volume * PERCENT)));
            let mute = div()
                .id(("stream-mute", index as usize))
                .size(px(ACTION_TARGET_PX))
                .flex_none()
                .row()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(div().size(px(ACTION_SEAT_PX)).rounded_full().row().items_center().justify_center().bg(if muted { p.urgent_coral.with_alpha(ALPHA_16).hsla() } else { p.surface_container_high.hsla() }).hover(|st| st.opacity(ALPHA_85)).child(icon(
                    if muted { "volume-mute" } else { "volume-high" },
                    ICON_15_PX,
                    if muted { p.urgent_coral } else { p.on_surface_variant },
                )))
                .tooltip(super::compositor_page::tip(if muted { t("Unmute") } else { t("Mute") }, p))
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    run(move || audio::set_stream_mute(index, !muted));
                    if let Some(Ok(m)) = state(cx).mixer.as_mut()
                        && let Some(s) = m.streams.iter_mut().find(|s| s.index == index)
                    {
                        s.muted = !muted;
                    }
                    cx.notify();
                }));
            let row = if stacked {
                div()
                    .id(SharedString::from(format!("stream-row-{index}")))
                    .min_h(px(M3_ROW_MIN_H_PX))
                    .px(px(GROUP_ROW_PAD_X_PX))
                    .py(px(GROUP_ROW_PAD_Y_PX))
                    .rounded(px(SHAPE_LG_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_8_PX))
                    .when(s.corked, |el| el.opacity(ALPHA_60))
                    .hover(|el| el.bg(p.on_surface.with_alpha(ALPHA_5).hsla()))
                    .child(div().row().items_center().gap(px(SPACE_10_PX)).child(art).child(name_col).child(percent).child(mute))
                    .child(slider)
            } else {
                div()
                    .id(SharedString::from(format!("stream-row-{index}")))
                    .min_h(px(M3_ROW_MIN_H_PX))
                    .px(px(GROUP_ROW_PAD_X_PX))
                    .py(px(GROUP_ROW_PAD_Y_PX))
                    .rounded(px(SHAPE_LG_PX))
                    .row()
                    .items_center()
                    .gap(px(SPACE_12_PX))
                    .when(s.corked, |el| el.opacity(ALPHA_60))
                    .hover(|el| el.bg(p.on_surface.with_alpha(ALPHA_5).hsla()))
                    .child(art)
                    .child(name_col)
                    .child(div().flex_1().min_w(px(0.0)).child(slider))
                    .child(percent)
                    .child(mute)
            };
            rows.push(row.into_any_element());
        }
        grouped::group(rows, true, p).into_any_element()
    }

    fn visualizer_preview(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let settings = visualizer::Settings::from_config(cfg);
        // The states the stage can be in: the media panel switched off, no
        // sound server, the first read still running, silence, or live audio.
        let media_off = cfg.plugins.disabled.iter().any(|id| id.as_str() == "media") || cfg.plugins.is_removed("media");
        let server_down = state(cx).mixer.as_ref().is_some_and(|m| m.is_err());
        let loading = state(cx).mixer.is_none();
        let st = state(cx);
        if st.tap.is_none() {
            st.tap = mandara_services::spectrum::subscribe();
        }
        let live = st.tap.as_ref().filter(|t| t.is_active()).map(|t| t.bands());
        let levels = match live {
            Some(bands) => {
                let next = visualizer::resample(&bands, settings.bars);
                visualizer::smooth(&mut st.smoothed, &next, settings.smoothing);
                st.smoothed.clone()
            }
            None => {
                st.smoothed.clear();
                // Silence draws the visualizer's own resting baseline, never
                // a made-up spectrum.
                Vec::new()
            }
        };
        // The shell OSD's accent pair: the bars run primary → its partner
        // hue through the visualizer's own OKLab tinting.
        let (from, to) = accent_pair(p);
        let (label, tone) = if media_off {
            (t("Off"), p.on_surface_variant)
        } else if live.is_some() {
            (t("Live"), p.success_emerald)
        } else if server_down {
            (t("Unavailable"), p.warning_amber)
        } else if loading {
            (t("Loading…"), p.on_surface_variant)
        } else {
            (t("Nothing playing"), p.on_surface_variant)
        };
        // What the stage says under its baseline, when the pill alone is
        // not the whole story.
        let note: Option<(&'static str, &'static str)> = if media_off {
            Some(("music", t("Media")))
        } else if server_down && live.is_none() {
            Some(("volume-off", t("No sound server (PulseAudio / PipeWire) found")))
        } else {
            None
        };
        let draw = div().w_full().max_w(px(MEDIA_PANEL_W_PX + MEDIA_PANEL_PAD_PX)).mx_auto().when(media_off, |el| el.opacity(ALPHA_60)).child(visualizer::draw(&settings, &levels, None, from, to, p, VISUALIZER_H_PX));
        div()
            .rounded(px(SHAPE_XL_PX))
            .bg(p.surface_container_low.hsla())
            .p(px(SPACE_16_PX))
            .row()
            .flex_col()
            .gap(px(SPACE_14_PX))
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_12_PX))
                    .child(div().size(px(DIM_44_PX)).flex_none().rounded(px(SHAPE_LG_PX)).bg(p.primary_container.hsla()).row().items_center().justify_center().child(icon("music", ICON_22_PX, p.primary)))
                    .child(div().flex_1().min_w(px(0.0)).text_size(px(M3_EYEBROW_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary.hsla()).child(t("Visualizer preview")))
                    .child(status_pill(label, tone)),
            )
            .child(
                // The media panel's width, so the preview is true to size,
                // centred on a dim "screen" with room to breathe.
                div()
                    .w_full()
                    .rounded(px(SHAPE_LG_PX))
                    .bg(p.surface_dim.hsla())
                    .p(px(SPACE_20_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_12_PX))
                    .child(draw)
                    .when_some(note, |el, (glyph, note)| el.child(div().row().items_center().justify_center().gap(px(SPACE_8_PX)).text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).child(icon(glyph, ICON_14_PX, p.on_surface_variant)).child(note))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A player that keeps its own volume (Rufin) puts it back on its
    /// stream at every play or pause, undoing what the mixer had set on the
    /// stream: in Studio too, its row shows and sets the player's own
    /// level, paused or playing, while every other app keeps its stream.
    #[test]
    fn the_followed_players_stream_sets_the_players_own_volume() {
        let stream = |index: u32, app: &str, app_id: Option<&str>, corked: bool| Stream { index, app: app.into(), app_id: app_id.map(Into::into), volume: 0.51, corked, ..Default::default() };
        let (effects, firefox, rufin) = (stream(1, "Easy Effects", Some("com.github.wwmm.easyeffects"), false), stream(2, "Firefox", None, false), stream(3, "Rufin", None, true));
        let status = serde_json::json!({ "player": "Rufin", "status": "paused", "volume": 0.25 });
        let level = player_level(&status);
        assert_eq!(level, Some(PlayerLevel { identity: "rufin".into(), volume: 0.25 }));
        assert_eq!(player_volume(&rufin, level.as_ref()), Some(0.25), "paused too: the row shows the player's 25 %, not the stream's 51 %");
        assert_eq!(player_volume(&firefox, level.as_ref()), None, "other apps keep their stream volume");
        let by_id = Stream { app_id: Some("io.github.rufin".into()), app: "audio-out".into(), ..rufin.clone() };
        assert_eq!(player_volume(&by_id, level.as_ref()), Some(0.25), "matched by app id too");
        let effects_status = serde_json::json!({ "player": "Easy Effects", "volume": 1.0 });
        assert_eq!(player_volume(&effects, player_level(&effects_status).as_ref()), None, "never an effects processor's row");
        // The shell reports `volume` only when the player lets you change it.
        assert_eq!(player_level(&serde_json::json!({ "player": "Rufin", "volume": null })), None);
        assert_eq!(player_level(&serde_json::json!({ "player": "", "volume": 0.5 })), None);
        assert_eq!(player_level(&serde_json::Value::Null), None, "nothing playing, or no shell");
        assert_eq!(player_volume(&rufin, None), None);
        assert_eq!(snap_volume(0.254, PLAYER_LIMIT), 0.25);
        assert_eq!(snap_volume(2.0, PLAYER_LIMIT), PLAYER_LIMIT, "never past the player's full level");
    }
}
