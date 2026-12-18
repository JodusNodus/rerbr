//! The game's damage tables as data: the functor tables (each part's thresholds, by table index) and the zones' links.
//! They are the exe's constants (`E36DamageOps::InitTables` 0x4ef910 and the handler's table init 0x4ed370; in
//! `rbr-physics` `car_body::layout::damage_tables`), the same for every car: a car differs only by its factor
//! ([`crate::Tuning`]) and its zone maps ([`crate::zones`]). `tests/port.rs` checks them against the port's handler.

/// The part a functor entry acts on (named by the word it changes, `notes/physics.md` "Damage").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Radiator,
    GearboxWear,
    /// `RingStore`: the speech word.
    Speech,
    CoolingWear,
    Differential,
    WindscreenCrack,
    WindscreenChip,
    HingedBody,
    HingedLock,
    /// The two functors that return zero and change nothing.
    Nothing,
    TopMount,
    Starter,
    BrakeCircuit,
    OilPressure,
    WaterPump,
    Clutch,
    Driveshaft,
    /// The lamps by the light kind's number (1 to 6).
    Lamp1,
    Lamp2,
    Lamp3,
    Lamp4,
    Lamp5,
    Lamp6,
    OilCooler,
    Hydraulics,
    BodyState,
}

/// One functor of a table: its part, its threshold (`b`, before the car's factor), its rate (`c`) and its index (the
/// wheel, lamp or body it acts on).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entry {
    pub kind: Kind,
    pub threshold: f32,
    pub rate: f32,
    pub tag: u32,
}

const fn e(kind: Kind, threshold: u32, rate: u32, tag: u32) -> Entry {
    Entry { kind, threshold: f32::from_bits(threshold), rate: f32::from_bits(rate), tag }
}

/// The functor tables by index (the hit byte `first`, and the zones' functor links name them): the entries in the
/// order the exe appends them, at most four. A table not listed is empty.
pub const FUNCTOR_TABLES: &[(u8, &[Entry])] = &[
    (2, &[e(Kind::BodyState, 0x457a0000, 0x3f800000, 0)]),
    (3, &[e(Kind::BodyState, 0x457a0000, 0x3f800000, 0)]),
    (
        5,
        &[
            e(Kind::Lamp1, 0x42480000, 0x3f800000, 1),
            e(Kind::Lamp2, 0x42480000, 0x3f800000, 1),
            e(Kind::BodyState, 0x451c4000, 0x3f800000, 0),
        ],
    ),
    (6, &[e(Kind::Radiator, 0x44fa0000, 0x3951b717, 0), e(Kind::WaterPump, 0x453b8000, 0x3f800000, 0)]),
    (7, &[e(Kind::Radiator, 0x44bb8000, 0x3951b717, 0)]),
    (
        8,
        &[
            e(Kind::Radiator, 0x44bb8000, 0x3951b717, 0),
            e(Kind::GearboxWear, 0x44fa0000, 0x38d1b717, 0),
            e(Kind::Starter, 0x453b8000, 0x3f800000, 0),
        ],
    ),
    (
        9,
        &[
            e(Kind::Radiator, 0x44bb8000, 0x3951b717, 0),
            e(Kind::GearboxWear, 0x44fa0000, 0x38d1b717, 0),
            e(Kind::Speech, 0x453b8000, 0x3f800000, 0),
        ],
    ),
    (
        10,
        &[
            e(Kind::Radiator, 0x44fa0000, 0x3951b717, 0),
            e(Kind::Nothing, 0x453b8000, 0x3f800000, 0),
            e(Kind::OilPressure, 0x459c4000, 0x3f800000, 0),
        ],
    ),
    (
        11,
        &[
            e(Kind::Lamp1, 0x42480000, 0x3f800000, 0),
            e(Kind::Lamp2, 0x42480000, 0x3f800000, 0),
            e(Kind::BodyState, 0x451c4000, 0x3f800000, 0),
        ],
    ),
    (
        12,
        &[
            e(Kind::Lamp3, 0x42480000, 0x3f800000, 0),
            e(Kind::Lamp5, 0x42480000, 0x3f800000, 0),
            e(Kind::Lamp4, 0x42480000, 0x3f800000, 0),
            e(Kind::BodyState, 0x44fa0000, 0x3f800000, 1),
        ],
    ),
    (
        13,
        &[
            e(Kind::Lamp3, 0x42480000, 0x3f800000, 1),
            e(Kind::Lamp5, 0x42480000, 0x3f800000, 1),
            e(Kind::Lamp4, 0x42480000, 0x3f800000, 1),
            e(Kind::BodyState, 0x44480000, 0x3f800000, 2),
        ],
    ),
    (14, &[e(Kind::BodyState, 0x44480000, 0x3f800000, 2)]),
    (15, &[e(Kind::BodyState, 0x44fa0000, 0x3f800000, 1)]),
    (16, &[e(Kind::TopMount, 0x453b8000, 0x391d4952, 1)]),
    (17, &[e(Kind::HingedBody, 0x45fa0000, 0x3f800000, 1)]),
    (18, &[e(Kind::HingedLock, 0x45fa0000, 0x3f800000, 1)]),
    (19, &[e(Kind::TopMount, 0x453b8000, 0x391d4952, 3)]),
    (20, &[e(Kind::TopMount, 0x453b8000, 0x391d4952, 0)]),
    (21, &[e(Kind::HingedBody, 0x45fa0000, 0x3f800000, 0)]),
    (22, &[e(Kind::HingedLock, 0x45fa0000, 0x3f800000, 0)]),
    (23, &[e(Kind::TopMount, 0x453b8000, 0x391d4952, 2)]),
    (26, &[e(Kind::Driveshaft, 0x44fa0000, 0x3f800000, 0), e(Kind::BrakeCircuit, 0x453b8000, 0x3a03126f, 0)]),
    (27, &[e(Kind::Driveshaft, 0x44fa0000, 0x3f800000, 1), e(Kind::BrakeCircuit, 0x453b8000, 0x3a03126f, 1)]),
    (28, &[e(Kind::Driveshaft, 0x44fa0000, 0x3f800000, 2), e(Kind::BrakeCircuit, 0x453b8000, 0x3a03126f, 2)]),
    (29, &[e(Kind::Driveshaft, 0x44fa0000, 0x3f800000, 3), e(Kind::BrakeCircuit, 0x453b8000, 0x3a03126f, 3)]),
    (
        32,
        &[
            e(Kind::Differential, 0x44af0000, 0x3f800000, 0),
            e(Kind::GearboxWear, 0x447a0000, 0x3951b717, 0),
            e(Kind::Speech, 0x453b8000, 0x3f800000, 0),
            e(Kind::Clutch, 0x453b8000, 0x3f800000, 0),
        ],
    ),
    (33, &[e(Kind::Differential, 0x44af0000, 0x3f800000, 1), e(Kind::GearboxWear, 0x447a0000, 0x3951b717, 0)]),
    (34, &[e(Kind::Differential, 0x44af0000, 0x3f800000, 2)]),
    (36, &[e(Kind::WindscreenCrack, 0x42c80000, 0x3f800000, 0)]),
    (37, &[e(Kind::WindscreenCrack, 0x42c80000, 0x3f800000, 1)]),
    (38, &[e(Kind::WindscreenCrack, 0x42c80000, 0x3f800000, 2)]),
    (39, &[e(Kind::WindscreenCrack, 0x42c80000, 0x3f800000, 3)]),
    (41, &[e(Kind::BodyState, 0x44480000, 0x3f800000, 2)]),
    (42, &[e(Kind::HingedLock, 0x461c4000, 0x3f800000, 2)]),
    (43, &[e(Kind::HingedBody, 0x461c4000, 0x3f800000, 2)]),
    (44, &[e(Kind::WindscreenChip, 0x41200000, 0x3f800000, 0)]),
    (45, &[e(Kind::WindscreenChip, 0x41200000, 0x3f800000, 1)]),
    (46, &[e(Kind::WindscreenChip, 0x41200000, 0x3f800000, 2)]),
    (47, &[e(Kind::WindscreenChip, 0x41200000, 0x3f800000, 3)]),
    (48, &[e(Kind::WindscreenChip, 0x41200000, 0x3f800000, 4)]),
    (50, &[e(Kind::Clutch, 0x453b8000, 0x3f800000, 0)]),
    (51, &[e(Kind::GearboxWear, 0x44bb8000, 0x38d1b717, 0)]),
    (52, &[e(Kind::GearboxWear, 0x44bb8000, 0x38d1b717, 0)]),
    (53, &[e(Kind::GearboxWear, 0x44bb8000, 0x38d1b717, 0)]),
];

/// The entries of table `index` (empty for an index with none).
pub fn functor_table(index: u8) -> &'static [Entry] {
    FUNCTOR_TABLES.iter().find(|(i, _)| *i == index).map_or(&[], |(_, entries)| entries)
}

/// Which of a zone's two link lists a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// The zones the damage spreads to: (zone, factor).
    Spread,
    /// The functor tables the zone runs besides its hit table: (table, factor).
    Functor,
}

const fn f(bits: u32) -> f32 {
    f32::from_bits(bits)
}

/// The zones' links (the handler's table init 0x4ed370's fills, in its order), by zone and kind: (id, factor bits).
type LinkRow = (u8, Link, &'static [(u8, u32)]);

const LINKS: &[LinkRow] = &[
    (1, Link::Spread, &[(13, 0x3f333333), (11, 0x3f333333), (8, 0x3f333333), (10, 0x3f000000)]),
    (1, Link::Functor, &[(5, 0x3e99999a), (6, 0x3e99999a), (54, 0x3e99999a)]),
    (7, Link::Spread, &[(12, 0x3f333333), (9, 0x3f333333), (8, 0x3f333333), (10, 0x3f000000)]),
    (7, Link::Functor, &[(11, 0x3e99999a), (10, 0x3e99999a), (50, 0x3e99999a)]),
    (8, Link::Spread, &[(14, 0x3f333333), (10, 0x3f333333), (7, 0x3ecccccd), (1, 0x3ecccccd)]),
    (8, Link::Functor, &[(7, 0x3e99999a), (8, 0x3e99999a), (9, 0x3e99999a)]),
    (9, Link::Spread, &[(7, 0x3f333333), (10, 0x3f000000), (26, 0x3f000000), (8, 0x3ecccccd)]),
    (9, Link::Functor, &[(11, 0x3e99999a), (10, 0x3e99999a), (50, 0x3e99999a)]),
    (10, Link::Spread, &[(8, 0x3f333333), (9, 0x3e99999a), (11, 0x3e99999a)]),
    (10, Link::Functor, &[(52, 0x3e99999a), (54, 0x3e99999a), (32, 0x3e99999a), (33, 0x3e99999a)]),
    (11, Link::Spread, &[(1, 0x3f333333), (10, 0x3f000000), (27, 0x3f000000), (8, 0x3ecccccd)]),
    (11, Link::Functor, &[(5, 0x3e99999a), (6, 0x3e99999a), (54, 0x3e99999a)]),
    (21, Link::Functor, &[(34, 0x3f19999a)]),
    (22, Link::Functor, &[(34, 0x3ecccccd)]),
    (23, Link::Functor, &[(34, 0x3ecccccd)]),
    (24, Link::Functor, &[(30, 0x3ecccccd), (28, 0x3dcccccd), (19, 0x3ecccccd)]),
    (25, Link::Functor, &[(31, 0x3ecccccd), (29, 0x3dcccccd), (19, 0x3ecccccd)]),
    (26, Link::Functor, &[(20, 0x3e99999a), (26, 0x3dcccccd), (24, 0x3e99999a)]),
    (27, Link::Functor, &[(16, 0x3e99999a), (27, 0x3dcccccd), (25, 0x3e99999a)]),
];

/// The zones whose engine share is 1.0; every other zone's is 0.5 (the constructor's).
const FULL_ENGINE_SHARE: [u8; 11] = [1, 7, 8, 9, 10, 11, 12, 13, 14, 26, 27];

/// A zone's constants: the engine share (the part of an impact the engine gate sees), the damage the zone takes per
/// unit of impact (before the car's factor), and its two link lists.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zone {
    pub engine_share: f32,
    pub scale: f32,
    pub spread: &'static [(u8, u32)],
    pub functors: &'static [(u8, u32)],
}

/// The zone scale the constructor sets in every zone (0x4ef410: 0.0005).
pub const ZONE_SCALE: f32 = 0.000_5;

/// Zone `z` (below 64).
pub fn zone(z: u8) -> Zone {
    let list = |kind: Link| LINKS.iter().find(|(i, k, _)| *i == z && *k == kind).map_or(&[][..], |(_, _, l)| *l);
    Zone {
        engine_share: if FULL_ENGINE_SHARE.contains(&z) { 1.0 } else { 0.5 },
        scale: ZONE_SCALE,
        spread: list(Link::Spread),
        functors: list(Link::Functor),
    }
}

/// A link's factor.
pub fn factor(bits: u32) -> f32 {
    f(bits)
}
