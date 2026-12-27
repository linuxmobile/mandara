//! Native mini previews for plugin cards, the Discover hero, product pages,
//! plugin gates and Community cards.
//!
//! Every preview is drawn from Mandara's palette, icons and M3 Expressive
//! shapes in GPUI — no cover image is loaded or embedded. The stage is a
//! tonal sketch of the surface a plugin lives on (bar strip, panel, desktop
//! widget, media player, theme board, code window, settings list or sandboxed
//! package) with the plugin's own Dux icon tile.

use gpui::{AnyElement, Div, FontWeight, IntoElement, ParentElement as _, Styled, canvas, div, px, relative, prelude::FluentBuilder as _};
use mandara_core::ToGpui as _;
use mandara_plugins::{PluginManifest, PluginOrigin};
use mandara_theme::{Color, MandaraPalette};
use mandara_ui::bidi::Bidi as _;
use mandara_ui::components::shapes::Shape;
use mandara_ui::icons::icon;

use crate::tokens::*;

/// How much of the plugin's hue tints the preview stage.
const STAGE_TINT: f32 = 0.14;
/// Opacity of the large M3E shape painted behind the preview.
const STAGE_SHAPE_ALPHA: f32 = 0.22;
/// Opacity of the soft second shape.
const STAGE_SECOND_SHAPE_ALPHA: f32 = 0.55;
/// FNV-style multiplier hashing a plugin id to a stable hue.
const HASH_MULTIPLIER: u32 = 31;
/// One full turn in degrees.
const FULL_TURN_DEG: u32 = 360;
/// Sketch geometry, as shares of the rendered stage or card height. They
/// are fixed illustration proportions, not user settings, and scale with
/// the drawn box.
const TILE_RADIUS_SHARE: f32 = 0.30;
const TILE_GLYPH_SHARE: f32 = 0.48;
const INITIAL_SHARE: f32 = 0.44;
const MINI_PAD_SHARE: f32 = 0.11;
const MINI_GAP_SHARE: f32 = 0.08;
const BAR_W_SHARE: f32 = 0.76;
const BAR_H_SHARE: f32 = 0.34;
const BAR_PAD_SHARE: f32 = 0.22;
const BAR_GAP_SHARE: f32 = 0.14;
const BAR_DOT_SHARE: f32 = 0.38;
const BAR_ACTIVE_H_SHARE: f32 = 0.68;
const BAR_ACTIVE_GAP_SHARE: f32 = 0.14;
const BAR_ACTIVE_LINE_SHARE: f32 = 0.62;
const PANEL_W_SHARE: f32 = 0.66;
const PANEL_H_SHARE: f32 = 0.84;
const PANEL_TILE_SHARE: f32 = 0.27;
const PANEL_ROW_H_SHARE: f32 = 0.15;
const DESKTOP_W_SHARE: f32 = 0.56;
const DESKTOP_H_SHARE: f32 = 0.70;
const DESKTOP_RADIUS_SHARE: f32 = 0.26;
const DESKTOP_TILE_SHARE: f32 = 0.46;
const MEDIA_W_SHARE: f32 = 0.68;
const MEDIA_H_SHARE: f32 = 0.74;
const MEDIA_ART_SHARE: f32 = 0.56;
const MEDIA_BAR_H_SHARE: f32 = 0.08;
const MEDIA_BAR_FILL: f32 = 0.46;
const LOOK_W_SHARE: f32 = 0.82;
const LOOK_H_SHARE: f32 = 0.74;
const LOOK_SWATCH_SHARE: f32 = 0.34;
const LOOK_TILE_SHARE: f32 = 0.52;
const CODE_W_SHARE: f32 = 0.72;
const CODE_H_SHARE: f32 = 0.82;
const CODE_RADIUS_SHARE: f32 = 0.18;
const CODE_DOT_SHARE: f32 = 0.09;
const CODE_LINE_H_SHARE: f32 = 0.07;
const CODE_LINE_W_SHARE: f32 = 0.62;
const CODE_INDENT_SHARE: f32 = 0.12;
const SETTINGS_W_SHARE: f32 = 0.70;
const SETTINGS_H_SHARE: f32 = 0.82;
const SETTINGS_TILE_SHARE: f32 = 0.27;
const SETTINGS_SWITCH_W_SHARE: f32 = 0.28;
const SETTINGS_SWITCH_H_SHARE: f32 = 0.15;
const SETTINGS_THUMB_SHARE: f32 = 0.72;
const THIRD_W_SHARE: f32 = 0.60;
const THIRD_H_SHARE: f32 = 0.76;
const THIRD_TILE_SHARE: f32 = 0.50;

/// Which small native scene a plugin's preview draws.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum MockKind {
    Bar,
    Panel,
    Desktop,
    Media,
    Look,
    Code,
    Settings,
    Third,
}

/// A stable hue of the plugin's own, rotated from the theme's primary in
/// OKLCH so it stays harmonious in light and dark palettes.
pub(super) fn tone_for(id: &str, p: &MandaraPalette) -> Color {
    let hue = id.bytes().fold(0u32, |acc, b| acc.wrapping_mul(HASH_MULTIPLIER).wrapping_add(u32::from(b))) % FULL_TURN_DEG;
    p.primary.rotate_hue(hue as f32)
}

/// A filled M3 Expressive library shape as an element.
pub(super) fn shape_box(shape: Shape, size: f32, color: Color) -> Div {
    div().size(px(size)).flex_none().child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| mandara_ui::components::shapes::paint(window, bounds, shape, color),
        )
        .size_full(),
    )
}

/// The plugin's mockup on a `w × h` stage with `radius` corners. `scale`
/// picks the Dux icon resolution, like every other plugin tile.
pub(super) fn plugin_mockup(m: &PluginManifest, w: f32, h: f32, radius: f32, scale: f32, p: &MandaraPalette) -> AnyElement {
    let kind = mock_kind(m);
    let tone = tone_for(&m.id, p);
    let content = match kind {
        MockKind::Bar => bar_mock(m, w, h, scale, p),
        MockKind::Panel => panel_mock(m, w, h, scale, p),
        MockKind::Desktop => desktop_mock(m, w, h, scale, p),
        MockKind::Media => media_mock(m, w, h, scale, p),
        MockKind::Look => look_mock(m, w, h, scale, p),
        MockKind::Code => code_mock(m, w, h, scale, p),
        MockKind::Settings => settings_mock(m, w, h, scale, p),
        MockKind::Third => third_mock(m, w, h, scale, p),
    };
    stage(w, h, radius, tone, p, content)
}

/// The plugin's Dux icon tile at the sketch's side.
fn icon_tile(m: &PluginManifest, side: f32, scale: f32, p: &MandaraPalette) -> AnyElement {
    super::store_page::plugin_tile(m, side, true, scale, p)
}

/// A Community card's preview: a sandboxed package stage with the
/// repository's initial letter rather than a plugin glyph.
pub(super) fn community_mockup(name: &str, w: f32, h: f32, radius: f32, p: &MandaraPalette) -> AnyElement {
    let tone = tone_for(name, p);
    let th = h * THIRD_H_SHARE;
    let tile = th * THIRD_TILE_SHARE;
    let initial = initial_of(name);
    let tile_el = div()
        .flex_none()
        .size(px(tile))
        .rounded(px(tile * TILE_RADIUS_SHARE))
        .bg(p.primary_container.hsla())
        .row()
        .items_center()
        .justify_center()
        .when(initial.is_empty(), |el| el.child(icon("package", tile * TILE_GLYPH_SHARE, p.primary)))
        .when(!initial.is_empty(), |el| {
            el.child(div().text_size(px(tile * INITIAL_SHARE)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary.hsla()).child(initial))
        })
        .into_any_element();
    let content = third_card(w, h, p, tile_el);
    stage(w, h, radius, tone, p, content)
}

fn initial_of(name: &str) -> String {
    name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_default()
}

fn mock_kind(m: &PluginManifest) -> MockKind {
    if m.origin != PluginOrigin::Builtin {
        return MockKind::Third;
    }
    match m.id.as_str() {
        "media" | "equalizer" | "soundscapes" | "radio" | "moon-phase" | "color-picker" | "screenshot" | "share" => MockKind::Media,
        "wallpaper" | "wallpaper-generator" | "wallhaven" | "cursors" | "icon-themes" | "boot-look" | "sound-themes" | "typography" | "motion" | "presentation" => MockKind::Look,
        "ports" | "git-repos" | "ci" | "opencode-go" | "local-ai" | "containers" | "services" | "processes" | "crashes" | "progress" | "fetch" => MockKind::Code,
        "displays" | "input-devices" | "default-apps" | "keybinds" | "breaks" | "automations" | "backups" | "app-permissions" | "users" | "privacy-center" | "profiles" | "maintenance" | "performance" | "window-switcher" | "date-time" | "shortcuts" | "privacy" => MockKind::Settings,
        "desktop-clocks" | "desktop-now-playing" | "desktop-calendar" | "desktop-weather" | "desktop-world-clock" | "desktop-countdown" | "desktop-info" | "desktop-productivity" => MockKind::Desktop,
        "todo" | "notes" | "pomodoro" | "weather" | "authenticator" | "screen-time" | "translator" | "feeds" | "reddit" | "stash" | "bubble" | "home-assistant" | "phone-connect" | "app-installer" | "uptime" => MockKind::Panel,
        _ => MockKind::Bar,
    }
}

/// The tonal stage: a tinted surface with two M3E shapes and a grain wash.
/// `content` sits above the shapes, centred in the box.
fn stage(w: f32, h: f32, radius: f32, tone: Color, p: &MandaraPalette, content: AnyElement) -> AnyElement {
    let bg = p.surface_container_high.mix(tone, STAGE_TINT);
    let big = (h * 1.02).max(w * 0.55);
    let small = (h * 0.56).max(w * 0.28);
    div()
        .relative()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .rounded(px(radius))
        .overflow_hidden()
        .bg(bg.hsla())
        .child(
            shape_box(Shape::Flower, big, tone.with_alpha(STAGE_SHAPE_ALPHA))
                .absolute()
                .top(px(-h * 0.26))
                .inset_end(px(-big * 0.24)),
        )
        .child(
            shape_box(Shape::Cookie, small, p.tertiary.mix(tone, STAGE_SECOND_SHAPE_ALPHA).with_alpha(ALPHA_55))
                .absolute()
                .bottom(px(-small * 0.28))
                .inset_start(px(-small * 0.20)),
        )
        .child(mandara_core::grain_overlay())
        .child(div().absolute().top_0().left_0().size_full().row().items_center().justify_center().child(content))
        .into_any_element()
}

fn mini_line(w: f32, h: f32, color: Color) -> Div {
    div().flex_none().w(px(w)).h(px(h)).rounded_full().bg(color.hsla())
}

fn mini_line_rel(share: f32, h: f32, color: Color) -> Div {
    div().h(px(h)).w(relative(share)).rounded_full().bg(color.hsla())
}

fn mini_card(w: f32, h: f32, radius: f32, p: &MandaraPalette) -> Div {
    div()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(px(radius))
        .bg(p.surface_base.with_alpha(ALPHA_90).hsla())
        .shadow(mandara_core::glass_rim(p.specular_rim_light, p.specular_rim_shadow))
}

fn bar_mock(m: &PluginManifest, w: f32, h: f32, scale: f32, p: &MandaraPalette) -> AnyElement {
    let bh = h * BAR_H_SHARE;
    let bw = w * BAR_W_SHARE;
    let dot = bh * BAR_DOT_SHARE;
    let active_h = bh * BAR_ACTIVE_H_SHARE;
    div()
        .w(px(bw))
        .h(px(bh))
        .rounded_full()
        .bg(p.surface_base.with_alpha(ALPHA_90).hsla())
        .shadow(mandara_core::glass_rim(p.specular_rim_light, p.specular_rim_shadow))
        .row()
        .items_center()
        .gap(px(bh * BAR_GAP_SHARE))
        .px(px(bh * BAR_PAD_SHARE))
        .child(div().flex_none().size(px(dot)).rounded(px(dot * TILE_RADIUS_SHARE)).bg(p.primary.with_alpha(ALPHA_18).hsla()))
        .child(div().flex_none().size(px(dot)).rounded(px(dot * TILE_RADIUS_SHARE)).bg(p.on_surface_variant.with_alpha(ALPHA_25).hsla()))
        .child(
            div()
                .flex_none()
                .h(px(active_h))
                .px(px(active_h * BAR_PAD_SHARE))
                .rounded_full()
                .bg(p.primary_container.hsla())
                .row()
                .items_center()
                .gap(px(active_h * BAR_ACTIVE_GAP_SHARE))
                .child(icon_tile(m, active_h * 0.86, scale, p))
                .child(mini_line(active_h * BAR_ACTIVE_LINE_SHARE, active_h * 0.16, p.primary.with_alpha(ALPHA_70))),
        )
        .child(div().flex_1())
        .child(
            div()
                .flex_none()
                .size(px(dot))
                .rounded_full()
                .bg(p.secondary.with_alpha(ALPHA_18).hsla())
                .row()
                .items_center()
                .justify_center()
                .child(icon("check", dot * TILE_GLYPH_SHARE, p.secondary)),
        )
        .child(div().flex_none().size(px(dot)).rounded(px(dot * TILE_RADIUS_SHARE)).bg(p.on_surface_variant.with_alpha(ALPHA_18).hsla()))
        .into_any_element()
}

fn panel_mock(m: &PluginManifest, w: f32, h: f32, scale: f32, p: &MandaraPalette) -> AnyElement {
    let pw = w * PANEL_W_SHARE;
    let ph = h * PANEL_H_SHARE;
    let pad = ph * MINI_PAD_SHARE;
    let tile = ph * PANEL_TILE_SHARE;
    let row_h = ph * PANEL_ROW_H_SHARE;
    let row = |active: bool| {
        div()
            .w_full()
            .h(px(row_h))
            .rounded_full()
            .bg(if active { p.primary_container.hsla() } else { p.surface_container_high.hsla() })
            .px(px(row_h * 0.35))
            .row()
            .items_center()
            .gap(px(row_h * 0.35))
            .child(div().flex_none().size(px(row_h * 0.38)).rounded_full().bg(if active { p.primary.hsla() } else { p.outline.with_alpha(ALPHA_50).hsla() }))
            .child(mini_line(pw * if active { 0.42 } else { 0.32 }, row_h * 0.18, if active { p.primary.with_alpha(ALPHA_70) } else { p.on_surface_variant.with_alpha(ALPHA_35) }))
    };
    mini_card(pw, ph, tile, p)
        .p(px(pad))
        .row()
        .flex_col()
        .gap(px(row_h * 0.55))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(pad * 0.75))
                .child(icon_tile(m, tile, scale, p))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .row()
                        .flex_col()
                        .gap(px(tile * 0.14))
                        .child(mini_line_rel(0.72, tile * 0.20, p.on_surface.with_alpha(ALPHA_35)))
                        .child(mini_line_rel(0.48, tile * 0.16, p.on_surface_variant.with_alpha(ALPHA_28))),
                )
                .child(mini_line(tile * 0.55, tile * 0.18, p.primary.with_alpha(ALPHA_45))),
        )
        .child(div().flex_1())
        .child(row(true))
        .child(row(false))
        .into_any_element()
}

fn desktop_mock(m: &PluginManifest, w: f32, h: f32, scale: f32, p: &MandaraPalette) -> AnyElement {
    let ww = w * DESKTOP_W_SHARE;
    let wh = h * DESKTOP_H_SHARE;
    let pad = wh * MINI_PAD_SHARE;
    let tile = wh * DESKTOP_TILE_SHARE;
    mini_card(ww, wh, wh * DESKTOP_RADIUS_SHARE, p)
        .p(px(pad))
        .row()
        .items_center()
        .gap(px(pad * 0.75))
        .child(icon_tile(m, tile, scale, p))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .row()
                .flex_col()
                .gap(px(tile * 0.16))
                .child(mini_line_rel(0.78, tile * 0.22, p.on_surface.with_alpha(ALPHA_35)))
                .child(mini_line_rel(0.55, tile * 0.16, p.on_surface_variant.with_alpha(ALPHA_28)))
                .child(mini_line_rel(0.38, tile * 0.16, p.primary.with_alpha(ALPHA_55))),
        )
        .into_any_element()
}

fn media_mock(m: &PluginManifest, w: f32, h: f32, scale: f32, p: &MandaraPalette) -> AnyElement {
    let pw = w * MEDIA_W_SHARE;
    let ph = h * MEDIA_H_SHARE;
    let pad = ph * MINI_PAD_SHARE;
    let art = ph * MEDIA_ART_SHARE;
    let bar_h = ph * MEDIA_BAR_H_SHARE;
    let track_w = pw - art - pad * 3.0;
    mini_card(pw, ph, ph * PANEL_TILE_SHARE, p)
        .p(px(pad))
        .row()
        .items_center()
        .gap(px(pad * 0.85))
        .child(icon_tile(m, art, scale, p))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .row()
                .flex_col()
                .gap(px(bar_h * 0.9))
                .child(mini_line(track_w * 0.70, bar_h * 0.75, p.on_surface.with_alpha(ALPHA_35)))
                .child(mini_line(track_w * 0.42, bar_h * 0.65, p.on_surface_variant.with_alpha(ALPHA_28)))
                .child(
                    div()
                        .w(px(track_w))
                        .h(px(bar_h))
                        .rounded_full()
                        .bg(p.surface_container_high.hsla())
                        .child(div().h_full().w(px(track_w * MEDIA_BAR_FILL)).rounded_full().bg(p.primary.hsla())),
                )
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(bar_h * 1.1))
                        .child(icon("previous", bar_h * 1.35, p.on_surface_variant))
                        .child(
                            div()
                                .flex_none()
                                .size(px(bar_h * 2.1))
                                .rounded_full()
                                .bg(p.primary.hsla())
                                .row()
                                .items_center()
                                .justify_center()
                                .child(icon("play", bar_h * 1.2, p.on_primary)),
                        )
                        .child(icon("next", bar_h * 1.35, p.on_surface_variant)),
                ),
        )
        .into_any_element()
}

fn look_mock(m: &PluginManifest, w: f32, h: f32, scale: f32, p: &MandaraPalette) -> AnyElement {
    let pw = w * LOOK_W_SHARE;
    let ph = h * LOOK_H_SHARE;
    let pad = ph * MINI_PAD_SHARE;
    let sw = ph * LOOK_SWATCH_SHARE;
    let tile = ph * LOOK_TILE_SHARE;
    mini_card(pw, ph, ph * DESKTOP_RADIUS_SHARE, p)
        .px(px(pad))
        .row()
        .items_center()
        .justify_center()
        .gap(px(pad * 0.55))
        .child(icon_tile(m, tile, scale, p))
        .child(shape_box(Shape::Circle, sw, p.primary))
        .child(shape_box(Shape::Cookie, sw, p.secondary))
        .child(shape_box(Shape::Flower, sw, p.tertiary))
        .into_any_element()
}

fn code_mock(m: &PluginManifest, w: f32, h: f32, scale: f32, p: &MandaraPalette) -> AnyElement {
    let cw = w * CODE_W_SHARE;
    let ch = h * CODE_H_SHARE;
    let pad = ch * MINI_PAD_SHARE;
    let dot = ch * CODE_DOT_SHARE;
    let line_h = ch * CODE_LINE_H_SHARE;
    let line_w = cw * CODE_LINE_W_SHARE;
    let dot_row = |c: Color| div().flex_none().size(px(dot)).rounded_full().bg(c.hsla());
    let line = |fraction: f32, indent: f32, color: Color| {
        div().pad_start(px(cw * indent)).child(mini_line(line_w * fraction, line_h, color))
    };
    div()
        .w(px(cw))
        .h(px(ch))
        .flex_none()
        .rounded(px(ch * CODE_RADIUS_SHARE))
        .bg(p.surface_dim.hsla())
        .shadow(mandara_core::glass_rim(p.specular_rim_light, p.specular_rim_shadow))
        .p(px(pad))
        .row()
        .flex_col()
        .gap(px(line_h * 0.85))
        .child(
            div()
                .w_full()
                .row()
                .items_center()
                .gap(px(dot * 0.55))
                .child(dot_row(p.primary))
                .child(dot_row(p.tertiary))
                .child(dot_row(p.secondary))
                .child(div().flex_1())
                .child(icon_tile(m, ch * 0.30, scale, p)),
        )
        .child(line(0.92, 0.0, p.primary.with_alpha(ALPHA_70)))
        .child(line(0.70, CODE_INDENT_SHARE, p.tertiary.with_alpha(ALPHA_80)))
        .child(line(0.84, CODE_INDENT_SHARE, p.on_surface_variant.with_alpha(ALPHA_45)))
        .child(line(0.48, 0.0, p.secondary.with_alpha(ALPHA_85)))
        .into_any_element()
}

fn settings_mock(m: &PluginManifest, w: f32, h: f32, scale: f32, p: &MandaraPalette) -> AnyElement {
    let sw = w * SETTINGS_W_SHARE;
    let sh = h * SETTINGS_H_SHARE;
    let pad = sh * MINI_PAD_SHARE;
    let tile = sh * SETTINGS_TILE_SHARE;
    let switch_w = sh * SETTINGS_SWITCH_W_SHARE;
    let switch_h = sh * SETTINGS_SWITCH_H_SHARE;
    let thumb = switch_h * SETTINGS_THUMB_SHARE;
    let row_gap = sh * MINI_GAP_SHARE;
    let switch = |on: bool| {
        div()
            .flex_none()
            .w(px(switch_w))
            .h(px(switch_h))
            .rounded_full()
            .bg(if on { p.primary.hsla() } else { p.surface_container_high.hsla() })
            .when(!on, |el| el.border_1().border_color(p.outline.hsla()))
            .p(px((switch_h - thumb) / 2.0))
            .row()
            .items_center()
            .when(on, |el| el.justify_end())
            .child(div().flex_none().size(px(thumb)).rounded_full().bg(if on { p.on_primary.hsla() } else { p.outline.hsla() }))
    };
    let skeleton = |width: f32| mini_line_rel(width, pad * 0.55, p.on_surface_variant.with_alpha(ALPHA_30));
    mini_card(sw, sh, sh * DESKTOP_RADIUS_SHARE, p)
        .p(px(pad))
        .row()
        .flex_col()
        .justify_center()
        .gap(px(row_gap))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(pad * 0.55))
                .child(icon_tile(m, tile, scale, p))
                .child(div().flex_1().row().flex_col().gap(px(pad * 0.28)).child(skeleton(0.42)).child(skeleton(0.28)))
                .child(switch(true)),
        )
        .child(
            div()
                .row()
                .items_center()
                .gap(px(pad * 0.55))
                .child(mini_line(tile, tile * 0.32, p.secondary.with_alpha(ALPHA_60)))
                .child(div().flex_1().child(skeleton(0.50)))
                .child(switch(false)),
        )
        .child(
            div()
                .row()
                .items_center()
                .gap(px(pad * 0.55))
                .child(mini_line(tile, tile * 0.32, p.tertiary.with_alpha(ALPHA_60)))
                .child(div().flex_1().child(skeleton(0.36)))
                .child(switch(true)),
        )
        .into_any_element()
}

fn third_mock(m: &PluginManifest, w: f32, h: f32, scale: f32, p: &MandaraPalette) -> AnyElement {
    let tile = h * THIRD_H_SHARE * THIRD_TILE_SHARE;
    let tile_el = icon_tile(m, tile, scale, p);
    third_card(w, h, p, tile_el)
}

fn third_card(w: f32, h: f32, p: &MandaraPalette, tile: AnyElement) -> AnyElement {
    let tw = w * THIRD_W_SHARE;
    let th = h * THIRD_H_SHARE;
    let pad = th * MINI_PAD_SHARE;
    mini_card(tw, th, th * DESKTOP_RADIUS_SHARE, p)
        .p(px(pad))
        .row()
        .items_center()
        .gap(px(pad * 0.75))
        .child(tile)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .row()
                .flex_col()
                .gap(px(pad * 0.42))
                .child(mini_line_rel(0.70, pad * 0.55, p.on_surface.with_alpha(ALPHA_35)))
                .child(mini_line_rel(0.95, pad * 0.45, p.on_surface_variant.with_alpha(ALPHA_28)))
                .child(
                    div()
                        .row()
                        .items_center()
                        .gap(px(pad * 0.35))
                        .child(icon("shield", pad * 0.9, p.secondary))
                        .child(mini_line_rel(0.55, pad * 0.42, p.secondary.with_alpha(ALPHA_55))),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(id: &str) -> PluginManifest {
        PluginManifest::builtin(id, id, "", None)
    }

    #[test]
    fn preview_kinds_cover_every_builtin_shape() {
        assert_eq!(mock_kind(&manifest("media")), MockKind::Media);
        assert_eq!(mock_kind(&manifest("icon-themes")), MockKind::Look);
        assert_eq!(mock_kind(&manifest("git-repos")), MockKind::Code);
        assert_eq!(mock_kind(&manifest("desktop-calendar")), MockKind::Desktop);
        assert_eq!(mock_kind(&manifest("keybinds")), MockKind::Settings);
        assert_eq!(mock_kind(&manifest("weather")), MockKind::Panel);
        assert_eq!(mock_kind(&manifest("clock")), MockKind::Bar);
        let third = PluginManifest { origin: PluginOrigin::ThirdParty { path: "/tmp/p".into() }, ..manifest("demo") };
        assert_eq!(mock_kind(&third), MockKind::Third);
    }

    #[test]
    fn tones_are_stable_and_bounded() {
        let p = mandara_theme::catalog::builtin()[0].palette(true);
        let a = tone_for("weather", &p);
        let b = tone_for("weather", &p);
        assert_eq!(a.to_hex(), b.to_hex());
        let c = tone_for("media", &p);
        assert_ne!(a.to_hex(), c.to_hex());
    }

    #[test]
    fn initials_skip_symbols() {
        assert_eq!(initial_of("moon-phase"), "M");
        assert_eq!(initial_of("_demo"), "D");
        assert_eq!(initial_of("--"), "");
    }
}
