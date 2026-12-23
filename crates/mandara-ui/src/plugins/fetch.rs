//! Fetch: your system as a poster window.
//!
//! A `neofetch` reimagined in the desktop stats widgets' Material 3
//! Expressive language: the `user@host` name as a giant mixed-weight
//! display word, the live CPU / memory / GPU figures as huge black
//! numerals, temperature and battery on one full-bleed primary strip,
//! and the classic fetch rows set as type. No charts and no progress
//! bars — the numbers are the graphics.
//!
//! The window is Fetch's own surface: `mandara fetch` is a hidden
//! subcommand that opens a real `xdg_toplevel` (`org.mandara.fetch`) in
//! its own process, like Studio and the greeter, so the poster can be
//! captured as a window (the shell's screenshot tool, OBS, the portal
//! picker) and shows up in the window list. The plugin's bar item and
//! its `fetch open|close|text` commands spawn that process (or ask the
//! running one to raise or close); nothing is sampled while no fetch
//! window is open, and closing the window ends the process.
//!
//! Data is shared with the desktop machine card: identity comes from
//! `crate::desktop_info::fetch`, live figures from the backdrop stats
//! snapshot and a direct battery read. One shape per kind, on every
//! surface: Arch for the app, a four-sided cookie for CPU, a square for
//! memory, a diagonal pill for GPU, a sunny cookie for temperature and
//! a bun for battery — the desktop widgets' own fits and pastel turns.

use std::io::{BufRead as _, BufReader};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Bounds, ClickEvent, ClipboardItem, Context, Div, FocusHandle, FontStyle, FontWeight, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowHandle, WindowKind, WindowOptions, canvas, div,
    point, prelude::FluentBuilder as _, px, size,
};
use mandara_core::ToGpui as _;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{CommandSpec, Output, PluginInstance, PluginManifest, PluginRegistry};
use mandara_theme::{Color, MandaraPalette};
use serde_json::json;

use super::fn_view;
use super::panel_fx::{BADGE_APP, BADGE_CPU, BADGE_GPU, BADGE_MEMORY, BadgeFit, TURN_CPU, TURN_GPU, TURN_MEMORY, pastel, percent_text, shape_badge};
use super::resources::demo;
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::icon_button;
use crate::widgets::battery::{BatteryInfo, ChargeState};
use crate::widgets::system::format_bytes;

pub const ID: &str = "fetch";

/// How often the open window re-reads the machine and the live figures
/// (`refresh_s` in `[plugins.settings.fetch]`).
pub const DEFAULT_REFRESH_S: i64 = 2;
/// Bounds for [`DEFAULT_REFRESH_S`] (the stats snapshot itself caches
/// for two seconds, so faster would only re-read the same numbers).
pub const REFRESH_S_RANGE: (i64, i64) = (2, 60);

fn refresh_every(cx: &App) -> Duration {
    let secs: i64 = crate::state::config(cx).read(cx).snapshot().plugins.setting(ID, "refresh_s", DEFAULT_REFRESH_S);
    Duration::from_secs(secs.clamp(REFRESH_S_RANGE.0, REFRESH_S_RANGE.1) as u64)
}

/// Window size at first open: the poster's natural landscape frame.
const WINDOW_DEFAULT_W_PX: f32 = 650.0;
/// See [`WINDOW_DEFAULT_W_PX`].
const WINDOW_DEFAULT_H_PX: f32 = 660.0;
/// Smallest the poster may be dragged to (the compact layout takes over).
const WINDOW_MIN_W_PX: f32 = 440.0;
/// See [`WINDOW_MIN_W_PX`].
const WINDOW_MIN_H_PX: f32 = 560.0;
/// At or above this width the poster is the full three-column composition.
const WIDE_W_PX: f32 = 620.0;
/// Below this width the hostname and numerals step down a size.
const COMPACT_W_PX: f32 = 460.0;
/// Page padding inside the poster.
const PAD_PX: f32 = 18.0;
/// Air between poster sections.
const SECTION_GAP_PX: f32 = 10.0;
/// The header Arch badge's side.
const HEADER_BADGE_PX: f32 = 28.0;
/// Header icon buttons' diameter.
const HEADER_BUTTON_PX: f32 = 28.0;
/// The hostname's size on a wide window.
const HOSTNAME_WIDE_PX: f32 = 46.0;
/// The hostname's size between the wide and compact widths.
const HOSTNAME_MID_PX: f32 = 38.0;
/// The hostname's size on a compact window.
const HOSTNAME_COMPACT_PX: f32 = 29.0;
/// The hostname never shrinks below this, however long the name is.
const HOSTNAME_MIN_PX: f32 = 16.0;
/// Average glyph advance of the display face as a share of its size,
/// for fitting the hostname to the window width (Unbounded is wide:
/// its lowercase and `@` advance near a full em).
const HOSTNAME_CHAR_W: f32 = 1.0;
/// The giant display lines' leading as a share of their size: the
/// display face's natural leading is far taller than its glyphs, and
/// the poster stacks five of those lines tight.
const DISPLAY_LEADING: f32 = 1.08;
/// The strip numerals' leading (a touch airier: the strip clips its
/// children at its corners, and degree signs sit high).
const STRIP_LEADING: f32 = 1.18;
/// Mono eyebrow and identity label sizes.
const EYEBROW_PX: f32 = 11.0;
/// The live-figure badges' side; the desktop tiles use 34 at 240 wide,
/// the poster is wider, so its seats grow a step.
const TILE_BADGE_PX: f32 = 28.0;
/// The giant live numerals on a wide window.
const NUMERAL_PX: f32 = 52.0;
/// The giant live numerals on a compact window.
const NUMERAL_COMPACT_PX: f32 = 40.0;
/// Each numeral column's floor width before the row wraps.
const NUMERAL_MIN_W_PX: f32 = 150.0;
/// The pastel tick under each numeral.
const TICK_W_PX: f32 = 26.0;
/// See [`TICK_W_PX`].
const TICK_H_PX: f32 = 5.0;
/// The primary strip's corner radius.
const STRIP_RADIUS_PX: f32 = 17.0;
/// Padding inside the primary strip.
const STRIP_PAD_PX: f32 = 14.0;
/// The giant temperature numeral in the strip.
const STRIP_TEMP_PX: f32 = 46.0;
/// The battery numeral in the strip.
const STRIP_BATT_PX: f32 = 32.0;
/// The decorative sunny shape bleeding off the strip's edge: its side.
const STRIP_SUNNY_PX: f32 = 200.0;
/// How far the decorative sunny shape bleeds past the strip's top-right.
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
/// The decorative sunny shape's wash over the primary fill.
const STRIP_SUNNY_ALPHA: f32 = 0.16;
/// Identity labels (mono, dim) and values (semibold) sizes.
const ROW_LABEL_PX: f32 = 11.0;
/// See [`ROW_LABEL_PX`].
const ROW_VALUE_PX: f32 = 14.0;
/// Each identity cell's floor width before the grid wraps.
const ROW_CELL_W_PX: f32 = 165.0;
/// The gap between identity cells.
const ROW_GAP_PX: f32 = 12.0;
/// The outlined theme name's size.
const THEME_WORD_PX: f32 = 25.0;
/// The theme block's width: the name shrinks to fit it (see
/// [`theme_word_px`]) instead of pushing the identity grid aside.
const THEME_W_PX: f32 = 240.0;
/// Glyph advance of the all-caps theme name as a share of its size.
const THEME_CHAR_W: f32 = 1.18;
/// A palette shape's box: the M3E shapes fill it, so every dot reads the
/// same size whatever its outline.
const DOT_PX: f32 = 18.0;
/// The gap between palette dots.
const DOT_GAP_PX: f32 = 8.0;
/// Seconds one palette shape takes to become the next. The chain never
/// rests, so the row is always in motion instead of ticking once a cycle.
const DOT_MORPH_S: f32 = 0.9;
/// Frames per second the palette morphs at (the loading indicator's rate:
/// continuous at small sizes, and it drops to 4 fps in a background window).
const DOT_FPS: f32 = 15.0;
/// The shapes the palette dots cycle through: the M3E loading sequence, one
/// step apart per dot, so the row ripples instead of pulsing as one.
const DOT_SEQUENCE: [gpui_m3::ShapeName; 7] = gpui_m3::shapes::LOADING_SEQUENCE;
/// The spring a live figure counts up with: critically damped, so a number
/// never overshoots its value, at a pace that shows each integer of a small
/// percentage instead of flashing from 0 to the sample.
const COUNT_SPRING: gpui_m3::motion::Spring = gpui_m3::motion::Spring { stiffness: 200.0, damping_ratio: 1.0 };
/// The footer actions' height: the oversized pill of the reference posters.
const BUTTON_H_PX: f32 = 38.0;
/// The footer actions' horizontal padding.
const BUTTON_PAD_X_PX: f32 = 16.0;
/// The footer actions' icon size and label size.
const BUTTON_ICON_PX: f32 = 14.0;
/// See [`BUTTON_ICON_PX`].
const BUTTON_TEXT_PX: f32 = 13.0;
/// The gap inside a footer action (icon to label).
const BUTTON_GAP_PX: f32 = 8.0;
/// Battery's pastel turn (the desktop tile's bun badge).
const TURN_BATTERY: u32 = 130;
/// The battery badge's fit: the desktop tile's bun, glyph at half.
const BADGE_BATTERY: BadgeFit = (mandara_core::shape::Shape::Bun, 0.5, 0.0);
/// Seconds per hour and minute, for the uptime clock.
const SECS_PER_HOUR: u64 = 3600;
/// See [`SECS_PER_HOUR`].
const SECS_PER_MINUTE: u64 = 60;
/// How fast the window retries its first identity read (the machine is
/// read once on a background thread; the poster shows its loading
/// word until it lands), and how long it waits for that read before
/// painting with whatever it has.
const IDENTITY_RETRY: Duration = Duration::from_millis(250);
/// See [`IDENTITY_RETRY`].
const IDENTITY_WAIT: Duration = Duration::from_secs(3);
/// The two-sample gap for the `fetch text` CPU figure, mirroring
/// `system resources`.
const TEXT_SAMPLE_GAP: Duration = Duration::from_millis(120);
/// How long `fetch text` waits for the first machine read, and how
/// often it asks in that time.
const TEXT_IDENTITY_WAIT: Duration = Duration::from_secs(3);
/// See [`TEXT_IDENTITY_WAIT`].
const TEXT_IDENTITY_POLL: Duration = Duration::from_millis(100);
/// How long a second fetch waits for the first to start listening.
const STARTUP_WAIT: Duration = Duration::from_secs(5);
/// How often a starting fetch asks whether the first is listening yet.
const STARTUP_POLL: Duration = Duration::from_millis(50);
/// Longest a fetch window request may be.
const REQUEST_BYTES: usize = 4096;
/// A fetch window client has this long, in total, to send its request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);
/// Config file edits are debounced this long before the window follows.
const WATCH_DEBOUNCE: Duration = Duration::from_millis(150);
/// This many clicks is a double-click (drag to move, double to zoom).
const DOUBLE_CLICK: usize = 2;

/// The machine's static identity, owned (the desktop card's `FetchInfo`
/// carries a software-canvas logo this window never draws).
#[derive(Clone, Default)]
struct Identity {
    user: String,
    host: String,
    os: String,
    kernel: String,
    desktop: String,
    cpu: String,
    gpu: String,
    shell: String,
    screen: String,
    uptime_s: u64,
}

impl From<&crate::backdrop::widgets::FetchInfo> for Identity {
    fn from(f: &crate::backdrop::widgets::FetchInfo) -> Self {
        Self {
            user: f.user.clone(),
            host: f.host.clone(),
            os: f.os.clone(),
            kernel: f.kernel.clone(),
            // In the shell process the hub names the compositor; in
            // the fetch window process it cannot, so the shell passes
            // its kind at spawn (see COMPOSITOR_ENV).
            desktop: if f.desktop.is_empty() {
                std::env::var(COMPOSITOR_ENV).unwrap_or_default()
            } else {
                f.desktop.clone()
            },
            cpu: f.cpu.clone(),
            gpu: f.gpu.clone(),
            shell: f.shell.clone(),
            // Two identical outputs read as one line on a poster.
            screen: {
                let mut parts: Vec<&str> = Vec::new();
                for part in f.screen.split(", ") {
                    if !part.is_empty() && !parts.contains(&part) {
                        parts.push(part);
                    }
                }
                parts.join(", ")
            },
            uptime_s: f.uptime_s,
        }
    }
}

/// One sample of everything the poster shows. `None` figures are shown
/// as an em dash or omitted, never faked.
#[derive(Default)]
struct FetchData {
    identity: Option<Identity>,
    cpu: Option<f32>,
    mem: Option<f32>,
    mem_used: u64,
    mem_total: u64,
    gpu: Option<f32>,
    temp_c: Option<f32>,
    gpu_temp_c: Option<f32>,
    battery: Option<BatteryInfo>,
    /// `(used, total)` bytes of the root filesystem.
    disk: Option<(u64, u64)>,
}

fn sample_battery() -> Option<BatteryInfo> {
    if demo::active() {
        return Some(BatteryInfo { percent: demo::BATTERY_PERCENT, state: ChargeState::Discharging });
    }
    crate::widgets::battery::read_battery()
}

fn sample_disk() -> Option<(u64, u64)> {
    if demo::active() {
        return demo::disks().into_iter().find(|d| d.mount == "/").map(|d| (d.used, d.total));
    }
    crate::widgets::system::disk_usage("/")
}

/// One blocking sample of the live figures (runs off the UI thread):
/// the backdrop stats snapshot decomposed, plus battery state and disk.
/// `prime` (a window's or command's first sample only) fills the two
/// figures the snapshot cannot have yet — CPU has no baseline to
/// difference against for its first two seconds, and the GPU feed's
/// first read lands in the background for the next tick — with one
/// short direct read each, so the poster shows numbers, not dashes,
/// while the caches warm.
fn sample_live(prime: bool) -> FetchData {
    let s = crate::backdrop::widgets::stats_snapshot(Instant::now());
    let cpu = if prime && !demo::active() && s.cpu.is_none() {
        let a = crate::widgets::system::read_cpu_times();
        std::thread::sleep(TEXT_SAMPLE_GAP);
        let b = crate::widgets::system::read_cpu_times();
        match (a, b) {
            (Some(a), Some(b)) => Some(crate::widgets::system::cpu_usage(a, b)),
            _ => s.cpu,
        }
    } else {
        s.cpu
    };
    let (gpu, gpu_temp_c) = if prime && !demo::active() && s.gpu.is_none() {
        let snap = crate::widgets::gpu_feed::fresh(Duration::ZERO);
        match snap.gpus.iter().find(|g| g.load.is_some()) {
            Some(g) => (g.load, g.temp_c),
            None => (s.gpu, s.gpu_temp_c),
        }
    } else {
        (s.gpu, s.gpu_temp_c)
    };
    FetchData {
        cpu,
        mem: s.mem,
        mem_used: s.mem_bytes.0,
        mem_total: s.mem_bytes.1,
        gpu,
        temp_c: s.temp_c,
        gpu_temp_c,
        battery: sample_battery(),
        disk: sample_disk(),
        ..FetchData::default()
    }
}

/// The uptime clock: total hours (never days, so the poster keeps one
/// tabular shape), then minutes and seconds.
fn uptime_clock(secs: u64) -> String {
    let hours = secs / SECS_PER_HOUR;
    let minutes = (secs % SECS_PER_HOUR) / SECS_PER_MINUTE;
    let seconds = secs % SECS_PER_MINUTE;
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

/// The hostname's size at a window width: the tier size, shrunk only
/// when the name itself would overflow (identity never clips).
fn hostname_px(width: f32, name: &str) -> f32 {
    let base = if width >= WIDE_W_PX {
        HOSTNAME_WIDE_PX
    } else if width >= COMPACT_W_PX {
        HOSTNAME_MID_PX
    } else {
        HOSTNAME_COMPACT_PX
    };
    let avail = (width - PAD_PX * 2.0).max(HOSTNAME_MIN_PX);
    let est = name.chars().count() as f32 * HOSTNAME_CHAR_W * base;
    if est <= avail { base } else { (base * avail / est).max(HOSTNAME_MIN_PX) }
}

/// The theme name's size in its block: the base size, shrunk when a
/// long palette name would overflow (never below the row values' size).
fn theme_word_px(name: &str) -> f32 {
    // Palette names are set in capitals: Unbounded's caps and digits
    // advance wider than its lowercase, so measure them generously.
    let est = name.chars().count() as f32 * THEME_CHAR_W * THEME_WORD_PX;
    if est <= THEME_W_PX { THEME_WORD_PX } else { (THEME_WORD_PX * THEME_W_PX / est).max(ROW_LABEL_PX) }
}

/// The plain-text fetch (the `Copy text` button and `fetch text`):
/// the desktop machine card's lines, plus the live figures. Missing
/// figures are omitted, never shown as zero.
/// One `Label: value` line of the plain-text fetch, when the value exists.
fn push_row(lines: &mut Vec<String>, label: &'static str, value: &str) {
    if !value.is_empty() {
        lines.push(format!("{label}: {value}"));
    }
}

fn plain_text(data: &FetchData) -> String {
    let mut lines: Vec<String> = Vec::new();
    if let Some(id) = &data.identity {
        let head = match (id.user.is_empty(), id.host.is_empty()) {
            (false, false) => format!("{}@{}", id.user, id.host),
            (false, true) => id.user.clone(),
            (true, false) => id.host.clone(),
            (true, true) => String::new(),
        };
        if !head.is_empty() {
            lines.push(head);
        }
        push_row(&mut lines, t("OS"), &id.os);
        push_row(&mut lines, t("Kernel"), &id.kernel);
        push_row(&mut lines, t("Compositor"), &id.desktop);
        push_row(&mut lines, t("CPU"), &id.cpu);
        push_row(&mut lines, t("GPU"), &id.gpu);
        lines.push(format!("{}: {} / {}", t("Memory"), format_bytes(data.mem_used), format_bytes(data.mem_total)));
        lines.push(format!("{}: {}", t("Uptime"), crate::widgets::system::format_uptime(id.uptime_s)));
        push_row(&mut lines, t("Shell"), &id.shell);
        push_row(&mut lines, t("Screen"), &id.screen);
    }
    if let Some(cpu) = data.cpu {
        lines.push(format!("{}: {}", t("CPU"), percent_text(cpu)));
    }
    if let Some(mem) = data.mem {
        lines.push(format!("{}: {}", t("Memory"), percent_text(mem)));
    }
    if let Some(gpu) = data.gpu {
        lines.push(format!("{}: {}", t("GPU"), percent_text(gpu)));
    }
    if let Some(temp) = data.temp_c {
        lines.push(format!("{}: {}°", t("Temperature"), temp.round() as i64));
    }
    if let Some(b) = data.battery {
        lines.push(format!("{}: {}% ({})", t("Battery"), b.percent, battery_state_label(b.state)));
    }
    lines.join("\n")
}

fn battery_state_label(state: ChargeState) -> &'static str {
    match state {
        ChargeState::Charging => t("Charging"),
        ChargeState::Discharging => t("Discharging"),
        ChargeState::Full => t("Fully charged"),
        ChargeState::NotCharging => t("Not charging"),
        ChargeState::Unknown => t("Battery"),
    }
}

pub fn register(r: &mut PluginRegistry) {
    r.register(
        PluginManifest::builtin(ID, tk("Fetch"), tk("Show your system as a poster window you can capture and share"), None).opt_in(),
        |_window, cx, _panel_cx| {
            let bar = fn_view(
                None,
                |palette, _, _| icon("terminal", crate::style::bar_icon(BAR_ICON_PX), palette.on_surface).into_any_element(),
                _window,
                cx,
            );
            PluginInstance {
                bar: Some(bar),
                on_click: Some(std::rc::Rc::new(|_, cx| spawn_mandara(&["fetch"], hub_compositor(cx)))),
                ..PluginInstance::empty()
            }
        },
    );
    r.command(
        ID,
        CommandSpec::new("fetch open", tk("Open the system poster window"), |_, cx| {
            spawn_mandara(&["fetch"], hub_compositor(cx));
            Ok(json!({ "opened": true }))
        })
        .works_when_off()
        .example("fetch open"),
    );
    r.command(
        ID,
        CommandSpec::new("fetch close", tk("Close the system poster window"), |_, _| {
            spawn_mandara(&["fetch", "--close"], None);
            Ok(json!({ "closing": true }))
        })
        .works_when_off()
        .example("fetch close"),
    );
    r.command(
        ID,
        CommandSpec::new_output("fetch text", tk("The system summary as plain text (the Copy text button's words)"), |_, cx| {
            let (tx, rx) = async_channel::bounded(1);
            cx.spawn(async move |cx| {
                // The machine is read once on a background thread; the
                // first text request may be the one that starts that
                // read, so wait briefly for it instead of answering
                // without the identity lines.
                let mut identity = None;
                let deadline = Instant::now() + TEXT_IDENTITY_WAIT;
                while identity.is_none() && Instant::now() < deadline {
                    identity = cx.update(|app| crate::desktop_info::fetch(app).map(|f| Identity::from(&f)));
                    if identity.is_none() {
                        cx.background_executor().timer(TEXT_IDENTITY_POLL).await;
                    }
                }
                let text = mandara_services::runtime::unblock(move || text_sample(identity)).await;
                let _ = tx.send(Ok(text)).await;
            })
            .detach();
            Ok(Output::Pending(rx))
        })
        .works_when_off()
        .example("fetch text"),
    );
}

/// The `fetch text` sample: live figures off the UI thread, with the CPU
/// differenced over a short gap (a cold stats cache has no baseline).
fn text_sample(identity: Option<Identity>) -> String {
    let mut data = sample_live(true);
    data.identity = identity;
    plain_text(&data)
}

/// The bar icon's size.
const BAR_ICON_PX: f32 = 18.0;

/// The environment variable the shell passes its compositor kind in
/// when it spawns the fetch window (the lock screen's look export,
/// for the one fact only the shell process knows).
const COMPOSITOR_ENV: &str = "MANDARA_FETCH_COMPOSITOR";

/// The running shell's compositor kind, as its Debug name — the same
/// string the desktop machine card shows.
fn hub_compositor(cx: &App) -> Option<String> {
    crate::hub::try_hub(cx).and_then(|hub| hub.read(cx).compositor.as_ref().map(|c| format!("{:?}", c.kind())))
}

/// Spawns this binary detached in its own process group (the lock
/// screen's pattern: the child outlives a dying shell) and reaps it on
/// a side thread. `compositor` is the shell's own kind, passed so the
/// window process never has to detect anything itself.
fn spawn_mandara(args: &[&str], compositor: Option<String>) {
    use std::os::unix::process::CommandExt as _;
    let mut cmd = std::process::Command::new(mandara_config::paths::self_exe());
    cmd.args(args).stdin(std::process::Stdio::null()).process_group(0);
    if let Some(kind) = compositor {
        cmd.env(COMPOSITOR_ENV, kind);
    }
    match cmd.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(err) => tracing::warn!("fetch: spawning {} {}: {err}", mandara_config::paths::self_exe().display(), args.join(" ")),
    }
}

/// The one fetch window, for the single-instance raise.
#[derive(Default)]
struct FetchWindow(Option<WindowHandle<FetchView>>);
impl Global for FetchWindow {}

fn fetch_socket() -> PathBuf {
    mandara_config::paths::ipc_socket().with_file_name("mandara-fetch.sock")
}

/// Hands `request` ("raise" or "close") to a listening fetch window.
fn send_to_running_fetch(sock: &std::path::Path, request: &str) -> bool {
    use std::io::Write as _;
    let Ok(mut stream) = UnixStream::connect(sock) else { return false };
    let _ = stream.set_write_timeout(Some(REQUEST_TIMEOUT));
    stream.write_all(format!("{request}\n").as_bytes()).is_ok()
}

/// Reads one short request line from a fetch client, bounded in size
/// and total time (a client that never finishes loses its turn).
fn read_request(stream: &UnixStream) -> anyhow::Result<String> {
    use anyhow::Context as _;
    stream.set_read_timeout(Some(REQUEST_TIMEOUT)).context("setting the fetch request timeout")?;
    use std::io::Read as _;
    let mut reader = BufReader::with_capacity(REQUEST_BYTES, stream.take(REQUEST_BYTES as u64 + 1));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    if line.len() > REQUEST_BYTES {
        anyhow::bail!("fetch request is larger than {REQUEST_BYTES} bytes");
    }
    Ok(line)
}

fn begin_move(window: &mut Window) {
    if window.last_input_was_touch() {
        return;
    }
    if !mandara_compositor::begin_interactive_move() {
        window.start_window_move();
    }
}

/// Whether Fetch draws its own titlebar controls (Studio's rule: the
/// compositor's answer wins).
fn client_controls(decorations: gpui::Decorations, compositor: Option<mandara_config::compositor::Target>) -> bool {
    match decorations {
        gpui::Decorations::Client { .. } => true,
        gpui::Decorations::Server => !compositor.is_some_and(mandara_config::compositor::Target::decorates_windows),
    }
}

fn running_compositor() -> Option<mandara_config::compositor::Target> {
    use mandara_compositor::CompositorKind;
    static RUNNING: OnceLock<Option<mandara_config::compositor::Target>> = OnceLock::new();
    *RUNNING.get_or_init(|| mandara_compositor::detected().map(CompositorKind::target))
}

fn window_options() -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(t("Fetch").into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(WINDOW_DEFAULT_W_PX), px(WINDOW_DEFAULT_H_PX)),
        })),
        focus: true,
        show: true,
        kind: WindowKind::Normal,
        app_id: Some(mandara_core::FETCH_APP_ID.to_string()),
        window_min_size: Some(size(px(WINDOW_MIN_W_PX), px(WINDOW_MIN_H_PX))),
        window_decorations: Some(WindowDecorations::Server),
        window_background: WindowBackgroundAppearance::Transparent,
        inactive_frame_interval: None,
        ..Default::default()
    }
}

/// Opens the poster window in its own process (`mandara fetch`), or
/// closes the running one with `close`. A second open raises the first
/// window instead of stacking posters.
pub fn run(close: bool) -> anyhow::Result<()> {
    use anyhow::Context as _;
    use std::os::unix::net::UnixListener;

    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        anyhow::bail!("Mandara Fetch requires a Wayland session (WAYLAND_DISPLAY is not set)");
    }
    let sock = fetch_socket();
    if close {
        let _ = send_to_running_fetch(&sock, "close");
        return Ok(());
    }
    if send_to_running_fetch(&sock, "raise") {
        return Ok(());
    }
    let lock_path = sock.with_extension("lock");
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path).with_context(|| format!("opening {}", lock_path.display()))?;
    if lock.try_lock().is_err() {
        let deadline = Instant::now() + STARTUP_WAIT;
        while Instant::now() < deadline {
            if send_to_running_fetch(&sock, "raise") {
                return Ok(());
            }
            std::thread::sleep(STARTUP_POLL);
        }
        anyhow::bail!("another Fetch window is starting but is not answering ({})", sock.display());
    }
    let _ = std::fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).with_context(|| format!("binding {}", sock.display()))?;
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600)).with_context(|| format!("restricting {}", sock.display()))?;
    }
    let (req_tx, req_rx) = async_channel::unbounded::<String>();
    std::thread::Builder::new().name("mandara-fetch-ipc".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let request = match read_request(&stream) {
                Ok(request) => request,
                Err(err) => {
                    tracing::debug!("fetch ipc client: {err:#}");
                    continue;
                }
            };
            if req_tx.send_blocking(request.trim().to_string()).is_err() {
                break;
            }
        }
    })?;

    let store = mandara_config::ConfigStore::open_default().context("opening config")?;
    let watcher = store.watch(WATCH_DEBOUNCE).context("watching config")?;
    // The outputs query is a Wayland round-trip: off the startup path,
    // so the window maps first and its screen row fills in on arrival.
    let (out_tx, out_rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("mandara-fetch-outputs".into())
        .spawn(move || {
            let _ = out_tx.send(mandara_core::query_outputs().unwrap_or_default());
        })
        .context("spawning the outputs query")?;
    let cfg = store.snapshot();

    gpui_platform::application().with_assets(crate::MandaraAssets).run(move |cx: &mut App| {
        mandara_i18n::set_language(cfg.general.locale.lang());
        cx.set_global(crate::Fonts::resolve(&cfg.typography, cx));
        let (config, _shell) = crate::init_state(store, cx);
        crate::state::init_language(cx);
        crate::style::init(cx);
        crate::style::follow_system_motion(cx);

        // Re-resolve fonts when the appearance settings change (the
        // shell's pattern): typography is the only input that matters here.
        let mut typography = cfg.typography.clone();
        cx.observe(&config, move |config, cx| {
            let next = config.read(cx).get().typography.clone();
            if next != typography {
                cx.set_global(crate::Fonts::resolve(&next, cx));
                typography = next;
                cx.refresh_windows();
            }
        })
        .detach();

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        // Live config edits (theme, refresh interval) reach the poster.
        let changes = watcher.receiver();
        cx.spawn(async move |cx| {
            let mut watcher = watcher;
            while changes.recv().await.is_ok() {
                watcher = mandara_services::runtime::unblock(move || {
                    if let Err(error) = watcher.refresh() {
                        tracing::warn!("watching config links: {error:#}");
                    }
                    watcher
                })
                .await;
                let task = cx.update(crate::reload_config_from_disk);
                let _ = task.await;
            }
        })
        .detach();

        cx.spawn(async move |cx| {
            while let Ok(request) = req_rx.recv().await {
                if request == "close" {
                    cx.update(|cx| cx.quit());
                } else {
                    cx.update(|cx| {
                        if let Some(handle) = cx.try_global::<FetchWindow>().and_then(|w| w.0) {
                            let _ = handle.update(cx, |_, window, _| window.activate_window());
                        }
                    });
                }
            }
        })
        .detach();

        let mut options = window_options();
        if let Some(display) = cx.primary_display()
            && let Some(WindowBounds::Windowed(bounds)) = options.window_bounds.as_mut()
        {
            let available = display.bounds().size;
            bounds.size.width = bounds.size.width.min(available.width.max(px(WINDOW_MIN_W_PX)));
            bounds.size.height = bounds.size.height.min(available.height.max(px(WINDOW_MIN_H_PX)));
        }
        match cx.open_window(options, |window, cx| cx.new(|cx| FetchView::new(window, cx))) {
            Ok(handle) => {
                cx.set_global(FetchWindow(Some(handle)));
                // Outputs land after first paint: install them and
                // re-read once so the screen row joins the poster.
                cx.spawn(async move |cx| {
                    let outputs = cx.background_executor().spawn(async move { out_rx.recv().unwrap_or_default() }).await;
                    cx.update(|cx| {
                        cx.set_global(crate::overlays::Outputs(outputs));
                        if let Some(handle) = cx.try_global::<FetchWindow>().and_then(|w| w.0) {
                            let _ = handle.update(cx, |view, _, cx| view.kick_sample(cx));
                        }
                    });
                })
                .detach();
            }
            Err(err) => {
                tracing::error!("opening Fetch: {err:#}");
                cx.quit();
            }
        }
    });
    let _ = std::fs::remove_file(&sock);
    Ok(())
}

struct FetchView {
    focus: FocusHandle,
    data: FetchData,
    copied: bool,
}

impl FetchView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe(&mandara_core::theme_entity(cx), |_, _, cx| cx.notify()).detach();
        cx.spawn(async move |me, cx| {
            // The first paint is atomic: wait (bounded) for the machine
            // read, then sample live figures behind it, so the poster
            // appears complete in one paint — never identity over
            // dashed figures, then figures popping in after.
            let mut identity = None;
            let deadline = Instant::now() + IDENTITY_WAIT;
            while identity.is_none() && Instant::now() < deadline {
                identity = cx.update(|app| crate::desktop_info::fetch(app).map(|f| Identity::from(&f)));
                if identity.is_none() {
                    cx.background_executor().timer(IDENTITY_RETRY).await;
                    if me.upgrade().is_none() {
                        return;
                    }
                }
            }
            let mut prime = true;
            loop {
                if identity.is_none() {
                    identity = cx.update(|app| crate::desktop_info::fetch(app).map(|f| Identity::from(&f)));
                }
                let mut data = mandara_services::runtime::unblock(move || sample_live(prime)).await;
                prime = false;
                data.identity = identity;
                let every = cx.update(|app| refresh_every(app));
                let alive = me
                    .update(cx, |view, cx| {
                        view.data = data;
                        view.copied = false;
                        cx.notify();
                    })
                    .is_ok();
                if !alive {
                    break;
                }
                cx.background_executor().timer(every).await;
                if me.upgrade().is_none() {
                    break;
                }
                // Refresh the identity for the next tick (uptime moves).
                identity = cx.update(|app| crate::desktop_info::fetch(app).map(|f| Identity::from(&f)));
            }
        })
        .detach();
        Self { focus, data: FetchData::default(), copied: false }
    }

    /// One immediate re-sample (the refresh button and `R`).
    fn kick_sample(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |me, cx| {
            let identity = cx.update(|app| crate::desktop_info::fetch(app).map(|f| Identity::from(&f)));
            let mut data = mandara_services::runtime::unblock(|| sample_live(false)).await;
            data.identity = identity;
            let _ = me.update(cx, |view, cx| {
                view.data = data;
                view.copied = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn copy_text(&mut self, cx: &mut Context<Self>) {
        let text = plain_text(&self.data);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = true;
        cx.notify();
    }

    fn save_screenshot(&self) {
        spawn_mandara(&["msg", "screenshot", "window"], None);
    }

    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.key == "escape" {
            window.remove_window();
            return;
        }
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return;
        }
        match k.key_char.as_deref() {
            Some("c") => self.copy_text(cx),
            Some("r") => self.kick_sample(cx),
            Some("s") => self.save_screenshot(),
            _ => {}
        }
    }
}

/// One live figure counting up: from zero on its first paint, then from
/// wherever the last sample left it, so a refresh reads as the numbers
/// rolling instead of a jump.
fn counted(id: impl Into<gpui::ElementId>, value: Option<f32>, window: &mut Window, cx: &mut App) -> Option<f32> {
    let target = value?;
    Some(gpui_m3::motion::animate_from(id, COUNT_SPRING, [0.0], [target], window, cx)[0])
}

/// One palette dot's shape at clock `t`: the M3E loading transform, each dot
/// a step after its neighbour, so the row ripples instead of pulsing as one.
/// The cosine ease hands each shape straight to the next: constant motion,
/// with no dwell between steps.
fn dot_morph(index: usize, t: f32) -> gpui_m3::Morph {
    let step = t / DOT_MORPH_S + index as f32;
    let turn = step as usize;
    let progress = 0.5 - 0.5 * (std::f32::consts::PI * step.fract()).cos();
    let count = DOT_SEQUENCE.len();
    gpui_m3::Morph {
        from: DOT_SEQUENCE[turn % count],
        to: DOT_SEQUENCE[(turn + 1) % count],
        t: progress,
        // A quarter turn per morph, as the loading indicator adds.
        rotation: (turn % 4) as f32 * std::f32::consts::FRAC_PI_2 + progress * std::f32::consts::FRAC_PI_2,
        toward: None,
    }
}

/// One giant numeral column: shape badge, mono label, black figure,
/// pastel tick and a mono supporting line. A missing figure is an
/// em dash in the dim ink — the layout never jumps.
fn numeral_col(
    icon_name: &'static str,
    fit: BadgeFit,
    turn: u32,
    label: &'static str,
    value: Option<String>,
    sub: String,
    palette: &MandaraPalette,
    numeral_px: f32,
    mono: &gpui::SharedString,
    display: &gpui::SharedString,
) -> Div {
    let (big, big_ink) = match &value {
        Some(v) => (v.clone(), palette.on_surface),
        None => ("—".to_string(), palette.on_surface_variant),
    };
    div()
        .w(px(NUMERAL_MIN_W_PX))
        .flex_1()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(crate::kit::tokens::SM))
                .child(shape_badge(icon_name, TILE_BADGE_PX, fit, turn, palette))
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(EYEBROW_PX))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(t(label).to_uppercase()),
                ),
        )
        .child(
            div()
                .mt(px(crate::kit::tokens::SM))
                .font_family(display.clone())
                .text_size(px(numeral_px))
                .line_height(px(numeral_px * DISPLAY_LEADING))
                .font_weight(FontWeight::BLACK)
                .font_features(tabular_nums())
                .text_color(big_ink.hsla())
                .child(big),
        )
        .child(
            div()
                .mt(px(crate::kit::tokens::SM))
                .flex()
                .items_center()
                .gap(px(crate::kit::tokens::SM))
                .child(div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).rounded_full().bg(pastel(palette, turn).hsla()).flex_none())
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(EYEBROW_PX))
                        .text_color(palette.on_surface_variant.hsla())
                        .truncate()
                        .child(sub),
                ),
        )
}

impl Render for FetchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = mandara_core::frame_palette(window, cx);
        let f = fonts(cx);
        let vp = window.viewport_size();
        let width = f32::from(vp.width);
        let wide = width >= WIDE_W_PX;
        let client_controls = client_controls(window.window_decorations(), running_compositor());
        let id = self.data.identity.as_ref();
        let scale_pct = (window.scale_factor() * 100.0).round() as i64;

        let header = div()
            .flex()
            .items_center()
            .child(
                div()
                    .id("fetch-drag")
                    .flex()
                    .items_center()
                    .gap(px(crate::kit::tokens::MD))
                    .when(client_controls, |el| {
                        el.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|_, e: &MouseDownEvent, window, _| {
                                if e.click_count >= DOUBLE_CLICK {
                                    window.zoom_window();
                                } else {
                                    begin_move(window);
                                }
                            }),
                        )
                    })
                    .child(shape_badge("terminal", HEADER_BADGE_PX, BADGE_APP, TURN_CPU, &p))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_family(f.mono.clone())
                                    .text_size(px(EYEBROW_PX))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.on_surface_variant.hsla())
                                    .child(t("System fetch").to_uppercase()),
                            )
                            .child(
                                div()
                                    .text_size(px(ROW_VALUE_PX))
                                    .text_color(p.on_surface_variant.hsla())
                                    .child(match id {
                                        Some(id) if !id.os.is_empty() => id.os.clone(),
                                        _ => t("Fetch").to_string(),
                                    }),
                            ),
                    ),
            )
            .child(div().flex_1())
            // The header's one button is Close; refreshing is the `R`
            // key (and the window re-reads on its own cadence anyway).
            .child(icon_button("fetch-close", "close", HEADER_BUTTON_PX, p.on_surface_variant, Some(p.surface_container_high), move |window, _| {
                window.remove_window();
            }));

        let hostname = div().flex().items_end();
        let hostname = match id {
            Some(id) => {
                let size = px(hostname_px(width, &format!("{}@{}", id.user, id.host)));
                if id.user.is_empty() && id.host.is_empty() {
                    hostname.child(
                        div()
                            .font_family(UNBOUNDED)
                            .text_size(size)
                            .line_height(px(f32::from(size) * DISPLAY_LEADING))
                            .font_weight(FontWeight::BLACK)
                            .text_color(p.on_surface_variant.hsla())
                            .child("—"),
                    )
                } else {
                    // One styled text: the login in the surface ink, the
                    // `@host` after it italic in the accent (the mixed-
                    // weight poster word), sized to the window's width.
                    let full = match (id.user.is_empty(), id.host.is_empty()) {
                        (false, false) => format!("{}@{}", id.user, id.host),
                        (false, true) => id.user.clone(),
                        (true, false) => id.host.clone(),
                        (true, true) => unreachable!("handled above"),
                    };
                    let host_at = if id.user.is_empty() { 0 } else { id.user.len() };
                    let style = gpui::HighlightStyle { color: Some(p.primary.hsla()), font_style: Some(FontStyle::Italic), ..Default::default() };
                    let highlights = if id.host.is_empty() { Vec::new() } else { vec![(host_at..full.len(), style)] };
                    hostname.child(
                        div()
                            .font_family(UNBOUNDED)
                            .text_size(size)
                            .line_height(px(f32::from(size) * DISPLAY_LEADING))
                            .font_weight(FontWeight::BLACK)
                            .text_color(p.on_surface.hsla())
                            .child(crate::bidi::styled_paragraph(full, highlights)),
                    )
                }
            }
            None => hostname.child(
                div()
                    .font_family(UNBOUNDED)
                    .text_size(px(hostname_px(width, "Fetch")))
                    .line_height(px(hostname_px(width, "Fetch") * DISPLAY_LEADING))
                    .font_weight(FontWeight::BLACK)
                    .text_color(p.on_surface_variant.hsla())
                    .child(t("Fetch")),
            ),
        };

        let subline_left = match id {
            Some(id) => {
                let mut parts: Vec<String> = Vec::new();
                if !id.os.is_empty() {
                    parts.push(id.os.to_uppercase());
                }
                if !id.desktop.is_empty() {
                    parts.push(id.desktop.to_uppercase());
                }
                if !id.kernel.is_empty() {
                    parts.push(format!("{} {}", t("Kernel").to_uppercase(), id.kernel));
                }
                parts.join(" · ")
            }
            None => String::new(),
        };
        let subline = div()
            .flex()
            .flex_wrap()
            .gap(px(crate::kit::tokens::MD))
            .items_center()
            .child(
                div()
                    .font_family(f.mono.clone())
                    .text_size(px(EYEBROW_PX))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.on_surface_variant.hsla())
                    .truncate()
                    .child(subline_left),
            )
            .child(div().flex_1())
            .when(id.is_some(), |el| {
                el.child(
                    div()
                        .font_family(f.mono.clone())
                        .text_size(px(EYEBROW_PX))
                        .font_weight(FontWeight::BOLD)
                        .font_features(tabular_nums())
                        .text_color(p.on_surface.hsla())
                        .child(format!("{} {}", t("Uptime"), uptime_clock(id.map(|i| i.uptime_s).unwrap_or(0)))),
                )
            });

        let numeral_px = if wide { NUMERAL_PX } else { NUMERAL_COMPACT_PX };
        let cpu_sub = id.map(|i| i.cpu.clone()).unwrap_or_default();
        let gpu_sub = id.map(|i| i.gpu.clone()).unwrap_or_default();
        let mem_sub = format!("{} / {}", format_bytes(self.data.mem_used), format_bytes(self.data.mem_total));
        let (cpu, mem, gpu) = (
            counted("fetch-count-cpu", self.data.cpu, window, cx),
            counted("fetch-count-memory", self.data.mem, window, cx),
            counted("fetch-count-gpu", self.data.gpu, window, cx),
        );
        let percent = |v: Option<f32>| v.map(|v| percent_text(v).to_string());
        let numerals = div()
            .flex()
            .flex_wrap()
            .gap(px(SECTION_GAP_PX))
            .child(numeral_col("cpu", BADGE_CPU, TURN_CPU, "CPU", percent(cpu), cpu_sub, &p, numeral_px, &f.mono, &f.display))
            .child(numeral_col("memory", BADGE_MEMORY, TURN_MEMORY, "Memory", percent(mem), mem_sub, &p, numeral_px, &f.mono, &f.display))
            .child(numeral_col("monitor", BADGE_GPU, TURN_GPU, "GPU", percent(gpu), gpu_sub, &p, numeral_px, &f.mono, &f.display));

        let strip = strip_section(&p, &self.data, &f.mono, window, cx);

        let rows = rows_section(&p, id, scale_pct, &self.data, &f.mono, window, cx);

        let footer = div()
            .flex()
            .flex_wrap()
            .items_end()
            .gap(px(crate::kit::tokens::MD))
            .child(
                div()
                    .font_family(f.mono.clone())
                    .text_size(px(ROW_LABEL_PX))
                    .text_color(p.on_surface_variant.hsla())
                    .child(t("C copy · R refresh · S save screenshot")),
            )
            .child(div().flex_1())
            .child(action_button(
                "fetch-copy",
                if self.copied { t("Copied") } else { t("Copy text") },
                if self.copied { "check" } else { "copy" },
                p.surface_container_high,
                p.on_surface,
                cx.listener(|this, _, _, cx| this.copy_text(cx)),
            ))
            .child(action_button(
                "fetch-save",
                t("Take screenshot"),
                "camera",
                p.primary,
                p.on_primary,
                cx.listener(|this, _, _, _| this.save_screenshot()),
            ));

        // Every section keeps its natural height: the poster is a stack
        // of fixed type, and shrinking a section clips its numerals
        // mid-glyph instead of reflowing anything.
        let mut content = div().flex().flex_col().gap(px(SECTION_GAP_PX)).size_full();
        content = content.child(header.flex_none()).child(hostname.flex_none()).child(subline.flex_none()).child(numerals.flex_none());
        if let Some(strip) = strip {
            content = content.child(strip.flex_none());
        }
        content = content.child(rows.flex_none()).child(footer.flex_none());

        div()
            .id("fetch-root")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e, window, cx| this.on_key(e, window, cx)))
            .size_full()
            .overflow_hidden()
            .bg(p.surface_base.hsla())
            .font_family(f.ui.clone())
            .text_color(p.on_surface.hsla())
            .child(content.p(px(PAD_PX)))
            .into_any_element()
    }
}

/// The full-bleed primary strip: the giant temperature, its statement
/// pill, a cropped sunny shape, and the battery block. Absent when
/// neither figure exists (a desktop without sensors shows no strip).
fn strip_section(p: &MandaraPalette, data: &FetchData, mono: &gpui::SharedString, window: &mut Window, cx: &mut App) -> Option<Div> {
    if data.temp_c.is_none() && data.battery.is_none() {
        return None;
    }
    let temp = counted("fetch-count-temp", data.temp_c, window, cx);
    let battery = counted("fetch-count-battery", data.battery.map(|b| b.percent as f32), window, cx);
    let on_tint = p.on_primary.with_alpha(0.75);
    let temp_block = div().flex().flex_col().child(
        div()
            .font_family(mono.clone())
            .text_size(px(ROW_LABEL_PX))
            .font_weight(FontWeight::BOLD)
            .text_color(on_tint.hsla())
            .child(t("Temperature").to_uppercase()),
    );
    let temp_block = match temp {
        Some(temp) => temp_block.child(
            div()
                .flex()
                .items_baseline()
                .gap(px(crate::kit::tokens::LG))
                .child(
                    div()
                        .font_family(UNBOUNDED)
                        .text_size(px(STRIP_TEMP_PX))
                        .line_height(px(STRIP_TEMP_PX * STRIP_LEADING))
                        .font_weight(FontWeight::BLACK)
                        .font_features(tabular_nums())
                        .text_color(p.on_primary.hsla())
                        .child(format!("{}°", temp.round() as i64)),
                )
                .child(statement_pill(p, data.gpu_temp_c)),
        ),
        None => temp_block.child(
            div()
                .font_family(UNBOUNDED)
                .text_size(px(STRIP_TEMP_PX))
                .line_height(px(STRIP_TEMP_PX * STRIP_LEADING))
                .font_weight(FontWeight::BLACK)
                .text_color(on_tint.hsla())
                .child("—"),
        ),
    };

    let batt_block = match data.battery {
        Some(b) => div()
            .flex()
            .flex_col()
            .ml(px(SECTION_GAP_PX))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(crate::kit::tokens::SM))
                    .child(shape_badge("battery", TILE_BADGE_PX, BADGE_BATTERY, TURN_BATTERY, p))
                    .child(
                        div()
                            .font_family(mono.clone())
                            .text_size(px(ROW_LABEL_PX))
                            .font_weight(FontWeight::BOLD)
                            .text_color(on_tint.hsla())
                            .child(t("Battery").to_uppercase()),
                    ),
            )
            .child(
                div()
                    .font_family(UNBOUNDED)
                    .text_size(px(STRIP_BATT_PX))
                    .line_height(px(STRIP_BATT_PX * STRIP_LEADING))
                    .font_weight(FontWeight::BLACK)
                    .font_features(tabular_nums())
                    .text_color(p.on_primary.hsla())
                    .child(format!("{}%", battery.unwrap_or(b.percent as f32).round() as i64)),
            )
            .child(
                div()
                    .font_family(mono.clone())
                    .text_size(px(ROW_LABEL_PX))
                    .font_weight(FontWeight::BOLD)
                    .text_color(on_tint.hsla())
                    .child(battery_state_label(b.state).to_uppercase()),
            )
            .into_any_element(),
        None => div().into_any_element(),
    };

    Some(
        div()
            .relative()
            .overflow_hidden()
            .rounded(px(STRIP_RADIUS_PX))
            .bg(p.primary.hsla())
            .child(
                div()
                    .absolute()
                    .right(px(-STRIP_SUNNY_BLEED_PX))
                    .top(px(-STRIP_SUNNY_BLEED_PX))
                    .child(
                        gpui_m3::Shape::new(gpui_m3::ShapeName::Sunny)
                            .size(px(STRIP_SUNNY_PX))
                            .color(p.on_primary.with_alpha(STRIP_SUNNY_ALPHA).hsla()),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .p(px(STRIP_PAD_PX))
                    .gap(px(SECTION_GAP_PX))
                    .child(temp_block)
                    .child(div().flex_1())
                    .child(batt_block),
            ),
    )
}

/// The statement pill beside the temperature numeral (the weather
/// card's white pill): dark on the light primary, light on the dark.
fn statement_pill(p: &MandaraPalette, gpu_temp: Option<f32>) -> Div {
    let text = match gpu_temp {
        Some(temp) => tf("CPU hottest core · GPU junction {temp}°", &[("temp", &(temp.round() as i64))]),
        None => t("CPU hottest core").to_string(),
    };
    div()
        .rounded_full()
        .bg(p.on_primary.hsla())
        .px(px(crate::kit::tokens::LG))
        .py(px(crate::kit::tokens::SM))
        .child(
            div()
                .text_size(px(ROW_VALUE_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.primary.hsla())
                .child(text),
        )
}

/// Identity cells (label over value, two columns) beside the theme
/// block: the palette's name as the word, its eight colours as dots.
fn rows_section(p: &MandaraPalette, id: Option<&Identity>, scale_pct: i64, data: &FetchData, mono: &gpui::SharedString, window: &mut Window, cx: &mut App) -> Div {
    let cell = |label: &'static str, value: String| {
        div()
            .w(px(ROW_CELL_W_PX))
            .flex_none()
            .flex()
            .flex_col()
            .child(
                div()
                    .font_family(mono.clone())
                    .text_size(px(ROW_LABEL_PX))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.on_surface_variant.hsla())
                    .child(t(label).to_uppercase()),
            )
            .child(
                div()
                    .text_size(px(ROW_VALUE_PX))
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(tabular_nums())
                    .text_color(p.on_surface.hsla())
                    .truncate()
                    .child(if value.is_empty() { "—".to_string() } else { value }),
            )
    };
    let dash = String::new();
    let (kernel, desktop, shell, screen, disk) = match id {
        Some(id) => (
            id.kernel.clone(),
            id.desktop.clone(),
            id.shell.clone(),
            if id.screen.is_empty() {
                dash.clone()
            } else {
                format!("{} · {scale_pct}%", id.screen)
            },
            match data.disk {
                Some((used, total)) => format!("{} / {}", format_bytes(used), format_bytes(total)),
                None => dash.clone(),
            },
        ),
        None => (dash.clone(), dash.clone(), dash.clone(), dash.clone(), dash.clone()),
    };
    // The identity grid: two fixed columns of three label-over-value
    // cells, as in the poster mock — never one squeezed row.
    let cells_left = div()
        .flex()
        .flex_col()
        .gap(px(ROW_GAP_PX))
        .flex_none()
        .child(cell("Kernel", kernel))
        .child(cell("Compositor", desktop))
        .child(cell("Shell", shell));
    let cells_right = div()
        .flex()
        .flex_col()
        .gap(px(ROW_GAP_PX))
        .flex_none()
        .child(cell("Version", mandara_services::self_update::running_version().to_string()))
        .child(cell("Display", screen))
        .child(cell("Storage", disk));

    let dots: Vec<Color> = vec![
        p.primary,
        p.secondary,
        p.tertiary,
        p.surface_container_high,
        p.on_surface,
        p.urgent_coral,
        p.success_emerald,
        p.warning_amber,
    ];
    let clock = gpui_m3::motion::continuous_at(DOT_FPS, window, cx);
    let dot_row = dots.into_iter().enumerate().fold(
        div().flex().items_center().gap(px(DOT_GAP_PX)),
        |row, (i, c)| {
            let morph = dot_morph(i, clock);
            row.child(
                div().relative().size(px(DOT_PX)).flex_none().child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| morph.paint(bounds, c.hsla(), window),
                    )
                    .absolute()
                    .inset_0(),
                ),
            )
        },
    );
    let theme_word = if p.name.is_empty() { t("Theme").to_string() } else { p.name.to_string().to_uppercase() };
    let theme = div()
        .w(px(THEME_W_PX))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(crate::kit::tokens::SM))
        .child(
            div()
                .font_family(mono.clone())
                .text_size(px(ROW_LABEL_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(p.on_surface_variant.hsla())
                .child(format!("{} · {}", t("Theme"), t("Wallpaper palette")).to_uppercase()),
        )
        .child(
            div()
                .font_family(UNBOUNDED)
                .text_size(px(theme_word_px(&theme_word)))
                .line_height(px(theme_word_px(&theme_word) * DISPLAY_LEADING))
                .font_weight(FontWeight::BLACK)
                .text_color(p.primary.with_alpha(0.55).hsla())
                .truncate()
                .child(theme_word),
        )
        .child(dot_row)
        .child(
            div()
                .font_family(mono.clone())
                .text_size(px(ROW_LABEL_PX))
                .text_color(p.on_surface_variant.hsla())
                .child(if p.is_dark { t("Dark mode") } else { t("Light mode") }),
        );

    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(px(SECTION_GAP_PX))
        .child(cells_left)
        .child(cells_right)
        .child(div().flex_1())
        .child(theme)
}

/// An oversized footer pill action.
fn action_button<F>(
    id: &'static str,
    label: impl Into<gpui::SharedString>,
    icon_name: &'static str,
    fill: Color,
    ink: Color,
    on_click: F,
) -> impl IntoElement
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let label: gpui::SharedString = label.into();
    div()
        .id(id)
        .h(px(BUTTON_H_PX))
        .px(px(BUTTON_PAD_X_PX))
        .rounded_full()
        .bg(fill.hsla())
        .flex()
        .items_center()
        .gap(px(BUTTON_GAP_PX))
        .cursor_pointer()
        .child(icon(icon_name, BUTTON_ICON_PX, ink))
        .child(
            div()
                .text_size(px(BUTTON_TEXT_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink.hsla())
                .child(label),
        )
        .on_click(on_click)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uptime_clock_is_total_hours() {
        assert_eq!(uptime_clock(0), "00:00:00");
        assert_eq!(uptime_clock(65), "00:01:05");
        assert_eq!(uptime_clock(23_214), "06:26:54");
        assert_eq!(uptime_clock(3 * 3600 + 12 * 60), "03:12:00");
        assert_eq!(uptime_clock(90_061), "25:01:01");
    }

    #[test]
    fn palette_shapes_ripple_through_the_loading_sequence() {
        assert_eq!(dot_morph(0, 0.0).from, DOT_SEQUENCE[0]);
        assert_eq!(dot_morph(1, 0.0).from, DOT_SEQUENCE[1], "neighbours are a step apart");
        let start = dot_morph(0, 0.05).t;
        let mid = dot_morph(0, DOT_MORPH_S * 0.6).t;
        assert!(start < mid, "the morph advances with the clock: {start} → {mid}");
        assert!(mid < 1.0, "the morph stays inside its step: {mid}");
        assert_eq!(dot_morph(0, DOT_MORPH_S).rotation, std::f32::consts::FRAC_PI_2, "each step adds a quarter turn");
    }

    #[test]
    fn hostname_fits_its_window() {
        let short = hostname_px(WIDE_W_PX, "a@b");
        assert_eq!(short, HOSTNAME_WIDE_PX);
        let long = hostname_px(WIDE_W_PX, &"a".repeat(40));
        assert!(long < HOSTNAME_WIDE_PX);
        assert!(long >= HOSTNAME_MIN_PX);
        let compact = hostname_px(COMPACT_W_PX - 1.0, "a@b");
        assert_eq!(compact, HOSTNAME_COMPACT_PX);
    }

    #[test]
    fn plain_text_names_the_machine_and_omits_missing_figures() {
        let data = FetchData {
            identity: Some(Identity {
                user: "demo".into(),
                host: "mandara-demo".into(),
                os: "Arch Linux".into(),
                kernel: "6.12.4".into(),
                desktop: "MangoWM".into(),
                cpu: "Demo Processor".into(),
                gpu: "Demo GPU".into(),
                shell: "fish".into(),
                screen: "2560×1440".into(),
                uptime_s: 3 * 3600 + 12 * 60,
            }),
            cpu: Some(0.23),
            mem_used: 6_100_000_000,
            mem_total: 16_000_000_000,
            ..FetchData::default()
        };
        let text = plain_text(&data);
        assert!(text.starts_with("demo@mandara-demo"), "{text}");
        assert!(text.contains("Kernel:"), "{text}");
        assert!(text.contains("23%"), "{text}");
        assert!(!text.contains("Temperature"), "{text}");
    }
}
