//! Which GPUI display shows which output, and the output full-screen
//! overlays open on.
//!
//! GPUI and the xdg-output query ([`mandara_core::query_outputs`]) bind
//! outputs on separate Wayland connections, so their lists can come in
//! different orders (a compositor reload re-announces outputs). Pairing
//! them by position gave surfaces the other monitor's size; everything
//! pairs by output name here ([`mandara_core::pair_displays`]).

use gpui::{App, DisplayId};
use mandara_config::outputs::{DisplaysConfig, SurfaceKind, assignment};
use mandara_core::{DisplayKey, OutputGeometry};

/// Used when no output reports a size.
const FALLBACK_SIZE: (f32, f32) = (1920.0, 1080.0);

/// The measured outputs. [`crate::overlays::Outputs`] is measured off the UI
/// thread at startup and again on every display or scale change; asking the
/// compositor here would block the UI thread on a Wayland round trip each
/// time an overlay opens. Only the shell sets that global: Studio (and any
/// other process using these helpers) has none, so it asks the compositor
/// through [`mandara_core::query_outputs`], whose connection is kept between
/// calls.
pub fn geometries(cx: &App) -> Vec<OutputGeometry> {
    match cx.try_global::<crate::overlays::Outputs>() {
        Some(measured) => measured.0.clone(),
        None => mandara_core::query_outputs().unwrap_or_default(),
    }
}

fn keys(cx: &App) -> Vec<DisplayKey> {
    cx.displays().iter().map(|d| DisplayKey::of(d.as_ref())).collect()
}

/// Every display with its output's geometry (by name).
pub fn paired(cx: &App) -> Vec<(DisplayId, Option<OutputGeometry>)> {
    mandara_core::pair_displays(&keys(cx), &geometries(cx))
}

/// [`paired`] against a given output list (a fresh measurement).
fn paired_with(outputs: &[OutputGeometry], cx: &App) -> Vec<(DisplayId, Option<OutputGeometry>)> {
    mandara_core::pair_displays(&keys(cx), outputs)
}

/// The GPUI display showing output `name`.
pub fn display_for(name: &str, cx: &App) -> Option<DisplayId> {
    paired(cx).into_iter().find(|(_, g)| g.as_ref().is_some_and(|g| g.name == name)).map(|(id, _)| id)
}

/// The compositor's focused monitor as of the last navigation or focus
/// change (see [`watch_focused_monitor`]).
#[derive(Default)]
struct ActiveMonitor {
    name: Option<String>,
    /// The newest refresh asked for; older answers are dropped.
    generation: u64,
}
impl gpui::Global for ActiveMonitor {}

impl ActiveMonitor {
    /// Takes the compositor's answer to the refresh `generation`. No name
    /// leaves what is known: the compositor may just have named the monitor
    /// itself.
    fn answered(&mut self, generation: u64, name: Option<String>) {
        if self.generation == generation && name.is_some() {
            self.name = name;
        }
    }
}

/// Keeps the focused monitor current. What the compositor says of its own
/// accord counts at once; it is also asked, off the UI thread, whenever
/// navigation or focus changes, so [`focused_monitor`] never has to block on
/// its IPC socket.
pub fn watch_focused_monitor(hub: &gpui::Entity<crate::hub::Hub>, cx: &mut App) {
    use crate::hub::Domains;
    cx.set_global(ActiveMonitor::default());
    let mut last = None;
    let mut heard = (None, None);
    cx.observe(hub, move |hub, cx| {
        let token = hub.read(cx).revision(Domains::NAVIGATION.union(Domains::FOCUS));
        if last == Some(token) {
            return;
        }
        last = Some(token);
        if let Some(name) = newly_focused(&mut heard, hub.read(cx)) {
            cx.global_mut::<ActiveMonitor>().name = Some(name);
        }
        let Some(backend) = hub.read(cx).compositor.clone() else { return };
        let generation = {
            let state = cx.global_mut::<ActiveMonitor>();
            state.generation = state.generation.wrapping_add(1);
            state.generation
        };
        cx.spawn(async move |cx| {
            let name = cx.background_executor().spawn(async move { backend.get_monitors().ok().and_then(|list| list.into_iter().find(|m| m.active).map(|m| m.name)) }).await;
            cx.update(|cx| {
                cx.global_mut::<ActiveMonitor>().answered(generation, name);
            });
        })
        .detach();
    })
    .detach();
}

/// The output whose desktop the pointer is over, as the wallpaper renderer
/// last reported it (`None` while the pointer is over a window or a shell
/// surface, and in the GPUI wallpaper fallback, which reports nothing).
#[derive(Default)]
struct CursorOutput(Option<String>);
impl gpui::Global for CursorOutput {}

/// Records the pointer-over-desktop output (see [`CursorOutput`]).
pub fn set_cursor_output(name: Option<String>, cx: &mut App) {
    cx.default_global::<CursorOutput>().0 = name;
}

/// The monitor that got the focus since `heard`, the focused window's and
/// the focused monitor as they were: the window's, else the compositor's
/// word. A window that only lost the focus (to a panel) says nothing.
fn newly_focused(heard: &mut (Option<String>, Option<String>), hub: &crate::hub::Hub) -> Option<String> {
    let now = (hub.focused.as_ref().map(|c| c.monitor.clone()).filter(|m| !m.is_empty()), hub.focused_monitor.clone());
    let before = std::mem::replace(heard, now.clone());
    now.0.filter(|m| before.0.as_ref() != Some(m)).or_else(|| now.1.filter(|m| before.1.as_ref() != Some(m)))
}

/// The monitor you're on, in the order the evidence wins: the desktop under
/// the pointer (keyboard focus stays on another output while the cursor
/// rests on an empty workspace, and overlays belong where the cursor is),
/// else the compositor's focused monitor (an empty workspace has no focused
/// window), else the focused window's.
pub fn focused_monitor(cx: &App) -> Option<String> {
    let hub = cx.try_global::<crate::hub::GlobalHub>()?.0.read(cx);
    let cursor = cx.try_global::<CursorOutput>().and_then(|c| c.0.clone());
    let active = cx.try_global::<ActiveMonitor>().and_then(|a| a.name.clone());
    choose_monitor(cursor, active, hub.focused.as_ref().map(|c| c.monitor.clone()))
}

/// The first known monitor, in [`focused_monitor`]'s precedence order;
/// blank names (a focused client that reports no output) count as unknown.
fn choose_monitor(cursor: Option<String>, active: Option<String>, focused_window: Option<String>) -> Option<String> {
    [cursor, active, focused_window].into_iter().flatten().find(|name| !name.trim().is_empty())
}

/// The output a surface of `kind` opens on: the monitor you're on when
/// `kind` may show there, else the main display, else the first output it
/// may show on. A choice that allows no connected output allows them all.
pub fn pick_output<'a>(outputs: &'a [OutputGeometry], focused: Option<&str>, displays: &DisplaysConfig, kind: SurfaceKind) -> Option<&'a OutputGeometry> {
    let allowed: Vec<&OutputGeometry> = outputs.iter().filter(|o| assignment(displays, kind, &o.name)).collect();
    let allowed = if allowed.is_empty() { outputs.iter().collect() } else { allowed };
    let named = |name: Option<&str>| name.and_then(|n| allowed.iter().copied().find(|o| o.name.eq_ignore_ascii_case(n.trim())));
    named(focused).or_else(|| named(displays.primary.as_deref())).or_else(|| allowed.first().copied())
}

/// Which display a transient surface (toasts, OSD) of `kind` opens on.
/// `None` lets the compositor pick (the focused output) when every output
/// may show it; `focused` is asked only otherwise.
pub fn transient_display(kind: SurfaceKind, focused: impl FnOnce(&App) -> Option<String>, cx: &App) -> Option<DisplayId> {
    let outputs = &cx.try_global::<crate::overlays::Outputs>()?.0;
    let displays = &crate::state::config(cx).read(cx).get().displays;
    if outputs.iter().all(|o| assignment(displays, kind, &o.name)) {
        return None;
    }
    let name = pick_output(outputs, focused(cx).as_deref(), displays, kind)?.name.clone();
    display_for(&name, cx)
}

/// Where a full-screen overlay (launcher, window switcher, prompts) opens:
/// [`pick_output`] for [`SurfaceKind::Overlays`] over the current
/// measurement ([`geometries`]), with that output's display and logical size. The
/// display is passed explicitly, so the size always matches the output the
/// compositor puts the surface on.
pub fn overlay_target(cx: &App) -> (Option<DisplayId>, (f32, f32)) {
    let (display, size, _) = overlay_target_with_output(cx);
    (display, size)
}

/// The overlay target with its connector name retained for surface settings.
pub fn overlay_target_with_output(cx: &App) -> (Option<DisplayId>, (f32, f32), Option<String>) {
    let outputs = geometries(cx);
    let geo = overlay_output(&outputs, cx);
    let Some(geo) = geo else { return (None, FALLBACK_SIZE, None) };
    let display = paired_with(&outputs, cx).into_iter().find(|(_, g)| g.as_ref().is_some_and(|g| g.name == geo.name)).map(|(id, _)| id);
    (display, logical_size(geo), Some(geo.name.clone()))
}

/// An output's logical size (xdg-output: already divided by its scale), the
/// size a full-screen overlay on it takes.
pub fn logical_size(geo: &OutputGeometry) -> (f32, f32) {
    (geo.width as f32, geo.height as f32)
}

/// The output among `outputs` that full-screen overlays open on.
pub fn overlay_output<'a>(outputs: &'a [OutputGeometry], cx: &App) -> Option<&'a OutputGeometry> {
    pick_output(outputs, focused_monitor(cx).as_deref(), &crate::state::config(cx).read(cx).get().displays, SurfaceKind::Overlays)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_config::outputs::ScreenChoice;

    fn out(name: &str) -> OutputGeometry {
        OutputGeometry { name: name.into(), x: 0, y: 0, width: 2560, height: 1440 }
    }

    fn names(o: Option<&OutputGeometry>) -> Option<&str> {
        o.map(|o| o.name.as_str())
    }

    #[test]
    #[test]
    fn a_failed_question_keeps_the_known_display() {
        let mut state = ActiveMonitor { name: Some("DP-2".into()), generation: 2 };
        state.answered(2, None);
        assert_eq!(state.name.as_deref(), Some("DP-2"));
        state.answered(1, Some("DP-1".into()));
        assert_eq!(state.name.as_deref(), Some("DP-2"), "an older answer");
        state.answered(2, Some("DP-1".into()));
        assert_eq!(state.name.as_deref(), Some("DP-1"));
    }

    #[test]
    fn what_the_compositor_says_counts_at_once() {
        let window = |m: &str| Some(mandara_compositor::ClientInfo { monitor: m.into(), ..Default::default() });
        let (mut heard, mut hub) = ((None, None), crate::hub::Hub::default());
        hub.focused = window("DP-1");
        hub.focused_monitor = Some("DP-1".into());
        assert_eq!(newly_focused(&mut heard, &hub).as_deref(), Some("DP-1"));
        hub.focused = None;
        assert_eq!(newly_focused(&mut heard, &hub), None, "a panel took the focus");
        hub.focused_monitor = Some("DP-2".into());
        assert_eq!(newly_focused(&mut heard, &hub).as_deref(), Some("DP-2"), "an empty display");
        hub.focused = window("DP-1");
        assert_eq!(newly_focused(&mut heard, &hub).as_deref(), Some("DP-1"), "its monitor is heard a moment later");
        hub.focused_monitor = Some("DP-1".into());
        assert_eq!(newly_focused(&mut heard, &hub).as_deref(), Some("DP-1"));
        assert_eq!(newly_focused(&mut heard, &hub), None);
    }

    #[test]
    fn overlays_open_on_the_monitor_you_are_on() {
        let outputs = [out("DP-1"), out("DP-2")];
        let cfg = DisplaysConfig::default();
        assert_eq!(names(pick_output(&outputs, Some("DP-2"), &cfg, SurfaceKind::Overlays)), Some("DP-2"));
        assert_eq!(names(pick_output(&outputs, Some("DP-1"), &cfg, SurfaceKind::Overlays)), Some("DP-1"));
        assert_eq!(names(pick_output(&outputs, None, &cfg, SurfaceKind::Overlays)), Some("DP-1"), "focus unknown: the first output");
        let main = DisplaysConfig { primary: Some("DP-2".into()), ..Default::default() };
        assert_eq!(names(pick_output(&outputs, None, &main, SurfaceKind::Overlays)), Some("DP-2"), "focus unknown: the main display");
    }

    #[test]
    fn the_cursor_desktop_wins_over_keyboard_focus() {
        let some = |name: &str| Some(name.to_string());
        assert_eq!(choose_monitor(some("eDP-1"), some("HDMI-A-1"), some("HDMI-A-1")), some("eDP-1"), "the pointer's desktop");
        assert_eq!(choose_monitor(None, some("HDMI-A-1"), some("eDP-1")), some("HDMI-A-1"), "the compositor's focused monitor next");
        assert_eq!(choose_monitor(None, None, some("eDP-1")), some("eDP-1"), "the focused window's monitor last");
        assert_eq!(choose_monitor(some("  "), some(""), None), None, "blank names are unknown");
    }

    #[test]
    fn overlays_stay_on_the_displays_they_are_given() {
        // Issue #18: the main display is DP-2 and on-screen displays show
        // only there; the launcher and switcher follow even with DP-1 focused.
        let outputs = [out("DP-1"), out("DP-2")];
        let mut cfg = DisplaysConfig { primary: Some("DP-2".into()), ..Default::default() };
        cfg.surfaces.osd.show_on = ScreenChoice::Primary;
        assert_eq!(names(pick_output(&outputs, Some("DP-1"), &cfg, SurfaceKind::Overlays)), Some("DP-2"));
        assert_eq!(names(pick_output(&outputs, Some("DP-1"), &cfg, SurfaceKind::Osd)), Some("DP-2"));
        cfg.surfaces.get_mut(SurfaceKind::Overlays).show_on = ScreenChoice::All;
        assert_eq!(names(pick_output(&outputs, Some("DP-1"), &cfg, SurfaceKind::Overlays)), Some("DP-1"), "overlays set on their own");
        cfg.surfaces.osd = mandara_config::outputs::ScreenSet { show_on: ScreenChoice::Selected, outputs: vec!["HDMI-A-1".into()] };
        assert_eq!(names(pick_output(&outputs, Some("DP-1"), &cfg, SurfaceKind::Osd)), Some("DP-1"), "a disconnected choice allows every output");
    }
}
