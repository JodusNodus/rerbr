//! The replay seed and the car's init (`UpdateSeed`, `UpdateA720`, `UpdateMrr`).

use rbr_physics::car_body::control::{self, ControlCalls};
use rbr_physics::car_body::layout;
use rbr_physics::car_body::links::{self, LinkRef, ListRef};
use rbr_physics::car_body::setup::{self, SetupCalls};
use rbr_physics::car_body::wiring::{self, WiringCalls};
use rbr_physics::mem::Mem;

use super::Frame;
use crate::enter;
use crate::events::Event;
use crate::Host;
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
        crate::wheel::call_wheel(self.host, obj, self.sp(0), target, obj, &[]).eax
    }
}

impl<S: CarStore> ControlCalls<S> for Seed<'_> {
    fn read_packet(&mut self, mem: &mut S, scratch: u32, payload: u32) {
        let packet = rbr_physics::vcu::layout::packet(&self.mem, payload);
        let engine_model = self.host.models().is_some_and(|m| m.engine_is_set());
        rbr_physics::vcu::car::read_packet(&self.host.typed(), mem.mem_mut(), scratch, packet, engine_model, || {
            self.host.ran_direct();
        });
    }

    fn engine_idle(&mut self, _mem: &mut S, _obj: u32, _seed: u32) {
        // `E41Plain::NopD570` (0x50d570) does nothing.
        self.host.ran_direct();
    }

    fn drive_control(&mut self, _mem: &mut S, drive: u32, payload: u32) {
        // `CDrive::M5970` (0x505970): the lane scale at `payload` into the drive's worker.
        let x = rbr_physics::engine_driveline::layout::LaneScale::load(&self.mem, payload);
        self.host.ran_direct();
        rbr_physics::engine_driveline::layout::car::on_drive(&self.host.typed(), &mut self.mem, drive, |d| {
            rbr_physics::engine_driveline::layout::with_worker(d, |w| {
                rbr_physics::engine_driveline::drive_leaf::set_lane_scale(w, x)
            })
        });
    }

    fn replay_is_state2(&mut self, replay: u32) -> u32 {
        // `E19IsState2` (0x499900).
        self.host.ran_direct();
        self.mem.replay_is_state2(replay)
    }

    fn blocked(&mut self, car: u32) -> u32 {
        crate::entities::dispatch::end_step(self.host, &mut self.mem, car)
    }

    fn reset_car(&mut self, car: u32) {
        let target = self.mem.u32(self.mem.u32(car) + 0x158);
        if target == 0x4e5ee0 {
            let sp = self.sp(0);
            super::assist::vf158x_at(self.host, &mut self.mem, sp, car);
            return;
        }
        self.slot(car, 0x158);
    }

    fn motion_probe(&mut self, car: u32) -> (u32, u32) {
        let out = self.esp + 4;
        let sp = self.sp(4);
        let ret = super::members::motion_probe_at(self.host, &mut self.mem, sp, car, out);
        (ret, self.mem.u32(out))
    }

    fn emit_problem(&mut self, _obj: u32, pair: [u32; 2]) {
        self.host.ran_direct();
        self.host.event(Event::CarProblem { kind: pair[0] });
    }

    fn assist(&mut self, car: u32, words: [u32; 3]) {
        let sp = self.sp(12);
        super::assist::assist_at(self.host, &mut self.mem, sp, car, words);
    }
}
/// `UpdateSeed` on `car` as the host's call at `sp`; returns eax.
pub(crate) fn update_seed_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, p: u32) -> u32 {
    let esp = enter(host, sp);
    let mut calls = Seed { mem: mem.clone(), host, esp };
    super::on_car_in(host, mem, |m| control::apply_control(&mut calls, m, car, p, esp - 0x20))
}

/// `CCar::AppendA980` (0x4ea980) on `to` with `link`: the link goes to the front of `to`'s list (`Unlink` first when
/// linked elsewhere); a null `to` only unlinks.
pub(crate) fn append_a980_at(host: &dyn Host, mem: &mut Mem, to: u32, link: u32) {
    host.ran_direct();
    let head = (to != 0).then(|| ListRef::new(to));
    let held = crate::collision::on_cell_links(host, mem, link, to, |l| links::append(l, head, LinkRef::new(link)));
    if held.is_none() {
        links::append(mem, head, LinkRef::new(link));
    }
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
        use rbr_physics::car_body::layout::setup as target;
        match callee {
            target::DRIVE_APPLY => {
                let def = rbr_physics::engine_driveline::layout::DriveObjects::at(&self.mem, this).def;
                rbr_physics::engine_driveline::layout::drive_setup_into_def(&mut self.mem, def, args[0]);
                self.host.ran_direct();
            }
            target::ENGINE_APPLY => {
                // `E41Plain::NopD300` (0x50d300) does nothing.
                self.host.ran_direct();
            }
            target::SCRATCH_APPLY => {
                self.host.ran_direct();
                rbr_physics::vcu::car::copy_def(&mut self.mem, this, args[0]);
            }
            target::WHEEL_APPLY => {
                crate::wheel::copy_cf30(self.host, &mut self.mem, this, args[0], args[1], args[2]);
            }
            _ => {
                crate::wheel::call_wheel(self.host, this, 0, callee, this, args);
            }
        }
    }

    fn store_word(&mut self, at: u32, word: u32) {
        self.mem.set_u32(at, word);
    }

    fn wire_damage(&mut self, car: u32) {
        wire_damage_at(self.host, &mut self.mem, 0, car);
    }
}

/// `UpdateMrr`'s locals below its return address: the seed block `UpdateSeed` takes (0x20 bytes).
const MRR_BLOCK: u32 = 0x20;

/// `CCar::UpdateA720` (0x4ea720) on `car` entered at `sp` with `seed`: the setups into the car's definitions, then
/// `UpdateMrr`.
pub(crate) fn update_a720_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, seed: u32) {
    let esp = crate::enter(host, sp);
    let host_frame = super::Frame::new(host, esp);
    let mut calls = Seeded { mem: mem.clone(), host: &host_frame, car, seed };
    setup::apply_setup(&mut calls, car);
    // the asm keeps its wheel loop's counter in the argument's slot, which the loop leaves at 0
    mem.set_u32(esp + 4, 0);
}

/// The calls `UpdateMrr` makes (`wire_damage.rs`): the original's, and the dropped car-init emit.
struct Mrr<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl WiringCalls for Mrr<'_> {
    fn call(&mut self, callee: u32, this: u32, args: &[u32]) {
        use rbr_physics::car_body::layout::wiring as target;
        match callee {
            0x4f1000 => {
                super::damage_ops::damage_level_fractions_at(self.host, &mut self.mem, this);
                self.host.flush_constructed();
            }
            target::DRIVE_ATTACH => {
                rbr_physics::engine_driveline::layout::link_worker(&mut self.mem, this, args[0]);
                self.host.ran_direct();
            }
            target::ENGINE_ATTACH => {
                rbr_physics::engine_driveline::layout::set_options(&mut self.mem, this, args[0]);
                self.host.ran_direct();
            }
            target::LIGHTS_ATTACH => {
                layout::attach_lights(&mut self.mem, this, args[0]);
                self.host.ran_direct();
            }
            target::WHEEL_ATTACH => {
                crate::wheel::tyre_tail_setup(self.host, &mut self.mem, this, args[0], args[1], args[2]);
            }
            target::WHEEL_REFRESH => {
                crate::wheel::update_strut(self.host, &mut self.mem, this);
                self.host.flush_constructed();
            }
            target::HINGED_ATTACH => {
                rbr_physics::entities::layout::set_hinge_link(&mut self.mem, this, args[0]);
                self.host.ran_direct();
            }
            target::HINGED_FRAME_SETUP => {
                crate::entities::sim_efe0(self.host, &mut self.mem, this);
                self.host.flush_constructed();
            }
            target::MOUNTED_ATTACH => {
                rbr_physics::physics_core::layout::mounted::set_state(&mut self.mem, this, args[0]);
                self.host.ran_direct();
            }
            target::MOUNTED_REFRESH => {
                crate::physics_core::mounted_pose_update(self.host, &mut self.mem, this);
                self.host.flush_constructed();
            }
            0x4e91f0 => {
                update_seed_at(self.host, &mut self.mem, 0, this, args[0]);
            }
            _ => {
                if crate::trivial(self.host, callee, this).is_none() {
                    crate::wheel::call_wheel(self.host, this, 0, callee, this, args);
                }
            }
        }
    }

    fn emit(&mut self, _obj: u32, _pair: [u32; 2]) {
        // `CSigMrRCarInit` is boot-only with no host consumer: an empty emit leaves nothing a later read sees.
        self.host.ran_direct();
    }
}

/// `CCar::UpdateMrr` (0x4e9c70, thiscall `()`) on `car`, as the host's call at `sp`: the car's wiring to its damage object
/// and its bodies' first frames. The seed block and the pair are at the original's frame offsets, so the block's unset
/// word is the stack's as in the original.
fn wire_damage_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32) {
    let esp = enter(host, sp);
    let frame = Frame::new(host, esp);
    let mut calls = Mrr { mem: mem.clone(), host: &frame };
    wiring::wire_damage(&mut calls, mem, car, esp - MRR_BLOCK);
}
