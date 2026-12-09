//! The replay seed and the car's init (`UpdateSeed`, `UpdateA720`, `UpdateMrr`).

use rbr_physics::car_body::control::{self, ControlCalls};
use rbr_physics::car_body::layout;
use rbr_physics::car_body::links::{self, LinkRef, ListRef};
use rbr_physics::car_body::setup::{self, SetupCalls};
use rbr_physics::car_body::wiring::{self, WiringCalls};
use rbr_physics::mem::Mem;

use super::step::SLOT_S8C;
use super::Frame;
use crate::enter;
use crate::{Ctx, Decline, Host, Regs, Return};
use rbr_physics::car_body::store::CarStore;

/// The calls `UpdateSeed` makes out of its own body (`update_seed.rs`), each at the original's esp: its frame is the
/// 0x28-byte locals and three pushed registers below the entry `esp`, the local seed at `esp - 0x20`, the emit's pair at
/// `esp - 0x28`, and MotionProbe's out word in the argument's own slot (`esp + 4`).
struct Seed<'a> {
    mem: Mem,
    host: &'a dyn Host,
    esp: u32,
}

impl Seed<'_> {
    /// The frame's stack pointer after the three pushes, less the bytes pushed for the call: the callee's entry is 4
    /// below it.
    fn sp(&self, pushed: u32) -> u32 {
        self.esp - 0x34 - pushed - 4
    }

    fn slot(&self, obj: u32, offset: u32) -> u32 {
        let target = self.mem.u32(self.mem.u32(obj) + offset);
        self.host.call_at(self.sp(0), target, obj, &[]).eax
    }
}

impl<S: CarStore> ControlCalls<S> for Seed<'_> {
    fn read_packet(&mut self, mem: &mut S, scratch: u32, payload: u32) {
        // `CScratchSim::ReadPacket` (0x537f20): the packet copy and its flag dispatch, the shared direct runner.
        // No stack word is written and none is read after it (the packet is a value).
        let packet = rbr_physics::vcu::layout::packet(&self.mem, payload);
        crate::vcu::read_packet_direct(self.host, mem.mem_mut(), scratch, packet);
    }

    fn engine_idle(&mut self, _mem: &mut S, obj: u32, seed: u32) {
        crate::call_or_trivial(self.host, self.sp(4), NOP_D570, obj, &[seed]);
    }

    fn drive_control(&mut self, _mem: &mut S, drive: u32, payload: u32) {
        // `CDrive::M5970` (0x505970): the lane scale at `payload` into the drive's worker, the port on the held
        // drive, counted as its run did. No stack word is written and none is read after it.
        let x = rbr_physics::engine_driveline::layout::LaneScale::load(&self.mem, payload);
        self.host.ran_direct();
        crate::engine_driveline::on_drive_in(self.host, &mut self.mem, drive, |d| {
            rbr_physics::engine_driveline::layout::with_worker(d, |w| {
                rbr_physics::engine_driveline::drive_leaf::set_lane_scale(w, x)
            })
        });
    }

    fn replay_is_state2(&mut self, replay: u32) -> u32 {
        // `E19IsState2` (0x499900): 1 when the replay's state word is 2, the port on the image, counted as its
        // run did.
        self.host.ran_direct();
        self.mem.replay_is_state2(replay)
    }

    fn blocked(&mut self, car: u32) -> u32 {
        self.slot(car, SLOT_S8C)
    }

    fn reset_car(&mut self, car: u32) {
        self.slot(car, SLOT_S158);
    }

    fn motion_probe(&mut self, car: u32) -> (u32, u32) {
        let out = self.esp + 4;
        let sp = self.sp(4);
        let ret = super::members::motion_probe_at(self.host, &mut self.mem, sp, car, out);
        (ret, self.mem.u32(out))
    }

    fn emit_problem(&mut self, obj: u32, pair: [u32; 2]) {
        let at = self.esp - 0x28;
        self.mem.set_u32(at, pair[0]);
        self.mem.set_u32(at + 4, pair[1]);
        let target = crate::ngp::Call::CarProblem.address();
        self.host.call_at(self.sp(4), target, obj, &[at]);
    }

    fn assist(&mut self, car: u32, words: [u32; 3]) {
        let sp = self.sp(12);
        super::assist::assist_at(self.host, &mut self.mem, sp, car, words);
    }
}

const NOP_D570: u32 = 0x50D570;
pub(super) const SLOT_S158: u32 = 0x158;

/// thiscall `(p)`, `ret 4`: `CCar::UpdateSeed`, the car's per-step seed (the control emit's connection). The original's
/// last load leaves the new step count in eax.
pub(super) fn update_seed(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let steps = update_seed_body(ctx.host, &mut ctx.mem, r.esp, r.ecx, r.stack[0]);
    Ok(Return::void(steps, 4))
}

fn update_seed_body(host: &dyn Host, mem: &mut Mem, esp: u32, car: u32, p: u32) -> u32 {
    let mut calls = Seed { mem: mem.clone(), host, esp };
    super::on_car_in(host, mem, |m| control::apply_control(&mut calls, m, car, p, esp - 0x20))
}

/// `UpdateSeed` on `car` as the host's call at `sp`; returns eax.
pub(super) fn update_seed_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, p: u32) -> u32 {
    let esp = enter(host, mem, sp, &[p]);
    update_seed_body(host, mem, esp, car, p)
}

/// fastcall `(replay)`: `E19IsState2`, 1 when the replay is in its state 2.
pub(super) fn replay_is_state2(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    Ok(Return::void(ctx.mem.replay_is_state2(r.ecx), 0))
}

/// thiscall `(a)`: `CCar::AppendA980`, the link `a` goes to the front of the car's list (`Unlink` first when it is
/// linked elsewhere). A null car only unlinks `a` (the asm skips the append). The shared code files a body in its grid
/// cell too: a cell's list is the held lists' while a step holds them (`collision::on_cell_links`).
pub(super) fn append_a980(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let (to, a) = (r.ecx, r.stack[0]);
    let head = (to != 0).then(|| ListRef::new(to));
    let held = crate::collision::on_cell_links(ctx.host, &ctx.mem, a, to, |l| links::append(l, head, LinkRef::new(a)));
    if held.is_none() {
        links::append(&mut ctx.mem, head, LinkRef::new(a));
    }
    Ok(Return::void(0, 4))
}

/// The calls `UpdateA720` makes (`apply_setup.rs`): its reads of the seed, the wheel list and the frame object, each
/// made when the asm makes it; the externals and `UpdateMrr` are the original's (a bound one runs in Rust again).
struct Seeded<'a> {
    mem: Mem,
    host: &'a dyn Host,
    car: u32,
    seed: u32,
}

impl SetupCalls for Seeded<'_> {
    fn setup(&mut self) -> layout::Setup {
        layout::Setup::load(&self.mem, self.seed)
    }

    fn wheels(&mut self) -> [u32; 4] {
        self.mem.wheel_pointers(self.car)
    }

    fn setup_target(&mut self) -> u32 {
        self.mem.setup_target(self.car)
    }

    fn call(&mut self, callee: u32, this: u32, args: &[u32]) {
        self.host.call(callee, this, args);
    }

    fn store_word(&mut self, at: u32, word: u32) {
        self.mem.set_u32(at, word);
    }

    fn wire_damage(&mut self, car: u32) {
        wire_damage_at(self.host, &mut self.mem, 0, car);
    }
}

/// `CMultiSignal1<const CSigMrRCarInit&>::Emit` (0x4e8cb0): the replay manager records the car (not physics).
pub(super) const EMIT_CAR_INIT: u32 = 0x4E8CB0;
/// `UpdateMrr`'s locals below its return address: the seed block `UpdateSeed` takes (0x20 bytes) and the emit's pair.
const MRR_BLOCK: u32 = 0x20;
const MRR_PAIR: u32 = 0x28;

/// thiscall `(seed)`, `ret 4`: `CCar::UpdateA720`, the setups into the car's definitions, then `UpdateMrr`.
pub(super) fn update_a720(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let mut calls = Seeded { mem: ctx.mem.clone(), host: ctx.host, car: r.ecx, seed: r.stack[0] };
    setup::apply_setup(&mut calls, r.ecx);
    // the asm keeps its wheel loop's counter in the argument's slot, which the loop leaves at 0
    ctx.mem.set_u32(r.esp + 4, 0);
    Ok(Return::void(0, 4))
}

/// The calls `UpdateMrr` makes (`wire_damage.rs`): the original's, and the emit with its pair where the original's frame
/// has it.
struct Mrr<'a> {
    mem: Mem,
    host: &'a dyn Host,
    pair: u32,
}

impl WiringCalls for Mrr<'_> {
    fn call(&mut self, callee: u32, this: u32, args: &[u32]) {
        crate::call_or_trivial(self.host, 0, callee, this, args);
    }

    fn emit(&mut self, obj: u32, pair: [u32; 2]) {
        self.mem.set_u32(self.pair, pair[0]);
        self.mem.set_u32(self.pair + 4, pair[1]);
        self.host.call(EMIT_CAR_INIT, obj, &[self.pair]);
    }
}

/// `CCar::UpdateMrr` (0x4e9c70, thiscall `()`) on `car`, as the host's call at `sp`: the car's wiring to its damage object
/// and its bodies' first frames. The seed block and the pair are at the original's frame offsets, so the block's unset
/// word is the stack's as in the original.
fn wire_damage_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32) {
    let esp = enter(host, mem, sp, &[]);
    let frame = Frame::new(host, esp);
    let mut calls = Mrr { mem: mem.clone(), host: &frame, pair: esp - MRR_PAIR };
    wiring::wire_damage(&mut calls, mem, car, esp - MRR_BLOCK);
}
