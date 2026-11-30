mod batch;
mod context;
mod dlss;
mod effects;
mod glutil;
mod materials;
mod targets;
use self::{batch::Batch, effects::Effects, glutil::*, materials::Materials, targets::*};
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
struct Pipeline {
    vao: u32,
    world: Program,
    depth: Program,
    cull: Program,
    sky: Program,
    effects: Effects,
    batch: Batch,
    model: Buffer,
    materials: Materials,
    shadow: Target,
    frames: Option<Frames>,
    frame: usize,
    prev: Mat4,
    prev_origin: Vec3,
    prev_mode: Option<(Aa, Upscale)>,
    world_id: u64,
    timers: [u32; 4],
    issued: [bool; 4],
    counters: [Buffer; 5],
    culled: [u32; 4],
    inject: Program,
    gpu_ms: f32,
    cpu_ms: f32,
    device: String,
    dlss: dlss::Bridge,
}
pub struct Renderer {
    context: context::Context,
    pipeline: Option<Pipeline>,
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
            let _guard = Guard::save();
            let pipeline = Pipeline::new()
                .map_err(|e| eprintln!("MINE GPU: {e}"))
                .ok()?;
            drop(_guard);
            drop(scope);
            ACTIVE.store(true, Ordering::Relaxed);
            Some(Self {
                context,
                pipeline: Some(pipeline),
            })
        }
    }
    pub fn diagnostics(&self) -> Vec<String> {
        self.pipeline.as_ref().unwrap().diagnostics()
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
                self.pipeline
                    .as_mut()
                    .unwrap()
                    .scene(terrain, world, v, hit, avatar, s);
            }
        }
    }
}
impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            let _scope = self.context.enter();
            drop(self.pipeline.take());
        }
    }
}
impl Pipeline {
    unsafe fn new() -> Result<Self, String> {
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
        let effects = Effects::new()?;
        let mut vao = 0;
        gl::GenVertexArrays(1, &mut vao);
        let shadow = Target::new(3072, 3072, true, 0);
        let tex = shadow.depth.as_ref().unwrap();
        tex.bind(6, gl::TEXTURE_2D);
        gl::TexParameteri(
            gl::TEXTURE_2D,
            gl::TEXTURE_COMPARE_MODE,
            gl::COMPARE_REF_TO_TEXTURE as _,
        );
        let mut timers = [0; 4];
        gl::GenQueries(4, timers.as_mut_ptr());
        let device = CStr::from_ptr(gl::GetString(gl::RENDERER).cast())
            .to_string_lossy()
            .into_owned();
        let dlss = dlss::Bridge::new(&device);
        eprintln!("MINE GPU: {device}");
        Ok(Self {
            vao,
            world,
            depth,
            cull,
            sky,
            effects,
            batch: Batch::new(),
            model: Buffer::new(),
            materials: Materials::new(),
            shadow,
            frames: None,
            prev: Mat4::IDENTITY,
            prev_origin: Vec3::ZERO,
            prev_mode: None,
            world_id: 0,
            frame: 0,
            timers,
            issued: [false; 4],
            counters: std::array::from_fn(|_| {
                let b = Buffer::new();
                b.data(&[0u32; 4]);
                b
            }),
            culled: [0; 4],
            inject: Program::new(&[(gl::COMPUTE_SHADER, include_str!("inject.comp"))])?,
            gpu_ms: 0.,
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
            format!("Треугольники после отсечения {}", self.culled[3]),
            format!(
                "CPU рендер {:0.2} мс   GPU {:0.2} мс",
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
        s: &Settings,
    ) {
        unsafe {
            let started = Instant::now();
            #[cfg(not(windows))]
            let _guard = Guard::save();
            let timer = self.frame % 4;
            if self.issued[timer] {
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
                        16,
                        self.culled.as_mut_ptr().cast(),
                    );
                    self.issued[timer] = false;
                }
            }
            let timing = !self.issued[timer];
            let counter = &self.counters[if timing { timer } else { 4 }];
            counter.data(&[0u32; 4]);
            counter.bind(3);
            if timing {
                gl::BeginQuery(gl::TIME_ELAPSED, self.timers[timer]);
            }
            gl::BindVertexArray(self.vao);
            gl::Disable(gl::BLEND);
            gl::Disable(gl::SCISSOR_TEST);
            gl::Enable(gl::MULTISAMPLE);
            let ow = (screen_width() * screen_dpi_scale()).round().max(1.) as i32;
            let oh = (screen_height() * screen_dpi_scale()).round().max(1.) as i32;
            let dlss = s.upscale == Upscale::Dlss && dlss_available();
            let reduced = s.upscale == Upscale::Fsr || dlss;
            let (w, h) = if reduced {
                ((ow * 2 / 3).max(1), (oh * 2 / 3).max(1))
            } else {
                (ow, oh)
            };
            let size = (w, h, ow, oh, if !dlss && s.aa == Aa::Msaa { 4 } else { 1 });
            let resize = self.frames.as_ref().is_none_or(|f| f.size != size);
            if resize {
                self.frames = Some(Frames::new(size));
            }
            let f = self.frames.as_ref().unwrap();
            let origin = v.eye.floor();
            let eye = v.eye - origin;
            let sun = vec3(-0.48, 0.82, -0.56).normalize();
            let right = Vec3::Y.cross(sun).normalize();
            let up = sun.cross(right);
            let target = v.eye + v.forward * 22.;
            let snap = |v: f32| (v * 16.).round() / 16. - v;
            let focus =
                target - origin + right * snap(target.dot(right)) + up * snap(target.dot(up));
            let light = Mat4::orthographic_rh_gl(-96., 96., -96., 96., 0.1, 640.)
                * Mat4::look_at_rh(focus + sun * 320., focus, Vec3::Y);
            let jitter = if dlss || s.aa == Aa::Taa {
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
                vec2(halton(self.frame % 8 + 1, 2), halton(self.frame % 8 + 1, 3))
            } else {
                Vec2::ZERO
            };
            let vp = Mat4::from_translation(vec3(
                2. * jitter.x / w as f32,
                2. * jitter.y / h as f32,
                0.,
            )) * Mat4::perspective_rh_gl(
                v.fov.to_radians(),
                ow as f32 / oh as f32,
                0.08,
                v.distance.max(256.) * 1.35,
            ) * Mat4::look_at_rh(eye, eye + v.forward, Vec3::Y);
            self.batch.sync(terrain);
            self.materials.bind(s.anisotropy);

            let mut model = Vec::new();
            let mut body = 0;
            if let Some(a) = avatar {
                packed::model(&a.legs, &mut model, origin.y);
                body = model.len();
                packed::model(&a.body, &mut model, origin.y);
                packed::model(&a.head, &mut model, origin.y);
                self.model.data(&model);
            }
            let draw_model = |len: usize| {
                if len > 0 {
                    gl::Disable(gl::CULL_FACE);
                    self.model.bind(0);
                    gl::DrawArrays(gl::TRIANGLES, 0, (len / 4 * 6) as _);
                    gl::Enable(gl::CULL_FACE);
                }
            };
            gl::Enable(gl::CULL_FACE);
            gl::CullFace(gl::BACK);
            gl::FrontFace(gl::CCW);
            gl::Enable(gl::DEPTH_TEST);
            gl::DepthMask(gl::TRUE);
            gl::DepthFunc(gl::LEQUAL);
            self.depth.use_program();
            self.depth.v3(c"Eye", eye);
            self.depth.f(c"TerrainRange", v.distance);
            self.shadow.bind();
            gl::Clear(gl::DEPTH_BUFFER_BIT);
            self.batch
                .draw(&self.cull, &self.depth, light, v.eye, true, 300.);
            draw_model(model.len());
            if s.gi && self.materials.voxelize(world, v.eye, terrain.edit_revision) {
                self.shadow.depth.as_ref().unwrap().bind(6, gl::TEXTURE_2D);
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
            let scene = f.multi.as_ref().unwrap_or(&f.scene);
            scene.bind();
            gl::Clear(gl::DEPTH_BUFFER_BIT);
            gl::Disable(gl::DEPTH_TEST);
            self.sky.use_program();
            self.sky.mat(c"Inv", vp.inverse());
            self.sky.v3(c"Eye", eye);
            self.sky.f(c"Clock", get_time() as f32);
            triangle();
            gl::Enable(gl::DEPTH_TEST);
            self.world.use_program();
            self.world.mat(c"Light", light);
            self.world.v3(c"Eye", eye);
            self.world.v3(c"Grid", self.materials.grid);
            self.world.i(c"GI", s.gi as i32);
            self.world
                .v3(c"Hit", hit.map_or(Vec3::splat(-999.), |h| h.cell.as_vec3()));
            self.world.f(c"Range", v.distance);
            self.world.f(c"Clock", get_time() as f32);
            self.shadow.depth.as_ref().unwrap().bind(6, gl::TEXTURE_2D);
            self.batch
                .draw(&self.cull, &self.world, vp, v.eye, false, v.distance);
            draw_model(if avatar.is_some_and(|a| a.show_head) {
                model.len()
            } else {
                body
            });
            gl::Disable(gl::CULL_FACE);
            gl::Disable(gl::DEPTH_TEST);
            if f.multi.is_some() {
                scene.copy(&f.scene, gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);
            }
            f.post.bind();
            f.scene.color.bind(4, gl::TEXTURE_2D);
            f.scene.depth.as_ref().unwrap().bind(5, gl::TEXTURE_2D);
            let atmos = &self.effects.atmos;
            atmos.use_program();
            atmos.mat(c"Inv", vp.inverse());
            atmos.mat(c"Light", light);
            atmos.v3(c"Eye", eye);
            atmos.v3(c"Origin", origin);
            atmos.i(c"Dof", s.dof as i32);
            atmos.f(c"Range", v.distance);
            triangle();
            let valid = !resize
                && self.world_id == terrain.identity
                && self.prev_mode == Some((s.aa, s.upscale))
                && self.prev_origin.distance(origin) < 24.;
            let mut result = &f.post.color;
            if dlss
                && self
                    .dlss
                    .evaluate(f, vp, self.prev, origin - self.prev_origin, jitter, !valid)
            {
                result = &f.up.color;
            } else if s.aa == Aa::Taa {
                let hi = self.frame % 2;
                f.history[hi].bind();
                f.post.color.bind(4, gl::TEXTURE_2D);
                f.history[1 - hi].color.bind(6, gl::TEXTURE_2D);
                let taa = &self.effects.taa;
                taa.use_program();
                taa.mat(c"Inv", vp.inverse());
                taa.mat(c"Prev", self.prev);
                taa.v3(c"Delta", origin - self.prev_origin);
                taa.i(c"Valid", valid as i32);
                triangle();
                result = &f.history[hi].color;
            } else if s.aa == Aa::Smaa {
                result = self.effects.smaa(f);
            }
            self.effects
                .display(result, f, reduced && result.0 != f.up.color.0);
            if timing {
                gl::EndQuery(gl::TIME_ELAPSED);
                self.issued[timer] = true;
            }
            self.prev = vp;
            self.prev_origin = origin;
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
