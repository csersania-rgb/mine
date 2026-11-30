use crate::{
    blocks::Block,
    textures,
    world::{hash, Biome, World, CHUNK},
};
use macroquad::prelude::*;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

// Corners run clockwise as seen from the exposed side, starting at the texture's top left.
const FACES: [(IVec3, [[i32; 3]; 4], f32); 6] = [
    (IVec3::Y, [[0, 1, 0], [1, 1, 0], [1, 1, 1], [0, 1, 1]], 1.0),
    (
        IVec3::NEG_Y,
        [[0, 0, 1], [1, 0, 1], [1, 0, 0], [0, 0, 0]],
        0.53,
    ),
    (IVec3::Z, [[0, 1, 1], [1, 1, 1], [1, 0, 1], [0, 0, 1]], 0.84),
    (
        IVec3::NEG_Z,
        [[1, 1, 0], [0, 1, 0], [0, 0, 0], [1, 0, 0]],
        0.69,
    ),
    (IVec3::X, [[1, 1, 1], [1, 1, 0], [1, 0, 0], [1, 0, 1]], 0.70),
    (
        IVec3::NEG_X,
        [[0, 1, 0], [0, 1, 1], [0, 0, 1], [0, 0, 0]],
        0.91,
    ),
];

fn occlusion(world: &World, outside: IVec3, normal: IVec3, corner: IVec3) -> f32 {
    let sign = corner * 2 - IVec3::ONE;
    let a = if normal.x == 0 {
        IVec3::X * sign.x
    } else {
        IVec3::Y * sign.y
    };
    let b = if normal.z == 0 {
        IVec3::Z * sign.z
    } else {
        IVec3::Y * sign.y
    };
    let dark = |p| world.get(p).solid() as u8;
    let (s1, s2) = (dark(outside + a), dark(outside + b));
    let cover = if s1 + s2 == 2 {
        3
    } else {
        s1 + s2 + dark(outside + a + b)
    };
    1.0 - 0.085 * f32::from(cover)
}

pub(super) struct ChunkMesh {
    pub packed: Vec<super::packed::Vertex>,
    pub serial: u64,
    pub bounds: [f32; 4],

    pub(super) batches: Vec<Mesh>,
    pub low: f32,
    pub high: f32,
}
fn grass(batch: &mut Mesh, cell: IVec3, biome: Biome) {
    let r = hash(419, cell.x, cell.z);
    let center = cell.as_vec3()
        + vec3(
            0.22 + ((r >> 7) % 56) as f32 / 100.,
            0.,
            0.22 + ((r >> 16) % 56) as f32 / 100.,
        );
    let top = center
        + vec3(
            ((r >> 8) % 21) as f32 * 0.01 - 0.1,
            0.25 + (r % 45) as f32 * 0.008,
            0.03,
        );
    let angle = (r % 314) as f32 * 0.01;
    let tint = if biome == Biome::Steppe {
        Color::new(1., 0.87, 0.62, 1.)
    } else {
        WHITE
    };
    for a in [angle, angle + std::f32::consts::FRAC_PI_2] {
        let side = vec3(a.cos(), 0., a.sin()) * (0.24 + ((r >> 9) % 26) as f32 * 0.01);
        let i = batch.vertices.len() as u16;
        for (pos, uv) in [top - side, top + side, center + side, center - side]
            .into_iter()
            .zip(textures::uv(textures::GRASS_BLADES))
        {
            batch.vertices.push(Vertex::new2(pos, uv, tint));
        }
        batch.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
}
// Adjacent surface cells share each corner, including across chunk borders.
fn water_corner(world: &World, cell: IVec3, corner: IVec3) -> f32 {
    let mut sum = 0;
    let mut count = 0;
    for dx in [-1, 0] {
        for dz in [-1, 0] {
            let column = cell + ivec3(corner.x + dx, 0, corner.z + dz);
            for dy in (-1..=1).rev() {
                let p = column + IVec3::Y * dy;
                if world.get(p).liquid() && !world.get(p + IVec3::Y).liquid() {
                    sum += dy;
                    count += 1;
                    break;
                }
            }
        }
    }
    cell.y as f32 + 0.88 + sum as f32 / count.max(1) as f32
}
fn build(world: &World, cx: i32, cz: i32, atlas: Option<&Texture2D>) -> ChunkMesh {
    let empty = || Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        texture: atlas.cloned(),
    };
    let mut batch = empty();
    let mut meshes = Vec::new();
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    for cell in world.mesh_cells(ivec2(cx, cz)) {
        let block = world.get(cell);
        if block == Block::Air {
            continue;
        }
        low = low.min(cell.y as f32);
        high = high.max(cell.y as f32 + 2.);
        if block == Block::TallGrass {
            if batch.vertices.len() >= 8000 {
                meshes.push(batch);
                batch = empty();
            }
            grass(
                &mut batch,
                cell,
                world.biome(cell.xz()).unwrap_or(Biome::Meadow),
            );
            continue;
        }
        for (face, (normal, corners, light)) in FACES.into_iter().enumerate() {
            let outside = cell + normal;
            let adjacent = world.get(outside);
            if outside.y < world.landscape.bottom()
                || (adjacent.solid()
                    && (!matches!(adjacent, Block::Leaves | Block::OakLeaves)
                        || matches!(block, Block::Leaves | Block::OakLeaves)))
                || (block.liquid()
                    && (adjacent.liquid()
                        || normal == IVec3::NEG_Y
                        || (normal.y == 0
                            && world.get(outside - IVec3::Y).liquid()
                            && !world.get(cell + IVec3::Y).liquid())))
            {
                continue;
            }
            if batch.vertices.len() >= 8000 {
                meshes.push(batch);
                batch = empty();
            }
            let index = batch.vertices.len() as u16;
            let uv = textures::uv(block.tile(normal.y));
            for (corner, uv) in corners.into_iter().zip(uv) {
                let corner = IVec3::from_array(corner);
                let shade = light
                    * if block.liquid() {
                        1.0
                    } else {
                        occlusion(world, outside, normal, corner)
                    };
                let mut position = (cell + corner).as_vec3();
                if block.liquid() && corner.y == 1 && !world.get(cell + IVec3::Y).liquid() {
                    position.y = water_corner(world, cell, corner);
                }
                let mut vertex = Vertex::new2(position, uv, Color::new(shade, shade, shade, 1.0));
                vertex.normal.x = (face + 1) as f32;
                vertex.normal.w = f32::from(block == Block::FreshWater);
                batch.vertices.push(vertex);
            }
            batch
                .indices
                .extend([index, index + 2, index + 1, index, index + 3, index + 2]);
        }
    }
    if !batch.indices.is_empty() {
        meshes.push(batch);
    }
    let packed = if super::gpu::active() {
        super::packed::terrain(&meshes)
    } else {
        Vec::new()
    };
    if super::gpu::active() {
        meshes.clear();
    }
    ChunkMesh {
        packed,
        serial: super::packed::serial(),
        bounds: [
            (cx * CHUNK) as f32,
            (cz * CHUNK) as f32,
            CHUNK as f32,
            world.solid_ceiling(ivec2(cx, cz)) as f32,
        ],
        batches: meshes,
        low,
        high,
    }
}

type Job = (IVec2, u64, World);
struct Worker {
    jobs: std::sync::mpsc::Sender<Job>,
    finished: std::sync::mpsc::Receiver<(IVec2, u64, ChunkMesh)>,
    busy: std::collections::HashSet<IVec2>,
}
impl Worker {
    fn new() -> Self {
        let (jobs, requests) = std::sync::mpsc::channel::<Job>();
        let (results, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for (key, rev, world) in requests {
                let mesh = build(&world, key.x, key.y, None);
                if results.send((key, rev, mesh)).is_err() {
                    break;
                }
            }
        });
        Self {
            jobs,
            finished,
            busy: Default::default(),
        }
    }
}
pub struct Terrain {
    worker: Option<Worker>,
    pub size: i32,
    pub(super) meshes: HashMap<IVec2, ChunkMesh>,
    pub(super) horizon: super::lod::Clipmap,
    pub revision: u64,
    pub identity: u64,
    pub edit_revision: u64,
    stream_ms: f32,
    window: Option<(IVec2, i32)>,
    pending: Vec<IVec2>,
}
impl Terrain {
    pub fn new(world: &World) -> Self {
        Self {
            worker: None,
            size: world.landscape.size(),
            meshes: HashMap::new(),
            horizon: Default::default(),
            identity: super::packed::serial(),
            revision: super::packed::serial(),
            edit_revision: super::packed::serial(),
            stream_ms: 0.,
            window: None,
            pending: Vec::new(),
        }
    }
    pub fn stream(&mut self, world: &mut World, eye: Vec3, distance: i32, atlas: &Texture2D) {
        let center = eye.xz().floor().as_ivec2() / CHUNK;
        let start = Instant::now();
        self.horizon.update(world, eye, distance);
        let radius = (distance.min(160) + CHUNK - 1) / CHUNK + 1;
        if self.window != Some((center, radius)) {
            self.revision = super::packed::serial();
            self.window = Some((center, radius));
            let visible = |k: IVec2| (k - center).length_squared() <= radius * radius;
            self.meshes.retain(|k, _| visible(*k));
            // An extra ring supplies all face and ambient-occlusion samples.
            world.retain_near(center, radius + 1);
            world.load_neighbours(center);
            self.pending.clear();
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    let k = center + ivec2(dx, dz);
                    if visible(k) && world.contains_chunk(k) && !self.meshes.contains_key(&k) {
                        self.pending.push(k);
                    }
                }
            }
            self.pending
                .sort_by_key(|k| std::cmp::Reverse((*k - center).length_squared()));
        }
        if super::gpu::active() {
            let worker = self.worker.get_or_insert_with(Worker::new);
            while let Ok((key, rev, mesh)) = worker.finished.try_recv() {
                worker.busy.remove(&key);
                if (key - center).length_squared() > radius * radius {
                    continue;
                }
                if rev == self.edit_revision {
                    self.meshes.insert(key, mesh);
                    self.revision = super::packed::serial();
                } else {
                    self.pending.push(key);
                }
            }
            while worker.busy.len() < 5 {
                let Some(k) = self.pending.pop() else { break };
                if self.meshes.contains_key(&k) || !worker.busy.insert(k) {
                    continue;
                }
                world.load_neighbours(k);
                worker
                    .jobs
                    .send((k, self.edit_revision, world.mesh_snapshot(k)))
                    .expect("mesh worker");
                if start.elapsed() >= Duration::from_millis(1) {
                    break;
                }
            }
            self.stream_ms = start.elapsed().as_secs_f32() * 1000.;
            return;
        }
        while let Some(k) = self.pending.pop() {
            world.load_neighbours(k);
            self.revision = super::packed::serial();
            self.meshes.insert(k, build(world, k.x, k.y, Some(atlas)));
            if start.elapsed() >= Duration::from_millis(3) {
                break;
            }
        }
        self.stream_ms = start.elapsed().as_secs_f32() * 1000.;
    }
    pub fn settled(&self) -> bool {
        self.pending.is_empty()
            && self.horizon.settled()
            && self.worker.as_ref().is_none_or(|w| w.busy.is_empty())
    }
    pub fn diagnostics(&self) -> Vec<String> {
        vec![
            format!(
                "Чанки {}   очередь {}   LOD {}",
                self.meshes.len(),
                self.pending.len() + self.worker.as_ref().map_or(0, |w| w.busy.len()),
                self.horizon.tiles.len()
            ),
            format!("Генерация и меши CPU   {:0.2} мс", self.stream_ms),
        ]
    }
    pub fn rebuild(&mut self, world: &World, p: IVec3, atlas: &Texture2D) {
        self.edit_revision = super::packed::serial();
        self.revision = super::packed::serial();
        for z in (p.z - 1).div_euclid(CHUNK)..=(p.z + 1) / CHUNK {
            for x in (p.x - 1).div_euclid(CHUNK)..=(p.x + 1) / CHUNK {
                if let Some(mesh) = self.meshes.get_mut(&ivec2(x, z)) {
                    *mesh = build(world, x, z, Some(atlas));
                }
            }
        }
    }
    pub fn draw(&self, eye: Vec3, camera_origin: Vec3, projection_view: Mat4, distance: f32) {
        // Reject a whole column only when its bounding box lies outside a clip plane.
        let rows = projection_view.transpose();
        let planes = [
            rows.w_axis + rows.x_axis,
            rows.w_axis - rows.x_axis,
            rows.w_axis + rows.y_axis,
            rows.w_axis - rows.y_axis,
            rows.w_axis + rows.z_axis,
            rows.w_axis - rows.z_axis,
        ];
        for (&key, meshes) in &self.meshes {
            if meshes.batches.is_empty() {
                continue;
            }
            let origin = (key * CHUNK).as_vec2();
            let half = vec3(CHUNK as f32, meshes.high - meshes.low, CHUNK as f32) * 0.5;
            let margins = planes.map(|p| p.truncate().abs().dot(half));
            let center = vec3(origin.x, meshes.low, origin.y) + half;
            if center.xz().distance_squared(eye.xz()) > (distance + 12.0).powi(2) {
                continue;
            }
            if planes.iter().zip(margins).any(|(plane, margin)| {
                plane.dot((center - camera_origin).extend(1.0)) + margin < 0.0
            }) {
                continue;
            }
            for mesh in &meshes.batches {
                draw_mesh(mesh);
            }
        }
    }
}
