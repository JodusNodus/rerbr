//! What our car tells the game beside its state ([`super::state`]): the hits and the rims on the ground as the records'
//! events, the wheel's force, the poll's words and the digest of a drive's log.

use rbr_recording::ffb::Steering;
use rbr_recording::particles::{CarDamage, RimGrind};
use rerbr_car_contract::CarPhysics;

use super::car::Physical;
use super::damage::Strike;
use crate::physics::contacts::StepContacts;

impl Physical {
    /// The digest a drive's log and a replay compare ([`rbr_recording::realtime::digest`]): the body's blocks and the
    /// engine's speed and gear after a frame.
    pub fn digest(&self) -> u64 {
        let drive = self.car.drive();
        let mut bytes = self.body().to_blocks();
        bytes.extend(drive.engine_speed.to_le_bytes());
        bytes.extend(drive.gear.to_le_bytes());
        rbr_recording::realtime::digest(&bytes)
    }

    /// The damage it carries: none without damage rules.
    pub fn carried_damage(&self) -> rbr_gameplay::car_damage::CarriedDamage {
        self.damage().map_or_else(Default::default, super::damage::Damage::carried)
    }

    /// The rims on the ground this step, for the sparks (PEV1's kind 7, [`rim_grinds`]).
    pub fn rim_grinds(&self) -> Vec<RimGrind> {
        rim_grinds(&self.car.rim_reads(), &self.car.wheel_sounds())
    }

    /// The FFB1 record: the wheel force and the race's surface index.
    pub fn steering(&self) -> Steering {
        Steering { force: self.wheel_force(), surface: Some(self.rest.surface) }
    }

    /// The input poll's car words: the gear in use in NGP's numbers (2 first); the automatic gearbox the player's
    /// settings turned on (which, as NGP's, takes the direct gear actions out of the poll).
    pub fn poll_state(&self) -> rbr_recording::input::PollState {
        rbr_recording::input::PollState {
            car_missing: false,
            vcu_enabled: u32::from(self.aids.settings().auto_gears),
            gear_in_use: (self.car.drive().gear + 1).max(0) as u32,
        }
    }
}

/// The emit's force per m/s of speed the hit takes off the car (G). NGP's emit is the penalty force of a contact point
/// times 0.08 (`car_body::damage::impact_scale` in `rbr-physics`), which grows with the car's speed loss in the step: the
/// Corolla's live emits in drive-tanner-damage ran 1030 to 1400 per m/s of speed lost in a step
/// (`rbr_render::particles::car::FORCE_PER_SPEED_DROP`, 1400). Ours resolves a hit as an impulse in a step or two, so the same
/// measure is the strongest contact's impulse over the mass: independent of the step (the impulse over the step,
/// times 0.08, was 5 times higher at the live 1/720 s than at 7 ms, and 100 to 1000 times NGP's: a
/// body resting on its side emitted every step).
const EMIT_PER_SPEED_DROP: f32 = 1400.0;
/// The damage handler's emit threshold (1.02's 500; NGP scales it per car): a lighter hit (under 0.36 m/s of speed
/// lost) emits nothing, as NGP's.
const EMIT_IMPACT: f32 = 500.0;
/// `CSigCarDamage`'s state word at an emit (`apply_impact` stores 2), which the sound plays as a ranged impact.
const IMPACT_STATE: u32 = 2;

/// The step's strongest body contact as the damage emit NGP's would make of it (ours, a conversion): the speed the
/// contact's impulse takes off a car of `mass` kg, times [`EMIT_PER_SPEED_DROP`]. `None` below [`EMIT_IMPACT`]. The
/// window code and index are the damage rules' best part and its tag where `strike` (the step's impacts on the damage
/// state) hit one, which the viewer's glass cracks read; a hit that cracked or chipped a window emits whatever its force,
/// as NGP's emit follows the raised zone.
pub(super) fn car_damage(hit: &StepContacts, mass: f32, strike: Option<&Strike>) -> Option<CarDamage> {
    let force = hit.strongest / mass.max(1.0) * EMIT_PER_SPEED_DROP;
    let (code, index) = strike.map_or((0, 0), |s| (s.part, s.tag));
    match strike {
        Some(s) if s.part != 0 && force <= EMIT_IMPACT => {
            Some(CarDamage { code, kind: IMPACT_STATE, index, force: s.value, at: s.at })
        }
        _ => {
            (force > EMIT_IMPACT).then_some(CarDamage { code, kind: IMPACT_STATE, index, force, at: hit.strongest_at })
        }
    }
}

/// The wheels whose rim carries load now, as PEV1's rim events ([`RimGrind`]): the rim's load, its contact point and
/// velocity from the car's step ([`rerbr_car_physics::Car::rim_reads`]), the surface the sound's pick of the two tags
/// under the wheel (the first below a blend of 0.5, as the tyre particles' `surface`). A whole tyre, a wheel in the air
/// and a rim that carries nothing make none.
pub(super) fn rim_grinds(
    rims: &[rerbr_car_physics::RimRead; 4],
    heard: &[rerbr_car_physics::WheelSound; 4],
) -> Vec<RimGrind> {
    (0..4)
        .filter(|&k| rims[k].load > 0.0)
        .map(|k| RimGrind {
            wheel: k as u32,
            surface: heard[k].tags[usize::from(heard[k].blend >= 0.5)],
            load: rims[k].load,
            at: rims[k].point,
            velocity: rims[k].velocity,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_rim_that_carries_load_makes_a_grind() {
        use rerbr_car_physics::{RimRead, WheelSound};
        let rim = RimRead { load: 5200.0, point: [1.0, 2.0, 3.0], velocity: [-12.0, 0.5, 0.0] };
        let rims = [RimRead::default(), rim, RimRead::default(), RimRead::default()];
        let sound = WheelSound { tags: [37, 17], blend: 0.2, ..WheelSound::default() };
        let heard = [sound, sound, sound, sound];
        let grinds = super::rim_grinds(&rims, &heard);
        assert_eq!(grinds.len(), 1, "a whole tyre's rim reads 0: no grind");
        assert_eq!((grinds[0].wheel, grinds[0].surface, grinds[0].load), (1, 37, 5200.0));
        assert_eq!((grinds[0].at, grinds[0].velocity), (rim.point, rim.velocity));
        // The second tag from a blend of 0.5.
        let late = [WheelSound { blend: 0.5, ..sound }; 4];
        assert_eq!(super::rim_grinds(&rims, &late)[0].surface, 17);
        assert!(super::rim_grinds(&[RimRead::default(); 4], &heard).is_empty());
    }

    fn contacts(strongest: f32) -> super::StepContacts {
        super::StepContacts { strongest, strongest_at: [1.0, 2.0, 3.0], ..Default::default() }
    }

    #[test]
    fn a_body_hit_is_heard_and_a_harder_one_is_stronger() {
        use rbr_recording::particles::{Event, Events, CAR_DAMAGE};
        use rbr_sound::impact::Impacts;
        use rbr_sound::voice::{Command, Crash};
        // A 1200 kg body stopped at 3 m/s: 3600 N s, an emit of 4200; at 8 m/s 9600 N s, 11200.
        let soft = super::car_damage(&contacts(3600.0), 1200.0, None).unwrap();
        let hard = super::car_damage(&contacts(9600.0), 1200.0, None).unwrap();
        assert!((soft.force - 4200.0).abs() < 1.0 && (hard.force - 11200.0).abs() < 1.0, "{soft:?} {hard:?}");
        assert_eq!((soft.kind, soft.at), (2, [1.0, 2.0, 3.0]));
        // A body resting on a face (the weight over one 1/720 s step, 16 N s) and a graze make none; no contact none.
        assert!(super::car_damage(&contacts(16.0), 1200.0, None).is_none());
        assert!(super::car_damage(&contacts(300.0), 1200.0, None).is_none());
        assert!(super::car_damage(&Default::default(), 1200.0, None).is_none());
        // The hit goes through PEV1 into the impact model, which plays a blow.
        let [Event::CarDamage(read)] = Events(vec![(CAR_DAMAGE, soft.payload())]).known()[..] else { panic!() };
        assert_eq!(read, soft);
        let out = Impacts::new(1.0, 20).with_crash([1; 4]).step(&[read], 3.0, None, |_| 0.0, || 0);
        assert!(out.iter().any(|c| matches!(c, Command::Crash { layer: Crash::Blow, .. })), "{out:?}");
    }
}
