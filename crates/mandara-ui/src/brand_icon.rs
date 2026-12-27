//! Mandara's app mark, decoded once for Studio's About page.

use std::sync::Arc;

use gpui::{Image, ImageFormat};

const BRAND_ICON: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/brand/mandara-256.png"));

thread_local! {
    static BRAND: Arc<Image> = Arc::new(Image::from_bytes(ImageFormat::Png, BRAND_ICON.to_vec()));
}

/// The Mandara app icon, decoded once and shared.
pub fn brand_icon() -> Arc<Image> {
    BRAND.with(Arc::clone)
}

/// Releases the brand icon's decode and texture (its 256 px source stays).
pub fn release_brand(cx: &mut gpui::App) {
    gpui::ImageSource::Image(brand_icon()).evict(cx);
}
