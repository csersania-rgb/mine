use super::{Block, World, CHUNK};
use macroquad::prelude::*;
use std::collections::{HashMap, HashSet, VecDeque};

const SIDES: [IVec3; 4] = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];
pub const FULL: u8 = 8;

#[derive(Default)]
pub(super) struct WaterQueue {
    active: VecDeque<IVec3>,
    queued: HashSet<IVec3>,
    waiting: HashMap<IVec2, HashSet<IVec3>>,
    elapsed: f32,
}

impl WaterQueue {
    fn push(&mut self, p: IVec3) {
        if self.queued.insert(p) {
            self.active.push_back(p);
        }
    }
    pub(super) fn wake(&mut self, p: IVec3) {
        self.push(p);
        for d in SIDES.into_iter().chain([IVec3::Y, IVec3::NEG_Y]) {
            self.push(p + d);
        }
    }
    pub(super) fn loaded(&mut self, key: IVec2) {
        if let Some(cells) = self.waiting.remove(&key) {
            for p in cells {
                self.push(p);
            }
        }
    }
}

impl World {
    pub fn water_level(&self, p: IVec3) -> u8 {
        if !self.get(p).liquid() {
            return 0;
        }
        self.flow_levels
            .get(&self.index(p))
            .copied()
            .unwrap_or(FULL)
            .clamp(1, FULL)
    }

    // Reservoir cells keep their head. A falling column fills down first and
    // spreads across a supporting floor with one eighth less head per block.
    fn supplied_water(&self, p: IVec3) -> (Block, u8) {
        let above = self.get(p + IVec3::Y);
        if above.liquid() {
            return (above, FULL);
        }
        let mut supply = (Block::Air, 0);
        for side in SIDES {
            let from = p + side;
            let level = self.water_level(from);
            if level <= supply.1 + 1 {
                continue;
            }
            if self.get(from - IVec3::Y).solid()
                || !self.flow_levels.contains_key(&self.index(from))
            {
                supply = (self.get(from), level - 1);
            }
        }
        supply
    }

    pub fn step_water(&mut self, dt: f32) -> Vec<IVec3> {
        self.water_queue.elapsed += dt.clamp(0., 0.25);
        if self.water_queue.elapsed < 0.1 {
            return Vec::new();
        }
        self.water_queue.elapsed %= 0.1;
        let mut changed = Vec::new();
        // Process one wave per tick, with bounded work even after a large edit.
        for _ in 0..self.water_queue.active.len().min(384) {
            let p = self.water_queue.active.pop_front().unwrap();
            self.water_queue.queued.remove(&p);
            if !self.in_bounds(p) {
                continue;
            }
            let key = p.xz() / CHUNK;
            if !self.chunks.contains_key(&key) {
                self.water_queue.waiting.entry(key).or_default().insert(p);
                continue;
            }
            let old = self.get(p);
            let index = self.index(p);
            let level = self.flow_levels.get(&index).copied();
            if old.solid() || (old.liquid() && level.is_none()) {
                continue;
            }
            // Unloaded neighbours are unknown, never dry banks or free outlets.
            if let Some(missing) = SIDES
                .iter()
                .map(|d| p + *d)
                .filter(|n| self.in_bounds(*n))
                .map(|n| n.xz() / CHUNK)
                .find(|k| !self.chunks.contains_key(k))
            {
                self.water_queue
                    .waiting
                    .entry(missing)
                    .or_default()
                    .insert(p);
                continue;
            }
            let (water, next) = self.supplied_water(p);
            if level.unwrap_or(0) == next && (next == 0 || old == water) {
                continue;
            }
            if old != water && !self.edit(p, water) {
                continue;
            }
            if next > 0 {
                std::sync::Arc::make_mut(&mut self.flow_levels).insert(index, next);
            }
            self.water_queue.wake(p);
            changed.push(p);
        }
        changed
    }
}
