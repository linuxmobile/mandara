//! What plays, painted on the desktop as a player card. With no player
//! loaded the card keeps its shape around a placeholder track.

use chrono::{DateTime, Local};
use mandara_config::desktop_widgets::{MediaWidget, Tone};
use mandara_config::widget_kinds::{ranges, within};
use mandara_core::shape::Shape;

use super::actions::Action;
use super::layout::{Composition, Hit, HitFeedback, InkRole, Mark, MarkKind, Measure, WidgetShape, face, fit, reads_rtl, style};
use super::lingo::Lingo;
use super::MediaInfo;

/// Reference sizes and proportions.
const TITLE: f32 = 22.0;
const ARTIST: f32 = 16.0;
/// Air between the title and the artist line.
const TITLE_GAP: f32 = 3.0;
const GAP: f32 = 18.0;
const BUTTON: f32 = 40.0;
const BUTTON_GAP: f32 = 10.0;
/// The player card's corners: Material 3 Expressive's extra-large shape.
const CARD_RADIUS: f32 = 28.0;
/// The cover pane's width as a share of the card's height (the mockup's proportions).
const COVER_SHARE: f32 = 0.68;
/// Padding inside the player card's right pane.
const CARD_PAD: f32 = 24.0;
/// The titles' width in the right pane; the transport row is narrower.
const CARD_TEXT_W: f32 = 260.0;
/// The play/pause badge, larger than the side buttons' hit boxes.
const BADGE: f32 = 64.0;
/// The badge's shape: an arch (below), a doorway for the glyph.
const BADGE_SHAPE: WidgetShape = WidgetShape::M3e(gpui_m3::ShapeName::Arch);
/// The arch badge's glyph sits this far below centre (its body is there).
const BADGE_GLYPH_DY_FRAC: f32 = 0.05;
/// Glyph sizes: the plain side icons, the badge's glyph, the corner icon.
const SIDE_ICON: f32 = 26.0;
const BADGE_ICON: f32 = 30.0;
const EXT_ICON: f32 = 20.0;
/// Air kept between the fitted title and the corner icon.
const EXT_GAP: f32 = 12.0;
/// The no-art glyph as a share of the cover pane's width.
const FALLBACK_ICON_SHARE: f32 = 0.4;

/// The player card's transport, centred on `cx` at `y`: plain
/// previous/next glyphs and the play/pause glyph in an arch accent
/// badge. Hit boxes stay at least `BUTTON` px however small the glyphs
/// are, and the row runs left to right in every language, as on a device.
fn card_transport(cx: f32, y: f32, k: f32, playing: bool, ink: InkRole, marks: &mut Vec<Mark>, hits: &mut Vec<Hit>) {
    let (side, badge, gap) = (BUTTON * k, BADGE * k, BUTTON_GAP * k);
    let x = cx - (2.0 * side + badge + 2.0 * gap) / 2.0;
    let side_y = y + (badge - side) / 2.0;
    let glyph = SIDE_ICON * k;
    for (icon, verb, hx) in [("previous", "previous", x), ("next", "next", x + side + gap + badge + gap)] {
        marks.push(Mark::new(MarkKind::Icon { name: icon, x: hx + (side - glyph) / 2.0, y: side_y + (side - glyph) / 2.0, size: glyph }, ink).flat());
        hits.push(Hit { rect: (hx, side_y, side, side), action: Action::Media(verb.into()), feedback: HitFeedback::None });
    }
    let bx = x + side + gap;
    marks.push(Mark::new(MarkKind::Shaped { x: bx, y, w: badge, h: badge, shape: BADGE_SHAPE, width: 0.0 }, InkRole::Accent).flat());
    let big = BADGE_ICON * k;
    marks.push(Mark::new(MarkKind::Icon { name: if playing { "pause" } else { "play" }, x: bx + (badge - big) / 2.0, y: y + (badge - big) / 2.0 + badge * BADGE_GLYPH_DY_FRAC, size: big }, InkRole::OnAccent).flat());
    hits.push(Hit { rect: (bx, y, badge, badge), action: Action::Media("play-pause".into()), feedback: HitFeedback::None });
}

/// Title and artist lines from `(x, y)`, `w` wide, in `ink`; returns the height.
fn titles(m: &MediaInfo, w: &MediaWidget, x: f32, y: f32, width: f32, k: f32, ink: InkRole, marks: &mut Vec<Mark>, meas: &mut dyn Measure) -> f32 {
    let ts = style(w.look.font, TITLE * k, face::SEMIBOLD);
    let as_ = style(w.look.font, ARTIST * k, face::MEDIUM);
    let title = fit(&m.title, &ts, width, meas);
    let artist = fit(&m.artist, &as_, width, meas);
    let rtl = reads_rtl(&m.title).unwrap_or(false);
    let (tw, th) = meas.measure(&title, &ts);
    let (aw, ah) = meas.measure(&artist, &as_);
    marks.push(Mark::new(MarkKind::Text { text: title, style: ts, x: if rtl { x + width - tw } else { x }, y, w: tw, h: th }, ink));
    marks.push(Mark::new(MarkKind::Text { text: artist, style: as_, x: if reads_rtl(&m.artist).unwrap_or(rtl) { x + width - aw } else { x }, y: y + th + TITLE_GAP * k, w: aw, h: ah }, ink).dim(face::DIM));
    th + TITLE_GAP * k + ah
}

/// The player card at `now`. With no player loaded a placeholder track
/// takes the real one's place: the card keeps its size, its transport is
/// not drawn and nothing in it ticks, so an idle player widget costs no
/// repaints.
pub fn media(w: &MediaWidget, m: Option<&MediaInfo>, now: &DateTime<Local>, l: &Lingo, k: f32, meas: &mut dyn Measure) -> Composition {
    let idle = m.is_none();
    let placeholder;
    let m = match m {
        Some(m) => m,
        None => {
            placeholder = MediaInfo {
                title: l.word(mandara_i18n::tk("Nothing playing")),
                artist: l.word(mandara_i18n::tk("Play a track to see it here")),
                playing: false,
                position_ms: 0,
                at_ms: now.timestamp_millis(),
                rate: 1.0,
                length_ms: 0,
                live: false,
                art: None,
            };
            &placeholder
        }
    };
    let controls = w.controls && !idle;
    let s = within(w.size, ranges::MEDIA_SIZE_PX, ranges::MEDIA_SIZE_DEFAULT_PX) * k;
    let mut marks = Vec::new();
    let mut hits = Vec::new();
    let ink = if w.look.tone == Tone::Auto { InkRole::OnDark } else { InkRole::Fg };
    let pad = CARD_PAD * k;
    let badge = BADGE * k;
    let row_w = if controls { (2.0 * BUTTON + BADGE + 2.0 * BUTTON_GAP) * k } else { 0.0 };
    let content_w = (CARD_TEXT_W * k).max(row_w);
    let fit_w = content_w - (EXT_ICON + EXT_GAP) * k;
    let mut scratch = Vec::new();
    let titles_h = titles(m, w, 0.0, 0.0, fit_w, k, ink, &mut scratch, meas);
    let stack_h = 2.0 * pad + titles_h + if controls { GAP * k + badge } else { 0.0 };
    let card_h = s.max(stack_h);
    let cover_w = COVER_SHARE * card_h;
    let radius = CARD_RADIUS * k;
    let pane_w = 2.0 * pad + content_w;
    let card_w = cover_w + pane_w;
    let (pane_x, cover_x) = if l.rtl { (0.0, pane_w) } else { (cover_w, 0.0) };
    let seam = if l.rtl { pane_w } else { cover_w };
    marks.push(Mark::new(MarkKind::Rect { x: 0.0, y: 0.0, w: card_w, h: card_h, radius, width: 0.0 }, InkRole::Dark).flat());
    let cover_box_x = if l.rtl { seam - radius } else { 0.0 };
    match m.art.as_ref() {
        Some(p) => marks.push(Mark::new(MarkKind::Image { x: cover_box_x, y: 0.0, w: cover_w + radius, h: card_h, pic: p.clone(), shape: Shape::Rect { radius }, turn: 0.0 }, InkRole::Fg).flat()),
        None => {
            marks.push(Mark::new(MarkKind::Shaped { x: cover_box_x, y: 0.0, w: cover_w + radius, h: card_h, shape: WidgetShape::Core(Shape::Rect { radius }), width: 0.0 }, InkRole::Container).flat());
            let icon = cover_w * FALLBACK_ICON_SHARE;
            marks.push(Mark::new(MarkKind::Icon { name: "music", x: cover_x + (cover_w - icon) / 2.0, y: (card_h - icon) / 2.0, size: icon }, InkRole::OnContainer).flat());
        }
    }
    marks.push(Mark::new(MarkKind::Rect { x: pane_x, y: 0.0, w: pane_w, h: card_h, radius, width: 0.0 }, InkRole::Dark).flat());
    let filler_x = if l.rtl { seam - radius } else { seam };
    marks.push(Mark::new(MarkKind::Rect { x: filler_x, y: 0.0, w: radius, h: card_h, radius: 0.0, width: 0.0 }, InkRole::Dark).flat());
    titles(m, w, pane_x + pad, pad, fit_w, k, ink, &mut marks, meas);
    let ext = EXT_ICON * k;
    let ext_x = if l.rtl { pane_x + pad } else { pane_x + pane_w - pad - ext };
    marks.push(Mark::new(MarkKind::Icon { name: "external", x: ext_x, y: pad, size: ext }, ink).dim(face::DIM).flat());
    let hit = BUTTON * k;
    hits.push(Hit { rect: (ext_x + ext / 2.0 - hit / 2.0, pad + ext / 2.0 - hit / 2.0, hit, hit), action: Action::Panel(crate::plugins::media::ID.into()), feedback: HitFeedback::None });
    if controls {
        card_transport(pane_x + pane_w / 2.0, card_h - pad - badge, k, m.playing, ink, &mut marks, &mut hits);
    }
    if idle {
        for mark in &mut marks {
            mark.live = false;
        }
    }
    Composition::with_hits(marks, hits)
}

#[cfg(test)]
mod tests {
    use super::super::layout::tests::Fixed;
    use super::*;
    use chrono::TimeZone as _;
    use super::super::layout::Picture;

    fn pic() -> Picture {
        Picture { key: 3, pixmap: std::sync::Arc::new(tiny_skia::Pixmap::new(16, 16).unwrap()) }
    }

    #[test]
    fn placeholder_shows_without_a_player() {
        let now = Local.with_ymd_and_hms(2026, 3, 1, 14, 0, 0).unwrap();
        let l = Lingo::of(&Default::default(), false);
        let c = media(&MediaWidget::default(), None, &now, &l, 1.0, &mut Fixed);
        assert!(c.size.0 > 50.0 && c.size.1 > 50.0, "{:?}", c.size);
        assert!(!c.hits.iter().any(|h| matches!(h.action, Action::Media(_))), "no transport without a player");
        assert!(c.marks.iter().all(|mk| !mk.live), "the placeholder never ticks");
        assert!(c.marks.iter().any(|mk| matches!(&mk.kind, MarkKind::Text { text, .. } if text == "Nothing playing")), "the placeholder names itself");
    }

    #[test]
    fn the_player_card_is_a_seamed_cover_and_transport_card() {
        let now = Local.with_ymd_and_hms(2026, 3, 1, 14, 0, 0).unwrap();
        let l = Lingo::of(&Default::default(), false);
        let m = MediaInfo { title: "Corniche".into(), artist: "Demo".into(), playing: true, position_ms: 10_000, at_ms: now.timestamp_millis(), rate: 1.0, length_ms: 60_000, live: false, art: Some(pic()) };
        let card = |w: &MediaWidget, m: &MediaInfo| media(w, Some(m), &now, &l, 1.0, &mut Fixed);
        let w = MediaWidget::default();
        let c = card(&w, &m);
        let cover_w = COVER_SHARE * 220.0;
        assert!((c.size.1 - 220.0).abs() < 1e-3 && c.size.0 > c.size.1, "{:?}", c.size);
        assert!(c.marks.iter().any(|mk| matches!(&mk.kind, MarkKind::Image { x: 0.0, w, shape: Shape::Rect { radius }, .. } if (*w - (cover_w + CARD_RADIUS)).abs() < 1e-3 && (*radius - CARD_RADIUS).abs() < 1e-3)), "cover extends past the seam");
        assert!(c.marks.iter().any(|mk| mk.ink == InkRole::Dark && matches!(&mk.kind, MarkKind::Rect { x: 0.0, y: 0.0, width: 0.0, .. })));
        assert!(c.marks.iter().any(|mk| mk.ink == InkRole::Dark && matches!(&mk.kind, MarkKind::Rect { x, w, radius: 0.0, .. } if (*x - cover_w).abs() < 1e-3 && (*w - CARD_RADIUS).abs() < 1e-3)), "square filler at the seam");
        for text in ["Corniche", "Demo"] {
            assert!(c.marks.iter().any(|mk| mk.ink == InkRole::OnDark && matches!(&mk.kind, MarkKind::Text { text: t, x, w, .. } if t == text && *x >= cover_w && *x + *w <= c.size.0)), "{text}");
        }
        assert!(c.marks.iter().any(|mk| mk.ink == InkRole::Accent && matches!(&mk.kind, MarkKind::Shaped { w, h, shape: WidgetShape::M3e(gpui_m3::ShapeName::Arch), width: 0.0, .. } if (*w - BADGE).abs() < 1e-3 && (*h - BADGE).abs() < 1e-3)), "arch accent badge");
        let glyph = |c: &Composition| c.marks.iter().find_map(|mk| match &mk.kind { MarkKind::Icon { name, .. } if *name == "play" || *name == "pause" => Some(*name), _ => None });
        assert_eq!(glyph(&c), Some("pause"));
        let paused = MediaInfo { playing: false, ..m.clone() };
        assert_eq!(glyph(&card(&w, &paused)), Some("play"));
        for verb in ["previous", "play-pause", "next"] {
            assert!(c.hits.iter().any(|h| h.action == Action::Media(verb.into()) && h.rect.2 >= BUTTON - 1e-3 && h.rect.3 >= BUTTON - 1e-3), "{verb}");
        }
        assert!(c.marks.iter().all(|mk| !mk.live), "nothing moves per second");
        let (ex, ey) = c.marks.iter().find_map(|mk| match &mk.kind { MarkKind::Icon { name, x, y, size, .. } if *name == "external" => Some((x + size / 2.0, y + size / 2.0)), _ => None }).expect("external icon");
        assert_eq!(c.hit((ex, ey)), Some(&Action::Panel(crate::plugins::media::ID.into())));
        assert_eq!(c.hit((cover_w / 2.0, c.size.1 / 2.0)), None, "cover click does nothing");
        assert_eq!(c.hit((cover_w + 2.0, 2.0)), None, "pane click does nothing");
        let off = MediaWidget { controls: false, ..w.clone() };
        let c2 = card(&off, &m);
        assert!(!c2.hits.iter().any(|h| matches!(h.action, Action::Media(_))));
        assert!(!c2.marks.iter().any(|mk| matches!(&mk.kind, MarkKind::Icon { name, .. } if ["previous", "play", "pause", "next"].contains(name))));
        assert!(c2.marks.iter().any(|mk| matches!(&mk.kind, MarkKind::Text { text, .. } if text == "Corniche")));
        let noart = MediaInfo { art: None, ..m.clone() };
        let c3 = card(&w, &noart);
        assert!(!c3.marks.iter().any(|mk| matches!(mk.kind, MarkKind::Image { .. })));
        assert!(c3.marks.iter().any(|mk| mk.ink == InkRole::Container && matches!(mk.kind, MarkKind::Shaped { .. })));
        assert!(c3.marks.iter().any(|mk| mk.ink == InkRole::OnContainer && matches!(&mk.kind, MarkKind::Icon { name: "music", .. })));
        let tiny = MediaWidget { size: 80.0, ..w.clone() };
        let c4 = card(&tiny, &m);
        assert!(c4.size.1 > 80.0, "grows to fit: {:?}", c4.size);
        let image_w = c4.marks.iter().find_map(|mk| match &mk.kind { MarkKind::Image { w, .. } => Some(*w), _ => None }).expect("cover");
        assert!((image_w - (COVER_SHARE * c4.size.1 + CARD_RADIUS)).abs() < 1e-3, "cover follows the grown height");
        let big = MediaWidget { size: 600.0, ..w.clone() };
        assert!((card(&big, &m).size.1 - 600.0).abs() < 1e-3);
    }
}
