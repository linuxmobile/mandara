//! Screen colour temperature over `wlr-gamma-control-unstable-v1`
//! (MangoWM, Hyprland, Sway and other wlroots compositors; Niri doesn't
//! implement it).
//!
//! One thread owns its own Wayland connection, binds every `wl_output`
//! (following hotplug), and eases the ramps toward the requested
//! [`GammaTarget`]. It sleeps in `poll(2)` between commands and only ticks
//! while a fade runs. Once the target is neutral again an identity ramp
//! is sent and the gamma controls are released, which restores the
//! compositor's original ramps (and frees them for other tools).
//! Reconfiguring an output (sleep, DPMS, a modeset) re-sends the ramp and
//! retries a control the compositor took away: both can vanish then
//! without the target changing. A refused control is retried with backoff
//! until the output accepts it again.

use std::io::{Seek as _, Write as _};
use std::os::fd::{AsFd as _, OwnedFd};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_output, wl_registry};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::gamma_control::v1::client::{zwlr_gamma_control_manager_v1 as manager, zwlr_gamma_control_v1 as control};

use crate::night_light::{GammaTarget, ease, fill_ramp};
use crate::runtime::Backoff;

/// Fade frame interval (≈ 30 fps is smooth for colour; ramps are cheap).
const FADE_FRAME: Duration = Duration::from_millis(33);
/// First delay before retrying a gamma control the compositor refused.
const RETRY_INITIAL: Duration = Duration::from_secs(1);
/// Longest delay between retries of a refused control.
const RETRY_MAX: Duration = Duration::from_secs(30);
/// `wl_output` version bound (v4 adds the connector name event).
const WL_OUTPUT_VERSION: u32 = 4;
/// Upper bound on a gamma table, entries per channel (guards a bogus size).
/// Intel i915 reports 262145 entries, so the bound stays well above real
/// hardware; a table is never shortened to fit it (the compositor rejects
/// a ramp of the wrong size).
const MAX_RAMP_SIZE: u32 = 1 << 20;

/// The table size to send for a size the compositor reported, or `None`
/// when it's implausible (that output is left alone).
fn ramp_size(size: u32) -> Option<u32> {
    (size > 0 && size <= MAX_RAMP_SIZE).then_some(size)
}

/// Whether the compositor can do night light.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GammaSupport {
    #[default]
    Unknown,
    Supported,
    /// No `zwlr_gamma_control_manager_v1` (Niri, GNOME, KDE).
    Unsupported,
    NoDisplay,
}

/// Live state of the gamma thread.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct GammaStatus {
    pub support: GammaSupport,
    /// Outputs currently tinted.
    pub outputs: Vec<String>,
    /// Outputs whose gamma another client holds (wlsunset, gammastep,
    /// hyprsunset…).
    pub busy: Vec<String>,
    /// The ramp shown now (mid-fade values included).
    pub current: Option<GammaTarget>,
    /// Why the thread stopped, when it did (the controller starts a new
    /// one on the next change).
    pub error: Option<String>,
}

/// Programs that hold the screens' gamma for their own night light; only
/// one client can, so any of these running blocks Mandara's.
pub const GAMMA_TOOLS: &[&str] = &["wlsunset", "gammastep", "hyprsunset", "redshift", "sunsetr", "wl-gammarelay", "wl-gammarelay-rs", "gammactl", "wluma"];

/// The [`GAMMA_TOOLS`] among process names (`/proc/<pid>/comm`), sorted
/// and once each.
pub fn gamma_tools_in(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut found: Vec<String> = names.into_iter().map(|n| n.trim().to_string()).filter(|n| GAMMA_TOOLS.contains(&n.as_str())).collect();
    found.sort();
    found.dedup();
    found
}

/// The [`GAMMA_TOOLS`] running now (your own processes are all that's
/// readable, which is where they run).
#[cfg(target_os = "freebsd")]
pub fn running_gamma_tools() -> Vec<String> {
    gamma_tools_in(crate::freebsd::procs::all().into_iter().map(|p| p.name))
}

#[cfg(not(target_os = "freebsd"))]
pub fn running_gamma_tools() -> Vec<String> {
    let names = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit())).filter_map(|e| std::fs::read_to_string(e.path().join("comm")).ok());
    gamma_tools_in(names)
}

enum Cmd {
    /// A target, its fade, and whether to re-send it even when it matches
    /// what shows now (see [`Gamma::refresh`]).
    Set(GammaTarget, Duration, bool),
    Quit,
}

/// Handle to the gamma thread; dropping it restores the screens.
pub struct Gamma {
    tx: mpsc::Sender<Cmd>,
    wake: Arc<OwnedFd>,
    status: Arc<Mutex<GammaStatus>>,
}

impl Gamma {
    /// Starts the thread (cheap: it sleeps until told to tint).
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel();
        let wake = Arc::new(rustix::event::eventfd(0, rustix::event::EventfdFlags::CLOEXEC | rustix::event::EventfdFlags::NONBLOCK).expect("eventfd"));
        let status = Arc::new(Mutex::new(GammaStatus::default()));
        let (w, s) = (wake.clone(), status.clone());
        let _ = std::thread::Builder::new().name("mandara-gamma".into()).spawn(move || {
            if let Err(err) = run(rx, w, s.clone()) {
                tracing::warn!("night light: {err:#}");
                let mut st = s.lock();
                st.error = Some(format!("{err:#}"));
                st.outputs.clear();
                if st.support == GammaSupport::Unknown {
                    st.support = GammaSupport::NoDisplay;
                }
            }
        });
        Self { tx, wake, status }
    }

    /// Eases every output to `target` over `fade` (zero = at once).
    pub fn set(&self, target: GammaTarget, fade: Duration) {
        let _ = self.tx.send(Cmd::Set(target, fade, false));
        self.poke();
    }

    /// Re-sends `target` at once, even when unchanged: after sleep the
    /// compositor may have dropped the ramp or the control unseen.
    pub fn refresh(&self, target: GammaTarget) {
        let _ = self.tx.send(Cmd::Set(target, Duration::ZERO, true));
        self.poke();
    }

    pub fn status(&self) -> GammaStatus {
        self.status.lock().clone()
    }

    fn poke(&self) {
        let _ = rustix::io::write(self.wake.as_fd(), &1u64.to_ne_bytes());
    }
}

impl Drop for Gamma {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Quit);
        self.poke();
    }
}

struct Output {
    global: u32,
    proxy: wl_output::WlOutput,
    name: String,
    control: Option<control::ZwlrGammaControlV1>,
    /// Entries per channel, once the compositor reported it.
    size: Option<u32>,
    /// Another client owns this output's gamma, or the compositor refused
    /// the control while the output was reconfiguring.
    busy: bool,
    /// A failure was already logged for this streak.
    failed_logged: bool,
    /// Send an identity ramp before releasing this output's control: its
    /// last ramp may outlive the control (sleep, a taken-away control, a
    /// dead thread), and destroying a control the compositor already
    /// dropped strips nothing.
    strip: bool,
}

struct State {
    outputs: Vec<Output>,
    manager: Option<manager::ZwlrGammaControlManagerV1>,
    /// Outputs whose ramp must be (re)sent.
    dirty: bool,
    /// When refused controls are tried again.
    retry_at: Option<Instant>,
    retry: Backoff,
}

impl State {
    fn add_output(&mut self, registry: &wl_registry::WlRegistry, global: u32, version: u32, qh: &QueueHandle<Self>) {
        let proxy: wl_output::WlOutput = registry.bind(global, version.min(WL_OUTPUT_VERSION), qh, global);
        // A re-added output (after sleep or hotplug) can carry a ramp the
        // compositor stored earlier; a neutral target must strip it.
        self.outputs.push(Output { global, proxy, name: format!("output-{global}"), control: None, size: None, busy: false, failed_logged: false, strip: true });
        self.dirty = true;
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(state: &mut Self, registry: &wl_registry::WlRegistry, event: wl_registry::Event, _: &GlobalListContents, _: &Connection, qh: &QueueHandle<Self>) {
        match event {
            wl_registry::Event::Global { name, interface, version } if interface == wl_output::WlOutput::interface().name => state.add_output(registry, name, version, qh),
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(i) = state.outputs.iter().position(|o| o.global == name) {
                    let o = state.outputs.remove(i);
                    if let Some(c) = o.control {
                        c.destroy();
                    }
                    if o.proxy.version() >= 3 {
                        o.proxy.release();
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for State {
    fn event(state: &mut Self, _: &wl_output::WlOutput, event: wl_output::Event, global: &u32, _: &Connection, _: &QueueHandle<Self>) {
        let Some(i) = state.outputs.iter().position(|o| o.global == *global) else { return };
        match event {
            wl_output::Event::Name { name } => state.outputs[i].name = name,
            // The output was (re)configured: sleep, DPMS and modesets land
            // here, and any of them can drop the ramp or the control
            // without the target changing. Re-send ours, and retry a
            // control the compositor took away (`failed` below) instead
            // of leaving the output busy until night light cycles.
            wl_output::Event::Done => {
                state.outputs[i].busy = false;
                state.outputs[i].failed_logged = false;
                state.outputs[i].strip = true;
                state.dirty = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<manager::ZwlrGammaControlManagerV1, ()> for State {
    fn event(_: &mut Self, _: &manager::ZwlrGammaControlManagerV1, _: manager::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<control::ZwlrGammaControlV1, u32> for State {
    fn event(state: &mut Self, proxy: &control::ZwlrGammaControlV1, event: control::Event, global: &u32, _: &Connection, _: &QueueHandle<Self>) {
        let Some(o) = state.outputs.iter_mut().find(|o| o.global == *global) else {
            proxy.destroy();
            return;
        };
        if o.control.as_ref().is_none_or(|c| c.id() != proxy.id()) {
            proxy.destroy();
            return;
        }
        match event {
            control::Event::GammaSize { size } => match ramp_size(size) {
                Some(size) => {
                    o.size = Some(size);
                    o.failed_logged = false;
                    state.retry.reset();
                    state.dirty = true;
                }
                None => {
                    tracing::warn!("night light: {}: implausible gamma size {size}, leaving it alone", o.name);
                    o.size = None;
                }
            },
            control::Event::Failed => {
                if !o.failed_logged {
                    tracing::warn!("night light: gamma of {} is held by another app (or the output is gone)", o.name);
                    o.failed_logged = true;
                }
                proxy.destroy();
                o.control = None;
                o.size = None;
                o.busy = true;
                o.strip = false;
                state.dirty = true;
                if state.retry_at.is_none() {
                    state.retry_at = Some(Instant::now() + state.retry.next_delay());
                }
            }
            _ => {}
        }
    }
}

struct Fade {
    from: GammaTarget,
    to: GammaTarget,
    start: Instant,
    duration: Duration,
}

impl Fade {
    fn value(&self, now: Instant) -> (GammaTarget, bool) {
        if self.duration.is_zero() {
            return (self.to, true);
        }
        let t = now.duration_since(self.start).as_secs_f32() / self.duration.as_secs_f32();
        if t >= 1.0 { (self.to, true) } else { (self.from.lerp(self.to, ease(t)), false) }
    }
}

/// Writes one ramp into a memfd and hands it to the compositor.
fn send_ramp(control: &control::ZwlrGammaControlV1, size: u32, target: GammaTarget, scratch: &mut Vec<u16>) -> std::io::Result<()> {
    fill_ramp(size as usize, target, scratch);
    let fd = rustix::fs::memfd_create("mandara-gamma", rustix::fs::MemfdFlags::CLOEXEC)?;
    let mut file = std::fs::File::from(fd);
    let bytes: Vec<u8> = scratch.iter().flat_map(|v| v.to_ne_bytes()).collect();
    file.write_all(&bytes)?;
    file.rewind()?;
    control.set_gamma(file.as_fd());
    Ok(())
}

fn run(rx: mpsc::Receiver<Cmd>, wake: Arc<OwnedFd>, status: Arc<Mutex<GammaStatus>>) -> anyhow::Result<()> {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();
    let manager: Option<manager::ZwlrGammaControlManagerV1> = globals.bind(&qh, 1..=1, ()).ok();
    let mut state = State { outputs: Vec::new(), manager, dirty: false, retry_at: None, retry: Backoff::new(RETRY_INITIAL, RETRY_MAX) };
    status.lock().support = if state.manager.is_some() { GammaSupport::Supported } else { GammaSupport::Unsupported };
    let outputs: Vec<_> = globals.contents().with_list(|l| l.iter().filter(|g| g.interface == wl_output::WlOutput::interface().name).map(|g| (g.name, g.version)).collect());
    for (global, version) in outputs {
        state.add_output(globals.registry(), global, version, &qh);
    }
    queue.roundtrip(&mut state)?;

    let mut current = GammaTarget::NEUTRAL;
    let mut fade: Option<Fade> = None;
    let mut scratch = Vec::new();
    loop {
        // Commands (the newest target wins; fades start from what shows now).
        let mut quit = false;
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                Cmd::Set(to, duration, force) => {
                    if force {
                        // Forget the cached hardware state (see
                        // `Gamma::refresh`): resend at once, retry taken
                        // controls, and strip a ramp we may have left.
                        fade = None;
                        current = to;
                        for o in &mut state.outputs {
                            o.busy = false;
                            o.failed_logged = false;
                            o.strip = to.is_neutral();
                        }
                        state.dirty = true;
                        state.retry_at = None;
                        state.retry.reset();
                    } else if to != current || fade.as_ref().is_some_and(|f| f.to != to) {
                        fade = Some(Fade { from: current, to, start: Instant::now(), duration });
                        // A new target gets a fresh attempt instead of
                        // waiting out the previous control's retry delay.
                        for o in &mut state.outputs {
                            o.busy = false;
                            if to.is_neutral() {
                                o.strip = true;
                            }
                        }
                        state.dirty = true;
                        state.retry_at = None;
                        state.retry.reset();
                    }
                }
                Cmd::Quit => quit = true,
            }
        }
        if quit {
            fade = Some(Fade { from: current, to: GammaTarget::NEUTRAL, start: Instant::now(), duration: Duration::ZERO });
            for o in &mut state.outputs {
                o.busy = false;
                o.strip = true;
            }
            state.dirty = true;
            state.retry_at = None;
        }
        if let Some(f) = &fade {
            let (value, done) = f.value(Instant::now());
            if value != current {
                current = value;
                state.dirty = true;
            }
            if done {
                fade = None;
            }
        }
        let now = Instant::now();
        if state.retry_at.is_some_and(|at| now >= at) {
            state.retry_at = None;
            let neutral = current.is_neutral();
            for o in &mut state.outputs {
                if o.busy {
                    o.busy = false;
                    if neutral {
                        o.strip = true;
                    }
                }
            }
            state.dirty = true;
        }
        if state.dirty {
            state.dirty = false;
            apply(&mut state, current, &qh, &mut scratch);
            let mut st = status.lock();
            st.outputs = state.outputs.iter().filter(|o| o.control.is_some()).map(|o| o.name.clone()).collect();
            st.busy = state.outputs.iter().filter(|o| o.busy).map(|o| o.name.clone()).collect();
            st.current = (!current.is_neutral()).then_some(current);
        }
        conn.flush()?;
        if quit {
            return Ok(());
        }
        queue.dispatch_pending(&mut state)?;
        let Some(guard) = queue.prepare_read() else { continue };
        let (wl_ready, _) = {
            let wl_fd = guard.connection_fd();
            let mut fds = [PollFd::new(&wl_fd, PollFlags::IN), PollFd::new(wake.as_ref(), PollFlags::IN)];
            let timeout = poll_timeout(fade.is_some(), state.retry_at, Instant::now()).map(|d| Timespec { tv_sec: d.as_secs() as i64, tv_nsec: i64::from(d.subsec_nanos()) });
            match poll(&mut fds, timeout.as_ref()) {
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(e) => return Err(e.into()),
            }
            (!fds[0].revents().is_empty(), !fds[1].revents().is_empty())
        };
        if wl_ready {
            match guard.read() {
                Ok(_) => {}
                Err(wayland_client::backend::WaylandError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
        } else {
            drop(guard);
        }
        let mut buf = [0u8; 8];
        let _ = rustix::io::read(wake.as_fd(), &mut buf);
        queue.dispatch_pending(&mut state)?;
    }
}

/// The `poll(2)` timeout for a running fade and/or a pending control retry.
fn poll_timeout(fade: bool, retry_at: Option<Instant>, now: Instant) -> Option<Duration> {
    let fade = fade.then_some(FADE_FRAME);
    let retry = retry_at.map(|at| at.saturating_duration_since(now));
    match (fade, retry) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// What one output needs from [`apply`] for the current target.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Step {
    Send,
    /// Bind a gamma control (its `gamma_size` reply will re-dirty us).
    Create,
    /// Send an identity ramp, then release the control: destroying it
    /// alone does not strip a ramp the compositor kept.
    Strip,
    /// A control exists but its size has not been reported yet; wait.
    WaitSize,
    /// Release the control as it is (no size to strip with).
    Release,
    /// Nothing to do (held by another client, or already released).
    Idle,
}

/// The [`Step`] for one output's state. `strip` outputs owe an identity
/// ramp before their control goes away (see [`Output::strip`]).
fn step(has_control: bool, size: Option<u32>, busy: bool, strip: bool, neutral: bool) -> Step {
    match (busy, neutral, has_control, size, strip) {
        (true, _, _, _, _) => Step::Idle,
        (false, false, false, _, _) => Step::Create,
        (false, false, true, Some(_), _) => Step::Send,
        (false, false, true, None, _) => Step::WaitSize,
        (false, true, true, Some(_), _) => Step::Strip,
        (false, true, true, None, true) => Step::WaitSize,
        (false, true, true, None, false) => Step::Release,
        (false, true, false, _, true) => Step::Create,
        (false, true, false, _, false) => Step::Idle,
    }
}

/// Sends `target` to every output: binds controls while tinted, and once
/// neutral sends an identity ramp before releasing them, so the screens
/// go untinted even when the compositor keeps the last ramp of a control
/// it took away (sleep) instead of restoring its own on release.
fn apply(state: &mut State, target: GammaTarget, qh: &QueueHandle<State>, scratch: &mut Vec<u16>) {
    let Some(manager) = state.manager.clone() else { return };
    let neutral = target.is_neutral();
    for o in &mut state.outputs {
        match step(o.control.is_some(), o.size, o.busy, o.strip, neutral) {
            Step::Send => {
                if let (Some(c), Some(size)) = (&o.control, o.size)
                    && let Err(err) = send_ramp(c, size, target, scratch)
                {
                    tracing::warn!("night light: {}: {err}", o.name);
                }
            }
            Step::Create => o.control = Some(manager.get_gamma_control(&o.proxy, qh, o.global)),
            Step::Strip => {
                if let (Some(c), Some(size)) = (&o.control, o.size)
                    && let Err(err) = send_ramp(c, size, GammaTarget::NEUTRAL, scratch)
                {
                    tracing::warn!("night light: {}: {err}", o.name);
                }
                if let Some(c) = o.control.take() {
                    c.destroy();
                }
                o.size = None;
                o.busy = false;
                o.failed_logged = false;
                o.strip = false;
            }
            Step::Release => {
                if let Some(c) = o.control.take() {
                    c.destroy();
                }
                o.size = None;
                o.busy = false;
                o.failed_logged = false;
                o.strip = false;
            }
            Step::WaitSize | Step::Idle => {}
        }
    }
}

/// Briefly checks whether the running compositor offers gamma control
/// (one roundtrip on a short-lived connection).
pub fn probe() -> GammaSupport {
    struct Probe;
    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Probe {
        fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
    }
    let Ok(conn) = Connection::connect_to_env() else { return GammaSupport::NoDisplay };
    let Ok((globals, _)) = registry_queue_init::<Probe>(&conn) else { return GammaSupport::NoDisplay };
    let found = globals.contents().with_list(|l| l.iter().any(|g| g.interface == manager::ZwlrGammaControlManagerV1::interface().name));
    if found { GammaSupport::Supported } else { GammaSupport::Unsupported }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #11: Intel i915 reports 262145 entries per channel; shortening
    /// the table made MangoWM reject every ramp.
    #[test]
    fn real_gamma_sizes_are_sent_whole() {
        assert_eq!(ramp_size(256), Some(256));
        assert_eq!(ramp_size(4096), Some(4096));
        assert_eq!(ramp_size(262_145), Some(262_145));
        assert_eq!(ramp_size(MAX_RAMP_SIZE + 1), None);
        assert_eq!(ramp_size(0), None);
    }

    /// The ramp outlives a taken control (`failed` → busy): neutral
    /// creates a fresh control and strips an identity ramp.
    #[test]
    fn neutral_strips_outputs_whose_control_was_taken() {
        // Healthy tinted output going neutral: identity ramp, then release.
        assert_eq!(step(true, Some(256), false, false, true), Step::Strip);
        // Control taken while tinted, then neutral: a fresh control must
        // be bound to strip with (the retry clears `busy`).
        assert_eq!(step(false, None, false, true, true), Step::Create);
        // Ours is still bound but its size is unreported and a strip is
        // owed: keep it until `gamma_size` arrives, then strip.
        assert_eq!(step(true, None, false, true, true), Step::WaitSize);
        // No size and nothing owed: release as-is.
        assert_eq!(step(true, None, false, false, true), Step::Release);
        // Already released: nothing to do.
        assert_eq!(step(false, None, false, false, true), Step::Idle);
        // A refused control waits for its retry, warm or neutral.
        assert_eq!(step(false, None, true, true, true), Step::Idle);
        assert_eq!(step(false, None, true, false, false), Step::Idle);
        // Warm: bind, send, wait, or leave a held output alone.
        assert_eq!(step(false, None, false, false, false), Step::Create);
        assert_eq!(step(true, Some(256), false, false, false), Step::Send);
        assert_eq!(step(true, None, false, false, false), Step::WaitSize);
        assert_eq!(step(false, None, true, false, false), Step::Idle);
    }

    /// Refused controls wake the poll loop at their retry deadline and
    /// never delay a fade frame.
    #[test]
    fn retry_deadline_wakes_poll() {
        let now = Instant::now();
        assert_eq!(poll_timeout(false, None, now), None);
        assert_eq!(poll_timeout(true, None, now), Some(FADE_FRAME));
        assert_eq!(poll_timeout(false, Some(now + RETRY_INITIAL), now), Some(RETRY_INITIAL));
        let soon = now + Duration::from_millis(5);
        assert_eq!(poll_timeout(true, Some(soon), now), Some(Duration::from_millis(5)));
        assert_eq!(poll_timeout(false, Some(now - RETRY_INITIAL), now), Some(Duration::ZERO));
    }

    #[test]
    fn finds_the_night_light_tools_that_block_gamma() {
        let names = ["kitty\n", "wlsunset\n", "mango\n", "gammastep\n", "wlsunset\n", "wlsunset-helper\n"].map(String::from);
        assert_eq!(gamma_tools_in(names), ["gammastep", "wlsunset"]);
        assert!(gamma_tools_in(Vec::new()).is_empty());
    }
}
