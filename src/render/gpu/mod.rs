mod batch;
mod context;
mod dlss;
mod effects;
mod glutil;
mod hiz;
mod materials;
mod pass_timers;
pub(super) use pass_timers::PassTimes;
use pass_timers::{Mark, PassTimers};
mod shadows;
mod targets;
mod temporal;
use self::{
    batch::{Batch, Pass},
    effects::Effects,
    glutil::*,
    materials::Materials,
    targets::*,
};
use super::{mesh::Terrain, packed, View};
use crate::{
    player::avatar::Avatar,
    settings::{Aa, Settings, Upscale},
    world::{ray::Hit, World},
};
use macroquad::prelude::*;
use std::{
    ffi::CStr,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};
static ACTIVE: AtomicBool = AtomicBool::new(false);
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}
pub fn dlss_available() -> bool {
    dlss::available()
}
pub fn fsr_available(mode: Upscale) -> bool {
    temporal::available(mode)
}
pub fn effective_upscale(mode: Upscale) -> Upscale {
    match mode {
        _ if !active() => Upscale::Native,
        Upscale::Dlss if !dlss_available() => Upscale::Native,
        Upscale::Fsr2 | Upscale::Fsr3 if !fsr_available(mode) => Upscale::Native,
        mode => mode,
    }
}
struct Pipeline {
    presented: (Aa, Upscale),
    temporal: temporal::FidelityFx,
    vao: u32,
    world: Program,
    depth: Program,
    cull: Program,
    sky: Program,
    hiz: hiz::Hierarchy,
    cloud_noise: Texture,
    effects: Effects,
    batch: Batch,
    model: Buffer,
    materials: Materials,
    shadow: shadows::Cascade,
    distant_shadow: shadows::Cascade,
    moving_shadow: Target,
    frames: Option<Frames>,
    frame: usize,
    prev: Mat4,
    prev_stable: Mat4,
    prev_origin: Vec3,
    prev_jitter: Vec2,
    prev_forward: Vec3,
    prev_mode: Option<(Aa, Upscale)>,
    world_id: u64,
    timers: [u32; 4],
    issued: [bool; 4],
    counters: [Buffer; 4],
    culled: [u32; 6],
    inject: Program,
    gpu_ms: f32,
    pass_timers: PassTimers,
    upscale_ms: Option<f32>,
    cpu_ms: f32,
    device: String,
    dlss: dlss::Bridge,
}
pub struct Renderer {
    context: context::Context,
    pub profile: bool,
    pipeline: Option<Pipeline>,
    pending: Option<(String, dlss::Bridge)>,
}
impl Renderer {
    pub fn open() -> Option<Self> {
        unsafe {
            let context = context::Context::new()?;
            let scope = context.enter()?;
            if !load() {
                eprintln!("MINE: OpenGL 4.3 unavailable");
                return None;
            }
            let device = CStr::from_ptr(gl::GetString(gl::RENDERER).cast())
                .to_string_lossy()
                .into_owned();
            temporal::probe();
            let dlss = dlss::Bridge::new(&device);
            drop(scope);
            ACTIVE.store(true, Ordering::Relaxed);
            Some(Self {
                context,
                pipeline: None,
                profile: false,
                pending: Some((device, dlss)),
            })
        }
    }
    pub fn pass_times(&self) -> Option<&PassTimes> {
        self.pipeline.as_ref()?.pass_timers.times.as_ref()
    }
    pub fn upscale_ms(&self) -> Option<f32> {
        self.pipeline.as_ref()?.upscale_ms
    }
    pub fn presented(&self) -> Option<(Aa, Upscale)> {
        self.pipeline.as_ref().map(|p| p.presented)
    }
    pub fn prepare(&mut self) -> bool {
        if self.pipeline.is_some() {
            return true;
        }
        unsafe {
            let Some(_scope) = self.context.enter() else {
                ACTIVE.store(false, Ordering::Relaxed);
                return false;
            };
            let _guard = Guard::save();
            let (device, dlss) = self.pending.take().expect("unprepared renderer");
            self.pipeline = Pipeline::new(device, dlss)
                .map_err(|e| eprintln!("MINE GPU: {e}"))
                .ok();
        }
        let ready = self.pipeline.is_some();
        ACTIVE.store(ready, Ordering::Relaxed);
        ready
    }
    pub fn diagnostics(&self) -> Vec<String> {
        if let Some(pipeline) = &self.pipeline {
            pipeline.diagnostics()
        } else {
            self.pending
                .as_ref()
                .map_or_else(Vec::new, |(device, _)| vec![device.clone()])
        }
    }
    pub fn scene(
        &mut self,
        terrain: &Terrain,
        world: &World,
        v: &View,
        hit: Option<Hit>,
        avatar: Option<&Avatar>,
        s: &Settings,
    ) {
        unsafe {
            get_internal_gl().flush();
            if let Some(_scope) = self.context.enter() {
                self.pipeline.as_mut().unwrap().scene(
                    terrain,
                    world,
                    v,
                    hit,
                    avatar,
                    (s, self.profile),
                );
            }
        }
    }
}
impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            let _scope = self.context.enter();
            drop(self.pipeline.take());
            drop(self.pending.take());
        }
    }
}
impl Pipeline {
    unsafe fn new(device: String, dlss: dlss::Bridge) -> Result<Self, String> {
        let make = |frag| {
            Program::new(&[
                (gl::VERTEX_SHADER, include_str!("world.vert")),
                (gl::FRAGMENT_SHADER, frag),
            ])
        };
        let world = make(include_str!("world.frag"))?;
        let depth = make(include_str!("depth.frag"))?;
        let cull = Program::new(&[(gl::COMPUTE_SHADER, include_str!("cull.comp"))])?;
        let sky = effects::screen(include_str!("sky.frag"))?;
        let cloud_noise = Texture::new();
        cloud_noise.bind(11, gl::TEXTURE_3D);
        let mut state = 1928u32;
        let density: Vec<u8> = (0..64 * 64 * 64)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state >> 24) as u8
            })
            .collect();
        gl::TexStorage3D(gl::TEXTURE_3D, 7, gl::R8, 64, 64, 64);
        gl::TexSubImage3D(
            gl::TEXTURE_3D,
            0,
            0,
            0,
            0,
            64,
            64,
            64,
            gl::RED,
            gl::UNSIGNED_BYTE,
            density.as_ptr().cast(),
        );
        gl::GenerateMipmap(gl::TEXTURE_3D);
        gl::TexParameteri(
            gl::TEXTURE_3D,
            gl::TEXTURE_MIN_FILTER,
            gl::LINEAR_MIPMAP_LINEAR as _,
        );
        gl::TexParameteri(gl::TEXTURE_3D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as _);
        let effects = Effects::new()?;
        let mut vao = 0;
        gl::GenVertexArrays(1, &mut vao);
        let shadow = shadows::Cascade::new(2048, Pass::NearShadow);
        let distant_shadow = shadows::Cascade::new(2048, Pass::FarShadow);
        let moving_shadow = shadows::depth_target(384);
        let mut timers = [0; 4];
        gl::GenQueries(4, timers.as_mut_ptr());
        eprintln!("MINE GPU: {device}");
        Ok(Self {
            vao,
            temporal: temporal::FidelityFx::new()?,
            world,
            depth,
            cull,
            sky,
            hiz: hiz::Hierarchy::new()?,
            cloud_noise,
            effects,
            batch: Batch::new(),
            model: Buffer::new(),
            materials: Materials::new(),
            shadow,
            distant_shadow,
            moving_shadow,
            frames: None,
            prev: Mat4::IDENTITY,
            prev_stable: Mat4::IDENTITY,
            prev_origin: Vec3::ZERO,
            prev_jitter: Vec2::ZERO,
            prev_forward: Vec3::ZERO,
            prev_mode: None,
            presented: (Aa::Off, Upscale::Native),
            world_id: 0,
            frame: 0,
            timers,
            issued: [false; 4],
            counters: std::array::from_fn(|_| {
                let b = Buffer::new();
                b.data(&[0u32; 6]);
                b
            }),
            culled: [0; 6],
            inject: Program::new(&[(gl::COMPUTE_SHADER, include_str!("inject.comp"))])?,
            gpu_ms: 0.,
            pass_timers: PassTimers::default(),
            upscale_ms: None,
            cpu_ms: 0.,
            device,
            dlss,
        })
    }
    pub fn diagnostics(&self) -> Vec<String> {
        vec![
            self.device.clone(),
            format!(
                "Видимы {}   вне кадра {}   перекрыты {}",
                self.culled[0], self.culled[1], self.culled[2]
            ),
            format!(
                "За дальностью {}   заменены LOD {}   треугольники {}",
                self.culled[4], self.culled[5], self.culled[3]
            ),
            format!(
                "Поток рендера {:0.2} мс   интервал GL {:0.2} мс",
                self.cpu_ms, self.gpu_ms
            ),
            format!(
                "Пакеты GPU {}   четырёхугольники {}",
                self.batch.count, self.batch.quads
            ),
        ]
    }
    pub fn scene(
        &mut self,
        terrain: &Terrain,
        world: &World,
        v: &View,
        hit: Option<Hit>,
        avatar: Option<&Avatar>,
        (s, profile): (&Settings, bool),
    ) {
        unsafe {
            let started = Instant::now();
            let queries = self.pass_timers.sample(profile, self.frame);
            let mark = |stage: Mark| {
                if let Some(ids) = queries {
                    gl::QueryCounter(ids[stage as usize], gl::TIMESTAMP);
                }
            };
            #[cfg(not(windows))]
            let _guard = Guard::save();
            let timer = self.frame % 4;
            if profile && self.issued[timer] {
                let mut ready = 0;
                gl::GetQueryObjectiv(self.timers[timer], gl::QUERY_RESULT_AVAILABLE, &mut ready);
                if ready != 0 {
                    let mut ns = 0;
                    gl::GetQueryObjectui64v(self.timers[timer], gl::QUERY_RESULT, &mut ns);
                    self.gpu_ms = ns as f32 / 1e6;
                    gl::BindBuffer(gl::SHADER_STORAGE_BUFFER, self.counters[timer].0);
                    gl::GetBufferSubData(
                        gl::SHADER_STORAGE_BUFFER,
                        0,
                        std::mem::size_of_val(&self.culled) as _,
                        self.culled.as_mut_ptr().cast(),
                    );
                    self.issued[timer] = false;
                }
            }
            let timing = profile && !self.issued[timer];
            self.counters[timer].bind(3);
            if timing {
                self.counters[timer].data(&[0u32; 6]);
                gl::BeginQuery(gl::TIME_ELAPSED, self.timers[timer]);
            }
            gl::BindVertexArray(self.vao);
            gl::Disable(gl::BLEND);
            gl::Disable(gl::SCISSOR_TEST);
            gl::Enable(gl::MULTISAMPLE);
            let ow = (screen_width() * screen_dpi_scale()).round().max(1.) as i32;
            let oh = (screen_height() * screen_dpi_scale()).round().max(1.) as i32;
            let upscale = effective_upscale(s.upscale);
            let dlss = upscale == Upscale::Dlss;
            let fsr = matches!(upscale, Upscale::Fsr2 | Upscale::Fsr3);
            let reduced = s.upscale == Upscale::Fsr || dlss || fsr;
            let (w, h) = if reduced {
                ((ow * 2 / 3).max(1), (oh * 2 / 3).max(1))
            } else {
                (ow, oh)
            };
            let size = (
                w,
                h,
                ow,
                oh,
                if !dlss && !fsr && s.aa == Aa::Msaa {
                    4
                } else {
                    1
                },
            );
            let resize = self.frames.as_ref().is_none_or(|f| f.size != size);
            if resize {
                self.frames = Some(Frames::new(size));
            }
            let f = self.frames.as_ref().unwrap();
            let origin = v.eye.floor();
            let eye = v.eye - origin;
            let phase = world.light_time() / 24000. * std::f32::consts::TAU;
            let day = ((phase.sin() + 0.12) * 2.4).clamp(0., 1.);
            let solar = super::solar_direction(world.light_time());
            let sun = super::light_direction(world.light_time());
            let jitter = if dlss || fsr || s.aa == Aa::Taa {
                let halton = |mut n: usize, base: usize| {
                    let mut x = 0.;
                    let mut f = 1.;
                    while n > 0 {
                        f /= base as f32;
                        x += f * (n % base) as f32;
                        n /= base;
                    }
                    x - 0.5
                };
                let phase = self.frame % if fsr { 18 } else { 8 } + 1;
                vec2(halton(phase, 2), halton(phase, 3))
            } else {
                Vec2::ZERO
            };
            let far_plane =
                (v.distance * 1.35).hypot((v.eye.y - world.landscape.bottom() as f32).max(400.));
            let stable =
                Mat4::perspective_rh_gl(v.fov.to_radians(), ow as f32 / oh as f32, 0.08, far_plane)
                    * Mat4::look_at_rh(eye, eye + v.forward, Vec3::Y);
            let sample_offset = jitter / vec2(w as f32, h as f32);
            let vp = Mat4::from_translation((2. * sample_offset).extend(0.)) * stable;
            self.batch.sync(terrain, v.eye);
            self.materials.bind(s.anisotropy);

            let mut model = Vec::new();
            let mut body = 0;
            let mut casters = 0;
            if let Some(a) = avatar {
                model.extend(packed::terrain(std::slice::from_ref(&a.items)));
                packed::model(&a.legs, &mut model, origin.y);
                body = model.len();
                packed::model(&a.body, &mut model, origin.y);
                packed::model(&a.head, &mut model, origin.y);
                casters = model.len();
                model.extend(packed::terrain(std::slice::from_ref(&a.selection)));
                self.model.data(&model);
            }
            self.batch.prepare_indices(model.len());
            let draw_model = |first: usize, len: usize| {
                if len > 0 {
                    gl::Disable(gl::CULL_FACE);
                    self.model.bind(0);
                    gl::DrawElements(
                        gl::TRIANGLES,
                        (len / 4 * 6) as _,
                        gl::UNSIGNED_INT,
                        (first / 4 * 6 * size_of::<u32>()) as *const _,
                    );
                    gl::Enable(gl::CULL_FACE);
                }
            };
            gl::Enable(gl::CULL_FACE);
            gl::CullFace(gl::BACK);
            gl::FrontFace(gl::CCW);
            gl::Enable(gl::DEPTH_TEST);
            gl::DepthMask(gl::TRUE);
            gl::DepthFunc(gl::LEQUAL);
            self.batch.ready.bind(9, gl::TEXTURE_2D);
            self.cull.use_program();
            self.cull.i(c"CollectStats", timing as i32);
            let tree_range = if terrain.horizon.tiles.is_empty() {
                f32::MAX
            } else {
                (world.near as f32 * 0.52).clamp(80., 140.)
            };
            self.cull.f(c"TreeRange", tree_range);
            self.cull.f(c"TerrainRange", v.distance);
            self.cull.f(c"Near", world.near as f32);
            self.cull.i(c"ReadyAll", terrain.settled() as i32);
            self.depth.use_program();
            self.depth.f(c"TreeRange", tree_range);
            self.depth.i(c"Cutout", world.detailed_leaves as i32);
            self.depth.f(c"Near", world.near as f32);
            self.depth.v3(c"Eye", eye);
            self.depth.f(c"TerrainRange", v.distance);
            let casters_programs = (&self.cull, &self.depth);
            mark(Mark::Shadows);
            let shadow_range = s.shadow_distance as f32;
            let light = self.shadow.render(
                v.eye,
                sun,
                shadow_range.min(58.),
                &self.batch,
                casters_programs,
            );
            let far_light =
                self.distant_shadow
                    .render(v.eye, sun, shadow_range, &self.batch, casters_programs);
            let center = avatar.map_or(eye, |a| a.feet - origin + Vec3::Y);
            let moving_light = shadows::actor_projection(center, sun);
            self.moving_shadow.bind();
            gl::Clear(gl::DEPTH_BUFFER_BIT);
            self.depth.use_program();
            self.depth.mat(c"VP", moving_light);
            self.depth.v3(c"Origin", origin);
            draw_model(0, casters);
            mark(Mark::IndirectLight);
            if s.gi && self.materials.voxelize(world, v.eye, terrain.edit_revision) {
                self.shadow.bind(6);
                self.inject.use_program();
                self.inject.mat(c"Light", light);
                self.inject.v3(c"GridLocal", self.materials.grid - origin);
                gl::BindImageTexture(
                    0,
                    self.materials.volume.0,
                    0,
                    gl::TRUE,
                    0,
                    gl::READ_WRITE,
                    gl::RGBA8,
                );
                gl::DispatchCompute(8, 8, 8);
                gl::MemoryBarrier(gl::TEXTURE_UPDATE_BARRIER_BIT | gl::TEXTURE_FETCH_BARRIER_BIT);
                self.materials.volume.bind(7, gl::TEXTURE_3D);
                gl::GenerateMipmap(gl::TEXTURE_3D);
            }
            mark(Mark::Occlusion);
            self.hiz
                .build(&self.batch, &self.cull, vp, v.eye, world.near as f32);
            mark(Mark::World);
            let scene = f.multi.as_ref().unwrap_or(&f.scene);
            scene.bind();
            gl::ClearColor(0., 0., 0., 0.);
            gl::Clear(gl::DEPTH_BUFFER_BIT | gl::COLOR_BUFFER_BIT);
            self.materials.albedo.bind(4, gl::TEXTURE_2D_ARRAY);
            gl::Enable(gl::DEPTH_TEST);
            self.cloud_noise.bind(11, gl::TEXTURE_3D);
            self.world.use_program();
            self.world.f(c"TreeRange", tree_range);
            self.world.mat(c"Light", light);
            self.world.mat(c"FarLight", far_light);
            self.distant_shadow.bind(8);
            self.moving_shadow
                .depth
                .as_ref()
                .unwrap()
                .bind(10, gl::TEXTURE_2D);
            self.world.mat(c"MovingLight", moving_light);
            self.world.v3(c"Sun", sun);
            self.world.f(c"Day", day);
            self.world.i(c"Cutout", world.detailed_leaves as i32);
            self.world.f(c"Near", world.near as f32);
            self.world.v3(c"Eye", eye);
            self.world.v3(c"Grid", self.materials.grid);
            self.world.i(c"GI", s.gi as i32);
            self.world
                .v3(c"Hit", hit.map_or(Vec3::splat(-999.), |h| h.cell.as_vec3()));
            self.world.f(c"Range", v.distance);
            self.world.f(c"ShadowRange", shadow_range);
            self.world.f(c"Clock", get_time() as f32);
            self.shadow.bind(6);
            self.batch
                .draw(&self.cull, &self.world, vp, v.eye, Pass::Scene, v.distance);
            draw_model(
                0,
                if avatar.is_some_and(|a| a.show_head) {
                    casters
                } else {
                    body
                },
            );
            draw_model(casters, model.len() - casters);
            gl::Disable(gl::CULL_FACE);
            gl::Disable(gl::DEPTH_TEST);
            if let Some(msaa) = &f.multi {
                f.scene.bind();
                msaa.color.bind(4, gl::TEXTURE_2D_MULTISAMPLE);
                msaa.depth
                    .as_ref()
                    .unwrap()
                    .bind(5, gl::TEXTURE_2D_MULTISAMPLE);
                self.effects.resolve.use_program();
                gl::Enable(gl::DEPTH_TEST);
                gl::DepthFunc(gl::ALWAYS);
                triangle();
                gl::DepthFunc(gl::LEQUAL);
                gl::Disable(gl::DEPTH_TEST);
            }
            mark(Mark::Clouds);
            f.scene.depth.as_ref().unwrap().bind(5, gl::TEXTURE_2D);
            f.clouds.bind();
            self.sky.use_program();
            self.sky.v3(c"Origin", origin);
            self.sky.v3(c"Sun", sun);
            self.sky.f(c"Day", day);
            self.sky.mat(c"Inv", vp.inverse());
            self.sky.v3(c"Eye", eye);
            self.sky.f(c"Clock", get_time() as f32);
            self.sky.f(c"Range", v.distance);
            triangle();
            mark(Mark::Atmosphere);
            f.clouds.color.bind(12, gl::TEXTURE_2D);
            f.post.bind();
            f.scene.color.bind(4, gl::TEXTURE_2D);
            f.scene.depth.as_ref().unwrap().bind(5, gl::TEXTURE_2D);
            let valid = !resize
                && self.world_id == terrain.identity
                && self.prev_mode == Some((s.aa, s.upscale))
                && self.prev_origin.distance(origin) < 24.
                && self.prev_forward.dot(v.forward) > 0.75;
            let atmos = &self.effects.atmos;
            atmos.use_program();
            atmos.mat(c"Inv", vp.inverse());
            atmos.mat(c"Light", light);
            atmos.mat(c"FarLight", far_light);
            atmos.f(c"ShadowRange", shadow_range);
            atmos.v3(c"Eye", eye);
            atmos.v3(c"Origin", origin);
            atmos.f(c"Day", day);
            atmos.v3(c"Sun", sun);
            atmos.v3(c"Solar", solar);
            atmos.v2(c"JitterDelta", self.prev_jitter - jitter);
            atmos.mat(c"Prev", self.prev);
            atmos.v3(c"Delta", origin - self.prev_origin);
            atmos.f(
                c"Blur",
                if valid {
                    s.motion_blur as f32 * 0.01
                } else {
                    0.
                },
            );
            atmos.i(c"Dof", s.dof as i32);
            atmos.f(c"Range", v.distance);
            triangle();
            mark(Mark::AtmosphereEnd);
            let mut result = &f.post.color;
            let upscale_start = (profile && (fsr || dlss)).then(Instant::now);
            let fsr_output = if fsr {
                self.temporal.evaluate(
                    s.upscale,
                    f,
                    temporal::Camera {
                        vp,
                        prev: self.prev,
                        delta: origin - self.prev_origin,
                        jitter,
                        reset: !valid,
                        far: far_plane,
                        fov: v.fov.to_radians(),
                    },
                )
            } else {
                None
            };
            let dlss_output = dlss
                && self
                    .dlss
                    .evaluate(f, vp, self.prev, origin - self.prev_origin, jitter, !valid);
            self.upscale_ms = upscale_start.map(|start| start.elapsed().as_secs_f32() * 1000.);
            mark(Mark::Post);
            if fsr_output.is_some() || dlss_output {
                result = &f.up.color;
            } else if s.aa == Aa::Taa {
                let hi = self.frame % 2;
                f.history[hi].bind();
                f.post.color.bind(4, gl::TEXTURE_2D);
                f.history[1 - hi].color.bind(6, gl::TEXTURE_2D);
                let taa = &self.effects.taa;
                taa.use_program();
                taa.mat(c"Inv", stable.inverse());
                taa.mat(c"Prev", self.prev_stable);
                taa.v2(c"SampleOffset", sample_offset);
                taa.v3(c"Delta", origin - self.prev_origin);
                taa.i(c"Valid", valid as i32);
                triangle();
                result = &f.history[hi].color;
            } else if s.aa == Aa::Smaa {
                result = self.effects.smaa(f);
            }
            let temporal = result.0 == f.up.color.0;
            let spatial = reduced && !temporal;
            self.presented = (
                if temporal || (s.aa == Aa::Msaa && f.multi.is_none()) {
                    Aa::Off
                } else {
                    s.aa
                },
                if temporal {
                    upscale
                } else if spatial {
                    Upscale::Fsr
                } else {
                    Upscale::Native
                },
            );
            self.effects
                .display(fsr_output.unwrap_or(result.0), f, spatial);
            mark(Mark::End);
            if timing {
                gl::EndQuery(gl::TIME_ELAPSED);
                self.issued[timer] = true;
            }
            self.prev = vp;
            self.prev_stable = stable;
            self.prev_origin = origin;
            self.prev_jitter = jitter;
            self.prev_forward = v.forward;
            self.prev_mode = Some((s.aa, s.upscale));
            self.world_id = terrain.identity;
            self.frame += 1;
            self.cpu_ms = started.elapsed().as_secs_f32() * 1000.;
        }
    }
}
impl Drop for Pipeline {
    fn drop(&mut self) {
        unsafe {
            gl::DeleteVertexArrays(1, &self.vao);
            gl::DeleteQueries(4, self.timers.as_ptr());
        }
        ACTIVE.store(false, Ordering::Relaxed);
    }
}
