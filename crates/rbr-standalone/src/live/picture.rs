//! What a live answer carries (`super::Live` writes it): the car, the race's clock, the course, the splits, the pace notes
//! and what the steps emitted, read from the physics and the game.

use rbr_formats::markers::{MarkerKey, TAG_FINISH, TAG_SPLIT, TAG_START};
use rbr_formats::times::StageTimes;
use rbr_formats::trk::DriveLineRecord;
use rbr_gameplay::car_damage::CarriedDamage;
use rbr_gameplay::driveline;
use rbr_gameplay::game::Game;
use rbr_gameplay::markers::{self, MarkerEvent, MarkerTicker, PaceCallout, FIRED};
use rbr_gameplay::race_clock::RaceClock;
use rbr_gameplay::result::Outcome;
use rbr_physics::spring_damper::DamperSignal;
use rbr_physics::step::read;
use rbr_recording::car::{Body, CarState};
use rbr_recording::course::{Course, StackKey};
use rbr_recording::detach::{DoorAngle, PartPose};
use rbr_recording::ffb::Steering;
use rbr_recording::flow::Flow;
use rbr_recording::pacenote::Callout;
use rbr_recording::particles::{Events, TyrePayloads, ENGINE_NOISE, EXHAUST, LIGHTS, PAYLOAD_BYTES};
use rbr_recording::race::RaceHud;
use rbr_recording::signals::Signals;
use rbr_recording::splits::{Split, Splits};

use crate::physics::physical::Physical;
use crate::saves::Saves;
use crate::stage::StageData;

/// What the viewer draws from one answer's steps: the car's state after them, and the events they emitted, which
/// [`Picture::drop_events`] clears.
#[derive(Clone, Default)]
pub struct Picture {
    pub car: CarState,
    pub race: RaceHud,
    pub signals: Signals,
    pub course: Course,
    pub tyres: TyrePayloads,
    pub events: Events,
    pub detached: Vec<PartPose>,
    pub doors: Vec<DoorAngle>,
    pub splits: Splits,
    pub steering: Steering,
    pub scenery: Vec<rbr_physics::step::read::InteractivePose>,
    pub pace: Vec<Callout>,
    pub flow: Flow,
    pub carried: CarriedDamage,
}

/// The split record after a step: the stage result's splits with the reference times (`rbr_recording::splits`).
pub fn split_record(game: &Game, stage: &StageData, saves: Option<&Saves>) -> Splits {
    let result = game.result();
    let card = game.time_card();
    // The stage record's row before the race (equal to times.ini's until a record is set), else times.ini's.
    let reference = saves
        .and_then(|s| s.reference())
        .map(|[first, second, finish]| StageTimes { stage: stage.number, splits: [first, second], finish })
        .or(stage.reference);
    let reference = reference.as_ref();
    Splits {
        finished: result.outcome == Outcome::Finished,
        over: game.flow().end().is_some(),
        retired: result.outcome == Outcome::Retired,
        // The card's clock stops at the finish, as `TimeCard::elapsed` does.
        elapsed: (card.finish_time.unwrap_or(game.elapsed()) - card.origin) as f32,
        race_time: game.race_clock().time as f32,
        penalties: result.penalties,
        reference_finish: reference.map(|r| r.finish),
        splits: result
            .splits
            .iter()
            .enumerate()
            .map(|(i, &time)| Split { time, reference: reference.and_then(|r| r.splits.get(i).copied()) })
            .collect(),
        standing: saves.map(Saves::standing),
    }
}

impl Picture {
    #[allow(clippy::too_many_arguments)]
    pub fn of(
        runner: &rbr_physics::step::runner::Runner,
        race: RaceHud,
        splits: Splits,
        interactive_handle_end: u32,
        tyres: Vec<[u8; PAYLOAD_BYTES]>,
        detach: &[(u32, u32)],
        dampers: [(f32, DamperSignal); 4],
    ) -> Self {
        Self {
            car: read::car_record(runner, dampers),
            race,
            tyres: TyrePayloads(tyres),
            detached: read::detached_poses(runner, detach),
            doors: read::door_angles(runner),
            splits,
            steering: Steering {
                force: read::picture_steering_force(runner),
                surface: Some(read::surface_index(runner)),
            },
            scenery: read::interactive_poses(runner, interactive_handle_end),
            carried: read::carried_damage(runner),
            ..Self::default()
        }
    }

    /// Leaves the car as it stands without what happened to it, for an answer no step ran for: the tyres' particles,
    /// the impacts, bushes, engine fires and rims on the ground, the signals, the callouts and the race flow's events. The engine's noise, the exhaust and the lamps are the car's state.
    pub fn drop_events(&mut self) {
        self.tyres.0.clear();
        self.events.0.retain(|(kind, _)| matches!(*kind, ENGINE_NOISE | EXHAUST | LIGHTS));
        self.signals = Signals::default();
        self.pace.clear();
        self.course.callouts.clear();
        self.flow = Flow::default();
    }

    /// The picture of our physical car: nothing of NGP's car. No part of it comes off, and both doors are at the angle they
    /// swing to ([`Physical::doors`]).
    pub fn physical(car: &Physical, race: RaceHud, splits: Splits) -> Self {
        Self {
            car: car.state(),
            race,
            doors: car.doors().to_vec(),
            splits,
            steering: car.steering(),
            scenery: car.prop_poses(),
            carried: car.carried_damage(),
            ..Self::default()
        }
    }
}

/// The course after a step (`rbr_recording::course`) for the car `body` tells of: its driveline distance (`track` the
/// `.trk` records, `values` their arc lengths, `keys` the stage's markers), the key distance of each of the step's
/// callouts, the wrong-way test (`M579590`), the rally false starts for the warning, the start clock and the pace stack
/// with each key's driveline point.
pub fn course(
    body: &Body,
    track: &[DriveLineRecord],
    values: &[f32],
    keys: &[MarkerKey],
    callouts: &[&PaceCallout],
    false_starts: u8,
    clock: Option<f32>,
) -> Course {
    let at = |tag| keys.iter().find(|k| k.tag == tag).map(|k| k.distance);
    let (pose, distance) = (&body.pose, driveline::sample_x(values, body.track));
    let wrong_way = driveline::sample_direction(track, body.track)
        .is_some_and(|along| driveline::wrong_way(pose.velocity, pose.rotate([0.0, 1.0, 0.0]), along));
    let stack = distance.map_or(Vec::new(), |x| {
        markers::pace_stack(keys, x)
            .into_iter()
            .map(|k| StackKey {
                tag: k.tag,
                word1: k.word1,
                distance: k.distance,
                position: point_at(track, k.distance),
            })
            .collect()
    });
    Course {
        distance,
        start: at(TAG_START),
        finish: at(TAG_FINISH),
        splits: keys.iter().filter(|k| k.tag == TAG_SPLIT).map(|k| k.distance).collect(),
        callouts: callouts.iter().map(|c| c.key.distance).collect(),
        wrong_way,
        false_starts,
        clock,
        stack,
    }
}

/// The driveline's point at the arc length `distance`: the `.trk` records' positions, interpolated between the two
/// records around it by their arc lengths. Ours (the 3D pace notes' placement; the game's 0x574440 is not ported).
pub fn point_at(track: &[DriveLineRecord], distance: f32) -> Option<[f32; 3]> {
    let next = track.iter().position(|r| r.value >= distance)?;
    let to = &track[next];
    let from = &track[next.saturating_sub(1)];
    let span = to.value - from.value;
    let t = if span > 0.0 { (distance - from.value) / span } else { 0.0 };
    let (a, b) = (from.vectors[0], to.vectors[0]);
    Some([a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t])
}

/// The step's pace-note callouts, in emit order.
pub fn pace_callouts(events: &[MarkerEvent]) -> Vec<&PaceCallout> {
    events
        .iter()
        .filter_map(|event| match event {
            MarkerEvent::PaceCallout(c) => Some(c),
            _ => None,
        })
        .collect()
}

/// The step's pace-note callouts with what the co-driver's handler looks up besides: `Game` leaves the payload's
/// `seek_d` at 0, so it is `E12_SeekD` at the callout's x here, as the original's payload has it.
pub fn callouts(events: &[MarkerEvent], markers: &MarkerTicker) -> Vec<Callout> {
    pace_callouts(events)
        .into_iter()
        .map(|c| {
            let index = markers.index_of(c.key);
            let seek_d = if c.seek_d == 0.0 { markers.seek_d(c.x) } else { c.seek_d };
            Callout {
                tag: c.key.tag,
                word1: c.key.word1 & !FIRED,
                seek_d,
                gap: index.map_or(-1.0, |i| markers.key_gap(i)),
                next_tag: index.and_then(|i| markers.next_key(i)).map_or(-1, |k| markers.keys()[k].tag as i32),
            }
        })
        .collect()
}

/// The tyre payloads of a frame of several steps: each wheel's last, in emit order. The viewer's emitters take one
/// frame's payloads as one frame of wall time (`rbr_render::particles`), so a frame sends a wheel once.
pub fn last_per_wheel(payloads: Vec<[u8; PAYLOAD_BYTES]>) -> Vec<[u8; PAYLOAD_BYTES]> {
    let wheel = |p: &[u8; PAYLOAD_BYTES]| u32::from_le_bytes(p[..4].try_into().unwrap());
    (0..payloads.len())
        .filter(|&i| payloads[i + 1..].iter().all(|q| wheel(q) != wheel(&payloads[i])))
        .map(|i| payloads[i])
        .collect()
}

/// The race clock as the HUD shows it.
pub fn race_hud(clock: RaceClock, penalties: f32) -> RaceHud {
    RaceHud {
        time: clock.time as f32,
        countdown: clock.countdown,
        penalties,
        running: clock.running,
        jump_start: clock.jumped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_recording::particles::{EVENT_PAYLOAD_BYTES, RIM};

    #[test]
    fn dropping_the_events_keeps_the_car_s_state() {
        let kinds = |p: &Picture| p.events.0.iter().map(|(kind, _)| *kind).collect::<Vec<_>>();
        let mut picture = Picture {
            tyres: TyrePayloads(vec![[1; PAYLOAD_BYTES]]),
            events: Events((1..=RIM).map(|kind| (kind, [0; EVENT_PAYLOAD_BYTES])).collect()),
            car: CarState { speed: 9.0, ..CarState::default() },
            signals: Signals { fires: 1, speech: 1 << 8, still: Some([6, 3]), problem: Some(4) },
            pace: vec![Callout::default()],
            course: Course { distance: Some(80.0), callouts: vec![50.0], ..Course::default() },
            flow: Flow { ended: true, ..Flow::default() },
            ..Picture::default()
        };
        picture.drop_events();
        assert_eq!(kinds(&picture), [ENGINE_NOISE, EXHAUST, LIGHTS]);
        assert!(picture.tyres.0.is_empty() && picture.pace.is_empty());
        assert_eq!((picture.car.speed, picture.signals), (9.0, Signals::default()));
        assert_eq!(picture.course, Course { distance: Some(80.0), ..Course::default() });
        assert_eq!(picture.flow, Flow::default());
    }
}
