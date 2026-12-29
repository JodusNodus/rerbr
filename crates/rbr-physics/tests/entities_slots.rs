//! The entity slots `CEntity::E43VfD4` (0x519ae0) and the dummy's `VfCC` (0x6009b0) and `Vf110` (0x600c80) against a
//! scripted host: the calls' order and arguments, and the stores.

use crate::common;

use common::shared_mem;
use rbr_physics::collision::grid_copy::ContactEnd;
use rbr_physics::entities::dummy;
use rbr_physics::entities::layout;
use rbr_physics::entities::layout::DummyCalls;
use rbr_physics::entities::slots::{self, FlagDispatch};
use rbr_physics::math::vec::{Vec3, Vec4};
use rbr_physics::mem::Mem;

const IDENTITY_GLOBAL: u32 = 0x007c_bb00;
const DUMMY: u32 = 0x0340_0000;
const SPAN: u32 = 0x0350_0000;
const POST: u32 = 0x0351_0000;
const GROUP: u32 = 0x0360_0000;

/// Maps a block of zeros at `at`.
fn block(mem: &mut Mem, at: u32, len: u32) {
    mem.map(at, &vec![0; len as usize]);
}

/// Logs every call as (name, arguments). `origins` answers the two transforms' origins.
struct Script {
    log: Vec<(&'static str, Vec<u32>)>,
    origins: [Vec3; 2],
}

impl DummyCalls for Script {
    fn origins(&mut self, a: ContactEnd, b: ContactEnd, arg: u32) -> [Vec3; 2] {
        self.log.push(("Origins", vec![a.node, b.node, arg]));
        self.origins
    }

    fn group_on_hit(&mut self, group: u32) {
        self.log.push(("Group", vec![group]));
    }
}

/// A dummy at `DUMMY` with its centre (x 1, z 3, y 2 as stored), half extents (0.5, 0.125, 0.25 as stored), group,
/// span and post; the span and post segments start with flag word 1.
fn dummy_memory() -> Mem {
    let mut mem = shared_mem();
    block(&mut mem, DUMMY, 0x100);
    for (at, v) in [(0x94, 1.0f32), (0x98, 2.0), (0x9c, 3.0), (0xa0, 0.5), (0xa4, 0.25), (0xa8, 0.125)] {
        mem.set_f32(DUMMY + at, v);
    }
    mem.set_u32(DUMMY + 0x7c, SPAN);
    mem.set_u32(DUMMY + 0x80, POST);
    mem.set_u32(DUMMY + 0xb0, GROUP);
    for segment in [SPAN, POST] {
        block(&mut mem, segment, 0x100);
        mem.set_u32(segment + 0x5c, 1);
    }
    mem
}

fn end(node: u32) -> ContactEnd {
    ContactEnd { point: Vec4::default(), node }
}

const A: u32 = 0x0300_0000;
const B: u32 = 0x0301_0000;

#[test]
fn dummy_span_test_fetches_both_origins_then_handles_a_hit() {
    let mem = dummy_memory();
    // The span from (0, 2, 1) to (2, 4, 3) has centre (1, 3, 2) and half extent (1, 1, 1): on each lane the dummy's
    // centre is at the span's centre, so the boxes overlap.
    let origins = [Vec3 { x: 0.0, y: 2.0, z: 1.0 }, Vec3 { x: 2.0, y: 4.0, z: 3.0 }];
    let mut script = Script { log: vec![], origins };
    layout::dummy_span_test(&mut mem.clone(), DUMMY, end(A), end(B), &mut script);
    assert_eq!(
        script.log,
        vec![("Origins", vec![A, B, rbr_formats::exe_data::u32(IDENTITY_GLOBAL).unwrap()]), ("Group", vec![GROUP])]
    );
    assert_eq!(mem.u32(SPAN + 0x5c), 9);
    assert_eq!(mem.u32(POST + 0x5c), 9);
}

#[test]
fn dummy_span_test_misses_without_calling_the_group() {
    let mem = dummy_memory();
    // A point span at the origin: lane 0 has |1 - 0| = 1, which is not below 0 + 0.5.
    let mut script = Script { log: vec![], origins: [Vec3::default(); 2] };
    layout::dummy_span_test(&mut mem.clone(), DUMMY, end(A), end(B), &mut script);
    assert_eq!(script.log.len(), 1);
    assert_eq!(mem.u32(SPAN + 0x5c), 1);
    assert_eq!(mem.u32(POST + 0x5c), 1);
}

#[test]
fn dummy_vf110_answers_present() {
    assert!(dummy::present());
}

/// The calls of `CEntity::E43VfD4` in order, with the arguments the port passes.
#[derive(Debug, PartialEq)]
enum Event {
    Flags,
    D8([u32; 3]),
    Vf114(u32),
    Dc([u32; 3]),
}

/// A scripted entity: the flags object's answer and the slots' answers.
struct D4Script {
    bits: u8,
    d8: u32,
    vf114: u32,
    dc: u32,
    log: Vec<Event>,
}

const FLAGS_OBJECT: u32 = 0x0400_0000;

impl FlagDispatch for D4Script {
    fn flags(&mut self) -> (u32, u8) {
        self.log.push(Event::Flags);
        (FLAGS_OBJECT, self.bits)
    }

    fn first_call(&mut self, args: [u32; 3]) -> u32 {
        self.log.push(Event::D8(args));
        self.d8
    }

    fn check(&mut self, e: u32) -> u32 {
        self.log.push(Event::Vf114(e));
        self.vf114
    }

    fn second_call(&mut self, args: [u32; 3]) -> u32 {
        self.log.push(Event::Dc(args));
        self.dc
    }
}

fn script(bits: u8, d8: u32, vf114: u32, dc: u32) -> D4Script {
    D4Script { bits, d8, vf114, dc, log: vec![] }
}

const ARGS: [u32; 3] = [0x0500_0000, 0x0600_0000, 0x0700_0000];

#[test]
fn d4_calls_vf_d8_then_vf114_and_vf_dc_when_both_flags_are_set() {
    let mut s = script(3, 0, 1, 7);
    assert_eq!(slots::dispatch_by_flags(&mut s, ARGS), 7);
    assert_eq!(s.log, vec![Event::Flags, Event::D8(ARGS), Event::Flags, Event::Vf114(ARGS[0]), Event::Dc(ARGS),]);
}

#[test]
fn d4_stops_when_vf_d8_answers_nonzero() {
    let mut s = script(3, 5, 1, 7);
    assert_eq!(slots::dispatch_by_flags(&mut s, ARGS), 5);
    assert_eq!(s.log, vec![Event::Flags, Event::D8(ARGS)]);
}

#[test]
fn d4_skips_vf_dc_when_vf114_answers_zero() {
    let mut s = script(2, 0, 0, 7);
    assert_eq!(slots::dispatch_by_flags(&mut s, ARGS), 0);
    assert_eq!(s.log, vec![Event::Flags, Event::Flags, Event::Vf114(ARGS[0])]);
}

#[test]
fn d4_with_no_flags_only_reads_the_flags_object() {
    let mut s = script(0, 5, 5, 5);
    assert_eq!(slots::dispatch_by_flags(&mut s, ARGS), FLAGS_OBJECT);
    assert_eq!(s.log, vec![Event::Flags, Event::Flags]);
}
