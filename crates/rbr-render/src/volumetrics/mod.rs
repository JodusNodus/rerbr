//! The camera-frustum-aligned volumetric fog volume ("froxel volume", ours, a renderer addition under
//! [`Enhance::volumetrics`](crate::renderer::Enhance::volumetrics)): one participating medium for the air, lit once
//! and sampled by the scene, in place of the height fog's near part and the light shafts' pass when enabled.
//!
//! After Wronski's "Volumetric Fog" (Assassin's Creed 4, SIGGRAPH 2014): 3D textures aligned to the view frustum
//! with exponential depth slices, a light pass over the froxels, and a front-to-back integration into in-scattering
//! and transmittance per pixel. After Hillaire's "Physically Based and Unified Volumetric Rendering in Frostbite"
//! (SIGGRAPH 2015): the dust is voxelized into the volume. After Kovalovs' "Volumetric Effects of The Last of Us
//! Part II" (SIGGRAPH 2020): soft particles are lit from, and extinguished by, the lit volume at their own depth.
//!
//! What is where:
//!
//! - [`grid`]: the froxel grid's shape and the slice-to-depth mapping, shared by the CPU and the shaders.
//! - [`dust`]: the world-space dust trail, fed from the wheel spray's dry-dust emission.
//! - [`Volume`]: the GPU resources (the lit 3D texture and its history) and the passes over them ([`SHADER`]); the
//!   integrate pass writes the post pass's map, which the composite applies.
//!
//! Presentation only: the trail reads the wheel spray's emission after the step and never writes physics state.

pub mod dust;
pub mod grid;

use dust::{DustBirth, DustTrail};
use glam::{Mat4, Vec3};

use grid::{FAR, SLICES};

/// The volume's shader: the light (`cs_light`) and the integration (`cs_integrate`) passes.
pub(crate) const SHADER: &str = concat!(include_str!("volume.wgsl"), include_str!("../lamps.wgsl"));
/// How many dust blobs the trail holds at most ([`DustTrail`]): a few thousand, in one storage buffer.
pub(crate) const MAX_BLOBS: usize = 2048;
/// The screen tiles the light pass reads dust through: 16 by 9, each holding this many blob indices at most.
pub(crate) const TILES: (usize, usize) = (16, 9);
pub(crate) const TILE_BLOBS: usize = 8;
/// The dust's peak extinction, per metre, at a fresh blob's centre (ours, by eye against the road's dust colour;
/// not measured: no GPU capture exists yet).
pub(crate) const DUST_EXTINCTION: f32 = 0.08;
/// The trail's wind, metres a second, and its settling (ours: a simple constant wind plus a slight settling, as the
/// brief asks; no terrain following yet, that is step 4).
pub(crate) const WIND: [f32; 3] = [0.5, -0.05, 0.2];

/// One frame's bind groups: the light pass writes one lit texture while reading the other as its history, and the
/// integrate pass reads that one into the post pass's map.
struct Set {
    light: wgpu::BindGroup,
    integrate: wgpu::BindGroup,
}

/// The camera-frustum-aligned fog volume: the lit froxels and their history ([`Volume::lit`]), integrated
/// front-to-back into the post pass's map, which the composite applies ([`crate::post`]).
pub(crate) struct Volume {
    grid: (u32, u32),
    lit: [wgpu::TextureView; 2],
    /// The lit texture the last draw wrote (the soft particles sample it at their depth).
    read: usize,
    /// The sun's map and the clouds' shadow map the light pass reads (kept for the resize's rebind).
    sun_map: wgpu::TextureView,
    cloud_map: wgpu::TextureView,
    tiles: wgpu::Buffer,
    blobs: wgpu::Buffer,
    uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    sun_sampler: wgpu::Sampler,
    light: wgpu::ComputePipeline,
    integrate: wgpu::ComputePipeline,
    sets: Option<[Set; 2]>,
    trail: DustTrail,
    dust_colour: [f32; 3],
    frame: u32,
    previous: Option<(Mat4, Vec3)>,
    last_update: Option<f32>,
}

impl Volume {
    /// The volume for frames of `size` (the frame's render size), reading the sun's `sun_map` (its cascades'
    /// layers, then the far layer's; the headlights' layer for the lamps) and the volumetric clouds' `cloud_map`.
    /// [`Volume::bind`] binds the post pass's map before the first draw.
    pub(crate) fn new(
        device: &wgpu::Device,
        size: (u32, u32),
        sun_map: &wgpu::TextureView,
        cloud_map: &wgpu::TextureView,
    ) -> Volume {
        let uniform = crate::gpu_util::uniform_buffer(device, "volumetrics", size_of::<Uniform>());
        let tiles = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("volumetric tiles"),
            size: (TILES.0 * TILES.1 * (TILE_BLOBS + 1) * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let blobs = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("volumetric dust"),
            size: (2 * MAX_BLOBS * 16) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("volumetrics"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let sun_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("volumetrics sun"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let shader = crate::gpu_util::shader(device, "volumetrics", SHADER);
        let light = crate::gpu_util::compute_pipeline(device, "volumetric light", &shader, "cs_light");
        let integrate = crate::gpu_util::compute_pipeline(device, "volumetric integrate", &shader, "cs_integrate");
        Volume {
            grid: grid::size(size),
            lit: [dummy_3d(device), dummy_3d(device)],
            read: 0,
            sun_map: sun_map.clone(),
            cloud_map: cloud_map.clone(),
            tiles,
            blobs,
            uniform,
            sampler,
            sun_sampler,
            light,
            integrate,
            sets: None,
            trail: DustTrail::new(),
            dust_colour: crate::particles::wheel_spray::NEUTRAL_DUST,
            frame: 0,
            previous: None,
            last_update: None,
        }
    }

    /// The grid's width and height in froxels.
    pub(crate) fn grid(&self) -> (u32, u32) {
        self.grid
    }

    /// The latest lit froxels (rgb in-scattering, a extinction) for the effects' bind group: the soft particles
    /// sample them at their depth.
    pub(crate) fn lit(&self) -> &wgpu::TextureView {
        &self.lit[self.read]
    }

    /// The dust's colour (linear), from the stage's road ([`crate::particles::wheel_spray::dust::of_stage`]).
    pub(crate) fn set_dust_colour(&mut self, colour: [f32; 3]) {
        self.dust_colour = colour;
    }

    /// Newborn dust blobs from the wheel spray's dry-dust emission ([`DustBirth`]).
    pub(crate) fn feed(&mut self, births: Vec<DustBirth>) {
        self.trail.push(births);
    }

    /// The history is stale (a cut, a teleport, a resize): the next frame takes no history.
    pub(crate) fn invalidate(&mut self) {
        self.previous = None;
    }

    /// Binds the post pass's integrated map `fog` (which the integrate pass writes, `size` pixels wide and high).
    /// Called once the post pass exists, and again of every resize.
    pub(crate) fn bind(&mut self, device: &wgpu::Device, size: (u32, u32), fog: &wgpu::TextureView) {
        self.resize(device, size, fog);
    }

    /// Remakes the grid for frames of `size` (the frame's render size), binding the integrated map `fog` as the
    /// integrate pass's output.
    fn resize(&mut self, device: &wgpu::Device, size: (u32, u32), fog: &wgpu::TextureView) {
        self.grid = grid::size(size);
        let (nx, ny) = self.grid;
        let rgba = wgpu::TextureFormat::Rgba16Float;
        let lit = |label| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: nx, height: ny, depth_or_array_layers: SLICES },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D3,
                    format: rgba,
                    usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        self.lit = [lit("volumetric fog"), lit("volumetric fog history")];
        self.read = 0;
        // Set `k` writes `lit[k]` while reading `lit[1 - k]` as its history; the integrate pass reads `lit[k]`
        // into the post pass's map.
        let set = |k: usize| {
            let light = bind_light(
                device,
                &self.light.get_bind_group_layout(0),
                &self.uniform,
                &self.tiles,
                &self.blobs,
                &self.lit[1 - k],
                &self.sampler,
                &self.lit[k],
                &self.cloud_map,
                &self.sun_map,
                &self.sun_sampler,
            );
            let integrate = bind_integrate(
                device,
                &self.integrate.get_bind_group_layout(0),
                &self.uniform,
                &self.lit[k],
                &self.sampler,
                fog,
            );
            Set { light, integrate }
        };
        self.sets = Some([set(0), set(1)]);
        // The new textures hold no history yet.
        self.previous = None;
    }

    /// Draws the volume for the main view's `view_projection` (unjittered) at `time` seconds: ages and bins the dust
    /// trail, lights the froxels into the lit texture and integrates them front-to-back into the post pass's map.
    /// `params` carries the frame's light (the sun, the clouds' shadow, the height fog, the lamps).
    pub(crate) fn draw(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view_projection: Mat4,
        time: f32,
        params: &Params,
    ) {
        let sets = self.sets.as_ref().expect("bound before the first draw");
        let dt = self.last_update.map_or(1.0 / 60.0, |last| (time - last).clamp(0.0, 1.0));
        self.last_update = Some(time);
        self.trail.update(dt);
        let eye = crate::camera::eye(view_projection);
        queue.write_buffer(&self.tiles, 0, bytemuck::cast_slice(&self.trail.bin(eye, view_projection)));
        queue.write_buffer(&self.blobs, 0, bytemuck::cast_slice(&self.trail.attributes()));
        let parity = (self.frame % 2) as usize;
        let valid = self.previous.is_some();
        let (previous, prev_eye) = self.previous.unwrap_or((view_projection, eye));
        let uniform = Uniform {
            inverse_view_projection: view_projection.inverse().to_cols_array_2d(),
            previous_view_projection: previous.inverse().to_cols_array_2d(),
            eye: eye.extend(0.0).to_array(),
            prev_eye: prev_eye.extend(0.0).to_array(),
            sun: params.sun_direction.extend(params.sun_strength).to_array(),
            sun_colour: params.sun_colour.extend(0.0).to_array(),
            ambient: params.ambient.extend(0.0).to_array(),
            fog: params.height_fog,
            dust_colour: [self.dust_colour[0], self.dust_colour[1], self.dust_colour[2], 0.0],
            base_air: params.base_air,
            dust_extinction: DUST_EXTINCTION,
            shade: params.shade,
            pad0: 0.0,
            splits: [params.splits[0], params.splits[1], params.splits[2], params.far_reach],
            matrices: params.matrices.map(|m| m.to_cols_array_2d()),
            clouds: params.clouds,
            lamps: params.lamps,
            lamp_matrix: params.lamp_matrix.to_cols_array_2d(),
            street_light: params.street_light,
            street: params.street,
            grid: [self.grid.0 as f32, self.grid.1 as f32, SLICES as f32, FAR],
            slice: [grid::jitter(self.frame), f32::from(u8::from(valid)), self.frame as f32, 0.0],
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        {
            let mut pass = encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("volumetrics"), ..Default::default() });
            pass.set_pipeline(&self.light);
            pass.set_bind_group(0, &sets[parity].light, &[]);
            let (x, y, z) = grid::dispatch(self.grid);
            pass.dispatch_workgroups(x, y, z);
            pass.set_pipeline(&self.integrate);
            pass.set_bind_group(0, &sets[parity].integrate, &[]);
            pass.dispatch_workgroups(self.grid.0.div_ceil(8), self.grid.1.div_ceil(8), 1);
        }
        self.previous = Some((view_projection, eye));
        self.read = parity;
        self.frame = self.frame.wrapping_add(1);
    }
}

/// A 1x1x1 placeholder 3D view, until [`Volume::resize`] makes the grid's.
fn dummy_3d(device: &wgpu::Device) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("volumetrics"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// The light pass's bind group: the tiles and the blobs, the history, the lit texture it writes, the clouds' shadow
/// map and the sun's map.
#[allow(clippy::too_many_arguments)]
fn bind_light(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    tiles: &wgpu::Buffer,
    blobs: &wgpu::Buffer,
    history: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    lit: &wgpu::TextureView,
    clouds: &wgpu::TextureView,
    sun: &wgpu::TextureView,
    sun_sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    use wgpu::BindingResource::{Sampler, TextureView};
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("volumetric light"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: tiles.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: blobs.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: TextureView(history) },
            wgpu::BindGroupEntry { binding: 4, resource: Sampler(sampler) },
            wgpu::BindGroupEntry { binding: 5, resource: TextureView(lit) },
            wgpu::BindGroupEntry { binding: 6, resource: TextureView(clouds) },
            wgpu::BindGroupEntry { binding: 7, resource: TextureView(sun) },
            wgpu::BindGroupEntry { binding: 8, resource: Sampler(sun_sampler) },
        ],
    })
}

/// The integrate pass's bind group: the lit texture it reads and the post pass's map it writes.
fn bind_integrate(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    lit: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    fog: &wgpu::TextureView,
) -> wgpu::BindGroup {
    use wgpu::BindingResource::{Sampler, TextureView};
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("volumetric integrate"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: TextureView(lit) },
            wgpu::BindGroupEntry { binding: 2, resource: Sampler(sampler) },
            wgpu::BindGroupEntry { binding: 3, resource: TextureView(fog) },
        ],
    })
}

/// The frame's light for [`Volume::draw`]: the sun, the clouds' shadow, the height fog and the lamps, as the light
/// shafts' march takes them ([`crate::light_shafts::Sun`], [`crate::light_shafts::Beams`]).
pub(crate) struct Params {
    pub sun_direction: Vec3,
    pub sun_strength: f32,
    pub sun_colour: Vec3,
    pub ambient: Vec3,
    /// The height fog's uniform ([`crate::height_fog::uniform`]).
    pub height_fog: [f32; 4],
    /// The air's base density per metre ([`crate::light_shafts::air`]).
    pub base_air: f32,
    /// Each sun cascade's far distance, and the far layer's reach.
    pub splits: [f32; 3],
    pub far_reach: f32,
    /// Stage space to each cascade's clip space, then the far layer's.
    pub matrices: [Mat4; 4],
    /// How much the cascades shade (0: none).
    pub shade: f32,
    /// The volumetric clouds' shadow map's parameters (zero without them).
    pub clouds: [f32; 4],
    /// The car's lamps as they light the air ([`crate::renderer::Renderer::air_lamps`]).
    pub lamps: [crate::renderer::LampUniform; crate::renderer::MAX_LAMPS],
    /// The headlights' shadow map's clip matrix (`Mat4::ZERO` with no map).
    pub lamp_matrix: Mat4,
    /// The stage's lamps nearest the eye ([`crate::renderer::Renderer::street_lamps`]).
    pub street_light: [f32; 4],
    pub street: [[f32; 4]; 2 * crate::renderer::MAX_STREET],
}

#[cfg(test)]
#[rustfmt::skip]
crate::shader_check::wgsl_layout!(
    the_volume_keeps_the_shaders_layout, SHADER, "VolumeUniform",
    Uniform {
        inverse_view_projection, previous_view_projection, eye, prev_eye, sun, sun_colour, ambient, fog,
        dust_colour, base_air, dust_extinction, shade, pad0, splits, matrices, clouds, lamps, lamp_matrix,
        street_light, street, grid, slice
    }
);

/// The light and integrate passes' uniform (`VolumeUniform` in `volume.wgsl`).
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
struct Uniform {
    inverse_view_projection: [[f32; 4]; 4],
    previous_view_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    prev_eye: [f32; 4],
    sun: [f32; 4],
    sun_colour: [f32; 4],
    ambient: [f32; 4],
    fog: [f32; 4],
    dust_colour: [f32; 4],
    base_air: f32,
    dust_extinction: f32,
    shade: f32,
    pad0: f32,
    splits: [f32; 4],
    matrices: [[[f32; 4]; 4]; 4],
    clouds: [f32; 4],
    lamps: [crate::renderer::LampUniform; crate::renderer::MAX_LAMPS],
    lamp_matrix: [[f32; 4]; 4],
    street_light: [f32; 4],
    street: [[f32; 4]; 2 * crate::renderer::MAX_STREET],
    grid: [f32; 4],
    slice: [f32; 4],
}
