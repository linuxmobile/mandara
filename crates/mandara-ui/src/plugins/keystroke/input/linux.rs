//! The evdev keyboard listener behind the keystroke visualizer: it reads the
//! session's keyboards without grabbing them, translates key codes with the
//! session's xkb layout and sends the shell one event per press and release.
//!
//! Reading `/dev/input/event*` needs the `input` group (or root); without it
//! the listener reports zero keyboards and the overlay stays empty.

use std::os::fd::{AsRawFd as _, BorrowedFd, OwnedFd};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use evdev::{Device, EventType, Key};
use rustix::event::{EventfdFlags, PollFd, PollFlags, eventfd, poll};
use xkbcommon::xkb;

use super::Layout;
use crate::plugins::keystroke::keys::{Input, KeyCode, Modifier, Press, Release, modifier_of, named_label};

/// xkb keycodes are evdev codes + 8 (X11 legacy offset).
const EVDEV_XKB_OFFSET: u32 = 8;
/// A key press (`1`), a release (`0`) or an auto-repeat (`2`).
const RELEASE: i32 = 0;
const REPEAT: i32 = 2;

/// A running listener; dropping it stops the thread.
pub struct Listener {
    wake: Option<Arc<OwnedFd>>,
}

impl Listener {
    pub fn stop(&mut self) {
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
    thread::Builder::new()
        .name("mandara-keystrokes".into())
        .spawn(move || run(events, layout, thread_wake))
        .map_err(|e| tracing::warn!("keystroke visualizer: no input thread: {e}"))
        .ok()?;
    Some(Listener { wake: Some(wake) })
}

fn keyboards() -> Vec<(PathBuf, Device)> {
    evdev::enumerate()
        .filter(|(_, device)| device.supported_keys().is_some_and(|keys| keys.contains(Key::KEY_A) && keys.contains(Key::KEY_ENTER)))
        .collect()
}

fn run(events: async_channel::Sender<Input>, layout: Layout, wake: Arc<OwnedFd>) {
    let mut session = Session::new(events, &layout);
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
/// typing character.
struct Session {
    /// Kept alive beside the state, which xkbcommon borrows it from.
    _keymap: Option<xkb::Keymap>,
    state: Option<xkb::State>,
    sender: async_channel::Sender<Input>,
}

impl Session {
    fn new(sender: async_channel::Sender<Input>, layout: &Layout) -> Self {
        let keymap = compile_keymap(layout);
        let state = keymap.as_ref().map(|keymap| {
            let mut state = xkb::State::new(keymap);
            if let Some(group) = (0..keymap.num_layouts()).find(|index| keymap.layout_get_name(*index) == layout.active.as_str()) {
                state.update_mask(0, 0, 0, 0, 0, group);
            }
            state
        });
        Self { _keymap: keymap, state, sender }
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
        let keycode = xkb::Keycode::new(u32::from(key.code()) + EVDEV_XKB_OFFSET);
        let modifier = self.modifier(key, keycode);
        if !repeat && let Some(state) = &mut self.state {
            state.update_key(keycode, xkb::KeyDirection::Down);
        }
        let text = self.state.as_ref().map(|state| state.key_get_utf8(keycode)).unwrap_or_default();
        let label = label(key, &text, self.state.as_ref(), keycode);
        let press = Press { key: KeyCode(key.code()), label, text: typed_char(&text), modifier, repeat };
        let _ = self.sender.try_send(Input::Press(press));
    }

    fn release(&mut self, key: Key) {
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

/// The cap's label: the modifier's word, a named key, the typed text, else
/// the keysym's name.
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
    let name = state.map(|state| xkb::keysym_get_name(state.key_get_one_sym(keycode))).unwrap_or_default();
    let pretty = pretty_key_name(&name);
    if pretty.is_empty() { key_token(key).to_uppercase() } else { pretty }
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
}
