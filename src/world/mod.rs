mod generator;
pub mod ray;
use crate::blocks::Block;
pub use generator::hash;
use macroquad::prelude::*;
use std::collections::BTreeMap;

pub const SIZE: i32 = 128;
pub const HEIGHT: i32 = 64;
pub const SEA: i32 = 10;
pub const CHUNK: i32 = 16;
pub const SIDE: i32 = SIZE / CHUNK;
pub type Edits = BTreeMap<usize, Block>;

pub struct World {
    blocks: Vec<Block>,
    pub edits: Edits,
}

impl World {
    pub fn generate(seed: u32, edits: Edits) -> Self {
        let mut world = Self {
            blocks: vec![Block::Air; (SIZE * SIZE * HEIGHT) as usize],
            edits,
        };
        generator::populate(&mut world, seed);
        for (&index, &block) in &world.edits {
            if let Some(cell) = world.blocks.get_mut(index) {
                *cell = block;
            }
        }
        world
    }

    pub fn contains(p: IVec3) -> bool {
        (0..SIZE).contains(&p.x) && (0..SIZE).contains(&p.z) && (0..HEIGHT).contains(&p.y)
    }

    fn index(p: IVec3) -> usize {
        ((p.z * SIZE + p.x) * HEIGHT + p.y) as usize
    }

    fn put(&mut self, p: IVec3, block: Block) {
        self.blocks[Self::index(p)] = block;
    }

    pub fn get(&self, p: IVec3) -> Block {
        if Self::contains(p) {
            self.blocks[Self::index(p)]
        } else {
            Block::Air
        }
    }

    pub fn obstructs(&self, p: IVec3) -> bool {
        p.y < 0 || !(0..SIZE).contains(&p.x) || !(0..SIZE).contains(&p.z) || self.get(p).solid()
    }

    pub fn edit(&mut self, p: IVec3, block: Block) -> bool {
        if !Self::contains(p) || p.y == 0 || self.get(p) == block {
            return false;
        }
        self.put(p, block);
        self.edits.insert(Self::index(p), block);
        true
    }

    pub fn spawn(&self) -> Vec3 {
        let (x, z) = (64, 83);
        let y = (0..HEIGHT)
            .rev()
            .find(|y| self.get(ivec3(x, *y, z)).solid())
            .unwrap_or(0);
        vec3(x as f32 + 0.5, y as f32 + 1.002, z as f32 + 0.5)
    }
}
