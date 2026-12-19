//! `--ffb-surface W` (ours, a trial; `notes/ngp.md` "Force feedback"): the road's texture added to the force from the
//! tyres. Two parts, each through its own band, share one soft limit: NGP's own front-wheel torque parts about the
//! steering axis (their braking, drive and vertical forces, `steer_parts`), which carry the ground's roughness down to
//! what the physics mesh resolves, at [`LOW_HZ`]-[`HIGH_HZ`] (above it NGP's torque carries contact buzz, not road),
//! and a synthetic road profile below the mesh's resolution, which the mesh cannot carry, at [`LOW_HZ`]-
//! [`GRAIN_HIGH_HZ`]: the force reaches the wheel every physics step (720 a second), so the fine grain gets through. The
//! mesh already holds the long waves (its median triangle edge is 2.5 m on track-11_O, 41_M and 54_E, measured
//! in-repo), so the synthetic profile holds only wavelengths under 2 m and the mesh's own bumps are not doubled.
//! Its spectrum follows ISO 8608: displacement PSD `G_d(n) = G_d(n0) (n/n0)^-2`, `n0 = 0.1` cycles/m. Reads the memory,
//! never writes it.

use std::cell::Cell;

use rbr_physics::step::read;
use rbr_physics::wheel::layout::SteerTorque;

use crate::steer_parts::{parts, steps, vertical_lever};

/// The band's edges, Hz: below the lower the pull, above the higher the buzz of NGP's own torque.
const LOW_HZ: f32 = 5.0;
const HIGH_HZ: f32 = 30.0;

/// The synthetic grain's upper edge, Hz (ours: the step records carry the force 720 times a second, so 150 Hz is well
/// under their Nyquist; past it a wheel's motor and belt pass little, and the patch has averaged the road's grain out).
const GRAIN_HIGH_HZ: f32 = 150.0;

/// The soft limit, times the car's sensitivity `S` (NGP's torque's p90 is about 0.36 `S` on the recorded drives).
const LIMIT: f32 = 0.3;

pub use rerbr_car_contract::road::{elevation, roughness};

/// The vertical force change (N) a road elevation `z` (m) works on the tyre of vertical stiffness `stiffness` (N/m)
/// carrying `load` (N): the stiffness times the elevation, bounded so the wheel cannot pull below zero load.
pub fn force_change(stiffness: f32, z: f32, load: f32) -> f32 {
    (stiffness * z).max(-load)
}

/// One band-pass: a one-pole low-pass, then a one-pole high-pass.
#[derive(Clone, Copy, Default)]
struct Band {
    low: f32,
    high: f32,
}

impl Band {
    /// Steps the band by `x` with the low-pass and high-pass coefficients `low` and `high`; returns its output.
    fn step(&mut self, x: f32, low: f32, high: f32) -> f32 {
        let last = self.low;
        self.low += (x - self.low) * low;
        self.high = high * (self.high + self.low - last);
        self.high
    }
}

/// The one-pole coefficients of the band `lo_hz`-`hi_hz` at steps of `dt` s: (low-pass, high-pass).
fn coefficients(lo_hz: f32, hi_hz: f32, dt: f32) -> (f32, f32) {
    let pole = |hz: f32| 1.0 / (2.0 * std::f32::consts::PI * hz);
    (dt / (pole(hi_hz) + dt), pole(lo_hz) / (pole(lo_hz) + dt))
}

/// The texture's filters, NGP's part's and the grain's, and its value, in the units of NGP's torque.
#[derive(Clone, Copy, Default)]
struct State {
    mesh: Band,
    grain: Band,
    value: f32,
    /// The car's travelled distance (m) the synthetic profile has reached: advanced by the forward speed each step,
    /// so the profile is a function of the distance and the temporal frequency follows speed by itself (`f = v n`).
    distance: f64,
}

/// What the texture reads of a car each step, besides its torque parts: its sensitivity `S` (the soft limit's
/// scale) and its forward speed (m/s, the synthetic profile's distance).
#[derive(Clone, Copy)]
pub struct CarInputs {
    pub max_torque: f32,
    pub forward_speed: f32,
}

impl From<read::FfbInputs> for CarInputs {
    fn from(i: read::FfbInputs) -> Self {
        CarInputs { max_torque: i.max_torque, forward_speed: i.forward_speed }
    }
}

/// One step's input from either car, in the units of NGP's torque: the front wheels' braking, drive and vertical
/// forces about their steering axes (`mesh`: the ground's roughness as far as the physics mesh resolves it), and the
/// synthetic profile's vertical force changes about the same axes at a travelled distance (m).
pub struct Step<'a> {
    pub mesh: f32,
    pub synthetic: &'a dyn Fn(f64) -> f32,
}

/// The texture at a weight, folded a step at a time.
pub struct Texture {
    weight: f32,
    state: Cell<State>,
}

impl Texture {
    pub fn new(weight: f32) -> Self {
        Texture { weight, state: Cell::new(State::default()) }
    }

    /// Folds the adds `torques` kept since the last call, each step of `dt` s, on the car in `runner`.
    pub fn fold(&self, runner: &rbr_physics::step::runner::Runner, torques: &[SteerTorque], dt: f32) {
        let inputs = read::ffb_inputs(runner);
        let (rack, car) = (inputs.rack_ratio, CarInputs::from(inputs));
        for step in steps(torques) {
            let sum: f64 = step.iter().filter_map(parts).map(|p| p.longitudinal + p.vertical).sum();
            let synthetic = |s: f64| step.iter().filter_map(|torque| synthetic_wheel(runner, torque, s)).sum::<f64>();
            self.step(Step { mesh: rack * sum as f32, synthetic: &|s| rack * synthetic(s) as f32 }, car, dt);
        }
    }

    /// Folds one step of `dt` s: the car's `input` (NGP's adds through [`Texture::fold`], our physical car's
    /// own), at the soft limit and forward speed of `car`.
    pub fn step(&self, input: Step, car: CarInputs, dt: f32) {
        let limit = LIMIT * car.max_torque;
        let (mesh_low, mesh_high) = coefficients(LOW_HZ, HIGH_HZ, dt);
        let (grain_low, grain_high) = coefficients(LOW_HZ, GRAIN_HIGH_HZ, dt);
        let mut s = self.state.get();
        s.distance += f64::from(car.forward_speed) * f64::from(dt);
        let texture = s.mesh.step(input.mesh, mesh_low, mesh_high)
            + s.grain.step((input.synthetic)(s.distance), grain_low, grain_high);
        s.value = limit * (texture / limit).tanh();
        self.state.set(s);
    }

    /// Back to the stage start: no travelled distance, the filter at rest.
    pub fn reset(&self) {
        self.state.set(State::default());
    }

    /// The texture's torque, in the units of NGP's.
    pub fn torque(&self) -> f32 {
        self.weight * self.state.get().value
    }
}

/// The synthetic profile's torque add for one steered wheel's `torque` at travelled distance `s`: the elevation at
/// the wheel's roughness ([`read::synthetic_inputs`]) through the tyre's vertical stiffness (bounded by its load),
/// through the same lever the physics vertical part uses (the steering axis's inclination) -- the two front wheels'
/// difference is the net torque. None for a wheel off the ground, or without a stiffness or a load to work on.
fn synthetic_wheel(runner: &rbr_physics::step::runner::Runner, torque: &SteerTorque, s: f64) -> Option<f64> {
    if !torque.on_ground {
        return None;
    }
    let lever = vertical_lever(torque)?;
    let (stiffness, load, classes, blend, soil) = read::synthetic_inputs(runner, torque.wheel)?;
    if stiffness.is_nan() || load.is_nan() || stiffness <= 0.0 || load <= 0.0 {
        return None;
    }
    let g0 = roughness(classes, blend, soil);
    let change = force_change(stiffness, elevation(g0, s, torque.wheel as usize), load);
    Some(lever * f64::from(change))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The peak output of a band (`lo_hz`-`hi_hz`) over the second half of 10 s of `input`, at the game's step.
    fn band_gain(lo_hz: f32, hi_hz: f32, input: &dyn Fn(f32) -> f32) -> f32 {
        let dt = 1.0 / 720.0;
        let (low, high) = coefficients(lo_hz, hi_hz, dt);
        let (mut band, mut peak) = (Band::default(), 0.0f32);
        for k in 0..7200 {
            let y = band.step(input(k as f32 * dt), low, high);
            if k > 3600 {
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    fn wave(hz: f32) -> impl Fn(f32) -> f32 {
        move |t: f32| (2.0 * std::f32::consts::PI * hz * t).sin()
    }

    /// A car's own parts through [`Texture::step`] (our physical car's, no NGP memory): a 15 Hz wave comes out at the
    /// weight, within the soft limit; a steady pull (a cornering load) does not.
    #[test]
    fn a_steps_parts_give_the_texture_at_the_weight_and_hold_the_pull_out() {
        let dt = 1.0 / 720.0;
        let car = CarInputs { max_torque: 100.0, forward_speed: 20.0 };
        let run = |weight: f32, input: &dyn Fn(f32) -> f32| {
            let texture = Texture::new(weight);
            let mut peak = 0.0f32;
            for k in 0..7200 {
                let mesh = input(k as f32 * dt);
                texture.step(Step { mesh, synthetic: &|_| 0.0 }, car, dt);
                if k > 3600 {
                    peak = peak.max(texture.torque().abs());
                }
            }
            peak
        };
        let (one, two) = (run(1.0, &wave(15.0)), run(2.0, &wave(15.0)));
        assert!(one > 0.5 && one < LIMIT * car.max_torque, "{one}");
        assert!((two / one - 2.0).abs() < 1e-4, "{one} {two}");
        assert!(run(1.0, &|_| 5.0) < 0.1);
        // The synthetic profile alone reaches the output too, and follows the distance the speed covers.
        let grain = Texture::new(1.0);
        for _ in 0..3600 {
            grain.step(Step { mesh: 0.0, synthetic: &|s| 3.0 * (s as f32 * 6.0).sin() }, car, dt);
        }
        assert!(grain.torque().abs() > 0.0);
    }

    /// NGP's part's band passes a 15 Hz wave about whole, and holds a steady input (the pull) and a 120 Hz one down.
    #[test]
    fn the_mesh_band_keeps_the_texture_and_drops_the_pull_and_the_buzz() {
        let gain = |input: &dyn Fn(f32) -> f32| band_gain(LOW_HZ, HIGH_HZ, input);
        assert!(gain(&wave(15.0)) > 0.7, "{}", gain(&wave(15.0)));
        assert!(gain(&|_| 1.0) < 0.01, "{}", gain(&|_| 1.0));
        assert!(gain(&wave(120.0)) < 0.3, "{}", gain(&wave(120.0)));
    }

    /// The grain's band passes 15 Hz about whole and 100 Hz at 0.7 (one pole at 150 Hz, stepped 720 times a second),
    /// where NGP's part's band passes under 0.3, and still holds the pull down.
    #[test]
    fn the_grain_band_keeps_the_fine_grain() {
        let gain = |input: &dyn Fn(f32) -> f32| band_gain(LOW_HZ, GRAIN_HIGH_HZ, input);
        assert!(gain(&wave(15.0)) > 0.9, "{}", gain(&wave(15.0)));
        assert!(gain(&wave(100.0)) > 0.65, "{}", gain(&wave(100.0)));
        assert!(gain(&|_| 1.0) < 0.01, "{}", gain(&|_| 1.0));
    }

    /// The vertical force change is the stiffness times the elevation, bounded so the wheel cannot pull below zero
    /// load.
    #[test]
    fn the_force_change_is_bounded_by_the_load() {
        let close = |got: f32, want: f32| assert!((got - want).abs() < 1e-3, "{got} against {want}");
        close(force_change(250000.0, 0.004, 4000.0), 1000.0);
        close(force_change(250000.0, -0.004, 4000.0), -1000.0);
        close(force_change(250000.0, -0.04, 4000.0), -4000.0);
        close(force_change(250000.0, -0.04, 0.0), 0.0);
    }
}
