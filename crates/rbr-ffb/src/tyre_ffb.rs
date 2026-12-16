//! `--ffb-tyres` (ours, a trial; `notes/ngp.md` "Force feedback"): the wheel's force rebuilt from the front tyres,
//! as AC EVO's is (its `finalFF` fits `a Mz + b Fy` of the front tyres, `b / a` 36-45 mm, linear, no lag), in place
//! of NGP's steering torque sum and its filter. Each front tyre on the ground gives its aligning moment (the
//! pneumatic trail times the lateral force) plus the lateral force times a mechanical trail, about the
//! contact's normal, then the wheel's steering gain (`inv_arm * inv_rack`) and the car's rack ratio put the sum in the
//! units NGP's curve takes, so the sensitivity, the linearity (100 %: a line, as AC's) and the steering load read it
//! as NGP's torque. Each wheel's mechanical trail is its own from NGP's steering geometry at the step ([`Levers`]);
//! a fixed one ([`torque`], [`SUGGESTED_TRAIL`]) only for traces and our physical car. Reads the tyres' scratch after
//! the step, never writes the memory.

use std::cell::Cell;

use rbr_physics::step::read;
use rbr_physics::wheel::layout::SteerTorque;

use crate::steer_parts::steps;

/// The mechanical trail, m, that gives AC EVO's torque by front slip angle on the r40 circle (`notes/ngp.md`):
/// shorter than its fit's 36-45 mm, as our tyres' pneumatic trail is shorter. `--trace-wheels` takes it.
pub const SUGGESTED_TRAIL: f32 = 0.025;

/// The steering torque from the front tyres with the mechanical trail `trail` (m), in the units of the car's
/// filtered torque. Same value as before ([`read::tyre_torque`]): the
/// aligning moment plus the trail times the lateral force, about the contact
/// normal, through the steering gain and the rack ratio, faded below 1 m/s.
pub fn torque(runner: &rbr_physics::step::runner::Runner, trail: f32) -> f32 {
    read::tyre_torque(runner, trail)
}

/// The steering torque from the front tyres with each wheel's own mechanical trail (`--ffb-tyres`), the adds of the
/// step `step` (the frame's last): [`torque`]'s pneumatic trail's moment, plus each front wheel's lateral force about
/// its steering axis at the contact one effective radius under the hub (`steer_parts::caster`: the caster trail that
/// the axis, the strut's travel and the steering angle give at the step), faded below [`ROLLING_SPEED`] as [`torque`]
/// is. NGP's cars' trail over the r40 circle: median 24 mm, 15-43 mm by car, about 2 times within one (`notes/ngp.md`).
pub fn geometry_torque(runner: &rbr_physics::step::runner::Runner, step: &[SteerTorque]) -> f32 {
    torque(runner, 0.0) + caster(runner, step)
}

/// [`geometry_torque`]'s mechanical trail part, in its units: each wheel's
/// lateral force about its steering axis ([`read::caster_inputs`] for the
/// radius and the fade, `steer_parts::caster` for the lever).
fn caster(runner: &rbr_physics::step::runner::Runner, step: &[SteerTorque]) -> f32 {
    const ROLLING_SPEED: f32 = 1.0;
    let (inputs, rack) = read::caster_inputs(runner, step);
    let sum: f64 = step
        .iter()
        .zip(inputs)
        .filter_map(|(t, input)| {
            let (radius, long) = input?;
            let moment = crate::steer_parts::caster(t, f64::from(radius))?;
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
    pub fn fold(&self, runner: &rbr_physics::step::runner::Runner, torques: &[SteerTorque]) {
        if let Some(step) = steps(torques).last() {
            self.caster.set(caster(runner, step));
        }
    }

    pub fn torque(&self, runner: &rbr_physics::step::runner::Runner) -> f32 {
        torque(runner, 0.0) + self.caster.get()
    }
}

/// Our physical car's steering torque from its front tyres (`--physics physical`, the only force feedback that car
/// has; `notes/physical-car.md` decision 9), [`torque`]'s formula over the contract's reads instead of NGP's tyre
/// scratch: each front wheel on the ground gives its aligning moment (the brush's, its pneumatic trail included) and
/// its lateral force about the mechanical `trail` (m) behind the steering axis, both centring, faded below 1 m/s of
/// contact forward speed; the sum about body up (positive counter-clockwise) through the steering `gain` (rack
/// per column radian over the steering arm, the car's `SteerRead` factor, times the scale that puts it in the curve's
/// units) to the column, negated: positive turns the wheel right, so a left turn's torque is positive (centring).
pub fn physical_torque(wheels: &[rerbr_car_contract::WheelRead; 4], trail: f32, gain: f32) -> f32 {
    const ROLLING_SPEED: f32 = 1.0;
    let moment: f32 = wheels[..2]
        .iter()
        .filter(|w| w.on_ground)
        .map(|w| {
            let fade = (w.contact_forward_speed / ROLLING_SPEED).abs().min(1.0);
            fade * (w.aligning_moment - trail * w.lateral_force)
        })
        .sum();
    -gain * moment
}

/// The force the wheel gets, in [-1, 1] before the player's settings:
/// `torque` through NGP's curve ([`read::ffb_force`]), 0 while muted or the
/// override timer runs.
pub fn force(runner: &rbr_physics::step::runner::Runner, torque: f32) -> f32 {
    read::ffb_force(runner, torque)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rerbr_car_contract::{WheelPose, WheelRead};

    fn wheel(left: f32, moment: f32, forward: f32, on_ground: bool) -> WheelRead {
        WheelRead {
            pose: WheelPose {
                anchor: [0.0; 3],
                orientation: [0.0, 0.0, 0.0, 1.0],
                axle: [1.0, 0.0, 0.0],
                hub_offset: 0.0,
                roll: 0.0,
                strut_travel: 0.0,
            },
            spin: 0.0,
            rim_speed: 0.0,
            load: 3000.0,
            longitudinal_slip: 0.0,
            lateral_slip: 0.0,
            surface: Some(1),
            on_ground,
            lateral_force: left,
            longitudinal_force: 0.0,
            aligning_moment: moment,
            contact_forward_speed: forward,
        }
    }

    #[test]
    fn a_left_turn_s_physical_torque_centres_the_wheel() {
        // A left turn: the front tyres push left, their aligning moments turn them back (clockwise, negative).
        let front = wheel(3000.0, -30.0, 20.0, true);
        let rear = wheel(9000.0, -90.0, 20.0, true);
        let wheels = [front, front, rear, rear];
        let t = physical_torque(&wheels, SUGGESTED_TRAIL, 1.0);
        assert_eq!(t, 2.0 * (30.0 + SUGGESTED_TRAIL * 3000.0), "the fronts only, both parts centring (rightward)");
        // Mirrored, the torque mirrors; airborne fronts give none; standstill fades it out.
        let mirrored = wheel(-3000.0, 30.0, 20.0, true);
        assert_eq!(physical_torque(&[mirrored, mirrored, rear, rear], SUGGESTED_TRAIL, 1.0), -t);
        let air = wheel(3000.0, -30.0, 20.0, false);
        assert_eq!(physical_torque(&[air, air, rear, rear], SUGGESTED_TRAIL, 1.0), 0.0);
        let slow = wheel(3000.0, -30.0, 0.25, true);
        assert_eq!(physical_torque(&[slow, slow, rear, rear], SUGGESTED_TRAIL, 1.0), 0.25 * t);
        // Reversing keeps the trail behind the axis: the same forces centre the same way.
        let back = wheel(3000.0, -30.0, -20.0, true);
        assert_eq!(physical_torque(&[back, back, rear, rear], SUGGESTED_TRAIL, 1.0), t);
    }
}
