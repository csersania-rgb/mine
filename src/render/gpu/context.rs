//! Miniquad creates a GL 3.1 window on Windows. A second context uses the same
//! drawable for the GL 4.3 world pass; UI and input retain their original context.
#[cfg(windows)]
mod wgl {
    use std::{ffi::c_void, ptr};
    type Handle = *mut c_void;
    #[link(name = "opengl32")]
    extern "system" {
        fn wglGetCurrentContext() -> Handle;
        fn wglGetCurrentDC() -> Handle;
        fn wglGetProcAddress(name: *const i8) -> *const c_void;
        fn wglMakeCurrent(dc: Handle, rc: Handle) -> i32;
        fn wglDeleteContext(rc: Handle) -> i32;
    }
    pub struct Context {
        rc: Handle,
        dc: Handle,
    }
    pub struct Scope(Handle, Handle);
    impl Context {
        pub unsafe fn new() -> Option<Self> {
            let ptr = wglGetProcAddress(c"wglCreateContextAttribsARB".as_ptr());
            if ptr.is_null() {
                return None;
            }
            let create: unsafe extern "system" fn(Handle, Handle, *const i32) -> Handle =
                std::mem::transmute(ptr);
            let dc = wglGetCurrentDC();
            let rc = create(
                dc,
                ptr::null_mut(),
                [0x2091, 4, 0x2092, 3, 0x9126, 1, 0].as_ptr(),
            );
            (!rc.is_null()).then_some(Self { rc, dc })
        }
        pub unsafe fn enter(&self) -> Option<Scope> {
            let old = Scope(wglGetCurrentDC(), wglGetCurrentContext());
            (wglMakeCurrent(self.dc, self.rc) != 0).then_some(old)
        }
    }
    impl Drop for Scope {
        fn drop(&mut self) {
            unsafe {
                wglMakeCurrent(self.0, self.1);
            }
        }
    }
    impl Drop for Context {
        fn drop(&mut self) {
            unsafe {
                wglDeleteContext(self.rc);
            }
        }
    }
}
#[cfg(windows)]
pub use wgl::Context;
#[cfg(not(windows))]
pub struct Context;
#[cfg(not(windows))]
impl Context {
    pub unsafe fn new() -> Option<Self> {
        Some(Self)
    }
    pub unsafe fn enter(&self) -> Option<()> {
        Some(())
    }
}
