//! The colour engine's fixed numbers and its named tables (folder colours,
//! file categories, tone roles).

/// Tile edge: the theme draws on a 64 × 64 canvas.
pub const CANVAS: f64 = 64.0;
pub const SCALE_MAX: u32 = 512;
pub const SCALE_MIN: u32 = 16;
pub const SCALE_SIZE: u32 = 64;

pub const BARE: &str = "bare";
pub const BARE_TEMPLATE: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 64 64\">@content</svg>\n";
pub const SCALABLE: &str = "scalable";
pub const SYMBOLIC: &str = "symbolic";
/// Draws app icons without a tile; fitting still follows the recipe's shape.
pub const NO_SHAPE: &str = "none";

pub const SVG_NS: &str = "http://www.w3.org/2000/svg";
pub const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
pub const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

// Element ids the generated SVG reuses.
pub const ID_PREFIX: &str = "c-";
pub const SCOPE_ID: &str = "dx-content";
pub const CLIP_ID: &str = "dx-clip";
pub const MONO_ID: &str = "dx-mono";
pub const OUR_APPS: &str = "dev.duxlabs.";
pub const FILL_ID: &str = "dx-fill";
pub const SHAPE_ID: &str = "dx-shape";
pub const GLYPH_ID: &str = "dx-glyph";
pub const CUT_ID: &str = "dx-cut";
pub const HIGHLIGHT_ID: &str = "dx-shine";
pub const SHADOW_ID: &str = "dx-drop";
pub const BLEED_ID: &str = "dx-bleed";
pub const GLASS_SHEEN_ID: &str = "dx-sheen";
pub const GLASS_SPECULAR_ID: &str = "dx-specular";

pub const FINISH_STRENGTH: f64 = 50.0;
pub const OWN_LIGHT_TILE: f64 = 55.0;
pub const OWN_DEEP_CHROMA: f64 = 1.4;
pub const OWN_EDGE_GAP: f64 = 32.0;
pub const OWN_EDGE_FLOOR: f64 = 12.0;
pub const OWN_THEME_LIGHT_TILE: f64 = 53.0;
pub const OWN_BARE_FRONT: f64 = 60.0;
pub const RING_WIDTH: f64 = 3.0;
pub const HIGHLIGHT_WIDTH: f64 = 1.5;
pub const HIGHLIGHT_SHADE: f64 = 0.09;
pub const HIGHLIGHT_FADE: f64 = 0.55;
pub const HIGHLIGHT_LIGHT_TILE: f64 = 65.0;

pub const GLASS_CONTRAST: f64 = 3.1;
pub const GLASS_SHEEN_BASE: f64 = 0.28;
pub const GLASS_SHEEN_CAP: f64 = 0.4;
pub const GLASS_SHEEN_FADE: f64 = 0.6;
pub const GLASS_SPECULAR_BASE: f64 = 0.16;
pub const GLASS_SPECULAR_CAP: f64 = 0.28;
pub const GLASS_SPECULAR_FADE: f64 = 0.12;
pub const GLASS_BACK_GAP: f64 = 30.0;

/// A luma glyph guess is declined when both sides of its cut hold colors
/// this chromatic and this far apart in hue.
pub const TINT_HUE_CHROMA: f64 = 25.0;
pub const TINT_HUE_SPREAD: f64 = 60.0;

pub const GLYPH_SIZE: f64 = 0.58;
pub const BARE_GLYPH_SIZE: f64 = 0.84;
pub const MONOGRAM_SIZE: f64 = 0.4;
pub const MONOGRAM_CAP: f64 = 0.72;
pub const GLYPH_GUESS: f64 = 0.85;
pub const CUTOUT_MARGIN: f64 = 0.06;
pub const PLATE_COVER: f64 = 0.85;
pub const TONE_SPREAD: f64 = 0.12;
pub const TINT_RAMP_MIN: f64 = 30.0;
pub const TINT_CONTRAST: f64 = 3.0;
pub const TINT_BODY: f64 = 0.75;
pub const TINT_SAMPLE: u32 = 64;
pub const COLOR_FILL: f64 = 0.9;
pub const COLOR_RIM: f64 = RING_WIDTH;
pub const COLOR_THEME_CHROMA: f64 = 40.0;
pub const COLOR_HUELESS: f64 = 4.0;
pub const HARMONIZE_MAX: f64 = 15.0;

pub const SMALL_SIZES: [u32; 3] = [16, 22, 24];
pub const GRADIENT_TONES: [f64; 2] = [8.0, 10.0];
pub const OWN_TONE_RANGE: [f64; 2] = [4.0, 98.0];
pub const OWN_DEEP_TONES: [f64; 2] = [40.0, 100.0];
pub const OWN_TILES: [&str; 3] = ["auto", "deep", "theme"];
pub const OWN_BODY_TONES: [f64; 2] = [98.5, 90.0];
pub const OWN_BODY_CHROMA: [f64; 4] = [0.14, 6.0, 0.42, 20.0];
pub const OWN_THEME_CHROMA: [f64; 3] = [38.0, 46.0, 34.0];
pub const HIGHLIGHT_TOP: [f64; 2] = [0.2, 0.1];
pub const HIGHLIGHT_CAP: [f64; 2] = [0.6, 0.3];
pub const APP_STYLES: [&str; 5] = ["color", "tinted", "themed", "monochrome", "glass"];
pub const GLYPH_STYLES: [&str; 3] = ["themed", "monochrome", "glass"];
pub const FILES_STYLES: [&str; 2] = ["standard", "color"];
pub const COLOR_CONTEXTS: [&str; 3] = ["places", "mimetypes", "status"];
pub const GLASS_OPACITY: [f64; 2] = [0.3, 0.9];
pub const GLASS_FLOORS: [f64; 3] = [0.12, 0.3, 0.8];
pub const GLASS_RIM: [f64; 2] = [0.68, 0.18];
pub const GLASS_RIM_CAP: [f64; 2] = [0.9, 0.4];
pub const GLASS_TONES: [f64; 2] = [18.0, 90.0];
pub const GLASS_CHROMA: [f64; 2] = [28.0, 8.0];
pub const SOLID_ALPHA: [f64; 5] = [0.0, 0.0, 0.0, 1.0, 0.0];
pub const TINT_LEVELS: [f64; 2] = [0.02, 0.98];
pub const FOLDER_COLOR_CHROMA: [f64; 2] = [40.0, 14.0];
pub const FOLDER_COLOR_RANGE: [f64; 2] = [6.0, 99.0];

/// Maps each color-style role to its CIELAB (L*, C*) at category chroma 1.
pub const COLOR_TONES: &[(&str, [f64; 2])] = &[
    ("top", [95.5, 8.0]),
    ("bottom", [80.0, 36.0]),
    ("back", [70.0, 46.0]),
    ("fold", [72.0, 40.0]),
    ("rim", [59.0, 64.0]),
    ("mark", [41.5, 63.0]),
];

/// Maps each color-style folder role to its CIELAB (L*, C*) at category
/// chroma 1.
pub const FOLDER_TONES: &[(&str, [f64; 2])] = &[
    ("back_top", [55.0, 50.0]),
    ("back_bottom", [41.0, 54.0]),
    ("back_rim", [43.0, 56.0]),
    ("paper_top", [99.0, 2.0]),
    ("paper_bottom", [92.0, 7.5]),
    ("paper2_top", [93.5, 7.0]),
    ("paper2_bottom", [85.0, 14.0]),
    ("shadow", [38.0, 48.0]),
    ("cavity_top", [32.0, 48.0]),
    ("cavity_bottom", [43.0, 52.0]),
    ("front_top", [90.0, 15.0]),
    ("front_bottom", [74.0, 44.0]),
    ("rim_top", [72.0, 38.0]),
    ("rim_mid", [55.0, 56.0]),
    ("rim_bottom", [45.0, 58.0]),
    ("shine", [98.5, 3.5]),
    ("mark", [35.5, 56.0]),
];

/// A folder-`<color>` variant's CIELAB hue, chroma scale, color-style L*
/// shift, and optional standard-style (tile, glyph) L* overrides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FolderSpec {
    pub hue: f64,
    pub chroma_scale: f64,
    pub lightness_shift: f64,
    pub standard_tones: Option<[f64; 2]>,
}

/// The supported `folder-<color>` variants.
pub const FOLDER_COLORS: &[(&str, FolderSpec)] = &[
    ("red", FolderSpec { hue: 30.0, chroma_scale: 1.0, lightness_shift: 0.0, standard_tones: None }),
    ("orange", FolderSpec { hue: 58.0, chroma_scale: 1.0, lightness_shift: 4.0, standard_tones: None }),
    ("yellow", FolderSpec { hue: 90.0, chroma_scale: 1.0, lightness_shift: 16.0, standard_tones: Some([84.0, 28.0]) }),
    ("green", FolderSpec { hue: 140.0, chroma_scale: 0.9, lightness_shift: 0.0, standard_tones: None }),
    ("cyan", FolderSpec { hue: 205.0, chroma_scale: 0.85, lightness_shift: 4.0, standard_tones: None }),
    ("blue", FolderSpec { hue: 268.0, chroma_scale: 1.0, lightness_shift: 0.0, standard_tones: None }),
    ("violet", FolderSpec { hue: 305.0, chroma_scale: 1.0, lightness_shift: 0.0, standard_tones: None }),
    ("magenta", FolderSpec { hue: 335.0, chroma_scale: 1.0, lightness_shift: 0.0, standard_tones: None }),
    ("pink", FolderSpec { hue: 355.0, chroma_scale: 0.6, lightness_shift: 12.0, standard_tones: None }),
    ("brown", FolderSpec { hue: 62.0, chroma_scale: 0.5, lightness_shift: -12.0, standard_tones: Some([42.0, 90.0]) }),
    ("grey", FolderSpec { hue: 0.0, chroma_scale: 0.0, lightness_shift: 0.0, standard_tones: None }),
    ("black", FolderSpec { hue: 0.0, chroma_scale: 0.0, lightness_shift: -30.0, standard_tones: Some([24.0, 88.0]) }),
    ("white", FolderSpec { hue: 0.0, chroma_scale: 0.0, lightness_shift: 22.0, standard_tones: Some([95.0, 38.0]) }),
];

/// Alternative folder colour names and the canonical key they mean.
pub const FOLDER_COLOR_ALIASES: &[(&str, &str)] = &[("purple", "violet")];

/// A color-style file category's hue, relative chroma, and icon names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FileCategorySpec {
    pub has_hue: bool,
    pub hue: f64,
    pub chroma: f64,
    pub icons: &'static [&'static str],
}

/// File categories for the color files style.
pub const FILE_CATEGORIES: &[(&str, FileCategorySpec)] = &[
    ("text", FileCategorySpec { has_hue: false, hue: 0.0, chroma: 0.12, icons: &["text-x-generic"] }),
    ("pdf", FileCategorySpec { has_hue: true, hue: 32.0, chroma: 1.0, icons: &["application-pdf"] }),
    ("presentation", FileCategorySpec { has_hue: true, hue: 58.0, chroma: 1.0, icons: &["x-office-presentation"] }),
    ("audio", FileCategorySpec { has_hue: true, hue: 84.0, chroma: 1.0, icons: &["audio-x-generic"] }),
    ("font", FileCategorySpec { has_hue: true, hue: 85.0, chroma: 0.3, icons: &["font-x-generic"] }),
    ("archive", FileCategorySpec { has_hue: true, hue: 110.0, chroma: 1.0, icons: &["package-x-generic"] }),
    ("spreadsheet", FileCategorySpec { has_hue: true, hue: 140.0, chroma: 1.0, icons: &["x-office-spreadsheet"] }),
    ("script", FileCategorySpec { has_hue: true, hue: 168.0, chroma: 0.9, icons: &["text-x-script"] }),
    ("image", FileCategorySpec { has_hue: true, hue: 196.0, chroma: 1.0, icons: &["image-x-generic"] }),
    ("optical", FileCategorySpec { has_hue: true, hue: 226.0, chroma: 0.85, icons: &["media-optical"] }),
    ("html", FileCategorySpec { has_hue: true, hue: 250.0, chroma: 1.0, icons: &["text-html"] }),
    ("executable", FileCategorySpec { has_hue: true, hue: 250.0, chroma: 0.32, icons: &["application-x-executable"] }),
    ("document", FileCategorySpec { has_hue: true, hue: 278.0, chroma: 1.0, icons: &["x-office-document"] }),
    ("video", FileCategorySpec { has_hue: true, hue: 310.0, chroma: 1.0, icons: &["video-x-generic"] }),
];

/// The spec of folder colour `name`, following [`FOLDER_COLOR_ALIASES`].
pub fn folder_color(name: &str) -> Option<&'static FolderSpec> {
    let name = FOLDER_COLOR_ALIASES.iter().find(|(alias, _)| *alias == name).map_or(name, |(_, key)| *key);
    FOLDER_COLORS.iter().find(|(key, _)| *key == name).map(|(_, spec)| spec)
}

/// The spec of file category `key`.
pub fn file_category_spec(key: &str) -> Option<&'static FileCategorySpec> {
    FILE_CATEGORIES.iter().find(|(name, _)| *name == key).map(|(_, spec)| spec)
}
