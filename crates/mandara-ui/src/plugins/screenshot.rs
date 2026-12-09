//! Screenshot utility: camera button in the bar (right-click = instant
//! region capture); panel with region / window / screen capture, a timer,
//! and copy / save toggles.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, size,
};
use mandara_core::ToGpui;
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_theme::{Color, MandaraPalette};

use super::fn_view_observing;
use super::panel_fx::{CHIP_H_PX, SMALL_ICON_PX, WASH_FAINT, WASH_SOFT, readable, rim, switch, wash};
use crate::bidi::{Bidi as _, dir_icon, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{alpha, metrics, reveal, text, tokens};
use crate::recorder::Source;
use crate::state::{config, shell, update_config};

mod record;

pub const ID: &str = "screenshot";

/// Capture-timer choices the timer tile cycles through, in seconds.
const DELAY_STEPS_S: [u64; 3] = [3, 5, 10];
/// Longest `--delay` a command may ask for, in seconds.
const MAX_DELAY_S: u64 = 60;
/// After the panel is dropped, the compositor needs a frame or two before
/// a capture no longer shows it.
const PANEL_GONE: std::time::Duration = std::time::Duration::from_millis(120);
const PANEL_W_PX: f32 = 400.0;

// ── Panel layout (Material 3 Expressive) ─────────────────────────────────
//
// Tonal cards with generous radii and no dividers: the header's glyph seat in
// the one strong tone, the four capture modes as one card (the region capture
// filled as the primary action) and the options as calm rows. Every control
// keeps its element id and click handler.

/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// The header: its height, glyph seat and the gap to the titles.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::MD;
/// Outer cards: their Material Expressive radius, padding, the gap between
/// their rows, and the radius of a block nested inside one.
const CARD_RADIUS: f32 = 20.0;
const CARD_PAD: f32 = tokens::MD;
const GROUP_GAP: f32 = tokens::SM;
const INNER_RADIUS: f32 = 14.0;
/// A seat's glyph as a share of the seat's side.
const SEAT_GLYPH_SHARE: f32 = 0.5;
/// A capture-mode card: its height, glyph seat and the seat's glyph.
const MODE_H: f32 = 56.0;
const MODE_SEAT: f32 = 34.0;
/// An option row: its height, glyph seat, and the padding of their card.
const OPTION_H: f32 = 48.0;
const OPTION_SEAT: f32 = 34.0;
const OPTIONS_PAD: f32 = tokens::XS;
/// The capture card and the options card.
const HERO_H: f32 = CARD_PAD * 2.0 + MODE_H * 2.0 + GROUP_GAP;
const OPTIONS_H: f32 = OPTIONS_PAD * 2.0 + OPTION_H * 3.0 + metrics::NUDGE * 2.0;
/// The screenshot part of the panel: padding, then each block with the gap
/// after it (the recording section adds its own height).
const PANEL_BASE_H_PX: f32 = PAD * 2.0 + (HEADER_H + GAP) + (HERO_H + GAP) + (OPTIONS_H + GAP);

/// The next timer step after `delay` (off after the longest).
fn next_delay(delay: u64) -> u64 {
    DELAY_STEPS_S.iter().copied().find(|d| *d > delay).unwrap_or(0)
}

/// The screenshot folder as shown in the panel (`~` for home).
fn dir_label(cx: &App) -> gpui::SharedString {
    let setting = mandara_config::workflow::ScreenshotSettings::from_plugins(&config(cx).read(cx).get().plugins).directory;
    let dir = mandara_services::screenshot::output_dir(&setting);
    let home = dirs::home_dir().unwrap_or_default();
    match dir.strip_prefix(&home) {
        Ok(rest) => format!("~/{}", rest.display()).into(),
        Err(_) => dir.display().to_string().into(),
    }
}

#[derive(Copy, Clone)]
struct Options {
    copy: bool,
    save: bool,
    delay: u64,
}

fn options(cx: &App) -> Options {
    let cfg = config(cx).read(cx).get();
    Options {
        copy: cfg.plugins.setting(ID, "copy", true),
        save: cfg.plugins.setting(ID, "save", true),
        delay: cfg.plugins.setting(ID, "delay", 0u64),
    }
}

fn set_option(cx: &mut App, key: &'static str, value: toml::Value) {
    update_config(cx, |c| {
        let table = c.plugins.settings.entry(ID.to_string()).or_default();
        // Copy and save can't both be off (a capture would do nothing).
        if value == toml::Value::Boolean(false) {
            let other = if key == "copy" { "save" } else if key == "save" { "copy" } else { "" };
            if !other.is_empty() {
                table.insert(other.to_string(), toml::Value::Boolean(true));
            }
        }
        table.insert(key.to_string(), value);
    });
}

/// [`start_delayed`] with the panel timer, from the panel's own buttons: its
/// UI goes first, so it never sits in the capture.
pub(crate) fn start(mode: &str, cx: &mut App) -> Result<Option<async_channel::Receiver<Result<String, String>>>, String> {
    let panel_was_open = shell(cx).update(cx, |s, cx| s.close_panel_now(cx));
    start_delayed(mode, None, panel_was_open, cx)
}

/// `--delay [N]` / `--delay=N` in a command's words: `None` without the
/// flag, the countdown setting when no number follows.
fn parse_delay(words: &[String], countdown: u64) -> Result<Option<u64>, String> {
    let mut delay = None;
    let mut it = words.iter().peekable();
    while let Some(w) = it.next() {
        let value = if w == "--delay" {
            match it.peek() {
                Some(n) if n.parse::<f64>().is_ok() => it.next().cloned(),
                _ => None,
            }
        } else if let Some(v) = w.strip_prefix("--delay=") {
            Some(v.to_string())
        } else {
            return Err(format!("unexpected argument {w:?} (expected --delay [seconds])"));
        };
        let secs = match value {
            Some(v) => v.parse::<f64>().map_err(|_| format!("--delay: {v:?} is not a number of seconds"))?.round().max(0.0) as u64,
            None => countdown,
        };
        delay = Some(secs.min(MAX_DELAY_S));
    }
    Ok(delay)
}

/// Starts a capture: `region` opens the snipping overlay; `window` /
/// `screen` capture immediately (natively, no external tools). `delay`
/// overrides the panel timer; a delayed capture shows a countdown (Esc
/// cancels) and nothing of it is in the frame. `panel_was_open`: the panel
/// just went and the bar needs a frame to repaint without it.
pub(crate) fn start_delayed(mode: &str, delay: Option<u64>, panel_was_open: bool, cx: &mut App) -> Result<Option<async_channel::Receiver<Result<String, String>>>, String> {
    if !matches!(mode, "region" | "pick-window" | "window" | "screen" | "all") {
        return Err(format!("unknown mode {mode:?}"));
    }
    // The timer waits before capturing (the panel has already closed).
    let delay = delay.unwrap_or(options(cx).delay);
    if delay == 0 && panel_was_open {
        // Give the bar a frame or two to repaint without it first.
        let (tx, rx) = async_channel::bounded(1);
        let mode = mode.to_string();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(PANEL_GONE).await;
            let result = match cx.update(|cx| start_delayed(&mode, Some(0), false, cx)) {
                Ok(Some(pending)) => pending.recv().await.unwrap_or_else(|_| Err("capture was cancelled".into())),
                Ok(None) => Ok("snipping tool opened".into()),
                Err(err) => Err(err),
            };
            let _ = tx.send(result).await;
        })
        .detach();
        return Ok(Some(rx));
    }
    if delay > 0 {
        let (tx, rx) = async_channel::bounded(1);
        let edit_after = mandara_config::workflow::ScreenshotSettings::from_plugins(&config(cx).read(cx).get().plugins).edit_after;
        let snip = |mode, preselect, cx: &mut App| crate::snip::begin(mode, false, preselect, delay, None, Some(tx.clone()), cx);
        match mode {
            "region" => snip(crate::snip::SnipMode::Region, crate::snip::Preselect::None, cx),
            "pick-window" => snip(crate::snip::SnipMode::Window, crate::snip::Preselect::None, cx),
            "window" | "screen" if edit_after => snip(crate::snip::SnipMode::Region, if mode == "window" { crate::snip::Preselect::FocusedWindow } else { crate::snip::Preselect::Full }, cx),
            _ => {
                // A direct capture once the countdown is over (Esc answers
                // "capture cancelled" instead).
                let mode = mode.to_string();
                let cancel = tx.clone();
                let job: crate::snip::Job = Box::new(move |cx| {
                    if let Some(pending) = capture(&mode, cx) {
                        cx.spawn(async move |_| {
                            let result = pending.recv().await.unwrap_or_else(|_| Err("capture was cancelled".into()));
                            let _ = tx.send(result).await;
                        })
                        .detach();
                    }
                });
                crate::snip::begin(crate::snip::SnipMode::Screen, false, crate::snip::Preselect::None, delay, Some(job), Some(cancel), cx);
            }
        }
        return Ok(Some(rx));
    }
    Ok(capture(mode, cx))
}

/// Performs a capture now. Immediate captures report through a
/// notification too, so bar clicks get feedback (commands get the result).
fn capture(mode: &str, cx: &mut App) -> Option<async_channel::Receiver<Result<String, String>>> {
    match mode {
        "region" => {
            crate::snip::open(crate::snip::SnipMode::Region, cx);
            None
        }
        "pick-window" => {
            crate::snip::open(crate::snip::SnipMode::Window, cx);
            None
        }
        // "Edit after capture": open the editor with the window / screen selected.
        "window" | "screen" if mandara_config::workflow::ScreenshotSettings::from_plugins(&config(cx).read(cx).get().plugins).edit_after => {
            crate::snip::open_editor(if mode == "window" { crate::snip::Preselect::FocusedWindow } else { crate::snip::Preselect::Full }, cx);
            None
        }
        _ => {
            let target = match mode { "all" => crate::snip::CaptureTarget::All, "window" => crate::snip::CaptureTarget::Window, _ => crate::snip::CaptureTarget::Screen };
            let rx = crate::snip::capture_target(target, cx);
            // Fan the result out to a notification and to the caller.
            let (tx, out) = async_channel::bounded(1);
            cx.spawn(async move |cx| {
                let result = rx.recv().await.unwrap_or_else(|_| Err("capture thread ended".into()));
                cx.update(|cx| crate::snip::report(result.clone(), cx));
                let _ = tx.send(result).await;
            })
            .detach();
            Some(out)
        }
    }
}

// ── Panel pieces ─────────────────────────────────────────────────────────

/// A glyph on its tonal seat: a rounded square in `fill`, the glyph in `ink`
/// at [`SEAT_GLYPH_SHARE`] of its side.
fn seat(icon_name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

/// A tonal card: the shared card designs (corners, elevation, grain) over a
/// flat palette fill, without [`super::panel_fx::glass_card`]'s sheen.
fn tonal_card(fill: Color, palette: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(palette), palette)
}

/// The panel's header: a glyph seat in the strong tone, the title and where
/// captures are saved.
fn panel_header(dir: &str, palette: &MandaraPalette) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("camera", HEADER_SEAT, palette.primary_container, readable(palette.primary, palette)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .text_start()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(palette.on_surface.hsla()).child(mandara_i18n::t("Screenshot")))
                .child(
                    div()
                        .text_size(px(text::BODY_S))
                        .text_color(palette.on_surface_variant.hsla())
                        .whitespace_nowrap()
                        .truncate()
                        .child(ltr_isolate(dir)),
                ),
        )
}

/// One capture mode: a tonal card with a glyph seat, its name and what it
/// captures. The region capture takes the panel's one filled tone, so the
/// main action is the moment; the others stay quiet tonal chips.
fn mode_card(id: &'static str, icon_name: &'static str, label: &'static str, detail: Option<&'static str>, primary: bool, palette: &MandaraPalette, on_click: impl Fn(&mut Window, &mut App) + 'static) -> impl IntoElement {
    let (fill, ink) = if primary { (palette.primary, palette.on_primary) } else { (palette.surface_container_high, palette.on_surface) };
    let hover = fill.mix(ink, alpha::HOVER_FILLED);
    let (seat_fill, seat_ink) = if primary { (ink.with_alpha(alpha::SELECTED), ink) } else { (wash(WASH_SOFT, palette), palette.on_surface_variant) };
    // The main action sets its name one step larger than the quiet modes.
    let (label_px, detail_px) = if primary { (text::BODY, text::BODY_S) } else { (text::BODY_S, text::CAPTION) };
    let mut column = div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .child(div().text_size(px(label_px)).font_weight(FontWeight::SEMIBOLD).text_color(ink.hsla()).truncate().child(label));
    if let Some(detail) = detail {
        let detail_ink = if primary { ink.with_alpha(alpha::SECONDARY_TEXT) } else { palette.on_surface_variant };
        column = column.child(div().text_size(px(detail_px)).text_color(detail_ink.hsla()).truncate().child(detail));
    }
    div()
        .id(id)
        .flex_1()
        .min_w(px(0.0))
        .h(px(MODE_H))
        .px(px(tokens::MD))
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .bg(fill.hsla())
        .hover(move |s| s.bg(hover.hsla()))
        .cursor_pointer()
        .row()
        .items_center()
        .gap(px(tokens::SM + metrics::NUDGE))
        .child(seat(icon_name, MODE_SEAT, seat_fill, seat_ink))
        .child(column)
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// The capture modes, grouped in one card: region and window above, screen
/// and all displays below.
fn capture_group(palette: &MandaraPalette) -> Div {
    tonal_card(palette.surface_container_low, palette)
        .p(px(CARD_PAD))
        .flex()
        .flex_col()
        .gap(px(GROUP_GAP))
        .child(
            div()
                .row()
                .gap(px(GROUP_GAP))
                .child(mode_card("shot-region", "crop", mandara_i18n::t("Region"), Some(mandara_i18n::t("Select area")), true, palette, |_, cx| {
                    let _ = start("region", cx);
                }))
                .child(mode_card("shot-window", "window", mandara_i18n::t("Window"), Some(mandara_i18n::t("Pick a window")), false, palette, |_, cx| {
                    let _ = start("pick-window", cx);
                })),
        )
        .child(
            div()
                .row()
                .gap(px(GROUP_GAP))
                .child(mode_card("shot-screen", "monitor", mandara_i18n::t("Screen"), Some(mandara_i18n::t("Whole output")), false, palette, |_, cx| {
                    let _ = start("screen", cx);
                }))
                .child(mode_card("shot-all", "layers", mandara_i18n::t("All displays"), None, false, palette, |_, cx| {
                    let _ = start("all", cx);
                })),
        )
}

/// A small tonal pill showing a control's current value in tabular numerals
/// (the countdown never makes the pill jump).
fn value_pill(icon_name: &'static str, value: &str, palette: &MandaraPalette) -> Div {
    div()
        .h(px(CHIP_H_PX))
        .px(px(tokens::SM + metrics::NUDGE))
        .rounded_full()
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .bg(palette.surface_container_high.hsla())
        .font_features(tabular_nums())
        .child(icon(icon_name, SMALL_ICON_PX, palette.on_surface_variant))
        .child(div().text_size(px(text::LABEL)).text_color(palette.on_surface_variant.hsla()).child(value.to_string()))
}

/// One option: a tonal seat, its name and current value, and the control at
/// the end. The whole row is the button.
fn option_row(id: &'static str, icon_name: &'static str, title: &'static str, detail: Option<String>, trailing: AnyElement, palette: &MandaraPalette, on_click: impl Fn(&mut Window, &mut App) + 'static) -> impl IntoElement {
    let hover = wash(WASH_FAINT, palette);
    div()
        .id(id)
        .h(px(OPTION_H))
        .px(px(tokens::MD))
        .rounded(px(crate::style::radius(INNER_RADIUS)))
        .hover(move |s| s.bg(hover.hsla()))
        .cursor_pointer()
        .row()
        .items_center()
        .gap(px(tokens::SM + metrics::NUDGE))
        .child(seat(icon_name, OPTION_SEAT, palette.surface_container_high, palette.on_surface_variant))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(palette.on_surface.hsla()).truncate().child(title))
                .when_some(detail, |el, d| el.child(div().text_size(px(text::BODY_S)).text_color(palette.on_surface_variant.hsla()).truncate().child(d))),
        )
        .child(trailing)
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// The capture options: copy, save and the timer, as calm rows on one card.
fn options_group(o: Options, dir: &str, palette: &MandaraPalette) -> Div {
    let timer = if o.delay == 0 { mandara_i18n::t("No timer").to_string() } else { mandara_i18n::tf("{seconds}s timer", &[("seconds", &o.delay)]) };
    let save_detail = if o.save { dir.to_string() } else { mandara_i18n::t("Clipboard only").to_string() };
    let timer_trailing = div()
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .child(value_pill("timer", &timer, palette))
        .child(icon(dir_icon("chevron-right"), SMALL_ICON_PX, palette.on_surface_variant))
        .into_any_element();
    tonal_card(palette.surface_container_low, palette)
        .p(px(OPTIONS_PAD))
        .flex()
        .flex_col()
        .gap(px(metrics::NUDGE))
        .child(option_row(
            "shot-copy",
            "clipboard",
            mandara_i18n::t("Auto-copy"),
            Some((if o.copy { mandara_i18n::t("On") } else { mandara_i18n::t("Off") }).to_string()),
            switch(o.copy, palette).into_any_element(),
            palette,
            move |_, cx| set_option(cx, "copy", toml::Value::Boolean(!o.copy)),
        ))
        .child(option_row(
            "shot-save",
            "disk",
            mandara_i18n::t("Save to disk"),
            Some(save_detail),
            switch(o.save, palette).into_any_element(),
            palette,
            move |_, cx| set_option(cx, "save", toml::Value::Boolean(!o.save)),
        ))
        .child(option_row(
            "shot-delay",
            "timer",
            mandara_i18n::t("Delay"),
            None,
            timer_trailing,
            palette,
            move |_, cx| set_option(cx, "delay", toml::Value::Integer(i64::try_from(next_delay(o.delay)).unwrap_or(0))),
        ))
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, mandara_i18n::tk("Screenshot"), mandara_i18n::tk("Region, window and screen capture, and screen recording"),Some(Zone::Right)), |window, cx, panel_cx| {
        // The recorder's clock wakes only this chip and the panel.
        let watch_clock = |cx: &mut gpui::Context<super::FnView>| {
            let clock = crate::recorder::recorder(cx)?.read(cx).clock.clone();
            Some(cx.observe(&clock, |_, _, cx| cx.notify()))
        };
        let bar = fn_view_observing(None, watch_clock, |palette, _, cx| record::bar_chip(palette, cx), window, cx);
        let p = panel_cx.clone();
        let size_cell = Rc::new(Cell::new(size(px(PANEL_W_PX), px(PANEL_BASE_H_PX))));
        let cell = size_cell.clone();
        let panel = fn_view_observing(
            None,
            watch_clock,
            move |palette, _, cx| {
                let o = options(cx);
                let dir = dir_label(cx).to_string();
                let mut height = PANEL_BASE_H_PX;
                let mut col = div()
                    .size_full()
                    .p(px(PAD))
                    .flex()
                    .flex_col()
                    .gap(px(GAP))
                    .child(reveal(&p, 0, panel_header(&dir, palette)))
                    .child(reveal(&p, 1, capture_group(palette)))
                    .child(reveal(&p, 2, options_group(o, &dir, palette)));
                let (blocks, h) = record::section(&p, 3, palette, cx);
                height += h;
                col = col.children(blocks);
                if let Some((recent, h)) = record::recent(&p, 6, palette, cx) {
                    height += h;
                    col = col.child(recent);
                }
                // Every block counted the gap after it; the last has none.
                cell.set(size(px(PANEL_W_PX), px(height - GAP)));
                col.into_any_element()
            },
            window,
            cx,
        );
        PluginInstance {
            bar: Some(bar),
            panel: Some(PanelSpec { view: panel, size: size_cell }),
            // While recording (or counting down), clicking stops; otherwise
            // open the panel.
            on_click: Some(Rc::new(|_, cx| {
                if crate::recorder::is_recording(cx) || crate::recorder::recorder(cx).is_some_and(|r| r.read(cx).counting.is_some()) {
                    let _ = crate::recorder::stop(cx);
                } else {
                    shell(cx).update(cx, |s, cx| s.toggle_panel(ID, cx));
                }
            })),
            // Right click: an instant region capture, or the recording's
            // controls (pause, mute) while one runs.
            on_secondary_click: Some(Rc::new(|_, cx| {
                if crate::recorder::is_recording(cx) {
                    shell(cx).update(cx, |s, cx| s.toggle_panel(ID, cx));
                } else {
                    let _ = start("region", cx);
                }
            })),
            ..PluginInstance::empty()
        }
    });
    r.command(
        ID,
        CommandSpec::new_output("ocr", mandara_i18n::tk("Read the text in an image file (PP-OCRv5; auto, latin or arabic)"), |a, _| {
            let path = std::path::PathBuf::from(a.get(0).ok_or("expected an image path")?);
            let script = mandara_services::ocr::Script::parse(a.get(1).unwrap_or("auto"));
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let result = mandara_plugins::guard("ocr command", || -> Result<String, String> {
                    let img = image::open(&path).map_err(|e| format!("{}: {e}", path.display()))?.to_rgba8();
                    let t = std::time::Instant::now();
                    let text = mandara_services::ocr::recognize(&img, script)?;
                    tracing::info!("ocr of {}×{} took {:?}", img.width(), img.height(), t.elapsed());
                    Ok(text)
                })
                .unwrap_or_else(|| Err("internal error (logged)".into()));
                let _ = tx.send_blocking(result);
            });
            Ok(Output::Pending(rx))
        })
        .arg(ArgSpec::required("path", ArgKind::String, mandara_i18n::tk("PNG / JPEG / WebP file")))
        .arg(ArgSpec::optional("script", ArgKind::Enum, mandara_i18n::tk("which recognizer(s)")).choices(&["auto", "latin", "arabic"]))
        .example("ocr ~/Pictures/Screenshots/shot.png arabic"),
    );
    r.command(
        ID,
        CommandSpec::new_output(
            "record",
            mandara_i18n::tk("Screen recording: start [screen|region|window], screen [display], region, window, stop, toggle, pause, resume, pause-toggle, mic [on|off], status, backends, recent"),
            |a, cx| {
                let reply = |v: serde_json::Value| Ok(Output::Value(v));
                let started = |r: Result<(), String>| r.map(|_| Output::Value(serde_json::json!({ "recording": "starting" })));
                match a.get(0).unwrap_or("status") {
                    "start" => match a.get(1) {
                        None => started(crate::recorder::start(Source::Default, std::time::Duration::ZERO, cx)),
                        Some(src) => started(crate::recorder::start(parse_source(src, a.get(2))?, std::time::Duration::ZERO, cx)),
                    },
                    "screen" => started(crate::recorder::start(Source::Screen(a.get(1).map(str::to_string)), std::time::Duration::ZERO, cx)),
                    "region" => {
                        crate::recorder::start(Source::Region, std::time::Duration::ZERO, cx)?;
                        reply(serde_json::json!("select an area to record"))
                    }
                    "window" => started(crate::recorder::start(Source::Window, std::time::Duration::ZERO, cx)),
                    "stop" => Ok(Output::Pending(crate::recorder::stop(cx)?)),
                    "toggle" => Ok(match crate::recorder::toggle(cx)? {
                        Some(rx) => Output::Pending(rx),
                        None => Output::Value(serde_json::json!({ "recording": "starting" })),
                    }),
                    "pause" => reply(serde_json::json!({ "paused": crate::recorder::set_paused(Some(true), cx)? })),
                    "resume" => reply(serde_json::json!({ "paused": crate::recorder::set_paused(Some(false), cx)? })),
                    "pause-toggle" => reply(serde_json::json!({ "paused": crate::recorder::set_paused(None, cx)? })),
                    "mic" => {
                        let want = match a.get(1) {
                            None | Some("toggle") => None,
                            Some("off") | Some("mute") => Some(true),
                            Some("on") | Some("unmute") => Some(false),
                            Some(other) => return Err(format!("mic: {other:?} (expected on, off or toggle)")),
                        };
                        // Replies once the sound server has (un)muted it.
                        Ok(Output::Pending(crate::recorder::set_mic_muted(want, cx)?))
                    }
                    "status" => reply(crate::recorder::status(cx)),
                    "backends" => {
                        let installed = mandara_services::recording::backend::Installed::detect();
                        reply(serde_json::to_value(mandara_services::recording::backend::statuses(&installed)).unwrap_or_default())
                    }
                    "recent" => {
                        let list = mandara_services::recording::history::list(&mandara_services::recording::history::file());
                        reply(serde_json::to_value(list).unwrap_or_default())
                    }
                    other => Err(format!("unknown action {other:?}")),
                }
            },
        )
        .arg(
            ArgSpec::optional("action", ArgKind::Enum, mandara_i18n::tk("what to do (default: status)"))
                .choices(&["start", "screen", "region", "window", "stop", "toggle", "pause", "resume", "pause-toggle", "mic", "status", "backends", "recent"]),
        )
        .arg(ArgSpec::optional("source", ArgKind::String, mandara_i18n::tk("start: screen, region or window; screen: a display name; mic: on, off or toggle")))
        .example("record start")
        .example("record screen DP-2")
        .example("record pause-toggle")
        .example("record stop"),
    );
    r.command(
        ID,
        CommandSpec::new_output("screenshot", mandara_i18n::tk("Capture: region/pick-window open the snipping tool; window/screen capture immediately; --delay [N] counts down first (Esc cancels)"), |a, cx| {
            let countdown = mandara_config::workflow::ScreenshotSettings::from_plugins(&config(cx).read(cx).get().plugins).countdown_secs();
            let delay = parse_delay(a.0.get(1..).unwrap_or_default(), countdown)?;
            // A command or a keybind captures the screen as it is: open panels
            // and cards stay in the frame.
            Ok(match start_delayed(a.str(0)?, delay, false, cx)? {
                Some(rx) => Output::Pending(rx),
                None => Output::Value(serde_json::json!("snipping tool opened")),
            })
        })
        .arg(ArgSpec::required("mode", ArgKind::Enum, mandara_i18n::tk("what to capture")).choices(&["region", "pick-window", "window", "screen", "all"]))
        .arg(ArgSpec::optional("delay", ArgKind::String, mandara_i18n::tk("--delay [seconds]: count down first (default: the Countdown setting)")))
        .example("screenshot screen")
        .example("screenshot all")
        .example("screenshot region --delay 3"),
    );
}

/// `record start <source> [display]`.
fn parse_source(source: &str, display: Option<&str>) -> Result<Source, String> {
    Ok(match source {
        "screen" | "monitor" | "display" => Source::Screen(display.map(str::to_string)),
        "region" | "area" => Source::Region,
        "window" => Source::Window,
        other => return Err(format!("unknown source {other:?} (expected screen, region or window)")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_sources() {
        assert_eq!(parse_source("screen", None), Ok(Source::Screen(None)));
        assert_eq!(parse_source("screen", Some("DP-2")), Ok(Source::Screen(Some("DP-2".into()))));
        assert_eq!(parse_source("region", None), Ok(Source::Region));
        assert_eq!(parse_source("window", Some("x")), Ok(Source::Window));
        assert!(parse_source("everything", None).is_err());
    }

    fn words(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn delay_flag_forms() {
        assert_eq!(parse_delay(&words(""), 3), Ok(None));
        assert_eq!(parse_delay(&words("--delay"), 3), Ok(Some(3)), "no number: the countdown setting");
        assert_eq!(parse_delay(&words("--delay 5"), 3), Ok(Some(5)));
        assert_eq!(parse_delay(&words("--delay=2"), 3), Ok(Some(2)));
        assert_eq!(parse_delay(&words("--delay 0"), 3), Ok(Some(0)), "0 captures at once");
        assert_eq!(parse_delay(&words("--delay 999"), 3), Ok(Some(MAX_DELAY_S)));
        assert!(parse_delay(&words("--delay=soon"), 3).is_err());
        assert!(parse_delay(&words("now"), 3).is_err());
    }
}
