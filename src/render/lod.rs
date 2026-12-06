//! World-aligned, nested grids. Each patch contains 8×8 quads at its level.
use super::{
    mesh::ChunkMesh,
    packed::{serial, Vertex},
};
use crate::{
    blocks::Block,
    textures,
    world::{World, CHUNK},
};
use macroquad::prelude::*;
use std::collections::{HashMap, HashSet};
type Tile = (i32, i32, i32);
type Key = (i32, i32, i32, u8, u64);

fn coarse_edges((x, z, span): Tile, cover: &HashSet<Tile>) -> u8 {
    let parent = span * 2;
    [(x, z - 1), (x + span, z), (x, z + span), (x - 1, z)]
        .into_iter()
        .enumerate()
        .fold(0, |mask, (edge, (px, pz))| {
            mask | ((cover.contains(&(
                px.div_euclid(parent) * parent,
                pz.div_euclid(parent) * parent,
                parent,
            )) as u8)
                << edge)
        })
}
#[derive(Default)]
pub struct Clipmap {
    pub(super) tiles: HashMap<Key, ChunkMesh>,
    modified: HashMap<IVec2, u64>,
    splits: HashSet<Tile>,
    queue: Vec<Key>,
    wanted: HashSet<Key>,
    staged: HashMap<Key, ChunkMesh>,
    worker: Option<PatchWorker>,
    anchor: Option<(IVec2, i32, i32)>,
    pub revision: u64,
}
struct PatchWorker {
    jobs: std::sync::mpsc::Sender<(Key, Option<World>)>,
    results: std::sync::mpsc::Receiver<(Key, ChunkMesh)>,
    busy: HashSet<Key>,
}
impl PatchWorker {
    fn new(world: &World) -> Self {
        let sample = World::new(world.landscape, world.seed(), Default::default());
        let (jobs, requests) = std::sync::mpsc::channel::<(Key, Option<World>)>();
        let (output, results) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for (key, edited) in requests {
                let (x, z, span, edges, _) = key;
                let tile = if let Some(mut world) = edited {
                    let chunk = ivec2(x, z) / CHUNK;
                    world.load_neighbours(chunk);
                    let mut mesh = super::mesh::build(&world, chunk.x, chunk.y, None);
                    mesh.bounds[3] = EDITED_TILE;
                    mesh
                } else {
                    patch(&sample, x, z, span, edges)
                };
                if output.send((key, tile)).is_err() {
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
pub(super) const EDITED_TILE: f32 = -641.;
fn patches(
    splits: &HashSet<Tile>,
    out: &mut HashSet<Tile>,
    p: IVec2,
    span: i32,
    eye: IVec2,
    range: i32,
    size: i32,
) {
    if p.min_element() >= size || p.x >= size || p.y >= size || p.x + span <= 0 || p.y + span <= 0 {
        return;
    }
    let nearest = (eye.clamp(p, p + IVec2::splat(span)) - eye)
        .as_vec2()
        .length();
    if nearest > range as f32 + 32. {
        return;
    }
    if (span > 32 && nearest < (span * 2) as f32) || splits.contains(&(p.x, p.y, span)) {
        let half = span / 2;
        for dz in [0, half] {
            for dx in [0, half] {
                patches(splits, out, p + ivec2(dx, dz), half, eye, range, size);
            }
        }
    } else {
        out.insert((p.x, p.y, span));
    }
}
impl Clipmap {
    pub fn new(world: &World) -> Self {
        let mut map = Self::default();
        for k in world.edited_chunks().collect::<HashSet<_>>() {
            map.edited(k);
        }
        map
    }
    pub fn edited(&mut self, k: IVec2) {
        let version = serial();
        if self.modified.insert(k, version).is_none() {
            // Refine one ring at each scale so exact chunks meet a graded heightfield.
            for exponent in 5..=11 {
                let span = 1 << exponent;
                let origin = k * CHUNK / span * span;
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        self.splits
                            .insert((origin.x + dx * span, origin.y + dz * span, span));
                    }
                }
            }
        }
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some(v) = self.modified.get_mut(&(k + ivec2(dx, dz))) {
                    *v = version;
                }
            }
        }
        self.anchor = None;
    }
    pub fn settled(&self) -> bool {
        self.queue.is_empty()
            && self.staged.is_empty()
            && self.worker.as_ref().is_none_or(|w| w.busy.is_empty())
    }
    pub fn update(&mut self, world: &World, eye: Vec3, distance: i32, atlas: Option<&Texture2D>) {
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
                            &self.splits,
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
            let wanted: HashSet<Key> = wanted
                .iter()
                .map(|&tile| {
                    let chunk = ivec2(tile.0, tile.1) / CHUNK;
                    let revision = if tile.2 == CHUNK {
                        self.modified.get(&chunk).copied().unwrap_or(0)
                    } else {
                        0
                    };
                    (
                        tile.0,
                        tile.1,
                        tile.2,
                        coarse_edges(tile, &wanted),
                        revision,
                    )
                })
                .collect();
            self.staged.retain(|k, _| wanted.contains(k));
            self.wanted = wanted;
            self.queue = self
                .wanted
                .iter()
                .copied()
                .filter(|k| !self.tiles.contains_key(k) && !self.staged.contains_key(k))
                .collect();
            self.queue.sort_by_key(|&(x, z, s, _, _)| {
                std::cmp::Reverse((ivec2(x + s / 2, z + s / 2) - center).length_squared())
            });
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
        while let Ok((k, mut m)) = worker.results.try_recv() {
            worker.busy.remove(&k);
            if self.wanted.contains(&k) {
                if k.4 != 0 {
                    for batch in &mut m.batches {
                        batch.texture = atlas.cloned();
                    }
                }
                self.staged.insert(k, m);
            }
        }
        while worker.busy.len() < 4 {
            let Some(k) = self.queue.pop() else { break };
            if worker.busy.insert(k) {
                let snapshot = (k.4 != 0).then(|| world.mesh_snapshot(ivec2(k.0, k.1) / CHUNK));
                worker.jobs.send((k, snapshot)).expect("clipmap worker");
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
fn wet(tile: u8) -> bool {
    matches!(tile, 9 | 12)
}

// Split a shoreline triangle at its two wet/dry crossings. Height stays on
// the shared edge, including where the neighbouring patch has fewer vertices.
fn shoreline_triangle(
    world: &World,
    points: [Vec3; 3],
    tiles: [u8; 3],
    quad: &mut impl FnMut([Vec3; 4], u8, u8),
    face: u8,
) {
    let wet_count = tiles.iter().filter(|&&t| wet(t)).count();
    if wet_count == 0 || wet_count == 3 {
        quad([points[0], points[1], points[2], points[2]], tiles[0], face);
        return;
    }
    let unique = tiles
        .iter()
        .position(|&t| wet(t) == (wet_count == 1))
        .unwrap();
    let [a, b, c] = [unique, (unique + 1) % 3, (unique + 2) % 3];
    let cut = |other: usize| {
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..5 {
            let t = (lo + hi) * 0.5;
            let p = points[a].lerp(points[other], t);
            if world.overview(p.xz().round().as_ivec2()).1.liquid() == wet(tiles[a]) {
                lo = t
            } else {
                hi = t
            }
        }
        let mut shore = points[a].lerp(points[other], (lo + hi) * 0.5);
        // Axis-aligned grid edges also belong to the adjoining patch and
        // native transition strip. Keep all their subdivisions collinear.
        if points[a].x != points[other].x && points[a].z != points[other].z {
            shore.y = points[if wet(tiles[a]) { a } else { other }].y;
        }
        shore
    };
    let (ab, ac) = (cut(b), cut(c));
    quad([points[a], ab, ac, ac], tiles[a], face);
    quad([ab, points[b], points[c], ac], tiles[b], face);
}

fn patch(world: &World, x: i32, z: i32, span: i32, edges: u8) -> ChunkMesh {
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
    let mut samples: Vec<_> = (0..row * row)
        .map(|i| {
            let p = ivec2(x + i % row * step, z + i / row * step);
            let (h, b) = world.overview(p);
            let humidity = world.climate(p);
            let mut color = ground_color(b, humidity);
            // A coarse vertex represents an area. A single ore or grass block at
            // its centre should not colour a whole mountainside.
            let border =
                i % row == 0 || i % row == divisions || i / row == 0 || i / row == divisions;
            if step >= 8 && !border {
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
                    h as f32 + if b.liquid() { 0.875 } else { 1. },
                    p.y as f32,
                ),
                b.tile(1) as u8,
                humidity,
                color,
            )
        })
        .collect();
    let water_profiles: Vec<u32> = samples
        .iter()
        .map(|(p, tile, _, _)| {
            if !wet(*tile) {
                return 0;
            }
            let (depth, flow) = world.overview_water_profile(p.xz().as_ivec2());
            u32::from_le_bytes([
                (depth * 8.).clamp(1., 255.) as u8,
                (128. + 126. * flow.x) as u8,
                (128. + 126. * flow.y) as u8,
                0,
            ])
        })
        .collect();
    // Central differences cross patch borders as well as interior grid edges.
    let height = |i: i32, j: i32| {
        if (0..row).contains(&i) && (0..row).contains(&j) {
            samples[(j * row + i) as usize].0.y
        } else {
            let (h, b) = world.overview(ivec2(x + i * step, z + j * step));
            h as f32 + if b.liquid() { 0.875 } else { 1. }
        }
    };
    let mut normals: Vec<_> = (0..row * row)
        .map(|k| {
            let (i, j) = (k % row, k / row);
            if i == 0 || i == divisions || j == 0 || j == divisions {
                let p = ivec2(x + i * step, z + j * step);
                let h = |d| {
                    let (y, b) = world.overview(p + d);
                    y as f32 + if b.liquid() { 0.875 } else { 1. }
                };
                return vec3(
                    h(-IVec2::X * 2) - h(IVec2::X * 2),
                    4.,
                    h(-IVec2::Y * 2) - h(IVec2::Y * 2),
                )
                .normalize();
            }
            vec3(
                height(i - 1, j) - height(i + 1, j),
                2. * step as f32,
                height(i, j - 1) - height(i, j + 1),
            )
            .normalize()
        })
        .collect();
    // Odd vertices on a fine edge lie on the adjoining coarse segment. Ease
    // two interior rows toward it. Both patches read the same world-space endpoints.
    for edge in 0..4 {
        if edges & (1 << edge) == 0 {
            continue;
        }
        for band in 0..3 {
            let weight = [1., 0.68, 0.23][band as usize];
            for along in (1..divisions).step_by(2) {
                let index = |along: i32| match edge {
                    0 => (band * row + along) as usize,
                    1 => (along * row + divisions - band) as usize,
                    2 => ((divisions - band) * row + along) as usize,
                    _ => (along * row + band) as usize,
                };
                let (k, l, r) = (index(along), index(along - 1), index(along + 1));
                let y = (samples[l].0.y + samples[r].0.y) * 0.5;
                samples[k].0.y += (y - samples[k].0.y) * weight;
                samples[k].3 = samples[k]
                    .3
                    .lerp((samples[l].3 + samples[r].3) * 0.5, weight);
                normals[k] = normals[k].lerp((normals[l] + normals[r]) * 0.5, weight);
            }
        }
    }
    let mut packed = Vec::new();
    let mut stitches = Vec::new();
    let mut fallback_batches = Vec::new();
    let fallback_mesh = || Mesh {
        vertices: vec![],
        indices: vec![],
        texture: None,
    };
    let mut fallback = fallback_mesh();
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
        if fallback.vertices.len() >= 64000 {
            fallback_batches.push(std::mem::replace(&mut fallback, fallback_mesh()));
        }
        let base = fallback.vertices.len() as u16;
        for (p, uv) in points
            .into_iter()
            .zip([Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y])
        {
            let i = ((p.x as i32 - x) / step).clamp(0, divisions);
            let j = ((p.z as i32 - z) / step).clamp(0, divisions);
            let (_, surface, humidity, filtered) = samples[(j * row + i) as usize];
            let material = if matches!(face, 7 | 13) {
                surface
            } else {
                tile
            };
            let climate = textures::climate_tint(material as usize, humidity);
            let color = if matches!(face, 7 | 13) && wet(surface) && !wet(tile) {
                Vec3::from_array(colors[tile as usize].map(f32::from)) * climate
            } else if matches!(face, 7 | 13) {
                filtered.truncate()
            } else {
                Vec3::from_array(colors[material as usize].map(f32::from)) * climate
            };
            let tint = if matches!(face, 7 | 13) {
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
            if matches!(face, 7 | 13) && wet(tile) {
                vertex.0[5] = water_profiles[(j * row + i) as usize];
            } else if matches!(face, 7 | 13) {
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
            let indices = [k, k + 1, k + row + 1, k + row];
            let tiles = indices.map(|v| samples[v as usize].1);
            let face = if span >= 128 { 13 } else { 7 };
            let corner = points[0].xz().as_ivec2();
            let middle = corner + IVec2::splat(step / 2);
            let hint = if step >= 8 && tiles.iter().all(|&t| !wet(t)) {
                world.inland_water_hint(middle, step / 2)
            } else {
                None
            };
            let mixed = tiles.iter().any(|&t| wet(t) != wet(tiles[0]));
            if step >= 2 && (mixed || hint.is_some()) {
                let anchor = hint
                    .unwrap_or(middle)
                    .clamp(corner + IVec2::ONE, corner + IVec2::splat(step - 1));
                let (level, block) = world.overview(anchor);
                let center = vec3(
                    anchor.x as f32,
                    level as f32 + if block.liquid() { 0.875 } else { 1. },
                    anchor.y as f32,
                );
                if mixed || block.liquid() {
                    for side in 0..4 {
                        let end = (side + 1) % 4;
                        let segments = step.div_euclid(6).clamp(1, 8);
                        let mut prev = points[side];
                        let mut material = tiles[side];
                        for n in 1..=segments {
                            let next = points[side].lerp(points[end], n as f32 / segments as f32);
                            let next_tile = if n == segments {
                                tiles[end]
                            } else {
                                world.overview(next.xz().round().as_ivec2()).1.tile(1) as u8
                            };
                            // Collapse homogeneous runs along the perimeter. Keep a
                            // midpoint where the opposite material bends through the fan.
                            if n < segments
                                && next_tile == material
                                && (wet(material) == block.liquid() || n % 3 != 0)
                            {
                                continue;
                            }
                            shoreline_triangle(
                                world,
                                [center, prev, next],
                                [block.tile(1) as u8, material, next_tile],
                                &mut quad,
                                face,
                            );
                            prev = next;
                            material = next_tile;
                        }
                    }
                } else {
                    quad(points, tiles[0], face);
                }
            } else {
                quad(points, tiles[0], face);
            }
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
                        let top = level as f32 + if mat.liquid() { 0.875 } else { 1. };
                        if (left.y - top).abs().max((right.y - top).abs()) > 0.025 {
                            let mut emit = |l: Vec3, r: Vec3| {
                                let strip = [l, r, vec3(r.x, top, r.z), vec3(l.x, top, l.z)];
                                quad(strip, mat.tile(1) as u8, 9 + edge as u8);
                                quad(
                                    [strip[3], strip[2], strip[1], strip[0]],
                                    mat.tile(1) as u8,
                                    9 + edge as u8,
                                );
                            };
                            if (left.y - top) * (right.y - top) < 0. {
                                // Split where the sloped edge crosses the native surface.
                                let mut crossing =
                                    left.lerp(right, (top - left.y) / (right.y - left.y));
                                crossing.y = top;
                                emit(left, crossing);
                                emit(crossing, right);
                            } else {
                                emit(left, right);
                            }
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
                    let bank = tiles[edge];
                    if !(wet(bank) && wet(tiles[(edge + 1) % 4]) && a.y == b.y) {
                        quad(
                            [b, a, a - drop, b - drop],
                            if wet(bank) {
                                Block::Silt.tile(1) as u8
                            } else {
                                bank
                            },
                            15,
                        );
                    }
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
    if !fallback.vertices.is_empty() {
        fallback_batches.push(fallback);
    }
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
        batches: fallback_batches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Landscape;

    #[test]
    fn distant_build_keeps_and_updates_saved_blocks_after_unload() {
        let mut world = World::new(crate::world::Landscape::Mainland, 41729, Default::default());
        let start = world.start_column();
        let chunk = start / CHUNK;
        let p = chunk * CHUNK + ivec2(3, 7);
        let base = world.overview(p).0 + 1;
        world.load_neighbours(chunk);
        for dy in 0..24 {
            world.edit(ivec3(p.x, base + dy, p.y), Block::Planks);
        }
        let edits = world.edits.clone();
        let mut world = World::new(world.landscape, world.seed(), edits);
        world.near = 96;
        let mut lod = Clipmap::new(&world);
        let eye = vec3(p.x as f32 + 150., base as f32 + 30., p.y as f32);
        let top = |lod: &mut Clipmap, w: &World| {
            let timeout = std::time::Instant::now() + std::time::Duration::from_secs(20);
            loop {
                lod.update(w, eye, 224, None);
                if lod.settled() {
                    break;
                }
                assert!(std::time::Instant::now() < timeout);
                std::thread::yield_now();
            }
            let mesh = lod
                .tiles
                .iter()
                .find(|(k, _)| k.0 == chunk.x * CHUNK && k.1 == chunk.y * CHUNK && k.4 != 0)
                .unwrap()
                .1;
            mesh.batches
                .iter()
                .flat_map(|m| m.vertices.as_chunks::<4>().0)
                .filter(|q| {
                    q[0].normal.x == 1.
                        && q[0].position.x == p.x as f32
                        && q[0].position.z == p.y as f32
                })
                .map(|q| q[0].position.y as i32)
                .max()
                .unwrap()
        };
        assert_eq!(top(&mut lod, &world), base + 24);
        world.load_neighbours(chunk);
        world.edit(ivec3(p.x, base + 23, p.y), Block::Air);
        lod.edited(chunk);
        assert_eq!(top(&mut lod, &world), base + 23);
    }

    #[test]
    fn fine_edge_matches_coarse_height_colour_and_normal() {
        let world = World::new(Landscape::Mainland, 41729, Default::default());
        let p = world.start_column() / 256 * 256;
        let coarse = patch(&world, p.x, p.y, 256, 0);
        let fine = patch(&world, p.x - 128, p.y, 128, 2);
        let edge = |mesh: &ChunkMesh, z: i32| {
            mesh.packed
                .iter()
                .find(|v| {
                    v.0[2] >> 24 == 13 && v.0[0] == (p.x * 128) as u32 && v.0[1] == (z * 128) as u32
                })
                .unwrap()
                .0
        };
        for i in 0..8 {
            let z = p.y + i * 16;
            let a = edge(&coarse, z);
            let b = edge(&coarse, z + 16);
            let f = edge(&fine, z + 8);
            let height = |v: [u32; 6]| (v[2] & 65535) as i32;
            assert!((height(f) * 2 - height(a) - height(b)).abs() <= 2);
            for shift in [0, 16] {
                let normal = |v: [u32; 6]| ((v[5] >> shift) & 65535u32) as i32;
                assert!((normal(f) * 2 - normal(a) - normal(b)).abs() <= 2);
            }
            if [a, b, f].iter().all(|v| !wet((v[2] >> 16) as u8)) {
                for shift in [0, 8, 16] {
                    let color = |v: [u32; 6]| ((v[4] >> shift) & 255u32) as i32;
                    assert!((color(f) * 2 - color(a) - color(b)).abs() <= 3);
                }
            }
        }
    }

    #[test]
    fn coarse_crowns_have_trunks_reaching_the_terrain() {
        let world = World::new(Landscape::Mainland, 41729, Default::default());
        let origin = world.start_column() / 128 * 128;
        let patch = patch(&world, origin.x, origin.y, 128, 0);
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
