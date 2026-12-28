//! The camera-frustum-aligned volumetric fog volume ("froxel volume", ours, a renderer
//! addition): one participating medium for the air, lit once
//! and sampled by the scene: the only fog of our lighting (the height fog's near part, the sun's shafts and the
//! lamps' beams all come from it).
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
const SHADER: &str = concat!(
    include_str!("volume.wgsl"),
    include_str!("../froxels.wgsl"),
    include_str!("../fog_light.wgsl"),
    include_str!("../lamps.wgsl")
);
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_volumetrics_shader_builds, SHADER);

/// How many dust blobs the trail holds at most ([`DustTrail`]): a few thousand, in one storage buffer.
pub(crate) const MAX_BLOBS: usize = 2048;
/// The screen tiles the light pass reads dust through: 16 by 9, each holding this many blob indices at most.
pub(crate) const TILES: (usize, usize) = (16, 9);
pub(crate) const TILE_BLOBS: usize = 8;
/// The dust's peak extinction, per metre, at a fresh blob's centre (ours, by eye against the road's dust colour;
/// not measured: no GPU capture exists yet).
pub(crate) const DUST_EXTINCTION: f32 = 0.08;
/// Fitted share of up-irradiance for the fallback horizon at night.
pub(crate) const HORIZON: f32 = 0.03;
/// The trail's wind, metres a second, and its settling (ours: a simple constant wind plus a slight settling, as the
/// brief asks; no terrain following yet, that is step 4).
pub(crate) const WIND: [f32; 3] = [0.5, -0.05, 0.2];

/// One frame's bind group: the light pass writes one lit texture while reading the other as its history (there is
/// no integrate pass: the composite and the soft particles integrate the lit froxels front-to-back themselves, each
/// to its own pixel's depth, so one map serves every depth).
///
/// The camera-frustum-aligned fog volume: the lit froxels and their history ([`Volume::lit`]), which the composite
/// and the soft particles integrate front-to-back each to its own pixel's depth ([`crate::post`], `particles.wgsl`).
pub(crate) struct Volume {
    grid: (u32, u32),
    low_detail: bool,
    lit: [wgpu::TextureView; 2],
    history: History,
    /// The sun's map and the clouds' shadow map the light pass reads (kept for the resize's rebind).
    sun_map: wgpu::TextureView,
    cloud_map: wgpu::TextureView,
    /// The sky's shown table the light pass samples per froxel (`haze_table` in `volume.wgsl`).
    sky: wgpu::TextureView,
    /// The sky's aerial tables in sunlight and shade (`haze_aerial` in `volume.wgsl`).
    aerial: [wgpu::TextureView; 2],
    tiles: wgpu::Buffer,
    blobs: wgpu::Buffer,
    uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    sun_sampler: wgpu::Sampler,
    light: wgpu::ComputePipeline,
    sets: Option<[wgpu::BindGroup; 2]>,
    trail: DustTrail,
    dust_colour: [f32; 3],
    last_update: Option<f32>,
}

type PreviousView = ([[f32; 4]; 4], Vec3);

/// The dispatch and all its readers use the same slot, even after a cut or resize.
#[derive(Default)]
struct History {
    frame: u32,
    previous: Option<PreviousView>,
}

impl History {
    fn current(&self) -> usize {
        (self.frame.wrapping_sub(1) % 2) as usize
    }

    fn advance(&mut self, view_projection: Mat4, eye: Vec3) -> Option<PreviousView> {
        self.frame = self.frame.wrapping_add(1);
        // The shader projects world points into the previous view. Only the current view needs inversion.
        self.previous.replace((view_projection.to_cols_array_2d(), eye))
    }
}

impl Volume {
    /// The volume for frames of `size` (the frame's render size), reading the sun's `sun_map` (its cascades'
    /// layers, then the far layer's; the headlights' layer for the lamps), the volumetric clouds' `cloud_map`
    /// and the sky's shown table `sky` (the haze's colour per froxel, where it holds the day's sky).
    /// [`Volume::bind`] remakes the grid once the post pass exists, and again of every resize.
    pub(crate) fn new(
        device: &wgpu::Device,
        size: (u32, u32),
        low_detail: bool,
        sun_map: &wgpu::TextureView,
        cloud_map: &wgpu::TextureView,
        sky: &crate::skylight::SkyLight,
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
        Volume {
            grid: grid::size(size, low_detail),
            low_detail,
            lit: [dummy_3d(device), dummy_3d(device)],
            history: History::default(),
            sun_map: sun_map.clone(),
            cloud_map: cloud_map.clone(),
            sky: sky.sky_view.clone(),
            aerial: [sky.aerial.clone(), sky.aerial_shade.clone()],
            tiles,
            blobs,
            uniform,
            sampler,
            sun_sampler,
            light,
            sets: None,
            trail: DustTrail::new(),
            dust_colour: crate::particles::wheel_spray::NEUTRAL_DUST,
            last_update: None,
        }
    }

    /// Both sets of lit froxels for the composite's and the effects' bind groups: they march them front-to-back each
    /// to its own pixel's depth. The first [`SLICES`] layers hold the air (rgb its in-scattering, linear, a the
    /// extinction), the next the dust's and the lamps' linear in-scattering (`volume_half` in `froxels.wgsl`).
    pub(crate) fn lit(&self) -> &[wgpu::TextureView; 2] {
        &self.lit
    }

    /// The slot written by the latest dispatch. All consumers select the matching prebuilt group.
    pub(crate) fn current(&self) -> usize {
        self.history.current()
    }

    /// The dust's colour (linear), from the stage's road ([`crate::particles::wheel_spray::dust::of_stage`]).
    pub(crate) fn set_dust_colour(&mut self, colour: [f32; 3]) {
        self.dust_colour = colour;
    }

    /// Newborn dust blobs from the wheel spray's dry-dust emission ([`DustBirth`]). The spray throws in the physics
    /// frame (z up); the trail lives in stage space (y up), as the light pass samples it.
    pub(crate) fn feed(&mut self, births: Vec<DustBirth>) {
        use glam::Vec3Swizzles;
        let staged = births.into_iter().map(|b| DustBirth { centre: b.centre.xzy(), velocity: b.velocity.xzy() });
        self.trail.push(staged.collect());
    }

    /// The history is stale (a cut, a teleport, a resize): the next frame takes no history.
    pub(crate) fn invalidate(&mut self) {
        self.history.previous = None;
    }

    /// Remakes the grid for frames of `size` (the frame's render size). Called once the post pass exists (so the
    /// composite's group can take the lit view), and again of every resize.
    pub(crate) fn bind(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        self.grid = grid::size(size, self.low_detail);
        let (nx, ny) = self.grid;
        let rgba = wgpu::TextureFormat::Rgba16Float;
        let lit = |label| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: nx, height: ny, depth_or_array_layers: 2 * SLICES },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D3,
                    format: rgba,
                    // The tests read the froxels back.
                    usage: wgpu::TextureUsages::STORAGE_BINDING
                        | wgpu::TextureUsages::TEXTURE_BINDING
                        | if cfg!(test) { wgpu::TextureUsages::COPY_SRC } else { wgpu::TextureUsages::empty() },
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        self.lit = [lit("volumetric fog"), lit("volumetric fog history")];
        // Set `k` writes `lit[k]` while reading `lit[1 - k]` as its history.
        let set = |k: usize| {
            bind_light(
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
                &self.sky,
                &self.aerial,
            )
        };
        self.sets = Some([set(0), set(1)]);
        // The new textures hold no history yet.
        self.history.previous = None;
    }

    /// Draws the volume for the main view's `view_projection` (unjittered) at `time` seconds: ages and bins the dust
    /// trail and lights the froxels into the lit texture. `params` carries the frame's light (the sun, the clouds'
    /// shadow, the height fog, the lamps).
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
        let frame = self.history.frame;
        let previous = self.history.advance(view_projection, eye);
        let parity = self.history.current();
        let valid = previous.is_some();
        let (previous_view_projection, prev_eye) = previous.unwrap_or((view_projection.to_cols_array_2d(), eye));
        let uniform = Uniform {
            inverse_view_projection: view_projection.inverse().to_cols_array_2d(),
            previous_view_projection,
            eye: eye.extend(0.0).to_array(),
            prev_eye: prev_eye.extend(0.0).to_array(),
            sun: params.sun_direction.extend(params.sun_strength).to_array(),
            haze: params.ambient.extend(params.haze_table).to_array(),
            fog: params.height_fog,
            dust_colour: [self.dust_colour[0], self.dust_colour[1], self.dust_colour[2], 0.0],
            air_extinction: params.air[0],
            air_height: params.air[1],
            eye_km: params.air[0][3],
            dust_extinction: DUST_EXTINCTION,
            shade: params.shade,
            mist_sky: params.mist_sky,
            splits: [params.splits[0], params.splits[1], params.splits[2], params.far_reach],
            matrices: params.matrices.map(|m| m.to_cols_array_2d()),
            clouds: params.clouds,
            lamps: params.lamps,
            lamp_matrix: params.lamp_matrix.to_cols_array_2d(),
            street_light: params.street_light,
            street: params.street,
            grid: [self.grid.0 as f32, self.grid.1 as f32, SLICES as f32, FAR],
            slice: [grid::jitter(frame), f32::from(u8::from(valid)), frame as f32, 0.0],
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        {
            let mut pass = encoder
                .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("volumetrics"), ..Default::default() });
            pass.set_pipeline(&self.light);
            pass.set_bind_group(0, &sets[parity], &[]);
            let (x, y, z) = grid::dispatch(self.grid);
            pass.dispatch_workgroups(x, y, z);
        }
    }
}

/// A 1x1x1 placeholder 3D view, until [`Volume::bind`] makes the grid's.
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
    sky: &wgpu::TextureView,
    aerial: &[wgpu::TextureView; 2],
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
            wgpu::BindGroupEntry { binding: 9, resource: TextureView(sky) },
            wgpu::BindGroupEntry { binding: 10, resource: TextureView(&aerial[0]) },
            wgpu::BindGroupEntry { binding: 11, resource: TextureView(&aerial[1]) },
        ],
    })
}

/// The frame's light for [`Volume::draw`]: the sun, the clouds' shadow, the height fog and the lamps, .
pub(crate) struct Params {
    pub sun_direction: Vec3,
    pub sun_strength: f32,
    /// Mean incident radiance in daytime fog, or the fallback horizon light times the mist's share
    /// at night and before the tables are ready. Clear daytime air uses the aerial table.
    pub ambient: Vec3,
    /// Whether the light pass samples the sky's tables per froxel (1) or scatters the fitted [`Params::ambient`]
    /// (0: where the tables hold no day sky, the first frames and at night).
    pub haze_table: f32,
    /// The height fog's uniform ([`crate::height_fog::uniform`]).
    pub height_fog: [f32; 4],
    /// The aerial table's own air ([`crate::skylight::air_extinction`]).
    pub air: [[f32; 4]; 2],
    /// Each sun cascade's far distance, and the far layer's reach.
    pub splits: [f32; 3],
    pub far_reach: f32,
    /// Stage space to each cascade's clip space, then the far layer's.
    pub matrices: [Mat4; 4],
    /// How much the cascades shade (0: none).
    pub shade: f32,
    /// The fog's `MIST_SKY` share this frame's ambient already carries (the sun's lobe divides it back out:
    /// the lobe scatters the whole horizon's light, the ambient only the mist's share of it).
    pub mist_sky: f32,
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
        inverse_view_projection, previous_view_projection, eye, prev_eye, sun, haze, fog,
        dust_colour, air_extinction, air_height, eye_km, dust_extinction, shade, mist_sky, splits, matrices, clouds, lamps, lamp_matrix,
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
    haze: [f32; 4],
    fog: [f32; 4],
    dust_colour: [f32; 4],
    air_extinction: [f32; 4],
    air_height: [f32; 4],
    eye_km: f32,
    dust_extinction: f32,
    shade: f32,
    mist_sky: f32,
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

#[test]
fn history_projects_into_the_previous_view_and_alternates_slots() {
    let eye = Vec3::new(10.0, 2.0, -3.0);
    let view = crate::camera::FreeFly::looking_along(eye, Vec3::new(0.6, 0.2, 0.8)).view_projection(1.0, 16.0 / 9.0);
    let ndc = Vec3::new(-0.2, 0.4, 0.01);
    let world = view.inverse().project_point3(ndc);
    let mut history = History::default();
    assert!(history.advance(view, eye).is_none());
    assert_eq!(history.current(), 0);
    let (previous, previous_eye) = history.advance(Mat4::IDENTITY, Vec3::ZERO).unwrap();
    assert_eq!(history.current(), 1);
    assert_eq!(previous_eye, eye);
    assert!((Mat4::from_cols_array_2d(&previous).project_point3(world) - ndc).length() < 1e-4);
    history.previous = None;
    assert!(history.advance(view, eye).is_none());
    assert_eq!(history.current(), 0);
}

/// A frame of numbers that are not finite leaves none in the froxels, nor in the history the next frames take (one
/// froxel's NaN spread over the whole night view, issue 38). Skips without a GPU.
#[test]
fn a_broken_frame_does_not_stay_in_the_history() {
    let Ok(gpu) = crate::renderer::request_gpu(&crate::renderer::instance(), None) else {
        eprintln!("skipped: no GPU");
        return;
    };
    let map = |format, layers, dimension| {
        let size = wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: layers };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("empty map"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(dimension), ..Default::default() })
    };
    let sun = map(wgpu::TextureFormat::Depth32Float, 5, wgpu::TextureViewDimension::D2Array);
    let clouds = map(wgpu::TextureFormat::Rgba16Float, 1, wgpu::TextureViewDimension::D2);
    let sky = crate::skylight::SkyLight::new(&gpu.device);
    // 96 froxels across: the readback's rows need no padding.
    let size = (1152, 648);
    let mut volume = Volume::new(&gpu.device, size, false, &sun, &clouds, &sky);
    volume.bind(&gpu.device, size);
    let view = crate::camera::FreeFly::looking_along(Vec3::ZERO, Vec3::Z).view_projection(1.0, 16.0 / 9.0);
    for (frame, ambient) in [f32::NAN, f32::INFINITY, 1e-3].into_iter().enumerate() {
        let params = Params {
            sun_direction: Vec3::NEG_Y,
            sun_strength: 0.0,
            ambient: Vec3::splat(ambient),
            haze_table: 0.0,
            height_fog: [1e-3, 100.0, 0.0, 1.0],
            air: [[0.0; 4]; 2],
            splits: [f32::INFINITY; 3],
            far_reach: f32::INFINITY,
            matrices: [Mat4::IDENTITY; 4],
            shade: 0.0,
            mist_sky: 1.0,
            clouds: [0.0; 4],
            lamps: Default::default(),
            lamp_matrix: Mat4::ZERO,
            street_light: [0.0; 4],
            street: [[0.0; 4]; 2 * crate::renderer::MAX_STREET],
        };
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        volume.draw(&gpu.queue, &mut encoder, view, frame as f32 / 60.0, &params);
        let lit = volume.lit()[volume.current()].texture();
        let (row, extent) = (lit.width() * 8, lit.size());
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("froxels"),
            size: u64::from(row * extent.height * extent.depth_or_array_layers),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let layout =
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(extent.height) };
        encoder.copy_texture_to_buffer(
            lit.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout },
            extent,
        );
        gpu.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap();
        // A half float's exponent is all ones for an infinity or a NaN.
        let broken = bytes.chunks_exact(2).filter(|h| h[1] & 0x7c == 0x7c).count();
        assert_eq!(broken, 0, "frame {frame}, ambient {ambient}");
    }
}
