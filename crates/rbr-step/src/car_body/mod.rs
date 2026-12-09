//! Bindings of the car-body ports (`rbr_physics::car_body`, exe 0x4e4d10-0x4ea980, 0x4eb820, 0x4f3d20-0x4f3ec0). The ABIs
//! are the original's (thiscall `this` in ecx, the stack words `ret` pops). The car's and body's slots, the walks and the
//! compose calls are the original's: a binding calls them through the host, and a bound callee runs in Rust again.

use crate::{physics_core, Binding, Ctx, Host};
use rbr_physics::car_body::layout::{CarView, Slot};
use rbr_physics::mem::Mem;
use rbr_physics::store::Value;

mod aero;
pub(crate) mod aero_model;
mod assist;
mod car_calls;
mod damage_ops;
mod members;
mod seed;
mod step;

pub(crate) use aero::{apply_atmosphere, apply_downforce, drag_factor};
pub use aero_model::{wing_drag_factor, yaw_factors, AERO_NAMES};
pub(crate) use assist::assist_at;
pub(crate) use assist::retire_a_at;
use car_calls::refresh_edge_at;
pub(crate) use car_calls::{body_compose_at, compose_body_into_world_at, to_world_at, world_compose_at};
pub(crate) use damage_ops::{damage_impact_scale_at, damage_slot1_at};
pub(crate) use members::{
    body_to_world_pair_at, car_impulse_at, clear480_at, collide6000_at, init_sub_block, to_quat_at,
};
use members::{
    body_vf40x_at, car_vf40x_at, reset_scratch_and_dispatch_at, state_vf44x_at, subtract_points_at, vf24x_at,
};
use seed::update_a720;
pub(crate) use seed::{append_a980_at, update_seed_at};
use step::{apply_forces_at, run_countdown_at, step_car_at, step_controls_at};

/// Runs `run` on the car's store: the step's car, its wheels and its solids
/// in typed storage while the host holds them ([`Host::typed`]), any other car, and every car per call, on the image
/// (`layout::CarView`).
pub(crate) fn on_car<T>(ctx: &mut Ctx, run: impl FnOnce(&mut CarView) -> T) -> T {
    on_car_in(ctx.host, &mut ctx.mem, run)
}

/// [`on_car`] on `host` and `mem`.
fn on_car_in<T>(host: &dyn Host, mem: &mut Mem, run: impl FnOnce(&mut CarView) -> T) -> T {
    let t = host.typed();
    let view = CarView::new(mem, Some(&t.car.own), Some(&t.car.wheels));
    run(&mut view.with_defs(Some(&t.defs)).with_core(Some(&t.core)).with_entities(Some(&t.entities)))
}

/// [`on_car`] when the host holds the car at `car`, counted as a run ([`Host::ran_direct`]): a caller's direct call of
/// one of its members. `None` per call and for another car, where the caller calls the host.
pub(crate) fn on_held_car<T>(
    host: &dyn Host,
    mem: &mut Mem,
    car: u32,
    run: impl FnOnce(&mut CarView) -> T,
) -> Option<T> {
    if host.typed().car.own.at != car {
        return None;
    }
    host.ran_direct();
    Some(on_car_in(host, mem, run))
}

/// The field `slot` of the car at `car` as a step leaves it at this point: the typed storage's while the host holds it,
/// else the image's. For the readers outside the car's bindings (NGP's downforce, curve term, engine wrapper and the
/// tyres' thermal words).
pub(crate) fn read_car<T: Value>(host: &dyn Host, mem: &Mem, car: u32, slot: Slot<T>) -> T {
    host.typed().car.own.read(car, slot).unwrap_or_else(|| T::load(mem, car + slot.at))
}

/// [`Host`] seen from a callee run directly ([`enter`]) at `esp`: its calls placed by the host (`sp` 0) land below its
/// frame as they would from a frame of its own.
pub(crate) struct Frame<'a> {
    host: &'a dyn Host,
    below: u32,
}

impl<'a> Frame<'a> {
    pub(crate) fn new(host: &'a dyn Host, esp: u32) -> Self {
        Frame { host, below: (esp - 0x1000) & !0xf }
    }

    fn at(&self, sp: u32) -> u32 {
        if sp == 0 {
            self.below
        } else {
            sp
        }
    }
}

impl Host for Frame<'_> {
    fn call_at(&self, sp: u32, addr: u32, ecx: u32, args: &[u32]) -> crate::Called {
        self.host.call_at(self.at(sp), addr, ecx, args)
    }

    fn entered(&self) -> u64 {
        self.host.entered()
    }

    fn ran_direct(&self) {
        self.host.ran_direct();
    }

    fn tyre_stepped(&self, scratch: u32, dt: f32) {
        self.host.tyre_stepped(scratch, dt);
    }

    fn steer_torque(&self, read: &dyn Fn() -> rbr_physics::wheel::layout::SteerTorque) {
        self.host.steer_torque(read);
    }

    fn query_counter(&self, out: u32) -> u32 {
        self.host.query_counter(out)
    }

    fn call_direct(&self, sp: u32, addr: u32, ecx: u32, args: &[u32]) -> crate::Called {
        self.host.call_direct(self.at(sp), addr, ecx, args)
    }

    fn call_in_place(&self, sp: u32, addr: u32, ecx: u32, args: &[u32]) -> Option<crate::Called> {
        self.host.call_in_place(self.at(sp), addr, ecx, args)
    }

    fn call_esp(&self, sp: u32) -> u32 {
        self.host.call_esp(self.at(sp))
    }

    fn with_image(&self, run: &mut dyn FnMut(&mut Mem) -> Option<u32>) -> Option<u32> {
        self.host.with_image(run)
    }

    fn event(&self, event: crate::events::Event) {
        self.host.event(event);
    }

    fn models(&self) -> Option<&crate::models::Models> {
        self.host.models()
    }

    fn typed(&self) -> std::cell::Ref<'_, rbr_physics::store::typed::Typed> {
        self.host.typed()
    }

    fn flush_constructed(&self) {
        self.host.flush_constructed();
    }
}

const fn bind(addr: u32, name: &'static str, run: crate::BindingFn) -> Binding {
    crate::bind("car_body", addr, name, run)
}

/// Dispatch a car or car-body vtable call directly when `target` is one of `CCar`'s or `CCarBody`'s methods, returning
/// `Some(eax)`. Returns `None` for any other target.
pub(crate) fn dispatch(host: &dyn Host, mem: &mut Mem, sp: u32, target: u32, this: u32, args: &[u32]) -> Option<u32> {
    match target {
        0x4e6dd0 => {
            run_countdown_at(host, mem, sp, this);
            Some(0)
        }
        0x4e5c60 => Some(physics_core::dispatch_vf5c_at(host, mem, sp, this)),
        0x4e7fb0 => Some(car_vf40x_at(host, mem, sp, this)),
        0x4eb960 => Some(body_vf40x_at(host, mem, sp, this)),
        0x4e58e0 => Some(vf24x_at(host, this)),
        0x4eb820 => Some(subtract_points_at(host, mem, this, args[0], args[1])),
        0x4eb6a0 => Some(state_vf44x_at(host, mem, sp, this)),
        0x4e72d0 => Some(refresh_edge_at(host, mem, sp, this, args[0])),
        0x4e7f90 => Some(reset_scratch_and_dispatch_at(host, mem, sp, this)),
        0x4e9020 => {
            apply_forces_at(host, mem, sp, this);
            Some(0)
        }
        0x4ea300 => {
            step_car_at(host, mem, sp, this, f32::from_bits(args[0]));
            Some(0)
        }
        0x4e9930 => Some(step_controls_at(host, mem, sp, this, f32::from_bits(args[0]))),
        _ => None,
    }
}

pub static BINDINGS: [Binding; 1] = [bind(0x4ea720, "CCar::UpdateA720", update_a720)];
