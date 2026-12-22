//! The clutch worker's relock (NGP's): a slipping clutch whose engine is ahead of the locked speed relocks to it
//! (the engine speed goes to the locked speed, the trigger raised), with or without clutch capacity `b`.

use rbr_physics::engine_driveline::drive_worker::{clutch_torque, GearHost};
use rbr_physics::engine_driveline::layout::{with_drive, with_gear, DamageOptions};
use rbr_physics::mem::Mem;

const THIS: u32 = 0x1000_0000;
const DEF: u32 = 0x2000_0000;
const STATE: u32 = 0x3000_0000;
const OBJ: u32 = 0x4000_0000;
const WORLD: u32 = 0x5000_0000;
const OPTIONS: u32 = 0x6000_0000;

const SLIP_GAIN_A: f32 = 0.131;
const D: f32 = 1.0 / 720.0;
const C: f32 = 8.821427;

struct Host;

impl GearHost for Host {
    fn car_signal_word(&mut self, _: u32) -> u32 {
        panic!("the slipping branch makes no calls")
    }
    fn emit_gear_change(&mut self, _: [u32; 4]) {
        panic!("the slipping branch makes no calls")
    }
}

/// What the worker leaves: the engine speed, the sign word and the trigger.
struct After {
    engine: f32,
    word: i32,
    trigger: u32,
}

/// One call in the slipping branch: the sign word -1 (the engine's torque `a` negative), the engine at `engine`, the
/// clutch-engaged speed `locked`, the clutch torque limit `b`.
fn call(engine: f32, locked: f32, a: f32, b: f32) -> After {
    let mut mem = Mem::new();
    for (at, len) in [
        (THIS, 0x400),
        (DEF, 0x2000),
        (STATE - 0x1000, 0x1000),
        (STATE, 0x2000),
        (OBJ, 0x400),
        (WORLD, 0x100),
        (OPTIONS, 0x16100),
    ] {
        mem.map(at, &vec![0; len]);
    }
    mem.map(0x0165_9b70, &WORLD.to_le_bytes());
    mem.set_u32(WORLD + 0x24, OPTIONS);
    mem.set_u32(THIS + 4, DEF);
    mem.set_u32(THIS + 8, STATE);
    mem.set_u32(THIS + 0x170, OBJ);
    mem.set_f32(DEF + 0x694, 1.8095238);
    mem.set_u32(STATE + 0x55c, 1);
    mem.set_u32(STATE + 0x368, (-1i32) as u32);
    mem.set_u32(STATE + 0x578, 0);
    mem.set_f32(STATE + 0x45c, engine);
    mem.set_f32(STATE + 0x384, locked / C);
    mem.set_f32(DEF + 0x664, SLIP_GAIN_A);
    mem.set_f32(DEF + 0x674, 0.017);
    // The damage block at OBJ, held as a step holds it.
    let mut held = DamageOptions::default();
    let words: Vec<u32> = (OBJ..OBJ + DamageOptions::DRIVE_SIZE).step_by(4).map(|at| mem.u32(at)).collect();
    held.attach_drive(OBJ, &words);
    let damage = std::cell::RefCell::new(held);
    with_drive(&mut mem, THIS, &damage, |d| with_gear(d, |w, g| clutch_torque(w, g, &mut Host, a, [b, C, D])));
    After { engine: mem.f32(STATE + 0x45c), word: mem.u32(STATE + 0x368) as i32, trigger: mem.u32(STATE + 0x578) }
}

#[test]
fn a_slipping_clutch_relocks_to_the_locked_speed() {
    // Engine at 88.78, wheels' side 87.92, net torque -6 N·m: the engine goes to the locked speed.
    let ngp = call(88.78, 87.92, -6.0, 0.0);
    assert!((ngp.engine - 87.92).abs() < 1e-3, "{}", ngp.engine);
    assert_eq!((ngp.word, ngp.trigger), (0, 1));
}

#[test]
fn a_clutch_with_capacity_relocks_as_before() {
    let locked = call(88.78, 88.75, -6.0, 600.0);
    assert!((locked.engine - 88.75).abs() < 1e-3, "{}", locked.engine);
    assert_eq!((locked.word, locked.trigger), (0, 1));
}
