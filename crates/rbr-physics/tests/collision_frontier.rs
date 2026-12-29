//! The collision sequences the detectors reach (`E37GridOps::M6610` 0x4f6610, `E34WallVf::VfCC` 0x4e42f0, the solver's
//! fraction 0x4fc500, `E33Vec4::MinMaxA` 0x4e0ae0) against a scripted host and hand-built memory, every branch.

use crate::common;

use rbr_physics::collision::brake_wall::{box_too_wide, corners_box};
use rbr_physics::collision::cells::{half_extent, point_bounds};
use rbr_physics::collision::contact_solver::earlier_fraction;
use rbr_physics::collision::grid_copy::ContactEnd;
use rbr_physics::collision::layout;
use rbr_physics::collision::layout::wall_tree::WallQueryHost;
use rbr_physics::math::vec::Vec4;
use rbr_physics::mem::Mem;

const GRID: u32 = 0x0100_0000;

fn block(mem: &mut Mem, at: u32, len: u32) {
    mem.map(at, &vec![0; len as usize]);
}

fn v(x: f32, y: f32, z: f32, w: f32) -> Vec4 {
    Vec4 { x, y, z, w }
}

/// The calls a scripted host saw: (name, arguments). The entry sps the port used to pass are gone: the real
/// implementations hold the entry esp and place each call where it was (the release gate pins the addresses).
type Log = Vec<(&'static str, Vec<u32>)>;

#[test]
fn bounds_and_half_extent_follow_minps_maxps() {
    let nan = f32::NAN;
    let (lo, hi) = point_bounds([v(nan, 1.0, 0.0, 0.0), v(2.0, nan, -0.0, 0.0)]);
    // An unordered lane takes the later point's value, as minps and maxps take their second operand.
    assert_eq!((lo.x, hi.x), (2.0, 2.0));
    assert!(lo.y.is_nan() && hi.y.is_nan());
    assert_eq!(lo.z.to_bits(), (-0.0f32).to_bits());
    let half = half_extent(v(-1.0, 0.0, 2.0, 9.0), v(3.0, 1.0, 2.0, -9.0), 5.0);
    assert_eq!(half, v(2.0, 0.5, 0.0, 2.5));
}

/// The wall's calls: its frame is `0xf`, each fetch answers the next corner's x and y, the query answers `hits` and
/// keeps the box it was asked.
struct Wall {
    corners: Vec<[f32; 2]>,
    hits: u32,
    bounds: [f32; 4],
    log: Log,
}

impl WallQueryHost for Wall {
    fn frame(&mut self, wall: u32) -> u32 {
        self.log.push(("30", vec![wall]));
        0xf
    }
    fn fetch_x(&mut self, corner: ContactEnd, frame: u32) -> Vec4 {
        self.log.push(("fetch", vec![corner.node, frame]));
        let [x, y] = self.corners.remove(0);
        v(x, y, 0.0, 0.0)
    }
    fn query_box(&mut self, wall: u32, bounds: [f32; 4], collector: u32) -> u32 {
        self.log.push(("query", vec![wall, collector]));
        self.bounds = bounds;
        self.hits
    }
}

fn query_wall_box(corners: Vec<[f32; 2]>, hits: u32) -> (u32, Log, [f32; 4]) {
    let mut mem = common::shared_mem();
    let mut host = Wall { corners, hits, bounds: [0.0; 4], log: Vec::new() };
    let eax = layout::query_wall_box(
        &mut host,
        &mut mem,
        GRID,
        ContactEnd { point: v(0.0, 0.0, 0.0, 0.0), node: 0xa },
        ContactEnd { point: v(0.0, 0.0, 0.0, 0.0), node: 0xb },
    );
    (eax, host.log, host.bounds)
}

#[test]
fn wall_vf_cc_queries_the_corners_box() {
    let (eax, log, bounds) = query_wall_box(vec![[1.0, 2.0], [5.0, -2.0]], 7);
    assert_eq!(eax, 1);
    assert_eq!(bounds, [3.0, 0.0, 2.0, -2.0]);
    assert_eq!(
        log,
        vec![
            ("30", vec![GRID]),
            ("fetch", vec![0xa, 0xf]),
            ("30", vec![GRID]),
            ("fetch", vec![0xb, 0xf]),
            ("query", vec![GRID, GRID + 0x7c]),
        ]
    );
    assert_eq!(query_wall_box(vec![[1.0, 2.0], [5.0, -2.0]], 0).0, 0);
}

#[test]
fn wall_vf_cc_does_not_query_a_wide_box() {
    let (eax, log, _) = query_wall_box(vec![[0.0, 0.0], [20.5, 0.0]], 7);
    assert_eq!(eax, 0);
    assert_eq!(log.len(), 4);
    let (eax, log, _) = query_wall_box(vec![[0.0, 0.0], [0.0, -30.0]], 7);
    assert_eq!((eax, log.len()), (1, 5));
    assert!(!box_too_wide(f32::NAN, 10.0));
    assert!(box_too_wide(10.000001, 0.0));
    assert_eq!(corners_box([1.0, 1.0], [3.0, 5.0]), [2.0, 3.0, 1.0, 2.0]);
}

#[test]
fn earlier_fraction_keeps_the_fraction_unless_it_is_above() {
    assert_eq!(earlier_fraction(2.0, 0.5), 0.5);
    assert_eq!(earlier_fraction(0.5, 0.75), 0.5);
    assert_eq!(earlier_fraction(0.5, f32::NAN), 0.5);
    assert!(earlier_fraction(f32::NAN, 0.5).is_nan());
}

/// The solver at `SOLVER` with its event list (+4 head, +8 tail, +0xc count) and the events at `EVENTS`, 0x100 apart:
/// their link (+0xc next, +0x10 previous, +0x14 the list) and flags (+0xe4), with `CCollisionEvent`'s vtable (slot 0x1c
/// `Vf1Cx`).
const SOLVER: u32 = 0x0120_0000;
const EVENTS: u32 = 0x0130_0000;
const EVENT_VTABLE: u32 = 0x0140_0000;

fn solver(fractions: &[(f32, u32)]) -> Mem {
    let mut mem = Mem::new();
    block(&mut mem, SOLVER, 0x20);
    block(&mut mem, EVENTS, 0x100 * fractions.len() as u32 + 0x100);
    block(&mut mem, EVENT_VTABLE, 0x20);
    block(&mut mem, 0x008e_f7e0, 0x20);
    mem.set_u32(EVENT_VTABLE + 0x1c, 0x004f_52f0);
    rbr_physics::exe_view::synthetic(EVENT_VTABLE + 0x1c, 0x004f_52f0);
    let n = fractions.len() as u32;
    for (k, &(t, flags)) in fractions.iter().enumerate() {
        let e = EVENTS + 0x100 * k as u32;
        mem.set_u32(e, EVENT_VTABLE);
        mem.set_f32(e + 0x94, t);
        mem.set_u32(e + 0xe4, flags);
        mem.set_u32(e + 0xc, if (k as u32) + 1 < n { e + 0x100 } else { 0 });
        mem.set_u32(e + 0x10, if k > 0 { e - 0x100 } else { 0 });
        mem.set_u32(e + 0x14, SOLVER + 4);
    }
    if n > 0 {
        mem.set_u32(SOLVER + 4, EVENTS);
        mem.set_u32(SOLVER + 8, EVENTS + 0x100 * (n - 1));
        mem.set_u32(SOLVER + 0xc, n);
    }
    mem
}

#[test]
fn solver_fraction_is_the_earliest_event_from_two() {
    assert_eq!(layout::min_contact_time(&mut solver(&[]), SOLVER), Some(2.0));
    let mut mem = solver(&[(0.75, 0), (0.25, 0), (f32::NAN, 0), (3.0, 0)]);
    assert_eq!(layout::min_contact_time(&mut mem, SOLVER), Some(0.25));
    assert_eq!(mem.u32(SOLVER + 0xc), 4);
}

#[test]
fn solver_fraction_releases_flagged_events() {
    let mut mem = solver(&[(0.75, 0), (0.25, 0x2000), (0.5, 0)]);
    assert_eq!(layout::min_contact_time(&mut mem, SOLVER), Some(0.5));
    assert_eq!(mem.u32(SOLVER + 0xc), 2);
    assert_eq!(mem.u32(EVENTS + 0xc), EVENTS + 0x200);
    assert_eq!(mem.u32(EVENTS + 0x210), EVENTS);
}

#[test]
fn solver_fraction_declines_an_unknown_release() {
    let mut mem = solver(&[(0.75, 0x4000)]);
    mem.set_u32(EVENT_VTABLE + 0x1c, 0x0040_0000);
    rbr_physics::exe_view::synthetic(EVENT_VTABLE + 0x1c, 0x0040_0000);
    assert_eq!(layout::min_contact_time(&mut mem, SOLVER), None);
    assert_eq!(mem.u32(SOLVER + 0xc), 1);
}
