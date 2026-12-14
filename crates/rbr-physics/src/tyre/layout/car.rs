//! The car's tyres on the step's held typed state: each tyre found by its scratch's address, its NGP thermal words
//! and NGP's tyre step (its wrapper of `CScratch::Step`, 0x1005b660) around the ported `Step`.

use super::{
    entries, load_step, material_word, store_step, Outside, TyreImage, TyreView, DEF_CARCASS_RADIUS,
    DEF_CARCASS_THICKNESS, DEF_DEBUG_ID, DEF_SIDEWALL_HEIGHT, DEF_TREAD_DEPTH, DEF_TREAD_WIDTH,
};
use crate::car_body::layout::slot as car_slot;
use crate::mem::Mem;
use crate::store::typed::Typed;
use crate::store::Value;
use crate::tyre::heat_transfer::{Airflow, TyreShape, TyreThermal};
use crate::tyre::model::Model;
use crate::tyre::step_scale::{self, SurfaceHeatPercent};
use crate::tyre::tyres::{Tyre, TyreId};
use crate::wheel::layout::slot as wheel_slot;

/// The wheel's car (`+0x7f4`).
const WHEEL_CAR: u32 = 0x7f4;

/// Runs `run` on the held tyre whose scratch is at `scratch`. Panics for a tyre that is not the car's.
pub fn on_tyre<T>(typed: &Typed, mem: &mut Mem, scratch: u32, run: impl FnOnce(&mut TyreView, TyreId) -> T) -> T {
    let mut tyres = typed.car.tyres.borrow_mut();
    let id = tyres.id_of(scratch).unwrap_or_else(|| panic!("the tyre at {scratch:#x} is not the car's"));
    run(&mut tyres.view(mem).with_defs(Some(&typed.defs)).with_wheels(Some(&typed.car.wheels)), id)
}

/// `read` of the held tyre whose scratch is at `scratch`, as the step left it so far.
pub fn read<T>(typed: &Typed, scratch: u32, read: impl FnOnce(&Tyre) -> T) -> T {
    let tyres = typed.car.tyres.borrow();
    let id = tyres.id_of(scratch).unwrap_or_else(|| panic!("the tyre at {scratch:#x} is not the car's"));
    read(tyres.tyres.get(id))
}

/// Where the held tyre whose scratch is at `scratch` lives: its pointers, read once at boot.
fn image_of(typed: &Typed, scratch: u32) -> TyreImage {
    let tyres = typed.car.tyres.borrow();
    let id = tyres.id_of(scratch).unwrap_or_else(|| panic!("the tyre at {scratch:#x} is not the car's"));
    tyres.images[id.0].expect("a tyre in its slot")
}

/// The setup pointer of the held tyre whose scratch is at `scratch` (`TyreTail_Get10`): its typed image's, not
/// the image's word.
pub fn def_pointer(typed: &Typed, scratch: u32) -> u32 {
    image_of(typed, scratch).def
}

/// Whether the step holds the tyre whose scratch is at `scratch`.
pub fn holds(typed: &Typed, scratch: u32) -> bool {
    typed.car.tyres.borrow().id_of(scratch).is_some()
}

/// NGP's words its tyre steps read: the settings object (0 until NGP made it), the air's temperature, the relax rate
/// and the airflow factors.
#[derive(Clone, Copy, Debug)]
pub struct NgpWords {
    pub settings: u32,
    pub air_temperature: f32,
    pub relax_rate: f32,
    pub factors: [f32; 2],
}

/// The tyre's heat-exchanging dimensions from its definition at `def`.
pub fn shape(mem: &Mem, def: u32) -> TyreShape {
    TyreShape {
        carcass_radius: mem.f32(def + DEF_CARCASS_RADIUS),
        tread_depth: mem.f32(def + DEF_TREAD_DEPTH),
        carcass_thickness: mem.f32(def + DEF_CARCASS_THICKNESS),
        tread_width: mem.f32(def + DEF_TREAD_WIDTH),
        sidewall_height: mem.f32(def + DEF_SIDEWALL_HEIGHT),
    }
}

/// What NGP's thermal steps of the tyre whose scratch is at `scratch` read.
pub fn thermal(typed: &Typed, mem: &Mem, scratch: u32, ngp: NgpWords) -> TyreThermal {
    let TyreImage { def, record: wheel, .. } = image_of(typed, scratch);
    let car = typed.car.wheels.pointers_of(wheel).map_or_else(|| mem.u32(wheel + WHEEL_CAR), |p| p.car);
    let (in_contact, material) = read(typed, scratch, |t| (t.scratch.in_contact, material_word(&t.scratch, 0x0A)));
    let held = |slot| typed.car.wheels.read(wheel, slot).unwrap_or_else(|| f32::load(mem, wheel + slot.at));
    let car_speed = typed.car.own.read(car, car_slot::forward_speed);
    TyreThermal {
        air_temperature: ngp.air_temperature,
        relax_rate: ngp.relax_rate,
        shape: shape(mem, def),
        airflow: Airflow {
            // NGP reads the definition's `DebugId` word as the tyre's kind.
            kind: mem.u32(def + DEF_DEBUG_ID),
            spin: held(wheel_slot::end_spin_rate),
            car_speed: car_speed.unwrap_or_else(|| f32::load(mem, car + car_slot::forward_speed.at)),
            // The boost is the material block's word 10 (`+0x1c8`) while in contact (`+0x480`).
            boost: (in_contact != 0).then(|| f32::from_bits(material)),
            factors: ngp.factors,
        },
    }
}

/// `CScratch::Step` on the held tyre whose scratch is at `scratch`, with its sixteen stack words `stack`: the
/// arguments loaded once, `Step` run on the tyre with `thermal`, its outputs stored through the pointers after it.
pub fn step(
    typed: &Typed,
    mem: &mut Mem,
    scratch: u32,
    stack: &[u32],
    thermal: &TyreThermal,
    model: Option<Model>,
) -> Result<(), Outside> {
    let (args, ptrs) = load_step(mem, stack);
    let out = on_tyre(typed, mem, scratch, |v, t| entries::step(v, t, &args, thermal, model))?;
    store_step(mem, &ptrs, &out);
    Ok(())
}

/// `CScratch::Step` on the held tyre whose scratch is at `scratch`, taking its typed [`StepArgs`] directly and
/// returning [`StepOut`] without staging through a stack frame.
pub fn step_typed(
    typed: &Typed,
    mem: &mut Mem,
    scratch: u32,
    args: &super::StepArgs,
    thermal: &TyreThermal,
    model: Option<Model>,
) -> Result<super::StepOut, Outside> {
    on_tyre(typed, mem, scratch, |v, t| entries::step(v, t, args, thermal, model))
}

/// NGP's tyre step (0x1005b660) on the held tyre whose scratch is at `scratch` with material patch at `patch`: the
/// speed factor on the patch's three loads and NGP's surface heat scale on the definition's setup copies around
/// `step_with`, the copies restored after it. On `Err` the memory is as it was.
pub fn ngp_step_typed<T>(
    typed: &Typed,
    mem: &mut Mem,
    scratch: u32,
    patch: u32,
    settings: u32,
    step_with: impl FnOnce(&mut Mem) -> Result<T, Outside>,
) -> Result<T, Outside> {
    let def = def_pointer(typed, scratch);
    let saved: [u32; 0x20] = mem.u32s(def + 0x204);
    let k = step_scale::speed_factor(read(typed, scratch, |t| t.scratch.speed));
    let percent = SurfaceHeatPercent {
        class_2: mem.u32(settings + 0xe98),
        class_1: mem.u32(settings + 0xea8),
        class_3: mem.u32(settings + 0xeb8),
    };
    let scale = step_scale::surface_scale(mem.u32(patch + 0x148), mem.u32(def + 0xc), percent);
    let loads = [0x48, 0x58, 0x78].map(|o| mem.u32(patch + o));
    for o in [0x48, 0x58, 0x78] {
        mem.set_f32(patch + o, k * mem.f32(patch + o));
    }
    if let Some(s) = scale {
        for o in (0x204..0x244).step_by(4) {
            mem.set_f32(def + o, mem.f32(def + o) * s);
        }
    }
    let ret = step_with(mem);
    for (o, w) in (0x204..0x284).step_by(4).zip(saved) {
        mem.set_u32(def + o, w);
    }
    if ret.is_err() {
        for (o, w) in [0x48, 0x58, 0x78].into_iter().zip(loads) {
            mem.set_u32(patch + o, w);
        }
    }
    ret
}

/// NGP's tyre step (0x1005b660) on the held tyre whose scratch is at `scratch`, with the wrapper's sixteen stack
/// words: the speed factor on the patch's three loads and NGP's surface heat scale on the definition's setup copies
/// around [`step`], the copies restored after it. `step_with` runs [`step`] (with the caller's tyre model). On `Err`
/// the memory is as it was.
pub fn ngp_step(
    typed: &Typed,
    mem: &mut Mem,
    scratch: u32,
    stack: &[u32],
    settings: u32,
    step_with: impl FnOnce(&mut Mem) -> Result<(), Outside>,
) -> Result<(), Outside> {
    ngp_step_typed(typed, mem, scratch, stack[4], settings, step_with)
}
