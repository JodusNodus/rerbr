//! The passenger's step (`CPassenger::Step`, 0x523160) with the two steps it calls, the spring (`E45PSmalls::M29E0`)
//! and the pull (`E45PSmalls::M2BC0`); the step's walk (`E43PairWalk::MB560`) runs through the entities' op.

use crate::mem::Mem;
use crate::physics_core::layout::{self, passenger_ctor};
use crate::physics_core::store::CoreStore;

use crate::math::vec::Vec4;
use crate::step::Host;

/// `CPassenger::Step` on the passenger at `passenger`, the car step's call, counted as a run. `store` is the car's
/// (the walk's offset is the car's acceleration estimate, its solid's words); the walk's point is a value.
pub(crate) fn step<S: CoreStore>(host: &dyn Host, store: &mut S, mem: &Mem, passenger: u32, dt: f32) {
    host.ran_direct();
    let mut calls = StepCalls { mem: mem.clone(), host };
    layout::passenger_step(store, &mut calls, passenger, dt)
        .expect("the physics object's gravity pointer is the original's sentinel (its read is address 0)");
}

/// The step's calls.
struct StepCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl passenger_ctor::StepHost for StepCalls<'_> {
    fn walk(&mut self, point: [f32; 3], host: u32, out: u32) {
        // Lane 3 is RESIDUE: the original's holds what its stack held (the walk carries it to car `+0x8ec`).
        let row = Vec4 { x: point[0], y: point[1], z: point[2], w: f32::from_bits(crate::step::RESIDUE) };
        let walker = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
        let done = crate::step::entities::mb560(self.host, &mut self.mem, walker, row, host, out);
        // The walk's out row is the passenger's velocity, the car state's words.
        let own = &self.host.typed().car.own;
        for (k, lane) in [done.x, done.y, done.z, done.w].into_iter().enumerate() {
            assert!(
                own.set_address_word(out + 4 * k as u32, lane.to_bits()),
                "the walk's out row is the held passenger's"
            );
        }
    }

    fn spring(&mut self, this: u32, dt: f32) {
        self.host.ran_direct();
        crate::step::car_body::on_car_in(self.host, &mut self.mem, |s| passenger_ctor::spring(s, this, dt));
    }

    fn pull(&mut self, this: u32, dt: f32) -> u32 {
        self.host.ran_direct();
        crate::step::car_body::on_car_in(self.host, &mut self.mem, |s| layout::passenger_pull(s, this, dt))
    }
}
