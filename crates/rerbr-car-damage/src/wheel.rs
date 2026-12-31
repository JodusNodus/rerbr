//! The wheel-load rules: what the game's wheel step does to a wheel's damage record from the loads the wheel carries
//! (`rbr_physics::wheel::layout::wheel_step`, the tail "with the damage on"), as pure functions over a [`DamageState`].
//! Not the impact functors: NGP raises the top mount's up word, the steering rod's word and the hub's word from a sum of
//! the strut's forces, the force along the axle and the hub's torque, every step.
//!
//! Each rule's input is the load the game measures, by definition:
//!
//! - **Top mount, up** (`record + 0`): `damper_sum` in the port: the spring's and the stops' force and the damper's knee
//!   (`spring_stop_force`, `breakpoint_offset`), without the anti-roll bar's, plus the strut's velocity times its damping.
//!   The velocity is positive extending, so the damping comes off while the strut compresses: it is not the force through
//!   the top mount, and a landing's damping force must not be read into it.
//! - **Steering rod** (`record + 8`): the hub's force along the wheel's axle, negated (positive pushing the hub in), the
//!   tyre's force through the knuckle: the contact's force on the wheel, resolved on the axle.
//! - **Hub** (`record + 0x10`): the torque of the tyre's contact on the hub about the wheel's longitudinal axis (the
//!   wheel matrix's second row), positive for the contact pushing the wheel in below its centre.
//!
//! The level's wheel share (`+0x3C38 + 0x38 w`: 0 off, 0.5, 0.8, 1) is the damage factor each input is multiplied by,
//! so at the level Off no load reaches a limit. Our car takes the level's own threshold for it (0, 0.2, 0.7, 1), one
//! strength for body, suspension and tyres (`rbr-standalone`'s `physical/damage.rs`). The limits are NGP's per-car
//! constants (`ngp::layout::car_init`, `wheel_init`): the wheel definition's defaults (`def_ctor`: top mount 32000 N to 70000 N, hub 8000 N m to 60000 N m;
//! no installed pack states its own key) and the steering rod's 28000 N to 60000 N, each times the car's factor
//! ([`Tuning::factor`]).

use crate::rules::Tuning;
use crate::state::{at, DamageState};

/// The game's physics step (`MaxTimeStep`, 1/720 s, `notes/ngp.md`): the rules below are one application per game
/// step; a caller stepping at `dt` applies them `dt / GAME_STEP` times (a load held over the step grows the words as
/// the game's many steps would).
pub const GAME_STEP: f32 = 1.0 / 720.0;

/// NGP's wheel definition's defaults (`CWheel::CDef::CDef`): the strut force at which the top mount starts to deform
/// and at which it is gone, N; the hub's torque, N m.
pub const TOP_MOUNT_THRESHOLD: f32 = 32_000.0;
pub const TOP_MOUNT_MAX_FORCE: f32 = 70_000.0;
pub const HUB_THRESHOLD: f32 = 8_000.0;
pub const HUB_MAX_TORQUE: f32 = 60_000.0;
/// The steering rod's lower and upper force along the axle, N (NGP's `wheel_init`: 28000 and 60000 times the factor).
pub const STEERING_LOW: f32 = 28_000.0;
pub const STEERING_HIGH: f32 = 60_000.0;

/// The rules' limits for a car of factor `tuning`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub top_mount: (f32, f32),
    pub hub: (f32, f32),
    /// The rod's low and high force and the slope between them (`1 / (high - low)`).
    pub steering: (f32, f32, f32),
}

impl Tuning {
    /// The wheel-load rules' limits (`wheel_init`'s scaling).
    pub fn wheel_limits(self) -> Limits {
        let r = self.factor;
        let (high, low) = (r * STEERING_HIGH, r * STEERING_LOW);
        Limits {
            top_mount: (r * TOP_MOUNT_THRESHOLD, r * TOP_MOUNT_MAX_FORCE),
            hub: (r * HUB_THRESHOLD, r * HUB_MAX_TORQUE),
            steering: (low, high, 1.0 / (high - low)),
        }
    }
}

/// The loads of one wheel at one step, N and N m (all 0 for a wheel in the air).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WheelLoad {
    /// The top mount's sum of the strut's forces (above): the damping counted against a compression.
    pub mount: f32,
    /// The tyre's torque on the hub about the wheel's longitudinal axis, positive for the contact pushing the wheel in.
    pub hub_torque: f32,
    /// The hub's force along the axle, positive pushing the hub in (the port's `-(axle . force)`).
    pub axle_pull: f32,
}

/// Where wheel `w`'s damage record words are: top mount up, steering, hub, and the damage factor (the level's share).
fn up(w: usize) -> u32 {
    at::WHEEL_RECORD + 0x38 * w as u32
}
fn steering(w: usize) -> u32 {
    up(w) + 8
}
fn hub(w: usize) -> u32 {
    up(w) + 0x10
}

/// `clamp_unit`: [-1, 1] by ordered compares (a NaN passes).
fn clamp_unit(x: f32) -> f32 {
    if x < -1.0 {
        -1.0
    } else if x > 1.0 {
        1.0
    } else {
        x
    }
}

/// The three rules on wheel `w`'s record for one step's `load`, applied `steps` times (1 for one game step: the port's;
/// `dt / GAME_STEP` for a caller's step of `dt`); true when a word changed.
pub fn wheel_load(state: &mut DamageState, limits: &Limits, w: usize, load: WheelLoad, steps: f32) -> bool {
    let share = state.f32(at::WHEEL_SHARES[w]);
    let mut changed = false;

    // The top mount: `v = factor x damper_sum`, above the threshold the up word grows by the square of the fraction of
    // the way to the maximum, held to 1.
    let v = share * load.mount;
    let (threshold, max_force) = limits.top_mount;
    if v > threshold {
        let w2 = (v - threshold) / (max_force - threshold);
        let grown = w2 * w2 * steps + state.f32(up(w));
        let new = if grown > 1.0 { 1.0 } else { grown };
        changed |= new.to_bits() != state.u32(up(w));
        state.set_f32(up(w), new);
    }

    // The hub: above the threshold the word moves down by the fraction of the way to the maximum torque, held to [-1, 1].
    let v = share * load.hub_torque;
    let (threshold, max_torque) = limits.hub;
    if v > threshold {
        let step = (v - threshold) / (max_torque - threshold);
        let new = clamp_unit((0.0 - step * steps) + state.f32(hub(w)));
        changed |= new.to_bits() != state.u32(hub(w));
        state.set_f32(hub(w), new);
    }

    // The steering rod: above the low force the word is 1 above the high force, else the slope's fraction where that is
    // more than it was.
    let x = share * load.axle_pull;
    let (low, high, slope) = limits.steering;
    if x > low {
        let old = state.f32(steering(w));
        let new = if x > high {
            1.0
        } else {
            let v = (x - low) * slope;
            if v > old {
                v
            } else {
                old
            }
        };
        changed |= new.to_bits() != state.u32(steering(w));
        state.set_f32(steering(w), new);
    }
    changed
}

/// The four wheels' rules, in the wheels' order `[LF, RF, LR, RR]`; true when any word changed.
pub fn wheel_loads(state: &mut DamageState, limits: &Limits, loads: &[WheelLoad; 4], steps: f32) -> bool {
    let mut changed = false;
    for (w, load) in loads.iter().enumerate() {
        changed |= wheel_load(state, limits, w, *load, steps);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Level;

    fn limits() -> Limits {
        Tuning { factor: 1.0 }.wheel_limits()
    }

    #[test]
    fn a_load_below_every_limit_changes_nothing() {
        let mut s = DamageState::new(Level::Realistic, 1);
        let was = s.clone();
        let load = WheelLoad { mount: 31_000.0, hub_torque: 7_900.0, axle_pull: 27_000.0 };
        assert!(!wheel_loads(&mut s, &limits(), &[load; 4], 1.0));
        assert_eq!(s, was);
    }

    #[test]
    fn a_load_over_a_limit_wears_that_word_and_the_level_scales_it() {
        let load = WheelLoad { mount: 60_000.0, hub_torque: 30_000.0, axle_pull: 50_000.0 };
        let mut s = DamageState::new(Level::Realistic, 1);
        assert!(wheel_load(&mut s, &limits(), 1, load, 1.0));
        let word = |s: &DamageState, w: u32, k: u32| s.f32(at::WHEEL_RECORD + 0x38 * w + k);
        assert!(word(&s, 1, 0) > 0.0 && word(&s, 1, 8) > 0.0 && word(&s, 1, 0x10) < 0.0);
        assert_eq!(word(&s, 0, 0), 0.0, "another wheel's record is its own");
        // At Reduced (share 0.8) the same load is 0.8 of itself; at Off (share 0) it reaches nothing.
        let mut reduced = DamageState::new(Level::Reduced, 1);
        wheel_load(&mut reduced, &limits(), 1, load, 1.0);
        assert!(word(&reduced, 1, 0) < word(&s, 1, 0));
        let mut off = DamageState::new(Level::Off, 1);
        assert!(!wheel_load(&mut off, &limits(), 1, load, 1.0));
    }

    #[test]
    fn a_step_of_many_game_steps_grows_a_word_as_the_game_steps_do() {
        let load = WheelLoad { mount: 40_000.0, hub_torque: 20_000.0, axle_pull: 0.0 };
        let (mut once, mut five) = (DamageState::new(Level::Realistic, 1), DamageState::new(Level::Realistic, 1));
        for _ in 0..5 {
            wheel_load(&mut once, &limits(), 0, load, 1.0);
        }
        wheel_load(&mut five, &limits(), 0, load, 5.0);
        for k in [0, 0x10] {
            let (a, b) = (once.f32(at::WHEEL_RECORD + k), five.f32(at::WHEEL_RECORD + k));
            assert!((a - b).abs() < 1e-5 * a.abs().max(1e-3), "{a} against {b}");
        }
    }

    #[test]
    fn the_words_hold_their_bounds() {
        let mut s = DamageState::new(Level::Realistic, 1);
        let huge = WheelLoad { mount: 1e9, hub_torque: 1e9, axle_pull: 1e9 };
        for _ in 0..5 {
            wheel_load(&mut s, &limits(), 0, huge, 1.0);
        }
        let word = |k| s.f32(at::WHEEL_RECORD + k);
        assert_eq!((word(0), word(8), word(0x10)), (1.0, 1.0, -1.0));
    }
}
