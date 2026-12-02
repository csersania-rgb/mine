use super::glutil::*;
use crate::world::World;
use macroquad::prelude::*;
type VoxelRequest = (World, IVec3, u64);
type VoxelResult = (IVec3, u64, Vec<[u8; 4]>);
pub struct Materials {
    pub albedo: Texture,
    pub detail: Texture,
    pub volume: Texture,
    requests: std::sync::mpsc::Sender<VoxelRequest>,
    results: std::sync::mpsc::Receiver<VoxelResult>,
    busy: bool,
    max_aniso: f32,
    aniso: i32,
    last: Option<(IVec3, u64)>,
    pub grid: Vec3,
}
impl Materials {
    pub unsafe fn new() -> Self {
        let atlas = Image::from_file_with_format(
            include_bytes!("../../../assets/textures/terrain.png"),
            Some(ImageFormat::Png),
        )
        .unwrap();
        let layers = 63;
        let mut rgb = Vec::new();
        let mut normals = Vec::new();
        let mut colors = [[0; 4]; 64];
        for tile in 0..layers {
            let sample = |x: i32, y: i32| {
                let i = (((tile / 8 * 128 + y.rem_euclid(128)) * 1024
                    + tile % 8 * 128
                    + x.rem_euclid(128))
                    * 4) as usize;
                &atlas.bytes[i..i + 4]
            };
            let luma = |x, y| {
                let p = sample(x, y);
                (p[0] as f32 * 0.3 + p[1] as f32 * 0.59 + p[2] as f32 * 0.11) / 255.
            };
            let mut sum = [0u32; 3];
            let (rough, metal) = match tile {
                9 | 12 => (36, 0),
                11 => (26, 55),
                35..=43 | 47..=51 => (110, 155),
                46 | 52 => (67, 28),
                _ => (206, 0),
            };
            for y in 0..128 {
                for x in 0..128 {
                    let p = sample(x, y);
                    rgb.extend_from_slice(p);
                    let n = vec3(
                        (luma(x - 1, y) - luma(x + 1, y)) * 2.4,
                        (luma(x, y - 1) - luma(x, y + 1)) * 2.4,
                        1.,
                    )
                    .normalize();
                    normals.extend([
                        (127.5 + n.x * 127.5) as u8,
                        (127.5 + n.y * 127.5) as u8,
                        (rough as f32 + 20. * (luma(x, y) - 0.5)) as u8,
                        metal,
                    ]);
                    for i in 0..3 {
                        sum[i] += p[i] as u32;
                    }
                }
            }
            colors[tile as usize] = [
                (sum[0] / 16384) as u8,
                (sum[1] / 16384) as u8,
                (sum[2] / 16384) as u8,
                255,
            ];
        }
        let array = |unit, data: &[u8]| {
            let t = Texture::new();
            t.bind(unit, gl::TEXTURE_2D_ARRAY);
            gl::TexStorage3D(gl::TEXTURE_2D_ARRAY, 8, gl::RGBA8, 128, 128, layers);
            gl::TexSubImage3D(
                gl::TEXTURE_2D_ARRAY,
                0,
                0,
                0,
                0,
                128,
                128,
                layers,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                data.as_ptr().cast(),
            );
            gl::GenerateMipmap(gl::TEXTURE_2D_ARRAY);
            gl::TexParameteri(
                gl::TEXTURE_2D_ARRAY,
                gl::TEXTURE_MIN_FILTER,
                gl::LINEAR_MIPMAP_LINEAR as _,
            );
            t
        };
        let albedo = array(4, &rgb);
        let detail = array(5, &normals);
        let mut max_aniso = 1.;
        if extension("GL_EXT_texture_filter_anisotropic")
            || extension("GL_ARB_texture_filter_anisotropic")
        {
            gl::GetFloatv(0x84ff, &mut max_aniso);
        }
        let volume = Texture::new();
        volume.bind(7, gl::TEXTURE_3D);
        gl::TexStorage3D(gl::TEXTURE_3D, 6, gl::RGBA8, 32, 32, 32);
        sampling(gl::TEXTURE_3D, gl::LINEAR_MIPMAP_LINEAR);
        gl::TexParameteri(gl::TEXTURE_3D, gl::TEXTURE_WRAP_R, gl::CLAMP_TO_EDGE as _);
        let (requests, jobs) = std::sync::mpsc::channel::<VoxelRequest>();
        let (sender, results) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for (world, origin, rev) in jobs {
                let mut voxels = vec![[0u8; 4]; 32 * 32 * 32];
                for z in 0..32 {
                    for x in 0..32 {
                        let p = origin + ivec3(x, 0, z);
                        let (height, _) = world.overview(p.xz());
                        let mut irradiance = if height > p.y + 32 { 0.10 } else { 1. };
                        for y in (0..32).rev() {
                            let b = world.get(p + IVec3::Y * y);
                            if !b.solid() {
                                continue;
                            }
                            let mut c = colors[b.tile(1)];
                            for channel in &mut c[..3] {
                                *channel = (*channel as f32 * irradiance) as u8;
                            }
                            voxels[(z * 1024 + y * 32 + x) as usize] = c;
                            irradiance *= 0.55;
                        }
                    }
                }
                if sender.send((origin, rev, voxels)).is_err() {
                    break;
                }
            }
        });
        Self {
            albedo,
            detail,
            volume,
            requests,
            results,
            busy: false,
            max_aniso,
            aniso: 0,
            last: None,
            grid: Vec3::ZERO,
        }
    }
    pub unsafe fn bind(&mut self, aniso: i32) {
        for (i, t) in [(4, &self.albedo), (5, &self.detail)] {
            t.bind(i, gl::TEXTURE_2D_ARRAY);
            if self.aniso != aniso && self.max_aniso > 1. {
                gl::TexParameterf(
                    gl::TEXTURE_2D_ARRAY,
                    0x84fe,
                    (aniso as f32).min(self.max_aniso),
                );
            }
        }
        self.aniso = aniso;
        self.volume.bind(7, gl::TEXTURE_3D);
    }
    pub unsafe fn voxelize(&mut self, world: &World, eye: Vec3, revision: u64) -> bool {
        let origin = (eye / 4.).floor().as_ivec3() * 4 - IVec3::splat(16);
        let mut output = None;
        if let Ok((at, rev, voxels)) = self.results.try_recv() {
            self.busy = false;
            if rev == revision && (at - origin).abs().max_element() <= 16 {
                self.grid = at.as_vec3();
                output = Some(voxels);
            }
        }
        if !self.busy && self.last != Some((origin, revision)) {
            let key = eye.xz().floor().as_ivec2() / crate::world::CHUNK;
            if self
                .requests
                .send((world.mesh_snapshot(key), origin, revision))
                .is_ok()
            {
                self.last = Some((origin, revision));
                self.busy = true;
            }
        }
        let Some(voxels) = output else {
            return false;
        };
        self.volume.bind(7, gl::TEXTURE_3D);
        gl::TexSubImage3D(
            gl::TEXTURE_3D,
            0,
            0,
            0,
            0,
            32,
            32,
            32,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            voxels.as_ptr().cast(),
        );
        true
    }
}
