//! Interactive desktop cards on small surfaces, as
//! [`crate::desktop_widgets`] items of kind `card`:
//!
//! ```toml
//! [[desktop.widgets.items]]
//! id = "card-1"
//! kind = "card"
//! card = "now-playing"
//! [desktop.widgets.items.options]
//! width = 360
//! lyric_lines = 3
//! [desktop.widgets.items.place]
//! anchor = "bottom-left"
//! x = 0.03
//! y = -0.05
//! ```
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

/// Card ids (`card = "…"`).
pub const NOW_PLAYING: &str = "now-playing";
pub const CALENDAR: &str = "calendar";
/// Every card the shell's card host draws.
pub const ALL: [&str; 2] = [NOW_PLAYING, CALENDAR];

/// Bounds of every numeric option (logical px unless noted).
pub mod ranges {
    use super::Span;

    pub const NOW_PLAYING_WIDTH: Span = Span::new(280.0, 520.0, 4.0);
    pub const CALENDAR_WIDTH: Span = Span::new(240.0, 420.0, 4.0);
    /// Lyric lines under the title (0 hides the lyrics).
    pub const LYRIC_LINES: Span = Span::new(0.0, 4.0, 1.0);
    /// Seconds a stopped / closed player's card lingers before it fades out.
    pub const CARD_GRACE_S: Span = Span::new(0.0, 60.0, 1.0);
    /// A plugin's desktop widget.
    pub const PLUGIN_CARD_WIDTH: Span = Span::new(120.0, 720.0, 4.0);
    pub const PLUGIN_CARD_HEIGHT: Span = Span::new(60.0, 640.0, 4.0);
}

/// Shipped defaults.
pub mod defaults {
    pub const NOW_PLAYING_WIDTH_PX: f32 = 360.0;
    pub const CALENDAR_WIDTH_PX: f32 = 300.0;
    pub const LYRIC_LINES: u32 = 3;
    pub const CARD_GRACE_S: u32 = 8;
    /// Offset of a new card from its anchored corner (fraction of the
    /// display's width / height).
    pub const CARD_OFFSET: (f32, f32) = (0.03, 0.05);
    /// A plugin's desktop widget until the plugin or the user sizes it.
    pub const PLUGIN_CARD_WIDTH_PX: f32 = 320.0;
    pub const PLUGIN_CARD_HEIGHT_PX: f32 = 180.0;
}

fn count(v: u32, span: Span, fallback: u32) -> u32 {
    span.clamp(v as f32, fallback as f32).round() as u32
}

/// `card = "now-playing"`: album art, title / artist, a wavy progress line,
/// transport buttons and optional lyric lines. Shown only while a player is
/// active; fades out `grace_s` after it stops.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NowPlayingOptions {
    pub width: f32,
    /// Lyric lines under the title, current line highlighted (0 = none).
    pub lyric_lines: u32,
    /// A gently waving progress line (off: a straight one).
    pub squiggle: bool,
    /// Seconds a stopped player's card stays before fading out.
    pub grace_s: u32,
}

impl Default for NowPlayingOptions {
    fn default() -> Self {
        Self { width: defaults::NOW_PLAYING_WIDTH_PX, lyric_lines: defaults::LYRIC_LINES, squiggle: true, grace_s: defaults::CARD_GRACE_S }
    }
}

impl NowPlayingOptions {
    pub fn width(&self) -> f32 {
        ranges::NOW_PLAYING_WIDTH.clamp(self.width, defaults::NOW_PLAYING_WIDTH_PX)
    }
    pub fn lyric_lines(&self) -> u32 {
        count(self.lyric_lines, ranges::LYRIC_LINES, defaults::LYRIC_LINES)
    }
    pub fn grace(&self) -> std::time::Duration {
        std::time::Duration::from_secs(count(self.grace_s, ranges::CARD_GRACE_S, defaults::CARD_GRACE_S) as u64)
    }
}

/// `card = "calendar"`: a month grid with today highlighted, month
/// navigation and an optional next-event line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarOptions {
    pub width: f32,
    /// The next calendar event under the grid (`[calendar]` sources).
    pub agenda: bool,
}

impl Default for CalendarOptions {
    fn default() -> Self {
        Self { width: defaults::CALENDAR_WIDTH_PX, agenda: true }
    }
}

impl CalendarOptions {
    pub fn width(&self) -> f32 {
        ranges::CALENDAR_WIDTH.clamp(self.width, defaults::CALENDAR_WIDTH_PX)
    }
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
    let mut c = CardWidget { card: card.to_string(), ..Default::default() };
    match card {
        NOW_PLAYING => set_options(&mut c, &NowPlayingOptions::default()),
        CALENDAR => set_options(&mut c, &CalendarOptions::default()),
        _ => {}
    }
    DesktopWidget {
        id: String::new(),
        enabled: true,
        place: Placement { anchor, x: inward(fx, dx), y: inward(fy, dy), ..Placement::default() },
        kind: WidgetKind::Card(c),
    }
}

/// Whether a strip anchored at `anchor` runs along the top edge (else the
/// bottom one).
pub fn strip_on_top(anchor: Anchor) -> bool {
    anchor.fraction().1 < 0.25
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

/// Enabled card widgets of the shell's card host, in list order: the
/// built-in cards and plugins' widgets ([`plugin_card`]).
pub fn enabled_cards(widgets: &crate::desktop_widgets::DesktopWidgetsConfig) -> impl Iterator<Item = (&DesktopWidget, &CardWidget)> {
    widgets.items.iter().filter(|w| w.enabled).filter_map(|w| as_card(w).filter(|c| ALL.contains(&c.card.as_str()) || parse_plugin_card(&c.card).is_some()).map(|c| (w, c)))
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

/// The plugin that provides `card`: a first-party one for the built-in
/// cards, the third-party plugin named in a plugin card.
pub fn card_plugin(card: &str) -> &str {
    use crate::desktop_widgets::plugin_ids;
    match card {
        NOW_PLAYING => plugin_ids::NOW_PLAYING,
        CALENDAR => plugin_ids::CALENDAR,
        other => parse_plugin_card(other).map_or("", |(p, _)| p),
    }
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

/// Turns the first `card` widget on (adding one at `anchor` if there is
/// none) or every `card` widget off.
pub fn set_card(widgets: &mut crate::desktop_widgets::DesktopWidgetsConfig, card: &str, on: Option<Anchor>) {
    let mut found = false;
    for w in widgets.items.iter_mut() {
        if as_card(w).is_some_and(|c| c.card == card) {
            w.enabled = on.is_some() && !found;
            if let Some(a) = on.filter(|_| !found) {
                w.place.anchor = a;
            }
            found = true;
        }
    }
    if let (false, Some(a)) = (found, on) {
        widgets.add(new_card(card, a));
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
    fn options_round_trip_and_clamp() {
        let mut w = new_card(NOW_PLAYING, Anchor::BottomLeft);
        let WidgetKind::Card(c) = &mut w.kind else { unreachable!() };
        let mut o: NowPlayingOptions = options(c);
        assert_eq!(o, NowPlayingOptions::default());
        o.width = 9999.0;
        o.lyric_lines = 40;
        set_options(c, &o);
        let back: NowPlayingOptions = options(c);
        assert_eq!(back.width(), ranges::NOW_PLAYING_WIDTH.max);
        assert_eq!(back.lyric_lines(), 4);
        // Junk options fall back to the defaults.
        c.options.insert("width".into(), toml::Value::String("wide".into()));
        assert_eq!(options::<NowPlayingOptions>(c), NowPlayingOptions::default());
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

    #[test]
    fn set_card_adds_once_and_toggles() {
        let mut w = DesktopWidgetsConfig::default();
        set_card(&mut w, CALENDAR, Some(Anchor::TopRight));
        set_card(&mut w, CALENDAR, Some(Anchor::TopLeft));
        assert_eq!(w.items.len(), 1);
        assert_eq!(w.items[0].place.anchor, Anchor::TopLeft);
        assert_eq!(enabled_cards(&w).count(), 1);
        set_card(&mut w, CALENDAR, None);
        assert_eq!(enabled_cards(&w).count(), 0);
    }
}
