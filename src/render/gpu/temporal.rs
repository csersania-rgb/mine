use super::{glutil::*, targets::Frames};
use crate::settings::Upscale;
use macroquad::prelude::*;
use std::sync::atomic::{AtomicU8, Ordering};

static CAPABILITIES: AtomicU8 = AtomicU8::new(0);
pub fn available(mode: Upscale) -> bool {
    CAPABILITIES.load(Ordering::Relaxed) & bit(mode) != 0
}
fn bit(mode: Upscale) -> u8 {
    match mode {
        Upscale::Fsr2 => 1,
        Upscale::Fsr3 => 2,
        _ => 0,
    }
}
pub unsafe fn probe() {
    CAPABILITIES.store(
        if cfg!(ffx)
            && extension("GL_EXT_memory_object_win32")
            && std::env::current_exe()
                .is_ok_and(|p| p.with_file_name("amd_fidelityfx_dx12.dll").is_file())
        {
            3
        } else {
            0
        },
        Ordering::Relaxed,
    );
}
pub struct Camera {
    pub vp: Mat4,
    pub prev: Mat4,
    pub delta: Vec3,
    pub jitter: Vec2,
    pub reset: bool,
    pub far: f32,
    pub fov: f32,
}
pub unsafe fn inputs(p: &Program, f: &Frames, vp: Mat4, prev: Mat4, delta: Vec3, ids: &[u32; 4]) {
    let (w, h, _, _, _) = f.size;
    p.use_program();
    p.mat(c"Inv", vp.inverse());
    p.mat(c"Prev", prev);
    p.v3(c"Delta", delta);
    f.post.color.bind(4, gl::TEXTURE_2D);
    f.scene.depth.as_ref().unwrap().bind(5, gl::TEXTURE_2D);
    for (i, fmt) in [gl::RGBA16F, gl::R32F, gl::RG16F].into_iter().enumerate() {
        gl::BindImageTexture(i as _, ids[i], 0, gl::FALSE, 0, gl::WRITE_ONLY, fmt);
    }
    gl::DispatchCompute((w as u32).div_ceil(8), (h as u32).div_ceil(8), 1);
    gl::MemoryBarrier(gl::ALL_BARRIER_BITS);
}
pub unsafe fn output(f: &Frames, texture: u32) {
    gl::CopyImageSubData(
        texture,
        gl::TEXTURE_2D,
        0,
        0,
        0,
        0,
        f.up.color.0,
        gl::TEXTURE_2D,
        0,
        0,
        0,
        0,
        f.up.w,
        f.up.h,
        1,
    );
}
#[cfg(ffx)]
extern "C" {
    fn mine_fsr_open(path: *const u16, mode: i32) -> *mut std::ffi::c_void;
    fn mine_fsr_prepare(
        p: *mut std::ffi::c_void,
        w: i32,
        h: i32,
        ow: i32,
        oh: i32,
        ids: *mut u32,
    ) -> bool;
    fn mine_fsr_run(
        p: *mut std::ffi::c_void,
        x: f32,
        y: f32,
        ms: f32,
        far: f32,
        fov: f32,
        reset: bool,
    ) -> bool;
    fn mine_fsr_close(p: *mut std::ffi::c_void);
}
pub struct FidelityFx {
    #[cfg(ffx)]
    handle: *mut std::ffi::c_void,
    #[cfg(ffx)]
    mode: Upscale,
    #[cfg(ffx)]
    staging: Option<(i32, i32, [Texture; 3])>,
    #[cfg(ffx)]
    program: Program,
}
impl FidelityFx {
    pub unsafe fn new() -> Result<Self, String> {
        Ok(Self {
            #[cfg(ffx)]
            handle: std::ptr::null_mut(),
            #[cfg(ffx)]
            mode: Upscale::Native,
            #[cfg(ffx)]
            staging: None,
            #[cfg(ffx)]
            program: Program::new(&[(gl::COMPUTE_SHADER, include_str!("motion.comp"))])?,
        })
    }
    #[cfg(not(ffx))]
    pub unsafe fn evaluate(&mut self, _: Upscale, _: &Frames, _: Camera) -> bool {
        false
    }
    #[cfg(ffx)]
    pub unsafe fn evaluate(&mut self, mode: Upscale, f: &Frames, c: Camera) -> bool {
        use std::os::windows::ffi::OsStrExt;
        if self.mode != mode {
            mine_fsr_close(self.handle);
            self.handle = std::ptr::null_mut();
            self.mode = mode;
            if let Ok(exe) = std::env::current_exe() {
                let path: Vec<u16> = exe
                    .with_file_name("amd_fidelityfx_dx12.dll")
                    .as_os_str()
                    .encode_wide()
                    .chain(Some(0))
                    .collect();
                self.handle =
                    mine_fsr_open(path.as_ptr(), if mode == Upscale::Fsr2 { 2 } else { 3 });
            }
        }
        let (w, h, ow, oh, _) = f.size;
        let mut ids = [0; 4];
        if !self.handle.is_null() && mine_fsr_prepare(self.handle, w, h, ow, oh, ids.as_mut_ptr()) {
            if self
                .staging
                .as_ref()
                .is_none_or(|(sw, sh, _)| (*sw, *sh) != (w, h))
            {
                self.staging = Some((
                    w,
                    h,
                    [gl::RGBA16F, gl::R32F, gl::RG16F]
                        .map(|format| Texture::image(w, h, format, gl::RGBA, None)),
                ));
            }
            let staging = &self.staging.as_ref().unwrap().2;
            let local = [staging[0].0, staging[1].0, staging[2].0, 0];
            inputs(
                &self.program,
                f,
                c.vp,
                if c.reset { c.vp } else { c.prev },
                if c.reset { Vec3::ZERO } else { c.delta },
                &local,
            );
            for (src, dst) in local.iter().zip(ids).take(3) {
                gl::CopyImageSubData(
                    *src,
                    gl::TEXTURE_2D,
                    0,
                    0,
                    0,
                    0,
                    dst,
                    gl::TEXTURE_2D,
                    0,
                    0,
                    0,
                    0,
                    w,
                    h,
                    1,
                );
            }
            if mine_fsr_run(
                self.handle,
                // Shared texture rows retain their GL order. The SDK subtracts
                // this raster offset both for sampling and for motion cancellation.
                c.jitter.x,
                c.jitter.y,
                get_frame_time() * 1000.,
                c.far,
                c.fov,
                c.reset,
            ) {
                output(f, ids[3]);
                return true;
            }
        }
        CAPABILITIES.fetch_and(!bit(mode), Ordering::Relaxed);
        eprintln!("MINE: {mode:?} unavailable on this adapter; restoring native resolution");
        false
    }
}
#[cfg(ffx)]
impl Drop for FidelityFx {
    fn drop(&mut self) {
        unsafe { mine_fsr_close(self.handle) }
    }
}
