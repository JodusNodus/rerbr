//! The car's reflection cube and the screen-space reflections of the water and the wet roads.

use super::depth_pyramid::DepthPyramid;
use super::frame::{mark, span, View};
use super::meshes::{Bound, GpuDraw, GpuMesh};
use super::pipelines::{texture_entry, vertex_layout, TEXTURE};
use super::textures::depth_view;
use super::{depth_binding, ReflectionScale, Renderer, CLEAR_COLOR};
use crate::camera::Frustum;
use crate::coords::{self, FRONT_FACE, NEAR};
use crate::gpu_util::{self, FILTERING};
use crate::profile::Profiler;
use crate::stage::{Bounds, FaceRole, Mesh};
use crate::visibility::within_reach;
use glam::camera::lh::view;
use glam::{Mat4, Vec3};

/// The mip chain's downsampling shader.
pub(crate) const BLIT: &str = include_str!("../blit.wgsl");
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_blit_shader_builds, BLIT);

/// The car's reflection (renderer choice standing in for the game's reflection cube, `notes/formats.md` "Shaders and vertex layouts"): the stage without
/// the car, drawn into a cube map `REFLECTION_SIZE` texels square at the car's centre. All six faces are drawn on the
/// first frame, then one face per frame.
pub(super) const REFLECTION_SIZE: u32 = 128;
/// The reflection cube leaves out the meshes without a visibility cell wholly beyond this, metres (ours; it takes the
/// stage's cells by [`CUBE_REACH`](crate::visibility::CUBE_REACH), and the surroundings cube reaches the main view's
/// [`CELL_REACH`](crate::visibility::CELL_REACH)): at 128 texels a 90 degree face shows a
/// 10 m thing 500 m away as one texel, and on a long stage (RSF 129, 6972 meshes) the far draws cost a face 2-3 ms.
pub(super) const REFLECTION_REACH: f32 = 500.0;

/// Guessed distances in metres for the fine ripples and screen reflections to fade out together.
/// The shader gets the same range in `frame.enhance.xy`.
pub(super) const WATER_DETAIL: [f32; 2] = [12.0, 30.0];

/// Bound the actual water in small groups at load time. Retail rivers have no mesh box and a BTB
/// mesh may include unrelated scenery. Group by centre but keep whole triangles across cell edges.
pub(super) fn water_patches(mesh: &Mesh, indices: &[u32]) -> Box<[Bounds]> {
    // A guessed cell size in metres limits how much empty space a patch can enclose on a bend.
    const CELL: f32 = 8.0;
    let mut cells = std::collections::BTreeMap::new();
    for tri in indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(mesh.vertices[tri[i] as usize].position));
        let centre = (a + b + c) / 3.0;
        let key = [centre.x, centre.z].map(|x| (x / CELL).floor() as i32);
        let (low, high) = cells.entry(key).or_insert((a, a));
        *low = low.min(a).min(b).min(c);
        *high = high.max(a).max(b).max(c);
    }
    cells
        .into_values()
        .map(|(low, high)| Bounds { center: (low + high) * 0.5, half_extent: (high - low) * 0.5 })
        .collect()
}

/// Even one distant draw would start the frame's colour and depth pyramids and composite.
fn nearby_water(patches: &[Bounds], eye: Vec3, frustum: &Frustum) -> bool {
    patches.iter().any(|b| {
        within_reach(eye, b.center, b.half_extent, WATER_DETAIL[1]) && frustum.intersects_box(b.center, b.half_extent)
    })
}

/// The surroundings cube's side at a reflection resolution, texels (128, 192 or 256): the car's paint and glass
/// mirror it at the coat's blur, finer than at [`REFLECTION_SIZE`].
pub(super) fn surroundings_side(scale: ReflectionScale) -> u32 {
    match scale {
        ReflectionScale::Half => REFLECTION_SIZE,
        ReflectionScale::ThreeQuarters => REFLECTION_SIZE * 3 / 2,
        ReflectionScale::Full => REFLECTION_SIZE * 2,
    }
}

/// The surroundings cube's mip levels finer than [`REFLECTION_SIZE`]'s at `side` texels (`CUBE_SHIFT`): 0, 0.58 or 1.
pub(super) fn cube_shift(side: u32) -> f32 {
    (side as f32 / REFLECTION_SIZE as f32).log2()
}

impl Renderer {
    /// Find the reflecting surfaces before choosing the scene target. With only distant water in view
    /// we can draw straight into the resolved frame and avoid copying the entire image.
    pub(super) fn reflecting_draws(&self, view_projection: Mat4) -> Vec<(&GpuMesh, &GpuDraw)> {
        let (eye, forward) = self.camera(view_projection);
        let frustum = Frustum::from_view_projection(view_projection);
        // From the bonnet and bumper views by day the car's paint mirrors what lies ahead on screen. The chase view
        // keeps the surroundings cube, and the cockpit too: some cars' dash and cage are body faces outside the
        // interior set (the Clio Rally3's), whose rays would meet the view through the windscreen.
        let paint = self.day_light().is_some()
            && self.outside_view
            && self.car_bounds().is_some_and(|(low, high)| {
                eye.cmpge(low - CAR_VIEW_MARGIN).all() && eye.cmple(high + CAR_VIEW_MARGIN).all()
            });
        self.reflecting
            .iter()
            .map(|&i| &self.meshes[i])
            .filter(|mesh| {
                ![mesh.bounds, mesh.cull_bounds]
                    .iter()
                    .flatten()
                    .any(|&(center, half)| !frustum.intersects_box(center, half))
                    && !mesh.cell_hidden(eye, forward)
            })
            .flat_map(|mesh| {
                let distance = mesh.bounds.map_or(0.0, |(center, _)| center.distance(eye));
                mesh.draws
                    .iter()
                    .filter(move |draw| {
                        draw.lod.shows(distance)
                            && (reflects(draw, self.wetness) || (paint && draw.casts_shadow && paint_reflects(draw)))
                            && draw.water_patches.as_deref().is_none_or(|patches| nearby_water(patches, eye, &frustum))
                    })
                    .map(move |draw| (mesh, draw))
            })
            .collect()
    }

    /// Draws the screen-space reflections ([`ScreenReflection`]) over the frame `draw_scene` kept, and resolves it into
    /// `target`: the water draws, and in wet weather the wet roads, again at half size (full at a
    /// reflection resolution of 100 %; `fs_reflect`, which hides what lies behind the frame's depth),
    /// then the frame with them laid over is written into `target` (`reflection_composite.wgsl`). The car's glass
    /// `draw_scene` left out (`glass`) goes into the frame in between, unseen by the rays.
    pub(super) fn draw_reflections(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        ssr: &ScreenReflection,
        target: &wgpu::TextureView,
        draws: Vec<(&GpuMesh, &GpuDraw)>,
        glass: &[(&GpuMesh, f32)],
    ) {
        // The glass's lenses also read the levels, even with no reflecting surfaces.
        ssr.halver.halve(encoder, &ssr.levels, &ssr.sources);
        // Nothing reflects in view: the frame as drawn.
        if draws.is_empty() {
            self.draw_car_glass(encoder, &ssr.levels[0], glass);
            let scene = ssr.levels[0].texture();
            encoder.copy_texture_to_texture(
                scene.as_image_copy(),
                target.texture().as_image_copy(),
                wgpu::Extent3d { depth_or_array_layers: 1, ..scene.size() },
            );
            return;
        }
        let cleared = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        ssr.pyramid.build(encoder);
        // At the frame's size the frame's depth culls what lies behind it before the shader runs (`hidden` does at
        // half size): wet 127 chase at 4K 4.6 to 3.9 ms.
        let tested = |tested: bool| {
            tested.then_some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: None,
                stencil_ops: None,
            })
        };
        let split = ssr.trace == Trace::Split;
        let (pipeline, attachments) = match &ssr.surface {
            Some(surface) => (&ssr.surface_pipeline, [cleared(surface), None]),
            None => (
                &ssr.pipelines[usize::from(ssr.trace == Trace::Full)],
                [cleared(&ssr.traced[0]), cleared(&ssr.traced[1])],
            ),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("screen-space reflections"),
            color_attachments: if split { &attachments[..1] } else { &attachments },
            depth_stencil_attachment: tested(matches!(ssr.trace, Trace::Full | Trace::Split)),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.frames[0].bind_group, &[]);
        pass.set_bind_group(2, &ssr.group, &[]);
        let mut bound = Bound::new(&self.buffers);
        let mut group: Option<&wgpu::BindGroup> = None;
        for (mesh, draw) in draws {
            if !group.is_some_and(|held| held == &draw.group) {
                pass.set_bind_group(1, &draw.group, &[]);
                group = Some(&draw.group);
            }
            bound.draw(&mut pass, mesh, draw);
        }
        drop(pass);
        if split {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("screen-space reflections' trace"),
                color_attachments: &ssr.traced.each_ref().map(cleared),
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&ssr.trace_pipeline);
            pass.set_bind_group(0, &self.frames[0].bind_group, &[]);
            pass.set_bind_group(2, &ssr.trace_group, &[]);
            pass.draw(0..3, 0..1);
        }
        // The car's glass the rays did not see, under the composite, which lays the reflections over the frame.
        self.draw_car_glass(encoder, &ssr.levels[0], glass);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("screen-space reflections' composite"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        match &ssr.resolve_group {
            Some(group) => {
                pass.set_pipeline(&ssr.resolve_pipeline);
                pass.set_bind_group(0, &self.frames[0].bind_group, &[]);
                pass.set_bind_group(2, group, &[]);
            }
            None => {
                pass.set_pipeline(&ssr.composite);
                pass.set_bind_group(0, &ssr.composite_group, &[]);
            }
        }
        pass.draw(0..3, 0..1);
    }

    /// Draws the due faces of the reflection cube and of the surroundings cube from the car's centre
    /// ([`REFLECTION_SIZE`]). The reflection cube draws all six until it is complete, then one per frame; the
    /// surroundings cube as [`surroundings_due`] says. Each face goes in its own submission, since the frame uniforms
    /// are rewritten per face; the two cubes share it when they draw the same face, as they share the view. Faces are
    /// drawn into a staging cube and copied into the sampled one, which the frames bind.
    pub(super) fn update_reflection(&self, profiler: &mut Option<Profiler>) {
        // Baked probes stand in for both cubes (`super::probes`), but the car's paint seen from outside by day reflects
        // the surroundings cube (`paint_mirrored` in `shader.wgsl`), and at a full-size reflection resolution from the
        // cockpit too (the bonnet, the cabin's finishes).
        // Not at all with the live reflections off ([`Rate::OFF`](crate::mirrors::Rate::OFF)).
        let off = self.enhance.reflection_rate.off();
        let paint = !off
            && (self.outside_view || self.enhance.reflection_scale == ReflectionScale::Full)
            && self.day_light().is_some();
        let Some((low, high)) = self.car_bounds().filter(|_| !self.probes.baked || paint) else {
            return;
        };
        let eye = (low + high) * 0.5;
        let s = &self.surroundings;
        // One face every `reflection_rate` frames, a full refresh every six times as many (ours: the cube feeds blurred
        // light and far reflections, which change slowly).
        let every = self.enhance.reflection_rate.every();
        let surroundings = if off { 0 } else { surroundings_due(s.skipped.get(), s.at.get(), eye, every) };
        s.skipped.set(if surroundings == 0 { s.skipped.get() + 1 } else { 0 });
        if surroundings > 0 {
            s.at.set(Some(eye));
        }
        // Each cube's due faces run on from the last one it drew.
        let cubes = [
            (
                &self.reflection,
                View::Reflection,
                "reflection cube face",
                match (self.probes.baked, self.reflection.drawn.get()) {
                    (true, _) => 0,
                    (false, 0..6) => 6,
                    (false, _) => 1,
                },
            ),
            (s, View::Surroundings, "surroundings cube face", surroundings),
        ]
        .map(|(r, view, label, count)| (r, view, label, r.drawn.get() % 6, count));
        for face in 0..6 {
            let due = || cubes.iter().filter(|&&(.., first, count)| (face + 6 - first) % 6 < count);
            if due().next().is_none() {
                continue;
            }
            let (view_projection, sky_view_projection) = face_views(eye, face);
            self.write_frames(view_projection, sky_view_projection, None, View::Reflection, REFLECTION_SIZE);
            let mut encoder = self.device.create_command_encoder(&Default::default());
            for &(r, view, label, ..) in due() {
                let t = mark(profiler, &mut encoder);
                self.draw_face(&mut encoder, r, view, face, view_projection);
                span(profiler, &mut encoder, label, t);
                r.drawn.set(r.drawn.get() + 1);
            }
            self.queue.submit([encoder.finish()]);
        }
    }

    /// Draws `view` of `view_projection` into face `face` of `r`'s sampled cube and fills its mip levels.
    pub(super) fn draw_face(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        r: &Reflection,
        view: View,
        face: u32,
        view_projection: Mat4,
    ) {
        self.draw_scene(encoder, [&r.faces[face as usize], &r.depth], view_projection, view, false, r.size, &mut None);
        let layer = wgpu::TexelCopyTextureInfo {
            texture: &r.staging,
            mip_level: 0,
            origin: wgpu::Origin3d { x: 0, y: 0, z: face },
            aspect: wgpu::TextureAspect::All,
        };
        encoder.copy_texture_to_texture(
            layer,
            wgpu::TexelCopyTextureInfo { texture: &r.cube, ..layer },
            wgpu::Extent3d { width: r.size, height: r.size, depth_or_array_layers: 1 },
        );
        r.halver.halve(encoder, &r.mips[face as usize], &r.sources[face as usize]);
    }
}

/// The view and the sky's view (rotation only) of cube face `face` ([`CUBE_FACES`]) from `eye`.
pub(super) fn face_views(eye: Vec3, face: u32) -> (Mat4, Mat4) {
    let (direction, up) = CUBE_FACES[face as usize];
    let projection = coords::reversed(std::f32::consts::FRAC_PI_2, 1.0, NEAR);
    (projection * view::look_to_mat4(eye, direction, up), projection * view::look_to_mat4(Vec3::ZERO, direction, up))
}

/// How far the cube's centre may move from where the surroundings cube last drew a face before it draws all six
/// again, metres (ours): a seek, a teleport or a cut to another car, never driving between two faces.
const SURROUNDINGS_SNAP: f32 = 50.0;
/// The fewest texels across a mesh's bounds a surroundings cube face draws ([`tiny`], ours).
const TINY_TEXELS: f32 = 2.0;

/// How many faces of the surroundings cube are due with its centre at `eye`, after `skipped` frames without one since
/// its last face, drawn at `at` (`None`: none yet): all six on the first frame and after a jump past
/// [`SURROUNDINGS_SNAP`], else one every `every` frames.
pub(super) fn surroundings_due(skipped: u32, at: Option<Vec3>, eye: Vec3, every: u32) -> u32 {
    match at {
        Some(at) if at.distance(eye) <= SURROUNDINGS_SNAP => u32::from(skipped + 1 >= every),
        _ => 6,
    }
}

/// Whether a mesh whose bounds reach `radius` from their centre, `distance` from a cube face's eye, spans under
/// [`TINY_TEXELS`] of a 90 degree face of [`REFLECTION_SIZE`] texels: a face spans 2 at unit depth, the mesh about
/// `2 radius / distance`.
pub(super) fn tiny(radius: f32, distance: f32) -> bool {
    radius * (REFLECTION_SIZE as f32) < TINY_TEXELS * distance
}

/// Whether a draw gets screen-space reflections: water, and the wet roads in wet weather (`wetness` 1).
pub(super) fn reflects(draw: &GpuDraw, wetness: f32) -> bool {
    draw.bind.water || (wetness >= 1.0 && draw.wet_road)
}

/// Whether a draw is clear-coated paint, which gets screen-space reflections in the views from the car when it is the
/// car's (ours, `painted` in `ssr.wgsl`, which picks its faces): an opaque body face whose class reflects.
pub(super) fn paint_reflects(draw: &GpuDraw) -> bool {
    draw.pipeline.depth_write
        && draw.bind.shade.as_ref().is_some_and(|s| {
            s.role == FaceRole::Body && s.glow.is_none() && s.finish.is_none() && s.fresnel_max * s.kf > 0.0
        })
}

/// How far outside the car's bounds the eye may be for the view to count as one from the car (the bumper's), metres.
const CAR_VIEW_MARGIN: f32 = 0.5;

/// Screen-space reflections (renderer choice, `fs_reflect` in `shader.wgsl`): the frame is resolved into `scene`
/// first, then the reflecting draws are drawn again at half size (full at a reflection resolution of 100 %)
/// with `pipeline`, which reads `scene` and the depth (`group`) and writes what their reflected rays hit on screen and
/// their depth into `traced`; `composite` lays that over the frame (`composite_group`).
pub(super) struct ScreenReflection {
    /// The trace at half size, and at the frame's (depth-tested).
    pipelines: [wgpu::RenderPipeline; 2],
    /// [`Trace::Split`]: the surfaces at the frame's size (`fs_surface`) and the rays from them (`fs_trace`).
    surface_pipeline: wgpu::RenderPipeline,
    trace_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    /// The resolved frame's levels ([`SCENE_MIPS`]): the frame, then ever blurrier halvings of it, for glossy
    /// reflections.
    pub(super) levels: Vec<wgpu::TextureView>,
    /// All the levels, for the glass's lenses.
    pub(super) scene: wgpu::TextureView,
    pub(super) sources: Vec<wgpu::BindGroup>,
    pub(super) halver: Halver,
    group: wgpu::BindGroup,
    /// `group` with the surfaces ([`Trace::Split`]).
    trace_group: wgpu::BindGroup,
    /// The traced reflections times their weights, the weights ([`TRACED`]), and the surfaces' depths.
    traced: [wgpu::TextureView; 3],
    /// [`Trace::Split`]'s surfaces at the frame's size.
    surface: Option<wgpu::TextureView>,
    composite: wgpu::RenderPipeline,
    composite_layout: wgpu::BindGroupLayout,
    composite_group: wgpu::BindGroup,
    /// [`Trace::Split`]'s composite (`fs_resolve`).
    resolve_pipeline: wgpu::RenderPipeline,
    resolve_layout: wgpu::BindGroupLayout,
    resolve_group: Option<wgpu::BindGroup>,
    /// The reflection resolution is 100 % ([`Trace::of`]).
    full: bool,
    /// How the rays are traced now.
    trace: Trace,
    /// The frame's depth pyramid, which the rays traverse.
    pyramid: DepthPyramid,
}

/// The depth pyramid's binding ([`DepthPyramid`]): unfilterable 32-bit levels.
const PYRAMID: wgpu::BindingType = gpu_util::unfiltered(wgpu::TextureViewDimension::D2);
/// The resolved frame's mip levels for the screen-space reflections.
const SCENE_MIPS: u32 = 6;
/// The most the screen-space reflections' levels above the frame's hold, renderer units (`REFLECTED_CAP` in
/// `ssr.wgsl`, which caps the rays' hits as well).
const REFLECTED_CAP: f32 = 256.0;
/// The traced reflections' format, and their depths'.
const TRACED: [wgpu::TextureFormat; 3] =
    [wgpu::TextureFormat::Rgba16Float, wgpu::TextureFormat::R32Float, wgpu::TextureFormat::Rgba16Float];
/// The composite's shader (`reflection_composite.wgsl`).
const COMPOSITE: &str = include_str!("../reflection_composite.wgsl");
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_reflection_composite_shader_builds, COMPOSITE);

impl ScreenReflection {
    /// `shader` with the stage draws' vertex entry point ([`vertex_entry`](super::pipelines::vertex_entry)) and the
    /// fragment entry point (`fs_reflect` in `ssr.wgsl`), `rays` a pixel and the pyramid's cells a ray visits
    /// ([`Reflections::rays`](super::Reflections::rays)). `full`: the reflection resolution is 100 % ([`Trace::of`]).
    /// `contact`: the stage draws' contact shading, which the car's draws read when `masked` (`SUN_MASK`).
    /// `relief`: the road's relief under its water (`Enhance::relief`, `RELIEF`), as the stage's draws take it.
    pub(super) fn new(
        device: &wgpu::Device,
        (shader, vertex, fragment, [rays, steps]): (&wgpu::ShaderModule, &str, &str, [u32; 2]),
        [frame_layout, texture_layout]: [&wgpu::BindGroupLayout; 2],
        format: wgpu::TextureFormat,
        size: (u32, u32),
        (depth, contact, masked): (&wgpu::TextureView, &wgpu::TextureView, bool),
        (full, relief): (bool, bool),
    ) -> ScreenReflection {
        let pyramid = DepthPyramid::new(device, size, depth);
        let entries = [
            texture_entry(0, TEXTURE),
            texture_entry(1, depth_binding()),
            texture_entry(2, PYRAMID),
            texture_entry(3, TEXTURE),
            texture_entry(4, TEXTURE),
        ];
        let constants = [
            ("SSR_RAYS", f64::from(rays)),
            ("SSR_ITERATIONS", f64::from(steps)),
            ("PAINT_CONTACT", f64::from(u8::from(masked))),
            ("RELIEF", f64::from(u8::from(relief))),
        ];
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("screen-space reflections"),
            entries: &entries,
        });
        let pipeline_layout = gpu_util::pipeline_layout(
            device,
            "screen-space reflections",
            &[Some(frame_layout), Some(texture_layout), Some(&layout)],
        );
        // Without and with the frame's depth (reversed: nearer or level passes), for half and full size.
        let pipelines = [false, true].map(|tested| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("screen-space reflections"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: &[Some(vertex_layout())],
                },
                primitive: wgpu::PrimitiveState {
                    front_face: FRONT_FACE,
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: tested.then(|| gpu_util::depth_state(false, wgpu::CompareFunction::GreaterEqual)),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    // The reflecting layers (an RSF road's decals over it) blend over each other as they did over the
                    // frame: from transparent, the colour comes out premultiplied by the weight.
                    targets: &[
                        Some(wgpu::ColorTargetState {
                            format: TRACED[0],
                            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                        Some(TRACED[1].into()),
                    ],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        let surface_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen-space reflections' surfaces"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers: &[Some(vertex_layout())],
            },
            primitive: wgpu::PrimitiveState {
                front_face: FRONT_FACE,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(gpu_util::depth_state(false, wgpu::CompareFunction::GreaterEqual)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_surface"),
                compilation_options: Default::default(),
                // The top layer's surface, the weights blended over each other as the trace's.
                targets: &[Some(wgpu::ColorTargetState {
                    format: SURFACE,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent::REPLACE,
                        alpha: wgpu::BlendComponent::OVER,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let trace_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen-space reflections' trace"),
            layout: Some(&gpu_util::pipeline_layout(
                device,
                "screen-space reflections' trace",
                &[Some(frame_layout), None, Some(&layout)],
            )),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_screen"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_trace"),
                compilation_options: wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() },
                targets: &[Some(TRACED[0].into()), Some(TRACED[1].into()), Some(TRACED[2].into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let label = "screen-space reflections' composite";
        let composite_layout = gpu_util::layout(device, label, &[TEXTURE, PYRAMID, depth_binding(), TEXTURE]);
        let module = gpu_util::shader(device, label, COMPOSITE);
        let composite = gpu_util::full_screen_pipeline(
            device,
            label,
            &module,
            ("vs_composite", "fs_composite"),
            &[&composite_layout],
            // Every pixel written: the frame with its reflection laid over.
            &[Some(format.into())],
            &[],
        );
        // The split trace's resolve (`fs_resolve`): the frame's levels and depth, the surfaces and the traced targets.
        let resolve_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("screen-space reflections' resolve"),
            entries: &[
                entries[0],
                entries[1],
                entries[3],
                texture_entry(4, TEXTURE),
                texture_entry(5, PYRAMID),
                texture_entry(6, TEXTURE),
            ],
        });
        let resolve_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen-space reflections' resolve"),
            layout: Some(&gpu_util::pipeline_layout(
                device,
                "screen-space reflections' resolve",
                &[Some(frame_layout), None, Some(&resolve_layout)],
            )),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_screen"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_resolve"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let halver = Halver::new(device, format, Some(REFLECTED_CAP));
        let sized = Self::targets(
            device,
            [&layout, &composite_layout, &resolve_layout],
            format,
            size,
            (depth, contact),
            full,
            &pyramid,
        );
        ScreenReflection {
            pipelines,
            surface_pipeline,
            trace_pipeline,
            layout,
            sources: halver.sources(device, &sized.levels),
            levels: sized.levels,
            scene: sized.scene,
            halver,
            group: sized.group,
            trace_group: sized.trace_group,
            traced: sized.traced,
            surface: sized.surface,
            composite,
            composite_layout,
            composite_group: sized.composite_group,
            resolve_pipeline,
            resolve_layout,
            resolve_group: sized.resolve_group,
            full,
            trace: sized.trace,
            pyramid,
        }
    }

    pub(super) fn resize(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        depth: &wgpu::TextureView,
        contact: &wgpu::TextureView,
    ) {
        self.pyramid.resize(device, size, depth);
        let sized = Self::targets(
            device,
            [&self.layout, &self.composite_layout, &self.resolve_layout],
            format,
            size,
            (depth, contact),
            self.full,
            &self.pyramid,
        );
        self.sources = self.halver.sources(device, &sized.levels);
        (self.levels, self.scene, self.group, self.trace_group) =
            (sized.levels, sized.scene, sized.group, sized.trace_group);
        (self.traced, self.surface, self.composite_group, self.trace) =
            (sized.traced, sized.surface, sized.composite_group, sized.trace);
        self.resolve_group = sized.resolve_group;
    }

    /// The targets for frames of `size`: the resolved frame's levels and the bind group that reads them, `depth` and
    /// `contact` (the stage draws' contact shading, the paint's mirror share, `painted`);
    /// the traced targets ([`Trace`]) and the composite's bind group; `pyramid`'s levels too.
    fn targets(
        device: &wgpu::Device,
        [layout, composite_layout, resolve_layout]: [&wgpu::BindGroupLayout; 3],
        format: wgpu::TextureFormat,
        (width, height): (u32, u32),
        (depth, contact): (&wgpu::TextureView, &wgpu::TextureView),
        full: bool,
        pyramid: &DepthPyramid,
    ) -> FrameTargets {
        let (width, height) = (width.max(1), height.max(1));
        let trace = Trace::of(full, height);
        let (traced_width, traced_height) = trace.size(width, height);
        let mips = SCENE_MIPS.min(width.min(height).ilog2() + 1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("resolved frame"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            // Copied from ([`Renderer::over_attachment`]).
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let levels: Vec<_> = (0..mips)
            .map(|mip| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: mip,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let scene = texture.create_view(&Default::default());
        let surface = (trace == Trace::Split).then(|| {
            gpu_util::target(
                device,
                "screen-space reflections' surfaces",
                (width, height),
                SURFACE,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            )
        });
        // Without the surfaces, the frame's last level stands in (read by nothing).
        let surfaces = surface.as_ref().unwrap_or(&levels[levels.len() - 1]);
        let group_with = |surfaces| {
            gpu_util::bind_group(
                device,
                "screen-space reflections",
                layout,
                &[
                    wgpu::BindingResource::TextureView(&scene),
                    wgpu::BindingResource::TextureView(depth),
                    wgpu::BindingResource::TextureView(&pyramid.view),
                    wgpu::BindingResource::TextureView(surfaces),
                    wgpu::BindingResource::TextureView(contact),
                ],
            )
        };
        let (group, trace_group) = (group_with(&levels[levels.len() - 1]), group_with(surfaces));
        let traced = TRACED.map(|format| {
            gpu_util::target(
                device,
                "screen-space reflections, traced",
                (traced_width, traced_height),
                format,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            )
        });
        let composite_group = gpu_util::bind_group(
            device,
            "screen-space reflections' composite",
            composite_layout,
            &[
                wgpu::BindingResource::TextureView(&traced[0]),
                wgpu::BindingResource::TextureView(&traced[1]),
                wgpu::BindingResource::TextureView(depth),
                wgpu::BindingResource::TextureView(&levels[0]),
            ],
        );
        let resolve_group = surface.as_ref().map(|surface| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("screen-space reflections' resolve"),
                layout: resolve_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&scene) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(surface) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&traced[0]) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&traced[1]) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&traced[2]) },
                ],
            })
        });
        FrameTargets { levels, scene, group, trace_group, traced, surface, composite_group, resolve_group, trace }
    }
}

/// The frame's height up to which a reflection resolution of 100 % traces the reflections at the frame's size, pixels
/// (ours); above it the split trace. Wet 127 chase at 3840x2160, RX 9060 XT: the full-size trace 3.9 ms (2026-11-05).
const FULL_HEIGHT: u32 = 1440;

/// How the reflections are traced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trace {
    /// At half size (below 100 %).
    Half,
    /// At the frame's size, depth-tested.
    Full,
    /// The surfaces at the frame's size, the rays at half from one pixel of each 2x2, laid over by each pixel's own
    /// weight (`fs_surface`, `fs_trace`).
    Split,
}

impl Trace {
    /// The trace for frames of `height` rows.
    fn of(full: bool, height: u32) -> Trace {
        match (full, height <= FULL_HEIGHT) {
            (false, _) => Trace::Half,
            (true, true) => Trace::Full,
            (true, false) => Trace::Split,
        }
    }

    /// The traced targets' size for a frame of `width` by `height`.
    fn size(self, width: u32, height: u32) -> (u32, u32) {
        match self {
            Trace::Full => (width, height),
            Trace::Half | Trace::Split => (width.div_ceil(2), height.div_ceil(2)),
        }
    }
}

/// The split trace's surfaces: normal x and z, kind, weight (`fs_surface`).
const SURFACE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// What [`ScreenReflection::targets`] makes for a frame's size.
struct FrameTargets {
    levels: Vec<wgpu::TextureView>,
    scene: wgpu::TextureView,
    group: wgpu::BindGroup,
    traced: [wgpu::TextureView; 3],
    composite_group: wgpu::BindGroup,
    resolve_group: Option<wgpu::BindGroup>,
    trace_group: wgpu::BindGroup,
    surface: Option<wgpu::TextureView>,
    trace: Trace,
}

/// The cube faces in the order of their layers (+x, -x, +y, -y, +z, -z): the view direction and up of each, as
/// D3D and wgpu lay out cube maps for a left-handed frame.
const CUBE_FACES: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::Y),
    (Vec3::NEG_X, Vec3::Y),
    (Vec3::Y, Vec3::NEG_Z),
    (Vec3::NEG_Y, Vec3::Z),
    (Vec3::Z, Vec3::Y),
    (Vec3::NEG_Z, Vec3::Y),
];

/// A cube drawn around the car ([`REFLECTION_SIZE`]): the car's reflection cube, which holds the game's cells near
/// the car (`View::Reflection`), or the surroundings cube (ours), which holds the stage to the main view's reach for
/// what reads the car's surroundings rather than its paint: the car's light from them (`surroundings` in
/// `shader.wgsl`), the wet road's reflection and the water's missed rays (`View::Surroundings`). Each holds the
/// sampled cube, the staging cube its faces are drawn into (a view per face), the depth target of a face, and how
/// many faces have been drawn. The sampled cube's mip levels, down to 1 texel (blurred surroundings for the car's
/// light, `shader.wgsl`), are made by halving each level into the next: `mips` are the views of each face's levels,
/// `sources` the bind groups that read each level but the last.
pub(super) struct Reflection {
    pub(super) cube: wgpu::Texture,
    /// The side of a face, texels.
    pub(super) size: u32,
    staging: wgpu::Texture,
    faces: [wgpu::TextureView; 6],
    mips: [Vec<wgpu::TextureView>; 6],
    sources: [Vec<wgpu::BindGroup>; 6],
    halver: Halver,
    depth: wgpu::TextureView,
    /// Faces drawn so far ([`Renderer::update_reflection`]).
    pub(super) drawn: std::cell::Cell<u32>,
    /// The surroundings cube's refresh ([`surroundings_due`]): the frames since its last face, and the centre it was
    /// drawn from.
    skipped: std::cell::Cell<u32>,
    pub(super) at: std::cell::Cell<Option<Vec3>>,
}

impl Reflection {
    pub(super) fn new(device: &wgpu::Device, format: wgpu::TextureFormat, side: u32) -> Reflection {
        let mip_levels = side.ilog2() + 1;
        let cube = |label, usage, mip_level_count| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 6 },
                mip_level_count,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let staging =
            cube("car reflection faces", wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, 1);
        let sampled = cube(
            "car reflection",
            // Copied from into the probes (`super::probes`).
            wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            mip_levels,
        );
        let mips = [0, 1, 2, 3, 4, 5].map(|layer| {
            (0..mip_levels)
                .map(|mip| {
                    sampled.create_view(&wgpu::TextureViewDescriptor {
                        dimension: Some(wgpu::TextureViewDimension::D2),
                        base_mip_level: mip,
                        mip_level_count: Some(1),
                        base_array_layer: layer,
                        array_layer_count: Some(1),
                        ..Default::default()
                    })
                })
                .collect::<Vec<_>>()
        });
        let halver = Halver::new(device, format, None);
        let sources = mips.each_ref().map(|levels| halver.sources(device, levels));
        let faces = [0, 1, 2, 3, 4, 5].map(|layer| {
            staging.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer,
                array_layer_count: Some(1),
                ..Default::default()
            })
        });
        Reflection {
            cube: sampled,
            size: side,
            staging,
            faces,
            mips,
            sources,
            halver,
            depth: depth_view(device, (side, side)),
            drawn: std::cell::Cell::new(0),
            skipped: std::cell::Cell::new(0),
            at: std::cell::Cell::new(None),
        }
    }
}

/// Halves a texture level into the next (`blit.wgsl`), to fill mip chains; with a cap, each level at most that in its
/// strongest channel (`fs_blit_capped`).
pub(super) struct Halver {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipeline: wgpu::RenderPipeline,
}

impl Halver {
    pub(super) fn new(device: &wgpu::Device, format: wgpu::TextureFormat, cap: Option<f32>) -> Halver {
        let layout = gpu_util::layout(device, "mip", &[TEXTURE, FILTERING]);
        let sampler = gpu_util::linear_clamp(device, "mip");
        let constants: Vec<_> = cap.map(|cap| ("REFLECTED_CAP", f64::from(cap))).into_iter().collect();
        let module = gpu_util::shader(device, "mip", BLIT);
        let pipeline = gpu_util::full_screen_pipeline(
            device,
            "mip",
            &module,
            ("vs_blit", if cap.is_some() { "fs_blit_capped" } else { "fs_blit" }),
            &[&layout],
            &[Some(format.into())],
            &constants,
        );
        Halver { layout, sampler, pipeline }
    }

    /// The bind groups that read each of `levels` but the last.
    fn sources(&self, device: &wgpu::Device, levels: &[wgpu::TextureView]) -> Vec<wgpu::BindGroup> {
        levels[..levels.len() - 1]
            .iter()
            .map(|view| {
                gpu_util::bind_group(
                    device,
                    "mip",
                    &self.layout,
                    &[wgpu::BindingResource::TextureView(view), wgpu::BindingResource::Sampler(&self.sampler)],
                )
            })
            .collect()
    }

    /// Fills `levels` after the first, each from the one before (`sources`, from [`Halver::sources`]).
    pub(super) fn halve(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        levels: &[wgpu::TextureView],
        sources: &[wgpu::BindGroup],
    ) {
        for (target, source) in levels.iter().skip(1).zip(sources) {
            gpu_util::full_screen_pass(
                encoder,
                "mip",
                target,
                wgpu::LoadOp::Clear(CLEAR_COLOR),
                &self.pipeline,
                &[source],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{camera::FreeFly, stage::testing};

    #[test]
    fn distant_water_and_water_behind_the_camera_do_not_start_reflections_together() {
        let eye = Vec3::Y;
        let camera = FreeFly::looking_along(eye, Vec3::Z);
        let frustum = Frustum::from_view_projection(camera.view_projection(1.0, 16.0 / 9.0));
        let bank = |z| [Vec3::new(-2., 0., z), Vec3::new(2., 0., z), Vec3::new(0., 0., z + 1.)];
        let mesh = testing::flat(&[bank(-5.), bank(90.)], Vec3::Y, Default::default());
        assert!(!nearby_water(&water_patches(&mesh, &mesh.indices), eye, &frustum));
    }

    #[test]
    fn a_long_river_triangle_keeps_the_near_bank_reflecting() {
        let eye = Vec3::Y;
        let camera = FreeFly::looking_along(eye, Vec3::Z);
        let frustum = Frustum::from_view_projection(camera.view_projection(1.0, 16.0 / 9.0));
        let tri = [Vec3::new(-3., 0., 5.), Vec3::new(3., 0., 5.), Vec3::Z * 150.];
        let mesh = testing::flat(&[tri], Vec3::Y, Default::default());
        assert!(nearby_water(&water_patches(&mesh, &mesh.indices), eye, &frustum));
    }

    #[test]
    fn surroundings_snap_then_one_face_every_third_frame() {
        let at = Some(Vec3::ZERO);
        assert_eq!(surroundings_due(0, None, Vec3::ZERO, 3), 6);
        assert_eq!(surroundings_due(0, at, Vec3::X, 3), 0);
        assert_eq!(surroundings_due(1, at, Vec3::X, 3), 0);
        assert_eq!(surroundings_due(2, at, Vec3::X, 3), 1);
        assert_eq!(surroundings_due(0, at, Vec3::X, 1), 1);
        // A seek, teleport or cut to another car redraws the whole cube at once.
        assert_eq!(surroundings_due(0, at, Vec3::new(0.0, 0.0, 50.5), 3), 6);
    }

    #[test]
    fn tiny_under_two_texels() {
        // 2 texels of 128 across 90 degrees: a 1 m sphere (radius) at 64 m.
        assert!(!tiny(1.0, 63.0));
        assert!(tiny(1.0, 65.0));
        assert!(!tiny(10.0, 0.0));
    }
}
