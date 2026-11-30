use std::sync::Arc;
mod generator;
mod geology;
mod legacy;
mod regions;
mod vegetation;
pub use regions::Biome;
mod noise;
pub mod ray;
use crate::blocks::Block;
use macroquad::prelude::*;
pub use noise::hash;
use std::collections::{BTreeMap, HashMap};

pub const HEIGHT: i32 = 64;
pub const SEA: i32 = 10;
pub const CHUNK: i32 = 16;
pub const ISLAND_SIZE: i32 = 1024;
pub type Edits = BTreeMap<u64, Block>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landscape {
    Classic,
    Watershed,
    Continent,
}

impl Landscape {
    pub fn size(self) -> i32 {
        match self {
            Self::Classic => legacy::SIZE,
            Self::Watershed => ISLAND_SIZE,
            Self::Continent => 128_000,
        }
    }
    pub fn bottom(self) -> i32 {
        if self == Self::Continent {
            -512
        } else {
            0
        }
    }
    pub fn top(self) -> i32 {
        if self == Self::Continent {
            1536
        } else {
            HEIGHT - 1
        }
    }
}

#[derive(Clone)]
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

#[derive(Clone)]
enum Resident {
    Old(Chunk),
    Region(regions::Region),
}

pub struct World {
    pub landscape: Landscape,
    seed: u32,
    chunks: HashMap<IVec2, Arc<Resident>>,
    pub edits: Edits,
}
impl World {
    pub fn new(landscape: Landscape, seed: u32, edits: Edits) -> Self {
        Self {
            landscape,
            seed,
            chunks: HashMap::new(),
            edits,
        }
    }
    pub fn contains_chunk(&self, key: IVec2) -> bool {
        key.min_element() >= 0 && key.max_element() < self.landscape.size() / CHUNK
    }
    fn stride(&self) -> u64 {
        (self.landscape.top() - self.landscape.bottom() + 1) as u64
    }
    fn index(&self, p: IVec3) -> u64 {
        (p.z as u64 * self.landscape.size() as u64 + p.x as u64) * self.stride()
            + (p.y - self.landscape.bottom()) as u64
    }
    pub fn load(&mut self, key: IVec2) {
        if !self.contains_chunk(key) || self.chunks.contains_key(&key) {
            return;
        }
        let mut chunk = match self.landscape {
            Landscape::Continent => Resident::Region(regions::Region::new(self.seed, key)),
            old => {
                let mut c = Chunk::new(key);
                if old == Landscape::Classic {
                    legacy::populate(&mut c, self.seed);
                } else {
                    generator::populate(&mut c, self.seed);
                }
                Resident::Old(c)
            }
        };
        let origin = key * CHUNK;
        for z in origin.y..origin.y + CHUNK {
            let start = self.index(ivec3(origin.x, self.landscape.bottom(), z));
            for (&index, &block) in self
                .edits
                .range(start..start + CHUNK as u64 * self.stride())
            {
                let off = index - start;
                let p = ivec3(
                    origin.x + (off / self.stride()) as i32,
                    self.landscape.bottom() + (off % self.stride()) as i32,
                    z,
                );
                match &mut chunk {
                    Resident::Old(c) => c.put(p, block),
                    Resident::Region(c) => {
                        c.edits.insert(p, block);
                    }
                }
            }
        }
        self.chunks.insert(key, Arc::new(chunk));
    }
    pub fn load_neighbours(&mut self, key: IVec2) {
        for z in -1..=1 {
            for x in -1..=1 {
                self.load(key + ivec2(x, z));
            }
        }
    }
    pub fn mesh_snapshot(&self, key: IVec2) -> Self {
        let mut snapshot = Self::new(self.landscape, self.seed, Edits::new());
        for z in -1..=1 {
            for x in -1..=1 {
                let k = key + ivec2(x, z);
                if let Some(c) = self.chunks.get(&k) {
                    snapshot.chunks.insert(k, Arc::clone(c));
                }
            }
        }
        snapshot
    }
    pub fn retain_near(&mut self, center: IVec2, radius: i32) {
        self.chunks
            .retain(|k, _| (*k - center).abs().max_element() <= radius);
    }
    fn in_bounds(&self, p: IVec3) -> bool {
        p.xz().min_element() >= 0
            && p.xz().max_element() < self.landscape.size()
            && (self.landscape.bottom()..=self.landscape.top()).contains(&p.y)
    }
    pub fn get(&self, p: IVec3) -> Block {
        if !self.in_bounds(p) {
            return Block::Air;
        }
        match self.chunks.get(&(p.xz() / CHUNK)).map(Arc::as_ref) {
            Some(Resident::Old(c)) => c.get(p),
            Some(Resident::Region(c)) => c.get(self.seed, p),
            None => Block::Air,
        }
    }
    pub fn obstructs(&self, p: IVec3) -> bool {
        p.y < self.landscape.bottom()
            || p.xz().min_element() < 0
            || p.xz().max_element() >= self.landscape.size()
            || !self.chunks.contains_key(&(p.xz() / CHUNK))
            || self.get(p).solid()
    }
    pub fn edit(&mut self, p: IVec3, block: Block) -> bool {
        if !self.in_bounds(p)
            || (p.y == self.landscape.bottom() && self.landscape != Landscape::Continent)
            || self.get(p) == block
        {
            return false;
        }
        match self.chunks.get_mut(&(p.xz() / CHUNK)).map(Arc::make_mut) {
            Some(Resident::Old(c)) => c.put(p, block),
            Some(Resident::Region(c)) => {
                c.edits.insert(p, block);
            }
            None => return false,
        }
        self.edits.insert(self.index(p), block);
        let above = p + IVec3::Y;
        if !matches!(block, Block::Grass | Block::Dirt | Block::Moss)
            && self.get(above) == Block::TallGrass
        {
            self.edit(above, Block::Air);
        }
        true
    }
    fn region(&self, p: IVec2) -> Option<&regions::Region> {
        if p.min_element() < 0 {
            return None;
        }
        match self.chunks.get(&(p / CHUNK)).map(Arc::as_ref) {
            Some(Resident::Region(c)) => Some(c),
            _ => None,
        }
    }
    pub fn biome(&self, p: IVec2) -> Option<Biome> {
        self.region(p).map(|r| r.column(p).biome)
    }
    pub fn tree_anchor(&self, gx: i32, gz: i32) -> Option<(IVec3, i32, bool, u32)> {
        if self.landscape != Landscape::Continent {
            return None;
        }
        vegetation::anchor(self.seed, gx, gz, self.start_column())
    }
    pub fn overview(&self, p: IVec2) -> (i32, Block) {
        if p.min_element() < 0 || p.max_element() >= self.landscape.size() {
            return (SEA, Block::Water);
        }
        match self.landscape {
            Landscape::Continent => {
                let c = regions::Column::at(self.seed, p.x, p.y);
                (
                    c.level,
                    if c.level > c.bed {
                        if c.level == SEA {
                            Block::Water
                        } else {
                            Block::FreshWater
                        }
                    } else {
                        c.surface
                    },
                )
            }
            Landscape::Classic => legacy::overview(self.seed, p.x, p.y),
            Landscape::Watershed => generator::overview(self.seed, p.x, p.y),
        }
    }
    pub fn solid_ceiling(&self, key: IVec2) -> i32 {
        let Some(Resident::Region(r)) = self.chunks.get(&key).map(Arc::as_ref) else {
            return self.landscape.bottom();
        };
        let origin = key * CHUNK;
        let bed = (0..CHUNK * CHUNK)
            .map(|i| r.column(origin + ivec2(i % CHUNK, i / CHUNK)).bed)
            .min()
            .unwrap();
        r.edits
            .iter()
            .filter(|(_, b)| !b.solid())
            .map(|(p, _)| p.y - 1)
            .fold(bed, i32::min)
            + 1
    }
    pub fn start_basis(&self) -> Mat2 {
        match self.landscape {
            Landscape::Continent => regions::start_basis(self.seed),
            _ => Mat2::IDENTITY,
        }
    }
    pub fn start_column(&self) -> IVec2 {
        match self.landscape {
            Landscape::Classic => ivec2(64, 83),
            Landscape::Watershed => generator::start(self.seed),
            Landscape::Continent => regions::start(self.seed),
        }
    }
    pub fn spawn(&self) -> Vec3 {
        let p = self.start_column();
        let y = (self.landscape.bottom()..=self.landscape.top())
            .rev()
            .find(|&y| self.get(ivec3(p.x, y, p.y)).solid())
            .unwrap_or(self.landscape.bottom());
        vec3(p.x as f32 + 0.5, y as f32 + 1.002, p.y as f32 + 0.5)
    }
    // Only a surface skin, vegetation and the neighbours of edited cells can be exposed.
    // This also finds shaft walls far below the surface and isolated builds at the ceiling.
    pub fn mesh_cells(&self, key: IVec2) -> Vec<IVec3> {
        let origin = key * CHUNK;
        let mut cells = Vec::new();
        if let Some(Resident::Region(r)) = self.chunks.get(&key).map(Arc::as_ref) {
            let mut extra = std::collections::HashSet::new();
            for dz in -1..=1 {
                for dx in -1..=1 {
                    if let Some(Resident::Region(near)) =
                        self.chunks.get(&(key + ivec2(dx, dz))).map(Arc::as_ref)
                    {
                        for edit in near.edits.keys() {
                            for offset in [
                                IVec3::ZERO,
                                IVec3::X,
                                IVec3::NEG_X,
                                IVec3::Z,
                                IVec3::NEG_Z,
                                IVec3::Y,
                                IVec3::NEG_Y,
                            ] {
                                let p = *edit + offset;
                                if self.in_bounds(p) && p.xz() / CHUNK == key {
                                    extra.insert(p);
                                }
                            }
                        }
                    }
                }
            }
            for z in origin.y..origin.y + CHUNK {
                for x in origin.x..origin.x + CHUNK {
                    let p = ivec2(x, z);
                    let c = r.column(p);
                    let mut low = c.bed;
                    let mut water_from = c.level;
                    for d in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                        if let Some(nb) = self.region(p + d) {
                            let neighbor = nb.column(p + d);
                            low = low.min(neighbor.bed);
                            water_from = water_from.min(neighbor.level + 1);
                        } else {
                            water_from = c.bed + 1;
                        }
                    }
                    // Keep the seabed and exposed water, skipping the interior of the water column.
                    for y in (low..=c.bed).chain(water_from.max(c.bed + 1)..=c.level) {
                        let v = ivec3(x, y, z);
                        cells.push(v);
                        extra.remove(&v);
                    }
                }
            }
            for &p in r.objects.keys() {
                cells.push(p);
                extra.remove(&p);
            }
            cells.extend(extra);
        } else {
            for z in origin.y..origin.y + CHUNK {
                for x in origin.x..origin.x + CHUNK {
                    for y in 0..HEIGHT {
                        cells.push(ivec3(x, y, z));
                    }
                }
            }
        }
        cells
    }
}
