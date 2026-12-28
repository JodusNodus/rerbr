//! The stage meshes on the GPU: their shared vertex and index buffers, their draws, and the updates of the car's
//! and the interactive props' vertices.

use super::pipelines::{Pipe, PipelineKey};
use super::textures::BindKey;
use super::Renderer;
use crate::coords::{interactive_pose_matrix, physics_pose_to_stage};
use crate::gpu_util;
use crate::stage::{Bounds, InteractivePose, Layer, Lod, Mesh, Vertex};
use crate::visibility;
use bytemuck::cast_slice;
use glam::{Mat4, Quat, Vec3};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use wgpu::util::DeviceExt;

/// A mesh's GPU buffers and draws.
pub(super) struct GpuMesh {
    pub(super) bounds: Option<(glam::Vec3, glam::Vec3)>,
    /// Its visibility cell's box ([`Mesh::cell`]).
    pub(super) cell: Option<(glam::Vec3, glam::Vec3)>,
    /// Drawn; [`Renderer::set_visible`] hides the car's parts that a camera view leaves out.
    pub(super) visible: bool,
    /// For the car's parts, whether the outside views would draw it ([`Renderer::set_outside_visible`]): the door
    /// mirrors' passes draw those (`View::Mirror`).
    pub(super) outside: Option<bool>,
    pub(super) layer: Layer,
    /// Where its vertices and indices are ([`Packing`]); its draws' index ranges are in the shared index buffer.
    pub(super) slot: MeshSlot,
    pub(super) draws: Vec<GpuDraw>,
    pub(super) interactive: Option<InteractiveGpu>,
    /// For the car's parts kept in its model space ([`Renderer::set_car_vertices`]), their bounds there: drawn as
    /// instance 1, which the vertex shader places by the car's body (`placed` in `shader.wgsl`).
    pub(super) in_car: Option<(Vec3, Vec3)>,
    /// For a car part kept in its model space that moves on its own, 1 more than its slot among the parts' matrices
    /// ([`Renderer::set_part_matrix`]), which places it instead of the body; else 0.
    pub(super) part: u32,
    /// One of the car's or its crew's meshes ([`Renderer::set_car`]): the car's own shadow map covers them, so the
    /// sun's cascades leave them out.
    pub(super) car: bool,
    /// A sky dome over the stage ([`crate::sky_dome`]): drawn, but no caster (and left out under `Enhance::sky`).
    pub(super) sky_dome: bool,
    /// For the backdrop's meshes (sky faces, which have no `bounds`: the views draw them at the far
    /// plane), the centre and half extents of their vertices, by which the views and the sun's maps cull them.
    pub(super) backdrop_bounds: Option<(Vec3, Vec3)>,
    /// For an instanced mesh, the centre and half extents of its own placements ([`crate::stage::placed::Group::cull`]),
    /// inside `bounds`, by which the views cull it; `bounds` still bands it.
    pub(super) cull_bounds: Option<(Vec3, Vec3)>,
    /// Casts into the sun's near cascades ([`Mesh::sun_cascades`]); the far layer, the lamps' and the bakes take it
    /// either way.
    pub(super) sun_cascades: bool,
    /// An instanced mesh's placements ([`crate::stage::placed`]): its draws are drawn once for each, from the pack's
    /// instance buffer ([`MeshBuffers::instances`]); its vertices are the model's, in the model's space.
    pub(super) instances: Option<Range<u32>>,
    /// Whether any draw is lit ([`BindKey::shade`]): the passes without the car's lit meshes skip such a mesh.
    pub(super) shade: bool,
    /// Whether every draw is the grass made on the GPU (`Lod::Close` alone). True of a mesh with no draws.
    pub(super) close: bool,
    /// Whether any draw is the far level of detail (`Lod::Far`).
    pub(super) far: bool,
}

impl GpuMesh {
    /// A visible mesh of `draws` at `slot`, a still one of the stage's without bounds.
    pub(super) fn new(layer: Layer, slot: MeshSlot, draws: Vec<GpuDraw>) -> GpuMesh {
        GpuMesh {
            bounds: None,
            cell: None,
            visible: true,
            outside: None,
            layer,
            slot,
            interactive: None,
            in_car: None,
            part: 0,
            car: false,
            sky_dome: false,
            backdrop_bounds: None,
            cull_bounds: None,
            sun_cascades: true,
            instances: None,
            shade: draws.iter().any(|draw| draw.bind.shade.is_some()),
            close: draws.iter().all(|draw| draw.lod == Lod::Close),
            far: draws.iter().any(|draw| draw.lod == Lod::Far),
            draws,
        }
    }

    /// Its draws' instance index (`placed` in `shader.wgsl`): bit 0 set when kept in the car's model space, and above
    /// bit 1 its part's slot plus 1 ([`GpuMesh::part`]).
    pub(super) fn instance(&self) -> u32 {
        u32::from(self.in_car.is_some()) | self.part << 2
    }

    /// Whether `view` draws the mesh.
    pub(super) fn shown_in(&self, view: super::frame::View) -> bool {
        match view {
            super::frame::View::Mirror { side: true } => self.outside.unwrap_or(self.visible),
            _ => self.visible,
        }
    }

    /// Whether the mesh is there to cast the car's shadow: shown in this view or in the outside views, so that in the
    /// cockpit the body casts and outside the hidden interior does not, nor a lamp's or window's other state.
    pub(super) fn present(&self) -> bool {
        self.visible || self.outside == Some(true)
    }

    /// Whether the view of `view_projection` leaves the mesh out with its visibility cell (`visibility`).
    pub(super) fn cell_hidden(&self, eye: Vec3, forward: Vec3) -> bool {
        self.cell.is_some_and(|(center, half_extent)| visibility::beyond_point(eye, forward, center, half_extent))
    }

    /// Whether the reflection cube centred at `point` leaves the mesh out with its visibility cell
    /// (`visibility::near_cube`).
    pub(super) fn cell_far_from(&self, point: Vec3) -> bool {
        self.cell.is_some_and(|(center, half_extent)| !visibility::near_cube(point, center, half_extent))
    }
}

/// Where a mesh lies in the shared buffers ([`Packing`]): which pair, and its first vertex there.
#[derive(Debug, Clone, Copy)]
pub(super) struct MeshSlot {
    buffer: usize,
    base_vertex: i32,
}

impl MeshSlot {
    /// The slot with its pack `by` further on (the model packs follow the stage's).
    pub(super) fn shifted(self, by: usize) -> MeshSlot {
        MeshSlot { buffer: self.buffer + by, ..self }
    }

    /// Its buffer of [`MeshBuffers`].
    pub(super) fn buffer(self) -> usize {
        self.buffer
    }

    /// Its first vertex in its buffer.
    pub(super) fn base_vertex(self) -> i32 {
        self.base_vertex
    }
}

/// One pair of shared vertex and index buffers.
pub(super) struct MeshBuffers {
    pub(super) vertices: wgpu::Buffer,
    pub(super) indices: wgpu::Buffer,
    /// How many vertices `vertices` holds.
    pub(super) vertex_count: u32,
    /// The vertex ranges of the backdrop's meshes (sky faces), which the sky's occlusion weighs against
    /// the backdrop alone.
    pub(super) backdrop: Vec<Range<u32>>,
    /// Vertices in world space, which the bakes of the sky's occlusion and the bounce write into: false for the packs of
    /// instanced models, whose vertices are in their own space.
    pub(super) baked: bool,
    /// The instance buffers of the instanced meshes of this pack, shared by all model packs: the
    /// [`Instance`](crate::stage::placed::Instance)s and their [`Header`](super::placed::Header)s.
    pub(super) instances: Option<(wgpu::Buffer, wgpu::Buffer)>,
}

/// The most bytes of vertices or indices in one pair of [`MeshBuffers`], within wgpu's default buffer size limit.
const PACK_BYTES: usize = 1 << 27;

/// Packs the meshes' vertices and indices into a few shared buffers, so that draws of different meshes need no buffer
/// switch.
#[derive(Default)]
pub(super) struct Packing {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    buffers: Vec<MeshBuffers>,
    /// The ranges of `vertices` that are the backdrop's.
    backdrop: Vec<Range<u32>>,
}

impl Packing {
    /// Adds a mesh (`backdrop`: one of the backdrop's): its slot, and where its indices start in the shared index
    /// buffer.
    pub(super) fn add(
        &mut self,
        device: &wgpu::Device,
        vertices: &[Vertex],
        indices: &[u32],
        backdrop: bool,
    ) -> (MeshSlot, u32) {
        let full = |used: usize, more: usize, size: usize| used > 0 && (used + more) * size > PACK_BYTES;
        if full(self.vertices.len(), vertices.len(), size_of::<Vertex>())
            || full(self.indices.len(), indices.len(), size_of::<u32>())
        {
            self.flush(device);
        }
        let slot = MeshSlot { buffer: self.buffers.len(), base_vertex: self.vertices.len() as i32 };
        let first_index = self.indices.len() as u32;
        if backdrop {
            let first = self.vertices.len() as u32;
            self.backdrop.push(first..first + vertices.len() as u32);
        }
        self.vertices.extend_from_slice(vertices);
        self.indices.extend_from_slice(indices);
        (slot, first_index)
    }

    /// Uploads the meshes added since the last flush into a new pair of buffers.
    fn flush(&mut self, device: &wgpu::Device) {
        if self.vertices.is_empty() {
            return;
        }
        let timed = rbr_btb::phases::start();
        let vertex_count = self.vertices.len() as u32;
        // Storage too, for the sky's occlusion to write into (`sky_occlusion.wgsl`), and read back for the grass's
        // light (`Renderer::set_grass`).
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh vertices"),
            contents: cast_slice(&std::mem::take(&mut self.vertices)),
            usage: wgpu::BufferUsages::VERTEX
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::STORAGE,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh indices"),
            contents: cast_slice(&std::mem::take(&mut self.indices)),
            usage: wgpu::BufferUsages::INDEX,
        });
        self.buffers.push(MeshBuffers {
            vertices,
            indices,
            vertex_count,
            backdrop: std::mem::take(&mut self.backdrop),
            baked: true,
            instances: None,
        });
        rbr_btb::phases::add("vertex/index buffer creation (CPU)", timed);
    }

    pub(super) fn finish(mut self, device: &wgpu::Device) -> Vec<MeshBuffers> {
        self.flush(device);
        self.buffers
    }
}

/// Binds the shared buffers of each mesh drawn in a pass, when they are not the ones bound already.
pub(super) struct Bound<'a> {
    buffers: &'a [MeshBuffers],
    buffer: Option<usize>,
}

impl<'a> Bound<'a> {
    pub(super) fn new(buffers: &'a [MeshBuffers]) -> Bound<'a> {
        Bound { buffers, buffer: None }
    }

    /// Forgets the buffers bound, after a draw that bound its own (the grass made on the GPU).
    pub(super) fn unbind(&mut self) {
        self.buffer = None;
    }

    /// Binds `mesh`'s buffers and draws `draw` of it.
    pub(super) fn draw(&mut self, pass: &mut wgpu::RenderPass<'_>, mesh: &GpuMesh, draw: &GpuDraw) {
        self.draw_instance(pass, mesh, draw, mesh.instance());
    }

    /// [`Bound::draw`] as instance `instance`.
    pub(super) fn draw_instance(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        mesh: &GpuMesh,
        draw: &GpuDraw,
        instance: u32,
    ) {
        self.bind(pass, mesh);
        let instances = mesh.instances.clone().unwrap_or(instance..instance + 1);
        pass.draw_indexed(draw.indices.clone(), mesh.slot.base_vertex, instances);
    }

    /// What [`Bound::draw`] draws of `mesh`, as an indirect draw's arguments (after [`Bound::bind`]).
    pub(super) fn args(mesh: &GpuMesh, draw: &GpuDraw) -> DrawArgs {
        let instance = mesh.instance();
        let instances = mesh.instances.clone().unwrap_or(instance..instance + 1);
        DrawArgs {
            index_count: draw.indices.len() as u32,
            instance_count: instances.len() as u32,
            first_index: draw.indices.start,
            base_vertex: mesh.slot.base_vertex,
            first_instance: instances.start,
        }
    }

    /// Binds `mesh`'s buffers, when they are not the ones bound already.
    pub(super) fn bind(&mut self, pass: &mut wgpu::RenderPass<'_>, mesh: &GpuMesh) {
        if self.buffer != Some(mesh.slot.buffer) {
            let buffers = &self.buffers[mesh.slot.buffer];
            pass.set_vertex_buffer(0, buffers.vertices.slice(..));
            pass.set_index_buffer(buffers.indices.slice(..), wgpu::IndexFormat::Uint32);
            if let Some((instances, headers)) = &buffers.instances {
                pass.set_vertex_buffer(1, instances.slice(..));
                pass.set_vertex_buffer(2, headers.slice(..));
            }
            self.buffer = Some(mesh.slot.buffer);
        }
    }
}

/// An indexed indirect draw's arguments, as the GPU reads them (`wgpu::util::DrawIndexedIndirectArgs`).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct DrawArgs {
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

/// The most draws of a frame that go into multi-draws (the size of [`Renderer::scene_args`]); the rest are drawn one
/// by one.
pub(super) const SCENE_ARGS: usize = 1 << 15;

/// The buffer of a frame's multi-draw arguments, where the device can draw them: an indirect draw's first instance,
/// which tells the car's meshes and the instanced ones' placements, is a feature.
pub(super) fn scene_args(device: &wgpu::Device) -> Option<wgpu::Buffer> {
    device.features().contains(wgpu::Features::INDIRECT_FIRST_INSTANCE).then(|| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene draw arguments"),
            size: (SCENE_ARGS * size_of::<DrawArgs>()) as u64,
            // Storage too, for the occlusion cull to zero a culled draw's instance count (`occlusion_cull`).
            usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        })
    })
}

pub(super) struct InteractiveGpu {
    pub(super) placement: [f32; 16],
    pub(super) local_mesh: Arc<Mesh>,
    pub(super) current_pose: Option<InteractivePose>,
}

pub(super) struct GpuDraw {
    pub(super) pipeline: PipelineKey,
    /// The pipeline of [`DrawPass::Main`](super::pipelines::DrawPass::Main), and for a draw whose depth is laid first
    /// in the main view ([`prepassed`](super::pipelines::prepassed)) those of the prepass and after it.
    pub(super) main: Pipe,
    pub(super) prepassed: Option<[Pipe; 2]>,
    /// For the stage's unlit draws, `main` and the pipeline after the prepass with the lamps' code
    /// ([`PipelineKey::lamps`](super::pipelines::PipelineKey)), for the frames the lamps light.
    pub(super) lamps: Option<[Pipe; 2]>,
    /// For the lit draws, `main` for a view outside the car (`main` itself) and in it
    /// ([`PipelineKey::inside`](super::pipelines::PipelineKey)).
    pub(super) views: Option<[Pipe; 2]>,
    pub(super) group: wgpu::BindGroup,
    /// Drawn into the car's shadow map: the opaque lit draws (the car's body, wheels and plastic).
    pub(super) casts_shadow: bool,
    pub(super) bind: BindKey,
    /// Ground that takes the wet film by its surface (`puddles::mark_roads`), with
    /// [`Enhance::wet`](super::Enhance::wet): gets the screen-space reflections in wet weather.
    pub(super) wet_road: bool,
    pub(super) lod: Lod,
    /// Index range within the shared index buffer ([`MeshSlot`]).
    pub(super) indices: Range<u32>,
}

impl Renderer {
    /// Replaces the positions of stage mesh `index` (its index in the `Stage` given to [`Renderer::new`]) and its
    /// culling bounds, for a car that moves. The vertex count must not change. Meshes with no draws are ignored.
    pub fn set_vertices(&mut self, index: usize, vertices: &[Vertex], bounds: Option<Bounds>) {
        let Some(Some(slot)) = self.slots.get(index) else {
            return;
        };
        let mesh = &mut self.meshes[*slot];
        self.uploads.write(&self.buffers[mesh.slot.buffer].vertices, vertex_offset(mesh.slot), cast_slice(vertices));
        mesh.bounds = bounds.map(|b| (b.center, b.half_extent));
        self.mesh_grid.moved(*slot);
        mesh.in_car = None;
        let slot = *slot;
        self.unplace(slot);
        if let Some(motion) = &mut self.motion {
            motion.given(slot, vertices);
        }
    }

    /// Replaces the vertices of stage mesh `index`, a car part that moves only with the car's body, in the body's model
    /// space with their `bounds` there: the GPU places them by [`Renderer::set_car_body`], or by the part's own matrix
    /// ([`Renderer::set_part_matrix`]), so a part is given again only when it changes. [`Renderer::set_vertices`] gives
    /// it back in stage space.
    pub fn set_car_vertices(&mut self, index: usize, vertices: &[Vertex], bounds: Option<Bounds>) {
        let Some(Some(slot)) = self.slots.get(index) else {
            return;
        };
        let placing = self.placing(*slot);
        let mesh = &mut self.meshes[*slot];
        self.uploads.write(&self.buffers[mesh.slot.buffer].vertices, vertex_offset(mesh.slot), cast_slice(vertices));
        // An empty part draws nothing wherever it is.
        mesh.in_car = bounds.map(|b| (b.center, b.half_extent));
        mesh.bounds = mesh.in_car.map(|model| placed_box(placing, model));
        self.mesh_grid.moved(*slot);
        if let Some(motion) = &mut self.motion {
            motion.placed(*slot);
        }
    }

    /// Updates supported interactive instances from the live physics pose map. The live layer keeps
    /// the last pose after a solid leaves the awake list, so a sleeping prop remains where it stopped.
    pub fn set_interactive_poses(&mut self, poses: &HashMap<u32, InteractivePose>) {
        if poses.is_empty() {
            for (slot, mesh) in self.meshes.iter_mut().enumerate() {
                let Some(base) = mesh.interactive.as_mut() else {
                    continue;
                };
                if base.current_pose.take().is_none() {
                    continue;
                }
                let vertices = transformed_vertices(&base.local_mesh.vertices, Mat4::from_cols_array(&base.placement));
                let buffer = &self.buffers[mesh.slot.buffer].vertices;
                self.uploads.write(buffer, vertex_offset(mesh.slot), cast_slice(&vertices));
                mesh.bounds = mesh_bounds(&vertices).map(|b| (b.center, b.half_extent));
                self.mesh_grid.moved(slot);
                if let Some(motion) = &mut self.motion {
                    motion.given(slot, &vertices);
                }
            }
            return;
        }
        for (&handle, &pose) in poses {
            let Some(&slot) = self.interactive_slots.get(&handle) else {
                continue;
            };
            let mesh = &mut self.meshes[slot];
            let Some(base) = mesh.interactive.as_mut() else {
                continue;
            };
            if base.current_pose == Some(pose) {
                continue;
            }
            let physics_position = Vec3::from(pose.position);
            let physics_orientation =
                Quat::from_xyzw(pose.orientation[0], pose.orientation[1], pose.orientation[2], pose.orientation[3]);
            if !physics_position.is_finite()
                || !physics_orientation.is_finite()
                || physics_orientation.length_squared() < 1e-8
            {
                continue;
            }
            let (position, orientation) = physics_pose_to_stage(physics_position, physics_orientation);
            let matrix = interactive_pose_matrix(base.placement, position, orientation);
            let vertices = transformed_vertices(&base.local_mesh.vertices, matrix);
            self.uploads.write(
                &self.buffers[mesh.slot.buffer].vertices,
                vertex_offset(mesh.slot),
                cast_slice(&vertices),
            );
            mesh.bounds = mesh_bounds(&vertices).map(|b| (b.center, b.half_extent));
            self.mesh_grid.moved(slot);
            base.current_pose = Some(pose);
            if let Some(motion) = &mut self.motion {
                motion.given(slot, &vertices);
            }
        }
    }

    /// Marks the stage meshes `car` (indices in the `Stage` given to [`Renderer::new`]) as the car's: only their opaque
    /// lit draws cast the car's shadow, so its shadow maps fit the car, not every lit mesh (the characters along the
    /// stage, the ghost car). Until this is called every opaque lit draw casts. Neither they nor the `crew` riding in it
    /// cast into the sun's cascades.
    pub fn set_car(&mut self, car: &[usize], crew: &[usize]) {
        let slot_of = |index: &usize| self.slots.get(*index).copied().flatten();
        let slots: HashSet<usize> = car.iter().filter_map(slot_of).collect();
        let riders: HashSet<usize> = crew.iter().filter_map(slot_of).collect();
        for (slot, mesh) in self.meshes.iter_mut().enumerate() {
            mesh.car = slots.contains(&slot) || riders.contains(&slot);
            for draw in &mut mesh.draws {
                draw.casts_shadow = slots.contains(&slot) && draw.bind.shade.is_some() && draw.pipeline.depth_write;
            }
        }
        self.casters = casters(&self.meshes);
    }

    /// Makes `field`'s grass on the GPU about the eye each frame ([`crate::grass::made`]), drawn by the stage's grass
    /// mesh ([`crate::grass::add`]), in the light computed at load for the ground under it.
    pub fn set_grass(&mut self, field: Arc<crate::grass::Field>) {
        // Its one draw holds the pipelines and the texture.
        let Some(mesh) = self.meshes.iter().position(|m| m.draws.iter().any(|d| d.pipeline.made)) else { return };
        let light = self.grass_light(&field);
        self.grass_made = Some(crate::grass::made::Made::new(&self.device, field, light, mesh, &self.grass_cards));
    }

    /// The light of the corners of `field`'s ground triangles ([`crate::grass::Light`]), read back from the vertex
    /// buffers: each mesh's span of the vertices wanted, laid end to end and read in parts no larger than the device's
    /// largest buffer (Aguimes Santa Lucia 2025's spans come to 381 MB). Open sky where a read fails.
    fn grass_light(&self, field: &crate::grass::Field) -> Vec<[crate::grass::Light; 3]> {
        let gpu_mesh = |mesh: usize| self.slots.get(mesh).copied().flatten();
        let mut spans: HashMap<usize, Range<u32>> = HashMap::new();
        for (mesh, corners) in field.corners() {
            let Some(gpu) = gpu_mesh(mesh) else { continue };
            let (low, high) = (corners.iter().min().unwrap_or(&0), corners.iter().max().unwrap_or(&0));
            let span = spans.entry(gpu).or_insert(*low..*high + 1);
            *span = span.start.min(*low)..span.end.max(*high + 1);
        }
        // Each mesh's span and its first vertex in the whole read.
        let mut read = HashMap::new();
        let mut total = 0;
        for (&gpu, span) in &spans {
            read.insert(gpu, (span.clone(), total));
            total += span.len() as u64;
        }
        // Each corner's vertex in the whole read.
        let wanted: Vec<Option<[u64; 3]>> = field
            .corners()
            .map(|(mesh, corners)| {
                let (span, first) = gpu_mesh(mesh).and_then(|gpu| read.get(&gpu))?;
                Some(corners.map(|c| first + u64::from(c - span.start)))
            })
            .collect();
        let mut light = vec![<[crate::grass::Light; 3]>::default(); wanted.len()];
        let size = size_of::<Vertex>() as u64;
        let part = (self.device.limits().max_buffer_size / size).max(1);
        for from in (0..total).step_by(part as usize) {
            let part = from..(from + part).min(total);
            let Some(vertices) = self.read_vertices(&read, part.clone()) else { return Vec::new() };
            for (light, wanted) in light.iter_mut().zip(&wanted) {
                for (light, at) in light.iter_mut().zip(wanted.iter().flatten()) {
                    if part.contains(at) {
                        *light = crate::grass::Light::of(&vertices[(at - part.start) as usize]);
                    }
                }
            }
        }
        light
    }

    /// The vertices `part` of the meshes' spans laid end to end (`read`: each mesh's span and its first vertex there),
    /// read back from the vertex buffers; `None` when the read fails.
    fn read_vertices(&self, read: &HashMap<usize, (Range<u32>, u64)>, part: Range<u64>) -> Option<Vec<Vertex>> {
        let size = size_of::<Vertex>() as u64;
        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("grass light") });
        let readback = gpu_util::buffer(
            &self.device,
            "grass light",
            (part.end - part.start).max(1) * size,
            wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        );
        for (gpu, (span, first)) in read {
            let (low, high) = (part.start.max(*first), part.end.min(first + span.len() as u64));
            if low >= high {
                continue;
            }
            let slot = self.meshes[*gpu].slot;
            let source = vertex_offset(slot) + (u64::from(span.start) + low - first) * size;
            let vertices = &self.buffers[slot.buffer].vertices;
            encoder.copy_buffer_to_buffer(vertices, source, &readback, (low - part.start) * size, (high - low) * size);
        }
        self.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).ok().and_then(|_| receiver.recv().ok()?.ok())?;
        let vertices = bytemuck::pod_collect_to_vec(&readback.slice(..).get_mapped_range().expect("mapped above"));
        readback.unmap();
        Some(vertices)
    }

    /// The frames from now on hold every grass tile in reach, waiting for the worker's: for a screenshot, which is one
    /// frame, so that it shows the field a drive does.
    pub fn wait_for_grass(&mut self) {
        if let Some(made) = &mut self.grass_made {
            made.waits = true;
        }
    }

    /// Streams the grass's tiles the eye at `eye` looking along `forward` now wants ([`crate::grass::made::Made::update`]).
    pub(super) fn stream_grass(&mut self, eye: Vec3, forward: Vec3) {
        let Some(made) = &mut self.grass_made else { return };
        // A frame that waits takes every tile in reach.
        loop {
            made.update(eye, forward, &mut self.uploads);
            if !made.waiting() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// Shows or hides stage mesh `index` (the car's interior or exterior set, by camera view).
    pub fn set_visible(&mut self, index: usize, visible: bool) {
        if let Some(&Some(slot)) = self.slots.get(index) {
            if self.meshes[slot].visible != visible {
                self.mesh_grid.touch(slot);
            }
            self.meshes[slot].visible = visible;
        }
    }

    /// Whether the outside views would show stage mesh `index`, a part of the car (the door mirrors draw what they
    /// would, [`crate::mirrors`]).
    pub fn set_outside_visible(&mut self, index: usize, visible: bool) {
        if let Some(Some(slot)) = self.slots.get(index) {
            self.meshes[*slot].outside = Some(visible);
        }
    }

    /// The meshes with a draw that casts the car's shadow ([`casters`]).
    pub(super) fn casting(&self) -> impl Iterator<Item = &GpuMesh> + Clone {
        self.casters.iter().map(|&slot| &self.meshes[slot])
    }
}

/// The indices of the `meshes` with a draw that casts the car's shadow, kept in [`Renderer`] so that the frame's
/// passes need not look through every mesh's draws.
pub(super) fn casters(meshes: &[GpuMesh]) -> Vec<usize> {
    let casts = |mesh: &GpuMesh| mesh.draws.iter().any(|draw| draw.casts_shadow);
    meshes.iter().enumerate().filter(|(_, mesh)| casts(mesh)).map(|(slot, _)| slot).collect()
}

/// The byte offset of a mesh's first vertex in its shared vertex buffer.
fn vertex_offset(slot: MeshSlot) -> u64 {
    slot.base_vertex as u64 * size_of::<Vertex>() as u64
}

pub(super) fn transformed_vertices(vertices: &[Vertex], transform: Mat4) -> Vec<Vertex> {
    vertices
        .iter()
        .map(|vertex| {
            let mut world = *vertex;
            world.position = transform.transform_point3(Vec3::from(vertex.position)).to_array();
            world
        })
        .collect()
}

/// The stage-space box around the model-space box `(centre, half extent)` placed by `model_to_stage`.
pub(crate) fn placed_box(model_to_stage: Mat4, (centre, half): (Vec3, Vec3)) -> (Vec3, Vec3) {
    let m = glam::Mat3::from_mat4(model_to_stage);
    let reach = glam::Mat3::from_cols(m.x_axis.abs(), m.y_axis.abs(), m.z_axis.abs()) * half;
    (model_to_stage.transform_point3(centre), reach)
}

/// Axis-aligned bounds of the vertices, or `None` for none.
pub(crate) fn mesh_bounds(vertices: &[Vertex]) -> Option<Bounds> {
    let first = Vec3::from(vertices.first()?.position);
    let (low, high) = vertices.iter().skip(1).fold((first, first), |(low, high), vertex| {
        let position = Vec3::from(vertex.position);
        (low.min(position), high.max(position))
    });
    Some(Bounds { center: (low + high) * 0.5, half_extent: (high - low) * 0.5 })
}
