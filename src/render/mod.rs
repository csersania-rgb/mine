pub mod mesh;
use crate::world::{ray::Hit, SEA};
use macroquad::{
    miniquad::{Comparison, PipelineParams},
    prelude::*,
};
use mesh::Terrain;

pub struct Renderer {
    sky: Material,
    terrain: Material,
}

impl Renderer {
    pub fn new() -> Self {
        let build = |vertex, fragment, uniforms, pipeline_params| {
            load_material(
                ShaderSource::Glsl { vertex, fragment },
                MaterialParams {
                    uniforms,
                    pipeline_params,
                    ..Default::default()
                },
            )
            .expect("embedded shader")
        };
        let uniform = UniformDesc::new;
        Self {
            sky: build(
                include_str!("sky.vert"),
                include_str!("sky.frag"),
                vec![
                    uniform("Resolution", UniformType::Float2),
                    uniform("Forward", UniformType::Float3),
                    uniform("Lens", UniformType::Float1),
                    uniform("Clock", UniformType::Float1),
                ],
                PipelineParams::default(),
            ),
            terrain: build(
                include_str!("terrain.vert"),
                include_str!("terrain.frag"),
                vec![
                    uniform("Eye", UniformType::Float3),
                    uniform("Distance", UniformType::Float1),
                    uniform("Mist", UniformType::Float3),
                    uniform("RiverTime", UniformType::Float1),
                ],
                PipelineParams {
                    depth_test: Comparison::LessOrEqual,
                    depth_write: true,
                    ..Default::default()
                },
            ),
        }
    }

    pub fn scene(
        &self,
        terrain: &Terrain,
        eye: Vec3,
        forward: Vec3,
        fov: f32,
        distance: f32,
        target: Option<Hit>,
    ) {
        clear_background(BLACK);
        self.sky.set_uniform(
            "Resolution",
            vec2(screen_width(), screen_height()) * screen_dpi_scale(),
        );
        self.sky.set_uniform("Forward", forward);
        self.sky.set_uniform("Lens", (fov.to_radians() * 0.5).tan());
        self.sky.set_uniform("Clock", get_time() as f32);
        gl_use_material(&self.sky);
        draw_rectangle(0., 0., screen_width(), screen_height(), WHITE);
        gl_use_default_material();
        let camera = Camera3D {
            position: eye,
            target: eye + forward,
            up: Vec3::Y,
            fovy: fov.to_radians(),
            z_near: 0.055,
            z_far: 940.0,
            ..Default::default()
        };
        set_camera(&camera);
        self.terrain.set_uniform("Eye", eye);
        self.terrain.set_uniform("RiverTime", get_time() as f32);
        self.terrain.set_uniform("Distance", distance);
        self.terrain.set_uniform("Mist", vec3(0.75, 0.80, 0.73));
        gl_use_material(&self.terrain);
        let ocean = Color::from_rgba(102, 171, 173, 255);
        let size = terrain.size as f32;
        let water_y = SEA as f32 + 0.88;
        for (x, z, w, h) in [
            (-300., size / 2., 600., size),
            (size + 300., size / 2., 600., size),
            (size / 2., -300., size + 1200., 600.),
            (size / 2., size + 300., size + 1200., 600.),
        ] {
            draw_plane(vec3(x, water_y, z), vec2(w, h) * 0.5, None, ocean);
        }
        terrain.draw(eye, camera.matrix(), distance);
        gl_use_default_material();
        if let Some(hit) = target {
            draw_cube_wires(
                hit.cell.as_vec3() + Vec3::splat(0.5),
                Vec3::splat(1.008),
                Color::from_rgba(255, 247, 198, 255),
            );
        }
        set_default_camera();
    }
}
