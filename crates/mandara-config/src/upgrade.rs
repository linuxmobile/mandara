//! Upgrading configs written under older defaults.
//!
//! Mandara's rule is that a user's setup stays as they left it: changing a
//! default only affects new installs. Two tables carry the version of the
//! defaults they were written for, and a config from before that version is
//! brought forward here, on every load, before anything reads it:
//!
//! * **`[plugins] defaults_version`** — 0.1 shipped almost every built-in
//!   switched on. Since version 1 the heavier and niche ones
//!   ([`OPT_IN_SINCE_V1`]) ship switched off, and Wallhaven browsing and
//!   cursor themes became the opt-in `wallhaven` and `cursors` plugins. An
//!   older config gets each of those plugins it still had on written into
//!   `enabled`, so nothing it showed goes away: Wallhaven when
//!   `wallpaper.wallhaven` was on, cursors when any cursor setting was set.
//! * **`[integrations] version`** — 0.1 themed most external apps by
//!   default. Since version 1 every app is off until switched on. A table
//!   still exactly at the 0.1 defaults was never touched by its user, so its
//!   apps are recorded as off: nothing new is written to them, and the files
//!   Mandara wrote back then are left as they are (no surprise rewrite of
//!   the user's files on upgrade; turning an app on and off again takes its
//!   theme back). A table the user changed keeps every value. Compositor
//!   borders live in Mandara's own drop-in, so they keep their value.
//!
//! * **`[compositor] keybinds_version`** — the volume keys shipped first;
//!   the brightness keys and (version 1) the media keys came later, but a
//!   saved key list never grew, so existing installs never got them. An
//!   older list gets every hardware key it lacks (by key and modifiers);
//!   chords the user's own compositor config binds are still skipped when
//!   the drop-in is written.
//!
//! * **`[desktop.widgets] version`** — before version 1 widgets were set
//!   in the display face. Since then each widget has its own numerals,
//!   calendar and font (the widgets font by default). An older list gets
//!   explicit values ([`crate::desktop_widgets::upgrade`]); the removed
//!   Eastern Arabic numerals and Hijri calendars read as Western and
//!   Gregorian.
//! * **The `wallpaper-depth` plugin** — removed with the depth effect.
//!   Its config keys (`wallpaper.depth_effect`, `[wallpaper.depth]`,
//!   the pre-0.5 `wallpaper.depth_mask`) and the widgets' old
//!   `place.depth` are no longer in the schema, so they are ignored on
//!   load and never written back; the plugin's id is also taken out of
//!   the `[plugins]` lists.
//!
//! * **`[dock] pins_version`** — before version 1 the dock's launcher
//!   button sat fixed at its start (or, with `launcher_at_end`, its end),
//!   on unless `launcher_button = false`. It is now an entry of `pinned`
//!   ([`crate::dock::LAUNCHER_PIN`]) that moves like a pinned app. An older
//!   table gets the button pinned first, or after the pinned apps when it
//!   was at the end, and loses the old keys.
//!
//! * **`[bar] style_items`** — a bar style picked while keeping your items
//!   used to leave them as they were: a style with a rail showed the
//!   workspaces (and anything else the rail holds) on the rail and the bar
//!   at once, and System monitor came without its meters. A config with a
//!   style and no `settled` record gets its items fitted the way picking
//!   the style does now ([`crate::bar_styles::upgrade`]), recorded so
//!   picking another preset puts them back.
//!
//! The upgrade is idempotent and runs in memory; the next write persists it.

use crate::ShellConfig;

/// The `[plugins]` defaults this build ships (see the module docs).
pub const PLUGIN_DEFAULTS_VERSION: u32 = 1;
/// The `[integrations]` defaults this build ships.
pub const INTEGRATIONS_VERSION: u32 = 1;
/// The key defaults this build ships: 1 added the hardware keys, 2 Alt+V
/// for the clipboard and the Print keys for screenshots, 3 Super+Shift+B
/// for the bubble chat, 4 Super+Shift+K for the keystroke visualizer (moved
/// to Super+Alt+K in 5: window managers own Super+Shift+K).
pub const KEYBIND_DEFAULTS_VERSION: u32 = 5;
/// The window-rule defaults this build ships: 1 floats the Fetch poster
/// window (`org.mandara.fetch`), as Studio has always floated.
pub const WINDOW_RULES_VERSION: u32 = 1;
/// The lock screen look defaults this build ships.
pub const LOCK_LOOK_VERSION: u32 = 1;
/// The dock pin defaults this build ships: 1 keeps the launcher button in
/// `pinned`.
pub const DOCK_PINS_VERSION: u32 = 1;

/// Built-ins that were on by default before version 1 and ship switched off
/// since, each with the reason.
pub const OPT_IN_SINCE_V1: &[(&str, &str)] = &[
    ("app-installer", "a drop target for app packages, mostly used with the dock"),
    ("authenticator", "two-factor codes: wanted by some, kept in the keyring"),
    ("color-picker", "a designer's tool"),
    ("containers", "polls Docker and Podman"),
    ("drives", "watches mounts and removable drives"),
    ("net-speed", "samples network counters continuously"),
    ("notes", "a productivity card"),
    ("pomodoro", "a productivity card"),
    ("privacy", "keeps a monitor of microphone, camera and screen use running"),
    ("processes", "a process hunter for power users"),
    ("services", "systemd unit management for power users"),
    ("soundscapes", "an ambient sound synthesizer"),
    ("todo", "a productivity card"),
    ("updates", "checks package managers in the background"),
    ("world-clock", "a niche info card"),
];

/// The Wallhaven plugin's id (online wallpapers in the picker).
pub const WALLHAVEN_ID: &str = "wallhaven";
/// The cursor themes plugin's id (Studio → Themes → Cursor, `cursor …`).
pub const CURSORS_ID: &str = "cursors";
/// The icon themes plugin's id (Studio → Themes → Icons, `icons …`).
pub const ICONS_ID: &str = "icon-themes";
/// The sound themes plugin's id (Studio → Themes → Sounds, `sound …`).
pub const SOUND_THEMES_ID: &str = "sound-themes";
/// The removed wallpaper depth plugin's id (dropped from saved lists).
const DEPTH_PLUGIN_ID: &str = "wallpaper-depth";

fn push_unique(list: &mut Vec<String>, id: &str) {
    if !list.iter().any(|x| x == id) {
        list.push(id.to_string());
    }
}

/// Brings `cfg` forward to the current defaults versions. Returns whether
/// anything changed.
pub fn upgrade(cfg: &mut ShellConfig) -> bool {
    let mut changed = upgrade_plugins(cfg);
    changed |= upgrade_integrations(cfg);
    changed |= upgrade_keybinds(cfg);
    changed |= upgrade_window_rules(cfg);
    changed |= upgrade_lock_look(cfg);
    changed |= crate::desktop_widgets::upgrade(&mut cfg.desktop.widgets);
    changed |= drop_depth_plugin(cfg);
    changed |= cfg.dock.upgrade_launcher_button();
    changed |= crate::bar_styles::upgrade(cfg);
    changed
}

/// The removed `wallpaper-depth` plugin (with the depth effect) out of
/// the `[plugins]` lists. Its settings keys are gone from the schema, so
/// a config that still carries them loads without them and the next
/// write drops them for good.
fn drop_depth_plugin(cfg: &mut ShellConfig) -> bool {
    let p = &mut cfg.plugins;
    let before = (p.enabled.len(), p.disabled.len(), p.removed.len(), p.removed_places.len(), p.settings.len());
    p.enabled.retain(|id| id != DEPTH_PLUGIN_ID);
    p.disabled.retain(|id| id != DEPTH_PLUGIN_ID);
    p.removed.retain(|id| id != DEPTH_PLUGIN_ID);
    p.removed_places.retain(|id, _| id != DEPTH_PLUGIN_ID);
    p.settings.retain(|id, _| id != DEPTH_PLUGIN_ID);
    before != (p.enabled.len(), p.disabled.len(), p.removed.len(), p.removed_places.len(), p.settings.len())
}

/// The lock screen blurred and darkened the wallpaper beyond recognition
/// by default; a `[lock]` still at those old defaults gets the lighter
/// ones. Values the user chose stay.
fn upgrade_lock_look(cfg: &mut ShellConfig) -> bool {
    use crate::desktop::defaults::{LOCK_BLUR_PX, LOCK_BLUR_PX_V0, LOCK_DIM, LOCK_DIM_V0};
    let lock = &mut cfg.lock;
    if lock.look_version >= LOCK_LOOK_VERSION {
        return false;
    }
    if (lock.blur - LOCK_BLUR_PX_V0).abs() < 0.01 && (lock.dim - LOCK_DIM_V0).abs() < 0.001 {
        lock.blur = LOCK_BLUR_PX;
        lock.dim = LOCK_DIM;
    }
    lock.look_version = LOCK_LOOK_VERSION;
    true
}

/// Adds the hardware keys (media, brightness, volume) an older key list
/// lacks.
fn upgrade_keybinds(cfg: &mut ShellConfig) -> bool {
    let c = &mut cfg.compositor;
    if c.keybinds_version >= KEYBIND_DEFAULTS_VERSION {
        return false;
    }
    // Version 4's Super+Shift+K collided with a common window-manager bind;
    // 5 moves it. Drop it when it is still the default, untouched.
    if c.keybinds_version == 4 {
        use crate::compositor::{BindAction, Keybind};
        let old = Keybind::new(&["super", "shift"], "k", BindAction::Mandara("keystroke toggle".into()));
        c.keybinds.retain(|bind| bind.chord() != old.chord() || bind.action != old.action);
    }
    let mut new = if c.keybinds_version < 1 { crate::compositor::hardware_keybinds() } else { Vec::new() };
    new.extend(crate::compositor::added_keybinds().into_iter().filter(|(since, _)| *since > c.keybinds_version).map(|(_, bind)| bind));
    for bind in new {
        if !c.keybinds.iter().any(|b| b.chord() == bind.chord()) {
            c.keybinds.push(bind);
        }
    }
    c.keybinds_version = KEYBIND_DEFAULTS_VERSION;
    true
}

/// Adds the Fetch float rule an older rule list lacks (Studio's rule
/// has been a default since the beginning; Fetch's arrived with it).
fn upgrade_window_rules(cfg: &mut ShellConfig) -> bool {
    let c = &mut cfg.compositor;
    if c.rules_version >= WINDOW_RULES_VERSION {
        return false;
    }
    let fetch_rule = "^org\\.mandara\\.fetch$";
    if !c.window_rules.iter().any(|r| r.app_id.as_deref() == Some(fetch_rule)) {
        c.window_rules.push(crate::compositor::WindowRule { app_id: Some(fetch_rule.into()), floating: Some(true), ..Default::default() });
    }
    c.rules_version = WINDOW_RULES_VERSION;
    true
}

/// Keeps on what an older config had on under the old plugin defaults.
fn upgrade_plugins(cfg: &mut ShellConfig) -> bool {
    let legacy_wallhaven = cfg.wallpaper.wallhaven.take();
    if cfg.plugins.defaults_version >= PLUGIN_DEFAULTS_VERSION {
        return legacy_wallhaven.is_some();
    }
    let plugins = &mut cfg.plugins;
    let kept_on = |plugins: &crate::PluginsConfig, id: &str| !plugins.disabled.iter().any(|d| d == id) && !plugins.is_removed(id);
    for (id, _) in OPT_IN_SINCE_V1 {
        if kept_on(plugins, id) {
            push_unique(&mut plugins.enabled, id);
        }
    }
    // Wallhaven browsing was on by default.
    if legacy_wallhaven != Some(false) && kept_on(plugins, WALLHAVEN_ID) {
        push_unique(&mut plugins.enabled, WALLHAVEN_ID);
    }
    // A cursor someone picked keeps being applied.
    if cfg.compositor.input.cursor != crate::input::CursorInput::default() && kept_on(plugins, CURSORS_ID) {
        push_unique(&mut plugins.enabled, CURSORS_ID);
    }
    plugins.defaults_version = PLUGIN_DEFAULTS_VERSION;
    true
}

/// The 0.1 `[integrations]` defaults.
fn integrations_v0() -> crate::IntegrationsConfig {
    crate::IntegrationsConfig { version: 0, kvantum_apply: false, firefox: false, cava: false, tmux: false, zellij: false, spicetify: false, ..crate::IntegrationsConfig::all(true) }
}

/// Records apps that were only themed because 0.1 did so by default as off.
fn upgrade_integrations(cfg: &mut ShellConfig) -> bool {
    let i = &mut cfg.integrations;
    if i.version >= INTEGRATIONS_VERSION {
        return false;
    }
    let untouched = crate::IntegrationsConfig { version: 0, ..i.clone() } == integrations_v0();
    if untouched {
        let borders = i.compositor_borders;
        *i = crate::IntegrationsConfig { compositor_borders: borders, ..crate::IntegrationsConfig::all(false) };
    }
    i.version = INTEGRATIONS_VERSION;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `[plugins]` / `[integrations]` / `[wallpaper]` excerpt as 0.1 wrote it.
    const V0_CONFIG: &str = r#"
[wallpaper]
wallhaven = true

[integrations]
ghostty = true
gtk4 = true
qt6 = true
zed = true
fuzzel = true
btop = true
compositor_borders = true
kvantum = true
kvantum_apply = false
kitty = true
foot = true
alacritty = true
wezterm = true
helix = true
neovim = true
firefox = false
vesktop = true
kde = true

[plugins]
enabled = ["dock"]
disabled = ["notes"]
"#;

    fn load(text: &str) -> ShellConfig {
        let mut cfg: ShellConfig = toml::from_str(text).unwrap();
        upgrade(&mut cfg);
        cfg
    }

    #[test]
    fn an_old_dock_launcher_button_is_pinned_where_it_was() {
        use crate::dock::LAUNCHER_PIN;
        let mut c: ShellConfig = toml::from_str("[dock]\npinned = [\"firefox\"]\nlauncher_button = true\nlauncher_at_end = true\n").unwrap();
        assert!(upgrade(&mut c));
        assert_eq!(c.dock.pinned, ["firefox", LAUNCHER_PIN]);
        assert!(!toml::to_string(&c).unwrap().contains("launcher_button"));
        // A dock table without a pinned list keeps the default one, which
        // already has the button first.
        let mut d: ShellConfig = toml::from_str("[dock]\nlauncher_button = true\nlauncher_at_end = false\n").unwrap();
        upgrade(&mut d);
        assert_eq!(d.dock.pinned, ShellConfig::default().dock.pinned);
        assert_eq!(d.dock.pinned.iter().filter(|p| *p == LAUNCHER_PIN).count(), 1);
    }

    #[test]
    fn removed_depth_keys_and_plugin_are_dropped() {
        // A config from the depth effect's days: its keys are no longer
        // in the schema, a widget behind the subject loads in front, and
        // the upgrade takes the plugin out of the saved lists.
        let old = "[wallpaper]\ndepth_effect = false\ndepth_mask = \"off\"\n[wallpaper.depth]\nmode = \"model\"\nsplit = 0.4\n\n[plugins]\nenabled = [\"wallpaper-depth\", \"dock\"]\ndisabled = [\"wallpaper-depth\"]\nremoved = [\"wallpaper-depth\"]\n[plugins.settings.wallpaper-depth]\nfoo = 1\n\n[desktop.widgets]\nmigrated = true\n\n[[desktop.widgets.items]]\nid = \"clock-1\"\nkind = \"clock\"\nface = \"minimal\"\n[desktop.widgets.items.place]\ndepth = \"behind\"\n";
        let mut cfg: ShellConfig = toml::from_str(old).unwrap();
        assert!(upgrade(&mut cfg));
        let text = toml::to_string(&cfg).unwrap();
        for gone in ["depth_effect", "depth_mask", "wallpaper-depth", "[wallpaper.depth]", "depth = \"behind\""] {
            assert!(!text.contains(gone), "{gone} survived:\n{text}");
        }
        assert!(cfg.plugins.enabled.contains(&"dock".to_string()), "the user's other plugins stay on");
        assert!(!cfg.plugins.enabled.iter().any(|id| id == DEPTH_PLUGIN_ID));
        assert!(!upgrade(&mut cfg), "runs once");
    }

    #[test]
    fn fresh_configs_are_current_and_upgrade_to_themselves() {
        let mut cfg = ShellConfig::default();
        assert_eq!(cfg.plugins.defaults_version, PLUGIN_DEFAULTS_VERSION);
        assert_eq!(cfg.integrations.version, INTEGRATIONS_VERSION);
        assert!(cfg.plugins.enabled.is_empty(), "nothing opt-in is on in a fresh config");
        assert!(!upgrade(&mut cfg), "a fresh config needs no upgrade");
        // And a written-then-read fresh config stays current.
        let back = load(&toml::to_string(&ShellConfig::default()).unwrap());
        assert_eq!(back, ShellConfig::default());
    }

    /// Widgets written before their numerals, calendar and font were
    /// options: Western digits (the removed Eastern choice included), a
    /// Gregorian calendar (the removed Hijri choices included).
    #[test]
    fn old_widget_lists_keep_their_digits_calendars_and_faces() {
        use crate::desktop_widgets::{Calendar, FontRole, Numerals, WIDGETS_VERSION, WidgetKind};
        let old = "[desktop.widgets]\nmigrated = true\n\n[[desktop.widgets.items]]\nid = \"depth-clock\"\nkind = \"clock\"\nface = \"stacked\"\n[desktop.widgets.items.look]\nfont = \"display\"\n\n[[desktop.widgets.items]]\nid = \"clock-1\"\nkind = \"clock\"\nface = \"minimal\"\neastern_numerals = true\n\n[[desktop.widgets.items]]\nid = \"monitor-1\"\nkind = \"monitor\"\n[desktop.widgets.items.look]\nfont = \"mono\"\n";
        let cfg = load(old);
        let w = &cfg.desktop.widgets;
        assert_eq!(w.version, WIDGETS_VERSION);
        let WidgetKind::Clock(depth) = &w.items[0].kind else { panic!() };
        assert_eq!((depth.locale.numerals, depth.locale.calendar, depth.look.font), (Numerals::Western, Calendar::Gregorian, FontRole::Widgets));
        assert_eq!(depth.face, crate::desktop_widgets::ClockFace::Classic, "the removed depth-stacked face reads as classic");
        let WidgetKind::Clock(c) = &w.items[1].kind else { panic!() };
        assert_eq!((c.locale.numerals, c.locale.calendar), (Numerals::Western, Calendar::Gregorian));
        let WidgetKind::Fetch(m) = &w.items[2].kind else { panic!() };
        assert_eq!((m.locale.numerals, m.look.font), (Numerals::Auto, FontRole::Mono), "a monitor reads as the machine card, a chosen face stays");
        let text = toml::to_string(&cfg.desktop.widgets).unwrap();
        assert!(!text.contains("eastern_numerals"), "the old key isn't written back");
        // The removed spellings load as their fallbacks, never error.
        let old_spellings: crate::desktop_widgets::DesktopWidgetsConfig = toml::from_str("[[items]]\nkind = \"clock\"\nface = \"arabic\"\n[items.locale]\nnumerals = \"eastern-arabic\"\ncalendar = \"both\"\n\n[[items]]\nkind = \"clock\"\nface = \"classic\"\n[items.locale]\ncalendar = \"hijri\"\n").unwrap();
        assert_eq!(old_spellings.items[0].kind, WidgetKind::Clock(crate::desktop_widgets::ClockWidget { face: crate::desktop_widgets::ClockFace::Classic, locale: crate::desktop_widgets::TextOptions { numerals: Numerals::Western, calendar: Calendar::Gregorian, ..Default::default() }, ..Default::default() }));
        assert_eq!(old_spellings.items[1].kind.locale().map(|l| l.calendar), Some(Calendar::Gregorian));
        let mut again = cfg.clone();
        assert!(!upgrade(&mut again), "runs once");
        // New widgets follow the language and the widgets font.
        let fresh = crate::desktop_widgets::ClockWidget::default();
        assert_eq!((fresh.locale.numerals, fresh.look.font), (Numerals::Auto, FontRole::Widgets));
    }

    #[test]
    fn every_external_app_is_off_by_default() {
        let i = ShellConfig::default().integrations;
        assert!(!i.any_app() && !i.compositor_borders, "{i:?}");
        assert_eq!(i, crate::IntegrationsConfig::all(false));
    }

    #[test]
    fn the_old_lock_defaults_become_the_lighter_ones() {
        use crate::desktop::defaults::{LOCK_BLUR_PX, LOCK_DIM};
        let old: ShellConfig = toml::from_str("[lock]\nblur = 28.0\ndim = 0.35\n").unwrap();
        let mut cfg = old.clone();
        assert!(upgrade(&mut cfg));
        assert_eq!((cfg.lock.blur, cfg.lock.dim), (LOCK_BLUR_PX, LOCK_DIM));
        let mut chosen: ShellConfig = toml::from_str("[lock]\nblur = 40.0\ndim = 0.35\n").unwrap();
        upgrade(&mut chosen);
        assert_eq!((chosen.lock.blur, chosen.lock.dim), (40.0, 0.35), "your own values stay");
        assert!(!upgrade(&mut cfg), "runs once");
    }

    #[test]
    fn the_keystroke_bind_moves_off_super_shift_k() {
        use crate::compositor::{BindAction, Keybind};
        let old = Keybind::new(&["super", "shift"], "k", BindAction::Mandara("keystroke toggle".into()));
        let mut cfg = ShellConfig::default();
        cfg.compositor.keybinds = vec![old.clone()];
        cfg.compositor.keybinds_version = 4;
        assert!(upgrade(&mut cfg));
        assert!(!cfg.compositor.keybinds.contains(&old), "the colliding bind is gone");
        let new = Keybind::new(&["super", "alt"], "k", BindAction::Mandara("keystroke toggle".into()));
        assert!(cfg.compositor.keybinds.contains(&new), "the new chord is added");
    }

    /// Issue #13: an install from before the media and brightness keys gets
    /// them added once; keys it already binds keep their action.
    #[test]
    fn older_key_lists_get_the_hardware_keys() {
        use crate::compositor::{BindAction, Keybind};
        let mut cfg = ShellConfig::default();
        let own_play = Keybind::new(&[], "XF86AudioPlay", BindAction::Mandara("media next".into()));
        cfg.compositor.keybinds = vec![Keybind::new(&["super"], "space", BindAction::Mandara("launcher toggle".into())), own_play.clone()];
        cfg.compositor.keybinds_version = 0;
        assert!(upgrade(&mut cfg));
        let keys: Vec<&str> = cfg.compositor.keybinds.iter().map(|b| b.key.as_str()).collect();
        for key in ["XF86AudioNext", "XF86AudioPrev", "XF86MonBrightnessUp", "XF86MonBrightnessDown", "XF86AudioMute", "XF86AudioRaiseVolume"] {
            assert!(keys.contains(&key), "{key} missing from {keys:?}");
        }
        assert_eq!(cfg.compositor.keybinds.iter().filter(|b| b.key == "XF86AudioPlay").collect::<Vec<_>>(), [&own_play], "your own binding stays");
        assert_eq!(cfg.compositor.keybinds_version, KEYBIND_DEFAULTS_VERSION);
        let after = cfg.compositor.keybinds.len();
        assert!(!upgrade(&mut cfg) && cfg.compositor.keybinds.len() == after, "runs once");
        // A file without the field reads as version 0.
        let old: ShellConfig = toml::from_str("[compositor]\nmanage = true\n").unwrap();
        assert_eq!(old.compositor.keybinds_version, 0);
    }

    /// A rule list written before Fetch existed gains its float rule
    /// once; a hand-written rule for the same window is kept, not doubled.
    #[test]
    fn older_rule_lists_get_the_fetch_float_rule() {
        let mut cfg = ShellConfig::default();
        cfg.compositor.window_rules.retain(|r| r.app_id.as_deref() != Some("^org\\.mandara\\.fetch$"));
        cfg.compositor.rules_version = 0;
        assert!(upgrade_window_rules(&mut cfg));
        assert_eq!(cfg.compositor.rules_version, WINDOW_RULES_VERSION);
        assert_eq!(cfg.compositor.window_rules.iter().filter(|r| r.app_id.as_deref() == Some("^org\\.mandara\\.fetch$")).count(), 1);
        assert!(!upgrade_window_rules(&mut cfg), "runs once");
        // A file without the field reads as version 0.
        let old: ShellConfig = toml::from_str("[compositor]\nmanage = true\n").unwrap();
        assert_eq!(old.compositor.rules_version, 0);
    }

    /// Alt+V opens the clipboard on configs from before it was a default,
    /// unless Alt+V already does something else there.
    #[test]
    fn older_key_lists_get_alt_v_for_the_clipboard() {
        use crate::compositor::{BindAction, Keybind};
        let clipboard = |b: &Keybind| b.chord() == "alt+v" && b.action == BindAction::Mandara("panel toggle clipboard".into());
        let mut cfg = ShellConfig::default();
        cfg.compositor.keybinds.retain(|b| !clipboard(b));
        cfg.compositor.keybinds_version = 1;
        assert!(upgrade(&mut cfg));
        assert_eq!(cfg.compositor.keybinds.iter().filter(|b| clipboard(b)).count(), 1);
        assert!(!cfg.compositor.keybinds.iter().any(|b| b.key == "XF86AudioPlay" && b.chord() != "xf86audioplay"), "version 1 isn't given the hardware keys twice");
        let mut taken = ShellConfig::default();
        let own = Keybind::new(&["alt"], "v", BindAction::Spawn("my-clipboard".into()));
        taken.compositor.keybinds = vec![own.clone()];
        taken.compositor.keybinds_version = 1;
        upgrade(&mut taken);
        let alt_v: Vec<&Keybind> = taken.compositor.keybinds.iter().filter(|b| b.chord() == "alt+v").collect();
        assert_eq!(alt_v, [&own], "your own Alt+V stays, and no second one is added");
        assert!(taken.compositor.keybinds.iter().any(|b| b.key == "Print" && b.mods.is_empty()), "the Print keys still arrive");
    }

    #[test]
    fn old_configs_keep_the_plugins_they_had_on() {
        let cfg = load(V0_CONFIG);
        assert_eq!(cfg.plugins.defaults_version, PLUGIN_DEFAULTS_VERSION);
        for (id, _) in OPT_IN_SINCE_V1 {
            let on = cfg.plugins.opted_in(id);
            assert_eq!(on, *id != "notes", "{id}: kept on unless the user had switched it off");
        }
        assert!(cfg.plugins.opted_in("dock"), "the user's own choices stay");
        assert!(cfg.plugins.opted_in(WALLHAVEN_ID), "Wallhaven was on: the plugin is on");
        assert!(!cfg.plugins.opted_in(CURSORS_ID), "no cursor was set: cursors stay off");
        assert_eq!(cfg.wallpaper.wallhaven, None, "the old key is consumed");
        // Idempotent.
        let mut again = cfg.clone();
        assert!(!upgrade(&mut again));
        assert_eq!(again, cfg);
    }

    #[test]
    fn wallhaven_off_stays_off_and_a_chosen_cursor_turns_cursors_on() {
        let text = V0_CONFIG.replace("wallhaven = true", "wallhaven = false") + "\n[compositor.input.cursor]\ntheme = \"Bibata-Modern-Ice\"\n";
        let cfg = load(&text);
        assert!(!cfg.plugins.opted_in(WALLHAVEN_ID));
        assert!(cfg.plugins.opted_in(CURSORS_ID));
        // A removed plugin is never brought back.
        let removed = load(&V0_CONFIG.replace("disabled = [\"notes\"]", "disabled = [\"todo\"]\nremoved = [\"todo\"]"));
        assert!(!removed.plugins.opted_in("todo") && !removed.plugins.enabled.iter().any(|e| e == "todo"));
    }

    #[test]
    fn untouched_old_integrations_are_recorded_off_and_changed_ones_kept() {
        let cfg = load(V0_CONFIG);
        assert_eq!(cfg.integrations.version, INTEGRATIONS_VERSION);
        assert!(!cfg.integrations.any_app(), "on only by the old default: recorded off");
        assert!(cfg.integrations.compositor_borders, "borders live in Mandara's own drop-in and keep their value");
        // A user who changed anything chose their set: every value stays.
        let chosen = load(&V0_CONFIG.replace("kitty = true", "kitty = false"));
        assert!(chosen.integrations.gtk4 && chosen.integrations.ghostty && !chosen.integrations.kitty);
        let mut again = chosen.clone();
        assert!(!upgrade(&mut again), "idempotent");
    }
}
