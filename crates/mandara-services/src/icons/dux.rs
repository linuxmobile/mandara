//! Dux Icons: the icon theme generated from Mandara's Material palette.
//!
//! Dux frames each app's artwork on a Material tile and draws folders and file
//! types itself, painted from the palette, so the icons follow the wallpaper
//! and theme like the rest of the shell. The generator is `mandara-dux`; this
//! module maps Mandara's palette and settings onto its build options.

use std::path::{Path, PathBuf};

use mandara_dux::build::{MARKER_TEXT, Options, run};
use mandara_theme::roles::{MaterialRoles, Role};
use mandara_theme::{Color, ContrastLevel, MandaraPalette};

/// The name of the generated theme.
pub const THEME_NAME: &str = "dux-icons";

/// The settings of a generated theme.
#[derive(Clone, Debug, PartialEq)]
pub struct DuxSettings {
    /// A file in Dux's tile templates (`squircle`, `circle`, `rounded`…).
    pub shape: String,
    /// How app artwork is drawn: `color`, `tinted`, `themed`, `monochrome` or
    /// `glass`.
    pub app_style: String,
    /// How folders and file types are drawn: `standard` or `color`.
    pub files_style: String,
    pub gradient: bool,
    pub highlight: bool,
    pub shadow: bool,
    /// `0..=100`: how strong the gradient, highlight and shadow are.
    pub finish_strength: f64,
    pub small_sizes: bool,
    pub symbolic: bool,
    pub folder_colors: bool,
    /// Draws an app with no icon as its initial.
    pub monograms: bool,
    /// The Material contrast level the tile and glyph are generated at.
    pub contrast: ContrastLevel,
}

impl Default for DuxSettings {
    fn default() -> Self {
        Self {
            shape: "squircle".into(),
            app_style: "color".into(),
            files_style: "standard".into(),
            gradient: true,
            highlight: true,
            shadow: true,
            finish_strength: 50.0,
            small_sizes: true,
            symbolic: true,
            folder_colors: false,
            monograms: true,
            contrast: ContrastLevel::Standard,
        }
    }
}

/// The directory the generated theme is written to.
pub fn theme_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|data| data.join("icons").join(THEME_NAME))
}

fn hex(c: Color) -> String {
    format!("#{}", c.to_hex_rgb_bare())
}

/// The tile and glyph colors of `palette`, from the same Material role
/// generator the shell draws with: a container and its guaranteed-readable
/// content color.
fn icon_colors(palette: &MandaraPalette, settings: &DuxSettings) -> (Color, Color) {
    let roles = MaterialRoles::for_palette(palette, settings.contrast);
    (roles.get(Role::PrimaryContainer), roles.get(Role::OnPrimaryContainer))
}

/// The generator options for `palette` written to `out`, reading `env`.
pub fn options_with_env(palette: &MandaraPalette, settings: &DuxSettings, out: &Path, env: Vec<String>) -> Options {
    let (tile, glyph) = icon_colors(palette, settings);
    Options {
        out: out.display().to_string(),
        tile: hex(tile),
        glyph: hex(glyph),
        shape: settings.shape.clone(),
        app_style: settings.app_style.clone(),
        files_style: settings.files_style.clone(),
        gradient: Some(settings.gradient),
        highlight: Some(settings.highlight),
        shadow: Some(settings.shadow),
        finish_strength: Some(settings.finish_strength),
        small_sizes: Some(settings.small_sizes),
        symbolic: Some(settings.symbolic),
        folder_colors: Some(settings.folder_colors),
        initials: Some(settings.monograms),
        auto_cutout: true,
        env,
        ..Default::default()
    }
}

/// [`options_with_env`] reading this process's environment.
pub fn options(palette: &MandaraPalette, settings: &DuxSettings, out: &Path) -> Options {
    let env = std::env::vars().map(|(key, value)| format!("{key}={value}")).collect();
    options_with_env(palette, settings, out, env)
}

/// Generates the theme into `out`, replacing the previous one.
pub fn generate_into(out: &Path, palette: &MandaraPalette, settings: &DuxSettings) -> Result<(), String> {
    generate_with(options(palette, settings, out), out, palette, settings)
}

fn generate_with(opts: Options, out: &Path, palette: &MandaraPalette, settings: &DuxSettings) -> Result<(), String> {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    run(opts, &mut stdout, &mut stderr).map_err(|err| err.to_string())?;
    std::fs::write(out.join(STAMP_FILE), stamp_of(palette, settings)).map_err(|err| err.to_string())
}

/// Generates the theme into [`theme_dir`] and returns its path.
pub fn generate(palette: &MandaraPalette, settings: &DuxSettings) -> Result<PathBuf, String> {
    let out = theme_dir().ok_or_else(|| "no data directory".to_string())?;
    generate_into(&out, palette, settings)?;
    Ok(out)
}

/// Whether `dir` holds a theme this module generated.
pub fn is_generated(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join(mandara_dux::xdg::MARKER)).is_ok_and(|marker| marker == MARKER_TEXT)
}

/// Records what a generated theme was built from, beside it.
const STAMP_FILE: &str = "dux-build.txt";

/// The stamp of a build: the two colours it paints and its settings.
fn stamp_of(palette: &MandaraPalette, settings: &DuxSettings) -> String {
    let (tile, glyph) = icon_colors(palette, settings);
    format!("{}|{}|{settings:?}", hex(tile), hex(glyph))
}

/// Whether `dir` already holds a theme built from `palette` and `settings`.
pub fn is_current(dir: &Path, palette: &MandaraPalette, settings: &DuxSettings) -> bool {
    is_generated(dir) && std::fs::read_to_string(dir.join(STAMP_FILE)).is_ok_and(|stamp| stamp == stamp_of(palette, settings))
}

/// What the theme in `dir` was built from (the palette and settings), `None`
/// when it isn't a theme this generator wrote: a cheap way for another
/// process to notice a rebuild.
pub fn build_stamp(dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join(STAMP_FILE)).ok()
}

/// Generates the theme into `dir` when it is stale, returning whether it
/// wrote.
pub fn ensure_current(dir: &Path, palette: &MandaraPalette, settings: &DuxSettings) -> Result<bool, String> {
    if is_current(dir, palette, settings) {
        return Ok(false);
    }
    generate_into(dir, palette, settings)?;
    std::fs::write(dir.join(STAMP_FILE), stamp_of(palette, settings)).map_err(|err| err.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_env(base: &Path) -> Vec<String> {
        vec![
            format!("HOME={}", base.join("home").display()),
            format!("XDG_DATA_HOME={}", base.join("data").display()),
            format!("XDG_CACHE_HOME={}", base.join("cache").display()),
            format!("XDG_CONFIG_HOME={}", base.join("config").display()),
        ]
    }

    #[test]
    fn options_follow_the_palette() {
        let palette = mandara_theme::engine::default_palette(true);
        let settings = DuxSettings::default();
        let opts = options(&palette, &settings, Path::new("/tmp/dux"));
        let (tile, glyph) = icon_colors(&palette, &settings);
        assert_eq!(opts.tile, hex(tile));
        assert_eq!(opts.glyph, hex(glyph));
        assert_eq!(opts.shape, "squircle");
        assert!(opts.auto_cutout);
        assert_eq!(opts.finish_strength, Some(50.0));
    }

    #[test]
    fn the_tile_and_glyph_stay_readable_at_every_contrast() {
        for dark in [true, false] {
            let palette = mandara_theme::engine::default_palette(dark);
            for contrast in ContrastLevel::ALL {
                let settings = DuxSettings { contrast, ..Default::default() };
                let (tile, glyph) = icon_colors(&palette, &settings);
                let ratio = glyph.contrast_ratio(tile);
                assert!(ratio >= 4.5, "dark={dark} {contrast:?}: glyph on tile is {ratio:.2}");
            }
        }
    }

    #[test]
    fn generates_a_theme() {
        let base = std::env::temp_dir().join(format!("mandara-dux-gen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("home")).unwrap();
        let out = base.join("data/icons/dux-icons");
        let palette = mandara_theme::engine::default_palette(false);
        let settings = DuxSettings { symbolic: true, folder_colors: true, ..Default::default() };
        let opts = options_with_env(&palette, &settings, &out, temp_env(&base));
        generate_with(opts, &out, &palette, &settings).expect("generate");
        assert!(is_generated(&out));
        assert!(out.join("index.theme").is_file());
        assert!(out.join("scalable/places/user-home.svg").is_file());
        assert!(out.join("scalable/mimetypes/text-x-generic.svg").is_file());
        assert!(out.join("scalable/apps").is_dir());
        assert!(is_current(&out, &palette, &settings));
        assert!(!ensure_current(&out, &palette, &settings).unwrap(), "a current theme is not rebuilt");
        let other = mandara_theme::engine::default_palette(true);
        assert!(ensure_current(&out, &other, &settings).unwrap(), "a new palette rebuilds");
        assert!(is_current(&out, &other, &settings));
        let _ = std::fs::remove_dir_all(&base);
    }
}
