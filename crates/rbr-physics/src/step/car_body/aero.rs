//! NGP's atmosphere and downforce updates, and the drag factor.

use super::read_car;
use crate::car_body::atmosphere::atmosphere;
use crate::car_body::downforce::{downforce, DownforceIn, Path};
use crate::car_body::layout::slot as car_slot;
use crate::car_body::store::CarStore;
use crate::mem::Mem;
use crate::ngp::layout::address as ngp;
use crate::step::rigid_body::{set_solid_word, solid_f32};
use crate::step::Host;
use crate::wheel::layout::ARM;

/// The words `0x1004b5a0` stores, in [`crate::car_body::atmosphere::Atmosphere`]'s order.
const ATMOSPHERE_OUT: [u32; 6] = [0x1017_1adc, 0x1017_1ad8, 0x1017_1ae0, 0x1017_67c8, 0x1017_67cc, 0x1017_67d0];

/// `0x1004b5a0`'s work for `car`. The height is the car solid's position as `host` holds it
/// ([`crate::step::rigid_body::solid_f32`]).
pub(crate) fn apply_atmosphere(host: &dyn Host, m: &mut Mem, car: u32) {
    let a = atmosphere(solid_f32(host, m, car + 0x148));
    let values = [a.temperature, a.pressure, a.density, a.inv_pressure, a.pressure_115, a.pressure_0987];
    for (addr, v) in ATMOSPHERE_OUT.into_iter().zip(values) {
        m.set_f32(ngp::at(addr).expect("hooked only with NGP"), v);
    }
}

/// `0x10047040`'s work for `p`; returns its eax. With an aero model set ([`crate::step::models::Models`], ours), the file's
/// downforce and the drag factor take its factors: for the car's sideslip, from the speed along its axis over its
/// speed (+0x15fc), and for the file's downforce over its `Cd * A`. The car's speeds are its typed state's, as `host`
/// holds it ([`crate::step::car_body::read_car`]); the sums (`+0x378`, the force accumulator's z, and `+0x310`, the solid's
/// scratch) its solid's ([`crate::step::rigid_body::solid_f32`]).
pub(crate) fn apply_downforce(host: &dyn Host, m: &mut Mem, p: u32) -> u32 {
    let car = {
        let typed = host.typed();
        crate::engine_driveline::layout::car::drive_car(&typed, m, p)
    };
    let dmg = m.u32(car + 0x9f4);
    // The wheel pointers as the step leaves them (the held slots while held, else the image's); the arms stay the
    // image's (the wheel's layout names the offset).
    let (def, wheels) = super::on_car_in(host, m, |s| (s.def_address(car), s.wheel_pointers(car)));
    let [front, rear] = {
        let typed = host.typed();
        [0x1fc, 0x20c].map(|off| typed.defs.blocks.float(def + off))
    };
    let mut i = DownforceIn {
        damage: (dmg != 0).then(|| [m.u32(dmg + 0x3db4), m.u32(dmg + 0x3dbc)]),
        front,
        rear,
        density: ngp::data_f32(m, 0x1017_1ae0),
        speed: read_car(host, m, car, car_slot::forward_speed),
        wheel_arms: wheels.map(|wheel| m.f32(wheel + ARM)),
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
    m.set_f32(car + 0x4a4, o.speed_ratio_sq);
    m.set_f32(car + 0x4a8, o.front_force);
    m.set_f32(car + 0x4ac, o.rear_force);
    set_solid_word(host, m, car + 0x378, o.force_sum.to_bits());
    set_solid_word(host, m, car + 0x310, o.moment_sum.to_bits());
    m.set_f32(ngp::at(0x1017_147c).expect("hooked only with NGP"), o.drag_factor);
    match o.path {
        Path::NoDownforce => 8,
        Path::NoSpeed(direction) => direction as u32,
        Path::Applied => wheels[1],
    }
}

/// The drag factor `CCar::DragAndSpinDamp` reads: NGP's `1017147c`.
pub(crate) fn drag_factor(mem: &Mem) -> f32 {
    ngp::data_f32(mem, 0x1017_147c)
}
