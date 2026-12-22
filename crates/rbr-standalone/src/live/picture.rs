//! What a live answer carries besides the frame: the HUD, damage, particle, sound, pace-note, split, dash, gearbox,
//! shift-point and scenery records of a step (`super::Live` writes them), read from the Rust physics' memory and the game.

use rbr_formats::markers::{MarkerKey, TAG_FINISH, TAG_SPLIT, TAG_START};
use rbr_formats::times::StageTimes;
use rbr_formats::trk::DriveLineRecord;
use rbr_gameplay::driveline;
use rbr_gameplay::game::Game;
use rbr_gameplay::markers::{self, MarkerEvent, MarkerTicker, PaceCallout, FIRED};
use rbr_gameplay::race_clock::RaceClock;
use rbr_gameplay::result::Outcome;
use rbr_physics::spring_damper::DamperSignal;
use rbr_recording::damage::{self, Damage};
use rbr_recording::dash::{Dash, StackKey};
use rbr_recording::detach;
use rbr_recording::ffb::Steering;
use rbr_recording::flow::Flow;
use rbr_recording::gearbox::Gearbox;
use rbr_recording::hub;
use rbr_recording::hud::{Hud, RaceHud};
use rbr_recording::live as records;
use rbr_recording::pacenote::{self, Callout};
use rbr_recording::particles::{self, PAYLOAD_BYTES};
use rbr_recording::shift::ShiftPoints;
use rbr_recording::sound::{self, Sound, TyreMax, DAMPER_WORDS, MODEL_ANTI_LAG};
use rbr_recording::splits::{Split, Splits};
use rbr_recording::tyre::{self, Tyre};

use crate::saves::Saves;
use crate::stage::StageData;

/// What the viewer draws from one step: the car and wheel bytes, the HUD record (HUD2, with the race clock), the
/// damage record and the step's tyre-particle payloads (PTC1, `rbr_recording::particles`).
#[derive(Clone, Default)]
pub struct Picture {
    pub body: Vec<u8>,
    pub hud: Vec<u8>,
    pub damage: Vec<u8>,
    pub tyres: Vec<u8>,
    /// The step's other particle signals (PEV1, `rbr_recording::particles::events_record`).
    pub events: Vec<u8>,
    pub detached: Vec<u8>,
    /// The attached doors' hinge angles (DOR1, [`rbr_physics::step::read::door_angles`]).
    pub doors: Vec<u8>,
    pub splits: Vec<u8>,
    pub steering: Vec<u8>,
    pub scenery: Vec<rbr_physics::step::read::InteractivePose>,
    pub sound: Vec<u8>,
    pub pace: Vec<u8>,
    pub dash: Vec<u8>,
    /// FLW1: the step's race-flow events.
    pub flow: Vec<u8>,
    /// The tagged NSD1 record under NGP (NGP.dll's sound words), empty under 1.02.
    pub ngp_sound: Vec<u8>,
    /// GBX1: the gear ratios and the drive speed (`gearbox`), then SHF1: the shift points (`shift_points`).
    pub gearbox: Vec<u8>,
    /// HUB1: each tyre's `HubOffset` and the model's root (`car_hub`), then TYR1: its temperatures (`tyre_temperatures`).
    pub hub: Vec<u8>,
    /// The tagged FMB1 record: what NGP's FMOD block takes from the car beyond SND1 (`rbr_recording::sound::FmodBlock`).
    pub fmod_block: Vec<u8>,
    /// The tagged CDM1 record: the damage handler's carried words, for the HUD's car status.
    pub carried: Vec<u8>,
}

/// The split record after a step: the stage result's splits with the reference times (`rbr_recording::splits`).
pub fn split_record(game: &Game, stage: &StageData, saves: Option<&Saves>) -> Splits {
    let result = game.result();
    let card = game.time_card();
    // The stage record's row before the race (equal to times.ini's until a record is set), else times.ini's.
    let reference = saves
        .map(|s| s.reference())
        .map(|[first, second, finish]| StageTimes { stage: stage.number, splits: [first, second], finish })
        .or(stage.reference);
    let reference = reference.as_ref();
    Splits {
        finished: result.outcome == Outcome::Finished,
        over: game.flow().end().is_some(),
        retired: result.outcome == Outcome::Retired,
        // The card's clock stops at the finish, as `TimeCard::elapsed` does.
        elapsed: (card.finish_time.unwrap_or(game.elapsed()) - card.origin) as f32,
        race_time: game.race_clock().time,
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

/// SND1's damper words and strut velocities for a frame: each wheel's emitted damper payload, falling back to its
/// image words for a strut with no event ([`rbr_physics::step::read::damper_frame`]).
pub fn damper_frame(
    runner: &rbr_physics::step::runner::Runner,
    events: &[(u32, DamperSignal)],
) -> ([[u32; DAMPER_WORDS]; 4], [f32; 4]) {
    rbr_physics::step::read::damper_frame(runner, events)
}

impl Picture {
    #[allow(clippy::too_many_arguments)]
    pub fn of(
        runner: &rbr_physics::step::runner::Runner,
        rooted: bool,
        race: RaceHud,
        splits: &Splits,
        interactive_handle_end: u32,
        tyres: &[[u8; PAYLOAD_BYTES]],
        detach: &[(u32, u32)],
        dampers: ([[u32; DAMPER_WORDS]; 4], [f32; 4]),
    ) -> Self {
        Self {
            body: rbr_physics::step::read::frame_bytes(runner),
            ..Self::parked(runner, rooted, race, splits, interactive_handle_end, tyres, detach, dampers)
        }
    }

    /// [`Picture::of`] without the body record (empty): the picture [`Picture::with_physical`] takes, which lays its
    /// car's own body over the parked NGP car's, so reading the NGP car's body words (the largest part of a picture)
    /// would be thrown away.
    #[allow(clippy::too_many_arguments)]
    pub fn parked(
        runner: &rbr_physics::step::runner::Runner,
        rooted: bool,
        race: RaceHud,
        splits: &Splits,
        interactive_handle_end: u32,
        tyres: &[[u8; PAYLOAD_BYTES]],
        detach: &[(u32, u32)],
        dampers: ([[u32; DAMPER_WORDS]; 4], [f32; 4]),
    ) -> Self {
        let hud = Hud {
            gear: hud_gear(runner),
            engine_speed: rbr_physics::step::read::hud_engine_speed(runner),
            speed: rbr_physics::step::read::car_speed(runner),
            race: Some(race),
        };
        let damage = Damage { zones: rbr_physics::step::read::damage_zones(runner) };
        Self {
            body: Vec::new(),
            hud: hud.to_bytes(),
            damage: damage.to_bytes(),
            tyres: particles::record(tyres),
            events: particles::events_record(&[]),
            detached: detach::to_bytes(&rbr_physics::step::read::detached_poses(runner, detach)),
            doors: detach::door_angles_to_bytes(&rbr_physics::step::read::door_angles(runner)),
            splits: splits.to_bytes(),
            steering: Steering {
                force: rbr_physics::step::read::picture_steering_force(runner),
                surface: Some(rbr_physics::step::read::surface_index(runner)),
            }
            .to_bytes(),
            scenery: rbr_physics::step::read::interactive_poses(runner, interactive_handle_end),
            sound: rbr_physics::step::read::sound_record(runner, dampers).to_bytes(),
            pace: pacenote::to_bytes(&[]),
            dash: Dash::default().to_bytes(),
            flow: Flow::default().to_bytes(),
            ngp_sound: rbr_physics::step::read::ngp_sound_record(runner),
            gearbox: [gearbox(runner).to_bytes(), shift_points(runner).to_bytes()].concat(),
            hub: [hub::record(car_hub(runner, rooted)), tyre::record(tyre_temperatures(runner))].concat(),
            fmod_block: {
                let block = rbr_physics::step::read::fmod_block(runner);
                let mut out = Vec::new();
                records::write_record(&mut out, sound::FMB1, &block.to_bytes());
                out
            },
            carried: {
                let mut out = Vec::new();
                records::write_record(
                    &mut out,
                    damage::CDM1,
                    &rbr_physics::step::read::carried_damage(runner).to_bytes(),
                );
                out
            },
        }
    }
}

impl Picture {
    /// The picture of our physical car: every record from the car, the race's clock and the splits, none from NGP's car.
    /// The frame's car and wheel blocks, the moved props' poses (SCN1), the HUD, the wheel force and the race's surface
    /// index, the sound (the engine's turbo words from the model), the gearbox and shift points, the FMOD block, the
    /// healthy sensors, no hub offsets (our wheel anchors are the tyres' centres), the tyres' temperatures and wear (TYR1,
    /// [`crate::physics::physical::Physical::tyres`]), the dents and carried words of the car's own damage (a healthy car's
    /// without any), no detached part (none detaches) and both doors attached at their rest angle.
    pub fn physical(car: &crate::physics::physical::Physical, rooted: bool, race: RaceHud, splits: &Splits) -> Self {
        use rerbr_car_contract::CarPhysics;
        let root = rooted.then(|| car.car.body().cg.map(|v| -v));
        let hub = [hub::record(hub::Hub { offsets: [0.0; 4], root }), tyre::record(car.tyres())].concat();
        // The turbo words (shaft, boost, blow-off, anti-lag) are the engine model's telemetry.
        let mut sound = car.sound();
        let (telemetry, turbo) = car.car.engine_telemetry();
        if turbo {
            model_turbo(&mut sound, &telemetry);
        }
        let mut fmod_block = Vec::new();
        records::write_record(&mut fmod_block, sound::FMB1, &car.fmod_block().to_bytes());
        let (zones, carried) = match car.damage() {
            Some(d) => (d.dents(), d.carried()),
            None => ([0.0; rbr_recording::damage::ZONES], Default::default()),
        };
        let mut carried_record = Vec::new();
        records::write_record(&mut carried_record, damage::CDM1, &carried.to_bytes());
        let doors: Vec<_> = (0..2).map(|part| detach::DoorAngle { part, angle: detach::DOOR_REST_ANGLE }).collect();
        Self {
            body: car.frame_bytes(),
            hud: car.hud(race).to_bytes(),
            damage: Damage { zones }.to_bytes(),
            tyres: particles::record(&[]),
            events: particles::events_record(&[]),
            detached: detach::to_bytes(&[]),
            doors: detach::door_angles_to_bytes(&doors),
            splits: splits.to_bytes(),
            steering: car.steering(),
            scenery: car.prop_poses(),
            sound: sound.to_bytes(),
            pace: pacenote::to_bytes(&[]),
            dash: Dash::default().to_bytes(),
            flow: Flow::default().to_bytes(),
            ngp_sound: car.ngp_sound(),
            gearbox: [car.gearbox().to_bytes(), car.shift_points().to_bytes()].concat(),
            hub,
            fmod_block,
            carried: carried_record,
        }
    }
}

/// NGP's tyres on its car, and its model where it is `rooted` ([`crate::boot::Race::at_model_origin`]), for HUB1.
fn car_hub(runner: &rbr_physics::step::runner::Runner, rooted: bool) -> hub::Hub {
    let root = rooted.then(|| rbr_physics::step::read::model_root(runner));
    hub::Hub { offsets: hub_offsets(runner), root }
}

/// Each wheel's tyre `HubOffset` ([`rbr_physics::step::read::hub_offsets`]); 0 for a wheel not built.
pub fn hub_offsets(runner: &rbr_physics::step::runner::Runner) -> [f32; 4] {
    rbr_physics::step::read::hub_offsets(runner)
}

/// Each wheel's tyre temperatures and wear for the HUD (TYR1)
/// ([`rbr_physics::step::read::tyre_temperatures`]); zeros for a wheel not built.
pub fn tyre_temperatures(runner: &rbr_physics::step::runner::Runner) -> [Tyre; 4] {
    rbr_physics::step::read::tyre_temperatures(runner)
}

/// The gear the HUD shows ([`rbr_physics::step::read::hud_gear`]).
pub fn hud_gear(runner: &rbr_physics::step::runner::Runner) -> u32 {
    rbr_physics::step::read::hud_gear(runner)
}

/// The GBX1 record after the step ([`rbr_physics::step::read::gearbox`]).
pub fn gearbox(runner: &rbr_physics::step::runner::Runner) -> Gearbox {
    rbr_physics::step::read::gearbox(runner)
}

/// The SHF1 record after the step ([`rbr_physics::step::read::shift_points`]).
pub fn shift_points(runner: &rbr_physics::step::runner::Runner) -> ShiftPoints {
    rbr_physics::step::read::shift_points(runner)
}

/// The 1.02 sim's turbo speed over the model's on one drive, so the whine keeps the pitch range `rbr-sound`'s constants
/// were set for: 0.79 at the median, 0.78 at the 99th percentile (Fiesta Rally2, track-11_O, 90 s of autopilot under
/// `--physics experimental`, both read from the same run; `notes/sound.md`). The model's shaft runs faster (its design
/// speed, `rbr_engine::turbo::OMEGA_STAR`, is a guess).
const MODEL_TURBO_SPEED: f32 = 0.78;
/// The blow-off valve's lift fully open in the 1.02 sim's units (state `+0x48`, `TurboBlowOffCoefficient_NGP`): 1e-4 on
/// the Fiesta Rally2, as SND1 `p[7]` reads with the valve open.
const BLOW_OFF_LIFT: f32 = 1e-4;

/// SND1's turbo words from the engine model's telemetry instead of the 1.02 engine sim's turbo, which runs beside the
/// model and knows nothing of its boost (ReRBR experimental physics), in the 1.02 sim's units (`Sim7D30` 0x517d30):
/// `p[2]` the shaft speed (scaled), `p[3]` the boost over the air, `p[7]` the blow-off valve's lift and `p[6]` its
/// flow, `(boost - air) * lift * 0.05` as the 1.02 sim's; `p[4]` [`MODEL_ANTI_LAG`] while the model's anti-lag runs
/// (`rbr-sound` plays its pops from it), the 1.02 sim's misfire word otherwise.
pub(super) fn model_turbo(sound: &mut Sound, model: &rbr_engine::Telemetry) {
    let air = if model.air_pressure > 0.0 { model.air_pressure } else { model.boost_pressure.max(1.0) };
    let lift = model.blow_off * BLOW_OFF_LIFT;
    let mut set = |i: usize, v: f32| sound.engine[i] = v.to_bits();
    set(2, model.turbo_speed * MODEL_TURBO_SPEED);
    set(3, model.boost_pressure / air);
    set(6, (model.boost_pressure - air).max(0.0) * lift * 0.05);
    set(7, lift);
    if model.anti_lag {
        set(4, MODEL_ANTI_LAG);
    }
}

/// The SND1 payload `sound` with the step's `CSigEngineFire` emits and `CSigCarDamageSpeech` codes, and the frame's
/// tyre block word 1.
pub fn with_emits(sound: &[u8], fires: u32, speech: u32, tyre_max: TyreMax) -> Vec<u8> {
    match Sound::from_bytes(sound) {
        Some(sound) => {
            let mut sound = Sound { fires, speech, ..sound };
            tyre_max.apply(&mut sound);
            sound.to_bytes()
        }
        None => sound.to_vec(),
    }
}

/// The SND1 payload `sound` with the physical car's damage emits: its engine fires and speech codes added to the
/// record's (the tyre block's word 1 stays as the physical car's sound made it).
pub fn with_damage_emits(sound: &[u8], fires: u32, speech: u32) -> Vec<u8> {
    match Sound::from_bytes(sound) {
        Some(sound) => Sound { fires: sound.fires + fires, speech: sound.speech | speech, ..sound }.to_bytes(),
        None => sound.to_vec(),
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
        battery: state.battery * sound::BATTERY_SCALE,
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
        time: clock.time,
        countdown: clock.countdown,
        penalties,
        running: clock.running,
        jump_start: clock.jumped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbr_physics::mem::Mem;
    use rbr_physics::spring_damper::DamperSignal;
    use rbr_physics::step::runner::CAR_PTR;
    use rbr_recording::sound::{CAR_WHEELS, WHEEL_STRUT, WHEEL_STRUT_VELOCITY};

    #[test]
    fn the_model_s_turbo_takes_the_turbo_words_in_the_1_02_sim_s_units() {
        let sound = Sound { engine: std::array::from_fn(|i| (100.0 + i as f32).to_bits()), ..Sound::default() };
        let model = rbr_engine::Telemetry {
            boost_pressure: 2.5e5,
            air_pressure: 1e5,
            turbo_speed: 9000.0,
            blow_off: 0.5,
            anti_lag: true,
            cut: 1.0,
            ..rbr_engine::Telemetry::default()
        };
        let mut got = sound;
        model_turbo(&mut got, &model);
        let word = |s: &Sound, i: usize| f32::from_bits(s.engine[i]);
        assert_eq!(word(&got, 2), 9000.0 * MODEL_TURBO_SPEED);
        assert_eq!(word(&got, 3), 2.5);
        assert_eq!(word(&got, 4), MODEL_ANTI_LAG);
        assert_eq!(word(&got, 6), 1.5e5 * 0.5 * BLOW_OFF_LIFT * 0.05);
        assert_eq!(word(&got, 7), 0.5 * BLOW_OFF_LIFT);
        for i in [0, 1, 5, 8, 9, 10, 11] {
            assert_eq!(got.engine[i], sound.engine[i], "word {i}");
        }
        // Anti-lag runs whether or not the step cuts an event; outside it the misfire word is the 1.02 sim's.
        model_turbo(&mut got, &rbr_engine::Telemetry { cut: 0.0, ..model });
        assert_eq!(word(&got, 4), MODEL_ANTI_LAG);
        let mut got = sound;
        model_turbo(&mut got, &rbr_engine::Telemetry { anti_lag: false, ..model });
        assert_eq!(got.engine[4], sound.engine[4]);
        // Before the model's first step (no air yet) the boost reads as the air's.
        model_turbo(&mut got, &rbr_engine::Telemetry { air_pressure: 0.0, blow_off: 1.0, ..model });
        assert_eq!((word(&got, 3), word(&got, 6)), (1.0, 0.0));
    }

    #[test]
    fn damper_frame_prefers_emitted_payloads_and_falls_back_to_memory() {
        let mut mem = Mem::new();
        let car = 0x10000;
        mem.map(CAR_PTR, &[0; 4]);
        mem.set_u32(CAR_PTR, car);
        mem.map(car, &[0; 0x500]);
        let wheels = [0x20000, 0x21000, 0x22000, 0x23000];
        for (k, wheel) in wheels.iter().enumerate() {
            mem.map(*wheel, &[0; 0x1000]);
            mem.set_u32(car + CAR_WHEELS + 4 * k as u32, *wheel);
        }
        // Wheel 0 keeps its memory words: no event for its strut.
        for (i, word) in [11u32, 12, 13, 14, 15].iter().enumerate() {
            mem.set_u32(wheels[0] + WHEEL_STRUT + 0x1c + 4 * i as u32, *word);
        }
        mem.set_f32(wheels[0] + WHEEL_STRUT_VELOCITY, 2.5);
        let signal =
            DamperSignal { owner_id: 7, peak_velocity: 3.5, bump_velocity: 0.5, droop_velocity: -0.25, valid: 1 };
        let events = [(wheels[1] + WHEEL_STRUT, signal)];
        let (words, velocity) = rbr_physics::step::read::damper_frame_mem(&mem, &events);
        assert_eq!(words[0], [11, 12, 13, 14, 15]);
        assert_eq!(velocity[0], 2.5);
        assert_eq!(words[1], [7, 3.5f32.to_bits(), 0.5f32.to_bits(), (-0.25f32).to_bits(), 1]);
        assert_eq!(velocity[1], 3.5);
        assert_eq!(words[2], [0; DAMPER_WORDS]);
    }
}
