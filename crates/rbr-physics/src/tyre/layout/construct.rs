//! `CopyDefFrom` and the tyre's constructors: `CTyre::CDef`, `CState`, `CSetup`, `CSetupOptions`, `CTyreTypes`.

use crate::mem::Mem;
use crate::physics_core::layout::construct::{REAL_NAME, REAL_VTABLE, UNSIGNED_NAME, UNSIGNED_VTABLE};
use crate::store::records::Words;

use super::DEF;
use crate::ntweak;

/// `CopyDefFrom` (0x534760): the setup's words copied into the def, as (def offset, setup offset). Each is one word of
/// the original's copy, and the records show each word's source. The pairs are the 122 words the original writes.
const DEF_FROM_SETUP: [(u32, u32); 122] = [
    (0x00C, 0x018),
    (0x024, 0x090),
    (0x028, 0x094),
    (0x02C, 0x098),
    (0x044, 0x050),
    (0x048, 0x054),
    (0x04C, 0x058),
    (0x054, 0x060),
    (0x058, 0x064),
    (0x05C, 0x068),
    (0x064, 0x040),
    (0x068, 0x044),
    (0x06C, 0x048),
    (0x074, 0x0A0),
    (0x078, 0x0A4),
    (0x07C, 0x0A8),
    (0x084, 0x0B0),
    (0x088, 0x0B4),
    (0x08C, 0x0B8),
    (0x094, 0x0C0),
    (0x098, 0x0C4),
    (0x09C, 0x0C8),
    (0x0A4, 0x0D0),
    (0x0A8, 0x0D4),
    (0x0AC, 0x0D8),
    (0x0B4, 0x0E0),
    (0x0B8, 0x0E4),
    (0x0BC, 0x0E8),
    (0x0C4, 0x0F0),
    (0x0C8, 0x0F4),
    (0x0CC, 0x0F8),
    (0x0E4, 0x120),
    (0x0E8, 0x124),
    (0x0EC, 0x128),
    (0x144, 0x208),
    (0x148, 0x218),
    (0x14C, 0x228),
    (0x150, 0x238),
    (0x1A4, 0x248),
    (0x1A8, 0x258),
    (0x1AC, 0x268),
    (0x1B0, 0x278),
    (0x1B4, 0x288),
    (0x1B8, 0x298),
    (0x1BC, 0x2A8),
    (0x1C0, 0x2B8),
    (0x1C4, 0x2C8),
    (0x1C8, 0x2D8),
    (0x1CC, 0x2E8),
    (0x1D0, 0x2F8),
    (0x1D4, 0x308),
    (0x1D8, 0x318),
    (0x1DC, 0x328),
    (0x1E0, 0x338),
    (0x204, 0x348),
    (0x208, 0x358),
    (0x20C, 0x368),
    (0x210, 0x378),
    (0x214, 0x388),
    (0x218, 0x398),
    (0x21C, 0x3A8),
    (0x220, 0x3B8),
    (0x224, 0x3C8),
    (0x228, 0x3D8),
    (0x22C, 0x3E8),
    (0x230, 0x3F8),
    (0x234, 0x408),
    (0x238, 0x418),
    (0x23C, 0x428),
    (0x240, 0x438),
    (0x244, 0x448),
    (0x248, 0x458),
    (0x24C, 0x468),
    (0x250, 0x478),
    (0x254, 0x488),
    (0x258, 0x498),
    (0x25C, 0x4A8),
    (0x260, 0x4B8),
    (0x264, 0x4C8),
    (0x268, 0x4D8),
    (0x26C, 0x4E8),
    (0x270, 0x4F8),
    (0x274, 0x508),
    (0x278, 0x518),
    (0x27C, 0x528),
    (0x280, 0x538),
    (0x284, 0x548),
    (0x288, 0x558),
    (0x28C, 0x568),
    (0x290, 0x578),
    (0x294, 0x588),
    (0x298, 0x598),
    (0x29C, 0x5A8),
    (0x2A0, 0x5B8),
    (0x2A4, 0x5C8),
    (0x2A8, 0x5D8),
    (0x2AC, 0x5E8),
    (0x2B0, 0x5F8),
    (0x2B4, 0x608),
    (0x2B8, 0x618),
    (0x2BC, 0x628),
    (0x2C0, 0x638),
    (0x2C4, 0x138),
    (0x2C8, 0x148),
    (0x2CC, 0x158),
    (0x2D0, 0x168),
    (0x2D4, 0x178),
    (0x2D8, 0x188),
    (0x2DC, 0x198),
    (0x2E0, 0x1A8),
    (0x2E4, 0x1B8),
    (0x2E8, 0x1C8),
    (0x2EC, 0x1D8),
    (0x2F0, 0x1E8),
    (0x2F4, 0x1F8),
    (0x2F8, 0x648),
    (0x2FC, 0x658),
    (0x300, 0x668),
    (0x304, 0x678),
    (0x308, 0x688),
    (0x30C, 0x698),
    (0x310, 0x6A8),
];

/// `m_state+0x4c`: the effective radius `copy_def_from` stores in the state, m: the constant 0.315 the original stores at
/// 0x72fca8 (the value the records show).
pub(super) const INITIAL_EFFECTIVE_RADIUS: f32 = 0.315;

/// What `CopyDefFrom` copies into the state, as bit copies: the setup's vertical stiffness (`setup+0x78`) and tread
/// elasticity (`+0x88`), the def's tread coverage after its copy (`def+0xbc`) and the source's air pressure
/// (`src+0x28`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SetupCopies {
    pub vertical_stiffness: f32,
    pub tread_elasticity: f32,
    pub tread_coverage: f32,
    pub air_pressure: f32,
}

/// `CopyDefFrom(src)` (0x534760)'s copy into the def: the setup block (`src+0x2c`) into the def (`this+0x10`), on the
/// image (the def is the image's). Returns the words the state copies after it ([`super::entries::adopt_setup`]).
pub fn copy_setup_into_def(mem: &mut Mem, this: u32, src: u32) -> SetupCopies {
    let def = mem.u32(this + DEF);
    let setup = mem.u32(src + 0x2C);
    for (dst, from) in DEF_FROM_SETUP {
        mem.set_u32(def + dst, mem.u32(setup + from));
    }
    SetupCopies {
        vertical_stiffness: mem.f32(setup + 0x78),
        tread_elasticity: mem.f32(setup + 0x88),
        tread_coverage: mem.f32(def + 0xBC),
        air_pressure: mem.f32(src + 0x28),
    }
}

/// `CopyDefFrom(src)` (0x534760, thiscall, one stack word) on the scratch at `this`, per call: the setup block
/// (`src+0x2c`) is copied into the def (`this+0x10`), the state's copies follow (`this+0x14`), then `DamperUpdateB`
/// runs on the state's gas terms at `m_state+0x60` with input 287. The copies are bit copies, so NaN words move
/// unchanged.
pub fn copy_def_from(mem: &mut Mem, this: u32, src: u32) {
    let copies = copy_setup_into_def(mem, this, src);
    super::with_tyre(mem, this, |view, tyre| super::entries::adopt_setup(view, tyre, copies));
}

/// `CTyre::CDef`'s vtable (`_vftable_`, the first word of the base sub-object).
const DEF_VTABLE: u32 = 0x0074_0B04;
/// `CTyre::CState`'s vtable (`_vftable_`, the base word of the state).
const STATE_VTABLE: u32 = 0x0074_0B7C;
/// `CTyre::CScratch`'s own vtable: the first word the constructor and the destructor write.
pub(super) const SCRATCH_VTABLE: u32 = 0x0074_0BE8;
/// The vtable `Init` leaves on the scratch's sub-block (`m_sub`, `+0x20`), after the rigid body's base init.
pub(super) const SCRATCH_SUB_VTABLE: u32 = 0x0074_0BDC;
/// The name of `CTyre::CDef` in the tweak tree: the `"Tyre"` string the `CBase` constructor stores.
const TYRE_NAME: u32 = 0x0074_0B60;

/// The words `CTyre::CDef::CDef` (0x530c50) writes, as (offset, bits): the base, CReal and CUnsigned sub-objects' labels,
/// vtables and values, and the tyre defaults. The 176 are the words the recorded calls changed; each is the same in
/// every call, and the constructor's callees (0x52f090, 0x52f450, 0x52fea0, 0x52fec0) write nothing else.
const DEF_DEFAULTS: [(u32, u32); 176] = [
    (0x000, DEF_VTABLE),
    (0x004, TYRE_NAME),
    (0x008, 0x00000000),
    (0x010, UNSIGNED_VTABLE),
    (0x014, UNSIGNED_NAME),
    (0x018, 0x00000000),
    (0x01C, 0x00000000),
    (0x020, REAL_VTABLE),
    (0x024, REAL_NAME),
    (0x028, 0x00000001),
    (0x02C, 0x00000000),
    (0x030, REAL_VTABLE),
    (0x034, REAL_NAME),
    (0x038, 0x00000000),
    (0x03C, 0x00000000),
    (0x040, REAL_VTABLE),
    (0x044, REAL_NAME),
    (0x048, 0x00000000),
    (0x04C, 0x00000000),
    (0x050, REAL_VTABLE),
    (0x054, REAL_NAME),
    (0x058, 0x00000000),
    (0x05C, 0x00000000),
    (0x060, REAL_VTABLE),
    (0x064, REAL_NAME),
    (0x068, 0x00000000),
    (0x06C, 0x00000000),
    (0x070, REAL_VTABLE),
    (0x074, REAL_NAME),
    (0x078, 0x00000000),
    (0x07C, 0x00000000),
    (0x080, REAL_VTABLE),
    (0x084, REAL_NAME),
    (0x088, 0x00000000),
    (0x08C, 0x00000000),
    (0x090, REAL_VTABLE),
    (0x094, REAL_NAME),
    (0x098, 0x00000001),
    (0x09C, 0x3BA3D70A),
    (0x0A0, REAL_VTABLE),
    (0x0A4, REAL_NAME),
    (0x0A8, 0x00000000),
    (0x0AC, 0x00000000),
    (0x0B0, REAL_VTABLE),
    (0x0B4, REAL_NAME),
    (0x0B8, 0x00000000),
    (0x0BC, 0x00000000),
    (0x0C0, REAL_VTABLE),
    (0x0C4, REAL_NAME),
    (0x0C8, 0x00000000),
    (0x0CC, 0x00000000),
    (0x0D0, REAL_VTABLE),
    (0x0D4, REAL_NAME),
    (0x0D8, 0x00000001),
    (0x0DC, 0x46C35000),
    (0x0E0, REAL_VTABLE),
    (0x0E4, REAL_NAME),
    (0x0E8, 0x00000001),
    (0x0EC, 0x3C23D70A),
    (0x0F0, REAL_VTABLE),
    (0x0F4, REAL_NAME),
    (0x0F8, 0x00000001),
    (0x0FC, 0x3ACDE32E),
    (0x100, REAL_VTABLE),
    (0x104, REAL_NAME),
    (0x108, 0x00000001),
    (0x10C, 0x40A00000),
    (0x110, 0x3CA3D70A),
    (0x114, 0x44FA0000),
    (0x118, 0x3F800000),
    (0x11C, 0x3FC00000),
    (0x120, 0x44FA0000),
    (0x124, 0x40000000),
    (0x128, 0x41100000),
    (0x12C, 0x44FA0000),
    (0x130, 0x40000000),
    (0x134, 0x00000000),
    (0x138, 0x48127C00),
    (0x13C, 0x48927C00),
    (0x140, 0x48F42400),
    (0x144, 0x3F000000),
    (0x148, 0x3F4CCCCD),
    (0x14C, 0x3F800000),
    (0x150, 0x3F99999A),
    (0x154, 0x47435000),
    (0x158, 0x479C4000),
    (0x15C, 0x47C35000),
    (0x160, 0x47FDE800),
    (0x164, 0x48127C00),
    (0x168, 0x48435000),
    (0x16C, 0x3F000000),
    (0x170, 0x3F4CCCCD),
    (0x174, 0x3F6E147B),
    (0x178, 0x3F866666),
    (0x17C, 0x3F8CCCCD),
    (0x180, 0x3F99999A),
    (0x184, 0x43888000),
    (0x188, 0x43A18000),
    (0x18C, 0x43B08000),
    (0x190, 0x43BF8000),
    (0x194, 0x43C98000),
    (0x198, 0x43D10000),
    (0x19C, 0x43E28000),
    (0x1A0, 0x4402C000),
    (0x1A4, 0x3F733333),
    (0x1A8, 0x3F7AE148),
    (0x1AC, 0x3F7D70A4),
    (0x1B0, 0x3F800000),
    (0x1B4, 0x3F7851EC),
    (0x1B8, 0x3F19999A),
    (0x1BC, 0x3E4CCCCD),
    (0x1C0, 0x3DCCCCCD),
    (0x1C4, 0x3DCCCCCD),
    (0x1C8, 0x3E99999A),
    (0x1CC, 0x3F666666),
    (0x1D0, 0x3F800000),
    (0x1D4, 0x40000000),
    (0x1D8, 0x40800000),
    (0x1DC, 0x41200000),
    (0x1E0, 0x41200000),
    (0x1E4, 0x00000000),
    (0x1E8, 0x44FA0000),
    (0x1EC, 0x453B8000),
    (0x1F0, 0x457A0000),
    (0x1F4, 0x459C4000),
    (0x1F8, 0x45BB8000),
    (0x1FC, 0x460CA000),
    (0x200, 0x469C4000),
    (0x204, 0x00000000),
    (0x208, 0x470F0F00),
    (0x20C, 0x474E3300),
    (0x210, 0x47824200),
    (0x214, 0x47986A80),
    (0x218, 0x47A8DD80),
    (0x21C, 0x47CD1400),
    (0x220, 0x4808B800),
    (0x224, 0x00000000),
    (0x228, 0x472FE600),
    (0x22C, 0x479E4300),
    (0x230, 0x47E51F00),
    (0x234, 0x4819DE00),
    (0x238, 0x4850CC80),
    (0x23C, 0x489C4000),
    (0x240, 0x48C35000),
    (0x244, 0x3F8D4C77),
    (0x248, 0x3F77B02D),
    (0x24C, 0x3F68BA1F),
    (0x250, 0x3F59C422),
    (0x254, 0x3F4ACE14),
    (0x258, 0x3F3BD817),
    (0x25C, 0x3F159C39),
    (0x260, 0x3E84FCA4),
    (0x264, 0x3F99C428),
    (0x268, 0x3F8C77AF),
    (0x26C, 0x3F85D174),
    (0x270, 0x3F800000),
    (0x274, 0x3F7606A5),
    (0x278, 0x3F6C0D4C),
    (0x27C, 0x3F4FCACE),
    (0x280, 0x3EE8BA2D),
    (0x284, 0x3E860A91),
    (0x288, 0x3E62FA01),
    (0x28C, 0x3E4104FA),
    (0x290, 0x3E30EF3B),
    (0x294, 0x3E1D466D),
    (0x298, 0x3E1456CA),
    (0x29C, 0x3E0EFA35),
    (0x2A0, 0x3E099DA0),
    (0x2A4, 0x3E800000),
    (0x2A8, 0x3E4CCCCD),
    (0x2AC, 0x3E23D70A),
    (0x2B0, 0x3E0F5C29),
    (0x2B4, 0x3DF5C28F),
    (0x2B8, 0x3DA3D70A),
    (0x2BC, 0x3D23D70A),
    (0x2C0, 0x3CA3D70A),
];

/// The defaults NGP's patches leave unwritten (the stores at 0x530dd3, 0x530ea2 and 0x530ecc NOPed): 25000, 0.0015708
/// and 5 keep the reals' 0.
const NGP_DEF_WORDS: [(u32, u32); 3] = [(0x0DC, 0), (0x0FC, 0), (0x10C, 0)];

/// The `CTyre::CDef` constructor's load axis (def+0x1e4, 8 entries) and pressure axis (def+0x134, 4) from
/// [`DEF_DEFAULTS`]: the axes a tyre definition keeps before NGP's init scales them (`ngp::layout::car_init::tyre`).
pub fn def_axes() -> ([f32; 8], [f32; 4]) {
    let word = |at: u32| DEF_DEFAULTS.iter().find(|&&(o, _)| o == at).map(|&(_, w)| f32::from_bits(w)).unwrap_or(0.0);
    (std::array::from_fn(|k| word(0x1E4 + 4 * k as u32)), std::array::from_fn(|k| word(0x134 + 4 * k as u32)))
}

/// `CTyre::CDef::CDef` (0x530c50, thiscall, no stack words) on the def at `this`: writes the defaults, without the
/// three NGP removes. The original returns `this` in eax.
pub fn construct_def<W: Words + ?Sized>(mem: &mut W, this: u32) {
    for (at, bits) in DEF_DEFAULTS {
        mem.set_u32(this + at, bits);
    }
    for (at, bits) in NGP_DEF_WORDS {
        mem.set_u32(this + at, bits);
    }
}

/// `CTyre::CState::CState` (0x531500) writes, as (offset, bits). The three stack words are not stored. Every word is the
/// same in each recorded call; the constructor's callees write only inside the state.
const STATE_DEFAULTS: [(u32, u32); 76] = [
    (0x000, STATE_VTABLE),
    (0x004, TYRE_NAME),
    (0x008, 0x00000000),
    (0x00C, 0x00000000),
    (0x010, UNSIGNED_VTABLE),
    (0x014, UNSIGNED_NAME),
    (0x018, 0x00000000),
    (0x01C, 0x00000000),
    (0x020, UNSIGNED_VTABLE),
    (0x024, UNSIGNED_NAME),
    (0x028, 0x00000001),
    (0x02C, 0x00000000),
    (0x030, 0x00000000),
    (0x034, 0x00000000),
    (0x038, 0x00000000),
    (0x03C, 0x00000000),
    (0x040, 0x00000000),
    (0x044, 0x00000000),
    (0x048, 0x00000000),
    (0x04C, 0x00000000),
    (0x050, 0x00000000),
    (0x054, 0x00000000),
    (0x058, 0x00000000),
    (0x05C, 0x00000000),
    (0x060, 0x3B8132F6),
    (0x064, 0x43A69333),
    (0x068, 0x486A6000),
    (0x06C, 0x3ACDE32E),
    (0x070, 0x00000000),
    (0x074, 0x00000000),
    (0x080, 0x00000000),
    (0x084, 0x00000000),
    (0x088, 0x00000000),
    (0x08C, 0x00000000),
    (0x090, 0x00000000),
    (0x094, 0x00000001),
    (0x098, 0x00000000),
    (0x09C, 0x00000000),
    (0x0A0, 0x00000001),
    (0x0A4, 0x00000000),
    (0x0A8, 0x00000000),
    (0x0AC, 0x00000001),
    (0x0B0, 0x00000000),
    (0x0B4, 0x00000000),
    (0x0B8, 0x00000001),
    (0x0BC, 0x00000000),
    (0x0C0, 0x00000000),
    (0x0C4, 0x00000001),
    (0x0C8, 0x00000000),
    (0x0CC, 0x43A91333),
    (0x0D0, 0x43A91333),
    (0x0D4, 0x43A91333),
    (0x0D8, 0x43A91333),
    (0x0DC, 0x43A91333),
    (0x0E0, 0x43A91333),
    (0x0E4, 0x43A91333),
    (0x0E8, 0x43A91333),
    (0x0EC, 0x43A91333),
    (0x0F0, 0x43A91333),
    (0x0F4, 0x43A91333),
    (0x0F8, 0x43A91333),
    (0x0FC, 0x43A91333),
    (0x100, 0x43A91333),
    (0x104, 0x43A91333),
    (0x108, 0x43A91333),
    (0x10C, 0x43A91333),
    (0x110, 0x43A91333),
    (0x114, 0x43A91333),
    (0x118, 0x43A91333),
    (0x11C, 0x43A91333),
    (0x120, 0x43A91333),
    (0x124, 0x43A91333),
    (0x128, 0x43A91333),
    (0x12C, 0x43A91333),
    (0x130, 0x43A91333),
    (0x134, 0x00000000),
];

/// `CTyre::CSetup`'s vtable (0x72e624) and `CTyre::CTyreTypes`' (0x72e674).
const SETUP_VTABLE: u32 = 0x0072_E624;
const TYRE_TYPE_VTABLE: u32 = 0x0072_E674;
/// The setup's word after its reals: the tyre type `CopyDefFrom` copies from.
const SETUP_TYPE: u32 = 0x2C;

/// `CTyre::CSetup::CSetup` (0x47bd60) on the setup at `this`: an unnamed tweak, its vtable, the unsigned at +0xc and
/// the real at +0x1c (`Pressure`). The tyre type word (+0x2c) is not the constructor's.
pub fn construct_setup<W: Words + ?Sized>(mem: &mut W, this: u32) {
    ntweak::construct_base(mem, this, 0);
    mem.set_u32(this, SETUP_VTABLE);
    ntweak::construct_unsigned(mem, this + 0xC);
    ntweak::construct_real(mem, this + 0x1C);
}

/// `CTyre::CSetupOptions`'s vtable (0x72e8b4).
const OPTIONS_VTABLE: u32 = 0x0072_E8B4;

/// `CTyre::CSetupOptions::CSetupOptions` (0x47da30) on the options at `this`: an unnamed tweak, its vtable, and the
/// `Pressure` range (`E13RealTriple`: `Min`, `Max`, `Step`) from +0xc.
pub fn construct_options<W: Words + ?Sized>(mem: &mut W, this: u32) {
    ntweak::construct_base(mem, this, 0);
    mem.set_u32(this, OPTIONS_VTABLE);
    for at in (0xC..0x3C).step_by(0x10) {
        ntweak::construct_real(mem, this + at);
    }
}

/// The tyre type of the setup at `this`, as the setup's emit (0x48e620) stores it before the car copies the setup.
pub fn set_setup_type(mem: &mut Mem, this: u32, tyre_type: u32) {
    mem.set_u32(this + SETUP_TYPE, tyre_type);
}

/// `CTyre::CTyreTypes::CTyreTypes` (0x47c040) on the tyre type at `this`: an unnamed tweak, its vtable, the unsigned at
/// +0xc (`Type`), then reals from +0x1c to +0x69c, 0x10 apart (single ones and arrays, all zero).
pub fn construct_tyre_type<W: Words + ?Sized>(mem: &mut W, this: u32) {
    ntweak::construct_base(mem, this, 0);
    mem.set_u32(this, TYRE_TYPE_VTABLE);
    ntweak::construct_unsigned(mem, this + 0xC);
    for at in (0x1C..=0x69C).step_by(0x10) {
        ntweak::construct_real(mem, this + at);
    }
}

/// `CTyre::CState::CState(a, b, c)` (0x531500, thiscall, `ret 0xC`) on the state at `this`: writes the defaults.
pub fn construct_state(mem: &mut Mem, this: u32) {
    for (at, bits) in STATE_DEFAULTS {
        mem.set_u32(this + at, bits);
    }
}
