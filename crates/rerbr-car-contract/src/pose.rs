//! A car's and a wheel's pose at one physics step, in SI units (metres, m/s, rad and rad/s).
//!
//! Frame (proven on the reference drives, see `rbr_recording::pose`): the physics is z-up, body `+Z` is world up,
//! the car drives along body `-Y`, and orientation is the active rotation of the quaternion `[x, y, z, w]`, so
//! `world = position + R·local`.

/// Below this speed, m/s, the direction of travel is noise and [`CarPose::heading`] is `None`.
const MOVING_SPEED: f32 = 0.1;

/// A car's pose and velocity at one physics step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarPose {
    /// Position, m.
    pub position: [f32; 3],
    /// Orientation quaternion `[x, y, z, w]`.
    pub orientation: [f32; 4],
    /// Velocity, m/s.
    pub velocity: [f32; 3],
}

impl CarPose {
    /// Position and velocity at a body-fixed point. Both the offset and angular velocity are in body axes.
    pub fn at_point(&self, point: [f32; 3], angular_velocity: [f32; 3]) -> Self {
        let arm = self.rotate(point);
        let omega = self.rotate(angular_velocity);
        let cross = [
            omega[1] * arm[2] - omega[2] * arm[1],
            omega[2] * arm[0] - omega[0] * arm[2],
            omega[0] * arm[1] - omega[1] * arm[0],
        ];
        CarPose {
            position: std::array::from_fn(|i| self.position[i] + arm[i]),
            velocity: std::array::from_fn(|i| self.velocity[i] + cross[i]),
            orientation: self.orientation,
        }
    }

    /// Speed, m/s: the length of the velocity.
    pub fn speed(&self) -> f32 {
        let [x, y, z] = self.velocity;
        (x * x + y * y + z * z).sqrt()
    }

    /// A body-frame vector in world coordinates, without the position: `R·v` for the active rotation of
    /// `orientation`.
    pub fn rotate(&self, v: [f32; 3]) -> [f32; 3] {
        let [x, y, z, w] = self.orientation;
        let m = [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
            [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
            [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
        ];
        m.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
    }

    /// A car-frame point in world coordinates: `position + R·local`. Wheel world positions are
    /// `car.to_world(wheel.anchor)`.
    pub fn to_world(&self, local: [f32; 3]) -> [f32; 3] {
        let r = self.rotate(local);
        let p = self.position;
        [p[0] + r[0], p[1] + r[1], p[2] + r[2]]
    }

    /// The car's forward direction in world coordinates: body `-Y`, proven in the module docs of
    /// `rbr_recording::pose`.
    pub fn forward(&self) -> [f32; 3] {
        self.rotate([0.0, -1.0, 0.0])
    }

    /// Direction of travel, rad: the yaw of the horizontal velocity, `atan2(y, x)`. The physics is z-up, so the
    /// horizontal plane is x and y. This is the course over the ground (it differs from [`CarPose::forward`] when
    /// the car slides). `None` below [`MOVING_SPEED`].
    pub fn heading(&self) -> Option<f32> {
        let [x, y, _] = self.velocity;
        (self.speed() >= MOVING_SPEED).then(|| libm::atan2f(y, x))
    }
}

/// One wheel's state at one physics step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelPose {
    /// Mount point, m, in the car's frame. The world position is `CarPose::to_world(anchor)`.
    pub anchor: [f32; 3],
    /// Wheel orientation quaternion `[x, y, z, w]`. Its frame is not proven.
    pub orientation: [f32; 4],
    /// The wheel axle, a unit vector in the car's frame, pointing out of the car.
    pub axle: [f32; 3],
    /// The tyre's `HubOffset` (HUB1; 0 for a recording, which does not carry it).
    pub hub_offset: f32,
    /// Roll angle about the axle, rad, wrapped at 20π.
    pub roll: f32,
    /// Strut travel, m.
    pub strut_travel: f32,
}

impl WheelPose {
    /// The tyre's centre, m, in the car's frame: the anchor moved along the axle by `HubOffset`, as `Copy100`
    /// (0x5390d0) does for the wheel's pose. `M3B900` stored the hub `HubOffset` the other way, so the anchor sits
    /// inboard or outboard of the tyre by it.
    pub fn centre(&self) -> [f32; 3] {
        std::array::from_fn(|i| self.anchor[i] + self.hub_offset * self.axle[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF_TURN: f32 = std::f32::consts::FRAC_1_SQRT_2;

    fn car_at(position: [f32; 3], orientation: [f32; 4]) -> CarPose {
        CarPose { position, orientation, velocity: [0.0; 3] }
    }

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn speed_and_heading() {
        let car = CarPose { position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [3.0, 4.0, 0.0] };
        assert_eq!(car.speed(), 5.0);
        assert_eq!(car.heading(), Some(4.0f32.atan2(3.0)));
    }

    #[test]
    fn heading_is_none_when_stopped() {
        let stopped = CarPose { position: [0.0; 3], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.05, 0.0, 0.0] };
        assert_eq!(stopped.heading(), None);
    }

    #[test]
    fn identity_rotation_keeps_the_axes() {
        let car = car_at([10.0, 20.0, 30.0], [0.0, 0.0, 0.0, 1.0]);
        assert!(near(car.to_world([1.0, 2.0, 3.0]), [11.0, 22.0, 33.0]));
        assert!(near(car.forward(), [0.0, -1.0, 0.0]));
    }

    #[test]
    fn quarter_turn_about_z_maps_x_to_y() {
        // Active rotation of 90 degrees about +Z: x goes to y, and -Y (forward) goes to +X.
        let car = car_at([0.0; 3], [0.0, 0.0, HALF_TURN, HALF_TURN]);
        assert!(near(car.rotate([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]));
        assert!(near(car.forward(), [1.0, 0.0, 0.0]));
    }

    #[test]
    fn the_centre_is_the_anchor_moved_along_the_axle_by_the_hub_offset() {
        let pose = WheelPose {
            anchor: [-0.795, -0.3, 1.4],
            orientation: [0.0; 4],
            axle: [-1.0, 0.0, 0.0],
            hub_offset: -0.045,
            roll: 0.0,
            strut_travel: 0.0,
        };
        assert!(near(pose.centre(), [-0.75, -0.3, 1.4]));
        assert!(near(WheelPose { hub_offset: 0.0, ..pose }.centre(), [-0.795, -0.3, 1.4]));
    }
}
