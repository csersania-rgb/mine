use super::{
    geology::{Geology, Province},
    noise::{hash, noise},
    Landscape, CHUNK, SEA,
};
use crate::blocks::Block;
use macroquad::prelude::*;
use std::collections::HashMap;

mod lakes;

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
fn ramp(value: f32, lo: f32, hi: f32) -> f32 {
    let t = ((value - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn course(seed: u32, z: f32) -> f32 {
    1024.0
        + 174.0 * (noise(seed ^ 53, z / 205.0, 1.0) - 0.5)
        + 31.0 * (noise(seed ^ 917, z / 54.0, 1.0) - 0.5)
}
const CHANNEL_SPACING: f32 = 3550.;

struct Channel {
    basis: Mat2,
    q: Vec2,
    key: u32,
    index: i32,
}
impl Channel {
    fn at(seed: u32, p: IVec2, landscape: Landscape) -> Self {
        let river = hash(seed, START_REGION.x, START_REGION.y);
        let basis = basin_basis(river);
        let q = basis.transpose() * ((p - START_REGION * BASIN).as_vec2() - BASIN_CENTER)
            + BASIN_CENTER;
        let index = ((q.x - 1024.) / CHANNEL_SPACING).round() as i32;
        let key = if landscape.revised_biomes() && index != 0 {
            hash(river, index, 634)
        } else {
            river
        };
        Self {
            basis,
            q,
            key,
            index,
        }
    }
    fn bend(&self) -> f32 {
        course(self.key, self.q.y) + 200. * (self.q.y / 3100.).sin()
            - 200. * (1770_f32 / 3100.).sin()
    }
}
// Candidate inside a coarse LOD cell. Verify it against the actual terrain before drawing water.
pub(super) fn inland_water_hint(
    seed: u32,
    p: IVec2,
    r: i32,
    landscape: Landscape,
) -> Option<IVec2> {
    if let Some(lake) = lakes::nearby(seed, p, r, landscape) {
        return Some(lake);
    }
    if !landscape.revised_biomes() && landscape != Landscape::MainlandV4 {
        return None;
    }
    let c = Channel::at(seed, p, landscape);
    let offset = c.bend() + CHANNEL_SPACING * c.index as f32 - c.q.x;
    (offset.abs() < r as f32 * 1.6 + 12.)
        .then(|| p + (c.basis * vec2(offset, 0.)).round().as_ivec2())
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
    pub tree_density: u32,
    pub conifer_share: u8,
    running_water: bool,
    grass_density: u32,
    landscape: Landscape,
    water: Block,
    geo: Geology,
}
impl Column {
    pub fn at(seed: u32, x: i32, z: i32, landscape: Landscape) -> Self {
        let mut column = Self::terrain(seed, x, z, landscape);
        // Spread the top elevation into the neighbouring columns. Unlike
        // snapping X/Z to a grid this preserves the slope between summits.
        if landscape == Landscape::Mainland && column.bed > 96 && column.water == Block::Air {
            for (dx, dz) in [(-1, 0), (0, -1), (-1, -1)] {
                let h = Self::terrain(seed, x + dx, z + dz, landscape).bed;
                if h >= 120 {
                    column.bed = column.bed.max(h);
                }
            }
            column.level = column.bed;
        }
        if matches!(
            landscape,
            Landscape::MainlandV6 | Landscape::MainlandV7 | Landscape::Mainland
        ) {
            lakes::carve(seed, ivec2(x, z), &mut column);
        }
        column
    }
    fn terrain(seed: u32, x: i32, z: i32, landscape: Landscape) -> Self {
        let mainland = landscape != Landscape::Continent;
        let revised = landscape.revised_biomes();
        let region = hash(seed, x.div_euclid(BASIN), z.div_euclid(BASIN));
        let within = ivec2(x.rem_euclid(BASIN), z.rem_euclid(BASIN)).as_vec2();
        let local = basin_basis(region).transpose() * (within - BASIN_CENTER) + BASIN_CENTER;
        let (fx, fz) = (x as f32, z as f32);
        let n = |salt, scale| noise(seed ^ salt, fx / scale, fz / scale);
        let geo = Geology::at(seed, x, z);
        let (coast, ground, bank, waterline, valley) = if mainland {
            // One continuous drainage frame across chunk and former basin borders.
            let channel = Channel::at(seed, ivec2(x, z), landscape);
            let q = channel.q;
            let bend = channel.bend();
            let spacing = CHANNEL_SPACING;
            let lateral = (q.x - bend + spacing * 0.5).rem_euclid(spacing) - spacing * 0.5;
            let width = if revised {
                5.5 + 6. * n(391, 360.)
            } else {
                5.5
            };
            let bank = lateral.abs() - width;
            let coast = (if revised { 165. } else { 360. })
                + 750. * (q.y / 8300.).cos()
                + 380. * (q.x / 5400.).sin()
                + (n(280, 2300.) - 0.5) * 890.
                + (n(48, 335.) - 0.5) * 106.;
            let ridge_field = if revised {
                let warp = vec2(n(814, 580.), n(354, 710.)) - 0.5;
                let broad = noise(
                    seed ^ 51,
                    (fx + warp.x * 460.) / 910.,
                    (fz + warp.y * 460.) / 910.,
                );
                broad * 0.78 + n(98, 370.) * 0.22
            } else {
                n(51, 910.)
            };
            let ridge = (1. - (ridge_field * 2. - 1.).abs()).powi(3);
            let belt = ((n(72, 2350.) - 0.69) * 4.8).clamp(0., 1.);
            let mountain = ridge * belt * 510. * (coast / 470.).clamp(0., 1.);
            let foothills = if revised {
                (n(168, 430.) - 0.5) * 24. * (coast / 200.).clamp(0., 1.)
            } else {
                0.
            };
            let ground = SEA as f32
                + coast.clamp(-260., 830.) * (0.073 + n(73, 260.) * 0.075)
                + mountain
                + foothills;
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
        // A strip of patchy grass and exposed rock follows each geological contact.
        let volcanic = if revised && geo.plateau(landscape) {
            ramp(geo.boundary_distance, 0., 125.)
                * ramp(bed as f32, 54., 118.)
                * (0.32 + 0.59 * n(737, 145.))
        } else {
            0.
        };
        let alpine = if revised {
            ramp(bed as f32 + (n(754, 180.) - 0.5) * 56., 172., 280.)
        } else {
            0.
        };
        let exposure = alpine.max(volcanic);
        let forest = if revised { ramp(wet, 0.41, 0.58) } else { 0. };
        let cool = if revised {
            ramp(bed as f32, 65., 105.).max(1. - ramp(n(19, 900.), 0.3, 0.5))
        } else {
            0.
        };
        let taiga = ramp(wet, 0.53, 0.61) * cool;
        let highland = if revised { alpine > 0.5 } else { bed > 220 };
        let lava = if revised {
            volcanic > 0.35
        } else {
            geo.province == Province::Volcanic && bed > 72
        };
        let biome = if coast < 15. && bed <= SEA + 4 {
            Biome::Coast
        } else if bank < 9. && coast > 0. {
            Biome::Floodplain
        } else if highland {
            Biome::Highland
        } else if lava {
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
        let exposed = if revised {
            exposure > 0.
                && water == Block::Air
                && !matches!(biome, Biome::Coast | Biome::Floodplain)
                && exposure > 0.10 + 0.80 * (0.68 * n(713, 56.) + 0.32 * n(523, 15.))
        } else {
            matches!(biome, Biome::Highland | Biome::Lava)
        };
        let surface = match biome {
            Biome::Coast => Block::Sand,
            Biome::Floodplain if water.liquid() && wet > 0.38 => Block::Silt,
            Biome::Floodplain if bank.abs() < 4. && wet > 0.31 => Block::Clay,
            Biome::Highland if mainland && bed as f32 > 285. + n(17, 150.) * 100. => Block::Snow,
            Biome::Highland if mainland && bed < 250 && n(16, 43.) > 0.70 => Block::Cobblestone,
            _ if exposed => geo.rock(seed, ivec3(x, bed, z), bed, landscape),
            Biome::Steppe if n(83, 24.) > if mainland { 0.79 } else { 0.54 } => Block::RedClay,
            Biome::Taiga | Biome::Woodland | Biome::Meadow if revised => {
                let moss_threshold = 0.95 - 0.38 * forest + 0.26 * taiga;
                if n(79, 14.) > moss_threshold {
                    Block::Moss
                } else {
                    Block::Grass
                }
            }
            Biome::Taiga | Biome::Woodland if n(79, 14.) > 0.57 => Block::Moss,
            _ => Block::Grass,
        };
        let (tree_density, grass_density) = if revised {
            let bank_factor = if coast > 0. { ramp(bank, 0., 18.) } else { 1. };
            let inland = ramp(coast, -1., 29.) * bank_factor;
            let canopy = (0.4 + 83. * forest - 12. * taiga) * (1. - exposure).powi(2) * inland;
            let grass =
                (27. + 28. * ramp(wet, 0.23, 0.43) - 34. * forest - 6. * taiga) * (1. - exposure);
            (canopy.round() as u32, grass.round() as u32)
        } else {
            match biome {
                Biome::Meadow => (9, 55),
                Biome::Steppe => (0, 36),
                Biome::Floodplain => (18, 37),
                Biome::Woodland => (85, 22),
                Biome::Taiga => (70, 14),
                _ => (0, 0),
            }
        };
        Self {
            running_water: water == Block::FreshWater,
            bed,
            level,
            biome,
            humidity: wet,
            tree_density,
            conifer_share: ((0.24 * forest + 0.76 * taiga) * 100.).round() as u8,
            grass_density,
            surface,
            water,
            landscape,
            geo,
        }
    }
    pub fn flow(&self, seed: u32, p: IVec2) -> Vec2 {
        if !self.running_water {
            return Vec2::ZERO;
        }
        let (x, z) = (p.x, p.y);
        if self.landscape != Landscape::Continent {
            let c = Channel::at(seed, p, self.landscape);
            let (q, basis, key) = (c.q, c.basis, c.key);
            let tangent = vec2(
                course(key, q.y + 1.) - course(key, q.y - 1.) + 400. / 3100. * (q.y / 3100.).cos(),
                2.,
            );
            // The stage follows the coastal gradient. Choose the downhill tangent.
            let direction = basis * tangent.normalize();
            let stage_at = |offset: Vec2| {
                // Evaluate the gradient on the centreline, shared by both banks.
                let r = vec2(c.bend() + c.index as f32 * CHANNEL_SPACING, q.y) + offset;
                let w = p.as_vec2() + basis * (r - q);
                750. * (r.y / 8300.).cos()
                    + 380. * (r.x / 5400.).sin()
                    + (noise(seed ^ 280, w.x / 2300., w.y / 2300.) - 0.5) * 890.
                    + (noise(seed ^ 48, w.x / 335., w.y / 335.) - 0.5) * 106.
            };
            let delta = tangent.normalize() * 24.;
            if stage_at(delta) > stage_at(-delta) {
                -direction
            } else {
                direction
            }
        } else {
            let region = hash(seed, x.div_euclid(BASIN), z.div_euclid(BASIN));
            let within = ivec2(x.rem_euclid(BASIN), z.rem_euclid(BASIN)).as_vec2();
            let local = basin_basis(region).transpose() * (within - BASIN_CENTER) + BASIN_CENTER;
            basin_basis(region)
                * vec2(
                    course(region, local.y + 1.) - course(region, local.y - 1.),
                    2.,
                )
                .normalize()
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
        self.geo.rock(seed, p, self.bed, self.landscape)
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
    pub fn new(seed: u32, key: IVec2, landscape: Landscape) -> Self {
        let origin = key * CHUNK;
        let columns: Vec<_> = (0..CHUNK * CHUNK)
            .map(|i| Column::at(seed, origin.x + i % CHUNK, origin.y + i / CHUNK, landscape))
            .collect();
        let highest = columns.iter().map(|c| c.level).max().unwrap();
        let mut r = Self {
            columns,
            objects: HashMap::new(),
            edits: HashMap::new(),
            highest,
        };
        super::vegetation::populate(&mut r, origin, seed, landscape);
        for (i, c) in r.columns.iter().enumerate() {
            if c.bed != c.level || !matches!(c.surface, Block::Grass | Block::Moss) {
                continue;
            }
            let x = origin.x + i as i32 % CHUNK;
            let z = origin.y + i as i32 / CHUNK;
            if hash(seed ^ 419, x, z) % 100 < c.grass_density {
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
            let c = Column::at(seed, x, z, Landscape::Mainland);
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
                let c = Column::at(
                    751,
                    x,
                    z,
                    if mainland {
                        Landscape::Mainland
                    } else {
                        Landscape::Continent
                    },
                );
                mountain[index] += usize::from(c.biome == Biome::Highland);
                clay[index] += usize::from(c.surface == Block::RedClay);
            }
            let edge = x / BASIN * BASIN;
            if edge > 0
                && [edge - 1, edge]
                    .iter()
                    .all(|&x| Column::at(751, x, z, Landscape::Mainland).bed > SEA)
            {
                land_crossings += 1;
            }
        }
        assert!(land_crossings > 3200);
        assert!(mountain[1] < mountain[0], "{mountain:?}");
        assert!(clay[1] < clay[0], "{clay:?}");
        for seed in 0..64 {
            let p = start(seed);
            let bank = Column::at(seed, p.x, p.y, Landscape::Mainland);
            assert_eq!(bank.bed, bank.level, "seed {seed}");
            let stream = p + (start_basis(seed) * vec2(13., 0.)).as_ivec2();
            assert_eq!(
                Column::at(seed, stream.x, stream.y, Landscape::Mainland).water,
                Block::FreshWater,
                "seed {seed}"
            );
        }
    }
    #[test]
    fn fewer_volcanic_plateaus_across_the_same_seeds() {
        let mut totals = [0usize; 2];
        for seed in [41729, 730, 2911] {
            for i in 0..40000 {
                let x = (hash(seed, i, 17) % 128000) as i32;
                let z = (hash(seed, 29, i) % 128000) as i32;
                for (total, version) in totals
                    .iter_mut()
                    .zip([Landscape::MainlandV6, Landscape::Mainland])
                {
                    *total += usize::from(Column::at(seed, x, z, version).biome == Biome::Lava);
                }
            }
        }
        eprintln!("volcanic plateau columns v6 / v7: {totals:?}");
        assert!(totals[1] > totals[0] / 5 && totals[1] < totals[0] / 2);
    }

    #[test]
    fn high_mountain_caps_cover_their_four_columns() {
        let seed = 41729;
        let mut checked = 0;
        for z in (0..128000).step_by(530) {
            for x in (0..128000).step_by(478) {
                let h = Column::terrain(seed, x, z, Landscape::Mainland).bed;
                if h < 155 {
                    continue;
                }
                for dz in 0..2 {
                    for dx in 0..2 {
                        assert!(Column::at(seed, x + dx, z + dz, Landscape::Mainland).bed >= h);
                    }
                }
                checked += 1;
                if checked == 30 {
                    return;
                }
            }
        }
        panic!("too few highland samples: {checked}");
    }

    #[test]
    fn mainland_water_and_deposit_coverage() {
        // Sample the same world coordinates in the old and current generators.
        #[derive(Default, Debug)]
        struct Counts {
            water: usize,
            highland: usize,
            glass: usize,
            salt: usize,
            lava: usize,
            lava_glass: usize,
            taiga: usize,
            moss: usize,
            mixed_margin: usize,
        }
        let mut counts = [Counts::default(), Counts::default()];
        let samples = 3 * 96_000;
        for seed in [730, 41729, 2911] {
            for i in 0..96_000 {
                let x = (hash(seed, i, 78) % 128000) as i32;
                let z = (hash(seed, 26, i) % 128000) as i32;
                for (j, version) in [Landscape::MainlandV4, Landscape::Mainland]
                    .into_iter()
                    .enumerate()
                {
                    let c = Column::at(seed, x, z, version);
                    let total = &mut counts[j];
                    total.water += usize::from(c.water.liquid());
                    match c.biome {
                        Biome::Highland => {
                            total.highland += 1;
                            total.glass += usize::from(c.surface == Block::Obsidian);
                            total.salt += usize::from(c.surface == Block::Halite);
                        }
                        Biome::Lava => {
                            total.lava += 1;
                            total.lava_glass += usize::from(c.surface == Block::Obsidian);
                            total.mixed_margin +=
                                usize::from(c.surface == Block::Grass && c.tree_density > 0);
                        }
                        Biome::Taiga => {
                            total.taiga += 1;
                            total.moss += usize::from(c.surface == Block::Moss);
                        }
                        _ => {}
                    }
                }
            }
        }
        let [old, new] = &counts;
        eprintln!("coverage ({} columns per version): {:?}", samples, counts);
        assert!(new.water > old.water + samples / 20);
        assert!(new.glass * old.highland * 2 < old.glass * new.highland);
        assert!(new.salt * old.highland * 2 < old.salt * new.highland);
        assert!(new.lava_glass * old.lava * 2 < old.lava_glass * new.lava);
        assert!(new.moss * old.taiga * 2 < old.moss * new.taiga);
        assert!(new.mixed_margin > new.lava / 20);
    }

    #[test]
    fn player_starts_on_dry_land_beside_a_downhill_freshwater_channel() {
        for seed in 0..64 {
            let spawn = start(seed);
            let c = Column::at(seed, spawn.x, spawn.y, Landscape::Continent);
            assert_eq!(c.level, c.bed, "seed {seed}");
            let region = hash(seed, 31, 31);
            let mut last = i32::MAX;
            let mut reached_sea = false;
            for z in 1200..2048 {
                let x = course(region, z as f32).round() as i32;
                let point = START_REGION * BASIN
                    + (basin_basis(region) * (ivec2(x, z).as_vec2() - BASIN_CENTER) + BASIN_CENTER)
                        .as_ivec2();
                let col = Column::at(seed, point.x, point.y, Landscape::Continent);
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
