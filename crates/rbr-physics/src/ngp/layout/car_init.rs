//! NGP 7.4.778's per-car init (`0x1003f5b0`, run by NGP's state listener `0x100f06b0` as the race starts) and the
//! tyre-definition copy it reads (`0x100f1690`, a car-load listener): the setup options' range checks on the car's
//! definitions, the built-in tyre types (read from the DLL), the per-car scaling by the car's factor
//! ([`ratio`]) and the per-car words in NGP's `.data`, which the ported step functions read. Addresses are NGP.dll's
//! file addresses; [`Data`] places them at the DLL's base in `mem`.
//!
//! Not ported: the CRC check of the car files (`0x100e88e0`, `0x10041810`; a mismatch sets the drive definition's
//! `+0x654` to 3), the per-slot force-feedback percentages (`ForceFeedbackSensitivity<Surface>_Car<slot>`), the
//! listener unlinks (`0x10042940`), the idle table's shared count (`0x101767ec`; nothing in the step reads it) and the
//! game object's two words.

use crate::car_body::atmosphere::atmosphere;
use crate::car_body::ffb_curve as ffb;
use crate::engine_driveline::diff::{diff_types, drive_type};
use crate::mem::Mem;
use crate::ngp::layout::address::{IdleTable, NgpAir, NgpEngine, NgpRing};
use rbr_formats::ngp::Tables;

const FILE_BASE: u32 = 0x1000_0000;

/// NGP.dll's `.data` at its base in `mem`.
#[derive(Clone, Copy, Debug)]
pub struct Data {
    pub base: u32,
}

impl Data {
    pub fn at(self, file: u32) -> u32 {
        file - FILE_BASE + self.base
    }
}

/// The words of NGP's `.data` the init writes (and reads back), by file address, as the values the boot's capture
/// reads ([`CarTuning::read`]); the image's `.data` is never written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written(std::collections::BTreeMap<u32, u32>);

impl Written {
    pub fn set_u32(&mut self, file: u32, word: u32) {
        self.0.insert(file, word);
    }

    pub fn set(&mut self, file: u32, value: f32) {
        self.set_u32(file, value.to_bits());
    }

    /// The word at `file`: the init's where it wrote it, else the image's (`data` places it).
    pub fn u32(&self, mem: &Mem, data: Data, file: u32) -> u32 {
        self.0.get(&file).copied().unwrap_or_else(|| mem.u32(data.at(file)))
    }

    pub fn f32(&self, mem: &Mem, data: Data, file: u32) -> f32 {
        f32::from_bits(self.u32(mem, data, file))
    }

    /// The words written, as a lookup by file address.
    pub fn get(&self, file: u32) -> Option<u32> {
        self.0.get(&file).copied()
    }
}

/// The car's objects the init reads: its address for the objects it reaches through pointers, and its decoded
/// setup and setup options (`CCompleteCarSetup`/`CCompleteCarSetupOptions`, `*0x7ecd00`/`*0x7ecd04`) for the
/// values it takes from them.
#[derive(Clone, Debug)]
pub struct Car {
    pub car: u32,
    pub setup: crate::load::CompleteSetup,
    pub options: crate::load::SetupOptions,
    /// A block of [`IDLE_TABLE_SIZE`] bytes for the idle table the engine init builds (on NGP's heap in the game).
    pub idle_table: u32,
    /// The ini's `ForceFeedbackSensitivity<Surface>` percentages for gravel, tarmac and snow ([`ffb::sensitivity`]).
    pub ffb_sensitivity: [i32; 3],
    /// NGP's copies of the tyre definitions as the car loaded them ([`copy_tyre_defs`]).
    pub tyre_copies: TyreCopies,
}

/// `0x101767e8`: the idle table the engine init builds, which the engine wrapper reads: its vtable, the knot count,
/// then the knots' speeds and values as two `std::vector<double>` (begin, end, capacity).
const IDLE_TABLE: u32 = 0x1017_67e8;
/// The idle table's vtable in NGP's `.rdata`; the engine wrapper checks its lookup slot (`+0x14`, `0x1004a700`).
const IDLE_TABLE_VTABLE: u32 = 0x1014_8930;
/// The idle table's lookup (`0x1004a700`, the vtable's `+0x14`).
const IDLE_TABLE_LOOKUP: u32 = 0x1004_a700;
/// The idle table's bytes: the object (0x24) and its two vectors of at most 16 knots.
pub const IDLE_TABLE_SIZE: u32 = 0x24 + 2 * 16 * 8;

/// `0x101767b0`: NGP's speed ring, a `std::deque<float>` (its proxy, map, map size, offset and size) of the engine's
/// last speeds, which the engine wrapper turns over every step.
const SPEED_RING: u32 = 0x1017_67b0;
const RING_LEN: u32 = 0x6b;
const RING_MAP: u32 = 0x20;
const RING_BLOCKS: u32 = RING_LEN.div_ceil(4);
/// The speed ring's bytes: its proxy, its map and the blocks its entries fill.
pub const SPEED_RING_SIZE: u32 = 8 + 4 * RING_MAP + 16 * RING_BLOCKS;

/// The starter's kept time (`0x10176718`, two words) and the engine modes word (`0x101767d4`).
const STARTER_HELD: u32 = 0x1017_6718;
const ENGINE_MODES: u32 = 0x1017_67d4;

/// NGP's static init of the speed ring (`0x10001980`, as the DLL loads), at `at` ([`SPEED_RING_SIZE`] bytes): 107
/// zeros, in the 27 blocks of four they fill, with the map at the 32 blocks those pushes grew it to. Returns NGP's
/// engine words as the load leaves them: this ring, the starter's held time and the modes 0 (no writer before the
/// per-car init; the boot maps the `.data` zeroed) and no idle table yet ([`init`] adds them).
pub fn speed_ring(mem: &mut Mem, data: Data, at: u32) -> NgpEngine {
    let (map, blocks) = (at + 8, at + 8 + 4 * RING_MAP);
    mem.map(at, &vec![0; SPEED_RING_SIZE as usize]);
    let ring = data.at(SPEED_RING);
    mem.set_u32(at, ring);
    for k in 0..RING_BLOCKS {
        mem.set_u32(map + 4 * k, blocks + 16 * k);
    }
    for (k, word) in [at, map, RING_MAP, 0, RING_LEN].into_iter().enumerate() {
        mem.set_u32(ring + 4 * k as u32, word);
    }
    let named = |range: std::ops::Range<u32>, name: &str| (range, name.to_string());
    let mut retired = vec![
        named(data.at(STARTER_HELD)..data.at(STARTER_HELD) + 8, "ngp starter held"),
        named(data.at(ENGINE_MODES)..data.at(ENGINE_MODES) + 4, "ngp engine modes"),
    ];
    retired.extend((0..RING_BLOCKS).map(|k| named(blocks + 16 * k..blocks + 16 * (k + 1), "ngp speed ring block")));
    retired.push(named(ring..ring + 0x14, "ngp speed ring"));
    retired.push(named(map..map + 4 * RING_MAP, "ngp speed ring map"));
    retired.push(named(data.at(IDLE_TABLE)..data.at(IDLE_TABLE) + 4, "ngp idle table pointer"));
    NgpEngine {
        starter_held: 0,
        modes: 0,
        ring: NgpRing {
            valid: true,
            map_size: RING_MAP,
            off: 0,
            size_word: RING_LEN,
            entries: vec![0.0; 4 * RING_MAP as usize],
            blocks: (0..RING_MAP).map(|k| k < RING_BLOCKS).collect(),
        },
        idle: IdleTable::default(),
        retired,
    }
}

const WHEELS: u32 = 0x470;
const DEF: u32 = 0x34;
const TYRE_DEF: u32 = 0x56c;
const TYRE_COPY_WORDS: usize = 0xc5;

/// NGP's copies of the wheels' tyre definitions as the car loaded them, as values.
#[derive(Clone, Debug, PartialEq)]
pub struct TyreCopies(pub [[u32; TYRE_COPY_WORDS]; 4]);

impl Default for TyreCopies {
    fn default() -> Self {
        TyreCopies([[0; TYRE_COPY_WORDS]; 4])
    }
}

impl TyreCopies {
    /// The float at byte `at` of wheel `k`'s copy.
    fn f32(&self, k: u32, at: u32) -> f32 {
        f32::from_bits(self.0[k as usize][(at / 4) as usize])
    }
}

/// `0x100f1690`: the wheels' tyre definitions (`+0x56c`, 0xc5 words) copied (NGP's `0x101768c8`).
pub fn copy_tyre_defs(mem: &Mem, car: u32) -> TyreCopies {
    TyreCopies(std::array::from_fn(|k| {
        let def = mem.u32(mem.u32(car + WHEELS + 4 * k as u32) + DEF);
        std::array::from_fn(|w| mem.u32(def + TYRE_DEF + 4 * w as u32))
    }))
}

/// `0x100065f0`: keeps `*at` in `[min, max]` (within 2^-23 of a bound counts as in), else resets it to the bound it
/// passed (`max` for a NaN); with both bounds 0 a nonzero value becomes 0. Whether the value was kept. (The game
/// logs a reset to `NGP_SetupErrors.log`.)
fn clamp(mem: &mut Mem, at: u32, min: f32, max: f32) -> bool {
    let v = mem.f32(at);
    match clamped(v, min, max) {
        Some(reset) => {
            mem.set_f32(at, reset);
            false
        }
        None => true,
    }
}

const EPSILON: f32 = 1.1920929e-7;

fn clamped(v: f32, min: f32, max: f32) -> Option<f32> {
    if min == 0.0 && max == 0.0 && v != 0.0 {
        Some(0.0)
    } else if v < min {
        ((min - v).abs() >= EPSILON).then_some(min)
    } else if v <= max || (v - max).abs() < EPSILON {
        None
    } else {
        Some(max)
    }
}

/// [`clamp`] against a decoded options range.
fn clamp_to(mem: &mut Mem, at: u32, bounds: crate::load::Range<f32>) -> bool {
    clamp(mem, at, bounds.min, bounds.max)
}

/// An options percentage (an unsigned) as a fraction.
fn percent(value: u32) -> f32 {
    value as f32 / 100.0
}

/// The car's surface word, in its definition.
const SURFACE: u32 = 0x44c0;

/// The car's surface word, by which the per-car init takes the force-feedback sensitivity percentage
/// ([`ffb::sensitivity`]).
pub fn surface(mem: &Mem, car: u32) -> u32 {
    mem.u32(mem.u32(car + DEF) + SURFACE)
}

/// [`surface`] on the held state: the definition pointer from the entity table, the word from the car's definition block.
pub fn surface_held(mem: &Mem, typed: &crate::store::typed::Typed, car: u32) -> u32 {
    typed.defs.car(typed.entities.word(mem, car + DEF)).surface
}

/// `0x100b7ea0`: the car's factor, 0.000714 over its definition's (`def`) `+0x16c` (`InverseMass`), 1 without one.
/// x87 at 53 bits, rounded to a float.
pub fn ratio(mem: &Mem, def: u32) -> f32 {
    if def == 0 {
        return 1.0;
    }
    let inverse_mass = mem.f32(def + 0x16c);
    if inverse_mass > 0.0 {
        (f64::from(0.000_714_f32) / f64::from(inverse_mass)) as f32
    } else {
        1.0
    }
}

/// The car's objects the init works on, from the boot's typed captures of their pointers (never the image's copies).
struct Objects {
    car_def: u32,
    drive: crate::engine_driveline::layout::DriveImage,
    engine: crate::engine_driveline::layout::EngineImage,
    wheels: [Wheel; 4],
}

/// A wheel's definitions: its own, its strut's and its tyre's.
#[derive(Clone, Copy)]
struct Wheel {
    def: u32,
    strut_def: u32,
    tyre_def: u32,
}

impl Objects {
    fn of(typed: &crate::store::typed::Typed, car: u32, mem: &Mem) -> Self {
        let boot = &typed.car;
        let (struts, tyres) = (boot.struts.borrow(), boot.tyres.borrow());
        let wheels = std::array::from_fn(|k| Wheel {
            def: boot.wheels.pointers[k].expect("a boot wheel's pointers").def,
            strut_def: struts.images[k].expect("a boot wheel's strut").definition,
            tyre_def: tyres.images[k].expect("a boot wheel's tyre").def,
        });
        Objects {
            car_def: typed.entities.word(mem, car + DEF),
            drive: boot.drive.image,
            engine: boot.engine.image,
            wheels,
        }
    }
}

/// `0x1003f5b0`: the per-car init, after `0x100f06b0` raises the car's `+0x148` by its body's `+0x138` less 0.215.
/// Writes `.data` and the car's definitions. Changing state is updated in the boot's typed state only (`typed`: the
/// car's, the entities' and the damage handler's), and `ngp` (NGP's engine words, as [`speed_ring`] made them); the
/// car's objects come from the typed captures of their pointers ([`Objects`]). The atmosphere and drag factor it
/// leaves are returned. Standalone tuning is supplied separately.
pub fn init(
    mem: &mut Mem,
    defs: &mut Mem,
    data: Data,
    words: &mut Written,
    c: Car,
    tables: &Tables,
    typed: &mut crate::store::typed::Typed,
    ngp: &mut NgpEngine,
) -> NgpAir {
    let objects = Objects::of(typed, c.car, mem);
    let boot = &mut typed.car;
    let car = c.car;
    let body = mem.u32(car + 0x4a0);
    // The car's height is its solid's word, held by the entities.
    let entities = &typed.entities;
    if body != 0 && mem.u32(body + DEF) != 0 {
        let height = mem.f32(mem.u32(body + DEF) + 0x138) - 0.215 + f32::from_bits(entities.word(mem, car + 0x148));
        entities.set_word(mem, car + 0x148, height.to_bits());
    }
    let height = f32::from_bits(entities.word(mem, car + 0x148));
    // The setup getters' (`0x10011cb0`, `0x10013cd0`) cached addresses of the game's setup pointers, and the signal
    // hub getter's (`0x1002cc00`) of the game's signals.
    words.set_u32(0x1017_4ba0, 0x7e_cd00);
    words.set_u32(0x1017_4bb0, 0x7e_cd04);
    words.set_u32(0x1017_60d4, 0x89_3600);
    let def = objects.car_def;
    let air = engine(
        mem,
        defs,
        data,
        words,
        &c,
        &objects,
        height,
        tables,
        boot.engine.typed.get_mut(),
        boot.drive.typed.get_mut(),
        ngp,
    );
    vcu(mem, defs, words, &c);
    drive(mem, defs, data, words, &c, &objects, boot.drive.typed.get_mut());
    clamp_to(defs, def + 0x22c, c.options.car.steering_lock);
    clamp_to(defs, def + 0x4460, c.options.car.front_roll_bar);
    clamp_to(defs, def + 0x4470, c.options.car.rear_roll_bar);

    words.set(0x1017_1300, tables.probe_defaults[0]);
    words.set(0x1017_1304, tables.probe_defaults[1]);
    words.set(0x1017_1308, tables.probe_defaults[2]);
    let mut lift = 0.0f32;
    for k in 0..4 {
        let tyres = boot.tyres.get_mut();
        let tyre = &mut tyres.tyres.0[k as usize].as_mut().expect("a boot tyre").state;
        let wheel = objects.wheels[k as usize];
        let wheel_def = wheel.def;
        let kind = defs.u32(wheel_def + TYRE_DEF + 0xc);
        let kind = if kind < 7 { kind as usize } else { 0 };
        for &(at, word) in &tables.tyres[kind].definition {
            defs.set_u32(wheel_def + at, word);
        }
        for &(at, word) in &tables.tyres[kind].wheel {
            let field = match at {
                0x700 => &mut tyre.vertical_stiffness,
                0x704 => &mut tyre.tread_elasticity,
                0x708 => &mut tyre.tread_coverage,
                _ => panic!("NGP tyre initializer writes unknown wheel field {at:#x}"),
            };
            *field = f32::from_bits(word);
        }
        let (hub, tread) = (c.tyre_copies.f32(k, 0x7c), c.tyre_copies.f32(k, 0x8c));
        if hub > 0.0 && tread > 0.0 {
            let width = tread + hub;
            defs.set_f32(def + 0x24c, width);
            words.set(0x1017_1300, width + 0.085);
            lift = width - 0.315;
        }
        wheel_init(defs, words, &c, &objects, wheel, k, tables, tyre);
    }
    if lift != 0.0 {
        words.set(0x1017_1304, lift + words.f32(mem, data, 0x1017_1304));
        words.set(0x1017_1308, lift + words.f32(mem, data, 0x1017_1308));
    }
    let r = ratio(defs, def);
    if let Some(runtime) = mem.ngp_runtime() {
        runtime.init_damage_gate(r);
    }
    if let Some(handler) = &typed.damage_handler {
        scale_damage(handler, r);
    }
    words.set(0x1017_130c, r * 500.0);
    words.set(0x1017_1310, r * 800.0);
    words.set(0x1017_1314, r * 4000.0);
    let s = defs.f32(def + 0x44a0);
    let sensitivity = ffb::sensitivity(s, defs.u32(def + SURFACE), c.ffb_sensitivity);
    if sensitivity.to_bits() != s.to_bits() {
        defs.set_f32(def + 0x44a0, sensitivity);
    }
    // The drag factor's one boot writer is the engine defaults; the `.data` is mapped zeroed.
    let drag_factor = tables.engine_defaults.iter().rev().find(|&&(at, _)| at == DRAG_FACTOR).map_or(0.0, |&(_, v)| v);
    NgpAir::new(data.base, air, drag_factor)
}

/// The drag factor `CCar::DragAndSpinDamp` reads, which the downforce update writes every drive step.
const DRAG_FACTOR: u32 = 0x1017_147c;

/// The idle table at `at` with `knots` (speed, value), stored at [`IDLE_TABLE`], and into `ngp` with its words'
/// ranges. Only the vtable's lookup slot is mapped.
fn idle_table(mem: &mut Mem, data: Data, at: u32, knots: &[(f64, f64)], ngp: &mut NgpEngine) {
    let n = knots.len() as u32;
    let (xs, ys) = (at + 0x24, at + 0x24 + 8 * n);
    mem.map(at, &vec![0; IDLE_TABLE_SIZE as usize]);
    let vtable = data.at(IDLE_TABLE_VTABLE);
    mem.map(vtable, &[0; 0x18]);
    mem.set_u32(vtable + 0x14, data.at(IDLE_TABLE_LOOKUP));
    for (k, word) in [vtable, n, xs, xs + 8 * n, xs + 8 * n, ys, ys + 8 * n, ys + 8 * n].into_iter().enumerate() {
        mem.set_u32(at + 4 * k as u32, word);
    }
    for (k, &(x, y)) in knots.iter().enumerate() {
        mem.map(xs + 8 * k as u32, &x.to_le_bytes());
        mem.map(ys + 8 * k as u32, &y.to_le_bytes());
    }
    mem.set_u32(data.at(IDLE_TABLE), at);
    ngp.idle = IdleTable {
        present: true,
        lookup: data.at(IDLE_TABLE_LOOKUP),
        xs: knots.iter().map(|&(x, _)| x).collect(),
        ys: knots.iter().map(|&(_, y)| y).collect(),
    };
    ngp.retired.push((at..at + 0x18, "ngp idle table".to_string()));
    if n != 0 {
        ngp.retired.push((xs..xs + 8 * n, "ngp idle xs".to_string()));
        ngp.retired.push((ys..ys + 8 * n, "ngp idle ys".to_string()));
    }
}

/// `0x100b7930`: the damage handler's (`+0x9f4`) 64 rows scaled by the car's factor (`+0x18`, `+0x38`, `+0x58`,
/// `+0x78` of each 0x88) and their 64 limits divided by it (`+0x2210`, each 0x58).
fn scale_damage(handler: &crate::car_body::layout::DamageHandlerOwn, r: f32) {
    let word = |at: u32| f32::from_bits(handler.word(at).expect("the damage handler holds its tables"));
    let set = |at: u32, value: f32| assert!(handler.set_word(at, value.to_bits()));
    let base = handler.base;
    for i in 0..64 {
        for at in [0x18, 0x38, 0x58, 0x78] {
            let at = base + at + 0x88 * i;
            set(at, r * word(at));
        }
        let at = base + 0x2210 + 0x58 * i;
        set(at, word(at) / r);
    }
}

/// The words `0x1004b5a0` stores, in [`crate::car_body::atmosphere::Atmosphere`]'s order.
const ATMOSPHERE: [u32; 6] = [0x1017_1adc, 0x1017_1ad8, 0x1017_1ae0, 0x1017_67c8, 0x1017_67cc, 0x1017_67d0];

/// rpm to rad/s (`0x10148a5c`).
const RPM: f32 = 0.104_719_76;

/// `0x1004ab40` on the engine (`car+0x690`: `+4` its definition, `+8` its state); the atmosphere it stores.
#[allow(clippy::too_many_arguments)]
fn engine(
    mem: &mut Mem,
    defs: &mut Mem,
    data: Data,
    words: &mut Written,
    c: &Car,
    objects: &Objects,
    height: f32,
    tables: &Tables,
    boot: &mut crate::engine_driveline::layout::EngineTyped,
    drive: &mut crate::engine_driveline::layout::DriveTyped,
    ngp: &mut NgpEngine,
) -> crate::car_body::atmosphere::Atmosphere {
    let car = c.car;
    let def = objects.engine.def;
    for &(at, value) in &tables.engine_defaults {
        words.set(at, value);
    }
    let kind = defs.u32(def + 0x26f8);
    ngp.modes = kind;
    words.set_u32(ENGINE_MODES, kind);
    let max_torque = c.options.engine.max_torque as f32;
    words.set(0x1017_1aa0, max_torque);
    words.set(0x1017_234c, percent(c.options.engine.brake_coefficient));
    defs.set_u32(def + 0x26f8, kind & 1);
    let atmosphere = atmosphere(height);
    let a = atmosphere;
    let air = [a.temperature, a.pressure, a.density, a.inv_pressure, a.pressure_115, a.pressure_0987];
    for (at, v) in ATMOSPHERE.into_iter().zip(air) {
        words.set(at, v);
    }
    if (kind & 2) == 0 {
        words.set(0x1017_1a98, 400.0);
        words.set(0x1017_1ae4, 200.0);
        words.set(0x1017_2338, 275.0);
    } else {
        let rpm = c.options.engine.idle_rpm as f32;
        let limit = rpm * RPM;
        words.set(0x1017_1a98, limit);
        words.set(0x1017_1ae4, rpm * 0.85 * RPM);
        words.set(0x1017_1a9c, limit * 0.5);
        words.set(0x1017_2338, rpm * 0.95 * RPM);
        // The torque curve's points (`Tq_xx_RPM_NGP`, rpm to rad/s), and the idle table of the first and those with a
        // positive value (`Tq_xx_NGP`; `0x10003a40` skips a speed within 1e-9 of the last).
        let mut knots: Vec<(f64, f64)> = Vec::new();
        for k in 0..16 {
            let at = def + 0x2250 + 0x20 * k;
            let x = defs.f32(at) * RPM;
            defs.set_f32(at, x);
            let (x, y) = (f64::from(x), f64::from(defs.f32(at + 0x10)));
            if (k == 0 || y > 0.0) && knots.last().is_none_or(|&(last, _)| (x - last).abs() >= 1e-9) {
                knots.push((x, y));
            }
        }
        idle_table(mem, data, c.idle_table, &knots, ngp);
        let fac = defs.f32(def + 0x26d8) * defs.f32(def + 0x2650) / 9.100_000_4e-7;
        let fixed = [0x21fc, 0x2200, 0x2204, 0x2214, 0x2218, 0x221c, 0x222c, 0x2230, 0x2234];
        for i in 0..256 {
            for j in 0..6 {
                let at = def + 0x1fc + 0x20 * i + 4 * j;
                defs.set_f32(at, defs.f32(at) * fac);
            }
            for at in fixed {
                defs.set_f32(def + at, fac * defs.f32(def + at));
            }
        }
        for (factor, count, list) in [(0x28, 0x9c, 0xa0), (0x38, 0xa4, 0xa8)] {
            let factor = defs.f32(def + factor);
            if factor <= 0.0 {
                continue;
            }
            for i in 0..defs.u32(def + count) {
                let row = defs.u32(def + list) + 0xc * i;
                for j in 0..defs.u32(row + 4) {
                    let at = defs.u32(row + 8) + 0xc * j + 4;
                    defs.set_f32(at, factor * defs.f32(at));
                }
            }
        }
        for (k, word) in [
            0.000_1_f32,
            0.005,
            0.015,
            0.05,
            0.1,
            0.2,
            0.35,
            0.55,
            0.7,
            0.8,
            0.875,
            0.925,
            0.95,
            0.97,
            0.985,
            0.995,
            1.0,
        ]
        .into_iter()
        .enumerate()
        {
            defs.set_f32(def + 0x2654 + 4 * k as u32, word);
        }
        let acc = max_torque * 1.3;
        words.set(0x1017_1acc, acc);
        words.set(0x1017_1aa4, max_torque * 3.0);
        words.set(0x1017_1ad0, acc * 10.0);
        let vcu_def = mem.u32(car + 0x850);
        let fac = defs.f32(vcu_def + 0x188) / 8000.0;
        words.set(0x1017_1aa8, fac * words.f32(mem, data, 0x1017_1aa8));
        words.set(0x1017_1aac, fac * words.f32(mem, data, 0x1017_1aac));
        words.set(0x1017_1ab0, words.f32(mem, data, 0x1017_1ab0) / fac);
        let rev = limit * 1.2;
        // The car embeds the drive state: `car+0xfec` is its engine speed (`state+0x45c`).
        drive.state.engine_speed = rev;
        mem.set_f32(car + 0xfe8, rev);
        let misfire = limit * 0.75;
        words.set(0x1017_1ab8, misfire);
        words.set(0x1017_1ab4, 25.0);
        words.set(0x1017_1ad4, misfire / RPM);
        words.set(0x1017_1abc, misfire * 0.5);
        boot.state.coolant[0] = defs.f32(def + 0x2764);
        boot.state.radiator[0] = defs.f32(def + 0x279c);
        boot.state.threshold_value = 353.15;
        if defs.f32(def + 0x287c) > 0.0 {
            defs.set_u32(def + 0x271c, defs.u32(def + 0x287c));
        }
        words.set(0x1017_1ac0, defs.f32(def + 0x26a8) * 26_433_122.0);
        if defs.f32(def + 0x78) > 0.0 {
            words.set(0x1017_1ac4, defs.f32(def + 0x78));
        }
        if defs.f32(def + 0x88) > 0.0 {
            words.set(0x1017_1ac8, defs.f32(def + 0x88));
        }
        let pressure = words.f32(mem, data, 0x1017_1ad8) * 1.088_845;
        for terms in [&mut boot.state.boost, &mut boot.state.band] {
            terms[2] = pressure;
            terms[0] = gas_density(terms);
        }
    }
    let slope = -1.0 / (words.f32(mem, data, 0x1017_2338) - words.f32(mem, data, 0x1017_1ae4));
    words.set(0x1017_67c4, slope);
    atmosphere
}

/// `0x100b7fc0` with 287 (the gas constant): `[0]` = `[3] * [2] / ([1] * 287)`, 0 without `[1]`.
fn gas_density(terms: &[f32; 4]) -> f32 {
    let t = terms[1];
    if t != 0.0 {
        terms[3] * terms[2] / (t * 287.0)
    } else {
        0.0
    }
}

/// `0x1005d050` on the VCU (`car+0x850`: its definition; `+0x58` the drive).
fn vcu(mem: &mut Mem, defs: &mut Mem, words: &mut Written, c: &Car) {
    let car = c.car;
    let def = mem.u32(car + 0x850);
    let drive_def = mem.u32(mem.u32(car + 0x8a8) + 4);
    let launch = defs.f32(def + 0x188) / 7800.0;
    defs.set_u32(def + 0x198, c.setup.vcu.center_diff_handbrake_release.to_bits());
    defs.set_u32(def + 0x1a8, c.setup.vcu.left_foot_brake_threshold.to_bits());
    words.set(0x1017_2db4, launch * 5000.0);
    let cooldown = defs.f32(drive_def + 0xa64);
    words.set(0x1017_2db0, if cooldown <= 0.0 { 0.05 } else { cooldown });
    let flags = defs.u32(drive_def + 0x640);
    let kind = drive_type(flags);
    let types = if flags as i32 > 3 { diff_types(flags) } else { [1; 3] };
    let (min, max) = (c.options.vcu.diff_map_lock.min, c.options.vcu.diff_map_lock.max);
    let rows = |mem: &mut Mem, at: &[u32], step: u32, min: f32, max: f32, i: u32| {
        for &a in at {
            clamp(mem, def + a + step * i, min, max);
        }
    };
    if kind == 1 {
        for i in 0..11 {
            rows(defs, &[0x1b8, 0x478, 0x268, 0x528], 0x10, min, max, i);
            rows(defs, &[0x328, 0x5e8], 0x20, min, max, i);
        }
    }
    if kind == 1 || kind == 3 {
        for i in 0..11 {
            rows(defs, &[0x738, 0x7e8], 0x10, min, max, i);
            rows(defs, &[0x8a8], 0x20, min, max, i);
        }
    }
    if kind == 1 {
        for i in 0..11 {
            rows(defs, &[0x9f8, 0xaa8], 0x10, min, max, i);
            rows(defs, &[0xb68], 0x20, min, max, i);
        }
    }
    // NGP's drivetrains: the bounds from the options' percentages, closed (0) past the first row for a diff that
    // keeps no lock (type not 1), and for an open diff (2) and the left-foot rows of every diff but type 1.
    let diff = |i: u32, kind: u32, bounds: crate::load::Range<u32>| {
        let (min, max) = (percent(bounds.min), percent(bounds.max));
        let (main, rest) = if kind == 1 {
            ((min, max), (min, max))
        } else if i != 0 || kind == 2 {
            ((0.0, 0.0), (0.0, 0.0))
        } else {
            ((min, max), (0.0, 0.0))
        };
        (main, rest)
    };
    if kind == 6 || kind == 7 {
        for i in 0..11 {
            let ((min, max), (lmin, lmax)) = diff(i, types[0], c.options.drive.diff_lock_pct[0]);
            rows(defs, &[0x1b8, 0x268], 0x10, min, max, i);
            rows(defs, &[0x478, 0x528], 0x10, lmin, lmax, i);
            rows(defs, &[0x328, 0x5e8], 0x20, lmin, lmax, i);
        }
    }
    if kind == 4 || kind == 6 || kind == 7 {
        for i in 0..11 {
            let ((min, max), (lmin, lmax)) = diff(i, types[1], c.options.drive.diff_lock_pct[1]);
            rows(defs, &[0x738, 0x7e8], 0x10, min, max, i);
            rows(defs, &[0x8a8], 0x20, lmin, lmax, i);
        }
    }
    if kind == 5 || kind == 6 || kind == 7 {
        for i in 0..11 {
            let ((min, max), (lmin, lmax)) = diff(i, types[2], c.options.drive.diff_lock_pct[2]);
            rows(defs, &[0x9f8, 0xaa8], 0x10, min, max, i);
            rows(defs, &[0xb68], 0x20, lmin, lmax, i);
        }
    }
    clamp_to(defs, def + 0x198, c.options.vcu.center_diff_handbrake_release);
    clamp_to(defs, def + 0x1a8, c.options.vcu.left_foot_brake_threshold);
}

/// `0x10045230` on the drive (`car+0x4b0`: `+4` its definition, `+8` its state).
fn drive(
    mem: &mut Mem,
    defs: &mut Mem,
    data: Data,
    words: &mut Written,
    c: &Car,
    objects: &Objects,
    boot: &mut crate::engine_driveline::layout::DriveTyped,
) {
    let car = c.car;
    let def = objects.drive.def;
    mem.set_u32(car + 0x4b0 + 0x1dc, data.at(0x1017_6628));
    let flags = defs.u32(def + 0x640) | c.options.drive.features;
    defs.set_u32(def + 0x640, flags);
    let mut split = 0.5;
    if drive_type(flags) == 7 {
        split = percent(c.options.drive.torque_split_pct);
        if split < 0.0 {
            split = 0.5;
        } else if split > 1.0 {
            split = 1.0;
        }
    }
    words.set(0x1017_1a90, split);
    clamp_to(defs, def + 0x58, c.options.drive.diff_torque[0]);
    clamp_to(defs, def + 0xb8, c.options.drive.diff_torque[1]);
    clamp_to(defs, def + 0x118, c.options.drive.diff_torque[2]);
    let front = c.setup.drive.front_brake_pressure;
    let front_range = c.options.drive.front_brake_pressure;
    let (front, front_kept) = match clamped(front, front_range.min, front_range.max) {
        Some(v) => (v, false),
        None => (front, true),
    };
    let rear = c.setup.drive.rear_brake_pressure;
    let rear_range = c.options.drive.rear_brake_pressure;
    let (rear, rear_kept) = match clamped(rear, rear_range.min, rear_range.max) {
        Some(v) => (v, false),
        None => (rear, true),
    };
    if !front_kept || !rear_kept {
        let sum = rear + front;
        let (f, r) = if sum <= 0.0 { (0.0, 0.0) } else { (front / sum, rear / sum) };
        defs.set_f32(def + 0x620, sum);
        defs.set_f32(def + 0x218, f);
        defs.set_f32(def + 0x308, f);
        defs.set_f32(def + 0x3f8, r);
        defs.set_f32(def + 0x4e8, r);
    }
    let handbrake = clamped(c.setup.drive.handbrake, 0.0, 1.0).unwrap_or(c.setup.drive.handbrake);
    words.set(0x1017_1a94, if handbrake <= 0.0 { 1.0 } else { handbrake });
    let x = (defs.f32(def + 0x674) + defs.f32(def + 0x664)) / 0.2;
    let (a, b) = if x > 0.0 { (0.0005 / x, 0.033_333_335 / x) } else { (0.0005, 0.033_333_335) };
    words.set(0x1017_1468, a);
    words.set(0x1017_146c, b);
    for (at, v, default) in [
        (0x1017_1470, c.options.drive.front_tyre_cooling, 6.0),
        (0x1017_1474, c.options.drive.rear_tyre_cooling, 6.0),
        (0x1017_1478, c.options.drive.tyre_heat_flow, 800.0),
    ] {
        words.set(at, if v != 0 { v as f32 } else { default });
    }
    let wear = defs.u32(def + 0x4f8).wrapping_add(defs.u32(def + 0x518).wrapping_mul(2)) / 3;
    for wheel in &mut boot.wheels {
        wheel.pos.value = wear as i32;
        wheel.lane.value = wear as i32;
    }
}

/// `0x1005e6b0` on wheel `k`: its definition's options checks and scaling, then its spring (`0x10059960`) and tyre
/// (`0x1005ab10`).
#[allow(clippy::too_many_arguments)]
fn wheel_init(
    defs: &mut Mem,
    words: &mut Written,
    c: &Car,
    objects: &Objects,
    wheel: Wheel,
    k: u32,
    tables: &Tables,
    state: &mut crate::tyre::layout::StateWords,
) {
    let def = wheel.def;
    let opt = &c.options.wheels[k as usize];
    if !clamp_to(defs, def + 0x41c, opt.platform_height) {
        defs.set_f32(def + 0x3fc, defs.f32(def + 0x40c) + defs.f32(def + 0x41c));
    }
    if !clamp_to(defs, def + 0x900, opt.wheel_axis_inclination) {
        let angle = f64::from(defs.f32(def + 0x900));
        defs.set_f32(def + 0x3d0, angle.cos() as f32);
        defs.set_f32(def + 0x3d8, angle.sin() as f32);
    }
    clamp_to(defs, def + 0x23c, opt.steering_rod);
    let r = ratio(defs, objects.car_def);
    let high = r * 60000.0;
    words.set(0x1017_2f5c, high);
    for at in [0x930, 0x940, 0x960, 0x970] {
        defs.set_f32(def + at, r * defs.f32(def + at));
    }
    let low = r * 28000.0;
    words.set(0x1017_2f58, low);
    words.set(0x1017_2f64, r * 800000.0);
    words.set(0x1017_2f60, 1.0 / (high - low));
    spring(defs, words, c, objects, wheel, k);
    tyre(defs, c, objects, wheel, k, tables, state);
}

/// `0x10059960` on wheel `k`'s spring (`wheel+0xec4`, its definition at `+4`).
fn spring(defs: &mut Mem, words: &mut Written, c: &Car, objects: &Objects, wheel: Wheel, k: u32) {
    let s = wheel.strut_def;
    let opt = &c.options.springs[k as usize];
    clamp_to(defs, s + 0x48, opt.spring_length);
    clamp_to(defs, s + 0x58, opt.spring_stiffness);
    clamp_to(defs, s + 0x78, opt.helper_spring_length);
    defs.set_f32(s + 0x68, defs.f32(s + 0x78) * 0.4);
    clamp_to(defs, s + 0x88, opt.helper_spring_stiffness);
    clamp_to(defs, s + 0xb8, opt.damp_bump);
    clamp_to(defs, s + 0xc8, opt.damp_rebound);
    clamp_to(defs, s + 0x108, opt.damp_bump_hi_speed);
    clamp_to(defs, s + 0xe8, opt.damp_speed_brake);
    let wheel_def = wheel.def;
    let drive_def = objects.drive.def;
    let axle = &c.setup.drive.axles[usize::from(k >= 2)];
    let (bump, rebound, stop, stop_bump, stop_rebound) =
        (axle.bump, axle.rebound, axle.stop, axle.stop_bump, axle.stop_rebound);
    defs.set_f32(s + 0xf8, 0.0);
    defs.set_f32(s + 0x118, 0.0);
    if defs.u32(drive_def + 0x640) & 0x10000 != 0 && bump > 0.0 && rebound > 0.0 {
        defs.set_f32(s + 0xf8, bump);
        defs.set_f32(s + 0x118, rebound);
        clamp_to(defs, s + 0xf8, opt.damp_speed_brake);
        clamp_to(defs, s + 0x118, opt.damp_bump_hi_speed);
    }
    let drive_options = &c.options.drive;
    let bounds_present = drive_options.bump_stop_stiffness.min > 0.0
        && drive_options.bump_stop_stiffness.max > 0.0
        && drive_options.bump_stop_stiffness_step > 0.0
        && drive_options.bump_stop_damping.min > 0.0
        && drive_options.bump_stop_damping.max > 0.0
        && drive_options.bump_stop_damping_step > 0.0;
    if bounds_present && stop > 0.0 && stop_bump > 0.0 && stop_rebound > 0.0 {
        let stop =
            clamped(stop, drive_options.bump_stop_stiffness.min, drive_options.bump_stop_stiffness.max).unwrap_or(stop);
        let stop_bump = clamped(stop_bump, drive_options.bump_stop_damping.min, drive_options.bump_stop_damping.max)
            .unwrap_or(stop_bump);
        let stop_rebound =
            clamped(stop_rebound, drive_options.bump_stop_damping.min, drive_options.bump_stop_damping.max)
                .unwrap_or(stop_rebound);
        defs.set_f32(s + 0x98, stop);
        defs.set_f32(s + 0xd8, stop_bump);
        if stop_bump > 0.0 {
            defs.set_f32(wheel_def + 0x1fc, stop_rebound / stop_bump);
        }
    }
    let r = ratio(defs, objects.car_def);
    words.set(0x1017_2ca8, r * 27000.0);
    words.set(0x1017_2cac, 5.555_555_6e-5 / r);
}

/// `0x1005ab10` on wheel `k`'s tyre (`wheel+0xf00`: `+0x10` its definition, `+0x14` the wheel's `+0x6b0`), with the
/// tyre's loaded copy (`TYRE_COPIES`).
#[allow(clippy::assign_op_pattern, clippy::too_many_arguments)] // Keep the SSE operand order.
fn tyre(
    defs: &mut Mem,
    c: &Car,
    objects: &Objects,
    wheel: Wheel,
    k: u32,
    tables: &Tables,
    state: &mut crate::tyre::layout::StateWords,
) {
    let t = wheel.tyre_def;
    let pressure_range = c.options.tyres[k as usize].pressure;
    if let Some(pressure) = clamped(state.air_pressure, pressure_range.min, pressure_range.max) {
        state.air_pressure = pressure;
    }
    let r = ratio(defs, objects.car_def);
    let copy = |at: u32| c.tyre_copies.f32(k, at);
    let scale = |mem: &mut Mem, at: u32, by: f32| mem.set_f32(at, by * mem.f32(at));
    let (hub, tread) = (copy(0x7c), copy(0x8c));
    if hub > 0.0 && tread > 0.0 {
        state.effective_radius = tread + hub;
        defs.set_f32(t + 0x7c, hub);
        defs.set_f32(t + 0x8c, tread);
    }
    for at in (0x1e4..=0x240).step_by(4) {
        scale(defs, t + at, r);
    }
    for at in [t + 0x4c, t + 0x5c] {
        scale(defs, at, r);
    }
    state.vertical_stiffness = r * state.vertical_stiffness;
    state.tread_elasticity = r * state.tread_elasticity;
    // `+0xfc` scales the air pressure axis (`+0x134`, 4 entries); named by use.
    let pressure_axis_scale = defs.f32(t + 0xfc);
    if pressure_axis_scale > 0.0 {
        for at in [0x134, 0x138, 0x13c, 0x140] {
            scale(defs, t + at, pressure_axis_scale);
        }
    }
    // `ReferenceFriction` (`+0x3c`): its square scales `CrnStf_L` and `TrctStf_L` (`+0x204`, `+0x224`).
    let reference_friction = defs.f32(t + 0x3c);
    if reference_friction <= 0.0 {
        defs.set_f32(t + 0x3c, 1.0);
    } else {
        for at in (0x204..=0x240).step_by(4) {
            scale(defs, t + at, reference_friction * reference_friction);
        }
    }
    for (from, to) in [(0x2c, 0x2c), (0x4c, 0x4c), (0x5c, 0x5c)] {
        if copy(from) > 0.0 {
            defs.set_f32(t + to, copy(from));
        }
    }
    let radius = copy(0xdc);
    if radius > 0.0 {
        let old = state.vertical_stiffness;
        let f = if old != 0.0 { radius / old } else { 0.0 };
        state.vertical_stiffness = radius;
        if f != 0.0 {
            state.tread_elasticity = f * state.tread_elasticity;
        }
    }
    if copy(0x6c) != 0.0 {
        defs.set_f32(t + 0x6c, copy(0x6c));
    }
    if (copy(0x9c) - 0.005).abs() > EPSILON {
        defs.set_f32(t + 0x9c, copy(0x9c));
    }
    for (from, to) in [(0xac, 0xac), (0xbc, 0xbc), (0xcc, 0xcc)] {
        if copy(from) > 0.0 {
            defs.set_f32(t + to, copy(from));
            if from == 0xbc {
                state.tread_coverage = copy(from);
            }
        }
    }
    if copy(0xec) > 0.02 {
        defs.set_f32(t + 0xec, copy(0xec));
    }

    let pi = std::f32::consts::PI;
    let f = |at| defs.f32(t + at);
    let inner = f(0x7c);
    let outer = inner + f(0x8c);
    let wall = f(0x9c) + f(0x9c);
    let width = f(0xac) * pi;
    let core = inner - wall;
    let tread = outer - f(0xec);
    let mean = (f(0xac) + f(0xcc)) * 0.5;
    let core = core * core;
    let area = (core - tread * tread) * pi;
    // NGP's SSE order (0x1005b06a): `width * f(0xbc)` is formed first, then the ring area times it, then 950. The
    // left-to-right product differs by 1 ulp on car slot 4 (ngp-gravel-206-23, wheel2+0x760 at step 800).
    let mass = (outer * outer - inner * inner) * (width * f(0xbc)) * 950.0;
    defs.set_f32(t + 0x11c, mass * 0.95);
    defs.set_f32(t + 0x110, mass * 0.05 * 0.125);
    let heat = (0.066_149_995 / (mean * outer)) * r;
    let carcass = ((inner * inner - core) * width + wall * area) * 1645.0;
    defs.set_f32(t + 0x128, carcass);
    for at in [0x154, 0x158, 0x15c, 0x160, 0x168, 0x164] {
        scale(defs, t + at, heat);
    }
    let kind = defs.u32(t + 0xc);
    let temps = tables.temperatures[usize::from(kind > 2)];
    let (offset, ambient) =
        (tables.temperature_offsets[kind.min(6) as usize], tables.tyre_ambient[kind.min(6) as usize]);
    for (i, at) in [0x184, 0x188, 0x18c, 0x190, 0x194, 0x198, 0x19c, 0x1a0].into_iter().enumerate() {
        defs.set_f32(t + at, temps[i] + offset);
    }
    state.inner_air_temperature = ambient;
    state.inner_air_volume = area * mean;
    state.inner_air_mass =
        gas_density(&[state.inner_air_mass, state.inner_air_temperature, state.air_pressure, state.inner_air_volume]);
    state.tread_temperature = ambient;
    state.carcass_temperature = ambient;
    state.surface_temperature.fill(ambient);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_keeps_values_within_an_epsilon_of_a_bound() {
        assert_eq!(clamped(0.5, 0.0, 1.0), None);
        assert_eq!(clamped(1.0 + 5e-8, 0.0, 1.0), None);
        assert_eq!(clamped(2.0, 0.0, 1.0), Some(1.0));
        assert_eq!(clamped(-1.0, 0.0, 1.0), Some(0.0));
        assert_eq!(clamped(3.0, 0.0, 0.0), Some(0.0));
        assert_eq!(clamped(f32::NAN, 0.0, 1.0), Some(1.0));
    }

    #[test]
    fn constants_are_the_originals() {
        for (value, bits) in [
            (0.000_714_f32, 0x3a3b_2bbb),
            (9.100_000_4e-7, 0x3574_46ba),
            (0.066_149_995, 0x3d87_79a6),
            (353.15, 0x43b0_9333),
            (0.000_1, 0x38d1_b717),
            (0.005, 0x3ba3_d70a),
            (0.015, 0x3c75_c28f),
            (0.05, 0x3d4c_cccd),
            (0.1, 0x3dcc_cccd),
            (0.2, 0x3e4c_cccd),
            (0.35, 0x3eb3_3333),
            (0.55, 0x3f0c_cccd),
            (0.7, 0x3f33_3333),
            (0.8, 0x3f4c_cccd),
            (0.875, 0x3f60_0000),
            (0.925, 0x3f6c_cccd),
            (0.95, 0x3f73_3333),
            (0.97, 0x3f78_51ec),
            (0.985, 0x3f7c_28f6),
            (0.995, 0x3f7e_b852),
            (1.0, 0x3f80_0000),
        ] {
            assert_eq!(value.to_bits(), bits, "{value}");
        }
    }
}
