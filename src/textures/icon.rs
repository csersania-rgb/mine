use macroquad::miniquad::conf::Icon;

pub fn window_icon() -> Icon {
    let mut icon = Icon {
        small: [0; 16 * 16 * 4],
        medium: [0; 32 * 32 * 4],
        big: [0; 64 * 64 * 4],
    };
    for (size, pixels) in [
        (16, &mut icon.small[..]),
        (32, &mut icon.medium[..]),
        (64, &mut icon.big[..]),
    ] {
        let (pixels, _) = pixels.as_chunks_mut::<4>();
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let x = ((i % size) as f32 + 0.5) / size as f32 - 0.5;
            let y = ((i / size) as f32 + 0.5) / size as f32;
            let edge = x.abs() * 0.5;
            if x.abs() > 0.45 || y < 0.04 + edge || y > 0.96 - edge {
                continue;
            }
            let color = if y < 0.49 - edge {
                [158, 177, 86, 255]
            } else if y < 0.58 - edge && x < 0.0 {
                [119, 151, 73, 255]
            } else if y < 0.58 - edge {
                [90, 120, 61, 255]
            } else if x < 0.0 {
                [142, 104, 70, 255]
            } else {
                [99, 76, 54, 255]
            };
            pixel.copy_from_slice(&color);
        }
    }
    icon
}
