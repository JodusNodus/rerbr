//! The damage state: the words the game carries from one stage to the next (`CCarDamageHandler::CopyFrom`: 64 zone
//! levels, 64 zone floats and 0xFA tail words), which is everything the HUD, the dents, the sounds, the service park
//! and the saves read. Held as [`CarriedDamage`] itself (lossless both ways), with typed access to the words the rules
//! use.

use rbr_gameplay::car_damage::{CarriedDamage, ZONES};

/// The words the rules read and write, by their handler offsets (`notes/physics.md` "Damage").
pub mod at {
    /// The count of resets and of level settings (`reset_damage`, `set_level`).
    pub const RESET_COUNT: u32 = 0x3A10;
    pub const LEVEL_COUNT: u32 = 0x3A14;
    /// The differentials' flags (+8 each, 3) and their wear floats (the flag's neighbour).
    pub const DIFFERENTIAL: u32 = 0x3A1C;
    /// The driveshafts' words (+0xC each, 4).
    pub const DRIVESHAFT: u32 = 0x3A30;
    /// The set-by-damage flag (driveshaft and gearbox events).
    pub const DRIVE_EVENT: u32 = 0x3A88;
    /// The gear actuator's enable (the drive block's `enable`, repair id 31): 0 stops the gear trim and shifts.
    pub const GEAR_ACTUATOR: u32 = 0x3A90;
    pub const STARTER: u32 = 0x3A94;
    pub const BRAKE_CIRCUIT: u32 = 0x3A98;
    pub const CLUTCH: u32 = 0x3A9C;
    pub const GEARBOX: u32 = 0x3AA0;
    pub const HYDRAULICS: u32 = 0x3AA8;
    pub const WATER_PUMP: u32 = 0x3AF4;
    pub const RADIATOR: u32 = 0x3B00;
    pub const OIL_PRESSURE: u32 = 0x3B08;
    pub const OIL_COOLER: u32 = 0x3B0C;
    pub const COOLING_WEAR: u32 = 0x3B10;
    /// The windscreen's enable word and the engine's fire word (`EngineGate`).
    pub const ENGINE_GATE: u32 = 0x3B20;
    pub const FIRE: u32 = 0x3B24;
    /// The lamps' pairs (8 bytes each) by light kind, and the kind's flag.
    pub const LAMPS: [(u32, u32); 6] =
        [(0x3B40, 0x3B28), (0x3B60, 0x3B2C), (0x3B80, 0x3B3C), (0x3BA0, 0x3B30), (0x3BC0, 0x3B34), (0x3BE0, 0x3B38)];
    /// The electrics' master word.
    pub const ELECTRICS: u32 = 0x3C00;
    /// The tyres' part words (0x20 each, 8 floats; NGP's wear sectors), which the physical car's tyres write as the
    /// share of their pressure lost. So their wear cannot be here: it goes from stage to stage beside the damage
    /// (`--tyre-wear`).
    pub const TYRE: u32 = 0x3D04;
    /// The wheels' damage records (0x38 each): the top mount's side deflection is at +4.
    pub const WHEEL_RECORD: u32 = 0x3C04;
    pub const TOP_MOUNT_SIDE: u32 = 0x3C08;
    /// The wheels' control arms (at +0xC of the records; ours alone writes them).
    pub const CONTROL_ARM: u32 = 0x3C10;
    /// The hinged bodies' lock and break words (0xC each, 4), the mounted bodies' state words (4 each).
    pub const HINGED_LOCK: u32 = 0x3D84;
    pub const HINGED_BODY: u32 = 0x3D88;
    pub const BODY_STATE: u32 = 0x3DB4;
    pub const WINDSCREEN_CHIPS: u32 = 0x3DC4;
    pub const WINDSCREEN_CRACKS: u32 = 0x3DD8;
    /// The seed of the draws, the speed threshold of the hinged and mounted bodies, the level.
    pub const SEED: u32 = 0x3DE8;
    pub const THRESHOLD: u32 = 0x3DEC;
    pub const LEVEL: u32 = 0x3DF0;
    /// The level's fractions: the scale, the top level's flag, the wheels' and the bodies' shares.
    pub const SCALE: u32 = 0x3A8C;
    pub const TOP_LEVEL: u32 = 0x3AB0;
    pub const WHEEL_SHARES: [u32; 4] = [0x3C38, 0x3C70, 0x3CA8, 0x3CE0];
    pub const BODY_SHARES: [u32; 4] = [0x3CE4, 0x3CEC, 0x3CF4, 0x3CFC];
}

/// The car's damage: [`CarriedDamage`]'s words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageState {
    words: CarriedDamage,
}

/// The damage level `--damage` sets (the game's option: off, safe, reduced, realistic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Level {
    Off,
    Safe,
    Reduced,
    #[default]
    Realistic,
}

impl Level {
    /// The level's word (+0x3DF0).
    pub fn word(self) -> u32 {
        self as u32
    }

    /// `CCarDamageHandler::SetLevel`'s threshold (+0x3DEC): 0 for off, 0.2, 0.7, and 1.0 for the top level.
    pub fn threshold(self) -> f32 {
        match self {
            Level::Off => 0.0,
            Level::Safe => 0.2,
            Level::Reduced => 0.7,
            Level::Realistic => 1.0,
        }
    }

    /// `Slot4`'s fractions for the level: the wheels' share, the bodies' share, the scale, the top level's flag.
    fn fractions(self) -> (f32, f32, f32, u32) {
        match self {
            Level::Off => (0.0, 0.0, 0.0, 0),
            Level::Safe => (0.5, 0.5, 0.2, 0),
            Level::Reduced => (0.8, 0.95, 0.6, 0),
            Level::Realistic => (1.0, 1.0, 1.0, 1),
        }
    }

    /// The level of a level word, as the handler reads it (an unknown word is the top level, as `SetLevel`'s).
    pub fn of_word(word: u32) -> Level {
        match word {
            0 => Level::Off,
            1 => Level::Safe,
            2 => Level::Reduced,
            _ => Level::Realistic,
        }
    }
}

impl DamageState {
    /// A car with no damage at `level` and the draws' `seed`: the handler as the boot leaves it (constructed, reset,
    /// the level set and `Slot4` run).
    pub fn new(level: Level, seed: u32) -> Self {
        let mut s = DamageState { words: CarriedDamage::default() };
        let ones: &[u32] =
            &[0x3A1C, 0x3A24, 0x3A2C, 0x3A88, 0x3A90, 0x3A94, 0x3A98, 0x3AA8, 0x3AF4, 0x3B20, 0x3C00, 0x3DE4];
        let floats: &[u32] = &[0x3A18, 0x3A20, 0x3A28, 0x3A9C, 0x3AA0, 0x3AA4, 0x3ABC, 0x3ACC, 0x3ADC, 0x3AEC, 0x3AF8];
        let floats2: &[u32] = &[0x3AFC, 0x3B04, 0x3B08];
        for &w in ones {
            s.set_u32(w, 1);
        }
        for &w in floats.iter().chain(floats2) {
            s.set_f32(w, 1.0);
        }
        // The driveshafts' words and their neighbours, the wear floats, the lamps, the hinged bodies and the
        // electrics.
        for k in 0..4 {
            s.set_u32(at::DRIVESHAFT + 0xC * k, 1);
            s.set_u32(at::DRIVESHAFT + 4 + 0xC * k, 1);
        }
        for k in 0..10 {
            s.set_f32(0x3A60 + 4 * k, 1.0);
        }
        for k in 0..(0x3C00 - 0x3B40) / 4 {
            s.set_u32(0x3B40 + 4 * k, 1);
        }
        for k in 0..12 {
            s.set_u32(at::HINGED_LOCK + 4 * k, 1);
        }
        for k in 0..9 {
            s.set_u32(at::WINDSCREEN_CHIPS + 4 * k, 1);
        }
        s.set_u32(at::RESET_COUNT, 3);
        s.set_u32(at::SEED, seed);
        s.set_level(level);
        s
    }

    /// The state as the game's carried words.
    pub fn to_carried(&self) -> CarriedDamage {
        self.words.clone()
    }

    pub fn as_carried(&self) -> &CarriedDamage {
        &self.words
    }

    /// The state from the game's carried words (a championship's, `--damage-in`).
    pub fn from_carried(words: CarriedDamage) -> Self {
        DamageState { words }
    }

    pub fn u32(&self, at: u32) -> u32 {
        self.words.get(at).unwrap_or(0)
    }

    pub fn f32(&self, at: u32) -> f32 {
        f32::from_bits(self.u32(at))
    }

    pub fn set_u32(&mut self, at: u32, word: u32) {
        self.words.set(at, word);
    }

    pub fn set_f32(&mut self, at: u32, value: f32) {
        self.set_u32(at, value.to_bits());
    }

    /// Zone `z`'s damage level (its raise's value, 0 to above 1).
    pub fn zone(&self, z: usize) -> f32 {
        f32::from_bits(self.words.zones[z])
    }

    pub fn set_zone(&mut self, z: usize, value: f32) {
        self.words.zones[z] = value.to_bits();
    }

    /// Zone `z`'s dent (its level capped at 1, the float the renderer reads).
    pub fn dent(&self, z: usize) -> f32 {
        f32::from_bits(self.words.floats[z])
    }

    pub fn set_dent(&mut self, z: usize, value: f32) {
        self.words.floats[z] = value.to_bits();
    }

    /// The damage level word.
    pub fn level(&self) -> Level {
        Level::of_word(self.u32(at::LEVEL))
    }

    /// Whether the car can still drive (`CCarDamageHandler::Test3B20`, `drivable_with` in the port): the engine's gate
    /// word and the gearbox's level are not 0, and fewer than three of the four driveshafts are gone.
    pub fn drivable(&self) -> bool {
        if self.u32(at::ENGINE_GATE) == 0 || self.f32(at::GEARBOX) == 0.0 {
            return false;
        }
        (0..4).filter(|k| self.u32(at::DRIVESHAFT + 0xC * k) == 0).count() < 3
    }

    /// Wheel `w`'s tyre as the share of its pressure lost, 0 whole to 1 flat: the mean of the part's eight floats, as the
    /// game's part level reads them (`ngp_level`), held to 0..1.
    pub fn tyre_deflation(&self, w: usize) -> f32 {
        let sum: f32 = (0..8).map(|k| self.f32(at::TYRE + 0x20 * w as u32 + 4 * k)).sum();
        let mean = sum / 8.0;
        if mean > 0.0 {
            mean.min(1.0)
        } else {
            0.0
        }
    }

    /// Write wheel `w`'s tyre as lost `deflation` (0 to 1) of its pressure, in all eight floats (a repair zeroes them).
    pub fn set_tyre_deflation(&mut self, w: usize, deflation: f32) {
        let d = if deflation.is_finite() { deflation.clamp(0.0, 1.0) } else { 0.0 };
        for k in 0..8 {
            self.set_f32(at::TYRE + 0x20 * w as u32 + 4 * k, d);
        }
    }

    /// The radiator's damage word, 0 whole to 0.9 (`CEngineRadiatorDamage` reads one minus it).
    pub fn radiator_damage(&self) -> f32 {
        self.f32(at::RADIATOR)
    }

    /// The water pump still turns.
    pub fn water_pump_ok(&self) -> bool {
        self.u32(at::WATER_PUMP) != 0
    }

    /// The oil pressure the damage left, 1 whole to 0.
    pub fn oil_pressure(&self) -> f32 {
        self.f32(at::OIL_PRESSURE)
    }

    /// The oil cooler's damage word, 0 whole to 1.
    pub fn oil_cooler_damage(&self) -> f32 {
        self.f32(at::OIL_COOLER)
    }

    /// The engine's gate word is set: the engine runs (the engine kill, an impact's or an overheat's, clears it).
    pub fn engine_alive(&self) -> bool {
        self.u32(at::ENGINE_GATE) != 0
    }

    /// Ends the engine as the engine kill does: the gate word clears, so the car is no longer [`DamageState::drivable`]
    /// (the HUD's car status, the end page and `--damage-out` read the word). The engine's fire and the starter and
    /// electrics words are the impact's (`EngineGate`), not touched here.
    pub fn kill_engine(&mut self) {
        self.set_u32(at::ENGINE_GATE, 0);
    }

    /// The seed of the draws (stepped by each).
    pub fn seed(&self) -> u32 {
        self.u32(at::SEED)
    }

    /// `SetLevel` (the level, its threshold, the call counted) and `Slot4`'s level words: the fractions of the wheels
    /// and bodies, the scale and the top level's flag, and each zone's float capped to 0..1 (`damage::set_level`,
    /// `layout::damage_level_fractions`).
    pub fn set_level(&mut self, level: Level) {
        self.set_u32(at::LEVEL_COUNT, self.u32(at::LEVEL_COUNT).wrapping_add(1));
        self.set_u32(at::LEVEL, level.word());
        self.set_f32(at::THRESHOLD, level.threshold());
        let (wheel, body, scale, top) = level.fractions();
        for w in at::WHEEL_SHARES {
            self.set_f32(w, wheel);
        }
        for w in at::BODY_SHARES {
            self.set_f32(w, body);
        }
        self.set_u32(at::TOP_LEVEL, top);
        self.set_f32(at::SCALE, scale);
        for z in 0..ZONES {
            let v = self.zone(z);
            self.set_dent(
                z,
                if v < 0.0 {
                    0.0
                } else if v > 1.0 {
                    1.0
                } else {
                    v
                },
            );
        }
    }
}
