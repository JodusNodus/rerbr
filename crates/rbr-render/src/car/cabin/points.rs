//! The points of the cabin's surface its light is taken at, and how the light lies between them.

use crate::parallel::in_parallel;
use glam::{IVec3, Vec3};
use std::collections::HashMap;

/// The side of the cell whose vertices, those that face about one way, share a point, metres.
const CELL: f32 = 0.02;
/// How far a point's light reaches over the surface it lies on, metres: 0.6 stops of blotches with the light taken at
/// each vertex alone, 0.14 so (`notes/renderer.md`, "Cabin bake").
const REACH: f32 = 0.05;

/// The points, a vertex's place and normal each.
pub(super) struct Points {
    pub(super) places: Vec<(Vec3, Vec3)>,
    /// Each vertex's point.
    pub(super) of_vertex: Vec<u32>,
    /// The points by cells of [`REACH`] a side: the grid's corner and size, and where each cell's begin in `sorted`.
    low: Vec3,
    size: IVec3,
    starts: Vec<u32>,
    sorted: Vec<u32>,
}

impl Points {
    /// The points of `vertices`, places and normals.
    pub(super) fn of(vertices: &[(Vec3, Vec3)]) -> Points {
        let mut places = Vec::new();
        let mut known: HashMap<(IVec3, IVec3), u32> = HashMap::new();
        let of_vertex = vertices
            .iter()
            .map(|&(p, n)| {
                let n = n.normalize_or_zero();
                let key = ((p / CELL).floor().as_ivec3(), (1.5 * n).round().as_ivec3());
                let point = *known.entry(key).or_insert_with(|| {
                    places.push((p, n));
                    places.len() as u32 - 1
                });
                // At the outermost of its vertices: of two layers a few millimetres apart, the one seen.
                let place: &mut (Vec3, Vec3) = &mut places[point as usize];
                if (p - place.0).dot(n) > 0.0 {
                    *place = (p, n);
                }
                point
            })
            .collect();
        let farthest = |f: fn(Vec3, Vec3) -> Vec3| places.iter().map(|p| p.0).reduce(f).unwrap_or(Vec3::ZERO);
        let (low, high) = (farthest(Vec3::min), farthest(Vec3::max));
        let size = ((high - low) / REACH).floor().as_ivec3() + 1;
        let mut points = Points { places, of_vertex, low, size, starts: Vec::new(), sorted: Vec::new() };
        // Sorted by cell, counting: each cell's end first, then taken down to its start.
        let cells: Vec<usize> = points.places.iter().map(|p| points.index(points.cell(p.0))).collect();
        points.starts = vec![0; (size.x * size.y * size.z) as usize + 1];
        cells.iter().for_each(|&c| points.starts[c] += 1);
        let mut end = 0;
        for start in &mut points.starts {
            end += *start;
            *start = end;
        }
        points.sorted = vec![0; cells.len()];
        for (k, &c) in cells.iter().enumerate() {
            points.starts[c] -= 1;
            points.sorted[points.starts[c] as usize] = k as u32;
        }
        points
    }

    fn cell(&self, p: Vec3) -> IVec3 {
        ((p - self.low) / REACH).floor().as_ivec3()
    }

    fn index(&self, cell: IVec3) -> usize {
        (cell.x + self.size.x * (cell.y + self.size.y * cell.z)) as usize
    }

    /// The points within [`REACH`] of `p` on its surface of normal `n`, each with its weight there, 1 at `p` itself: by
    /// how near it lies, how little off the plane and how alike it faces.
    fn about(&self, (p, n): (Vec3, Vec3), mut each: impl FnMut(usize, f32)) {
        let at = self.cell(p);
        let (from, to) = ((at - 1).max(IVec3::ZERO), (at + 1).min(self.size - 1));
        for (y, z) in (from.z..=to.z).flat_map(|z| (from.y..=to.y).map(move |y| (y, z))) {
            let cells = [from.x, to.x].map(|x| self.index(IVec3::new(x, y, z)));
            for &k in &self.sorted[self.starts[cells[0]] as usize..self.starts[cells[1] + 1] as usize] {
                let (place, facing) = self.places[k as usize];
                let away = (place - p) / REACH;
                let near = 1.0 - away.length_squared();
                let level = 1.0 - (3.0 * n.dot(away)).powi(2);
                let alike = n.dot(facing);
                if near > 0.0 && level > 0.0 && alike > 0.0 {
                    each(k as usize, near * near * level * alike.powi(4));
                }
            }
        }
    }

    /// How many points lie about each, itself and the others by their weights, as many looks as [`Points::spread`]
    /// evens out there, and the mean of their `value`; those without one left out.
    pub(super) fn crowds(&self, value: impl Fn(usize) -> Option<f32> + Sync) -> Vec<(f32, f32)> {
        in_parallel(&self.places, |&place| {
            let (mut crowd, mut sum) = (0.0, 0.0);
            self.about(place, |k, w| {
                if let Some(value) = value(k) {
                    crowd += w;
                    sum += w * value;
                }
            });
            (f32::max(crowd, 1.0), sum / f32::max(crowd, 1e-6))
        })
    }

    /// `values`, one a point, at each of the points' `vertices`: their mean over the points about it that are `shown`
    /// (without any its own point's). An edge or a step in the surface keeps the light of either side.
    pub(super) fn spread<const N: usize>(
        &self,
        values: &[[f32; N]],
        shown: &[bool],
        vertices: &[(Vec3, Vec3)],
    ) -> Vec<[f32; N]> {
        let vertices: Vec<_> = vertices.iter().zip(&self.of_vertex).collect();
        in_parallel(&vertices, |&(&(p, n), &own)| {
            let (mut sum, mut weight) = ([0.0; N], 0.0);
            self.about((p, n.normalize_or_zero()), |k, w| {
                let w = if shown[k] { w } else { 0.0 };
                weight += w;
                sum.iter_mut().zip(&values[k]).for_each(|(sum, value)| *sum += w * value);
            });
            if weight > 0.0 {
                sum.map(|sum| sum / weight)
            } else {
                values[own as usize]
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_lies_on_the_layer_seen() {
        let roof = |y: f32| [0.001, 0.015].map(|x| (Vec3::new(x, y, 0.001), Vec3::NEG_Y));
        let points = Points::of(&[roof(0.988), roof(0.984), roof(0.986)].concat());
        assert_eq!(points.places, [(Vec3::new(0.001, 0.984, 0.001), Vec3::NEG_Y)]);
    }

    #[test]
    fn the_light_lies_evenly_over_a_surface_and_stops_at_its_edge() {
        // A panel of vertices a centimetre apart, a second one 3 cm over its right half and a wall at its left end.
        let row = |f: &dyn Fn(f32, f32) -> (Vec3, Vec3)| -> Vec<(Vec3, Vec3)> {
            (0..900).map(|k| f((k % 30) as f32 * 0.01, (k / 30) as f32 * 0.01)).collect()
        };
        let panel = row(&|x, z| (Vec3::new(x, 0.0, z), Vec3::Y));
        let over = row(&|x, z| (Vec3::new(x + 0.15, 0.03, z), Vec3::Y));
        let wall = row(&|y, z| (Vec3::new(0.0, y, z), Vec3::X));
        let vertices = [panel, over, wall].concat();
        let points = Points::of(&vertices);
        assert!(points.places.len() < vertices.len() / 2, "{}", points.places.len());
        // Noise about 1 on the panel, 5 over it, 9 on the wall.
        let values: Vec<[f32; 1]> = points
            .places
            .iter()
            .enumerate()
            .map(|(k, (p, n))| {
                if n.x > 0.5 {
                    [9.0]
                } else if p.y > 0.0 {
                    [5.0]
                } else {
                    [0.5 + (k * 7 % 11) as f32 / 10.0]
                }
            })
            .collect();
        let laid = points.spread(&values, &vec![true; values.len()], &vertices);
        let (panel, rest) = laid.split_at(900);
        assert!(panel.iter().all(|v| (v[0] - 1.0).abs() < 0.3), "{panel:?}");
        assert!(rest[..900].iter().all(|v| (v[0] - 5.0).abs() < 1e-3));
        assert!(rest[900..].iter().all(|v| (v[0] - 9.0).abs() < 1e-3));
    }
}
