//! The car's tyres on the step's held typed state: each tyre found by its scratch's address, its NGP thermal words
//! and NGP's tyre step (its wrapper of `CScratch::Step`, 0x1005b660) around the ported `Step`.

use super::{
    entries, material_word, Outside, TyreImage, TyreView, DEF_CARCASS_RADIUS, DEF_CARCASS_THICKNESS, DEF_DEBUG_ID,
    DEF_SIDEWALL_HEIGHT, DEF_TREAD_DEPTH, DEF_TREAD_WIDTH,
};
use crate::car_body::layout::slot as car_slot;
use crate::mem::Mem;
use crate::store::defs::DefBlocks;
use crate::store::typed::Typed;
use crate::store::Value;
use crate::tyre::heat_transfer::{Airflow, TyreShape, TyreThermal};
use crate::tyre::model::Model;
use crate::tyre::step_scale::{self, SurfaceHeatPercent};
use crate::tyre::tyres::{Tyre, TyreId};
use crate::wheel::layout::slot as wheel_slot;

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

/// NGP's words its tyre steps read: the surface heat percentages (`None` until NGP made its settings object), the
/// air's temperature, the relax rate and the airflow factors.
#[derive(Clone, Copy, Debug)]
pub struct NgpWords {
    pub surface_heat: Option<SurfaceHeatPercent>,
    pub air_temperature: f32,
    pub relax_rate: f32,
    pub factors: [f32; 2],
}

/// The tyre's heat-exchanging dimensions from its definition at `def`.
pub fn shape(defs: &DefBlocks, def: u32) -> TyreShape {
    TyreShape {
        carcass_radius: defs.float(def + DEF_CARCASS_RADIUS),
        tread_depth: defs.float(def + DEF_TREAD_DEPTH),
        carcass_thickness: defs.float(def + DEF_CARCASS_THICKNESS),
        tread_width: defs.float(def + DEF_TREAD_WIDTH),
        sidewall_height: defs.float(def + DEF_SIDEWALL_HEIGHT),
    }
}

/// What NGP's thermal steps of the tyre whose scratch is at `scratch` read.
pub fn thermal(typed: &Typed, mem: &Mem, scratch: u32, ngp: NgpWords) -> TyreThermal {
    let TyreImage { def, record: wheel, .. } = image_of(typed, scratch);
    let car = typed.car.wheels.pointers_of(wheel).expect("a wheel of the car").car;
    let (in_contact, material) = read(typed, scratch, |t| (t.scratch.in_contact, material_word(&t.scratch, 0x0A)));
    let held = |slot| typed.car.wheels.read(wheel, slot).unwrap_or_else(|| f32::load(mem, wheel + slot.at));
    let car_speed = typed.car.own.read(car, car_slot::forward_speed);
    TyreThermal {
        air_temperature: ngp.air_temperature,
        relax_rate: ngp.relax_rate,
        shape: shape(&typed.defs.blocks, def),
        airflow: Airflow {
            // NGP reads the definition's `DebugId` word as the tyre's kind.
            kind: typed.defs.blocks.word(def + DEF_DEBUG_ID),
            spin: held(wheel_slot::end_spin_rate),
            car_speed: car_speed.unwrap_or_else(|| f32::load(mem, car + car_slot::forward_speed.at)),
            // The boost is the material block's word 10 (`+0x1c8`) while in contact (`+0x480`).
            boost: (in_contact != 0).then(|| f32::from_bits(material)),
            factors: ngp.factors,
        },
    }
}

/// `CScratch::Step` on the held tyre whose scratch is at `scratch`, taking its typed [`StepArgs`] directly and
/// returning [`StepOut`] without staging through a stack frame. `scale` is NGP's step wrapper's surface scale on
/// the setup's stiffness tables for this run ([`TyreDef::setup_scaled`]; `None` outside the wrapper).
pub fn step_typed(
    typed: &Typed,
    mem: &mut Mem,
    scratch: u32,
    args: &super::StepArgs,
    thermal: &TyreThermal,
    model: Option<Model>,
    scale: Option<f32>,
) -> Result<super::StepOut, Outside> {
    on_tyre(typed, mem, scratch, |v, t| {
        v.set_scale(scale);
        entries::step(v, t, args, thermal, model)
    })
}

/// NGP's tyre step (0x1005b660) on the held tyre whose scratch is at `scratch` with material patch at `patch`: the
/// speed factor on the patch's three loads in the image, and the surface scale on the setup's stiffness tables
/// handed to `step_with` (the tables are typed state, never scaled on the image). On `Err` the patch loads are
/// restored.
pub fn ngp_step_typed<T>(
    typed: &Typed,
    mem: &mut Mem,
    scratch: u32,
    patch: u32,
    percent: SurfaceHeatPercent,
    step_with: impl FnOnce(&mut Mem, Option<f32>) -> Result<T, Outside>,
) -> Result<T, Outside> {
    let def = def_pointer(typed, scratch);
    let k = step_scale::speed_factor(read(typed, scratch, |t| t.scratch.speed));
    // The patch's surface class and three loads are the held wheel's blend ops words: the loads scaled
    // there, restored there on error, so the step's reload sees the same words the blend wrote.
    let this = patch - crate::wheel::layout::BLEND_OPS;
    let class = typed
        .car
        .wheels
        .read(this, wheel_slot::patch_class)
        .unwrap_or_else(|| panic!("the wheel at {this:#x} is not the car's"));
    let scale = step_scale::surface_scale(class, typed.defs.blocks.word(def + 0xc), percent);
    let mut ops = typed
        .car
        .wheels
        .read(this, wheel_slot::blend_ops)
        .unwrap_or_else(|| panic!("the wheel at {this:#x} is not the car's"));
    let loads = [0x48, 0x58, 0x78].map(|o| ops[(o / 4) as usize]);
    for o in [0x48, 0x58, 0x78] {
        let idx = (o / 4) as usize;
        ops[idx] = (k * f32::from_bits(ops[idx])).to_bits();
    }
    typed
        .car
        .wheels
        .held(this)
        .unwrap_or_else(|| panic!("the wheel at {this:#x} is not the car's"))
        .borrow_mut()
        .blend_ops = ops;
    let ret = step_with(mem, scale);
    if ret.is_err() {
        let wheel = typed.car.wheels.held(this).unwrap_or_else(|| panic!("the wheel at {this:#x} is not the car's"));
        let mut ops = wheel.borrow_mut();
        for (o, w) in [0x48, 0x58, 0x78].into_iter().zip(loads) {
            ops.blend_ops[(o / 4) as usize] = w;
        }
    }
    ret
}
