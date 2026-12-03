//! Weather and particle effects beyond the game's look (`Enhance::particles`): rain and snow drawn on the GPU about
//! the eye (`rain.wgsl`), in place of the precipitation particles, and the light and depth the particles read to be
//! lit by the sun, shaded by its cascades and faded where they meet the stage (`fs_soft` in `particles.wgsl`). Both
//! share one bind group (`effects.wgsl`): the camera, the sun, its cascades and the frame's depth, so they
//! draw in a pass that reads the depth instead of writing it.

use crate::atmosphere::Atmosphere;
use crate::gpu_util::{self, UNIFORM};
use crate::particles::cabin::CabinMask;
use crate::particles::Precipitation;
use crate::renderer::{depth_binding, LampUniform, DEPTH_FORMAT, MAX_LAMPS, MAX_STREET};
use crate::sun::Cascades;
use bytemuck::{bytes_of, Pod, Zeroable};
use glam::{Mat4, Vec3};

/// The shared header (`effects.wgsl`), appended to the shaders that bind the effects at group 1.
pub(crate) const HEADER: &str = concat!(include_str!("effects.wgsl"), include_str!("lamps.wgsl"));
const RAIN: &str = include_str!("rain.wgsl");

/// The rain's shader.
pub(crate) fn rain_source() -> String {
    format!("{RAIN}\n{HEADER}")
}
/// Drops or flakes in the near and far layers at full rain or snow (the near count `rain.wgsl`'s `NEAR_COUNT`).
const NEAR_COUNT: u32 = 56000;
const FAR_COUNT: u32 = 140000;
/// The stage's lamps that light the rain, the snow and the particles, the nearest the eye (`lamps_at` in
/// `effects.wgsl`): they are about the eye, and fewer than the stage's surfaces take (`MAX_STREET`) keep the drops cheap.
pub(crate) const AIR_STREET: usize = 8;
/// The eye's velocity follows its motion by this share a frame, for steady streaks (`rain.wgsl`).
const VELOCITY_SMOOTHING: f32 = 0.5;

#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
struct Uniform {
    view_projection: [[f32; 4]; 4],
    inverse_view_projection: [[f32; 4]; 4],
    eye: [f32; 4],
    motion: [f32; 4],
    sun: [f32; 4],
    sun_colour: [f32; 4],
    ambient: [f32; 4],
    sky: [f32; 4],
    fog: [f32; 4],
    screen: [f32; 4],
    sun_matrices: [[[f32; 4]; 4]; 3],
    sun_splits: [f32; 4],
    lamps: [LampUniform; MAX_LAMPS],
    lamp_matrix: [[f32; 4]; 4],
    day_sun: [f32; 4],
    day_sky: [f32; 4],
    cabin_from_stage: [[f32; 4]; 4],
    cabin_box: [[f32; 4]; 4],
    street_light: [f32; 4],
    street: [[f32; 4]; 2 * MAX_STREET],
    /// x the share of the billowing dust's alpha a mirror's pass keeps (1 in the main view).
    mirror: [f32; 4],
    /// x 1 when the soft particles sample the froxel volume at their depth ([`crate::volumetrics`]); y 1 when the
    /// composite keeps their coverage out of its fog ([`Effects::set_covered`]).
    volume: [f32; 4],
}

/// The share of the billowing dust's alpha a mirror's pass keeps: it looks lengthwise along the car's own wake, where
/// the puffs stack to a veil over the road (DiRT's own mirrors show the road through its dust).
const MIRROR_DUST: f32 = 0.3;

pub(crate) struct Effects {
    /// The effects' bind group layout, group 1 of the passes that use them (always with the volume's bindings; the
    /// pipelines without `VOLUMETRICS` read none of them).
    pub(crate) layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    /// The frame's uniform as last written, and the mirrors' passes' own (`Effects::write_mirror`).
    written: Uniform,
    mirror_uniform: wgpu::Buffer,
    /// The particles' reduced target's uniform (`crate::particle_target`): the frame's at its size.
    reduced_uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    sun_map: wgpu::TextureView,
    group: wgpu::BindGroup,
    /// Group 0 of the rain pipeline, which binds nothing there.
    empty: wgpu::BindGroup,
    rain: wgpu::RenderPipeline,
    /// The rain's mist, a fullscreen draw over the frame's depth (`fs_mist`).
    mist: wgpu::RenderPipeline,
    /// The mist into the particles' reduced target.
    mist_reduced: wgpu::RenderPipeline,
    precipitation: Option<Precipitation>,
    /// The eye and the time of the last frame, and the eye's velocity.
    last: Option<(Vec3, f32)>,
    velocity: Vec3,
    /// The car's lamps at night (`Renderer::set_lamps`).
    lamps: [LampUniform; MAX_LAMPS],
    /// The stage's lamps near the eye (`Renderer::street_lamps`).
    street: ([f32; 4], [[f32; 4]; 2 * MAX_STREET]),
    /// How far from the eye the cabin reaches, metres: no rain or snow falls inside it (0 outside the car).
    cabin: f32,
    /// The car's shape the in-car view draws no particles in, and the car body's model space to stage space.
    cabin_mask: Option<(CabinMask, Mat4)>,
    /// The froxel volume's lit froxels the soft particles march (or the dummy without it).
    volume: wgpu::TextureView,
    /// The volume's sampler, and whether the soft particles sample it ([`crate::volumetrics`]).
    linear: wgpu::Sampler,
    volumetric: bool,
    /// Whether the soft particles draw over the resolved frame at its own size ([`Effects::set_covered`]).
    covered: bool,
}

impl Effects {
    /// For colour targets of `format`, reading the `depth` and the sun's cascades `sun_map`; `volume` (the froxel
    /// volume's lit froxels) when the soft particles march it ([`crate::volumetrics`]).
    pub(crate) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth: &wgpu::TextureView,
        sun_map: &wgpu::TextureView,
        volume: Option<wgpu::TextureView>,
    ) -> Effects {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        };
        let sampled = |dimension| wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: dimension,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("effects"),
            entries: &[
                entry(0, UNIFORM),
                entry(1, depth_binding()),
                entry(
                    2,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
                entry(3, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                // The froxel volume (`volumetrics`; the dummy without it: the pipelines without `VOLUMETRICS`
                // read none of it).
                entry(4, sampled(wgpu::TextureViewDimension::D3)),
                entry(5, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let buffer = |label| gpu_util::uniform_buffer(device, label, size_of::<Uniform>());
        let (uniform, mirror_uniform) = (buffer("effects"), buffer("mirror effects"));
        let reduced_uniform = buffer("reduced effects");
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("effects sun"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        // Dummy volume views (1x1x1 and 1x1) without the froxel volume: the rain and the mist read none of them.
        let dummy = |dimension: wgpu::TextureDimension, format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("effects"),
                    size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let dummy = dummy(wgpu::TextureDimension::D3, wgpu::TextureFormat::Rgba16Float);
        let linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("effects volume"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // The soft particles march the volume's lit froxels (or the dummy without it).
        let (view, volumetric) = match volume {
            Some(view) => (view, true),
            None => (dummy, false),
        };
        let group = bind_group(device, &layout, &uniform, &sampler, &linear, depth, sun_map, &view);
        let empty_layout = gpu_util::layout(device, "empty", &[]);
        let empty = gpu_util::bind_group(device, "empty", &empty_layout, &[]);
        let shader = gpu_util::shader(device, "rain", &rain_source());
        let premultiplied = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rain"),
            bind_group_layouts: &[Some(&empty_layout), Some(&layout)],
            immediate_size: 0,
        });
        // The rain and the mist keep the analytic fog: only the soft particles sample the volume, so their
        // pipelines carry `VOLUMETRICS` off (the override's default), set explicitly for the harness's sets.
        let constants = [("NEAR_COUNT", f64::from(NEAR_COUNT)), ("VOLUMETRICS", 0.0)];
        let rain = {
            let options = wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rain"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_rain"),
                    compilation_options: options.clone(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_rain"),
                    compilation_options: options,
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState { color: premultiplied, alpha: premultiplied }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let mist_with = |alpha: wgpu::BlendComponent| {
            let options = wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("rain mist"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_mist"),
                    compilation_options: options.clone(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_mist"),
                    compilation_options: options,
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState { color: premultiplied, alpha }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        // Into the particles' reduced target (`crate::particle_target`) the alpha keeps the transmittance.
        let transmitted = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let (mist, mist_reduced) = (mist_with(premultiplied), mist_with(transmitted));
        Effects {
            layout,
            uniform,
            written: Uniform::default(),
            mirror_uniform,
            reduced_uniform,
            sampler,
            linear,
            sun_map: sun_map.clone(),
            volume: view,
            volumetric,
            covered: false,
            group,
            empty,
            rain,
            mist,
            mist_reduced,
            precipitation: None,
            last: None,
            velocity: Vec3::ZERO,
            lamps: [LampUniform::default(); MAX_LAMPS],
            street: ([0.0; 4], [[0.0; 4]; 2 * MAX_STREET]),
            cabin: 0.0,
            cabin_mask: None,
        }
    }

    /// Rebinds the frame's depth after a resize, and the froxel volume's lit froxels the soft particles march (or
    /// the dummy without it).
    pub(crate) fn resize(
        &mut self,
        device: &wgpu::Device,
        depth: &wgpu::TextureView,
        volume: Option<wgpu::TextureView>,
    ) {
        if let Some(view) = volume {
            self.volume = view;
        }
        self.group = self.bind(device, &self.uniform, depth);
    }

    /// The bind group of the main uniform `uniform` reading `depth`, for the passes that share the layout.
    fn bind(&self, device: &wgpu::Device, uniform: &wgpu::Buffer, depth: &wgpu::TextureView) -> wgpu::BindGroup {
        bind_group(device, &self.layout, uniform, &self.sampler, &self.linear, depth, &self.sun_map, &self.volume)
    }

    pub(crate) fn set_precipitation(&mut self, precipitation: Option<Precipitation>) {
        self.precipitation = precipitation;
    }

    /// How hard it rains (0 when it does not, or snows).
    /// Whether rain or snow falls (the draws [`Effects::draw_rain`] makes).
    pub(crate) fn precipitating(&self) -> bool {
        self.precipitation.is_some_and(|p| p.intensity > 0.0)
    }

    pub(crate) fn rain(&self) -> f32 {
        self.precipitation.filter(|p| !p.snow).map_or(0.0, |p| p.intensity)
    }

    /// The car's lamps, which light the rain, snow and particles at night.
    pub(crate) fn set_lamps(&mut self, lamps: [LampUniform; MAX_LAMPS]) {
        self.lamps = lamps;
    }

    /// The stage's lamps near the eye, which light them too (`Renderer::street_lamps`).
    pub(crate) fn set_street(&mut self, street: ([f32; 4], [[f32; 4]; 2 * MAX_STREET])) {
        self.street = street;
    }

    /// Whether the view is from inside the car, whose cabin no rain or snow enters.
    pub(crate) fn set_inside(&mut self, inside: bool) {
        self.cabin = if inside { crate::post::CABIN_REACH } else { 0.0 };
    }

    /// The car's shape the in-car view draws no particles in ([`CabinMask`]) and the car body's model space to stage
    /// space this frame; `None` keeps the sphere of the cabin's reach.
    pub(crate) fn set_cabin_mask(&mut self, mask: Option<(CabinMask, Mat4)>) {
        self.cabin_mask = mask;
    }

    /// Whether the soft particles draw over the temporal anti-aliasing's resolve at the frame's own size: their alpha
    /// then adds their coverage to the frame's glass mask, which keeps the composite's fog off them
    /// (`volume_march` in `post.wgsl`), so they fog themselves to their own depth. Else (no resolve, the upscaling's
    /// frame, the half-size target) the composite fogs them to the background's depth and they take it back out
    /// (`volume_lit_rgb` in `particles.wgsl`).
    pub(crate) fn set_covered(&mut self, covered: bool) {
        self.covered = covered;
    }

    /// The eye's velocity for the next frame, where the frames do not move it in time (a screenshot).
    pub(crate) fn set_velocity(&mut self, velocity: Vec3) {
        self.velocity = velocity;
    }

    /// Writes the frame's uniform: the view, the time, the frame's `size`, the stage's light (the atmosphere, its sky's
    /// colour times the level beside it), the sun's cascades (`None` without them) and the headlights' shadow map
    /// (`None` with no map: beyond the lamps' reach, or the shadows off, the lamps light unshadowed). The eye's
    /// velocity follows its motion when the time moves on.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update(
        &mut self,
        queue: &wgpu::Queue,
        view_projection: Mat4,
        time: f32,
        size: (u32, u32),
        (atmosphere, sky_level): (&Atmosphere, f32),
        cascades: Option<&Cascades>,
        lamp: Option<Mat4>,
        day: Option<crate::skylight::DayLight>,
    ) {
        let eye = crate::camera::eye(view_projection);
        if let Some((last, then)) = self.last {
            if time > then {
                let moved = (eye - last) / (time - then);
                self.velocity = self.velocity.lerp(moved, VELOCITY_SMOOTHING);
            }
        }
        self.last = Some((eye, time));
        let (width, height) = (size.0.max(1) as f32, size.1.max(1) as f32);
        // The shower's share: drizzle reads sparser and fainter than linear, heavy rain as it is.
        let precipitation = self.precipitation.map_or(0.0, |p| p.shower());
        let snow = self.precipitation.is_some_and(|p| p.snow);
        let sky = (atmosphere.zenith() * sky_level + atmosphere.fog_color) * 0.5;
        let (matrices, shade) = cascades.map_or(([Mat4::IDENTITY; 3], 0.0), |c| (c.matrices, 1.0));
        let splits = crate::sun::SPLITS;
        let uniform = Uniform {
            view_projection: view_projection.to_cols_array_2d(),
            inverse_view_projection: view_projection.inverse().to_cols_array_2d(),
            eye: eye.extend(time).to_array(),
            motion: self.velocity.extend(precipitation).to_array(),
            sun: atmosphere.sun_direction.extend(shade).to_array(),
            sun_colour: atmosphere.diffuse.extend(f32::from(u8::from(snow))).to_array(),
            ambient: atmosphere.ambient.extend(self.cabin).to_array(),
            sky: sky.extend(atmosphere.fog_end).to_array(),
            fog: atmosphere.fog_color.extend(atmosphere.haze()).to_array(),
            screen: [width, height, 1.0 / width, 1.0 / height],
            sun_matrices: matrices.map(|m| m.to_cols_array_2d()),
            sun_splits: [splits[0], splits[1], splits[2], 0.0],
            lamps: self.lamps,
            lamp_matrix: lamp.unwrap_or(Mat4::ZERO).to_cols_array_2d(),
            day_sun: day.map_or([0.0; 4], |d| d.sun),
            day_sky: day.map_or([0.0; 4], |d| d.sky),
            cabin_from_stage: self.cabin_mask.map_or(Mat4::ZERO, |(_, body)| body.inverse()).to_cols_array_2d(),
            cabin_box: self.cabin_mask.map_or([[0.0; 4]; 4], |(mask, _)| {
                let [[a, b], [c, d]] = [mask.body, mask.room];
                [a.extend(1.0), b.extend(0.0), c.extend(0.0), d.extend(0.0)].map(|v| v.to_array())
            }),
            street_light: self.street.0,
            street: self.street.1,
            mirror: [1.0, 0.0, 0.0, 0.0],
            volume: [f32::from(u8::from(self.volumetric)), f32::from(u8::from(self.covered)), 0.0, 0.0],
        };
        queue.write_buffer(&self.uniform, 0, bytes_of(&uniform));
        self.written = uniform;
    }

    /// The bind group of a mirror's pass ([`crate::mirrors`]) reading its `depth`.
    pub(crate) fn mirror_group(&self, device: &wgpu::Device, depth: &wgpu::TextureView) -> wgpu::BindGroup {
        self.bind(device, &self.mirror_uniform, depth)
    }

    /// Writes the mirrors' uniform for a mirror's view `view_projection` of `size`, the frame's reflected by `reflect`
    /// (so that the rain streaks along the mirrored motion). Each mirror's pass is its own submission.
    pub(crate) fn write_mirror(&self, queue: &wgpu::Queue, view_projection: Mat4, reflect: Mat4, size: (u32, u32)) {
        let (width, height) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let mut uniform = self.written;
        uniform.view_projection = view_projection.to_cols_array_2d();
        uniform.inverse_view_projection = view_projection.inverse().to_cols_array_2d();
        uniform.eye = crate::camera::eye(view_projection).extend(uniform.eye[3]).to_array();
        uniform.motion = reflect.transform_vector3(self.velocity).extend(uniform.motion[3]).to_array();
        uniform.screen = [width, height, 1.0 / width, 1.0 / height];
        uniform.mirror[0] = MIRROR_DUST;
        queue.write_buffer(&self.mirror_uniform, 0, bytes_of(&uniform));
    }

    /// The bind group of the particles' reduced target ([`crate::particle_target`]) reading its `depth`.
    pub(crate) fn reduced_group(&self, device: &wgpu::Device, depth: &wgpu::TextureView) -> wgpu::BindGroup {
        self.bind(device, &self.reduced_uniform, depth)
    }

    /// Writes the reduced target's uniform: the frame's, for a target of `size`.
    pub(crate) fn write_reduced(&self, queue: &wgpu::Queue, size: (u32, u32)) {
        let (width, height) = (size.0.max(1) as f32, size.1.max(1) as f32);
        // The half-size layer writes no alpha (`particle_target.rs`): the composite fogs it as the background.
        let volume = [self.written.volume[0], 0.0, 0.0, 0.0];
        let uniform = Uniform { screen: [width, height, 1.0 / width, 1.0 / height], volume, ..self.written };
        queue.write_buffer(&self.reduced_uniform, 0, bytes_of(&uniform));
    }

    /// Draws the rain or snow into a mirror's `pass` with its [`Effects::mirror_group`]: the near layer only, the far
    /// one's drops under a pixel there (it took most of the mirrors' time in rain).
    pub(crate) fn draw_mirror_rain(&self, pass: &mut wgpu::RenderPass<'_>, group: &wgpu::BindGroup) {
        self.draw_with(pass, &self.rain, group, NEAR_COUNT);
    }

    /// The bind group the particles' soft pipeline takes at group 1.
    pub(crate) fn group(&self) -> &wgpu::BindGroup {
        &self.group
    }

    /// Draws the rain or snow into `pass` (the scene with the depth read only).
    pub(crate) fn draw_rain(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_mist(pass, false, &self.group);
        self.draw_drops(pass);
    }

    /// Draws the rain's mist, when it rains, into `pass`: the frame's with its bind group, or the particles' reduced
    /// target's (`reduced`, with [`Effects::reduced_group`]'s).
    pub(crate) fn draw_mist(&self, pass: &mut wgpu::RenderPass<'_>, reduced: bool, group: &wgpu::BindGroup) {
        if self.rain() > 0.0 {
            pass.set_pipeline(if reduced { &self.mist_reduced } else { &self.mist });
            pass.set_bind_group(0, &self.empty, &[]);
            pass.set_bind_group(1, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Draws the drops or flakes into `pass` (the scene with the depth read only).
    pub(crate) fn draw_drops(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_with(pass, &self.rain, &self.group, NEAR_COUNT + FAR_COUNT);
    }

    /// Draws the first `layers` drops at full rain or snow (the near layer's come first, `rain.wgsl`). Light rain
    /// draws its shower's share, sparser than linear; heavy rain and snow draw it all.
    fn draw_with(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        group: &wgpu::BindGroup,
        layers: u32,
    ) {
        let Some(precipitation) = self.precipitation else { return };
        let count = (layers as f32 * precipitation.shower().clamp(0.0, 1.0)) as u32;
        if count == 0 {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.empty, &[]);
        pass.set_bind_group(1, group, &[]);
        pass.draw(0..6, 0..count);
    }
}

/// The bind group of an effects uniform `uniform` reading `depth`: the sun's map, its comparison sampler, and the
/// froxel volume's views with the volume's sampler.
#[allow(clippy::too_many_arguments)]
fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    linear: &wgpu::Sampler,
    depth: &wgpu::TextureView,
    sun_map: &wgpu::TextureView,
    lit: &wgpu::TextureView,
) -> wgpu::BindGroup {
    use wgpu::BindingResource::{Sampler, TextureView};
    // The bindings in order, 0 to 5, as the layout lists them (`as_entire_binding` is already a resource).
    let resources = [
        uniform.as_entire_binding(),
        TextureView(depth),
        TextureView(sun_map),
        Sampler(sampler),
        TextureView(lit),
        Sampler(linear),
    ];
    gpu_util::bind_group(device, "effects", layout, &resources)
}

#[cfg(test)]
#[rustfmt::skip]
crate::shader_check::wgsl_layout!(
    the_effects_keeps_the_shaders_layout, rain_source(), "Effects",
    Uniform {
        view_projection, inverse_view_projection, eye, motion, sun, sun_colour, ambient, sky, fog, screen,
        sun_matrices, sun_splits, lamps, lamp_matrix, day_sun, day_sky, cabin_from_stage, cabin_box,
        street_light, street, mirror, volume
    }
);
