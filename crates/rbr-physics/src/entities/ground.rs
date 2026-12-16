//! The ground entity: the flags that report the ground present, the contact the box probe reports, and the
//! calls the probe and the replacement of the ground singleton make. The classes' constants and the construction are
//! layout (`layout::classes`, `layout::construct_ground_def`, `layout::ground_make`).

use super::store::EntityStore;
use crate::collision::layout::ContactRecord;
use crate::math::vec::{Vec3, Vec4};

/// The ground's flag slots report it present (four slots, one answer).
pub fn present() -> bool {
    true
}

/// The call the ground's make (`layout::ground_make`) makes on the ground it replaces: its deleting destructor.
pub trait Replace {
    fn delete(&mut self, ground: u32);
}

/// The part of the record the box probe writes on a hit that the model stores itself, from the host's 13 floats `out`:
/// words 4..15 (the first four are the vector copy of `out[0..4]`, which the model makes through [`ProbeCalls`]). `owner`
/// is the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    /// Words 4..8: `out[4..8]`.
    pub second: [f32; 4],
    /// Words 8..11: `out[10]`, `out[11]`, `out[9]` (the order the original stores them in).
    pub point: [f32; 3],
    /// Word 13: `out[12]`. Words 11 and 12 are cleared.
    pub depth: f32,
    /// Word 14: the ground.
    pub owner: u32,
}

/// The scatter of the box probe on a hit, with `owner` the ground.
pub fn contact(out: &[f32; 13], owner: u32) -> Contact {
    Contact { second: [out[4], out[5], out[6], out[7]], point: [out[10], out[11], out[9]], depth: out[12], owner }
}

/// The calls the box probe makes. The impl holds the probe frame, which places each call at the original's depth.
pub trait ProbeCalls<E = u32> {
    /// The transform fetches on `a`, then `b`, with `arg` (walks of their own): the two points.
    fn transforms(&mut self, a: E, b: E, arg: u32) -> [Vec3; 2];
    /// The host's box query between the points: its 13 floats on a hit.
    fn query(&mut self, host: u32, points: [Vec3; 2]) -> Option<[f32; 13]>;
    /// The copy of the query's first four floats (`E01Vec4::CopyFrom`).
    fn copy_hit(&mut self) -> Vec4;
}

/// The ground probe on the ground `ground`, with transforms `a` and `b` and the record `d`: the fetch of both
/// transforms, the host's query on them (its 13 floats on a hit), and on a hit the record: the copy of `out[0..4]`,
/// then the scatter ([`contact`]). Returns 1 on a hit, else 0.
pub fn box_probe<S: EntityStore, E: Copy>(
    store: &mut S,
    ground: u32,
    a: E,
    b: E,
    d: &mut ContactRecord,
    calls: &mut impl ProbeCalls<E>,
) -> u32 {
    let identity = store.identity();
    let points = calls.transforms(a, b, identity);
    let host = store.probe_host();
    let Some(out) = calls.query(host, points) else {
        return 0;
    };
    d.set_point(calls.copy_hit());
    d.set_probe(&contact(&out, ground));
    1
}
