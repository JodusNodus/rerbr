//! `UpdateMrr`'s attaches on the typed state the boot holds (`Runner::hold_for_boot`). Each pointer an attach stores
//! goes to its typed capture only (the image keeps no copy), and the words its home holds inside the damage handler
//! move there from the handler.

use crate::engine_driveline::layout::DamageOptions;
use crate::mem::Mem;
use crate::step::Host;

/// `UpdateMrr`'s first store: the car's damage handler (`+0x9f4`).
pub(super) fn handler(host: &dyn Host, damage: u32) {
    host.boot_typed_mut().car.own.set_damage_handler(damage);
}

/// `CCarLightSystem::Attach(flags)` (0x4f1e00) on the car's light system at `lights`: the flag block pointer (`+0x14`)
/// into the car's light pointers, then the block's words.
pub(super) fn lights(host: &dyn Host, mem: &mut Mem, lights: u32, flags: u32) {
    {
        let mut typed = host.boot_typed_mut();
        let own = &mut typed.car.own;
        assert_eq!(lights, own.at + crate::car_body::layout::LightPointers::SYSTEM, "the boot car's light system");
        own.lights.flags = flags;
    }
    super::on_car_in(host, mem, |m| crate::car_body::layout::attach_lights(m, flags));
    host.ran_direct();
}

/// `E39_Link3AB0(worker)` (0x503ab0) on the drive: the damage block (`+0x170`), which the damage options hold from
/// here on, then its enable (the block's `+0x78`, [`WORKER_ENABLE`]) into them.
pub(super) fn drive(host: &dyn Host, mem: &mut Mem, drive: u32, worker: u32) {
    host.ran_direct();
    {
        let mut typed = host.boot_typed_mut();
        let typed = &mut *typed;
        assert_eq!(typed.car.drive.image.drive, drive, "the boot's drive");
        typed.car.drive.image.damage = worker;
        let handler = typed.damage_handler.as_ref().expect("the boot holds the damage handler");
        let words = handler.release_range(worker..worker + DamageOptions::DRIVE_SIZE);
        typed.damage_options.borrow_mut().attach_drive(worker, &words);
    }
    super::on_car_in(host, mem, |m| crate::store::Raw::set_u32(m, worker + WORKER_ENABLE, 1));
}

/// The drive's damage block's enable word.
const WORKER_ENABLE: u32 = 0x78;

/// `CEngine::Set48` (0x50d310) on the engine: the option block (`+0x48`), which the damage options hold from here on.
pub(super) fn engine(host: &dyn Host, engine: u32, options: u32) {
    host.ran_direct();
    let mut typed = host.boot_typed_mut();
    let typed = &mut *typed;
    assert_eq!(typed.car.engine.image.engine, engine, "the boot's engine");
    typed.car.engine.image.options = options;
    let handler = typed.damage_handler.as_ref().expect("the boot holds the damage handler");
    let words = handler.release_range(options..options + DamageOptions::SIZE);
    typed.damage_options.borrow_mut().attach_engine(options, &words, |seed| handler.release_range(seed..seed + 4)[0]);
}

/// `E51Wheel::UnkA860` (0x53a860) on `wheel` with `(record, fade, wear)`: the wheel's damage record (`+0x7f0`), the
/// strut's fade pair (`CState::SetUnk10`, 0x52da40, the strut's `+0x10`) and the tyre's wear table (`CScratch::Set414`,
/// 0x532490, the scratch's `+0x414`), the last two held by the strut and the tyre from here on.
pub(super) fn wheel(host: &dyn Host, wheel: u32, record: u32, fade: u32, wear: u32) {
    host.ran_direct();
    let mut typed = host.boot_typed_mut();
    let typed = &mut *typed;
    let k = typed.car.wheels.wheels.iter().position(|w| w.as_ref().is_some_and(|(at, _)| *at == wheel));
    let k = k.expect("a boot wheel of the car");
    typed.car.wheels.pointers[k].as_mut().expect("the wheel's pointers").damage = record;
    let handler = typed.damage_handler.as_ref().expect("the boot holds the damage handler");
    let float = |w: u32| f32::from_bits(w);
    let pair = handler.release_range(fade..fade + 8);
    let mut struts = typed.car.struts.borrow_mut();
    struts.images[k].as_mut().expect("the wheel's strut").fade = fade;
    struts.struts.0[k].as_mut().expect("the wheel's strut").fade =
        crate::spring_damper::FadeState { test_multiplier: float(pair[0]), amount: float(pair[1]) };
    let table = handler.release_range(wear..wear + 0x20);
    let mut tyres = typed.car.tyres.borrow_mut();
    tyres.images[k].as_mut().expect("the wheel's tyre").wear = wear;
    tyres.tyres.0[k].as_mut().expect("the wheel's tyre").scratch.wear = std::array::from_fn(|i| float(table[i]));
}
