//! How the player shifts ([`Shifting`]), simplified or realistic, and the realistic H-shifter (ours, after how a real
//! gearbox shifts, `notes/ngp.md` "Shifting"). A shift is two steps. The engaged gear comes out only with the drivetrain unloaded: the clutch in or the throttle lifted. Then the
//! lever's gear goes in once the gearbox input shaft turns at that gear's speed:
//! - A synchro's cone clutch brings the free shaft to speed while the clutch is in, a delay that grows with the
//!   difference. With the clutch out the shaft is the engine, which a synchro cannot pull, so the driver matches the
//!   revs; short of that the blocker ring holds the gear out without a sound, and far off the gearbox grinds.
//! - A dog box has no synchro: the dogs go in at once with the clutch in, without it within a wide window of revs,
//!   and grind outside it.
//! - Reverse has no synchro in either. It goes in at walking pace at most, or while the car rolls backwards; short of
//!   that it grinds. A dog box takes it at once with the clutch in. In a synchro box the free shaft has to spin down
//!   first: the clutch held in for a second or two (makers' manuals and bulletins ask for 1 to 3 s), or a forward gear.
//!
//! Simplified is NGP's: the direct gear actions select their gear at once (`bindings`).
//!
//! The gear speeds and the engaged gear come from the live process's car ([`rbr_recording::car::Driveline`]). The lever's gear is the first direct gear action held, as the player bound them. With the lever out of
//! gear and neutral not bound, the gear comes out when it can (`Bindings::neutral_on_release`).

use crate::bindings::Action;
use crate::controls::{Controls, GEAR_DOWN, GEAR_UP};
use rbr_recording::car::Ratios;
use std::f32::consts::TAU;

/// The gear words (`Controls::gear`): 0 reverse, 1 neutral, 2 first.
pub const NEUTRAL: u8 = 1;
const REVERSE: u8 = 0;
/// The clutch pedal past this counts as pressed.
const CLUTCH_IN: f32 = 0.35;
/// With the clutch out, the engaged gear comes out at this throttle or less.
const LIFT_THROTTLE: f32 = 0.2;
/// A synchro gear goes in within this of its speed; a clutchless shift further off than `SYNCHRO_GRIND` grinds.
const SYNCHRO_MATCH: f32 = rpm(300.0);
const SYNCHRO_GRIND: f32 = rpm(1000.0);
/// Estimated cone acceleration alone, rad/s² (1000 rpm in 0.15 s). Oil drag adds to it or opposes it.
const SYNCHRO_RATE: f32 = rpm(1000.0 / 0.15);
/// Estimated time constant of the free shaft spinning down in neutral, s: the oil's drag grows with its speed, so reverse
/// waits 1.5 s from an 1100 rpm idle and 3 s from 3000 rpm.
const SPIN_DOWN: f32 = 1.5;
/// A dog gear goes in without the clutch within this of its speed.
const DOG_MATCH: f32 = rpm(600.0);
/// Reverse goes in within this of its speed: with the shaft stopped, a car rolling forward at about 3.7 km/h.
const REVERSE_MATCH: f32 = rpm(400.0);
/// The longest frame the shaft model takes, s (after a pause).
const MAX_FRAME: f32 = 0.1;
/// How long a selected gear counts as engaged before the HUD reports it, s; then it is selected again.
const SELECT_WAIT: f32 = 0.25;

const fn rpm(value: f32) -> f32 {
    value * TAU / 60.0
}

/// How the gearbox engages a gear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Engagement {
    #[default]
    Synchro,
    /// A dog box: no synchros, so it needs the clutch less but grinds when the revs are off.
    Dog,
}

impl Engagement {
    pub fn name(self) -> &'static str {
        match self {
            Engagement::Synchro => "synchro",
            Engagement::Dog => "dog",
        }
    }

    pub fn parse(text: &str) -> Option<Engagement> {
        [Engagement::Synchro, Engagement::Dog].into_iter().find(|e| e.name() == text)
    }
}

/// What a car's gearbox is: its engagement and whether it is sequential (the launcher's per-car choice).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CarBox {
    pub engagement: Engagement,
    /// Shifted up and down only.
    pub sequential: bool,
}

impl CarBox {
    /// The `viewer --car-gearbox` value: `synchro`, `dog` or `sequential`.
    pub fn arg(self) -> &'static str {
        if self.sequential {
            "sequential"
        } else {
            self.engagement.name()
        }
    }

    pub fn parse_arg(text: &str) -> Option<CarBox> {
        if text == "sequential" {
            return Some(CarBox { sequential: true, ..CarBox::default() });
        }
        Some(CarBox { engagement: Engagement::parse(text)?, sequential: false })
    }
}

/// How the player shifts (the `[controls]` section's `shifting`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shifting {
    /// Any gear action in any car: the gear goes in at once, the clutch worked by the game's aid.
    #[default]
    Simplified,
    /// The car's own gearbox and no aids: an H-pattern by the lever, with the clutch or matched revs, a sequential by
    /// the gear up and down actions.
    Realistic,
}

impl Shifting {
    pub const ALL: [Shifting; 2] = [Shifting::Simplified, Shifting::Realistic];

    pub fn name(self) -> &'static str {
        match self {
            Shifting::Simplified => "simplified",
            Shifting::Realistic => "realistic",
        }
    }

    pub fn parse(text: &str) -> Option<Shifting> {
        Shifting::ALL.into_iter().find(|s| s.name() == text)
    }

    /// The gear actions `gearbox` takes. A player without a lever (no direct gear action bound) shifts an H-pattern car
    /// by the gear up and down actions too, which take the time a driver's shift does.
    pub fn takes(self, gearbox: CarBox, lever: bool) -> Takes {
        match self {
            Shifting::Simplified => Takes::All,
            Shifting::Realistic if lever && !gearbox.sequential => Takes::Lever,
            Shifting::Realistic => Takes::UpDown,
        }
    }
}

/// The gear actions a drive takes ([`Shifting::takes`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Takes {
    #[default]
    All,
    /// The direct gear actions, through [`Shifter`].
    Lever,
    /// The gear up and down actions.
    UpDown,
}

impl Takes {
    /// Drops the polled gear actions the drive does not take (the lever's go through [`Shifter`] instead).
    pub fn keep(self, controls: &mut Controls) {
        if self != Takes::All {
            (controls.gears_held, controls.gears_bound) = (0, 0);
        }
        if self == Takes::Lever {
            controls.flags &= !(GEAR_UP | GEAR_DOWN);
        }
    }

    /// What to tell a player who shifts by `action` when the drive does not take it.
    pub fn refusal(self, action: Action) -> Option<&'static str> {
        let up_down = matches!(action, Action::GearUp | Action::GearDown);
        match self {
            Takes::Lever if up_down => Some("H-pattern gearbox: shift with the lever"),
            Takes::UpDown if action.gear().is_some() => Some("Sequential gearbox: shift with gear up and gear down"),
            _ => None,
        }
    }
}

/// One frame's inputs.
#[derive(Debug, Clone, Copy)]
pub struct Inputs {
    /// The gear the lever is in, or `None` out of gear.
    pub lever: Option<u8>,
    /// The gear the car is in (the HUD's).
    pub engaged: u8,
    pub clutch: f32,
    pub throttle: f32,
    /// rad/s.
    pub engine_speed: f32,
    /// `None` before the live process's first frame.
    pub ratios: Option<Ratios>,
}

/// The shifter's state between frames.
#[derive(Debug, Clone, Default)]
pub struct Shifter {
    pub gearbox: CarBox,
    pub auto_neutral: bool,
    /// The gearbox input shaft's speed, rad/s: the engine's with the clutch out, the engaged gear's with it in, else
    /// slowed by oil drag and pulled towards the requested gear's speed by its synchro.
    shaft: f32,
    /// The last frame's time.
    last: Option<f32>,
    /// The gear last selected and when, until the HUD reports it.
    selected: Option<(u8, f32)>,
    /// The grind's pitch while the gearbox grinds.
    grind: Option<f32>,
}

impl Shifter {
    pub fn new(gearbox: CarBox, auto_neutral: bool) -> Shifter {
        Shifter { gearbox, auto_neutral, ..Shifter::default() }
    }

    /// The tooth contact rate relative to the reference rate while the gearbox grinds.
    pub fn grind(&self) -> Option<f32> {
        self.grind
    }

    /// One frame at `now` seconds: the gear to select, if any.
    pub fn update(&mut self, now: f32, inputs: Inputs) -> Option<u8> {
        let dt = self.last.map_or(0.0, |last| (now - last).clamp(0.0, MAX_FRAME));
        self.last = Some(now);
        self.grind = None;
        let ratios = inputs.ratios?;
        let engaged = match self.selected {
            Some((gear, at)) if gear != inputs.engaged && now - at < SELECT_WAIT => gear,
            _ => {
                self.selected = None;
                inputs.engaged
            }
        };
        let clutch = inputs.clutch > CLUTCH_IN;
        let lever = inputs.lever.or(self.auto_neutral.then_some(NEUTRAL));
        let synchronising = lever.filter(|&g| g > NEUTRAL && self.gearbox.engagement == Engagement::Synchro);
        self.shaft = match (clutch, engaged, synchronising.and_then(|g| ratios.engine_speed(g))) {
            (false, _, _) => inputs.engine_speed,
            (true, NEUTRAL, target) => free_shaft(self.shaft, target, dt),
            (true, gear, _) => ratios.engine_speed(gear).unwrap_or(0.0),
        };
        // Out of gear with neutral bound, the gear stays in.
        let lever = lever?;
        if lever == engaged {
            return None;
        }
        if engaged != NEUTRAL {
            return (clutch || inputs.throttle <= LIFT_THROTTLE).then(|| self.select(NEUTRAL, now));
        }
        // A gear the car does not have stays out, as `CDrive::M6840` would turn it into neutral.
        let target = ratios.engine_speed(lever)?;
        let (error, matched, grinds) = if lever == REVERSE {
            // Reverse turns the shaft backwards while the car rolls forward, and the engine's way while it rolls back.
            let over = self.shaft + target.copysign(ratios.drive_speed);
            let matched = match (clutch, self.gearbox.engagement) {
                (false, _) => over.abs() <= REVERSE_MATCH,
                // The gears pick up a free shaft slower than them.
                (true, Engagement::Synchro) => over <= REVERSE_MATCH,
                (true, Engagement::Dog) => over - self.shaft <= REVERSE_MATCH,
            };
            (over.abs(), matched, true)
        } else {
            let error = (self.shaft - target).abs();
            match self.gearbox.engagement {
                Engagement::Synchro => (error, error <= SYNCHRO_MATCH, !clutch && error > SYNCHRO_GRIND),
                Engagement::Dog => (error, clutch || error <= DOG_MATCH, true),
            }
        };
        if matched {
            return Some(self.select(lever, now));
        }
        if grinds {
            self.grind = Some(grind_pitch(error * 60.0 / TAU));
        }
        None
    }

    fn select(&mut self, gear: u8, now: f32) -> u8 {
        self.selected = Some((gear, now));
        gear
    }
}

/// Oil drag acts even while the synchro is working. Integrate the shaft's linear drag and the cone's constant
/// acceleration together over the frame, stopping at the gear speed if the cone can reach it.
fn free_shaft(speed: f32, target: Option<f32>, dt: f32) -> f32 {
    let decay = (-dt / SPIN_DOWN).exp();
    let coast = speed * decay;
    let Some(target) = target else { return coast };
    let pull = SYNCHRO_RATE * SPIN_DOWN * (1.0 - decay);
    coast + (target - coast).clamp(-pull, pull)
}

/// The grind's pitch for a shaft speed `error` rpm off the gear's: 0.65 up to 200 rpm, rising to 1.85 far off.
fn grind_pitch(error: f32) -> f32 {
    0.65 + 1.2 * ((error - 200.0).max(0.0) * (1.0 / 1500.0)).tanh()
}

/// The gear the lever selects from the direct gear actions held (`held(word)`: whether the action selecting that gear
/// word is held), the first of first gear up to seventh, then reverse.
pub fn lever(held: impl Fn(u8) -> bool) -> Option<u8> {
    [2, 3, 4, 5, 6, 7, 8, REVERSE].into_iter().find(|&w| held(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A five-speed: reverse, neutral, first to fifth, at a drive speed of 100 (first gear 300 rad/s).
    fn ratios() -> Ratios {
        Ratios { drive_speed: 100.0, count: 7, gears: [-3.0, 0.0, 3.0, 2.0, 1.5, 1.2, 1.0, 0.0, 0.0] }
    }

    fn inputs(lever: Option<u8>, engaged: u8, engine_speed: f32) -> Inputs {
        Inputs { lever, engaged, clutch: 0.0, throttle: 0.0, engine_speed, ratios: Some(ratios()) }
    }

    fn shifter(engagement: Engagement) -> Shifter {
        Shifter::new(CarBox { engagement, sequential: false }, true)
    }

    #[test]
    fn a_gear_comes_out_unloaded() {
        let mut s = shifter(Engagement::Synchro);
        // In 2nd (word 3) at full throttle, the lever in neutral: it stays in.
        assert_eq!(s.update(0.0, Inputs { throttle: 0.9, ..inputs(None, 3, 200.0) }), None);
        assert_eq!(s.update(0.1, Inputs { throttle: 0.1, ..inputs(None, 3, 200.0) }), Some(NEUTRAL));
        // Not selected again while the HUD catches up, nor once it has.
        assert_eq!(s.update(0.11, inputs(None, 3, 200.0)), None);
        assert_eq!(s.update(0.12, inputs(None, NEUTRAL, 200.0)), None);
        // The clutch frees it at full throttle.
        let mut s = shifter(Engagement::Dog);
        assert_eq!(s.update(0.0, Inputs { throttle: 1.0, clutch: 1.0, ..inputs(Some(4), 3, 200.0) }), Some(NEUTRAL));
        // A selection the game does not take is made again.
        assert_eq!(s.update(0.1, inputs(None, 3, 200.0)), None);
        assert_eq!(s.update(0.1 + SELECT_WAIT, inputs(None, 3, 200.0)), Some(NEUTRAL));
    }

    #[test]
    fn a_synchro_needs_matched_revs_without_the_clutch() {
        let mut s = shifter(Engagement::Synchro);
        // 3rd (word 4) wants 150 rad/s: 190 is off (380 rpm) but blocked without a sound.
        assert_eq!(s.update(0.0, inputs(Some(4), NEUTRAL, 190.0)), None);
        assert_eq!(s.grind(), None);
        assert_eq!(s.update(0.1, inputs(Some(4), NEUTRAL, 170.0)), Some(4));
        // Far off it grinds: 1st wants 300, 150 is 1432 rpm short.
        let mut s = shifter(Engagement::Synchro);
        assert_eq!(s.update(0.0, inputs(Some(2), NEUTRAL, 150.0)), None);
        let expected = 0.65 + 1.2 * ((150.0 * 60.0 / TAU - 200.0) / 1500.0).tanh();
        assert!((s.grind().unwrap() - expected).abs() < 1e-5);
    }

    #[test]
    fn a_synchro_brings_the_shaft_to_speed_with_the_clutch_in() {
        let mut s = shifter(Engagement::Synchro);
        // The shaft at 400 rad/s as the clutch goes in; 1st wants 300, a 955 rpm gap.
        assert_eq!(s.update(0.0, inputs(None, NEUTRAL, 400.0)), None);
        let clutch = |t, s: &mut Shifter| s.update(t, Inputs { clutch: 1.0, ..inputs(Some(2), NEUTRAL, 80.0) });
        assert_eq!(clutch(0.05, &mut s), None);
        assert_eq!(s.grind(), None);
        assert_eq!(clutch(0.1, &mut s), Some(2));
    }

    #[test]
    fn third_goes_in_on_the_first_clutch_stroke_when_wheelspin_stops() {
        for hz in [30, 60, 144, 240] {
            let mut s = shifter(Engagement::Synchro);
            // Lift out of second at 8000 rpm. The rear wheels slow to 4000 rpm in third as the lever crosses neutral.
            let mut frame = inputs(None, 3, rpm(8000.0));
            assert_eq!(s.update(0.0, frame), Some(NEUTRAL));
            frame.engaged = NEUTRAL;
            frame.clutch = 1.0;
            frame.ratios = Some(Ratios { drive_speed: rpm(4000.0) / 1.5, ..ratios() });
            let selected = (1..=hz / 2).find_map(|i| {
                let t = i as f32 / hz as f32;
                frame.lever = (t >= 0.1).then_some(4);
                s.update(t, frame).map(|gear| (t, gear))
            });
            let (time, gear) = selected.expect("third before releasing the clutch");
            assert_eq!(gear, 4);
            assert!(time > 0.3);
        }
    }

    #[test]
    fn oil_drag_resists_spinning_the_shaft_up_for_a_downshift() {
        let mut s = shifter(Engagement::Synchro);
        s.update(0.0, inputs(None, NEUTRAL, rpm(4000.0)));
        let second = Inputs {
            clutch: 1.0,
            ratios: Some(Ratios { drive_speed: rpm(2500.0), ..ratios() }),
            ..inputs(Some(3), NEUTRAL, rpm(4000.0))
        };
        assert_eq!(s.update(0.1, second), None);
        assert_eq!(s.update(0.15, second), None);
        assert_eq!(s.update(0.25, second), Some(3));
    }

    #[test]
    fn a_dog_box_goes_in_with_the_clutch_or_close_revs() {
        let mut s = shifter(Engagement::Dog);
        assert_eq!(s.update(0.0, Inputs { clutch: 1.0, ..inputs(Some(2), NEUTRAL, 80.0) }), Some(2));
        let mut s = shifter(Engagement::Dog);
        // 3rd wants 150: 200 is 477 rpm off, in the window.
        assert_eq!(s.update(0.0, inputs(Some(4), NEUTRAL, 200.0)), Some(4));
        let mut s = shifter(Engagement::Dog);
        assert_eq!(s.update(0.0, inputs(Some(4), NEUTRAL, 250.0)), None);
        assert!(s.grind().is_some());
    }

    /// The lever in reverse, out of gear, the engine at 1100 rpm and the car rolling at `drive_speed` (reverse turns
    /// the shaft at three times it).
    fn reverse(clutch: f32, drive_speed: f32) -> Inputs {
        let ratios = Some(Ratios { drive_speed, ..ratios() });
        Inputs { clutch, ratios, ..inputs(Some(REVERSE), NEUTRAL, rpm(1100.0)) }
    }

    /// How long the clutch is in until reverse goes in, the shaft at `shaft` rpm to start with; `None` after 10 s.
    fn reverse_wait(engagement: Engagement, shaft: f32, drive_speed: f32) -> Option<f32> {
        let mut s = shifter(engagement);
        s.update(0.0, Inputs { lever: None, engine_speed: rpm(shaft), ..reverse(0.0, drive_speed) });
        (1..1000).map(|i| i as f32 * 0.01).find(|&t| {
            let select = s.update(t, reverse(1.0, drive_speed));
            assert_eq!(select.is_none(), s.grind().is_some());
            select == Some(REVERSE)
        })
    }

    #[test]
    fn reverse_in_a_synchro_box_waits_for_the_shaft() {
        let wait = |shaft, drive_speed| reverse_wait(Engagement::Synchro, shaft, drive_speed);
        assert!((1.4..1.6).contains(&wait(1100.0, 0.0).unwrap()));
        assert!((2.9..3.2).contains(&wait(3000.0, 0.0).unwrap()));
        // Rolling forward it takes longer, and faster than walking pace it grinds on.
        assert!(wait(1100.0, rpm(80.0)).unwrap() > 2.0);
        assert_eq!(wait(1100.0, rpm(150.0)), None);
        // Rolling backwards it takes less, however fast.
        assert!(wait(1100.0, rpm(-80.0)).unwrap() < 1.0);
        assert!(wait(1100.0, rpm(-1000.0)).unwrap() < 0.05);
        // A forward gear first stops the shaft: then reverse goes in at once.
        let mut s = shifter(Engagement::Synchro);
        let first = Inputs { lever: Some(2), ..reverse(1.0, 0.0) };
        assert_eq!(s.update(0.0, reverse(0.0, 0.0)), None);
        assert_eq!(s.update(0.05, first), None);
        assert_eq!(s.update(0.15, first), Some(2));
        assert_eq!(s.update(0.2, Inputs { engaged: 2, ..reverse(1.0, 0.0) }), Some(NEUTRAL));
        assert_eq!(s.update(0.3, reverse(1.0, 0.0)), Some(REVERSE));
    }

    #[test]
    fn reverse_in_a_dog_box_goes_in_at_walking_pace() {
        for drive_speed in [0.0, rpm(120.0), rpm(-120.0), rpm(-1000.0)] {
            assert_eq!(reverse_wait(Engagement::Dog, 3000.0, drive_speed), Some(0.01));
        }
        assert_eq!(reverse_wait(Engagement::Dog, 1100.0, rpm(150.0)), None);
    }

    #[test]
    fn reverse_without_the_clutch_needs_matched_revs() {
        for engagement in [Engagement::Synchro, Engagement::Dog] {
            // At a standstill the idling engine grinds; rolling back at the engine's speed it goes in.
            let mut s = shifter(engagement);
            assert_eq!(s.update(0.0, reverse(0.0, 0.0)), None);
            assert!(s.grind().is_some());
            assert_eq!(s.update(0.1, reverse(0.0, rpm(-1000.0))), None);
            assert_eq!(s.update(0.2, reverse(0.0, rpm(-350.0))), Some(REVERSE));
        }
    }

    #[test]
    fn out_of_gear() {
        // Without the auto neutral the gear stays in.
        let mut s = Shifter { auto_neutral: false, ..shifter(Engagement::Synchro) };
        assert_eq!(s.update(0.0, inputs(None, 3, 200.0)), None);
        // Before the first frame nothing happens; a gear the car does not have stays out.
        let mut s = shifter(Engagement::Synchro);
        assert_eq!(s.update(0.0, Inputs { ratios: None, ..inputs(None, 3, 200.0) }), None);
        assert_eq!(s.update(0.1, Inputs { clutch: 1.0, ..inputs(Some(7), NEUTRAL, 100.0) }), None);
        assert_eq!(s.grind(), None);
    }

    #[test]
    fn realistic_shifting_takes_the_gearbox_s_own_actions() {
        let (h, sequential) = (CarBox::default(), CarBox { sequential: true, ..CarBox::default() });
        assert_eq!(Shifting::Simplified.takes(sequential, true), Takes::All);
        assert_eq!(Shifting::Realistic.takes(h, true), Takes::Lever);
        assert_eq!(Shifting::Realistic.takes(h, false), Takes::UpDown);
        assert_eq!(Shifting::Realistic.takes(sequential, true), Takes::UpDown);
        let kept = |takes: Takes| {
            let mut c = Controls { flags: GEAR_UP | 0x20, gears_held: 4, gears_bound: 0xff, ..Controls::default() };
            takes.keep(&mut c);
            (c.flags, c.gears_held, c.gears_bound)
        };
        assert_eq!(kept(Takes::All), (GEAR_UP | 0x20, 4, 0xff));
        assert_eq!(kept(Takes::Lever), (0x20, 0, 0));
        assert_eq!(kept(Takes::UpDown), (GEAR_UP | 0x20, 0, 0));
        // Only the actions the drive does not take are refused.
        let refused =
            |takes: Takes| [Action::GearUp, Action::Gear1, Action::Camera].map(|a| takes.refusal(a).is_some());
        assert_eq!(refused(Takes::All), [false; 3]);
        assert_eq!(refused(Takes::Lever), [true, false, false]);
        assert_eq!(refused(Takes::UpDown), [false, true, false]);
        for shifting in Shifting::ALL {
            assert_eq!(Shifting::parse(shifting.name()), Some(shifting));
        }
    }

    #[test]
    fn the_lever() {
        let held = |words: &'static [u8]| move |w: u8| words.contains(&w);
        assert_eq!(lever(held(&[])), None);
        assert_eq!(lever(held(&[2])), Some(2));
        assert_eq!(lever(held(&[0])), Some(0));
        assert_eq!(lever(held(&[4, 0])), Some(4));
    }

    #[test]
    fn gearbox_args() {
        let dog = CarBox { engagement: Engagement::Dog, sequential: false };
        for car in [CarBox::default(), dog, CarBox { sequential: true, ..CarBox::default() }] {
            assert_eq!(CarBox::parse_arg(car.arg()), Some(car));
        }
        assert_eq!(CarBox::parse_arg("dog,dogleg"), None);
    }
}
