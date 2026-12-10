//! Layout of the painted desktop widgets as lists of [`Mark`]s in physical
//! pixels, relative to the widget's own box. Pure functions over a
//! [`Measure`] (the live [`crate::lock::paint::TextPainter`], or a fixed
//! advance in tests), shared by the live wallpaper renderer, the offscreen
//! preview and Studio's thumbnails.
//!
//! Every size is a *reference* pixel at a 1080 px tall display (the
//! `REF_*` consts) multiplied by `k` (physical px per reference px). Marks
//! flagged `live` go to the widget's second plane, the only one redrawn
//! between minutes (seconds, a spinning record).

use std::f32::consts::{FRAC_PI_2, TAU};

use mandara_config::desktop_widgets::{ClockFace, ClockWidget, CountdownMeasure, CountdownWidget, FontRole, RingProgress};
use mandara_core::shape::Shape;

/// What a text mark is set in.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub role: FontRole,
    /// Physical px.
    pub size: f32,
    pub weight: u16,
    /// Letter spacing, em.
    pub tracking: f32,
}

/// Measures text: `(advance width, line height)` in physical px.
pub trait Measure {
    fn measure(&mut self, text: &str, style: &TextStyle) -> (f32, f32);
}

/// Which colour a mark takes (resolved by the painter).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum InkRole {
    Fg,
    Accent,
    /// Text on an accent-filled shape.
    OnAccent,
    /// The plate behind the widget.
    Plate,
    /// The outline around the plate's shape.
    Outline,
    /// The chrome (tape, a window's title bar details).
    Chrome,
    /// Print paper (a polaroid's border, a note's sheet).
    Paper,
    /// Ink on paper.
    OnPaper,
    /// The theme's text colour, on shapes filled with the plate's colour.
    OnPlate,
    /// A tonal container: the surface tinted toward the theme's primary
    /// (Material 3's primary container), for hero shapes such as a filled
    /// dial.
    Container,
    /// Text and marks on [`InkRole::Container`].
    OnContainer,
    /// The accent with its hue turned by this many degrees, at the
    /// accent's own lightness and chroma — a second saturated tone
    /// harmonised with the theme (a countdown's year tile).
    AccentAlt(u16),
    /// Text and marks on [`InkRole::AccentAlt`].
    OnAccentAlt(u16),
    /// A colour of its own (`0xRRGGBB`): palette swatches, tiles.
    Rgb(u32),
    /// A light pastel of the accent, its hue turned by this many degrees
    /// (sticky notes, tabs, tiles); ink on it is [`InkRole::OnPaper`].
    Pastel(u16),
}

#[derive(Clone, Debug, PartialEq)]
pub enum MarkKind {
    /// Top-left at `(x, y)`, measured `w × h`.
    Text { text: String, style: TextStyle, x: f32, y: f32, w: f32, h: f32 },
    /// A shaped line turned a quarter (vertical text's sideways runs):
    /// the turned box at `(x, y)`, `w` wide (the line's height) and `h`
    /// tall (its advance).
    SideText { text: String, style: TextStyle, x: f32, y: f32, w: f32, h: f32, clockwise: bool },
    /// A filled polygon.
    Poly { pts: Vec<(f32, f32)> },
    Line { a: (f32, f32), b: (f32, f32), width: f32 },
    /// A stroked arc, radians clockwise from 3 o'clock.
    Arc { c: (f32, f32), r: f32, width: f32, start: f32, sweep: f32 },
    Disc { c: (f32, f32), r: f32 },
    /// Filled when `width` is 0, else an outline.
    Rect { x: f32, y: f32, w: f32, h: f32, radius: f32, width: f32 },
    /// A horizontal sine line `waves` periods long.
    Wave { x: f32, y: f32, w: f32, amp: f32, waves: f32, width: f32 },
    /// A bundled icon.
    Icon { name: &'static str, x: f32, y: f32, size: f32 },
    /// A sparkline of `values` (0..=1, oldest first) filling the box.
    Graph { x: f32, y: f32, w: f32, h: f32, values: Vec<f32>, width: f32 },
    /// The plate behind a widget in `shape` (a rounded rectangle keeps its
    /// exact arcs), with a specular rim `rim` px wide (0 = none).
    Plate { x: f32, y: f32, w: f32, h: f32, radius: f32, rim: f32, shape: Shape },
    /// Any shared shape, filled when `width` is 0, else outlined.
    Shaped { x: f32, y: f32, w: f32, h: f32, shape: Shape, width: f32 },
    /// An open stroked line through `pts`.
    Polyline { pts: Vec<(f32, f32)>, width: f32 },
    /// A picture drawn into `w × h` (covering it), clipped to `shape` and
    /// turned `turn` degrees inside it (a spinning record's label).
    Image { x: f32, y: f32, w: f32, h: f32, pic: Picture, shape: Shape, turn: f32 },
    /// `mask`'s alpha filled with the ink, stretched over `w × h` (globes,
    /// procedural shading).
    Mask { x: f32, y: f32, w: f32, h: f32, mask: Picture },
    /// Text leaning by `slant` (run per rise, positive leans right): the
    /// measured box at `(x, y)`; the lean reaches `h × slant` beyond it.
    SlantText { text: String, style: TextStyle, x: f32, y: f32, w: f32, h: f32, slant: f32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub kind: MarkKind,
    pub ink: InkRole,
    pub opacity: f32,
    /// Drawn in the widget's live plane.
    pub live: bool,
    /// Casts the widget's directional shadow (small print doesn't: a hard
    /// shadow under it reads as doubled text).
    pub casts: bool,
}

impl Mark {
    pub fn new(kind: MarkKind, ink: InkRole) -> Self {
        Self { kind, ink, opacity: 1.0, live: false, casts: true }
    }

    /// Casts no directional shadow.
    pub fn flat(mut self) -> Self {
        self.casts = false;
        self
    }

    pub fn dim(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    pub fn live(mut self) -> Self {
        self.live = true;
        self
    }

    /// Axis-aligned bounds `(x0, y0, x1, y1)` including stroke widths.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        match &self.kind {
            MarkKind::Text { x, y, w, h, .. } | MarkKind::SideText { x, y, w, h, .. } => {
                (*x, *y, x + w, y + h)
            }
            MarkKind::SlantText { x, y, w, h, slant, .. } => (x + (h * slant).min(0.0), *y, x + w + (h * slant).max(0.0), y + h),
            MarkKind::Poly { pts } => pts.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
                    (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
                }),
            MarkKind::Line { a, b, width } => {
                let h = width / 2.0;
                (a.0.min(b.0) - h, a.1.min(b.1) - h, a.0.max(b.0) + h, a.1.max(b.1) + h)
            }
            MarkKind::Arc { c, r, width, .. } => {
                let e = r + width / 2.0;
                (c.0 - e, c.1 - e, c.0 + e, c.1 + e)
            }
            MarkKind::Disc { c, r } => (c.0 - r, c.1 - r, c.0 + r, c.1 + r),
            MarkKind::Rect { x, y, w, h, width, .. } => (x - width / 2.0, y - width / 2.0, x + w + width / 2.0, y + h + width / 2.0),
            MarkKind::Wave { x, y, w, amp, width, .. } => (*x, y - amp - width, x + w, y + amp + width),
            MarkKind::Icon { x, y, size, .. } => (*x, *y, x + size, y + size),
            MarkKind::Graph { x, y, w, h, width, .. } => (*x, y - width, x + w, y + h + width),
            MarkKind::Plate { x, y, w, h, .. } | MarkKind::Image { x, y, w, h, .. } | MarkKind::Mask { x, y, w, h, .. } => (*x, *y, x + w, y + h),
            MarkKind::Shaped { x, y, w, h, width, .. } => (x - width / 2.0, y - width / 2.0, x + w + width / 2.0, y + h + width / 2.0),
            MarkKind::Polyline { pts, width } => {
                let b = pts.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
                        (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
                    });
                (b.0 - width / 2.0, b.1 - width / 2.0, b.2 + width / 2.0, b.3 + width / 2.0)
            }
        }
    }

    pub fn shift(&mut self, dx: f32, dy: f32) {
        let mv = |p: &mut (f32, f32)| {
            p.0 += dx;
            p.1 += dy;
        };
        match &mut self.kind {
            MarkKind::Text { x, y, .. }
            | MarkKind::SideText { x, y, .. }
            | MarkKind::Rect { x, y, .. }
            | MarkKind::Wave { x, y, .. }
            | MarkKind::Icon { x, y, .. }
            | MarkKind::Graph { x, y, .. }
            | MarkKind::Plate { x, y, .. }
            | MarkKind::Shaped { x, y, .. }
            | MarkKind::SlantText { x, y, .. }
            | MarkKind::Mask { x, y, .. }
            | MarkKind::Image { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            MarkKind::Poly { pts } | MarkKind::Polyline { pts, .. } => pts.iter_mut().for_each(mv),
            MarkKind::Line { a, b, .. } => {
                mv(a);
                mv(b);
            }
            MarkKind::Arc { c, .. } | MarkKind::Disc { c, .. } => mv(c),
        }
    }
}

/// A laid-out widget: its marks, its box size (physical px) and the
/// places a click does something.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Composition {
    pub marks: Vec<Mark>,
    pub size: (f32, f32),
    pub hits: Vec<Hit>,
}

/// A clickable area of a widget (composition px) and what it does.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub rect: (f32, f32, f32, f32),
    pub action: super::actions::Action,
}

/// A decoded picture for [`MarkKind::Image`]; compared by `key` (the
/// source and the size it was decoded at), never by its pixels.
#[derive(Clone)]
pub struct Picture {
    pub key: u64,
    pub pixmap: std::sync::Arc<tiny_skia::Pixmap>,
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({:x})", self.key)
    }
}

impl Composition {
    /// Union of the bounds of the marks with `live == live`, if any.
    pub fn bounds(&self, live: bool) -> Option<(f32, f32, f32, f32)> {
        self.marks.iter().filter(|m| m.live == live).map(Mark::bounds).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
    }

    /// A composition of `marks`, moved to start at the origin.
    pub fn of(marks: Vec<Mark>) -> Self {
        let mut c = Self { marks, ..Self::default() };
        c.normalize();
        c
    }

    /// [`Self::of`] with clickable areas (in the marks' coordinates).
    pub fn with_hits(marks: Vec<Mark>, hits: Vec<Hit>) -> Self {
        let mut c = Self { marks, hits, ..Self::default() };
        c.normalize();
        c
    }

    /// Moves everything so the marks start at the origin and recomputes
    /// the size.
    pub fn normalize(&mut self) {
        let all = self.marks.iter().map(Mark::bounds).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)));
        let Some((x0, y0, x1, y1)) = all else {
            self.size = (0.0, 0.0);
            return;
        };
        for m in &mut self.marks {
            m.shift(-x0, -y0);
        }
        for h in &mut self.hits {
            h.rect.0 -= x0;
            h.rect.1 -= y0;
        }
        self.size = ((x1 - x0).max(0.0), (y1 - y0).max(0.0));
    }

    /// Moves every mark and hit by `(dx, dy)`.
    pub fn shift(&mut self, dx: f32, dy: f32) {
        for m in &mut self.marks {
            m.shift(dx, dy);
        }
        for h in &mut self.hits {
            h.rect.0 += dx;
            h.rect.1 += dy;
        }
    }

    /// The action under `(x, y)` (composition px), the last one drawn
    /// winning.
    pub fn hit(&self, (x, y): (f32, f32)) -> Option<&super::actions::Action> {
        self.hits.iter().rev().find(|h| {
                x >= h.rect.0 && y >= h.rect.1 && x < h.rect.0 + h.rect.2 && y < h.rect.1 + h.rect.3
            }).map(|h| &h.action)
    }
}

// ── Clock ────────────────────────────────────────────────────────────────

/// Every string a clock face may show, formatted once per tick (localized).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClockStrings {
    pub hours: String,
    pub minutes: String,
    pub seconds: String,
    /// `AM` / `PM` on 12-hour clocks.
    pub meridiem: Option<String>,
    /// `HH:MM`.
    pub time: String,
    pub weekday: String,
    pub weekday_short: String,
    pub day: String,
    pub month: String,
    /// `09/04` (day / month in the order of the language).
    pub numeric_date: String,
    /// `22 August`.
    pub day_month: String,
    /// `(icon, temperature)` when weather is on and known.
    pub weather: Option<(&'static str, String)>,
    /// Fraction of the hour / of the day gone.
    pub hour_fraction: f32,
    pub day_fraction: f32,
    /// How much of the hour (or the day, per `ring_progress`) has gone,
    /// as a percent (`62%`) in the clock's digits.
    pub percent: String,
    /// The clock's text reads right to left.
    pub rtl: bool,
    /// The time as numbers (the analog hands).
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// `12`, `3`, `6`, `9` in the clock's digits (the analog dial).
    pub hour_numbers: [String; 4],
    /// `12`, `1` … `11` in the clock's digits.
    pub all_hours: [String; 12],
    /// `AM` and `PM` in the clock's language.
    pub meridiem_pair: [String; 2],
    pub year: String,
    pub month_short: String,
    /// `08`.
    pub month_number: String,
    /// `Evening`.
    pub day_part: String,
    /// The moon's age, 0 (new) … ½ (full) … 1.
    pub moon_phase: f32,
    /// This week's days (short names) from the week's first day, and
    /// whether each is today.
    pub week: Vec<(String, bool)>,
}

/// What joins two parts of a line (`Sunday · 1 November`).
pub use self::face::SEPARATOR;

/// Reference sizes of the faces (px at a 1080 px tall display).
pub(super) mod face {
    pub const CLASSIC_DIGITS: f32 = 230.0;
    pub const CLASSIC_LINE: f32 = 0.8;
    pub const CLASSIC_SMALL: f32 = 46.0;
    pub const CLASSIC_GAP: f32 = 14.0;
    pub const CLASSIC_SMALL_DROP: f32 = 0.18;
    pub const HEADLINE_TIME: f32 = 104.0;
    pub const HEADLINE_SMALL: f32 = 36.0;
    pub const HEADLINE_GAP: f32 = 18.0;
    pub const RING_R: f32 = 140.0;
    pub const RING_W: f32 = 7.0;
    pub const RING_TRACK_ALPHA: f32 = 0.2;
    pub const RING_TIME: f32 = 70.0;
    pub const RING_DATE: f32 = 24.0;
    pub const RING_DATE_GAP: f32 = 26.0;
    pub const MIN_TIME: f32 = 168.0;
    pub const MIN_DATE: f32 = 24.0;
    /// The percent under the time, the same size as the date over it.
    pub const MIN_PERCENT: f32 = 24.0;
    /// Gap between the stack's lines, fraction of the time's size
    /// (negative: the big digits' line boxes carry leading the glyphs
    /// don't need, as on the classic face, so the pill stays wide
    /// and short instead of growing a tall oval).
    pub const MIN_GAP: f32 = -0.12;
    /// Letter spacing of the supporting date lines, em.
    pub const MIN_TRACKING: f32 = 0.06;
    pub const HEADLINE_TRACKING: f32 = 0.08;
    pub const DIM: f32 = 0.72;
    pub const SEPARATOR: &str = " · ";
    /// Weights.
    pub const HEAVY: u16 = 800;
    pub const BLACK: u16 = 900;
    pub const BOLD: u16 = 700;
    pub const SEMIBOLD: u16 = 600;
    pub const MEDIUM: u16 = 500;
    pub const REGULAR: u16 = 400;
    pub const LIGHT: u16 = 300;
}

/// One horizontal run of a line.
pub(super) struct Run {
    pub text: String,
    pub style: TextStyle,
    pub ink: InkRole,
    pub opacity: f32,
    pub live: bool,
    /// Gap after the run, physical px.
    pub gap: f32,
}

pub(super) fn run(text: impl Into<String>, style: TextStyle, ink: InkRole) -> Run {
    Run { text: text.into(), style, ink, opacity: 1.0, live: false, gap: 0.0 }
}

/// Lays out runs left to right (right to left when `rtl`) with their
/// baselines roughly aligned (bottoms of the line boxes), top at `y`.
/// Returns the marks and the line's `(width, height)`.
pub(super) fn line(runs: Vec<Run>, x: f32, y: f32, rtl: bool, m: &mut dyn Measure) -> (Vec<Mark>, (f32, f32)) {
    let sized: Vec<(Run, (f32, f32))> = runs.into_iter().filter(|r| !r.text.is_empty()).map(|r| {
        let s = m.measure(&r.text, &r.style);
        (r, s)
    }).collect();
    let height = sized.iter().map(|(_, s)| s.1).fold(0.0, f32::max);
    let width: f32 = sized.iter().enumerate().map(|(i, (r, s))| s.0 + if i + 1 < sized.len() { r.gap } else { 0.0 }).sum();
    let mut cx = if rtl { x + width } else { x };
    let mut out = Vec::new();
    let n = sized.len();
    for (i, (r, (w, h))) in sized.into_iter().enumerate() {
        let gap = if i + 1 < n { r.gap } else { 0.0 };
        let left = if rtl { cx - w } else { cx };
        let mut mark = Mark::new(MarkKind::Text { text: r.text, style: r.style, x: left, y: y + height - h, w, h }, r.ink).dim(r.opacity);
        mark.live = r.live;
        out.push(mark);
        cx = if rtl { left - gap } else { cx + w + gap };
    }
    (out, (width, height))
}

/// Stacks lines, each aligned by `align` (0 left, ½ centre, 1 right).
pub(super) fn stack(lines: Vec<(Vec<Mark>, (f32, f32))>, gap: f32, align: f32) -> Vec<Mark> {
    let width = lines.iter().map(|(_, s)| s.0).fold(0.0, f32::max);
    let mut y = 0.0;
    let mut out = Vec::new();
    for (mut marks, (w, h)) in lines {
        let dx = (width - w) * align;
        for m in &mut marks {
            m.shift(dx, y);
        }
        out.extend(marks);
        y += h + gap;
    }
    out
}

pub(super) fn style(role: FontRole, size: f32, weight: u16) -> TextStyle {
    TextStyle { role, size, weight, tracking: 0.0 }
}

pub(super) fn tracked(mut s: TextStyle, tracking: f32) -> TextStyle {
    s.tracking = tracking;
    s
}

/// `text` broken into lines no wider than `width` (at spaces; a word
/// longer than a line is cut), at most `max` lines, the last one ending in
/// `…` when text was left over.
pub fn wrap(text: &str, st: &TextStyle, width: f32, max: usize, m: &mut dyn Measure) -> Vec<String> {
    wrap_cut(text, st, width, max, m).0
}

/// [`wrap`], and whether text was left out (the last line was cut short
/// at a whole word with `…`).
pub fn wrap_cut(text: &str, st: &TextStyle, width: f32, max: usize, m: &mut dyn Measure) -> (Vec<String>, bool) {
    let mut lines: Vec<String> = Vec::new();
    for para in text.lines() {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            let next = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if m.measure(&next, st).0 <= width || cur.is_empty() && m.measure(word, st).0 <= width {
                cur = next;
                continue;
            }
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            cur = fit(word, st, width, m);
        }
        lines.push(cur);
        if lines.len() > max {
            break;
        }
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let cut = lines.len() > max;
    if cut {
        lines.truncate(max);
        if let Some(last) = lines.last_mut() {
            *last = ellipsize(last, st, width, m);
        }
    }
    (lines, cut)
}

const ELLIPSIS: char = '…';

/// Trailing characters a cut line drops before its ellipsis.
fn cut_trim(c: char) -> bool {
    c.is_whitespace() || matches!(c, ',' | ';' | ':' | '.' | '،' | '؛' | '-' | '–' | '—')
}

/// `line`, ending in `…` within `width`: after its last whole word that
/// leaves room (never inside a word); a single word too wide for that is
/// cut between graphemes ([`fit`]).
pub fn ellipsize(line: &str, st: &TextStyle, width: f32, m: &mut dyn Measure) -> String {
    let mut ends: Vec<usize> = line.char_indices().filter(|(_, c)| *c == ' ').map(|(i, _)| i).collect();
    ends.push(line.len());
    for end in ends.into_iter().rev() {
        let head = line[..end].trim_end_matches(cut_trim);
        if head.is_empty() {
            continue;
        }
        let cand = format!("{head}{ELLIPSIS}");
        if m.measure(&cand, st).0 <= width {
            return cand;
        }
    }
    let cut = fit(line, st, width, m);
    if cut.ends_with(ELLIPSIS) { cut } else { format!("{}{ELLIPSIS}", cut.trim_end_matches(cut_trim)) }
}

/// Whether `text` reads right to left: its first letter is Arabic,
/// Hebrew, Syriac or Thaana (user content in any interface language).
pub fn reads_rtl(text: &str) -> Option<bool> {
    text.chars().find(|c| c.is_alphabetic()).map(|c| matches!(u32::from(c), 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF))
}

/// `text` cut (with `…`) to fit `width`, between graphemes: a letter never
/// loses its marks.
pub fn fit(text: &str, st: &TextStyle, width: f32, m: &mut dyn Measure) -> String {
    use unicode_segmentation::UnicodeSegmentation as _;
    if m.measure(text, st).0 <= width {
        return text.to_string();
    }
    let ends: Vec<usize> = text.grapheme_indices(true).map(|(i, g)| i + g.len()).collect();
    let (mut lo, mut hi) = (0, ends.len());
    let head = |n: usize| if n == 0 { "" } else { &text[..ends[n - 1]] };
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cand = format!("{}{ELLIPSIS}", head(mid));
        if m.measure(&cand, st).0 <= width { lo = mid } else { hi = mid - 1 }
    }
    format!("{}{ELLIPSIS}", head(lo).trim_end())
}

/// Upper-cases Latin text (scripts without case are unchanged).
pub(super) fn caps(s: &str) -> String {
    s.to_uppercase()
}

/// Lays out a clock `face` (not the depth faces, which have their own
/// renderer) at `k` physical px per reference px, lines aligned by `align`.
pub fn clock(c: &ClockWidget, s: &ClockStrings, k: f32, align: f32, rtl: bool, m: &mut dyn Measure) -> Composition {
    use face::*;
    let role = c.look.font;
    let px = |v: f32| v * k;
    let mut marks = Vec::new();
    match c.face {
        ClockFace::Classic => {
            let digits = style(role, px(CLASSIC_DIGITS), HEAVY);
            let (mut h_marks, (hw, hh)) = line(vec![run(&s.hours, digits.clone(), InkRole::Fg)], 0.0, 0.0, false, m);
            let (mut m_marks, (mw, _)) = line(vec![run(&s.minutes, digits, InkRole::Fg)], 0.0, 0.0, false, m);
            let top = hh * CLASSIC_LINE;
            let block_w = hw.max(mw);
            for mark in &mut h_marks {
                mark.shift((block_w - hw) * align, 0.0);
            }
            for mark in &mut m_marks {
                mark.shift((block_w - mw) * align, top);
            }
            let small = style(role, px(CLASSIC_SMALL), SEMIBOLD);
            // Seconds (live) or the AM/PM marker beside the hours.
            let sup = if c.seconds { Some((s.seconds.clone(), true)) } else { s.meridiem.clone().map(|t| (t, false)) };
            marks.extend(h_marks);
            marks.extend(m_marks);
            if let Some((text, live)) = sup {
                let (w, h) = m.measure(&text, &small);
                // Seconds keep a fixed box (tabular digits): "00" wide.
                let w = if live { m.measure("00", &small).0.max(w) } else { w };
                let x = if rtl { -px(CLASSIC_GAP) - w } else { block_w + px(CLASSIC_GAP) };
                let mut mark = Mark::new(MarkKind::Text { text, style: small, x, y: hh * CLASSIC_SMALL_DROP, w, h }, InkRole::Accent);
                mark.live = live;
                marks.push(mark);
            }
        }
        ClockFace::Headline => {
            // M3E: the time is the hero (emphasized), the meridiem and date
            // are supporting labels, not the same size as the hero.
            let big = style(role, px(HEADLINE_TIME), BOLD);
            let small = tracked(style(role, px(HEADLINE_SMALL), MEDIUM), HEADLINE_TRACKING);
            let mut runs = vec![run(&s.time, big, InkRole::Fg)];
            if let Some(mer) = &s.meridiem {
                runs.push(Run { gap: px(HEADLINE_GAP) / 3.0, ..run(mer, small.clone(), InkRole::Accent) });
            }
            if !s.numeric_date.is_empty() {
                runs.push(run(SEPARATOR.trim(), small.clone(), InkRole::Accent));
                runs.push(Run { gap: px(HEADLINE_GAP), opacity: DIM, ..run(&s.numeric_date, small.clone(), InkRole::Fg) });
            }
            marks.extend(line(runs, 0.0, 0.0, rtl, m).0);
        }
        ClockFace::Ring => {
            let (r, w) = (px(RING_R), px(RING_W));
            marks.extend(ring_face(s, k, role, (r + w, r + w), r, w, c.ring_progress, m));
        }
        ClockFace::Minimal => {
            // Simple: the date over a huge time, the percent under it,
            // centred as one stack (the plate makes the pill). An
            // explicit alignment still moves the stack within its box.
            let align = if c.look.align == mandara_config::desktop_widgets::Align::Auto {
                0.5
            } else {
                align
            };
            let mut lines = Vec::new();
            if c.date {
                let ds = tracked(style(role, px(MIN_DATE), MEDIUM), MIN_TRACKING);
                let date = if s.day_month.is_empty() {
                    s.weekday_short.clone()
                } else {
                    format!("{}{SEPARATOR}{}", s.weekday_short, s.day_month)
                };
                lines.push(line(vec![Run { opacity: DIM, ..run(date, ds, InkRole::Fg) }], 0.0, 0.0, rtl, m));
            }
            lines.push(line(vec![run(&s.time, style(role, px(MIN_TIME), BOLD), InkRole::Fg)], 0.0, 0.0, rtl, m));
            if c.percent {
                let ps = tracked(style(role, px(MIN_PERCENT), SEMIBOLD), MIN_TRACKING);
                lines.push(line(vec![run(&s.percent, ps, InkRole::Accent)], 0.0, 0.0, rtl, m));
            }
            marks.extend(stack(lines, px(MIN_GAP * MIN_TIME), align));
        }
        ClockFace::Analog => marks.extend(super::faces::analog_face(c, s, k, role, align, m)),
        ClockFace::Shape => marks.extend(super::faces::shape_face(c, s, k, m)),
        ClockFace::DotMatrix => marks.extend(super::faces::matrix_face(c, s, k, align, true, m)),
        ClockFace::Pixel => marks.extend(super::faces::matrix_face(c, s, k, align, false, m)),
        ClockFace::Boxes => marks.extend(super::faces::boxes_face(c, s, k, m)),
        ClockFace::Hud => marks.extend(super::faces::hud_face(c, s, k, rtl, m)),
        ClockFace::Numerals => marks.extend(super::faces::numerals_face(c, s, k, m)),
        ClockFace::Orbit => marks.extend(super::faces::orbit_face(c, s, k, m)),
        ClockFace::Word | ClockFace::SplitFlap | ClockFace::Nixie | ClockFace::Binary => {
            marks.extend(super::clock_cards::clock(c, s, k, m))
        }
    }
    let mut comp = Composition { marks, ..Composition::default() };
    comp.normalize();
    comp
}

/// The ring face: track, progress arc, time inside, date below.
#[allow(clippy::too_many_arguments)]
pub fn ring_face(s: &ClockStrings, k: f32, role: FontRole, c: (f32, f32), r: f32, w: f32, progress: RingProgress, m: &mut dyn Measure) -> Vec<Mark> {
    use face::*;
    let px = |v: f32| v * k;
    let frac = match progress {
        RingProgress::Hour => s.hour_fraction,
        RingProgress::Day => s.day_fraction,
    }
    .clamp(0.0, 1.0);
    let mut marks = vec![Mark::new(MarkKind::Arc { c, r, width: w, start: -FRAC_PI_2, sweep: TAU }, InkRole::Fg).dim(RING_TRACK_ALPHA)];
    if frac > 0.0 {
        marks.push(Mark::new(MarkKind::Arc { c, r, width: w, start: -FRAC_PI_2, sweep: TAU * frac }, InkRole::Accent));
    }
    let ts = style(role, px(RING_TIME), SEMIBOLD);
    let (tw, th) = m.measure(&s.time, &ts);
    marks.push(Mark::new(MarkKind::Text { text: s.time.clone(), style: ts, x: c.0 - tw / 2.0, y: c.1 - th / 2.0, w: tw, h: th }, InkRole::Fg));
    let ds = style(role, px(RING_DATE), MEDIUM);
    let date = if s.day_month.is_empty() { s.weekday.clone() } else { format!("{}{SEPARATOR}{}", s.weekday, s.day_month) };
    let (dw, dh) = m.measure(&date, &ds);
    marks.push(Mark::new(MarkKind::Text { text: date, style: ds, x: c.0 - dw / 2.0, y: c.1 + r + w + px(RING_DATE_GAP), w: dw, h: dh }, InkRole::Fg).dim(DIM));
    marks
}

// ── Plate ────────────────────────────────────────────────────────────────

/// Puts `look`'s plate, outline, header and chrome around `comp` (see
/// [`super::frame`]).
pub fn with_plate(comp: Composition, look: &mandara_config::desktop_widgets::Look, k: f32, align: f32, m: &mut dyn Measure) -> Composition {
    super::frame::frame(comp, look, k, align, m)
}

// ── Weather ──────────────────────────────────────────────────────────────

/// Everything the weather widget writes, formatted for its language.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeatherStrings {
    /// Low and high for the forecast location’s current date, °C.
    pub today: Option<(f32, f32)>,
    pub icon: &'static str,
    pub temp: String,
    pub condition: String,
    /// `Alexandria`, empty when hidden.
    pub place: String,
    /// `Feels like 25° · Humidity 60% · 12 km/h`, empty when hidden.
    pub details: String,
    /// Today's range as written (`26° / 16°`, high first), empty when the
    /// forecast carries no range for its current date.
    pub range: String,
    /// Forecast days: weekday, icon, `27° / 18°`.
    pub days: Vec<(String, &'static str, String)>,
    pub rtl: bool,
}

mod weather {
    pub const ICON: f32 = 84.0;
    pub const TEMP: f32 = 96.0;
    pub const CONDITION: f32 = 24.0;
    /// Letter spacing of the tracked condition label, em.
    pub const CONDITION_TRACKING: f32 = 0.14;
    pub const SMALL: f32 = 17.0;
    pub const GAP: f32 = 18.0;
    /// Least room between the hero temperature and its icon.
    pub const HERO_GAP: f32 = 24.0;
    /// Air between the card's sections (hero to condition, details to footer).
    pub const SECTION_GAP: f32 = 16.0;
    /// Air either side of the divider rule.
    pub const RULE_GAP: f32 = 14.0;
    /// Footer text (place and range) and its pin.
    pub const FOOTER: f32 = 18.0;
    pub const FOOTER_ICON: f32 = 20.0;
    /// Pin to place, reference px.
    pub const FOOTER_GAP: f32 = 8.0;
    /// Least room between the place and the range at the footer's ends.
    pub const FOOTER_RANGE_GAP: f32 = 20.0;
    pub const DAYS_GAP: f32 = 22.0;
    pub const DAY_ICON: f32 = 30.0;
    pub const DAY_GAP: f32 = 26.0;
    pub const DAY_ROW_GAP: f32 = 6.0;
    pub const RULE_W: f32 = 1.0;
    pub const RULE_ALPHA: f32 = 0.25;
    pub const COMPACT_ICON: f32 = 40.0;
    pub const COMPACT_TEMP: f32 = 40.0;
    pub const COMPACT_TEXT: f32 = 22.0;
    /// Letter spacing of the forecast day labels, em.
    pub const DAY_TRACKING: f32 = 0.12;
}

/// The weather widget.
pub fn weather_widget(w: &mandara_config::desktop_widgets::WeatherWidget, s: &WeatherStrings, k: f32, align: f32, m: &mut dyn Measure) -> Composition {
    use mandara_config::desktop_widgets::WeatherLayout;
    use weather::*;
    let px = |v: f32| v * k;
    let role = w.look.font;
    let mut marks = Vec::new();
    match w.layout {
        WeatherLayout::Compact => {
            let icon = px(COMPACT_ICON);
            let ts = style(role, px(COMPACT_TEMP), face::SEMIBOLD);
            let (tw, th) = m.measure(&s.temp, &ts);
            let cs = style(role, px(COMPACT_TEXT), face::MEDIUM);
            let (cw, ch) = m.measure(&s.condition, &cs);
            let h = icon.max(th).max(ch);
            let gap = px(GAP) / 2.0;
            let items = [(icon, 0), (tw, 1), (cw, 2)];
            let total: f32 = items.iter().map(|(w, _)| w).sum::<f32>() + 2.0 * gap;
            let mut x = if s.rtl { total } else { 0.0 };
            for (iw, kind) in items {
                let left = if s.rtl { x - iw } else { x };
                match kind {
                    0 => marks.push(Mark::new(MarkKind::Icon { name: s.icon, x: left, y: (h - icon) / 2.0, size: icon }, InkRole::Accent)),
                    1 => marks.push(Mark::new(MarkKind::Text { text: s.temp.clone(), style: ts.clone(), x: left, y: (h - th) / 2.0, w: tw, h: th }, InkRole::Fg)),
                    _ => marks.push(Mark::new(MarkKind::Text { text: s.condition.clone(), style: cs.clone(), x: left, y: (h - ch) / 2.0, w: cw, h: ch }, InkRole::Fg).dim(face::DIM)),
                }
                x = if s.rtl { left - gap } else { x + iw + gap };
            }
        }
        // Drawn from the whole forecast by `super::weather_more`.
        WeatherLayout::Sentence | WeatherLayout::Disc | WeatherLayout::Hourly | WeatherLayout::Ribbon | WeatherLayout::Thermometer | WeatherLayout::HumidityRose => {}
        WeatherLayout::Hero => {
            // The Material 3 Expressive card: the temperature and its icon
            // spread across the hero row, the condition tracked under them,
            // a rule, the measured details, and the place and today's
            // range at the footer's two ends. Missing parts (no place, no
            // details, no range) simply leave their line out. The plate
            // behind it (the preset's, or the user's own shape) is drawn
            // by `with_plate`.
            let icon = px(ICON);
            let ts = style(role, px(TEMP), face::BOLD);
            let (tw, th) = if s.temp.is_empty() { (0.0, 0.0) } else { m.measure(&s.temp, &ts) };
            let cs = tracked(style(role, px(CONDITION), face::BOLD), CONDITION_TRACKING);
            let cond = caps(&s.condition);
            let (cw, ch) = if cond.is_empty() { (0.0, 0.0) } else { m.measure(&cond, &cs) };
            let ds = style(role, px(SMALL), face::REGULAR);
            let (dw, dh) = if s.details.is_empty() { (0.0, 0.0) } else { m.measure(&s.details, &ds) };
            let fs = style(role, px(FOOTER), face::MEDIUM);
            let (pw, ph) = if s.place.is_empty() { (0.0, 0.0) } else { m.measure(&s.place, &fs) };
            let rs = style(role, px(FOOTER), face::BOLD);
            let (rw, rh) = if s.range.is_empty() { (0.0, 0.0) } else { m.measure(&s.range, &rs) };
            let pin = px(FOOTER_ICON);
            let place_w = if s.place.is_empty() { 0.0 } else { pin + px(FOOTER_GAP) + pw };
            let has_range = !s.range.is_empty();
            let footer_w = place_w + if !s.place.is_empty() && has_range { px(FOOTER_RANGE_GAP) } else { 0.0 } + rw;
            let footer_h = if s.place.is_empty() && !has_range { 0.0 } else { ph.max(rh).max(pin) };
            // The days ahead, when asked for, as columns under the card.
            let mut cols = Vec::new();
            for (day, ic, range) in &s.days {
                let ks = tracked(style(role, px(SMALL), face::SEMIBOLD), DAY_TRACKING);
                let d = caps(day);
                let (kw, kh) = m.measure(&d, &ks);
                let (vw, vh) = m.measure(range, &ds);
                let col_w = kw.max(vw).max(px(DAY_ICON));
                let mut col = vec![Mark::new(MarkKind::Text { text: d, style: ks, x: (col_w - kw) / 2.0, y: 0.0, w: kw, h: kh }, InkRole::Fg).dim(face::DIM)];
                let iy = kh + px(DAY_ROW_GAP);
                col.push(Mark::new(MarkKind::Icon { name: ic, x: (col_w - px(DAY_ICON)) / 2.0, y: iy, size: px(DAY_ICON) }, InkRole::Accent));
                col.push(Mark::new(MarkKind::Text { text: range.clone(), style: ds.clone(), x: (col_w - vw) / 2.0, y: iy + px(DAY_ICON) + px(DAY_ROW_GAP), w: vw, h: vh }, InkRole::Fg));
                cols.push((col, col_w));
            }
            let days_w = if cols.is_empty() { 0.0 } else { cols.iter().map(|(_, w)| *w).sum::<f32>() + px(DAY_GAP) * (cols.len() as f32 - 1.0) };
            let hero_w = tw + px(HERO_GAP) + icon;
            let width = [hero_w, cw, dw, footer_w, days_w].into_iter().fold(0.0, f32::max);
            // The reading-start edge of a `w`-wide row at the full width.
            let start = |w: f32| if s.rtl { width - w } else { 0.0 };
            let mut y = 0.0;
            // Hero row: the temperature at the start, its icon at the end
            // (the row mirrors in right-to-left text).
            let hero_h = th.max(icon);
            if !s.temp.is_empty() {
                marks.push(Mark::new(MarkKind::Text { text: s.temp.clone(), style: ts, x: start(tw), y: (hero_h - th) / 2.0, w: tw, h: th }, InkRole::Fg));
            }
            marks.push(Mark::new(MarkKind::Icon { name: s.icon, x: if s.rtl { 0.0 } else { width - icon }, y: (hero_h - icon) / 2.0, size: icon }, InkRole::Accent));
            y += hero_h;
            if !cond.is_empty() {
                y += px(SECTION_GAP);
                marks.push(Mark::new(MarkKind::Text { text: cond, style: cs, x: start(cw), y, w: cw, h: ch }, InkRole::Accent));
                y += ch;
            }
            let has_details = !s.details.is_empty();
            let has_footer = footer_h > 0.0;
            if has_details || has_footer {
                y += px(RULE_GAP);
                marks.push(Mark::new(MarkKind::Line { a: (0.0, y), b: (width, y), width: px(RULE_W) }, InkRole::Fg).dim(RULE_ALPHA));
                y += px(RULE_GAP);
                if has_details {
                    marks.push(Mark::new(MarkKind::Text { text: s.details.clone(), style: ds, x: start(dw), y, w: dw, h: dh }, InkRole::Fg).dim(face::DIM));
                    y += dh;
                }
                if has_footer {
                    if has_details {
                        y += px(SECTION_GAP);
                    }
                    if !s.place.is_empty() {
                        let pin_x = if s.rtl { width - pin } else { 0.0 };
                        let text_x = if s.rtl { width - pin - px(FOOTER_GAP) - pw } else { pin + px(FOOTER_GAP) };
                        marks.push(Mark::new(MarkKind::Icon { name: "map-pin", x: pin_x, y: y + (footer_h - pin) / 2.0, size: pin }, InkRole::Accent));
                        marks.push(Mark::new(MarkKind::Text { text: s.place.clone(), style: fs, x: text_x, y: y + (footer_h - ph) / 2.0, w: pw, h: ph }, InkRole::Fg));
                    }
                    if has_range {
                        marks.push(Mark::new(MarkKind::Text { text: s.range.clone(), style: rs, x: if s.rtl { 0.0 } else { width - rw }, y: y + (footer_h - rh) / 2.0, w: rw, h: rh }, InkRole::Fg));
                    }
                    y += footer_h;
                }
            }
            if !cols.is_empty() {
                y += px(DAYS_GAP);
                if has_footer {
                    marks.push(Mark::new(MarkKind::Line { a: (0.0, y - px(DAYS_GAP) / 2.0), b: (width, y - px(DAYS_GAP) / 2.0), width: px(RULE_W) }, InkRole::Fg).dim(RULE_ALPHA));
                }
                let mut x = (width - days_w).max(0.0) * align;
                if s.rtl {
                    cols.reverse();
                }
                for (col, col_w) in cols {
                    for mut mk in col {
                        mk.shift(x, y);
                        marks.push(mk);
                    }
                    x += col_w + px(DAY_GAP);
                }
            }
        }
    }
    let mut comp = Composition { marks, ..Composition::default() };
    comp.normalize();
    comp
}

// ── World clock ──────────────────────────────────────────────────────────

/// One city of the world clock.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CityLine {
    pub name: String,
    pub time: String,
    /// `+2 h · Tomorrow`, empty when hidden or the same.
    pub note: String,
    /// Night there.
    pub night: bool,
}

mod world {
    /// The card's title.
    pub const TITLE: f32 = 20.0;
    /// A city name in a row.
    pub const CITY: f32 = 19.0;
    /// A city's time.
    pub const TIME: f32 = 23.0;
    /// The offset note under a city.
    pub const NOTE: f32 = 13.0;
    /// A row-mode city's name, over its time.
    pub const LABEL: f32 = 15.0;
    /// Air between the card's edge and everything inside it.
    pub const PAD: f32 = 20.0;
    /// The card's corners: Material 3 Expressive's large shape.
    pub const RADIUS: f32 = 28.0;
    /// The header's round add button.
    pub const BUTTON: f32 = 36.0;
    /// The button's plus glyph.
    pub const BUTTON_ICON: f32 = 18.0;
    pub const HEADER_GAP: f32 = 16.0;
    pub const TITLE_BUTTON_GAP: f32 = 16.0;
    /// Least air between a city and its time.
    pub const NAME_TIME_GAP: f32 = 32.0;
    pub const ROW_GAP: f32 = 12.0;
    pub const COL_GAP: f32 = 32.0;
    pub const NOTE_GAP: f32 = 2.0;
    pub const TRACKING: f32 = 0.08;
}

/// Measured sizes of one city in the card (physical px; a note's width
/// and height are 0 when it has none).
struct Measured {
    name_w: f32,
    name_h: f32,
    time_w: f32,
    time_h: f32,
    note_w: f32,
    note_h: f32,
}

impl Measured {
    /// The height of the name over its note.
    fn block_h(&self, k: f32) -> f32 {
        self.name_h + if self.note_h > 0.0 { self.note_h + world::NOTE_GAP * k } else { 0.0 }
    }
}

/// The world clock: a tonal card holding a header — its title at the start
/// and a round add button at the end — over one row per city (the column),
/// the city at the start and its time at the end, or one column per city
/// under the header (the row). Divider-less, grouped by spacing. At most
/// [`mandara_config::desktop_widgets::WorldClockWidget::max_cities`]
/// cities show, in list order. The card is filled with the plate colour
/// and written in the ink on it, so it reads in light and dark alike
/// whatever the wallpaper behind it is. The button opens this widget's
/// Studio settings, where its cities are edited: the same place an empty
/// widget's setup button goes. With no id (a gallery picture) it does
/// nothing.
pub fn world_clock(w: &mandara_config::desktop_widgets::WorldClockWidget, id: &str, title: &str, cities: &[CityLine], k: f32, rtl: bool, m: &mut dyn Measure) -> Composition {
    use world::*;
    let px = |v: f32| v * k;
    let role = w.look.font;
    let shown: Vec<&CityLine> = cities.iter().take(w.max_cities()).collect();
    let title_style = style(role, px(TITLE), face::SEMIBOLD);
    let city_style = style(role, px(CITY), face::MEDIUM);
    let time_style = style(role, px(TIME), face::SEMIBOLD);
    let note_style = style(role, px(NOTE), face::MEDIUM);
    let label_style = tracked(style(role, px(LABEL), face::SEMIBOLD), TRACKING);
    let (title_w, title_h) = m.measure(title, &title_style);
    let header_h = title_h.max(px(BUTTON));
    let header_w = title_w + px(TITLE_BUTTON_GAP) + px(BUTTON);
    // Measure every city first: the card is as wide as its widest row (or
    // the sum of its columns), and at least as wide as its header.
    let measured: Vec<Measured> = shown
        .iter()
        .map(|c| {
            let (name_w, name_h) = if w.horizontal { m.measure(&caps(&c.name), &label_style) } else { m.measure(&c.name, &city_style) };
            let (time_w, time_h) = m.measure(&c.time, &time_style);
            let (note_w, note_h) = if c.note.is_empty() { (0.0, 0.0) } else { m.measure(&c.note, &note_style) };
            Measured { name_w, name_h, time_w, time_h, note_w, note_h }
        })
        .collect();
    let (body_w, body_h) = if w.horizontal {
        let width: f32 = measured.iter().map(|r| r.name_w.max(r.time_w).max(r.note_w)).sum();
        let gaps = px(COL_GAP) * measured.len().saturating_sub(1) as f32;
        let height = measured.iter().map(|r| r.name_h + px(NOTE_GAP) + r.time_h + if r.note_h > 0.0 { px(NOTE_GAP) + r.note_h } else { 0.0 }).fold(0.0, f32::max);
        (width + gaps, height)
    } else {
        let width = measured.iter().map(|r| r.name_w.max(r.note_w) + px(NAME_TIME_GAP) + r.time_w).fold(0.0, f32::max);
        let height: f32 = measured.iter().map(|r| r.time_h.max(r.block_h(k))).sum::<f32>() + px(ROW_GAP) * measured.len().saturating_sub(1) as f32;
        (width, height)
    };
    let pad = px(PAD);
    let content_w = header_w.max(body_w);
    let card_w = 2.0 * pad + content_w;
    let card_h = 2.0 * pad + header_h + if shown.is_empty() { 0.0 } else { px(HEADER_GAP) + body_h };
    let right = pad + content_w;
    let start_x = |width: f32| if rtl { right - width } else { pad };
    let end_x = |width: f32| if rtl { pad } else { right - width };
    let mut marks = vec![Mark::new(MarkKind::Rect { x: 0.0, y: 0.0, w: card_w, h: card_h, radius: px(RADIUS), width: 0.0 }, InkRole::Plate).flat()];
    // The header: the title at the start, the add button at the end.
    let button = px(BUTTON);
    let button_x = end_x(button);
    let button_y = pad + (header_h - button) / 2.0;
    marks.push(Mark::new(MarkKind::Text { text: title.to_string(), style: title_style, x: start_x(title_w), y: pad + (header_h - title_h) / 2.0, w: title_w, h: title_h }, InkRole::OnPlate));
    marks.push(Mark::new(MarkKind::Disc { c: (button_x + button / 2.0, button_y + button / 2.0), r: button / 2.0 }, InkRole::Accent).flat());
    let icon = px(BUTTON_ICON);
    marks.push(Mark::new(MarkKind::Icon { name: "plus", x: button_x + (button - icon) / 2.0, y: button_y + (button - icon) / 2.0, size: icon }, InkRole::OnAccent).flat());
    let mut hits = Vec::new();
    if !id.is_empty() {
        hits.push(Hit { rect: (button_x, button_y, button, button), action: super::actions::Action::Studio(format!("desktop/widgets/{id}")) });
    }
    // The cities, under the header.
    let mut y = pad + header_h + px(HEADER_GAP);
    if w.horizontal {
        // Columns in reading order (the first city at the start).
        let mut columns: Vec<(usize, &CityLine, &Measured)> = shown
            .iter()
            .zip(&measured)
            .enumerate()
            .map(|(i, (c, r))| (if rtl { shown.len() - 1 - i } else { i }, *c, r))
            .collect();
        columns.sort_by_key(|(slot, _, _)| *slot);
        let mut x = pad;
        for (_, c, r) in columns {
            let col_w = r.name_w.max(r.time_w).max(r.note_w);
            let name = caps(&c.name);
            marks.push(Mark::new(MarkKind::Text { text: name, style: label_style.clone(), x: x + (col_w - r.name_w) / 2.0, y, w: r.name_w, h: r.name_h }, InkRole::OnPlate).dim(face::DIM));
            marks.push(Mark::new(MarkKind::Text { text: c.time.clone(), style: time_style.clone(), x: x + (col_w - r.time_w) / 2.0, y: y + r.name_h + px(NOTE_GAP), w: r.time_w, h: r.time_h }, InkRole::OnPlate).dim(if c.night { face::DIM } else { 1.0 }));
            if r.note_h > 0.0 {
                marks.push(Mark::new(MarkKind::Text { text: c.note.clone(), style: note_style.clone(), x: x + (col_w - r.note_w) / 2.0, y: y + r.name_h + r.time_h + 2.0 * px(NOTE_GAP), w: r.note_w, h: r.note_h }, InkRole::OnPlate).dim(face::DIM));
            }
            x += col_w + px(COL_GAP);
        }
    } else {
        for (c, r) in shown.iter().zip(&measured) {
            let row_h = r.time_h.max(r.block_h(k));
            let block_h = r.block_h(k);
            let name_y = y + (row_h - block_h) / 2.0;
            marks.push(Mark::new(MarkKind::Text { text: c.name.clone(), style: city_style.clone(), x: start_x(r.name_w), y: name_y, w: r.name_w, h: r.name_h }, InkRole::OnPlate));
            if r.note_h > 0.0 {
                marks.push(Mark::new(MarkKind::Text { text: c.note.clone(), style: note_style.clone(), x: start_x(r.note_w), y: name_y + r.name_h + px(NOTE_GAP), w: r.note_w, h: r.note_h }, InkRole::OnPlate).dim(face::DIM));
            }
            marks.push(Mark::new(MarkKind::Text { text: c.time.clone(), style: time_style.clone(), x: end_x(r.time_w), y: y + (row_h - r.time_h) / 2.0, w: r.time_w, h: r.time_h }, InkRole::OnPlate).dim(if c.night { face::DIM } else { 1.0 }));
            y += row_h + px(ROW_GAP);
        }
    }
    Composition::with_hits(marks, hits)
}

// ── Countdown ────────────────────────────────────────────────────────────

/// One countdown tile's texts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CountdownTileStrings {
    pub measure: CountdownMeasure,
    /// The small top label (`WEEK`, or the date tile's title).
    pub label: String,
    /// The big number (the minutes badge, the date count; empty on the
    /// day itself, when `value` takes its place).
    pub big: String,
    /// The card's value phrase (`4 days to weekend`), or the date
    /// tile's `Days until` under its count.
    pub value: String,
    /// The date tile's secondary line (the target date, empty when
    /// hidden).
    pub sub: String,
}

/// The countdown's texts: one tile per chosen measure.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CountdownStrings {
    pub tiles: Vec<CountdownTileStrings>,
    pub rtl: bool,
}

mod countdown {
    /// One tile, reference px: wide enough for a value phrase on two
    /// lines, tall enough for a label over a big number.
    pub const TILE_W: f32 = 200.0;
    pub const TILE_H: f32 = 168.0;
    /// Gap between tiles.
    pub const TILE_GAP: f32 = 12.0;
    /// The cards' corners: Material 3's extra-large shape.
    pub const TILE_RADIUS: f32 = 28.0;
    /// Text padding inside a tile.
    pub const PAD_X: f32 = 20.0;
    pub const PAD_Y: f32 = 18.0;
    /// The small labels at a tile's top (and under the minutes number).
    pub const LABEL: f32 = 17.0;
    pub const LABEL_TRACKING: f32 = 0.18;
    /// A card's value phrase.
    pub const VALUE: f32 = 23.0;
    /// The big numbers: minutes left, and the date count.
    pub const BIG_MINUTES: f32 = 62.0;
    pub const BIG_DATE: f32 = 44.0;
    /// The date tile's `Days until` and its target date.
    pub const DATE_VALUE: f32 = 20.0;
    pub const SUB: f32 = 17.0;
    /// Gap between a tile's stacked lines.
    pub const INNER_GAP: f32 = 8.0;
    /// How far the year tile's hue turns from the accent, degrees: the
    /// same lightness and chroma in a neighbouring hue, so the grid has
    /// a second saturated tone without leaving the theme.
    pub const YEAR_HUE_TURN: u16 = 130;
}

/// The countdown as a group of tiles: one tile alone, two side by side,
/// or a grid — the same widget, showing the measures the user picked.
pub fn countdown(c: &CountdownWidget, s: &CountdownStrings, k: f32, _align: f32, m: &mut dyn Measure) -> Composition {
    use countdown::*;
    let px = |v: f32| v * k;
    let cols = match s.tiles.len() {
        0 | 1 => 1,
        2 => 2,
        3 | 4 => 2,
        _ => 3,
    };
    let rows = s.tiles.len().div_ceil(cols).max(1);
    let (tw, th, gap) = (px(TILE_W), px(TILE_H), px(TILE_GAP));
    let mut marks = Vec::new();
    for (i, tile) in s.tiles.iter().enumerate() {
        let (mut col, row) = (i % cols, i / cols);
        if s.rtl {
            col = cols - 1 - col;
        }
        let at = (col as f32 * (tw + gap), row as f32 * (th + gap));
        countdown_tile(c, tile, k, at, (tw, th), s.rtl, m, &mut marks);
    }
    let mut comp = Composition { marks, ..Composition::default() };
    comp.size = (cols as f32 * tw + (cols - 1) as f32 * gap, rows as f32 * th + (rows - 1) as f32 * gap);
    comp.normalize();
    comp
}

/// A text style shrunk until `text` fits `avail`, with its measured size.
fn fitted(text: &str, mut s: TextStyle, avail: f32, m: &mut dyn Measure) -> (TextStyle, (f32, f32)) {
    let (w, h) = m.measure(text, &s);
    if avail > 0.0 && w > avail && s.size > 0.0 {
        s.size *= avail / w;
        let size = m.measure(text, &s);
        (s, size)
    } else {
        (s, (w, h))
    }
}

/// Where a line of `w` starts inside a tile at `x` (at its end, reading
/// right to left).
fn tile_start(x: f32, tw: f32, w: f32, rtl: bool, k: f32) -> f32 {
    if rtl { x + tw - countdown::PAD_X * k - w } else { x + countdown::PAD_X * k }
}

#[allow(clippy::too_many_arguments)]
fn countdown_tile(c: &CountdownWidget, t: &CountdownTileStrings, k: f32, (x, y): (f32, f32), (tw, th): (f32, f32), rtl: bool, m: &mut dyn Measure, out: &mut Vec<Mark>) {
    use countdown::*;
    let px = |v: f32| v * k;
    let role = c.look.font;
    let label_style = tracked(style(role, px(LABEL), face::BOLD), LABEL_TRACKING);
    match t.measure {
        CountdownMeasure::Minutes => {
            // The scalloped badge: the big number centred in it, its
            // label under the number.
            let shape = super::frame::shape_of(c.badge_shape, &c.look, k);
            out.push(Mark::new(MarkKind::Shaped { x, y, w: tw, h: th, shape, width: 0.0 }, InkRole::Container));
            let (big_style, (bw, bh)) = fitted(&t.big, style(role, px(BIG_MINUTES), face::BLACK), tw - 2.0 * px(PAD_X), m);
            let label = caps(&t.label);
            // The badge narrows above and below its middle, where the
            // label sits: keep it well inside the widest part.
            let (label_style, (lw, lh)) = fitted(&label, label_style, tw * 0.62, m);
            let total = bh + px(INNER_GAP) + lh;
            let top = y + (th - total) / 2.0;
            out.push(Mark::new(MarkKind::Text { text: t.big.clone(), style: big_style, x: x + (tw - bw) / 2.0, y: top, w: bw, h: bh }, InkRole::OnContainer));
            out.push(Mark::new(MarkKind::Text { text: label, style: label_style, x: x + (tw - lw) / 2.0, y: top + bh + px(INNER_GAP), w: lw, h: lh }, InkRole::OnContainer).dim(face::DIM));
        }
        CountdownMeasure::Week | CountdownMeasure::Month | CountdownMeasure::Year => {
            let (fill, ink) = if t.measure == CountdownMeasure::Year {
                (InkRole::AccentAlt(YEAR_HUE_TURN), InkRole::OnAccentAlt(YEAR_HUE_TURN))
            } else {
                (InkRole::Accent, InkRole::OnAccent)
            };
            out.push(Mark::new(MarkKind::Rect { x, y, w: tw, h: th, radius: px(TILE_RADIUS).min(th / 2.0), width: 0.0 }, fill));
            let label = caps(&t.label);
            let (lw, lh) = m.measure(&label, &label_style);
            out.push(Mark::new(MarkKind::Text { text: label, style: label_style, x: tile_start(x, tw, lw, rtl, k), y: y + px(PAD_Y), w: lw, h: lh }, ink).dim(face::DIM));
            // The value phrase sits in the card's lower half, wrapped.
            let value_style = style(role, px(VALUE), face::SEMIBOLD);
            let lines = wrap(&t.value, &value_style, tw - 2.0 * px(PAD_X), 2, m);
            let (_, line_h) = m.measure(" ", &value_style);
            let block_h = lines.len() as f32 * line_h + (lines.len().saturating_sub(1) as f32) * px(INNER_GAP);
            let mut ly = y + th - px(PAD_Y) - block_h;
            for line_text in lines {
                let fitted_text = fit(&line_text, &value_style, tw - 2.0 * px(PAD_X), m);
                let (lw2, lh2) = m.measure(&fitted_text, &value_style);
                out.push(Mark::new(MarkKind::Text { text: fitted_text, style: value_style.clone(), x: tile_start(x, tw, lw2, rtl, k), y: ly, w: lw2, h: lh2 }, ink));
                ly += lh2 + px(INNER_GAP);
            }
        }
        CountdownMeasure::Date => {
            out.push(Mark::new(MarkKind::Rect { x, y, w: tw, h: th, radius: px(TILE_RADIUS).min(th / 2.0), width: 0.0 }, InkRole::Container));
            let ink = InkRole::OnContainer;
            let mut ly = y + px(PAD_Y);
            if !t.label.is_empty() {
                let label = caps(&t.label);
                let (lw, lh) = m.measure(&label, &label_style);
                out.push(Mark::new(MarkKind::Text { text: label, style: label_style, x: tile_start(x, tw, lw, rtl, k), y: ly, w: lw, h: lh }, ink).dim(face::DIM));
                ly += lh + px(INNER_GAP);
            }
            // On the day itself there is no count: `Today` takes the
            // big line's place.
            let big_text = if t.big.is_empty() { &t.value } else { &t.big };
            if !big_text.is_empty() {
                let (big_style, (bw, bh)) = fitted(big_text, style(role, px(BIG_DATE), face::BLACK), tw - 2.0 * px(PAD_X), m);
                out.push(Mark::new(MarkKind::Text { text: big_text.clone(), style: big_style, x: tile_start(x, tw, bw, rtl, k), y: ly, w: bw, h: bh }, ink));
                ly += bh + px(INNER_GAP);
            }
            if !t.big.is_empty() && !t.value.is_empty() {
                let value_style = style(role, px(DATE_VALUE), face::SEMIBOLD);
                let text = fit(&t.value, &value_style, tw - 2.0 * px(PAD_X), m);
                let (vw, vh) = m.measure(&text, &value_style);
                out.push(Mark::new(MarkKind::Text { text, style: value_style, x: tile_start(x, tw, vw, rtl, k), y: ly, w: vw, h: vh }, ink).dim(face::DIM));
                ly += vh + px(INNER_GAP);
            }
            if !t.sub.is_empty() {
                let sub_style = style(role, px(SUB), face::MEDIUM);
                let text = fit(&t.sub, &sub_style, tw - 2.0 * px(PAD_X), m);
                let (sw, sh) = m.measure(&text, &sub_style);
                out.push(Mark::new(MarkKind::Text { text, style: sub_style, x: tile_start(x, tw, sw, rtl, k), y: ly, w: sw, h: sh }, ink).dim(face::DIM * face::DIM));
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Fixed advances: digits and letters 0.6 em, lines 1.2 em.
    pub struct Fixed;

    impl Measure for Fixed {
        fn measure(&mut self, text: &str, s: &TextStyle) -> (f32, f32) {
            (text.chars().count() as f32 * s.size * 0.6, s.size * 1.2)
        }
    }

    pub fn strings() -> ClockStrings {
        ClockStrings {
            hours: "12".into(),
            minutes: "35".into(),
            seconds: "07".into(),
            meridiem: Some("AM".into()),
            time: "12:35".into(),
            weekday: "Saturday".into(),
            weekday_short: "Sat".into(),
            day: "22".into(),
            month: "August".into(),
            numeric_date: "22/08".into(),
            day_month: "22 August".into(),
            weather: Some(("sun", "23°".into())),
            hour_fraction: 0.25,
            day_fraction: 0.5,
            percent: "25%".into(),
            rtl: false,
            hour: 0,
            minute: 35,
            second: 7,
            hour_numbers: ["12".into(), "3".into(), "6".into(), "9".into()],
            all_hours: ["12", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11"].map(String::from),
            meridiem_pair: ["AM".into(), "PM".into()],
            year: "2026".into(),
            month_short: "Aug".into(),
            month_number: "08".into(),
            day_part: "Night".into(),
            moon_phase: 0.3,
            week: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].iter().map(|d| (d.to_string(), *d == "Sat")).collect(),
        }
    }

    fn widget(face: ClockFace) -> ClockWidget {
        ClockWidget { face, ..Default::default() }
    }

    fn inside(c: &Composition) -> bool {
        c.marks.iter().all(|m| {
            let b = m.bounds();
            b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= c.size.0 + 0.01 && b.3 <= c.size.1 + 0.01
        })
    }

    fn tile_strings(measure: CountdownMeasure, rtl: bool) -> CountdownStrings {
        let tile = CountdownTileStrings {
            measure,
            label: match measure {
                CountdownMeasure::Minutes => "Minutes left".into(),
                CountdownMeasure::Week => "Week".into(),
                CountdownMeasure::Month => "Month".into(),
                CountdownMeasure::Year => "Year".into(),
                CountdownMeasure::Date => "Holiday".into(),
            },
            big: match measure {
                CountdownMeasure::Minutes => "573".into(),
                CountdownMeasure::Date => "5".into(),
                _ => String::new(),
            },
            value: match measure {
                CountdownMeasure::Week => "4 days to weekend".into(),
                CountdownMeasure::Month => "23 days to June".into(),
                CountdownMeasure::Year => "237 days to 2027".into(),
                CountdownMeasure::Date => "Days until".into(),
                CountdownMeasure::Minutes => String::new(),
            },
            sub: if measure == CountdownMeasure::Date { "25 Dec 2026".into() } else { String::new() },
        };
        CountdownStrings { tiles: vec![tile], rtl }
    }

    #[test]
    fn countdown_tiles_lay_out_one_two_and_four_inside_their_box() {
        let all = [CountdownMeasure::Minutes, CountdownMeasure::Week, CountdownMeasure::Month, CountdownMeasure::Year];
        let strings = |measures: &[CountdownMeasure], rtl: bool| CountdownStrings {
            tiles: measures.iter().map(|&m| tile_strings(m, rtl).tiles.into_iter().next().expect("a tile")).collect(),
            rtl,
        };
        let widget = |tiles: Vec<CountdownMeasure>| CountdownWidget { tiles, ..Default::default() };
        // One tile, two side by side, and the 2×2 grid.
        let one = countdown(&widget(vec![CountdownMeasure::Week]), &strings(&all[1..2], false), 2.0, 0.0, &mut Fixed);
        assert!(inside(&one) && one.size.0 > 0.0 && one.size.1 > 0.0, "one tile: {:?}", one.size);
        assert!(one.size.0 > 100.0, "one tile is one tile wide: {:?}", one.size);
        let two = countdown(&widget(all[1..3].to_vec()), &strings(&all[1..3], false), 1.0, 0.0, &mut Fixed);
        assert!(inside(&two) && two.size.0 > two.size.1, "two tiles form a row: {:?}", two.size);
        let four = countdown(&widget(all.to_vec()), &strings(&all, false), 1.0, 0.0, &mut Fixed);
        assert!(inside(&four), "four tiles inside the grid");
        assert_eq!(four.size.0, two.size.0, "two in a row and the grid are one width: {:?} vs {:?}", four.size, two.size);
        assert!(four.size.1 > two.size.1, "the grid adds its second row: {:?} vs {:?}", four.size, two.size);
        assert_eq!(four.marks.iter().filter(|mk| matches!(mk.kind, MarkKind::Shaped { .. })).count(), 1, "only the minutes badge is shaped");
        assert_eq!(four.marks.iter().filter(|mk| matches!(mk.kind, MarkKind::Rect { width: 0.0, .. })).count(), 3, "the other three are cards");
        // The minutes tile: a filled badge with its number and label.
        let flower = countdown(&widget(vec![CountdownMeasure::Minutes]), &strings(&all[0..1], false), 1.0, 0.0, &mut Fixed);
        assert!(flower.marks.iter().any(|mk| matches!(&mk.kind, MarkKind::Text { text, .. } if text == "573")));
        assert!(flower.marks.iter().any(|mk| matches!(&mk.kind, MarkKind::Text { text, .. } if text == "MINUTES LEFT")));
        // The date tile: its count, `Days until` and date all inside.
        let date = countdown(&widget(vec![CountdownMeasure::Date]), &strings(&[CountdownMeasure::Date], false), 1.0, 0.0, &mut Fixed);
        assert!(inside(&date));
        for wanted in ["HOLIDAY", "5", "Days until", "25 Dec 2026"] {
            assert!(date.marks.iter().any(|mk| matches!(&mk.kind, MarkKind::Text { text, .. } if text == wanted)), "{wanted}");
        }
        // Right to left: the grid mirrors (the first tile starts at the
        // right) and everything still fits.
        let rtl = countdown(&widget(all.to_vec()), &strings(&all, true), 1.0, 0.0, &mut Fixed);
        assert!(inside(&rtl), "rtl grid inside its box");
        let badge = rtl.marks.iter().find(|mk| matches!(mk.kind, MarkKind::Shaped { .. })).expect("the badge");
        assert!(badge.bounds().0 > rtl.size.0 / 2.0, "the first tile leads in rtl: {:?}", badge.bounds());
        // A value phrase wraps onto a second line inside its card.
        let long = CountdownStrings { tiles: vec![CountdownTileStrings { measure: CountdownMeasure::Week, label: "Week".into(), value: "4 days to the weekend".into(), ..Default::default() }], rtl: false };
        let wrapped = countdown(&widget(vec![CountdownMeasure::Week]), &long, 1.0, 0.0, &mut Fixed);
        assert!(inside(&wrapped));
        assert_eq!(wrapped.marks.iter().filter(|mk| matches!(mk.kind, MarkKind::Text { .. })).count(), 3, "label plus two wrapped lines: {:?}", wrapped.marks.iter().filter_map(|mk| match &mk.kind { MarkKind::Text { text, .. } => Some(text.clone()), _ => None }).collect::<Vec<_>>());
    }

    #[test]
    fn the_minimal_clock_is_a_centered_date_time_percent_stack() {
        use mandara_config::desktop_widgets::{Look, Plate, PlateShape};
        let texts = |c: &Composition| {
            c.marks.iter().filter_map(|m| match &m.kind {
                MarkKind::Text { text, .. } => Some(text.clone()),
                _ => None,
            }).collect::<Vec<_>>()
        };
        let plain = widget(ClockFace::Minimal);
        for rtl in [false, true] {
            let s = ClockStrings { rtl, ..strings() };
            let c = clock(&plain, &s, 1.0, 0.0, rtl, &mut Fixed);
            assert_eq!(texts(&c), ["Sat · 22 August", "12:35", "25%"], "rtl={rtl}");
            assert!(inside(&c), "rtl={rtl}");
            // Centred (align Auto), whatever anchor alignment was passed.
            for m in &c.marks {
                let b = m.bounds();
                assert!(((b.0 + b.2) / 2.0 - c.size.0 / 2.0).abs() < 0.01, "rtl={rtl}: {m:?}");
            }
            // Date over time over percent.
            let ys: Vec<f32> = c.marks.iter().map(|m| m.bounds().1).collect();
            assert!(ys[0] < ys[1] && ys[1] < ys[2], "rtl={rtl}: {ys:?}");
            assert_eq!(c.marks[2].ink, InkRole::Accent, "the percent is the accent");
        }
        // No percent line / no date line: the stack shrinks to what's on.
        let no_percent = ClockWidget { face: ClockFace::Minimal, percent: false, ..Default::default() };
        assert_eq!(texts(&clock(&no_percent, &strings(), 1.0, 0.0, false, &mut Fixed)), ["Sat · 22 August", "12:35"]);
        let no_date = ClockWidget { face: ClockFace::Minimal, date: false, ..Default::default() };
        assert_eq!(texts(&clock(&no_date, &strings(), 1.0, 0.0, false, &mut Fixed)), ["12:35", "25%"]);
        // On its stadium plate (the preset's look) every mark stays
        // inside the pill, at any scale.
        for k in [0.5, 1.0, 2.5] {
            let look = Look { plate: Plate::Solid, plate_shape: PlateShape::Stadium, plate_padding: 26.0, ..Look::default() };
            let comp = with_plate(clock(&plain, &strings(), k, 0.0, false, &mut Fixed), &look, k, 0.0, &mut Fixed);
            let plate = comp.marks.iter().find(|m| matches!(m.kind, MarkKind::Plate { shape: Shape::Stadium, .. })).expect("a stadium plate");
            assert_eq!(plate.ink, InkRole::Plate);
            assert!(comp.size.0 > comp.size.1, "k={k}: a wide pill, got {:?}", comp.size);
            for m in comp.marks.iter().filter(|m| !matches!(m.kind, MarkKind::Plate { .. })) {
                let b = m.bounds();
                assert!(b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= comp.size.0 + 0.01 && b.3 <= comp.size.1 + 0.01, "k={k}: {m:?}");
            }
        }
    }

    #[test]
    fn every_face_lays_out_inside_its_box() {
        for face in ClockFace::ALL {
            let c = clock(&widget(face), &strings(), 2.0, 0.0, false, &mut Fixed);
            assert!(c.size.0 > 0.0 && c.size.1 > 0.0, "{face:?}");
            assert!(inside(&c), "{face:?}");
            assert!(c.bounds(true).is_none(), "{face:?}: no live plane without seconds");
            let rtl = clock(&widget(face), &strings(), 2.0, 1.0, true, &mut Fixed);
            assert!(inside(&rtl), "{face:?} rtl");
        }
    }

    fn city_lines() -> Vec<CityLine> {
        [
            ("New York", "10:42", "+2 h", false),
            ("London", "08:30", "", false),
            ("Tokyo", "18:35", "+9 h", true),
            ("Sydney", "14:48", "Tomorrow", false),
        ]
        .iter()
        .map(|(name, time, note, night)| CityLine { name: name.to_string(), time: time.to_string(), note: note.to_string(), night: *night })
        .collect()
    }

    fn world_widget(max_cities: u32, horizontal: bool) -> mandara_config::desktop_widgets::WorldClockWidget {
        mandara_config::desktop_widgets::WorldClockWidget { max_cities, horizontal, ..Default::default() }
    }

    /// `(text, x, y)` of every text mark, in paint order.
    fn texts_of(c: &Composition) -> Vec<(String, f32, f32)> {
        c.marks
            .iter()
            .filter_map(|m| match &m.kind {
                MarkKind::Text { text, x, y, .. } => Some((text.clone(), *x, *y)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn world_clock_card_holds_its_header_plus_button_and_rows() {
        for count in 1..=4 {
            for rtl in [false, true] {
                let c = world_clock(&world_widget(8, false), "world-clock-1", "World clock", &city_lines()[..count], 1.0, rtl, &mut Fixed);
                // The first mark is the card itself, exactly the box.
                let (x0, y0, x1, y1) = c.marks[0].bounds();
                assert_eq!((x0, y0, x1, y1), (0.0, 0.0, c.size.0, c.size.1), "card = box ({count} cities, rtl={rtl})");
                assert!(matches!(&c.marks[0].kind, MarkKind::Rect { width: 0.0, .. }) && c.marks[0].ink == InkRole::Plate, "a filled tonal card");
                assert!(inside(&c), "everything inside the card ({count} cities, rtl={rtl})");
                let texts = texts_of(&c);
                assert!(texts.iter().any(|(t, _, _)| t == "World clock"), "the header title");
                assert!(c.marks.iter().any(|m| matches!(&m.kind, MarkKind::Icon { name: "plus", .. }) && m.ink == InkRole::OnAccent), "the plus glyph on the button");
                assert_eq!(c.hits.len(), 1, "the button is the one hit");
                assert_eq!(c.hits[0].action, super::super::actions::Action::Studio("desktop/widgets/world-clock-1".into()));
                let (hx, hy, hw, hh) = c.hits[0].rect;
                assert!(hx >= 0.0 && hy >= 0.0 && hx + hw <= c.size.0 && hy + hh <= c.size.1, "the button sits in the card");
                // Cities start-aligned, times end-aligned, in both directions.
                let (_, name_x, _) = texts.iter().find(|(t, _, _)| t == "New York").expect("the first city");
                let (_, time_x, _) = texts.iter().find(|(t, _, _)| t == "10:42").expect("its time");
                if rtl {
                    assert!(name_x > time_x, "rtl: the city is at the right, the time at the left");
                } else {
                    assert!(name_x < time_x, "the city is at the left, the time at the right");
                }
            }
        }
    }

    #[test]
    fn world_clock_respects_its_max_cities() {
        let c = world_clock(&world_widget(2, false), "world-clock-1", "World clock", &city_lines(), 1.0, false, &mut Fixed);
        let texts = texts_of(&c);
        assert!(texts.iter().any(|(t, _, _)| t == "London"), "the second city shows");
        assert!(!texts.iter().any(|(t, _, _)| t == "Tokyo" || t == "18:35"), "the rest stay hidden under the cap");
        // A cap of zero clamps to one city.
        let c = world_clock(&world_widget(0, false), "world-clock-1", "World clock", &city_lines(), 1.0, false, &mut Fixed);
        let texts = texts_of(&c);
        assert!(!texts.iter().any(|(t, _, _)| t == "London"), "only one city at the clamped cap");
    }

    #[test]
    fn world_clock_row_mode_lays_cities_side_by_side_in_reading_order() {
        // The x of a given city's time, in list order (first … last).
        let xs = |rtl: bool| {
            let c = world_clock(&world_widget(8, true), "world-clock-1", "World clock", &city_lines(), 1.0, rtl, &mut Fixed);
            assert!(inside(&c), "rtl={rtl}");
            let texts = texts_of(&c);
            ["10:42", "08:30", "18:35", "14:48"].iter().map(|time| texts.iter().find(|(t, _, _)| t == time).map(|(_, x, _)| *x).expect("each time")).collect::<Vec<_>>()
        };
        let ltr = xs(false);
        assert!(ltr.windows(2).all(|w| w[0] < w[1]), "left to right: {ltr:?}");
        let rtl = xs(true);
        assert!(rtl.windows(2).all(|w| w[0] > w[1]), "the first city at the right in rtl: {rtl:?}");
    }

    #[test]
    fn world_clock_with_no_cities_still_draws_its_card_header() {
        let c = world_clock(&world_widget(4, false), "world-clock-1", "World clock", &[], 1.0, false, &mut Fixed);
        assert!(c.size.0 > 0.0 && c.size.1 > 0.0);
        assert!(inside(&c));
        assert!(texts_of(&c).iter().any(|(t, _, _)| t == "World clock"), "the title invites setting it up");
        assert_eq!(c.hits.len(), 1, "and its add button still works");
        // Without an id (a gallery picture) there is no button action.
        let c = world_clock(&world_widget(4, false), "", "World clock", &city_lines(), 1.0, false, &mut Fixed);
        assert!(c.hits.is_empty());
    }

    #[test]
    fn ring_arc_follows_the_progress() {
        let marks = ring_face(&strings(), 1.0, FontRole::Display, (150.0, 150.0), 140.0, 7.0, RingProgress::Hour, &mut Fixed);
        let arcs: Vec<(f32, f32)> = marks.iter().filter_map(|m| match m.kind {
            MarkKind::Arc { start, sweep, .. } => Some((start, sweep)),
            _ => None,
        }).collect();
        assert_eq!(arcs.len(), 2, "track and progress");
        assert!((arcs[0].1 - TAU).abs() < 1e-5);
        assert!((arcs[1].0 + FRAC_PI_2).abs() < 1e-5, "from 12 o'clock");
        assert!((arcs[1].1 - TAU * 0.25).abs() < 1e-5, "a quarter past");
        let day = ring_face(&strings(), 1.0, FontRole::Display, (150.0, 150.0), 140.0, 7.0, RingProgress::Day, &mut Fixed);
        assert!(day.iter().any(|m| matches!(m.kind, MarkKind::Arc { sweep, .. } if (sweep - TAU * 0.5).abs() < 1e-5)));
        let none = ring_face(&ClockStrings { hour_fraction: 0.0, ..strings() }, 1.0, FontRole::Display, (150.0, 150.0), 140.0, 7.0, RingProgress::Hour, &mut Fixed);
        assert_eq!(none.iter().filter(|m| matches!(m.kind, MarkKind::Arc { .. })).count(), 1, "no zero-length arc");
        // The time is centred in the ring, the date below it.
        let time = marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "12:35")).unwrap().bounds();
        assert!(((time.0 + time.2) / 2.0 - 150.0).abs() < 1e-3 && ((time.1 + time.3) / 2.0 - 150.0).abs() < 1e-3);
        let date = marks.last().unwrap().bounds();
        assert!(date.1 > 150.0 + 140.0);
    }

    /// One unit per character.
    fn unit() -> TextStyle {
        style(FontRole::default(), 1.0 / 0.6, face::REGULAR)
    }

    #[test]
    fn a_cut_line_ends_on_a_whole_word() {
        let text = "one two three four five six seven";
        let (lines, cut) = wrap_cut(text, &unit(), 10.0, 2, &mut Fixed);
        assert!(cut);
        // "three four" fills the second line; its ellipsis needs room, so
        // the whole word "four" goes, never a part of it.
        assert_eq!(lines, ["one two", "three…"]);
        let (lines, cut) = wrap_cut("one two", &unit(), 10.0, 2, &mut Fixed);
        assert!(!cut && lines == ["one two"]);
        // Separators before the ellipsis go.
        assert_eq!(ellipsize("alpha, beta", &unit(), 7.0, &mut Fixed), "alpha…");
    }

    #[test]
    fn voweled_arabic_keeps_letters_with_their_marks() {
        let text = "إِنَّمَا الْأَعْمَالُ بِالنِّيَّاتِ وَإِنَّمَا لِكُلِّ امْرِئٍ مَا نَوَى";
        let mark = |c: char| matches!(c, '\u{064B}'..='\u{065F}');
        for width in 6..30 {
            let (lines, _) = wrap_cut(text, &unit(), width as f32, 2, &mut Fixed);
            for l in &lines {
                let body = l.trim_end_matches('…');
                let at = text.find(body).unwrap_or_else(|| panic!("width {width}: {l:?} is not the text's"));
                // A cut never strands a mark from its letter.
                assert!(!text[at + body.len()..].starts_with(mark), "width {width}: {l:?}");
            }
        }
        // A single word too wide is cut between graphemes.
        let word = "بِالنِّيَّاتِ";
        let one = fit(word, &unit(), 5.0, &mut Fixed);
        assert!(one.ends_with('…'));
        assert!(!word[one.trim_end_matches('…').len()..].starts_with(mark), "{one:?}");
    }

    fn hero_strings() -> WeatherStrings {
        WeatherStrings {
            today: Some((16.0, 26.0)),
            icon: "cloud-sun",
            temp: "24°".into(),
            condition: "Partly cloudy".into(),
            place: "London".into(),
            details: "Feels like 25° · Humidity 58%".into(),
            range: "26° / 16°".into(),
            days: vec![("Mon".into(), "sun", "27° / 18°".into())],
            rtl: false,
        }
    }

    fn hero(s: &WeatherStrings, k: f32) -> Composition {
        weather_widget(&mandara_config::desktop_widgets::WeatherWidget::default(), s, k, 0.0, &mut Fixed)
    }

    fn text_bounds<'a>(c: &'a Composition, text: &str) -> &'a Mark {
        c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text: t, .. } if t == text)).unwrap_or_else(|| panic!("{text:?} is written"))
    }

    #[test]
    fn the_hero_weather_card_lays_out_inside_its_box() {
        for rtl in [false, true] {
            for k in [1.0, 2.0] {
                let c = hero(&WeatherStrings { rtl, ..hero_strings() }, k);
                assert!(c.size.0 > 0.0 && c.size.1 > 0.0, "rtl={rtl} k={k}");
                assert!(inside(&c), "rtl={rtl} k={k}: {:?}", c.size);
            }
        }
    }

    #[test]
    fn the_hero_weather_card_orders_its_lines() {
        let c = hero(&hero_strings(), 1.0);
        let temp = text_bounds(&c, "24°").bounds();
        let icon = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name, .. } if *name == "cloud-sun")).expect("the condition icon");
        // The hero row: temperature at the start, its icon at the end.
        assert!(icon.bounds().0 > temp.0 && (icon.bounds().1 - temp.1).abs() < temp.3 - temp.1, "hero row: {temp:?} {icon:?}");
        assert_eq!(icon.ink, InkRole::Accent);
        // The condition, tracked capitals in bold under the hero.
        let cond = text_bounds(&c, "PARTLY CLOUDY");
        let (cb, cstyle) = (cond.bounds(), match &cond.kind { MarkKind::Text { style, .. } => style.clone(), _ => unreachable!() });
        assert!(cb.1 >= temp.3, "condition under the temperature");
        assert!(cstyle.tracking > 0.0 && cstyle.weight == face::BOLD, "tracked bold label: {cstyle:?}");
        // A rule between the condition and the details.
        let details = text_bounds(&c, "Feels like 25° · Humidity 58%").bounds();
        let rule = c.marks.iter().find_map(|m| match m.kind { MarkKind::Line { a, .. } => Some(a.1), _ => None }).expect("the divider");
        assert!(rule > cb.3 && rule < details.1, "rule between condition and details: {rule} in {cb:?}..{details:?}");
        // The footer: pin and place at the start, today's range at the end.
        let pin = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name, .. } if *name == "map-pin")).expect("the place pin");
        let place = text_bounds(&c, "London").bounds();
        let range = text_bounds(&c, "26° / 16°").bounds();
        assert!(pin.bounds().2 <= place.0 && place.1 >= details.3, "pin and place under the details");
        assert!((place.0 - pin.bounds().0).abs() < place.2 - place.0, "place beside its pin");
        assert!(range.0 > place.2 && range.1 >= details.3, "range at the footer's other end");
        // The days ahead sit under the footer.
        assert!(text_bounds(&c, "MON").bounds().1 > range.3);
    }

    #[test]
    fn the_hero_weather_card_mirrors_in_right_to_left() {
        let c = hero(&WeatherStrings { rtl: true, ..hero_strings() }, 1.0);
        let temp = text_bounds(&c, "24°").bounds();
        let icon = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name, .. } if *name == "cloud-sun")).unwrap();
        // Temperature at the start (right), its icon at the end (left).
        assert!(temp.2 > c.size.0 / 2.0 && icon.bounds().0 < c.size.0 / 2.0, "hero row mirrors: {temp:?} {icon:?}");
        // Footer: pin and place lead from the right, the range trails at the left.
        let pin = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name, .. } if *name == "map-pin")).unwrap();
        let place = text_bounds(&c, "London").bounds();
        let range = text_bounds(&c, "26° / 16°").bounds();
        assert!(pin.bounds().0 >= place.2, "pin at the reading start");
        assert!(range.2 < place.0, "range at the footer's end");
        assert!(text_bounds(&c, "PARTLY CLOUDY").bounds().2 > c.size.0 / 2.0, "condition starts at the right");
    }

    #[test]
    fn missing_weather_parts_leave_their_lines_out() {
        // No place, details, range or days: hero and condition only, no rule.
        let bare = WeatherStrings { place: String::new(), details: String::new(), range: String::new(), days: Vec::new(), ..hero_strings() };
        let c = hero(&bare, 1.0);
        assert!(inside(&c));
        assert_eq!(c.marks.len(), 3, "temperature, icon, condition: {:?}", c.marks.iter().map(|m| &m.kind).collect::<Vec<_>>());
        assert!(!c.marks.iter().any(|m| matches!(m.kind, MarkKind::Line { .. } | MarkKind::Icon { name: "map-pin", .. })));
        // Place hidden but range known: the range still closes the footer.
        let placed = WeatherStrings { place: String::new(), ..hero_strings() };
        let c = hero(&placed, 1.0);
        assert!(inside(&c));
        assert!(!c.marks.iter().any(|m| matches!(m.kind, MarkKind::Icon { name: "map-pin", .. })), "no pin without a place");
        assert!(text_bounds(&c, "26° / 16°").bounds().0 > c.size.0 / 2.0);
        // Range unknown but place known: pin and place, no invented range.
        let ranged = WeatherStrings { range: String::new(), ..hero_strings() };
        let c = hero(&ranged, 1.0);
        assert!(inside(&c));
        assert!(c.marks.iter().any(|m| matches!(m.kind, MarkKind::Icon { name: "map-pin", .. })));
        // Unavailable weather: the dash and the words, nothing invented.
        let gone = WeatherStrings { temp: "—".into(), condition: "Weather unavailable".into(), place: String::new(), details: String::new(), range: String::new(), days: Vec::new(), ..hero_strings() };
        let c = hero(&gone, 1.0);
        assert!(inside(&c));
        assert!(text_bounds(&c, "WEATHER UNAVAILABLE").bounds().1 > text_bounds(&c, "—").bounds().3 - 1.0);
    }
}
