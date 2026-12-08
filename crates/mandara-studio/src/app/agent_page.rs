//! The opt-in command agent's downloads and non-executing test bench.
//!
//! * **The agent** is one tonal hero: whether its models are installed, the
//!   compiler it will use, how many commands it can reach and the one
//!   download action.
//! * **Models** are grouped tonal rows with their real size and state (not
//!   installed, downloading through the shared progress fill, ready,
//!   failed) and per-model download / delete actions.
//! * **The test bench** compiles a prompt without executing anything: the
//!   request echoed quietly, retrieval matches, the compiled commands in
//!   copyable mono blocks, the exact payload, and refusals as tonal notes.
//!
//! M3E: one expressive moment (the tonal hero), then calm grouped rows on
//! tonal surfaces, pill controls and status badges.

use super::{
    StudioView,
    compositor_page::{button, card},
    expressive, grouped,
};
use crate::{
    registry::{self, Section},
    tokens::*,
};
use gpui::{
    AnyElement, AppContext as _, ClickEvent, ClipboardItem, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use mandara_config::ShellConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_services::command_agent::{self as agent, Event, Job, Request, models};
use mandara_theme::{Color, MandaraPalette};
use mandara_ui::{
    bidi::Bidi as _,
    icons::icon,
    progress_fill::{self as fill, Observed, ProgressFill},
    state::config,
    style::ClipRounded as _,
    text_field::TextField,
};
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

// ── Page constants ──────────────────────────────────────────────────────────

/// The hero's seated glyph and the glyph inside it.
const HERO_SEAT_PX: f32 = DIM_56_PX;
const HERO_GLYPH_PX: f32 = ICON_26_PX;
/// A section header's glyph seat.
const SECTION_SEAT_PX: f32 = DIM_28_PX;
/// A model row's glyph tile.
const MODEL_SEAT_PX: f32 = DIM_40_PX;
/// How long the copy button keeps its check.
const COPIED_FEEDBACK: Duration = Duration::from_millis(1600);
/// A progress fraction as a whole percent.
const PERCENT: f32 = 100.0;

#[derive(Clone, Copy)]
enum Action {
    Required,
    Download(usize),
    Delete(usize),
    Pause,
    Cancel,
    Purge,
}

enum Download {
    Progress(usize, u64, u64),
    Done(usize),
    Failed(usize, String),
    Stopped(usize),
}
struct DownloadJob {
    job: Job,
    discard: Arc<AtomicBool>,
}

pub(super) struct AgentPage {
    input: Entity<TextField>,
    job: Option<Job>,
    task: Option<gpui::Task<()>>,
    download: Option<DownloadJob>,
    download_task: Option<gpui::Task<()>>,
    installed: [bool; 3],
    /// The first on-disk check has answered: before it the rows are loading.
    models_loaded: bool,
    fills: [ProgressFill; 3],
    observed: [Observed; 3],
    bytes: [(u64, u64); 3],
    /// The bench's last prompt, echoed above its results.
    last_query: Option<String>,
    matches: Vec<agent::Match>,
    /// The retrieval or compilation time of the last reply.
    preview: String,
    /// The compiled actions as typeable lines, and their exact payload.
    produced: Vec<String>,
    payload: String,
    error: Option<String>,
    /// Whether `error` belongs to the bench (shown in its transcript) or to
    /// the model rows (shown above them).
    error_in_bench: bool,
    /// The compiled line whose copy button shows its check, and its reset.
    copied: Option<usize>,
    copied_task: Option<gpui::Task<()>>,
    active: bool,
    visibility: Option<gpui::Subscription>,
}

impl AgentPage {
    /// Create the bench input and query model metadata away from the UI thread.
    fn new(cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        let input = cx.new(|cx| {
            TextField::new(
                String::new(),
                t("Try a shell command…"),
                false,
                Rc::new(move |query, _, cx| {
                    let _ = weak.update(cx, |this: &mut Self, cx| this.test(query, cx));
                }),
                cx,
            )
            // The composer around it draws the field's shape.
            .bare()
            // …and bounds its width.
            .min_width(0.0)
        });
        let this = Self {
            input,
            job: None,
            task: None,
            download: None,
            download_task: None,
            installed: [false; 3],
            models_loaded: false,
            fills: std::array::from_fn(|_| ProgressFill::default()),
            observed: [Observed::Idle; 3],
            bytes: [(0, 0); 3],
            last_query: None,
            matches: Vec::new(),
            preview: String::new(),
            produced: Vec::new(),
            payload: String::new(),
            error: None,
            error_in_bench: false,
            copied: None,
            copied_task: None,
            active: false,
            visibility: None,
        };
        cx.spawn(async move |this, cx| {
            let status = cx.background_executor().spawn(async { models::ALL.map(|m| m.installed()) }).await;
            let _ = this.update(cx, |this, cx| {
                this.installed = status;
                this.models_loaded = true;
                cx.notify();
            });
        })
        .detach();
        this
    }

    /// Cancel this bench request and release its displayed matches and payload.
    fn purge(&mut self, cx: &mut Context<Self>) {
        self.job = None;
        self.task = None;
        self.active = false;
        self.last_query = None;
        self.matches.clear();
        self.preview.clear();
        self.produced.clear();
        self.payload.clear();
        self.copied = None;
        self.copied_task = None;
        mandara_services::memory::request_trim();
        cx.notify();
    }

    /// Compile a bench prompt without dispatching any of its resulting actions.
    fn test(&mut self, input: String, cx: &mut Context<Self>) {
        self.purge(cx);
        self.error = None;
        let query = agent::query(&input).unwrap_or(input.trim()).to_owned();
        if query.is_empty() {
            return;
        }
        self.last_query = Some(query.clone());
        if query.len() > agent::MAX_QUERY_BYTES {
            self.error = Some(t("This command is too long").into());
            self.error_in_bench = true;
            return;
        }
        let engine = match config(cx).read(cx).get().launcher.agent.engine {
            mandara_config::agent::AgentEngine::FunctionGemma => agent::Engine::FunctionGemma,
            mandara_config::agent::AgentEngine::Qwen => agent::Engine::Qwen,
        };
        let catalog = match serde_json::from_value(cx.global::<mandara_plugins::PluginRegistry>().commands.catalog_json()) {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(e.to_string());
                self.error_in_bench = true;
                return;
            }
        };
        let job = Job::default();
        let cancel = job.cancellation();
        self.job = Some(job);
        self.active = true;
        self.task = Some(cx.spawn(async move |this, cx| {
            let (tx, rx) = async_channel::bounded(2);
            let work = cx.background_executor().spawn(async move {
                if let Err(error) = agent::run(Request { query, catalog, engine, prepare_index: false, preferred_command: None }, cancel, tx.clone()) {
                    let _ = tx.try_send(Event::Error { message: error.to_string() });
                }
            });
            while let Ok(event) = rx.recv().await {
                if this
                    .update(cx, |this, cx| {
                        match event {
                            Event::Matches { matches, retrieval_ms } => {
                                this.matches = matches;
                                this.preview = tf("Retrieved in {time} ms", &[("time", &format!("{retrieval_ms:.1}"))]);
                            }
                            Event::Ready { actions, inference_ms, .. } => {
                                this.preview = tf("Compiled in {time} ms", &[("time", &format!("{inference_ms:.0}"))]);
                                this.produced = actions.iter().map(action_line).collect();
                                this.payload = serde_json::to_string_pretty(&actions).unwrap_or_default();
                            }
                            Event::Error { message } => {
                                this.error = Some(message);
                                this.error_in_bench = true;
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
            work.await;
            let _ = this.update(cx, |this, cx| {
                this.active = false;
                this.job = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Process one owned model queue and coalesce byte updates into bounded events.
    fn download(&mut self, queue: Vec<usize>, cx: &mut Context<Self>) {
        if self.download_task.is_some() {
            return;
        }
        self.error = None;
        let job = Job::default();
        let cancel = job.cancellation();
        let discard = Arc::new(AtomicBool::new(false));
        self.download = Some(DownloadJob { job, discard: discard.clone() });
        for &i in &queue {
            self.observed[i] = Observed::Working;
        }
        let catalog = serde_json::from_value(cx.global::<mandara_plugins::PluginRegistry>().commands.catalog_json()).unwrap_or_default();
        self.download_task = Some(cx.spawn(async move |this, cx| {
            let (tx, rx) = async_channel::bounded(8);
            let work = cx.background_executor().spawn(async move {
                let mut completed = true;
                for &i in &queue {
                    let result = models::download(models::ALL[i], &cancel, |done, total| {
                        let _ = tx.try_send(Download::Progress(i, done, total));
                    });
                    match result {
                        Ok(()) => {
                            if tx.send_blocking(Download::Done(i)).is_err() {
                                break;
                            }
                        }
                        Err(error) => {
                            completed = false;
                            let _ =
                                tx.send_blocking(if cancel.load(Ordering::Acquire) { Download::Stopped(i) } else { Download::Failed(i, error.to_string()) });
                            break;
                        }
                    }
                }
                if completed && models::ROUTER.installed() {
                    let (events, replies) = async_channel::bounded(2);
                    let result =
                        agent::run(Request { query: String::new(), catalog, engine: agent::Engine::FunctionGemma, prepare_index: true, preferred_command: None }, cancel, events);
                    if let Err(e) = result {
                        let _ = tx.send_blocking(Download::Failed(0, e.to_string()));
                    }
                    if let Ok(Event::Error { message }) = replies.try_recv() {
                        let _ = tx.send_blocking(Download::Failed(0, message));
                    }
                }
                if discard.load(Ordering::Acquire) {
                    for i in queue {
                        for file in models::ALL[i].files {
                            if let Err(error) = std::fs::remove_file(models::ALL[i].file(&format!("{}.part", file.name)))
                                && error.kind() != std::io::ErrorKind::NotFound
                            {
                                let _ = tx.send_blocking(Download::Failed(i, error.to_string()));
                            }
                        }
                    }
                }
            });
            while let Ok(event) = rx.recv().await {
                if this
                    .update(cx, |this, cx| {
                        match event {
                            Download::Progress(i, done, total) => {
                                this.bytes[i] = (done, total);
                                this.observed[i] = Observed::Progress { done, total };
                            }
                            Download::Stopped(i) => {
                                this.observed[i] = Observed::Idle;
                            }
                            Download::Done(i) => {
                                this.installed[i] = true;
                                this.observed[i] = Observed::Done;
                            }
                            Download::Failed(i, error) => {
                                this.error = Some(error);
                                this.error_in_bench = false;
                                this.observed[i] = Observed::Failed;
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
            work.await;
            let _ = this.update(cx, |this, cx| {
                this.download = None;
                this.download_task = None;
                for state in &mut this.observed {
                    if matches!(state, Observed::Working | Observed::Progress { .. }) {
                        *state = Observed::Idle;
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Route page controls through the owned download and inference jobs.
    fn perform(&mut self, action: Action, cx: &mut Context<Self>) {
        match action {
            Action::Required => {
                let selected = config(cx).read(cx).get().launcher.agent.engine;
                self.download(vec![0, if selected == mandara_config::agent::AgentEngine::Qwen { 2 } else { 1 }], cx);
            }
            Action::Download(i) => self.download(vec![i], cx),
            Action::Delete(i) => self.delete(i, cx),
            Action::Pause => {
                self.download = None;
                cx.notify();
            }
            Action::Cancel => {
                if let Some(job) = self.download.take() {
                    job.discard.store(true, Ordering::Release);
                    drop(job.job);
                }
                cx.notify();
            }
            Action::Purge => {
                self.purge(cx);
                agent::purge();
                if let Some(ipc) = cx.try_global::<crate::perf::ShellIpc>().cloned() {
                    cx.background_executor()
                        .spawn(async move {
                            if let Err(error) = (ipc.0)(vec!["agent".into(), "purge".into()]) {
                                tracing::warn!("agent purge: {error}");
                            }
                        })
                        .detach();
                }
            }
        }
    }

    /// Give mouse and keyboard activation the same page action and focus styling.
    fn action_button(
        id: impl Into<SharedString>,
        glyph: &'static str,
        label: impl Into<SharedString>,
        filled: bool,
        action: Action,
        p: &MandaraPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focus = p.primary_container.hsla();
        button(id, glyph, label, filled, p)
            .tab_index(0)
            .focus_visible(move |style| style.bg(focus))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.perform(action, cx)))
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") && !event.keystroke.modifiers.modified() {
                    this.perform(action, cx);
                    cx.stop_propagation();
                }
            }))
            .into_any_element()
    }

    /// Compile whatever the prompt holds: the same path Enter takes.
    fn run_bench(&mut self, cx: &mut Context<Self>) {
        let prompt = self.input.read(cx).value.clone();
        self.test(prompt, cx);
    }

    /// Copy one compiled line and show its check briefly.
    fn copy(&mut self, i: usize, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = Some(i);
        self.copied_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FEEDBACK).await;
            let _ = this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Remove an installed model off the UI thread after bench work is cancelled.
    fn delete(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.download_task.is_some() {
            self.error = Some(t("Pause downloads before deleting models").into());
            self.error_in_bench = false;
            cx.notify();
            return;
        }
        self.purge(cx);
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { models::ALL[i].remove() }).await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.installed[i] = false;
                        this.observed[i] = Observed::Idle;
                    }
                    Err(e) => {
                        this.error = Some(e);
                        this.error_in_bench = false;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ── The page ───────────────────────────────────────────────────────────

    /// The page's one expressive moment: the agent's identity and state on a
    /// tonal card, with its seated glyph and the one download action.
    fn hero(&self, cfg: &ShellConfig, compiler: usize, count: usize, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let selected = models::ALL[compiler];
        let available = self.installed[0] && self.installed[compiler];
        let downloading = self.download.is_some();
        let enabled = cfg.launcher.agent.enabled;
        let title: SharedString = if !self.models_loaded {
            t("Loading…").into()
        } else if downloading {
            t("Downloading…").into()
        } else if self.active {
            t("Compiling locally…").into()
        } else if !available {
            t("Local AI Agent models are not installed").into()
        } else if enabled {
            t("Ready").into()
        } else {
            t("Off").into()
        };
        let status = if downloading {
            t("Downloading…")
        } else if self.active {
            t("Compiling locally…")
        } else {
            t("Idle — no inference worker")
        };
        let busy = downloading || self.active;
        let failed = self.error.is_some() && !self.error_in_bench;
        let state_glyph = if failed {
            "alert"
        } else if downloading {
            "download"
        } else if self.active {
            "zap"
        } else if available && enabled {
            "check"
        } else if available {
            "power"
        } else {
            "download"
        };
        let state_tone = if failed {
            p.urgent_coral
        } else if busy {
            p.primary
        } else if available && enabled {
            p.success_emerald
        } else {
            p.on_surface_variant
        };
        let head = div()
            .row()
            .items_center()
            .gap(px(SPACE_8_PX))
            .child(
                div()
                    .text_size(px(M3_EYEBROW_PX))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.primary.hsla())
                    .child(t("AI Shell Agent")),
            )
            .child(div().flex_1())
            .child(expressive::badge(
                if enabled { t("On") } else { t("Off") },
                if enabled { p.primary.with_alpha(ALPHA_12) } else { p.on_surface.with_alpha(ALPHA_8) },
                if enabled { p.primary } else { p.on_surface_variant },
            ));
        let pills = div()
            .row()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_6_PX))
            .child(status_pill(state_glyph, status, state_tone, p))
            .child(expressive::badge(selected.title, p.primary.with_alpha(ALPHA_12), p.primary))
            .child(expressive::badge(
                tf("{count} available commands", &[("count", &count)]),
                p.on_surface.with_alpha(ALPHA_8),
                p.on_surface_variant,
            ));
        let body = div()
            .row()
            .items_start()
            .gap(px(SPACE_16_PX))
            .child(
                div()
                    .flex_none()
                    .size(px(HERO_SEAT_PX))
                    .rounded(px(SHAPE_LG_PX))
                    .bg(p.primary.with_alpha(ALPHA_14).hsla())
                    .row()
                    .items_center()
                    .justify_center()
                    .child(icon("terminal", HERO_GLYPH_PX, p.primary)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(DIM_220_PX))
                    .row()
                    .flex_col()
                    .cross_start()
                    .gap(px(SPACE_6_PX))
                    .child(
                        div()
                            .text_size(px(TEXT_20_PX))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.on_surface.hsla())
                            .child(title),
                    )
                    .child(
                        div()
                            .max_w(px(TEXT_MEASURE_PX))
                            .text_size(px(TEXT_12_5_PX))
                            .line_height(px(LEADING_17_PX))
                            .text_color(p.on_surface_variant.hsla())
                            .child(mandara_ui::bidi::paragraph(t(
                                "Models run offline on your CPU. Closing the launcher, removing !, or 15 seconds without a new query releases the inference worker.",
                            ))),
                    )
                    .child(pills),
            );
        let mut actions = div()
            .row()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_8_PX))
            .child(Self::action_button("agent-download-required", "download", t("Download all required models"), !available, Action::Required, p, cx));
        if downloading {
            actions = actions
                .child(Self::action_button("agent-pause", "pause", t("Pause downloads"), false, Action::Pause, p, cx))
                .child(Self::action_button("agent-cancel", "close", t("Cancel download"), false, Action::Cancel, p, cx));
        }
        let wash = mandara_core::oklab_gradient(
            M3_HERO_GRADIENT_DEG,
            p.primary_container,
            p.primary_container.mix(p.tertiary, ALPHA_18),
        );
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
                    .gap(px(SPACE_16_PX))
                    .child(head)
                    .child(body)
                    .child(actions),
            )
            .into_any_element()
    }

    /// Every model as a tonal row: its real size, its state and its actions,
    /// with the shared progress fill behind the bytes it reports.
    fn models_section(&mut self, cfg: &ShellConfig, p: &MandaraPalette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let rtl = mandara_ui::bidi::rtl();
        let mut rows: Vec<AnyElement> = Vec::new();
        let installed_count = self.installed.iter().filter(|done| **done).count();
        if !self.models_loaded {
            rows.push(loading_row(t("Loading…"), "cpu", p));
        } else {
            if installed_count == 0 {
                rows.push(
                    div()
                        .mx(px(SPACE_8_PX))
                        .mb(px(SPACE_6_PX))
                        .rounded(px(SHAPE_LG_PX))
                        .bg(p.primary.with_alpha(ALPHA_6).hsla())
                        .p(px(SPACE_12_PX))
                        .row()
                        .items_center()
                        .gap(px(SPACE_10_PX))
                        .child(icon("download", ICON_16_PX, p.primary))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .row()
                                .flex_col()
                                .gap(px(SPACE_3_PX))
                                .child(
                                    div()
                                        .text_size(px(TEXT_12_5_PX))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.on_surface.hsla())
                                        .child(t("Downloaded on demand")),
                                )
                                .child(
                                    div()
                                        .text_size(px(TEXT_11_5_PX))
                                        .line_height(px(LEADING_16_PX))
                                        .text_color(p.on_surface_variant.hsla())
                                        .child(mandara_ui::bidi::paragraph(t(
                                            "Models run offline on your CPU. Closing the launcher, removing !, or 15 seconds without a new query releases the inference worker.",
                                        ))),
                                ),
                        )
                        .into_any_element(),
                );
            }
            for (i, model) in models::ALL.into_iter().enumerate() {
                let now = Instant::now();
                self.fills[i].observe(self.observed[i], now);
                let visual = self.fills[i].frame(cfg.motion.reduce_motion, now);
                if visual.animating {
                    window.request_animation_frame();
                }
                if let Some(after) = visual.wake_in {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(after).await;
                        let _ = this.update(cx, |_, cx| cx.notify());
                    })
                    .detach();
                }
                let (done, total) = self.bytes[i];
                let installed = self.installed[i];
                let observed = self.observed[i];
                let size = if total > 0 {
                    format!("{} / {}", mandara_services::self_update::human_size(done), mandara_services::self_update::human_size(total))
                } else {
                    mandara_services::self_update::human_size(model.download_size())
                };
                let percent = (total > 0 && !installed && matches!(observed, Observed::Progress { .. } | Observed::Working))
                    .then(|| format!("{:.0}%", fill::fraction(done, total) * PERCENT));
                let pill = if installed {
                    status_pill("check", t("Ready"), p.success_emerald, p)
                } else {
                    match observed {
                        Observed::Progress { .. } | Observed::Working => status_pill("download", t("Downloading"), p.primary, p),
                        Observed::Failed => status_pill("alert", t("Failed"), p.urgent_coral, p),
                        _ => status_pill("download", t("Not installed"), p.on_surface_variant, p),
                    }
                };
                let download = Self::action_button(
                    SharedString::from(format!("agent-download-{i}")),
                    "download",
                    if installed { t("Verify / resume") } else { t("Download") },
                    false,
                    Action::Download(i),
                    p,
                    cx,
                );
                let delete = Self::action_button(
                    SharedString::from(format!("agent-delete-{i}")),
                    "trash",
                    t("Delete / reclaim disk space"),
                    false,
                    Action::Delete(i),
                    p,
                    cx,
                );
                rows.push(
                    div()
                        .relative()
                        .clip_rounded()
                        .children(fill::layer(&visual, rtl, p))
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .px(px(GROUP_ROW_PAD_X_PX))
                                .py(px(GROUP_ROW_PAD_Y_PX))
                                .row()
                                .flex_wrap()
                                .items_center()
                                .gap(px(SPACE_12_PX))
                                .child(model_seat(model.icon, installed, p))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(DIM_170_PX))
                                        .row()
                                        .flex_col()
                                        .gap(px(SPACE_4_PX))
                                        .child(
                                            div()
                                                .text_size(px(TEXT_14_5_PX))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(p.on_surface.hsla())
                                                .child(model.title),
                                        )
                                        .child(
                                            div()
                                                .row()
                                                .flex_wrap()
                                                .items_center()
                                                .gap(px(SPACE_6_PX))
                                                .text_size(px(TEXT_12_PX))
                                                .font_features(mandara_ui::fonts::tabular_nums())
                                                .text_color(p.on_surface_variant.hsla())
                                                .child(size)
                                                .child(model.license),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .max_w_full()
                                        .row()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(SPACE_8_PX))
                                        .children(percent.map(|pct| expressive::badge(pct, p.primary_container, p.primary)))
                                        .child(pill)
                                        .child(download)
                                        .child(delete),
                                ),
                        )
                        .into_any_element(),
                );
            }
        }
        if let Some(error) = self.error.as_ref().filter(|_| !self.error_in_bench) {
            rows.push(grouped::notice_row("alert", p.urgent_coral, t("Failed"), error.clone(), p));
        }
        let trailing = if self.models_loaded {
            vec![expressive::badge(
                format!("{installed_count} / {}", models::ALL.len()),
                p.surface_container_high,
                p.on_surface_variant,
            )]
        } else {
            Vec::new()
        };
        div()
            .row()
            .flex_col()
            .gap(px(GROUP_HEADER_GAP_PX))
            .child(section_head("cpu", t("Models"), trailing, p))
            .child(grouped::group(rows, true, p))
            .into_any_element()
    }

    /// The prompt composer and its transcript: request, retrieval, compiled
    /// commands (copyable), the exact payload and any refusal.
    fn bench_section(&mut self, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let produced = self.produced.clone();
        let matches = self.matches.clone();
        let preview = self.preview.clone();
        let payload = self.payload.clone();
        let error = self.error.clone().filter(|_| self.error_in_bench);
        let last_query = self.last_query.clone();
        let active = self.active;
        let copied = self.copied;
        let mono = mandara_ui::fonts::fonts(cx).mono.clone();
        let focus = p.primary_container.hsla();
        let run = button("agent-run", "play", t("Run"), true, p)
            .tab_index(0)
            .focus_visible(move |style| style.bg(focus))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.run_bench(cx)))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") && !event.keystroke.modifiers.modified() {
                    this.run_bench(cx);
                    cx.stop_propagation();
                }
            }));
        let composer = div()
            .rounded(px(SHAPE_XL_PX))
            .bg(p.surface_container_high.hsla())
            .p(px(SPACE_12_PX))
            .pad_start(px(SPACE_16_PX))
            .row()
            .items_end()
            .gap(px(SPACE_10_PX))
            .child(div().flex_1().min_w(px(0.0)).py(px(SPACE_10_PX)).child(self.input.clone()))
            .child(run);
        let state = if active {
            Some(status_pill("refresh", t("Running"), p.primary, p))
        } else if last_query.is_some() && produced.is_empty() && error.is_none() {
            let (glyph, label, tone) = if matches.is_empty() {
                ("search", t("No matches"), p.warning_amber)
            } else {
                ("alert", t("Unavailable"), p.warning_amber)
            };
            Some(status_pill(glyph, label, tone, p))
        } else if !produced.is_empty() {
            Some(status_pill("check", t("Ready"), p.success_emerald, p))
        } else {
            None
        };
        let mut transcript = div().row().flex_col().gap(px(SPACE_10_PX));
        if let Some(query) = &last_query {
            transcript = transcript.child(
                div()
                    .rounded(px(SHAPE_LG_PX))
                    .bg(p.surface_container_high.with_alpha(ALPHA_60).hsla())
                    .px(px(SPACE_12_PX))
                    .py(px(SPACE_10_PX))
                    .row()
                    .items_start()
                    .gap(px(SPACE_8_PX))
                    .child(icon("quote", ICON_13_PX, p.on_surface_variant))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(TEXT_12_5_PX))
                            .text_color(p.on_surface_variant.hsla())
                            .child(mandara_ui::bidi::paragraph(query.clone())),
                    ),
            );
            if let Some(state) = state {
                transcript = transcript.child(div().row().items_center().gap(px(SPACE_8_PX)).child(state));
            }
            if !preview.is_empty() {
                transcript = transcript.child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(SPACE_6_PX))
                        .text_size(px(TEXT_11_5_PX))
                        .text_color(p.on_surface_variant.hsla())
                        .child(icon("clock", ICON_12_PX, p.on_surface_variant))
                        .child(preview),
                );
            }
            if !matches.is_empty() {
                let mut list = div().row().flex_col();
                for m in &matches {
                    list = list.child(
                        div()
                            .px(px(SPACE_12_PX))
                            .py(px(SPACE_8_PX))
                            .row()
                            .items_center()
                            .gap(px(SPACE_10_PX))
                            .child(icon("terminal", ICON_13_PX, p.on_surface_variant))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .font_family(mono.clone())
                                    .text_size(px(TEXT_12_PX))
                                    .child(m.command.path.clone()),
                            )
                            .child(expressive::badge(format!("{:.3}", m.score), p.surface_container_high, p.on_surface_variant)),
                    );
                }
                transcript = transcript.child(
                    div()
                        .row()
                        .flex_col()
                        .gap(px(SPACE_6_PX))
                        .child(
                            div()
                                .row()
                                .items_center()
                                .gap(px(SPACE_6_PX))
                                .child(
                                    div()
                                        .text_size(px(M3_EYEBROW_PX))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.primary.hsla())
                                        .child(t("Results")),
                                )
                                .child(expressive::badge(format!("{}", matches.len()), p.primary_container, p.primary)),
                        )
                        .child(div().rounded(px(SHAPE_LG_PX)).bg(p.surface_container_low.hsla()).py(px(SPACE_6_PX)).row().flex_col().child(list)),
                );
            }
            for (i, line) in produced.iter().enumerate() {
                let copied = copied == Some(i);
                let text = line.clone();
                transcript = transcript.child(
                    div()
                        .rounded(px(SHAPE_LG_PX))
                        .bg(p.surface_container_low.hsla())
                        .p(px(SPACE_12_PX))
                        .row()
                        .items_center()
                        .gap(px(SPACE_10_PX))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .font_family(mono.clone())
                                .text_size(px(TEXT_12_5_PX))
                                .text_color(p.on_surface.hsla())
                                .text_left()
                                .child(text.clone()),
                        )
                        .child(
                            button(
                                SharedString::from(format!("agent-copy-{i}")),
                                if copied { "check" } else { "copy" },
                                if copied { t("Copied") } else { t("Copy") },
                                false,
                                p,
                            )
                            .tab_index(0)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.copy(i, text.clone(), cx))),
                        ),
                );
            }
            if !payload.is_empty() {
                transcript = transcript.child(
                    div()
                        .row()
                        .flex_col()
                        .gap(px(SPACE_6_PX))
                        .child(
                            div()
                                .text_size(px(M3_EYEBROW_PX))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.primary.hsla())
                                .child(t("Output")),
                        )
                        .child(
                            div()
                                .rounded(px(SHAPE_LG_PX))
                                .bg(p.surface_container_low.hsla())
                                .p(px(SPACE_12_PX))
                                .font_family(mono.clone())
                                .text_size(px(TEXT_11_PX))
                                .text_color(p.on_surface_variant.hsla())
                                .text_left()
                                .child(payload),
                        ),
                );
            }
            if let Some(error) = error {
                transcript = transcript.child(
                    div()
                        .rounded(px(SHAPE_LG_PX))
                        .bg(p.urgent_coral.with_alpha(ALPHA_10).hsla())
                        .p(px(SPACE_12_PX))
                        .row()
                        .items_start()
                        .gap(px(SPACE_8_PX))
                        .child(status_pill("alert", t("Failed"), p.urgent_coral, p))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_size(px(TEXT_12_5_PX))
                                .line_height(px(LEADING_17_PX))
                                .text_color(p.on_surface.hsla())
                                .child(mandara_ui::bidi::paragraph(error)),
                        ),
                );
            }
        } else {
            transcript = transcript.child(empty_state(
                "terminal",
                t("Try a shell command…"),
                t("Enter a prompt to inspect retrieval and the exact payload. Tests never execute commands."),
                p,
            ));
        }
        card(p)
            .gap(px(SPACE_14_PX))
            .child(composer)
            .child(transcript)
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_8_PX))
                    .child(Self::action_button("agent-purge", "memory", t("Purge agent from RAM now"), false, Action::Purge, p, cx)),
            )
            .into_any_element()
    }
}

impl Render for AgentPage {
    /// Lay out the hero, the model rows and the bench; cancel work when hidden.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.visibility.is_none() {
            let weak = cx.weak_entity();
            self.visibility = Some(window.observe_window_visibility(move |_, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if !window.is_visible() {
                        this.purge(cx);
                        this.download = None;
                        this.download_task = None;
                        this.observed = [Observed::Idle; 3];
                    } else {
                        cx.notify();
                    }
                });
            }));
        }
        let p = mandara_core::frame_palette(window, cx);
        let cfg = config(cx).read(cx).snapshot();
        let count = cx.global::<mandara_plugins::PluginRegistry>().commands.all().len();
        let compiler = if cfg.launcher.agent.engine == mandara_config::agent::AgentEngine::Qwen { 2 } else { 1 };
        let hero = self.hero(&cfg, compiler, count, &p, cx);
        let models = self.models_section(&cfg, &p, window, cx);
        let bench = self.bench_section(&p, cx);
        div()
            .row()
            .flex_col()
            .gap(px(GROUP_SECTION_GAP_PX))
            .child(hero)
            .child(models)
            .child(bench)
    }
}

impl StudioView {
    /// Create the page lazily and prepend its declarative settings controls.
    pub(super) fn agent_page(&mut self, cfg: &mandara_config::ShellConfig, p: &mandara_theme::MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.rows(registry::in_section(Section::AiShellAgent), cfg, p, cx);
        let page = self.agent_page.get_or_insert_with(|| cx.new(AgentPage::new)).clone();
        div().row().flex_col().gap(px(SPACE_16_PX)).child(rows).child(page).into_any_element()
    }
}

// ── Small building blocks ──────────────────────────────────────────────────

/// One compiled action in readable form: the command path, then its
/// arguments as `name=value`.
fn action_line(action: &agent::catalog::Action) -> String {
    let mut line = action.command.clone();
    for (name, value) in &action.args {
        let value = match value {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        line.push(' ');
        line.push_str(name);
        line.push('=');
        line.push_str(&value);
    }
    line
}

/// A section header: a seated glyph, the title and any trailing pills.
fn section_head(glyph: &'static str, title: impl Into<SharedString>, trailing: Vec<AnyElement>, p: &MandaraPalette) -> AnyElement {
    div()
        .px(px(SPACE_4_PX))
        .row()
        .items_center()
        .gap(px(SPACE_8_PX))
        .child(
            div()
                .flex_none()
                .size(px(SECTION_SEAT_PX))
                .rounded(px(SHAPE_SM_PX))
                .bg(p.primary_container.hsla())
                .row()
                .items_center()
                .justify_center()
                .child(icon(glyph, ICON_15_PX, p.primary)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(M3_TITLE_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.on_surface.hsla())
                .child(title.into()),
        )
        .children(trailing)
        .into_any_element()
}

/// A model row's glyph tile: the accent container once installed.
fn model_seat(glyph: &'static str, installed: bool, p: &MandaraPalette) -> gpui::Div {
    let (bg, fg) = if installed {
        (p.primary_container, p.primary)
    } else {
        (p.surface_container_high, p.on_surface_variant)
    };
    div()
        .flex_none()
        .size(px(MODEL_SEAT_PX))
        .rounded(px(SHAPE_MD_PX))
        .bg(bg.hsla())
        .row()
        .items_center()
        .justify_center()
        .child(icon(glyph, ICON_22_PX, fg))
}

/// A tonal state pill with its glyph: the page's state marker.
fn status_pill(glyph: &'static str, label: impl Into<SharedString>, tone: Color, p: &MandaraPalette) -> AnyElement {
    div()
        .h(px(M3_BADGE_H_PX + SPACE_8_PX))
        .px(px(SPACE_10_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(SPACE_6_PX))
        .bg(tone.with_alpha(ALPHA_14).hsla())
        .text_color(p.on_surface.hsla())
        .text_size(px(M3_LABEL_PX))
        .font_weight(FontWeight::MEDIUM)
        .child(icon(glyph, ICON_13_PX, tone))
        .child(label.into())
        .into_any_element()
}

/// A quiet "still reading" row: a seat, then what is being read.
fn loading_row(label: impl Into<SharedString>, glyph: &'static str, p: &MandaraPalette) -> AnyElement {
    div()
        .w_full()
        .px(px(GROUP_ROW_PAD_X_PX))
        .py(px(SPACE_16_PX))
        .row()
        .items_center()
        .gap(px(SPACE_12_PX))
        .child(
            div()
                .size(px(DIM_32_PX))
                .flex_none()
                .rounded(px(SHAPE_SM_PX))
                .bg(p.surface_container_high.hsla())
                .row()
                .items_center()
                .justify_center()
                .child(icon(glyph, ICON_16_PX, p.on_surface_variant)),
        )
        .child(div().text_size(px(TEXT_12_5_PX)).text_color(p.on_surface_variant.hsla()).child(label.into()))
        .into_any_element()
}

/// A designed empty state: a tonal seat, the title and one line on what will
/// appear here.
fn empty_state(glyph: &'static str, title: impl Into<SharedString>, hint: impl Into<SharedString>, p: &MandaraPalette) -> AnyElement {
    div()
        .w_full()
        .px(px(SPACE_20_PX))
        .py(px(SPACE_24_PX))
        .row()
        .flex_col()
        .items_center()
        .gap(px(SPACE_8_PX))
        .child(
            div()
                .size(px(HERO_SEAT_PX))
                .flex_none()
                .rounded_full()
                .bg(p.primary_container.hsla())
                .row()
                .items_center()
                .justify_center()
                .child(icon(glyph, ICON_24_PX, p.primary)),
        )
        .child(
            div()
                .text_size(px(M3_TITLE_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .text_center()
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(TEXT_MEASURE_PX))
                .text_center()
                .text_size(px(TEXT_12_5_PX))
                .line_height(px(LEADING_17_PX))
                .text_color(p.on_surface_variant.hsla())
                .child(mandara_ui::bidi::paragraph(hint)),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn required_downloads_have_a_router_and_one_compiler() {
        assert_eq!(models::ALL[0].id, models::ROUTER.id);
        assert_eq!(models::ALL[1].id, models::FUNCTION_GEMMA.id);
        assert_eq!(models::ALL[2].id, models::QWEN.id);
    }
}
