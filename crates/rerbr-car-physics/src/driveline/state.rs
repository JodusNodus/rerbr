//! The driveline's dynamic state and its step: the shift, the engine, the clutch against the wheels' predicted
//! spins, the drive at the wheels and the diffs' couplings (see the module doc of [`super`]).

use super::clutch::{bite_fraction, clutch, ClutchOut};
use super::diff::{couple_centre, couple_pair};
use super::heat::{self, Cooling, EngineHeat};
use super::shift::{Shift, ShiftInputs};
use super::Driveline;
use crate::brakes::wheel_brake_torque;
use crate::defaults;
use rbr_car_spec::Layout;
use rerbr_car_contract::CarControl;

/// The driveline's dynamic state.
pub struct DriveState {
    pub gear: i32,
    pub engine_speed: f32,
    /// Engagement applied this step (pedal and shift combined), for the read.
    pub clutch_engagement: f32,
    /// Effective throttle this step, for the read.
    pub throttle: f32,
    /// The clutch's transmitted crank torque this step, N·m (positive engine-to-wheels), for the read.
    pub clutch_torque: f32,
    /// The engine fires. It stops when the clutch drags it under [`defaults::STALL_SPEED_FRACTION`] of idle, and
    /// starts again only on the player's ignition (the starter: [`DriveState::step`]); no restart without it. A
    /// dead engine passes no drive and no idle hold, only its own braking (`DriveState::step`).
    pub running: bool,
    /// The starter turned a dead engine over this step, for the read.
    pub cranking: bool,
    /// How long the ignition has been held without a break, s: 0 while it is clear. NGP's starter times the same hold.
    ignition_held: f32,
    /// A shift in progress.
    shift: Option<Shift>,
    /// The engine model the run chose, stepped once per step with this step's inputs.
    engine: Box<dyn rbr_engine::Model>,
    /// The coolant and oil's heat, and what the cooling parts' damage and an overheat do ([`heat`]).
    heat: EngineHeat,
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

/// What `DriveState::step` is given, with the pedals and each driven wheel's share of the shaft torque derived from
/// it: the facts every stage reads and none changes.
struct Step<'a> {
    d: &'a Driveline,
    dt: f32,
    control: &'a CarControl,
    pedals: Pedals,
    /// Each driven wheel's share of the shaft torque (open diffs split an axle's evenly), as the distribution
    /// applies it; the clutch's equalisation coefficient derives from them.
    shares: [f32; 4],
    spins: &'a [f32; 4],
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

/// The wheels without drive: their predicted spins under the tyres' reaction, rolling moments and brakes, and
/// what the drive stage needs of them.
struct Predicted {
    spins: [f32; 4],
    /// Each wheel's brake torque available.
    brakes: [f32; 4],
    /// The other torques on each wheel (tyre reaction and rolling moment).
    others: [f32; 4],
    /// A wheel the brake holds at rest: it stays held while the brake can also take the drive's torque.
    held: [bool; 4],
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
            shift: None,
            engine,
            heat: EngineHeat::new(heat::Params::for_power(peak_power)),
        }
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

    /// The engine model's state after the last step ([`rbr_engine::Model::telemetry`]).
    pub fn telemetry(&self) -> rbr_engine::Telemetry {
        self.engine.telemetry()
    }

    pub fn place(&mut self, idle_rad_s: f32) {
        self.gear = 0;
        self.engine_speed = idle_rad_s;
        self.clutch_engagement = 0.0;
        self.throttle = 0.0;
        self.clutch_torque = 0.0;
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
            shares: d.drive_shares(),
            spins,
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
        let engine_pred = self.step_engine(&cx, &shift, cranking);
        let mut wheels = cx.predict_wheels();
        let (mut clutch_out, efficiency) = cx.run_clutch(gearing, engine_pred, shift.factor, &wheels);
        // A worn gearbox holds a gear against no more than its limit: above it the gear drops out (neutral until the
        // next one is selected) and the drive's torque is gone with it.
        if gearing.in_gear && clutch_out.torque.abs() > d.fx.gearbox_limit {
            (self.gear, self.shift) = (0, None);
            clutch_out = ClutchOut { torque: 0.0, locked: false };
        }
        self.settle_engine(&cx, gearing, engine_pred, clutch_out);
        let shaft = clutch_out.torque * gearing.ratio * efficiency;
        let drive = cx.add_drive(shaft, &mut wheels);
        cx.couple_diffs(&mut wheels.spins, &drive, shaft);
        wheels.spins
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
        let blip = shift.blip(cx.d, cx.d.shaft_speed(cx.spins), self.engine_speed);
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
    /// impulse takes it), and the crank speed it predicts. The model's inputs are this step's plain facts: the throttle and
    /// shift state the phases decided, a standard atmosphere, no damage or extra friction,
    /// and stalled only at a standstill (the plain flag).
    fn step_engine(&mut self, cx: &Step, shift: &ShiftInputs, cranking: bool) -> f32 {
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
            pressure: defaults::AIR_PRESSURE,
            temperature: defaults::AIR_TEMPERATURE,
            friction: self.heat.starved_friction(d.peak_torque),
            stalled: !running,
            engine_temperature: self.heat.oil(),
        });
        self.step_heat(cx, engine_torque);
        // A dead engine has no idle hold and no drive: its own braking is all it passes (the model's idle valve
        // would otherwise lift it again, with the throttle shut, on any clutch state).
        let engine_torque = if running { engine_torque } else { engine_torque.min(0.0) };
        // The starter's torque, while it turns the dead engine over to cranking speed (an engine that does not fire
        // below it, as `realistic` does not under 150 rpm, would stay at rest without it).
        let engine_torque =
            if cranking { engine_torque + defaults::STARTER_TORQUE_FRACTION * d.peak_torque } else { engine_torque };
        (self.engine_speed + engine_torque / d.engine_inertia * dt).max(0.0)
    }

    /// The heat of this step's engine: the fuel's energy flow the model gives (a model with no fuel accounting, as the
    /// curve engine, which reports no air pressure either, is its brake power at [`heat::BRAKE_EFFICIENCY`]), the net
    /// crank power, the car's speed.
    fn step_heat(&mut self, cx: &Step, engine_torque: f32) {
        let power = engine_torque * self.engine_speed;
        let model = self.engine.telemetry();
        let fuel_power =
            if model.air_pressure > 0.0 { model.fuel_power } else { power.max(0.0) / heat::BRAKE_EFFICIENCY };
        self.heat.step(&heat::Inputs {
            dt: cx.dt,
            fuel_power: if self.running { fuel_power } else { 0.0 },
            power,
            speed: cx.body_speed.abs(),
            air: defaults::AIR_TEMPERATURE,
            speed_ratio: self.engine_speed / cx.d.rev_limit_rad_s,
        });
    }

    /// The engine's speed after the clutch's reaction, the engine stalling when an engaged clutch drags it under
    /// [`defaults::STALL_SPEED_FRACTION`] of idle, and the clutch's torque for the read.
    fn settle_engine(&mut self, cx: &Step, gearing: Gearing, engine_pred: f32, clutch_out: ClutchOut) {
        let d = cx.d;
        self.engine_speed = (engine_pred - clutch_out.torque * cx.dt / d.engine_inertia).max(0.0);
        if !gearing.free && self.engine_speed < d.idle_rad_s * defaults::STALL_SPEED_FRACTION {
            self.running = false;
        }
        self.clutch_torque = clutch_out.torque;
    }
}

impl Step<'_> {
    /// The driven wheels that still take drive (the layout's, less those a gone driveshaft cut off).
    fn driven_indices(&self) -> &'static [usize] {
        self.d.live()
    }

    /// The driven wheels' mean rim speed now, m/s, for the diffs' speed maps.
    fn driven_speed(&self) -> f32 {
        let live = self.driven_indices();
        live.iter().map(|&i| (self.spins[i] * self.radii[i]).abs()).sum::<f32>() / live.len().max(1) as f32
    }

    /// The wheels' predicted spins without drive: the tyres' reaction, rolling moments and brakes.
    /// A brake that alone would reverse a wheel holds it at rest instead, and a wheel at rest stays
    /// there while the brake can hold the other torques (static friction at the disc).
    fn predict_wheels(&self) -> Predicted {
        let mut wheels = Predicted { spins: [0.0; 4], brakes: [0.0; 4], others: [0.0; 4], held: [false; 4] };
        for i in 0..4 {
            let brake =
                wheel_brake_torque(i, self.pedals.brake, self.pedals.hand, self.brake_max[i], self.handbrake_rear);
            let other = -self.radii[i] * self.forward_forces[i] + self.rolling_moments[i];
            (wheels.brakes[i], wheels.others[i]) = (brake, other);
            let spin = self.spins[i];
            let brake_torque = if spin > 0.0 {
                -brake
            } else if spin < 0.0 {
                brake
            } else {
                -other.clamp(-brake, brake)
            };
            let mut next = spin + (other + brake_torque) / self.wheel_inertias[i] * self.dt;
            if spin != 0.0 && next * spin < 0.0 && other.abs() <= brake {
                next = 0.0;
            }
            wheels.held[i] = next == 0.0 && brake > 0.0 && other.abs() <= brake;
            wheels.spins[i] = next;
        }
        wheels
    }

    /// The clutch against the predicted slip (engine predicted less the gearbox input the
    /// predicted driven spins imply: [`Driveline::shaft_speed`] times the ratio), as the pure
    /// `clutch` function of slip, pedal, capacity and inertias; with the efficiency the shaft's
    /// torque takes. The output side's coefficient derives from that same shaft speed: a crank
    /// impulse puts `share_i x ratio x efficiency x impulse` on wheel `i`, and the shaft speed's
    /// weights are the shares over their live total, so the slip's change per unit impulse is
    /// ratio^2 x efficiency x sum(share_i^2 / inertia_i) / total_share; the shift's ramp scales
    /// the capacity given. The losses
    /// oppose the power's flow: driving, the wheels get the crank's torque times the efficiency; on
    /// the overrun (the wheels driving the engine) they must give the crank's torque over it, so the
    /// gears never pass the engine more power than the wheels gave (times it, the overrun made power).
    fn run_clutch(
        &self,
        gearing: Gearing,
        engine_pred: f32,
        shift_factor: f32,
        wheels: &Predicted,
    ) -> (ClutchOut, f32) {
        let d = self.d;
        let total_ratio = gearing.ratio;
        let mut efficiency = d.efficiency;
        let driven_indices = self.driven_indices();
        let total_share: f32 = self.shares.iter().sum();
        // With no wheel on the drive (none live, or none carrying a share: an extreme split whose
        // torqued axle is disconnected) the engine is free of them.
        let clutch_out = if !gearing.in_gear || driven_indices.is_empty() || total_share <= 0.0 {
            ClutchOut { torque: 0.0, locked: false }
        } else {
            let slip = engine_pred - d.shaft_speed(&wheels.spins) * total_ratio;
            // The engine faster than the gearbox input (positive slip, in any gear) drives the wheels.
            if slip < 0.0 && d.efficiency > 0.0 {
                efficiency = 1.0 / d.efficiency;
            }
            // A wheel the brake holds does not turn under the clutch's impulse (static friction at the disc: an
            // infinite inertia), so it adds nothing to the squared sum; its share stays in the total and in the
            // shaft speed. With every driven wheel held the clutch stops the engine.
            let squared = driven_indices
                .iter()
                .filter(|&&i| !wheels.held[i])
                .map(|&i| self.shares[i] * self.shares[i] / self.wheel_inertias[i])
                .sum::<f32>();
            let output_coeff = total_ratio * total_ratio * efficiency * squared / total_share;
            clutch(
                slip,
                self.control.clutch,
                d.clutch_capacity * d.fx.clutch * shift_factor,
                d.engine_inertia,
                output_coeff,
                self.dt,
            )
        };
        (clutch_out, efficiency)
    }

    /// The transmitted torque at the wheels (`shaft`), split by layout through the shares (open diffs
    /// split an axle's evenly), added to the predicted spins; returns each wheel's drive torque.
    fn add_drive(&self, shaft: f32, wheels: &mut Predicted) -> [f32; 4] {
        let drive = self.shares.map(|share| shaft * share);
        for (i, &wheel_drive) in drive.iter().enumerate() {
            if wheels.held[i] {
                // The brake holds the wheel at rest while it can take the drive with the other torques; past that it
                // slides, opposing the net torque with all it has.
                let net = wheels.others[i] + wheel_drive;
                let slide = (net.abs() - wheels.brakes[i]).max(0.0);
                wheels.spins[i] = net.signum() * slide / self.wheel_inertias[i] * self.dt;
            } else {
                wheels.spins[i] += wheel_drive / self.wheel_inertias[i] * self.dt;
            }
        }
        drive
    }

    /// The diffs' couplings, on the predicted spins: each passes torque from its faster output to its
    /// slower, never more than would equalise them this step (see the module doc). The centre diff
    /// couples the axles as nodes (their inertia-weighted mean speeds), after the axle diffs, so it
    /// shifts both wheels of an axle by the same speed and cannot reopen the axle's difference.
    fn couple_diffs(&self, spins_out: &mut [f32; 4], drive: &[f32; 4], shaft: f32) {
        let (d, dt, pedals) = (self.d, self.dt, self.pedals);
        let driven_speed = self.driven_speed();
        let front_driven = matches!(d.layout, Layout::Fwd | Layout::Awd);
        let rear_driven = matches!(d.layout, Layout::Rwd | Layout::Awd);
        // A side whose driveshaft is gone is not joined to the other through the differential.
        let shaft_gone = d.fx.shaft_gone;
        if front_driven && !(shaft_gone[0] || shaft_gone[1]) {
            couple_pair(
                spins_out,
                self.spins,
                self.wheel_inertias,
                0,
                1,
                d.diff(1),
                drive[0] + drive[1],
                pedals.throttle,
                pedals.brake,
                driven_speed,
                dt,
            );
        }
        if rear_driven && !(shaft_gone[2] || shaft_gone[3]) {
            couple_pair(
                spins_out,
                self.spins,
                self.wheel_inertias,
                2,
                3,
                d.diff(2),
                drive[2] + drive[3],
                pedals.throttle,
                pedals.brake,
                driven_speed,
                dt,
            );
        }
        // The centre diff, but while the handbrake is pulled to its release (NGP's test).
        let released = d.centre_release.is_some_and(|release| pedals.hand >= release);
        let axles_live = d.live().iter().any(|&w| w < 2) && d.live().iter().any(|&w| w >= 2);
        if matches!(d.layout, Layout::Awd) && !released && axles_live {
            couple_centre(
                spins_out,
                self.spins,
                self.wheel_inertias,
                d.diff(0),
                shaft,
                pedals.throttle,
                pedals.brake,
                driven_speed,
                dt,
                d.live_mask(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::diff::fixture as diff;
    use super::super::ShiftPhases;
    use super::*;
    use rbr_car_spec::parts::DiffKind;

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
            gearbox_out_inertia: 0.0,
            gear_ratios: vec![3.2, 2.1, 1.6, 1.3, 1.05, 0.85],
            reverse_ratio: 3.4,
            final_drive: 4.0,
            layout: Layout::Awd,
            rear_split: 0.5,
            diffs: [diff(DiffKind::Open, 0.0, 0.0), diff(DiffKind::Open, 0.0, 0.0), diff(DiffKind::Open, 0.0, 0.0)],
            centre_release: None,
            efficiency: 0.9,
            clutch_capacity: 640.0,
            shifts: [ShiftPhases { latency: 0.05, disengage: 0.08, engage: 0.12 }; 2],
            shift_rpms: Vec::new(),
            engine_params: params,
            fx: super::super::DriveFx::NONE,
        }
    }

    fn test_state(d: &Driveline, gear: i32, engine_speed: f32) -> DriveState {
        let mut s = DriveState::new(rbr_engine::model("curve", &d.engine_params).unwrap().unwrap(), d.peak_power());
        s.gear = gear;
        s.engine_speed = engine_speed;
        s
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

    #[test]
    fn braked_wheels_at_rest_stall_an_engaged_engine_and_stay_at_rest() {
        // First gear, clutch released, the brakes on at rest: the brakes hold the wheels against the idle hold's
        // torque through the clutch, so the engine stops (0, not a creep speed shared with the wheels) and the
        // wheels do not turn. Before, the drive was added after the brake's hold: the wheels turned a little each
        // step and the engine ran at the speed they shared (tens of rpm at 1/720 s).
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
                if (s.engine_speed - input).abs() <= defaults::CLUTCH_STICK_BAND_RAD_S {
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
        // A locked wheel under a tyre torque the brake can hold stays at rest every step (it used to
        // take one free step whenever its spin was exactly zero, chattering between 0 and a creep).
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
        // standing. Both were wrong with the plain mean and the linear share mean: the engine was
        // dragged toward the mean's speed at full capacity.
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
    fn a_car_with_no_torque_path_leaves_the_engine_free() {
        // All the torque split to the rear axle and both rear shafts gone: the live front wheels
        // carry no share, so no wheel takes drive and the clutch passes nothing (the engine loses
        // only its own braking this step, a fraction of a rad/s, not a capacity's worth).
        let mut d = test_driveline();
        d.rear_split = 1.0;
        d.fx.shaft_gone = [false, false, true, true];
        let mut s = test_state(&d, 1, 300.0);
        let spins = [20.0, 20.0, 99.0, 99.0];
        let out = s.step(
            &d,
            1.0 / 720.0,
            &CarControl::default(),
            &spins,
            &[1.0; 4],
            &[0.0; 4],
            &[0.0; 4],
            &[0.31; 4],
            &[0.0; 4],
            0.0,
            6.2,
        );
        assert_eq!(s.clutch_torque, 0.0);
        assert_eq!(out, spins);
        assert!(s.engine_speed > 299.0, "engine {} dragged by a drive that reaches no wheel", s.engine_speed);
    }
}
