//! `CBody`'s views and calls: the body, its state, the constructors, the grid selection and the hit-record frames
//! of its slots.

use crate::mem::Mem;

use super::body_hosts::BodyResetHost;
use super::body_slots;
use super::state::{
    StateHost, BODY_SCRATCH_VTABLE, BODY_STATE_VTABLE, REAL_NAME, REAL_VTABLE, STATE_OWNER, STATE_REAL,
};
use super::vec_ops::Vec4Pair;
pub use crate::physics_core::layout::vtable_target as vtable_slot;

/// CBody's vtable, which CBody::CBody (0x4e3460) stores at the body's first word.
const BODY_VTABLE: u32 = 0x737c9c;

/// The xyz sentinels that CState::Unk44 writes to the state's bounds, an empty box: the lower corner about +1e6
/// (`0x4974_23fe`), the upper about -1e6 (`0xc974_23fe`).
const EMPTY_BOUNDS_LOWER: u32 = 0x4974_23fe;
const EMPTY_BOUNDS_UPPER: u32 = 0xc974_23fe;

/// The `CBody` members `Body` reads (`collision/README.md` (git 9c28c0b8)): the grid pointer that `CBody::Vf44` stores,
/// and the bounds.
pub(in crate::collision) const BODY_GRID: u32 = 0x64;
const BODY_LOWER: u32 = 0x80;
const BODY_UPPER: u32 = 0x90;

/// A CBody view. The game stores its collision grid and state bounds separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body {
    base: u32,
}

impl Body {
    pub const fn new(base: u32) -> Self {
        Self { base }
    }

    pub fn state(self) -> u32 {
        self.base + 0x70
    }

    pub fn grid(self, mem: &Mem) -> u32 {
        mem.u32(self.base + BODY_GRID)
    }

    pub fn set_grid(self, mem: &mut Mem, grid: u32) {
        mem.set_u32(self.base + BODY_GRID, grid);
    }

    /// The CState bounds at CBody+0x80 and CBody+0x90.
    pub fn bounds(self, mem: &Mem) -> Vec4Pair {
        Vec4Pair::load(mem, self.base + BODY_LOWER)
    }

    /// Where the bounds are: CBody+0x80 (lower) and CBody+0x90 (upper).
    pub fn bounds_at(self) -> (u32, u32) {
        (self.base + BODY_LOWER, self.base + BODY_UPPER)
    }
}

/// CBody::Vf40 (0x4e1120) (name ours): the reset of the body's state (`reset_bounds`), then CEntity's base walk. Both
/// are host calls.
pub fn reset_body(host: &mut impl BodyResetHost, body: u32) -> u32 {
    let _ = host.reset_state(Body::new(body).state());
    host.reset_entity(body)
}

/// CBody::CState::Unk44 (0x4e33e0) (name ours): empties the state's bounds (the xyz sentinels in the lower and upper
/// corners at `state + 0x10` and `state + 0x20`), then the owner's slot-12 transform (host), and the grid's bound sync
/// (host) when the owner has a grid.
pub fn reset_bounds(host: &mut impl StateHost, mem: &mut Mem, state: u32) -> u32 {
    let lower = state + 0x10;
    let upper = state + 0x20;
    host.reset_bounds_words(mem, lower, upper, EMPTY_BOUNDS_LOWER, EMPTY_BOUNDS_UPPER);

    let owner = host.state_owner(mem, state);
    let transform = host.owner_transform(owner);
    let grid = host.owner_grid(mem, owner);
    if grid == 0 {
        transform
    } else {
        host.sync_grid(grid, transform, lower, upper)
    }
}

/// CBody::CState::CState (0x4e1070): the state's name, its owner (`body`, when `body`'s flags have bit 2), and the
/// embedded default CReal.
pub fn state_ctor(mem: &mut Mem, state: u32, body: u32, name: u32) -> u32 {
    mem.set_u32(state + 4, name);
    mem.set_u32(state + 8, 0);
    mem.set_u32(state, BODY_STATE_VTABLE);

    mem.set_u32(state + STATE_REAL, REAL_VTABLE);
    mem.set_u32(state + STATE_REAL + 4, REAL_NAME);
    mem.set_u32(state + STATE_REAL + 8, 0);
    mem.set_u32(state + STATE_REAL + 12, 0);

    let owner = if body != 0 && mem.u32(body + 0x60) & 2 != 0 { body } else { 0 };
    mem.set_u32(state + STATE_OWNER, owner);
    state
}

/// Calls outside CBody::CBody (0x4e3460): the E43 base constructor, which the body's flags reach with bit 2 set.
pub trait CtorHost {
    fn entity_ctor(&mut self, mem: &mut Mem, body: u32, definition: u32, frame: u32, parent: u32, flags: u32) -> u32;
}

/// CBody::CBody (0x4e3460): the E43 base constructor (host) with bit 2 set in the flags, then the state, the scratch
/// vtable, and a cleared grid.
pub fn ctor(
    host: &mut impl CtorHost,
    mem: &mut Mem,
    body: u32,
    definition: u32,
    frame: u32,
    parent: u32,
    flags: u32,
) -> u32 {
    let _ = host.entity_ctor(mem, body, definition, frame, parent, flags | 2);
    let name = if definition == 0 { 0 } else { mem.u32(definition + 4) };
    state_ctor(mem, Body::new(body).state(), body, name);
    mem.set_u32(body, BODY_VTABLE);
    mem.set_u32(body + 0xc0, BODY_SCRATCH_VTABLE);
    Body::new(body).set_grid(mem, 0);
    body
}

pub use crate::collision::body::{aabb_pretest, body_grid_active, body_has_grid};

/// The frame of CBody::VfD8 (`body_slots::record_edge_hits`) below its entry stack pointer `esp`, 16-byte aligned: the
/// aux matrix's placement, above the record (at `base - 0x80`, a value) and the callees (the host places them 0x1000
/// below `esp`).
pub fn record_edge_hits_frame(esp: u32) -> body_slots::EdgeHitsFrame {
    let base = esp & !0xf;
    body_slots::EdgeHitsFrame { aux: base - 0x40 }
}

/// The grid's flag bytes (+0x688, +0x689) of the body's grid, read and cleared (CBody::VfE8's hit path).
pub fn take_grid_flags(mem: &mut Mem, body: u32) -> (u32, u32) {
    let grid = Body::new(body).grid(mem);
    let flags = (u32::from(mem.u8(grid + 0x688)), u32::from(mem.u8(grid + 0x689)));
    mem.set_u8(grid + 0x688, 0);
    mem.set_u8(grid + 0x689, 0);
    flags
}

/// The frame of CBody::VfF4 (`body_slots::box_edge_hit`) below its entry stack pointer `esp`: the two box temporaries,
/// above the callees (which run below `box_edge_hit_sp`).
pub fn box_edge_hit_frame<E>(esp: u32, [first, second]: [E; 2]) -> body_slots::BoxEdgeHitFrame<E> {
    let base = (esp - 4) & !0xf;
    body_slots::BoxEdgeHitFrame { first, second, from: base - 0x10, to: base - 0x20 }
}

/// The stack pointer below CBody::VfF4's saved registers (`esi`, `edi`, `ebx`) for the entry stack pointer `esp`: the
/// callees' return slots are below it (FetchX at -12, EdgeEdge at -0x1c, ComposeA and ComposeB at -0x10).
pub fn box_edge_hit_sp(esp: u32) -> u32 {
    ((esp - 4) & !0xf) - 0x30
}

/// The grid's edge count (+0x68d) of the body's grid (+0x64), which CBody::VfD8 walks.
pub fn grid_edge_count(mem: &Mem, body: u32) -> u32 {
    let grid = Body::new(body).grid(mem);
    u32::from(mem.u8(grid + 0x68d))
}
