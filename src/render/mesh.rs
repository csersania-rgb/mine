use crate::{
    blocks::Block,
    textures,
    world::{World, CHUNK, HEIGHT, SIDE},
};
use macroquad::prelude::*;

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
                        || (block == Block::Water
                            && (adjacent == Block::Water || normal != IVec3::Y))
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
                            * if block == Block::Water {
                                1.0
                            } else {
                                occlusion(world, outside, normal, corner)
                            };
                        let mut position = (cell + corner).as_vec3();
                        if block == Block::Water {
                            position.y -= 0.12;
                        }
                        batch.vertices.push(Vertex::new2(
                            position,
                            uv,
                            Color::new(shade, shade, shade, 1.0),
                        ));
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
    chunks: Vec<Vec<Mesh>>,
}
impl Terrain {
    pub fn new(world: &World, atlas: &Texture2D) -> Self {
        let chunks = (0..SIDE * SIDE)
            .map(|i| build(world, i % SIDE, i / SIDE, atlas))
            .collect();
        Self { chunks }
    }
    pub fn rebuild(&mut self, world: &World, p: IVec3, atlas: &Texture2D) {
        // Corner lighting samples across chunk boundaries too.
        let limit = SIDE * CHUNK - 1;
        for z in (p.z - 1).max(0) / CHUNK..=(p.z + 1).min(limit) / CHUNK {
            for x in (p.x - 1).max(0) / CHUNK..=(p.x + 1).min(limit) / CHUNK {
                self.chunks[(z * SIDE + x) as usize] = build(world, x, z, atlas);
            }
        }
    }
    pub fn draw(&self, eye: Vec3, forward: Vec3, distance: f32) {
        for (i, meshes) in self.chunks.iter().enumerate() {
            let center = vec2(
                ((i as i32 % SIDE) * CHUNK + CHUNK / 2) as f32,
                ((i as i32 / SIDE) * CHUNK + CHUNK / 2) as f32,
            );
            let delta = center - eye.xz();
            if delta.length() > distance + 12.0
                || (forward.y.abs() < 0.6 && delta.dot(forward.xz()) < -26.0)
            {
                continue;
            }
            for m in meshes {
                draw_mesh(m);
            }
        }
    }
}
