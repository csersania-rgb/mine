pub mod mesh;
use crate::player::avatar::Avatar;
use crate::world::{ray::Hit, SEA};
use macroquad::{
    miniquad::{Comparison, PipelineParams},
    prelude::*,
};
use mesh::Terrain;
pub struct View {
    pub eye: Vec3,
    pub forward: Vec3,
    pub fov: f32,
    pub distance: f32,
}

pub struct Renderer {
    sky: Material,
    terrain: Material,
    caster: Material,
    shadow: RenderTarget,
}

impl Renderer {
    pub fn new() -> Self {
        let build = |vertex, fragment, uniforms, textures, pipeline_params| {
            load_material(
                ShaderSource::Glsl { vertex, fragment },
                MaterialParams {
                    uniforms,
                    textures,
                    pipeline_params,
                },
            )
            .expect("embedded shader")
        };
        let uniform = UniformDesc::new;
        let shadow = render_target_ex(
            1024,
            1024,
            RenderTargetParams {
                sample_count: 1,
                depth: true,
            },
        );
        shadow.texture.set_filter(FilterMode::Nearest);
        Self {
            shadow,
            caster: build(
                include_str!("shadow.vert"),
                include_str!("shadow.frag"),
                vec![uniform("Origin", UniformType::Float3)],
                vec![],
                PipelineParams {
                    depth_test: Comparison::LessOrEqual,
                    depth_write: true,
                    ..Default::default()
                },
            ),
            sky: build(
                include_str!("sky.vert"),
                include_str!("sky.frag"),
                vec![
                    uniform("Resolution", UniformType::Float2),
                    uniform("Forward", UniformType::Float3),
                    uniform("Lens", UniformType::Float1),
                    uniform("Clock", UniformType::Float1),
                ],
                vec![],
                PipelineParams::default(),
            ),
            terrain: build(
                include_str!("terrain.vert"),
                include_str!("terrain.frag"),
                vec![
                    uniform("LightMatrix", UniformType::Mat4),
                    uniform("Origin", UniformType::Float3),
                    uniform("Eye", UniformType::Float3),
                    uniform("Distance", UniformType::Float1),
                    uniform("Mist", UniformType::Float3),
                    uniform("RiverTime", UniformType::Float1),
                ],
                vec!["ShadowMap".into()],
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
        view: View,
        target: Option<Hit>,
        avatar: Option<&Avatar>,
    ) {
        let View {
            eye,
            forward,
            fov,
            distance,
        } = view;
        // Subtract the camera origin before projection. Multiplying a combined
        // view-projection by 128k world coordinates loses depth precision.
        let origin = eye.floor();
        let local_eye = eye - origin;
        let focus = (local_eye + forward * 8.).round();
        let sun = vec3(-0.48, 0.82, -0.56).normalize();
        let light = Camera3D {
            position: focus + sun * 97.,
            target: focus,
            up: Vec3::Y,
            aspect: Some(1.),
            fovy: 70.,
            projection: macroquad::camera::Projection::Orthographics,
            z_near: 0.1,
            z_far: 194.,
            render_target: Some(self.shadow.clone()),
            ..Default::default()
        };
        set_camera(&light);
        clear_background(WHITE);
        self.caster.set_uniform("Origin", origin);
        gl_use_material(&self.caster);
        terrain.draw(eye, origin, light.matrix(), distance.min(122.));
        if let Some(a) = avatar {
            draw_mesh(&a.body);
            draw_mesh(&a.head);
        }
        gl_use_default_material();
        set_default_camera();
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
            position: local_eye,
            target: local_eye + forward,
            up: Vec3::Y,
            fovy: fov.to_radians(),
            z_near: 0.055,
            z_far: 940.0,
            ..Default::default()
        };
        set_camera(&camera);
        self.terrain.set_uniform("Origin", origin);
        self.terrain.set_uniform("LightMatrix", light.matrix());
        self.terrain
            .set_texture("ShadowMap", self.shadow.texture.clone());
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
        terrain.draw(eye, origin, camera.matrix(), distance);
        if let Some(a) = avatar {
            draw_mesh(&a.body);
            if a.show_head {
                draw_mesh(&a.head);
            }
        }
        gl_use_default_material();
        if let Some(hit) = target {
            draw_cube_wires(
                (hit.cell.as_vec3() - origin) + Vec3::splat(0.5),
                Vec3::splat(1.008),
                Color::from_rgba(255, 247, 198, 255),
            );
        }
        set_default_camera();
    }
}
