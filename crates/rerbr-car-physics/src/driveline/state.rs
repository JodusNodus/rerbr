//! Shift and engine state, followed by the coupled clutch, differential and brake solve.

mod solve;

use super::clutch::bite_fraction;
use super::heat::{self, Cooling, EngineHeat};
use super::shift::{Shift, ShiftInputs};
use super::Driveline;
use crate::air::Air;
use crate::defaults;
use rerbr_car_contract::CarControl;
use solve::Crank;

/// The driveline's dynamic state.
pub struct DriveState {
    pub gear: i32,
    /// The crank's speed, rad/s; negative while the wheels turn a dead engine backwards through the clutch (a car rolling
    /// against its gear). The car's read gives that as a stopped engine, 0.
    pub engine_speed: f32,
    /// Engagement applied this step (pedal and shift combined), for the read.
    pub clutch_engagement: f32,
    /// Effective throttle this step, for the read.
    pub throttle: f32,
    /// The clutch's transmitted crank torque this step, N·m (positive engine-to-wheels), for the read.
    pub clutch_torque: f32,
    /// The engine fires. It stops when the clutch drags it under [`defaults::STALL_SPEED_FRACTION`] of idle, and
    /// starts again when it is turned over: by the player's ignition (the starter: [`DriveState::step`]) or by the
    /// wheels, over [`defaults::PUSH_START_FRACTION`] of idle. A dead engine passes no drive and no idle hold, only
    /// its own braking (`DriveState::step`).
    pub running: bool,
    /// The starter turned a dead engine over this step, for the read.
    pub cranking: bool,
    /// How long the ignition has been held without a break, s: 0 while it is clear. NGP's starter times the same hold.
    ignition_held: f32,
    /// The work the brakes dissipated in the last step, J per wheel.
    brake_work: [f32; 4],
    /// The torque the brakes took from the wheels in the last step, N m per wheel.
    brake_torque: [f32; 4],
    /// The speeds of the axle differentials' ends after the last step, rad/s ([`DriveState::ends`]).
    ends: [f32; 4],
    /// A shift in progress.
    shift: Option<Shift>,
    /// The engine model the run chose, stepped once per step with this step's inputs.
    engine: Box<dyn rbr_engine::Model>,
    /// The coolant and oil's heat, and what the cooling parts' damage and an overheat do ([`heat`]).
    heat: EngineHeat,
    /// The air the engine breathes and its cooling gives its heat to ([`DriveState::set_air`]).
    air: Air,
}

impl std::fmt::Debug for DriveState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DriveState")
            .field("gear", &self.gear)
            .field("engine_speed", &self.engine_speed)
            .field("clutch_engagement", &self.clutch_engagement)
            .field("throttle", &self.throttle)
            .finish_non_exhaustive()
    }
}

/// The pedals this step, each clamped to 0..1.
#[derive(Clone, Copy)]
struct Pedals {
    throttle: f32,
    brake: f32,
    hand: f32,
}

/// What `DriveState::step` is given, with the pedals, the drive's split and the differentials' ends derived from
/// it: the facts every stage reads and none changes.
struct Step<'a> {
    d: &'a Driveline,
    dt: f32,
    control: &'a CarControl,
    pedals: Pedals,
    /// The share of the drive that goes to the rear axle.
    rear: f64,
    spins: &'a [f32; 4],
    /// The speeds of the axle differentials' ends ([`DriveState::ends`]).
    ends: [f32; 4],
    wheel_inertias: &'a [f32; 4],
    forward_forces: &'a [f32; 4],
    rolling_moments: &'a [f32; 4],
    radii: &'a [f32; 4],
    brake_max: &'a [f32; 4],
    handbrake_rear: f32,
    body_speed: f32,
}

/// The gearing this step: the engaged gear's signed total ratio and whether the engine is free of the wheels.
#[derive(Clone, Copy)]
struct Gearing {
    ratio: f32,
    /// A gear is in (not neutral, a nonzero ratio): the clutch couples the engine to the wheels.
    in_gear: bool,
    /// Free in neutral and with no clutch capacity (the pedal in the dead travel).
    free: bool,
}

impl DriveState {
    /// A drive state at rest in neutral, running `engine` as its engine model, cooled for an engine of `peak_power` W.
    pub fn new(engine: Box<dyn rbr_engine::Model>, peak_power: f32) -> DriveState {
        DriveState {
            gear: 0,
            engine_speed: 0.0,
            clutch_engagement: 0.0,
            throttle: 0.0,
            clutch_torque: 0.0,
            running: true,
            cranking: false,
            ignition_held: 0.0,
            brake_work: [0.0; 4],
            brake_torque: [0.0; 4],
            ends: [0.0; 4],
            shift: None,
            engine,
            heat: EngineHeat::new(heat::Params::for_power(peak_power)),
            air: Air::default(),
        }
    }

    /// The air from now on.
    pub fn set_air(&mut self, air: Air) {
        self.air = air;
    }

    /// The engine's heat state.
    pub fn heat(&self) -> &EngineHeat {
        &self.heat
    }

    /// The cooling parts' damage from now on.
    pub fn set_cooling(&mut self, cooling: Cooling) {
        self.heat.set_cooling(cooling);
    }

    /// The damage rules killed the engine ([`EngineHeat::kill`]): it fails as an overheat does.
    pub fn kill_engine(&mut self) {
        self.heat.kill();
    }

    /// The warm start again, the cooling whole (a restart).
    pub fn restart_heat(&mut self) {
        self.heat.restart();
    }

    /// Pass the stage's start to the engine.
    pub(crate) fn set_launch_armed(&mut self, armed: bool) {
        self.engine.set_launch_armed(armed);
    }

    /// The engine model's current state ([`rbr_engine::Model::telemetry`]).
    pub fn telemetry(&self) -> rbr_engine::Telemetry {
        self.engine.telemetry()
    }

    /// The work the brakes dissipated in the last step, J per wheel
    /// (`[left front, right front, left rear, right rear]`). The brake
    /// impulse the coupled solve actually applied, times the integrated
    /// speed from the wheel's opening spin to its final spin: a wheel held
    /// at rest turns through no angle and dissipates nothing.
    pub(crate) fn brake_work(&self) -> [f32; 4] {
        self.brake_work
    }

    /// The mean torque each brake took from its wheel in the last step, N m, positive from a wheel rolling forward (as
    /// [`DriveState::brake_work`]'s order).
    pub(crate) fn brake_torque(&self) -> [f32; 4] {
        self.brake_torque
    }

    /// The speeds of the axle differentials' ends, rad/s: the wheels' `spins`, and where a driven wheel's shaft is gone
    /// its stub's, which has turned by itself since it broke.
    pub(crate) fn ends(&self, d: &Driveline, spins: &[f32; 4]) -> [f32; 4] {
        std::array::from_fn(|i| if d.stub(i) { self.ends[i] } else { spins[i] })
    }

    pub fn place(&mut self, idle_rad_s: f32) {
        self.gear = 0;
        self.engine_speed = idle_rad_s;
        self.clutch_engagement = 0.0;
        self.throttle = 0.0;
        self.clutch_torque = 0.0;
        self.brake_work = [0.0; 4];
        self.brake_torque = [0.0; 4];
        self.ends = [0.0; 4];
        self.running = true;
        self.cranking = false;
        self.ignition_held = 0.0;
        self.shift = None;
        self.engine.restart();
    }

    /// One step: shift flags, engine, clutch, and the wheels' new spins. `spins` are the wheels' speeds
    /// (rad/s, positive rolling forward), `forward_forces` the tyres' longitudinal forces on the car (N),
    /// `rolling_moments` the tyres' rolling-resistance moments on the wheels (N·m, positive in the spin
    /// direction, so negative rolling forward),
    /// `radii` the effective radii, `brake_max` the per-wheel brake torques available, `handbrake_rear`
    /// the rear axle's handbrake torque, `body_speed` the car's forward speed (m/s, for the engine model's
    /// start-mode signal). Returns the spins after this step.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        d: &Driveline,
        dt: f32,
        control: &CarControl,
        spins: &[f32; 4],
        wheel_inertias: &[f32; 4],
        forward_forces: &[f32; 4],
        rolling_moments: &[f32; 4],
        radii: &[f32; 4],
        brake_max: &[f32; 4],
        handbrake_rear: f32,
        body_speed: f32,
    ) -> [f32; 4] {
        let cx = Step {
            d,
            dt,
            control,
            pedals: Pedals {
                throttle: control.throttle.clamp(0.0, 1.0),
                brake: control.brake.clamp(0.0, 1.0),
                hand: control.handbrake.clamp(0.0, 1.0),
            },
            rear: d.rear_share(),
            spins,
            ends: self.ends(d, spins),
            wheel_inertias,
            forward_forces,
            rolling_moments,
            radii,
            brake_max,
            handbrake_rear,
            body_speed,
        };
        self.request_shift(&cx);
        let shift = self.run_shift(&cx);
        let gearing = self.read_inputs(&cx, &shift);
        let cranking = self.run_starter(&cx);
        // An engine the heat or the oil destroyed does not start again.
        let dead = self.heat.failure().is_some();
        if dead {
            (self.running, self.cranking) = (false, false);
        }
        let cranking = cranking && !dead;
        let crank = self.step_engine(&cx, &shift, cranking);
        let mut result = cx.solve(gearing.ratio, crank, shift.factor);
        // A dropped gear removes the clutch impulse and any lock it induced.
        // Re-solve from the same free motion without advancing the engine twice.
        if gearing.in_gear && result.torque.abs() > d.fx.gearbox_limit {
            (self.gear, self.shift) = (0, None);
            result = cx.solve(0.0, crank, 0.0);
        }
        self.engine_speed = result.engine;
        self.clutch_torque = result.torque;
        self.brake_work = result.brake_work;
        self.brake_torque = result.brake_torque;
        self.ends = result.ends;
        if !gearing.free && self.gear != 0 && self.engine_speed < d.idle_rad_s * defaults::STALL_SPEED_FRACTION {
            self.running = false;
        } else if !dead && self.engine_speed > d.idle_rad_s * defaults::PUSH_START_FRACTION {
            // Only the wheels turn a dead engine this fast (the starter's catch is slower): a push start.
            self.running = true;
        }
        result.spins
    }

    /// Takes a gear request from the payload flags, when no shift is under way.
    fn request_shift(&mut self, cx: &Step) {
        if self.shift.is_none() && !cx.d.fx.actuator_gone {
            self.shift = Shift::request(cx.d, self.gear, cx.control);
        }
    }

    /// Runs the shift in progress one step through its phase: puts in the gear when it is in, keeps what remains of
    /// the shift, and returns what it passes the rest of the step (nothing without a shift).
    fn run_shift(&mut self, cx: &Step) -> ShiftInputs {
        let pedal_throttle = cx.pedals.throttle;
        let Some(shift) = self.shift.take() else { return ShiftInputs::none(pedal_throttle) };
        let blip = shift.blip(cx.d, cx.d.shaft_speed(&cx.ends), self.engine_speed);
        let step = shift.advance(cx.dt, pedal_throttle, blip);
        self.shift = step.next;
        if let Some(gear) = step.gear {
            self.gear = gear;
        }
        step.inputs
    }

    /// Sets the step's effective throttle and engagement for the read, and gives the gearing.
    fn read_inputs(&mut self, cx: &Step, shift: &ShiftInputs) -> Gearing {
        let limited = self.engine_speed > cx.d.rev_limit_rad_s;
        // The read's effective throttle: what the control unit passed the model this step, nothing over
        // the limit.
        self.throttle = if limited { 0.0 } else { shift.throttle };
        // The read's engagement: the pedal's bite-curve share and the shift's engagement ramp over it
        // (the clutch function applies the same curve to the capacity it is given).
        self.clutch_engagement = (bite_fraction(cx.control.clutch) * shift.factor).clamp(0.0, 1.0);
        let ratio = cx.d.ratio(self.gear);
        let in_gear = !(self.gear == 0 || ratio == 0.0);
        // The engine is free of the wheels in neutral and with no clutch capacity (the pedal in the dead travel).
        let free = !in_gear || bite_fraction(cx.control.clutch) == 0.0;
        Gearing { ratio, in_gear, free }
    }

    /// The starter, NGP's rule (`rbr_physics::engine_driveline::starter`, `starter.rs`): it cranks while the
    /// ignition (the control's aux bit) has been held for more than `STARTER_HOLD_FROM` and at most `STARTER_HOLD_TO`,
    /// counted from the ignition last clear; a hold that is let go early, or runs past the window, cranks nothing,
    /// and the ignition clears the count. NGP's has no gear or clutch gate either (the engine is turned over
    /// against whatever drives it). It turns a dead engine over: once it reaches cranking speed the engine fires,
    /// and the engine model's own idle takes it from there. A running engine is not touched: NGP's starter
    /// fades out over the top quarter of its idle band, ours (a pinion that lets go) does it at the catch.
    /// Returns whether it is cranking.
    fn run_starter(&mut self, cx: &Step) -> bool {
        self.ignition_held = if cx.control.aux != 0 { self.ignition_held + cx.dt } else { 0.0 };
        let starter_on = !cx.d.fx.starter_gone
            && self.ignition_held > defaults::STARTER_HOLD_FROM
            && self.ignition_held <= defaults::STARTER_HOLD_TO;
        if !self.running && starter_on && self.engine_speed >= defaults::CRANKING_SPEED {
            self.running = true;
        }
        let cranking = !self.running && starter_on;
        self.cranking = cranking;
        cranking
    }

    /// The engine: the chosen model's net crank torque, without the clutch's reaction yet (the clutch
    /// impulse takes it), and the crank it leaves the clutch. The model's inputs are this step's plain facts: the
    /// throttle and shift state the phases decided, the air at the car, no damage or extra
    /// friction, and stalled only at a standstill (the plain flag).
    fn step_engine(&mut self, cx: &Step, shift: &ShiftInputs, cranking: bool) -> Crank {
        let (d, dt) = (cx.d, cx.dt);
        let running = self.running;
        let engine_torque = self.engine.torque(&rbr_engine::Inputs {
            dt,
            speed: self.engine_speed,
            wheels: std::array::from_fn(|i| (cx.spins[i] * cx.radii[i]).abs()),
            body_speed: cx.body_speed,
            throttle: if running { shift.throttle } else { 0.0 },
            shift_cut: shift.cut,
            // The overheated engine's derate, the starved crank's friction and the oil's temperature ([`heat`]).
            damage: self.heat.derate(),
            pressure: self.air.pressure,
            temperature: self.air.temperature,
            friction: self.heat.starved_friction(d.peak_torque),
            stalled: !running,
            engine_temperature: self.heat.oil(),
        });
        self.step_heat(cx, engine_torque);
        if running {
            let speed = (self.engine_speed + engine_torque / d.engine_inertia * dt).max(0.0);
            return Crank { speed, drag: 0.0 };
        }
        // A dead engine has no idle hold and no drive: its own friction and pumping are all it passes, against whichever
        // way it turns. Standing it holds up to the model's breakaway torque, which is gone once it turns over.
        let turning = (-engine_torque * self.engine_speed.signum()).max(0.0);
        // The starter's torque, while it turns the dead engine over to cranking speed (an engine that does not fire
        // below it, as `realistic` does not under 150 rpm, would stay at rest without it); it is what is left over the
        // breakaway torque.
        if cranking {
            let starter = defaults::STARTER_TORQUE_FRACTION * d.peak_torque;
            return Crank { speed: self.engine_speed + starter / d.engine_inertia * dt, drag: turning };
        }
        let standing = (1.0 - self.engine_speed.abs() / defaults::BREAKAWAY_SPEED).max(0.0);
        let drag = turning + (self.engine.breakaway() - turning).max(0.0) * standing;
        Crank { speed: self.engine_speed, drag }
    }

    /// The heat of this step's engine: the energy flow of the fuel that fires in the cylinders (what a cut leaves unburnt
    /// takes its energy out with the exhaust; a model with no fuel accounting, as the curve engine, which reports no air
    /// pressure either, is its brake power at [`heat::BRAKE_EFFICIENCY`]), the net crank power, the car's speed.
    fn step_heat(&mut self, cx: &Step, engine_torque: f32) {
        let power = engine_torque * self.engine_speed;
        let model = self.engine.telemetry();
        let fuel_power = if model.air_pressure > 0.0 {
            model.fuel_power * (1.0 - model.cut)
        } else {
            power.max(0.0) / heat::BRAKE_EFFICIENCY
        };
        self.heat.step(&heat::Inputs {
            dt: cx.dt,
            fuel_power: if self.running { fuel_power } else { 0.0 },
            power,
            speed: cx.body_speed.abs(),
            air: self.air.temperature,
            speed_ratio: self.engine_speed / cx.d.rev_limit_rad_s,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::diff::fixture as diff;
    use super::super::{Drag, ShiftPhases};
    use super::*;
    use rbr_car_spec::{parts::DiffKind, Layout};

    // The clutch and shift round's tests. The driveline under test is a synthetic AWD car: engine
    // inertia 0.16 kg m2, peak torque 400 N m (capacity 640), ratios 3.2/2.1/... by a 4.0 final drive.
    fn test_driveline() -> Driveline {
        let rad = |rpm: f32| rpm * std::f32::consts::TAU / 60.0;
        let params = rbr_engine::Params {
            torque_knots: vec![
                (rad(0.0), 0.5),
                (rad(1000.0), 0.75),
                (rad(4000.0), 1.0),
                (rad(5500.0), 1.0),
                (rad(7000.0), 0.85),
            ],
            max_torque: 400.0,
            rev_limit: rad(7200.0),
            idle_speed: rad(1000.0),
            brake_coefficient: 0.25,
            turbo: false,
            cylinder_volume: 0.0,
            inlet_area: 0.0018,
            cable_throttle: None,
            runner_throttle_bore: None,
            electronic_throttle_bore: None,
            torque_cut: 0.4,
            inertia: 0.16,
            car: rbr_engine::Car::default(),
        };
        Driveline {
            torque_curve: vec![[0.0, 200.0], [7000.0, 340.0]],
            peak_torque: 400.0,
            idle_rad_s: rad(1000.0),
            rev_limit_rad_s: rad(7200.0),
            engine_inertia: 0.16,
            crank_axis: glam::Vec3::Y,
            gearbox_out_inertia: 0.0,
            gear_ratios: vec![3.2, 2.1, 1.6, 1.3, 1.05, 0.85],
            reverse_ratio: 3.4,
            final_drive: 4.0,
            layout: Layout::Awd,
            rear_split: 0.5,
            diffs: [diff(DiffKind::Open, 0.0, 0.0), diff(DiffKind::Open, 0.0, 0.0), diff(DiffKind::Open, 0.0, 0.0)],
            centre_release: None,
            efficiency: 0.9,
            drag: Drag::default(),
            clutch_capacity: 640.0,
            shifts: [ShiftPhases { latency: 0.05, disengage: 0.08, engage: 0.12 }; 2],
            shift_rpms: Vec::new(),
            engine_params: params,
            fx: super::super::DriveFx::NONE,
        }
    }

    /// A car's, where a test is about it.
    const DRAG: Drag = Drag { gearbox: [0.8, 0.0026], final_drive: [1.4, 0.026], wheel: 1.7 };

    fn test_state(d: &Driveline, gear: i32, engine_speed: f32) -> DriveState {
        let mut s = DriveState::new(rbr_engine::model("curve", &d.engine_params).unwrap().unwrap(), d.peak_power());
        s.gear = gear;
        s.engine_speed = engine_speed;
        s
    }

    /// The engine alone in neutral on a steady pedal, on the `realistic` model.
    fn free_engine(d: &Driveline) -> DriveState {
        let mut s = DriveState::new(rbr_engine::model("realistic", &d.engine_params).unwrap().unwrap(), d.peak_power());
        s.engine_speed = d.idle_rad_s;
        s
    }

    #[test]
    fn placing_the_car_clears_the_launch_limiter() {
        use rbr_engine::Launch;
        let mut d = test_driveline();
        d.engine_params = rbr_engine::samples::turbo();
        let mut s = free_engine(&d);
        let full = CarControl { throttle: 1.0, ..Default::default() };
        s.set_launch_armed(true);
        assert_eq!(s.telemetry().launch, Launch::Armed);
        step_drive(&mut s, &d, 1.0 / 720.0, &full, &mut [0.0; 4]);
        assert_eq!(s.telemetry().launch, Launch::Active);
        s.place(d.idle_rad_s);
        step_drive(&mut s, &d, 1.0 / 720.0, &full, &mut [0.0; 4]);
        assert_eq!(s.telemetry().launch, Launch::Off);
    }

    #[test]
    fn an_engine_held_on_its_limiter_is_heated_by_the_fuel_it_burns() {
        // Flat out in neutral the limiter leaves most of the fuel unburnt: a minute of it standing still keeps the
        // coolant under its boiling point and the engine at full torque.
        let d = test_driveline();
        let mut s = free_engine(&d);
        let mut spins = [0.0f32; 4];
        for _ in 0..(60.0 * 720.0) as usize {
            step_drive(&mut s, &d, 1.0 / 720.0, &CarControl { throttle: 1.0, ..CarControl::default() }, &mut spins);
        }
        assert!(s.engine_speed > 0.9 * d.rev_limit_rad_s, "not on the limiter: {} rad/s", s.engine_speed);
        assert!(s.heat.coolant() < 378.0 && s.heat.derate() > 0.99, "coolant {} K", s.heat.coolant());
    }

    #[test]
    fn a_car_makes_the_torque_curve_its_spec_states() {
        // Flat out on a flywheel so heavy that it stays about at a knot of the curve: what it gains in a quarter second
        // is the net torque.
        let mut d = test_driveline();
        d.engine_inertia = 100.0;
        for (omega, share) in d.engine_params.torque_knots[2..4].iter().copied() {
            let mut s = free_engine(&d);
            let mut run = |seconds: f32| {
                s.engine_speed = omega;
                for _ in 0..(seconds * 720.0) as usize {
                    let c = CarControl { throttle: 1.0, ..CarControl::default() };
                    step_drive(&mut s, &d, 1.0 / 720.0, &c, &mut [0.0; 4]);
                }
                (s.engine_speed - omega) * d.engine_inertia / seconds
            };
            run(1.0);
            let (torque, stated) = (run(0.25), share * d.peak_torque);
            assert!((torque / stated - 1.0).abs() < 0.005, "{torque} N m at {omega} rad/s, the spec states {stated}");
        }
    }

    fn step_drive(s: &mut DriveState, d: &Driveline, dt: f32, c: &CarControl, spins: &mut [f32; 4]) -> f32 {
        let body = spins.iter().map(|w| w * 0.31).sum::<f32>() / 4.0;
        *spins = s.step(d, dt, c, spins, &[1.0; 4], &[0.0; 4], &[0.0; 4], &[0.31; 4], &[0.0; 4], 0.0, body);
        s.engine_speed
    }

    #[test]
    fn the_overrun_passes_the_engine_no_more_power_than_the_wheels_give() {
        // Closed throttle in third, the engine locked to free-rolling wheels: the engine's braking absorbs
        // `T ω dt` a step, and the gears lose more on top, so the system's kinetic energy falls by at least that.
        let d = test_driveline();
        let ratio = d.ratio(3);
        let (wheel, dt) = (60.0f32, 0.007);
        let mut s = test_state(&d, 3, wheel * ratio);
        let mut spins = [wheel; 4];
        let energy = |s: &DriveState, w: &[f32; 4]| {
            0.5 * d.engine_inertia * s.engine_speed.powi(2) + w.iter().map(|x| 0.5 * x * x).sum::<f32>()
        };
        for _ in 0..20 {
            let (before, omega) = (energy(&s, &spins), s.engine_speed);
            let braking = 0.25 * 400.0 * omega / d.rev_limit_rad_s;
            step_drive(&mut s, &d, dt, &CarControl::default(), &mut spins);
            let lost = before - energy(&s, &spins);
            assert!(
                lost >= braking * omega * dt * 0.999,
                "lost {lost} J, the engine alone absorbs {}",
                braking * omega * dt
            );
        }
    }

    /// First gear on a dead engine for a second, each wheel pushed by `force` N at the road (positive holds the car
    /// back, so turns the wheels backwards): the wheels' and the crank's speeds after it.
    fn parked(force: f32, dt: f32) -> ([f32; 4], f32) {
        let d = test_driveline();
        let mut s = test_state(&d, 1, 0.0);
        s.running = false;
        let mut spins = [0.0f32; 4];
        for _ in 0..(1.0 / dt) as usize {
            let c = CarControl::default();
            spins = s.step(&d, dt, &c, &spins, &[1.0; 4], &[force; 4], &[0.0; 4], &[0.31; 4], &[0.0; 4], 0.0, 0.0);
        }
        (spins, s.engine_speed)
    }

    #[test]
    fn a_dead_engine_in_gear_holds_the_car_up_to_its_breakaway_torque_either_way() {
        // The curve engine holds 0.25 x 400 = 100 N m at the crank; in first (12.8 to 1) through gears that lose a tenth
        // on the way to it, 100 x 12.8 / 0.9 = 1422 N m over the wheels: 1147 N on each of the four at 0.31 m.
        for dt in [1.0 / 720.0, 0.007] {
            for sign in [-1.0f32, 1.0] {
                let (spins, engine) = parked(1100.0 * sign, dt);
                assert!(spins.iter().all(|w| w.abs() < 1e-6) && engine.abs() < 1e-5, "{sign} at {dt}: {spins:?}");
                let (spins, engine) = parked(1200.0 * sign, dt);
                assert!(spins.iter().all(|w| w * sign < -1.0), "{sign} at {dt}: still held at {spins:?}");
                assert!((engine / (12.8 * spins[0]) - 1.0).abs() < 1e-3, "the crank left the wheels: {engine}");
            }
        }
    }

    #[test]
    fn the_gears_lose_torque_on_the_side_the_power_comes_from() {
        // Free wheels at 5 rad/s in first against a crank at 300 rad/s, the clutch slipping: rolling forward the wheels
        // get 0.9 of the clutch's torque times the ratio, rolling back (they turn the gears against it) 1/0.9 of it.
        let d = test_driveline();
        let (ratio, dt) = (d.ratio(1), 1.0 / 720.0);
        for (spin, share) in [(5.0f32, 0.9f32), (-5.0, 1.0 / 0.9)] {
            let mut s = test_state(&d, 1, 300.0);
            let mut spins = [spin; 4];
            step_drive(&mut s, &d, dt, &CarControl { throttle: 1.0, ..CarControl::default() }, &mut spins);
            let got = spins.iter().map(|w| (w - spin) / dt).sum::<f32>();
            assert!((got / (s.clutch_torque * ratio) - share).abs() < 1e-3, "at {spin}: {got} N m");
        }
    }

    #[test]
    fn what_drags_without_torque_is_part_of_the_stated_loss() {
        // The clutch slips at the engine's most torque: whatever the gear and the speed drag, the wheels get the stated
        // 0.9 of it. Counted beside the stated loss, the drag takes up to another 0.02.
        let (mut d, dt) = (test_driveline(), 1.0 / 720.0);
        d.drag = DRAG;
        d.clutch_capacity = d.peak_torque;
        for (gear, spin) in [(1, 5.0f32), (1, 50.0), (6, 150.0)] {
            let mut s = test_state(&d, gear, 800.0);
            let mut spins = [spin; 4];
            step_drive(&mut s, &d, dt, &CarControl { throttle: 1.0, ..CarControl::default() }, &mut spins);
            assert!((s.clutch_torque - d.peak_torque).abs() < 0.1, "{} N m", s.clutch_torque);
            let got = spins.iter().map(|w| (w - spin) / dt).sum::<f32>();
            assert!((got / (d.peak_torque * d.ratio(gear)) - 0.9).abs() < 2e-3, "gear {gear} at {spin}: {got} N m");
        }
    }

    #[test]
    fn what_drags_without_torque_stops_a_slow_roll_and_holds_a_light_push() {
        // Out of gear the four wheels' 1.7 N m and the two final drives' 1.4 over them hold 7.7 N at each tyre.
        let mut d = test_driveline();
        d.drag = DRAG;
        for sign in [-1.0f32, 1.0] {
            let rolled = |force: f32| {
                let mut s = test_state(&d, 0, d.idle_rad_s);
                let (mut spins, c) = ([0.5 * sign; 4], CarControl::default());
                for _ in 0..720 {
                    spins = s.step(
                        &d,
                        1.0 / 720.0,
                        &c,
                        &spins,
                        &[1.0; 4],
                        &[force * sign; 4],
                        &[0.0; 4],
                        &[0.31; 4],
                        &[0.0; 4],
                        0.0,
                        0.0,
                    );
                }
                spins
            };
            assert!(rolled(7.0).iter().all(|w| w.abs() < 1e-6), "{sign}: {:?}", rolled(7.0));
            assert!(rolled(9.0).iter().all(|w| w * sign < -0.1), "{sign}: {:?}", rolled(9.0));
        }
    }

    #[test]
    fn braked_wheels_at_rest_stall_an_engaged_engine_and_stay_at_rest() {
        // First gear, clutch released, the brakes on at rest: the brakes hold the wheels against the idle hold's
        // torque through the clutch, so the engine stops (0, not a creep speed shared with the wheels) and the
        // wheels do not turn. Adding the drive after the brakes' hold turns them a little each step, with the
        // engine at the speed they share (tens of rpm at 1/720 s).
        let d = test_driveline();
        let dt = 1.0 / 720.0;
        let run = |brake: f32, brake_max: f32, throttle: f32| {
            let mut s = test_state(&d, 1, d.idle_rad_s);
            let mut spins = [0.0f32; 4];
            let c = CarControl { brake, throttle, ..CarControl::default() };
            let mut most = 0.0f32;
            for _ in 0..720 {
                spins =
                    s.step(&d, dt, &c, &spins, &[1.0; 4], &[0.0; 4], &[0.0; 4], &[0.31; 4], &[brake_max; 4], 0.0, 0.0);
                most = spins.iter().fold(most, |m, w| m.max(w.abs()));
            }
            (s.engine_speed, most)
        };
        let (engine, most) = run(1.0, 2000.0, 0.0);
        assert!(engine < 1e-3, "engine {engine} rad/s against held wheels");
        assert_eq!(most, 0.0, "a held wheel turned");
        // Full throttle against brakes too weak for it: the wheels slide through the brakes and turn.
        let (_, most) = run(1.0, 20.0, 1.0);
        assert!(most > 1.0, "weak brakes held {most}");
        // No brake: the idle hold drives the wheels.
        let (_, most) = run(0.0, 2000.0, 0.0);
        assert!(most > 0.1, "free wheels {most}");
    }

    #[test]
    fn the_clutch_locks_under_load_and_holds_at_both_steps() {
        // Rad/s of slip at the crank under which the clutch counts as locked.
        const LOCKED: f32 = 3.0;
        // Stability check: the lock must arrive and hold (slip inside the band, no chatter) at the
        // 1/720 s game step and at the 7 ms test step, engine driving free wheels from a slip.
        for dt in [1.0 / 720.0, 0.007] {
            let d = test_driveline();
            let mut s = test_state(&d, 1, 350.0);
            let mut spins = [0.0f32; 4];
            let c = CarControl { throttle: 0.5, ..Default::default() };
            let mut locked_at = None;
            for step in 0..(3.0 / dt) as usize {
                step_drive(&mut s, &d, dt, &c, &mut spins);
                let input = spins.iter().sum::<f32>() / 4.0 * d.ratio(1);
                if (s.engine_speed - input).abs() <= LOCKED {
                    locked_at.get_or_insert(step);
                } else if locked_at.is_some() {
                    panic!("dt {dt}: lock lost at step {step}, slip {}", s.engine_speed - input);
                }
            }
            assert!(locked_at.is_some(), "dt {dt}: never locked");
            assert!(s.engine_speed.is_finite() && spins.iter().all(|w| w.is_finite()), "dt {dt}: finite");
        }
    }

    #[test]
    fn the_clutch_slips_at_a_partial_pedal_instead_of_locking() {
        // Pedal just into the bite window: capacity about 1% of full, so the wheels creep and the
        // slip stays wide open where the full pedal (above) locks.
        let d = test_driveline();
        let mut s = test_state(&d, 1, 400.0);
        let mut spins = [0.0f32; 4];
        let c = CarControl { throttle: 1.0, clutch: 0.43, ..Default::default() };
        assert!(bite_fraction(c.clutch) > 0.0 && bite_fraction(c.clutch) < 0.05);
        for _ in 0..200 {
            step_drive(&mut s, &d, 0.007, &c, &mut spins);
        }
        let input = spins.iter().sum::<f32>() / 4.0 * d.ratio(1);
        assert!(spins.iter().all(|w| *w > 0.0), "creeping: {spins:?}");
        assert!(s.engine_speed - input > 50.0, "still slipping: engine {} input {}", s.engine_speed, input);
    }

    #[test]
    fn an_upshift_at_full_throttle_neither_flares_nor_bogs() {
        // Margins, stated: during the shift the engine may not flare past its pre-shift speed by
        // more than 20 rad/s (about 190 rpm), nor dip under the road speed's speed in the new gear
        // by more than 30 rad/s (about 290 rpm) - a real engagement reconciles the remainder. From the
        // actuator's start: through the latency the old gear drives on (the next test).
        let mut d = test_driveline();
        d.shifts[0].latency = 0.0;
        let pre = 650.0;
        let mut s = test_state(&d, 1, pre);
        let mut spins = [pre / d.ratio(1); 4];
        let sync_next = spins[0] * d.ratio(2);
        let dt = 1.0 / 720.0;
        let (mut lo, mut hi) = (pre, pre);
        for step in 0..(2.0 / dt) as usize {
            let c = CarControl { throttle: 1.0, flags: if step == 0 { 0x01 } else { 0 }, ..Default::default() };
            step_drive(&mut s, &d, dt, &c, &mut spins);
            if s.shift.is_some() {
                lo = lo.min(s.engine_speed);
                hi = hi.max(s.engine_speed);
            }
        }
        eprintln!(
            "upshift: pre {pre:.0}, sync next {sync_next:.0}, engine during shift {lo:.0}..{hi:.0}, gear {}",
            s.gear
        );
        assert_eq!(s.gear, 2);
        assert!(hi <= pre + 20.0, "flare: {hi:.0} over pre {pre:.0}");
        assert!(lo >= sync_next - 30.0, "bog: {lo:.0} under sync {sync_next:.0}");
    }

    #[test]
    fn through_the_latency_the_old_gear_drives_on() {
        // Until the actuator starts the request changes nothing: first gear stays in, the throttle
        // passed is the pedal's and the clutch stays engaged; the gear comes out only after it.
        let d = test_driveline();
        let mut s = test_state(&d, 1, 400.0);
        let mut spins = [400.0 / d.ratio(1); 4];
        let dt = 1.0 / 720.0;
        let latency_steps = (d.shifts[0].latency / dt) as usize;
        for step in 0..latency_steps {
            let c = CarControl { throttle: 1.0, flags: if step == 0 { 0x01 } else { 0 }, ..Default::default() };
            step_drive(&mut s, &d, dt, &c, &mut spins);
            assert_eq!((s.gear, s.throttle, s.clutch_engagement), (1, 1.0, 1.0), "step {step}");
        }
        for _ in 0..4 {
            step_drive(&mut s, &d, dt, &CarControl { throttle: 1.0, ..Default::default() }, &mut spins);
        }
        assert_eq!((s.throttle, s.clutch_engagement), (0.0, 0.0), "the gear is out after the latency");
    }

    #[test]
    fn a_braked_wheel_at_rest_stays_there() {
        // A locked wheel under a tyre torque the brake can hold stays at rest every step: one free step
        // where its spin is exactly zero would chatter between 0 and a creep.
        let d = test_driveline();
        let mut s = test_state(&d, 0, 100.0);
        let mut spins = [0.0f32; 4];
        let c = CarControl { brake: 1.0, ..Default::default() };
        for _ in 0..10 {
            // A braking tyre force of 3 kN on each wheel (torque 930 N m forward at 0.31 m) under 1500 N m.
            spins =
                s.step(&d, 0.007, &c, &spins, &[1.0; 4], &[-3000.0; 4], &[0.0; 4], &[0.31; 4], &[1500.0; 4], 0.0, 20.0);
            assert_eq!(spins, [0.0; 4]);
        }
    }

    #[test]
    fn a_downshift_blips_the_engine_up_to_sync() {
        // Margins, stated: by the shift's end the engine is within 80 rad/s (about 760 rpm) of the
        // target gear's speed at the road speed, and never more than 80 past it during the shift.
        let d = test_driveline();
        let mut s = test_state(&d, 2, 380.0);
        let mut spins = [380.0 / d.ratio(2); 4];
        let sync_next = spins[0] * d.ratio(1);
        let dt = 1.0 / 720.0;
        let mut hi = 380.0f32;
        for step in 0..(2.0 / dt) as usize {
            let c = CarControl { flags: if step == 0 { 0x02 } else { 0 }, ..Default::default() };
            step_drive(&mut s, &d, dt, &c, &mut spins);
            if s.shift.is_some() {
                hi = hi.max(s.engine_speed);
            }
        }
        eprintln!(
            "downshift: sync next {sync_next:.0}, engine peak during shift {hi:.0}, end {:.0}, gear {}",
            s.engine_speed, s.gear
        );
        assert_eq!(s.gear, 1);
        assert!(hi <= sync_next + 80.0, "blip overshoot: {hi:.0} over sync {sync_next:.0}");
        let input = spins.iter().sum::<f32>() / 4.0 * d.ratio(1);
        assert!((s.engine_speed - input).abs() <= 80.0, "end {} vs input {}", s.engine_speed, input);
    }

    // The torque-weighted shaft speed of the asymmetric AWD car below (rear split 0.7: shares
    // 0.15/0.15 front, 0.35/0.35 rear, summing to one).
    fn weighted_shaft(spins: &[f32; 4]) -> f32 {
        0.15 * spins[0] + 0.15 * spins[1] + 0.35 * spins[2] + 0.35 * spins[3]
    }

    #[test]
    fn an_asymmetric_awd_clutch_locks_to_the_torque_weighted_shaft() {
        // AWD power consistency: the clutch must lock to the torque-share weighted shaft speed
        // (16 rad/s here, not the plain mean 20), and the impulse that equalises the slip must use
        // the squared shares over the (unequal) wheel inertias, or the post-step slip is left
        // standing. With the plain mean and the shares unsquared the engine is dragged toward the
        // mean's speed at full capacity.
        let mut d = test_driveline();
        d.rear_split = 0.7;
        let dt = 1.0 / 720.0;
        let inertias = [0.7, 1.3, 0.9, 1.1];
        let mut spins = [30.0, 30.0, 10.0, 10.0];
        let ratio = d.ratio(1);
        let mut s = test_state(&d, 1, weighted_shaft(&spins) * ratio + 30.0);
        for step in 0..20 {
            let body = weighted_shaft(&spins) * 0.31;
            spins = s.step(
                &d,
                dt,
                &CarControl::default(),
                &spins,
                &inertias,
                &[0.0; 4],
                &[0.0; 4],
                &[0.31; 4],
                &[0.0; 4],
                0.0,
                body,
            );
            let slip = s.engine_speed - weighted_shaft(&spins) * ratio;
            assert!(slip.abs() < 1.0, "step {step}: weighted slip {slip} rad/s, spins {spins:?}");
        }
    }

    #[test]
    fn a_held_wheel_takes_no_clutch_impulse_but_stays_in_the_shaft_speed() {
        // One driven wheel held at rest by its brake: it stays in the weighted shaft speed (its
        // zero counts), but takes none of the clutch impulse, so the effective inverse inertia is
        // the squared shares of the wheels that do move. Counting it there (or dropping it from
        // the shaft speed) leaves a standing slip after one step.
        let mut d = test_driveline();
        d.rear_split = 0.7;
        let dt = 1.0 / 720.0;
        let inertias = [0.7, 1.3, 0.9, 1.1];
        let spins = [0.0, 30.0, 10.0, 10.0];
        let ratio = d.ratio(1);
        let mut s = test_state(&d, 1, weighted_shaft(&spins) * ratio + 30.0);
        let c = CarControl { brake: 1.0, ..CarControl::default() };
        let out = s.step(
            &d,
            dt,
            &c,
            &spins,
            &inertias,
            &[0.0; 4],
            &[0.0; 4],
            &[0.31; 4],
            &[10_000.0, 0.0, 0.0, 0.0],
            0.0,
            weighted_shaft(&spins) * 0.31,
        );
        assert_eq!(out[0], 0.0, "the held wheel turned: {out:?}");
        let slip = s.engine_speed - weighted_shaft(&out) * ratio;
        assert!(slip.abs() < 1.0, "weighted slip {slip} rad/s, spins {out:?}");
    }

    #[test]
    fn a_downshift_blips_toward_the_torque_weighted_shaft_speed() {
        // The shift's blip target is the same weighted shaft speed as the clutch's: with the front
        // wheels faster than the (more heavily torqued) rear, the plain mean overstates the target
        // gear's speed and the blip by a wide margin. The first gear-out step's throttle is the
        // blip itself (pedal shut), computed from that step's opening speeds.
        let mut d = test_driveline();
        d.rear_split = 0.7;
        let dt = 1.0 / 720.0;
        let mut spins = [50.0, 50.0, 20.0, 20.0];
        let mut s = test_state(&d, 3, weighted_shaft(&spins) * d.ratio(3));
        let mut blip_seen = None;
        for step in 0..200 {
            let (pre_spins, pre_engine) = (spins, s.engine_speed);
            let c = CarControl { flags: if step == 0 { 0x02 } else { 0 }, ..Default::default() };
            let body = weighted_shaft(&spins) * 0.31;
            spins = s.step(&d, dt, &c, &spins, &[1.0; 4], &[0.0; 4], &[0.0; 4], &[0.31; 4], &[0.0; 4], 0.0, body);
            if s.shift.is_some() && s.throttle > 0.05 {
                let want = ((weighted_shaft(&pre_spins) * d.ratio(2) - pre_engine) * defaults::SHIFT_BLIP_GAIN)
                    .clamp(0.0, 1.0);
                blip_seen = Some((s.throttle, want));
                break;
            }
        }
        let (throttle, want) = blip_seen.expect("no blip throttle during the gear-out phase");
        assert!((0.40..0.52).contains(&want), "the weighted blip itself: {want}");
        assert!((throttle - want).abs() < 0.02, "blip throttle {throttle}, weighted target {want}");
    }

    #[test]
    fn an_engine_in_gear_with_no_shafts_left_turns_only_their_stubs() {
        // All the torque split to the rear axle and both rear shafts gone: no wheel changes, and the engine loses only
        // its own braking this step and what brings the stubs to its speed, a fraction of a rad/s.
        let mut d = test_driveline();
        d.rear_split = 1.0;
        d.fx.shaft_gone = [false, false, true, true];
        let mut s = test_state(&d, 1, 300.0);
        let mut spins = [20.0, 20.0, 99.0, 99.0];
        let engine = step_drive(&mut s, &d, 1.0 / 720.0, &CarControl::default(), &mut spins);
        assert_eq!(spins, [20.0, 20.0, 99.0, 99.0]);
        assert!(engine > 299.0, "engine {engine} dragged by a drive that reaches no wheel");
        assert!(s.ends[2..].iter().all(|w| (w * d.ratio(1) - engine).abs() < 1e-3), "{:?} at {engine}", s.ends);
    }

    // No tyre slip model in these experiments. Each wheel has unit inertia and
    // we supply external torques directly, in the rolling-moment slot.
    fn trial(
        d: &Driveline,
        dt: f32,
        gear: i32,
        engine: f32,
        spins: [f32; 4],
        torque: [f32; 4],
        brakes: [f32; 4],
    ) -> (DriveState, [f32; 4]) {
        let mut s = test_state(d, gear, engine);
        let c = CarControl { brake: 1.0, ..Default::default() };
        let out = s.step(d, dt, &c, &spins, &[1.0; 4], &[0.0; 4], &torque, &[0.3; 4], &brakes, 0.0, 18.0);
        (s, out)
    }

    #[test]
    fn coupled_brakes_oppose_the_exit_direction_across_zero() {
        let d = test_driveline();
        for dt in [1.0 / 720.0, 0.007] {
            for sign in [-1.0, 1.0] {
                let (_, w) = trial(&d, dt, 0, 310.0, [sign * 0.1; 4], [-sign * 300.0; 4], [100.0; 4]);
                let expected = sign * (0.1 - 200.0 * dt);
                assert!(w.iter().all(|v| (*v - expected).abs() < 1e-5), "{w:?} vs {expected}");
            }
        }
    }

    #[test]
    fn coupled_axle_can_use_both_brakes_up_to_the_lock_limit() {
        let mut d = test_driveline();
        for dt in [1.0 / 720.0, 0.007] {
            for (kind, preload, excess) in [
                (DiffKind::Locked, 0.0, 0.0),
                (DiffKind::TorqueBiasing, 100.0, 0.0),
                (DiffKind::TorqueBiasing, 60.0, 40.0),
            ] {
                d.diffs[1] = diff(kind, preload, 0.0);
                let (_, w) = trial(&d, dt, 0, 310.0, [0.0; 4], [300.0, 0.0, 0.0, 0.0], [200.0; 4]);
                assert!((w[0] - excess * dt).abs() < 1e-6 && w[1] == 0.0, "{kind:?}: {w:?}");
            }
        }
    }

    #[test]
    fn coupled_centre_and_clutch_hold_together_under_front_braking() {
        let mut d = test_driveline();
        d.rear_split = 0.7;
        d.diffs[0] = diff(DiffKind::Locked, 0.0, 0.0);
        for dt in [1.0 / 720.0, 0.007] {
            for gear in [3, -1] {
                let ratio = d.ratio(gear);
                let (s, w) = trial(&d, dt, gear, 384.0, [384.0 / ratio; 4], [0.0; 4], [1500.0, 1500.0, 0.0, 0.0]);
                assert!(s.clutch_torque.abs() < d.clutch_capacity);
                assert!(
                    w.iter().all(|v| (*v * ratio - s.engine_speed).abs() < 1e-3),
                    "gear {gear}: {w:?} at {}",
                    s.engine_speed
                );
            }
        }
    }

    #[test]
    fn coupled_overrun_cannot_create_energy_after_shaft_damage() {
        let mut d = test_driveline();
        for dt in [1.0 / 720.0, 0.007] {
            for split in [0.2, 0.5, 0.8] {
                d.rear_split = split;
                for cut in 0..4 {
                    d.fx.shaft_gone = std::array::from_fn(|i| i == cut);
                    let (s, w) = trial(&d, dt, 3, 310.0, [60.0; 4], [0.0; 4], [0.0; 4]);
                    // The stub starts at rest.
                    let gain = 0.5
                        * (d.engine_inertia * (s.engine_speed.powi(2) - 310.0_f32.powi(2))
                            + defaults::STUB_INERTIA * s.ends[cut].powi(2)
                            + w.iter().map(|v| v * v - 3600.0).sum::<f32>());
                    assert_eq!(w[cut], 60.0);
                    assert!(gain < 0.0, "dt {dt} split {split} cut {cut}: {gain} J");
                }
            }
        }
    }

    #[test]
    fn coupled_gear_dropout_matches_neutral_in_the_same_step() {
        let mut d = test_driveline();
        d.fx.gearbox_limit = 0.0;
        d.diffs[0] = diff(DiffKind::TorqueBiasing, 0.0, 0.7);
        let run = |gear| trial(&d, 0.007, gear, 400.0, [10.0, 10.0, 20.0, 20.0], [0.0; 4], [200.0; 4]);
        let (s, w) = run(2);
        let (free, expected) = run(0);
        assert_eq!((s.gear, s.clutch_torque), (0, 0.0));
        assert_eq!((s.engine_speed, w), (free.engine_speed, expected));
    }

    #[test]
    fn coupled_handbrake_releases_only_the_centre_lock() {
        let mut d = test_driveline();
        d.diffs[0] = diff(DiffKind::Locked, 0.0, 0.0);
        d.centre_release = Some(0.5);
        let run = |handbrake| {
            let mut s = test_state(&d, 0, 300.0);
            let c = CarControl { handbrake, ..Default::default() };
            s.step(&d, 0.007, &c, &[5.0; 4], &[1.0; 4], &[0.0; 4], &[0.0; 4], &[0.3; 4], &[0.0; 4], 4000.0, 1.5)
        };
        let held = run(0.4);
        assert!(held.iter().all(|w| (*w - 2.2).abs() < 1e-5), "{held:?}");
        assert_eq!(run(0.5), [5.0, 5.0, 0.0, 0.0]);
    }

    #[test]
    fn coupled_passive_transmission_dissipates_across_layouts_and_lock_types() {
        let mut d = test_driveline();
        let inertia = [0.7, 1.4, 1.1, 0.8];
        let energy = |w: [f32; 4], engine: f32| {
            0.5 * (0.16 * engine * engine + w.iter().zip(inertia).map(|(v, i)| v * v * i).sum::<f32>())
        };
        for kind in [DiffKind::Open, DiffKind::Locked, DiffKind::TorqueBiasing, DiffKind::Mapped, DiffKind::Viscous] {
            d.diffs = std::array::from_fn(|_| diff(kind, 100.0, 0.6));
            d.rear_split = 0.73;
            for layout in [Layout::Fwd, Layout::Rwd, Layout::Awd] {
                d.layout = layout;
                for cut in 0..16 {
                    d.fx.shaft_gone = std::array::from_fn(|i| cut & (1 << i) != 0);
                    for dt in [1.0 / 720.0, 0.007] {
                        for gear in [3, -1] {
                            let mut s = test_state(&d, gear, 310.0);
                            let w = [-10.0, 70.0, 0.0, 90.0];
                            let c = CarControl { brake: 1.0, ..Default::default() };
                            let out = s.step(
                                &d,
                                dt,
                                &c,
                                &w,
                                &inertia,
                                &[0.0; 4],
                                &[0.0; 4],
                                &[0.3; 4],
                                &[0.0, 500.0, 800.0, 0.0],
                                0.0,
                                18.0,
                            );
                            assert!(
                                energy(out, s.engine_speed) < energy(w, 310.0),
                                "{kind:?} {layout:?} cut {cut} gear {gear} dt {dt}"
                            );
                            assert!(s.clutch_torque.abs() <= d.clutch_capacity + 1e-3);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn brake_work_is_capped_at_the_energy_an_isolated_wheel_has() {
        // A lone wheel at 2 rad/s on unit inertia holds 2 J. Any brake that stops it in the step
        // dissipates exactly that, however much capacity is left over (the requested torque times
        // the mean speed over the whole step would charge the stronger brake twice the work).
        let d = test_driveline();
        for brake_max in [300.0, 3000.0] {
            let (s, w) = trial(&d, 0.007, 0, 310.0, [2.0, 0.0, 0.0, 0.0], [0.0; 4], [brake_max, 0.0, 0.0, 0.0]);
            assert_eq!(w[0], 0.0, "brake {brake_max}: {w:?}");
            assert!((s.brake_work()[0] - 2.0).abs() < 1e-5, "brake {brake_max}: {:?}", s.brake_work());
            assert_eq!(s.brake_work()[1..], [0.0; 3]);
        }
        // The same wheel with its shaft gone: still isolated, still its own brake only.
        let mut cut = test_driveline();
        cut.fx.shaft_gone = [true, false, false, false];
        let (s, w) = trial(&cut, 0.007, 0, 310.0, [2.0, 0.0, 0.0, 0.0], [0.0; 4], [3000.0, 0.0, 0.0, 0.0]);
        assert_eq!(w[0], 0.0);
        assert!((s.brake_work()[0] - 2.0).abs() < 1e-5, "{:?}", s.brake_work());
        // Holding a wheel at rest dissipates nothing.
        let (s, w) = trial(&d, 0.007, 0, 310.0, [0.0; 4], [0.0; 4], [3000.0; 4]);
        assert_eq!(w, [0.0; 4]);
        assert_eq!(s.brake_work(), [0.0; 4]);
        // Nor does holding it at rest against a steady torque: the solved impulse balances the
        // torque (momentum 6.3 against a capacity of 10.5), but the wheel turns through no angle.
        let (s, w) = trial(&d, 0.007, 0, 310.0, [0.0; 4], [900.0; 4], [1500.0; 4]);
        assert_eq!(w, [0.0; 4]);
        assert_eq!(s.brake_work(), [0.0; 4]);
    }

    #[test]
    fn brake_work_at_a_steady_spin_is_torque_times_speed_times_dt() {
        // Rolling at a steady 10 rad/s: a forward patch moment of 100 N m balances the 100 N m
        // brake, so the spin does not change and the brake dissipates 100 x 10 x dt a wheel.
        let d = test_driveline();
        let (s, w) = trial(&d, 0.007, 0, 310.0, [10.0; 4], [100.0; 4], [100.0; 4]);
        assert!(w.iter().all(|v| (*v - 10.0).abs() < 1e-5), "{w:?}");
        assert!(s.brake_work().iter().all(|v| (*v - 7.0).abs() < 1e-5), "{:?}", s.brake_work());
    }

    #[test]
    fn brake_work_is_the_kinetic_energy_a_partial_brake_removes() {
        // 10 rad/s, unit inertia, 100 N m for 7 ms: the speed falls to 9.3 and the brake removes
        // 0.5 x (10^2 - 9.3^2) = 6.755 J.
        let d = test_driveline();
        let (s, w) = trial(&d, 0.007, 0, 310.0, [10.0, 0.0, 0.0, 0.0], [0.0; 4], [100.0, 0.0, 0.0, 0.0]);
        assert!(w.iter().zip([9.3, 0.0, 0.0, 0.0]).all(|(v, e)| (v - e).abs() < 1e-5), "{w:?}");
        assert!((s.brake_work()[0] - 6.755).abs() < 1e-4, "{:?}", s.brake_work());
    }

    #[test]
    fn brake_work_opposes_the_exit_direction_across_zero() {
        // The wheel crosses zero under the external torque (300 N m against it, as in
        // `coupled_brakes_oppose_the_exit_direction_across_zero`). The brake's solved impulse is
        // 100 dt (it never stops the wheel at the braking stage); times the integrated speed from
        // the opening 0.1 to the final speed, the two triangles' areas across the crossing.
        let d = test_driveline();
        for dt in [1.0 / 720.0, 0.007] {
            for sign in [-1.0, 1.0] {
                let (s, _) = trial(&d, dt, 0, 310.0, [sign * 0.1; 4], [-sign * 300.0; 4], [100.0; 4]);
                let f = (0.1 - 200.0 * dt).abs();
                let want = 100.0 * dt * (0.01 + f * f) / (2.0 * (0.1 + f));
                assert!(
                    s.brake_work().iter().all(|v| (*v - want).abs() < 1e-5),
                    "dt {dt} sign {sign}: {:?} vs {want}",
                    s.brake_work()
                );
            }
        }
    }

    #[test]
    fn brake_work_on_a_locked_axle_is_shared_with_the_wheel_it_drags() {
        // A locked front axle, torque on the left wheel only (as in
        // `coupled_axle_can_use_both_brakes_up_to_the_lock_limit`), brakes of 10 and 30 N m: the
        // lock's common momentum 2.1 leaves both wheels at 0.91 rad/s after the brakes' solved
        // common impulse 0.28, shared 1:3 between them (0.07 and 0.21). Each wheel's integrated
        // speed, 0 to 0.91, is 0.455, so the wheel dragged from rest dissipates through its brake too.
        let mut d = test_driveline();
        d.diffs[1] = diff(DiffKind::Locked, 0.0, 0.0);
        let (s, w) = trial(&d, 0.007, 0, 310.0, [0.0; 4], [300.0, 0.0, 0.0, 0.0], [10.0, 30.0, 0.0, 0.0]);
        assert!(w.iter().zip([0.91, 0.91, 0.0, 0.0]).all(|(v, e)| (v - e).abs() < 1e-5), "{w:?}");
        assert!(
            s.brake_work()[..2].iter().zip([0.07 * 0.455, 0.21 * 0.455]).all(|(v, e)| (v - e).abs() < 1e-6),
            "{:?}",
            s.brake_work()
        );
        assert_eq!(s.brake_work()[2..], [0.0; 2]);
    }

    #[test]
    fn brake_work_after_a_gear_dropout_is_the_resolved_steps() {
        // The dropped-gear re-solve replaces the first solve, brakes included: the recorded work
        // is the neutral re-solve's, matching a neutral step on the same inputs.
        let mut d = test_driveline();
        d.fx.gearbox_limit = 0.0;
        d.diffs[0] = diff(DiffKind::TorqueBiasing, 0.0, 0.7);
        let run = |gear| trial(&d, 0.007, gear, 400.0, [10.0, 10.0, 20.0, 20.0], [0.0; 4], [200.0; 4]);
        let (s, _) = run(2);
        let (free, _) = run(0);
        assert_eq!(s.gear, 0);
        assert!(
            s.brake_work().iter().zip(free.brake_work()).all(|(v, e)| (v - e).abs() < 1e-5),
            "{:?} vs {:?}",
            s.brake_work(),
            free.brake_work()
        );
        assert!(s.brake_work().iter().all(|v| *v >= 0.0 && v.is_finite()), "{:?}", s.brake_work());
    }
}
