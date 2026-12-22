//! Building a [`Renderer`]: uploading the stage and making its pipelines and bind groups.

use super::enhance::{AntiAliasing, CockpitLighting, Detail, Enhance, ReflectionScale};
use super::gpu::Gpu;
use super::meshes::mesh_bounds;
use super::meshes::{transformed_vertices, GpuDraw, GpuMesh, InteractiveGpu, Packing};
use super::pipelines::{cutout, layouts, prepassed, Context, DrawPass, PipelineKey, Pool, VERTEX_ENTRY};
use super::placed as placed_gpu;
use super::reflection::{paint_reflects, reflects, Reflection, ScreenReflection};
use super::shadows::shadow_map;
use super::sun_mask::SunMask;
use super::textures::dds_texture;
use super::textures::{bind_group, bind_key, depth_view, solid_texture, Glow, GlowKind, Samplers, Views, CLEAR, WHITE};
use super::uniforms::{frame_index, FrameBinding, FrameUniform};
use super::uniforms::{LampUniform, MAX_LAMPS};
use super::Renderer;
use super::SHADER;
use super::{
    bounce, cloud_volume, meshes, mirrors, motion, occlusion, occlusion_cull, probes, reflection, shadows, skinning,
};
use crate::dials;
use crate::effects::Effects;
use crate::foliage;
use crate::gpu_util;
use crate::parallel::in_parallel;
use crate::post::{Post, SCENE_FORMAT};
use crate::puddles;
use crate::skylight::SkyLight;
use crate::stage::{Draw, Image, Layer, Mesh, Stage, Weather};
use crate::start_board::{self, StartBoard, StartLamp};
use crate::sun::{self, SunShadow};
use crate::terrain_detail;
use crate::uploads::Uploads;
use glam::{Mat4, Vec3};
use rbr_formats::dds::{self};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

impl Renderer {
    /// Uploads `stage` and builds the pipelines and bind groups its draws use, for colour targets of
    /// `format`, with the additions in `enhance`.
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat, stage: &Stage, enhance: Enhance) -> Renderer {
        Renderer::with_progress(gpu, format, stage, enhance, &mut |_| {})
    }

    /// [`Renderer::new`], telling `progress` the share of the stage's meshes made so far, 0 to 1: they take most of
    /// the time (3.2 s of 3.3 s on Semetin, M3 Pro).
    pub fn with_progress(
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        stage: &Stage,
        enhance: Enhance,
        progress: &mut dyn FnMut(f32),
    ) -> Renderer {
        let device = gpu.device.clone();
        let queue = gpu.queue.clone();
        let output_format = format;
        let format = SCENE_FORMAT;

        let [frame_layout, shadow_layout, texture_layout] = layouts(&device);
        let car_shadow_size = shadows::shadow_size(enhance.detail);
        let (shadow_view, shadow_layers, shadow_sampler) = shadow_map(&device, car_shadow_size);

        let quality = sun::Quality::of(&enhance);
        let sun = SunShadow::new(&device, &texture_layout, quality);
        let sun_range = shadows::ShadowRange::sun(&device, &queue, &sun.view, quality);
        let sun_view = sun.view.clone();
        let taa = enhance.anti_aliasing == AntiAliasing::Taa;
        let surroundings_side = reflection::surroundings_side(enhance.reflection_scale);
        let reflection = Reflection::new(&device, format, reflection::REFLECTION_SIZE);
        let surroundings = Reflection::new(&device, format, surroundings_side);
        let probes = probes::Probes::new(&device, format, &stage.driveline, surroundings_side);
        let skylight = SkyLight::new(&device);
        let cube_view = |cube: &Reflection| {
            cube.cube.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::Cube),
                ..Default::default()
            })
        };
        let (reflection_view, surroundings_view) = (cube_view(&reflection), cube_view(&surroundings));
        let reflection_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("car reflection"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let mirrors = mirrors::Mirrors::new(
            &device,
            format,
            (enhance.mirrors, enhance.reflection_rate, enhance.reflection_scale),
        );
        let ground_light = bounce::Ground::new(&device, stage);
        let world_box = (stage.meshes.iter().flat_map(|m| &m.vertices))
            .map(|v| Vec3::from(v.position))
            .filter(|&p| crate::coords::on_stage(p))
            .fold(None, |b: Option<(Vec3, Vec3)>, p| Some(b.map_or((p, p), |(low, high)| (low.min(p), high.max(p)))));
        let shadow_range = shadows::ShadowRange::new(&device, &shadow_view, car_shadow_size);
        let car_ground_view = super::car_ground::target(&device);
        let cabin_lights_view = super::cabin_lights::target(&device);
        // The volumetric clouds' shadow map ([`cloud_volume::shadow_target`]), read by every draw.
        let (cloud_shadow_view, cloud_shadow_sampler) = cloud_volume::shadow_target(&device);
        // The instanced models' records and crowns are bound with the frame.
        let placed_storage = placed_gpu::Storage::new(&device, &stage.placed);
        // The road surfaces' relief tiles ([`crate::relief`]).
        let relief = crate::relief::texture(&device, &queue);
        let frames = [(); 3].map(|_| {
            let buffer = gpu_util::uniform_buffer(&device, "frame", size_of::<FrameUniform>());
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("frame"),
                layout: &frame_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&shadow_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&shadow_sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&reflection_view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&reflection_sampler) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&sun_view) },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::TextureView(&skylight.sky_view),
                    },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&skylight.aerial) },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: wgpu::BindingResource::TextureView(&skylight.cube_view),
                    },
                    wgpu::BindGroupEntry { binding: 10, resource: skylight.light.as_entire_binding() },
                    wgpu::BindGroupEntry {
                        binding: 11,
                        resource: wgpu::BindingResource::TextureView(&surroundings_view),
                    },
                    wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(&mirrors.view) },
                    wgpu::BindGroupEntry { binding: 13, resource: mirrors.uniform.as_entire_binding() },
                    wgpu::BindGroupEntry {
                        binding: 14,
                        resource: wgpu::BindingResource::TextureView(&ground_light.view),
                    },
                    wgpu::BindGroupEntry { binding: 15, resource: ground_light.cells.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 16, resource: wgpu::BindingResource::TextureView(&probes.view) },
                    wgpu::BindGroupEntry { binding: 17, resource: probes.buffer.as_entire_binding() },
                    wgpu::BindGroupEntry {
                        binding: 18,
                        resource: wgpu::BindingResource::TextureView(&shadow_range.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 19,
                        resource: wgpu::BindingResource::TextureView(&cloud_shadow_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 20,
                        resource: wgpu::BindingResource::Sampler(&cloud_shadow_sampler),
                    },
                    wgpu::BindGroupEntry { binding: 21, resource: placed_storage.records.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 22, resource: placed_storage.crowns.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 23, resource: wgpu::BindingResource::TextureView(&relief) },
                    wgpu::BindGroupEntry {
                        binding: 24,
                        resource: wgpu::BindingResource::TextureView(&car_ground_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 25,
                        resource: wgpu::BindingResource::TextureView(&cabin_lights_view),
                    },
                ],
            });
            FrameBinding { buffer, bind_group }
        });
        let scene_args = super::meshes::scene_args(&device);
        let shadow_frame =
            gpu_util::bind_group(&device, "shadow frame", &shadow_layout, &[frames[0].buffer.as_entire_binding()]);

        let samplers = Samplers::new(&device, 16);
        let mut dial_targets = BTreeMap::new();
        let mut dial_bases: Vec<(&str, &[u8], wgpu::TextureView)> = Vec::new();
        let mut glows = BTreeMap::new();
        // `RERBR_NO_TERRAIN_DETAIL` leaves the terrain detail out (A/B timing; `terrain_detail`). Its windows over the
        // machine's threads: one after another they took 0.5 s of the load on 580.
        let detail = if std::env::var_os("RERBR_NO_TERRAIN_DETAIL").is_none() {
            let dds: Vec<_> = (stage.textures.iter())
                .filter_map(|(&key, texture)| match texture.image.as_ref()? {
                    Image::Dds(bytes) => Some((key, bytes)),
                    _ => None,
                })
                .collect();
            let windows =
                in_parallel(&dds, |&(key, bytes)| Some((key, terrain_detail::window(&dds::parse(bytes).ok()?)?)));
            windows.into_iter().flatten().collect()
        } else {
            BTreeMap::new()
        };
        rbr_btb::phases::mark("gpu: setup, probes alloc, terrain detail windows");
        let mut views = Views {
            loaded: stage
                .textures
                .iter()
                .filter_map(|(&key, texture)| {
                    let lit = |bytes: &[u8], kind| {
                        let mask = dds::parse(bytes).ok()?;
                        // DXT1 has no alpha to read (its texels are opaque).
                        let view = dds_texture(&device, &queue, &mask).create_view(&Default::default());
                        Some(Glow { view, alpha: mask.format != dds::Format::Dxt1, kind, tint: None })
                    };
                    let texture = match texture.image.as_ref()? {
                        Image::Dds(bytes) => {
                            if let Some(glow) = texture.glow.as_deref().and_then(|b| lit(b, GlowKind::Dial)) {
                                glows.insert(key, Glow { tint: stage.backlight, ..glow });
                            }
                            dds_texture(&device, &queue, &dds::parse(bytes).ok()?)
                        }
                        Image::Solid(texel) => solid_texture(&device, &queue, *texel),
                        Image::Dial { base, glow, display, .. } => {
                            let kind = if *display { GlowKind::Display } else { GlowKind::Dial };
                            if let Some(glow) = glow.as_deref().and_then(|b| lit(b, kind)) {
                                glows.insert(key, glow);
                            }
                            // The textures of one file with one base (a face's, each drawn the same) share a target,
                            // drawn on by the first.
                            let shared = (dial_bases.iter()).find(|(r, b, _)| *r == texture.request && *b == base);
                            if let Some((_, _, view)) = shared {
                                return Some((key, view.clone()));
                            }
                            let target =
                                dials::gpu::Target::new(&device, dds_texture(&device, &queue, &dds::parse(base).ok()?));
                            let view = target.view();
                            dial_bases.push((&texture.request, base, view.clone()));
                            dial_targets.insert(key, target);
                            return Some((key, view));
                        }
                    };
                    Some((key, texture.create_view(&Default::default())))
                })
                .collect(),
            white: solid_texture(&device, &queue, WHITE).create_view(&Default::default()),
            clear: solid_texture(&device, &queue, CLEAR).create_view(&Default::default()),
            glows,
            detail,
            banks: terrain_detail::bank_shares(&stage.meshes),
            grains: stage.relief_grains.clone(),
            cuts: crate::sun_cut::masks(stage)
                .iter()
                .map(|(&texture, mask)| (texture, mask.texture(&device, &queue).create_view(&Default::default())))
                .collect(),
        };
        rbr_btb::phases::mark("gpu: texture parse + upload");
        let start_board = stage.start_board().and_then(|texture| {
            let Some(Image::Dds(bytes)) = stage.textures.get(&texture)?.image.as_ref() else { return None };
            let placeholder = start_board::Rgba::decode(&dds::parse(bytes).ok()?);
            let digits =
                stage.start_digits.as_deref().and_then(|b| dds::parse(b).ok()).map(|d| start_board::Rgba::decode(&d));
            let board = StartBoard::new(&device, &queue, placeholder, digits);
            views.loaded.insert(texture, board.face.view());
            views
                .glows
                .insert(texture, Glow { view: board.face.glow_view(), alpha: false, kind: GlowKind::Dial, tint: None });
            Some(board)
        });
        let start_lamps = start_board::LAMPS.map(|(name, signal)| {
            stage
                .textures_ending(name)
                .filter_map(|texture| {
                    let Some(Image::Dds(bytes)) = stage.textures.get(&texture)?.image.as_ref() else { return None };
                    let image = start_board::Rgba::decode(&dds::parse(bytes).ok()?);
                    let lamp = StartLamp::new(&device, &queue, image, signal);
                    views.loaded.insert(texture, lamp.face.view());
                    views.glows.insert(
                        texture,
                        Glow { view: lamp.face.glow_view(), alpha: false, kind: GlowKind::Signal, tint: None },
                    );
                    Some(lamp)
                })
                .collect::<Vec<_>>()
        });

        let mut bind_groups = HashMap::new();
        let mut meshes = Vec::new();
        let mut packing = Packing::default();
        let shader = gpu_util::shader(&device, "stage", SHADER);
        let car_ground = super::car_ground::CarGround::new(
            &device,
            &shader,
            car_ground_view,
            &frames[0].buffer,
            (&shadow_view, &shadow_sampler, &shadow_range.view),
        );
        let cabin_lights = super::cabin_lights::CabinLights::new(
            &device,
            &shader,
            cabin_lights_view,
            super::cabin_lights::Inputs {
                frame: &frames[0].buffer,
                sampler: &reflection_sampler,
                sky: &skylight.cube_view,
                surroundings: &surroundings_view,
                probe_cubes: &probes.view,
                probes: &probes.buffer,
            },
            reflection::cube_shift(surroundings_side),
        );
        let mask_layout = SunMask::layout(&device);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stage"),
            bind_group_layouts: &[Some(&frame_layout), Some(&texture_layout), Some(&mask_layout)],
            immediate_size: 0,
        });
        // The grass made on the GPU reads its cards after the stage's groups (`crate::grass::made`).
        let grass_cards = crate::grass::made::cards_layout(&device);
        let made_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("grass made"),
            bind_group_layouts: &[Some(&frame_layout), Some(&texture_layout), Some(&mask_layout), Some(&grass_cards)],
            immediate_size: 0,
        });
        let context = Arc::new(Context {
            device: device.clone(),
            format,
            shader: shader.clone(),
            layout: layout.clone(),
            made_layout: made_layout.clone(),
            grass: enhance.grass.is_some(),
            relief: enhance.relief,
            cabin_low: enhance.cockpit_lighting == CockpitLighting::Low,
            low_detail: enhance.detail.low(),
            debug_view: enhance.debug_view.code(),
            cube_shift: reflection::cube_shift(surroundings_side),
        });
        let mut pipelines = Pool::new(context.clone());
        // A draw of a mesh whose indices start at `first_index` in the shared buffer, with its pipelines and bind group.
        let mut gpu_draw = |draw: &Draw,
                            first_index: u32,
                            casts_shadow: bool,
                            mirror: bool,
                            layer: Layer,
                            cabin_set,
                            wet_road: bool,
                            made: bool,
                            placed: bool| {
            let bind = bind_key(&draw.state, &views);
            let pipeline = PipelineKey::of(&draw.state, mirror, layer == Layer::Sky)
                .drawing(bind.features())
                .in_cabin(cabin_set)
                .framed(frame_index(layer))
                .made(made)
                .placed(placed);
            let viewed = pipeline.takes_views().then(|| {
                [false, true].map(|inside| {
                    let key = pipeline.viewed(inside);
                    pipelines.get(key)
                })
            });
            let mut pipeline_in = |pass: DrawPass| {
                let key = pipeline.in_pass(pass);
                pipelines.get(key)
            };
            // A lit draw is only drawn with its views' pipelines: its `main` is the outside one, not a third to compile.
            let main = viewed.as_ref().map_or_else(|| pipeline_in(DrawPass::Main), |[outside, _]| outside.clone());
            // The car's lit draws are shaded after the prepass by their outside view's pipeline.
            let prepassed = prepassed(&draw.state, pipeline.cabin()).then(|| {
                let lit = pipeline.takes_views();
                [DrawPass::DepthPrepass, DrawPass::AfterPrepass].map(|pass| {
                    let key = if lit && pass == DrawPass::AfterPrepass {
                        pipeline.viewed(false).in_pass(DrawPass::CarMain)
                    } else {
                        pipeline.in_pass(pass)
                    };
                    pipelines.get(key)
                })
            });
            let lamps = pipeline.takes_lamps().then(|| {
                [DrawPass::Main, DrawPass::AfterPrepass].map(|pass| {
                    let key = pipeline.with_lamps().in_pass(pass);
                    pipelines.get(key)
                })
            });
            let group = bind_groups
                .entry(bind)
                .or_insert_with(|| bind_group(&device, &texture_layout, bind, &views, &samplers))
                .clone();
            GpuDraw {
                pipeline,
                main,
                prepassed,
                lamps,
                views: viewed,
                group,
                casts_shadow,
                bind,
                wet_road,
                lod: draw.lod,
                indices: first_index + draw.indices.start as u32..first_index + draw.indices.end as u32,
            }
        };

        let mut slots = Vec::with_capacity(stage.meshes.len());
        let cut_out = foliage::cut_out(stage, cutout);
        let plant = |draw: &Draw| cut_out.get(&draw.state.textures[0]?).filter(|_| cutout(&draw.state));
        let ground = stage.atmosphere.relight.map(|_| crate::relight::Ground::of(stage));
        // The puddles show in wet weather only (`wet_plus`).
        let heights = (enhance.wet && matches!(stage.selection.weather, Weather::Wet))
            .then(|| puddles::Heights::of(stage.meshes.iter().map(|mesh| (mesh, &mesh.vertices[..]))));
        // The interactive props go after the solid meshes and before the blended ones: the car's glass, which writes
        // no depth, is drawn over them as over the rest of the stage. Drawn after it, a sign behind the car showed
        // through its windows untinted, as if in the cabin.
        let first_blended = stage.meshes.iter().position(|mesh| mesh.layer == Layer::Blended);
        let (solid, blended) = stage.meshes.split_at(first_blended.unwrap_or(stage.meshes.len()));
        let mut interactive_slots = HashMap::with_capacity(stage.interactive.len());
        let over = crate::sky_dome::Over::of(&stage.meshes, &stage.driveline);
        // A stage mesh's vertices as drawn: the sun's light needs the normals the baked stage draws do not store, the
        // sun's shadows the plants.
        let prepare = |mesh: &Mesh| {
            let mut vertices = sun::with_normals(mesh);
            // The fences carry their own light (`fences::FENCE`).
            if !crate::fences::is_fence(mesh) {
                if let Some(ground) = &ground {
                    vertices = ground.on_foliage(vertices, mesh);
                }
                vertices = foliage::with_plants(vertices, mesh, plant);
                if let Some(heights) = &heights {
                    vertices = puddles::with_lowness(vertices, mesh, heights);
                }
            }
            vertices
        };
        // The instanced models' vertices, as a mesh's but for what is the world's alone (`placed::prepared_model`).
        // Their meshes follow the solid ones (at the props), the blended after the rest.
        let models = (!stage.placed.groups.is_empty())
            .then(|| placed_gpu::Models::new(&device, &queue, &stage.placed, &placed_storage, ground.as_ref(), plant));
        let mut placed_meshes: Vec<GpuMesh> = stage
            .placed
            .groups
            .iter()
            .map(|group| {
                let m = &stage.placed.models[group.model];
                let draw = Draw { indices: 0..m.indices.len(), state: group.state, lod: group.lod };
                let models = models.as_ref().expect("models for groups");
                let first = models.first_index(group.model);
                let draw = gpu_draw(&draw, first, false, false, group.layer, None, false, false, true);
                models.mesh(group, vec![draw])
            })
            .collect();
        let placed_blended = placed_meshes.split_off(placed_meshes.partition_point(|m| m.layer != Layer::Blended));
        let mut placed_solid = placed_meshes;
        // Made over the load's threads 1024 meshes at a time, bounding the vertices held; the uploads stay in order.
        // One after another they took 1.2 s of the load on 580.
        let mut prepared = stage.meshes.chunks(1024).flat_map(|part| in_parallel(part, prepare));
        let meshes_and_props = solid.iter().map(Some).chain([None]).chain(blended.iter().map(Some));
        for (done, mesh) in meshes_and_props.enumerate() {
            progress(done as f32 / (stage.meshes.len() + 1) as f32);
            let Some(mesh) = mesh else {
                for instance in &stage.interactive {
                    let mesh = instance.mesh.as_ref();
                    if mesh.draws.is_empty() {
                        continue;
                    }
                    let placement = Mat4::from_cols_array(&instance.placement);
                    let vertices = transformed_vertices(&mesh.vertices, placement);
                    let bounds = mesh_bounds(&vertices);
                    let (slot, first_index) = packing.add(&device, &vertices, &mesh.indices, false);
                    let draws: Vec<GpuDraw> = mesh
                        .draws
                        .iter()
                        .map(|draw| gpu_draw(draw, first_index, false, false, Layer::Solid, None, false, false, false))
                        .collect();
                    interactive_slots.insert(instance.handle, meshes.len());
                    let (shade, close, far) = meshes::mesh_flags(&draws);
                    meshes.push(GpuMesh {
                        bounds: bounds.map(|b| (b.center, b.half_extent)),
                        cell: instance.cell.map(|b| (b.center, b.half_extent)),
                        visible: true,
                        outside: None,
                        layer: Layer::Solid,
                        slot,
                        draws,
                        interactive: Some(InteractiveGpu {
                            placement: instance.placement,
                            local_mesh: Arc::clone(&instance.mesh),
                            current_pose: None,
                        }),
                        in_car: None,
                        part: 0,
                        car: false,
                        sky_dome: false,
                        backdrop_bounds: None,
                        cull_bounds: None,
                        sun_cascades: true,
                        instances: None,
                        shade,
                        close,
                        far,
                    });
                }
                meshes.append(&mut placed_solid);
                continue;
            };
            let drawn = prepared.next().expect("one per stage mesh");
            // Under the physically based sky a sky dome is left out: the sky is ours (`crate::sky_dome`).
            let sky_dome = over.as_ref().is_some_and(|o| o.roofed_by(mesh));
            if mesh.draws.is_empty() || sky_dome {
                slots.push(None);
                continue;
            }
            slots.push(Some(meshes.len()));
            let backdrop = mesh.layer == Layer::Sky;
            let (slot, first_index) = packing.add(&device, &drawn, &mesh.indices, backdrop);
            // A mirror's glass (`mirrors::mark`): a lit draw with a marked corner.
            let mirror = |draw: &Draw| {
                enhance.mirrors
                    && draw.state.shade.is_some()
                    && mesh.indices[draw.indices.clone()].iter().any(|&i| mesh.vertices[i as usize].specular[0] >= 1.0)
            };
            // The ground whose surface is road (`puddles::mark_roads`), with the wet film.
            let wet_road = |draw: &Draw| {
                enhance.wet
                    && draw.state.shade.is_none()
                    && draw.state.ground
                    && mesh.indices[draw.indices.clone()].iter().any(|&i| mesh.vertices[i as usize].wet > 0.0)
            };
            // Whether all of a draw's vertices are the cabin's interior set's (`car::cabin::INTERIOR` and up), or none
            // are: `None` when some are.
            let cabin_set = |draw: &Draw| {
                let indices = &mesh.indices[draw.indices.clone()];
                let interior = |i: &u32| mesh.vertices[*i as usize].specular[1] >= crate::car::cabin::INTERIOR;
                match (indices.iter().all(interior), indices.iter().any(interior)) {
                    (true, _) => Some(true),
                    (_, false) => Some(false),
                    _ => None,
                }
            };
            let made = crate::grass::made::is_made(mesh);
            let draws: Vec<GpuDraw> = mesh
                .draws
                .iter()
                .map(|draw| {
                    let casts_shadow = draw.state.shade.is_some() && draw.state.depth_write;
                    let (cabin, wet) = (cabin_set(draw), wet_road(draw));
                    gpu_draw(draw, first_index, casts_shadow, mirror(draw), mesh.layer, cabin, wet, made, false)
                })
                .collect();
            let (shade, close, far) = meshes::mesh_flags(&draws);
            meshes.push(GpuMesh {
                bounds: mesh.bounds.map(|b| (b.center, b.half_extent)),
                cell: mesh.cell.map(|b| (b.center, b.half_extent)),
                visible: true,
                outside: None,
                layer: mesh.layer,
                slot,
                draws,
                interactive: None,
                in_car: None,
                part: 0,
                car: false,
                sky_dome,
                backdrop_bounds: mesh_bounds(&mesh.vertices)
                    .filter(|_| backdrop && mesh.bounds.is_none())
                    .map(|b| (b.center, b.half_extent)),
                cull_bounds: None,
                sun_cascades: mesh.sun_cascades,
                instances: None,
                shade,
                close,
                far,
            });
        }
        meshes.extend(placed_blended);

        let mut buffers = packing.finish(&device);
        let ambient = models.and_then(|m| m.finish(&device, &stage.placed, &mut buffers, &mut meshes, &placed_storage));
        pipelines.finish();
        rbr_btb::phases::mark("gpu: mesh prepare, buffer upload, pipelines");
        let ground_light = {
            let start = std::time::Instant::now();
            let tiles = occlusion::bake(&device, &queue, &texture_layout, &meshes, &buffers, &stage.driveline);
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            eprintln!("sky occlusion: {tiles} tiles in {:.1} s", start.elapsed().as_secs_f32());
            rbr_btb::phases::mark("bake: sky occlusion");
            let toward = -stage.atmosphere.sun_direction;
            bounce::bake(&device, &queue, &texture_layout, &meshes, &buffers, &ground_light, toward);
            rbr_btb::phases::mark("bake: bounce");
            if let Some(ambient) = ambient {
                ambient.apply(&device, &queue, &mut buffers);
            }
            ground_light
        };
        let depth_size = (1, 1);
        let depth_view = depth_view(&device, depth_size);
        let cloud_volume =
            cloud_volume::CloudVolume::new(&context, &queue, &frame_layout, &frames[0].buffer, cloud_shadow_view);
        let sky = context.sky_pipeline(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky"),
            bind_group_layouts: &[Some(&frame_layout), Some(cloud_volume.sky_layout())],
            immediate_size: 0,
        }));
        let shadow_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("car shadow"),
            bind_group_layouts: &[Some(&shadow_layout)],
            immediate_size: 0,
        });
        let shadow_pipelines =
            ["vs_shadow", "vs_ground"].map(|entry| context.shadow_pipeline(&shadow_pipeline_layout, entry));
        let sun_mask = SunMask::new(
            &context,
            (mask_layout, &frame_layout),
            &depth_view,
            Some(&sun_range.view),
            depth_size,
            quality,
        );
        let draws = || meshes.iter().flat_map(|mesh| &mesh.draws);
        let wetness = stage.selection.weather.wetness();
        let rays =
            enhance.reflections.rays().filter(|_| draws().any(|draw| reflects(draw, wetness) || paint_reflects(draw)));
        let screen_reflection = rays.map(|rays| {
            ScreenReflection::new(
                &device,
                (&shader, VERTEX_ENTRY, "fs_reflect", rays),
                [&frame_layout, &texture_layout],
                format,
                depth_size,
                (&depth_view, sun_mask.contact(), sun_mask.on()),
                (enhance.reflection_scale == ReflectionScale::Full, enhance.relief),
            )
        });
        // The froxel volume, the fog of our lighting, reads the height fog and the shadow cascades.
        let mut volumetrics = crate::volumetrics::Volume::new(
            &device,
            depth_size,
            enhance.detail == Detail::Low,
            &sun_view,
            cloud_volume.shadow_map(),
            &skylight,
        );
        volumetrics.bind(&device, depth_size);
        let post = Post::new(
            (&device, &queue),
            output_format,
            depth_size,
            (&depth_view, cloud_volume.shadow_map()),
            volumetrics.lit().clone(),
            taa,
            enhance.debug_view.code(),
            enhance.channel_tone,
            stage.atmosphere.grade.as_deref(),
        );
        let effects = Effects::new(&device, format, &depth_view, &sun_view, volumetrics.lit().clone());
        let motion = taa.then(|| motion::Motion::new(&device, &shader, &shadow_layout, buffers.len()));
        let taa = motion.as_ref().map(|m| crate::taa::Taa::new(&device, depth_size, depth_size, &depth_view, m.view()));
        let motion_blur = match (&taa, &motion) {
            (Some(taa), Some(motion)) if enhance.motion_blur => Some(crate::motion_blur::MotionBlur::new(
                &device,
                depth_size,
                taa.uniform(),
                motion.view(),
                &depth_view,
            )),
            _ => None,
        };
        rbr_btb::phases::mark("gpu: rest of the renderer (post, shadows, clouds)");
        let occlusion = scene_args
            .as_ref()
            .and_then(|args| occlusion_cull::OcclusionCull::new(&device, args, depth_size, &depth_view));
        let skinning = skinning::Skinning::new(&device);
        Renderer {
            uploads: Uploads::new(&device),
            device,
            queue,
            format: output_format,
            enhance,
            post,
            taa,
            motion,
            skinning,
            motion_blur,
            volumetrics,
            effects,
            particle_target: None,
            sun,
            cascades: None,
            world_box,
            world: None,
            world_drawn: None,
            far_drawn: None,
            cascades_drawn: Default::default(),
            movers: Default::default(),
            time: 0.0,
            lamps: [LampUniform::default(); MAX_LAMPS],
            lamp_patches: Default::default(),
            lamp_matrix: None,
            profiler: None,
            start_board,
            start_lamps,
            dial_targets,
            dial_draws: Vec::new(),
            dial_pass: None,
            buffers,
            frames,
            casters: meshes::casters(&meshes),
            reflecting: meshes
                .iter()
                .enumerate()
                .filter(|(_, mesh)| {
                    mesh.draws.iter().any(|draw| {
                        draw.bind.water || draw.wet_road || (draw.casts_shadow && reflection::paint_reflects(draw))
                    })
                })
                .map(|(i, _)| i)
                .collect(),
            meshes,
            slots,
            interactive_slots,
            grass_made: None,
            grass_cards,
            atmosphere: stage.atmosphere.clone(),
            ground_light,
            wetness,
            car_dirt: Default::default(),
            cabin_sun: None,
            car_body: None,
            parts: Default::default(),
            mesh_grid: Default::default(),
            cabin_mask: None,
            // A stage drawn without a car is seen from outside one (the car's draw sets it by its view).
            outside_view: true,
            ortho: None,
            meter_mount: None,
            screen_reflection,
            skid_marks: None,
            stage_lamps: Vec::new(),
            lamp_bulbs: None,
            sky,
            depth_size,
            output_size: depth_size,
            render_scale: 1.0,
            depth_view,
            sun_mask,
            cloud_volume,
            shadow_layers,
            shadow_pipelines,
            shadow_frame,
            scene_args,
            scene_args_used: Default::default(),
            occlusion,
            shadow_range,
            car_ground,
            cabin_lights,
            sun_range,
            reflection,
            surroundings,
            probes,
            skylight,
            fog_ground: crate::height_fog::Ground::of(&stage.meshes),
            particles: None,
            glass: None,
            mirrors,
            view: 0,
            parked: Vec::new(),
        }
    }
}
