use crate::{blocks::Block, textures};
use macroquad::prelude::*;

pub const INK: Color = color_u8!(25, 34, 32, 255);
pub const PANEL: Color = color_u8!(31, 42, 39, 249);
pub const TILE: Color = color_u8!(53, 66, 58, 255);
pub const CREAM: Color = color_u8!(248, 244, 223, 255);
pub const MUTED: Color = color_u8!(184, 197, 177, 255);
pub const GOLD: Color = color_u8!(245, 200, 102, 255);

const UI_FONT_SIZE: u16 = 40;

pub fn warm_font(font: &Font) {
    let characters: Vec<_> = (' '..='~')
        .chain('А'..='я')
        .chain("Ёё—–°×·‹›…−".chars())
        .collect();
    let raster_size = (f32::from(UI_FONT_SIZE) * screen_dpi_scale()).ceil() as u16;
    font.populate_font_cache(&characters, raster_size);
}

pub struct Ui<'a> {
    pub font: &'a Font,
    pub s: f32,
    pub w: f32,
    pub h: f32,
    mouse: Vec2,
}
impl<'a> Ui<'a> {
    pub fn new(font: &'a Font) -> Self {
        let s = (screen_width() / 900.)
            .min(screen_height() / 640.)
            .clamp(0.2, 2.2);
        Self {
            font,
            s,
            w: screen_width() / s,
            h: screen_height() / s,
            mouse: Vec2::from(mouse_position()) / s,
        }
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        draw_rectangle(x * self.s, y * self.s, w * self.s, h * self.s, c);
    }
    pub fn line(&self, a: Vec2, b: Vec2, t: f32, c: Color) {
        draw_line(
            a.x * self.s,
            a.y * self.s,
            b.x * self.s,
            b.y * self.s,
            t * self.s,
            c,
        );
    }
    pub fn text(&self, text: &str, x: f32, y: f32, size: f32, c: Color) {
        draw_text_ex(
            text,
            x * self.s,
            y * self.s,
            TextParams {
                font: Some(self.font),
                font_size: UI_FONT_SIZE,
                font_scale: size * self.s / f32::from(UI_FONT_SIZE),
                color: c,
                ..Default::default()
            },
        );
    }
    pub fn width(&self, s: &str, size: f32) -> f32 {
        measure_text(
            s,
            Some(self.font),
            UI_FONT_SIZE,
            size / f32::from(UI_FONT_SIZE),
        )
        .width
    }
    pub fn right(&self, s: &str, x: f32, y: f32, size: f32, c: Color) {
        self.text(s, x - self.width(s, size), y, size, c);
    }
    pub fn center(&self, s: &str, x: f32, y: f32, size: f32, c: Color) {
        self.text(s, x - self.width(s, size) / 2., y, size, c);
    }
    pub fn hover(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        Rect::new(x, y, w, h).contains(self.mouse)
    }
    pub fn pressed(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.hover(x, y, w, h) && is_mouse_button_pressed(MouseButton::Left)
    }
    pub fn button(&self, x: f32, y: f32, w: f32, label: &str, primary: bool) -> bool {
        let hot = self.hover(x, y, w, 45.);
        let (bg, fg) = if primary {
            (
                if hot {
                    color_u8!(255, 219, 137, 255)
                } else {
                    GOLD
                },
                INK,
            )
        } else {
            (
                if hot {
                    color_u8!(74, 87, 72, 255)
                } else {
                    TILE
                },
                CREAM,
            )
        };
        self.rect(x, y + 3., w, 45., color_u8!(17, 25, 24, 180));
        self.rect(x, y, w, 45., bg);
        self.text(label, x + 16., y + 29., 19., fg);
        self.line(
            vec2(x + w - 24., y + 18.),
            vec2(x + w - 19., y + 23.),
            2.,
            fg,
        );
        self.line(
            vec2(x + w - 19., y + 22.),
            vec2(x + w - 24., y + 27.),
            2.,
            fg,
        );
        self.pressed(x, y, w, 45.)
    }
    pub fn small(&self, x: f32, y: f32, w: f32, label: &str, selected: bool) -> bool {
        let hot = self.hover(x, y, w, 32.);
        self.rect(
            x,
            y,
            w,
            32.,
            if selected {
                GOLD
            } else if hot {
                color_u8!(77, 88, 75, 255)
            } else {
                TILE
            },
        );
        self.center(
            label,
            x + w / 2.,
            y + 22.,
            15.,
            if selected { INK } else { CREAM },
        );
        self.pressed(x, y, w, 32.)
    }
    pub fn slider(
        &self,
        x: f32,
        y: f32,
        w: f32,
        value: &mut i32,
        (min, max): (i32, i32),
        dragging: &mut bool,
    ) {
        if is_mouse_button_pressed(MouseButton::Left) {
            *dragging = self.hover(x - 6., y - 13., w + 12., 27.);
        }
        if *dragging {
            *value = (min as f32 + (max - min) as f32 * ((self.mouse.x - x) / w).clamp(0., 1.))
                .round() as i32;
        }
        *dragging &= is_mouse_button_down(MouseButton::Left);
        let length = w * (*value - min) as f32 / (max - min) as f32;
        self.rect(x, y - 2., w, 4., TILE);
        self.rect(x, y - 2., length, 4., GOLD);
        self.rect(x + length - 4., y - 7., 8., 14., CREAM);
    }
    pub fn panel(&self, w: f32, h: f32, title: &str) -> (f32, f32) {
        self.rect(0., 0., self.w, self.h, color_u8!(14, 24, 24, 123));
        let (x, y) = ((self.w - w) / 2., (self.h - h) / 2.);
        self.rect(x + 6., y + 7., w, h, color_u8!(13, 20, 19, 110));
        self.rect(x, y, w, h, PANEL);
        self.rect(x, y, 52., 4., GOLD);
        self.text(title, x + 30., y + 52., 32., CREAM);
        (x + 30., y)
    }
    pub fn cube(&self, x: f32, y: f32, size: f32, block: Block, atlas: &Texture2D) {
        let (x, y, s) = (x * self.s, y * self.s, size * self.s);
        let (s, height) = if let Some((root, width)) = block.wood_detail() {
            (s * if root { 0.78 } else { 0.44 + width * 0.55 }, s * width)
        } else {
            (s, s)
        };
        let top = vec2(x, y + s - height);
        let l = top + vec2(-s, s * 0.5);
        let r = top + vec2(s, s * 0.5);
        let mid = top + vec2(0., s);
        let drop = vec2(0., height);
        let mut mesh = Mesh {
            vertices: Vec::with_capacity(12),
            indices: Vec::with_capacity(18),
            texture: Some(atlas.clone()),
        };
        for (points, tile, shade) in [
            ([top, r, mid, l], block.tile(1), 1.1),
            ([l, mid, mid + drop, l + drop], block.tile(0), 0.86),
            ([mid, r, r + drop, mid + drop], block.tile(0), 0.68),
        ] {
            let n = mesh.vertices.len() as u16;
            for (p, uv) in points.into_iter().zip(textures::uv(tile)) {
                mesh.vertices.push(Vertex::new2(
                    p.extend(0.),
                    uv,
                    Color::new(shade, shade, shade, 1.),
                ));
            }
            mesh.indices.extend([n, n + 1, n + 2, n, n + 2, n + 3]);
        }
        draw_mesh(&mesh);
    }

    pub fn panorama_shade(&self) {
        let mut mesh = Mesh {
            vertices: Vec::with_capacity(18),
            indices: Vec::with_capacity(48),
            texture: None,
        };
        for i in 0..=8 {
            let t = i as f32 / 8.0;
            let alpha = ((1.0 - t).powf(1.5) * 198.0 + 6.0) as u8;
            for y in [0.0, screen_height()] {
                mesh.vertices.push(Vertex::new2(
                    vec3(t * screen_width(), y, 0.0),
                    Vec2::ZERO,
                    Color::from_rgba(18, 29, 26, alpha),
                ));
            }
            if i > 0 {
                let n = i * 2;
                mesh.indices.extend([n - 2, n - 1, n, n - 1, n + 1, n]);
            }
        }
        draw_mesh(&mesh);
    }

    pub fn wordmark(&self, x: f32, y: f32, unit: f32) {
        let glyphs = [
            [
                0b1100011, 0b1110111, 0b1111111, 0b1101011, 0b1100011, 0b1100011, 0b1100011,
            ],
            [
                0b11111, 0b11111, 0b01110, 0b01110, 0b01110, 0b11111, 0b11111,
            ],
            [
                0b1100011, 0b1110011, 0b1111011, 0b1111111, 0b1101111, 0b1100111, 0b1100011,
            ],
            [
                0b111111, 0b111111, 0b110000, 0b111110, 0b110000, 0b111111, 0b111111,
            ],
        ];
        for (dy, c) in [
            (0.95, color_u8!(62, 52, 37, 255)),
            (0.55, color_u8!(177, 151, 96, 255)),
            (0., CREAM),
        ] {
            let mut offset = 0;
            for (glyph, width) in glyphs.iter().zip([7, 5, 7, 6]) {
                for (row, bits) in glyph.iter().enumerate() {
                    for col in 0..width {
                        if bits & (1 << (width - 1 - col)) != 0 {
                            self.rect(
                                x + (offset + col) as f32 * unit,
                                y + (row as f32 + dy) * unit,
                                unit + 0.3,
                                unit + 0.3,
                                c,
                            );
                        }
                    }
                }
                offset += width + 1;
            }
        }
    }
}
