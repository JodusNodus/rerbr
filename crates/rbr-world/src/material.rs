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

/// A material entry's words the wheel and the world read: the static and kinetic friction (`myStatic`, `myKinetic`:
/// the tyre scratch's `+0x48`/`+0x58` above its material block at `+0x1a0`, `tyre::layout::frame`'s copied words),
/// the soil thickness (`SoilThickness`, scratch `+0xb8` above the block) and the wetness (`WaterFactor`, scratch
/// `+0xe8` above the block; the wheel's `blend_ops` blends these entry words, `wheel::layout::host`), and the
/// surface class (the `CUnsigned` value, read by `CWheel::Unk9900` at `+0x148`).
pub const STATIC_AT: u32 = 0x48;
pub const KINETIC_AT: u32 = 0x58;
pub const SOIL_AT: u32 = 0xb8;
pub const WATER_FACTOR_AT: u32 = 0xe8;
pub const CLASS_AT: u32 = 0x148;

/// `CMaterialManager::Tag520940` (0x520940): the entry of material `tag`, which is the first entry for tag 0, for a tag
/// out of range, and for a material whose flag byte has bit 0 clear. The manager's `Tag520940` is its only user of
/// the flag byte.
pub fn tag_entry<R: crate::store::Raw + ?Sized>(mem: &R, manager: u32, tag: u32) -> u32 {
    tag_entry_with(manager, tag, |at| mem.u8(at))
}
