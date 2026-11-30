//! A coastal catchment. Both channels share a downhill grade at their confluence.
use super::{
    noise::{hash, noise},
    Chunk, CHUNK, SEA,
};
use crate::blocks::Block;
use macroquad::prelude::*;

const SOURCE: f32 = 232.0;
const FORK_SOURCE: f32 = 375.0;
const CONFLUENCE: f32 = 654.0;
const MOUTH: f32 = 919.0;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn channel_x(seed: u32, z: f32) -> f32 {
    505.0
        + 100.0 * (noise(seed ^ 0xab31, z / 138.0, 0.0) - 0.5)
        + 22.0 * (noise(seed ^ 307, z / 37.0, 4.0) - 0.5)
}
fn fork_x(seed: u32, z: f32) -> f32 {
    let upstream = (CONFLUENCE - z).max(0.0);
    channel_x(seed, z)
        + upstream * 0.46
        + smooth(0.0, 72.0, upstream) * 20.0 * (noise(seed ^ 613, z / 53.0, 1.0) - 0.5)
}
pub(super) fn start(seed: u32) -> IVec2 {
    let z = 853;
    ivec2(channel_x(seed, z as f32).round() as i32 - 11, z)
}

#[derive(Clone, Copy)]
struct Column {
    bed: f32,
    stage: i32,
    water: Block,
    bank: f32,
    coast: f32,
}

fn profile(seed: u32, x: i32, z: i32) -> Column {
    let (x, z) = (x as f32, z as f32);
    let broad = noise(seed, x / 103.0, z / 103.0);
    let detail = noise(seed ^ 923, x / 23.0, z / 23.0);
    let radius = vec2((x - 510.0) / 454.0, (z - 508.0) / 428.0).length();
    let coast = (1.0 - radius) * 270.0 + (broad - 0.5) * 21.0 + (detail - 0.5) * 4.0;
    let foothill = (coast * 0.29).min(17.0);
    let ridge_axis = x - (340.0 + 95.0 * (noise(seed ^ 731, z / 160.0, 3.0) - 0.5));
    let ridge = (1.0 - ridge_axis.abs() / 125.0).clamp(0.0, 1.0);
    let rugged =
        (broad * 10.0 + detail * 5.5 + ridge * (7.0 + 13.0 * broad)) * smooth(4.0, 48.0, coast);
    let natural = (SEA as f32 + foothill + rugged).clamp(2.0, 51.0);
    // Closed spring heads, widening channels and a common outlet into the tidal flats.
    let main_z = z.max(SOURCE);
    let main_dist = vec2(x - channel_x(seed, main_z), z - main_z).length();
    let fork_z = z.clamp(FORK_SOURCE, CONFLUENCE);
    let fork_dist = vec2(x - fork_x(seed, fork_z), z - fork_z).length();
    let width = 1.9 + 2.2 * smooth(SOURCE, MOUTH, z) + 0.9 * noise(seed ^ 123, z / 25.0, 0.0);
    let bank = (main_dist - width).min(fork_dist - 1.8);
    let stage = SEA + ((MOUTH - z.clamp(SOURCE, MOUTH)) / 31.0).floor() as i32;
    // A low alluvial shelf leads into asymmetric valley sides. Close to the shore
    // the valley opens out, while upland reaches cut more deeply into the hillside.
    let shelf_width = 5.0 + 19.0 * broad + 9.0 * smooth(CONFLUENCE, MOUTH, z);
    let bank_grade = if bank < 0.0 {
        (bank * (0.50 + 0.35 * detail)).max(-2.8)
    } else {
        let shelf = bank.min(shelf_width) * (0.10 + 0.20 * detail);
        let hillside = (bank - shelf_width).max(0.0);
        shelf
            + hillside * (0.19 + 0.43 * broad)
            + smooth(2.0, 24.0, hillside) * (detail - 0.5) * 4.0
    };
    let bed = natural.min(stage as f32 + bank_grade);
    let water = if bed.floor() < SEA as f32 && (coast <= 1.0 || bank > 4.0) {
        Block::Water
    } else if bank < 0.0 && bed.floor() < (stage + 1) as f32 && coast > 0.0 {
        Block::FreshWater
    } else if bed.floor() < SEA as f32 {
        Block::Water
    } else {
        Block::Air
    };
    Column {
        bed,
        stage,
        water,
        bank,
        coast,
    }
}

fn surface(seed: u32, x: i32, z: i32, p: Column, slope: f32) -> Block {
    if p.coast < 8.0 && p.bed < SEA as f32 + 3.0 {
        return Block::Sand;
    }
    let lens = noise(seed ^ 147, x as f32 / 9.0, z as f32 / 13.0);
    if p.bank.abs() < 4.8 && slope < 1.1 && lens > 0.39 {
        return Block::Clay;
    }
    if (p.bed > SEA as f32 + 8.0 && slope > 0.43 + 0.42 * lens)
        || (p.bed > 39.0 && slope > 0.13 && lens > 0.49)
        || p.water == Block::FreshWater
    {
        Block::Stone
    } else {
        Block::Grass
    }
}
fn site(seed: u32, x: i32, z: i32) -> (Column, Block) {
    let p = profile(seed, x, z);
    let dx = profile(seed, x + 1, z).bed - profile(seed, x - 1, z).bed;
    let dz = profile(seed, x, z + 1).bed - profile(seed, x, z - 1).bed;
    (p, surface(seed, x, z, p, vec2(dx, dz).length() * 0.5))
}

pub(super) fn populate(chunk: &mut Chunk, seed: u32) {
    let origin = chunk.origin;
    // Sample the halo once so slope classification agrees on both sides of a seam.
    const STRIDE: usize = CHUNK as usize + 2;
    let samples: Vec<_> = (0..STRIDE * STRIDE)
        .map(|i| {
            profile(
                seed,
                origin.x + (i % STRIDE) as i32 - 1,
                origin.y + (i / STRIDE) as i32 - 1,
            )
        })
        .collect();
    for dz in 0..CHUNK {
        for dx in 0..CHUNK {
            let (x, z) = (origin.x + dx, origin.y + dz);
            let i = (dz + 1) as usize * STRIDE + (dx + 1) as usize;
            let p = samples[i];
            let slope = vec2(
                samples[i + 1].bed - samples[i - 1].bed,
                samples[i + STRIDE].bed - samples[i - STRIDE].bed,
            )
            .length()
                * 0.5;
            let top = surface(seed, x, z, p, slope);
            let bed = p.bed.floor() as i32;
            let subsoil = match top {
                Block::Grass => Block::Dirt,
                other => other,
            };
            let level = match p.water {
                Block::Water => SEA,
                Block::FreshWater => p.stage,
                _ => bed,
            };
            let col = &mut chunk.cells[Chunk::index(ivec3(x, 0, z))..][..super::HEIGHT as usize];
            col[..bed as usize].fill(Block::Stone);
            col[bed.saturating_sub(2).max(0) as usize..bed as usize].fill(subsoil);
            col[bed as usize] = top;
            if level > bed {
                col[(bed + 1) as usize..=level as usize].fill(p.water);
            }
        }
    }
    decorations(chunk, seed);
}

fn decorations(chunk: &mut Chunk, seed: u32) {
    let origin = chunk.origin;
    // Replay anchors outside the chunk too, clipping each tree and log to its owned cells.
    for gz in (origin.y - 5).div_euclid(6)..=(origin.y + CHUNK + 4) / 6 {
        for gx in (origin.x - 5).div_euclid(6)..=(origin.x + CHUNK + 4) / 6 {
            let r = hash(seed ^ 451, gx, gz);
            let x = gx * 6 + (r % 5) as i32;
            let z = gz * 6 + ((r >> 6) % 5) as i32;
            let (p, top) = site(seed, x, z);
            let y = p.bed.floor() as i32 + 1;
            if top == Block::Sand && p.water == Block::Air && y <= SEA + 3 && r % 100 < 20 {
                // Wave-deposited timber follows the local shoreline and rests on sand.
                let along_x = (x - 510).abs() < (z - 508).abs();
                for n in 0..2 + (r % 3) as i32 {
                    let px = x + if along_x { n } else { 0 };
                    let pz = z + if along_x { 0 } else { n };
                    let pos = ivec3(px, y, pz);
                    let floor = profile(seed, px, pz);
                    if floor.bed.floor() as i32 + 1 != y
                        || floor.water != Block::Air
                        || floor.coast >= 8.0
                    {
                        break;
                    }
                    chunk.put(pos, Block::Driftwood);
                }
                continue;
            }
            let cover = noise(seed ^ 845, x as f32 / 54.0, z as f32 / 54.0);
            if top != Block::Grass
                || p.water != Block::Air
                || p.bank < 3.0
                || p.coast < 10.0
                || (r % 100) as f32 > 100.0 * smooth(0.25, 0.66, cover)
                || (ivec2(x, z) - start(seed)).abs().max_element() < 4
            {
                continue;
            }
            let height = 6 + ((r >> 10) % 5) as i32;
            for j in 0..height {
                chunk.put(ivec3(x, y + j, z), Block::Log);
            }
            for j in 0..6 {
                let radius: i32 = [2, 2, 1, 2, 1, 0][j];
                for dz in -radius..=radius {
                    for dx in -radius..=radius {
                        if dx.abs() + dz.abs() > radius + radius / 2 {
                            continue;
                        }
                        let pos = ivec3(x + dx, y + height - 4 + j as i32, z + dz);
                        if chunk.get(pos) == Block::Air {
                            chunk.put(pos, Block::Leaves);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Landscape, World};

    #[test]
    fn both_streams_reach_the_sea_downhill_across_chunk_seams() {
        for seed in [0, 41729, u32::MAX] {
            let mut world = World::new(Landscape::Watershed, seed, Default::default());
            for (source, end, tributary) in
                [(FORK_SOURCE, CONFLUENCE, true), (SOURCE, 989.0, false)]
            {
                let mut previous_level = i32::MAX;
                let mut reached_sea = false;
                for z in source as i32..=end as i32 {
                    let x = if tributary {
                        fork_x(seed, z as f32)
                    } else {
                        channel_x(seed, z as f32)
                    }
                    .round() as i32;
                    world.load(ivec2(x, z) / CHUNK);
                    let level = (0..super::super::HEIGHT)
                        .rev()
                        .find(|&y| world.get(ivec3(x, y, z)).liquid())
                        .unwrap_or_else(|| panic!("dry channel at {x},{z} on seed {seed}"));
                    assert!(
                        level <= previous_level
                            && (previous_level == i32::MAX || previous_level - level <= 1)
                    );
                    let block = world.get(ivec3(x, level, z));
                    if z < 870 {
                        assert_eq!(block, Block::FreshWater);
                    }
                    reached_sea |= block == Block::Water;
                    previous_level = level;
                }
                if !tributary {
                    assert!(reached_sea);
                }
            }
        }
    }

    #[test]
    fn deposits_and_vegetation_follow_the_local_terrain() {
        for seed in [33, 41729] {
            let mut counts = [0; 5];
            // Two transects cross the lower stream and shore, and the upland ridge.
            for (xs, zs) in [(25..37, 52..62), (17..27, 25..34)] {
                for cz in zs {
                    for cx in xs.clone() {
                        let mut c = Chunk::new(ivec2(cx, cz));
                        populate(&mut c, seed);
                        for dz in 0..CHUNK {
                            for dx in 0..CHUNK {
                                let (x, z) = (c.origin.x + dx, c.origin.y + dz);
                                let p = profile(seed, x, z);
                                let surface = ivec3(x, p.bed.floor() as i32, z);
                                let top = c.get(surface);
                                if top == Block::Sand {
                                    counts[0] += 1;
                                    assert!(p.coast < 8.0);
                                }
                                if top == Block::Clay {
                                    counts[1] += 1;
                                    assert!(p.bank.abs() < 4.8);
                                }
                                if top == Block::Stone && p.water == Block::Air && p.bed > 33.0 {
                                    counts[2] += 1;
                                }
                                let above = c.get(surface + IVec3::Y);
                                if above == Block::Driftwood {
                                    counts[3] += 1;
                                    assert_eq!(top, Block::Sand);
                                    assert_eq!(p.water, Block::Air);
                                }
                                if above == Block::Log {
                                    counts[4] += 1;
                                    assert_eq!(top, Block::Grass);
                                }
                            }
                        }
                    }
                }
            }
            assert!(
                counts.iter().all(|count| *count > 0),
                "seed {seed}, counts {counts:?}"
            );
        }
    }
}
