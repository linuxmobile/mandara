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

use mandara_config::desktop_widgets::{ClockFace, ClockWidget, CountdownMeasure, CountdownWidget, FontRole, RingProgress, Tone};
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
    /// Corner roundness (the face's `ROND` axis, 0–100; see
    /// [`Font`][crate::lock::paint::Font]).
    pub roundness: f32,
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
    OnPaper,
    /// The theme's text colour, on shapes filled with the plate's colour.
    OnPlate,
    /// A tonal container: the surface tinted toward the theme's primary
    /// (Material 3's primary container), for hero shapes such as a filled
    /// dial.
    Container,
    /// Text and marks on [`InkRole::Container`].
    OnContainer,
    /// A pane that stays dark in both themes (the text colour as a fill
    /// on a light surface, the darkened surface on a dark one), for the
    /// dark half of a two-tone card.
    Dark,
    /// Text and marks on [`InkRole::Dark`].
    OnDark,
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
    /// A rect with a radius per corner, clockwise from the top-left
    /// (`corners` is `[top-left, top-right, bottom-right, bottom-left]`),
    /// filled when `width` is 0, else an outline: a connected button
    /// group's segments, whose inner corners differ from their outer ones.
    RectCorners { x: f32, y: f32, w: f32, h: f32, corners: [f32; 4], width: f32 },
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
    /// Painted this far above the mark's top, composition px (0 = at
    /// the top): the stacked digits' top-leading trim. Bounds are
    /// unaffected; only the painter reads it, for `Text` marks.
    pub trim_top: f32,
    /// Casts the widget's directional shadow (small print doesn't: a hard
    /// shadow under it reads as doubled text).
    pub casts: bool,
    /// The stacked digits' interlock cut (see [`Cut`]).
    pub cut: Cut,
}

/// How a mark takes part in a stacked-digits cut: the front tone's
/// glyphs knock the back tone's out along their contour, dilated by
/// the front mark's `cut_gap`, so the wallpaper shows through the
/// channel between the overlapping digits.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub enum Cut {
    /// Drawn as itself, over whatever is behind it.
    #[default]
    Flat,
    /// Erased where a [`Cut::Front`] glyph (dilated) covers it.
    Back,
    /// Drawn over the erased back digits, with a soft shadow in the
    /// channel; `cut_gap` is the dilation in physical px.
    Front { cut_gap: f32 },
}

impl Mark {
    pub fn new(kind: MarkKind, ink: InkRole) -> Self {
        Self { kind, ink, opacity: 1.0, live: false, trim_top: 0.0, casts: true, cut: Cut::Flat }
    }

    /// A back digit of the stacked cut (erased under the front glyphs).
    pub fn cut_back(mut self) -> Self {
        self.cut = Cut::Back;
        self
    }

    /// A front digit of the stacked cut, knocking the back digits out
    /// `cut_gap` physical px around its contour.
    pub fn cut_front(mut self, cut_gap: f32) -> Self {
        self.cut = Cut::Front { cut_gap };
        self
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

    /// Paints this mark `trim_top` px above its top (see the field).
    pub fn trim_top(mut self, trim_top: f32) -> Self {
        self.trim_top = trim_top;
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
            MarkKind::Rect { x, y, w, h, width, .. } | MarkKind::RectCorners { x, y, w, h, width, .. } => (x - width / 2.0, y - width / 2.0, x + w + width / 2.0, y + h + width / 2.0),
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
            | MarkKind::RectCorners { x, y, .. }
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

/// Reference sizes of the faces (px at a 1080 px tall display). The
/// Classic digit constants are also the depth clock's (`crate::desktop`,
/// `crate::backdrop::paint`), so both clocks stack the same way.
pub(crate) mod face {
    pub const CLASSIC_DIGITS: f32 = 230.0;
    /// Minutes row top, fraction of the hours line height. The
    /// measured line is at least 1.25 em (the painter's floor), so
    /// 0.52 separates the rows by ≈0.65 em against a ≈0.72 em cap:
    /// the rows' ink overlaps by about a tenth of the cap, and the
    /// stacked cut (front digits knocking the back ones out along
    /// their contour) is what separates them again, with a channel
    /// of wallpaper — not flat cropping, and not an empty gap the
    /// glyphs never reach.
    pub const CLASSIC_LINE: f32 = 0.52;
    /// Step between neighbouring Classic digits, fraction of the first
    /// digit's measured width. Wide digits' ink is roughly
    /// 0.85–0.90 of their advance, so 0.80 overlaps neighbours' ink
    /// by a few hundredths of an em, which the cut then separates
    /// the same way it separates the rows.
    pub const CLASSIC_DIGIT_STEP: f32 = 0.80;
    pub const CLASSIC_SMALL: f32 = 46.0;
    pub const CLASSIC_GAP: f32 = 14.0;
    pub const CLASSIC_SMALL_DROP: f32 = 0.18;
    /// Stacked-digits (`headline`) digits: just under the Classic
    /// hero's size; the black weight carries the heavy sans of the
    /// face it replaces.
    pub const HEADLINE_DIGITS: f32 = 208.0;
    /// Minutes row top, fraction of the hours line height: the same
    /// interlock as Classic's ([`CLASSIC_LINE`]) — rows separated by
    /// ≈0.65 em against a ≈0.72 em cap, so the ink overlaps by about
    /// a tenth of the cap and the stacked cut separates it again.
    pub const HEADLINE_LINE: f32 = 0.52;
    /// Step between neighbouring stacked digits, fraction of a
    /// digit's measured width: the same tuck as Classic's
    /// ([`CLASSIC_DIGIT_STEP`]), a few hundredths of an em of ink
    /// overlap, separated by the cut.
    pub const HEADLINE_DIGIT_STEP: f32 = 0.80;
    pub const HEADLINE_SMALL: f32 = 42.0;
    pub const HEADLINE_GAP: f32 = 12.0;
    pub const HEADLINE_SMALL_DROP: f32 = 0.18;
    /// Stacked-digits ink height, fraction of the digit font size:
    /// digits are cap-height glyphs (about 0.72em in the widget faces,
    /// Arabic-Indic digits a little less, which only leaves the box
    /// roomier), while a measured line box is 1.25em of ascent,
    /// descent and leading the glyphs do not fill.
    pub const STACKED_DIGIT_CAP_FRAC: f32 = 0.72;
    /// Share of the non-ink leading (line height minus cap) that sits
    /// above the glyphs: the painter centres ascent+descent in the
    /// line box, so digit ink starts roughly half the leading below a
    /// mark's top in every widget face (measured true share
    /// 0.47–0.54 across Unbounded, Google Sans Flex and Inter).
    /// Staying below the smallest true share keeps the ink at least
    /// 0.05 of the leading below the trimmed box's top in every face.
    /// A stacked digit mark carries this inset as its paint-time
    /// `trim_top` (a layout-only shift would be undone by
    /// [`super::Composition::normalize`]) and is cap plus
    /// [`STACKED_DIGIT_BOTTOM_CUSHION_FRAC`] tall, so no leading —
    /// top or bottom — stays inside its box.
    pub const STACKED_DIGIT_TOP_INSET_FRAC: f32 = 0.42;
    /// Share of the non-ink leading kept below the cap in a stacked
    /// digit mark's box: with the painted offset above, the ink's
    /// foot sits this share plus the offset minus the face's true
    /// inset share above the box's foot — at least 0.03 of the
    /// leading (the largest true share, 0.54) in every face, so the
    /// bottom row's ink cannot clip at the plane's edge either. The
    /// earlier bottom-only trim used 0.55 of the leading here, which
    /// left a smaller margin at the foot.
    pub const STACKED_DIGIT_BOTTOM_CUSHION_FRAC: f32 = 0.15;
    /// The stacked cut's channel, fraction of the digit size: how far
    /// a front digit's contour is dilated before it knocks the back
    /// digits out. About a twentieth of the cap height, so the cut
    /// reads as a clean gap at any size without eating the back
    /// digit's strokes where they cross.
    pub const STACKED_CUT_GAP_FRAC: f32 = 0.03;
    /// Horizontal stacked digits: the step from the last hour
    /// digit's left edge to the first minute digit's, fraction of
    /// the last hour digit's measured width. Wider than the digit
    /// step, so the accent colon sits in an empty break that keeps
    /// a channel clear of both groups' ink.
    pub const STACKED_GROUP_BREAK_FRAC: f32 = 1.55;
    /// Horizontal colon dot radius, fraction of the digit size:
    /// about a digit stroke wide, and small against the break's
    /// box gap (≈0.55 × a digit width), so it touches neither side.
    pub const STACKED_COLON_DOT_FRAC: f32 = 0.06;
    /// The horizontal colon's upper dot centre, fraction of the
    /// cap below the ink top; the lower dot mirrors it, so the
    /// pair stays centred on the digits' midline.
    pub const STACKED_COLON_UPPER_FRAC: f32 = 0.32;
    /// Estimated distance from a trimmed digit box's top to its
    /// ink top, fraction of the leading: the midpoint of the
    /// measured true inset shares (0.47–0.54, see
    /// [`STACKED_DIGIT_TOP_INSET_FRAC`]) less the 0.42 share the
    /// trim already accounts for. Only the colon dots anchor to
    /// it; the digits themselves are painted, not placed by it.
    pub const STACKED_DIGIT_INK_TOP_FRAC: f32 = 0.085;
    pub const RING_R: f32 = 140.0;
    /// The progress arc's thickness, reference px: Material 3
    /// Expressive's chunky circular indicator, not a hairline.
    pub const RING_W: f32 = 14.0;
    pub const RING_TRACK_ALPHA: f32 = 0.2;
    /// Waves of the wavy progress line per full turn (Material 3
    /// Expressive's wavy circular indicator), and how far it swings,
    /// fraction of its own thickness.
    pub const RING_WAVES: f32 = 18.0;
    pub const RING_WAVE_AMP_FRAC: f32 = 0.35;
    /// Points per full turn of the wavy progress line.
    pub const RING_STEPS_PER_TURN: f32 = 180.0;
    pub const RING_TIME: f32 = 76.0;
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
    TextStyle { role, size, weight, tracking: 0.0, roundness: 0.0 }
}

pub(super) fn tracked(mut s: TextStyle, tracking: f32) -> TextStyle {
    s.tracking = tracking;
    s
}

pub(super) fn rounded(mut s: TextStyle, roundness: f32) -> TextStyle {
    s.roundness = roundness;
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

/// `text` broken into lines no wider than `width`, all of it: a word wider
/// than a line goes on over the next ones, broken where that reads best
/// ([`crate::bidi::breaks`]). Nothing is cut and nothing is added.
pub fn wrap_whole(text: &str, st: &TextStyle, width: f32, m: &mut dyn Measure) -> Vec<String> {
    use crate::bidi::breaks;
    let mut lines: Vec<String> = Vec::new();
    for para in text.lines() {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            let mut rest = word;
            if !cur.is_empty() {
                let next = format!("{cur} {word}");
                if m.measure(&next, st).0 <= width {
                    cur = next;
                    continue;
                }
                // Chinese and Japanese fill the line they start on.
                let from = cur.len() + 1;
                if breaks::breaks_anywhere(word)
                    && let Some(end) = breaks::good_end(word, |end| m.measure(&next[..from + end], st).0 <= width)
                {
                    cur = next[..from + end].to_string();
                    rest = &word[end..];
                }
                lines.push(std::mem::take(&mut cur));
            }
            loop {
                let end = breaks::row_end(rest, |end| m.measure(&rest[..end], st).0 <= width);
                if end == rest.len() {
                    break;
                }
                lines.push(rest[..end].to_string());
                rest = &rest[end..];
            }
            cur.push_str(rest);
        }
        if !cur.is_empty() || para.trim().is_empty() {
            lines.push(cur);
        }
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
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

/// How a stacked-digits face (Classic, the stacked-digits
/// `headline`) lays its hours over its minutes.
struct StackedDigits {
    digits: TextStyle,
    small: TextStyle,
    /// Minutes row top, fraction of the hours line height.
    line: f32,
    /// Step between neighbouring digits, fraction of a digit's width.
    step: f32,
    /// Gap before the superscript, physical px.
    gap: f32,
    /// Superscript top, fraction of the hours line height.
    small_drop: f32,
    /// Ink of the even places of the checkerboard.
    even: InkRole,
    /// Ink of the odd places.
    odd: InkRole,
    /// Draw every even digit before every odd one, so the odd tone
    /// weaves over its even neighbours where the glyphs overlap.
    weave: bool,
    /// The interlock cut: even digits are the back tone, odd digits
    /// the front tone that knocks them out (see [`Cut`]).
    cut: bool,
    /// One row (hours, colon, minutes) instead of hours over minutes.
    horizontal: bool,
}

/// Hours over minutes as one measured mark per digit, stepped tight
/// so the pair interlocks, the rows overlapped by `spec.line`, each
/// row shifted within the wider block by `align` — or, when
/// `spec.horizontal`, in one row: hours, an accent colon (two discs
/// in a wider break, so HH:MM still reads as a time and not a
/// four-digit number), minutes, with tones continuing by place
/// along the row and `align` a no-op (one row is its own block).
/// The digits are Western and read left to right in both
/// directions (as the old single-run lines did); only the
/// superscript beside the hours (live seconds, else the AM/PM
/// marker) flips side in RTL.
fn stacked_digits(c: &ClockWidget, s: &ClockStrings, align: f32, rtl: bool, m: &mut dyn Measure, spec: &StackedDigits) -> Vec<Mark> {
    let digit_row = |text: &str, row: usize, m: &mut dyn Measure| -> (Vec<Mark>, f32, f32) {
        let count = text.chars().count();
        let mut marks = Vec::new();
        let mut x = 0.0;
        let mut height: f32 = 0.0;
        for (col, ch) in text.chars().enumerate() {
            let digit = ch.to_string();
            let (w, h) = m.measure(&digit, &spec.digits);
            height = height.max(h);
            let ink = if (row + col).is_multiple_of(2) { spec.even } else { spec.odd };
            let mut mark = Mark::new(MarkKind::Text { text: digit, style: spec.digits.clone(), x, y: 0.0, w, h }, ink);
            if spec.cut {
                mark = if (row + col).is_multiple_of(2) {
                    mark.cut_back()
                } else {
                    mark.cut_front(spec.digits.size * face::STACKED_CUT_GAP_FRAC)
                };
            }
            marks.push(mark);
            x += if col + 1 < count { w * spec.step } else { w };
        }
        if marks.is_empty() {
            height = m.measure("0", &spec.digits).1;
        }
        (marks, x, height)
    };
    let (mut h_marks, hw, hh) = digit_row(&s.hours, 0, m);
    // Vertical: minutes are the second row, so their places start
    // odd. Horizontal: one row, so their places continue from the
    // hours' — the parity passes the hour count instead.
    let minutes_row = if spec.horizontal { s.hours.chars().count() % 2 } else { 1 };
    let (mut m_marks, mw, _) = digit_row(&s.minutes, minutes_row, m);
    // Trim the digit marks' boxes to their ink, at the top as well
    // as the bottom: each mark moves up by the estimated top inset
    // and carries that inset as `trim_top`, so the painter draws it
    // one more inset up — after `normalize` adds the inset back
    // (the hours' shifted top is the composition's minimum), the
    // glyphs sit one inset above their old places, at the box's
    // top, while `hh` still sets the row separation. The box is
    // cap plus the bottom cushion tall, keeping the bottom row's
    // ink inside its mark (and off the plane's edge).
    let cap = spec.digits.size * face::STACKED_DIGIT_CAP_FRAC;
    let leading = if hh > cap { hh - cap } else { 0.0 };
    let inset = leading * face::STACKED_DIGIT_TOP_INSET_FRAC;
    let ink_h = (cap + leading * face::STACKED_DIGIT_BOTTOM_CUSHION_FRAC).min(hh);
    for mark in h_marks.iter_mut().chain(m_marks.iter_mut()) {
        if let MarkKind::Text { y, h, .. } = &mut mark.kind {
            *y -= inset;
            *h = ink_h;
        }
        mark.trim_top = inset;
    }
    // The colon's two discs (horizontal only), drawn after the
    // digits: no overlap remains to weave over, and the accent
    // dots read as the time's own punctuation.
    let mut colon: Vec<Mark> = Vec::new();
    let block_w = if spec.horizontal {
        // One row: the minutes follow the hours past a wider break
        // (see [`face::STACKED_GROUP_BREAK_FRAC`]); `align` has no
        // wider block to shift the single row within.
        let last_hour_w = match h_marks.last().map(|mark| &mark.kind) {
            Some(MarkKind::Text { w, .. }) => *w,
            _ => 0.0,
        };
        let minutes_x = if h_marks.is_empty() || m_marks.is_empty() {
            hw
        } else {
            hw - last_hour_w + last_hour_w * face::STACKED_GROUP_BREAK_FRAC
        };
        if !h_marks.is_empty() && !m_marks.is_empty() {
            // Centred in the break between the two groups' boxes:
            // the break's box gap (≈0.55 × a digit width) minus the
            // dots' diameter leaves an empty channel on both sides.
            let cx = (hw + minutes_x) / 2.0;
            let r = spec.digits.size * face::STACKED_COLON_DOT_FRAC;
            let ink_top = -inset + leading * face::STACKED_DIGIT_INK_TOP_FRAC;
            for frac in [face::STACKED_COLON_UPPER_FRAC, 1.0 - face::STACKED_COLON_UPPER_FRAC] {
                colon.push(Mark::new(MarkKind::Disc { c: (cx, ink_top + cap * frac), r }, InkRole::Accent));
            }
        }
        for mark in &mut m_marks {
            mark.shift(minutes_x, 0.0);
        }
        minutes_x + mw
    } else {
        let top = hh * spec.line;
        let block_w = hw.max(mw);
        for mark in &mut h_marks {
            mark.shift((block_w - hw) * align, 0.0);
        }
        for mark in &mut m_marks {
            mark.shift((block_w - mw) * align, top);
        }
        block_w
    };
    let rows = vec![h_marks, m_marks];
    let mut marks = Vec::new();
    if spec.weave {
        for even in [true, false] {
            for row in &rows {
                for mark in row {
                    if (mark.ink == spec.even) == even {
                        marks.push(mark.clone());
                    }
                }
            }
        }
    } else {
        marks.extend(rows.into_iter().flatten());
    }
    marks.extend(colon);
    // Seconds (live) or the AM/PM marker beside the hours.
    let sup = if c.seconds { Some((s.seconds.clone(), true)) } else { s.meridiem.clone().map(|t| (t, false)) };
    if let Some((text, live)) = sup {
        let (w, h) = m.measure(&text, &spec.small);
        // Seconds keep a fixed box (tabular digits): "00" wide.
        let w = if live { m.measure("00", &spec.small).0.max(w) } else { w };
        let x = if rtl { -spec.gap - w } else { block_w + spec.gap };
        // The superscript is not trimmed, but its place must follow
        // the digits' painted shift: `normalize` adds one inset back
        // to every mark (the digits' shifted top is the minimum),
        // so it moves up two insets here to land one inset above its
        // old place — the same shift the digits' paint takes, glyphs
        // keeping their relative places. Its bounds move with its
        // paint, so a live seconds plane stays aligned. (The inset
        // is below the superscript's drop in these faces, so its box
        // still starts below the hours' trimmed top.)
        let mut mark = Mark::new(MarkKind::Text { text, style: spec.small.clone(), x, y: hh * spec.small_drop - 2.0 * inset, w, h }, InkRole::Accent);
        mark.live = live;
        marks.push(mark);
    }
    marks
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
            // Two tones in a checkerboard by place: the even places take
            // the always-dark ink (the theme ink again when a colour is
            // chosen, as on the other two-tone faces), the odd places a
            // pale pastel of the accent. The pair reads in both themes,
            // and the accent still reaches the middle of the face.
            let dark = if c.look.tone == Tone::Auto { InkRole::Dark } else { InkRole::Fg };
            marks.extend(stacked_digits(c, s, align, rtl, m, &StackedDigits {
                digits: rounded(style(role, px(CLASSIC_DIGITS), HEAVY), c.face_options.rounded()),
                small: style(role, px(CLASSIC_SMALL), SEMIBOLD),
                line: CLASSIC_LINE,
                step: CLASSIC_DIGIT_STEP,
                gap: px(CLASSIC_GAP),
                small_drop: CLASSIC_SMALL_DROP,
                even: dark,
                odd: InkRole::Pastel(0),
                weave: false,
                cut: true,
                horizontal: c.face_options.horizontal,
            }));
        }
        ClockFace::Headline => {
            // Bare stacked digits (no plate in the preset): the hours
            // over the minutes with no colon (or, horizontal, one
            // row with an accent colon), no date, woven so the odd
            // tone lies over its even neighbours.
            // Even places take the foreground ink and odd places (and
            // the superscript) the accent: unframed, both automatic
            // colours are sampled against the wallpaper behind the
            // widget (`inks_for`), so each reads over any wallpaper in
            // either theme, where Classic's always-dark/always-pale
            // pair can vanish against a like-toned wall.
            marks.extend(stacked_digits(c, s, align, rtl, m, &StackedDigits {
                digits: rounded(style(role, px(HEADLINE_DIGITS), BLACK), c.face_options.rounded()),
                small: style(role, px(HEADLINE_SMALL), SEMIBOLD),
                line: HEADLINE_LINE,
                step: HEADLINE_DIGIT_STEP,
                gap: px(HEADLINE_GAP),
                small_drop: HEADLINE_SMALL_DROP,
                even: InkRole::Fg,
                odd: InkRole::Accent,
                weave: true,
                cut: true,
                horizontal: c.face_options.horizontal,
            }));
        }
        ClockFace::Ring => {
            let (r, w) = (px(RING_R), px(RING_W));
            marks.extend(ring_face(c, s, k, role, (r + w, r + w), r, w, m));
        }
        ClockFace::Minimal => {
            // The tonal pill: the date over a huge black time, the
            // percent under it as one quiet accent line, centred as one
            // stack (the generic plate — the preset's stadium — makes
            // the pill). An explicit alignment still moves the stack
            // within its box.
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
            lines.push(line(vec![run(&s.time, style(role, px(MIN_TIME), BLACK), InkRole::Fg)], 0.0, 0.0, rtl, m));
            if c.percent {
                // The one accent moment in the pill, kept quiet: the
                // date's size but a lighter weight, dimmed like it.
                let ps = tracked(style(role, px(MIN_PERCENT), MEDIUM), MIN_TRACKING);
                lines.push(line(vec![Run { opacity: DIM, ..run(&s.percent, ps, InkRole::Accent) }], 0.0, 0.0, rtl, m));
            }
            marks.extend(stack(lines, px(MIN_GAP * MIN_TIME), align));
        }
        ClockFace::Analog => marks.extend(super::faces::analog_face(c, s, k, role, align, m)),
        ClockFace::Shape => marks.extend(super::faces::shape_face(c, s, k, m)),
        ClockFace::DotMatrix => marks.extend(super::faces::matrix_face(c, s, k, align, m)),
        ClockFace::Boxes => marks.extend(super::faces::boxes_face(c, s, k, m)),
        ClockFace::Hud => marks.extend(super::faces::hud_face(c, s, k, rtl, m)),
        ClockFace::Numerals => marks.extend(super::faces::numerals_face(c, s, k, m)),
    }
    let mut comp = Composition { marks, ..Composition::default() };
    comp.normalize();
    comp
}

/// The ring face: a tonal disc (the theme's surface container) holding
/// a faint track, the hour's or day's progress as a thick wavy accent
/// line (Material 3 Expressive's wavy circular indicator) and the hero
/// time inside, with the date under the disc when it is on. Automatic
/// ink on the disc is the container pair ([`InkRole::OnContainer`]); a
/// chosen colour puts the time on the foreground ink instead, as on the
/// filled analog dial. The disc is [`InkRole::Container`], the same
/// tone the preset's plate samples automatic ink against, so time,
/// track and progress read on it in both themes.
#[allow(clippy::too_many_arguments)]
pub fn ring_face(c: &ClockWidget, s: &ClockStrings, k: f32, role: FontRole, centre: (f32, f32), r: f32, w: f32, m: &mut dyn Measure) -> Vec<Mark> {
    use face::*;
    let px = |v: f32| v * k;
    let frac = match c.ring_progress {
        RingProgress::Hour => s.hour_fraction,
        RingProgress::Day => s.day_fraction,
    }
    .clamp(0.0, 1.0);
    let mut marks = vec![Mark::new(MarkKind::Disc { c: centre, r: r + w }, InkRole::Container).flat()];
    marks.push(Mark::new(MarkKind::Arc { c: centre, r, width: w, start: -FRAC_PI_2, sweep: TAU }, InkRole::OnContainer).dim(RING_TRACK_ALPHA));
    if frac > 0.0 {
        // The wavy progress: points round the circle from 12 o'clock,
        // the radius swinging a little as the angle advances, so the
        // line waves along its own path. Round caps and joins (the
        // stroke painter's) keep its ends soft.
        let sweep = TAU * frac;
        let steps = ((sweep / TAU * RING_STEPS_PER_TURN).ceil() as usize).max(8);
        let amp = w * RING_WAVE_AMP_FRAC;
        let pts: Vec<(f32, f32)> = (0..=steps)
            .map(|i| {
                let travelled = sweep * i as f32 / steps as f32;
                let a = -FRAC_PI_2 + travelled;
                let rr = r + amp * (travelled * RING_WAVES).sin();
                (centre.0 + rr * a.cos(), centre.1 + rr * a.sin())
            })
            .collect();
        marks.push(Mark::new(MarkKind::Polyline { pts, width: w }, InkRole::Accent));
    }
    let ink = if c.look.tone == Tone::Auto { InkRole::OnContainer } else { InkRole::Fg };
    let ts = style(role, px(RING_TIME), BOLD);
    let (tw, th) = m.measure(&s.time, &ts);
    marks.push(Mark::new(MarkKind::Text { text: s.time.clone(), style: ts, x: centre.0 - tw / 2.0, y: centre.1 - th / 2.0, w: tw, h: th }, ink));
    if c.date {
        let ds = style(role, px(RING_DATE), MEDIUM);
        let date = if s.day_month.is_empty() { s.weekday.clone() } else { format!("{}{SEPARATOR}{}", s.weekday, s.day_month) };
        let (dw, dh) = m.measure(&date, &ds);
        marks.push(Mark::new(MarkKind::Text { text: date, style: ds, x: centre.0 - dw / 2.0, y: centre.1 + r + w + px(RING_DATE_GAP), w: dw, h: dh }, InkRole::Fg).dim(DIM));
    }
    marks
}

/// Puts `look`'s plate, outline, header and chrome around `comp` (see
/// [`super::frame`]).
pub fn with_plate(comp: Composition, look: &mandara_config::desktop_widgets::Look, k: f32, align: f32, m: &mut dyn Measure) -> Composition {
    super::frame::frame(comp, look, k, align, m)
}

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
    /// Humidity as written (`58%`), empty when hidden.
    pub humidity: String,
    /// Wind as written (`12 km/h`), empty when hidden.
    pub wind: String,
    /// Forecast days: weekday, icon, `27° / 18°`.
    pub days: Vec<(String, &'static str, String)>,
    pub rtl: bool,
}

mod weather {
    /// The hero condition icon, centred over the temperature.
    pub const ICON: f32 = 72.0;
    /// The hero temperature.
    pub const TEMP: f32 = 84.0;
    /// The place name in the hero's second pane.
    pub const PLACE: f32 = 28.0;
    /// The condition in sentence case under the place.
    pub const CONDITION: f32 = 24.0;
    /// The humidity and wind values at the pane's foot.
    pub const DETAIL: f32 = 20.0;
    /// The droplet and wind glyphs before their values.
    pub const DETAIL_ICON: f32 = 22.0;
    /// The card's corners: Material 3 Expressive's extra-large shape.
    pub const RADIUS: f32 = 28.0;
    /// Air between a pane's edge and what sits in it.
    pub const PAD_X: f32 = 24.0;
    /// Air between the card's edge and its top and bottom lines.
    pub const PAD_Y: f32 = 20.0;
    /// Air between the hero icon and the temperature under it.
    pub const ICON_TEMP_GAP: f32 = 12.0;
    /// Air between the place and the condition under it.
    pub const PLACE_GAP: f32 = 6.0;
    /// Least air between the condition block and the humidity and wind
    /// row pinned to the pane's foot; a taller first pane stretches it.
    pub const DETAIL_GAP: f32 = 16.0;
    /// A detail icon to the value beside it.
    pub const DETAIL_ICON_GAP: f32 = 6.0;
    /// Between the humidity group and the wind group.
    pub const DETAIL_GROUP_GAP: f32 = 20.0;
    /// Opacity of the humidity and wind row on its pane.
    pub const DETAIL_ALPHA: f32 = 0.8;
    /// Widest temperature before it shrinks to fit its pane, reference px.
    pub const TEMP_MAX_W: f32 = 240.0;
    /// Widest place, condition or detail value before it shrinks to fit
    /// its pane, reference px.
    pub const INFO_MAX_W: f32 = 320.0;
    pub const GAP: f32 = 18.0;
    pub const COMPACT_ICON: f32 = 40.0;
    pub const COMPACT_TEMP: f32 = 40.0;
    pub const COMPACT_TEXT: f32 = 22.0;
}

pub fn weather_widget(w: &mandara_config::desktop_widgets::WeatherWidget, s: &WeatherStrings, k: f32, _align: f32, m: &mut dyn Measure) -> Composition {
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
            // Two panes under one rounded card, split by a straight seam
            // with no divider or gap: the temperature pane (the bar's
            // surface tone) holds the centred icon over the big
            // temperature, the dark pane holds the bold place over
            // the condition in sentence case, with the humidity and
            // wind row pinned to its foot. Missing parts (no place, no
            // details) simply leave their line out. Automatic keeps the
            // ink that reads on each pane; a chosen colour puts the
            // text on the foreground ink instead, and the accent still
            // reaches the condition icon.
            let auto = w.look.tone == Tone::Auto;
            let temp_ink = if auto { InkRole::OnContainer } else { InkRole::Fg };
            let info_ink = if auto { InkRole::OnDark } else { InkRole::Fg };
            let pad_x = px(PAD_X);
            let pad_y = px(PAD_Y);
            let icon = px(ICON);
            let temp_style = style(role, px(TEMP), face::BOLD);
            let (temp_style, (tw, th)) = if s.temp.is_empty() { (temp_style, (0.0, 0.0)) } else { fitted(&s.temp, temp_style, px(TEMP_MAX_W), m) };
            let left_w = tw.max(icon) + 2.0 * pad_x;
            let left_h = icon + if s.temp.is_empty() { 0.0 } else { px(ICON_TEMP_GAP) + th };
            let place_style = style(role, px(PLACE), face::BOLD);
            let (place_style, (pw, ph)) = if s.place.is_empty() { (place_style, (0.0, 0.0)) } else { fitted(&s.place, place_style, px(INFO_MAX_W), m) };
            let cond_style = style(role, px(CONDITION), face::REGULAR);
            let (cond_style, (cw, ch)) = if s.condition.is_empty() { (cond_style, (0.0, 0.0)) } else { fitted(&s.condition, cond_style, px(INFO_MAX_W), m) };
            // The humidity and wind groups, in reading order.
            let detail_icon = px(DETAIL_ICON);
            let detail_style = style(role, px(DETAIL), face::MEDIUM);
            let group_w = |vw: f32| detail_icon + px(DETAIL_ICON_GAP) + vw;
            let mut groups: Vec<(&'static str, String, TextStyle, f32, f32)> = Vec::new();
            for (name, value) in [("droplet", &s.humidity), ("wind", &s.wind)] {
                if value.is_empty() {
                    continue;
                }
                let (value_style, (vw, vh)) = fitted(value, detail_style.clone(), px(INFO_MAX_W), m);
                groups.push((name, value.clone(), value_style, vw, vh));
            }
            let row_w: f32 = groups.iter().map(|g| group_w(g.3)).sum::<f32>() + px(DETAIL_GROUP_GAP) * groups.len().saturating_sub(1) as f32;
            let row_h = groups.iter().map(|g| detail_icon.max(g.4)).fold(0.0, f32::max);
            let right_w = pw.max(cw).max(row_w) + 2.0 * pad_x;
            let total_w = left_w + right_w;
            let top_h = ph + ch + if !s.place.is_empty() && !s.condition.is_empty() { px(PLACE_GAP) } else { 0.0 };
            let info_h = top_h + if row_h > 0.0 { (if top_h > 0.0 { px(DETAIL_GAP) } else { 0.0 }) + row_h } else { 0.0 };
            let content_h = left_h.max(info_h);
            let card_h = content_h + 2.0 * pad_y;
            let radius = px(RADIUS).min(card_h / 2.0);
            // The temperature pane sits at the reading-start side.
            let temp_x = if s.rtl { total_w - left_w } else { 0.0 };
            let info_x = if s.rtl { 0.0 } else { left_w };
            let seam = if s.rtl { temp_x } else { temp_x + left_w };
            // The whole card in the dark tone first, then the
            // temperature pane over it and a square strip along the
            // seam, so the seam stays straight while the card's outer
            // corners keep their round.
            marks.push(Mark::new(MarkKind::Rect { x: 0.0, y: 0.0, w: total_w, h: card_h, radius, width: 0.0 }, InkRole::Dark).flat());
            marks.push(Mark::new(MarkKind::Rect { x: temp_x, y: 0.0, w: left_w, h: card_h, radius, width: 0.0 }, InkRole::Container).flat());
            let strip_w = radius.min(left_w);
            let strip_x = if s.rtl { seam } else { seam - strip_w };
            marks.push(Mark::new(MarkKind::Rect { x: strip_x, y: 0.0, w: strip_w, h: card_h, radius: 0.0, width: 0.0 }, InkRole::Container).flat());
            // The temperature pane: icon over temperature, centred.
            let left_y = pad_y + (content_h - left_h) / 2.0;
            marks.push(Mark::new(MarkKind::Icon { name: s.icon, x: temp_x + (left_w - icon) / 2.0, y: left_y, size: icon }, InkRole::Accent));
            if !s.temp.is_empty() {
                marks.push(Mark::new(MarkKind::Text { text: s.temp.clone(), style: temp_style, x: temp_x + (left_w - tw) / 2.0, y: left_y + icon + px(ICON_TEMP_GAP), w: tw, h: th }, temp_ink));
            }
            // The dark pane, start-aligned in its reading direction.
            let start_x = |w: f32| if s.rtl { info_x + right_w - pad_x - w } else { info_x + pad_x };
            let mut iy = pad_y;
            if !s.place.is_empty() {
                marks.push(Mark::new(MarkKind::Text { text: s.place.clone(), style: place_style, x: start_x(pw), y: iy, w: pw, h: ph }, info_ink));
                iy += ph;
                if !s.condition.is_empty() {
                    iy += px(PLACE_GAP);
                }
            }
            if !s.condition.is_empty() {
                marks.push(Mark::new(MarkKind::Text { text: s.condition.clone(), style: cond_style, x: start_x(cw), y: iy, w: cw, h: ch }, info_ink).dim(face::DIM));
            }
            if !groups.is_empty() {
                let row_y = card_h - pad_y - row_h;
                let mut order: Vec<usize> = (0..groups.len()).collect();
                if s.rtl {
                    order.reverse();
                }
                let mut gx = start_x(row_w);
                let total = order.len();
                for (n, idx) in order.into_iter().enumerate() {
                    let (name, text, value_style, vw, vh) = &groups[idx];
                    let (icon_x, value_x) = if s.rtl { (gx + vw + px(DETAIL_ICON_GAP), gx) } else { (gx, gx + detail_icon + px(DETAIL_ICON_GAP)) };
                    marks.push(Mark::new(MarkKind::Icon { name, x: icon_x, y: row_y + (row_h - detail_icon) / 2.0, size: detail_icon }, info_ink).dim(DETAIL_ALPHA));
                    marks.push(Mark::new(MarkKind::Text { text: text.clone(), style: value_style.clone(), x: value_x, y: row_y + (row_h - vh) / 2.0, w: *vw, h: *vh }, info_ink).dim(DETAIL_ALPHA));
                    gx += group_w(*vw) + if n + 1 < total { px(DETAIL_GROUP_GAP) } else { 0.0 };
                }
            }
        }
    }
    let mut comp = Composition { marks, ..Composition::default() };
    comp.normalize();
    comp
}

/// One city of the world clock.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CityLine {
    pub name: String,
    pub time: String,
    /// `+2 h · Tomorrow`, empty when hidden or the same.
    pub note: String,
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
    // Automatic keeps the ink that reads on the card's own plate; a chosen
    // colour puts the text on the foreground ink instead.
    let ink = if w.look.tone == Tone::Auto { InkRole::OnPlate } else { InkRole::Fg };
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
    marks.push(Mark::new(MarkKind::Text { text: title.to_string(), style: title_style, x: start_x(title_w), y: pad + (header_h - title_h) / 2.0, w: title_w, h: title_h }, ink));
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
            marks.push(Mark::new(MarkKind::Text { text: name, style: label_style.clone(), x: x + (col_w - r.name_w) / 2.0, y, w: r.name_w, h: r.name_h }, ink).dim(face::DIM));
            marks.push(Mark::new(MarkKind::Text { text: c.time.clone(), style: time_style.clone(), x: x + (col_w - r.time_w) / 2.0, y: y + r.name_h + px(NOTE_GAP), w: r.time_w, h: r.time_h }, ink).dim(if c.night { face::DIM } else { 1.0 }));
            if r.note_h > 0.0 {
                marks.push(Mark::new(MarkKind::Text { text: c.note.clone(), style: note_style.clone(), x: x + (col_w - r.note_w) / 2.0, y: y + r.name_h + r.time_h + 2.0 * px(NOTE_GAP), w: r.note_w, h: r.note_h }, ink).dim(face::DIM));
            }
            x += col_w + px(COL_GAP);
        }
    } else {
        for (c, r) in shown.iter().zip(&measured) {
            let row_h = r.time_h.max(r.block_h(k));
            let block_h = r.block_h(k);
            let name_y = y + (row_h - block_h) / 2.0;
            marks.push(Mark::new(MarkKind::Text { text: c.name.clone(), style: city_style.clone(), x: start_x(r.name_w), y: name_y, w: r.name_w, h: r.name_h }, ink));
            if r.note_h > 0.0 {
                marks.push(Mark::new(MarkKind::Text { text: c.note.clone(), style: note_style.clone(), x: start_x(r.note_w), y: name_y + r.name_h + px(NOTE_GAP), w: r.note_w, h: r.note_h }, ink).dim(face::DIM));
            }
            marks.push(Mark::new(MarkKind::Text { text: c.time.clone(), style: time_style.clone(), x: end_x(r.time_w), y: y + (row_h - r.time_h) / 2.0, w: r.time_w, h: r.time_h }, ink).dim(if c.night { face::DIM } else { 1.0 }));
            y += row_h + px(ROW_GAP);
        }
    }
    Composition::with_hits(marks, hits)
}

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
    // Automatic keeps the ink that reads on the tonal tiles; a chosen
    // colour puts their text on the foreground ink instead.
    let ink = if c.look.tone == Tone::Auto { InkRole::OnContainer } else { InkRole::Fg };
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
            out.push(Mark::new(MarkKind::Text { text: t.big.clone(), style: big_style, x: x + (tw - bw) / 2.0, y: top, w: bw, h: bh }, ink));
            out.push(Mark::new(MarkKind::Text { text: label, style: label_style, x: x + (tw - lw) / 2.0, y: top + bh + px(INNER_GAP), w: lw, h: lh }, ink).dim(face::DIM));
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
            assert_eq!(c.marks[2].opacity, face::DIM, "the percent is the quiet line");
            // The time is the one hero: the black weight at the huge size.
            let time = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "12:35")).expect("the time");
            assert!(matches!(&time.kind, MarkKind::Text { style, .. } if style.weight == face::BLACK && style.size == face::MIN_TIME), "hero time: {:?}", time.kind);
            assert_eq!(time.ink, InkRole::Fg, "the time takes the foreground ink on the pill");
        }
        // The preset's stadium plate is drawn around the stack in the
        // real layout (Minimal takes the generic plate now): framed by
        // `lay_out`, not suppressed as an own face.
        let preset = crate::desktop_plugins::clock_preset(ClockFace::Minimal);
        assert!(!preset.face.own_face(), "minimal is no own face");
        let framed = with_plate(clock(&preset, &strings(), 1.0, 0.0, false, &mut Fixed), &preset.look, 1.0, 0.0, &mut Fixed);
        assert!(framed.marks.iter().any(|m| matches!(m.kind, MarkKind::Plate { shape: Shape::Stadium, .. })), "the stadium pill is drawn");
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
    fn the_classic_clock_stacks_interlocked_digits_in_two_tones() {
        use mandara_config::desktop_widgets::Look;
        // Fixed at k=1: a digit is 0.6 * 230 wide and 1.2 * 230 tall
        // measured, but its mark's box is trimmed to its ink: cap
        // plus the bottom cushion tall, painted one top inset up.
        let digit_w = 230.0 * 0.6;
        let line_h = 230.0 * 1.2;
        let cap = 230.0 * face::STACKED_DIGIT_CAP_FRAC;
        let leading = line_h - cap;
        let inset = leading * face::STACKED_DIGIT_TOP_INSET_FRAC;
        let ink_h = cap + leading * face::STACKED_DIGIT_BOTTOM_CUSHION_FRAC;
        // The bottom-only trim's box (18a5f830: cap + its 0.55 inset).
        let prev_ink_h = cap + leading * 0.55;
        let plain = widget(ClockFace::Classic);
        let s = ClockStrings { hours: "10".into(), minutes: "22".into(), meridiem: None, ..strings() };
        let c = clock(&plain, &s, 1.0, 0.0, false, &mut Fixed);
        let marks: Vec<(&String, InkRole, (f32, f32, f32, f32), f32)> = c
            .marks
            .iter()
            .map(|m| {
                let (text, b) = match &m.kind {
                    MarkKind::Text { text, .. } => (text, m.bounds()),
                    _ => panic!("digits only: {:?}", m.kind),
                };
                (text, m.ink, b, m.trim_top)
            })
            .collect();
        // One mark per digit, its text its own, in reading order.
        assert_eq!(marks.iter().map(|(t, _, _, _)| t.as_str()).collect::<Vec<_>>(), ["1", "0", "2", "2"]);
        // The checkerboard: dark, pale, pale, dark by place.
        assert_eq!(marks.iter().map(|(_, ink, _, _)| *ink).collect::<Vec<_>>(), [InkRole::Dark, InkRole::Pastel(0), InkRole::Pastel(0), InkRole::Dark]);
        // The cut: even places are the back tone, odd places the front
        // tone that knocks them out, and the digits carry the face's
        // roundness setting.
        for m in &c.marks {
            match (&m.kind, m.cut) {
                (MarkKind::Text { style, .. }, Cut::Back) => assert_eq!(style.roundness, plain.face_options.rounded(), "back digit rounded: {:?}", m.kind),
                (MarkKind::Text { style, .. }, Cut::Front { cut_gap }) => {
                    assert_eq!(style.roundness, plain.face_options.rounded(), "front digit rounded: {:?}", m.kind);
                    assert!((cut_gap - style.size * face::STACKED_CUT_GAP_FRAC).abs() < 0.01, "cut gap: {cut_gap}");
                }
                other => panic!("stacked digit cut: {other:?}"),
            }
        }
        assert_eq!(c.marks.iter().filter(|m| m.cut == Cut::Back).count(), 2, "two back digits: {:?}", c.marks);
        assert_eq!(c.marks.iter().filter(|m| matches!(m.cut, Cut::Front { .. })).count(), 2, "two front digits: {:?}", c.marks);
        // The step tucks: the second digit starts inside the first's
        // box width (boxes and ink overlap a little, and the cut
        // separates the ink again), and the block is the steps plus
        // the last full width.
        let step = digit_w * face::CLASSIC_DIGIT_STEP;
        assert!((marks[1].2.0 - step).abs() < 0.01, "step: {:?}", marks[1].2);
        assert!((c.size.0 - (step + digit_w)).abs() < 0.01, "block width: {:?}", c.size);
        assert!(marks[1].2.0 < marks[0].2.2, "digit boxes tuck horizontally");
        // The rows overlap: the minutes top sits above the hours bottom.
        // The separation is still measured from the full line height,
        // but each digit box is only cap+cushion tall and every digit
        // carries the top inset as its paint trim, so the whole
        // composition is the ink height — the box hugs the ink at the
        // top too instead of two full line boxes. Post-normalize the
        // minutes top is the row separation itself: both rows moved
        // up one inset before `normalize`, which adds that inset
        // back, and the paint trim then lifts the glyphs one inset
        // above their marks (draw tops `y - trim_top` keep the same
        // separation, `-inset` and `top - inset`).
        let top = line_h * face::CLASSIC_LINE;
        assert!((marks[0].2.1).abs() < 0.01, "hours top at the box top: {:?}", marks[0].2);
        assert!((marks[2].2.1 - top).abs() < 0.01, "minutes top: {:?}", marks[2].2);
        assert!(marks.iter().all(|m| (m.3 - inset).abs() < 0.01), "every digit carries the top inset: {:?}", marks.iter().map(|m| m.3).collect::<Vec<_>>());
        assert!(((marks[2].2.1 - marks[2].3) - (marks[0].2.1 - marks[0].3) - top).abs() < 0.01, "painted rows keep their separation: {:?}", marks.iter().map(|m| (m.2.1, m.3)).collect::<Vec<_>>());
        assert!(marks.iter().all(|(_, _, b, _)| (b.3 - b.1 - ink_h).abs() < 0.01), "digit boxes trimmed to ink: {:?}", marks.iter().map(|m| m.2).collect::<Vec<_>>());
        assert!((c.size.1 - (top + ink_h)).abs() < 0.01, "trimmed height: {:?}", c.size);
        assert!(c.size.1 < top + prev_ink_h, "shorter than the bottom-only trim: {:?} vs {}", c.size, top + prev_ink_h);
        assert!(c.size.1 < line_h * (1.0 + face::CLASSIC_LINE), "shorter than the line-box stack: {:?}", c.size);
        // The rows' ink overlaps by design (the cut separates it
        // again): minutes ink starts above the hours ink ends, and
        // the painted overlap (cap less the row separation) is about
        // a tenth of the cap, so the front contour has ink to cut.
        assert!(marks[2].2.1 < marks[0].2.3, "ink boxes overlap: {:?}", marks.iter().map(|m| m.2).collect::<Vec<_>>());
        let ink_channel = (marks[2].2.1 - marks[2].3) - (marks[0].2.1 - marks[0].3 + cap);
        assert!((ink_channel - (top - cap)).abs() < 0.01 && ink_channel < -cap * 0.1, "painted ink overlap: {ink_channel}");
        assert!(inside(&c));
        // At k=2 and right to left everything still fits, the digit
        // order is unchanged, and the superscript flips to the left.
        let rtl_strings = ClockStrings { meridiem: Some("AM".into()), ..s.clone() };
        let rtl = clock(&plain, &rtl_strings, 2.0, 0.0, true, &mut Fixed);
        assert!(inside(&rtl), "rtl k=2: {:?}", rtl.size);
        let rtl_texts: Vec<&str> = rtl
            .marks
            .iter()
            .filter_map(|m| match &m.kind {
                MarkKind::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(rtl_texts, ["1", "0", "2", "2", "AM"]);
        let sup = rtl.marks.last().expect("the superscript");
        assert_eq!(sup.ink, InkRole::Accent);
        assert!(!sup.live);
        assert!(sup.bounds().0 < rtl.marks[0].bounds().0, "rtl superscript leads: {:?} vs {:?}", sup.bounds(), rtl.marks[0].bounds());
        // The superscript is untrimmed but follows the digits' paint
        // shift: post-normalize its top is its drop less one inset
        // (at k=2), still below the hours' top and clear of the foot.
        assert_eq!(sup.trim_top, 0.0, "the superscript carries no trim");
        assert!(rtl.marks[..4].iter().all(|m| (m.trim_top - inset * 2.0).abs() < 0.01), "digits trimmed at k=2: {:?}", rtl.marks[..4].iter().map(|m| m.trim_top).collect::<Vec<_>>());
        let sup_top = line_h * 2.0 * face::CLASSIC_SMALL_DROP - inset * 2.0;
        assert!((sup.bounds().1 - sup_top).abs() < 0.01, "superscript top follows the trim: {:?} vs {sup_top}", sup.bounds());
        assert!(sup.bounds().3 < rtl.size.1, "superscript clear of the trimmed foot: {:?} vs {:?}", sup.bounds(), rtl.size);
        // A one-digit hour (12-hour mornings) does not move the block:
        // the minutes row is already the wider one.
        let nine = ClockStrings { hours: "9".into(), ..s.clone() };
        let morning = clock(&plain, &nine, 1.0, 0.0, false, &mut Fixed);
        assert_eq!(morning.marks.len(), 3, "one hour digit over two minute digits");
        assert_eq!(morning.marks[0].ink, InkRole::Dark);
        assert!((morning.size.0 - c.size.0).abs() < 0.01, "block width holds: {:?} vs {:?}", morning.size, c.size);
        // Alignment still shifts the short row within the wider block.
        let end = clock(&plain, &nine, 1.0, 1.0, false, &mut Fixed);
        assert!((end.marks[0].bounds().0 - (step + digit_w - digit_w)).abs() < 0.01, "end-aligned hour: {:?}", end.marks[0].bounds());
        // Seconds, when on, keep their live fixed box beside the hours
        // and take the superscript's place, in the accent.
        let ticking = ClockWidget { face: ClockFace::Classic, seconds: true, ..Default::default() };
        let with_seconds = ClockStrings { meridiem: Some("AM".into()), seconds: "07".into(), ..s.clone() };
        let secs = clock(&ticking, &with_seconds, 1.0, 0.0, false, &mut Fixed);
        assert!(inside(&secs));
        let live: Vec<&Mark> = secs.marks.iter().filter(|m| m.live).collect();
        assert_eq!(live.len(), 1, "only the seconds plane is live");
        assert_eq!(live[0].ink, InkRole::Accent);
        let (text, w) = match &live[0].kind {
            MarkKind::Text { text, w, .. } => (text.as_str(), *w),
            _ => panic!("seconds text"),
        };
        assert_eq!(text, "07");
        assert!((w - 46.0 * 0.6 * 2.0).abs() < 0.01, "the fixed \"00\" box: {w}");
        assert!(live[0].bounds().0 >= step + digit_w, "seconds beside the block: {:?}", live[0].bounds());
        assert_eq!(live[0].trim_top, 0.0, "seconds beside the digits carry no trim");
        assert!((live[0].bounds().1 - (line_h * face::CLASSIC_SMALL_DROP - inset)).abs() < 0.01, "seconds top follows the trim: {:?}", live[0].bounds());
        assert!(secs.marks.iter().filter(|m| !m.live).all(|m| (m.trim_top - inset).abs() < 0.01), "digits trimmed beside live seconds");
        // The live plane's bounds stay inside the trimmed box.
        let lb = secs.bounds(true).expect("live seconds bounds");
        assert!(lb.0 >= 0.0 && lb.1 >= 0.0 && lb.2 <= secs.size.0 + 0.01 && lb.3 <= secs.size.1 + 0.01, "live plane inside the box: {lb:?} vs {:?}", secs.size);
        assert!(!secs.marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "AM")), "no meridiem beside seconds");
        // A chosen colour takes the even places onto the foreground ink
        // (the two-tone faces' rule); the pale places keep the accent's
        // pastel, so the accent still reaches the face.
        let chosen = ClockWidget { face: ClockFace::Classic, look: Look { tone: Tone::Accent, ..Default::default() }, ..Default::default() };
        let picked = clock(&chosen, &s, 1.0, 0.0, false, &mut Fixed);
        assert_eq!(picked.marks.iter().map(|m| m.ink).collect::<Vec<_>>(), [InkRole::Fg, InkRole::Pastel(0), InkRole::Pastel(0), InkRole::Fg]);
        // Every digit mark casts the widget's shadow.
        assert!(c.marks.iter().all(|m| m.casts), "per-digit marks cast");
    }

    #[test]
    fn the_stacked_headline_clock_weaves_two_tones_without_a_colon_or_date() {
        use mandara_config::desktop_widgets::Look;
        // Fixed at k=1: a digit is 0.6 * 208 wide and 1.2 * 208 tall
        // measured, but its mark's box is trimmed to its ink: cap
        // plus the bottom cushion tall, painted one top inset up.
        let digit_w = 208.0 * 0.6;
        let line_h = 208.0 * 1.2;
        let cap = 208.0 * face::STACKED_DIGIT_CAP_FRAC;
        let leading = line_h - cap;
        let inset = leading * face::STACKED_DIGIT_TOP_INSET_FRAC;
        let ink_h = cap + leading * face::STACKED_DIGIT_BOTTOM_CUSHION_FRAC;
        // The bottom-only trim's box (18a5f830: cap + its 0.55 inset).
        let prev_ink_h = cap + leading * 0.55;
        let plain = widget(ClockFace::Headline);
        let s = ClockStrings { hours: "10".into(), minutes: "23".into(), meridiem: None, ..strings() };
        let c = clock(&plain, &s, 1.0, 0.0, false, &mut Fixed);
        let texts: Vec<(&String, InkRole, (f32, f32, f32, f32), f32)> = c
            .marks
            .iter()
            .map(|m| {
                let (text, b) = match &m.kind {
                    MarkKind::Text { text, .. } => (text, m.bounds()),
                    _ => panic!("digits only: {:?}", m.kind),
                };
                (text, m.ink, b, m.trim_top)
            })
            .collect();
        // Exactly the four digits, in the woven draw order: the even
        // places first (`1` over `3`), then the odd places (`0`, `2`),
        // so the accent tone is drawn over its foreground neighbours,
        // and the cut knocks that ink out around it (below). No
        // colon, no date, no percent anywhere.
        assert_eq!(texts.iter().map(|(t, _, _, _)| t.as_str()).collect::<Vec<_>>(), ["1", "3", "0", "2"], "woven order: {:?}", texts);
        assert_eq!(texts.iter().map(|(_, ink, _, _)| *ink).collect::<Vec<_>>(), [InkRole::Fg, InkRole::Fg, InkRole::Accent, InkRole::Accent], "checkerboard by place");
        for (text, _, _, _) in &texts {
            assert_eq!(text.chars().count(), 1, "one mark per digit: {text:?}");
            assert!(!text.contains(':') && !text.contains('/') && !text.contains('%'), "no colon, date or percent: {text:?}");
        }
        assert!(c.marks.iter().all(|m| matches!(&m.kind, MarkKind::Text { style, .. } if style.size == face::HEADLINE_DIGITS && style.weight == face::BLACK)), "heavy stacked digits: {:?}", c.marks);
        assert!(c.marks.iter().all(|m| m.casts), "per-digit marks cast the preset's soft shadow");
        // The tuck: neighbours stepped inside the first digit's box
        // width, and the minutes row's box top still above the
        // hours' box bottom — boxes and ink both overlap, and the
        // cut separates the ink again.
        let one = texts.iter().find(|(t, _, _, _)| t.as_str() == "1").expect("the hour tens").2;
        let zero = texts.iter().find(|(t, _, _, _)| t.as_str() == "0").expect("the hour units").2;
        let two = texts.iter().find(|(t, _, _, _)| t.as_str() == "2").expect("the minute tens").2;
        let step = digit_w * face::HEADLINE_DIGIT_STEP;
        assert!((zero.0 - step).abs() < 0.01, "digit step: {zero:?}");
        assert!(zero.0 < one.2, "neighbours tuck into each other");
        let top = line_h * face::HEADLINE_LINE;
        assert!((one.1).abs() < 0.01, "hours top at the box top: {one:?}");
        assert!((two.1 - top).abs() < 0.01, "minutes top: {two:?}");
        // Each digit carries the top inset as its paint trim and its
        // box is cap+cushion tall (not the full line height), so the
        // composition is the ink height: post-normalize the minutes
        // top is the row separation (the uniform pre-normalize shift
        // is added back), and the painted draw tops keep it too.
        assert!(texts.iter().all(|t| (t.3 - inset).abs() < 0.01), "every digit carries the top inset: {:?}", texts.iter().map(|t| t.3).collect::<Vec<_>>());
        let two_trim = texts.iter().find(|(t, _, _, _)| t.as_str() == "2").expect("the minute tens").3;
        assert!(((two.1 - two_trim) - (one.1 - inset) - top).abs() < 0.01, "painted rows keep their separation: {two:?} trim {two_trim}");
        assert!(texts.iter().all(|(_, _, b, _)| (b.3 - b.1 - ink_h).abs() < 0.01), "digit boxes trimmed to ink: {:?}", texts.iter().map(|t| t.2).collect::<Vec<_>>());
        assert!((c.size.1 - (top + ink_h)).abs() < 0.01, "trimmed height: {:?}", c.size);
        assert!(c.size.1 < top + prev_ink_h, "shorter than the bottom-only trim: {:?} vs {}", c.size, top + prev_ink_h);
        assert!(c.size.1 < line_h * (1.0 + face::HEADLINE_LINE), "shorter than the line-box stack: {:?}", c.size);
        assert!(two.1 < one.3 && two.1 > one.1, "boxes overlap: {one:?} {two:?}");
        // The overlap: the painted ink (draw top plus the cap)
        // crosses between the rows by exactly the cap less the
        // separation — about a tenth of the cap in the painter's
        // 1.25 em-floor line (see [`face::HEADLINE_LINE`]), and the
        // cut knocks the back ink out along the front contour.
        let one_trim = texts.iter().find(|(t, _, _, _)| t.as_str() == "1").expect("the hour tens").3;
        let ink_channel = (two.1 - two_trim) - (one.1 - one_trim + cap);
        assert!((ink_channel - (top - cap)).abs() < 0.01 && ink_channel < -cap * 0.1, "painted ink overlap: {ink_channel}");
        assert!(inside(&c));
        // A chosen colour and a custom one both reach the even digits
        // through the foreground ink, as on Classic; the odd places
        // and the superscript keep the accent.
        for tone in [Tone::Accent, Tone::Custom] {
            let chosen = ClockWidget { face: ClockFace::Headline, look: Look { tone, custom_color: "#112233".into(), ..Default::default() }, ..Default::default() };
            let picked = clock(&chosen, &s, 1.0, 0.0, false, &mut Fixed);
            assert_eq!(picked.marks.iter().map(|m| m.ink).collect::<Vec<_>>(), [InkRole::Fg, InkRole::Fg, InkRole::Accent, InkRole::Accent], "{tone:?}");
        }
        // The preset is bare: no plate behind the woven digits (a
        // plate stays available in Studio, but the face is drawn
        // straight on the wallpaper, like Classic's).
        let preset = crate::desktop_plugins::clock_preset(ClockFace::Headline);
        assert_eq!(preset.look.plate, mandara_config::desktop_widgets::Plate::None, "the preset draws no plate");
        let framed = with_plate(clock(&preset, &s, 1.0, 0.0, false, &mut Fixed), &preset.look, 1.0, 0.0, &mut Fixed);
        assert!(!framed.marks.iter().any(|m| matches!(m.kind, MarkKind::Plate { .. })), "no plate mark behind the digits: {:?}", framed.marks[0]);
        assert!(inside(&framed), "digits inside their bounds: {:?}", framed.size);
        // Alignment still shifts the short row within the block.
        let nine = ClockStrings { hours: "9".into(), ..s.clone() };
        let start = clock(&plain, &nine, 1.0, 0.0, false, &mut Fixed);
        let end = clock(&plain, &nine, 1.0, 1.0, false, &mut Fixed);
        let hour_x = |comp: &Composition| comp.marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "9")).expect("the hour").bounds().0;
        assert!(hour_x(&start).abs() < 0.01, "start-aligned hour: {:?}", start.size);
        assert!((hour_x(&end) - step).abs() < 0.01, "end-aligned hour shifts by the block: {:?} vs {:?}", end.marks.iter().map(|m| m.bounds()).collect::<Vec<_>>(), end.size);
        // At k=2 and right to left everything still fits, the digit
        // order is unchanged, and the superscript flips to the left.
        let rtl_strings = ClockStrings { meridiem: Some("AM".into()), ..s.clone() };
        for k in [1.0, 2.0] {
            let rtl = clock(&plain, &rtl_strings, k, 0.0, true, &mut Fixed);
            assert!(inside(&rtl), "rtl k={k}: {:?}", rtl.size);
        }
        let rtl = clock(&plain, &rtl_strings, 2.0, 0.0, true, &mut Fixed);
        let rtl_texts: Vec<&str> = rtl.marks.iter().filter_map(|m| match &m.kind {
            MarkKind::Text { text, .. } => Some(text.as_str()),
            _ => None,
        }).collect();
        assert_eq!(rtl_texts, ["1", "3", "0", "2", "AM"]);
        let sup = rtl.marks.last().expect("the superscript");
        assert_eq!(sup.ink, InkRole::Accent);
        assert!(!sup.live);
        let first_digit = rtl.marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "1")).expect("the first digit");
        assert!(sup.bounds().0 < first_digit.bounds().0, "rtl superscript leads: {:?} vs {:?}", sup.bounds(), first_digit.bounds());
        // Untrimmed, but following the digits' paint shift: its top
        // is its drop less one inset (at k=2), clear of the foot.
        assert_eq!(sup.trim_top, 0.0, "the superscript carries no trim");
        assert!(rtl.marks[..4].iter().all(|m| (m.trim_top - inset * 2.0).abs() < 0.01), "digits trimmed at k=2: {:?}", rtl.marks[..4].iter().map(|m| m.trim_top).collect::<Vec<_>>());
        let sup_top = line_h * 2.0 * face::HEADLINE_SMALL_DROP - inset * 2.0;
        assert!((sup.bounds().1 - sup_top).abs() < 0.01, "superscript top follows the trim: {:?} vs {sup_top}", sup.bounds());
        assert!(sup.bounds().3 < rtl.size.1, "superscript clear of the trimmed foot: {:?} vs {:?}", sup.bounds(), rtl.size);
        // Seconds, when on, keep their live fixed box beside the hours
        // and take the superscript's place, in the accent.
        let ticking = ClockWidget { face: ClockFace::Headline, seconds: true, ..Default::default() };
        let with_seconds = ClockStrings { meridiem: Some("AM".into()), seconds: "07".into(), ..s.clone() };
        let secs = clock(&ticking, &with_seconds, 1.0, 0.0, false, &mut Fixed);
        assert!(inside(&secs));
        let live: Vec<&Mark> = secs.marks.iter().filter(|m| m.live).collect();
        assert_eq!(live.len(), 1, "only the seconds plane is live");
        assert_eq!(live[0].ink, InkRole::Accent);
        let (text, w) = match &live[0].kind {
            MarkKind::Text { text, w, .. } => (text.as_str(), *w),
            _ => panic!("seconds text"),
        };
        assert_eq!(text, "07");
        assert!((w - face::HEADLINE_SMALL * 0.6 * 2.0).abs() < 0.01, "the fixed \"00\" box: {w}");
        assert_eq!(live[0].trim_top, 0.0, "seconds beside the digits carry no trim");
        assert!((live[0].bounds().1 - (line_h * face::HEADLINE_SMALL_DROP - inset)).abs() < 0.01, "seconds top follows the trim: {:?}", live[0].bounds());
        assert!(secs.marks.iter().filter(|m| !m.live).all(|m| (m.trim_top - inset).abs() < 0.01), "digits trimmed beside live seconds");
        assert!(!secs.marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "AM")), "no meridiem beside seconds");
        // The live plane's bounds stay inside the trimmed box.
        let lb = secs.bounds(true).expect("live seconds bounds");
        assert!(lb.0 >= 0.0 && lb.1 >= 0.0 && lb.2 <= secs.size.0 + 0.01 && lb.3 <= secs.size.1 + 0.01, "live plane inside the box: {lb:?} vs {:?}", secs.size);
        // Without seconds on a 12-hour clock the superscript is the
        // meridiem and static; on a 24-hour clock there is none.
        let am = clock(&plain, &rtl_strings, 1.0, 0.0, false, &mut Fixed);
        assert!(am.bounds(true).is_none(), "the meridiem is not live");
        assert_eq!(am.marks.len(), 5, "four digits and the meridiem");
        assert_eq!(c.marks.len(), 4, "24-hour, no seconds: digits only");
        assert!(c.bounds(true).is_none());
    }

    #[test]
    fn the_stacked_clocks_lay_out_in_one_row_when_horizontal() {
        use mandara_config::desktop_widgets::FaceOptions;
        // Both stacked faces, one row: hours, accent colon discs,
        // minutes. Fixed at k=1 (and inside-bounds at k=2 below).
        for (face_kind, size, step_frac, gap_px, small_drop, small_px) in [
            (ClockFace::Headline, face::HEADLINE_DIGITS, face::HEADLINE_DIGIT_STEP, face::HEADLINE_GAP, face::HEADLINE_SMALL_DROP, face::HEADLINE_SMALL),
            (ClockFace::Classic, face::CLASSIC_DIGITS, face::CLASSIC_DIGIT_STEP, face::CLASSIC_GAP, face::CLASSIC_SMALL_DROP, face::CLASSIC_SMALL),
        ] {
            let plain = ClockWidget { face: face_kind, face_options: FaceOptions { horizontal: true, ..Default::default() }, ..Default::default() };
            let s = ClockStrings { hours: "10".into(), minutes: "23".into(), meridiem: None, ..strings() };
            let digit_w = size * 0.6;
            let line_h = size * 1.2;
            let cap = size * face::STACKED_DIGIT_CAP_FRAC;
            let leading = line_h - cap;
            let inset = leading * face::STACKED_DIGIT_TOP_INSET_FRAC;
            let ink_h = cap + leading * face::STACKED_DIGIT_BOTTOM_CUSHION_FRAC;
            let step = digit_w * step_frac;
            let hours_w = step + digit_w;
            let minutes_x = step + digit_w * face::STACKED_GROUP_BREAK_FRAC;
            let block_w = minutes_x + step + digit_w;
            let c = clock(&plain, &s, 1.0, 0.0, false, &mut Fixed);
            let mut digits: Vec<(&String, InkRole, (f32, f32, f32, f32), f32)> = c
                .marks
                .iter()
                .filter_map(|m| match &m.kind {
                    MarkKind::Text { text, x, y, w, h, .. } => Some((text, m.ink, (*x, *y, x + w, y + h), m.trim_top)),
                    _ => None,
                })
                .collect();
            digits.sort_by(|a, b| a.2.0.partial_cmp(&b.2.0).expect("finite"));
            // Hours then minutes, left to right, tones continuing
            // by place along the row.
            assert_eq!(digits.iter().map(|(t, _, _, _)| t.as_str()).collect::<Vec<_>>(), ["1", "0", "2", "3"], "{face_kind:?}");
            let want_inks = match face_kind {
                ClockFace::Headline => [InkRole::Fg, InkRole::Accent, InkRole::Fg, InkRole::Accent],
                _ => [InkRole::Dark, InkRole::Pastel(0), InkRole::Dark, InkRole::Pastel(0)],
            };
            assert_eq!(digits.iter().map(|(_, ink, _, _)| *ink).collect::<Vec<_>>(), want_inks, "{face_kind:?}");
            // One row: every digit at the same top, trimmed to ink.
            for (_, _, b, trim) in &digits {
                assert!(b.1.abs() < 0.01 && (b.3 - b.1 - ink_h).abs() < 0.01 && (*trim - inset).abs() < 0.01, "{face_kind:?}: {b:?} trim {trim}");
            }
            // Within each group the boxes tuck by the step; between
            // the groups the wider break stands clear of both boxes.
            assert!((digits[0].2.0).abs() < 0.01 && (digits[1].2.0 - step).abs() < 0.01, "{face_kind:?}: {:?}", digits.iter().map(|d| d.2).collect::<Vec<_>>());
            assert!((digits[2].2.0 - minutes_x).abs() < 0.01 && (digits[3].2.0 - (minutes_x + step)).abs() < 0.01, "{face_kind:?}: {:?}", digits.iter().map(|d| d.2).collect::<Vec<_>>());
            assert!(digits[1].2.0 < digits[0].2.2 && digits[3].2.0 < digits[2].2.2, "{face_kind:?}: boxes tuck within groups");
            assert!(digits[2].2.0 > digits[1].2.2, "{face_kind:?}: break between groups");
            // Height is one ink row; width is the whole row.
            assert!((c.size.0 - block_w).abs() < 0.01 && (c.size.1 - ink_h).abs() < 0.01, "{face_kind:?}: {:?}", c.size);
            assert!(inside(&c), "{face_kind:?}");
            // The colon: two accent discs centred in the break,
            // clear of both neighbouring boxes, mirrored on the
            // digits' midline.
            let discs: Vec<(InkRole, f32, f32, f32)> = c
                .marks
                .iter()
                .filter_map(|m| match &m.kind {
                    MarkKind::Disc { c: (x, y), r } => Some((m.ink, *x, *y, *r)),
                    _ => None,
                })
                .collect();
            assert_eq!(discs.len(), 2, "{face_kind:?}: one colon");
            let r = size * face::STACKED_COLON_DOT_FRAC;
            let cx = (hours_w + minutes_x) / 2.0;
            for (i, (ink, x, y, rr)) in discs.iter().enumerate() {
                let frac = if i == 0 { face::STACKED_COLON_UPPER_FRAC } else { 1.0 - face::STACKED_COLON_UPPER_FRAC };
                let want_y = leading * face::STACKED_DIGIT_INK_TOP_FRAC + cap * frac;
                assert_eq!(*ink, InkRole::Accent, "{face_kind:?}");
                assert!((x - cx).abs() < 0.01 && (y - want_y).abs() < 0.01 && (rr - r).abs() < 0.01, "{face_kind:?}: disc {i} at ({x}, {y}) r {rr}");
                assert!(*x - *rr > digits[1].2.2 && *x + *rr < digits[2].2.0, "{face_kind:?}: disc {i} clears both groups");
            }
            // Alignment has no wider block to shift the one row in.
            let end = clock(&plain, &s, 1.0, 1.0, false, &mut Fixed);
            for (a, b) in c.marks.iter().zip(&end.marks) {
                let (ba, bb) = (a.bounds(), b.bounds());
                assert!((ba.0 - bb.0).abs() < 0.01 && (ba.1 - bb.1).abs() < 0.01 && (ba.2 - bb.2).abs() < 0.01 && (ba.3 - bb.3).abs() < 0.01, "{face_kind:?}: align no-op");
            }
            // At k=2 the row still fits on one line.
            let big = clock(&plain, &s, 2.0, 0.0, false, &mut Fixed);
            assert!(inside(&big), "{face_kind:?} k=2: {:?}", big.size);
            let big_tops: Vec<f32> = big.marks.iter().filter_map(|m| match &m.kind { MarkKind::Text { y, .. } => Some(*y), _ => None }).collect();
            assert!(big_tops.iter().all(|y| y.abs() < 0.01), "{face_kind:?} k=2 tops: {big_tops:?}");
            // The superscript (meridiem here) sits past the row's
            // end at the usual drop; in RTL it flips to the row's
            // start while the digits keep reading left to right.
            let sup_w = small_px * 0.6 * 2.0;
            let am_strings = ClockStrings { meridiem: Some("AM".into()), ..s.clone() };
            let am = clock(&plain, &am_strings, 1.0, 0.0, false, &mut Fixed);
            let sup = am.marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "AM")).expect("the meridiem");
            assert!((sup.bounds().0 - (block_w + gap_px)).abs() < 0.01, "{face_kind:?}: superscript past the row: {:?}", sup.bounds());
            assert!((sup.bounds().1 - (line_h * small_drop - inset)).abs() < 0.01, "{face_kind:?}: superscript drop: {:?}", sup.bounds());
            assert!((am.size.0 - (block_w + gap_px + sup_w)).abs() < 0.01, "{face_kind:?}: {:?}", am.size);
            assert!(inside(&am), "{face_kind:?}");
            let rtl = clock(&plain, &am_strings, 1.0, 0.0, true, &mut Fixed);
            let rtl_sup = rtl.marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "AM")).expect("the meridiem");
            assert!(rtl_sup.bounds().0.abs() < 0.01, "{face_kind:?} rtl superscript leads at the row's start: {:?}", rtl_sup.bounds());
            // The digit texts in position order prove LTR.
            let mut by_x: Vec<(f32, &str)> = rtl
                .marks
                .iter()
                .filter_map(|m| match &m.kind {
                    MarkKind::Text { text, x, .. } if text.len() == 1 => Some((*x, text.as_str())),
                    _ => None,
                })
                .collect();
            by_x.sort_by(|a, b| a.0.partial_cmp(&b.0).expect("finite"));
            let rtl_digits: Vec<&str> = by_x.iter().map(|(_, t)| *t).collect();
            assert_eq!(rtl_digits, ["1", "0", "2", "3"], "{face_kind:?} rtl digits stay left to right");
            assert!(inside(&rtl), "{face_kind:?} rtl");
            // Live seconds keep their fixed box past the row's end.
            let ticking = ClockWidget { seconds: true, ..plain.clone() };
            let secs = clock(&ticking, &ClockStrings { seconds: "07".into(), ..am_strings.clone() }, 1.0, 0.0, false, &mut Fixed);
            assert!(inside(&secs), "{face_kind:?} seconds");
            let live: Vec<&Mark> = secs.marks.iter().filter(|m| m.live).collect();
            assert_eq!(live.len(), 1, "{face_kind:?}: only the seconds plane is live");
            let (text, w) = match &live[0].kind {
                MarkKind::Text { text, w, .. } => (text.as_str(), *w),
                _ => panic!("seconds text"),
            };
            assert_eq!(text, "07", "{face_kind:?}");
            assert!((w - sup_w).abs() < 0.01, "{face_kind:?}: fixed \"00\" box: {w}");
            assert!((live[0].bounds().0 - (block_w + gap_px)).abs() < 0.01, "{face_kind:?}: seconds past the row: {:?}", live[0].bounds());
            assert!((live[0].bounds().1 - (line_h * small_drop - inset)).abs() < 0.01, "{face_kind:?}: seconds drop: {:?}", live[0].bounds());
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
        // Centre (154, 154), radius 140, thickness 14: the disc fills
        // centre ± (r + w).
        let hour = ClockWidget { face: ClockFace::Ring, ring_progress: RingProgress::Hour, ..Default::default() };
        let marks = ring_face(&hour, &strings(), 1.0, FontRole::Display, (154.0, 154.0), 140.0, 14.0, &mut Fixed);
        // The tonal disc first, then the faint full track.
        assert!(matches!(marks[0].kind, MarkKind::Disc { r, .. } if (r - 154.0).abs() < 1e-3) && marks[0].ink == InkRole::Container, "the container disc: {:?}", marks[0]);
        assert!(!marks[0].casts, "the disc casts no shadow of its own");
        assert_eq!(marks.iter().filter(|m| matches!(m.kind, MarkKind::Arc { .. })).count(), 1, "one track arc");
        assert!(marks.iter().any(|m| matches!(m.kind, MarkKind::Arc { start, sweep, .. } if (start + FRAC_PI_2).abs() < 1e-5 && (sweep - TAU).abs() < 1e-5) && m.ink == InkRole::OnContainer), "the full track on the disc");
        // The progress is the wavy accent line: from 12 o'clock, a
        // quarter of the way round at hour_fraction 0.25, its radius
        // swinging by the wave's amplitude along the way.
        let wave = marks.iter().find(|m| matches!(m.kind, MarkKind::Polyline { .. })).expect("the wavy progress");
        assert_eq!(wave.ink, InkRole::Accent);
        let MarkKind::Polyline { pts, width } = &wave.kind else { panic!("the wave") };
        assert_eq!(*width, 14.0);
        let first = pts.first().copied().expect("the wave's start");
        assert!((first.0 - 154.0).abs() < 1e-3 && (first.1 - 14.0).abs() < 1e-3, "from 12 o'clock at radius r: {first:?}");
        let last = pts.last().copied().expect("the wave's end");
        assert!((last.0 - 294.0).abs() < 1e-3 && (last.1 - 154.0).abs() < 1e-3, "a quarter past, back on the circle: {last:?}");
        let radii: Vec<f32> = pts.iter().map(|p| ((p.0 - 154.0).powi(2) + (p.1 - 154.0).powi(2)).sqrt()).collect();
        let amp = 14.0 * face::RING_WAVE_AMP_FRAC;
        assert!(radii.iter().all(|r| (*r - 140.0).abs() <= amp + 1e-3), "the wave swings within its amplitude: {radii:?}");
        assert!(radii.iter().any(|r| (*r - 140.0).abs() > amp * 0.9), "the wave actually waves");
        for (prog, frac) in [(RingProgress::Hour, 0.25), (RingProgress::Day, 0.5)] {
            let w = ClockWidget { face: ClockFace::Ring, ring_progress: prog, ..Default::default() };
            let m = ring_face(&w, &strings(), 1.0, FontRole::Display, (154.0, 154.0), 140.0, 14.0, &mut Fixed);
            let ends: Vec<(f32, f32)> = m.iter().filter_map(|mk| match &mk.kind { MarkKind::Polyline { pts, .. } => pts.last().copied(), _ => None }).collect();
            assert_eq!(ends.len(), 1, "{prog:?}");
            let want = -FRAC_PI_2 + TAU * frac;
            assert!((ends[0].0 - (154.0 + 140.0 * want.cos())).abs() < 0.05 && (ends[0].1 - (154.0 + 140.0 * want.sin())).abs() < 0.05, "{prog:?}: {:?}", ends[0]);
        }
        let none = ring_face(&hour, &ClockStrings { hour_fraction: 0.0, ..strings() }, 1.0, FontRole::Display, (154.0, 154.0), 140.0, 14.0, &mut Fixed);
        assert!(!none.iter().any(|m| matches!(m.kind, MarkKind::Polyline { .. })), "no zero-length wave");
        // The time is the hero centred in the disc, in the container
        // ink; a chosen colour puts it on the foreground ink.
        let time = marks.iter().find(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "12:35")).unwrap();
        let tb = time.bounds();
        assert!(((tb.0 + tb.2) / 2.0 - 154.0).abs() < 1e-3 && ((tb.1 + tb.3) / 2.0 - 154.0).abs() < 1e-3, "centred: {tb:?}");
        assert_eq!(time.ink, InkRole::OnContainer);
        let chosen = ClockWidget { look: mandara_config::desktop_widgets::Look { tone: Tone::Accent, ..Default::default() }, ..hour.clone() };
        let picked = ring_face(&chosen, &strings(), 1.0, FontRole::Display, (154.0, 154.0), 140.0, 14.0, &mut Fixed);
        assert_eq!(picked.iter().find(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "12:35")).unwrap().ink, InkRole::Fg, "a chosen colour reaches the time");
        assert!(picked.iter().any(|m| matches!(m.kind, MarkKind::Polyline { .. }) && m.ink == InkRole::Accent), "and the accent still reaches the wave");
        // The date sits under the disc, and only when it is on.
        let date = marks.last().unwrap().bounds();
        assert!(date.1 > 154.0 + 140.0 + 14.0, "below the disc: {date:?}");
        let no_date = ClockWidget { date: false, ..hour.clone() };
        let bare = ring_face(&no_date, &strings(), 1.0, FontRole::Display, (154.0, 154.0), 140.0, 14.0, &mut Fixed);
        assert!(!bare.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text.contains("Saturday"))), "no date when the date is off");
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
            temp: "33°".into(),
            condition: "Partly cloudy".into(),
            place: "Jakarta".into(),
            humidity: "46%".into(),
            wind: "9 km/h".into(),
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
        // Three fills: the whole card in the dark tone, the
        // temperature pane in the container tone, and a square strip
        // along the seam so the seam is straight.
        let rects: Vec<&Mark> = c.marks.iter().filter(|m| matches!(m.kind, MarkKind::Rect { .. })).collect();
        assert_eq!(rects.len(), 3, "full card, temperature pane, seam strip");
        assert_eq!(rects[0].ink, InkRole::Dark);
        assert_eq!(rects[0].bounds(), (0.0, 0.0, c.size.0, c.size.1), "the first fill is the whole card");
        assert!(matches!(&rects[0].kind, MarkKind::Rect { radius, .. } if (*radius - weather::RADIUS).abs() < 0.01), "the card's corners are the extra-large shape");
        assert_eq!(rects[1].ink, InkRole::Container);
        let pane = rects[1].bounds();
        assert_eq!(pane.0, 0.0, "the temperature pane leads in ltr");
        assert_eq!(rects[2].ink, InkRole::Container);
        assert!(matches!(&rects[2].kind, MarkKind::Rect { radius: 0.0, .. }), "the seam strip is square");
        assert_eq!(rects[2].bounds().2, pane.2, "the strip ends at the seam");
        assert_eq!(rects[2].bounds().1, 0.0);
        assert_eq!(rects[2].bounds().3, c.size.1, "the strip runs the seam's full height");
        // The temperature pane: the icon centred over the temperature.
        let temp = text_bounds(&c, "33°");
        let icon = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name, .. } if *name == "cloud-sun")).expect("the condition icon");
        let (tb, ib) = (temp.bounds(), icon.bounds());
        assert_eq!(icon.ink, InkRole::Accent, "the accent reaches the condition icon");
        assert_eq!(temp.ink, InkRole::OnContainer, "automatic ink on the container pane");
        let pane_cx = (pane.0 + pane.2) / 2.0;
        assert!((ib.1 < tb.1) && ((ib.0 + ib.2) / 2.0 - pane_cx).abs() < 0.01 && ((tb.0 + tb.2) / 2.0 - pane_cx).abs() < 0.01, "icon over temperature, both centred in the pane: {ib:?} {tb:?}");
        // The dark pane: the bold place over the sentence-case
        // condition, start-aligned at the pane's edge.
        let place = text_bounds(&c, "Jakarta");
        assert_eq!(place.ink, InkRole::OnDark, "automatic ink on the dark pane");
        let (pb, pstyle) = (place.bounds(), match &place.kind { MarkKind::Text { style, .. } => style.clone(), _ => unreachable!() });
        assert_eq!(pstyle.weight, face::BOLD, "the place is bold");
        let cond = text_bounds(&c, "Partly cloudy");
        let (cb, cstyle) = (cond.bounds(), match &cond.kind { MarkKind::Text { style, .. } => style.clone(), _ => unreachable!() });
        assert_eq!(cond.ink, InkRole::OnDark);
        assert!(cstyle.tracking == 0.0 && cstyle.weight == face::REGULAR, "the condition is plain sentence case: {cstyle:?}");
        assert!(pb.1 < cb.1 && pb.3 <= cb.1, "place over condition");
        assert!((pb.0 - cb.0).abs() < 0.01 && (pb.0 - pane.2 - weather::PAD_X).abs() < 0.01, "both start at the pane's inner edge: {pb:?} {cb:?}");
        // Humidity and wind at the pane's foot, icon before value,
        // with no words between them but their values.
        let drop = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name, .. } if *name == "droplet")).expect("the droplet");
        let wind_icon = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name, .. } if *name == "wind")).expect("the wind glyph");
        let humidity = text_bounds(&c, "46%").bounds();
        let wind = text_bounds(&c, "9 km/h").bounds();
        assert!(drop.bounds().2 <= humidity.0 && drop.ink == InkRole::OnDark, "droplet before humidity");
        assert!(wind_icon.bounds().2 <= wind.0, "wind glyph before wind");
        assert!(humidity.0 < wind.0, "humidity leads the row");
        assert!(humidity.1 >= cb.3 && wind.1 >= cb.3, "the row sits below the condition");
        assert!((humidity.3 - (c.size.1 - weather::PAD_Y)).abs() < 0.01, "the row is pinned to the pane's foot: {humidity:?}");
        // Nothing else the old face drew: no feels-like, no range, no
        // days, no rule, no map pin.
        let texts: Vec<&str> = c.marks.iter().filter_map(|m| match &m.kind { MarkKind::Text { text, .. } => Some(text.as_str()), _ => None }).collect();
        assert_eq!(texts, ["33°", "Jakarta", "Partly cloudy", "46%", "9 km/h"], "only the new face's words");
        assert!(!c.marks.iter().any(|m| matches!(m.kind, MarkKind::Line { .. } | MarkKind::Icon { name: "map-pin", .. })), "no rule and no pin");
    }

    #[test]
    fn the_hero_weather_card_puts_a_chosen_tone_on_the_foreground_ink() {
        let widget = mandara_config::desktop_widgets::WeatherWidget {
            look: mandara_config::desktop_widgets::Look { tone: Tone::Accent, ..Default::default() },
            ..Default::default()
        };
        let c = weather_widget(&widget, &hero_strings(), 1.0, 0.0, &mut Fixed);
        assert_eq!(text_bounds(&c, "33°").ink, InkRole::Fg, "the temperature leaves the pane ink");
        assert_eq!(text_bounds(&c, "Jakarta").ink, InkRole::Fg, "the place leaves the dark ink");
        let icon = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name, .. } if *name == "cloud-sun")).expect("the condition icon");
        assert_eq!(icon.ink, InkRole::Accent, "the accent still reaches the icon");
        assert!(c.marks.iter().any(|m| matches!(m.kind, MarkKind::Rect { .. }) && m.ink == InkRole::Dark), "the fills stay");
    }

    #[test]
    fn the_hero_weather_card_mirrors_in_right_to_left() {
        let c = hero(&WeatherStrings { rtl: true, ..hero_strings() }, 1.0);
        // The temperature pane sits at the reading start (right), its
        // icon centred over the temperature in it.
        let pane = c.marks.iter().find(|m| m.ink == InkRole::Container && matches!(&m.kind, MarkKind::Rect { radius, .. } if *radius > 0.0)).expect("the temperature pane").bounds();
        assert!(pane.0 > c.size.0 / 2.0 && (pane.2 - c.size.0).abs() < 0.01, "the pane leads from the right: {pane:?}");
        let temp = text_bounds(&c, "33°").bounds();
        let icon = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name, .. } if *name == "cloud-sun")).unwrap().bounds();
        let pane_cx = (pane.0 + pane.2) / 2.0;
        assert!(((temp.0 + temp.2) / 2.0 - pane_cx).abs() < 0.01 && ((icon.0 + icon.2) / 2.0 - pane_cx).abs() < 0.01 && icon.1 < temp.1, "icon over temperature, centred in the pane: {icon:?} {temp:?}");
        // The square strip runs from the seam into the pane.
        let strip = c.marks.iter().find(|m| m.ink == InkRole::Container && matches!(m.kind, MarkKind::Rect { radius: 0.0, .. })).expect("the seam strip").bounds();
        assert_eq!(strip.0, pane.0, "the strip starts at the seam");
        assert!(strip.2 > strip.0 && strip.2 <= pane.2, "the strip stays inside the pane: {strip:?}");
        // The dark pane (at the left) start-aligns to its right
        // edge: place and condition end at the same inner edge.
        let place = text_bounds(&c, "Jakarta").bounds();
        let cond = text_bounds(&c, "Partly cloudy").bounds();
        assert!(place.2 < pane.0 && (place.2 - cond.2).abs() < 0.01, "place and condition end together at the pane's start edge: {place:?} {cond:?}");
        assert!((place.2 - (pane.0 - weather::PAD_X)).abs() < 0.01, "one padding of air from the seam");
        assert!(place.1 < cond.1, "place over condition");
        // The foot row mirrors too: humidity leads from the right and
        // its droplet sits after (right of) its value.
        let drop = c.marks.iter().find(|m| matches!(&m.kind, MarkKind::Icon { name, .. } if *name == "droplet")).expect("the droplet").bounds();
        let humidity = text_bounds(&c, "46%").bounds();
        let wind = text_bounds(&c, "9 km/h").bounds();
        assert!(drop.0 >= humidity.2 && humidity.0 > wind.0, "humidity leads in rtl, droplet after its value: {drop:?} {humidity:?} {wind:?}");
    }

    #[test]
    fn missing_weather_parts_leave_their_lines_out() {
        // No place and no details: the three fills, the icon, the
        // temperature and the condition only. The forecast days the
        // strings still carry draw nothing on this face.
        let bare = WeatherStrings { place: String::new(), humidity: String::new(), wind: String::new(), ..hero_strings() };
        let c = hero(&bare, 1.0);
        assert!(inside(&c));
        assert_eq!(c.marks.len(), 6, "three fills, icon, temperature, condition: {:?}", c.marks.iter().map(|m| &m.kind).collect::<Vec<_>>());
        assert!(!c.marks.iter().any(|m| matches!(m.kind, MarkKind::Line { .. } | MarkKind::Icon { name: "map-pin" | "droplet" | "wind", .. })), "no rule, pin or detail glyphs");
        assert!(!c.marks.iter().any(|m| matches!(&m.kind, MarkKind::Text { text, .. } if text == "Mon")), "no forecast days on the hero face");
        // No place: the condition takes the pane's top line.
        assert!((text_bounds(&c, "Partly cloudy").bounds().1 - weather::PAD_Y).abs() < 0.01, "condition at the top without a place");
        // Details off but place known: place and condition, and the
        // foot row invents no humidity or wind.
        let no_details = WeatherStrings { humidity: String::new(), wind: String::new(), ..hero_strings() };
        let c = hero(&no_details, 1.0);
        assert!(inside(&c));
        assert!(!c.marks.iter().any(|m| matches!(m.kind, MarkKind::Icon { name: "droplet" | "wind", .. })), "no detail glyphs without details");
        assert!(text_bounds(&c, "Jakarta").bounds().1 < text_bounds(&c, "Partly cloudy").bounds().1, "place still over condition");
        // Unavailable weather: the dash and the words in sentence
        // case, nothing invented.
        let gone = WeatherStrings { temp: "—".into(), condition: "Weather unavailable".into(), place: String::new(), humidity: String::new(), wind: String::new(), days: Vec::new(), ..hero_strings() };
        let c = hero(&gone, 1.0);
        assert!(inside(&c));
        assert!((text_bounds(&c, "Weather unavailable").bounds().1 - weather::PAD_Y).abs() < 0.01, "the words at the pane's top");
        assert!(!c.marks.iter().any(|m| matches!(m.kind, MarkKind::Icon { name: "droplet" | "wind" | "map-pin", .. })), "nothing invented");
    }

    #[test]
    fn rect_corners_bounds_include_the_stroke_and_shift_like_a_rect() {
        // A filled per-corner rect bounds to its box; radii never reach it.
        let filled = Mark::new(MarkKind::RectCorners { x: 10.0, y: 20.0, w: 100.0, h: 38.0, corners: [19.0, 8.0, 8.0, 19.0], width: 0.0 }, InkRole::Accent);
        assert_eq!(filled.bounds(), (10.0, 20.0, 110.0, 58.0), "a fill bounds to its box");
        // An outline grows by half its stroke on every side, like a Rect.
        let outlined = Mark::new(MarkKind::RectCorners { x: 10.0, y: 20.0, w: 100.0, h: 38.0, corners: [19.0, 8.0, 8.0, 19.0], width: 1.5 }, InkRole::Fg);
        assert_eq!(outlined.bounds(), (9.25, 19.25, 110.75, 58.75), "the stroke reaches half its width out");
        // Shifting moves the box and keeps the per-corner radii untouched.
        let mut moved = outlined.clone();
        moved.shift(5.0, -3.0);
        assert_eq!(moved.bounds(), (14.25, 16.25, 115.75, 55.75), "an outlined segment shifts by the box");
        assert!(matches!(&moved.kind, MarkKind::RectCorners { corners, .. } if *corners == [19.0, 8.0, 8.0, 19.0]), "radii ride along");
        let mut moved_fill = filled;
        moved_fill.shift(-10.0, -20.0);
        assert_eq!(moved_fill.bounds(), (0.0, 0.0, 100.0, 38.0), "a fill shifts to the origin");
        // A composition of segments normalizes by the same bounds.
        let comp = Composition::of(vec![outlined]);
        assert_eq!(comp.size, (101.5, 39.5), "the stroke counts in the size");
    }
}
