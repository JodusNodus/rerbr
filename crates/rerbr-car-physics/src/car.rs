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
use crate::suspension::{self, Corner, Probe};
use glam::{Mat3, Quat, Vec3};
use rbr_car_spec::Layout;
use rerbr_car_contract::{
    BodyRead, CarControl, CarPhysics, CarPose, CollisionBox, DriveRead, SteerRead, WheelPose, WheelRead, WorldQuery,
};
use rerbr_tyre_model::wheel::{Force as TyreForce, Input as TyreInput, Surface, Tyre};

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
    /// The tyre's lateral force (positive leftward) and the contact's forward speed, for the reads.
    left: f32,
    /// The tyre's longitudinal force (positive forward, driving) on the car.
    forward: f32,
    v_forward: f32,
    /// The tyre's loaded radius from its last step, m (the unloaded radius at placement).
    loaded_radius: f32,
    /// The tyre's in-plane force per newton of load from its last step, world (the jacking term of the normal load).
    traction: Vec3,
    /// What the sound hears of the wheel ([`WheelSound`]), from its last step.
    sound: WheelSound,
}

/// What the sound model hears of one wheel after a step (ours; the NGP record's words it fills are named in
/// `rbr-standalone`'s `Physical::sound`). Zero with the wheel in the air.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelSound {
    /// The two material tags under the wheel and the blend from the first to the second, 0 to 1.
    pub tags: [u32; 2],
    pub blend: f32,
    /// The tyre's slide: the patch's combined slip, 1 where it slides whole (`rerbr_tyre_model::wheel::Force::slide`).
    pub slide: f32,
    /// The contact point's speed over the ground, m/s, and the spin the ground speed does not explain, rad/s.
    pub ground_speed: f32,
    pub spin_slip: f32,
    /// The contact point's speed along the rolling direction against the tyre's rim, `|R spin - v_forward|`, and
    /// across it `|v_left|`, m/s: how fast the patch drags over the ground.
    pub slip_speed: f32,
    pub lateral_speed: f32,
    /// The strut's velocity along its travel, m/s: negative compressing (NGP's sign).
    pub strut_velocity: f32,
    /// The compression speed, m/s, while the strut rides its bump rubber, else 0.
    pub bump: f32,
}

/// Our physical car, built from a spec's core.
pub struct Car {
    spec_name: String,
    mass: f32,
    /// Moments of inertia about the centre of gravity, `[roll, pitch, yaw]` (ISO axes).
    inertia: [f32; 3],
    /// Centre of gravity, ISO car frame relative the spec origin.
    cg_iso: Vec3,
    corners: [Corner; 4],
    /// The anti-roll bars' rates per axle (front, rear), N per metre of element-travel difference
    /// between the axle's two corners along their struts.
    anti_roll_bars: [f32; 2],
    driveline: Driveline,
    drive_state: DriveState,
    aero: Aero,
    /// Rack travel at full lock, m (the corners' kinematics turn the wheels by it).
    rack_full: f32,
    /// The front wheels' mean turn per metre of rack at init, rad/m (the steering's reads).
    steer_gain: f32,
    rack_per_turn: f32,
    /// Total handbrake torque on the rear axle, N·m.
    handbrake_rear: f32,

    // Dynamic state.
    pos_cg: Vec3,
    vel_cg: Vec3,
    /// Orientation quaternion, ISO car frame to world.
    quat: Quat,
    /// Angular velocity, ISO car-frame components, rad/s.
    ang_vel: Vec3,
    rack: f32,
    /// The collision box, ISO car frame relative the spec origin: centre and half extents.
    shape_iso: (Vec3, Vec3),
    wheels: [WheelState; 4],
    tyres: [Box<dyn Tyre>; 4],
    prev_travel: [f32; 4],
}

impl Car {
    /// What the sound hears of each wheel after the last step ([`WheelSound`]).
    pub fn wheel_sounds(&self) -> [WheelSound; 4] {
        std::array::from_fn(|i| self.wheels[i].sound)
    }

    /// The car's name, for reports.
    pub fn name(&self) -> &str {
        &self.spec_name
    }

    /// The race shift point out of `gear`, rad/s (for test drivers).
    pub fn shift_rpm(&self, gear: i32) -> f32 {
        self.driveline.shift_rpm(gear)
    }

    /// The idle speed, rad/s (the aids' reference).
    pub fn idle_speed(&self) -> f32 {
        self.driveline.idle_rad_s
    }

    /// The crank speed of the curve's peak torque, rad/s (where the aids' clutch is fully in).
    pub fn peak_torque_speed(&self) -> f32 {
        self.driveline.peak_torque_speed()
    }

    /// The signed total ratio (gear × final drive) of `gear` in the drive's numbers (-1 reverse, 0 neutral).
    pub fn gear_ratio(&self, gear: i32) -> f32 {
        self.driveline.ratio(gear)
    }

    /// The speed the driven wheels turn the gearbox input at in the gear now, rad/s: the wheels' mean spin times the
    /// gear's ratio, positive in either direction of travel the gear drives (0 in neutral). The crank's speed when
    /// the clutch is locked.
    pub fn gearbox_input_speed(&self) -> f32 {
        let spins = |range: std::ops::Range<usize>| range.map(|i| self.wheels[i].spin).sum::<f32>();
        let mean = match self.driveline.layout {
            Layout::Fwd => 0.5 * spins(0..2),
            Layout::Rwd => 0.5 * spins(2..4),
            Layout::Awd => 0.25 * spins(0..4),
        };
        mean * self.driveline.ratio(self.drive_state.gear)
    }

    /// Lets the tyres' contact patches go (their states as at placement), as rolling the car a little would: a
    /// car lowered onto its wheels keeps the scrub of its wheels' track change as side force, which holds it up.
    pub fn relax_tyres(&mut self) {
        for tyre in &mut self.tyres {
            tyre.reset();
        }
    }

    /// Stands the car on its wheels: `seconds` of steps with the brakes held, the tyres let go twice on the way
    /// down ([`Car::relax_tyres`]), so it rests at its springs' height as a car rolled to the spot does.
    pub fn settle(&mut self, dt: f32, world: &mut dyn WorldQuery, seconds: f32) {
        let hold = CarControl { brake: 1.0, handbrake: 1.0, ..CarControl::default() };
        let steps = (seconds / dt).round() as u32;
        for k in 0..steps {
            if k == steps / 2 || k == 3 * steps / 4 {
                self.relax_tyres();
            }
            self.step(dt, &hold, world);
        }
    }

    /// A corner's kinematics (for tests and reports).
    pub fn kinematics(&self, corner: usize) -> &crate::kinematics::Kinematics {
        &self.corners[corner].kin
    }

    /// The clutch's transmitted crank torque in the last step, N·m (positive engine-to-wheels; for presentation).
    pub fn clutch_torque(&self) -> f32 {
        self.drive_state.clutch_torque
    }

    /// The engine model's state after the last step and whether the car has a turbo (for presentation: gauges,
    /// sound).
    pub fn engine_telemetry(&self) -> (rbr_engine::Telemetry, bool) {
        (self.drive_state.telemetry(), self.driveline.engine_params.turbo)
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
        cg_iso: Vec3,
        corners: [Corner; 4],
        anti_roll_bars: [f32; 2],
        driveline: Driveline,
        aero: Aero,
        tyres: [Box<dyn Tyre>; 4],
        rack_full: f32,
        rack_per_turn: f32,
        handbrake_rear: f32,
        engine_model: Box<dyn rbr_engine::Model>,
    ) -> Car {
        let steer_gain = (corners[0].kin.steer_gain() + corners[1].kin.steer_gain()) / 2.0;
        let mut car = Car {
            spec_name,
            mass,
            inertia,
            cg_iso,
            corners,
            anti_roll_bars,
            driveline,
            drive_state: DriveState::new(engine_model),
            aero,
            rack_full,
            steer_gain,
            rack_per_turn,
            handbrake_rear,
            pos_cg: Vec3::ZERO,
            vel_cg: Vec3::ZERO,
            quat: Quat::IDENTITY,
            ang_vel: Vec3::ZERO,
            rack: 0.0,
            shape_iso: (Vec3::ZERO, Vec3::ZERO),
            wheels: [WheelState::default(); 4],
            tyres,
            prev_travel: [0.0; 4],
        };
        car.drive_state.place(car.driveline.idle_rad_s);
        car.shape_iso = collision_box(&car.corners);
        for i in 0..4 {
            car.wheels[i].loaded_radius = car.corners[i].radius;
        }
        car
    }

    /// The spec-frame origin's height at the `at_init` hubs (the core's reference, 0 where it lacks one):
    /// a placement helper for tests.
    pub fn origin_height_at_init(&self) -> f32 {
        // The lowest contact point at init, negated: contacts are one radius below their hubs.
        self.corners.iter().map(|c| -(c.kin.at(0.0, 0.0).centre.z - c.radius)).fold(0.0f32, f32::max)
    }

    fn rotation(&self) -> Mat3 {
        Mat3::from_quat(self.quat)
    }

    /// The body-frame (contract) map as a matrix: ISO vector to contract-body components.
    fn iso_matrix() -> Mat3 {
        // Columns are the images of the ISO basis vectors under iso -> body component mapping.
        Mat3::from_cols(Vec3::new(0.0, -1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::Z)
    }

    /// The tyre's rolling and left directions on the ground plane `n` for a wheel whose spin axis (out of the car) is
    /// `spin`, any frame: the left is the axle pointing left, the rolling direction `left x n`, both in the plane.
    fn ground_frame(&self, i: usize, spin: Vec3, n: Vec3) -> (Vec3, Vec3) {
        ground_frame(spin, n, self.corners[i].side)
    }

    /// The second argument of corner `i`'s kinematics: the rack, or for a twist-beam corner the other wheel of its
    /// axle's travel (`travel_of`).
    fn kin_arg(&self, i: usize, rack: f32, travel_of: impl Fn(usize) -> f32) -> f32 {
        if self.corners[i].kin.is_twist_beam() {
            travel_of(i ^ 1)
        } else {
            rack
        }
    }

    /// Each corner's anti-roll bar force along its element, N: per axle the pair from the corners' travel difference,
    /// 0 for an axle with no bar or a wheel off the ground.
    fn bar_forces(&self, probes: &[Probe; 4]) -> [f32; 4] {
        let mut out = [0.0f32; 4];
        for (axle, &rate) in self.anti_roll_bars.iter().enumerate() {
            let (l, rgt) = (2 * axle, 2 * axle + 1);
            if rate > 0.0 && probes[l].on_ground && probes[rgt].on_ground {
                (out[l], out[rgt]) = suspension::anti_roll_bar_forces(rate, probes[l].travel, probes[rgt].travel);
            }
        }
        out
    }

    fn wheel_pose(&self, i: usize) -> WheelPose {
        let c = &self.corners[i];
        let w = &self.wheels[i];
        let pose = c.kin.at(w.travel, self.kin_arg(i, self.rack, |j| self.wheels[j].travel));
        // Orientation: the wheel frame (rolling, left = the axle pointing left, up), rolled by the roll angle about
        // its left axis, axes expressed in the contract's body frame.
        let left = pose.spin_axis * c.side;
        let fwd = left.cross(Vec3::Z).normalize_or_zero();
        let up = fwd.cross(left);
        let (sr, cr) = w.roll.sin_cos();
        let fwd_r = fwd * cr - up * sr;
        let up_r = fwd * sr + up * cr;
        let to_body = crate::support::iso_to_body;
        let m = Mat3::from_cols(to_body(fwd_r), to_body(left), to_body(up_r));
        WheelPose {
            anchor: to_body(pose.centre).to_array(),
            orientation: Quat::from_mat3(&m).to_array(),
            axle: to_body(pose.spin_axis).to_array(),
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
        let fwd_world = r * Vec3::X;

        // Steering: the rack follows the control directly (no slew); the corners' kinematics turn the wheels by it.
        // Positive control steers right.
        self.rack = control.steering.clamp(-1.0, 1.0) * self.rack_full;
        let rack = self.rack;

        // A little world query per corner, then the tyres.
        let mut probes: [Option<Probe>; 4] = [None; 4];
        let mut contacts = [TyreForce::default(); 4];
        let omega_world = r * self.ang_vel;
        // The centre stands at the tyre's loaded radius under the corner's load, and that load is the element's
        // force at the travel that radius gives: solve the two together by iteration within the step (starting
        // from last step's loaded radius), never by carrying the deflection across steps, which pumps the bounce.
        // The spring force (not the damping-inclusive load) is asked at, so the iteration contracts by the
        // spring-to-tyre stiffness ratio instead of hunting on the rate term.
        let run = |i: usize, loaded: f32, prev: &[f32; 4]| {
            suspension::probe(
                &self.corners[i],
                &r,
                self.pos_cg,
                self.cg_iso,
                self.prev_travel[i],
                self.kin_arg(i, rack, |j| prev[j]),
                dt,
                world,
                loaded,
            )
        };
        let mut loaded: [f32; 4] = std::array::from_fn(|i| self.wheels[i].loaded_radius);
        let mut cur = self.prev_travel;
        for i in 0..4 {
            let outer = self.corners[i].radius;
            let mut probe = run(i, loaded[i], &cur);
            if probe.on_ground {
                for _ in 0..2 {
                    let static_load = probe.normal_load(probe.element_spring, Vec3::ZERO);
                    let next = self.tyres[i].loaded_radius(static_load, outer);
                    if !next.is_finite() || next <= 0.0 {
                        break;
                    }
                    let next = next.clamp(outer * 0.5, outer);
                    if (next - loaded[i]).abs() < 1e-4 {
                        loaded[i] = next;
                        break;
                    }
                    loaded[i] = next;
                    probe = run(i, loaded[i], &cur);
                    if !probe.on_ground {
                        break;
                    }
                }
            }
            cur[i] = probe.travel;
            probes[i] = Some(probe);
        }
        let mut probes = probes.map(|p| p.expect("every corner probed"));
        // The anti-roll bars carry part of each wheel's load, so part of the tyre's deflection: the bars' forces
        // from the corners' travels join the spring in the load the tyre is asked at (the pass above left them
        // out, the partner wheel's travel not being known yet), and the corners whose radius moved are probed again.
        if self.anti_roll_bars.iter().any(|&k| k > 0.0) {
            for _ in 0..2 {
                let bars = self.bar_forces(&probes);
                let mut moved = false;
                for i in 0..4 {
                    if !probes[i].on_ground {
                        continue;
                    }
                    let outer = self.corners[i].radius;
                    let load = probes[i].normal_load(probes[i].element_spring + bars[i], Vec3::ZERO);
                    let next = self.tyres[i].loaded_radius(load, outer);
                    if !next.is_finite() || next <= 0.0 {
                        continue;
                    }
                    let next = next.clamp(outer * 0.5, outer);
                    if (next - loaded[i]).abs() >= 1e-4 {
                        loaded[i] = next;
                        probes[i] = run(i, next, &cur);
                        cur[i] = probes[i].travel;
                        moved = true;
                    }
                }
                if !moved {
                    break;
                }
            }
        }
        for (i, probe) in probes.iter().enumerate() {
            self.wheels[i].loaded_radius = if probe.on_ground { loaded[i] } else { self.corners[i].radius };
            self.prev_travel[i] = probe.travel;
            self.wheels[i].travel = probe.travel;
            self.wheels[i].rate = probe.rate;
            self.wheels[i].on_ground = probe.on_ground;
            let rides = probe.on_ground && self.corners[i].on_bump_stop(probe.travel);
            self.wheels[i].sound = WheelSound {
                strut_velocity: -probe.rate,
                bump: if rides { probe.rate.max(0.0) } else { 0.0 },
                ..WheelSound::default()
            };
        }

        // The anti-roll bars: per axle, the bar's force pair from the two corners' element-travel difference,
        // added to the element forces before the loads are taken. Only with both wheels on the ground: a
        // hanging wheel's corner carries nothing to transfer.
        let bars = self.bar_forces(&probes);
        for (probe, bar) in probes.iter_mut().zip(bars) {
            probe.element_force += bar;
        }
        // The normal loads: the element forces through the wheels' paths (virtual work), with the share the tyres'
        // in-plane forces carry along the path (jacking) at the last step's force per newton of load.
        let loads: [f32; 4] =
            std::array::from_fn(|i| probes[i].normal_load(probes[i].element_force, self.wheels[i].traction));
        let mut frames = [(Vec3::ZERO, Vec3::ZERO); 4];
        for (i, probe) in probes.iter().enumerate() {
            self.wheels[i].load = loads[i];
            if !probe.on_ground {
                self.tyres[i].reset();
                self.wheels[i].loaded_radius = self.corners[i].radius;
                self.wheels[i].surface = None;
                self.wheels[i].long_slip = 0.0;
                self.wheels[i].lat_slip = 0.0;
                self.wheels[i].moment_up = 0.0;
                self.wheels[i].left = 0.0;
                self.wheels[i].forward = 0.0;
                self.wheels[i].v_forward = 0.0;
                self.wheels[i].traction = Vec3::ZERO;
                continue;
            }
            let hit = probe.hit.expect("on the ground has a hit");
            self.wheels[i].surface = Some(hit.surface_tags[0]);
            // Surface friction: blend the two tags' reads (the first whole at blend 0).
            let s0 = world.surface(hit.surface_tags[0]);
            let s1 = world.surface(hit.surface_tags[1]);
            let b = hit.surface_blend.clamp(0.0, 1.0);
            // One grip, the static level, as the surface scales the tyre (the brush's μ_S and μ_C both): its sliding
            // friction is already fitted to published locked-wheel data (locked over peak 0.65-0.8 on dry asphalt), so
            // the material's own kinetic over static (NGP's table 0.8) on top counts the slide's loss twice (locked
            // braking 25 % low, the brush's fall past the peak too deep). `notes/physical-car.md` "Braking decomposed".
            let surf_static = s0.friction_static + (s1.friction_static - s0.friction_static) * b;
            let wetness = (s0.wetness + (s1.wetness - s0.wetness) * b).clamp(0.0, 1.0);
            // Contact-point velocity: body motion plus the wheel's own along its path.
            let n = probe.normal;
            let contact = probe.centre_world - n * self.wheels[i].loaded_radius;
            let arm = contact - self.pos_cg;
            let v_contact = self.vel_cg + omega_world.cross(arm) + probe.j_contact * probe.rate;
            let spin_world = r * probe.pose.spin_axis;
            let (fwd_w, left_w) = self.ground_frame(i, spin_world, n);
            frames[i] = (fwd_w, left_w);
            let v_fwd = v_contact.dot(fwd_w);
            let v_left = v_contact.dot(left_w);
            let camber_sin = tyre_camber_sin(spin_world, n, self.corners[i].side);
            let contact_force = self.tyres[i].contact(&TyreInput {
                dt,
                load: loads[i],
                v_forward: v_fwd,
                v_left,
                spin: self.wheels[i].spin,
                radius: self.corners[i].radius,
                width: self.corners[i].width,
                camber_sin,
                surface: Surface {
                    class: [s0.class, s1.class],
                    blend: b,
                    friction_static: surf_static,
                    friction_kinetic: surf_static,
                    wetness,
                    soil_depth: hit.soil_depth,
                },
            });
            contacts[i] = contact_force;
            self.wheels[i].long_slip = contact_force.long_slip;
            self.wheels[i].lat_slip = contact_force.lat_slip;
            self.wheels[i].moment_up = contact_force.moment_up;
            self.wheels[i].left = contact_force.left;
            self.wheels[i].forward = contact_force.forward;
            self.wheels[i].v_forward = v_fwd;
            self.wheels[i].sound = WheelSound {
                tags: hit.surface_tags,
                blend: b,
                slide: contact_force.slide,
                ground_speed: v_fwd.hypot(v_left),
                spin_slip: (self.wheels[i].spin - v_fwd / self.corners[i].radius).abs(),
                slip_speed: (self.wheels[i].spin * self.corners[i].radius - v_fwd).abs(),
                lateral_speed: v_left.abs(),
                ..self.wheels[i].sound
            };
            let tangential = fwd_w * contact_force.forward + left_w * contact_force.left;
            self.wheels[i].traction = if loads[i] > 1.0 { tangential / loads[i] } else { Vec3::ZERO };
        }

        // Body forces and torques about the centre of gravity: each contact's force at its contact point (the
        // massless wheel passes it whole to the body through its links).
        let mut force = -Vec3::Z * (self.mass * defaults::GRAVITY);
        let mut torque = Vec3::ZERO;
        for i in 0..4 {
            if !probes[i].on_ground {
                continue;
            }
            let n = probes[i].normal;
            let (fwd_w, left_w) = frames[i];
            let f = fwd_w * contacts[i].forward + left_w * contacts[i].left + n * loads[i];
            let contact = probes[i].centre_world - n * self.wheels[i].loaded_radius;
            force += f;
            torque += (contact - self.pos_cg).cross(f);
            // The aligning moment about the ground normal (through the contact).
            torque += n * contacts[i].moment_up;
        }
        // Aero.
        let v_forward = self.vel_cg.dot(fwd_world);
        let init = |i: usize| self.corners[i].kin.at(0.0, 0.0).centre;
        let axle_points = [(init(0) + init(1)) * 0.5 - self.cg_iso, (init(2) + init(3)) * 0.5 - self.cg_iso];
        let (aero_force, aero_torque) = crate::aero::forces(&self.aero, v_forward, &r, self.pos_cg, axle_points);
        force += aero_force;
        torque += aero_torque;

        // Semi-implicit Euler: velocities, then positions and orientation.
        self.vel_cg += force * (dt / self.mass);
        let torque_body = r.transpose() * torque;
        let inertia_omega = Vec3::new(
            self.inertia[0] * self.ang_vel.x,
            self.inertia[1] * self.ang_vel.y,
            self.inertia[2] * self.ang_vel.z,
        );
        let gyro = self.ang_vel.cross(inertia_omega);
        let alpha = Vec3::new(
            (torque_body.x - gyro.x) / self.inertia[0],
            (torque_body.y - gyro.y) / self.inertia[1],
            (torque_body.z - gyro.z) / self.inertia[2],
        );
        self.ang_vel += alpha * dt;
        self.pos_cg += self.vel_cg * dt;
        let omega_world_new = r * self.ang_vel;
        let angle = omega_world_new.length() * dt;
        if angle > 1e-12 {
            let dq = Quat::from_axis_angle(omega_world_new / omega_world_new.length(), angle);
            self.quat = (dq * self.quat).normalize();
        }

        // Driveline and wheel spins (the tyres' forward forces above are this step's).
        let mut inertias = [0.0f32; 4];
        let mut radii = [0.0f32; 4];
        let mut brake_max = [0.0f32; 4];
        let mut forward_forces = [0.0f32; 4];
        let mut rolling_moments = [0.0f32; 4];
        let driven_count = match self.driveline.layout {
            Layout::Fwd | Layout::Rwd => 2.0,
            Layout::Awd => 4.0,
        };
        for i in 0..4 {
            inertias[i] = self.corners[i].wheel_inertia;
            radii[i] = self.corners[i].radius;
            brake_max[i] = self.corners[i].brake_max_torque;
            forward_forces[i] = contacts[i].forward;
            rolling_moments[i] = contacts[i].rolling_moment;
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
            &rolling_moments,
            &radii,
            &brake_max,
            self.handbrake_rear,
            v_forward,
        );
        for (wheel, &spin) in self.wheels.iter_mut().zip(&next_spins) {
            wheel.spin = spin;
            wheel.roll = (wheel.roll + spin * dt).rem_euclid(20.0 * std::f32::consts::PI);
        }
    }

    fn place(&mut self, pose: CarPose) {
        // Contract pose to the internal ISO frame: R_sim = R_pose · M (see the module docs).
        let r_pose = Mat3::from_quat(Quat::from_array(pose.orientation).normalize());
        let r_sim = r_pose * Self::iso_matrix();
        self.quat = Quat::from_mat3(&r_sim);
        let r = self.rotation();
        self.pos_cg = Vec3::from_array(pose.position) + r * self.cg_iso;
        self.vel_cg = Vec3::from_array(pose.velocity);
        self.ang_vel = Vec3::ZERO;
        self.rack = 0.0;
        self.drive_state.place(self.driveline.idle_rad_s);
        for i in 0..4 {
            self.wheels[i] = WheelState { travel: 0.0, loaded_radius: self.corners[i].radius, ..Default::default() };
            self.tyres[i].reset();
            self.prev_travel[i] = 0.0;
        }
    }

    fn pose(&self) -> CarPose {
        let r = self.rotation();
        let origin = self.pos_cg - r * self.cg_iso;
        let omega_world = r * self.ang_vel;
        // Velocity of the body origin: the centre-of-gravity velocity less the rotation's share.
        let velocity = self.vel_cg + omega_world.cross(-(r * self.cg_iso));
        let r_pose = r * Self::iso_matrix().transpose();
        CarPose {
            position: origin.to_array(),
            orientation: Quat::from_mat3(&r_pose).to_array(),
            velocity: velocity.to_array(),
        }
    }

    fn wheels(&self) -> [WheelRead; 4] {
        std::array::from_fn(|i| {
            let w = &self.wheels[i];
            WheelRead {
                pose: self.wheel_pose(i),
                spin: w.spin,
                rim_speed: w.spin * self.corners[i].radius,
                load: w.load,
                longitudinal_slip: w.long_slip,
                lateral_slip: w.lat_slip,
                surface: w.surface,
                on_ground: w.on_ground,
                lateral_force: w.left,
                longitudinal_force: w.forward,
                aligning_moment: w.moment_up,
                contact_forward_speed: w.v_forward,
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
        let behind_ratio =
            if self.rack_full > 0.0 && self.rack_per_turn > 0.0 { self.steer_gain * self.rack_per_turn } else { 0.0 };
        // Column angle grows with the rack; a positive (rightward) rack needs a positive torque to hold
        // against a moment that steers left. The moment about body up is positive leftward (counter-
        // clockwise from above), so the column torque that balances it is negative of it, scaled.
        SteerRead { rack: self.rack, steering_torque: -moment * behind_ratio }
    }

    fn body(&self) -> BodyRead {
        BodyRead {
            mass: self.mass,
            inertia: self.inertia,
            cg: crate::support::iso_to_body(self.cg_iso).to_array(),
            angular_velocity: crate::support::iso_to_body(self.ang_vel).to_array(),
            shape: CollisionBox {
                centre: crate::support::iso_to_body(self.shape_iso.0).to_array(),
                half: [self.shape_iso.1.y, self.shape_iso.1.x, self.shape_iso.1.z],
            },
        }
    }

    fn apply_impulse(&mut self, at: [f32; 3], impulse: [f32; 3]) {
        let j = Vec3::from_array(impulse);
        if !j.is_finite() || !Vec3::from_array(at).is_finite() {
            return;
        }
        self.vel_cg += j / self.mass;
        let moment_body = self.rotation().transpose() * (Vec3::from_array(at) - self.pos_cg).cross(j);
        self.ang_vel += moment_body / Vec3::from_array(self.inertia);
    }
}

/// The body's collision box from the wheels at init (ISO frame, the spec origin): fore and aft past the tyres by
/// [`defaults::BODY_OVERHANG`], across to the tyres' outer edges, from [`defaults::BODY_CLEARANCE`] to
/// [`defaults::BODY_HEIGHT`] over their contact level. Returns its centre and half extents.
fn collision_box(corners: &[Corner; 4]) -> (Vec3, Vec3) {
    let fold = |f: &dyn Fn(&Corner) -> f32, max: bool| {
        corners.iter().map(f).fold(if max { f32::MIN } else { f32::MAX }, if max { f32::max } else { f32::min })
    };
    let at = |c: &Corner| c.kin.at(0.0, 0.0).centre;
    let front = fold(&|c| at(c).x + c.radius, true) + defaults::BODY_OVERHANG;
    let rear = fold(&|c| at(c).x - c.radius, false) - defaults::BODY_OVERHANG;
    let side = fold(&|c| at(c).y.abs() + c.width * 0.5, true);
    let ground = fold(&|c| at(c).z - c.radius, false);
    let (floor, roof) = (ground + defaults::BODY_CLEARANCE, ground + defaults::BODY_HEIGHT);
    (
        Vec3::new((front + rear) * 0.5, 0.0, (floor + roof) * 0.5),
        Vec3::new((front - rear) * 0.5, side, (roof - floor) * 0.5),
    )
}

/// The tyre's rolling and left directions on the ground plane `n` for a wheel whose spin axis (out of the car) is
/// `spin` on side `side` (+1 left, -1 right), any frame: the left is the axle pointing left, the rolling direction
/// `left x n`, both in the plane.
fn ground_frame(spin: Vec3, n: Vec3, side: f32) -> (Vec3, Vec3) {
    let axle_left = spin * side;
    let fwd = axle_left.cross(n).normalize_or_zero();
    (fwd, n.cross(fwd))
}

/// The wheel's inclination to the ground in the tyre's sign, positive with the top leaning to the wheel's left (the
/// axle's left end falling below the ground plane), for the spin axis `spin` (out of the car) on side `side`: a wheel
/// leaning out leans left on the left side and right on the right, so symmetric camber's thrusts cancel across an axle.
fn tyre_camber_sin(spin: Vec3, n: Vec3, side: f32) -> f32 {
    -spin.dot(n) * side
}

#[cfg(test)]
mod tests {
    use super::{ground_frame, tyre_camber_sin};
    use glam::Vec3;
    use rerbr_tyre_model::wheel::{default_compound, Brush, Input, Surface, Tyre};

    /// The settled force on the car (world, ISO: x forward, y left, z up) of a wheel on side `side` rolling straight
    /// ahead at 20 m/s on flat tarmac with camber `camber` rad (negative: the top leaning in).
    fn rolling_force(side: f32, camber: f32) -> Vec3 {
        // The spin axis points out of the car; negative camber lifts its outer end.
        let spin = Vec3::new(0.0, side * camber.cos(), -camber.sin());
        let n = Vec3::Z;
        let (fwd, left) = ground_frame(spin, n, side);
        let mut tyre = Brush::new(default_compound());
        let input = Input {
            dt: 0.007,
            load: 4000.0,
            v_forward: 20.0,
            v_left: 0.0,
            spin: 20.0 / 0.315,
            radius: 0.315,
            width: 0.2,
            camber_sin: tyre_camber_sin(spin, n, side),
            surface: Surface {
                class: [2, 2],
                blend: 0.0,
                friction_static: 1.15,
                friction_kinetic: 0.95,
                wetness: 0.0,
                soil_depth: 0.0,
            },
        };
        let f = (0..300).map(|_| tyre.contact(&input)).last().unwrap();
        fwd * f.forward + left * f.left
    }

    #[test]
    fn symmetric_camber_thrusts_cancel_and_negative_camber_pushes_each_wheel_in() {
        let camber = -2.0f32.to_radians();
        let (l, r) = (rolling_force(1.0, camber), rolling_force(-1.0, camber));
        // Each wheel's thrust points to the car's centre line: the left wheel's rightward, the right wheel's leftward,
        // of a size worth having (C_gamma sin at 4 kN is about 0.05 x 85 kN/rad x 0.035, some 150 N).
        assert!(l.y < -50.0 && r.y > 50.0, "left {l} right {r}");
        // Straight ahead, the axle's net side force is nil.
        assert!((l.y + r.y).abs() < 1e-3 * l.y.abs(), "net {} of {l} {r}", l.y + r.y);
        // No camber, no thrust.
        assert!(rolling_force(1.0, 0.0).y.abs() < 1.0);
    }
}
