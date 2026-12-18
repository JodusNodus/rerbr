//! The impact rule: the game's `E36DamageOps::Slot1` (0x4f12a0) and its functors over a [`DamageState`], as pure
//! functions. An impact on a zone raises the zone (and, when it did not, the zones it spreads to), runs the functor
//! tables of the hit and of the zone's links with the level's threshold times the impact (each entry draws the value
//! ±10 % from the state's seed, so a replay repeats), and the engine gate. The orders, the ordered compares (a NaN
//! fails `a > b`) and the clamps are the port's (`rbr-physics` `car_body::damage*`, `layout::damage_handler`), which
//! `tests/port.rs` runs against this on the same inputs.

use crate::force::GAME_STEP;
use crate::state::{at, DamageState};
use crate::tables::{self, Entry, Kind};

/// The impact `length` the game scales by 0.08 to the damage value (`ImpactScale`, 0x4ec140).
pub const IMPACT_SCALE: f32 = 0.08;

/// The car's factor (`0.000714 x mass` under NGP, 1 for 1.02's cars): NGP scales every threshold, the zones' scale,
/// the engine gate's limit and the emit threshold with it (`ngp::layout::car_init::ratio`, `scale_damage`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    pub factor: f32,
}

/// The engine gate's limit and the impact above which a hit emits, at factor 1 (1.02's).
const ENGINE_GATE_LIMIT: f32 = 11000.0;
const EMIT_IMPACT: f32 = 500.0;

impl Tuning {
    /// 1.02's cars.
    pub const V102: Tuning = Tuning { factor: 1.0 };

    /// NGP's factor from the car's inverse mass (`0x100b7ea0`: 0.000714 over it, 1 without one).
    pub fn from_inverse_mass(inverse_mass: f32) -> Tuning {
        let factor = if inverse_mass > 0.0 { (f64::from(0.000_714_f32) / f64::from(inverse_mass)) as f32 } else { 1.0 };
        Tuning { factor }
    }

    pub fn for_mass(mass: f32) -> Tuning {
        Tuning::from_inverse_mass(1.0 / mass)
    }

    /// The engine gate's limit (11000 x factor).
    pub fn engine_gate_limit(self) -> f32 {
        self.factor * ENGINE_GATE_LIMIT
    }

    /// The impact above which a hit emits (500 x factor).
    pub fn emit_impact(self) -> f32 {
        self.factor * EMIT_IMPACT
    }
}

/// A hit as the car's collision probe reports it: the functor table and the zone its map gives (`first` and `second`
/// of the sample hook, 0 for none) and the contact's force, N ([`crate::impact`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub table: u8,
    pub zone: u8,
    pub force: f32,
    /// The step the force was over, s: the growth per application is weighted by `dt / GAME_STEP`.
    pub dt: f32,
}

/// What an impact did besides the state's words: the part that was hit (the functor's result and its tag), the ring's
/// events, and the emits.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    /// A zone was raised.
    pub raised: bool,
    /// The strongest functor's result (0: none) and its tag: what `CSigCarDamage` carries to the cracks.
    pub part: u32,
    pub tag: u32,
    /// The hit emits `CSigCarDamage`: a zone was raised or the impact is above the emit threshold.
    pub emit: bool,
    /// `CSigEngineFire`.
    pub engine_fire: bool,
    /// `CSigCarDamageSpeech` with the code 8.
    pub speech: bool,
    /// The ring's pushes (`kind`, `value`) in order.
    pub events: Vec<(u32, u32)>,
    /// The impact as the rule takes it (length x 0.08).
    pub damage: f32,
}

/// `E35_Rand`'s step: the seed's next value and its draw (the remainder by 100001).
fn next_draw(seed: u32) -> (u32, u32) {
    let next = seed.wrapping_mul(0x0200_0081).wrapping_add(0xE623_F41D);
    (next, next % 100_001)
}

/// An entry's value for a draw: `(draw x 1e-5 x 0.2 + 0.9) x scale` (the spread is 0.2 and three ulps).
fn functor_value(draw: u32, scale: f32) -> f32 {
    const SPREAD: f32 = f32::from_bits(0x3E4C_CCD0);
    (draw as f32 * 0.000_01 * SPREAD + 0.9) * scale
}

/// Compare-and-select clamp: a NaN stays.
fn clamp(x: f32, lo: f32, hi: f32) -> f32 {
    if lo > x {
        lo
    } else if x > hi {
        hi
    } else {
        x
    }
}

/// The zones' index test: not 0, below 64.
fn zone_index(i: u32) -> bool {
    i != 0 && i < 64
}

/// A run of the rule on a state: the tuning, the growth weight, the state and the outcome being built.
struct Run<'a> {
    state: &'a mut DamageState,
    tuning: Tuning,
    weight: f32,
    out: Outcome,
}

impl Run<'_> {
    fn level(&self) -> i32 {
        self.state.u32(at::LEVEL) as i32
    }

    /// `raise_zone`: the zone's level and its dent when `value` is above the level.
    fn raise(&mut self, z: usize, value: f32) -> bool {
        if !(value > self.state.zone(z)) {
            return false;
        }
        let dent = self.state.dent(z);
        self.state.set_zone(z, value);
        if 1.0 > dent {
            self.state.set_dent(z, if 1.0 > value { value } else { 1.0 });
        }
        true
    }

    /// `ZoneScaled`: the zone by its scale (divided by the car's factor) times `v`, then, until a zone was raised,
    /// its spread links by their factors.
    fn zone_scaled(&mut self, z: u8, v: f32) -> bool {
        let zone = tables::zone(z);
        let value = (zone.scale / self.tuning.factor) * v;
        let mut raised = self.raise(z as usize, value);
        for &(target, factor) in zone.spread {
            if target == 0 {
                break;
            }
            if !raised {
                raised = self.raise(target as usize, tables::factor(factor) * value);
            }
        }
        raised
    }

    /// `ApplyFunctors`: each entry of table `index` steps the seed, runs with the drawn value; a result that is not 0
    /// with a weight at least the best's becomes the hit.
    fn apply_functors(&mut self, index: u8, scale: f32, best: &mut f32) {
        for entry in tables::functor_table(index) {
            let (seed, draw) = next_draw(self.state.u32(at::SEED));
            self.state.set_u32(at::SEED, seed);
            let value = functor_value(draw, scale);
            let result = self.run(entry, value);
            if result != 0 && entry.rate >= *best {
                self.out.part = result;
                self.out.tag = entry.tag;
                *best = entry.rate;
            }
        }
    }

    /// `EngineGate`: at the top level, with the engine's share of the impact above the limit and the gate word set,
    /// clears the gate, the starter and the electrics, sets the fire word and draws for the fire.
    fn engine_gate(&mut self, a: f32, b: f32) {
        if !(self.level() >= 3 && a > b && self.state.u32(at::ENGINE_GATE) != 0) {
            return;
        }
        self.state.set_u32(at::ENGINE_GATE, 0);
        self.state.set_u32(at::STARTER, 0);
        self.state.set_u32(at::ELECTRICS, 0);
        self.state.set_u32(at::FIRE, 1);
        let (seed, draw) = next_draw(self.state.u32(at::SEED));
        self.state.set_u32(at::SEED, seed);
        let r = draw as f32 * 0.000_01;
        if 0.05 > r {
            self.out.engine_fire = true;
        }
    }

    /// One functor entry with the drawn `a`: the entry's threshold (times the car's factor) is `b`, its rate `c`.
    fn run(&mut self, entry: &Entry, a: f32) -> u32 {
        let b = self.tuning.factor * entry.threshold;
        let (c, tag) = (entry.rate * self.weight, entry.tag);
        let level = self.level();
        let s = &mut *self.state;
        match entry.kind {
            Kind::Radiator => {
                let word = s.f32(at::RADIATOR);
                if level < 2 || !(a > b) || !(word < 1.0) {
                    return 0;
                }
                let cap = if level >= 3 { 0.9 } else { 0.6 };
                s.set_f32(at::RADIATOR, clamp((a - b) * c + word, 0.0, cap));
                self.out.events.push((0, tag));
            }
            Kind::CoolingWear => {
                let word = s.f32(at::COOLING_WEAR);
                if !(a > b) || !(word <= 1.0 && word != 1.0) {
                    return 0;
                }
                s.set_f32(at::COOLING_WEAR, clamp((a - b) * c + word, 0.0, 1.0));
                self.out.events.push((3, tag));
            }
            Kind::OilCooler => {
                let word = s.f32(at::OIL_COOLER);
                if level < 2 || !(a > b) || !(word <= 1.0 && word != 1.0) {
                    return 0;
                }
                s.set_f32(at::OIL_COOLER, clamp((a - b) * c + word, 0.0, 1.0));
                self.out.events.push((0x19, tag));
            }
            Kind::TopMount => {
                let Some(k) = (tag < 4).then_some(tag) else { return 0 };
                let word = s.f32(at::TOP_MOUNT_SIDE + 0x38 * k);
                if !(a > b) || !(word < 1.0) {
                    return 0;
                }
                s.set_f32(at::TOP_MOUNT_SIDE + 0x38 * k, clamp((a - b) * c + word, 0.0, 1.0));
                self.out.events.push((10, tag));
            }
            Kind::Driveshaft => {
                let word = s.u32(at::DRIVESHAFT + 0xC * tag);
                if !(a > b) || word == 0 {
                    return 0;
                }
                s.set_u32(at::DRIVE_EVENT, 1);
                s.set_u32(at::DRIVESHAFT + 0xC * tag, 0);
                self.out.events.push((0x11, tag));
            }
            Kind::WindscreenChip => {
                let word = s.u32(at::WINDSCREEN_CHIPS + 4 * tag);
                if a > b && word == 1 {
                    s.set_u32(at::WINDSCREEN_CHIPS + 4 * tag, 0);
                    return 4;
                }
            }
            Kind::WindscreenCrack => {
                let word = s.u32(at::WINDSCREEN_CRACKS + 4 * tag);
                if level >= 2 && a > b && word == 1 {
                    s.set_u32(at::WINDSCREEN_CRACKS + 4 * tag, 0);
                    return 3;
                }
            }
            Kind::BrakeCircuit => {
                if !(a > b) || s.u32(at::BRAKE_CIRCUIT) == 0 {
                    return 0;
                }
                s.set_u32(at::BRAKE_CIRCUIT, 0);
                self.out.events.push((0xD, tag));
            }
            Kind::Differential => {
                if tag >= 3 || !(a > b) || s.u32(at::DIFFERENTIAL + 8 * tag) == 0 {
                    return 0;
                }
                s.set_u32(at::DIFFERENTIAL + 8 * tag, 0);
                self.out.events.push((4, tag));
            }
            Kind::HingedBody => {
                let first = s.u32(at::HINGED_LOCK + 0xC * tag);
                let second = s.u32(at::HINGED_BODY + 0xC * tag);
                if !(a > b) || first != 0 || second == 0 {
                    return 0;
                }
                s.set_u32(at::HINGED_BODY + 0xC * tag, 0);
                self.out.events.push((7, tag));
            }
            Kind::HingedLock => {
                let first = s.u32(at::HINGED_LOCK + 0xC * tag);
                let threshold = s.f32(at::THRESHOLD);
                if !(speed(a, threshold) > b) || first == 0 || (tag == 2 && level < 2) {
                    return 0;
                }
                s.set_u32(at::HINGED_LOCK + 0xC * tag, 0);
                self.out.events.push((8, tag));
            }
            Kind::OilPressure => {
                let word = s.f32(at::OIL_PRESSURE);
                if level < 2 || !(a > b) || word == 0.0 {
                    return 0;
                }
                s.set_f32(at::OIL_PRESSURE, clamp(word - (a - b) * c, 0.0, 1.0));
                self.out.events.push((0xE, tag));
            }
            Kind::WaterPump => {
                if level < 2 || !(a > b) || s.u32(at::WATER_PUMP) == 0 {
                    return 0;
                }
                s.set_u32(at::WATER_PUMP, 0);
                self.out.events.push((0xF, tag));
            }
            Kind::Starter => {
                if level < 2 || !(a > b) || s.u32(at::STARTER) == 0 {
                    return 0;
                }
                s.set_u32(at::STARTER, 0);
                self.out.events.push((0xB, tag));
            }
            Kind::Clutch => {
                let word = s.f32(at::CLUTCH);
                if level < 2 || !(a > b) || !(word > 0.3) {
                    return 0;
                }
                s.set_f32(at::CLUTCH, 0.3);
                self.out.events.push((0x10, tag));
            }
            Kind::Lamp1 | Kind::Lamp2 | Kind::Lamp3 | Kind::Lamp4 | Kind::Lamp5 | Kind::Lamp6 => {
                let (n, event, result) = match entry.kind {
                    Kind::Lamp1 => (0, 0x14, 1),
                    Kind::Lamp2 => (1, 0x13, 1),
                    Kind::Lamp3 => (2, 0x15, 2),
                    Kind::Lamp4 => (3, 0x15, 2),
                    Kind::Lamp5 => (4, 0x16, 2),
                    _ => (5, 0x18, 1),
                };
                let (base, flag) = at::LAMPS[n];
                let pair = (base + 8 * tag, base + 4 + 8 * tag);
                if !(a > b) || (s.u32(pair.0) == 0 && s.u32(pair.1) == 0) {
                    return 0;
                }
                s.set_u32(pair.0, 0);
                s.set_u32(pair.1, 0);
                s.set_u32(flag, 1);
                self.out.events.push((event, tag));
                return result;
            }
            Kind::Hydraulics => {
                if !(a > b) || s.u32(at::HYDRAULICS) == 0 {
                    return 0;
                }
                s.set_u32(at::HYDRAULICS, 0);
                self.out.events.push((0x1A, tag));
                return 5;
            }
            Kind::GearboxWear => {
                let word = s.f32(at::GEARBOX);
                if level < 2 || !(a > b) || word == 0.0 {
                    return 0;
                }
                let lower = if level >= 3 { 0.0 } else { 0.4 };
                s.set_u32(at::DRIVE_EVENT, 1);
                s.set_f32(at::GEARBOX, clamp(word - (a - b) * c, lower, 1.0));
                self.out.events.push((1, tag));
                return 5;
            }
            Kind::BodyState => {
                let word = s.u32(at::BODY_STATE + 4 * tag);
                let v = speed(a, s.f32(at::THRESHOLD));
                if !(v > b) {
                    return 0;
                }
                let next = match word {
                    0 if v > 2.0 * b => 2,
                    0 => 1,
                    1 => 2,
                    _ => return 0,
                };
                s.set_u32(at::BODY_STATE + 4 * tag, next);
                self.out.events.push((0x1B, tag));
            }
            Kind::Speech => {
                // `RingStore`: at level 2 or more the speech word clears, the ring takes (2, tag) and the speech
                // emits.
                if level >= 2 && a > b && s.u32(at::SPEECH) != 0 {
                    s.set_u32(at::SPEECH, 0);
                    self.out.events.push((2, tag));
                    self.out.speech = true;
                }
            }
            Kind::Nothing => {}
        }
        0
    }
}

/// `a / threshold` where the threshold is above zero, else 0.
fn speed(a: f32, threshold: f32) -> f32 {
    if threshold > 0.0 {
        a / threshold
    } else {
        0.0
    }
}

/// `Slot1` on `state` through `ImpactScale`: the penalty contacts' hit, whose `force` (the length of the contact's force
/// vector) the hook scales by 0.08. The zone is raised (when `hit.zone` is a zone) whatever the level; the functors and
/// the engine gate run when the level's threshold is above 0 (the level is not Off).
pub fn impact(state: &mut DamageState, tuning: Tuning, hit: Hit) -> Outcome {
    slot1(state, tuning, hit, hit.force * IMPACT_SCALE)
}

/// `Slot1` on `state` direct: the collision solver's event, whose impact is its normal impulse (`hit.force`, N s,
/// [`crate::force`]) unscaled.
pub fn collision(state: &mut DamageState, tuning: Tuning, hit: Hit) -> Outcome {
    slot1(state, tuning, hit, hit.force)
}

fn slot1(state: &mut DamageState, tuning: Tuning, hit: Hit, dmg: f32) -> Outcome {
    let mut run = Run { state, tuning, weight: hit.dt / GAME_STEP, out: Outcome { damage: dmg, ..Outcome::default() } };
    let mut raised = false;
    if zone_index(hit.zone.into()) {
        raised = run.zone_scaled(hit.zone, dmg);
    }
    let threshold = run.state.f32(at::THRESHOLD);
    if threshold > 0.0 {
        let mut best = 0.0f32;
        let scaled = threshold * dmg;
        if zone_index(hit.table.into()) {
            run.apply_functors(hit.table, scaled, &mut best);
        }
        let zone = tables::zone(hit.zone);
        for &(table, factor) in zone.functors {
            if zone_index(table.into()) {
                run.apply_functors(table, tables::factor(factor) * scaled, &mut best);
            }
        }
        let share = zone.engine_share * scaled;
        run.engine_gate(share, tuning.engine_gate_limit());
    }
    run.out.raised = raised;
    run.out.emit = raised || dmg > tuning.emit_impact();
    run.out
}
