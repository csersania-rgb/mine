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

pub fn menu_background() -> Texture2D {
    Texture2D::from_file_with_format(
        include_bytes!("../../assets/textures/menu-panorama.png"),
        Some(ImageFormat::Png),
    )
}

pub const GRASS_BLADES: usize = 56;
pub fn uv(tile: usize) -> [Vec2; 4] {
    let cell = vec2((tile % 8) as f32, (tile / 8) as f32) * 128.0;
    let lo = (cell + Vec2::splat(0.5)) / 1024.0;
    let hi = (cell + Vec2::splat(127.5)) / 1024.0;
    [lo, vec2(hi.x, lo.y), hi, vec2(lo.x, hi.y)]
}

pub fn climate_tint(tile: usize, humidity: f32) -> Vec3 {
    if matches!(tile, 0 | 1 | 7 | 9 | 12 | 14 | 55 | 58 | 59) {
        vec3(
            1.04 - humidity * 0.13,
            0.95 + humidity * 0.08,
            0.84 + humidity * 0.23,
        )
    } else {
        Vec3::ONE
    }
}

pub fn average_albedo() -> &'static [[u8; 3]; 63] {
    static COLORS: std::sync::OnceLock<[[u8; 3]; 63]> = std::sync::OnceLock::new();
    COLORS.get_or_init(|| {
        let atlas = Image::from_file_with_format(
            include_bytes!("../../assets/textures/terrain.png"),
            Some(ImageFormat::Png),
        )
        .expect("terrain atlas");
        std::array::from_fn(|i| {
            let mut sum = [0u32; 3];
            for dy in 0..16 {
                for dx in 0..16 {
                    let x = 896 + (i % 8) * 16 + dx;
                    let y = 896 + (i / 8) * 16 + dy;
                    for (j, channel) in sum.iter_mut().enumerate() {
                        *channel += atlas.bytes[(y * 1024 + x) * 4 + j] as u32;
                    }
                }
            }
            sum.map(|c| (c / 256) as u8)
        })
    })
}
