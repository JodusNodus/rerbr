//! The car's parts that move on their own (ours): the wheels, the steering wheel, a hung door. Their vertices are kept
//! in the car's model space as the body's are ([`Renderer::set_car_vertices`]), given again only when their damage
//! changes, and each is placed on the GPU by a matrix of its own ([`Renderer::set_part_matrix`]), drawn with its slot
//! in the instance index (`placement` in `shader.wgsl`): placed on the CPU and given each frame they take the main
//! thread up to a millisecond.

use super::meshes::placed_box;
use super::Renderer;
use crate::stage::Bounds;
use glam::Mat4;

/// The parts placed by matrices of their own at once (`frame.parts` in `shader.wgsl`); past these a part is given in
/// stage space.
pub(super) const PARTS: usize = 32;

/// Per slot, the mesh (its index in [`Renderer::meshes`]) placed by it and its matrix, model space to stage space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Parts([Option<(usize, Mat4)>; PARTS]);

impl Default for Parts {
    fn default() -> Parts {
        Parts([None; PARTS])
    }
}

impl Parts {
    /// Places `mesh` by `matrix` in the slot it has or the first free one: that slot, or `None` with every slot taken.
    pub(super) fn place(&mut self, mesh: usize, matrix: Mat4) -> Option<usize> {
        let slot = (self.0.iter().position(|s| s.is_some_and(|(m, _)| m == mesh)))
            .or_else(|| self.0.iter().position(Option::is_none))?;
        self.0[slot] = Some((mesh, matrix));
        Some(slot)
    }

    /// Frees `slot`.
    pub(super) fn free(&mut self, slot: usize) {
        self.0[slot] = None;
    }

    /// The matrices by slot, a free slot's 0.
    pub(super) fn matrices(&self) -> [[[f32; 4]; 4]; PARTS] {
        self.0.map(|s| s.map_or(Mat4::ZERO, |(_, m)| m).to_cols_array_2d())
    }

    /// The matrices by slot as `drawn` had them where the same mesh held it, else as now (a part placed anew stood
    /// still).
    pub(super) fn previous(&self, drawn: &Parts) -> [[[f32; 4]; 4]; PARTS] {
        let mut previous = *self;
        for (now, then) in previous.0.iter_mut().zip(drawn.0) {
            if let (Some((mesh, matrix)), Some((was, then))) = (now.as_mut(), then) {
                if *mesh == was {
                    *matrix = then;
                }
            }
        }
        previous.matrices()
    }
}

impl Renderer {
    /// Places stage mesh `index`, a car part given in its model space ([`Renderer::set_car_vertices`]), by `matrix`
    /// (model space to stage space) from now on, or by the car's body again (`None`). Its box is its model bounds placed
    /// by `matrix`, or `bounds` placed by their matrix where the caller has a tighter one (a rolling wheel's, about its
    /// axle). False when every slot is taken: the part is then given in stage space ([`Renderer::set_vertices`]).
    pub fn set_part_matrix(&mut self, index: usize, matrix: Option<Mat4>, bounds: Option<(Mat4, Bounds)>) -> bool {
        let Some(Some(slot)) = self.slots.get(index) else {
            return true;
        };
        let mesh = &mut self.meshes[*slot];
        let placing = match matrix {
            Some(matrix) => match self.parts.place(*slot, matrix) {
                Some(part) => {
                    mesh.part = part as u32 + 1;
                    matrix
                }
                None => return false,
            },
            None if mesh.part == 0 => return true,
            None => {
                self.parts.free(mesh.part as usize - 1);
                mesh.part = 0;
                self.car_body.unwrap_or_default()
            }
        };
        if let Some(model) = mesh.in_car {
            let (placing, model) = bounds.map_or((placing, model), |(m, b)| (m, (b.center, b.half_extent)));
            mesh.bounds = Some(placed_box(placing, model));
            self.mesh_grid.moved(*slot);
        }
        true
    }

    /// What places the mesh at `slot` kept in the car's model space: its part's matrix, else the car's body.
    pub(super) fn placing(&self, slot: usize) -> Mat4 {
        match self.meshes[slot].part {
            0 => self.car_body.unwrap_or_default(),
            part => self.parts.0[part as usize - 1].map_or(Mat4::ZERO, |(_, matrix)| matrix),
        }
    }

    /// Frees the part slot of the mesh at `slot`, given in stage space now.
    pub(super) fn unplace(&mut self, slot: usize) {
        let mesh = &mut self.meshes[slot];
        if mesh.part != 0 {
            self.parts.free(mesh.part as usize - 1);
            mesh.part = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_keeps_its_slot_and_the_first_free_one_goes_to_the_next() {
        let mut parts = Parts::default();
        let m = |x: f32| Mat4::from_translation(glam::Vec3::X * x);
        assert_eq!(parts.place(7, m(1.0)), Some(0));
        assert_eq!(parts.place(9, m(2.0)), Some(1));
        assert_eq!(parts.place(7, m(3.0)), Some(0));
        parts.free(0);
        assert_eq!(parts.place(4, m(4.0)), Some(0));
        for k in 2..PARTS {
            assert_eq!(parts.place(100 + k, m(0.0)), Some(k));
        }
        assert_eq!(parts.place(5, m(0.0)), None);
        assert_eq!(parts.matrices()[1], m(2.0).to_cols_array_2d());
    }

    #[test]
    fn a_part_placed_anew_was_where_it_is() {
        let m = |x: f32| Mat4::from_translation(glam::Vec3::X * x);
        let mut drawn = Parts::default();
        drawn.place(7, m(1.0));
        drawn.place(9, m(2.0));
        let mut now = drawn;
        now.place(7, m(1.5));
        now.free(1);
        now.place(4, m(5.0));
        now.place(8, m(6.0));
        let previous = now.previous(&drawn);
        // The same mesh: where it was drawn; another mesh in a slot: where it is; a new slot: where it is.
        assert_eq!(previous[0], m(1.0).to_cols_array_2d());
        assert_eq!(previous[1], m(5.0).to_cols_array_2d());
        assert_eq!(previous[2], m(6.0).to_cols_array_2d());
        assert_eq!(previous[3], Mat4::ZERO.to_cols_array_2d());
    }
}
