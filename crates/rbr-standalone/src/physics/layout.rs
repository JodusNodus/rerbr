//! Adapters for the backend's original memory layout and recorded control payload.

use rbr_gameplay::control::CarControl;
use rbr_gameplay::stage::State;
use rbr_physics::step::read;
use rbr_physics::step::runner::{self, Playback};
use rbr_recording::sound::TyreMax;
use rbr_recording::{read_f32, CONTROL_BYTES};

use super::CarState;

pub const DRIVELINE_OFFSET: usize = 0x17c;
/// A recorded car block's length: the words [`recorded_car`] reads.
#[cfg(test)]
const SAMPLE_BYTES: usize = 0x15f8 + 4;

/// The car's state from its floats at their offsets: a recorded car block's (tests only; the live car comes from
/// [`read::car_state`], no offsets here).
fn car_from(f32_at: impl Fn(usize) -> f32) -> CarState {
    CarState {
        driveline_parameter: f32_at(DRIVELINE_OFFSET),
        velocity: std::array::from_fn(|lane| f32_at(0x1c0 + 4 * lane)),
        position: std::array::from_fn(|lane| f32_at(0x140 + 4 * lane)),
        // Vf6cx writes -MB560[1] to +0x15f8; NotifyA reads that scalar from p[0].
        notify_a_speed: f32_at(0x15f8),
    }
}

pub(super) fn recorded_car(car: &[u8]) -> CarState {
    car_from(|at| read_f32(car, at).unwrap_or_else(|| panic!("car +{at:#x}")))
}

/// The car's state as the step left it ([`read::car_state`]): the drive line
/// parameter, position and velocity from the held typed state where held,
/// else the image, without lowering it.
pub(super) fn car_state(playback: &Playback) -> CarState {
    let read = read::car_state(&playback.runner);
    CarState {
        driveline_parameter: read.driveline_parameter,
        velocity: read.velocity,
        position: read.position,
        notify_a_speed: read.notify_a_speed,
    }
}

/// The tyre terms of the last step folded into `tyre_max` ([`read::tyre_terms`]
/// for the per-wheel terms): the wheels' pointers are not held, so the image
/// is not lowered.
pub(super) fn accumulate_tyre_terms(playback: &Playback, tyre_max: &mut TyreMax) {
    for (k, term) in read::tyre_terms(&playback.runner) {
        tyre_max.add(k, term);
    }
}

/// The car's wheels' tyres, for a tyre model ([`read::tyre_wheels`]).
pub(super) fn tyre_wheels(playback: &Playback) -> Vec<rbr_tyre::Wheel> {
    read::tyre_wheels(&playback.runner)
        .into_iter()
        .map(|w| rbr_tyre::Wheel {
            class_friction: w.class_friction,
            class_wet_slope: w.class_wet_slope,
            design_wetness: w.design_wetness,
            ..rbr_tyre::Wheel::new(w.scratch, &w.setup)
        })
        .collect()
}

/// `CDriveLine::Sample` on the physics' drive line at `distance`: its xyz
/// ([`read::drive_line_point`]).
pub(super) fn drive_line_point(playback: &Playback, distance: f32) -> [f32; 3] {
    read::drive_line_point(&playback.runner, distance)
}

/// The drive state's commanded gear value, compared by NGP's live gear
/// handler ([`read::drive_gear`]): the held drive's, else the image's.
pub(super) fn drive_gear(playback: &Playback) -> u32 {
    read::drive_gear(&playback.runner)
}

/// NGP's engine torque curve knots for the car ([`read::torque_knots`]): the
/// first knot and those with a positive value, `None` unless the init
/// converted the knots' rpm to rad/s.
pub fn torque_knots(runner: &rbr_physics::step::runner::Runner) -> Option<Vec<(f32, f32)>> {
    read::torque_knots(runner)
}

/// The car's engine as NGP's car init left it, in physical units, for `car`
/// ([`read::engine_params`]).
pub(super) fn engine_params(playback: &Playback, car: rbr_engine::Car) -> rbr_engine::Params {
    read::engine_params(&playback.runner, car)
}

/// The drive's ratio ring's newest entry: the engine wrapper's last answer as the drive step took it
/// (`drive_step::ratio_input`).
#[cfg(test)]
pub(super) fn ratio_ring_newest(playback: &Playback) -> f32 {
    use rbr_physics::engine_driveline::layout::{ratio_ring_at, RatioRing};
    use rbr_physics::step::runner::CAR_PTR;
    use rbr_physics::store::Value;
    let mem = playback.runner.image();
    let ring = RatioRing::load(mem, ratio_ring_at(mem.u32(mem.u32(CAR_PTR) + 0x4b0 + 8)));
    ring.values[ring.index as usize]
}

/// The state goes where the control emit reads its slot (S2).
pub(super) fn set_app_state(playback: &Playback, state: State) {
    runner::set_app_state(&mut playback.runner.image_mut(), state.value());
}

/// The 0x20-byte CSigCarControl payload, preserving word 6 when no gear is selected.
pub fn payload(control: &CarControl, word6: u32) -> [u8; CONTROL_BYTES] {
    let mut out = [0; CONTROL_BYTES];
    for (k, w) in control.words().iter().enumerate() {
        out[4 * k..4 * k + 4].copy_from_slice(&w.unwrap_or(word6).to_le_bytes());
    }
    out
}

/// The load budget: NGP's when the image holds its runtime, else 1.02's
/// ([`read::load_substeps`]): takes the runner, not the image.
pub fn load_substeps(runner: &rbr_physics::step::runner::Runner) -> u32 {
    read::load_substeps(runner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_gameplay::stage::LOAD_SUBSTEPS;
    use rbr_physics::mem::Mem;
    use rbr_physics::step::runner::Runner;

    #[test]
    fn boot_uses_the_ngp_load_budget_without_executable_code() {
        use rbr_physics::ngp::layout::runtime::Runtime;
        assert_eq!(load_substeps(&Runner::new(Mem::new(), false)), LOAD_SUBSTEPS);
        let mut boot = Mem::new();
        boot.set_ngp_runtime(Runtime::new([0; 3], 1));
        assert_eq!(load_substeps(&Runner::new(boot, false)), 1500);
    }

    #[test]
    fn the_payload_takes_the_recorded_word_6_unless_a_gear_is_selected() {
        let control = CarControl { throttle: 1.0, flags: 0x10, ..CarControl::default() };
        let words = |bytes: [u8; CONTROL_BYTES]| -> Vec<u32> {
            bytes.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
        };
        assert_eq!(words(payload(&control, 0xdead)), [1.0f32.to_bits(), 0, 0, 0, 0, 0x10, 0xdead, 0]);
        let select = CarControl { flags: 0x04, gear: Some(3), ..control };
        assert_eq!(words(payload(&select, 0xdead))[6], 3);
    }

    #[test]
    fn recorded_state_preserves_signed_zero_and_nan_payloads() {
        let mut bytes = [0u8; SAMPLE_BYTES];
        let values = [
            (DRIVELINE_OFFSET, 0x8000_0000u32),
            (0x15f8, 0x7fc0_1234),
            (0x1c0, 3.0f32.to_bits()),
            (0x1c0 + 4, 4.0f32.to_bits()),
            (0x140, 0x8000_0000),
            (0x140 + 4, 0xffc0_5678),
            (0x140 + 8, 42.0f32.to_bits()),
        ];
        for (at, word) in values {
            bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
        let sample = super::super::sample(&bytes, &[]);
        assert_eq!(sample.driveline_parameter.to_bits(), 0x8000_0000);
        assert_eq!(sample.notify_a_speed.to_bits(), 0x7fc0_1234);
        assert_eq!(sample.position.map(f32::to_bits), [0x8000_0000, 0xffc0_5678, 42.0f32.to_bits()]);
        assert_eq!(sample.speed, 5.0);
        assert!(sample.outside_assistance.is_none());
        assert!(sample.retire.is_none());
    }
}
