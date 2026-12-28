//! Studio → About → "Mandara updates": the shell's update card. Binary
//! patches are the main update method (a few MB instead of the whole
//! release); the full download is the automatic fallback. Logic in
//! `mandara_services::self_update`; plugin updates in [`super::plugin_updates`].
//!
//! M3E: the status block is the card's expressive moment - a large state
//! glyph, the version as its hero number and the state in plain words - over
//! tonal surfaces, then the release notes and the action pills.

use mandara_ui::bidi::Bidi as _;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, App, ClickEvent, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, px};
use mandara_config::ShellConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_services::self_update::{self as su, ApplyOptions, ApplyReport, Install, Method, Progress, UpdateInfo, install, plugins};
use mandara_theme::MandaraPalette;
use mandara_ui::icons::icon;

use super::StudioView;
use super::compositor_page::button;
use crate::registry::{self, Section};
use crate::tokens::*;

/// Repaint interval while an update runs.
pub(super) const JOB_REPAINT: Duration = Duration::from_millis(150);
/// Longest an update or plugin update is followed: past this its card stops
/// waiting and reports a failure (a download plus the apply step, with room
/// for a slow connection).
const JOB_DEADLINE: Duration = Duration::from_secs(60 * 60);

/// A running update's progress, shared with its worker thread.
#[derive(Default)]
pub(super) struct Job {
    pub(super) step: String,
    pub(super) done: u64,
    pub(super) total: u64,
    /// The new binary is in place (only the language packs remain).
    pub(super) installed: bool,
    pub(super) result: Option<Result<ApplyReport, String>>,
}

pub(super) type JobHandle = Arc<Mutex<Job>>;

/// Card state.
#[derive(Default)]
pub struct Updates {
    primed: bool,
    pub(super) info: Option<UpdateInfo>,
    pub(super) install: Option<Install>,
    /// The installed binary's size (what the update replaces), for the
    /// "N MB smaller / larger" line.
    pub(super) binary_size: Option<u64>,
    pub(super) checking: bool,
    error: Option<String>,
    job: Option<JobHandle>,
    outcome: Option<Result<ApplyReport, String>>,
    pub(super) plugins: Vec<plugins::PluginUpdate>,
    /// When marketplace plugins were last checked (unix seconds).
    pub(super) plugins_checked_at: Option<u64>,
    pub(super) plugin_jobs: std::collections::HashMap<String, JobHandle>,
    pub(super) plugin_message: Option<(bool, String)>,
    plugin_apply_revision: u64,
    failed_during_check: Vec<String>,
    /// About → What's new: the release shown open (the running one first).
    pub(super) whats_new: Option<String>,
    /// About → What's new: the newest releases, parsed on About's first
    /// show and dropped when it closes (never the whole history).
    pub(super) changelog: Option<Vec<mandara_version::changelog::Release>>,
    /// The card's own background follows the update (download, apply,
    /// failure, success).
    fill: mandara_ui::progress_fill::ProgressFill,
}

impl Updates {
    fn plugins_checked(&mut self, mut plugins: Vec<plugins::PluginUpdate>, at: Option<u64>, started: u64) {
        if self.plugin_apply_revision != started {
            plugins.retain(|plugin| !self.failed_during_check.contains(&plugin.id));
        } else if matches!(self.plugin_message, Some((false, _))) {
            self.plugin_message = None;
        }
        self.plugins = plugins;
        self.plugins_checked_at = at;
    }

    /// Takes over an answer saved since (the shell checks in the
    /// background while Studio is open).
    pub(super) fn plugins_reload(&mut self, saved: Option<(u64, Vec<plugins::PluginUpdate>)>) {
        if let Some((at, plugins)) = saved
            && !self.checking
            && self.plugin_jobs.is_empty()
            && self.plugins_checked_at.is_none_or(|have| at > have)
        {
            (self.plugins_checked_at, self.plugins) = (Some(at), plugins);
            // An earlier failure is over; what an update did still stands.
            if matches!(self.plugin_message, Some((false, _))) {
                self.plugin_message = None;
            }
        }
    }

    pub(super) fn plugin_applied(&mut self, id: &str, failed: bool) {
        self.plugin_apply_revision = self.plugin_apply_revision.wrapping_add(1);
        if self.checking && failed && !self.failed_during_check.iter().any(|failed| failed == id) {
            self.failed_during_check.push(id.to_owned());
        }
    }
}

fn unix_now() -> Option<u64> {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|now| now.as_secs())
}

pub(super) fn lock(job: &JobHandle) -> std::sync::MutexGuard<'_, Job> {
    job.lock().unwrap_or_else(|e| e.into_inner())
}

/// A progress callback writing into `job`.
pub(super) fn reporter(job: JobHandle) -> impl Fn(Progress) {
    move |p| {
        let mut j = lock(&job);
        match p {
            Progress::Step(s) => j.step = s,
            Progress::Bytes { done, total } => (j.done, j.total) = (done, total),
        }
    }
}

/// "Updated to 0.2.0 with a binary patch: 4.2 MB instead of 38 MB".
pub(super) fn describe(r: &ApplyReport) -> String {
    let sizes = if r.full_size > r.downloaded { tf("{downloaded} instead of {full}", &[("downloaded", &su::human_size(r.downloaded)), ("full", &su::human_size(r.full_size))]) } else { su::human_size(r.downloaded) };
    let mut s = match r.method {
        Method::Delta => tf("Updated to {version} with a binary patch: {sizes}", &[("version", &r.version), ("sizes", &sizes)]),
        Method::Full => tf("Updated to {version} with the full download: {sizes}", &[("version", &r.version), ("sizes", &sizes)]),
    };
    if let Some(reason) = &r.fallback {
        s.push_str(" · ");
        s.push_str(&tf("the patch couldn't be used ({reason})", &[("reason", reason)]));
    }
    s
}

/// A thin progress bar.
pub(super) fn progress_bar(done: u64, total: u64, p: &MandaraPalette) -> AnyElement {
    let fraction = if total > 0 { (done as f32 / total as f32).clamp(0.0, 1.0) } else { 0.0 };
    mandara_ui::components::progress::bar_flow("studio-update", fraction, DIM_6_PX, p.primary, p.primary, p.surface_container_high, true).into_any_element()
}

/// Polls `job` until it has a result, repainting, then hands it to `done`;
/// after [`JOB_DEADLINE`] it hands over a failure instead.
pub(super) fn watch_job(job: JobHandle, cx: &mut Context<StudioView>, done: impl FnOnce(&mut StudioView, Result<ApplyReport, String>, &mut Context<StudioView>) + 'static) {
    cx.spawn(async move |this, cx| {
        let started = Instant::now();
        loop {
            cx.background_executor().timer(JOB_REPAINT).await;
            let mut result = lock(&job).result.take();
            if result.is_none() && started.elapsed() >= JOB_DEADLINE {
                result = Some(Err(t("This took too long, so Studio stopped waiting for it").to_string()));
            }
            let alive = this.update(cx, |_, cx| cx.notify()).is_ok();
            if let Some(result) = result {
                let _ = this.update(cx, |view, cx| {
                    done(view, result, cx);
                    cx.notify();
                });
                return;
            }
            if !alive {
                return;
            }
        }
    })
    .detach();
}

/// The login screen's language, when Mandara Login is set up.
pub(super) fn greeter_language() -> Option<mandara_i18n::Lang> {
    mandara_greeter::config::GreeterConfig::load_from(std::path::Path::new(mandara_greeter::config::SYSTEM_CONFIG)).map(|c| c.lang())
}

/// Restarts the running shell when it runs the binary just replaced.
fn restart_shell_if_running(exe: &std::path::Path, cx: &App) {
    if !install::running_from(exe) {
        return;
    }
    if let Some(ipc) = cx.try_global::<crate::perf::ShellIpc>().cloned() {
        std::thread::spawn(move || {
            if let Err(err) = (ipc.0)(vec!["restart".into()]) {
                tracing::warn!("update: restarting the shell failed: {err}");
            }
        });
    }
}

impl StudioView {
    /// Loads the last answers and detects the install. Opening a page never
    /// asks GitHub: the shell checks in the background, and **Check now** does.
    pub(super) fn updates_prime(&mut self, cx: &mut Context<Self>) {
        self.market_local_prime(cx);
        if self.updates.primed {
            return;
        }
        self.updates.primed = true;
        self.updates.whats_new = super::whats_new::current_version();
        self.updates.info = su::cached();
        self.updates.plugins_reload(plugins::last_check());
        let task = cx.background_executor().spawn(async move {
            let install = install::detect();
            let size = su::binary_size(install.updatable(false).ok());
            (install, size)
        });
        cx.spawn(async move |this, cx| {
            let (install, size) = task.await;
            let _ = this.update(cx, |view, cx| {
                view.updates.install = Some(install);
                view.updates.binary_size = size;
                cx.notify();
            });
        })
        .detach();
    }

    /// Checks the shell (and, when enabled, marketplace plugins) now, and
    /// lets the plugin store read its list again.
    pub(super) fn updates_check(&mut self, cx: &mut Context<Self>) {
        if self.updates.checking {
            return;
        }
        self.updates.checking = true;
        let plugin_apply_revision = self.updates.plugin_apply_revision;
        self.updates.failed_during_check.clear();
        self.updates.error = None;
        let cfg = mandara_ui::state::config(cx).read(cx).snapshot().updates.clone();
        let interval = cfg.interval();
        // Asked for on the plugins' own page, whatever automatic checks do.
        let on_plugins = self.section == crate::registry::Section::Plugins && self.plugins_tab == super::plugins_local::PluginsTab::Updates;
        let with_plugins = cfg.plugins || on_plugins;
        let task = cx.background_executor().spawn(async move {
            mandara_services::marketplace::clear_cache();
            (su::check(true, interval), if with_plugins { Some(plugins::check_all(true, interval).map(|list| (list, unix_now()))) } else { None })
        });
        cx.spawn(async move |this, cx| {
            let (shell, plugin_result) = task.await;
            let _ = this.update(cx, |view, cx| {
                view.updates.checking = false;
                match shell {
                    Ok(info) => view.updates.info = Some(info),
                    Err(e) => view.updates.error = Some(e),
                }
                match plugin_result {
                    Some(Ok((list, at))) => view.updates.plugins_checked(list, at, plugin_apply_revision),
                    Some(Err(e)) if view.updates.plugin_apply_revision == plugin_apply_revision => view.updates.plugin_message = Some((false, e)),
                    Some(Err(_)) => {}
                    None => {}
                }
                view.updates.failed_during_check = Vec::new();
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Installs the update: binary patch first (unless `full_only`), the
    /// full download on any failure; then restarts the shell.
    fn updates_apply(&mut self, full_only: bool, cx: &mut Context<Self>) {
        let (Some(info), Some(install)) = (self.updates.info.clone(), self.updates.install.clone()) else { return };
        if self.updates.job.is_some() {
            return;
        }
        let exe = match install.updatable(false) {
            Ok(p) => p.to_path_buf(),
            Err(e) => {
                self.updates.outcome = Some(Err(e));
                return;
            }
        };
        let job: JobHandle = Arc::default();
        lock(&job).step = t("Preparing…").to_string();
        self.updates.job = Some(job.clone());
        self.updates.outcome = None;
        let worker = job.clone();
        let target = exe.clone();
        // The new version starts translated: its packs for every language
        // in use download before the restart (a failure only means it
        // downloads them when it starts).
        let languages = su::langpacks::languages_in_use(mandara_ui::state::config(cx).read(cx).get(), greeter_language());
        std::thread::spawn(move || {
            let progress = reporter(worker.clone());
            let result = su::apply(&info, &target, ApplyOptions { full_only, dry_run: false }, &progress);
            if result.is_ok() {
                // The binary is in: the card stays full while the packs
                // (a few hundred KB) come down, saying what it does.
                let packs_progress = |p: Progress| {
                    if let Progress::Step(s) = p {
                        let mut j = lock(&worker);
                        (j.step, j.done, j.total, j.installed) = (s, 0, 0, true);
                    }
                };
                let packs = su::langpacks::prepare_update(&info.latest, &languages, &packs_progress);
                for (lang, e) in &packs.failed {
                    tracing::warn!("update: {} language pack for {}: {e}", lang.code(), info.latest);
                }
            }
            lock(&worker).result = Some(result);
        });
        watch_job(job, cx, move |view, result, cx| {
            view.updates.job = None;
            if result.is_ok() {
                // The card shows its success first, then the shell restarts.
                cx.spawn(async move |_, cx| {
                    cx.background_executor().timer(mandara_ui::progress_fill::SUCCESS_HOLD).await;
                    cx.update(|cx| restart_shell_if_running(&exe, cx));
                })
                .detach();
            }
            view.updates.outcome = Some(result);
        });
        cx.notify();
    }

    /// The card (About page).
    pub(super) fn updates_card(&mut self, cfg: &ShellConfig, p: &MandaraPalette, window: &mut gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        use mandara_ui::progress_fill::{self as fill, Observed, Tone};
        self.updates_prime(cx);
        // The card fills with the real download, then stays full while the
        // update is applied and verified; red on failure, green on success.
        let now = std::time::Instant::now();
        let observed = match (&self.updates.job, &self.updates.outcome) {
            (Some(j), _) => {
                let j = lock(j);
                if j.installed || (j.total > 0 && j.done >= j.total) { Observed::Working } else { Observed::Progress { done: j.done, total: j.total } }
            }
            (None, Some(Ok(_))) => Observed::Done,
            (None, Some(Err(_))) => Observed::Failed,
            (None, None) => Observed::Idle,
        };
        self.updates.fill.observe(observed, now);
        let visual = self.updates.fill.frame(cfg.motion.reduce_motion, now);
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
        let failed = matches!(self.updates.outcome, Some(Err(_)));
        let u = &self.updates;
        let current = su::running_version().to_string();
        let available = u.info.as_ref().filter(|i| i.available).cloned();
        let blocked = u.install.as_ref().map(|i| i.updatable(false)).and_then(Result::err);
        let running = u.job.is_some();
        let installed = matches!(u.outcome, Some(Ok(_)));

        let (glyph, tone, title, subtitle): (&str, mandara_theme::Color, String, String) = if running {
            ("download", p.primary, t("Updating Mandara…").to_string(), u.job.as_ref().map(|j| lock(j).step.clone()).unwrap_or_default())
        } else if installed {
            ("check", p.success_emerald, t("Update installed").to_string(), t("The shell restarts on the new version. Reopen Studio to use it here too.").to_string())
        } else if failed {
            ("close", p.urgent_coral, t("The update didn't install").to_string(), tf("You have {version}", &[("version", &current)]))
        } else if let Some(info) = &available {
            ("download", p.primary, tf("Version {version} available", &[("version", &info.latest)]), tf("You have {version}", &[("version", &current)]))
        } else if u.checking {
            ("refresh", p.on_surface_variant, t("Checking for updates…").to_string(), tf("You have {version}", &[("version", &current)]))
        } else if u.info.is_some() {
            ("check", p.success_emerald, t("Up to date").to_string(), tf("Mandara {version} is the latest version", &[("version", &current)]))
        } else {
            ("refresh", p.on_surface_variant, t("Mandara updates").to_string(), tf("You have {version}", &[("version", &current)]))
        };

        // How old the answer is: opening this page doesn't ask again.
        let subtitle = match &u.info {
            Some(info) if !(running || installed || failed || u.checking) => format!("{subtitle} · {}", mandara_ui::plugins::updates::checked_label(info.checked_at as i64)),
            _ => subtitle,
        };

        // The headline size comparison: the patch is the main method.
        let size_line = available.as_ref().map(|info| match (info.patch.as_ref(), info.full_size()) {
            (Some(patch), Some(full)) => tf("Smart update: {patch} instead of {full}", &[("patch", &su::human_size(patch.download.size)), ("full", &su::human_size(full))]),
            (None, Some(full)) => tf("Full update: {size} (no patch from your version)", &[("size", &su::human_size(full))]),
            _ => t("No download for this system in the release").to_string(),
        });
        // How the new binary compares with the installed one (it can shrink).
        let change_line = available.as_ref().zip(u.binary_size).and_then(|(info, size)| info.size_change(size)).map(su::size_change_text);

        // The version this state is about: the release when there is one,
        // the installed build otherwise.
        let hero_version = if running {
            available.as_ref().map(|info| info.latest.clone()).unwrap_or_else(|| current.clone())
        } else if installed {
            u.outcome.as_ref().and_then(|r| r.as_ref().ok()).map(|r| r.version.clone()).unwrap_or_else(|| current.clone())
        } else if failed {
            current.clone()
        } else if let Some(info) = &available {
            info.latest.clone()
        } else {
            current.clone()
        };
        // The card's expressive moment: a tonal status block per state, a
        // large state glyph and the version as its hero number.
        let display = mandara_ui::fonts::fonts(cx).display.clone();
        let status = div()
            .rounded(px(SHAPE_LG_PX))
            .bg(tone.with_alpha(ALPHA_10).hsla())
            .p(px(SPACE_16_PX))
            .row()
            .flex_wrap()
            .items_start()
            .gap(px(SPACE_16_PX))
            .child(
                div()
                    .flex_none()
                    .size(px(DIM_64_PX))
                    .rounded(px(SHAPE_LG_PX))
                    .bg(tone.with_alpha(ALPHA_15).hsla())
                    .row()
                    .items_center()
                    .justify_center()
                    .child(fill::check_badge(&visual, p).unwrap_or_else(|| icon(glyph, ICON_26_PX, tone).into_any_element())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(DIM_220_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_4_PX))
                    .child(div().text_size(px(M3_EYEBROW_PX)).font_weight(FontWeight::SEMIBOLD).text_color(tone.hsla()).child(t("Updates")))
                    .child(
                        div()
                            .font_family(display)
                            .text_size(px(M3_DISPLAY_PX))
                            .font_weight(FontWeight::BOLD)
                            .font_features(mandara_ui::fonts::tabular_nums())
                            .text_color(p.on_surface.hsla())
                            .child(mandara_ui::bidi::ltr_isolate(&hero_version)),
                    )
                    .child(div().text_size(px(TEXT_15_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface.hsla()).child(title))
                    .child(div().text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(subtitle)))
                    .children(size_line.map(|s| div().text_size(px(TEXT_13_PX)).font_weight(FontWeight::MEDIUM).text_color(p.primary.hsla()).font_features(mandara_ui::fonts::tabular_nums()).child(s)))
                    .children(change_line.map(|s| div().text_size(px(TEXT_12_5_PX)).text_color(p.on_surface_variant.hsla()).font_features(mandara_ui::fonts::tabular_nums()).child(s))),
            );

        // Actions.
        let mut actions = div().row().flex_wrap().items_center().gap(px(SPACE_8_PX));
        if let Some(info) = &available
            && blocked.is_none()
            && !running
            && !installed
            && u.install.is_some()
        {
            actions = actions.child(button("upd-now", "download", t("Update now"), true, p).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.updates_apply(false, cx))));
            if info.patch.is_some() {
                actions = actions.child(button("upd-full", "package", t("Download full update"), false, p).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.updates_apply(true, cx))));
            }
        }
        if !running {
            actions = actions.child(button("upd-check", "refresh", if u.checking { t("Checking…") } else { t("Check now") }, false, p).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.updates_check(cx))));
        }
        if let Some(url) = available.as_ref().map(|i| i.notes_url.clone()).filter(|u| !u.is_empty()) {
            actions = actions.child(button("upd-notes", "external", t("Release notes"), false, p).on_click(move |_, _, _| {
                let _ = mandara_services::session::open_uri(&url);
            }));
        }

        // What the available release brings (its CHANGELOG.md entry).
        let incoming = available.as_ref().filter(|_| !installed).map(|info| mandara_version::changelog::parse_notes(&info.latest, &info.notes)).filter(|r| !r.sections.is_empty()).map(|r| {
            div()
                .row()
                .flex_col()
                .gap(px(SPACE_10_PX))
                .px(px(SPACE_16_PX))
                .py(px(SPACE_14_PX))
                .rounded(px(SHAPE_LG_PX))
                .bg(p.surface_container_high.with_alpha(ALPHA_60).hsla())
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(SPACE_6_PX))
                        .child(icon("release-notes", ICON_14_PX, p.primary))
                        .child(div().text_size(px(TEXT_13_PX)).font_weight(FontWeight::SEMIBOLD).child(tf("What's in {version}", &[("version", &r.version)]))),
                )
                .child(super::whats_new::release_notes(&r, p))
        });
        // The card's own background is the progress bar; the bytes say how far.
        let progress = u.job.as_ref().and_then(|j| {
            let j = lock(j);
            (j.total > 0 && !j.installed).then(|| {
                div()
                    .h(px(DIM_28_PX))
                    .px(px(SPACE_12_PX))
                    .flex_none()
                    .rounded_full()
                    .row()
                    .items_center()
                    .gap(px(SPACE_8_PX))
                    .bg(p.primary.with_alpha(ALPHA_10).hsla())
                    .child(icon("download", ICON_13_PX, p.primary))
                    .child(div().text_size(px(TEXT_12_5_PX)).font_weight(FontWeight::MEDIUM).font_features(mandara_ui::fonts::tabular_nums()).text_color(p.on_surface.hsla()).child(mandara_ui::bidi::ltr_isolate(&format!("{} / {}", su::human_size(j.done), su::human_size(j.total)))))
            })
        });
        let outcome = u.outcome.as_ref().map(|r| match r {
            Ok(report) => super::form::note(&describe(report), false, p),
            Err(e) => super::form::note(e, true, p),
        });
        let error = u.error.as_ref().map(|e| super::form::note(e, true, p));
        let blocked_note = blocked.map(|why| {
            div()
                .px(px(SPACE_14_PX))
                .py(px(SPACE_10_PX))
                .rounded(px(RADIUS_12_PX))
                .bg(p.warning_amber.with_alpha(ALPHA_12).hsla())
                .row()
                .items_center()
                .gap(px(SPACE_8_PX))
                .text_size(px(TEXT_12_5_PX))
                .child(icon("package", ICON_14_PX, p.warning_amber))
                .child(why)
        });

        let method = div()
            .row()
            .items_start()
            .gap(px(SPACE_10_PX))
            .rounded(px(SHAPE_LG_PX))
            .bg(p.surface_container_low.hsla())
            .p(px(SPACE_14_PX))
            .child(icon("info", ICON_14_PX, p.on_surface_variant))
            .child(div().flex_1().min_w(px(0.0)).text_size(px(TEXT_12_PX)).line_height(px(LEADING_19_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(t("Updates install as small binary patches against the version you have, checked byte for byte. If a patch can't be used, Mandara falls back to the full download automatically. Mandara's own plugins are built in and update with the shell."))));

        let plugin_banner = self.plugin_updates_banner(p, cx);
        let settings = self.rows_plain(registry::in_section(Section::About), self.page.column_w - 2.0 * SPACE_20_PX, cfg, p, cx);

        div()
            .id("about-updates")
            .relative()
            .overflow_hidden()
            .rounded(px(SHAPE_XL_PX))
            .bg(p.surface_container.hsla())
            .when(available.is_some() && visual.tone == Tone::None, |el| el.child(div().absolute().inset_0().bg(p.primary.with_alpha(ALPHA_12).hsla())))
            .children(fill::layer(&visual, mandara_ui::bidi::rtl(), p))
            .child(
                div()
                    .relative()
                    .p(px(SPACE_20_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_14_PX))
                    .child(status)
                    .children(incoming)
                    .children(progress)
                    .children(outcome)
                    .children(error)
                    .children(blocked_note)
                    .child(actions)
                    .child(method)
                    .children(plugin_banner)
                    .child(settings),
            )
            .into_any_element()
    }
}

/// `SharedString` for element ids built from plugin ids.
pub(super) fn id_for(prefix: &str, id: &str) -> SharedString {
    SharedString::from(format!("{prefix}-{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_successful_retry_replaces_offers_and_clears_the_previous_error() {
        let mut updates = Updates { plugin_message: Some((false, "network error".into())), ..Default::default() };
        updates.plugins_checked(vec![plugins::PluginUpdate { id: "picker".into(), ..Default::default() }], Some(1), 0);
        assert!(updates.plugin_message.is_none());
        assert_eq!(updates.plugins[0].id, "picker");
    }

    #[test]
    fn a_missing_check_is_not_a_check_that_found_nothing() {
        let plugin = |id: &str| plugins::PluginUpdate { id: id.into(), ..Default::default() };
        let mut updates = Updates::default();
        updates.plugins_reload(None);
        assert_eq!(updates.plugins_checked_at, None);
        updates.plugins_reload(Some((10, Vec::new())));
        assert_eq!(updates.plugins_checked_at, Some(10));
        // The shell checked while Studio was open.
        updates.plugins_reload(Some((20, vec![plugin("picker")])));
        assert_eq!((updates.plugins_checked_at, updates.plugins.len()), (Some(20), 1));
        updates.plugins_reload(Some((15, Vec::new())));
        assert_eq!(updates.plugins.len(), 1, "an older answer changes nothing");
        updates.checking = true;
        updates.plugins_reload(Some((30, Vec::new())));
        assert_eq!(updates.plugins.len(), 1, "nor does one read during a check");
        updates.plugins_checked(Vec::new(), Some(40), 0);
        assert_eq!(updates.plugins_checked_at, Some(40));
        // A check that worked since clears an error, not an update's result.
        updates.checking = false;
        updates.plugin_message = Some((false, "offline".into()));
        updates.plugins_reload(Some((50, Vec::new())));
        assert_eq!(updates.plugin_message, None);
        updates.plugin_message = Some((true, "updated".into()));
        updates.plugins_reload(Some((60, Vec::new())));
        assert!(updates.plugin_message.is_some());
    }

    #[test]
    fn checking_preserves_a_completed_update_message() {
        let mut updates = Updates { plugin_message: Some((true, "updated".into())), ..Default::default() };
        updates.plugins_checked(Vec::new(), Some(1), 0);
        assert_eq!(updates.plugin_message, Some((true, "updated".into())));
    }

    #[test]
    fn a_check_cannot_restore_an_offer_that_failed_while_it_was_running() {
        let mut updates = Updates { checking: true, ..Default::default() };
        let started = updates.plugin_apply_revision;
        updates.plugin_applied("picker", true);
        updates.plugin_message = Some((false, "download unavailable".into()));
        updates.plugins_checked(["picker", "other"].map(|id| plugins::PluginUpdate { id: id.into(), ..Default::default() }).into(), Some(1), started);
        assert_eq!(updates.plugins.iter().map(|plugin| plugin.id.as_str()).collect::<Vec<_>>(), ["other"]);
        assert_eq!(updates.plugin_message, Some((false, "download unavailable".into())));
    }
}
