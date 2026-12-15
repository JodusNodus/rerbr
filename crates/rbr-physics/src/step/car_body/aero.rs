//! NGP's atmosphere and downforce updates, and the drag factor.

use super::read_car;
use crate::car_body::atmosphere::atmosphere;
use crate::car_body::downforce::{downforce, DownforceIn, Path};
use crate::car_body::layout::slot as car_slot;
use crate::car_body::layout::DAMAGE_HANDLER;
use crate::car_body::store::CarStore;
use crate::mem::Mem;
use crate::step::rigid_body::{set_solid_word, solid_f32};
use crate::step::Host;
use crate::store::Raw;
use crate::wheel::layout::ARM;

/// `0x1004b5a0`'s work for `car`: the air at its height, stored in the held typed state (`Typed::air`), never
/// lowered to the image in a step. The height is the car solid's position as `host` holds it
/// ([`crate::step::rigid_body::solid_f32`]).
pub(crate) fn apply_atmosphere(host: &dyn Host, m: &mut Mem, car: u32) {
    let a = atmosphere(solid_f32(host, m, car + 0x148));
    host.typed().air.set_atmosphere(a);
}

/// `0x10047040`'s work for `p`; returns its eax. With an aero model set ([`crate::step::models::Models`], ours), the file's
/// downforce and the drag factor take its factors: for the car's sideslip, from the speed along its axis over its
/// speed (+0x15fc), and for the file's downforce over its `Cd * A`. The car's speeds are its typed state's, as `host`
/// holds it ([`crate::step::car_body::read_car`]); the sums (`+0x378`, the force accumulator's z, and `+0x310`, the solid's
/// scratch) its solid's ([`crate::step::rigid_body::solid_f32`]).
pub(crate) fn apply_downforce(host: &dyn Host, m: &mut Mem, p: u32) -> u32 {
    let car = {
        let typed = host.typed();
        crate::engine_driveline::layout::car::drive_car(&typed, p)
    };
    // The wheel pointers and arms as the step leaves them (the held slots and fields while held, else the
    // image's). The damage handler's pointer and its aero words are the car view's (the handler object is
    // typed state).
    let (def, wheels, wheel_arms, damage) = super::on_car_in(host, m, |s| {
        let dmg = s.u32(car + DAMAGE_HANDLER);
        let pointers = s.wheel_pointers(car);
        let arms = pointers.map(|wheel| s.f32(wheel + ARM));
        (s.def_address(car), pointers, arms, (dmg != 0).then(|| [s.u32(dmg + 0x3db4), s.u32(dmg + 0x3dbc)]))
    });
    let [front, rear] = {
        let typed = host.typed();
        [0x1fc, 0x20c].map(|off| typed.defs.blocks.float(def + off))
    };
    let mut i = DownforceIn {
        damage,
        front,
        rear,
        density: host.typed().air.atmosphere().density,
        speed: read_car(host, m, car, car_slot::forward_speed),
        wheel_arms,
        force_sum: solid_f32(host, m, car + 0x378),
        moment_sum: solid_f32(host, m, car + 0x310),
    };
    let model = host.models().and_then(|m| m.aero()).map(|model| {
        let cd_area = super::on_car_in(host, m, |s| s.drag_coefficient(car) * s.frontal_area(car));
        model.factors(i.speed, read_car(host, m, car, car_slot::speed), i.front + i.rear, cd_area)
    });
    if let Some((front, rear, _)) = model {
        i.front *= front;
        i.rear *= rear;
    }
    let mut o = downforce(&i);
    if let Some((.., drag)) = model {
        o.drag_factor *= drag;
    }
    host.typed()
        .car
        .own
        .write(car, car_slot::aero, [o.speed_ratio_sq, o.front_force, o.rear_force])
        .expect("the held car's downforce words");
    set_solid_word(host, m, car + 0x378, o.force_sum.to_bits());
    set_solid_word(host, m, car + 0x310, o.moment_sum.to_bits());
    host.typed().air.set_drag_factor(o.drag_factor);
    match o.path {
        Path::NoDownforce => 8,
        Path::NoSpeed(direction) => direction as u32,
        Path::Applied => wheels[1],
    }
}

/// The drag factor `CCar::DragAndSpinDamp` reads: NGP's `1017147c`, in the held typed state.
pub(crate) fn drag_factor(host: &dyn Host) -> f32 {
    host.typed().air.drag_factor()
}
