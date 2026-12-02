use super::{
    batch::{Batch, Pass},
    glutil::Program,
    targets::Target,
};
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
// Keep the actor at the same shadow texels as the camera and light move.
// World-coordinate snapping here rotates a 128 km offset through the texel grid.
pub fn actor_projection(center: Vec3, sun: Vec3) -> Mat4 {
    Mat4::orthographic_rh_gl(-10., 10., -10., 10., 0.1, 96.)
        * Mat4::look_at_rh(sun * 48., Vec3::ZERO, Vec3::Y)
        * Mat4::from_translation(-center)
}

pub struct Cascade {
    map: Target,
    radius: f32,
    pass: Pass,
}
impl Cascade {
    pub unsafe fn new(size: i32, radius: f32, pass: Pass) -> Self {
        Self {
            map: depth_target(size),
            radius,
            pass,
        }
    }
    pub fn bind(&self, unit: u32) {
        unsafe {
            self.map.depth.as_ref().unwrap().bind(unit, gl::TEXTURE_2D);
        }
    }
    pub unsafe fn render(
        &self,
        eye: Vec3,
        sun: Vec3,
        batch: &Batch,
        shaders: (&Program, &Program),
    ) -> Mat4 {
        // Rotate about a nearby fixed anchor, independent of the world offset.
        // The depth pass and every receiver use exactly this frame's light.
        let step = self.radius / 4.;
        let focus = (eye / step).round() * step - eye.floor();
        let vp = Mat4::orthographic_rh_gl(
            -self.radius,
            self.radius,
            -self.radius,
            self.radius,
            0.1,
            1600.,
        ) * Mat4::look_at_rh(sun * 800., Vec3::ZERO, Vec3::Y)
            * Mat4::from_translation(-focus);
        self.map.bind();
        gl::Clear(gl::DEPTH_BUFFER_BIT);
        // Scale the depth offset by the rasterized slope. A fixed large
        // receiver bias erases the shadows of short blades at their roots.
        gl::Enable(gl::POLYGON_OFFSET_FILL);
        gl::PolygonOffset(1.6, 2.);
        batch.draw(shaders.0, shaders.1, vp, eye, self.pass, self.radius * 2.6);
        gl::Disable(gl::POLYGON_OFFSET_FILL);
        vp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actor_stays_centered_while_light_moves_and_camera_rebases() {
        let feet = vec3(127001.5, 72., 115388.25);
        for t in [1830., 6000., 16000., 23000.] {
            for frame in 0..60 {
                let sun = crate::render::light_direction(t + frame as f32 / 6.);
                for origin in [feet.floor(), feet.floor() + vec3(3., 1., -4.)] {
                    let center = feet - origin + Vec3::Y;
                    let projected = actor_projection(center, sun).transform_point3(center);
                    assert!(projected.xy().length() < 0.00001);
                }
            }
        }
    }
}
