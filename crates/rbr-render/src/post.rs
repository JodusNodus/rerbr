//! The HDR post pass (`post.wgsl`): a renderer addition, not the game's look. The
//! renderer resolves the frame into [`Post::scene`] ([`SCENE_FORMAT`], linear colour); [`Post::draw`] builds the
//! glare chain from it, meters it, and writes the exposed, tone-curved frame into the caller's target.

use wgpu::util::DeviceExt;

use crate::gpu_util::{self, CLEAR, FILTERING, STORAGE, UNIFORM};
use crate::renderer::{depth_binding, texture_entry, TEXTURE};
use crate::skylight::NIGHT_PRE_EXPOSURE;

/// The float format of the scene and every target drawn before the post pass.
pub(crate) const SCENE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Glare chain levels below the frame (`LEVELS` in `post.wgsl`).
const LEVELS: u32 = 6;
/// The composite's sharpening under TAA, whose resolve softens texture detail (Laplacian variance of a forest still: 4x
/// MSAA 422, TAA 201, TAA sharpened 355).
const TAA_SHARPEN: f32 = 1.0;

/// A stage's colour look-up table (`Atmosphere::grade`): its nodes, green by red by blue (`graded` in `post.wgsl`), RGBA8.
pub(crate) const GRADE_BYTES: usize = 32 * 16 * 16 * 4;

const SHADER: &str = concat!(
    include_str!("post.wgsl"),
    include_str!("volume_shadow.wgsl"),
    include_str!("froxels.wgsl"),
    include_str!("colour.wgsl")
);
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_post_shader_builds, SHADER);

pub(crate) struct Post {
    source_layout: wgpu::BindGroupLayout,
    composite_layout: wgpu::BindGroupLayout,
    glare_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// The glare chain's first level, then the rest (`fs_glare_first`, `fs_glare_down`).
    down: [wgpu::RenderPipeline; 2],
    up: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    /// Bins the scene's light (`cs_histogram`), then meters the bins into [`Post::exposure`] (`cs_meter`).
    meter: [wgpu::ComputePipeline; 2],
    /// The fogged scene's pass (`fs_pre_fog`) of the volumetric fog ([`crate::volumetrics`]): the fog is marched into
    /// the scene before the metering, the glare and the composite read it.
    pre_fog: wgpu::RenderPipeline,
    /// The exposure the composite applies, kept from frame to frame.
    exposure: wgpu::Buffer,
    /// `cs_histogram`'s bins, which `cs_meter` empties.
    histogram: wgpu::Buffer,
    /// [`Meter`] for `cs_meter`.
    meter_settings: wgpu::Buffer,
    pub(crate) road: RoadMeter,
    /// The time of the last frame metered ([`Post::draw`]).
    metered: Option<f32>,
    /// The last frame's pre-exposure (renderer units per cd/m2, [`Conditions::pre_exposure`]).
    pre_exposure: f32,
    /// The composite's sharpening strength (0: none).
    sharpen: f32,
    /// An HDR display's headroom over its SDR white ([`Post::set_headroom`]).
    headroom: f32,
    /// How dark the picture is made over a cut, 0 to 1 ([`Post::set_shade`]).
    shade: f32,
    /// `RBR_METER_EV`: the scene taken as metered at this EV100 every frame, so that frames differing in part (the
    /// grass on and off) are exposed alike for comparison; 0 (unset) metered.
    fixed_ev: f32,
    /// The volumetric clouds' shadow map (`CloudVolume::shadow_map`), which the meter reads ([`Sunlit`]).
    clouds: wgpu::TextureView,
    /// The stage's colour look-up table (one white node without it) and whether the composite applies it.
    grade: wgpu::TextureView,
    /// The resolved frame.
    pub(crate) scene: wgpu::TextureView,
    targets: Targets,
    /// The froxel volume's lit froxels the fogged scene's pass marches ([`crate::volumetrics`]).
    volume: [wgpu::TextureView; 2],
}

/// A small, car-free view shared by the driving cameras. Only the histogram
/// reads these targets. Fog marching, glare and compositing keep the player's view.
pub(crate) struct RoadMeter {
    pub colour: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    pub inverse: Option<glam::Mat4>,
    /// The share of the light the windscreen passes toward the meter, 1 without glass.
    pub through: f32,
    settings: wgpu::Buffer,
    groups: [wgpu::BindGroup; 2],
}

pub(crate) const ROAD_SIZE: (u32, u32) = (METER_GROUPS.0 * 16, METER_GROUPS.1 * 16);

/// What depends on the frame's size: the glare levels and the bind groups that read them.
struct Targets {
    /// The fogged scene's target (volumetrics): `fs_pre_fog` writes it from `scene_source`, and the metering, the
    /// glare chain and the composite read it.
    prefog: wgpu::TextureView,
    /// Reading the resolved frame, for `fs_pre_fog`.
    scene_source: wgpu::BindGroup,
    /// Glare levels, the largest (half the frame) first.
    levels: Vec<wgpu::TextureView>,
    /// Reading the fogged frame, then each level, for the next pass.
    sources: Vec<wgpu::BindGroup>,
    composite: [wgpu::BindGroup; 2],
    /// The exposure for the chain's levels (their glare's aperture), the frame's depth and the [`Meter`], which tell
    /// the car's pixels from the world's (`glare_tap`).
    glare: wgpu::BindGroup,
    /// `cs_histogram`'s and `cs_meter`'s: the frame and its sampler (the frame alone for `cs_meter`, its height), then the depth, the
    /// exposure, the settings, the bins and the clouds' shadow map.
    meter: [[wgpu::BindGroup; 2]; 2],
}

/// The metering's grid, in `cs_histogram`'s workgroups (`METER_GRID` in `post.wgsl` over 16), and its bins, the
/// `BINS`, then the ground's points and their sunlit share (`METER_SLOTS`).
const METER_GROUPS: (u32, u32) = (8, 4);
const BINS: u64 = 128;
const METER_SLOTS: u64 = BINS + 2;

/// `cs_meter`'s and `fs_composite`'s settings (`Meter` in `post.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Meter {
    step: f32,
    snap: f32,
    cabin_depth: f32,
    pre_exposure: f32,
    exposure: f32,
    saturation: f32,
    sharpen: f32,
    /// An HDR display's headroom (`HDR` in `post.wgsl`).
    headroom: f32,
    /// `x`: [`Post::fixed_ev`], 0 metered; `y`: in the in-car view the depth nearer than which a pixel is the car's
    /// ([`car_depth`]).
    fixed: [f32; 4],
    /// [`Sunlit`]: the view's inverse, the clouds' shadow map's parameters, the way to the sun and the sunny offset.
    inverse: [[f32; 4]; 4],
    clouds: [f32; 4],
    to_sun: [f32; 4],
    /// [`Sunlit::eye`]: the view's eye in stage space (only read with the volume, for the march to the frame's
    /// depth); `w`: [`Post::shade`].
    eye: [f32; 4],
}

/// What the meter needs to tell how much of the ground in view the sun lights through the clouds (`cs_histogram`,
/// `cs_meter`), and the sunny day's exposure offset it scales by that share: a view in a cloud's shadow is exposed for
/// the cloud's light. The default (no offset) meters as without it.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Sunlit {
    /// Stops down on a fully sunlit view ([`SUN_EXPOSURE`] times [`DayLight::sun_share`](crate::skylight::DayLight::sun_share)).
    pub stops: f32,
    /// The view's inverse view-projection (reversed depth).
    pub inverse: glam::Mat4,
    /// The clouds' shadow map's parameters (`CloudVolume::shadow_params`; zero without the map: all sunlit).
    pub clouds: [f32; 4],
    /// Toward the sun.
    pub to_sun: glam::Vec3,
    /// The view's eye in stage space, for the froxel volume's march to the frame's depth (only read with
    /// the volumetric fog, [`crate::volumetrics`]).
    pub eye: glam::Vec3,
    /// Stops down under an overcast sky by day ([`cloud_stops`]); it holds where the sunny offset is less.
    pub cloud: f32,
    /// Sine of the solar elevation for cockpit metering, -1 at night.
    pub sun_height: f32,
}

/// What the frame's conditions do to the post pass ([`conditions`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Conditions {
    /// The renderer's units per cd/m2, by which the exposure takes the frame's light back to luminance: the sky's
    /// tables' ([`DayLight`](crate::skylight::DayLight)), else [`DAY_PRE_EXPOSURE`] or [`NIGHT_PRE_EXPOSURE`].
    pub pre_exposure: f32,
    /// The metered exposure's scale and the saturation's.
    pub exposure: f32,
    pub saturation: f32,
}

/// How much darker the frame is drawn in heavy rain or snow, and how much more saturated under a heavy cloud (ours,
/// as the Assetto Corsa filters grade the weather: Photorealistic lowers its exposure target by a fifth of the
/// weather's badness, Comfy raises the saturation with the overcast). The stages' rain and snow sections fog to a pale
/// grey that drew brighter and greyer than the dry sections.
const WET_EXPOSURE: f32 = 0.2;
const OVERCAST_SATURATION: f32 = 0.15;

/// The saturation every frame takes (ours, 2026-12-15), as a camera's standard picture style renders colours a little
/// over the scene's: the ColorChecker lit as the scene (`viewer --chart`) read x0.83 to x0.89 of its own chroma at the
/// same grey through our light and tone curve, and whole frames x0.6 of 32 photographs' mid-tone chroma.
const SATURATION: f32 = 1.15;

/// How many stops darker a sunlit day is exposed under our sun lighting (ours; times
/// [`DayLight::sun_share`](crate::skylight::DayLight::sun_share), so cloud, twilight and night keep the meter's
/// exposure, and times the share of the ground in view the clouds leave sunlit, [`Sunlit`]). The metered mean of a forest scene puts sunlit grass at about 195 of 255 on screen, a photo's 120 to 140.
/// 0.9 since 2026-12-15 (1.5 before): against 32 photographs of rally and forest roads the sunlit frames' mid-tones sat
/// 7 to 12 L* under the photos' while the rain's (no offset) matched, and the cameras' own exposures put a clear noon
/// 1.5 to 3 stops over the sunny 16 rule (`notes/renderer.md` "Colour chart").
pub(crate) const SUN_EXPOSURE: f32 = 0.9;

/// How many stops darker an overcast day is exposed (ours, 2026-12-05; [`cloud_stops`]). The meter exposes for the
/// ground, and in an overcast sky's flat light white paint, a road's lines and the sky itself sit 2.5 to 3.5 stops over
/// it, at the display's white: a white Delta's roof in a forest drew 249 to 253 of 255, 0.7% of the frame clipped,
/// against 0.2% and a roof of 240 half a stop down (frame's mean 104 to 91; the same view under a clear sky 78).
const CLOUD_EXPOSURE: f32 = 0.5;

/// The overcast day's exposure offset for `atmosphere`, stops down ([`Sunlit::cloud`]): [`CLOUD_EXPOSURE`] in all, so
/// less what its rain or snow already takes ([`WET_EXPOSURE`]; both in full drew the rain half a stop darker than a
/// dry overcast, Luceram's wet cockpit's median 72 to 61 of 255), as far as the day's light holds ([`daylight`]).
pub(crate) fn cloud_stops(atmosphere: &crate::atmosphere::Atmosphere, daylight: f32) -> f32 {
    if !atmosphere.overcast() {
        return 0.0;
    }
    let wet = -(1.0 - WET_EXPOSURE * atmosphere.precipitation()).log2();
    (CLOUD_EXPOSURE - wet).max(0.0) * daylight
}

/// How much brighter a snow stage is exposed by day (ours, 2026-12-05): the meter draws the frame's mean light as a
/// middle grey, the mean of land that reflects a fifth of its light, so snow drew grey (Pian's at 112 of 255,
/// Komarov's at 159). The snow stage's land against the others' ([`crate::skylight::SNOW_KEY`]). Since the RSF snow
/// stages take it by their folder or ground (`skylight::snowy`, 2026-12-15), open snow's 0.9 in place of the land's (4.5)
/// drew their frames past five photographs of snowy roads (median L* 72 against 50).
pub(crate) const SNOW_EXPOSURE: f32 = crate::skylight::SNOW_KEY;

/// How far the day's light holds the overcast and snow exposures, 0 to 1, for the day's
/// [level](crate::skylight::DayLight::level): all of them by day, none once the level has halved in twilight (the
/// mean white face at about 5 cd/m2), where the car's lamps light the scene and the night's own exposure stands.
pub(crate) fn daylight(level: f32) -> f32 {
    let t = ((level - 0.5) / 0.5).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The post pass's [`Conditions`] for `atmosphere`: the exposure lower by [`WET_EXPOSURE`] times the
/// [precipitation](crate::atmosphere::Atmosphere::precipitation), the saturation [`SATURATION`] and higher by
/// [`OVERCAST_SATURATION`] from a light to a heavy cloud ([`cloud_cover`](crate::atmosphere::Atmosphere::cloud_cover)
/// 0.42 to 0.9).
pub(crate) fn conditions(atmosphere: &crate::atmosphere::Atmosphere) -> Conditions {
    let overcast = ((atmosphere.cloud_cover() - 0.42) / (0.9 - 0.42)).clamp(0.0, 1.0);
    Conditions {
        pre_exposure: if atmosphere.night { NIGHT_PRE_EXPOSURE } else { DAY_PRE_EXPOSURE },
        exposure: (1.0 - WET_EXPOSURE * atmosphere.precipitation()) * atmosphere.exposure.unwrap_or(1.0),
        saturation: SATURATION * (1.0 + OVERCAST_SATURATION * overcast) * atmosphere.saturation.unwrap_or(1.0),
    }
}

/// Without the sky's tables the frame's light stands for physical light at a fixed pre-exposure: by day the open
/// sunlit ground's white (1.93 linear, `OPEN_LIGHT` in `skylight.wgsl`) for 100 000 lux (a white face's luminance is
/// its illuminance over pi), at night [`NIGHT_PRE_EXPOSURE`].
pub(crate) const DAY_PRE_EXPOSURE: f32 = 1.93 * std::f32::consts::PI / 100_000.0;

/// The time between frames past which the exposure is set outright rather than eased, seconds.
const JUMP: f32 = 1.0;
/// How far from the eye the in-car view's cabin reaches, metres.
pub(crate) const CABIN_REACH: f32 = 2.0;

/// How far from the eye the in-car view's bonnet and wings end, metres: what lies nearer is the car's own paint, which
/// the local exposure's broad light leaves out (`glare_tap`; the road seen over the bonnet is further).
pub(crate) const CAR_REACH: f32 = 3.5;

/// In the in-car view of `view_projection` (reversed depth), the depth of a point `reach` ahead of the eye.
fn depth_ahead(view_projection: glam::Mat4, reach: f32) -> f32 {
    // The clip w is the distance along the view, so its row is the view's axis.
    let (z, w) = (view_projection.row(2), view_projection.row(3));
    let eye = crate::camera::eye(view_projection);
    let ahead = (eye + w.truncate().normalize() * reach).extend(1.0);
    z.dot(ahead) / w.dot(ahead)
}

/// The depths of [`CABIN_REACH`] and [`CAR_REACH`] ahead of the eye (reversed: the nearer, the deeper).
pub(crate) fn cabin_depths(view_projection: glam::Mat4) -> [f32; 2] {
    [CABIN_REACH, CAR_REACH].map(|reach| depth_ahead(view_projection, reach))
}

impl Post {
    /// The post pass into targets of `format`, for frames of `size`, the frame's `depth` and the clouds' shadow map; it
    /// marches `volume` (the froxel volume's lit froxels) into the scene; with `sharpen`, it sharpens the
    /// scene by [`TAA_SHARPEN`] (the temporal resolve's blur); with `debug_view`, the composite passes the cabin's
    /// debug grey through (`DEBUG_VIEW` in `post.wgsl`). A target of [`HDR_FORMAT`](crate::present::HDR_FORMAT) is an
    /// HDR display's (`HDR`). With `grade` (a stage's [`GRADE_BYTES`] of colour look-up table), the composite grades
    /// the finished frame by it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        format: wgpu::TextureFormat,
        size: (u32, u32),
        (depth, clouds): (&wgpu::TextureView, &wgpu::TextureView),
        volume: [wgpu::TextureView; 2],
        sharpen: bool,
        debug_view: u32,
        channel_tone: bool,
        grade: Option<&[u8]>,
    ) -> Post {
        let source_layout = gpu_util::layout(device, "post source", &[TEXTURE, FILTERING]);
        let composite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post bloom"),
            entries: &[
                texture_entry(0, TEXTURE),
                texture_entry(1, STORAGE),
                texture_entry(3, depth_binding()),
                texture_entry(
                    5,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                ),
                // The froxel volume's lit froxels (with the volume), marched to the frame's depth here.
                texture_entry(
                    7,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                ),
                texture_entry(4, UNIFORM),
            ],
        });
        let sampler = gpu_util::linear_clamp(device, "post");
        let shader = gpu_util::shader(device, "post", SHADER);
        let pipeline = |entry: &str,
                        layouts: &[&wgpu::BindGroupLayout],
                        target: wgpu::ColorTargetState,
                        constants: &[(&str, f64)]| {
            gpu_util::full_screen_pipeline(
                device,
                entry,
                &shader,
                ("vs_full", entry),
                layouts,
                &[Some(target)],
                constants,
            )
        };
        let glare_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post glare"),
            entries: &[texture_entry(1, STORAGE), texture_entry(3, depth_binding()), texture_entry(4, UNIFORM)],
        });
        let down = ["fs_glare_first", "fs_glare_down"]
            .map(|entry| pipeline(entry, &[&source_layout, &glare_layout], SCENE_FORMAT.into(), &[]));
        // Each level adds the blurred level below it.
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let up = pipeline(
            "fs_glare_up",
            &[&source_layout],
            wgpu::ColorTargetState {
                format: SCENE_FORMAT,
                blend: Some(wgpu::BlendState { color: add, alpha: add }),
                write_mask: wgpu::ColorWrites::ALL,
            },
            &[],
        );
        let nodes = grade.filter(|nodes| nodes.len() == GRADE_BYTES);
        let hdr = f64::from(u8::from(format == crate::present::HDR_FORMAT));
        let constants = [
            ("DEBUG_VIEW", f64::from(debug_view)),
            ("HDR", hdr),
            ("GRADE", f64::from(u8::from(nodes.is_some()))),
            ("TONE_HUE", f64::from(u8::from(!channel_tone))),
        ];
        let composite = pipeline("fs_composite", &[&source_layout, &composite_layout], format.into(), &constants);
        // The volume's fog is marched into the scene first (`fs_pre_fog`), and the composite runs over the fogged scene.
        let pre_fog = pipeline("fs_pre_fog", &[&source_layout, &composite_layout], SCENE_FORMAT.into(), &[]);
        let meter = ["cs_histogram", "cs_meter"].map(|entry| gpu_util::compute_pipeline(device, entry, &shader, entry));
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
        };
        let exposure = buffer("exposure", 32, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let histogram = buffer("histogram", METER_SLOTS * 4, wgpu::BufferUsages::STORAGE);
        let meter_settings = gpu_util::uniform_buffer(device, "meter", size_of::<Meter>());
        let table = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("grade"),
                size: wgpu::Extent3d {
                    width: if nodes.is_some() { 32 } else { 1 },
                    height: if nodes.is_some() { 16 } else { 1 },
                    depth_or_array_layers: if nodes.is_some() { 16 } else { 1 },
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            nodes.unwrap_or(&[255; 4]),
        );
        let grade = table.create_view(&Default::default());
        let (scene, targets) = targets(
            device,
            [&source_layout, &composite_layout, &glare_layout],
            &sampler,
            [&exposure, &meter_settings, &histogram],
            &meter,
            (depth, clouds, &grade),
            size,
            &volume,
        );
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let colour = gpu_util::target(device, "road meter", ROAD_SIZE, SCENE_FORMAT, usage);
        let depth = gpu_util::target(device, "road depth", ROAD_SIZE, crate::renderer::DEPTH_FORMAT, usage);
        let settings = gpu_util::uniform_buffer(device, "road meter", size_of::<Meter>());
        let groups = histogram_groups(device, &meter[0], &sampler, [&colour, &depth, clouds], &settings, &histogram);
        Post {
            road: RoadMeter { colour, depth, inverse: None, through: 1.0, settings, groups },
            source_layout,
            composite_layout,
            glare_layout,
            sampler,
            down,
            up,
            composite,
            pre_fog,
            meter,
            exposure,
            histogram,
            meter_settings,
            metered: None,
            pre_exposure: 1.0,
            sharpen: if sharpen { TAA_SHARPEN } else { 0.0 },
            headroom: 1.0,
            shade: 0.0,
            fixed_ev: std::env::var("RBR_METER_EV").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0),
            clouds: clouds.clone(),
            grade,
            scene,
            targets,
            volume,
        }
    }

    /// The next frame sets the exposure outright (as a first frame does) instead of easing it from the last's.
    pub(crate) fn reset_exposure(&mut self) {
        self.metered = None;
    }

    /// For frames drawn at `size` (the composite scales them up to its target when drawn at a lower resolution), and
    /// the frame's `depth`.
    pub(crate) fn resize(&mut self, device: &wgpu::Device, size: (u32, u32), depth: &wgpu::TextureView) {
        (self.scene, self.targets) = targets(
            device,
            [&self.source_layout, &self.composite_layout, &self.glare_layout],
            &self.sampler,
            [&self.exposure, &self.meter_settings, &self.histogram],
            &self.meter,
            (depth, &self.clouds, &self.grade),
            size,
            &self.volume,
        );
    }

    /// An HDR display's headroom, the brightest it shows over its SDR white (1: none), which the tone curve peaks at.
    pub(crate) fn set_headroom(&mut self, headroom: f32) {
        self.headroom = headroom;
    }

    /// How dark the picture is made over a cut (a recovery's fades), 0 to 1.
    pub(crate) fn set_shade(&mut self, shade: f32) {
        self.shade = shade;
    }

    /// The froxel volume's lit froxels the fogged scene's pass marches: set before [`Post::resize`] when the render
    /// size changes, after [`crate::volumetrics::Volume::bind`] remakes them.
    pub(crate) fn set_volume(&mut self, volume: [wgpu::TextureView; 2]) {
        self.volume = volume;
    }

    /// What the last frame drawn showed the eye ([`crate::renderer::Light`]): the fogged scene the composite reads, the
    /// exposure's buffer (`Exposure` in `post.wgsl`) and the pre-exposure.
    pub(crate) fn shown_light(&self) -> (&wgpu::Texture, &wgpu::Buffer, f32) {
        (self.targets.prefog.texture(), &self.exposure, self.pre_exposure)
    }

    /// Writes the frame in [`Post::scene`] into `target`, all of it, or keeping the rest, into its part `viewport` (x,
    /// y, width and height in pixels: a spanned display's third, `crate::triple`); its exposure eased from the last frame's
    /// to `time` (seconds: a later view of the same frame keeps the first's); `depths` in the in-car view
    /// ([`cabin_depths`]), else 0; graded by the frame's `conditions`, its sunny offset by the view's `sunlit` share.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        (target, viewport): (&wgpu::TextureView, Option<[u32; 4]>),
        time: f32,
        [cabin_depth, car_depth]: [f32; 2],
        conditions: Conditions,
        sunlit: Sunlit,
        volume_slot: usize,
        mut around: impl FnMut(&mut wgpu::CommandEncoder, &'static str, bool),
    ) {
        let step = self.metered.map_or(-1.0, |last| time - last);
        self.metered = Some(time);
        self.pre_exposure = conditions.pre_exposure;
        let snap = !(0.0..=JUMP).contains(&step);
        let settings = Meter {
            step: step.max(0.0),
            snap: f32::from(u8::from(snap)),
            cabin_depth,
            pre_exposure: conditions.pre_exposure,
            exposure: conditions.exposure,
            saturation: conditions.saturation,
            sharpen: self.sharpen,
            headroom: self.headroom,
            fixed: [self.fixed_ev, car_depth, sunlit.cloud, sunlit.sun_height],
            inverse: sunlit.inverse.to_cols_array_2d(),
            clouds: sunlit.clouds,
            to_sun: sunlit.to_sun.extend(sunlit.stops).to_array(),
            eye: sunlit.eye.extend(self.shade).to_array(),
        };
        queue.write_buffer(&self.meter_settings, 0, bytemuck::bytes_of(&settings));
        let t = &self.targets;
        let histogram = if let Some(inverse) = self.road.inverse {
            // Binned as seen through the windscreen: `pre_exposure` divides the light.
            let pre_exposure = settings.pre_exposure / self.road.through;
            let road = Meter { inverse: inverse.to_cols_array_2d(), cabin_depth: 0.0, pre_exposure, ..settings };
            queue.write_buffer(&self.road.settings, 0, bytemuck::bytes_of(&road));
            &self.road.groups
        } else {
            &t.meter[0]
        };
        // Glare, compositing and the screen meter use the fogged frame. The driving
        // meter samples the stage's own haze in the separate surroundings pass.
        around(encoder, "post: fog march", true);
        gpu_util::full_screen_pass(
            encoder,
            "post",
            &t.prefog,
            CLEAR,
            &self.pre_fog,
            &[&t.scene_source, &t.composite[volume_slot]],
        );
        around(encoder, "post: fog march", false);
        let composite = &self.composite;
        around(encoder, "post: meter", true);
        {
            let mut pass =
                encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("meter"), ..Default::default() });
            for ((pipeline, groups), size) in
                self.meter.iter().zip([histogram, &t.meter[1]]).zip([METER_GROUPS, (1, 1)])
            {
                pass.set_pipeline(pipeline);
                for (index, group) in groups.iter().enumerate() {
                    pass.set_bind_group(index as u32, group, &[]);
                }
                pass.dispatch_workgroups(size.0, size.1, 1);
            }
        }
        around(encoder, "post: meter", false);
        around(encoder, "post: bloom", true);
        for (index, (level, source)) in t.levels.iter().zip(&t.sources).enumerate() {
            let pipeline = &self.down[usize::from(index > 0)];
            gpu_util::full_screen_pass(encoder, "post", level, CLEAR, pipeline, &[source, &t.glare]);
        }
        for index in (1..t.levels.len()).rev() {
            let (level, source) = (&t.levels[index - 1], &t.sources[index + 1]);
            gpu_util::full_screen_pass(encoder, "post", level, wgpu::LoadOp::Load, &self.up, &[source]);
        }
        around(encoder, "post: bloom", false);
        around(encoder, "post: composite", true);
        let Some([x, y, width, height]) = viewport else {
            gpu_util::full_screen_pass(
                encoder,
                "post",
                target,
                CLEAR,
                composite,
                &[&t.sources[0], &t.composite[volume_slot]],
            );
            around(encoder, "post: composite", false);
            return;
        };
        let mut pass = gpu_util::colour_pass(encoder, "post", target, wgpu::LoadOp::Load);
        pass.set_viewport(x as f32, y as f32, width as f32, height as f32, 0.0, 1.0);
        pass.set_pipeline(composite);
        pass.set_bind_group(0, &t.sources[0], &[]);
        pass.set_bind_group(1, &t.composite[volume_slot], &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        around(encoder, "post: composite", false);
    }
}

fn histogram_groups(
    device: &wgpu::Device,
    binning: &wgpu::ComputePipeline,
    sampler: &wgpu::Sampler,
    [prefog, depth, clouds]: [&wgpu::TextureView; 3],
    meter_settings: &wgpu::Buffer,
    histogram: &wgpu::Buffer,
) -> [wgpu::BindGroup; 2] {
    let group = |pipeline: &wgpu::ComputePipeline, index, entries: &[wgpu::BindGroupEntry]| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("meter"),
            layout: &pipeline.get_bind_group_layout(index),
            entries,
        })
    };
    let settings = wgpu::BindGroupEntry { binding: 4, resource: meter_settings.as_entire_binding() };
    let bins = wgpu::BindGroupEntry { binding: 5, resource: histogram.as_entire_binding() };
    [
        group(
            binning,
            0,
            &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(prefog) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        ),
        group(
            binning,
            1,
            &[
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(depth) },
                settings,
                bins,
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(clouds) },
            ],
        ),
    ]
}

/// The frame and the bloom levels for `size`, and their bind groups.
#[allow(clippy::too_many_arguments)]
fn targets(
    device: &wgpu::Device,
    [source_layout, composite_layout, glare_layout]: [&wgpu::BindGroupLayout; 3],
    sampler: &wgpu::Sampler,
    [exposure, meter_settings, histogram]: [&wgpu::Buffer; 3],
    [binning, metering]: &[wgpu::ComputePipeline; 2],
    (depth, clouds, grade): (&wgpu::TextureView, &wgpu::TextureView, &wgpu::TextureView),
    (width, height): (u32, u32),
    volume: &[wgpu::TextureView; 2],
) -> (wgpu::TextureView, Targets) {
    let texture = |label, width, height| {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC;
        gpu_util::target(device, label, (width, height), SCENE_FORMAT, usage)
    };
    let scene = texture("hdr scene", width, height);
    // The fogged scene's target (volumetrics): `fs_pre_fog` writes it, and the metering, the glare chain and the
    // composite all read it.
    let prefog = texture("fogged scene", width, height);
    let levels: Vec<_> = (1..=LEVELS).map(|level| texture("bloom", width >> level, height >> level)).collect();
    let source = |view: &wgpu::TextureView| {
        let resources = [wgpu::BindingResource::TextureView(view), wgpu::BindingResource::Sampler(sampler)];
        gpu_util::bind_group(device, "post source", source_layout, &resources)
    };
    let scene_source = source(&scene);
    let sources = std::iter::once(&prefog).chain(&levels).map(source).collect();
    let group = |pipeline: &wgpu::ComputePipeline, index, entries: &[wgpu::BindGroupEntry]| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("meter"),
            layout: &pipeline.get_bind_group_layout(index),
            entries,
        })
    };
    let settings = wgpu::BindGroupEntry { binding: 4, resource: meter_settings.as_entire_binding() };
    let bins = wgpu::BindGroupEntry { binding: 5, resource: histogram.as_entire_binding() };
    let meter = [
        histogram_groups(device, binning, sampler, [&prefog, depth, clouds], meter_settings, histogram),
        [
            group(
                metering,
                0,
                &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&prefog) }],
            ),
            group(
                metering,
                1,
                &[wgpu::BindGroupEntry { binding: 3, resource: exposure.as_entire_binding() }, settings, bins],
            ),
        ],
    ];
    use wgpu::BindingResource::TextureView;
    // Explicit bindings (`gpu_util::bind_group` numbers by position, and the volume's map sits at 7 past the
    // grade's 5, the meter's clouds' 6 being another pipeline's).
    let composite = volume.each_ref().map(|volume| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post bloom"),
            layout: composite_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: TextureView(&levels[0]) },
                wgpu::BindGroupEntry { binding: 1, resource: exposure.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: TextureView(depth) },
                wgpu::BindGroupEntry { binding: 4, resource: meter_settings.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: TextureView(grade) },
                wgpu::BindGroupEntry { binding: 7, resource: TextureView(volume) },
            ],
        })
    });
    let glare = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("post glare"),
        layout: glare_layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 1, resource: exposure.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: TextureView(depth) },
            wgpu::BindGroupEntry { binding: 4, resource: meter_settings.as_entire_binding() },
        ],
    });
    (scene, Targets { prefog, scene_source, levels, sources, composite, glare, meter })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn heavy_rain_draws_darker_and_a_heavy_cloud_more_saturated() {
        use crate::atmosphere::Atmosphere;
        let of = |section: &str| conditions(&Atmosphere { section: Some(section.into()), ..Atmosphere::default() });
        let clear = of("54E_crisp_clear");
        assert_eq!(clear, Conditions { pre_exposure: DAY_PRE_EXPOSURE, exposure: 1.0, saturation: SATURATION });
        let heavy = of("54O_E_heavyrain_heavycloud");
        assert_eq!((heavy.exposure, heavy.saturation), (1.0 - WET_EXPOSURE, SATURATION * (1.0 + OVERCAST_SATURATION)));
        assert_eq!(of("54O_E_lightrain_heavycloud").exposure, 1.0 - WET_EXPOSURE / 2.0);
        // The fog sections are not darkened, nor the dry overcast.
        assert_eq!(of("54O_E_lightfog_heavycloud").exposure, 1.0);
        assert_eq!(of("54O_E_norain_lightcloud").exposure, 1.0);
    }

    #[test]
    fn an_overcast_day_is_half_a_stop_down_with_its_rain_and_none_at_night() {
        use crate::atmosphere::Atmosphere;
        assert_eq!([1.0, 0.75, 0.5, 0.2].map(daylight), [1.0, 0.5, 0.0, 0.0]);
        let of = |section: &str| Atmosphere { section: Some(section.into()), ..Atmosphere::default() };
        assert_eq!(cloud_stops(&of("54O_E_norain_heavycloud"), 1.0), CLOUD_EXPOSURE);
        assert_eq!(cloud_stops(&of("54O_E_norain_heavycloud"), 0.0), 0.0);
        assert_eq!(cloud_stops(&of("54E_crisp_clear"), 1.0), 0.0);
        let rain = of("54O_E_heavyrain_heavycloud");
        let all = cloud_stops(&rain, 1.0) - conditions(&rain).exposure.log2();
        assert!((all - CLOUD_EXPOSURE).abs() < 1e-6);
    }

    #[test]
    fn the_cabin_reaches_two_metres_ahead_whatever_the_look() {
        let eye = Vec3::new(10.0, 2.0, -5.0);
        let forward = Vec3::new(0.3, -0.2, 1.0).normalize();
        let view_projection =
            crate::coords::perspective(1.2, 16.0 / 9.0, 0.1) * crate::coords::view_matrix(eye, forward);
        let depth = |p: Vec3| {
            let clip = view_projection * p.extend(1.0);
            clip.z / clip.w
        };
        let [at, car] = cabin_depths(view_projection);
        assert!((at - depth(eye + forward * CABIN_REACH)).abs() < 1e-5);
        // Reversed: the cabin is nearer, so deeper.
        assert!(depth(eye + forward * 1.0) > at && depth(eye + forward * 5.0) < at);
        assert!((car - depth(eye + forward * CAR_REACH)).abs() < 1e-5 && car < at);
    }
}

#[cfg(test)]
crate::shader_check::wgsl_layout!(
    the_meter_keeps_the_shaders_layout,
    SHADER,
    "Meter",
    Meter { step, snap, cabin_depth, pre_exposure, exposure, fixed, inverse, clouds, to_sun, eye }
);
