//! The detector group (`physics_core::detectors` and its `layout` sequences) against a scripted host: the calls each
//! detector makes, in order, with their values (0x5242c0, 0x524480, 0x5257e0, 0x525a20, 0x525bd0, 0x526ad0, 0x526cc0,
//! 0x526d20), and the pure parts.

use rbr_physics::collision::grid_copy::{FramedGrid, GridCopy};
use rbr_physics::collision::layout::CollisionView;
use rbr_physics::math::vec::{Vec3, Vec4};
use rbr_physics::mem::Mem;
use rbr_physics::physics_core::detect::Xy;
use rbr_physics::physics_core::detectors::{fraction_overshoots, probe_box, step_fraction};
use rbr_physics::physics_core::layout::detector_hosts::{
    CollideHost, CollisionRunHost, EntityGates, Giant, GiantHost, KernelHost, L1Coll, L1CollHost, L1Pen, L1PenHost,
    L2Coll, L2CollHost, L2Held, L2Pen, L2PenHost, PenCheckHost,
};
use rbr_physics::physics_core::layout::typed::CoreView;
use rbr_physics::physics_core::layout::PhysicsDef;
use rbr_physics::physics_core::layout::{self, KernelArgs};
use rbr_physics::store::defs::{DefBlocks, Defs, Held};
use std::sync::Arc;

/// Logs every call as (name, entry sp, arguments); answers the slot 0x118 with `grid`, the gates and the overlap with
/// 1, and the solver's fraction with `fraction`.
struct Script {
    log: Vec<(&'static str, Option<u32>, Vec<u32>)>,
    grid: u32,
    fraction: f64,
    d0_answer: u32,
    cells_out: [u32; 4],
    /// Whether the scripted grid has its disabling word set.
    disabled: bool,
}

/// A grid carrying `tag`, to tell the scripted grids apart.
fn marked(tag: u8) -> GridCopy {
    GridCopy { tag, ..GridCopy::empty() }
}

/// The box the scripted entity answers.
const BOX: (Vec4, Vec4) = (Vec4 { x: -1.0, y: -1.0, z: -1.0, w: 0.0 }, Vec4 { x: 1.0, y: 1.0, z: 1.0, w: 0.0 });

fn bits(vectors: &[Vec4]) -> Vec<u32> {
    vectors.iter().flat_map(|v| [v.x, v.y, v.z, v.w].map(f32::to_bits)).collect()
}

impl Script {
    fn new(grid: u32) -> Self {
        Script { log: Vec::new(), grid, fraction: 0.5, d0_answer: 0, cells_out: [0; 4], disabled: false }
    }

    /// `sp` is `None` for the calls that take no entry stack pointer.
    fn call(&mut self, name: &'static str, sp: Option<u32>, args: &[u32]) {
        self.log.push((name, sp, args.to_vec()));
    }

    fn names(&self) -> Vec<&'static str> {
        self.log.iter().map(|c| c.0).collect()
    }

    fn cells(&mut self, lo: Xy, hi: Xy) -> [u32; 4] {
        self.call("cells", None, &[lo.x, lo.y, hi.x, hi.y].map(f32::to_bits));
        self.cells_out
    }

    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4) {
        self.call("120", None, &[entity]);
        BOX
    }

    fn build_l2(&mut self, owner: u32, lo: Vec4, hi: Vec4, scale: u32, word: u32) -> L2Pen {
        let args = [vec![owner], bits(&[lo, hi]), vec![scale, word]].concat();
        self.call("ctor", None, &args);
        L2Pen { owner, lo: lo.xyz(), hi: hi.xyz(), word }
    }
}

impl EntityGates for Script {
    fn entity_grid(&mut self, entity: u32) -> u32 {
        self.call("118", None, &[entity]);
        self.grid
    }
    fn grid_disabled(&mut self, grid: u32) -> bool {
        grid != 0 && self.disabled
    }
    fn grid_active(&mut self, entity: u32) -> u32 {
        self.call("110", None, &[entity]);
        1
    }
    fn has_grid(&mut self, entity: u32) -> u32 {
        self.call("10c", None, &[entity]);
        1
    }
    fn child_gate(&mut self, entity: u32) -> u32 {
        self.call("80", None, &[entity]);
        0
    }
    fn exclusion_test(&mut self, entity: u32, other: u32) -> u32 {
        self.call("excl", None, &[entity, other]);
        1
    }
}

impl GiantHost for Script {
    fn boxes(&mut self, owner: u32, other: u32) -> (Vec4, Vec4, GridCopy) {
        self.call("boxes", None, &[owner, other]);
        (BOX.0, BOX.1, marked(0x40))
    }
    fn overlaps(&mut self, other: u32, lo: Vec4, hi: Vec4) -> u32 {
        let args = [vec![other], bits(&[lo, hi])].concat();
        self.call("overlaps", None, &args);
        1
    }
    fn pair_response(&mut self, owner: u32, other: u32, extra: u32, grid: &GridCopy) -> u32 {
        assert_eq!(grid.tag, 0x40);
        self.call("pair", None, &[owner, other, extra]);
        self.d0_answer
    }
    fn clear_grids(&mut self) {
        self.call("clear", None, &[]);
    }
}

impl L1PenHost for Script {
    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4) {
        Script::entity_box(self, entity)
    }
    fn build_l2(&mut self, owner: u32, lo: Vec4, hi: Vec4, scale: u32, word: u32) -> L2Pen {
        Script::build_l2(self, owner, lo, hi, scale, word)
    }
    fn cells(&mut self, lo: Xy, hi: Xy) -> [u32; 4] {
        Script::cells(self, lo, hi)
    }
    fn notify_cell(&mut self, cell: u32, l2: L2Pen) {
        self.call("notify", None, &[cell, l2.owner, l2.word]);
    }
    fn visit_giant(&mut self, giant: Giant, node: u32) {
        let args = [vec![giant.owner], bits(&[giant.lo, giant.hi]), vec![giant.scale, giant.word, node]].concat();
        self.call("giant", None, &args);
    }
    fn clear_grids(&mut self) {
        self.call("clear", None, &[]);
    }
}

impl L1CollHost for Script {
    fn fill_grids(&mut self, other: u32) -> [GridCopy; 2] {
        self.call("grids", None, &[other]);
        [marked(1), marked(2)]
    }
    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4) {
        Script::entity_box(self, entity)
    }
    fn cells(&mut self, lo: Xy, hi: Xy) -> [u32; 4] {
        Script::cells(self, lo, hi)
    }
    fn notify_cell(&mut self, cell: u32, l2: L2Coll, held: &L2Held) {
        assert_eq!([held.grids[0].tag, held.grids[1].tag], [1, 2]);
        self.call("notify", None, &[cell, l2.owner, l2.scale, l2.word]);
    }
    fn visit_l2(&mut self, node: u32, l2: L2Coll, held: &L2Held) {
        assert_eq!([held.grids[0].tag, held.grids[1].tag], [1, 2]);
        self.call("l2", None, &[node, l2.owner, l2.scale, l2.word]);
    }
    fn clear_grids(&mut self) {
        self.call("clear", None, &[]);
    }
}

impl L2PenHost for Script {
    fn entity_box(&mut self, entity: u32) -> (Vec4, Vec4) {
        Script::entity_box(self, entity)
    }
    fn owner_response(&mut self, owner: u32, other: u32, extra: u32) -> u32 {
        self.call("owner", None, &[owner, other, extra]);
        self.d0_answer
    }
    fn other_response(&mut self, owner: u32, other: u32, extra: u32) {
        self.call("other", None, &[owner, other, extra]);
    }
    fn clear_other_grid(&mut self) {
        self.call("clear other", None, &[]);
    }
    fn clear_owner_grid(&mut self) {
        self.call("clear owner", None, &[]);
    }
}

impl L2CollHost for Script {
    fn overlaps(&mut self, other: u32) -> u32 {
        self.call("ov", None, &[other]);
        1
    }
    fn owner_grids(&mut self, other: u32) -> [GridCopy; 2] {
        self.call("owner grids", None, &[other]);
        [marked(0xd), marked(0xb)]
    }
    fn other_grids(&mut self, owner: u32, other: u32) -> [GridCopy; 2] {
        self.call("other grids", None, &[owner, other]);
        [marked(0xa), marked(0xc)]
    }
    fn frames(&mut self, entity: u32) -> (u32, u32) {
        self.call("frames", None, &[entity]);
        (0x30, 0x34)
    }
    fn body_pair_response(&mut self, entity: u32, pairs: [FramedGrid<'_>; 2], rest: [u32; 3]) {
        let [a, c] = pairs;
        let args = [entity, u32::from(a.grid.tag), a.node, u32::from(c.grid.tag), c.node].into_iter();
        self.call("d4", None, &args.chain(rest).collect::<Vec<_>>());
    }
    fn clear_other_grids(&mut self) {
        self.call("clear other", None, &[]);
    }
    fn clear_owner_grids(&mut self) {
        self.call("clear owner", None, &[]);
    }
}

impl KernelHost for Script {
    fn cells(&mut self, lo: Xy, hi: Xy) -> [u32; 4] {
        Script::cells(self, lo, hi)
    }
    fn overlaps(&mut self, entity: u32, lo: Vec3, hi: Vec3) -> u32 {
        let lanes = [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z].map(f32::to_bits);
        self.call("ov", None, &[vec![entity], lanes.to_vec()].concat());
        1
    }
    fn record(&mut self, entity: u32) -> GridCopy {
        self.call("record", None, &[entity]);
        GridCopy::empty()
    }
}

impl PenCheckHost for Script {
    fn visit(&mut self, solver: u32, state: u32, node: u32) {
        self.call("visit", None, &[solver, state, node]);
    }
}

impl CollisionRunHost for Script {
    fn visit(&mut self, word: u32, solver: u32, node: u32) {
        self.call("visit", None, &[word, solver, node]);
    }
}

impl CollideHost for Script {
    fn run_collision_detectors(&mut self, physics: u32, word: u32) {
        self.call("6a70", None, &[physics, word]);
    }
    fn telemetry_events(&mut self, receiver: u32, events: u32) {
        self.call("t70", None, &[receiver, events]);
    }
    fn telemetry_after_solve(&mut self, receiver: u32) {
        self.call("t90", None, &[receiver]);
    }
    fn solver_sweep_events(&mut self, solver: u32) {
        self.call("sweep", None, &[solver]);
    }
    fn solver_fraction(&mut self, solver: u32) -> f64 {
        self.call("fraction", None, &[solver]);
        self.fraction
    }
    fn solver_hit_count(&mut self, solver: u32) -> u32 {
        self.call("hits", None, &[solver]);
        3
    }
    fn solver_pass(&mut self, solver: u32) {
        self.call("pass", None, &[solver]);
    }
    fn solver_post(&mut self, target: u32, solver: u32) {
        self.call("post", None, &[target, solver]);
    }
    fn advance_contact_bodies(&mut self, physics: u32, fraction: f32) {
        self.call("5640", None, &[physics, fraction.to_bits()]);
    }
    fn advance_contact_bodies_remainder(&mut self, physics: u32, window: f32) {
        self.call("5760", None, &[physics, window.to_bits()]);
    }
    fn init_pass(&mut self, sp: u32, node: u32) {
        self.call("48", Some(sp), &[node]);
    }
    fn post_contact(&mut self, node: u32) {
        self.call("54", None, &[node]);
    }
}

/// A zeroed block of `len` bytes at `at`.
fn block(mem: &mut Mem, at: u32, len: u32) {
    mem.map(at, &vec![0; len as usize]);
}

/// The physics object at `PHYSICS` with its state, scratch and def, one body on the state's +0x450 list, and the
/// stack below `ENTRY`. The body's phases need no vtable target.
const PHYSICS: u32 = 0x0100_0000;
const STATE: u32 = 0x0110_0000;
const SCRATCH: u32 = 0x0120_0000;
const DEF: u32 = 0x0130_0000;
const BODY: u32 = 0x0140_0000;
const SOLVER_VTABLE: u32 = 0x0142_0000;
const ENTRY: u32 = 0x0200_0ffc;

/// The step's held definitions of a synthetic image: the blocks, and the physics definition's tail words (the gravity and
/// the flags) read from `mem` at `keeper`.
fn held_defs(mem: &Mem, blocks: DefBlocks, keeper: u32) -> Defs {
    let word = |off: u32| mem.u32(keeper + off);
    let def = PhysicsDef {
        gravity: [0x160b0, 0x160b4, 0x160b8, 0x160bc].map(|off| f32::from_bits(word(off))),
        flags: word(0x160cc),
        debug_flags: word(0x160e0),
        max_time_step: f32::from_bits(word(0x1608c)),
        log_flags: word(0x160f4),
        ..PhysicsDef::default()
    };
    Defs { blocks: Arc::new(blocks), physics: Some(Held { at: keeper, def }), ..Defs::default() }
}

/// The physics definition's tail (its flag words) at `DEF`, held as a step holds it.
fn def_tail(mem: &Mem) -> DefBlocks {
    let mut blocks = DefBlocks::default();
    blocks.add(mem, DEF + 0x16080, 0x80, "physics def");
    blocks
}

fn world() -> Mem {
    let mut mem = Mem::new();
    block(&mut mem, ENTRY - 0x2000, 0x2010);
    block(&mut mem, PHYSICS, 0x100);
    block(&mut mem, STATE, 0x500);
    block(&mut mem, SCRATCH, 0x40);
    block(&mut mem, DEF, 0x16200);
    block(&mut mem, BODY, 0x100);
    block(&mut mem, SOLVER_VTABLE, 0x10);
    block(&mut mem, 0x0165_9b70, 4);
    block(&mut mem, 0x0089_3634, 4);
    block(&mut mem, 0x007c_bb00, 4);
    mem.set_u32(0x0165_9b70, PHYSICS);
    mem.set_u32(0x0089_3634, 0x0089_0000);
    mem.set_u32(0x007c_bb00, 0x007c_0000);
    mem.set_u32(PHYSICS + 0x20, STATE);
    mem.set_u32(PHYSICS + 0x24, DEF);
    mem.set_u32(PHYSICS + 0x28, SCRATCH);
    mem.set_u32(SCRATCH + 0x10, SOLVER_VTABLE);
    mem.set_u32(SCRATCH + 0x14, 0x0150_0000);
    mem.set_u32(SOLVER_VTABLE + 8, 0x004f_c0b0);
    rbr_physics::exe_view::synthetic(SOLVER_VTABLE + 8, 0x004f_c0b0);
    mem.set_u32(STATE + 0x450, BODY);
    mem
}

#[test]
fn step_fraction_clamps_and_keeps_nan() {
    assert_eq!(step_fraction(0.5, 0.0, 2.0), 0.5);
    assert_eq!(step_fraction(-0.25, 0.0, 2.0).to_bits(), 0);
    assert_eq!(step_fraction(1.05, 0.0, 2.0), 1.0);
    assert!(step_fraction(f32::NAN, 0.0, 2.0).is_nan());
    assert!(fraction_overshoots(f64::NAN));
    assert!(!fraction_overshoots(f64::from(1.1f32)));
}

#[test]
fn kernel_box_is_the_difference_and_the_sum() {
    let a = Vec3 { x: 1.0, y: 2.0, z: 3.0 };
    let b = Vec3 { x: 0.5, y: 0.25, z: 4.0 };
    let (lo, hi) = probe_box(a, b);
    assert_eq!((lo.x, lo.y, lo.z), (0.5, 1.75, -1.0));
    assert_eq!((hi.x, hi.y, hi.z), (1.5, 2.25, 7.0));
}

#[test]
fn pen_check_runs_the_l1_detector_on_each_body() {
    let mut mem = world();
    let mut host = Script::new(0);
    layout::penetration_check(&mut mem, &mut host, PHYSICS);
    assert_eq!(host.log, vec![("visit", None, vec![SCRATCH + 0x10, STATE, BODY])]);
}

#[test]
fn collide_work_steps_once_and_counts() {
    let mut mem = world();
    mem.set_u32(DEF + 0x160e0, 0x20000);
    mem.set_u32(PHYSICS + 0xc, 1);
    let mut host = Script::new(0);
    let blocks = held_defs(&mem, def_tail(&mem), DEF);
    let passes = layout::collide_window(
        &mut CoreView::new(&mut mem, None).with_defs(Some(&blocks)),
        &mut host,
        PHYSICS,
        2.0,
        ENTRY,
    );
    assert_eq!(passes, 1);
    assert_eq!([4, 8, 0xc, 0x14, 0x18].map(|k| mem.u32(PHYSICS + k)), [3, 3, 3, 1, 1]);
    assert_eq!(
        host.names(),
        ["6a70", "t70", "sweep", "fraction", "hits", "hits", "5640", "pass", "48", "5760", "t90", "post", "54", "48"]
    );
    assert_eq!(host.log[6].2, vec![PHYSICS, 0.5f32.to_bits()]);
    assert_eq!(host.log[8], ("48", Some(ENTRY - 0x34), vec![BODY]));
    assert_eq!(host.log[9].2, vec![PHYSICS, 2.0f32.to_bits()]);
    assert_eq!(host.log[12], ("54", None, vec![BODY]));
    assert_eq!(host.log[13], ("48", Some(ENTRY - 0x30), vec![BODY]));
}

#[test]
fn collide_work_ends_the_window_above_the_overshoot() {
    let mut mem = world();
    let mut host = Script::new(0);
    host.fraction = 1.5;
    let blocks = held_defs(&mem, def_tail(&mem), DEF);
    layout::collide_window(&mut CoreView::new(&mut mem, None).with_defs(Some(&blocks)), &mut host, PHYSICS, 2.0, ENTRY);
    assert_eq!(host.names(), ["6a70", "t70", "sweep", "fraction", "t90", "post", "54", "48"]);
}

#[test]
fn kernel_collects_the_entities_that_pass() {
    let mut mem = world();
    let (a, cell, node, grid) = (0x0300_0000, 0x0320_0000, 0x0320_0100, 0x0330_0000);
    block(&mut mem, a, 0x20);
    block(&mut mem, cell, 0x200);
    block(&mut mem, grid, 0x700);
    mem.set_u32(cell, node);
    mem.set_u32(node + 0xc, BODY);
    mem.set_u8(grid + 0x68d, 1);
    let mut host = Script::new(grid);
    host.cells_out = [cell, 0, 0, 0];
    let args = KernelArgs { center: Vec3::default(), half_size: Vec3::default(), mask: 8, excluded: 0 };
    let hits = layout::kernel_collect(&mut CollisionView::image(&mut mem), &mut host, args);
    assert_eq!(hits.iter().map(|h| h.entity).collect::<Vec<_>>(), [BODY]);
    assert_eq!(host.names(), ["cells", "118", "118", "ov", "record"]);
    assert_eq!(host.log[3], ("ov", None, vec![BODY, 0, 0, 0, 0, 0, 0]));
    assert_eq!(host.log[4], ("record", None, vec![BODY]));
}

#[test]
fn giant_detector_combines_the_box_and_responds() {
    let mut mem = world();
    let other = 0x0310_0000;
    let det = Giant { owner: BODY, lo: Vec4::default(), hi: Vec4::default(), scale: 0, word: 7 };
    let mut host = Script::new(0);
    layout::giant_penetration_detect(&mut CollisionView::image(&mut mem), &mut host, det, other);
    // No grid on the owner: the second gate ends it.
    assert_eq!(host.names(), ["118"]);
    let grid = 0x0330_0000;
    block(&mut mem, grid, 0x700);
    let mut host = Script::new(grid);
    layout::giant_penetration_detect(&mut CollisionView::image(&mut mem), &mut host, det, other);
    assert_eq!(host.names(), ["118", "118", "excl", "110", "boxes", "overlaps", "pair", "clear"]);
    let pair = host.log.iter().find(|c| c.0 == "pair").unwrap();
    assert_eq!(pair, &("pair", None, vec![BODY, other, 7]));
}

#[test]
fn l1_penetration_detector_builds_a_giant_detector_per_entity() {
    let mut mem = world();
    let (other, listed) = (0x0310_0000, 0x0320_0000);
    let det = L1Pen { scale: 1.0f32.to_bits(), solver: 9, state: STATE };
    block(&mut mem, listed, 0x20);
    mem.set_u32(STATE + 0x470, listed);
    let mut host = Script::new(0);
    host.cells_out = [0x0330_0000, 0, 0, 0];
    layout::l1_penetration_detect(&mut mem, &mut host, det, other);
    assert_eq!(host.names(), ["118", "10c", "120", "ctor", "cells", "notify", "giant", "clear"]);
    let on_box = [vec![other], bits(&[BOX.0, BOX.1]), vec![1.0f32.to_bits(), 9]].concat();
    assert_eq!(host.log[3], ("ctor", None, on_box.clone()));
    assert_eq!(host.log[5], ("notify", None, vec![0x0330_0000, other, 9]));
    assert_eq!(host.log[6], ("giant", None, [on_box, vec![listed]].concat()));
}

#[test]
fn l1_collision_detector_fills_an_l2_detector() {
    let mut mem = world();
    let other = 0x0310_0000;
    let det = L1Coll { word: 2.0f32.to_bits(), solver: 5 };
    let second = BODY + 0x80;
    mem.set_u32(STATE + 0x470, BODY);
    mem.set_u32(BODY + 0x10, second);
    mem.set_u8(BODY + 0x60, 0x40);
    let mut host = Script::new(0);
    layout::l1_collision_detect(&mut mem, &mut host, det, other);
    // The first wall has the skip flag: the L2 detector runs on the second only.
    assert_eq!(host.names(), ["118", "10c", "grids", "120", "cells", "l2", "clear"]);
    // The L2 detector: on `other`, with the L1 detector's word and solver.
    assert_eq!(host.log[5], ("l2", None, vec![second, other, 2.0f32.to_bits(), 5]));
}

#[test]
fn kernel_stops_at_eight() {
    let mut mem = world();
    // Nine entities in one cell: the count stops at eight.
    let (a, cell, nodes, grid) = (0x0300_0000, 0x0320_0000, 0x0320_0100, 0x0330_0000);
    block(&mut mem, a, 0x20);
    block(&mut mem, cell, 0x400);
    block(&mut mem, grid, 0x700);
    mem.set_u8(grid + 0x68d, 1);
    mem.set_u32(cell, nodes);
    for k in 0..9 {
        let node = nodes + 0x20 * k;
        mem.set_u32(node, if k < 8 { node + 0x20 } else { 0 });
        mem.set_u32(node + 0xc, BODY);
    }
    let mut host = Script::new(grid);
    host.cells_out = [cell, 0, 0, 0];
    let args = KernelArgs { center: Vec3::default(), half_size: Vec3::default(), mask: 0, excluded: 0 };
    let hits = layout::kernel_collect(&mut CollisionView::image(&mut mem), &mut host, args);
    assert_eq!(hits.len(), 8);
    assert_eq!(host.names().iter().filter(|&&n| n == "record").count(), 8);
}

#[test]
fn detectors_stop_at_a_disabled_grid() {
    let mut mem = world();
    let (other, grid) = (0x0310_0000, 0x0330_0000);
    block(&mut mem, grid, 0x700);
    mem.set_u32(grid + 0x67c, 1);
    let mut host = Script::new(grid);
    host.disabled = true;
    layout::l1_penetration_detect(&mut mem, &mut host, L1Pen { scale: 0, solver: 0, state: 0 }, other);
    layout::l1_collision_detect(&mut mem, &mut host, L1Coll { word: 0, solver: 0 }, other);
    assert_eq!(host.names(), ["118", "118"]);
    let mut host = Script::new(grid);
    let det = Giant { owner: BODY, lo: Vec4::default(), hi: Vec4::default(), scale: 0, word: 0 };
    layout::giant_penetration_detect(&mut CollisionView::image(&mut mem), &mut host, det, BODY);
    assert!(host.log.is_empty());
    layout::giant_penetration_detect(&mut CollisionView::image(&mut mem), &mut host, det, other);
    assert_eq!(host.names(), ["118", "118"]);
}

#[test]
fn work_6a70_runs_the_l1_collision_detector_on_each_body() {
    let mut mem = world();
    let mut host = Script::new(0);
    layout::run_collision_detectors(&mut mem, &mut host, PHYSICS, 0x3f80_0000);
    assert_eq!(host.log, vec![("visit", None, vec![0x3f80_0000, SCRATCH + 0x10, BODY])]);
}

/// `CL2PenetrationDetector::Vf04`: the gates, the box from slot 0x120, the two
/// tests (the owner's corner less `other`'s high corner, then the low corner less the owner's second; both lanes
/// below zero), the owner's response, and the other's when the owner's answers zero.
#[test]
fn l2_penetration_responds_on_the_owner_then_on_the_other() {
    let mut mem = world();
    let other = 0x0310_0000;
    block(&mut mem, other, 0x100);
    let det =
        L2Pen { owner: BODY, lo: Vec3 { x: -5.0, y: -5.0, z: -5.0 }, hi: Vec3 { x: 5.0, y: 5.0, z: 5.0 }, word: 9 };
    let mut host = Script::new(0);
    layout::l2_penetration_detect(&mut mem, &mut host, det, other);
    assert_eq!(host.names(), ["118", "excl", "110", "120", "owner", "other", "clear other", "clear owner"]);
    let args = |i: usize| host.log[i].2.clone();
    assert_eq!(args(3), vec![other]);
    assert_eq!(args(4), vec![BODY, other, 9]);
    assert_eq!(args(5), vec![BODY, other, 9]);
    // The owner's response answers nonzero: no response from the other, the owner's ops are cleared.
    let mut host = Script::new(0);
    host.d0_answer = 1;
    layout::l2_penetration_detect(&mut mem, &mut host, det, other);
    assert_eq!(host.names(), ["118", "excl", "110", "120", "owner", "clear owner"]);
}

/// `E46L2Detector::Vf04` with both sides: `other`'s slot 0x118 answers, so `E45PhysBody::M4250` (the second entity's
/// slots 0x30 and 0x34, then the first's slot 0xd4 with the two grids, the frames and the words) runs the other way
/// too.
#[test]
fn e46_l2_runs_both_sides_in_the_original_order() {
    let mut mem = world();
    let (other, grid) = (0x0310_0000, 0x0330_0000);
    block(&mut mem, other, 0x100);
    block(&mut mem, grid, 0x700);
    let det = L2Coll { owner: BODY, scale: 0x77, word: 0x78 };
    let mut host = Script::new(grid);
    layout::l2_collision_detect(&mut mem, &mut host, det, other);
    assert_eq!(
        host.names(),
        [
            "110",
            "excl",
            "118",
            "ov",
            "owner grids",
            "frames",
            "d4",
            "118",
            "other grids",
            "frames",
            "d4",
            "clear other",
            "clear owner"
        ]
    );
    let args = |i: usize| host.log[i].2.clone();
    assert_eq!(args(3), vec![other]);
    assert_eq!(args(5), vec![other]);
    assert_eq!(args(6), vec![BODY, 0xd, 0x34, 0xb, 0x30, other, 0x77, 0x78]);
    assert_eq!(args(9), vec![BODY]);
    assert_eq!(args(10), vec![other, 0xa, 0x34, 0xc, 0x30, BODY, 0x77, 0x78]);
}

/// `CDummyObject::Vf11C`: the centre (+0x94) and half extents (+0xa0) make the box; the original stores y and z swapped.
#[test]
fn dummy_box_swaps_y_and_z() {
    let mut mem = Mem::new();
    let (dummy, lo, hi) = (0x0340_0000, 0x0350_0000, 0x0351_0000);
    block(&mut mem, dummy, 0x100);
    block(&mut mem, lo, 0x10);
    block(&mut mem, hi, 0x10);
    for (i, v) in [1.0f32, 2.0, 3.0].into_iter().enumerate() {
        mem.set_f32(dummy + 0x94 + 4 * i as u32, v);
    }
    for (i, v) in [0.5f32, 0.25, 0.125].into_iter().enumerate() {
        mem.set_f32(dummy + 0xa0 + 4 * i as u32, v);
    }
    rbr_physics::entities::layout::dummy_box(&mut mem, dummy, lo, hi);
    let read = |at: u32| [mem.f32(at), mem.f32(at + 4), mem.f32(at + 8)];
    assert_eq!(read(lo), [0.5, 2.875, 1.75]);
    assert_eq!(read(hi), [1.5, 3.125, 2.25]);
}
