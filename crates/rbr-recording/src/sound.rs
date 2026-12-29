//! What the gameplay sound hears of one live answer ([`Inputs`]): the car ([`crate::car::CarState`]) with the callouts, the
//! countdown and what happened in its steps.

use crate::car::CarState;
use crate::course::Course;
use crate::detach::PartPose;
use crate::live::{Record, Records};
use crate::pacenote::Callout;
use crate::particles::{CarDamage, Event, Events, TyrePayloads};
use crate::race::RaceHud;
use crate::signals::Signals;

/// What the sound takes from one live answer. The signals, the callouts and the impacts are the answer's events, the rest
/// its state ([`Inputs::again`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inputs {
    pub car: CarState,
    pub signals: Signals,
    pub callouts: Vec<Callout>,
    /// The start countdown (HUD +0x244), when the answer has the race clock.
    pub countdown: Option<f32>,
    /// The race clock (HUD +0x140), when the answer has it.
    pub race_time: Option<f32>,
    /// Each wheel's last `CSigTireParticles` splash level of the step (+0x98, what `CTireSnd::M6560` 0x4d6560
    /// keeps), when the step emitted one.
    pub splash: [Option<f32>; 4],
    /// The `CSigCarDamage` emits of the answer's steps, in order.
    pub impacts: Vec<CarDamage>,
    /// The left and right door are in the DET1 record: detached and awake. `CHingedRigidBody::SimFB40` (0x51fb40)
    /// emits each step whether its body is still on the car (`+0x650`, cleared on the detach), which the sound
    /// keeps (`CCarSound::SetPair` 0x4ac220); DET1 leaves out a part once it sleeps, so the sound latches it.
    pub doors_off: [bool; 2],
    /// The car's driveline distance, for a co-driver mod's notes, when the answer has it and the car is on
    /// the driveline.
    pub driveline: Option<f32>,
}

impl Inputs {
    /// The inputs from an answer's records; `None` without a car. A record that does not read counts as none.
    pub fn of(records: &Records) -> Option<Inputs> {
        fn find<R: Record>(records: &Records) -> Option<R> {
            records.get().ok().flatten()
        }
        let mut splash = [None; 4];
        for tyre in find::<TyrePayloads>(records).unwrap_or_default().tyres() {
            if let Some(s) = splash.get_mut(tyre.wheel as usize) {
                *s = Some(tyre.splash);
            }
        }
        let hit = |event| if let Event::CarDamage(hit) = event { Some(hit) } else { None };
        let impacts = find::<Events>(records).unwrap_or_default().known().into_iter().filter_map(hit).collect();
        let mut doors_off = [false; 2];
        for part in find::<Vec<PartPose>>(records).unwrap_or_default() {
            if let Some(door) = doors_off.get_mut(part.part as usize) {
                *door = true;
            }
        }
        let race = find::<RaceHud>(records);
        Some(Inputs {
            car: find(records)?,
            signals: find(records).unwrap_or_default(),
            callouts: find(records).unwrap_or_default(),
            countdown: race.map(|race| race.countdown),
            race_time: race.map(|race| race.time),
            splash,
            impacts,
            doors_off,
            driveline: find::<Course>(records).and_then(|course| course.distance),
        })
    }

    /// The inputs for another period of the same answer (a frame longer than one period is stepped once a period):
    /// its state without its events, which the first period took.
    pub fn again(&self) -> Inputs {
        Inputs { signals: Signals::default(), callouts: Vec::new(), impacts: Vec::new(), ..self.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::particles::CAR_DAMAGE;

    #[test]
    fn an_answer_s_impacts_are_its_damage_emits_and_another_period_has_no_events() {
        let hit = CarDamage { code: 0, kind: 1, index: 0, force: 900.0, at: [0.0; 3] };
        let signals = Signals { fires: 1, speech: 1 << 8, ..Signals::default() };
        let mut records = Records::default();
        assert_eq!(Inputs::of(&records), None, "no car");
        records.push(&CarState::default());
        records.push(&signals);
        records.push(&Events(vec![(CAR_DAMAGE, hit.payload())]));
        let inputs = Inputs::of(&records).unwrap();
        assert_eq!(inputs.impacts.iter().map(|h| h.force).collect::<Vec<_>>(), [900.0]);
        let again = inputs.again();
        assert!(again.impacts.is_empty() && again.callouts.is_empty());
        assert_eq!(again.signals, Signals::default());
        assert_eq!(Inputs { signals, impacts: inputs.impacts.clone(), ..again }, inputs, "the state is kept");
    }
}
