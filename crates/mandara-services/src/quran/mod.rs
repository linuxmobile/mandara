//! The recitation engine, plain Rust with no UI: [`player`] recites per-ayah
//! audio through the sound server, [`audio`] addresses, caches and prepares
//! the supported recitation sources, [`reciters`] lists them, and [`text`]
//! and [`store`] hold the Qur'anic text and its files. The adhan plays
//! through the same player.

mod fold;
pub mod player;
pub mod reciters;
pub mod audio;
pub mod store;
pub mod text;
