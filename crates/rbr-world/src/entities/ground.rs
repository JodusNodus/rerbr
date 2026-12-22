//! The ground contact the box probe reports: the part of the record the model stores itself.
//! Defined here with the entities; `rbr-physics`'s `entities::ground` re-exports it.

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
