use std::sync::Arc;
mod fluids;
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
pub type Edits = Arc<BTreeMap<u64, Block>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landscape {
    Classic,
    Watershed,
    Continent,
    MainlandV4,
    MainlandV5,
    MainlandV6,
    MainlandV7,
    Mainland,
}

impl Landscape {
    pub(super) fn revised_biomes(self) -> bool {
        matches!(
            self,
            Self::MainlandV5 | Self::MainlandV6 | Self::MainlandV7 | Self::Mainland
        )
    }
    pub fn size(self) -> i32 {
        match self {
            Self::Classic => legacy::SIZE,
            Self::Watershed => ISLAND_SIZE,
            Self::Continent
            | Self::MainlandV4
            | Self::MainlandV5
            | Self::MainlandV6
            | Self::MainlandV7
            | Self::Mainland => 128_000,
        }
    }
    pub fn bottom(self) -> i32 {
        if matches!(
            self,
            Self::Continent
                | Self::MainlandV4
                | Self::MainlandV5
                | Self::MainlandV6
                | Self::MainlandV7
                | Self::Mainland
        ) {
            -512
        } else {
            0
        }
    }
    pub fn top(self) -> i32 {
        if matches!(
            self,
            Self::Continent
                | Self::MainlandV4
                | Self::MainlandV5
                | Self::MainlandV6
                | Self::MainlandV7
                | Self::Mainland
        ) {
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
    pub facing: Arc<BTreeMap<u64, u8>>,
    pub time: u16,
    pub clock_fraction: f32,
    pub detailed_leaves: bool,
    pub near: i32,
    chunks: HashMap<IVec2, Arc<Resident>>,
    pub edits: Edits,
    pub flow_levels: Arc<BTreeMap<u64, u8>>,
    water_queue: fluids::WaterQueue,
}
impl World {
    pub fn seed(&self) -> u32 {
        self.seed
    }
    pub fn new(landscape: Landscape, seed: u32, edits: Edits) -> Self {
        Self {
            landscape,
            seed,
            time: 6000,
            clock_fraction: 0.,
            near: 192,
            detailed_leaves: true,
            facing: Arc::default(),
            chunks: HashMap::new(),
            flow_levels: Default::default(),
            water_queue: Default::default(),
            edits,
        }
    }
    pub fn light_time(&self) -> f32 {
        self.time as f32 + self.clock_fraction
    }
    pub fn contains_chunk(&self, key: IVec2) -> bool {
        key.min_element() >= 0 && key.max_element() < self.landscape.size() / CHUNK
    }
    fn stride(&self) -> u64 {
        (self.landscape.top() - self.landscape.bottom() + 1) as u64
    }
    pub fn set_facing(&mut self, p: IVec3, yaw: f32) {
        let direction = (yaw / std::f32::consts::FRAC_PI_2).round() as i32;
        let variant = macroquad::rand::gen_range(0, 3) as u8;
        let key = self.index(p);
        Arc::make_mut(&mut self.facing)
            .insert(key, 4 + direction.rem_euclid(4) as u8 + 4 * variant);
    }
    pub fn appearance(&self, p: IVec3) -> u8 {
        self.facing.get(&self.index(p)).copied().unwrap_or(0)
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
            Landscape::Continent
            | Landscape::MainlandV5
            | Landscape::MainlandV6
            | Landscape::MainlandV4
            | Landscape::MainlandV7
            | Landscape::Mainland => {
                Resident::Region(regions::Region::new(self.seed, key, self.landscape))
            }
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
                self.water_queue.wake(p);
                match &mut chunk {
                    Resident::Old(c) => c.put(p, block),
                    Resident::Region(c) => {
                        c.edits.insert(p, block);
                    }
                }
            }
        }
        self.chunks.insert(key, Arc::new(chunk));
        self.water_queue.loaded(key);
    }
    pub fn load_neighbours(&mut self, key: IVec2) {
        for z in -1..=1 {
            for x in -1..=1 {
                self.load(key + ivec2(x, z));
            }
        }
    }
    pub fn edited_chunks(&self) -> impl Iterator<Item = IVec2> + '_ {
        let size = self.landscape.size() as u64;
        self.edits.keys().filter_map(move |index| {
            let column = index / self.stride();
            (column < size * size)
                .then(|| ivec2((column % size) as i32, (column / size) as i32) / CHUNK)
        })
    }
    pub fn removed(&self, cell: IVec3) -> bool {
        self.in_bounds(cell) && self.edits.get(&self.index(cell)) == Some(&Block::Air)
    }
    pub fn mesh_snapshot(&self, key: IVec2) -> Self {
        let mut snapshot = Self::new(self.landscape, self.seed, Edits::default());
        for z in -1..=1 {
            for x in -1..=1 {
                let k = key + ivec2(x, z);
                if let Some(c) = self.chunks.get(&k) {
                    snapshot.chunks.insert(k, Arc::clone(c));
                }
            }
        }
        // Workers can generate absent neighbours after the edited area has been unloaded.
        if !self.edits.is_empty() {
            let size = self.landscape.size();
            let lo = ((key - IVec2::ONE) * CHUNK).clamp(IVec2::ZERO, IVec2::splat(size));
            let hi = ((key + IVec2::splat(2)) * CHUNK).clamp(IVec2::ZERO, IVec2::splat(size));
            for z in lo.y..hi.y {
                let start = self.index(ivec3(lo.x, self.landscape.bottom(), z));
                let end = start + (hi.x - lo.x) as u64 * self.stride();
                Arc::make_mut(&mut snapshot.edits)
                    .extend(self.edits.range(start..end).map(|(&k, &v)| (k, v)));
            }
        }
        snapshot.flow_levels = self.flow_levels.clone();
        snapshot.facing = self.facing.clone();
        snapshot.detailed_leaves = self.detailed_leaves;
        snapshot
    }
    pub fn retain_near(&mut self, center: IVec2, radius: i32) {
        self.chunks
            .retain(|k, _| (*k - center).abs().max_element() <= radius);
    }
    pub fn in_bounds(&self, p: IVec3) -> bool {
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
    /// Axis-aligned piece attached to the closest trunk, including trunks one step up a slope.
    pub fn detail_bounds(&self, cell: IVec3, block: Block) -> Option<(Vec3, Vec3)> {
        let (root, width) = block.wood_detail()?;
        let dirs = [IVec3::Z, IVec3::X, IVec3::NEG_Z, IVec3::NEG_X];
        let style = self.appearance(cell);
        let dir = if style == 0 {
            [0, 1, -1]
                .into_iter()
                .flat_map(|dy| dirs.into_iter().map(move |d| (dy, d)))
                .find(|(dy, d)| {
                    matches!(
                        self.get(cell + *d + IVec3::Y * *dy),
                        Block::Log | Block::BirchLog
                    )
                })
                .map_or(IVec3::Z, |(_, d)| d)
        } else {
            dirs[(style % 4) as usize]
        };
        let length = if root {
            0.58 + width * 0.75
        } else {
            width * 1.25
        };
        let mut middle = Vec3::splat(0.5) + dir.as_vec3() * ((1. - length) * 0.5);
        middle.y = if root { width * 0.5 } else { 0.48 };
        let extent = (Vec3::splat(width) + dir.abs().as_vec3() * (length - width)) * 0.5;
        Some((
            cell.as_vec3() + middle - extent,
            cell.as_vec3() + middle + extent,
        ))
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
            || (p.y == self.landscape.bottom()
                && !matches!(
                    self.landscape,
                    Landscape::Continent
                        | Landscape::MainlandV5
                        | Landscape::MainlandV6
                        | Landscape::MainlandV7
                        | Landscape::Mainland
                        | Landscape::MainlandV4
                ))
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
        let key = self.index(p);
        self.water_queue.wake(p);
        if self.flow_levels.contains_key(&key) {
            Arc::make_mut(&mut self.flow_levels).remove(&key);
        }
        if self.facing.contains_key(&key) {
            Arc::make_mut(&mut self.facing).remove(&key);
        }
        Arc::make_mut(&mut self.edits).insert(key, block);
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
    pub fn generated_trees(&self, chunk: IVec2) -> bool {
        self.region(chunk * CHUNK)
            .is_some_and(|r| r.edits.is_empty())
    }
    pub fn climate(&self, p: IVec2) -> f32 {
        if let Some(region) = self.region(p) {
            return region.column(p).humidity;
        }
        noise::noise(self.seed ^ 398, p.x as f32 / 380., p.y as f32 / 380.) * 0.68
            + noise::noise(self.seed ^ 56, p.x as f32 / 94., p.y as f32 / 94.) * 0.32
    }
    pub fn biome(&self, p: IVec2) -> Option<Biome> {
        self.region(p).map(|r| r.column(p).biome)
    }
    pub fn tree_anchor(&self, gx: i32, gz: i32) -> Option<(IVec3, i32, bool, u32)> {
        if !matches!(
            self.landscape,
            Landscape::Continent
                | Landscape::MainlandV5
                | Landscape::MainlandV6
                | Landscape::MainlandV7
                | Landscape::Mainland
                | Landscape::MainlandV4
        ) {
            return None;
        }
        vegetation::anchor(self.seed, gx, gz, self.start_column(), self.landscape)
    }
    pub fn inland_water_hint(&self, p: IVec2, r: i32) -> Option<IVec2> {
        regions::inland_water_hint(self.seed, p, r, self.landscape)
    }
    pub fn overview_water_profile(&self, p: IVec2) -> (f32, Vec2) {
        if self.landscape.bottom() == 0 {
            let flow = if self.landscape == Landscape::Watershed
                && self.overview(p).1 == Block::FreshWater
            {
                generator::current(self.seed, p)
            } else {
                Vec2::ZERO
            };
            return (2., flow);
        }
        let c = self
            .region(p)
            .map(|r| r.column(p))
            .unwrap_or_else(|| regions::Column::at(self.seed, p.x, p.y, self.landscape));
        ((c.level - c.bed).max(1) as f32, c.flow(self.seed, p))
    }
    pub fn water_profile(&self, p: IVec3) -> (f32, Vec2) {
        let region = self.region(p.xz());
        let column = region.map(|r| r.column(p.xz()));
        let mut flow = match column {
            Some(c) => c.flow(self.seed, p.xz()),
            None if self.landscape == Landscape::Watershed && self.get(p) == Block::FreshWater => {
                generator::current(self.seed, p.xz())
            }
            _ => Vec2::ZERO,
        };
        let level = self.water_level(p);
        let mut descent = Vec2::ZERO;
        for side in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            let q = p + side;
            let other = self.water_level(q);
            let gradient = if (other > 0 || self.get(q).full_cube())
                && self.get(q + IVec3::Y).liquid()
                && !self.get(p + IVec3::Y).liquid()
            {
                -8
            } else if other > 0 {
                i16::from(level) - i16::from(other)
            } else if self.get(q) == Block::Air && self.get(q - IVec3::Y).liquid() {
                8
            } else {
                0
            };
            descent += side.xz().as_vec2() * f32::from(gradient);
        }
        if descent.length_squared() > 0. {
            let down = descent.normalize();
            // Keep both banks of a diagonal rapid moving along the same channel.
            flow = if flow.dot(down) > 0. {
                (flow + down * 0.5).normalize()
            } else {
                down
            };
        } else if self.flow_levels.contains_key(&self.index(p)) {
            flow = Vec2::ZERO;
        }

        if let Some(c) = column {
            if region.is_some_and(|r| r.edits.is_empty()) {
                return ((c.level - c.bed).max(1) as f32, flow);
            }
        }
        let depth = (1..32)
            .take_while(|d| self.get(p - IVec3::Y * *d).liquid())
            .count()
            + 1;
        (depth as f32, flow)
    }
    pub fn overview(&self, p: IVec2) -> (i32, Block) {
        if p.min_element() < 0 || p.max_element() >= self.landscape.size() {
            return (SEA, Block::Water);
        }
        match self.landscape {
            Landscape::Continent
            | Landscape::MainlandV5
            | Landscape::MainlandV6
            | Landscape::MainlandV4
            | Landscape::MainlandV7
            | Landscape::Mainland => {
                let c = self
                    .region(p)
                    .map(|r| r.column(p))
                    .unwrap_or_else(|| regions::Column::at(self.seed, p.x, p.y, self.landscape));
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
            .filter(|(_, b)| !b.full_cube())
            .map(|(p, _)| p.y - 1)
            .fold(bed, i32::min)
            + 1
    }
    pub fn start_basis(&self) -> Mat2 {
        match self.landscape {
            Landscape::Continent
            | Landscape::MainlandV5
            | Landscape::MainlandV6
            | Landscape::MainlandV4
            | Landscape::MainlandV7
            | Landscape::Mainland => regions::start_basis(self.seed),
            _ => Mat2::IDENTITY,
        }
    }
    pub fn start_column(&self) -> IVec2 {
        match self.landscape {
            Landscape::Classic => ivec2(64, 83),
            Landscape::Watershed => generator::start(self.seed),
            Landscape::Continent
            | Landscape::MainlandV5
            | Landscape::MainlandV6
            | Landscape::MainlandV4
            | Landscape::MainlandV7
            | Landscape::Mainland => regions::start(self.seed),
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
