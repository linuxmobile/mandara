//! The brightness every screen was last set to, remembered across shell
//! restarts, reboots and sleep: many panels and monitors reset when they
//! lose power. Only levels the shell itself wrote are recorded (a read
//! never is), so a monitor that comes back at its own default can't
//! overwrite the value to restore. Writes are coalesced on a saver thread
//! (a slider drag changes the level many times a second), and restoring
//! puts the saved levels back at shell start and after waking.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use gpui::App;
use serde::{Deserialize, Serialize};

/// How long the saver waits after the last change: a slider drag writes
/// once at the end instead of once per pointer event.
const SAVE_DELAY: Duration = Duration::from_secs(1);
/// Percent per whole.
const PERCENT: f32 = 100.0;
/// Waits between restore attempts, for monitors still waking.
const RESTORE_RETRY: Duration = Duration::from_secs(2);
/// Attempts cover a monitor whose DDC/CI comes up several seconds after
/// wake or shell start.
const RESTORE_TRIES: u32 = 15;

/// The last level of every screen (`0..=1`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Levels {
    /// The machine's own panel backlight.
    pub builtin: Option<f32>,
    /// External monitors by connector (`HDMI-A-1`).
    pub monitors: BTreeMap<String, f32>,
}

impl Levels {
    fn path() -> PathBuf {
        mandara_config::paths::state_dir().join("brightness.toml")
    }

    /// The remembered levels; empty when nothing was ever set.
    pub fn load() -> Self {
        std::fs::read_to_string(Self::path()).ok().and_then(|text| toml::from_str(&text).ok()).unwrap_or_default()
    }

    fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent()
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            tracing::debug!("brightness memory: {e}");
            return;
        }
        let Ok(text) = toml::to_string_pretty(self) else { return };
        let tmp = path.with_extension("toml.tmp");
        if let Err(e) = std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &path)) {
            tracing::debug!("brightness memory: {e}");
        }
    }
}

/// What every screen was last set to, shared by the UI thread, the DDC
/// workers and the saver.
fn levels() -> &'static Mutex<Levels> {
    static LEVELS: OnceLock<Mutex<Levels>> = OnceLock::new();
    LEVELS.get_or_init(|| Mutex::new(Levels::load()))
}

/// Wakes the saver; one pending wake covers any number of changes.
fn save_soon() {
    static WAKE: OnceLock<async_channel::Sender<()>> = OnceLock::new();
    let wake = WAKE.get_or_init(|| {
        let (tx, rx) = async_channel::bounded(1);
        let spawned = std::thread::Builder::new().name("mandara-brightness-save".into()).spawn(move || {
            while rx.recv_blocking().is_ok() {
                std::thread::sleep(SAVE_DELAY);
                // Everything that came in while waiting goes out together.
                while rx.try_recv().is_ok() {}
                let snapshot = levels().lock().map(|levels| levels.clone()).unwrap_or_default();
                snapshot.save();
            }
        });
        if let Err(e) = spawned {
            tracing::debug!("brightness memory: {e}");
        }
        tx
    });
    let _ = wake.try_send(());
}

/// Records the panel backlight level (`0..=1`).
pub fn note_builtin(level: f32) {
    if let Ok(mut levels) = levels().lock() {
        levels.builtin = Some(level.clamp(0.0, 1.0));
    }
    save_soon();
}

/// Records one external monitor's level (`0..=1`).
pub fn note_monitor(connector: &str, level: f32) {
    if let Ok(mut levels) = levels().lock() {
        levels.monitors.insert(connector.to_string(), level.clamp(0.0, 1.0));
    }
    save_soon();
}

/// Writes the saved level to every monitor that answered and drops the
/// ones the hardware took; connectors that didn't answer stay pending.
fn restore_monitors(
    pending: &mut BTreeMap<String, f32>,
    min: u32,
    monitors: &[mandara_services::ddc::DdcMonitor],
    mut set: impl FnMut(&str, f64, u32) -> Result<u32, String>,
) {
    for monitor in monitors {
        let Some(level) = pending.get(&monitor.connector).copied() else { continue };
        let percent = f64::from(level) * f64::from(PERCENT);
        if set(&monitor.connector, percent, min).is_ok() {
            pending.remove(&monitor.connector);
        }
    }
}

/// Puts every screen back to its remembered level: at shell start and after
/// waking. Runs only when `[displays.brightness] remember` is on, and writes
/// only what the shell remembered.
pub fn restore(cx: &mut App) {
    let brightness = crate::state::config(cx).read(cx).snapshot().displays.brightness.clone();
    if !brightness.remember {
        return;
    }
    let saved = levels().lock().map(|levels| levels.clone()).unwrap_or_default();
    if saved.builtin.is_none() && saved.monitors.is_empty() {
        return;
    }
    if let Some(level) = saved.builtin
        && let Some(device) = mandara_services::backlight::primary()
    {
        let raw = device.raw_for(level);
        crate::osd::note_backlight(raw as f32 / device.max.max(1) as f32);
        let _ = mandara_services::backlight::set_brightness(&device.name, raw);
    }
    if !brightness.ddc || saved.monitors.is_empty() {
        return;
    }
    let min = brightness.floor_percent();
    let mut pending = saved.monitors;
    let spawned = std::thread::Builder::new().name("mandara-brightness-restore".into()).spawn(move || {
        for attempt in 0..RESTORE_TRIES {
            if attempt > 0 {
                std::thread::sleep(RESTORE_RETRY);
            }
            let monitors = mandara_services::ddc::monitors();
            restore_monitors(&mut pending, min, &monitors, mandara_services::ddc::set_percent);
            if pending.is_empty() {
                break;
            }
        }
        if !pending.is_empty() {
            let left: Vec<&str> = pending.keys().map(String::as_str).collect();
            tracing::debug!("brightness memory: couldn't restore {}", left.join(", "));
        }
    });
    if let Err(e) = spawned {
        tracing::debug!("brightness memory: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_round_trip_through_toml() {
        let levels = Levels { builtin: Some(0.8), monitors: [("HDMI-A-1".to_string(), 0.15), ("DP-2".to_string(), 0.5)].into() };
        let text = toml::to_string_pretty(&levels).unwrap();
        assert_eq!(toml::from_str::<Levels>(&text).unwrap(), levels);
    }

    #[test]
    fn an_empty_file_restores_nothing() {
        assert_eq!(toml::from_str::<Levels>("").unwrap(), Levels::default());
        assert!(Levels::default().builtin.is_none() && Levels::default().monitors.is_empty());
    }

    fn monitor(connector: &str) -> mandara_services::ddc::DdcMonitor {
        mandara_services::ddc::DdcMonitor { connector: connector.into(), place: String::new(), bus: 3, brightness: 50, max: 100 }
    }

    #[test]
    fn restore_keeps_monitors_that_did_not_answer_pending() {
        let mut pending = [("HDMI-A-1".to_string(), 0.15)].into();
        let mut writes = Vec::new();
        restore_monitors(&mut pending, 1, &[], |connector, percent, min| {
            writes.push((connector.to_string(), percent, min));
            Ok(percent.round() as u32)
        });
        assert_eq!(pending.get("HDMI-A-1"), Some(&0.15), "an empty scan must not count as restored");
        assert!(writes.is_empty());

        restore_monitors(&mut pending, 1, &[monitor("HDMI-A-1"), monitor("DP-1")], |connector, percent, min| {
            writes.push((connector.to_string(), percent, min));
            Ok(percent.round() as u32)
        });
        assert!(pending.is_empty());
        assert_eq!(writes.len(), 1);
        assert_eq!((writes[0].0.as_str(), writes[0].2), ("HDMI-A-1", 1));
        assert!((writes[0].1 - 15.0).abs() < 1e-4, "{}", writes[0].1);
    }

    #[test]
    fn restore_retries_a_monitor_that_refused_the_write() {
        let mut pending = [("HDMI-A-1".to_string(), 0.15)].into();
        restore_monitors(&mut pending, 1, &[monitor("HDMI-A-1")], |_, _, _| Err("not awake".into()));
        assert_eq!(pending.get("HDMI-A-1"), Some(&0.15));
        restore_monitors(&mut pending, 1, &[monitor("HDMI-A-1")], |_, _, _| Ok(15));
        assert!(pending.is_empty());
    }
}
