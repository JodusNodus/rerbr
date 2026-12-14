//! The car's struts on the step's held typed state: each strut found by its controller's address, and NGP's strut
//! step (its wrapper of `CSpringDamper::Step`) with the settings it reads.

use super::layout::StrutView;
use super::strut::{self, StrutId};
use super::suspension::Suspension;
use super::{DamperSignal, NgpStep, StepInput, StepOutput};
use crate::mem::Mem;
use crate::store::typed::Typed;

/// Runs `run` on the held strut whose controller is at `controller`. Panics for a strut that is not the car's.
pub fn on_strut<T>(typed: &Typed, mem: &mut Mem, controller: u32, run: impl FnOnce(&mut StrutView, StrutId) -> T) -> T {
    let mut struts = typed.car.struts.borrow_mut();
    let id = struts.id_of(controller).unwrap_or_else(|| panic!("the strut at {controller:#x} is not the car's"));
    run(&mut struts.view(mem).with_defs(Some(&typed.defs)), id)
}

/// Whether the step holds the strut whose controller is at `controller`.
pub fn holds(typed: &Typed, controller: u32) -> bool {
    typed.car.struts.borrow().id_of(controller).is_some()
}

/// `NTweak::CBase::GetName` (0x52db10) on the strut at `controller`: its definition pointer, the held strut's.
pub fn definition_of(typed: &Typed, controller: u32) -> u32 {
    let struts = typed.car.struts.borrow();
    struts.image_at(controller).unwrap_or_else(|| panic!("the strut at {controller:#x} is not the car's")).definition
}

/// `CSpringDamper::ResetOutputs` (0x52e010): the damper signal the strut held, reset to its owner.
pub fn reset_outputs(typed: &Typed, mem: &mut Mem, controller: u32) -> DamperSignal {
    on_strut(typed, mem, controller, strut::reset_outputs)
}

/// `CSpringDamper::UpdateAndReset` (0x52e060): the force update, then the reset; returns the owner's id.
pub fn update_and_reset(typed: &Typed, mem: &mut Mem, controller: u32) -> u32 {
    on_strut(typed, mem, controller, |store, id| {
        strut::update_forces(store, id);
        strut::reset_outputs(store, id);
        store.controller(id).signal.owner_id
    })
}

/// NGP's words its strut step reads: the settings and game objects (0 until NGP made them) and the fade words.
#[derive(Clone, Copy, Debug)]
pub struct NgpWords {
    pub settings: u32,
    pub game: u32,
    pub step: NgpStep,
}

/// NGP's strut step (0x10059f70) on the strut at `controller`: the bump stop around the ported `Step` and
/// `UpdateForces`, then its diagnostics held in the typed strut (the image words are retired). `None` before
/// NGP made its settings or game object.
pub fn ngp_step(typed: &Typed, mem: &mut Mem, controller: u32, input: StepInput, ngp: NgpWords) -> Option<StepOutput> {
    if ngp.settings == 0 || ngp.game == 0 {
        return None;
    }
    let environment = super::layout::ngp_environment(typed, mem, controller, ngp.settings, ngp.game);
    let out = on_strut(typed, mem, controller, |store, id| {
        let mut suspension = Suspension::load(store, id);
        let out = suspension.step(input, environment, ngp.step);
        suspension.store_state(store, id);
        store.store_diagnostics(id, out.diagnostics);
        out
    });
    Some(out.forces)
}
