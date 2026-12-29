//! The car as a rally cabin sounds (ours; the game's only car sound): what the recordings of real cabins have
//! and the samples do not (`notes/sound.md` "Rally cabin"). Our engine loops are cleared of the noise they were recorded
//! under ([`engine`]), and the gears, the tyres, the stones and the body are synthesised from the step (the mixer's
//! `cabin`) in place of the samples 1.02 loops for them. From outside the mixer's `open` takes the same step. Pure.

pub(crate) mod engine;
pub(crate) mod idle;

use rbr_engine::ecu;
use rbr_recording::car::{CarState, Gears};

use crate::default_bank::EngineParams;
use crate::extras::Extra;
use crate::tyre;
use crate::voice::{Command, Loop, Material, Shot, WheelLoop};

/// The engine and what the mixer makes itself are raised by this, dB: without the noise they leave out the car was 1 to 2 dB
/// quieter than the game's.
pub(crate) const RAISED: f32 = 1.5;

/// A pair of gears in mesh.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mesh {
    /// The teeth that meet a second, and the turns of their shaft.
    pub teeth_hz: f32,
    pub shaft_hz: f32,
    /// How hard the teeth press, 0 to 1.
    pub load: f32,
}

/// A wheel on the road, still in the air.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Wheel {
    /// Its speed over the ground and how fast its tread slides on it, m/s.
    pub speed: f32,
    pub slide: f32,
    /// The share of the ground that is loose stone and snow; the rest is tarmac.
    pub loose: f32,
    pub snow: f32,
    /// How hard its studs tap the ground: 1 on tarmac, 0 where they sink in and on a tyre without.
    pub studs: f32,
    /// The strut's velocity, m/s.
    pub strut: f32,
    /// How far its flat tyre has come apart, and then how hard its rim presses on the ground, 0 to 1 (`crate::flat`).
    pub torn: f32,
    pub rim: f32,
}

/// The engine's firings, a second, and the share of them its control unit drops.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Firing {
    pub hz: f32,
    pub cut: f32,
}

/// Standing, a launch control holds a turbo car's engine at a share of its limit under this speed, m/s.
const LAUNCH_SPEED: f32 = ecu::START_BODY as f32;
/// The throttle under which nothing fires that a limiter could drop.
const FIRES: f32 = 0.05;

impl Firing {
    /// The `sound`'s engine by its control unit's rule (`rbr_engine::ecu`): from none to all of the firings over the last
    /// [`ecu::LIMITER_RANGE`] rpm under the limit.
    fn new(car: &CarState, engine: &EngineParams) -> Firing {
        let rpm = car.engine.speed * 60.0 / std::f32::consts::TAU;
        let cut = |limit: f32| ((rpm - limit) / ecu::LIMITER_RANGE as f32 + 1.0).clamp(0.0, 1.0);
        let start = engine.max_rpm * ecu::START_RPM as f32;
        let standing = engine.turbo && car.speed.abs() < LAUNCH_SPEED && rpm < start + ecu::LIMITER_FUEL as f32;
        let cut = if standing { cut(start) } else { cut(engine.max_rpm) };
        let fires = car.engine.throttle > FIRES;
        Firing { hz: rpm / 120.0 * engine.cylinders as f32, cut: if fires { cut } else { 0.0 } }
    }
}

/// What the cabin's sound takes from a step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Step {
    pub firing: Firing,
    /// The car's speed, m/s.
    pub speed: f32,
    /// The gearbox and the final drive.
    pub meshes: [Mesh; 2],
    pub wheels: [Wheel; 4],
}

/// Off the throttle the gears' other flanks still press this hard at speed.
const COAST: f32 = 0.35;
/// A synchromesh box's helical gears against a dog box's straight ones, which its reverse has too: it turns the final
/// drive backwards faster than this, rad/s.
const SYNCHRO: f32 = 0.3;
const REVERSE: f32 = -1.0;

impl Step {
    /// From a car with synchromesh or without, whose `engine` plays our loops (`None`: another's sound).
    pub fn new(car: &CarState, synchro: bool, engine: Option<&EngineParams>) -> Step {
        let driveline = &car.driveline;
        let quieter = if synchro && driveline.final_drive.speed > REVERSE { SYNCHRO } else { 1.0 };
        let coast = COAST * (1.0 - car.engine.throttle.clamp(0.0, 1.0));
        let mesh = |gears: &Gears| {
            let shaft_hz = gears.speed.abs() / std::f32::consts::TAU;
            Mesh { teeth_hz: shaft_hz * gears.teeth as f32, shaft_hz, load: gears.load.clamp(coast, 1.0) * quieter }
        };
        Step {
            firing: engine.map(|e| Firing::new(car, e)).unwrap_or_default(),
            speed: car.speed.abs(),
            meshes: [mesh(&driveline.gearbox), mesh(&driveline.final_drive)],
            wheels: car.wheels.map(|wheel| Wheel {
                strut: wheel.strut_velocity,
                ..wheel.contact.map(|contact| tyre::ground(&contact, wheel.tyre.studded)).unwrap_or_default()
            }),
        }
    }
}

/// How much of the tarmac's squeal is left: the recordings have it in a full slide only, and quiet.
const SQUEAL: f32 = 0.1;
/// How much of the turbo's whistle and its blow-off comes into the car: in the recordings a thin line over 4 kHz at most.
const TURBO: f32 = 0.35;

/// Turns off `command` when the cabin's own sound stands for it.
pub(crate) fn mute(command: &mut Command) {
    match command {
        Command::Loop { voice: Loop::Gearbox | Loop::Diff | Loop::Wind, gain, .. }
        | Command::Gain { voice: Loop::Wind, gain }
        | Command::WheelLoop { voice: WheelLoop::Rumble, gain, .. }
        | Command::Extra { extra: Extra::CabinWind, gain, .. }
        | Command::Hit { shot: Shot::Grus(_), gain, .. } => *gain = 0.0,
        Command::Tyre { material: Material::Tarmac, skid: true, gain, .. } => *gain *= SQUEAL,
        Command::Loop { voice: Loop::Turbo, gain, .. } | Command::Effect { shot: Shot::BlowOff(_), gain, .. } => {
            *gain *= TURBO;
        }
        Command::Tyre { gain, .. } => *gain = 0.0,
        _ => {}
    }
}

/// Turns off `command` when the open air's own sound of a wheel on snow stands for it.
pub(crate) fn mute_outside(command: &mut Command, wheels: &[Wheel; 4]) {
    if let Command::Tyre { wheel, material, gain, .. } = command {
        if *material == Material::Snow || wheels[usize::from(*wheel) % 4].snow == 1.0 {
            *gain = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::default_bank::EngineType;
    use rbr_recording::car::Engine;

    #[test]
    fn the_gears_mesh_by_their_teeth_and_load() {
        let mut car = CarState::default();
        car.engine.throttle = 1.0;
        car.driveline.gearbox = Gears::new(std::f32::consts::TAU * 100.0, 20, 300.0, 600.0);
        let [gears, diff] = Step::new(&car, false, None).meshes;
        assert!((gears.teeth_hz - 2000.0).abs() < 0.1 && (gears.shaft_hz - 100.0).abs() < 0.01);
        assert_eq!((gears.load, diff.load), (0.5, 0.0));
        assert_eq!(Step::new(&car, true, None).meshes[0].load, 0.5 * SYNCHRO);
        let mut backwards = car;
        backwards.driveline.final_drive.speed = -20.0;
        assert_eq!(Step::new(&backwards, true, None).meshes[0].load, 0.5);
        // Off the throttle the teeth's other side.
        (car.engine.throttle, car.driveline.gearbox.load) = (0.0, 0.0);
        assert_eq!(Step::new(&car, false, None).meshes[0].load, COAST);
    }

    #[test]
    fn a_limiter_drops_firings_over_its_last_200_rpm() {
        let engine =
            EngineParams { cylinders: 4, idle_rpm: 1000.0, max_rpm: 7600.0, turbo: true, kind: EngineType::I4Turbo };
        let cut = |rpm: f32, throttle: f32, speed: f32| {
            let turning = Engine { speed: rpm * std::f32::consts::TAU / 60.0, throttle, ..Engine::default() };
            let car = CarState { speed, engine: turning, ..CarState::default() };
            Firing::new(&car, &engine)
        };
        assert!((cut(7500.0, 1.0, 30.0).cut - 0.5).abs() < 1e-3);
        assert_eq!((cut(7300.0, 1.0, 30.0).cut, cut(7600.0, 0.0, 30.0).cut), (0.0, 0.0));
        assert!((cut(7500.0, 1.0, 30.0).hz - 250.0).abs() < 0.01);
        // On the line the launch control holds it at six tenths of the limit; free of it, it revs on.
        assert!((cut(4500.0, 1.0, 0.0).cut - 0.7).abs() < 1e-3);
        assert_eq!((cut(4500.0, 1.0, 5.0).cut, cut(6000.0, 1.0, 0.0).cut), (0.0, 0.0));
    }

    /// Outside 1.02's loops stand for every ground but snow, whose wheels have a sound of their own.
    #[test]
    fn outside_a_wheel_on_snow_plays_none_of_the_game_s_loops() {
        let snow = Wheel { snow: 1.0, ..Wheel::default() };
        let part = Wheel { snow: 0.25, loose: 0.75, ..Wheel::default() };
        let wheels = [snow, part, Wheel { loose: 1.0, ..Wheel::default() }, Wheel::default()];
        let gain = |wheel, material| {
            let mut command = Command::Tyre { wheel, slot: 0, material, skid: false, gain: 1.0, pitch: 1.0 };
            mute_outside(&mut command, &wheels);
            matches!(command, Command::Tyre { gain, .. } if gain > 0.0)
        };
        assert_eq!([0, 1].map(|wheel| gain(wheel, Material::Snow)), [false; 2]);
        assert_eq!([0, 1, 2].map(|wheel| gain(wheel, Material::Gravel)), [false, true, true]);
        assert!(gain(3, Material::Tarmac));
    }

    #[test]
    fn only_what_the_cabin_makes_itself_is_muted() {
        let gain = |mut c: Command| {
            mute(&mut c);
            match c {
                Command::Loop { gain, .. } | Command::Tyre { gain, .. } | Command::Shot { gain, .. } => gain,
                _ => unreachable!(),
            }
        };
        let tyre = |material, skid| Command::Tyre { wheel: 0, slot: 0, material, skid, gain: 1.0, pitch: 1.0 };
        assert_eq!(gain(Command::Loop { voice: Loop::Gearbox, gain: 1.0, pitch: 1.0 }), 0.0);
        assert_eq!(gain(Command::Loop { voice: Loop::Turbo, gain: 1.0, pitch: 1.0 }), TURBO);
        assert_eq!(gain(tyre(Material::Gravel, true)), 0.0);
        assert_eq!(gain(tyre(Material::Tarmac, false)), 0.0);
        assert_eq!(gain(tyre(Material::Tarmac, true)), SQUEAL);
        assert_eq!(gain(Command::Shot { shot: Shot::GearChange, gain: 1.0 }), 1.0);
    }
}
