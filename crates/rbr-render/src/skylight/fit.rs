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
fn read_aerial(gpu: &crate::renderer::Gpu, table: &wgpu::TextureView) -> Vec<[f32; 4]> {
    let n = AERIAL_SIZE;
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("aerial readback"),
        size: u64::from(256 * n * n),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        table.texture().as_image_copy(),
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

/// Every direction's haze is a number, below the horizon too (issue 40: there it was NaN on Intel's Mesa driver, and
/// the stage black). Skips without a GPU.
#[test]
fn the_aerial_table_is_finite() {
    let Ok(gpu) = crate::renderer::request_gpu(&crate::renderer::instance(), None) else {
        eprintln!("skipped: no GPU");
        return;
    };
    let sky = SkyLight::new(&gpu.device);
    for elevation in [45.0, -20.0] {
        let uniform = sky_uniform(&Atmosphere { sun_elevation: Some(elevation), ..Atmosphere::default() }).unwrap();
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        sky.update(&gpu.queue, &mut encoder, &uniform);
        gpu.queue.submit([encoder.finish()]);
        let broken = read_aerial(&gpu, &sky.aerial).iter().flatten().filter(|c| !c.is_finite()).count();
        assert_eq!(broken, 0, "the sun at {elevation} degrees");
    }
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
                let table = read_aerial(&gpu, &sky.aerial);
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

/// The froxel volume's column along a horizontal ray, in the CPU's twin of `cs_light` and `volume_march`: its
/// in-scatter and transmittance to `to` metres in 64 log slices with the table's own air and `haze_aerial`'s light.
fn froxel_column(table: &[[f32; 4]], u: f32, sigma: f32, to: f32) -> ([f32; 3], f32) {
    let (mut light, mut through) = ([0.0; 3], 1.0f32);
    let (near, far, slices) = (0.5f32, 800.0f32, 64);
    for i in 0..slices {
        let lo = near * (far / near).powf(i as f32 / slices as f32);
        let hi = near * (far / near).powf((i + 1) as f32 / slices as f32);
        let (lo, hi) = (lo.min(to), hi.min(to));
        let centre = 0.5 * (lo + hi);
        let w = (centre.max(50.0) * 0.001 / AERIAL_REACH).clamp(0.0, 1.0).sqrt();
        let a = sample(table, [u, 0.5, w]);
        let segment = (-sigma * (hi - lo)).exp();
        for c in 0..3 {
            light[c] += through * a[c] / (1.0 - a[3]).max(1e-3) * (1.0 - segment);
        }
        through *= segment;
    }
    (light, through)
}

/// The seam at `VOLUME_FAR` (`RBR_AIR_SEAM=/tmp/seam.csv`): the clear air's colour of a black and a white surface at
/// distances about the range, the froxel column plus `fogged`'s far part, against the table's whole path.
#[test]
#[ignore = "needs a GPU; RBR_AIR_SEAM names the CSV"]
fn volume_seam_probe() {
    let Some(path) = std::env::var_os("RBR_AIR_SEAM") else { return };
    let gpu = crate::renderer::request_gpu(&crate::renderer::instance(), None).expect("a GPU");
    let sky = SkyLight::new(&gpu.device);
    let mut csv = String::from("air,sun,side,distance,table_r,table_t,now_r,now_t,col_r,col_t\n");
    for (name, section) in [("clean", "54E_crisp_clear"), ("hazy", "54E_hazy_clear")] {
        for sun in [60.0f32, 20.0] {
            let toward = Vec3::new(sun.to_radians().cos(), sun.to_radians().sin(), 0.0);
            let atmosphere =
                Atmosphere { section: Some(section.into()), sun_direction: -toward, ..Atmosphere::default() };
            let uniform = sky_uniform(&atmosphere).unwrap();
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            sky.update(&gpu.queue, &mut encoder, &uniform);
            gpu.queue.submit([encoder.finish()]);
            let table = read_aerial(&gpu, &sky.aerial);
            let [e, h] = air_extinction(&atmosphere);
            let altitude = e[3];
            let sigma = (0..3).map(|k| e[k] * (-altitude / h[k]).exp()).sum::<f32>() * 1e-3;
            let read = |u: f32, d: f32| sample(&table, [u, 0.5, (d * 0.001 / AERIAL_REACH).clamp(0.0, 1.0).sqrt()]);
            for (side, u) in [("sun", 0.0), ("anti", 1.0)] {
                for d in [100.0, 400.0, 790.0, 800.0, 810.0, 1000.0, 3000.0, 10000.0] {
                    let whole = read(u, d);
                    // The new path: the column to the range, then `fogged`'s far part over it.
                    let (column, through) = froxel_column(&table, u, sigma, d.min(800.0));
                    let near = read(u, d.min(800.0));
                    let far_through = whole[3] / near[3].max(1e-3);
                    let far_light = (whole[0] - near[0]) / near[3].max(1e-3);
                    let now_t = through * far_through;
                    let now_r = column[0] + through * far_light;
                    writeln!(
                        csv,
                        "{name},{sun},{side},{d},{},{},{now_r},{now_t},{},{through}",
                        whole[0], whole[3], column[0]
                    )
                    .unwrap();
                }
            }
        }
    }
    std::fs::write(path, csv).unwrap();
}

/// The shown sky view (`SKY_VIEW_SIZE`, Rgba16Float) read back.
fn read_shown(gpu: &crate::renderer::Gpu, sky: &SkyLight) -> Vec<[f32; 4]> {
    let (w, h) = SKY_VIEW_SIZE;
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shown readback"),
        size: u64::from(w * 8 * h),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        sky.sky_view.texture().as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 8), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buffer.slice(..).get_mapped_range().unwrap();
    data.chunks_exact(8).map(|t| std::array::from_fn(|i| half(u16::from_le_bytes([t[2 * i], t[2 * i + 1]])))).collect()
}

/// The fog's sun lobe against the horizon's sky (`RBR_FOG_LOBE=/tmp/lobe.txt`): along a ray `elevation` radians up
/// toward and away from the sun, the sky's horizon light, the sun's, and the lobe's in-scatter source by the old
/// display-fitted forms and the normalised Henyey-Greenstein form. Prints luminance and colour.
#[test]
#[ignore = "needs a GPU; RBR_FOG_LOBE names the output"]
fn fog_lobe_probe() {
    let Some(path) = std::env::var_os("RBR_FOG_LOBE") else { return };
    let gpu = crate::renderer::request_gpu(&crate::renderer::instance(), None).expect("a GPU");
    let sky = SkyLight::new(&gpu.device);
    let sun = 23.2f32;
    let toward = Vec3::new(sun.to_radians().cos(), sun.to_radians().sin(), 0.0);
    let atmosphere = Atmosphere {
        sun_direction: -toward,
        sun_elevation: Some(sun),
        fog: Some(crate::atmosphere::Fog::Light),
        clouds: Some(Clouds::Broken),
        ..Atmosphere::of_words("417M_lightfog_lightcloud")
    };
    let uniform = sky_uniform(&atmosphere).unwrap();
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    sky.update(&gpu.queue, &mut encoder, &uniform);
    gpu.queue.submit([encoder.finish()]);
    let day = sky.day(&gpu.device).unwrap();
    let shown = read_shown(&gpu, &sky);
    let (w, h) = SKY_VIEW_SIZE;
    let read = |u: f32, v: f32| -> Vec3 {
        let x = (u * w as f32 - 0.5).clamp(0.0, w as f32 - 1.0);
        let y = (v * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0);
        let (ix, iy) = ((x.floor() as usize).min(w as usize - 2), (y.floor() as usize).min(h as usize - 2));
        let (fx, fy) = (x - ix as f32, y - iy as f32);
        let at = |dx: usize, dy: usize| {
            let t = shown[(iy + dy) * w as usize + ix + dx];
            Vec3::new(t[0], t[1], t[2])
        };
        at(0, 0) * (1.0 - fx) * (1.0 - fy)
            + at(1, 0) * fx * (1.0 - fy)
            + at(0, 1) * (1.0 - fx) * fy
            + at(1, 1) * fx * fy
    };
    let luma = |c: Vec3| c.dot(LUMA);
    let hg = |mu: f32, g: f32| {
        let b = 1.0 + g * g - 2.0 * g * mu;
        (1.0 - g * g) / (b * b.sqrt())
    };
    let sun_light = Vec3::new(day.sun[0], day.sun[1], day.sun[2]);
    let mut out = format!("day_sun {sun_light:?} luma {:.4}\n", luma(sun_light));
    for elevation in [0.02f32, 0.05, 0.1, 0.2] {
        for (side, az) in [("sun", 0.0f32), ("anti", std::f32::consts::PI)] {
            let level = Vec3::new(az.cos() * elevation.cos(), elevation.sin(), az.sin() * elevation.cos());
            let mu = level.dot(toward);
            let v = 0.5 + 0.5 * (elevation / std::f32::consts::FRAC_PI_2).sqrt();
            let horizon = read(az / std::f32::consts::PI, v);
            // The volume's and `height_fog_light`'s: the sky's light times the display gain of 1 plus the lobe.
            let lobe = 0.03 * hg(mu, 0.6).min(4.0);
            let old_volume = horizon * (1.0 + lobe).powf(2.2);
            // `haze_colour`'s (beyond the range, display space).
            let up = 1.0;
            let n = sun_light / sun_light.max_element();
            let add = 0.25 * (hg(mu, 0.7) / 12.0).min(2.0) * up;
            let old_far = (horizon.powf(1.0 / 2.2) + n * add).powf(2.2);
            // The normalised phase times the sun's light: day_sun is E / pi, the source E * p.
            let new = horizon + sun_light * hg(mu, 0.7) / 4.0;
            out += &format!(
                "elev {elevation} {side:>4} mu {mu:+.3}: sky {:.4} ({:?}) | old volume {:.4} x{:.2} | old far {:.4} x{:.2} | new {:.4} x{:.2} (lobe alone {:.4}); new/old volume {:.2}, new/old far {:.2}\n",
                luma(horizon), horizon, luma(old_volume), luma(old_volume) / luma(horizon),
                luma(old_far), luma(old_far) / luma(horizon), luma(new), luma(new) / luma(horizon),
                luma(sun_light * hg(mu, 0.7) / 4.0), luma(new) / luma(old_volume), luma(new) / luma(old_far),
            );
        }
    }
    std::fs::write(path, out).unwrap();
}

/// Integrate the overcast sky independently of the shader's harmonic projection. Its radiance
/// above the horizon is 3/7 (1 + 2 sin(elevation)) times the white ground's, below it the albedo
/// times the same. The mean sine over the upper hemisphere is 1/2.
#[test]
#[ignore = "needs a GPU"]
fn diffuse_fog_sees_the_overcast_sky_and_ground() {
    let gpu = crate::renderer::request_gpu(&crate::renderer::instance(), None).expect("a GPU");
    let sky = SkyLight::new(&gpu.device);
    for share in [0.5, 1.0] {
        let atmosphere =
            Atmosphere { clouds: Some(Clouds::Heavy), ambient_share: Some(share), ..Atmosphere::default() };
        let uniform = sky_uniform(&atmosphere).unwrap();
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        sky.update(&gpu.queue, &mut encoder, &uniform);
        gpu.queue.submit([encoder.finish()]);
        let day = sky.day(&gpu.device).unwrap();
        let expected = 3.0 / 7.0 + uniform.ground[0] * 0.5;
        let ratio = luma(day.mean_radiance) * share / luma(day.sky);
        // Nine harmonics approximate the upward cosine integral at the horizon.
        assert!((ratio - expected).abs() < 0.01, "{ratio} vs {expected}");
    }
}

/// A low sun ahead of the car on Bois de Bie. The two tables partition the light only.
/// In overcast weather the entire path is diffuse, even in the open.
#[test]
#[ignore = "needs a GPU"]
fn aerial_shade_keeps_indirect_light_and_extinction() {
    let gpu = crate::renderer::request_gpu(&crate::renderer::instance(), None).expect("a GPU");
    let sky = SkyLight::new(&gpu.device);
    let angle = 12.1f32.to_radians();
    for clouds in [Clouds::Clear, Clouds::Heavy] {
        let atmosphere = Atmosphere {
            sun_direction: -Vec3::new(angle.cos(), angle.sin(), 0.0),
            clouds: Some(clouds),
            ..Atmosphere::of_words("519M_crisp_clear")
        };
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        sky.update(&gpu.queue, &mut encoder, &sky_uniform(&atmosphere).unwrap());
        gpu.queue.submit([encoder.finish()]);
        let full = read_aerial(&gpu, &sky.aerial);
        let shade = read_aerial(&gpu, &sky.aerial_shade);
        for (lit, dark) in full.iter().zip(&shade) {
            assert_eq!(lit[3], dark[3]);
            assert!((0..3).all(|c| dark[c] >= 0.0 && dark[c] <= lit[c] + 1e-5), "{lit:?} {dark:?}");
        }
        if clouds == Clouds::Heavy {
            assert_eq!(full, shade);
        } else {
            let at = [0.0, 0.5, (0.05 / AERIAL_REACH).sqrt()];
            let indirect = luma(sample(&shade, at));
            let total = luma(sample(&full, at));
            assert!(indirect > 0.0 && indirect < total, "{indirect} of {total}");
        }
    }
}
