use super::World;
use macroquad::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub cell: IVec3,
    pub normal: IVec3,
}

/// Visit voxel boundaries in distance order. A zero ray component never crosses that axis.
pub fn cast(world: &World, eye: Vec3, direction: Vec3, reach: f32) -> Option<Hit> {
    let direction = direction.try_normalize()?;
    let mut cell = eye.floor().as_ivec3();
    let mut time = Vec3::splat(f32::INFINITY);
    let mut delta = time;
    let mut step = IVec3::ZERO;
    for axis in 0..3 {
        let d = direction[axis];
        if d != 0.0 {
            step[axis] = if d > 0.0 { 1 } else { -1 };
            let edge = cell[axis] + i32::from(d > 0.0);
            time[axis] = (edge as f32 - eye[axis]) / d;
            delta[axis] = d.abs().recip();
        }
    }
    loop {
        let axis = if time.x <= time.y && time.x <= time.z {
            0
        } else if time.y <= time.z {
            1
        } else {
            2
        };
        if time[axis] > reach {
            return None;
        }
        cell[axis] += step[axis];
        if world.get(cell).solid() || world.get(cell) == crate::blocks::Block::TallGrass {
            let mut normal = IVec3::ZERO;
            normal[axis] = -step[axis];
            if let Some((lo, hi)) = world.detail_bounds(cell, world.get(cell)) {
                let mut enter = 0.;
                let mut exit = reach;
                for i in 0..3 {
                    if direction[i].abs() < 1e-7 {
                        if eye[i] < lo[i] || eye[i] > hi[i] {
                            exit = -1.;
                        }
                    } else {
                        let a = (lo[i] - eye[i]) / direction[i];
                        let b = (hi[i] - eye[i]) / direction[i];
                        if a.min(b) > enter {
                            enter = a.min(b);
                            normal = IVec3::ZERO;
                            normal[i] = -step[i];
                        }
                        exit = exit.min(a.max(b));
                    }
                }
                if enter <= exit {
                    return Some(Hit { cell, normal });
                }
            } else {
                return Some(Hit { cell, normal });
            }
        }
        time[axis] += delta[axis];
    }
}
