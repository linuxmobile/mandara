//! The Poster launcher style (`[launcher.look] style = "poster"`): a poster
//! card in the Fetch / Session panels' language, on the Classic placement
//! machinery (same positions, sizes, drawer/card joins, dim and springs).
//!
//! Top to bottom: a header row (scope + the Studio gear), the hero field —
//! the search field set as a giant Unbounded word, its prefix in a token
//! beside the text and the result count at its right end — a sub-row with
//! the count breakdown, prefix pills while the field is empty, the primary
//! strip spotlighting the selected result, the results as separated pills
//! (or, with the Grid layout, icon-first tiles with no card behind the
//! icon), and a footer with the real shortcuts and the one filled verb.
//! Every fact has one home: the query only in the hero, the total only at
//! its right end, the kind only in the strip, the item's detail only in
//! the strip's sub-line (with a ↘ toward the footer verb). The strip *is* the selected result's row, rendered big:
//! the list below shows every other result and never it again.

use std::time::Instant;

use gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder as _,
    px, uniform_list,
};
use mandara_core::ToGpui as _;
use mandara_i18n::{t, tf, tk, tr};
use mandara_theme::{Color, MandaraPalette};

use super::{
    CLOSE_STIFFNESS, CONTENT_ENTRANCE_PX, CONTENT_PARALLAX_PX, DIM_MAX, DRAWER_SPRING, Item, LauncherView, LEAVE_SLACK_PX, MIN_ROWS, ROW_CASCADE_PX, Run, format_number, launcher_origin, prefers_focus, running_window_for,
};
use crate::bidi::Bidi as _;
use super::launcher_looks::{GridGeom, follow, grid_geom, list_layout};
use crate::bidi::ltr_isolate;
use crate::fonts::{UNBOUNDED, fonts, tabular_nums};
use crate::icons::icon;
use crate::kit::tokens;
use crate::plugins::panel_fx::{BADGE_APP, BadgeFit, TURN_CPU, pastel, shape_badge};

/// Page padding inside the poster (the shipped posters' own).
const POSTER_PAD: f32 = 18.0;
/// Air between the poster's blocks.
const BLOCK_GAP: f32 = tokens::MD;
/// Base text size the whole poster scales from (before the typography scale).
const ROOT_TEXT_PX: f32 = 13.0;
/// The header row: its badge plus the two title lines.
const HEADER_H: f32 = 30.0;
const HEADER_BADGE_PX: f32 = 28.0;
/// The header gear button's square side (the settings entry point).
const SETTINGS_BUTTON_PX: f32 = 30.0;
/// The scope line under the header's eyebrow.
const SCOPE_TEXT_PX: f32 = 12.5;
/// The hero field's height and horizontal padding.
const HERO_H: f32 = 64.0;
const HERO_PAD_X: f32 = 20.0;
/// The hero word's base size (before the typography scale) and its floor:
/// a long query shrinks to fit, never truncates.
const HERO_BASE_PX: f32 = 36.0;
const HERO_MIN_PX: f32 = 16.0;
/// The hero figure at the field's right end (arrow + count).
const HERO_FIG_PX: f32 = 26.0;
const HERO_ARROW_PX: f32 = 22.0;
const HERO_FIG_GAP: f32 = 8.0;
/// The routing-prefix token pill inside the hero field.
const TOKEN_H: f32 = 30.0;
const TOKEN_PAD_X: f32 = 12.0;
const TOKEN_GAP: f32 = 6.0;
const TOKEN_TEXT_PX: f32 = 13.0;
/// Unbounded's average glyph advance as a share of its size, for fitting
/// the hero word to the field (the CI giant word's own measure).
const HERO_CHAR_W: f32 = 0.86;
/// The eyebrow-size labels (header, strip, groups) and the sub-row.
const EYEBROW_PX: f32 = 11.0;
/// The smaller secondary text (badges, the hero count figure, prefix
/// pills and the footer hints).
const MICRO_TEXT_PX: f32 = 10.5;
const SUBROW_H: f32 = 16.0;
const SUBROW_TEXT_PX: f32 = 12.0;
const TICK_W_PX: f32 = 26.0;
const TICK_H_PX: f32 = 5.0;
/// Prefix pills while the field is empty: one row of height, two reserved
/// (the row wraps at narrow widths and heights here are hand-accounted).
const PREFIX_PILL_H: f32 = 26.0;
const PREFIX_GAP: f32 = 6.0;
const PREFIX_ROWS: f32 = 2.0;
const PREFIX_PILL_PAD_X: f32 = 10.0;
const PREFIX_PILL_INNER_GAP: f32 = 5.0;
/// The primary strip: Fetch's band, radius and padding.
const STRIP_RADIUS_PX: f32 = 17.0;
const STRIP_PAD_PX: f32 = 14.0;
/// The eyebrow row (eyebrow left, kind label right).
const STRIP_HEAD_ROW_H: f32 = 30.0;
/// The lead visual's side, sized to the big row it leads (its height
/// minus a hair top and bottom) so icon, word and arrow share one line.
const STRIP_LEAD_PX: f32 = 44.0;
const STRIP_EYEBROW_GAP_PX: f32 = 4.0;
const STRIP_BIG_PX: f32 = 34.0;
const STRIP_BIG_SMALL_PX: f32 = 26.0;
/// The strip word's floor: it shrinks to fit its column down to this size
/// (then ellipsizes inside the column, never over the figure).
const STRIP_BIG_MIN_PX: f32 = 14.0;
const STRIP_BIG_ROW_H: f32 = 46.0;
/// The strip side label's width cap, so it cannot crowd the eyebrow opposite.
const STRIP_SIDE_LABEL_MAX_W: f32 = 150.0;

/// The width reserved for the ↘ beside the big word (at the word's own
/// size, one gap after it): it points at the footer verb.
const STRIP_ARROW_PX: f32 = 42.0;
const STRIP_MAIN_H: f32 = STRIP_HEAD_ROW_H + STRIP_EYEBROW_GAP_PX + STRIP_BIG_ROW_H;
/// The advance share is deliberately conservative: the word must never
/// reach the arrow beside it.
const STRIP_BIG_CHAR_W: f32 = 0.72;
/// The whole strip's height (constant for every selection).
const STRIP_H: f32 = STRIP_PAD_PX * 2.0 + STRIP_MAIN_H;
const STRIP_SUNNY_PX: f32 = 200.0;
const STRIP_SUNNY_BLEED_PX: f32 = 46.0;
const STRIP_SUNNY_ALPHA: f32 = 0.16;
/// Separated result pills and the gap between them.
const PILL_H: f32 = 54.0;
const PILL_H_COMPACT: f32 = 38.0;
const PILL_GAP: f32 = 8.0;
const PILL_LEAD_PX: f32 = 34.0;
const PILL_LEAD_COMPACT_PX: f32 = 26.0;
/// The selected pill's corners morph in from the full pill (Session's).
const PILL_SELECTED_RADIUS_PX: f32 = 20.0;
/// Pill horizontal padding and its trailing kind badge.
const PILL_PAD_X: f32 = 14.0;
const PILL_BADGE_PAD_X: f32 = 8.0;
const PILL_BADGE_H: f32 = 20.0;
/// Group headings between pill sections.
const GROUP_HEAD_H: f32 = 18.0;
const GROUP_HEAD_PAD_BOTTOM: f32 = 4.0;
const SECTION_GAP: f32 = 12.0;
/// A grouped section's card: its padding around the rows, its corner, a
/// row's corner inside it, and the near-flush gap between rows (the flat
/// list keeps its separated pills).
const GROUP_CARD_PAD: f32 = 4.0;
const GROUP_CARD_RADIUS: f32 = 18.0;
const GROUP_ROW_RADIUS: f32 = 14.0;
const GROUP_ROW_GAP: f32 = 2.0;
/// The no-results block (badge + one hint).
const EMPTY_H: f32 = 96.0;
/// The no-results hint's text size.
const EMPTY_HINT_TEXT_PX: f32 = 13.0;
/// The footer: hint lines and the one filled verb button.
const FOOTER_H: f32 = 38.0;
const FOOTER_HINT_LINE_H: f32 = 15.0;
const FOOTER_VERB_PAD_X: f32 = 16.0;
/// Grid tiles: icon-first means no card — the tile is its icon seat (the
/// icon plus room for the selected halo to bloom past it), the name under.
const TILE_PAD_TOP: f32 = 10.0;
const TILE_NAME_GAP: f32 = 10.0;
const TILE_NAME_PAD_X: f32 = 6.0;
const TILE_NAME_LINE_H: f32 = 16.0;
const TILE_NAME_LINES: usize = 2;
const TILE_PAD_BOTTOM: f32 = 8.0;
/// The selected tile's halo blooms to this share of the icon's side.
const TILE_HALO_SCALE: f32 = 1.5;


/// What kind a result is, for its badge shape, strip eyebrow and the
/// sub-row breakdown's singular/plural words.
#[derive(Copy, Clone, PartialEq, Eq)]
enum PosterKind {
    App,
    Calc,
    Window,
    File,
    Clipboard,
    Emoji,
    Wallpaper,
    Action,
    Slash,
    Skill,
}

impl PosterKind {
    fn of(item: &Item) -> Self {
        match item {
            Item::App(_) => PosterKind::App,
            Item::Calc { .. } => PosterKind::Calc,
            Item::Hit(h) => match h.provider {
                "windows" => PosterKind::Window,
                "files" => PosterKind::File,
                "clipboard" => PosterKind::Clipboard,
                "emoji" => PosterKind::Emoji,
                "wallpapers" => PosterKind::Wallpaper,
                _ => PosterKind::Action,
            },
            Item::Entry(e) => match e.run {
                Run::Slash { .. } => PosterKind::Slash,
                Run::Skill(_) => PosterKind::Skill,
                Run::Command { .. } => PosterKind::Action,
            },
        }
    }

    /// The strip side eyebrow: the group heading the result groups under
    /// ([`super::launcher_looks`] `group_of`'s own labels).
    fn label(self) -> &'static str {
        match self {
            PosterKind::App => tk("Applications"),
            PosterKind::Calc => tk("Calculator"),
            PosterKind::Window => tk("Windows"),
            PosterKind::File => tk("Files"),
            PosterKind::Clipboard => tk("Clipboard"),
            PosterKind::Emoji => tk("Emoji"),
            PosterKind::Wallpaper => tk("Wallpapers"),
            PosterKind::Action => tk("Actions & settings"),
            PosterKind::Slash => tk("Web & shortcuts"),
            PosterKind::Skill => tk("Skills"),
        }
    }

    /// The breakdown's word for one / many of this kind.
    fn words(self, one: bool) -> &'static str {
        match (self, one) {
            (PosterKind::App, true) => tk("app"),
            (PosterKind::App, false) => tk("apps"),
            (PosterKind::Calc, true) => tk("answer"),
            (PosterKind::Calc, false) => tk("answers"),
            (PosterKind::Window, true) => tk("window"),
            (PosterKind::Window, false) => tk("windows"),
            (PosterKind::File, true) => tk("file"),
            (PosterKind::File, false) => tk("files"),
            (PosterKind::Clipboard, true) => tk("clip"),
            (PosterKind::Clipboard, false) => tk("clips"),
            (PosterKind::Emoji, true) => tk("emoji"),
            (PosterKind::Emoji, false) => tk("emoji"),
            (PosterKind::Wallpaper, true) => tk("wallpaper"),
            (PosterKind::Wallpaper, false) => tk("wallpapers"),
            (PosterKind::Action, true) => tk("action"),
            (PosterKind::Action, false) => tk("actions"),
            (PosterKind::Slash, true) => tk("shortcut"),
            (PosterKind::Slash, false) => tk("shortcuts"),
            (PosterKind::Skill, true) => tk("skill"),
            (PosterKind::Skill, false) => tk("skills"),
        }
    }

    /// One shape per kind, kept consistent (the shipped posters' kinds).
    fn fit(self) -> BadgeFit {
        match self {
            PosterKind::App => BADGE_APP,
            PosterKind::Calc => (mandara_core::shape::Shape::Cookie { lobes: 4, depth: 0.2 }, 0.52, 0.0),
            PosterKind::Window => (mandara_core::shape::Shape::Circle, 0.52, 0.0),
            PosterKind::File => (mandara_core::shape::Shape::Pill, 0.48, 0.0),
            PosterKind::Clipboard => (mandara_core::shape::Shape::Bun, 0.5, 0.0),
            PosterKind::Emoji => (mandara_core::shape::Shape::Flower { petals: 8, depth: 0.35 }, 0.5, 0.0),
            PosterKind::Wallpaper => (mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, 0.52, 0.0),
            PosterKind::Action => (mandara_core::shape::Shape::Cookie { lobes: 12, depth: 0.18 }, 0.54, 0.0),
            PosterKind::Slash => (mandara_core::shape::Shape::Cookie { lobes: 9, depth: 0.2 }, 0.52, 0.0),
            PosterKind::Skill => (mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, 0.52, 0.0),
        }
    }
}

/// The routing prefix the query starts with, if any: `=` maths, `/` slash
/// commands, `!` the agent (while on), or a provider's configured prefix
/// (longest wins, as [`crate::launcher_ext::route`] reads it). Returns the
/// prefix and the query's remainder (what the hero field itself shows).
fn poster_prefix(query: &str, providers: &mandara_config::workflow::LauncherProviders, agent: bool) -> Option<(String, String)> {
    let q = query.trim_start();
    if let Some(rest) = q.strip_prefix('=') {
        return Some(("=".into(), rest.into()));
    }
    if let Some(rest) = q.strip_prefix('/') {
        return Some(("/".into(), rest.into()));
    }
    if agent && let Some(rest) = q.strip_prefix(mandara_services::command_agent::PREFIX) {
        return Some((mandara_services::command_agent::PREFIX.to_string(), rest.into()));
    }
    let (id, rest) = crate::launcher_ext::route(q, providers)?;
    let prefix = &q[..q.len() - rest.len()];
    let _ = id;
    Some((prefix.into(), rest.into()))
}

/// The scope line under the header's name: what plain text searches, or
/// the one provider a prefix addresses.
fn poster_scope(query: &str, providers: &mandara_config::workflow::LauncherProviders, agent: bool) -> String {
    let Some((prefix, _)) = poster_prefix(query, providers, agent) else {
        return t("Apps, settings & commands").to_string();
    };
    if prefix == "=" {
        return t("“=” calculates — it searches nothing").to_string();
    }
    if prefix == mandara_services::command_agent::PREFIX.to_string() && agent {
        return t("Ask the AI agent").to_string();
    }
    if prefix == "/" {
        return tf("“{prefix}” searches only {provider}", &[("prefix", &prefix), ("provider", &t("slash commands"))]);
    }
    let word = providers
        .all()
        .iter()
        .find(|(_, p)| p.enabled && p.prefix == prefix)
        .map(|(id, _)| match *id {
            "emoji" => tk("emoji"),
            "windows" => tk("windows"),
            "clipboard" => tk("clipboard"),
            "wallpapers" => tk("wallpapers"),
            "files" => tk("files"),
            _ => tk("actions"),
        })
        .unwrap_or(tk("actions"));
    tf("“{prefix}” searches only {provider}", &[("prefix", &prefix), ("provider", &t(word))])
}

/// The sub-row's count breakdown (`1 app · 2 files`), in first-appearance
/// order — the distribution, said nowhere else (the hero carries the total).
fn poster_breakdown(items: &[Item]) -> String {
    let mut order: Vec<PosterKind> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    for item in items {
        let kind = PosterKind::of(item);
        match order.iter().position(|k| *k == kind) {
            Some(i) => counts[i] += 1,
            None => {
                order.push(kind);
                counts.push(1);
            }
        }
    }
    order
        .iter()
        .zip(&counts)
        .map(|(kind, n)| tf("{count} {kind}", &[("count", &n.to_string()), ("kind", &t(kind.words(*n == 1)))]))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// A result's title and sub-line, as its row today shows them.
fn poster_title_sub(item: &Item, cx: &App) -> (String, String) {
    match item {
        Item::App(app) => {
            let sub = if prefers_focus(app, cx) && running_window_for(app, cx).is_some() {
                t("Switch to").to_string()
            } else {
                app.comment.clone()
            };
            (app.name.clone(), sub)
        }
        Item::Entry(e) => (e.label.clone(), e.detail.clone()),
        Item::Hit(h) => (h.label.clone(), h.detail.clone()),
        Item::Calc { expr, value } => (format_number(*value), tf("{expression} · Enter copies", &[("expression", expr)])),
    }
}

/// The footer button's bare verb for a result.
fn poster_foot_verb(item: &Item, cx: &App) -> &'static str {
    match item {
        Item::App(app) => {
            if prefers_focus(app, cx) && running_window_for(app, cx).is_some() { t("Switch") } else { t("Open") }
        }
        Item::Calc { .. } => t("Copy"),
        Item::Hit(h) => match h.provider {
            "windows" => t("Switch"),
            "emoji" | "clipboard" => t("Copy"),
            "wallpapers" => t("Set"),
            _ => t("Open"),
        },
        Item::Entry(e) => match e.run {
            Run::Slash { .. } => t("Open"),
            Run::Skill(_) => t("Run"),
            Run::Command { .. } => t("Run"),
        },
    }
}

/// A bare filled shape (the strip's decorative sunny), painted into its
/// box without a glyph.
fn shape_div(shape: mandara_core::shape::Shape, side: f32, fill: Color) -> gpui::Div {
    div().relative().size(px(side)).flex_none().child(
        canvas(
            move |_, _, _| {},
            move |b, _, window, _| {
                if let Some(path) = shape.gpui_path(b.origin, f32::from(b.size.width), f32::from(b.size.height)) {
                    window.paint_path(path, fill.hsla());
                }
            },
        )
        .absolute()
        .inset_0(),
    )
}

/// A kind badge for the strip's lead: its shape filled with the strip's
/// ink (so it reads on the primary band), its glyph in the band's colour.
fn poster_badge(kind: PosterKind, glyph: AnyElement, side: f32, ink: Color, on_ink: Color) -> gpui::Div {
    let (shape, ..) = kind.fit();
    div()
        .relative()
        .size(px(side))
        .flex_none()
        .child(
            canvas(move |_, _, _| {}, move |b, _, window, _| {
                if let Some(path) = shape.gpui_path(b.origin, f32::from(b.size.width), f32::from(b.size.height)) {
                    window.paint_path(path, ink.hsla());
                }
            })
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .justify_center()
                .text_color(on_ink.hsla())
                .child(glyph),
        )
}

/// The strip's leading visual, ahead of its big word: an app's (or
/// picture's) own plate at full size; anything else wears its kind's
/// shape badge. Two kinds lead with nothing: an emoji's word already is
/// its glyph, and a calculator's "=" badge before its expression would
/// read as the answer's prefix.
fn poster_lead_visual(view: &mut LauncherView, item: &Item, side: f32, palette: &MandaraPalette, cx: &mut Context<LauncherView>) -> Option<AnyElement> {
    let kind = PosterKind::of(item);
    let ink = palette.on_primary;
    let on_ink = palette.primary;
    let glyph_side = side * 0.52;
    match item {
        Item::App(_) => Some(view.lead(item, side, palette, cx)),
        Item::Calc { .. } => None,
        Item::Hit(h) if h.provider == "emoji" => None,
        Item::Hit(h) => match &h.lead {
            crate::launcher_ext::Lead::Glyph(g) => {
                Some(poster_badge(kind, div().text_size(px(glyph_side)).child(g.clone()).into_any_element(), side, ink, on_ink).into_any_element())
            }
            crate::launcher_ext::Lead::Icon(name) => Some(poster_badge(kind, icon(name, glyph_side, on_ink).into_any_element(), side, ink, on_ink).into_any_element()),
            _ => Some(view.lead(item, side, palette, cx)),
        },
        Item::Entry(_) => {
            // The kind's own glyph, not the entry's: a command's chevron
            // reads as an unexplained arrow button in the strip.
            let glyph_name = match kind {
                PosterKind::Slash => "globe",
                _ => "zap",
            };
            Some(poster_badge(kind, icon(glyph_name, glyph_side, on_ink).into_any_element(), side, ink, on_ink).into_any_element())
        }
    }
}

/// The strip word's size: shrunk to fit its column, leaving the
/// bottom-right corner clear for the arrow and `lead_w` for the leading
/// visual ahead of it (down to [`STRIP_BIG_MIN_PX`], then ellipsized by
/// the layout itself).
fn poster_strip_layout(big: &str, inner_w: f32, lead_w: f32) -> f32 {
    let base = if big.chars().count() > 22 { STRIP_BIG_SMALL_PX } else { STRIP_BIG_PX };
    let est = big.chars().count() as f32 * base * STRIP_BIG_CHAR_W;
    let avail = inner_w - STRIP_ARROW_PX - tokens::MD - lead_w;
    if est <= avail { base } else { (base * avail.max(1.0) / est).max(STRIP_BIG_MIN_PX) }
}

/// The strip's big word for a result: a calculator's expression (its
/// answer is the side figure), an emoji's glyph, else its title.
fn poster_big(item: &Item, cx: &App) -> String {
    match item {
        Item::Calc { expr, .. } => expr.clone(),
        Item::Hit(h) if h.provider == "emoji" => h.key.clone(),
        _ => poster_title_sub(item, cx).0,
    }
}

/// The hero word's size: the base size scaled by the typography setting,
/// shrunk only when the word itself would overflow the field.
fn poster_hero_px(text_len: usize, avail_w: f32, scale: f32) -> f32 {
    let base = HERO_BASE_PX * scale;
    let est = text_len as f32 * HERO_CHAR_W * base;
    if est <= avail_w { base } else { (base * avail_w / est.max(1.0)).max(HERO_MIN_PX * scale) }
}

impl LauncherView {
    fn poster_pill_row(&mut self, i: usize, item: &Item, pill_h: f32, lead_px: f32, grouped: bool, look: &mandara_config::workflow::LauncherLook, palette: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let ignore_mouse = look.ignore_mouse;
        let compact = look.compact;
        let (title, sub) = poster_title_sub(item, cx);
        let badge = self.badge(i, item, look, cx);
        let lead = self.lead(item, lead_px, palette, cx);
        // Hover selects in place: rows never move, so no hold is needed
        // here (the wheel's own hold still guards hover after a step).
        let hover = cx.listener(move |this, hovered: &bool, _, cx| {
            if *hovered && !ignore_mouse && !this.wheel_hold && this.selected != i {
                this.selected = i;
                cx.notify();
            }
        });
        let selected = i == self.selected;
        let accent = crate::plugins::panel_fx::readable(palette.primary, palette);
        let fg = accent.best_on(Color::hex("#ffffff"), Color::hex("#101010"));
        let title_c = if selected { fg } else { palette.on_surface };
        let sub_c = if selected { fg.with_alpha(0.78) } else { palette.on_surface_variant };
        let hover_fill = Color::oklch((palette.surface_container_high.lightness() + 0.04).min(0.95), palette.surface_container_high.chroma(), palette.surface_container_high.hue());
        div()
            .id(("poster-row", i))
            .h(px(pill_h))
            .flex_none()
            .px(px(PILL_PAD_X))
            .rounded(px(if grouped { GROUP_ROW_RADIUS } else { pill_h / 2.0 }))
            .flex()
            .items_center()
            .gap(px(tokens::MD))
            .cursor_pointer()
            // Inside a grouped card the card is the surface: rows stay clear
            // until hovered. The flat list keeps its separated pills.
            .when(selected, |el| el.bg(accent.hsla()).rounded(px(PILL_SELECTED_RADIUS_PX)))
            .when(!selected && !grouped, |el| el.bg(palette.surface_container_high.hsla()))
            .when(!selected, |el| el.hover(move |s| s.bg(hover_fill.hsla())))
            .child(lead)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(div().truncate().text_size(px(crate::kit::text::BODY + 2.0)).font_weight(FontWeight::SEMIBOLD).text_color(title_c.hsla()).child(title))
                    .when(!compact && !sub.is_empty(), |el| el.child(div().truncate().text_size(px(crate::kit::text::LABEL)).text_color(sub_c.hsla()).child(sub))),
            )
            .when_some(badge, |el, b| {
                el.child(
                    div()
                        .flex_none()
                        .px(px(PILL_BADGE_PAD_X))
                        .h(px(PILL_BADGE_H))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .bg(if selected { fg.with_alpha(0.18).hsla() } else { palette.on_surface.with_alpha(0.06).hsla() })
                        .text_size(px(MICRO_TEXT_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if selected { fg.hsla() } else { palette.on_surface_variant.hsla() })
                        .child(b.to_uppercase()),
                )
            })
            .on_hover(hover)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.activate(i, false, cx)))
            .into_any_element()
    }

    fn poster_grid_rows(&mut self, range: std::ops::Range<usize>, g: GridGeom, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let palette = mandara_core::frame_palette(window, cx);
        let rtl = crate::bidi::rtl();
        let t = self.reflow.value();
        let ignore_mouse = self.look.ignore_mouse;
        let choreo = mandara_core::choreo::choreography();
        let (opened, origin) = self.cascade;
        let selected = self.selected;
        let mut out = Vec::with_capacity(range.len());
        for r in range {
            let mut row = div().row().w_full().h(px(g.tile_h));
            for i in r * g.cols..((r + 1) * g.cols).min(self.results.len()) {
                let item = self.results[i].clone();
                let prev = self.reflow_from.get(&super::usage_key(&item)).copied();
                let (dx, dy, opacity) = super::launcher_looks::reflow(prev, i, &g, rtl, t);
                let (dx, dy, opacity) = match choreo.item(opened, i, origin, rtl, ROW_CASCADE_PX) {
                    Some((cx_, cy, alpha)) => (dx + cx_, dy + cy, opacity * alpha),
                    None => (dx, dy, opacity),
                };
                let lead = self.lead(&item, g.icon, &palette, cx);
                let title = super::launcher_looks::title_of(&item);
                let hover = cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered && !ignore_mouse && !this.wheel_hold && this.selected != i {
                        this.selected = i;
                        cx.notify();
                    }
                });
                // No card: the icon plate on the poster and its name,
                // with a pastel shape blooming behind the selected one.
                let is_selected = i == selected;
                let seat = div()
                    .relative()
                    .size(px(g.icon))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(is_selected, |el| {
                        let halo_side = g.icon * TILE_HALO_SCALE;
                        el.child(
                            shape_div(mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, halo_side, pastel(&palette, TURN_CPU))
                                .absolute()
                                .left(px((g.icon - halo_side) / 2.0))
                                .top(px((g.icon - halo_side) / 2.0)),
                        )
                    })
                    .child(div().relative().child(lead));
                row = row.child(
                    div()
                        .id(("poster-tile", i))
                        .relative()
                        .left(px(dx))
                        .top(px(dy))
                        .opacity(opacity)
                        .w(px(g.cell_w))
                        .h(px(g.tile_h))
                        .flex()
                        .flex_col()
                        .items_center()
                        .cursor_pointer()
                        .child(div().pt(px(TILE_PAD_TOP)).child(seat))
                        .child(
                            div()
                                .mt(px(TILE_NAME_GAP))
                                .w_full()
                                .px(px(TILE_NAME_PAD_X))
                                .text_center()
                                .line_clamp(TILE_NAME_LINES)
                                .text_ellipsis()
                                .text_size(px(crate::kit::text::BODY_S))
                                .line_height(px(TILE_NAME_LINE_H))
                                .font_weight(if is_selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                .text_color(if is_selected { palette.on_surface.hsla() } else { palette.on_surface_variant.hsla() })
                                .child(title),
                        )
                        .on_hover(hover)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.activate(i, false, cx))),
                );
            }
            out.push(row.into_any_element());
        }
        out
    }

    fn poster_strip(&mut self, item: Option<&Item>, idx: usize, inner_w: f32, palette: &MandaraPalette, mono: &SharedString, cx: &mut Context<Self>) -> (AnyElement, f32) {
        let (bad, eyebrow, big, side_kind, side_label) = match item {
            None => (true, t("No match").to_string(), t("Nothing").to_string(), PosterKind::File, t("Results").to_string()),
            Some(item) => {
                let kind = PosterKind::of(item);
                let big = poster_big(item, cx);
                (false, if idx == 0 { t("Top hit") } else { t("Selected") }.to_string(), big, kind, tr(kind.label()).to_string())
            }
        };
        let fill = if bad {
            let hue = palette.urgent_coral.hue();
            Color::oklch(0.8, 0.09, hue)
        } else {
            palette.primary
        };
        let ink = if bad {
            let hue = palette.urgent_coral.hue();
            Color::oklch(0.27, 0.05, hue)
        } else {
            palette.on_primary
        };
        let on_tint = ink.with_alpha(0.62);
        let lead_visual: Option<AnyElement> = match item {
            Some(item) => poster_lead_visual(self, item, STRIP_LEAD_PX, palette, cx),
            None => Some(poster_badge(side_kind, icon("search", STRIP_LEAD_PX * 0.52, palette.primary).into_any_element(), STRIP_LEAD_PX, ink, fill).into_any_element()),
        };
        let lead_w = if lead_visual.is_some() { STRIP_LEAD_PX + tokens::MD } else { 0.0 };
        let big_px = poster_strip_layout(&big, inner_w, lead_w);
        let big_el = div()
            .min_w(px(0.0))
            .truncate()
            .font_family(UNBOUNDED)
            .text_size(px(big_px))
            .line_height(px(big_px * 1.08))
            .font_weight(FontWeight::BLACK)
            .font_features(tabular_nums())
            .text_color(ink.hsla())
            .when(lead_visual.is_some(), |el| el.ml(px(tokens::MD)))
            .child(ltr_isolate(&big));
        let eyebrow_el = div()
            .font_family(mono.clone())
            .text_size(px(EYEBROW_PX))
            .font_weight(FontWeight::BOLD)
            .text_color(on_tint.hsla())
            .child(eyebrow.to_uppercase());
        // The head row: the moment at the left, the kind's label alone at
        // the right (its visual leads the word below instead).
        let head_row = div()
            .h(px(STRIP_HEAD_ROW_H))
            .row()
            .items_center()
            .justify_between()
            .gap(px(tokens::MD))
            .child(eyebrow_el)
            .child(
                div()
                    .flex_none()
                    .min_w(px(0.0))
                    .max_w(px(STRIP_SIDE_LABEL_MAX_W))
                    .truncate()
                    .font_family(mono.clone())
                    .text_size(px(EYEBROW_PX))
                    .font_weight(FontWeight::BOLD)
                    .text_color(on_tint.hsla())
                    .child(side_label.to_uppercase()),
            )
            .into_any_element();
        // The big row: the lead visual, the word, then its arrow at the
        // word's own size immediately beside it (nothing to open: no
        // arrow).
        let mut big_row = div()
            .mt(px(STRIP_EYEBROW_GAP_PX))
            .h(px(STRIP_BIG_ROW_H))
            .row()
            .items_center()
            .when_some(lead_visual, |el, lead| el.child(lead))
            .child(big_el);
        if !bad {
            // A text arrow in the display face at the word's weight:
            // heavy like the Translator poster's arrow, never a drawn
            // icon or a thin mono glyph.
            big_row = big_row.child(
                div()
                    .ml(px(tokens::MD))
                    .flex_none()
                    .font_family(UNBOUNDED)
                    .font_weight(FontWeight::BLACK)
                    .text_size(px(big_px))
                    .line_height(px(STRIP_BIG_ROW_H))
                    .text_color(ink.with_alpha(0.9).hsla())
                    .child("→"),
            );
        }
        let big_row = big_row.into_any_element();
        let el = div()
            .relative()
            .overflow_hidden()
            .h(px(STRIP_H))
            .flex_none()
            .rounded(px(crate::style::radius(STRIP_RADIUS_PX)))
            .bg(fill.hsla())
            .child(
                shape_div(mandara_core::shape::Shape::Cookie { lobes: 6, depth: 0.15 }, STRIP_SUNNY_PX, ink.with_alpha(STRIP_SUNNY_ALPHA))
                    .absolute()
                    .right(px(-STRIP_SUNNY_BLEED_PX))
                    .top(px(-STRIP_SUNNY_BLEED_PX)),
            )
            .child(
                div()
                    .relative()
                    .h_full()
                    .p(px(STRIP_PAD_PX))
                    .flex()
                    .flex_col()
                    .child(head_row)
                    .child(big_row),
            )
            .into_any_element();
        (el, STRIP_H)
    }

    pub(super) fn render_poster(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::launcher_place::{Join, Rect};
        use mandara_config::workflow::LauncherEdge;
        let _frame = crate::plugins::diagnostics::frame(cx.entity_id().as_u64());
        if !self.settle(window, cx) && !self.closing {
            window.request_animation_frame();
            return div().id("launcher-root").size_full().track_focus(&self.focus).into_any_element();
        }
        self.scale = window.scale_factor();
        for (path, edge) in self.icons.begin_frame() {
            crate::icon_raster::forget_edge(&path, edge, window, cx);
        }
        let palette = mandara_core::frame_palette(window, cx);
        let f = fonts(cx);
        let cfg = config_snapshot(cx);
        crate::components::grain::prepare(crate::components::grain::Slot::Launcher, &cfg.grain.launcher, &palette, window, cx);
        crate::components::grain::prepare(crate::components::grain::Slot::Cards, &cfg.grain.cards, &palette, window, cx);
        let _motion = mandara_core::spring::MotionScope::new(mandara_config::motion::surface_speed(cfg.motion.surfaces.launcher));
        let look = self.look.clone();
        let viewport = window.viewport_size();
        let (sw, sh) = (f32::from(viewport.width), f32::from(viewport.height));
        let compact = look.compact;
        let pill_h = if compact { PILL_H_COMPACT } else { PILL_H };
        let lead_px = if compact { PILL_LEAD_COMPACT_PX } else { PILL_LEAD_PX };
        let grid = self.grid_active();
        let grouped = !grid && !self.sections.is_empty();
        // Grouped rows sit nearly flush inside their card.
        let step = pill_h + if grouped { GROUP_ROW_GAP } else { PILL_GAP };
        let n = self.count();
        // The strip is the selected item's row: its slot in the list
        // below stays in place as a quiet placeholder, so rows never
        // move when the selection does. A lone result (a calculator
        // answer) has no list at all.
        let show_list = n != 1;
        let output = self.output.as_deref();
        let bar_here = output.is_none_or(|o| cfg.bar_on_output(o));
        let anchor = crate::launcher_place::anchor_on(output, cx);
        let button = anchor.and_then(|a| a.button);
        let bar_span = anchor.map(|a| a.span);
        let (_, max_h) = look.size();
        let probe_w = crate::launcher_place::for_config_with_bar(&cfg, (sw, sh), max_h, bar_here, bar_span, button).rect.w;
        let g = grid.then(|| {
            let g = grid_geom(probe_w - POSTER_PAD * 2.0, look.grid_icon(), look.grid_columns);
            // The poster's tiles are taller than the classic grid's (the
            // icon seat plus its name below): one tile height everywhere.
            let tile_h = TILE_PAD_TOP + g.icon + TILE_NAME_GAP + TILE_NAME_LINE_H * TILE_NAME_LINES as f32 + TILE_PAD_BOTTOM;
            GridGeom { tile_h, ..g }
        });
        if let Some(g) = g {
            self.grid_cols = g.cols;
        }
        let chips = grid && show_list && look.grid_categories && !self.categories.is_empty();
        let chips_h = if chips { super::launcher_looks::CHIPS_H } else { 0.0 };
        let empty_query = self.query.trim().is_empty();
        let show_prefixes = look.hints && empty_query && !grid;
        let prefix_h = if show_prefixes { PREFIX_ROWS * PREFIX_PILL_H + (PREFIX_ROWS - 1.0) * PREFIX_GAP } else { 0.0 };
        // The strip's height is a constant ([`STRIP_H`]): moving the
        // selection (hover or arrows) never grows or shrinks the card
        // under the cursor.
        // Blocks above the results, with the column gaps between them.
        let fixed_blocks = 6;
        let fixed_h = HEADER_H + HERO_H + SUBROW_H + prefix_h + STRIP_H + FOOTER_H;
        let chrome = POSTER_PAD * 2.0 + fixed_h + BLOCK_GAP * (fixed_blocks as f32 - 1.0) + if show_prefixes { BLOCK_GAP } else { 0.0 } + if chips { BLOCK_GAP + chips_h } else { 0.0 };
        let room = (max_h - chrome).max(0.0);
        let max_rows_cfg = cfg.launcher.max_results.clamp(3, 12);
        let mut lay = if grouped { list_layout(n, &self.sections, step, GROUP_HEAD_H + SECTION_GAP) } else { Default::default() };
        if grouped {
            // The last card's bottom padding scrolls into view too.
            lay.total += GROUP_CARD_PAD;
        }
        let (list_h, shown_rows) = if !show_list {
            (0.0, 0)
        } else if let Some(g) = g {
            let th = TILE_PAD_TOP + g.icon + TILE_NAME_GAP + TILE_NAME_LINE_H * TILE_NAME_LINES as f32 + TILE_PAD_BOTTOM;
            let total_rows = n.div_ceil(g.cols).max(1);
            let vis = ((room / th).floor() as usize).max(1).min(total_rows);
            (vis as f32 * th, vis * g.cols)
        } else if grouped {
            let headers_h = lay.headers.len() as f32 * (GROUP_HEAD_H + SECTION_GAP);
            let cap = max_rows_cfg as f32 * step + headers_h;
            let limit = lay.total.min(cap).min(room.max(step));
            // Snap to a row boundary: a pill sliced mid-row at the list's
            // edge reads as a glitch, not as scroll room.
            let snapped = lay.item_y.iter().rfind(|y| **y + pill_h <= limit + 0.5).map(|y| *y + pill_h).unwrap_or(step.min(lay.total.max(step)));
            (snapped.max(step.min(lay.total.max(step))), n)
        } else if n == 0 {
            (EMPTY_H, 0)
        } else {
            let fit = (room / step).floor() as usize;
            let shown = n.min(max_rows_cfg.min(fit).max(MIN_ROWS).min(n.max(1)));
            ((shown.max(1) as f32) * step - PILL_GAP, shown)
        };
        let results_h = if !show_list { 0.0 } else if chips { chips_h + BLOCK_GAP + list_h } else { list_h };
        let block_count = (if show_list { 6 } else { 5 }) + if show_prefixes { 1 } else { 0 } + if chips { 1 } else { 0 };
        let full_h = POSTER_PAD * 2.0 + fixed_h + results_h + BLOCK_GAP * (block_count as f32 - 1.0);
        let place = crate::launcher_place::for_config_with_bar(&cfg, (sw, sh), full_h, bar_here, bar_span, button);
        let full_h = place.rect.h;
        let (spring, custom) = crate::shell::spring_for(DRAWER_SPRING, &cfg.panels.spring);
        let instant = cfg.panels.animation == mandara_config::surfaces::PanelAnimation::None;
        if !self.placed {
            self.rest.snap_to(place.rect.to_bounds());
            self.open.snap_to(0.0);
            self.placed = true;
        }
        self.rest.set_config(spring);
        self.open.set_config(if self.closing { mandara_core::SpringConfig::critical(CLOSE_STIFFNESS) } else { spring });
        self.rest.set_instant(instant);
        self.open.set_instant(instant);
        self.rest.set_target(place.rect.to_bounds());
        self.open.set_target(if self.closing { 0.0 } else { 1.0 });
        if grouped && let Some(&top) = lay.item_y.get(self.selected) {
            let above = if lay.headers.iter().any(|(y, _)| (top - (GROUP_HEAD_H + SECTION_GAP) - y).abs() < 0.5) { GROUP_HEAD_H + SECTION_GAP } else { 0.0 };
            self.list_scroll.set_target(follow(self.list_scroll.target(), top, step, above, list_h, lay.total));
        }
        let dt = self.clock.tick(Instant::now());
        let a = crate::shell::step_spring(&mut self.rest, custom, dt);
        let opening = crate::shell::step_spring(&mut self.open, custom, dt);
        let c = self.list_scroll.step(dt);
        let d = self.reflow.step(dt);
        if self.closing && !opening {
            self.release(window, cx);
            window.remove_window();
            return div().id("launcher-root").size_full().into_any_element();
        } else if a || opening || c || d {
            window.request_animation_frame();
        } else {
            self.clock.idle();
        }
        let rest = Rect::from_bounds(self.rest.value());
        let opened = self.open.value();
        let cur = place.start.lerp(rest, opened);
        let progress = opened.clamp(0.0, 1.0);
        let (x, y, h) = (cur.x, cur.y, cur.h);
        self.rect = (x, y, cur.w, h);
        let choreo = mandara_core::choreo::choreography();
        let rtl = crate::bidi::rtl();
        let origin = launcher_origin(place.start, rest);
        self.cascade = (opened, origin);

        // Header.
        let header = div()
            .h(px(HEADER_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(tokens::MD))
            .child(shape_badge("grid", HEADER_BADGE_PX, BADGE_APP, TURN_CPU, &palette))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .child(div().font_family(f.mono.clone()).text_size(px(EYEBROW_PX)).font_weight(FontWeight::BOLD).text_color(palette.on_surface_variant.hsla()).child(t("Launcher").to_uppercase()))
                    .child(div().truncate().text_size(px(SCOPE_TEXT_PX)).text_color(palette.on_surface_variant.hsla()).child(poster_scope(&self.query, &self.ctx.providers, self.agent_enabled))),
            )
            .child(
                div()
                    .id("poster-settings")
                    .size(px(SETTINGS_BUTTON_PX))
                    .flex_none()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(palette.surface_container_high.with_alpha(0.55).hsla())
                    .hover(|s| s.bg(palette.surface_container_high.hsla()))
                    .child(icon("sliders", 15.0, palette.on_surface_variant))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.close(cx);
                        crate::state::open_studio_at(Some("launcher".into()), cx);
                    })),
            );

        // Hero field.
        let (prefix, needle) = match poster_prefix(&self.query, &self.ctx.providers, self.agent_enabled) {
            Some(pair) => pair,
            None => (String::new(), self.query.trim_start().to_string()),
        };
        let leading_chars = self.query.chars().take_while(|c| c.is_whitespace()).count();
        let prefix_chars = leading_chars + prefix.chars().count();
        let display = needle.clone();
        let display_caret = self.caret.saturating_sub(prefix_chars);
        let scale = cfg.typography.scale;
        let token_w = if prefix.is_empty() { 0.0 } else { prefix.chars().count() as f32 * 9.0 * scale + 44.0 };
        let fig_text_w = if empty_query { 76.0 } else { 64.0 };
        let avail_w = (place.rect.w - POSTER_PAD * 2.0 - HERO_PAD_X * 2.0 - token_w - fig_text_w * scale - tokens::MD).max(40.0);
        let hero_text = if display.is_empty() { t("Run anything").to_string() } else { display.clone() };
        let hero_px = poster_hero_px(hero_text.chars().count(), avail_w, scale);
        self.field_px = hero_px;
        let bad = !empty_query && n == 0;
        let token_el = (!prefix.is_empty()).then(|| {
            div()
                .h(px(TOKEN_H))
                .px(px(TOKEN_PAD_X))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .gap(px(TOKEN_GAP))
                .bg(palette.primary.hsla())
                .text_color(palette.on_primary.hsla())
                .text_size(px(TOKEN_TEXT_PX))
                .font_weight(FontWeight::BOLD)
                .font_family(f.mono.clone())
                .child(prefix.clone())
        });
        let fig_el = if empty_query {
            div()
                .flex_none()
                .font_family(f.mono.clone())
                .text_size(px(MICRO_TEXT_PX))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.on_surface_variant.hsla())
                .child(tf("{count} apps", &[("count", &self.ctx.catalog.apps.len().to_string())]).to_uppercase())
                .into_any_element()
        } else {
            div()
                .flex_none()
                .flex()
                .items_baseline()
                .gap(px(HERO_FIG_GAP))
                .font_family(UNBOUNDED)
                .font_weight(FontWeight::BLACK)
                .font_features(tabular_nums())
                .child(div().text_size(px(HERO_ARROW_PX * scale)).text_color(palette.primary.hsla()).child("→"))
                .child(div().text_size(px(HERO_FIG_PX * scale)).text_color(if bad { palette.urgent_coral.hsla() } else { palette.primary.hsla() }).child(ltr_isolate(&format!("{:02}", n))))
                .into_any_element()
        };
        let hero_offset_chars = prefix_chars;
        let hero = div()
            .h(px(HERO_H))
            .flex_none()
            .px(px(HERO_PAD_X))
            .rounded_full()
            .flex()
            .items_center()
            .gap(px(tokens::MD))
            .cursor_text()
            .font_family(UNBOUNDED)
            .font_weight(FontWeight::BLACK)
            .bg(palette.surface_container_high.hsla())
            .border_2()
            .border_color(if bad { palette.urgent_coral.with_alpha(0.7).hsla() } else { palette.primary.with_alpha(0.55).hsla() })
            .children(token_el)
            .child(self.query_field_in(hero_px, &needle, display_caret, t("Run anything").into(), &palette, self.focus.is_focused(window)))
            .child(fig_el)
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                this.focus.focus(window, cx);
                if e.click_count >= 2 {
                    this.select_all = !this.query.is_empty();
                } else {
                    let text: String = this.query.chars().skip(hero_offset_chars).collect();
                    this.field_px = hero_px;
                    this.caret_at_in(e.position.x, window, cx, &text, &gpui::SharedString::from(UNBOUNDED), hero_offset_chars);
                }
                cx.notify();
            }));

        // Sub-row.
        let sub_text: String = if bad {
            t("Check the spelling — or clear the word").to_string()
        } else if empty_query {
            t("Type a word — the strip is what Enter does").to_string()
        } else if route_is_calc(&self.query) {
            t("One exact answer").to_string()
        } else {
            poster_breakdown(&self.results)
        };
        let subrow = div()
            .h(px(SUBROW_H))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(tokens::SM))
            .child(div().w(px(TICK_W_PX)).h(px(TICK_H_PX)).flex_none().rounded_full().bg(if bad { palette.urgent_coral.hsla() } else { palette.primary.hsla() }))
            .child(div().min_w(px(0.0)).truncate().text_size(px(SUBROW_TEXT_PX)).text_color(palette.on_surface_variant.hsla()).child(sub_text));

        // Prefix pills (empty list browse only; the grid's chips take the row).
        let prefixes_el = show_prefixes.then(|| {
            let mut entries: Vec<(String, &'static str)> = vec![
                ("/".into(), tk("slash commands")),
                ("=".into(), tk("calculate")),
            ];
            if self.agent_enabled {
                entries.push((mandara_services::command_agent::PREFIX.to_string(), tk("AI agent")));
            }
            for (id, p) in self.ctx.providers.all() {
                if p.enabled && !p.prefix.is_empty() {
                    let word = match id {
                        "emoji" => tk("emoji"),
                        "windows" => tk("windows"),
                        "clipboard" => tk("clipboard"),
                        "wallpapers" => tk("wallpapers"),
                        "files" => tk("files"),
                        _ => tk("actions"),
                    };
                    entries.push((p.prefix.clone(), word));
                }
            }
            div()
                .h(px(prefix_h))
                .flex_none()
                .flex()
                .flex_wrap()
                .gap(px(PREFIX_GAP))
                .children(entries.into_iter().map(|(prefix, word)| {
                    let set = prefix.clone();
                    div()
                        .id(SharedString::from(format!("poster-prefix-{prefix}")))
                        .h(px(PREFIX_PILL_H))
                        .px(px(PREFIX_PILL_PAD_X))
                        .flex_none()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .gap(px(PREFIX_PILL_INNER_GAP))
                        .cursor_pointer()
                        .bg(palette.surface_container_high.with_alpha(0.55).hsla())
                        .font_family(f.mono.clone())
                        .text_size(px(MICRO_TEXT_PX))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .hover(|s| s.bg(palette.surface_container_high.hsla()))
                        .child(div().text_color(palette.primary.hsla()).child(prefix))
                        .child(t(word))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_query(set.clone(), cx)))
                        .into_any_element()
                }))
                .into_any_element()
        });

        // Strip.
        let strip_item = self.results.get(self.selected).cloned();
        let (strip_el, _) = self.poster_strip(strip_item.as_ref(), self.selected, probe_w - POSTER_PAD * 2.0 - STRIP_PAD_PX * 2.0, &palette, &f.mono, cx);

        // Results.
        let results_el: AnyElement = if let Some(g) = g {
            let grid_el = uniform_list("poster-grid", n.div_ceil(g.cols).max(1), cx.processor(move |this, range: std::ops::Range<usize>, window, cx| this.poster_grid_rows(range, g, window, cx)))
                .track_scroll(&self.grid_scroll)
                .h(px(list_h))
                .w_full()
                .into_any_element();
            let mut col = div().flex().flex_col().gap(px(BLOCK_GAP));
            if chips {
                col = col.child(self.chips_element(&palette, None, window, cx));
            }
            col.child(
                div()
                    .on_mouse_move(cx.listener(|this: &mut Self, _: &gpui::MouseMoveEvent, _, _| this.wheel_hold = false))
                    .child(grid_el),
            )
            .into_any_element()
        } else if n == 0 {
            div()
                .h(px(EMPTY_H))
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(tokens::MD))
                .child(shape_badge("search", 48.0, (mandara_core::shape::Shape::Flower { petals: 8, depth: 0.35 }, 0.5, 0.0), TURN_CPU, &palette))
                .child(
                    div()
                        .text_center()
                        .text_size(px(EMPTY_HINT_TEXT_PX))
                        .text_color(palette.on_surface_variant.hsla())
                        .child(t("Every prefix still works — “/” commands, “=” maths, “:” emoji and the rest.")),
                )
                .into_any_element()
        } else if grouped {
            let scroll = self.list_scroll.value();
            let mut list = div()
                .relative()
                .h(px(list_h))
                .w_full()
                .overflow_hidden()
                .flex_none()
                .on_mouse_move(cx.listener(|this: &mut Self, _: &gpui::MouseMoveEvent, _, _| this.wheel_hold = false));
            for (y, label) in lay.headers.iter().copied() {
                if y + GROUP_HEAD_H + SECTION_GAP < scroll || y > scroll + list_h {
                    continue;
                }
                list = list.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(y - scroll))
                        .h(px(GROUP_HEAD_H + SECTION_GAP))
                        .flex()
                        .items_end()
                        .pb(px(GROUP_HEAD_PAD_BOTTOM))
                        .font_family(f.mono.clone())
                        .text_size(px(EYEBROW_PX))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.on_surface_variant.hsla())
                        .child(tr(label).to_uppercase()),
                );
            }
            // One grouped card per section (apps, actions, …), behind its
            // rows: the header stays above it, as on the panels.
            for (k, &(start, _)) in self.sections.iter().enumerate() {
                let end = self.sections.get(k + 1).map_or(n, |&(next, _)| next).min(n);
                if end <= start {
                    continue;
                }
                let (Some(&top), Some(&bottom)) = (lay.item_y.get(start), lay.item_y.get(end - 1)) else { continue };
                let card_top = top - GROUP_CARD_PAD;
                let card_h = bottom + pill_h + GROUP_CARD_PAD - card_top;
                if card_top + card_h < scroll || card_top > scroll + list_h {
                    continue;
                }
                list = list.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(card_top - scroll))
                        .h(px(card_h))
                        .rounded(px(GROUP_CARD_RADIUS))
                        .bg(palette.surface_container.hsla()),
                );
            }
            for i in 0..n {
                let Some(&top) = lay.item_y.get(i) else { continue };
                if top + pill_h <= scroll || top >= scroll + list_h {
                    continue;
                }
                let item = self.results[i].clone();
                let row = self.poster_pill_row(i, &item, pill_h, lead_px, true, &look, &palette, cx);
                list = list.child(div().absolute().left_0().right_0().top(px(top - scroll)).child(row));
            }
            if lay.total == 0.0 {
                list = list.child(div().size_full().flex().items_center().justify_center().text_color(palette.on_surface_variant.hsla()).child(t("No results")));
            }
            list.into_any_element()
        } else {
            let first_visible = self.selected.saturating_sub(shown_rows.saturating_sub(1));
            let items: Vec<(usize, Item)> = self.results.iter().enumerate().skip(first_visible).take(shown_rows.max(1)).map(|(i, it)| (i, it.clone())).collect();
            let rows_el: Vec<AnyElement> = items
                .into_iter()
                .enumerate()
                .map(|(k, (i, item))| {
                    let row = self.poster_pill_row(i, &item, pill_h, lead_px, false, &look, &palette, cx);
                    match choreo.item(opened, k, origin, rtl, ROW_CASCADE_PX) {
                        Some((dx, dy, alpha)) => div().relative().left(px(dx)).top(px(dy)).opacity(alpha).child(row).into_any_element(),
                        None => row,
                    }
                })
                .collect();
            div()
                .relative()
                .h(px(list_h))
                .flex_none()
                .on_scroll(cx.listener(move |this, e: &gpui::ScrollEvent, _, cx| this.wheel_select(e, step, 1, cx)))
                .on_mouse_move(cx.listener(|this: &mut Self, _: &gpui::MouseMoveEvent, _, _| this.wheel_hold = false))
                .child(div().flex().flex_col().gap(px(PILL_GAP)).children(rows_el))
                .into_any_element()
        };

        // Footer.
        let foot_item = self.results.get(self.selected);
        let foot_verb: &'static str = match foot_item {
            Some(item) => poster_foot_verb(item, cx),
            None => t("Clear"),
        };
        let hint_text = if look.hints {
            let move_part = if grid { t("←↑↓→ move") } else { t("↑↓ move") };
            let tab_part = if grid && chips { Some(t("Tab category")) } else { None };
            let mut parts = vec![move_part.to_string()];
            if let Some(tab) = tab_part {
                parts.push(tab.to_string());
            }
            parts.push(t("Enter opens").to_string());
            parts.push(t("Esc closes").to_string());
            parts.join(" · ")
        } else {
            String::new()
        };
        let footer = div()
            .h(px(FOOTER_H))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(tokens::MD))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .flex()
                    .items_center()
                    .font_family(f.mono.clone())
                    .text_size(px(MICRO_TEXT_PX))
                    .line_height(px(FOOTER_HINT_LINE_H))
                    .text_color(palette.on_surface_variant.hsla())
                    .when(look.hints, |el| el.child(hint_text)),
            )
            .child(
                div()
                    .id("poster-open")
                    .h(px(FOOTER_H))
                    .px(px(FOOTER_VERB_PAD_X))
                    .flex_none()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(tokens::SM))
                    .cursor_pointer()
                    .bg(if foot_item.is_some() { palette.primary.hsla() } else { palette.surface_container_high.hsla() })
                    .text_color(if foot_item.is_some() { palette.on_primary.hsla() } else { palette.on_surface_variant.hsla() })
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(icon("enter", 14.0, if foot_item.is_some() { palette.on_primary } else { palette.on_surface_variant }))
                    .child(foot_verb)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        if this.results.get(this.selected).is_some() {
                            this.activate(this.selected, false, cx);
                        } else {
                            this.set_query(String::new(), cx);
                        }
                    })),
            );

        let body_y = if place.edge == Some(LauncherEdge::Bottom) { rest.bottom() - full_h } else { rest.y };
        let (ex, ey) = choreo.entrance_offset(opened, origin, rtl, CONTENT_ENTRANCE_PX);
        let (lx, ly) = choreo.parallax_offset(opened, origin, rtl, CONTENT_PARALLAX_PX);
        let mut body = div()
            .absolute()
            .left(px(rest.x - x + ex + lx))
            .top(px(body_y - y + ey + ly))
            .w(px(rest.w))
            .h(px(full_h))
            .p(px(POSTER_PAD))
            .flex()
            .flex_col()
            .gap(px(BLOCK_GAP))
            .opacity(((progress - 0.3) / 0.5).clamp(0.0, 1.0))
            .child(header)
            .child(hero)
            .child(subrow);
        if let Some(p) = prefixes_el {
            body = body.child(p);
        }
        body = body.child(strip_el);
        if show_list {
            body = body.child(results_el);
        }
        body = body.child(footer);

        let joined = place.keep_bright.is_some() && place.join == Join::Flares;
        let (fill, seam) = super::panel_fill(&cfg, &palette, joined);
        let radius = crate::style::panel_radius(&cfg.bar);
        let scale_f = window.scale_factor();
        let surface: AnyElement = match (place.join, place.edge) {
            (Join::Flares | Join::Flush, Some(edge)) => {
                let (e, sy) = match edge {
                    LauncherEdge::Top => (mandara_core::Edge::Top, y - seam),
                    LauncherEdge::Bottom => (mandara_core::Edge::Bottom, y),
                };
                place.drawer(cur, radius, scale_f).element(e, Rect::new(x, sy, cur.w, h + seam), fill, scale_f)
            }
            _ => {
                let r = place.start_radius.map_or(radius, |r0| r0 + (radius - r0) * progress);
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(cur.w))
                    .h(px(h))
                    .rounded(px(r))
                    .bg(fill)
                    .border(px(crate::plugins::panel_fx::edge_px()))
                    .border_color(crate::plugins::panel_fx::surface_edge(&palette, cfg.theme.adjustments.rim_intensity).hsla())
                    .shadow(crate::plugins::panel_fx::elevation_scaled(&palette, progress, cfg.panels.shadow_strength))
                    .into_any_element()
            }
        };
        let surface = match crate::components::grain::layer(crate::components::grain::Slot::Launcher, gpui::Corners::all(px(radius))) {
            Some(gr) => div().absolute().size_full().child(surface).child(div().absolute().left(px(x)).top(px(y)).w(px(cur.w)).h(px(h)).child(gr)).into_any_element(),
            None => surface,
        };
        let surface = if place.fades && progress < 1.0 { div().absolute().size_full().opacity(progress).child(surface).into_any_element() } else { surface };
        let dim = look.dim.clamp(0.0, DIM_MAX) * progress;
        let dim_el = (dim > 0.0).then(|| {
            let mut bar = crate::bar::layout::Metrics::of(&cfg, crate::style::radius_scale());
            if let Some((_, width)) = bar_span {
                bar.notch_fit = width;
            }
            crate::bar::scrim::element((sw, sh), &bar, place.keep_bright, gpui::black().opacity(dim), scale_f)
        });
        let hover_close = place.hover_close;

        div()
            .id("launcher-root")
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .font_family(f.ui.clone())
            .text_start()
            .font_weight(crate::style::body_weight())
            .text_color(palette.on_surface.hsla())
            .text_size(px(ROOT_TEXT_PX * cfg.typography.scale))
            .on_key_down(cx.listener(|this, e, window, cx| this.on_key(e, window, cx)))
            .on_mouse_move(cx.listener(move |this, e: &gpui::MouseMoveEvent, _, cx| {
                let (rx, ry, rw, rh) = this.rect;
                let inside = crate::dismiss::Rect::new(rx, ry, rw, rh).contains(f32::from(e.position.x), f32::from(e.position.y), LEAVE_SLACK_PX);
                if inside {
                    this.entered = true;
                    this.leave_task = None;
                } else if this.entered && this.leave_task.is_none() && hover_close {
                    let delay = crate::state::config(cx).read(cx).snapshot().panels.leave_delay();
                    this.leave_task = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(delay).await;
                        let _ = this.update(cx, |this, cx| this.close(cx));
                    }));
                }
            }))
            .child(
                div()
                    .id("launcher-outside")
                    .absolute()
                    .inset_0()
                    .children(dim_el)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| this.close(cx)))
                    .on_mouse_down(MouseButton::Right, cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| this.close(cx))),
            )
            .child(surface)
            .child(div().id("launcher-frame").absolute().left(px(x - place.flare.min(h))).top(px(y)).w(px(cur.w + 2.0 * place.flare.min(h))).h(px(h)).occlude())
            .child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(cur.w))
                    .h(px(h))
                    .overflow_hidden()
                    .when(place.fades, |el| el.opacity(progress))
                    .child(body),
            )
            .into_any_element()
    }
}

fn config_snapshot(cx: &App) -> std::sync::Arc<mandara_config::ShellConfig> {
    crate::state::config(cx).read(cx).snapshot()
}

fn route_is_calc(query: &str) -> bool {
    query.trim_start().starts_with('=')
}

#[cfg(test)]
mod tests {
    use super::*;



    #[test]
    fn the_strip_word_shrinks_to_fit_its_column() {
        // Short and medium names keep their sizes (the strip height
        // never changes with the selection), with the lead visual's
        // width and its gap already reserved ahead of the word.
        let lead_w = STRIP_LEAD_PX + tokens::MD;
        assert_eq!(poster_strip_layout("Terminal", 576.0, lead_w), STRIP_BIG_PX);
        assert_eq!(poster_strip_layout("Helium Browser", 576.0, lead_w), STRIP_BIG_PX);
        // A long command name shrinks to fit beside the corner arrow,
        // never below the floor.
        let px = poster_strip_layout("display brightness <output> <percent>", 576.0, lead_w);
        assert!((STRIP_BIG_MIN_PX..STRIP_BIG_PX).contains(&px), "px={px}");
        let est = 37.0 * px * STRIP_BIG_CHAR_W;
        assert!(est <= 576.0 - STRIP_ARROW_PX - tokens::MD - lead_w + 1.0, "est {est} must fit beside the arrow");
        // With no lead (a calculator, an emoji), the word keeps the
        // width the lead would have taken.
        let px = poster_strip_layout("display brightness <output> <percent>", 576.0, 0.0);
        let est = 37.0 * px * STRIP_BIG_CHAR_W;
        assert!(est <= 576.0 - STRIP_ARROW_PX - tokens::MD + 1.0, "est {est} must fit beside the arrow");
    }

    #[test]
    fn prefixes_split_the_needle_the_hero_shows() {
        let providers = mandara_config::workflow::LauncherProviders::default();
        assert_eq!(poster_prefix("fire", &providers, false), None, "plain text is the needle");
        assert_eq!(poster_prefix("=2+2", &providers, false), Some(("=".into(), "2+2".into())));
        assert_eq!(poster_prefix(">display brightness", &providers, false), Some((">".into(), "display brightness".into())));
        assert_eq!(poster_prefix("~notes", &providers, false), Some(("~".into(), "notes".into())));
    }
}
