use std::collections::HashMap;
use std::sync::OnceLock;

use gpui::{
    App, ElementId, Hsla, IntoElement, ParentElement, Pixels, Radians, RenderOnce, SharedString, Styled, Transformation, Window, div, px, svg,
};

use crate::motion::{Spring, entrance, key};

/// The icon face Mandara registers: Material Symbols Rounded, the variable
/// font of google/material-design-icons.
const MATERIAL_SYMBOLS: &str = "Material Symbols Rounded";

/// The font's own name → codepoint table, shipped next to its glyphs.
const MATERIAL_CODEPOINTS: &str = include_str!("../../assets/icons/material-symbols.codepoints");

fn material_map() -> &'static HashMap<&'static str, char> {
    static MAP: OnceLock<HashMap<&'static str, char>> = OnceLock::new();
    MAP.get_or_init(|| {
        MATERIAL_CODEPOINTS
            .lines()
            .filter_map(|line| {
                let (name, code) = line.trim().split_once(' ')?;
                Some((name, char::from_u32(u32::from_str_radix(code.trim(), 16).ok()?)?))
            })
            .collect()
    })
}

/// The Material Symbols name for a library icon with no symbol of its own
/// name: the closest one by meaning.
fn material_alias(name: &str) -> Option<&'static str> {
    Some(match name {
        "alert" => "warning",
        "at" => "alternate_email",
        "blocks" => "widgets",
        "brain" => "psychology",
        "branch" => "account_tree",
        "clip" => "attach_file",
        "command" => "keyboard_command_key",
        "copy" => "content_copy",
        "cpu" => "memory",
        "diff" => "difference",
        "export" => "upload",
        "file" => "description",
        "gauge" => "speed",
        "gear" => "settings",
        "hook" => "webhook",
        "import" => "download",
        "moon" => "dark_mode",
        "pen" => "edit",
        "plug" => "power",
        "plus" => "add",
        "slash" => "block",
        "spark" => "auto_awesome",
        "star-fill" => "star",
        "sun" => "light_mode",
        "trash" => "delete",
        "up" => "arrow_upward",
        "x" => "close",
        _ => return None,
    })
}

/// The glyph of a library icon in Material Symbols.
fn material_glyph(name: &str) -> Option<char> {
    let map = material_map();
    match material_alias(name) {
        Some(alias) => map.get(alias).copied(),
        None => map.get(name.replace('-', "_").as_str()).copied(),
    }
}

/// Icon from the library: a Material Symbols glyph (`m3/icons/<name>.svg`
/// only where the icon animates, see [`RenderOnce`] below). A name ending in
/// `.svg` is taken as a full asset path, for the app's own icons.
#[derive(IntoElement)]
pub struct Icon {
    name: SharedString,
    size: Pixels,
    color: Option<Hsla>,
    rotation: f32,
    scale: f32,
    pop: Option<ElementId>,
}

impl Icon {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            size: px(18.),
            color: None,
            rotation: 0.,
            scale: 1.,
            pop: None,
        }
    }

    /// "Pops" in when it first appears: grows from 20 % while turning from -60° and fading in,
    /// with the fast spatial spring (a copy check, an unread dot). `id`
    /// must be unique within the view; give the icon a new id to pop it again.
    pub fn pop(mut self, id: impl Into<ElementId>) -> Self {
        self.pop = Some(id.into());
        self
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Visual scale (does not change the space it takes up).
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// Rotation in radians.
    pub fn rotate(mut self, radians: f32) -> Self {
        self.rotation = radians;
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (mut rotation, mut scale, mut opacity) = (self.rotation, self.scale, 1.);
        if let Some(id) = &self.pop {
            let p = entrance(key(id, "pop"), Spring::spatial_fast(), 0., window, cx);
            rotation += -std::f32::consts::FRAC_PI_3 * (1. - p);
            scale *= 0.2 + 0.8 * p;
            opacity = p.clamp(0., 1.);
        }
        // GPUI 0.2 transforms SVG sprites only: a turned or scaled icon keeps
        // its SVG, and a still one is drawn from the icon font.
        let animated = rotation != 0. || scale != 1.;
        if !animated && !self.name.ends_with(".svg") {
            if let Some(glyph) = material_glyph(&self.name) {
                let mut el = div()
                    .flex_none()
                    .size(self.size)
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(MATERIAL_SYMBOLS)
                    .text_size(self.size)
                    .line_height(self.size)
                    .child(glyph.to_string());
                if let Some(color) = self.color {
                    el = el.text_color(crate::theme::alpha(color, opacity));
                } else if opacity < 1. {
                    el = el.opacity(opacity);
                }
                return el.into_any_element();
            }
        }
        let path: SharedString = if self.name.ends_with(".svg") {
            self.name.clone()
        } else {
            format!("{}{}.svg", crate::assets::ICON_PREFIX, self.name).into()
        };
        let mut el = svg().path(path).size(self.size).flex_none();
        if let Some(color) = self.color {
            el = el.text_color(crate::theme::alpha(color, opacity));
        } else if opacity < 1. {
            el = el.opacity(opacity);
        }
        if animated {
            el = el.with_transformation(
                Transformation::rotate(Radians(rotation)).with_scaling(gpui::size(scale, scale)),
            );
        }
        el.into_any_element()
    }
}
