//! Vertices are six 32-bit words shared by solid terrain, clipmaps and the avatar.
use macroquad::prelude::*;
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU64, Ordering},
};
pub fn serial() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex(pub [u32; 6]);
impl Vertex {
    pub fn new(p: Vec3, tile: u8, face: u8, uv: Vec2, tint: [u8; 4]) -> Self {
        let y = ((p.y + 640.) * 16.).round().clamp(0., 65535.) as u32;
        let uv = (uv.max(Vec2::ZERO) * 16.).round().as_uvec2();
        Self([
            (p.x * 128.).round() as i32 as u32,
            (p.z * 128.).round() as i32 as u32,
            y | ((tile as u32) << 16) | ((face as u32) << 24),
            uv.x | (uv.y << 16),
            u32::from_le_bytes(tint),
            0,
        ])
    }
}
#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
struct Plane {
    axis: u8,
    tile: u8,
    shade: u32,
    depth: i32,
}
pub fn terrain(meshes: &[Mesh]) -> Vec<Vertex> {
    let mut output = Vec::new();
    let mut planes: BTreeMap<Plane, BTreeMap<(i32, i32), Vec3>> = BTreeMap::new();
    for q in meshes
        .iter()
        .flat_map(|mesh| mesh.vertices.as_chunks::<4>().0)
    {
        let axis = q[0].normal.x as u8;
        let atlas = (q[0].uv * 8.).floor();
        let tile = (atlas.y * 8. + atlas.x) as u8;
        let flags = q[0].normal.y as u8;
        let edges = q[0].normal.z.to_bits();
        if edges == 0
            && axis != 0
            && !matches!(tile, 9 | 12)
            && q.iter().all(|v| v.color == q[0].color)
        {
            let u = (q[1].position - q[0].position).round();
            let v = (q[3].position - q[0].position).round();
            let p = q[0].position;
            let plane = Plane {
                axis: axis | flags,
                tile,
                shade: u32::from_le_bytes(q[0].color),
                depth: (p.dot(u.cross(v)) * 16.).round() as i32,
            };
            planes
                .entry(plane)
                .or_default()
                .insert((p.dot(v).round() as i32, p.dot(u).round() as i32), p);
        } else {
            let verts = [0, 1, 2, 3].map(|i| {
                let mut v = Vertex::new(
                    q[i].position,
                    tile,
                    axis | flags,
                    q[i].uv * 8. - atlas,
                    q[i].color,
                );
                v.0[5] = q[i].normal.z.to_bits();
                v
            });
            output.extend(verts);
            if axis == 0 || (axis == 1 && matches!(tile, 9 | 12)) {
                output.extend([verts[3], verts[2], verts[1], verts[0]]);
            }
        }
    }
    for (key, mut cells) in planes {
        let (u, v) = match key.axis & 15 {
            1 => (Vec3::X, Vec3::Z),
            2 => (Vec3::X, -Vec3::Z),
            3 => (Vec3::X, -Vec3::Y),
            4 => (-Vec3::X, -Vec3::Y),
            5 => (-Vec3::Z, -Vec3::Y),
            _ => (Vec3::Z, -Vec3::Y),
        };
        while let Some(((row, col), p)) = cells.pop_first() {
            let mut w = 1;
            while cells.remove(&(row, col + w)).is_some() {
                w += 1;
            }
            let mut h = 1;
            while (0..w).all(|x| cells.contains_key(&(row + h, col + x))) {
                for x in 0..w {
                    cells.remove(&(row + h, col + x));
                }
                h += 1;
            }
            for uv in [
                Vec2::ZERO,
                vec2(w as f32, 0.),
                vec2(w as f32, h as f32),
                vec2(0., h as f32),
            ] {
                output.push(Vertex::new(
                    p + u * uv.x + v * uv.y,
                    key.tile,
                    key.axis,
                    uv,
                    key.shade.to_le_bytes(),
                ));
            }
        }
    }
    output
}
pub fn model(mesh: &Mesh, output: &mut Vec<Vertex>, origin_y: f32) {
    for q in mesh.vertices.as_chunks::<4>().0 {
        for i in [0, 3, 2, 1] {
            let mut v = Vertex::new(q[i].position, 255, 8, Vec2::ZERO, q[i].color);
            let y = ((q[i].position.y - origin_y) * 1024. + 32768.)
                .round()
                .clamp(0., 65535.) as u32;
            v.0[2] = (v.0[2] & 0xffff0000) | y;
            output.push(v);
        }
    }
}
