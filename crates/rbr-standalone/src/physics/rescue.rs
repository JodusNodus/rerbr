//! The outside assistance for our physical car: NGP's call for help and the fall rescue's assist, as NGP's car runs
//! them (`rbr_physics::car_body`: `control` flag 0x10, `probe`, `layout::car_calls::outside_assistance` and
//! `run_countdown`), over the contract's reads. A call while the car moves faster than [`STOP_SPEED`] asks the driver
//! to stop first (the HUD's car problem 4); otherwise the assistance starts: the code goes out with the step's sample
//! (1 when fewer than three wheels touched the ground for over [`PARTIAL_SECONDS`], else 2 or 3 by the lane test),
//! the driver's control is held neutral on the handbrake for [`HOLD_SECONDS`], and after [`COUNTDOWN_SECONDS`] the car
//! is placed on the drive line ([`super::physical::Physical::rescue`]). The constants are NGP's (`ASSIST_WORDS`, the
//! motion probe's speed), not fitted.

use rbr_gameplay::control::CarControl;

/// The call for help's flag in the control payload (`CarControl.flags`, NGP's `FLAG_CALL_FOR_HELP`).
pub const FLAG_CALL_FOR_HELP: u32 = 0x10;
/// Above this speed (m/s) a call for help asks to stop first (NGP's motion probe).
pub const STOP_SPEED: f32 = 1.5;
/// From the assistance to the placement, s (NGP's respawn countdown, `ASSIST_WORDS[1]`).
pub const COUNTDOWN_SECONDS: f32 = 0.5;
/// From a quiet assistance to the placement, s (`E34_RetireA`'s `Assist8DF0(0, 30.0, 4.0)`).
pub const QUIET_COUNTDOWN_SECONDS: f32 = 30.0;
/// The driver's control held neutral on the handbrake from the assistance, s (NGP's override, `ASSIST_WORDS[2]`).
pub const HOLD_SECONDS: f32 = 4.0;
/// Fewer than three wheels on the ground for longer than this (s) makes the code 1 (NGP's partial contact).
pub const PARTIAL_SECONDS: f32 = 1.0;
/// The HUD's car problem for a call while moving ("stop first", NGP's `CSigCarProblem` kind 4).
pub const PROBLEM_STOP_FIRST: u32 = 4;

/// The assistance's state between steps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rescue {
    /// Seconds to the placement while an assistance runs.
    countdown: Option<f32>,
    /// Seconds of the held control left.
    hold: f32,
    /// Seconds with fewer than three wheels on the ground, to the last step.
    partial: f32,
    /// The outside assistance's code for the next sample, and the HUD's car problem for the next picture.
    code: Option<u32>,
    problem: Option<u32>,
    /// The assistance's code was 1: the partial-contact flag (`CCar` +0x9f0), set with the assistance and cleared at
    /// the placement.
    flipped: bool,
}

impl Rescue {
    /// Before a step: a call for help in `control` at `speed` (m/s) asks to stop or starts the assistance (the lane
    /// test's verdict from `lane`, nonzero when it fails, `rbr_physics::car_body::assist::lane_verdict`); the control
    /// the car takes (held neutral on the handbrake while the assistance runs).
    pub fn control(&mut self, control: CarControl, speed: f32, lane: impl FnOnce() -> u32) -> CarControl {
        if control.flags & FLAG_CALL_FOR_HELP != 0 {
            if speed > STOP_SPEED {
                self.problem = Some(PROBLEM_STOP_FIRST);
            } else {
                self.assist(lane);
            }
        }
        match self.hold > 0.0 {
            true => CarControl { handbrake: 1.0, gear: control.gear, ..CarControl::default() },
            false => control,
        }
    }

    /// The assistance without the motion probe (the fall rescue's, [`rbr_gameplay::game::PhysicsStep::assist`]).
    pub fn assist(&mut self, lane: impl FnOnce() -> u32) {
        let code = if self.partial > PARTIAL_SECONDS { 1 } else { 3 - u32::from(lane() != 0) };
        self.code = Some(code);
        self.flipped = code == 1;
        self.countdown = Some(COUNTDOWN_SECONDS);
        self.hold = HOLD_SECONDS;
    }

    /// `E34_RetireA`'s assistance when the assistance gate is shut (`Assist8DF0(0, 30.0, 4.0)`): the control held for
    /// [`HOLD_SECONDS`] and the car placed after [`QUIET_COUNTDOWN_SECONDS`], with no outside assistance emitted.
    pub fn assist_held(&mut self) {
        self.countdown = Some(QUIET_COUNTDOWN_SECONDS);
        self.hold = HOLD_SECONDS;
        self.flipped = false;
    }

    /// After a step of `dt` with `on_ground` wheels touching: true when the car is to be placed now.
    pub fn after_step(&mut self, dt: f32, on_ground: usize) -> bool {
        self.partial = if on_ground < 3 { self.partial + dt } else { 0.0 };
        self.hold = (self.hold - dt).max(0.0);
        match self.countdown.as_mut() {
            Some(left) => {
                *left -= dt;
                let due = *left <= 0.0;
                if due {
                    self.countdown = None;
                    self.flipped = false;
                    self.partial = 0.0;
                }
                due
            }
            None => false,
        }
    }

    /// The car words NGP's `Assist8DF0` writes, which the viewer's flip spectators read from the frame's car block to
    /// see an assistance (`rbr_render::characters::scripted::Assist`): the seconds to the placement (+0x15e4), the
    /// partial-contact flag (+0x9f0) and the held control's seconds left (+0x1670).
    pub fn car_words(&self) -> (f32, bool, f32) {
        (self.countdown.unwrap_or(0.0).max(0.0), self.flipped, self.hold)
    }

    /// The outside assistance's code since the last call (the step's sample).
    pub fn take_code(&mut self) -> Option<u32> {
        self.code.take()
    }

    /// The HUD's car problem since the last call (the picture's dash).
    pub fn take_problem(&mut self) -> Option<u32> {
        self.problem.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 720.0;
    const HELP: CarControl = CarControl {
        throttle: 0.0,
        brake: 0.0,
        handbrake: 0.0,
        clutch: 0.0,
        steering: 0.0,
        flags: FLAG_CALL_FOR_HELP,
        gear: None,
        aux: 0,
    };

    #[test]
    fn a_call_while_moving_asks_to_stop_and_changes_nothing() {
        let mut r = Rescue::default();
        let c = CarControl { throttle: 0.5, ..HELP };
        assert_eq!(r.control(c, 2.0, || 0), c);
        assert_eq!(r.take_problem(), Some(PROBLEM_STOP_FIRST));
        assert_eq!(r.take_code(), None);
        assert!(!(0..720).any(|_| r.after_step(DT, 4)));
    }

    #[test]
    fn a_call_at_rest_holds_the_control_places_after_the_countdown_and_releases_after_the_hold() {
        let mut r = Rescue::default();
        let held = r.control(CarControl { throttle: 1.0, gear: Some(3), ..HELP }, 0.5, || 1);
        assert_eq!(held, CarControl { handbrake: 1.0, gear: Some(3), ..CarControl::default() });
        assert_eq!(r.take_code(), Some(2), "on its wheels, the lane test failing");
        let placed: Vec<u32> = (1..=4000).filter(|_| r.after_step(DT, 4)).collect();
        assert_eq!(placed.len(), 1);
        let drive = CarControl { throttle: 1.0, ..CarControl::default() };
        assert_eq!(r.control(drive, 0.0, || 0), drive, "the hold is over after 4 s");
    }

    #[test]
    fn the_car_words_follow_the_assistance_as_ngp_s_car_block_does() {
        let mut r = Rescue::default();
        assert_eq!(r.car_words(), (0.0, false, 0.0));
        r.control(HELP, 0.0, || 0);
        assert_eq!(r.car_words(), (COUNTDOWN_SECONDS, false, HOLD_SECONDS));
        r.after_step(DT, 4);
        let (countdown, _, hold) = r.car_words();
        assert!(countdown < COUNTDOWN_SECONDS && hold < HOLD_SECONDS);
        while !r.after_step(DT, 4) {}
        assert_eq!(r.car_words().0, 0.0, "placed");
        let mut r = Rescue::default();
        for _ in 0..800 {
            r.after_step(DT, 1);
        }
        r.control(HELP, 0.0, || 0);
        assert!(r.car_words().1, "code 1 sets the flag");
        while !r.after_step(DT, 1) {}
        assert!(!r.car_words().1, "the placement clears it");
    }

    #[test]
    fn a_car_off_its_wheels_takes_code_1() {
        let mut r = Rescue::default();
        for _ in 0..800 {
            r.after_step(DT, 1);
        }
        r.control(HELP, 0.0, || 0);
        assert_eq!(r.take_code(), Some(1));
        let mut r = Rescue::default();
        r.control(HELP, 0.0, || 0);
        assert_eq!(r.take_code(), Some(3));
    }
}
