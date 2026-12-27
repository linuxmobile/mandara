//! Runs what a click on a painted desktop widget asks for
//! ([`crate::backdrop::widgets::actions::Action`]): the wallpaper canvas
//! posts the widget and the action, and `mandara msg desktop widgets press`
//! does the same from the command line.
//!
//! Every action goes through the service the rest of the shell uses for it
//! (the network and Bluetooth actors, the audio server, logind's
//! backlight), so a click on the desktop and a click in a panel are the
//! same thing.

use gpui::App;
use mandara_i18n::{t, tf};
use mandara_services::{BluetoothCommand, NetworkCommand, NotificationCommand};

use crate::backdrop::widgets::actions::Action;
use crate::state::{config, shell, update_config};

/// Volume and brightness change this much per scroll step.
const LEVEL_STEP: f32 = 0.05;

/// Runs `action` for the widget `widget` (posted by the canvas).
pub fn run(widget: &str, action: Action, cx: &mut App) {
    if let Err(err) = perform(widget, &action, cx) {
        tracing::warn!("desktop widget {widget}: {action}: {err}");
    }
}

/// Runs `action`; the error says why it couldn't.
pub fn perform(widget: &str, action: &Action, cx: &mut App) -> Result<(), String> {
    match action {
        Action::Open(target) => open(target, cx),
        Action::Toggle(what) => toggle(what, cx)?,
        Action::Media(verb) => {
            use mandara_services::MediaCommand;
            let command = match verb.as_str() {
                "play-pause" => MediaCommand::PlayPause,
                "next" => MediaCommand::Next,
                "previous" => MediaCommand::Previous,
                other => return Err(format!("unknown media action {other:?}")),
            };
            crate::plugins::media::send(cx, command);
        }
        Action::Level(what, v) => set_level(what, *v, cx)?,
        Action::Step(what, d) => {
            let now = level(what, cx).ok_or_else(|| tf("No {what} to change here", &[("what", what)]))?;
            set_level(what, (now + LEVEL_STEP * *d as f32).clamp(0.0, 1.0), cx)?;
        }
        Action::Panel(id) => open_panel(id, cx),
        Action::Read(plugin, _) => open_panel(plugin, cx),
        Action::Refresh => crate::desktop_feeds::refresh(cx),
        Action::Studio(target) => crate::state::open_studio_at(Some(target.clone()), cx),
        Action::TaskToggle(id) => toggle_task(*id, cx)?,
        Action::TaskDelete(id) => delete_task(*id, cx)?,
        Action::TaskTab(notes) => set_tasks_tab(widget, *notes, cx)?,
        Action::ClipCopy(id) => clip_copy(*id, cx)?,
        Action::Copy(text) => copy_text(text)?,
        Action::ColorPick => crate::plugins::color_picker::start_pick_from_widget(cx),
        Action::PomodoroToggle => pomodoro_toggle(cx)?,
    }
    Ok(())
}

/// Puts clipboard history entry `id` back on the clipboard through the
/// clipboard service, the same verb the clipboard panel's rows use.
fn clip_copy(id: u64, cx: &mut App) -> Result<(), String> {
    let service = crate::hub::try_hub(cx)
        .and_then(|h| h.read(cx).clipboard_service.clone())
        .ok_or_else(|| t("Clipboard isn't available").to_string())?;
    service.send(mandara_services::ClipboardCommand::Restore { id, paste: false });
    Ok(())
}

/// Copies a short value (a color code) to the clipboard, owning it the way
/// the color picker's copy buttons do.
fn copy_text(text: &str) -> Result<(), String> {
    mandara_services::clipboard::serve(text.as_bytes().to_vec(), None)
}

/// Starts or pauses the shared Pomodoro timer.
fn pomodoro_toggle(cx: &mut App) -> Result<(), String> {
    let entity = productivity(cx)?;
    entity.update(cx, |p, cx| p.toggle(cx));
    crate::backdrop::refresh(cx);
    Ok(())
}

fn open_panel(id: &str, cx: &mut App) {
    let id = id.to_string();
    shell(cx).update(cx, |s, cx| s.set_panel(Some(id), cx));
}

/// The shared to-do and notes model, when this process has one.
fn productivity(cx: &App) -> Result<gpui::Entity<crate::productivity::Productivity>, String> {
    cx.try_global::<crate::productivity::GlobalProductivity>()
        .map(|g| g.0.clone())
        .ok_or_else(|| t("To-dos aren't available").to_string())
}

/// Ticks or unticks a task, the way the to-do panel's checkbox does
/// ([`crate::productivity::Productivity::set_done`]).
fn toggle_task(id: u64, cx: &mut App) -> Result<(), String> {
    let entity = productivity(cx)?;
    let done = entity
        .read(cx)
        .book
        .todos
        .iter()
        .find(|task| task.id == id)
        .map(|task| task.done)
        .ok_or_else(|| tf("No task {id}", &[("id", &id.to_string())]).to_string())?;
    entity.update(cx, |p, cx| {
        p.set_done(id, !done, cx);
    });
    crate::backdrop::refresh(cx);
    Ok(())
}

/// Deletes a task. The to-do panel's row `×` deletes the moment it is
/// clicked, with no confirmation (only deleting a whole list asks), so
/// the card's `×` is the same verb, not a silent shortcut around one.
fn delete_task(id: u64, cx: &mut App) -> Result<(), String> {
    let entity = productivity(cx)?;
    let removed = entity.update(cx, |p, cx| p.remove_todo(id, cx));
    if !removed {
        return Err(tf("No task {id}", &[("id", &id.to_string())]).to_string());
    }
    crate::backdrop::refresh(cx);
    Ok(())
}

/// Switches a To-Do & Notes card's tab. The tab lives on the widget
/// itself, so the switch persists across restarts and Studio's Tab
/// choice edits the same field; the config write repaints the card.
fn set_tasks_tab(widget: &str, notes: bool, cx: &mut App) -> Result<(), String> {
    use mandara_config::desktop_widgets::{TasksTab, WidgetKind};
    let mut switched = false;
    let mut previous: Option<TasksTab> = None;
    update_config(cx, |c| {
        if let Some(w) = c.desktop.widgets.get_mut(widget)
            && let WidgetKind::Tasks(x) = &mut w.kind
        {
            previous = Some(x.tab);
            x.tab = if notes { TasksTab::Notes } else { TasksTab::Todo };
            switched = true;
        }
    });
    if !switched {
        return Err(tf("No To-Do & Notes widget {id}", &[("id", &widget)]).to_string());
    }
    // The header morphs from the tab it leaves (a click only ever lands
    // here from the other segment, but a press can name the showing tab:
    // then nothing morphs). The fill drops this under reduced motion.
    if let Some(from) = previous.filter(|from| *from != if notes { TasksTab::Notes } else { TasksTab::Todo }) {
        crate::backdrop::widgets::note_task_tab_switch(widget, from == TasksTab::Notes, chrono::Local::now().timestamp_millis());
    }
    crate::backdrop::refresh(cx);
    Ok(())
}

/// Opens a folder, file or web address with its default app; the Trash
/// (`trash:///`) and files (`file://…`) open like the dock's.
fn open(target: &str, cx: &mut App) {
    let target = target.trim();
    if target.starts_with("trash:") {
        crate::opener::open_trash(cx);
    } else if let Some(path) = target.strip_prefix("file://") {
        crate::opener::open_path(std::path::Path::new(&mandara_services::mpris::percent_decode(path)), cx);
    } else if target.contains("://") {
        let uri = target.to_string();
        std::thread::spawn(move || {
            if let Err(err) = mandara_services::session::open_uri(&uri) {
                tracing::warn!("desktop widget: opening {uri}: {err}");
            }
        });
    } else {
        crate::opener::open_path(&mandara_config::paths::expand_tilde(target), cx);
    }
}

/// The quick toggles a widget can flip, and their state.
pub const TOGGLES: [&str; 7] = ["wifi", "bluetooth", "dnd", "night-light", "keep-awake", "dark", "mute"];

/// Whether toggle `what` is on.
pub fn toggle_state(what: &str, cx: &App) -> Option<bool> {
    let hub = crate::hub::try_hub(cx)?;
    let hub = hub.read(cx);
    Some(match what {
        "wifi" => hub.network.wifi_enabled,
        "bluetooth" => hub.bluetooth.powered,
        "dnd" => hub.notifications.dnd,
        "night-light" => crate::night_light::active(cx),
        "keep-awake" => crate::plugins::quick_settings::keep_awake_active(cx),
        "dark" => config(cx).read(cx).get().theme.mode.is_dark(),
        "mute" => hub.audio.all_muted,
        _ => return None,
    })
}

fn toggle(what: &str, cx: &mut App) -> Result<(), String> {
    let on = toggle_state(what, cx).ok_or_else(|| tf("Unknown toggle {name}", &[("name", &what)]))?;
    match what {
        "wifi" => crate::plugins::hub_network(cx).ok_or_else(|| t("Networking isn't available").to_string())?.send(NetworkCommand::SetWifi(!on)),
        "bluetooth" => crate::plugins::hub_bluetooth(cx).ok_or_else(|| t("Bluetooth isn't available").to_string())?.send(BluetoothCommand::SetPower(!on)),
        "dnd" => crate::plugins::notifications::send(cx, NotificationCommand::SetDnd(!on)),
        "night-light" => {
            crate::night_light::toggle(cx);
        }
        "keep-awake" => {
            crate::plugins::quick_settings::set_keep_awake(!on, cx)?;
        }
        "dark" => {
            let mode = config(cx).read(cx).get().theme.mode.toggled();
            update_config(cx, |c| c.theme.mode = mode);
        }
        "mute" => {
            if let Some(s) = crate::hub::hub(cx).read(cx).audio_service.clone() {
                s.send(mandara_services::AudioCommand::ToggleMuteAll);
            }
        }
        _ => {}
    }
    cx.refresh_windows();
    crate::backdrop::refresh(cx);
    Ok(())
}

/// The level of `volume` or `brightness` (0–1), when there is one.
pub fn level(what: &str, cx: &App) -> Option<f32> {
    match what {
        "volume" => crate::hub::try_hub(cx).map(|h| h.read(cx).audio.output.volume.clamp(0.0, 1.0)),
        "brightness" => crate::osd::brightness_level(cx),
        _ => None,
    }
}

fn set_level(what: &str, v: f32, cx: &mut App) -> Result<(), String> {
    match what {
        "volume" => {
            let s = crate::hub::hub(cx).read(cx).audio_service.clone().ok_or_else(|| t("Sound isn't available").to_string())?;
            s.send(mandara_services::AudioCommand::SetVolume(v));
        }
        "brightness" => {
            let _ = crate::osd::set_brightness(v, cx);
        }
        other => return Err(tf("Unknown level {name}", &[("name", &other)]).to_string()),
    }
    crate::backdrop::refresh(cx);
    Ok(())
}

