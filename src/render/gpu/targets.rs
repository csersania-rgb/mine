use super::glutil::*;

pub struct Target {
    pub id: u32,
    pub color: Texture,
    pub depth: Option<Texture>,
    pub w: i32,
    pub h: i32,
}
impl Target {
    pub unsafe fn new(w: i32, h: i32, depth: bool, samples: i32) -> Self {
        let id = framebuffer();
        gl::BindFramebuffer(gl::FRAMEBUFFER, id);
        let kind = if samples > 1 {
            gl::TEXTURE_2D_MULTISAMPLE
        } else {
            gl::TEXTURE_2D
        };
        let attachment = |internal, slot| {
            let t = Texture::new();
            t.bind(4, kind);
            if samples > 1 {
                gl::TexImage2DMultisample(kind, samples, internal, w, h, gl::TRUE);
            } else {
                gl::TexStorage2D(kind, 1, internal, w, h);
                sampling(kind, gl::LINEAR);
            }
            gl::FramebufferTexture2D(gl::FRAMEBUFFER, slot, kind, t.0, 0);
            t
        };
        let color = if samples == 0 {
            gl::DrawBuffer(gl::NONE);
            gl::ReadBuffer(gl::NONE);
            Texture::new()
        } else {
            attachment(gl::RGBA16F, gl::COLOR_ATTACHMENT0)
        };
        let depth = depth.then(|| {
            let tex = attachment(gl::DEPTH_COMPONENT24, gl::DEPTH_ATTACHMENT);
            if samples == 1 {
                gl::TexParameteri(kind, gl::TEXTURE_MIN_FILTER, gl::NEAREST as _);
                gl::TexParameteri(kind, gl::TEXTURE_MAG_FILTER, gl::NEAREST as _);
            }
            tex
        });
        assert_eq!(
            gl::CheckFramebufferStatus(gl::FRAMEBUFFER),
            gl::FRAMEBUFFER_COMPLETE
        );
        Self {
            id,
            color,
            depth,
            w,
            h,
        }
    }
    pub unsafe fn bind(&self) {
        gl::BindFramebuffer(gl::FRAMEBUFFER, self.id);
        gl::Viewport(0, 0, self.w, self.h);
    }
    pub unsafe fn copy(&self, to: &Self, mask: u32) {
        gl::BindFramebuffer(gl::READ_FRAMEBUFFER, self.id);
        gl::BindFramebuffer(gl::DRAW_FRAMEBUFFER, to.id);
        gl::BlitFramebuffer(0, 0, self.w, self.h, 0, 0, to.w, to.h, mask, gl::NEAREST);
    }
}
impl Drop for Target {
    fn drop(&mut self) {
        unsafe { gl::DeleteFramebuffers(1, &self.id) }
    }
}
pub unsafe fn triangle() {
    gl::DrawArrays(gl::TRIANGLES, 0, 3);
}
pub struct Frames {
    pub size: (i32, i32, i32, i32, i32),
    pub scene: Target,
    pub multi: Option<Target>,
    pub clouds: Target,
    pub post: Target,
    pub aux: Target,
    pub weight: Target,
    pub history: [Target; 2],
    pub up: Target,
}
impl Frames {
    pub unsafe fn new(size: (i32, i32, i32, i32, i32)) -> Self {
        let (w, h, ow, oh, s) = size;
        Self {
            size,
            scene: Target::new(w, h, true, 1),
            multi: (s > 1).then(|| Target::new(w, h, true, s)),
            clouds: Target::new((w / 4).max(1), (h / 4).max(1), false, 1),
            post: Target::new(w, h, false, 1),
            aux: Target::new(w, h, false, 1),
            weight: Target::new(w, h, false, 1),
            history: std::array::from_fn(|_| Target::new(w, h, false, 1)),
            up: Target::new(ow, oh, false, 1),
        }
    }
}
