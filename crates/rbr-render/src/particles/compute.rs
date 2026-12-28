//! The particles on the GPU (`particles_sim.wgsl`): the slots of every pool in one buffer; one pass takes each slot
//! through the queued steps ([`super::sim::Work`]), writing the CPU's births into it before their step; then for the
//! view each slot's billboard and key, sorted back to front by a bitonic sort, and the drawn count in an indirect
//! draw's arguments ([`super::gpu::Pass`] draws from them). The facing is set per view (a triple screen's sides each
//! their own).

use std::num::NonZeroU64;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use super::sim::{Billboard, Birth, Facing, PoolGpu, Step, Work};
use crate::gpu_util;
use crate::uploads::Uploads;

const SHADER: &str = include_str!("particles_sim.wgsl");
#[cfg(test)]
crate::shader_check::wgsl_builds!(the_particle_compute_shader_builds, SHADER);

/// The sort stages' uniforms' stride (`min_uniform_buffer_offset_alignment`'s largest).
const STRIDE: u64 = 256;
/// `GROUP` and `BLOCK` of `particles_sim.wgsl`.
const GROUP: u32 = 64;
const BLOCK: u32 = 512;

/// `particles_sim.wgsl`'s `View`.
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct ViewBlock {
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    capacity: u32,
    padded: u32,
    steps: u32,
    births: u32,
}

/// `particles_sim.wgsl`'s `Sort`, one per stage at [`STRIDE`].
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct SortBlock {
    k: u32,
    j: u32,
    pad: [u32; 62],
}

fn storage(read_only: bool) -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Storage { read_only },
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}

fn uniform(dynamic: bool) -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: dynamic,
        min_binding_size: None,
    }
}

fn buffer(device: &wgpu::Device, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size.max(16),
        usage,
        mapped_at_creation: false,
    })
}

/// The first `size` bytes of `buffer`, as a dynamic uniform binds them.
fn sized(buffer: &wgpu::Buffer, size: u64) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer, offset: 0, size: NonZeroU64::new(size) })
}

/// The slots, sized for `capacity` particles.
struct Slots {
    capacity: u32,
    /// The sort's length: a power of two, at least a block.
    padded: u32,
    particles: wgpu::Buffer,
    billboards: wgpu::Buffer,
    keys: wgpu::Buffer,
    /// The sort's stages (`k`, `j` each at [`STRIDE`]).
    stages: wgpu::Buffer,
    stage_list: Vec<(u32, u32)>,
}

impl Slots {
    fn new(device: &wgpu::Device, capacity: u32) -> Slots {
        let padded = capacity.next_power_of_two().max(BLOCK);
        let rw = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC;
        // After the blocks: for each longer sequence its far distances, then its near ones (`j` 0 marks those).
        let mut stage_list = Vec::new();
        let mut k = BLOCK * 2;
        while k <= padded {
            let mut j = k / 2;
            while j >= BLOCK {
                stage_list.push((k, j));
                j /= 2;
            }
            stage_list.push((k, 0));
            k *= 2;
        }
        let mut blocks: Vec<SortBlock> = stage_list.iter().map(|&(k, j)| SortBlock { k, j, pad: [0; 62] }).collect();
        if blocks.is_empty() {
            blocks.push(SortBlock::zeroed());
        }
        let stages = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("particle sort stages"),
            contents: bytemuck::cast_slice(&blocks),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        Slots {
            capacity,
            padded,
            // `Particle`: as large as a birth.
            particles: buffer(device, "particles", u64::from(capacity) * size_of::<Birth>() as u64, rw),
            billboards: buffer(device, "particle billboards", u64::from(capacity) * size_of::<Billboard>() as u64, rw),
            keys: buffer(device, "particle keys", u64::from(padded) * 8, rw),
            stages,
            stage_list,
        }
    }
}

/// The particles' GPU state and the work queued for the next [`Compute::encode`].
pub struct Compute {
    layout: wgpu::BindGroupLayout,
    simulate: wgpu::ComputePipeline,
    build: wgpu::ComputePipeline,
    sort_block: wgpu::ComputePipeline,
    sort_near: wgpu::ComputePipeline,
    sort_far: wgpu::ComputePipeline,
    view: wgpu::Buffer,
    /// The indirect draw's arguments (`Args`).
    args: wgpu::Buffer,
    pools: wgpu::Buffer,
    pools_capacity: usize,
    uploaded_pools: Vec<PoolGpu>,
    births: wgpu::Buffer,
    births_capacity: usize,
    steps: wgpu::Buffer,
    steps_capacity: usize,
    slots: Option<Slots>,
    /// Counts the slots made, so the draws know to rebind them.
    pub generation: u64,
    group: Option<wgpu::BindGroup>,
    /// The queued steps and births, and whether to clear the slots first.
    pending: Vec<Step>,
    born: Vec<Birth>,
    clear: bool,
    /// Whether any particle may live: the CPU's bound ([`Work::live`]).
    live: bool,
}

impl Compute {
    pub fn new(device: &wgpu::Device) -> Compute {
        let entries = [
            storage(true),
            storage(false),
            storage(true),
            storage(true),
            uniform(false),
            storage(false),
            storage(false),
            storage(false),
            uniform(true),
        ];
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("particle compute"),
            entries: &entries
                .iter()
                .enumerate()
                .map(|(i, &ty)| wgpu::BindGroupLayoutEntry {
                    binding: i as u32,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty,
                    count: None,
                })
                .collect::<Vec<_>>(),
        });
        let module = gpu_util::shader(device, "particle compute", SHADER);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("particle compute"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let uniform_usage = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let storage_usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        Compute {
            simulate: pipeline("simulate"),
            build: pipeline("build"),
            sort_block: pipeline("sort_block"),
            sort_near: pipeline("sort_near"),
            sort_far: pipeline("sort_far"),
            layout,
            view: buffer(device, "particle view", size_of::<ViewBlock>() as u64, uniform_usage),
            args: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("particle draw"),
                contents: bytemuck::cast_slice(&[4u32, 0, 0, 0]),
                usage: wgpu::BufferUsages::INDIRECT
                    | wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
            }),
            pools: buffer(device, "particle pools", 64 * size_of::<PoolGpu>() as u64, storage_usage),
            pools_capacity: 64,
            uploaded_pools: Vec::new(),
            births: buffer(device, "particle births", 4096 * size_of::<Birth>() as u64, storage_usage),
            births_capacity: 4096,
            steps: buffer(device, "particle steps", 1024 * size_of::<Step>() as u64, storage_usage),
            steps_capacity: 1024,
            slots: None,
            generation: 0,
            group: None,
            pending: Vec::new(),
            born: Vec::new(),
            clear: false,
            live: false,
        }
    }

    /// Whether any particle may be drawn.
    pub fn live(&self) -> bool {
        self.live && self.slots.is_some()
    }

    /// The billboards' and the sorted keys' buffers and the indirect draw's arguments, for the draws.
    pub fn draw_buffers(&self) -> Option<(&wgpu::Buffer, &wgpu::Buffer, &wgpu::Buffer)> {
        self.slots.as_ref().map(|s| (&s.billboards, &s.keys, &self.args))
    }

    /// Takes the frame's `work` (the births and steps since the last) and the view's `facing`.
    pub(crate) fn set(&mut self, device: &wgpu::Device, uploads: &mut Uploads, work: Work, facing: Facing) {
        let rw = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        if work.capacity > 0 && self.slots.as_ref().is_none_or(|s| s.capacity != work.capacity) {
            self.slots = Some(Slots::new(device, work.capacity));
            self.generation += 1;
            self.group = None;
            self.clear = true;
        }
        if work.clear {
            self.pending.clear();
            self.born.clear();
            self.clear = true;
        }
        let first = self.pending.len() as u32;
        self.born.extend(work.births.into_iter().map(|b| Birth { step: b.step + first, ..b }));
        self.pending.extend(work.steps);
        if !work.pools.is_empty() {
            self.live = work.live;
        }
        if !work.pools.is_empty() && work.pools != self.uploaded_pools {
            if work.pools.len() > self.pools_capacity {
                self.pools_capacity = work.pools.len().next_power_of_two();
                self.pools = buffer(device, "particle pools", (self.pools_capacity * size_of::<PoolGpu>()) as u64, rw);
                self.group = None;
            }
            uploads.write(&self.pools, 0, bytemuck::cast_slice(&work.pools));
            self.uploaded_pools = work.pools;
        }
        let Some(slots) = &self.slots else { return };
        let block = ViewBlock {
            eye: facing.eye.extend(1.0).to_array(),
            right: facing.right.extend(0.0).to_array(),
            up: facing.up.extend(0.0).to_array(),
            capacity: slots.capacity,
            padded: slots.padded,
            steps: self.pending.len() as u32,
            births: self.born.len() as u32,
        };
        uploads.write(&self.view, 0, bytemuck::bytes_of(&block));
        if self.born.len() > self.births_capacity {
            self.births_capacity = self.born.len().next_power_of_two();
            self.births = buffer(device, "particle births", (self.births_capacity * size_of::<Birth>()) as u64, rw);
            self.group = None;
        }
        if !self.born.is_empty() {
            // By slot, each slot's in the order made (`simulate` finds a slot's first by bisection).
            let mut sorted = self.born.clone();
            sorted.sort_by_key(|b| b.slot);
            uploads.write(&self.births, 0, bytemuck::cast_slice(&sorted));
        }
        if self.pending.len() > self.steps_capacity {
            self.steps_capacity = self.pending.len().next_power_of_two();
            self.steps = buffer(device, "particle steps", (self.steps_capacity * size_of::<Step>()) as u64, rw);
            self.group = None;
        }
        if !self.pending.is_empty() {
            uploads.write(&self.steps, 0, bytemuck::cast_slice(&self.pending));
        }
        if self.group.is_none() {
            self.group = Some(gpu_util::bind_group(
                device,
                "particle compute",
                &self.layout,
                &[
                    self.steps.as_entire_binding(),
                    slots.particles.as_entire_binding(),
                    self.births.as_entire_binding(),
                    self.pools.as_entire_binding(),
                    self.view.as_entire_binding(),
                    slots.billboards.as_entire_binding(),
                    slots.keys.as_entire_binding(),
                    self.args.as_entire_binding(),
                    sized(&slots.stages, size_of::<SortBlock>() as u64),
                ],
            ));
        }
    }

    /// Records the queued steps (with their births) and the view's billboards and their order.
    pub fn encode(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let (Some(slots), Some(group)) = (&self.slots, &self.group) else { return };
        if std::mem::take(&mut self.clear) {
            encoder.clear_buffer(&slots.particles, 0, None);
        }
        encoder.clear_buffer(&self.args, 4, Some(4));
        let mut pass = encoder
            .begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("particles"), timestamp_writes: None });
        pass.set_bind_group(0, group, &[0]);
        if !self.pending.is_empty() {
            pass.set_pipeline(&self.simulate);
            pass.dispatch_workgroups(slots.capacity.div_ceil(GROUP), 1, 1);
        }
        self.pending.clear();
        self.born.clear();
        if !self.live {
            return;
        }
        pass.set_pipeline(&self.build);
        pass.dispatch_workgroups(slots.padded.div_ceil(GROUP), 1, 1);
        pass.set_pipeline(&self.sort_block);
        pass.dispatch_workgroups(slots.padded / BLOCK, 1, 1);
        for (i, &(_, j)) in slots.stage_list.iter().enumerate() {
            pass.set_bind_group(0, group, &[(i as u64 * STRIDE) as u32]);
            if j == 0 {
                pass.set_pipeline(&self.sort_near);
                pass.dispatch_workgroups(slots.padded / BLOCK, 1, 1);
            } else {
                pass.set_pipeline(&self.sort_far);
                pass.dispatch_workgroups((slots.padded / 2).div_ceil(256), 1, 1);
            }
        }
    }
}

/// The GPU's billboards of `sim`'s queued work seen from `facing`, back to front, with `layer` mapping a sprite id to
/// its texture layer; `None` without a GPU (the tests that need one then skip).
#[cfg(test)]
pub(crate) fn drawn(
    sim: &mut super::sim::Simulation,
    facing: Facing,
    layer: impl Fn(u32) -> Option<u32>,
) -> Option<Vec<Billboard>> {
    let gpu = crate::renderer::request_gpu(&crate::renderer::instance(), None)
        .inspect_err(|e| eprintln!("skipped: {e}"))
        .ok()?;
    let (device, queue) = (&gpu.device, &gpu.queue);
    let mut compute = Compute::new(device);
    let mut uploads = Uploads::new(device);
    compute.set(device, &mut uploads, sim.take(layer), facing);
    let mut encoder = device.create_command_encoder(&Default::default());
    compute.encode(&mut encoder);
    let slots = compute.slots.as_ref()?;
    let read = |encoder: &mut wgpu::CommandEncoder, from: &wgpu::Buffer| {
        let to = buffer(device, "read", from.size(), wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
        encoder.copy_buffer_to_buffer(from, 0, &to, 0, from.size());
        to
    };
    let (args, keys, billboards) =
        (read(&mut encoder, &compute.args), read(&mut encoder, &slots.keys), read(&mut encoder, &slots.billboards));
    queue.submit(uploads.take().into_iter().chain([encoder.finish()]));
    let bytes = |b: &wgpu::Buffer| {
        b.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        b.slice(..).get_mapped_range().unwrap().to_vec()
    };
    let count = bytemuck::cast_slice::<u8, u32>(&bytes(&args))[1] as usize;
    let keys: Vec<[u32; 2]> = bytemuck::cast_slice(&bytes(&keys)).to_vec();
    let billboards: Vec<Billboard> = bytemuck::cast_slice(&bytes(&billboards)).to_vec();
    Some(keys[..count].iter().map(|k| billboards[k[1] as usize]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn facing() -> Facing {
        Facing { eye: Vec3::ZERO, right: Vec3::X, up: Vec3::Y }
    }

    #[test]
    fn spray_rises_falls_and_dies_at_the_floor() {
        let mut sim = crate::particles::sim::tests::sim(3);
        sim.emit(0, Vec3::new(0.0, 5.0, 0.0), Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO, 20.0, 0.0);
        for _ in 0..10 {
            sim.step(0.01);
        }
        let mut again = sim.clone();
        let Some(risen) = drawn(&mut sim, facing(), |_| Some(0)) else { return };
        assert_eq!(risen.len(), 20);
        assert!(risen.iter().all(|b| b.centre[1] > 0.3), "thrown up (stage y is up)");
        for _ in 0..200 {
            again.step(0.01);
        }
        assert_eq!(drawn(&mut again, facing(), |_| Some(0)).unwrap().len(), 0, "back below the floor");
    }

    #[test]
    fn billboards_are_back_to_front_and_the_same_each_run() {
        let run = || {
            let mut sim = crate::particles::sim::tests::sim(2);
            // A long sort: more slots than a block.
            sim.pools[0].def.max = 3000;
            sim.emit(0, Vec3::new(0.0, 5.0, 0.0), Vec3::new(0.0, 50.0, 0.0), Vec3::ZERO, 3000.0, f32::MIN);
            sim.step(0.01);
            sim
        };
        let mut sim = run();
        let Some(quads) = drawn(&mut sim, facing(), |_| Some(0)) else { return };
        assert_eq!(quads.len(), 3000);
        let distance = |b: &Billboard| Vec3::from(b.centre).length();
        assert!(quads.windows(2).all(|w| distance(&w[0]) >= distance(&w[1]) - 0.2));
        assert_eq!(drawn(&mut run(), facing(), |_| Some(0)).unwrap(), quads);
        assert!(drawn(&mut run(), facing(), |_| None).unwrap().is_empty());
    }
}
