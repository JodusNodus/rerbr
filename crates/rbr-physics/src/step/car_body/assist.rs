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

    fn emit_outside(&mut self, code: u32) {
        self.host.ran_direct();
        self.host.event(Event::OutsideAssistance { code });
    }

    fn reset_car(&mut self, car: u32) {
        crate::step::entities::dispatch::refile(self.host, &mut self.mem, 0, car);
    }

    fn apply_control(&mut self, car: u32, block: [u32; 9]) {
        // The seed port reads the block by address: stage its words in the scratch (past the brake-wall buffer).
        let at = self.scratch + SEED_AT;
        for (k, word) in block.iter().enumerate() {
            self.mem.set_u32(at + 4 * k as u32, *word);
        }
        super::seed::update_seed_at(self.host, &mut self.mem, 0, car, at);
    }

    /// On the held car `SetDirty`'s one write, the cell header's dirty word (a header stays on the image), here
    /// ([`Host::ran_direct`]).
    fn set_dirty(&mut self, state: u32) {
        self.host.ran_direct();
        ntweak::set_dirty(&mut self.mem, state);
    }
}

/// The calls `E34_RetireA` makes: the retire emit with its code, and `Assist8DF0` on the car.
impl RetireCalls for Car<'_> {
    fn emit_retire(&mut self, code: u32) {
        self.host.ran_direct();
        self.host.event(Event::Retire { code });
    }

    fn assist(&mut self, car: u32, a: u32, b: u32, c: u32) {
        assist_at(self.host, &mut self.mem, car, [a, b, c]);
    }
}

/// Where the staged seed block goes in [`Car`]'s scratch: past the brake-wall buffer (`step.rs`'s `BUF`).
const SEED_AT: u32 = 0xa0;

/// `CCar::Assist8DF0` (0x4e8df0, thiscall `(a, b, c)`) on `car`: the outside-assistance worker
/// (`layout::outside_assistance`), on the car's typed view.
pub(crate) fn assist_at(host: &dyn Host, mem: &mut Mem, car: u32, words: [u32; 3]) {
    let esp = enter(host, 0);
    let frame = Frame::new(host, esp);
    let mut calls = car_calls_at(&frame, mem, esp);
    let [a, b, c] = words;
    super::on_car_in(&frame, mem, |m| car::layout::outside_assistance(&mut calls, m, car, a, b, c));
}

/// `CCar::Vf158x` (0x4e5ee0, slot 86): the car's slot 0 then the tail-call into `CSolid::E43Vf158`.
pub(crate) fn vf158x_at(host: &dyn Host, mem: &mut Mem, car: u32) -> u32 {
    host.ran_direct();
    struct Calls<'a>(&'a dyn Host);
    impl car::layout::CarSoftenCalls for Calls<'_> {
        fn entity_name(&mut self, mem: &Mem, _target: u32, car: u32) {
            crate::step::entities::dispatch::name(self.0, mem, car);
        }

        fn solid_soften(&mut self, mem: &mut Mem, car: u32) -> u32 {
            crate::step::rigid_body::e43vf158_at(self.0, mem, 0, car)
        }
    }
    let mut calls = Calls(host);
    car::layout::car_soften(&mut calls, mem, car)
}

/// `E34_RetireA` (0x4e8fa0) on `car`: the retire announcer (`layout::retire_announce`).
pub(crate) fn retire_a_at(host: &dyn Host, mem: &mut Mem, car: u32) {
    let esp = enter(host, 0);
    let mut calls = car_calls_at(host, mem, esp);
    car::layout::retire_announce(&mut calls, mem, car);
}
