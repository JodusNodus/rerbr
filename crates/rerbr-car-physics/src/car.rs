//! The physical car: a rigid body (the core's mass, inertia and centre of gravity) on four corners, stepped
//! semi-implicitly at the game's fixed step — forces and torques at the current state, velocities, then
//! positions (semi-implicit Euler: stable for the stiff corners at 7 ms and simple to reason about; the
//! tyre's own dynamics are exact-exponential inside the brush). Frames: inside, the car body is the spec's
//! ISO frame (x forward, y left, z up) and the world is the contract's world (z up); at the contract's
//! boundary the body components map to the pose's frame (x left, y back, z up) by [`crate::support::iso_to_body`]
//! per vector. Gravity is world -z.

use crate::aero::Aero;
use crate::defaults;
use crate::driveline::{DriveState, Driveline};
use crate::math3::{self, V3};
use crate::suspension::{self, Corner, Probe};
use crate::tyre::{self, Tyre};
use rbr_car_spec::Layout;
use rerbr_car_contract::{
    BodyRead, CarControl, CarPhysics, CarPose, DriveRead, SteerRead, WheelPose, WheelRead, WorldQuery,
};

/// A wheel's per-step cached read.
#[derive(Clone, Copy, Debug, Default)]
struct WheelState {
    travel: f32,
    rate: f32,
    load: f32,
    spin: f32,
    roll: f32,
    long_slip: f32,
    lat_slip: f32,
    surface: Option<u32>,
    on_ground: bool,
    /// Aligning moment about body up, front wheels (the steering read sums them).
    moment_up: f32,
}

/// Our physical car, built from a spec's core.
pub struct Car {
    spec_name: String,
    mass: f32,
    /// Moments of inertia about the centre of gravity, `[roll, pitch, yaw]` (ISO axes).
    inertia: [f32; 3],
    /// Centre of gravity, ISO car frame relative the spec origin.
    cg_iso: V3,
    corners: [Corner; 4],
    driveline: Driveline,
    drive_state: DriveState,
    aero: Aero,
    calibration: rerbr_tyre_model::brush::Calibration,
    /// Rack travel at full lock, m, and the road-wheel angle it buys (the steering arm guess).
    rack_full: f32,
    rack_per_turn: f32,
    /// Total handbrake torque on the rear axle, N·m.
    handbrake_rear: f32,

    // Dynamic state.
    pos_cg: V3,
    vel_cg: V3,
    /// Orientation quaternion, ISO car frame to world.
    quat: math3::Quat,
    /// Angular velocity, ISO car-frame components, rad/s.
    ang_vel: V3,
    rack: f32,
    wheels: [WheelState; 4],
    tyres: [Tyre; 4],
    prev_travel: [f32; 4],
}

impl Car {
    /// The car's name, for reports.
    pub fn name(&self) -> &str {
        &self.spec_name
    }

    /// The race shift point out of `gear`, rad/s (for test drivers).
    pub fn shift_rpm(&self, gear: i32) -> f32 {
        self.driveline.shift_rpm(gear)
    }

    /// The top forward gear (for test drivers).
    pub fn top_gear(&self) -> i32 {
        self.driveline.top_gear()
    }

    /// Assemble from built parts (see `build`); the car starts at rest at the origin, in gear neutral.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_parts(
        spec_name: String,
        mass: f32,
        inertia: [f32; 3],
        cg_iso: V3,
        corners: [Corner; 4],
        driveline: Driveline,
        aero: Aero,
        calibration: rerbr_tyre_model::brush::Calibration,
        rack_full: f32,
        rack_per_turn: f32,
        handbrake_rear: f32,
    ) -> Car {
        let mut car = Car {
            spec_name,
            mass,
            inertia,
            cg_iso,
            corners,
            driveline,
            drive_state: DriveState::default(),
            aero,
            calibration,
            rack_full,
            rack_per_turn,
            handbrake_rear,
            pos_cg: [0.0, 0.0, 0.0],
            vel_cg: [0.0, 0.0, 0.0],
            quat: [0.0, 0.0, 0.0, 1.0],
            ang_vel: [0.0; 3],
            rack: 0.0,
            wheels: [WheelState::default(); 4],
            tyres: [Tyre::default(); 4],
            prev_travel: [0.0; 4],
        };
        car.drive_state.place(car.driveline.idle_rad_s);
        car
    }

    /// The spec-frame origin's height at the `at_init` hubs (the core's reference, 0 where it lacks one):
    /// a placement helper for tests.
    pub fn origin_height_at_init(&self) -> f32 {
        // The lowest contact point at init, negated: contacts are one radius below their hubs.
        self.corners.iter().map(|c| -(c.mount_iso[2] - c.radius)).fold(0.0f32, f32::max)
    }

    fn rotation(&self) -> math3::Mat3 {
        math3::mat_of(self.quat)
    }

    /// The body-frame (contract) map as a matrix: ISO vector to contract-body components.
    fn iso_matrix() -> math3::Mat3 {
        [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]
    }

    /// Wheel yaw (about body up, positive left) and rolling/left directions in the ISO frame.
    fn wheel_frame(&self, i: usize, steer_yaw_left: f32) -> (V3, V3, f32) {
        let c = &self.corners[i];
        let toe_yaw = if c.side > 0.0 { -c.toe } else { c.toe };
        let yaw = toe_yaw + if c.front { steer_yaw_left } else { 0.0 };
        let (s, co) = yaw.sin_cos();
        ([co, s, 0.0], [-s, co, 0.0], yaw)
    }

    fn wheel_pose(&self, i: usize, steer_yaw_left: f32) -> WheelPose {
        let c = &self.corners[i];
        let w = &self.wheels[i];
        let (_, _, yaw) = self.wheel_frame(i, steer_yaw_left);
        let _ = yaw;
        let anchor_iso = math3::add(c.mount_iso, [0.0, 0.0, w.travel]);
        // The axle: the init spin axis turned by this wheel's steer yaw beyond its init toe.
        let extra = if c.front { steer_yaw_left } else { 0.0 };
        let (s, co) = extra.sin_cos();
        let axle_iso = math3::norm([
            co * c.spin_axis_iso[0] - s * c.spin_axis_iso[1],
            s * c.spin_axis_iso[0] + co * c.spin_axis_iso[1],
            c.spin_axis_iso[2],
        ]);
        // Orientation: the wheel frame (rolling, left, up) rolled by the roll angle about its left axis,
        // axes expressed in the contract's body frame.
        let (fwd, left, _) = self.wheel_frame(i, steer_yaw_left);
        let up = math3::cross(fwd, left);
        let (sr, cr) = w.roll.sin_cos();
        let fwd_r = math3::sub(math3::scale(fwd, cr), math3::scale(up, sr));
        let up_r = math3::add(math3::scale(fwd, sr), math3::scale(up, cr));
        let to_body = |v: V3| crate::support::iso_to_body(v);
        let m = math3::from_columns(to_body(fwd_r), to_body(left), to_body(up_r));
        WheelPose {
            anchor: to_body(anchor_iso),
            orientation: math3::quat_of(&m),
            axle: to_body(axle_iso),
            hub_offset: 0.0,
            roll: w.roll,
            strut_travel: w.travel,
        }
    }
}

impl CarPhysics for Car {
    fn step(&mut self, dt: f32, control: &CarControl, world: &mut dyn WorldQuery) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let r = self.rotation();
        let up_world = math3::mul_v(&r, [0.0, 0.0, 1.0]);
        let fwd_world = math3::mul_v(&r, [1.0, 0.0, 0.0]);

        // Steering: the rack follows the control directly (no slew or linkage yet); road-wheel yaw is the
        // rack's share of full lock about each front wheel's init toe. Positive control steers right.
        self.rack = control.steering.clamp(-1.0, 1.0) * self.rack_full;
        let steer_angle_right = if self.rack_full > 0.0 { self.rack / defaults::STEERING_ARM } else { 0.0 };
        let steer_yaw_left = -steer_angle_right;

        // A little world query per corner, then the tyres.
        let mut probes =
            [Probe { travel: 0.0, rate: 0.0, force: 0.0, on_ground: false, centre_world: math3::ZERO, hit: None }; 4];
        let mut contacts = [tyre::Contact::default(); 4];
        let omega_world = math3::mul_v(&r, self.ang_vel);
        for i in 0..4 {
            let probe =
                suspension::probe(&self.corners[i], &r, self.pos_cg, self.cg_iso, self.prev_travel[i], dt, world);
            probes[i] = probe;
            self.prev_travel[i] = probe.travel;
            self.wheels[i].travel = probe.travel;
            self.wheels[i].rate = probe.rate;
            self.wheels[i].load = probe.force;
            self.wheels[i].on_ground = probe.on_ground;
            if !probe.on_ground {
                self.tyres[i].reset();
                self.wheels[i].surface = None;
                self.wheels[i].long_slip = 0.0;
                self.wheels[i].lat_slip = 0.0;
                self.wheels[i].moment_up = 0.0;
                continue;
            }
            let hit = probe.hit.expect("on the ground has a hit");
            self.wheels[i].surface = Some(hit.surface_tags[0]);
            // Surface friction: blend the two tags' reads (the first whole at blend 0).
            let s0 = world.surface(hit.surface_tags[0]);
            let s1 = world.surface(hit.surface_tags[1]);
            let b = hit.surface_blend.clamp(0.0, 1.0);
            let surf_static = s0.friction_static + (s1.friction_static - s0.friction_static) * b;
            let surf_kinetic = s0.friction_kinetic + (s1.friction_kinetic - s0.friction_kinetic) * b;
            let wetness = (s0.wetness + (s1.wetness - s0.wetness) * b).clamp(0.0, 1.0);
            // Contact-point velocity: body motion plus the travel's own (the hub rides its strut).
            let contact = hit.point;
            let arm = math3::sub(contact, self.pos_cg);
            let mut v_contact = math3::add(self.vel_cg, math3::cross(omega_world, arm));
            v_contact = math3::add(v_contact, math3::scale(up_world, probe.rate));
            let (fwd_w, left_w, _) = self.wheel_frame(i, steer_yaw_left);
            let fwd_w_world = math3::mul_v(&r, fwd_w);
            let left_w_world = math3::mul_v(&r, left_w);
            let v_fwd = math3::dot(v_contact, fwd_w_world);
            let v_left = math3::dot(v_contact, left_w_world);
            let camber_slip = rerbr_tyre_model::brush::camber_slip_velocity(
                f64::from(self.corners[i].camber.sin()),
                f64::from(self.wheels[i].spin * self.corners[i].radius),
            );
            let contact_force = self.tyres[i].contact(
                &self.calibration,
                dt,
                probe.force,
                v_fwd,
                v_left,
                self.wheels[i].spin,
                self.corners[i].radius,
                surf_static,
                surf_kinetic,
                wetness,
                camber_slip,
            );
            contacts[i] = contact_force;
            self.wheels[i].long_slip = contact_force.long_slip;
            self.wheels[i].lat_slip = contact_force.lat_slip;
            self.wheels[i].moment_up = contact_force.moment_up;
        }

        // Body forces and torques about the centre of gravity.
        let mut force = math3::scale([0.0, 0.0, -1.0], self.mass * defaults::GRAVITY);
        let mut torque = math3::ZERO;
        for i in 0..4 {
            if !probes[i].on_ground {
                continue;
            }
            let hit = probes[i].hit.expect("hit");
            let (fwd_w, left_w, _) = self.wheel_frame(i, steer_yaw_left);
            let f = math3::add(
                math3::add(
                    math3::scale(math3::mul_v(&r, fwd_w), contacts[i].forward),
                    math3::scale(math3::mul_v(&r, left_w), contacts[i].left),
                ),
                math3::scale(math3::norm(hit.normal), probes[i].force),
            );
            force = math3::add(force, f);
            let arm = math3::sub(hit.point, self.pos_cg);
            torque = math3::add(torque, math3::cross(arm, f));
            // The aligning moment about the ground normal (through the contact).
            torque = math3::add(torque, math3::scale(up_world, contacts[i].moment_up));
        }
        // Aero.
        let v_forward = math3::dot(self.vel_cg, fwd_world);
        let axle_points = [
            math3::sub(
                math3::scale(math3::add(self.corners[0].mount_iso, self.corners[1].mount_iso), 0.5),
                self.cg_iso,
            ),
            math3::sub(
                math3::scale(math3::add(self.corners[2].mount_iso, self.corners[3].mount_iso), 0.5),
                self.cg_iso,
            ),
        ];
        let (aero_force, aero_torque) = crate::aero::forces(&self.aero, v_forward, &r, self.pos_cg, axle_points);
        force = math3::add(force, aero_force);
        torque = math3::add(torque, aero_torque);

        // Semi-implicit Euler: velocities, then positions and orientation.
        self.vel_cg = math3::add(self.vel_cg, math3::scale(force, dt / self.mass));
        let torque_body = math3::mul_t_v(&r, torque);
        let inertia_omega =
            [self.inertia[0] * self.ang_vel[0], self.inertia[1] * self.ang_vel[1], self.inertia[2] * self.ang_vel[2]];
        let gyro = math3::cross(self.ang_vel, inertia_omega);
        let alpha = [
            (torque_body[0] - gyro[0]) / self.inertia[0],
            (torque_body[1] - gyro[1]) / self.inertia[1],
            (torque_body[2] - gyro[2]) / self.inertia[2],
        ];
        self.ang_vel = math3::add(self.ang_vel, math3::scale(alpha, dt));
        self.pos_cg = math3::add(self.pos_cg, math3::scale(self.vel_cg, dt));
        let omega_world_new = math3::mul_v(&r, self.ang_vel);
        let angle = math3::len(omega_world_new) * dt;
        if angle > 1e-12 {
            let dq = math3::axis_angle(math3::scale(omega_world_new, 1.0 / math3::len(omega_world_new)), angle);
            self.quat = math3::normalize(math3::mul_q(dq, self.quat));
        }

        // Driveline and wheel spins (the tyres' forward forces above are this step's).
        let mut inertias = [0.0f32; 4];
        let mut radii = [0.0f32; 4];
        let mut brake_max = [0.0f32; 4];
        let mut forward_forces = [0.0f32; 4];
        let driven_count = match self.driveline.layout {
            Layout::Fwd | Layout::Rwd => 2.0,
            Layout::Awd => 4.0,
        };
        for i in 0..4 {
            inertias[i] = self.corners[i].wheel_inertia;
            radii[i] = self.corners[i].radius;
            brake_max[i] = self.corners[i].brake_max_torque;
            forward_forces[i] = contacts[i].forward;
            let driven = match self.driveline.layout {
                Layout::Fwd => i < 2,
                Layout::Rwd => i >= 2,
                Layout::Awd => true,
            };
            if driven {
                inertias[i] += self.driveline.gearbox_out_inertia / driven_count;
            }
        }
        let spins: [f32; 4] = std::array::from_fn(|i| self.wheels[i].spin);
        let next_spins = self.drive_state.step(
            &self.driveline,
            dt,
            control,
            &spins,
            &inertias,
            &forward_forces,
            &radii,
            &brake_max,
            self.handbrake_rear,
        );
        for (wheel, &spin) in self.wheels.iter_mut().zip(&next_spins) {
            wheel.spin = spin;
            wheel.roll = (wheel.roll + spin * dt).rem_euclid(20.0 * std::f32::consts::PI);
        }
        // Keep the steering yaw for the reads (pose/wheels recompute it from the rack).
        let _ = steer_yaw_left;
    }

    fn place(&mut self, pose: CarPose) {
        // Contract pose to the internal ISO frame: R_sim = R_pose · M (see the module docs).
        let r_pose = math3::mat_of(math3::normalize(pose.orientation));
        let r_sim = math3::mul_m(&r_pose, &Self::iso_matrix());
        self.quat = math3::quat_of(&r_sim);
        let r = self.rotation();
        self.pos_cg = math3::add(pose.position, math3::mul_v(&r, self.cg_iso));
        self.vel_cg = pose.velocity;
        self.ang_vel = math3::ZERO;
        self.rack = 0.0;
        self.drive_state.place(self.driveline.idle_rad_s);
        for i in 0..4 {
            self.wheels[i] = WheelState { travel: 0.0, ..Default::default() };
            self.tyres[i].reset();
            self.prev_travel[i] = 0.0;
        }
    }

    fn pose(&self) -> CarPose {
        let r = self.rotation();
        let origin = math3::sub(self.pos_cg, math3::mul_v(&r, self.cg_iso));
        let omega_world = math3::mul_v(&r, self.ang_vel);
        // Velocity of the body origin: the centre-of-gravity velocity less the rotation's share.
        let velocity = math3::add(self.vel_cg, math3::cross(omega_world, math3::neg(math3::mul_v(&r, self.cg_iso))));
        let r_pose = math3::mul_m(&r, &math3::transpose(&Self::iso_matrix()));
        CarPose { position: origin, orientation: math3::quat_of(&r_pose), velocity }
    }

    fn wheels(&self) -> [WheelRead; 4] {
        let steer_yaw_left = if self.rack_full > 0.0 { -self.rack / defaults::STEERING_ARM } else { 0.0 };
        std::array::from_fn(|i| {
            let w = &self.wheels[i];
            WheelRead {
                pose: self.wheel_pose(i, steer_yaw_left),
                spin: w.spin,
                rim_speed: w.spin * self.corners[i].radius,
                load: w.load,
                longitudinal_slip: w.long_slip,
                lateral_slip: w.lat_slip,
                surface: w.surface,
                on_ground: w.on_ground,
            }
        })
    }

    fn drive(&self) -> DriveRead {
        DriveRead {
            gear: self.drive_state.gear,
            engine_speed: self.drive_state.engine_speed,
            clutch: self.drive_state.clutch_engagement,
            rev_limit: self.driveline.rev_limit_rad_s,
            throttle: self.drive_state.throttle,
        }
    }

    fn steering(&self) -> SteerRead {
        // Aligning moments at the front wheels, referred to the column through the rack and ratio.
        let moment: f32 = self.wheels[0].moment_up + self.wheels[1].moment_up;
        let behind_ratio = if self.rack_full > 0.0 && self.rack_per_turn > 0.0 {
            (1.0 / defaults::STEERING_ARM) * self.rack_per_turn
        } else {
            0.0
        };
        // Column angle grows with the rack; a positive (rightward) rack needs a positive torque to hold
        // against a moment that steers left. The moment about body up is positive leftward (counter-
        // clockwise from above), so the column torque that balances it is negative of it, scaled.
        SteerRead { rack: self.rack, steering_torque: -moment * behind_ratio }
    }

    fn body(&self) -> BodyRead {
        BodyRead {
            mass: self.mass,
            inertia: self.inertia,
            cg: crate::support::iso_to_body(self.cg_iso),
            angular_velocity: crate::support::iso_to_body(self.ang_vel),
        }
    }
}
