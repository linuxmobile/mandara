//! Studio → Themes: the live preview, the theme gallery (`themes_page.rs`),
//! the looks gallery, the Cursors and Icons tabs (`cursor_page.rs`, `icons_page.rs`)
//! and the color / style settings, plus the desktop cards.
//!
//! * **Looks** — the built-in one-click looks (`mandara_config::looks`):
//!   bar or bar style preset, desktop widgets and cards, an HCT palette
//!   generated from an OKLCH seed, typography and the radius / opacity
//!   scale; then your own (`looks_yours.rs`). Each tile is a live mock
//!   drawn from the look's own palette (a handful of quads). Previews are
//!   the default. Applying one from your own setup first saves that setup
//!   as the "Before looks" profile; "Restore my look" brings it back (and
//!   the Profiles page's undo history covers every step).
//! * **Desktop cards** — the card kinds of
//!   `mandara_config::desktop_cards`, each on its own small surface; turn
//!   one on and pick where it sits (shown on Studio → Desktop → Cards;
//!   they are items of the widgets' shared list).

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{AnyElement, ClickEvent, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px};
use mandara_config::desktop_cards::{self as dc, CALENDAR, NOW_PLAYING};
use mandara_config::desktop_widgets::Anchor;
use mandara_config::looks::{self, LOOKS, LookDef, LookOptions};
use mandara_config::user_looks::UserLook;
use mandara_config::{BarLayout, BarPosition, ShellConfig};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tk, tr};
use mandara_theme::MandaraPalette;
use mandara_ui::bidi::Bidi as _;
use mandara_ui::icons::icon;
use mandara_ui::state::update_config;

use std::rc::Rc;
use super::compositor_page::{badge, card, chip, heading};
use super::themes_page::section_head;
use super::{DUX_SETTINGS_PREFIX, ICON_SETTINGS_GROUP, StudioView, swatch_list};
use crate::registry::desktop_settings::COMPONENTS;
use crate::registry::system_settings::CURSOR;
use crate::registry::{self, Section};
use crate::tokens::*;

/// Themes settings drawn by the galleries instead of as rows: light / dark
/// (the gallery's header) and the wallpaper scheme (the wallpaper card).
const SHOWN_ABOVE: &[&str] = &["/theme/mode", "/theme/source/variant"];
/// The app-theme switches, drawn as tiles by `app_templates::native`.
const APP_THEMES_GROUP: &str = "App themes";

/// The looks grid and tile drawing. Cards stay compact: a half-width window
/// keeps the three columns a full one has instead of two oversized cards.
const LOOK_GRID: CardGrid = CardGrid { min_w: 200.0, max_w: 340.0, gap: SPACE_16_PX };
const THUMB_H_PX: f32 = 150.0;
const THUMB_BAR_PX: f32 = 7.0;
const THUMB_HAIRLINE_PX: f32 = 4.0;
const THUMB_SIDE_PX: f32 = 8.0;
const THUMB_FRAME_PX: f32 = 2.0;
const THUMB_PILL_W_PX: [f32; 3] = [30.0, 22.0, 34.0];
const THUMB_MICRO_W_PX: f32 = 36.0;
const THUMB_CLOCK_PX: f32 = 20.0;
const THUMB_CARD: (f32, f32) = (62.0, 22.0);
const THUMB_CALENDAR_PX: f32 = 34.0;
const THUMB_INSET_PX: f32 = 8.0;
/// Background: how much of the accent tints the mock's sky.
const SKY_TINT: f32 = 0.35;
/// A look card's palette dots.
const LOOK_DOT_PX: f32 = DIM_10_PX;
/// Rows of Look cards shown before "Show more": the gallery was the page's
/// longest scroll.
const LOOK_ROWS: usize = 2;

/// The card kinds offered, with their label and description.
const CARDS: [(&str, &str, &str); 2] = [
    (NOW_PLAYING, tk("Now playing"), tk("Album art, title, a wavy progress line, controls and synced lyrics; shown while music plays")),
    (CALENDAR, tk("Calendar"), tk("This month with today marked, month paging and your next event")),
];
const CARD_ANCHORS: [(Anchor, &str); 9] = [
    (Anchor::TopLeft, tk("Top left")),
    (Anchor::Top, tk("Top")),
    (Anchor::TopRight, tk("Top right")),
    (Anchor::Left, tk("Left")),
    (Anchor::Center, tk("Center")),
    (Anchor::Right, tk("Right")),
    (Anchor::BottomLeft, tk("Bottom left")),
    (Anchor::Bottom, tk("Bottom")),
    (Anchor::BottomRight, tk("Bottom right")),
];

/// A look's blurb in the interface language (the English text lives in
/// `mandara_config::looks`; these mark it for translation).
/// "Expressive components": the component designs a look brings.
fn components_line(look: &LookDef) -> String {
    tf("{preset} components", &[("preset", &tr(super::component_designs::preset_name(look.components)))])
}

fn blurb(look: &LookDef) -> String {
    let key = match look.id {
        "corniche-dusk" => {
            tk("Rose evening glass: stacked clock, media card and glass pills.")
        }
        "pharos-ink" => {
            tk("Monochrome ink: a hairline bar dense with stats, a minimal clock and a calendar.")
        }
        "montaza-crimson" => {
            tk("Bold palace red: a classic clock in the centre.")
        }
        "qaitbay-forest" => {
            tk("Deep green: a giant classic clock in the centre and a dock media chip.")
        }
        "anfushi-wave" => {
            tk("Open sea: one tiny pill clock in the middle.")
        }
        "night-frame" => {
            tk("Midnight violet: a side bar framing the screen, a minimal clock and a calendar.")
        }
        "redmond" => tk("A Windows 11-style desktop: a centred taskbar with your apps, a stacked clock, notifications in the corner and no dock."),
        "cupertino" => tk("A macOS-style desktop: a slim menu bar on top, a magnifying dock below and a Spotlight-style search."),
        "corniche-frame" => tk("Expressive: the whole screen framed, round buttons, a scalloped rail and a minimal clock."),
        "raml-line" => tk("A tram line of flower stops along the top and down the left, stacked digits and the music card."),
        "lighthouse-rail" => tk("Only a wide rail of flower buttons in a coral screen frame, giant numerals and a calendar."),
        "phosphor" => tk("Terminal green: a monospace status line of stat blocks and a dot-matrix clock."),
        "pharos-lantern" => tk("Amber light: a lantern of scalloped buttons hanging from the top and a ring clock in the middle."),
        "stanley-arches" => tk("Three floating docks along the bottom like a bridge's arches and an analog clock."),
        "souk-tiles" => tk("Bright spice colours: one island of big squircle tiles at the bottom and a clock of boxes."),
        "sea-glass" => tk("No bar, only islands: rows of connected tiles floating under the top edge, a ring clock, music and a calendar."),
        "library-desk" => tk("Paper and ink for focused work: the productive bar at the bottom with tasks, notes and a focus timer."),
        "ink-rush" => tk("A cel-shaded comic desktop: thick ink outlines, hard shadows, halftone shading, bold colour and bouncy motion."),
        "zen" => tk("Nothing in the way: one tiny pill that hides until you touch the top edge, hot corners and stacked digits."),
        _ => look.blurb,
    };
    tr(key)
}

thread_local! {
    /// Each look's palette (dark), generated from its seed the first time
    /// its card shows.
    static PALETTES: RefCell<Vec<Option<MandaraPalette>>> = const { RefCell::new(Vec::new()) };
}

/// One of your Looks' palette: its own colour source when it changed the
/// parent's (a seed or a built-in theme), else the parent's; cached by Look
/// and source.
fn user_palette(look: &UserLook) -> MandaraPalette {
    thread_local! {
        static USER_PALETTES: RefCell<HashMap<(String, String), MandaraPalette>> = RefCell::new(HashMap::new());
    }
    let parent_index = LOOKS.iter().position(|l| l.id == look.parent).unwrap_or(0);
    let source = mandara_config::profiles::get_path_pub(&look.settings, "theme.source").map(|v| v.to_string()).unwrap_or_default();
    if source.is_empty() {
        return look_palette(parent_index);
    }
    let key = (look.id.clone(), source);
    USER_PALETTES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(p) = cache.get(&key) {
            return p.clone();
        }
        let parent = &LOOKS[parent_index];
        let dark = mandara_config::profiles::get_path_pub(&look.settings, "theme.mode").and_then(|v| v.as_str()).map_or(parent.dark, |m| m != "light");
        let resolved = mandara_config::profiles::get_path_pub(&look.settings, "theme.source").cloned().and_then(|v| v.try_into::<mandara_theme::ThemeSource>().ok());
        let palette = match resolved {
            Some(mandara_theme::ThemeSource::Seed { color, variant }) => {
                mandara_theme::material::palette_from_seed(color, variant, dark)
            }
            Some(mandara_theme::ThemeSource::Preset { preset }) => {
                mandara_theme::catalog::find(&preset).map_or_else(|| look_palette(parent_index), |t| t.palette(dark))
            }
            _ => look_palette(parent_index),
        };
        if cache.len() >= mandara_config::user_looks::MAX_LOOKS {
            cache.clear();
        }
        cache.insert(key, palette.clone());
        palette
    })
}

/// One of your Looks as its mock draws it: the parent, with your bar
/// (layout and edge) and theme mode where you changed them.
fn user_view(mine: &UserLook, parent: &'static LookDef) -> LookDef {
    let get = |path: &str| mandara_config::profiles::get_path_pub(&mine.settings, path).cloned();
    let mut view = *parent;
    let layout = get("bar.layout").and_then(|v| v.try_into::<BarLayout>().ok()).unwrap_or(parent.layout());
    let position = get("bar.position").and_then(|v| v.try_into::<BarPosition>().ok()).unwrap_or(parent.position());
    if layout != parent.layout() || position != parent.position() {
        view.bar = looks::LookBar::Plain { layout, position, screen_frame: parent.screen_frame(), opacity: 1.0, capsules: false, height: None };
    }
    if let Some(mode) = get("theme.mode").and_then(|v| v.as_str().map(str::to_owned)) {
        view.dark = mode != "light";
    }
    view
}

thread_local! {
    /// The Look cards that were on screen last frame (by key).
    static SHOWN: RefCell<std::collections::HashSet<String>> = RefCell::new(std::collections::HashSet::new());
}

/// Whether the card `key` was on screen last frame.
fn shown(key: &str) -> bool {
    SHOWN.with(|s| s.borrow().contains(key))
}

/// A card's stand-in mock while it is off screen.
fn placeholder(p: &MandaraPalette) -> AnyElement {
    div().h(px(THUMB_H_PX)).w_full().rounded(px(RADIUS_14_PX)).bg(p.surface_container_high.hsla()).into_any_element()
}

/// An empty overlay that notes whether its card is inside the window this
/// frame, and redraws once when that changes (so a card's mock is drawn
/// only while it can be seen).
fn visibility_probe(key: String) -> AnyElement {
    gpui::canvas(
        move |bounds, window, _| {
            let view = window.viewport_size();
            let on = bounds.bottom() > px(0.0) && bounds.top() < view.height && bounds.right() > px(0.0) && bounds.left() < view.width;
            let changed = SHOWN.with(|s| {
                let mut s = s.borrow_mut();
                if on { s.insert(key.clone()) } else { s.remove(&key) }
            });
            if changed {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

fn look_palette(i: usize) -> MandaraPalette {
    PALETTES.with(|p| {
        let mut p = p.borrow_mut();
        if p.is_empty() {
            p.resize(LOOKS.len(), None);
        }
        p[i].get_or_insert_with(|| { let l = &LOOKS[i]; mandara_theme::material::palette_from_seed(l.seed_color(), l.variant, l.dark) }).clone()
    })
}

/// A cheap live mock of a look, drawn with its own palette.
fn thumbnail(look: &LookDef, lp: &MandaraPalette) -> AnyElement {
    let bar_fill = lp.surface_container_high.hsla();
    let accent = lp.primary.hsla();
    let side = look.position().is_vertical();
    let mut root = div()
        .relative()
        .h(px(THUMB_H_PX))
        .w_full()
        .rounded(px(mandara_ui::style::concentric(SHAPE_XL_PX, SPACE_8_PX)))
        .overflow_hidden()
        .bg(lp.surface_dim.mix(lp.primary, SKY_TINT).hsla());
    // The bar.
    let pills = |el: gpui::Div| {
        el.children(THUMB_PILL_W_PX.iter().map(|w| {
            div().w(px(*w)).h(px(THUMB_BAR_PX)).rounded_full().bg(bar_fill)
        }))
    };
    // A bottom bar sits on the mock's bottom edge.
    let bottom = look.position() == BarPosition::Bottom;
    let edge = |el: gpui::Div, off: f32| {
        if bottom { el.bottom(px(off)) } else { el.top(px(off))
        }
    };
    root = root.child(match (side, look.layout()) {
        (true, _) => div()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(px(THUMB_SIDE_PX))
            .bg(bar_fill)
            .row()
            .flex_col()
            .items_center()
            .justify_between()
            .py(px(THUMB_INSET_PX))
            .child(div().size(px(THUMB_FRAME_PX * 2.0)).rounded_full().bg(accent))
            .child(div().size(px(THUMB_FRAME_PX * 2.0)).rounded_full().bg(accent)),
        (_, BarLayout::Hairline) => edge(div().absolute(), 0.0).left_0().right_0().h(px(THUMB_HAIRLINE_PX)).bg(bar_fill).border_b_1().border_color(accent),
        (_, BarLayout::Micro) => edge(div().absolute(), THUMB_FRAME_PX * 2.0).left_0().right_0().row().justify_center().child(div().w(px(THUMB_MICRO_W_PX)).h(px(THUMB_BAR_PX)).rounded_full().bg(bar_fill)),
        (_, BarLayout::FloatingPills) => pills(edge(div().absolute(), THUMB_FRAME_PX * 2.0).left(px(THUMB_INSET_PX)).right(px(THUMB_INSET_PX)).ltr_row().justify_between()),
        (_, BarLayout::ContiguousIsland) => edge(div().absolute(), THUMB_FRAME_PX * 2.0).left_0().right_0().row().justify_center().child(div().w(px(THUMB_PILL_W_PX[2] * 2.5)).h(px(THUMB_BAR_PX)).rounded_full().bg(bar_fill)),
        (_, BarLayout::MinimalEdge) => edge(div().absolute(), 0.0).left_0().right_0().h(px(THUMB_BAR_PX)).bg(bar_fill),
        (_, BarLayout::Notch) => edge(div().absolute(), 0.0).left(px(THUMB_INSET_PX * 2.0)).right(px(THUMB_INSET_PX * 2.0)).h(px(THUMB_BAR_PX)).rounded_b(px(THUMB_BAR_PX / 2.0)).bg(bar_fill),
    });
    if look.screen_frame() && side {
        root = root.child(div().absolute().inset_0().border_t(px(THUMB_FRAME_PX)).border_r(px(THUMB_FRAME_PX)).border_b(px(THUMB_FRAME_PX)).border_color(bar_fill).rounded(px(RADIUS_14_PX)));
    }
    let left0 = if side { THUMB_SIDE_PX + THUMB_INSET_PX } else { THUMB_INSET_PX };
    // The clock.
    if let Some((_, anchor)) = look.clock {
        let text: SharedString = "12:45".into();
        let (fx, fy) = anchor.fraction();
        let el = div().absolute().text_size(px(THUMB_CLOCK_PX)).font_weight(FontWeight::BOLD).text_color(lp.on_surface.hsla()).child(text);
        let el = if fx < 0.25 { el.left(px(left0)) } else if fx > 0.75 { el.right(px(THUMB_INSET_PX)) } else { el.left_0().right_0().row().justify_center() };
        let el = if fy < 0.25 { el.top(px(THUMB_INSET_PX * 2.0)) } else if fy > 0.75 { el.bottom(px(THUMB_INSET_PX)) } else { el.top(px(THUMB_H_PX / 2.0 - THUMB_CLOCK_PX)) };
        root = root.child(el);
    }
    if look.now_playing.is_some() {
        root = root.child(div().absolute().left(px(left0)).bottom(px(THUMB_INSET_PX)).w(px(THUMB_CARD.0)).h(px(THUMB_CARD.1)).rounded(px(RADIUS_6_PX)).bg(lp.surface_container.hsla()).p(px(SPACE_3_PX)).row().gap(px(SPACE_3_PX)).child(div().size(px(THUMB_CARD.1 - SPACE_3_PX * 2.0)).rounded(px(RADIUS_3_PX)).bg(accent)));
    }
    if look.calendar.is_some() {
        root = root.child(div().absolute().right(px(THUMB_INSET_PX)).top(px(THUMB_INSET_PX * 2.0)).size(px(THUMB_CALENDAR_PX)).rounded(px(RADIUS_6_PX)).bg(lp.surface_container.hsla()).p(px(SPACE_4_PX)).child(div().size(px(SPACE_6_PX)).rounded_full().bg(accent)));
    }
    root.into_any_element()
}

fn apply_look(look: &'static LookDef, cx: &mut gpui::App) {
    let cfg = mandara_ui::state::config(cx).read(cx).snapshot();
    if let Some(before) = looks::before_snapshot(&cfg, &chrono::Local::now().format("%Y-%m-%d %H:%M").to_string())
        && let Err(err) = mandara_config::profiles::save(&before)
    {
        tracing::warn!("looks: saving your setup failed: {err:#}");
        return;
    }
    let next = look.apply(&cfg, LookOptions { wallpaper_colors: cfg.looks.wallpaper_colors });
    update_config(cx, move |c| *c = next);
}

fn restore_look(cx: &mut gpui::App) {
    let Some(before) = mandara_config::profiles::find(looks::BEFORE_PROFILE) else { return;
    };
    let cfg = mandara_ui::state::config(cx).read(cx).snapshot();
    match looks::restore(&cfg, &before) {
        Ok(next) => update_config(cx, move |c| *c = next),
        Err(err) => tracing::warn!("looks: restore failed: {err:#}"),
    }
}

/// The Themes page's tabs: its colours and style, the components'
/// designs, the cursor, icon and sound theme galleries, and the boot menu
/// and splash (one page, its tabs; Studio keeps its pages).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ThemesTab {
    #[default]
    Colors,
    Components,
    Studio,
    Cursors,
    Icons,
    Boot,
    /// The sound themes plugin (`sounds_page.rs`).
    Sounds,
}

impl ThemesTab {
    pub const ALL: [ThemesTab; 5] = [ThemesTab::Colors, ThemesTab::Cursors, ThemesTab::Icons, ThemesTab::Boot, ThemesTab::Sounds];

    /// Whether the tab's plugin is on: a disabled plugin's tab isn't shown.
    fn available(self, cfg: &ShellConfig) -> bool {
        match self {
            ThemesTab::Cursors => cfg.cursors_enabled(),
            ThemesTab::Boot => cfg.plugins.opted_in(mandara_ui::plugins::boot_look::ID),
            ThemesTab::Sounds => cfg.sound_themes_enabled(),
            _ => true,
        }
    }

    /// Deep-link name (`mandara studio themes/components`).
    pub fn slug(self) -> &'static str {
        match self {
            ThemesTab::Colors => "colors",
            ThemesTab::Components => "components",
            ThemesTab::Studio => "studio",
            ThemesTab::Cursors => "cursors",
            ThemesTab::Icons => "icons",
            ThemesTab::Boot => "boot",
            ThemesTab::Sounds => "sounds",
        }
    }

    /// The tab a deep link names (its slug, or a name it is known by).
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|t| t.slug() == s).or(match s.as_str() {
            // The component designs and Studio's own design are Material
            // Expressive now: the old links land on Colors & style.
            "colours" | "looks" | "style" | "themes" | "components" | "component" | "designs" | "presets" | "controls" | "sliders" | "buttons" | "studio" => Some(ThemesTab::Colors),
            "cursor" | "cursor-themes" | "pointer" | "pointers" => Some(ThemesTab::Cursors),
            "icon" | "icon-themes" | "icon-theme" | "icon-sets" => Some(ThemesTab::Icons),
            "boot-look" | "boot-menu" | "bootloader" | "splash" | "plymouth" | "grub" | "limine" | "refind" => Some(ThemesTab::Boot),
            "sound" | "sound-themes" | "sound-theme" | "audio-theme" => Some(ThemesTab::Sounds),
            _ => None,
        })
    }

    pub fn title(self) -> &'static str {
        match self {
            ThemesTab::Colors => tk("Colors & style"),
            ThemesTab::Components => tk("Components"),
            ThemesTab::Studio => tk("Studio"),
            ThemesTab::Cursors => tk("Cursors"),
            ThemesTab::Icons => tk("Icons"),
            ThemesTab::Boot => tk("Boot"),
            ThemesTab::Sounds => tk("Sounds"),
        }
    }
}

impl super::page_tabs::PageTab for ThemesTab {
    fn slug(self) -> &'static str { ThemesTab::slug(self) }
    fn label(self) -> String { tr(self.title()) }
    fn icon(self) -> &'static str {
        match self {
            ThemesTab::Colors => "palette",
            ThemesTab::Components => "grid",
            ThemesTab::Studio => "window",
            ThemesTab::Cursors => "pointer",
            ThemesTab::Icons => "tiles",
            ThemesTab::Boot => "power",
            ThemesTab::Sounds => "volume-high",
        }
    }
}

impl StudioView {
    /// Opens Themes on `tab`, its content at the top.
    pub fn show_themes_tab(&mut self, tab: ThemesTab, cx: &mut Context<Self>) {
        // Choosing one of the page's own tabs (a deep link too) leaves a
        // plugin's tab.
        super::page_tabs::choose_plugin_tab("themes", None, cx);
        self.show(Section::Themes, cx);
        if self.themes_tab != tab {
            // The sound gallery's lists, fields and cover go with its tab.
            if self.themes_tab == ThemesTab::Sounds {
                cx.defer(super::sounds_page::release);
            }
            self.studio_looks.release();
            self.themes_tab = tab;
            self.app_templates = Default::default();
            // The other tab's previews go: nothing of them stays alive.
            self.components = Default::default();
            cx.defer(super::theme_galleries::release);
            if self.themes_tab != ThemesTab::Boot {
                cx.defer(super::boot_page::release);
            }
            self.content_scroll.set_offset(gpui::point(gpui::px(0.0), gpui::px(0.0)));
        }
        cx.notify();
    }

    /// The Themes page: its tabs, then the selected one ([`Self::themes_colors`]
    /// or the Components designs).
    pub(super) fn themes_page(&mut self, cfg: &ShellConfig, p: &MandaraPalette, window: &mut gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let shown: Vec<ThemesTab> = ThemesTab::ALL.into_iter().filter(|tab| tab.available(cfg)).collect();
        let tab = if shown.contains(&self.themes_tab) { self.themes_tab } else { ThemesTab::Colors };
        let tabs = super::page_tabs::bar("themes-tabs", &shown, tab, p, |view, tab, _, _, cx| view.show_themes_tab(tab, cx), window, cx);
        if let Some(body) = super::page_tabs::plugin_body("themes-tabs", super::grid::PageMetrics::of(window, cx).column_w, p, window, cx) {
            return div().row().flex_col().gap(px(SPACE_22_PX)).child(tabs).child(body).into_any_element();
        }
        let body = match tab {
            ThemesTab::Colors => self.themes_colors(cfg, p, cx),
            ThemesTab::Components => self.components_section(cfg, p, cx),
            ThemesTab::Studio => self.studio_looks_page(cfg, p, window.is_visible(), cx),
            ThemesTab::Cursors => self.cursor_section(cfg, p, window, cx),
            ThemesTab::Icons => self.icons_section(cfg, p, window, cx),
            ThemesTab::Boot => self.boot_tab(cfg, p, window, cx),
            ThemesTab::Sounds => self.sounds_tab(cfg, p, window, cx),
        };
        div().row().flex_col().gap(px(SPACE_22_PX)).child(tabs).child(body).into_any_element()
    }

    /// Themes → Colors & style: the live preview (with light / dark), the
    /// wallpaper's colors and schemes, looks, then tuning, style, icons and
    /// app themes. Rows the galleries already show (light / dark, the
    /// wallpaper scheme) stay out of the list but remain searchable.
    fn themes_colors(&mut self, cfg: &ShellConfig, p: &MandaraPalette, cx: &mut Context<Self>) -> AnyElement {
        let display = mandara_ui::fonts::fonts(cx).display.clone();
        let preview = self.theme_preview(cfg, p, cx);
        let wallpaper = self.wallpaper_schemes(cfg, p, cx);
        let looks = self.looks_gallery(cfg, p, display.clone(), cx);
        let tune_head = section_head(t("Fine-tune"), t("Schedule, tuning and style"), Vec::new(), display, p);
        // Cursor rows sit in the Cursor section, component designs in
        // theirs, app themes in their grid, icon rows on the Icons tab.
        let rows = self.rows(
            registry::in_section(Section::Themes).filter(|s| {
                !SHOWN_ABOVE.contains(&s.path) && s.group != CURSOR && s.group != APP_THEMES_GROUP && s.group != COMPONENTS && s.group != registry::studio_settings::GROUP && !registry::grain_settings::GROUPS.contains(&s.group) && s.group != ICON_SETTINGS_GROUP && !s.path.starts_with(DUX_SETTINGS_PREFIX)
            }),
            cfg,
            p,
            cx,
        );
        let tune = div().row().flex_col().gap(px(SPACE_14_PX)).child(tune_head).child(rows);
        div().row().flex_col().gap(px(PAGE_SECTION_GAP_PX)).child(preview).child(wallpaper).child(looks).child(tune).into_any_element()
    }

    /// Looks as a compact list (swatch, name in the look's face, its line,
    /// a hover preview of its mock), or with "Show previews" the large
    /// cards.
    fn looks_list(&self, cfg: &ShellConfig, p: &MandaraPalette, yours: &[UserLook], installed: &[String]) -> AnyElement {
        let active = cfg.looks.active.as_str();
        let keep = cfg.looks.keep_components;
        let face = |name: &str| Some(mandara_ui::fonts::display_family(installed, name));
        let own = yours.iter().enumerate().filter_map(|(i, mine)| {
            let parent = mine.parent()?;
            let view = user_view(mine, parent);
            let lp = user_palette(mine);
            let (tip_palette, apply) = (lp.clone(), mine.clone());
            let line = format!("{} · {}", t("Yours"), tf("From {look}", &[("look", &parent.name)]));
            Some(
                swatch_list::row(("look-row-yours", i), &lp, mine.name.clone().into(), face(parent.display_font), line, mine.id == active, p)
                    .tooltip(swatch_list::preview_tip(p, move || {
                    div().w(px(swatch_list::TIP_MOCK_W_PX)).child(thumbnail(&view, &tip_palette)).into_any_element()
                }))
                    .on_click(move |_: &ClickEvent, _, cx| super::looks_yours::apply(&apply, cx))
                    .into_any_element(),
            )
        });
        let rows = LOOKS.iter().enumerate().map(|(i, look)| {
            let lp = look_palette(i);
            let tip_palette = lp.clone();
            // Its line says which component designs it brings along.
            let line = if keep { blurb(look) } else { format!("{} · {}", components_line(look), blurb(look)) };
            swatch_list::row(("look-row", i), &lp, look.name.into(), face(look.display_font), line, look.id == active, p)
                .tooltip(swatch_list::preview_tip(p, move || {
                div().w(px(swatch_list::TIP_MOCK_W_PX)).child(thumbnail(look, &tip_palette)).into_any_element()
            }))
                .on_click(move |_: &ClickEvent, _, cx| apply_look(look, cx))
                .into_any_element()
        });
        let rows: Vec<AnyElement> = rows.chain(own).collect();
        super::grid::fit(self.page.column_w, swatch_list::SWATCH_GRID).balanced(rows.len()).render(rows)
    }

    fn looks_gallery(&mut self, cfg: &ShellConfig, p: &MandaraPalette, display: SharedString, cx: &mut Context<Self>) -> AnyElement {
        let previews = !self.ui.looks_compact;
        let toggle = swatch_list::previews_chip("looks-previews", previews, p)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.ui.looks_compact = !this.ui.looks_compact;
                crate::ui_state::save(&this.ui);
                cx.notify();
            }))
            .into_any_element();
        let yours = super::looks_yours::looks(cx).unwrap_or_else(|| Rc::from(Vec::new()));
        let installed = cx.text_system().all_font_names();
        let face = |name: &str| mandara_ui::fonts::display_family(&installed, name);
        if !previews {
            let list = self.looks_list(cfg, p, &yours, &installed);
            return self.looks_section(cfg, p, display, list, toggle, None, cx);
        }
        let active = cfg.looks.active.as_str();
        let mut tiles: Vec<(bool, AnyElement)> = Vec::with_capacity(LOOKS.len() + yours.len());
        for (i, look) in LOOKS.iter().enumerate() {
            let on = look.id == active;
            // Off screen, a card is its frame and words only: its palette,
            // mock and display face come when it scrolls in.
            let key = look.id;
            let lp = shown(key).then(|| look_palette(i));
            let dot = |c: mandara_theme::Color| div().size(px(LOOK_DOT_PX)).rounded_full().bg(c.hsla());
            // The name in the look's own display face, its palette and, when
            // applied, a badge.
            let title = div()
                .row()
                .items_center()
                .gap(px(SPACE_8_PX))
                .child(div().flex_1().min_w(px(0.0)).truncate().text_start().when(lp.is_some(), |el| el.font_family(face(look.display_font))).font_weight(FontWeight::SEMIBOLD).text_size(px(TEXT_15_PX)).child(look.name))
                .when(on, |el| el.child(badge(t("Active"), p.primary)))
                .when_some(lp.as_ref(), |el, lp| {
                    el.child(div().row().gap(px(SPACE_3_PX)).child(dot(lp.primary)).child(dot(lp.secondary)).child(dot(lp.tertiary)))
                })
                .child(Self::look_actions(look.id, false, p, cx));
            tiles.push((
                on,
                div()
                    .id(("look", i))
                    .flex_1()
                    .relative()
                    .rounded(px(SHAPE_XL_PX))
                    .p(px(SPACE_8_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_10_PX))
                    .cursor_pointer()
                    .bg(if on { p.primary_container.hsla() } else { p.surface_container_low.hsla() })
                    .hover(|s| s.bg(p.surface_container_high.hsla()))
                    .child(match &lp {
                        Some(lp) => thumbnail(look, lp),
                        None => placeholder(p),
                    })
                    .child(visibility_probe(key.to_string()))
                    .child(
                        div()
                            .px(px(SPACE_6_PX))
                            .pb(px(SPACE_6_PX))
                            .row()
                            .flex_col()
                            .gap(px(SPACE_4_PX))
                            .child(title)
                            .child(div().text_size(px(TEXT_11_5_PX)).line_height(px(LEADING_16_PX)).text_color(p.on_surface_variant.hsla()).child(mandara_ui::bidi::paragraph(blurb(look))))
                            // The component designs it brings (not while you keep yours).
                            .when(!cfg.looks.keep_components, |el| {
                                el.child(div().row().child(badge(components_line(look), p.secondary).gap(px(SPACE_4_PX)).child(icon("grid", ICON_11_PX, p.secondary))))
                            }),
                    )
                    .on_click(move |_: &ClickEvent, _, cx| apply_look(look, cx))
                    .into_any_element(),
            ));
        }
        for (i, mine) in yours.iter().enumerate() {
            let Some(parent) = mine.parent() else { continue;
            };
            let view = user_view(mine, parent);
            let look = &view;
            let on = mine.id == active;
            let key = format!("yours:{}", mine.id);
            let lp = shown(&key).then(|| user_palette(mine));
            let dot = |c: mandara_theme::Color| div().size(px(LOOK_DOT_PX)).rounded_full().bg(c.hsla());
            let title = div()
                .row()
                .items_center()
                .gap(px(SPACE_8_PX))
                .child(div().flex_1().min_w(px(0.0)).truncate().text_start().when(lp.is_some(), |el| el.font_family(face(look.display_font))).font_weight(FontWeight::SEMIBOLD).text_size(px(TEXT_15_PX)).child(mine.name.clone()))
                .when(on, |el| el.child(badge(t("Active"), p.primary)))
                .when_some(lp.as_ref(), |el, lp| {
                    el.child(div().row().gap(px(SPACE_3_PX)).child(dot(lp.primary)).child(dot(lp.secondary)).child(dot(lp.tertiary)))
                });
            // Its badges, then its actions, on a line of their own (the
            // name keeps the title line).
            let meta = div().row().items_center().gap(px(SPACE_8_PX)).child(div().flex_1().min_w(px(0.0)).child(super::looks_yours::yours_badges(mine, p))).child(Self::look_actions(&mine.id, true, p, cx));
            let rename = self.look_rename_row(&mine.id, p, cx);
            let apply = mine.clone();
            tiles.push((
                on,
                div()
                    .id(("look-yours", i))
                    .flex_1()
                    .relative()
                    .rounded(px(SHAPE_XL_PX))
                    .p(px(SPACE_8_PX))
                    .row()
                    .flex_col()
                    .gap(px(SPACE_10_PX))
                    .cursor_pointer()
                    .bg(if on { p.primary_container.hsla() } else { p.surface_container_low.hsla() })
                    .hover(|s| s.bg(p.surface_container_high.hsla()))
                    .child(match &lp {
                        Some(lp) => thumbnail(look, lp),
                        None => placeholder(p),
                    })
                    .child(visibility_probe(key))
                    .child(div().px(px(SPACE_6_PX)).pb(px(SPACE_6_PX)).row().flex_col().gap(px(SPACE_4_PX)).child(title).children(rename).child(meta))
                    .on_click(move |_: &ClickEvent, _, cx| super::looks_yours::apply(&apply, cx))
                    .into_any_element(),
            ));
        }
        let fit = super::grid::fit(self.page.column_w, LOOK_GRID).balanced(tiles.len());
        // The look in use leads, so capping never hides it and expanding
        // never moves it.
        if let Some(at) = tiles.iter().position(|(on, _)| *on) {
            let active = tiles.remove(at);
            tiles.insert(0, active);
        }
        // A few rows by default; the rest morphs open and shut like a fold
        // (measured, spring-clipped and revealed) instead of jumping.
        let all = tiles.len();
        let capped = (fit.cols * LOOK_ROWS).min(all);
        let snap = super::fold::touch(cx, "Themes/LooksGallery", self.ui.looks_expanded);
        let extras = (all > capped)
            .then(|| {
                let rest: Vec<AnyElement> = tiles.split_off(capped).into_iter().map(|(_, tile)| tile).collect();
                super::fold::wrap_body(&snap, fit.render(rest))
            })
            .flatten();
        let first: Vec<AnyElement> = tiles.into_iter().map(|(_, tile)| tile).collect();
        let more = (all > capped).then(|| {
            let (id, label, glyph) = if self.ui.looks_expanded { ("looks-fewer", t("Show fewer"), "chevron-up") } else { ("looks-more", t("Show more"), "chevron-down") };
            let expanded = self.ui.looks_expanded;
            chip(id, label, false, p)
                .child(icon(glyph, ICON_12_PX, p.primary))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.ui.looks_expanded = !expanded;
                    crate::ui_state::save(&this.ui);
                    cx.notify();
                }))
                .into_any_element()
        });
        let body = div().row().flex_col().gap(px(LOOK_GRID.gap)).child(fit.render(first)).children(extras).into_any_element();
        self.looks_section(cfg, p, display, body, toggle, more, cx)
    }

    /// The Looks heading (options, restore, the previews switch) over `body`.
    fn looks_section(&self, cfg: &ShellConfig, p: &MandaraPalette, display: SharedString, body: AnyElement, toggle: AnyElement, more: Option<AnyElement>, cx: &mut Context<Self>) -> AnyElement {
        let active = cfg.looks.active.as_str();
        let wallpaper_colors = cfg.looks.wallpaper_colors;
        let has_before = !active.is_empty() && mandara_config::profiles::find(looks::BEFORE_PROFILE).is_some();
        let mut options = vec![chip("looks-wallpaper-colors", t("Use my wallpaper's colors"), wallpaper_colors, p)
            .child(icon(if wallpaper_colors { "check" } else { "image" }, ICON_12_PX, if wallpaper_colors { p.on_primary } else { p.primary }))
            .on_click(move |_, _, cx| {
                update_config(cx, move |c| c.looks.wallpaper_colors = !wallpaper_colors)
            })
            .into_any_element()];
        if has_before {
            // A chip like its neighbours: one height for the whole row.
            options.push(chip("looks-restore", t("Restore my look"), false, p).child(icon("undo", ICON_12_PX, p.primary)).on_click(|_, _, cx| restore_look(cx)).into_any_element());
        }
        options.extend(Self::looks_yours_options(cfg, p, cx));
        options.push(toggle);
        options.extend(more);
        let head = section_head(t("Looks"), t("One click sets the bar, its own desktop widgets, colors, fonts and roundness together; your own widgets and bar items stay. Change anything and it is kept as a look of your own. Your setup is saved first, so you can always go back. Looks never change your wallpaper."), options, display, p);
        let note = Self::looks_note(p, cx);
        div().row().flex_col().gap(px(SPACE_14_PX)).child(head).children(note).child(body).into_any_element()
    }

    pub(super) fn desktop_cards_section(&self, cfg: &ShellConfig, p: &MandaraPalette, display: SharedString) -> AnyElement {
        let mut list = div().row().flex_col().gap(px(SPACE_10_PX));
        for (card_id, title, detail) in CARDS {
            let placed = cfg.desktop.widgets.items.iter().find(|w| dc::as_card(w).is_some_and(|c| c.card == card_id));
            let on = placed.is_some_and(|w| w.enabled);
            let anchor = placed.map(|w| w.place.anchor);
            let default_anchor = match card_id {
                CALENDAR => Anchor::TopRight,
                _ => Anchor::BottomLeft,
            };
            let toggle = chip(SharedString::from(format!("card-{card_id}")), if on { t("On") } else { t("Off") }, on, p).on_click(move |_, _, cx| {
                update_config(cx, move |c| {
                    dc::set_card(&mut c.desktop.widgets, card_id, (!on).then_some(anchor.unwrap_or(default_anchor)))
                });
            });
            let mut chips = div().row().flex_wrap().gap(px(SPACE_6_PX));
            if on {
                for (a, label) in CARD_ANCHORS.iter().copied() {
                    chips = chips.child(chip(SharedString::from(format!("card-{card_id}-{a:?}")), tr(label), anchor == Some(a), p).on_click(move |_, _, cx| {
                        update_config(cx, move |c| {
                                dc::set_card(&mut c.desktop.widgets, card_id, Some(a))
                            });
                    }));
                }
            }
            list = list.child(
                div()
                    .p(px(SPACE_12_PX))
                    .rounded(px(RADIUS_14_PX))
                    .bg(p.surface_container_high.with_alpha(ALPHA_50).hsla())
                    .row()
                    .flex_col()
                    .gap(px(SPACE_8_PX))
                    .child(div().row().items_center().gap(px(SPACE_10_PX)).child(div().flex_1().child(heading(tr(title), tr(detail), p))).child(toggle))
                    .when(on, |el| el.child(chips)),
            );
        }
        let side_note = (cfg.bar.position.is_vertical() || cfg.bar.position == BarPosition::Bottom).then(|| {
            div().text_size(px(TEXT_11_5_PX)).text_color(p.on_surface_variant.hsla()).child(t("Cards keep clear of the bar's edge automatically."))
        });
        super::launcher_page::page_section(
            section_head(t("Desktop cards"), t("Each one is its own small surface, created only while it shows."), vec![], display, p),
            [card(p).child(list).children(side_note).into_any_element()],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_looks_grid_keeps_three_compact_columns() {
        use crate::app::grid::{fit, PageMetrics};
        // A half-width window shows the three columns a full one has, so the
        // gallery does not double the size of every card.
        for window_w in [940.0, 1120.0] {
            let page = PageMetrics::for_width(window_w);
            let grid = fit(page.column_w, LOOK_GRID).balanced(LOOKS.len());
            assert_eq!(grid.cols, 3, "{window_w} px: {page:?}");
            assert!(grid.card_w <= LOOK_GRID.max_w, "{window_w} px: {grid:?}");
            assert!(grid.card_w >= LOOK_GRID.min_w, "{window_w} px: too narrow ({grid:?})");
        }
        // Wider windows add columns of the same size instead of growing three
        // cards across the whole page.
        for window_w in [1280.0, 1600.0] {
            let grid = fit(PageMetrics::for_width(window_w).column_w, LOOK_GRID).balanced(LOOKS.len());
            assert!(grid.cols > 3, "{window_w} px: {grid:?}");
            assert!(grid.card_w >= LOOK_GRID.min_w && grid.card_w <= LOOK_GRID.max_w, "{window_w} px: {grid:?}");
        }
        // A narrow window drops to two cards rather than slivers.
        let narrow = PageMetrics::for_width(560.0);
        let grid = fit(narrow.column_w, LOOK_GRID).balanced(LOOKS.len());
        assert_eq!(grid.cols, 2, "{narrow:?}");
        assert!(grid.card_w >= LOOK_GRID.min_w, "{grid:?}");
    }

    #[test]
    fn every_look_blurb_is_marked_for_translation() {
        for look in &LOOKS {
            assert_eq!(blurb(look), look.blurb, "{}: the marked text must match the look's", look.id);
        }
    }
}
