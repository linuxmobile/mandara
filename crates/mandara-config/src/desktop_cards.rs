//! Interactive desktop cards on small surfaces, as
//! [`crate::desktop_widgets`] items of kind `card`.
//!
//! Every piece is **off by default** (no item, nothing at all) and costs
//! nothing while off: each one owns its own small layer surface on the
//! Bottom layer, sized to the piece (never the whole output), created only
//! while it is visible and destroyed when it hides. Placement is the shared
//! [`Placement`] (anchor, offset as fractions of the display, displays,
//! scale, opacity).

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::desktop_widgets::{Anchor, CardWidget, DesktopWidget, Placement, WidgetKind};
use crate::surfaces::Span;

/// Bounds of every numeric option (logical px unless noted).
pub mod ranges {
    use super::Span;

    /// A plugin's desktop widget.
    pub const PLUGIN_CARD_WIDTH: Span = Span::new(120.0, 720.0, 4.0);
    pub const PLUGIN_CARD_HEIGHT: Span = Span::new(60.0, 640.0, 4.0);
}

pub mod defaults {
    /// Offset of a new card from its anchored corner (fraction of the
    /// display's width / height).
    pub const CARD_OFFSET: (f32, f32) = (0.03, 0.05);
    /// A plugin's desktop widget until the plugin or the user sizes it.
    pub const PLUGIN_CARD_WIDTH_PX: f32 = 320.0;
    pub const PLUGIN_CARD_HEIGHT_PX: f32 = 180.0;
}

/// The typed options of a card (defaults for missing / invalid keys).
pub fn options<T: DeserializeOwned + Default>(card: &CardWidget) -> T {
    let table: toml::Table = card.options.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    toml::Value::Table(table).try_into().unwrap_or_default()
}

/// Stores typed `opts` as a card's options.
pub fn set_options<T: Serialize>(card: &mut CardWidget, opts: &T) {
    if let Ok(toml::Value::Table(t)) = toml::Value::try_from(opts) {
        card.options = t.into_iter().collect();
    }
}

/// The card part of a widget, when it is one.
pub fn as_card(w: &DesktopWidget) -> Option<&CardWidget> {
    match &w.kind {
        WidgetKind::Card(c) => Some(c),
        _ => None,
    }
}

/// A new card widget (enabled) of `card` at `anchor`, offset inwards.
pub fn new_card(card: &str, anchor: Anchor) -> DesktopWidget {
    let (fx, fy) = anchor.fraction();
    let inward = |f: f32, d: f32| if f < 0.25 { d } else if f > 0.75 { -d } else { 0.0 };
    let (dx, dy) = defaults::CARD_OFFSET;
    let c = CardWidget { card: card.to_string(), ..Default::default() };
    DesktopWidget {
        id: String::new(),
        enabled: true,
        place: Placement { anchor, x: inward(fx, dx), y: inward(fy, dy), ..Placement::default() },
        kind: WidgetKind::Card(c),
    }
}

/// Top-left of a `size` card (logical px) on an `output`, kept fully on
/// screen; `rtl` mirrors the placement left ↔ right.
pub fn card_origin(place: &Placement, output: (f32, f32), size: (f32, f32), rtl: bool) -> (f32, f32) {
    let mut p = place.clone();
    if rtl {
        let i = Anchor::ALL.iter().position(|a| *a == p.anchor).unwrap_or(4);
        p.anchor = Anchor::ALL[(i / 3) * 3 + (2 - i % 3)];
        p.x = -p.x;
    }
    let (x, y) = p.origin(output, size);
    (x.clamp(0.0, (output.0 - size.0).max(0.0)), y.clamp(0.0, (output.1 - size.1).max(0.0)))
}

/// Enabled plugin card widgets of the shell's card host, in list order.
pub fn enabled_cards(widgets: &crate::desktop_widgets::DesktopWidgetsConfig) -> impl Iterator<Item = (&DesktopWidget, &CardWidget)> {
    widgets.items.iter().filter(|w| w.enabled).filter_map(|w| as_card(w).filter(|c| parse_plugin_card(&c.card).is_some()).map(|c| (w, c)))
}

/// Cards a third-party plugin provides are named `plugin:<plugin id>/<widget id>`.
pub const PLUGIN_CARD_PREFIX: &str = "plugin:";

/// The card name of plugin `plugin`'s desktop widget `widget`.
pub fn plugin_card(plugin: &str, widget: &str) -> String {
    format!("{PLUGIN_CARD_PREFIX}{plugin}/{widget}")
}

/// `(plugin id, widget id)` of a plugin's card.
pub fn parse_plugin_card(card: &str) -> Option<(&str, &str)> {
    card.strip_prefix(PLUGIN_CARD_PREFIX)?.split_once('/').filter(|(p, w)| !p.is_empty() && !w.is_empty())
}

/// The plugin that provides `card`: the third-party plugin named in a
/// plugin card.
pub fn card_plugin(card: &str) -> &str {
    parse_plugin_card(card).map_or("", |(p, _)| p)
}

/// A plugin card's options: its size (logical px at scale 1) and the text
/// choices the plugin is told about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginCardOptions {
    pub width: f32,
    pub height: f32,
    pub numerals: crate::desktop_widgets::Numerals,
    pub calendar: crate::desktop_widgets::Calendar,
    /// A language code; empty = the interface language.
    pub language: String,
}

impl Default for PluginCardOptions {
    fn default() -> Self {
        Self { width: defaults::PLUGIN_CARD_WIDTH_PX, height: defaults::PLUGIN_CARD_HEIGHT_PX, numerals: Default::default(), calendar: Default::default(), language: String::new() }
    }
}

impl PluginCardOptions {
    pub fn size(&self) -> (f32, f32) {
        (ranges::PLUGIN_CARD_WIDTH.clamp(self.width, defaults::PLUGIN_CARD_WIDTH_PX), ranges::PLUGIN_CARD_HEIGHT.clamp(self.height, defaults::PLUGIN_CARD_HEIGHT_PX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop_widgets::DesktopWidgetsConfig;

    #[test]
    fn nothing_by_default() {
        assert_eq!(enabled_cards(&DesktopWidgetsConfig::default()).count(), 0);
    }

    #[test]
    fn placement_anchors_mirrors_and_stays_on_screen() {
        let p = Placement { anchor: Anchor::BottomRight, x: -0.02, y: -0.05, ..Placement::default() };
        let (x, y) = card_origin(&p, (2000.0, 1000.0), (300.0, 200.0), false);
        assert!((x - 1660.0).abs() < 0.01 && (y - 750.0).abs() < 0.01, "{x} {y}");
        // Right-to-left: the bottom-right card moves to the bottom left.
        let (x, _) = card_origin(&p, (2000.0, 1000.0), (300.0, 200.0), true);
        assert!((x - 40.0).abs() < 0.01, "{x}");
        let off = Placement { anchor: Anchor::TopLeft, x: 0.9, y: 0.9, ..Placement::default() };
        assert_eq!(card_origin(&off, (800.0, 600.0), (300.0, 200.0), false), (500.0, 400.0));
    }
}
