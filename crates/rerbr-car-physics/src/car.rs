//! The physical car: a rigid body (the core's sprung mass, inertia and centre of gravity) on four corners, each a
//! hub of the corner's unsprung mass with one degree of freedom, its travel along the suspension, stepped
//! semi-implicitly at the game's fixed step — forces and torques at the current state, velocities, then
//! positions (semi-implicit Euler: stable for the body at 7 ms; the hubs, stiff against their tyres, take
//! [`HUB_SUBSTEPS`] substeps of it inside the step; the tyre's own dynamics are exact-exponential inside the brush). Frames: inside, the car body is the spec's
//! ISO frame (x forward, y left, z up) and the world is the contract's world (z up); at the contract's
//! boundary the body components map to the pose's frame (x left, y back, z up) by [`crate::support::iso_to_body`]
//! per vector. Gravity is world -z.

use crate::aero::Aero;
use crate::damage::Effects;
use crate::defaults;
use crate::driveline::{DriveState, Driveline};
use crate::kinematics::{Kinematics, Source, StrutDamage};
use crate::obstacle;
use crate::suspension::{self, mix, Corner, Probe};
use crate::turn;
use glam::{DMat3, DQuat, DVec3, Mat3, Vec3};
use rbr_car_spec::Layout;
use rerbr_car_contract::{
    BodyRead, CarControl, CarPhysics, CarPose, CollisionBox, DriveRead, GroundHit, SteerRead, WheelDisc, WheelObstacle,
    WheelPose, WheelRead, WorldQuery,
};
use rerbr_tyre_model::wheel::{Force as TyreForce, Input as TyreInput, Surface, Tyre};

/// The substeps of the hubs' travel inside one step (1.75 ms at 7 ms: the hub against its tyre rings near 12-14 Hz, so
/// the semi-implicit update runs at a tenth of its period).
const HUB_SUBSTEPS: usize = 4;

/// The ground under a hub, one plane for the step.
#[derive(Clone, Copy)]
struct Plane {
    point: Vec3,
    normal: Vec3,
}

/// A hub's step: the tyre's vertical force and the element's force averaged over the substeps, N.
#[derive(Clone, Copy, Default)]
struct HubStep {
    tyre: f32,
    /// Hub velocity along the linkage at the first substep, in body axes.
    opening: Vec3,
    /// The element's force without the anti-roll bar's: the force the strut puts through its top mount.
    strut: f32,
    /// The most the tyre's wall was squeezed against its rim over the substeps ([`Tyre::pinch`]).
    pinch: f32,
    /// The mean force the rim's crushed layer carried over the substeps, N (0 for a whole tyre).
    rim: f32,
    /// What the obstacles beside the ground did to the wheel, averaged over the substeps.
    struck: Struck,
}

/// The obstacles' force on a wheel (world, N), its moment about the sprung centre and about the wheel's, N m.
#[derive(Clone, Copy, Default)]
struct Struck {
    force: Vec3,
    moment: Vec3,
    on_hub: Vec3,
}

/// The loads a wheel carries that the game's damage rules read ([`Car::wheel_loads`]; all N or N m, the strut's alone for
/// a wheel in the air).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelLoads {
    /// The strut's force through its top mount (spring, bump rubber, damper and droop strap; not the anti-roll bar's),
    /// positive resisting compression, averaged over the step's substeps.
    pub strut: f32,
    /// The torque of the tyre's contact on the hub about the wheel's longitudinal axis: the contact's force (the tyre's
    /// in-plane forces and its vertical force) about the hub centre, with the aligning moment, along the axis taken
    /// to the car's left for a left wheel and to the right for a right one, so positive is the tyre pushing the wheel
    /// in below its centre.
    pub hub_torque: f32,
    /// The tyre's force on the hub along the wheel's axle, positive pushing the hub in.
    pub axle_pull: f32,
}

/// A wheel's per-step cached read.
#[derive(Clone, Copy, Debug, Default)]
struct WheelState {
    /// The loads the damage rules read, from the last step.
    loads: WheelLoads,
    /// How far the tyre's wall was squeezed against its rim, as a share of the energy that cuts it (the last step's most).
    pinch: f32,
    /// The rim's grind on the ground from the last step ([`Car::rim_reads`]).
    rim: RimRead,
    /// The fastest the wheel closed on the ground since its tyre was last clear of the rim's crushed layer, m/s.
    closing: f32,
    /// The deepest the rim's layer was squeezed since the wheel was last clear of it, over how deep it goes and still
    /// springs back ([`rim_bend`]).
    squeezed: f32,
    /// How far the wheel stands from its place on the arms while they give to an obstacle ([`crate::obstacle`]), ISO car
    /// frame, m; the furthest since it last stood there, and how much further that is than a step ago.
    give: Vec3,
    given: f32,
    bent: f32,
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
    /// Column torque per newton of normal load at the patch, including the linkage.
    steer_load_gain: f32,
    /// Column contributions in FFB units (2π times N·m at the rim), positive right:
    /// aligning moment, lateral force, longitudinal force, normal load and the obstacles' push.
    steer_parts: [f32; 5],
    /// The ground ray's hit this step, world (research read, [`Car::ground_reads`]): the point and the normal.
    ground: [f32; 6],
    /// The tyre's lateral force (positive leftward) and the contact's forward speed, for the reads.
    left: f32,
    /// The tyre's longitudinal force (positive forward, driving) on the car.
    forward: f32,
    v_forward: f32,
    /// The tyre's loaded radius from its last step, m (the unloaded radius at placement).
    loaded_radius: f32,
    /// The wheel's axle at its last step, car frame (none at placement): how fast the knuckle turns.
    axle: Option<Vec3>,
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

/// A wheel's rim on the ground after a step (presentation's sparks): the load the rim's edge carries through the
/// flat tyre's crushed layer and the contact point's place and velocity, world. All 0 for a whole tyre or a wheel in the
/// air.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RimRead {
    /// The rim's load, N (at most the wheel's normal load).
    pub load: f32,
    pub point: [f32; 3],
    /// The contact point's velocity over the ground, m/s.
    pub velocity: [f32; 3],
}

/// One strut after a step (telemetry): forces along the element, N, positive resisting compression.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StrutRead {
    /// The strut's length, m (the foot to the body's mount: shorter compressed).
    pub length: f32,
    /// The spring with the bump rubber, the damper (with the rubber's damping), the anti-roll bar's share and the
    /// element's whole force (those and the droop strap's).
    pub spring: f32,
    pub damper: f32,
    pub rollbar: f32,
    pub total: f32,
    /// The helper spring is in series with the main one.
    pub helper_active: bool,
}

/// Our physical car, built from a spec's core.
pub struct Car {
    spec_name: String,
    /// The axles that run on another linkage than the spec states, a sentence each ([`Car::unlike_stated`]).
    pub(crate) unlike_stated: Vec<String>,
    /// The car's whole mass, kg (its weight; the body itself is `sprung_mass`).
    mass: f32,
    /// Moments of inertia about the centre of gravity, `[roll, pitch, yaw]` (ISO axes).
    inertia: [f32; 3],
    /// The sprung body's centre of gravity, ISO car frame relative the spec origin (the spec's, the whole car's, less
    /// the hubs at their init centres).
    cg_iso: Vec3,
    /// The whole car's centre of gravity (the spec's), what the body reads report.
    cg_total_iso: Vec3,
    corners: [Corner; 4],
    /// The anti-roll bars' rates per axle (front, rear), N per metre of element-travel difference
    /// between the axle's two corners along their struts.
    anti_roll_bars: [f32; 2],
    driveline: Driveline,
    drive_state: DriveState,
    /// The air's temperature at the brakes, °C ([`Car::set_air`]).
    air_c: f32,
    aero: Aero,
    /// Rack travel at full lock, m (the corners' kinematics turn the wheels by it).
    rack_full: f32,
    rack_per_turn: f32,
    /// Total handbrake torque on the rear axle, N·m.
    handbrake_rear: f32,

    // Dynamic state.
    /// The torque the final drive gave each wheel of a live axle in the last step, N m: the axle carries its reaction,
    /// which on any other axle the body does (0 there).
    axle_drive: [f32; 4],
    /// Accumulate the sprung centre in double precision. At 720 Hz a stage coordinate
    /// of 5 km would swallow an entire f32 step below 0.176 m/s along that axis.
    pos_cg: DVec3,
    vel_cg: Vec3,
    /// Orientation quaternion, ISO car frame to world.
    quat: DQuat,
    /// Angular velocity, ISO car-frame components, rad/s.
    ang_vel: Vec3,
    rack: f32,
    /// The collision box, ISO car frame relative the spec origin: centre and half extents.
    shape_iso: (Vec3, Vec3),
    /// The vertices of the convex hull the body collides as, in the contract's body frame, with its bounding box, once
    /// [`Car::set_body_hull`] gave one. The aero keeps the box's length and height (`shape_iso`): the hull is the
    /// collision shape only.
    hull: Option<(Vec<[f32; 3]>, CollisionBox)>,
    wheels: [WheelState; 4],
    /// What stands against the wheels beside the ground, by wheel, for the next step ([`Car::set_wheel_obstacles`]).
    obstacles: Vec<(usize, WheelObstacle)>,
    tyres: [Box<dyn Tyre>; 4],
    /// The hubs' tyre damping, N s/m (`defaults::TYRE_DAMPING_RATIO` of critical at the tyre's secant rate).
    tyre_damping: [f32; 4],
    /// The sprung mass, kg: the spec's total less the four hubs.
    sprung_mass: f32,
    /// The body's acceleration and angular acceleration (world) of its last step: the hubs' inertial forces.
    acc: Vec3,
    alpha_world: Vec3,
    /// The body's velocities at the end of the last step (the accelerations are the change since, impulses between
    /// steps included).
    vel_last: Vec3,
    ang_last: Vec3,
    /// A hub with no state yet (after a placement) takes the geometric travel under the ground at its first step.
    hub_fresh: bool,
    /// What damaged parts do to the car now ([`Car::set_damage_effects`]).
    effects: Effects,
    /// Each strut's damage as its table has it, and the table as built where damage has changed it.
    strut_fx: [StrutDamage; 4],
    kin_clean: [Option<Kinematics>; 4],
}

impl Car {
    /// What the sound hears of each wheel after the last step ([`WheelSound`]).
    pub fn wheel_sounds(&self) -> [WheelSound; 4] {
        std::array::from_fn(|i| self.wheels[i].sound)
    }

    /// The column torque's parts per front wheel (research tooling), in [`CarPhysics::steering`]'s units: the tyre's
    /// aligning moment, its lateral force's lever, its longitudinal force's lever, the load's lever and the push of what
    /// stands against the wheel. They add up to the steering torque.
    pub fn steer_parts(&self) -> [[f32; 5]; 2] {
        std::array::from_fn(|i| self.wheels[i].steer_parts)
    }

    /// The front wheels' column torque per newton of extra normal force at the patch,
    /// for the road texture. Zero for a wheel off the ground.
    pub fn steer_load_gains(&self) -> [f32; 2] {
        std::array::from_fn(|i| self.wheels[i].steer_load_gain)
    }

    /// Each wheel's ground ray hit of the last step, world: point and normal (research tooling), 0 with no hit.
    pub fn ground_reads(&self) -> [[f32; 6]; 4] {
        std::array::from_fn(|i| self.wheels[i].ground)
    }

    /// The car's whole mass, kg (the weight's): the body's own, `body().mass`, is the sprung part.
    pub fn total_mass(&self) -> f32 {
        self.mass
    }

    /// The sprung body's centre of gravity in the contract's body frame: what the body turns about (`body().cg` is the
    /// whole car's).
    pub fn sprung_cg(&self) -> [f32; 3] {
        crate::support::iso_to_body(self.cg_iso).to_array()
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

    /// Gearbox input speed, rad/s, from the connected wheels and the differential split.
    pub fn gearbox_input_speed(&self) -> f32 {
        let spins = std::array::from_fn(|i| self.wheels[i].spin);
        self.driveline.shaft_speed(&spins) * self.driveline.ratio(self.drive_state.gear)
    }

    /// Gearbox input speed in `gear`, rad/s, with the wheels rolling free at `speed` m/s.
    pub fn gearbox_input_at(&self, gear: i32, speed: f32) -> f32 {
        let spins = std::array::from_fn(|i| speed / self.rolling_radius(i));
        self.driveline.shaft_speed(&spins) * self.driveline.ratio(gear)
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

    /// A corner's built parameters (for tests and reports).
    pub fn corner(&self, corner: usize) -> &crate::suspension::Corner {
        &self.corners[corner]
    }

    /// What of the spec's suspension the car does not run as stated, a sentence per axle: a kind with no model, or points
    /// that do not make the linkage. Empty for a car that runs as its spec says.
    pub fn unlike_stated(&self) -> &[String] {
        &self.unlike_stated
    }

    /// A corner's kinematics (for tests and reports).
    pub fn kinematics(&self, corner: usize) -> &crate::kinematics::Kinematics {
        &self.corners[corner].kin
    }

    /// Corner `corner`'s pose at its present element travel and the present rack (the second argument of its
    /// kinematics as the step reads it): where the wheel's centre, spin axis and `J` are now (for reports; at rest, the
    /// ride the springs hold).
    pub fn corner_pose(&self, corner: usize) -> crate::kinematics::Pose {
        let arg = self.kin_arg(corner, self.rack, |j| self.wheels[j].travel);
        self.corners[corner].kin.at(self.wheels[corner].travel, arg)
    }

    /// Corner `corner`'s travel now, m from the init pose (positive compression; for reports): the first argument of its
    /// kinematics. The element's own is the same but on a live axle leaning in the body.
    pub fn corner_travel(&self, corner: usize) -> f32 {
        self.wheels[corner].travel
    }

    /// The travel and rate of corner `i`'s element, at its seat on the axle.
    fn element_travel(&self, i: usize) -> (f32, f32) {
        let (base, own, other) = (self.corners[i].spring_base, &self.wheels[i], &self.wheels[i ^ 1]);
        (mix(base, own.travel, other.travel), mix(base, own.rate, other.rate))
    }

    /// The anti-roll bar's built rate on `axle` (0 front, 1 rear), N per metre of element-travel difference between its
    /// two corners; for a twist-beam axle the beam's stiffness as a bar is in it (for reports).
    pub fn anti_roll_bar(&self, axle: usize) -> f32 {
        self.anti_roll_bars[axle]
    }

    /// The driveline's layout: which wheels the engine drives (for reports).
    pub fn layout(&self) -> Layout {
        self.driveline.layout
    }

    /// The tyre of corner `corner`'s vertical rate at normal load `load`, N/m: the slope of its vertical force over
    /// the deflection it takes at that load (a central difference over 1 mm of deflection, one-sided at an unloaded tyre; for
    /// reports).
    pub fn tyre_vertical_stiffness(&self, corner: usize, load: f32) -> f32 {
        const H: f32 = 0.5e-3;
        let (tyre, radius) = (&self.tyres[corner], self.corners[corner].radius);
        let deflection = radius - tyre.loaded_radius(load.max(0.0), radius);
        let below = (deflection - H).max(0.0);
        (tyre.vertical_force(deflection + H, radius) - tyre.vertical_force(below, radius)) / (deflection + H - below)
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

    /// The engine's heat: the coolant's and the oil's temperature, the coolant and oil left, what ended the engine
    /// ([`driveline::heat`]).
    pub fn engine_heat(&self) -> &crate::driveline::heat::EngineHeat {
        self.drive_state.heat()
    }

    /// The stage's air temperature, °C, at the brakes and the engine's cooling (the tyres have their own, given at their
    /// build: `rerbr_tyre_model::tread::Params::on_stage`). The engine's power keeps its curve's air, the aero the
    /// standard atmosphere.
    pub fn set_air(&mut self, air_c: f32) {
        self.air_c = air_c;
        self.drive_state.set_air(air_c + 273.15);
    }

    /// The cooling parts' damage from now on ([`crate::driveline::heat::Cooling`]).
    pub fn set_cooling(&mut self, cooling: crate::driveline::heat::Cooling) {
        self.drive_state.set_cooling(cooling);
    }

    /// The damage rules killed the engine: it stops and does not run or crank again until a restart.
    pub fn kill_engine(&mut self) {
        self.drive_state.kill_engine();
    }

    /// The engine's heat back to the warm start with the cooling whole (a restart; `place` leaves it, as a rescue does).
    pub fn restart_engine_heat(&mut self) {
        self.drive_state.restart_heat();
    }

    /// The brake discs' temperatures, °C, `[left front, right front, left rear, right rear]` (telemetry).
    pub fn disc_temperatures(&self) -> [f32; 4] {
        std::array::from_fn(|i| self.corners[i].disc.temp)
    }

    /// The body's acceleration of its last step, m/s² (the change of the centre's velocity over the step, impulses
    /// between steps included: gravity not added) and angular acceleration, rad/s², both in the world's axes (telemetry).
    pub fn body_acceleration(&self) -> ([f32; 3], [f32; 3]) {
        (self.acc.to_array(), self.alpha_world.to_array())
    }

    /// Each strut's forces and length now, `[left front, right front, left rear, right rear]` (telemetry; the travel
    /// and rate of the last step, the anti-roll bars' force at the axle's two travels).
    pub fn struts(&self) -> [StrutRead; 4] {
        std::array::from_fn(|i| {
            let c = &self.corners[i];
            let axle = i / 2;
            let bar = match self.anti_roll_bars[axle] {
                rate if rate > 0.0 => {
                    let (l, r) = suspension::anti_roll_bar_forces(
                        rate,
                        self.wheels[2 * axle].travel,
                        self.wheels[2 * axle + 1].travel,
                    );
                    if i % 2 == 0 {
                        l
                    } else {
                        r
                    }
                }
                _ => 0.0,
            };
            let (travel, rate) = self.element_travel(i);
            let spring = c.static_force(travel);
            let damper = c.damping_force(travel, rate);
            StrutRead {
                length: c.strut_length_rest - travel,
                spring,
                damper,
                rollbar: bar,
                total: spring + damper + c.strap_force(travel, rate) + bar,
                helper_active: c.helper_engaged(travel),
            }
        })
    }

    /// The loads each wheel carried in the last step that the game's damage rules read ([`WheelLoads`]).
    pub fn wheel_loads(&self) -> [WheelLoads; 4] {
        std::array::from_fn(|i| self.wheels[i].loads)
    }

    /// The radius wheel `i` rolls on, m ([`Tyre::rolling_radius`]).
    pub fn rolling_radius(&self, i: usize) -> f32 {
        self.tyres[i].rolling_radius(self.corners[i].radius)
    }

    /// How far each tyre's wall was squeezed against its rim in the last step, as a share of the energy that cuts it
    /// (the crushed layer's, [`rerbr_tyre_model::flat`]; the most of the step's substeps; 1 cuts).
    pub fn tyre_pinch(&self) -> [f32; 4] {
        std::array::from_fn(|i| self.wheels[i].pinch)
    }

    /// The wheels as the world looks for what stands against them ([`Car::set_wheel_obstacles`]).
    pub fn wheel_discs(&self) -> [WheelDisc; 4] {
        let r = self.rotation();
        let omega = r * self.ang_vel;
        std::array::from_fn(|i| {
            let (c, w) = (&self.corners[i], &self.wheels[i]);
            let pose = c.kin.at(w.travel, self.kin_arg(i, self.rack, |j| self.wheels[j].travel));
            let arm = r * (pose.centre + w.give - self.cg_iso);
            let [x, y, z, a, b, n] = w.ground;
            WheelDisc {
                centre: (self.pos_cg + arm.as_dvec3()).as_vec3().to_array(),
                axle: (r * pose.spin_axis).to_array(),
                velocity: (self.vel_cg + omega.cross(arm) + r * pose.j * w.rate).to_array(),
                radius: c.radius,
                half_width: 0.5 * c.width,
                ground: (w.ground != [0.0; 6]).then_some(([x, y, z], [a, b, n])),
            }
        })
    }

    /// What stands against each wheel beside the ground under it, for the next step alone.
    pub fn set_wheel_obstacles(&mut self, obstacles: impl IntoIterator<Item = (usize, WheelObstacle)>) {
        self.obstacles.clear();
        self.obstacles.extend(obstacles);
    }

    /// The ground under wheel `wheel` as its next step will find it, for the world to look at what else it touches there
    /// ([`WheelObstacle::Ground`]).
    pub fn ground_under(&self, wheel: usize, world: &dyn WorldQuery) -> Option<GroundHit> {
        let c = &self.corners[wheel];
        let arg = self.kin_arg(wheel, self.rack, |j| self.wheels[j].travel);
        suspension::cast(c, &self.rotation(), self.pos_cg, self.cg_iso, arg, world, c.radius)
    }

    /// How much further each wheel's arms gave to an obstacle in the last step, m.
    pub fn arm_bend(&self) -> [f32; 4] {
        std::array::from_fn(|i| self.wheels[i].bent)
    }

    /// Each wheel's rim on the ground in the last step ([`RimRead`]).
    pub fn rim_reads(&self) -> [RimRead; 4] {
        std::array::from_fn(|i| self.wheels[i].rim)
    }

    /// Cut tyre `wheel` by a pinch of `ratio` times the cutting limit: it leaks from here on ([`Tyre::puncture`]).
    pub fn puncture_tyre(&mut self, wheel: usize, ratio: f32) {
        self.tyres[wheel].puncture(ratio);
    }

    /// Whether each tyre is leaking ([`Tyre::leaking`]).
    pub fn tyre_leaking(&self) -> [bool; 4] {
        std::array::from_fn(|i| self.tyres[i].leaking())
    }

    /// The share of each tyre's pressure lost, 0 whole to 1 flat ([`Tyre::deflation`]).
    pub fn tyre_deflation(&self) -> [f32; 4] {
        std::array::from_fn(|i| self.tyres[i].deflation())
    }

    /// The tyres' deflation as a stage starts it (a carried puncture), each leaking on while above 0
    /// ([`Tyre::set_deflation`]).
    pub fn set_tyre_deflation(&mut self, deflation: [f32; 4]) {
        for (tyre, d) in self.tyres.iter_mut().zip(deflation) {
            tyre.set_deflation(d);
        }
    }

    /// The tyres' running pressures, Pa, `[left front, right front, left rear, right rear]` (telemetry; the pressure each
    /// was built at, cold: none rises with the heat; 0 for a tyre built without one).
    pub fn tyre_pressures(&self) -> [f32; 4] {
        std::array::from_fn(|i| self.tyres[i].pressure().map_or(0.0, |p| p as f32))
    }

    /// The tyres' tread temperatures and grip factors, `[left front, right front, left rear, right rear]` (telemetry;
    /// `None` for a tyre without temperature).
    pub fn tread_reports(&self) -> [Option<rerbr_tyre_model::tread::Report>; 4] {
        std::array::from_fn(|i| self.tyres[i].tread_report())
    }

    /// The brake discs back to the start's heat (a restart; `place` leaves them as they are, so the validation's repeated
    /// stops heat them).
    pub fn restart_discs(&mut self) {
        for corner in &mut self.corners {
            corner.disc.restart();
        }
    }

    /// New tyres on the car: each tyre's temperatures at a stage start and no wear ([`Tyre::renew`]).
    pub fn renew_tyres(&mut self) {
        for tyre in &mut self.tyres {
            tyre.renew();
        }
    }

    /// The damaged parts' effects on the car's physics, from here on ([`Effects`]): struts rebuilt with the top mounts moved and
    /// the rods shortened, the drive's, the brakes' and the starter's changes, the hubs' wobble. Setting what is set is
    /// nothing; setting [`Effects::NONE`] gives the car back as built. A suspension that cannot be built with its parts
    /// moved (no points to move: a live axle, a straight table; or a linkage that no longer closes) keeps its table, and
    /// the error names it; everything else is applied.
    pub fn set_damage_effects(&mut self, fx: Effects) -> Result<(), String> {
        if fx == self.effects {
            return Ok(());
        }
        let mut failed = Vec::new();
        for i in 0..4 {
            let want = fx.strut(i, self.corners[i].side);
            if want == self.strut_fx[i] {
                continue;
            }
            if want == StrutDamage::default() {
                if let Some(clean) = self.kin_clean[i].take() {
                    self.corners[i].kin = clean;
                }
            } else {
                let clean = self.kin_clean[i].as_ref().unwrap_or(&self.corners[i].kin);
                match clean.damaged(&want) {
                    Ok(table) => {
                        let clean = self.kin_clean[i].take().unwrap_or_else(|| self.corners[i].kin.clone());
                        (self.kin_clean[i], self.corners[i].kin) = (Some(clean), table);
                    }
                    Err(e) => {
                        failed.push(format!("corner {i}: {e}"));
                        continue;
                    }
                }
            }
            self.strut_fx[i] = want;
        }
        self.driveline.fx = fx.drive();
        self.effects = fx;
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("; "))
        }
    }

    /// The damaged parts' effects now.
    pub fn damage_effects(&self) -> &Effects {
        &self.effects
    }

    /// The top forward gear (for test drivers).
    pub fn top_gear(&self) -> i32 {
        self.driveline.top_gear()
    }

    /// Assemble from built parts (see `build`); the car starts at rest above the z=0 plane in neutral.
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
        let peak_power = driveline.peak_power();
        let mut car = Car {
            spec_name,
            unlike_stated: Vec::new(),
            mass,
            inertia,
            cg_iso,
            cg_total_iso: cg_iso,
            corners,
            anti_roll_bars,
            driveline,
            drive_state: DriveState::new(engine_model, peak_power),
            air_c: crate::brakes::AMBIENT_C,
            aero,
            rack_full,
            rack_per_turn,
            handbrake_rear,
            pos_cg: DVec3::ZERO,
            vel_cg: Vec3::ZERO,
            quat: DQuat::IDENTITY,
            ang_vel: Vec3::ZERO,
            rack: 0.0,
            shape_iso: (Vec3::ZERO, Vec3::ZERO),
            hull: None,
            wheels: [WheelState::default(); 4],
            obstacles: Vec::new(),
            tyres,
            tyre_damping: [0.0; 4],
            sprung_mass: mass,
            acc: Vec3::ZERO,
            alpha_world: Vec3::ZERO,
            vel_last: Vec3::ZERO,
            ang_last: Vec3::ZERO,
            hub_fresh: true,
            axle_drive: [0.0; 4],
            effects: Effects::NONE,
            strut_fx: [StrutDamage::default(); 4],
            kin_clean: [None, None, None, None],
        };
        // The sprung body: the spec's centre of gravity and inertia are the whole car's, hubs at the wheel centres of
        // the init pose included, so the body's are what is left of them.
        let unsprung: f32 = car.corners.iter().map(|c| c.unsprung_mass).sum();
        car.sprung_mass = (mass - unsprung).max(0.5 * mass);
        let hubs: [Vec3; 4] = std::array::from_fn(|i| car.corners[i].kin.at(0.0, 0.0).centre);
        let moment: Vec3 = (0..4).map(|i| car.corners[i].unsprung_mass * (hubs[i] - cg_iso)).sum();
        car.cg_iso = cg_iso - moment / car.sprung_mass;
        let mut sprung_inertia = inertia;
        // Removing the hubs leaves the sprung inertia about the whole car's CG. Translate
        // it to the centre the sprung body actually turns about (parallel-axis theorem).
        let mut subtract_offset = |m: f32, d: Vec3| {
            sprung_inertia[0] -= m * (d.y * d.y + d.z * d.z);
            sprung_inertia[1] -= m * (d.x * d.x + d.z * d.z);
            sprung_inertia[2] -= m * (d.x * d.x + d.y * d.y);
        };
        for (corner, hub) in car.corners.iter().zip(hubs) {
            subtract_offset(corner.unsprung_mass, hub - cg_iso);
        }
        subtract_offset(car.sprung_mass, car.cg_iso - cg_iso);
        car.inertia = std::array::from_fn(|k| sprung_inertia[k].max(0.3 * inertia[k]));
        for i in 0..4 {
            let r = car.corners[i].radius;
            let k = car.tyres[i].vertical_force(0.01, r) / 0.01;
            car.tyre_damping[i] =
                2.0 * defaults::TYRE_DAMPING_RATIO * (k.max(0.0) * car.corners[i].unsprung_mass).sqrt();
        }
        // Some callers settle directly on a flat plane without explicit placement. Putting the sprung
        // centre at ground level would preload all four tyres beyond their suspension stops.
        car.pos_cg.z = f64::from(car.cg_iso.z) + f64::from(car.origin_height_at_init());
        car.drive_state.place(car.driveline.idle_rad_s);
        car.shape_iso = collision_box(&car.corners);
        car.aero = car.aero.with_body(2.0 * car.shape_iso.1.x, defaults::BODY_HEIGHT);
        for i in 0..4 {
            car.wheels[i].loaded_radius = car.corners[i].radius;
        }
        car
    }

    /// The body collides as the convex hull of `vertices` (the contract's body frame, m, relative the origin) in place
    /// of the guessed box: [`BodyRead::shape`] becomes its bounding box and [`CarPhysics::body_hull`] returns it.
    /// Fewer than four vertices, or a non-finite one, leave the box.
    pub fn set_body_hull(&mut self, vertices: Vec<[f32; 3]>) {
        if vertices.len() < 4 || vertices.iter().flatten().any(|c| !c.is_finite()) {
            return;
        }
        let fold = |f: fn(f32, f32) -> f32, init: f32| -> [f32; 3] {
            std::array::from_fn(|k| vertices.iter().map(|v| v[k]).fold(init, f))
        };
        let (low, high) = (fold(f32::min, f32::MAX), fold(f32::max, f32::MIN));
        let shape = CollisionBox {
            centre: std::array::from_fn(|k| 0.5 * (low[k] + high[k])),
            half: std::array::from_fn(|k| 0.5 * (high[k] - low[k])),
        };
        self.hull = Some((vertices, shape));
    }

    /// The spec-frame origin's height at the `at_init` hubs (the core's reference, 0 where it lacks one):
    /// a placement helper for tests.
    pub fn origin_height_at_init(&self) -> f32 {
        // The lowest contact point at init, negated: contacts are one radius below their hubs.
        self.corners.iter().map(|c| -(c.kin.at(0.0, 0.0).centre.z - c.radius)).fold(0.0f32, f32::max)
    }

    fn rotation(&self) -> Mat3 {
        matrix(self.quat)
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

    /// The second argument of corner `i`'s kinematics: the rack, or on a twist beam or a live axle the other wheel of
    /// its axle's travel (`travel_of`).
    fn kin_arg(&self, i: usize, rack: f32, travel_of: impl Fn(usize) -> f32) -> f32 {
        if self.corners[i].kin.reads_other_wheel() {
            travel_of(i ^ 1)
        } else {
            rack
        }
    }

    /// Puts every hub at the geometric travel under its ground (the tyre's loaded radius at the corner's static share
    /// plus the hub's weight), at rest: the state a car placed on the ground starts from, as a car rolled to its spot.
    #[allow(clippy::needless_range_loop)]
    fn place_hubs(&mut self, r: &Mat3, rack: f32, hits: &[Option<GroundHit>; 4]) {
        for i in 0..4 {
            let c = &self.corners[i];
            let arg = self.kin_arg(i, rack, |j| self.wheels[j].travel);
            let mut loaded = c.radius;
            let mut travel = c.travel_min();
            for _ in 0..3 {
                let Some(q) = suspension::solve_travel(c, r, Vec3::ZERO, self.cg_iso, 0.0, arg, hits[i], loaded) else {
                    travel = c.travel_min();
                    break;
                };
                travel = q;
                let p = suspension::assemble(c, r, Vec3::ZERO, self.cg_iso, arg, q, 0.0, hits[i], true, loaded);
                let load = p.normal_load(p.element_spring) + c.unsprung_mass * defaults::GRAVITY;
                let next = self.tyres[i].loaded_radius(load, c.radius).clamp(c.radius * 0.5, c.radius);
                if (next - loaded).abs() < 1e-4 {
                    break;
                }
                loaded = next;
            }
            self.wheels[i].travel = travel;
            self.wheels[i].rate = 0.0;
        }
    }

    /// Steps the four hubs' travel over `dt` in [`HUB_SUBSTEPS`] substeps against the step's ground planes, the body
    /// moving on its start linear and angular velocities. A hub feels the element (spring, bump rubber, damper, droop strap and the bars),
    /// its weight and the body's acceleration at it (so a falling body leaves it weightless), and the tyre's vertical
    /// force on the deflection against the plane (a spring on the tyre's own curve and a damper, never pulling), each
    /// through the path's `J`, and the brake's torque on the knuckle through its turn about the axle, over the generalised
    /// mass `m_u |J|^2`. Returns the tyre's and the element's mean forces.
    ///
    /// On a live axle each wheel moves with both travels ([`crate::kinematics::Pose::other`]), so each of these works on the
    /// other hub's travel too and the two accelerations are solved together. The axle carries the final drive: its housing
    /// takes the drive's reaction on the wheels as it does the brakes', and the propeller shaft's torque leans it against
    /// the body, pressing the left wheel down under power (an engine turning clockwise seen from the front; Gillespie ch. 2).
    ///
    /// An obstacle beside the ground (`obstacles`, about the sprung centre) pushes a wheel as the ground does, off its own
    /// point and with friction; what its push asks of the arms across the car past their strength moves the wheel back
    /// in the body instead ([`crate::obstacle`]).
    fn advance_hubs(
        &mut self,
        dt: f32,
        r: &Mat3,
        rack: f32,
        planes: &[Option<Plane>; 4],
        obstacles: &[(usize, WheelObstacle)],
    ) -> [HubStep; 4] {
        let h = dt / HUB_SUBSTEPS as f32;
        let mut q: [f32; 4] = std::array::from_fn(|i| self.wheels[i].travel);
        let mut qd: [f32; 4] = std::array::from_fn(|i| self.wheels[i].rate);
        let mut sums = [HubStep::default(); 4];
        let mut closing: [f32; 4] = std::array::from_fn(|i| self.wheels[i].closing);
        let omega = *r * self.ang_vel;
        // What the wheels' torques turn their carriers by, and the propeller shaft's torque on a live axle.
        let brakes = self.drive_state.brake_torque();
        let carried: [f32; 4] = std::array::from_fn(|i| brakes[i] - self.axle_drive[i]);
        let shaft = [0, 2].map(|l| (self.axle_drive[l] + self.axle_drive[l + 1]) / self.driveline.final_drive);
        for s in 0..HUB_SUBSTEPS {
            let elapsed = s as f32 * h;
            let drift = self.vel_cg * elapsed;
            // Keep the plane gap and its rate on the same rigid motion through the substeps.
            let rotation = if s == 0 { *r } else { matrix(turn::by((omega * elapsed).as_dvec3())) * *r };
            let mut bars = [0.0f32; 4];
            for (axle, &rate) in self.anti_roll_bars.iter().enumerate() {
                if rate > 0.0 {
                    let (l, rt) = (2 * axle, 2 * axle + 1);
                    (bars[l], bars[rt]) = suspension::anti_roll_bar_forces(rate, q[l], q[rt]);
                }
            }
            let springs: [f32; 4] = std::array::from_fn(|i| {
                let (base, o) = (self.corners[i].spring_base, i ^ 1);
                self.corners[i].element_force(mix(base, q[i], q[o]), mix(base, qd[i], qd[o]))
            });
            // The force on each travel and the mass it moves, what a wheel adds to its axle's other travel, and the mass
            // that ties an axle's two travels.
            let (mut force, mut mass) = ([0.0f32; 4], [0.0f32; 4]);
            let (mut dragged, mut dragged_mass, mut tie) = ([0.0f32; 4], [0.0f32; 4], [0.0f32; 2]);
            for i in 0..4 {
                let (c, o) = (&self.corners[i], i ^ 1);
                let arg = self.kin_arg(i, rack, |j| q[j]);
                let pose = c.kin.at(q[i], arg);
                let over = pose.over_other();
                let arm = rotation * (pose.centre - self.cg_iso);
                let j = rotation * pose.j;
                let j_over = rotation * over.j;
                let element = mix(c.spring_base, springs[i], springs[o]) + bars[i];
                let mut tyre = 0.0;
                // The caliper turns its knuckle with the wheel, as the last step's brakes held it.
                let mut push = carried[i] * pose.spin_turn * c.side;
                dragged[o] += carried[i] * over.spin_turn * c.side;
                push -= shaft[i / 2] * pose.spin_axis.cross(pose.spin_rate).x;
                let mut crushed = false;
                if let Some(plane) = &planes[i] {
                    let gap = plane.normal.dot(arm + drift - plane.point);
                    let deflection = c.radius - gap;
                    if deflection > 0.0 {
                        let v = self.vel_cg + omega.cross(arm) + j * qd[i] + j_over * qd[o];
                        let vertical = self.tyres[i].vertical_force(deflection, c.radius)
                            - rim_bend(&*self.tyres[i], &mut self.wheels[i].squeezed, deflection, c.radius)
                            - self.tyre_damping[i] * plane.normal.dot(v);
                        tyre = vertical.max(0.0);
                        // The energy the rim's layer can take is what the wheel brings: its mass at the speed it closed on
                        // the ground, from the layer's first touch (a layer squeezed by a jump of the contact's plane, not by
                        // the wheel's motion, takes none).
                        if self.tyres[i].pinch(deflection, c.radius, f32::INFINITY) > 0.0 {
                            crushed = true;
                            sums[i].rim += self.tyres[i].rim_force(deflection, c.radius);
                            closing[i] = closing[i].max(-plane.normal.dot(v));
                            let brought = 0.5 * c.unsprung_mass * closing[i] * closing[i];
                            sums[i].pinch = sums[i].pinch.max(self.tyres[i].pinch(deflection, c.radius, brought));
                        }
                        // The tyre's force through the path: normal load times `(n + t) . J_c`.
                        let radius = gap.clamp(0.5 * c.radius, c.radius);
                        let path = suspension::contact_path(&pose, rotation, j, plane.normal, radius);
                        let traction = self.wheels[i].traction;
                        push += tyre * suspension::path_ratio(plane.normal, j, path, traction);
                        let path = suspension::contact_path(&over, rotation, j_over, plane.normal, radius);
                        dragged[o] += tyre * (plane.normal.dot(j_over) + traction.dot(path));
                    }
                }
                let axle = rotation * pose.spin_axis;
                let mut touched = false;
                for (_, obstacle) in obstacles.iter().filter(|(w, _)| *w == i) {
                    let centre = arm + rotation * self.wheels[i].give;
                    let Some(at) = obstacle::press(obstacle, centre + drift, axle, c.radius, 0.5 * c.width) else {
                        continue;
                    };
                    // The top of a kerb the wheel stands on by now is its ground.
                    let slope = matches!(obstacle, WheelObstacle::Ground { .. });
                    if !slope && planes[i].is_some_and(|g| g.normal.dot(at.point - g.point) < WheelObstacle::STANDS) {
                        continue;
                    }
                    touched = true;
                    let v = self.vel_cg + omega.cross(centre) + j * qd[i] + j_over * qd[o];
                    let toward = -at.normal.dot(v);
                    let mut force = (self.tyres[i].vertical_force(at.deflection, c.radius)
                        + self.tyre_damping[i] * toward)
                        .max(0.0);
                    let push_body = rotation.transpose() * at.normal;
                    let across = push_body.truncate().length();
                    let strength = obstacle::ARM_STRENGTH * self.mass;
                    if force * across > strength && self.wheels[i].give.length() < obstacle::GIVE_MAX {
                        force = strength / across;
                        let carried = c.radius - self.tyres[i].loaded_radius(force, c.radius);
                        let over = (at.deflection - carried).max(0.0);
                        self.wheels[i].give = obstacle::yielded(self.wheels[i].give, push_body, over);
                    }
                    // Pushed more across the axle than along it, the tyre is crushed as on the road.
                    if at.normal.dot(axle).abs() < std::f32::consts::FRAC_1_SQRT_2
                        && self.tyres[i].pinch(at.deflection, c.radius, f32::INFINITY) > 0.0
                    {
                        crushed = true;
                        closing[i] = closing[i].max(toward);
                        let brought = 0.5 * c.unsprung_mass * closing[i] * closing[i];
                        sums[i].pinch = sums[i].pinch.max(self.tyres[i].pinch(at.deflection, c.radius, brought));
                    }
                    let lever = at.point - drift - centre;
                    let spin = axle * (c.side * self.wheels[i].spin);
                    let slip = v + spin.cross(lever);
                    let slip = slip - at.normal * slip.dot(at.normal);
                    let at_rim = c.wheel_inertia / lever.length_squared().max(0.01);
                    let on_wheel = at.normal * force + obstacle::friction(slip, force, at_rim, dt);
                    let turn = (rotation * pose.spin_axis).cross(rotation * pose.spin_rate);
                    push += on_wheel.dot(j + turn.cross(lever));
                    let turn = (rotation * pose.spin_axis).cross(rotation * over.spin_rate);
                    dragged[o] += on_wheel.dot(j_over + turn.cross(lever));
                    sums[i].struck.force += on_wheel;
                    sums[i].struck.moment += (at.point - drift).cross(on_wheel);
                    sums[i].struck.on_hub += lever.cross(on_wheel);
                }
                let give = &mut self.wheels[i].give;
                if !touched && *give != Vec3::ZERO {
                    *give = give.clamp_length_max((give.length() - obstacle::GIVE_RETURN * h).max(0.0));
                }
                if !crushed {
                    closing[i] = 0.0;
                }
                if s == 0 {
                    sums[i].opening = pose.j * qd[i] + over.j * qd[o];
                }
                let a_point = self.acc
                    + self.alpha_world.cross(arm)
                    + omega.cross(omega.cross(arm) + 2.0 * j * qd[i] + 2.0 * j_over * qd[o]);
                let field = Vec3::Z * defaults::GRAVITY + a_point;
                force[i] = push - element + -c.unsprung_mass * field.dot(j);
                mass[i] = c.unsprung_mass * j.length_squared().max(1e-3);
                dragged[o] -= c.unsprung_mass * field.dot(j_over);
                dragged_mass[o] = c.unsprung_mass * j_over.length_squared();
                tie[i / 2] += c.unsprung_mass * j.dot(j_over);
                sums[i].tyre += tyre;
                sums[i].strut += springs[i];
            }
            let mut next = [(0.0f32, 0.0f32); 4];
            for (axle, &tie) in tie.iter().enumerate() {
                let (l, rt) = (2 * axle, 2 * axle + 1);
                let [f_l, f_r] = [l, rt].map(|i| force[i] + dragged[i]);
                let [m_l, m_r] = [l, rt].map(|i| mass[i] + dragged_mass[i]);
                let right = (f_r - tie * (f_l / m_l)) / (m_r - tie * (tie / m_l));
                for (i, accel) in [(l, (f_l - tie * right) / m_l), (rt, right)] {
                    let rate = qd[i] + accel * h;
                    next[i] = (q[i] + rate * h, rate);
                    if !next[i].0.is_finite() || !next[i].1.is_finite() {
                        next[i] = (0.0, 0.0);
                    }
                }
            }
            // The stops end the elements' travel.
            let stopped: [(f32, f32); 4] = std::array::from_fn(|i| {
                let (c, (own, other)) = (&self.corners[i], (next[i], next[i ^ 1]));
                let (x, v) = (mix(c.spring_base, own.0, other.0), mix(c.spring_base, own.1, other.1));
                if x > c.travel_max() {
                    (c.travel_max(), v.min(0.0))
                } else if x < c.travel_min() {
                    (c.travel_min(), v.max(0.0))
                } else {
                    (x, v)
                }
            });
            for i in 0..4 {
                let (spread, own, other) = (1.0 / self.corners[i].spring_base, stopped[i], stopped[i ^ 1]);
                (q[i], qd[i]) = (mix(spread, own.0, other.0), mix(spread, own.1, other.1));
            }
        }
        for i in 0..4 {
            self.wheels[i].travel = q[i];
            self.wheels[i].rate = qd[i];
            self.wheels[i].closing = closing[i];
            sums[i].tyre /= HUB_SUBSTEPS as f32;
            sums[i].strut /= HUB_SUBSTEPS as f32;
            sums[i].rim /= HUB_SUBSTEPS as f32;
            let struck = &mut sums[i].struck;
            for v in [&mut struck.force, &mut struck.moment, &mut struck.on_hub] {
                *v /= HUB_SUBSTEPS as f32;
            }
            let w = &mut self.wheels[i];
            let give = w.give.length();
            w.bent = (give - w.given).max(0.0);
            w.given = if give == 0.0 { 0.0 } else { w.given.max(give) };
        }
        sums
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
        let (sr, cr) = libm::sincosf(w.roll);
        let fwd_r = fwd * cr - up * sr;
        let up_r = fwd * sr + up * cr;
        let to_body = crate::support::iso_to_body;
        let m = Mat3::from_cols(to_body(fwd_r), to_body(left), to_body(up_r));
        WheelPose {
            anchor: to_body(pose.centre + w.give).to_array(),
            orientation: orientation(&m),
            axle: to_body(pose.spin_axis).to_array(),
            hub_offset: 0.0,
            roll: w.roll,
            strut_travel: w.travel,
        }
    }
}

/// The part of a wheel's rim force (N) that does not come back at `deflection` m: squeezed past the energy that cuts the
/// tyre ([`rerbr_tyre_model::flat::PINCH_ENERGY`]) the rim and what holds it bend, and on the way out only that energy's
/// share springs back, so a car that lands on its rims is not thrown up again. `squeezed` is the wheel's.
fn rim_bend(tyre: &dyn Tyre, squeezed: &mut f32, deflection: f32, radius: f32) -> f32 {
    let now = tyre.pinch(deflection, radius, f32::INFINITY).sqrt();
    *squeezed = if now > 0.0 { squeezed.max(now) } else { 0.0 };
    if *squeezed <= 1.0 || now >= *squeezed {
        return 0.0;
    }
    let kept = *squeezed * (now - (*squeezed - 1.0)).max(0.0) / now;
    tyre.rim_force(deflection, radius) * (1.0 - kept).max(0.0)
}

impl CarPhysics for Car {
    fn step(&mut self, dt: f32, control: &CarControl, world: &mut dyn WorldQuery) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        // A cut tyre's air goes on leaking through the step.
        for tyre in &mut self.tyres {
            tyre.tick(dt);
        }
        let r = self.rotation();
        let fwd_world = r * Vec3::X;

        // Steering: the rack follows the control directly (no slew); the corners' kinematics turn the wheels by it.
        // Positive control steers right.
        let rack_prev = self.rack;
        self.rack = control.steering.clamp(-1.0, 1.0) * self.rack_full;
        let rack = self.rack;

        // The ground under each hub (one plane for the step), a hub with no state yet put under it, then the hubs'
        // travel stepped with the tyres' vertical forces, and the corners read at the new travel.
        let mut contacts = [TyreForce::default(); 4];
        let omega_world = r * self.ang_vel;
        let kin_travels: [f32; 4] = std::array::from_fn(|i| self.wheels[i].travel);
        let mut hits: [Option<GroundHit>; 4] = std::array::from_fn(|i| {
            let arg = self.kin_arg(i, rack, |j| kin_travels[j]);
            suspension::cast(&self.corners[i], &r, self.pos_cg, self.cg_iso, arg, world, self.corners[i].radius)
        });
        let mut obstacles = std::mem::take(&mut self.obstacles);
        for (_, o) in &mut obstacles {
            *o = obstacle::about(*o, self.pos_cg);
        }
        // The tread's own place on the ground under the hub, where that is not one plane.
        let edges: [Option<Plane>; 4] = std::array::from_fn(|i| {
            obstacles.iter().find_map(|&(w, o)| match o {
                WheelObstacle::Ground { at, normal, under: true, .. } if w == i => {
                    Some(Plane { point: Vec3::from_array(at), normal: Vec3::from_array(normal) })
                }
                _ => None,
            })
        });
        obstacles.retain(|(_, o)| !matches!(o, WheelObstacle::Ground { under: true, .. }));
        // Keep the ground report in stage coordinates. For the entire suspension solve
        // use world axes with the opening sprung centre as origin. This keeps small
        // changes of penetration and moment arms independent of distance down the stage.
        let planes = std::array::from_fn(|i| {
            let Some(hit) = &mut hits[i] else {
                self.wheels[i].ground = [0.0; 6];
                return None;
            };
            let [x, y, z] = hit.point;
            let normal = Vec3::from_array(hit.normal).normalize();
            self.wheels[i].ground = [x, y, z, normal.x, normal.y, normal.z];
            let point = (Vec3::from_array(hit.point).as_dvec3() - self.pos_cg).as_vec3();
            hit.point = point.to_array();
            Some(edges[i].map_or(Plane { point, normal }, |edge| {
                (hit.point, hit.normal) = (edge.point.to_array(), edge.normal.to_array());
                edge
            }))
        });
        if self.hub_fresh {
            self.hub_fresh = false;
            self.place_hubs(&r, rack, &hits);
        }
        let steps = self.advance_hubs(dt, &r, rack, &planes, &obstacles);
        self.obstacles = obstacles;
        self.obstacles.clear();
        let probes: [Probe; 4] = std::array::from_fn(|i| {
            let on_ground = planes[i].is_some() && steps[i].tyre > 0.0;
            let c = &self.corners[i];
            let loaded = if on_ground {
                self.tyres[i].loaded_radius(steps[i].tyre, c.radius).clamp(c.radius * 0.5, c.radius)
            } else {
                c.radius
            };
            let arg = self.kin_arg(i, rack, |j| self.wheels[j].travel);
            let mut p = suspension::assemble(
                c,
                &r,
                Vec3::ZERO,
                self.cg_iso,
                arg,
                self.wheels[i].travel,
                self.wheels[i].rate,
                hits[i],
                on_ground,
                loaded,
            );
            p.pose.spin_axis = crate::damage::wobbled(p.pose.spin_axis, self.effects.hub[i], self.wheels[i].roll);
            p
        });
        for (i, probe) in probes.iter().enumerate() {
            let outer = self.corners[i].radius;
            self.wheels[i].loaded_radius = if probe.on_ground {
                self.tyres[i].loaded_radius(steps[i].tyre, outer).clamp(outer * 0.5, outer)
            } else {
                outer
            };
            self.wheels[i].on_ground = probe.on_ground;
            let rides = probe.on_ground && self.corners[i].on_bump_stop(self.element_travel(i).0);
            self.wheels[i].sound = WheelSound {
                strut_velocity: -probe.rate,
                bump: if rides { probe.rate.max(0.0) } else { 0.0 },
                ..WheelSound::default()
            };
        }
        let mut frames = [(Vec3::ZERO, Vec3::ZERO); 4];
        for (i, probe) in probes.iter().enumerate() {
            let tyre_load = steps[i].tyre;
            self.wheels[i].load = if probe.on_ground { tyre_load } else { 0.0 };
            // An obstacle's push on the wheel is part of the loads the damage rules read (below), on the ground or not.
            let axle = r * probe.pose.spin_axis;
            let longitudinal = (r * Vec3::Z).cross(axle).normalize_or_zero();
            self.wheels[i].loads = WheelLoads {
                strut: steps[i].strut,
                hub_torque: steps[i].struck.on_hub.dot(longitudinal),
                axle_pull: -axle.dot(steps[i].struck.force),
            };
            self.wheels[i].pinch = steps[i].pinch;
            self.wheels[i].rim = RimRead::default();
            // The steering line and what a moment about it turns the column by. A leftward moment opposes rightward rack
            // motion. Rack travel per turn retains the FFB convention of 2π times the torque at the rim.
            let line = r * probe.pose.steer_axis;
            let steer_gain = if i < 2 {
                -self.rack_per_turn * self.corners[i].kin.steer_gain_at_travel(probe.travel, rack)
            } else {
                0.0
            };
            // Work relative to the steering line. Adding the world position first loses
            // millimetres of trail and scrub several kilometres from the stage origin.
            let hub = r * (probe.pose.centre - probe.pose.steer_point);
            // An obstacle's push reaches the knuckle at the hub, on the ground or not; what turns the wheel on its bearing
            // does not.
            let Struck { force, on_hub, .. } = steps[i].struck;
            let on_knuckle = on_hub - axle * axle.dot(on_hub);
            let struck = steer_gain * line.dot((hub + r * self.wheels[i].give).cross(force) + on_knuckle);
            if !probe.on_ground {
                self.tyres[i].airborne(dt, self.wheels[i].spin, self.corners[i].radius);
                self.wheels[i].surface = None;
                self.wheels[i].axle = None;
                self.wheels[i].long_slip = 0.0;
                self.wheels[i].lat_slip = 0.0;
                self.wheels[i].moment_up = 0.0;
                self.wheels[i].steer_load_gain = 0.0;
                self.wheels[i].steer_parts = [0.0, 0.0, 0.0, 0.0, struck];
                self.wheels[i].left = 0.0;
                self.wheels[i].forward = 0.0;
                self.wheels[i].v_forward = 0.0;
                self.wheels[i].traction = Vec3::ZERO;
                continue;
            }
            let hit = probe.hit.expect("on the ground has a hit");
            self.wheels[i].surface = Some(hit.surface_tags[0]);
            // Surface friction: blend the two tags' reads at the hit (the first whole at blend 0; a road's at the
            // world's water there, `notes/water.md`).
            let s0 = world.surface_at(hit.surface_tags[0], &hit);
            let s1 = world.surface_at(hit.surface_tags[1], &hit);
            let b = hit.surface_blend.clamp(0.0, 1.0);
            // One grip, the static level, as the surface scales the tyre (the brush's μ_S and μ_C both): its sliding
            // friction is already fitted to published locked-wheel data (locked over peak 0.65-0.8 on dry asphalt), so
            // the material's own kinetic over static (NGP's table 0.8) on top counts the slide's loss twice (locked
            // braking 25 % low, the brush's fall past the peak too deep). `notes/physical-car.md` "Braking decomposed".
            // The kinetic level on a hard class is that grip in the tyre's own proportion of kinetic to static (its
            // calibration surface's: 0.95 over 1.15 for a catalogue type, 1 for a pack's), as the brush scales the two by
            // their calibration levels: both as the one grip would raise the sliding level 21 % over its fitted one on the
            // catalogue (locked over peak 0.80-0.93 against the type's 0.64-0.78); on a loose class it stays the grip
            // (`Tyre::kinetic_level`). `notes/physical-car-validation.md` "Braking and launch".
            let surf_static = s0.friction_static + (s1.friction_static - s0.friction_static) * b;
            let wetness = (s0.wetness + (s1.wetness - s0.wetness) * b).clamp(0.0, 1.0);
            // Contact-point velocity: body motion plus the wheel's own along its path.
            let n = probe.normal;
            let patch_offset = -n * self.wheels[i].loaded_radius;
            let arm = probe.centre_world + patch_offset;
            let moves = probe.contact_velocity(&r, probes[i ^ 1].rate, self.wheels[i].loaded_radius);
            let v_contact = self.vel_cg + omega_world.cross(arm) + moves;
            if steps[i].rim > 0.0 {
                self.wheels[i].rim = RimRead {
                    load: steps[i].rim.min(tyre_load),
                    point: (self.pos_cg + arm.as_dvec3()).as_vec3().to_array(),
                    velocity: v_contact.to_array(),
                };
            }
            let spin_world = r * probe.pose.spin_axis;
            let (fwd_w, left_w) = self.ground_frame(i, spin_world, n);
            frames[i] = (fwd_w, left_w);
            let v_fwd = v_contact.dot(fwd_w);
            let v_left = v_contact.dot(left_w);
            let camber_sin = tyre_camber_sin(spin_world, n, self.corners[i].side);
            // The wheel's turn on the ground: the car's and its knuckle's.
            let knuckle = self.wheels[i].axle.map_or(0.0, |was| (r * was).cross(spin_world).dot(n) / dt);
            self.wheels[i].axle = Some(probe.pose.spin_axis);
            let v_car = r.transpose() * self.vel_cg;
            let water_met = crate::wake::water_met(
                probe.pose.centre - self.cg_iso,
                probes[i ^ 2].pose.centre - self.cg_iso,
                self.corners[i].width,
                v_car.truncate(),
                self.ang_vel.z,
            );
            let contact_force = self.tyres[i].contact(&TyreInput {
                dt,
                load: tyre_load,
                v_forward: v_fwd,
                v_left,
                spin: self.wheels[i].spin,
                radius: self.corners[i].radius,
                width: self.corners[i].width,
                camber_sin,
                turn: omega_world.dot(n) + knuckle,
                surface: Surface {
                    class: [s0.class, s1.class],
                    blend: b,
                    friction_static: surf_static,
                    friction_kinetic: self.tyres[i].kinetic_level([s0.class, s1.class], b, surf_static),
                    wetness,
                    soil_depth: hit.soil_depth,
                    water_depth: hit.water_depth.map(|h| h * water_met),
                    hard: [s0.soil_depth <= 0.0 && s1.soil_depth > 0.0, s1.soil_depth <= 0.0 && s0.soil_depth > 0.0],
                    resistance: s0.resistance + (s1.resistance - s0.resistance) * b,
                },
            });
            contacts[i] = contact_force;
            self.wheels[i].long_slip = contact_force.long_slip;
            self.wheels[i].lat_slip = contact_force.lat_slip;
            self.wheels[i].moment_up = contact_force.moment_up;
            if i < 2 {
                // The ground's force at the patch and its aligning moment, about the steering line: the lateral and
                // longitudinal forces at their trail and scrub levers, the load at the caster/KPI lever.
                const ROLLING_SPEED: f32 = 1.0;
                let radius = self.wheels[i].loaded_radius;
                let patch = steer_patch(hub, spin_world, n, radius, hub - n * radius);
                let lever = |dir: Vec3| steer_gain * moment_about_line(line, Vec3::ZERO, patch, dir);
                let fade = (v_fwd / ROLLING_SPEED).abs().min(1.0);
                let load_gain = lever(n);
                self.wheels[i].steer_load_gain = load_gain;
                self.wheels[i].steer_parts = [
                    fade * steer_gain * line.dot(n) * contact_force.moment_up,
                    fade * lever(left_w) * contact_force.left,
                    fade * (lever(fwd_w) * contact_force.forward
                        + steer_gain * moment_about_line(line, Vec3::ZERO, hub, fwd_w) * contact_force.front_drag),
                    load_gain * tyre_load,
                    struck,
                ];
            }
            self.wheels[i].left = contact_force.left;
            self.wheels[i].forward = contact_force.forward;
            self.wheels[i].v_forward = v_fwd;
            self.wheels[i].sound = WheelSound {
                tags: hit.surface_tags,
                blend: b,
                slide: contact_force.slide,
                ground_speed: libm::hypotf(v_fwd, v_left),
                spin_slip: (self.wheels[i].spin - v_fwd / self.rolling_radius(i)).abs(),
                slip_speed: (self.wheels[i].spin * self.rolling_radius(i) - v_fwd).abs(),
                lateral_speed: v_left.abs(),
                ..self.wheels[i].sound
            };
            let tangential = fwd_w * contact_force.forward + left_w * contact_force.left;
            self.wheels[i].traction = if tyre_load > 1.0 { tangential / tyre_load } else { Vec3::ZERO };
            // The loads the damage rules read: the contact's force on the wheel about the hub's centre (with the aligning
            // moment), along the wheel's longitudinal axis (up crossed with the axle out of the car), and the force
            // along the axle.
            let on_wheel = tangential + n * tyre_load;
            let moment = patch_offset.cross(on_wheel) + n * contact_force.moment_up;
            self.wheels[i].loads.hub_torque += moment.dot(longitudinal);
            self.wheels[i].loads.axle_pull -= spin_world.dot(on_wheel);
        }

        // Driveline and wheel spins, solved here on this step's tyre forces (read above at the contacts' state), so
        // the wheels' angular-momentum reaction below enters this step's body torque and takes the same semi-implicit
        // drift (the lagged mean-velocity position update) as every other torque, instead of landing a step late.
        let v_forward = self.vel_cg.dot(fwd_world);
        let mut inertias = [0.0f32; 4];
        let mut radii = [0.0f32; 4];
        let mut brake_max = [0.0f32; 4];
        let mut forward_forces = [0.0f32; 4];
        let mut rolling_moments = [0.0f32; 4];
        let driven = self.driveline.live();
        for i in 0..4 {
            inertias[i] = self.corners[i].wheel_inertia;
            radii[i] = self.rolling_radius(i);
            brake_max[i] = self.corners[i].brake_max_torque * self.corners[i].disc.mu_scale();
            if i < 2 && self.effects.front_brake_circuit_gone {
                brake_max[i] = 0.0;
            }
            forward_forces[i] = contacts[i].forward;
            // An obstacle's friction turns the wheel too; the body takes that force at its point, below.
            let left = r * probes[i].pose.spin_axis * self.corners[i].side;
            rolling_moments[i] = contacts[i].rolling_moment + left.dot(steps[i].struck.on_hub);
        }
        for &i in driven {
            inertias[i] += self.driveline.gearbox_out_inertia / driven.len() as f32;
        }
        let spins: [f32; 4] = std::array::from_fn(|i| self.wheels[i].spin);
        let rear_mu = 0.5 * (self.corners[2].disc.mu_scale() + self.corners[3].disc.mu_scale());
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
            self.handbrake_rear * rear_mu,
            v_forward,
        );
        // A wheel carries H = I spin axis. Subtract its change from the external torque about
        // the sprung centre. Patch forces already act at the contact point below. Rolling
        // resistance is an additional external couple, so its share of spin loss cancels.
        // Only the wheel has a known physical spin axis. Reflected gearbox inertia stays
        // in the shaft solve. Hub damage wobble affects the tyre contact alone.
        let mut wheel_torque = Vec3::ZERO;
        for i in 0..4 {
            let c = &self.corners[i];
            let old_arg = self.kin_arg(i, rack_prev, |j| kin_travels[j]);
            let new_arg = self.kin_arg(i, rack, |j| self.wheels[j].travel);
            let old_axis = c.kin.at(kin_travels[i], old_arg).spin_axis * c.side;
            let new_axis = c.kin.at(self.wheels[i].travel, new_arg).spin_axis * c.side;
            let h0 = old_axis * spins[i] * c.wheel_inertia;
            let h1 = new_axis * next_spins[i] * c.wheel_inertia;
            // Exact rack and travel endpoints in the body frame, plus the gyroscopic
            // transport of the mean momentum at the body's opening angular velocity.
            let dh = (h1 - h0) / dt + self.ang_vel.cross((h0 + h1) * 0.5);
            wheel_torque += new_axis * contacts[i].rolling_moment - dh;
            if c.kin.source == Source::LiveAxle {
                // What turned the wheel past its brake, the road and its own inertia.
                self.axle_drive[i] = c.wheel_inertia * (next_spins[i] - spins[i]) / dt + forward_forces[i] * radii[i]
                    - rolling_moments[i]
                    + self.drive_state.brake_torque()[i];
            }
        }
        // A held brake may use only part of its available torque.
        for (i, work) in self.drive_state.brake_work().into_iter().enumerate() {
            self.corners[i].disc.step_work(dt, work, v_forward, self.air_c);
            self.tyres[i].rim_heat(f64::from(self.corners[i].disc.radiated));
        }
        for (wheel, &spin) in self.wheels.iter_mut().zip(&next_spins) {
            wheel.spin = spin;
            wheel.roll = (wheel.roll + spin * dt).rem_euclid(20.0 * std::f32::consts::PI);
        }

        // Balance each hub as a moving mass. The external road force acts at
        // the patch. Gravity less the hub's acceleration acts at the hub.
        // The residual goes through the suspension to the sprung body.
        let mut force = -Vec3::Z * (self.sprung_mass * defaults::GRAVITY);
        let mut torque = Vec3::ZERO;
        for i in 0..4 {
            let n = probes[i].normal;
            let (fwd_w, left_w) = frames[i];
            let f = fwd_w * contacts[i].forward + left_w * contacts[i].left + n * steps[i].tyre;
            let contact = probes[i].centre_world - n * self.wheels[i].loaded_radius;
            let arm = probes[i].centre_world;
            let ahead = fwd_w * contacts[i].front_drag;
            force += f + ahead + steps[i].struck.force;
            torque += contact.cross(f) + arm.cross(ahead) + steps[i].struck.moment;
            // Relative velocity endpoints include the hard travel stops. Transport
            // the mean velocity with the carrier, using the same rigid acceleration
            // as advance_hubs. No axis is assumed to be world vertical.
            let v0 = r * steps[i].opening;
            let v1 = probes[i].hub_velocity(&r, probes[i ^ 1].rate);
            let acceleration = self.acc
                + self.alpha_world.cross(arm)
                + omega_world.cross(omega_world.cross(arm) + v0 + v1)
                + (v1 - v0) / dt;
            let reaction = -self.corners[i].unsprung_mass * (acceleration + Vec3::Z * defaults::GRAVITY);
            force += reaction;
            torque += arm.cross(reaction);
            // The aligning moment about the ground normal (through the contact).
            torque += n * contacts[i].moment_up;
        }
        // Aero.
        let init = |i: usize| self.corners[i].kin.at(0.0, 0.0).centre;
        let axle_points = [(init(0) + init(1)) * 0.5 - self.cg_iso, (init(2) + init(3)) * 0.5 - self.cg_iso];
        let (aero_force, aero_torque) = crate::aero::forces(
            &self.aero,
            v_forward,
            self.vel_cg.dot(r * Vec3::Y),
            &r,
            self.pos_cg.as_vec3(),
            axle_points,
        );
        force += aero_force;
        torque += aero_torque;

        // Semi-implicit Euler: velocities, then positions and orientation.
        let dv = force * (dt / self.sprung_mass);
        self.vel_cg += dv;
        self.acc = (self.vel_cg - self.vel_last) / dt;
        let torque_body = r.transpose() * torque + wheel_torque;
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
        self.alpha_world = r * (self.ang_vel - self.ang_last) / dt;
        // The hub loads are means over N substeps. Integrate their mean acceleration
        // over the same N semi-implicit drifts: the mean velocity is the end
        // velocity less (N-1)/(2N) of this step's kick. External impulses are
        // already in the opening velocities and take the full drift.
        let lag = 0.5 * (1.0 - 1.0 / HUB_SUBSTEPS as f32);
        self.pos_cg += ((self.vel_cg - dv * lag) * dt).as_dvec3();
        let omega_world_new = r * (self.ang_vel - alpha * (dt * lag));
        let angle = omega_world_new.length() * dt;
        if angle > 1e-12 {
            self.quat = (turn::by((omega_world_new * dt).as_dvec3()) * self.quat).normalize();
        }
        self.vel_last = self.vel_cg;
        self.ang_last = self.ang_vel;
    }

    fn place(&mut self, pose: CarPose) {
        // Contract pose to the internal ISO frame: R_sim = R_pose · M (see the module docs).
        let r_pose = matrix(DQuat::from_array(pose.orientation.map(f64::from)).normalize());
        let r_sim = r_pose * Self::iso_matrix();
        self.quat = DQuat::from_mat3(&r_sim.as_dmat3());
        let r = self.rotation();
        self.pos_cg = Vec3::from_array(pose.position).as_dvec3() + (r * self.cg_iso).as_dvec3();
        self.vel_cg = Vec3::from_array(pose.velocity);
        self.ang_vel = Vec3::ZERO;
        self.rack = 0.0;
        self.drive_state.place(self.driveline.idle_rad_s);
        for i in 0..4 {
            self.wheels[i] = WheelState { travel: 0.0, loaded_radius: self.corners[i].radius, ..Default::default() };
            self.tyres[i].reset();
        }
        self.acc = Vec3::ZERO;
        self.alpha_world = Vec3::ZERO;
        self.vel_last = self.vel_cg;
        self.ang_last = Vec3::ZERO;
        self.hub_fresh = true;
        self.axle_drive = [0.0; 4];
    }

    fn pose(&self) -> CarPose {
        let r = self.rotation();
        let origin = (self.pos_cg - (r * self.cg_iso).as_dvec3()).as_vec3();
        let omega_world = r * self.ang_vel;
        // Velocity of the body origin: the centre-of-gravity velocity less the rotation's share.
        let velocity = self.vel_cg + omega_world.cross(-(r * self.cg_iso));
        let r_pose = r * Self::iso_matrix().transpose();
        CarPose { position: origin.to_array(), orientation: orientation(&r_pose), velocity: velocity.to_array() }
    }

    fn brake_work(&self) -> Option<[f32; 4]> {
        Some(self.drive_state.brake_work())
    }

    fn wheels(&self) -> [WheelRead; 4] {
        std::array::from_fn(|i| {
            let w = &self.wheels[i];
            WheelRead {
                pose: self.wheel_pose(i),
                spin: w.spin,
                rim_speed: w.spin * self.rolling_radius(i),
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
            // An engine the wheels turn backwards is a stopped one to every reader.
            engine_speed: self.drive_state.engine_speed.max(0.0),
            clutch: self.drive_state.clutch_engagement,
            rev_limit: self.driveline.rev_limit_rad_s,
            throttle: self.drive_state.throttle,
            cranking: self.drive_state.cranking,
        }
    }

    fn steering(&self) -> SteerRead {
        SteerRead { rack: self.rack, steering_torque: self.steer_parts().into_iter().flatten().sum() }
    }

    fn body(&self) -> BodyRead {
        BodyRead {
            mass: self.sprung_mass,
            inertia: self.inertia,
            cg: crate::support::iso_to_body(self.cg_total_iso).to_array(),
            angular_velocity: crate::support::iso_to_body(self.ang_vel).to_array(),
            shape: self.hull.as_ref().map_or_else(
                || CollisionBox {
                    centre: crate::support::iso_to_body(self.shape_iso.0).to_array(),
                    half: [self.shape_iso.1.y, self.shape_iso.1.x, self.shape_iso.1.z],
                },
                |(_, shape)| *shape,
            ),
        }
    }

    fn collision_body(&self) -> BodyRead {
        BodyRead { cg: self.sprung_cg(), ..self.body() }
    }

    fn body_hull(&self) -> Option<&[[f32; 3]]> {
        self.hull.as_ref().map(|(vertices, _)| vertices.as_slice())
    }

    fn apply_impulse(&mut self, at: [f32; 3], impulse: [f32; 3]) {
        let j = Vec3::from_array(impulse);
        if !j.is_finite() || !Vec3::from_array(at).is_finite() {
            return;
        }
        self.vel_cg += j / self.sprung_mass;
        let moment_body =
            self.rotation().transpose() * (Vec3::from_array(at).as_dvec3() - self.pos_cg).as_vec3().cross(j);
        self.ang_vel += moment_body / Vec3::from_array(self.inertia);
    }

    fn displace(&mut self, shift: [f32; 3], turn: [f32; 3]) {
        let (shift, turn) = (Vec3::from_array(shift), Vec3::from_array(turn));
        if !shift.is_finite() || !turn.is_finite() {
            return;
        }
        self.pos_cg += shift.as_dvec3();
        self.quat = (turn::by(turn.as_dvec3()) * self.quat).normalize();
    }
}

fn matrix(q: DQuat) -> Mat3 {
    DMat3::from_quat(q).as_mat3()
}

/// The contract's quaternion of the rotation `r`.
fn orientation(r: &Mat3) -> [f32; 4] {
    DQuat::from_mat3(&r.as_dmat3()).to_array().map(|x| x as f32)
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

/// The moment of `force` applied at `at` about the line through `point` along the unit vector `line`.
fn moment_about_line(line: Vec3, point: Vec3, at: Vec3, force: Vec3) -> f32 {
    line.dot((at - point).cross(force))
}

/// Where the patch's forces act for the steering moment: the thin disc's lowest point, the wheel's centre less its loaded
/// radius along the ground normal projected into the wheel plane (spin axis `spin`, a unit vector), so the patch stays in
/// the wheel's plane whatever the ground's cross slope. The body's own application point (`contact`, the centre less the
/// radius along `n`: a sphere's) moves sideways by `R sin(tilt)` with the triangle the wheel is on, 18 mm at 3.5 deg,
/// against a scrub of 3 mm, and a drive force at that lever steered the wheel with the mesh (`notes/physical-car.md`
/// "Golf clarity"). A real tyre's patch moves about its section's half height times the tilt, the disc's none. The body's
/// forces keep `contact`; `fallback` is used where the projection degenerates (the ground parallel to the spin axis).
fn steer_patch(centre: Vec3, spin: Vec3, n: Vec3, radius: f32, fallback: Vec3) -> Vec3 {
    let down = n - spin * n.dot(spin);
    if down.length_squared() < 1e-6 {
        return fallback;
    }
    centre - down.normalize() * radius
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
    use super::{ground_frame, moment_about_line, rim_bend, steer_patch, tyre_camber_sin};
    use crate::kinematics::{Kinematics, SteerAxis};
    use glam::Vec3;
    use rerbr_tyre_model::wheel::{default_compound, Brush, Input, Surface, Tyre};

    /// A rim squeezed no harder than cuts its tyre springs back whole; one a car lands on takes its full force on the way
    /// down and gives little of the work back, without a jump in the force.
    #[test]
    fn a_rim_bent_by_a_landing_does_not_throw_the_car_back() {
        let radius = 0.32f32;
        let tyre = Brush::new(default_compound()).with_flat(0.2286, 220.0);
        let bottom = (0..1000).map(|k| k as f32 * 1e-4).find(|d| tyre.rim_force(*d, radius) > 0.0).unwrap();
        let share = |deep: f32| {
            let (mut squeezed, mut down, mut up, step) = (0.0, 0.0, 0.0, 1e-4);
            let mut last = 0.0f32;
            for k in 0..=(2.0 * deep / step) as usize {
                let way = k as f32 * step;
                let going_down = way <= deep;
                let d = bottom + if going_down { way } else { 2.0 * deep - way };
                let whole = tyre.rim_force(d, radius);
                let force = whole - rim_bend(&tyre, &mut squeezed, d, radius);
                assert!(force >= 0.0 && force <= whole && (!going_down || force == whole), "{d}: {force} of {whole}");
                assert!((force - last).abs() < 0.12 * tyre.rim_force(bottom + deep, radius), "{d}: {last} to {force}");
                last = force;
                *(if going_down { &mut down } else { &mut up }) += force * step;
            }
            up / down
        };
        let limit =
            (0..1000).map(|k| k as f32 * 1e-4).find(|d| tyre.pinch(bottom + d, radius, f32::INFINITY) > 1.0).unwrap();
        assert!(share(0.9 * limit) > 0.95, "{}", share(0.9 * limit));
        assert!(share(5.0 * limit) < 0.25, "{}", share(5.0 * limit));
    }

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
            turn: 0.0,
            surface: Surface {
                class: [2, 2],
                blend: 0.0,
                friction_static: 1.15,
                friction_kinetic: 0.95,
                wetness: 0.0,
                soil_depth: 0.0,
                water_depth: None,
                hard: [false; 2],
                resistance: 0.0,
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

    /// A drive force on a straight-ahead wheel steers it by the geometric scrub lever whatever the ground's cross slope:
    /// the steering moment's patch is the disc's lowest point, in the wheel plane, not the sphere's (which moves
    /// `R sin(tilt)` sideways with the tilt and gave the force a lever several times the scrub's at 5 deg).
    #[test]
    fn a_drive_force_has_the_scrub_lever_on_a_cross_slope() {
        let (e, s, scrub, r) = (4f64.to_radians(), 12f64.to_radians(), 0.003, 0.3);
        let axis = SteerAxis { caster: e, kingpin: s, scrub };
        let fx = 2000.0f32;
        let side = 1.0f32;
        let spin = Vec3::new(0.0, side, 0.0);
        let k = Kinematics::straight(
            Vec3::new(2.5, 0.75 * side, r as f32),
            spin,
            1.1,
            (-0.1, 0.1),
            0.07,
            0.08,
            true,
            Some(axis),
        );
        let pose = k.at(0.0, 0.0);
        let at = |tilt: f32| {
            // The ground tilted about the car's x axis by `tilt`, the wheel straight ahead.
            let n = Vec3::new(0.0, -tilt.sin(), tilt.cos());
            let (fwd, _) = ground_frame(pose.spin_axis, n, side);
            let sphere = pose.centre - n * r as f32;
            let disc = steer_patch(pose.centre, pose.spin_axis, n, r as f32, sphere);
            let m = |patch| moment_about_line(pose.steer_axis, pose.steer_point, patch, fwd * fx);
            (m(disc), m(sphere))
        };
        let (flat, _) = at(0.0);
        // The scrub lever: the force times the scrub radius, within the axis' tilt and a percent.
        assert!((flat.abs() - fx * scrub as f32).abs() < 0.1 * fx * scrub as f32 + 0.5, "flat {flat}");
        for deg in [2.0f32, 5.0, -5.0] {
            let (disc, sphere) = at(deg.to_radians());
            assert!((disc - flat).abs() < 0.5, "{deg} deg: disc {disc} flat {flat}");
            // The sphere's patch would put the lever at the cross slope's shift: several times the scrub's.
            assert!(
                (sphere - flat).abs() > 0.5 * fx * 0.3 * deg.to_radians().sin().abs() * 0.5,
                "{deg} deg: sphere {sphere}"
            );
        }
        // The projection degenerates with the ground parallel to the spin axis: the sphere's point.
        let on_side = steer_patch(pose.centre, pose.spin_axis, spin, 0.3, Vec3::X);
        assert_eq!(on_side, Vec3::X);
    }

    /// The moments about a steered strut's inclined axis (a plain table on the stated caster `e`, kingpin inclination
    /// `s` and scrub radius `scrub`, hub height `r`), for a wheel on side `side` turned `theta` (counter-clockwise
    /// positive): the lateral force's lever is the caster trail `r tan e cos(theta)` plus, for the inclination,
    /// `r tan s sin(theta)` with the sign of the wheel's side (the inclination turns into caster as the wheel steers:
    /// the outside wheel loses trail, the inside one gains it), the longitudinal force's the scrub radius plus
    /// `r tan s (1 - cos theta)`, and the load's lifts the car on both wheels against the turn. Derived from the patch
    /// being the hub's foot, which turns on the circle of radius `scrub + r tan s` about the axis; each is the
    /// cross product of the patch's position about the axis' foot with the force, times the axis' vertical part.
    #[test]
    fn the_moments_about_the_inclined_axis_follow_the_steered_patch() {
        let (e, s, scrub, r) = (6f64.to_radians(), 12f64.to_radians(), 0.010, 0.3);
        let axis = SteerAxis { caster: e, kingpin: s, scrub };
        let (e, s, scrub, r) = (e as f32, s as f32, scrub as f32, r as f32);
        let az = 1.0 / (1.0 + e.tan().powi(2) + s.tan().powi(2)).sqrt();
        let rho = scrub + r * s.tan();
        let (fy, fx, load) = (3000.0f32, 400.0f32, 4000.0f32);
        for side in [1.0f32, -1.0] {
            let spin0 = Vec3::new(0.0, side, 0.0);
            let k = Kinematics::straight(
                Vec3::new(2.5, 0.75 * side, r),
                spin0,
                1.1,
                (-0.1, 0.1),
                0.07,
                0.08,
                true,
                Some(axis),
            );
            for rack in [-0.05f32, -0.02, 0.0, 0.03, 0.05] {
                let pose = k.at(0.0, rack);
                let patch = Vec3::new(pose.centre.x, pose.centre.y, 0.0);
                let n = Vec3::Z;
                let (fwd, left) = ground_frame(pose.spin_axis, n, side);
                let m = |force: Vec3| moment_about_line(pose.steer_axis, pose.steer_point, patch, force);
                // (The wheel's heading is not exactly the turn about an inclined line: a percent.)
                let tol = |x: f32| 0.02 * x.abs() + 0.05;
                // The wheel's heading is the turn.
                let (st, ct) = fwd.y.atan2(fwd.x).sin_cos();
                let want_y = -fy * az * r * (e.tan() * ct + side * s.tan() * st);
                assert!((m(left * fy) - want_y).abs() < tol(want_y), "Fy {side} {rack}: {} {want_y}", m(left * fy));
                let want_x = -fx * side * az * (scrub + r * s.tan() * (1.0 - ct) + side * r * e.tan() * st);
                assert!((m(fwd * fx) - want_x).abs() < tol(want_x), "Fx {side} {rack}: {} {want_x}", m(fwd * fx));
                let want_w = -load * az * (side * rho * e.tan() * ct + rho * s.tan() * st);
                assert!((m(n * load) - want_w).abs() < tol(want_w), "load {side} {rack}: {} {want_w}", m(n * load));
            }
        }
    }
}
