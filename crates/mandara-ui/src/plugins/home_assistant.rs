//! A native home dashboard. Names, values and availability come from the
//! configured server; actions always wait for its response. The panel leads
//! with a summary of the home, groups favourites by domain and gives every
//! state (not configured, connecting, an error, empty, unavailable) a
//! designed face.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder as _, px, size,
};
use mandara_config::ShellConfig;
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk};
use mandara_plugins::{ArgKind, ArgSpec, CommandSpec, PanelCx, PanelSpec, PluginInstance, PluginManifest, PluginRegistry, Zone};
use mandara_services::credentials::{Access, Key, Keyring, Provider, Secret, Store as _};
use mandara_services::home_assistant::{self as ha, Backend as _, Entity};
use mandara_theme::{Color, MandaraPalette};

use super::model_view as fn_view;
use super::settings_cache::{ConfigSettings, SettingsCache};
use super::integration::{self, Data};
use super::panel_fx::{EXPIRY_MARGIN, chip, empty_state, pill_button, readable, redraw_in, rim, section, switch};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::components::surfaces::{CardSurface as _, Fill};
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{alpha, text, tokens};

pub const ID: &str = "home-assistant";
/// The panel's own size: roomy enough for two entity rows of text beside
/// their controls, and tall enough for the summary plus a few groups before
/// the list scrolls.
const PANEL_W: f32 = 440.0;
const PANEL_H: f32 = 520.0;
const BAR_ICON_PX: f32 = 16.0;
pub const DEFAULT_REFRESH_SECS: i64 = 30;
pub const MIN_REFRESH_SECS: i64 = 5;
pub const MAX_REFRESH_SECS: i64 = 300;

// ── Layout ───────────────────────────────────────────────────────────────
//
// Material 3 Expressive: tonal cards with generous radii, grouped rows
// without dividers, one strong tone (the header's glyph seat), and a hero
// card for the home summary.

/// The panel's inner padding and the gap between its blocks.
const PAD: f32 = tokens::LG;
const GAP: f32 = tokens::MD;
/// Outer cards (the hero and each group): the M3E large radius, the group
/// card's inner padding and the near-flush gap that makes its rows read as
/// one object.
const CARD_RADIUS: f32 = 20.0;
const GROUP_PAD: f32 = tokens::SM;
const ROW_GAP: f32 = 2.0;
/// An entity row: its height, side padding, corner radius, the glyph seat
/// and the gap between its parts.
const ROW_H: f32 = 52.0;
const ROW_PAD: f32 = tokens::SM;
const ROW_RADIUS: f32 = 16.0;
const SEAT_PX: f32 = 36.0;
const SEAT_RADIUS: f32 = tokens::MD;
const SEAT_GLYPH_SHARE: f32 = 0.5;
const ROW_GAP_PX: f32 = tokens::SM + tokens::XS;
const STATE_ICON_PX: f32 = 12.0;
/// The header: its height, glyph seat and the gap to the titles.
const HEADER_H: f32 = 44.0;
const HEADER_SEAT: f32 = 40.0;
const HEADER_GAP: f32 = tokens::MD;
const TITLE_GAP: f32 = 2.0;
/// The hero card: padding, glyph seat, gap and the big count.
const HERO_PAD: f32 = tokens::LG;
const HERO_SEAT: f32 = 44.0;
const HERO_NUM_PX: f32 = 36.0;
/// The empty / status card's rings.
const EMPTY_H: f32 = 280.0;
/// The wash that turns an on toggle row into a tonal tile, and the amber
/// wash behind an error's alert glyph.
const TOGGLE_ON_ALPHA: f32 = 0.45;
const WARNING_SEAT_ALPHA: f32 = 0.16;
/// A note line's leading (wrapped errors stay readable and the panel can
/// reserve their height).
const NOTE_LEADING: f32 = 1.4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub server: String,
    pub favourites: Vec<String>,
}

/// Read the configured server and favourite order without contacting the server.
pub fn settings(cfg: &ShellConfig) -> Settings {
    Settings {
        server: cfg.plugins.setting_str(ID, "server").unwrap_or("").trim().trim_end_matches('/').into(),
        favourites: cfg.plugins.setting_str(ID, "entities").unwrap_or("").split_whitespace().map(str::to_owned).collect(),
    }
}

/// Only non-secret configuration is shared with background requests.
struct SharedSettings(Arc<Settings>);

impl ConfigSettings for SharedSettings {
    type Scope = ();

    fn resolve(config: &ShellConfig, _: mandara_i18n::Lang, (): ()) -> Self {
        Self(Arc::new(settings(config)))
    }
}

thread_local! {
    static SETTINGS: RefCell<SettingsCache<SharedSettings>> = const { RefCell::new(SettingsCache::new()) };
}

fn cached_settings(config: &Arc<ShellConfig>) -> Arc<Settings> {
    SETTINGS.with(|cache| cache.borrow_mut().get(config, mandara_i18n::language(), ()).0.clone())
}

/// Validate the server base before using it to identify a saved token.
pub fn credential_key(settings: &Settings) -> Result<Key, String> {
    let server = mandara_services::web_api::endpoint(&settings.server, "")?;
    Ok(Key { provider: Provider::HomeAssistant, server: server.trim_end_matches('/').into() })
}

/// Read only the token scoped to the currently configured Home Assistant server.
fn token(settings: &Settings) -> Result<Secret, String> {
    Keyring.read(&credential_key(settings)?, Access::Quiet)?.ok_or_else(|| t("Add your Home Assistant token in Studio").to_string())
}

fn refresh_interval(cfg: &ShellConfig) -> Duration {
    Duration::from_secs(cfg.plugins.setting(ID, "refresh_seconds", DEFAULT_REFRESH_SECS).clamp(MIN_REFRESH_SECS, MAX_REFRESH_SECS) as u64)
}

type HomeData = Rc<RefCell<Data<Arc<Settings>, Vec<Entity>>>>;
thread_local! { static DATA: RefCell<Option<HomeData>> = const { RefCell::new(None) }; }
fn data() -> HomeData { DATA.with(|slot| slot.borrow_mut().get_or_insert_with(Rc::default).clone()) }

/// Discard a disabled server's data without creating a cold cache.
pub(super) fn stop() {
    SETTINGS.with(|cache| cache.borrow_mut().clear());
    if let Some(data) = DATA.with(|slot| slot.borrow_mut().take()) { data.borrow_mut().clear(); }
}

/// Refresh the selected server outside the UI thread, coalescing pending reads.
fn refresh(settings: Arc<Settings>, force: bool, cfg: &ShellConfig, cx: &mut App) {
    if !super::lifecycle::is_on(ID, cx) { return; }
    let address = settings.clone();
    integration::load(&data(), settings, force, refresh_interval(cfg), move |_| {
        let key = token(&address)?;
        ha::Http::new().states(&address.server, &key, &address.favourites)
    }, cx);
}

type HomeAction = Rc<RefCell<integration::Action<Arc<Settings>>>>;
thread_local! { static ACTIONS: HomeAction = Rc::default(); }

/// Run one explicit entity action and refresh state after it completes.
fn act(settings: Arc<Settings>, entity: String, action: ha::Action, cx: &mut App) -> async_channel::Receiver<Result<String, String>> {
    let actions = ACTIONS.with(Rc::clone);
    let address = settings.clone();
    let views = data().borrow().views.clone();
    integration::act(&actions, settings.clone(), views, move || {
        let key = token(&address)?;
        ha::Http::new().act(&address.server, &key, &entity, action).map(|()| serde_json::json!({"ok":true}))
    }, move |cx| {
        let cfg = crate::state::config(cx).read(cx).snapshot();
        if super::lifecycle::is_on(ID, cx) && cached_settings(&cfg) == settings {
            data().borrow_mut().invalidate();
            refresh(settings, true, &cfg, cx);
        }
    }, cx)
}

/// Hide activation timestamps while preserving real sensor states and units.
fn state_label(entity: &Entity) -> String {
    match entity.state.as_str() {
        "unavailable" => t("Unavailable").into(),
        "unknown" => t("Unknown").into(),
        "on" => t("On").into(),
        "off" => t("Off").into(),
        _ if matches!(entity.domain(), "scene" | "button" | "input_button") => t("Available").into(),
        state => match &entity.unit { Some(unit) => format!("{state} {unit}"), None => state.into() },
    }
}

// ── Panel ────────────────────────────────────────────────────────────────

/// One entity's group in the dashboard, in the order the favourite first
/// appeared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Light,
    Switch,
    Fan,
    Sensor,
    Button,
    Other,
}

impl Group {
    fn of(entity: &Entity) -> Self {
        match entity.domain() {
            "light" => Self::Light,
            "switch" | "input_boolean" => Self::Switch,
            "fan" => Self::Fan,
            "sensor" => Self::Sensor,
            "button" | "input_button" => Self::Button,
            _ => Self::Other,
        }
    }

    /// The group's section label, from the shell's existing strings.
    fn label(self) -> &'static str {
        match self {
            Self::Light => t("Light"),
            Self::Switch => t("Switch"),
            Self::Fan => t("Fan"),
            Self::Sensor => t("Sensor"),
            Self::Button => t("Button"),
            Self::Other => t("Other"),
        }
    }
}

/// The favourites in display order, grouped by domain with the first
/// appearance of a domain deciding where its group sits.
fn grouped(entities: &[Entity]) -> Vec<(Group, Vec<&Entity>)> {
    let mut groups: Vec<(Group, Vec<&Entity>)> = Vec::new();
    for entity in entities.iter().take(ha::MAX_FAVOURITES) {
        let group = Group::of(entity);
        match groups.iter_mut().find(|(g, _)| *g == group) {
            Some((_, rows)) => rows.push(entity),
            None => groups.push((group, vec![entity])),
        }
    }
    groups
}

/// The glyph for an entity's domain.
fn domain_glyph(domain: &str) -> &'static str {
    match domain {
        "light" => "lightbulb",
        "switch" | "input_boolean" => "plug",
        "fan" => "wind",
        "sensor" => "gauge",
        "scene" => "sparkles",
        "script" => "terminal",
        "button" | "input_button" => "play",
        "climate" => "thermometer",
        "cover" => "window",
        "lock" => "lock",
        "media_player" => "music",
        "camera" => "camera",
        _ => "power",
    }
}

/// The glyph beside an entity's state word: the state itself, not only its colour.
fn state_glyph(entity: &Entity) -> &'static str {
    match entity.state.as_str() {
        "unavailable" => "alert",
        "unknown" => "info",
        "on" => "check",
        "off" => "circle",
        _ if matches!(entity.domain(), "scene" | "script" | "button" | "input_button") => "play",
        _ => domain_glyph(entity.domain()),
    }
}

/// A state with its value: numbers and units stay left to right in RTL text,
/// while translated words ("On", "Unavailable") follow the sentence.
fn state_text(entity: &Entity) -> String {
    let label = state_label(entity);
    if entity.unit.is_some() || label.chars().next().is_some_and(|c| c.is_ascii_digit()) { ltr_isolate(&label) } else { label }
}

/// The panel's header: a glyph seat in the one strong tone, the title and
/// the supporting line, with the settings action at the end.
fn panel_header(p: &MandaraPalette, trailing: Option<AnyElement>) -> Div {
    div()
        .h(px(HEADER_H))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("home", HEADER_SEAT, p.primary_container, p.primary))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(TITLE_GAP))
                .text_start()
                .child(div().text_size(px(text::TITLE)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().truncate().text_color(p.on_surface.hsla()).child(t("Home Assistant")))
                .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).truncate().child(t("A little closer to home"))),
        )
        .when_some(trailing, |el, t| el.child(t))
}

/// The hero: the home summary, a count of what is on with the whole list
/// as its supporting line.
fn hero(entities: &[Entity], p: &MandaraPalette) -> Div {
    let on = entities.iter().filter(|e| e.state == "on").count();
    let total = entities.len();
    tonal_card(p.surface_container_low, p)
        .p(px(HERO_PAD))
        .row()
        .items_center()
        .gap(px(HEADER_GAP))
        .child(seat("home", HERO_SEAT, p.surface_container_high, readable(p.primary, p)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(TITLE_GAP))
                .text_start()
                .child(
                    div()
                        .font_features(tabular_nums())
                        .text_size(px(HERO_NUM_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.on_surface.hsla())
                        .truncate()
                        .child(tf("{count} on", &[("count", &on)])),
                )
                .child(div().text_size(px(text::BODY_S)).text_color(p.on_surface_variant.hsla()).truncate().child(tf("{count} items", &[("count", &total)]))),
        )
}

/// A glyph on its tonal seat.
fn seat(icon_name: &'static str, side: f32, fill: Color, ink: Color) -> Div {
    div()
        .size(px(side))
        .flex_none()
        .rounded(px(crate::style::radius(SEAT_RADIUS)))
        .bg(fill.hsla())
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_name, side * SEAT_GLYPH_SHARE, ink))
}

/// A tonal card: the shared card designs over a flat palette fill.
fn tonal_card(fill: Color, p: &MandaraPalette) -> Div {
    div().clipped_card_surface(crate::style::radius(CARD_RADIUS), Fill(fill, None), rim(p), p)
}

/// One entity: its domain seat, name and self-naming state, with the
/// control the entity supports at the end. An on toggle reads as a tonal
/// tile; an unavailable entity keeps its text legible but loses its accent.
fn entity_row(entity: &Entity, settings: &Arc<Settings>, busy: bool, p: &MandaraPalette, accent: Color) -> AnyElement {
    let available = entity.available();
    let on = entity.state == "on" && available;
    let ink = if on { accent } else { p.on_surface_variant };
    let name_ink = if available { p.on_surface } else { p.on_surface_variant };
    let seat_fill = if on { p.primary_container } else { p.surface_container_high };
    div()
        .h(px(ROW_H))
        .px(px(ROW_PAD))
        .rounded(px(crate::style::radius(ROW_RADIUS)))
        .row()
        .items_center()
        .gap(px(ROW_GAP_PX))
        .when(on && entity.action() == Some(ha::Action::Toggle), |el| el.bg(p.primary_container.with_alpha(TOGGLE_ON_ALPHA).hsla()))
        .child(seat(domain_glyph(entity.domain()), SEAT_PX, seat_fill, ink))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(TITLE_GAP))
                .text_start()
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .line_clamp(1)
                        .text_color(name_ink.hsla())
                        .child(crate::bidi::paragraph(entity.name.clone())),
                )
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(tokens::XS))
                        .font_features(tabular_nums())
                        .text_size(px(text::BODY_S))
                        .text_color(p.on_surface_variant.hsla())
                        .child(icon(state_glyph(entity), STATE_ICON_PX, ink))
                        .child(div().truncate().child(state_text(entity))),
                ),
        )
        .child(entity_control(entity, settings, busy, p, accent))
        .into_any_element()
}

/// The trailing control: a switch for toggles, a Run pill for scenes,
/// scripts and buttons, nothing for read-only entities, and the pending
/// word while an action is in flight. The element id is the entity's.
fn entity_control(entity: &Entity, settings: &Arc<Settings>, busy: bool, p: &MandaraPalette, accent: Color) -> AnyElement {
    let Some(action) = entity.action() else { return div().into_any_element(); };
    let id = SharedString::from(format!("home-{}", entity.id));
    if busy {
        return div().id(id).flex_none().text_size(px(text::LABEL)).text_color(p.on_surface_variant.hsla()).child(t("Working…")).into_any_element();
    }
    let settings = settings.clone();
    let target = entity.id.clone();
    if action == ha::Action::Activate {
        return pill_button(id, Some("play"), t("Run"), accent, p, move |_, cx| {
            drop(act(settings.clone(), target.clone(), action, cx));
        })
        .focusable()
        .tab_index(0)
        .into_any_element();
    }
    let hover = p.on_surface.with_alpha(alpha::HOVER);
    div()
        .id(id)
        .flex_none()
        .p(px(tokens::XS))
        .rounded_full()
        .cursor_pointer()
        .aria_label(entity.name.clone())
        .hover(move |s| s.bg(hover.hsla()))
        .child(switch(entity.state == "on", p))
        .on_click(move |_, _, cx| {
            drop(act(settings.clone(), target.clone(), action, cx));
        })
        .focusable()
        .tab_index(0)
        .into_any_element()
}

/// The error state: an alert seat and the reason in full, wrapped.
fn error_card(error: &str, p: &MandaraPalette) -> AnyElement {
    tonal_card(p.surface_container_low, p)
        .p(px(tokens::MD))
        .row()
        .items_start()
        .gap(px(ROW_GAP_PX))
        .child(seat("alert", SEAT_PX, p.warning_amber.with_alpha(WARNING_SEAT_ALPHA), readable(p.warning_amber, p)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(text::BODY_S))
                .line_height(gpui::relative(NOTE_LEADING))
                .text_color(p.on_surface.hsla())
                .child(crate::bidi::paragraph(error.to_string())),
        )
        .into_any_element()
}

/// Not configured, connecting or nothing to show: the same designed ring
/// state, with the sentence that fits.
fn status_state(settings: &Settings, model: &Data<Arc<Settings>, Vec<Entity>>, p: &MandaraPalette) -> AnyElement {
    let (glyph, title, hint) = if settings.server.is_empty() {
        ("home", t("Connect your home in Studio"), t("Your Home Assistant address, including a reverse proxy path if needed"))
    } else if model.busy() {
        ("refresh", t("Reading your home…"), t("Connecting…"))
    } else {
        ("home", t("No entities to show"), t("Choose up to 24 Home Assistant entities"))
    };
    tonal_card(p.surface_container_low, p)
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .p(px(tokens::MD))
        .child(empty_state(glyph, title, hint, EMPTY_H, p))
        .into_any_element()
}

/// The connection's state as an icon and a word, never colour alone.
fn status_chip(failed: bool, busy: bool, has_value: bool, p: &MandaraPalette) -> Option<Div> {
    if failed {
        Some(chip("alert", t("Unavailable"), readable(p.warning_amber, p), p))
    } else if !busy && has_value {
        Some(chip("check", t("Connected"), readable(p.success_emerald, p), p))
    } else {
        None
    }
}

/// The panel's footer: the connection chip and the refresh action.
fn footer(settings: &Arc<Settings>, status: Option<Div>, p: &MandaraPalette, accent: Color) -> Div {
    let refresh_settings = settings.clone();
    div()
        .row()
        .items_center()
        .gap(px(tokens::SM))
        .when_some(status, |el, status| el.child(status))
        .child(div().flex_1())
        .child(
            pill_button("home-refresh", Some("refresh"), t("Refresh"), accent, p, move |_, cx| {
                let cfg = crate::state::config(cx).read(cx).snapshot();
                refresh(refresh_settings.clone(), true, &cfg, cx);
            })
            .focusable()
            .tab_index(0),
        )
}

/// Show the selected server’s state and offer only supported, available actions.
fn panel(context: &PanelCx, p: &MandaraPalette, window: &mut Window, cx: &mut App) -> AnyElement {
    let cfg = crate::state::config(cx).read(cx).snapshot();
    let settings = cached_settings(&cfg);
    let data = data();
    data.borrow_mut().select(settings.clone());
    data.borrow().views.track(window);
    if context.progress() > 0.0 && !settings.server.is_empty() {
        refresh(settings.clone(), false, &cfg, cx);
        redraw_in(refresh_interval(&cfg) + EXPIRY_MARGIN, window, cx);
    }
    let model = data.borrow();
    let actions = ACTIONS.with(Rc::clone);
    let actions = actions.borrow();
    let accent = readable(p.primary, p);
    let setup = pill_button("home-settings", Some("sliders"), t("Settings"), accent, p,
        |_, cx| crate::state::open_studio_at(Some("plugins/home-assistant/settings".into()), cx)).focusable().tab_index(0).into_any_element();
    let mut column = div().size_full().p(px(PAD)).row().flex_col().gap(px(GAP)).child(panel_header(p, Some(setup)));
    let error = model.error.clone().or_else(|| actions.error_for(&settings).map(str::to_owned));
    if let Some(error) = &error {
        column = column.child(error_card(error, p));
    }
    let busy = actions.busy();
    let status = status_chip(error.is_some(), busy, model.value.is_some(), p);
    match model.value.as_deref() {
        Some(entities) if !entities.is_empty() => {
            column = column.child(hero(entities, p)).child(
                div()
                    .id("home-entities")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(GAP))
                    .children(grouped(entities).into_iter().map(|(group, rows)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(tokens::XS))
                            .child(section(group.label(), p, None))
                            .child(
                                tonal_card(p.surface_container_low, p)
                                    .p(px(GROUP_PAD))
                                    .flex()
                                    .flex_col()
                                    .gap(px(ROW_GAP))
                                    .children(rows.into_iter().map(|entity| entity_row(entity, &settings, busy, p, accent))),
                            )
                    })),
            );
        }
        // An error already says what went wrong; leave the rest of the panel quiet.
        _ if error.is_some() => column = column.child(div().flex_1()),
        _ => column = column.child(status_state(&settings, &model, p)),
    }
    column.child(footer(&settings, status, p, accent)).into_any_element()
}

/// Register lazy views and explicit commands without contacting a home server.
pub fn register(registry: &mut PluginRegistry) {
    registry.register(PluginManifest::builtin(ID, tk("Home Assistant"), tk("Your home favourites, sensors and scenes"), Some(Zone::Right)).opt_in(), |window, cx, context| {
        let bar = fn_view(None, |p, _, _| icon("home", crate::style::bar_icon(BAR_ICON_PX), readable(p.primary, p)).into_any_element(), window, cx);
        let context = context.clone();
        let view = fn_view(None, move |p, window, cx| panel(&context, p, window, cx), window, cx);
        PluginInstance { bar: Some(bar), panel: Some(PanelSpec { view, size: Rc::new(Cell::new(size(px(PANEL_W), px(PANEL_H)))) }), ..PluginInstance::empty() }
    });
    registry.command(ID, CommandSpec::new_output("home states", tk("Read the configured Home Assistant favourites"), |_, cx| {
        let settings = cached_settings(&crate::state::config(cx).read(cx).snapshot());
        Ok(crate::powerctl::pending(move || { let key = token(&settings)?; ha::Http::new().states(&settings.server, &key, &settings.favourites).and_then(|entities| serde_json::to_value(entities).map_err(|error| error.to_string())) }))
    }));
    registry.command(ID, CommandSpec::new_output("home action", tk("Toggle a home control or run a scene, script or button"), |args, cx| {
        let settings = cached_settings(&crate::state::config(cx).read(cx).snapshot());
        let action = match args.str(1)? { "toggle" => ha::Action::Toggle, _ => ha::Action::Activate };
        Ok(mandara_plugins::Output::Pending(act(settings, args.str(0)?.into(), action, cx)))
    }).arg(ArgSpec::required("entity", ArgKind::String, tk("Home Assistant entity id"))).arg(ArgSpec::required("action", ArgKind::String, tk("Action")).choices(&["toggle", "activate"])).example("home action light.studio toggle"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Views and worker jobs share immutable non-secret settings until config changes.
    #[test]
    fn home_settings_share_lists_and_invalidate_without_sharing_credentials() {
        fn send_sync<T: Send + Sync>() {}
        send_sync::<Arc<Settings>>();
        let mut config = ShellConfig::default();
        config.plugins.settings.entry(ID.into()).or_default().insert("entities".into(), toml::Value::String("light.demo sensor.demo".into()));
        let config = Arc::new(config);
        let first = cached_settings(&config);
        assert!(Arc::ptr_eq(&first, &cached_settings(&config)));
        assert_eq!(first.favourites, ["light.demo", "sensor.demo"]);
        let mut changed = (*config).clone();
        changed.plugins.settings.get_mut(ID).unwrap().insert("entities".into(), toml::Value::String("light.changed".into()));
        assert_eq!(cached_settings(&Arc::new(changed)).favourites, ["light.changed"]);
        stop();
        assert!(!Arc::ptr_eq(&first, &cached_settings(&config)));
        stop();
    }

    /// Invalid text fields still resolve to an empty, unconfigured server.
    #[test]
    fn borrowed_settings_keep_mistyped_text_fields_empty() {
        let mut config = ShellConfig::default();
        let values = config.plugins.settings.entry(ID.into()).or_default();
        values.insert("server".into(), toml::Value::Boolean(true));
        values.insert("entities".into(), toml::Value::Integer(3));
        assert_eq!(settings(&config), Settings { server: String::new(), favourites: Vec::new() });
    }

    #[test]
    fn disabling_releases_a_snapshot_even_if_a_request_still_holds_the_data_slot() {
        stop();
        assert!(DATA.with(|slot| slot.borrow().is_none()));
        let held = data();
        let snapshot = std::sync::Arc::new(Vec::<Entity>::with_capacity(64));
        let weak = std::sync::Arc::downgrade(&snapshot);
        held.borrow_mut().value = Some(snapshot);
        stop();
        assert!(weak.upgrade().is_none());
        assert!(held.borrow().value.is_none());
        assert!(DATA.with(|slot| slot.borrow().is_none()));
    }

    #[test]
    fn stateless_actions_do_not_expose_timestamps_as_their_current_state() {
        let _english = mandara_i18n::scoped(Some(mandara_i18n::Lang::En));
        let scene = Entity { id: "scene.evening".into(), name: "Evening".into(), state: "2026-11-04T16:00:00Z".into(), unit: None };
        assert_eq!(state_label(&scene), "Available");
        assert_eq!(state_label(&Entity { state: "unknown".into(), ..scene.clone() }), "Unknown");
        assert_eq!(state_label(&Entity { state: "unavailable".into(), ..scene.clone() }), "Unavailable");
        assert_eq!(state_label(&Entity { id: "sensor.temperature".into(), state: "23".into(), unit: Some("°C".into()), ..scene }), "23 °C");
    }

    #[test]
    fn home_settings_scope_the_key_and_follow_the_refresh_bounds() {
        let mut cfg = ShellConfig::default();
        let settings = cfg.plugins.settings.entry(ID.into()).or_default();
        settings.insert("server".into(), toml::Value::String(" http://home.local:8123/proxy/ ".into()));
        settings.insert("entities".into(), toml::Value::String("light.studio sensor.temperature".into()));
        settings.insert("refresh_seconds".into(), toml::Value::Integer(0));
        let read = self::settings(&cfg);
        assert_eq!(read.favourites, ["light.studio", "sensor.temperature"]);
        assert_eq!(credential_key(&read).unwrap().server, "http://home.local:8123/proxy");
        assert_eq!(refresh_interval(&cfg), Duration::from_secs(MIN_REFRESH_SECS as u64));
    }
}
