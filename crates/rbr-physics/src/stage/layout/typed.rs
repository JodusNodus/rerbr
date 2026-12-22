//! The typed stage's image side ([`crate::stage::typed`]): its lift from the image after the load, its owned bytes,
//! and [`StageView`], the stage's store over it. Nothing lowers it: the step only reads these tables.
//!
//! The drive line is the table `DRIVE_LINE` names, entries and count (`line + 0x10 .. line + COUNT_AT + 4`, and a longer
//! line's entries past the count, `engine_driveline::layout::drive_line`); the
//! material table is `MATERIAL_TABLE`'s slots, slot address and count, with the 256 bytes of each sheet a slot names.
//! A read the typed stage does not hold (an index past the table, another table's address, a sheet the image did not
//! have) reads the image, which a step leaves as the load did.

#[cfg(test)]
use crate::engine_driveline::drive_line::DriveLinePoint;
use crate::engine_driveline::layout::entries_held;
use crate::entities::layout::SLOT_SIZE;
use crate::entities::store::SlotLookup;
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::stage::store::StageStore;
use crate::stage::typed::Stage;

use rbr_world::stage::typed::SLOTS;

/// A drive line entry's bytes, from `entry_at`: position, tangent, distance, tag, two spare words.
/// The typed stage lifted from `mem`, compared with `mem` on every byte it holds: their count, or the first byte that
/// differs.
pub use rbr_world::stage::typed::StageView;

fn bits(v: Vec4) -> [u32; 4] {
    [v.x, v.y, v.z, v.w].map(f32::to_bits)
}

pub fn round_trip(mem: &Mem) -> Result<usize, String> {
    let mut bytes = 0;
    for (range, name, typed) in Stage::lift(mem).parts(true) {
        let image = mem.read(range.start, typed.len());
        if let Some(k) = (0..typed.len()).find(|&k| typed[k] != image[k]) {
            return Err(format!("{name} +{k:#x}: typed {:#04x}, image {:#04x}", typed[k], image[k]));
        }
        bytes += typed.len();
    }
    Ok(bytes)
}

/// Runs `run` on the stage's store over `typed`'s stage, the image for the words it does not hold.
pub fn on_stage<T>(typed: &crate::store::typed::Typed, mem: &Mem, run: impl FnOnce(&StageView) -> T) -> T {
    run(&StageView::new(Some(&typed.stage), mem).with_drive_line(typed.drive_line))
}

/// Every query of the typed stage lifted from `mem` against the same query on `mem`: each drive line entry's position,
/// tangent and distance and the count, each slot lookup and each slot's 256 texels (past the table both read the
/// image). Their bytes compared, or the first query that differs.
pub fn differential(mem: &Mem) -> Result<usize, String> {
    let stage = Stage::lift(mem);
    let view = StageView::new(Some(&stage), mem);
    let mut bytes = 0;
    let mut same = |what: &dyn Fn() -> String, typed: &[u32], image: &[u32]| {
        bytes += 4 * typed.len();
        (typed == image).then_some(()).ok_or_else(|| format!("{}: typed {typed:#x?}, image {image:#x?}", what()))
    };
    if let Some((line, _)) = &stage.line {
        let line = *line;
        same(&|| "drive line count".into(), &[view.line_count(line)], &[mem.line_count(line)])?;
        for k in 0..entries_held(mem.line_count(line)) {
            let what = || format!("drive line entry {k}");
            same(&what, &bits(view.line_position(line, k)), &bits(mem.line_position(line, k)))?;
            same(&what, &bits(view.line_tangent(line, k)), &bits(mem.line_tangent(line, k)))?;
            same(&what, &[view.line_distance(line, k).to_bits()], &[mem.line_distance(line, k).to_bits()])?;
        }
    }
    if let Some((table, m)) = &stage.materials {
        let lookup = |s: SlotLookup| match s {
            SlotLookup::NoTable => [0, 0],
            SlotLookup::OutOfRange => [1, 0],
            SlotLookup::At(at) => [2, at],
        };
        for index in 0..=u8::MAX {
            let (typed, image) = (view.material_slot(*table, index), mem.material_slot(*table, index));
            same(&|| format!("material slot {index}"), &lookup(typed), &lookup(image))?;
        }
        for k in 0..SLOTS {
            let slot = table + SLOT_SIZE * k;
            if m.slots[k as usize].high != 0 && m.sheets[k as usize].is_none() {
                continue; // a sheet the image does not have: both would read unmapped bytes
            }
            for (column, row) in (0..16).flat_map(|r| (0..16).map(move |c| (c, r))) {
                let what = || format!("material slot {k} texel {column},{row}");
                same(&what, &[view.material_texel(slot, column, row)], &[mem.material_texel(slot, column, row)])?;
            }
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_driveline::layout::MAX_ENTRIES;
    use crate::engine_driveline::store::EngineTables;
    use crate::entities::material_table::{MaterialEntry, MaterialTable};
    use crate::stage::layout::{DRIVE_LINE, MATERIAL_TABLE};
    use rbr_world::stage::material::SLOT_DATA;
    use rbr_world::stage::typed::{ENTRY_BYTES, LINE_END, LINE_START, SHEET_BYTES, TABLE_BYTES};

    /// A stage of three drive line points and two material sheets, as the load stores them.
    fn image() -> Mem {
        let mut mem = Mem::new();
        let line = 0x10_0000;
        mem.map(line, &vec![0; (LINE_END + 0x20) as usize]);
        mem.set_u32(DRIVE_LINE, line);
        let point = |k: u32| DriveLinePoint {
            position: Vec4 { x: k as f32, y: 2.0 * k as f32, z: 1.0, w: 0.0 },
            tangent: Vec4 { x: 1.0, y: 2.0, z: 0.0, w: 0.0 },
            distance: 10.0 * k as f32,
            tag: k,
        };
        mem.store_drive_line(line, &[point(0), point(1), point(2)]);
        mem.map(MATERIAL_TABLE, &[0; TABLE_BYTES as usize]);
        let sheets = 0x20_0000;
        mem.map(sheets, &(0..=255).chain((0..=255).rev()).collect::<Vec<u8>>());
        let entries = [0, 1].map(|k| MaterialEntry { tag: k, low: 16, high: sheets + 0x100 * k as u32 });
        crate::entities::layout::store_material_table(
            &mut mem,
            MATERIAL_TABLE,
            &MaterialTable::build(MATERIAL_TABLE, &entries),
        );
        mem
    }

    #[test]
    fn the_typed_stage_holds_the_image_s_bytes_and_answers_as_the_image() {
        let mem = image();
        assert_eq!(round_trip(&mem), Ok((LINE_END - LINE_START + TABLE_BYTES + 2 * SHEET_BYTES) as usize));
        let compared = differential(&mem).unwrap();
        assert_eq!(compared, 4 + 4 * 9 * MAX_ENTRIES as usize + 4 * 2 * 256 + 4 * 256 * 256);
        let stage = Stage::lift(&mem);
        let view = StageView::new(Some(&stage), &mem);
        assert_eq!(view.line_distance(0x10_0000, 2), 20.0);
        assert_eq!(view.material_texel(MATERIAL_TABLE + 8, 1, 2), 255 - 33);
        assert_eq!(view.material_slot(MATERIAL_TABLE, 2), SlotLookup::OutOfRange);
    }

    #[test]
    fn a_line_over_10000_entries_carries_on_past_the_count() {
        use crate::engine_driveline::layout::{block_size, last_distance, sample};
        let n = 12_000;
        let line = 0x10_0000;
        let mut mem = Mem::new();
        mem.map(line, &vec![0; block_size(n) as usize]);
        mem.set_u32(DRIVE_LINE, line);
        let points: Vec<_> = (0..n)
            .map(|k| DriveLinePoint {
                position: Vec4 { x: 2.5 * k as f32, y: 0.0, z: 0.0, w: 0.0 },
                tangent: Vec4 { x: 2.5, y: 0.0, z: 0.0, w: 0.0 },
                distance: 2.5 * k as f32,
                tag: 0,
            })
            .collect();
        mem.store_drive_line(line, &points);
        assert_eq!(mem.line_count(line), n);
        assert_eq!(mem.line_distance(line, n), -1.0, "the entry past a long line is filled as the original's are");
        assert_eq!(last_distance(&mem, line), 2.5 * (n - 1) as f32);
        assert_eq!(sample(&mem, line, 27_501.25).x, 27_501.25);

        let held = 10_000 * ENTRY_BYTES + 4 + (n as usize + 1 - 10_000) * ENTRY_BYTES;
        assert_eq!(round_trip(&mem), Ok(held));
        differential(&mem).unwrap();
        let stage = Stage::lift(&mem);
        assert_eq!(StageView::new(Some(&stage), &mem).line_distance(line, 11_000), 27_500.0);
        let names: Vec<_> = stage.owned().into_iter().map(|(_, name)| name).collect();
        assert_eq!(names, ["drive line", "drive line past entry 10000"]);
    }

    #[test]
    fn owned_ranges_merge_a_sheet_two_slots_name() {
        let mut mem = image();
        mem.set_u32(MATERIAL_TABLE + 8 + SLOT_DATA, 0x20_0080);
        let owned = Stage::lift(&mem).owned();
        let sheets: Vec<_> =
            owned.iter().filter(|(_, n)| n.starts_with("material sheet")).map(|(r, _)| (r.start, r.end)).collect();
        assert_eq!(sheets, [(0x20_0000, 0x20_0180)]);
    }
}
