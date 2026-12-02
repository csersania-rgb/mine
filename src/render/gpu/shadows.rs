use super::{batch::Batch, glutil::Program, targets::Target};
use macroquad::prelude::*;

pub unsafe fn depth_target(size: i32) -> Target {
    let target = Target::new(size, size, true, 0);
    target.depth.as_ref().unwrap().bind(6, gl::TEXTURE_2D);
    gl::TexParameteri(
        gl::TEXTURE_2D,
        gl::TEXTURE_COMPARE_MODE,
        gl::COMPARE_REF_TO_TEXTURE as _,
    );
    target
}
pub fn projection(target: Vec3, origin: Vec3, sun: Vec3, radius: f32, pixels: f32) -> Mat4 {
    let right = Vec3::Y.cross(sun).normalize();
    let up = sun.cross(right);
    let scale = pixels / (radius * 2.);
    let snap = |a: f32| (a * scale).round() / scale - a;
    let focus = target - origin + right * snap(target.dot(right)) + up * snap(target.dot(up));
    Mat4::orthographic_rh_gl(-radius, radius, -radius, radius, 0.1, 1600.)
        * Mat4::look_at_rh(focus + sun * 800., focus, Vec3::Y)
}
#[derive(Clone, Copy, PartialEq)]
pub struct Key {
    pub anchor: IVec3,
    pub time: u16,
    pub world: u64,
    pub edits: u64,
    pub geometry: u64,
}
pub struct Cascade {
    maps: [Target; 2],
    active: usize,
    radius: f32,
    published: Option<Key>,
    building: Option<Key>,
    tile: i32,
}
impl Cascade {
    pub unsafe fn new(size: i32, radius: f32) -> Self {
        Self {
            maps: [depth_target(size), depth_target(size)],
            active: 0,
            radius,
            published: None,
            building: None,
            tile: 0,
        }
    }
    pub fn bind(&self, unit: u32) {
        unsafe {
            self.maps[self.active]
                .depth
                .as_ref()
                .unwrap()
                .bind(unit, gl::TEXTURE_2D);
        }
    }
    pub unsafe fn update(
        &mut self,
        key: Key,
        eye: Vec3,
        batch: &Batch,
        shaders: (&Program, &Program),
        refresh: bool,
    ) -> Mat4 {
        let origin = eye.floor();
        let size = self.maps[0].w;
        let matrix = |k: Key| {
            projection(
                k.anchor.as_vec3(),
                origin,
                super::super::light_direction(k.time),
                self.radius,
                size as f32,
            )
        };
        let reset = self.published.is_none_or(|k| {
            k.world != key.world
                || k.time
                    .abs_diff(key.time)
                    .min(24000 - k.time.abs_diff(key.time))
                    > 1000
                || (k.anchor - key.anchor).abs().max_element() > self.radius as i32
        });
        if reset {
            self.maps[self.active].bind();
            gl::Clear(gl::DEPTH_BUFFER_BIT);
            batch.draw(
                shaders.0,
                shaders.1,
                matrix(key),
                eye,
                true,
                self.radius * 2.6,
            );
            self.published = Some(key);
            self.building = None;
        } else {
            let old = self.published.unwrap();
            if self.building.is_none()
                && (old.anchor != key.anchor
                    || old.time != key.time
                    || old.edits != key.edits
                    || (refresh && old.geometry != key.geometry))
            {
                self.building = Some(key);
                self.tile = 0;
            }
            if let Some(pending) = self.building {
                let dst = 1 - self.active;
                self.maps[dst].bind();
                let side = 8;
                let x = self.tile % side;
                let y = self.tile / side;
                let span = size / side;
                gl::Viewport(x * span, y * span, span, span);
                gl::Enable(gl::SCISSOR_TEST);
                gl::Scissor(x * span, y * span, span, span);
                gl::Clear(gl::DEPTH_BUFFER_BIT);
                let crop = Mat4::from_translation(vec3(
                    (side - 1 - 2 * x) as f32,
                    (side - 1 - 2 * y) as f32,
                    0.,
                )) * Mat4::from_scale(vec3(side as f32, side as f32, 1.));
                batch.draw(
                    shaders.0,
                    shaders.1,
                    crop * matrix(pending),
                    eye,
                    true,
                    self.radius * 2.6,
                );
                gl::Disable(gl::SCISSOR_TEST);
                self.tile += 1;
                if self.tile == side * side {
                    self.active = dst;
                    self.published = Some(pending);
                    self.building = None;
                }
            }
        }
        matrix(self.published.unwrap())
    }
}
