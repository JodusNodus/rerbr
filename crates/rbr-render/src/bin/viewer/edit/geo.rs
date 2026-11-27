//! The edit mode's geometry, pure: the viewer's world, the physics frame and the map, the ray through a pixel, and a
//! point's pixel.
//!
//! The viewer's world is (x, up, north); the stage's physics frame is (x, north, up) (`scripts/video-compare.py`). Map
//! metres are the stage origin (`tm-build.json`'s `origin`) plus the physics frame's x and y.

use glam::{DMat4, DVec3, Mat4, Vec2, Vec3};
use rbr_render::stage_probe::StageProbe;

/// How far a pick ray reaches, metres.
pub const REACH: f32 = 1000.0;

/// A point of the viewer's world in the physics frame, and back (the swap is its own inverse).
pub fn swap(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.z, v.y)
}

/// The stage's map frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Map metres (e, n) of the stage's origin.
    pub origin: [f64; 2],
}

impl Frame {
    /// The map position (e, n) under a viewer-world point.
    pub fn map_of(&self, v: Vec3) -> (f64, f64) {
        (self.origin[0] + f64::from(v.x), self.origin[1] + f64::from(v.z))
    }

    /// The viewer-world (x, z) of the map position (e, n).
    pub fn local(&self, e: f64, n: f64) -> (f32, f32) {
        ((e - self.origin[0]) as f32, (n - self.origin[1]) as f32)
    }
}

/// The ray through the normalised device point `ndc` (x right, y up) of `view_projection`: its near point and unit
/// direction, in the viewer's world. Worked out in double precision, with the renderer's own matrix.
pub fn ray(view_projection: Mat4, ndc: Vec2) -> Option<(Vec3, Vec3)> {
    let inverse = view_projection.as_dmat4().inverse();
    if !inverse.is_finite() {
        return None;
    }
    let at = |depth: f64| DMat4::project_point3(&inverse, DVec3::new(f64::from(ndc.x), f64::from(ndc.y), depth));
    // Reversed depth: 1 at the near plane, 0 at the far one.
    let (near, far) = (at(1.0), at(0.0));
    let direction = (far - near).normalize_or_zero();
    (direction != DVec3::ZERO).then(|| (near.as_vec3(), direction.as_vec3()))
}

/// The normalised device point of the pixel `pixel` of an image `size` pixels wide and high.
pub fn ndc(pixel: Vec2, size: Vec2) -> Vec2 {
    Vec2::new(pixel.x / size.x * 2.0 - 1.0, 1.0 - pixel.y / size.y * 2.0)
}

/// The pixel of a viewer-world point and its depth along the view axis, `None` behind the camera.
pub fn project(view_projection: Mat4, size: Vec2, p: Vec3) -> Option<(Vec2, f32)> {
    let clip = view_projection * p.extend(1.0);
    if clip.w <= 0.0 {
        return None;
    }
    let ndc = Vec2::new(clip.x, clip.y) / clip.w;
    Some((Vec2::new((ndc.x + 1.0) * 0.5 * size.x, (1.0 - ndc.y) * 0.5 * size.y), clip.w))
}

/// The first ground (collision face) under the pixel of `ndc`, in the viewer's world.
pub fn pick(probe: &StageProbe, view_projection: Mat4, ndc: Vec2) -> Option<Vec3> {
    let (near, direction) = ray(view_projection, ndc)?;
    probe.segment(swap(near), swap(near + direction * REACH)).map(|hit| swap(hit.point))
}

/// The ground height (viewer y) under the viewer-world column (`x`, `z`): the first face going down from `from`
/// (a hint, the height of something near), else from high above.
pub fn ground(probe: &StageProbe, x: f32, z: f32, from: f32) -> Option<f32> {
    let down =
        |top: f32, bottom: f32| probe.segment(Vec3::new(x, z, top), Vec3::new(x, z, bottom)).map(|hit| hit.point.z);
    down(from + 40.0, from - 300.0).or_else(|| down(2000.0, -500.0))
}

/// The compass heading (degrees clockwise from north, in 0..360) of the way from `from` to `to`, viewer-world points.
pub fn heading(from: Vec3, to: Vec3) -> f64 {
    let d = to - from;
    f64::from(d.x).atan2(f64::from(d.z)).to_degrees().rem_euclid(360.0)
}

/// The unit viewer-world direction (x, z) of a compass heading.
pub fn along(yaw: f64) -> Vec2 {
    let r = yaw.to_radians();
    Vec2::new(r.sin() as f32, r.cos() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_render::camera::FreeFly;
    use rbr_render::coords;

    fn view_projection(camera: &FreeFly, fov: f32, aspect: f32) -> Mat4 {
        camera.lens(fov).view_projection(aspect)
    }

    #[test]
    fn the_viewer_world_is_the_physics_frame_with_up_and_north_swapped() {
        let v = Vec3::new(1.0, 30.0, -4.0);
        assert_eq!(swap(v), Vec3::new(1.0, -4.0, 30.0));
        assert_eq!(swap(swap(v)), v);
    }

    #[test]
    fn the_map_is_the_origin_plus_the_viewer_x_and_north() {
        let frame = Frame { origin: [748_000.0, 621_000.0] };
        assert_eq!(frame.map_of(Vec3::new(12.5, 300.0, -3.25)), (748_012.5, 620_996.75));
        assert_eq!(frame.local(748_012.5, 620_996.75), (12.5, -3.25));
    }

    #[test]
    fn the_centre_ray_is_the_camera_axis_and_the_edges_are_half_the_field_away() {
        let camera = FreeFly::looking_along(Vec3::new(5.0, 10.0, -3.0), Vec3::new(1.0, -0.4, 0.7));
        let (fov, aspect) = (90f32.to_radians(), 16.0 / 9.0);
        let vp = view_projection(&camera, fov, aspect);
        let (origin, direction) = ray(vp, Vec2::ZERO).unwrap();
        assert!((direction - camera.forward()).length() < 1e-4, "{direction}");
        // On the ray from the eye.
        assert!((origin - camera.position).cross(direction).length() < 1e-3);
        // The right edge is half the horizontal field off the axis.
        let (_, edge) = ray(vp, Vec2::new(1.0, 0.0)).unwrap();
        let angle = camera.forward().angle_between(edge);
        assert!((angle - fov / 2.0).abs() < 1e-3, "{angle}");
        assert!(edge.dot(camera.right()) > 0.0);
    }

    #[test]
    fn a_point_projects_to_the_pixel_whose_ray_passes_through_it() {
        let camera = FreeFly { position: Vec3::new(-20.0, 8.0, 40.0), yaw: 0.7, pitch: -0.3 };
        let (size, aspect) = (Vec2::new(1280.0, 720.0), 1280.0 / 720.0);
        let vp = view_projection(&camera, coords::FOV_DEGREES.to_radians(), aspect);
        let p = camera.position + camera.forward() * 30.0 + camera.right() * 4.0 + Vec3::Y * 2.0;
        let (pixel, depth) = project(vp, size, p).unwrap();
        assert!((depth - 30.0).abs() < 1.0);
        let (origin, direction) = ray(vp, ndc(pixel, size)).unwrap();
        assert!((origin - p).cross(direction).length() < 1e-2, "off by {}", (origin - p).cross(direction).length());
        // Behind the camera is not on screen.
        assert!(project(vp, size, camera.position - camera.forward() * 5.0).is_none());
        // The centre pixel is the screen's middle.
        let (middle, _) = project(vp, size, camera.position + camera.forward() * 10.0).unwrap();
        assert!((middle - size / 2.0).length() < 1e-2);
    }

    #[test]
    fn a_pick_hits_the_ground_below_a_camera_looking_down() {
        let (a, b, c, d) = (
            Vec3::new(-50.0, -50.0, 2.0),
            Vec3::new(50.0, -50.0, 2.0),
            Vec3::new(50.0, 50.0, 2.0),
            Vec3::new(-50.0, 50.0, 2.0),
        );
        let floor = StageProbe::from_triangles(&[[a, c, b], [a, d, c]]);
        // Physics z 2 is viewer y 2; the camera is 10 m above (7, -3) looking straight down.
        let camera = FreeFly { position: Vec3::new(7.0, 12.0, -3.0), yaw: 0.0, pitch: -1.5 };
        let vp = view_projection(&camera, 1.0, 1.5);
        let hit = pick(&floor, vp, Vec2::ZERO).expect("a hit");
        assert!((hit.y - 2.0).abs() < 1e-3, "{hit}");
        // 1.5 rad is 0.0708 rad off straight down: the point is 10 * tan(0.0708) = 0.71 m ahead.
        assert!((hit.x - 7.0).abs() < 1e-2 && (hit.z - (-3.0 + 0.71)).abs() < 0.02, "{hit}");
        assert!((ground(&floor, 3.0, 4.0, 5.0).unwrap() - 2.0).abs() < 1e-4);
        assert_eq!(ground(&floor, 300.0, 4.0, 5.0), None);
    }

    #[test]
    fn headings_are_compass_degrees_clockwise_from_north() {
        let at = |x, z| heading(Vec3::ZERO, Vec3::new(x, 5.0, z));
        assert!((at(0.0, 1.0) - 0.0).abs() < 1e-9);
        assert!((at(1.0, 0.0) - 90.0).abs() < 1e-9);
        assert!((at(0.0, -1.0) - 180.0).abs() < 1e-9);
        assert!((at(-1.0, 0.0) - 270.0).abs() < 1e-9);
        let d = along(90.0);
        assert!((d.x - 1.0).abs() < 1e-6 && d.y.abs() < 1e-6);
    }
}
