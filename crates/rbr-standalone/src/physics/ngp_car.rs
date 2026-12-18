//! NGP's car behind the world–car contract (`rerbr_car_contract::CarPhysics`, contract item 4): a wrapper over
//! the boot's [`Playback`] whose step is today's step, with reads through `rbr_physics::step::read` (typed reads,
//! contract items 1–3). This is what the closeness tests run NGP through; the live and headless paths keep their
//! own routes.

use rbr_physics::step::runner::{Playback, Runner};
use rerbr_car_contract::{BodyRead, CarControl, CarPhysics, CarPose, DriveRead, SteerRead, WheelRead, WorldQuery};

use super::payload;

/// NGP's car as a [`CarPhysics`]. NGP steps on its own world (the image's stage, meshes and solver), so the
/// [`WorldQuery`] `step` is handed is ignored: the ground and surfaces are NGP's, as they are on every path today.
pub struct NgpCar {
    playback: Playback,
    /// The game's step this car runs at (`read::max_time_step` of the boot's image, e.g. NGP's 1/720 s).
    dt: f32,
    /// Word 6 of the payload the original leaves uninitialised, as the live and headless paths carry it.
    word6: u32,
}

impl NgpCar {
    /// The wrapper over `playback`, stepping at the image's step with payload word 6 `word6`.
    pub fn new(playback: Playback, word6: u32) -> Self {
        let dt = rbr_physics::step::read::max_time_step(&playback.runner);
        NgpCar { playback, dt, word6 }
    }

    /// The runner the wrapper steps (for the reads the contract does not name).
    pub fn runner(&self) -> &Runner {
        &self.playback.runner
    }

    /// The game's step.
    pub fn dt(&self) -> f32 {
        self.dt
    }

    /// Keeps the steering torque adds for [`Self::take_steer_torques`] (measurement tooling: `--ct-tests ffb`).
    pub fn keep_steer_torques(&mut self) {
        self.playback.runner.keep_steer_torques = true;
    }

    /// The steering torque adds kept since the last call.
    pub fn take_steer_torques(&self) -> Vec<rbr_physics::wheel::layout::SteerTorque> {
        self.playback.runner.take_steer_torques()
    }

    /// A snapshot of the runner at the stage start (for an in-process restart between runs).
    pub fn snapshot(&self) -> rbr_physics::step::runner::RunSnapshot {
        self.playback.runner.snapshot()
    }

    /// Restores a [`Self::snapshot`] (the closeness tests' restart between manoeuvres: the memory
    /// and held typed state back to the stage start, bit for bit, as `Live::restart` does).
    pub fn reset(&mut self, snapshot: &rbr_physics::step::runner::RunSnapshot) {
        self.playback.runner.restore(snapshot);
    }
}

/// NGP's car behind the contract by reference: the reads of [`NgpCar`] over a borrowed runner, for a host that
/// already owns the stepping (the live run, the autopilot's sense). Stepping and placing refuse: the owner steps.
pub struct NgpRef<'a> {
    runner: &'a Runner,
}

impl<'a> NgpRef<'a> {
    /// The contract reads over `runner` (the booted world's car as it stands).
    pub fn new(runner: &'a Runner) -> Self {
        NgpRef { runner }
    }
}

impl CarPhysics for NgpRef<'_> {
    fn step(&mut self, _dt: f32, _control: &CarControl, _world: &mut dyn WorldQuery) {
        panic!("NgpRef::step: read-only (the owner steps NGP's car)")
    }

    fn place(&mut self, pose: CarPose) {
        panic!("NgpRef::place: unimplemented (no placement path places the car at {pose:?})")
    }

    fn pose(&self) -> CarPose {
        rbr_physics::step::read::car_pose(self.runner)
    }

    /// The wheels: pose, spin and rim speed, normal load, first surface tag from the tyre scratch and its reads;
    /// on the ground while it carries load. The slips stay 0: NGP's scratch holds slip velocities and phases, not the dimensionless
    /// longitudinal/lateral slips the contract names, and no read gives those plainly. The lateral force, aligning
    /// moment and contact forward speed stay 0 too: the scratch's `lateral_force`, `pneumatic_trail` and
    /// `contact_velocity` are NGP's, in signs the contract's are not proved against (the force feedback from them is
    /// `rbr_ffb::tyre_ffb::torque`'s, over the image).
    fn wheels(&self) -> [WheelRead; 4] {
        let runner = self.runner;
        let poses = rbr_physics::step::read::wheel_poses(runner);
        let scratches = rbr_physics::step::read::replay_scratches(runner);
        let rim_speeds = rbr_physics::step::read::wheel_speeds(runner);
        let spins = rbr_physics::step::read::wheel_spins(runner);
        let tags = rbr_physics::step::read::wheel_surface_tags(runner);
        std::array::from_fn(|k| {
            let load = if tags[k].is_some() { scratches[k].normal_force } else { 0.0 };
            WheelRead {
                pose: poses[k],
                spin: spins[k],
                rim_speed: rim_speeds[k],
                load,
                longitudinal_slip: 0.0,
                lateral_slip: 0.0,
                surface: tags[k],
                on_ground: load > 0.0,
                lateral_force: 0.0,
                longitudinal_force: 0.0,
                aligning_moment: 0.0,
                contact_forward_speed: 0.0,
            }
        })
    }

    /// The driveline: gear (the contract's numbers: -1 reverse, 0 neutral, 1 first; the HUD's
    /// 0/1/2 less one), engine speed and rev limit (the VCU's limit, rpm to rad/s) from the reads. Clutch
    /// engagement and effective throttle stay 0: no existing read gives the engagement or the post-limiter
    /// throttle plainly (the scratch holds the pedal and the drive's clutch magnitude word, not either meaning).
    fn drive(&self) -> DriveRead {
        let runner = self.runner;
        DriveRead {
            gear: rbr_physics::step::read::hud_gear(runner) as i32 - 1,
            engine_speed: rbr_physics::step::read::drive_engine_speed(runner),
            clutch: 0.0,
            rev_limit: rbr_physics::step::read::rev_limit(runner) * std::f32::consts::PI / 30.0,
            throttle: 0.0,
            // NGP's starter word reaches the sound as its own record word, not through this read.
            cranking: false,
        }
    }

    /// The steering: the rack target (m, positive right) and the filtered steering torque the FFB input reads,
    /// in NGP's torque units.
    fn steering(&self) -> SteerRead {
        let runner = self.runner;
        SteerRead {
            rack: rbr_physics::step::read::steer_rack(runner),
            steering_torque: rbr_physics::step::read::ffb_torque_value(runner),
        }
    }

    /// The rigid body: mass from the definition's inverse mass, and the angular velocity turned from the solid's
    /// world-frame words into the pose's body frame (the pose step turns the orientation by them from the left,
    /// `rigid_body::pose`). Inertia and centre of gravity stay 0: the definition's inertia-like words' meaning is
    /// open in the port (`car_body::layout::local_inverse_inertia`) and no read gives a cg plainly.
    fn body(&self) -> BodyRead {
        let runner = self.runner;
        let pose = self.pose();
        let world = rbr_physics::step::read::car_angular_velocity(runner);
        let [x, y, z, w] = pose.orientation;
        let inverse = CarPose { orientation: [-x, -y, -z, w], ..pose };
        BodyRead {
            mass: rbr_physics::step::read::car_mass(runner),
            inertia: [0.0; 3],
            cg: [0.0; 3],
            angular_velocity: inverse.rotate(world),
            // NGP's car collides through the world's own solver, its boxes in its files: no shape here.
            shape: Default::default(),
        }
    }

    fn apply_impulse(&mut self, at: [f32; 3], impulse: [f32; 3]) {
        panic!(
            "NgpRef::apply_impulse: NGP's car takes its contacts from the world's own solver ({impulse:?} at {at:?})"
        )
    }

    fn displace(&mut self, shift: [f32; 3], turn: [f32; 3]) {
        panic!("NgpRef::displace: NGP's car takes its contacts from the world's own solver ({shift:?} {turn:?})")
    }
}

impl CarPhysics for NgpCar {
    /// One `StepForward(1)` under `control`'s payload, as `physics::Runner` steps it. `dt` must be the game's
    /// step (the image's `MaxTimeStep`): anything else is refused, since NGP has no other step to run.
    fn step(&mut self, dt: f32, control: &CarControl, _world: &mut dyn WorldQuery) {
        assert!(
            dt.to_bits() == self.dt.to_bits(),
            "NgpCar::step: dt {dt} is not the game's step {} (NGP runs only at its MaxTimeStep)",
            self.dt
        );
        let payload = payload(control, self.word6);
        self.playback.step(Some(&payload), 1);
    }

    /// No placement path is usable from `Playback`: the runner offers the call-for-help assist and a snapshot
    /// restore, neither of which places the car at a pose. Refused loudly rather than silently ignored.
    fn place(&mut self, pose: CarPose) {
        panic!(
            "NgpCar::place: unimplemented (no placement path from Playback places the car at {pose:?}); \
             start and restart go through a boot or snapshot restore"
        );
    }

    fn pose(&self) -> CarPose {
        NgpRef::new(self.runner()).pose()
    }

    /// The wheels: pose, spin and rim speed, normal load, first surface tag from the tyre scratch and its reads;
    /// on the ground while it carries load. The slips stay 0: NGP's scratch holds slip velocities and phases, not the dimensionless
    /// longitudinal/lateral slips the contract names, and no read gives those plainly.
    fn wheels(&self) -> [WheelRead; 4] {
        NgpRef::new(self.runner()).wheels()
    }

    /// The driveline: gear (the contract's numbers: -1 reverse, 0 neutral, 1 first; the HUD's
    /// 0/1/2 less one), engine speed and rev limit (the VCU's limit, rpm to rad/s) from the reads. Clutch
    /// engagement and effective throttle stay 0: no existing read gives the engagement or the post-limiter
    /// throttle plainly (the scratch holds the pedal and the drive's clutch magnitude word, not either meaning).
    fn drive(&self) -> DriveRead {
        NgpRef::new(self.runner()).drive()
    }

    /// The steering: the rack target (m, positive right) and the filtered steering torque the FFB input reads,
    /// in NGP's torque units.
    fn steering(&self) -> SteerRead {
        NgpRef::new(self.runner()).steering()
    }

    /// The rigid body: mass from the definition's inverse mass, and the angular velocity turned from the solid's
    /// world-frame words into the pose's body frame (the pose step turns the orientation by them from the left,
    /// `rigid_body::pose`). Inertia and centre of gravity stay 0: the definition's inertia-like words' meaning is
    /// open in the port (`car_body::layout::local_inverse_inertia`) and no read gives a cg plainly.
    fn body(&self) -> BodyRead {
        NgpRef::new(self.runner()).body()
    }

    fn apply_impulse(&mut self, at: [f32; 3], impulse: [f32; 3]) {
        panic!(
            "NgpCar::apply_impulse: NGP's car takes its contacts from the world's own solver ({impulse:?} at {at:?})"
        )
    }

    fn displace(&mut self, shift: [f32; 3], turn: [f32; 3]) {
        panic!("NgpCar::displace: NGP's car takes its contacts from the world's own solver ({shift:?} {turn:?})")
    }
}
