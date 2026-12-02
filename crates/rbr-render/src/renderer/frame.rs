//! Drawing a frame: the passes in order, from the shadow maps to the post pass.

use super::meshes::{Bound, GpuDraw, GpuMesh};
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
use crate::stage::{Anchor, Layer, Lod};
use crate::sun;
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
    /// Draws the stage into `target` (`size` pixels). World-anchored meshes use `view_projection`;
    /// camera-anchored ones use `sky_view_projection` (the same projection with the view's rotation only).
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
            if let Some(volume) = &mut self.volumetrics {
                volume.bind(&self.device, size);
                self.post.set_volume(Some(volume.lit().clone()));
            }
            self.post.resize(&self.device, scene, &self.depth_view);
            if let Some(shafts) = &mut self.light_shafts {
                shafts.resize(&self.device, &self.post.scene, size, &self.depth_view);
            }
            if let Some(effects) = &mut self.effects {
                let volume = self.volumetrics.as_ref().map(|volume| volume.lit().clone());
                effects.resize(&self.device, &self.depth_view, volume);
            }
            self.particle_target = self.effects.as_ref().and_then(|effects| {
                let reduced = |depth: &wgpu::TextureView| effects.reduced_group(&self.device, depth);
                crate::particle_target::ParticleTarget::new(&self.device, size, &self.depth_view, reduced)
            });
            self.sun_mask.resize(&self.device, &self.depth_view, size);
            // After the mask: the paint's reflections read its contact shading.
            if let Some(ssr) = &mut self.screen_reflection {
                ssr.resize(&self.device, SCENE_FORMAT, size, &self.depth_view, self.sun_mask.contact());
            }
            self.cloud_volume.resize(&self.device, &self.depth_view, size);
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
        // Under the temporal anti-aliasing the main view's draws are jittered; the sun's cascades, the mirrors and
        // the light shafts keep the view.
        let shift = self.taa.as_mut().map_or(Mat4::IDENTITY, crate::taa::Taa::begin);
        let drawn = [shift * view_projection, shift * sky_view_projection];
        self.prepare_motion(view_projection, first);
        // At night the moon casts them (`sun_direction` is the moon's then), fitted to every view of the frame and drawn
        // with its first.
        let (light, quality, eye) = (self.shadow_light(), self.sun_quality(), self.camera(view_projection).0);
        let made = (self.enhance.lighting && first)
            .then(|| sun::cascades(&frame_view.view_projections(), light, quality, self.ortho.map(|(eye, _)| eye)));
        if first {
            self.cascades = made.as_ref().map(|(cascades, _)| *cascades);
        }
        // The second and third cascades are drawn in turn ([`sun::CascadesDrawn`]), the far layer again only once it
        // no longer serves the eye ([`sun::FarDrawn::kept`]); until then the frame reads them through the matrix they
        // were drawn with.
        let mut far = None;
        let mut due = [true; 3];
        if let (Some(cascades), Some((_, slices))) = (&mut self.cascades, &made) {
            due = self.cascades_drawn.due(cascades, slices, light, quality);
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
        self.lamp_matrix = self.sun.as_ref().filter(|_| lamps_light).and_then(|_| self.lamp_shadow_matrix());
        if first {
            let (eye, forward) = self.camera(view_projection);
            self.stream_grass(eye, forward);
        }
        let mut profiler = self.profiler.take();
        let drop = sun::backdrop_drop(self.shadow_light());
        let layers = Layers { cascades: self.cascades, due, far, lamp: self.lamp_matrix, world, eye, drop };
        let blocking = profiler.as_ref().is_some_and(Profiler::blocking);
        let stats = std::thread::scope(|scope| {
            let casting = || {
                self.sun.as_ref().filter(|_| first).map(|sun| Casting {
                    meshes: &self.meshes,
                    buffers: &self.buffers,
                    sun,
                    queue: &self.queue,
                })
            };
            let range = self.sun_range.as_ref().filter(|_| first && self.cascades.is_some());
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
            if let Some(effects) = &mut self.effects {
                let cascades = self.cascades.as_ref();
                effects.set_inside(!self.outside_view);
                effects.set_cabin_mask(self.cabin_mask.zip(self.car_body));
                effects.set_street(street);
                // Without the shadows the lamps light the dust and the snow unshadowed, as before.
                let lamp = self.lamp_matrix.filter(|_| self.enhance.lighting);
                effects.update(&self.queue, effects_view, self.time, size, (&lit, level), cascades, lamp, day);
            }
            // Without the reflections the glass reads the resolved frame from its own target ([`Renderer::draw_frame`]).
            if let (Some(pass), None) = (&mut self.glass, &self.screen_reflection) {
                if pass.active() {
                    pass.scene(&self.device, SCENE_FORMAT, size);
                }
            }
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
            // own: the sun's maps, the reflection cube and the mirrors read them before the scene.
            if let Some(uploads) = self.uploads.take() {
                self.queue.submit([uploads]);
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
                self.update_reflection(&mut profiler);
                self.draw_mirrors(&mut profiler, frame_view.views, view_projection, &mut shadows);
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
        if let Some(taa) = &mut self.taa {
            taa.prepare(&self.queue, view_projection, self.outside_view);
        }
        // Upscaling, the rain and the particles go into the frame (the depth's size), which the resolve adds over the
        // gathered frame; else over the resolve.
        let upscaling = self.taa.as_ref().is_some_and(crate::taa::Taa::upscaling);
        if let Some(taa) = self.taa.as_ref().filter(|_| upscaling) {
            taa.keep(encoder);
            if self.late_effects() {
                let t = mark(&mut profiler, encoder);
                self.draw_late_effects(encoder, taa.raw(), view_projection, false);
                span(&mut profiler, encoder, "particles, rain", t);
            }
        }
        // Else in rain on a tall frame the mist's half-size layer is drawn first, and the resolve lays it over the frame.
        let mist = (self.particle_target.as_ref().zip(self.effects.as_ref()))
            .filter(|(_, effects)| !upscaling && self.late_effects() && effects.rain() > 0.0)
            .inspect(|(target, effects)| {
                let t = mark(&mut profiler, encoder);
                target.draw_mist((&self.queue, encoder), effects);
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
                self.draw_late_effects(encoder, &self.post.scene, view_projection, mist);
                span(&mut profiler, encoder, "particles, rain", t);
            }
        }
        // The froxel volume takes the unjittered view where the march took it (the temporal anti-aliasing resolved
        // above does not smooth it; its own history and slice jitter do), and replaces the march: with it, the light
        // shafts' pass stays off (`None`).
        if self.volumetrics.is_some() {
            let t = mark(&mut profiler, encoder);
            let params = self.volume_params(view_projection);
            if let Some(volume) = &mut self.volumetrics {
                volume.draw(&self.queue, encoder, view_projection, self.time, &params);
            }
            span(&mut profiler, encoder, "volumetrics", t);
        }
        // The march takes the unjittered view (the temporal anti-aliasing resolved above does not smooth it;
        // its own jitter and blur do), the sun's colour from the sky's tables, and its cascades.
        let sun = self.skylight_on().then(|| self.air_sun(view_projection)).flatten();
        if let Some(shafts) = &self.light_shafts {
            // Without the sun's march, the lamps' light in the air (at night and at dusk).
            let lamps = self.air_lamps();
            let lit = lamps.iter().any(|l| l.colour[..3].iter().any(|&c| c > 0.0));
            let beams = (sun.is_none() && lit).then(|| {
                let (eye, _) = self.camera(view_projection);
                // The air is at least as thick as the height fog drawn around the eye (its density there).
                let mist = crate::height_fog::uniform(&self.atmosphere, self.fog_ground.as_ref(), eye);
                // Without the shadows the beams shine unshadowed, as before.
                let lamp = self.lamp_matrix.filter(|_| self.enhance.lighting).unwrap_or(Mat4::ZERO);
                crate::light_shafts::Beams {
                    inverse_view_projection: view_projection.inverse(),
                    eye,
                    air: crate::light_shafts::air(&self.atmosphere).max(mist[0] * mist[3]),
                    phase: crate::light_shafts::beam_phase(&self.atmosphere),
                    lamps,
                    lamp,
                }
            });
            let t = mark(&mut profiler, encoder);
            shafts.draw(&self.queue, encoder, self.post.shafts(), sun.as_ref(), beams.as_ref());
            span(&mut profiler, encoder, "light shafts", t);
        }
        let cabin_depths = if self.outside_view { [0.0; 2] } else { crate::post::cabin_depths(view_projection) };
        let mut conditions = crate::post::conditions(&self.atmosphere);
        let mut sunlit = crate::post::Sunlit::default();
        // The volume's march measures the frame's depth from the meter's eye (`volume_depth` in `post.wgsl`), day
        // and night alike (the metering only reads the inverse for the clouds' shadow, which stays off without
        // the day).
        if self.volumetrics.is_some() {
            sunlit.inverse = view_projection.inverse();
            sunlit.eye = camera::eye(view_projection);
        }
        // With the sky's tables the stage's light is physical, pre-exposed by theirs.
        if let Some(day) = self.day_light() {
            conditions.pre_exposure = day.sun[3];
            // A sunlit day under our sun lighting is exposed `SUN_EXPOSURE` stops down, as much as the clouds leave
            // the ground in view sunlit (`cs_meter`).
            if self.enhance.lighting {
                let share = day.sun_share(-self.atmosphere.sun_direction.y);
                sunlit = crate::post::Sunlit {
                    stops: self.atmosphere.sun_stops.unwrap_or(crate::post::SUN_EXPOSURE) * share,
                    inverse: view_projection.inverse(),
                    clouds: self.shadow_params.get(),
                    to_sun: -self.atmosphere.sun_direction,
                    eye: camera::eye(view_projection),
                };
            }
        }
        let t = mark(&mut profiler, encoder);
        let viewport = frame_view.at.map(|(x, y)| [x, y, output.0, output.1]);
        self.post.draw(&self.queue, encoder, (target, viewport), self.time, cabin_depths, conditions, sunlit);
        span(&mut profiler, encoder, "post (bloom, tone)", t);
        self.profiler = profiler;
        stats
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
        self.write_frames(view_projection, sky_view_projection, shadow_matrices, View::Main);

        let t = mark(profiler, encoder);
        // The contact layer only under `Enhance::contact`.
        let layers = 1 + usize::from(self.enhance.contact);
        for (layer, pipeline) in self.shadow_layers.iter().zip(&self.shadow_pipelines).take(layers) {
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
        if let Some([shadow_matrix, _]) = shadow_matrices {
            self.shadow_range.update(&self.queue, encoder, shadow_matrix);
        }

        span(profiler, encoder, "car shadow", t);
        // The main view's grass made on the GPU (`crate::grass::made`; the mirrors' in their passes).
        if let Some(made) = &self.grass_made {
            let t = mark(profiler, encoder);
            made.make(encoder, &self.queue, 0, view_projection);
            span(profiler, encoder, "grass", t);
        }

        // The frame is drawn into the post pass's scene, which then writes the target.
        let t = mark(profiler, encoder);
        // Under the temporal anti-aliasing into its own target, which it resolves into the post pass's.
        let resolved = self.taa.as_ref().map_or(&self.post.scene, crate::taa::Taa::raw);
        let glass = self.glass.as_ref().is_some_and(|g| g.active());
        // The effects' draws over the kept frame, if any this frame.
        let effects = !self.late_effects()
            && self.effects.as_ref().is_some_and(|effects| {
                self.particles.as_ref().is_some_and(|p| !p.is_empty()) || effects.precipitating()
            });
        let stats = match &self.screen_reflection {
            // The glass reads the resolved frame: resolve into its own, then draw it over the kept frame. The effects
            // read the depth, so they go over the kept frame too.
            None if glass || effects => {
                let scene = match glass {
                    true => self.glass.as_ref().and_then(|g| g.own_scene()).expect("made above"),
                    false => resolved,
                };
                let (stats, _) =
                    self.draw_scene(encoder, [scene, &self.depth_view], view_projection, View::Main, [true; 2]);
                span(profiler, encoder, "scene", t);
                let t = mark(profiler, encoder);
                self.draw_over(encoder, resolved, scene, scene);
                span(profiler, encoder, "particles, glass, rain", t);
                stats
            }
            // The post pass reads the depth (the metering, the light shafts and the lamps' beams).
            None => {
                let (stats, _) =
                    self.draw_scene(encoder, [resolved, &self.depth_view], view_projection, View::Main, [false, true]);
                span(profiler, encoder, "scene", t);
                stats
            }
            Some(ssr) => {
                let levels = [&ssr.levels[0], &self.depth_view];
                let (stats, later) = self.draw_scene(encoder, levels, view_projection, View::Main, [true; 2]);
                span(profiler, encoder, "scene", t);
                let t = mark(profiler, encoder);
                self.draw_reflections(encoder, ssr, resolved, view_projection, &later);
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
            glass.compute(&self.device, encoder);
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
            glass.draw(&self.device, &mut pass, lens, (&self.mirrors.view, &self.mirrors.uniform));
        }
    }

    /// Whether the rain and the particles go over the temporal anti-aliasing's resolve rather than into the frame it
    /// gathers: they write no depth, so the history cannot carry them (they would smear and fade).
    pub(super) fn late_effects(&self) -> bool {
        self.taa.is_some() && self.effects.is_some()
    }

    /// Draws the rain and the particles over the resolved `scene`, in the unjittered view: on a tall frame the mist
    /// and the soft billboards at half its size (`crate::particle_target`).
    fn draw_late_effects(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scene: &wgpu::TextureView,
        view_projection: Mat4,
        mist_laid: bool,
    ) {
        let (particles, lamps) = (self.particles.as_ref(), self.lamps_light());
        let reduced = self.particle_target.as_ref().zip(self.effects.as_ref()).is_some_and(|(target, effects)| {
            let [scene, depth] = [scene, &self.depth_view];
            target.draw((&self.queue, encoder), [scene, depth], effects, particles, lamps, view_projection, mist_laid)
        });
        if !reduced {
            self.draw_effects(&mut crate::particle_target::effects_pass(encoder, scene, &self.depth_view));
        }
    }

    /// Draws the rain and the particles into `pass`, which reads the depth: lit and soft with the effects
    /// ([`Enhance::particles`](super::Enhance::particles)), else the particles as the game's.
    pub(super) fn draw_effects(&self, pass: &mut wgpu::RenderPass<'_>) {
        match &self.effects {
            Some(effects) => {
                effects.draw_rain(pass);
                if let Some(particles) = &self.particles {
                    particles.draw_soft(pass, effects.group(), self.lamps_light());
                }
            }
            None => {
                if let Some(particles) = &self.particles {
                    particles.draw(pass);
                }
            }
        }
    }

    /// Draws the sky and the meshes `view` shows of `view_projection` into `[target, depth]`. `keep` is whether
    /// passes follow that draw over the frame (the particles, then, are theirs), and whether the depth is stored after
    /// the pass (the reflections, the effects and the post pass read it). Gives the meshes of the car's glass it left
    /// for [`Renderer::draw_car_glass`].
    pub(super) fn draw_scene(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        [target, depth]: [&wgpu::TextureView; 2],
        view_projection: Mat4,
        view: View,
        keep: [bool; 2],
    ) -> (FrameStats, Vec<(&GpuMesh, f32)>) {
        let depth_store = if keep[1] { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard };
        // The temporal anti-aliasing's mask starts clear (`pipelines::alpha_writes`).
        let colour_clear = match view == View::Main && self.taa.is_some() {
            true => wgpu::Color { a: 0.0, ..CLEAR_COLOR },
            false => CLEAR_COLOR,
        };
        let mut stats = FrameStats::default();
        // With the sun's mask the main view's prepass is a pass of its own, whose depth the mask is worked out from
        // before the rest is drawn over it.
        let masked = view == View::Main && self.sun_mask.on();
        let cloud_volume = self.cloud_volume_shown();
        let faces_hidden = self.cloud_faces_hidden();
        // The clouds march before the stage is drawn; with the mask after the prepass, whose depth they skip.
        let draw_clouds = |encoder: &mut wgpu::CommandEncoder, depth_fresh: bool| {
            if view == View::Main && cloud_volume {
                let (eye, _) = self.camera(view_projection);
                let aim = (eye, view_projection * Mat4::from_translation(eye));
                let frame = (&self.frames[0].bind_group, &self.atmosphere);
                self.cloud_volume.draw(&self.queue, encoder, frame, aim, depth_fresh);
            }
        };
        if !masked {
            draw_clouds(encoder, false);
        }
        // The grass made on the GPU for this view (the main view's before its frame, `Renderer::draw_frame`).
        let grass_view = match view {
            View::Main => Some(0),
            View::Mirror { side } => Some(1 + usize::from(side)),
            _ => None,
        };
        let grass =
            self.grass_made.as_ref().zip(grass_view).map(|(made, slot)| (made, slot, &self.meshes[made.mesh].draws[0]));
        if let Some((made, slot, _)) = grass.filter(|_| view != View::Main) {
            made.make(encoder, &self.queue, slot, view_projection);
        }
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
                Self::stage_pass(encoder, frame.clone(), depth, wgpu::Operations { load: clear, store: depth_store })
            }
        };
        let shown = self.shown(view_projection, view, &mut stats);
        // The sky lies behind everything, so it is drawn after the opaque meshes, where they left the clear depth (its
        // pipelines' `Equal` test at the viewport's depth 0): the frame is the same as with the sky first, but the
        // pixels they cover are not shaded. It goes in before the first mesh it could show through, one that blends or
        // writes no depth. The backdrop (the world-anchored sky faces but a sky dome) goes in last, at its own depth
        // (`uniforms::BACKDROP_NEAR` at the least), over the sky and what lies farther: its faces hide each other by their
        // depth, not by their order (560 Nechanice's far tree-line strip painted over its near one), and the stage
        // within the game's reach is never covered.
        let (sky, shown): (Vec<_>, Vec<_>) = shown
            .into_iter()
            .filter(|(mesh, _)| !(faces_hidden && mesh.anchor == Anchor::Camera))
            .partition(|(mesh, _)| mesh.layer == Layer::Sky);
        let (backdrop, sky): (Vec<_>, Vec<_>) =
            sky.into_iter().partition(|(mesh, _)| mesh.anchor == Anchor::World && !mesh.sky_dome);
        let behind = shown
            .iter()
            .position(|(mesh, _)| mesh.draws.iter().any(|draw| draw.pipeline.blend || !draw.pipeline.depth_write))
            .unwrap_or(shown.len());
        // The main view lays the alpha-tested draws' depth first ([`DrawPass`]), within [`PREPASS_REACH`]; with the
        // sun's mask all the world's opaque draws (the camera-anchored ones are in another frame). Depth only, so in
        // any order: by pipeline and bind group, for fewer switches.
        let laid = |mesh: &GpuMesh, distance: f32| {
            view == View::Main && if masked { mesh.anchor == Anchor::World } else { distance <= PREPASS_REACH }
        };
        let inside = self.in_car(view);
        // In the car with the screen-space reflections the car's glass ([`car_glass`]) goes in once the rays are
        // traced ([`Renderer::draw_car_glass`]): where it covers the stage the frame's depth is the stage's, and a ray
        // that met it there read the glass's colour (the Lancer's red sun strip in the puddles far ahead).
        let glass_later = view == View::Main && inside && self.screen_reflection.is_some();
        let mut bound = Bound::new(&self.buffers);
        pass.set_bind_group(2, self.sun_mask.group(), &[]);
        let mut prepass: Vec<_> = shown
            .iter()
            .filter(|&&(mesh, distance)| laid(mesh, distance))
            .flat_map(|&(mesh, distance)| {
                // The car's lit draws only outside it, but for the cabin's interior set inside it (its contact shading).
                let draws = mesh.draws.iter().filter(move |draw| {
                    draw.lod.shows(distance) && !(inside && draw.views.is_some() && !draw.pipeline.cabin())
                });
                draws.filter_map(move |draw| Some((mesh, draw, &draw.prepassed.as_ref()?[0])))
            })
            .collect();
        prepass.sort_by(|(_, a, a_pipeline), (_, b, b_pipeline)| (a_pipeline, &a.group).cmp(&(b_pipeline, &b.group)));
        for (mesh, draw, pipeline) in prepass {
            pass.set_bind_group(0, &self.frames[frame_index(mesh.anchor, mesh.layer)].bind_group, &[]);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, &draw.group, &[]);
            bound.draw(&mut pass, mesh, draw);
        }
        if let Some((made, slot, draw)) = grass.filter(|_| view == View::Main) {
            if let Some([pipeline, _]) = &draw.prepassed {
                pass.set_bind_group(0, &self.frames[frame_index(Anchor::World, Layer::Solid)].bind_group, &[]);
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, &draw.group, &[]);
                made.draw(&mut pass, slot);
                bound.unbind();
            }
        }
        if masked {
            drop(pass);
            self.sun_mask.draw(encoder, &self.queue, &self.frames[0].bind_group, view_projection);
            draw_clouds(encoder, true);
            pass = Self::stage_pass(
                encoder,
                frame,
                depth,
                wgpu::Operations { load: wgpu::LoadOp::Load, store: depth_store },
            );
            pass.set_bind_group(2, self.sun_mask.group(), &[]);
            bound = Bound::new(&self.buffers);
        }
        // The lit opaque draws (the car's, the characters') go in before the shaded stage draws, whose depth test
        // (`Equal` to the prepass) then fails under them: the ground beneath the car is not shaded to be painted over.
        // In a mirror's pass (no prepass) the cabin and the flank hide most of the stage seen from in the car.
        let laid_first = view == View::Main || view.mirror();
        let opaque_lit =
            |draw: &GpuDraw| draw.bind.shade.is_some() && !draw.pipeline.blend && draw.pipeline.depth_write;
        let lamps_light = self.lamps_light() && view != View::Probe;
        let mut draw_meshes =
            |pass: &mut wgpu::RenderPass<'_>, bound: &mut Bound<'_>, meshes: &[(&GpuMesh, f32)], lit_first: bool| {
                for &(mesh, distance) in meshes {
                    stats.meshes_drawn += usize::from(!lit_first);
                    pass.set_bind_group(0, &self.frames[frame_index(mesh.anchor, mesh.layer)].bind_group, &[]);
                    for draw in mesh.draws.iter().filter(|draw| draw.lod.shows(distance)) {
                        if (laid_first && opaque_lit(draw)) != lit_first || (glass_later && car_glass(mesh, draw)) {
                            continue;
                        }
                        let after_prepass = draw.prepassed.is_some() && laid(mesh, distance);
                        pass.set_pipeline(pipeline_of(draw, inside, lamps_light, after_prepass));
                        pass.set_bind_group(1, &draw.group, &[]);
                        bound.draw(pass, mesh, draw);
                        stats.draws += 1;
                        stats.triangles += draw.indices.len() / 3 * mesh.instances.as_ref().map_or(1, |r| r.len());
                    }
                }
            };
        if laid_first {
            let lit: Vec<_> = shown.iter().copied().filter(|(mesh, _)| mesh.draws.iter().any(opaque_lit)).collect();
            draw_meshes(&mut pass, &mut bound, &lit, true);
        }
        draw_meshes(&mut pass, &mut bound, &shown[..behind], false);
        // The grass made on the GPU, with the opaque stage (in the main view over the depth its prepass laid).
        if let Some((made, slot, draw)) = grass {
            pass.set_bind_group(0, &self.frames[frame_index(Anchor::World, Layer::Solid)].bind_group, &[]);
            pass.set_pipeline(pipeline_of(draw, inside, lamps_light, view == View::Main && draw.prepassed.is_some()));
            pass.set_bind_group(1, &draw.group, &[]);
            made.draw(&mut pass, slot);
            bound.unbind();
        }
        let size = depth.texture().size();
        let (width, height) = (size.width as f32, size.height as f32);
        pass.set_viewport(0.0, 0.0, width, height, 0.0, 0.0);
        pass.set_pipeline(&self.sky);
        pass.set_bind_group(0, &self.frames[1].bind_group, &[]);
        pass.set_bind_group(1, self.cloud_volume.sky_group(), &[]);
        pass.draw(0..3, 0..1);
        draw_meshes(&mut pass, &mut bound, &sky, false);
        pass.set_viewport(0.0, 0.0, width, height, 0.0, 1.0);
        draw_meshes(&mut pass, &mut bound, &backdrop, false);
        draw_meshes(&mut pass, &mut bound, &shown[behind..], false);
        // The marks lie on the ground, so the car's reflection cube shows them too (ours). Each cube face is its own
        // submission, so the marks' view written here is the face's.
        let (light, lamps) = (self.mark_light(), self.air_lamps());
        if let Some(marks) = &self.skid_marks {
            marks.draw(&mut pass, &self.queue, view_projection, light, lamps);
        }
        if let Some(shadow) = &self.car_shadow {
            shadow.draw(&mut pass, &self.queue, view_projection, light, lamps);
        }
        if let Some(bulbs) = &self.lamp_bulbs {
            bulbs.draw(&mut pass, &self.queue, view_projection, size.height, self.lamp_glow());
        }
        // The main view without reflections ends here; with them, the particles go over the reflections. The mirrors
        // draw the game's particles, unless the effects are on: then theirs go in the soft pass after the scene's
        // (`Renderer::draw_mirrors`), as the main view's, for the wheel spray's wisps are made for it.
        let flat_mirror = view.mirror() && self.effects.is_none();
        if let (Some(particles), true) =
            (&self.particles, (view == View::Main && !keep[0] && !self.late_effects()) || flat_mirror)
        {
            particles.draw(&mut pass);
        }
        let glass =
            shown.into_iter().filter(|&(mesh, _)| glass_later && mesh.draws.iter().any(|draw| car_glass(mesh, draw)));
        (stats, glass.collect())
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
            pass.set_bind_group(0, &self.frames[frame_index(mesh.anchor, mesh.layer)].bind_group, &[]);
            for draw in mesh.draws.iter().filter(|draw| draw.lod.shows(distance) && car_glass(mesh, draw)) {
                // Not laid by the prepass, which takes only draws that write depth.
                pass.set_pipeline(pipeline_of(draw, true, lamps_light, false));
                pass.set_bind_group(1, &draw.group, &[]);
                bound.draw(&mut pass, mesh, draw);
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
    /// lamps light the volume (the car's and the nearest stage lamps', shadowed by the headlights' map), so the
    /// beams' pass stays off: the stage lamps that light the air today keep working in the volume.
    fn volume_params(&self, view_projection: Mat4) -> crate::volumetrics::Params {
        let eye = camera::eye(view_projection);
        let strength = crate::light_shafts::sun_strength(&self.atmosphere).unwrap_or(0.0);
        // The sky's light following the day's light, as the analytic fog's sky. After dark the night sky's own:
        // the fog's colour is a stale daytime value then, the moon's light alone some fifteen times too bright.
        // The sky's tables dim with the day's level once the pre-exposure stops, as the stage's light does. They
        // hold the up-irradiance; the haze scatters the horizon's light, so back to the horizon by `HORIZON`,
        // times the fog's `MIST_SKY` share, as the analytic fog's.
        let level = self.game_light().1;
        let fog_volume = crate::height_fog::is_volume(&self.atmosphere);
        let mist_sky = crate::light_shafts::MIST_SKY[usize::from(fog_volume)];
        // Where the tables hold the day's sky the light pass samples the haze per froxel (`haze_table` in
        // `volume.wgsl`), and the fitted ambient below is only the fallback for the first frames. At night the
        // moonlit haze stays out (a night fog volume takes the clear branch's dim moonlit up-irradiance).
        let haze_table = f32::from(u8::from(!self.atmosphere.night && self.day_light().is_some()));
        let ambient = match self.day_light() {
            Some(day) if fog_volume && !self.atmosphere.night => {
                Vec3::new(day.horizon[0], day.horizon[1], day.horizon[2]) * level * mist_sky
            }
            Some(day) => Vec3::new(day.sky[0], day.sky[1], day.sky[2]) * level * crate::volumetrics::HORIZON * mist_sky,
            None if self.atmosphere.night => crate::atmosphere::NIGHT_ZENITH * self.atmosphere.night_level(),
            None => self.atmosphere.zenith() * self.game_light().1,
        };
        let (matrices, splits, shade) =
            self.cascades.as_ref().map_or(([Mat4::IDENTITY; 4], [f32::INFINITY; 4], 0.0), |c| {
                let (m, s) = (c.matrices, crate::sun::SPLITS);
                ([m[0], m[1], m[2], c.far], [s[0], s[1], s[2], crate::sun::FAR_REACH], 1.0)
            });
        // The lamps light the air where the beams' pass would draw them: only while the sun does not march
        // (`air_sun`; at dusk with the sun up the analytic frame shows the sun's shafts, not the beams).
        let sun_marches = self.skylight_on() && self.day_light().is_some() && strength > 0.0;
        let (lamps, (street_light, street)) = if sun_marches {
            ([super::LampUniform::default(); super::MAX_LAMPS], ([0.0; 4], [[0.0; 4]; 2 * super::MAX_STREET]))
        } else {
            (self.air_lamps(), self.street_lamps(eye, crate::effects::AIR_STREET))
        };
        // Without the shadows the lamps light unshadowed, as the beams did.
        let lamp = self.lamp_matrix.filter(|_| self.enhance.lighting).unwrap_or(Mat4::ZERO);
        crate::volumetrics::Params {
            sun_direction: self.atmosphere.sun_direction,
            sun_strength: strength,
            ambient,
            height_fog: crate::height_fog::uniform(&self.atmosphere, self.fog_ground.as_ref(), eye),
            base_air: crate::light_shafts::air(&self.atmosphere),
            splits: [splits[0], splits[1], splits[2]],
            far_reach: splits[3],
            matrices,
            shade,
            clouds: self.shadow_params.get(),
            lamps,
            lamp_matrix: lamp,
            street_light,
            street,
            mist_sky,
            haze_table,
        }
    }

    /// The sun's march through the air ([`crate::light_shafts::Sun`]): with the sky's tables by day under a sky
    /// that is not overcast, the sun's colour from them and its cascades (`None` without them: no shade). `None`
    /// where the sun does not march (night, overcast, still down): the lamps' beams draw instead, or nothing.
    fn air_sun(&mut self, view_projection: Mat4) -> Option<crate::light_shafts::Sun> {
        let strength = crate::light_shafts::sun_strength(&self.atmosphere)?;
        let day = self.day_light()?;
        let (eye, _) = self.camera(view_projection);
        let (matrices, splits, shade) =
            self.cascades.as_ref().map_or(([Mat4::IDENTITY; 4], [f32::INFINITY; 4], 0.0), |c| {
                let (m, s) = (c.matrices, crate::sun::SPLITS);
                ([m[0], m[1], m[2], c.far], [s[0], s[1], s[2], crate::sun::FAR_REACH], 1.0)
            });
        let frame = self.air_frame;
        self.air_frame = self.air_frame.wrapping_add(1);
        Some(crate::light_shafts::Sun {
            inverse_view_projection: view_projection.inverse(),
            eye,
            direction: self.atmosphere.sun_direction,
            colour: Vec3::new(day.sun[0], day.sun[1], day.sun[2]),
            strength,
            height_fog: crate::height_fog::uniform(&self.atmosphere, self.fog_ground.as_ref(), eye),
            fog_volume: crate::height_fog::is_volume(&self.atmosphere),
            base_air: crate::light_shafts::air(&self.atmosphere),
            matrices,
            splits,
            shade,
            clouds: self.shadow_params.get(),
            frame,
        })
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

    /// The light on the skid marks and the car's shadow decal, whose colours are the game's for the lit ground (ours):
    /// at night the moon's (`Atmosphere::moonlight`), at dusk the fading day's.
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

    /// The meshes `view` shows of `view_projection`, each with its distance for the level of detail: the distance to the
    /// box centre (`Lod`); a mesh with no bounds has no levels.
    fn shown(&self, view_projection: Mat4, view: View, stats: &mut FrameStats) -> Vec<(&GpuMesh, f32)> {
        let with_car = view.with_car();
        let (eye, forward) = self.camera(view_projection);
        let frustum = Frustum::from_view_projection(view_projection);
        let mut shown = Vec::new();
        for mesh in self.meshes.iter().filter(|mesh| mesh.shown_in(view)) {
            if !with_car && mesh.draws.iter().any(|draw| draw.bind.shade.is_some()) {
                continue;
            }
            // The reflection cube draws what lies in the cells near its centre, and no interactive props, as the
            // game's (`visibility::near_cube`); the meshes without a cell keep the surroundings cube's reach (ours).
            // Nor the grass (`Lod::Close`, made on the GPU for the main view and the mirrors): under a texel of the cubes.
            let grass = mesh.draws.iter().all(|draw| draw.lod == Lod::Close);
            if (view == View::Reflection && mesh.cell_far_from(eye))
                || (matches!(view, View::Reflection | View::Probe) && mesh.interactive.is_some())
                || grass
            {
                stats.meshes_culled += 1;
                continue;
            }
            // The backdrop's pieces, which have no bounds (no reach, no levels), outside the view draw nothing.
            if mesh.backdrop_bounds.is_some_and(|(center, half_extent)| !frustum.intersects_box(center, half_extent)) {
                stats.meshes_culled += 1;
                continue;
            }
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
                let (distance, radius) = (center.distance(eye), half_extent.length());
                if reach.is_some_and(|reach| distance - radius > reach)
                    || (view.surroundings() && reflection::tiny(radius, distance))
                {
                    stats.meshes_culled += 1;
                    continue;
                }
            }
            let distance = mesh.bounds.map_or(0.0, |(center, _)| center.distance(eye));
            // The surroundings cube takes the far ground of the blocks around it (ours: it is only read blurred or
            // far), as if past every switch distance, where only the far and the always-drawn lists show
            // (`Lod::shows`). The block under the car keeps its near ground, which lights the car from below.
            // So do the mirrors.
            let far = (view.surroundings() || view.mirror())
                && mesh.bounds.is_some_and(|(_, half_extent)| distance > half_extent.length())
                && mesh.draws.iter().any(|draw| draw.lod == Lod::Far);
            shown.push((mesh, if far { f32::INFINITY } else { distance }));
        }
        shown
    }
}

/// A draw of the car's or its crew's that writes colour and no depth: the glass, the interior set's sun strip.
fn car_glass(mesh: &GpuMesh, draw: &GpuDraw) -> bool {
    mesh.car && !draw.pipeline.depth_write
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
