//! Low-poly field clothing with an articulated walking pose. Both passes use the same geometry.
use super::Player;
use macroquad::prelude::*;

pub struct Avatar {
    pub items: Mesh,
    pub selection: Mesh,
    pub feet: Vec3,
    pub head: Mesh,
    pub body: Mesh,
    pub legs: Mesh,
    pub show_head: bool,
}

struct Builder {
    mesh: Mesh,
    rotation: Quat,
    feet: Vec3,
    scale: f32,
}
impl Builder {
    fn new(p: &Player) -> Self {
        Self {
            mesh: Mesh {
                vertices: vec![],
                indices: vec![],
                texture: None,
            },
            rotation: Quat::from_rotation_y(-p.yaw),
            feet: p.feet,
            scale: if p.crouched { 0.75 } else { 1. },
        }
    }
    fn quad(&mut self, points: [Vec3; 4], colour: u32) {
        let n = self.rotation
            * (points[1] - points[0])
                .cross(points[2] - points[0])
                .normalize_or_zero();
        let light = 0.77 + 0.23 * n.dot(vec3(-0.44, 0.78, -0.46)).max(0.);
        let color = Color::new(
            ((colour >> 16) & 255) as f32 / 255. * light,
            ((colour >> 8) & 255) as f32 / 255. * light,
            (colour & 255) as f32 / 255. * light,
            1.,
        );
        let i = self.mesh.vertices.len() as u16;
        for p in points {
            self.mesh.vertices.push(Vertex::new2(
                self.feet + self.rotation * (p * vec3(1., self.scale, 1.)),
                Vec2::ZERO,
                color,
            ));
        }
        self.mesh.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    fn segment(&mut self, from: Vec3, to: Vec3, width: Vec2, end: Vec2, color: u32) {
        let axis = (to - from).normalize();
        let side = axis.cross(Vec3::Z).normalize_or_zero();
        let front = side.cross(axis);
        let ring = |a: f32, r: Vec2| side * (a.cos() * r.x) + front * (a.sin() * r.y);
        for i in 0..8 {
            let a = (i as f32 + 0.5) * std::f32::consts::FRAC_PI_4;
            let b = a + std::f32::consts::FRAC_PI_4;
            let p = from + ring(a, width);
            let q = from + ring(b, width);
            let r = to + ring(b, end);
            let s = to + ring(a, end);
            self.quad([p, s, r, q], color);
            self.quad([to, r, s, to], color);
            self.quad([from, p, q, from], color);
        }
    }
    fn upright(&mut self, at: Vec3, h: f32, width: Vec2, end: Vec2, color: u32) {
        self.segment(at, at + Vec3::Y * h, width, end, color);
    }
}

impl Avatar {
    pub fn new(p: &Player, stride: f32, pace: f32, show_head: bool) -> Self {
        let mut b = Builder::new(p);
        let swing = stride.sin() * pace;
        let lift = (stride * 2.).cos() * 0.021 * pace;
        for side in [-1., 1.] {
            let hip = vec3(side * 0.112, 0.86 + lift, 0.0);
            let knee = vec3(
                side * 0.119,
                0.49 + 0.065 * (stride.cos() * side).max(0.) * pace,
                -0.20 * swing * side - 0.035,
            );
            let foot = vec3(
                side * 0.122,
                0.13 + 0.13 * (side * stride.cos()).max(0.) * pace,
                -swing * side * 0.23,
            );
            b.segment(knee, hip, vec2(0.10, 0.112), vec2(0.13, 0.137), 0x434c4b);
            b.segment(foot, knee, vec2(0.078, 0.08), vec2(0.10, 0.115), 0x3b4848);
            b.upright(
                foot + vec3(0., -0.119, -0.047),
                0.13,
                vec2(0.099, 0.159),
                vec2(0.09, 0.134),
                0x4f3c31,
            );
        }
        let legs = std::mem::replace(&mut b.mesh, Builder::new(p).mesh);
        b.feet += Vec3::Y * lift;
        b.upright(
            vec3(0., 0.81, 0.),
            0.50,
            vec2(0.213, 0.141),
            vec2(0.254, 0.15),
            0x426454,
        );
        b.upright(
            vec3(0., 0.83, 0.),
            0.055,
            vec2(0.222, 0.15),
            vec2(0.22, 0.15),
            0x4b3e33,
        );
        b.upright(
            vec3(0., 0.91, 0.156),
            0.37,
            vec2(0.166, 0.105),
            vec2(0.176, 0.108),
            0x976740,
        );
        b.upright(
            vec3(0., 1.225, 0.157),
            0.082,
            vec2(0.183, 0.12),
            vec2(0.154, 0.10),
            0xb18553,
        );
        for side in [-1., 1.] {
            let shoulder = vec3(side * 0.237, 1.29, 0.);
            let elbow = vec3(side * 0.276, 1.03, swing * side * 0.09);
            let hand = vec3(side * 0.276, 0.84, -0.060 + swing * side * 0.18);
            b.segment(
                elbow,
                shoulder,
                vec2(0.078, 0.088),
                vec2(0.11, 0.107),
                0x4e705b,
            );
            b.segment(
                hand,
                elbow,
                vec2(0.066, 0.069),
                vec2(0.086, 0.088),
                0x527561,
            );
            b.upright(
                hand - Vec3::Y * 0.077,
                0.09,
                vec2(0.062, 0.065),
                vec2(0.061, 0.059),
                0xb48161,
            );
            b.segment(
                vec3(side * 0.135, 0.98, -0.115),
                vec3(side * 0.14, 1.32, -0.087),
                vec2(0.032, 0.031),
                vec2(0.038, 0.045),
                0x64533c,
            );
        }
        let mut h = Builder::new(p);
        h.feet += Vec3::Y * lift;
        h.upright(
            vec3(0., 1.30, 0.),
            0.12,
            vec2(0.09, 0.09),
            vec2(0.09, 0.09),
            0xb78365,
        );
        h.upright(
            vec3(0., 1.40, -0.008),
            0.245,
            vec2(0.116, 0.109),
            vec2(0.152, 0.134),
            0xc99b78,
        );
        h.upright(
            vec3(0., 1.47, -0.125),
            0.06,
            vec2(0.034, 0.038),
            vec2(0.026, 0.034),
            0xbd8969,
        );
        for x in [-0.060, 0.060] {
            h.upright(
                vec3(x, 1.548, -0.122),
                0.017,
                vec2(0.018, 0.011),
                vec2(0.018, 0.011),
                0x39332d,
            );
        }
        h.upright(
            vec3(0., 1.588, 0.),
            0.066,
            vec2(0.157, 0.148),
            vec2(0.157, 0.148),
            0x995937,
        );
        h.upright(
            vec3(0., 1.65, 0.),
            0.109,
            vec2(0.151, 0.143),
            vec2(0.098, 0.089),
            0xb97245,
        );
        Self {
            selection: Builder::new(p).mesh,
            feet: p.feet,
            items: Builder::new(p).mesh,
            legs,
            body: b.mesh,
            head: h.mesh,
            show_head,
        }
    }
}

impl Avatar {
    pub fn interact(&mut self, player: &Player, swing: f32) {
        if swing <= 0. {
            return;
        }
        let arm = player.direction().cross(Vec3::Y).normalize_or_zero();
        let shoulder = player.eye() - Vec3::Y * 0.29;
        for v in &mut self.body.vertices {
            let offset = v.position - shoulder;
            if offset.dot(arm) > 0.17 && offset.y < -0.05 && offset.y > -0.63 {
                let phase = (swing * std::f32::consts::PI).sin();
                v.position += player.direction() * phase * (-offset.y) * 0.75;
                v.position.y += phase * (-offset.y) * 0.4;
            }
        }
    }
    pub fn world_items(
        &mut self,
        drops: &[crate::game::inventory::DropItem],
        atlas: &Texture2D,
        eye: Vec3,
        grass: Option<IVec3>,
    ) {
        self.items.texture = Some(atlas.clone());
        for d in drops {
            let p = Vec3::from_array(d.pos);
            if p.distance_squared(eye) < 64. * 64. {
                Self::box_mesh(&mut self.items, p, Vec3::splat(0.14), d.stack.block, WHITE);
            }
        }
        if let Some(p) = grass {
            for along in 0..3 {
                for a in [0., 1.] {
                    for b in [0., 1.] {
                        let mut c = Vec3::ZERO;
                        c[along] = 0.5;
                        c[(along + 1) % 3] = a;
                        c[(along + 2) % 3] = b;
                        let mut rad = Vec3::splat(0.009);
                        rad[along] = 0.5;
                        Self::box_mesh(
                            &mut self.selection,
                            p.as_vec3() + c,
                            rad,
                            crate::blocks::Block::Chalk,
                            WHITE,
                        );
                    }
                }
            }
        }
    }
    fn box_mesh(mesh: &mut Mesh, p: Vec3, r: Vec3, block: crate::blocks::Block, tint: Color) {
        if mesh.vertices.len() > 65000 {
            return;
        }
        for axis in 0..3 {
            for sign in [-1., 1.] {
                let mut n = Vec3::ZERO;
                n[axis] = sign;
                let mut a = Vec3::ZERO;
                a[(axis + 1) % 3] = 1.;
                let b = n.cross(a);
                let idx = mesh.vertices.len() as u16;
                for (corner, uv) in [n - a - b, n + a - b, n + a + b, n - a + b]
                    .into_iter()
                    .zip(crate::textures::uv(block.tile(n.y as i32)))
                {
                    mesh.vertices.push(Vertex::new2(p + corner * r, uv, tint));
                }
                mesh.indices
                    .extend([idx, idx + 1, idx + 2, idx, idx + 2, idx + 3]);
            }
        }
    }
}
