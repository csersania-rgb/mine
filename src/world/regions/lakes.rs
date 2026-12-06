use super::{hash, noise, ramp, Biome, Block, Column, Landscape, SEA};
use macroquad::prelude::*;
use std::cell::Cell;

const CELL: i32 = 256;

#[derive(Clone, Copy)]
struct Lake {
    center: IVec2,
    axis: Vec2,
    radii: Vec2,
    stage: i32,
    depth: f32,
    shape: u32,
}

impl Lake {
    fn in_cell(seed: u32, cell: IVec2, landscape: Landscape) -> Option<Self> {
        let h = hash(seed ^ 0x62c1, cell.x, cell.y);
        if h % 5 < 2 {
            return None;
        }
        let center = cell * CELL + ivec2(76 + (h >> 8) as i32 % 104, 76 + (h >> 20) as i32 % 104);
        if (center - super::start(seed)).abs().max_element() < 80 {
            return None;
        }
        let shape = hash(h, 126, 311);
        let major = 13. + (shape % 36) as f32;
        let varied = matches!(landscape, Landscape::MainlandV7 | Landscape::Mainland);
        let style = hash(shape, 33, 107);
        let aspect = if varied {
            (match style % 4 {
                0 => 0.32,
                1 => 0.52,
                2 => 0.75,
                _ => 0.64,
            }) + ((shape >> 8) % 17) as f32 / 100.
        } else {
            0.54 + ((shape >> 8) % 40) as f32 / 100.
        };
        let minor = major * aspect;
        let angle = ((shape >> 16) as f32 / 65536.) * std::f32::consts::TAU;
        let axis = vec2(angle.cos(), angle.sin());
        let ground = |p: IVec2| Column::terrain(seed, p.x, p.y, landscape);
        let floor = ground(center);
        let suitable = |c: Column| {
            c.water == Block::Air
                && c.bed > SEA + 6
                && matches!(
                    c.biome,
                    Biome::Meadow | Biome::Woodland | Biome::Taiga | Biome::Steppe
                )
        };
        if !suitable(floor) {
            return None;
        }
        let mut lowest = floor.bed;
        let mut highest = floor.bed;
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4;
            let edge = 1.18 * (axis * (major * a.cos()) + axis.perp() * (minor * a.sin()));
            let bank = ground(center + edge.round().as_ivec2());
            if !suitable(bank) {
                return None;
            }
            lowest = lowest.min(bank.bed);
            highest = highest.max(bank.bed);
        }
        (highest - lowest <= 8).then_some(Self {
            center,
            axis,
            radii: vec2(major, minor),
            stage: if varied {
                lowest + (highest - lowest) / 3
            } else {
                lowest - 1
            },
            shape: style,
            depth: if varied {
                1.8 + minor * (0.08 + ((style >> 16) % 19) as f32 * 0.01)
            } else {
                2.2 + minor * 0.13
            },
        })
    }
}

// All profiles contain the centre and are confined to the surveyed cell.
fn shoreline(uv: Vec2, style: u32, shore_noise: f32) -> f32 {
    let side = if style & 32 == 0 { 1. } else { -1. };
    let p = vec2(uv.x, uv.y * side);
    let profile = match style % 4 {
        // A crescent with a shallow, concave inner bank.
        0 => vec2(p.x, (p.y - 1.10 * p.x * p.x + 0.30) * 1.22).length(),
        // Two hollows joined by a narrows.
        1 => ((p - vec2(-0.39, 0.16)).length() / 0.74).min((p - vec2(0.40, -0.19)).length() / 0.64),
        // A broad basin with a projecting headland.
        2 => p.length() + 0.44 * (-((p.x - 0.27) / 0.32).powi(2)).exp() * p.y.max(0.),
        // Taper towards one end, with a sheltered bay on one bank.
        _ => vec2(p.x, (p.y - 0.22 * (3.1 * p.x).sin()) / (0.85 + 0.32 * p.x)).length(),
    };
    // Fade the deformation outside the shore so the slope meets untouched ground.
    let radial = p.length();
    let outer = ramp(radial, 1.10, 1.46);
    (profile * (1. - outer) + radial * outer) / (0.88 + 0.24 * shore_noise)
}

// Adjacent columns in a chunk share the same shoreline survey. LOD workers
// use their own last cell, so generation order never influences the result.
type Cache = Option<(u32, IVec2, Landscape, Option<Lake>)>;
thread_local! { static LAST: Cell<Cache> = const { Cell::new(None) }; }

fn lake_at(seed: u32, p: IVec2, landscape: Landscape) -> Option<Lake> {
    let cell = p.div_euclid(IVec2::splat(CELL));
    LAST.with(|last| {
        if let Some((s, c, version, lake)) = last.get() {
            if s == seed && c == cell && version == landscape {
                return lake;
            }
        }
        let lake = Lake::in_cell(seed, cell, landscape);
        last.set(Some((seed, cell, landscape, lake)));
        lake
    })
}
pub(super) fn nearby(seed: u32, p: IVec2, r: i32, landscape: Landscape) -> Option<IVec2> {
    if !matches!(
        landscape,
        Landscape::MainlandV6 | Landscape::MainlandV7 | Landscape::Mainland
    ) {
        return None;
    }
    let lake = lake_at(seed, p, landscape)?;
    ((lake.center - p).abs().max_element() < r + lake.radii.x.ceil() as i32 + 2)
        .then_some(lake.center)
}
pub(super) fn carve(seed: u32, p: IVec2, column: &mut Column) {
    let lake = lake_at(seed, p, column.landscape);
    let Some(lake) = lake else { return };
    let d = (p - lake.center).as_vec2();
    let uv = vec2(d.dot(lake.axis), d.dot(lake.axis.perp())) / lake.radii;
    let distance = uv.length();
    if distance >= 1.48 {
        return;
    }
    let irregularity = noise(seed ^ 6839, p.x as f32 / 19., p.y as f32 / 19.);
    let varied = matches!(
        column.landscape,
        Landscape::MainlandV7 | Landscape::Mainland
    );
    let radius = if varied {
        shoreline(uv, lake.shape, irregularity)
    } else {
        distance / (0.90 + 0.20 * irregularity)
    };
    if radius >= 1.34 {
        return;
    }
    let shelf = if varied {
        (0.7 + 0.65 * irregularity) * (1. + 0.21 * uv.y)
    } else {
        1.
    };
    let shore = lake.stage as f32 + (radius * radius - 1.) * lake.depth * shelf;
    let blend = ramp(radius, 1., 1.34);
    column.bed = (shore + (column.bed as f32 - shore) * blend).floor() as i32;
    if radius < 1. && column.bed < lake.stage {
        column.level = lake.stage;
        column.water = Block::FreshWater;
        column.running_water = false;
        column.surface = if irregularity > 0.63 {
            Block::Clay
        } else {
            Block::Silt
        };
        column.tree_density = 0;
        column.grass_density = 0;
    } else {
        // Keep a continuous dry lip even when the unmodified hillside dips
        // between two survey points.
        if radius < 1.12 {
            column.bed = column.bed.max(lake.stage);
            column.water = Block::Air;
        }
        column.level = if column.water.liquid() {
            column.level.max(column.bed)
        } else {
            column.bed
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{World, CHUNK};
    use std::collections::{HashSet, VecDeque};

    #[test]
    fn freshwater_basins_have_closed_level_banks_and_match_streamed_chunks() {
        let mut areas = Vec::new();
        let mut profiles = HashSet::new();
        for seed in [730, 41729, 2911] {
            let mut world = World::new(Landscape::Mainland, seed, Default::default());
            let mut found = 0;
            for i in 0..400 {
                let cell = ivec2(242 + i % 20, 242 + i / 20);
                let Some(lake) = Lake::in_cell(seed, cell, Landscape::Mainland) else {
                    continue;
                };
                let mut wet = HashSet::new();
                let mut queue = VecDeque::from([lake.center]);
                while let Some(p) = queue.pop_front() {
                    if wet.contains(&p) {
                        continue;
                    }
                    let c = Column::at(seed, p.x, p.y, Landscape::Mainland);
                    if c.water != Block::FreshWater {
                        assert!(c.bed >= lake.stage, "open bank at {p:?}");
                        continue;
                    }
                    assert_eq!(c.level, lake.stage);
                    assert_eq!(p / CELL, cell);
                    assert!(c.bed < c.level);
                    assert!(matches!(c.surface, Block::Silt | Block::Clay));
                    wet.insert(p);
                    for offset in [IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y] {
                        queue.push_back(p + offset);
                    }
                }
                let p = wet
                    .iter()
                    .copied()
                    .find(|p| p.x % CHUNK == 0 && wet.contains(&(*p - IVec2::X)))
                    .expect("lake spans a chunk boundary");
                for q in [p, p - IVec2::X] {
                    let distant = world.overview(q);
                    assert_eq!(distant, (lake.stage, Block::FreshWater));
                    world.load(q / CHUNK);
                    assert_eq!(world.overview(q), distant);
                    assert_eq!(world.get(ivec3(q.x, lake.stage, q.y)), Block::FreshWater);
                    assert!(!Column::at(seed, q.x, q.y, Landscape::MainlandV5)
                        .water
                        .liquid());
                }
                profiles.insert(lake.shape % 4);
                areas.push(wet.len());
                found += 1;
                if found == 6 {
                    break;
                }
            }
            assert_eq!(found, 6);
        }
        assert_eq!(profiles.len(), 4);
        assert!(areas.iter().min().unwrap() * 3 < *areas.iter().max().unwrap());
    }
}
