//! NGP's drive wrapper, its axle worker and wheel leaves, the curve term, the drive line sample and the
//! drive and engine tuning words.

use super::{on_drive, on_drive_in};
use crate::car_body::apply_downforce;
use crate::car_body::read_car;
use crate::ngp::at;
use crate::ngp::{data_f32, f, SETTINGS, SPLIT};
use crate::stage::on_stage;
use crate::{Ctx, Decline, Host, Regs, Return};
use rbr_physics::car_body::atmosphere::Atmosphere;
use rbr_physics::car_body::layout::slot as car_slot;
use rbr_physics::engine_driveline::brake::{brake_step, Brake, BrakeIn};
use rbr_physics::engine_driveline::drive_wheels as drive;
use rbr_physics::engine_driveline::layout::line_search;
use rbr_physics::engine_driveline::layout::{
    curve_input_at, wheel_at, with_worker, BrakeBlock, CurveInput, DriveObjects, EngineTuning,
};
use rbr_physics::engine_driveline::store::DriveStore;
use rbr_physics::engine_driveline::{axle, diff};
use rbr_physics::mem::Mem;
use rbr_physics::store::Raw;

/// `0x10048d50` (thiscall on the drive, `dt`, `ret 4`): NGP's wrapper of `M9BC0` (`rbr_physics::engine_driveline::diff`). The
/// downforce and the gain's loss, the diffs' lock torques for NGP's drivetrain types, then the wheel worker: NGP's axle
/// worker `0x100487f0` for types 4 and 5 (ported), else `M9BC0` in the original through NGP's trampoline `0x10045df0`.
pub(crate) fn drive_wrapper(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let drive = r.ecx;
    let m = &ctx.mem;
    let objects = DriveObjects::at(m, drive);
    let (def, state, obj) = (objects.def, objects.state, objects.damage);
    let word = m.u32(def + 0x640);
    let kind = diff::drive_type(word);
    let settings = m.u32(m.u32(at(SETTINGS).expect("hooked only with NGP")));
    if settings == 0 {
        return Err(Decline::Unsupported("NGP's settings object is not made yet"));
    }
    if (4..8).contains(&kind) && (0..4).any(|k| m.u32(def + 0x158 + 0xf0 * k) > 3) {
        return Err(Decline::Unsupported("a wheel's pack index is past the axles"));
    }
    if matches!(kind, 4 | 5) && !axle_fits(m, def, kind - 3) {
        return Err(Decline::Unsupported("the axle's blocks or packs are out of range"));
    }
    apply_downforce(ctx.host, &mut ctx.mem, drive);
    let file = ctx.mem.u32(settings + 0xe88);
    let loss = ctx.host.models().map(|m| m.loss(kind, file)).unwrap_or(file);
    let tuning = (4..8).contains(&kind).then(|| {
        let m = &ctx.mem;
        let car = m.u32(state + 0x580);
        let locks = m.u32(car + 0x850);
        diff::DiffTuning {
            locks: [[0x1b8, 0x268], [0x738, 0x7e8], [0x9f8, 0xaa8]].map(|p| p.map(|o| m.f32(locks + o))),
            handbrake: crate::vcu::unit_of(ctx.host, car).scratch.pedals.handbrake,
            handbrake_release: m.f32(locks + 0x198),
            max_torque: [0, 1, 2].map(|g| m.f32(def + 0x58 + 0x60 * g)),
            enabled: [4, 0xc, 0x14].map(|o| m.u32(obj + o)),
            split: data_f32(ctx, 0x1017_1a90),
            viscous_gain: data_f32(ctx, 0x1017_1aa0),
        }
    });
    // The gain after the loss (the state's `+0x37c`), then the diffs' lock torques (the lock channels' scales) from
    // the worker as the gain leaves it.
    on_drive(ctx, drive, |d| {
        with_worker(d, |w| {
            w.state.drive_gain = diff::after_loss(w.state.drive_gain, loss);
            if let Some(tuning) = &tuning {
                let scales = diff::lock_torques(w, diff::diff_types(word), tuning);
                for (term, v) in w.state.terms.iter_mut().zip(scales) {
                    term.scale = v;
                }
            }
        })
    });
    let dt = r.stack[0];
    if matches!(kind, 4 | 5) {
        let g = (kind - 3) as usize;
        on_drive(ctx, drive, |d| with_worker(d, |w| axle::axle_worker(w, f(dt), g)));
        return Ok(Return::void(0, 4));
    }
    let called = ctx.host.call(at(WHEEL_WORKER).unwrap(), drive, &[dt]);
    Ok(Return::void(called.eax, 4))
}

/// Whether `0x100487f0` on axle `g` stays in the drive's records: its two blocks are wheels and their packs index
/// the active flags (at most 2).
fn axle_fits(m: &Mem, def: u32, g: u32) -> bool {
    [0x28, 0x38].into_iter().all(|o| {
        let k = m.u32(def + 0x60 * g + o);
        k < 4 && m.u32(def + 0x158 + 0xf0 * k) <= 2
    })
}

/// `0x100487f0` (thiscall on the drive, `(dt, g)`, `ret 8`, void): NGP's axle worker (`rbr_physics::engine_driveline::axle`).
pub(crate) fn axle_worker(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [dt, g, ..] = r.stack;
    let def = DriveObjects::at(&ctx.mem, r.ecx).def;
    if !matches!(g, 1 | 2) || !axle_fits(&ctx.mem, def, g) {
        return Err(Decline::Unsupported("the axle's blocks or packs are out of range"));
    }
    on_drive(ctx, r.ecx, |d| with_worker(d, |w| axle::axle_worker(w, f(dt), g as usize)));
    Ok(Return::void(0, 8))
}

/// `0x10015fc0` (thiscall on the drive line, `(pos, x)`, `ret 8`, st0): NGP's `SampleBig` in doubles
/// (`rbr_physics::engine_driveline::line_search`).
pub(crate) fn drive_line_sample(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let point = ctx.mem.f32s(r.stack[0]);
    let v = on_stage(ctx.host, &ctx.mem, |line| line_search::position_of(line, r.ecx, point, f(r.stack[1])));
    Ok(Return::float(f64::from(v), 8))
}

/// NGP's rewrite of `E39_Hook4160`, which `Step1E0` calls at `0x50a2a8`.
pub(crate) const CURVE_TERM: u32 = 0x1004_6880;

/// `0x10046880` (thiscall on the drive, `(a1, c, n, x, dt)`, `ret 0x14`, st0): NGP's curve term
/// (`rbr_physics::engine_driveline::brake`), with 1.02's `Worker4060` ported.
pub(crate) fn curve_term_binding(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [a1, c, n, x, dt, ..] = r.stack;
    let v = curve_term(&mut ctx.mem, ctx.host, r.ecx, [a1, c, n, x, dt])?;
    Ok(Return::float(f64::from(v), 0x14))
}

/// `0x10046880`'s work; declines (before any writes) without NGP's settings or for a state that isn't a wheel's. The
/// handbrake is the VCU's, as `host` holds it ([`crate::vcu::unit_of`]). The wheel's words (`a1`) and the drive's input
/// block (`x`, the drive's `+0x10`) are the drive's typed state ([`on_drive_in`]); an `x` elsewhere is read on the image.
pub(crate) fn curve_term(m: &mut Mem, host: &dyn Host, drive: u32, args: [u32; 5]) -> Result<f32, Decline> {
    let [a1, c, n, x, dt] = args;
    let state = DriveObjects::at(m, drive).state;
    let car = m.u32(state + 0x580);
    let u = a1.wrapping_sub(state).wrapping_sub(0x48) / 200;
    if u > 3 || wheel_at(state, u) != a1 {
        return Err(Decline::Unsupported("the curve state is not a wheel's"));
    }
    let settings = m.u32(m.u32(at(SETTINGS).expect("hooked only with NGP")));
    if settings == 0 {
        return Err(Decline::Unsupported("NGP's settings object is not made yet"));
    }
    let front = u < 2;
    let handbrake = crate::vcu::unit_of(host, car).scratch.pedals.handbrake;
    let rear_split =
        diff::diff_types(m.u32(n + 0x640))[0] == 3 && !front && m.f32(m.u32(car + 0x850) + 0x198) >= handbrake;
    // The hook block's words are NGP's per-wheel brake keys (`Brake*_NGP`): ratio +0xec, piston area +0xcc, effective
    // radius +0x6c, plate area +0x9c, internal convection +0xbc, heat absorption +0x8c, specific heat +0x7c, mass
    // +0x3c, convection factor +0x4c, layer mass share +0x5c, vent area +0xac.
    let block = BrakeBlock::load(m, c);
    let brake = Brake {
        ratio: block.ratio,
        piston_area: block.piston_area,
        effective_radius: block.effective_radius,
        plate_area: block.plate_area,
        internal_convection: block.internal_convection,
        heat_absorption: block.heat_absorption,
        specific_heat: block.specific_heat,
        mass: block.mass,
        convection_factor: m.f32(c + 0x4c),
        layer_mass_share: m.f32(c + 0x5c),
        vent_area: m.f32(c + 0xac),
    };
    let handbrake_factor = m.f32(at(0x1017_1a94).unwrap());
    let released = front && m.u32(DriveObjects::at(m, drive).damage + 0x80) == 0;
    let speed_fade = m.f32(settings + if front { 0xfe8 } else { 0x1168 });
    let car_speed = read_car(host, m, car, car_slot::forward_speed);
    let air_temperature = m.f32(at(0x1017_1adc).unwrap());
    let own_input = x == curve_input_at(drive);
    let image_input = (!own_input).then(|| CurveInput::load(m, x));
    let o = on_drive_in(host, m, drive, |d| {
        let wheel = d.curve_state(u);
        let input = image_input.unwrap_or_else(|| d.curve_input());
        let i = BrakeIn {
            brake,
            wheel_speed: wheel.slope,
            layer_temperature: wheel.pos.value as u32,
            core_temperature: wheel.lane.value as u32,
            pedal_pressure: super::scaled_pedal(u, input.brake_torque),
            handbrake_pressure: input.handbrake_torque,
            handbrake_gain: wheel.term_gain,
            handbrake_factor,
            released,
            speed_fade,
            car_speed,
            air_temperature,
            dt: f(dt),
            split_handbrake: rear_split,
        };
        let o = brake_step(&i, |force| {
            let mut wheel = d.curve_state(u);
            let v = crate::engine_driveline::row_value_of(d.mem(), &mut wheel, force, c, n, f(dt));
            d.store_curve_state(u, &wheel);
            v as f32
        });
        let mut wheel = d.curve_state(u);
        wheel.pos.value = o.layer_temperature as i32;
        wheel.lane.value = o.core_temperature as i32;
        d.store_curve_state(u, &wheel);
        o
    });
    let row = at(0x1017_662c).unwrap() + 0x3c * u;
    for (k, v) in o.telemetry.into_iter().enumerate() {
        m.set_f32(row + 4 * k as u32, v);
    }
    if let Some(t) = o.transfer {
        // Into the latch bound of the wheel two before (the front wheel on this side); none before the front wheels.
        if u >= 2 {
            on_drive_in(host, m, drive, |d| d.store_latch_bound(u - 2, d.latch_bound(u - 2) + t));
        } else {
            let slot = state + 200 * u - 0x98;
            m.set_f32(slot, m.f32(slot) + t);
        }
    }
    Ok(o.torque)
}

const WHEEL_WORKER: u32 = 0x1004_5df0;

/// `0x100458c0` (thiscall `(x)`): NGP's `M5FE0`.
pub(crate) fn wheel_slip_value(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let split = data_f32(ctx, SPLIT);
    let x = r.stack[0] as usize;
    on_drive(ctx, r.ecx, |d| with_worker(d, |w| drive::wheel_slip_value(w, x, split)));
    Ok(Return::void(0, 4))
}

/// `0x10045b80` (thiscall `(x)`): NGP's `M6260`.
pub(crate) fn wheel_latch(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let split = data_f32(ctx, SPLIT);
    let x = r.stack[0] as usize;
    on_drive(ctx, r.ecx, |d| with_worker(d, |w| drive::wheel_latch(w, x, split)));
    Ok(Return::void(0, 4))
}

/// The scale of `Step1E0`'s clutch input: NGP's per-car `10171aa4` (1.02's is 900).
pub(crate) fn clutch_scale(ctx: &Ctx) -> f32 {
    data_f32(ctx, 0x1017_1aa4)
}

/// The engine stage's air and tuning words: NGP's `.data`.
pub(crate) fn engine_tuning(ctx: &Ctx) -> EngineTuning {
    let d = |a| data_f32(ctx, a);
    EngineTuning {
        air: Atmosphere {
            temperature: d(0x1017_1adc),
            pressure: d(0x1017_1ad8),
            density: d(0x1017_1ae0),
            inv_pressure: d(0x1017_67c8),
            pressure_115: d(0x1017_67cc),
            pressure_0987: d(0x1017_67d0),
        },
        band: [d(0x1017_1ac4), d(0x1017_1ac8)],
        rev_gate: [d(0x1017_1aa8), d(0x1017_1aac), d(0x1017_1ab0)],
        misfire_speed: d(0x1017_1ab8),
        misfire_heat: d(0x1017_1ac0),
        stall_speed: d(0x1017_1abc),
    }
}

/// NGP's axle split for `M9BC0`'s leaves: under NGP `M9BC0` runs only from NGP's trampoline, and its calls of `M5FE0`
/// and `M6260` go to NGP's rewrites.
pub(crate) fn drive_split(ctx: &Ctx) -> f32 {
    data_f32(ctx, SPLIT)
}
