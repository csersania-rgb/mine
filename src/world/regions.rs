use super::{
    geology::{Geology, Province},
    noise::{hash, noise},
    CHUNK, SEA,
};
use crate::blocks::Block;
use macroquad::prelude::*;
use std::collections::HashMap;

const BASIN: i32 = 2048;
const START_REGION: IVec2 = IVec2::new(31, 31);

const BASIN_CENTER: Vec2 = Vec2::splat((BASIN - 1) as f32 * 0.5);

// Orthogonal basis shared by the drainage channels, spawn and initial camera.
fn basin_basis(region: u32) -> Mat2 {
    let (x, z) = if region & 1 != 0 {
        (Vec2::Y, Vec2::X)
    } else {
        (Vec2::X, Vec2::Y)
    };
    Mat2::from_cols(
        if region & 2 != 0 { -x } else { x },
        if region & 4 != 0 { -z } else { z },
    )
}
pub fn start_basis(seed: u32) -> Mat2 {
    basin_basis(hash(seed, START_REGION.x, START_REGION.y))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Biome {
    Coast,
    Floodplain,
    Meadow,
    Woodland,
    Taiga,
    Steppe,
    Highland,
    Lava,
}
impl Biome {
    pub fn name(self) -> &'static str {
        match self {
            Self::Coast => "Побережье",
            Self::Floodplain => "Пойма",
            Self::Meadow => "Луг",
            Self::Woodland => "Смешанный лес",
            Self::Taiga => "Тайга",
            Self::Steppe => "Сухая степь",
            Self::Highland => "Нагорье",
            Self::Lava => "Вулканическое плато",
        }
    }
}
fn course(seed: u32, z: f32) -> f32 {
    1024.0
        + 174.0 * (noise(seed ^ 53, z / 205.0, 1.0) - 0.5)
        + 31.0 * (noise(seed ^ 917, z / 54.0, 1.0) - 0.5)
}
pub fn start(seed: u32) -> IVec2 {
    let river = hash(seed, START_REGION.x, START_REGION.y);
    let bank = ivec2(course(river, 1770.).round() as i32 - 13, 1770);
    START_REGION * BASIN
        + (basin_basis(river) * (bank.as_vec2() - BASIN_CENTER) + BASIN_CENTER).as_ivec2()
}

#[derive(Clone, Copy)]
pub struct Column {
    pub bed: i32,
    pub level: i32,
    pub biome: Biome,
    pub surface: Block,
    pub humidity: f32,
    mainland: bool,
    water: Block,
    geo: Geology,
}
impl Column {
    pub fn at(seed: u32, x: i32, z: i32, mainland: bool) -> Self {
        let region = hash(seed, x.div_euclid(BASIN), z.div_euclid(BASIN));
        let within = ivec2(x.rem_euclid(BASIN), z.rem_euclid(BASIN)).as_vec2();
        let local = basin_basis(region).transpose() * (within - BASIN_CENTER) + BASIN_CENTER;
        let (fx, fz) = (x as f32, z as f32);
        let n = |salt, scale| noise(seed ^ salt, fx / scale, fz / scale);
        let geo = Geology::at(seed, x, z);
        let (coast, ground, bank, waterline, valley) = if mainland {
            // One continuous drainage frame across chunk and former basin borders.
            let river = hash(seed, START_REGION.x, START_REGION.y);
            let q = start_basis(seed).transpose()
                * ((ivec2(x, z) - START_REGION * BASIN).as_vec2() - BASIN_CENTER)
                + BASIN_CENTER;
            let bend =
                course(river, q.y) + 200. * (q.y / 3100.).sin() - 200. * (1770_f32 / 3100.).sin();
            let spacing = 3550.;
            let lateral = (q.x - bend + spacing * 0.5).rem_euclid(spacing) - spacing * 0.5;
            let bank = lateral.abs() - 5.5;
            let coast = 360.
                + 750. * (q.y / 8300.).cos()
                + 380. * (q.x / 5400.).sin()
                + (n(280, 2300.) - 0.5) * 890.
                + (n(48, 335.) - 0.5) * 106.;
            let ridge = (1. - (n(51, 910.) * 2. - 1.).abs()).powi(3);
            let belt = ((n(72, 2350.) - 0.69) * 4.8).clamp(0., 1.);
            let mountain = ridge * belt * 510. * (coast / 470.).clamp(0., 1.);
            let ground =
                SEA as f32 + coast.clamp(-260., 830.) * (0.073 + n(73, 260.) * 0.075) + mountain;
            let waterline = SEA as f32 + (coast * 0.038).max(0.);
            let valley = waterline
                + (bank * 0.49).clamp(-3.5, 2.2)
                + bank.max(0.) * (0.11 + n(805, 95.) * 0.13)
                + (bank - 60.).max(0.) * 0.53;
            (coast, ground, bank, waterline, valley)
        } else {
            let radius = ((local - vec2(1015.0, 1020.0)) / vec2(965., 929.)).length();
            let coast = (1.0 - radius) * 885.0
                + 94.0 * (n(48, 154.0) - 0.5)
                + 106.0 * (n(280, 443.0) - 0.5);
            let ridge = (1.0 - ((local.x - 740.0 - (n(51, 380.0) - 0.5) * 374.0) / 690.0).abs())
                .clamp(0.0, 1.0);
            let inland = (coast / 470.0).clamp(0.0, 1.0);
            let mountain = (80.0 + (region % 790) as f32)
                * ridge.powf(2.5)
                * inland.powi(2)
                * (0.59 + n(2, 365.0) * 0.45);
            let ground =
                SEA as f32 + coast.clamp(-220.0, 540.0) * (0.13 + n(73, 127.0) * 0.18) + mountain;
            let head = 460.0;
            let main = vec2(
                local.x - course(region, local.y.max(head)),
                (head - local.y).max(0.0),
            )
            .length();
            let branch_z = local.y.clamp(670.0, 1340.0);
            let branch = vec2(
                local.x - course(region, branch_z) - (1340.0 - branch_z) * 0.47,
                local.y - branch_z,
            )
            .length();
            let bank = (main - 4.6).min(branch - 2.4);
            let waterline = SEA as f32 + (1910.0 - local.y.clamp(head, 1910.0)) / 32.0;
            let valley = waterline
                + (bank * 0.48).clamp(-3.5, 1.4)
                + (bank - 4.).max(0.) * (0.14 + n(805, 95.0) * 0.28)
                + (bank - 55.).max(0.) * 0.42;
            (coast, ground, bank, waterline, valley)
        };
        let stage = waterline.floor() as i32;
        let blend = (1. - (ground - valley).abs() / 12.).max(0.);
        let bed = (ground.min(valley) - 3. * blend * blend)
            .floor()
            .clamp(-130., 1435.) as i32;
        let wet = n(398, 380.0) * 0.68 + n(56, 94.0) * 0.32;
        let water = if bed < SEA {
            Block::Water
        } else if bed < stage && bank < 0. {
            Block::FreshWater
        } else {
            Block::Air
        };
        let level = match water {
            Block::Water => SEA,
            Block::FreshWater => stage,
            _ => bed,
        };
        let biome = if coast < 15. && bed <= SEA + 4 {
            Biome::Coast
        } else if bank < 9. && coast > 0. {
            Biome::Floodplain
        } else if bed > 220 {
            Biome::Highland
        } else if geo.province == Province::Volcanic && bed > 72 {
            Biome::Lava
        } else if wet < 0.31 {
            Biome::Steppe
        } else if wet > 0.57 && (bed > 85 || n(19, 900.) < 0.40) {
            Biome::Taiga
        } else if wet > 0.48 {
            Biome::Woodland
        } else {
            Biome::Meadow
        };
        let surface = match biome {
            Biome::Coast => Block::Sand,
            Biome::Floodplain if water.liquid() && wet > 0.38 => Block::Silt,
            Biome::Floodplain if bank.abs() < 4. && wet > 0.31 => Block::Clay,
            Biome::Steppe if n(83, 24.) > if mainland { 0.79 } else { 0.54 } => Block::RedClay,
            Biome::Taiga | Biome::Woodland if n(79, 14.) > 0.57 => Block::Moss,
            Biome::Highland if mainland && bed as f32 > 285. + n(17, 150.) * 100. => Block::Snow,
            Biome::Highland if mainland && bed < 250 && n(16, 43.) > 0.70 => Block::Cobblestone,
            Biome::Highland | Biome::Lava => geo.rock(seed, ivec3(x, bed, z), bed, mainland),
            _ => Block::Grass,
        };
        Self {
            bed,
            level,
            biome,
            humidity: wet,
            surface,
            water,
            mainland,
            geo,
        }
    }
    fn block(self, seed: u32, p: IVec3) -> Block {
        if p.y > self.level {
            return Block::Air;
        }
        if p.y > self.bed {
            return self.water;
        }
        if p.y == self.bed {
            return self.surface;
        }
        if p.y >= self.bed - 2 {
            match self.surface {
                Block::Snow if self.bed > 395 => return Block::PackedSnow,
                Block::Grass | Block::Moss => return Block::Dirt,
                Block::RedClay | Block::Sand | Block::Clay | Block::Silt => return self.surface,
                _ => {}
            }
        }
        self.geo.rock(seed, p, self.bed, self.mainland)
    }
}

#[derive(Clone)]
pub struct Region {
    columns: Vec<Column>,
    pub objects: HashMap<IVec3, Block>,
    pub edits: HashMap<IVec3, Block>,
    pub highest: i32,
}
impl Region {
    pub fn new(seed: u32, key: IVec2, mainland: bool) -> Self {
        let origin = key * CHUNK;
        let columns: Vec<_> = (0..CHUNK * CHUNK)
            .map(|i| Column::at(seed, origin.x + i % CHUNK, origin.y + i / CHUNK, mainland))
            .collect();
        let highest = columns.iter().map(|c| c.level).max().unwrap();
        let mut r = Self {
            columns,
            objects: HashMap::new(),
            edits: HashMap::new(),
            highest,
        };
        super::vegetation::populate(&mut r, origin, seed, mainland);
        for (i, c) in r.columns.iter().enumerate() {
            if c.bed != c.level || !matches!(c.surface, Block::Grass | Block::Moss) {
                continue;
            }
            let density = match c.biome {
                Biome::Meadow => 55,
                Biome::Steppe => 36,
                Biome::Floodplain => 37,
                Biome::Woodland => 22,
                Biome::Taiga => 14,
                _ => 0,
            };
            let x = origin.x + i as i32 % CHUNK;
            let z = origin.y + i as i32 / CHUNK;
            if hash(seed ^ 419, x, z) % 100 < density {
                r.objects
                    .entry(ivec3(x, c.bed + 1, z))
                    .or_insert(Block::TallGrass);
                r.highest = r.highest.max(c.bed + 1);
            }
        }
        r
    }
    pub fn column(&self, p: IVec2) -> Column {
        self.columns[(p.y % CHUNK * CHUNK + p.x % CHUNK) as usize]
    }
    pub fn get(&self, seed: u32, p: IVec3) -> Block {
        if let Some(&b) = self.edits.get(&p) {
            return b;
        }
        let c = self.column(p.xz());
        if p.y > c.level {
            if p.y > self.highest {
                return Block::Air;
            }
            return self.objects.get(&p).copied().unwrap_or(Block::Air);
        }
        c.block(seed, p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn sampled_continent_contains_every_biome_surface_and_geological_material() {
        use Block::*;
        let seed = 730;
        let mut rock = HashSet::new();
        let mut surfaces = HashSet::new();
        let mut biomes = HashSet::new();
        for i in 0..48_000 {
            let x = (hash(seed, i, 78) % 128_000) as i32;
            let z = (hash(seed, 26, i) % 128_000) as i32;
            let c = Column::at(seed, x, z, true);
            biomes.insert(c.biome);
            surfaces.insert(c.surface);
            for depth in [4, 9, 16, 32, 48, 65, 103, 137, 246, 378, 451] {
                let b = c.block(seed, ivec3(x, c.bed - depth, z));
                rock.insert(b);
                match b {
                    Diamond | Kimberlite => assert_eq!(c.geo.province, Province::Craton),
                    Nickel | Cobalt | Platinum | Titanium => {
                        assert_eq!(c.geo.province, Province::Mafic)
                    }
                    Oil => assert!(c.geo.province == Province::Basin && depth > 25),
                    Sulfur | Malachite => {
                        assert!(c.geo.province == Province::Volcanic && depth < 25)
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(biomes.len(), 8);
        for b in [Sand, RedClay, Moss, Clay, Silt, Grass, Snow, Cobblestone] {
            assert!(surfaces.contains(&b), "{b:?}");
        }
        for b in [
            Limestone,
            Chalk,
            YellowSandstone,
            OchreSandstone,
            RedSandstone,
            Shale,
            Conglomerate,
            Lignite,
            Coal,
            Halite,
            Gypsum,
            Sulfur,
            Oil,
            Granite,
            Diorite,
            Andesite,
            Gneiss,
            Quartzite,
            Marble,
            Magnetite,
            Hematite,
            Malachite,
            Chalcopyrite,
            Cassiterite,
            Galena,
            Sphalerite,
            Gold,
            Silver,
            Basalt,
            Gabbro,
            Obsidian,
            Nickel,
            Cobalt,
            Platinum,
            Titanium,
            Uranium,
            Diamond,
            Kimberlite,
        ] {
            assert!(rock.contains(&b), "absent from generated strata: {b:?}");
        }
    }

    #[test]
    fn mainland_crosses_basin_borders_and_keeps_the_spawn_bank_dry() {
        let mut land_crossings = 0;
        let mut mountain = [0; 2];
        let mut clay = [0; 2];
        for i in 0..8000 {
            let x = (hash(461, i, 78) % 128000) as i32;
            let z = (hash(461, 26, i) % 128000) as i32;
            for (index, mainland) in [false, true].into_iter().enumerate() {
                let c = Column::at(751, x, z, mainland);
                mountain[index] += usize::from(c.biome == Biome::Highland);
                clay[index] += usize::from(c.surface == Block::RedClay);
            }
            let edge = x / BASIN * BASIN;
            if edge > 0
                && [edge - 1, edge]
                    .iter()
                    .all(|&x| Column::at(751, x, z, true).bed > SEA)
            {
                land_crossings += 1;
            }
        }
        assert!(land_crossings > 3200);
        assert!(mountain[1] < mountain[0], "{mountain:?}");
        assert!(clay[1] < clay[0], "{clay:?}");
        for seed in 0..64 {
            let p = start(seed);
            let bank = Column::at(seed, p.x, p.y, true);
            assert_eq!(bank.bed, bank.level, "seed {seed}");
            let stream = p + (start_basis(seed) * vec2(13., 0.)).as_ivec2();
            assert_eq!(
                Column::at(seed, stream.x, stream.y, true).water,
                Block::FreshWater,
                "seed {seed}"
            );
        }
    }
    #[test]
    fn player_starts_on_dry_land_beside_a_downhill_freshwater_channel() {
        for seed in 0..64 {
            let spawn = start(seed);
            let c = Column::at(seed, spawn.x, spawn.y, false);
            assert_eq!(c.level, c.bed, "seed {seed}");
            let region = hash(seed, 31, 31);
            let mut last = i32::MAX;
            let mut reached_sea = false;
            for z in 1200..2048 {
                let x = course(region, z as f32).round() as i32;
                let point = START_REGION * BASIN
                    + (basin_basis(region) * (ivec2(x, z).as_vec2() - BASIN_CENTER) + BASIN_CENTER)
                        .as_ivec2();
                let col = Column::at(seed, point.x, point.y, false);
                assert!(col.level <= last);
                last = col.level;
                if col.water == Block::Water {
                    reached_sea = true;
                    break;
                }
                assert_eq!(col.water, Block::FreshWater);
            }
            assert!(reached_sea);
        }
    }
}
