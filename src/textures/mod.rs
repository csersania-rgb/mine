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
    let l = (tile as f32 * 16.0 + 0.15) / (13.0 * 16.0);
    let r = (tile as f32 * 16.0 + 15.85) / (13.0 * 16.0);
    let top = 0.15 / 17.0;
    let bottom = 15.85 / 17.0;
    [vec2(l, top), vec2(r, top), vec2(r, bottom), vec2(l, bottom)]
}
