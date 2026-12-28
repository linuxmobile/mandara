//! Plugin lifecycle in the running shell: switching plugins on and off,
//! removing and restoring built-ins (rules in
//! [`mandara_plugins::lifecycle`]), refusing commands of off plugins, and
//! stopping the background work an off plugin owns.
//!
//! What stops where:
//! * bar items, panels and sidebar cards: the shell instantiates only
//!   enabled plugins, so their views, timers and the shared pollers they
//!   hold (containers, updates, services, drives, power, net speed…) end
//!   with the last instance;
//! * clipboard history and the CPU / memory sampler: [`crate::hub`];
//! * weather requests: `hub::ensure_weather`;
//! * privacy monitor: `alerts::configure_privacy`;
//! * tray host, soundscapes playback and the Pomodoro timer: [`sync`] here;
//! * screen-time tracking and the dock check the registry themselves.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::App;
use mandara_i18n::{t, tf};
use mandara_plugins::{CommandGate, PluginOrigin, PluginRegistry};

use crate::state::{config, update_config};

mod switches;
use switches::Switches;

/// What to do with a plugin.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Enable,
    Disable,
    /// Built-ins only: off and out of every layout, until restored.
    Remove,
    Restore,
}

/// Whether plugin `id` is on under the live config.
pub fn is_on(id: &str, cx: &App) -> bool {
    let Some(registry) = cx.try_global::<PluginRegistry>() else { return true };
    registry.is_enabled(id, &config(cx).read(cx).get().plugins)
}

/// Why commands of plugin `owner` can't run now (it is off or removed), or
/// `None` when they can (on, or not a plugin: `core`, `lock`, …).
pub fn off_reason(owner: &str, cx: &App) -> Option<String> {
    let registry = cx.try_global::<PluginRegistry>()?;
    let manifest = &registry.get(owner)?.manifest;
    let plugins = &config(cx).read(cx).get().plugins;
    if registry.is_enabled(owner, plugins) {
        return None;
    }
    let name = manifest.display_name();
    Some(if plugins.is_removed(owner) {
        tf("{plugin} was removed. Restore it in Studio → Plugins or with `mandara msg plugins restore {id}`", &[("plugin", &name), ("id", &owner)])
    } else {
        tf("{plugin} is off. Turn it on in Studio → Plugins or with `mandara msg plugins enable {id}`", &[("plugin", &name), ("id", &owner)])
    })
}

/// Applies `action` to plugin `id` and writes the config (the shell
/// follows live). Unknown ids may still be switched on or off (a
/// third-party plugin that isn't loaded yet); removing and restoring are
/// for built-in plugins.
pub fn apply(id: &str, action: Action, cx: &mut App) -> Result<(), String> {
    let manifest = cx.try_global::<PluginRegistry>().and_then(|r| r.get(id)).map(|f| f.manifest.clone());
    let (name, zone, builtin) = match &manifest {
        Some(m) => (m.display_name(), m.zone, m.origin == PluginOrigin::Builtin),
        None => (id.to_string(), None, false),
    };
    if matches!(action, Action::Remove | Action::Restore) && !builtin {
        return Err(if manifest.is_some() {
            t("Only Mandara's own plugins are removed this way; uninstall third-party plugins from their page in Studio → Plugins").to_string()
        } else {
            tf("No Mandara plugin `{id}`; see `mandara msg plugins list`", &[("id", &id)])
        });
    }
    let mut result = Ok(());
    update_config(cx, |c| {
        result = match action {
            Action::Enable => mandara_plugins::lifecycle::set_enabled(c, id, &name, true, zone),
            Action::Disable => mandara_plugins::lifecycle::set_enabled(c, id, &name, false, zone),
            Action::Remove => mandara_plugins::lifecycle::remove(c, id, &name),
            Action::Restore => {
                mandara_plugins::lifecycle::restore(c, id, zone);
                Ok(())
            }
        };
    });
    result
}

/// Installs the command gate and starts following plugin switches.
pub fn init(cx: &mut App) {
    cx.set_global(CommandGate(Rc::new(off_reason)));
    sync(cx);
    cx.observe(&config(cx), |_, cx| sync(cx)).detach();
    // Clean up a PipeWire filter left by a crashed shell unless this start
    // already claimed it through the equalizer switch.
    super::equalizer::startup(cx);
    // Radio's player lives outside its views, and a sidebar card is built
    // only when its tab first shows.
    super::radio::resume_at_startup(cx);
}

thread_local! {
    /// The plugin switches [`sync`] last acted on.
    static LAST: RefCell<Switches> = const { RefCell::new(Switches::new()) };
}

/// Stops what an off plugin owns outside its views. Runs on every config
/// change; returns at once unless the plugin switches moved.
fn sync(cx: &mut App) {
    super::ci::sync_bar(cx);
    // The equalizer follows both its plugin switch and its own settings.
    super::equalizer::sync(cx);
    if !is_on(super::backups::ID, cx) { super::backups::stop(); }
    if !is_on(super::app_permissions::ID, cx) { super::app_permissions::stop(); }
    // Stash follows its settings (shake level) on every config change.
    if is_on(super::stash::ID, cx) {
        super::stash::start(cx);
    }
    let changed = {
        let store = config(cx);
        let current = store.read(cx);
        LAST.with(|last| last.borrow_mut().changed(&current.get().plugins))
    };
    if !changed {
        return;
    }
    for (id, stop) in [
        (super::reddit::ID, super::reddit::stop as fn()),
        (super::home_assistant::ID, super::home_assistant::stop as fn()),
        (super::local_ai::ID, super::local_ai::stop as fn()),
        (super::phone_connect::ID, super::phone_connect::stop as fn()),
    ] {
        if !is_on(id, cx) { stop(); }
    }
    if !is_on(super::feeds::ID, cx) {
        super::feeds::stop(cx);
    }
    if !is_on(super::stash::ID, cx) {
        super::stash::stop(cx);
    }
    if !is_on(super::tray::ID, cx) {
        super::tray::stop(cx);
    }
    if !is_on(super::bubble::ID, cx) {
        super::bubble::stop(cx);
    }
    if is_on(super::keystroke::ID, cx) {
        super::keystroke::start(cx);
    } else {
        super::keystroke::stop(cx);
    }
    let services_started = crate::hub::try_hub(cx).is_some();
    if !is_on(crate::osd::ID, cx) {
        crate::osd::stop(cx);
    } else if services_started {
        crate::osd::resume(cx);
    }
    if !is_on(crate::powerctl::hooks::ID, cx) {
        crate::powerctl::hooks::stop(cx);
    } else if services_started {
        crate::powerctl::hooks::resume(cx);
    }
    if !is_on(super::displays::ID, cx) {
        super::displays::stop(cx);
    } else if services_started {
        super::displays::ensure_hotplug(cx);
    }
    if !is_on(super::soundscapes::ID, cx) {
        super::soundscapes::stop();
    }
    if !is_on(crate::productivity::POMODORO_ID, cx)
        && let Some(p) = cx.try_global::<crate::productivity::GlobalProductivity>().map(|g| g.0.clone())
    {
        p.update(cx, |p, cx| {
            if p.pomodoro.running() {
                p.pause();
                cx.notify();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use mandara_config::ShellConfig;
    use mandara_plugins::{PluginOrigin, PluginRegistry};

    fn registry() -> PluginRegistry {
        let mut r = PluginRegistry::default();
        super::super::register_builtin(&mut r);
        r
    }

    /// The built-ins that ship switched off (README: "ship switched off").
    const OPT_IN: &[&str] = &[
        "app-installer",
        "app-permissions",
        "authenticator",
        "backups",
        "boot-look",
        "breaks",
        "bubble",
        "ci",
        "color-picker",
        "containers",
        "crashes",
        "cursors",
        "dock",
        "drives",
        "equalizer",
        "feeds",
        "fetch",
        "git-repos",
        "home-assistant",
        "icon-themes",
        "keybinds",
        "keystroke",
        "local-ai",
        "mini-stats",
        "net-speed",
        "notes",
        "opencode-go",
        "phone-connect",
        "pomodoro",
        "ports",
        "presentation",
        "privacy",
        "processes",
        "progress",
        "radio",
        "reddit",
        "screen-time",
        "services",
        "share",
        "sound-themes",
        "soundscapes",
        "stash",
        "tailscale",
        "taskbar",
        "todo",
        "translator",
        "updates",
        "uptime",
        "wallhaven",
        "wallpaper-generator",
        "world-clock",
    ];

    /// What a fresh install shows: the bar essentials, quick settings,
    /// media, weather, wallpaper, screenshot and clipboard; and the desktop
    /// widget plugins (they draw nothing until a widget is placed, and the
    /// widgets people already have must keep showing).
    const ON_BY_DEFAULT: &[&str] = &[
        "active-window",
        "audio",
        "automations",
        "bluetooth",
        "brightness",
        "clipboard",
        "clock",
        "date-time",
        "default-apps",
        "desktop-calendar",
        "desktop-clocks",
        "desktop-countdown",
        "desktop-info",
        "desktop-now-playing",
        "desktop-productivity",
        "desktop-weather",
        "desktop-world-clock",
        "displays",
        "input-devices",
        "keyboard-layout",
        "language",
        "launcher",
        "maintenance",
        "media",
        "motion",
        "network",
        "notifications",
        "osd",
        "performance",
        "power",
        "privacy-center",
        "profiles",
        "quick-settings",
        "resources",
        "screenshot",
        "session",
        "shortcuts",
        "tray",
        "typography",
        "users",
        "wallpaper",
        "weather",
        "window-switcher",
        "workspaces",
    ];

    #[test]
    fn opt_in_builtins_are_off_by_default() {
        let r = registry();
        let mut off: Vec<&str> = r.manifests().filter(|m| m.origin == PluginOrigin::Builtin && !m.enabled_by_default).map(|m| m.id.as_str()).collect();
        off.sort_unstable();
        assert_eq!(off, OPT_IN);
        let c = ShellConfig::default();
        for id in OPT_IN {
            assert!(!r.is_enabled(id, &c.plugins), "{id} must be off in a fresh config");
            assert!(c.plugin_places(id).is_empty(), "{id} must not be in the default layout");
        }
    }

    /// Startup runs the plugin switch sync before the hub is installed; the
    /// on-screen displays and automations must not ask for it yet.
    #[test]
    fn plugin_switches_initialize_before_the_hub_is_installed() {
        let dir = tempfile::tempdir().unwrap();
        let store = mandara_config::ConfigStore::open(dir.path().join("config.toml")).unwrap();
        gpui_platform::headless().run(move |cx| {
            crate::state::init_state(store, cx);
            let mut registry = PluginRegistry::default();
            crate::plugins::register_builtin(&mut registry);
            cx.set_global(registry);
            cx.spawn(async move |cx| {
                cx.update(super::init);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    }

    #[test]
    fn a_fresh_install_turns_on_exactly_the_calm_default_set() {
        let r = registry();
        let c = ShellConfig::default();
        let mut on: Vec<&str> = r.manifests().filter(|m| m.origin == PluginOrigin::Builtin && m.id != super::super::compositor::ID && r.is_enabled(&m.id, &c.plugins)).map(|m| m.id.as_str()).collect();
        on.sort_unstable();
        assert_eq!(on, ON_BY_DEFAULT);
        // Every plugin the default bar and sidebar show is on.
        for lane in mandara_config::LayoutLane::ALL {
            for id in c.layout_lane(lane) {
                assert!(r.is_enabled(id, &c.plugins), "{id} is in the default layout but off");
            }
        }
    }

    #[test]
    fn plugins_switched_off_by_default_since_0_2_stay_on_in_older_configs() {
        let r = registry();
        // The upgrade's list names real built-ins that now ship switched off.
        for (id, why) in mandara_config::upgrade::OPT_IN_SINCE_V1 {
            assert!(OPT_IN.contains(id), "{id} is in the upgrade list but ships on");
            assert!(!why.is_empty());
        }
        // A 0.1 config: its plugins table has no defaults version.
        let mut old: ShellConfig = toml::from_str("[plugins]\nenabled = [\"dock\"]\n").unwrap();
        mandara_config::upgrade::upgrade(&mut old);
        for (id, _) in mandara_config::upgrade::OPT_IN_SINCE_V1 {
            assert!(r.is_enabled(id, &old.plugins), "{id} was on under the old defaults and must stay on");
        }
        assert!(r.is_enabled("wallhaven", &old.plugins), "Wallhaven browsing was on by default");
        assert!(!r.is_enabled("cursors", &old.plugins), "no cursor was set");
        for id in ON_BY_DEFAULT {
            assert!(r.is_enabled(id, &old.plugins), "{id}");
        }
    }

    #[test]
    fn every_essential_plugin_is_a_registered_builtin() {
        let r = registry();
        for (id, why) in mandara_plugins::lifecycle::ESSENTIAL {
            let m = &r.get(id).unwrap_or_else(|| panic!("{id} is not registered")).manifest;
            assert_eq!(m.origin, PluginOrigin::Builtin, "{id}");
            assert!(!why.is_empty());
            let mut c = ShellConfig::default();
            c.plugins.disabled.push(id.to_string());
            assert!(r.is_enabled(id, &c.plugins), "{id} stays on");
        }
    }

    #[test]
    fn commands_of_off_plugins_say_so_and_core_commands_run() {
        // The gate's verdict depends only on the registry and the config.
        let r = registry();
        let mut c = ShellConfig::default();
        let feeds = r.commands.all().iter().find(|s| s.path == "feeds refresh").expect("feeds refresh");
        assert!(!feeds.works_when_off && !r.is_enabled(&feeds.owner, &c.plugins), "feeds off: `feeds refresh` is refused");
        let dock = r.commands.all().iter().find(|s| s.path == "dock").expect("dock");
        assert!(dock.works_when_off, "`dock on` must work while the dock is off");
        c.plugins.enabled.push("feeds".into());
        assert!(r.is_enabled(&feeds.owner, &c.plugins));
        // `core` and other non-plugin owners are never gated.
        assert!(r.commands.all().iter().filter(|s| s.owner == "core").all(|s| r.get(&s.owner).is_none()));
    }
}
