mod generator;
mod legacy;
mod noise;
pub mod ray;
use crate::blocks::Block;
use macroquad::prelude::*;
pub use noise::hash;
use std::collections::BTreeMap;

pub const HEIGHT: i32 = 64;
pub const SEA: i32 = 10;
pub const CHUNK: i32 = 16;
pub const ISLAND_SIZE: i32 = 1024;
pub type Edits = BTreeMap<usize, Block>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landscape {
    Classic,
    Watershed,
}

impl Landscape {
    pub fn size(self) -> i32 {
        match self {
            Self::Classic => legacy::SIZE,
            Self::Watershed => ISLAND_SIZE,
        }
    }
}

struct Chunk {
    origin: IVec2,
    cells: Box<[Block]>,
}
impl Chunk {
    fn new(key: IVec2) -> Self {
        Self {
            origin: key * CHUNK,
            cells: vec![Block::Air; (CHUNK * CHUNK * HEIGHT) as usize].into_boxed_slice(),
        }
    }
    fn index(p: IVec3) -> usize {
        (((p.z % CHUNK) * CHUNK + p.x % CHUNK) * HEIGHT + p.y) as usize
    }
    fn contains(&self, p: IVec3) -> bool {
        let local = p.xz() - self.origin;
        local.min_element() >= 0 && local.max_element() < CHUNK && (0..HEIGHT).contains(&p.y)
    }
    fn get(&self, p: IVec3) -> Block {
        if self.contains(p) {
            self.cells[Self::index(p)]
        } else {
            Block::Air
        }
    }
    fn put(&mut self, p: IVec3, b: Block) {
        if self.contains(p) {
            self.cells[Self::index(p)] = b;
        }
    }
}

pub struct World {
    pub landscape: Landscape,
    seed: u32,
    chunks: Vec<Option<Chunk>>,
    pub edits: Edits,
}

impl World {
    pub fn new(landscape: Landscape, seed: u32, edits: Edits) -> Self {
        let side = landscape.size() / CHUNK;
        Self {
            landscape,
            seed,
            chunks: (0..side * side).map(|_| None).collect(),
            edits,
        }
    }
    pub fn contains_chunk(&self, key: IVec2) -> bool {
        key.min_element() >= 0 && key.max_element() < self.landscape.size() / CHUNK
    }
    fn slot(&self, key: IVec2) -> usize {
        (key.y * (self.landscape.size() / CHUNK) + key.x) as usize
    }
    pub fn load(&mut self, key: IVec2) {
        if !self.contains_chunk(key) {
            return;
        }
        let slot = self.slot(key);
        if self.chunks[slot].is_some() {
            return;
        }
        let mut chunk = Chunk::new(key);
        match self.landscape {
            Landscape::Classic => legacy::populate(&mut chunk, self.seed),
            Landscape::Watershed => generator::populate(&mut chunk, self.seed),
        }
        // Each row of columns is contiguous in the save format, including legacy saves.
        for z in chunk.origin.y..chunk.origin.y + CHUNK {
            let start = self.index(ivec3(chunk.origin.x, 0, z));
            let count = (CHUNK * HEIGHT) as usize;
            let row = (z - chunk.origin.y) as usize * count;
            for (index, &block) in self.edits.range(start..start + count) {
                chunk.cells[row + index - start] = block;
            }
        }
        self.chunks[slot] = Some(chunk);
    }
    pub fn load_neighbours(&mut self, key: IVec2) {
        for z in -1..=1 {
            for x in -1..=1 {
                self.load(key + ivec2(x, z));
            }
        }
    }
    pub fn retain_near(&mut self, center: IVec2, radius: i32) {
        let side = self.landscape.size() / CHUNK;
        for (i, slot) in self.chunks.iter_mut().enumerate() {
            if slot.is_some()
                && (ivec2(i as i32 % side, i as i32 / side) - center)
                    .abs()
                    .max_element()
                    > radius
            {
                *slot = None;
            }
        }
    }
    fn index(&self, p: IVec3) -> usize {
        ((p.z * self.landscape.size() + p.x) * HEIGHT + p.y) as usize
    }
    fn in_bounds(&self, p: IVec3) -> bool {
        p.xz().min_element() >= 0
            && p.xz().max_element() < self.landscape.size()
            && (0..HEIGHT).contains(&p.y)
    }
    pub fn get(&self, p: IVec3) -> Block {
        if !self.in_bounds(p) {
            return Block::Air;
        }
        self.chunks[self.slot(p.xz() / CHUNK)]
            .as_ref()
            .map_or(Block::Air, |c| c.cells[Chunk::index(p)])
    }
    pub fn obstructs(&self, p: IVec3) -> bool {
        p.y < 0
            || p.xz().min_element() < 0
            || p.xz().max_element() >= self.landscape.size()
            || self.chunks[self.slot(p.xz() / CHUNK)].is_none()
            || self.get(p).solid()
    }
    pub fn edit(&mut self, p: IVec3, block: Block) -> bool {
        if !self.in_bounds(p) || p.y == 0 || self.get(p) == block {
            return false;
        }
        let slot = self.slot(p.xz() / CHUNK);
        let Some(chunk) = &mut self.chunks[slot] else {
            return false;
        };
        chunk.put(p, block);
        self.edits.insert(self.index(p), block);
        true
    }
    pub fn start_column(&self) -> IVec2 {
        match self.landscape {
            Landscape::Classic => ivec2(64, 83),
            Landscape::Watershed => generator::start(self.seed),
        }
    }
    pub fn spawn(&self) -> Vec3 {
        let p = self.start_column();
        let y = (0..HEIGHT)
            .rev()
            .find(|y| self.get(ivec3(p.x, *y, p.y)).solid())
            .unwrap_or(0);
        vec3(p.x as f32 + 0.5, y as f32 + 1.002, p.y as f32 + 0.5)
    }
}
