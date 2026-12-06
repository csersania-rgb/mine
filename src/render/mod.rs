pub mod gpu;
mod lod;
pub mod mesh;
mod packed;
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
    advanced: Option<gpu::Renderer>,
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
        let advanced = gpu::Renderer::open();
        let fallback_size = if advanced.is_some() { 1 } else { 2048 };
        let shadow = render_target_ex(
            fallback_size,
            fallback_size,
            RenderTargetParams {
                sample_count: 1,
                depth: true,
            },
        );
        shadow.texture.set_filter(FilterMode::Nearest);
        Self {
            advanced,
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
                    uniform("Solar", UniformType::Float3),
                    uniform("EyeY", UniformType::Float1),
                    uniform("Horizon", UniformType::Float1),
                    uniform("EyeXZ", UniformType::Float2),
                    uniform("Clock", UniformType::Float1),
                ],
                vec![],
                PipelineParams::default(),
            ),
            terrain: build(
                include_str!("terrain.vert"),
                include_str!("terrain.frag"),
                vec![
                    uniform("Cutout", UniformType::Float1),
                    uniform("Day", UniformType::Float1),
                    uniform("LightHeight", UniformType::Float1),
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

    pub fn prepare(&mut self) {
        if self.advanced.as_mut().is_some_and(|gpu| !gpu.prepare()) {
            self.advanced = None;
            self.shadow = render_target_ex(
                2048,
                2048,
                RenderTargetParams {
                    sample_count: 1,
                    depth: true,
                },
            );
            self.shadow.texture.set_filter(FilterMode::Nearest);
        }
    }

    pub fn profile(&mut self, enabled: bool) {
        if let Some(gpu) = &mut self.advanced {
            gpu.profile = enabled;
        }
    }
    pub fn pass_times(&self) -> Option<&gpu::PassTimes> {
        self.advanced.as_ref()?.pass_times()
    }
    pub fn upscale_ms(&self) -> Option<f32> {
        self.advanced.as_ref()?.upscale_ms()
    }
    pub fn presented(&self) -> (crate::settings::Aa, crate::settings::Upscale) {
        self.advanced
            .as_ref()
            .and_then(gpu::Renderer::presented)
            .unwrap_or_default()
    }
    pub fn diagnostics(&self) -> Vec<String> {
        self.advanced.as_ref().map_or_else(
            || vec!["OpenGL · базовый режим".into()],
            gpu::Renderer::diagnostics,
        )
    }
    pub fn scene(
        &mut self,
        (terrain, world): (&Terrain, &crate::world::World),
        view: View,
        target: Option<Hit>,
        avatar: Option<&Avatar>,
        settings: &crate::settings::Settings,
    ) {
        if let Some(gpu) = &mut self.advanced {
            gpu.scene(terrain, world, &view, target, avatar, settings);
            return;
        }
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
        let focus = avatar.map_or(local_eye, |a| a.feet - origin + Vec3::Y);
        let sun = light_direction(world.light_time());
        let shadow_range = settings.shadow_distance as f32;
        let light_depth = shadow_range.max(220.) * 2.;
        let light = Camera3D {
            position: focus + sun * light_depth,
            target: focus,
            up: Vec3::Y,
            aspect: Some(1.),
            fovy: shadow_range * 2.,
            projection: macroquad::camera::Projection::Orthographics,
            z_near: 0.1,
            z_far: light_depth * 2.,
            render_target: Some(self.shadow.clone()),
            ..Default::default()
        };
        set_camera(&light);
        clear_background(WHITE);
        self.caster.set_uniform("Origin", origin);
        gl_use_material(&self.caster);
        terrain.draw(
            eye,
            origin,
            light.matrix(),
            distance.min(shadow_range * 2.6),
        );
        if let Some(a) = avatar {
            draw_mesh(&a.items);
            draw_mesh(&a.legs);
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
        self.sky
            .set_uniform("Solar", solar_direction(world.light_time()));
        self.sky.set_uniform("EyeY", eye.y);
        self.sky.set_uniform("Horizon", distance);
        self.sky.set_uniform("EyeXZ", eye.xz());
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
            z_far: distance.max(940.) * 1.15,
            ..Default::default()
        };
        set_camera(&camera);
        self.terrain
            .set_uniform("Cutout", if world.detailed_leaves { 1.0f32 } else { 0. });
        self.terrain.set_uniform(
            "Day",
            ((world.light_time() / 24000. * std::f32::consts::TAU).sin() * 2.4 + 0.288)
                .clamp(0., 1.),
        );
        self.terrain.set_uniform("Origin", origin);
        self.terrain.set_uniform("LightHeight", sun.y);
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
        for tile in terrain.horizon.tiles.values() {
            if tile.bounds[3] == lod::EDITED_TILE {
                let chunk =
                    ivec2(tile.bounds[0] as i32, tile.bounds[1] as i32) / crate::world::CHUNK;
                if terrain.meshes.contains_key(&chunk) {
                    continue;
                }
            }
            for mesh in &tile.batches {
                draw_mesh(mesh);
            }
        }
        terrain.draw(eye, origin, camera.matrix(), distance);
        if let Some(a) = avatar {
            draw_mesh(&a.items);
            draw_mesh(&a.legs);
            if a.show_head {
                draw_mesh(&a.body);
                draw_mesh(&a.head);
            }
        }
        gl_use_default_material();
        if let Some(hit) = target {
            draw_cube_wires(
                (hit.cell.as_vec3() - origin) + Vec3::splat(0.5),
                Vec3::splat(1.008),
                Color::from_rgba(232, 230, 203, 115),
            );
        }
        set_default_camera();
    }
}

pub fn solar_direction(time: f32) -> Vec3 {
    let phase = time * std::f32::consts::TAU / 24000.;
    vec3(phase.cos(), phase.sin() * 0.86, -phase.sin() * 0.51).normalize()
}
pub fn light_direction(time: f32) -> Vec3 {
    let solar = solar_direction(time);
    if solar.y >= 0. {
        solar
    } else {
        -solar
    }
}
