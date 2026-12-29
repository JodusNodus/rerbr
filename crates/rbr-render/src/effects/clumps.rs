//! One instance per clump. The shader generates the faces from the vertex index.

use crate::gpu_util;
use crate::particles::wheel_spray::clumps::{Clumps, Launch, MAX_CHUNKS};

pub(super) const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<Launch>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4],
};

pub(crate) struct Pass {
    buffer: wgpu::Buffer,
    pipeline: wgpu::RenderPipeline,
    count: u32,
}

impl Pass {
    pub(super) fn new(device: &wgpu::Device, pipeline: wgpu::RenderPipeline) -> Self {
        Self {
            buffer: gpu_util::buffer(
                device,
                "snow clumps",
                (MAX_CHUNKS * size_of::<Launch>()) as u64,
                wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            ),
            pipeline,
            count: 0,
        }
    }

    pub(crate) fn update(&mut self, queue: &wgpu::Queue, clumps: &Clumps) {
        self.count = clumps.live.len() as u32;
        if !self.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&clumps.live));
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        pass.draw(0..16 * 3, 0..self.count);
    }
}
