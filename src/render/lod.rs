//! World-aligned, nested grids. Each patch contains 8×8 quads at its level.
use super::{
    mesh::ChunkMesh,
    packed::{serial, Vertex},
};
use crate::{blocks::Block, textures, world::World};
use macroquad::prelude::*;
use std::collections::{HashMap, HashSet};
type Key = (i32, i32, i32);
#[derive(Default)]
pub struct Clipmap {
    pub(super) tiles: HashMap<Key, ChunkMesh>,
    queue: Vec<Key>,
    wanted: HashSet<Key>,
    staged: HashMap<Key, ChunkMesh>,
    worker: Option<PatchWorker>,
    anchor: Option<(IVec2, i32, i32)>,
    pub revision: u64,
}
struct PatchWorker {
    jobs: std::sync::mpsc::Sender<Key>,
    results: std::sync::mpsc::Receiver<(Key, ChunkMesh)>,
    busy: HashSet<Key>,
}
impl PatchWorker {
    fn new(world: &World) -> Self {
        let sample = world.mesh_snapshot(IVec2::splat(-8));
        let (jobs, requests) = std::sync::mpsc::channel::<Key>();
        let (output, results) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for key in requests {
                let (x, z, s) = key;
                if output.send((key, patch(&sample, x, z, s))).is_err() {
                    break;
                }
            }
        });
        Self {
            jobs,
            results,
            busy: Default::default(),
        }
    }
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
            && self.staged.is_empty()
            && self.worker.as_ref().is_none_or(|w| w.busy.is_empty())
    }
    pub fn update(&mut self, world: &World, eye: Vec3, distance: i32) {
        let anchor = eye.xz().as_ivec2() / 32;
        if self.anchor != Some((anchor, distance, world.near)) {
            let mut wanted = HashSet::new();
            let center = anchor * 32;
            if distance > world.near {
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
            self.staged.retain(|k, _| wanted.contains(k));
            self.wanted = wanted.clone();
            self.queue = wanted
                .into_iter()
                .filter(|k| !self.tiles.contains_key(k) && !self.staged.contains_key(k))
                .collect();
            self.queue.sort_by_key(|&(x, z, s)| {
                std::cmp::Reverse((ivec2(x + s / 2, z + s / 2) - center).length_squared())
            });
            self.revision = serial();
            self.anchor = Some((anchor, distance, world.near));
        }
        if self.wanted.is_empty() {
            self.worker = None;
            self.staged.clear();
            if !self.tiles.is_empty() {
                self.tiles.clear();
                self.revision = serial();
            }
            return;
        }
        let worker = self.worker.get_or_insert_with(|| PatchWorker::new(world));
        while let Ok((k, m)) = worker.results.try_recv() {
            worker.busy.remove(&k);
            if self.wanted.contains(&k) {
                self.staged.insert(k, m);
            }
        }
        while worker.busy.len() < 4 {
            let Some(k) = self.queue.pop() else { break };
            if worker.busy.insert(k) {
                worker.jobs.send(k).expect("clipmap worker");
            }
        }
        // Publish a complete replacement cover in one frame. Never draw overlapping
        // parent and child patches while the new subdivision is being generated.
        if self.queue.is_empty()
            && worker.busy.is_empty()
            && (!self.staged.is_empty() || self.tiles.len() != self.wanted.len())
        {
            self.tiles.retain(|k, _| self.wanted.contains(k));
            self.tiles.extend(self.staged.drain());
            self.revision = serial();
        }
    }
}
fn patch(world: &World, x: i32, z: i32, span: i32) -> ChunkMesh {
    let divisions = 16;
    let row = divisions + 1;
    let step = span / divisions;
    let colors = textures::average_albedo();
    let ground_color = |block: Block, humidity: f32| {
        let tile = block.tile(1);
        let color =
            Vec3::from_array(colors[tile].map(f32::from)) * textures::climate_tint(tile, humidity);
        color.extend(if block == Block::Grass { 255. } else { 0. })
    };
    let samples: Vec<_> = (0..row * row)
        .map(|i| {
            let p = ivec2(x + i % row * step, z + i / row * step);
            let (h, b) = world.overview(p);
            let humidity = world.climate(p);
            let mut color = ground_color(b, humidity);
            // A coarse vertex represents an area. A single ore or grass block at
            // its centre should not colour a whole mountainside.
            if step >= 8 {
                let offset = step / 4;
                for dir in [ivec2(-1, -1), ivec2(1, -1), ivec2(1, 1), ivec2(-1, 1)] {
                    let q = p + dir * offset;
                    color += ground_color(world.overview(q).1, world.climate(q));
                }
                color *= 0.2;
            }
            (
                vec3(
                    p.x as f32,
                    h as f32 + if b.liquid() { 0.88 } else { 1. },
                    p.y as f32,
                ),
                b.tile(1) as u8,
                humidity,
                color,
            )
        })
        .collect();
    // Central differences cross patch borders as well as interior grid edges.
    let height = |i: i32, j: i32| {
        if (0..row).contains(&i) && (0..row).contains(&j) {
            samples[(j * row + i) as usize].0.y
        } else {
            let (h, b) = world.overview(ivec2(x + i * step, z + j * step));
            h as f32 + if b.liquid() { 0.88 } else { 1. }
        }
    };
    let normals: Vec<_> = (0..row * row)
        .map(|k| {
            let (i, j) = (k % row, k / row);
            vec3(
                height(i - 1, j) - height(i + 1, j),
                2. * step as f32,
                height(i, j - 1) - height(i, j + 1),
            )
            .normalize()
        })
        .collect();
    let mut packed = Vec::new();
    let mut stitches = Vec::new();
    let mut fallback = Mesh {
        vertices: vec![],
        indices: vec![],
        texture: None,
    };
    let mut quad = |points: [Vec3; 4], tile: u8, face: u8| {
        let n = (points[3] - points[0])
            .cross(points[1] - points[0])
            .normalize_or_zero();
        let shade = ((0.66 + 0.31 * n.dot(vec3(-0.46, 0.8, -0.54)).max(0.)) * 255.) as u8;
        let repeat = if face == 14 {
            vec2(points[1].distance(points[0]), points[3].distance(points[0]))
        } else {
            Vec2::splat(step as f32)
        };
        let base = fallback.vertices.len() as u16;
        for (p, uv) in points
            .into_iter()
            .zip([Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y])
        {
            let i = ((p.x as i32 - x) / step).clamp(0, divisions);
            let j = ((p.z as i32 - z) / step).clamp(0, divisions);
            let (_, surface, humidity, filtered) = samples[(j * row + i) as usize];
            let material = if face == 13 { surface } else { tile };
            let climate = textures::climate_tint(material as usize, humidity);
            let color = if face == 13 {
                filtered.truncate()
            } else {
                Vec3::from_array(colors[material as usize].map(f32::from)) * climate
            };
            let tint = if face == 13 {
                let [r, g, b] = color.to_array().map(|v| v as u8);
                // Interpolate the turf coverage along with the material colour.
                [r, g, b, filtered.w.round() as u8]
            } else {
                let [r, g, b] = (climate * if face == 7 { 240. } else { shade as f32 })
                    .to_array()
                    .map(|v| v as u8);
                [r, g, b, 255]
            };
            let destination = if (9..=12).contains(&face) {
                &mut stitches
            } else {
                &mut packed
            };
            let mut vertex = Vertex::new(p, tile, face, uv * repeat, tint);
            if matches!(face, 7 | 13) {
                let normal = normals[(j * row + i) as usize];
                let encode = |n: f32| ((n * 0.5 + 0.5) * 65535.).round() as u32;
                vertex.0[5] = encode(normal.x) | (encode(normal.z) << 16);
            }
            destination.push(vertex);
            if !super::gpu::active() {
                let [r, g, b] = (color * (shade as f32 / 255.)).to_array().map(|v| v as u8);
                let color = Color::from_rgba(r, g, b, 255);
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
            quad(
                points,
                samples[k as usize].1,
                if span >= 128 { 13 } else { 7 },
            );
            // Skirts hide T-junctions between grids of different resolution.
            for (edge, boundary) in [
                (0, j == 0),
                (1, i == divisions - 1),
                (2, j == divisions - 1),
                (3, i == 0),
            ] {
                let a = points[edge];
                let b = points[(edge + 1) % 4];
                let aligned = if edge % 2 == 0 {
                    a.z as i32
                } else {
                    a.x as i32
                };
                // Join the coarse edge to each exact voxel top on the opposite
                // side. The shader enables this strip only at a live handoff.
                if span <= 128 && aligned % 16 == 0 && super::gpu::active() {
                    let outward = [IVec2::NEG_Y, IVec2::X, IVec2::Y, IVec2::NEG_X][edge];
                    let across = |n: i32| {
                        let t = (n as f32 + 0.5) / step as f32;
                        let voxel = (a.xz().lerp(b.xz(), t) + outward.as_vec2() * 0.5)
                            .floor()
                            .as_ivec2();
                        world.overview(voxel)
                    };
                    let mut start = 0;
                    let mut current = across(0);
                    for end in 1..=step {
                        let next = if end == step { None } else { Some(across(end)) };
                        if next == Some(current) {
                            continue;
                        }
                        let left = a.lerp(b, start as f32 / step as f32);
                        let right = a.lerp(b, end as f32 / step as f32);
                        let (level, mat) = current;
                        let top = level as f32 + if mat.liquid() { 0.88 } else { 1. };
                        if (left.y - top).abs().max((right.y - top).abs()) > 0.025 {
                            let strip = [
                                left,
                                right,
                                vec3(right.x, top, right.z),
                                vec3(left.x, top, left.z),
                            ];
                            quad(strip, mat.tile(1) as u8, 9 + edge as u8);
                            quad(
                                [strip[3], strip[2], strip[1], strip[0]],
                                mat.tile(1) as u8,
                                9 + edge as u8,
                            );
                        }
                        start = end;
                        if let Some(next) = next {
                            current = next;
                        }
                    }
                }
                if boundary {
                    let a = points[edge];
                    let b = points[(edge + 1) % 4];
                    let drop = Vec3::Y * step as f32 * 2.;
                    quad([b, a, a - drop, b - drop], samples[k as usize].1, 15);
                }
            }
        }
    }
    // Keep individual crowns in the middle rings, then thin to representative stands.
    if span <= 1024 {
        let stride = (span / 64).max(1) as usize;
        for gz in (z / 8..(z + span) / 8).step_by(stride) {
            for gx in (x / 8..(x + span) / 8).step_by(stride) {
                let Some((feet, height, pine, variation)) = world.tree_anchor(gx, gz) else {
                    continue;
                };
                let u = ((feet.x - x) as f32 + 0.5) / step as f32;
                let v = ((feet.z - z) as f32 + 0.5) / step as f32;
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
                let foot = vec3(feet.x as f32 + 0.5, floor, feet.z as f32 + 0.5);
                // Both the stepped terrain and its interpolated LOD can be visible here.
                let root_y = (feet.y as f32 - floor).min(0.) - 0.5;
                let bark = Block::tree_bark(pine, variation).tile(0) as u8;
                let h = height as f32;
                let leaf = if pine { 7 } else { 55 };
                let radius = if pine { 3.7 } else { 4.2 } * (stride as f32).sqrt();
                let ring = |i: usize, r: f32, y: f32| {
                    let a = i as f32 * std::f32::consts::FRAC_PI_2 + 0.78;
                    foot + vec3(r * a.cos(), y, r * a.sin())
                };
                for i in 0..4 {
                    quad(
                        [
                            ring(i + 1, 0.38, h * 0.47),
                            ring(i, 0.38, h * 0.47),
                            ring(i, 0.55, root_y),
                            ring(i + 1, 0.55, root_y),
                        ],
                        bark,
                        14,
                    );
                }
                if span >= 128 {
                    // A compact crown preserves the visible outline of distant trees.
                    for i in 0..4 {
                        let base = ring(i, radius, h * 0.36);
                        let next = ring(i + 1, radius, h * 0.36);
                        quad(
                            [
                                next,
                                base,
                                ring(i, 0.38, h * 0.28),
                                ring(i + 1, 0.38, h * 0.28),
                            ],
                            leaf,
                            14,
                        );
                        quad([ring(i + 1, 0.2, h), ring(i, 0.2, h), base, next], leaf, 14);
                    }
                    continue;
                }
                for i in 0..4 {
                    for (y0, r0, y1, r1, tile) in [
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
                            14,
                        );
                    }
                }
            }
        }
    }
    let low = samples.iter().map(|s| s.0.y).fold(f32::MAX, f32::min) - 2. * step as f32;
    let high = samples.iter().map(|s| s.0.y).fold(f32::MIN, f32::max) + 21.;
    let outer = packed.len();
    packed.extend(stitches);
    ChunkMesh {
        outer,
        ground: packed.len(),
        generated_trees: false,
        packed,
        serial: serial(),
        bounds: [x as f32, z as f32, span as f32, -640.],
        low,
        high,
        batches: vec![fallback],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Landscape;

    #[test]
    fn coarse_crowns_have_trunks_reaching_the_terrain() {
        let world = World::new(Landscape::Mainland, 41729, Default::default());
        let origin = world.start_column() / 128 * 128;
        let patch = patch(&world, origin.x, origin.y, 128);
        let mut trunks = 0;
        for q in patch.packed.as_chunks::<4>().0 {
            let word = q[0].0[2];
            if word >> 24 != 14 || !matches!((word >> 16) & 255, 5 | 54) {
                continue;
            }
            // With a radius of 0.55 the four base corners stay in the stem's voxel.
            let x = q[2].0[0] as i32 / 128;
            let z = q[2].0[1] as i32 / 128;
            let bottom = (q[2].0[2] & 65535) as f32 / 16. - 640.;
            assert!(bottom <= world.overview(ivec2(x, z)).0 as f32 + 1.);
            trunks += 1;
        }
        assert!(trunks >= 4);
    }
}
