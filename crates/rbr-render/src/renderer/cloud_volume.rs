//! The volumetric clouds (ours, `cloud_volume.wgsl`): their noise made once (`cloud_noise.wgsl`); the clouds stand
//! still, so they are marched once into a panorama of the upper sky about a point (the anchor, the eye when it was
//! marched) and a small dome for the reflections, which the sky's draw lays over the sky (`fs_sky`), and marched
//! again only when what they show changes ([`Key`]) or the eye has gone [`MOVE`] or [`RISE`] from the anchor: then
//! into the other panorama, a band of rows a frame, faded in over [`FADE`] frames. The shadow map is drawn again only when the eye leaves its middle.

use super::pipelines::{texture_entry, TEXTURE};
use super::Context;
use crate::atmosphere::{Atmosphere, Clouds};
use crate::gpu_util::{self, FILTERING, UNIFORM};
use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use std::cell::Cell;

pub mod survey;

const NOISE: &str = include_str!("../cloud_noise.wgsl");
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_cloud_noise_shader_builds, NOISE);

const SHAPE_SIZE: u32 = 128;
const DETAIL_SIZE: u32 = 32;
const WEATHER_SIZE: u32 = 512;
/// The shadow map's side, texels, and reach, metres: the ground around the eye whose cloud shadows matter
/// (`fs_cloud_shadow`, `volume_shadow` in `volume_shadow.wgsl`).
pub(super) const SHADOW_SIZE: u32 = 512;
pub(super) const SHADOW_REACH: f32 = 8192.0;
/// How far the eye goes from the shadow map's middle before it is drawn again, metres: the map holds the shadows
/// [`SHADOW_REACH`] / 2 each side, past the farthest ground a view shows in sun.
const SHADOW_MOVE: f32 = 1000.0;
const SHADOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// The panorama's side, texels: the main view's clouds over the upper hemisphere (`cloud_dome_uv`), about 23 texels a
/// degree at the horizon and 30 overhead, as the half-size march they replace at 4K (`fs_cloud_dome`).
const PANORAMA_SIZE: u32 = 2048;
/// The dome's side, texels: the clouds over the upper hemisphere for the reflections and mirrors.
const DOME_SIZE: u32 = 256;
/// The panorama is marched again in this many bands of rows, one a frame.
const BANDS: u32 = 16;
/// How far the eye goes from the anchor before the clouds are marched again, metres: across, and up or down. A cloud
/// a kilometre up overhead shifts by 45 degrees over the first; the change fades over [`FADE`] frames.
const MOVE: f32 = 1000.0;
const RISE: f32 = 100.0;
const FADE: u32 = 60;
/// The weather map's side, metres: twice the farthest cloud marched (`VOLUME_REACH` in `cloud_volume.wgsl`).
const WEATHER_REACH: f32 = 120_000.0;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const WEATHER_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Params {
    eye: [f32; 4],
    weather: [f32; 4],
    layer: [f32; 4],
    shape: [f32; 4],
    shadow: [f32; 4],
}

/// The sky's own clouds (ours), from a hash of the section and the cover chosen over it, so that each stage and weather
/// has its own: the wind's direction (a unit vector over the stage's x and z), which the cirrus' streaks and the dimpled
/// sheet's rolls lie along, and where their field starts (units of the layer, `cloud_at` in `cloud_volume.wgsl`). The
/// clouds stand still (user decision 2026-12-03).
pub(super) fn field(a: &Atmosphere) -> ([f32; 2], [f32; 2]) {
    let key = format!("{}/{:?}", a.section.as_deref().unwrap_or(""), a.clouds);
    let hash = key.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    let angle = (hash & 0xffff) as f32 / 65536.0 * std::f32::consts::TAU;
    let start = [((hash >> 16) & 0xff) as f32 * 7.3, (hash >> 24) as f32 * 7.3];
    ([angle.cos(), angle.sin()], start)
}

/// The clouds' layer by the sky's cover (ours): its base over the eye and thickness (metres), the cirrus' cover and
/// the overcast deck's light (`cloud_params.layer`), and the shapes' tile (metres) and lowest and highest tops
/// (`cloud_params.shape`). A clear sky has small fair-weather cumulus (none when chosen, `Atmosphere::cloud_layer`)
/// under a veil of cirrus; a partly cloudy one cumulus, the thickest towering; a dimpled sky (`Clouds::Dimpled`) a few
/// low cumulus under a thin layer of small cells (`dimpled`, `shape.w`); broken cloud (`Clouds::Broken`, the section's
/// `lightcloud` rows: cover over 0.45) a lower, flatter stratocumulus; an overcast sky a closed deck, lower, thicker and
/// darker as it rains.
fn layer(a: &Atmosphere) -> ([f32; 4], [f32; 4]) {
    let rain = a.precipitation();
    let cover = a.cloud_cover();
    if a.clouds == Some(Clouds::Dimpled) && !a.overcast() {
        ([1300.0, 900.0, 0.35, 1.0], [1700.0, 0.25, 0.7, 1.0])
    } else if a.overcast() {
        ([900.0 - 400.0 * rain, 1200.0 + 600.0 * rain, 0.0, 1.0 - 0.45 * rain], [2000.0, 0.5, 1.0, 0.0])
    } else if cover <= 0.2 {
        ([1200.0, 1000.0, 0.8, 1.0], [1600.0, 0.2, 0.7, 0.0])
    } else if cover <= 0.45 {
        ([1400.0, 2200.0, 0.4, 1.0], [2500.0, 0.3, 1.0, 0.0])
    } else {
        ([1100.0, 800.0, 0.15, 1.0], [2500.0, 0.55, 1.0, 0.0])
    }
}

/// The height over the eye the volumetric clouds' shadows fall from (`cloud_shadow` in `cloud_volume.wgsl`): low in the
/// layer, where most of a cloud is.
pub(super) fn shadow_height(a: &Atmosphere) -> f32 {
    let (layer, _) = layer(a);
    layer[0] + 0.3 * layer[1]
}

/// The shadow map's parameters about `eye` with the clouds marched from a point `height` up: its corner's stage x
/// and z snapped to its texels, its side in metres, and the height it is worked out at. Another pass (the volume's)
/// and the metering read the same map by these.
fn shadow_params(eye: Vec3, height: f32) -> [f32; 4] {
    let texel = SHADOW_REACH / SHADOW_SIZE as f32;
    let corner = ((Vec2::new(eye.x, eye.z) - SHADOW_REACH * 0.5) / texel).floor() * texel;
    [corner.x, corner.y, SHADOW_REACH, height]
}

/// The shadow map's target and its sampler ([`SHADOW_FORMAT`]): each texel the sun's transmittance through the volume
/// (`fs_cloud_shadow`). Made before the frame's bind groups, which read it (`binding` 19 and 20 in `shader.wgsl`);
/// the volume draws into it (`CloudVolume::draw`). Never read without the volume (`cloud_shadow` in
/// `cloud_volume.wgsl`).
pub(super) fn shadow_target(device: &wgpu::Device) -> (wgpu::TextureView, wgpu::Sampler) {
    let view = texture(device, SHADOW_FORMAT, (SHADOW_SIZE, SHADOW_SIZE));
    let sampler = gpu_util::linear_clamp(device, "cloud shadow");
    (view, sampler)
}

pub(super) struct CloudVolume {
    /// The sky draw's group 1 layout, and the group bound without the clouds (a texel that leaves the sky as it is).
    sky_layout: wgpu::BindGroupLayout,
    placeholder: wgpu::BindGroup,
    /// The shadow map's target, for the frame's bind groups and another pass (the volume's).
    shadow_view: wgpu::TextureView,
    passes: Option<Passes>,
}

struct Passes {
    march: wgpu::RenderPipeline,
    weather_pass: wgpu::RenderPipeline,
    shadow_pass: wgpu::RenderPipeline,
    /// The shadow map's pass's group 0: the frame's uniform buffer alone (`Passes::new`).
    shadow_frame: wgpu::BindGroup,
    resources: Resources,
    /// The weather pass's group 2 (the parameters), the march's, and both passes' empty group 1.
    params_group: wgpu::BindGroup,
    march_group: wgpu::BindGroup,
    empty: wgpu::BindGroup,
    /// Two panoramas and two domes: the shown one and the one marched next (or faded from).
    panoramas: [wgpu::TextureView; 2],
    domes: [wgpu::TextureView; 2],
    /// The sky's group with each panorama in front.
    sky: [wgpu::BindGroup; 2],
    cache: Cell<Option<Cache>>,
    /// What [`CloudVolume::update`] found due for [`CloudVolume::draw`].
    due: Cell<Due>,
}

/// The passes due this frame: the whole march into a panorama, a band of the next one, the shadow map.
#[derive(Clone, Copy, Default)]
struct Due {
    all: Option<usize>,
    band: Option<(usize, u32)>,
    shadow: bool,
}

/// What the march reads besides the frame's light and its parameters, whose change marches the clouds again: the
/// sun's direction, the cover, the layer's and shapes' parameters ([`layer`]) and the day's sun and sky light.
type Key = [f32; 20];

/// What the panoramas hold.
#[derive(Clone, Copy)]
struct Cache {
    key: Key,
    /// The front panorama's anchor, and the ground height the layer's base is over ([`layer`]; the first anchor's,
    /// so the layer and its shadows stay put in the world as the eye climbs or falls, until it climbs half the base).
    anchor: Vec3,
    ground: f32,
    front: usize,
    /// The panorama being marched into the back one: its anchor and ground, and its next band.
    next: Option<(Vec3, f32, u32)>,
    /// Frames left of the fade from the back panorama to the front one.
    fade: u32,
    /// The shadow map's parameters as drawn ([`shadow_params`]), zero before.
    shadow: [f32; 4],
}

/// What the march reads besides the frame and the parameters.
struct Resources {
    shape: wgpu::TextureView,
    detail: wgpu::TextureView,
    weather: wgpu::TextureView,
    sampler: wgpu::Sampler,
    params: wgpu::Buffer,
}

impl CloudVolume {
    /// The clouds for `context`. `shadow` is the shadow map's target
    /// ([`shadow_target`]), which the volume draws into and the frame's bind groups read.
    pub(super) fn new(
        context: &Context,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
        frame_uniform: &wgpu::Buffer,
        shadow_view: wgpu::TextureView,
    ) -> CloudVolume {
        let device = &context.device;
        let sky_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cloud image"),
            entries: &[7, 8, 11, 12].map(|binding| texture_entry(binding, TEXTURE)),
        });
        let clear = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("no clouds"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        // Nothing over the sky, all of it showing (alpha 1, as half floats).
        let texel: [u16; 4] = [0, 0, 0, 0x3c00];
        queue.write_texture(
            clear.as_image_copy(),
            bytemuck::cast_slice(&texel),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8), rows_per_image: None },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        let clear = clear.create_view(&Default::default());
        let placeholder = sky_group(device, &sky_layout, [&clear; 4]);
        let passes = Some(Passes::new(context, queue, frame_layout, frame_uniform, &sky_layout));
        CloudVolume { sky_layout, placeholder, shadow_view, passes }
    }

    /// The shadow map's target: another pass (the volume's) binds it in its own group (with a sampler of its
    /// own) and reads the map by [`CloudVolume::shadow_params`] (`volume_shadow` in `volume_shadow.wgsl`).
    pub(crate) fn shadow_map(&self) -> &wgpu::TextureView {
        &self.shadow_view
    }

    /// The shadow map's parameters as drawn ([`shadow_params`]); zero before it is (all sunlit).
    pub(super) fn shadow_params(&self) -> [f32; 4] {
        self.cache().map_or([0.0; 4], |c| c.shadow)
    }

    pub(super) fn sky_layout(&self) -> &wgpu::BindGroupLayout {
        &self.sky_layout
    }

    pub(super) fn on(&self) -> bool {
        self.passes.is_some()
    }

    fn cache(&self) -> Option<Cache> {
        self.passes.as_ref().and_then(|p| p.cache.get())
    }

    /// Whether the clouds have been marched into the panorama and dome (empty before).
    pub(super) fn marched(&self) -> bool {
        self.cache().is_some()
    }

    /// The share of the panorama faded from still showing (`frame.clouds.y`).
    pub(super) fn fade(&self) -> f32 {
        self.cache().map_or(0.0, |c| c.fade as f32 / FADE as f32)
    }

    /// The sky draw's group 1: the front panorama and dome, and the ones faded from.
    pub(super) fn sky_group(&self) -> &wgpu::BindGroup {
        self.passes.as_ref().map_or(&self.placeholder, |p| &p.sky[p.cache.get().map_or(0, |c| c.front)])
    }

    /// Works out what of the clouds of `atmosphere` under the day's light `day` (its sun and sky, `frame.day_sun`,
    /// `day_sky`) is due for the eye at `eye`, for [`CloudVolume::draw`]: all of them the first time and when `day` or
    /// the clouds change, a band of the next panorama a frame once the eye has gone far from the anchor; and the
    /// shadow map when the eye leaves its middle. Before the frame's uniforms, which carry the shadow map's parameters
    /// ([`CloudVolume::shadow_params`]) as it will be drawn.
    pub(super) fn update(&self, queue: &wgpu::Queue, atmosphere: &Atmosphere, day: [[f32; 4]; 2], eye: Vec3) {
        let Some(p) = &self.passes else { return };
        let (layer, shape) = layer(atmosphere);
        let sun = atmosphere.sun_direction;
        let mut key = [0.0; 20];
        key[..12].copy_from_slice(&[[sun.x, sun.y, sun.z, atmosphere.cloud_layer()], layer, shape].concat());
        key[12..].copy_from_slice(&[day[0], day[1]].concat());
        let fresh = !p.cache.get().is_some_and(|c| c.key == key);
        let mut cache = match p.cache.get() {
            Some(cache) if !fresh => cache,
            _ => Cache { key, anchor: eye, ground: eye.y, front: 0, next: None, fade: 0, shadow: [0.0; 4] },
        };
        cache.fade = cache.fade.saturating_sub(1);
        let far = Vec2::new(eye.x - cache.anchor.x, eye.z - cache.anchor.z).length() > MOVE
            || (eye.y - cache.anchor.y).abs() > RISE;
        if cache.next.is_none() && cache.fade == 0 && far {
            // The layer stays over the first anchor's ground until the eye climbs half its base.
            let ground = if eye.y - cache.ground > 0.5 * layer[0] { eye.y } else { cache.ground };
            cache.next = Some((eye, ground, 0));
        }
        // The parameters of the panorama marched this frame (the next one, else the front one), which the shadow map
        // also reads: the layer's base over the anchor, the weather map about it.
        let (anchor, ground) = cache.next.map_or((cache.anchor, cache.ground), |(anchor, ground, _)| (anchor, ground));
        let texel = WEATHER_REACH / WEATHER_SIZE as f32;
        let corner = ((Vec2::new(anchor.x, anchor.z) - WEATHER_REACH * 0.5) / texel).floor() * texel;
        let params = Params {
            eye: anchor.extend(0.0).to_array(),
            weather: [corner.x, corner.y, WEATHER_REACH, 0.0],
            layer: [layer[0] - (anchor.y - ground), layer[1], layer[2], layer[3]],
            shape,
            shadow: shadow_params(eye, anchor.y),
        };
        queue.write_buffer(&p.resources.params, 0, bytemuck::bytes_of(&params));
        let mut due = Due { all: fresh.then_some(cache.front), band: None, shadow: false };
        if let Some((anchor, ground, band)) = cache.next {
            due.band = Some((1 - cache.front, band));
            cache.next = (band + 1 < BANDS).then_some((anchor, ground, band + 1));
            if cache.next.is_none() {
                (cache.front, cache.anchor, cache.ground, cache.fade) = (1 - cache.front, anchor, ground, FADE);
            }
        }
        // The shadow map holds the sun's transmittance through the volume: only with the sun out (as `cloud_shadow`
        // reads it, `frame.sun.w` and the sun above the horizon), else the stale map stays unread.
        let sunny = !atmosphere.night && !atmosphere.overcast() && -sun.y > 0.05;
        let middle = Vec2::new(cache.shadow[0], cache.shadow[1]) + SHADOW_REACH * 0.5;
        let moved = middle.distance(Vec2::new(eye.x, eye.z)) > SHADOW_MOVE;
        if sunny && (fresh || cache.shadow[2] == 0.0 || moved) {
            due.shadow = true;
            cache.shadow = params.shadow;
        }
        p.cache.set(Some(cache));
        p.due.set(due);
    }

    /// Forgets the panoramas: the next [`CloudVolume::update`] marches them whole about its eye, as a first frame does.
    pub(super) fn restart(&self) {
        if let Some(p) = &self.passes {
            p.cache.set(None);
        }
    }

    /// Draws what [`CloudVolume::update`] found due. `frame` is the frame's group 0.
    pub(super) fn draw(&self, encoder: &mut wgpu::CommandEncoder, frame: &wgpu::BindGroup) {
        let Some(p) = &self.passes else { return };
        let due = p.due.take();
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let groups = [frame, &p.empty, &p.march_group];
        // The weather map and the dome, then the panorama's rows of `band` (all of them without one), into `back`.
        let march = |encoder: &mut wgpu::CommandEncoder, back: usize, band: Option<u32>| {
            if band.is_none_or(|band| band == 0) {
                let weather = [frame, &p.empty, &p.params_group];
                gpu_util::full_screen_pass(
                    encoder,
                    "cloud weather",
                    &p.resources.weather,
                    clear,
                    &p.weather_pass,
                    &weather,
                );
                gpu_util::full_screen_pass(encoder, "cloud dome", &p.domes[back], clear, &p.march, &groups);
            }
            let (first, rows) =
                band.map_or((0, PANORAMA_SIZE), |band| (band * PANORAMA_SIZE / BANDS, PANORAMA_SIZE / BANDS));
            let mut pass = gpu_util::colour_pass(encoder, "cloud panorama", &p.panoramas[back], wgpu::LoadOp::Load);
            pass.set_pipeline(&p.march);
            for (index, group) in groups.into_iter().enumerate() {
                pass.set_bind_group(index as u32, group, &[]);
            }
            pass.set_scissor_rect(0, first, PANORAMA_SIZE, rows);
            pass.draw(0..3, 0..1);
        };
        if let Some(front) = due.all {
            march(encoder, front, None);
        }
        if let Some((back, band)) = due.band {
            march(encoder, back, Some(band));
        }
        if due.shadow {
            let groups = [&p.shadow_frame, &p.empty, &p.march_group];
            gpu_util::full_screen_pass(encoder, "cloud shadow", &self.shadow_view, clear, &p.shadow_pass, &groups);
        }
    }
}
impl Passes {
    fn new(
        context: &Context,
        queue: &wgpu::Queue,
        frame_layout: &wgpu::BindGroupLayout,
        frame_uniform: &wgpu::Buffer,
        sky_layout: &wgpu::BindGroupLayout,
    ) -> Passes {
        let device = &context.device;
        let [shape, detail] = [(SHAPE_SIZE, 0), (DETAIL_SIZE, 1)].map(|(side, kind)| noise(device, queue, side, kind));
        let resources = Resources {
            shape,
            detail,
            weather: texture(device, WEATHER_FORMAT, (WEATHER_SIZE, WEATHER_SIZE)),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("clouds"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                address_mode_w: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            params: gpu_util::uniform_buffer(device, "clouds", size_of::<Params>()),
        };
        let volume = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D3,
            multisampled: false,
        };
        let march_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cloud march"),
            entries: &[
                texture_entry(5, volume),
                texture_entry(6, volume),
                texture_entry(7, TEXTURE),
                texture_entry(9, UNIFORM),
                texture_entry(10, FILTERING),
            ],
        });
        let params_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cloud weather"),
            entries: &[texture_entry(9, UNIFORM)],
        });
        let empty_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("clouds"), entries: &[] });
        let pipeline =
            |first: &wgpu::BindGroupLayout, group: &wgpu::BindGroupLayout, entry: &str, format: wgpu::TextureFormat| {
                let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(entry),
                    bind_group_layouts: &[Some(first), Some(&empty_layout), Some(group)],
                    immediate_size: 0,
                });
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(entry),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &context.shader,
                        entry_point: Some("vs_sky"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &context.shader,
                        entry_point: Some(entry),
                        compilation_options: wgpu::PipelineCompilationOptions {
                            constants: &[("LOW_DETAIL", context.low_detail)],
                            ..Default::default()
                        },
                        targets: &[Some(format.into())],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let march = pipeline(frame_layout, &march_layout, "fs_cloud_dome", FORMAT);
        let weather_pass = pipeline(frame_layout, &params_layout, "fs_cloud_weather", WEATHER_FORMAT);
        // The shadow map's pass writes the map, which the frame's group 0 also reads (`binding` 19): its group 0
        // holds the frame's uniform buffer alone, so that the pass never reads and writes the same texture.
        let shadow_first = gpu_util::layout(device, "cloud shadow frame", &[UNIFORM]);
        let shadow_pass = pipeline(&shadow_first, &march_layout, "fs_cloud_shadow", SHADOW_FORMAT);
        let shadow_frame =
            gpu_util::bind_group(device, "cloud shadow frame", &shadow_first, &[frame_uniform.as_entire_binding()]);
        let params_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud weather"),
            layout: &params_layout,
            entries: &[wgpu::BindGroupEntry { binding: 9, resource: resources.params.as_entire_binding() }],
        });
        let empty = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("clouds"),
            layout: &empty_layout,
            entries: &[],
        });
        let view = wgpu::BindingResource::TextureView;
        let march_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud march"),
            layout: &march_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 5, resource: view(&resources.shape) },
                wgpu::BindGroupEntry { binding: 6, resource: view(&resources.detail) },
                wgpu::BindGroupEntry { binding: 7, resource: view(&resources.weather) },
                wgpu::BindGroupEntry { binding: 9, resource: resources.params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::Sampler(&resources.sampler) },
            ],
        });
        let panoramas = [(); 2].map(|_| texture(device, FORMAT, (PANORAMA_SIZE, PANORAMA_SIZE)));
        let domes = [(); 2].map(|_| texture(device, FORMAT, (DOME_SIZE, DOME_SIZE)));
        let sky =
            [0, 1].map(|k| sky_group(device, sky_layout, [&panoramas[k], &domes[k], &panoramas[1 - k], &domes[1 - k]]));
        Passes {
            march,
            weather_pass,
            shadow_pass,
            shadow_frame,
            resources,
            params_group,
            march_group,
            empty,
            panoramas,
            domes,
            sky,
            cache: Cell::new(None),
            due: Cell::new(Due::default()),
        }
    }
}

/// The sky's group 1: the front panorama and dome, then the ones faded from (`cloud_volume_over`, `cloud_dome_over`).
fn sky_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, views: [&wgpu::TextureView; 4]) -> wgpu::BindGroup {
    let entries: Vec<_> = [7, 8, 11, 12]
        .into_iter()
        .zip(views)
        .map(|(binding, view)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("cloud image"), layout, entries: &entries })
}

fn texture(device: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32)) -> wgpu::TextureView {
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    gpu_util::target(device, "clouds", size, format, usage)
}

/// A tiling noise texture `side` texels across (`cs_cloud_noise`): the shape's (`kind` 0) or the detail's (1).
fn noise(device: &wgpu::Device, queue: &wgpu::Queue, side: u32, kind: u32) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("cloud noise"),
        size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: side },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let module = gpu_util::shader(device, "cloud noise", NOISE);
    let pipeline = gpu_util::compute_pipeline(device, "cloud noise", &module, "cs_cloud_noise");
    let params = wgpu::util::DeviceExt::create_buffer_init(
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("cloud noise"),
            contents: bytemuck::cast_slice(&[side, kind, 0, 0]),
            usage: wgpu::BufferUsages::UNIFORM,
        },
    );
    let group = gpu_util::bind_group(
        device,
        "cloud noise",
        &pipeline.get_bind_group_layout(0),
        &[params.as_entire_binding(), wgpu::BindingResource::TextureView(&view)],
    );
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(side.div_ceil(4), side.div_ceil(4), side.div_ceil(4));
    }
    queue.submit([encoder.finish()]);
    view
}

#[cfg(test)]
crate::shader_check::wgsl_layout!(
    the_cloud_params_keeps_the_shaders_layout,
    crate::renderer::SHADER,
    "CloudParams",
    Params { eye, weather, layer, shape, shadow }
);
