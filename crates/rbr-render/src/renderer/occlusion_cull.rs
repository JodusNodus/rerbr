//! GPU occlusion culling of the main view (ours): a farthest-depth pyramid of the depth the main view's prepass
//! laid (`occlusion_cull.wgsl`), and a compute pass over the multi-draw arguments recorded after the prepass that
//! zeroes the `instance_count` of a draw whose world box lies entirely behind that depth. Off with
//! `RBR_OCCLUSION=off`; `RBR_OCCLUSION=stats` also reads the culled counts back and prints them per frame.
//!
//! Which draws carry a box is decided here and in `frame.rs`'s `record`: the main view's opaque and blended draws
//! after the prepass, never the sky, the sky dome or the backdrop (the vertex shader pushes their depth along the
//! eye ray, past their boxes), the car's meshes (their model-space parts are placed in the shader), interactive
//! props (they move), the GPU grass (drawn direct), a draw that tests no depth (it draws over whatever stands in
//! front), and a mesh with no bounds. Instanced meshes carry their placements' union box ([`stage::placed`]
//! `Group::cull`), their vertex shader's crown touching only normals; no vertex shader here displaces a vertex
//! past its mesh's box (`placed` moves only the car's instance-1 parts, the backdrop push only the sky layer).

use super::meshes::{GpuDraw, GpuMesh, SCENE_ARGS};
use crate::coords::NEAR;
use crate::gpu_util;
use crate::stage::Layer;
use bytemuck::{cast_slice, Pod, Zeroable};
use glam::Mat4;
use std::cell::RefCell;

/// The pyramid's levels: level 0 at half the frame, the coarsest texel 256 pixels at 4K and above.
pub(super) const LEVELS: u32 = 8;
/// The shader.
const SHADER: &str = include_str!("../occlusion_cull.wgsl");
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_occlusion_cull_shader_builds, SHADER);

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Params {
    view_projection: [[f32; 4]; 4],
    size: [u32; 2],
    level0: [u32; 2],
    first: u32,
    count: u32,
    levels: u32,
    near: f32,
    eps: f32,
    pad: u32,
    pad2: u32,
    pad3: u32,
}

/// One draw's world box by the cull in `occlusion_cull.wgsl`: `flag` 0 keeps the draw whatever it holds.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub(super) struct CullBox {
    low: [f32; 4],
    high: [f32; 4],
    flag: u32,
    pad: [u32; 3],
}

impl CullBox {
    /// No box: the draw is never culled.
    pub(super) const KEEP: CullBox = CullBox { low: [0.0; 4], high: [0.0; 4], flag: 0, pad: [0; 3] };

    /// `mesh`'s box for `draw`, or [`CullBox::KEEP`] where the draw must never be culled (the module doc's list).
    pub(super) fn of(mesh: &GpuMesh, draw: &GpuDraw) -> CullBox {
        let keep = mesh.car
            || mesh.in_car.is_some()
            || mesh.interactive.is_some()
            || mesh.sky_dome
            || mesh.layer == Layer::Sky
            || draw.pipeline.made
            || !draw.pipeline.depth_test;
        let Some((centre, half)) = mesh.cull_bounds.or(mesh.bounds).filter(|_| !keep) else { return CullBox::KEEP };
        let (low, high) = (centre - half, centre + half);
        CullBox { low: low.extend(0.0).to_array(), high: high.extend(0.0).to_array(), flag: 1, pad: [0; 3] }
    }
}

/// A level's build bind group and size.
type Level = (wgpu::BindGroup, (u32, u32));

pub(super) struct OcclusionCull {
    down: wgpu::ComputePipeline,
    halve: wgpu::ComputePipeline,
    cull: wgpu::ComputePipeline,
    /// The frame's size the pyramid and its bind groups were made for.
    size: (u32, u32),
    /// The build levels' groups and sizes: level 0 from the frame depth, the rest halved.
    groups: Vec<Level>,
    /// The pyramid texture, kept alive behind its views and groups.
    texture: Option<wgpu::Texture>,
    /// The scene arguments, bound readonly-writable by the cull.
    args: wgpu::Buffer,
    /// The cull pass's group: the pyramid read whole, by mip.
    cull_group: Option<wgpu::BindGroup>,
    /// The boxes, one per scene-args entry, written with them each frame.
    boxes: wgpu::Buffer,
    /// The cull's parameters, written after the draws are recorded (the queue orders the write before the submit
    /// that runs the cull, whose dispatch bounds itself by the count).
    params: wgpu::Buffer,
    /// Culled draws and triangles, cleared by the cull's own encoder each frame.
    counters: wgpu::Buffer,
    /// Whether to read the counters back and print them (`RBR_OCCLUSION=stats`).
    stats: bool,
    /// The readback of the frame just submitted, printed by the next [`print_stats`](OcclusionCull::print_stats).
    pending: RefCell<Option<wgpu::Buffer>>,
}

impl OcclusionCull {
    /// The culling for a device whose `args` buffer holds the multi-draws, over a frame of `size` whose depth is
    /// `depth`; `None` under `RBR_OCCLUSION=off`.
    pub(super) fn new(
        device: &wgpu::Device,
        args: &wgpu::Buffer,
        size: (u32, u32),
        depth: &wgpu::TextureView,
    ) -> Option<OcclusionCull> {
        let stats = match std::env::var("RBR_OCCLUSION").as_deref() {
            Ok("off") => return None,
            Ok("stats") => true,
            _ => false,
        };
        let module = gpu_util::shader(device, "occlusion cull", SHADER);
        let pipeline = |entry| gpu_util::compute_pipeline(device, "occlusion cull", &module, entry);
        let (down, halve, cull) = (pipeline("cs_down"), pipeline("cs_halve"), pipeline("cs_cull"));
        let boxes = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occlusion boxes"),
            size: (SCENE_ARGS * size_of::<CullBox>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let params = gpu_util::uniform_buffer(device, "occlusion cull", size_of::<Params>());
        let counters = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occlusion counters"),
            size: 8,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut occ = OcclusionCull {
            down,
            halve,
            cull,
            size: (0, 0),
            groups: Vec::new(),
            texture: None,
            args: args.clone(),
            cull_group: None,
            boxes,
            params,
            counters,
            stats,
            pending: RefCell::new(None),
        };
        occ.resize(device, size, depth);
        Some(occ)
    }

    /// Remakes the pyramid and its groups for a frame of `size` over a fresh `depth` view (the caller remakes the
    /// view on a size change, and with it this).
    pub(super) fn resize(&mut self, device: &wgpu::Device, size: (u32, u32), depth: &wgpu::TextureView) {
        self.size = size;
        let cell = 1 << LEVELS;
        let (padded_w, padded_h) = (size.0.max(1).next_multiple_of(cell), size.1.max(1).next_multiple_of(cell));
        let (width, height) = (padded_w / 2, padded_h / 2);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("occlusion pyramid"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: LEVELS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        // Keep the texture alive behind its views for as long as the groups.
        self.texture = Some(texture.clone());
        let level = |mip| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: mip,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let levels: Vec<_> = (0..LEVELS).map(level).collect();
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let view = wgpu::BindingResource::TextureView;
        self.groups = (0..LEVELS)
            .map(|mip| {
                let at = mip as usize;
                let (pipeline, entries) = match mip {
                    0 => (&self.down, vec![entry(5, view(&levels[0])), entry(7, view(depth))]),
                    _ => (&self.halve, vec![entry(5, view(&levels[at])), entry(6, view(&levels[at - 1]))]),
                };
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("occlusion pyramid"),
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &entries,
                });
                (group, (padded_w >> (mip + 1), padded_h >> (mip + 1)))
            })
            .collect();
        let whole = texture.create_view(&Default::default());
        self.cull_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("occlusion cull"),
            layout: &self.cull.get_bind_group_layout(0),
            entries: &[
                entry(0, self.params.as_entire_binding()),
                entry(1, self.boxes.as_entire_binding()),
                entry(2, self.args.as_entire_binding()),
                entry(3, view(&whole)),
                entry(4, self.counters.as_entire_binding()),
            ],
        }));
    }

    /// Builds the pyramid from `depth` as it now is (the prepass laid, the sun's mask drawn over it), `false` where
    /// the pyramid was made for another size and the cull must be skipped this frame.
    pub(super) fn build(&self, encoder: &mut wgpu::CommandEncoder, depth: &wgpu::TextureView) -> bool {
        let size = depth.texture().size();
        if (size.width, size.height) != self.size {
            return false;
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("occlusion pyramid"),
            timestamp_writes: None,
        });
        for (k, (group, (width, height))) in self.groups.iter().enumerate() {
            pass.set_pipeline(if k == 0 { &self.down } else { &self.halve });
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
        }
        true
    }

    /// Records the cull over the entries from `first` (the capacity left bounds the dispatch; [`finish`](OcclusionCull::finish)'s
    /// count bounds the threads). `false` where nothing is left to cull.
    pub(super) fn cull(&self, encoder: &mut wgpu::CommandEncoder, first: u32) -> bool {
        encoder.clear_buffer(&self.counters, 0, Some(8));
        if first as usize >= SCENE_ARGS {
            return false;
        }
        let threads = (SCENE_ARGS - first as usize) as u32;
        let Some(group) = &self.cull_group else { return false };
        let mut pass = encoder
            .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("occlusion cull"), timestamp_writes: None });
        pass.set_pipeline(&self.cull);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(threads.div_ceil(64), 1, 1);
        true
    }

    /// Writes the cull's parameters for the `count` entries from `first`: called after the draws are recorded, and
    /// ordered by the queue before the submission that runs them. One uniform for the cull: a submission may hold
    /// one main view's cull at most (a triple screen's views each submit their own), or the last write would serve
    /// every cull in it.
    pub(super) fn finish(&self, queue: &wgpu::Queue, first: u32, count: u32, view_projection: Mat4, size: (u32, u32)) {
        let cell = 1 << LEVELS;
        let level0 = [size.0.max(1).next_multiple_of(cell) / 2, size.1.max(1).next_multiple_of(cell) / 2];
        let params = Params {
            view_projection: view_projection.to_cols_array_2d(),
            size: [size.0, size.1],
            level0,
            first,
            count,
            levels: LEVELS,
            near: NEAR,
            eps: 1e-4,
            pad: 0,
            pad2: 0,
            pad3: 0,
        };
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
    }

    /// Writes `boxes` at `first` in the boxes buffer, beside the arguments they belong to.
    pub(super) fn write_boxes(&self, queue: &wgpu::Queue, first: usize, boxes: &[CullBox]) {
        if !boxes.is_empty() {
            queue.write_buffer(&self.boxes, (first * size_of::<CullBox>()) as u64, cast_slice(boxes));
        }
    }

    /// Whether the culled counts are read back and printed.
    pub(super) fn stats(&self) -> bool {
        self.stats
    }

    /// Records the counters' copy into a fresh readback held for [`print_stats`](OcclusionCull::print_stats).
    pub(super) fn record_stats_copy(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) {
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("occlusion counters readback"),
            size: 8,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(&self.counters, 0, &readback, 0, 8);
        *self.pending.borrow_mut() = Some(readback);
    }

    /// Blocks on the last recorded readback and prints the culled draws and triangles; a no-op without one.
    pub(super) fn print_stats(&mut self, device: &wgpu::Device) {
        let Some(readback) = self.pending.borrow_mut().take() else { return };
        let (sender, receiver) = std::sync::mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        if device.poll(wgpu::PollType::wait_indefinitely()).is_ok()
            && receiver.recv().ok().and_then(Result::ok).is_some()
        {
            let mapped = readback.slice(..).get_mapped_range().expect("mapped above");
            let counts: [u32; 2] = bytemuck::pod_collect_to_vec(&mapped).try_into().unwrap_or_default();
            eprintln!("occlusion cull: {} draws, {} triangles culled", counts[0], counts[1]);
        }
        readback.unmap();
    }
}

#[cfg(test)]
crate::shader_check::wgsl_layout!(
    the_occlusion_cull_params_keep_the_shaders_layout,
    SHADER,
    "Params",
    Params { view_projection, size, level0, first, count, levels, near, eps, pad, pad2, pad3 }
);

#[cfg(test)]
crate::shader_check::wgsl_layout!(
    the_occlusion_cull_box_keeps_the_shaders_layout,
    SHADER,
    "CullBox",
    CullBox { low, high, flag, pad }
);
