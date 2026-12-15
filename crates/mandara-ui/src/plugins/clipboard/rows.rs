//! One row per history entry, drawn by kind: colour swatches with their
//! value, image thumbnails, code and CSS in monospace with a light tint,
//! Markdown rendered, files with an icon, name and folder, links by host.
//! What is costly to derive (titles, tinted lines, a parsed Markdown head)
//! is computed once per entry in [`RowText`] and cached by the panel.

use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, FontWeight, HighlightStyle, ImageSource, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement, RenderImage, SharedString, StatefulInteractiveElement, Styled,
    StyledImage as _, StyledText, div, img, prelude::FluentBuilder as _, px,
};
use mandara_core::ToGpui;
use mandara_i18n::{t, tf, tr};
use mandara_services::clipboard::{ClipClass, ClipCollection, ClipContent, ClipEntry, Kind};
use mandara_theme::{Color, MandaraPalette};

use super::tint::{self, Tok};
use crate::bidi::{Bidi as _, ltr_isolate};
use crate::fonts::tabular_nums;
use crate::icons::icon;
use crate::kit::{icon_button, text, tokens};
use crate::markdown;
use crate::plugins::panel_fx::{BadgeFit, WASH_SOFT, alpha, readable, shape_badge, wash};

//
// Material 3 Expressive: rows are tall and calm, their content grouped in
// one tonal card with small inner gaps, their leading a rounded tonal seat,
// and the newest entry drawn as the panel's hero.

/// One-line rows (text, links, colours, files): a list row tall enough for
/// a headline and a supporting line.
pub const TEXT_H: f32 = 52.0;
/// Image rows (room for the thumbnail and its tonal margins).
pub const IMAGE_H: f32 = 84.0;
const ROW_PAD_X_PX: f32 = 10.0;
const ROW_PAD_Y_PX: f32 = 8.0;
/// A tall row's corners, and a one-line row's pill corners (half its
/// height): the selected row morphs from the pill to the tall radius.
const ROW_RADIUS_PX: f32 = 20.0;
const ROW_TEXT_RADIUS_PX: f32 = 26.0;
/// Corners while pressed, so a press visibly tightens the row.
const ROW_PRESS_RADIUS_PX: f32 = 12.0;
/// The right column (age over kind word) and its text sizes.
const ROW_RIGHT_W_PX: f32 = 74.0;
const ROW_AGE_TEXT_PX: f32 = text::BODY_S;
const KINDWORD_TEXT_PX: f32 = 9.0;
/// Ink on the selected row's filled primary: its meta line softens and
/// its code preview sits on a wash of the on-primary ink.
const SELECTED_META_ALPHA: f32 = 0.75;
const PREVIEW_SELECTED_ALPHA: f32 = 0.16;
const CHECK_ICON_PX: f32 = 14.0;
const ROW_GAP_PX: f32 = 12.0;
const ROW_TEXT_GAP_PX: f32 = 3.0;
/// Row title: half a step above the small body size.
const ROW_TITLE_PX: f32 = text::BODY + 0.5;
/// Height of the meta line under a title or preview.
const META_H_PX: f32 = 16.0;
/// Image preview tile. Fixed (the decoder's cache key): the row height is
/// independent of it.
pub const THUMB_W_PX: f32 = 104.0;
pub const THUMB_H_PX: f32 = 68.0;
const THUMB_RADIUS_PX: f32 = 12.0;
/// Kind badge (and colour swatch): a tonal seat.
const BADGE_PX: f32 = 36.0;
const BADGE_RADIUS_PX: f32 = 12.0;
const BADGE_ICON_PX: f32 = 17.0;
const BADGE_ALPHA: (f32, f32) = (0.16, 0.12);
/// Ring around a colour swatch, so near-surface colours stay visible.
const SWATCH_RING_ALPHA: f32 = 0.18;
/// Row buttons (collection, pin, edit, delete).
pub const ROW_BUTTON_PX: f32 = 28.0;
const BUTTON_ALPHA: f32 = 0.8;

/// The floating action pill shown on hover: inner padding, gap between its
/// buttons and its soft shadow.
const ACTIONS_PAD_PX: f32 = 3.0;
const ACTIONS_GAP_PX: f32 = 1.0;
const ACTIONS_SHADOW_ALPHA: f32 = 0.4;
const ACTIONS_SHADOW_BLUR_PX: f32 = 10.0;
/// The quiet marks a pinned / collected row keeps beside its age: pin
/// glyph and collection dots (at most this many).
const MARK_ICON_PX: f32 = 13.0;
const MARK_DOT_PX: f32 = 7.0;
const MARK_GAP_PX: f32 = 4.0;
const MAX_MARK_DOTS: usize = 3;
/// Code / CSS preview lines: text size and line height, box padding.
const CODE_TEXT_PX: f32 = text::BODY_S;
pub(super) const CODE_LINE_PX: f32 = 17.0;
/// Markdown previews keep the notes' line height.
const MD_LINE_PX: f32 = 20.0;
/// Gap between Markdown blocks (the notes' block gap).
const MD_BLOCK_GAP_PX: f32 = tokens::SM;
const PREVIEW_PAD_X_PX: f32 = 10.0;
pub(super) const PREVIEW_PAD_Y_PX: f32 = 6.0;
const PREVIEW_RADIUS_PX: f32 = 12.0;
/// Comment runs are muted this much.
const COMMENT_ALPHA: f32 = 0.75;
/// Characters kept per previewed line (the rest is clipped anyway).
const LINE_CHARS: usize = 160;
/// Spaces per tab in previews.
const TAB_SPACES: usize = 4;
/// Source lines parsed for a Markdown preview, per line shown.
const MD_SOURCE_LINES_PER_ROW: usize = 2;
/// Bytes of source parsed for a Markdown preview at most.
const MD_SOURCE_BYTES: usize = 2048;
/// Characters of a text entry shown as its title.
const PREVIEW_CHARS: usize = 90;
/// Collection picker strip under a row.
pub const PICKER_H: f32 = 40.0;
const PICKER_CHIP_H_PX: f32 = 28.0;
const PICKER_PAD_X_PX: f32 = 12.0;
const PICKER_DOT_PX: f32 = 8.0;
const PICKER_GAP_PX: f32 = 6.0;
const PICKER_ICON_PX: f32 = 13.0;
const PICKER_ACTIVE_ALPHA: f32 = 0.22;

/// Seconds per minute / hour / day for the "copied … ago" label.
const SECS_PER_MIN: i64 = 60;
const SECS_PER_HOUR: i64 = 60 * SECS_PER_MIN;
const SECS_PER_DAY: i64 = 24 * SECS_PER_HOUR;

pub fn ago(ts: i64) -> String {
    use chrono::{Local, TimeZone};
    let secs = Local::now().timestamp() - ts;
    match secs {
        ..SECS_PER_MIN => t("now").to_string(),
        SECS_PER_MIN..SECS_PER_HOUR => tf("{n}m", &[("n", &(secs / SECS_PER_MIN))]),
        SECS_PER_HOUR..SECS_PER_DAY => tf("{n}h", &[("n", &(secs / SECS_PER_HOUR))]),
        _ => Local.timestamp_opt(ts, 0).single().map(|d| d.format("%d %b").to_string()).unwrap_or_default(),
    }
}

/// The icon and (translated) plural label of a kind, for chips and badges.
pub fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "note",
        Kind::Link => "globe",
        Kind::Markdown => "list-check",
        Kind::Code => "terminal",
        Kind::Css => "brush",
        Kind::Color => "palette",
        Kind::Image => "image",
        Kind::Files => "folder",
    }
}

/// English key of a kind's chip label (`tr` it).
pub fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => mandara_i18n::tk("Text"),
        Kind::Link => mandara_i18n::tk("Links"),
        Kind::Markdown => mandara_i18n::tk("Markdown"),
        Kind::Code => mandara_i18n::tk("Code"),
        Kind::Css => mandara_i18n::tk("CSS"),
        Kind::Color => mandara_i18n::tk("Colors"),
        Kind::Image => mandara_i18n::tk("Images"),
        Kind::Files => mandara_i18n::tk("Files"),
    }
}

/// A language id as people write it (`javascript` → JavaScript).
pub fn lang_name(lang: &str) -> String {
    match lang {
        "" => t("Code").to_string(),
        "javascript" => "JavaScript".into(),
        "typescript" => "TypeScript".into(),
        "csharp" => "C#".into(),
        "cpp" => "C++".into(),
        "php" | "sql" | "css" | "json" | "yaml" | "toml" | "html" | "xml" => lang.to_uppercase(),
        "powershell" => "PowerShell".into(),
        "dockerfile" => "Dockerfile".into(),
        other => {
            let mut c = other.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    }
}

/// One pastel shape per kind, kept on rows and chips alike: a seated
/// glyph fit per shape and a hue turn per kind, so a kind is recognisable
/// by silhouette and tone before its glyph. Domed shapes sit their glyph
/// a little low, inside the dome.
const BADGE_TEXT: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 4, depth: 0.2 }, 0.52, 0.0);
const BADGE_LINK: BadgeFit = (mandara_core::shape::Shape::Squircle, 0.55, 0.0);
const BADGE_MARKDOWN: BadgeFit = (mandara_core::shape::Shape::Cookie { lobes: 12, depth: 0.3 }, 0.5, 0.0);
const BADGE_CODE: BadgeFit = (mandara_core::shape::Shape::Circle, 0.55, 0.0);
const BADGE_CSS: BadgeFit = (mandara_core::shape::Shape::Bun, 0.5, 0.08);
const BADGE_COLOR: BadgeFit = (mandara_core::shape::Shape::Flower { petals: 6, depth: 0.3 }, 0.5, 0.0);
const BADGE_IMAGE: BadgeFit = (mandara_core::shape::Shape::Semicircle, 0.5, 0.12);
const BADGE_FILES: BadgeFit = (mandara_core::shape::Shape::Rect { radius: 9.0 }, 0.58, 0.0);
const TURN_TEXT: u32 = 0;
const TURN_LINK: u32 = 40;
const TURN_MARKDOWN: u32 = 80;
const TURN_CODE: u32 = 120;
const TURN_CSS: u32 = 170;
const TURN_COLOR: u32 = 210;
const TURN_IMAGE: u32 = 260;
const TURN_FILES: u32 = 300;

fn kind_fit(kind: Kind) -> (BadgeFit, u32) {
    match kind {
        Kind::Text => (BADGE_TEXT, TURN_TEXT),
        Kind::Link => (BADGE_LINK, TURN_LINK),
        Kind::Markdown => (BADGE_MARKDOWN, TURN_MARKDOWN),
        Kind::Code => (BADGE_CODE, TURN_CODE),
        Kind::Css => (BADGE_CSS, TURN_CSS),
        Kind::Color => (BADGE_COLOR, TURN_COLOR),
        Kind::Image => (BADGE_IMAGE, TURN_IMAGE),
        Kind::Files => (BADGE_FILES, TURN_FILES),
    }
}

/// An icon for a file by its extension (folders have none).
fn file_icon(path: &std::path::Path) -> &'static str {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "" => "folder",
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "avif" | "bmp" | "heic" => "image",
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" => "music",
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "camera",
        "zip" | "tar" | "gz" | "xz" | "zst" | "7z" | "rar" | "deb" | "rpm" => "box",
        "rs" | "py" | "js" | "ts" | "go" | "c" | "h" | "cpp" | "java" | "sh" | "toml" | "json" | "yaml" | "yml" | "css" | "html" => "terminal",
        _ => "note",
    }
}

/// `~/…` for paths under the home folder.
fn tilde(path: &std::path::Path) -> String {
    match dirs::home_dir().and_then(|h| path.strip_prefix(&h).ok().map(std::path::Path::to_path_buf)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// A tinted preview line.
pub struct Line {
    pub text: SharedString,
    pub runs: Vec<(Range<usize>, Tok)>,
}

/// Everything about an entry that is costly to derive, computed once per
/// entry (and again only when the preview length changes).
pub struct RowText {
    /// The title (one-line rows).
    pub title: SharedString,
    /// Kind details for the meta line (the age is added when drawn).
    pub meta: SharedString,
    /// Code / CSS preview lines.
    pub lines: Vec<Line>,
    /// Parsed head of a Markdown entry.
    pub doc: Option<Rc<markdown::Doc>>,
    /// Lead icon for files.
    pub file_icon: &'static str,
    /// The preview length this was derived for.
    pub preview_lines: usize,
}

/// The first `n` lines worth showing of `text`: leading blank lines
/// skipped, common indentation removed, tabs expanded, long lines cut.
pub(super) fn head_lines(text: &str, n: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().skip_while(|l| l.trim().is_empty()).take(n).collect();
    let indent = lines.iter().filter(|l| !l.trim().is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
    lines
        .iter()
        .map(|l| {
            let l = l.get(indent..).unwrap_or(l.trim_start()).replace('\t', &" ".repeat(TAB_SPACES));
            l.chars().take(LINE_CHARS).collect()
        })
        .collect()
}

/// Lines in a text (counting stops early on huge copies).
fn line_count(text: &str) -> usize {
    text.lines().count().max(1)
}

/// "Rust · 12 lines", or "· 1 line" for one.
fn lines_meta_count(kind: &str, count: usize) -> SharedString {
    match count.max(1) {
        1 => tf("{kind} · 1 line", &[("kind", &kind)]).into(),
        n => tf("{kind} · {lines} lines", &[("kind", &kind), ("lines", &n)]).into(),
    }
}

/// How many lines a code preview of `text` shows (at most `n`): the box
/// is as tall as what it holds.
fn shown_lines(text: &str, n: usize) -> usize {
    text.lines().skip_while(|l| l.trim().is_empty()).take(n).count().clamp(1, n.max(1))
}

impl RowText {
    pub fn of(e: &ClipEntry, preview_lines: usize) -> Self {
        let mut row = Self { title: SharedString::default(), meta: SharedString::default(), lines: Vec::new(), doc: None, file_icon: "note", preview_lines };
        match (&e.content, &e.class) {
            (ClipContent::Image { mime, .. }, ClipClass::Image { width, height, screenshot }) => {
                row.title = if *screenshot { t("Screenshot") } else { t("Image") }.into();
                let format = mime.trim_start_matches("image/").to_uppercase();
                row.meta = if *width > 0 { format!("{format} · {width}×{height}").into() } else { format.into() };
            }
            (ClipContent::Image { mime, .. }, _) => {
                row.title = t("Image").into();
                row.meta = mime.trim_start_matches("image/").to_uppercase().into();
            }
            (ClipContent::Files { .. }, _) => {
                let paths = e.file_paths();
                let first = paths.first().cloned().unwrap_or_default();
                let name = first.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| first.display().to_string());
                row.title = if paths.len() > 1 { tf("{name} and {count} more", &[("name", &name), ("count", &(paths.len() - 1))]).into() } else { name.into() };
                row.meta = first.parent().map(tilde).unwrap_or_default().into();
                row.file_icon = if paths.len() > 1 { "folder" } else { file_icon(&first) };
            }
            (ClipContent::Text { text }, class) => {
                Self::fill_text(&mut row, e, text, text.chars().count(), line_count(text), class, preview_lines);
            }
            (ClipContent::TextFile { preview, chars, lines, .. }, class) => {
                Self::fill_text(&mut row, e, preview, *chars, *lines, class, preview_lines);
            }
        }
        row
    }

    fn fill_text(row: &mut Self, e: &ClipEntry, text: &str, chars: usize, lines: usize, class: &ClipClass, preview_lines: usize) {
        let kind_meta = |kind: &str| -> SharedString { tf("{kind} · {chars} chars", &[("kind", &kind), ("chars", &chars)]).into() };
        match class {
            ClipClass::Color { notation, rgba } => {
                row.title = text.trim().trim_end_matches(';').trim().to_string().into();
                let hex = format!("#{:02x}{:02x}{:02x}", rgba[0], rgba[1], rgba[2]);
                let shown = if notation == "hex" { format!("rgb({} {} {})", rgba[0], rgba[1], rgba[2]) } else { hex };
                row.meta = format!("{} · {shown}", notation.to_uppercase()).into();
            }
            ClipClass::Link { host } => {
                row.title = host.clone().into();
                let rest = text.trim().split_once("://").map_or(text.trim(), |(_, r)| r);
                row.meta = rest.to_string().into();
            }
            ClipClass::Files { .. } => {
                let paths: Vec<PathBuf> = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(mandara_services::clipboard::kind::uri_path).collect();
                let first = paths.first().cloned().unwrap_or_default();
                row.title = first.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().into();
                row.meta = first.parent().map(tilde).unwrap_or_default().into();
                row.file_icon = file_icon(&first);
            }
            ClipClass::Code { lang } => {
                row.title = e.preview(PREVIEW_CHARS).into();
                row.meta = lines_meta_count(&lang_name(lang), lines);
                row.lines = tinted(text, lang, preview_lines);
            }
            ClipClass::Css => {
                row.title = e.preview(PREVIEW_CHARS).into();
                row.meta = lines_meta_count("CSS", lines);
                row.lines = tinted(text, "css", preview_lines);
            }
            ClipClass::Markdown => {
                row.title = markdown::title_line(text).unwrap_or_else(|| e.preview(PREVIEW_CHARS)).into();
                row.meta = kind_meta(t("Markdown"));
                if preview_lines > 0 {
                    let source: String = text.lines().take(preview_lines * MD_SOURCE_LINES_PER_ROW).collect::<Vec<_>>().join("\n");
                    let cut = (0..=source.len().min(MD_SOURCE_BYTES)).rev().find(|i| source.is_char_boundary(*i)).unwrap_or(0);
                    row.doc = Some(Rc::new(compact(markdown::parse(&source[..cut]), preview_lines)));
                }
            }
            _ => {
                row.title = e.preview(PREVIEW_CHARS).into();
                row.meta = kind_meta(t("Text"));
            }
        }
    }
}

/// `inline` with every run bold (a heading drawn at body size).
fn emboldened(mut inline: markdown::Inline) -> markdown::Inline {
    if inline.spans.is_empty() && !inline.text.is_empty() {
        inline.spans.push(markdown::Span { range: 0..inline.text.len(), style: markdown::Style::default(), link: None });
    }
    for s in &mut inline.spans {
        s.style.bold = true;
    }
    inline
}

/// A Markdown head shrunk to at most `n` one-line blocks, so a row's
/// preview never cuts a line in half: headings become bold lines, a list
/// keeps one line per item (nested lists dropped), a code block or table
/// shows its first line, rules are skipped. With the box set to not wrap,
/// each kept block is exactly one line tall.
fn compact(doc: markdown::Doc, n: usize) -> markdown::Doc {
    use markdown::Block;
    let first_line = |inline: markdown::Inline| {
        let end = inline.text.find('\n').unwrap_or(inline.text.len());
        let spans = inline.spans.into_iter().filter(|s| s.range.start < end).map(|mut s| {
            s.range.end = s.range.end.min(end);
            s
        });
        markdown::Inline { spans: spans.collect(), text: inline.text[..end].to_string() }
    };
    let mut left = n;
    let mut out = Vec::new();
    for block in doc.blocks {
        if left == 0 {
            break;
        }
        let kept = match block {
            Block::Heading { text, .. } => Block::Paragraph(emboldened(first_line(text))),
            Block::Paragraph(text) => Block::Paragraph(first_line(text)),
            Block::Code { text, .. } => {
                let line = text.lines().next().unwrap_or_default().to_string();
                let style = markdown::Style { code: true, ..Default::default() };
                Block::Paragraph(markdown::Inline { spans: vec![markdown::Span { range: 0..line.len(), style, link: None }], text: line })
            }
            Block::Quote(inner) => match inner.into_iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }) {
                Some(p) => Block::Quote(vec![Block::Paragraph(first_line(p))]),
                None => continue,
            },
            Block::List { start, items } => {
                let items: Vec<markdown::Item> = items
                    .into_iter()
                    .take(left)
                    .map(|item| {
                        let lead = item.blocks.into_iter().find_map(|b| match b {
                            Block::Paragraph(p) | Block::Heading { text: p, .. } => Some(Block::Paragraph(first_line(p))),
                            _ => None,
                        });
                        markdown::Item { task: item.task, blocks: lead.into_iter().collect() }
                    })
                    .collect();
                left -= items.len().saturating_sub(1);
                Block::List { start, items }
            }
            Block::Table { head, .. } => {
                let text = head.into_iter().map(|c| c.text).collect::<Vec<_>>().join(" · ");
                Block::Paragraph(emboldened(markdown::Inline { text, spans: Vec::new() }))
            }
            Block::Rule => continue,
        };
        out.push(kept);
        left -= 1;
    }
    markdown::Doc { blocks: out }
}

/// Height of a compact Markdown preview of `n` lines: the lines plus, at
/// most, a block gap between each (list items sit closer).
pub(super) fn md_box_h(n: usize) -> f32 {
    MD_LINE_PX * n as f32 + MD_BLOCK_GAP_PX * n.saturating_sub(1) as f32
}

fn tinted(text: &str, lang: &str, n: usize) -> Vec<Line> {
    let mut block = false;
    head_lines(text, n)
        .into_iter()
        .map(|l| {
            let runs = tint::line(&l, lang, &mut block);
            Line { text: l.into(), runs }
        })
        .collect()
}

/// Whether the entry draws a multi-line preview at `preview_lines`.
fn previews(e: &ClipEntry, preview_lines: usize) -> bool {
    preview_lines > 0 && matches!(e.content, ClipContent::Text { .. } | ClipContent::TextFile { .. }) && matches!(e.class.kind(), Kind::Code | Kind::Css | Kind::Markdown)
}

/// A row's height (without an open collection picker).
pub fn row_h(e: &ClipEntry, preview_lines: usize, hero: bool) -> f32 {
    if matches!(e.content, ClipContent::Image { .. }) {
        return IMAGE_H;
    }
    if hero || !previews(e, preview_lines) {
        return TEXT_H;
    }
    let shown = match &e.content {
        ClipContent::Text { text } | ClipContent::TextFile { preview: text, .. } => shown_lines(text, preview_lines),
        _ => preview_lines,
    };
    let body = if e.class.kind() == Kind::Markdown { md_box_h(preview_lines) } else { CODE_LINE_PX * shown as f32 };
    ROW_PAD_Y_PX * 2.0 + PREVIEW_PAD_Y_PX * 2.0 + body + ROW_TEXT_GAP_PX + META_H_PX
}

/// A downscaled image preview, decoded off the UI thread.
pub enum Thumb {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

/// What a row needs from the panel besides its entry.
pub struct RowCx<'a> {
    pub index: usize,
    pub text: Option<&'a RowText>,
    pub thumb: Option<&'a Thumb>,
    pub mono: SharedString,
    pub preview_lines: usize,
    /// An image editor command is set (shows the edit button on images).
    pub can_edit: bool,
    /// The collection picker is open under this row.
    pub picking: bool,
    /// The keyboard selection is on this row.
    pub selected: bool,
    /// The panel's hero is this entry: the hero already states its age
    /// and detail, so the row draws title only beside its marks.
    pub hero: bool,
    /// Selection morph progress (0 = pill, 1 = settled): the panel owns
    /// the spring and reports where it has got to.
    pub sel_progress: f32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RowAction {
    Restore(bool),
    Pin,
    Delete,
    Edit,
    Pick,
}

/// A row clones its small target state into native event handlers.
pub trait RowActions: Clone + 'static {
    fn run(&self, action: RowAction, cx: &mut gpui::App);
}

fn tok_color(tok: Tok, palette: &MandaraPalette, selected: bool) -> Color {
    // On the selected row's filled primary the tokens go monochrome in
    // the on-primary ink; comments soften.
    if selected {
        return if tok == Tok::Comment { palette.on_primary.with_alpha(COMMENT_ALPHA) } else { palette.on_primary };
    }
    match tok {
        Tok::Keyword => readable(palette.primary, palette),
        Tok::Str => readable(palette.tertiary, palette),
        Tok::Number => readable(palette.warning_amber, palette),
        Tok::Comment => palette.on_surface_variant.with_alpha(COMMENT_ALPHA),
        Tok::Key => readable(palette.secondary, palette),
    }
}

pub(super) fn preview_box(e: &ClipEntry, r: &RowText, rcx: &RowCx, palette: &MandaraPalette) -> AnyElement {
    // As many lines as the entry has, up to the setting (see `row_h`).
    let n = r.lines.len().clamp(1, rcx.preview_lines.max(1)) as f32;
    // A nested tonal block: one step above the row's own surface.
    let shell = div()
        .w_full()
        .px(px(PREVIEW_PAD_X_PX))
        .py(px(PREVIEW_PAD_Y_PX))
        .rounded(px(crate::style::radius(PREVIEW_RADIUS_PX)))
        .bg((if rcx.selected { palette.on_primary.with_alpha(PREVIEW_SELECTED_ALPHA) } else { palette.surface_container }).hsla())
        .overflow_hidden();
    if let Some(doc) = &r.doc {
        let rcx_md = markdown::RenderCx { id: SharedString::from(format!("clip-md-{}", e.id)), on_toggle: None, mono: rcx.mono.clone() };
        return shell.h(px(md_box_h(rcx.preview_lines) + PREVIEW_PAD_Y_PX * 2.0)).whitespace_nowrap().child(markdown::render(doc, palette, &rcx_md)).into_any_element();
    }
    // Code reads left to right in every language.
    shell
        .h(px(CODE_LINE_PX * n + PREVIEW_PAD_Y_PX * 2.0))
        .font_family(rcx.mono.clone())
        .text_size(px(CODE_TEXT_PX))
        .line_height(px(CODE_LINE_PX))
        .text_left()
        .flex()
        .flex_col()
        .children(r.lines.iter().map(|l| {
            let highlights: Vec<(Range<usize>, HighlightStyle)> = l.runs.iter().map(|(range, tok)| (range.clone(), HighlightStyle { color: Some(tok_color(*tok, palette, rcx.selected).hsla()), ..Default::default() })).collect();
            div().h(px(CODE_LINE_PX)).whitespace_nowrap().overflow_hidden().child(StyledText::new(if l.text.is_empty() { SharedString::from(" ") } else { l.text.clone() }).with_highlights(highlights))
        }))
        .into_any_element()
}

/// The leading tile: thumbnail, colour swatch, file icon or kind badge.
fn lead(e: &ClipEntry, rcx: &RowCx, palette: &MandaraPalette) -> AnyElement {
    let badge = |icon_name: &'static str, kind: Kind| {
        let (fit, turn) = kind_fit(kind);
        shape_badge(icon_name, BADGE_PX, fit, turn, palette).into_any_element()
    };
    match (&e.content, &e.class) {
        (ClipContent::Image { .. }, _) => {
            let tile = div().w(px(THUMB_W_PX)).h(px(THUMB_H_PX)).flex_none().rounded(px(crate::style::radius(THUMB_RADIUS_PX)));
            match rcx.thumb {
                Some(Thumb::Ready(image)) => img(ImageSource::Render(image.clone())).w(px(THUMB_W_PX)).h(px(THUMB_H_PX)).flex_none().rounded(px(crate::style::radius(THUMB_RADIUS_PX))).object_fit(ObjectFit::Cover).into_any_element(),
                // Same-size skeleton while decoding: the row never reflows.
                Some(Thumb::Loading) | None => tile.bg(palette.surface_container_high.hsla()).into_any_element(),
                Some(Thumb::Failed) => tile.bg(palette.surface_container_high.hsla()).flex().items_center().justify_center().child(icon("image", BADGE_ICON_PX, palette.on_surface_variant)).into_any_element(),
            }
        }
        (_, ClipClass::Color { rgba, .. }) => {
            let fill = Color::from_rgba8(rgba[0], rgba[1], rgba[2], rgba[3]);
            div()
                .size(px(BADGE_PX))
                .flex_none()
                .rounded(px(crate::style::radius(BADGE_RADIUS_PX)))
                .bg(fill.hsla())
                .border_1()
                .border_color(palette.on_surface.with_alpha(SWATCH_RING_ALPHA).hsla())
                .into_any_element()
        }
        (ClipContent::Files { .. }, _) | (_, ClipClass::Files { .. }) => badge(rcx.text.map_or("folder", |r| r.file_icon), Kind::Files),
        (_, class) => badge(kind_icon(class.kind()), class.kind()),
    }
}

pub fn entry_row(e: &ClipEntry, rcx: &RowCx, palette: &MandaraPalette, actions: impl RowActions) -> AnyElement {
    let i = rcx.index;
    let selected = rcx.selected;
    // The selected row is the one filled primary button: its text takes
    // the on-primary ink, and hover keeps its fill instead of washing it.
    let ink = if selected { palette.on_primary } else { palette.on_surface };
    let meta_ink = if selected { ink.with_alpha(SELECTED_META_ALPHA) } else { palette.on_surface_variant };
    let hover = if selected { palette.primary } else { palette.surface_container };
    let is_image = matches!(e.content, ClipContent::Image { .. });
    let preview = !rcx.hero && previews(e, rcx.preview_lines);
    // The age is a number with a unit: tabular and kept left to right in
    // right-to-left layouts.
    let age = ltr_isolate(&ago(e.copied_at));
    // The age lives in the right column now, not at the meta line's end.
    let (title, meta) = match rcx.text {
        Some(r) => (r.title.clone(), r.meta.clone()),
        None => (SharedString::default(), SharedString::default()),
    };
    let mono_title = matches!(e.class.kind(), Kind::Code | Kind::Css | Kind::Color);
    let meta_el = div()
        .h(px(META_H_PX))
        .flex()
        .items_center()
        .text_size(px(text::BODY_S))
        .font_features(tabular_nums())
        .text_color(meta_ink.hsla())
        .text_start()
        .truncate()
        .child(meta);
    let title_el = div()
        .text_size(px(ROW_TITLE_PX))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink.hsla())
        .when(mono_title, |el| el.font_family(rcx.mono.clone()))
        .text_start()
        .truncate()
        .child(title);
    let body = match rcx.text {
        Some(r) if preview => div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(ROW_TEXT_GAP_PX)).child(preview_box(e, r, rcx, palette)).child(meta_el),
        _ if rcx.hero => div().flex_1().min_w(px(0.0)).child(title_el),
        _ => div().flex_1().min_w(px(0.0)).flex().flex_col().gap(px(ROW_TEXT_GAP_PX)).child(title_el).child(meta_el),
    };
    let quiet = palette.on_surface_variant.with_alpha(BUTTON_ALPHA);
    let in_collection = !e.collections.is_empty();
    let (restore, restore_right, pin, edit, pick) = (actions.clone(), actions.clone(), actions.clone(), actions.clone(), actions.clone());
    let delete = actions;
    // The actions float over the row's end while it is hovered (or its
    // collection picker is open), so the content gets the full width; a
    // pinned or collected entry keeps a quiet mark at the end instead.
    let group = SharedString::from(format!("clip-row-{i}"));
    // The right column: the age in mono over the kind word, with the
    // selection check, pin and collection dots beside the age. The
    // hovering actions pill floats over it while it rests there.
    let accent = readable(palette.primary, palette);
    let right = div()
        .w(px(ROW_RIGHT_W_PX))
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .gap(px(ROW_TEXT_GAP_PX))
        .child(
            div()
                .row()
                .items_center()
                .gap(px(MARK_GAP_PX))
                .when(selected, |el| el.child(div().opacity(rcx.sel_progress).flex_none().child(icon("check", CHECK_ICON_PX, ink))))
                .when(e.pinned, |el| el.child(icon("pin", MARK_ICON_PX, if selected { ink } else { accent })))
                .children(e.collections.iter().take(MAX_MARK_DOTS).map(|c| div().size(px(MARK_DOT_PX)).flex_none().rounded_full().bg(collection_tint(*c, palette).hsla())))
                .when(!rcx.hero, |el| {
                    el.child(
                        div()
                            .font_family(rcx.mono.clone())
                            .font_features(tabular_nums())
                            .text_size(px(ROW_AGE_TEXT_PX))
                            .font_weight(FontWeight::BOLD)
                            .text_color(ink.hsla())
                            .child(age),
                    )
                }),
        )
        .when(!rcx.hero, |el| {
            el.child(
                div()
                    .font_family(rcx.mono.clone())
                    .text_size(px(KINDWORD_TEXT_PX))
                    .font_weight(FontWeight::BOLD)
                    .text_color(meta_ink.hsla())
                    .child(tr(kind_label(e.class.kind())).to_uppercase()),
            )
        });
    let actions_pill = div()
        .row()
        .items_center()
        .gap(px(ACTIONS_GAP_PX))
        .p(px(ACTIONS_PAD_PX))
        .rounded_full()
        .bg(palette.surface_container_high.hsla())
        .shadow(vec![crate::plugins::panel_fx::glow(palette.surface_dim.with_alpha(ACTIONS_SHADOW_ALPHA), ACTIONS_SHADOW_BLUR_PX, 0.0, 2.0)]);
    let actions_pill = actions_pill
        .when(is_image && rcx.can_edit, |el| {
            el.child(icon_button(("clip-edit", i), "crop", ROW_BUTTON_PX, quiet, None, move |_, cx| {
                cx.stop_propagation();
                edit.run(RowAction::Edit, cx);
            }))
        })
        .child(icon_button(
            ("clip-collect", i),
            "folder",
            ROW_BUTTON_PX,
            if in_collection || rcx.picking { readable(palette.primary, palette) } else { quiet },
            rcx.picking.then(|| palette.primary.with_alpha(alpha(BADGE_ALPHA, palette))),
            move |_, cx| {
                cx.stop_propagation();
                pick.run(RowAction::Pick, cx);
            },
        ))
        .child(icon_button(("clip-pin", i), if e.pinned { "pin-off" } else { "pin" }, ROW_BUTTON_PX, if e.pinned { readable(palette.primary, palette) } else { quiet }, None, move |_, cx| {
            cx.stop_propagation();
            pin.run(RowAction::Pin, cx);
        }))
        .child(icon_button(("clip-del", i), "trash", ROW_BUTTON_PX, palette.urgent_coral, None, move |_, cx| {
            // Don't let the row's click (copy) fire too.
            cx.stop_propagation();
            delete.run(RowAction::Delete, cx);
        }));
    let overlay = div()
        .absolute()
        .inset_end(px(ROW_PAD_X_PX))
        .when(preview, |el| el.top(px(ROW_PAD_Y_PX)))
        .when(!preview, |el| el.top_0().bottom_0())
        .row()
        .items_center()
        .when(!rcx.picking, |el| el.invisible().group_hover(group.clone(), |s| s.visible()))
        .child(actions_pill);
    // One-line rows are pills; the selected one morphs toward the tall
    // rows' radius as its spring settles (tall rows are already there).
    let radius = if selected && !preview && !is_image {
        ROW_TEXT_RADIUS_PX + (ROW_RADIUS_PX - ROW_TEXT_RADIUS_PX) * rcx.sel_progress.clamp(0.0, 1.0)
    } else if preview || is_image {
        ROW_RADIUS_PX
    } else {
        ROW_TEXT_RADIUS_PX
    };
    div()
        .id(("clip", i))
        .group(group.clone())
        .relative()
        .h(px(row_h(e, rcx.preview_lines, rcx.hero)))
        .px(px(ROW_PAD_X_PX))
        .when(preview, |el| el.py(px(ROW_PAD_Y_PX)))
        .rounded(px(crate::style::radius(radius)))
        .row()
        .when(preview, |el| el.items_start())
        .when(!preview, |el| el.items_center())
        .gap(px(ROW_GAP_PX))
        .cursor_pointer()
        .when(selected, |el| el.bg(palette.primary.hsla()))
        .when(!selected, |el| el.bg(palette.surface_container_low.hsla()))
        .hover(move |s| s.bg(hover.hsla()))
        .active(|s| s.rounded(px(crate::style::radius(ROW_PRESS_RADIUS_PX))))
        .child(lead(e, rcx, palette))
        .child(body)
        .child(right)
        .child(overlay)
        .on_click(move |_, _, cx| restore.run(RowAction::Restore(false), cx))
        .on_mouse_down(MouseButton::Right, move |_, _, cx| restore_right.run(RowAction::Restore(true), cx))
        .into_any_element()
}

/// A stable tint per collection: the primary hue turned by the golden angle
/// for each id (OKLCH, so every tint keeps the theme's lightness).
pub fn collection_tint(id: u32, palette: &MandaraPalette) -> Color {
    const GOLDEN_ANGLE_DEG: f32 = 137.508;
    readable(palette.primary.rotate_hue(id as f32 * GOLDEN_ANGLE_DEG), palette)
}

/// The strip under a row that adds it to collections (or takes it out).
pub fn picker(e: &ClipEntry, collections: &[ClipCollection], palette: &MandaraPalette, on_toggle: Rc<dyn Fn(u32, bool, &mut gpui::App)>, on_new: Rc<dyn Fn(&mut gpui::Window, &mut gpui::App)>) -> AnyElement {
    let chips = collections.iter().map(|c| {
        let member = e.collections.contains(&c.id);
        let tint = collection_tint(c.id, palette);
        let (id, toggle) = (c.id, on_toggle.clone());
        div()
            .id(("clip-pick", u64::from(c.id)))
            .h(px(PICKER_CHIP_H_PX))
            .px(px(PICKER_PAD_X_PX))
            .flex_none()
            .rounded_full()
            .row()
            .items_center()
            .gap(px(PICKER_GAP_PX))
            .cursor_pointer()
            .text_size(px(text::BODY_S))
            .font_weight(if member { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .bg((if member { tint.with_alpha(PICKER_ACTIVE_ALPHA) } else { palette.surface_container_high }).hsla())
            .hover(move |s| s.bg(tint.with_alpha(PICKER_ACTIVE_ALPHA).hsla()))
            .child(if member { icon("check", PICKER_ICON_PX, tint).into_any_element() } else { div().size(px(PICKER_DOT_PX)).rounded_full().bg(tint.hsla()).into_any_element() })
            .child(c.name.clone())
            .on_click(move |_, _, cx| toggle(id, !member, cx))
            .into_any_element()
    });
    let new = div()
        .id("clip-pick-new")
        .h(px(PICKER_CHIP_H_PX))
        .px(px(PICKER_PAD_X_PX))
        .flex_none()
        .rounded_full()
        .row()
        .items_center()
        .gap(px(tokens::XS))
        .cursor_pointer()
        .text_size(px(text::BODY_S))
        .text_color(palette.on_surface_variant.hsla())
        .bg(palette.surface_container_high.hsla())
        .hover(|s| s.bg(wash(WASH_SOFT, palette).hsla()))
        .child(icon("plus", PICKER_ICON_PX, palette.on_surface_variant))
        .child(t("New collection"))
        .on_click(move |_, window, cx| on_new(window, cx));
    div()
        .id(("clip-picker", e.id))
        .h(px(PICKER_H))
        .pad_start(px(ROW_PAD_X_PX + BADGE_PX + ROW_GAP_PX))
        .overflow_x_scroll()
        .row()
        .items_center()
        .gap(px(PICKER_GAP_PX))
        .children(chips)
        .child(new)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_services::clipboard::kind::classify_text;

    fn entry(text: &str) -> ClipEntry {
        ClipEntry { id: 1, content: ClipContent::Text { text: text.into() }, copied_at: 0, pinned: false, app_id: String::new(), class: classify_text(text), collections: Vec::new() }
    }

    #[test]
    fn previews_by_kind() {
        let code = entry("\n\n    fn main() {\n    \tprintln!(\"hi\");\n    }\n");
        let r = RowText::of(&code, 2);
        assert_eq!(r.lines.iter().map(|l| l.text.to_string()).collect::<Vec<_>>(), ["fn main() {", "    println!(\"hi\");"]);
        assert!(r.lines[0].runs.iter().any(|(_, t)| *t == Tok::Keyword));
        assert!(row_h(&code, 2, false) > TEXT_H && row_h(&code, 0, false) == TEXT_H);
        let colour = entry("oklch(70% 0.15 250);");
        let r = RowText::of(&colour, 3);
        assert_eq!(r.title.as_ref(), "oklch(70% 0.15 250)");
        assert!(r.meta.starts_with("OKLCH · #"));
        assert_eq!(row_h(&colour, 3, false), TEXT_H);
        let link = entry("https://github.com/theHamdiz/mandara");
        let r = RowText::of(&link, 3);
        assert_eq!((r.title.as_ref(), r.meta.as_ref()), ("github.com", "github.com/theHamdiz/mandara"));
        let md = entry("# Plan\n\n- ship\n- rest");
        assert!(RowText::of(&md, 2).doc.is_some());
        assert!(RowText::of(&md, 0).doc.is_none());
        // Compact previews: a heading becomes a bold line, lists keep one
        // line per item, and the whole fits the line budget.
        let doc = compact(markdown::parse("## Corniche walk\n\n- [x] shells\n- [ ] lighthouse\n  - nested\n- [ ] sunset\n\n---\n\nAfter"), 3);
        let markdown::Block::Paragraph(head) = &doc.blocks[0] else { panic!("{doc:?}") };
        assert!(head.text == "Corniche walk" && head.spans.iter().all(|s| s.style.bold));
        let markdown::Block::List { items, .. } = &doc.blocks[1] else { panic!("{doc:?}") };
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].blocks.len(), 1, "nested lists are dropped");
        assert_eq!(doc.blocks.len(), 2);
        assert_eq!(compact(markdown::parse("```rust\nfn a() {}\nfn b() {}\n```\n\n> quote\n\nend"), 8).blocks.len(), 3);
        let spilled = ClipEntry {
            id: 99,
            content: ClipContent::TextFile {
                path: PathBuf::from("/tmp/spilled.txt"),
                preview: "fn big() {\n    let x = 1;\n}".into(),
                bytes: 4096,
                chars: 4096,
                lines: 420,
            },
            copied_at: 0,
            pinned: false,
            app_id: String::new(),
            class: ClipClass::Code { lang: "rust".into() },
            collections: Vec::new(),
        };
        let r = RowText::of(&spilled, 2);
        assert!(r.meta.contains("420"), "spilled code row reports true line count: {}", r.meta);
        assert!(row_h(&spilled, 2, false) > TEXT_H);
    }

    #[test]
    fn file_rows() {
        let e = ClipEntry {
            id: 2,
            content: ClipContent::Files { uris: vec!["file:///srv/demo/Pictures/harbour.png".into(), "file:///srv/demo/notes.md".into()] },
            copied_at: 0,
            pinned: false,
            app_id: String::new(),
            class: ClipClass::Files { count: 2 },
            collections: Vec::new(),
        };
        let r = RowText::of(&e, 3);
        assert_eq!(r.meta.as_ref(), "/srv/demo/Pictures");
        assert_eq!(r.file_icon, "folder");
        assert_eq!(file_icon(std::path::Path::new("a/b.PNG")), "image");
        assert_eq!(lang_name("javascript"), "JavaScript");
        assert_eq!(lang_name("rust"), "Rust");
        assert_eq!(lang_name("json"), "JSON");
    }
}
