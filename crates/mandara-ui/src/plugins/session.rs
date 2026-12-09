//! Session plugin: power button in the bar opening the session dock; the
//! launcher button; and `session …` / `launcher …` commands (including
//! `launcher looks` / `launcher look <id>`, the ready-made launcher looks).

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, Output, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_config::workflow::{LAUNCHER_LOOKS, LauncherLookPreset, LauncherPosition};
use mandara_services::SessionAction;
use mandara_theme::{Color, MandaraPalette};
use mandara_core::ToGpui as _;
use serde_json::json;

use super::fn_view;
use super::panel_fx::{TINT_FILL, alpha, readable};
use crate::icons::{any_icon, icon};
use crate::state::shell;

pub const ID: &str = "session";
pub const LAUNCHER_ID: &str = "launcher";

/// Bar glyph sizes of the power and launcher buttons.
const POWER_ICON_PX: f32 = 15.0;
const LAUNCHER_ICON_PX: f32 = 16.0;
/// Colour artwork needs a larger canvas than a stroke glyph to stay legible.
const LAUNCHER_ART_PX: f32 = 24.0;
/// An open bar item's tonal seat, as a multiple of its glyph: the glyph plus
/// a ring of air, capped to the bar's room so it never overflows.
const SEAT_SCALE: f32 = 1.55;

pub fn register(r: &mut PluginRegistry) {
    r.register(PluginManifest::builtin(ID, mandara_i18n::tk("Session"), mandara_i18n::tk("Power and session menu"),Some(Zone::Right)), |window, cx, _| {
        let bar = fn_view(None, session_bar, window, cx);
        PluginInstance {
            bar: Some(bar),
            on_click: Some(std::rc::Rc::new(|_, cx| {
                let shell = shell(cx);
                let open = !shell.read(cx).session_open;
                shell.update(cx, |s, cx| s.set_session(open, cx));
            })),
            on_secondary_click: Some(std::rc::Rc::new(|_, _| {
                let _ = SessionAction::Lock.run();
            })),
            ..PluginInstance::empty()
        }
    });
    r.register(PluginManifest::builtin(LAUNCHER_ID, mandara_i18n::tk("Launcher"), mandara_i18n::tk("Application launcher (Super+Space)"),Some(Zone::Left)), |window, cx, _| {
        let bar = fn_view(None, launcher_bar, window, cx);
        PluginInstance {
            bar: Some(bar),
            on_click: Some(std::rc::Rc::new(|_, cx| {
                let shell = shell(cx);
                let open = !shell.read(cx).launcher_open;
                shell.update(cx, |s, cx| s.set_launcher(open, cx));
            })),
            on_secondary_click: Some(std::rc::Rc::new(|_, cx| {
                let shell = shell(cx);
                let open = !shell.read(cx).sidebar_visible();
                shell.update(cx, |s, cx| s.set_sidebar(open, cx));
            })),
            ..PluginInstance::empty()
        }
    });

    for (path, summary, which) in [
        ("session menu", mandara_i18n::tk("Open, close or toggle the session dock"), 0u8),
        ("launcher", mandara_i18n::tk("Open, close or toggle the launcher"), 1),
    ] {
        r.command(
            if which == 0 { ID } else { LAUNCHER_ID },
            CommandSpec::new(path, summary, move |a, cx| {
                let shell = shell(cx);
                let current = if which == 0 { shell.read(cx).session_open } else { shell.read(cx).launcher_open };
                let open = match a.str(0)? {
                    "open" => true,
                    "close" => false,
                    _ => !current,
                };
                shell.update(cx, |s, cx| if which == 0 { s.set_session(open, cx) } else { s.set_launcher(open, cx) });
                Ok(json!({ "open": open }))
            })
            .arg(ArgSpec::required("action", ArgKind::Enum, mandara_i18n::tk("what to do")).choices(&["open", "close", "toggle"]))
            .example(if which == 0 { "session menu toggle" } else { "launcher toggle" }),
        );
    }
    r.command(
        ID,
        CommandSpec::new_output("session run", mandara_i18n::tk("Lock, log out, sleep, hibernate, restart or shut down"), |a, _| {
            let id = a.str(0)?;
            let action = SessionAction::from_id(id).ok_or_else(|| format!("unknown action {id:?}"))?;
            if action.is_destructive() && a.get(1) != Some("confirm") {
                return Err(format!("`{id}` ends the session; repeat as `session run {id} confirm`"));
            }
            run_off_thread(action, SessionAction::run)
        })
        .arg(ArgSpec::required("action", ArgKind::Enum, mandara_i18n::tk("session action")).choices(&["lock", "logout", "suspend", "hibernate", "reboot", "shutdown"]))
        .arg(ArgSpec::optional("confirm", ArgKind::Enum, mandara_i18n::tk("required for logout / reboot / shutdown")).choices(&["confirm"]))
        .example("session run lock")
        .example("session run shutdown confirm"),
    );
    r.command(
        ID,
        CommandSpec::new_output("launcher search", mandara_i18n::tk("What the launcher shows for a query (apps, settings, commands, slash commands, skills)"), |a, cx| {
            crate::overlays::search_json(a.rest(0), cx)
        })
        .arg(ArgSpec::required("query", ArgKind::String, mandara_i18n::tk("search text, e.g. wallpaper or /g rust")))
        .example("launcher search background"),
    );
    r.command(
        LAUNCHER_ID,
        CommandSpec::new_output("launcher run", mandara_i18n::tk("Activate a launcher result exactly as Enter would (--index N picks the Nth, --dry-run only reports what would run)"), |a, cx| {
            crate::overlays::run_json(&a.0, cx)
        })
        .arg(ArgSpec::required("query", ArgKind::String, mandara_i18n::tk("search text, optionally with --index N and --dry-run")))
        .example("launcher run theme mode dark --dry-run")
        .example("launcher run =2^10"),
    );
    r.command(
        LAUNCHER_ID,
        CommandSpec::new("launcher placement", mandara_i18n::tk("Where the launcher opens: in the middle of the screen or attached to the top / bottom edge at the left, middle or right (no argument: the current one)"), |a, cx| {
            let chosen = match a.get(0) {
                Some(id) => Some(LauncherPosition::from_id(id).ok_or_else(|| format!("unknown placement {id:?}"))?),
                None => None,
            };
            if let Some(position) = chosen {
                crate::state::update_config(cx, move |c| c.launcher.look.position = position);
            }
            let cfg = crate::state::config(cx).read(cx).snapshot();
            let look = &cfg.launcher.look;
            let (width, height) = look.size();
            let at_bar = !cfg.bar.position.is_vertical() && look.position.edge().is_some_and(|e| (e == mandara_config::workflow::LauncherEdge::Top) == (cfg.bar.position == mandara_config::BarPosition::Top));
            Ok(json!({
                "placement": look.position.id(),
                "attached_to_bar": at_bar,
                "align_to_button": look.align_to_button,
                "width": width,
                "max_height": height,
                "choices": LauncherPosition::IDS,
            }))
        })
        .arg(
            ArgSpec::optional("placement", ArgKind::Enum, mandara_i18n::tk("center, top-left, top-center, top-right, bottom-left, bottom-center or bottom-right"))
                .choices(&LauncherPosition::IDS),
        )
        .example("launcher placement top-left")
        .example("launcher placement center"),
    );
    r.command(
        LAUNCHER_ID,
        CommandSpec::new("launcher looks", mandara_i18n::tk("The ready-made launcher looks (Classic, Grid, Beacon) and which one is applied"), |_, cx| {
            let look = crate::state::config(cx).read(cx).get().launcher.look.clone();
            Ok(looks_json(&look))
        })
        .example("launcher looks"),
    );
    r.command(
        LAUNCHER_ID,
        CommandSpec::new("launcher look", mandara_i18n::tk("Apply a ready-made launcher look: its layout and style settings change together (no argument: the current one)"), |a, cx| {
            if let Some(id) = a.get(0) {
                let preset = LauncherLookPreset::find(id).ok_or_else(|| format!("unknown launcher look {id:?} (see launcher looks)"))?;
                crate::state::update_config(cx, move |c| preset.apply(&mut c.launcher.look));
            }
            let look = crate::state::config(cx).read(cx).get().launcher.look.clone();
            let active = LauncherLookPreset::active(&look);
            Ok(json!({
                "look": active.map_or("custom", |l| l.id),
                "style": look.style.id(),
                "layout": if look.layout == mandara_config::workflow::LauncherLayout::Grid { "grid" } else { "list" },
                "placement": look.position.id(),
                "group_results": look.group_results,
                "hints": look.hints,
                "grid_icon_size": look.grid_icon_size,
                "grid_categories": look.grid_categories,
                "beacon_width": look.beacon_width,
                "beacon_top": look.beacon_top,
            }))
        })
        .arg(ArgSpec::optional("look", ArgKind::Enum, mandara_i18n::tk("classic, grid or beacon")).choices(&LOOK_IDS))
        .example("launcher look grid")
        .example("launcher look classic"),
    );
}

// ── Bar ──────────────────────────────────────────────────────────────────
//
// Material 3 Expressive: the bar's own chip carries hover and the capsule, so
// an item adds only what a bare glyph cannot say: while its surface is open,
// the glyph sits on a tonal seat. The seat is a shape as well as a tone (the
// state never reads by colour alone) and is capped to the bar's room, so it
// fits compact and vertical bars.

/// The bar's content room across its thickness: what a glyph, and the seat
/// behind it while open, may fill without overflowing the bar.
fn bar_room(cfg: &mandara_config::ShellConfig) -> f32 {
    let metrics = crate::bar::layout::Metrics::of(cfg, 1.0);
    (metrics.height - 2.0 * metrics.chip_inset()).max(1.0)
}

/// The side of an open item's seat: the glyph plus a ring of air, never past
/// the bar's room and never smaller than the glyph itself.
fn seat_side(glyph: f32, room: f32) -> f32 {
    (glyph * SEAT_SCALE).min(room).max(glyph)
}

/// A glyph on its tonal pill: the open state of a bar item.
fn seated(glyph: AnyElement, side: f32, fill: Color) -> AnyElement {
    div()
        .size(px(side))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(fill.hsla())
        .child(glyph)
        .into_any_element()
}

/// The bar's power affordance: the power glyph, seated in a coral tone while
/// the session dock is open.
fn session_bar(palette: &MandaraPalette, _: &mut Window, cx: &mut App) -> AnyElement {
    let open = shell(cx).read(cx).session_open;
    let glyph = crate::style::bar_icon(POWER_ICON_PX);
    let ink = if open { readable(palette.urgent_coral, palette) } else { palette.urgent_coral };
    let power = icon("power", glyph, ink).into_any_element();
    if !open {
        return power;
    }
    let room = bar_room(crate::state::config(cx).read(cx).get());
    seated(power, seat_side(glyph, room), palette.urgent_coral.with_alpha(alpha(TINT_FILL, palette)))
}

/// The bar's launcher affordance: the configured icon or brand art, seated in
/// the primary container tone while the launcher is open.
fn launcher_bar(palette: &MandaraPalette, _: &mut Window, cx: &mut App) -> AnyElement {
    let open = shell(cx).read(cx).launcher_open;
    let store = crate::state::config(cx).read(cx);
    let cfg = store.get();
    let glyph = launcher_icon_size(cfg, crate::style::bar_icon(1.0));
    let ink = if open { readable(palette.primary, palette) } else { palette.primary };
    let art = any_icon(&cfg.appearance.launcher_icon, glyph, ink);
    if !open {
        return art;
    }
    seated(art, seat_side(glyph, bar_room(cfg)), palette.primary_container)
}

/// Fits coloured launcher art inside the active bar, including compact and
/// vertical layouts, while preserving the user's icon scale.
fn launcher_icon_size(cfg: &mandara_config::ShellConfig, scale: f32) -> f32 {
    let coloured = cfg.appearance.launcher_icon.trim() == crate::icons::BRAND_SPEC || crate::launcher_art::find(cfg.appearance.launcher_icon.trim()).is_some();
    let base = if coloured { LAUNCHER_ART_PX } else { LAUNCHER_ICON_PX };
    (base * scale).min(bar_room(cfg))
}

/// Ids of the launcher looks, in order.
const LOOK_IDS: [&str; LAUNCHER_LOOKS.len()] = {
    let mut ids = [""; LAUNCHER_LOOKS.len()];
    let mut i = 0;
    while i < ids.len() {
        ids[i] = LAUNCHER_LOOKS[i].id;
        i += 1;
    }
    ids
};

/// `launcher looks`: every look with what it sets, the applied one marked
/// (`active` is `custom` when settings were changed after applying).
fn looks_json(look: &mandara_config::workflow::LauncherLook) -> serde_json::Value {
    let active = LauncherLookPreset::active(look).map_or("custom", |l| l.id);
    let looks: Vec<serde_json::Value> = LAUNCHER_LOOKS
        .iter()
        .map(|l| {
            json!({
                "id": l.id,
                "name": mandara_i18n::tr(l.name),
                "description": mandara_i18n::tr(l.blurb),
                "active": l.id == active,
                "style": l.style.id(),
                "layout": if l.layout == mandara_config::workflow::LauncherLayout::Grid { "grid" } else { "list" },
                "placement": l.position.id(),
                "group_results": l.group_results,
                "hints": l.hints,
                "grid_icon_size": l.grid_icon_size,
            })
        })
        .collect();
    json!({ "active": active, "looks": looks })
}

/// Runs a session action on a thread of its own and answers once it is done.
/// On FreeBSD a power action can wait on pkexec, and the UI thread must stay
/// free to show and answer Mandara's password dialog meanwhile.
fn run_off_thread(action: SessionAction, run: impl FnOnce(SessionAction) -> Result<(), String> + Send + 'static) -> Result<Output, String> {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("mandara-session-command".into())
        .spawn(move || {
            let result = run(action).map(|()| json!({ "action": action.id(), "via": action.describe() }).to_string());
            let _ = tx.send_blocking(result);
        })
        .map_err(|e| e.to_string())?;
    Ok(Output::Pending(rx))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `session run` answers before the action finishes, and the action runs
    /// off the calling (UI) thread, so a pkexec prompt can't freeze the shell.
    #[test]
    fn session_run_waits_on_its_own_thread() {
        let caller = std::thread::current().id();
        let (release, gate) = async_channel::bounded::<()>(1);
        let (seen, ran_on) = async_channel::bounded(1);
        let output = run_off_thread(SessionAction::Reboot, move |action| {
            let _ = seen.send_blocking(std::thread::current().id());
            gate.recv_blocking().map_err(|e| e.to_string())?;
            assert_eq!(action, SessionAction::Reboot);
            Err("refused".into())
        })
        .unwrap();
        let Output::Pending(rx) = output else { panic!("session run answered synchronously") };
        assert_ne!(ran_on.recv_blocking().unwrap(), caller);
        assert!(rx.try_recv().is_err(), "answered before the action finished");
        release.send_blocking(()).unwrap();
        assert_eq!(rx.recv_blocking().unwrap(), Err("refused".to_string()));

        let Output::Pending(rx) = run_off_thread(SessionAction::Lock, |_| Ok(())).unwrap() else { panic!() };
        let reply: serde_json::Value = serde_json::from_str(&rx.recv_blocking().unwrap().unwrap()).unwrap();
        assert_eq!(reply["action"], SessionAction::Lock.id());
        assert_eq!(reply["via"], SessionAction::Lock.describe());
    }

    /// The open item's seat grows past the glyph for air, but a short bar
    /// caps it (and it never shrinks below the glyph).
    #[test]
    fn the_open_seat_fits_the_bar() {
        assert!(seat_side(15.0, 100.0) > 15.0);
        assert_eq!(seat_side(15.0, 20.0), 20.0);
        assert_eq!(seat_side(15.0, 10.0), 15.0);
    }

    #[test]
    fn launcher_art_fills_the_button_without_overflowing_short_bars() {
        let mut cfg = mandara_config::ShellConfig::default();
        let phoenix = launcher_icon_size(&cfg, 1.0);
        cfg.appearance.launcher_icon = "grid".into();
        assert!(phoenix > launcher_icon_size(&cfg, 1.0));
        cfg.appearance.launcher_icon = crate::launcher_art::ICONS[0].spec.into();
        assert_eq!(launcher_icon_size(&cfg, 1.0), phoenix);
        for height in [20.0, 24.0, 30.0, 48.0] {
            cfg.bar.height = height;
            let metrics = crate::bar::layout::Metrics::of(&cfg, 1.0);
            assert!(launcher_icon_size(&cfg, 2.0) <= metrics.height - 2.0 * metrics.chip_inset());
        }
        cfg.bar.position = mandara_config::BarPosition::Left;
        let metrics = crate::bar::layout::Metrics::of(&cfg, 1.0);
        assert!(launcher_icon_size(&cfg, 2.0) <= metrics.height - 2.0 * metrics.chip_inset());
    }

    #[test]
    fn launcher_looks_list_marks_the_applied_one() {
        let mut look = mandara_config::workflow::LauncherLook::default();
        let v = looks_json(&look);
        assert_eq!(v["active"], "classic");
        assert_eq!(v["looks"].as_array().unwrap().len(), LAUNCHER_LOOKS.len());
        assert_eq!(LOOK_IDS, ["classic", "grid", "beacon"]);
        LAUNCHER_LOOKS[2].apply(&mut look);
        let v = looks_json(&look);
        assert_eq!(v["active"], "beacon");
        assert_eq!(v["looks"][2]["active"], true);
        assert_eq!(v["looks"][2]["style"], "beacon");
        look.hints = false;
        assert_eq!(looks_json(&look)["active"], "custom");
    }
}
