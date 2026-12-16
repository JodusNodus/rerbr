//! The collision's boot-built words a step reads and no held block covers ([`crate::store::const_blocks`]): the
//! collect object's extents, as values. (NGP's collision system copies and the wall's root node are stage blocks,
//! `crate::stage::blocks`.)

/// The collect object's extents (`exe_view::COLLECT_OBJECT + 0x30`, three floats): the static initializer's
/// `.rdata` constants (`load::layout::COLLECT_CONSTANTS`, which the boot's `store_statics` copies there), as values
/// (address, value, owner).
pub fn const_words() -> Vec<(u32, u32, &'static str)> {
    let extents = crate::exe_view::COLLECT_OBJECT + 0x30;
    let constant = |at: u32| rbr_formats::exe_data::u32(at).expect("a collect constant is in the exe's data");
    (0..3u32)
        .map(|k| {
            (extents + 4 * k, constant(crate::load::layout::COLLECT_CONSTANTS[k as usize]), "collect object extents")
        })
        .collect()
}
