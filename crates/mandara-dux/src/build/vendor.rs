//! Vendor artwork: loading installed app icons, framing or glyphing them, and
//! drawing the theme's app entries.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use sha2::Digest as _;
use crate::color::{self, Palette, Slot, Tile, TilesConfig};
use crate::error::{DuxError, Result};
use crate::ink::{self, Ink};
use crate::raster;
use crate::svg::{self, Document};
use crate::template::{self, Templates};
use crate::xdg::{self, AppRecord, Dirs, GlyphSource, Glyphs, VendorIcons};

use super::{
    FitConfig, Measures, PngChecks, RasterDiskCache, Report, SourceFile, Theme, as_finite_float, auto_cutout, build_own, build_own_aliases, cached_embed_raster, check_png_bytes, cut_auto_cutout,
    downsample_embed_raster, embed_raster_version, is_cacheable_raster_ext, read_source_bytes, read_svg, recipe_strings, resolve_inherits, tile_or_palette,
};

/// The symbolic icon head: a 16 × 16 canvas painting `currentColor`.
pub const SYMBOLIC_COLOR: &str = "#bebebe";
pub const SYMBOLIC_SPAN: f64 = 0.875;
pub const SYMBOLIC_HEAD: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\" viewBox=\"0 0 16 16\"><defs><style id=\"current-color-scheme\" type=\"text/css\">.ColorScheme-Text { color:#bebebe; }</style></defs>";

fn symbolic_refused(local: &str) -> bool {
    matches!(local, "mask" | "clipPath" | "filter" | "pattern" | "image" | "text" | "foreignObject" | "switch")
}

/// Whether a stylesheet uses paint the symbolic conversion cannot carry.
fn has_symbolic_refused_css(css: &str) -> bool {
    let lower = css.to_lowercase();
    if lower.contains("fill:none") || lower.contains("fill: none") {
        return true;
    }
    for key in ["clip-path", "mask", "filter"] {
        if lower.contains(&format!("{key}:")) || lower.contains(&format!("{key} :")) {
            return true;
        }
    }
    let mut from = 0;
    while let Some(at) = lower[from..].find("stroke") {
        let start = from + at;
        let rest = lower[start + "stroke".len()..].trim_start();
        if let Some(value) = rest.strip_prefix(':') {
            let value = value.trim_start();
            if !value.starts_with("none") {
                return true;
            }
        }
        from = start + "stroke".len();
    }
    false
}

/// Redraws a marked replacement-art plate with the active tile shape.
pub fn adapt_art_plate(content: &str, templates: Option<&Templates>) -> String {
    let Some(templates) = templates else { return content.to_string() };
    let Some((start, marked)) = find_marked_tag(content) else { return content.to_string() };
    let Some(fill_at) = marked.find("fill=\"") else { return content.to_string() };
    let fill_start = fill_at + "fill=\"".len();
    let Some(fill_len) = marked[fill_start..].find('"') else { return content.to_string() };
    let fill = &marked[fill_at..fill_start + fill_len + 1];
    let shapes: String = template::tile_shapes(templates.text()).into_iter().map(|shape| shape.replace("fill=\"@tile\"", fill)).collect();
    if shapes.is_empty() {
        return content.to_string();
    }
    format!("{}{shapes}{}", &content[..start], &content[start + marked.len()..])
}

/// The first self-closing tag carrying `data-dux-plate="true"` and its span.
fn find_marked_tag(content: &str) -> Option<(usize, &str)> {
    let mut from = 0;
    while let Some(idx) = content[from..].find("<") {
        let start = from + idx;
        let gt = content[start..].find('>')?;
        let end = start + gt + 1;
        let tag = &content[start..end];
        if tag.ends_with("/>") && !tag[1..tag.len() - 1].contains('<') && tag.contains("data-dux-plate=\"true\"") {
            return Some((start, tag));
        }
        from = end;
    }
    None
}

/// Loads `source` once and renders it as inline SVG or raster markup for each
/// slot.
pub fn vendor_contents(assets: &crate::assets::Assets, png_checks: &PngChecks, source: &SourceFile, slots: &[Slot]) -> Result<(&'static str, Vec<String>)> {
    let (kind, emit) = prepare_vendor_contents(assets, png_checks, None, false, source, slots)?;
    Ok((kind, emit()?))
}

/// Checks the source while deferring raster scaling and embedding until the
/// caller knows the art will be emitted.
pub fn prepare_vendor_contents<'a>(
    assets: &'a crate::assets::Assets,
    png_checks: &'a PngChecks,
    raster_cache: Option<&'a RasterDiskCache>,
    downsample: bool,
    source: &SourceFile,
    slots: &[Slot],
) -> Result<(&'static str, Box<dyn FnOnce() -> Result<Vec<String>> + 'a>)> {
    let slots = slots.to_vec();
    let mut source = source.clone();
    let mut entry = super::RasterCacheEntry::default();
    let mut downsample = downsample;
    if downsample
        && let Some(cache) = raster_cache
        && let Some(path) = source.disk_path.as_deref().and_then(|p| p.to_str())
        && is_cacheable_raster_ext(path)
    {
        entry = cache.entry(path, &embed_raster_version());
        let (cached, w, h, hit) = cached_embed_raster(&entry, Some(png_checks)).unwrap_or_default();
        if !cached.is_empty() {
            return Ok(("raster", Box::new(move || {
                cache.use_entry(&entry);
                raster_markups("image/png", &cached, w, h, &slots)
            })));
        }
        if !entry.source.is_empty() {
            source.disk_path = Some(entry.source.clone().into());
        }
        if hit {
            downsample = false;
        }
    }
    let data = read_source_bytes(assets, &source)?;
    if raster::sniff(&data) == "svg" {
        let mut doc = Document::parse(&data)?;
        tighten_view_box(&mut doc)?;
        let markups = svg::inline_svg_slots(&doc, &slots, true)?;
        return Ok(("svg", Box::new(move || Ok(markups))));
    }
    let mut kind = raster::sniff(&data);
    let mut data = data;
    let (mime, w, h) = match kind {
        "png" => {
            let (w, h) = check_png_bytes(Some(png_checks), &data)?;
            ("image/png", w, h)
        }
        "jpeg" => {
            let (w, h) = raster::jpeg_size(&data)?;
            ("image/jpeg", w, h)
        }
        "xpm" => {
            let (png, w, h) = raster::xpm_to_png(&data)?;
            data = png;
            kind = "png";
            entry = super::RasterCacheEntry::default();
            ("image/png", w as u32, h as u32)
        }
        _ => return Err(DuxError::skip("unsupported-format")),
    };
    let mime = mime.to_string();
    Ok(("raster", Box::new(move || {
        if let Some(cache) = raster_cache {
            cache.use_entry(&entry);
        }
        if downsample
            && w.max(h) > raster::EMBED_RASTER_SIDE
            && let Some((m, out, ow, oh)) = downsample_embed_raster(&entry, kind, &data, Some(png_checks))
        {
            return raster_markups(&m, &out, ow, oh, &slots);
        }
        raster_markups(&mime, &data, w, h, &slots)
    })))
}

/// How far the art must fall short of its canvas before the viewBox is
/// tightened: a little padding is normal optical spacing.
pub const TIGHTEN_BELOW: f64 = 0.88;

/// Replaces the root viewBox with the drawn extent when the art leaves a real
/// margin around itself, so a logo drawn small in a big canvas still fills its
/// tile. Clamped to the original box; unknown geometry is left alone.
pub fn tighten_view_box(doc: &mut Document) -> Result<()> {
    let root = doc.root();
    let Some(vb) = color::parse_view_box(doc.attr(root, "viewBox")) else { return Ok(()) };
    if vb[2] <= 0.0 || vb[3] <= 0.0 {
        return Ok(());
    }
    let Some(extent) = svg::svg_extent(doc)? else { return Ok(()) };
    let x0 = extent[0].max(vb[0]);
    let y0 = extent[1].max(vb[1]);
    let x1 = extent[2].min(vb[0] + vb[2]);
    let y1 = extent[3].min(vb[1] + vb[3]);
    if x1 <= x0 || y1 <= y0 {
        return Ok(());
    }
    let (w, h) = (x1 - x0, y1 - y0);
    if w.max(h) >= TIGHTEN_BELOW * vb[2].max(vb[3]) {
        return Ok(());
    }
    doc.set_attr(root, "viewBox", &format!("{} {} {} {}", color::fmt_num(x0, 4), color::fmt_num(y0, 4), color::fmt_num(w, 4), color::fmt_num(h, 4)));
    Ok(())
}

fn raster_markups(mime: &str, data: &[u8], w: u32, h: u32, slots: &[Slot]) -> Result<Vec<String>> {
    slots.iter().map(|slot| raster::image_markup(mime, data, w, h, *slot)).collect()
}

/// Loads `source` and renders it into a single slot: `(kind, markup)`.
pub fn vendor_content(assets: &crate::assets::Assets, png_checks: &PngChecks, source: &SourceFile, slot: Slot) -> Result<(&'static str, String)> {
    let (kind, markups) = vendor_contents(assets, png_checks, source, &[slot])?;
    Ok((kind, markups.into_iter().next().unwrap_or_default()))
}

/// A loaded vendor icon: inline markup now, or raster markup on demand.
#[derive(Default)]
pub struct LoadedVendor<'a> {
    pub kind: &'static str,
    pub content: String,
    pub bare: String,
    pub emit_raster: Option<Box<dyn FnOnce() -> Result<Vec<String>> + 'a>>,
}

/// A source file a name is expected to come from.
#[derive(Clone, Debug)]
pub struct LikelySource {
    pub name: String,
    pub source: SourceFile,
}

/// A record's icon candidates in lookup order, paths last.
pub fn sorted_record_icons(record: &AppRecord) -> Vec<String> {
    let mut icons = record.icons.clone();
    icons.sort_by(|a, b| {
        let (pa, pb) = (xdg::is_icon_path(a), xdg::is_icon_path(b));
        if pa != pb { pa.cmp(&pb) } else { a.cmp(b) }
    });
    icons
}

/// Finds the first usable source for `name`, skipping unreadable candidates.
pub fn resolve_vendor_source<'a>(
    name: &str,
    record: &AppRecord,
    icons: &VendorIcons<'_>,
    assets: &crate::assets::Assets,
    taken: bool,
    mut load: impl FnMut(&SourceFile) -> Result<LoadedVendor<'a>>,
) -> Result<(SourceFile, LoadedVendor<'a>)> {
    if !color::valid_name(name) {
        return Err(DuxError::skip("bad-name"));
    }
    if taken {
        return Err(DuxError::skip("own-icon"));
    }
    let mut candidates: Vec<SourceFile> = Vec::new();
    if let Some(art) = super::art_override(assets, name) {
        candidates.push(art);
    }
    for icon in sorted_record_icons(record) {
        match icons.resolve(&icon) {
            Ok(path) => candidates.push(SourceFile { disk_path: Some(path.into()), ..Default::default() }),
            Err(err) => {
                if err.skip_reason().is_none() {
                    return Err(err);
                }
            }
        }
    }
    let mut first_skip: Option<DuxError> = None;
    for candidate in &candidates {
        match load(candidate) {
            Ok(loaded) => return Ok((candidate.clone(), loaded)),
            Err(err) => match err.skip_reason() {
                Some(_) => first_skip = first_skip.or(Some(err)),
                None => return Err(err),
            },
        }
    }
    Err(first_skip.unwrap_or_else(|| DuxError::skip("not-found")))
}

/// Predicts the source file each non-own app icon will use, for cache
/// prefetching.
pub fn likely_sources(wanted: &HashMap<String, AppRecord>, icons: &VendorIcons<'_>, assets: &crate::assets::Assets, taken: &HashMap<String, String>) -> Vec<LikelySource> {
    let mut names: Vec<&String> = wanted.keys().collect();
    names.sort();
    let mut found = Vec::new();
    for name in names {
        if taken.contains_key(name) || name.starts_with(color::OUR_APPS) {
            continue;
        }
        if let Some(art) = super::art_override(assets, name) {
            found.push(LikelySource { name: name.clone(), source: art });
            continue;
        }
        for icon in sorted_record_icons(&wanted[name]) {
            if let Ok(path) = icons.resolve(&icon) {
                found.push(LikelySource { name: name.clone(), source: SourceFile { disk_path: Some(path.into()), ..Default::default() } });
                break;
            }
        }
    }
    found
}

/// Swaps a too-small raster source for a scalable icon of the same name when
/// one exists.
pub fn upgrade_source<'a>(
    name: &str,
    record: &AppRecord,
    source: SourceFile,
    loaded: LoadedVendor<'a>,
    icons: &VendorIcons<'_>,
    minimum: u32,
    mut load: impl FnMut(&SourceFile) -> Result<LoadedVendor<'a>>,
) -> Result<(SourceFile, LoadedVendor<'a>, bool)> {
    let Some(path) = source.disk_path.as_deref() else { return Ok((source, loaded, false)) };
    if minimum == 0 || source.from_art {
        return Ok((source, loaded, false));
    }
    let Some(side) = raster::raster_side(path) else { return Ok((source, loaded, false)) };
    if side >= minimum {
        return Ok((source, loaded, false));
    }
    let Some(better) = icons.scalable(&xdg::glyph_names(name, record)) else { return Ok((source, loaded, false)) };
    let better_source = SourceFile { disk_path: Some(better.into()), ..Default::default() };
    match load(&better_source) {
        Ok(better_loaded) => Ok((better_source, better_loaded, true)),
        Err(err) if err.skip_reason().is_some() => Ok((source, loaded, false)),
        Err(err) => Err(err),
    }
}

/// The uppercase initial letter or digit from a desktop entry's names, or
/// from the icon name.
pub fn monogram_letter(name: &str, record: &AppRecord) -> String {
    let mut keys: Vec<&String> = record.labels.keys().collect();
    keys.sort();
    let mut firsts: Vec<char> = Vec::new();
    let mut counts: HashMap<char, i32> = HashMap::new();
    for key in keys {
        if let Some(ch) = record.labels[key].chars().find(|ch| ch.is_alphabetic() || ch.is_numeric()) {
            let upper = ch.to_uppercase().next().unwrap_or(ch);
            firsts.push(upper);
            *counts.entry(upper).or_insert(0) += 1;
        }
    }
    if let Some(&first) = firsts.first() {
        let mut best = first;
        let mut best_count = counts[&best];
        for &ch in &firsts[1..] {
            if counts[&ch] > best_count {
                best = ch;
                best_count = counts[&ch];
            }
        }
        return best.to_string();
    }
    name.chars().find(|ch| ch.is_alphabetic() || ch.is_numeric()).map(|ch| ch.to_uppercase().next().unwrap_or(ch).to_string()).unwrap_or_else(|| "?".to_string())
}

/// A centred bold sans letter spanning `size` of the 64 × 64 canvas.
pub fn monogram_markup(letter: &str, fill: &str, size: f64) -> String {
    let size = if size == 0.0 { color::MONOGRAM_SIZE } else { size };
    let cap_height = color::CANVAS * size;
    format!(
        "<text x=\"{}\" y=\"{}\" fill=\"{fill}\" font-family=\"sans-serif\" font-size=\"{}\" font-weight=\"bold\" text-anchor=\"middle\">{}</text>",
        color::fmt_num(color::CANVAS / 2.0, 4),
        color::fmt_num((color::CANVAS + cap_height) / 2.0, 4),
        color::fmt_num(cap_height / color::MONOGRAM_CAP, 4),
        color::esc_text(letter)
    )
}

pub fn is_fit_style(style: &str) -> bool {
    ink::FIT_STYLES.contains(&style)
}

/// Whether a glyph style is one of the glyph drawing styles.
pub fn is_glyph_style(style: &str) -> bool {
    color::GLYPH_STYLES.contains(&style)
}

/// Draws one app's glyph from the best available source: own, curated,
/// symbolic or theme-symbolic art, a cutout, a guessed glyph, or a monogram.
/// Returns `(stage, framed, bare)`.
#[allow(clippy::too_many_arguments)]
pub fn app_glyph(
    name: &str,
    record: &AppRecord,
    source: &SourceFile,
    source_kind: &str,
    assets: &crate::assets::Assets,
    glyphs: &Glyphs<'_>,
    tile: &Tile,
    palette: &Palette,
    monogram: Option<&str>,
    scale: f64,
    measures: &Measures,
    auto_cutouts: Option<&RasterDiskCache>,
) -> Result<(String, String, String)> {
    let glyph_color = tile.glyph.clone();
    let bare_color = if tile.bare.is_empty() { palette.tile.clone() } else { tile.bare.clone() };
    let drawn = |doc: &Document, alpha_row: [f64; 5]| -> Result<(String, String)> {
        let markups = svg::fit_glyph_sizes(doc, &[color::GLYPH_SIZE * scale, color::BARE_GLYPH_SIZE], true)?;
        let fg = color::glyph_wrap(&markups[0], &glyph_color, Some(alpha_row))?;
        let bg = color::glyph_wrap(&markups[1], &bare_color, Some(alpha_row))?;
        Ok((fg, bg))
    };
    let names = xdg::glyph_names(name, record);

    let try_glyph = |stage: &str, candidate: &SourceFile, ok: bool| -> Result<Option<(String, String, String)>> {
        if !ok {
            return Ok(None);
        }
        let mut doc = match read_svg(assets, candidate) {
            Ok(doc) => doc,
            Err(err) if err.skip_reason().is_some() => return Ok(None),
            Err(err) => return Err(err),
        };
        svg::clean_symbolic(&mut doc);
        match drawn(&doc, color::SOLID_ALPHA) {
            Ok((fg, bg)) => Ok(Some((stage.to_string(), fg, bg))),
            Err(err) if err.skip_reason().is_some() => Ok(None),
            Err(err) => Err(err),
        }
    };

    if name.starts_with(color::OUR_APPS)
        && let Some(own) = glyphs.own(name)
        && let Some(found) = try_glyph("own", &SourceFile { src_rel: own, ..Default::default() }, true)?
    {
        return Ok(found);
    }

    let curated = glyphs.curated(&names)?;
    if !curated.is_empty()
        && let Some(found) = try_glyph("curated", &SourceFile { src_rel: curated, ..Default::default() }, true)?
    {
        return Ok(found);
    }

    let (symbolic_source, symbolic_ok) = if source_kind == "svg" && source.base_name().ends_with(xdg::SYMBOLIC_SUFFIX) {
        (source.clone(), true)
    } else {
        match glyphs.symbolic(&names) {
            Some(path) => (SourceFile { disk_path: Some(path.into()), ..Default::default() }, true),
            None => (SourceFile::default(), false),
        }
    };
    if let Some(found) = try_glyph("symbolic", &symbolic_source, symbolic_ok)? {
        return Ok(found);
    }

    if let Some(themed) = glyphs.theme_symbolic(&names)
        && let Some(found) = try_glyph("theme-symbolic", &SourceFile { disk_path: Some(themed.into()), ..Default::default() }, true)?
    {
        return Ok(found);
    }

    if let Some(monogram) = monogram {
        return Ok((
            "monogram".to_string(),
            monogram_markup(monogram, &glyph_color, color::MONOGRAM_SIZE),
            monogram_markup(monogram, &bare_color, color::MONOGRAM_SIZE * color::BARE_GLYPH_SIZE / color::GLYPH_SIZE),
        ));
    }

    let mut source_doc: Option<Document> = None;
    if source_kind == "svg" {
        match read_svg(assets, source) {
            Ok(doc) => source_doc = Some(doc),
            Err(err) if err.skip_reason().is_none() => return Err(err),
            Err(_) => {}
        }
    }
    if let Some(doc) = &mut source_doc {
        match svg::strip_svg_plate(doc) {
            Ok(true) => match drawn(doc, color::SOLID_ALPHA) {
                Ok((fg, bg)) => return Ok(("plate".to_string(), fg, bg)),
                Err(err) if err.skip_reason().is_some() => {
                    // A rejected stripped glyph must fall back to the complete SVG.
                    match read_svg(assets, source) {
                        Ok(doc) => source_doc = Some(doc),
                        Err(err) if err.skip_reason().is_none() => return Err(err),
                        Err(_) => source_doc = None,
                    }
                }
                Err(err) => return Err(err),
            },
            Err(err) if err.skip_reason().is_none() => return Err(err),
            _ => {}
        }
    }

    // Guessed glyphs below are kept only when they read; the rest fall back to tinted art.
    if let Some(cutouts) = auto_cutouts
        && tile.cutout.is_empty()
        && source_kind == "raster"
        && let Some(path) = source.disk_path.as_deref().and_then(|path| path.to_str())
        && let Some((data, dims)) = auto_cutout(cutouts, path, measures.png_checker())
    {
        let mask = svg::CutoutMask::new(&data, dims[0], dims[1]);
        return Ok(("cutout".to_string(), mask.markup(color::GLYPH_SIZE, &glyph_color), mask.markup(color::BARE_GLYPH_SIZE, &bare_color)));
    }
    if !tile.cutout.is_empty()
        && let Some(mask) = measures.cutout_mask(&tile.cutout)
    {
        return Ok(("cutout".to_string(), mask.markup(color::GLYPH_SIZE, &glyph_color), mask.markup(color::BARE_GLYPH_SIZE, &bare_color)));
    }

    if let Some(doc) = &source_doc {
        match measures.glyph_guess(source, doc, color::GLYPH_SIZE * scale) {
            Ok(guess) if guess.readable => match drawn(doc, guess.row) {
                Ok((fg, bg)) => return Ok((guess.stage, fg, bg)),
                Err(err) if err.skip_reason().is_none() => return Err(err),
                Err(_) => {}
            },
            Ok(_) => {}
            Err(err) if err.skip_reason().is_none() => return Err(err),
            Err(_) => {}
        }
    }
    Ok(("tinted".to_string(), String::new(), String::new()))
}

/// One drawn shape as symbolic markup, or `None` for shapes that paint nothing.
pub fn symbolic_shape(doc: &Document, shape: &svg::Shape) -> Result<Option<String>> {
    let (filled, stroked) = svg::paints(&shape.state);
    if stroked {
        return Err(DuxError::skip("symbolic-stroke"));
    }
    if !filled {
        return Ok(None);
    }
    let mut geom: Vec<(&str, String)> = Vec::new();
    let mut local = shape.local.as_str();
    match local {
        "polygon" | "polyline" => {
            local = "path";
            geom.push(("d", format!("M{}Z", doc.attr(shape.element, "points").trim())));
        }
        "ellipse" => {
            let cx = svg::parse_length(doc.attr(shape.element, "cx")).unwrap_or(0.0);
            let cy = svg::parse_length(doc.attr(shape.element, "cy")).unwrap_or(0.0);
            let rx = svg::parse_length(doc.attr(shape.element, "rx")).unwrap_or(0.0);
            let ry = svg::parse_length(doc.attr(shape.element, "ry")).unwrap_or(0.0);
            local = "path";
            let f = |v: f64| color::fmt_num(v, 4);
            geom.push(("d", format!("M{} {}A{} {} 0 1 0 {} {}A{} {} 0 1 0 {} {}Z", f(cx - rx), f(cy), f(rx), f(ry), f(cx + rx), f(cy), f(rx), f(ry), f(cx - rx), f(cy))));
        }
        "path" => {
            if let Some(v) = doc.lookup_attr(shape.element, "d") {
                geom.push(("d", v.to_string()));
            }
        }
        "rect" => {
            for key in ["x", "y", "width", "height", "rx", "ry"] {
                if let Some(v) = doc.lookup_attr(shape.element, key) {
                    geom.push((key, v.to_string()));
                }
            }
        }
        "circle" => {
            for key in ["cx", "cy", "r"] {
                if let Some(v) = doc.lookup_attr(shape.element, key) {
                    geom.push((key, v.to_string()));
                }
            }
        }
        _ => return Err(DuxError::skip("symbolic-shape")),
    }
    if geom.iter().any(|(_, val)| val.contains('%')) {
        return Err(DuxError::skip("symbolic-shape"));
    }
    let mut attrs = vec![format!("class=\"ColorScheme-Text\" fill=\"{SYMBOLIC_COLOR}\" style=\"fill:currentColor\"")];
    if shape.state.get("fill-rule").is_some_and(|rule| rule.trim() == "evenodd") {
        attrs.push("fill-rule=\"evenodd\"".to_string());
    }
    let opacity = svg::opacity(shape.state.get("opacity").map_or("", String::as_str)) * svg::opacity(shape.state.get("fill-opacity").map_or("", String::as_str));
    if opacity < 1.0 {
        attrs.push(format!("opacity=\"{}\"", color::fmt_num(opacity, 4)));
    }
    if shape.ctm != svg::Matrix::IDENTITY {
        let values: Vec<String> = shape.ctm.0.iter().map(|v| color::fmt_num(*v, 6)).collect();
        attrs.push(format!("transform=\"matrix({})\"", values.join(" ")));
    }
    for (key, val) in &geom {
        attrs.push(format!("{key}=\"{}\"", color::esc_attr(val)));
    }
    Ok(Some(format!("<{local} {}/>", attrs.join(" "))))
}

/// Builds a GTK/KDE-recolorable 16 × 16 symbolic SVG from filled vector
/// shapes in `doc`.
pub fn symbolic_icon(doc: &Document) -> Result<String> {
    for id in doc.iter() {
        let el = doc.element(id);
        if el.local.is_empty() {
            continue;
        }
        if symbolic_refused(&el.local) {
            return Err(DuxError::skip("symbolic-effects"));
        }
        if el.local == "style" && has_symbolic_refused_css(&doc.iter_text(id)) {
            return Err(DuxError::skip("symbolic-effects"));
        }
        for attr in ["clip-path", "mask", "filter"] {
            let v = doc.attr(id, attr).trim();
            if !v.is_empty() && v != "none" {
                return Err(DuxError::skip("symbolic-effects"));
            }
        }
        if has_symbolic_refused_css(doc.attr(id, "style")) {
            return Err(DuxError::skip("symbolic-effects"));
        }
    }
    if !svg::svg_reliable(doc, None) {
        return Err(DuxError::skip("symbolic-effects"));
    }
    let all_shapes = svg::shapes(doc)?;
    let mut out = String::new();
    for shape in &all_shapes {
        if let Some(part) = symbolic_shape(doc, shape)? {
            out.push_str(&part);
        }
    }
    let Some(extent) = svg::svg_extent(doc)? else { return Err(DuxError::skip("empty")) };
    if out.is_empty() || extent[2] <= extent[0] || extent[3] <= extent[1] {
        return Err(DuxError::skip("empty"));
    }
    let span = (extent[2] - extent[0]).max(extent[3] - extent[1]);
    let scale = 16.0 * SYMBOLIC_SPAN / span;
    let shift_x = 8.0 - scale * (extent[0] + extent[2]) / 2.0;
    let shift_y = 8.0 - scale * (extent[1] + extent[3]) / 2.0;
    Ok(format!("{SYMBOLIC_HEAD}<g transform=\"translate({} {}) scale({})\">{out}</g></svg>\n", color::fmt_num(shift_x, 4), color::fmt_num(shift_y, 4), color::fmt_num(scale, 6)))
}

/// An app's symbolic icon from own, curated, symbolic or theme-symbolic art.
pub fn app_symbolic(name: &str, record: &AppRecord, source: &SourceFile, has_source: bool, assets: &crate::assets::Assets, glyphs: &Glyphs<'_>) -> Result<Option<(String, String)>> {
    let names = xdg::glyph_names(name, record);
    let own_symbolic = has_source && source.base_name().ends_with(xdg::SYMBOLIC_SUFFIX);

    let try_candidate = |candidate: &SourceFile, ok: bool| -> Result<Option<String>> {
        if !ok {
            return Ok(None);
        }
        let mut doc = match read_svg(assets, candidate) {
            Ok(doc) => doc,
            Err(err) if err.skip_reason().is_some() => return Ok(None),
            Err(err) => return Err(err),
        };
        svg::clean_symbolic(&mut doc);
        match symbolic_icon(&doc) {
            Ok(doc) => Ok(Some(doc)),
            Err(err) if err.skip_reason().is_some() => Ok(None),
            Err(err) => Err(err),
        }
    };

    if name.starts_with(color::OUR_APPS)
        && let Some(rel) = glyphs.own(name)
        && let Some(doc) = try_candidate(&SourceFile { src_rel: rel, ..Default::default() }, true)?
    {
        return Ok(Some(("own".to_string(), doc)));
    }
    let curated = glyphs.curated(&names)?;
    if !curated.is_empty()
        && let Some(doc) = try_candidate(&SourceFile { src_rel: curated, ..Default::default() }, true)?
    {
        return Ok(Some(("curated".to_string(), doc)));
    }
    let symbolic = if own_symbolic {
        try_candidate(source, true)?
    } else if let Some(path) = glyphs.symbolic(&names) {
        try_candidate(&SourceFile { disk_path: Some(path.into()), ..Default::default() }, true)?
    } else {
        None
    };
    if let Some(doc) = symbolic {
        return Ok(Some(("symbolic".to_string(), doc)));
    }
    if let Some(path) = glyphs.theme_symbolic(&names)
        && let Some(doc) = try_candidate(&SourceFile { disk_path: Some(path.into()), ..Default::default() }, true)?
    {
        return Ok(Some(("theme-symbolic".to_string(), doc)));
    }
    Ok(None)
}

/// Writes `<name>-symbolic` icons and unshadowed aliases for built apps.
#[allow(clippy::too_many_arguments)]
pub fn build_app_symbolics(theme: &mut Theme, assets: &crate::assets::Assets, apps: &[BuiltGlyphApp], glyphs: &Glyphs<'_>, shadows: &HashSet<String>, reserved: &HashSet<String>, report: &mut Report) -> Result<()> {
    let mut sorted_apps = apps.to_vec();
    sorted_apps.sort_by(|a, b| a.name.cmp(&b.name));
    fn free(theme: &Theme, shadows: &HashSet<String>, reserved: &HashSet<String>, name: &str) -> bool {
        let target = format!("{name}-symbolic");
        !shadows.contains(name) && !reserved.contains(&target) && !theme.names.contains_key(&target)
    }
    for app in sorted_apps {
        if app.name.ends_with("-symbolic") || !free(theme, shadows, reserved, &app.name) {
            continue;
        }
        let Some((_, doc)) = app_symbolic(&app.name, &app.record, &app.source, app.has_source, assets, glyphs)? else { continue };
        let target = format!("{}-symbolic", app.name);
        theme.add_symbolic("apps", &target, &doc);
        report.count("symbolic");
        let mut aliases = app.record.aliases.clone();
        aliases.sort();
        for alias in aliases {
            if free(theme, shadows, reserved, &alias) {
                theme.add_alias(&format!("{alias}-symbolic"), &target, "");
            }
        }
    }
    Ok(())
}

/// Exposes embedded art to path-based logo samplers by writing it to the cache.
pub fn cache_art_source(dirs: &Dirs, assets: &crate::assets::Assets, source: &SourceFile) -> Result<String> {
    let data = read_source_bytes(assets, source)?;
    let mut hasher = sha2::Sha256::new();
    hasher.update(&data);
    let sum = hasher.finalize();
    let dir = xdg::dirs::join_path(&[&dirs.cache_home, "dux-icons", "art"]);
    std::fs::create_dir_all(&dir).map_err(|e| DuxError::build(format!("cannot write to {dir}: {e}")))?;
    let name = format!("{}-{}", hex(&sum[..8]), source.base_name());
    let out = xdg::dirs::join_path(&[&dir, &name]);
    if std::fs::metadata(&out).is_ok_and(|info| info.is_file() && info.len() == data.len() as u64) {
        return Ok(out);
    }
    let tmp = xdg::dirs::join_path(&[&dir, &format!(".art-{}.tmp", std::process::id())]);
    std::fs::write(&tmp, &data).map_err(|e| DuxError::build(e.to_string()))?;
    if let Err(err) = std::fs::rename(&tmp, &out) {
        let _ = std::fs::remove_file(&tmp);
        return Err(DuxError::build(err.to_string()));
    }
    Ok(out)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A built app entry, carried to the symbolic pass.
#[derive(Clone, Debug)]
pub struct BuiltGlyphApp {
    pub name: String,
    pub record: AppRecord,
    pub source: SourceFile,
    pub has_source: bool,
}

fn slot_for(name: &str, recipe: &Map<String, Value>, name_slot: &mut Option<Slot>) -> Result<Slot> {
    if let Some(slot) = *name_slot {
        return Ok(slot);
    }
    let slot = super::layout_for("apps", name, recipe, false)?;
    *name_slot = Some(slot);
    Ok(slot)
}

/// Draws every installed desktop app's icon into `theme`, recording counts,
/// skips, fits and stages.
#[allow(clippy::too_many_arguments)]
pub fn build_vendor(
    theme: &mut Theme,
    recipe: &Map<String, Value>,
    dirs: &Dirs,
    assets: &crate::assets::Assets,
    templates: &Templates,
    palette: &Palette,
    app_style: &str,
    report: &mut Report,
    tiles: &TilesConfig,
    own_tone: Option<f64>,
    own_tile: &str,
    monograms: bool,
    small: Option<&Templates>,
    symbolic: bool,
    fit: FitConfig,
) -> Result<()> {
    let inherits = resolve_inherits(&[], recipe)?;
    let raster_cache = RasterDiskCache::new(&dirs.cache_home, "rasters");
    build_vendor_with_measures(
        theme,
        recipe,
        dirs,
        assets,
        templates,
        palette,
        app_style,
        report,
        tiles,
        own_tone,
        own_tile,
        monograms,
        small,
        symbolic,
        &inherits,
        fit,
        None,
        None,
        raster_cache.as_ref(),
    )
}

/// [`build_vendor`] with pre-opened caches (for a session that measures once).
#[allow(clippy::too_many_arguments)]
pub fn build_vendor_with_measures(
    theme: &mut Theme,
    recipe: &Map<String, Value>,
    dirs: &Dirs,
    assets: &crate::assets::Assets,
    templates: &Templates,
    palette: &Palette,
    app_style: &str,
    report: &mut Report,
    tiles: &TilesConfig,
    own_tone: Option<f64>,
    own_tile: &str,
    monograms: bool,
    small: Option<&Templates>,
    symbolic: bool,
    inherits: &[String],
    fit: FitConfig,
    existing_measures: Option<&Measures>,
    auto_cutouts: Option<&RasterDiskCache>,
    raster_cache: Option<&RasterDiskCache>,
) -> Result<()> {
    let own_tile = if own_tile.is_empty() { "theme" } else { own_tile };
    let fitting = is_fit_style(app_style) && (fit.optical || fit.bleed);
    let mut wants: Vec<&str> = Vec::new();
    if app_style == "tinted" {
        wants.push("tones");
    }
    if fitting {
        wants.push("ink");
    }
    if small.is_some() {
        wants.push("small");
    }
    let owned_measures = existing_measures.is_none().then(|| Measures::new(Some(dirs), Some(assets.clone()), &wants));
    let measures: &Measures = match existing_measures {
        Some(measures) => {
            measures.set_wants(&wants);
            measures
        }
        None => owned_measures.as_ref().expect("created above"),
    };

    let themes = recipe_strings(recipe, "vendorThemes", &[]);
    let icons = VendorIcons::new(dirs, &themes);
    let glyphs = Glyphs::new(Some(GlyphSource::sub(assets.clone(), "src")), dirs);
    let contrast = recipe.get("monoContrast").and_then(as_finite_float).unwrap_or(1.0);
    let wanted = report.with_xdg(|xdg_report| xdg::vendor_apps(dirs, Some(&icons), Some(xdg_report), monograms));
    let apps = &tiles.apps;
    let dux = tiles.dux.as_ref();

    let inked = |tile: Option<&Tile>| -> bool {
        let bleeds = fit.bleed && app_style == "color" && tile.is_some_and(|tile| tile.ring.is_empty());
        fitting && (bleeds || (fit.optical && tile.is_none_or(|tile| tile.reach == 0.0)))
    };
    let glyph_style = is_glyph_style(app_style);
    let need_measure_prefetch = is_fit_style(app_style) && !wants.is_empty();
    let need_embed_prefetch = raster_cache.is_some() && !glyph_style && fit.min_raster == 0;
    if need_measure_prefetch || need_embed_prefetch || auto_cutouts.is_some() {
        let likely = likely_sources(&wanted, &icons, assets, &theme.names);
        if let Some(cutouts) = auto_cutouts {
            prefetch_auto_cutouts(cutouts, &likely, apps);
        }
        if need_embed_prefetch
            && let Some(cache) = raster_cache
        {
            prefetch_embed_rasters(cache, &likely, measures.png_checker());
        }
        if need_measure_prefetch {
            let items: Vec<super::PrefetchItem> = likely
                .iter()
                .map(|cand| {
                    let mut item_wants: HashSet<String> = HashSet::new();
                    if app_style == "tinted" {
                        item_wants.insert("tones".to_string());
                    }
                    if small.is_some() {
                        item_wants.insert("small".to_string());
                    }
                    if inked(apps.get(&cand.name)) {
                        item_wants.insert("ink".to_string());
                    }
                    super::PrefetchItem { source: cand.source.clone(), wants: item_wants }
                })
                .collect();
            measures.prefetch(&items);
        }
    }

    let mut tint = palette.tile.clone();
    if let Some(dux) = dux {
        tint = if dux.tint.is_empty() { dux.tile.clone() } else { dux.tint.clone() };
    }
    let own_deep = own_tile == "deep" || (own_tile == "auto" && (!apps.is_empty() || dux.is_some()));
    let full_slot = Slot { x: 0.0, y: 0.0, size: color::CANVAS };

    let mut names: Vec<&String> = wanted.keys().collect();
    names.sort();
    let mut pending_aliases: Vec<(String, String)> = Vec::new();
    let mut glyph_apps: Vec<BuiltGlyphApp> = Vec::new();

    for name in names {
        let record = &wanted[name];
        report.count("vendor-icons");
        let art_scale = super::app_art_scale(name, recipe)?;
        let mut name_slot: Option<Slot> = None;

        let mut load = |source: &SourceFile| -> Result<LoadedVendor> {
            let slot = super::layout_for("apps", name, recipe, false)?;
            name_slot = Some(slot);
            let slots = [slot, full_slot];
            let (kind, emit) = prepare_vendor_contents(assets, measures.png_checker(), raster_cache, true, source, &slots)?;
            if kind == "raster" {
                return Ok(LoadedVendor { kind, emit_raster: Some(Box::new(emit)), ..Default::default() });
            }
            let mut markups = emit()?;
            if source.from_art && let Some(first) = markups.first_mut() {
                *first = adapt_art_plate(first, Some(templates));
            }
            Ok(LoadedVendor { kind, content: markups.first().cloned().unwrap_or_default(), bare: markups.get(1).cloned().unwrap_or_default(), emit_raster: None })
        };

        let taken = theme.names.contains_key(name);
        let mut has_source = true;
        let mut source = SourceFile::default();
        let mut loaded;
        match resolve_vendor_source(name, record, &icons, assets, taken, &mut load) {
            Ok((sf, l)) => {
                source = sf;
                loaded = l;
            }
            Err(err) => {
                has_source = false;
                let Some(reason) = err.skip_reason() else { return Err(err) };
                let reason = reason.to_string();
                report.skip("vendor", &reason, name);
                if reason == "bad-name" || reason == "own-icon" {
                    continue;
                }
                if !monograms {
                    glyph_apps.push(BuiltGlyphApp { name: name.clone(), record: record.clone(), source: SourceFile::default(), has_source: false });
                    continue;
                }
                loaded = LoadedVendor { kind: "monogram", ..Default::default() };
            }
        }
        if has_source {
            let (sf, l, upgraded) = upgrade_source(name, record, source, loaded, &icons, fit.min_raster, &mut load)?;
            source = sf;
            loaded = l;
            if upgraded {
                report.add_fit("min-raster", name);
            }
        }

        let kind = loaded.kind;
        let mut content = loaded.content;
        let mut bare = loaded.bare;
        let letter = (kind == "monogram").then(|| monogram_letter(name, record));
        let ours = name.starts_with(color::OUR_APPS);
        let tile: Option<Tile> = if ours { dux.cloned() } else { apps.get(name).cloned() };
        let mut how: &'static str = "none";
        let mut tiled = match &tile {
            Some(tile) => tile.clone(),
            None if is_glyph_style(app_style) && tiles.shell.is_some() => tiles.shell.clone().unwrap_or_default(),
            None => tile_or_palette(None, palette),
        };
        let mut stage = String::new();
        let mut measured_ink: Option<Ink> = None;

        if glyph_style {
            let (found_stage, fg, bg) = app_glyph(name, record, &source, kind, assets, &glyphs, &tiled, palette, letter.as_deref(), art_scale, measures, auto_cutouts)?;
            stage = found_stage;
            if stage != "tinted" {
                content = fg;
                bare = bg;
            }
            report.stage(&stage, name);
        }
        if let Some(emit) = loaded.emit_raster.take()
            && (!glyph_style || stage == "tinted")
        {
            let markups = emit()?;
            content = markups.first().cloned().unwrap_or_default();
            bare = markups.get(1).cloned().unwrap_or_default();
        }
        if !glyph_style && letter.is_some() {
            let letter = letter.as_deref().unwrap_or_default();
            let fg_color = color::contrasting(&tiled.glyph, std::slice::from_ref(&tiled.tile), None)?;
            content = monogram_markup(letter, &fg_color, color::MONOGRAM_SIZE);
            let off_color = color::contrasting(&palette.tile, std::slice::from_ref(&palette.glyph), None)?;
            bare = monogram_markup(letter, &off_color, color::MONOGRAM_SIZE * color::BARE_GLYPH_SIZE / color::GLYPH_SIZE);
        } else if !glyph_style && !ours && is_fit_style(app_style) {
            if inked(tile.as_ref()) {
                measured_ink = measures.ink(&source, None);
            }
            let s = slot_for(name, recipe, &mut name_slot)?;
            let mark_fn = (kind == "svg").then(|| {
                let source = source.clone();
                Box::new(move || -> Option<(String, Ink)> {
                    let (drop, alone_ink) = measures.mark(&source)?;
                    let doc = read_svg(assets, &source).ok()?;
                    let mut dropped = doc;
                    dropped.drop_elements(&drop).ok()?;
                    let parts = svg::inline_svg_slots(&dropped, &[s], true).ok()?;
                    Some((parts.into_iter().next()?, alone_ink))
                }) as Box<dyn Fn() -> Option<(String, Ink)> + '_>
            });
            let zone = ink::tile_zone(templates.text(), Some(&svg::markup_outlines));
            let (fitted, fit_how) = ink::fit_vendor(&content, measured_ink.as_ref(), s, tile.as_ref(), Some(templates), &zone, app_style, fit.optical, fit.bleed, mark_fn.as_deref());
            content = fitted;
            how = fit_how;
            if art_scale != 1.0 {
                content = template::grow(&content, art_scale);
            }
            if how != "none" {
                report.add_fit(how, name);
            }
        } else if !glyph_style && tile.as_ref().is_some_and(|tile| tile.reach > 0.0) {
            let s = slot_for(name, recipe, &mut name_slot)?;
            let reach = tile.as_ref().map_or(0.0, |tile| tile.reach);
            let ring = tile.as_ref().is_some_and(|tile| !tile.ring.is_empty());
            content = template::grow(&content, template::reach_scale(reach, s, templates.inset(), ring));
        }

        let mut levels: Option<[f64; 3]> = None;
        if (app_style == "tinted" || stage == "tinted") && letter.is_none() {
            let grad = templates.gradient() && tiled.reach == 0.0;
            let mut wants: Vec<HashSet<String>> = Vec::new();
            let mut under = palette.clone();
            if stage == "tinted" {
                wants.push(HashSet::from(["tones".to_string()]));
                if !tiled.bare.is_empty() {
                    under.tile = tiled.bare.clone();
                }
                if app_style == "monochrome" || app_style == "glass" {
                    let bare_lch = color::lch_of(&under.tile)?;
                    let glyph_lch = color::lch_of(&under.glyph)?;
                    if app_style == "monochrome" && tiled.bare.is_empty() {
                        under.tile = color::lch(bare_lch[0], 0.0, bare_lch[2]);
                    }
                    under.glyph = color::lch(glyph_lch[0], bare_lch[1], bare_lch[2]);
                }
            }
            let mut bleed = false;
            if let Some((found, full)) = measures.tones(&source, wants.first()) {
                levels = Some(found);
                bleed = full;
            }
            let (c, b) = color::tint_vendor(&content, &bare, levels, bleed, &tiled, &under, contrast, grad, Some(templates.tones()))?;
            content = c;
            bare = b;
        } else if app_style == "color" && ours && own_deep {
            content = color::retone(&content, &tint, own_tone)?;
            let deep = color::deep_tile(&tiled)?;
            tiled = color::clear_edge(&deep, &content)?;
            bare = color::retone_bare(&bare, &palette.tile)?;
        } else if app_style == "color" && ours {
            content = color::retone_for_tile(&content, &tint, &tiled.tile, own_tone)?;
            bare = color::retone_bare(&bare, &palette.tile)?;
        }

        let mut tiny = String::new();
        if let Some(small) = small {
            let scale = if is_glyph_style(app_style) && stage != "tinted" {
                template::small_scale(color::GLYPH_SIZE, small.inset(), true)
            } else if !is_glyph_style(app_style) && (how == "bleed" || how == "mark" || tile.as_ref().is_some_and(|tile| tile.reach > 0.0)) {
                1.0
            } else {
                let s = slot_for(name, recipe, &mut name_slot)?;
                let mut scale = template::small_scale(s.size / color::CANVAS, small.inset(), false);
                if how == "optical" || how == "plate" {
                    let zone = ink::tile_zone(small.text(), Some(&svg::markup_outlines));
                    if let Some(measured) = &measured_ink {
                        let (_, _, _, outline) = ink::optical_fit(measured, s, tile.as_ref(), &zone);
                        let outline: Vec<ink::Point> = if art_scale != 1.0 {
                            outline.iter().map(|p| [color::CANVAS / 2.0 + art_scale * (p[0] - color::CANVAS / 2.0), color::CANVAS / 2.0 + art_scale * (p[1] - color::CANVAS / 2.0)]).collect()
                        } else {
                            outline
                        };
                        scale = ink::small_growth(&outline, &zone, tile.as_ref().is_some_and(|tile| !tile.ring.is_empty()), scale);
                    }
                }
                scale
            };
            let mut drawn = content.clone();
            if kind == "raster" && is_glyph_style(app_style) && stage == "tinted" {
                if let Some(small_data) = measures.small(&source, false, levels) {
                    drawn = raster::swap_small_raster(&content, &small_data);
                }
            } else if kind == "raster" && !is_glyph_style(app_style)
                && let Some(small_data) = measures.small(&source, !ours, levels)
            {
                drawn = raster::swap_small_raster(&content, &small_data);
            }
            let small_doc = small.get(&tiled)?;
            tiny = template::assemble(&small_doc, &template::grow(&drawn, scale));
            report.count("small");
        }

        let tmpl_doc = templates.get(&tiled)?;
        theme.add_icon("apps", name, &template::assemble(&tmpl_doc, &content), &bare, &tiny);
        glyph_apps.push(BuiltGlyphApp { name: name.clone(), record: record.clone(), source: source.clone(), has_source });
        for icon in &record.icons {
            if xdg::is_icon_path(icon) {
                theme.paths.insert(icon.clone(), name.clone());
            }
        }
        report.add(&format!("vendor-{kind}"), 1);
        if letter.is_some() && (!is_glyph_style(app_style) || stage == "monogram") {
            report.monograms.push(name.clone());
        }
        if has_source && source.from_art {
            report.count("vendor-art");
        }
        if let Some(tile) = &tile {
            if ours { report.count("tiles-dux") } else { report.count("tiles") }
            super::report_tile(report, tile);
        }
        for alias in &record.aliases {
            pending_aliases.push((alias.clone(), name.clone()));
        }
        for window in &record.windows {
            if window.ends_with("-symbolic") {
                continue;
            }
            // hicolor and pixmaps already answer this name, maybe with another app's icon.
            if icons.inherited(window) {
                report.skip("window", "inherited", window);
                continue;
            }
            theme.queue_window_alias(window, name);
        }
    }

    pending_aliases.sort();
    for (alias, target) in pending_aliases {
        if theme.add_alias(&alias, &target, "") {
            report.count("alias-desktop");
        }
    }

    if symbolic {
        let mut reserved: HashSet<String> = wanted.keys().cloned().collect();
        for record in wanted.values() {
            reserved.extend(record.aliases.iter().cloned());
        }
        let shadows = xdg::symbolic_shadows(dirs, inherits);
        build_app_symbolics(theme, assets, &glyph_apps, &glyphs, &shadows, &reserved, report)?;
    }
    measures.save(fitting || app_style == "tinted");
    Ok(())
}

/// Cuts uncached raster logos in parallel ahead of the app loop.
pub fn prefetch_auto_cutouts(cache: &RasterDiskCache, items: &[LikelySource], tiles: &HashMap<String, Tile>) {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut pending = Vec::new();
    for item in items {
        let Some(path) = item.source.disk_path.as_deref().and_then(|p| p.to_str()) else { continue };
        if seen.contains(path) || tiles.get(&item.name).is_some_and(|tile| !tile.cutout.is_empty()) {
            continue;
        }
        seen.insert(path);
        let Some(entry) = auto_cutout_entry_for(cache, path) else { continue };
        if std::fs::metadata(&entry.file).is_ok_and(|info| info.is_file()) {
            continue;
        }
        cache.use_entry(&entry);
        pending.push(entry);
    }
    if pending.is_empty() {
        return;
    }
    let workers = super::MEASURE_WORKERS.min(std::thread::available_parallelism().map_or(1, |n| n.get())).min(pending.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let idx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(entry) = pending.get(idx) else { break };
                let _ = cut_auto_cutout(entry);
            });
        }
    });
}

fn auto_cutout_entry_for(cache: &RasterDiskCache, path: &str) -> Option<super::RasterCacheEntry> {
    if !matches!(std::path::Path::new(path).extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref(), Some("png" | "jpg" | "jpeg")) {
        return None;
    }
    let entry = cache.entry(path, &format!("auto-cutout-v2:{}", super::legibility_key()));
    (!entry.file.is_empty()).then_some(entry)
}

/// Warms the embed raster cache in parallel for oversized disk rasters.
pub fn prefetch_embed_rasters(cache: &RasterDiskCache, items: &[LikelySource], checks: &PngChecks) {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut pending = Vec::new();
    for item in items {
        let Some(path) = item.source.disk_path.as_deref().and_then(|p| p.to_str()) else { continue };
        if seen.contains(path) || !is_cacheable_raster_ext(path) {
            continue;
        }
        seen.insert(path);
        let entry = cache.entry(path, &embed_raster_version());
        if entry.file.is_empty() {
            continue;
        }
        if std::fs::metadata(&entry.file).is_ok_and(|info| info.is_file()) {
            cache.use_entry(&entry);
            continue;
        }
        if path.to_lowercase().ends_with(".png") {
            let Ok(header) = crate::raster::read_source_limit(std::path::Path::new(&entry.source), crate::raster::MAX_SOURCE_BYTES, 33) else { continue };
            if crate::raster::sniff(&header) == "png" {
                match crate::raster::png_check(&header) {
                    Err(_) => {
                        cache.use_entry(&entry);
                        entry.write(&[]);
                        continue;
                    }
                    Ok((w, h)) if w.max(h) <= crate::raster::EMBED_RASTER_SIDE => continue,
                    Ok(_) => {}
                }
            }
        }
        cache.use_entry(&entry);
        pending.push(entry);
    }
    if pending.is_empty() {
        return;
    }
    let workers = 3usize.min(std::thread::available_parallelism().map_or(1, |n| n.get())).min(pending.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let idx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(entry) = pending.get(idx) else { break };
                let Ok(data) = crate::raster::read_source(std::path::Path::new(&entry.source)) else { continue };
                let kind = crate::raster::sniff(&data);
                let Ok((w, h)) = (match kind {
                    "png" => crate::raster::png_check(&data),
                    "jpeg" => crate::raster::jpeg_size(&data),
                    _ => continue,
                }) else {
                    entry.write(&[]);
                    continue;
                };
                if w.max(h) > crate::raster::EMBED_RASTER_SIDE {
                    let _ = downsample_embed_raster(entry, kind, &data, Some(checks));
                }
            });
        }
    });
}

/// Resolves each named app's source path, skipping own icons.
pub fn vendor_sources(recipe: &Map<String, Value>, dirs: &Dirs, assets: &crate::assets::Assets, fit: FitConfig) -> Result<HashMap<String, String>> {
    let measures = Measures::new(Some(dirs), Some(assets.clone()), &[]);
    let mut own = Theme::new();
    let neutral = Palette { tile: "#000000".into(), glyph: "#ffffff".into(), back: "#000000".into() };
    build_own(&mut own, recipe, assets, "@content", &neutral, &mut Report::new(), None, None, "standard", "color", None, None)?;
    build_own_aliases(&mut own, assets, &mut Report::new())?;
    let icons = VendorIcons::new(dirs, &recipe_strings(recipe, "vendorThemes", &[]));
    let mut xdg_report = xdg::Report::default();
    let wanted = xdg::vendor_apps(dirs, Some(&icons), Some(&mut xdg_report), false);
    let mut names: Vec<&String> = wanted.keys().collect();
    names.sort();
    let mut sources = HashMap::new();
    let full_slot = Slot { x: 0.0, y: 0.0, size: color::CANVAS };
    for name in names {
        if name.starts_with(color::OUR_APPS) {
            continue;
        }
        let record = &wanted[name];
        let load = |source: &SourceFile| -> Result<LoadedVendor> {
            let (kind, markup) = vendor_content(assets, measures.png_checker(), source, full_slot)?;
            Ok(LoadedVendor { kind, content: markup, ..Default::default() })
        };
        let taken = own.names.contains_key(name);
        let Ok((mut source, loaded)) = resolve_vendor_source(name, record, &icons, assets, taken, load) else { continue };
        let (sf, _, _) = upgrade_source(name, record, source, loaded, &icons, fit.min_raster, load)?;
        source = sf;
        let path = match &source.disk_path {
            Some(path) => std::path::absolute(path).map(|p| p.display().to_string()).unwrap_or_else(|_| path.display().to_string()),
            None if source.from_art => cache_art_source(dirs, assets, &source)?,
            None => super::src_display_path(assets, &source.src_rel),
        };
        sources.insert(name.clone(), path);
    }
    measures.save(false);
    Ok(sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monograms_pick_the_most_common_initial() {
        let record = AppRecord {
            labels: HashMap::from([("en".to_string(), "Firefox".to_string()), ("fr".to_string(), "Navigateur".to_string()), ("de".to_string(), "Firefox".to_string())]),
            ..Default::default()
        };
        assert_eq!(monogram_letter("firefox", &record), "F");
        let empty = AppRecord::default();
        assert_eq!(monogram_letter("7zip", &empty), "7");
        assert_eq!(monogram_letter("___", &empty), "?");
        let markup = monogram_markup("A", "#fff", 0.0);
        assert!(markup.contains("font-family=\"sans-serif\"") && markup.contains(">A</text>"), "{markup}");
    }

    #[test]
    fn record_icons_put_paths_last() {
        let record = AppRecord { icons: vec!["zeta".into(), "/x/y.png".into(), "alpha".into()], ..Default::default() };
        assert_eq!(sorted_record_icons(&record), ["alpha", "zeta", "/x/y.png"]);
    }

    #[test]
    fn symbolic_icons_keep_filled_shapes() {
        let doc = Document::parse(br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" fill="#000" transform="translate(2 2)"/></svg>"##).unwrap();
        let out = symbolic_icon(&doc).unwrap();
        assert!(out.contains("<rect "), "{out}");
        assert!(out.contains("class=\"ColorScheme-Text\""), "{out}");
        assert!(out.contains("transform=\"matrix("), "{out}");
        let stroked = Document::parse(br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="20" height="20" stroke="#000" fill="none"/></svg>"##).unwrap();
        assert_eq!(symbolic_icon(&stroked).unwrap_err().skip_reason(), Some("symbolic-stroke"));
        let effect = Document::parse(br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="20" height="20" fill="#000" filter="url(#f)"/></svg>"##).unwrap();
        assert_eq!(symbolic_icon(&effect).unwrap_err().skip_reason(), Some("symbolic-effects"));
        let empty = Document::parse(br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="20" height="20" fill="none"/></svg>"##).unwrap();
        assert_eq!(symbolic_icon(&empty).unwrap_err().skip_reason(), Some("empty"));
    }

    #[test]
    fn tight_art_fills_its_box() {
        let parse = |markup: &str| Document::parse(markup.as_bytes()).unwrap();
        let mut padded = parse(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><rect x="30" y="30" width="40" height="40" fill="#000"/></svg>"##);
        tighten_view_box(&mut padded).unwrap();
        assert_eq!(padded.attr(padded.root(), "viewBox"), "30 30 40 40");
        let mut full = parse(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><rect x="0" y="0" width="100" height="100" fill="#000"/></svg>"##);
        tighten_view_box(&mut full).unwrap();
        assert_eq!(full.attr(full.root(), "viewBox"), "0 0 100 100");
        let mut bare = parse(r##"<svg xmlns="http://www.w3.org/2000/svg"><rect x="3" y="3" width="4" height="4" fill="#000"/></svg>"##);
        tighten_view_box(&mut bare).unwrap();
        assert!(bare.attr(bare.root(), "viewBox").is_empty(), "no viewBox to tighten");
        let mut text = parse(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><text x="40" y="40">x</text></svg>"##);
        tighten_view_box(&mut text).unwrap();
        assert_eq!(text.attr(text.root(), "viewBox"), "0 0 100 100", "unknown geometry is left alone");
    }

    #[test]
    fn marked_plates_are_recognised() {
        let content = "<g><rect x=\"0\" y=\"0\" width=\"64\" height=\"64\" data-dux-plate=\"true\" fill=\"#123456\"/></g>";
        let (start, tag) = find_marked_tag(content).unwrap();
        assert_eq!(start, 3);
        assert!(tag.contains("data-dux-plate"));
        assert_eq!(adapt_art_plate(content, None), content, "no templates keeps the art");
        assert!(find_marked_tag("<rect data-dux-plate=\"true\">").is_none(), "only self-closing tags");
    }
}
