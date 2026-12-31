//! The engine's heat (ours, `notes/physical-damage.md` phase 3): the coolant and the oil as two lumped masses, the heat
//! the engine puts in, the radiator, the oil cooler and the body that take it out, and what the cooling parts' damage
//! does to it: a leaking radiator, a stopped water pump, a leaking oil system. It gives the realistic engine its oil
//! temperature (`rbr_engine::Inputs::engine_temperature`), a derate and a friction torque, and says when the engine is
//! gone (an overheated block, a dry bearing).
//!
//! Pure: numbers in, numbers out, no rbr-physics. Values are D (cited: textbook or engine data) or G (a labelled
//! guess with its reason); none is fitted to NGP. The car sets the scale: every size is per kW of the engine's peak
//! power ([`Params::for_power`]), as a designer sizes the cooling for the engine it cools.
//!
//! Sources not in the library (read from the web 2026-12-18, not retrieved into it): the energy balance of an SI
//! engine, 16-35 % of the fuel's energy to the coolant, 34-38 % to the brake, 22-35 % exhaust ([Heywood 1988] pp. 674-675
//! as tabulated in [COBEM 2009, abcm.org.br/anais/cobem/2009/pdf/COB09-0320.pdf]; a 1.5 L full-load calculation gives
//! 27.2 % [zenodo.org/records/24663169]); thermostat ratings 82, 88 and 92 °C, fully open 12-15 °C above the rating
//! [autopartspro.co.uk thermostat guide; Wikipedia, wax thermostatic element].

/// The air's temperature at the car, K, is the caller's (the engine model's input); the car's speed is the radiator's
/// ram air.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// The engine's peak power, W: what every size scales with.
    pub power: f32,
}

// ---- The thermostat
/// The thermostat begins to open, K: 88 °C, of makers' ratings of 82, 88 and 92 (autopartspro.co.uk). The warm start's
/// temperature.
pub const T_OPEN: f32 = 361.15;
/// The thermostat is fully open, K: 101 °C, 13 K over the rating where makers state 12 to 15 (autopartspro.co.uk).
pub const T_FULL: f32 = 374.15;
/// The cooling fan comes on over 5 K from this (G: the radiator fan's switch sits just under the thermostat's full
/// opening on road cars, 3 K under here), K.
const T_FAN: f32 = T_FULL - 3.0;
const FAN_BAND: f32 = 5.0;
/// The fan's air through the core, m/s (G: 2500 m3/h through a 0.3 m2 core is 2.3 m/s; a rally car's fan is bigger).
const FAN_SPEED: f32 = 3.0;

// ---- Heat in
/// The share of the fuel's energy that goes to the coolant and the oil (D: 16-35 % over a spread of engines and loads,
/// Heywood 1988, pp. 674-675; 27.2 % calculated for a 1.5 L engine at full load). It is applied to the fuel's energy
/// flow whole, at every load: at low load the share is higher and the fuel less (the heat to the coolant is 2-3 times
/// the brake power at road loads, Heywood), so the idle is under-heated if anything.
pub const HEAT_SHARE: f32 = 0.27;
/// The oil's share of that heat (G: piston cooling and the bearings' film carry a tenth of what the engine gives up;
/// race engines' oil coolers take 5-10 % of the fuel's power).
const OIL_SHARE: f32 = 0.10;
/// A fuel-cut engine drags the car and heats itself: this share of the braking power it absorbs warms the coolant and
/// oil (G: the rest leaves with the air it pumps).
const MOTORED_SHARE: f32 = 0.5;
/// The brake efficiency a model with no fuel flow is taken to have (D: [Heywood] 34-38 % at full load; 0.30 on a
/// restricted rally engine, G), to get the fuel's power from the engine's.
pub const BRAKE_EFFICIENCY: f32 = 0.30;

// ---- Masses and sizes, per kW of peak power
/// The engine metal that follows the coolant's temperature, J/K per kW (G: 0.25 kg of block and head per kW, half of
/// it wet, at 0.8 kJ/kgK for aluminium and iron: a 200 kW engine's 100 kg).
const METAL_HEAT_CAPACITY: f32 = 200.0;
/// The coolant, kg per kW (G: 6 L for 200 kW).
const COOLANT_MASS: f32 = 0.03;
/// The coolant's specific heat, J/kgK (textbook: a 50/50 mix of glycol and water).
const COOLANT_CP: f32 = 3400.0;
/// The oil, kg per kW (G: 5 kg for 200 kW).
const OIL_MASS: f32 = 0.025;
/// The oil's specific heat, J/kgK (textbook: engine oil at 100 °C).
const OIL_CP: f32 = 2000.0;
/// The sump, filter and bearing metal that follow the oil, J/K per kW (G).
const OIL_METAL_HEAT_CAPACITY: f32 = 100.0;
/// The radiator core's face, m2 per kW (G: 0.4 m2 at 200 kW, a large rally core).
const RADIATOR_FACE: f32 = 2.0e-3;
/// The core's NTU at [`DESIGN_FACE_SPEED`] (G: compact crossflow cores run 0.5-1.5, [Kays and London]).
const DESIGN_NTU: f32 = 0.75;
const DESIGN_FACE_SPEED: f32 = 10.0;
/// The core's conductance follows the air's flow to this power (textbook: the air side's film coefficient over Re^0.6
/// on a compact core), so NTU goes with the flow to the -0.4.
const UA_FLOW_EXPONENT: f32 = 0.6;
/// The ram air at the core is this share of the car's speed (G: a ducted grille takes 0.2-0.5 of it).
const RAM_RATIO: f32 = 0.3;
/// The engine's outside, W/K per kW: natural and bay convection from 0.006 m2 per kW at 20 W/m2K (G, textbook
/// convection coefficients); what a stopped water pump leaves of the radiator's rejection.
const BODY_CONDUCTANCE: f32 = 0.12;
/// The oil to the coolant through the oil-water exchanger, W/K per kW (G: a 150 W/K plate cooler at 250 kW).
const OIL_COOLANT_CONDUCTANCE: f32 = 0.6;
/// The oil cooler to the air at the design face speed, W/K per kW (G: 10 kW at 40-50 K on 200 kW is 250 W/K).
const OIL_COOLER_CONDUCTANCE: f32 = 1.0;
/// The oil cooler's thermostat opens over this band, K (G: race oil circuits open the cooler from 85 °C, fully at 100 °C,
/// so the oil is not overcooled at light load).
const OIL_OPEN: f32 = 358.15;
const OIL_FULL: f32 = 373.15;
/// The air's density, kg/m³, and specific heat, J/kgK (textbook: dry air at 20 °C).
const AIR_DENSITY: f32 = 1.2;
const AIR_CP: f32 = 1005.0;

// ---- Losses
/// The coolant system's cap, Pa over the air (a guess among caps of 1.0 to 1.4 bar).
const CAP_PRESSURE: f32 = 1.1e5;
/// A radiator hole at the full damage word's area, m2 (G: a 6 mm by 5 mm split).
const RADIATOR_HOLE: f32 = 3.0e-5;
/// The radiator's damage word under which the core is bent, not split, and loses rejection only (the NTU's); over it the
/// tubes split and the hole's share grows from 0 here to 1 at the word's 1 (G, the product's call: fins and tubes
/// bent by a moderate hit run hot and hold, as NGP's word does; a split core leaks).
pub const RADIATOR_SPLIT: f32 = 0.3;
/// The coolant's density, kg/m3 (textbook: a 50/50 mix of glycol and water).
const COOLANT_DENSITY: f32 = 1070.0;
/// The hole's discharge coefficient (textbook: a sharp-edged orifice).
const DISCHARGE: f32 = 0.6;
/// The coolant's boiling point at the cap's pressure, K (textbook: a 50/50 mix at 2.1 bar absolute, 129 °C).
pub const T_BOIL: f32 = 402.15;
/// What a kilogram of coolant takes to boil off, J/kg (G: water's 2.26 MJ/kg, a little under for the glycol).
const BOIL_HEAT: f32 = 2.1e6;
/// The coolant level (a share of the full charge) above which the radiator is full, and under which the pump takes air
/// and the block is dry (G: the expansion tank holds the top 15 %; the heads are dry at a third).
const LEVEL_FULL: f32 = 0.85;
const LEVEL_DRY: f32 = 0.35;
/// The oil's hole at the damage word's lost pressure of 1, kg/s (a 2.5 mm hole at 4 bar: 0.6 x 4.9e-6 m2 x 30 m/s x
/// 850 kg/m3 = 0.075 kg/s, D by the orifice equation; the hole's size is G).
const OIL_LEAK: f32 = 0.075;

// ---- Consequences
/// The ECU derates over this coolant temperature, K (G: race ECUs retard and cut from 110 °C), to the loss
/// [`DERATE_LOSS`] of the indicated torque at [`T_FAIL`].
const T_DERATE: f32 = 383.15;
const DERATE_LOSS: f32 = 0.6;
/// The block's limit, K (G: aluminium heads warp and the head gasket lets go at 130-150 °C; 150 °C), and the oil's, K
/// (G: oils coke and shear down from 150 °C steadily, 180 °C bulk is beyond any race oil).
pub const T_FAIL: f32 = 423.15;
pub const T_OIL_FAIL: f32 = 453.15;
/// The oil supply (the lower of the damage word's pressure and the sump's level) at which bearings begin to starve and
/// at which they run dry (G: a wet sump's pickup uncovers at 30-40 % of its charge).
const SUPPLY_OK: f32 = 0.5;
const SUPPLY_DRY: f32 = 0.15;
/// A dry crank's friction as a share of the peak torque, and how long it runs dry before the bearings go, s (G: a
/// spun bearing seizes in under a minute under load).
pub const DRY_FRICTION: f32 = 0.15;
const DRY_SECONDS: f32 = 60.0;

// ---- The oil pressure gauge: a gear pump feeding bearings through a relief valve
/// The pressure the pump makes against the bearings per rad/s of the crank at [`OIL_REFERENCE`], bar: 1.5 per 1000 rpm
/// (G: a rule of thumb gives 1 to 1.5 bar at a hot idle and 10 psi per 1000 rpm on the way up).
const PUMP_PRESSURE: f32 = 1.5 * 60.0 / (1000.0 * std::f32::consts::TAU);
/// The relief valve's pressure, bar: a hot engine reaches it a little over 3000 rpm (G).
const RELIEF_PRESSURE: f32 = 4.7;
/// The oil's temperature the pump's pressure is given at, K (95 °C), and the kelvins that thin or thicken it e-fold
/// (G).
const OIL_REFERENCE: f32 = 368.15;
const OIL_THINNING: f32 = 50.0;

/// The cooling parts' state as the damage gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cooling {
    /// The radiator's damage, 0 whole to 1 (the game's word): the share of the hole's area leaking and of the core's
    /// effectiveness lost.
    pub radiator: f32,
    /// The water pump turns.
    pub pump: bool,
    /// The oil pressure the damage left, 1 whole to 0.
    pub oil_pressure: f32,
    /// The oil cooler's damage, 0 whole to 1: its conductance lost.
    pub oil_cooler: f32,
}

impl Cooling {
    pub const WHOLE: Cooling = Cooling { radiator: 0.0, pump: true, oil_pressure: 1.0, oil_cooler: 0.0 };
}

/// What brought the engine down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The block over [`T_FAIL`] or the oil over [`T_OIL_FAIL`].
    Overheat,
    /// The bearings ran dry for [`DRY_SECONDS`].
    Oil,
    /// The damage rules killed the engine (an impact; [`EngineHeat::kill`]).
    Impact,
}

/// One step's facts.
#[derive(Clone, Copy, Debug)]
pub struct Inputs {
    pub dt: f32,
    /// The fuel's energy flow, W (the engine model's; 0 under a cut).
    pub fuel_power: f32,
    /// The engine's net crank power, W (negative: it drags the car).
    pub power: f32,
    /// The car's speed, m/s, and the air's temperature, K.
    pub speed: f32,
    pub air: f32,
    /// The engine's speed against its limit, 0..: the dry bearings' wear runs with it.
    pub speed_ratio: f32,
}

/// The heat state.
#[derive(Clone, Debug)]
pub struct EngineHeat {
    p: Params,
    /// The coolant and the metal at its temperature, K; the oil's.
    coolant: f32,
    oil: f32,
    /// What is left of the coolant and the oil, each a share of the full charge.
    coolant_level: f32,
    oil_level: f32,
    /// The dry bearings' wear, 0..1.
    wear: f32,
    cooling: Cooling,
    failure: Option<Failure>,
}

impl Params {
    /// The cooling of an engine of `power` watts at the crank.
    pub fn for_power(power: f32) -> Params {
        Params { power: power.max(1.0) }
    }

    fn kw(&self) -> f32 {
        self.power * 1e-3
    }
}

/// `x` from 0 at `a` to 1 at `b`, held outside.
fn ramp(x: f32, a: f32, b: f32) -> f32 {
    ((x - a) / (b - a)).clamp(0.0, 1.0)
}

impl EngineHeat {
    /// A warm engine at the thermostat's temperature, as a rally car starts a stage (D: the coolant at the thermostat's
    /// rating, the oil with it), the coolant and oil full and the cooling whole.
    pub fn new(p: Params) -> EngineHeat {
        EngineHeat {
            p,
            coolant: T_OPEN,
            oil: T_OPEN,
            coolant_level: 1.0,
            oil_level: 1.0,
            wear: 0.0,
            cooling: Cooling::WHOLE,
            failure: None,
        }
    }

    /// Back to the warm start with the cooling whole.
    pub fn restart(&mut self) {
        *self = EngineHeat::new(self.p);
    }

    /// The cooling parts' state from now on.
    pub fn set_cooling(&mut self, cooling: Cooling) {
        self.cooling = Cooling {
            radiator: cooling.radiator.clamp(0.0, 1.0),
            oil_pressure: cooling.oil_pressure.clamp(0.0, 1.0),
            oil_cooler: cooling.oil_cooler.clamp(0.0, 1.0),
            pump: cooling.pump,
        };
    }

    /// The coolant's temperature (the block's), K.
    pub fn coolant(&self) -> f32 {
        self.coolant
    }

    /// The oil's temperature, K: the engine model's friction reads it.
    pub fn oil(&self) -> f32 {
        self.oil
    }

    /// What is left of the coolant and of the oil, 0..1.
    pub fn levels(&self) -> (f32, f32) {
        (self.coolant_level, self.oil_level)
    }

    /// The engine is gone by the damage rules (an impact's engine kill): as a [`Failure`], it does not run again.
    pub fn kill(&mut self) {
        self.failure.get_or_insert(Failure::Impact);
    }

    /// Why the engine is gone, once it is.
    pub fn failure(&self) -> Option<Failure> {
        self.failure
    }

    /// The share of the indicated torque the ECU leaves over the coolant's temperature: 1 under [`T_DERATE`], falling
    /// to `1 - DERATE_LOSS` at [`T_FAIL`].
    pub fn derate(&self) -> f32 {
        1.0 - DERATE_LOSS * ramp(self.coolant, T_DERATE, T_FAIL)
    }

    /// The supply the bearings see, 0..1: the lower of the oil pressure the damage left and the sump's level.
    pub fn oil_supply(&self) -> f32 {
        self.cooling.oil_pressure.min(self.oil_level)
    }

    /// The oil pressure the gauge shows at the crank's speed, rad/s, bar: the pump's, rising with the speed and falling
    /// as the oil thins, up to the relief valve's, times what is left of the supply. A read only: nothing of the car
    /// follows it (the bearings follow [`EngineHeat::oil_supply`]).
    pub fn oil_pressure(&self, engine_speed: f32) -> f32 {
        let viscosity = libm::expf((OIL_REFERENCE - self.oil) / OIL_THINNING);
        (PUMP_PRESSURE * engine_speed.max(0.0) * viscosity).min(RELIEF_PRESSURE) * self.oil_supply()
    }

    /// How starved the bearings are, 0 fed to 1 dry.
    pub fn starvation(&self) -> f32 {
        1.0 - ramp(self.oil_supply(), SUPPLY_DRY, SUPPLY_OK)
    }

    /// The extra friction a starved crank has, N·m, at `peak_torque`.
    pub fn starved_friction(&self, peak_torque: f32) -> f32 {
        DRY_FRICTION * peak_torque * self.starvation()
    }

    /// The radiator's heat to the air at the car's `speed`, W, at the coolant's temperature now: the thermostat's opening,
    /// the effectiveness of the core at the air's flow (ram and fan), the lost core, the pump and the level.
    fn radiator(&self, speed: f32, air: f32) -> f32 {
        if !self.cooling.pump {
            return 0.0;
        }
        let opening = ramp(self.coolant, T_OPEN, T_FULL);
        let fan = ramp(self.coolant, T_FAN, T_FAN + FAN_BAND) * FAN_SPEED;
        let face = (RAM_RATIO * speed.max(0.0)).max(fan);
        let (flow, reference) = (self.air_flow(face), self.air_flow(DESIGN_FACE_SPEED));
        let ntu = DESIGN_NTU * libm::powf(flow / reference, UA_FLOW_EXPONENT - 1.0) * (1.0 - self.cooling.radiator);
        let effectiveness = 1.0 - libm::expf(-ntu);
        let circulation = ramp(self.coolant_level, LEVEL_DRY, LEVEL_FULL);
        opening * circulation * effectiveness * flow * (self.coolant - air).max(0.0)
    }

    /// The air's capacity rate through the core at face speed `face`, W/K.
    fn air_flow(&self, face: f32) -> f32 {
        AIR_DENSITY * RADIATOR_FACE * self.p.kw() * face.max(0.05) * AIR_CP
    }

    /// The oil cooler's heat to the air, W (the conductance follows the air's flow to the 0.6).
    fn oil_cooler(&self, speed: f32, air: f32) -> f32 {
        let face = (RAM_RATIO * speed.max(0.0)).max(0.3);
        let g = OIL_COOLER_CONDUCTANCE * self.p.kw() * libm::powf(face / DESIGN_FACE_SPEED, UA_FLOW_EXPONENT);
        ramp(self.oil, OIL_OPEN, OIL_FULL) * g * (1.0 - self.cooling.oil_cooler) * (self.oil - air).max(0.0)
    }

    /// One step.
    pub fn step(&mut self, x: &Inputs) {
        let dt = x.dt.clamp(0.0, 0.05);
        if dt == 0.0 {
            return;
        }
        let kw = self.p.kw();
        let t = &self.cooling;

        // The leaks: the radiator's hole under the system's pressure (which builds as the coolant warms), the oil's.
        let pressure = CAP_PRESSURE * ramp(self.coolant, x.air, T_OPEN + 20.0);
        let coolant_charge = COOLANT_MASS * kw;
        let hole = ramp(t.radiator, RADIATOR_SPLIT, 1.0);
        let leak = DISCHARGE * RADIATOR_HOLE * hole * (2.0 * pressure * COOLANT_DENSITY).sqrt();
        self.coolant_level = (self.coolant_level - leak * dt / coolant_charge).max(0.0);
        let oil_charge = OIL_MASS * kw;
        self.oil_level = (self.oil_level - OIL_LEAK * (1.0 - t.oil_pressure) * dt / oil_charge).max(0.0);

        // The heat in: the engine's share of the fuel's energy, and what a dragged engine absorbs.
        let motored = (-x.power).max(0.0) * MOTORED_SHARE;
        let q = HEAT_SHARE * x.fuel_power.max(0.0) + motored;
        let (q_oil, q_coolant) = (OIL_SHARE * q, (1.0 - OIL_SHARE) * q);

        let exchange = OIL_COOLANT_CONDUCTANCE * kw * (self.oil - self.coolant);
        let body = BODY_CONDUCTANCE * kw * (self.coolant - x.air);
        let coolant_net = q_coolant + exchange - self.radiator(x.speed, x.air) - body;
        let oil_net = q_oil - exchange - self.oil_cooler(x.speed, x.air);

        let coolant_capacity = METAL_HEAT_CAPACITY * kw + self.coolant_level * coolant_charge * COOLANT_CP;
        let oil_capacity = OIL_METAL_HEAT_CAPACITY * kw + self.oil_level * oil_charge * OIL_CP;
        self.coolant += coolant_net * dt / coolant_capacity;
        self.oil += oil_net * dt / oil_capacity;

        // Past its boiling point the coolant holds there and boils away what the heat would warm it by.
        if self.coolant > T_BOIL && self.coolant_level > 0.0 {
            let excess = (self.coolant - T_BOIL) * coolant_capacity;
            let boiled = (excess / BOIL_HEAT / coolant_charge).min(self.coolant_level);
            self.coolant_level -= boiled;
            self.coolant = T_BOIL + (excess - boiled * coolant_charge * BOIL_HEAT).max(0.0) / coolant_capacity;
        }

        // The bearings: the dry run's wear, and what ends the engine.
        self.wear = (self.wear + self.starvation() * x.speed_ratio.clamp(0.0, 1.0) * dt / DRY_SECONDS).min(1.0);
        if self.failure.is_none() {
            self.failure = if self.coolant >= T_FAIL || self.oil >= T_OIL_FAIL {
                Some(Failure::Overheat)
            } else if self.wear >= 1.0 {
                Some(Failure::Oil)
            } else {
                None
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POWER: f32 = 200_000.0;
    const AIR: f32 = 288.15;
    const DT: f32 = 1.0 / 720.0;

    /// A step at `load` (of the peak power at the crank, the fuel at [`BRAKE_EFFICIENCY`]) and `speed` m/s.
    fn at(load: f32, speed: f32) -> Inputs {
        let power = load * POWER;
        Inputs { dt: DT, fuel_power: power / BRAKE_EFFICIENCY, power, speed, air: AIR, speed_ratio: 0.7 }
    }

    fn run(heat: &mut EngineHeat, seconds: f32, input: Inputs) {
        for _ in 0..(seconds / DT) as usize {
            heat.step(&input);
        }
    }

    fn new() -> EngineHeat {
        EngineHeat::new(Params::for_power(POWER))
    }

    /// Seconds until `done`, or None within `limit`.
    fn time_to(heat: &mut EngineHeat, limit: f32, input: Inputs, done: impl Fn(&EngineHeat) -> bool) -> Option<f32> {
        for k in 0..(limit / DT) as usize {
            heat.step(&input);
            if done(heat) {
                return Some(k as f32 * DT);
            }
        }
        None
    }

    #[test]
    fn the_start_is_the_thermostats_and_a_stage_holds_it() {
        let mut h = new();
        assert_eq!((h.coolant(), h.oil()), (T_OPEN, T_OPEN));
        // A stage: ten minutes of 45 % load at 25 m/s, with a minute of 85 % in each three and a hairpin of idling
        // at 8 m/s.
        let (mut lo, mut hi, mut oil_hi) = (f32::MAX, 0.0f32, 0.0f32);
        for _ in 0..4 {
            for (seconds, load, speed) in [(120.0, 0.45, 25.0), (60.0, 0.85, 35.0), (20.0, 0.05, 8.0)] {
                for _ in 0..(seconds / DT) as usize {
                    h.step(&at(load, speed));
                    (lo, hi, oil_hi) = (lo.min(h.coolant()), hi.max(h.coolant()), oil_hi.max(h.oil()));
                }
            }
        }
        assert!(lo > T_OPEN - 3.0 && hi < T_FULL + 6.0, "coolant {lo}..{hi}");
        assert!(oil_hi < T_FULL + 25.0 && h.oil() > 350.0, "oil {oil_hi} {}", h.oil());
        assert_eq!(h.failure(), None);
        assert!(h.derate() == 1.0);
    }

    #[test]
    fn the_thermostat_holds_the_radiator_shut_until_it_opens() {
        let mut h = new();
        h.coolant = 330.0;
        assert_eq!(h.radiator(30.0, AIR), 0.0);
        h.coolant = T_OPEN + 0.5 * (T_FULL - T_OPEN);
        let half = h.radiator(30.0, AIR);
        h.coolant = T_FULL;
        let full = h.radiator(30.0, AIR);
        assert!(half > 0.0 && full > 2.0 * half * 0.9, "{half} {full}");
        // A cold engine under load warms through the band, not past it.
        let mut cold = new();
        cold.coolant = 320.0;
        cold.oil = 320.0;
        run(&mut cold, 400.0, at(0.5, 25.0));
        assert!(cold.coolant() > T_OPEN - 5.0 && cold.coolant() < T_FULL + 5.0, "{}", cold.coolant());
    }

    #[test]
    fn the_fan_cools_a_stopped_car() {
        let mut h = new();
        h.coolant = T_FULL + 3.0;
        let stopped = h.radiator(0.0, AIR);
        assert!(stopped > 0.05 * HEAT_SHARE * POWER, "{stopped}");
    }

    #[test]
    fn a_leaking_radiator_overheats_in_the_expected_time() {
        // A radiator at 0.6 of the word, the car at 45 % load: the coolant leaks away over a minute or two and the
        // engine boils and fails inside a few minutes.
        let mut h = new();
        h.set_cooling(Cooling { radiator: 0.6, ..Cooling::WHOLE });
        let input = at(0.45, 25.0);
        let boil = time_to(&mut h, 600.0, input, |h| h.coolant() >= T_BOIL - 0.5).expect("it boils");
        assert!((20.0..400.0).contains(&boil), "boils at {boil} s");
        let fail = time_to(&mut h, 900.0, input, |h| h.failure().is_some()).expect("it fails");
        assert!(boil + fail < 900.0, "fails {fail} s after boiling");
        assert_eq!(h.failure(), Some(Failure::Overheat));
        // The same car with a whole radiator never gets there.
        let mut whole = new();
        run(&mut whole, 900.0, input);
        assert!(whole.failure().is_none() && whole.coolant() < T_FULL + 6.0);
    }

    #[test]
    fn a_bent_core_runs_hot_and_holds_without_leaking() {
        let mut h = new();
        h.set_cooling(Cooling { radiator: RADIATOR_SPLIT, ..Cooling::WHOLE });
        let input = at(0.45, 25.0);
        run(&mut h, 900.0, input);
        assert_eq!(h.levels().0, 1.0, "the coolant leaked");
        assert!(h.failure().is_none() && h.coolant() < T_DERATE, "{}", h.coolant());
        let mut whole = new();
        run(&mut whole, 900.0, input);
        assert!(h.coolant() > whole.coolant(), "{} {}", h.coolant(), whole.coolant());
    }

    #[test]
    fn a_killed_engine_stays_failed() {
        let mut h = new();
        h.kill();
        assert_eq!(h.failure(), Some(Failure::Impact));
        h.kill();
        assert_eq!(h.failure(), Some(Failure::Impact));
    }

    #[test]
    fn a_small_leak_is_slower_than_a_large_one() {
        let time = |r: f32| {
            let mut h = new();
            h.set_cooling(Cooling { radiator: r, ..Cooling::WHOLE });
            time_to(&mut h, 1800.0, at(0.45, 25.0), |h| h.failure().is_some()).unwrap_or(f32::MAX)
        };
        let (small, large) = (time(0.4), time(0.9));
        assert!(large < small, "{large} {small}");
    }

    #[test]
    fn a_dead_water_pump_leaves_the_engine_its_convection() {
        let mut h = new();
        h.set_cooling(Cooling { pump: false, ..Cooling::WHOLE });
        assert_eq!(h.radiator(30.0, AIR), 0.0);
        let input = at(0.45, 25.0);
        let hot = time_to(&mut h, 600.0, input, |h| h.coolant() > T_DERATE).expect("it overheats");
        assert!((5.0..120.0).contains(&hot), "{hot} s to the derate");
        assert!(h.derate() < 1.0);
        // Idling it loses less than it makes; a minute at idle barely moves it.
        let mut idle = new();
        idle.set_cooling(Cooling { pump: false, ..Cooling::WHOLE });
        run(&mut idle, 60.0, at(0.01, 0.0));
        assert!(idle.coolant() < T_DERATE, "{}", idle.coolant());
    }

    #[test]
    fn a_leaking_oil_system_starves_the_bearings() {
        let mut h = new();
        h.set_cooling(Cooling { oil_pressure: 0.7, ..Cooling::WHOLE });
        assert_eq!(h.starvation(), 0.0);
        let input = at(0.45, 25.0);
        let starved = time_to(&mut h, 600.0, input, |h| h.starvation() > 0.5).expect("it starves");
        assert!((30.0..300.0).contains(&starved), "{starved}");
        assert!(h.starved_friction(300.0) > 0.0);
        let fail = time_to(&mut h, 600.0, input, |h| h.failure().is_some()).expect("the bearings go");
        assert_eq!(h.failure(), Some(Failure::Oil));
        assert!(fail > 10.0, "{fail}");
    }

    #[test]
    fn a_damaged_oil_cooler_runs_the_oil_hotter() {
        let steady = |d: f32| {
            let mut h = new();
            h.set_cooling(Cooling { oil_cooler: d, ..Cooling::WHOLE });
            run(&mut h, 600.0, at(0.6, 25.0));
            h.oil()
        };
        assert!(steady(1.0) > steady(0.0) + 5.0);
    }

    #[test]
    fn the_oil_pressure_follows_the_crank_the_oil_and_the_supply() {
        let rpm = |rpm: f32| rpm * std::f32::consts::TAU / 60.0;
        let mut h = new();
        h.oil = OIL_REFERENCE;
        assert_eq!(h.oil_pressure(0.0), 0.0, "a stopped engine");
        let idle = h.oil_pressure(rpm(900.0));
        assert!((1.0..1.5).contains(&idle), "a hot idle: {idle}");
        assert!(h.oil_pressure(rpm(2000.0)) > 2.0 * idle);
        assert!(h.oil_pressure(rpm(3000.0)) > 4.4);
        // The relief valve holds it from there.
        assert_eq!(h.oil_pressure(rpm(3500.0)), RELIEF_PRESSURE);
        assert_eq!(h.oil_pressure(rpm(8000.0)), RELIEF_PRESSURE);
        // Hotter oil is thinner; cold oil opens the relief valve at idle.
        h.oil = OIL_REFERENCE + 30.0;
        let hot = h.oil_pressure(rpm(900.0));
        assert!(hot > 0.5 && hot < 0.7 * idle, "{hot}");
        h.oil = 288.15;
        assert_eq!(h.oil_pressure(rpm(900.0)), RELIEF_PRESSURE);
        // A leaking system loses its share at any speed.
        h.set_cooling(Cooling { oil_pressure: 0.4, ..Cooling::WHOLE });
        assert_eq!(h.oil_pressure(rpm(6000.0)), 0.4 * RELIEF_PRESSURE);
    }

    #[test]
    fn restart_is_the_warm_start_again() {
        let mut h = new();
        h.set_cooling(Cooling { radiator: 0.5, ..Cooling::WHOLE });
        run(&mut h, 300.0, at(0.5, 25.0));
        h.restart();
        assert_eq!((h.coolant(), h.oil(), h.levels()), (T_OPEN, T_OPEN, (1.0, 1.0)));
        assert_eq!(h.cooling, Cooling::WHOLE);
    }
}
