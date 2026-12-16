//! Read-only snapshots for the tyre lab's text probe and binary footprint captures.

use super::state;
use crate::car_body::layout::wheel_list_at;
use crate::mem::Mem;
use crate::physics_core::layout::material;
use crate::step::runner::{Runner, CAR_PTR};
use crate::tyre::layout::{material_word, Frame, TyreDef, DEF, DEF_DEBUG_ID, SPEED, STATE};
use crate::wheel::layout::{
    BLOCK_TAG_1, BLOCK_TAG_2, BLOCK_WEIGHT, CAR, DEF_MATERIALS, END_SPIN_RATE, RAY_CENTRE, TYRE_SCRATCH,
};

/// A material's flags byte (`CBitField` at +0x14c, value at +0xc).
const MAT_FLAGS: u32 = 0x158;
/// The footprints the tyre lab maps back, including the contact record's angle at +0x5ac.
const SCRATCH_LEN: u32 = 0x600;
const STATE_LEN: u32 = 0x200;
const DEF_LEN: u32 = crate::store::defs::TYRE_SETUP_BYTES;
const WEAR_LEN: u32 = 32;
const RECORD_LEN: u32 = 0x600;
const NGP_FILE_BASE: u32 = 0x1000_0000;
const NGP_BASE: u32 = crate::ngp::layout::runtime::BASE;
/// NGP's complete `.data`, followed by its per-car thermal scalars as running addresses.
const NGP_DATA: (u32, usize) = (0x1017_1000 - NGP_FILE_BASE + NGP_BASE, 0x7000);
const NGP_AIR: u32 = 0x1017_1adc - NGP_FILE_BASE + NGP_BASE;
const NGP_RELAX: u32 = 0x1017_1478 - NGP_FILE_BASE + NGP_BASE;
const NGP_FACTOR0: u32 = 0x1017_1470 - NGP_FILE_BASE + NGP_BASE;
const NGP_FACTOR1: u32 = 0x1017_1474 - NGP_FILE_BASE + NGP_BASE;

/// The selected material entry words printed by the tyre probe, before tag fallback or blending.
pub struct TyreProbeMaterial {
    pub values: [f32; 6],
    pub words: [u32; 2],
    pub flags: u8,
}

/// One wheel's frame, centre-ray materials and tyre-type surface tables for the text probe.
pub struct TyreProbeWheel {
    pub scratch: u32,
    pub definition: u32,
    pub frame: Frame,
    pub block_tags: [u32; 2],
    pub block_weight: f32,
    /// Entries for the first tag, the second tag, then tag zero.
    pub materials: [TyreProbeMaterial; 3],
    /// The copied material's friction, soil, water and rolling terms in the lab's column order.
    pub blended_material: [f32; 9],
    pub type_word: u32,
    /// Base friction, wet slope and wear factor, by surface class.
    pub classes: [[f32; 3]; 6],
    pub design_wetness: f32,
}

/// The car and its four tyre probe frames. Addresses are diagnostic labels for the lab's captures.
pub struct TyreProbeFrame {
    pub car: u32,
    pub wheels: [TyreProbeWheel; 4],
}

/// The text probe's inputs after a step. Held tyre state is read directly, without lowering the image.
pub fn tyre_probe(runner: &Runner) -> TyreProbeFrame {
    state(runner, |s| TyreProbeFrame {
        car: s.car,
        wheels: std::array::from_fn(|k| {
            let wheel = s.wheels()[k];
            let mem = &s.consts;
            let scratch = wheel + TYRE_SCRATCH;
            // The held tyre's setup pointer where held (the scratch's image word is retired), else the image's.
            let definition =
                s.held.map_or_else(|| mem.u32(scratch + DEF), |t| crate::tyre::layout::car::def_pointer(t, scratch));
            let def =
                s.held.and_then(|t| t.defs.tyre(definition)).copied().unwrap_or_else(|| TyreDef::lift(mem, definition));
            // The centre block's words from the held wheel (its image words are retired), else the image's.
            let centre = s
                .held
                .and_then(|t| t.car.wheels.wheels[k].as_ref().map(|(_, wheel)| wheel.borrow().ray_centre))
                .unwrap_or_else(|| {
                    let block = wheel + RAY_CENTRE;
                    std::array::from_fn(|i| mem.u32(block + 4 * i as u32))
                });
            let block_tags = [centre[(BLOCK_TAG_1 / 4) as usize], centre[(BLOCK_TAG_2 / 4) as usize]];
            let manager = crate::exe_view::physics_def(mem) + DEF_MATERIALS;
            // The material manager's words are the stage blocks' (retired from the image), else the image's.
            let manager_word = |at: u32| s.held.and_then(|t| t.stage_blocks.get(at)).unwrap_or_else(|| mem.u32(at));
            let materials = [block_tags[0], block_tags[1], 0].map(|tag| {
                let entry = material::entry(manager, tag);
                TyreProbeMaterial {
                    values: [0x48, 0x58, 0x68, 0x78, 0xE8, 0xF8].map(|off| f32::from_bits(manager_word(entry + off))),
                    words: [0x144, 0x148].map(|off| manager_word(entry + off)),
                    flags: (manager_word((entry + MAT_FLAGS) & !3) >> (8 * ((entry + MAT_FLAGS) & 3))) as u8,
                }
            });
            let frame = s.tyre(wheel);
            let blended_material = [0x48, 0x58, 0x68, 0x78, 0x88, 0x98, 0xB8, 0xE8, 0xF8]
                .map(|off| f32::from_bits(material_word(&frame.scratch, off / 4)));
            TyreProbeWheel {
                scratch,
                definition,
                frame,
                block_tags,
                block_weight: f32::from_bits(centre[(BLOCK_WEIGHT / 4) as usize]),
                materials,
                blended_material,
                type_word: def.tyre_type,
                classes: std::array::from_fn(|k| [def.base_friction[k], def.wet_slope[k], def.wear_factor[k]]),
                design_wetness: def.design_wetness,
            }
        }),
    })
}

/// The addresses and thermal inputs accompanying one wheel's binary footprint.
#[derive(Clone, Copy, Default)]
pub struct TyreProbeImageWheel {
    pub wheel: u32,
    pub scratch: u32,
    pub state: u32,
    pub definition: u32,
    pub record: u32,
    pub wear: u32,
    pub kind: u32,
    pub spin: f32,
    pub car_speed: f32,
    pub boost: Option<f32>,
    pub in_contact: u32,
    pub normal_force: f32,
    pub speed: f32,
}

/// The lab's binary footprint records (`base size bytes`, u32 LE headers), and the sidecar's inputs.
pub struct TyreProbeImage {
    pub bytes: Vec<u8>,
    pub car: u32,
    pub wheels: [TyreProbeImageWheel; 4],
    pub air: f32,
    pub relaxation_rate: f32,
    pub factors: [f32; 2],
}

/// A word that yields `None` when any byte is unmapped: the lab's image is rebuilt from the captured spans, and a
/// developer capture may lack one (a real "not there", reported as an error or NaN).
fn try_u32(mem: &Mem, at: u32) -> Option<u32> {
    mem.try_read(at, 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes)
}

fn try_f32(mem: &Mem, at: u32) -> Option<f32> {
    try_u32(mem, at).map(f32::from_bits)
}

/// The spans [`tyre_probe_image`] records, as the boot's image holds them after NGP's init (`mem`, before the boot's
/// store freezes; `typed` the boot's state, `defs` the definitions NGP's init left): the car's pointer, each wheel's slot, its tyre scratch, state, setup, wear table and
/// contact record, the words the sidecar reads, and NGP's `.data`. Taken only for a run that asks for the capture
/// (`Runner::keep_tyre_image`); a span the image does not map is left out.
pub(crate) fn tyre_image_spans(
    mem: &Mem,
    typed: &crate::store::typed::Typed,
    defs: &crate::store::defs::Defs,
) -> Vec<(u32, Vec<u8>)> {
    let car = mem.u32(CAR_PTR);
    // `try_read` throughout: a wheel without a built tyre, or a run without NGP, maps no span there, and the
    // capture leaves it out (the lab reports what it lacks).
    let mut spans = vec![(CAR_PTR, mem.try_read(CAR_PTR, 4))];
    for (k, image) in typed.car.tyres.borrow().images.iter().enumerate() {
        let slot = wheel_list_at(car, k as u32);
        let wheel = mem.u32(slot);
        for at in [slot, wheel + END_SPIN_RATE, wheel + CAR, car + 0x15F8] {
            spans.push((at, mem.try_read(at, 4)));
        }
        let Some(image) = image else { continue };
        for (at, len) in [(image.scratch, SCRATCH_LEN), (image.state, STATE_LEN), (image.record, RECORD_LEN)] {
            spans.push((at, words(mem, at, len as usize)));
        }
        // The tyre setup's words are a definition block's (the boot store's, which the image does not keep), the
        // footprint's words past the block the image's, 0 where neither maps one.
        let def = defs.tyre_setup_bytes.iter().find(|(at, _)| *at == image.def);
        spans.push((image.def, def.map(|(_, bytes)| bytes.to_vec())));
        spans.push((image.wear, words(mem, image.wear, WEAR_LEN as usize)));
    }
    spans.push((NGP_DATA.0, mem.try_read(NGP_DATA.0, NGP_DATA.1)));
    spans.into_iter().filter_map(|(at, bytes)| Some((at, bytes?))).collect()
}

/// `len` bytes at `at` word by word: a span may run past its object's boot store block into the next (the store
/// reads no span across a block's edge); `None` where a word is unmapped.
fn words(mem: &Mem, at: u32, len: usize) -> Option<Vec<u8>> {
    (at..at + len as u32).step_by(4).map(|w| mem.try_read(w, 4)).collect::<Option<Vec<_>>>().map(|w| w.concat())
}

/// Captures the tyre lab's raw footprints. Unlike the text probe, this needs every byte, including headers and
/// unused words: the spans the boot handed over ([`tyre_image_spans`], kept only for a run that asks for them) with
/// the held state laid over (the tyres, the wheels, the car's own words, the atmosphere and the tyre setups), as the
/// frame record lays its spans over ([`frame_bytes`](super::frame_bytes)). It never changes simulation values.
pub fn tyre_probe_image(runner: &Runner) -> Result<TyreProbeImage, String> {
    let spans = runner.tyre_image_spans().ok_or("the run keeps no tyre image (`Runner::keep_tyre_image`)")?;
    let mut mem = Mem::default();
    for (at, bytes) in spans {
        mem.map(*at, bytes);
    }
    // The wear tables' addresses: the held tyres' (the image keeps no copy of the scratch's `+0x414`).
    let mut wears = [None; 4];
    runner.with_held(|held| {
        if let Some(t) = held {
            wears = t.car.tyres.borrow().images.map(|image| image.map(|image| image.wear));
            t.car.tyres.borrow().lower(&mut mem);
            t.car.wheels.lower(&mut mem);
            for (at, word) in t.car.image_words(t.car.own.at) {
                mem.set_u32(at, word);
            }
            // The atmosphere and drag factor are retired from the image: lay the typed words over the captured
            // `.data` block below, as the frame record lays its spans over. The wheels' lower above likewise
            // lays the definition frames over; the tyre setups' by-load tables follow here.
            for (at, word) in t.air.image_words() {
                mem.set_u32(at, word);
            }
            for held in t.defs.tyres.iter().flatten() {
                for (at, word) in held.def.scaled_image_words(held.at) {
                    mem.set_u32(at, word);
                }
            }
        }
    });
    let mem = &mem;
    let car = try_u32(mem, CAR_PTR).ok_or("the car's pointer is unmapped")?;
    let mut bytes = Vec::new();
    let mut wheels = [TyreProbeImageWheel::default(); 4];
    for (k, snapshot) in wheels.iter_mut().enumerate() {
        let wheel = try_u32(mem, wheel_list_at(car, k as u32)).ok_or(format!("wheel {k}: unmapped"))?;
        let scratch = wheel + TYRE_SCRATCH;
        let (state, definition, record, wear) = (
            try_u32(mem, scratch + STATE).ok_or(format!("wheel {k}: state unmapped"))?,
            try_u32(mem, scratch + DEF).ok_or(format!("wheel {k}: setup unmapped"))?,
            try_u32(mem, scratch + 0x410).ok_or(format!("wheel {k}: record unmapped"))?,
            wears[k].ok_or(format!("wheel {k}: no held tyre"))?,
        );
        for (base, len) in
            [(scratch, SCRATCH_LEN), (state, STATE_LEN), (definition, DEF_LEN), (wear, WEAR_LEN), (record, RECORD_LEN)]
        {
            let block = mem.try_read(base, len as usize).ok_or(format!("wheel {k}: {base:#010x}+{len:#x} unmapped"))?;
            bytes.extend(base.to_le_bytes());
            bytes.extend(len.to_le_bytes());
            bytes.extend(block);
        }
        let num = |at| try_f32(mem, at).unwrap_or(f32::NAN);
        let in_contact = try_u32(mem, scratch + 0x480).unwrap_or(0);
        *snapshot = TyreProbeImageWheel {
            wheel,
            scratch,
            state,
            definition,
            record,
            wear,
            kind: try_u32(mem, definition + DEF_DEBUG_ID).unwrap_or(0),
            spin: num(wheel + END_SPIN_RATE),
            car_speed: try_u32(mem, wheel + CAR).map(|c| num(c + 0x15F8)).unwrap_or(f32::NAN),
            boost: (in_contact != 0).then(|| try_f32(mem, scratch + 0x1C8)).flatten(),
            in_contact,
            normal_force: num(scratch + 0x314),
            speed: num(scratch + SPEED),
        };
    }
    let block = mem.try_read(NGP_DATA.0, NGP_DATA.1).ok_or("NGP's .data is unmapped (not an NGP run)")?;
    bytes.extend(NGP_DATA.0.to_le_bytes());
    bytes.extend((NGP_DATA.1 as u32).to_le_bytes());
    bytes.extend(block);
    let num = |at| try_f32(mem, at).unwrap_or(f32::NAN);
    Ok(TyreProbeImage {
        bytes,
        car,
        wheels,
        air: num(NGP_AIR),
        relaxation_rate: num(NGP_RELAX),
        factors: [num(NGP_FACTOR0), num(NGP_FACTOR1)],
    })
}
