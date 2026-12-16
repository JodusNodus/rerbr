use crate::car_body::store::CarStore;
use crate::wheel::layout::{slot as wheel_slot, surface_classes_typed, SteerTorque, WheelStore, TYRE_SCRATCH};

use super::{state, State};
use crate::step::runner::Runner;

/// Force-feedback inputs for the car after the step: the rack ratio, the sensitivity, whether the output is muted
/// and the override timer, plus the forward speed. Plain values for the wheel-force curve and the texture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FfbInputs {
    pub rack_ratio: f32,
    pub max_torque: f32,
    pub muted: bool,
    pub override_timer: f32,
    pub forward_speed: f32,
}

/// [`FfbInputs`] for the car after the step.
pub fn ffb_inputs(runner: &Runner) -> FfbInputs {
    state(runner, |s| {
        s.car(|view, car| FfbInputs {
            rack_ratio: view.steering_rack_ratio(car),
            max_torque: view.max_ff_torque(car),
            muted: view.ffb_muted(car),
            override_timer: view.override_timer(car),
            forward_speed: view.forward_speed(car),
        })
    })
}

/// The steering torque from the front tyres with the mechanical trail `trail` (m), in the units of the car's
/// filtered torque: the aligning moment plus the trail times the lateral force, about the contact normal, through
/// the steering gain and the rack ratio, faded below 1 m/s.
pub fn tyre_torque(runner: &Runner, trail: f32) -> f32 {
    const ROLLING_SPEED: f32 = 1.0;
    state(runner, |s| {
        let [left, right, ..] = s.wheels();
        let fronts = [left, right].map(|wheel| (wheel, s.tyre(wheel).scratch));
        let rack = s.car(|view, car| view.steering_rack_ratio(car));
        let view = s.wheel_view();
        let sum: f32 = fronts
            .into_iter()
            .filter(|(wheel, _)| view.get(*wheel, wheel_slot::on_ground) != 0)
            .map(|(wheel, tyre)| {
                let rolling = (tyre.contact_velocity[1] / ROLLING_SPEED).clamp(-1.0, 1.0);
                let moment = rolling * (tyre.pneumatic_trail + trail) * tyre.lateral_force;
                moment
                    * tyre.contact_frame.normal.z
                    * (view.get(wheel, wheel_slot::inv_arm) * view.get(wheel, wheel_slot::inv_rack)).abs()
            })
            .sum();
        -rack.abs() * sum
    })
}

/// The tyre of the wheel at index `wheel` for the caster trail: its effective radius (m) and its contact's
/// longitudinal velocity (m/s, for the low-speed fade). `None` for a wheel not built.
fn caster_tyre(s: &State, wheel: u32) -> Option<(f32, f32)> {
    let wheel = s.wheel(wheel);
    (wheel != 0).then(|| {
        let tyre = s.tyre(wheel);
        (tyre.state.effective_radius, tyre.scratch.contact_velocity[1])
    })
}

/// A steered wheel's tyre for the caster trail: its effective radius (m) and its contact's longitudinal velocity
/// (m/s). `None` for a wheel not built.
pub fn steered_wheel_tyre(runner: &Runner, wheel: u32) -> Option<(f32, f32)> {
    state(runner, |s| caster_tyre(s, wheel))
}

/// [`steered_wheel_tyre`] for each entry of `step` (the frame's last step), in order, with the rack ratio that puts
/// their sum in NGP's torque units.
pub fn caster_inputs(runner: &Runner, step: &[SteerTorque]) -> (Vec<Option<(f32, f32)>>, f32) {
    state(runner, |s| {
        let tyres = step.iter().map(|torque| caster_tyre(s, torque.wheel)).collect();
        (tyres, s.car(|view, car| view.steering_rack_ratio(car)))
    })
}

/// The steering's rack target after the step (`CCar`'s steering target cell, m): positive steers right.
pub fn steer_rack(runner: &Runner) -> f32 {
    state(runner, |s| s.car(|view, car| view.steer_target(car)))
}

/// The force the wheel gets, in [-1, 1] before the player's settings: `torque` through NGP's curve at the car's
/// sensitivity, 0 while muted or the override timer runs.
pub fn ffb_force(runner: &Runner, torque: f32) -> f32 {
    state(runner, |s| {
        s.car(|view, car| {
            let torque = if view.override_timer(car) > 0.0 { 0.0 } else { torque };
            crate::car_body::ffb_curve::curve(torque, view.ffb_muted(car), view.max_ff_torque(car))
        })
    })
}

/// A wheel's tyre for the synthetic road profile: its vertical stiffness (N/m) and normal load (N) to work the
/// elevation through, and the surface blend for its roughness: the two classes and the second's weight, plus the
/// loose soil's thickness (m). `None` for a wheel not built.
pub type SyntheticInput = Option<(f32, f32, [u32; 2], f32, f32)>;

fn synthetic(s: &State, wheel: u32) -> SyntheticInput {
    let wheel = s.wheel(wheel);
    (wheel != 0).then(|| {
        let tyre = s.tyre(wheel);
        let (classes, blend) = surface_classes_typed(
            s.held.map(|t| &t.car.wheels),
            s.held.map(|t| &*t.stage_blocks),
            &s.consts,
            wheel + TYRE_SCRATCH,
        );
        (tyre.state.vertical_stiffness, tyre.scratch.normal_force, classes, blend, tyre.scratch.soil_thickness)
    })
}

/// The [`SyntheticInput`] of the wheel at index `wheel`; batch callers use [`synthetic_batch`].
pub fn synthetic_inputs(runner: &Runner, wheel: u32) -> SyntheticInput {
    state(runner, |s| synthetic(s, wheel))
}

/// [`synthetic_inputs`] for the wheels of `torques` (their `wheel` fields), in order.
pub fn synthetic_batch(runner: &Runner, torques: &[SteerTorque]) -> Vec<SyntheticInput> {
    state(runner, |s| torques.iter().map(|torque| synthetic(s, torque.wheel)).collect())
}

/// The car's filtered steering torque value after the step (for the autopilot trace).
pub fn ffb_torque_value(runner: &Runner) -> f32 {
    state(runner, |s| s.car(|view, car| view.ffb_torque(car).value))
}

/// NGP's steering force after the frame.
pub fn ngp_wheel_force(runner: &Runner) -> f32 {
    state(runner, |s| s.car(crate::car_body::steering_ffb::force))
}

/// The steering record's force after the step (NGP's).
pub fn picture_steering_force(runner: &Runner) -> f32 {
    ngp_wheel_force(runner)
}

/// A wheel's steer-breakdown inputs: its scratch with the surface classes
/// and blend, or `None` when the wheel is missing or not on the ground.
/// Plain values, no addresses.
pub struct SteerWheel {
    pub scratch: crate::tyre::layout::Scratch,
    pub classes: [u32; 2],
    pub blend: f32,
}

/// The steer breakdown's inputs: the rack, sensitivity, speed, yaw, torque
/// sum and forward speed, with each wheel's steer inputs.
pub struct SteerState {
    pub rack_ratio: f32,
    pub sensitivity: f32,
    pub speed: f32,
    pub yaw: f32,
    pub sum: f32,
    pub forward: f32,
    pub wheels: [Option<SteerWheel>; 4],
}

/// The steer breakdown's inputs.
pub fn steer_state(runner: &Runner) -> SteerState {
    state(runner, |s| {
        let wheels = s.wheels().map(|wheel| {
            if wheel == 0 || s.wheel_view().get(wheel, wheel_slot::on_ground) == 0 {
                return None;
            }
            let (classes, blend) = surface_classes_typed(
                s.held.map(|t| &t.car.wheels),
                s.held.map(|t| &*t.stage_blocks),
                &s.consts,
                wheel + TYRE_SCRATCH,
            );
            Some(SteerWheel { scratch: s.tyre(wheel).scratch, classes, blend })
        });
        s.car(|view, car| SteerState {
            rack_ratio: view.steering_rack_ratio(car),
            sensitivity: view.max_ff_torque(car),
            speed: view.speed(car),
            yaw: view.angular_velocity(car).z,
            sum: view.steer_torque_sum(car).value,
            forward: view.forward_speed(car),
            wheels,
        })
    })
}
