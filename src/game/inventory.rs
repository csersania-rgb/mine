use crate::{blocks::Block, world::World};
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Debug)]
pub struct Stack {
    pub block: Block,
    pub count: u8,
}
impl Stack {
    pub fn take(&mut self) {
        self.count = self.count.saturating_sub(1);
        if self.count == 0 {
            *self = Self::default();
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct DropItem {
    pub stack: Stack,
    pub pos: [f32; 3],
    fall: f32,
    delay: f32,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub slots: Vec<Stack>,
    pub drops: Vec<DropItem>,
    pub time: u16,
    pub speed: f32,
    pub flight: Option<bool>,
    pub flow_levels: std::sync::Arc<BTreeMap<u64, u8>>,
    pub facing: std::sync::Arc<BTreeMap<u64, u8>>,
}
impl Default for Progress {
    fn default() -> Self {
        Self {
            slots: vec![Stack::default(); 41],
            drops: vec![],
            time: 6000,
            speed: 1.,
            flight: None,
            flow_levels: Default::default(),
            facing: Default::default(),
        }
    }
}
impl Progress {
    pub fn normalize(&mut self) {
        self.time %= 24000;
        self.slots.resize(41, Stack::default());
        for s in &mut self.slots {
            s.count = s.count.min(64);
            if s.count == 0 || s.block == Block::Air {
                *s = Stack::default()
            }
        }
    }
    pub fn give(&mut self, mut stack: Stack) -> u8 {
        for filled in [true, false] {
            for slot in &mut self.slots[..36] {
                if (filled && slot.block == stack.block && slot.count < 64)
                    || (!filled && slot.count == 0)
                {
                    let n = (64 - slot.count).min(stack.count);
                    slot.block = stack.block;
                    slot.count += n;
                    stack.count -= n;
                    if stack.count == 0 {
                        return 0;
                    }
                }
            }
        }
        stack.count
    }
    pub fn transfer(&mut self, from: usize, to: usize) {
        if from == to || !(to < 36 || to == 40) || !(from < 36 || from == 40) {
            return;
        }
        let source = self.slots[from];
        let dest = self.slots[to];
        if source.count == 0 {
            return;
        }
        if dest.block == source.block {
            let amount = (64 - dest.count).min(source.count);
            self.slots[to].count += amount;
            self.slots[from].count -= amount;
            if self.slots[from].count == 0 {
                self.slots[from] = Stack::default()
            }
        } else {
            self.slots.swap(from, to)
        }
    }
    pub fn toss(&mut self, from: usize, entire: bool, pos: Vec3) {
        let stack = self.slots[from];
        if stack.count == 0 {
            return;
        }
        let count = if entire {
            self.slots[from] = Stack::default();
            stack.count
        } else {
            self.slots[from].take();
            1
        };
        self.drops.push(DropItem {
            stack: Stack {
                block: stack.block,
                count,
            },
            pos: pos.to_array(),
            fall: 1.,
            delay: 1.,
        });
    }
    pub fn drop_block(&mut self, block: Block, p: IVec3) {
        let pos = p.as_vec3() + Vec3::splat(0.5);
        if let Some(drop) = self.drops.iter_mut().find(|d| {
            d.stack.block == block
                && d.stack.count < 64
                && pos.distance_squared(Vec3::from_array(d.pos)) <= 1.5
        }) {
            drop.stack.count += 1;
            drop.delay = 0.6;
            return;
        }
        self.drops.push(DropItem {
            stack: Stack { block, count: 1 },
            pos: pos.to_array(),
            fall: 0.65,
            delay: 0.6,
        });
    }
    pub fn tick(&mut self, world: &World, feet: Vec3, dt: f32) {
        let mut drops = std::mem::take(&mut self.drops);
        drops.retain_mut(|d| {
            let mut pos = Vec3::from_array(d.pos);
            if pos.distance_squared(feet) > 128. * 128. {
                return true;
            }
            let dt = dt.clamp(0., 0.05);
            d.delay -= dt;
            d.fall = (d.fall - 18. * dt).max(-14.);
            let next = pos.y + d.fall * dt;
            if world.obstructs(vec3(pos.x, next - 0.14, pos.z).floor().as_ivec3()) {
                d.fall = 0.;
            } else {
                pos.y = next;
            }
            d.pos = pos.to_array();
            if d.delay <= 0. && pos.distance_squared(feet + Vec3::Y * 0.65) < 2.25 {
                d.stack.count = self.give(d.stack);
            }
            d.stack.count > 0
        });
        self.drops = drops;
    }
}
