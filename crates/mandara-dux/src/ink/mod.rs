//! Ink measurement, plate detection and optical placement on the 64 × 64
//! canvas.
//!
//! [`ink`] measures vendor art, [`plate`] detects the backing plate under it,
//! [`fit`] places art inside a tile shape, [`cutout`] cuts a logo down to its
//! mark, and [`legible`] judges how a glyph reads at dock size.

pub mod constants;
pub mod cutout;
pub mod fit;
// The Go package is `ink` with its main file `ink.go`, so the inner module
// repeats the name.
#[allow(clippy::module_inception)]
pub mod ink;
pub mod legible;
pub mod plate;

pub use constants::*;
pub use cutout::*;
pub use fit::*;
pub use ink::*;
pub use legible::*;
pub use plate::*;
