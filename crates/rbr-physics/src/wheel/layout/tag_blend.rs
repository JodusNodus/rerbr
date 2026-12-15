//! NGP's rewrite of `E51Wheel::M3D230` (`0x1005e8a0`, in `M3D460`'s call at `0x53d49d`): the blend of the tyre block's
//! two material tags, [`crate::wheel::tag_blend`].

use crate::physics_core::layout::material::tag_entry_with;
use crate::wheel::layout::WheelStore;
use crate::wheel::layout::{
    BLOCK_BLEND, BLOCK_INPUT, BLOCK_PHASE, BLOCK_TAG_1, BLOCK_TAG_2, BLOCK_TOTAL, BLOCK_WEIGHT, DEF_MATERIALS,
    MAT_GAIN, MAT_LERP_A, MAT_LERP_B, MAT_PERIOD, RAY_BLOCK_WORDS,
};
use crate::wheel::tag_blend::{blend, Material};

/// The physics definition (`g_1659b6c`); NGP skips the blend while it is 0.
const PHYSICS_DEF: u32 = 0x0165_9b6c;
/// The second tag NGP replaces with the first.
const TAG_SAME: u32 = 0xfe;

/// A material's entry: the period (`+0xd8`) and gain (`+0xc8`), and the two lerped values (`+0x18`, `+0xb8`).
fn load_material(mem: &impl WheelStore, entry: u32) -> Material {
    Material {
        period: mem.material_f32(entry + MAT_PERIOD),
        gain: mem.material_f32(entry + MAT_GAIN),
        blend_value: mem.material_f32(entry + MAT_LERP_A),
        total_value: mem.material_f32(entry + MAT_LERP_B),
    }
}

/// `0x1005e8a0` on the block's words: the tag remap, the materials' lookup (the exe's `Tag520940`) and the blend,
/// stored at `+0x54` and `+0x58`. Its eax (the C runtime's leftovers) is not modelled.
pub fn update(mem: &impl WheelStore, blk: &mut [u32; RAY_BLOCK_WORDS]) {
    let def = mem.u32(PHYSICS_DEF);
    if def == 0 {
        return;
    }
    let manager = def + DEF_MATERIALS;
    let tag_1 = blk[(BLOCK_TAG_1 / 4) as usize];
    let mut tag_2 = blk[(BLOCK_TAG_2 / 4) as usize];
    if tag_2 == TAG_SAME {
        tag_2 = tag_1;
        blk[(BLOCK_TAG_2 / 4) as usize] = tag_2;
    }
    let materials =
        [tag_1, tag_2].map(|tag| load_material(mem, tag_entry_with(manager, tag, |at| mem.material_u8(at))));
    let (blend, total) = blend(
        materials,
        f32::from_bits(blk[(BLOCK_WEIGHT / 4) as usize]),
        f32::from_bits(blk[(BLOCK_INPUT / 4) as usize]),
        f32::from_bits(blk[(BLOCK_PHASE / 4) as usize]),
    );
    blk[(BLOCK_BLEND / 4) as usize] = blend.to_bits();
    blk[(BLOCK_TOTAL / 4) as usize] = total.to_bits();
}
