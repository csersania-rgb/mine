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
#[repr(C)]
struct Descriptor {
    bounds: [f32; 4],
    vertical: [f32; 4],
    draw: [u32; 4],
}
pub struct Batch {
    pub vertices: Buffer,
    descriptions: Buffer,
    commands: Buffer,
    locations: HashMap<u64, (usize, usize)>,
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
            descriptions: Buffer::new(),
            commands: Buffer::new(),
            locations: HashMap::new(),
            free: Vec::new(),
            capacity: 0,
            tail: 0,
            revision: (0, 0),
            count: 0,
            quads: 0,
        }
    }
    pub unsafe fn sync(&mut self, t: &Terrain) {
        let rev = (t.revision, t.horizon.revision);
        if self.revision == rev {
            return;
        }
        self.revision = rev;
        let meshes = || {
            t.meshes
                .values()
                .chain(t.horizon.tiles.values())
                .filter(|m| !m.packed.is_empty())
        };
        let live = meshes().map(|m| m.packed.len()).sum::<usize>();
        let active: HashSet<_> = meshes().map(|m| m.serial).collect();
        self.locations.retain(|key, span| {
            if active.contains(key) {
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
        let mut descriptors = Vec::new();
        for m in meshes() {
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
                gl::BufferSubData(
                    gl::SHADER_STORAGE_BUFFER,
                    (offset * size_of::<Vertex>()) as _,
                    std::mem::size_of_val(m.packed.as_slice()) as _,
                    m.packed.as_ptr().cast(),
                );
                offset
            };
            descriptors.push(Descriptor {
                bounds: m.bounds,
                vertical: [m.low, m.high, 0., 0.],
                draw: [
                    (m.packed.len() / 4 * 6) as u32,
                    1,
                    (start / 4 * 6) as u32,
                    0,
                ],
            });
        }
        self.quads = live / 4;
        self.count = descriptors.len() as i32;
        self.descriptions.data(&descriptors);
        self.commands.data(&vec![[0u32; 4]; self.count as usize]);
    }
    pub unsafe fn draw(
        &self,
        cull: &Program,
        shader: &Program,
        m: Mat4,
        eye: Vec3,
        shadow: bool,
        range: f32,
    ) {
        let origin = eye.floor();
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
        cull.i(c"Count", self.count);
        cull.i(c"Shadow", shadow as i32);
        cull.f(c"Range", range);
        self.descriptions.bind(1);
        self.commands.bind(2);
        gl::DispatchCompute((self.count as u32).div_ceil(64), 1, 1);
        gl::MemoryBarrier(gl::COMMAND_BARRIER_BIT | gl::BUFFER_UPDATE_BARRIER_BIT);
        shader.use_program();
        shader.mat(c"VP", m);
        shader.v3(c"Origin", origin);
        self.vertices.bind(0);
        gl::BindBuffer(gl::DRAW_INDIRECT_BUFFER, self.commands.0);
        gl::MultiDrawArraysIndirect(gl::TRIANGLES, ptr::null(), self.count, 0);
    }
}
