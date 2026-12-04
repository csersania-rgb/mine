//! Build conservative depth from the guaranteed solid core of resident chunks.
use super::{
    batch::{Batch, Pass},
    glutil::*,
    targets::Target,
};
use macroquad::prelude::*;

const WIDTH: i32 = 512;
const HEIGHT: i32 = 256;
const LEVELS: i32 = WIDTH.ilog2() as i32 + 1;

pub struct Hierarchy {
    depth: Target,
    pyramid: Texture,
    raster: Program,
    opaque: Program,
    reduce: Program,
}

impl Hierarchy {
    pub unsafe fn new() -> Result<Self, String> {
        let depth = Target::new(WIDTH, HEIGHT, true, 0);
        let pyramid = Texture::new();
        pyramid.bind(13, gl::TEXTURE_2D);
        gl::TexStorage2D(gl::TEXTURE_2D, LEVELS, gl::R32F, WIDTH, HEIGHT);
        sampling(gl::TEXTURE_2D, gl::NEAREST_MIPMAP_NEAREST);
        let raster = Program::new(&[
            (gl::VERTEX_SHADER, include_str!("occluder.vert")),
            (gl::FRAGMENT_SHADER, "#version 430 core\nvoid main(){}"),
        ])?;
        let reduce = Program::new(&[(gl::COMPUTE_SHADER, include_str!("hiz.comp"))])?;
        Ok(Self {
            depth,
            pyramid,
            raster,
            opaque:Program::new(&[(gl::VERTEX_SHADER,include_str!("world.vert")),(gl::FRAGMENT_SHADER,
                "#version 430 core\nflat in int face;flat in int tile;void main(){if(face==0 || tile==7 || tile==55 || tile==56 || tile==9 || tile==12)discard;}")])?,
            reduce,
        })
    }
    pub unsafe fn build(&self, batch: &Batch, cull: &Program, vp: Mat4, eye: Vec3, near: f32) {
        self.depth.bind();
        gl::Enable(gl::DEPTH_TEST);
        gl::Disable(gl::CULL_FACE);
        gl::Clear(gl::DEPTH_BUFFER_BIT);
        self.raster.use_program();
        self.raster.mat(c"VP", vp);
        self.raster.v3(c"Origin", eye.floor());
        self.raster.v3(c"Eye", eye);
        self.raster.f(c"Near", near);
        batch.descriptions.bind(1);
        gl::DrawArraysInstanced(gl::TRIANGLES, 0, 36, batch.count);
        gl::Enable(gl::CULL_FACE);
        // Real nearby opaque faces also cover buildings and hills above the core.
        batch.draw(cull, &self.opaque, vp, eye, Pass::Occluder, near);
        gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
        self.depth.depth.as_ref().unwrap().bind(14, gl::TEXTURE_2D);
        self.pyramid.bind(13, gl::TEXTURE_2D);
        self.reduce.use_program();
        for level in 0..LEVELS {
            self.reduce.i(c"Level", level);
            gl::BindImageTexture(
                0,
                self.pyramid.0,
                level,
                gl::FALSE,
                0,
                gl::WRITE_ONLY,
                gl::R32F,
            );
            gl::DispatchCompute(
                ((WIDTH >> level).max(1) as u32).div_ceil(8),
                ((HEIGHT >> level).max(1) as u32).div_ceil(8),
                1,
            );
            gl::MemoryBarrier(gl::TEXTURE_FETCH_BARRIER_BIT | gl::SHADER_IMAGE_ACCESS_BARRIER_BIT);
        }
    }
}
