//! The collision detectors (`CL1`/`CL2` detectors, `E46_Kernel5bd0`, `PenCheck`, `Visit470`, `Work6a70`) and the
//! edge-sweep words they read and write.

use super::detector_hosts::{
    CollisionRunHost, Giant, GiantHost, KernelHost, KernelTest, L1CollHost, L1PenHost, L2CollHost, L2PenHost,
    PenCheckHost,
};
use super::entity_lists::EntityListStore;
use super::globals::physics;
use super::step_forward::{STEP_NODE_NEXT_AT, STEP_SCRATCH_AT, STEP_STATE_AT};
use super::typed::CoreFields;
use super::vectors::{set_vec4s, vec3s};
use crate::collision::layout::CollisionView;
use crate::collision::layout::Vec4Pair;
use crate::math::vec::Vec3;
use crate::mem::Mem;
use crate::physics_core::detect::{EdgeBest, Xy, EDGE_START_DIST};
use crate::physics_core::detectors::{all_below_zero, probe_box, probe_skips, PROBE_MAX_HITS};
use crate::store::Raw;

/// A 2-D point: the first two floats of the vector at `at`.
pub fn xy(mem: &Mem, at: u32) -> Xy {
    Xy { x: mem.f32(at), y: mem.f32(at + 4) }
}

/// Writes the four cell handles of a box (`out[0..4]`).
pub fn set_cells(mem: &mut Mem, at: u32, cells: [u32; 4]) {
    for (k, cell) in cells.into_iter().enumerate() {
        mem.set_u32(at + 4 * k as u32, cell);
    }
}

/// The pairs of an edge list: a count at `list`, then the ids, and the pair objects from `list + 0x30`, 0x6b0 bytes
/// apart. Each pair is (the pair object, its id).
pub fn edge_pairs(mem: &Mem, list: u32) -> Vec<(u32, u32)> {
    (0..mem.u32(list)).map(|i| (list + 0x30 + 0x6b0 * i, mem.u32(list + 4 + 4 * i))).collect()
}

/// Writes the result object of an edge sweep (`out`): the distance (`+0x30`, the start value 1.01 when nothing hit),
/// zeros at `+0x34` and `+0x38`, and, on a hit, the hit point (`+0`), the normal (`+0x10`), 1.0 and 0.0 (`+0x20` and
/// `+0x24`, meanings not known), the hit word (`+0x28` and `+0x2c`) and the distance.
pub fn set_edge_result(mem: &mut Mem, out: u32, best: Option<EdgeBest>) {
    let dist = best.map_or(EDGE_START_DIST, |best| best.hit.dist);
    if let Some(best) = best {
        let hit = best.hit;
        set_vec4s(mem, out, &[hit.point]);
        set_vec4s(mem, out + 0x10, &[hit.normal]);
        mem.set_f32(out + 0x20, 1.0);
        mem.set_f32(out + 0x24, 0.0);
        mem.set_u32(out + 0x28, hit.hit_word);
        mem.set_u32(out + 0x2c, hit.hit_word);
    }
    mem.set_f32(out + 0x30, dist);
    mem.set_u32(out + 0x34, 0);
    mem.set_u32(out + 0x38, 0);
}

/// A collision grid's word that disables it (`E37Get67C`, 0x4f7e40) and its byte the kernel tests (+0x68d).
const GRID_DISABLED_AT: u32 = 0x67c;
const GRID_SOLID_AT: u32 = 0x68d;
/// An entity's flag word (+0x60) and a cell node's entity (+0xc).
const ENTITY_FLAGS_AT: u32 = 0x60;
const CELL_NODE_ENTITY_AT: u32 = 0xc;
/// A state's entity lists the detectors walk: +0x450 (the bodies) and +0x470 (the walls: `CState::RegWall` files an
/// entity there when its slot 0x88 answers; the stage load's walls are there, `tests/load_stage.rs`).
pub(super) const STATE_BODIES_AT: u32 = 0x450;
const STATE_WALLS_AT: u32 = 0x470;
/// The detectors' vtables: `CL2GiganticPenetrationDetector`, `CL2PenetrationDetector` (its destructor stores it back),
/// `E46L2Detector` and `E46L1PenDetector`.
/// The stack locals each detector's frame holds (its `LOCALS`, names ours).
pub const GIANT_LOCALS: u32 = 0xda8;
pub const L1PEN_LOCALS: u32 = 0x788;
pub const KERNEL_LOCALS: u32 = 0x58;
pub const L1COLL_LOCALS: u32 = 0xde8;
pub const L2PEN_LOCALS: u32 = 0xdb8;
pub const L2COLL_LOCALS: u32 = 0x1ad8;

/// The `[esp]` of a detector's body: `push ebp; mov ebp, esp; and esp, -0x10`, the three words of its SEH record,
/// `sub esp, locals` and three saved registers. The frame offsets below are from it.
pub fn detector_frame(entry: u32, locals: u32) -> u32 {
    ((entry - 4) & !0xf) - 0xc - locals - 0xc
}

/// Whether `grid` is a collision grid with its disabling word set (`E37Get67C`).
fn grid_disabled(store: &impl Raw, grid: u32) -> bool {
    grid != 0 && store.u32(grid + GRID_DISABLED_AT) != 0
}

/// `CL2GiganticPenetrationDetector::Vf04` (0x5242c0) on the detector at `this` (+4 its owner, +0x3c its word) with
/// `other`. The gates (not the owner itself, the owner's grid, `other`'s grid enabled, the owner's exclusion test,
/// `other`'s slot 0x110), the owner's grid in `other`'s frames and the box around both, and on an overlap the
/// owner's response with its grid and `other`.
pub fn giant_penetration_detect(view: &mut CollisionView, host: &mut impl GiantHost, this: u32, other: u32) {
    let owner = view.held(this + 4);
    if owner == other || host.entity_grid(owner) == 0 {
        return;
    }
    let grid = host.entity_grid(other);
    if grid_disabled(view, grid) || host.exclusion_test(owner, other) == 0 || host.grid_active(other) == 0 {
        return;
    }
    let (lo, hi) = host.boxes(owner, other);
    if host.overlaps(other, lo, hi) != 0 {
        host.pair_response(owner, other, view.held(this + 0x3c));
    }
    host.clear_grids();
}

/// `E46L1PenDetector::Vf04` (0x525a20) on the detector at `this` (+4 the scale word, +8 a word, +0xc the state) with
/// `other`. With `other`'s grid enabled and its slot 0x10c set: a `CL2PenetrationDetector` on its box, notified by
/// the box's cells; then for each wall of the state's +0x470 list a `CL2GiganticPenetrationDetector` on the box runs
/// on the wall and on `other`'s children.
pub fn l1_penetration_detect(store: &mut impl EntityListStore, host: &mut impl L1PenHost, this: u32, other: u32) {
    let grid = host.entity_grid(other);
    if grid_disabled(&*store, grid) || host.has_grid(other) == 0 {
        return;
    }
    let (lo, hi) = host.entity_box(other);
    let (scale, word) = (store.u32(this + 4), store.u32(this + 8));
    host.build_l2(other, lo, hi, scale, word);
    for cell in host.cells(Xy { x: lo.x, y: lo.y }, Xy { x: hi.x, y: hi.y }) {
        if cell != 0 {
            host.notify_cell(cell);
        }
    }
    let giant = Giant { owner: other, lo, hi, scale, word };
    let mut node = store.list_word(store.u32(this + 0xc) + STATE_WALLS_AT);
    while node != 0 {
        host.visit_giant(giant, node);
        node = store.list_word(node + STEP_NODE_NEXT_AT);
    }
    host.clear_grids();
}

/// The stack arguments of `E46_Kernel5bd0`.
#[derive(Clone, Copy, Debug)]
pub struct KernelArgs {
    /// The probe box's center and half size (`detectors::probe_box`), as values.
    pub center: Vec3,
    pub half_size: Vec3,
    pub mask: u32,
    pub excluded: u32,
    pub out: u32,
}

/// `E46_Kernel5bd0` (0x525bd0, stdcall) with the vectors `center` and `half_size`, the flag mask, the excluded entity
/// and the output at `out`. The box `center - half_size`, `center + half_size` and its cells; each cell's entities,
/// up to `PROBE_MAX_HITS`, that pass the mask, the exclusion, their grid (set, its byte +0x68d set) and the overlap
/// (slot 0xcc) go to `out` (+0 the count, +4 the entities, their grids in their frame from +0x30, 0x6b0 bytes each).
/// Returns whether any did (eax).
pub fn kernel_collect(view: &mut CollisionView, host: &mut impl KernelHost, args: KernelArgs) -> bool {
    let KernelArgs { center, half_size, mask, excluded, out } = args;

    const OUT_ENTITIES: u32 = 4;
    const OUT_RECORDS: u32 = 0x30;
    const RECORD_SIZE: u32 = 0x6b0;
    if out == 0 {
        return false;
    }
    view.set_u32(out, 0);
    let (lo, hi) = probe_box(center, half_size);
    for cell in host.cells(Xy { x: lo.x, y: lo.y }, Xy { x: hi.x, y: hi.y }) {
        if cell == 0 {
            continue;
        }
        let mut node = host.cell_first(view.mem(), cell);
        while node != 0 && view.u32(out) < PROBE_MAX_HITS {
            let pass = match host.tests(view.mem_mut(), node, mask, excluded) {
                Some(KernelTest::Fail { next }) => {
                    node = next;
                    continue;
                }
                Some(KernelTest::Pass) => true,
                None => {
                    let entity = view.link_body(node);
                    let flags = host.entity_flags(view.mem(), entity);
                    !probe_skips(flags, mask, entity, excluded)
                        && host.entity_grid(entity) != 0
                        && view.u8(host.entity_grid(entity) + GRID_SOLID_AT) != 0
                        && host.overlaps(entity, lo, hi) != 0
                }
            };
            if pass {
                let entity = view.link_body(node);
                let n = view.u32(out);
                view.set_u32(out + OUT_ENTITIES + 4 * n, entity);
                view.set_u32(out, n + 1);
                let record = out + n * RECORD_SIZE + OUT_RECORDS;
                if record != 0 {
                    host.record(entity, record);
                }
            }
            node = host.cell_next(view.mem(), node);
        }
    }
    view.u32(out) != 0
}

/// What `E46_Kernel5bd0`'s tests read of the entity at a cell node: the entity, its flags, its vtable's
/// slots 0x118 (the grid getter) and 0xcc (the box test), its body grid (+0x64) and that grid's solid byte, and its body
/// bounds (+0x80); the addresses read are in `reads`. For a cache of the tests (a host's
/// [`KernelHost::tests`]).
#[derive(Clone, Copy, Debug)]
pub struct KernelEntity {
    pub entity: u32,
    pub flags: u32,
    pub grid_slot: u32,
    pub overlap_slot: u32,
    pub grid: u32,
    pub solid: u8,
    pub bounds: Option<Vec4Pair>,
    pub reads: [u32; 10],
}

/// [`KernelEntity`] of the cell node `node`, read from the pages alone (`Mem::paged_u32`): `None` when a word other
/// than the grid's or the bounds' is not there. The grid's byte is read when the grid is set, the bounds as they are
/// there and only for an entity whose grid getter `has_bounds` (a body's: another's words there may be its cell link). The node's next is not read: the cells' lists may be held (`KernelHost::cell_next`).
pub fn kernel_entity(
    mem: &Mem,
    entities: Option<&crate::entities::layout::Entities>,
    node: u32,
    has_bounds: impl Fn(u32) -> bool,
) -> Option<KernelEntity> {
    use crate::collision::layout::{Vec4, Vec4Pair};
    const BODY_GRID_AT: u32 = 0x64;
    const BODY_BOUNDS_AT: u32 = 0x80;
    let entity = mem.paged_u32(node + CELL_NODE_ENTITY_AT)?;
    let flags = match entities.and_then(|e| e.flags_at(entity)) {
        Some(f) => f,
        None => mem.paged_u32(entity + ENTITY_FLAGS_AT)?,
    };
    let vtable = mem.paged_u32(entity)?;
    let grid_slot = mem.paged_u32(vtable + 0x118)?;
    let overlap_slot = mem.paged_u32(vtable + 0xcc)?;
    let grid = match entities.and_then(|e| e.grid_at(entity)) {
        Some(g) => g,
        None => mem.paged_u32(entity + BODY_GRID_AT)?,
    };
    let solid_at = grid.wrapping_add(GRID_SOLID_AT);
    let solid = match grid {
        0 => 0,
        _ => (mem.paged_u32(solid_at & !3)? >> (8 * (solid_at % 4))) as u8,
    };
    let bounds_at = if has_bounds(grid_slot) { entity + BODY_BOUNDS_AT } else { entity };
    let bounds = if has_bounds(grid_slot) {
        if let Some((lower, upper)) = entities.and_then(|e| e.bounds_at(entity)) {
            Some(Vec4Pair { lower: Vec4::from(lower), upper: Vec4::from(upper) })
        } else {
            let mut lanes = [0; 8];
            let mapped =
                (0..8).all(|k| mem.paged_u32(entity + BODY_BOUNDS_AT + 4 * k as u32).map(|w| lanes[k] = w).is_some());
            mapped.then_some(lanes).map(|w| {
                let v = |k: usize| Vec4 {
                    x: f32::from_bits(w[k]),
                    y: f32::from_bits(w[k + 1]),
                    z: f32::from_bits(w[k + 2]),
                    w: f32::from_bits(w[k + 3]),
                };
                Vec4Pair { lower: v(0), upper: v(4) }
            })
        }
    } else {
        None
    };
    let held = entities.is_some_and(|e| e.id(entity).is_some());
    let held_bounds = entities.is_some_and(|e| e.bounds_at(entity).is_some());
    let reads = [
        node + CELL_NODE_ENTITY_AT,
        node + CELL_NODE_ENTITY_AT,
        entity,
        if held { entity } else { entity + ENTITY_FLAGS_AT },
        if held { entity } else { entity + BODY_GRID_AT },
        vtable + 0x118,
        vtable + 0xcc,
        if grid == 0 { entity } else { solid_at },
        if held_bounds || bounds_at == entity { entity } else { bounds_at },
        if held_bounds || bounds_at == entity { entity } else { bounds_at + 0x1f },
    ];
    Some(KernelEntity { entity, flags, grid_slot, overlap_slot, grid, solid, bounds, reads })
}

/// `CL1CollisionDetector::Vf04` (0x526ad0) on the detector at `this` (+4 a float word, +8 a word) with `other`. With
/// `other`'s grid enabled and its slot 0x10c set: its grid in its two frames and an `E46L2Detector` on its box and
/// them, notified by the box's cells and run over the physics' walls (`visit_walls`).
pub fn l1_collision_detect(store: &mut impl EntityListStore, host: &mut impl L1CollHost, this: u32, other: u32) {
    let grid = host.entity_grid(other);
    if grid_disabled(store.mem(), grid) || host.has_grid(other) == 0 {
        return;
    }
    host.fill_grids(other);
    let (lo, hi) = host.entity_box(other);
    host.build_l2(other, lo, hi, store.u32(this + 4), store.u32(this + 8));
    for cell in host.cells(Xy { x: lo.x, y: lo.y }, Xy { x: hi.x, y: hi.y }) {
        if cell != 0 {
            host.notify_cell(cell);
        }
    }
    visit_walls(store, host, physics(store.mem()));
    host.clear_grids();
}

/// The entity flag (byte +0x60) that keeps an entity of the +0x470 list from `CPhysics::Visit470`.
const VISIT_SKIP_FLAG: u8 = 0x40;

/// `CPhysics::Visit470(detector)` (0x526390) on the physics at `this`, for the L1 collision detector's L2 detector
/// (its one caller): the detector runs on each entity of the state's +0x470 list without the skip flag, and on its
/// children.
pub fn visit_walls(store: &mut impl EntityListStore, host: &mut impl L1CollHost, this: u32) {
    let mut node = store.list_word(store.u32(this + STEP_STATE_AT) + STATE_WALLS_AT);
    while node != 0 {
        if (store.list_word(node + ENTITY_FLAGS_AT) as u8) & VISIT_SKIP_FLAG == 0 {
            host.visit_l2(node);
        }
        node = store.list_word(node + STEP_NODE_NEXT_AT);
    }
}

/// `CL2PenetrationDetector::Vf04` (0x524480) on the detector at `this` (+4 its owner, +0x10 and +0x20 its box corners,
/// +0x6e4 the word the response takes) with `other`. The gates (not the owner itself, `other`'s grid not disabled,
/// the owner's exclusion test, the parent gate, `other`'s slot 0x110) and the two box tests against `other`'s box
/// (the owner's corner less `other`'s high corner, then the low corner less the owner's second corner, all three
/// lanes below zero). Then the owner's response with its grid and `other`, and the same from `other`'s side when
/// that answers zero.
pub fn l2_penetration_detect(store: &mut impl CoreFields, host: &mut impl L2PenHost, this: u32, other: u32) {
    let owner = store.u32(this + 4);
    if owner == other {
        return;
    }
    let grid = host.entity_grid(other);
    if grid_disabled(store.mem(), grid) || host.exclusion_test(owner, other) == 0 {
        return;
    }
    // The parent (+0x44) through the held parent id.
    let parent = store.word(other + 0x44);
    if parent != 0 && host.child_gate(other) == 0 && host.child_gate(parent) != 0 {
        return;
    }
    if host.grid_active(other) == 0 {
        return;
    }
    let (lo, hi) = host.entity_box(other);
    let [near, far] = [this + 0x10, this + 0x20].map(|at| vec3s::<1>(store.mem(), at)[0]);
    if !all_below_zero(near - hi.xyz()) || !all_below_zero(lo.xyz() - far) {
        return;
    }
    let extra = store.u32(this + 0x6e4);
    if host.owner_response(owner, other, extra) == 0 {
        host.other_response(owner, other, extra);
        host.clear_other_grid();
    }
    host.clear_owner_grid();
}

/// `E46L2Detector::Vf04` (0x5257e0) on the detector at `this` (+4 its owner, +8 and +0x10 its box corners, +0x18 and
/// +0x1c its grids, +0x20 and +0x24 its words) with `other`. The gates (`other` not the owner, slot 0x110, the
/// exclusion test, the parent gate, `other`'s grid not disabled) and the box test (slot 0xcc on `this` +8 and +0x10).
/// Then `body_pair_detect` the owner's way with the detector's grids in `other`'s frames; and when `other`'s slot
/// 0x118 answers, the other way with its grid in the owner's frames. The ray clears close it.
pub fn l2_collision_detect(store: &mut impl CoreFields, host: &mut impl L2CollHost, this: u32, other: u32) {
    let owner = store.u32(this + 4);
    if other == 0 || other == owner {
        return;
    }
    if host.grid_active(other) == 0 || host.exclusion_test(owner, other) == 0 {
        return;
    }
    let parent = store.word(other + 0x44);
    if parent != 0 && host.child_gate(other) == 0 && host.child_gate(parent) != 0 {
        return;
    }
    let grid = host.entity_grid(other);
    if grid_disabled(store.mem(), grid) || host.overlaps(other, this + 8, this + 0x10) == 0 {
        return;
    }
    let grids = host.owner_grids(this, other);
    body_pair_detect(store, host, this, owner, other, grids);
    if host.entity_grid(other) != 0 {
        let grids = host.other_grids(owner, other);
        body_pair_detect(store, host, this, other, owner, grids);
        host.clear_other_grids();
    }
    host.clear_owner_grids();
}

/// `E45PhysBody::M4250` (0x524250, stdcall, four arguments), run inside `E46L2Detector::Vf04` on the detector at `this`
/// (+0x20 and +0x24 its words): `a`'s slot 0xd4 with the two grids paired with `b`'s frames (the first with its
/// second frame, the second with its frame), `b` and the two words.
pub fn body_pair_detect(
    store: &impl CoreFields,
    host: &mut impl L2CollHost,
    this: u32,
    a: u32,
    b: u32,
    grids: [u32; 2],
) {
    let (frame, second_frame) = host.frames(b);
    let words = [store.u32(this + 0x20), store.u32(this + 0x24)];
    host.body_pair_response(a, [grids[0], second_frame, grids[1], frame, b, words[0], words[1]]);
}

/// `CPhysics::PenCheck` (0x526cc0) on the physics at `this`: an `E46L1PenDetector` (scale 1, the solver at the
/// scratch's +0x10, the state) runs on each body of the state and on its children.
pub fn penetration_check(store: &mut impl EntityListStore, host: &mut impl PenCheckHost, this: u32) {
    let state = store.u32(this + STEP_STATE_AT);
    let solver = store.u32(this + STEP_SCRATCH_AT) + 0x10;
    let mut node = store.list_word(state + STATE_BODIES_AT);
    while node != 0 {
        host.visit(solver, state, node);
        node = store.list_word(node + STEP_NODE_NEXT_AT);
    }
}

/// `CPhysics::Work6a70(word)` (0x526a70) on the physics at `this`: a `CL1CollisionDetector` from the word and the
/// solver at the scratch's +0x10 runs on each body of the state and on its children.
pub fn run_collision_detectors(
    store: &mut impl EntityListStore,
    host: &mut impl CollisionRunHost,
    this: u32,
    word: u32,
) {
    let solver = store.u32(this + STEP_SCRATCH_AT) + 0x10;
    let mut node = store.list_word(store.u32(this + STEP_STATE_AT) + STATE_BODIES_AT);
    while node != 0 {
        host.visit(word, solver, node);
        node = store.list_word(node + STEP_NODE_NEXT_AT);
    }
}
