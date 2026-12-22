//! The driving cameras meter the same patch of road from the car, independent
//! of the player's seat, lens, screen layout, head motion and windscreen.

use super::frame::{mark, span, View};
use super::Renderer;
use crate::camera::Lens;
use crate::car::cabin::pane_through;
use crate::post::ROAD_SIZE;
use crate::profile::Profiler;
use glam::{Mat4, Vec3};

/// Where the meter looks in the car's model space: ahead, 4.6 degrees down.
const FORWARD: Vec3 = Vec3::new(0.0, -0.08, -1.0);

fn lens(body: Mat4, mount: Vec3) -> Lens {
    Lens {
        eye: body.transform_point3(mount),
        forward: body.transform_vector3(FORWARD).normalize(),
        up: body.transform_vector3(Vec3::Y).normalize(),
        fov: 75.0_f32.to_radians(),
        near: 0.1,
    }
}

impl Renderer {
    /// The unadjusted driver's eye in model space for the cockpit, bonnet and
    /// bumper views. Other cameras meter their own frames. `windscreen` is the
    /// outward normal in model space of the pane the view looks through, if any:
    /// the eye adapts to the road as the glass passes it.
    pub fn set_meter_mount(&mut self, mount: Option<Vec3>, windscreen: Option<Vec3>) {
        self.meter_mount = mount;
        self.post.road.through = windscreen.map_or(1.0, |n| pane_through(n.dot(FORWARD.normalize()).abs()));
    }

    pub(super) fn draw_road_meter(
        &self,
        profiler: &mut Option<Profiler>,
        before: &mut Option<impl FnOnce() -> wgpu::CommandBuffer>,
    ) -> Option<Mat4> {
        let camera = lens(self.car_body?, self.meter_mount?);
        let aspect = ROAD_SIZE.0 as f32 / ROAD_SIZE.1 as f32;
        let vp = camera.view_projection(aspect);
        let road = &self.post.road;
        // The surroundings pass draws the stage with the lamps, without the car.
        self.write_frames(vp, camera.sky_view_projection(aspect), None, View::Surroundings, ROAD_SIZE.1);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let start = mark(profiler, &mut encoder);
        self.draw_scene(
            &mut encoder,
            [&road.colour, &road.depth],
            vp,
            View::Surroundings,
            true,
            ROAD_SIZE.1,
            &mut None,
        );
        span(profiler, &mut encoder, "road meter", start);
        self.queue.submit(before.take().map(|draw| draw()).into_iter().chain([encoder.finish()]));
        Some(vp.inverse())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_meter_tracks_the_car_through_a_turn() {
        let seat = Vec3::new(0.35, 1.1, 0.2);
        let body =
            Mat4::from_translation(Vec3::new(50.0, 3.0, 12.0)) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let camera = lens(body, seat);
        let vp = camera.view_projection(2.0);
        assert!(crate::camera::eye(vp).distance(body.transform_point3(seat)) < 1e-4);
        let forward = crate::camera::forward(vp);
        assert!(forward.x < -0.99 && forward.y < 0.0);
        let road = vp.project_point3(body.transform_point3(Vec3::new(0.0, 0.0, -20.0)));
        assert!(road.x.abs() < 0.1 && road.y.abs() < 0.1 && road.z > 0.0);
    }
}
