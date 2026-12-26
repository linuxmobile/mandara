//! Desktop cards, each on its **own small layer surface** on the Bottom
//! layer (`mandara-desktop`), sized to the piece.
//!
//! Resource rules (they are what makes these affordable):
//!
//! * nothing exists while no card is placed (`[[desktop.widgets.items]]`
//!   of kind `card`, see [`mandara_config::desktop_cards`]);
//! * a surface is created only while its card is *visible* and destroyed
//!   when it hides;
//! * surfaces are as small as the card (a full-output GPUI surface costs
//!   ~130 MiB of VRAM at 4K; a 2560 × 140 strip a few MiB) and take input
//!   only on the card itself.
//!
//! The host reconciles the open surfaces with the config, the outputs and
//! the plugin switches whenever one of them changes — never per frame.


use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, Global, Pixels, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, point, px, size,
};
use mandara_config::ShellConfig;
use mandara_config::desktop_cards as dc;
use mandara_config::desktop_widgets::{DesktopWidget, Placement};
use mandara_core::SurfaceRole;
use mandara_services::PlaybackStatus;
use mandara_theme::MandaraPalette;

use crate::bar::layout::{self, Metrics};
use crate::state::config;

/// Layer-shell exclusive zone `-1`: placed against the whole output,
/// ignoring other surfaces' reserved zones.
const IGNORE_ZONES: f32 = -1.0;

/// Transparent room around a card for its soft shadow (outside the input
/// region, so it never catches clicks).
pub const SHADOW_PAD_PX: f32 = 14.0;
/// Card sheen and rim strengths.
const SHEEN: (f32, f32) = (0.02, -0.01);
const RIM_LIGHT_ALPHA: f32 = 0.14;
const RIM_SHADOW_ALPHA: f32 = 0.28;

/// What a visible card needs from the media & audio state.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaPresence {
    /// A player is loaded (playing or paused).
    pub active: bool,
}

impl MediaPresence {
    pub fn of(cx: &App) -> Self {
        let hub = crate::hub::hub(cx);
        let h = hub.read(cx);
        let m = h.media.as_ref();
        Self {
            active: m.is_some_and(|m| m.status != PlaybackStatus::Stopped),
        }
    }
}

fn card_opts<T: serde::de::DeserializeOwned + Default>(w: &DesktopWidget) -> T {
    dc::as_card(w).map(dc::options).unwrap_or_default()
}

/// A card's own size (logical px, without the shadow pad) on an `output`.
pub fn card_size(card: &str, widget: &DesktopWidget, _output: (f32, f32)) -> (f32, f32) {
    let k = widget.place.scale();
    if dc::parse_plugin_card(card).is_none() {
        return (0.0, 0.0);
    }
    let (w, h) = card_opts::<dc::PluginCardOptions>(widget).size();
    (w * k, h * k)
}

/// The output area a card may use: the output less the bar's reserved
/// band (and a side bar's screen frame) when the bar shows there.
pub fn usable_area(cfg: &ShellConfig, monitor: &str, output: (f32, f32)) -> Bounds<Pixels> {
    let full = Bounds { origin: point(px(0.0), px(0.0)), size: size(px(output.0), px(output.1)) };
    if !cfg.bar_on_output(monitor) || !crate::bar::autohide::reserves_space(cfg, monitor) {
        return full;
    }
    let m = Metrics::of(cfg, crate::style::radius_scale());
    let band = layout::reserved_rect(&m, output);
    let (bx, by, bw, bh) = (f32::from(band.origin.x), f32::from(band.origin.y), f32::from(band.size.width), f32::from(band.size.height));
    let t = m.screen_frame;
    let (mut x0, mut y0, mut x1, mut y1) = (0.0, 0.0, output.0, output.1);
    match cfg.bar.position {
        mandara_config::BarPosition::Top => y0 = by + bh,
        mandara_config::BarPosition::Bottom => y1 = by,
        mandara_config::BarPosition::Left => {
            x0 = bx + bw;
            (y0, y1, x1) = (t, output.1 - t, output.0 - t);
        }
        mandara_config::BarPosition::Right => {
            x1 = bx;
            (y0, y1, x0) = (t, output.1 - t, t);
        }
    }
    Bounds { origin: point(px(x0), px(y0)), size: size(px((x1 - x0).max(0.0)), px((y1 - y0).max(0.0))) }
}

/// The surface rect of a card on an output (logical px, output-relative),
/// including its shadow pad.
pub fn surface_rect(_card: &str, place: &Placement, area: Bounds<Pixels>, card_size: (f32, f32), rtl: bool) -> Bounds<Pixels> {
    let (ax, ay, aw, ah) = (f32::from(area.origin.x), f32::from(area.origin.y), f32::from(area.size.width), f32::from(area.size.height));
    let (x, y) = dc::card_origin(place, (aw, ah), card_size, rtl);
    let pad = SHADOW_PAD_PX;
    Bounds { origin: point(px(ax + x - pad), px(ay + y - pad)), size: size(px(card_size.0 + pad * 2.0), px(card_size.1 + pad * 2.0)) }
}

/// The card's glass: opaque tonal fill with a faint sheen, the specular rim
/// and a soft elevation (inside the shadow pad).
pub(crate) fn glass(palette: &MandaraPalette, radius: f32, opacity: f32) -> gpui::Div {
    use gpui::Styled as _;
    let base = crate::shell::frame_color(palette);
    let rim = mandara_core::glass_rim(palette.specular_rim_light.with_alpha(RIM_LIGHT_ALPHA), palette.specular_rim_shadow.with_alpha(RIM_SHADOW_ALPHA));
    let shadows: Vec<_> = crate::plugins::panel_fx::elevation(palette, 1.0).into_iter().chain(rim).collect();
    gpui::div()
        .rounded(px(radius))
        .bg(mandara_core::oklab_gradient(crate::plugins::panel_fx::ANGLE_DOWN_DEG, base.lighten(SHEEN.0).with_alpha(opacity), base.lighten(SHEEN.1).with_alpha(opacity)))
        .shadow(shadows)
}

/// Layer-surface options of a card surface at `rect` on its output. Cards
/// never take the keyboard.
fn options(rect: Bounds<Pixels>, display: Option<gpui::DisplayId>, keyboard: KeyboardInteractivity) -> WindowOptions {
    WindowOptions {
        titlebar: None,
        window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(px(0.0), px(0.0)), size: rect.size })),
        focus: false,
        show: true,
        kind: WindowKind::LayerShell(LayerShellOptions {
            namespace: SurfaceRole::Desktop.namespace().to_string(),
            layer: Layer::Bottom,
            anchor: Anchor::TOP | Anchor::LEFT,
            exclusive_zone: Some(px(IGNORE_ZONES)),
            exclusive_edge: None,
            margin: Some((rect.origin.y, px(0.0), px(0.0), rect.origin.x)),
            keyboard_interactivity: keyboard,
        }),
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: display,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some(mandara_core::SHELL_APP_ID.to_string()),
        inactive_frame_interval: None,
        ..Default::default()
    }
}

/// One open card surface.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    widget: String,
    card: String,
    output: String,
    /// Surface rect, rounded to whole px (a change re-creates the surface:
    /// layer surfaces can't move).
    rect: (i32, i32, i32, i32),
}

/// A card window's root: hosts the card view as a child so the card renders
/// inside layout like every other view.
pub struct Root(gpui::AnyView);

impl gpui::Render for Root {
    fn render(&mut self, _window: &mut gpui::Window, _cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{ParentElement as _, Styled as _};
        gpui::div().size_full().child(self.0.clone())
    }
}

struct Handle(WindowHandle<Root>);

impl Handle {
    fn any(&self) -> AnyWindowHandle {
        self.0.into()
    }

    fn close(&self, cx: &mut App) {
        let _ = self.0.update(cx, |_, window, _| window.remove_window());
    }
}

struct OpenSurface {
    key: Key,
    display: Option<gpui::DisplayId>,
    handle: Handle,
}

#[derive(Default)]
struct Host {
    open: Vec<OpenSurface>,
}

impl Global for Host {}

fn alive(h: AnyWindowHandle, cx: &App) -> bool {
    cx.windows().iter().any(|w| w.window_id() == h.window_id())
}

fn should_keep_open_surface(
    alive: bool,
    open_key: &Key,
    open_display: Option<gpui::DisplayId>,
    current_display: Option<gpui::DisplayId>,
    want: &[(Key, usize)],
) -> bool {
    alive && open_display == current_display && want.iter().any(|(k, _)| *k == *open_key)
}

fn should_reconcile_on_outputs(
    widgets: &mandara_config::desktop_widgets::DesktopWidgetsConfig,
    editing: bool,
    open: usize,
) -> bool {
    ((!widgets.hidden || editing) && dc::enabled_cards(widgets).next().is_some()) || open > 0
}

fn outputs(cx: &App) -> Vec<mandara_core::OutputGeometry> {
    crate::outputs::geometries(cx)
}

/// Number of card surfaces open right now (tests, diagnostics).
pub fn open_count(cx: &App) -> usize {
    cx.try_global::<Host>().map_or(0, |h| h.open.len())
}

/// Areas that must receive pointer input even when the desktop canvas is
/// above these cards on the same layer.
pub(crate) fn input_exclusions(output: &str, cx: &App) -> Vec<mandara_core::shm_canvas::Rect> {
    let Some(host) = cx.try_global::<Host>() else { return Vec::new() };
    host.open.iter()
        .filter(|s| s.key.output == output)
        .map(|s| {
            let (x, y, w, h) = s.key.rect;
            mandara_core::shm_canvas::Rect::new(x, y, w as u32, h as u32)
        })
        .collect()
}

/// Every wanted surface `(key, output index)`.
fn plan(cfg: &ShellConfig, outs: &[mandara_core::OutputGeometry], rtl: bool) -> Vec<(Key, usize)> {
    let mut want = Vec::new();
    for (w, c) in dc::enabled_cards(&cfg.desktop.widgets) {
        for (i, o) in outs.iter().enumerate() {
            if !o.has_size() || !w.place.shows_on(&[o.name.as_str()]) {
                continue;
            }
            let output = (o.width as f32, o.height as f32);
            let area = usable_area(cfg, &o.name, output);
            let card = card_size(&c.card, w, (f32::from(area.size.width), output.1));
            if card.0 < 1.0 || card.1 < 1.0 {
                continue;
            }
            let r = surface_rect(&c.card, &w.place, area, card, rtl);
            let rect = (f32::from(r.origin.x).round() as i32, f32::from(r.origin.y).round() as i32, f32::from(r.size.width).round() as i32, f32::from(r.size.height).round() as i32);
            want.push((Key { widget: w.id.clone(), card: c.card.clone(), output: o.name.clone(), rect }, i));
        }
    }
    want
}

/// Re-plans the card surfaces now (desktop edit mode started or ended:
/// hidden cards show while editing).
pub(crate) fn refresh(cx: &mut App) {
    if cx.has_global::<Host>() {
        reconcile(cx);
    }
}

fn reconcile(cx: &mut App) {
    let mut cfg = config(cx).read(cx).snapshot();
    if cfg.desktop.widgets.hidden && !crate::desktop_edit::active(cx) {
        std::sync::Arc::make_mut(&mut cfg).desktop.widgets.items.retain(|w| dc::as_card(w).is_none());
    }
    // Cards whose plugin is switched off aren't shown.
    if cfg.desktop.widgets.items.iter().any(|w| dc::as_card(w).is_some() && !crate::desktop_plugins::shows(w, &cfg, cx)) {
        let snapshot = cfg.clone();
        std::sync::Arc::make_mut(&mut cfg).desktop.widgets.items.retain(|w| dc::as_card(w).is_none() || crate::desktop_plugins::shows(w, &snapshot, cx));
    }
    let mut host = cx.remove_global::<Host>();
    let outs = outputs(cx);
    let want = plan(&cfg, &outs, crate::bidi::rtl());
    let mut keep = Vec::new();
    for entry in std::mem::take(&mut host.open) {
        let live = alive(entry.handle.any(), cx);
        if !live {
            continue;
        }
        let current_display = crate::outputs::display_for(&entry.key.output, cx);
        if should_keep_open_surface(live, &entry.key, entry.display, current_display, &want) {
            keep.push(entry);
        } else {
            tracing::info!("desktop card {} on {}: hidden", entry.key.card, entry.key.output);
            entry.handle.close(cx);
        }
    }
    host.open = keep;
    for (key, _) in want {
        if host.open.iter().any(|s| s.key == key) {
            continue;
        }
        let rect = Bounds { origin: point(px(key.rect.0 as f32), px(key.rect.1 as f32)), size: size(px(key.rect.2 as f32), px(key.rect.3 as f32)) };
        let display = crate::outputs::display_for(&key.output, cx);
        let opts = options(rect, display, KeyboardInteractivity::None);
        let widget = key.widget.clone();
        let opened = match key.card.as_str() {
            card if dc::parse_plugin_card(card).is_some() => {
                let (card, size) = (card.to_string(), (key.rect.2 as f32 - 2.0 * SHADOW_PAD_PX, key.rect.3 as f32 - 2.0 * SHADOW_PAD_PX));
                cx.open_window(opts, move |window, cx| {
                    let view = crate::plugins::external::desktop_card_view(&card, widget, size, window, cx).unwrap_or_else(|| cx.new(|_| gpui::Empty).into());
                    cx.new(|_| Root(view))
                })
                .map(Handle)
            }
            card => Err(anyhow::anyhow!("unknown desktop card {card}")),
        };
        match opened {
            Ok(h) => {
                tracing::info!("desktop card {} on {}: {}×{} surface", key.card, key.output, key.rect.2, key.rect.3);
                host.open.push(OpenSurface { key, display, handle: h });
            }
            Err(err) => tracing::error!("desktop card surface: {err:#}"),
        }
    }
    cx.set_global(host);
    if crate::plugins::external::live::any() {
        crate::backdrop::refresh(cx);
    }
}

/// What of the config a card host re-plans on (cheap to compare); plugins
/// switched on or off show or hide their cards.
type ConfigKey = (mandara_config::desktop_widgets::DesktopWidgetsConfig, mandara_config::BarConfig, mandara_config::outputs::DisplaysConfig, mandara_config::Locale, (Vec<String>, Vec<String>));

fn config_key(cfg: &ShellConfig) -> ConfigKey {
    (cfg.desktop.widgets.clone(), cfg.bar.clone(), cfg.displays.clone(), cfg.general.locale, (cfg.plugins.enabled.clone(), cfg.plugins.disabled.clone()))
}

/// Starts the host: it stays idle (no surfaces, no timers) until a card is
/// placed.
pub fn init(cx: &mut App) {
    cx.set_global(Host::default());
    reconcile(cx);
    let mut last = config_key(&config(cx).read(cx).snapshot());
    cx.observe(&config(cx), move |store, cx| {
        let next = config_key(&store.read(cx).snapshot());
        if next != last {
            last = next;
            reconcile(cx);
        }
    })
    .detach();
    cx.observe_global::<crate::overlays::Outputs>(|cx| {
        let cfg = config(cx).read(cx).snapshot();
        if should_reconcile_on_outputs(&cfg.desktop.widgets, crate::desktop_edit::active(cx), open_count(cx)) {
            reconcile(cx);
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_config::desktop_widgets::Anchor;

    fn cfg_with(cards: &[(&str, Anchor)]) -> ShellConfig {
        let mut cfg = ShellConfig::default();
        for (c, a) in cards {
            cfg.desktop.widgets.add(dc::new_card(c, *a));
        }
        cfg
    }

    fn out(name: &str, w: i32, h: i32) -> mandara_core::OutputGeometry {
        mandara_core::OutputGeometry { name: name.into(), x: 0, y: 0, width: w, height: h }
    }

    #[test]
    fn no_cards_no_surfaces() {
        let want = plan(&ShellConfig::default(), &[out("DP-1", 2560, 1440)], false);
        assert!(want.is_empty());
    }

    #[test]
    fn plugin_cards_are_sized_to_the_card_never_the_output() {
        let cfg = cfg_with(&[("plugin:demo/card", Anchor::BottomLeft)]);
        let want = plan(&cfg, &[out("DP-1", 2560, 1440)], false);
        assert_eq!(want.len(), 1);
        let (w, h) = (want[0].0.rect.2, want[0].0.rect.3);
        assert!(w as i64 * h as i64 <= 2560 * 1440 / 8, "card is {w}×{h}");
        assert!(want[0].0.rect.0 >= -(SHADOW_PAD_PX as i32) && want[0].0.rect.1 >= 0);
    }

    #[test]
    fn side_bar_keeps_cards_beside_it() {
        let mut cfg = cfg_with(&[("plugin:demo/card", Anchor::TopLeft)]);
        cfg.bar.position = mandara_config::BarPosition::Left;
        let area = usable_area(&cfg, "DP-1", (2560.0, 1440.0));
        assert_eq!(f32::from(area.origin.x), cfg.bar.vertical_width());
        let want = plan(&cfg, &[out("DP-1", 2560, 1440)], false);
        assert!(want[0].0.rect.0 as f32 + SHADOW_PAD_PX > cfg.bar.vertical_width());
    }

    #[test]
    fn plan_ignores_zero_sized_outputs_and_reconcile_tracks_display_ids() {
        let cfg = cfg_with(&[("plugin:demo/card", Anchor::TopRight)]);
        let want = plan(&cfg, &[out("HDMI-A-1", 0, 1080), out("HDMI-A-2", 2560, 0), out("DP-1", 1920, 1080)], false);
        assert_eq!(want.len(), 1);
        assert_eq!(want[0].0.output, "DP-1");

        let key = &want[0].0;
        let d1 = Some(gpui::DisplayId::new(1));
        let d2 = Some(gpui::DisplayId::new(2));
        assert!(should_keep_open_surface(true, key, d1, d1, &want));
        assert!(!should_keep_open_surface(true, key, d1, d2, &want), "recreated wl_output replaces card surface");
        assert!(!should_keep_open_surface(false, key, d1, d1, &want));
        assert!(!should_keep_open_surface(true, key, d1, d1, &[]));

        let empty_cfg = ShellConfig::default();
        assert!(!should_reconcile_on_outputs(&empty_cfg.desktop.widgets, false, 0));
        assert!(should_reconcile_on_outputs(&empty_cfg.desktop.widgets, false, 1));
        assert!(should_reconcile_on_outputs(&cfg.desktop.widgets, false, 0));
        let mut hidden_cfg = cfg.clone();
        hidden_cfg.desktop.widgets.hidden = true;
        assert!(!should_reconcile_on_outputs(&hidden_cfg.desktop.widgets, false, 0));
        assert!(should_reconcile_on_outputs(&hidden_cfg.desktop.widgets, true, 0));
    }
}
