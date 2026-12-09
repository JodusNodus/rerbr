//! The driver assists and the retire paths (`crate::car_body::assist`).

use crate::car_body::assist::{AssistCalls, RetireCalls};
use crate::car_body::probe::ProbeCalls;
use crate::car_body::{self as car};
use crate::mem::Mem;
use crate::ntweak;

use super::car_calls::{car_calls_at, Car};
use super::Frame;
use crate::step::enter;
use crate::step::events::Event;
use crate::step::Host;

/// The calls `Assist8DF0` makes out of its own body (`assist.rs`): the lane test, the outside emit with its code word in
/// scratch, S158 through the car's vtable, `UpdateSeed` on the seed block, and the state's `SetDirty`.
impl AssistCalls for Car<'_> {
    fn lane_test(&mut self, car: u32) -> u32 {
        // `CCar::Test7910` (0x4e7910) on the car.
        self.host.ran_direct();
        let mut calls = Car { mem: self.mem.clone(), host: self.host, scratch: self.scratch };
        let image = self.mem.clone();
        crate::stage::layout::on_stage(&self.host.typed(), &image, |line| {
            super::on_car_in(self.host, &mut self.mem, |m| {
                car::layout::lane_test(m, line, car, |v| ProbeCalls::to_world(&mut calls, car, v))
            })
        })
        .expect("LerpAt's count check (the original traps past the count)")
    }

    fn emit_outside(&mut self, code_at: u32) {
        self.host.ran_direct();
        self.host.event(Event::OutsideAssistance { code: self.mem.u32(code_at) });
    }

    fn reset_car(&mut self, car: u32) {
        let target = self.mem.u32(self.mem.u32(car) + 0x158);
        if target == 0x4e5ee0 {
            vf158x_at(self.host, &mut self.mem, 0, car);
            return;
        }
        self.slot(car, 0x158, &[]);
    }

    fn apply_control(&mut self, car: u32, block: u32) {
        // The block's words +0 and +0x1c are not written.
        crate::step::fill_residue(&mut self.mem, block, 1);
        crate::step::fill_residue(&mut self.mem, block + 0x1c, 1);
        super::seed::update_seed_at(self.host, &mut self.mem, 0, car, block);
    }

    /// On the held car `SetDirty`'s one write, the cell header's dirty word (a header stays on the image), here
    /// ([`Host::ran_direct`]).
    fn set_dirty(&mut self, state: u32) {
        self.host.ran_direct();
        ntweak::set_dirty(&mut self.mem, state);
    }
}

/// The calls `E34_RetireA` makes: the retire emit with its code word's address, and `Assist8DF0` on the car.
impl RetireCalls for Car<'_> {
    fn emit_retire(&mut self, code_at: u32) {
        self.host.ran_direct();
        self.host.event(Event::Retire { code: self.mem.u32(code_at) });
    }

    fn assist(&mut self, car: u32, a: u32, b: u32, c: u32) {
        assist_at(self.host, &mut self.mem, 0, car, [a, b, c]);
    }
}

/// `CCar::Assist8DF0` (0x4e8df0, thiscall `(a, b, c)`) on `car`, as the host's call at `sp`: the outside-assistance worker
/// (`layout::outside_assistance`).
pub(crate) fn assist_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32, words: [u32; 3]) {
    let esp = enter(host, sp);
    let frame = Frame::new(host, esp);
    let mut calls = car_calls_at(&frame, mem, esp);
    let [a, b, c] = words;
    super::on_car_in(&frame, mem, |m| car::layout::outside_assistance(&mut calls, m, car, esp, a, b, c));
}

/// `CCar::Vf158x` (0x4e5ee0, slot 86): the car's slot 0 then the tail-call into `CSolid::E43Vf158`.
pub(super) fn vf158x_at(host: &dyn Host, mem: &mut Mem, sp: u32, car: u32) -> u32 {
    let esp = enter(host, sp);
    struct Calls<'a> {
        host: &'a dyn Host,
        entry: u32,
    }
    impl car::layout::CarSoftenCalls for Calls<'_> {
        fn entity_name(&mut self, mem: &Mem, target: u32, car: u32) {
            if target == 0x519950 {
                crate::step::physics_core::entity_vf00_at(self.host, mem, car);
            } else {
                self.host.call_at(self.entry - 8, target, car, &[]);
            }
        }

        fn solid_soften(&mut self, mem: &mut Mem, car: u32) -> u32 {
            crate::step::rigid_body::e43vf158_at(self.host, mem, self.entry, car)
        }
    }
    let mut calls = Calls { host, entry: esp };
    car::layout::car_soften(&mut calls, mem, car)
}

/// `E34_RetireA` (0x4e8fa0) on `car`: the retire announcer (`layout::retire_announce`).
pub(crate) fn retire_a_at(host: &dyn Host, mem: &mut Mem, car: u32) {
    let esp = enter(host, 0);
    let mut calls = car_calls_at(host, mem, esp);
    car::layout::retire_announce(&mut calls, mem, car, esp);
}
