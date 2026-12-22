//! The stage's drive line: the road's centre line as control points (position, tangent, distance along the road),
//! sampled as a cubic Hermite spline. The pure parts are here; the table in memory is `layout::drive_line`.

use crate::math::vec::{Vec3, Vec4};
use crate::stage::store::StageStore;

/// The original table's capacity in control points (a longer line is ours, `layout::drive_line`).
pub const MAX_POINTS: u32 = 10000;

const ZERO: Vec4 = Vec4 { x: 0.0, y: 0.0, z: 0.0, w: 0.0 };

/// One control point: its position, the tangent to the next point, the distance along the road, and a tag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriveLinePoint {
    pub position: Vec4,
    pub tangent: Vec4,
    pub distance: f32,
    pub tag: u32,
}

/// `acc + v * s`, lane by lane: a multiply then an add (two f32 roundings, no fused multiply-add).
fn scale_add(s: f32, v: Vec4, acc: Vec4) -> Vec4 {
    Vec4 { x: v.x * s + acc.x, y: v.y * s + acc.y, z: v.z * s + acc.z, w: v.w * s + acc.w }
}

/// The cubic Hermite spline from `p0` to `p1` with the tangents `v0` and `v1`, at `t` in `0..1`:
/// `p0 + v0 t + c2 t^2 + c3 t^3`, with `c2 = -3 p0 + 3 p1 - 2 v0 - v1` and `c3 = 2 p0 - 2 p1 + v0 + v1`.
pub fn hermite(p0: Vec4, v0: Vec4, p1: Vec4, v1: Vec4, t: f32) -> Vec4 {
    let c3 = [(2.0, p0), (-2.0, p1), (1.0, v0), (1.0, v1)].into_iter().fold(ZERO, |acc, (s, v)| scale_add(s, v, acc));
    let c2 = [(-3.0, p0), (3.0, p1), (-2.0, v0), (-1.0, v1)].into_iter().fold(ZERO, |acc, (s, v)| scale_add(s, v, acc));
    let mut power = t * t;
    let out = scale_add(t, v0, p0);
    let out = scale_add(power, c2, out);
    power *= t;
    scale_add(power, c3, out)
}

/// The distance at the position `x` along `n` control points whose distances are `distance(k)`: the point at
/// `idx = floor(x)` and the next one, interpolated by `x - idx` (f32 at each step); the last point gives its own
/// distance. None when `idx` is outside `0..n` (or x is NaN): the original calls its assert there, so a port
/// declines.
pub fn interpolate_distance(n: u32, distance: impl Fn(u32) -> f32, x: f32) -> Option<f32> {
    let floor = x.floor();
    if !(floor >= 0.0 && floor < n as f32) {
        return None;
    }
    let idx = floor as u32;
    let first = distance(idx);
    if idx + 1 >= n {
        return Some(first);
    }
    let frac = (x as f64 - idx as f64) as f32;
    Some(first + (distance(idx + 1) - first) * frac)
}

/// The count of entries at `this`.
pub const COUNT_AT: u32 = 0x0007_5310;
/// The original table's capacity (`DRIVELINE_MAX_N_CTLPOINTS`).
pub const MAX_ENTRIES: u32 = MAX_POINTS;
/// The stride of one entry in the table (`0x30` bytes).
pub const STRIDE: u32 = 0x30;
/// Ours: the entries from [`MAX_ENTRIES`] sit this far past the original's place, after the count's 16 bytes.
const OVERFLOW_SHIFT: u32 = 0x10;
/// Ours: the indices below this are a long line's; larger ones (a wrapped negative index) address as the original's.
const OVERFLOW_END: u32 = 1 << 20;
/// The block `CreateDriveLine` allocates (the table, the count and the words past it).
const BLOCK_SIZE: u32 = 0x75330;

/// The address of entry `k`'s fields, `this + 0x30k + 0x10`, and from [`MAX_ENTRIES`] past the count (ours). The index
/// wraps as the original's 32-bit one does.
pub fn entry_at(this: u32, k: u32) -> u32 {
    let shift = if (MAX_ENTRIES..OVERFLOW_END).contains(&k) { OVERFLOW_SHIFT } else { 0 };
    this.wrapping_add(k.wrapping_mul(STRIDE)).wrapping_add(0x10 + shift)
}

/// The entries a table of `count` holds: the original's 10000, or for a longer line (ours) its own and one past them,
/// which `store_drive_line` fills as the original fills those past its count.
pub fn entries_held(count: u32) -> u32 {
    if count <= MAX_ENTRIES {
        MAX_ENTRIES
    } else {
        count + 1
    }
}

/// The bytes of the block for a table of `count` entries: the original's, or for a longer line (ours) to its last
/// held entry and the distance past it that `last` may read.
pub fn block_size(count: u32) -> u32 {
    if count <= MAX_ENTRIES {
        BLOCK_SIZE
    } else {
        entry_at(0, entries_held(count)) + 0x20
    }
}

/// `CDriveLine::BlendB` (0x50a650): the point on the spline between entries `idx` and `idx + 1` at `t`.
pub fn spline_at<S: StageStore + ?Sized>(line: &S, this: u32, idx: i32, t: f32) -> Vec4 {
    let (k, next) = (idx as u32, (idx as u32).wrapping_add(1));
    let (p0, v0) = (line.line_position(this, k), line.line_tangent(this, k));
    let (p1, v1) = (line.line_position(this, next), line.line_tangent(this, next));
    hermite(p0, v0, p1, v1, t)
}

/// `CDriveLine::Sample` (0x50b180): the point at the distance `d`. The first entry from 1 whose distance is above `d`
/// (`comiss`+`ja`: a NaN `d` finds none) gives the spline from the entry before it at `(d - d0) / (d1 - d0)`; with
/// none, the last entry's position (an empty table's reads `this - 0x20`).
pub fn sample<S: StageStore + ?Sized>(line: &S, this: u32, d: f32) -> Vec4 {
    let n = line.line_count(this);
    for k in 1..n {
        let d1 = line.line_distance(this, k);
        if d1 > d {
            let d0 = line.line_distance(this, k - 1);
            return spline_at(line, this, (k - 1) as i32, (d - d0) / (d1 - d0));
        }
    }
    line.line_position(this, n.wrapping_sub(1))
}

/// `CDriveLine::Last` (0x50ad40): the distance of the last entry, entry `count - 1`. The original traps on an empty
/// table.
pub fn last_distance<S: StageStore + ?Sized>(line: &S, this: u32) -> f32 {
    let n = line.line_count(this);
    assert!(n > 0, "CDriveLine::Last on an empty table (the original traps)");
    line.line_distance(this, n - 1)
}

/// The lane verdict (`d` is the car's position less the drive line's point at its lane). It is 1 when the car is
/// within 2 m of that point. Otherwise it is 1 when the dot of the world-frame `(0, -1, 0)` (`to_world`, the car's
/// transform to the world) and the unit `d` is at most 0.35, else 0. The comparisons take the 1 side for a NaN.
pub fn lane_verdict(d: Vec3, to_world: impl FnOnce(Vec3) -> Vec3) -> u32 {
    let len = d.length3();
    if !(len > 2.0) {
        return 1;
    }
    let inv = 1.0 / len;
    let n = Vec3 { x: d.x * inv, y: d.y * inv, z: d.z * inv };
    let out = to_world(Vec3 { x: 0.0, y: -1.0, z: 0.0 });
    let dot = out.z * n.z + out.y * n.y + out.x * n.x;
    u32::from(!(dot > 0.35))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_of_10000_entries_or_fewer_is_the_original_s() {
        assert_eq!(entry_at(0x100, 0), 0x110);
        assert_eq!(entry_at(0x100, MAX_ENTRIES - 1), 0x100 + COUNT_AT - STRIDE);
        // Wrapped negative indices address as the original's 32-bit index does.
        assert_eq!(entry_at(0x100, u32::MAX), 0x100 - 0x20);
        assert_eq!(entry_at(0x100, 0x7fff_ffff), 0x100u32.wrapping_add(0x7fff_ffffu32.wrapping_mul(STRIDE)) + 0x10);
        assert_eq!(entries_held(0), MAX_ENTRIES);
        assert_eq!(entries_held(MAX_ENTRIES), MAX_ENTRIES);
        assert_eq!(block_size(1711), 0x75330);
        assert_eq!(block_size(MAX_ENTRIES), 0x75330);
    }

    #[test]
    fn a_longer_line_carries_on_after_the_count() {
        assert_eq!(entry_at(0, MAX_ENTRIES), COUNT_AT + 0x10);
        assert_eq!(entry_at(0, MAX_ENTRIES + 1), COUNT_AT + 0x10 + STRIDE);
        assert_eq!(entries_held(MAX_ENTRIES + 1), MAX_ENTRIES + 2);
        assert_eq!(block_size(MAX_ENTRIES + 1), COUNT_AT + 0x10 + 2 * STRIDE + 0x20);
    }
}
