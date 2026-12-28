//! Meshes skinned on the GPU (ours): the in-car crew ([`crate::characters::incar`]). Their rest vertices are given
//! once ([`Renderer::set_skin`]); each frame they move, their bones' matrices ([`Renderer::skin`]), and before the
//! frame's first view a compute pass (`skinning.wgsl`) skins them into their own vertices in the shared vertex buffer,
//! keeping where they were drawn last for the motion's previous positions. Skinned on the CPU and given each frame
//! they took the main thread half a millisecond, two at times.

use super::frame::{mark, span};
use super::meshes::{GpuMesh, MeshBuffers};
use super::motion::Motion;
use super::Renderer;
use crate::gpu_util;
use crate::profile::Profiler;
use crate::stage::{Bounds, Vertex};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::collections::BTreeMap;

const SHADER: &str = concat!(include_str!("../skinning.wgsl"), include_str!("../vertex_words.wgsl"));
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_skinning_shader_builds, SHADER);

/// A vertex skinned on the GPU: its rest position and normal, its bones in the palette (a byte each, [`NO_BONE`] for
/// none) and their weights; `keep` 1 to leave it where it is (no skin data).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct SkinVertex {
    pub position: [f32; 3],
    pub bones: u32,
    pub normal: [f32; 3],
    pub keep: u32,
    pub weights: [f32; 4],
}

/// An unused bone byte of [`SkinVertex::bones`].
pub const NO_BONE: u8 = 255;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    count: u32,
    vertex_start: u32,
    previous_start: u32,
    flags: u32,
    seen: [f32; 4],
    rigid: u32,
    pad: [u32; 3],
}

/// [`Params::flags`]: skin, and keep the positions as last drawn first.
const SKIN: u32 = 1;
const KEEP: u32 = 2;

/// What a skinned mesh's next pass does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Due {
    /// Skins it by the palette given since.
    Skin,
    /// Keeps it where it is as its previous positions too: it did not move since it was last skinned.
    Settle,
    Nothing,
}

struct Skinned {
    count: u32,
    rest: wgpu::Buffer,
    palette: wgpu::Buffer,
    params: wgpu::Buffer,
    /// The palette's matrix for the vertices whose bones carry no weight.
    rigid: u32,
    /// `uv2` and the fraction of `specular.y` with the cabin's sky ([`crate::car::cabin::with_seen`]).
    seen: [f32; 4],
    /// Bound with the motion's previous positions or without.
    group: Option<(bool, wgpu::BindGroup)>,
    due: Due,
}

pub(super) struct Skinning {
    pipeline: wgpu::ComputePipeline,
    /// The previous positions' stand-in without the motion.
    none: wgpu::Buffer,
    /// By the mesh's index in [`Renderer::meshes`], in order.
    meshes: BTreeMap<usize, Skinned>,
}

impl Skinning {
    pub(super) fn new(device: &wgpu::Device) -> Skinning {
        let shader = gpu_util::shader(device, "skinning", SHADER);
        let none = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("skinning: no previous positions"),
            size: 16,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        Skinning {
            pipeline: gpu_util::compute_pipeline(device, "skinning", &shader, "skin"),
            none,
            meshes: BTreeMap::new(),
        }
    }

    /// Records the passes due ([`Due`]) into a command buffer, `None` without any.
    pub(super) fn dispatch(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        (meshes, buffers): (&[GpuMesh], &[MeshBuffers]),
        motion: Option<&Motion>,
        profiler: &mut Option<Profiler>,
    ) -> Option<wgpu::CommandBuffer> {
        let mut due = self.meshes.iter_mut().filter(|(_, skinned)| skinned.due != Due::Nothing).peekable();
        due.peek()?;
        let align = u64::from(device.limits().min_storage_buffer_offset_alignment);
        let mut encoder = device.create_command_encoder(&Default::default());
        let t = mark(profiler, &mut encoder);
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            for (&index, skinned) in due {
                let mesh = &meshes[index];
                let pack = mesh.slot.buffer();
                let base = mesh.slot.base_vertex() as u64;
                let previous = motion.and_then(|motion| motion.previous(pack));
                // The bindings start at the alignment below the mesh's first vertex.
                let vertex_at = base * size_of::<Vertex>() as u64;
                let previous_at = base * size_of::<[f32; 3]>() as u64;
                let (vertex_from, previous_from) = (vertex_at / align * align, previous_at / align * align);
                if skinned.group.as_ref().is_none_or(|(with, _)| *with != previous.is_some()) {
                    let vertices = wgpu::BufferBinding {
                        buffer: &buffers[pack].vertices,
                        offset: vertex_from,
                        size: wgpu::BufferSize::new(
                            vertex_at - vertex_from + u64::from(skinned.count) * size_of::<Vertex>() as u64,
                        ),
                    };
                    let previous_binding = match previous {
                        Some(buffer) => wgpu::BufferBinding {
                            buffer,
                            offset: previous_from,
                            size: wgpu::BufferSize::new(
                                previous_at - previous_from + u64::from(skinned.count) * size_of::<[f32; 3]>() as u64,
                            ),
                        },
                        None => self.none.as_entire_buffer_binding(),
                    };
                    let layout = self.pipeline.get_bind_group_layout(0);
                    let group = gpu_util::bind_group(
                        device,
                        "skinning",
                        &layout,
                        &[
                            skinned.params.as_entire_binding(),
                            skinned.rest.as_entire_binding(),
                            skinned.palette.as_entire_binding(),
                            wgpu::BindingResource::Buffer(vertices),
                            wgpu::BindingResource::Buffer(previous_binding),
                        ],
                    );
                    skinned.group = Some((previous.is_some(), group));
                }
                let keep = if previous.is_some() { KEEP } else { 0 };
                let flags = match skinned.due {
                    Due::Skin => SKIN | keep,
                    _ => keep,
                };
                skinned.due = match skinned.due {
                    Due::Skin => Due::Settle,
                    _ => Due::Nothing,
                };
                if flags == 0 {
                    continue;
                }
                let params = Params {
                    count: skinned.count,
                    vertex_start: ((vertex_at - vertex_from) / 4) as u32,
                    previous_start: ((previous_at - previous_from) / 4) as u32,
                    flags,
                    seen: skinned.seen,
                    rigid: skinned.rigid,
                    pad: [0; 3],
                };
                queue.write_buffer(&skinned.params, 0, bytemuck::bytes_of(&params));
                pass.set_bind_group(0, skinned.group.as_ref().map(|(_, group)| group), &[]);
                pass.dispatch_workgroups(skinned.count.div_ceil(64), 1, 1);
            }
        }
        span(profiler, &mut encoder, "crew skinning", t);
        Some(encoder.finish())
    }
}

impl Renderer {
    /// Gives stage mesh `index` its `rest` vertices, one for each of its vertices, to be skinned on the GPU by palettes
    /// of `bones` matrices and one more ([`Renderer::skin`]). Meshes with no draws are ignored.
    pub fn set_skin(&mut self, index: usize, rest: &[SkinVertex], bones: usize) {
        let Some(Some(slot)) = self.slots.get(index) else {
            return;
        };
        let storage = |label: &str, size: usize| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size.max(16) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let skinned = Skinned {
            count: rest.len() as u32,
            rest: storage("skinning: rest", size_of_val(rest)),
            palette: storage("skinning: palette", (bones + 1) * size_of::<Mat4>()),
            params: gpu_util::uniform_buffer(&self.device, "skinning", size_of::<Params>()),
            rigid: bones as u32,
            seen: [0.0; 4],
            group: None,
            due: Due::Nothing,
        };
        self.queue.write_buffer(&skinned.rest, 0, bytemuck::cast_slice(rest));
        self.skinning.meshes.insert(*slot, skinned);
        if let Some(motion) = &mut self.motion {
            motion.skinned(*slot);
        }
    }

    /// Skins stage mesh `index` ([`Renderer::set_skin`]) by `palette`, its bones' matrices and then the one for its
    /// vertices whose bones carry no weight, with its vertices seeing the cabin's sky `seen`
    /// ([`crate::car::cabin::with_seen`]) and their box `bounds`, before the next frame.
    pub fn skin(&mut self, index: usize, palette: &[Mat4], seen: Vec3, bounds: Option<Bounds>) {
        let Some(Some(slot)) = self.slots.get(index) else {
            return;
        };
        let Some(skinned) = self.skinning.meshes.get_mut(slot) else {
            return;
        };
        let palette: Vec<[f32; 16]> =
            palette.iter().take(skinned.rigid as usize + 1).map(Mat4::to_cols_array).collect();
        self.queue.write_buffer(&skinned.palette, 0, bytemuck::cast_slice(&palette));
        let marked = crate::car::cabin::with_seen(Vertex::default(), seen);
        skinned.seen = [marked.uv2[0], marked.uv2[1], marked.specular[1], 0.0];
        skinned.due = Due::Skin;
        let mesh = &mut self.meshes[*slot];
        mesh.bounds = bounds.map(|b| (b.center, b.half_extent));
        self.mesh_grid.moved(*slot);
    }
}
