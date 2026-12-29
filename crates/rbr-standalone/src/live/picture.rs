//! What a live answer carries besides the frame: the HUD, damage, particle, sound, pace-note, split, dash, gearbox,
//! shift-point and scenery records of a step (`super::Live` writes them), read from the Rust physics' memory and the game.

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
use rbr_recording::damage::Damage;
use rbr_recording::dash::{Dash, StackKey};
use rbr_recording::detach::{DoorAngle, PartPose};
use rbr_recording::ffb::Steering;
use rbr_recording::flow::Flow;
use rbr_recording::gearbox::Gearbox;
use rbr_recording::hub::Hub;
use rbr_recording::hud::{Hud, RaceHud};
use rbr_recording::pacenote::Callout;
use rbr_recording::particles::{Events, TyrePayloads, ENGINE_NOISE, EXHAUST, LIGHTS, PAYLOAD_BYTES};
use rbr_recording::shift::ShiftPoints;
use rbr_recording::sound::{Sound, BATTERY_SCALE};
use rbr_recording::splits::{Split, Splits};
use rbr_recording::tyre::Tyre;

use super::car_data::CarData;
use crate::saves::Saves;
use crate::stage::StageData;

/// What the viewer draws from one answer's steps: the car's state after them, and the events they emitted, which
/// [`Picture::drop_events`] clears.
#[derive(Clone, Default)]
pub struct Picture {
    /// The car and wheel bytes.
    pub body: Vec<u8>,
    pub hud: Hud,
    pub damage: Damage,
    pub tyres: TyrePayloads,
    pub events: Events,
    pub detached: Vec<PartPose>,
    pub doors: Vec<DoorAngle>,
    pub splits: Splits,
    pub steering: Steering,
    pub scenery: Vec<rbr_physics::step::read::InteractivePose>,
    pub sound: Sound,
    pub pace: Vec<Callout>,
    pub dash: Dash,
    pub flow: Flow,
    pub gearbox: Gearbox,
    pub shift: ShiftPoints,
    pub hub: Hub,
    pub tyre_temperatures: [Tyre; 4],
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
        let data = CarData::ngp(runner);
        Self {
            body: read::frame_bytes(runner),
            hud: data.hud(race),
            damage: Damage { zones: read::damage_zones(runner) },
            tyres: TyrePayloads(tyres),
            detached: read::detached_poses(runner, detach),
            doors: read::door_angles(runner),
            splits,
            steering: Steering {
                force: read::picture_steering_force(runner),
                surface: Some(read::surface_index(runner)),
            },
            scenery: read::interactive_poses(runner, interactive_handle_end),
            sound: read::sound_record(runner, dampers),
            gearbox: data.gearbox,
            shift: data.shift,
            hub: Hub { offsets: read::hub_offsets(runner), root: read::model_root(runner) },
            tyre_temperatures: read::tyre_temperatures(runner),
            carried: read::carried_damage(runner),
            ..Self::default()
        }
    }

    /// Leaves the car as it stands without what happened to it, for an answer no step ran for: the tyres' particles,
    /// the impacts, bushes, engine fires and rims on the ground, the sound's fires and speech codes, the callouts, the
    /// HUD's signals and the race flow's events. The engine's noise, the exhaust and the lamps are the car's state.
    pub fn drop_events(&mut self) {
        self.tyres.0.clear();
        self.events.0.retain(|(kind, _)| matches!(*kind, ENGINE_NOISE | EXHAUST | LIGHTS));
        (self.sound.fires, self.sound.speech) = (0, 0);
        self.pace.clear();
        (self.dash.still, self.dash.problem) = (None, None);
        self.dash.callouts.clear();
        self.flow = Flow::default();
    }

    /// The picture of our physical car: every record from the car, the race's clock and the splits, none from NGP's car.
    /// The frame's car and wheel blocks, the moved props' poses (SCN1), the HUD, the wheel force and the race's surface
    /// index, the sound, the gearbox and shift points, the
    /// healthy sensors, no hub offsets (our wheel anchors are the tyres' centres), the tyres' temperatures and wear (TYR1,
    /// [`crate::physics::physical::Physical::tyres`]), the dents and carried words of the car's own damage (a healthy car's
    /// without any), no detached part (none detaches) and both doors at the angle they swing to
    /// ([`crate::physics::physical::Physical::doors`]). `model_origin` is [`crate::boot::Race::model_origin`].
    pub fn physical(
        car: &crate::physics::physical::Physical,
        model_origin: f32,
        race: RaceHud,
        splits: Splits,
    ) -> Self {
        use rerbr_car_contract::CarPhysics;
        let data = CarData::physical(car);
        let cg = car.car.body().cg;
        let root = [-cg[0], -cg[1], model_origin - cg[2]];
        let (zones, carried) = match car.damage() {
            Some(d) => (d.dents(), d.carried()),
            None => ([0.0; rbr_recording::damage::ZONES], Default::default()),
        };
        Self {
            body: car.frame_bytes(),
            hud: data.hud(race),
            damage: Damage { zones },
            doors: car.doors().to_vec(),
            splits,
            steering: car.steering(),
            scenery: car.prop_poses(),
            sound: car.sound(),
            gearbox: data.gearbox,
            shift: data.shift,
            hub: Hub { offsets: [0.0; 4], root },
            tyre_temperatures: car.tyres(),
            carried,
            ..Self::default()
        }
    }
}

/// The HUD's dash values after a step (`rbr_recording::dash`): the car's driveline distance (`track` the `.trk`
/// records, `values` their arc lengths, `keys` the stage's markers), the sensor values `CCar::Sample9800` (0x4e9800)
/// packs for the lamps, the step's stand-still and car-problem payloads, the key distance of each of the step's
/// callouts, the wrong-way test (`M579590`), the rally false starts for the warning, the start clock and the pace stack
/// with each key's driveline point.
#[allow(clippy::too_many_arguments)]
pub fn dash(
    state: &rbr_physics::step::read::DashState,
    track: &[DriveLineRecord],
    values: &[f32],
    keys: &[MarkerKey],
    signals: (Option<[u32; 2]>, Option<u32>),
    callouts: &[&PaceCallout],
    false_starts: u8,
    clock: Option<f32>,
) -> Dash {
    let at = |tag| keys.iter().find(|k| k.tag == tag).map(|k| k.distance);
    let parameter = state.parameter;
    let distance = driveline::sample_x(values, parameter);
    let pose = rbr_recording::pose::CarPose {
        position: state.motion.position,
        orientation: state.motion.orientation,
        velocity: state.motion.linear_velocity,
    };
    let wrong_way = driveline::sample_direction(track, parameter)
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
    Dash {
        distance,
        start: at(TAG_START),
        finish: at(TAG_FINISH),
        water: state.water,
        brakes: state.brakes as f32,
        engine: state.engine,
        battery: state.battery * BATTERY_SCALE,
        boost: state.boost,
        engine_runs: state.engine_runs,
        still: signals.0,
        problem: signals.1,
        splits: keys.iter().filter(|k| k.tag == TAG_SPLIT).map(|k| k.distance).collect(),
        callouts: callouts.iter().map(|c| c.key.distance).collect(),
        wrong_way,
        false_starts,
        clock,
        stack,
        oil: state.oil,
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

/// The race clock as the HUD record carries it.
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
            sound: Sound { speed: 9.0, fires: 1, speech: 1 << 8, ..Sound::default() },
            pace: vec![Callout::default()],
            dash: Dash { water: 88.0, still: Some([6, 3]), problem: Some(4), callouts: vec![50.0], ..Dash::default() },
            flow: Flow { ended: true, ..Flow::default() },
            ..Picture::default()
        };
        picture.drop_events();
        assert_eq!(kinds(&picture), [ENGINE_NOISE, EXHAUST, LIGHTS]);
        assert!(picture.tyres.0.is_empty() && picture.pace.is_empty());
        assert_eq!(picture.sound, Sound { speed: 9.0, ..Sound::default() });
        assert_eq!(picture.dash, Dash { water: 88.0, ..Dash::default() });
        assert_eq!(picture.flow, Flow::default());
    }
}
