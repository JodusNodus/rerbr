//! The brake walls (`CBrakeWall`, `E34WallVf`): queries, raycasts and the penetration emit.

use crate::collision::layout::wall_tree::{self as wall, RaycastCalls, WallEndsHost, WallQueryHost, WallSegmentHost};
use crate::collision::layout::{self, WallBoxFrame};
use crate::math::vec::Vec4;
use crate::mem::Mem;

use crate::step::entities::Op;
use crate::step::events::Event;
use crate::step::rigid_body::solid_word;
use crate::step::Host;

/// The original's call out of `E34WallVf::Raycast`: the penetration as a typed event.
struct WallRaycast<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

/// The penetration buffer's flags word.
const FLAGS_AT: u32 = 0x18;

impl RaycastCalls for WallRaycast<'_> {
    fn emit_penetration(&mut self, _this: u32, out: u32) {
        // An empty emit leaves nothing a later read sees (the guard goes 1 then 0, eax 0): counted only.
        self.host.ran_direct();
        if let Some(event) = Event::brake_wall(self.mem.u32(out + FLAGS_AT)) {
            self.host.event(event);
        }
    }
}

/// `CBrakeWallManager::RaycastEntry` (0x4e4960) on `manager` with `(point, out)` entered at `sp`.
pub(crate) fn raycast_entry_at(host: &dyn Host, mem: &mut Mem, sp: u32, manager: u32, point: u32, out: u32) -> u32 {
    let esp = crate::step::enter(host, sp);
    let xy = [point, point + 4].map(|at| solid_word(host, mem, at));
    let mut calls = WallRaycast { host, mem: mem.clone() };
    super::on_collision(host, mem, |s| layout::wall_probe(&mut calls, s, manager, xy, out, esp - 8))
}

/// The calls of `E34WallVf::VfCC`, holding its frame: each at the original's stack pointer, the corner it fetches and
/// the box it queries in the frame's slots.
struct WallCorners<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: WallBoxFrame,
}

impl WallQueryHost for WallCorners<'_> {
    fn frame(&mut self, wall: u32) -> u32 {
        let target = self.mem.u32(self.mem.u32(wall) + 0x30);
        crate::step::call_or_trivial(self.host, self.frame.frame_sp, target, wall, &[])
    }

    fn fetch_x(&mut self, matrix: u32, frame: u32) -> Vec4 {
        let f = self.frame;
        crate::step::entities::op(self.host, f.fetch_sp, matrix, Op::FetchX { out: f.corner, arg: frame });
        Vec4::load(&self.mem, f.corner)
    }

    fn query_box(&mut self, wall: u32, bounds: [f32; 4], collector: u32) -> u32 {
        let f = self.frame;
        for (at, value) in (f.bounds..).step_by(4).zip(bounds) {
            self.mem.set_f32(at, value);
        }
        crate::step::enter(self.host, f.query_sp);
        wall::query_box(&mut self.mem, wall, f.bounds, collector)
    }
}

/// `CBrakeWall::VfF0`'s call of the wall's slot 0xe8 (by kind), holding `VfF0`'s entry esp.
struct WallSlotE8<'a> {
    mem: Mem,
    host: &'a dyn Host,
    esp: u32,
}

impl WallSegmentHost for WallSlotE8<'_> {
    fn segment_hit(&mut self, wall: u32, a: u32, b: u32) -> Option<[Vec4; 4]> {
        let frame = ((self.esp - 4) & !0xF) - 0x4c;
        let out = frame + 0xc;
        crate::car_body::light::sub_block_init(&mut self.mem, frame + 0x2c);
        let hit =
            crate::step::entities::dispatch::box_test(self.host, &mut self.mem, wall, frame - 0x1c, a, b, 0, out, 1);
        (hit != 0).then(|| [0, 0x10, 0x20, 0x30].map(|k| Vec4::load(&self.mem, out + k)))
    }
}

/// `CBrakeWall::VfF0` on the wall entered at `entry` with its eight pointers.
pub(crate) fn wall_contact_at(host: &dyn Host, mem: &mut Mem, wall: u32, entry: u32, args: [u32; 8]) -> u32 {
    let mut calls = WallSlotE8 { mem: mem.clone(), host, esp: entry };
    layout::brake_wall_contact(&mut calls, mem, wall, args)
}

/// The fetches of `CBrakeWall::VfE8`, holding its entry esp: each end at the original's stack pointer, into the
/// frame's first slot, read back at once.
struct EndFetches<'a> {
    host: &'a dyn Host,
    mem: Mem,
    esp: u32,
}

impl WallEndsHost for EndFetches<'_> {
    fn fetch_x(&mut self, matrix: u32, worker: u32) -> Vec4 {
        let f = layout::wall_ends_frame(self.esp);
        crate::step::entities::op(self.host, f.fetch_sp, matrix, Op::FetchX { out: f.first, arg: worker });
        Vec4::load(&self.mem, f.first)
    }
}

/// `CBrakeWall::VfE8` on the wall entered at `entry` with `(a, b, c, out, flag)`.
pub(crate) fn wall_box_test_at(host: &dyn Host, mem: &mut Mem, wall: u32, entry: u32, args: [u32; 5]) -> u32 {
    let mut calls = EndFetches { host, mem: mem.clone(), esp: entry };
    super::on_collision(host, mem, |s| layout::wall_segment_hit(&mut calls, s, wall, args))
}

/// `E34WallVf::VfCC` (0x4e42f0) on `wall` entered at `entry` with `(a, b)`: 1 when the corners' box meets the wall's
/// leaves.
pub(crate) fn wall_overlaps_at(host: &dyn Host, mem: &mut Mem, wall: u32, entry: u32, a: u32, b: u32) -> u32 {
    let mut calls = WallCorners { mem: mem.clone(), host, frame: layout::wall_box_frame(entry) };
    super::on_collision(host, mem, |s| layout::query_wall_box(&mut calls, s, wall, a, b))
}
