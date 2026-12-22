//! NGP's car fed into the force-feedback models of `rbr-ffb` (`notes/ngp.md` "Force feedback"): its steering
//! torque adds split by cause ([`steer_parts`]), the torque from its front tyres read after the step (`--ffb-tyres`)
//! and the road's texture folded from its adds (`--ffb-surface`). Reads the runner, never writes it.

pub mod steer_parts;

use std::cell::Cell;

use rbr_ffb::surface_ffb::{self, CarInputs, Step, Texture};
use rbr_physics::step::read;
use rbr_physics::step::runner::Runner;
use rbr_physics::wheel::layout::SteerTorque;

use steer_parts::{parts, steps, vertical_lever};

/// The steering torque from the front tyres with the mechanical trail `trail` (m), in the units of the car's
/// filtered torque. Same value as before ([`read::tyre_torque`]): the
/// aligning moment plus the trail times the lateral force, about the contact
/// normal, through the steering gain and the rack ratio, faded below 1 m/s.
pub fn torque(runner: &Runner, trail: f32) -> f32 {
    read::tyre_torque(runner, trail)
}

/// The steering torque from the front tyres with each wheel's own mechanical trail (`--ffb-tyres`), the adds of the
/// step `step` (the frame's last): [`torque`]'s pneumatic trail's moment, plus each front wheel's lateral force about
/// its steering axis at the contact one effective radius under the hub (`steer_parts::caster`: the caster trail that
/// the axis, the strut's travel and the steering angle give at the step), faded below [`ROLLING_SPEED`] as [`torque`]
/// is. NGP's cars' trail over the r40 circle: median 24 mm, 15-43 mm by car, about 2 times within one (`notes/ngp.md`).
pub fn geometry_torque(runner: &Runner, step: &[SteerTorque]) -> f32 {
    torque(runner, 0.0) + caster(runner, step)
}

/// [`geometry_torque`]'s mechanical trail part, in its units: each wheel's
/// lateral force about its steering axis ([`read::caster_inputs`] for the
/// radius and the fade, `steer_parts::caster` for the lever).
fn caster(runner: &Runner, step: &[SteerTorque]) -> f32 {
    const ROLLING_SPEED: f32 = 1.0;
    let (inputs, rack) = read::caster_inputs(runner, step);
    let sum: f64 = step
        .iter()
        .zip(inputs)
        .filter_map(|(t, input)| {
            let (radius, long) = input?;
            let moment = steer_parts::caster(t, f64::from(radius))?;
            Some(f64::from((long / ROLLING_SPEED).abs().min(1.0)) * moment)
        })
        .sum();
    rack * sum as f32
}

/// [`geometry_torque`] over a frame's kept adds: the caster part is kept from the last frame that stepped, as the
/// force is read twice a frame and the adds taken once.
#[derive(Default)]
pub struct Levers {
    caster: Cell<f32>,
}

impl Levers {
    /// Takes the caster part from the last step of `torques` (none: kept).
    pub fn fold(&self, runner: &Runner, torques: &[SteerTorque]) {
        if let Some(step) = steps(torques).last() {
            self.caster.set(caster(runner, step));
        }
    }

    pub fn torque(&self, runner: &Runner) -> f32 {
        torque(runner, 0.0) + self.caster.get()
    }
}

/// The force the wheel gets, in [-1, 1] before the player's settings:
/// `torque` through NGP's curve ([`read::ffb_force`]), 0 while muted or the
/// override timer runs.
pub fn force(runner: &Runner, torque: f32) -> f32 {
    read::ffb_force(runner, torque)
}

/// What the texture reads of NGP's car: its sensitivity and forward speed.
fn car_inputs(i: &read::FfbInputs) -> CarInputs {
    CarInputs { max_torque: i.max_torque, forward_speed: i.forward_speed }
}

/// Folds into `texture` the adds `torques` kept since the last call, each step of `dt` s, on the car in `runner`.
pub fn fold_texture(texture: &Texture, runner: &Runner, torques: &[SteerTorque], dt: f32) {
    let inputs = read::ffb_inputs(runner);
    let (rack, car) = (inputs.rack_ratio, car_inputs(&inputs));
    for step in steps(torques) {
        let sum: f64 = step.iter().filter_map(parts).map(|p| p.longitudinal + p.vertical).sum();
        let synthetic = |s: f64| step.iter().filter_map(|torque| synthetic_wheel(runner, torque, s)).sum::<f64>();
        texture.step(Step { mesh: rack * sum as f32, synthetic: &|s| rack * synthetic(s) as f32 }, car, dt);
    }
}

/// The synthetic profile's torque add for one steered wheel's `torque` at travelled distance `s`: the elevation at
/// the wheel's roughness ([`read::synthetic_inputs`]) through the tyre's vertical stiffness (bounded by its load),
/// through the same lever the physics vertical part uses (the steering axis's inclination) -- the two front wheels'
/// difference is the net torque. None for a wheel off the ground, or without a stiffness or a load to work on.
fn synthetic_wheel(runner: &Runner, torque: &SteerTorque, s: f64) -> Option<f64> {
    if !torque.on_ground {
        return None;
    }
    let lever = vertical_lever(torque)?;
    let (stiffness, load, classes, blend, soil) = read::synthetic_inputs(runner, torque.wheel)?;
    if stiffness.is_nan() || load.is_nan() || stiffness <= 0.0 || load <= 0.0 {
        return None;
    }
    let g0 = surface_ffb::roughness(classes, blend, soil);
    let change = surface_ffb::force_change(stiffness, surface_ffb::elevation(g0, s, torque.wheel as usize), load);
    Some(lever * f64::from(change))
}
