//! The walked node value the entity table answers (the walkers stay in `rbr-physics`).

/// A node of a walked tree: its child link and its depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Node {
    pub child: u32,
    pub depth: u32,
}
