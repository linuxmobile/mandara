//! Attached input hardware, read from the kernel's own device list.
//!
//! Studio asks this while it renders (the Mouse card folds away on a machine
//! without a mouse), so the answer is cached for a moment instead of reading
//! the file system every frame; a device plugged in shows up on the next look.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The kernel's input device list (Linux).
#[cfg(target_os = "linux")]
const DEVICES_FILE: &str = "/proc/bus/input/devices";
/// How long one look at the device list is trusted.
const TTL: Duration = Duration::from_secs(2);
/// Device names that register as relative pointers without being mice:
/// touchpads and trackpads share the kernel's mouse handler, and libinput
/// tells them apart by name too.
#[cfg(any(target_os = "linux", test))]
const NOT_A_MOUSE: &[&str] = &["touchpad", "trackpad", "touch screen", "touchscreen"];

/// Whether a mouse (or trackpoint) is attached right now. A platform or
/// device list it cannot read says yes: a card is better kept open than
/// folded on a guess.
pub fn mouse_connected() -> bool {
    static LOOK: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut look = LOOK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, found)) = *look
        && at.elapsed() < TTL
    {
        return found;
    }
    let found = attached().unwrap_or(true);
    *look = Some((Instant::now(), found));
    found
}

#[cfg(target_os = "linux")]
fn attached() -> Option<bool> {
    std::fs::read_to_string(DEVICES_FILE).ok().map(|text| has_mouse(&text))
}

#[cfg(not(target_os = "linux"))]
fn attached() -> Option<bool> {
    None
}

/// Whether a `/proc/bus/input/devices` listing has a mouse: an entry with a
/// `mouse` handler whose name is not one of [`NOT_A_MOUSE`].
#[cfg(any(target_os = "linux", test))]
fn has_mouse(text: &str) -> bool {
    let mut name = String::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            name.clear();
        } else if let Some(rest) = line.strip_prefix("N: Name=") {
            name = rest.trim_matches('"').to_ascii_lowercase();
        } else if let Some(handlers) = line.strip_prefix("H: Handlers=") {
            let pointer = handlers.split_whitespace().any(|h| h.starts_with("mouse"));
            if pointer && !NOT_A_MOUSE.iter().any(|excluded| name.contains(excluded)) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One /proc entry: its name and its handlers, in the kernel's order.
    fn entry(name: &str, handlers: &str) -> String {
        format!("I: Bus=0011 Vendor=0001 Product=0001 Version=ab41\nN: Name=\"{name}\"\nP: Phys=isa0060/serio0/input0\nS: Sysfs=/devices/platform/i8042/serio0/input/input3\nU: Uniq=\nH: Handlers={handlers}\nB: PROP=0\nB: EV=120013\n\n")
    }

    #[test]
    fn a_mouse_is_a_mouse_handler_that_is_not_a_touchpad() {
        let laptop = entry("AT Translated Set 2 keyboard", "sysrq kbd event3 leds") + &entry("SynPS/2 Synaptics TouchPad", "mouse0 event4");
        assert!(!has_mouse(&laptop), "a touchpad registers as a mouse too");
        assert!(!has_mouse(&entry("Apple Internal Keyboard / Trackpad", "mouse0 event5")));
        assert!(!has_mouse(""));
        let desk = [laptop, entry("Logitech USB Optical Mouse", "mouse1 event5")].concat();
        assert!(has_mouse(&desk));
        // Case does not matter: the kernel's names vary by vendor.
        assert!(!has_mouse(&entry("ELAN TOUCHPAD", "mouse0")));
        assert!(has_mouse(&entry("Logitech M720 Triathlon", "mouse2 event6")));
    }

    #[test]
    fn handlers_of_other_devices_never_count() {
        // Keyboards, tablets and power buttons have no mouse handler.
        assert!(!has_mouse(&[entry("Wacom Intuos Pen", "event7"), entry("Power Button", "input0 event1")].concat()));
    }
}
