//! The damage's extras: the windows, the loose bodywork, a tyre bursting and the wheel on its rim.
//!
//! - The windows: a `CSigCarDamage` emit of code 3 cracks the windscreen ([`Extra::GlassCrack`]), code 4 hits a side
//!   or the rear window ([`Extra::GlassHit`]), louder with the force over [`GLASS_FORCE`], at most one every
//!   [`GLASS_GAP`] s (a scrape emits nearly every step).
//! - The bodywork ([`PANELS`]): a loose panel knocks as a wheel jolts the car ([`JOLT`]) and may bounce once more, and the
//!   air shakes it at speed ([`FLUTTER`]). By the HUD's bodywork status (`Damage::body`) over [`BODY_LEVEL`], silent
//!   at "light", which the first touch of a bank gives (user, 2026-12-07).
//! - A wheel or tyre reaching the status "lost" ([`LOST`]) bursts once ([`Extra::Puncture`]); while it is lost and on
//!   tarmac, the rim grinds by the wheel's speed over [`RIM_SPEED`] m/s ([`Extra::RimTarmac`]: the recording is a rim
//!   on tarmac, so loose ground stays silent).
//!
//! Without a status (`Context::damage` `None`) only the windows play, and the next status is taken as it is: a car
//! starting a stage on a lost tyre does not burst it again.

use crate::engine::Rng;
use crate::extras::Extra;
use crate::tyre;
use crate::voice::Command;

use super::{follow, play, ramp, Step};

const GLASS_FORCE: [f32; 2] = [500.0, 5000.0];
const GLASS_GAP: f32 = 0.4;
const GLASS_GAIN: f32 = 1.0;
/// The bodywork status from which the body rattles (light, 0.25) to the loudest (lost).
const BODY_LEVEL: [f32; 2] = [0.25, 1.0];
const PANELS: [Extra; 6] = [
    Extra::LoosePanel1,
    Extra::LoosePanel2,
    Extra::LoosePanel3,
    Extra::LoosePanel4,
    Extra::LoosePanel5,
    Extra::LoosePanel6,
];
const PANEL_GAIN: f32 = 1.0;
/// The jolt of a wheel's strut that moves a panel, and the one that throws it the hardest, m/s off its mean of the last
/// [`JOLT_TIME`] s. A panel needs [`PANEL_GAP`] s to swing back.
const JOLT: [f32; 2] = [0.25, 1.5];
const JOLT_TIME: f32 = 0.02;
const PANEL_GAP: f32 = 0.09;
/// The least a knock is of the hardest, and a bounce's share of the knock before it, 0.07 to 0.16 s after.
const PANEL_LEAST: f32 = 0.2;
const BOUNCE: f32 = 0.45;
const BOUNCE_AFTER: [f32; 2] = [0.07, 0.09];
/// The air's knocks: the speeds they start and are the most at, m/s, how many a second then, and their size.
const FLUTTER: [f32; 2] = [15.0, 40.0];
const FLUTTERS: f32 = 1.2;
const FLUTTER_SIZE: f32 = 0.3;
/// How far a knock's pitch goes either way, so no two are alike.
const PANEL_PITCH: f32 = 0.08;
/// The status "lost" (`rbr_gameplay::car_damage::level`'s 4).
pub const LOST: u8 = 4;
const PUNCTURE_GAIN: f32 = 1.0;
const RIM_SPEED: [f32; 2] = [1.0, 20.0];
const RIM_GAIN: f32 = 0.9;
const RIM_PITCH: [f32; 2] = [0.8, 1.25];

/// The damage cues' state between steps.
#[derive(Debug, Clone)]
pub struct Damage {
    /// Seconds since the last window sound.
    glass: Option<f32>,
    panel: Panel,
    /// The wheels' status at the last step that had one.
    tyres: Option<[u8; 4]>,
}

impl Default for Damage {
    fn default() -> Damage {
        let panel = Panel { rng: Rng::new(0xb0d1), mean: [0.0; 4], jolt: 0.0, since: 0.0, bounce: None };
        Damage { glass: None, panel, tyres: None }
    }
}

/// A loose panel's state.
#[derive(Debug, Clone)]
struct Panel {
    rng: Rng,
    /// The struts' mean velocity, and the biggest jolt while it grows.
    mean: [f32; 4],
    jolt: f32,
    /// Seconds since the last knock, and until the bounce with its size.
    since: f32,
    bounce: Option<(f32, f32)>,
}

impl Panel {
    /// The size of this step's knock, 0 to 1: a jolt as it stops growing, a bounce that is due, or the air.
    fn step(&mut self, struts: [f32; 4], speed: f32, dt: f32) -> Option<f32> {
        let mut jolt = 0.0_f32;
        for (mean, strut) in self.mean.iter_mut().zip(struts).filter(|(_, strut)| strut.is_finite()) {
            jolt = jolt.max((strut - *mean).abs());
            *mean = follow(*mean, strut, dt, JOLT_TIME);
        }
        let grown = std::mem::replace(&mut self.jolt, jolt);
        self.since += dt;
        self.bounce = self.bounce.map(|(due, size)| (due - dt, size));
        let mut chance = || self.rng.rand() as f32 / 32768.0;
        let size = if grown > jolt && grown > JOLT[0] && self.since > PANEL_GAP {
            let size = PANEL_LEAST + (1.0 - PANEL_LEAST) * ramp(JOLT, grown);
            self.bounce = Some((BOUNCE_AFTER[0] + BOUNCE_AFTER[1] * chance(), size * BOUNCE));
            size
        } else if let Some((_, size)) = self.bounce.filter(|(due, _)| *due <= 0.0) {
            self.bounce = None;
            size
        } else if chance() < FLUTTERS * dt * ramp(FLUTTER, speed) {
            FLUTTER_SIZE
        } else {
            return None;
        };
        self.since = 0.0;
        Some(size)
    }
}

impl Damage {
    pub fn step(&mut self, at: &Step, out: &mut Vec<Command>) {
        self.glass = self.glass.map(|t| t + at.dt).filter(|&t| t < GLASS_GAP);
        if let Some(hit) = at.impacts.iter().find(|hit| matches!(hit.code, 3 | 4)).filter(|_| self.glass.is_none()) {
            let extra = if hit.code == 3 { Extra::GlassCrack } else { Extra::GlassHit };
            out.push(play(extra, GLASS_GAIN * (0.5 + 0.5 * ramp(GLASS_FORCE, hit.force)), 1.0));
            self.glass = Some(0.0);
        }

        let damage = at.context.damage;
        let body = damage.map_or(0.0, |d| ramp(BODY_LEVEL, d.body));
        let knock = self.panel.step(at.sound.strut_velocity, at.sound.speed.abs(), at.dt);
        if let Some(size) = knock.filter(|_| body > 0.0) {
            let [which, pitch] = [(); 2].map(|()| self.panel.rng.rand());
            let pitch = 1.0 + PANEL_PITCH * (pitch as f32 / 16384.0 - 1.0);
            out.push(play(PANELS[which as usize % PANELS.len()], PANEL_GAIN * body * size, pitch));
        }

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

    /// The knocks of a loose panel over `seconds` at `speed`, the struts jolted by `jolt` m/s twice a second.
    fn knocks(level: f32, speed: f32, jolt: f32, seconds: usize) -> Vec<f32> {
        let (mut damage, scene, context) = (Damage::default(), Scene::default(), context(level, [0; 4]));
        let mut out = Vec::new();
        for k in 0..seconds * 100 {
            let strut = if k % 50 < 4 { jolt } else { 0.0 };
            let sound = Sound { strut_velocity: [strut, 0.0, 0.0, 0.0], ..sound(speed, false) };
            damage.step(&Step { dt: 0.01, ..step(&sound, &scene, &context) }, &mut out);
        }
        let gain = |c: &Command| match c {
            Command::Extra { extra, gain, .. } if PANELS.contains(extra) => Some(*gain),
            _ => None,
        };
        out.iter().filter_map(gain).collect()
    }

    #[test]
    fn a_loose_panel_knocks_as_a_wheel_jolts_the_car() {
        assert!(knocks(0.0, 10.0, 2.0, 5).is_empty() && knocks(0.25, 10.0, 2.0, 5).is_empty(), "none or light damage");
        assert!(knocks(1.0, 10.0, 0.0, 5).is_empty(), "a smooth road");
        let hard = knocks(1.0, 10.0, 2.0, 5);
        // Each jolt knocks as the strut goes and as it comes back, or bounces.
        assert!((10..=30).contains(&hard.len()), "{}", hard.len());
        let most = |knocks: &[f32]| knocks.iter().copied().fold(0.0, f32::max);
        assert!(most(&hard) <= PANEL_GAIN && most(&hard) > 0.9 * PANEL_GAIN);
        assert!(most(&knocks(1.0, 10.0, 0.5, 5)) < 0.6 * most(&hard), "a smaller jolt");
        assert!(most(&knocks(0.5, 10.0, 2.0, 5)) < 0.5 * most(&hard), "medium damage");
    }

    #[test]
    fn the_air_shakes_a_loose_panel_at_speed() {
        assert!(knocks(1.0, 10.0, 0.0, 20).is_empty());
        let fast = knocks(1.0, 40.0, 0.0, 20);
        assert!((12..=36).contains(&fast.len()), "{}", fast.len());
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
