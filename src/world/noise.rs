pub fn hash(seed: u32, x: i32, z: i32) -> u32 {
    let mut n = seed ^ (x as u32).wrapping_mul(0x9e3779b1) ^ (z as u32).wrapping_mul(0x85ebca77);
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n.wrapping_mul(0x846ca68b) ^ (n >> 16)
}

pub(super) fn noise(seed: u32, x: f32, z: f32) -> f32 {
    let (ix, iz) = (x.floor() as i32, z.floor() as i32);
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (smooth(x - x.floor()), smooth(z - z.floor()));
    let h = |a, b| hash(seed, a, b) as f32 / u32::MAX as f32;
    let a = h(ix, iz) * (1.0 - u) + h(ix + 1, iz) * u;
    let b = h(ix, iz + 1) * (1.0 - u) + h(ix + 1, iz + 1) * u;
    a * (1.0 - v) + b * v
}
