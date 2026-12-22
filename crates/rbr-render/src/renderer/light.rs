//! The light the last frame showed the eye, in physical units, for measuring it against the world's (ours, `viewer
//! --light`): the scene before the exposure and the tone curve (the fogged scene the composite reads) in cd/m2, the
//! luminance the eye was adapted to, the day's sun and sky in lux and the sun's elevation.

use super::{ReadbackError, Renderer};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

/// The ISO 100 light meter's calibration constant (`CALIBRATION` in `post.wgsl`).
const CALIBRATION: f32 = 12.5;

pub struct Light {
    pub size: (u32, u32),
    /// Linear Rec.709 light, cd/m2, rows top to bottom.
    pub rgb: Vec<[f32; 3]>,
    /// The luminance the eye was adapted to, cd/m2 (`Exposure::adapting` in `post.wgsl`).
    pub adapting: f32,
    /// The exposure the composite applied to the pre-exposed light.
    pub exposure: f32,
    /// Renderer units per cd/m2.
    pub pre_exposure: f32,
    /// The sun's light square on and the sky's on open level ground, lux (none at night or before the sky's tables).
    pub day: Option<[f32; 2]>,
    /// The sun's elevation, degrees (below the horizon negative).
    pub sun_elevation: f32,
}

impl Renderer {
    /// Reads back the light of the last frame drawn (waiting for the GPU).
    pub fn light(&self) -> Result<Light, ReadbackError> {
        let (scene, exposure, pre_exposure) = self.post.shown_light();
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("exposure readback"),
            size: 8,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(exposure, 0, &readback, 0, 8);
        let texels = self.read_back(encoder, scene)?;
        readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(ReadbackError::Poll)?;
        let [exposure, adapting]: [f32; 2] =
            bytemuck::pod_read_unaligned(&readback.slice(..).get_mapped_range().expect("mapped above"));
        let rgb = texels
            .chunks_exact(8)
            .map(|t| {
                std::array::from_fn(|c| half::f16::from_le_bytes([t[2 * c], t[2 * c + 1]]).to_f32() / pre_exposure)
            })
            .collect();
        let day = self.day_light().filter(|_| pre_exposure > 0.0).map(|day| day.lux());
        let sun_elevation = (-self.atmosphere.sun_direction.normalize_or_zero().y).asin().to_degrees();
        Ok(Light { size: (scene.width(), scene.height()), rgb, adapting, exposure, pre_exposure, day, sun_elevation })
    }
}

impl Light {
    /// The adapting luminance as EV100.
    pub fn ev100(&self) -> f32 {
        (self.adapting * 100.0 / CALIBRATION).log2()
    }

    /// Writes `<stem>.light.pfm` beside the PNG (the light, RGB floats, cd/m2, rows bottom to top as PFM has them) and
    /// `<stem>.light.json` (the exposure, the adapting luminance and its EV100, the day's lux).
    pub fn write(&self, png: &Path) -> std::io::Result<()> {
        let (width, height) = self.size;
        let mut pfm = std::io::BufWriter::new(std::fs::File::create(png.with_extension("light.pfm"))?);
        write!(pfm, "PF\n{width} {height}\n-1.0\n")?;
        for row in self.rgb.chunks_exact(width as usize).rev() {
            pfm.write_all(bytemuck::cast_slice(row))?;
        }
        pfm.flush()?;
        let mut json = format!(
            "{{\"size\": [{width}, {height}], \"adapting_cd_m2\": {}, \"ev100\": {:.3}, \"exposure\": {}, \"pre_exposure\": {}, \
             \"sun_elevation\": {:.2}",
            self.adapting,
            self.ev100(),
            self.exposure,
            self.pre_exposure,
            self.sun_elevation
        );
        if let Some([sun, sky]) = self.day {
            let _ = write!(json, ", \"sun_lux\": {sun:.0}, \"sky_lux\": {sky:.0}");
        }
        json.push_str("}\n");
        std::fs::write(png.with_extension("light.json"), json)
    }
}
