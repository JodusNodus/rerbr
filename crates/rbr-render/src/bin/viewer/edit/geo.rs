//! The editor's geometry, pure: the viewer's world, the physics frame and the map, and the ground under a column.
//!
//! The viewer's world is (x, up, north); the stage's physics frame is (x, north, up) (rerbr-tracks' `scripts/video-compare.py`). Map
//! metres are the stage origin (`tm-build.json`'s `origin`) plus the physics frame's x and y.

use glam::Vec3;
use rbr_render::stage_probe::StageProbe;

/// The stage's map frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Map metres (e, n) of the stage's origin.
    pub origin: [f64; 2],
}

impl Frame {
    /// The viewer-world (x, z) of the map position (e, n).
    pub fn local(&self, e: f64, n: f64) -> (f32, f32) {
        ((e - self.origin[0]) as f32, (n - self.origin[1]) as f32)
    }
}

/// The ground height (viewer y) under the viewer-world column (`x`, `z`): the first face going down from `from`
/// (a hint, the height of something near), else from high above.
pub fn ground(probe: &StageProbe, x: f32, z: f32, from: f32) -> Option<f32> {
    let down =
        |top: f32, bottom: f32| probe.segment(Vec3::new(x, z, top), Vec3::new(x, z, bottom)).map(|hit| hit.point.z);
    down(from + 40.0, from - 300.0).or_else(|| down(2000.0, -500.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_viewer_x_and_north_are_the_map_offset_from_the_origin() {
        let frame = Frame { origin: [748_000.0, 621_000.0] };
        assert_eq!(frame.local(748_012.5, 620_996.75), (12.5, -3.25));
    }

    #[test]
    fn the_ground_is_the_first_face_down_from_the_hint_else_from_high_above() {
        let (a, b, c, d) = (
            Vec3::new(-50.0, -50.0, 2.0),
            Vec3::new(50.0, -50.0, 2.0),
            Vec3::new(50.0, 50.0, 2.0),
            Vec3::new(-50.0, 50.0, 2.0),
        );
        let floor = StageProbe::from_triangles(&[[a, c, b], [a, d, c]]);
        assert!((ground(&floor, 3.0, 4.0, 5.0).unwrap() - 2.0).abs() < 1e-4);
        assert!((ground(&floor, 3.0, 4.0, 900.0).unwrap() - 2.0).abs() < 1e-4);
        assert_eq!(ground(&floor, 300.0, 4.0, 5.0), None);
    }
}
