//! The passenger's step (`CPassenger::Step`, 0x523160) with the two steps it calls, the spring (`E45PSmalls::M29E0`)
//! and the pull (`E45PSmalls::M2BC0`); the step's walk (`E43PairWalk::MB560`) runs through the entities' op.

use crate::mem::Mem;
use crate::physics_core::layout::{self, passenger_ctor};
use crate::physics_core::store::CoreStore;

use super::WALKER;
use crate::step::entities::Op;
use crate::step::Host;

/// `CPassenger::Step` on the passenger at `passenger`, the car step's call, counted as a run. `store` is the car's
/// (the walk's offset is the car's acceleration estimate, its solid's words); the walk's point goes to `temp`.
pub(crate) fn step<S: CoreStore>(host: &dyn Host, store: &mut S, mem: &Mem, passenger: u32, dt: f32, temp: u32) {
    host.ran_direct();
    let mut calls = StepCalls { mem: mem.clone(), host, temp };
    layout::passenger_step(store, &mut calls, passenger, dt)
        .expect("the physics object's gravity pointer is the original's sentinel (its read is address 0)");
}

/// The step's calls: the walk's point is written to a temporary the walk reads through its pointer.
struct StepCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    temp: u32,
}

impl passenger_ctor::StepHost for StepCalls<'_> {
    fn walk(&mut self, point: [f32; 3], host: u32, out: u32) {
        for (k, value) in point.into_iter().enumerate() {
            self.mem.set_f32(self.temp + 4 * k as u32, value);
        }
        // Lane 3 is not written: the original's holds what its stack held (the walk carries it to car `+0x8ec`).
        self.mem.set_u32(self.temp + 12, crate::step::RESIDUE);
        let walker = self.mem.u32(WALKER);
        crate::step::entities::op(self.host, 0, walker, Op::Mb560 { a: self.temp, b: host, c: out });
    }

    fn spring(&mut self, this: u32, dt: f32) {
        self.host.ran_direct();
        passenger_ctor::spring(&mut self.mem, this, dt);
    }

    fn pull(&mut self, this: u32, dt: f32) -> u32 {
        self.host.ran_direct();
        layout::passenger_pull(&mut self.mem, this, dt)
    }
}

/// `CSolid`'s slot 24, the call `E43Vf5C` ends in.
pub(super) const SLOT_24: u32 = 0x60;
