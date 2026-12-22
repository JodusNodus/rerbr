//! The material manager's entries (`CMaterialManager`): where each material's entry lies in the manager
//! the physics definition holds, and the manager's own address. The material objects themselves
//! (`CMaterial`'s construction) stay in `rbr-physics`'s `physics_core::layout::material`, which re-exports
//! these.

/// A material's size (`CMaterial` is 0x160 bytes).
pub const SIZE: u32 = 0x160;

/// The material manager's first entry offset (`+0xc` of the manager).
pub const FIRST_AT: u32 = 0x0c;

/// The materials a `CMaterialManager` holds (`TAGS`), the first at +0xc of the manager.
pub const TAGS: u32 = 0x100;

/// The flag byte of a material, at +0x164 of the manager's entry for it (the material's own +0x158, its flags word).
pub const FLAG_BYTE_AT: u32 = 0x164;

/// The manager's offset in the physics definition (`DEF_MATERIALS` at +0x18).
pub const DEF_MATERIALS_AT: u32 = 0x18;

/// The material manager of the physics definition in `mem` (0 without one).
pub fn manager(mem: &impl crate::store::Raw) -> u32 {
    crate::exe_view::physics_def(mem) + DEF_MATERIALS_AT
}

/// [`tag_entry_with`] with the flag bytes from `mem` (the held stage blocks override them where the image
/// no longer has them; see `rbr-physics`'s `physics_core::layout::material::tag_entry`).
pub fn tag_entry_with(manager: u32, tag: u32, byte: impl Fn(u32) -> u8) -> u32 {
    if tag >= TAGS || (tag != 0 && byte(manager + tag * SIZE + FLAG_BYTE_AT) & 1 == 0) {
        return entry(manager, 0);
    }
    entry(manager, tag)
}

/// The manager's entry for material `tag`, flag or not: where the walk finds the material a key of the manager names
/// (`CBase::Unk34`, the key's word `88 * tag + 3` times four).
pub fn entry(manager: u32, tag: u32) -> u32 {
    manager + FIRST_AT + tag * SIZE
}
