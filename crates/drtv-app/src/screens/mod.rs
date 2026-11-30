//! The five screens. Each is an `impl DrtvApp` block: they share the app's state, and a screen that
//! needed its own struct would need a place to put it that is not the app anyway.

mod account;
pub(crate) mod detail;
mod home;
mod player;
mod search;

/// The width a portrait tile takes at this window size: six across at 1440, never wider than a
/// poster's native 2:3 crop, never so narrow that a Danish title wraps into three lines.
pub fn tile_width(available: f32) -> f32 {
    const GAP: f32 = 12.0;
    let columns = if available < 900.0 { 4.0 } else { 6.0 };
    let width = (available - GAP * (columns - 1.0)) / columns;
    width.clamp(132.0, 226.0)
}

/// The pixels a portrait tile draws, doubled for a retina screen. A tile asks for its own art as it
/// paints, so this is the size, not a manifest of what to download.
pub fn poster_pixels(tile: f32) -> (u32, u32) {
    ((tile * 2.0) as u32, (tile * 3.0) as u32)
}

/// The hero band's art. One image, drawn across the page and cropped, so it is asked for once at the
/// size the widest window draws it at — DR's own 1920×1080 tile. Asking for less was invisible on a
/// 1× display and soft on a 2× one, which is what a stretched still looks like.
pub fn hero_pixels() -> (u32, u32) {
    (1920, 1080)
}

/// The same, for a 16:9 still: an episode row or a season tile.
pub fn wide_pixels(width: f32) -> (u32, u32) {
    ((width * 2.0) as u32, (width * 2.0 / 16.0 * 9.0) as u32)
}
