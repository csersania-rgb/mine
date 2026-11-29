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

pub fn uv(tile: usize) -> [Vec2; 4] {
    let l = (tile as f32 * 16.0 + 0.15) / 160.0;
    let r = (tile as f32 * 16.0 + 15.85) / 160.0;
    [vec2(l, 0.01), vec2(r, 0.01), vec2(r, 0.99), vec2(l, 0.99)]
}
