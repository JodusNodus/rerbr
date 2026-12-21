//! Seamless ten-metre material tiles. Sample the same field at several
//! scales so the ground retains variation as the fine grain mips out.
fn noise(x: u32, y: u32, period: u32) -> f32 {
    let at = |i: u32, j: u32| {
        let mut h = (i % period).wrapping_mul(0x9e3779b9) ^ (j % period).wrapping_mul(0x85ebca6b);
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
        h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
        (h >> 16) as f32 / 32768. - 1.
    };
    let cell = 512 / period;
    let (i, j) = (x / cell, y / cell);
    let mix = |a, b, t| a + (b - a) * ((t % cell) as f32 / cell as f32);
    mix(mix(at(i, j), at(i + 1, j), x), mix(at(i, j + 1), at(i + 1, j + 1), x), y)
}

pub fn tile(id: i32, rgb: [i32; 3]) -> (u32, Vec<u8>) {
    let size = if id == 0 { 128 } else { 512 };
    let mut pixels = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let n = |period| noise(x, y, period);
            let variation = match id {
                17 => 9. * n(8) + 10. * n(64) + 21. * n(256) + 24. * n(512),
                97 => 13. * n(4) + 14. * n(16) + 9. * n(128) + 26. * n(512),
                37 => 4. * n(8) + 6. * n(64) + 15. * n(512),
                _ => 7. * n(512),
            };
            pixels.extend(rgb.map(|v| (v as f32 + variation) as u8));
            pixels.push(255);
        }
    }
    (size, pixels)
}
