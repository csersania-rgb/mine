pub mod avatar;
use crate::world::World;
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

const RADIUS: f32 = 0.29;
const HEIGHT: f32 = 1.78;
const CROUCHED_HEIGHT: f32 = 1.35;
const GAP: f32 = 0.001;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Pose {
    pub feet: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    #[serde(default)]
    pub crouched: bool,
}

pub struct Motion {
    pub strafe: f32,
    pub forward: f32,
    pub sprint: bool,
    pub crouch: bool,
    pub jump: bool,
}

pub struct Player {
    pub feet: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub grounded: bool,
    pub creative: bool,
    pub flying: bool,
    pub crouched: bool,
    pub speed: f32,
    remainder: Vec3,
    velocity_y: f32,
    step_distance: f32,
}

impl Player {
    pub fn spawn(world: &World, pose: Option<Pose>) -> Self {
        let direction = world.start_basis() * vec2(0.60_f32.sin(), -0.60_f32.cos());
        let mut player = Self {
            feet: world.spawn(),
            yaw: if world.landscape == crate::world::Landscape::Classic {
                2.4
            } else {
                direction.x.atan2(-direction.y)
            },
            pitch: -0.14,
            grounded: false,
            creative: false,
            flying: false,
            crouched: false,
            speed: 1.,
            remainder: Vec3::ZERO,
            velocity_y: 0.0,
            step_distance: 0.0,
        };
        if let Some(p) = pose {
            let feet = Vec3::from_array(p.feet);
            if feet.is_finite()
                && feet.y >= world.landscape.bottom() as f32
                && feet.y <= world.landscape.top() as f32 + 8.0
                && p.yaw.is_finite()
                && p.pitch.is_finite()
                && !Self::overlaps(world, feet, CROUCHED_HEIGHT)
            {
                player.crouched = p.crouched || Self::collides(world, feet);
                player.feet = feet;
                player.yaw = p.yaw;
                player.pitch = p.pitch.clamp(-1.54, 1.54);
            }
        }
        player
    }

    pub fn pose(&self) -> Pose {
        Pose {
            feet: self.feet.to_array(),
            yaw: self.yaw,
            pitch: self.pitch,
            crouched: self.crouched,
        }
    }
    pub fn eye(&self) -> Vec3 {
        self.feet + Vec3::Y * if self.crouched { 1.05 } else { 1.59 }
    }
    pub fn direction(&self) -> Vec3 {
        vec3(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            -self.yaw.cos() * self.pitch.cos(),
        )
    }

    fn bounds(feet: Vec3, height: f32) -> (IVec3, IVec3) {
        let min = feet + vec3(-RADIUS, 0.0, -RADIUS);
        let max = feet + vec3(RADIUS, height, RADIUS);
        // The upper face is exclusive, including at large map coordinates.
        (min.floor().as_ivec3(), max.ceil().as_ivec3() - IVec3::ONE)
    }

    fn collides(world: &World, feet: Vec3) -> bool {
        Self::overlaps(world, feet, HEIGHT)
    }
    fn obstacle(world: &World, feet: Vec3, height: f32, cell: IVec3) -> Option<(Vec3, Vec3)> {
        if !world.obstructs(cell) {
            return None;
        }
        let bounds = world
            .detail_bounds(cell, world.get(cell))
            .unwrap_or((cell.as_vec3(), cell.as_vec3() + Vec3::ONE));
        let lo = feet - vec3(RADIUS, 0., RADIUS);
        let hi = feet + vec3(RADIUS, height, RADIUS);
        (lo.cmplt(bounds.1).all() && hi.cmpgt(bounds.0).all()).then_some(bounds)
    }
    fn overlaps(world: &World, feet: Vec3, height: f32) -> bool {
        let (a, b) = Self::bounds(feet, height);
        for y in a.y..=b.y {
            for z in a.z..=b.z {
                for x in a.x..=b.x {
                    if Self::obstacle(world, feet, height, ivec3(x, y, z)).is_some() {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn occupies(&self, block: IVec3) -> bool {
        let (a, b) = Self::bounds(self.feet, self.height());
        block.cmpge(a).all() && block.cmple(b).all()
    }

    fn move_axis(&mut self, world: &World, axis: usize, distance: f32) -> bool {
        if distance == 0.0 {
            return false;
        }
        let mut next = self.feet;
        // Carry fractions smaller than a world-coordinate ULP into the next substep.
        let requested = distance + self.remainder[axis];
        next[axis] += requested;
        self.remainder[axis] = requested - (next[axis] - self.feet[axis]);
        if next[axis] == self.feet[axis] {
            return false;
        }
        if axis != 1
            && self.crouched
            && self.grounded
            && !Self::overlaps(world, next - Vec3::Y * 0.12, self.height())
        {
            return true;
        }
        let height = self.height();
        let (a, b) = Self::bounds(next, height);
        let lower = if axis == 1 { 0. } else { RADIUS };
        let upper = if axis == 1 { height } else { RADIUS };
        let mut resolved = next[axis];
        let mut contact = false;
        for x in a.x..=b.x {
            for y in a.y..=b.y {
                for z in a.z..=b.z {
                    if let Some((lo, hi)) = Self::obstacle(world, next, height, ivec3(x, y, z)) {
                        contact = true;
                        resolved = if distance > 0. {
                            resolved.min(lo[axis] - upper - GAP).max(self.feet[axis])
                        } else {
                            resolved.max(hi[axis] + lower + GAP).min(self.feet[axis])
                        };
                    }
                }
            }
        }
        self.feet[axis] = resolved;
        if contact {
            self.remainder[axis] = 0.;
        }
        contact
    }

    fn height(&self) -> f32 {
        if self.crouched {
            CROUCHED_HEIGHT
        } else {
            HEIGHT
        }
    }
    pub fn teleport(&mut self, w: &World, p: Vec3) -> bool {
        if Self::overlaps(w, p, self.height()) {
            return false;
        }
        self.feet = p;
        self.remainder = Vec3::ZERO;
        self.velocity_y = 0.;
        self.grounded = false;
        true
    }
    pub fn toggle_flight(&mut self) {
        self.flying = self.creative && !self.flying;
        self.velocity_y = 0.;
    }
    pub fn command(&mut self, input: &str) -> &'static str {
        match input.trim().to_ascii_lowercase().as_str() {
            "/cm" => {
                self.creative = !self.creative;
                self.flying = self.creative;
                self.velocity_y = 0.;
                self.step_distance = 0.;
                if self.creative {
                    "Креатив включён"
                } else {
                    "Креатив выключен"
                }
            }
            "/help" => "/cm — переключить креатив",
            _ => "Неизвестная команда. Введите /help",
        }
    }

    /// Small substeps keep the player from tunnelling through a block at low frame rates.
    pub fn update(&mut self, world: &World, motion: &Motion, dt: f32) -> bool {
        let dt = dt.clamp(0.0, 0.1);
        let steps = (dt * 120.0).ceil().max(1.0) as usize;
        let step = dt / steps as f32;
        let heading = vec3(self.yaw.sin(), 0., -self.yaw.cos());
        let horizontal = heading * motion.forward + heading.cross(Vec3::Y) * motion.strafe;
        self.crouched =
            (!self.flying && motion.crouch) || (self.crouched && Self::collides(world, self.feet));
        if self.creative && self.flying {
            let vertical = i32::from(motion.jump) - i32::from(motion.crouch);
            let delta = (horizontal + Vec3::Y * vertical as f32).normalize_or_zero()
                * (11. * step * self.speed);
            let ceiling = world.landscape.top() as f32 + 2.;
            self.grounded = false;
            for _ in 0..steps {
                self.move_axis(world, 0, delta.x);
                self.move_axis(world, 2, delta.z);
                self.move_axis(world, 1, delta.y.min(ceiling - self.feet.y));
            }
            return false;
        }
        let waist = self.feet + Vec3::Y * 0.65;
        let cell = waist.floor().as_ivec3();
        let level = world.water_level(cell);
        let water = level > 0
            && (world.get(cell + IVec3::Y).liquid()
                || waist.y - (cell.y as f32) < f32::from(level) * 0.875 / 8.);
        let current = if water {
            world.water_profile(cell).1
        } else {
            Vec2::ZERO
        };
        let speed = if water {
            4.8
        } else if motion.crouch {
            2.0
        } else if motion.sprint {
            7.2
        } else {
            4.25
        };
        let walk = horizontal.normalize_or_zero() * speed * self.speed
            + vec3(current.x, 0., current.y) * 1.1;
        if motion.jump && (self.grounded || water) {
            self.velocity_y = if water && world.get(self.eye().floor().as_ivec3()).liquid() {
                4.5
            } else if water {
                9.6
            } else {
                8.3
            };
        }
        let start = self.feet;
        for _ in 0..steps {
            self.move_axis(world, 0, walk.x * step);
            self.move_axis(world, 2, walk.z * step);
            self.velocity_y = (self.velocity_y - if water { 12.0 } else { 24.0 } * step)
                .max(if water { -4.6 } else { -33.0 });
            let dy = self.velocity_y * step;
            let contact = self.move_axis(world, 1, dy);
            self.grounded = contact && dy < 0.0;
            if contact {
                self.velocity_y = 0.0;
            }
        }
        self.grounded = self.velocity_y <= 0.0
            && Self::overlaps(world, self.feet - Vec3::Y * (GAP + 0.001), self.height());
        if self.grounded {
            self.step_distance += (self.feet - start).xz().length();
        }
        if self.step_distance > 1.85 {
            self.step_distance = 0.0;
            return true;
        }
        false
    }
}
