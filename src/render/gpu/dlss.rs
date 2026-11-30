use super::targets::Frames;
use macroquad::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
static AVAILABLE: AtomicBool = AtomicBool::new(false);
pub fn available() -> bool {
    AVAILABLE.load(Ordering::Relaxed)
}
pub struct Bridge {
    #[cfg(ngx)]
    handle: *mut std::ffi::c_void,
    #[cfg(ngx)]
    inputs: Option<super::glutil::Program>,
}
#[cfg(ngx)]
extern "C" {
    fn mine_ngx_open() -> *mut std::ffi::c_void;
    fn mine_ngx_begin(
        p: *mut std::ffi::c_void,
        w: i32,
        h: i32,
        ow: i32,
        oh: i32,
        names: *mut u32,
    ) -> bool;
    fn mine_ngx_run(p: *mut std::ffi::c_void, x: f32, y: f32, reset: bool) -> bool;
    fn mine_ngx_end(p: *mut std::ffi::c_void);
    fn mine_ngx_close(p: *mut std::ffi::c_void);
}
impl Bridge {
    pub unsafe fn new(_gpu: &str) -> Self {
        #[cfg(ngx)]
        {
            let inputs = if _gpu.to_ascii_lowercase().contains("nvidia") {
                super::glutil::Program::new(&[(gl::COMPUTE_SHADER, include_str!("motion.comp"))])
                    .ok()
            } else {
                None
            };
            let handle = if inputs.is_some() {
                mine_ngx_open()
            } else {
                std::ptr::null_mut()
            };
            AVAILABLE.store(!handle.is_null(), Ordering::Relaxed);
            Self { handle, inputs }
        }
        #[cfg(not(ngx))]
        Self {}
    }
    #[cfg(not(ngx))]
    pub unsafe fn evaluate(&self, _: &Frames, _: Mat4, _: Mat4, _: Vec3, _: Vec2, _: bool) -> bool {
        false
    }
    #[cfg(ngx)]
    pub unsafe fn evaluate(
        &self,
        f: &Frames,
        vp: Mat4,
        prev: Mat4,
        delta: Vec3,
        jitter: Vec2,
        reset: bool,
    ) -> bool {
        let (w, h, ow, oh, _) = f.size;
        let mut ids = [0; 4];
        let Some(p) = &self.inputs else { return false };
        if !mine_ngx_begin(self.handle, w, h, ow, oh, ids.as_mut_ptr()) {
            AVAILABLE.store(false, Ordering::Relaxed);
            return false;
        }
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
        if !mine_ngx_run(self.handle, -jitter.x, -jitter.y, reset) {
            AVAILABLE.store(false, Ordering::Relaxed);
            return false;
        }
        gl::CopyImageSubData(
            ids[3],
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
            ow,
            oh,
            1,
        );
        mine_ngx_end(self.handle);
        true
    }
}
#[cfg(ngx)]
impl Drop for Bridge {
    fn drop(&mut self) {
        unsafe { mine_ngx_close(self.handle) }
        AVAILABLE.store(false, Ordering::Relaxed);
    }
}
