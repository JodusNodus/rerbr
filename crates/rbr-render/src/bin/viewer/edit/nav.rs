//! Blender-like 3D navigation, pure: the orbit state around a pivot, axis views, framing.
//!
//! Blender's middle mouse orbits around a pivot (the selection, else the point under the cursor),
//! Shift+MMB pans, Ctrl+MMB zooms, the wheel dollies towards the cursor, Numpad 1/3/7 jump to axis
//! views (Ctrl for the opposite), Numpad `.` frames the selection and Home frames all. The camera
//! itself stays the window's free-fly one ([`rbr_render::camera::FreeFly`]): an orbit state derives
//! from the eye and the pivot, turns into a new eye on each mouse pixel, and the editor hands the
//! window the resulting camera.

use glam::Vec3;
use rbr_render::camera::FreeFly;

/// Radians of orbit per mouse pixel (Blender's orbit feels about this fast).
pub const ORBIT_SENSITIVITY: f32 = 0.005;
/// The orbit pitch clamp, like the free-fly camera's (never flips over the top).
pub const PITCH_LIMIT: f32 = 1.5;

/// Which axis view a numpad key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisView {
    Front,
    Back,
    Right,
    Left,
    Bottom,
}

/// The orbit around `target`: `yaw` and `pitch` put the eye on its side, `dist` metres away, with the
/// same axes as [`FreeFly`] (yaw 0 puts the eye south of the target, looking north).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitState {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
}

impl OrbitState {
    /// The orbit of the camera (`eye` looking along `forward`) around `target`.
    pub fn from_view(eye: Vec3, forward: Vec3, target: Vec3) -> OrbitState {
        let offset = eye - target;
        let dist = offset.length().max(0.5);
        let yaw = offset.x.atan2(offset.z);
        let pitch = (offset.y / dist).asin().clamp(-PITCH_LIMIT, PITCH_LIMIT);
        // Keep the current heading when the eye is on the pivot.
        let yaw = if eye.distance(target) < 1e-3 { forward.x.atan2(forward.z) } else { yaw };
        OrbitState { target, yaw, pitch, dist }
    }

    /// The eye position.
    pub fn eye(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        self.target + Vec3::new(sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch) * self.dist
    }

    /// The free-fly camera looking at the target.
    pub fn camera(&self) -> FreeFly {
        FreeFly::looking_along(self.eye(), self.target - self.eye())
    }

    /// Turns the eye around the target by mouse pixels.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw += dx * ORBIT_SENSITIVITY;
        self.pitch = (self.pitch + dy * ORBIT_SENSITIVITY).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Pans the target in the camera's ground plane by mouse pixels (`metres_per_pixel` at the target).
    pub fn pan(&mut self, yaw: f32, dx: f32, dy: f32, metres_per_pixel: f32) {
        let (sin, cos) = yaw.sin_cos();
        let (right, forward) = (Vec3::new(cos, 0.0, -sin), Vec3::new(sin, 0.0, cos));
        self.target += right * (-dx * metres_per_pixel) + forward * (dy * metres_per_pixel);
    }

    /// Dollies the eye towards (`factor` under 1) or away from the target.
    pub fn zoom(&mut self, factor: f32) {
        self.dist = (self.dist * factor).clamp(0.5, 2000.0);
    }

    /// The axis view at the current distance, looking at the target. Front looks north (+z) from the
    /// south, right looks east (+x) from the west; top is straight down to the pitch limit.
    pub fn axis_view(&mut self, view: AxisView) {
        let (yaw, pitch) = match view {
            AxisView::Front => (std::f32::consts::PI, 0.0),
            AxisView::Back => (0.0, 0.0),
            AxisView::Right => (-std::f32::consts::FRAC_PI_2, 0.0),
            AxisView::Left => (std::f32::consts::FRAC_PI_2, 0.0),
            // Straight down is the map mode (numpad 7); up from below leans to the pitch limit.
            AxisView::Bottom => (0.0, -PITCH_LIMIT),
        };
        (self.yaw, self.pitch) = (yaw, pitch);
    }
}

/// The eye dollied towards (`factor` under 1) or away from `towards` (the cursor's ground): the wheel
/// zoom towards the cursor.
pub fn zoom_towards(eye: Vec3, towards: Vec3, factor: f32) -> Vec3 {
    towards + (eye - towards) * factor
}

/// The distance that frames `radius` metres across `fov` (radians, horizontal), with a margin.
pub fn frame_distance(radius: f32, fov: f32) -> f32 {
    ((radius / (fov * 0.5).sin()) * 1.2).clamp(0.5, 2000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_orbit_round_trips_through_the_camera() {
        let target = Vec3::new(10.0, 2.0, 30.0);
        let eye = Vec3::new(10.0, 12.0, 10.0);
        let forward = (target - eye).normalize();
        let orbit = OrbitState::from_view(eye, forward, target);
        assert!((orbit.eye() - eye).length() < 1e-3, "{:?} {eye}", orbit.eye());
        let camera = orbit.camera();
        assert!((camera.forward() - forward).length() < 1e-3);
    }

    #[test]
    fn orbiting_turns_the_eye_and_panning_moves_the_target() {
        let mut orbit = OrbitState { target: Vec3::ZERO, yaw: 0.0, pitch: 0.2, dist: 20.0 };
        let before = orbit.eye();
        orbit.orbit(100.0, 0.0);
        assert!((orbit.eye() - before).length() > 1.0);
        assert!((orbit.eye() - orbit.target).length() - 20.0 < 1e-3);
        orbit.pan(0.0, 10.0, 0.0, 0.5);
        // Yaw 0 faces north: right is east, so 10 px right at 0.5 m/px moves the target 5 m west.
        assert!((orbit.target.x + 5.0).abs() < 1e-4, "{:?}", orbit.target);
        orbit.zoom(0.5);
        assert!((orbit.dist - 10.0).abs() < 1e-4);
    }

    #[test]
    fn axis_views_face_along_the_axes() {
        let mut orbit = OrbitState { target: Vec3::ZERO, yaw: 1.0, pitch: 0.5, dist: 20.0 };
        orbit.axis_view(AxisView::Front);
        assert!((orbit.camera().forward() - Vec3::Z).length() < 1e-3);
        orbit.axis_view(AxisView::Right);
        assert!((orbit.camera().forward() - Vec3::X).length() < 1e-3);
        orbit.axis_view(AxisView::Back);
        assert!((orbit.camera().forward() + Vec3::Z).length() < 1e-3);
        orbit.axis_view(AxisView::Left);
        assert!((orbit.camera().forward() + Vec3::X).length() < 1e-3);
        orbit.axis_view(AxisView::Bottom);
        assert!(orbit.camera().forward().y > 0.99, "{:?}", orbit.camera().forward());
    }

    #[test]
    fn framing_fits_the_radius_and_zooming_moves_towards_the_cursor() {
        assert!((frame_distance(10.0, 1.0) - 10.0 / 0.4794 * 1.2).abs() < 0.1);
        let (eye, cursor) = (Vec3::new(0.0, 10.0, -20.0), Vec3::new(0.0, 0.0, 0.0));
        let zoomed = zoom_towards(eye, cursor, 0.5);
        assert!((zoomed - Vec3::new(0.0, 5.0, -10.0)).length() < 1e-4);
    }
}
