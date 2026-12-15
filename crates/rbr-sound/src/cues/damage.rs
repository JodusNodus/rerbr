//! The damage's extras: the windows, the loose bodywork, a tyre bursting and the wheel on its rim.
//!
//! - The windows: a `CSigCarDamage` emit of code 3 cracks the windscreen ([`Extra::GlassCrack`]), code 4 hits a side
//!   or the rear window ([`Extra::GlassHit`]), louder with the force over [`GLASS_FORCE`], at most one every
//!   [`GLASS_GAP`] s (a scrape emits nearly every step).
//! - The bodywork ([`Extra::LooseBodywork`]): by the HUD's bodywork status (`Damage::body`) over [`BODY_LEVEL`]
//!   (silent at "light", which the first touch of a bank gives: the rattle then ran for the rest of the drive; user,
//!   2026-12-07), the speed over [`BODY_SPEED`] m/s and how rough the road is (the struts' mean speed, as the cabin's
//!   rattle).
//! - A wheel or tyre reaching the status "lost" ([`LOST`]) bursts once ([`Extra::Puncture`]); while it is lost and on
//!   tarmac, the rim grinds by the wheel's speed over [`RIM_SPEED`] m/s ([`Extra::RimTarmac`]: the recording is a rim
//!   on tarmac, so loose ground stays silent).
//!
//! Without a status (`Context::damage` `None`) only the windows play, and the next status is taken as it is: a car
//! starting a stage on a lost tyre does not burst it again.

use crate::extras::Extra;
use crate::tyre;
use crate::voice::Command;

use super::{follow, play, ramp, struts, Step};

const GLASS_FORCE: [f32; 2] = [500.0, 5000.0];
const GLASS_GAP: f32 = 0.4;
const GLASS_GAIN: f32 = 1.0;
/// The bodywork status from which the body rattles (light, 0.25) to the loudest (lost).
const BODY_LEVEL: [f32; 2] = [0.25, 1.0];
const BODY_SPEED: [f32; 2] = [3.0, 25.0];
const BODY_ROUGH: [f32; 2] = [0.04, 0.25];
const BODY_SMOOTH: f32 = 0.35;
const BODY_RELEASE: f32 = 0.3;
const BODY_GAIN: f32 = 0.6;
/// The status "lost" (`rbr_gameplay::car_damage::level`'s 4).
pub const LOST: u8 = 4;
const PUNCTURE_GAIN: f32 = 1.0;
const RIM_SPEED: [f32; 2] = [1.0, 20.0];
const RIM_GAIN: f32 = 0.9;
const RIM_PITCH: [f32; 2] = [0.8, 1.25];

/// The damage cues' state between steps.
#[derive(Debug, Clone, Default)]
pub struct Damage {
    /// Seconds since the last window sound.
    glass: Option<f32>,
    rough: f32,
    /// The wheels' status at the last step that had one.
    tyres: Option<[u8; 4]>,
}

impl Damage {
    pub fn step(&mut self, at: &Step, out: &mut Vec<Command>) {
        self.glass = self.glass.map(|t| t + at.dt).filter(|&t| t < GLASS_GAP);
        if let Some(hit) = at.impacts.iter().find(|hit| matches!(hit.code, 3 | 4)).filter(|_| self.glass.is_none()) {
            let extra = if hit.code == 3 { Extra::GlassCrack } else { Extra::GlassHit };
            out.push(play(extra, GLASS_GAIN * (0.5 + 0.5 * ramp(GLASS_FORCE, hit.force)), 1.0));
            self.glass = Some(0.0);
        }

        let speed = at.sound.speed.abs();
        let now = struts(at.sound);
        self.rough = if now < self.rough { follow(self.rough, 0.0, at.dt, BODY_RELEASE) } else { now };
        let damage = at.context.damage;
        let rough = BODY_SMOOTH + (1.0 - BODY_SMOOTH) * ramp(BODY_ROUGH, self.rough);
        let body = damage.map_or(0.0, |d| ramp(BODY_LEVEL, d.body));
        out.push(play(Extra::LooseBodywork, BODY_GAIN * body * ramp(BODY_SPEED, speed) * rough, 1.0));

        let tyres = damage.map(|d| d.tyres);
        if let (Some(last), Some(now)) = (self.tyres, tyres) {
            if (0..4).any(|w| now[w] >= LOST && last[w] < LOST) {
                out.push(play(Extra::Puncture, PUNCTURE_GAIN, 1.0));
            }
        }
        self.tyres = tyres;
        let rim = (0..4)
            .filter(|&w| tyres.is_some_and(|t| t[w] >= LOST))
            .filter_map(|w| tyre::contact(&at.sound.tyres[w]))
            .filter(|&(_, tarmac)| tarmac)
            .map(|(speed, _)| ramp(RIM_SPEED, speed.abs()))
            .fold(0.0, f32::max);
        out.push(play(Extra::RimTarmac, RIM_GAIN * rim, RIM_PITCH[0] + (RIM_PITCH[1] - RIM_PITCH[0]) * rim));
    }
}

#[cfg(test)]
mod tests {
    use rbr_recording::particles::CarDamage;
    use rbr_recording::sound::Sound;

    use super::super::tests::{gain, step};
    use super::*;
    use crate::context::{self, Context};
    use crate::world::Scene;

    fn context(body: f32, tyres: [u8; 4]) -> Context {
        Context { damage: Some(context::Damage { body, tyres }), ..Context::default() }
    }

    /// A sound at `speed` with every wheel on surface `surface` (0 gravel, the tarmac row from the table).
    fn sound(speed: f32, tarmac: bool) -> Sound {
        let mut sound = Sound { speed, strut_velocity: [0.3; 4], ..Sound::default() };
        let surface = (0..0x80).find(|&s| tyre::contact(&block(s, speed)).is_some_and(|c| c.1 == tarmac)).unwrap();
        sound.tyres = [block(surface, speed); 4];
        sound
    }

    fn block(surface: u32, speed: f32) -> [u32; 24] {
        let mut block = [0; 24];
        (block[0x14], block[0x17], block[9]) = (surface, 1, speed.to_bits());
        block
    }

    #[test]
    fn a_window_sounds_once_per_gap() {
        let hit = |code| [CarDamage { code, kind: 2, index: 0, force: 5000.0, at: [0.0; 3] }];
        let (sound, scene, context) = (Sound::default(), Scene::default(), Context::default());
        let mut damage = Damage::default();
        let mut run = |impacts: &[CarDamage]| {
            let mut out = Vec::new();
            damage.step(&Step { impacts, ..step(&sound, &scene, &context) }, &mut out);
            out
        };
        assert!(gain(&run(&hit(0)), Extra::GlassCrack).is_none(), "a body hit");
        assert_eq!(gain(&run(&hit(3)), Extra::GlassCrack), Some(GLASS_GAIN));
        assert!(gain(&run(&hit(3)), Extra::GlassCrack).is_none(), "within the gap");
        (0..40).for_each(|_| _ = run(&[]));
        assert_eq!(gain(&run(&hit(4)), Extra::GlassHit), Some(GLASS_GAIN));
    }

    #[test]
    fn loose_bodywork_rattles_by_damage_speed_and_road() {
        let body = |level, speed| {
            let mut out = Vec::new();
            Damage::default().step(&step(&sound(speed, false), &Scene::default(), &context(level, [0; 4])), &mut out);
            gain(&out, Extra::LooseBodywork).unwrap()
        };
        assert_eq!(body(0.0, 30.0), 0.0);
        assert_eq!(body(1.0, 0.0), 0.0);
        assert!((body(1.0, 30.0) - BODY_GAIN).abs() < 1e-6);
        assert!(body(0.5, 30.0) > 0.0 && body(0.5, 30.0) < body(1.0, 30.0));
        assert_eq!(body(0.25, 30.0), 0.0, "light damage");
    }

    #[test]
    fn a_lost_tyre_bursts_once_and_grinds_on_tarmac() {
        let run = |damage: &mut Damage, tarmac, tyres: Option<[u8; 4]>| {
            let context = tyres.map_or_else(Context::default, |t| context(0.0, t));
            let mut out = Vec::new();
            damage.step(&step(&sound(20.0, tarmac), &Scene::default(), &context), &mut out);
            (gain(&out, Extra::Puncture), gain(&out, Extra::RimTarmac).unwrap())
        };
        let mut damage = Damage::default();
        assert_eq!(run(&mut damage, true, None), (None, 0.0));
        assert_eq!(run(&mut damage, true, Some([0, 3, 0, 0])), (None, 0.0));
        assert_eq!(run(&mut damage, true, Some([0, 4, 0, 0])), (Some(PUNCTURE_GAIN), RIM_GAIN));
        assert_eq!(run(&mut damage, true, Some([0, 4, 0, 0])), (None, RIM_GAIN));
        assert_eq!(run(&mut damage, false, Some([0, 4, 0, 0])), (None, 0.0), "loose ground");
        // A stage begun on a lost tyre: no burst.
        let mut damage = Damage::default();
        assert_eq!(run(&mut damage, true, None), (None, 0.0));
        assert_eq!(run(&mut damage, true, Some([4, 0, 0, 0])), (None, RIM_GAIN));
    }
}
