//! Bindings of the wheel ports (`rbr_physics::wheel`, exe 0x5390d0-0x53dd30). The ABIs are the original's (thiscall
//! `this` in ecx, the bytes `ret` pops). The bindings call the car's slots and the other callees through the host, at the
//! original's depth where the callee reads its stack. `CWheel::Hook` (0x539a20) runs in its profiler scope
//! (`physics_core::scope`).

use rbr_physics::car_body::store::CarStore;
use rbr_physics::math::vec::Vec4;
use rbr_physics::mem::Mem;
use rbr_physics::rigid_body::host::HostUnavailable;
use rbr_physics::store::Value;
use rbr_physics::wheel::axes::Trig;
use rbr_physics::wheel::layout::{
    self, CarSlotCalls, DefCopyCalls, EmbeddedCalls, HookCalls, Slot, SlotCalls, SolidCalls, SubBlockInit, WalkCalls,
    WheelView,
};

use crate::{physics_core, rigid_body, Binding, Ctx, Decline, Host, Regs, Return};

mod step;
mod tuning;

use crate::entities::Op;
use step::finish;
pub(crate) use step::update_strut;
pub use step::wheel_step;
pub(crate) use tuning::{probe_tuning_mem, step_slip};

pub const E43VF5C: u32 = 0x539a90; // CWheel::E43Vf5C: the car's slots 28 and 29, then the clears
pub const E43VF58: u32 = 0x539a20; // CWheel::E43Vf58 (Hook): the wheel's slot 96, in its profiler scope
pub const UNK9660: u32 = 0x539660; // CWheel::Unk9660: the phase pick of this+0x5ac, written to the caller's p
pub const M3B5B0: u32 = 0x53b5b0; // E51Wheel::M3B5B0: CSolid::Vf40 on the wheel, then a tail jump to the embedded object's slot 17
pub const VF28: u32 = 0x53f230; // CWheel::Vf28: the finish of the step (reset, tyre tail, Step77, the emits, M3B880)
/// E51Wheel::M3DD30 (the slot-96 step, vtable 0x180).
pub const M3DD30: u32 = 0x53dd30;
/// The tire-particle signal's Emit: the tyre-noise Emit's template.
pub const E43VF20: u32 = 0x539090; // CWheel::E43Vf20 (vtable slot 8): clears two vectors, Vf40, then the solid's Vf20
pub const E43VF6C: u32 = 0x539eb0; // CWheel::E43Vf6C (vtable slot 27): a tail call of CSolid::E43Vf6C
pub const M3A9E0: u32 = 0x53a9e0; // E51Wheel::M3A9E0: the turn axis
pub const M3AEF0: u32 = 0x53aef0; // E51Wheel::M3AEF0: the walk and its gain
pub const M3B880: u32 = 0x53b880; // E51Wheel::M3B880: the strut's travel clamp, the end of Vf28
const fn bind(addr: u32, name: &'static str, run: crate::BindingFn) -> Binding {
    crate::bind("wheel", addr, name, run)
}

pub static BINDINGS: [Binding; 7] = [
    bind(E43VF5C, "CWheel::E43Vf5C", forward_to_car_and_clear),
    bind(E43VF58, "CWheel::E43Vf58", hook),
    bind(M3B5B0, "E51Wheel::M3B5B0", embedded_dispatch),
    bind(M3DD30, "E51Wheel::M3DD30", wheel_step),
    bind(VF28, "CWheel::Vf28", finish),
    bind(E43VF20, "CWheel::E43Vf20", clear_and_forward),
    bind(E43VF6C, "CWheel::E43Vf6C", forward_vf6c),
];

/// Runs `run` on the wheel's store: the step's wheels in typed storage while the host holds them ([`Host::typed`]),
/// any other wheel, and every wheel per call, on the image (`layout::WheelView`); the car's own state, the
/// definitions and the solids likewise.
pub(crate) fn on_wheels<T>(ctx: &mut Ctx, run: impl FnOnce(&mut WheelView) -> T) -> T {
    let host = ctx.host;
    let t = host.typed();
    let view = WheelView::new(&mut ctx.mem, Some(&t.car.wheels)).with_car(Some(&t.car.own)).with_defs(Some(&t.defs));
    run(&mut view.with_entities(Some(&t.entities)))
}

/// Runs `run` on the same store [`on_wheels`] builds, from `host` and `mem`: what a direct call of a wheel port
/// runs on (no binding entered, counted with [`Host::ran_direct`] by the caller).
pub(crate) fn on_wheel_store<T>(host: &dyn Host, mem: &mut Mem, run: impl FnOnce(&mut WheelView) -> T) -> T {
    let t = host.typed();
    let mut view = WheelView::new(mem, Some(&t.car.wheels))
        .with_car(Some(&t.car.own))
        .with_defs(Some(&t.defs))
        .with_entities(Some(&t.entities));
    run(&mut view)
}

/// Whether the host holds the wheel at `this` over a step ([`Host::typed`]).
pub(crate) fn holds_wheel(host: &dyn Host, this: u32) -> bool {
    host.typed().car.wheels.held(this).is_some()
}

/// `host.call_at(sp, target, ecx, args)` from the held wheel `wheel`'s code when `target` is one of the wheel's
/// bindings: run in place ([`Host::call_in_place`]), else through the host. Its callers read none of the call's words
/// after it (residue audit, notes/physics.md "Store seam").
pub(crate) fn call_wheel(host: &dyn Host, wheel: u32, sp: u32, target: u32, ecx: u32, args: &[u32]) -> crate::Called {
    let ours = BINDINGS.iter().any(|b| b.addr == target);
    let direct = if ours && holds_wheel(host, wheel) { host.call_in_place(sp, target, ecx, args) } else { None };
    direct.unwrap_or_else(|| host.call_at(sp, target, ecx, args))
}

/// The field `slot` of the wheel at `this` as a step leaves it at this point: the typed storage's while the host holds
/// it, else the image's. For the readers outside the wheel's bindings (NGP's engine wrapper and the tyres' thermal
/// words).
pub(crate) fn read_wheel<T: Value>(host: &dyn Host, mem: &Mem, this: u32, slot: Slot<T>) -> T {
    host.typed().car.wheels.read(this, slot).unwrap_or_else(|| T::load(mem, this + slot.at))
}

/// `NTweak::CBase::SetDirty` (0x52f450) on the tweak at `object` when a held wheel holds its dirty word
/// (`CarWheels::set_dirty`), counted as a run ([`Host::ran_direct`]): its one write, and its binding reads nothing of
/// the stack. False per call or for another tweak, where the caller calls the host.
fn set_dirty_held(host: &dyn Host, object: u32) -> bool {
    let held = host.typed().car.wheels.set_dirty(object);
    if held {
        host.ran_direct();
    }
    held
}

/// The wheels' rim speeds of the car at `car` (`CarStore::wheel_speeds`: each wheel's speed scale times its spin rate)
/// as a step leaves them at this point.
pub(crate) fn wheel_speeds(host: &dyn Host, mem: &Mem, car: u32) -> [f32; 4] {
    let read = |wheel, slot| read_wheel(host, mem, wheel, slot);
    mem.wheel_pointers(car).map(|wheel| {
        if wheel == 0 {
            0.0
        } else {
            read(wheel, layout::slot::speed_scale) * read(wheel, layout::slot::spin_rate)
        }
    })
}

/// The original callees a wheel binding makes: the vtable calls on an object (`mem` shares the image).
struct Calls<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl Calls<'_> {
    /// Calls the object's vtable slot `offset` (a thiscall with one stack word, `p`).
    fn slot(&self, obj: u32, offset: u32, p: u32) -> u32 {
        let target = self.mem.u32(self.mem.u32(obj) + offset);
        self.host.call(target, obj, &[p]).eax
    }
}

// The car's accumulates direct on the held car ([`rigid_body::accumulate_direct`]), else through the host.
impl CarSlotCalls for Calls<'_> {
    fn accumulate_force(&mut self, car: u32, p: u32) {
        if !rigid_body::accumulate_direct(self.host, &mut self.mem, 0x70, car, p) {
            self.slot(car, 0x70, p);
        }
    }

    fn accumulate_scratch(&mut self, car: u32, p: u32) {
        if !rigid_body::accumulate_direct(self.host, &mut self.mem, 0x74, car, p) {
            self.slot(car, 0x74, p);
        }
    }
}

/// thiscall `()`: the car's slots 28 and 29 with `this+0x9f0` and `this+0xa00`, then the two blocks cleared (name
/// ours). The second `E09Vec4::Clear` leaves eax at its `this` argument, `this+0xa00`.
fn forward_to_car_and_clear(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = Calls { mem: ctx.mem.clone(), host: ctx.host };
    layout::forward_to_car_and_clear(&mut calls, &mut ctx.mem, r.ecx);
    Ok(Return::void(r.ecx.wrapping_add(0xA00), 0))
}

/// The three host calls `CopyCF30` makes (thiscall; the objects are the strut, the scratch and the CDef's base).
struct DefCopy<'a> {
    host: &'a dyn Host,
}

impl DefCopyCalls for DefCopy<'_> {
    fn copy_state_to_def(&mut self, mem: &mut Mem, strut: u32, setup: u32) {
        self.host.ran_direct();
        rbr_physics::spring_damper::layout::apply_setup(mem, strut, setup);
    }

    fn copy_def_from(&mut self, mem: &mut Mem, scratch: u32, setup: u32) {
        self.host.ran_direct();
        rbr_physics::tyre::layout::copy_def_from(mem, scratch, setup);
    }

    fn set_dirty(&mut self, mem: &mut Mem, base: u32) {
        self.host.ran_direct();
        rbr_physics::ntweak::set_dirty(mem, base);
    }
}

/// The CRT sine and cosine as the port computes them (`math::trig`, the x87 models): each call counted as a run
/// ([`Host::ran_direct`]). The original calls them through the host; no stack word is written and none is read
/// after them (the calls take `sp` 0, placed far below the frame). Each call's eax is the entry's, as the stand-in
/// keeps it.
struct Libm<'a> {
    host: &'a dyn Host,
}

impl Trig for Libm<'_> {
    fn sin(&mut self, angle: f32) -> f64 {
        // `__CIsin` (0x53f3b0).
        self.host.ran_direct();
        rbr_physics::math::trig::x87_sin(angle)
    }

    fn cos(&mut self, angle: f32) -> f64 {
        // `__CIcos` (0x53f3a0).
        self.host.ran_direct();
        rbr_physics::math::trig::x87_cos(angle)
    }
}

/// `E51Wheel::CopyCF30` (0x53cf30) on `wheel` with `(setup, damper_setup, tyre_setup)`: the wheel's `CSetup` into its
/// `CDef` (`layout::apply_setup`).
pub(crate) fn copy_cf30(host: &dyn Host, mem: &mut Mem, wheel: u32, a: u32, b: u32, c: u32) {
    host.ran_direct();
    let mut libm = Libm { host };
    let mut calls = DefCopy { host };
    layout::apply_setup(&mut calls, &mut libm, mem, wheel, a, b, c);
}

/// `CE36SubBlock::Init` (0x4f3e80, thiscall) as the original calls it from `Unk96e0`, and from the probe's direct
/// call of it: the init on an owned image clone, which shares the runner's bytes.
pub(crate) struct Init<'a> {
    pub(crate) host: &'a dyn Host,
    pub(crate) mem: Mem,
}

impl SubBlockInit for Init<'_> {
    fn init_sub_block(&mut self, block: u32) {
        crate::car_body::init_sub_block(self.host, &mut self.mem, block);
    }
}

/// `M3B5B0`'s scratch: below the return address, as the rigid-body bindings use it for `E46Mat::Mul`'s operands.
const SCRATCH_BELOW_ESP: u32 = 0x800;

/// The calls `M3B5B0` makes, run as the rigid-body ports run them: `Vf16Helper` on the wheel, then the wheel state's
/// slot 17 (`Vf17x`, 0x529a50), whose eax is the matrix at `+0x30` (the asm's last `SetFromQuat` return).
struct Dispatch<'c, 'h> {
    ctx: &'c mut Ctx<'h>,
}

impl EmbeddedCalls for Dispatch<'_, '_> {
    fn base_refresh(&mut self, wheel: u32) -> Result<(), HostUnavailable> {
        rigid_body::vf16(self.ctx, wheel).map(drop)
    }

    fn state_rotation(&mut self, state: u32) -> Result<u32, HostUnavailable> {
        if self.ctx.mem.u32(self.ctx.mem.u32(state) + 0x44) != rigid_body::VF17X {
            return Err(HostUnavailable);
        }
        rigid_body::vf17x_state(self.ctx, state)?;
        Ok(state + 0x30)
    }
}

/// `M3B5B0` (thiscall, no stack words, plain `ret`), `layout::refresh_solid` (name ours). The tail's target is checked
/// before anything runs, so a different target declines with no side effect.
fn embedded_dispatch(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let state = r.ecx + layout::STATE;
    if ctx.mem.u32(ctx.mem.u32(state) + 0x44) != rigid_body::VF17X {
        return Err(Decline::Unsupported("the wheel state's slot 17 is not Vf17x"));
    }
    let mut calls = Dispatch { ctx };
    let eax = layout::refresh_solid(&mut calls, r.ecx)
        .map_err(|HostUnavailable| Decline::Unsupported("a rigid-body port is unavailable"))?;
    Ok(Return::void(eax, 0))
}

/// thiscall `(p)`, `ret 4`: `CWheel::E43Vf20` (vtable slot 8), `layout::clear_and_forward` (name ours).
fn clear_and_forward(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = Slots { mem: ctx.mem.clone(), host: ctx.host };
    on_wheels(ctx, |m| layout::clear_and_forward(&mut calls, m, r.ecx, r.stack[0]));
    Ok(Return::void(0, 4))
}

/// The calls `E43Vf20` makes outside the wheel: its `Vf40` (the vtable's slot 16 at +0x40, no stack word) and
/// `CSolid::E43Vf20`.
struct Slots<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl SlotCalls for Slots<'_> {
    fn refresh_solid(&mut self, wheel: u32) {
        let target = self.mem.u32(self.mem.u32(wheel) + 0x40);
        call_wheel(self.host, wheel, 0, target, wheel, &[]);
    }

    fn walk_children(&mut self, wheel: u32, p: u32) {
        rigid_body::vf20_jump_at(self.host, &self.mem, wheel, p);
    }
}

/// The hook's profiler sample (`g_hookChannel`) and its name ("CWheel::Hook").
const HOOK_SAMPLE: u32 = 0x165f268;
const HOOK_NAME: u32 = 0x742a54;

/// thiscall `(p)`, `ret 4`: `CWheel::E43Vf58` (Hook, 0x539a20, vtable slot 22): `layout::hook` in its profiler scope
/// (name ours). The channel is in the frame at -0x14, and `ProfExit`'s counter word at -0x24 (its entry is at -0x1c).
fn hook(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let eax = physics_core::scope(ctx, r.esp - 0x14, HOOK_SAMPLE, HOOK_NAME, r.esp - 0x24, |ctx| {
        let mut calls = Slot96 { mem: ctx.mem.clone(), host: ctx.host };
        layout::hook(&mut calls, r.ecx, r.stack[0]);
    });
    Ok(Return::void(eax, 4))
}

/// The call `Hook` makes on the wheel: its vtable slot 96 (0x180), the step (`M3DD30`).
struct Slot96<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl HookCalls for Slot96<'_> {
    fn step(&mut self, wheel: u32, p: u32) {
        let target = self.mem.u32(self.mem.u32(wheel) + 0x180);
        call_wheel(self.host, wheel, 0, target, wheel, &[p]);
    }
}

/// thiscall `(dt)`, `ret 4`: `CWheel::E43Vf6C`, `layout::forward_integrate` (name ours).
fn forward_vf6c(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut solid = Solid { host: ctx.host, mem: ctx.mem.clone() };
    layout::forward_integrate(&mut solid, r.ecx, f32::from_bits(r.stack[0]));
    Ok(Return::void(0, 4))
}

/// The tail call of `E43Vf6C`: `CSolid::E43Vf6C` (void) on the wheel. Its eax is not kept.
struct Solid<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

impl SolidCalls for Solid<'_> {
    fn integrate(&mut self, wheel: u32, dt: f32) {
        rigid_body::e43vf6c_at(self.host, &mut self.mem, 0, wheel, dt);
    }
}

/// The walk `E43PairWalk::MB560` makes for `M3AEF0` and `M3AFB0`: `a` is copied to the scratch below the frame, and the
/// walk's output `c` is the scratch's next 16 bytes.
pub(crate) struct Walk<'a> {
    pub(crate) mem: Mem,
    pub(crate) host: &'a dyn Host,
    pub(crate) scratch: u32,
}

impl WalkCalls for Walk<'_> {
    fn pair_walk(&mut self, walker: u32, a: Option<Vec4>, car: u32) -> Vec4 {
        let a = match a {
            Some(v) => {
                v.store(&mut self.mem, self.scratch);
                self.scratch
            }
            None => 0,
        };
        let c = self.scratch + 0x10;
        crate::entities::op(self.host, 0, walker, Op::Mb560 { a, b: car, c });
        Vec4::load(&self.mem, c)
    }
}

/// `CWheel::UnkA860` (0x53a860) on `wheel` with `(a, b, c)`: the tyre block and the two setters
/// (`layout::tyre_tail_setup`).
pub(crate) fn tyre_tail_setup(host: &dyn Host, mem: &mut Mem, wheel: u32, a: u32, b: u32, c: u32) {
    host.ran_direct();
    layout::tyre_tail_setup(mem, wheel, a, b, c);
}
