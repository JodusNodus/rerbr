//! Engine models (ours, experimental): a model gives the net crank torque in place of NGP's torque formula
//! (`rbr_physics::engine_driveline::engine_output::torque`) in NGP's engine wrapper (`rbr_step::engine_driveline::engine_output`). [`model`] builds one by
//! name for a car's [`Params`]; the host builds a fresh one at each start, and steps it once per physics step with
//! that step's [`Inputs`].

pub mod bench;
pub mod cache;
pub mod calibrate;
pub mod class;
pub mod curve;
pub mod curve_model;
pub mod ecu;
pub mod engine;
pub mod friction;
pub mod gas;
pub mod realistic;
pub mod runner;
pub mod samples;
pub mod solve;
pub mod turbo;

pub use cache::{set_calibration_cache, CALIBRATION_VERSION};
pub use ecu::Launch;

/// The car's engine in physical units, as NGP holds it after its car init, and what the car's metadata tells.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Params {
    /// The full-throttle torque curve's knots: engine speed (rad/s) and torque as a fraction of [`Self::max_torque`]
    /// (`Tq_xx_RPM_NGP`, `Tq_xx_NGP`: the first and those with a positive value, without repeated speeds).
    pub torque_knots: Vec<(f32, f32)>,
    /// `MaxTorque_NGP`, N·m.
    pub max_torque: f32,
    /// The control unit's `RPMLimit`, rad/s.
    pub rev_limit: f32,
    /// `IdleRPM_NGP`, rad/s.
    pub idle_speed: f32,
    /// `BrakeCoefficient_NGP`, a fraction of [`Self::max_torque`]: NGP's closed-throttle braking at the rev limit.
    pub brake_coefficient: f32,
    /// `EngineType_NGP` bit 0.
    pub turbo: bool,
    /// `CylinderVolume_NGP`, m³: a quarter of the displacement on every car, whatever its cylinder count.
    pub cylinder_volume: f32,
    /// `InletPipeArea_NGP`, m²: the throttle's total area.
    pub inlet_area: f32,
    /// Explicit cable linkage for a common plenum. Its bores take precedence over the inlet estimate.
    pub cable_throttle: Option<gas::CableThrottle>,
    /// The bore (m) of a cable-operated butterfly on each cylinder's own runner, on a naturally aspirated engine. It takes
    /// precedence over the class's layout and the inlet estimate.
    pub runner_throttle_bore: Option<f64>,
    /// The bore (m) of one motor-driven butterfly before a common plenum. It takes precedence as the runners' does.
    pub electronic_throttle_bore: Option<f64>,
    /// `TorqueCut_NGP`: the share of torque NGP keeps during the control unit's shift cooldown.
    pub torque_cut: f32,
    /// What the crank accelerates in neutral (`EngineInertia` + `GearBoxInertiaIn`), kg·m².
    pub inertia: f32,
    /// The car's identity and metadata.
    pub car: Car,
}

/// The car's identity and metadata (RallySimFans' `cars.json` and `cars_data.json`), when the car has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Car {
    /// The car's folder: the RSF pack's (`Ford_Fiesta_Rally2_ngp7`), else the slot's.
    pub folder: String,
    /// The RSF base group's name (`cargroups.json`), e.g. `Group A8`, `Rally 2`, `WRC 2.0`.
    pub group: Option<String>,
    /// The car's year (`cars_data.json` `year`).
    pub year: Option<u32>,
    /// What holds its idle, where the car's own data say; else [`class::classify`]'s rule.
    pub idle: Option<class::Idle>,
    /// Its cylinders, geometric compression ratio and turbocharger's fittings, likewise.
    pub cylinders: Option<u32>,
    pub compression: Option<f64>,
    pub turbocharger: Option<class::Turbocharger>,
}

/// One physics step's inputs, as NGP's engine wrapper reads them while the engine runs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inputs {
    /// The step, s (1/720).
    pub dt: f32,
    /// The crank's angular speed, rad/s; negative turned backwards, which no engine fires at.
    pub speed: f32,
    /// The wheels' rim speeds (|ωR|), m/s; the start mode's signal.
    pub wheels: [f32; 4],
    /// The car's speed along its forward direction, m/s; the start mode's signal.
    pub body_speed: f32,
    /// The throttle the control unit passes on (engine +0x20), 0..=1: the pedal, or the control unit's blip or cut.
    pub throttle: f32,
    /// The control unit's shift cooldown is running (NGP scales its torque by [`Params::torque_cut`] then).
    pub shift_cut: bool,
    /// NGP's damage factor, 1 for an intact engine.
    pub damage: f32,
    /// The air at the car: pressure (Pa) and temperature (K).
    pub pressure: f32,
    pub temperature: f32,
    /// The 1.02 engine sim's friction torque (state +0x270, N·m): oil starvation, overheating, damage.
    pub friction: f32,
    /// NGP's stall history: no speed above its stall speed within its 0.15 s ring, and below it now.
    pub stalled: bool,
    /// The 1.02 engine sim's engine temperature (state +0x23c), K.
    pub engine_temperature: f32,
}

/// What a model shows of itself after a step, for curves, checks and presentation (sound, gauges). Never read back
/// into the physics.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Telemetry {
    /// Intake manifold pressure, Pa.
    pub manifold_pressure: f32,
    /// Boost (charge pipe) pressure before the throttle, Pa; the air's pressure without a turbo.
    pub boost_pressure: f32,
    /// Turbo shaft speed, rad/s; 0 without a turbo.
    pub turbo_speed: f32,
    /// Throttle plate lift, 0..=1. For a staged body, the lift giving the same total opening.
    pub plate: f32,
    /// The share of firing events cut this step (limiter, shift, overrun, anti-lag), 0..=1.
    pub cut: f32,
    /// Anti-lag is running.
    pub anti_lag: bool,
    /// The launch control's state, including arming between steps.
    pub launch: Launch,
    /// The blow-off valve's opening, 0..=1 (0 without a turbo): what vents the boost pipe while the throttle is shut.
    pub blow_off: f32,
    /// The air's pressure at the car, Pa (the step's [`Inputs::pressure`]); 0 before the first step.
    pub air_pressure: f32,
    /// The injected fuel's energy flow, W (fuel flow x lower heating value; 0 under a fuel cut and for a model without
    /// fuel). Of it the share [`Telemetry::cut`] does not fire in the cylinders.
    pub fuel_power: f32,
}

/// An engine model: one per car and run.
pub trait Model: Send {
    /// This step's net crank torque, N·m, positive driving the crank: indicated torque less friction and pumping,
    /// what the drivetrain takes whole (NGP's own formula goes through its wrapper's /1.05).
    fn torque(&mut self, input: &Inputs) -> f32;

    /// The most torque the engine holds against while it stands dead, N·m: what turns it over, its friction at rest and
    /// a cylinder's compression.
    fn breakaway(&self) -> f32;

    /// Back to a new model's state, keeping what it built for the car: the stage's restart.
    fn restart(&mut self);

    /// Arm launch control for one standing start, or clear it. Driving off ends it (`ecu::LaunchControl`).
    fn set_launch_armed(&mut self, _armed: bool) {}

    /// The current state, including launch control armed between steps.
    fn telemetry(&self) -> Telemetry {
        Telemetry::default()
    }
}

/// The names [`model`] takes; `ngp` is NGP's own formula, `curve` the plain torque-curve engine.
pub const NAMES: [&str; 3] = ["ngp", "curve", "realistic"];

/// The engine model `name` for a car with these params: `None` for `ngp` (NGP's formula runs as it is).
pub fn model(name: &str, params: &Params) -> Result<Option<Box<dyn Model>>, String> {
    match name {
        "ngp" => Ok(None),
        "curve" => Ok(Some(Box::new(curve_model::CurveModel::new(params)))),
        "realistic" => Ok(Some(Box::new(realistic::Realistic::new(params)))),
        _ => Err(format!("engine model {name}: one of {}", NAMES.join(", "))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_pick_their_models() {
        let params = Params::default();
        assert!(model("ngp", &params).unwrap().is_none());
        assert!(model("curve", &params).unwrap().is_some());
        assert_eq!(model("fast", &params).err().unwrap(), "engine model fast: one of ngp, curve, realistic");
    }
}
