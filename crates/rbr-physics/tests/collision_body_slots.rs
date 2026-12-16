//! CBody::VfD8 (0x4e3070) against a scripted host: the calls' order and arguments, the hit path (compose, event, sample,
//! append) and the miss path.

use rbr_physics::collision::grid_copy::{ContactEnd, FramedGrid, GridCopy};
use rbr_physics::collision::grid_edge::EdgeEdgeHit;
use rbr_physics::collision::layout::body_slots::{
    self, BoxEdgeHitCalls, BoxEdgeHitFrame, EdgeHitsCalls, EdgeHitsFrame, GridHitCalls,
};
use rbr_physics::collision::layout::ContactRecord;
use rbr_physics::math::vec::Vec4;

/// The two operands: one grid in two nodes, which tell them apart.
fn operands(grid: &GridCopy) -> [FramedGrid<'_>; 2] {
    [FramedGrid { grid, node: 0x100 }, FramedGrid { grid, node: 0x104 }]
}

const FRAME: EdgeHitsFrame = EdgeHitsFrame { aux: 0x440 };

/// Logs every call; the scripted answers are a grid of `count` edges, the pairs that hit (`hits`), and whether an
/// event can be allocated.
struct Script {
    count: u32,
    hits: Vec<u32>,
    allocate: bool,
    edge: u32,
    log: Vec<String>,
}

impl EdgeHitsCalls for Script {
    fn seeded(&mut self) {
        self.log.push("seeds".to_string());
    }

    fn fetch_grid(&mut self, matrix: FramedGrid<'_>, worker: u32) -> GridCopy {
        let matrix = matrix.node;
        self.log.push(format!("fetch_grid {matrix:#x} {worker:#x}"));
        // Vertex `k` of the grid fetched through `matrix` is (matrix, k).
        let mut grid = GridCopy::empty();
        for (k, point) in grid.points.iter_mut().enumerate() {
            *point = Vec4 { x: matrix as f32, y: k as f32, z: 0.0, w: 0.0 };
        }
        grid
    }

    fn other_second_transform(&mut self) -> u32 {
        self.log.push("vf34".into());
        0x34
    }

    fn other_transform(&mut self) -> u32 {
        self.log.push("vf30".into());
        0x30
    }

    fn this_transform(&mut self) -> u32 {
        self.log.push("this_transform".into());
        0x3
    }

    fn sub_block_init(&mut self) {
        self.log.push("sub_block".into());
    }

    fn grid_count(&mut self) -> u32 {
        self.count
    }

    fn grid_hit(&mut self, twin: ContactEnd, desc: ContactEnd, record: &mut ContactRecord) -> bool {
        let edge = self.edge;
        self.edge += 1;
        let end = |e: ContactEnd| format!("({}, {}) @{:#x}", e.point.x, e.point.y, e.node);
        self.log.push(format!("grid_hit {} {}", end(twin), end(desc)));
        let hit = self.hits.contains(&edge);
        if hit {
            // The hit's point is the edge's index.
            record.set_point(Vec4 { x: edge as f32, ..Vec4::default() });
        }
        hit
    }

    fn compose(&mut self, out: u32, point: Vec4, worker: u32) -> Vec4 {
        self.log.push(format!("compose {out:#x} {} {worker:#x}", point.x));
        Vec4 { y: 7.0, ..point }
    }

    fn alloc_event(&mut self) -> u32 {
        self.log.push("alloc".into());
        if self.allocate {
            0x900
        } else {
            0
        }
    }

    fn init_full(&mut self, event: u32, aux: Vec4, record: &ContactRecord) -> u32 {
        let words = record.words();
        self.log.push(format!("init_full {event:#x} ({}, {}) {} {:?}", aux.x, aux.y, record.point().x, &words[8..11]));
        event + 1
    }

    fn vertex_sample(&mut self, index: u32, event: u32) {
        self.log.push(format!("sample_b {index} {event:#x}"));
    }

    fn append(&mut self, event: u32) {
        self.log.push(format!("append {event:#x}"));
    }

    fn cleared(&mut self) {
        self.log.push("clear".to_string());
    }
}

fn script(count: u32, hits: &[u32], allocate: bool) -> Script {
    Script { count, hits: hits.to_vec(), allocate, edge: 0, log: Vec::new() }
}

#[test]
fn vf_d8_without_edges_seeds_fetches_and_clears() {
    let mut calls = script(0, &[], true);
    let grid = GridCopy::empty();
    let [a, b] = operands(&grid);
    assert_eq!(body_slots::record_edge_hits(&mut calls, &FRAME, a, b), 0);
    assert_eq!(
        calls.log,
        [
            "seeds",
            "seeds",
            "vf34",
            "fetch_grid 0x100 0x34",
            "vf30",
            "fetch_grid 0x104 0x30",
            "sub_block",
            "clear",
            "clear",
        ]
    );
}

/// The calls before the edge loop, and the clears after it.
const HEAD: [&str; 7] =
    ["seeds", "seeds", "vf34", "fetch_grid 0x100 0x34", "vf30", "fetch_grid 0x104 0x30", "sub_block"];
const TAIL: [&str; 2] = ["clear", "clear"];

/// One edge's calls before the other body's test: the ends (`desc` from ray b's vertex, `twin` from ray a's, each with
/// the other body's matrix) and the test itself.
fn edge(index: u32) -> Vec<String> {
    ["vf30".to_string(), "vf34".to_string(), format!("grid_hit (256, {index}) @0x34 (260, {index}) @0x30")].into()
}

fn lines(parts: &[&[&str]]) -> Vec<String> {
    parts.iter().flat_map(|p| p.iter().map(|l| l.to_string())).collect()
}

#[test]
fn vf_d8_records_a_hit_with_its_event_and_returns_one() {
    let mut calls = script(2, &[1], true);
    let grid = GridCopy::empty();
    let [a, b] = operands(&grid);
    assert_eq!(body_slots::record_edge_hits(&mut calls, &FRAME, a, b), 1);
    let mut expected = lines(&[&HEAD]);
    expected.extend(edge(0));
    expected.extend(edge(1));
    expected.extend(lines(&[
        &[
            "this_transform",
            "compose 0x440 1 0x3",
            "alloc",
            "init_full 0x900 (1, 7) 1 [0, 0, 0]",
            "sample_b 1 0x901",
            "append 0x901",
        ],
        &TAIL,
    ]));
    assert_eq!(calls.log, expected);
}

#[test]
fn vf_d8_without_an_event_appends_null_and_returns_one() {
    let mut calls = script(1, &[0], false);
    let grid = GridCopy::empty();
    let [a, b] = operands(&grid);
    assert_eq!(body_slots::record_edge_hits(&mut calls, &FRAME, a, b), 1);
    let mut expected = lines(&[&HEAD]);
    expected.extend(edge(0));
    expected
        .extend(lines(&[&["this_transform", "compose 0x440 0 0x3", "alloc", "sample_b 0 0x0", "append 0x0"], &TAIL]));
    assert_eq!(calls.log, expected);
}

#[test]
fn vf_d8_misses_every_pair_and_returns_zero() {
    let mut calls = script(2, &[], true);
    let grid = GridCopy::empty();
    let [a, b] = operands(&grid);
    assert_eq!(body_slots::record_edge_hits(&mut calls, &FRAME, a, b), 0);
    let mut expected = lines(&[&HEAD]);
    expected.extend(edge(0));
    expected.extend(edge(1));
    expected.extend(lines(&[&TAIL]));
    assert_eq!(calls.log, expected);
}

/// CBody::VfE8 (0x4e2f50) against a scripted body: its slot 0xf4 on the two ends, the flags and the body it stores
/// on a hit, and the early return (a zero last argument).
struct E8Script {
    answer: u32,
    flags: (u32, u32),
    log: Vec<String>,
}

impl GridHitCalls for E8Script {
    fn box_edge_hit(&mut self, a: u32, b: u32, _record: &mut ContactRecord) -> u32 {
        self.log.push(format!("box_edge_hit {a:#x} {b:#x}"));
        self.answer
    }

    fn take_grid_flags(&mut self) -> (u32, u32) {
        self.log.push("take_flags".into());
        self.flags
    }

    fn this(&self) -> u32 {
        0x700
    }
}

#[test]
fn vf_e8_calls_the_slot_then_copies_the_grid_flags_on_a_hit() {
    let mut calls = E8Script { answer: 1, flags: (3, 5), log: Vec::new() };
    let mut record = ContactRecord::new();
    assert_eq!(body_slots::grid_hit(&mut calls, 0x100, 0x104, &mut record, 1), 1);
    assert_eq!(calls.log, ["box_edge_hit 0x100 0x104", "take_flags"]);
    assert_eq!(record.words()[11..15], [3, 5, 0, 0x700]);
}

#[test]
fn vf_e8_miss_and_a_zero_last_argument_leave_the_grid_and_record_alone() {
    let mut calls = E8Script { answer: 0, flags: (3, 5), log: Vec::new() };
    let mut record = ContactRecord::new();
    assert_eq!(body_slots::grid_hit(&mut calls, 0x100, 0x104, &mut record, 1), 0);
    assert_eq!(body_slots::grid_hit(&mut calls, 0x100, 0x104, &mut record, 0), 0);
    assert_eq!(calls.log.len(), 1, "only the miss calls the slot");
    assert_eq!(record, ContactRecord::new());
}

/// CBody::VfF4 (0x4e2e90) against a scripted body: the calls in order, the hit's record words, and the miss.
struct F4Script {
    hit: bool,
    log: Vec<String>,
}

impl BoxEdgeHitCalls for F4Script {
    fn second_transform(&mut self) -> u32 {
        self.log.push("vf34".into());
        0x500
    }

    fn transform(&mut self) -> u32 {
        self.log.push("vf30".into());
        0x600
    }

    fn fetch_x(&mut self, matrix: u32, out: u32, t: u32) -> Vec4 {
        self.log.push(format!("fetch_x {matrix:#x} {out:#x} {t:#x}"));
        Vec4 { x: out as f32, ..Vec4::default() }
    }

    fn edge_edge(&mut self, from: Vec4, to: Vec4) -> Option<EdgeEdgeHit> {
        self.log.push(format!("edge_edge {} {}", from.x, to.x));
        self.hit.then_some(EdgeEdgeHit {
            point: Vec4 { x: 1.0, y: 2.0, z: 3.0, w: 4.0 },
            distance: 0.5,
            normal: Vec4 { x: 0.0, y: 1.0, z: 0.0, w: 9.0 },
            material: 6,
        })
    }

    fn compose(&mut self, transform: u32, point: Vec4) -> Vec4 {
        self.log.push(format!("compose {transform:#x} {}", point.x));
        Vec4 { x: point.x + 10.0, ..point }
    }

    fn compose_normal(&mut self, transform: u32, point: Vec4) -> Vec4 {
        self.log.push(format!("compose_normal {transform:#x} {}", point.y));
        Vec4 { y: -point.y, ..point }
    }
}

const F4_FRAME: BoxEdgeHitFrame = BoxEdgeHitFrame { first: 0x100, second: 0x104, from: 0x200, to: 0x210 };

#[test]
fn vf_f4_fetches_both_boxes_then_composes_on_a_hit() {
    let mut calls = F4Script { hit: true, log: Vec::new() };
    let mut record = ContactRecord::new();
    assert_eq!(body_slots::box_edge_hit(&mut calls, &F4_FRAME, &mut record), 1);
    assert_eq!(
        calls.log,
        [
            "vf34",
            "fetch_x 0x100 0x200 0x500",
            "vf30",
            "fetch_x 0x104 0x210 0x600",
            "edge_edge 512 528",
            "vf30",
            "compose 0x600 1",
            "vf30",
            "compose_normal 0x600 1",
        ]
    );
    let f = f32::to_bits;
    // The composed point and normal, the material twice and the cleared weight, the parameter; the flags, the owner
    // and the last word untouched.
    assert_eq!(
        record.words(),
        [f(11.0), f(2.0), f(3.0), f(4.0), f(0.0), f(-1.0), f(0.0), f(9.0), 6, 6, f(0.0), 0, 0, f(0.5), 0, 0]
    );
}

#[test]
fn vf_f4_miss_fetches_and_tests_only() {
    let mut calls = F4Script { hit: false, log: Vec::new() };
    let mut record = ContactRecord::new();
    assert_eq!(body_slots::box_edge_hit(&mut calls, &F4_FRAME, &mut record), 0);
    assert_eq!(calls.log.len(), 5, "vf34, two fetches, the edge test");
    assert!(calls.log.last().unwrap().starts_with("edge_edge"));
    assert_eq!(record, ContactRecord::new());
}
