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
    let dark = |p| world.get(p).full_cube() as u8;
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
    pub outer: usize,
    pub ground: usize,
    pub generated_trees: bool,
    pub serial: u64,
    pub bounds: [f32; 4],

    pub(super) batches: Vec<Mesh>,
    pub low: f32,
    pub high: f32,
}
fn grass(batch: &mut Mesh, cell: IVec3, biome: Biome, style: u8, undergrowth: bool) {
    let r = if style == 0 {
        hash(419, cell.x, cell.z)
    } else {
        hash(419, style as i32, 51)
    };
    let center = cell.as_vec3()
        + vec3(
            0.22 + ((r >> 7) % 56) as f32 / 100.,
            0.,
            0.22 + ((r >> 16) % 56) as f32 / 100.,
        );
    let uv = textures::uv(textures::GRASS_BLADES);
    for j in 0..if undergrowth { 2 } else { 3 } {
        let h = hash(r, j, 7);
        let angle = (r % 628) as f32 * 0.01 + j as f32 * 2.09;
        let radial = vec3(angle.cos(), 0., angle.sin());
        let side = radial.cross(Vec3::Y) * (0.32 + (h % 20) as f32 * 0.007);
        let base = center + radial * (0.18 + (h % 19) as f32 * 0.009);
        let tip = base
            + radial * 0.12
            + Vec3::Y
                * (if undergrowth { 0.16 } else { 0.36 }
                    + (h % 31) as f32 * if undergrowth { 0.005 } else { 0.011 });
        let tint = if biome == Biome::Steppe {
            Color::new(1., 0.86, 0.63, 1.)
        } else {
            WHITE
        };
        let i = batch.vertices.len() as u16;
        for (pos, uv) in [tip - side, tip + side, base + side, base - side]
            .into_iter()
            .zip(uv)
        {
            let mut v = Vertex::new2(pos, uv, tint);
            v.normal.y = 128.; // omit subpixel blades from the distant native draw
            batch.vertices.push(v);
        }
        batch.indices.extend([i, i + 2, i + 1, i, i + 3, i + 2]);
    }
}
// Adjacent surface cells share each corner, including across chunk borders.
fn water_corner(world: &World, corner: IVec3) -> (f32, u32) {
    let mut depth = 0.;
    let mut flow = Vec2::ZERO;
    let mut foam = false;
    let mut sum = 0;
    let mut count = 0;
    for dx in [-1, 0] {
        for dz in [-1, 0] {
            let column = corner + ivec3(dx, 0, dz);
            let bank = world.get(column);
            foam |= bank.full_cube()
                && !matches!(
                    bank,
                    Block::Sand | Block::Clay | Block::Silt | Block::Grass | Block::Dirt
                );
            for dy in (-1..=1).rev() {
                let p = column + IVec3::Y * dy;
                if world.get(p).liquid() && !world.get(p + IVec3::Y).liquid() {
                    let (d, velocity) = world.water_profile(p);
                    depth += d;
                    flow += velocity;
                    foam |= dy < 0 && velocity.length_squared() > 0.1;
                    sum += dy;
                    count += 1;
                    break;
                }
            }
        }
    }
    let n = count.max(1) as f32;
    let packed = u32::from_le_bytes([
        (8. * depth / n).min(255.) as u8,
        (128. + 126. * flow.x / n) as u8,
        (128. + 126. * flow.y / n) as u8,
        if foam { 255 } else { 0 },
    ]);
    (corner.y as f32 + 0.88 + sum as f32 / n, packed)
}
fn build(world: &World, cx: i32, cz: i32, atlas: Option<&Texture2D>) -> ChunkMesh {
    let empty = || Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        texture: atlas.cloned(),
    };
    let mut batch = empty();
    let mut meshes = Vec::new();
    let mut water_vertices = HashMap::new();
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    let generated_trees = world.generated_trees(ivec2(cx, cz));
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
                world.appearance(cell),
                false,
            );
            continue;
        }
        if block == Block::Grass
            && world.get(cell + IVec3::Y) == Block::Air
            && hash(world.seed() ^ 640, cell.x, cell.z) % 100 < 68
        {
            grass(
                &mut batch,
                cell + IVec3::Y,
                world.biome(cell.xz()).unwrap_or(Biome::Meadow),
                0,
                true,
            );
        }
        let detail = world.detail_bounds(cell, block);
        let appearance = world.appearance(cell);
        let leaf = matches!(block, Block::Leaves | Block::OakLeaves);
        let climate = world.climate(cell.xz());
        let water_surface = block.liquid() && !world.get(cell + IVec3::Y).liquid();
        for (face, (normal, corners, light)) in FACES.into_iter().enumerate() {
            let outside = cell + normal;
            let adjacent = world.get(outside);
            if outside.y < world.landscape.bottom()
                || (detail.is_none()
                    && adjacent.full_cube()
                    // Terrain faces must survive when neighbouring logs switch to LOD.
                    && (block.is_log() || !adjacent.is_log())
                    && (!matches!(adjacent, Block::Leaves | Block::OakLeaves)
                        || (!world.detailed_leaves
                            && matches!(block, Block::Leaves | Block::OakLeaves))))
                || (block.liquid() && (adjacent.liquid() || normal == IVec3::NEG_Y))
            {
                continue;
            }
            if batch.vertices.len() >= 8000 {
                meshes.push(batch);
                batch = empty();
            }
            let index = batch.vertices.len() as u16;
            let internal = leaf && matches!(adjacent, Block::Leaves | Block::OakLeaves);
            if internal {
                // A sparse inner shell gives depth through the gaps in the crown.
                // Fully enclosed leaves have no visible silhouette.
                if face % 2 == 1
                    || !hash(713, cell.x + cell.y, cell.z).is_multiple_of(4)
                    || ![
                        IVec3::X,
                        IVec3::NEG_X,
                        IVec3::Y,
                        IVec3::NEG_Y,
                        IVec3::Z,
                        IVec3::NEG_Z,
                    ]
                    .into_iter()
                    .any(|d| !world.get(cell + d).solid())
                {
                    continue;
                }
            }
            let mut tile = block.face_tile(normal);
            if tile == 0 && appearance >= 8 {
                tile = 58 + (appearance as usize / 4 - 2) % 2;
            }
            let uv = textures::uv(tile);
            let directions = [
                IVec3::from_array(corners[1]) - IVec3::from_array(corners[0]),
                IVec3::from_array(corners[3]) - IVec3::from_array(corners[0]),
            ];
            let log_axis = match block {
                Block::LogX | Block::BirchX => Some(IVec3::X),
                Block::LogZ | Block::BirchZ => Some(IVec3::Z),
                _ => None,
            };
            let rotation = if let Some(axis) = log_axis {
                u8::from(directions[0].abs() == axis)
            } else if normal.y == 0 || detail.is_some() {
                0
            } else {
                appearance % 4
            };
            let mut neighbours = 0u32;
            if !leaf && !block.liquid() && detail.is_none() {
                for (i, d) in [-directions[0], directions[0], -directions[1], directions[1]]
                    .into_iter()
                    .enumerate()
                {
                    let nb = world.get(cell + d);
                    if nb.full_cube()
                        && nb != block
                        && !matches!(nb, Block::Leaves | Block::OakLeaves)
                        && !(d.y != 0 && (block == Block::Grass || nb == Block::Grass))
                        && !world.get(cell + d + normal).full_cube()
                    {
                        neighbours |= ((1 + nb.face_tile(normal)) as u32) << (8 * i);
                    }
                }
            }
            for (corner, uv) in corners.into_iter().zip(uv) {
                let corner = IVec3::from_array(corner);
                let shade = light
                    * if block.liquid() || leaf {
                        1.0
                    } else {
                        occlusion(world, outside, normal, corner)
                    };
                let mut position = (cell + corner).as_vec3();
                if leaf && world.detailed_leaves {
                    // Shared lattice corners keep adjacent boughs watertight. A crown's
                    // surface now inclines and breaks up the cube outline in sunlight.
                    let p = cell + corner;
                    let bits = hash(world.seed() ^ ((p.y as u32).wrapping_mul(313)), p.x, p.z);
                    let shift = |k: u32| (((bits >> k) & 255) as f32 / 255. - 0.5) * 0.55;
                    position += vec3(shift(0), shift(8), shift(16));
                }
                if let Some((lo, hi)) = detail {
                    position = lo + (hi - lo) * corner.as_vec3();
                }
                let mut attributes = neighbours;
                if water_surface {
                    let key = cell + ivec3(corner.x, 0, corner.z);
                    let (height, profile) = *water_vertices
                        .entry(key)
                        .or_insert_with(|| water_corner(world, key));
                    attributes = profile;
                    if corner.y == 1 {
                        position.y = height;
                    }
                }
                let tint = textures::climate_tint(tile, climate);
                let mut vertex = Vertex::new2(
                    position,
                    uv,
                    Color::new(shade * tint.x, shade * tint.y, shade * tint.z, 1.),
                );
                vertex.normal.x = if detail.is_some() {
                    0.
                } else {
                    (face + 1) as f32
                };
                vertex.normal.y = (rotation * 16 + if internal { 128 } else { 0 }) as f32;
                if generated_trees
                    && (leaf
                        || detail.is_some()
                        || matches!(block.inventory_block(), Block::Log | Block::BirchLog))
                {
                    vertex.normal.y += 64.;
                }
                vertex.normal.z = f32::from_bits(attributes);
                vertex.normal.w = f32::from(block == Block::FreshWater);
                batch.vertices.push(vertex);
            }
            batch
                .indices
                .extend([index, index + 2, index + 1, index, index + 3, index + 2]);
            if leaf
                && world.detailed_leaves
                && adjacent == Block::Air
                && !internal
                && hash(379 + face as u32, cell.x + cell.y, cell.z).is_multiple_of(3)
            {
                let n = normal.as_vec3();
                let origin = cell.as_vec3() + Vec3::splat(0.5) + n * 0.38;
                let side = directions[0].as_vec3() * 0.46;
                let rise = directions[1].as_vec3() * 0.29;
                let tip = origin + n * 0.48 - Vec3::Y * 0.18;
                let first = batch.vertices.len() as u16;
                for (pos, uv) in [
                    origin - side - rise,
                    origin + side - rise,
                    tip + side + rise,
                    tip - side + rise,
                ]
                .into_iter()
                .zip(uv)
                {
                    let mut v = Vertex::new2(pos, uv, WHITE);
                    v.normal.y = 128.;
                    batch.vertices.push(v);
                }
                batch
                    .indices
                    .extend([first, first + 2, first + 1, first, first + 3, first + 2]);
            }
        }
    }
    if !batch.indices.is_empty() {
        meshes.push(batch);
    }
    let mut packed = if super::gpu::active() {
        super::packed::terrain(&meshes)
    } else {
        Vec::new()
    };
    if super::gpu::active() {
        meshes.clear();
    }
    // Keep coplanar internal foliage separate so distant subpixel openings cost no draw work.
    let mut inside = Vec::new();
    packed.retain(|v| {
        if v.0[2] >> 31 != 0 {
            inside.push(*v);
            false
        } else {
            true
        }
    });
    let mut canopy = Vec::new();
    packed.retain(|v| {
        if v.0[2] & (1 << 30) != 0 {
            canopy.push(*v);
            false
        } else {
            true
        }
    });
    let ground = packed.len();
    packed.extend(canopy);
    let outer = packed.len();
    packed.extend(inside);
    ChunkMesh {
        outer,
        ground,
        generated_trees,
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
    stale: std::collections::HashSet<IVec2>,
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
            stale: Default::default(),
        }
    }
    pub fn configure(&mut self, w: &mut World, s: &crate::settings::Settings) {
        w.near = s.near_distance();
        if w.detailed_leaves != s.detailed_leaves {
            w.detailed_leaves = s.detailed_leaves;
            self.window = None;
            self.stale.extend(self.meshes.keys());
            self.edit_revision = super::packed::serial();
        }
    }
    pub fn stream(&mut self, world: &mut World, eye: Vec3, distance: i32, atlas: &Texture2D) {
        let center = eye.xz().floor().as_ivec2() / CHUNK;
        let start = Instant::now();
        self.horizon.update(world, eye, distance);
        let radius = (distance.min(world.near + 24) + CHUNK - 1) / CHUNK + 1;
        if self.window != Some((center, radius)) {
            self.revision = super::packed::serial();
            self.window = Some((center, radius));
            let visible = |k: IVec2| (k - center).length_squared() <= radius * radius;
            self.meshes.retain(|k, _| visible(*k));
            self.stale.retain(|k| visible(*k));
            // An extra ring supplies all face and ambient-occlusion samples.
            world.retain_near(center, radius + 1);
            world.load_neighbours(center);
            self.pending.clear();
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    let k = center + ivec2(dx, dz);
                    if visible(k)
                        && world.contains_chunk(k)
                        && (!self.meshes.contains_key(&k) || self.stale.contains(&k))
                    {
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
                    self.stale.remove(&key);
                    self.revision = super::packed::serial();
                } else {
                    self.pending.push(key);
                }
            }
            while worker.busy.len() < 5 {
                let Some(k) = self.pending.pop() else { break };
                if (self.meshes.contains_key(&k) && !self.stale.contains(&k))
                    || !worker.busy.insert(k)
                {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Landscape;

    #[test]
    fn forest_keeps_upright_stems_birch_bark_and_ground_beneath_trunks() {
        let mut world = World::new(Landscape::Mainland, 41729, Default::default());
        let centre = world.start_column() / 8;
        let mut birches = 0;
        let mut details = std::collections::HashSet::new();
        for z in centre.y - 28..centre.y + 28 {
            for x in centre.x - 28..centre.x + 28 {
                let Some((feet, height, pine, r)) = world.tree_anchor(x, z) else {
                    continue;
                };
                if Block::tree_bark(pine, r) != Block::BirchLog {
                    continue;
                }
                let chunk = feet.xz() / CHUNK;
                world.load_neighbours(chunk);
                for y in 0..height {
                    assert_eq!(world.get(feet + IVec3::Y * y), Block::BirchLog);
                }
                for d in [IVec3::X, IVec3::NEG_Z, IVec3::NEG_X, IVec3::Z] {
                    for dy in -1..=6 {
                        let b = world.get(feet + d + IVec3::Y * dy);
                        if b.wood_detail().is_some() && b.tile(0) == Block::BirchLog.tile(0) {
                            details.insert(b);
                        }
                    }
                }
                if birches == 0 {
                    let mesh = build(&world, chunk.x, chunk.y, None);
                    assert!(
                        mesh.batches
                            .iter()
                            .flat_map(|m| m.vertices.as_chunks::<4>().0)
                            .any(|q| q[0].normal.x == 1.
                                && q[0].position == feet.as_vec3()
                                && q[2].position == feet.as_vec3() + vec3(1., 0., 1.)),
                        "missing ground face under {feet:?}"
                    );
                }
                birches += 1;
                if details.len() == 6 && birches >= 8 {
                    return;
                }
            }
        }
        panic!("only found {birches} birches and {details:?}");
    }
}
