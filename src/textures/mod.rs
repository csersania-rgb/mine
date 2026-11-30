mod icon;
pub use icon::window_icon;
use macroquad::prelude::*;

pub fn terrain() -> Texture2D {
    let tex = Texture2D::from_file_with_format(
        include_bytes!("../../assets/textures/terrain.png"),
        Some(ImageFormat::Png),
    );
    tex.set_filter(FilterMode::Nearest);
    tex
}

pub const GRASS_BLADES: usize = 56;
pub fn uv(tile: usize) -> [Vec2; 4] {
    let cell = vec2((tile % 8) as f32, (tile / 8) as f32) * 128.0;
    let lo = (cell + Vec2::splat(0.5)) / 1024.0;
    let hi = (cell + Vec2::splat(127.5)) / 1024.0;
    [lo, vec2(hi.x, lo.y), hi, vec2(lo.x, hi.y)]
}
