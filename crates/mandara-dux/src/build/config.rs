//! Build options, recipe resolution, palette loading and tile specifications.

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{Map, Value};

use crate::assets::Assets;
use crate::color::{self, Palette, Slot, Tile, TilesConfig};
use crate::error::{DuxError, Result};
use crate::template::match_glob;
use crate::xdg::{self, Dirs};

/// The theme's icon-paths listing.
pub const PATHS_FILE: &str = "icon-paths.json";
/// The marker a published theme directory carries.
pub const MARKER_TEXT: &str = "dux-icons 1\n";

/// Configures a Dux Icons build, fingerprint or source dump.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub out: String,
    pub name: Option<String>,
    pub palette: String,
    pub from_dms: bool,
    pub mode: String,
    pub tile: String,
    pub glyph: String,
    pub back: String,
    pub app_style: String,
    pub shape: String,
    pub gradient: Option<bool>,
    pub tiles: String,
    pub tiles_data: Option<TilesConfig>,
    pub own_tone: Option<f64>,
    pub own_tile: String,
    pub initials: Option<bool>,
    pub files_style: String,
    pub optical_size: Option<bool>,
    pub plate_bleed: Option<bool>,
    pub min_raster: Option<i64>,
    pub highlight: Option<bool>,
    pub shadow: Option<bool>,
    pub finish_strength: Option<f64>,
    pub small_sizes: Option<bool>,
    pub symbolic: Option<bool>,
    pub folder_colors: Option<bool>,
    /// Themes looked in, in order, for names the pack does not draw; empty
    /// takes the recipe's `inherits`. `hicolor` is always last.
    pub inherits: Vec<String>,
    /// Generates raster logo cutouts when no cutout is supplied.
    pub auto_cutout: bool,
    pub dump_sources: bool,
    pub fingerprint: bool,
    pub verbose: bool,
    pub env: Vec<String>,
    pub src_dir: Option<PathBuf>,
    /// The checkout `--out` must stay out of.
    pub root_dir: String,
}

/// How vendor art is fitted into its tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FitConfig {
    pub optical: bool,
    pub bleed: bool,
    pub min_raster: u32,
}

/// Glob patterns paired with recipe layout values.
#[derive(Clone, Debug, Default)]
pub struct OverrideRule {
    pub patterns: Vec<String>,
    pub values: Map<String, Value>,
}

fn load_json_disk(path: &str) -> Result<Value> {
    let data = std::fs::read(path).map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound => DuxError::build(format!("missing file: {path}")),
        _ => DuxError::build(format!("cannot read {path}: {err}")),
    })?;
    serde_json::from_slice(&data).map_err(|_| DuxError::build(format!("cannot read {path}")))
}

fn load_json_assets(assets: &Assets, rel: &str, display: &str) -> Result<Value> {
    let data = assets.read(rel).ok_or_else(|| DuxError::build(format!("missing file: {display}")))?;
    serde_json::from_slice(&data).map_err(|_| DuxError::build(format!("cannot read {display}")))
}

/// Loads `recipe.json`, selects the target shape and merges the shape's fit
/// settings into its layout. Returns `(raw recipe, resolved shape, fitted
/// recipe)`.
pub fn load_recipe(assets: &Assets, shape: &str) -> Result<(Map<String, Value>, String, Map<String, Value>)> {
    let (raw_recipe, _source) = xdg::load_recipe(Some(assets), "")?;
    let mut resolved_shape = shape.to_string();
    if resolved_shape.is_empty() {
        if let Some(Value::String(template)) = raw_recipe.get("template") {
            resolved_shape.clone_from(template);
        }
        if resolved_shape.is_empty() {
            resolved_shape = "circle".to_string();
        }
    }
    let fit = match raw_recipe.get("shapes") {
        Some(Value::Object(shapes)) => match shapes.get(&resolved_shape) {
            Some(Value::Object(fit)) => Some(fit.clone()),
            Some(_) => return Err(DuxError::build(format!("recipe 'shapes.{resolved_shape}' must be an object"))),
            None => None,
        },
        Some(Value::Null) | None => None,
        Some(_) => return Err(DuxError::build("recipe 'shapes' must be an object")),
    };
    let mut merged_layout = match raw_recipe.get("layout") {
        Some(Value::Object(layout)) => layout.clone(),
        Some(Value::Null) | None => Map::new(),
        Some(_) => return Err(DuxError::build("recipe 'layout' must be an object")),
    };
    if let Some(fit) = fit {
        merged_layout.extend(fit);
    }
    let mut fitted = raw_recipe.clone();
    fitted.insert("layout".to_string(), Value::Object(merged_layout));
    Ok((raw_recipe, resolved_shape, fitted))
}

/// The effective `appStyle` from the recipe (`appStyle`, or the legacy
/// `mono` flag).
pub fn recipe_app_style(recipe: &Map<String, Value>) -> Result<String> {
    match recipe.get("appStyle") {
        None | Some(Value::Null) => Ok(if truthy(recipe.get("mono")) { "tinted".to_string() } else { "color".to_string() }),
        Some(Value::String(style)) if color::APP_STYLES.contains(&style.as_str()) => Ok(style.clone()),
        Some(other) => Err(DuxError::build(format!("recipe 'appStyle' must be one of {}: {other}", color::APP_STYLES.join(", ")))),
    }
}

/// Optical sizing, plate bleed and minimum raster from the CLI options and
/// the recipe.
pub fn fit_options(opts: &Options, recipe: &Map<String, Value>) -> Result<FitConfig> {
    let min_raster = match opts.min_raster {
        Some(min_raster) => {
            if min_raster < 0 {
                return Err(DuxError::build(format!("the least raster side must be a whole number of pixels from 0: {min_raster}")));
            }
            min_raster as u32
        }
        None => match recipe.get("minRaster") {
            Some(raw) if !raw.is_null() => as_whole_non_neg_int(raw).ok_or_else(|| DuxError::build(format!("the least raster side must be a whole number of pixels from 0: {raw}")))?,
            _ => 0,
        },
    };
    let optical = opts.optical_size.unwrap_or_else(|| truthy(recipe.get("opticalSize")));
    let bleed = opts.plate_bleed.unwrap_or_else(|| truthy(recipe.get("plateBleed")));
    Ok(FitConfig { optical, bleed, min_raster })
}

/// Parses and validates the recipe's layout override rules.
pub fn override_rules(recipe: &Map<String, Value>) -> Result<Vec<OverrideRule>> {
    let Some(raw) = recipe.get("overrides").filter(|raw| !raw.is_null()) else { return Ok(Vec::new()) };
    let items: Vec<&Value> = match raw {
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    let mut rules = Vec::with_capacity(items.len());
    for item in items {
        let Value::Object(rule) = item else {
            return Err(DuxError::build("recipe 'overrides': each entry needs \"match\": a pattern or a list of patterns"));
        };
        let patterns = match rule.get("match") {
            Some(Value::String(pattern)) => vec![pattern.clone()],
            Some(Value::Array(items)) if !items.is_empty() => items
                .iter()
                .map(|p| p.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| DuxError::build("recipe 'overrides': each entry needs \"match\": a pattern or a list of patterns"))?,
            _ => return Err(DuxError::build("recipe 'overrides': each entry needs \"match\": a pattern or a list of patterns")),
        };
        let values = rule.iter().filter(|(key, _)| key.as_str() != "match").map(|(key, value)| (key.clone(), value.clone())).collect();
        rules.push(OverrideRule { patterns, values });
    }
    Ok(rules)
}

/// The optical correction for one app's tiled artwork.
pub fn app_art_scale(name: &str, recipe: &Map<String, Value>) -> Result<f64> {
    let rules = override_rules(recipe)?;
    let mut scale = 1.0;
    let rel = format!("apps/{name}");
    for rule in rules {
        let Some(raw) = rule.values.get("scale") else { continue };
        if !rule.patterns.iter().any(|pattern| match_glob(pattern, name) || match_glob(pattern, &rel)) {
            continue;
        }
        match as_finite_float(raw) {
            Some(v) if v > 0.0 && v <= 2.0 => scale = v,
            _ => return Err(DuxError::build(format!("recipe layout for '{rel}': scale needs a number above 0 and at most 2, not {raw}"))),
        }
    }
    Ok(scale)
}

/// The canvas slot for one icon from the recipe's layout defaults and
/// matching overrides.
pub fn layout_for(context: &str, name: &str, recipe: &Map<String, Value>, own: bool) -> Result<Slot> {
    let layout = recipe.get("layout").and_then(Value::as_object);
    let rules = override_rules(recipe)?;
    let mut spec = Map::new();
    let rel = format!("{context}/{name}");
    for rule in rules {
        if rule.patterns.iter().any(|pattern| match_glob(pattern, name) || match_glob(pattern, &rel)) {
            spec.extend(rule.values);
        }
    }
    let mut default_padding = 0.16;
    if own {
        default_padding = 0.2;
        if let Some(layout) = layout
            && let Some(raw) = layout.get("ownPadding").filter(|raw| !raw.is_null())
        {
            default_padding = as_finite_float(raw).ok_or_else(|| DuxError::build(format!("recipe layout for '{rel}': invalid ownPadding {raw}")))?;
        }
    } else if let Some(layout) = layout
        && let Some(raw) = layout.get("vendorPadding").filter(|raw| !raw.is_null())
    {
        default_padding = as_finite_float(raw).ok_or_else(|| DuxError::build(format!("recipe layout for '{rel}': invalid vendorPadding {raw}")))?;
    }
    let padding = match spec.get("padding") {
        Some(raw) => as_finite_float(raw).ok_or_else(|| DuxError::build(format!("recipe layout for '{rel}': invalid padding {raw}")))?,
        None => default_padding,
    };
    let offset = match spec.get("offset").or_else(|| layout.and_then(|l| l.get("offset")).filter(|raw| !raw.is_null())) {
        Some(raw) => {
            let Value::Array(arr) = raw else {
                return Err(DuxError::build(format!("recipe layout for '{rel}': offset needs two numbers")));
            };
            if arr.len() != 2 {
                return Err(DuxError::build(format!("recipe layout for '{rel}': offset needs two numbers")));
            }
            match (as_finite_float(&arr[0]), as_finite_float(&arr[1])) {
                (Some(x), Some(y)) => [x, y],
                _ => return Err(DuxError::build(format!("recipe layout for '{rel}': offset needs two numbers"))),
            }
        }
        None => [0.0, 0.0],
    };
    Slot::new(padding, offset)
}

/// The theme tile, glyph and back colours from the DMS cache, a palette file
/// or CLI overrides.
pub fn load_palette(opts: &Options, recipe: &Map<String, Value>, dirs: &Dirs, assets: &Assets) -> Result<Palette> {
    let mut palette: HashMap<String, String> = HashMap::new();

    if opts.from_dms {
        let dms_path = format!("{}/dms/dms-colors.json", dirs.cache_home);
        let raw = load_json_disk(&dms_path)?;
        let Value::Object(data) = raw else {
            return Err(DuxError::build(format!("{dms_path} is not a JSON object")));
        };
        let mut mode = opts.mode.clone();
        if mode.is_empty() {
            mode = match data.get("mode") {
                Some(Value::String(m)) if !m.is_empty() => m.clone(),
                _ => "dark".to_string(),
            };
        }
        let all_colors = data.get("colors").and_then(Value::as_object);
        let Some(mode_colors) = all_colors.and_then(|colors| colors.get(&mode)).and_then(Value::as_object) else {
            return Err(DuxError::build(format!("{dms_path} has no colors for mode '{mode}'")));
        };
        let mut tokens: HashMap<String, String> = HashMap::new();
        if let Some(Value::Object(raw_tokens)) = recipe.get("tokens") {
            for (key, value) in raw_tokens {
                if let Value::String(s) = value {
                    tokens.insert(key.clone(), s.clone());
                }
            }
        }
        if let Some(badge) = tokens.get("badge").cloned() {
            if !tokens.contains_key("tile") {
                tokens.insert("tile".to_string(), badge);
            }
            tokens.remove("badge");
        }
        let mut roles: HashMap<String, String> = HashMap::from([("tile".to_string(), "primary".to_string()), ("glyph".to_string(), "on_primary".to_string())]);
        roles.extend(tokens);
        for token in ["tile", "glyph", "back"] {
            let role = roles.get(token).cloned().unwrap_or_default();
            if !role.is_empty()
                && let Some(value) = mode_colors.get(&role).filter(|v| !v.is_null() && v.as_str() != Some(""))
            {
                let text = value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string());
                palette.insert(token.to_string(), color::normalize_color(&text, &format!("{dms_path}: {role}"))?);
                continue;
            }
            if token != "back" {
                return Err(DuxError::build(format!("{dms_path} is missing '{role}' for mode '{mode}'")));
            }
        }
    } else {
        let (raw, origin) = if !opts.palette.is_empty() {
            (load_json_disk(&opts.palette)?, opts.palette.clone())
        } else {
            (load_json_assets(assets, "src/palette.json", "src/palette.json")?, "src/palette.json".to_string())
        };
        let Value::Object(mut data) = raw else {
            return Err(DuxError::build(format!("{origin} is not a JSON object")));
        };
        if !data.contains_key("tile")
            && let Some(badge) = data.get("badge").cloned()
        {
            data.insert("tile".to_string(), badge);
        }
        let overrides = [("tile", opts.tile.as_str()), ("glyph", opts.glyph.as_str()), ("back", opts.back.as_str())];
        for token in ["tile", "glyph", "back"] {
            if let Some(value) = data.get(token) {
                let text = value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string());
                palette.insert(token.to_string(), color::normalize_color(&text, &format!("{origin}: {token}"))?);
            } else if token != "back" && overrides.iter().find(|(key, _)| *key == token).is_some_and(|(_, value)| value.is_empty()) {
                return Err(DuxError::build(format!("{origin} is missing '{token}'")));
            }
        }
    }

    for (token, value) in [("tile", &opts.tile), ("glyph", &opts.glyph), ("back", &opts.back)] {
        if !value.is_empty() {
            palette.insert(token.to_string(), color::normalize_color(value, &format!("--{token}"))?);
        }
    }
    let back = match palette.get("back") {
        Some(back) if !back.is_empty() => back.clone(),
        _ => color::darker(palette.get("tile").map_or("", String::as_str))?,
    };
    Ok(Palette { tile: palette.get("tile").cloned().unwrap_or_default(), glyph: palette.get("glyph").cloned().unwrap_or_default(), back })
}

/// Parses and validates a per-app, shell and Dux tile overrides JSON file.
pub fn load_tiles(path: &str, palette: &Palette) -> Result<TilesConfig> {
    let raw = load_json_disk(path)?;
    let Value::Object(data) = raw else {
        return Err(DuxError::build(format!("{path} must be a JSON object; its \"apps\", if any, an object of icon names")));
    };
    let apps_map = match data.get("apps") {
        Some(Value::Object(apps)) => Some(apps.clone()),
        Some(_) => return Err(DuxError::build(format!("{path} must be a JSON object; its \"apps\", if any, an object of icon names"))),
        None => None,
    };
    if !data.contains_key("apps") && !data.contains_key("shell") && !data.contains_key("dux") {
        return Err(DuxError::build(format!("{path} needs at least one of \"apps\", \"shell\" or \"dux\"")));
    }
    let mut out = TilesConfig::default();
    for (name, raw_spec) in apps_map.unwrap_or_default() {
        let Value::Object(spec) = raw_spec else {
            return Err(DuxError::build(format!("{path}: apps.{name} needs a tile color")));
        };
        out.apps.insert(name.clone(), color::parse_tile(&spec, &format!("{path}: apps.{name}"), palette)?);
    }
    for key in ["shell", "dux"] {
        let Some(raw_spec) = data.get(key) else { continue };
        let Value::Object(spec) = raw_spec else {
            return Err(DuxError::build(format!("{path}: {key} needs a tile color")));
        };
        let mut tile = color::parse_tile(spec, &format!("{path}: {key}"), palette)?;
        let tint = match spec.get("tint") {
            Some(Value::String(tint)) => color::normalize_color(tint, &format!("{path}: {key}.tint"))?,
            Some(other) => color::normalize_color(&other.to_string(), &format!("{path}: {key}.tint"))?,
            None => tile.tile.clone(),
        };
        tile.tint = tint;
        if key == "shell" {
            out.shell = Some(tile);
        } else {
            out.dux = Some(tile);
        }
    }
    Ok(out)
}

/// Validates and normalizes an in-memory [`TilesConfig`] against `palette`.
pub fn normalize_tiles(cfg: &TilesConfig, palette: &Palette) -> Result<TilesConfig> {
    let mut out = TilesConfig::default();
    for (name, tile) in &cfg.apps {
        out.apps.insert(name.clone(), normalize_tile(tile, &format!("tiles.apps.{name}"), palette, false)?);
    }
    if let Some(shell) = &cfg.shell {
        out.shell = Some(normalize_tile(shell, "tiles.shell", palette, true)?);
    }
    if let Some(dux) = &cfg.dux {
        out.dux = Some(normalize_tile(dux, "tiles.dux", palette, true)?);
    }
    Ok(out)
}

fn normalize_tile(tile: &Tile, where_: &str, palette: &Palette, with_tint: bool) -> Result<Tile> {
    let mut out = Tile { tile: color::normalize_color(&tile.tile, &format!("{where_}.tile"))?, cutout: tile.cutout.clone(), glass: tile.glass, has_glass: tile.has_glass, ..Default::default() };
    let glyph_src = if tile.glyph.is_empty() { &palette.glyph } else { &tile.glyph };
    out.glyph = color::normalize_color(glyph_src, &format!("{where_}.glyph"))?;
    out.back = if tile.back.is_empty() { color::darker(&out.tile)? } else { color::normalize_color(&tile.back, &format!("{where_}.back"))? };
    if !tile.ring.is_empty() {
        out.ring = color::normalize_color(&tile.ring, &format!("{where_}.ring"))?;
    }
    if !tile.bare.is_empty() {
        out.bare = color::normalize_color(&tile.bare, &format!("{where_}.bare"))?;
    }
    if tile.reach != 0.0 {
        if !tile.reach.is_finite() || tile.reach < 0.0 {
            return Err(DuxError::build(format!("{where_}.reach must be a number above 0: {}", tile.reach)));
        }
        out.reach = tile.reach;
    }
    if with_tint {
        out.tint = if tile.tint.is_empty() { out.tile.clone() } else { color::normalize_color(&tile.tint, &format!("{where_}.tint"))? };
    }
    Ok(out)
}

/// JSON truthiness as the recipe treats it: null, false, 0 and "" are false.
pub fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

pub fn as_finite_float(value: &Value) -> Option<f64> {
    value.as_f64().filter(|f| f.is_finite())
}

fn as_whole_non_neg_int(value: &Value) -> Option<u32> {
    let f = value.as_f64()?;
    if !f.is_finite() || f < 0.0 || f.trunc() != f || f > u32::MAX as f64 {
        return None;
    }
    Some(f as u32)
}

/// A recipe boolean, with an optional override.
pub fn bool_from_recipe(recipe: &Map<String, Value>, key: &str, override_: Option<bool>) -> bool {
    override_.unwrap_or_else(|| truthy(recipe.get(key)))
}

/// Trims and dedupes themes and puts `hicolor` last; a name that cannot sit
/// in `Inherits=` is an error.
pub fn inherit_chain(themes: &[String]) -> Result<Vec<String>> {
    let mut chain: Vec<String> = Vec::with_capacity(themes.len() + 1);
    let mut has_theme = false;
    for raw in themes {
        let name = raw.trim();
        if name.is_empty() {
            continue;
        }
        has_theme = true;
        if name == "hicolor" || chain.iter().any(|seen| seen == name) {
            continue;
        }
        if name.starts_with('.') || name.chars().any(bad_theme_rune) {
            return Err(DuxError::build(format!("cannot inherit {raw:?}: not an icon theme directory name")));
        }
        chain.push(name.to_string());
    }
    if !themes.is_empty() && !has_theme {
        return Err(DuxError::build("inherits needs at least one icon theme directory name"));
    }
    chain.push("hicolor".to_string());
    Ok(chain)
}

/// Toolkits split `Inherits=` on commas, semicolons or spaces.
fn bad_theme_rune(ch: char) -> bool {
    ch < '\u{20}' || ch == '\u{7f}' || matches!(ch, '/' | '\\' | ',' | ';' | '=' | '"') || ch.is_whitespace()
}

pub fn resolve_inherits(themes: &[String], recipe: &Map<String, Value>) -> Result<Vec<String>> {
    let themes = if themes.is_empty() { recipe_strings(recipe, "inherits", &["hicolor".to_string()]) } else { themes.to_vec() };
    inherit_chain(&themes)
}

/// The chain a build inherits when no themes are given.
pub fn default_inherits(assets: &Assets) -> Result<Vec<String>> {
    let (_, _, recipe) = load_recipe(assets, "")?;
    resolve_inherits(&[], &recipe)
}

pub fn recipe_strings(recipe: &Map<String, Value>, key: &str, fallback: &[String]) -> Vec<String> {
    match recipe.get(key) {
        Some(Value::Array(items)) if !items.is_empty() => items.iter().map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).collect(),
        _ => fallback.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets() -> Assets {
        Assets::from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"))
    }

    #[test]
    fn the_embedded_recipe_loads() {
        let assets = assets();
        let (raw, shape, fitted) = load_recipe(&assets, "").unwrap();
        assert!(!shape.is_empty());
        assert!(raw.contains_key("layout"));
        assert!(fitted.contains_key("layout"));
        assert!(shapes_has(&assets, &shape));
    }

    fn shapes_has(assets: &Assets, shape: &str) -> bool {
        assets.exists(&format!("src/templates/{shape}.svg"))
    }

    #[test]
    fn inheritance_always_ends_in_hicolor() {
        assert_eq!(inherit_chain(&["Papirus".to_string(), "hicolor".to_string(), "Papirus".to_string()]).unwrap(), ["Papirus", "hicolor"]);
        assert_eq!(inherit_chain(&[]).unwrap(), ["hicolor"]);
        assert!(inherit_chain(&[".hidden".to_string()]).is_err());
        assert!(inherit_chain(&["bad,name".to_string()]).is_err());
        assert!(inherit_chain(&["".to_string()]).is_err());
    }

    #[test]
    fn palette_overrides_win() {
        let assets = assets();
        let dirs = Dirs::new(&HashMap::new());
        let (_, _, recipe) = load_recipe(&assets, "").unwrap();
        let opts = Options { tile: "#9ecaff".to_string(), glyph: "#003258".to_string(), ..Default::default() };
        let palette = load_palette(&opts, &recipe, &dirs, &assets).unwrap();
        assert_eq!(palette.tile, "#9ecaff");
        assert_eq!(palette.glyph, "#003258");
        assert!(!palette.back.is_empty());
        let opts = Options { tile: "not-a-color".to_string(), ..Default::default() };
        assert!(load_palette(&opts, &recipe, &dirs, &assets).is_err());
    }

    #[test]
    fn tiles_parse_from_json() {
        let palette = Palette { tile: "#9ecaff".into(), glyph: "#003258".into(), back: "#7ba7db".into() };
        let spec: Map<String, Value> = serde_json::from_str(r##"{"tile":"#112233","ring":"#445566"}"##).unwrap();
        let tile = color::parse_tile(&spec, "t", &palette).unwrap();
        assert_eq!((tile.tile.as_str(), tile.ring.as_str()), ("#112233", "#445566"));
        let normalized = normalize_tile(&tile, "t", &palette, true).unwrap();
        assert_eq!(normalized.tint, "#112233");
        assert_eq!(normalized.glyph, palette.glyph);
    }
}
