//! Studio → Notifications: popups, timeouts, do not disturb and history
//! (registry rows), plus the per-app rules editor: match an app (and
//! optionally its title, text or category), then block it, keep it out of
//! popups / the history / sounds, let it through do not disturb, change
//! its urgency or popup time. Apps that sent notifications recently are
//! offered as one-click rules.
//!
//! Studio → Privacy: a hero of what the indicators watch, the indicator
//! switches and the per-device ignore lists.
//! Studio → On-screen displays has its own page (`osd_page.rs`).

use mandara_ui::bidi::Bidi as _;
use std::rc::Rc;

use gpui::{AnyElement, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px};
use mandara_config::ShellConfig;
use mandara_config::alerts::{NotificationRule, UrgencyLevel};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf};
use mandara_theme::MandaraPalette;
use mandara_ui::icons::icon;
use mandara_ui::update_config;

use super::{StudioView, expressive, grid, grouped};
use super::compositor_page::{button, chip, regex_problem};
use crate::registry::{self, Section};
use crate::tokens::*;

/// Recent apps offered as one-click rules.
const RECENT_APPS: usize = 8;
/// Urgency override choices: `(value, label)`.
const URGENCY_CHOICES: [(Option<UrgencyLevel>, &str); 4] = [(None, mandara_i18n::tk("Keep")), (Some(UrgencyLevel::Low), mandara_i18n::tk("Low")), (Some(UrgencyLevel::Normal), mandara_i18n::tk("Normal")), (Some(UrgencyLevel::Critical), mandara_i18n::tk("Critical"))];

/// App names from the saved notification history, newest first, unique.
fn recent_apps() -> Vec<String> {
    #[derive(serde::Deserialize)]
    struct Entry {
        app_name: String,
    }
    let path = mandara_config::paths::cache_dir().join("notifications.json");
    let entries: Vec<Entry> = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    for e in entries {
        if !e.app_name.trim().is_empty() && !out.iter().any(|a| a.eq_ignore_ascii_case(&e.app_name)) {
            out.push(e.app_name);
        }
    }
    out
}

/// A rule pattern matching exactly `app` (as the server's regex sees it).
fn exact(app: &str) -> String {
    super::compositor_page::exact_regex(app)
}

// ── M3E pieces of this page ────────────────────────────────────────────

/// A rule card's avatar and round controls: a 40 px seat, a step under the
/// 48 px touch target so the card's header stays compact.
const RULE_SEAT_PX: f32 = DIM_40_PX;
/// The connected urgency group's option height (M3's segmented button).
const URGENCY_H_PX: f32 = DIM_40_PX;

/// A section eyebrow: the M3 label-small naming a block above its title.
fn eyebrow(label: &'static str, p: &MandaraPalette) -> Div {
    div().px(px(SPACE_4_PX)).text_size(px(M3_EYEBROW_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary.hsla()).child(t(label))
}

/// One page section: its eyebrow over `body`, with the page's section rhythm.
fn section(label: &'static str, body: impl IntoElement, p: &MandaraPalette) -> Div {
    div().w_full().min_w(px(0.0)).row().flex_col().gap(px(GROUP_HEADER_GAP_PX)).child(eyebrow(label, p)).child(body)
}

/// An M3 filter chip: outlined when off, tonal with a check when on.
fn filter_chip(id: SharedString, label: impl Into<SharedString>, on: bool, p: &MandaraPalette) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(M3_CHIP_H_PX))
        .px(px(M3_CHIP_PAD_X_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(SPACE_6_PX))
        .cursor_pointer()
        .text_size(px(TEXT_12_5_PX))
        .active(|s| s.rounded(px(SHAPE_MD_PX)))
        .when(on, |el| el.bg(p.primary_container.hsla()).text_color(p.primary.hsla()).font_weight(FontWeight::MEDIUM).child(icon("check", ICON_14_PX, p.primary)))
        .when(!on, |el| el.border_1().border_color(p.outline.with_alpha(ALPHA_30).hsla()).text_color(p.on_surface_variant.hsla()).hover(|s| s.bg(p.primary.with_alpha(ALPHA_8).hsla())))
        .child(label.into())
}

/// A suggestion chip: a recent app offered as a one-click rule.
fn suggestion_chip(id: SharedString, label: impl Into<SharedString>, p: &MandaraPalette) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(M3_CHIP_H_PX))
        .px(px(M3_CHIP_PAD_X_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(SPACE_6_PX))
        .cursor_pointer()
        .text_size(px(TEXT_12_5_PX))
        .bg(p.surface_container_high.hsla())
        .text_color(p.on_surface.hsla())
        .hover(|s| s.bg(p.primary.with_alpha(ALPHA_12).hsla()))
        .active(|s| s.rounded(px(SHAPE_MD_PX)))
        .child(icon("plus", ICON_12_PX, p.primary))
        .child(label.into())
}

/// A single-choice connected button group: the options sit hair-apart on one
/// track and the chosen one becomes a pill.
fn urgency_group(i: usize, current: Option<UrgencyLevel>, p: &MandaraPalette) -> Div {
    use mandara_ui::components::chips::{Place, connected_corners};
    use mandara_ui::components::surfaces::Surface as _;
    let rtl = mandara_ui::bidi::rtl();
    let count = URGENCY_CHOICES.len();
    let mut group = div().row().items_center().gap(px(SPACE_3_PX));
    for (n, (value, label)) in URGENCY_CHOICES.into_iter().enumerate() {
        let chosen = current == value;
        let corners = connected_corners(Place::in_reading_order(n, count, rtl), chosen, URGENCY_H_PX);
        group = group.child(
            div()
                .id(SharedString::from(format!("nrule-{i}-u{n}")))
                .h(px(URGENCY_H_PX))
                .px(px(M3_CHIP_PAD_X_PX))
                .flex_none()
                .row()
                .items_center()
                .with_corners(corners)
                .cursor_pointer()
                .text_size(px(TEXT_12_5_PX))
                .when(chosen, |el| el.bg(p.primary_container.hsla()).text_color(p.primary.hsla()).font_weight(FontWeight::MEDIUM))
                .when(!chosen, |el| el.bg(p.surface_container_high.hsla()).text_color(p.on_surface_variant.hsla()).hover(|s| s.bg(p.on_surface.with_alpha(ALPHA_8).hsla())))
                .active(|s| s.rounded(px(SHAPE_MD_PX)))
                .child(t(label))
                .on_click(move |_: &ClickEvent, _, cx| {
                    update_config(cx, |c| {
                        if let Some(r) = c.notifications.rules.get_mut(i) {
                            r.set_urgency = value;
                        }
                    })
                }),
        );
    }
    group
}

// ── Privacy page pieces ───────────────────────────────────────────────

/// The ignore lists: side by side when the page is wide, stacked when not.
const IGNORE_GRID: CardGrid = CardGrid { min_w: 300.0, max_w: 560.0, gap: SPACE_12_PX };
/// The widest an ignored app's name grows in its chip before an ellipsis.
const IGNORE_CHIP_MAX_W_PX: f32 = 260.0;
/// A locked row's control, dimmed but still readable (its saved value stays visible).
const PRIVACY_LOCKED_ALPHA: f32 = ALPHA_45;
/// The camera re-check interval's range in seconds: the registry slider's.
const CAMERA_POLL_MIN_S: u64 = 1;
const CAMERA_POLL_MAX_S: u64 = 30;

/// One device the privacy indicators watch: its switch and ignore list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Device {
    Microphone,
    Camera,
    Screen,
}

impl Device {
    /// The three devices, in the page's order.
    const ALL: [Device; 3] = [Device::Microphone, Device::Camera, Device::Screen];

    /// Its key in element ids.
    fn key(self) -> &'static str {
        match self {
            Device::Microphone => "mic",
            Device::Camera => "camera",
            Device::Screen => "screen",
        }
    }

    /// The icon naming it.
    fn glyph(self) -> &'static str {
        match self {
            Device::Microphone => "mic",
            Device::Camera => "camera",
            Device::Screen => "monitor",
        }
    }

    /// Its name (an existing registry string).
    fn title(self) -> &'static str {
        mandara_i18n::tk(match self {
            Device::Microphone => "Microphone",
            Device::Camera => "Camera",
            Device::Screen => "Screen sharing",
        })
    }

    /// What its indicator shows (the registry's help).
    fn help(self) -> &'static str {
        mandara_i18n::tk(match self {
            Device::Microphone => "Apps recording sound (meters and visualizers don't count)",
            Device::Camera => "Apps with a camera open",
            Device::Screen => "Screen casts through the desktop portal (tools that capture directly can't be seen)",
        })
    }

    /// Whether its own switch is on.
    fn mine(self, cfg: &ShellConfig) -> bool {
        match self {
            Device::Microphone => cfg.privacy.microphone,
            Device::Camera => cfg.privacy.camera,
            Device::Screen => cfg.privacy.screen_share,
        }
    }

    fn set_mine(self, cfg: &mut ShellConfig, on: bool) {
        match self {
            Device::Microphone => cfg.privacy.microphone = on,
            Device::Camera => cfg.privacy.camera = on,
            Device::Screen => cfg.privacy.screen_share = on,
        }
    }

    /// Whether it is watched at all: the master switch and its own.
    fn shown(self, cfg: &ShellConfig) -> bool {
        cfg.privacy.indicators && self.mine(cfg)
    }

    /// The apps it never reports.
    fn ignored(self, cfg: &ShellConfig) -> &[String] {
        match self {
            Device::Microphone => &cfg.privacy.ignore_microphone,
            Device::Camera => &cfg.privacy.ignore_camera,
            Device::Screen => &cfg.privacy.ignore_screen_share,
        }
    }

    /// The list to edit.
    fn ignored_mut(self, cfg: &mut ShellConfig) -> &mut Vec<String> {
        match self {
            Device::Microphone => &mut cfg.privacy.ignore_microphone,
            Device::Camera => &mut cfg.privacy.ignore_camera,
            Device::Screen => &mut cfg.privacy.ignore_screen_share,
        }
    }
}

/// What a privacy switch edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Switch {
    Master,
    Device(Device),
}

impl Switch {
    fn on(self, cfg: &ShellConfig) -> bool {
        match self {
            Switch::Master => cfg.privacy.indicators,
            Switch::Device(device) => device.mine(cfg),
        }
    }

    /// Flips its field from the live config (never a stale frame's value).
    fn flip(self, cfg: &mut ShellConfig) {
        let on = !self.on(cfg);
        match self {
            Switch::Master => cfg.privacy.indicators = on,
            Switch::Device(device) => device.set_mine(cfg, on),
        }
    }
}

/// The camera interval at `fraction` of its slider, in whole seconds.
fn poll_seconds(fraction: f32) -> u64 {
    let span = (CAMERA_POLL_MAX_S - CAMERA_POLL_MIN_S) as f32;
    (CAMERA_POLL_MIN_S as f32 + span * fraction.clamp(0.0, 1.0)).round() as u64
}

/// The slider fraction showing `seconds`.
fn poll_fraction(seconds: u64) -> f32 {
    let span = (CAMERA_POLL_MAX_S - CAMERA_POLL_MIN_S) as f32;
    (seconds.clamp(CAMERA_POLL_MIN_S, CAMERA_POLL_MAX_S) - CAMERA_POLL_MIN_S) as f32 / span
}

/// The interval's readout: the value under the knob while held, else saved.
fn poll_readout(id: &SharedString, saved: u64) -> u64 {
    mandara_ui::slider_model::held(&gpui::ElementId::Name(id.clone())).map_or(saved, poll_seconds)
}

/// A switch at a row's end: a 48 px touch target around the M3 switch, or a
/// dimmed, inert one while the row is locked.
fn switch_control(id: SharedString, switch: Switch, on: bool, locked: bool, p: &MandaraPalette) -> AnyElement {
    let target = div().id(id).h(px(M3_TOUCH_TARGET_PX)).flex_none().row().items_center();
    if locked {
        return target.child(div().opacity(PRIVACY_LOCKED_ALPHA).child(expressive::switch(on, p))).into_any_element();
    }
    target.cursor_pointer().child(expressive::switch(on, p)).on_click(move |_: &ClickEvent, _, cx| update_config(cx, move |c| switch.flip(c))).into_any_element()
}

/// One M3 grouped settings row: an icon tile, the label over its help (and why
/// it is locked), and the control at the end; on a narrow page the control
/// drops under the text.
fn setting_row(label: &'static str, help: &'static str, glyph: &'static str, accent: bool, reason: Option<&'static str>, control: AnyElement, stack: bool, p: &MandaraPalette) -> AnyElement {
    let text = div()
        .flex_1()
        .min_w(px(0.0))
        .row()
        .flex_col()
        .cross_start()
        .gap(px(SPACE_3_PX))
        .child(div().w_full().text_size(px(TEXT_14_5_PX)).font_weight(FontWeight::MEDIUM).child(mandara_ui::bidi::paragraph(t(label))))
        .when(!help.is_empty(), |el| el.child(div().max_w(px(TEXT_MEASURE_PX)).text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(t(help)))))
        .when_some(reason, |el, why| {
            el.child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_6_PX))
                    .text_size(px(TEXT_12_PX))
                    .text_color(p.on_surface_variant.hsla())
                    .child(icon("lock", ICON_12_PX, p.on_surface_variant))
                    .child(mandara_ui::bidi::paragraph(t(why))),
            )
        });
    let lead = div().flex_1().min_w(px(0.0)).row().items_center().gap(px(GROUP_ROW_GAP_PX)).child(grouped::tile(glyph, accent, p)).child(text);
    let row = div().w_full().min_h(px(M3_ROW_MIN_H_PX)).px(px(M3_ROW_PAD_X_PX)).py(px(M3_ROW_PAD_Y_PX)).row();
    if stack {
        row.flex_col().cross_start().gap(px(SPACE_10_PX)).child(lead.w_full()).child(div().pad_start(px(GROUP_TILE_PX + GROUP_ROW_GAP_PX)).child(control)).into_any_element()
    } else {
        row.items_center().justify_between().gap(px(M3_ROW_GAP_PX)).child(lead).child(control).into_any_element()
    }
}

/// A locked value where a control would be: the saved value, dimmed.
fn locked_value(text: String, p: &MandaraPalette) -> AnyElement {
    div()
        .h(px(M3_CHIP_H_PX))
        .px(px(M3_CHIP_PAD_X_PX))
        .flex_none()
        .rounded_full()
        .bg(p.surface_container_high.hsla())
        .text_color(p.on_surface_variant.hsla())
        .text_size(px(TEXT_12_5_PX))
        .font_weight(FontWeight::MEDIUM)
        .font_features(mandara_ui::fonts::tabular_nums())
        .row()
        .items_center()
        .opacity(PRIVACY_LOCKED_ALPHA)
        .child(mandara_ui::bidi::ltr_isolate(&text))
        .into_any_element()
}

/// The camera interval slider with its tabular readout.
fn poll_slider(id: SharedString, saved: u64, p: &MandaraPalette) -> AnyElement {
    let fraction = poll_fraction(saved);
    let shown = poll_readout(&id, saved);
    div()
        .row()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_12_PX))
        .child(div().w(px(DIM_220_PX)).max_w_full().child(mandara_ui::kit::slider_with_label(
            id,
            fraction,
            p,
            |f| format!("{} s", poll_seconds(f)).into(),
            move |f, window, cx| {
                let seconds = poll_seconds(f);
                update_config(cx, move |c| c.privacy.camera_poll_s = seconds);
                // At most one value a frame reaches the config.
                mandara_ui::slider_model::next_frame(window)
            },
        )))
        .child(
            div()
                .min_w(px(DIM_76_PX))
                .text_end()
                .text_size(px(TEXT_14_PX))
                .font_weight(FontWeight::MEDIUM)
                .font_features(mandara_ui::fonts::tabular_nums())
                .text_color(p.on_surface_variant.hsla())
                .child(mandara_ui::bidi::ltr_isolate(&format!("{shown} s"))),
        )
        .into_any_element()
}

/// The /privacy/* settings as M3 grouped rows: the master switch, each
/// device, and the camera interval, locked with a reason while they can't apply.
fn privacy_indicators(cfg: &ShellConfig, p: &MandaraPalette, stack: bool) -> AnyElement {
    let master = cfg.privacy.indicators;
    let mut rows = div().w_full().min_w(px(0.0)).rounded(px(SHAPE_XL_PX)).bg(p.surface_container_low.hsla()).py(px(SPACE_6_PX)).row().flex_col();
    rows = rows.child(setting_row(
        mandara_i18n::tk("Privacy indicators"),
        mandara_i18n::tk("A bar chip (the Privacy plugin) and a pill while apps use your microphone, camera or screen"),
        "shield",
        master,
        None,
        switch_control("privacy-master".into(), Switch::Master, master, false, p),
        stack,
        p,
    ));
    for device in Device::ALL {
        let on = device.mine(cfg);
        let locked = !master;
        rows = rows.child(setting_row(
            device.title(),
            device.help(),
            device.glyph(),
            master && on,
            locked.then_some(mandara_i18n::tk("Turn on Privacy indicators first")),
            switch_control(SharedString::from(format!("privacy-{}", device.key())), Switch::Device(device), on, locked, p),
            stack,
            p,
        ));
    }
    let poll = cfg.privacy.camera_poll_s;
    let poll_reason = if !master {
        Some(mandara_i18n::tk("Turn on Privacy indicators first"))
    } else if !cfg.privacy.camera {
        Some(mandara_i18n::tk("Turn on Camera first"))
    } else {
        None
    };
    let poll_control = match poll_reason {
        Some(_) => locked_value(format!("{poll} s"), p),
        None => poll_slider(SharedString::from("privacy-camera-poll"), poll, p),
    };
    rows = rows.child(setting_row(
        mandara_i18n::tk("Camera check interval"),
        mandara_i18n::tk("Only used when the system can't report camera use instantly"),
        "timer",
        master && cfg.privacy.camera,
        poll_reason,
        poll_control,
        stack,
        p,
    ));
    rows.into_any_element()
}

/// The hero: the shield, what the indicators do, and each device's state and
/// ignored-app count, from the real config.
fn privacy_hero(cfg: &ShellConfig, p: &MandaraPalette) -> AnyElement {
    let wash = mandara_core::oklab_gradient(M3_HERO_GRADIENT_DEG, p.primary_container, p.primary_container.mix(p.tertiary, ALPHA_18));
    let segments = Device::ALL.into_iter().map(|device| device_segment(device, cfg, p));
    div()
        .w_full()
        .min_w(px(0.0))
        .relative()
        .overflow_hidden()
        .rounded(px(SHAPE_XL_PX))
        .bg(p.primary_container.hsla())
        .child(div().absolute().inset_0().bg(wash))
        .child(
            div()
                .relative()
                .p(px(SPACE_20_PX))
                .row()
                .flex_col()
                .gap(px(SPACE_14_PX))
                .child(
                    div()
                        .row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(SPACE_14_PX))
                        .child(div().size(px(DIM_56_PX)).flex_none().rounded(px(SHAPE_LG_PX)).bg(p.primary.with_alpha(ALPHA_14).hsla()).row().items_center().justify_center().child(icon("shield", ICON_26_PX, p.primary)))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(DIM_200_PX))
                                .row()
                                .flex_col()
                                .cross_start()
                                .gap(px(SPACE_4_PX))
                                .child(div().text_size(px(M3_EYEBROW_PX)).font_weight(FontWeight::MEDIUM).text_color(p.primary.hsla()).child(t("Privacy")))
                                .child(div().text_size(px(TEXT_20_PX)).font_weight(FontWeight::SEMIBOLD).text_color(p.on_surface.hsla()).child(t("Privacy at a glance")))
                                .child(
                                    div()
                                        .max_w(px(TEXT_MEASURE_PX))
                                        .text_size(px(TEXT_12_5_PX))
                                        .line_height(px(LEADING_17_PX))
                                        .text_color(p.on_surface_variant.hsla())
                                        .child(mandara_ui::bidi::paragraph(t("Mandara shows when an app uses your microphone, camera or screen. It never hears or sees the content."))),
                                ),
                        ),
                )
                .child(div().row().flex_wrap().gap(px(SPACE_8_PX)).children(segments)),
        )
        .into_any_element()
}

/// One device in the hero: its glyph, name, on/off state and how many apps it
/// never reports.
fn device_segment(device: Device, cfg: &ShellConfig, p: &MandaraPalette) -> Div {
    let on = device.shown(cfg);
    let count = device.ignored(cfg).len();
    let (bg, ink) = if on { (p.primary.with_alpha(ALPHA_14), p.primary) } else { (p.on_surface.with_alpha(ALPHA_6), p.on_surface_variant) };
    div()
        .flex_1()
        .min_w(px(DIM_200_PX))
        .min_h(px(DIM_44_PX))
        .px(px(SPACE_12_PX))
        .py(px(SPACE_8_PX))
        .rounded(px(SHAPE_LG_PX))
        .bg(bg.hsla())
        .row()
        .items_center()
        .gap(px(SPACE_8_PX))
        .child(icon(device.glyph(), ICON_16_PX, ink))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .row()
                .flex_col()
                .gap(px(SPACE_3_PX))
                .child(div().truncate().text_size(px(TEXT_12_5_PX)).font_weight(FontWeight::MEDIUM).text_color(p.on_surface.hsla()).child(t(device.title())))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(SPACE_5_PX))
                        .text_size(px(TEXT_10_5_PX))
                        .text_color(p.on_surface_variant.hsla())
                        .child(div().size(px(DIM_6_PX)).flex_none().rounded_full().bg(if on { p.success_emerald.hsla() } else { p.outline.hsla() }))
                        .child(t(if on { "On" } else { "Off" })),
                ),
        )
        .child(ignored_count(count, p))
}

/// How many apps a device never reports: a tonal count pill.
fn ignored_count(count: usize, p: &MandaraPalette) -> AnyElement {
    let (bg, ink) = if count > 0 { (p.primary.with_alpha(ALPHA_14), p.primary) } else { (p.on_surface.with_alpha(ALPHA_6), p.on_surface_variant) };
    div()
        .h(px(M3_BADGE_H_PX))
        .px(px(SPACE_8_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .justify_center()
        .bg(bg.hsla())
        .text_color(ink.hsla())
        .text_size(px(M3_LABEL_PX))
        .font_weight(FontWeight::MEDIUM)
        .font_features(mandara_ui::fonts::tabular_nums())
        .child(tf("{count} ignored", &[("count", &count)]))
        .into_any_element()
}

/// What the indicators can and can't see, and where the ignore lists live.
fn privacy_explainer(p: &MandaraPalette) -> AnyElement {
    let line = |glyph: &'static str, title: &'static str, caption: &'static str| {
        div()
            .row()
            .items_start()
            .gap(px(SPACE_10_PX))
            .child(div().size(px(DIM_32_PX)).flex_none().rounded(px(SHAPE_SM_PX)).bg(p.surface_container_high.hsla()).row().items_center().justify_center().child(icon(glyph, ICON_16_PX, p.on_surface_variant)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_3_PX))
                    .child(div().text_size(px(TEXT_13_5_PX)).font_weight(FontWeight::MEDIUM).child(mandara_ui::bidi::paragraph(t(title))))
                    .child(div().text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(t(caption)))),
            )
    };
    div()
        .w_full()
        .min_w(px(0.0))
        .rounded(px(SHAPE_XL_PX))
        .bg(p.surface_container_low.hsla())
        .p(px(SPACE_20_PX))
        .row()
        .flex_col()
        .gap(px(SPACE_12_PX))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(SPACE_10_PX))
                .child(div().size(px(DIM_36_PX)).flex_none().rounded(px(SHAPE_MD_PX)).bg(p.primary_container.hsla()).row().items_center().justify_center().child(icon("eye", ICON_17_PX, p.primary)))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(M3_TITLE_PX)).font_weight(FontWeight::SEMIBOLD).child(t("What Mandara can see"))),
        )
        .child(line("mic", mandara_i18n::tk("Microphone"), mandara_i18n::tk("Only that an app is using it, never what it hears.")))
        .child(line("camera", mandara_i18n::tk("Camera"), mandara_i18n::tk("Only that an app has it open, never what it sees.")))
        .child(line("monitor", mandara_i18n::tk("Screen sharing"), mandara_i18n::tk("Only that an app is sharing or recording it, never the picture.")))
        .child(
            div()
                .pt(px(SPACE_4_PX))
                .row()
                .items_center()
                .gap(px(SPACE_6_PX))
                .text_size(px(TEXT_12_PX))
                .text_color(p.on_surface_variant.hsla())
                .child(icon("lock", ICON_12_PX, p.on_surface_variant))
                .child(mandara_ui::bidi::paragraph(t("Ignore lists are matched locally and stay on this computer."))),
        )
        .into_any_element()
}

impl StudioView {
    fn notification_rule_card(&mut self, i: usize, rule: &NotificationRule, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let stack = self.stack_rows;
        let field = |this: &mut Self, key: &str, value: &str, placeholder: &'static str, apply: fn(&mut NotificationRule, String), cx: &mut Context<Self>| {
            this.list_field(
                format!("nrule-{i}-{key}"),
                value,
                placeholder,
                Rc::new(move |cfg: &mut ShellConfig, v: String| {
                    if let Some(r) = cfg.notifications.rules.get_mut(i) {
                        apply(r, v);
                    }
                }),
                cx,
            )
        };
        let app = field(self, "app", &rule.app, t("App, e.g. Spotify or ^discord$"), |r, v| r.app = v.trim().to_string(), cx);
        let summary = field(self, "summary", &rule.summary, t("Title contains (optional)"), |r, v| r.summary = v.trim().to_string(), cx);
        let body = field(self, "body", &rule.body, t("Text contains (optional)"), |r, v| r.body = v.trim().to_string(), cx);
        let timeout = field(
            self,
            "timeout",
            &rule.timeout.map(|s| format!("{s}")).unwrap_or_default(),
            t("Seconds (empty: default)"),
            |r, v| r.timeout = v.trim().parse::<f32>().ok().filter(|s| *s >= 0.0),
            cx,
        );
        let problem = [rule.app.as_str(), rule.summary.as_str(), rule.body.as_str()].into_iter().find_map(regex_problem);
        let matches_all = rule.app.trim().is_empty() && rule.summary.trim().is_empty() && rule.body.trim().is_empty() && rule.category.trim().is_empty();
        let toggle = |id: &str, label: &'static str, on: bool, flip: fn(&mut NotificationRule), p: &MandaraPalette| {
            filter_chip(SharedString::from(format!("nrule-{i}-{id}")), t(label), on, p).on_click(move |_: &ClickEvent, _, cx| {
                update_config(cx, |c| {
                    if let Some(r) = c.notifications.rules.get_mut(i) {
                        flip(r);
                    }
                })
            })
        };
        let mut effects = div().row().flex_wrap().gap(px(SPACE_6_PX));
        effects = effects
            .child(toggle("block", mandara_i18n::tk("Block"), rule.block, |r| r.block = !r.block, p))
            .when(!rule.block, |el| {
                el.child(toggle("popup", mandara_i18n::tk("Popup"), rule.popup, |r| r.popup = !r.popup, p))
                    .child(toggle("history", mandara_i18n::tk("History"), rule.history, |r| r.history = !r.history, p))
                    .child(toggle("sound", mandara_i18n::tk("Sound"), rule.sound, |r| r.sound = !r.sound, p))
                    .child(toggle("dnd", mandara_i18n::tk("Through do not disturb"), rule.bypass_dnd, |r| r.bypass_dnd = !r.bypass_dnd, p))
            });
        let urgency = div()
            .row()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_10_PX))
            .child(div().flex_none().text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).child(t("Urgency")))
            .child(urgency_group(i, rule.set_urgency, p));
        let popup_time = div()
            .row()
            .items_center()
            .gap(px(SPACE_8_PX))
            .child(div().flex_none().text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).child(t("Popup time")))
            .child(div().w(px(DIM_180_PX)).flex_none().child(timeout));
        let enabled = rule.enabled;
        let delete = div()
            .id(SharedString::from(format!("nrule-{i}-del")))
            .size(px(RULE_SEAT_PX))
            .flex_none()
            .rounded_full()
            .row()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.urgent_coral.with_alpha(ALPHA_14).hsla()))
            .active(|s| s.bg(p.urgent_coral.with_alpha(ALPHA_22).hsla()))
            .child(icon("trash", ICON_16_PX, p.on_surface_variant))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.list_fields.clear();
                update_config(cx, |c| {
                    if i < c.notifications.rules.len() {
                        c.notifications.rules.remove(i);
                    }
                });
            }));
        let switch = div()
            .id(SharedString::from(format!("nrule-{i}-on")))
            .h(px(M3_TOUCH_TARGET_PX))
            .flex_none()
            .row()
            .items_center()
            .cursor_pointer()
            .child(expressive::switch(enabled, p))
            .on_click(move |_: &ClickEvent, _, cx| {
                update_config(cx, |c| {
                    if let Some(r) = c.notifications.rules.get_mut(i) {
                        r.enabled = !r.enabled;
                    }
                })
            });
        let (avatar_bg, avatar_ink) = if enabled { (p.primary_container, p.primary) } else { (p.surface_container_high, p.on_surface_variant) };
        let avatar = div()
            .size(px(RULE_SEAT_PX))
            .flex_none()
            .rounded(px(SHAPE_SM_PX))
            .bg(avatar_bg.hsla())
            .row()
            .items_center()
            .justify_center()
            .text_size(px(TEXT_14_PX))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(avatar_ink.hsla())
            .font_features(mandara_ui::fonts::tabular_nums())
            .child(format!("{}", i + 1));
        div()
            .w_full()
            .p(px(SPACE_16_PX))
            .rounded(px(SHAPE_LG_PX))
            .bg(p.surface_container_low.hsla())
            .when(!enabled, |el| el.opacity(ALPHA_60))
            .row()
            .flex_col()
            .gap(px(SPACE_14_PX))
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_12_PX))
                    .child(avatar)
                    .child(div().flex_1().min_w(px(0.0)).child(app))
                    .child(switch)
                    .child(delete),
            )
            .child(div().row().when(stack, |el| el.flex_col()).gap(px(SPACE_10_PX)).child(div().flex_1().min_w(px(0.0)).child(summary)).child(div().flex_1().min_w(px(0.0)).child(body)))
            .child(effects)
            .child(
                div()
                    .row()
                    .flex_wrap()
                    .when(stack, |el| el.flex_col().cross_start())
                    .when(!stack, |el| el.items_center())
                    .gap(px(SPACE_12_PX))
                    .child(urgency)
                    .when(!rule.block, |el| el.child(popup_time)),
            )
            .when_some(problem, |el, msg| el.child(expressive::badge(t(msg), p.urgent_coral.with_alpha(ALPHA_15), p.urgent_coral)))
            .when(matches_all, |el| el.child(expressive::badge(t("Matches every notification"), p.warning_amber.with_alpha(ALPHA_15), p.warning_amber)))
            .into_any_element()
    }

    /// The per-app rules editor.
    fn notification_rules(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let rules = cfg.notifications.rules.clone();
        let mut list = div().row().flex_col().gap(px(SPACE_10_PX));
        for (i, rule) in rules.iter().enumerate() {
            list = list.child(self.notification_rule_card(i, rule, p, cx));
        }
        // One-click rules for apps that notified recently.
        let recent: Vec<String> = recent_apps().into_iter().filter(|a| !rules.iter().any(|r| r.app == exact(a) || r.app.eq_ignore_ascii_case(a))).take(RECENT_APPS).collect();
        let has_recent = !recent.is_empty();
        let add = button("nrule-add", "plus", t("Add rule"), true, p).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.list_fields.clear();
            update_config(cx, |c| c.notifications.rules.push(NotificationRule::default()));
        }));
        let mut quick = div().row().flex_wrap().items_center().gap(px(SPACE_6_PX));
        if has_recent {
            quick = quick.child(div().text_size(px(TEXT_12_PX)).text_color(p.on_surface_variant.hsla()).child(t("Recent apps:")));
            for (n, app) in recent.into_iter().enumerate() {
                let pattern = exact(&app);
                quick = quick.child(suggestion_chip(SharedString::from(format!("nrule-recent-{n}")), app, p).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.list_fields.clear();
                    let rule = NotificationRule::for_app(&pattern);
                    update_config(cx, |c| c.notifications.rules.push(rule));
                })));
            }
        }
        let body = if rules.is_empty() {
            // A designed empty state: the bell's seat, the promise and the
            // two ways to start (the filled action, a recent app).
            list.child(
                div()
                    .w_full()
                    .rounded(px(SHAPE_LG_PX))
                    .bg(p.surface_container_low.hsla())
                    .px(px(SPACE_20_PX))
                    .py(px(SPACE_24_PX))
                    .row()
                    .flex_col()
                    .items_center()
                    .gap(px(SPACE_8_PX))
                    .child(div().size(px(DIM_56_PX)).flex_none().rounded_full().bg(p.primary_container.hsla()).row().items_center().justify_center().child(icon("bell", ICON_24_PX, p.primary)))
                    .child(div().text_size(px(M3_TITLE_PX)).font_weight(FontWeight::SEMIBOLD).child(t("No rules yet")))
                    .child(
                        div()
                            .max_w(px(TEXT_MEASURE_PX))
                            .text_center()
                            .text_size(px(TEXT_12_5_PX))
                            .line_height(px(LEADING_17_PX))
                            .text_color(p.on_surface_variant.hsla())
                            .child(mandara_ui::bidi::paragraph(t("Every app follows the settings above until you add one."))),
                    )
                    .child(div().pt(px(SPACE_4_PX)).child(add))
                    .when(has_recent, |el| el.child(quick)),
            )
        } else {
            list.child(div().row().flex_wrap().items_center().gap(px(SPACE_10_PX)).child(add).when(has_recent, |el| el.child(quick)))
        };
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .child(
                div()
                    .row()
                    .flex_col()
                    .gap(px(SPACE_4_PX))
                    .child(
                        div()
                            .row()
                            .items_center()
                            .gap(px(SPACE_8_PX))
                            .child(div().text_size(px(M3_TITLE_PX)).font_weight(FontWeight::SEMIBOLD).child(t("Per-app rules")))
                            .child(expressive::badge(rules.len().to_string(), p.primary_container, p.primary)),
                    )
                    .child(div().max_w(px(TEXT_MEASURE_PX)).text_size(px(TEXT_12_5_PX)).line_height(px(LEADING_17_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(t("The first matching rule decides. Patterns are case-insensitive regular expressions; plain words match anywhere. Also from the command line: `mandara msg notifications rules add silent Spotify`.")))),
            )
            .child(body)
            .into_any_element()
    }

    pub(super) fn notifications_page(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        use registry::alert_settings::{POPUP_CONTENT, POPUPS, TIMEOUTS};
        let popup = |s: &&registry::Setting| s.group == POPUPS || s.group == POPUP_CONTENT || s.group == TIMEOUTS;
        let first = self.rows(registry::in_section(Section::Notifications).filter(popup), cfg, p, cx);
        let rules = self.notification_rules(cfg, p, cx);
        let rest = self.rows(registry::in_section(Section::Notifications).filter(|s| !popup(s)), cfg, p, cx);
        div()
            .row()
            .flex_col()
            .gap(px(GROUP_SECTION_GAP_PX))
            .child(section("Popups", first, p))
            .child(section("Rules", rules, p))
            .child(section("More", rest, p))
            .into_any_element()
    }

    /// One ignore list (`[privacy] ignore_*`) as removable chips plus a field.
    pub(super) fn ignore_list(&mut self, key: &'static str, title: &'static str, list: &[String], get: fn(&mut ShellConfig) -> &mut Vec<String>, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let field = self.list_field(
            format!("ignore-{key}"),
            "",
            t("App name or pattern, then Enter"),
            Rc::new(move |cfg: &mut ShellConfig, v: String| {
                let v = v.trim().to_string();
                let list = get(cfg);
                if !v.is_empty() && !list.contains(&v) {
                    list.push(v);
                }
            }),
            cx,
        );
        let mut chips = div().row().flex_wrap().gap(px(SPACE_6_PX));
        for (n, item) in list.iter().enumerate() {
            let item2 = item.clone();
            chips = chips.child(
                chip(SharedString::from(format!("ignore-{key}-{n}")), item.clone(), false, p).child(icon("close", ICON_12_PX, p.on_surface_variant)).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.list_fields.clear();
                    let item = item2.clone();
                    update_config(cx, move |c| get(c).retain(|x| *x != item));
                })),
            );
        }
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_8_PX))
            .child(div().text_size(px(TEXT_13_PX)).font_weight(FontWeight::MEDIUM).child(t(title)))
            .when(!list.is_empty(), |el| el.child(chips))
            .child(field)
            .into_any_element()
    }

    /// One device's ignore list (`[privacy] ignore_*`): its tile, count,
    /// removable chips and the field that adds an app or pattern.
    fn privacy_ignore_card(&mut self, device: Device, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let list = device.ignored(cfg);
        let count = list.len();
        let field = self.list_field(
            format!("privacy-ignore-{}", device.key()),
            "",
            t("App name or pattern, then Enter"),
            Rc::new(move |cfg: &mut ShellConfig, v: String| {
                let v = v.trim().to_string();
                let list = device.ignored_mut(cfg);
                if !v.is_empty() && !list.contains(&v) {
                    list.push(v);
                }
            }),
            cx,
        );
        let mut chips = div().row().flex_wrap().gap(px(SPACE_6_PX));
        for (n, item) in list.iter().enumerate() {
            let shown = item.clone();
            let removed = item.clone();
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("privacy-ignore-{}-{n}", device.key())))
                    .h(px(M3_CHIP_H_PX))
                    .px(px(M3_CHIP_PAD_X_PX))
                    .flex_none()
                    .max_w_full()
                    .rounded_full()
                    .row()
                    .items_center()
                    .gap(px(SPACE_6_PX))
                    .cursor_pointer()
                    .bg(p.surface_container_high.hsla())
                    .text_color(p.on_surface.hsla())
                    .text_size(px(TEXT_12_5_PX))
                    .hover(|s| s.bg(p.urgent_coral.with_alpha(ALPHA_10).hsla()))
                    .active(|s| s.rounded(px(SHAPE_MD_PX)))
                    .child(div().min_w(px(0.0)).max_w(px(IGNORE_CHIP_MAX_W_PX)).truncate().child(shown))
                    .child(icon("close", ICON_12_PX, p.on_surface_variant))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.list_fields.clear();
                        let removed = removed.clone();
                        update_config(cx, move |c| device.ignored_mut(c).retain(|x| *x != removed));
                    })),
            );
        }
        let badge = expressive::badge(count.to_string(), if count > 0 { p.primary_container } else { p.surface_container_high }, if count > 0 { p.primary } else { p.on_surface_variant });
        div()
            .w_full()
            .min_w(px(0.0))
            .rounded(px(SHAPE_XL_PX))
            .bg(p.surface_container_low.hsla())
            .p(px(SPACE_16_PX))
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .child(
                div()
                    .row()
                    .items_center()
                    .gap(px(SPACE_10_PX))
                    .child(grouped::tile(device.glyph(), count > 0, p))
                    .child(div().flex_1().min_w(px(0.0)).text_size(px(M3_TITLE_PX)).font_weight(FontWeight::MEDIUM).child(t(device.title())))
                    .child(badge),
            )
            .when(count == 0, |el| {
                el.child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(SPACE_6_PX))
                        .text_size(px(TEXT_12_5_PX))
                        .text_color(p.on_surface_variant.hsla())
                        .child(icon("eye-off", ICON_14_PX, p.on_surface_variant))
                        .child(t("No apps ignored yet.")),
                )
            })
            .when(count > 0, |el| el.child(chips))
            .child(field)
            .into_any_element()
    }

    /// The three ignore lists over the caption explaining their patterns.
    fn privacy_ignore_section(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let cards = Device::ALL.map(|device| self.privacy_ignore_card(device, cfg, p, cx));
        let lists = grid::fit(self.page.column_w, IGNORE_GRID).balanced(Device::ALL.len()).render(cards);
        div()
            .row()
            .flex_col()
            .gap(px(SPACE_10_PX))
            .child(
                div()
                    .max_w(px(TEXT_MEASURE_PX))
                    .text_size(px(TEXT_12_5_PX))
                    .line_height(px(LEADING_17_PX))
                    .text_color(p.on_surface_variant.hsla())
                    .child(mandara_ui::bidi::paragraph(t("Apps you trust, e.g. a voice assistant that always listens. Case-insensitive regular expressions."))),
            )
            .child(lists)
            .into_any_element()
    }

    pub(super) fn privacy_page(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let stack = self.stack_rows;
        let hero = privacy_hero(cfg, p);
        let indicators = privacy_indicators(cfg, p, stack);
        let ignore = self.privacy_ignore_section(cfg, p, cx);
        // The one registry row left on this page: offline mode, under Network.
        let network = self.rows(registry::in_section(Section::Privacy).filter(|s| s.path == "/general/offline"), cfg, p, cx);
        let explainer = privacy_explainer(p);
        let placed = [&cfg.bar.left, &cfg.bar.center, &cfg.bar.right].iter().any(|z| z.iter().any(|id| id == "privacy"));
        let chip_note = (!placed && cfg.privacy.indicators).then(|| {
            let open = button("privacy-open-bars", Section::Bars.icon(), Section::Bars.label(), false, p).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.show(Section::Bars, cx)));
            div()
                .w_full()
                .min_w(px(0.0))
                .rounded(px(SHAPE_XL_PX))
                .bg(p.surface_container_low.hsla())
                .p(px(SPACE_16_PX))
                .row()
                .flex_wrap()
                .items_center()
                .gap(px(SPACE_12_PX))
                .child(div().size(px(DIM_40_PX)).flex_none().rounded(px(SHAPE_MD_PX)).bg(p.primary_container.hsla()).row().items_center().justify_center().child(icon("info", ICON_17_PX, p.primary)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(DIM_200_PX))
                        .row()
                        .flex_col()
                        .gap(px(SPACE_3_PX))
                        .child(div().text_size(px(TEXT_13_5_PX)).font_weight(FontWeight::MEDIUM).child(t("The bar chip isn't placed")))
                        .child(
                            div()
                                .max_w(px(TEXT_MEASURE_PX))
                                .text_size(px(TEXT_12_5_PX))
                                .line_height(px(LEADING_17_PX))
                                .text_color(p.on_surface_variant.hsla())
                                .child(mandara_ui::bidi::paragraph(tf("Add the “{name}” plugin to the bar (Studio → Bars → Bar) to see the indicator there; on-screen displays work either way.", &[("name", &t("Privacy"))]))),
                        ),
                )
                .child(open)
        });
        div()
            .row()
            .flex_col()
            .gap(px(GROUP_SECTION_GAP_PX))
            .child(hero)
            .child(section(mandara_i18n::tk("Indicators"), indicators, p))
            .children(chip_note)
            .child(section(mandara_i18n::tk("Never report"), ignore, p))
            .child(network)
            .child(explainer)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_patterns_escape_names() {
        assert_eq!(exact("Mozilla Firefox"), "^Mozilla Firefox$");
        assert_eq!(exact("a.b"), "^a\\.b$");
    }

    #[test]
    fn a_device_is_shown_only_below_both_switches() {
        let mut cfg = ShellConfig::default();
        cfg.privacy.indicators = false;
        for device in Device::ALL {
            assert!(!device.shown(&cfg), "{} hides while the master is off", device.key());
        }
        cfg.privacy.indicators = true;
        for device in Device::ALL {
            assert!(device.shown(&cfg));
            device.set_mine(&mut cfg, false);
            assert!(!device.shown(&cfg), "{} hides while its own switch is off", device.key());
            device.set_mine(&mut cfg, true);
            assert!(device.shown(&cfg));
        }
    }

    #[test]
    fn each_device_owns_its_ignore_list() {
        let mut cfg = ShellConfig::default();
        for device in Device::ALL {
            device.ignored_mut(&mut cfg).push("Spotify".into());
            assert_eq!(device.ignored(&cfg), ["Spotify".to_string()].as_slice());
        }
        assert_eq!(cfg.privacy.ignore_microphone, vec!["Spotify".to_string()]);
        assert_eq!(cfg.privacy.ignore_camera, vec!["Spotify".to_string()]);
        assert_eq!(cfg.privacy.ignore_screen_share, vec!["Spotify".to_string()]);
    }

    #[test]
    fn switches_flip_only_their_own_field() {
        let mut cfg = ShellConfig::default();
        Switch::Master.flip(&mut cfg);
        assert!(!cfg.privacy.indicators);
        for device in Device::ALL {
            let before = device.mine(&cfg);
            Switch::Device(device).flip(&mut cfg);
            assert_eq!(device.mine(&cfg), !before, "{}", device.key());
        }
    }

    #[test]
    fn the_poll_slider_round_trips_every_second() {
        for seconds in CAMERA_POLL_MIN_S..=CAMERA_POLL_MAX_S {
            assert_eq!(poll_seconds(poll_fraction(seconds)), seconds);
        }
        assert_eq!(poll_seconds(0.0), CAMERA_POLL_MIN_S, "the track's start clamps");
        assert_eq!(poll_seconds(1.0), CAMERA_POLL_MAX_S, "the track's end clamps");
    }
}
