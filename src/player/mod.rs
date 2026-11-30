pub mod avatar;
use crate::world::World;
use macroquad::prelude::*;
use serde::{Deserialize, Serialize};

const RADIUS: f32 = 0.29;
const HEIGHT: f32 = 1.78;
const GAP: f32 = 0.001;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Pose {
    pub feet: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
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
                && !Self::collides(world, feet)
            {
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
        }
    }
    pub fn eye(&self) -> Vec3 {
        self.feet + Vec3::Y * 1.59
    }
    pub fn direction(&self) -> Vec3 {
        vec3(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            -self.yaw.cos() * self.pitch.cos(),
        )
    }

    fn bounds(feet: Vec3) -> (IVec3, IVec3) {
        let min = feet + vec3(-RADIUS, 0.0, -RADIUS);
        let max = feet + vec3(RADIUS, HEIGHT, RADIUS);
        // The upper face is exclusive, including at large map coordinates.
        (min.floor().as_ivec3(), max.ceil().as_ivec3() - IVec3::ONE)
    }

    fn collides(world: &World, feet: Vec3) -> bool {
        let (a, b) = Self::bounds(feet);
        for y in a.y..=b.y {
            for z in a.z..=b.z {
                for x in a.x..=b.x {
                    if world.obstructs(ivec3(x, y, z)) {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn occupies(&self, block: IVec3) -> bool {
        let (a, b) = Self::bounds(self.feet);
        block.cmpge(a).all() && block.cmple(b).all()
    }

    fn move_axis(&mut self, world: &World, axis: usize, distance: f32) -> bool {
        if distance == 0.0 {
            return false;
        }
        let mut next = self.feet;
        next[axis] += distance;
        if !Self::collides(world, next) {
            self.feet = next;
            return false;
        }
        let (a, b) = Self::bounds(next);
        let lower = if axis == 1 { 0.0 } else { RADIUS };
        let upper = if axis == 1 { HEIGHT } else { RADIUS };
        self.feet[axis] = if distance > 0.0 {
            b[axis] as f32 - upper - GAP
        } else {
            (a[axis] + 1) as f32 + lower + GAP
        };
        true
    }

    pub fn command(&mut self, input: &str) -> &'static str {
        match input.trim().to_ascii_lowercase().as_str() {
            "/cm" => {
                self.creative = !self.creative;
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
        if self.creative {
            let vertical = i32::from(motion.jump) - i32::from(motion.crouch);
            let delta = (horizontal + Vec3::Y * vertical as f32).normalize_or_zero() * (11. * step);
            let ceiling = world.landscape.top() as f32 + 2.;
            self.grounded = false;
            for _ in 0..steps {
                self.move_axis(world, 0, delta.x);
                self.move_axis(world, 2, delta.z);
                self.move_axis(world, 1, delta.y.min(ceiling - self.feet.y));
            }
            return false;
        }
        let water = world
            .get((self.feet + Vec3::Y * 0.65).floor().as_ivec3())
            .liquid();
        let speed = if water {
            3.1
        } else if motion.crouch {
            2.0
        } else if motion.sprint {
            7.2
        } else {
            4.25
        };
        let walk = horizontal.normalize_or_zero() * speed;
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
            self.velocity_y = (self.velocity_y - if water { 7.0 } else { 24.0 } * step)
                .max(if water { -2.0 } else { -33.0 });
            let dy = self.velocity_y * step;
            let contact = self.move_axis(world, 1, dy);
            self.grounded = contact && dy < 0.0;
            if contact {
                self.velocity_y = 0.0;
            }
        }
        self.grounded =
            self.velocity_y <= 0.0 && Self::collides(world, self.feet - Vec3::Y * (GAP + 0.001));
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
