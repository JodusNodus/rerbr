//! `UpdateMrr`'s attaches on the typed state the boot holds (`Runner::hold_for_boot`). Each pointer an attach stores is
//! written to both its copies, the image's and the typed capture (`Typed::finish_boot` checks they agree), and the
//! words its home holds inside the damage handler move there from the handler.

use crate::engine_driveline::layout::DamageOptions;
use crate::mem::Mem;
use crate::step::Host;

/// `UpdateMrr`'s first store: the car's damage handler (`+0x9f4`).
pub(super) fn handler(host: &dyn Host, mem: &mut Mem, car: u32, damage: u32) {
    mem.set_u32(car + crate::car_body::layout::DAMAGE_HANDLER, damage);
    host.boot_typed_mut().car.own.set_damage_handler(damage);
}

/// `E39_Link3AB0(worker)` (0x503ab0) on the drive: the damage block (`+0x170`), which the damage options hold from
/// here on, then its enable (the block's `+0x78`) into them.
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
    super::on_car_in(host, mem, |m| crate::engine_driveline::layout::link_worker(m, drive, worker));
}

/// `CEngine::Set48` (0x50d310) on the engine: the option block (`+0x48`), which the damage options hold from here on.
pub(super) fn engine(host: &dyn Host, mem: &mut Mem, engine: u32, options: u32) {
    host.ran_direct();
    crate::engine_driveline::layout::set_options(mem, engine, options);
    let mut typed = host.boot_typed_mut();
    let typed = &mut *typed;
    assert_eq!(typed.car.engine.image.engine, engine, "the boot's engine");
    typed.car.engine.image.options = options;
    let handler = typed.damage_handler.as_ref().expect("the boot holds the damage handler");
    let words = handler.release_range(options..options + DamageOptions::SIZE);
    typed.damage_options.borrow_mut().attach_engine(options, &words, |seed| handler.release_range(seed..seed + 4)[0]);
}

/// `E51Wheel::UnkA860` (0x53a860) on `wheel` with `(record, fade, wear)`: the wheel's damage record (`+0x7f0`), the
/// strut's fade pair and the tyre's wear table, the last two held by the strut and the tyre from here on.
pub(super) fn wheel(host: &dyn Host, mem: &mut Mem, wheel: u32, record: u32, fade: u32, wear: u32) {
    host.ran_direct();
    crate::wheel::layout::tyre_tail_setup(mem, wheel, record, fade, wear);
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
