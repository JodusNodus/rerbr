//! The port as the oracle: the damage handler as the game builds it, run on a `Mem` (no host), for the tests that
//! compare the crate's rules and state with `rbr-physics`'s.
#![allow(dead_code)]

use rbr_gameplay::car_damage::CarriedDamage;
use rbr_physics::car_body::damage;
use rbr_physics::car_body::layout::{
    construct_damage_ops, damage_level_fractions, init_damage_ops_tables, DamageOpsCalls, ResetPorts, DAMAGE_OPS_SIZE,
};
use rbr_physics::car_body::store::CarStore;
use rbr_physics::mem::Mem;

pub const BASE: u32 = 0x1000_0000;
const SIGNALS: u32 = 0x0089_3600;

/// `Slot4`'s helper calls (the step's `DamageOps`): the table append, the vector clear and copy; the emits are nothing.
pub struct Calls;

impl DamageOpsCalls for Calls {
    fn call<S: CarStore>(&mut self, mem: &mut S, callee: u32, this: u32, args: &[u32]) {
        match callee {
            0x4ef350 | 0x4ef1d0 => {}
            0x4ef720 => {
                damage::add_functor(mem, this, args[0] as i32, args[1], args[2], args[3]);
            }
            0x4ef910 => init_damage_ops_tables(&mut Calls, mem, this),
            0x465d80 => (0..4).for_each(|k| mem.set_f32(this + 4 * k, 0.0)),
            0x43c5b0 => (0..4).for_each(|k| {
                let word = mem.u32(args[0] + 4 * k);
                mem.set_u32(this + 4 * k, word)
            }),
            _ => unreachable!("{callee:#x}"),
        }
    }
}

/// The physics definition's step flags the damage bit lives in (the world manager's `0x80000`), as the game's globals
/// chain reads it.
pub fn with_world(mem: &mut Mem) {
    use rbr_physics::car_body::layout::WORLD;
    mem.map(WORLD & !0xfff, &[0; 0x2000]);
    mem.set_u32(WORLD, 0x3000_0000);
    mem.map((0x3000_0000 + 0x24 + 0x160cc) & !0xfff, &[0; 0x2000]);
    mem.set_u32(0x3000_0000 + 0x24 + 0x160cc, 0x80000);
}

/// A handler as a car's boot leaves it: constructed, reset three times, the level set and `Slot4` run, the seed `seed`.
pub fn built(level: u32, seed: u32) -> Mem {
    let mut mem = Mem::new();
    mem.map(BASE, &vec![0; DAMAGE_OPS_SIZE as usize]);
    mem.map(SIGNALS & !0xfff, &[0; 0x2000]);
    mem.map(0x2000_0000, &[0; 0x100]);
    with_world(&mut mem);
    construct_damage_ops(&mut mem, BASE);
    for _ in 0..3 {
        damage::reset_damage(&mut ResetPorts, &mut mem, BASE);
    }
    damage::set_level(&mut mem, BASE, level);
    mem.set_u32(BASE + 0x3de8, seed);
    damage_level_fractions(&mut Calls, &mut mem, BASE, 0x2000_0080);
    mem
}

/// The carried words of the handler in `mem`.
pub fn carried(mem: &Mem) -> CarriedDamage {
    CarriedDamage::read(|at| mem.u32(BASE + at))
}
