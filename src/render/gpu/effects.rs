use super::{glutil::*, targets::*};
use macroquad::prelude::*;
const FULL: &str = include_str!("full.vert");
pub unsafe fn screen(fragment: &str) -> Result<Program, String> {
    Program::new(&[(gl::VERTEX_SHADER, FULL), (gl::FRAGMENT_SHADER, fragment)])
}
pub struct Effects {
    pub resolve: Program,
    pub atmos: Program,
    pub taa: Program,
    smaa: [Program; 3],
    fsr: [Program; 2],
    area: Texture,
    search: Texture,
    pub copy: Program,
}
impl Effects {
    pub unsafe fn new() -> Result<Self, String> {
        let smaa = |body: &str| {
            let src=format!("#version 430 core\n#define SMAA_GLSL_4 1\n#define SMAA_PRESET_HIGH 1\nuniform vec2 Size;\n#define SMAA_RT_METRICS vec4(1./Size,Size)\n{}\nin vec2 uv;out vec4 color;layout(binding=4) uniform sampler2D InputTex;layout(binding=5) uniform sampler2D Edges;layout(binding=6) uniform sampler2D Area;layout(binding=7) uniform sampler2D Search;\nvoid main(){{{body}}}",include_str!("../vendor/smaa/SMAA.hlsl"));
            screen(&src)
        };
        let fsr = |pass: &str, body: &str| {
            let src=format!("#version 430 core\n#define A_GPU 1\n#define A_GLSL 1\n{}\n#define {pass} 1\n{}\nlayout(binding=4) uniform sampler2D InputTex;uniform vec2 Size;out vec4 color;\n{body}",include_str!("../vendor/fsr/ffx_a.h"),include_str!("../vendor/fsr/ffx_fsr1.h"));
            screen(&src)
        };
        let easu=fsr("FSR_EASU_F","vec4 FsrEasuRF(vec2 p){return textureGather(InputTex,p,0);}vec4 FsrEasuGF(vec2 p){return textureGather(InputTex,p,1);}vec4 FsrEasuBF(vec2 p){return textureGather(InputTex,p,2);}void main(){vec2 s=textureSize(InputTex,0);uvec4 a,b,c,d;FsrEasuCon(a,b,c,d,s.x,s.y,s.x,s.y,Size.x,Size.y);vec3 v;FsrEasuF(v,uvec2(gl_FragCoord.xy),a,b,c,d);color=vec4(v,1);}")?;
        let rcas=fsr("FSR_RCAS_F","vec4 FsrRcasLoadF(ivec2 p){return texelFetch(InputTex,clamp(p,ivec2(0),textureSize(InputTex,0)-1),0);}void FsrRcasInputF(inout float r,inout float g,inout float b){}void main(){uvec4 c;FsrRcasCon(c,0.65);vec3 v;FsrRcasF(v.r,v.g,v.b,uvec2(gl_FragCoord.xy),c);color=vec4(v,1);}")?;
        Ok(Self{resolve:screen(include_str!("resolve.frag"))?,atmos:screen(include_str!("atmosphere.frag"))?,taa:screen(include_str!("taa.frag"))?,
    smaa:[smaa("vec4 o[3];SMAAEdgeDetectionVS(uv,o);color=vec4(SMAALumaEdgeDetectionPS(uv,o,InputTex),0,1);")?,
    smaa("vec4 o[3];vec2 pix;SMAABlendingWeightCalculationVS(uv,pix,o);color=SMAABlendingWeightCalculationPS(uv,pix,o,Edges,Area,Search,vec4(0));")?,
    smaa("vec4 o;SMAANeighborhoodBlendingVS(uv,o);color=SMAANeighborhoodBlendingPS(uv,o,InputTex,Edges);")?],fsr:[easu,rcas],
    area:Texture::image(160,560,gl::RG8,gl::RG,Some(include_bytes!("../vendor/smaa/AreaTex.bin"))),search:Texture::image(64,16,gl::R8,gl::RED,Some(include_bytes!("../vendor/smaa/SearchTex.bin"))),
    copy:screen("#version 430 core\nin vec2 uv;out vec4 color;layout(binding=4) uniform sampler2D Image;void main(){color=vec4(texture(Image,uv).rgb,1.);}")?})
    }
    pub unsafe fn smaa<'a>(&self, f: &'a Frames) -> &'a Texture {
        let size = vec2(f.scene.w as f32, f.scene.h as f32);
        f.post.color.bind(4, gl::TEXTURE_2D);
        self.area.bind(6, gl::TEXTURE_2D);
        self.search.bind(7, gl::TEXTURE_2D);
        for (i, t) in [&f.aux, &f.weight, &f.history[0]].into_iter().enumerate() {
            t.bind();
            gl::ClearBufferfv(gl::COLOR, 0, [0f32; 4].as_ptr());
            self.smaa[i].use_program();
            self.smaa[i].v2(c"Size", size);
            if i == 1 {
                f.aux.color.bind(5, gl::TEXTURE_2D)
            } else if i == 2 {
                f.weight.color.bind(5, gl::TEXTURE_2D)
            }
            triangle();
        }
        &f.history[0].color
    }
    pub unsafe fn display(&self, texture: u32, f: &Frames, fsr: bool) {
        gl::ActiveTexture(gl::TEXTURE4);
        gl::BindTexture(gl::TEXTURE_2D, texture);
        if fsr {
            f.up.bind();
            self.fsr[0].use_program();
            self.fsr[0].v2(c"Size", vec2(f.up.w as f32, f.up.h as f32));
            triangle();
            f.up.color.bind(4, gl::TEXTURE_2D);
            self.fsr[1].use_program();
        } else {
            self.copy.use_program();
        }
        gl::BindFramebuffer(gl::FRAMEBUFFER, 0);
        gl::Viewport(0, 0, f.up.w, f.up.h);
        triangle();
    }
}
