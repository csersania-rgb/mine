use crate::{
    blocks::Block,
    textures,
    world::{World, CHUNK, HEIGHT},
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

fn build(world: &World, cx: i32, cz: i32, atlas: &Texture2D) -> Vec<Mesh> {
    let empty = || Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        texture: Some(atlas.clone()),
    };
    let mut batch = empty();
    let mut meshes = Vec::new();
    for z in cz * CHUNK..(cz + 1) * CHUNK {
        for x in cx * CHUNK..(cx + 1) * CHUNK {
            for y in 0..HEIGHT {
                let cell = ivec3(x, y, z);
                let block = world.get(cell);
                if block == Block::Air {
                    continue;
                }
                for (normal, corners, light) in FACES {
                    let outside = cell + normal;
                    let adjacent = world.get(outside);
                    if outside.y < 0
                        || adjacent.solid()
                        || (block.liquid() && (adjacent.liquid() || normal == IVec3::NEG_Y))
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
                        if block.liquid() {
                            // Side faces overlap the lower sheet at a one-block cascade.
                            position.y -= 0.12;
                        }
                        let mut vertex =
                            Vertex::new2(position, uv, Color::new(shade, shade, shade, 1.0));
                        vertex.normal.w = f32::from(block == Block::FreshWater);
                        batch.vertices.push(vertex);
                    }
                    batch.indices.extend([
                        index,
                        index + 2,
                        index + 1,
                        index,
                        index + 3,
                        index + 2,
                    ]);
                }
            }
        }
    }
    if !batch.indices.is_empty() {
        meshes.push(batch);
    }
    meshes
}

pub struct Terrain {
    pub size: i32,
    meshes: HashMap<IVec2, Vec<Mesh>>,
    window: Option<(IVec2, i32)>,
    pending: Vec<IVec2>,
}
impl Terrain {
    pub fn new(world: &World) -> Self {
        Self {
            size: world.landscape.size(),
            meshes: HashMap::new(),
            window: None,
            pending: Vec::new(),
        }
    }
    pub fn stream(&mut self, world: &mut World, eye: Vec3, distance: i32, atlas: &Texture2D) {
        let center = eye.xz().floor().as_ivec2() / CHUNK;
        let radius = (distance + CHUNK - 1) / CHUNK + 1;
        if self.window != Some((center, radius)) {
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
        let start = Instant::now();
        while let Some(k) = self.pending.pop() {
            world.load_neighbours(k);
            self.meshes.insert(k, build(world, k.x, k.y, atlas));
            if start.elapsed() >= Duration::from_millis(3) {
                break;
            }
        }
    }
    pub fn rebuild(&mut self, world: &World, p: IVec3, atlas: &Texture2D) {
        for z in (p.z - 1).div_euclid(CHUNK)..=(p.z + 1) / CHUNK {
            for x in (p.x - 1).div_euclid(CHUNK)..=(p.x + 1) / CHUNK {
                if let Some(mesh) = self.meshes.get_mut(&ivec2(x, z)) {
                    *mesh = build(world, x, z, atlas);
                }
            }
        }
    }
    pub fn draw(&self, eye: Vec3, projection_view: Mat4, distance: f32) {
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
        let half = vec3(CHUNK as f32, HEIGHT as f32, CHUNK as f32) * 0.5;
        let margins = planes.map(|plane| plane.truncate().abs().dot(half));
        for (&key, meshes) in &self.meshes {
            let origin = (key * CHUNK).as_vec2();
            let center = vec3(origin.x, 0.0, origin.y) + half;
            if center.xz().distance_squared(eye.xz()) > (distance + 12.0).powi(2) {
                continue;
            }
            if planes
                .iter()
                .zip(margins)
                .any(|(plane, margin)| plane.dot(center.extend(1.0)) + margin < 0.0)
            {
                continue;
            }
            for mesh in meshes {
                draw_mesh(mesh);
            }
        }
    }
}
