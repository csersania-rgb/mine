use super::{glutil::Program, targets::Frames, temporal};
use macroquad::prelude::*;
use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, Ordering},
};

static AVAILABLE: AtomicBool = AtomicBool::new(false);
pub fn available() -> bool {
    AVAILABLE.load(Ordering::Relaxed)
}
type Begin = unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32, *mut u32) -> bool;
type Run = unsafe extern "C" fn(*mut c_void, f32, f32, bool) -> bool;
type End = unsafe extern "C" fn(*mut c_void);
struct Ngx {
    _library: libloading::Library,
    inputs: Program,
    handle: *mut c_void,
    begin: Begin,
    run: Run,
    end: End,
    close: End,
}
impl Ngx {
    unsafe fn open() -> Option<Self> {
        let path = std::env::current_exe().ok()?.with_file_name("mine_ngx.dll");
        let library = libloading::Library::new(path).ok()?;
        let open = *library
            .get::<unsafe extern "C" fn() -> *mut c_void>(b"mine_ngx_open\0")
            .ok()?;
        let begin = *library.get::<Begin>(b"mine_ngx_begin\0").ok()?;
        let run = *library.get::<Run>(b"mine_ngx_run\0").ok()?;
        let end = *library.get::<End>(b"mine_ngx_end\0").ok()?;
        let close = *library.get::<End>(b"mine_ngx_close\0").ok()?;
        let inputs = Program::new(&[(gl::COMPUTE_SHADER, include_str!("motion.comp"))]).ok()?;
        let handle = open();
        if handle.is_null() {
            return None;
        }
        Some(Self {
            _library: library,
            inputs,
            handle,
            begin,
            run,
            end,
            close,
        })
    }
}
impl Drop for Ngx {
    fn drop(&mut self) {
        unsafe { (self.close)(self.handle) }
        AVAILABLE.store(false, Ordering::Relaxed);
    }
}
pub struct Bridge(Option<Ngx>);
impl Bridge {
    pub unsafe fn new(gpu: &str) -> Self {
        let ngx = if cfg!(windows) && gpu.to_ascii_lowercase().contains("nvidia") {
            Ngx::open()
        } else {
            None
        };
        AVAILABLE.store(ngx.is_some(), Ordering::Relaxed);
        Self(ngx)
    }
    pub unsafe fn evaluate(
        &self,
        f: &Frames,
        vp: Mat4,
        prev: Mat4,
        delta: Vec3,
        jitter: Vec2,
        reset: bool,
    ) -> bool {
        let Some(n) = &self.0 else {
            return false;
        };
        let (w, h, ow, oh, _) = f.size;
        let mut ids = [0; 4];
        if (n.begin)(n.handle, w, h, ow, oh, ids.as_mut_ptr()) {
            temporal::inputs(
                &n.inputs,
                f,
                vp,
                if reset { vp } else { prev },
                if reset { Vec3::ZERO } else { delta },
                &ids,
            );
            if (n.run)(n.handle, -jitter.x, -jitter.y, reset) {
                temporal::output(f, ids[3]);
                (n.end)(n.handle);
                return true;
            }
        }
        AVAILABLE.store(false, Ordering::Relaxed);
        false
    }
}
