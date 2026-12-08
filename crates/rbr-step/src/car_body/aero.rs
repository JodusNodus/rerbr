//! NGP's atmosphere and downforce updates, and the drag factor.

use super::read_car;
use crate::ngp::data_f32;
use crate::ngp::{at, FILE_BASE};
use crate::rigid_body::{set_solid_word, solid_f32};
use crate::{Ctx, Decline, Host, Regs, Return};
use rbr_physics::car_body::atmosphere::atmosphere;
use rbr_physics::car_body::downforce::{downforce, DownforceIn, Path};
use rbr_physics::car_body::layout::slot as car_slot;
use rbr_physics::car_body::store::CarStore;
use rbr_physics::mem::Mem;

/// The words `0x1004b5a0` stores, in [`rbr_physics::car_body::atmosphere::Atmosphere`]'s order.
const ATMOSPHERE_OUT: [u32; 6] = [0x1017_1adc, 0x1017_1ad8, 0x1017_1ae0, 0x1017_67c8, 0x1017_67cc, 0x1017_67d0];

/// `0x1004b5a0` (cdecl, the car): the atmosphere at the car's height (`+0x148`), into NGP's `.data`. Leaves the car
/// in eax (its first load).
pub(crate) fn atmosphere_update(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let car = r.stack[0];
    apply_atmosphere(ctx.host, &mut ctx.mem, car);
    Ok(Return::void(car, 0))
}

/// `0x1004b5a0`'s work for `car`. The height is the car solid's position as `host` holds it
/// ([`crate::rigid_body::solid_f32`]).
pub(crate) fn apply_atmosphere(host: &dyn Host, m: &mut Mem, car: u32) {
    let constants = rbr_physics::car_body::layout::constants(m, at(FILE_BASE).expect("NGP atmosphere"));
    let a = atmosphere(solid_f32(host, m, car + 0x148), &constants);
    let values = [a.temperature, a.pressure, a.density, a.inv_pressure, a.pressure_115, a.pressure_0987];
    for (addr, v) in ATMOSPHERE_OUT.into_iter().zip(values) {
        m.set_f32(at(addr).expect("hooked only with NGP"), v);
    }
}

/// `0x10047040` (cdecl, `p`; the car is `*(*(p+8)+0x580)`): the downforce into the car's sums, and the drag factor.
/// `eax` is what the original's path leaves: 8 (no downforce), the speed's direction (0, 1 or -1, no speed) or the
/// wheel at `car+0x474` (applied).
pub(crate) fn downforce_update(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(apply_downforce(ctx.host, &mut ctx.mem, r.stack[0]), 0))
}

/// `0x10047040`'s work for `p`; returns its eax. With an aero model set ([`crate::models::Models`], ours), the file's
/// downforce and the drag factor take its factors: for the car's sideslip, from the speed along its axis over its
/// speed (+0x15fc), and for the file's downforce over its `Cd * A`. The car's speeds are its typed state's, as `host`
/// holds it ([`crate::car_body::read_car`]); the sums (`+0x378`, the force accumulator's z, and `+0x310`, the solid's
/// scratch) its solid's ([`crate::rigid_body::solid_f32`]).
pub(crate) fn apply_downforce(host: &dyn Host, m: &mut Mem, p: u32) -> u32 {
    let car = m.u32(m.u32(p + 8) + 0x580);
    let def = m.u32(car + 0x34);
    let dmg = m.u32(car + 0x9f4);
    let mut i = DownforceIn {
        damage: (dmg != 0).then(|| [m.u32(dmg + 0x3db4), m.u32(dmg + 0x3dbc)]),
        front: m.f32(def + 0x1fc),
        rear: m.f32(def + 0x20c),
        density: m.f32(at(0x1017_1ae0).expect("hooked only with NGP")),
        speed: read_car(host, m, car, car_slot::forward_speed),
        wheel_arms: [0x470, 0x474, 0x478, 0x47c].map(|o| m.f32(m.u32(car + o) + 0x8b4)),
        force_sum: solid_f32(host, m, car + 0x378),
        moment_sum: solid_f32(host, m, car + 0x310),
    };
    let model = host.models().and_then(|m| m.aero()).map(|model| {
        let cd_area = m.drag_coefficient(car) * m.frontal_area(car);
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
    m.set_f32(at(0x1017_147c).expect("hooked only with NGP"), o.drag_factor);
    match o.path {
        Path::NoDownforce => 8,
        Path::NoSpeed(direction) => direction as u32,
        Path::Applied => m.u32(car + 0x474),
    }
}

/// The drag factor `CCar::DragAndSpinDamp` reads: NGP's `1017147c`.
pub(crate) fn drag_factor(ctx: &Ctx) -> f32 {
    data_f32(ctx, 0x1017_147c)
}
