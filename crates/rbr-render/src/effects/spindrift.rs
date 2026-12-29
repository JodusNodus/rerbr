//! Wind-blown powder. Probe short paths on the collision surface as they come into view. The vertex shader moves
//! the powder along them even with the car at rest.

use crate::gpu_util;
use crate::particles::{ground::Ground, sim::Rng};
use crate::puddles;
use glam::{IVec2, Vec2, Vec3, Vec3Swizzles};
use std::sync::Arc;

// Guessed spacing and reach: the shader fades to zero before the outermost cells turn over.
const SIDE: i32 = 44;
const CELL: f32 = 1.45;
const COUNT: usize = (SIDE * SIDE) as usize;

// Stage centre and seed, the four other heights along the wind, then reach, width, cross slope and grain phase.
type Path = [[f32; 4]; 3];

pub(super) const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<Path>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
};

/// Follow the crown of the road and the foot of a bank, without bridging bare patches or cliffs.
fn path(cell: IVec2, height: impl Fn(Vec2) -> Option<f32>) -> Option<Path> {
    let seed = (cell.x as u32).wrapping_mul(0x9e3779b9) ^ (cell.y as u32).wrapping_mul(0x85ebca6b);
    let mut rng = Rng::new(seed);
    let p = (cell.as_vec2() + Vec2::new(rng.unit(), rng.unit())) * CELL;
    let h = height(p)?;
    let phase = rng.unit();
    let width = 0.26 + 0.34 * rng.unit();
    let grain = rng.unit();
    let side = super::WIND.perp() * width;
    let cross = (height(p + side)? - height(p - side)?) * 0.5;
    if cross.abs() > width * 0.50 {
        return None;
    }
    // At a snow edge a short fetch may still fit. A change of slope within a segment must be small enough
    // for the tangents to follow the road. Both the limits and the length of loose patches are guesses.
    let fit = |reach: f32| {
        let step = super::WIND * (0.5 * reach);
        let profile = [height(p - 2.0 * step)?, height(p - step)?, h, height(p + step)?, height(p + 2.0 * step)?];
        if profile.windows(2).any(|s| (s[1] - s[0]).abs() > 0.26 * reach)
            || profile.windows(3).any(|s| ((s[2] + s[0]) * 0.5 - s[1]).abs() > 0.16)
        {
            return None;
        }
        Some([[p.x, h, p.y, phase], [profile[0], profile[1], profile[3], profile[4]], [reach, width, cross, grain]])
    };
    fit(2.2 + 1.25 * rng.unit()).or_else(|| fit(1.35))
}

/// The square of cells about the eye, addressed modulo its side so moving by a cell only replaces one strip.
#[derive(Default)]
struct Grid {
    corner: Option<IVec2>,
    cells: Vec<Option<Path>>,
}

impl Grid {
    fn move_to(&mut self, eye: Vec2, height: impl Fn(Vec2) -> Option<f32>) -> bool {
        let corner = (eye / CELL).floor().as_ivec2() - SIDE / 2;
        if self.corner == Some(corner) {
            return false;
        }
        self.cells.resize(COUNT, None);
        for y in corner.y..corner.y + SIDE {
            for x in corner.x..corner.x + SIDE {
                let cell = IVec2::new(x, y);
                if self.corner.is_some_and(|old| cell.cmpge(old).all() && cell.cmplt(old + SIDE).all()) {
                    continue;
                }
                let index = y.rem_euclid(SIDE) * SIDE + x.rem_euclid(SIDE);
                self.cells[index as usize] = path(cell, &height);
            }
        }
        self.corner = Some(corner);
        true
    }
}

pub(super) struct Field {
    ground: Arc<Ground>,
    grid: Grid,
    paths: Vec<Path>,
    buffer: wgpu::Buffer,
}

impl Field {
    pub(super) fn new(device: &wgpu::Device, ground: Arc<Ground>) -> Self {
        let buffer = gpu_util::buffer(
            device,
            "spindrift",
            (COUNT * size_of::<Path>()) as u64,
            wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        );
        Self { ground, grid: Grid::default(), paths: Vec::with_capacity(COUNT), buffer }
    }

    pub(super) fn update(&mut self, queue: &wgpu::Queue, eye: Vec3) {
        if !crate::coords::on_stage(eye) {
            return;
        }
        let ground = &self.ground;
        if !self.grid.move_to(eye.xz(), |p| {
            // Only the top surface is exposed to the sky. Its height is independent of the view.
            let hit = ground.below([p.x, p.y, f32::INFINITY])?;
            puddles::is_snow(hit.surface as usize).then_some(hit.z)
        }) {
            return;
        }
        self.paths.clear();
        self.paths.extend(self.grid.cells.iter().flatten());
        if !self.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.paths));
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    pub(super) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        // Four spans of low and lifted powder, then three grains lifting out of the same gust.
        pass.draw(0..(4 * 2 + 3) * 6, 0..self.paths.len() as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn drifting_snow_follows_a_grade_but_does_not_span_a_bare_patch_or_a_hollow() {
        let hill = |p: Vec2| p.x * 0.19 + p.y * 0.04;
        let cell = IVec2::new(-8, 34);
        let [centre, heights, shape] = path(cell, |p| Some(hill(p))).unwrap();
        let middle = centre[0];
        assert!(heights.windows(2).all(|s| s[0] < s[1]));
        assert!(shape[2] < 0.0, "the wind's left edge is downhill on this grade");
        assert!(path(cell, |p| (p.x < middle).then(|| hill(p))).is_none());
        assert!(path(cell, |p| Some(hill(p) + (p.x - middle).abs())).is_none());
        let ridge = |p: Vec2| hill(p) - 0.035 * (p.x - middle).powi(2);
        let [mid, ends, _] = path(cell, |p| Some(ridge(p))).unwrap();
        assert!(mid[1] > (ends[0] + ends[3]) * 0.5, "the drift must ride over the crown");
    }

    #[test]
    fn moving_and_seeking_give_the_same_powder_without_probing_the_whole_view_again() {
        let calls = Cell::new(0);
        let land = |p: Vec2| {
            calls.set(calls.get() + 1);
            (p.x > -5.0).then_some(0.1 * p.y)
        };
        let mut moving = Grid::default();
        moving.move_to(Vec2::ZERO, land);
        let full = calls.replace(0);
        assert!(!moving.move_to(Vec2::ZERO, land));
        assert_eq!(calls.get(), 0);
        let over = Vec2::new(-2.0, 3.0);
        moving.move_to(over, land);
        assert!(calls.get() < full / 2);
        let mut fresh = Grid::default();
        fresh.move_to(over, land);
        assert_eq!(moving.cells, fresh.cells);
        let far = Vec2::new(785.0, -315.0);
        moving.move_to(far, land);
        moving.move_to(over, land);
        assert_eq!(moving.cells, fresh.cells);
    }
}
