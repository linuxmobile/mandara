//! Fixed numbers and shape metrics of the template engine.

use crate::color;

pub const FINISH_STRENGTH: f64 = color::FINISH_STRENGTH;
pub const RING_WIDTH: f64 = color::RING_WIDTH;
pub const HIGHLIGHT_WIDTH: f64 = color::HIGHLIGHT_WIDTH;
pub const HIGHLIGHT_SHADE: f64 = color::HIGHLIGHT_SHADE;
pub const HIGHLIGHT_FADE: f64 = color::HIGHLIGHT_FADE;
pub const HIGHLIGHT_LIGHT_TILE: f64 = color::HIGHLIGHT_LIGHT_TILE;

pub const SHADOW_SCALE: f64 = 0.9;
pub const SHADOW_LIFT: f64 = 2.0;
pub const SHADOW_LAYERS: u32 = 6;
pub const SHADOW_SPREAD: f64 = 0.01;

pub const REACH_MARGIN: f64 = 2.0;
pub const INSET_DEFAULT: f64 = 28.0;

pub const SMALL_FILL: f64 = 0.8;
pub const SMALL_MARGIN: f64 = 1.0;
pub const SMALL_GLYPH_SIZE: f64 = 0.72;

pub const GLASS_SHEEN_BASE: f64 = color::GLASS_SHEEN_BASE;
pub const GLASS_SHEEN_FADE: f64 = color::GLASS_SHEEN_FADE;

pub const GRADIENT_TONES: [f64; 2] = color::GRADIENT_TONES;
pub const HIGHLIGHT_TOP: [f64; 2] = color::HIGHLIGHT_TOP;
pub const HIGHLIGHT_CAP: [f64; 2] = color::HIGHLIGHT_CAP;
pub const SHADOW_DROP: [f64; 2] = [1.5, 3.0];
pub const SHADOW_ALPHA: [f64; 2] = [0.3, 0.55];
pub const REACH_SCALE_RANGE: [f64; 2] = [1.0, 2.0];

/// The largest centred circle radius inside each shipped tile shape.
pub const INSET_RADII: &[(&str, f64)] = &[("circle", 31.0), ("clover", 25.6), ("cookie", 28.8), ("hexagon", 28.3), ("rounded", 32.0), ("square", 32.0), ("squircle", 32.0)];

/// The inset radius of `shape`, [`INSET_DEFAULT`] for an unknown one.
pub fn inset_radius(shape: &str) -> f64 {
    INSET_RADII.iter().find(|(name, _)| *name == shape).map_or(INSET_DEFAULT, |(_, radius)| *radius)
}

/// The folder body paths of the layered color-style folders.
pub const FOLDER_BACK: &str = "M8.5 8H22.6C26 8 27.1 13.5 31 13.5H55.5A4.5 4.5 0 0 1 60 18V49.5A5.5 5.5 0 0 1 54.5 55H9.5A5.5 5.5 0 0 1 4 49.5V12.5A4.5 4.5 0 0 1 8.5 8Z";
pub const FOLDER_FRONT: &str = "M8 21.5H56A4 4 0 0 1 60 25.5V50.5A5.5 5.5 0 0 1 54.5 56H9.5A5.5 5.5 0 0 1 4 50.5V25.5A4 4 0 0 1 8 21.5Z";
pub const FOLDER_OPEN_BACK: &str = "M8.5 8H22.2C25.5 8 26.6 13.2 30.3 13.2H52.5A4.5 4.5 0 0 1 57 17.7V50.5A5.5 5.5 0 0 1 51.5 56H9.5A5.5 5.5 0 0 1 4 50.5V12.5A4.5 4.5 0 0 1 8.5 8Z";
pub const FOLDER_OPEN_FRONT: &str = "M12.2 28.5H57.8C60.5 28.5 62 30.8 61.2 33.4L55.8 51.4C55 54.1 52.5 56 49.7 56H9.5C6.3 56 3.9 53.3 4.5 50.2L8.5 32C9 29.9 10.5 28.5 12.2 28.5Z";

/// Scale and position of an own folder's mark inside the folder front.
pub const FOLDER_MARK_SCALE: f64 = 2.65;
pub const FOLDER_MARK_FROM: [f64; 2] = [12.0, 13.75];
pub const FOLDER_MARK_TO: [f64; 2] = [32.0, 39.0];

/// A stop within a folder or color-icon linear gradient.
#[derive(Clone, Debug)]
pub struct GradientStop {
    pub offset: f64,
    pub role: &'static str,
    pub has_opacity: bool,
    pub opacity: f64,
}

/// A `linearGradient` in userSpaceOnUse coordinates.
#[derive(Clone, Debug)]
pub struct GradientDef {
    pub id: &'static str,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub stops: Vec<GradientStop>,
}

/// The paths, gradients and layer templates of a color-style folder.
#[derive(Clone, Debug)]
pub struct FolderDef {
    pub back: &'static str,
    pub front: &'static str,
    pub gradients: Vec<GradientDef>,
    pub layers: Vec<String>,
}

fn folder_back_layer() -> String {
    "<path d=\"{back}\" fill=\"url(#back)\" stroke=\"{back_rim}\" stroke-width=\"4\" stroke-linejoin=\"round\" mask=\"url(#m-back)\"/>".to_string()
}

fn folder_front_layer() -> String {
    "<path d=\"{front}\" fill=\"url(#front)\" stroke=\"url(#rim)\" stroke-width=\"5.6\" stroke-linejoin=\"round\" mask=\"url(#m-front)\"/>".to_string()
}

fn folder_shine_layer(x0: &str, y: &str, x1: &str) -> String {
    format!("<path d=\"M{x0} {y}H{x1}\" fill=\"none\" stroke=\"{{shine}}\" stroke-width=\"1.3\" stroke-linecap=\"round\" opacity=\"0.58\" mask=\"url(#m-front)\"/>")
}

/// The layered "closed" and "open" folder geometry.
pub fn folder_def(kind: &str) -> Option<FolderDef> {
    let shadow_stops = || {
        vec![
            GradientStop { offset: 0.0, role: "shadow", has_opacity: true, opacity: 0.0 },
            GradientStop { offset: 1.0, role: "shadow", has_opacity: true, opacity: 0.34 },
        ]
    };
    match kind {
        "closed" => Some(FolderDef {
            back: FOLDER_BACK,
            front: FOLDER_FRONT,
            gradients: vec![
                GradientDef { id: "back", x1: 32.0, y1: 8.0, x2: 32.0, y2: 55.0, stops: vec![GradientStop { offset: 0.0, role: "back_top", has_opacity: false, opacity: 0.0 }, GradientStop { offset: 1.0, role: "back_bottom", has_opacity: false, opacity: 0.0 }] },
                GradientDef { id: "paper", x1: 32.0, y1: 16.8, x2: 32.0, y2: 22.5, stops: vec![GradientStop { offset: 0.0, role: "paper_top", has_opacity: false, opacity: 0.0 }, GradientStop { offset: 1.0, role: "paper_bottom", has_opacity: false, opacity: 0.0 }] },
                GradientDef { id: "shadow", x1: 32.0, y1: 19.3, x2: 32.0, y2: 21.8, stops: shadow_stops() },
                GradientDef { id: "front", x1: 10.0, y1: 21.5, x2: 54.0, y2: 56.0, stops: vec![GradientStop { offset: 0.0, role: "front_top", has_opacity: false, opacity: 0.0 }, GradientStop { offset: 1.0, role: "front_bottom", has_opacity: false, opacity: 0.0 }] },
                GradientDef {
                    id: "rim",
                    x1: 32.0,
                    y1: 21.5,
                    x2: 32.0,
                    y2: 56.0,
                    stops: vec![
                        GradientStop { offset: 0.0, role: "rim_top", has_opacity: false, opacity: 0.0 },
                        GradientStop { offset: 0.18, role: "rim_mid", has_opacity: false, opacity: 0.0 },
                        GradientStop { offset: 1.0, role: "rim_bottom", has_opacity: false, opacity: 0.0 },
                    ],
                },
            ],
            layers: vec![
                folder_back_layer(),
                "<path d=\"M11 16.8H53A2.5 2.5 0 0 1 55.5 19.3V30H8.5V19.3A2.5 2.5 0 0 1 11 16.8Z\" fill=\"url(#paper)\"/>".to_string(),
                "<rect x=\"8.5\" y=\"19.3\" width=\"47\" height=\"2.6\" fill=\"url(#shadow)\"/>".to_string(),
                folder_front_layer(),
                folder_shine_layer("9.5", "22.6", "54.5"),
            ],
        }),
        "open" => Some(FolderDef {
            back: FOLDER_OPEN_BACK,
            front: FOLDER_OPEN_FRONT,
            gradients: vec![
                GradientDef { id: "back", x1: 30.0, y1: 8.0, x2: 30.0, y2: 56.0, stops: vec![GradientStop { offset: 0.0, role: "back_top", has_opacity: false, opacity: 0.0 }, GradientStop { offset: 1.0, role: "back_bottom", has_opacity: false, opacity: 0.0 }] },
                GradientDef { id: "cavity", x1: 30.0, y1: 15.8, x2: 30.0, y2: 52.0, stops: vec![GradientStop { offset: 0.0, role: "cavity_top", has_opacity: false, opacity: 0.0 }, GradientStop { offset: 1.0, role: "cavity_bottom", has_opacity: false, opacity: 0.0 }] },
                GradientDef { id: "paper2", x1: 30.0, y1: 16.2, x2: 30.0, y2: 33.0, stops: vec![GradientStop { offset: 0.0, role: "paper2_top", has_opacity: false, opacity: 0.0 }, GradientStop { offset: 1.0, role: "paper2_bottom", has_opacity: false, opacity: 0.0 }] },
                GradientDef { id: "paper", x1: 32.0, y1: 20.4, x2: 32.0, y2: 34.0, stops: vec![GradientStop { offset: 0.0, role: "paper_top", has_opacity: false, opacity: 0.0 }, GradientStop { offset: 1.0, role: "paper_bottom", has_opacity: false, opacity: 0.0 }] },
                GradientDef { id: "shadow", x1: 32.0, y1: 25.5, x2: 32.0, y2: 29.0, stops: shadow_stops() },
                GradientDef { id: "front", x1: 14.0, y1: 28.5, x2: 54.0, y2: 56.0, stops: vec![GradientStop { offset: 0.0, role: "front_top", has_opacity: false, opacity: 0.0 }, GradientStop { offset: 1.0, role: "front_bottom", has_opacity: false, opacity: 0.0 }] },
                GradientDef {
                    id: "rim",
                    x1: 32.0,
                    y1: 28.5,
                    x2: 32.0,
                    y2: 56.0,
                    stops: vec![
                        GradientStop { offset: 0.0, role: "rim_top", has_opacity: false, opacity: 0.0 },
                        GradientStop { offset: 0.22, role: "rim_mid", has_opacity: false, opacity: 0.0 },
                        GradientStop { offset: 1.0, role: "rim_bottom", has_opacity: false, opacity: 0.0 },
                    ],
                },
            ],
            layers: vec![
                folder_back_layer(),
                "<path d=\"M10 15.8H51A3 3 0 0 1 54 18.8V52H7V18.8A3 3 0 0 1 10 15.8Z\" fill=\"url(#cavity)\"/>".to_string(),
                "<path d=\"M12 16.2H47.5A2.5 2.5 0 0 1 50 18.7V35H9.5V18.7A2.5 2.5 0 0 1 12 16.2Z\" fill=\"url(#paper2)\"/>".to_string(),
                "<path d=\"M14.5 20.4H50.5A2.5 2.5 0 0 1 53 22.9V38H12V22.9A2.5 2.5 0 0 1 14.5 20.4Z\" fill=\"url(#paper)\"/>".to_string(),
                "<rect x=\"12\" y=\"25.5\" width=\"41\" height=\"3.8\" fill=\"url(#shadow)\"/>".to_string(),
                folder_front_layer(),
                folder_shine_layer("12.8", "29.6", "57.4"),
            ],
        }),
        _ => None,
    }
}

/// How a leading element of a color-style icon is painted.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ElementRole {
    Body,
    Back,
    Fold,
    Solid,
    Drop,
}

/// Controls color-style rendering for matching own icons.
#[derive(Clone, Debug, Default)]
pub struct ColorRule {
    pub folder: &'static str,
    pub split: bool,
    pub frame: Vec<ElementRole>,
    pub box_: Option<[f64; 4]>,
}

fn rule(folder: &'static str, split: bool, frame: &[ElementRole], box_: Option<[f64; 4]>) -> ColorRule {
    ColorRule { folder, split, frame: frame.to_vec(), box_ }
}

/// Color-style rules in priority order (the first matching glob wins).
pub fn color_rules() -> Vec<(&'static [&'static str], ColorRule)> {
    use ElementRole::{Back, Body, Drop, Fold, Solid};
    vec![
        (&["status/folder-open"], rule("open", false, &[], None)),
        (&["places/folder", "places/folder-*", "places/user-home", "places/user-desktop"], rule("closed", false, &[], None)),
        (&["places/user-trash"], rule("", true, &[Solid, Solid, Body, Drop], Some([4.0, 3.0, 20.0, 21.0]))),
        (&["status/user-trash-full"], rule("", true, &[Solid, Solid, Body], Some([4.0, 3.0, 20.0, 21.0]))),
        (&["places/network-workgroup"], rule("", true, &[Body, Body, Body, Solid, Solid], Some([3.0, 3.0, 21.0, 21.0]))),
        (&["places/start-here"], rule("", false, &[Solid], Some([3.0, 3.0, 21.0, 21.0]))),
        (&["places/user-bookmarks"], rule("", false, &[Back, Body], Some([3.0, 3.0, 21.0, 21.25]))),
        (&["mimetypes/*"], rule("", false, &[Body, Fold], Some([4.5, 2.0, 19.5, 22.0]))),
        (&["*"], rule("", false, &[Body], Some([3.0, 3.0, 21.0, 21.0]))),
    ]
}
