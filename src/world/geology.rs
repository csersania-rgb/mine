use super::{
    noise::{hash, noise},
    Landscape,
};
use crate::blocks::Block;
use macroquad::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Province {
    Basin,
    Carbonate,
    Granite,
    Folded,
    Volcanic,
    Mafic,
    Craton,
}

#[derive(Clone, Copy)]
pub struct Geology {
    pub province: Province,
    offset: i32,
    facies: u32,
    pub boundary_distance: f32,
}

impl Geology {
    pub fn at(seed: u32, x: i32, z: i32) -> Self {
        let (fx, fz) = (x as f32, z as f32);
        let gx = (fx + 210.0 * noise(seed ^ 21, fx / 670.0, fz / 670.0)) / 760.0;
        let gz = (fz + 250.0 * noise(seed ^ 100, fx / 530.0, fz / 530.0)) / 760.0;
        let facies = hash(seed ^ 303, gx.floor() as i32, gz.floor() as i32);
        let province = [
            Province::Basin,
            Province::Carbonate,
            Province::Granite,
            Province::Folded,
            Province::Volcanic,
            Province::Mafic,
            Province::Craton,
        ][(facies % 7) as usize];
        let offset =
            (fx * 0.035 + fz * 0.024 + 52.0 * noise(seed ^ 46, fx / 112.0, fz / 112.0)) as i32;
        Self {
            province,
            offset,
            facies,
            boundary_distance: 760.
                * gx.fract()
                    .min(1. - gx.fract())
                    .min(gz.fract().min(1. - gz.fract())),
        }
    }
    pub(super) fn plateau(self, landscape: Landscape) -> bool {
        self.province == Province::Volcanic
            && (!matches!(landscape, Landscape::MainlandV7 | Landscape::Mainland)
                || (self.facies / 7).is_multiple_of(3))
    }
    pub fn rock(self, seed: u32, p: IVec3, surface: i32, landscape: Landscape) -> Block {
        use Block::*;
        let mainland = landscape != Landscape::Continent;
        let revised = landscape.revised_biomes();
        let depth = surface - p.y;
        let layer = (p.y + self.offset).rem_euclid(112);
        let host = match self.province {
            Province::Basin => match layer {
                0..=3 if depth > 80 => Coal,
                0..=5 => Lignite,
                6..=23 => Shale,
                24..=39 => Conglomerate,
                40..=62 => YellowSandstone,
                63..=78 => OchreSandstone,
                79..=96 => RedSandstone,
                _ => Limestone,
            },
            Province::Carbonate => match layer {
                0..=3 => Gypsum,
                // Weathering removes exposed salt; thicker beds survive at depth.
                13..=23 if !revised || depth >= 32 => Halite,
                16..=18 if noise(seed ^ 817, p.x as f32 / 34., p.z as f32 / 34.) > 0.80 => Halite,
                24..=44 => Chalk,
                45..=58 => Shale,
                _ => Limestone,
            },
            Province::Granite => {
                if layer < 27 {
                    Diorite
                } else {
                    Granite
                }
            }
            Province::Folded => match layer {
                0..=22 => Marble,
                23..=56 => Quartzite,
                _ => Gneiss,
            },
            Province::Volcanic => match layer {
                0..=8 if !revised => Obsidian,
                1..=3 if noise(seed ^ 1729, p.x as f32 / 41., p.z as f32 / 41.) > 0.72 => Obsidian,
                9..=37 => Andesite,
                _ => Basalt,
            },
            Province::Mafic => {
                if depth < 20 && layer < 56 {
                    Basalt
                } else {
                    Gabbro
                }
            }
            Province::Craton => {
                if layer < 41 {
                    Granite
                } else {
                    Gneiss
                }
            }
        };
        // Kimberlite pipes cross the basement strata and can carry sparse diamond crystals.
        let pipe = hash(seed ^ 691, p.x.div_euclid(96), p.z.div_euclid(96));
        let dx = p.x.rem_euclid(96) - 30 - (pipe % 37) as i32;
        let dz = p.z.rem_euclid(96) - 30 - ((pipe >> 8) % 37) as i32;
        if self.province == Province::Craton && dx * dx + dz * dz < 90 && depth > 16 {
            return if hash(pipe ^ p.y as u32, p.x, p.z) % 127 == 1 {
                Diamond
            } else {
                Kimberlite
            };
        }
        // A mineral lens has one centre, size and composition across all chunk boundaries.
        let y = p.y + self.offset;
        let body = hash(
            seed ^ (y.div_euclid(12) as u32).wrapping_mul(193),
            p.x / 24,
            p.z / 24,
        );
        if mainland && depth < 8 && !body.is_multiple_of(9) {
            return host;
        }
        if mainland
            && depth > 2
            && depth < 36
            && matches!(self.province, Province::Granite | Province::Craton)
            && layer < 12
        {
            return Stone;
        }
        let dx = (p.x % 24 - 7 - (body % 10) as i32) as f32 / 6.5;
        let dz = (p.z % 24 - 7 - ((body >> 5) % 10) as i32) as f32 / 4.5;
        let dy = (y.rem_euclid(12) - 5) as f32 / 2.4;
        if dx * dx + dz * dz + dy * dy > 1.0 {
            return host;
        }
        let choice = (body ^ self.facies) % 12;
        match self.province {
            Province::Basin
                if depth > 25
                    && matches!(host, YellowSandstone | RedSandstone | OchreSandstone)
                    && choice < 6 =>
            {
                Oil
            }
            Province::Basin if choice < 4 => Hematite,
            Province::Carbonate => match choice {
                0..=2 => Galena,
                3..=5 => Sphalerite,
                6 => Silver,
                _ => host,
            },
            Province::Granite => match choice {
                0..=2 => Cassiterite,
                3 => Uranium,
                4 => Gold,
                5..=6 => Chalcopyrite,
                _ => host,
            },
            Province::Folded => match choice {
                0..=2 => Magnetite,
                3..=5 => Hematite,
                6 => Gold,
                7 => Silver,
                _ => host,
            },
            Province::Volcanic => match choice {
                0..=4 if depth < 18 => Sulfur,
                5..=8 if depth < 25 => Malachite,
                5..=8 => Chalcopyrite,
                _ => host,
            },
            Province::Mafic => match choice {
                0..=2 => Nickel,
                3 => Cobalt,
                4 => Platinum,
                5..=6 => Titanium,
                7 => Magnetite,
                _ => host,
            },
            _ => host,
        }
    }
}
