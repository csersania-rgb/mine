use super::{
    noise::hash,
    regions::{self, Biome, Column, Region},
    CHUNK,
};
use crate::blocks::Block;
use macroquad::prelude::*;

pub(super) fn anchor(
    seed: u32,
    gx: i32,
    gz: i32,
    start: IVec2,
    mainland: bool,
) -> Option<(IVec3, i32, bool, u32)> {
    let r = hash(seed ^ 123, gx, gz);
    let x = gx * 8 + (r % 7) as i32;
    let z = gz * 8 + ((r >> 4) % 7) as i32;
    let c = Column::at(seed, x, z, mainland);
    let density = match c.biome {
        Biome::Woodland => 85,
        Biome::Taiga => 70,
        Biome::Floodplain => 18,
        Biome::Meadow => 9,
        _ => 0,
    };
    if c.bed != c.level
        || r % 100 >= density
        || !matches!(c.surface, Block::Moss | Block::Grass)
        || (ivec2(x, z) - start).abs().max_element() < 6
    {
        return None;
    }
    let pine = c.biome == Biome::Taiga || (c.biome == Biome::Woodland && r.is_multiple_of(4));
    let feet = ivec3(x, c.bed + 1, z);
    let h = if pine {
        12 + (r % 7) as i32
    } else {
        8 + (r % 5) as i32
    };
    Some((feet, h, pine, r))
}

// Tree anchors are replayed in neighbours so entire branches survive streaming.
pub(super) fn populate(region: &mut Region, origin: IVec2, seed: u32, mainland: bool) {
    let start = regions::start(seed);
    for gz in (origin.y - 13).div_euclid(8)..=(origin.y + CHUNK + 6) / 8 {
        for gx in (origin.x - 13).div_euclid(8)..=(origin.x + CHUNK + 6) / 8 {
            let Some((feet, h, pine, r)) = anchor(seed, gx, gz, start, mainland) else {
                continue;
            };
            let bark = Block::tree_bark(pine, r);
            let (roots, knots) = if bark == Block::BirchLog {
                (
                    [
                        Block::BirchRootHalf,
                        Block::BirchRootQuarter,
                        Block::BirchRootSixth,
                    ],
                    [
                        Block::BirchKnotHalf,
                        Block::BirchKnotQuarter,
                        Block::BirchKnotSixth,
                    ],
                )
            } else {
                (
                    [Block::RootHalf, Block::RootQuarter, Block::RootSixth],
                    [Block::KnotHalf, Block::KnotQuarter, Block::KnotSixth],
                )
            };
            let mut place = |p: IVec3, b: Block| {
                let local = p.xz() - origin;
                if local.min_element() < 0
                    || local.max_element() >= CHUNK
                    || p.y <= region.column(p.xz()).level
                {
                    return;
                }
                region.highest = region.highest.max(p.y);
                if matches!(b, Block::OakLeaves | Block::Leaves) {
                    region.objects.entry(p).or_insert(b);
                } else if (p.xz() == feet.xz() && b == bark)
                    || !matches!(region.objects.get(&p), Some(Block::Log | Block::BirchLog))
                {
                    region.objects.insert(p, b);
                }
            };
            for (i, dir) in [IVec3::X, IVec3::NEG_Z, IVec3::NEG_X, IVec3::Z]
                .into_iter()
                .enumerate()
            {
                let root = feet + dir;
                let col = Column::at(seed, root.x, root.z, mainland);
                if col.bed == col.level && (col.bed + 1 - root.y).abs() <= 1 {
                    place(
                        ivec3(root.x, col.bed + 1, root.z),
                        roots[((r >> (2 * i)) % 3) as usize],
                    );
                }
                if ((r >> i) & 3) == 0 {
                    place(
                        feet + dir + IVec3::Y * (3 + i as i32),
                        knots[((r >> (4 + i)) % 3) as usize],
                    );
                }
            }
            for y in 0..(if pine { h - 2 } else { h }) {
                place(feet + IVec3::Y * y, bark);
            }
            if pine {
                // Successive whorls shorten towards the leader. A bare lower trunk lets light through.
                place(feet + IVec3::Y * (h + 1), Block::Leaves);
                for y in 3..=h {
                    let scale = (h - y) as f32 / (h - 3) as f32;
                    let radius = 0.65 + scale * if (y - 3) % 3 == 0 { 3.45 } else { 2.35 };
                    for dz in -4..=4 {
                        for dx in -4..=4 {
                            let irregular = (hash(r ^ y as u32, dx, dz) % 24) as f32 * 0.025;
                            if vec2(dx as f32, dz as f32).length() + irregular <= radius {
                                place(feet + ivec3(dx, y, dz), Block::Leaves);
                            }
                        }
                    }
                }
            } else {
                // Grow oblique limbs from staggered forks with an individual crown at each tip.
                for branch in 0..6 {
                    let angle = branch as f32 * 2.4 + (r % 628) as f32 * 0.01;
                    let reach = if branch == 5 {
                        0.0
                    } else {
                        2.0 + (hash(r, branch, 7) % 16) as f32 * 0.1
                    };
                    let base = h - 6 + branch / 2;
                    let tip = ivec3(
                        (angle.cos() * reach).round() as i32,
                        base + 3,
                        (angle.sin() * reach).round() as i32,
                    );
                    let mut previous = ivec3(0, base, 0);
                    for j in 1..=4 {
                        let t = j as f32 / 4.;
                        let segment =
                            vec3(tip.x as f32 * t, base as f32 + 3. * t, tip.z as f32 * t)
                                .round()
                                .as_ivec3();
                        let delta = segment - previous;
                        previous = segment;
                        if segment.xz() == IVec2::ZERO || delta == IVec3::ZERO {
                            continue;
                        }
                        let wood = if delta.x == 0 && delta.z == 0 {
                            bark
                        } else {
                            bark.branch(
                                delta.x.abs() > delta.z.abs()
                                    || (delta.x.abs() == delta.z.abs()
                                        && tip.x.abs() > tip.z.abs()),
                            )
                        };
                        place(feet + segment, wood);
                    }
                    for dy in -2..=3 {
                        for dz in -3..=3 {
                            for dx in -3..=3 {
                                let lens =
                                    vec3(dx as f32 / 2.65, dy as f32 / 2.3, dz as f32 / 2.65)
                                        .length_squared();
                                if lens
                                    < 0.83
                                        + (hash(r ^ branch as u32, dx + dy * 9, dz) % 37) as f32
                                            * 0.01
                                {
                                    place(feet + tip + ivec3(dx, dy, dz), Block::OakLeaves);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
