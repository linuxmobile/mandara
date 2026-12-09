//! App installer plugin (`app-installer`): install apps by dropping files
//! on Mandara or picking them — AppImages, Flatpak bundles / refs,
//! portable archives and native packages — through
//! [`mandara_services::app_install`], with a chromatic-glass confirmation
//! card and a progress pill on the `mandara-installer` layer surface
//! ([`crate::installer_overlay`]).
//!
//! # Public API (for the dock, Studio, the launcher)
//!
//! * [`accepts`]`(path) -> bool` — cheap magic-byte sniff (reads one
//!   page; nothing decompressed or run). Use it to decide whether a drag
//!   gets the "Drop to install" glow.
//! * [`install`]`(paths, origin, cx)` — queue files for installation
//!   ([`InstallOrigin::Dock`] / `Studio` / `Command` / `Launcher`). Each
//!   file becomes a [`Job`]: inspected in the background, then confirmed
//!   on the card (or installed straight away when the plugin's settings
//!   allow), installed, integrated. Does nothing but post an error when
//!   the plugin is switched off.
//! * [`queue`]`(cx) -> Entity<InstallQueue>` — observe it for progress:
//!   [`InstallQueue::jobs`] lists [`Job`]s with `id`, `app_id` /
//!   `desktop_id` (known once inspected / installed), `name`, `icon` (an
//!   image path), [`Job::progress`] (0..1), `phase`
//!   ([`Phase`]: inspect → confirm → install → integrate → done / failed
//!   / cancelled) and `result`. Finished jobs stay listed for
//!   [`JOB_LINGER`] so a dock can play its own finish animation.
//! * [`crate::installer_overlay::drop_zone`] — wraps any element so an
//!   installable file dragged over it glows "Drop to install" and dropping
//!   installs it (respects reduce motion).
//!
//! Once installed, the pill offers to move the file to the Trash
//! ([`Cleanup`], `after_install = "ask"`, the default).
//!
//! Commands: `apps install <path…> [--yes] [--no-path-shim] [--dry-run]`,
//! `apps jobs`, `apps jobs cancel <id>`, `apps jobs trash-file <id>`; `apps installed --by-mandara`
//! lists what this plugin installed. Settings
//! (`[plugins.settings.app-installer]`, Studio → Plugins → App installer):
//! `install_dir`, `path_shims`, `confirm_rootless`, `flatpak_scope`,
//! `allow_native`, `after_install`, `notify`.
//!
//! Panel (`app-installer`): the install queue as an app list. The hero holds
//! the search pill, the source summary and the selected job's one action;
//! grouped tonal rows carry each job's state, a real meter and percentage
//! while installing, a check when installed and the reason when it failed.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext as _, Div, Entity, FontWeight, Global, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, StatefulInteractiveElement as _, Styled, StyledImage as _, div,
    prelude::FluentBuilder as _, px, size,
};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry};
use mandara_services::app_install::{self as engine, Choices, InstallEnv, InstallSettings, Outcome, Phase, Plan, Progress};
use mandara_services::app_uninstall::SystemRunner;
use mandara_theme::{Color, MandaraPalette};
use serde_json::{Value, json};

pub use mandara_services::app_install::Phase as JobPhase;

use super::extras::search_box;
use super::panel_fx::{empty_state, meter, percent_text};
use super::{fn_view, follow};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{alpha, reveal, text, tokens};
use crate::state::config;
use crate::text_field::TextField;

pub const ID: &str = "app-installer";

/// Finished jobs stay in the queue this long (dock rings, the pill).
pub const JOB_LINGER: Duration = Duration::from_secs(8);
/// Failed jobs stay until closed, or this long.
const FAILED_LINGER: Duration = Duration::from_secs(60);
/// A finished job offering to trash its file stays long enough to decide.
const OFFER_LINGER: Duration = Duration::from_secs(20);
/// Preview files older than this are stale (a crash or a hidden job left
/// them); the first install of a session sweeps them.
const PREVIEW_MAX_AGE: Duration = Duration::from_secs(60 * 60);
/// The stale-preview sweep ran this session.
static PREVIEWS_PRUNED: AtomicBool = AtomicBool::new(false);
/// Progress updates smaller than this aren't forwarded to the UI.
const PROGRESS_STEP: f32 = 0.004;
/// `apps install` flags.
const FLAG_YES: &str = "--yes";
const FLAG_NO_SHIM: &str = "--no-path-shim";
const FLAG_DRY_RUN: &str = "--dry-run";
const INSTALL_FLAGS: &[&str] = &[FLAG_YES, FLAG_NO_SHIM, FLAG_DRY_RUN];

/// Where an install was started.
#[derive(Copy, Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallOrigin {
    Dock,
    Studio,
    Command,
    Launcher,
}

/// How a job runs (from `apps install` flags).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct JobOptions {
    /// Skip the confirmation (blocked plans still fail).
    pub yes: bool,
    pub no_path_shim: bool,
    pub dry_run: bool,
}

/// The installed-from file, once the app is installed.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cleanup {
    /// Nothing to offer (not installed, kept by the settings, a dry run).
    #[default]
    None,
    /// "Move to Trash" is offered.
    Offered,
    Trashing,
    /// In the Trash (asked for, or by the `trash` setting).
    Trashed,
    Failed(String),
}

/// One file being installed.
#[derive(Clone)]
pub struct Job {
    pub id: u64,
    pub origin: InstallOrigin,
    pub path: PathBuf,
    /// The file name until the app's own name is known.
    pub name: String,
    pub app_id: Option<String>,
    /// Desktop id (without `.desktop`) once installed.
    pub desktop_id: Option<String>,
    /// The app's icon (an image file).
    pub icon: Option<PathBuf>,
    /// `AppImage`, `Flatpak`, `Portable`, `Native (Pacman)`.
    pub badge: String,
    pub phase: Phase,
    /// 0..1 (`None`: no total known yet — draw an indeterminate ring).
    pub fraction: Option<f32>,
    pub plan: Option<Rc<Plan>>,
    pub choices: Choices,
    pub result: Option<Result<Outcome, String>>,
    pub options: JobOptions,
    /// The pill was hidden: completion is announced by a notification.
    pub background: bool,
    /// Files queued together share a batch.
    pub batch: u64,
    /// Waiting on the queue sheet (several files dropped at once).
    pub batched: bool,
    /// "Install all" before this one was inspected: install once planned.
    pub install_when_ready: bool,
    /// Pin the installed app to the dock (on by default from the dock).
    pub keep_in_dock: bool,
    /// When installing started (the progress pill's elapsed time).
    pub started_at: Option<Instant>,
    /// What happens to the installed-from file.
    pub cleanup: Cleanup,
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) finished_at: Option<Instant>,
}

impl Job {
    /// 0..1 progress for rings (indeterminate counts as 0).
    pub fn progress(&self) -> f32 {
        match self.phase {
            Phase::Done => 1.0,
            _ => self.fraction.unwrap_or(0.0),
        }
    }

    pub fn finished(&self) -> bool {
        self.phase.finished()
    }

    /// Time spent installing so far (or in all, once finished).
    pub fn elapsed(&self) -> Duration {
        match (self.started_at, self.finished_at) {
            (Some(s), Some(f)) => f.saturating_duration_since(s),
            (Some(s), None) => s.elapsed(),
            _ => Duration::ZERO,
        }
    }

    /// Whether a decision or inspection is still ahead of it.
    fn pending(&self) -> bool {
        matches!(self.phase, Phase::Inspect | Phase::Confirm)
    }

    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "origin": self.origin,
            "file": self.path,
            "name": self.name,
            "app_id": self.app_id,
            "desktop_id": self.desktop_id,
            "format": self.badge,
            "phase": self.phase,
            "progress": self.progress(),
            "error": self.result.as_ref().and_then(|r| r.as_ref().err()),
            "outcome": self.result.as_ref().and_then(|r| r.as_ref().ok()),
            "cleanup": self.cleanup,
            "plan": self.plan.as_deref().map(plan_json),
        })
    }
}

fn plan_json(p: &Plan) -> Value {
    json!({
        "app": p.inspection,
        "format": p.badge(),
        "rootless": p.rootless,
        "needs_password": p.needs_password,
        "target": p.target,
        "desktop_id": p.desktop_id,
        "path_command": p.shim,
        "command": p.command,
        "simulation": p.native.as_ref().map(|n| &n.simulation),
        "duplicate": p.duplicate,
        "blockers": p.blockers,
        "warnings": p.warnings,
        "steps": p.steps,
        "needs_confirmation": p.confirm,
    })
}

/// Every install job, newest last.
#[derive(Default)]
pub struct InstallQueue {
    jobs: Vec<Job>,
    next_id: u64,
    next_batch: u64,
}

/// What the installer surface shows.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Sheet {
    /// The queue sheet for files dropped together (a batch id).
    Queue(u64),
    /// One job's confirmation, or its failure.
    Card(u64),
    /// The progress / finished pill.
    Pill(u64),
    Nothing,
}

/// The surface's state machine: a batch waiting on the queue sheet comes
/// first, then the first job needing a decision (or showing a failure),
/// then the newest running job, else the newest finished one.
pub fn sheet(jobs: &[Job]) -> Sheet {
    if let Some(j) = jobs.iter().find(|j| j.batched && !j.background && j.pending()) {
        return Sheet::Queue(j.batch);
    }
    if let Some(j) = jobs.iter().find(|j| !j.background && (j.phase == Phase::Confirm || j.phase == Phase::Failed)) {
        return Sheet::Card(j.id);
    }
    let visible: Vec<&Job> = jobs.iter().filter(|j| !j.background && j.phase != Phase::Confirm).collect();
    visible.iter().rev().find(|j| !j.finished()).or(visible.last()).map_or(Sheet::Nothing, |j| Sheet::Pill(j.id))
}

impl InstallQueue {
    pub fn jobs(&self) -> &[Job] {
        &self.jobs
    }

    pub fn job(&self, id: u64) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }

    fn job_mut(&mut self, id: u64) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    /// The first job waiting for a decision.
    pub fn confirming(&self) -> Option<&Job> {
        self.jobs.iter().find(|j| j.phase == Phase::Confirm || (j.phase == Phase::Failed && !j.background && j.plan.is_some()))
    }

    /// What the installer surface shows ([`sheet`]).
    pub fn sheet(&self) -> Sheet {
        sheet(&self.jobs)
    }

    /// A batch's jobs, in drop order.
    pub fn batch(&self, batch: u64) -> impl Iterator<Item = &Job> {
        self.jobs.iter().filter(move |j| j.batch == batch)
    }

    /// Jobs the pill shows (not hidden, not waiting for a decision).
    pub fn visible(&self) -> impl Iterator<Item = &Job> {
        self.jobs.iter().filter(|j| !j.background && j.phase != Phase::Confirm)
    }
}

struct GlobalQueue(Entity<InstallQueue>);
impl Global for GlobalQueue {}

/// The shared install queue (created on first use).
pub fn queue(cx: &mut App) -> Entity<InstallQueue> {
    if let Some(q) = cx.try_global::<GlobalQueue>() {
        return q.0.clone();
    }
    let q = cx.new(|_| InstallQueue::default());
    cx.set_global(GlobalQueue(q.clone()));
    q
}

/// The queue, when one exists (read-only callers).
pub fn queue_ref(cx: &App) -> Option<Entity<InstallQueue>> {
    cx.try_global::<GlobalQueue>().map(|q| q.0.clone())
}

/// Cheap: whether `path` is a file the installer takes (magic bytes).
pub fn accepts(path: &Path) -> bool {
    engine::accepts(path)
}

/// Queues `paths` for installation (see the module docs).
pub fn install(paths: Vec<PathBuf>, origin: InstallOrigin, cx: &mut App) {
    start(paths, origin, JobOptions::default(), None, cx);
}

fn settings(cx: &App) -> InstallSettings {
    InstallSettings::from_plugins(&config(cx).read(cx).get().plugins)
}

fn plugin_on(cx: &App) -> bool {
    let cfg = config(cx).read(cx).get();
    cx.try_global::<PluginRegistry>().is_none_or(|r| r.is_enabled(ID, &cfg.plugins))
}

/// Starts jobs; returns their ids. `reply` gets one JSON answer (CLI): the
/// queued job ids at once, or — for dry runs — the plans.
fn start(paths: Vec<PathBuf>, origin: InstallOrigin, options: JobOptions, reply: Option<async_channel::Sender<Result<String, String>>>, cx: &mut App) -> Vec<u64> {
    if !plugin_on(cx) {
        let msg = t("The App Installer plugin is off: turn it on in Studio → Plugins").to_string();
        post(t("App installer"), msg.clone(), String::new(), cx);
        if let Some(r) = reply {
            let _ = r.try_send(Err(msg));
        }
        return Vec::new();
    }
    if options.dry_run {
        dry_run(paths, reply, cx);
        return Vec::new();
    }
    // First use this session: sweep stale previews, off the UI thread.
    if !PREVIEWS_PRUNED.swap(true, Ordering::Relaxed) {
        let settings = settings(cx);
        cx.background_spawn(async move {
            let gone = engine::prune_previews(&InstallEnv::current(&settings), PREVIEW_MAX_AGE);
            if gone > 0 {
                tracing::debug!("installer: removed {gone} stale previews");
            }
        })
        .detach();
    }
    let q = queue(cx);
    let mut ids = Vec::new();
    let batched = paths.len() > 1 && !options.yes;
    let batch = q.update(cx, |q, _| {
        q.next_batch += 1;
        q.next_batch
    });
    for path in paths {
        let id = q.update(cx, |q, cx| {
            q.next_id += 1;
            let id = q.next_id;
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            q.jobs.push(Job {
                id,
                origin,
                path: path.clone(),
                name,
                app_id: None,
                desktop_id: None,
                icon: None,
                badge: String::new(),
                phase: Phase::Inspect,
                fraction: None,
                plan: None,
                choices: Choices::default(),
                result: None,
                options,
                background: false,
                batch,
                batched,
                install_when_ready: false,
                keep_in_dock: origin == InstallOrigin::Dock,
                started_at: None,
                cleanup: Cleanup::None,
                cancel: Arc::new(AtomicBool::new(false)),
                finished_at: None,
            });
            cx.notify();
            id
        });
        ids.push(id);
        inspect(id, path, cx);
    }
    // Answer at once so the CLI never waits on a confirmation.
    if let Some(r) = reply {
        let jobs: Vec<Value> = ids.iter().filter_map(|id| q.read(cx).job(*id)).map(|j| json!({ "id": j.id, "file": j.path })).collect();
        let _ = r.try_send(Ok(serde_json::to_string_pretty(&json!({ "queued": jobs, "next": "mandara msg apps jobs" })).unwrap_or_default()));
    }
    crate::installer_overlay::ensure_open(cx);
    ids
}

/// `--dry-run`: the plans, nothing queued or installed.
fn dry_run(paths: Vec<PathBuf>, reply: Option<async_channel::Sender<Result<String, String>>>, cx: &mut App) {
    let settings = settings(cx);
    let task = cx.background_spawn(async move {
        let env = InstallEnv::current(&settings);
        let plans: Vec<Value> = paths
            .iter()
            .map(|p| match engine::plan(p, &settings, &env, &SystemRunner) {
                Ok(plan) => {
                    let choices = Choices { dry_run: true, ..plan.default_choices.clone() };
                    let outcome = engine::execute(&plan, &choices, &env, &SystemRunner, &|_| {}, &AtomicBool::new(false));
                    json!({ "file": p, "plan": plan_json(&plan), "would": outcome.ok() })
                }
                Err(e) => json!({ "file": p, "error": e }),
            })
            .collect();
        serde_json::to_string_pretty(&Value::Array(plans)).unwrap_or_default()
    });
    cx.spawn(async move |_| {
        let text = task.await;
        if let Some(r) = reply {
            let _ = r.send(Ok(text)).await;
        }
    })
    .detach();
}

fn inspect(id: u64, path: PathBuf, cx: &mut App) {
    let settings = settings(cx);
    let task = cx.background_spawn(async move {
        let env = InstallEnv::current(&settings);
        engine::plan(&path, &settings, &env, &SystemRunner)
    });
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| on_planned(id, result, cx));
    })
    .detach();
}

fn on_planned(id: u64, result: Result<Plan, String>, cx: &mut App) {
    let q = queue(cx);
    let Some(job) = q.read(cx).job(id).cloned().filter(|j| !j.cancel.load(Ordering::Relaxed)) else {
        // Cancelled (or gone) while inspecting: its previews aren't needed.
        if let Ok(plan) = &result {
            delete_previews(preview_paths(&plan.inspection), cx);
        }
        return;
    };
    let plan = match result {
        Ok(p) => p,
        Err(e) => return finish(id, Err(e), cx),
    };
    let blocked = plan.blockers.first().cloned();
    // "Install all" counts as the confirmation; a batch otherwise waits.
    let auto = job.options.yes || job.install_when_ready || (!plan.confirm && !job.batched);
    let plan = Rc::new(plan);
    q.update(cx, |q, cx| {
        if let Some(j) = q.job_mut(id) {
            j.name = plan.inspection.name.clone();
            j.app_id = Some(plan.inspection.id.clone());
            j.desktop_id = plan.desktop_id.clone();
            j.icon = plan.inspection.icon_file.clone().or_else(|| plan.desktop_id.as_deref().and_then(crate::apps::find_icon));
            j.badge = plan.badge();
            j.choices = Choices { path_shim: plan.default_choices.path_shim && !j.options.no_path_shim && plan.shim.as_ref().is_some_and(|s| s.conflict.is_none()), dry_run: j.options.dry_run, ..plan.default_choices.clone() };
            j.plan = Some(plan.clone());
            j.phase = Phase::Confirm;
        }
        cx.notify();
    });
    match blocked {
        // A blocked file from the CLI fails; on screen the card explains.
        Some(why) if job.options.yes => finish(id, Err(why), cx),
        Some(_) => {}
        None if auto => run(id, cx),
        None => {}
    }
    crate::installer_overlay::ensure_open(cx);
}

/// Sets a job's choices from the card.
pub fn set_choices(id: u64, f: impl FnOnce(&mut Choices), cx: &mut App) {
    queue(cx).update(cx, |q, cx| {
        if let Some(j) = q.job_mut(id) {
            f(&mut j.choices);
        }
        cx.notify();
    });
}

/// The card's Install button.
pub fn confirm(id: u64, cx: &mut App) {
    run(id, cx);
}

/// The queue sheet's "Install all": every ready file in the batch installs
/// (files still being inspected install once ready); files that can't be
/// installed then explain themselves one by one.
pub fn install_all(batch: u64, cx: &mut App) {
    let q = queue(cx);
    let ready: Vec<u64> = q.update(cx, |q, cx| {
        let mut ready = Vec::new();
        for j in q.jobs.iter_mut().filter(|j| j.batch == batch) {
            j.batched = false;
            match j.phase {
                Phase::Inspect => j.install_when_ready = true,
                Phase::Confirm if j.plan.as_ref().is_some_and(|p| p.can_install()) => ready.push(j.id),
                _ => {}
            }
        }
        cx.notify();
        ready
    });
    for id in ready {
        run(id, cx);
    }
}

/// The queue sheet's "Review each": one confirmation card per file.
pub fn review_each(batch: u64, cx: &mut App) {
    queue(cx).update(cx, |q, cx| {
        for j in q.jobs.iter_mut().filter(|j| j.batch == batch) {
            j.batched = false;
        }
        cx.notify();
    });
}

/// The queue sheet's "Cancel": every file of the batch not yet installing.
pub fn cancel_batch(batch: u64, cx: &mut App) {
    let ids: Vec<u64> = queue(cx).read(cx).batch(batch).filter(|j| j.pending()).map(|j| j.id).collect();
    for id in ids {
        cancel(id, cx);
    }
}

/// Takes one file out of the queue sheet to its own card.
pub fn review_one(id: u64, cx: &mut App) {
    queue(cx).update(cx, |q, cx| {
        if let Some(j) = q.job_mut(id) {
            j.batched = false;
        }
        cx.notify();
    });
}

/// The finished card's "Keep in Dock" switch (applied at once).
pub fn set_keep_in_dock(id: u64, on: bool, cx: &mut App) {
    let desktop = queue(cx).update(cx, |q, cx| {
        let j = q.job_mut(id)?;
        j.keep_in_dock = on;
        cx.notify();
        j.desktop_id.clone().filter(|_| j.phase == Phase::Done)
    });
    if let Some(d) = desktop {
        if on { pin_to_dock(&d, cx) } else { unpin_from_dock(&d, cx) }
    }
}

/// Queues a failed job's file again (the failure card's "Try again").
pub fn retry(id: u64, cx: &mut App) {
    let Some(job) = queue(cx).read(cx).job(id).cloned() else { return };
    dismiss(id, cx);
    start(vec![job.path], job.origin, JobOptions { yes: false, ..job.options }, None, cx);
}

/// Cancels a job: before it runs it just goes; while copying it stops at
/// the next chunk and rolls back. Package managers can't be interrupted
/// once polkit said yes.
pub fn cancel(id: u64, cx: &mut App) {
    let q = queue(cx);
    let Some(job) = q.read(cx).job(id).cloned() else { return };
    job.cancel.store(true, Ordering::Relaxed);
    if matches!(job.phase, Phase::Inspect | Phase::Confirm) || job.finished() {
        if !job.finished() {
            finish(id, Err(t("Cancelled").to_string()), cx);
        }
        dismiss(id, cx);
    }
}

/// Removes a finished job (the card's Close).
pub fn dismiss(id: u64, cx: &mut App) {
    let gone = queue(cx).update(cx, |q, cx| {
        let gone: Vec<PathBuf> = q.jobs.iter().filter(|j| j.id == id && j.finished()).filter_map(|j| j.plan.as_ref()).flat_map(|p| preview_paths(&p.inspection)).collect();
        q.jobs.retain(|j| j.id != id || !j.finished());
        cx.notify();
        // Another job of the same app may still show the same files.
        let kept: Vec<PathBuf> = q.jobs.iter().filter_map(|j| j.plan.as_ref()).flat_map(|p| preview_paths(&p.inspection)).collect();
        gone.into_iter().filter(|p| !kept.contains(p)).collect::<Vec<_>>()
    });
    delete_previews(gone, cx);
}

/// An inspection's preview files (icon and screenshots).
fn preview_paths(i: &engine::Inspection) -> Vec<PathBuf> {
    i.icon_file.iter().chain(&i.screenshots).cloned().collect()
}

/// Deletes preview files off the UI thread (only inside the preview folder).
fn delete_previews(paths: Vec<PathBuf>, cx: &mut App) {
    if paths.is_empty() {
        return;
    }
    let settings = settings(cx);
    cx.background_spawn(async move { engine::remove_previews(&paths, &InstallEnv::current(&settings)) }).detach();
}

/// Hides the pill; completion arrives as a notification.
pub fn send_to_background(id: u64, cx: &mut App) {
    queue(cx).update(cx, |q, cx| {
        if let Some(j) = q.job_mut(id) {
            j.background = true;
        }
        cx.notify();
    });
}

#[expect(clippy::large_enum_variant, reason = "one message per install step; nothing to gain from boxing")]
enum Msg {
    Progress(Progress),
    Finished(Result<Outcome, String>),
}

fn run(id: u64, cx: &mut App) {
    let q = queue(cx);
    let Some(job) = q.read(cx).job(id).cloned() else { return };
    let Some(plan) = job.plan.clone().filter(|_| job.phase == Phase::Confirm) else { return };
    let settings = settings(cx);
    q.update(cx, |q, cx| {
        if let Some(j) = q.job_mut(id) {
            j.phase = Phase::Install;
            j.fraction = None;
            j.batched = false;
            j.started_at = Some(Instant::now());
        }
        cx.notify();
    });
    let (tx, rx) = async_channel::unbounded::<Msg>();
    let plan_owned: Plan = (*plan).clone();
    let choices = job.choices.clone();
    let cancel = job.cancel.clone();
    let spawned = std::thread::Builder::new().name("mandara-install".into()).spawn(move || {
        let env = InstallEnv::current(&settings);
        let last = std::cell::Cell::new((Phase::Inspect, -1.0f32));
        let progress = |p: Progress| {
            let f = p.fraction().unwrap_or(-1.0);
            let (phase, prev) = last.get();
            if phase != p.phase || (f - prev).abs() >= PROGRESS_STEP || f >= 1.0 {
                last.set((p.phase, f));
                let _ = tx.send_blocking(Msg::Progress(p));
            }
        };
        let result = engine::execute(&plan_owned, &choices, &env, &SystemRunner, &progress, &cancel);
        let _ = tx.send_blocking(Msg::Finished(result));
    });
    if let Err(e) = spawned {
        return finish(id, Err(e.to_string()), cx);
    }
    cx.spawn(async move |cx| {
        while let Ok(msg) = rx.recv().await {
            let done = matches!(msg, Msg::Finished(_));
            cx.update(|cx| match msg {
                Msg::Progress(p) => queue(cx).update(cx, |q, cx| {
                    if let Some(j) = q.job_mut(id) {
                        j.phase = p.phase;
                        j.fraction = p.fraction();
                    }
                    cx.notify();
                }),
                Msg::Finished(r) => finish(id, r, cx),
            });
            if done {
                break;
            }
        }
    })
    .detach();
}

fn finish(id: u64, result: Result<Outcome, String>, cx: &mut App) {
    let q = queue(cx);
    let cancelled = result.as_ref().err().is_some_and(|e| e == t("Cancelled"));
    let phase = match &result {
        Ok(_) => Phase::Done,
        Err(_) if cancelled => Phase::Cancelled,
        Err(_) => Phase::Failed,
    };
    let offer = settings(cx).offer_cleanup();
    let Some(job) = q.update(cx, |q, cx| {
        let j = q.job_mut(id)?;
        j.phase = phase;
        j.cleanup = match &result {
            Ok(o) if o.trashed_source.is_some() => Cleanup::Trashed,
            Ok(o) if offer && !o.dry_run => Cleanup::Offered,
            _ => Cleanup::None,
        };
        j.fraction = Some(if phase == Phase::Done { 1.0 } else { j.fraction.unwrap_or(0.0) });
        if let Ok(o) = &result {
            j.desktop_id = o.desktop_id.clone().or(j.desktop_id.clone());
            j.app_id = Some(o.id.clone());
            j.name = o.name.clone();
        }
        j.result = Some(result.clone());
        j.finished_at = Some(Instant::now());
        cx.notify();
        Some(j.clone())
    }) else {
        return;
    };
    if phase == Phase::Done
        && job.keep_in_dock
        && let Some(d) = &job.desktop_id
    {
        pin_to_dock(d, cx);
    }
    let s = settings(cx);
    if s.notify && !cancelled && (job.background || job.origin == InstallOrigin::Command) {
        match &result {
            Ok(o) => post(t("App installer"), tf("{app} is installed", &[("app", &o.name)]), t("Find it in your apps").to_string(), cx),
            Err(e) => post(t("App installer"), tf("Couldn't install {app}", &[("app", &job.name)]), e.clone(), cx),
        }
    } else if phase == Phase::Done {
        // No notification (and so no chime): the "Finished" sound.
        crate::alerts::play_sound(mandara_services::sounds::SoundEvent::Complete, cx);
    }
    // Finished jobs leave the queue after a while (failed ones on screen
    // wait to be closed).
    let linger = match (phase, &job.cleanup) {
        (Phase::Failed, _) => FAILED_LINGER,
        (_, Cleanup::Offered) => OFFER_LINGER,
        _ => JOB_LINGER,
    };
    cx.spawn(async move |cx| {
        cx.background_executor().timer(linger).await;
        cx.update(|cx| dismiss(id, cx));
    })
    .detach();
    crate::installer_overlay::ensure_open(cx);
}

/// The finished pill's "Move to Trash": moves the file the app was
/// installed from to the Trash, off the UI thread.
pub fn trash_installed_file(id: u64, cx: &mut App) -> Result<(), String> {
    let q = queue(cx);
    let path = q.update(cx, |q, cx| {
        let j = q.job_mut(id).ok_or_else(|| tf("No install job {id}", &[("id", &id)]))?;
        if j.phase != Phase::Done || matches!(j.cleanup, Cleanup::Trashing | Cleanup::Trashed) || was_dry_run(j) {
            return Err(tf("Job {id} has no file left to move to the Trash", &[("id", &id)]));
        }
        j.cleanup = Cleanup::Trashing;
        cx.notify();
        Ok(j.path.clone())
    })?;
    let settings = settings(cx);
    let task = cx.background_spawn(async move { engine::trash_installed_file(&path, &InstallEnv::current(&settings)) });
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| {
            queue(cx).update(cx, |q, cx| {
                if let Some(j) = q.job_mut(id) {
                    j.cleanup = match result {
                        Ok(_) => Cleanup::Trashed,
                        Err(e) => Cleanup::Failed(e),
                    };
                }
                cx.notify();
            });
        });
    })
    .detach();
    Ok(())
}

/// Whether a finished job was only a dry run.
pub(crate) fn was_dry_run(j: &Job) -> bool {
    j.result.as_ref().is_some_and(|r| r.as_ref().is_ok_and(|o| o.dry_run))
}

fn post(app: &str, summary: String, body: String, cx: &mut App) {
    super::notifications::send(cx, mandara_services::NotificationCommand::Post { app: app.into(), icon: "download".into(), summary, body });
}

/// Opens an installed app by desktop id.
pub fn open_app(desktop_id: &str, cx: &mut App) -> Result<(), String> {
    let options = config(cx).read(cx).get().launcher.launch.clone();
    let app = crate::apps::discover().into_iter().find(|a| a.id == desktop_id || a.id.trim_end_matches(".desktop") == desktop_id).ok_or_else(|| tf("No installed app {id}", &[("id", &desktop_id)]))?;
    crate::apps::launch_with(&app, None, &options)
}

/// Pins an app to the dock.
pub fn pin_to_dock(desktop_id: &str, cx: &mut App) {
    let id = desktop_id.trim_end_matches(".desktop").to_string();
    crate::state::update_config(cx, move |c| {
        if !c.dock.pinned.iter().any(|p| p == &id) {
            c.dock.pinned.push(id);
        }
    });
}

/// Takes an app off the dock.
pub fn unpin_from_dock(desktop_id: &str, cx: &mut App) {
    let id = desktop_id.trim_end_matches(".desktop").to_string();
    crate::state::update_config(cx, move |c| c.dock.pinned.retain(|p| p != &id));
}

/// `[paths…, flags…]` → paths and options.
fn parse_install_args(words: &[String]) -> Result<(Vec<PathBuf>, JobOptions), String> {
    let mut options = JobOptions::default();
    let mut paths = Vec::new();
    for w in words {
        match w.as_str() {
            FLAG_YES => options.yes = true,
            FLAG_NO_SHIM => options.no_path_shim = true,
            FLAG_DRY_RUN => options.dry_run = true,
            f if f.starts_with("--") => return Err(tf("Unknown option {option}; expected {options}", &[("option", &f), ("options", &INSTALL_FLAGS.join(", "))])),
            p => paths.push(PathBuf::from(p)),
        }
    }
    if paths.is_empty() {
        return Err(t("Name at least one file to install").to_string());
    }
    if let Some(rel) = paths.iter().find(|p| !p.is_absolute()) {
        return Err(tf("Use an absolute path: {path}", &[("path", &rel.display())]));
    }
    if let Some(missing) = paths.iter().find(|p| !p.is_file()) {
        return Err(tf("No such file: {path}", &[("path", &missing.display())]));
    }
    // `MANDARA_INSTALL_DRY_RUN` keeps the on-screen flow and only stops
    // execution (the engine checks it).
    Ok((paths, options))
}

// ── Panel ────────────────────────────────────────────────────────────────
//
// Material 3 Expressive: a tonal header, one hero (the search pill, the
// source summary and the selected job's action), then the queue as grouped
// tonal lists. Every state is drawn: nothing queued, a search with no
// match, installing (a real meter and percentage), installed (a check and
// a word) and failed (why).

/// The panel's size.
const PANEL_W: f32 = 360.0;
const PANEL_H: f32 = 520.0;
/// Padding around the column and the gap between its blocks.
const PANEL_PAD: f32 = tokens::LG;
const PANEL_GAP: f32 = tokens::MD;
/// The header: its height, the glyph seat and the gap to the titles.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::MD;
/// A glyph's size as a share of its seat.
const SEAT_GLYPH_SHARE: f32 = 0.48;
/// Tonal cards (the hero and a group), their padding and the seats inside.
const CARD_RADIUS: f32 = 20.0;
const GROUP_PAD: f32 = tokens::SM;
const INNER_RADIUS: f32 = tokens::MD;
/// A queue row: its height (the taller one carries a meter), its seat, the
/// gap between rows of one group, its padding and its radius.
const ROW_H: f32 = 52.0;
const ROW_METER_H: f32 = 68.0;
const ROW_SEAT: f32 = 36.0;
const ROW_GAP: f32 = 2.0;
const ROW_PAD_X: f32 = tokens::SM;
const ROW_RADIUS: f32 = tokens::MD + 2.0;
/// The install meter's height.
const METER_H: f32 = 5.0;
/// A state chip, a group's count pill and the glyphs inside them.
const CHIP_H: f32 = 22.0;
const CHIP_PAD: f32 = tokens::SM;
const CHIP_GLYPH: f32 = 12.0;
const COUNT_PILL: f32 = 20.0;
/// Alpha of a state chip's tint.
const TINT_ALPHA: f32 = 0.14;
/// A group's header, the gap under it and the gap between groups.
const GROUP_HEADER_H: f32 = 20.0;
const GROUP_GAP: f32 = tokens::XS;
/// The hero's padding, the gap inside it and the summary row under the
/// search pill.
const HERO_PAD: f32 = tokens::MD;
const HERO_GAP: f32 = tokens::SM;
const SUMMARY_H: f32 = 32.0;
/// The hero action pill.
const ACTION_H: f32 = 32.0;
const ACTION_PAD: f32 = tokens::MD;
/// The empty state's height.
const EMPTY_H: f32 = 200.0;

/// What the panel keeps between frames: the search field, the selected job
/// and the view's id (a row click repaints it).
struct PanelState {
    search: Entity<TextField>,
    selected: Rc<Cell<Option<u64>>>,
    view: Rc<Cell<Option<gpui::EntityId>>>,
}

/// A job's place in the panel's list.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Group {
    Available,
    Installing,
    Installed,
    Failed,
}

/// The groups in drawing order: what runs, what waits, what failed, what
/// finished.
const GROUPS: [Group; 4] = [Group::Installing, Group::Available, Group::Failed, Group::Installed];

/// The group a phase shows in.
fn group(phase: Phase) -> Group {
    match phase {
        Phase::Inspect | Phase::Install | Phase::Integrate => Group::Installing,
        Phase::Confirm => Group::Available,
        Phase::Done => Group::Installed,
        Phase::Failed | Phase::Cancelled => Group::Failed,
    }
}

fn group_glyph(group: Group) -> &'static str {
    match group {
        Group::Available => "download",
        Group::Installing => "refresh",
        Group::Installed => "check",
        Group::Failed => "alert",
    }
}

fn group_label(group: Group) -> &'static str {
    match group {
        Group::Available => t("Available"),
        Group::Installing => t("Installing"),
        Group::Installed => t("Installed"),
        Group::Failed => t("Failed"),
    }
}

fn group_tint(group: Group, p: &MandaraPalette) -> Color {
    match group {
        Group::Available | Group::Installing => p.primary,
        Group::Installed => p.success_emerald,
        Group::Failed => p.urgent_coral,
    }
}

/// A job's state as icon, word and tint (never colour alone).
fn job_state(j: &Job, p: &MandaraPalette) -> (&'static str, &'static str, Color) {
    match j.phase {
        Phase::Inspect => ("search", t("Inspecting…"), p.on_surface_variant),
        Phase::Confirm if j.plan.as_ref().is_some_and(|plan| !plan.can_install()) => ("alert", t("Can't install"), p.urgent_coral),
        Phase::Confirm => ("download", t("Available"), p.primary),
        Phase::Install | Phase::Integrate => ("refresh", t("Installing"), p.primary),
        Phase::Done if was_dry_run(j) => ("check", t("Done"), p.warning_amber),
        Phase::Done => ("check", t("Installed"), p.success_emerald),
        Phase::Failed => ("alert", t("Failed"), p.urgent_coral),
        Phase::Cancelled => ("close", t("Cancelled"), p.on_surface_variant),
    }
}

/// The supporting line of a job: its format and version, or why it failed.
fn job_support(j: &Job) -> String {
    if j.phase == Phase::Failed {
        return j.result.as_ref().and_then(|r| r.as_ref().err()).cloned().unwrap_or_default();
    }
    if j.phase == Phase::Done && was_dry_run(j) {
        return t("Dry run: nothing was installed").to_string();
    }
    let version = j.plan.as_ref().map(|p| p.inspection.version.clone()).unwrap_or_default();
    match (j.badge.is_empty(), version.is_empty()) {
        (false, false) => format!("{} · {version}", j.badge),
        (false, true) => j.badge.clone(),
        (true, false) => version,
        (true, true) => String::new(),
    }
}

/// Whether a job matches a (lower-case) search: every word must appear in
/// its name, format, app id or desktop id.
fn job_matches(j: &Job, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let mut hay = format!("{} {}", j.name, j.badge);
    for id in j.app_id.iter().chain(j.desktop_id.iter()) {
        hay.push(' ');
        hay.push_str(id);
    }
    let hay = hay.to_lowercase();
    query.split_whitespace().all(|word| hay.contains(word))
}

/// The distinct formats of `jobs` with their counts (`Flatpak 2 · AppImage 1`).
fn source_summary(jobs: &[&Job]) -> Option<String> {
    let mut seen: Vec<(&str, usize)> = Vec::new();
    for j in jobs {
        if j.badge.is_empty() {
            continue;
        }
        match seen.iter_mut().find(|(badge, _)| *badge == j.badge.as_str()) {
            Some((_, n)) => *n += 1,
            None => seen.push((j.badge.as_str(), 1)),
        }
    }
    (!seen.is_empty()).then(|| seen.iter().map(|(badge, n)| format!("{badge} {n}")).collect::<Vec<_>>().join(" · "))
}

/// The one action of a job.
#[derive(Clone)]
enum PrimaryAction {
    Install(u64),
    Cancel(u64),
    Open(String, u64),
    Retry(u64),
    Close(u64),
}

/// What `j` can do now: install, stop, open, try again or close.
fn primary(j: &Job) -> Option<PrimaryAction> {
    match j.phase {
        Phase::Confirm if j.plan.as_ref().is_some_and(|plan| plan.can_install()) => Some(PrimaryAction::Install(j.id)),
        Phase::Confirm => Some(PrimaryAction::Cancel(j.id)),
        Phase::Inspect | Phase::Install | Phase::Integrate => Some(PrimaryAction::Cancel(j.id)),
        Phase::Done if was_dry_run(j) => Some(PrimaryAction::Close(j.id)),
        Phase::Done => match &j.desktop_id {
            Some(desktop) => Some(PrimaryAction::Open(desktop.clone(), j.id)),
            None => Some(PrimaryAction::Close(j.id)),
        },
        Phase::Failed => Some(PrimaryAction::Retry(j.id)),
        Phase::Cancelled => Some(PrimaryAction::Close(j.id)),
    }
}

fn action_look(action: &PrimaryAction) -> (&'static str, &'static str) {
    match action {
        PrimaryAction::Install(_) => ("download", t("Install")),
        PrimaryAction::Cancel(_) => ("close", t("Cancel")),
        PrimaryAction::Open(_, _) => ("play", t("Open")),
        PrimaryAction::Retry(_) => ("refresh", t("Try again")),
        PrimaryAction::Close(_) => ("check", t("Close")),
    }
}

/// The job the hero acts on: the selected one, else the first in the
/// groups' order (what runs, what waits, what failed, what finished).
fn focus_job<'a>(jobs: &[&'a Job], selected: Option<u64>) -> Option<&'a Job> {
    selected.and_then(|id| jobs.iter().copied().find(|j| j.id == id)).or_else(|| GROUPS.iter().find_map(|g| jobs.iter().copied().find(|j| group(j.phase) == *g)))
}

/// A glyph on its tonal seat.
fn seat(glyph: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div().size(px(side)).flex_none().rounded(px(crate::style::radius(INNER_RADIUS))).bg(fill.hsla()).flex().items_center().justify_center().child(icon(glyph, side * SEAT_GLYPH_SHARE, ink))
}

/// A flat tonal card: the shared card corners and designs, no sheen.
fn tonal_card(fill: Color, p: &MandaraPalette) -> Div {
    use crate::components::surfaces::{CardSurface as _, Fill};
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), Vec::new(), p)
}

/// A small tinted state pill: icon and word.
fn state_chip(glyph: &'static str, label: &str, tint: Color) -> Div {
    div()
        .h(px(CHIP_H))
        .px(px(CHIP_PAD))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .bg(tint.with_alpha(TINT_ALPHA).hsla())
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tint.hsla())
        .child(icon(glyph, CHIP_GLYPH, tint))
        .child(label.to_string())
}

/// A count in a small round pill.
fn count_pill(n: usize, p: &MandaraPalette) -> Div {
    div()
        .min_w(px(COUNT_PILL))
        .h(px(COUNT_PILL))
        .px(px(tokens::XS))
        .rounded_full()
        .bg(p.surface_container_high.hsla())
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(text::LABEL))
        .font_features(tabular_nums())
        .text_color(p.on_surface_variant.hsla())
        .child(n.to_string())
}

/// The app's icon file (or a package glyph) on its tonal seat.
fn app_seat(j: &Job, p: &MandaraPalette) -> AnyElement {
    let tile = div().size(px(ROW_SEAT)).flex_none().rounded(px(crate::style::radius(INNER_RADIUS))).bg(p.surface_container_high.hsla()).flex().items_center().justify_center();
    match &j.icon {
        Some(path) => tile.child(gpui::img(path.clone()).size_full().object_fit(ObjectFit::Contain)).into_any_element(),
        None => tile.child(icon("package", ROW_SEAT * SEAT_GLYPH_SHARE, p.on_surface_variant)).into_any_element(),
    }
}

/// One job: its seat, name, supporting line, state and (installing) the
/// real meter and percentage.
fn job_row(j: &Job, focused: bool, state: &PanelState, p: &MandaraPalette) -> AnyElement {
    let id = j.id;
    let fraction = j.fraction.unwrap_or(0.0).clamp(0.0, 1.0);
    let show_meter = matches!(j.phase, Phase::Install | Phase::Integrate) && j.fraction.is_some();
    let (glyph, label, tint) = job_state(j, p);
    let support = job_support(j);
    let hover_bg = p.on_surface.with_alpha(alpha::HOVER);
    let selected_bg = p.primary.with_alpha(alpha::SELECTED);
    let selected = state.selected.clone();
    let view = state.view.clone();
    let middle = div()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_col()
        .gap(px(tokens::XS))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface.hsla()).child(j.name.clone()))
                .when(show_meter, |el| {
                    el.child(
                        div()
                            .flex_none()
                            .font_features(tabular_nums())
                            .text_size(px(text::BODY_S))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.primary.hsla())
                            .child(ltr_isolate(&percent_text(fraction))),
                    )
                }),
        )
        .when(!support.is_empty(), |el| el.child(div().truncate().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).child(support)))
        .when(show_meter, |el| el.child(meter(fraction, METER_H, p.primary, p.primary, p)));
    div()
        .id(("app-installer-job", id))
        .min_h(px(if show_meter { ROW_METER_H } else { ROW_H }))
        .px(px(ROW_PAD_X))
        .py(px(tokens::XS))
        .rounded(px(crate::style::radius(ROW_RADIUS)))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .cursor_pointer()
        .when(focused, |el| el.bg(selected_bg.hsla()))
        .hover(move |s| if focused { s } else { s.bg(hover_bg.hsla()) })
        .on_click(move |_, _, cx| {
            selected.set(Some(id));
            if let Some(view) = view.get() {
                cx.notify(view);
            }
        })
        .child(app_seat(j, p))
        .child(middle)
        .when(!show_meter, |el| el.child(state_chip(glyph, label, tint)))
        .into_any_element()
}

/// One group: its header with a count, then its jobs on a tonal card.
fn job_group(group: Group, jobs: &[&Job], focus: Option<u64>, state: &PanelState, p: &MandaraPalette) -> AnyElement {
    let tint = group_tint(group, p);
    let header = div()
        .h(px(GROUP_HEADER_H))
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .child(icon(group_glyph(group), CHIP_GLYPH, tint))
        .child(div().flex_1().min_w(px(0.0)).text_size(px(text::LABEL)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface_variant.hsla()).child(group_label(group)))
        .child(count_pill(jobs.len(), p));
    let card = tonal_card(p.surface_container_low, p)
        .p(px(GROUP_PAD))
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .children(jobs.iter().map(|j| job_row(j, focus == Some(j.id), state, p)));
    div().flex().flex_col().gap(px(GROUP_GAP)).child(header).child(card).into_any_element()
}

/// The hero action: the one filled pill (or a tonal one for stopping and
/// closing).
fn action_pill(action: PrimaryAction, p: &MandaraPalette) -> AnyElement {
    let (glyph, label) = action_look(&action);
    let filled = matches!(&action, PrimaryAction::Install(_) | PrimaryAction::Open(_, _) | PrimaryAction::Retry(_));
    let destructive = matches!(&action, PrimaryAction::Cancel(_));
    let (bg, ink) = if filled {
        (p.primary, p.on_primary)
    } else if destructive {
        (p.urgent_coral.with_alpha(TINT_ALPHA), p.urgent_coral)
    } else {
        (p.surface_container_high, p.on_surface)
    };
    let hover = bg.mix(ink, alpha::HOVER_FILLED);
    div()
        .id("app-installer-primary")
        .h(px(ACTION_H))
        .px(px(ACTION_PAD))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .cursor_pointer()
        .bg(bg.hsla())
        .text_color(ink.hsla())
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::SEMIBOLD)
        .hover(move |s| s.bg(hover.hsla()))
        .child(icon(glyph, CHIP_GLYPH, ink))
        .child(label)
        .on_click(move |_, _, cx| match &action {
            PrimaryAction::Install(id) => confirm(*id, cx),
            PrimaryAction::Cancel(id) => cancel(*id, cx),
            PrimaryAction::Open(desktop, id) => {
                if let Err(e) = open_app(desktop, cx) {
                    tracing::warn!("open installed app: {e}");
                }
                dismiss(*id, cx);
            }
            PrimaryAction::Retry(id) => retry(*id, cx),
            PrimaryAction::Close(id) => dismiss(*id, cx),
        })
        .into_any_element()
}

/// The panel header: glyph seat, title and what the plugin does.
fn panel_header(p: &MandaraPalette) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("download", HEADER_SEAT, p.primary_container, p.primary))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(p.on_surface.hsla()).child(t("App installer")))
                .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).truncate().child(t("Install apps"))),
        )
}

/// The hero: the search pill over the source summary and the selected
/// job's action.
fn hero(state: &PanelState, summary: String, action: Option<AnyElement>, query: &str, p: &MandaraPalette, cx: &mut App) -> AnyElement {
    tonal_card(p.surface_container_low, p)
        .p(px(HERO_PAD))
        .flex()
        .flex_col()
        .gap(px(HERO_GAP))
        .child(div().row().flex_none().child(search_box("app-installer-search-clear", &state.search, query, p, cx)))
        .child(
            div()
                .h(px(SUMMARY_H))
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .child(div().flex_1().min_w(px(0.0)).truncate().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).child(summary))
                .when_some(action, |el, action| el.child(action)),
        )
        .into_any_element()
}

/// The designed empty state: nothing queued, or a search with no match.
fn empty_panel(total: usize, query: &str, p: &MandaraPalette) -> AnyElement {
    if total == 0 {
        empty_state("download", t("No apps here"), t("Install apps"), EMPTY_H, p).into_any_element()
    } else {
        empty_state("search", t("No results"), tf("No apps match “{query}”", &[("query", &query)]), EMPTY_H, p).into_any_element()
    }
}

/// The panel's whole body: header, hero, then the grouped queue.
fn panel_body(state: &PanelState, panel: &PanelCx, p: &MandaraPalette, cx: &mut App) -> AnyElement {
    let jobs: Vec<Job> = queue(cx).read(cx).jobs().to_vec();
    let query = state.search.read(cx).value.to_lowercase();
    let visible: Vec<&Job> = jobs.iter().filter(|j| job_matches(j, &query)).collect();
    let focus = focus_job(&visible, state.selected.get());
    let action = focus.and_then(primary).map(|action| action_pill(action, p));
    let summary = source_summary(&visible).unwrap_or_else(|| tf("{count} apps", &[("count", &visible.len())]));
    let list = div()
        .id("app-installer-list")
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(PANEL_GAP))
        .children(GROUPS.iter().filter_map(|g| {
            let jobs: Vec<&Job> = visible.iter().copied().filter(|j| group(j.phase) == *g).collect();
            (!jobs.is_empty()).then(|| job_group(*g, &jobs, focus.map(|j| j.id), state, p))
        }));
    let body = if visible.is_empty() {
        div().flex_1().min_h(px(0.0)).flex().items_center().justify_center().child(empty_panel(jobs.len(), &query, p)).into_any_element()
    } else {
        list.into_any_element()
    };
    div()
        .size_full()
        .p(px(PANEL_PAD))
        .flex()
        .flex_col()
        .gap(px(PANEL_GAP))
        .child(reveal(panel, 0, panel_header(p)))
        .child(reveal(panel, 1, hero(state, summary, action, &query, p, cx)))
        .child(crate::kit::reveal_box(panel, 2).flex_1().min_h(px(0.0)).flex().flex_col().child(body))
        .into_any_element()
}

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, tk("App installer"), tk("Install apps by dropping AppImages, Flatpaks, archives or packages on the dock or Studio"), None).opt_in(), |window, cx, panel_cx| {
        let queue = queue(cx);
        let search = cx.new(|cx| TextField::new(String::new(), t("Search apps…"), true, Rc::new(|_, _, _| {}), cx));
        let state = Rc::new(PanelState { search: search.clone(), selected: Rc::new(Cell::new(None)), view: Rc::new(Cell::new(None)) });
        let shared = state.clone();
        let panel_cx = panel_cx.clone();
        let panel = fn_view(None, move |palette, _, cx| panel_body(&shared, &panel_cx, palette, cx), window, cx);
        state.view.set(Some(panel.entity_id()));
        follow(&panel, &search, cx);
        follow(&panel, &queue, cx);
        PluginInstance { panel: Some(PanelSpec { view: panel, size: Rc::new(Cell::new(size(px(PANEL_W), px(PANEL_H)))) }), ..PluginInstance::empty() }
    });
    r.command(
        ID,
        CommandSpec::new_output("apps install", tk("Install apps from files (AppImage, Flatpak, .tar.gz/.zip, .deb/.rpm/…): shows the confirmation on screen unless --yes; --dry-run prints the plan"), |a, cx| {
            let (paths, options) = parse_install_args(&a.0)?;
            let (tx, rx) = async_channel::bounded(1);
            start(paths, InstallOrigin::Command, options, Some(tx), cx);
            Ok(Output::Pending(rx))
        })
        .arg(ArgSpec::required("paths", ArgKind::String, tk("absolute file paths, then --yes (skip the confirmation), --no-path-shim, --dry-run")))
        .example("apps install /home/me/Downloads/Obsidian-1.6.7.AppImage")
        .example("apps install /home/me/Downloads/app.deb --dry-run"),
    );
    r.command(
        ID,
        CommandSpec::new("apps jobs", tk("App installer jobs with their phase and progress"), |_, cx| {
            let q = queue(cx);
            Ok(Value::Array(q.read(cx).jobs().iter().map(Job::json).collect()))
        }),
    );
    r.command(
        ID,
        CommandSpec::new("apps jobs cancel", tk("Cancel an install job (rootless installs roll back)"), |a, cx| {
            let id = u64::try_from(a.int(0)?).map_err(|e| e.to_string())?;
            if queue(cx).read(cx).job(id).is_none() {
                return Err(tf("No install job {id}", &[("id", &id)]));
            }
            cancel(id, cx);
            Ok(json!({ "cancelled": id }))
        })
        .arg(ArgSpec::required("id", ArgKind::Integer, tk("job id from apps jobs"))),
    );
    r.command(
        ID,
        CommandSpec::new("apps jobs trash-file", tk("Move the file a finished install came from to the Trash"), |a, cx| {
            let id = u64::try_from(a.int(0)?).map_err(|e| e.to_string())?;
            trash_installed_file(id, cx)?;
            Ok(json!({ "trashing": id, "next": "mandara msg apps jobs" }))
        })
        .arg(ArgSpec::required("id", ArgKind::Integer, tk("job id from apps jobs")))
        .example("apps jobs trash-file 1"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: u64, batch: u64, batched: bool, phase: Phase) -> Job {
        Job {
            id,
            origin: InstallOrigin::Dock,
            path: PathBuf::from(format!("/f/{id}.AppImage")),
            name: String::new(),
            app_id: None,
            desktop_id: None,
            icon: None,
            badge: String::new(),
            phase,
            fraction: None,
            plan: None,
            choices: Choices::default(),
            result: None,
            options: JobOptions::default(),
            background: false,
            batch,
            batched,
            install_when_ready: false,
            keep_in_dock: true,
            started_at: None,
            cleanup: Cleanup::None,
            cancel: Arc::new(AtomicBool::new(false)),
            finished_at: None,
        }
    }

    #[test]
    fn the_queue_sheet_leads_then_cards_then_the_pill() {
        assert_eq!(sheet(&[]), Sheet::Nothing);
        // Three files dropped together: the queue sheet, while any is pending.
        let mut jobs = vec![job(1, 1, true, Phase::Inspect), job(2, 1, true, Phase::Confirm), job(3, 1, true, Phase::Confirm)];
        assert_eq!(sheet(&jobs), Sheet::Queue(1));
        // "Review each" releases them: one card at a time, in order.
        for j in &mut jobs {
            j.batched = false;
        }
        assert_eq!(sheet(&jobs), Sheet::Card(2));
        // "Install all": running ones show the pill; a blocked one its card.
        jobs[0].phase = Phase::Install;
        jobs[1].phase = Phase::Install;
        assert_eq!(sheet(&jobs), Sheet::Card(3));
        jobs[2].phase = Phase::Cancelled;
        assert_eq!(sheet(&jobs), Sheet::Pill(2), "the newest running job");
        jobs[1].phase = Phase::Done;
        jobs[0].phase = Phase::Done;
        assert_eq!(sheet(&jobs), Sheet::Pill(3), "else the newest finished");
        // A failure on screen asks to be read; hidden jobs never show.
        jobs[0].phase = Phase::Failed;
        assert_eq!(sheet(&jobs), Sheet::Card(1));
        for j in &mut jobs {
            j.background = true;
        }
        assert_eq!(sheet(&jobs), Sheet::Nothing);
        // A single file never uses the queue sheet.
        assert_eq!(sheet(&[job(9, 2, false, Phase::Confirm)]), Sheet::Card(9));
    }

    #[test]
    fn elapsed_stops_when_finished() {
        let mut j = job(1, 1, false, Phase::Done);
        assert_eq!(j.elapsed(), Duration::ZERO);
        let t = Instant::now();
        j.started_at = Some(t);
        j.finished_at = Some(t + Duration::from_secs(3));
        assert_eq!(j.elapsed(), Duration::from_secs(3));
    }

    #[test]
    fn install_args() {
        let dir = std::env::temp_dir();
        let file = dir.join(format!("mandara-installer-arg-{}.AppImage", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        let words = vec![file.to_string_lossy().to_string(), FLAG_YES.into(), FLAG_NO_SHIM.into()];
        let (paths, o) = parse_install_args(&words).unwrap();
        assert_eq!(paths, vec![file.clone()]);
        assert!(o.yes && o.no_path_shim);
        assert!(parse_install_args(&["--bogus".into()]).is_err());
        assert!(parse_install_args(&["relative.AppImage".into()]).is_err());
        assert!(parse_install_args(&[]).is_err());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn the_queue_is_grouped_by_state() {
        assert_eq!(group(Phase::Inspect), Group::Installing);
        assert_eq!(group(Phase::Confirm), Group::Available);
        assert_eq!(group(Phase::Done), Group::Installed);
        assert_eq!(group(Phase::Failed), Group::Failed);
        assert_eq!(group(Phase::Cancelled), Group::Failed);
        assert_eq!(GROUPS.len(), 4);
    }

    #[test]
    fn searching_matches_a_job_by_name_format_or_id() {
        let mut j = job(1, 1, false, Phase::Done);
        j.name = "Sea Glass".into();
        j.badge = "Flatpak".into();
        j.app_id = Some("org.example.SeaGlass".into());
        assert!(job_matches(&j, ""));
        assert!(job_matches(&j, "sea"));
        assert!(job_matches(&j, "flatpak example"));
        assert!(!job_matches(&j, "firefox"));
    }

    #[test]
    fn the_source_summary_counts_each_format() {
        let mut a = job(1, 1, false, Phase::Done);
        a.badge = "Flatpak".into();
        let mut b = job(2, 1, false, Phase::Done);
        b.badge = "Flatpak".into();
        let c = job(3, 1, false, Phase::Done);
        assert_eq!(source_summary(&[&a, &b, &c]).as_deref(), Some("Flatpak 2"));
        assert_eq!(source_summary(&[&c]), None);
    }

    #[test]
    fn the_hero_picks_running_then_waiting_then_failed() {
        let done = job(1, 1, false, Phase::Done);
        let failed = job(2, 1, false, Phase::Failed);
        let ready = job(3, 1, false, Phase::Confirm);
        let running = job(4, 1, false, Phase::Install);
        let jobs = [&done, &failed, &ready, &running];
        assert_eq!(focus_job(&jobs, None).map(|j| j.id), Some(4));
        assert_eq!(focus_job(&jobs, Some(1)).map(|j| j.id), Some(1), "the selected job wins");
        assert_eq!(focus_job(&[&done, &failed], None).map(|j| j.id), Some(2), "nothing runs or waits: the failure");
    }

    #[test]
    fn each_state_offers_one_action() {
        let mut j = job(1, 1, false, Phase::Confirm);
        assert!(matches!(primary(&j), Some(PrimaryAction::Cancel(_))), "no plan yet");
        j.phase = Phase::Done;
        j.desktop_id = Some("org.example.App".into());
        assert!(matches!(primary(&j), Some(PrimaryAction::Open(_, _))));
        j.phase = Phase::Failed;
        assert!(matches!(primary(&j), Some(PrimaryAction::Retry(_))));
        j.phase = Phase::Cancelled;
        assert!(matches!(primary(&j), Some(PrimaryAction::Close(_))));
    }
}
