use super::{
    super::{mesh::Terrain, packed::Vertex},
    glutil::*,
};
use macroquad::prelude::*;
use std::{
    collections::{HashMap, HashSet},
    mem::size_of,
    ptr,
};
#[derive(Clone, Copy)]
pub enum Pass {
    Scene,
    NearShadow,
    FarShadow,
    Occluder,
}
#[derive(Clone, Copy, PartialEq)]
#[repr(C)]
struct Descriptor {
    bounds: [f32; 4],
    vertical: [f32; 4],
    draw: [u32; 4],
}
pub struct Batch {
    pub vertices: Buffer,
    indices: Buffer,
    indexed_quads: usize,
    staging: Buffer,
    pub ready: Texture,
    pub(super) descriptions: Buffer,
    commands: Buffer,
    descriptor_capacity: usize,
    sorted: Vec<Descriptor>,
    order_anchor: Option<IVec2>,
    locations: HashMap<u64, (usize, usize)>,
    active: HashSet<u64>,
    free: Vec<(usize, usize)>,
    capacity: usize,
    tail: usize,
    revision: (u64, u64),
    pub count: i32,
    pub quads: usize,
}
impl Batch {
    pub unsafe fn new() -> Self {
        Self {
            vertices: Buffer::new(),
            indices: Buffer::new(),
            indexed_quads: 0,
            staging: Buffer::new(),
            ready: Texture::image(64, 64, gl::R8, gl::RED, None),
            descriptions: Buffer::new(),
            commands: Buffer::new(),
            descriptor_capacity: 0,
            sorted: Vec::new(),
            order_anchor: None,
            locations: HashMap::new(),
            active: HashSet::new(),
            free: Vec::new(),
            capacity: 0,
            tail: 0,
            revision: (0, 0),
            count: 0,
            quads: 0,
        }
    }
    pub unsafe fn prepare_indices(&mut self, vertices: usize) {
        let quads = vertices.div_ceil(4);
        gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, self.indices.0);
        if quads <= self.indexed_quads {
            return;
        }
        self.indexed_quads = quads.next_power_of_two();
        let indices: Vec<u32> = (0..self.indexed_quads as u32)
            .flat_map(|q| [0, 2, 1, 0, 3, 2].map(|i| q * 4 + i))
            .collect();
        gl::BufferData(
            gl::ELEMENT_ARRAY_BUFFER,
            std::mem::size_of_val(indices.as_slice()) as _,
            indices.as_ptr().cast(),
            gl::STATIC_DRAW,
        );
    }
    pub unsafe fn sync(&mut self, t: &Terrain, eye: Vec3) {
        let rev = (t.revision, t.horizon.revision);
        let anchor = eye.xz().as_ivec2() / 32;
        if self.revision == rev {
            if self.order_anchor != Some(anchor) {
                let descriptors = self.sorted.clone();
                self.publish(descriptors, eye);
                self.order_anchor = Some(anchor);
            }
            return;
        }
        self.order_anchor = Some(anchor);
        if self.revision.0 != rev.0 || self.sorted.is_empty() {
            let mut ready = [0u8; 64 * 64];
            for (k, mesh) in &t.meshes {
                ready[(k.x.rem_euclid(64) + k.y.rem_euclid(64) * 64) as usize] =
                    if mesh.generated_trees { 255 } else { 127 };
            }
            self.ready.bind(9, gl::TEXTURE_2D);
            gl::TexSubImage2D(
                gl::TEXTURE_2D,
                0,
                0,
                0,
                64,
                64,
                gl::RED,
                gl::UNSIGNED_BYTE,
                ready.as_ptr().cast(),
            );
        }
        self.revision = rev;
        let meshes = || {
            t.meshes
                .values()
                .chain(t.horizon.tiles.values())
                .filter(|m| !m.packed.is_empty())
        };
        self.active.clear();
        self.active.extend(meshes().map(|m| m.serial));
        self.locations.retain(|key, span| {
            if self.active.contains(key) {
                true
            } else {
                self.free.push(*span);
                false
            }
        });
        self.free.sort_unstable();
        self.free.dedup_by(|next, prev| {
            if prev.0 + prev.1 == next.0 {
                prev.1 += next.1;
                true
            } else {
                false
            }
        });
        if let Some(&(offset, len)) = self.free.last() {
            if offset + len == self.tail {
                self.tail = offset;
                self.free.pop();
            }
        }
        gl::BindBuffer(gl::SHADER_STORAGE_BUFFER, self.vertices.0);
        let mut descriptors = Vec::with_capacity(self.active.len());
        let mut live = 0;
        for m in meshes() {
            live += m.packed.len();
            let start = if let Some(&(offset, _)) = self.locations.get(&m.serial) {
                offset
            } else {
                let len = m.packed.len();
                let offset = if let Some(index) = self.free.iter().position(|&(_, n)| n >= len) {
                    let (pos, n) = self.free.swap_remove(index);
                    if n > len {
                        self.free.push((pos + len, n - len));
                    }
                    pos
                } else {
                    if self.tail + len > self.capacity {
                        self.capacity = (self.tail + len).max(65536).next_power_of_two();
                        let larger = Buffer::new();
                        gl::BindBuffer(gl::SHADER_STORAGE_BUFFER, larger.0);
                        gl::BufferData(
                            gl::SHADER_STORAGE_BUFFER,
                            (self.capacity * size_of::<Vertex>()) as _,
                            ptr::null(),
                            gl::DYNAMIC_DRAW,
                        );
                        if self.tail != 0 {
                            gl::BindBuffer(gl::COPY_READ_BUFFER, self.vertices.0);
                            gl::CopyBufferSubData(
                                gl::COPY_READ_BUFFER,
                                gl::SHADER_STORAGE_BUFFER,
                                0,
                                0,
                                (self.tail * size_of::<Vertex>()) as _,
                            );
                        }
                        self.vertices = larger;
                    }
                    let pos = self.tail;
                    self.tail += len;
                    pos
                };
                self.locations.insert(m.serial, (offset, len));
                // Stage writes so the driver can order the copy after in-flight draws.
                // Updating the arena directly may serialize rendering with chunk uploads.
                let bytes = std::mem::size_of_val(m.packed.as_slice()) as isize;
                gl::BindBuffer(gl::COPY_READ_BUFFER, self.staging.0);
                gl::BufferData(
                    gl::COPY_READ_BUFFER,
                    bytes,
                    m.packed.as_ptr().cast(),
                    gl::STREAM_DRAW,
                );
                gl::CopyBufferSubData(
                    gl::COPY_READ_BUFFER,
                    gl::SHADER_STORAGE_BUFFER,
                    0,
                    (offset * size_of::<Vertex>()) as isize,
                    bytes,
                );
                offset
            };
            descriptors.push(Descriptor {
                bounds: m.bounds,
                vertical: [
                    m.low,
                    m.high,
                    (m.ground / 4 * 6) as f32,
                    f32::from(m.generated_trees),
                ],
                draw: [
                    (m.packed.len() / 4 * 6) as u32,
                    1,
                    start as u32,
                    (m.outer / 4 * 6) as u32,
                ],
            });
        }
        self.quads = live / 4;
        self.count = descriptors.len() as i32;
        self.publish(descriptors, eye);
    }
    unsafe fn publish(&mut self, mut descriptors: Vec<Descriptor>, eye: Vec3) {
        descriptors.sort_by_key(|d| {
            let mid = vec2(
                d.bounds[0] + d.bounds[2] * 0.5,
                d.bounds[1] + d.bounds[2] * 0.5,
            );
            mid.distance_squared(eye.xz()) as u32
        });
        let max_vertices = descriptors
            .iter()
            .map(|d| d.draw[0] as usize / 6 * 4)
            .max()
            .unwrap_or(0);
        self.prepare_indices(max_vertices);
        if descriptors.len() > self.descriptor_capacity {
            self.descriptor_capacity = descriptors.len().next_power_of_two();
            for (buffer, element_size) in [
                (&self.descriptions, size_of::<Descriptor>()),
                (&self.commands, size_of::<[u32; 5]>()),
            ] {
                gl::BindBuffer(gl::SHADER_STORAGE_BUFFER, buffer.0);
                gl::BufferData(
                    gl::SHADER_STORAGE_BUFFER,
                    (self.descriptor_capacity * element_size) as _,
                    ptr::null(),
                    gl::DYNAMIC_DRAW,
                );
            }
            self.sorted.clear();
        }
        // Preserve the unchanged prefix and suffix, including on a camera-only resort.
        let first = descriptors
            .iter()
            .zip(&self.sorted)
            .take_while(|(a, b)| a == b)
            .count();
        let mut end = descriptors.len();
        while end > first && self.sorted.get(end - 1) == Some(&descriptors[end - 1]) {
            end -= 1;
        }
        if first < end {
            gl::BindBuffer(gl::SHADER_STORAGE_BUFFER, self.descriptions.0);
            gl::BufferSubData(
                gl::SHADER_STORAGE_BUFFER,
                (first * size_of::<Descriptor>()) as _,
                ((end - first) * size_of::<Descriptor>()) as _,
                descriptors[first..end].as_ptr().cast(),
            );
        }
        self.sorted = descriptors;
    }
    pub unsafe fn draw(
        &self,
        cull: &Program,
        shader: &Program,
        m: Mat4,
        eye: Vec3,
        pass: Pass,
        range: f32,
    ) {
        let origin = eye.floor();
        let count = if matches!(pass, Pass::Occluder) {
            self.count.min(80)
        } else {
            self.count
        };
        if self.count == 0 {
            shader.use_program();
            shader.mat(c"VP", m);
            shader.v3(c"Origin", origin);
            return;
        }
        cull.use_program();
        cull.mat(c"VP", m);
        cull.v3(c"Origin", origin);
        cull.v3(c"Eye", eye);
        cull.i(c"Count", count);
        cull.i(c"Shadow", pass as i32);
        cull.f(c"Range", range);
        self.descriptions.bind(1);
        self.commands.bind(2);
        gl::DispatchCompute((count as u32).div_ceil(64), 1, 1);
        gl::MemoryBarrier(gl::COMMAND_BARRIER_BIT | gl::BUFFER_UPDATE_BARRIER_BIT);
        shader.use_program();
        shader.mat(c"VP", m);
        shader.v3(c"Origin", origin);
        self.vertices.bind(0);
        gl::BindBuffer(gl::DRAW_INDIRECT_BUFFER, self.commands.0);
        gl::MultiDrawElementsIndirect(gl::TRIANGLES, gl::UNSIGNED_INT, ptr::null(), count, 0);
    }
}
