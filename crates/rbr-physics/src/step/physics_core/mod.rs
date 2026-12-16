//! Bindings of the physics core (`crate::physics_core`, exe 0x5224f0-0x5293d0 mostly): the passenger's step,
//! `CPhysics::StepForward` and its passes, the detectors, the mounted body and the small forwarding slots.

use crate::mem::Mem;
use crate::physics_core::layout::typed::Slot;
use crate::physics_core::layout::CoreView;
use crate::store::Value;

mod detection;
mod mounted_body;
mod passenger_step;
mod slots;
mod step_forward;

pub(crate) use detection::{dispatch_detector_vf04, kernel_collect_in};
pub(crate) use mounted_body::{mounted_pose_update, mounted_vf64_at, mounted_vf6c_at};
pub(crate) use passenger_step::step as passenger_step;
pub(crate) use slots::{
    accumulate_forces_at, box_cells_at, box_cells_of_at, dispatch_vf5c_at, entity_vf00_at, entity_vf158_at,
    register_entity_at,
};
pub(crate) use step_forward::{scope, step_forward_at};

const MOUNTED_VF64: u32 = 0x521740;
const MOUNTED_VF6C: u32 = 0x521d90;
/// The temporaries the walk's point takes, below the entry's return slot (as `rigid_body`'s).
const TEMPS: u32 = 0x100;

/// Runs `run` on the physics core's store: the typed storage's core and entity table while the host
/// holds them over a step, else every word on the image (the per-call path).
pub(crate) fn on_core_in<T>(host: &dyn crate::step::Host, mem: &mut Mem, run: impl FnOnce(&mut CoreView) -> T) -> T {
    let t = host.typed();
    run(&mut CoreView::new(mem, Some(&t.core))
        .with_defs(Some(&t.defs.blocks))
        .with_entities(Some(&t.entities))
        .with_collision(Some(&t.car.collision))
        .with_stage_blocks(Some(&t.stage_blocks))
        .with_car(Some(&t.car))
        .with_damage_handler(t.damage_handler.as_ref()))
}

/// [`on_core_in`] on a binding's memory and host.
pub(crate) fn on_core<T>(ctx: &mut crate::step::Ctx, run: impl FnOnce(&mut CoreView) -> T) -> T {
    on_core_in(ctx.host, &mut ctx.mem, run)
}

/// The core's field `slot` of the object at `base` as a step leaves it at this point: the typed storage's while the
/// host holds it, else the image's. For the readers outside the core's bindings (the time keeper's update).
pub(crate) fn read_core<T: Value>(host: &dyn crate::step::Host, mem: &Mem, base: u32, slot: Slot<T>) -> T {
    host.typed().core.read(base, slot).unwrap_or_else(|| T::load(mem, base + slot.at))
}

/// Dispatch a physics-core vtable call directly when `target` is one of `CSolid` / `CEntity` / `CMountedRigidBody`'s
/// methods, returning `Some(eax)`.
pub(crate) fn dispatch(
    host: &dyn crate::step::Host,
    mem: &mut Mem,
    sp: u32,
    target: u32,
    this: u32,
    args: &[u32],
) -> Option<u32> {
    match target {
        0x529240 => Some(dispatch_vf5c_at(host, mem, sp, this)),
        0x519950 => Some(entity_vf00_at(host, mem, this)),
        0x519aa0 => Some(entity_vf158_at(host, mem, sp, this)),
        MOUNTED_VF64 => {
            mounted_vf64_at(host, mem, sp, this);
            Some(0)
        }
        MOUNTED_VF6C => {
            mounted_vf6c_at(host, mem, sp, this, f32::from_bits(args[0]));
            Some(0)
        }
        0x529250 => {
            accumulate_forces_at(host, mem, sp, this);
            Some(0)
        }
        _ => None,
    }
}
