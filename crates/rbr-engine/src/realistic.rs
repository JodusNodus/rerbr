//! The `realistic` model: the calibrated mean-value engine behind the [`Model`] interface (`notes/engine-model.md`).

use crate::calibrate::Calibration;
use crate::ecu::LaunchControl;
use crate::engine::{self, Out, Spec, State, Step};
use crate::{Inputs, Model, Params, Telemetry};
use std::sync::{Mutex, PoisonError};

/// One car's engine and its state.
#[derive(Clone, Debug)]
pub struct Realistic {
    spec: Spec,
    calibration: Calibration,
    state: State,
    last: Out,
}

/// The calibrations of this process by their params, newest last: a calibration is a pure function of its params and
/// takes up to a couple of seconds on a turbo (3.8 million engine steps on the Fiesta Rally2), so a car built again
/// (the setup page's figures, the closeness tests' scenarios) takes the earlier one, bit for bit.
static CALIBRATED: Mutex<Vec<(Params, (Spec, Calibration))>> = Mutex::new(Vec::new());
/// The most calibrations kept.
const KEPT: usize = 64;

fn calibrated(params: &Params) -> (Spec, Calibration) {
    let kept = || CALIBRATED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, done)) = kept().iter().find(|(p, _)| p == params) {
        return done.clone();
    }
    let done = crate::cache::calibrated_on_disk(params);
    let mut cache = kept();
    if cache.len() >= KEPT {
        cache.remove(0);
    }
    cache.push((params.clone(), done.clone()));
    done
}

impl Realistic {
    /// Calibrates the engine for `params` (up to a couple of seconds on a turbo, once per process and params) and starts
    /// it at rest in the reference air.
    pub fn new(params: &Params) -> Self {
        Self::from_calibrated(calibrated(params))
    }

    pub(crate) fn from_calibrated((spec, calibration): (Spec, Calibration)) -> Self {
        Self { spec, calibration, state: State::new(), last: Out::default() }
    }

    pub fn calibration(&self) -> &Calibration {
        &self.calibration
    }

    pub fn spec(&self) -> &Spec {
        &self.spec
    }

    /// The engine's constants, to change for a comparison (anti-lag off and the like).
    pub fn spec_mut(&mut self) -> &mut Spec {
        &mut self.spec
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// The last step's torque and its parts.
    pub fn out(&self) -> &Out {
        &self.last
    }
}

impl Model for Realistic {
    fn torque(&mut self, input: &Inputs) -> f32 {
        self.last = engine::step(&self.spec, &mut self.state, &Step::from_inputs(input));
        self.last.torque as f32
    }

    fn breakaway(&self) -> f32 {
        self.spec.geometry.breakaway() as f32
    }

    fn restart(&mut self) {
        self.state = State::new();
        self.last = Out::default();
    }

    fn set_launch_armed(&mut self, armed: bool) {
        self.state.launch = if armed && self.spec.has_anti_lag() { LaunchControl::armed() } else { Default::default() };
    }

    fn telemetry(&self) -> Telemetry {
        let s = &self.state;
        Telemetry {
            manifold_pressure: s.p_im as f32,
            boost_pressure: s.p_boost as f32,
            turbo_speed: s.omega_t as f32,
            plate: s.plate as f32,
            cut: self.last.cut as f32,
            anti_lag: self.last.anti_lag,
            launch: s.launch.mode,
            blow_off: self.last.blow_off as f32,
            air_pressure: self.last.p_a as f32,
            fuel_power: (self.last.w_fuel * crate::gas::LHV) as f32,
        }
    }
}
