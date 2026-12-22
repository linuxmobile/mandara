//! Keeps the Dux icon theme in step with the palette.
//!
//! The theme is regenerated in the background whenever the palette or the
//! Dux settings change; when it lands, the shell's icon caches are dropped
//! so the launcher and dock show the new icons without a restart.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::App;

use mandara_config::ShellConfig;
use mandara_services::icons::dux::{self, DuxSettings};
use mandara_theme::{MandaraPalette, PaletteAdjustments, ThemeSource};

use crate::state::config;

/// The generator settings for `cfg`.
pub fn settings(cfg: &ShellConfig) -> DuxSettings {
    let dux = &cfg.appearance.dux_icons;
    DuxSettings {
        shape: dux.shape.clone(),
        app_style: dux.app_style.clone(),
        files_style: dux.files_style.clone(),
        gradient: dux.gradient,
        highlight: dux.highlight,
        shadow: dux.shadow,
        finish_strength: dux.finish_strength,
        small_sizes: dux.small_sizes,
        symbolic: dux.symbolic,
        folder_colors: dux.folder_colors,
        monograms: dux.monograms,
        contrast: cfg.theme.adjustments.contrast,
    }
}

/// The icon theme the shell should use: Dux's when it is on, else the
/// configured one.
pub fn effective_icon_theme(cfg: &ShellConfig) -> Option<String> {
    if cfg.appearance.dux_icons.enabled {
        Some(dux::THEME_NAME.to_string())
    } else {
        cfg.appearance.icon_theme.clone()
    }
}

/// Starts keeping the generated theme current.
pub fn init(cx: &mut App) {
    let state: Rc<RefCell<State>> = Rc::new(RefCell::new(State::default()));
    rebuild(cx, &state);
    cx.observe(&mandara_core::theme_entity(cx), {
        let state = state.clone();
        move |_, cx| rebuild(cx, &state)
    })
    .detach();
    cx.observe(&config(cx), move |_, cx| rebuild(cx, &state)).detach();
}

/// How long a change settles before a build starts: a wallpaper theme
/// resolves right after startup, and the first build should already see it.
const BUILD_SETTLE: std::time::Duration = std::time::Duration::from_millis(150);

#[derive(Default)]
struct State {
    /// What the last requested build was made from.
    stamp: Option<String>,
    /// A build is running; the newest request waits for it.
    running: bool,
    waiting: Option<Job>,
}

struct Job {
    palette: MandaraPalette,
    other: Option<(bool, ThemeSource, PaletteAdjustments)>,
    settings: DuxSettings,
    dir: std::path::PathBuf,
}

fn rebuild(cx: &mut App, state: &Rc<RefCell<State>>) {
    let cfg = config(cx).read(cx).snapshot();
    if !cfg.appearance.dux_icons.enabled {
        return;
    }
    let scheme = cfg.appearance.dux_icons.scheme.clone();
    let settings = settings(&cfg);
    let (palette, other) = {
        let engine = mandara_core::theme_entity(cx).read(cx);
        // A wallpaper theme shows a stand-in until it resolves: wait for
        // its colours instead of building from the stand-in.
        if !engine.is_resolved() {
            return;
        }
        let other = forced_dark(&scheme, engine.is_dark()).map(|dark| (dark, engine.source().clone(), *engine.adjustments()));
        (engine.target().clone(), other)
    };
    let stamp = format!("{scheme}|{}|{}|{settings:?}", palette.primary_container.to_hex_rgb_bare(), palette.primary.to_hex_rgb_bare());
    let Some(dir) = dux::theme_dir() else { return };
    let mut s = state.borrow_mut();
    if s.stamp.as_deref() == Some(stamp.as_str()) {
        return;
    }
    s.stamp = Some(stamp);
    let job = Job { palette, other, settings, dir };
    if s.running {
        s.waiting = Some(job);
        return;
    }
    s.running = true;
    drop(s);
    start(cx, state, job);
}

/// Builds `job`, then the newest waiting one, until nothing waits: one
/// build at a time, so an older palette can never land after a newer one.
fn start(cx: &mut App, state: &Rc<RefCell<State>>, job: Job) {
    let state = state.clone();
    cx.spawn(async move |cx| {
        let mut job = job;
        let mut dirty = false;
        loop {
            cx.background_executor().timer(BUILD_SETTLE).await;
            if let Some(next) = state.borrow_mut().waiting.take() {
                job = next;
            }
            let Job { palette, other, settings, dir } = job;
            let built = cx
                .background_executor()
                .spawn(async move {
                    let palette = match other {
                        Some((dark, source, adjustments)) => source.resolve(dark).map(|resolved| resolved.palette.adjusted(&adjustments)).unwrap_or(palette),
                        None => palette,
                    };
                    dux::ensure_current(&dir, &palette, &settings)
                })
                .await;
            if let Err(error) = &built {
                tracing::warn!("dux icons: {error}");
            }
            dirty |= built.is_ok();
            let next = {
                let mut state = state.borrow_mut();
                match state.waiting.take() {
                    Some(next) => Some(next),
                    None => {
                        state.running = false;
                        None
                    }
                }
            };
            match next {
                Some(next) => job = next,
                None => {
                    if dirty {
                        cx.update(|cx| {
                            // The theme was rebuilt under the same paths: its
                            // decoded bitmaps and the dock's baked tiles must
                            // go for the new ones to be drawn.
                            crate::icon_raster::forget_all(cx);
                            crate::plugins::workspaces::clear_icon_cache();
                            crate::icon_theme::refresh();
                            cx.refresh_windows();
                        });
                    }
                    return;
                }
            }
        }
    })
    .detach();
}

/// The mode a [`DuxIconsConfig::scheme`] forces when it differs from the
/// shell's own look (`system`, light and dark included).
fn forced_dark(scheme: &str, shell_dark: bool) -> Option<bool> {
    let dark = match scheme {
        "light" => false,
        "dark" => true,
        _ => return None,
    };
    (dark != shell_dark).then_some(dark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_follow_the_config() {
        let mut cfg = ShellConfig::default();
        cfg.appearance.dux_icons.shape = "circle".into();
        cfg.appearance.dux_icons.folder_colors = true;
        let settings = settings(&cfg);
        assert_eq!(settings.shape, "circle");
        assert!(settings.folder_colors);
        assert_eq!(effective_icon_theme(&cfg), cfg.appearance.icon_theme);
        cfg.appearance.dux_icons.enabled = true;
        assert_eq!(effective_icon_theme(&cfg).as_deref(), Some(dux::THEME_NAME));
    }

    #[test]
    fn schemes_only_force_the_other_mode() {
        assert_eq!(forced_dark("system", true), None);
        assert_eq!(forced_dark("system", false), None);
        assert_eq!(forced_dark("dark", true), None);
        assert_eq!(forced_dark("light", false), None);
        assert_eq!(forced_dark("dark", false), Some(true));
        assert_eq!(forced_dark("light", true), Some(false));
    }
}
