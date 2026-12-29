//! Experimental tyre effects. Both meshes are generated from the vertex index, with one instance per launch.

use crate::gpu_util;
use crate::particles::wheel_spray::impacts::{Impacts, Launch, MAX_CHUNKS, MAX_SHEETS, WAVES};

pub(super) const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<Launch>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4],
};

pub(crate) struct Pass {
    buffer: wgpu::Buffer,
    sheet: wgpu::RenderPipeline,
    chunk: wgpu::RenderPipeline,
    sheets: u32,
    chunks: u32,
    pub(crate) waves: [[f32; 4]; WAVES],
}

impl Pass {
    pub(super) fn new(
        device: &wgpu::Device,
        pipeline: impl Fn(&'static str, (&'static str, &'static str)) -> wgpu::RenderPipeline,
    ) -> Self {
        Self {
            buffer: gpu_util::buffer(
                device,
                "tyre impacts",
                ((MAX_SHEETS + MAX_CHUNKS) * size_of::<Launch>()) as u64,
                wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            ),
            sheet: pipeline("water sheets", ("vs_sheet", "fs_sheet")),
            chunk: pipeline("snow clumps", ("vs_chunk", "fs_chunk")),
            sheets: 0,
            chunks: 0,
            waves: [[0.0; 4]; WAVES],
        }
    }

    pub(crate) fn update(&mut self, queue: &wgpu::Queue, impacts: &Impacts) {
        self.waves = impacts.waves;
        self.sheets = impacts.sheets.len() as u32;
        self.chunks = impacts.chunks.len() as u32;
        for (start, items) in [(0, &impacts.sheets), (MAX_SHEETS, &impacts.chunks)] {
            if !items.is_empty() {
                queue.write_buffer(&self.buffer, (start * size_of::<Launch>()) as u64, bytemuck::cast_slice(items));
            }
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.sheets + self.chunks == 0
    }

    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.is_empty() {
            return;
        }
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        if self.sheets > 0 {
            pass.set_pipeline(&self.sheet);
            // 32 sections around each fan, four steps from the foot to its curling lip.
            pass.draw(0..32 * 4 * 6, 0..self.sheets);
        }
        if self.chunks > 0 {
            pass.set_pipeline(&self.chunk);
            let start = MAX_SHEETS as u32;
            pass.draw(0..16 * 3, start..start + self.chunks);
        }
    }
}
