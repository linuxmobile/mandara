//! Debounce theme exports without retaining configuration on animation frames.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use gpui::{App, Global, Task};
use mandara_services::app_themes::worker::{Inputs, Worker};

struct AppThemeWorker(Worker);
impl Global for AppThemeWorker {}

/// Whether the GTK 4 theme on disk is the light or the dark one, so a live
/// light/dark switch is announced to GTK and other clients only once their
/// stylesheets hold it. The mode is compared, not a count of exports: a
/// wallpaper's palette, or one from an edited settings file, is only asked
/// for after the switch.
#[derive(Default)]
pub struct PaletteExports {
    on_disk: AtomicU8,
    /// Woken when `on_disk` changes.
    writer: OnceLock<async_channel::Sender<()>>,
}

/// Nothing is written: App templates or its GTK 4 theme is off.
const NOTHING: u8 = 0;
/// To be written for the first time since the shell started.
const UNKNOWN: u8 = 1;
const LIGHT: u8 = 2;
const DARK: u8 = 3;

impl PaletteExports {
    const fn mode(dark: bool) -> u8 {
        if dark { DARK } else { LIGHT }
    }

    fn set(&self, on_disk: u8) {
        if self.on_disk.swap(on_disk, Ordering::AcqRel) != on_disk && let Some(writer) = self.writer.get() {
            // Full: it is already woken.
            let _ = writer.try_send(());
        }
    }

    /// Whether the GTK 4 theme is exported at all.
    fn exporting(&self, on: bool) {
        if !on {
            self.set(NOTHING);
        } else if self.on_disk.load(Ordering::Acquire) == NOTHING {
            self.set(UNKNOWN);
        }
    }

    /// An export of the light or `dark` palette is over.
    fn finished(&self, dark: bool) {
        if self.on_disk.load(Ordering::Acquire) != NOTHING {
            self.set(Self::mode(dark));
        }
    }

    /// Whether the other mode's palette is on disk.
    fn behind(&self, dark: bool) -> bool {
        self.on_disk.load(Ordering::Acquire) == Self::mode(!dark)
    }

    /// Whether the desktop can be told to turn light or `dark`.
    pub fn ready(&self, dark: bool) -> bool {
        let on_disk = self.on_disk.load(Ordering::Acquire);
        on_disk == NOTHING || on_disk == Self::mode(dark)
    }

    /// `writer` tells the desktop, and is woken to look again.
    pub fn wakes(&self, writer: async_channel::Sender<()>) {
        let _ = self.writer.set(writer);
    }
}

#[derive(Default)]
struct PaletteExportsGlobal(Arc<PaletteExports>);
impl Global for PaletteExportsGlobal {}

/// The shared export gate; the desktop theme writer waits on it before it
/// announces a color-scheme change to running apps.
pub fn palette_exports(cx: &mut App) -> Arc<PaletteExports> {
    if cx.try_global::<PaletteExportsGlobal>().is_none() {
        cx.set_global(PaletteExportsGlobal::default());
    }
    cx.global::<PaletteExportsGlobal>().0.clone()
}

/// A theme crossfade or slider drag writes once after it settles.
const SETTLE_MILLIS: u64 = 600;
const SETTLE: Duration = Duration::from_millis(SETTLE_MILLIS);
/// A switch between light and dark is one step, and the desktop is told
/// about it once it is written: only what comes with it is waited for.
const SWITCH_SETTLE: Duration = Duration::from_millis(100);

pub fn app_theme_targets(
    i: &mandara_config::IntegrationsConfig,
) -> (
    mandara_theme::templates::Targets,
    mandara_theme::templates::AppTargets,
) {
    mandara_services::app_themes::worker::targets(i)
}

fn inputs(palette: mandara_theme::MandaraPalette, cx: &App) -> Inputs {
    let store = super::config(cx);
    let cfg = store.read(cx).get();
    let engine = mandara_core::theme_entity(cx);
    let engine = engine.read(cx);
    let image = image(cfg, palette.is_dark).to_path_buf();
    Inputs {
        palette,
        source: engine.source().clone(),
        adjustments: *engine.adjustments(),
        integrations: cfg.integrations.clone(),
        font_family: cfg.typography.ui_font.clone(),
        image,
    }
}

fn image(cfg: &mandara_config::ShellConfig, dark: bool) -> &std::path::Path {
    let variant = if dark {
        &cfg.wallpaper.variants.dark
    } else {
        &cfg.wallpaper.variants.light
    };
    variant
        .as_deref()
        .filter(|path| !path.as_os_str().is_empty())
        .or(cfg.wallpaper.path.as_deref())
        .unwrap_or_else(|| std::path::Path::new(""))
}

pub fn app_theme_status(cx: &App) -> std::sync::Arc<mandara_services::app_themes::apply::Report> {
    cx.try_global::<AppThemeWorker>()
        .map(|worker| worker.0.status())
        .unwrap_or_default()
}

pub fn export_app_themes_report(
    palette: mandara_theme::MandaraPalette,
    cx: &mut App,
) -> Task<std::sync::Arc<mandara_services::app_themes::apply::Report>> {
    submit(palette, true, cx)
}

fn submit(
    palette: mandara_theme::MandaraPalette,
    force: bool,
    cx: &mut App,
) -> Task<std::sync::Arc<mandara_services::app_themes::apply::Report>> {
    if cx.try_global::<AppThemeWorker>().is_none() {
        cx.set_global(AppThemeWorker(Default::default()));
    }
    let reply = cx
        .global::<AppThemeWorker>()
        .0
        .submit(inputs(palette, cx), force);
    cx.spawn(async move |cx| {
        let report = reply.recv().await.unwrap_or_else(|_| {
            std::sync::Arc::new(mandara_services::app_themes::apply::Report {
                errors: [(
                    "export".into(),
                    "a newer app-theme request replaced this one".into(),
                )]
                .into(),
                ..Default::default()
            })
        });
        cx.update(|cx| cx.refresh_windows());
        report
    })
}

pub fn export_app_themes(
    palette: mandara_theme::MandaraPalette,
    cx: &mut App,
) -> Task<Vec<std::path::PathBuf>> {
    let report = submit(palette, false, cx);
    cx.spawn(async move |_| report.await.files.clone())
}

pub fn init_app_theme_sync(cx: &mut App) {
    let mut last: Option<Inputs> = None;
    let pending: Rc<RefCell<Option<Task<()>>>> = Rc::default();
    let exports = palette_exports(cx);
    let on_change = Rc::new(RefCell::new(move |cx: &mut App| {
        let store = super::config(cx);
        let cfg = store.read(cx).get();
        let engine = mandara_core::theme_entity(cx);
        let engine = engine.read(cx);
        let exporting = cfg.integrations.gtk4
            || !cfg.integrations.app_themes.enabled.is_empty()
            || !cfg.integrations.app_themes.user.is_empty();
        exports.exporting(exporting);
        if last.as_ref().is_some_and(|last| {
            last.palette == *engine.target()
                && last.source == *engine.source()
                && last.adjustments == *engine.adjustments()
                && last.integrations == cfg.integrations
                && last.font_family == cfg.typography.ui_font
                && last.image == image(cfg, engine.is_dark())
        }) {
            return;
        }
        last = Some(inputs(engine.target().clone(), cx));
        let dark = engine.target().is_dark;
        let settle = if exports.behind(dark) { SWITCH_SETTLE } else { SETTLE };
        let exports = exports.clone();
        *pending.borrow_mut() = Some(cx.spawn(async move |cx| {
            cx.background_executor().timer(settle).await;
            let task = cx.update(|cx| {
                export_app_themes(mandara_core::theme_entity(cx).read(cx).target().clone(), cx)
            });
            let files = task.await;
            exports.finished(dark);
            cx.update(|cx| crate::powerctl::hooks::templates_rendered(&files, cx));
        }));
    }));
    (on_change.borrow_mut())(cx);
    let on_theme = on_change.clone();
    cx.observe(&mandara_core::theme_entity(cx), move |_, cx| {
        (on_theme.borrow_mut())(cx)
    })
    .detach();
    cx.observe(&super::config(cx), move |_, cx| {
        (on_change.borrow_mut())(cx)
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The desktop is told about a mode once its palette is on disk, or
    /// when none is written.
    #[test]
    fn a_mode_is_announced_once_its_palette_is_written() {
        let exports = PaletteExports::default();
        let (wake, woken) = async_channel::bounded(1);
        exports.wakes(wake);
        assert!(exports.ready(true) && exports.ready(false), "nothing is exported");
        exports.finished(true);
        assert!(exports.ready(false), "still not");

        exports.exporting(true);
        assert!(!exports.ready(true) && !exports.ready(false) && !exports.behind(true), "not written yet");
        exports.finished(false);
        assert!(exports.ready(false) && !exports.ready(true) && exports.behind(true));
        assert!(woken.try_recv().is_ok());
        exports.exporting(true);
        exports.finished(false);
        assert!(exports.ready(false) && woken.try_recv().is_err(), "nothing changed");

        exports.finished(true);
        assert!(exports.ready(true) && !exports.ready(false) && woken.try_recv().is_ok());
        exports.exporting(false);
        assert!(exports.ready(false) && woken.try_recv().is_ok(), "switched off: nobody waits any longer");
    }
}
