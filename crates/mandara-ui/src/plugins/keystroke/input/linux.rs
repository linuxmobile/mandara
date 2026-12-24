//! The evdev keyboard listener behind the keystroke visualizer: it reads the
//! session's keyboards without grabbing them, translates key codes with the
//! keymap the compositor itself sends on `wl_keyboard`, and sends the shell
//! one event per press and release.
//!
//! The keymap comes from the compositor, not from Mandara's config: an empty
//! layout list there means "keep your compositor's layout", so recompiling
//! names from the config would silently fall back to US for every layout the
//! user set in their compositor config. The compositor's dump is the same
//! text GPUI parses for its own windows (bubble chat included), so any
//! layout, variant and option it compiled is what the caps show. The config
//! names are only the fallback when no compositor keymap arrives.
//!
//! Reading `/dev/input/event*` needs the `input` group (or root); without it
//! the listener reports zero keyboards and the overlay stays empty.

use std::io::{Read as _, Seek as _, SeekFrom};
use std::os::fd::{AsRawFd as _, BorrowedFd, OwnedFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use evdev::{Device, EventType, Key};
use rustix::event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_keyboard, wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use xkbcommon::xkb;

use mandara_i18n::t;

use super::Layout;
use crate::plugins::keystroke::keys::{Input, KeyCode, KeyIcon, Modifier, Press, Release, modifier_of, named_label};

/// xkb keycodes are evdev codes + 8 (X11 legacy offset).
const EVDEV_XKB_OFFSET: u32 = 8;
/// A key press (`1`), a release (`0`) or an auto-repeat (`2`).
const RELEASE: i32 = 0;
const REPEAT: i32 = 2;
/// How long the listener waits for the compositor's first keymap before
/// translating with the config fallback: a press translated earlier would
/// name the key with the wrong layout, and evdev events queue in the kernel
/// meanwhile, so waiting costs nothing.
const FIRST_KEYMAP_WAIT: Duration = Duration::from_secs(1);
/// The keymap capture thread's poll slice, so dropping the listener stops it
/// promptly instead of leaving it blocked on the Wayland socket.
const CAPTURE_POLL: Duration = Duration::from_millis(100);

/// A running listener; dropping it stops the threads.
pub struct Listener {
    wake: Option<Arc<OwnedFd>>,
    stop_capture: Option<Arc<AtomicBool>>,
}

impl Listener {
    pub fn stop(&mut self) {
        if let Some(stop) = self.stop_capture.take() {
            stop.store(true, Ordering::Release);
        }
        if let Some(wake) = self.wake.take() {
            let one = 1u64.to_ne_bytes();
            let _ = rustix::io::write(&*wake, &one);
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Starts reading the keyboards, sending events into `events`.
pub fn spawn(events: async_channel::Sender<Input>, layout: Layout) -> Option<Listener> {
    let wake = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).map_err(|e| tracing::warn!("keystroke visualizer: no wake pipe: {e}")).ok()?;
    let wake = Arc::new(wake);
    let thread_wake = wake.clone();
    let live = Arc::new(LiveKeymap::default());
    let stop_capture = Arc::new(AtomicBool::new(false));
    let capture_live = live.clone();
    let capture_stop = stop_capture.clone();
    let _ = thread::Builder::new()
        .name("mandara-keystroke-keymap".into())
        .spawn(move || capture_keymap(capture_live, capture_stop));
    thread::Builder::new()
        .name("mandara-keystrokes".into())
        .spawn(move || run(events, layout, thread_wake, live))
        .map_err(|e| tracing::warn!("keystroke visualizer: no input thread: {e}"))
        .ok()?;
    Some(Listener { wake: Some(wake), stop_capture: Some(stop_capture) })
}

fn keyboards() -> Vec<(PathBuf, Device)> {
    evdev::enumerate()
        .filter(|(_, device)| device.supported_keys().is_some_and(|keys| keys.contains(Key::KEY_A) && keys.contains(Key::KEY_ENTER)))
        .collect()
}

/// The compositor's keymap as the capture thread receives it: the dump text
/// plus the layout group from any `modifiers` event, each versioned so the
/// evdev thread adopts a change exactly once.
#[derive(Default)]
struct LiveKeymap {
    inner: Mutex<LiveInner>,
    ready: Condvar,
}

#[derive(Default)]
struct LiveInner {
    text: Option<String>,
    text_version: u64,
    group: Option<u32>,
    group_version: u64,
}

impl LiveKeymap {
    fn set_text(&self, text: String) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.text.as_deref() == Some(text.as_str()) {
            return;
        }
        inner.text = Some(text);
        inner.text_version += 1;
        self.ready.notify_all();
    }

    fn set_group(&self, group: u32) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.group == Some(group) {
            return;
        }
        inner.group = Some(group);
        inner.group_version += 1;
    }

    /// `(text version, group, group version)` without copying the dump.
    fn snapshot(&self) -> (u64, Option<u32>, u64) {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        (inner.text_version, inner.group, inner.group_version)
    }

    fn text(&self) -> Option<String> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).text.clone()
    }

    /// Waits until the first compositor keymap lands (or the wait runs out).
    fn wait_first(&self, wait: Duration) {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let _ = self.ready.wait_timeout_while(inner, wait, |inner| inner.text.is_none());
    }
}

/// One `wl_seat` keyboard's keymap and group, forwarded to [`LiveKeymap`].
struct Capture {
    live: Arc<LiveKeymap>,
    seat: Option<wl_seat::WlSeat>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
}

/// Keeps `live` holding the keymap this seat's compositor actually compiled,
/// until `stop` is set (by the owning [`Listener`]).
fn capture_keymap(live: Arc<LiveKeymap>, stop: Arc<AtomicBool>) {
    let Ok(conn) = Connection::connect_to_env() else {
        tracing::warn!("keystroke visualizer: no Wayland connection for the compositor keymap, using the config layout");
        return;
    };
    let Ok((globals, mut queue)) = registry_queue_init::<Capture>(&conn) else {
        tracing::warn!("keystroke visualizer: no Wayland registry for the compositor keymap, using the config layout");
        return;
    };
    let qh = queue.handle();
    let seat = globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=7, ()).ok();
    let mut state = Capture { live, seat, keyboard: None };
    if queue.roundtrip(&mut state).is_err() {
        return;
    }
    while !stop.load(Ordering::Acquire) {
        if queue.dispatch_pending(&mut state).is_err() {
            return;
        }
        if conn.flush().is_err() {
            return;
        }
        let Some(guard) = queue.prepare_read() else { continue };
        let fd = guard.connection_fd();
        let mut fds = [PollFd::new(&fd, PollFlags::IN)];
        let timeout = Timespec { tv_sec: CAPTURE_POLL.as_secs() as i64, tv_nsec: i64::from(CAPTURE_POLL.subsec_nanos()) };
        match poll(&mut fds, Some(&timeout)) {
            Ok(n) if n > 0 => {
                if let Err(error) = guard.read()
                    && !matches!(error, wayland_client::backend::WaylandError::Io(ref e) if e.kind() == std::io::ErrorKind::WouldBlock)
                {
                    return;
                }
            }
            Ok(_) => drop(guard),
            Err(rustix::io::Errno::INTR) => drop(guard),
            Err(_) => return,
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Capture {
    fn event(state: &mut Self, registry: &wl_registry::WlRegistry, event: wl_registry::Event, _: &GlobalListContents, _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = event
            && interface == "wl_seat"
            && state.seat.is_none()
        {
            state.seat = Some(registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(7), qh, ()));
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Capture {
    fn event(state: &mut Self, seat: &wl_seat::WlSeat, event: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(caps) } = event {
            if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            } else if !caps.contains(wl_seat::Capability::Keyboard) {
                state.keyboard = None;
            }
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Capture {
    fn event(state: &mut Self, _: &wl_keyboard::WlKeyboard, event: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_keyboard::Event::Keymap { format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1), fd, size } => {
                // The fd arrives wherever the compositor left its offset
                // (the protocol expects a mapping, not a sequential read),
                // so rewind before reading the dump.
                let mut bytes = vec![0u8; size as usize];
                let mut file = std::fs::File::from(fd);
                match file.seek(SeekFrom::Start(0)).and_then(|_| file.read_exact(&mut bytes)) {
                    Ok(_) => {
                        // The dump is NUL-terminated text.
                        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                        bytes.truncate(end);
                        state.live.set_text(String::from_utf8_lossy(&bytes).into_owned());
                    }
                    Err(error) => tracing::warn!("keystroke visualizer: cannot read the compositor keymap ({error}), using the config layout"),
                }
            }
            wl_keyboard::Event::Modifiers { group, .. } => state.live.set_group(group),
            _ => {}
        }
    }
}

impl Dispatch<wayland_client::protocol::wl_callback::WlCallback, ()> for Capture {
    fn event(_: &mut Self, _: &wayland_client::protocol::wl_callback::WlCallback, _: wayland_client::protocol::wl_callback::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

fn run(events: async_channel::Sender<Input>, layout: Layout, wake: Arc<OwnedFd>, live: Arc<LiveKeymap>) {
    let mut session = Session::new(events, &layout, live.clone());
    live.wait_first(FIRST_KEYMAP_WAIT);
    session.refresh_live();
    let mut devices = keyboards();
    if session.sender.send_blocking(Input::Keyboards(devices.len())).is_err() {
        return;
    }
    loop {
        let mut fds: Vec<PollFd<'_>> = Vec::with_capacity(devices.len() + 1);
        fds.push(PollFd::new(wake.as_ref(), PollFlags::IN));
        for (_, device) in &devices {
            // SAFETY: the device outlives the poll below.
            let fd = unsafe { BorrowedFd::borrow_raw(device.as_raw_fd()) };
            fds.push(PollFd::from_borrowed_fd(fd, PollFlags::IN));
        }
        if poll(&mut fds, None).is_err() {
            return;
        }
        if fds[0].revents().intersects(PollFlags::IN | PollFlags::ERR | PollFlags::HUP) {
            return;
        }
        let mut dead = Vec::new();
        for (index, fd) in fds.iter().enumerate().skip(1) {
            let ready = fd.revents();
            if ready.intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL) {
                dead.push(index - 1);
                continue;
            }
            if !ready.intersects(PollFlags::IN) {
                continue;
            }
            if !session.read(&mut devices[index - 1].1) {
                dead.push(index - 1);
            }
        }
        for index in dead.into_iter().rev() {
            devices.swap_remove(index);
            if session.sender.send_blocking(Input::Keyboards(devices.len())).is_err() {
                return;
            }
        }
    }
}

/// The xkb state shared by every keyboard: modifiers, caps lock and the
/// typing character. It starts on the config-named keymap and adopts the
/// compositor's own keymap as soon as the capture thread delivers it (and
/// again whenever the compositor sends a new one).
struct Session {
    /// Kept alive beside the state, which xkbcommon borrows it from.
    keymap: Option<xkb::Keymap>,
    state: Option<xkb::State>,
    sender: async_channel::Sender<Input>,
    live: Arc<LiveKeymap>,
    /// The config names the fallback keymap was compiled from, and the name
    /// of the layout the compositor reports active, for the initial group.
    fallback: Layout,
    applied_text: u64,
    applied_group: u64,
}

impl Session {
    fn new(sender: async_channel::Sender<Input>, layout: &Layout, live: Arc<LiveKeymap>) -> Self {
        let keymap = compile_keymap(layout);
        let state = keymap.as_ref().map(|keymap| {
            let mut state = xkb::State::new(keymap);
            active_group(keymap, &layout.active, None).map(|group| state.update_mask(0, 0, 0, 0, 0, group));
            state
        });
        let mut session = Self { keymap, state, sender, live, fallback: layout.clone(), applied_text: 0, applied_group: 0 };
        session.refresh_live();
        session
    }

    /// Adopts the compositor's keymap (and layout group) when it changed,
    /// keeping the modifiers and group the evdev mirror has built up, so a
    /// held Shift or an active layout survives the swap.
    fn refresh_live(&mut self) {
        let (text_version, group, group_version) = self.live.snapshot();
        if text_version != self.applied_text {
            self.applied_text = text_version;
            if text_version > 0
                && let Some(text) = self.live.text()
                && let Some(keymap) = keymap_from_text(&text)
            {
                let preserved = self.state.as_ref().map(|state| {
                    (
                        state.serialize_mods(xkb::STATE_MODS_DEPRESSED),
                        state.serialize_mods(xkb::STATE_MODS_LATCHED),
                        state.serialize_mods(xkb::STATE_MODS_LOCKED),
                        state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE),
                    )
                });
                let mut state = xkb::State::new(&keymap);
                match preserved {
                    Some((depressed, latched, locked, group)) if group < keymap.num_layouts() => {
                        state.update_mask(depressed, latched, locked, 0, 0, group);
                    }
                    _ => {
                        active_group(&keymap, &self.fallback.active, group).map(|group| state.update_mask(0, 0, 0, 0, 0, group));
                    }
                }
                self.keymap = Some(keymap);
                self.state = Some(state);
                self.applied_group = group_version;
                return;
            }
            // An unusable dump keeps the fallback keymap; a later one retries.
        }
        if group_version != self.applied_group {
            self.applied_group = group_version;
            if let (Some(state), Some(group)) = (self.state.as_mut(), group.filter(|group| *group < self.keymap.as_ref().map_or(0, xkb::Keymap::num_layouts)))
                && state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE) != group
            {
                let depressed = state.serialize_mods(xkb::STATE_MODS_DEPRESSED);
                let latched = state.serialize_mods(xkb::STATE_MODS_LATCHED);
                let locked = state.serialize_mods(xkb::STATE_MODS_LOCKED);
                state.update_mask(depressed, latched, locked, 0, 0, group);
            }
        }
    }

    /// Reads every pending event of one device; `false` ends the device (or
    /// the whole listener when the shell is gone).
    fn read(&mut self, device: &mut Device) -> bool {
        let Ok(events) = device.fetch_events() else { return false };
        for event in events {
            if event.event_type() != EventType::KEY {
                continue;
            }
            let key = Key::new(event.code());
            match event.value() {
                RELEASE => self.release(key),
                value => self.press(key, value == REPEAT),
            }
        }
        !self.sender.is_closed()
    }

    fn press(&mut self, key: Key, repeat: bool) {
        self.refresh_live();
        let keycode = xkb::Keycode::new(u32::from(key.code()) + EVDEV_XKB_OFFSET);
        let modifier = self.modifier(key, keycode);
        if !repeat && let Some(state) = &mut self.state {
            state.update_key(keycode, xkb::KeyDirection::Down);
        }
        let text = self.state.as_ref().map(|state| state.key_get_utf8(keycode)).unwrap_or_default();
        let label = label(key, &text, self.state.as_ref(), keycode);
        // A keypad navigation key (`KP7` with NumLock off) types nothing and
        // its keysym name would read as text; it wears the navigation key's
        // icon and word instead. With NumLock on the same key types `7` and
        // neither applies, so the choice follows the effective keysym.
        let (label, icon) = match keypad_navigation(self.state.as_ref(), keycode, modifier) {
            Some((icon, name)) => (name.to_string(), Some(icon)),
            None => (label, None),
        };
        let press = Press { key: KeyCode(key.code()), label, text: typed_char(&text), icon, modifier, repeat };
        let _ = self.sender.try_send(Input::Press(press));
    }

    fn release(&mut self, key: Key) {
        self.refresh_live();
        let keycode = xkb::Keycode::new(u32::from(key.code()) + EVDEV_XKB_OFFSET);
        let modifier = self.modifier(key, keycode);
        if let Some(state) = &mut self.state {
            state.update_key(keycode, xkb::KeyDirection::Up);
        }
        let _ = self.sender.try_send(Input::Release(Release { key: KeyCode(key.code()), modifier }));
    }

    /// Right Alt is AltGr when the layout makes it a level-3 shift.
    fn modifier(&self, key: Key, keycode: xkb::Keycode) -> Option<Modifier> {
        if key == Key::KEY_RIGHTALT
            && self.state.as_ref().is_some_and(|state| state.key_get_one_sym(keycode).raw() == xkb::keysyms::KEY_ISO_Level3_Shift)
        {
            return Some(Modifier::AltGr);
        }
        modifier_of(KeyCode(key.code()))
    }
}

/// The starting group: the compositor's reported group when it sent one,
/// else the layout the compositor reports active under that name.
fn active_group(keymap: &xkb::Keymap, active: &str, group: Option<u32>) -> Option<xkb::LayoutIndex> {
    if let Some(group) = group.filter(|group| *group < keymap.num_layouts()) {
        return Some(group);
    }
    (0..keymap.num_layouts()).find(|index| keymap.layout_get_name(*index) == active)
}

/// Parses a compositor keymap dump (`wl_keyboard.keymap`, xkb text v1).
fn keymap_from_text(text: &str) -> Option<xkb::Keymap> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let keymap = xkb::Keymap::new_from_string(&context, text.to_string(), xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS);
    if keymap.is_none() {
        tracing::warn!("keystroke visualizer: the compositor keymap does not compile here, keeping the config layout");
    }
    keymap
}

fn compile_keymap(layout: &Layout) -> Option<xkb::Keymap> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let layouts = if layout.layouts.is_empty() { "us" } else { layout.layouts.as_str() };
    let keymap = xkb::Keymap::new_from_names(&context, "", "", layouts, &layout.variants, layout.options.clone(), xkb::KEYMAP_COMPILE_NO_FLAGS);
    if keymap.is_none() {
        tracing::warn!("keystroke visualizer: xkb layout {layouts:?} does not compile, using us");
        return xkb::Keymap::new_from_names(&context, "", "", "us", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS);
    }
    keymap
}

/// The cap's label: the modifier's word, a named key, the typed text, a
/// dead key's spacing accent, else the keysym's name.
fn label(key: Key, text: &str, state: Option<&xkb::State>, keycode: xkb::Keycode) -> String {
    let code = KeyCode(key.code());
    if let Some(modifier) = modifier_of(code) {
        return modifier.label().to_string();
    }
    if let Some(named) = named_label(code) {
        return named.to_string();
    }
    if !text.is_empty() && !text.chars().any(char::is_control) {
        return text.to_string();
    }
    let sym = state.map(|state| state.key_get_one_sym(keycode));
    // A dead key types nothing on its own: its cap shows the spacing accent
    // it stands for (`dead_acute` as ´), as GPUI's own windows show it.
    if let Some(accent) = sym.and_then(|sym| dead_key_label(sym.raw())) {
        return accent.to_string();
    }
    let name = state.map(|state| xkb::keysym_get_name(state.key_get_one_sym(keycode))).unwrap_or_default();
    let pretty = pretty_key_name(&name);
    if pretty.is_empty() { key_token(key).to_uppercase() } else { pretty }
}

/// The spacing character a dead keysym stands for, when one is shown.
fn dead_key_label(sym: u32) -> Option<&'static str> {
    Some(match sym {
        xkb::keysyms::KEY_dead_grave => "`",
        xkb::keysyms::KEY_dead_acute => "´",
        xkb::keysyms::KEY_dead_circumflex => "^",
        xkb::keysyms::KEY_dead_tilde => "~",
        xkb::keysyms::KEY_dead_macron => "¯",
        xkb::keysyms::KEY_dead_breve => "˘",
        xkb::keysyms::KEY_dead_abovedot => "˙",
        xkb::keysyms::KEY_dead_diaeresis => "¨",
        xkb::keysyms::KEY_dead_abovering => "˚",
        xkb::keysyms::KEY_dead_doubleacute => "˝",
        xkb::keysyms::KEY_dead_caron => "ˇ",
        xkb::keysyms::KEY_dead_cedilla => "¸",
        xkb::keysyms::KEY_dead_ogonek => "˛",
        xkb::keysyms::KEY_dead_iota => "ͅ",
        xkb::keysyms::KEY_dead_voiced_sound => "゙",
        xkb::keysyms::KEY_dead_semivoiced_sound => "゚",
        xkb::keysyms::KEY_dead_belowdot => "̣̣",
        xkb::keysyms::KEY_dead_hook => "̡",
        xkb::keysyms::KEY_dead_horn => "̛",
        xkb::keysyms::KEY_dead_abovecomma => "̓̓",
        xkb::keysyms::KEY_dead_abovereversedcomma => "ʽ",
        xkb::keysyms::KEY_dead_doublegrave => "̏",
        xkb::keysyms::KEY_dead_belowring => "˳",
        xkb::keysyms::KEY_dead_belowmacron => "̱",
        xkb::keysyms::KEY_dead_belowcircumflex => "ꞈ",
        xkb::keysyms::KEY_dead_belowtilde => "̰",
        xkb::keysyms::KEY_dead_belowbreve => "̮",
        xkb::keysyms::KEY_dead_belowdiaeresis => "̤",
        xkb::keysyms::KEY_dead_invertedbreve => "̯",
        xkb::keysyms::KEY_dead_belowcomma => "̦",
        _ => return None,
    })
}

/// The icon and word for a keypad navigation keysym (`KP_Home`, `KP_Prior`,
/// …), or `None` when the key is typing a character. `KP_Begin` (keypad `5`
/// with NumLock off) has no key-cap glyph, so it keeps its text label.
fn keypad_navigation(state: Option<&xkb::State>, keycode: xkb::Keycode, modifier: Option<Modifier>) -> Option<(KeyIcon, &'static str)> {
    if modifier.is_some() {
        return None;
    }
    let icon = match state?.key_get_one_sym(keycode).raw() {
        xkb::keysyms::KEY_KP_Home => (KeyIcon::Home, t("Home")),
        xkb::keysyms::KEY_KP_Up => (KeyIcon::Up, t("Up")),
        xkb::keysyms::KEY_KP_Prior => (KeyIcon::PageUp, t("Page Up")),
        xkb::keysyms::KEY_KP_Left => (KeyIcon::Left, t("Left")),
        xkb::keysyms::KEY_KP_Right => (KeyIcon::Right, t("Right")),
        xkb::keysyms::KEY_KP_End => (KeyIcon::End, t("End")),
        xkb::keysyms::KEY_KP_Down => (KeyIcon::Down, t("Down")),
        xkb::keysyms::KEY_KP_Next => (KeyIcon::PageDown, t("Page Down")),
        xkb::keysyms::KEY_KP_Insert => (KeyIcon::Insert, t("Insert")),
        xkb::keysyms::KEY_KP_Delete => (KeyIcon::Delete, t("Delete")),
        _ => return None,
    };
    Some(icon)
}

/// `XF86AudioPlay` reads as "Audio Play", never as a raw XF86 name.
fn pretty_key_name(name: &str) -> String {
    let name = match name.strip_prefix("XF86") {
        Some(rest) => rest.strip_prefix("Mon").unwrap_or(rest),
        None => name,
    };
    let mut out = String::with_capacity(name.len() + 4);
    for (index, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() && index > 0 && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push(ch);
    }
    out.trim().to_string()
}

/// The evdev name of a key, lower case, for a cap with no xkb name.
fn key_token(key: Key) -> String {
    format!("{key:?}").trim_start_matches("KEY_").to_ascii_lowercase()
}

/// The typed character, when the key produced exactly one printable one.
fn typed_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_control() => Some(c),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_printable_character_counts_as_text() {
        assert_eq!(typed_char("a"), Some('a'));
        assert_eq!(typed_char("A"), Some('A'));
        assert_eq!(typed_char("é"), Some('é'));
        assert_eq!(typed_char("ab"), None);
        assert_eq!(typed_char(""), None);
        assert_eq!(typed_char("\u{1}"), None);
    }

    #[test]
    fn modifiers_are_named_in_every_position() {
        for key in [Key::KEY_LEFTCTRL, Key::KEY_RIGHTCTRL, Key::KEY_LEFTSHIFT, Key::KEY_RIGHTALT, Key::KEY_LEFTMETA] {
            assert!(modifier_of(KeyCode(key.code())).is_some());
        }
        assert_eq!(modifier_of(KeyCode(Key::KEY_A.code())), None);
    }

    #[test]
    fn the_us_keymap_labels_letters_and_symbols() {
        let layout = Layout::default();
        let keymap = compile_keymap(&layout).expect("us compiles");
        let mut state = xkb::State::new(&keymap);
        let a = xkb::Keycode::new(u32::from(Key::KEY_A.code()) + EVDEV_XKB_OFFSET);
        assert_eq!(label(Key::KEY_A, &state.key_get_utf8(a), Some(&state), a), "a");
        state.update_key(xkb::Keycode::new(u32::from(Key::KEY_LEFTSHIFT.code()) + EVDEV_XKB_OFFSET), xkb::KeyDirection::Down);
        assert_eq!(label(Key::KEY_A, &state.key_get_utf8(a), Some(&state), a), "A");
        let two = xkb::Keycode::new(u32::from(Key::KEY_2.code()) + EVDEV_XKB_OFFSET);
        assert_eq!(label(Key::KEY_2, &state.key_get_utf8(two), Some(&state), two), "@");
        let space = xkb::Keycode::new(u32::from(Key::KEY_SPACE.code()) + EVDEV_XKB_OFFSET);
        assert_eq!(label(Key::KEY_SPACE, &state.key_get_utf8(space), Some(&state), space), "Space");
    }

    /// The text a compositor sends for `layout`, as a `wl_keyboard` dump.
    fn compositor_dump(layout: &str) -> String {
        let named = Layout { layouts: layout.into(), variants: String::new(), options: None, active: String::new() };
        compile_keymap(&named).expect("layout compiles").get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1)
    }

    #[test]
    fn a_compositor_dump_labels_shift_question_on_latam() {
        // The reported case: Latam puts "?" on Shift+AE11 (evdev KEY_MINUS),
        // where US puts "_". Nothing about Latam is special-cased; the dump
        // the compositor compiled is simply parsed as-is.
        let keymap = keymap_from_text(&compositor_dump("latam")).expect("dump parses");
        let mut state = xkb::State::new(&keymap);
        let minus = xkb::Keycode::new(u32::from(Key::KEY_MINUS.code()) + EVDEV_XKB_OFFSET);
        assert_eq!(label(Key::KEY_MINUS, &state.key_get_utf8(minus), Some(&state), minus), "'");
        state.update_key(xkb::Keycode::new(u32::from(Key::KEY_LEFTSHIFT.code()) + EVDEV_XKB_OFFSET), xkb::KeyDirection::Down);
        assert_eq!(label(Key::KEY_MINUS, &state.key_get_utf8(minus), Some(&state), minus), "?");
    }

    #[test]
    fn the_session_adopts_the_compositor_keymap_over_the_config() {
        // The config names no layout (the user's compositor owns it), so the
        // fallback is US; the compositor's Latam dump must win.
        let live = Arc::new(LiveKeymap::default());
        live.set_text(compositor_dump("latam"));
        let (sender, receiver) = async_channel::bounded(8);
        let mut session = Session::new(sender, &Layout::default(), live.clone());
        session.press(Key::KEY_LEFTSHIFT, false);
        session.press(Key::KEY_MINUS, false);
        let _ = receiver.try_recv();
        let typed = receiver.try_recv().expect("minus press is reported");
        match typed {
            Input::Press(press) => {
                assert_eq!(press.label, "?");
                assert_eq!(press.text, Some('?'));
            }
            other => panic!("expected a press, got {other:?}"),
        }
        // A new dump mid-press (here: back to US) renames the held combo's
        // key without losing the held Shift.
        live.set_text(compositor_dump("us"));
        session.press(Key::KEY_MINUS, false);
        match receiver.try_recv().expect("second minus press is reported") {
            Input::Press(press) => assert_eq!(press.label, "_"),
            other => panic!("expected a press, got {other:?}"),
        }
    }

    #[test]
    fn dead_keys_label_as_their_spacing_accent() {
        // Latam: AD11 is the dead acute key (US `[`) and AD12 types `+`
        // (US `]`). The dead key types nothing alone, so its cap shows the
        // accent it stands for rather than its keysym name.
        let keymap = keymap_from_text(&compositor_dump("latam")).expect("dump parses");
        let state = xkb::State::new(&keymap);
        let at = |key: Key| {
            let keycode = xkb::Keycode::new(u32::from(key.code()) + EVDEV_XKB_OFFSET);
            label(key, &state.key_get_utf8(keycode), Some(&state), keycode)
        };
        assert_eq!(at(Key::KEY_LEFTBRACE), "´");
        assert_eq!(at(Key::KEY_RIGHTBRACE), "+");
    }

    /// Guards the capture against the live compositor: the keymap fd arrives
    /// at EOF offset, so reading it without rewinding yields nothing.
    #[test]
    #[ignore = "needs a live Wayland compositor"]
    fn capture_receives_the_compositor_keymap() {
        let live = Arc::new(LiveKeymap::default());
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let thread_live = live.clone();
        let thread_stop = stop.clone();
        let handle = std::thread::spawn(move || capture_keymap(thread_live, thread_stop));
        live.wait_first(std::time::Duration::from_secs(3));
        stop.store(true, std::sync::atomic::Ordering::Release);
        let _ = handle.join();
        let text = live.text().expect("the compositor keymap arrives");
        assert!(keymap_from_text(&text).is_some(), "the captured dump parses");
    }

    #[test]
    fn keypad_seven_is_home_without_numlock_and_a_digit_with_it() {
        let live = Arc::new(LiveKeymap::default());
        live.set_text(compositor_dump("us"));
        let (sender, receiver) = async_channel::bounded(8);
        let mut session = Session::new(sender, &Layout::default(), live);
        session.press(Key::KEY_KP7, false);
        match receiver.try_recv().expect("keypad press is reported") {
            Input::Press(press) => {
                assert_eq!(press.label, "Home");
                assert_eq!(press.icon, Some(KeyIcon::Home));
                assert_eq!(press.text, None);
            }
            other => panic!("expected a press, got {other:?}"),
        }
        session.release(Key::KEY_KP7);
        let _ = receiver.try_recv();
        // NumLock on: the same physical key types 7 and wears no icon.
        session.press(Key::KEY_NUMLOCK, false);
        session.release(Key::KEY_NUMLOCK);
        let _ = receiver.try_recv();
        let _ = receiver.try_recv();
        session.press(Key::KEY_KP7, false);
        match receiver.try_recv().expect("keypad press is reported") {
            Input::Press(press) => {
                assert_eq!(press.label, "7");
                assert_eq!(press.icon, None);
                assert_eq!(press.text, Some('7'));
            }
            other => panic!("expected a press, got {other:?}"),
        }
    }

}
