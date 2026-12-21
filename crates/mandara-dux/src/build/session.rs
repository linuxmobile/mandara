//! The build session: opening a run's inputs once, then listing sources or
//! building and publishing the theme.


use serde_json::{Map, Value};

use crate::assets::Assets;
use crate::color::{self, TilesConfig};
use crate::error::{DuxError, Result};
use crate::ink;
use crate::svg;
use crate::template::Templates;
use crate::xdg::{self, Dirs};

use super::{
    FitConfig, Measures, Options, PATHS_FILE, PRODUCT, RasterDiskCache, Report, Theme, as_finite_float, bool_from_recipe, build_fallbacks, build_folder_colors, build_inherited, build_own,
    build_own_aliases, build_vendor_with_measures, build_window_aliases, env_slice_to_map, fit_options, index_name, is_fit_style, is_glyph_style, load_palette, load_recipe, load_tiles,
    normalize_tiles, publish, read_index_template, recipe_app_style, render_index, resolve_inherits, small_dir, summarize, tile_or_palette,
};

/// The generator options this build supports.
pub const CAPABILITIES: [&str; 14] = [
    "highlight",
    "own-tile",
    "initials",
    "optical-size",
    "plate-bleed",
    "min-raster",
    "small-sizes",
    "symbolic",
    "folder-colors",
    "app-style-glass",
    "shadow",
    "finish-strength",
    "inherits",
    "shape-none",
];

/// A completed build.
#[derive(Clone, Debug, Default)]
pub struct BuildResult {
    pub fingerprint: String,
    pub files: usize,
    pub links: usize,
    pub warnings: Vec<String>,
}

/// Caches opened assets, XDG lookups, the fingerprint and icon measurements
/// across source listing and build.
pub struct Session {
    opts: Options,
    dirs: Dirs,
    assets: Assets,
    shape: String,
    untiled: bool,
    recipe: Map<String, Value>,
    fit: FitConfig,
    fingerprint: String,
    measures: Option<Measures>,
}

/// The asset tree a run reads: a checkout when given, else the embedded one.
pub fn options_assets(opts: &Options) -> Assets {
    match &opts.src_dir {
        Some(dir) => Assets::from_dir(dir),
        None => Assets::EMBEDDED,
    }
}

/// The build input digest for `opts`, without running a build.
pub fn fingerprint(opts: &Options) -> Result<String> {
    let mut dirs = Dirs::new(&env_slice_to_map(Some(&opts.env)));
    let assets = options_assets(opts);
    xdg::fingerprint(&mut dirs, Some(&assets), "")
}

impl Session {
    /// Prepares assets, lookups, fingerprint, recipe and fit options.
    pub fn open(opts: Options) -> Result<Self> {
        let mut dirs = Dirs::new(&env_slice_to_map(Some(&opts.env)));
        let assets = options_assets(&opts);
        let digest = xdg::fingerprint(&mut dirs, Some(&assets), "")?;
        let untiled = opts.shape == color::NO_SHAPE;
        let requested = if untiled { "" } else { opts.shape.as_str() };
        let (_, shape, recipe) = load_recipe(&assets, requested)?;
        let fit = fit_options(&opts, &recipe)?;
        Ok(Self { opts, dirs, assets, shape, untiled, recipe, fit, fingerprint: digest, measures: None })
    }

    /// The input digest captured when the session opened.
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// Resolves each eligible app icon's source file and warms shared
    /// measurement state.
    pub fn vendor_sources(&mut self) -> Result<std::collections::HashMap<String, String>> {
        if self.measures.is_none() {
            self.measures = Some(Measures::new(Some(&self.dirs), Some(self.assets.clone()), &[]));
        }
        let measures = self.measures.as_ref().expect("just created");
        let sources = super::vendor_sources(&self.recipe, &self.dirs, &self.assets, self.fit)?;
        measures.save(false);
        if let Some(lookups) = &self.dirs.lookups {
            lookups.save();
        }
        Ok(sources)
    }

    /// Renders and publishes the theme, with optional in-memory tile
    /// overrides.
    pub fn build(&mut self, tiles_cfg: Option<&TilesConfig>, stdout: &mut dyn std::io::Write, stderr: &mut dyn std::io::Write) -> Result<BuildResult> {
        let started = std::time::Instant::now();
        let opts = self.opts.clone();
        let out = if !opts.out.is_empty() {
            std::path::absolute(&opts.out).map_err(|err| DuxError::build(format!("invalid --out {}: {err}", opts.out)))?.display().to_string()
        } else {
            xdg::dirs::join_path(&[&self.dirs.data_home, "icons", super::DEFAULT_OUT_NAME])
        };
        super::check_out_dir(&out, &opts.root_dir)?;

        let palette = load_palette(&opts, &self.recipe, &self.dirs, &self.assets)?;
        let mut tiles = TilesConfig::default();
        let mut has_tiles = false;
        if let Some(cfg) = tiles_cfg {
            tiles = normalize_tiles(cfg, &palette)?;
            has_tiles = true;
        } else if let Some(data) = &opts.tiles_data {
            tiles = normalize_tiles(data, &palette)?;
            has_tiles = true;
        } else if !opts.tiles.is_empty() {
            tiles = load_tiles(&opts.tiles, &palette)?;
            has_tiles = true;
        }

        let app_style = if opts.app_style.is_empty() {
            recipe_app_style(&self.recipe)?
        } else {
            if !color::APP_STYLES.contains(&opts.app_style.as_str()) {
                return Err(DuxError::build(format!("app style must be one of {}: {:?}", color::APP_STYLES.join(", "), opts.app_style)));
            }
            opts.app_style.clone()
        };

        let strength = match opts.finish_strength {
            Some(strength) => {
                if !(0.0..=100.0).contains(&strength) {
                    return Err(DuxError::build(format!("needs a strength from 0 to 100, not {strength}")));
                }
                strength
            }
            None => match self.recipe.get("finishStrength").filter(|v| !v.is_null()) {
                Some(raw) => match as_finite_float(raw) {
                    Some(v) if (0.0..=100.0).contains(&v) => v,
                    _ => return Err(DuxError::build(format!("recipe 'finishStrength' must be a number from 0 to 100: {raw}"))),
                },
                None => color::FINISH_STRENGTH,
            },
        };
        if app_style == "glass" {
            tiles = color::glass_tiles(&tiles, &palette, Some(strength))?;
        }

        let gradient = bool_from_recipe(&self.recipe, "gradient", opts.gradient);
        let highlight = bool_from_recipe(&self.recipe, "highlight", opts.highlight);
        let shadow = bool_from_recipe(&self.recipe, "shadow", opts.shadow);

        let files_style = if !opts.files_style.is_empty() {
            opts.files_style.clone()
        } else {
            match self.recipe.get("filesStyle").filter(|v| !v.is_null()) {
                Some(Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
                None => "standard".to_string(),
            }
        };
        if !color::FILES_STYLES.contains(&files_style.as_str()) {
            return Err(DuxError::build(format!("recipe 'filesStyle' must be one of {}: {files_style:?}", color::FILES_STYLES.join(", "))));
        }

        let own_tile = if !opts.own_tile.is_empty() {
            opts.own_tile.clone()
        } else {
            match self.recipe.get("ownTile").filter(|v| !v.is_null()) {
                Some(Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
                None => "theme".to_string(),
            }
        };
        if !color::OWN_TILES.contains(&own_tile.as_str()) {
            return Err(DuxError::build(format!("recipe 'ownTile' must be one of {}: {own_tile:?}", color::OWN_TILES.join(", "))));
        }
        if let Some(tone) = opts.own_tone
            && !(0.0..=100.0).contains(&tone)
        {
            return Err(DuxError::build(format!("needs a lightness from 0 to 100, not {tone}")));
        }
        let monograms = bool_from_recipe(&self.recipe, "initials", opts.initials);

        let templates = Templates::new(&self.assets, &self.shape, gradient)?.with_highlight(highlight).with_shadow(shadow).with_strength(strength);
        let base_tmpl_doc = templates.get(&tile_or_palette(None, &palette))?;

        let small_sizes = bool_from_recipe(&self.recipe, "smallSizes", opts.small_sizes);
        let small_tmpl = if small_sizes { Some(Templates::new(&self.assets, &self.shape, false)?.with_flat(true)) } else { None };

        let inherits = resolve_inherits(&opts.inherits, &self.recipe)?;
        let output_theme = xdg::dirs::base_path(&out);
        if inherits.contains(&output_theme) {
            return Err(DuxError::build(format!("cannot inherit the output theme {output_theme:?}")));
        }
        let symbolic = bool_from_recipe(&self.recipe, "symbolic", opts.symbolic);
        let folder_colors = bool_from_recipe(&self.recipe, "folderColors", opts.folder_colors);

        let index_template = read_index_template(&self.assets)?;
        let mut name = index_name(&index_template);
        if let Some(given) = &opts.name {
            name.clone_from(given);
        }

        let mut theme = Theme::new();
        theme.untiled = self.untiled;
        let mut report = Report::new();
        // Fitting only places art on a tile.
        let fit = if self.untiled { FitConfig::default() } else { self.fit };
        if is_fit_style(&app_style) && (fit.optical || fit.bleed) {
            let _ = ink::tile_zone(templates.text(), Some(&svg::markup_outlines));
        }

        build_own(&mut theme, &self.recipe, &self.assets, &base_tmpl_doc, &palette, &mut report, tiles.shell.as_ref(), Some(&templates), &files_style, &app_style, small_tmpl.as_ref(), opts.own_tone)?;
        build_own_aliases(&mut theme, &self.assets, &mut report)?;
        if folder_colors {
            build_folder_colors(&mut theme, &self.recipe, &self.assets, &templates, &palette, &mut report, &files_style)?;
        }

        let auto_cutouts = if opts.auto_cutout && is_glyph_style(&app_style) { RasterDiskCache::new(&self.dirs.cache_home, "cutouts") } else { None };
        let raster_cache = RasterDiskCache::new(&self.dirs.cache_home, "rasters");
        build_vendor_with_measures(
            &mut theme,
            &self.recipe,
            &self.dirs,
            &self.assets,
            &templates,
            &palette,
            &app_style,
            &mut report,
            &tiles,
            opts.own_tone,
            &own_tile,
            monograms,
            small_tmpl.as_ref(),
            symbolic,
            &inherits,
            fit,
            self.measures.as_ref(),
            auto_cutouts.as_ref(),
            raster_cache.as_ref(),
        )?;

        build_fallbacks(&mut theme, &self.dirs, &mut report);
        build_window_aliases(&mut theme, &self.dirs, &inherits, &mut report);
        build_inherited(&mut theme, &self.dirs, &inherits, &mut report);

        if !theme.paths.is_empty() {
            let listed: Map<String, Value> =
                theme.paths.iter().map(|(icon_path, icon_name)| (icon_path.clone(), Value::String(theme.names.get(icon_name).cloned().unwrap_or_default()))).collect();
            theme.files.insert(PATHS_FILE.to_string(), super::write_indented_json(&Value::Object(listed)).into_bytes());
        }

        let small_dirs: Vec<String> = color::SMALL_SIZES.iter().map(|size| small_dir(i64::from(*size))).collect();
        let small_contexts = theme.contexts(&small_dirs.iter().map(String::as_str).collect::<Vec<_>>());
        let symbolic_contexts = theme.contexts(&[color::SYMBOLIC]);
        let index = render_index(&index_template, &name, &inherits, &theme.contexts(&[]), &small_contexts, &symbolic_contexts, theme.kde_extensions())?;

        publish(&out, &opts.root_dir, &theme, &index)?;
        if let Some(cache) = &auto_cutouts {
            cache.prune();
        }
        if let Some(cache) = &raster_cache {
            cache.prune();
        }
        if let Some(lookups) = &self.dirs.lookups {
            lookups.save();
        }
        let elapsed = started.elapsed().as_secs_f64();

        for warning in &report.warnings {
            let _ = writeln!(stderr, "{PRODUCT}: warning: {warning}");
        }
        let _ = writeln!(stdout, "{PRODUCT}: published '{name}' to {out}");
        for line in summarize(&report, opts.verbose) {
            let _ = writeln!(stdout, "  {line}");
        }

        let mut extra = String::new();
        if has_tiles {
            extra.push_str(&format!(" tiles={}", report.get("tiles")));
        }
        if tiles.shell.is_some() {
            extra.push_str(&format!(" shell={}", report.get("tiles-shell")));
        }
        if tiles.dux.is_some() {
            extra.push_str(&format!(" dux={}", report.get("tiles-dux")));
        }
        for key in ["ring", "reach"] {
            let n = report.get(&format!("tiles-{key}"));
            if n > 0 {
                extra.push_str(&format!(" {key}={n}"));
            }
        }
        if let Some(tone) = opts.own_tone {
            extra.push_str(&format!(" own-tone={}", color::fmt_num(tone, 2)));
        }
        if highlight {
            extra.push_str(" highlight=yes");
        }
        if shadow {
            extra.push_str(" shadow=yes");
        }
        if strength != color::FINISH_STRENGTH {
            extra.push_str(&format!(" finish-strength={}", color::fmt_num(strength, 4)));
        }
        let shape_label = if self.untiled { color::NO_SHAPE } else { self.shape.as_str() };
        let grad_label = if gradient { "yes" } else { "no" };
        let _ = writeln!(
            stdout,
            "  palette: tile={} glyph={} back={} apps={app_style} shape={shape_label} gradient={grad_label} files={files_style}{extra}",
            palette.tile, palette.glyph, palette.back
        );
        let _ = writeln!(stdout, "  {} files, {} symlinks, built in {elapsed:.2}s", theme.files.len(), theme.links.len());
        let _ = writeln!(stdout, "  fingerprint: {}", self.fingerprint);

        Ok(BuildResult { fingerprint: self.fingerprint.clone(), files: theme.files.len(), links: theme.links.len(), warnings: report.warnings.clone() })
    }
}

/// Runs a build, `--fingerprint` or `--dump-sources` and writes its output.
pub fn run(opts: Options, stdout: &mut dyn std::io::Write, stderr: &mut dyn std::io::Write) -> Result<()> {
    if opts.fingerprint {
        let digest = fingerprint(&opts)?;
        let _ = writeln!(stdout, "{digest}");
        return Ok(());
    }
    let mut session = Session::open(opts)?;
    if session.opts.dump_sources {
        let sources = session.vendor_sources()?;
        let mut apps = Map::new();
        for (name, path) in &sources {
            apps.insert(name.clone(), Value::String(path.clone()));
        }
        let listing = Value::Object(Map::from_iter([("apps".to_string(), Value::Object(apps)), ("fingerprint".to_string(), Value::String(session.fingerprint().to_string()))]));
        let _ = write!(stdout, "{}", super::write_indented_json(&listing));
        return Ok(());
    }
    let tiles = session.opts.tiles_data.clone();
    session.build(tiles.as_ref(), stdout, stderr)?;
    Ok(())
}

/// Runs the generator, reporting errors on `stderr`; the process exit code.
pub fn run_main(opts: Options, stdout: &mut dyn std::io::Write, stderr: &mut dyn std::io::Write) -> i32 {
    match run(opts, stdout, stderr) {
        Ok(()) => 0,
        Err(err) => {
            let _ = writeln!(stderr, "{PRODUCT}: error: {err}");
            1
        }
    }
}

/// Parses CLI arguments, handles `-h`/`--help`, and runs the pipeline.
pub fn main(args: &[String], env: &[String], stdout: &mut dyn std::io::Write, stderr: &mut dyn std::io::Write) -> i32 {
    let (mut opts, help) = match super::parse_args(args) {
        Ok(parsed) => parsed,
        Err(err) => {
            let _ = writeln!(stderr, "{PRODUCT}: error: {err}");
            return 2;
        }
    };
    if help {
        let _ = write!(stdout, "{}", super::help_text());
        return 0;
    }
    opts.env = env.to_vec();
    run_main(opts, stdout, stderr)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        Options { env: vec![format!("HOME={}", std::env::temp_dir().display())], ..Default::default() }
    }

    #[test]
    fn a_session_opens_with_the_embedded_assets() {
        let session = Session::open(options()).unwrap();
        assert!(!session.fingerprint().is_empty());
        assert!(!session.shape.is_empty());
        assert!(!session.untiled);
        let opts = Options { shape: color::NO_SHAPE.to_string(), ..options() };
        let session = Session::open(opts).unwrap();
        assert!(session.untiled);
    }

    #[test]
    fn capability_list_is_complete() {
        assert!(CAPABILITIES.contains(&"shape-none"));
        assert_eq!(CAPABILITIES.len(), 14);
    }
}
