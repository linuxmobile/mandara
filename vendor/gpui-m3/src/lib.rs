//! Material 3 Expressive components for GPUI.
//!
//! ```ignore
//! Application::new().with_assets(gpui_m3::Assets).run(|cx| {
//!     gpui_m3::init(cx);
//!     // ...
//! });
//! ```

mod assets;
mod cache;
pub mod components;
pub mod interaction;
pub mod motion;
pub mod shapes;
pub mod syntax;
pub mod theme;
pub mod wave;

use gpui::App;

pub use assets::{Assets, ICON_PREFIX};
pub use components::*;
pub use motion::{MotionSettings, Spring};
pub use shapes::{Morph, ShapeName, Tone};
pub use syntax::{SyntaxHighlighter, SyntaxLines, SyntaxPalette, TokenKind};
pub use theme::{Elevation, Scheme, SchemeVariant, Theme, corner};

/// Registers the base (light) theme, the motion settings and the text-input
/// key bindings. The host app provides the typeface: Mandara draws these
/// components with Google Sans Flex.
pub fn init(cx: &mut App) {
    if !cx.has_global::<Theme>() {
        cx.set_global(Theme::new(false, None));
    }
    components::bind_text_field_keys(cx);
    components::bind_text_area_keys(cx);
    components::bind_code_editor_keys(cx);
    components::bind_image_cropper_keys(cx);
    components::bind_command_palette_keys(cx);
    // After the text inputs, so open suggestion lists take the arrows, Enter, Tab and Escape.
    components::bind_suggestion_keys(cx);
    if !cx.has_global::<MotionSettings>() {
        cx.set_global(MotionSettings::default());
    }
}
