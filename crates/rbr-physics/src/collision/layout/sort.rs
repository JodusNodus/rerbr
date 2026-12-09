//! E37 event sorting, the event time and the constant getter leaves.

use crate::mem::Mem;

/// CCollisionEvent::Get94 (0x4f3f80) (name ours): the event's time (+0x94).
pub fn event_time(mem: &Mem, event: u32) -> f32 {
    mem.f32(event + 0x94)
}

/// E37Zero4090 (0x4f4090) (name ours): 0.
pub const fn zero() -> u32 {
    0
}

/// E37Get795E14a (0x4f40c0) (name ours): the float at 0x795e14, 1.0.
pub const fn one() -> f32 {
    1.0
}
