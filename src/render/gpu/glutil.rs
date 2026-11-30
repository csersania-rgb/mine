use gl::types::*;
use macroquad::prelude::*;
use std::{
    ffi::{c_void, CStr, CString},
    ptr,
    sync::OnceLock,
};
pub unsafe fn load() -> bool {
    static LIB: OnceLock<libloading::Library> = OnceLock::new();
    #[cfg(windows)]
    let path = "opengl32.dll";
    #[cfg(not(windows))]
    let path = "libGL.so.1";
    let Some(lib) = LIB.get().or_else(|| {
        LIB.set(libloading::Library::new(path).ok()?).ok()?;
        LIB.get()
    }) else {
        return false;
    };
    #[cfg(windows)]
    let name = b"wglGetProcAddress\0";
    #[cfg(not(windows))]
    let name = b"glXGetProcAddressARB\0";
    let Ok(resolve) = lib.get::<unsafe extern "system" fn(*const i8) -> *const c_void>(name) else {
        return false;
    };
    gl::load_with(|s| {
        let n = CString::new(s).unwrap();
        let p = resolve(n.as_ptr());
        if p as usize > 3 && p as usize != usize::MAX {
            p
        } else {
            lib.get::<unsafe extern "system" fn()>(n.as_bytes_with_nul())
                .map_or(ptr::null(), |f| *f as *const c_void)
        }
    });
    gl::DispatchCompute::is_loaded()
        && (integer(gl::MAJOR_VERSION), integer(gl::MINOR_VERSION)) >= (4, 3)
}
pub unsafe fn integer(p: u32) -> i32 {
    let mut n = 0;
    gl::GetIntegerv(p, &mut n);
    n
}
pub unsafe fn extension(name: &str) -> bool {
    (0..integer(gl::NUM_EXTENSIONS)).any(|i| {
        CStr::from_ptr(gl::GetStringi(gl::EXTENSIONS, i as _) as _).to_bytes() == name.as_bytes()
    })
}
pub unsafe fn framebuffer() -> u32 {
    let mut n = 0;
    gl::GenFramebuffers(1, &mut n);
    n
}
pub struct Program(pub GLuint);
impl Drop for Program {
    fn drop(&mut self) {
        unsafe { gl::DeleteProgram(self.0) }
    }
}
impl Program {
    pub unsafe fn new(stages: &[(u32, &str)]) -> Result<Self, String> {
        let p = Self(gl::CreateProgram());
        for &(kind, src) in stages {
            let id = gl::CreateShader(kind);
            let len = src.len() as i32;
            gl::ShaderSource(id, 1, &src.as_ptr().cast(), &len);
            gl::CompileShader(id);
            let mut ok = 0;
            gl::GetShaderiv(id, gl::COMPILE_STATUS, &mut ok);
            if ok == 0 {
                let mut log = vec![0u8; 8192];
                gl::GetShaderInfoLog(id, 8192, ptr::null_mut(), log.as_mut_ptr().cast());
                gl::DeleteShader(id);
                return Err(String::from_utf8_lossy(&log).trim_end_matches('\0').into());
            }
            gl::AttachShader(p.0, id);
            gl::DeleteShader(id);
        }
        gl::LinkProgram(p.0);
        let mut ok = 0;
        gl::GetProgramiv(p.0, gl::LINK_STATUS, &mut ok);
        if ok == 0 {
            let mut log = vec![0u8; 8192];
            gl::GetProgramInfoLog(p.0, 8192, ptr::null_mut(), log.as_mut_ptr().cast());
            return Err(String::from_utf8_lossy(&log).trim_end_matches('\0').into());
        }
        Ok(p)
    }
    pub unsafe fn use_program(&self) {
        gl::UseProgram(self.0)
    }
    fn loc(&self, k: &CStr) -> i32 {
        unsafe { gl::GetUniformLocation(self.0, k.as_ptr()) }
    }
    pub unsafe fn mat(&self, k: &CStr, m: Mat4) {
        gl::UniformMatrix4fv(self.loc(k), 1, gl::FALSE, m.to_cols_array().as_ptr())
    }
    pub unsafe fn v3(&self, k: &CStr, v: Vec3) {
        gl::Uniform3f(self.loc(k), v.x, v.y, v.z)
    }
    pub unsafe fn v2(&self, k: &CStr, v: Vec2) {
        gl::Uniform2f(self.loc(k), v.x, v.y)
    }
    pub unsafe fn f(&self, k: &CStr, v: f32) {
        gl::Uniform1f(self.loc(k), v)
    }
    pub unsafe fn i(&self, k: &CStr, v: i32) {
        gl::Uniform1i(self.loc(k), v)
    }
}
pub struct Buffer(pub u32);
impl Buffer {
    pub unsafe fn new() -> Self {
        let mut id = 0;
        gl::GenBuffers(1, &mut id);
        Self(id)
    }
    pub unsafe fn data<T>(&self, items: &[T]) {
        gl::BindBuffer(gl::SHADER_STORAGE_BUFFER, self.0);
        gl::BufferData(
            gl::SHADER_STORAGE_BUFFER,
            std::mem::size_of_val(items) as _,
            items.as_ptr().cast(),
            gl::DYNAMIC_DRAW,
        );
    }
    pub unsafe fn bind(&self, index: u32) {
        gl::BindBufferBase(gl::SHADER_STORAGE_BUFFER, index, self.0)
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { gl::DeleteBuffers(1, &self.0) }
    }
}
pub struct Texture(pub u32);
impl Texture {
    pub unsafe fn new() -> Self {
        let mut n = 0;
        gl::GenTextures(1, &mut n);
        Self(n)
    }
    pub unsafe fn bind(&self, unit: u32, target: u32) {
        gl::ActiveTexture(gl::TEXTURE0 + unit);
        gl::BindTexture(target, self.0);
    }
    pub unsafe fn image(w: i32, h: i32, format: u32, kind: u32, data: Option<&[u8]>) -> Self {
        let t = Self::new();
        t.bind(4, gl::TEXTURE_2D);
        gl::TexStorage2D(gl::TEXTURE_2D, 1, format, w, h);
        if let Some(bytes) = data {
            gl::TexSubImage2D(
                gl::TEXTURE_2D,
                0,
                0,
                0,
                w,
                h,
                kind,
                gl::UNSIGNED_BYTE,
                bytes.as_ptr().cast(),
            );
        }
        sampling(gl::TEXTURE_2D, gl::LINEAR);
        t
    }
}
pub unsafe fn sampling(target: u32, filter: u32) {
    for axis in [gl::TEXTURE_WRAP_S, gl::TEXTURE_WRAP_T] {
        gl::TexParameteri(target, axis, gl::CLAMP_TO_EDGE as _);
    }
    gl::TexParameteri(target, gl::TEXTURE_MIN_FILTER, filter as _);
    gl::TexParameteri(target, gl::TEXTURE_MAG_FILTER, gl::LINEAR as _);
}
impl Drop for Texture {
    fn drop(&mut self) {
        unsafe { gl::DeleteTextures(1, &self.0) }
    }
}
// Restore the GL state shared with Macroquad's batched UI.
pub struct Guard {
    program: i32,
    vao: i32,
    active: i32,
    draw: i32,
    read: i32,
    depth: i32,
    cull: i32,
    front: i32,
    mask: u8,
    viewport: [i32; 4],
    flags: [bool; 5],
}
const FLAGS: [u32; 5] = [
    gl::DEPTH_TEST,
    gl::CULL_FACE,
    gl::BLEND,
    gl::SCISSOR_TEST,
    gl::MULTISAMPLE,
];
impl Guard {
    pub unsafe fn save() -> Self {
        let mut viewport = [0; 4];
        gl::GetIntegerv(gl::VIEWPORT, viewport.as_mut_ptr());
        let mut mask = 0;
        gl::GetBooleanv(gl::DEPTH_WRITEMASK, &mut mask);
        Self {
            program: integer(gl::CURRENT_PROGRAM),
            vao: integer(gl::VERTEX_ARRAY_BINDING),
            active: integer(gl::ACTIVE_TEXTURE),
            draw: integer(gl::DRAW_FRAMEBUFFER_BINDING),
            read: integer(gl::READ_FRAMEBUFFER_BINDING),
            depth: integer(gl::DEPTH_FUNC),
            cull: integer(gl::CULL_FACE_MODE),
            front: integer(gl::FRONT_FACE),
            viewport,
            mask,
            flags: FLAGS.map(|f| gl::IsEnabled(f) != 0),
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe {
            gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, self.draw as _);
            gl::BindFramebuffer(gl::READ_FRAMEBUFFER, self.read as _);
            gl::UseProgram(self.program as _);
            gl::BindVertexArray(self.vao as _);
            gl::ActiveTexture(self.active as _);
            gl::DepthFunc(self.depth as _);
            gl::DepthMask(self.mask);
            gl::CullFace(self.cull as _);
            gl::FrontFace(self.front as _);
            let [x, y, w, h] = self.viewport;
            gl::Viewport(x, y, w, h);
            for (f, on) in FLAGS.into_iter().zip(self.flags) {
                if on {
                    gl::Enable(f)
                } else {
                    gl::Disable(f)
                }
            }
        }
    }
}
