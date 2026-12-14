//! Default devices in the sound panel and sidebar, backed by the shared mixer tap.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px,
};
use mandara_config::alerts::AudioConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_services::audio::{self, Device};
use mandara_theme::MandaraPalette;

use super::apps::Snapshot;
use crate::bidi::Bidi as _;
use crate::kit::{text, tokens};

/// Device rows: separated pill rows, in the panel and the compact sidebar
/// alike. The selected row is the one filled primary row (corners morphed
/// from the pill), its check and DEFAULT word at the right.
const ROW_H: f32 = 48.0;
const ROW_RADIUS_PX: f32 = 20.0;
const ROW_TEXT_PX: f32 = text::BODY + 0.5;
/// Keep long device lists inside the panel; the rest remain scrollable.
const VISIBLE_ROWS: usize = 4;
/// One wrapped service error, with room for a retry below the device name.
const ERROR_H: f32 = 40.0;
/// Keyboard focus tints the row under the underline.
const FOCUS_ALPHA: f32 = 0.14;
/// The device trigger: a full pill button naming the current device.
const TRIGGER_H: f32 = 40.0;
/// Gap between the separated device rows.
const ROW_GAP: f32 = tokens::SM;
/// Picker arrows stay smaller than the device label.
const ICON_PX: f32 = 15.0;
/// Rotate the bundled horizontal chevron for the two disclosure states.
const DISCLOSURE_ICON: &str = "chevron-right";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Output,
    Input,
}

impl Kind {
    /// Keep microphone devices separate from playback outputs.
    fn list(self, snapshot: &Snapshot) -> &[Device] {
        match self {
            Self::Output => &snapshot.outputs,
            Self::Input => &snapshot.inputs,
        }
    }

    /// Describe the control independently of a hardware-provided device name.
    fn label(self) -> &'static str {
        match self {
            Self::Output => t("Output device"),
            Self::Input => t("Input device"),
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    open: Option<Kind>,
    busy: bool,
    error: Option<String>,
    generation: u64,
}

impl State {
    /// Hidden panels release their expanded list and any stale failure text.
    pub fn close(&mut self) {
        self.open = None;
        self.error = None;
        self.generation = self.generation.wrapping_add(1);
    }

    /// Opening or closing a list invalidates replies from its previous use.
    fn toggle(&mut self, kind: Kind) {
        let next = (self.open != Some(kind)).then_some(kind);
        self.close();
        self.open = next;
    }

    /// Release the write guard even when its view has since been replaced.
    fn finish(&mut self, kind: Kind, generation: u64, result: Result<(), String>) {
        self.busy = false;
        if self.generation == generation && self.open == Some(kind) {
            match result {
                Ok(()) => self.close(),
                Err(error) => self.error = Some(error),
            }
        }
    }
}

pub(super) struct Controls {
    pub name: AnyElement,
    pub list: Option<AnyElement>,
    pub height: f32,
}

/// Respect Studio's hidden-device choices without reordering server identities.
fn visible<'a>(list: &'a [Device], cfg: &'a AudioConfig) -> impl Iterator<Item = &'a Device> {
    list.iter().filter(|device| !cfg.is_hidden(&device.name))
}

/// Recheck after a hotplug event; never send a name that has disappeared.
fn apply(
    list: &[Device],
    name: &str,
    set: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let device = list
        .iter()
        .find(|device| device.name == name)
        .ok_or_else(|| tf("No device matching \"{query}\"", &[("query", &name)]).to_string())?;
    if device.is_default {
        Ok(())
    } else {
        set(&device.name)
    }
}

/// Device enumeration and server writes stay off the UI thread. Only one
/// selection is in flight; closing a view does not reopen it on a late failure.
fn select(state: &Rc<RefCell<State>>, kind: Kind, name: String, cx: &mut App) {
    if state.borrow().busy {
        return;
    }
    let generation = {
        let mut state = state.borrow_mut();
        state.busy = true;
        state.error = None;
        state.generation
    };
    let state = state.clone();
    cx.spawn(async move |cx| {
        let result = cx
            .background_executor()
            .spawn(async move {
                let mixer = audio::mixer()?;
                match kind {
                    Kind::Output => apply(&mixer.outputs, &name, audio::set_default_output),
                    Kind::Input => apply(&mixer.inputs, &name, audio::set_default_input),
                }
            })
            .await;
        cx.update(|cx| {
            state.borrow_mut().finish(kind, generation, result);
            cx.refresh_windows();
        });
    })
    .detach();
}

/// The current device opens a bounded list in place. Keeping the controls
/// inside the parent surface preserves its input mask and dismissal behavior.
pub(super) fn controls(
    id: &'static str,
    kind: Kind,
    current: SharedString,
    snapshot: &Snapshot,
    state: &Rc<RefCell<State>>,
    p: &MandaraPalette,
    cx: &App,
) -> Controls {
    let config = crate::state::config(cx).read(cx).get();
    let mut devices = visible(kind.list(snapshot), &config.audio);
    let first = devices.next();
    let count = usize::from(first.is_some()) + devices.count();
    let can_switch = count > 1 || first.is_some_and(|device| !device.is_default);
    let open = state.borrow().open == Some(kind);
    let busy = state.borrow().busy;
    let error = open.then(|| state.borrow().error.clone()).flatten();
    let name = if can_switch || open {
        let click = state.clone();
        let keys = state.clone();
        div()
            .id(id)
            .role(gpui::Role::Button)
            .aria_label(kind.label())
            .aria_expanded(open)
            .focusable()
            .tab_index(0)
            .flex_1()
            .min_w_0()
            .h(px(TRIGGER_H))
            .px(px(tokens::MD))
            .rounded_full()
            .bg(p.surface_container_high.hsla())
            .row()
            .items_center()
            .gap(px(tokens::XS))
            .cursor_pointer()
            .focus(|style| style.bg(p.primary.with_alpha(FOCUS_ALPHA).hsla()).underline())
            .text_size(px(ROW_TEXT_PX))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.on_surface.hsla())
            .child(div().flex_1().min_w_0().truncate().child(current))
            .child(div().flex_none().child(crate::components::motion::chevron(
                SharedString::from(format!("{id}-disclosure")),
                open,
                std::f32::consts::FRAC_PI_2,
                -std::f32::consts::FRAC_PI_2,
                gpui::svg().path(format!("icons/{DISCLOSURE_ICON}.svg")).size(px(ICON_PX)).text_color(p.primary.hsla()),
            )))
            .on_click(move |_, window, _| {
                click.borrow_mut().toggle(kind);
                window.refresh();
            })
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key != "escape" { return; }
                keys.borrow_mut().close();
                cx.stop_propagation();
                window.refresh();
            })
            .into_any_element()
    } else {
        div().truncate().child(current).into_any_element()
    };
    if !open {
        return Controls {
            name,
            list: None,
            height: 0.0,
        };
    }
    let shown = count.clamp(1, VISIBLE_ROWS) as f32;
    let list_h = shown * ROW_H + (shown - 1.0) * ROW_GAP;
    let mut rows = div()
        .id(SharedString::from(format!("{id}-list")))
        .h(px(list_h))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .overflow_y_scroll();
    for device in visible(kind.list(snapshot), &config.audio) {
        let label = config
            .audio
            .device_label(&device.name, &device.description)
            .to_string();
        let click_name = device.name.clone();
        let (click, keys) = (state.clone(), state.clone());
        let active = device.is_default;
        let ink = if active { p.on_primary } else { p.on_surface };
        let hover_fill = if active { p.primary } else { p.surface_container };
        rows = rows.child(
            div()
                .id(SharedString::from(format!("{id}-{}", device.name)))
                .role(gpui::Role::Button)
                .aria_label(label.clone())
                .aria_selected(active)
                .focusable()
                .tab_index(0)
                .h(px(ROW_H))
                .flex_none()
                .px(px(tokens::MD))
                .rounded(px(crate::style::radius(if active { ROW_RADIUS_PX } else { ROW_H / 2.0 })))
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .cursor_pointer()
                .bg((if active { p.primary } else { p.surface_container_low }).hsla())
                .hover(move |style| style.bg(hover_fill.hsla()))
                .focus(|style| style.bg(p.primary.with_alpha(FOCUS_ALPHA).hsla()).underline())
                .when(busy, |row| row.opacity(super::UNAVAILABLE_OPACITY))
                .text_color(ink.hsla())
                .text_size(px(ROW_TEXT_PX))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .child(crate::icons::icon(
                    if active {
                        "check"
                    } else if kind == Kind::Output {
                        "headphones"
                    } else {
                        "mic"
                    },
                    ICON_PX,
                    if active { p.on_primary } else { p.on_surface_variant },
                ))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .when(active, |row| {
                    row.child(
                        div()
                            .flex_none()
                            .opacity(0.62)
                            .text_size(px(text::LABEL))
                            .font_weight(FontWeight::BOLD)
                            .child(t("Default").to_uppercase()),
                    )
                })
                .on_click(move |_, _, cx| select(&click, kind, click_name.clone(), cx))
                .on_key_down(move |event, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        keys.borrow_mut().close();
                        window.refresh();
                    }
                }),
        );
    }
    if count == 0 {
        rows = rows.child(
            div()
                .h(px(ROW_H))
                .flex_none()
                .row()
                .items_center()
                .gap(px(tokens::SM))
                .px(px(tokens::MD))
                .rounded_full()
                .bg(p.surface_container_low.hsla())
                .text_size(px(text::BODY_S))
                .text_color(p.on_surface_variant.hsla())
                .child(crate::icons::icon(
                    if kind == Kind::Output {
                        "headphones"
                    } else {
                        "mic"
                    },
                    ICON_PX,
                    p.on_surface_variant,
                ))
                .child(match kind {
                    Kind::Output => t("No output devices"),
                    Kind::Input => t("No input devices"),
                }),
        );
    }
    let height = list_h + if error.is_some() { tokens::SM + ERROR_H } else { 0.0 };
    let list = div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(tokens::SM))
        .child(rows)
        .when_some(error, |list, error| {
            list.child(
                div()
                    .h(px(ERROR_H))
                    .px(px(tokens::XS))
                    .row()
                    .items_center()
                    .gap(px(tokens::XS))
                    .text_size(px(text::LABEL))
                    .text_color(super::super::panel_fx::readable(p.warning_amber, p).hsla())
                    .child(crate::icons::icon("info", ICON_PX, super::super::panel_fx::readable(p.warning_amber, p)))
                    .child(div().flex_1().min_w(px(0.0)).child(crate::bidi::paragraph(error))),
            )
        })
        .into_any_element();
    Controls {
        name,
        list: Some(list),
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn device(name: &str, description: &str, is_default: bool) -> Device {
        Device {
            name: name.into(),
            description: description.into(),
            is_default,
            ..Default::default()
        }
    }

    #[test]
    fn choices_keep_labels_defaults_hidden_policy_and_server_identity_separate() {
        let devices = [
            device("speakers", "Built-in", true),
            device("headset", "USB", false),
            device("hidden", "Virtual", false),
        ];
        let mut cfg = AudioConfig::default();
        cfg.hidden_devices.push("hidden".into());
        cfg.device_labels
            .insert("headset".into(), "Desk headphones".into());
        let visible: Vec<_> = visible(&devices, &cfg).collect();
        assert_eq!(
            visible.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
            ["speakers", "headset"]
        );
        assert!(visible[0].is_default);
        assert_eq!(
            cfg.device_label(&visible[1].name, &visible[1].description),
            "Desk headphones"
        );
        assert_eq!(visible[1].name, "headset");
    }

    #[test]
    fn a_disappeared_device_never_reaches_the_writer_and_default_is_a_noop() {
        let devices = [
            device("speakers", "Built-in", true),
            device("headset", "USB", false),
        ];
        let writes = Cell::new(0);
        assert!(
            apply(&devices, "missing", |_| {
                writes.set(writes.get() + 1);
                Ok(())
            })
            .is_err()
        );
        apply(&devices, "speakers", |_| {
            writes.set(writes.get() + 1);
            Ok(())
        })
        .unwrap();
        assert_eq!(writes.get(), 0);
        apply(&devices, "headset", |name| {
            assert_eq!(name, "headset");
            writes.set(writes.get() + 1);
            Ok(())
        })
        .unwrap();
        assert_eq!(writes.get(), 1);
        assert_eq!(
            apply(&devices, "headset", |_| Err("server disconnected".into())),
            Err("server disconnected".into())
        );
    }

    #[test]
    fn input_and_output_lists_remain_distinct() {
        let snapshot = Snapshot {
            outputs: vec![device("speaker", "Speaker", true)],
            inputs: vec![device("microphone", "Mic", true)],
            ..Default::default()
        };
        assert_eq!(Kind::Output.list(&snapshot)[0].name, "speaker");
        assert_eq!(Kind::Input.list(&snapshot)[0].name, "microphone");
        let mut state = State {
            open: Some(Kind::Input),
            busy: true,
            error: Some("old failure".into()),
            ..Default::default()
        };
        state.close();
        assert!(state.open.is_none());
        assert!(state.error.is_none());
        assert!(state.busy);
    }

    #[test]
    fn a_late_reply_cannot_change_a_reopened_picker() {
        for result in [Ok(()), Err("old failure".into())] {
            let mut state = State::default();
            state.toggle(Kind::Output);
            state.busy = true;
            let generation = state.generation;
            state.close();
            state.toggle(Kind::Output);
            state.finish(Kind::Output, generation, result);
            assert_eq!(state.open, Some(Kind::Output));
            assert!(state.error.is_none());
            assert!(!state.busy);
        }
    }

    #[test]
    fn only_the_current_selection_reports_its_result() {
        let mut state = State::default();
        state.toggle(Kind::Input);
        state.busy = true;
        state.finish(Kind::Input, state.generation, Err("server disconnected".into()));
        assert_eq!(state.error.as_deref(), Some("server disconnected"));
        assert_eq!(state.open, Some(Kind::Input));
        assert!(!state.busy);
        state.busy = true;
        state.finish(Kind::Input, state.generation, Ok(()));
        assert!(state.open.is_none());
        assert!(state.error.is_none());
        assert!(!state.busy);
    }

    #[test]
    fn focused_and_selected_device_labels_keep_aa_contrast() {
        for theme in mandara_theme::catalog::builtin() {
            for dark in [false, true] {
                let palette = theme.palette(dark);
                // The selected row is filled primary with on-primary ink.
                assert!(palette.on_primary.contrast_ratio(palette.primary) >= 4.5, "{} {dark} selected", theme.id);
                // A focused row tints the primary over its resting surface.
                let background = palette.primary.with_alpha(FOCUS_ALPHA).over(palette.surface_container_low);
                assert!(palette.on_surface.contrast_ratio(background) >= 4.5, "{} {dark} focus", theme.id);
            }
        }
    }

    #[test]
    fn choices_only_reference_bundled_icons() {
        for name in [DISCLOSURE_ICON, "check", "headphones", "mic"] {
            assert!(crate::icons::svg_source(name).is_some(), "missing picker icon {name}");
        }
    }
}
