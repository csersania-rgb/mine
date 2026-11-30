//! World-aligned, nested grids. Each patch contains 8×8 quads at its level.
use super::{
    mesh::ChunkMesh,
    packed::{serial, Vertex},
};
use crate::world::World;
use macroquad::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
type Key = (i32, i32, i32);
#[derive(Default)]
pub struct Clipmap {
    pub(super) tiles: HashMap<Key, ChunkMesh>,
    queue: Vec<Key>,
    anchor: Option<(IVec2, i32)>,
    pub revision: u64,
}
fn patches(out: &mut HashSet<Key>, p: IVec2, span: i32, eye: IVec2, range: i32, size: i32) {
    if p.min_element() >= size || p.x >= size || p.y >= size || p.x + span <= 0 || p.y + span <= 0 {
        return;
    }
    let nearest = (eye.clamp(p, p + IVec2::splat(span)) - eye)
        .as_vec2()
        .length();
    if nearest > range as f32 + 32. {
        return;
    }
    let farthest = ((p + IVec2::splat(span / 2) - eye).abs() + IVec2::splat(span / 2))
        .as_vec2()
        .length();
    if farthest < 80. {
        return;
    }
    if span > 32 && nearest < (span * 2) as f32 {
        let half = span / 2;
        for dz in [0, half] {
            for dx in [0, half] {
                patches(out, p + ivec2(dx, dz), half, eye, range, size);
            }
        }
    } else {
        out.insert((p.x, p.y, span));
    }
}
impl Clipmap {
    pub fn settled(&self) -> bool {
        self.queue.is_empty()
    }
    pub fn update(&mut self, world: &World, eye: Vec3, distance: i32) {
        let anchor = eye.xz().as_ivec2() / 32;
        if self.anchor != Some((anchor, distance)) {
            let mut wanted = HashSet::new();
            let center = anchor * 32;
            if distance > 160 {
                for z in
                    (center.y - distance - 64).div_euclid(2048)..=(center.y + distance + 64) / 2048
                {
                    for x in (center.x - distance - 64).div_euclid(2048)
                        ..=(center.x + distance + 64) / 2048
                    {
                        patches(
                            &mut wanted,
                            ivec2(x, z) * 2048,
                            2048,
                            center,
                            distance,
                            world.landscape.size(),
                        );
                    }
                }
            }
            self.tiles.retain(|k, _| wanted.contains(k));
            self.queue = wanted
                .into_iter()
                .filter(|k| !self.tiles.contains_key(k))
                .collect();
            self.queue.sort_by_key(|&(x, z, s)| {
                std::cmp::Reverse((ivec2(x + s / 2, z + s / 2) - center).length_squared())
            });
            self.revision = serial();
            self.anchor = Some((anchor, distance));
        }
        let start = Instant::now();
        while let Some((x, z, span)) = self.queue.pop() {
            self.tiles.insert((x, z, span), patch(world, x, z, span));
            self.revision = serial();
            if start.elapsed() >= Duration::from_micros(800) {
                break;
            }
        }
    }
}
fn patch(world: &World, x: i32, z: i32, span: i32) -> ChunkMesh {
    let divisions = if span <= 64 { 16 } else { 8 };
    let row = divisions + 1;
    let step = span / divisions;
    let samples: Vec<_> = (0..row * row)
        .map(|i| {
            let p = ivec2(x + i % row * step, z + i / row * step);
            let (h, b) = world.overview(p);
            (
                vec3(
                    p.x as f32,
                    h as f32 + if b.liquid() { 0.88 } else { 1. },
                    p.y as f32,
                ),
                b.tile(1) as u8,
            )
        })
        .collect();
    let mut packed = Vec::new();
    let mut fallback = Mesh {
        vertices: vec![],
        indices: vec![],
        texture: None,
    };
    let mut quad = |points: [Vec3; 4], tile: u8| {
        let n = (points[3] - points[0])
            .cross(points[1] - points[0])
            .normalize_or_zero();
        let shade = ((0.66 + 0.31 * n.dot(vec3(-0.46, 0.8, -0.54)).max(0.)) * 255.) as u8;
        let base = fallback.vertices.len() as u16;
        for (p, uv) in points
            .into_iter()
            .zip([Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y])
        {
            packed.push(Vertex::new(
                p,
                tile,
                7,
                uv * step as f32,
                [shade, shade, shade, 255],
            ));
            if !super::gpu::active() {
                let color = match tile {
                    9 | 12 => Color::new(0.32, 0.53, 0.51, 1.),
                    0 | 7 | 14 | 55 => Color::new(0.45, 0.55, 0.31, 1.),
                    4 => BEIGE,
                    _ => GRAY,
                };
                fallback
                    .vertices
                    .push(macroquad::prelude::Vertex::new2(p, uv, color));
            }
        }
        if !super::gpu::active() {
            fallback
                .indices
                .extend([base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    };
    for j in 0..divisions {
        for i in 0..divisions {
            let k = j * row + i;
            let points = [k, k + 1, k + row + 1, k + row].map(|v| samples[v as usize].0);
            quad(points, samples[k as usize].1);
            // Skirts hide T-junctions between grids of different resolution.
            for (edge, boundary) in [
                (0, j == 0),
                (1, i == divisions - 1),
                (2, j == divisions - 1),
                (3, i == 0),
            ] {
                if boundary {
                    let a = points[edge];
                    let b = points[(edge + 1) % 4];
                    let drop = Vec3::Y * step as f32 * 2.;
                    quad([b, a, a - drop, b - drop], samples[k as usize].1);
                }
            }
        }
    }
    // Keep individual crowns in the middle rings, then thin to representative stands.
    if span <= 512 {
        let stride = (span / 64).max(1) as usize;
        for gz in (z / 8..(z + span) / 8).step_by(stride) {
            for gx in (x / 8..(x + span) / 8).step_by(stride) {
                let Some((feet, height, pine, _)) = world.tree_anchor(gx, gz) else {
                    continue;
                };
                let u = (feet.x - x) as f32 / step as f32;
                let v = (feet.z - z) as f32 / step as f32;
                let k = (v as i32 * row + u as i32) as usize;
                let h0 = samples[k].0.y;
                let hx = samples[k + 1].0.y;
                let hz = samples[k + row as usize].0.y;
                let hd = samples[k + row as usize + 1].0.y;
                let (u, v) = (u.fract(), v.fract());
                let floor = if u >= v {
                    h0 + (hx - h0) * u + (hd - hx) * v
                } else {
                    h0 + (hz - h0) * v + (hd - hz) * u
                };
                let foot = vec3(feet.x as f32 + 0.5, floor - 0.1, feet.z as f32 + 0.5);
                let h = height as f32;
                let leaf = if pine { 7 } else { 55 };
                let radius = if pine { 3.7 } else { 4.2 } * (stride as f32).sqrt();
                let ring = |i: usize, r: f32, y: f32| {
                    let a = i as f32 * std::f32::consts::FRAC_PI_2 + 0.78;
                    foot + vec3(r * a.cos(), y, r * a.sin())
                };
                for i in 0..4 {
                    for (y0, r0, y1, r1, tile) in [
                        (0., 0.55, h * 0.46, 0.4, 5),
                        (h * 0.35, 0.45, h * 0.46, radius, leaf),
                        (
                            h * 0.46,
                            radius,
                            h * 0.76,
                            if pine { radius * 0.52 } else { radius * 0.94 },
                            leaf,
                        ),
                        (
                            h * 0.76,
                            if pine { radius * 0.52 } else { radius * 0.94 },
                            h,
                            0.06,
                            leaf,
                        ),
                    ] {
                        quad(
                            [
                                ring(i + 1, r1, y1),
                                ring(i, r1, y1),
                                ring(i, r0, y0),
                                ring(i + 1, r0, y0),
                            ],
                            tile,
                        );
                    }
                }
            }
        }
    }
    let low = samples.iter().map(|s| s.0.y).fold(f32::MAX, f32::min) - 2. * step as f32;
    let high = samples.iter().map(|s| s.0.y).fold(f32::MIN, f32::max) + 21.;
    ChunkMesh {
        packed,
        serial: serial(),
        bounds: [x as f32, z as f32, span as f32, -640.],
        low,
        high,
        batches: vec![fallback],
    }
}
