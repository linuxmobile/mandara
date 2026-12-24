//! The keystroke stack's rules, kept free of GPUI so they test on their own:
//! held modifiers, merged combinations, repeated keys, unified words and
//! expiry, modelled on Hibiki's keystroke mode.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use mandara_i18n::t;

/// An evdev key code (`linux/input-event-codes.h`): the stack names the
/// codes it uses, so it builds without the Linux-only evdev crate.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyCode(pub u16);

impl KeyCode {
    pub const ESC: Self = Self(1);
    pub const TWO: Self = Self(3);
    pub const BACKSPACE: Self = Self(14);
    pub const TAB: Self = Self(15);
    pub const ENTER: Self = Self(28);
    pub const LEFTCTRL: Self = Self(29);
    #[cfg(test)]
    pub const A: Self = Self(30);
    #[cfg(test)]
    pub const B: Self = Self(48);
    #[cfg(test)]
    pub const F: Self = Self(33);
    #[cfg(test)]
    pub const H: Self = Self(35);
    pub const LEFTSHIFT: Self = Self(42);
    pub const C: Self = Self(46);
    pub const RIGHTSHIFT: Self = Self(54);
    pub const LEFTALT: Self = Self(56);
    pub const SPACE: Self = Self(57);
    pub const CAPSLOCK: Self = Self(58);
    pub const NUMLOCK: Self = Self(69);
    pub const SCROLLLOCK: Self = Self(70);
    #[cfg(test)]
    pub const KP7: Self = Self(71);
    pub const KPENTER: Self = Self(96);
    pub const RIGHTCTRL: Self = Self(97);
    pub const PRINT: Self = Self(99);
    pub const RIGHTALT: Self = Self(100);
    pub const HOME: Self = Self(102);
    pub const UP: Self = Self(103);
    pub const PAGEUP: Self = Self(104);
    pub const LEFT: Self = Self(105);
    pub const RIGHT: Self = Self(106);
    pub const END: Self = Self(107);
    pub const DOWN: Self = Self(108);
    pub const PAGEDOWN: Self = Self(109);
    pub const INSERT: Self = Self(110);
    pub const DELETE: Self = Self(111);
    pub const MUTE: Self = Self(113);
    pub const VOLUMEDOWN: Self = Self(114);
    pub const VOLUMEUP: Self = Self(115);
    pub const POWER: Self = Self(116);
    pub const PAUSE: Self = Self(119);
    pub const LEFTMETA: Self = Self(125);
    pub const RIGHTMETA: Self = Self(126);
    pub const COMPOSE: Self = Self(127);
    pub const CALC: Self = Self(140);
    pub const SLEEP: Self = Self(142);
    pub const WWW: Self = Self(150);
    pub const MAIL: Self = Self(155);
    pub const NEXTSONG: Self = Self(163);
    pub const PLAYPAUSE: Self = Self(164);
    pub const PREVIOUSSONG: Self = Self(165);
    pub const STOPCD: Self = Self(166);
    pub const HOMEPAGE: Self = Self(172);
    pub const MENU: Self = Self(139);
    pub const CAMERA: Self = Self(212);
    pub const SEARCH: Self = Self(217);
    pub const BRIGHTNESSDOWN: Self = Self(224);
    pub const BRIGHTNESSUP: Self = Self(225);
    pub const SWITCHVIDEOMODE: Self = Self(227);
    pub const BATTERY: Self = Self(236);
    pub const BLUETOOTH: Self = Self(237);
    pub const WLAN: Self = Self(238);
    pub const MICMUTE: Self = Self(248);
    pub const TOUCHPAD_TOGGLE: Self = Self(530);
}

/// A modifier a combination can carry, in the order it is shown.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Modifier {
    Ctrl,
    Alt,
    AltGr,
    Shift,
    Super,
}

impl Modifier {
    /// The short name (`ctrl`, `alt`, `shift`, `super`) the status reply uses.
    pub fn token(self) -> &'static str {
        match self {
            Modifier::Ctrl => "ctrl",
            Modifier::Alt => "alt",
            Modifier::AltGr => "altgr",
            Modifier::Shift => "shift",
            Modifier::Super => "super",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Modifier::Ctrl => t("Ctrl"),
            Modifier::Alt => t("Alt"),
            Modifier::AltGr => t("AltGr"),
            Modifier::Shift => t("Shift"),
            Modifier::Super => t("Super"),
        }
    }

    pub fn icon(self) -> KeyIcon {
        match self {
            Modifier::Ctrl => KeyIcon::Ctrl,
            Modifier::Alt => KeyIcon::Alt,
            Modifier::AltGr => KeyIcon::AltGr,
            Modifier::Shift => KeyIcon::Shift,
            Modifier::Super => KeyIcon::Super,
        }
    }

    /// The key code a held modifier is matched by on release.
    fn key(self) -> KeyCode {
        match self {
            Modifier::Ctrl => KeyCode::LEFTCTRL,
            Modifier::Alt => KeyCode::LEFTALT,
            Modifier::AltGr => KeyCode::RIGHTALT,
            Modifier::Shift => KeyCode::LEFTSHIFT,
            Modifier::Super => KeyCode::LEFTMETA,
        }
    }
}

/// A Material Symbols glyph drawn in a key cap instead of a word.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[expect(dead_code, reason = "every glyph maps a key the listener can report; some laptops never send them")]
pub enum KeyIcon {
    Ctrl,
    Alt,
    AltGr,
    Shift,
    Super,
    Tab,
    Return,
    Space,
    Backspace,
    Delete,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    CapsLock,
    NumLock,
    ScrollLock,
    PrintScreen,
    Pause,
    Menu,
    Compose,
    PlayPause,
    Stop,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Mute,
    Mic,
    MicOff,
    BrightnessUp,
    BrightnessDown,
    Power,
    Sleep,
    Wifi,
    Bluetooth,
    Battery,
    Camera,
    Search,
    Calculator,
    Mail,
    Homepage,
    Touchpad,
    Display,
}

impl KeyIcon {
    /// The Material Symbols Rounded code point (see the font's codepoints
    /// table; the shell registers the font as
    /// [`crate::fonts::MATERIAL_SYMBOLS`]).
    pub fn glyph(self) -> char {
        match self {
            KeyIcon::Ctrl => '\u{eae6}',          // keyboard_control_key
            KeyIcon::Alt => '\u{eae8}',           // keyboard_option_key
            KeyIcon::AltGr => '\u{ea07}',         // language
            KeyIcon::Shift => '\u{e5f2}',         // shift
            KeyIcon::Super => '\u{eae7}',         // keyboard_command_key
            KeyIcon::Tab => '\u{e31c}',           // keyboard_tab
            KeyIcon::Return => '\u{e31b}',        // keyboard_return
            KeyIcon::Space => '\u{e256}',         // space_bar
            KeyIcon::Backspace => '\u{e14a}',     // backspace
            KeyIcon::Delete => '\u{e92e}',        // delete
            KeyIcon::Escape => '\u{e5cd}',        // close
            KeyIcon::Up => '\u{e5d8}',            // arrow_upward
            KeyIcon::Down => '\u{e5db}',          // arrow_downward
            KeyIcon::Left => '\u{e5c4}',          // arrow_back
            KeyIcon::Right => '\u{e5c8}',         // arrow_forward
            KeyIcon::Home => '\u{e9b2}',          // home
            KeyIcon::End => '\u{e5dd}',           // last_page
            KeyIcon::PageUp => '\u{eacf}',        // keyboard_double_arrow_up
            KeyIcon::PageDown => '\u{ead0}',      // keyboard_double_arrow_down
            KeyIcon::Insert => '\u{e890}',        // input
            KeyIcon::CapsLock => '\u{e318}',      // keyboard_capslock
            KeyIcon::NumLock => '\u{eac7}',       // numbers
            KeyIcon::ScrollLock => '\u{e899}',    // lock
            KeyIcon::PrintScreen => '\u{f056}',   // screenshot
            KeyIcon::Pause => '\u{e034}',         // pause
            KeyIcon::Menu => '\u{e5d2}',          // menu
            KeyIcon::Compose => '\u{e745}',       // edit_note
            KeyIcon::PlayPause => '\u{f137}',     // play_pause
            KeyIcon::Stop => '\u{e047}',          // stop
            KeyIcon::Next => '\u{e044}',          // skip_next
            KeyIcon::Previous => '\u{e045}',      // skip_previous
            KeyIcon::VolumeUp => '\u{e050}',      // volume_up
            KeyIcon::VolumeDown => '\u{e04d}',    // volume_down
            KeyIcon::Mute => '\u{e04f}',          // volume_off
            KeyIcon::Mic => '\u{e31d}',           // mic
            KeyIcon::MicOff => '\u{e02b}',        // mic_off
            KeyIcon::BrightnessUp => '\u{e1ac}',  // brightness_high
            KeyIcon::BrightnessDown => '\u{e1ad}', // brightness_low
            KeyIcon::Power => '\u{f8c7}',         // power_settings_new
            KeyIcon::Sleep => '\u{f159}',         // bedtime
            KeyIcon::Wifi => '\u{e63e}',          // wifi
            KeyIcon::Bluetooth => '\u{e1a7}',     // bluetooth
            KeyIcon::Battery => '\u{e1a5}',       // battery_full
            KeyIcon::Camera => '\u{e412}',        // photo_camera
            KeyIcon::Search => '\u{ef7a}',        // search
            KeyIcon::Calculator => '\u{ea5f}',    // calculate
            KeyIcon::Mail => '\u{e159}',          // mail
            KeyIcon::Homepage => '\u{e9b2}',      // home
            KeyIcon::Touchpad => '\u{e913}',      // touch_app
            KeyIcon::Display => '\u{f056}',       // screenshot
        }
    }
}

/// One key cap of a combination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyCap {
    pub key: KeyCode,
    pub label: String,
    pub icon: Option<KeyIcon>,
    pub modifier: Option<Modifier>,
}

/// One non-modifier key press, already translated by the session's layout.
#[derive(Clone, Debug)]
pub struct Press {
    pub key: KeyCode,
    /// The display name of the key alone ("K", "Esc", "!").
    pub label: String,
    /// The typed character, when the key produces exactly one.
    pub text: Option<char>,
    /// The icon the layout translator chose for this press's effective
    /// keysym, when the key code alone does not decide it (the keypad
    /// navigation keys: `KP7` is Home with NumLock off, `7` with it on).
    pub icon: Option<KeyIcon>,
    pub modifier: Option<Modifier>,
    pub repeat: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Release {
    pub key: KeyCode,
    pub modifier: Option<Modifier>,
}

/// What the input listener sends the shell.
#[derive(Clone, Debug)]
pub enum Input {
    Press(Press),
    Release(Release),
    /// How many keyboards the listener could open (0: no /dev/input access).
    Keyboards(usize),
}

/// The limits and switches the stack follows, from the plugin's settings.
#[derive(Copy, Clone, Debug)]
pub struct Rules {
    pub duration: Duration,
    pub max_keys: usize,
    pub max_combo_keys: usize,
    pub max_word_length: usize,
    pub separate_duplicate_keys: bool,
    pub combine_modifier_keys: bool,
    pub unify_words: bool,
}

/// One shown item: a combination (with a repeat count) or a unified word.
#[derive(Clone, Debug)]
pub struct Entry {
    pub keys: Vec<KeyCap>,
    pub text: Option<String>,
    pub count: usize,
    pub touched: Instant,
    pub held: bool,
    /// Cleared when a modifier is released, so a re-press starts a new bubble.
    pub extendable: bool,
    /// Expired and fading out; removed after [`FADE`].
    pub fading: bool,
    pub serial: u64,
}

impl Entry {
    /// The words a status reply or a test reads.
    pub fn label(&self) -> String {
        match &self.text {
            Some(text) => text.clone(),
            None => self.keys.iter().map(|k| k.label.as_str()).collect::<Vec<_>>().join("+"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum MergeAction {
    Extend,
    Increment,
    New,
}

/// How long an expired entry fades before it is removed.
pub const FADE: Duration = Duration::from_millis(240);

/// The keystroke stack.
#[derive(Default)]
pub struct KeyLog {
    entries: VecDeque<Entry>,
    held: Vec<Modifier>,
    next_serial: u64,
}

impl KeyLog {
    pub fn entries(&self) -> &VecDeque<Entry> {
        &self.entries
    }

    pub fn held(&self) -> &[Modifier] {
        &self.held
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) -> bool {
        let changed = !self.entries.is_empty();
        self.entries.clear();
        changed
    }

    /// Applies one key press. Returns whether the display changed.
    pub fn press(&mut self, press: &Press, now: Instant, rules: &Rules) -> bool {
        if let Some(modifier) = press.modifier {
            if !press.repeat {
                self.hold(modifier);
            }
            return false;
        }
        if press.repeat {
            if rules.unify_words && is_word_separator(press.key) {
                return self.break_word(now);
            }
            return self.refresh_repeat(press.key, now);
        }
        self.remove_expired(now, rules.duration);
        if rules.unify_words && self.try_unify(press, now, rules) {
            return true;
        }
        let combo = self.combo(press);
        match self.merge_action(&combo, rules) {
            MergeAction::Increment => {
                if let Some(last) = self.entries.back_mut() {
                    last.count += 1;
                    last.touched = now;
                    last.held = true;
                }
            }
            MergeAction::Extend => {
                if let Some(last) = self.entries.back_mut() {
                    last.keys.push(KeyCap { key: press.key, label: press.label.clone(), icon: press.icon.or_else(|| icon_for(press.key)), modifier: None });
                    last.touched = now;
                    last.held = true;
                }
            }
            MergeAction::New => self.push_combo(combo, now, rules.max_keys),
        }
        true
    }

    /// Applies one key release. Returns whether the display changed.
    pub fn release(&mut self, release: &Release, now: Instant) -> bool {
        if let Some(modifier) = release.modifier {
            self.held.retain(|held| *held != modifier);
        }
        let mut changed = false;
        for entry in &mut self.entries {
            if entry.keys.iter().any(|k| k.key == release.key || (release.modifier.is_some() && k.modifier == release.modifier)) {
                entry.held = false;
                entry.touched = now;
                if release.modifier.is_some() {
                    entry.extendable = false;
                }
                changed = true;
            }
        }
        changed
    }

    /// Records a held modifier without showing a cap (while hidden).
    pub fn hold(&mut self, modifier: Modifier) {
        if !self.held.contains(&modifier) {
            self.held.push(modifier);
            self.held.sort();
        }
    }

    /// Starts the fade of entries that have outlived the display duration,
    /// and drops the ones whose fade is over. Returns whether the display
    /// changed.
    pub fn remove_expired(&mut self, now: Instant, duration: Duration) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            if !entry.held && !entry.fading && now.saturating_duration_since(entry.touched) >= duration {
                entry.fading = true;
                entry.touched = now;
                changed = true;
            }
        }
        let before = self.entries.len();
        self.entries.retain(|entry| !(entry.fading && now.saturating_duration_since(entry.touched) >= FADE));
        changed || self.entries.len() != before
    }

    /// How long until the next entry changes (expires or finishes fading).
    pub fn next_expiry(&self, now: Instant, duration: Duration) -> Option<Duration> {
        self.entries
            .iter()
            .filter(|e| !e.held)
            .map(|e| {
                let wait = if e.fading { FADE } else { duration };
                wait.saturating_sub(now.saturating_duration_since(e.touched))
            })
            .min()
    }

    fn combo(&self, press: &Press) -> Vec<KeyCap> {
        let mut combo: Vec<KeyCap> = self
            .held
            .iter()
            .map(|m| KeyCap { key: m.key(), label: m.label().to_string(), icon: Some(m.icon()), modifier: Some(*m) })
            .collect();
        combo.push(KeyCap { key: press.key, label: press.label.clone(), icon: press.icon.or_else(|| icon_for(press.key)), modifier: None });
        combo
    }

    fn merge_action(&self, combo: &[KeyCap], rules: &Rules) -> MergeAction {
        match self.entries.back() {
            Some(last) if last.text.is_some() => MergeAction::New,
            Some(last) => decide_merge(&last.keys, last.extendable, combo, &self.held, rules),
            None => MergeAction::New,
        }
    }

    fn push_combo(&mut self, keys: Vec<KeyCap>, now: Instant, max: usize) {
        self.next_serial += 1;
        self.entries.push_back(Entry { keys, text: None, count: 1, touched: now, held: true, extendable: true, fading: false, serial: self.next_serial });
        self.cap(max);
    }

    fn push_word(&mut self, text: String, now: Instant, rules: &Rules) {
        self.next_serial += 1;
        self.entries.push_back(Entry { keys: Vec::new(), text: Some(text), count: 1, touched: now, held: false, extendable: true, fading: false, serial: self.next_serial });
        self.cap(rules.max_keys);
    }

    fn cap(&mut self, max: usize) {
        let max = max.max(1);
        while self.entries.len() > max {
            self.entries.pop_front();
        }
    }

    /// Keeps the newest word from expiring while a key auto-repeats.
    fn refresh_repeat(&mut self, key: KeyCode, now: Instant) -> bool {
        let Some(last) = self.entries.back_mut() else { return false };
        if last.text.is_some() {
            last.touched = now;
            return true;
        }
        if last.keys.last().is_some_and(|k| k.key == key) {
            last.touched = now;
            last.held = true;
            return true;
        }
        false
    }

    /// Folds typed characters into one word per word, when unify is on.
    fn try_unify(&mut self, press: &Press, now: Instant, rules: &Rules) -> bool {
        if self.held.iter().any(|m| matches!(m, Modifier::Ctrl | Modifier::Alt | Modifier::Super)) {
            return false;
        }
        if press.key == KeyCode::BACKSPACE {
            self.break_word(now);
            return false;
        }
        if is_word_break_key(press.key) {
            self.break_word(now);
            return is_word_separator(press.key);
        }
        let Some(ch) = press.text else { return false };
        if ch.is_whitespace() {
            return self.break_word(now);
        }
        if self.unify_append(ch, now, rules) {
            true
        } else {
            self.break_word(now);
            false
        }
    }

    fn unify_append(&mut self, ch: char, now: Instant, rules: &Rules) -> bool {
        let current = self.entries.back().filter(|e| e.text.is_some() && e.extendable).and_then(|e| e.text.clone());
        if !can_extend_word(current.as_deref(), ch) {
            return false;
        }
        match current {
            Some(mut text) => {
                if text.chars().count() >= rules.max_word_length {
                    if let Some(last) = self.entries.back_mut() {
                        last.extendable = false;
                        last.touched = now;
                    }
                    self.push_word(ch.to_string(), now, rules);
                    return true;
                }
                text.push(ch);
                self.replace_last_word(text, now);
            }
            None => self.push_word(ch.to_string(), now, rules),
        }
        true
    }

    /// Closes the current word so the next character starts a fresh one.
    fn break_word(&mut self, now: Instant) -> bool {
        if let Some(last) = self.entries.back_mut().filter(|e| e.text.is_some() && e.extendable) {
            last.extendable = false;
            last.touched = now;
        }
        true
    }

    fn replace_last_word(&mut self, text: String, now: Instant) {
        if let Some(last) = self.entries.back_mut() {
            last.text = Some(text);
            last.touched = now;
        }
    }
}

fn decide_merge(last_keys: &[KeyCap], last_extendable: bool, current_combo: &[KeyCap], held_modifiers: &[Modifier], rules: &Rules) -> MergeAction {
    let is_duplicate = last_keys.iter().map(|k| k.key).eq(current_combo.iter().map(|k| k.key));
    let combined_keys = last_keys.iter().filter(|k| k.modifier.is_none()).count();
    let can_extend = rules.combine_modifier_keys
        && last_extendable
        && combined_keys < rules.max_combo_keys
        && !held_modifiers.is_empty()
        && held_modifiers.iter().all(|m| last_keys.iter().any(|k| k.modifier == Some(*m)));
    if can_extend {
        return MergeAction::Extend;
    }
    if is_duplicate && !rules.separate_duplicate_keys {
        return MergeAction::Increment;
    }
    MergeAction::New
}

/// The modifier a key code stands for, if any.
pub fn modifier_of(key: KeyCode) -> Option<Modifier> {
    match key {
        KeyCode::LEFTCTRL | KeyCode::RIGHTCTRL => Some(Modifier::Ctrl),
        KeyCode::LEFTALT | KeyCode::RIGHTALT => Some(Modifier::Alt),
        KeyCode::LEFTSHIFT | KeyCode::RIGHTSHIFT => Some(Modifier::Shift),
        KeyCode::LEFTMETA | KeyCode::RIGHTMETA => Some(Modifier::Super),
        _ => None,
    }
}

/// The Material Symbols glyph of a key, when one fits: modifiers, named keys,
/// and the media / brightness keys a laptop sends.
pub fn icon_for(key: KeyCode) -> Option<KeyIcon> {
    if let Some(modifier) = modifier_of(key) {
        return Some(modifier.icon());
    }
    Some(match key {
        KeyCode::TAB => KeyIcon::Tab,
        KeyCode::ENTER | KeyCode::KPENTER => KeyIcon::Return,
        KeyCode::SPACE => KeyIcon::Space,
        KeyCode::BACKSPACE => KeyIcon::Backspace,
        KeyCode::DELETE => KeyIcon::Delete,
        KeyCode::ESC => KeyIcon::Escape,
        KeyCode::UP => KeyIcon::Up,
        KeyCode::DOWN => KeyIcon::Down,
        KeyCode::LEFT => KeyIcon::Left,
        KeyCode::RIGHT => KeyIcon::Right,
        KeyCode::HOME => KeyIcon::Home,
        KeyCode::END => KeyIcon::End,
        KeyCode::PAGEUP => KeyIcon::PageUp,
        KeyCode::PAGEDOWN => KeyIcon::PageDown,
        KeyCode::INSERT => KeyIcon::Insert,
        KeyCode::CAPSLOCK => KeyIcon::CapsLock,
        KeyCode::NUMLOCK => KeyIcon::NumLock,
        KeyCode::SCROLLLOCK => KeyIcon::ScrollLock,
        KeyCode::PRINT => KeyIcon::PrintScreen,
        KeyCode::PAUSE => KeyIcon::Pause,
        KeyCode::MENU => KeyIcon::Menu,
        KeyCode::COMPOSE => KeyIcon::Compose,
        KeyCode::MUTE => KeyIcon::Mute,
        KeyCode::VOLUMEDOWN => KeyIcon::VolumeDown,
        KeyCode::VOLUMEUP => KeyIcon::VolumeUp,
        KeyCode::POWER => KeyIcon::Power,
        KeyCode::SLEEP => KeyIcon::Sleep,
        KeyCode::CALC => KeyIcon::Calculator,
        KeyCode::WWW => KeyIcon::Search,
        KeyCode::MAIL => KeyIcon::Mail,
        KeyCode::NEXTSONG => KeyIcon::Next,
        KeyCode::PLAYPAUSE => KeyIcon::PlayPause,
        KeyCode::PREVIOUSSONG => KeyIcon::Previous,
        KeyCode::STOPCD => KeyIcon::Stop,
        KeyCode::HOMEPAGE => KeyIcon::Homepage,
        KeyCode::CAMERA => KeyIcon::Camera,
        KeyCode::SEARCH => KeyIcon::Search,
        KeyCode::BRIGHTNESSDOWN => KeyIcon::BrightnessDown,
        KeyCode::BRIGHTNESSUP => KeyIcon::BrightnessUp,
        KeyCode::SWITCHVIDEOMODE => KeyIcon::Display,
        KeyCode::BATTERY => KeyIcon::Battery,
        KeyCode::BLUETOOTH => KeyIcon::Bluetooth,
        KeyCode::WLAN => KeyIcon::Wifi,
        KeyCode::MICMUTE => KeyIcon::MicOff,
        KeyCode::TOUCHPAD_TOGGLE => KeyIcon::Touchpad,
        _ => return None,
    })
}

fn is_word_break_key(key: KeyCode) -> bool {
    matches!(key, KeyCode::SPACE | KeyCode::TAB | KeyCode::ENTER | KeyCode::KPENTER)
}

fn is_word_separator(key: KeyCode) -> bool {
    matches!(key, KeyCode::SPACE | KeyCode::TAB)
}

fn is_word_joiner(ch: char) -> bool {
    matches!(ch, '\'' | '\u{2019}' | '-' | '\u{2010}')
}

/// Letters extend a word; `'`/`-` extend only after a letter. Anything else
/// breaks it.
fn can_extend_word(current: Option<&str>, ch: char) -> bool {
    if ch.is_alphabetic() {
        return true;
    }
    if !is_word_joiner(ch) {
        return false;
    }
    current.and_then(|text| text.chars().last()).is_some_and(char::is_alphabetic)
}

/// The label of a named key ("Enter", "Esc"), or `None` when the key types
/// text.
pub fn named_label(key: KeyCode) -> Option<&'static str> {
    Some(match key {
        KeyCode::SPACE => t("Space"),
        KeyCode::ENTER | KeyCode::KPENTER => t("Enter"),
        KeyCode::TAB => t("Tab"),
        KeyCode::BACKSPACE => t("Backspace"),
        KeyCode::DELETE => t("Delete"),
        KeyCode::ESC => t("Esc"),
        KeyCode::UP => t("Up"),
        KeyCode::DOWN => t("Down"),
        KeyCode::LEFT => t("Left"),
        KeyCode::RIGHT => t("Right"),
        KeyCode::HOME => t("Home"),
        KeyCode::END => t("End"),
        KeyCode::PAGEUP => t("Page Up"),
        KeyCode::PAGEDOWN => t("Page Down"),
        KeyCode::INSERT => t("Insert"),
        KeyCode::CAPSLOCK => t("Caps Lock"),
        KeyCode::NUMLOCK => t("Num Lock"),
        KeyCode::SCROLLLOCK => t("Scroll Lock"),
        KeyCode::PRINT => t("Print Screen"),
        KeyCode::PAUSE => t("Pause"),
        KeyCode::MENU => t("Menu"),
        KeyCode::COMPOSE => t("Compose"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Instant {
        Instant::now()
    }

    fn rules() -> Rules {
        Rules {
            duration: Duration::from_secs(4),
            max_keys: 8,
            max_combo_keys: 4,
            max_word_length: 20,
            separate_duplicate_keys: true,
            combine_modifier_keys: false,
            unify_words: false,
        }
    }

    fn press(key: KeyCode, label: &str) -> Press {
        Press { key, label: label.into(), text: label.chars().next().filter(|_| label.chars().count() == 1), modifier: modifier_of(key), repeat: false, icon: None }
    }

    fn tap(log: &mut KeyLog, key: KeyCode, label: &str, now: Instant, rules: &Rules) {
        log.press(&press(key, label), now, rules);
        log.release(&Release { key, modifier: modifier_of(key) }, now);
    }

    #[test]
    fn repeated_keys_stay_separate_by_default() {
        let mut log = KeyLog::default();
        for i in 0..3 {
            tap(&mut log, KeyCode::F, "F", now() + Duration::from_millis(i), &rules());
        }
        assert_eq!(log.entries().len(), 3, "each press is its own cap");
    }

    #[test]
    fn repeated_keys_group_when_separation_is_off() {
        let mut rules = rules();
        rules.separate_duplicate_keys = false;
        let mut log = KeyLog::default();
        for i in 0..3 {
            tap(&mut log, KeyCode::F, "F", now() + Duration::from_millis(i), &rules);
        }
        assert_eq!(log.entries().len(), 1);
        assert_eq!(log.entries().back().map(|e| e.count), Some(3));
    }

    #[test]
    fn held_modifier_combines_only_when_asked() {
        let mut log = KeyLog::default();
        let base = rules();
        let ctrl = press(KeyCode::LEFTCTRL, "Ctrl");
        log.press(&ctrl, now(), &base);
        tap(&mut log, KeyCode::A, "A", now(), &base);
        tap(&mut log, KeyCode::B, "B", now(), &base);
        assert_eq!(log.entries().len(), 2, "combine is off by default");

        let mut log = KeyLog::default();
        let mut rules = rules();
        rules.combine_modifier_keys = true;
        log.press(&ctrl, now(), &rules);
        tap(&mut log, KeyCode::A, "A", now(), &rules);
        tap(&mut log, KeyCode::B, "B", now(), &rules);
        assert_eq!(log.entries().len(), 1);
        assert_eq!(log.entries().back().map(Entry::label), Some("Ctrl+A+B".into()));
    }

    #[test]
    fn releasing_a_modifier_stops_extending() {
        let mut rules = rules();
        rules.combine_modifier_keys = true;
        let mut log = KeyLog::default();
        let ctrl = press(KeyCode::LEFTCTRL, "Ctrl");
        log.press(&ctrl, now(), &rules);
        tap(&mut log, KeyCode::A, "A", now(), &rules);
        log.release(&Release { key: KeyCode::LEFTCTRL, modifier: Some(Modifier::Ctrl) }, now());
        log.press(&ctrl, now(), &rules);
        tap(&mut log, KeyCode::B, "B", now(), &rules);
        assert_eq!(log.entries().len(), 2);
    }

    #[test]
    fn repeated_identical_combo_extends_at_the_cap() {
        let mut rules = rules();
        rules.combine_modifier_keys = true;
        rules.max_combo_keys = 2;
        let mut log = KeyLog::default();
        let ctrl = press(KeyCode::LEFTCTRL, "Ctrl");
        log.press(&ctrl, now(), &rules);
        for key in [KeyCode::A, KeyCode::B, KeyCode::C] {
            tap(&mut log, key, "X", now(), &rules);
        }
        assert_eq!(log.entries().len(), 2);
        assert_eq!(log.entries().front().map(Entry::label), Some("Ctrl+X+X".into()), "Ctrl plus two keys");
        assert_eq!(log.entries().back().map(Entry::label), Some("Ctrl+X".into()));
    }

    #[test]
    fn unify_words_folds_letters_and_breaks_on_space() {
        let mut rules = rules();
        rules.unify_words = true;
        let mut log = KeyLog::default();
        for c in ['h', 'i'] {
            tap(&mut log, KeyCode::H, &c.to_string(), now(), &rules);
        }
        assert_eq!(log.entries().back().and_then(|e| e.text.clone()), Some("hi".into()));
        // Space closes the word and is not shown.
        let space = Press { key: KeyCode::SPACE, label: "Space".into(), text: None, modifier: None, repeat: false, icon: None };
        assert!(log.press(&space, now(), &rules));
        assert_eq!(log.entries().len(), 1);
        // The next letter starts a new word.
        tap(&mut log, KeyCode::A, "a", now(), &rules);
        assert_eq!(log.entries().len(), 2);
        assert_eq!(log.entries().back().and_then(|e| e.text.clone()), Some("a".into()));
    }

    #[test]
    fn unify_words_splits_at_the_max_length() {
        let mut rules = rules();
        rules.unify_words = true;
        rules.max_word_length = 2;
        let mut log = KeyLog::default();
        for c in ['a', 'b', 'c'] {
            tap(&mut log, KeyCode::A, &c.to_string(), now(), &rules);
        }
        let words: Vec<Option<String>> = log.entries().iter().map(|e| e.text.clone()).collect();
        assert_eq!(words, [Some("ab".into()), Some("c".into())]);
    }

    #[test]
    fn enter_breaks_a_word_and_shows_its_key() {
        let mut rules = rules();
        rules.unify_words = true;
        let mut log = KeyLog::default();
        tap(&mut log, KeyCode::A, "a", now(), &rules);
        let enter = Press { key: KeyCode::ENTER, label: "Enter".into(), text: None, modifier: None, repeat: false, icon: None };
        assert!(log.press(&enter, now(), &rules), "Enter is shown as a key");
        assert_eq!(log.entries().len(), 2);
    }

    #[test]
    fn a_translator_chosen_icon_overrides_the_key_code() {
        // Keypad 7 with NumLock off is Home: the translator's icon wins over
        // the (absent) code icon, and the same key typing a digit has none.
        let mut log = KeyLog::default();
        let home = Press { key: KeyCode::KP7, label: "Home".into(), text: None, icon: Some(KeyIcon::Home), modifier: None, repeat: false };
        log.press(&home, now(), &rules());
        let cap = log.entries().back().and_then(|e| e.keys.first()).expect("one cap");
        assert_eq!(cap.icon, Some(KeyIcon::Home));
        assert_eq!(log.entries().back().map(Entry::label), Some("Home".into()));

        let mut log = KeyLog::default();
        tap(&mut log, KeyCode::KP7, "7", now(), &rules());
        let cap = log.entries().back().and_then(|e| e.keys.first()).expect("one cap");
        assert_eq!(cap.icon, None, "a typed digit wears its digit, not Home");
    }

    #[test]
    fn command_modifiers_do_not_unify() {
        let mut rules = rules();
        rules.unify_words = true;
        let mut log = KeyLog::default();
        log.press(&press(KeyCode::LEFTCTRL, "Ctrl"), now(), &rules);
        tap(&mut log, KeyCode::C, "c", now(), &rules);
        assert!(log.entries().back().is_some_and(|e| e.text.is_none()), "Ctrl+C stays a combination");
    }

    #[test]
    fn repeat_refreshes_the_last_entry() {
        let mut log = KeyLog::default();
        tap(&mut log, KeyCode::A, "A", now(), &rules());
        let mut repeated = press(KeyCode::A, "A");
        repeated.repeat = true;
        assert!(log.press(&repeated, now() + Duration::from_secs(1), &rules()));
        assert_eq!(log.entries().len(), 1, "a repeat never adds a cap");
    }

    #[test]
    fn expiry_drops_released_entries_only() {
        let mut log = KeyLog::default();
        log.press(&press(KeyCode::A, "A"), now(), &rules());
        assert!(!log.remove_expired(now() + Duration::from_secs(5), Duration::from_secs(4)), "held keys stay");
        log.release(&Release { key: KeyCode::A, modifier: None }, now());
        assert!(log.remove_expired(now() + Duration::from_secs(5), Duration::from_secs(4)), "the fade starts");
        assert!(!log.is_empty(), "the cap stays while it fades");
        assert!(log.remove_expired(now() + Duration::from_secs(5) + FADE, Duration::from_secs(4)));
        assert!(log.is_empty());
    }

    #[test]
    fn next_expiry_waits_for_the_duration() {
        let now = now();
        let mut log = KeyLog::default();
        tap(&mut log, KeyCode::A, "A", now, &rules());
        let wait = log.next_expiry(now + Duration::from_secs(1), Duration::from_secs(4));
        assert_eq!(wait, Some(Duration::from_secs(3)));
        log.remove_expired(now + Duration::from_secs(5), Duration::from_secs(4));
        assert_eq!(log.next_expiry(now + Duration::from_secs(5), Duration::from_secs(4)), Some(FADE), "the fade is next");
        log.remove_expired(now + Duration::from_secs(5) + FADE, Duration::from_secs(4));
        assert_eq!(log.next_expiry(now + Duration::from_secs(5) + FADE, Duration::from_secs(4)), None, "nothing left");
    }

}
