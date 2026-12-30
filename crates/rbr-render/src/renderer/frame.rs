//! Drawing a frame: the passes in order, from the shadow maps to the post pass.

use super::meshes::{Bound, DrawArgs, GpuDraw, GpuMesh, SCENE_ARGS};
use super::occlusion_cull::CullBox;
use super::pipelines::Pipe;
use super::reflection::{self, REFLECTION_REACH};
use super::shadows::{Casting, Layers};
use super::textures::depth_view;
use super::uniforms::frame_index;
use super::views::FrameView;
use super::{Renderer, CLEAR_COLOR};
use crate::atmosphere::Atmosphere;
use crate::camera::{self, Frustum};
use crate::coords::DEPTH_CLEAR;
use crate::perf_log;
use crate::post::SCENE_FORMAT;
use crate::profile::Profiler;
use crate::stage::Layer;
use crate::sun::{self, Due};
use crate::visibility::CELL_REACH;
use glam::{Mat4, Vec3};

/// How far from the eye (to a mesh's box centre) the main view lays the alpha-tested draws' depth first
/// ([`DrawPass`](super::pipelines::DrawPass)): the near foliage covers most of the frame, and the far draws would cost
/// more to lay than they save.
const PREPASS_REACH: f32 = 100.0;

/// Counts for one frame.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FrameStats {
    pub meshes_drawn: usize,
    pub meshes_culled: usize,
    pub draws: usize,
    pub triangles: usize,
}

impl Renderer {
    /// Draws the stage into `target` (`size` pixels). The meshes use `view_projection`; the sky's draw
    /// `sky_view_projection` (the same projection with the view's rotation only).
    /// The caller submits `encoder`.
    pub fn render(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        view_projection: Mat4,
        sky_view_projection: Mat4,
    ) -> FrameStats {
        let views = [(view_projection, sky_view_projection)];
        self.render_view(encoder, target, size, FrameView { views: &views, index: 0, first: true, at: None })
    }

    /// [`Renderer::render`] for one of a frame's views ([`FrameView`]; a triple screen's, `crate::triple`), each the
    /// same `size`, into `target` or its part at [`FrameView::at`]. The caller submits `encoder` before drawing the
    /// next view, whose writes would overwrite this one's.
    pub fn render_view(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        frame_view: FrameView<'_>,
    ) -> FrameStats {
        let mut setup = perf_log::span("frame: setup");
        self.scene_args_used.set(0);
        self.mesh_grid.refresh(&self.meshes);
        let (view_projection, sky_view_projection) = frame_view.matrices();
        let first = frame_view.first;
        self.switch_view(frame_view.index);
        let output = size;
        let size = match self.render_scale {
            scale if scale < 1.0 => {
                let side = |side: u32| ((side as f32 * scale).round() as u32).max(1);
                (side(output.0), side(output.1))
            }
            _ => output,
        };
        if (size, output) != (self.depth_size, self.output_size) {
            (self.depth_size, self.output_size) = (size, output);
            self.drop_parked();
            self.depth_view = depth_view(&self.device, size);
            // The temporal anti-aliasing upscales the frame drawn below the output's size into the post pass's scene.
            let scene = if self.taa.is_some() { output } else { size };
            // The froxel volume's grid follows the render size; the post pass and the effects rebind its remade
            // lit froxels with it.
            self.volumetrics.bind(&self.device, size);
            self.post.set_volume(self.volumetrics.lit().clone());
            self.post.resize(&self.device, scene, &self.depth_view);
            self.effects.resize(&self.device, &self.depth_view, self.volumetrics.lit().clone());
            let reduced = |depth: &wgpu::TextureView| self.effects.reduced_group(&self.device, depth);
            self.particle_target =
                crate::particle_target::ParticleTarget::new(&self.device, size, &self.depth_view, reduced);
            self.sun_mask.resize(&self.device, &self.depth_view, size);
            // After the mask: the paint's reflections read its contact shading.
            if let Some(ssr) = &mut self.screen_reflection {
                ssr.resize(&self.device, SCENE_FORMAT, size, &self.depth_view, self.sun_mask.contact());
            }
            if let Some(occlusion) = &mut self.occlusion {
                occlusion.resize(&self.device, size, &self.depth_view);
            }
            if let (Some(taa), Some(motion)) = (&mut self.taa, &mut self.motion) {
                motion.resize(&self.device, size);
                taa.resize(&self.device, size, output, &self.depth_view, motion.view());
                taa.set_layer(&self.device, self.particle_target.as_ref().map(|target| target.layer_views()));
            }
            // The blur's target follows the post pass's scene (the output's size, with the temporal anti-aliasing).
            if let (Some(taa), Some(motion), Some(blur)) = (&self.taa, &self.motion, &mut self.motion_blur) {
                if self.enhance.motion_blur {
                    blur.resize(&self.device, output, taa.uniform(), motion.view(), &self.depth_view);
                }
            }
        }
        // Under the temporal anti-aliasing the main view's draws are jittered; the sun's cascades and the mirrors
        // keep the view.
        let shift = self.taa.as_mut().map_or(Mat4::IDENTITY, crate::taa::Taa::begin);
        let drawn = [shift * view_projection, shift * sky_view_projection];
        self.prepare_motion(view_projection, first);
        // At night the moon casts them (`sun_direction` is the moon's then), fitted to every view of the frame and drawn
        // with its first.
        let (light, quality, eye) = (self.shadow_light(), self.sun_quality(), self.camera(view_projection).0);
        let made = first
            .then(|| sun::cascades(&frame_view.view_projections(), light, quality, self.ortho.map(|(eye, _)| eye)));
        if first {
            self.cascades = made.as_ref().map(|(cascades, _)| *cascades);
        }
        // The second and third cascades are drawn in turn ([`sun::CascadesDrawn`]), the far layer again only once it
        // no longer serves the eye ([`sun::FarDrawn::kept`]); until then the frame reads them through the matrix they
        // were drawn with.
        let mut far = None;
        let mut due = [Due::Whole; 3];
        let mut repaint: [Vec<sun::Texels>; 3] = Default::default();
        if let (Some(cascades), Some((_, slices))) = (&mut self.cascades, &made) {
            let (touched, began) = self.mesh_grid.take_touched();
            let moved = self.movers.moved(&self.meshes, touched);
            let touched = |matrix: Mat4| {
                let frustum = crate::camera::Frustum::from_view_projection(matrix);
                moved.iter().any(|&(centre, half)| frustum.intersects_box(centre, half))
            };
            due = self.cascades_drawn.due(cascades, slices, light, quality, touched, began);
            for (i, due) in due.into_iter().enumerate() {
                let Due::Moving { still } = due else { continue };
                self.sun.keep_still(&self.device, quality);
                let moving =
                    self.mesh_grid.moving().filter_map(|slot| super::shadows::cast_box(self.meshes.get(slot)?));
                repaint[i] = self.cascades_drawn.repaint(i, still, quality.drawn(i), moving);
            }
            match self.far_drawn.filter(|drawn| drawn.kept(eye, light, quality)) {
                Some(drawn) => (cascades.far, cascades.far_texel) = (drawn.matrix, drawn.texel),
                None => {
                    self.far_drawn = Some(sun::FarDrawn::new(cascades, eye, light, quality));
                    far = Some(cascades.far);
                }
            }
        }
        // The world's layer holds the sun's light alone, drawn again only when that changes.
        self.world = self
            .cascades
            .and(self.world_box)
            .filter(|_| !self.sunless())
            .map(|b| sun::world(b, self.shadow_light(), self.sun_quality().size));
        let world = self.world.map(|(matrix, _)| matrix).filter(|&matrix| self.world_drawn != Some(matrix));
        if world.is_some() {
            self.world_drawn = world;
        }
        let lamps_light = self.lamps_light();
        self.lamp_matrix = lamps_light.then(|| self.lamp_shadow_matrix()).flatten();
        setup.next("frame: grass");
        if first {
            let (eye, forward) = self.camera(view_projection);
            self.stream_grass(eye, forward);
        }
        drop(setup);
        let mut profiler = self.profiler.take();
        // The crew skinned for the frame (before every pass that draws it: the mirrors are submitted first).
        let skinned = first
            .then(|| {
                let gpu = (&self.device, &self.queue);
                let meshes = (&self.meshes[..], &self.buffers[..]);
                self.skinning.dispatch(gpu, meshes, self.motion.as_ref(), &mut profiler)
            })
            .flatten();
        let drop = sun::backdrop_drop(self.shadow_light());
        let layers = Layers { cascades: self.cascades, due, repaint, far, lamp: self.lamp_matrix, world, eye, drop };
        let blocking = profiler.as_ref().is_some_and(Profiler::blocking);
        let stats = std::thread::scope(|scope| {
            let casting = || {
                first.then(|| Casting {
                    meshes: &self.meshes,
                    grid: self.mesh_grid.ready(self.meshes.len()).then_some(&self.mesh_grid),
                    movers: Some(&self.mesh_grid),
                    buffers: &self.buffers,
                    sun: &self.sun,
                    queue: &self.queue,
                })
            };
            let range = (first && self.cascades.is_some()).then_some(&self.sun_range);
            // The sun's maps depend on nothing else in the frame: unless profiling, another thread records and encodes
            // them from here (wgpu encodes a command buffer when it is finished) while this one prepares the frame and
            // records the first mirror; they are submitted before the first submission that reads them.
            let shadows = match (casting(), blocking) {
                (Some(casting), false) => {
                    let stamps = profiler.as_mut().and_then(Profiler::shadow_stamps);
                    let (device, layers) = (&self.device, &layers);
                    Some(scope.spawn(move || {
                        perf_log::name_thread("shadow maps");
                        let _span = perf_log::span("sun cascades and lamp shadow");
                        let mut encoder = device.create_command_encoder(&Default::default());
                        stamps.iter().for_each(|set| encoder.write_timestamp(set, 0));
                        casting.draw(&mut encoder, layers, |_, _, _| ());
                        range.iter().for_each(|range| range.draw(&mut encoder));
                        stamps.iter().for_each(|set| encoder.write_timestamp(set, 1));
                        encoder.finish()
                    }))
                }
                _ => None,
            };
            let prepare = perf_log::span("frame: prepare");
            // The sky's tables first: the game's light follows their day light (`game_light`).
            self.update_skylight(&mut profiler);
            // The reflection cube's faces draw none of these.
            let (lit, level) = self.game_light();
            // The effects drawn after the temporal anti-aliasing's resolve keep the view.
            let effects_view = if self.late_effects() { view_projection } else { drawn[0] };
            if let Some(particles) = &self.particles {
                particles.prepare(&self.queue, effects_view, &lit);
            }
            if let Some(glass) = &mut self.glass {
                let cascades = self.cascades.as_ref();
                glass.prepare(&self.queue, drawn[0], size, &lit, self.outside_view, self.wetness, cascades);
            }
            let day = self.day_light();
            let street = self.street_lamps(crate::camera::eye(effects_view), crate::effects::AIR_STREET);
            let cascades = self.cascades.as_ref();
            self.effects.set_inside(!self.outside_view);
            self.effects.set_cabin_mask(self.cabin_mask.zip(self.car_body));
            self.effects.set_street(street);
            let lamp = self.lamp_matrix;
            self.effects.update(&self.queue, effects_view, self.time, size, (&lit, level), cascades, lamp, day);
            // Without the reflections the glass reads the resolved frame from its own target ([`Renderer::draw_frame`]).
            if let (Some(pass), None) = (&mut self.glass, &self.screen_reflection) {
                if pass.active() {
                    pass.scene(&self.device, SCENE_FORMAT, size);
                }
            }
            std::mem::drop(prepare);
            // What a mark itself costs, to take from the stages' times.
            let t = mark(&mut profiler, encoder);
            span(&mut profiler, encoder, "(nothing)", t);
            // The frame up to the post pass goes in its own command buffer, submitted after the sun's maps'.
            let mut scene_encoder = self.device.create_command_encoder(&Default::default());
            if !self.dial_draws.is_empty() {
                let t = mark(&mut profiler, &mut scene_encoder);
                let pass = self.dial_pass.get_or_insert_with(|| crate::dials::gpu::Pass::new(&self.device));
                let (targets, draws) = (&self.dial_targets, &self.dial_draws);
                pass.draw(&self.device, &self.queue, &mut self.uploads, &mut scene_encoder, targets, draws);
                self.dial_draws.clear();
                span(&mut profiler, &mut scene_encoder, "dials", t);
            }
            // The large writes so far (the car's moving parts, the grass, the drops, the dials') in a submission of their
            // own: the sun's maps, the reflection cube and the mirrors read them before the scene. With them the
            // particles' steps and the main view's billboards.
            let particles = self.particles.as_mut().map(|particles| {
                let mut encoder = self.device.create_command_encoder(&Default::default());
                let t = mark(&mut profiler, &mut encoder);
                particles.compute(&mut encoder);
                span(&mut profiler, &mut encoder, "particles, compute", t);
                encoder.finish()
            });
            let uploads = self.uploads.take();
            if uploads.is_some() || particles.is_some() || skinned.is_some() {
                self.queue.submit(uploads.into_iter().chain(particles).chain(skinned));
            }
            if let (Some(casting), true) = (casting(), blocking) {
                let t = mark(&mut profiler, &mut scene_encoder);
                let mut layer = 0;
                casting.draw(&mut scene_encoder, &layers, |e, label, start| match start {
                    true => layer = mark(&mut profiler, e),
                    false => span(&mut profiler, e, label, layer),
                });
                range.iter().for_each(|range| range.draw(&mut scene_encoder));
                span(&mut profiler, &mut scene_encoder, "sun cascades and lamp shadow", t);
            }
            // The mirrors' passes read this frame's sun cascades: they are submitted before the first.
            let mut shadows = shadows.map(|thread| move || thread.join().expect("the shadow maps' thread"));
            if first {
                self.draw_clouds(&mut profiler, drawn[0], drawn[1]);
                self.update_reflection(&mut profiler);
                self.draw_mirrors(&mut profiler, frame_view.views, &mut shadows);
                self.post.road.inverse = self.draw_road_meter(&mut profiler, &mut shadows);
            }
            let stats = self.draw_frame(&mut scene_encoder, &mut profiler, drawn[0], drawn[1]);
            if self.motion.is_some() {
                let t = mark(&mut profiler, &mut scene_encoder);
                self.draw_motion(&mut scene_encoder, drawn[0]);
                span(&mut profiler, &mut scene_encoder, "motion", t);
            }
            let mut span = perf_log::span("finish scene commands");
            let scene = scene_encoder.finish();
            span.next("wait for shadow maps");
            let shadows = shadows.map(|join| join());
            span.next("submit scene");
            self.queue.submit(shadows.into_iter().chain([scene]));
            stats
        });
        if let Some(occlusion) = &mut self.occlusion {
            occlusion.print_stats(&self.device);
        }
        if let Some(taa) = &mut self.taa {
            taa.prepare(&self.queue, view_projection, self.outside_view);
        }
        // The froxel volume takes the unjittered view (the temporal anti-aliasing does not smooth it; its own history
        // and slice jitter do). Lit before the particles over the resolve, which march it: after them they read the
        // last frame's froxels.
        let t = mark(&mut profiler, encoder);
        let params = self.volume_params(view_projection);
        self.volumetrics.draw(&self.queue, encoder, view_projection, self.time, &params);
        span(&mut profiler, encoder, "volumetrics", t);
        // Upscaling, the rain and the particles go into the frame (the depth's size), which the resolve adds over the
        // gathered frame; else over the resolve.
        let upscaling = self.taa.as_ref().is_some_and(crate::taa::Taa::upscaling);
        if let Some(taa) = self.taa.as_ref().filter(|_| upscaling) {
            taa.keep(encoder);
            if self.late_effects() {
                let t = mark(&mut profiler, encoder);
                self.draw_late_effects(encoder, taa.raw(), false);
                span(&mut profiler, encoder, "particles, rain", t);
            }
        }
        // Else in rain on a tall frame the mist's half-size layer is drawn first, and the resolve lays it over the frame.
        let mist = (self.particle_target.as_ref())
            .filter(|_| !upscaling && self.late_effects() && self.effects.rain() > 0.0)
            .inspect(|target| {
                let t = mark(&mut profiler, encoder);
                target.draw_mist((&self.queue, encoder), &self.effects);
                span(&mut profiler, encoder, "particles, rain", t);
            })
            .is_some();
        if let Some(taa) = &mut self.taa {
            let t = mark(&mut profiler, encoder);
            // With the motion blur the resolve writes into its target, which the blur gathers into the post pass's
            // scene; else it writes there itself.
            let blurred = self.enhance.motion_blur && self.motion_blur.is_some();
            let scene: &wgpu::TextureView = match blurred {
                true => self.motion_blur.as_ref().expect("motion blur without its pass").target(),
                false => &self.post.scene,
            };
            taa.resolve(encoder, scene, mist);
            span(&mut profiler, encoder, "taa", t);
            if blurred {
                let t = mark(&mut profiler, encoder);
                self.draw_blur(encoder, first);
                span(&mut profiler, encoder, "motion blur", t);
            }
            if self.late_effects() && !upscaling {
                let t = mark(&mut profiler, encoder);
                self.draw_late_effects(encoder, &self.post.scene, mist);
                span(&mut profiler, encoder, "particles, rain", t);
            }
        }
        let cabin_depths = if self.outside_view { [0.0; 2] } else { crate::post::cabin_depths(view_projection) };
        let mut conditions = crate::post::conditions(&self.atmosphere);
        // The volume's march measures the frame's depth from the meter's eye (`volume_depth` in `post.wgsl`), day
        // and night alike (the metering only reads the inverse for the clouds' shadow, which stays off without
        // the day).
        let mut sunlit = crate::post::Sunlit {
            inverse: view_projection.inverse(),
            eye: camera::eye(view_projection),
            ..Default::default()
        };
        // With the sky's tables the stage's light is physical, pre-exposed by theirs.
        if let Some(day) = self.day_light() {
            conditions.pre_exposure = day.sun[3];
            // A sunlit day under our sun lighting is exposed `SUN_EXPOSURE` stops down, as much as the clouds leave
            // the ground in view sunlit (`cs_meter`).
            let share = day.sun_share(-self.atmosphere.sun_direction.y);
            // An overcast day is exposed down and a snow stage up, as far as the day's light holds.
            let daylight = crate::post::daylight(day.level(-self.atmosphere.sun_direction.y));
            if crate::skylight::snowy(&self.atmosphere) {
                conditions.exposure *= crate::post::SNOW_EXPOSURE.powf(daylight);
            }
            // Ease the overcast saturation boost as daylight takes over.
            let cloud = ((self.atmosphere.cloud_cover() - 0.42) / 0.48).clamp(0.0, 1.0);
            conditions.saturation /= 1.0 + 0.19 * cloud * daylight;
            // Use the true sun for cockpit metering. Heavy cloud can lower the
            // pre-exposed level into the twilight range even at noon.
            let sky = &self.atmosphere;
            let sun_height = sky.sun_elevation.map_or(-sky.sun_direction.y, |e| e.to_radians().sin());
            sunlit = crate::post::Sunlit {
                sun_height: if sky.night { -1.0 } else { sun_height },
                stops: self.atmosphere.sun_stops.unwrap_or(crate::post::SUN_EXPOSURE) * share,
                inverse: view_projection.inverse(),
                clouds: self.cloud_volume.shadow_params(),
                to_sun: -self.atmosphere.sun_direction,
                eye: camera::eye(view_projection),
                cloud: crate::post::cloud_stops(&self.atmosphere, daylight),
            };
        }
        let t = mark(&mut profiler, encoder);
        let viewport = frame_view.at.map(|(x, y)| [x, y, output.0, output.1]);
        let mut part = 0;
        self.post.draw(
            &self.queue,
            encoder,
            (target, viewport),
            self.time,
            cabin_depths,
            conditions,
            sunlit,
            self.volumetrics.current(),
            |e, label, start| match start {
                true => part = mark(&mut profiler, e),
                false => span(&mut profiler, e, label, part),
            },
        );
        span(&mut profiler, encoder, "post (bloom, tone)", t);
        self.profiler = profiler;
        stats
    }

    /// The clouds where they are due this frame ([`CloudVolume::update`](super::cloud_volume::CloudVolume::update)), in
    /// a submission of their own before every pass that reads their shadow map: the reflection cube, the mirrors and
    /// the road meter, then the view. Drawn with the view's pass, the road meter's first frame saw no cloud's shadow
    /// and every later one the last frame's; a screenshot (its frames at one time, which hold the first's exposure)
    /// of a car in a cloud's shadow under broken cloud was exposed for the sun, 1.2 to 1.7 stops dark (2026-12-22).
    fn draw_clouds(&self, profiler: &mut Option<Profiler>, view_projection: Mat4, sky_view_projection: Mat4) {
        let Some(day) = self.day_light().filter(|_| self.cloud_volume.on()) else { return };
        let eye = camera::eye(view_projection);
        self.cloud_volume.update(&self.queue, &self.atmosphere, [day.sun, day.sky], eye);
        // The march reads the view's uniforms, which carry the shadow map's parameters as it will be drawn.
        let height = self.depth_size.1;
        self.write_frames(view_projection, sky_view_projection, self.shadow_matrices(), View::Main, height);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let t = mark(profiler, &mut encoder);
        self.cloud_volume.draw(&mut encoder, &self.frames[0].bind_group);
        span(profiler, &mut encoder, "clouds", t);
        self.queue.submit([encoder.finish()]);
    }

    /// Draws the frame of `view_projection` into the post pass's scene: the car's shadow maps, the stage and its
    /// reflections.
    fn draw_frame(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        profiler: &mut Option<Profiler>,
        view_projection: Mat4,
        sky_view_projection: Mat4,
    ) -> FrameStats {
        let shadow_matrices = self.shadow_matrices();
        self.write_frames(view_projection, sky_view_projection, shadow_matrices, View::Main, self.depth_size.1);

        let t = mark(profiler, encoder);
        for (layer, pipeline) in self.shadow_layers.iter().zip(&self.shadow_pipelines) {
            if shadow_matrices.is_none() {
                break;
            }
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("car shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: layer,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.shadow_frame, &[]);
            let mut bound = Bound::new(&self.buffers);
            for mesh in self.casting().filter(|mesh| mesh.present()) {
                for draw in mesh.draws.iter().filter(|draw| draw.casts_shadow) {
                    bound.draw(&mut pass, mesh, draw);
                }
            }
        }
        span(profiler, encoder, "car shadow: depth", t);
        let part = mark(profiler, encoder);
        if let Some(matrices) = shadow_matrices {
            self.shadow_range.update(
                &self.queue,
                encoder,
                matrices,
                super::shadows::drawn_share(self.enhance.detail, self.outside_view),
            );
        }
        span(profiler, encoder, "car shadow: range", part);
        let part = mark(profiler, encoder);
        self.car_ground.draw(encoder);
        span(profiler, encoder, "car shadow: ground", part);

        span(profiler, encoder, "car shadow", t);
        // The main view's grass made on the GPU (`crate::grass::made`; the other views draw none).
        if let Some(made) = &self.grass_made {
            let t = mark(profiler, encoder);
            made.make(encoder, &self.queue, view_projection, self.depth_size.1);
            span(profiler, encoder, "grass", t);
        }

        // The frame is drawn into the post pass's scene, which then writes the target.
        let t = mark(profiler, encoder);
        // Under the temporal anti-aliasing into its own target, which it resolves into the post pass's.
        let resolved = self.taa.as_ref().map_or(&self.post.scene, crate::taa::Taa::raw);
        let glass = self.glass.as_ref().is_some_and(|g| g.active());
        // The effects' draws over the kept frame, if any this frame.
        let effects = !self.late_effects()
            && (self.particles.as_ref().is_some_and(|p| !p.is_empty()) || self.effects.has_weather());
        let stats = match &self.screen_reflection {
            // The glass reads the resolved frame: resolve into its own, then draw it over the kept frame. The effects
            // read the depth, so they go over the kept frame too.
            None if glass || effects => {
                let scene = match glass {
                    true => self.glass.as_ref().and_then(|g| g.own_scene()).expect("made above"),
                    false => resolved,
                };
                let (stats, _) = self.draw_scene(
                    encoder,
                    [scene, &self.depth_view],
                    view_projection,
                    View::Main,
                    true,
                    self.depth_size.1,
                    profiler,
                );
                span(profiler, encoder, "scene", t);
                let t = mark(profiler, encoder);
                self.draw_over(encoder, resolved, scene, scene);
                span(profiler, encoder, "particles, glass, rain", t);
                stats
            }
            // The post pass reads the depth (the metering and the volume's march).
            None => {
                let (stats, _) = self.draw_scene(
                    encoder,
                    [resolved, &self.depth_view],
                    view_projection,
                    View::Main,
                    true,
                    self.depth_size.1,
                    profiler,
                );
                span(profiler, encoder, "scene", t);
                stats
            }
            Some(ssr) => {
                let draws = self.reflecting_draws(view_projection);
                let direct = draws.is_empty() && !glass;
                let scene = if direct { resolved } else { &ssr.levels[0] };
                let (stats, later) = self.draw_scene(
                    encoder,
                    [scene, &self.depth_view],
                    view_projection,
                    View::Main,
                    true,
                    self.depth_size.1,
                    profiler,
                );
                span(profiler, encoder, "scene", t);
                let t = mark(profiler, encoder);
                if direct {
                    self.draw_car_glass(encoder, resolved, &later);
                } else {
                    self.draw_reflections(encoder, ssr, resolved, draws, &later);
                }
                span(profiler, encoder, "screen reflections", t);
                if glass || effects {
                    let t = mark(profiler, encoder);
                    self.draw_over(encoder, resolved, resolved, &ssr.scene);
                    span(profiler, encoder, "particles, glass, rain", t);
                }
                stats
            }
        };
        stats
    }

    /// Draws the particles and the glass over the frame `draw_scene` kept in `scene` and resolves it into `target`
    /// (the same view: drawn over in place); the glass reads the resolved frame `lens` (the screen-space reflections'
    /// levels hold it without the reflections).
    fn draw_over(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        scene: &wgpu::TextureView,
        lens: &wgpu::TextureView,
    ) {
        if let Some(glass) = &self.glass {
            glass.compute(&self.device, &self.queue, encoder);
        }
        let attachment = self.over_attachment(encoder, target, scene);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glass"),
            color_attachments: &[Some(attachment)],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if !self.late_effects() {
            self.draw_effects(&mut pass);
        }
        if let Some(glass) = &self.glass {
            glass.draw(&self.device, &mut pass, lens);
        }
    }

    /// Whether the rain and the particles go over the temporal anti-aliasing's resolve rather than into the frame it
    /// gathers: they write no depth, so the history cannot carry them (they would smear and fade).
    pub(super) fn late_effects(&self) -> bool {
        self.taa.is_some()
    }

    /// Draws the rain and the particles over the resolved `scene`, in the unjittered view: on a tall frame the mist
    /// and the soft billboards at half its size (`crate::particle_target`).
    fn draw_late_effects(&self, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::TextureView, mist_laid: bool) {
        let (particles, lamps) = (self.particles.as_ref(), self.lamps_light());
        let reduced = self.particle_target.as_ref().is_some_and(|target| {
            let [scene, depth] = [scene, &self.depth_view];
            target.draw(
                (&self.queue, encoder),
                [scene, depth],
                (&self.effects, self.volumetrics.current()),
                particles,
                lamps,
                mist_laid,
            )
        });
        if !reduced {
            self.draw_effects(&mut crate::particle_target::effects_pass(encoder, scene, &self.depth_view));
        }
    }

    /// Draws the rain and the particles, lit and soft, into `pass`, which reads the depth.
    pub(super) fn draw_effects(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.effects.draw_weather(pass);
        if let Some(particles) = &self.particles {
            particles.draw_soft(pass, self.effects.group(self.volumetrics.current()), self.lamps_light());
        }
    }

    /// Draws the sky and the meshes `view` shows of `view_projection` into `[target, depth]`. `keep` is whether
    /// the depth is stored after the pass (the reflections, the effects and the post pass read it). Gives the meshes of the car's glass it left
    /// for [`Renderer::draw_car_glass`].
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_scene<'a>(
        &'a self,
        encoder: &mut wgpu::CommandEncoder,
        [target, depth]: [&wgpu::TextureView; 2],
        view_projection: Mat4,
        view: View,
        keep: bool,
        height: u32,
        profiler: &mut Option<Profiler>,
    ) -> (FrameStats, Vec<(&'a GpuMesh, f32)>) {
        let depth_store = if keep { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard };
        // The main frame's glass mask starts clear (`pipelines::alpha_writes`).
        let colour_clear = match view == View::Main {
            true => wgpu::Color { a: 0.0, ..CLEAR_COLOR },
            false => CLEAR_COLOR,
        };
        let mut stats = FrameStats::default();
        // The cabin's window light for this view's frame, before the cabin's faces read it.
        if view.with_car() && self.in_car(view) {
            self.cabin_lights.draw(encoder);
        }
        // With the sun's mask the main view's prepass is a pass of its own, whose depth the mask is worked out from
        // before the rest is drawn over it.
        let masked = view == View::Main && self.sun_mask.on();
        // With the occlusion cull the main view's pass splits at the prepass either way, so the pyramid is built
        // from its depth and the cull runs before the draws it may skip are recorded (`occlusion_cull`).
        let occluded = view == View::Main && self.occlusion.is_some();
        let depth_keep = if occluded { wgpu::StoreOp::Store } else { depth_store };
        // The parts of the main view's frame before its colour pass, each a span within the caller's.
        let mut t = mark(profiler, encoder);
        // The grass made on the GPU, the main view's alone (made before its frame, `Renderer::draw_frame`).
        let grass = self
            .grass_made
            .as_ref()
            .filter(|_| view == View::Main)
            .map(|made| (made, &self.meshes[made.mesh].draws[0]));
        let frame = wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(colour_clear), store: wgpu::StoreOp::Store },
        };
        let clear = wgpu::LoadOp::Clear(DEPTH_CLEAR);
        let mut pass = match masked {
            true => {
                let ops = wgpu::Operations { load: clear, store: wgpu::StoreOp::Store };
                Self::stage_pass(encoder, self.sun_mask.normals(), depth, ops)
            }
            false => {
                Self::stage_pass(encoder, frame.clone(), depth, wgpu::Operations { load: clear, store: depth_keep })
            }
        };
        let shown = self.shown(view_projection, view, height, &mut stats);
        // The sky lies behind everything, so it is drawn after the opaque meshes, where they left the clear depth (its
        // pipelines' `Equal` test at the viewport's depth 0): the frame is the same as with the sky first, but the
        // pixels they cover are not shaded. It goes in before the first mesh it could show through, one that blends or
        // writes no depth. The backdrop (the sky faces) goes in last, at its own depth
        // (`uniforms::BACKDROP_NEAR` at the least), over the sky and what lies farther: its faces hide each other by their
        // depth, not by their order (560 Nechanice's far tree-line strip painted over its near one), and the stage
        // within the game's reach is never covered.
        // The first non-sky mesh that could show the sky through (above), counted over the non-sky meshes alone.
        let mut behind = usize::MAX;
        let mut non_sky = 0;
        for (mesh, _) in &shown {
            if mesh.layer == Layer::Sky {
                continue;
            }
            if behind == usize::MAX && mesh.draws.iter().any(|draw| draw.pipeline.blend || !draw.pipeline.depth_write) {
                behind = non_sky;
            }
            non_sky += 1;
        }
        let behind = if behind == usize::MAX { non_sky } else { behind };
        // The main view lays the alpha-tested draws' depth first ([`DrawPass`]), within [`PREPASS_REACH`]; with the
        // sun's mask all the opaque draws. Depth only, so in any order: by pipeline and bind group, for fewer switches.
        let laid = |distance: f32| view == View::Main && (masked || distance <= PREPASS_REACH);
        let inside = self.in_car(view);
        // In the car with the screen-space reflections the car's glass ([`car_glass`]) goes in once the rays are
        // traced ([`Renderer::draw_car_glass`]): where it covers the stage the frame's depth is the stage's, and a ray
        // that met it there read the glass's colour (the Lancer's red sun strip in the puddles far ahead).
        let glass_later = view == View::Main && inside && self.screen_reflection.is_some();
        // The lit opaque draws (the car's, the characters') go in before the shaded stage draws, whose depth test
        // (`Equal` to the prepass) then fails under them: the ground beneath the car is not shaded to be painted over.
        // In a mirror's pass (no prepass) the cabin and the flank hide most of the stage seen from in the car.
        let laid_first = view == View::Main || view.mirror();
        let opaque_lit =
            |draw: &GpuDraw| draw.bind.shade.is_some() && !draw.pipeline.blend && draw.pipeline.depth_write;
        let lamps_light = self.lamps_light() && view != View::Probe;
        // Every segment's items in one pass over the shown meshes' draws, each segment in the order it was
        // gathered in before: the prepass (sorted below), the lit draws, the opaque draws before `behind` (sorted
        // below), the backdrop's and the rest. The backdrop's meshes are in neither the prepass nor the lit segment; a
        // lit opaque draw of theirs goes nowhere, as before.
        let (mut prepass, mut lit, mut opaque, mut backdrop_items, mut rest) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut glass: Vec<(&GpuMesh, f32)> = Vec::new();
        let push =
            |dest: &mut Vec<Item<'a>>, mesh: &'a GpuMesh, draw: &'a GpuDraw, distance: f32, stats: &mut FrameStats| {
                let after_prepass = draw.prepassed.is_some() && laid(distance);
                let pipeline = pipeline_of(draw, inside, lamps_light, after_prepass);
                // The pipelines that test against the prepass's depth: the second of each pair.
                let after = |pair: &Option<[Pipe; 2]>| pair.as_ref().is_some_and(|pair| *pair[1] == *pipeline);
                let free = after_prepass && (after(&draw.prepassed) || after(&draw.lamps));
                dest.push(Item { mesh, draw, pipeline, free });
                stats.draws += 1;
                stats.triangles += draw.indices.len() / 3 * mesh.instances.as_ref().map_or(1, |r| r.len());
            };
        let mut index = 0;
        for &(mesh, distance) in &shown {
            let sky_mesh = mesh.layer == Layer::Sky;
            if glass_later && !sky_mesh && mesh.draws.iter().any(|draw| car_glass(mesh, draw)) {
                glass.push((mesh, distance));
            }
            for draw in &mesh.draws {
                if !draw.lod.shows(distance) {
                    continue;
                }
                // The prepass: the car's lit draws only outside it, but for the cabin's interior set inside it (its
                // contact shading).
                if !sky_mesh && laid(distance) && !(inside && draw.views.is_some() && !draw.pipeline.cabin()) {
                    if let Some(prepassed) = &draw.prepassed {
                        prepass.push(Item { mesh, draw, pipeline: &prepassed[0], free: true });
                    }
                }
                if glass_later && car_glass(mesh, draw) {
                    continue;
                }
                let lit_draw = laid_first && opaque_lit(draw);
                if sky_mesh {
                    if lit_draw {
                        continue;
                    }
                    push(&mut backdrop_items, mesh, draw, distance, &mut stats);
                } else if lit_draw {
                    push(&mut lit, mesh, draw, distance, &mut stats);
                } else if index < behind {
                    push(&mut opaque, mesh, draw, distance, &mut stats);
                } else {
                    push(&mut rest, mesh, draw, distance, &mut stats);
                }
            }
            if !sky_mesh {
                index += 1;
            }
        }
        stats.meshes_drawn += shown.len();
        let mut bound = Bound::new(&self.buffers);
        pass.set_bind_group(2, self.sun_mask.group(), &[]);
        // Runs of draws of one state go in one multi-draw each, their arguments in `args` ([`Renderer::record`]).
        let mut args = Runs { first: self.scene_args_used.get(), args: Vec::new(), boxes: Vec::new() };
        prepass.sort_by(|a, b| a.state().cmp(&b.state()));
        self.record(&mut pass, &mut bound, &prepass, &mut args, false);
        if let Some((made, draw)) = grass {
            if let Some([pipeline, _]) = &draw.prepassed {
                pass.set_bind_group(0, &self.frames[frame_index(Layer::Solid)].bind_group, &[]);
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, &draw.group, &[]);
                made.draw(&mut pass);
                bound.unbind();
            }
        }
        let mut culled = false;
        let prepass_args = args.args.len();
        if masked || occluded {
            drop(pass);
            let mut next = |encoder: &mut wgpu::CommandEncoder, label| {
                span(profiler, encoder, label, t);
                t = mark(profiler, encoder);
            };
            next(encoder, "scene: prepass");
            if masked {
                let frame = &self.frames[0].bind_group;
                self.sun_mask.draw(encoder, &self.queue, frame, view_projection, |encoder| {
                    next(encoder, "scene: ambient occlusion");
                });
                next(encoder, "scene: sun mask");
            }
            if occluded {
                if let Some(occlusion) = &self.occlusion {
                    let most = lit.len() + opaque.len() + backdrop_items.len() + rest.len();
                    culled = occlusion.build(encoder, depth)
                        && occlusion.cull(encoder, (args.first + prepass_args) as u32, most);
                }
                next(encoder, "scene: occlusion cull");
            }
            let colour = match occluded && !masked {
                // The unmasked split keeps the colour the prepass pass cleared (its draws write none of it).
                true => wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                },
                false => frame,
            };
            pass = Self::stage_pass(
                encoder,
                colour,
                depth,
                wgpu::Operations { load: wgpu::LoadOp::Load, store: depth_store },
            );
            pass.set_bind_group(2, self.sun_mask.group(), &[]);
            bound = Bound::new(&self.buffers);
        }
        // The colour pass's parts, timed within it (the main view's alone: the others pass no profiler).
        let mut part = profiler.as_mut().and_then(|p| p.mark_in(&mut pass));
        let mut next = |pass: &mut wgpu::RenderPass<'_>, label| {
            part = profiler.as_mut().and_then(|p| p.span_in(pass, label, part));
        };
        if laid_first {
            self.record(&mut pass, &mut bound, &lit, &mut args, occluded);
        }
        next(&mut pass, "scene: lit");
        // The draws that test against the prepass's depth come out the same in any order: first, by state, so that
        // each state's are one run. The others keep their order after them.
        if self.scene_args.is_some() {
            opaque.sort_by(|a, b| (!a.free, a.free.then(|| a.state())).cmp(&(!b.free, b.free.then(|| b.state()))));
        }
        self.record(&mut pass, &mut bound, &opaque, &mut args, occluded);
        // The grass made on the GPU, with the opaque stage (in the main view over the depth its prepass laid).
        if let Some((made, draw)) = grass {
            pass.set_bind_group(0, &self.frames[frame_index(Layer::Solid)].bind_group, &[]);
            pass.set_pipeline(pipeline_of(draw, inside, lamps_light, draw.prepassed.is_some()));
            pass.set_bind_group(1, &draw.group, &[]);
            made.draw(&mut pass);
            bound.unbind();
        }
        next(&mut pass, "scene: opaque");
        let size = depth.texture().size();
        let (width, height) = (size.width as f32, size.height as f32);
        pass.set_viewport(0.0, 0.0, width, height, 0.0, 0.0);
        pass.set_pipeline(&self.sky);
        pass.set_bind_group(0, &self.frames[1].bind_group, &[]);
        pass.set_bind_group(1, self.cloud_volume.sky_group(), &[]);
        pass.draw(0..3, 0..1);
        next(&mut pass, "scene: sky");
        pass.set_viewport(0.0, 0.0, width, height, 0.0, 1.0);
        self.record(&mut pass, &mut bound, &backdrop_items, &mut args, false);
        next(&mut pass, "scene: backdrop");
        self.record(&mut pass, &mut bound, &rest, &mut args, occluded);
        // The marks lie on the ground, so the car's reflection cube shows them too (ours). Each cube face is its own
        // submission, so the marks' view written here is the face's.
        let (light, lamps) = (self.mark_light(), self.air_lamps());
        if let Some(marks) = &self.skid_marks {
            marks.draw(&mut pass, &self.queue, view_projection, light, lamps);
        }
        if let Some(bulbs) = &self.lamp_bulbs {
            bulbs.draw(&mut pass, &self.queue, view_projection, size.height, self.lamp_glow());
        }
        next(&mut pass, "scene: blended");
        if let (Some(buffer), false) = (&self.scene_args, args.args.is_empty()) {
            let offset = (args.first * size_of::<DrawArgs>()) as u64;
            self.queue.write_buffer(buffer, offset, bytemuck::cast_slice(&args.args));
            self.scene_args_used.set(args.first + args.args.len());
        }
        if occluded {
            if let Some(occlusion) = &self.occlusion {
                // The boxes and the cull's parameters go in beside the arguments, before the caller submits the
                // encoder: the queue orders these writes before it, so the cull recorded after the prepass reads
                // them as they stand here, whatever the draws recorded after it.
                occlusion.write_boxes(&self.queue, args.first, &args.boxes);
                occlusion.finish(
                    &self.queue,
                    (args.first + prepass_args) as u32,
                    (args.args.len() - prepass_args) as u32,
                    view_projection,
                    (size.width, size.height),
                );
                if culled && occlusion.stats() {
                    drop(pass);
                    occlusion.record_stats_copy(&self.device, encoder);
                }
            }
        }
        (stats, glass)
    }

    /// Draws the car's glass [`draw_scene`](Renderer::draw_scene) left out of the main view in the car (`glass`, the
    /// meshes with their distances) over its frame in `target`.
    pub(super) fn draw_car_glass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        glass: &[(&GpuMesh, f32)],
    ) {
        if glass.is_empty() {
            return;
        }
        let colour = self.over_attachment(encoder, target, target);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("car glass"),
            color_attachments: &[Some(colour)],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(2, self.sun_mask.group(), &[]);
        let (mut bound, lamps_light) = (Bound::new(&self.buffers), self.lamps_light());
        for &(mesh, distance) in glass {
            pass.set_bind_group(0, &self.frames[frame_index(mesh.layer)].bind_group, &[]);
            for draw in mesh.draws.iter().filter(|draw| draw.lod.shows(distance) && car_glass(mesh, draw)) {
                // Not laid by the prepass, which takes only draws that write depth.
                pass.set_pipeline(pipeline_of(draw, true, lamps_light, false));
                pass.set_bind_group(1, &draw.group, &[]);
                bound.draw(&mut pass, mesh, draw);
            }
        }
    }

    /// Records `items` in order, a run of draws of one state as one multi-draw, whose arguments go into `args` for
    /// [`Renderer::scene_args`]: wgpu's cost is per call, and a converted stage's frame holds thousands of draws of a
    /// few hundred states (a material's cells).
    fn record(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        bound: &mut Bound<'_>,
        mut items: &[Item<'_>],
        args: &mut Runs,
        cullable: bool,
    ) {
        // What the pass already holds from this call's last run: a run differing only in its buffers keeps the
        // pipeline and bind groups it set (nothing between runs sets them).
        let mut held: Option<(&wgpu::RenderPipeline, &wgpu::BindGroup, usize)> = None;
        while let Some(first) = items.first() {
            let run = items.iter().take_while(|item| item.state() == first.state()).count();
            let (same, rest) = items.split_at(run);
            items = rest;
            let state = first.state();
            if held.is_none_or(|(_, _, layer)| layer != state.3) {
                pass.set_bind_group(0, &self.frames[state.3].bind_group, &[]);
            }
            if held.is_none_or(|(pipeline, _, _)| pipeline != state.0) {
                pass.set_pipeline(state.0);
            }
            if held.is_none_or(|(_, group, _)| group != state.1) {
                pass.set_bind_group(1, state.1, &[]);
            }
            held = Some((state.0, state.1, state.3));
            let at = args.first + args.args.len();
            // A cullable run of one goes indirect too, so the cull can skip it (`occlusion_cull`).
            let indirect = run > 1 || (cullable && self.occlusion.is_some());
            match &self.scene_args {
                Some(buffer) if indirect && at + run <= SCENE_ARGS => {
                    bound.bind(pass, first.mesh);
                    args.args.extend(same.iter().map(|item| Bound::args(item.mesh, item.draw)));
                    if self.occlusion.is_some() {
                        if cullable {
                            args.boxes.extend(same.iter().map(|item| CullBox::of(item.mesh, item.draw)));
                        } else {
                            args.boxes.resize(args.boxes.len() + run, CullBox::KEEP);
                        }
                    }
                    pass.multi_draw_indexed_indirect(buffer, (at * size_of::<DrawArgs>()) as u64, run as u32);
                }
                _ => same.iter().for_each(|item| bound.draw(pass, item.mesh, item.draw)),
            }
        }
    }

    /// A stage pass into `colour` and `depth` with the depth's `ops`.
    fn stage_pass<'e>(
        encoder: &'e mut wgpu::CommandEncoder,
        colour: wgpu::RenderPassColorAttachment<'_>,
        depth: &wgpu::TextureView,
        ops: wgpu::Operations<f32>,
    ) -> wgpu::RenderPass<'e> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("stage"),
            color_attachments: &[Some(colour)],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(ops),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    /// The atmosphere with the game's light (its ambient, diffuse and fog colours, display level) following the day's
    /// physical light (`DayLight::level`, `DayLight::parts`), and the level: as is without the sky's tables.
    pub(super) fn game_light(&self) -> (Atmosphere, f32) {
        let a = &self.atmosphere;
        let Some(day) = self.day_light() else {
            return (a.clone(), 1.0);
        };
        let level = day.level(a.sun_direction.y);
        let (sky, sun) = day.parts();
        let lit = Atmosphere {
            ambient: a.ambient * sky,
            diffuse: a.diffuse * sun,
            fog_color: a.fog_color * level,
            ..a.clone()
        };
        (lit, level)
    }

    /// The froxel volume's light for `view_projection` (unjittered): the sun's colour from the sky's tables and its
    /// cascades, the clouds' shadow, the height fog and the lamps ([`crate::volumetrics::Params`]). At night the
    /// lamps light the volume (the car's and the nearest stage lamps', shadowed by the headlights' map).
    fn volume_params(&self, view_projection: Mat4) -> crate::volumetrics::Params {
        let eye = camera::eye(view_projection);
        let strength = crate::air::sun_strength(&self.atmosphere).unwrap_or(0.0);
        // The sky's light following the day's light, as the analytic fog's sky. After dark the night sky's own:
        // the fog's colour is a stale daytime value then, the moon's light alone some fifteen times too bright.
        // The sky's tables dim with the day's level once the pre-exposure stops, as the stage's light does. They
        // hold the up-irradiance; the haze scatters the horizon's light, so back to the horizon by `HORIZON`,
        // times the fog's `MIST_SKY` share, as the analytic fog's.
        let level = self.game_light().1;
        let fogged = crate::height_fog::is_volume(&self.atmosphere);
        let mist_sky = crate::air::MIST_SKY[usize::from(fogged)];
        // Where the tables hold the day's sky the light pass samples the haze per froxel (`haze_table` in
        // `volume.wgsl`), with diffuse light from the whole sphere in fog. At night the
        // moonlit haze stays out (a night fog volume takes the clear branch's dim moonlit up-irradiance).
        let haze_table = f32::from(u8::from(!self.atmosphere.night && self.day_light().is_some()));
        let ambient = match self.day_light() {
            Some(day) if fogged && !self.atmosphere.night => Vec3::from_slice(&day.mean_radiance[..3]),
            Some(day) => Vec3::new(day.sky[0], day.sky[1], day.sky[2]) * level * crate::volumetrics::HORIZON * mist_sky,
            None if self.atmosphere.night => crate::atmosphere::NIGHT_ZENITH * self.atmosphere.night_level(),
            None => self.atmosphere.zenith() * self.game_light().1,
        };
        let (matrices, splits, shade) =
            self.cascades.as_ref().map_or(([Mat4::IDENTITY; 4], [f32::INFINITY; 4], 0.0), |c| {
                let (m, s) = (c.matrices, crate::sun::SPLITS);
                ([m[0], m[1], m[2], c.far], [s[0], s[1], s[2], crate::sun::FAR_REACH], 1.0)
            });
        // The lamps light the air only while the sun does not (at dusk with the sun up the sun's light shows,
        // not the lamps').
        let sun_marches = self.day_light().is_some() && strength > 0.0;
        let (lamps, (street_light, street)) = if sun_marches {
            ([super::LampUniform::default(); super::MAX_LAMPS], ([0.0; 4], [[0.0; 4]; 2 * super::MAX_STREET]))
        } else {
            (self.air_lamps(), self.street_lamps(eye, crate::effects::AIR_STREET))
        };
        // Without the shadows the lamps light unshadowed, as the beams did.
        let lamp = self.lamp_matrix.unwrap_or(Mat4::ZERO);
        crate::volumetrics::Params {
            sun_direction: self.atmosphere.sun_direction,
            sun_strength: strength,
            ambient,
            height_fog: crate::height_fog::uniform(&self.atmosphere, self.fog_ground.as_ref(), eye),
            air: crate::skylight::air_extinction(&self.atmosphere),
            splits: [splits[0], splits[1], splits[2]],
            far_reach: splits[3],
            matrices,
            shade,
            clouds: self.cloud_volume.shadow_params(),
            lamps,
            lamp_matrix: lamp,
            street_light,
            street,
            mist_sky,
            haze_table,
        }
    }

    /// When the lamps light the stage: at night and at dusk.
    pub(super) fn lamps_light(&self) -> bool {
        self.atmosphere.night || self.atmosphere.relight.is_some_and(|r| r.lamps > 0.01)
    }

    /// The stage's lamps' bulbs' look ([`crate::stage_lamps_pass`]): as lit as the lamps, in the frame's exposure
    /// (`pre_exposure` in `shader.wgsl`) and fog.
    fn lamp_glow(&self) -> crate::stage_lamps_pass::Glow {
        let a = &self.atmosphere;
        let pre_exposure = match self.day_light() {
            Some(day) if day.sun[3] > 0.0 => day.sun[3],
            _ if a.night => crate::skylight::NIGHT_PRE_EXPOSURE,
            _ => crate::post::DAY_PRE_EXPOSURE,
        };
        crate::stage_lamps_pass::Glow {
            colour: crate::stage_lamps::COLOUR * self.lamps_level(),
            pre_exposure,
            fog: a.use_fog.then_some([a.fog_start, a.fog_end]),
        }
    }

    /// The light on our tyre marks (ours): at night the moon's (`Atmosphere::moonlight`), at dusk the fading day's.
    fn mark_light(&self) -> Vec3 {
        if let Some(day) = self.day_light() {
            return Vec3::splat(day.level(self.atmosphere.sun_direction.y));
        }
        if self.atmosphere.night {
            return self.atmosphere.moonlight();
        }
        self.atmosphere
            .relight
            .map_or(Vec3::ONE, |r| (r.tint * r.ambient).lerp(Vec3::ONE, r.sun.max_element().min(1.0)))
    }

    /// The camera's eye and forward for `view_projection`: the orthographic shot's while its frame is drawn
    /// ([`Renderer::ortho`]), else the perspective camera the view-projection carries.
    pub(super) fn camera(&self, view_projection: Mat4) -> (Vec3, Vec3) {
        self.ortho.unwrap_or((camera::eye(view_projection), camera::forward(view_projection)))
    }

    /// The meshes `view` shows of `view_projection` in a frame `height` pixels high, each with its distance for the
    /// level of detail: the distance to the box centre (`Lod`); a mesh with no bounds has no levels.
    fn shown(&self, view_projection: Mat4, view: View, height: u32, stats: &mut FrameStats) -> Vec<(&GpuMesh, f32)> {
        // The views with a reach look at the meshes near the eye alone ([`mesh_grid`]): the rest lie past it.
        let reach = match view {
            View::Surroundings | View::Probe => Some(CELL_REACH),
            View::Mirror { .. } => Some(super::mirrors::REACH),
            View::Main | View::Reflection => None,
        };
        let (eye, _) = self.camera(view_projection);
        match reach.filter(|_| self.mesh_grid.ready(self.meshes.len())) {
            Some(reach) => {
                let near = self.mesh_grid.around(eye, reach);
                self.shown_of(near.iter().map(|&i| &self.meshes[i as usize]), view_projection, view, height, stats)
            }
            None if self.mesh_grid.ready(self.meshes.len()) => {
                let near = self.mesh_grid.in_view(eye, &Frustum::from_view_projection(view_projection));
                self.shown_of(near.iter().map(|&i| &self.meshes[i as usize]), view_projection, view, height, stats)
            }
            None => self.shown_of(self.meshes.iter(), view_projection, view, height, stats),
        }
    }

    /// [`Renderer::shown`] among `meshes`.
    fn shown_of<'a>(
        &'a self,
        meshes: impl Iterator<Item = &'a GpuMesh>,
        view_projection: Mat4,
        view: View,
        height: u32,
        stats: &mut FrameStats,
    ) -> Vec<(&'a GpuMesh, f32)> {
        let with_car = view.with_car();
        let (eye, forward) = self.camera(view_projection);
        let frustum = Frustum::from_view_projection(view_projection);
        let pixels = pixels_per_slope(view_projection, height);
        let mut shown = Vec::new();
        for mesh in meshes.filter(|mesh| mesh.shown_in(view)) {
            if !with_car && mesh.shade {
                continue;
            }
            // The reflection cube draws what lies in the cells near its centre, and no interactive props, as the
            // game's (`visibility::near_cube`); the meshes without a cell keep the surroundings cube's reach (ours).
            // Nor the grass (`Lod::Close`, made on the GPU for the main view): under a texel of the cubes.
            let grass = mesh.close;
            if (view == View::Reflection && mesh.cell_far_from(eye))
                || (matches!(view, View::Reflection | View::Probe) && mesh.interactive.is_some())
                || grass
            {
                stats.meshes_culled += 1;
                continue;
            }
            // The backdrop's pieces, which have no bounds (no reach, no levels), outside the view draw nothing, nor do an
            // instanced mesh's placements.
            if [mesh.backdrop_bounds, mesh.cull_bounds]
                .iter()
                .flatten()
                .any(|&(center, half_extent)| !frustum.intersects_box(center, half_extent))
            {
                stats.meshes_culled += 1;
                continue;
            }
            let mut distance = 0.0;
            let mut radius = 0.0;
            if let Some((center, half_extent)) = mesh.bounds {
                if !frustum.intersects_box(center, half_extent) || (with_car && mesh.cell_hidden(eye, forward)) {
                    stats.meshes_culled += 1;
                    continue;
                }
                let reach = match view {
                    View::Main => None,
                    View::Reflection => mesh.cell.is_none().then_some(REFLECTION_REACH),
                    View::Surroundings | View::Probe => Some(CELL_REACH),
                    View::Mirror { .. } => Some(super::mirrors::REACH),
                };
                (distance, radius) = (center.distance(eye), half_extent.length());
                if reach.is_some_and(|reach| distance - radius > reach)
                    || (view.surroundings() && reflection::tiny(radius, distance))
                    || (matches!(view, View::Main | View::Mirror { .. }) && sub_pixel(radius, distance, pixels))
                {
                    stats.meshes_culled += 1;
                    continue;
                }
            }
            // The surroundings cube takes the far ground of the blocks around it (ours: it is only read blurred or
            // far), as if past every switch distance, where only the far and the always-drawn lists show
            // (`Lod::shows`). The block under the car keeps its near ground, which lights the car from below.
            // So do the mirrors.
            let far =
                (view.surroundings() || view.mirror()) && mesh.bounds.is_some_and(|_| distance > radius) && mesh.far;
            shown.push((mesh, if far { f32::INFINITY } else { distance }));
        }
        shown
    }
}

/// The fewest pixels across a mesh's bounding sphere the main view and the mirrors draw (ours): the frame's reach is
/// what is big enough to see, not a distance (the view has no far plane, `coords::reversed`).
const MIN_PIXELS: f32 = 1.0;

/// The pixels a frame `height` high of `view_projection` gives a unit of size per unit of distance: half its height
/// times the projection's vertical scale (the length of clip y's row, a little more for an off-axis view).
fn pixels_per_slope(view_projection: Mat4, height: u32) -> f32 {
    0.5 * height as f32 * view_projection.row(1).truncate().length()
}

/// Whether a mesh whose bounds reach `radius` from their centre, `distance` from the eye, spans under [`MIN_PIXELS`]
/// at `pixels` ([`pixels_per_slope`]): about `2 radius / distance` of them. Never with the eye within the bounds.
fn sub_pixel(radius: f32, distance: f32, pixels: f32) -> bool {
    distance > radius && 2.0 * radius * pixels < MIN_PIXELS * distance
}

/// A draw of the car's or its crew's that writes colour and no depth: the glass, the interior set's sun strip.
fn car_glass(mesh: &GpuMesh, draw: &GpuDraw) -> bool {
    mesh.car && !draw.pipeline.depth_write
}

/// The multi-draws' arguments of one [`Renderer::draw_scene`]: `first` is where they go in [`Renderer::scene_args`],
/// after those of the frame's passes before it, whose commands may not be submitted yet.
struct Runs {
    first: usize,
    args: Vec<DrawArgs>,
    /// One box per argument, written beside them for the occlusion cull; empty without it.
    boxes: Vec<CullBox>,
}

/// One draw of a stage pass.
#[derive(Clone, Copy)]
struct Item<'a> {
    mesh: &'a GpuMesh,
    draw: &'a GpuDraw,
    pipeline: &'a wgpu::RenderPipeline,
    /// Its place among the pass's draws does not change the frame: it writes where the depth is the prepass's.
    free: bool,
}

impl<'a> Item<'a> {
    /// What draws share to go in one multi-draw: the pipeline, the draw's group, the buffers and the layer's frame.
    fn state(&self) -> (&'a wgpu::RenderPipeline, &'a wgpu::BindGroup, usize, usize) {
        (self.pipeline, &self.draw.group, self.mesh.slot.buffer(), frame_index(self.mesh.layer))
    }
}

/// The pipeline `draw` takes: a lit draw's for a view in the car or outside it (`inside`), an unlit one's with the
/// lamps' code when they light the frame (`lamps_light`); after the prepass laid its depth (`after_prepass`), the one
/// that tests against it.
fn pipeline_of(draw: &GpuDraw, inside: bool, lamps_light: bool, after_prepass: bool) -> &wgpu::RenderPipeline {
    match (&draw.views, &draw.lamps, &draw.prepassed) {
        (Some(_), _, Some([_, after])) if after_prepass && !inside => after,
        (Some(views), _, _) => &views[usize::from(inside)],
        (_, Some([_, after]), _) if lamps_light && after_prepass => after,
        (_, Some([main, _]), _) if lamps_light => main,
        (_, _, Some([_, after])) if after_prepass => after,
        _ => &draw.main,
    }
}

/// What [`Renderer::draw_scene`] draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum View {
    /// The view: the car, and the stage cells within the view's reach (`visibility::beyond_reach`).
    Main,
    /// A face of the car's reflection cube: without the car's lit meshes and the interactive props, the stage cells
    /// near the car (`visibility::near_cube`) and the meshes without a cell within [`REFLECTION_REACH`].
    Reflection,
    /// A face of the surroundings cube: without the car's lit meshes and the meshes under a texel or two
    /// (`reflection::tiny`), everything within the main view's [`CELL_REACH`], with the far ground but under the car.
    Surroundings,
    /// A face of a reflection probe (`super::probes`): as the surroundings cube's, without the interactive props
    /// (which move), the car's lamps, and the sun's cascades (which follow the eye).
    Probe,
    /// A mirror's pass (`super::mirrors`): the car's interior set for the centre mirror or its exterior for a door
    /// mirror (`side`), and the stage to [`REACH`](super::mirrors::REACH) with the far ground but under the car.
    Mirror { side: bool },
}

impl View {
    /// Whether the view draws the car's lit meshes (and the other lit ones: the ghost, the characters).
    pub(super) fn with_car(self) -> bool {
        matches!(self, View::Main | View::Mirror { .. })
    }

    pub(super) fn mirror(self) -> bool {
        matches!(self, View::Mirror { .. })
    }

    /// Whether the view is a face of the surroundings cube or of a probe.
    fn surroundings(self) -> bool {
        matches!(self, View::Surroundings | View::Probe)
    }
}

impl Renderer {
    /// Whether `view` sees the car from inside: the frame's `reflection.y` ([`Renderer::write_frames`]) and the lit
    /// draws' pipeline (`INSIDE` in `shader.wgsl`). A door mirror sees the car from outside.
    pub(super) fn in_car(&self, view: View) -> bool {
        !self.outside_view && view != View::Mirror { side: true }
    }

    /// The colour attachment of a pass drawn over the kept frame, which `draw_scene` drew into `scene`: it loads
    /// `target`, holding the frame once `scene` is copied into it when they differ (the glass's and the reflections'
    /// own scene).
    pub(super) fn over_attachment<'a>(
        &'a self,
        encoder: &mut wgpu::CommandEncoder,
        target: &'a wgpu::TextureView,
        scene: &wgpu::TextureView,
    ) -> wgpu::RenderPassColorAttachment<'a> {
        if scene != target {
            encoder.copy_texture_to_texture(
                scene.texture().as_image_copy(),
                target.texture().as_image_copy(),
                scene.texture().size(),
            );
        }
        wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
        }
    }
}

/// A timestamp for [`span`] when profiling ([`Renderer::enable_profiling`]).
pub(super) fn mark(profiler: &mut Option<Profiler>, encoder: &mut wgpu::CommandEncoder) -> usize {
    profiler.as_mut().map_or(0, |p| p.mark(encoder))
}

/// Ends the profiled span `label` that started at `start`.
pub(super) fn span(
    profiler: &mut Option<Profiler>,
    encoder: &mut wgpu::CommandEncoder,
    label: &'static str,
    start: usize,
) {
    if let Some(p) = profiler {
        p.span(encoder, label, start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mesh_under_a_pixel_across_is_not_drawn() {
        // 1080 pixels high at a vertical field of view of 2 atan(0.5): 1080 pixels a unit of slope.
        let projection = crate::coords::reversed(2.0 * 0.5f32.atan(), 16.0 / 9.0, 0.15);
        let view_projection = projection * crate::coords::view_matrix(Vec3::new(5.0, 2.0, -3.0), Vec3::X);
        let pixels = pixels_per_slope(view_projection, 1080);
        assert!((pixels - 1080.0).abs() < 0.01, "{pixels}");
        // A 1 m sphere (radius) spans a pixel at 2160 m.
        assert!(!sub_pixel(1.0, 2150.0, pixels));
        assert!(sub_pixel(1.0, 2170.0, pixels));
        // A mountain 2 km across at 50 km.
        assert!(!sub_pixel(1000.0, 50_000.0, pixels));
        // Never from within its bounds.
        assert!(!sub_pixel(1e-4, 0.0, 0.0));
    }
}
