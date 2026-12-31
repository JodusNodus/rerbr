//! What a tyre grips with on each ground: one table a tyre ([`Table`], the `grip` of `data/tyres/*.json`), read as it
//! stands. A row is the friction (force over load) a new, warm tyre has at its reference load on the ground's reference
//! material ([`Ground::reference`]): sideways, braking, driving and with the wheel locked. On hard ground it is where the
//! friction law starts, so a sweep's peak reads a few per cent under it (`tests/tyre_ranges.rs` prints the peaks); on soil it
//! is the peak.
//!
//! The world's materials only tell grounds of one kind apart: a row is scaled by the material's friction over the
//! reference material's, and by what the loose layer's depth and dampness do ([`Ground::layer`]). Where the numbers come
//! from: `data/tyres/SOURCES.md` "Grip"; what is published for each: `data/tyre-ranges.csv`.

use crate::brush;
use serde::Deserialize;

/// The friction a tyre has on a ground.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(from = "Row")]
pub struct Grip {
    pub side: f64,
    pub brake: f64,
    /// Driving over braking.
    pub drive: f64,
    /// With the wheel locked over braking: under 1 the slide loses, over 1 the wheel heaps the ground up ahead of it.
    pub locked: f64,
}

/// A row as the tyre files state it, every column a friction; without `drive` the tyre drives as it brakes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    side: f64,
    brake: f64,
    drive: Option<f64>,
    locked: f64,
}

impl From<Row> for Grip {
    fn from(r: Row) -> Grip {
        Grip { side: r.side, brake: r.brake, drive: r.drive.unwrap_or(r.brake) / r.brake, locked: r.locked / r.brake }
    }
}

impl Grip {
    /// This grip `f` times as high.
    pub fn times(self, f: f64) -> Grip {
        Grip { side: self.side * f, brake: self.brake * f, ..self }
    }

    /// Between this grip (`t` 0) and `other` (1).
    pub fn towards(self, other: Grip, t: f64) -> Grip {
        let mix = |a: f64, b: f64| a + (b - a) * t;
        Grip {
            side: mix(self.side, other.side),
            brake: mix(self.brake, other.brake),
            drive: mix(self.drive, other.drive),
            locked: mix(self.locked, other.locked),
        }
    }
}

/// A ground's rows dry and wet; the damp ones are between them.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weather {
    pub dry: Grip,
    pub wet: Grip,
}

/// A tyre's grip on every ground.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub tarmac: Weather,
    /// Fraction added to adhesion on damp tarmac, estimated from rolling
    /// side and braking peaks. Both axes keep their sliding friction.
    #[serde(default)]
    pub tarmac_damp_adhesion_gain: f64,
    pub gravel: Weather,
    pub dirt: Weather,
    pub grass: Weather,
    pub rough: Weather,
    pub other_hard: Weather,
    pub snow: Grip,
    pub ice: Grip,
}

/// The kinds of ground a tyre has its own grip on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Tarmac,
    Gravel,
    /// Dirt, and small rocks lying in it.
    Dirt,
    Grass,
    /// Rough ground with no kind of its own.
    Rough,
    /// Hard things with no kind of their own: rocks, trunks, poles, an unnamed material.
    OtherHard,
    Snow,
    Ice,
}

/// A material of the world as a row is stated on it: NGP's id, its friction (`myStatic`) and its loose layer, m.
#[derive(Clone, Copy, Debug)]
pub struct Reference {
    pub id: u32,
    pub friction: f64,
    pub depth: f64,
}

/// The factor on a ground's grip at its loose layer's depth, linear between the two depths (m) and held past them.
/// Gravel: NGP's loosest gravel (30 mm) is 3 % under the firm one its Finland stands on (15 mm), the six dry gravel
/// rallies' braking falls 5 to 14 % from Finland's; with this the loosest is 7 % under it, no more, to keep the stages
/// near their authors' design (user decision 2026-11-11, `notes/tyre-evidence.md`).
/// Dirt: packed earth holds near gravel's level and loose earth about two thirds of it (0.80-1.10 against 0.45-0.75;
/// `notes/tyre-realism.md`), where NGP's Dirt_Soft (20 mm) is 0.90 of its Dirt_Hard (9 mm). Snow: the crews' levels
/// are packed snow's, and tyres lose about a third on loose snow; NGP's deep snow (30 mm) is 0.96-0.98 of its shallow.
pub const GRAVEL_DEPTH_LEVEL: [(f64, f64); 2] = [(0.015, 1.0), (0.030, 0.96)];
pub const DIRT_DEPTH_LEVEL: [(f64, f64); 2] = [(0.009, 1.0), (0.020, 0.80)];
pub const SNOW_DEPTH_LEVEL: [(f64, f64); 2] = [(0.013, 1.0), (0.030, 0.92)];

fn depth_level([(d0, l0), (d1, l1)]: [(f64, f64); 2], depth: f64) -> f64 {
    l0 + (l1 - l0) * ((depth - d0) / (d1 - d0)).clamp(0.0, 1.0)
}

/// Gravel's level at damp over NGP's: NGP's damp gravel materials (WaterFactor 0.25) carry the dry friction × 0.925
/// (every `Gravel_*` id), and this takes that loss back out, so damp gravel grips as dry; wet keeps NGP's × 0.845-0.8525.
/// A user decision (2026-11-09) on this evidence: the one gravel road measured dry and sprinkled skids locked at 1.06-1.18
/// of dry (Moyer 1933), nothing measures a damp gravel loss, and wet ordinary gravel roads hold 0.76-0.90 of dry
/// (González 2015, Paige-Green).
pub const GRAVEL_DAMP_LEVEL: f64 = 1.0 / 0.925;

/// The factor on a locked wheel's gain over the rolling one ([`Grip::locked`]'s part over 1) on gravel deeper than the
/// row's ([`depth_level`]); a thinner layer leaves less to heap up, linear to none. The whole heap, a locked wheel at 1.3 of
/// the rolling peak, is on two layers: pea stone, 1.31 at walking pace (0.85 against driving's 0.65, `coutermarsh2010`) and
/// 1.24 from 48 km/h (0.80, `buck-coutermarsh-shoop-2010` Table 4), and 5 cm of crushed limestone, 1.25-1.30 of an ABS stop
/// (`nhtsa-1999-abs`). So it is whole by the thinner one's depth, which is a guess: the stones' ruts, dug to the asphalt,
/// were 25-44 mm to the top of rims the tyres threw up. 25 mm, as [`crate::loose::GRAVEL_DEPTH_ALPHA0_DEG`] takes them.
pub const GRAVEL_HEAP: [(f64, f64); 2] = [(0.015, 1.0), (0.025, 10.0 / 3.0)];

impl Ground {
    /// NGP's surface class `class` as a ground: classes 0 and 5 are one thing on soil and another on a hard surface.
    pub fn of(class: u32, soil: bool) -> Ground {
        match (class, soil) {
            (1, _) => Ground::Gravel,
            (2, _) => Ground::Tarmac,
            (3, _) => Ground::Snow,
            (4, _) => Ground::Dirt,
            (5, true) => Ground::Grass,
            (5, false) => Ground::Ice,
            (_, true) => Ground::Rough,
            (_, false) => Ground::OtherHard,
        }
    }

    /// The materials the ground's rows are stated on, dry and wet.
    pub fn reference(self) -> [Reference; 2] {
        let [dry, wet] = match self {
            Ground::Tarmac => [(37, 1.30, 0.0), (39, 1.105, 0.0)],
            Ground::Gravel => [(49, 0.8925, 0.015), (51, 0.76075, 0.015)],
            Ground::Dirt => [(133, 0.84, 0.009), (135, 0.714, 0.015)],
            Ground::Grass => [(97, 0.65, 0.02), (99, 0.5525, 0.02)],
            Ground::Rough => [(129, 0.65, 0.03), (130, 0.5525, 0.03)],
            Ground::OtherHard => [(0, 0.95, 0.0), (157, 0.73, 0.0)],
            Ground::Snow => [(101, 0.86, 0.013); 2],
            Ground::Ice => [(116, 0.10, 0.0); 2],
        };
        [dry, wet].map(|(id, friction, depth)| Reference { id, friction, depth })
    }

    /// What a loose layer `depth` m deep does to the ground's grip at the wetness `wetness`, past the material's friction.
    pub fn layer(self, depth: f64, wetness: f64) -> f64 {
        match self {
            Ground::Gravel => {
                (1.0 + (GRAVEL_DAMP_LEVEL - 1.0) * brush::damp_weight(wetness)) * depth_level(GRAVEL_DEPTH_LEVEL, depth)
            }
            Ground::Dirt => depth_level(DIRT_DEPTH_LEVEL, depth),
            Ground::Snow => depth_level(SNOW_DEPTH_LEVEL, depth),
            _ => 1.0,
        }
    }
}

impl Table {
    fn rows(&self, ground: Ground) -> Weather {
        match ground {
            Ground::Tarmac => self.tarmac,
            Ground::Gravel => self.gravel,
            Ground::Dirt => self.dirt,
            Ground::Grass => self.grass,
            Ground::Rough => self.rough,
            Ground::OtherHard => self.other_hard,
            Ground::Snow => Weather { dry: self.snow, wet: self.snow },
            Ground::Ice => Weather { dry: self.ice, wet: self.ice },
        }
    }

    /// The common damp loss can put a wet tread below its saturated peak.
    /// A blend of linear and quadratic falloff is a guess that follows
    /// the dip on the rig without moving either endpoint.
    pub fn tarmac_adhesion_factor(&self, wetness: f64) -> f64 {
        let d = brush::damp_weight(wetness);
        1.0 + self.tarmac_damp_adhesion_gain * (0.5 * d * (1.0 + d))
    }

    /// The grip on a material of `ground` with NGP's friction `friction`, its loose layer `depth` m deep, at the wetness
    /// `wetness`. Friction scales a row, but the ice row of a `studded` tyre is its studs' for the most part: there more
    /// friction adds what it gives the rubber.
    pub fn on(&self, ground: Ground, friction: f64, depth: f64, wetness: f64, studded: bool) -> Grip {
        if studded && ground == Ground::Ice {
            return self.ice.times(1.0 + (friction - ground.reference()[0].friction) / self.ice.brake);
        }
        let Weather { dry, wet } = self.rows(ground);
        let [on_dry, on_wet] = ground.reference();
        let level = friction * ground.layer(depth, wetness);
        let here = |row: Grip, r: Reference, w: f64| row.times(level / (r.friction * ground.layer(r.depth, w)));
        let mut grip = here(dry, on_dry, 0.0).towards(here(wet, on_wet, 1.0), wetness);
        if ground == Ground::Tarmac && self.tarmac_damp_adhesion_gain != 0.0 {
            let gain = self.tarmac_adhesion_factor(wetness);
            grip = grip.times(gain);
            // Both axes slide at brake * locked. Keep that friction fixed.
            grip.locked /= gain;
        }
        let heap = if ground == Ground::Gravel {
            (depth / on_dry.depth).clamp(0.0, 1.0) * depth_level(GRAVEL_HEAP, depth)
        } else {
            1.0
        };
        Grip { locked: 1.0 + (grip.locked - 1.0) * heap, ..grip }
    }

    /// The table of a tyre that takes every material's friction as it is, a wheel locked on a paved road at `locked` of it.
    pub fn plain(locked: f64) -> Table {
        let rows = |ground: Ground, locked: f64| {
            let [dry, wet] =
                ground.reference().map(|r| Grip { side: r.friction, brake: r.friction, drive: 1.0, locked });
            Weather { dry, wet }
        };
        Table {
            tarmac: rows(Ground::Tarmac, locked),
            tarmac_damp_adhesion_gain: 0.0,
            gravel: rows(Ground::Gravel, 1.0),
            dirt: rows(Ground::Dirt, 1.0),
            grass: rows(Ground::Grass, 1.0),
            rough: rows(Ground::Rough, 1.0),
            other_hard: rows(Ground::OtherHard, 1.0),
            snow: rows(Ground::Snow, 1.0).dry,
            ice: rows(Ground::Ice, 1.0).dry,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;

    const GROUNDS: [Ground; 8] = [
        Ground::Tarmac,
        Ground::Gravel,
        Ground::Dirt,
        Ground::Grass,
        Ground::Rough,
        Ground::OtherHard,
        Ground::Snow,
        Ground::Ice,
    ];

    fn near(a: Grip, b: Grip) -> bool {
        [(a.side, b.side), (a.brake, b.brake), (a.drive, b.drive), (a.locked, b.locked)]
            .iter()
            .all(|(a, b)| (a - b).abs() < 1e-12)
    }

    fn gravel(depth: f64, friction: f64, wetness: f64) -> Grip {
        catalogue::for_kind(3).grip.on(Ground::Gravel, friction, depth, wetness, false)
    }

    #[test]
    fn a_tyre_on_a_rows_own_material_has_the_rows_grip() {
        for (ty, ground) in catalogue::types().iter().flat_map(|ty| GROUNDS.map(|g| (ty, g))) {
            let rows = ty.grip.rows(ground);
            for (row, r, wetness) in [(rows.dry, ground.reference()[0], 0.0), (rows.wet, ground.reference()[1], 1.0)] {
                let grip = ty.grip.on(ground, r.friction, r.depth, wetness, ty.studded);
                assert!(near(grip, row), "{} {ground:?} {wetness}: {grip:?}, not {row:?}", ty.name);
            }
        }
    }

    #[test]
    fn a_deeper_layer_holds_less_and_damp_gravel_as_dry() {
        let table = catalogue::for_kind(6).grip;
        let side = |ground: Ground, depth: f64| table.on(ground, 0.8, depth, 0.0, true).side;
        for (ground, firm, loose, level) in [
            (Ground::Gravel, 0.009, 0.030, 0.96),
            (Ground::Dirt, 0.009, 0.020, 0.80),
            (Ground::Snow, 0.013, 0.030, 0.92),
        ] {
            assert!((side(ground, loose) / side(ground, firm) - level).abs() < 1e-12, "{ground:?}");
        }
        assert_eq!(side(Ground::Rough, 0.030), side(Ground::Rough, 0.009));
        // NGP's damp gravel has 0.925 of the dry one's friction (to the rows' four decimals).
        let snow_tyre = |friction: f64, wetness: f64| table.on(Ground::Gravel, friction, 0.015, wetness, true).side;
        assert!((snow_tyre(0.925 * 0.8925, 0.25) / snow_tyre(0.8925, 0.0) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn a_locked_wheel_heaps_up_a_deeper_gravel_more() {
        // Nothing without stones, the row's own at its depth, and whole on the pea stone as on NHTSA's 5 cm.
        for (depth, locked) in [(0.0, 1.0), (0.015, 1.09), (0.025, 1.3), (0.05, 1.3)] {
            assert!((gravel(depth, 0.8925, 0.0).locked - locked).abs() < 1e-3, "{depth}");
        }
    }

    #[test]
    fn studs_hold_ice_whatever_its_friction_and_rubber_does_not() {
        let more = |kind: u32| {
            let ty = catalogue::for_kind(kind);
            let on = |friction: f64| ty.grip.on(Ground::Ice, friction, 0.0, 0.0, ty.studded).brake;
            on(0.3) / on(0.1)
        };
        assert!((more(3) - 3.0).abs() < 1e-12 && more(6) < 1.3, "{} {}", more(3), more(6));
    }
}
