//! Dux Icons, ported to Rust: an icon theme generated from Mandara's
//! Material colors.
//!
//! Dux Icons frames each app's artwork on a Material tile, draws folders and
//! file types itself, and paints all of it from the current palette, so the
//! icons follow the wallpaper and theme like the rest of the shell. The
//! output is a standard freedesktop icon theme of scalable SVGs that GTK,
//! Qt and KDE apps can use too.
//!
//! The crate is pure: no GUI types, no shell. [`color`] holds the colour
//! math, [`svg`] the SVG reading and composition, [`ink`] the tile and glyph
//! drawing, [`template`] the theme's own SVG templates, [`raster`] the image
//! decoders, [`xdg`] the desktop entry and icon lookups, and [`build`] ties
//! them together into a theme on disk.
//!
//! Ported from [Dux Icons](https://github.com/duxlabs-dev/dux-icons) (MIT);
//! see `NOTICE` in this crate's root.

pub mod assets;
pub mod build;
pub mod color;
pub mod error;
pub mod ink;
pub mod raster;
pub mod svg;
pub mod template;
pub mod xdg;

pub use error::{DuxError, Result};
