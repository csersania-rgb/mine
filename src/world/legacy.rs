//! Terrain recipe used by 0.1.0 saves. Coordinates and iteration order are part of the save format.
use super::{
    noise::{hash, noise},
    Chunk, HEIGHT, SEA,
};
use crate::blocks::Block;
use macroquad::prelude::*;
pub const SIZE: i32 = 128;
fn elevation(seed: u32, x: i32, z: i32) -> i32 {
    let (x, z) = (x as f32, z as f32);
    let dx = (x - 63.0) / 58.0;
    let dz = (z - 65.0) / 57.0;
    let coast = 1.0 - (dx * dx + dz * dz).sqrt();
    let broad = noise(seed, x / 28.0, z / 28.0);
    let detail = noise(seed ^ 39, x / 9.0, z / 9.0);
    let ridge = (1.0 - ((x - 78.0).powi(2) / 1000.0 + (z - 55.0).powi(2) / 700.0)).max(0.0);
    (SEA as f32 - 5.0 + coast * 22.0 + (broad - 0.42) * 15.0 + detail * 3.6 + ridge * 12.0)
        .floor()
        .clamp(2.0, (HEIGHT - 13) as f32) as i32
}

fn surface(seed: u32, x: i32, z: i32, h: i32) -> Block {
    if h <= SEA + 1 {
        Block::Sand
    } else if h > SEA + 22 && noise(seed ^ 871, x as f32 / 7.0, z as f32 / 7.0) > 0.38 {
        Block::Stone
    } else {
        Block::Grass
    }
}
pub(super) fn overview(seed: u32, x: i32, z: i32) -> (i32, Block) {
    let h = elevation(seed, x, z);
    if h < SEA {
        (SEA, Block::Water)
    } else {
        (h, surface(seed, x, z, h))
    }
}
pub fn populate(world: &mut Chunk, seed: u32) {
    let origin = world.origin;
    for z in origin.y..origin.y + super::CHUNK {
        for x in origin.x..origin.x + super::CHUNK {
            let h = elevation(seed, x, z);
            let surface = surface(seed, x, z, h);
            for y in 0..=h.max(SEA) {
                let block = if y > h {
                    Block::Water
                } else if y == h {
                    surface
                } else if y < h - 3 || surface == Block::Stone {
                    Block::Stone
                } else if surface == Block::Sand {
                    Block::Sand
                } else {
                    Block::Dirt
                };
                world.put(ivec3(x, y, z), block);
            }
        }
    }

    // Jitter one candidate per cell so neighbouring trunks have room for their crowns.
    for cz in ((origin.y - 5) / 6).max(1)..=((origin.y + super::CHUNK + 1) / 6).min(SIZE / 6 - 2) {
        for cx in
            ((origin.x - 5) / 6).max(1)..=((origin.x + super::CHUNK + 1) / 6).min(SIZE / 6 - 2)
        {
            let r = hash(seed ^ 451, cx, cz);
            let x = cx * 6 + (r % 4) as i32;
            let z = cz * 6 + ((r >> 6) % 4) as i32;
            let h = elevation(seed, x, z);
            if surface(seed, x, z, h) != Block::Grass
                || h <= SEA + 2
                || r % 100 < 32
                || ((x - 64).abs() < 5 && (z - 83).abs() < 5)
            {
                continue;
            }
            let trunk = 5 + ((r >> 12) % 4) as i32;
            for y in 1..=trunk {
                world.put(ivec3(x, h + y, z), Block::Log);
            }
            for layer in 0..=4 {
                let radius: i32 = [2, 2, 1, 1, 0][layer];
                for dz in -radius..=radius {
                    for dx in -radius..=radius {
                        if radius > 0 && dx.abs() + dz.abs() == 2 * radius {
                            continue;
                        }
                        let p = ivec3(x + dx, h + trunk - 3 + layer as i32, z + dz);
                        if world.get(p) == Block::Air {
                            world.put(p, Block::Leaves);
                        }
                    }
                }
            }
        }
    }
}
