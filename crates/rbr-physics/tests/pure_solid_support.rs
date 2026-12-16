use rbr_physics::mem::Mem;
use rbr_physics::physics_core::layout::CoreView;
use rbr_physics::rigid_body::layout;
use rbr_physics::store::defs::{DefBlocks, Defs};
use std::sync::Arc;

#[test]
fn point_velocity_is_the_cross_with_w_plus_the_velocity_in_three_lanes() {
    let mut mem = Mem::new();
    let (body, point, out) = (0x1000, 0x2000, 0x3000);
    mem.map(body, &[0; 0x400]);
    mem.map(point, &[0; 0x10]);
    mem.map(out, &[0; 0x10]);
    for (k, v) in [1.0f32, 2.0, 3.0].into_iter().enumerate() {
        mem.set_f32(body + 0x140 + 4 * k as u32, v);
    }
    for (k, v) in [0.0f32, 0.0, 1.0].into_iter().enumerate() {
        mem.set_f32(body + 0x190 + 4 * k as u32, v);
    }
    for (k, v) in [0.5f32, 0.25, 0.125].into_iter().enumerate() {
        mem.set_f32(body + 0x1C0 + 4 * k as u32, v);
    }
    for (k, v) in [2.0f32, 2.0, 3.0].into_iter().enumerate() {
        mem.set_f32(point + 4 * k as u32, v);
    }
    mem.set_f32(out + 0xC, 7.0);

    let point = rbr_physics::math::vec::Vec4 { x: 2.0, y: 2.0, z: 3.0, w: 0.0 };
    let v = layout::point_velocity_at(&mem, body, point);

    // (point - pos) = (1, 0, 0); (1, 0, 0) x (0, 0, 1) = (0, -1, 0); plus the velocity.
    assert_eq!([v.x, v.y, v.z], [0.5, -0.75, 0.125]);
}

#[test]
fn def_flag_reads_the_definitions_word_at_plus_1ec() {
    let mut mem = Mem::new();
    let (body, def, car) = (0x1000, 0x2000, 0x400000);
    mem.map(body, &[0; 0x400]);
    mem.map(def, &[0; 0x200]);
    mem.map(car, &[0; 0x1000]);
    mem.map(0x8ef000, &[0; 0x1000]);
    mem.set_u32(car, 0x0073_8b44);
    mem.set_u32(body + 0x34, def);
    let flag = |mem: &mut Mem| {
        let blocks = Defs { blocks: Arc::new(solid_blocks(mem, body)), ..Defs::default() };
        layout::def_flag(&CoreView::new(mem, None).with_defs(Some(&blocks)), body)
    };

    assert!(!flag(&mut mem));
    mem.set_u32(def + 0x1EC, 4);
    assert!(flag(&mut mem));
}

/// The definition block of the body at `body` (its `CSolid::CDef`, at `+0x34`).
fn solid_blocks(mem: &Mem, body: u32) -> DefBlocks {
    let mut blocks = DefBlocks::default();
    blocks.add_solid_def(mem, mem.u32(body + 0x34), rbr_physics::rigid_body::layout::DEF_SIZE);
    blocks
}
