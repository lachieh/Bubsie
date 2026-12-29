//! The design values Android's widgets draw with, from the files the app uses.
use serde_json::json;

use super::{kit::ICON_PATHS, palette::Palette, summary::RADII};

pub(crate) fn tokens() -> String {
    let shapes: Vec<_> = RADII.iter().map(|radii| radii.map(|r| r / 100.)).collect();
    json!({
        "light": Palette::for_theme(false).argb(),
        "dark": Palette::for_theme(true).argb(),
        "shapes": shapes,
        "icons": *ICON_PATHS,
    })
    .to_string()
}
