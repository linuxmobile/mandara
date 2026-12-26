//! The desktop background (`mandara-wallpaper` layer) drawn in software
//! into `wl_shm` buffers on its own Wayland connection and thread — no GPU
//! context, no swapchain.
//!
//! A GPUI window per output cost ~131 MiB of VRAM (four 3840 × 2160
//! swapchain images) plus the wallpaper texture, to show a picture that
//! changes once a minute. Here every output gets a
//! [`mandara_core::shm_canvas`] canvas whose planes are:
//!
//! | plane | content | redrawn |
//! |---|---|---|
//! | `WALLPAPER_A/B` | the wallpaper pre-scaled to the output with its fill mode | on wallpaper / fill / size change |
//! | `VIDEO_FILL` | one opaque pixel stretched behind a non-covering video | on fill / size change |
//! | `RING` | audio ring (its bounding box only) | ≤ 30 fps while music plays and the desktop shows |
//! | `HALO` | the clock's legibility glow, 1/8 resolution, scaled by the compositor | when the clock moves or the ink changes |
//! | `DIGITS` | the time | once a minute |
//! | `PILL` | Gregorian date · weather | when they change |
//!
//! A video wallpaper ([`video`]) shows its first frame on the wallpaper
//! plane like a still, then plays there: each decoded frame is converted
//! straight into the plane's buffer at the clip's frame rate (capped),
//! paused whenever the desktop can't be seen.
//!
//! Wallpaper crossfades run in the compositor (`wp_alpha_modifier_v1` on the
//! incoming plane, zero CPU); wipes crop it with `wp_viewporter`. Every
//! other transition plays on the GPU, through a temporary surface over the
//! planes that exists only while it plays ([`overlay`]); without one it
//! falls back to the planes' fade.
//! The clock and widget layers sit over the wallpaper, and no stack of
//! per-plane alphas fades them as one picture. So during
//! a transition the live planes keep showing the outgoing desktop, and the
//! incoming wallpaper plane, on top of them all, carries the whole incoming
//! desktop baked in once ([`bake`]): the screen is exactly the old desktop
//! fading to the new one. When it ends, the plane gets the wallpaper's own
//! pixels back and the live planes switch over in the same commit.
//! Static planes keep no copy once the compositor released their buffer.
//!
//! The GPUI side ([`init`]) only gathers what the shell knows — config,
//! theme, fonts, date line, whether the desktop is visible and
//! music plays — into a [`Scene`] and posts it when it changes. Set
//! `MANDARA_WALLPAPER_RENDERER=gpui` for the old GPUI windows.
//!
//! The other way, the renderer posts right-clicks on the desktop (the
//! canvas root takes the pointer; [`crate::desktop_menu`] opens there) and,
//! only while [`crate::desktop_edit`] is active, where every widget was
//! painted ([`OutputBoxes`]), so the edit outlines match the pixels.

pub mod overlay;
pub mod paint;
pub mod video;
pub mod widgets;

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash as _, Hasher as _};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, Global};
use image::RgbImage;
use mandara_config::desktop::{WallpaperFill, WallpaperTransition, effective_wallpaper};
use mandara_config::outputs::{DisplaysConfig, SurfaceKind, assignment_any};
use mandara_config::desktop_widgets::Insets;
use mandara_config::WallpaperConfig;
use mandara_core::shm_canvas::{CanvasLayer, FRAME_TIMEOUT, Host, OutputInfo, Place, Rect, View, Waker};
use mandara_theme::Color;

use self::paint::{DecorGeometry, DecorInput, FontNames};
use crate::desktop::{self, DateLine};
use crate::lock::paint::TextPainter;

/// `MANDARA_WALLPAPER_RENDERER=gpui` selects the GPUI windows instead.
pub const RENDERER_ENV: &str = "MANDARA_WALLPAPER_RENDERER";

/// Whether the software renderer draws the desktop (the default).
pub fn software_enabled() -> bool {
    std::env::var(RENDERER_ENV).map(|v| !v.trim().eq_ignore_ascii_case("gpui")).unwrap_or(true)
}

/// How long a wallpaper that failed to load (a missing or unreadable file)
/// rests before it's tried again.
const LOAD_RETRY: Duration = Duration::from_secs(30);
/// Linux input codes of the left and right mouse buttons (`BTN_LEFT`,
/// `BTN_RIGHT`).
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

// Plane indices on each canvas.
const WALLPAPER: [usize; 2] = [0, 1];
const RING: usize = 2;
const HALO: usize = 3;
const DIGITS: usize = 4;
const PILL: usize = 5;

/// Audio ring: frame period while drawn, poll period while waiting for
/// sound, easing rate (1/s), rest threshold, longest easing step, the
/// visibility below which it is not drawn, and the spectrum retry period.
const RING_FRAME: Duration = Duration::from_millis(33);
const RING_POLL: Duration = Duration::from_millis(250);
/// Poll while a Niri backdrop paint waits for its canvas to configure.
/// Without a deadline the primary host's wait would block forever on a
/// static desktop and never pump the secondary socket.
const BACKDROP_CONFIGURE_POLL: Duration = Duration::from_millis(50);
const RING_EASE_RATE: f32 = 5.0;
const RING_REST: f32 = 0.005;
const RING_MAX_DT_S: f32 = 0.25;
const RING_DRAW_MIN: f32 = 0.01;
const SPECTRUM_RETRY: Duration = Duration::from_secs(2);
/// Milliseconds per minute, and the slack after a minute boundary before
/// the clock redraws (so the new minute is already current).
const MS_PER_MINUTE: i64 = 60_000;
const MINUTE_WAKE_SLACK: Duration = Duration::from_millis(20);
/// Shortest crossfade honoured, ms.
const MIN_TRANSITION_MS: u64 = 1;
/// Gap between the preview's two system samples (rates need a delta).
/// Region around the clock (in em / block heights) sampled for its ink.
const TONE_HALF_W_EM: f32 = 1.3;
const TONE_HALF_H_BLOCK: f32 = 0.6;

/// Everything the renderer needs from the shell.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub enabled: bool,
    pub wallpaper: WallpaperConfig,
    /// Outputs showing a plugin's live scene ([`crate::plugins::external::live`]),
    /// with a picture of it for the widgets' ink. Their wallpaper isn't
    /// painted, and the canvas moves to the bottom layer, above the scene.
    live: HashMap<String, Option<PathBuf>>,
    /// Desktop cards on those outputs: the canvas leaves their pointer input
    /// to them (they share its layer then).
    live_card_input: HashMap<String, Vec<Rect>>,
    /// Outputs whose live scene may play now (the video rules).
    live_play: Vec<String>,
    pub dark: bool,
    pub h24: bool,
    pub rtl: bool,
    pub displays: DisplaysConfig,
    pub primary: Color,
    pub fonts: FontNames,
    pub date: Option<DateLine>,
    /// Outputs (connector names) whose audio ring should listen.
    pub ring: Vec<String>,
    /// Reduced motion: wallpapers switch without a transition.
    pub reduce_motion: bool,
    /// Displays the classic clock shows on (empty = all).
    pub clock_displays: Vec<String>,
    /// Desktop widgets (`[desktop.widgets]`).
    pub widgets: widgets::WidgetScene,
    /// Edges the clock and widgets keep clear of (logical px) on outputs
    /// showing the bar, and on the others.
    pub safe_bar: Insets,
    pub safe_bare: Insets,
    /// Desktop edit mode is on: report where the widgets are painted.
    pub editing: bool,
    /// Outputs (connector names) whose video wallpaper may play now
    /// ([`video::may_play`]); empty when no output shows a video.
    pub video_play: Vec<String>,
    /// The classic clock's own digits and font.
    pub clock_look: ClockLook,
    /// Motion intensity (0..1): a transition's displacement and pieces.
    pub intensity: f32,
    /// Transitions may play on a temporary GPU surface ([`overlay`]).
    pub overlay: bool,
}

/// How the classic clock writes its time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClockLook {
    /// The family of the stacked digits (`None`: the display face).
    pub family: Option<String>,
}

/// Where a widget is painted on an output, logical px `[x, y, w, h]`:
/// its visible bounds and the box its placement positions (they differ by
/// the effect margin and anti-aliasing).
#[derive(Clone, Debug, PartialEq)]
pub struct WidgetGeom {
    pub id: String,
    pub bounds: [f32; 4],
    pub outer: [f32; 4],
}

/// The painted widgets of one output (edit mode).
#[derive(Clone, Debug, PartialEq)]
pub struct OutputBoxes {
    /// Connector name.
    pub output: String,
    /// Logical size.
    pub size: (f32, f32),
    /// What the clock and widgets keep clear of here (logical px).
    pub safe: Insets,
    /// The classic clock's digits and date pill.
    pub clock: Option<[f32; 4]>,
    pub widgets: Vec<WidgetGeom>,
}

impl Scene {
    /// The wallpaper with nothing on it, for the time before the shell
    /// knows the rest; `None` when it isn't a still picture everywhere.
    fn wallpaper_only(cfg: &mandara_config::ShellConfig) -> Option<Self> {
        let w = &cfg.wallpaper;
        let v = &w.variants;
        let moves = [&w.path, &v.light, &v.dark].into_iter().flatten().chain(v.monitors.values()).any(|p| video::is_video(p));
        if !w.enabled || moves {
            return None;
        }
        Some(Self {
            enabled: true,
            wallpaper: WallpaperConfig { desktop_clock: false, ..w.clone() },
            live: HashMap::new(),
            live_card_input: HashMap::new(),
            live_play: Vec::new(),
            dark: cfg.theme.mode.is_dark(),
            h24: cfg.general.clock_24h,
            rtl: cfg.general.locale.is_rtl(),
            displays: cfg.displays.clone(),
            primary: Color::default(),
            fonts: FontNames::default(),
            date: None,
            masks: HashMap::new(),
            mask_generation: 0,
            ring: Vec::new(),
            reduce_motion: cfg.motion.reduced(mandara_core::spring::system_reduced_motion()),
            depth_clock_displays: Vec::new(),
            widgets: widgets::WidgetScene::default(),
            safe_bar: Insets::default(),
            safe_bare: Insets::default(),
            editing: false,
            video_play: Vec::new(),
            depth: DepthLook::default(),
            intensity: cfg.motion.intensity(),
            overlay: false,
        })
    }

    /// What the desktop keeps clear of on the output known by `names`
    /// (logical px).
    fn safe_for(&self, names: &[String]) -> Insets {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        if assignment_any(&self.displays, SurfaceKind::Bar, &names) { self.safe_bar } else { self.safe_bare }
    }
}

enum Msg {
    Scene(Box<Scene>),
    /// The transition surface of output `.0`'s change `.1` played to its
    /// end, or could not open.
    Overlay(u32, u64, overlay::Reply),
}

enum Event {
    /// The renderer's outputs (connector names).
    Outputs(Vec<String>),
    /// A right-click on the desktop: output, logical position, and the
    /// output's logical size as the canvas knows it (the menu covers
    /// exactly that output, even one connected after startup).
    Menu(String, f32, f32, Option<(f32, f32)>),
    /// The right button that opened the menu, still held, moved (or was
    /// let go: `true`) at this logical position of that output.
    MenuDrag(String, f32, f32, bool),
    /// The pointer (or a drag) was shaken over the desktop at this logical
    /// position of that output (Stash).
    Shake(String, f32, f32),
    /// Which output's desktop the pointer is over (`None` over a window or
    /// a shell surface): overlays follow the cursor there.
    PointerOutput(Option<String>),
    /// Painted widget geometry (edit mode).
    Boxes(Vec<OutputBoxes>),
    /// A click (or a scroll step) on a widget's clickable area.
    Widget(String, widgets::actions::Action),
    /// The renderer could not start; the shell falls back to GPUI.
    Failed(String),
    /// Play a transition on a GPU surface ([`overlay`]).
    Overlay(Box<overlay::Request>),
    /// Output `.0`'s change `.1` was settled without its surface: close it.
    OverlayCancel(u32, u64),
    /// The planes show output `.0`'s new desktop of change `.1`: the
    /// surface may go.
    OverlaySwapped(u32, u64),
}

struct Driver {
    tx: mpsc::Sender<Msg>,
    waker: Arc<Waker>,
    outputs: Vec<String>,
    last: Option<Scene>,
    /// The idle manager / the power policy are observed (once a video
    /// wallpaper needs to know about screens off / battery).
    watching_idle: bool,
    watching_power: bool,
    /// The shared productivity model is observed (once a To-Do & Notes
    /// card is placed, so its edits repaint the card).
    watching_tasks: bool,
    /// Transition surfaces that failed in a row (none after
    /// [`overlay::FAILURES_BEFORE_OFF`]).
    overlay_failures: u32,
}

#[derive(Clone)]
struct GlobalBackdrop(Rc<RefCell<Driver>>);
impl Global for GlobalBackdrop {}

/// The outputs (connector names) the desktop is drawn on.
pub(crate) fn outputs(cx: &App) -> Vec<String> {
    cx.try_global::<GlobalBackdrop>().map(|g| g.0.borrow().outputs.clone()).unwrap_or_default()
}

/// Whether the software renderer is running in this process.
/// Whether widgets keep animating while the desktop is covered: the
/// `[desktop.widgets] animate_while_covered` setting and an unheld session.
pub(crate) fn live_while_covered(cfg: &mandara_config::ShellConfig, held: impl FnOnce() -> bool) -> bool {
    cfg.desktop.widgets.animate_while_covered && !held()
}

/// The session is locked or its screens are off: no desktop can be seen,
/// covered or not.
pub(crate) fn session_held(cx: &App) -> bool {
    crate::lock::is_locked() || crate::powerctl::idle::manager(cx).is_some_and(|m| m.read(cx).screens_off())
}

pub fn running(cx: &App) -> bool {
    cx.has_global::<GlobalBackdrop>()
}

/// A running renderer's ends.
struct Launched {
    tx: mpsc::Sender<Msg>,
    waker: Arc<Waker>,
    events: async_channel::Receiver<Event>,
}

impl Launched {
    fn on(layer: CanvasLayer) -> anyhow::Result<Self> {
        let waker = Arc::new(Waker::new()?);
        let (tx, rx) = mpsc::channel();
        let (ev_tx, events) = async_channel::unbounded();
        let thread_waker = waker.clone();
        std::thread::Builder::new().name("mandara-wallpaper".into()).spawn(move || {
            if let Err(err) = run(layer, rx, thread_waker, ev_tx.clone()) {
                tracing::error!("wallpaper renderer stopped: {err:#}");
                let _ = ev_tx.send_blocking(Event::Failed(format!("{err:#}")));
            }
        })?;
        Ok(Self { tx, waker, events })
    }
}

/// The renderer [`head_start`] launched, until [`init`] takes it over.
static HEAD_START: Mutex<Option<Launched>> = Mutex::new(None);

/// Puts the wallpaper on screen while the rest of the shell is still
/// starting: the renderer needs nothing of it, and the picture's memory is
/// back before the interface asks for its own. The clock and the widgets
/// follow with [`init`]'s first scene.
pub fn head_start(cfg: &mandara_config::ShellConfig) {
    if !software_enabled() {
        return;
    }
    let Some(scene) = Scene::wallpaper_only(cfg) else { return };
    match Launched::on(CanvasLayer::Background) {
        Ok(renderer) => {
            if renderer.tx.send(Msg::Scene(Box::new(scene))).is_ok() {
                renderer.waker.wake();
            }
            if let Ok(mut held) = HEAD_START.lock() {
                *held = Some(renderer);
            }
        }
        Err(err) => tracing::warn!("wallpaper: {err:#}"),
    }
}

/// Starts the renderer on the background layer. `fallback` runs (once) if
/// it cannot start, e.g. to open the GPUI windows instead.
pub fn init(fallback: impl FnOnce(&mut App) + 'static, cx: &mut App) {
    init_on(CanvasLayer::Background, fallback, cx);
}

/// [`init`] on a chosen layer (`Overlay` for screenshots).
pub fn init_on(layer: CanvasLayer, fallback: impl FnOnce(&mut App) + 'static, cx: &mut App) {
    if running(cx) {
        return;
    }
    let head_start = HEAD_START.lock().ok().and_then(|mut h| h.take()).filter(|_| layer == CanvasLayer::Background);
    let Launched { tx, waker, events: ev_rx } = match head_start.map_or_else(|| Launched::on(layer), Ok) {
        Ok(renderer) => renderer,
        Err(err) => {
            tracing::error!("wallpaper renderer: {err:#}");
            fallback(cx);
            return;
        }
    };

    let driver = Rc::new(RefCell::new(Driver { tx, waker, outputs: Vec::new(), last: None, watching_idle: false, watching_power: false, overlay_failures: 0 }));
    cx.set_global(GlobalBackdrop(driver));
    crate::plugins::diagnostics::set_software_wallpaper(true);

    let mut fallback = Some(fallback);
    cx.spawn(async move |cx| {
        while let Ok(event) = ev_rx.recv().await {
            cx.update(|cx| match event {
                Event::Outputs(names) => {
                    if let Some(g) = cx.try_global::<GlobalBackdrop>() {
                        g.0.borrow_mut().outputs = names;
                    }
                    refresh(cx);
                }
                Event::Menu(output, x, y, size) => {
                    crate::desktop_menu::open_pressed(&output, (x, y), size, cx);
                }
                Event::MenuDrag(output, x, y, released) => {
                    if released {
                        crate::desktop_menu::drag_released(&output, (x, y), cx);
                    } else {
                        crate::desktop_menu::drag_moved(&output, (x, y), cx);
                    }
                }
                Event::Shake(output, x, y) => crate::plugins::stash::shake_at(&output, (x, y), cx),
                Event::PointerOutput(name) => crate::outputs::set_cursor_output(name, cx),
                Event::Boxes(boxes) => crate::desktop_edit::on_boxes(boxes, cx),
                Event::Widget(id, action) => {
                    crate::desktop_actions::run(&id, action, cx);
                }
                Event::Overlay(req) => overlay::open(*req, overlay_reply, cx),
                Event::OverlayCancel(out, serial) => overlay::close(out, Some(serial), cx),
                Event::OverlaySwapped(out, serial) => overlay::swapped(out, serial, cx),
                Event::Failed(why) => {
                    tracing::warn!("wallpaper: software renderer unavailable ({why}); using GPUI windows");
                    crate::plugins::diagnostics::set_software_wallpaper(false);
                    cx.remove_global::<GlobalBackdrop>();
                    if let Some(f) = fallback.take() {
                        f(cx);
                    }
                }
            });
        }
    })
    .detach();

    let config = crate::state::config(cx);
    cx.observe(&config, |_, cx| refresh(cx)).detach();
    let theme = mandara_core::theme_entity(cx);
    cx.observe(&theme, |_, cx| refresh(cx)).detach();
    if let Some(hub) = cx.try_global::<crate::hub::GlobalHub>().map(|g| g.0.clone()) {
        // Only the sources a scene reads rebuild it: windows (visibility,
        // playback), audio (Steam/browser playback), media, clipboard
        // history (Clipboard and Paste cards), weather and notifications
        // (widgets). Network and keyboard changes leave it as it was.
        let sources = crate::hub::Domains::MEDIA
            .union(crate::hub::Domains::AUDIO)
            .union(crate::hub::Domains::CLIPBOARD)
            .union(crate::hub::Domains::WEATHER)
            .union(crate::hub::Domains::NOTIFICATIONS)
            .union(crate::hub::Domains::NAVIGATION)
            .union(crate::hub::Domains::FOCUS)
            .union(crate::hub::Domains::CLIENTS);
        let mut seen = hub.read(cx).revision(sources);
        cx.observe(&hub, move |hub, cx| {
            let now = hub.read(cx).revision(sources);
            if now != std::mem::replace(&mut seen, now) {
                refresh(cx);
            }
        })
        .detach();
    }
    cx.observe_global::<crate::fonts::Fonts>(refresh).detach();
    // Calendar events (the calendar widgets).
    if let Some(store) = crate::calendar::store(cx) {
        cx.observe(&store, |_, cx| refresh(cx)).detach();
    }
    // Video wallpapers stop while the session is locked (a channel wait:
    // no cost until a lock happens).
    let locks = crate::lock::subscribe();
    cx.spawn(async move |cx| {
        while locks.recv().await.is_ok() {
            cx.update(refresh);
        }
    })
    .detach();
    // The date pill changes at minute boundaries.
    // A scene with no date and no widgets has nothing that moves with time.
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(until_next_minute()).await;
            cx.update(|cx| {
                let timed = cx.try_global::<GlobalBackdrop>().is_some_and(|g| g.0.borrow().last.as_ref().is_some_and(|s| s.date.is_some() || !s.widgets.items.is_empty()));
                if timed {
                    refresh(cx);
                }
            });
        }
    })
    .detach();
    refresh(cx);
}

fn until_next_minute() -> Duration {
    let into = u64::try_from(chrono::Local::now().timestamp_millis().rem_euclid(MS_PER_MINUTE)).unwrap_or(0);
    Duration::from_millis(MS_PER_MINUTE.unsigned_abs() - into) + MINUTE_WAKE_SLACK
}

/// Wakes the renderer so time-dependent widgets (the desktop clock) redraw
/// now: the clock was set, or its time zone changed.
pub(crate) fn wake(cx: &mut App) {
    if let Some(driver) = cx.try_global::<GlobalBackdrop>().map(|g| g.0.clone()) {
        driver.borrow().waker.wake();
    }
    refresh(cx);
}

/// Tells the renderer how a transition surface ended; failures in a row
/// turn the surface off.
fn overlay_reply(out: u32, serial: u64, reply: overlay::Reply, cx: &mut App) {
    let Some(driver) = cx.try_global::<GlobalBackdrop>().map(|g| g.0.clone()) else { return };
    let off = {
        let mut d = driver.borrow_mut();
        d.overlay_failures = if reply == overlay::Reply::Failed { d.overlay_failures + 1 } else { 0 };
        if d.tx.send(Msg::Overlay(out, serial, reply)).is_ok() {
            d.waker.wake();
        }
        d.overlay_failures >= overlay::FAILURES_BEFORE_OFF
    };
    if off {
        tracing::warn!("wallpaper transitions: GPU surface failed {} times; staying on the planes", overlay::FAILURES_BEFORE_OFF);
        refresh(cx);
    }
}

/// Rebuilds the scene and posts it if it changed.
/// A picture that failed before now can be read (a converted copy exists):
/// rebuild the scene so it is tried again.
pub(crate) fn retry(_path: &Path, cx: &mut App) {
    refresh(cx);
}

pub(crate) fn refresh(cx: &mut App) {
    let Some(driver) = cx.try_global::<GlobalBackdrop>().map(|g| g.0.clone()) else { return };
    let outputs = driver.borrow().outputs.clone();
    let mut scene = build_scene(&outputs, cx);
    scene.overlay = overlay::allowed_by_env() && driver.borrow().overlay_failures < overlay::FAILURES_BEFORE_OFF;
    if !scene.video_play.is_empty() || !scene.live.is_empty() || scene_has_video(&scene, &outputs) {
        watch_power(&driver, cx);
    }
    if scene.widgets.items.iter().any(|w| matches!(w.kind, mandara_config::desktop_widgets::WidgetKind::Tasks(_) | mandara_config::desktop_widgets::WidgetKind::Productivity(_))) {
        watch_tasks(&driver, cx);
    }
    // Live scenes pause where the desktop can't be seen, like videos.
    crate::wallpaper_playback::refresh(cx);
    crate::wallpaper_convert::note_wallpaper(cx);
    crate::wallpaper_convert::ensure_shown(cx);
    let mut d = driver.borrow_mut();
    if d.last.as_ref() == Some(&scene) {
        return;
    }
    crate::plugins::diagnostics::set_desktop_widget_items(scene.widgets.items.len());
    d.last = Some(scene.clone());
    if d.tx.send(Msg::Scene(Box::new(scene))).is_ok() {
        d.waker.wake();
    }
}

/// Whether any output's wallpaper is a video.
fn scene_has_video(scene: &Scene, outputs: &[String]) -> bool {
    let w = &scene.wallpaper;
    w.enabled && outputs.iter().map(Some).chain([None]).any(|o| effective_wallpaper(w.path.as_ref(), &w.variants, o.map(String::as_str), scene.dark).is_some_and(|p| video::is_video(&p)))
}

/// Observes the screens-off and battery state (from the first video
/// wallpaper on; still wallpapers never pay for it).
fn watch_power(driver: &Rc<RefCell<Driver>>, cx: &mut App) {
    let (idle, power) = {
        let d = driver.borrow();
        (d.watching_idle, d.watching_power)
    };
    if !idle && let Some(m) = crate::powerctl::idle::manager(cx) {
        cx.observe(&m, |_, cx| refresh(cx)).detach();
        driver.borrow_mut().watching_idle = true;
    }
    if !power && let Some(p) = crate::powerctl::battery::policy(cx) {
        cx.observe(&p, |_, cx| refresh(cx)).detach();
        driver.borrow_mut().watching_power = true;
    }
}

/// Observes the shared productivity model (from the first To-Do & Notes
/// card on; without one, nothing watches it for the desktop).
fn watch_tasks(driver: &Rc<RefCell<Driver>>, cx: &mut App) {
    if driver.borrow().watching_tasks {
        return;
    }
    let Some(entity) = cx.try_global::<crate::productivity::GlobalProductivity>().map(|g| g.0.clone()) else { return };
    cx.observe(&entity, |_, cx| refresh(cx)).detach();
    driver.borrow_mut().watching_tasks = true;
}

/// Outputs whose video wallpaper may play now: none unless one shows a
/// video (so stills never look anything up).
fn video_outputs(cfg: &mandara_config::ShellConfig, outputs: &[String], dark: bool, cx: &App) -> Vec<String> {
    let w = &cfg.wallpaper;
    if !w.enabled || w.video.still_frame {
        return Vec::new();
    }
    let videos: Vec<&String> = outputs.iter().filter(|o| !crate::plugins::external::live::covers(o) && effective_wallpaper(w.path.as_ref(), &w.variants, Some(o), dark).is_some_and(|p| video::is_video(&p))).collect();
    playing(&w.video, videos, cx)
}

/// Of `outputs` (showing something that moves), the ones where it may play
/// now under `rules`.
fn playing(rules: &mandara_config::desktop::WallpaperVideo, outputs: Vec<&String>, cx: &App) -> Vec<String> {
    let conditions = crate::wallpaper_playback::conditions(cx);
    outputs.into_iter().filter(|output| crate::wallpaper_playback::may_play(rules, output, conditions, cx)).cloned().collect()
}

/// Resolve one desktop scene, including any widget position currently being dragged.
fn build_scene(outputs: &[String], cx: &mut App) -> Scene {
    let mut cfg = crate::state::config(cx).read(cx).snapshot();
    let editing = crate::desktop_edit::active(cx);
    // A widget being dragged in edit mode is drawn where the pointer has
    // it, ahead of the config (written on release).
    let mut moving = None;
    if let Some((id, place)) = crate::desktop_edit::live_place(cx) {
        let c = std::sync::Arc::make_mut(&mut cfg);
        if let Some(w) = c.desktop.widgets.get_mut(&id) {
            w.place = place;
            mandara_config::desktop_widgets::sync_classic_clock(c);
        }
        moving = Some(id);
    }
    // Hidden widgets (the classic clock too) are shown again while editing.
    if cfg.desktop.widgets.hidden && !editing {
        let c = std::sync::Arc::make_mut(&mut cfg);
        c.desktop.widgets.items.clear();
        c.wallpaper.desktop_clock = false;
    }
    // The clocks plugin switched off takes the classic clock with it.
    if cfg.wallpaper.desktop_clock && !crate::desktop_plugins::enabled(mandara_config::desktop_widgets::plugin_ids::CLOCKS, &cfg, cx) {
        std::sync::Arc::make_mut(&mut cfg).wallpaper.desktop_clock = false;
    }
    let w = &cfg.wallpaper;
    let dark = cfg.theme.mode.is_dark();
    let mut widgets = widget_scene(&cfg, outputs, cx);
    widgets.moving = moving.filter(|_| !widgets.items.is_empty());
    let date = (w.enabled && w.desktop_clock && w.show_date).then(|| desktop::date_line(&cfg, w.show_weather, cx));
    let video_play = video_outputs(&cfg, outputs, dark, cx);
    let ring = if w.enabled && w.desktop_clock && w.audio_ring && crate::wallpaper::audio_playing(cx) {
        outputs.iter().filter(|o| crate::wallpaper::desktop_visible(o, cx)).cloned().collect()
    } else {
        Vec::new()
    };
    let fonts = FontNames::from(&crate::fonts::fonts(cx));
    let clock_look = cfg
        .desktop
        .widgets
        .classic_clock()
        .map(|(_, c)| ClockLook {
            family: (c.look.font != mandara_config::desktop_widgets::FontRole::Display).then(|| widgets::draw::family(&fonts.for_look(Some(&c.look)), c.look.font).to_string()),
        })
        .unwrap_or_default();
    // Slideshow changes may have their own transition.
    let mut wallpaper = w.clone();
    crate::slideshow::scene_transition(&mut wallpaper, cx);
    let live: HashMap<String, Option<PathBuf>> = if w.enabled { crate::plugins::external::live::shown().into_iter().filter(|(o, _)| outputs.contains(o)).collect() } else { HashMap::new() };
    let live_card_input = live.keys().map(|o| (o.clone(), crate::cards::input_exclusions(o, cx))).collect();
    // A scene plays under the video wallpaper's pause rules; "still frame"
    // is a video setting, and a scene was asked for to move.
    let mut rules = w.video.clone();
    rules.still_frame = false;
    let live_play = playing(&rules, live.keys().collect(), cx);
    Scene {
        clock_look,
        enabled: w.enabled,
        wallpaper,
        live,
        live_card_input,
        live_play,
        dark,
        h24: cfg.general.clock_24h,
        rtl: cfg.general.locale.is_rtl(),
        displays: cfg.displays.clone(),
        primary: mandara_core::theme_entity(cx).read(cx).target().primary,
        fonts,
        date,
        ring,
        reduce_motion: cfg.motion.reduced(mandara_core::spring::system_reduced_motion()),
        clock_displays: cfg.desktop.widgets.classic_clock().map(|(w, _)| w.place.displays.clone()).unwrap_or_default(),
        widgets,
        safe_bar: widgets::safe_insets(&cfg, true),
        safe_bare: widgets::safe_insets(&cfg, false),
        editing,
        video_play,
        intensity: cfg.motion.intensity(),
        overlay: false,
    }
}

/// The widgets part of the scene. Visibility and playback are looked up
/// only while a widget needs them. Also used by the GPUI wallpaper path
/// when the software canvas is off ([`crate::wallpaper`]).
pub(crate) fn widget_scene(cfg: &mandara_config::ShellConfig, outputs: &[String], cx: &mut App) -> widgets::WidgetScene {
    use mandara_config::desktop_widgets::WidgetKind;
    // A widget whose plugin is switched off isn't drawn.
    let items: Vec<_> = cfg.desktop.widgets.painted().filter(|w| crate::desktop_plugins::shows(w, cfg, cx)).cloned().collect();
    if items.is_empty() {
        return widgets::WidgetScene::default();
    }
    let mut ws = widgets::WidgetScene {
        items,
        units: cfg.units(),
        wind_unit: cfg.weather.wind_unit,
        h24: cfg.general.clock_24h,
        rtl: cfg.general.locale.is_rtl(),
        week_start: crate::plugins::clock::week_start_days(cx),
        reduce_motion: cfg.motion.reduced(mandara_core::spring::system_reduced_motion()),
        ..widgets::WidgetScene::default()
    };
    let palette = mandara_core::theme_entity(cx).read(cx).target().clone();
    widgets::use_palette(&mut ws, &palette);
    let weather_wanted = ws.items.iter().any(|w| matches!(&w.kind, WidgetKind::Clock(c) if c.weather));
    if weather_wanted {
        ws.weather = crate::hub::hub(cx).read(cx).weather.weather.clone().map(|w| (crate::plugins::weather::condition_icon(w.condition, w.is_day), cfg.units().format_degrees(w.temp)));
    }
    if ws.items.iter().any(|w| matches!(w.kind, WidgetKind::Weather(_))) {
        ws.forecast = crate::hub::hub(cx).read(cx).weather.weather.as_ref().map(|w| widgets::Forecast::from_weather(w, &crate::plugins::weather::location_name(cfg)));
    }
    if ws.items.iter().any(|w| matches!(&w.kind, WidgetKind::WorldClock(c) if c.cities.is_empty())) {
        ws.world_cities = crate::plugins::world_clock::city_entries(cfg);
    }
    ws.data = widget_data(&ws.items, cfg, outputs, cx);
    let screens_off = crate::powerctl::idle::manager(cx).is_some_and(|m| m.read(cx).screens_off());
    ws.set_visibility(outputs, screens_off, crate::lock::is_locked(), |output| crate::wallpaper::desktop_visible(output, cx));
    ws
}

/// What the widget collection's kinds show, read only for the kinds
/// placed.
fn widget_data(items: &[mandara_config::desktop_widgets::DesktopWidget], cfg: &mandara_config::ShellConfig, outputs: &[String], cx: &mut App) -> widgets::WidgetData {
    use mandara_config::desktop_widgets::WidgetKind as K;
    let has = |f: fn(&K) -> bool| items.iter().any(|w| f(&w.kind));
    let mut d = widgets::WidgetData::default();
    if has(|k| matches!(k, K::Date(_))) {
        d.events = calendar_events(cfg, cx);
    }
    media_data(&mut d, items, cx);
    if has(|k| matches!(k, K::Stats(_))) {
        d.stats = Some(stats_data());
    }
    // Only while the Screen time plugin records: otherwise the widget says
    // it's off (and how to turn it on) instead of showing stale days.
    if let Some(days) = items.iter().find_map(|w| if let K::ScreenTime(s) = &w.kind { Some(s.days) } else { None })
        && crate::desktop_plugins::enabled(crate::plugins::screen_time::ID, cfg, cx)
    {
        d.screen = crate::desktop_info::screen(days.clamp(mandara_config::widget_kinds::ranges::SCREEN_DAYS.0, mandara_config::widget_kinds::ranges::SCREEN_DAYS.1), cx);
    }
    if has(|k| matches!(k, K::Tasks(_))) {
        tasks_data(&mut d, items, cfg.motion.reduced(mandara_core::spring::system_reduced_motion()), cx);
    }
    if items.iter().any(|w| matches!(&w.kind, K::Productivity(p) if matches!(p.layout, mandara_config::desktop_widgets::ProductivityLayout::Clipboard | mandara_config::desktop_widgets::ProductivityLayout::Paste))) {
        d.clipboard = Some(clipboard_data(cx));
    }
    if items.iter().any(|w| matches!(&w.kind, K::Productivity(p) if matches!(p.layout, mandara_config::desktop_widgets::ProductivityLayout::FocusSession | mandara_config::desktop_widgets::ProductivityLayout::Pomodoro))) {
        d.pomodoro = pomodoro_data(cx);
    }
    if items.iter().any(|w| matches!(&w.kind, K::Productivity(p) if p.layout == mandara_config::desktop_widgets::ProductivityLayout::ColorCode)) {
        d.color = color_data();
    }
    feeds_data(&mut d, items, outputs, cx);
    crate::desktop_media::retain_asked(cx);
    d
}

/// The system stats tiles' readings: the shared session sample (see
/// [`widgets::stats_snapshot`]), re-read at most every
/// [`widgets::STATS_SAMPLE_EVERY`] and only while a stats tile is
/// placed. The reads are tiny `/proc` + sysfs reads on this thread,
/// as the machine card's already are.
fn stats_data() -> widgets::StatsInfo {
    widgets::stats_snapshot(Instant::now())
}

/// Longest task or note title the scene carries, characters: the
/// painter fits it to the row either way, so a longer one only costs
/// memory and repaint hashing.
const SNAPSHOT_TITLE_CHARS: usize = 200;

/// The clipboard history for the Clipboard and Paste cards: bounded text
/// projections of the newest entries, a link and a plain text slot. The
/// service owns the entries; nothing is fabricated while it is empty.
fn clipboard_data(cx: &mut App) -> widgets::ClipboardInfo {
    use mandara_services::clipboard::ClipContent;
    const SCAN_MAX: usize = 64;
    let entries = crate::hub::try_hub(cx).map(|h| h.read(cx).clipboard.entries.clone()).unwrap_or_default();
    fn text_of(e: &mandara_services::clipboard::ClipEntry) -> Option<&str> {
        match &e.content {
            ClipContent::Text { text } if !text.trim().is_empty() => Some(text),
            ClipContent::TextFile { preview, .. } if !preview.trim().is_empty() => Some(preview),
            ClipContent::Files { uris } => uris.first().map(String::as_str),
            _ => None,
        }
    }
    let mut info = widgets::ClipboardInfo { total: entries.len(), ..Default::default() };
    for e in entries.iter().take(SCAN_MAX) {
        let Some(raw) = text_of(e) else { continue };
        let text: String = raw.chars().take(SNAPSHOT_TITLE_CHARS).collect();
        let link = looks_like_link(&text);
        let item = widgets::ClipItem { id: e.id, text, link };
        if info.entries.len() < 2 {
            info.entries.push(item.clone());
        }
        if link {
            if info.link.is_none() {
                info.link = Some(item);
            }
        } else if info.text.is_none() {
            info.text = Some(item);
        }
        if info.entries.len() >= 2 && info.text.is_some() && info.link.is_some() {
            break;
        }
    }
    info
}

/// Whether a clipboard line looks like a web address (`https://…`, a
/// `www.` host or a bare domain with a dot and no spaces).
fn looks_like_link(text: &str) -> bool {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("www.") {
        return true;
    }
    !t.is_empty() && !t.chars().any(char::is_whitespace) && t.find('.').is_some_and(|i| i > 0 && i + 1 < t.len())
}

/// The shared Pomodoro timer for the Focus Session and Pomodoro cards.
fn pomodoro_data(cx: &mut App) -> Option<widgets::PomodoroInfo> {
    use crate::productivity::{Phase, PomodoroRules};
    let entity = cx.try_global::<crate::productivity::GlobalProductivity>()?.0.clone();
    let rules = PomodoroRules::from_config(cx);
    let p = entity.read(cx).pomodoro.clone();
    let left = p.left();
    let len = p.length.as_secs_f32();
    let remaining = if len > 0.0 { (left.as_secs_f32() / len).clamp(0.0, 1.0) } else { 0.0 };
    let phase = match p.phase {
        Phase::Focus => widgets::FocusPhase::Focus,
        Phase::ShortBreak => widgets::FocusPhase::ShortBreak,
        Phase::LongBreak => widgets::FocusPhase::LongBreak,
    };
    let rounds = rules.long_every.max(1);
    let round = (p.completed % rounds) + 1;
    Some(widgets::PomodoroInfo {
        clock: p.clock(),
        minutes: u32::try_from(left.as_millis().div_ceil(60_000)).unwrap_or(u32::MAX),
        phase,
        round,
        rounds,
        remaining,
        running: p.running(),
    })
}

/// The newest colour picked by the Color picker, as `0xRRGGBB`.
fn color_data() -> Option<u32> {
    let [r, g, b] = crate::plugins::color_picker::latest_picked()?;
    Some((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b))
}

/// Each To-Do & Notes card's snapshot from the shared productivity
/// model: the counts of the list it shows (its own, else every list —
/// as the to-do plugin's bar counter resolves a name), that list's
/// tasks in the panel's order (open first, newest first, completed
/// after them when shown; every list in order for "all"), and the
/// recent notes with their topic colours. Bounded to the rows range's
/// most, titles truncated; nothing is fabricated — empty here is empty
/// in the model.
fn tasks_data(d: &mut widgets::WidgetData, items: &[mandara_config::desktop_widgets::DesktopWidget], reduce_motion: bool, cx: &mut App) {
    use mandara_config::desktop_widgets::WidgetKind as K;
    use mandara_config::widget_kinds::ranges as kr;
    use crate::todo_lists::{Filter, SortOrder};
    let Some(entity) = cx.try_global::<crate::productivity::GlobalProductivity>().map(|g| g.0.clone()) else { return };
    let cap = kr::TASKS_ROWS.1 as usize;
    let title = |s: &str| s.chars().take(SNAPSHOT_TITLE_CHARS).collect::<String>();
    let palette = mandara_core::theme_entity(cx).read(cx).target().clone();
    let rgb = |c: mandara_theme::Color| {
        let [r, g, b, _] = c.to_rgba8();
        (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
    };
    let p = entity.read(cx);
    for w in items {
        let K::Tasks(tw) = &w.kind else { continue };
        let filter = p.book.filter_for(&tw.list).unwrap_or(Filter::All);
        let (open, done) = p.book.counts(filter);
        let ordered: Vec<&crate::productivity::Todo> = match filter {
            Filter::List(id) => p.book.tasks(id, SortOrder::Newest).into_iter().filter(|t| !t.done || tw.show_completed).collect(),
            Filter::All => {
                let mut v: Vec<&crate::productivity::Todo> = Vec::new();
                for pass in [false, true] {
                    if pass && !tw.show_completed {
                        break;
                    }
                    for l in &p.book.lists {
                        v.extend(p.book.tasks(l.id, SortOrder::Newest).into_iter().filter(|t| t.done == pass));
                    }
                }
                v
            }
        };
        let tasks = ordered.iter().take(cap).map(|t| widgets::TaskItem { id: t.id, title: title(&t.text), done: t.done }).collect();
        let notes = p
            .notes
            .notes
            .iter()
            .filter(|n| !n.text.trim().is_empty())
            .take(cap)
            .map(|n| widgets::NoteItem {
                id: n.id,
                title: title(&n.title()),
                color: p.notes.topic(n.topic).map(|t| rgb(crate::plugins::todo::color_of(&palette, &t.color))),
            })
            .collect();
        // A tab click's morph, unless motion is reduced (then the switch
        // is instant): the painter settles it by the switch instant, and
        // the render paths wake per frame only while it runs.
        let morph = widgets::task_morph(&w.id, chrono::Local::now().timestamp_millis()).filter(|_| !reduce_motion);
        d.tasks.insert(w.id.clone(), widgets::TasksInfo { done, total: open + done, tasks, notes, morph });
    }
}

/// The fetched feed (GitHub): each widget's last answer, and a new fetch
/// only while the desktop can be seen and the widget may ask (its online
/// switch on).
fn feeds_data(d: &mut widgets::WidgetData, items: &[mandara_config::desktop_widgets::DesktopWidget], outputs: &[String], cx: &mut App) {
    use mandara_config::desktop_widgets::WidgetKind as K;
    let feeds = items.iter().filter(|w| matches!(w.kind, K::Github(_)));
    let mut feeds = feeds.peekable();
    if feeds.peek().is_none() {
        return;
    }
    let seen = !crate::lock::is_locked() && outputs.iter().any(|o| crate::wallpaper::desktop_visible(o, cx));
    for w in feeds {
        if let K::Github(g) = &w.kind
            && !g.user.trim().is_empty()
        {
            let f = crate::desktop_feeds::github(&g.user, seen && g.online, cx);
            d.github.insert(w.id.clone(), f);
        }
    }
}

/// What plays, for the media widgets: the track, its art at the largest
/// widget's size and, when a lyrics widget shows, its synced lines.
fn media_data(d: &mut widgets::WidgetData, items: &[mandara_config::desktop_widgets::DesktopWidget], cx: &mut App) {
    use mandara_config::desktop_widgets::WidgetKind as K;
    let media: Vec<&mandara_config::desktop_widgets::MediaWidget> = items.iter().filter_map(|w| if let K::Media(m) = &w.kind { Some(m) } else { None }).collect();
    if media.is_empty() {
        return;
    }
    let Some(state) = crate::hub::try_hub(cx).and_then(|h| h.read(cx).media.clone()) else { return };
    if state.status == mandara_services::PlaybackStatus::Stopped && state.title.is_empty() {
        return;
    }
    let size = items.iter().filter_map(|w| if let K::Media(m) = &w.kind { Some(m.size * w.place.scale()) } else { None }).fold(0.0, f32::max);
    let art = state.art_path.as_deref().and_then(|p| crate::desktop_media::picture(p, (size * PICTURE_DENSITY).round().max(1.0) as u32, cx));
    let now_ms = chrono::Local::now().timestamp_millis();
    let ms = |d: Duration| i64::try_from(d.as_millis()).unwrap_or(i64::MAX);
    d.media = Some(widgets::MediaInfo {
        title: state.title.clone(),
        artist: state.artist.clone(),
        playing: state.status == mandara_services::PlaybackStatus::Playing,
        position_ms: ms(state.position),
        at_ms: now_ms - ms(state.position_at.elapsed()),
        rate: state.rate,
        length_ms: state.length.map(ms).unwrap_or(0),
        live: state.is_live(),
        art,
    });
}

/// Physical px a picture is decoded for: its reference size at the
/// tallest display's density (a 4K screen is twice the reference).
const PICTURE_DENSITY: f32 = 2.0;

/// Days of events the calendar widgets look ahead (the month grid's
/// remaining weeks).
const EVENT_DAYS: i64 = 42;
/// Most events the scene carries.
const SCENE_EVENTS: usize = 64;

/// Calendar events from the start of this month on, soonest first.
fn calendar_events(cfg: &mandara_config::ShellConfig, cx: &App) -> Vec<widgets::EventItem> {
    use chrono::Datelike as _;
    if !cfg.calendar.enabled {
        return Vec::new();
    }
    let Some(store) = crate::calendar::store(cx) else { return Vec::new() };
    let now = chrono::Local::now();
    let from = now.with_day(1).and_then(|d| d.date_naive().and_hms_opt(0, 0, 0)).and_then(|d| d.and_local_timezone(chrono::Local).earliest()).unwrap_or(now);
    let colors: Vec<Option<u32>> = cfg.calendar.sources.iter().filter(|s| s.enabled).map(|s| mandara_theme::Color::from_hex(s.color.trim()).ok().map(|c| {
        let [r, g, b, _] = c.to_rgba8();
        (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
    })).collect();
    let mut out: Vec<widgets::EventItem> = store
        .read(cx)
        .between(from, now + chrono::Duration::days(EVENT_DAYS))
        .into_iter()
        .map(|o| widgets::EventItem {
            day: o.start.date_naive(),
            // An all-day event ends at the next midnight.
            last_day: (o.end - chrono::Duration::seconds(1)).date_naive().max(o.start.date_naive()),
            start_ms: o.start.timestamp_millis(),
            end_ms: o.end.timestamp_millis(),
            all_day: o.all_day,
            title: o.summary.clone(),
            color: colors.get(o.source).copied().flatten(),
        })
        .collect();
    out.sort_by_key(|e| e.start_ms);
    out.truncate(SCENE_EVENTS);
    out
}

/// What a wallpaper plane should show.
#[derive(Clone, Debug, PartialEq)]
struct Want {
    path: PathBuf,
    live: bool,
    fill: WallpaperFill,
    fill_color: String,
    size: (u32, u32),
}

enum Job {
    Loaded { out: u32, serial: u64, want: Want, result: Result<(paint::Background, Option<Box<Prepared>>), String> },
}

struct Slot {
    want: Want,
    tone: RgbImage,
}

/// A wallpaper loaded and handed to a transition surface: shown on the
/// planes when the surface reports its end ([`overlay`]).
struct Pending {
    serial: u64,
    want: Want,
    bg: paint::Background,
    /// Shown without the surface if it hasn't reported by then.
    deadline: Instant,
}

/// What [`show`] does with a loaded wallpaper.
enum Plan {
    /// The transition picked for this change: on a GPU surface when
    /// `Prepared` allows. `kind` is the pre–reduced-motion pick (so a
    /// random roll is not re-rolled here).
    Auto { prepared: Option<Box<Prepared>>, kind: WallpaperTransition },
    /// Instantly (a transition surface just showed the change).
    Cut,
    /// A crossfade on the planes (a transition surface failed).
    Fade,
}

/// What the load job prepared for a transition surface.
struct Prepared {
    /// The outgoing wallpaper's own pixels, decoded again (the planes
    /// keep no copy).
    old: paint::Background,
    /// Sketch's helper image ([`crate::wallpaper_shader::build_aux`]).
    aux: Option<crate::wallpaper_shader::Image>,
}

/// What the load job should prepare for a transition surface.
#[derive(Clone)]
struct Prep {
    old: Want,
    /// Sketch: the line colour to leave a faint outline in (keep the
    /// outline), if any.
    sketch: Option<Option<(mandara_config::desktop::SketchInk, Color)>>,
}

/// How long past its length a transition surface may take to report.
const PENDING_SLACK: Duration = Duration::from_secs(3);

struct Trans {
    from: usize,
    kind: WallpaperTransition,
    start: Instant,
    dur: Duration,
    rtl: bool,
    /// The incoming wallpaper's own pixels while its plane shows the baked
    /// incoming desktop ([`bake`]); painted back when the transition ends.
    raw: Option<tiny_skia::Pixmap>,
}

#[derive(Copy, Clone, Debug, PartialEq)]
struct Geom {
    logical: (u32, u32),
    physical: (u32, u32),
    scale120: u32,
}

/// Content keys of the planes last painted (repaint only on change).
#[derive(Default)]
struct Painted {
    halo: Option<u64>,
    digits: Option<u64>,
    pill: Option<u64>,
    order: Vec<usize>,
    geo: Option<DecorGeometry>,
    accent: Option<Color>,
}

struct Out {
    id: u32,
    name: String,
    aliases: Vec<String>,
    geom: Option<Geom>,
    slots: [Option<Slot>; 2],
    cur: usize,
    serial: u64,
    loading: Option<(u64, Want)>,
    /// Transition chosen when the current load started; consumed by
    /// [`show`] so prep and play agree. `None` while idle.
    play_transition: Option<WallpaperTransition>,
    /// Last effect actually started (for random no-repeat).
    last_transition: Option<WallpaperTransition>,
    /// The last wallpaper that failed to load and when: not retried before
    /// [`LOAD_RETRY`], so a missing file isn't re-read on every pass.
    failed: Option<(Want, Instant)>,
    trans: Option<Trans>,
    /// A change playing on a transition surface ([`overlay`]).
    pending: Option<Pending>,
    /// Report to the shell, after the next commit, that the planes show
    /// that change's new desktop.
    swapped: Option<u64>,
    painted: Painted,
    ring: f32,
    ring_at: Instant,
    ring_painted: Option<Instant>,
    widgets: widgets::OutWidgets,
}

impl Out {
    fn new(info: &OutputInfo) -> Self {
        Self {
            id: info.id,
            name: info.name.clone(),
            aliases: Vec::new(),
            geom: None,
            slots: [None, None],
            cur: 0,
            serial: 0,
            loading: None,
            play_transition: None,
            last_transition: None,
            failed: None,
            trans: None,
            pending: None,
            swapped: None,
            painted: Painted::default(),
            ring: 0.0,
            ring_at: Instant::now(),
            ring_painted: None,
            widgets: widgets::OutWidgets::default(),
        }
    }

    fn reset(&mut self) {
        self.slots = [None, None];
        self.trans = None;
        self.pending = None;
        self.loading = None;
        self.play_transition = None;
        self.painted = Painted::default();
        self.ring = 0.0;
        self.ring_painted = None;
        self.widgets.clear();
    }

    fn current(&self) -> Option<&Slot> {
        self.slots[self.cur].as_ref()
    }

    /// The slot whose desktop the live planes (clock layer, widgets)
    /// show: the outgoing one during a transition (the incoming
    /// desktop is baked into its wallpaper plane), the current one otherwise.
    fn live_slot(&self) -> usize {
        self.trans.as_ref().map_or(self.cur, |t| t.from)
    }
}

struct Renderer {
    scene: Option<Scene>,
    outs: Vec<Out>,
    text: Option<TextPainter>,
    /// Arabic fallback family set on `text`.
    arabic_font: Option<String>,
    alpha: bool,
    viewport: bool,
    jobs_tx: mpsc::Sender<Job>,
    waker: Arc<Waker>,
    tap: Option<mandara_services::spectrum::Spectrum>,
    tap_tried: Option<Instant>,
    reported: Option<Vec<String>>,
    /// Widget geometry last posted in edit mode.
    boxes: Option<Vec<OutputBoxes>>,
    /// The pointer-over-desktop output last posted (`None` outer: not yet
    /// posted, so the first observation always posts).
    reported_pointer: Option<Option<String>>,
    /// Playing video wallpapers, and what each output last painted of one.
    videos: video::Videos,
    video_states: HashMap<u32, video::OutVideo>,
    events: async_channel::Sender<Event>,
    /// Niri Overview / between-workspace wallpaper copy (`place-within-backdrop`).
    backdrop: Option<Host>,
    /// Wallpaper pixels waiting for the Niri backdrop canvas to configure.
    backdrop_pending: HashMap<u32, Arc<tiny_skia::Pixmap>>,
}

fn key(parts: impl std::fmt::Debug) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{parts:?}").hash(&mut h);
    h.finish()
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn run(layer: CanvasLayer, rx: mpsc::Receiver<Msg>, waker: Arc<Waker>, events: async_channel::Sender<Event>) -> anyhow::Result<()> {
    let mut host = Host::connect(layer, mandara_core::SurfaceRole::Wallpaper.namespace())?;
    tracing::info!("wallpaper: software renderer (alpha modifier: {}, viewporter: {})", host.supports_alpha(), host.supports_viewport());
    let (jobs_tx, jobs_rx) = mpsc::channel();
    let mut r = Renderer {
        scene: None,
        outs: Vec::new(),
        text: None,
        arabic_font: None,
        alpha: host.supports_alpha(),
        viewport: host.supports_viewport(),
        jobs_tx,
        waker: waker.clone(),
        tap: None,
        tap_tried: None,
        reported: None,
        reported_pointer: None,
        boxes: None,
        videos: video::Videos::default(),
        video_states: HashMap::new(),
        events: events.clone(),
        // Niri's Overview / between-workspace backdrop needs its own copy:
        // the interactive wallpaper stays out of `place-within-backdrop` so
        // desktop clicks work (#239), and this passive surface fills the grey.
        backdrop: niri_backdrop_host(),
        backdrop_pending: HashMap::new(),
    };
    loop {
        let mut new_scene = false;
        loop {
            match rx.try_recv() {
                Ok(Msg::Scene(s)) => {
                    // Pointer state belongs to the renderer's live hit map,
                    // so a new desktop snapshot keeps it across the swap.
                    let interaction = r.scene.as_ref().map(|s| s.widgets.interaction.clone()).unwrap_or_default();
                    let mut next = *s;
                    next.widgets.interaction = interaction;
                    r.scene = Some(next);
                    new_scene = true;
                }
                Ok(Msg::Overlay(out, serial, reply)) => r.on_overlay(out, serial, reply, &mut host),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
            }
        }
        if host.take_changed() {
            r.sync_outputs(&host, &events);
            r.sync_backdrop_canvases(&host);
        }
        if let Some(bd) = r.backdrop.as_mut()
            && bd.take_changed()
        {
            r.sync_backdrop_canvases(&host);
        }
        // A closed secondary canvas is retried after backoff; that deadline
        // is in `next_wake`, but only `sync_backdrop_canvases` calls
        // `ensure_canvas` again.
        if r.backdrop.as_ref().is_some_and(|bd| bd.next_canvas_retry(Instant::now()).is_some_and(|d| d.is_zero())) {
            r.sync_backdrop_canvases(&host);
        }
        while let Ok(job) = jobs_rx.try_recv() {
            r.on_job(job, &mut host);
        }
        r.report_presses(&mut host, &events);
        r.sync_widget_interaction(&mut host);
        let now = Instant::now();
        r.step(&mut host, now);
        if new_scene {
            // What a change of the desktop (a widget dragged, a setting
            // moved) costs here: `diagnostics frames` → `desktop_ms`.
            crate::plugins::diagnostics::record_desktop(now.elapsed());
        }
        r.report_boxes(&events);
        r.report_drag(&mut host, &events);
        r.report_pointer(&host, &events);
        host.release_idle();
        if let Some(bd) = r.backdrop.as_mut() {
            bd.release_idle();
        }
        let deadline = r.next_wake(&host, Instant::now()).map(|d| Instant::now() + d);
        // With no interactive widget the pointer only moves the stored
        // position (and follows a right-drag on the menu): sleep on until
        // something else happens (or a press arrives). Interactive cards
        // ask the host to wake on motion too, for hover and press states.
        while !host.wait(deadline.map(|d| d.saturating_duration_since(Instant::now())), &waker)? {
            r.pump_backdrop();
            r.report_drag(&mut host, &events);
        }
        r.pump_backdrop();
    }
}

/// Second Wayland connection for Niri's Overview / between-workspace
/// backdrop wallpaper. `None` on every other compositor, or when the
/// connection fails (the interactive wallpaper still runs).
fn niri_backdrop_host() -> Option<Host> {
    if mandara_compositor::detected() != Some(mandara_compositor::CompositorKind::Niri) {
        return None;
    }
    match Host::connect_with(CanvasLayer::Background, mandara_core::SurfaceRole::WallpaperBackdrop.namespace(), false) {
        Ok(host) => {
            tracing::info!("wallpaper: Niri overview backdrop surface");
            Some(host)
        }
        Err(err) => {
            tracing::warn!("wallpaper: Niri overview backdrop unavailable ({err:#})");
            None
        }
    }
}

impl Renderer {
    /// Right-clicks on the desktop go to the shell; left clicks and scroll
    /// steps on a widget's clickable area run its action (scrolling over a
    /// level nudges it); other buttons do nothing.
    fn report_presses(&mut self, host: &mut Host, events: &async_channel::Sender<Event>) {
        use mandara_core::shm_canvas::{SCALE_DENOMINATOR, SCROLL_DOWN, SCROLL_UP, SHAKE};
        use widgets::actions::Action;
        for p in host.take_presses() {
            let Some(out) = self.outs.iter().find(|o| o.id == p.output && !o.name.is_empty()) else { continue };
            match p.button {
                SHAKE => {
                    let _ = events.send_blocking(Event::Shake(out.name.clone(), p.x as f32, p.y as f32));
                }
                BTN_RIGHT => {
                    let size = out.geom.map(|g| (g.logical.0 as f32, g.logical.1 as f32));
                    let _ = events.send_blocking(Event::Menu(out.name.clone(), p.x as f32, p.y as f32, size));
                }
                BTN_LEFT | SCROLL_UP | SCROLL_DOWN => {
                    let Some(geom) = out.geom else { continue };
                    let k = geom.scale120 as f32 / SCALE_DENOMINATOR as f32;
                    let Some((id, action)) = out.widgets.hit((p.x as f32 * k, p.y as f32 * k)) else {
                        continue;
                    };
                    let action = match (p.button, action) {
                        (BTN_LEFT, a) => a,
                        (b, Action::Level(what, _) | Action::Step(what, _)) => Action::Step(what, if b == SCROLL_UP { 1 } else { -1 }),
                        _ => continue,
                    };
                    if p.button == BTN_LEFT
                        && let Some(scene) = self.scene.as_mut()
                    {
                        let now_ms = chrono::Local::now().timestamp_millis();
                        scene.widgets.interaction.pressed = Some((id.clone(), action.clone()));
                        scene.widgets.interaction.clicked = Some((id.clone(), action.clone(), now_ms));
                    }
                    let _ = events.send_blocking(Event::Widget(id, action));
                }
                _ => {}
            }
        }
    }

    /// Tracks which widget button is under the pointer and held down, and
    /// updates the hover cursor. Runs every pass so scene swaps, releases
    /// and motion all converge on the real pointer.
    fn sync_widget_interaction(&mut self, host: &mut Host) {
        use mandara_core::shm_canvas::SCALE_DENOMINATOR;
        let hovered = host
            .pointer()
            .and_then(|(output, x, y)| {
                let out = self.outs.iter().find(|o| o.id == output && !o.name.is_empty())?;
                let geom = out.geom?;
                let k = geom.scale120 as f32 / SCALE_DENOMINATOR as f32;
                out.widgets.hit((x as f32 * k, y as f32 * k))
            });
        let held = host.held_button() == Some(BTN_LEFT);
        let tracking = self.scene.as_ref().is_some_and(|s| !s.widgets.items.is_empty()) || self.outs.iter().any(|o| o.widgets.has_hits());
        host.set_track_pointer(tracking);
        let _ = host.set_cursor_pointer(hovered.is_some());
        if let Some(scene) = self.scene.as_mut() {
            let interaction = &mut scene.widgets.interaction;
            interaction.hovered = hovered.clone();
            if held {
                if hovered.is_some() {
                    interaction.pressed = hovered;
                } else {
                    interaction.pressed = None;
                }
            } else {
                interaction.pressed = None;
            }
        }
    }

    /// Follows the right button held since it opened the desktop menu:
    /// the newest position, or the release (other buttons' drags are not
    /// the menu's).
    fn report_drag(&self, host: &mut Host, events: &async_channel::Sender<Event>) {
        let Some(d) = host.take_drag().filter(|d| d.button == BTN_RIGHT) else { return };
        let Some(out) = self.outs.iter().find(|o| o.id == d.output && !o.name.is_empty()) else { return };
        let _ = events.send_blocking(Event::MenuDrag(out.name.clone(), d.x as f32, d.y as f32, d.released));
    }

    /// Posts which output's desktop the pointer is over when that changes
    /// (over a window or a shell surface: `None`). Enter/leave wakes
    /// [`Host::wait`], so this costs one event per crossing, nothing while
    /// the pointer merely moves.
    fn report_pointer(&mut self, host: &Host, events: &async_channel::Sender<Event>) {
        let current = host
            .pointer()
            .and_then(|p| self.outs.iter().find(|o| o.id == p.0))
            .map(|o| o.name.clone())
            .filter(|name| !name.is_empty());
        if self.reported_pointer.as_ref() != Some(&current) {
            self.reported_pointer = Some(current.clone());
            let _ = events.send_blocking(Event::PointerOutput(current));
        }
    }

    /// In edit mode, posts where the widgets were painted when it changed.
    fn report_boxes(&mut self, events: &async_channel::Sender<Event>) {
        let Some(scene) = self.scene.as_ref().filter(|s| s.editing) else {
            self.boxes = None;
            return;
        };
        let mut all = Vec::new();
        for out in &self.outs {
            let Some(geom) = out.geom else { continue };
            let k = mandara_core::shm_canvas::SCALE_DENOMINATOR as f32 / geom.scale120.max(1) as f32;
            let logical = |r: Rect| [r.x as f32 * k, r.y as f32 * k, r.w as f32 * k, r.h as f32 * k];
            let clock = out.painted.geo.as_ref().map(|g| g.pill.map_or(g.digits, |p| g.digits.union(&p))).filter(|r| !r.is_empty()).map(logical);
            let widgets = out
                .widgets
                .geometry()
                .into_iter()
                .map(|(id, bounds, (x, y, w, h))| WidgetGeom { id, bounds: logical(bounds), outer: [x * k, y * k, w * k, h * k] })
                .collect();
            all.push(OutputBoxes { output: out.name.clone(), size: (geom.logical.0 as f32, geom.logical.1 as f32), safe: scene.safe_for(&out.aliases), clock, widgets });
        }
        if self.boxes.as_ref() != Some(&all) {
            self.boxes = Some(all.clone());
            let _ = events.send_blocking(Event::Boxes(all));
        }
    }

    fn sync_outputs(&mut self, host: &Host, events: &async_channel::Sender<Event>) {
        let infos = host.outputs();
        self.outs.retain(|o| infos.iter().any(|i| i.id == o.id));
        // Drop Niri backdrop paints for outputs that are gone; keep entries
        // for connected canvases that have not configured yet.
        self.backdrop_pending.retain(|id, _| infos.iter().any(|i| i.id == *id));
        for info in &infos {
            let out = match self.outs.iter_mut().position(|o| o.id == info.id) {
                Some(i) => &mut self.outs[i],
                None => {
                    self.outs.push(Out::new(info));
                    self.outs.last_mut().expect("just pushed")
                }
            };
            out.name = info.name.clone();
            out.aliases = [&info.name, &info.identity, &info.description].into_iter().filter(|s| !s.is_empty()).cloned().collect();
            let geom = match (info.logical, info.physical) {
                (Some(logical), Some(physical)) => Some(Geom { logical, physical, scale120: info.scale120 }),
                _ => None,
            };
            if !info.has_canvas && out.geom.is_some() {
                out.reset();
            }
            if geom != out.geom {
                out.geom = geom;
                out.painted = Painted { order: Vec::new(), ..Painted::default() };
            }
        }
        let names: Vec<String> = infos.iter().map(|i| i.name.clone()).filter(|n| !n.is_empty()).collect();
        if self.reported.as_ref() != Some(&names) {
            self.reported = Some(names.clone());
            let _ = events.send_blocking(Event::Outputs(names));
        }
    }

    /// Keeps the Niri backdrop host's canvases aligned with the interactive
    /// wallpaper's outputs (same `wl_output` globals).
    fn sync_backdrop_canvases(&mut self, main: &Host) {
        let Some(bd) = self.backdrop.as_mut() else { return };
        let _ = bd.pump();
        for info in main.outputs() {
            bd.ensure_canvas(info.id, None);
        }
        let _ = bd.pump();
        flush_backdrop_pending_hosts(bd, &mut self.backdrop_pending);
    }

    /// Reads the Niri backdrop socket and paints any wallpaper that was
    /// waiting for its canvas to configure.
    fn pump_backdrop(&mut self) {
        let Some(bd) = self.backdrop.as_mut() else { return };
        let _ = bd.pump();
        let _ = bd.take_changed();
        flush_backdrop_pending_hosts(bd, &mut self.backdrop_pending);
    }

    fn step(&mut self, host: &mut Host, now: Instant) {
        let Some(scene) = self.scene.clone() else { return };
        for i in 0..self.outs.len() {
            if let Err(err) = self.step_output(host, i, &scene, now) {
                tracing::warn!("wallpaper on {}: {err:#}", self.outs[i].name);
            }
        }
        // How many Widgets-tab items currently have a mapped plane (across
        // every output). Differs from `desktop_widgets` / layout geometry
        // when a paint has not attached a buffer yet (#268).
        let mapped = self.outs.iter().map(|o| o.widgets.mapped_count(host, o.id)).sum();
        crate::plugins::diagnostics::set_desktop_widgets_mapped(mapped);
        self.step_video(host, &scene, now);
        self.step_ring(host, &scene, now);
        if !scene.widgets.items.is_empty() {
            self.step_widgets(host, &scene, now);
        }
    }

    /// Plays the video wallpapers on screen (nothing at all without one).
    fn step_video(&mut self, host: &mut Host, scene: &Scene, now: Instant) {
        let mut shown: Vec<(PathBuf, Vec<video::Consumer>)> = Vec::new();
        for out in &self.outs {
            let (Some(geom), Some(slot)) = (out.geom, out.current()) else { continue };
            if slot.want.live || !video::is_video(&slot.want.path) {
                continue;
            }
            // Mid-transition the plane holds its poster (or last frame).
            let allowed = out.trans.is_none() && scene.video_play.contains(&out.name);
            let [r, g, b, _] = crate::wallpaper_fill::fill_color(&slot.want.fill_color).to_rgba8();
            let c = video::Consumer { id: out.id, plane: WALLPAPER[out.cur], physical: geom.physical, scale120: geom.scale120, fill: slot.want.fill, fill_color: [r, g, b, u8::MAX], allowed };
            match shown.iter_mut().find(|(p, _)| *p == slot.want.path) {
                Some((_, list)) => list.push(c),
                None => shown.push((slot.want.path.clone(), vec![c])),
            }
        }
        if shown.is_empty() && self.videos.is_empty() {
            return;
        }
        let outs = &self.outs;
        self.video_states.retain(|id, _| outs.iter().any(|o| o.id == *id));
        self.videos.step(host, &shown, &mut self.video_states, &scene.wallpaper.video, &self.waker, now);
    }

    fn step_output(&mut self, host: &mut Host, i: usize, scene: &Scene, now: Instant) -> anyhow::Result<()> {
        let out = &mut self.outs[i];
        let id = out.id;
        let names: Vec<&str> = out.aliases.iter().map(String::as_str).collect();
        let assigned = scene.enabled && !out.name.is_empty() && assignment_any(&scene.displays, SurfaceKind::Wallpaper, &names);
        if !assigned {
            host.remove_canvas(id);
            clear_niri_backdrop(&mut self.backdrop, &mut self.backdrop_pending, id);
            out.reset();
            out.geom = None;
            return Ok(());
        }
        let live = scene.live.get(&out.name);
        // On the bottom layer the desktop widgets stay above the scene (on
        // the background layer) and below windows.
        if host.ensure_canvas(id, live.map(|_| CanvasLayer::Bottom)) {
            if let Some(pending) = &out.pending {
                let _ = self.events.send_blocking(Event::OverlayCancel(id, pending.serial));
            }
            out.reset();
            out.geom = None;
        }
        let Some(geom) = out.geom else { return Ok(()) };
        host.exclude_from_input(id, scene.live_card_input.get(&out.name).map_or(&[], Vec::as_slice));
        let w = &scene.wallpaper;
        // Over a scene the wallpaper isn't painted; a picture of the scene
        // (else the wallpaper) only chooses the widgets' ink.
        let ink = live.cloned().flatten();
        let path = ink.clone().or_else(|| effective_wallpaper(w.path.as_ref(), &w.variants, Some(&out.name), scene.dark));
        let want = path.map(|path| Want {
            fill: if ink.is_some() { WallpaperFill::Cover } else { video::effective_fill(&path, w.fill) },
            path,
            live: live.is_some(),
            fill_color: w.fill_color.clone(),
            size: geom.physical,
        });
        let Some(want) = want else {
            // No wallpaper image: leave the canvas transparent so another
            // daemon can draw the picture, but still paint Widgets-tab items
            // on it. Clearing them here made Studio's preview look fine
            // (it paints alone) while the live desktop stayed empty (#268).
            for p in WALLPAPER.into_iter().chain([RING, HALO, DIGITS, PILL, video::FILL_PLANE]) {
                host.hide(id, p);
            }
            out.slots = [None, None];
            out.trans = None;
            out.pending = None;
            out.loading = None;
            out.play_transition = None;
            out.painted.geo = None;
            out.painted.digits = None;
            out.painted.halo = None;
            out.painted.pill = None;
            host.set_base(id, None);
            clear_niri_backdrop(&mut self.backdrop, &mut self.backdrop_pending, id);
            let text = text_painter(&mut self.text, &mut self.arabic_font, scene);
            decor(host, &mut self.outs[i], scene, text, self.viewport)?;
            host.commit(id, false)?;
            return Ok(());
        };
        // Load what should be shown (a change playing on a transition
        // surface counts as shown).
        let shown = out.current().map(|s| &s.want) == Some(&want) || out.pending.as_ref().is_some_and(|p| p.want == want);
        let pending = out.loading.as_ref().is_some_and(|(_, w)| *w == want);
        let resting = out.failed.as_ref().is_some_and(|(w, at)| *w == want && at.elapsed() < LOAD_RETRY);
        if !shown && !pending && !resting {
            out.serial += 1;
            out.loading = Some((out.serial, want.clone()));
            let kind = scene.wallpaper.change_transition(out.last_transition, crate::slideshow::seed());
            out.play_transition = Some(kind);
            let prep = prep_for(scene, out, &want, kind);
            spawn_load(id, out.serial, want.clone(), prep, self.jobs_tx.clone(), self.waker.clone());
        }
        // A transition surface that never reported: show its change.
        if out.pending.as_ref().is_some_and(|p| now >= p.deadline) {
            tracing::warn!("wallpaper transition on {}: no end reported; showing the new wallpaper", out.name);
            let ring_bands = Vec::new();
            let text = text_painter(&mut self.text, &mut self.arabic_font, scene);
            let mut cx = BakeCx { text, viewport: self.viewport, ring_bands: &ring_bands };
            settle_pending(host, &mut self.outs[i], scene, self.alpha, &mut cx, &self.events, &mut self.backdrop, &mut self.backdrop_pending)?;
        }
        let out = &mut self.outs[i];
        // Animations and the clock layer.
        let animating = out.trans.is_some();
        if animating && !host.frame_ready(id) {
            return Ok(());
        }
        self.step_transition(host, i, now)?;
        let text = text_painter(&mut self.text, &mut self.arabic_font, scene);
        decor(host, &mut self.outs[i], scene, text, self.viewport)?;
        // The planes hold the pixels; the next repaint is a minute away.
        text.release_glyphs();
        let out = &mut self.outs[i];
        let animating = out.trans.is_some();
        host.commit(id, animating)?;
        if let Some(serial) = out.swapped.take() {
            let _ = self.events.send_blocking(Event::OverlaySwapped(id, serial));
        }
        Ok(())
    }

    /// A transition surface ended (`Done`: the planes take the new desktop
    /// now) or could not open (`Failed`: the planes fade to it).
    fn on_overlay(&mut self, out: u32, serial: u64, reply: overlay::Reply, host: &mut Host) {
        let Some(scene) = self.scene.as_ref() else { return };
        let Some(i) = self.outs.iter().position(|o| o.id == out) else { return };
        if self.outs[i].pending.as_ref().is_none_or(|p| p.serial != serial) {
            return;
        }
        let Some(p) = self.outs[i].pending.take() else { return };
        let plan = match reply {
            overlay::Reply::Done => Plan::Cut,
            overlay::Reply::Failed => Plan::Fade,
        };
        let ring_bands = Vec::new();
        let text = text_painter(&mut self.text, &mut self.arabic_font, scene);
        let mut cx = BakeCx { text, viewport: self.viewport, ring_bands: &ring_bands };
        match show(host, &mut self.outs[i], p.want, p.bg, scene, self.alpha, &mut cx, plan, &self.events, &mut self.backdrop, &mut self.backdrop_pending) {
            Ok(()) if reply == overlay::Reply::Done => self.outs[i].swapped = Some(serial),
            Ok(()) => {}
            Err(err) => {
                tracing::warn!("wallpaper on {}: {err:#}", self.outs[i].name);
                // The surface must not stay over planes that couldn't change.
                let _ = self.events.send_blocking(Event::OverlayCancel(out, serial));
            }
        }
    }

    /// Advances a running wallpaper transition.
    fn step_transition(&mut self, host: &mut Host, i: usize, now: Instant) -> anyhow::Result<()> {
        let alpha = self.alpha;
        let out = &mut self.outs[i];
        let (id, to) = (out.id, out.cur);
        let Some(t) = out.trans.as_ref() else { return Ok(()) };
        let Some(geom) = out.geom else { return Ok(()) };
        let p = (now.saturating_duration_since(t.start).as_secs_f32() / t.dur.as_secs_f32().max(f32::EPSILON)).clamp(0.0, 1.0);
        let e = smoothstep(p);
        match t.kind {
            WallpaperTransition::Fade if alpha => host.set_alpha(id, WALLPAPER[to], e),
            WallpaperTransition::Wipe | WallpaperTransition::Grow | WallpaperTransition::Ripple | WallpaperTransition::Tide | WallpaperTransition::Tear => host.set_view(id, WALLPAPER[to], Some(reveal(t.kind, e, geom, t.rtl))),
            _ => {}
        }
        // No free buffer for the wallpaper's own pixels: the baked desktop
        // stays at full strength and the next frame tries again.
        if p >= 1.0 && !finish_transition(host, out)? {
            tracing::debug!("wallpaper transition: no buffer to restore the wallpaper yet");
        }
        Ok(())
    }

    fn on_job(&mut self, job: Job, host: &mut Host) {
        match job {
            Job::Loaded { out, serial, want, result } => {
                let Some(i) = self.outs.iter().position(|o| o.id == out) else { return };
                if self.outs[i].loading.as_ref().is_none_or(|(g, _)| *g != serial) {
                    return;
                }
                self.outs[i].loading = None;
                let (bg, prepared) = match result {
                    Ok(v) => v,
                    Err(err) => {
                        tracing::warn!("wallpaper: {err} (trying again in {} s)", LOAD_RETRY.as_secs());
                        self.outs[i].failed = Some((want, Instant::now()));
                        self.outs[i].play_transition = None;
                        return;
                    }
                };
                if self.outs[i].geom.is_none_or(|g| g.physical != want.size) {
                    self.outs[i].play_transition = None;
                    return;
                }
                let Some(scene) = self.scene.as_ref() else {
                    self.outs[i].play_transition = None;
                    return;
                };
                let ring_bands = self.tap.as_ref().filter(|t| t.is_active()).map(|t| t.bands().to_vec()).unwrap_or_default();
                let text = text_painter(&mut self.text, &mut self.arabic_font, scene);
                let mut cx = BakeCx { text, viewport: self.viewport, ring_bands: &ring_bands };
                let kind = self.outs[i].play_transition.take().unwrap_or(scene.wallpaper.transition);
                self.outs[i].last_transition = Some(kind);
                if let Err(err) = show(host, &mut self.outs[i], want, bg, scene, self.alpha, &mut cx, Plan::Auto { prepared, kind }, &self.events, &mut self.backdrop, &mut self.backdrop_pending) {
                    tracing::warn!("wallpaper on {}: {err:#}", self.outs[i].name);
                }
            }
        }
    }

    /// Desktop widgets: repaints their live planes (seconds, animation
    /// frames) where due.
    fn step_widgets(&mut self, host: &mut Host, scene: &Scene, now: Instant) {
        if scene.widgets.items.is_empty() {
            return;
        }
        let text = text_painter(&mut self.text, &mut self.arabic_font, scene);
        let clock = chrono::Local::now();
        for out in &mut self.outs {
            let Some(geom) = out.geom else { continue };
            // No slot (no wallpaper picture loaded, or its load failed):
            // the live planes still tick, as the static ones do in
            // `decor` — gating on the slot froze seconds clocks (and
            // media progress) at their last static paint until the next
            // minute, while the minutes themselves kept stepping.
            let slot = out.slots[out.live_slot()].as_ref();
            let aliases: Vec<&str> = out.aliases.iter().map(String::as_str).collect();
            let o = widgets::OutputCx {
                id: out.id,
                names: &aliases,
                logical: (geom.logical.0 as f32, geom.logical.1 as f32),
                physical: geom.physical,
                scale120: geom.scale120,
                tone: slot.map(|s| &s.tone),
                primary: scene.primary,
                fonts: &scene.fonts,
                safe: scene.safe_for(&out.aliases).scaled(geom.scale120 as f32 / mandara_core::shm_canvas::SCALE_DENOMINATOR as f32),
            };
            let started = Instant::now();
            match widgets::step_live(host, &mut out.widgets, &o, &scene.widgets, text, clock, now) {
                Ok(true) => {
                    // What one live frame (seconds, an animation)
                    // costs: `diagnostics frames` → `desktop_live_ms`.
                    crate::plugins::diagnostics::record_desktop_live(started.elapsed());
                    let _ = host.commit(out.id, true);
                }
                Ok(false) => {}
                Err(err) => tracing::warn!("desktop widgets on {}: {err:#}", out.name),
            }
        }
    }

    fn step_ring(&mut self, host: &mut Host, scene: &Scene, now: Instant) {
        let wants: Vec<bool> = self
            .outs
            .iter()
            .map(|o| scene.wallpaper.audio_ring && o.painted.geo.is_some() && scene.ring.contains(&o.name))
            .collect();
        if wants.iter().any(|w| *w) {
            if self.tap.is_none() && self.tap_tried.is_none_or(|t| t.elapsed() > SPECTRUM_RETRY) {
                self.tap_tried = Some(now);
                self.tap = mandara_services::spectrum::subscribe();
            }
        } else {
            self.tap = None;
        }
        let bands = self.tap.as_ref().filter(|t| t.is_active()).map(|t| t.bands());
        for (out, want) in self.outs.iter_mut().zip(wants) {
            let id = out.id;
            let target = if want && bands.is_some() { 1.0 } else { 0.0 };
            let dt = now.saturating_duration_since(out.ring_at).as_secs_f32().min(RING_MAX_DT_S);
            let due = out.ring_painted.is_none_or(|t| now.saturating_duration_since(t) >= RING_FRAME);
            if !due && out.ring > 0.0 {
                continue;
            }
            out.ring_at = now;
            out.ring += (target - out.ring) * (1.0 - (-dt * RING_EASE_RATE).exp());
            if out.ring < RING_REST && target == 0.0 {
                out.ring = 0.0;
            }
            let (Some(geo), Some(accent)) = (out.painted.geo.clone(), out.painted.accent) else {
                host.hide(id, RING);
                continue;
            };
            if out.ring > RING_DRAW_MIN {
                if !host.frame_ready(id) {
                    continue;
                }
                let levels = bands.map(|b| b.to_vec()).unwrap_or_default();
                let ring = out.ring;
                match host.paint(id, RING, Place::Rect(geo.ring), None, true, true, |pm| paint::paint_ring(pm, &geo, &levels, ring, accent)) {
                    Ok(true) => {
                        out.ring_painted = Some(now);
                        let _ = host.commit(id, true);
                    }
                    Ok(false) => {}
                    Err(err) => tracing::warn!("audio ring: {err:#}"),
                }
            } else if host.is_mapped(id, RING) {
                host.hide(id, RING);
                out.ring_painted = None;
                let _ = host.commit(id, false);
            }
        }
    }

    fn next_wake(&self, host: &Host, now: Instant) -> Option<Duration> {
        let scene = self.scene.as_ref()?;
        let mut wake: Option<Duration> = None;
        let mut at = |d: Duration| wake = Some(wake.map_or(d, |w| w.min(d)));
        if let Some(d) = self.videos.next_wake(now) {
            at(d);
        }
        // A canvas the compositor closed is made again after a wait.
        if let Some(d) = host.next_canvas_retry(now) {
            at(d);
        }
        if let Some(bd) = self.backdrop.as_ref()
            && let Some(d) = bd.next_canvas_retry(now)
        {
            at(d);
        }
        // Keep pumping the secondary socket while paints wait for Configure.
        if !self.backdrop_pending.is_empty() {
            at(BACKDROP_CONFIGURE_POLL);
        }
        for out in &self.outs {
            let animating = out.trans.is_some();
            if animating {
                // Woken by the frame callback; the timeout covers a hidden desktop.
                at(if host.frame_ready(out.id) { Duration::ZERO } else { FRAME_TIMEOUT });
            }
            if let Some(p) = &out.pending {
                at(p.deadline.saturating_duration_since(now));
            }
            if out.ring > 0.0 {
                at(out.ring_painted.map_or(Duration::ZERO, |t| RING_FRAME.saturating_sub(now.saturating_duration_since(t))));
            } else if scene.ring.contains(&out.name) && scene.wallpaper.audio_ring {
                at(RING_POLL);
            }
            if out.painted.digits.is_some() {
                at(until_next_minute());
            }
            if !scene.widgets.items.is_empty() && out.geom.is_some() {
                let names: Vec<&str> = out.aliases.iter().map(String::as_str).collect();
                if let Some(d) = widgets::next_wake(&out.widgets, &names, &scene.widgets, chrono::Local::now(), now) {
                    at(d);
                }
            }
        }
        wake
    }
}

/// What a change from `out`'s shown wallpaper to `want` needs prepared for
/// a transition surface, if it will play on one. `kind` is the effect
/// already chosen for this change (random or fixed).
fn prep_for(scene: &Scene, out: &Out, want: &Want, kind: WallpaperTransition) -> Option<Prep> {
    use crate::wallpaper_shader::{effective, uses_shader};
    let kind = effective(kind, scene.reduce_motion);
    let shown = out.current()?;
    if want.live || shown.want.live || !scene.overlay || !uses_shader(kind) || shown.want.size != want.size || video::is_video(&want.path) || video::is_video(&shown.want.path) {
        return None;
    }
    let sketch = (kind == WallpaperTransition::Sketch).then(|| {
        let sk = &scene.wallpaper.sketch;
        sk.keep_outline.then_some((sk.ink, scene.primary))
    });
    Some(Prep { old: shown.want.clone(), sketch })
}

/// Loads (on the job) what a transition surface shows besides the new
/// wallpaper: the old one again and Sketch's helper image.
fn prepare(bg: &mut paint::Background, prep: Prep) -> Result<Prepared, String> {
    let size = (bg.pixmap.width(), bg.pixmap.height());
    let mut aux = None;
    if let Some(keep) = prep.sketch {
        let keep = keep.map(|(ink, accent)| {
            let (line, _) = crate::wallpaper_shader::sketch_colours(ink, accent, crate::wallpaper_shader::dominant(&bg.tone));
            let [r, g, b, _] = line.to_rgba8();
            [r, g, b]
        });
        aux = Some(crate::wallpaper_shader::build_aux(bg.pixmap.data_mut(), size, None, keep));
    }
    let old = load_background(&prep.old)?;
    Ok(Prepared { old, aux })
}

fn spawn_load(out: u32, serial: u64, want: Want, prep: Option<Prep>, tx: mpsc::Sender<Job>, waker: Arc<Waker>) {
    let job = move || {
        let result = (|| {
            let mut bg = load_background(&want)?;
            // Without them the change plays on the planes.
            let prepared = prep.and_then(|p| prepare(&mut bg, p).map(Box::new).map_err(|e| tracing::warn!("wallpaper transition: {e}")).ok());
            Ok((bg, prepared))
        })();
        let _ = tx.send(Job::Loaded { out, serial, want, result });
        waker.wake();
    };
    if let Err(err) = std::thread::Builder::new().name("mandara-wp-load".into()).spawn(job) {
        tracing::warn!("wallpaper loader: {err}");
    }
}

/// Decodes the (cached, output-sized) copy of the wallpaper and places it.
fn load_background(want: &Want) -> Result<paint::Background, String> {
    let (w, h) = want.size;
    let (prepared, _) = crate::wallpaper_fill::prepare(&want.path, want.fill, w, h)?;
    let img = image::open(&prepared).map_err(|e| format!("{}: {e}", prepared.display()))?;
    paint::background(img, want.fill, want.size, crate::wallpaper_fill::fill_color(&want.fill_color))
}

/// What [`bake`] needs besides the output and the scene.
struct BakeCx<'a> {
    text: &'a mut TextPainter,
    /// The halo plane is scaled up by the compositor (`wp_viewporter`).
    viewport: bool,
    /// Live audio levels for the ring (empty while silent).
    ring_bands: &'a [f32],
}

/// The shared text painter, with the Arabic fallback family of `scene`
/// (a scan of the font list: only when it changes).
fn text_painter<'a>(text: &'a mut Option<TextPainter>, arabic_font: &mut Option<String>, scene: &Scene) -> &'a mut TextPainter {
    let text = text.get_or_insert_with(TextPainter::new);
    // Arabic text the requested family lacks falls back to the user's
    // Arabic font first (cached inside TextPainter by `(lang, arabic)`).
    text.set_arabic_font(&scene.fonts.arabic);
    if arabic_font.as_deref() != Some(scene.fonts.arabic.as_str()) {
        *arabic_font = Some(scene.fonts.arabic.clone());
    }
    text
}

fn write_root_pixels(dst: &mut [u8], src: &[u8], abgr: bool) {
    for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0.iter()) {
        if abgr {
            d.copy_from_slice(s);
        } else {
            *d = [s[2], s[1], s[0], s[3]];
        }
    }
}

/// Paints the wallpaper on the root for compositors that mirror only that
/// buffer (Umbriel's overview). It needs full resolution: a smaller copy is
/// stretched back up by the compositor and looks blurry. The fallback is
/// recorded too, for when `commit` cannot reuse the pixel root.
/// Returns whether the pixel buffer was attached (`false` when the canvas
/// is not ready or the upload failed — callers that queue paints keep them).
fn paint_overview_root(host: &mut Host, id: u32, pixmap: &tiny_skia::Pixmap, fallback: Option<[u8; 4]>) -> bool {
    host.set_base(id, fallback);
    let size = (pixmap.width(), pixmap.height());
    match host.set_base_pixels(id, size, |dst, abgr| write_root_pixels(dst, pixmap.data(), abgr)) {
        Ok(true) => true,
        Ok(false) => false,
        Err(err) => {
            tracing::warn!("wallpaper overview root: {err:#}");
            false
        }
    }
}

/// Queues wallpaper pixels for Niri's Overview / between-workspace backdrop
/// and paints them as soon as that canvas is configured.
fn paint_niri_backdrop(
    backdrop: &mut Option<Host>,
    pending: &mut HashMap<u32, Arc<tiny_skia::Pixmap>>,
    id: u32,
    pixmap: &tiny_skia::Pixmap,
) {
    if backdrop.is_none() {
        return;
    }
    pending.insert(id, Arc::new(pixmap.clone()));
    if let Some(bd) = backdrop.as_mut() {
        let _ = bd.pump();
        bd.ensure_canvas(id, None);
        let _ = bd.pump();
        flush_backdrop_pending_hosts(bd, pending);
    }
}

fn clear_niri_backdrop(
    backdrop: &mut Option<Host>,
    pending: &mut HashMap<u32, Arc<tiny_skia::Pixmap>>,
    id: u32,
) {
    pending.remove(&id);
    let Some(bd) = backdrop.as_mut() else { return };
    bd.set_base(id, None);
    let _ = bd.commit(id, false);
}

/// Paints any queued Niri backdrop wallpaper whose canvas is ready.
fn flush_backdrop_pending_hosts(bd: &mut Host, pending: &mut HashMap<u32, Arc<tiny_skia::Pixmap>>) {
    let ready: Vec<u32> = bd.outputs().into_iter().filter(|o| o.logical.is_some()).map(|o| o.id).collect();
    let jobs: Vec<(u32, Arc<tiny_skia::Pixmap>)> = pending
        .iter()
        .filter(|(id, _)| ready.contains(id))
        .map(|(id, pm)| (*id, Arc::clone(pm)))
        .collect();
    for (id, pixmap) in jobs {
        if !paint_overview_root(bd, id, &pixmap, None) {
            continue;
        }
        if let Err(err) = bd.commit(id, false) {
            tracing::warn!("niri wallpaper backdrop: {err:#}");
            continue;
        }
        pending.remove(&id);
    }
}

/// Shows the change waiting for its transition surface now, and closes
/// that surface.
#[allow(clippy::too_many_arguments)]
fn settle_pending(
    host: &mut Host,
    out: &mut Out,
    scene: &Scene,
    alpha: bool,
    cx: &mut BakeCx<'_>,
    events: &async_channel::Sender<Event>,
    backdrop: &mut Option<Host>,
    backdrop_pending: &mut HashMap<u32, Arc<tiny_skia::Pixmap>>,
) -> anyhow::Result<()> {
    let Some(p) = out.pending.take() else { return Ok(()) };
    let _ = events.send_blocking(Event::OverlayCancel(out.id, p.serial));
    show(host, out, p.want, p.bg, scene, alpha, cx, Plan::Cut, events, backdrop, backdrop_pending)
}

/// Puts a freshly loaded wallpaper on screen (starting its transition).
#[allow(clippy::too_many_arguments)]
fn show(
    host: &mut Host,
    out: &mut Out,
    want: Want,
    bg: paint::Background,
    scene: &Scene,
    alpha: bool,
    cx: &mut BakeCx<'_>,
    plan: Plan,
    events: &async_channel::Sender<Event>,
    backdrop: &mut Option<Host>,
    backdrop_pending: &mut HashMap<u32, Arc<tiny_skia::Pixmap>>,
) -> anyhow::Result<()> {
    let id = out.id;
    // A change still playing on a transition surface lands first.
    settle_pending(host, out, scene, alpha, cx, events, backdrop, backdrop_pending)?;
    // An interrupted transition ends where it is. If its wallpaper cannot
    // get its own pixels back right now, its plane still holds a baked
    // desktop that must not become the outgoing one: cut to the new one.
    let mut cut_in = false;
    if out.trans.is_some() && !finish_transition(host, out)? {
        out.trans = None;
        cut_in = true;
    }
    let first = out.current().is_none();
    let size_changed = out.current().is_some_and(|s| s.want.size != want.size);
    let incoming = if first { out.cur } else { 1 - out.cur };
    let from = out.cur;
    // Reduced motion fades. The transition picked for this change plays on
    // a GPU surface when the job prepared one; otherwise the planes crop
    // and fade (`WallpaperTransition::software`).
    let (kind, prepared, wanted) = match plan {
        Plan::Auto { prepared, kind } => {
            let wanted = crate::wallpaper_shader::effective(kind, scene.reduce_motion);
            let prepared = prepared.filter(|_| !(cut_in || first || size_changed) && crate::wallpaper_shader::uses_shader(wanted));
            (wanted.software(), prepared, wanted)
        }
        Plan::Cut => (WallpaperTransition::None, None, WallpaperTransition::None),
        Plan::Fade => (WallpaperTransition::Fade, None, WallpaperTransition::Fade),
    };
    if let Some(prepared) = prepared {
        // The incoming slot as it will be, for baking its desktop.
        let slot = Slot { want: want.clone(), tone: bg.tone.clone() };
        let request = overlay_request(host, out, &slot, &bg, *prepared, wanted, scene, cx);
        drop(slot);
        let serial = out.serial;
        let deadline = Instant::now() + Duration::from_millis(scene.wallpaper.crossfade_ms.max(MIN_TRANSITION_MS)) + PENDING_SLACK;
        if let Some(req) = request
            && events.send_blocking(Event::Overlay(Box::new(req))).is_ok()
        {
            out.pending = Some(Pending { serial, want, bg, deadline });
            return Ok(());
        }
    }
    let instant = want.live || out.current().is_some_and(|s| s.want.live) || cut_in || first || size_changed || kind == WallpaperTransition::None || (kind == WallpaperTransition::Fade && !alpha) || (kind != WallpaperTransition::Fade && !host.supports_viewport());
    let animated = !instant && incoming != from;
    host.hide(id, WALLPAPER[incoming]);
    host.set_view(id, WALLPAPER[incoming], None);
    host.set_alpha(id, WALLPAPER[incoming], 1.0);
    let slot = Slot { want: want.clone(), tone: bg.tone };
    let pixmap = bg.pixmap;
    // Live scenes sit on Background under a transparent canvas; an opaque
    // root would cover them. Otherwise, on Umbriel, the root carries the
    // wallpaper for its overview, which mirrors only that buffer; elsewhere
    // nothing reads it, so it stays a 1 × 1 fill instead of a full-output
    // copy of the plane's pixels. Hyprland's fallback is opaque black so the
    // wallpaper planes still composite.
    if want.live {
        host.set_base(id, None);
    } else if overview_mirrors_root() {
        paint_overview_root(host, id, &pixmap, hyprland_opaque_root());
    } else {
        host.set_base(id, hyprland_opaque_root());
    }
    // Niri's Overview / between-workspace backdrop is a separate surface:
    // keep it filled even when the interactive root stays transparent.
    paint_niri_backdrop(backdrop, backdrop_pending, id, &pixmap);
    // A transition shows the whole incoming desktop on the incoming plane
    // (module docs); the wallpaper's own pixels wait for its end.
    let mut baked = None;
    if !want.live {
        let painted = host.paint(id, WALLPAPER[incoming], Place::Full, None, false, false, |pm| {
            pm.data_mut().copy_from_slice(pixmap.data());
            if animated {
                baked = bake(pm, out, &slot, scene, cx);
            }
        })?;
        if !painted {
            anyhow::bail!("no free buffer for the wallpaper");
        }
    }
    let raw = baked.is_some().then_some(pixmap);
    out.slots[incoming] = Some(slot);
    out.cur = incoming;
    if !animated {
        out.trans = None;
        host.hide(id, video::FILL_PLANE);
        if incoming != from {
            host.hide(id, WALLPAPER[from]);
            out.slots[from] = None;
        }
    } else {
        let geom = out.geom.unwrap_or(Geom { logical: want.size, physical: want.size, scale120: mandara_core::shm_canvas::SCALE_DENOMINATOR });
        let dur = Duration::from_millis(scene.wallpaper.crossfade_ms.max(MIN_TRANSITION_MS));
        match kind {
            WallpaperTransition::Fade => host.set_alpha(id, WALLPAPER[incoming], 0.0),
            _ => host.set_view(id, WALLPAPER[incoming], Some(reveal(kind, 0.0, geom, scene.rtl))),
        }
        out.trans = Some(Trans { from, kind, start: Instant::now(), dur, rtl: scene.rtl, raw });
    }
    Ok(())
}

/// Whether the compositor's overview shows only the canvas root (Umbriel),
/// so the root must hold the wallpaper's pixels.
fn overview_mirrors_root() -> bool {
    mandara_compositor::detected() == Some(mandara_compositor::CompositorKind::Umbriel)
}

/// Opaque black root under wallpaper planes on Hyprland; elsewhere the
/// root is transparent, or carries the wallpaper copy on Umbriel. On
/// Umbriel it is used only when that copy cannot be painted; live scenes
/// keep a transparent root.
fn hyprland_opaque_root() -> Option<[u8; 4]> {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").map(|_| [0, 0, 0, 255])
}

/// The transition surface's request for a change on `out` to `slot`
/// (with `bg`): the outgoing and incoming desktops baked
/// whole, as the planes show them, plus the look. `None` without an
/// output geometry.
#[allow(clippy::too_many_arguments)]
fn overlay_request(host: &Host, out: &Out, slot: &Slot, bg: &paint::Background, prepared: Prepared, kind: WallpaperTransition, scene: &Scene, cx: &mut BakeCx<'_>) -> Option<overlay::Request> {
    use crate::wallpaper_shader::{Frames, Image, Look, dominant, fraction};
    let geom = out.geom?;
    let (w, h) = geom.physical;
    let old_slot = out.current()?;
    // The outgoing desktop: its wallpaper decoded again and its live
    // planes.
    let Prepared { old, aux } = prepared;
    let mut from = old.pixmap.take();
    let old_slot = Slot { want: old_slot.want.clone(), tone: old_slot.tone.clone() };
    if let Some(mut pm) = tiny_skia::PixmapMut::from_bytes(&mut from, w, h) {
        bake(&mut pm, out, &old_slot, scene, cx);
    }
    drop(old_slot);
    // The incoming desktop, as its planes will show it.
    let mut to = bg.pixmap.data().to_vec();
    if let Some(mut pm) = tiny_skia::PixmapMut::from_bytes(&mut to, w, h) {
        bake(&mut pm, out, slot, scene, cx);
    }
    let logical = (geom.logical.0 as f32, geom.logical.1 as f32);
    let pointer = host.pointer().filter(|p| p.0 == out.id).map(|p| (p.1 as f32, p.2 as f32));
    let origin = if scene.wallpaper.transition_origin == mandara_config::desktop::TransitionOrigin::Pointer { fraction(pointer, logical) } else { [0.5, 0.5] };
    let look = Look {
        kind,
        origin,
        focus: fraction(pointer, logical),
        seed: (out.serial as u32).wrapping_mul(0x9e37_79b9) ^ out.id,
        intensity: scene.intensity,
        logical,
        scale: w as f32 / logical.0.max(1.0),
        rtl: scene.rtl,
        accent: scene.primary,
        dominant: dominant(&slot.tone),
        sketch: scene.wallpaper.sketch.clone(),
        subject: false,
    };
    Some(overlay::Request {
        out: out.id,
        serial: out.serial,
        output: out.name.clone(),
        logical: geom.logical,
        frames: Frames { from: Image::from_rgba((w, h), from), to: Image::from_rgba((w, h), to), aux },
        look,
        duration: Duration::from_millis(scene.wallpaper.crossfade_ms.max(MIN_TRANSITION_MS)),
    })
}

/// Ends the running transition: the incoming wallpaper stays alone, with
/// its own pixels painted back over the baked desktop (the live planes
/// switch to it in the same commit). `false` while no buffer is free for
/// that: the transition stays, at its end, for the next frame to finish.
fn finish_transition(host: &mut Host, out: &mut Out) -> anyhow::Result<bool> {
    let id = out.id;
    let Some(t) = out.trans.as_ref() else { return Ok(true) };
    // A plane of another size is replaced by the reload that size change
    // started; it must not be filled from these pixels.
    let fits = |raw: &tiny_skia::Pixmap| out.geom.is_some_and(|g| g.physical == (raw.width(), raw.height()));
    if let Some(raw) = t.raw.as_ref().filter(|r| fits(r))
        && !host.paint(id, WALLPAPER[out.cur], Place::Full, None, false, false, |pm| pm.data_mut().copy_from_slice(raw.data()))?
    {
        return Ok(false);
    }
    let Some(mut t) = out.trans.take() else { return Ok(true) };
    // Up to half a frame of pixels, needed until here.
    if !std::mem::take(&mut t.under).is_empty() {
        mandara_services::memory::request_trim();
    }
    host.set_alpha(id, WALLPAPER[out.cur], 1.0);
    host.set_view(id, WALLPAPER[out.cur], None);
    host.hide(id, video::FILL_PLANE);
    if t.from != out.cur {
        host.hide(id, WALLPAPER[t.from]);
        out.slots[t.from] = None;
    }
    Ok(true)
}

/// The incoming wallpaper's crop at eased progress `e` (wipe from the
/// reading side; grow and ripple from the centre, as a rectangle; tide
/// from the bottom edge; tear as a band opening from the middle seam).
fn reveal(kind: WallpaperTransition, e: f32, g: Geom, rtl: bool) -> View {
    let (lw, lh) = (g.logical.0.max(1) as i32, g.logical.1.max(1) as i32);
    let (pw, ph) = (g.physical.0 as f64, g.physical.1 as f64);
    let (x, y, w, h) = match kind {
        WallpaperTransition::Grow | WallpaperTransition::Ripple => {
            let (w, h) = (((lw as f32 * e).round() as i32).max(1), ((lh as f32 * e).round() as i32).max(1));
            ((lw - w) / 2, (lh - h) / 2, w, h)
        }
        WallpaperTransition::Tide => {
            let h = ((lh as f32 * e).round() as i32).max(1);
            (0, lh - h, lw, h)
        }
        WallpaperTransition::Tear => {
            let w = ((lw as f32 * e).round() as i32).max(1);
            ((lw - w) / 2, 0, w, lh)
        }
        _ => {
            let w = ((lw as f32 * e).round() as i32).max(1);
            (if rtl { lw - w } else { 0 }, 0, w, lh)
        }
    };
    let (sx, sy) = (pw / lw as f64, ph / lh as f64);
    let src_x = (x as f64 * sx).clamp(0.0, pw - 1.0);
    let src_y = (y as f64 * sy).clamp(0.0, ph - 1.0);
    let src_w = (w as f64 * sx).clamp(1.0, pw - src_x);
    let src_h = (h as f64 * sy).clamp(1.0, ph - src_y);
    View { source: (src_x, src_y, src_w, src_h), dest: (x, y, w, h) }
}

/// Lays out and paints the clock layer (only the planes whose content
/// changed) for the live slot ([`Out::live_slot`]).
///
/// Widgets-tab items need only the output's geometry: they paint even when
/// the wallpaper slot is not ready yet (still loading, failed, or no image
/// at all). The classic clock still waits for a slot.
fn decor(host: &mut Host, out: &mut Out, scene: &Scene, text: &mut TextPainter, viewport: bool) -> anyhow::Result<()> {
    let id = out.id;
    let cfg = &scene.wallpaper;
    let has_widgets = !scene.widgets.items.is_empty();
    let live = out.live_slot();
    let Some(geom) = out.geom else {
        hide_decor(host, out);
        return Ok(());
    };
    if !(cfg.desktop_clock || has_widgets) {
        hide_decor(host, out);
        return Ok(());
    }
    let names: Vec<String> = out.aliases.clone();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let slot_ready = out.slots[live].is_some();
    let legacy = if clock_shows_here(scene, &names) && slot_ready {
        clock_planes(host, out, scene, text, viewport, geom)?
    } else {
        if out.painted.geo.is_some() || out.painted.digits.is_some() || out.painted.halo.is_some() || out.painted.pill.is_some() {
            for p in [RING, HALO, DIGITS, PILL] {
                host.hide(id, p);
            }
            out.painted.halo = None;
            out.painted.digits = None;
            out.painted.pill = None;
            out.painted.geo = None;
            out.painted.accent = None;
        }
        None
    };

    // Desktop widgets: their planes. Run with an empty list too: the
    // planes of widgets that went away (or were switched off) are removed
    // there, not just forgotten. Tone comes from the slot when it exists;
    // without one, auto ink falls back to the theme primary (#268).
    let layers = {
        let slot = out.slots[live].as_ref();
        let tone = slot.map(|s| &s.tone);
        let wallpaper_key = key(slot.map(|s| &s.want.path));
        let o = output_cx(out, scene, geom, &names, tone);
        widgets::step_static(host, &mut out.widgets, &o, &scene.widgets, text, chrono::Local::now(), wallpaper_key)?
    };

    let order = stack_order(out.trans.as_ref().map(|t| t.from), out.cur, &layers.front);
    if out.painted.order != order {
        host.set_order(id, &order);
        out.painted.order = order;
    }
    match legacy {
        Some((geo, ink)) => {
            out.painted.accent = Some(ink.accent);
            out.painted.geo = Some(geo);
        }
        None => {
            out.painted.accent = None;
            out.painted.geo = None;
        }
    }
    Ok(())
}

/// Whether the classic clock shows on the output known by `names`.
fn clock_shows_here(scene: &Scene, names: &[&str]) -> bool {
    scene.wallpaper.desktop_clock && (scene.clock_displays.is_empty() || scene.clock_displays.iter().any(|d| names.iter().any(|n| n.eq_ignore_ascii_case(d))))
}

/// The output as the desktop widgets see it, over the wallpaper `tone`.
fn output_cx<'a>(out: &Out, scene: &'a Scene, geom: Geom, names: &'a [&'a str], tone: Option<&'a RgbImage>) -> widgets::OutputCx<'a> {
    widgets::OutputCx {
        id: out.id,
        names,
        logical: (geom.logical.0 as f32, geom.logical.1 as f32),
        physical: geom.physical,
        scale120: geom.scale120,
        tone,
        primary: scene.primary,
        fonts: &scene.fonts,
        safe: scene.safe_for(&out.aliases).scaled(geom.scale120 as f32 / mandara_core::shm_canvas::SCALE_DENOMINATOR as f32),
    }
}

/// Plane stacking, bottom to top. At rest: the wallpaper, audio ring, halo,
/// digits, the date pill, then the widgets. During a transition from slot
/// `from` that is the outgoing desktop, and the incoming wallpaper plane
/// (the whole incoming desktop baked in, [`bake`]) goes over it all.
fn stack_order(from: Option<usize>, cur: usize, front: &[usize]) -> Vec<usize> {
    let live = from.unwrap_or(cur);
    let mut order = vec![WALLPAPER[1 - live], WALLPAPER[live], RING, HALO, DIGITS, PILL];
    if from.is_some() {
        // The incoming plane goes on top instead.
        order.remove(0);
    }
    order.insert(0, video::FILL_PLANE);
    order.extend(front);
    if from.is_some() {
        order.push(WALLPAPER[1 - live]);
    }
    order
}

/// The classic clock's layout and ink over a wallpaper.
struct ClockFrame {
    geo: DecorGeometry,
    ink: desktop::Ink,
    lines: Vec<String>,
    safe: Insets,
    /// The families, the digits set in the clock's own font.
    fonts: FontNames,
}

impl ClockFrame {
    /// The clock of `scene` on an output known by `aliases`, inked for the
    /// wallpaper whose small copy is `tone`.
    fn new(scene: &Scene, aliases: &[String], geom: Geom, tone: &RgbImage, text: &mut TextPainter) -> Self {
        let cfg = &scene.wallpaper;
        let (lw, lh) = (geom.logical.0 as f32, geom.logical.1 as f32);
        let safe = scene.safe_for(aliases);
        let l = desktop::layout_in(lw, lh, cfg, safe);
        let tone = desktop::region_tone(tone, (l.center.0 / lw, l.center.1 / lh), (l.size * TONE_HALF_W_EM / lw, l.block_h * TONE_HALF_H_BLOCK / lh));
        let ink = desktop::ink_for(Some(tone), scene.primary);
        let digits = |s: &String| crate::widgets::clock::western_numerals(s);
        let lines: Vec<String> = desktop::clock_lines(&chrono::Local::now().naive_local(), cfg.clock_style, scene.h24).iter().map(digits).collect();
        let fonts = FontNames { display: scene.clock_look.family.clone().unwrap_or_else(|| scene.fonts.display.clone()), ..scene.fonts.clone() };
        let input = DecorInput { logical: (lw, lh), scale120: geom.scale120, cfg, lines: &lines, date: scene.date.as_ref(), ink, fonts: &fonts, safe };
        let geo = DecorGeometry::new(&input, text);
        Self { geo, ink, lines, safe, fonts }
    }

    fn input<'a>(&'a self, scene: &'a Scene, geom: Geom) -> DecorInput<'a> {
        let logical = (geom.logical.0 as f32, geom.logical.1 as f32);
        DecorInput { logical, scale120: geom.scale120, cfg: &scene.wallpaper, lines: &self.lines, date: scene.date.as_ref(), ink: self.ink, fonts: &self.fonts, safe: self.safe }
    }
}

/// The classic clock's planes (glow, digits, date pill); returns its
/// geometry and ink for the audio ring.
fn clock_planes(host: &mut Host, out: &mut Out, scene: &Scene, text: &mut TextPainter, viewport: bool, geom: Geom) -> anyhow::Result<Option<(DecorGeometry, desktop::Ink)>> {
    let id = out.id;
    let cfg = &scene.wallpaper;
    let Some(slot) = out.slots[out.live_slot()].as_ref() else { return Ok(None) };
    let frame = ClockFrame::new(scene, &out.aliases, geom, &slot.tone, text);
    let input = frame.input(scene, geom);
    let (geo, ink, l) = (&frame.geo, frame.ink, &frame.geo.layout);

    let k = key((geo.halo, geo.halo_buffer, ink.halo.to_rgba8(), l.center, l.size, l.block_h));
    if out.painted.halo != Some(k) {
        let place = if viewport { Place::Scaled { rect: geo.halo, buffer: geo.halo_buffer } } else { Place::Rect(geo.halo) };
        if !geo.halo.is_empty() && host.paint(id, HALO, place, None, false, true, |pm| paint::paint_halo(pm, geo, &ink))? {
            out.painted.halo = Some(k);
        }
    }
    let k = key((geo.digits, &frame.lines, ink.fg.to_rgba8(), ink.accent.to_rgba8(), cfg.clock_style, &frame.fonts, l.size, l.line_h));
    if out.painted.digits != Some(k) && !geo.digits.is_empty() && host.paint(id, DIGITS, Place::Rect(geo.digits), None, false, true, |pm| paint::paint_digits(pm, text, geo, &input))? {
        out.painted.digits = Some(k);
    }
    match geo.pill {
        Some(rect) => {
            let k = key((rect, &scene.date, ink.fg.to_rgba8(), ink.light, &scene.fonts, l.k));
            if out.painted.pill != Some(k) && host.paint(id, PILL, Place::Rect(rect), None, false, true, |pm| paint::paint_pill(pm, text, geo, &input))? {
                out.painted.pill = Some(k);
            }
        }
        None => {
            host.hide(id, PILL);
            out.painted.pill = None;
        }
    }
    Ok(Some((frame.geo.clone(), ink)))
}

/// Paints, over `slot`'s wallpaper already in `pm`, everything the live
/// planes would show for it — audio ring, halo, digits, date pill and
/// the widgets — with the painters and decisions of [`decor`], composed
/// as the compositor stacks those planes ([`paint::compose`]). Run once
/// when a transition starts; `None` when there is nothing to draw.
fn bake(pm: &mut tiny_skia::PixmapMut<'_>, out: &Out, slot: &Slot, scene: &Scene, cx: &mut BakeCx<'_>) -> Option<()> {
    let geom = out.geom?;
    let cfg = &scene.wallpaper;
    let has_widgets = !scene.widgets.items.is_empty();
    if !(cfg.desktop_clock || has_widgets) {
        return None;
    }
    let names: Vec<&str> = out.aliases.iter().map(String::as_str).collect();
    let clock = clock_shows_here(scene, &names).then(|| ClockFrame::new(scene, &out.aliases, geom, &slot.tone, cx.text));
    let o = output_cx(out, scene, geom, &names, Some(&slot.tone));
    let now = chrono::Local::now();
    let layer = |r: Rect, paint: &mut dyn FnMut(&mut tiny_skia::PixmapMut<'_>)| {
        let mut plane = tiny_skia::Pixmap::new(r.w.max(1), r.h.max(1))?;
        paint(&mut plane.as_mut());
        Some(plane)
    };
    if let Some(frame) = &clock {
        let (geo, ink, input) = (&frame.geo, frame.ink, frame.input(scene, geom));
        let text = &mut *cx.text;
        if out.ring > RING_DRAW_MIN && let Some(p) = layer(geo.ring, &mut |p| paint::paint_ring(p, geo, cx.ring_bands, out.ring, ink.accent)) {
            paint::compose(pm, &p, geo.ring, 1.0);
        }
        if !geo.halo.is_empty() {
            let (w, h) = if cx.viewport { geo.halo_buffer } else { (geo.halo.w, geo.halo.h) };
            if let Some(p) = layer(Rect::new(0, 0, w, h), &mut |p| paint::paint_halo(p, geo, &ink)) {
                paint::compose(pm, &p, geo.halo, 1.0);
            }
        }
        if !geo.digits.is_empty() && let Some(p) = layer(geo.digits, &mut |p| paint::paint_digits(p, text, geo, &input)) {
            paint::compose(pm, &p, geo.digits, 1.0);
        }
        if let Some(r) = geo.pill
            && let Some(p) = layer(r, &mut |p| paint::paint_pill(p, text, geo, &input))
        {
            paint::compose(pm, &p, r, 1.0);
        }
    }
    if has_widgets {
        widgets::compose_all(pm, &o, &scene.widgets, cx.text, &now);
    }
    Some(())
}

fn hide_decor(host: &mut Host, out: &mut Out) {
    for p in [RING, HALO, DIGITS, PILL] {
        host.hide(out.id, p);
    }
    out.widgets.remove_all(host, out.id);
    let order = stack_order(out.trans.as_ref().map(|transition| transition.from), out.cur, &[]);
    if out.painted.order != order {
        host.set_order(out.id, &order);
        out.painted.order = order;
    }
    let order = std::mem::take(&mut out.painted.order);
    out.painted = Painted { order, ..Painted::default() };
}

/// Composes exactly what the live canvas shows for `input` (wallpaper,
/// halo, digits, pill; no audio ring) into a PNG.
pub fn render_preview(input: &desktop::PreviewInput) -> Result<serde_json::Value, String> {
    let (pw, ph) = input.size;
    let scale120 = ((input.scale.max(0.25)) * mandara_core::shm_canvas::SCALE_DENOMINATOR as f32).round() as u32;
    let scale = scale120 as f32 / mandara_core::shm_canvas::SCALE_DENOMINATOR as f32;
    let (lw, lh) = (pw as f32 / scale, ph as f32 / scale);
    let cfg = &input.cfg;
    let want = Want { path: input.wallpaper.clone(), live: false, fill: cfg.fill, fill_color: cfg.fill_color.clone(), size: (pw, ph) };
    let bg = load_background(&want)?;
    let mut canvas = bg.pixmap.clone();
    let fonts = FontNames::from(&input.fonts);
    let mut info = serde_json::json!({ "path": input.out, "size": [pw, ph], "scale": scale, "clock": input.lines, "renderer": "software" });
    let ws = &input.widgets;
    let mut text = TextPainter::new();
    text.set_arabic_font(&fonts.arabic);
    let now = chrono::Local::now();
    let names: [&str; 0] = [];
    let o = widgets::OutputCx { id: 0, names: &names, logical: (lw, lh), physical: (pw, ph), scale120, tone: Some(&bg.tone), primary: input.primary, fonts: &fonts, safe: Insets::default() };
    if cfg.desktop_clock {
        let l = desktop::layout(lw, lh, cfg);
        let tone = desktop::region_tone(&bg.tone, (l.center.0 / lw, l.center.1 / lh), (l.size * TONE_HALF_W_EM / lw, l.block_h * TONE_HALF_H_BLOCK / lh));
        let ink = desktop::ink_for(Some(tone), input.primary);
        let date = input.date.as_ref();
        let dinput = DecorInput { logical: (lw, lh), scale120, cfg, lines: &input.lines, date, ink, fonts: &fonts, safe: Default::default() };
        let geo = DecorGeometry::new(&dinput, &mut text);
        let plane = |w: u32, h: u32| tiny_skia::Pixmap::new(w.max(1), h.max(1)).ok_or_else(|| "bad plane size".to_string());
        let mut halo = plane(geo.halo_buffer.0, geo.halo_buffer.1)?;
        paint::paint_halo(&mut halo.as_mut(), &geo, &ink);
        paint::compose(&mut canvas.as_mut(), &halo, geo.halo, 1.0);
        let mut digits = plane(geo.digits.w, geo.digits.h)?;
        paint::paint_digits(&mut digits.as_mut(), &mut text, &geo, &dinput);
        paint::compose(&mut canvas.as_mut(), &digits, geo.digits, 1.0);
        if let Some(r) = geo.pill {
            let mut pm = plane(r.w, r.h)?;
            paint::paint_pill(&mut pm.as_mut(), &mut text, &geo, &dinput);
            paint::compose(&mut canvas.as_mut(), &pm, r, 1.0);
        }
        info["ink"] = serde_json::json!(if ink.light { "light" } else { "dark" });
        info["planes"] = serde_json::json!({
            "halo": [geo.halo.x, geo.halo.y, geo.halo.w, geo.halo.h, geo.halo_buffer.0, geo.halo_buffer.1],
            "digits": [geo.digits.x, geo.digits.y, geo.digits.w, geo.digits.h],
            "pill": geo.pill.map(|r| vec![r.x as i64, r.y as i64, r.w as i64, r.h as i64]),
            "ring": [geo.ring.x, geo.ring.y, geo.ring.w, geo.ring.h],
        });
    }
    widgets::compose_all(&mut canvas.as_mut(), &o, ws, &mut text, &now);
    info["widgets"] = serde_json::json!(ws.items.iter().map(|w| w.id.clone()).collect::<Vec<_>>());
    // Straight alpha for PNG (the canvas is opaque).
    let out = image::RgbaImage::from_raw(pw, ph, canvas.take()).ok_or("bad output")?;
    if let Some(dir) = input.out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    out.save_with_format(&input.out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geom() -> Geom {
        Geom { logical: (2560, 1440), physical: (3840, 2160), scale120: 180 }
    }

    #[test]
    fn overview_root_copy_follows_the_shm_byte_order() {
        let src = [10, 20, 30, 40];
        let mut abgr = [0; 4];
        write_root_pixels(&mut abgr, &src, true);
        assert_eq!(abgr, src);
        let mut argb = [0; 4];
        write_root_pixels(&mut argb, &src, false);
        assert_eq!(argb, [30, 20, 10, 40]);
    }

    #[test]
    fn wipes_follow_the_reading_direction() {
        let v = reveal(WallpaperTransition::Wipe, 0.25, geom(), false);
        assert_eq!(v.dest, (0, 0, 640, 1440));
        assert_eq!(v.source, (0.0, 0.0, 960.0, 2160.0));
        let v = reveal(WallpaperTransition::Wipe, 0.25, geom(), true);
        assert_eq!(v.dest, (1920, 0, 640, 1440));
        assert_eq!(v.source.0, 2880.0);
        // Never an empty viewport (protocol error).
        let v = reveal(WallpaperTransition::Wipe, 0.0, geom(), false);
        assert!(v.dest.2 >= 1 && v.source.2 >= 1.0);
    }

    #[test]
    fn grow_reveals_from_the_centre_inside_the_buffer() {
        let v = reveal(WallpaperTransition::Grow, 0.5, geom(), false);
        assert_eq!(v.dest, (640, 360, 1280, 720));
        assert_eq!(v.source, (960.0, 540.0, 1920.0, 1080.0));
        let full = reveal(WallpaperTransition::Grow, 1.0, geom(), false);
        assert!(full.source.0 + full.source.2 <= 3840.0 && full.source.1 + full.source.3 <= 2160.0);
    }

    /// Frame size of the synthetic desktops.
    const W: u32 = 48;
    const H: u32 = 32;
    /// Largest deviation from the exact blend allowed (8-bit rounding of the
    /// compositor's over operator, twice).
    const BLEND_TOLERANCE: u8 = 2;
    /// What stacking the incoming clock layer unfaded over both
    /// wallpapers got wrong by, at least, in these scenes.
    const OLD_STACK_ERROR: u8 = 20;
    /// Mid-fade progress values checked.
    const PROGRESS: [f32; 3] = [0.25, 0.5, 0.75];
    /// The clock: a soft halo and opaque digit blocks, frame px.
    const HALO_RECT: Rect = Rect::new(6, 2, 36, 26);
    const DIGITS_RECT: Rect = Rect::new(14, 7, 20, 14);

    /// An opaque wallpaper whose channels follow `f(x, y)`.
    fn wallpaper(f: impl Fn(u32, u32) -> [u8; 3]) -> tiny_skia::Pixmap {
        let mut pm = tiny_skia::Pixmap::new(W, H).unwrap();
        for (i, px) in pm.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let [r, g, b] = f(i as u32 % W, i as u32 / W);
            px.copy_from_slice(&[r, g, b, u8::MAX]);
        }
        pm
    }

    /// A premultiplied plane of `r`'s size, colour `rgb` at coverage `a(x, y)`.
    fn plane(r: Rect, rgb: [u8; 3], a: impl Fn(u32, u32) -> f32) -> tiny_skia::Pixmap {
        let mut pm = tiny_skia::Pixmap::new(r.w, r.h).unwrap();
        for (i, px) in pm.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let cov = a(i as u32 % r.w, i as u32 / r.w).clamp(0.0, 1.0);
            let k = |c: u8| (c as f32 * cov).round() as u8;
            px.copy_from_slice(&[k(rgb[0]), k(rgb[1]), k(rgb[2]), (cov * 255.0).round() as u8]);
        }
        pm
    }

    /// One desktop: wallpaper and clock layer (in its ink).
    struct Desk {
        wallpaper: tiny_skia::Pixmap,
        halo: tiny_skia::Pixmap,
        digits: tiny_skia::Pixmap,
    }

    impl Desk {
        fn new(wallpaper: tiny_skia::Pixmap, ink: [u8; 3]) -> Self {
            let (hw, hh) = (HALO_RECT.w as f32 / 2.0, HALO_RECT.h as f32 / 2.0);
            let halo = plane(HALO_RECT, ink, |x, y| 0.55 * (1.0 - ((x as f32 - hw) / hw).powi(2) - ((y as f32 - hh) / hh).powi(2)));
            let digits = plane(DIGITS_RECT, ink, |x, y| if (x / 3 + y / 4) % 2 == 0 { 1.0 } else { 0.0 });
            Self { wallpaper, halo, digits }
        }

        /// The planes over the wallpaper, bottom to top, by plane index.
        fn layers(&self) -> Vec<(usize, &tiny_skia::Pixmap, Rect)> {
            vec![(HALO, &self.halo, HALO_RECT), (DIGITS, &self.digits, DIGITS_RECT)]
        }

        /// The desktop alone, composed as the compositor stacks its planes.
        fn composite(&self) -> tiny_skia::Pixmap {
            let mut pm = self.wallpaper.clone();
            self.bake(&mut pm);
            pm
        }

        /// What a transition paints on the incoming plane ([`bake`]): the
        /// clock layer over the wallpaper already there.
        fn bake(&self, pm: &mut tiny_skia::Pixmap) {
            for (_, p, r) in self.layers() {
                paint::compose(&mut pm.as_mut(), p, r, 1.0);
            }
        }
    }

    /// The compositor: `planes` (index → pixels, place, alpha multiplier)
    /// stacked in `order` over black.
    fn screen(order: &[usize], planes: &[(usize, &tiny_skia::Pixmap, Rect, f32)]) -> tiny_skia::Pixmap {
        let mut out = tiny_skia::Pixmap::new(W, H).unwrap();
        out.fill(tiny_skia::Color::BLACK);
        for i in order {
            for (_, pm, r, a) in planes.iter().filter(|p| p.0 == *i) {
                paint::compose(&mut out.as_mut(), pm, *r, *a);
            }
        }
        out
    }

    /// Largest channel difference between `got` and `(1 − e)·a + e·b` in `r`.
    fn deviation(got: &tiny_skia::Pixmap, a: &tiny_skia::Pixmap, b: &tiny_skia::Pixmap, e: f32, r: Rect) -> u8 {
        let mut worst = 0;
        for y in r.y as u32..r.bottom() as u32 {
            for x in r.x as u32..r.right() as u32 {
                let i = ((y * W + x) * 4) as usize;
                for c in 0..3 {
                    let want = ((1.0 - e) * a.data()[i + c] as f32 + e * b.data()[i + c] as f32).round() as i32;
                    worst = worst.max((got.data()[i + c] as i32 - want).unsigned_abs() as u8);
                }
            }
        }
        worst
    }

    /// The renderer's planes mid-transition from slot 0 (`old`) to slot 1
    /// (`new`, baked into its wallpaper plane) at eased progress `e`.
    fn mid_fade(old: &Desk, new: &Desk, e: f32) -> tiny_skia::Pixmap {
        let (from, cur) = (0, 1);
        let mut baked = new.wallpaper.clone();
        new.bake(&mut baked);
        let full = Rect::new(0, 0, W, H);
        let mut planes = vec![(WALLPAPER[from], &old.wallpaper, full, 1.0), (WALLPAPER[cur], &baked, full, e)];
        planes.extend(old.layers().into_iter().map(|(i, p, r)| (i, p, r, 1.0)));
        screen(&stack_order(Some(from), cur, &[]), &planes)
    }

    /// What stacking without baking showed: both wallpapers faded, with
    /// the incoming clock layer at full strength over them.
    fn old_mid_fade(old: &Desk, new: &Desk, e: f32) -> tiny_skia::Pixmap {
        let full = Rect::new(0, 0, W, H);
        let mut planes = vec![(WALLPAPER[0], &old.wallpaper, full, 1.0), (WALLPAPER[1], &new.wallpaper, full, e)];
        planes.extend(new.layers().into_iter().map(|(i, p, r)| (i, p, r, 1.0)));
        screen(&[WALLPAPER[0], WALLPAPER[1], HALO, DIGITS], &planes)
    }

    fn desks() -> (Desk, Desk) {
        let violet = wallpaper(|x, y| [60 + x as u8, 40 + y as u8 * 2, 120]);
        let dune = wallpaper(|x, y| [240 - x as u8, 190 - y as u8 * 3, 150 + (x as u8 % 7) * 5]);
        // Light ink on the dark wallpaper, dark ink on the light one.
        (Desk::new(violet, [245, 240, 255]), Desk::new(dune, [30, 20, 15]))
    }

    #[test]
    fn crossfades_blend_the_whole_desktops() {
        let clock = HALO_RECT.union(&DIGITS_RECT);
        let full = Rect::new(0, 0, W, H);
        let (old, new) = desks();
        let (a, b) = (old.composite(), new.composite());
        let mut old_worst = 0;
        for e in PROGRESS {
            let got = mid_fade(&old, &new, e);
            let d = deviation(&got, &a, &b, e, clock);
            assert!(d <= BLEND_TOLERANCE, "at {e}: the clock area is {d} levels off the blend");
            assert!(deviation(&got, &a, &b, e, full) <= BLEND_TOLERANCE, "at {e}: the frame is off the blend");
            old_worst = old_worst.max(deviation(&old_mid_fade(&old, &new, e), &a, &b, e, clock));
        }
        // The check catches the rectangle the old stacking showed.
        assert!(old_worst >= OLD_STACK_ERROR, "the old stacking was only {old_worst} levels off");
    }

    #[test]
    fn a_transition_ends_on_the_live_desktop() {
        // At the end the incoming plane gets its own pixels back and the live
        // planes show the new desktop: no pop from the baked picture.
        let (old, new) = desks();
        let full = Rect::new(0, 0, W, H);
        let baked = mid_fade(&old, &new, 1.0);
        let mut planes = vec![(WALLPAPER[1], &new.wallpaper, full, 1.0)];
        planes.extend(new.layers().into_iter().map(|(i, p, r)| (i, p, r, 1.0)));
        let live = screen(&stack_order(None, 1, &[]), &planes);
        assert!(deviation(&live, &baked, &baked, 0.0, full) <= BLEND_TOLERANCE);
    }

    #[test]
    fn stacking_puts_the_baked_incoming_plane_on_top() {
        let front = [PLANE_A, PLANE_B];
        // At rest: wallpaper, clock planes, then the widgets.
        assert_eq!(stack_order(None, 1, &front), vec![video::FILL_PLANE, WALLPAPER[0], WALLPAPER[1], RING, HALO, DIGITS, PILL, PLANE_A, PLANE_B]);
        assert_eq!(stack_order(None, 0, &[]), vec![video::FILL_PLANE, WALLPAPER[1], WALLPAPER[0], RING, HALO, DIGITS, PILL]);
        // Mid-transition from slot 0 to 1: the outgoing desktop, whole, under
        // the incoming wallpaper plane.
        let order = stack_order(Some(0), 1, &front);
        assert_eq!(order.first(), Some(&video::FILL_PLANE));
        assert_eq!(order.get(1), Some(&WALLPAPER[0]));
        assert_eq!(order.last(), Some(&WALLPAPER[1]));
    }

    /// Widget plane indices for the stacking test.
    const PLANE_A: usize = widgets::PLANE_BASE;
    const PLANE_B: usize = widgets::PLANE_BASE + 1;
}
