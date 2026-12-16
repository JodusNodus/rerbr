//! `CCarBody::CState::Vf44x` (`car_body::layout::reset_body_grid`) against a recording of the state's calls: the order, the
//! bounds and the null owner. The asm decides (see `car_body/state.rs`).

use rbr_physics::car_body::body_grid::{GridCalls, BOUND};
use rbr_physics::car_body::layout::reset_body_grid;
use rbr_physics::math::vec::Vec4;
use rbr_physics::mem::Mem;

#[derive(Debug, PartialEq)]
enum Call {
    Grid(u32),
    Clear(u32, u32),
    Copy(u32, [u32; 4]),
}

#[derive(Default)]
struct Record(Vec<Call>);

impl GridCalls for Record {
    fn grid(&mut self, owner: u32) -> u32 {
        self.0.push(Call::Grid(owner));
        0x3000
    }

    fn clear_grid(&mut self, owner: u32, grid: u32) -> Option<[Vec4; 2]> {
        self.0.push(Call::Clear(owner, grid));
        None
    }

    fn copy_from(&mut self, dst: u32, value: Vec4) -> u32 {
        self.0.push(Call::Copy(dst, [value.x, value.y, value.z, value.w].map(f32::to_bits)));
        dst
    }
}

#[test]
fn vf44x_calls_in_the_original_order() {
    let state = 0x1000;
    let mut mem = Mem::new();
    mem.set_u32(state + 0x40, 0x2000);
    let mut calls = Record::default();
    let eax = reset_body_grid(&mut calls, &mut mem, state);
    assert_eq!(eax, Some(state + 0x30));
    // Without edges the bounds stay: plus and minus, lane w the residue (0).
    let (plus, minus) = (BOUND.to_bits(), (-BOUND).to_bits());
    assert_eq!(
        calls.0,
        vec![
            Call::Grid(0x2000),
            Call::Clear(0x2000, 0x3000),
            Call::Copy(state + 0x20, [plus, plus, plus, 0]),
            Call::Copy(state + 0x30, [minus, minus, minus, 0]),
        ]
    );
    assert_eq!(mem.u32(state + 0x1c), 1);
}

#[test]
fn vf44x_without_an_owner_writes_nothing() {
    let state = 0x1000;
    let mut mem = Mem::new();
    mem.set_u32(state + 0x40, 0);
    mem.set_u32(state + 0x1c, 0);
    let mut calls = Record::default();
    assert_eq!(reset_body_grid(&mut calls, &mut mem, state), None);
    assert!(calls.0.is_empty());
    assert_eq!(mem.u32(state + 0x1c), 0);
}
