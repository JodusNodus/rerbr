//! What the gameplay sound hears of the car: one record ([`Sound`], `SND1`) of named values in real units that a live
//! stepping process writes with each frame (`rbr_recording::live`), whatever physics drives the car. The physical car
//! fills it from its own state (`rbr-standalone` `physics/physical/payload.rs`); NGP's memory words are translated in one
//! place (`rbr_physics::step::read::sound_record`). The sound code (`rbr-sound`) never knows which it was.
//!
//! [`Inputs`] is that record with the answer's other records the sound hears: the callouts, the countdown, the impacts.

use crate::dash::Dash;
use crate::detach::PartPose;
use crate::hud::Hud;
use crate::live::{flags, put, put_floats, Fields, Record, Records};
use crate::pacenote::Callout;
use crate::particles::{CarDamage, Event, Events, TyrePayloads};
use crate::WHEELS;

/// The battery's voltage over the sensor's scale (`CarSensorData` +0x30 is the scale times 12, 0x7316bc).
pub const BATTERY_SCALE: f32 = 12.0;

/// The car as the sound hears it after a frame's steps. The default is a healthy car standing in the air, its engine
/// off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sound {
    /// The car's speed, m/s.
    pub speed: f32,
    pub engine: Engine,
    pub driveline: Driveline,
    /// Front left, front right, rear left, rear right.
    pub wheels: [Wheel; WHEELS],
    /// How far the driver brakes and pulls the handbrake, 0 to 1.
    pub brake: f32,
    pub handbrake: f32,
    /// How far its bodywork's worst part is gone, 0 whole to 1 lost.
    pub bodywork: f32,
    /// The electrical system's voltage, V.
    pub battery: f32,
    /// No brake works any more.
    pub brakes_gone: bool,
    /// The coolant's temperature, °C.
    pub water: f32,
    /// The engine fires that broke out in the frame's steps, and the co-driver's damage calls they made, a bit per code
    /// (`1 << code`): the record's events ([`Inputs::again`]).
    pub fires: u32,
    pub speech: u32,
}

impl Default for Sound {
    fn default() -> Sound {
        Sound {
            speed: 0.0,
            engine: Engine::default(),
            driveline: Driveline::default(),
            wheels: Default::default(),
            brake: 0.0,
            handbrake: 0.0,
            bodywork: 0.0,
            battery: 12.0,
            brakes_gone: false,
            water: 0.0,
            fires: 0,
            speech: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Engine {
    /// rad/s.
    pub speed: f32,
    /// 0 to 1.
    pub throttle: f32,
    /// The speed it idles at, and the one under which it does not run (its voice stops), rpm.
    pub idle_rpm: f32,
    pub min_rpm: f32,
    /// How strongly the starter turns it, 0 (not at all) to 1.
    pub starter: f32,
    /// How badly it misfires, 0 to 1, and which of its cylinders fire.
    pub misfire: f32,
    pub cylinders: [bool; 4],
    /// The turbo's shaft speed, rad/s in the 1.02 engine's scale, and the charge's pressure over the air's.
    pub turbo_speed: f32,
    pub boost: f32,
    /// The flow through the blow-off valve, in the 1.02 engine's units.
    pub blow_off: f32,
    /// The anti-lag burns fuel in the exhaust to keep the turbo turning.
    pub anti_lag: bool,
    /// The steam out of a broken cooler, whole from 1.
    pub steam: f32,
}

impl Default for Engine {
    fn default() -> Engine {
        Engine {
            speed: 0.0,
            throttle: 0.0,
            idle_rpm: 0.0,
            min_rpm: 500.0,
            starter: 0.0,
            misfire: 0.0,
            cylinders: [true; 4],
            turbo_speed: 0.0,
            boost: 0.0,
            blow_off: 0.0,
            anti_lag: false,
            steam: 0.0,
        }
    }
}

/// A pair of gears in mesh.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Gears {
    /// The speed, rad/s, and the teeth of the wheel of the two that the speed is of.
    pub speed: f32,
    pub teeth: u32,
    /// The torque through them over what they whine loudest at, a little over the engine's peak.
    pub load: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Driveline {
    /// The gear in: 0 reverse, 1 neutral, 2 first.
    pub gear: i32,
    /// The gear in mesh, turning with the engine, and the final drive, turning with the driven wheels (backwards below 0).
    pub gearbox: Gears,
    pub final_drive: Gears,
    /// How far a gear is going in, 0 to 1.
    pub shift: f32,
    /// A broken gearbox's dogs: how fast they pass each other, rad/s, and how hard they grind.
    pub grind_speed: f32,
    pub grind: f32,
    /// The speed over the ground the driven wheels turn for, m/s.
    pub road_speed: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Wheel {
    /// Where it meets the road, in the world, or would if it were not in the air.
    pub at: [f32; 3],
    /// The road under it; `None` in the air.
    pub contact: Option<Contact>,
    /// Its rim's speed, m/s.
    pub rim_speed: f32,
    /// Its strut's velocity, m/s, negative compressing: the frame's peak where the physics has one.
    pub strut_velocity: f32,
    /// How fast the strut last ran into its bump stop, m/s.
    pub bump: f32,
    pub damper_broken: bool,
    /// Its broken driveshaft's speed, rad/s; 0 with the shaft whole.
    pub broken_shaft: f32,
    /// The share of its air a cut has let out of its tyre, and what its rim then carries on the ground, N.
    pub air_lost: f32,
    pub rim_load: f32,
}

/// A tyre on the ground.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Contact {
    /// The two surfaces the ground is blended from (`rbr_formats::world_tables`' ids), and the second one's share.
    pub surfaces: [u32; 2],
    pub share: f32,
    /// Its speed over the ground, m/s.
    pub speed: f32,
    /// How far the tyre is into a slide: 0 rolling, 1 at the peak of its grip, 2 all of it sliding.
    pub slide: f32,
    /// The spin its speed over the ground does not explain, rad/s.
    pub spin_slip: f32,
    /// What it carries, N.
    pub load: f32,
    /// The soil it throws, litres a second.
    pub soil: f32,
    /// How fast the ground presses the tread in, m/s: the frame's largest.
    pub press: f32,
}

/// Each wheel's [`Contact::press`] over a frame under NGP: `CScratch::FillOutputs` (0x532f10) keeps the largest
/// `(tread depth + carcass radius - c - state +0x48) / dt` of the frame's tyre steps (`v > max`, so a NaN is not kept),
/// a step without contact clears the block (0x5360c0's no-contact path), and the wheel's frame finish (`CWheel::Vf28`
/// 0x53f230, `CScratch::EmitNoise`) sends it and sets it to 0 for the next frame. The terms come from the runner
/// (`rbr_step::runner::Runner::take_tyre_terms`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TyreMax(pub [f32; 4]);

impl TyreMax {
    /// One tyre step's fold: `term` is its `FillOutputs` term, `None` without contact.
    pub fn fold(max: f32, term: Option<f32>) -> f32 {
        match term {
            Some(v) if v > max => v,
            Some(_) => max,
            None => 0.0,
        }
    }

    /// Folds in a tyre step of wheel `k`.
    pub fn add(&mut self, k: usize, term: Option<f32>) {
        if let Some(max) = self.0.get_mut(k) {
            *max = Self::fold(*max, term);
        }
    }

    /// `sound` with the frame's press at each wheel on the ground.
    pub fn apply(&self, sound: &mut Sound) {
        for (wheel, press) in sound.wheels.iter_mut().zip(self.0) {
            if let Some(contact) = &mut wheel.contact {
                contact.press = press;
            }
        }
    }
}

impl Engine {
    const ANTI_LAG: u32 = 1 << 4;

    fn write(&self, out: &mut Vec<u8>) {
        put_floats(out, [self.speed, self.throttle, self.idle_rpm, self.min_rpm, self.starter, self.misfire]);
        put_floats(out, [self.turbo_speed, self.boost, self.blow_off, self.steam]);
        let [a, b, c, d] = self.cylinders;
        put(out, [flags([(a, 1), (b, 2), (c, 4), (d, 8), (self.anti_lag, Self::ANTI_LAG)])]);
    }

    fn read(payload: &mut Fields) -> Option<Engine> {
        let [speed, throttle, idle_rpm, min_rpm, starter, misfire] = payload.f32s()?;
        let [turbo_speed, boost, blow_off, steam] = payload.f32s()?;
        let bits = payload.u32()?;
        let cylinders = std::array::from_fn(|k| bits & 1 << k != 0);
        let anti_lag = bits & Self::ANTI_LAG != 0;
        Some(Engine {
            speed,
            throttle,
            idle_rpm,
            min_rpm,
            starter,
            misfire,
            cylinders,
            turbo_speed,
            boost,
            blow_off,
            anti_lag,
            steam,
        })
    }
}

impl Gears {
    /// The gears at `speed` with `torque` through them, `full` what they whine loudest at (none known: no whine).
    pub fn new(speed: f32, teeth: u32, torque: f32, full: f32) -> Gears {
        Gears { speed, teeth, load: if full > 0.0 { torque / full } else { 0.0 } }
    }

    fn write(&self, out: &mut Vec<u8>) {
        put(out, [self.speed.to_bits(), self.teeth, self.load.to_bits()]);
    }

    fn read(payload: &mut Fields) -> Option<Gears> {
        Some(Gears { speed: payload.f32()?, teeth: payload.u32()?, load: payload.f32()? })
    }
}

impl Driveline {
    fn write(&self, out: &mut Vec<u8>) {
        put(out, [self.gear as u32]);
        self.gearbox.write(out);
        self.final_drive.write(out);
        put_floats(out, [self.shift, self.grind_speed, self.grind, self.road_speed]);
    }

    fn read(payload: &mut Fields) -> Option<Driveline> {
        let gear = payload.u32()? as i32;
        let (gearbox, final_drive) = (Gears::read(payload)?, Gears::read(payload)?);
        let [shift, grind_speed, grind, road_speed] = payload.f32s()?;
        Some(Driveline { gear, gearbox, final_drive, shift, grind_speed, grind, road_speed })
    }
}

impl Wheel {
    const ON_GROUND: u32 = 1;
    const DAMPER_BROKEN: u32 = 2;

    fn write(&self, out: &mut Vec<u8>) {
        put(out, [flags([(self.contact.is_some(), Self::ON_GROUND), (self.damper_broken, Self::DAMPER_BROKEN)])]);
        put_floats(out, self.at);
        put_floats(
            out,
            [self.rim_speed, self.strut_velocity, self.bump, self.broken_shaft, self.air_lost, self.rim_load],
        );
        if let Some(c) = &self.contact {
            put(out, c.surfaces);
            put_floats(out, [c.share, c.speed, c.slide, c.spin_slip, c.load, c.soil, c.press]);
        }
    }

    fn read(payload: &mut Fields) -> Option<Wheel> {
        let (bits, at) = (payload.u32()?, payload.f32s()?);
        let [rim_speed, strut_velocity, bump, broken_shaft, air_lost, rim_load] = payload.f32s()?;
        let contact = if bits & Self::ON_GROUND != 0 {
            let surfaces = payload.u32s()?;
            let [share, speed, slide, spin_slip, load, soil, press] = payload.f32s()?;
            Some(Contact { surfaces, share, speed, slide, spin_slip, load, soil, press })
        } else {
            None
        };
        let damper_broken = bits & Self::DAMPER_BROKEN != 0;
        Some(Wheel { at, contact, rim_speed, strut_velocity, bump, damper_broken, broken_shaft, air_lost, rim_load })
    }
}

impl Record for Sound {
    const TAG: [u8; 4] = *b"SND1";

    fn write(&self, out: &mut Vec<u8>) {
        put_floats(out, [self.speed, self.brake, self.handbrake, self.bodywork, self.battery, self.water]);
        put(out, [u32::from(self.brakes_gone), self.fires, self.speech]);
        self.engine.write(out);
        self.driveline.write(out);
        self.wheels.iter().for_each(|wheel| wheel.write(out));
    }

    fn read(payload: &mut Fields) -> Option<Self> {
        let [speed, brake, handbrake, bodywork, battery, water] = payload.f32s()?;
        let [brakes_gone, fires, speech] = payload.u32s()?;
        let (engine, driveline) = (Engine::read(payload)?, Driveline::read(payload)?);
        let mut wheels = [Wheel::default(); WHEELS];
        for wheel in &mut wheels {
            *wheel = Wheel::read(payload)?;
        }
        let brakes_gone = brakes_gone != 0;
        Some(Sound {
            speed,
            engine,
            driveline,
            wheels,
            brake,
            handbrake,
            bodywork,
            battery,
            brakes_gone,
            water,
            fires,
            speech,
        })
    }
}

/// What the sound takes from one live answer: the SND1 record, the PCN1 callouts, HUD2's countdown, the PTC1
/// splash, the PEV1 impacts, the DET1 doors and DSH1's driveline distance. The callouts, the impacts and SND1's fires
/// and speech codes are the answer's events, the rest its state ([`Inputs::again`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inputs {
    pub sound: Sound,
    pub callouts: Vec<Callout>,
    /// The HUD's start countdown (HUD +0x244, `RaceHud::countdown`), when the record has the race clock.
    pub countdown: Option<f32>,
    /// The race clock (HUD +0x140, `RaceHud::time`), when the record has it.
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
    /// The car's driveline distance (DSH1), for a co-driver mod's notes, when the answer has it and the car is on
    /// the driveline.
    pub driveline: Option<f32>,
}

impl Inputs {
    /// The inputs from an answer's tagged records and HUD record; `None` without SND1. A record that does not read counts
    /// as none.
    pub fn of(records: &Records, hud: &Hud) -> Option<Inputs> {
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
        Some(Inputs {
            sound: find(records)?,
            callouts: find(records).unwrap_or_default(),
            countdown: hud.race.map(|race| race.countdown),
            race_time: hud.race.map(|race| race.time),
            splash,
            impacts,
            doors_off,
            driveline: find::<Dash>(records).and_then(|dash| dash.distance),
        })
    }

    /// The inputs for another period of the same answer (a frame longer than one period is stepped once a period):
    /// its state without its events, which the first period took.
    pub fn again(&self) -> Inputs {
        Inputs {
            sound: Sound { fires: 0, speech: 0, ..self.sound },
            callouts: Vec::new(),
            impacts: Vec::new(),
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::tests::round_trip;
    use crate::particles::CAR_DAMAGE;

    #[test]
    fn the_tyre_max_keeps_the_frame_s_largest_term_and_a_lift_clears_it() {
        let fold = |terms: &[Option<f32>]| terms.iter().fold(0.0, |m, &t| TyreMax::fold(m, t));
        assert_eq!(fold(&[Some(0.5), Some(2.0), Some(1.0)]), 2.0);
        assert_eq!(fold(&[Some(-1.0)]), 0.0, "the finish's 0 stays above a negative term");
        assert_eq!(fold(&[Some(3.0), None, Some(1.0)]), 1.0, "a step off the ground clears the block");
        assert_eq!(fold(&[Some(1.0), Some(f32::NAN)]), 1.0);
        let mut sound = Sound::default();
        sound.wheels[2].contact = Some(Contact::default());
        TyreMax([1.0, 0.0, 2.0, 0.0]).apply(&mut sound);
        assert_eq!(sound.wheels.map(|w| w.contact.map(|c| c.press)), [None, None, Some(2.0), None]);
    }

    #[test]
    fn an_answer_s_impacts_are_its_damage_emits_and_another_period_has_no_events() {
        let hit = CarDamage { code: 0, kind: 1, index: 0, force: 900.0, at: [0.0; 3] };
        let sound = Sound { fires: 1, speech: 1 << 8, ..Sound::default() };
        let mut records = Records::default();
        assert_eq!(Inputs::of(&records, &Hud::default()), None, "no SND1");
        records.push(&sound);
        records.push(&Events(vec![(CAR_DAMAGE, hit.payload())]));
        let inputs = Inputs::of(&records, &Hud::default()).unwrap();
        assert_eq!(inputs.impacts.iter().map(|h| h.force).collect::<Vec<_>>(), [900.0]);
        let again = inputs.again();
        assert!(again.impacts.is_empty() && again.callouts.is_empty());
        assert_eq!((again.sound.fires, again.sound.speech), (0, 0));
        assert_eq!(Inputs { sound, impacts: inputs.impacts.clone(), ..again }, inputs, "the state is kept");
    }

    /// Every field its own value: one written and read in different places comes back as another's.
    #[test]
    fn the_record_round_trips() {
        let mut next = 0.0;
        let mut n = || {
            next += 1.0;
            next
        };
        let engine = Engine {
            speed: n(),
            throttle: n(),
            idle_rpm: n(),
            min_rpm: n(),
            starter: n(),
            misfire: n(),
            cylinders: [true, false, false, true],
            turbo_speed: n(),
            boost: n(),
            blow_off: n(),
            anti_lag: true,
            steam: n(),
        };
        let mut gears = || Gears { speed: n(), teeth: n() as u32, load: n() };
        let (gearbox, final_drive) = (gears(), gears());
        let driveline =
            Driveline { gear: -1, gearbox, final_drive, shift: n(), grind_speed: n(), grind: n(), road_speed: n() };
        let wheels = std::array::from_fn(|k| Wheel {
            at: [n(), n(), n()],
            contact: (k != 1).then(|| Contact {
                surfaces: [n() as u32, n() as u32],
                share: n(),
                speed: n(),
                slide: n(),
                spin_slip: n(),
                load: n(),
                soil: n(),
                press: n(),
            }),
            rim_speed: n(),
            strut_velocity: n(),
            bump: n(),
            damper_broken: k == 2,
            broken_shaft: n(),
            air_lost: n(),
            rim_load: n(),
        });
        let [speed, brake, handbrake, bodywork, battery, water] = std::array::from_fn(|_| n());
        round_trip(&Sound {
            speed,
            engine,
            driveline,
            wheels,
            brake,
            handbrake,
            bodywork,
            battery,
            brakes_gone: true,
            water,
            fires: 2,
            speech: 1 << 8,
        });
    }
}
