//! Embedded raster assets generated from the design file by `tools/make_icons.py`.
//! Raw RGBA keeps runtime dependencies at zero (no PNG decoder needed).

use eframe::egui;

/// 256x256 RGBA raw pixels of the app logo (row-major, top-down).
pub const LOGO_256_RGBA: &[u8] = include_bytes!("../assets/icon_256.rgba");
pub const LOGO_SIDE: usize = 256;

/// Window / taskbar icon handed to `ViewportBuilder::with_icon`.
pub fn icon_data() -> egui::IconData {
    egui::IconData { rgba: LOGO_256_RGBA.to_vec(), width: LOGO_SIDE as u32, height: LOGO_SIDE as u32 }
}

/// Texture source for showing the logo inside the UI (empty state, settings, installer).
pub fn color_image() -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([LOGO_SIDE, LOGO_SIDE], LOGO_256_RGBA)
}
