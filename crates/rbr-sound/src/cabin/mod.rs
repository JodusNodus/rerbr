//! The car as a rally cabin sounds (ours, experimental, off unless asked for): what the recordings of real cabins have
//! and the samples do not (`notes/sound.md` "Rally cabin"). Our engine loops are cleared of the noise they were recorded
//! under ([`engine`]), and the gears, the tyres, the stones and the body are synthesised from the step (the mixer's
//! `cabin`) in place of the samples 1.02 loops for them. From outside the mixer's `open` takes the same step. Pure.

pub(crate) mod engine;

use rbr_recording::sound::{NgpSound, Sound};

use crate::extras::Extra;
use crate::tyre;
use crate::voice::{Command, Loop, Material, Shot, WheelLoop};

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
    /// The strut's velocity, m/s.
    pub strut: f32,
}

/// What the cabin's sound takes from a step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Step {
    /// The car's speed, m/s.
    pub speed: f32,
    /// The gearbox and the final drive.
    pub meshes: [Mesh; 2],
    pub wheels: [Wheel; 4],
}

/// Off the throttle the gears' other flanks still press this hard at speed.
const COAST: f32 = 0.35;
/// A synchromesh box's helical gears against a dog box's straight ones.
const SYNCHRO: f32 = 0.3;

impl Step {
    pub fn new(sound: &Sound, ngp: &NgpSound, synchro: bool) -> Step {
        let d = |i: usize| sound.drivetrain_f32(i);
        let gears = if synchro { SYNCHRO } else { 1.0 };
        let coast = COAST * (1.0 - sound.engine_f32(1).clamp(0.0, 1.0));
        let mesh = |speed: f32, teeth: u32, load: f32, cap: f32| {
            let shaft_hz = speed.abs() / std::f32::consts::TAU;
            Mesh { teeth_hz: shaft_hz * teeth as f32, shaft_hz, load: (load / cap).clamp(coast, 1.0) * gears }
        };
        Step {
            speed: sound.speed.abs(),
            meshes: [
                mesh(d(0), sound.drivetrain[1], d(6), ngp.gear_load_cap),
                mesh(d(2), sound.drivetrain[3], d(7), ngp.diff_load_cap),
            ],
            wheels: std::array::from_fn(|k| {
                let strut = sound.strut_velocity[k];
                let on = tyre::ground(&sound.tyres[k]);
                on.map_or(Wheel { strut, ..Wheel::default() }, |g| Wheel { strut, ..g })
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
        Command::Loop { voice: Loop::Turbo, gain, .. } | Command::Effect { shot: Shot::BlowOff, gain, .. } => {
            *gain *= TURBO;
        }
        Command::Tyre { gain, .. } => *gain = 0.0,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gears_mesh_by_their_teeth_and_load() {
        let mut sound = Sound::default();
        sound.engine[1] = 1f32.to_bits();
        sound.drivetrain[0] = std::f32::consts::TAU.mul_add(100.0, 0.0).to_bits();
        sound.drivetrain[1] = 20;
        sound.drivetrain[6] = 300f32.to_bits();
        let ngp = NgpSound { gear_load_cap: 600.0, diff_load_cap: 6000.0, ..NgpSound::default() };
        let [gears, diff] = Step::new(&sound, &ngp, false).meshes;
        assert!((gears.teeth_hz - 2000.0).abs() < 0.1 && (gears.shaft_hz - 100.0).abs() < 0.01);
        assert_eq!((gears.load, diff.load), (0.5, 0.0));
        assert_eq!(Step::new(&sound, &ngp, true).meshes[0].load, 0.5 * SYNCHRO);
        // Off the throttle the teeth's other side.
        sound.engine[1] = 0f32.to_bits();
        sound.drivetrain[6] = 0f32.to_bits();
        assert_eq!(Step::new(&sound, &ngp, false).meshes[0].load, COAST);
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
