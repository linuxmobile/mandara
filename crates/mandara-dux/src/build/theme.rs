//! The generated theme in memory: files, symlinks, names and the build
//! report; plus the own-icon, alias, folder-colour and inherited-icon passes.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use crate::assets::Assets;
use crate::color::{self, Palette, Slot, Tile};
use crate::error::{DuxError, Result};
use crate::raster;
use crate::svg::{self, Document};
use crate::template::{self, Templates};
use crate::xdg::{self, Dirs, ThemeIcon};

use super::{SourceFile, art_override, layout_for, list_own_icons, read_source_bytes, read_src_utf8, src_display_path};

/// The directory name of a small panel size (`16x16`).
pub fn small_dir(size: i64) -> String {
    format!("{size}x{size}")
}

/// A clean slash-separated relative path from `start` to `target`, without
/// touching the filesystem.
pub fn rel_path(target: &str, start: &str) -> String {
    let to: Vec<&str> = target.split('/').collect();
    let base: Vec<&str> = start.split('/').collect();
    let mut common = 0;
    while common < to.len() && common < base.len() && to[common] == base[common] {
        common += 1;
    }
    let mut parts: Vec<&str> = Vec::with_capacity(base.len() - common + to.len() - common);
    parts.extend(std::iter::repeat_n("..", base.len() - common));
    parts.extend(&to[common..]);
    if parts.is_empty() { ".".to_string() } else { parts.join("/") }
}

/// The generated icon theme held in memory before it is published.
#[derive(Clone, Debug, Default)]
pub struct Theme {
    pub files: HashMap<String, Vec<u8>>,
    pub links: HashMap<String, String>,
    pub names: HashMap<String, String>,
    pub paths: HashMap<String, String>,
    /// Publishes each app's tile-free copy as its icon.
    pub untiled: bool,
    windows: Vec<(String, String)>,
    kde_extensions: Vec<String>,
}

impl Theme {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an icon in `context` under `scalable`, with optional bare and
    /// fixed-size panel copies.
    pub fn add_icon(&mut self, context: &str, name: &str, svg_doc: &str, bare: &str, small: &str) {
        let mut svg_doc = svg_doc.to_string();
        let mut small = small.to_string();
        if self.untiled && context == "apps" && !bare.is_empty() {
            svg_doc = template::assemble(color::BARE_TEMPLATE, bare);
            if !small.is_empty() {
                small = svg_doc.clone();
            }
        }
        let rel = format!("{}/{context}/{name}.svg", color::SCALABLE);
        self.files.insert(rel.clone(), svg_doc.clone().into_bytes());
        self.names.insert(name.to_string(), rel.clone());
        if !bare.is_empty() {
            self.files.insert(format!("{}/{context}/{name}.svg", color::BARE), template::assemble(color::BARE_TEMPLATE, bare).into_bytes());
        }
        if !small.is_empty() {
            let first = small_dir(i64::from(color::SMALL_SIZES[0]));
            let real = format!("{first}/{context}/{name}.svg");
            if small == svg_doc {
                self.links.insert(real.clone(), rel_path(&rel, &dir_of(&real)));
            } else {
                self.files.insert(real.clone(), small.into_bytes());
            }
            for size in &color::SMALL_SIZES[1..] {
                let folder = format!("{}/{context}", small_dir(i64::from(*size)));
                self.links.insert(format!("{folder}/{name}.svg"), rel_path(&real, &folder));
            }
        }
    }

    /// Adds a scalable symbolic icon under `symbolic/context/name.svg`.
    pub fn add_symbolic(&mut self, context: &str, name: &str, svg_doc: &str) {
        let rel = format!("{}/{context}/{name}.svg", color::SYMBOLIC);
        self.files.insert(rel.clone(), svg_doc.as_bytes().to_vec());
        self.names.insert(name.to_string(), rel);
    }

    /// Symlinks `name` to `target` (plus its bare and small-size mirrors when
    /// scalable).
    pub fn add_alias(&mut self, name: &str, target: &str, context: &str) -> bool {
        if self.names.contains_key(name) {
            return false;
        }
        let Some(real) = self.names.get(target).cloned() else { return false };
        if !color::valid_name(name) {
            return false;
        }
        let top = real.split_once('/').map_or(real.as_str(), |(top, _)| top).to_string();
        let mut folder = dir_of(&real);
        if !context.is_empty() {
            folder = format!("{top}/{context}");
        }
        self.links.insert(format!("{folder}/{name}.svg"), rel_path(&real, &folder));
        self.names.insert(name.to_string(), real.clone());
        if top != color::SCALABLE {
            return true;
        }
        let mut trees: Vec<String> = Vec::with_capacity(1 + color::SMALL_SIZES.len());
        trees.push(color::BARE.to_string());
        for size in color::SMALL_SIZES {
            trees.push(small_dir(i64::from(size)));
        }
        let suffix = real.strip_prefix(color::SCALABLE).unwrap_or(&real).to_string();
        let folder_suffix = folder.strip_prefix(color::SCALABLE).unwrap_or(&folder).to_string();
        for tree in trees {
            let mirror = format!("{tree}{suffix}");
            if self.files.contains_key(&mirror) || self.links.contains_key(&mirror) {
                let mirror_folder = format!("{tree}{folder_suffix}");
                self.links.insert(format!("{mirror_folder}/{name}.svg"), rel_path(&mirror, &mirror_folder));
            }
        }
        true
    }

    /// Registers a window app id alias to be added last.
    pub fn queue_window_alias(&mut self, alias: &str, target: &str) {
        self.windows.push((alias.to_string(), target.to_string()));
    }

    /// Copies an installed icon under an extension only KIconLoader looks
    /// for, so other toolkits keep finding the name where they did.
    pub fn add_kde_only(&mut self, name: &str, icon: &ThemeIcon) {
        let ext = format!("{KDE_ONLY_EXTENSION}{}", icon.ext);
        if !self.kde_extensions.contains(&ext) {
            self.kde_extensions.push(ext.clone());
            self.kde_extensions.sort();
        }
        let largest = format!("{}/{INHERITED_CONTEXT}/{name}{ext}", color::SCALABLE);
        self.files.insert(largest.clone(), icon.largest.clone());
        let mut sizes: Vec<&i64> = icon.sized.keys().collect();
        sizes.sort();
        for size in sizes {
            let data = &icon.sized[size];
            let folder = format!("{}/{INHERITED_CONTEXT}", small_dir(*size));
            if *data == icon.largest {
                self.links.insert(format!("{folder}/{name}{ext}"), rel_path(&largest, &folder));
                continue;
            }
            self.files.insert(format!("{folder}/{name}{ext}"), data.clone());
        }
    }

    pub fn kde_extensions(&self) -> &[String] {
        &self.kde_extensions
    }

    /// The sorted distinct directory contexts under `tops` (default
    /// `scalable`).
    pub fn contexts(&self, tops: &[&str]) -> Vec<String> {
        let tops: Vec<&str> = if tops.is_empty() { vec![color::SCALABLE] } else { tops.to_vec() };
        let mut seen = std::collections::BTreeSet::new();
        let collect = |path: &String, seen: &mut std::collections::BTreeSet<String>| {
            let parts: Vec<&str> = path.split('/').collect();
            if parts.len() > 1 && tops.contains(&parts[0]) {
                seen.insert(parts[1].to_string());
            }
        };
        for path in self.files.keys() {
            collect(path, &mut seen);
        }
        for path in self.links.keys() {
            collect(path, &mut seen);
        }
        seen.into_iter().collect()
    }
}

/// `path.Dir` on slash paths.
fn dir_of(path: &str) -> String {
    match path.rfind('/') {
        Some(0) => "/".to_string(),
        Some(at) => path[..at].to_string(),
        None => ".".to_string(),
    }
}

/// The directory context of the icons copied from installed themes.
pub const INHERITED_CONTEXT: &str = "inherited";
const KDE_ONLY_EXTENSION: &str = ".kde";
const KDE_FALLBACK_THEME: &str = "breeze";

/// The stages a themed, monochrome or glass app icon may be drawn from, in
/// priority order.
pub const GLYPH_STAGES: [&str; 11] = ["own", "curated", "symbolic", "theme-symbolic", "plate", "cutout", "luma-holes", "depth", "solid", "tinted", "monogram"];

/// `index.theme` `Context=` for a directory context.
pub fn context_label(context: &str) -> Option<&'static str> {
    match context {
        "apps" => Some("Applications"),
        "mimetypes" => Some("MimeTypes"),
        INHERITED_CONTEXT => Some("Actions"),
        _ => None,
    }
}

/// Build counters, skipped icons, glyph stages, monograms, fit modes and
/// warnings.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub counts: HashMap<String, i64>,
    pub skips: HashMap<String, HashMap<String, Vec<String>>>,
    pub warnings: Vec<String>,
    pub stages: HashMap<String, Vec<String>>,
    pub monograms: Vec<String>,
    pub fits: HashMap<String, Vec<String>>,
}

impl Report {
    pub fn new() -> Self {
        Self { skips: HashMap::from([("own".to_string(), HashMap::new()), ("vendor".to_string(), HashMap::new())]), ..Default::default() }
    }

    /// Records which glyph stage drew app `name`.
    pub fn stage(&mut self, stage: &str, name: &str) {
        self.stages.entry(stage.to_string()).or_default().push(name.to_string());
    }

    /// Adds `amount` (default 1) to counter `key`.
    pub fn add(&mut self, key: &str, amount: i64) {
        *self.counts.entry(key.to_string()).or_insert(0) += amount;
    }

    /// Adds one to counter `key`.
    pub fn count(&mut self, key: &str) {
        self.add(key, 1);
    }

    pub fn get(&self, key: &str) -> i64 {
        self.counts.get(key).copied().unwrap_or(0)
    }

    /// Records a skipped icon under `group` (`own` or `vendor`) and `reason`.
    pub fn skip(&mut self, group: &str, reason: &str, name: &str) {
        self.skips.entry(group.to_string()).or_default().entry(reason.to_string()).or_default().push(name.to_string());
    }

    /// Records the fit mode (`optical`, `plate`, `bleed`, `mark`, `reach`,
    /// `min-raster`) used for `name`.
    pub fn add_fit(&mut self, how: &str, name: &str) {
        self.fits.entry(how.to_string()).or_default().push(name.to_string());
    }

    pub fn total_skips(&self, group: &str) -> usize {
        self.skips.get(group).map(|reasons| reasons.values().map(Vec::len).sum()).unwrap_or(0)
    }

    /// Runs `f` against an [`xdg::Report`] over these counters, merging back.
    pub fn with_xdg<R>(&mut self, f: impl FnOnce(&mut xdg::Report) -> R) -> R {
        let mut report = xdg::Report { counts: self.counts.clone() };
        let out = f(&mut report);
        self.counts = report.counts;
        out
    }
}

fn capitalize_context(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect(),
    }
}

fn name_line(tmpl: &str) -> Option<(usize, usize, String)> {
    let mut offset = 0;
    for line in tmpl.split_inclusive('\n') {
        let body = line.strip_suffix('\n').unwrap_or(line);
        if let Some(value) = body.strip_prefix("Name=") {
            return Some((offset, offset + body.len(), value.to_string()));
        }
        offset += line.len();
    }
    None
}

/// The `Name=` of an `index.theme.in` template, falling back to
/// [`PRODUCT`](super::PRODUCT).
pub fn index_name(tmpl: &str) -> String {
    name_line(tmpl).map_or_else(|| super::PRODUCT.to_string(), |(_, _, name)| name.trim().to_string())
}

/// Fills `@inherits`, `@directories`, `@sections` and `Name=` in
/// `index.theme.in`, listing `kde_extensions` after the extensions
/// KIconLoader looks for by default.
pub fn render_index(tmpl: &str, name: &str, inherits: &[String], contexts: &[String], small: &[String], symbolic: &[String], kde_extensions: &[String]) -> Result<String> {
    if name.trim().is_empty() || name.chars().any(|c| c < '\u{20}') {
        return Err(DuxError::build(format!("--name cannot be written to index.theme: {name:?}")));
    }
    let mut listed: Vec<(String, String)> = Vec::new();
    for size in color::SMALL_SIZES {
        let keys = format!("Size={size}\nType=Fixed");
        for ctx in small {
            listed.push((format!("{}/{ctx}", small_dir(i64::from(size))), keys.clone()));
        }
    }
    for ctx in contexts {
        listed.push((format!("{}/{ctx}", color::SCALABLE), SCALABLE_KEYS.to_string()));
    }
    for ctx in symbolic {
        listed.push((format!("{}/{ctx}", color::SYMBOLIC), SYMBOLIC_KEYS.to_string()));
    }
    let mut directories = Vec::with_capacity(listed.len());
    let mut sections = Vec::with_capacity(listed.len());
    for (rel, keys) in &listed {
        directories.push(rel.clone());
        let ctx = rel.split('/').nth(1).unwrap_or_default();
        let label = context_label(ctx).map(str::to_string).unwrap_or_else(|| capitalize_context(ctx));
        sections.push(format!("[{rel}]\nContext={label}\n{keys}\n"));
    }
    let Some((start, end, _)) = name_line(tmpl) else {
        return Err(DuxError::build("index.theme.in has no Name= line"));
    };
    let mut name_line = format!("Name={name}");
    if !kde_extensions.is_empty() {
        let all: Vec<&str> = KDE_DEFAULT_EXTENSIONS.iter().copied().chain(kde_extensions.iter().map(String::as_str)).collect();
        name_line.push_str(&format!("\nKDE-Extensions={}", all.join(",")));
    }
    let mut text = format!("{}{name_line}{}", &tmpl[..start], &tmpl[end..]);
    for (token, replacement) in [
        ("@inherits", inherits.join(",")),
        ("@directories", directories.join(",")),
        ("@sections", sections.join("\n").trim_end_matches('\n').to_string()),
    ] {
        if !text.contains(token) {
            return Err(DuxError::build(format!("index.theme.in is missing {token}")));
        }
        text = text.replace(token, &replacement);
    }
    Ok(format!("{}\n", text.trim_end_matches('\n')))
}

pub const SCALABLE_KEYS: &str = "Size=64\nMinSize=16\nMaxSize=512\nType=Scalable";
pub const SYMBOLIC_KEYS: &str = "Size=16\nMinSize=16\nMaxSize=512\nType=Scalable";

fn is_color_context(ctx: &str) -> bool {
    color::COLOR_CONTEXTS.contains(&ctx)
}

fn is_glyph_style(style: &str) -> bool {
    color::GLYPH_STYLES.contains(&style)
}

pub fn tile_or_palette(tile: Option<&Tile>, palette: &Palette) -> Tile {
    match tile {
        Some(tile) => tile.clone(),
        None => Tile { tile: palette.tile.clone(), glyph: palette.glyph.clone(), back: palette.back.clone(), ..Default::default() },
    }
}

pub fn report_tile(report: &mut Report, tile: &Tile) {
    if !tile.ring.is_empty() {
        report.count("tiles-ring");
    }
    if tile.reach > 0.0 {
        report.count("tiles-reach");
    }
}

/// Reads an SVG source as a document, normalizing its context paints.
pub fn read_svg(assets: &Assets, source: &SourceFile) -> Result<Document> {
    let data = read_source_bytes(assets, source)?;
    if raster::sniff(&data) != "svg" {
        return Err(DuxError::skip("not-svg"));
    }
    let mut doc = Document::parse(&data)?;
    svg::normalize_context_paint(&mut doc);
    Ok(doc)
}

/// Renders `own/<context>/<name>.svg` icons (with artwork overrides in the
/// color style) into `theme`.
#[allow(clippy::too_many_arguments)]
pub fn build_own(
    theme: &mut Theme,
    recipe: &Map<String, Value>,
    assets: &Assets,
    default_template: &str,
    palette: &Palette,
    report: &mut Report,
    shell: Option<&Tile>,
    templates: Option<&Templates>,
    files_style: &str,
    app_style: &str,
    small: Option<&Templates>,
    own_tone: Option<f64>,
) -> Result<()> {
    let files_style = if files_style.is_empty() { "standard" } else { files_style };
    let app_style = if app_style.is_empty() { "color" } else { app_style };
    let entries = list_own_icons(assets);
    let full_slot = Slot { x: 0.0, y: 0.0, size: color::CANVAS };
    macro_rules! own_or_skip {
        ($result:expr, $rel:expr) => {
            match $result {
                Ok(value) => value,
                Err(err) => match err.skip_reason() {
                    Some(reason) => {
                        let reason = reason.to_string();
                        report.skip("own", &reason, &$rel);
                        continue;
                    }
                    None => return Err(err),
                },
            }
        };
    }
    for entry in entries {
        let (context, name) = (entry.context.as_str(), entry.name.as_str());
        let rel = format!("{context}/{name}");
        let tile: Option<Tile> = if context == "apps" { shell.cloned() } else { None };
        if !color::valid_name(context) || !color::valid_name(name) {
            report.skip("own", "bad-name", &rel);
            continue;
        }
        let text = own_or_skip!(read_src_utf8(assets, &entry.rel), rel);
        let token_map = match &tile {
            Some(tile) => tile.map(),
            None => palette.map(),
        };
        let painted = color::paint_tokens(&text, &token_map);
        if !color::find_stray_tokens(&painted).is_empty() {
            report.skip("own", "unknown-token", &rel);
            continue;
        }
        if files_style == "color" && is_color_context(context) {
            let rendered = own_or_skip!(template::color_icon(&text, context, name, palette, None), rel);
            theme.add_icon(context, name, &rendered, "", "");
            report.count("own");
            report.count("own-color");
            continue;
        }
        let slot = layout_for(context, name, recipe, true)?;
        let (mut content, mut bare);
        let art = if context == "apps" && app_style == "color" { art_override(assets, name) } else { None };
        if let Some(art) = art {
            let art_root = own_or_skip!(read_svg(assets, &art), rel);
            let parts = own_or_skip!(svg::inline_svg_slots(&art_root, &[slot, full_slot], false), rel);
            content = parts[0].clone();
            bare = parts[1].clone();
            if let Some(tile) = &tile
                && tile.reach > 0.0
                && let Some(templates) = templates
            {
                content = template::grow(&content, template::reach_scale(tile.reach, slot, templates.inset(), !tile.ring.is_empty()));
            }
            let tiled = tile_or_palette(tile.as_ref(), palette);
            let tint = match &tile {
                Some(tile) if !tile.tint.is_empty() => tile.tint.clone(),
                _ => palette.tile.clone(),
            };
            content = color::retone_for_tile(&content, &tint, &tiled.tile, own_tone)?;
            bare = color::retone_bare(&bare, &palette.tile)?;
        } else {
            let root = own_or_skip!(Document::parse(painted.as_bytes()), rel);
            if is_glyph_style(app_style) && context == "apps" {
                content = own_or_skip!(svg::fit_glyph(&root, color::GLYPH_SIZE, false), rel);
                report.stage("own", name);
            } else {
                content = own_or_skip!(svg::inline_svg(&root, slot, false), rel);
            }
            if let Some(tile) = &tile
                && tile.reach > 0.0
                && app_style == "color"
                && let Some(templates) = templates
            {
                content = template::grow(&content, template::reach_scale(tile.reach, slot, templates.inset(), !tile.ring.is_empty()));
            }
            bare = String::new();
            if context == "apps" {
                let bare_color = match &tile {
                    Some(tile) if !tile.bare.is_empty() => tile.bare.clone(),
                    _ => palette.tile.clone(),
                };
                let mut untiled_map = palette.map();
                untiled_map.insert("glyph", bare_color);
                let untiled = color::paint_tokens(&text, &untiled_map);
                let untiled_root = own_or_skip!(Document::parse(untiled.as_bytes()), rel);
                bare = own_or_skip!(svg::inline_svg(&untiled_root, full_slot, false), rel);
            }
        }
        let mut tiny = String::new();
        if let Some(small) = small
            && context == "apps"
        {
            let scale = if is_glyph_style(app_style) {
                template::small_scale(color::GLYPH_SIZE, small.inset(), true)
            } else if tile.as_ref().is_some_and(|tile| tile.reach > 0.0) && app_style == "color" {
                1.0
            } else {
                template::small_scale(slot.size / color::CANVAS, small.inset(), false)
            };
            let tiled = tile_or_palette(tile.as_ref(), palette);
            let small_doc = small.get(&tiled)?;
            tiny = template::assemble(&small_doc, &template::grow(&content, scale));
            report.count("small");
        }
        let tmpl_doc = match &tile {
            Some(tile) => {
                let Some(templates) = templates else {
                    return Err(DuxError::build("templates required for shell tile"));
                };
                templates.get(tile)?
            }
            None => default_template.to_string(),
        };
        theme.add_icon(context, name, &template::assemble(&tmpl_doc, &content), &bare, &tiny);
        report.count("own");
        if let Some(tile) = &tile {
            report.count("tiles-shell");
            report_tile(report, tile);
        }
    }
    Ok(())
}

type Aliases = HashMap<String, HashMap<String, Vec<String>>>;

fn load_aliases(assets: &Assets) -> Result<(Aliases, bool)> {
    let Some(raw) = assets.read("src/aliases.json") else { return Ok((Aliases::new(), false)) };
    let display = src_display_path(assets, "aliases.json");
    let parsed: Value = serde_json::from_slice(&raw).map_err(|e| DuxError::build(format!("cannot read {display}: {e}")))?;
    let Value::Object(top) = parsed else {
        return Err(DuxError::build(format!("{display} is not a JSON object")));
    };
    let mut out = HashMap::with_capacity(top.len());
    for (ctx, raw_mapping) in top {
        let Value::Object(mapping) = raw_mapping else {
            return Err(DuxError::build(format!("{display}: '{ctx}' must map icon names to lists of aliases")));
        };
        if !color::valid_name(&ctx) {
            return Err(DuxError::build(format!("{display}: '{ctx}' must map icon names to lists of aliases")));
        }
        let mut m = HashMap::with_capacity(mapping.len());
        for (target, raw_aliases) in mapping {
            match raw_aliases {
                Value::Null => {
                    m.insert(target, Vec::new());
                }
                Value::Array(list) => {
                    let mut aliases: Vec<String> = list.iter().map(|a| a.as_str().map(str::to_string).unwrap_or_else(|| a.to_string())).collect();
                    aliases.sort();
                    m.insert(target, aliases);
                }
                _ => return Err(DuxError::build(format!("{display}: '{ctx}' must map icon names to lists of aliases"))),
            }
        }
        out.insert(ctx, m);
    }
    Ok((out, true))
}

/// Creates the symlink aliases defined in `src/aliases.json`.
pub fn build_own_aliases(theme: &mut Theme, assets: &Assets, report: &mut Report) -> Result<()> {
    let (data, ok) = load_aliases(assets)?;
    if !ok {
        return Ok(());
    }
    let own_icons: HashSet<String> = theme.names.keys().cloned().collect();
    let mut contexts: Vec<String> = data.keys().cloned().collect();
    contexts.sort();
    for ctx in contexts {
        let mapping = &data[&ctx];
        let mut targets: Vec<String> = mapping.keys().cloned().collect();
        targets.sort();
        for target in targets {
            for alias in &mapping[&target] {
                if own_icons.contains(alias) {
                    report.warnings.push(format!("aliases.json: '{alias}' (alias of '{target}') is already an own icon; remove the alias"));
                } else if theme.names.contains_key(alias) {
                    report.warnings.push(format!("aliases.json: '{alias}' is listed more than once; '{target}' is ignored"));
                } else if theme.add_alias(alias, &target, &ctx) {
                    report.count("alias-own");
                } else {
                    report.skip("own", "alias-without-target", &format!("{alias} -> {target}"));
                }
            }
        }
    }
    Ok(())
}

/// Generates the `folder-<color>` variants and their aliases in `places`.
#[allow(clippy::too_many_arguments)]
pub fn build_folder_colors(theme: &mut Theme, recipe: &Map<String, Value>, assets: &Assets, templates: &Templates, palette: &Palette, report: &mut Report, files_style: &str) -> Result<()> {
    let files_style = if files_style.is_empty() { "standard" } else { files_style };
    let entries = list_own_icons(assets);
    let mut color_names: Vec<&str> = color::FOLDER_COLORS.iter().map(|(name, _)| *name).collect();
    color_names.sort_unstable();
    for entry in entries {
        let (context, name) = (entry.context.as_str(), entry.name.as_str());
        let Some(suffix) = color::folder_suffix(name) else { continue };
        if (context != "places" && context != "status") || !color::valid_name(name) {
            continue;
        }
        let text = match read_src_utf8(assets, &entry.rel) {
            Ok(text) => text,
            Err(err) => match err.skip_reason() {
                Some(reason) => {
                    let reason = reason.to_string();
                    report.skip("own", &reason, &format!("{context}/{name}"));
                    continue;
                }
                None => return Err(err),
            },
        };
        let mut inlined = String::new();
        let mut have_inlined = false;
        let mut failure: Option<DuxError> = None;
        for color_name in &color_names {
            let spec = color::folder_color(color_name).expect("listed folder colour");
            let rendered: Result<String> = (|| {
                if files_style == "color" {
                    return template::color_icon(&text, context, name, palette, Some(spec));
                }
                let hued = color::folder_palette(palette, spec)?;
                if !have_inlined {
                    if !color::find_stray_tokens(&color::paint_tokens(&text, &hued.map())).is_empty() {
                        return Err(DuxError::skip("unknown-token"));
                    }
                    let slot = layout_for(context, name, recipe, true)?;
                    let root = Document::parse(text.as_bytes())?;
                    inlined = svg::inline_svg(&root, slot, false)?;
                    have_inlined = true;
                }
                let tmpl_doc = templates.get(&Tile { tile: hued.tile.clone(), glyph: hued.glyph.clone(), back: hued.back.clone(), ..Default::default() })?;
                Ok(template::assemble(&tmpl_doc, &color::paint_tokens(&inlined, &hued.map())))
            })();
            match rendered {
                Ok(svg_doc) => {
                    theme.add_icon("places", &format!("folder-{color_name}{suffix}"), &svg_doc, "", "");
                    report.count("folder-colors");
                }
                Err(err) => {
                    failure = Some(err);
                    break;
                }
            }
        }
        if let Some(err) = failure {
            match err.skip_reason() {
                Some(reason) => {
                    let reason = reason.to_string();
                    report.skip("own", &reason, &format!("{context}/{name}"));
                    continue;
                }
                None => return Err(err),
            }
        }
    }

    let (aliases, has_aliases) = load_aliases(assets)?;
    if has_aliases {
        let mut pairs: Vec<(String, String)> = Vec::new();
        for mapping in aliases.values() {
            for (target, list) in mapping {
                if color::folder_suffix(target).is_none() {
                    continue;
                }
                for alias in list {
                    if color::folder_suffix(alias).is_some() {
                        pairs.push((alias.clone(), target.clone()));
                    }
                }
            }
        }
        pairs.sort();
        for color_name in &color_names {
            for (alias, target) in &pairs {
                let alias_suffix = color::folder_suffix(alias).unwrap_or_default();
                let target_suffix = color::folder_suffix(target).unwrap_or_default();
                theme.add_alias(&format!("folder-{color_name}{alias_suffix}"), &format!("folder-{color_name}{target_suffix}"), "");
            }
        }
    }

    let mut alias_colors: Vec<&str> = color::FOLDER_COLOR_ALIASES.iter().map(|(alias, _)| *alias).collect();
    alias_colors.sort_unstable();
    for alias_color in alias_colors {
        let target_color = color::FOLDER_COLOR_ALIASES.iter().find(|(alias, _)| *alias == alias_color).map(|(_, target)| *target).unwrap_or_default();
        let prefix = format!("folder-{target_color}");
        let mut matches: Vec<String> = theme.names.keys().filter(|name| **name == prefix || name.starts_with(&format!("{prefix}-"))).cloned().collect();
        matches.sort();
        for name in matches {
            theme.add_alias(&format!("folder-{alias_color}{}", &name[prefix.len()..]), &name, "");
        }
    }
    Ok(())
}

/// Creates the MIME generic icon symlinks when they are absent from the
/// theme.
pub fn build_fallbacks(theme: &mut Theme, dirs: &Dirs, report: &mut Report) {
    let generics = xdg::mime_generic_icons(dirs);
    let mut kinds: Vec<&String> = generics.keys().collect();
    kinds.sort();
    for kind in kinds {
        if theme.add_alias(&kind.replace('/', "-"), &generics[kind], "") {
            report.count("alias-mime");
        }
    }
}

/// Adds the pending window app id aliases last, so they never take a name
/// the theme or another app's entry already uses.
pub fn build_window_aliases(theme: &mut Theme, dirs: &Dirs, inherits: &[String], report: &mut Report) {
    let mut pairs = std::mem::take(&mut theme.windows);
    let names: Vec<String> = pairs.iter().filter(|(alias, _)| !theme.names.contains_key(alias)).map(|(alias, _)| alias.clone()).collect();
    let blocked = xdg::inherited_theme_icons(dirs, inherits, &names);
    pairs.sort();
    for (alias, target) in pairs {
        if blocked.get(&alias).copied().unwrap_or(false) {
            report.skip("window", "inherited", &alias);
            continue;
        }
        if theme.add_alias(&alias, &target, "") {
            report.count("alias-window");
        }
    }
}

/// The name KIconLoader ends on when a theme lacks `name`: it shortens the
/// name a word at a time inside each theme before asking the next one, and
/// reads a leading media type as a file type.
pub fn kde_fallback(name: &str, has: impl Fn(&str) -> bool) -> String {
    let mut name = name.to_string();
    let mut generic = name.ends_with("-x-generic");
    let symbolic = name.ends_with("-symbolic");
    while !name.is_empty() {
        if has(&name) {
            return name;
        }
        if generic {
            return String::new();
        }
        if symbolic {
            name = name.strip_suffix("-symbolic").unwrap_or(&name).to_string();
            if has(&name) {
                return name;
            }
        }
        match name.rfind('-') {
            Some(cut) if cut > 1 => {
                let mut next = name[..cut].to_string();
                if let Some(stripped) = next.strip_suffix("-x") {
                    next = stripped.to_string();
                }
                if symbolic {
                    next.push_str("-symbolic");
                }
                name = next;
            }
            _ if KDE_MEDIA_TYPES.contains(&name.as_str()) => {
                name.push_str("-x-generic");
                generic = true;
            }
            _ => return String::new(),
        }
    }
    String::new()
}

/// KIconLoader drops a theme directory with any other `Context`.
const KDE_DEFAULT_EXTENSIONS: [&str; 4] = [".png", ".svgz", ".svg", ".xpm"];
const KDE_CONTEXTS: [&str; 12] = ["", "Actions", "Animations", "Applications", "Categories", "Devices", "Emblems", "Emotes", "International", "Places", "Status", "MimeTypes"];
const KDE_MEDIA_TYPES: [&str; 11] = ["text", "application", "image", "audio", "inode", "video", "message", "model", "multipart", "x-content", "x-epoc"];

/// Copies, for KIconLoader alone, the installed icons it would answer with
/// one of the theme's app or file-type icons, from the themes it would have
/// reached: the inherit chain, its own fallback theme, then hicolor.
pub fn build_inherited(theme: &mut Theme, dirs: &Dirs, inherits: &[String], report: &mut Report) {
    let has = |name: &str| theme.names.contains_key(name);
    let mistaken = std::cell::RefCell::new(HashMap::new());
    let wanted = |name: &str| -> bool {
        if let Some(answer) = mistaken.borrow().get(name) {
            return *answer;
        }
        let landing = if !has(name) && color::valid_name(name) { kde_fallback(name, has) } else { String::new() };
        let context = theme.names.get(&landing).and_then(|real| real.split('/').nth(1)).unwrap_or("");
        let answer = context == "apps" || context == "mimetypes";
        mistaken.borrow_mut().insert(name.to_string(), answer);
        answer
    };
    let chain = xdg::theme_chain(dirs, inherits);
    let mut sources = chain.clone();
    sources.insert(sources.len().saturating_sub(1), KDE_FALLBACK_THEME.to_string());
    let sizes: Vec<i64> = color::SMALL_SIZES.iter().map(|size| i64::from(*size)).collect();
    let contexts: Vec<String> = KDE_CONTEXTS.iter().map(|c| c.to_string()).collect();
    let found = xdg::theme_icons(dirs, &sources, &sizes, &contexts, wanted);
    let mut names: Vec<&String> = found.keys().collect();
    names.sort();
    for name in names {
        theme.add_kde_only(name, &found[name]);
        report.count("inherited");
    }
}

/// The build summary lines in the CLI output format.
pub fn summarize(report: &Report, verbose: bool) -> Vec<String> {
    let get = |key: &str| report.get(key);
    let mut own_line = format!("own icons: {} built", get("own"));
    if get("own-color") > 0 {
        own_line.push_str(&format!(" ({} in color)", get("own-color")));
    }
    let entries_line = format!(
        "desktop entries: {} seen, {} visible with an icon ({} hidden, {} without Icon=, {} not applications)",
        get("entries"),
        get("entries-visible"),
        get("entries-hidden"),
        get("entries-no-icon"),
        get("entries-not-app")
    );
    let mut vendor_line = format!(
        "vendor icons: {} distinct, {} built from SVG, {} built from raster, {} skipped",
        get("vendor-icons"),
        get("vendor-svg"),
        get("vendor-raster"),
        report.total_skips("vendor")
    );
    if get("vendor-art") > 0 {
        vendor_line.push_str(&format!(" ({} from src/art)", get("vendor-art")));
    }
    let alias_line = format!("aliases: {} own, {} desktop entry, {} window, {} MIME type", get("alias-own"), get("alias-desktop"), get("alias-window"), get("alias-mime"));
    let mut lines = vec![own_line, entries_line, vendor_line, alias_line];
    if get("small") > 0 {
        lines.push(format!("small sizes: {} apps", get("small")));
    }
    if get("symbolic") > 0 {
        lines.push(format!("symbolic: {} apps", get("symbolic")));
    }
    if get("inherited") > 0 {
        lines.push(format!("inherited icons: {} copied", get("inherited")));
    }
    if get("folder-colors") > 0 {
        lines.push(format!("folder colors: {}, {} icons", color::FOLDER_COLORS.len(), get("folder-colors")));
    }
    if !report.stages.is_empty() {
        let parts: Vec<String> = GLYPH_STAGES
            .iter()
            .filter_map(|stage| report.stages.get(*stage).filter(|list| !list.is_empty()).map(|list| format!("{} {stage}", list.len())))
            .collect();
        if !parts.is_empty() {
            lines.push(format!("app glyphs: {}", parts.join(", ")));
        }
    }
    let listed = |names: &[String]| -> String {
        let mut sorted = names.to_vec();
        sorted.sort();
        let shown = if !verbose && sorted.len() > 6 {
            let mut shown: Vec<String> = sorted[..6].to_vec();
            shown.push(format!("... {} more (-v lists all)", sorted.len() - 6));
            shown
        } else {
            sorted.clone()
        };
        format!("{}: {}", sorted.len(), shown.join(", "))
    };
    if !report.monograms.is_empty() {
        lines.push(format!("monograms: {}", listed(&report.monograms)));
    }
    if !report.fits.is_empty() {
        let mut hows: Vec<&String> = report.fits.keys().collect();
        hows.sort();
        let parts: Vec<String> = hows.iter().map(|how| format!("{} {how}", report.fits[*how].len())).collect();
        lines.push(format!("app fit: {}", parts.join(", ")));
        if let Some(min_raster) = report.fits.get("min-raster") {
            lines.push(format!("raster upgrades {}", listed(min_raster)));
        }
    }
    if !report.warnings.is_empty() {
        lines.push(format!("warnings: {} (printed to stderr)", report.warnings.len()));
    }
    for group in ["own", "vendor"] {
        let mut reasons: Vec<&String> = report.skips.get(group).map(|reasons| reasons.keys().collect()).unwrap_or_default();
        reasons.sort();
        for reason in reasons {
            lines.push(format!("skipped {group} [{reason}] {}", listed(&report.skips[group][reason])));
        }
    }
    if verbose {
        if let Some(list) = report.skips.get("window").and_then(|skips| skips.get("inherited"))
            && !list.is_empty()
        {
            lines.push(format!("skipped window [inherited] {}", listed(list)));
        }
        for stage in GLYPH_STAGES {
            if let Some(list) = report.stages.get(stage)
                && !list.is_empty()
            {
                lines.push(format!("glyph [{stage}] {}", listed(list)));
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::read_index_template;

    #[test]
    fn relative_paths() {
        assert_eq!(rel_path("scalable/apps/a.svg", "scalable/apps"), "a.svg");
        assert_eq!(rel_path("scalable/apps/a.svg", "16x16/apps"), "../../scalable/apps/a.svg");
        assert_eq!(rel_path("a/b", "a/b"), ".");
    }

    #[test]
    fn icons_and_aliases_populate_the_theme() {
        let mut theme = Theme::new();
        theme.add_icon("apps", "foo", "<svg/>", "<svg/>", "");
        assert_eq!(theme.names["foo"], "scalable/apps/foo.svg");
        assert!(theme.files.contains_key("bare/apps/foo.svg"));
        assert!(theme.add_alias("bar", "foo", ""));
        assert_eq!(theme.names["bar"], "scalable/apps/foo.svg");
        assert!(!theme.add_alias("bar", "foo", ""), "already named");
        assert!(!theme.add_alias("bad name", "foo", ""));
        assert!(!theme.add_alias("baz", "missing", ""));
    }

    #[test]
    fn small_sizes_link_to_the_first() {
        let mut theme = Theme::new();
        theme.add_icon("apps", "foo", "<svg/>", "", "<small/>");
        assert!(theme.files.contains_key("16x16/apps/foo.svg"));
        assert_eq!(theme.links["22x22/apps/foo.svg"], "../../16x16/apps/foo.svg");
        assert_eq!(theme.links["24x24/apps/foo.svg"], "../../16x16/apps/foo.svg");
        assert_eq!(theme.contexts(&[]), ["apps"]);
    }

    #[test]
    fn index_rendering_fills_the_template() {
        let assets = Assets::from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"));
        let tmpl = read_index_template(&assets).unwrap();
        assert_eq!(index_name(&tmpl), "Dux Icons");
        let index = render_index(&tmpl, "Dux Icons", &["hicolor".to_string()], &["apps".to_string()], &[], &[], &[".kde.svg".to_string()]).unwrap();
        assert!(index.contains("Name=Dux Icons"));
        assert!(index.contains("KDE-Extensions=.png,.svgz,.svg,.xpm,.kde.svg"));
        assert!(index.contains("scalable/apps"));
        assert!(index.contains("[scalable/apps]\nContext=Applications"));
        assert!(index.ends_with('\n'));
        assert!(render_index(&tmpl, "bad\nname", &[], &[], &[], &[], &[]).is_err());
        assert!(render_index(&tmpl, "ok", &[], &[], &[], &[], &[]).is_ok());
        assert!(render_index("<svg/>", "ok", &[], &[], &[], &[], &[]).is_err(), "no Name= line");
    }

    #[test]
    fn kde_fallbacks_shorten_names() {
        let known = |name: &str| ["apps", "text-x-generic"].contains(&name);
        assert_eq!(kde_fallback("text-x-generic", known), "text-x-generic");
        assert_eq!(kde_fallback("apps-foo-bar", |n| n == "apps"), "apps");
        assert_eq!(kde_fallback("text", known), "text-x-generic");
        assert_eq!(kde_fallback("image-x-generic", known), "");
        assert_eq!(kde_fallback("-", known), "");
    }

    #[test]
    fn summary_counts_lines() {
        let mut report = Report::new();
        report.count("own");
        report.count("entries");
        report.count("entries-visible");
        report.skip("vendor", "not-found", "x");
        let lines = summarize(&report, false);
        assert!(lines[0].starts_with("own icons: 1 built"));
        assert!(lines.iter().any(|l| l.contains("vendor icons:") && l.contains("1 skipped")));
        assert!(lines.iter().any(|l| l.contains("skipped vendor [not-found] 1: x")));
    }
}
