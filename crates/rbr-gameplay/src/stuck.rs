//! A car held against a brake wall, for a physics that does not run the original's stuck check itself (ours, the
//! physical car): the wall branch of `CCar::Update9AF0` (`rbr_physics::car_body::retire::check_retire`, the car step's
//! check after `CTimeKeeper::Update`). With the timekeeper's still count nonzero (the car moved under 4 m over the
//! last [`STILL_SECONDS`]), 5 s into the stage timing, and the wall contact time (`CCar` +0x9ec, steps a wall held the
//! car deeper than half) at 1 s or more: with the assistance gate shut ([`crate::flow::assistance_gate`]) the car
//! retires with code 4 (off the stage); with it open the outside assistance is called (`Assist8DF0(1, 0.5, 4.0)`, the
//! call for help's words) and the contact time is cleared. The overload flag and the stand-still messages come before
//! and after it in the original and are not here.

use crate::timing::{TimeKeeper, SAMPLE_STEPS};

/// The time between two samples of the car's distance, s: the game's 100 steps of 7 ms, so a car under 20 km/h counts
/// as still. Counted in steps, as NGP's 1/720 s ones leave it, any car under 104 km/h would.
pub const STILL_SECONDS: f32 = SAMPLE_STEPS as f32 * 0.007;
/// The timing time, s, below which the check returns (`GAP_LIMIT`).
pub const GAP_LIMIT: f64 = 5.0;
/// The wall contact time, s, from which the check acts (`WALL_CONTACT_LIMIT`).
pub const WALL_CONTACT_LIMIT: f32 = 1.0;
/// The retire code of a car stuck against a wall: off the stage.
pub const OFFSTAGE: u32 = 4;

/// What the stuck check decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stuck {
    /// `CSigRetireCar` with this code; the contact time is left.
    Retire(u32),
    /// The outside assistance; the contact time is cleared.
    Assist,
}

/// One step's check: `step` is the count of the car's steps of `dt` s (the keeper samples one every [`STILL_SECONDS`]),
/// `elapsed` the clock the timekeeper saw in the step, `contact` the car's wall contact time and `gate_open` the
/// assistance gate. The keeper after its `Update`, and the decision.
pub fn wall_stuck(
    keeper: TimeKeeper,
    step: u32,
    dt: f32,
    elapsed: f64,
    contact: f32,
    gate_open: bool,
) -> (TimeKeeper, Option<Stuck>) {
    let (keeper, still) = keeper.update_every(step, (STILL_SECONDS / dt).round() as u32);
    if still == 0 {
        return (keeper, None);
    }
    let gap = keeper.card.finish_time.unwrap_or(elapsed) - keeper.card.origin;
    if GAP_LIMIT > gap || contact < WALL_CONTACT_LIMIT {
        return (keeper, None);
    }
    let stuck = if gate_open { Stuck::Assist } else { Stuck::Retire(OFFSTAGE) };
    (keeper, Some(stuck))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timing::TimeCard;

    const DT: f32 = 0.007;

    /// A keeper whose timing started at 100 s, the finish at 1000 m, the car at 50 m and sampled there.
    fn still_keeper() -> TimeKeeper {
        let card = TimeCard::default().set_start(0.0).set_finish(1000.0).set_started(100.0).refresh();
        let (keeper, _) = TimeKeeper { card, sampled: 50.0, still: 0 }.record(50.0, 100.0, 0.007);
        keeper
    }

    #[test]
    fn a_still_car_held_by_a_wall_retires_with_the_gate_shut_and_is_assisted_with_it_open() {
        let (_, shut) = wall_stuck(still_keeper(), 100, DT, 106.0, 1.2, false);
        assert_eq!(shut, Some(Stuck::Retire(OFFSTAGE)));
        let (_, open) = wall_stuck(still_keeper(), 100, DT, 106.0, 1.2, true);
        assert_eq!(open, Some(Stuck::Assist));
    }

    #[test]
    fn nothing_before_the_sample_step_the_fifth_second_or_the_first_second_of_contact() {
        assert_eq!(wall_stuck(still_keeper(), 99, DT, 106.0, 1.2, false).1, None, "not a sample step");
        assert_eq!(wall_stuck(still_keeper(), 100, DT, 104.9, 1.2, false).1, None, "under 5 s into the timing");
        assert_eq!(wall_stuck(still_keeper(), 100, DT, 106.0, 0.99, false).1, None, "under 1 s of contact");
    }

    /// The still test is by time, not by steps: at 1/720 s it samples every 504th step, not every 100th.
    #[test]
    fn a_shorter_step_samples_as_often() {
        let dt = 1.0 / 720.0;
        assert_eq!(wall_stuck(still_keeper(), 100, dt, 106.0, 1.2, false).1, None);
        assert_eq!(wall_stuck(still_keeper(), 504, dt, 106.0, 1.2, false).1, Some(Stuck::Retire(OFFSTAGE)));
    }

    #[test]
    fn a_moving_car_is_not_stuck() {
        let (keeper, _) = still_keeper().record(80.0, 101.0, 0.007);
        assert_eq!(wall_stuck(keeper, 100, DT, 106.0, 1.2, false).1, None);
    }
}
