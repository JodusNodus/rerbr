//! The small ports of the C++-exact batch: the light setters, the brake-wall raycast entry, the segment test and the
//! profiler exit.

use rbr_physics::car_body::layout::{set_brake_light, set_neutral_light, LightPointers};
use rbr_physics::collision::layout::wall_tree::RaycastCalls;
use rbr_physics::collision::layout::{seg_test, wall_probe, wall_raycast};
use rbr_physics::fpu::Precision;
use rbr_physics::mem::Mem;
use rbr_physics::physics_core::layout::prof_calls::{EnterHost, ProfHost};
use rbr_physics::physics_core::layout::AccumHost;
use rbr_physics::physics_core::layout::PhysicsDef;
use rbr_physics::physics_core::layout::{accumulate_forces, mat_scale_rows, prof_enter, vec_add, CoreView};
use rbr_physics::store::defs::{Defs, Held};

const BASE: u32 = 0x10000;

fn memory() -> Mem {
    let mut mem = Mem::new();
    mem.map(BASE, &vec![0; 0x2000]);
    mem
}

#[test]
fn light_setters_dirty_the_value_and_flag_the_change() {
    let _pc24 = Precision::Pc24.scope();
    let mut mem = memory();
    let (block, changes) = (BASE + 0x100, BASE + 0x400);
    let lights = LightPointers { state: block, flags: changes };
    assert_eq!(set_brake_light(&mut mem, lights, 0), block);
    assert_eq!(mem.u32(changes + 0xc), 0);
    assert_eq!(set_brake_light(&mut mem, lights, 1), changes);
    assert_eq!((mem.u32(block + 0x58), mem.u32(block + 0x5c)), (1, 1));
    assert_eq!(mem.u32(changes + 0xc), 1);
    set_neutral_light(&mut mem, lights, 7);
    assert_eq!((mem.u32(block + 0x68), mem.u32(block + 0x6c)), (1, 7));
    assert_eq!(mem.u32(changes + 0x10), 1);
}

#[derive(Default)]
struct Emits(Vec<(u32, u32)>);

impl RaycastCalls for Emits {
    fn emit_penetration(&mut self, this: u32, flags: u32) {
        self.0.push((this, flags));
    }
}

/// A wall whose root has one leaf at the origin (extents 10 by 10) with the index table at +0x4000 and the vertex
/// table at +0x5000. The leaf's first vertex index is `word`; the segment (-1,-2), (-1,0), (1,1), (-1,1) covers the origin.
fn wall_with_leaf(mem: &mut Mem, wall: u32, word: u16) {
    let (children, index, mesh) = (BASE + 0x3000, BASE + 0x4000, BASE + 0x5000);
    mem.set_u32(wall + 0x218, mesh);
    mem.set_u32(wall + 0x64 + 0x14, children);
    mem.set_f32(children + 8, 10.0);
    mem.set_f32(children + 12, 10.0);
    mem.set_u32(children + 0x10, 1);
    mem.set_u32(children + 0x14, index);
    mem.set_u8(index, word as u8);
    mem.set_u8(index + 1, (word >> 8) as u8);
    let vertices = [(-1.0f32, -2.0f32), (-1.0, 0.0), (1.0, 1.0), (-1.0, 1.0)];
    for (k, (x, y)) in vertices.into_iter().enumerate() {
        mem.set_f32(mesh + 8 * k as u32, x);
        mem.set_f32(mesh + 8 * k as u32 + 4, y);
    }
}

#[test]
fn raycast_entry_runs_the_wall_on_the_point() {
    let _pc24 = Precision::Pc24.scope();
    let mut mem = Mem::new();
    mem.map(BASE, &vec![0; 0x8000]);
    mem.map(0x893600, &[0; 0x10]);
    let (manager, point) = (BASE, BASE + 0x100);
    mem.set_u32(point, 0);
    mem.set_u32(point + 4, 0x4000_0000);
    let mut out = [0, 0, 0, 0x7777, 0, 0, 0];
    let mut emits = Emits::default();
    let xy = mem.u32s(point);
    assert_eq!(wall_probe(&mut emits, &mut mem, manager, xy, &mut out), 0);
    assert!(emits.0.is_empty());

    let wall = BASE + 0x1000;
    mem.set_u32(manager + 4, wall);
    mem.set_u32(wall + 0x214, 1);
    assert_eq!(wall_probe(&mut emits, &mut mem, manager, xy, &mut out), 0);
    assert_eq!(mem.u32(wall + 0x214), 0);
    assert!(emits.0.is_empty());
}

#[test]
fn wall_raycast_answers_the_first_segment_the_point_is_inside_of() {
    let _pc24 = Precision::Pc24.scope();
    let mut mem = Mem::new();
    mem.map(BASE, &vec![0; 0x8000]);
    mem.map(0x893600, &[0; 0x10]);
    let (wall, point) = (BASE + 0x1000, [0.0, 0.0]);
    let mut out = [0, 0, 0, 0x7777, 0, 0, 0];
    wall_with_leaf(&mut mem, wall, 0);

    let mut emits = Emits::default();
    mem.set_u32(wall + 0x214, 1);
    assert_eq!(wall_raycast(&mut emits, &mut mem, wall, point, &mut out), 1);
    assert_eq!(mem.u32(wall + 0x214), 0);
    assert_eq!(out, [1.0f32.to_bits(), 0, 0, 0x7777, 0, 1.0f32.to_bits(), 2]);
    assert!(emits.0.is_empty());

    mem.set_u32(0x893600, 0x1234_0000);
    wall_with_leaf(&mut mem, wall, 0x4000);
    assert_eq!(wall_raycast(&mut emits, &mut mem, wall, point, &mut out), 0);
    assert_eq!(out[6], 4);
    assert_eq!(emits.0, [(0x1234_0000 + 0xa780, 4)]);
}

#[test]
fn seg_test_finds_no_leaves_without_a_tree() {
    let _pc24 = Precision::Pc24.scope();
    let mem = memory();
    let centre = rbr_physics::math::vec::Vec3 { x: f32::from_bits(10), y: f32::from_bits(11), z: f32::from_bits(12) };
    let half = rbr_physics::math::vec::Vec3 { x: f32::from_bits(20), y: f32::from_bits(21), z: f32::from_bits(22) };
    assert!(seg_test(&mem, BASE, centre, half).is_empty());
}

/// The profiler's host for the enter: the counter reads 1, and the unlinks are recorded.
#[derive(Default)]
struct Queue {
    unlinked: Vec<u32>,
}

impl ProfHost for Queue {
    fn counter(&mut self, _at: u32) -> u32 {
        1
    }
}

impl EnterHost for Queue {
    fn unlink(&mut self, sample: u32) {
        self.unlinked.push(sample);
    }
}

#[test]
fn prof_enter_queues_the_sample_at_the_tail() {
    let _pc24 = Precision::Pc24.scope();
    let mut mem = memory();
    mem.map(0x165f000, &[0; 0x200]);
    let (first, second) = (BASE + 0x100, BASE + 0x200);
    let mut host = Queue::default();
    assert_eq!(prof_enter(&mut host, &mut mem, first, 0x55), 1);
    assert_eq!((mem.u32(0x165f108), mem.u32(0x165f10c), mem.u32(0x165f110)), (first, first, 1));
    assert_eq!((mem.u32(first + 8), mem.u32(first + 0x30)), (0x165f108, 0x55));
    prof_enter(&mut host, &mut mem, second, 0x66);
    assert_eq!((mem.u32(0x165f108), mem.u32(0x165f10c), mem.u32(0x165f110)), (first, second, 2));
    assert_eq!((mem.u32(first), mem.u32(second + 4)), (second, first));
    assert!(host.unlinked.is_empty());
    // A linked sample leaves its queue first (the count drops and is raised again).
    assert_eq!(prof_enter(&mut host, &mut mem, first, 0x77), 1);
    assert_eq!(host.unlinked, vec![first]);
    assert_eq!(mem.u32(0x165f110), 2);
}

#[test]
fn vec_add_and_scale_rows_work_on_each_row() {
    let _pc24 = Precision::Pc24.scope();
    let mut mem = memory();
    let (this, rows, mat) = (BASE, BASE + 0x100, BASE + 0x200);
    for (k, v) in [1.0f32, 2.0, 3.0, 4.0].into_iter().enumerate() {
        mem.set_f32(this + 4 * k as u32, v);
    }
    for (k, v) in [10.0f32, 20.0, 30.0, 40.0, 0.5, 0.5, 0.5, 0.5].into_iter().enumerate() {
        mem.set_f32(rows + 4 * k as u32, v);
    }
    vec_add(&mut mem, this, rows, 2);
    let added: Vec<f32> = (0..8).map(|k| mem.f32(rows + 4 * k)).collect();
    assert_eq!(added, [11.0, 22.0, 33.0, 44.0, 1.5, 2.5, 3.5, 4.5]);

    // The matrix diag(1, 2, 3) with a tenth float of 9: the row (1, 2, 3, 4) becomes (1, 4, 9, 27).
    for (k, v) in [1.0f32, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0, 9.0].into_iter().enumerate() {
        mem.set_f32(mat + 4 * k as u32, v);
    }
    for (k, v) in [1.0f32, 2.0, 3.0, 4.0].into_iter().enumerate() {
        mem.set_f32(rows + 4 * k as u32, v);
    }
    mat_scale_rows(&mut mem, mat, rows, 0);
    assert_eq!(mem.f32(rows + 4), 2.0);
    mat_scale_rows(&mut mem, mat, rows, 1);
    let scaled: Vec<f32> = (0..4).map(|k| mem.f32(rows + 4 * k)).collect();
    assert_eq!(scaled, [1.0, 4.0, 9.0, 27.0]);
}

/// The calls of `accumulate_forces`, in order, the force it accumulates and the row it walks (the walk of the test's
/// mock answers a preset row).
#[derive(Default)]
struct Accum(Vec<&'static str>, Option<rbr_physics::math::vec::Vec4>, Option<rbr_physics::math::vec::Vec4>);

impl AccumHost for Accum {
    fn hook(&mut self, _body: u32) {
        self.0.push("hook");
    }

    fn base(&mut self, _body: u32) {
        self.0.push("base");
    }

    fn point(&mut self, _body: u32, _out: u32) -> u32 {
        self.0.push("point");
        0
    }

    fn walk(&mut self, copy: rbr_physics::math::vec::Vec4, _point: u32, _out: u32) -> rbr_physics::math::vec::Vec4 {
        self.0.push("walk");
        self.2 = Some(copy);
        rbr_physics::math::vec::Vec4 { x: 1.0, y: 2.0, z: 3.0, w: 4.0 }
    }

    fn accumulate(&mut self, _body: u32, force: rbr_physics::math::vec::Vec4) {
        self.0.push("accumulate");
        self.1 = Some(force);
    }
}

#[test]
fn accum_250_walks_the_gravity_and_scales_it_into_the_force() {
    let _pc24 = Precision::Pc24.scope();
    let (globals, physics, def, body, object, temp, car) =
        (0x1659000, 0x1659100, 0x200000, 0x300000, 0x310000, 0x320000, 0x400000);
    let setup = |inverse_mass: f32, flags: u32| {
        let mut mem = Mem::new();
        mem.map(globals, &[0; 0x1000]);
        mem.map(def, &[0; 0x17000]);
        mem.map(body, &[0; 0x100]);
        mem.map(object, &[0; 0x200]);
        mem.map(temp, &[0; 0x100]);
        // A car-shaped region (its vtable, its zero slots) and the word `CarTuning::read` probes for NGP's
        // base, so the body's held definitions lift from this image.
        mem.map(car, &[0; 0x1000]);
        mem.map(0x8ef000, &[0; 0x1000]);
        mem.set_u32(car, 0x0073_8b44);
        mem.set_u32(0x1659b70, physics);
        mem.set_u32(physics + 0x24, def);
        mem.set_u32(physics + 0x38, flags);
        mem.set_f32(def + 0x160b0 + 8, -4.0);
        mem.set_u32(body + 0x34, object);
        mem.set_f32(object + 0x16c, inverse_mass);
        mem
    };

    let mut mem = setup(0.5, 0);
    let blocks = held_defs(&mem, def, mem.u32(body + 0x34));
    let mut calls = Accum::default();
    assert_eq!(
        accumulate_forces(&mut CoreView::new(&mut mem, None).with_defs(Some(&blocks.world)), &mut calls, body, temp),
        Some(())
    );
    assert_eq!(calls.0, ["base", "point", "walk", "accumulate"]);
    assert_eq!(calls.2.expect("the gravity is walked").z, -4.0);
    let force = calls.1.expect("the force is accumulated");
    assert_eq!([force.x, force.y, force.z, force.w], [2.0, 4.0, 6.0, 8.0]);

    // The log flag on the physics object calls the hook first.
    let mut mem = setup(0.5, 0x4000);
    let blocks = held_defs(&mem, def, mem.u32(body + 0x34));
    let mut calls = Accum::default();
    accumulate_forces(&mut CoreView::new(&mut mem, None).with_defs(Some(&blocks.world)), &mut calls, body, temp);
    assert_eq!(calls.0[..2], ["hook", "base"]);

    // A zero inverse mass stops after the base.
    let mut mem = setup(0.0, 0);
    let blocks = held_defs(&mem, def, mem.u32(body + 0x34));
    let mut calls = Accum::default();
    accumulate_forces(&mut CoreView::new(&mut mem, None).with_defs(Some(&blocks.world)), &mut calls, body, temp);
    assert_eq!(calls.0, ["base"]);
}

/// The step's held definitions of a synthetic image: the solid definition, and the physics definition's tail words (the gravity and
/// the flags) read from `mem` at `keeper`.
fn held_defs(mem: &Mem, keeper: u32, solid: u32) -> Defs {
    let word = |off: u32| mem.u32(keeper + off);
    let def = PhysicsDef {
        gravity: [0x160b0, 0x160b4, 0x160b8, 0x160bc].map(|off| f32::from_bits(word(off))),
        flags: word(0x160cc),
        debug_flags: word(0x160e0),
        max_time_step: f32::from_bits(word(0x1608c)),
        log_flags: word(0x160f4),
        ..PhysicsDef::default()
    };
    let solids = vec![Held { at: solid, def: rbr_physics::rigid_body::layout::Def::lift(mem, solid) }];
    Defs {
        world: rbr_world::store::defs::WorldDefs {
            physics: Some(Held { at: keeper, def }),
            solids,
            ..Default::default()
        },
        ..Defs::default()
    }
}

/// A tree node at `at`: its box, the flag word (the face count) and the link.
fn tree_node_at(mem: &mut Mem, at: u32, centre: [f32; 3], half: [f32; 3], faces: u32, link: u32) {
    for (k, v) in centre.into_iter().chain(half).enumerate() {
        mem.set_u32(at + 4 * k as u32, v.to_bits());
    }
    mem.set_u32(at + 0x18, faces);
    mem.set_u32(at + 0x1c, link);
}

/// A stage tree's branch box need not hold its children (RSF 345's probe tree: 4.5 % of the links), so the plain walk
/// loses a leaf under a branch that ends short of it; the bounded walk finds it, and leaves a query away from every
/// leaf empty.
#[test]
fn the_bounded_walk_finds_a_leaf_a_short_branch_box_hides() {
    use rbr_physics::collision::mesh::{node_walk, node_walk_bounded, TreeBounds};
    use rbr_physics::math::vec::Vec3;
    let _pc24 = Precision::Pc24.scope();
    let mut mem = memory();
    let (root, pair, inner) = (BASE + 0x100, BASE + 0x200, BASE + 0x300);
    // root -> {leaf at x 10, branch whose box (x -1..1) does not hold its leaf at x 6}.
    tree_node_at(&mut mem, root, [0.0; 3], [20.0; 3], 0, pair);
    tree_node_at(&mut mem, pair, [10.0, 0.0, 0.0], [0.5; 3], 1, 0);
    tree_node_at(&mut mem, pair + 0x20, [0.0; 3], [1.0; 3], 0, inner);
    tree_node_at(&mut mem, inner, [6.0, 0.0, 0.0], [0.5; 3], 1, 0);
    tree_node_at(&mut mem, inner + 0x20, [-30.0, 0.0, 0.0], [0.5; 3], 1, 0);
    mem.set_u32(BASE + 8, root);
    let at = |x: f32| Vec3 { x, y: 0.0, z: 0.0 };
    let tiny = Vec3 { x: 0.01, y: 0.01, z: 0.01 };
    let bounds = TreeBounds::of(&mem, root);
    assert!(node_walk(&mem, at(6.0), tiny, root).is_empty(), "the plain walk is stopped by the short box");
    assert_eq!(node_walk_bounded(&mem, &bounds, at(6.0), tiny, root), [inner]);
    assert_eq!(node_walk_bounded(&mem, &bounds, at(10.0), tiny, root), [pair]);
    assert!(node_walk_bounded(&mem, &bounds, at(3.0), tiny, root).is_empty());
    assert_eq!(node_walk_bounded(&mem, &bounds, at(-30.0), tiny, root), [inner + 0x20]);
}
