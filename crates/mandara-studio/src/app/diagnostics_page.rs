//! Studio → Performance → Diagnostics: a live frame-time graph of the
//! shell (from `diagnostics frames`) and a memory profiler (`diagnostics
//! memory`: heap / file-mapped / shared, GPU memory and busy time from the
//! DRM fdinfo, caches and plugins). Polled only while the page is open.
//!
//! M3E: each block is a tonal card with an eyebrow header; the frame graph
//! and the memory composition bar are the two expressive moments, the
//! figures under them are stat tiles with tabular numerals, and every state
//! (connecting, idle, no frames, a driver without GPU figures) is designed.

use mandara_ui::bidi::Bidi as _;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{AnyElement, App, AppContext as _, AnyWindowHandle, Context, Div, FontWeight, Global, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::FluentBuilder as _, px};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_theme::{Color, MandaraPalette};
use mandara_ui::icons::icon;
use serde_json::Value;

use super::StudioView;
use super::compositor_page::card;
use super::grouped;
use crate::registry::Section;
use crate::tokens::*;

/// Frames drawn in the graph.
const BARS: usize = 120;
/// Graph ceiling in ms (two 60 Hz frames).
const CEILING: f32 = 33.3;
/// How often the frame graph asks the shell for new frames.
const POLL: Duration = Duration::from_millis(250);
/// The memory profile is read every this many frame polls (2 s).
const MEMORY_EVERY_POLLS: u32 = 8;
/// Shortest interval GPU busy time is computed over, seconds.
const MIN_GPU_SAMPLE_SECS: f64 = 0.01;
/// Nanoseconds per second.
const NS_PER_S: f64 = 1e9;
/// Percent per whole.
const PERCENT: f64 = 100.0;
/// Height of the frame graph.
const GRAPH_H_PX: f32 = 96.0;
/// A frame interval longer than this many medians is late (coral).
const LATE_FACTOR: f32 = 1.5;
/// Milliseconds per second (frame budgets).
const MS_PER_S: f32 = 1000.0;
/// Refresh rates whose frame budgets the graph marks.
const HZ_144: f32 = 144.0;
const HZ_60: f32 = 60.0;
const KIB_PER_MIB: f64 = 1024.0;
const KIB_PER_GIB: f64 = KIB_PER_MIB * 1024.0;

#[derive(Default)]
struct Diagnostics {
    polling: bool,
    /// Shared with the render (cloning the `Rc` per frame, not the JSON).
    frames: Option<Rc<Result<Value, String>>>,
    memory: Option<Rc<Value>>,
    /// Previous GPU engine total (ns) and when it was read.
    engine: Option<(Instant, u64)>,
    gpu_busy: Option<f32>,
}
impl Global for Diagnostics {}

fn state(cx: &mut App) -> &mut Diagnostics {
    cx.default_global::<Diagnostics>()
}

fn f(v: &Value, path: &str) -> Option<f64> {
    v.pointer(path).and_then(Value::as_f64)
}

fn mib(kib: f64) -> String {
    if kib >= KIB_PER_GIB { format!("{:.2} GB", kib / KIB_PER_GIB) } else { format!("{:.0} MB", kib / KIB_PER_MIB) }
}

// ── Page-local M3E pieces ──────────────────────────────────────────────

/// A block's eyebrow: the M3 label-small naming it, in the accent.
fn eyebrow(label: impl Into<SharedString>, p: &MandaraPalette) -> Div {
    div()
        .text_size(px(M3_EYEBROW_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.primary.hsla())
        .child(mandara_ui::bidi::paragraph(label))
}

/// A block header's glyph seat: a tonal squircle holding its icon.
fn seat(glyph: &'static str, size: f32, glyph_px: f32, p: &MandaraPalette) -> Div {
    div()
        .flex_none()
        .size(px(size))
        .rounded(px(SHAPE_LG_PX))
        .bg(p.primary_container.hsla())
        .row()
        .items_center()
        .justify_center()
        .child(icon(glyph, glyph_px, p.primary))
}

/// A state chip: its glyph and word on a tint of `tone`, so a state never
/// rests on colour alone.
fn state_chip(glyph: &'static str, label: SharedString, tone: Color, p: &MandaraPalette) -> AnyElement {
    div()
        .h(px(DIM_28_PX))
        .px(px(SPACE_10_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(SPACE_6_PX))
        .bg(tone.with_alpha(ALPHA_14).hsla())
        .text_color(p.on_surface.hsla())
        .text_size(px(TEXT_12_PX))
        .font_weight(FontWeight::MEDIUM)
        .child(icon(glyph, ICON_13_PX, tone))
        .child(label)
        .into_any_element()
}

/// A block header: the eyebrow, an optional supporting line, and any state
/// at the end.
fn block_head(glyph: &'static str, title: impl Into<SharedString>, detail: Option<SharedString>, trailing: Vec<AnyElement>, p: &MandaraPalette) -> AnyElement {
    div()
        .row()
        .items_start()
        .gap(px(SPACE_12_PX))
        .child(seat(glyph, DIM_36_PX, ICON_17_PX, p))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .row()
                .flex_col()
                .cross_start()
                .gap(px(SPACE_3_PX))
                .child(eyebrow(title, p))
                .when_some(detail, |el, d| {
                    el.child(
                        div()
                            .max_w(px(TEXT_MEASURE_PX))
                            .text_size(px(TEXT_12_5_PX))
                            .line_height(px(LEADING_17_PX))
                            .text_color(p.on_surface_variant.hsla())
                            .child(mandara_ui::bidi::paragraph(d)),
                    )
                }),
        )
        .children(trailing)
        .into_any_element()
}

/// A quiet state inside a block: a tonal seat and one line.
fn quiet_state(glyph: &'static str, line: impl Into<SharedString>, tone: Color, p: &MandaraPalette) -> AnyElement {
    div()
        .w_full()
        .rounded(px(SHAPE_LG_PX))
        .bg(p.surface_container_low.hsla())
        .px(px(SPACE_16_PX))
        .py(px(SPACE_14_PX))
        .row()
        .items_center()
        .gap(px(SPACE_12_PX))
        .child(
            div()
                .flex_none()
                .size(px(DIM_32_PX))
                .rounded_full()
                .bg(tone.with_alpha(ALPHA_12).hsla())
                .row()
                .items_center()
                .justify_center()
                .child(icon(glyph, ICON_16_PX, tone)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(TEXT_12_5_PX))
                .line_height(px(LEADING_17_PX))
                .text_color(p.on_surface_variant.hsla())
                .child(mandara_ui::bidi::paragraph(line)),
        )
        .into_any_element()
}

/// A designed empty state: a tonal seat over the one line that explains it.
fn empty_state(glyph: &'static str, line: impl Into<SharedString>, p: &MandaraPalette) -> AnyElement {
    div()
        .w_full()
        .rounded(px(SHAPE_LG_PX))
        .bg(p.surface_container_low.hsla())
        .px(px(SPACE_20_PX))
        .py(px(SPACE_24_PX))
        .row()
        .flex_col()
        .items_center()
        .gap(px(SPACE_8_PX))
        .child(
            div()
                .flex_none()
                .size(px(DIM_48_PX))
                .rounded_full()
                .bg(p.primary_container.hsla())
                .row()
                .items_center()
                .justify_center()
                .child(icon(glyph, ICON_22_PX, p.primary)),
        )
        .child(
            div()
                .max_w(px(TEXT_MEASURE_PX))
                .text_center()
                .text_size(px(TEXT_12_5_PX))
                .line_height(px(LEADING_17_PX))
                .text_color(p.on_surface_variant.hsla())
                .child(mandara_ui::bidi::paragraph(line)),
        )
        .into_any_element()
}

impl StudioView {
    fn ensure_diagnostics(window: AnyWindowHandle, cx: &mut Context<Self>) {
        if std::mem::replace(&mut state(cx).polling, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let mut tick = 0u32;
            loop {
                let visible = cx.update_window(window, |_, window, _| window.is_visible()).unwrap_or(false);
                let on_page = this.update(cx, |view, _| super::activity::visible_page(view.section, &[Section::Performance], !view.query.is_empty(), visible)).unwrap_or(false);
                if !on_page {
                    let _ = this.update(cx, |_, cx| state(cx).polling = false);
                    return;
                }
                let frames = this.update(cx, |_, cx| crate::perf::query(&["diagnostics", "frames"], cx)).ok().flatten();
                let memory = if tick.is_multiple_of(MEMORY_EVERY_POLLS) { this.update(cx, |_, cx| crate::perf::query(&["diagnostics", "memory"], cx)).ok().flatten() } else { None };
                tick = tick.wrapping_add(1);
                let frames = match frames {
                    Some(task) => Some(task.await),
                    None => Some(Err(t("Studio isn't connected to the shell").to_string())),
                };
                let memory = match memory {
                    Some(task) => task.await.ok(),
                    None => None,
                };
                let _ = this.update(cx, |_, cx| {
                    let st = state(cx);
                    // Re-render only when something changed: an idle shell
                    // reports the same frames on every poll.
                    let mut changed = st.frames.as_deref() != frames.as_ref();
                    if changed {
                        st.frames = frames.map(Rc::new);
                    }
                    if let Some(m) = memory {
                        changed = true;
                        let total: u64 = m.get("gpu_engine_ns").and_then(Value::as_object).map(|o| o.values().filter_map(Value::as_u64).sum()).unwrap_or(0);
                        let now = Instant::now();
                        if let Some((at, prev)) = st.engine
                            && total >= prev
                        {
                            let secs = now.duration_since(at).as_secs_f64().max(MIN_GPU_SAMPLE_SECS);
                            st.gpu_busy = Some(((total - prev) as f64 / NS_PER_S / secs * PERCENT).clamp(0.0, PERCENT) as f32);
                        }
                        st.engine = (total > 0).then_some((now, total));
                        st.memory = Some(Rc::new(m));
                    }
                    if changed {
                        cx.notify();
                    }
                });
                cx.background_executor().timer(POLL).await;
            }
        })
        .detach();
    }

    pub(super) fn diagnostics(&mut self, p: &MandaraPalette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        Self::ensure_diagnostics(window.window_handle(), cx);
        let mono = mandara_ui::fonts::fonts(cx).mono.clone();
        let st = state(cx);
        let frames = st.frames.clone();
        let memory = st.memory.clone();
        let gpu_busy = st.gpu_busy;

        // ── Frame timing ──
        let frame_card = match frames.as_deref() {
            None => card(p)
                .child(block_head("waves", t("Frame timing"), None, Vec::new(), p))
                .child(quiet_state("clock", t("Connecting to the shell…"), p.primary, p)),
            Some(Err(e)) => card(p)
                .child(block_head("waves", t("Frame timing"), None, Vec::new(), p))
                .child(quiet_state("alert", tf("The shell didn't answer: {error}", &[("error", e)]), p.urgent_coral, p)),
            Some(Ok(v)) => {
                let list: Vec<(f32, Option<f32>)> = v["frames"]
                    .as_array()
                    .map(|a| a.iter().map(|fr| (fr["build_ms"].as_f64().unwrap_or(0.0) as f32, fr["interval_ms"].as_f64().map(|x| x as f32))).collect())
                    .unwrap_or_default();
                let animating = v["animating"].as_bool().unwrap_or(false);
                let median = f(v, "/interval_ms/p50").map(|x| x as f32);
                let shown = &list[list.len().saturating_sub(BARS)..];
                let graph_h = GRAPH_H_PX;
                let bar = |build: f32, interval: Option<f32>| {
                    let total = interval.unwrap_or(build).max(build);
                    let h = (total / CEILING).clamp(0.0, 1.0) * graph_h;
                    let janky = matches!((interval, median), (Some(i), Some(m)) if i > m * LATE_FACTOR);
                    let color: Color = if janky { p.urgent_coral } else { p.primary };
                    let build_h = (build / CEILING).clamp(0.0, 1.0) * graph_h;
                    div()
                        .flex_1()
                        .h(px(h.max(2.0)))
                        .rounded_t(px(RADIUS_3_PX))
                        .bg(color.with_alpha(ALPHA_35).hsla())
                        .row()
                        .flex_col()
                        .justify_end()
                        .child(div().w_full().h(px(build_h.min(h).max(1.0))).rounded_t(px(RADIUS_3_PX)).bg(color.hsla()))
                };
                // Budget lines at 144 Hz and 60 Hz.
                let line = |ms: f32, label: &'static str| {
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(ms / CEILING * graph_h))
                        .h(px(1.0))
                        .bg(p.on_surface.with_alpha(ALPHA_14).hsla())
                        .child(div().absolute().right_0().bottom(px(2.0)).px(px(SPACE_4_PX)).rounded(px(RADIUS_3_PX)).bg(p.surface_container_low.with_alpha(ALPHA_80).hsla()).text_size(px(TEXT_10_PX)).text_color(p.on_surface_variant.hsla()).child(label))
                };
                let graph = div()
                    .relative()
                    .h(px(graph_h))
                    .w_full()
                    // A time series: oldest → newest left to right everywhere.
                    .ltr_row()
                    .items_end()
                    .gap(px(1.0))
                    .children((0..BARS.saturating_sub(shown.len())).map(|_| div().flex_1().h(px(2.0)).rounded_t(px(RADIUS_1_5_PX)).bg(p.on_surface.with_alpha(ALPHA_5).hsla())))
                    .children(shown.iter().map(|(b, i)| bar(*b, *i)))
                    .child(div().absolute().left_0().right_0().bottom_0().h(px(1.0)).bg(p.on_surface.with_alpha(ALPHA_14).hsla()))
                    .child(line(MS_PER_S / HZ_144, "144 Hz"))
                    .child(line(MS_PER_S / HZ_60, "60 Hz"));
                let graph_panel = div()
                    .w_full()
                    .rounded(px(SHAPE_LG_PX))
                    .bg(p.surface_container_low.hsla())
                    .p(px(SPACE_12_PX))
                    .row()
                    .flex_col()
                    .child(graph);
                let stat = |glyph: &'static str, label: String, value: String, detail: String, tone: Color| {
                    div()
                        .flex_1()
                        .h_full()
                        .min_w(px(0.0))
                        .p(px(SPACE_14_PX))
                        .rounded(px(SHAPE_LG_PX))
                        .bg(p.surface_container_high.hsla())
                        .row()
                        .flex_col()
                        .gap(px(SPACE_6_PX))
                        .child(
                            div()
                                .row()
                                .items_center()
                                .gap(px(SPACE_8_PX))
                                .child(div().flex_none().size(px(DIM_24_PX)).rounded_full().bg(tone.with_alpha(ALPHA_12).hsla()).row().items_center().justify_center().child(icon(glyph, ICON_13_PX, tone)))
                                .child(div().text_size(px(M3_LABEL_PX)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface_variant.hsla()).child(label)),
                        )
                        .child(div().text_size(px(TEXT_24_PX)).font_weight(FontWeight::BOLD).font_features(mandara_ui::fonts::tabular_nums()).child(mandara_ui::bidi::ltr_isolate(&value)))
                        .child(div().text_size(px(TEXT_11_PX)).line_height(px(LEADING_16_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(detail)))
                };
                let ms = |path: &str| f(v, path).map(|x| format!("{x:.2} ms")).unwrap_or_else(|| "—".into());
                let late = v["janky"].as_u64().unwrap_or(0);
                // 4 across, 2 × 2 when narrower, one column on the narrowest windows.
                let stats = [
                    stat("clock", t("Redraw interval p50").into(), ms("/interval_ms/p50"), tf("p95 interval {ms}", &[("ms", &ms("/interval_ms/p95"))]), p.primary),
                    stat("gauge", t("Build time p50").into(), ms("/build_ms/p50"), tf("p95 {p95} · p99 {p99}", &[("p95", &ms("/build_ms/p95")), ("p99", &ms("/build_ms/p99"))]), p.tertiary),
                    stat("timer", t("Slowest build").into(), ms("/build_ms/max"), tf("of the last {count} frames", &[("count", &list.len())]), p.secondary),
                    stat("alert", t("Late frames").into(), late.to_string(), tf("{total} frames drawn since start", &[("total", &v["total_frames"].as_u64().unwrap_or(0))]), if late > 0 { p.urgent_coral } else { p.on_surface_variant }),
                ];
                let stats = super::grid::fit(self.page.column_w - 2.0 * SPACE_20_PX, STAT_TILE_GRID).balanced(stats.len()).render(stats);
                card(p)
                    .child(block_head(
                        "waves",
                        t("Frame timing"),
                        Some(t("Recent view builds: solid bars show CPU build time; full bars include the interval since the previous build on that surface.").into()),
                        vec![if animating { state_chip("play", t("Active").into(), p.success_emerald, p) } else { state_chip("pause", t("Idle").into(), p.on_surface_variant, p) }],
                        p,
                    ))
                    .child(graph_panel)
                    .when(!animating && shown.is_empty(), |el| el.child(empty_state("waves", t("No frames yet — the shell only draws while something changes. Open a panel to see it work."), p)))
                    .child(stats)
            }
        };

        // ── Memory profiler ──
        let memory_card = match memory.as_deref() {
            None => card(p)
                .child(block_head("layers", t("Memory profile"), None, Vec::new(), p))
                .child(quiet_state("clock", t("Reading the shell's memory…"), p.primary, p)),
            Some(m) => {
                let get = |path: &str| f(m, path).unwrap_or(0.0);
                let rss = get("/rss_kib").max(1.0);
                let parts = [
                    (t("Heap & buffers"), get("/categories_kib/heap_and_anon"), p.primary),
                    (t("Libraries & fonts (shared files)"), get("/categories_kib/file_mapped"), p.tertiary),
                    (t("Shared memory"), get("/categories_kib/shared_memory"), p.secondary),
                ];
                let total: f64 = parts.iter().map(|(_, v, _)| v).sum::<f64>().max(1.0);
                // The card's hero: the real composition of the resident set.
                let stacked = div()
                    .h(px(DIM_28_PX))
                    .w_full()
                    .rounded_full()
                    .overflow_hidden()
                    .row()
                    .bg(p.surface_dim.hsla())
                    .children(parts.iter().filter(|(_, v, _)| *v > 0.0).map(|(_, v, c)| div().h_full().w(gpui::relative((*v / total) as f32)).bg(c.hsla())));
                let legend = div().row().flex_wrap().gap(px(SPACE_8_PX)).children(parts.iter().map(|(label, v, c)| {
                    div()
                        .h(px(DIM_28_PX))
                        .max_w_full()
                        .min_w(px(0.0))
                        .px(px(SPACE_10_PX))
                        .rounded_full()
                        .row()
                        .items_center()
                        .gap(px(SPACE_6_PX))
                        .bg(p.surface_container_high.hsla())
                        .text_size(px(TEXT_11_5_PX))
                        .child(div().size(px(DIM_8_PX)).flex_none().rounded_full().bg(c.hsla()))
                        .child(div().min_w(px(0.0)).truncate().child(label.to_string()))
                        .child(div().flex_none().font_family(mono.clone()).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::ltr_isolate(&mib(*v))))
                }));
                let gpu = m.get("gpu_kib").and_then(Value::as_object).cloned().unwrap_or_default();
                let mut gpu_parts: Vec<(String, f64)> = gpu.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).filter(|(_, v)| *v > 0.0).collect();
                gpu_parts.sort_by(|a, b| b.1.total_cmp(&a.1));
                let counts = m.get("counts").cloned().unwrap_or(Value::Null);
                let count = |k: &str| counts[k].as_u64().unwrap_or(0);
                let block_title = |glyph: &'static str, title: &'static str| {
                    div().row().items_center().gap(px(SPACE_8_PX)).child(div().flex_none().size(px(DIM_24_PX)).rounded(px(SHAPE_SM_PX)).bg(p.primary_container.hsla()).row().items_center().justify_center().child(icon(glyph, ICON_13_PX, p.primary))).child(eyebrow(title, p))
                };
                let gpu_block = div()
                    .flex_1()
                    .min_w(px(0.0))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_10_PX))
                    .child(block_title("monitor", t("GPU")))
                    .child(grouped::group(
                        {
                            let mut rows = Vec::new();
                            if gpu_parts.is_empty() {
                                rows.push(grouped::notice_row("monitor", p.on_surface_variant, t("Video memory"), t("This driver doesn't report per-process GPU memory."), p));
                            }
                            rows.extend(gpu_parts.iter().map(|(k, v)| {
                                grouped::row(None, tf("{region} memory", &[("region", &k.to_uppercase())])).value(mandara_ui::bidi::ltr_isolate(&mib(*v))).render(self.stack_rows, mono.clone(), p)
                            }));
                            if let Some(b) = gpu_busy {
                                rows.push(grouped::row(None, t("GPU busy")).value(mandara_ui::bidi::ltr_isolate(&format!("{b:.1}%"))).render(self.stack_rows, mono.clone(), p));
                            }
                            rows
                        },
                        false,
                        p,
                    ));
                let caches = [
                    (t("Plugins (enabled / loaded)"), format!("{} / {}", count("plugins_enabled"), count("plugins"))),
                    (t("WASM plugins"), count("wasm_plugins").to_string()),
                    (t("Shell surfaces"), count("windows").to_string()),
                    (t("Clipboard history (images)"), format!("{} ({})", count("clipboard_entries"), count("clipboard_images"))),
                    (t("Notifications kept"), count("notifications").to_string()),
                    (t("Windows tracked"), count("tracked_clients").to_string()),
                ];
                let cache_block = div()
                    .flex_1()
                    .min_w(px(0.0))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_10_PX))
                    .child(block_title("memory", t("Caches & plugins")))
                    .child(grouped::group(caches.into_iter().map(|(label, value)| grouped::row(None, label).value(mandara_ui::bidi::ltr_isolate(&value)).render(self.stack_rows, mono.clone(), p)).collect(), false, p));
                card(p)
                    .child(block_head(
                        "layers",
                        t("Memory profile"),
                        Some(tf("Resident {rss} · proportional share {pss} (shared libraries split between the processes using them)", &[("rss", &mib(rss)), ("pss", &mib(get("/pss_kib")))]).into()),
                        Vec::new(),
                        p,
                    ))
                    .child(div().row().flex_col().gap(px(SPACE_10_PX)).child(stacked).child(legend))
                    .child(super::grid::pair(self.page.column_w - 2.0 * SPACE_20_PX, PANEL_GRID.min_w, SPACE_14_PX, gpu_block, cache_block))
            }
        };
        div().row().flex_col().gap(px(GROUP_SECTION_GAP_PX)).child(frame_card).child(memory_card).into_any_element()
    }
}
