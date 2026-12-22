//! The entity frame value the entity table answers (the frame hooks and walks stay in `rbr-physics`).

/// A frame of the entity tree (a frame and an old frame share the layout): the base frame's parent and depth, and the owner
/// entity its hooks forward to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityFrame {
    pub parent: u32,
    pub depth: u32,
    pub owner: u32,
}
