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

#[derive(Default)]
struct State {
    /// What the last started build was made from.
    stamp: Option<String>,
    /// Bumped per build, so a slow older one never wins.
    generation: u64,
}

fn rebuild(cx: &mut App, state: &Rc<RefCell<State>>) {
    let cfg = config(cx).read(cx).snapshot();
    if !cfg.appearance.dux_icons.enabled {
        return;
    }
    let palette = mandara_core::theme_entity(cx).read(cx).target().clone();
    let settings = settings(&cfg);
    let stamp = format!("{}|{}|{settings:?}", palette.primary.to_hex_rgb_bare(), palette.on_primary.to_hex_rgb_bare());
    let generation = {
        let mut state = state.borrow_mut();
        if state.stamp.as_deref() == Some(stamp.as_str()) {
            return;
        }
        state.stamp = Some(stamp);
        state.generation += 1;
        state.generation
    };
    let Some(dir) = dux::theme_dir() else { return };
    let state = state.clone();
    cx.spawn(async move |cx| {
        let built = cx.background_executor().spawn(async move { dux::ensure_current(&dir, &palette, &settings) }).await;
        if state.borrow().generation != generation {
            return;
        }
        if built.is_ok() {
            cx.update(|cx| {
                // The theme was rebuilt under the same paths: its decoded
                // bitmaps and the dock's baked tiles must go for the new
                // ones to be drawn.
                crate::icon_raster::forget_all(cx);
                crate::plugins::workspaces::clear_icon_cache();
                crate::icon_theme::refresh();
                cx.refresh_windows();
            });
        }
    })
    .detach();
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
}
