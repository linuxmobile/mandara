//! The keystroke visualizer's keyboard listener. On Linux it reads the
//! session's keyboards through evdev without grabbing them; elsewhere there
//! is no listener and the overlay reports no keyboards.

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
pub use linux::{Listener, spawn};

/// The xkb names of the session's keyboard, from Mandara's config: only the
/// fallback the Linux listener uses until the compositor's own keymap
/// arrives (an empty list there means the compositor's layout is kept).
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "no listener outside Linux"))]
#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// Comma-separated layout codes (`us,de`).
    pub layouts: String,
    /// Comma-separated variants, one per layout.
    pub variants: String,
    pub options: Option<String>,
    /// The layout the compositor reports active ("English (US)"), to pick
    /// the xkb group.
    pub active: String,
}

/// No keyboard listener outside Linux.
#[cfg(not(target_os = "linux"))]
#[derive(Default)]
pub struct Listener;

/// No keyboard listener outside Linux.
#[cfg(not(target_os = "linux"))]
pub fn spawn(_events: async_channel::Sender<super::keys::Input>, _layout: Layout) -> Option<Listener> {
    None
}
