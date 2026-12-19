//! The airs' reach fit's probe (ours; `scripts/air-fit.py` reads what it writes): the aerial table of each air at the
//! reach scales the fit tries, along a horizontal ray toward and away from the sun, read back from the GPU.
//!
//! `RBR_AIR_FIT=/tmp/air-fit.csv cargo test -p rbr-render --release air_fit -- --ignored`

use super::*;
use crate::atmosphere::{Clouds, Rain};
use std::fmt::Write;

/// The distances the fit reads, metres.
const DISTANCES: [f32; 7] = [30.0, 100.0, 300.0, 1000.0, 3000.0, 6000.0, 10000.0];
/// The reach scales: `reach / s` is the new reach (the haze's extinction times `s`).
const SCALES: [f32; 19] =
    [0.2, 0.25, 0.3, 0.35, 0.4, 0.45, 0.5, 0.55, 0.6, 0.65, 0.7, 0.75, 0.8, 0.85, 0.9, 1.0, 1.1, 1.25, 1.5];
/// The sun's elevations, degrees: from a high day to a golden hour's.
const SUNS: [f32; 5] = [60.0, 35.0, 20.0, 10.0, 5.0];

fn half(bits: u16) -> f32 {
    let (sign, exponent, mantissa) = (bits >> 15, (bits >> 10) & 31, f32::from(bits & 1023));
    let value = match exponent {
        0 => mantissa * 2f32.powi(-24),
        31 => f32::INFINITY,
        e => (1.0 + mantissa / 1024.0) * 2f32.powi(i32::from(e) - 15),
    };
    if sign == 1 {
        -value
    } else {
        value
    }
}

/// The aerial table (`AERIAL_SIZE` cubed, Rgba16Float) read back.
fn read_aerial(gpu: &crate::renderer::Gpu, sky: &SkyLight) -> Vec<[f32; 4]> {
    let n = AERIAL_SIZE;
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("aerial readback"),
        size: u64::from(256 * n * n),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        sky.aerial.texture().as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(256), rows_per_image: Some(n) },
        },
        wgpu::Extent3d { width: n, height: n, depth_or_array_layers: n },
    );
    gpu.queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buffer.slice(..).get_mapped_range().unwrap();
    data.chunks_exact(8).map(|t| std::array::from_fn(|i| half(u16::from_le_bytes([t[2 * i], t[2 * i + 1]])))).collect()
}

/// The table at `(u, v, w)` in `0..1`, trilinear with clamped edges, as the shader's sampler reads it.
fn sample(table: &[[f32; 4]], [u, v, w]: [f32; 3]) -> [f32; 4] {
    let n = AERIAL_SIZE as usize;
    let at = |c: f32| {
        let x = (c * n as f32 - 0.5).clamp(0.0, n as f32 - 1.0);
        let i = (x.floor() as usize).min(n - 2);
        (i, x - i as f32)
    };
    let [(iu, fu), (iv, fv), (iw, fw)] = [u, v, w].map(at);
    let mut out = [0.0; 4];
    for (dz, wz) in [(0, 1.0 - fw), (1, fw)] {
        for (dy, wy) in [(0, 1.0 - fv), (1, fv)] {
            for (dx, wx) in [(0, 1.0 - fu), (1, fu)] {
                let t = table[((iw + dz) * n + iv + dy) * n + iu + dx];
                for c in 0..4 {
                    out[c] += t[c] * wx * wy * wz;
                }
            }
        }
    }
    out
}

#[test]
#[ignore = "needs a GPU; RBR_AIR_FIT names the CSV"]
fn air_fit_probe() {
    let Some(path) = std::env::var_os("RBR_AIR_FIT") else { return };
    let gpu = crate::renderer::request_gpu(&crate::renderer::instance(), None).expect("a GPU");
    let sky = SkyLight::new(&gpu.device);
    let clear = |climate| Atmosphere { section: Some("54E_crisp_clear".into()), climate, ..Atmosphere::default() };
    let airs: [(&str, Atmosphere); 7] = [
        ("clean", clear(Climate::Clean)),
        ("maritime", clear(Climate::Maritime)),
        ("continental", clear(Climate::Continental)),
        ("arid", clear(Climate::Arid)),
        ("hazy", Atmosphere { section: Some("54E_hazy_clear".into()), ..clear(Climate::Clean) }),
        ("grey", Atmosphere { clouds: Some(Clouds::Heavy), ..clear(Climate::Clean) }),
        ("wet", Atmosphere { rain: Some(Rain::Light), ..clear(Climate::Clean) }),
    ];
    let mut csv = String::from("air,sun,scale,side,distance,r,g,b,t\n");
    for (name, air) in airs.iter() {
        for sun in SUNS {
            let toward = Vec3::new(sun.to_radians().cos(), sun.to_radians().sin(), 0.0);
            let atmosphere = Atmosphere { sun_direction: -toward, ..air.clone() };
            for scale in SCALES {
                let mut uniform = sky_uniform(&atmosphere).unwrap();
                for h in &mut uniform.haze[..3] {
                    *h *= scale;
                }
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                sky.update(&gpu.queue, &mut encoder, &uniform);
                gpu.queue.submit([encoder.finish()]);
                let table = read_aerial(&gpu, &sky);
                for (side, u) in [("sun", 0.0), ("anti", 1.0)] {
                    for d in DISTANCES {
                        let w = (d * 0.001 / AERIAL_REACH).clamp(0.0, 1.0).sqrt();
                        let [r, g, b, t] = sample(&table, [u, 0.5, w]);
                        writeln!(csv, "{name},{sun},{scale},{side},{d},{r},{g},{b},{t}").unwrap();
                    }
                }
            }
        }
    }
    std::fs::write(path, csv).unwrap();
}
