//! The physical car's damage (`notes/physical-damage.md`): the game's damage state on our car's contacts, and (phase 2) what
//! the damaged parts do to its physics ([`Damage::effects`]). Each step's crush of the body ([`crate::physics::contacts::Contacts::crushes`]) goes to
//! the zone and functor table of the body point it is at ([`Zones`]) and through the rules at the race's damage level
//! ([`rerbr_car_damage::crush`]) on the state the HUD (CDM1),
//! the dents, the sounds, the end page, the service park and `--damage-out` read.

use rbr_gameplay::car_damage::CarriedDamage;
use rerbr_car_contract::CarPose;
use rerbr_car_damage::state::at;
use rerbr_car_damage::{Blow, DamageState, Level, Limits, Tuning, WheelLoad, ZoneMap};
use rerbr_car_physics::driveline::heat::Cooling;
use rerbr_car_physics::Effects;
use rerbr_contacts::{Crush, POLE_STIFFNESS};

/// The crush that is a zone's full dent, m: how far the dent data move a bumper or a bonnet at the most on average (the
/// RSF Corolla's 0.105 and 0.109 m).
const FULL_DENT: f32 = 0.105;

/// How far a control arm bends before it breaks, m (G: a wheel pushed that far back is in its arch).
const ARM_BREAKS: f32 = 0.12;

/// How a body point finds its zone and functor table.
#[derive(Debug, Clone)]
pub enum Zones {
    /// The car model's collision body and its two byte maps (`rerbr_car_damage::zones`); `offset` is where our body
    /// frame stands from the model's (the hull's fit, [`super::build::HullFit::offset`]): a point in ours less it is in
    /// the model's.
    Model { map: ZoneMap, offset: [f32; 3] },
    /// A car whose model gives no zones: the hull's octants about `centre` (our body frame), [`rerbr_car_damage::zones::octant`].
    Octants { centre: [f32; 3] },
}

impl Zones {
    /// (functor table, zone) of `point`, a position in our body frame.
    pub fn probe(&self, point: [f32; 3]) -> (u8, u8) {
        match self {
            Zones::Model { map, offset } => map.probe(std::array::from_fn(|a| point[a] - offset[a])),
            Zones::Octants { centre } => rerbr_car_damage::zones::octant(std::array::from_fn(|a| point[a] - centre[a])),
        }
    }

    /// Whether the zones come from the car's model.
    pub fn is_model(&self) -> bool {
        matches!(self, Zones::Model { .. })
    }
}

/// What a step's impacts did that something else reads: the sound's emits, and the strongest part hit for the particle
/// emit.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Strike {
    /// The best functor's result and tag (`CSigCarDamage`'s code and index): 3 cracks the windscreen, 4 chips it.
    pub part: u32,
    pub tag: u32,
    /// The strongest impact's value (the pole hit's impulse that crushes as deep, N s) and where it acted (world).
    pub value: f32,
    pub at: [f32; 3],
}

/// The most the wheel-load rules and the rim's pinch saw since the start, each as a multiple of the limit where its rule
/// starts (1 acts: the top mount's and hub's thresholds, the steering rod's low force, the pinch's energy), and the
/// tyres cut (`--autopilot`'s summary).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Peaks {
    pub top_mount: f32,
    pub hub: f32,
    pub rod: f32,
    pub pinch: f32,
    pub punctures: u32,
    /// Wheel-steps over the top mount's, the hub's and the rod's thresholds.
    pub over: [u32; 3],
}

/// The car's damage: the state, where it started (a restart), the zones, the car's factor and what the sound has to
/// hear.
#[derive(Debug, Clone)]
pub struct Damage {
    state: DamageState,
    initial: DamageState,
    tuning: Tuning,
    /// The impulse per metre of crush of a pole hit on the car, N s/m: what the parts' thresholds are stated in.
    impulse_per_metre: f32,
    /// The wheel-load rules' limits at the car's factor.
    limits: Limits,
    zones: Zones,
    /// The engine fires and the speech codes (a bit per code) since the last picture.
    fires: u32,
    speech: u32,
    /// The strongest impact since the start ([`Strike::value`]).
    peak: f32,
    peaks: Peaks,
}

/// Whether the wheel-load rules (top mount up, steering rod, hub: [`rerbr_car_damage::wheel`]) act on the physical car's
/// damage words. ON (`notes/physical-damage.md` "Phase 4", `notes/physical-car.md` "Ground steps on gravel"): with the
/// ground query's two faults fixed, whole clean stages on tarmac and gravel stay under the thresholds, so only the car's
/// hits wear its parts.
pub const WHEEL_LOAD_RULES: bool = true;

/// The seed of the handler's draws: the game's reset leaves it 1 (`reset_damage` sets the flag words, the seed's among
/// them), and the draws follow from it, so one drive's damage repeats.
const SEED: u32 = 1;

impl Damage {
    /// A car of `mass` kg at the damage level word `level` (`Race::damage_level`), fresh or with the damage a
    /// championship `carried` into the stage, whose zones are `zones`.
    pub fn new(level: u32, carried: Option<CarriedDamage>, mass: f32, zones: Zones) -> Damage {
        let level = Level::of_word(level);
        let state = match carried {
            None => DamageState::new(level, SEED),
            Some(words) => {
                // The stage's level over the damage the stage before left, as the boot sets it.
                let mut state = DamageState::from_carried(words);
                state.set_level(level);
                state
            }
        };
        let tuning = Tuning::for_mass(mass);
        Damage {
            initial: state.clone(),
            state,
            tuning,
            impulse_per_metre: (POLE_STIFFNESS * mass).sqrt(),
            limits: tuning.wheel_limits(),
            zones,
            fires: 0,
            speech: 0,
            peak: 0.0,
            peaks: Peaks::default(),
        }
    }

    /// A fresh car with this one's zones and factor at the damage level word `level`, for the tests.
    #[cfg(test)]
    pub fn at_level(&self, level: u32) -> Damage {
        let state = DamageState::new(Level::of_word(level), SEED);
        Damage {
            initial: state.clone(),
            state,
            fires: 0,
            speech: 0,
            peak: 0.0,
            peaks: Peaks::default(),
            ..self.clone()
        }
    }

    /// Back to the stage's start (a restart).
    pub fn restart(&mut self) {
        self.state = self.initial.clone();
        (self.fires, self.speech, self.peak, self.peaks) = (0, 0, 0.0, Peaks::default());
    }

    #[cfg(test)]
    pub fn state(&self) -> &DamageState {
        &self.state
    }

    #[cfg(test)]
    pub fn state_mut(&mut self) -> &mut DamageState {
        &mut self.state
    }

    /// The strongest impact since the start.
    #[cfg(test)]
    pub fn peak(&self) -> f32 {
        self.peak
    }

    #[cfg(test)]
    pub fn zones(&self) -> &Zones {
        &self.zones
    }

    /// A step's `crushes` of the body, by the rules at the race's level
    /// ([`rerbr_car_damage::crush`]). `pose` is the body's (its origin). At the level Off the zones are raised
    /// and no part wears, as the original's.
    pub fn step(&mut self, pose: &CarPose, crushes: &[Crush]) -> Option<Strike> {
        let [x, y, z, w] = pose.orientation;
        let inverse = CarPose { position: [0.0; 3], orientation: [-x, -y, -z, w], velocity: [0.0; 3] };
        let deepest = crushes.iter().max_by(|a, b| a.depth.total_cmp(&b.depth))?;
        let blows: Vec<Blow> = crushes
            .iter()
            .map(|c| {
                let (table, zone) =
                    self.zones.probe(inverse.rotate(std::array::from_fn(|a| c.point[a] - pose.position[a])));
                let force = if c.met { c.depth * self.impulse_per_metre } else { 0.0 };
                Blow { table, zone, dent: c.depth / FULL_DENT, force }
            })
            .collect();
        let out = rerbr_car_damage::crush(&mut self.state, self.tuning, &blows);
        self.peak = self.peak.max(out.damage);
        self.fires += u32::from(out.engine_fire);
        self.speech |= u32::from(out.speech) << 8;
        let at = deepest.point.to_array();
        out.emit.then_some(Strike { part: out.part, tag: out.tag, value: out.damage, at })
    }

    /// [`Damage::wheel_loads_acting`] with the switch [`WHEEL_LOAD_RULES`].
    pub fn wheel_loads(&mut self, loads: &[rerbr_car_physics::WheelLoads; 4], dt: f32) -> bool {
        self.wheel_loads_acting(WHEEL_LOAD_RULES, loads, dt)
    }

    /// The wheels' loads of a step (the top mount's sum, the hub's torque and the force along the axle,
    /// [`rerbr_car_physics::WheelLoads`]) through the game's wheel-load rules ([`rerbr_car_damage::wheel`]): the top
    /// mounts', steering rods' and hubs' words, for a step of `dt` (the rules are the game's per 1/720 s). True when a word
    /// changed, and always false (the words untouched) when `acting` is off; the peaks are kept either way. The level
    /// makes the suspension as much stronger as the body's parts (its threshold, 0.2 at Safe and 0.7 at Reduced), not by the
    /// game's wheel shares (0.5 and 0.8), which the rules multiply the loads by.
    pub fn wheel_loads_acting(&mut self, acting: bool, loads: &[rerbr_car_physics::WheelLoads; 4], dt: f32) -> bool {
        let (level, share) = (self.state.f32(at::THRESHOLD), self.state.f32(at::WHEEL_SHARES[0]));
        for l in loads {
            let p = &mut self.peaks;
            p.top_mount = p.top_mount.max(level * l.mount / self.limits.top_mount.0);
            p.hub = p.hub.max(level * l.hub_torque / self.limits.hub.0);
            p.rod = p.rod.max(level * l.axle_pull / self.limits.steering.0);
            p.over[0] += u32::from(level * l.mount > self.limits.top_mount.0);
            p.over[1] += u32::from(level * l.hub_torque > self.limits.hub.0);
            p.over[2] += u32::from(level * l.axle_pull > self.limits.steering.0);
        }
        if !acting {
            return false;
        }
        let by = if share > 0.0 { level / share } else { 0.0 };
        let loads = loads.map(|l| WheelLoad {
            mount: by * l.mount,
            hub_torque: by * l.hub_torque,
            axle_pull: by * l.axle_pull,
        });
        rerbr_car_damage::wheel::wheel_loads(
            &mut self.state,
            &self.limits,
            &loads,
            dt / rerbr_car_damage::wheel::GAME_STEP,
        )
    }

    /// How much further each wheel's arms gave to an obstacle in a step (m, [`rerbr_car_physics::Car::arm_bend`]) into the
    /// control arms' words by the level, 1 broken with the driveshaft gone; true when a word changed. Ours: no rule of the
    /// game's writes the word.
    pub fn arms(&mut self, bend: [f32; 4]) -> bool {
        let level = self.state.f32(at::THRESHOLD);
        let mut changed = false;
        for (w, bend) in (0u32..).zip(bend) {
            let word = at::CONTROL_ARM + 0x38 * w;
            let was = self.state.f32(word);
            if bend <= 0.0 || level <= 0.0 || was >= 1.0 {
                continue;
            }
            let now = (was + level * bend / ARM_BREAKS).min(1.0);
            self.state.set_f32(word, now);
            if now >= 1.0 {
                self.state.set_u32(at::DRIVESHAFT + 0xC * w, 0);
            }
            changed = true;
        }
        changed
    }

    /// The tyres' pinches of a step (each as a multiple of the energy that cuts it, [`rerbr_car_physics::Car::tyre_pinch`])
    /// through the puncture rule ([`rerbr_car_damage::puncture`]): the wheels cut, with the pinch to leak by.
    pub fn punctures(&mut self, pinch: [f32; 4], leaking: [bool; 4]) -> [Option<f32>; 4] {
        let cut = std::array::from_fn(|w| rerbr_car_damage::puncture::pinch(&mut self.state, leaking[w], pinch[w]));
        self.peaks.pinch = pinch.into_iter().fold(self.peaks.pinch, f32::max);
        self.peaks.punctures += cut.iter().flatten().count() as u32;
        cut
    }

    /// The tyres' deflation into the part words ([`DamageState::set_tyre_deflation`]); the level Off leaves them (a
    /// carried puncture passes through it).
    pub fn set_tyres(&mut self, deflation: [f32; 4]) {
        if self.state.level() == Level::Off {
            return;
        }
        for (w, d) in deflation.into_iter().enumerate() {
            if d != self.state.tyre_deflation(w) {
                self.state.set_tyre_deflation(w, d);
            }
        }
    }

    /// The tyres' deflation the stage starts with: the carried puncture's, none at the level Off.
    pub fn tyres_at_start(&self) -> [f32; 4] {
        if self.initial.level() == Level::Off {
            return [0.0; 4];
        }
        std::array::from_fn(|w| self.initial.tyre_deflation(w))
    }

    /// The most the loads and the pinch were since the start.
    pub fn peaks(&self) -> Peaks {
        self.peaks
    }

    /// The engine fires and the speech codes since the last call.
    pub fn take_emits(&mut self) -> (u32, u32) {
        (std::mem::take(&mut self.fires), std::mem::take(&mut self.speech))
    }

    /// The dents: the 64 zones' floats, as the car's state carries them.
    pub fn dents(&self) -> [f32; rbr_recording::damage::ZONES] {
        std::array::from_fn(|z| self.state.dent(z))
    }

    /// Whether the left and the right door's latch holds.
    pub fn doors_latched(&self) -> [bool; 2] {
        [0, 1].map(|door| self.state.u32(at::HINGED_LOCK + 0xC * door) != 0)
    }

    /// The cooling parts' state the engine's heat reads ([`rerbr_car_physics::driveline::heat`]).
    pub fn cooling(&self) -> Cooling {
        Cooling {
            radiator: self.state.radiator_damage(),
            pump: self.state.water_pump_ok(),
            oil_pressure: self.state.oil_pressure(),
            oil_cooler: self.state.oil_cooler_damage(),
        }
    }

    /// The engine's gate word is set (the rules' engine kill at the top level, or an overheat, clears it).
    pub fn engine_alive(&self) -> bool {
        self.state.engine_alive()
    }

    /// The engine is gone (an overheat, a dry crank): the damage's engine word clears, as the engine kill does.
    pub fn kill_engine(&mut self) {
        self.state.kill_engine();
    }

    /// What the damaged parts do to the car's physics (phase 2): the parts' words as [`Effects`], by the part tables of
    /// `notes/physical-damage.md`. The level Off wears no part (the original's, phase 1), so it has no effect either.
    pub fn effects(&self) -> Effects {
        if self.state.level() == Level::Off {
            return Effects::NONE;
        }
        let s = &self.state;
        let record = |w: u32, word: u32| 0x38 * w + word;
        // The wheel damage records' floats, by wheel (`LF, RF, LR, RR`): top mount up and side, steering rod, hub.
        let unit = |x: f32| if x.is_finite() { x.abs().min(1.0) } else { 0.0 };
        let signed = |x: f32| if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 };
        let fraction = |x: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { 1.0 };
        let mut fx = Effects::NONE;
        for w in 0..4u32 {
            let i = w as usize;
            fx.top_mount[i] =
                [unit(s.f32(at::WHEEL_RECORD + record(w, 0))), unit(s.f32(at::WHEEL_RECORD + record(w, 4)))];
            fx.steering_rod[i] = unit(s.f32(at::WHEEL_RECORD + record(w, 8)));
            fx.control_arm[i] = unit(s.f32(at::CONTROL_ARM + 0x38 * w));
            fx.hub[i] = signed(s.f32(at::WHEEL_RECORD + record(w, 0x10)));
            fx.driveshaft_gone[i] = s.u32(at::DRIVESHAFT + 0xC * w) == 0;
        }
        for (g, open) in fx.diff_open.iter_mut().enumerate() {
            *open = s.u32(at::DIFFERENTIAL + 8 * g as u32) == 0;
        }
        fx.clutch = fraction(s.f32(at::CLUTCH));
        fx.gearbox = fraction(s.f32(at::GEARBOX));
        fx.gear_actuator_gone = s.u32(at::GEAR_ACTUATOR) == 0;
        fx.front_brake_circuit_gone = s.u32(at::BRAKE_CIRCUIT) == 0;
        fx.starter_gone = s.u32(at::STARTER) == 0;
        fx
    }

    /// The damage the car carries out of the stage.
    pub fn carried(&self) -> CarriedDamage {
        self.state.to_carried()
    }

    pub fn drivable(&self) -> bool {
        self.state.drivable()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASS: f32 = 1200.0;
    const LEVELS: [u32; 4] = [0, 1, 2, 3];

    fn upright() -> CarPose {
        CarPose { position: [10.0, 20.0, 1.0], orientation: [0.0, 0.0, 0.0, 1.0], velocity: [0.0; 3] }
    }

    fn car(level: u32) -> Damage {
        Damage::new(level, None, MASS, Zones::Octants { centre: [0.0; 3] })
    }

    /// A hit on the nose's right, low (body -y ahead, x < 0, under the hull's centre), 2 m ahead of the body origin, as
    /// world point and impulse.
    fn nose_hit(j: f32) -> Vec<Crush> {
        vec![Crush {
            point: [10.0 - 0.5, 20.0 - 2.0, 0.7].into(),
            depth: j / (POLE_STIFFNESS * MASS).sqrt(),
            met: true,
        }]
    }

    #[test]
    fn a_hit_raises_the_zone_it_acts_on_and_nothing_else_of_the_body() {
        let mut d = car(3);
        let strike = d.step(&upright(), &nose_hit(2000.0)).expect("the hit emits");
        assert!(strike.value > 100.0, "{strike:?}");
        let dents = d.dents();
        assert!(dents[1] > 0.0, "the nose's right zone: {dents:?}");
        assert!((0..64).filter(|&z| dents[z] > 0.0).all(|z| [1, 8, 10, 11, 13].contains(&z)), "{dents:?}");
        assert!((0..64).filter(|&z| z != 1 && dents[z] > 0.0).all(|z| dents[z] <= dents[1]));
    }

    #[test]
    fn the_level_off_dents_but_wears_no_part_and_a_body_pose_rotates_the_point() {
        // As the original (NGP at each level, `ngp_s_damage_at_each_level`; the port's handler, `tests/port.rs`): the zones
        // are raised at the level Off, no functor runs.
        let mut off = car(0);
        let was = off.carried();
        let strike = off.step(&upright(), &nose_hit(2000.0)).expect("a raised zone emits");
        assert_eq!(strike.part, 0);
        assert!(off.dents()[1] > 0.0);
        let (now, mut real) = (off.carried(), car(3));
        real.step(&upright(), &nose_hit(2000.0));
        let changed =
            |a: &CarriedDamage, b: &CarriedDamage| a.words().zip(b.words()).filter(|((_, x), (_, y))| x != y).count();
        assert!(changed(&was, &now) > 0 && changed(&was, &now) < changed(&was, &real.carried()));
        // The same world hit with the car turned half a turn about z lands on the other end of the body: the tail's left.
        let mut turned = car(3);
        let half = CarPose { orientation: [0.0, 0.0, 1.0, 0.0], ..upright() };
        turned.step(&half, &nose_hit(2000.0));
        let dents = turned.dents();
        assert!(dents[1] == 0.0 && dents[30] > 0.0, "{dents:?}");
    }

    #[test]
    fn the_same_hits_give_the_same_damage_and_each_level_scales_the_parts() {
        let run = |level| {
            let mut d = car(level);
            for k in 0..20 {
                d.step(&upright(), &nose_hit(300.0 + 100.0 * k as f32));
            }
            d
        };
        for level in LEVELS {
            assert_eq!(run(level).carried(), run(level).carried(), "level {level}");
        }
        // Hard hits change more than the zones at the top level, and nothing at all when off.
        let hard = |level| {
            let mut d = car(level);
            for _ in 0..40 {
                d.step(&upright(), &nose_hit(5000.0));
            }
            d.carried()
        };
        let changed = |level| {
            hard(level)
                .words()
                .zip(car(level).carried().words())
                .filter(|((at, a), (_, b))| a != b && *at >= 0x3A00)
                .count()
        };
        assert_eq!(changed(0), 0);
        assert!(changed(3) > changed(0), "{} words", changed(3));
    }

    #[test]
    fn the_wheel_load_rules_wear_the_words_when_they_act_and_not_when_switched_off() {
        use rerbr_car_physics::WheelLoads;
        let over = WheelLoads { mount: 60_000.0, hub_torque: 30_000.0, axle_pull: 50_000.0, ..Default::default() };
        let loads = [over, WheelLoads::default(), WheelLoads::default(), WheelLoads::default()];
        let (mut on, mut off) = (car(3), car(3));
        assert!(on.wheel_loads_acting(true, &loads, 0.007));
        assert!(!off.wheel_loads_acting(false, &loads, 0.007));
        assert_eq!(off.carried(), car(3).carried(), "a switched off rule touched the words");
        assert_eq!(off.peaks(), on.peaks());
        assert!(off.peaks().top_mount > 1.0 && off.peaks().over == [1, 1, 1]);
        let s = on.state();
        assert!(
            s.f32(at::WHEEL_RECORD) > 0.0 && s.f32(at::WHEEL_RECORD + 8) > 0.0 && s.f32(at::WHEEL_RECORD + 0x10) < 0.0
        );
        assert!(!on.effects().is_none());
        // The level Off: no load reaches a limit.
        let mut none = car(0);
        assert!(!none.wheel_loads_acting(true, &loads, 0.007));
        const { assert!(WHEEL_LOAD_RULES, "the switch is documented as on in the notes") };
    }

    /// A steering rod takes 1.4 times the load at Reduced and 5 times at Safe before it bends, as the body's parts do.
    #[test]
    fn a_lighter_level_makes_the_suspension_as_much_stronger_as_the_body() {
        let bends = |level: u32, times: f32| {
            let mut d = car(level);
            let pull = times * d.limits.steering.0;
            let load = rerbr_car_physics::WheelLoads { axle_pull: pull, ..Default::default() };
            d.wheel_loads_acting(true, &[load; 4], 1.0 / 720.0)
        };
        for (level, strength) in [(3, 1.0), (2, 1.0 / 0.7), (1, 5.0)] {
            assert!(!bends(level, 0.98 * strength) && bends(level, 1.02 * strength), "level {level}");
        }
        assert!(!bends(0, 100.0));
    }

    #[test]
    fn the_parts_words_are_the_effects_and_the_level_off_has_none() {
        let mut d = car(3);
        assert!(d.effects().is_none());
        let s = d.state_mut();
        s.set_f32(at::WHEEL_RECORD + 0x38, 0.0);
        s.set_f32(at::TOP_MOUNT_SIDE, 0.6);
        s.set_f32(at::WHEEL_RECORD + 0x38 * 2 + 4, 0.25);
        s.set_f32(at::WHEEL_RECORD + 0x38 + 8, 0.5);
        s.set_f32(at::WHEEL_RECORD + 0x38 * 3 + 0x10, -0.75);
        s.set_u32(at::DRIVESHAFT + 0xC * 3, 0);
        s.set_u32(at::DIFFERENTIAL + 8 * 2, 0);
        s.set_f32(at::CLUTCH, 0.3);
        s.set_f32(at::GEARBOX, 0.4);
        s.set_u32(at::GEAR_ACTUATOR, 0);
        s.set_u32(at::BRAKE_CIRCUIT, 0);
        s.set_u32(at::STARTER, 0);
        let fx = d.effects();
        let mut want = Effects::NONE;
        want.top_mount[0][1] = 0.6;
        want.top_mount[2][1] = 0.25;
        want.steering_rod[1] = 0.5;
        want.hub[3] = -0.75;
        want.driveshaft_gone[3] = true;
        want.diff_open[2] = true;
        (want.clutch, want.gearbox) = (0.3, 0.4);
        (want.gear_actuator_gone, want.front_brake_circuit_gone, want.starter_gone) = (true, true, true);
        assert_eq!(fx, want);
        // Where the original wears no part, nothing acts: the same words at the level Off.
        let mut off = car(0);
        for (at, word) in d.carried().words() {
            if at >= 0x3A00 {
                off.state_mut().set_u32(at, word);
            }
        }
        off.state_mut().set_u32(at::LEVEL, 0);
        assert!(off.effects().is_none());
    }

    #[test]
    fn a_hit_wears_parts_and_the_carried_damage_gives_the_same_effects_at_the_next_start() {
        let mut first = car(3);
        for _ in 0..40 {
            first.step(&upright(), &nose_hit(30000.0));
        }
        let fx = first.effects();
        assert!(!fx.is_none(), "40 hard hits wore no part that acts");
        let next = Damage::new(3, Some(first.carried()), MASS, Zones::Octants { centre: [0.0; 3] });
        assert_eq!(next.effects(), fx);
        // And through the file's bytes, as `--damage-out` and `--damage-in` carry it.
        let bytes = first.carried().to_bytes();
        let read = CarriedDamage::from_bytes(&bytes).expect("reads");
        assert_eq!(Damage::new(3, Some(read), MASS, Zones::Octants { centre: [0.0; 3] }).effects(), fx);
        // A restart gives the stage's start back: none for a fresh car.
        first.restart();
        assert!(first.effects().is_none());
    }

    #[test]
    fn the_carried_damage_is_the_state_the_stage_starts_with_at_the_stages_level() {
        let mut first = car(3);
        for _ in 0..10 {
            first.step(&upright(), &nose_hit(4000.0));
        }
        let carried = first.carried();
        let next = Damage::new(3, Some(carried.clone()), MASS, Zones::Octants { centre: [0.0; 3] });
        let differ: Vec<u32> = carried
            .words()
            .zip(next.carried().words())
            .filter(|((_, a), (_, b))| a != b)
            .map(|((at, _), _)| at)
            .collect();
        assert_eq!(differ, [0x3A14], "only the level-setting count differs");
        // A restart gives the stage's start back, the carried damage included.
        let mut next = next;
        next.step(&upright(), &nose_hit(4000.0));
        next.restart();
        assert_eq!(next.carried(), Damage::new(3, Some(carried), MASS, Zones::Octants { centre: [0.0; 3] }).carried());
    }
}
