//! The game's physics step on `rbr-physics` ports: the original's functions run by the pure host ([`runner`]) on the
//! typed state it holds, over the constant blocks the boot left. A port makes the callees it leaves to its caller
//! through Rust calls and the [`Host`] (the runs' count, the allocator, the typed state, the events).

pub mod car_body;
pub mod collision;
pub mod entities;
pub mod events;
pub mod game_log;
pub mod physics_core;
pub mod read;
pub mod rigid_body;
pub mod runner;
pub mod timekeeper;
pub mod wheel;

use crate::mem::Mem;

/// What the original's `ret` leaves to the caller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Return {
    pub eax: u32,
    /// The x87 result pushed on the FPU stack, for a float-returning function.
    pub st0: Option<f64>,
    /// Argument bytes the callee pops (stdcall and thiscall); 0 for cdecl.
    pub pop: u32,
}

impl Return {
    /// A function with no result that pops `pop` bytes. `eax` is the residue the original leaves, when known.
    pub fn void(eax: u32, pop: u32) -> Self {
        Return { eax, st0: None, pop }
    }
}

/// The bindings' host, the runner ([`runner::Runner`]): what the ports ask of the game outside their own values: the
/// runs' count, the allocator, the typed state, the events, the held keeper. A port's callees are Rust calls; no
/// function runs by its original address.
pub trait Host {
    /// The runs entered so far: a caller that skips a call knows nothing ran in between while the
    /// count stays.
    fn entered(&self) -> u64 {
        0
    }
    /// Counts a binding a caller ran itself in place of a call ([`Host::entered`] goes up as for a run).
    fn ran_direct(&self) {}
    /// A tyre step (`CScratch::Step` or NGP's wrapper) a caller ran itself on the tyre at `scratch` with the time step
    /// `dt`: the runner keeps its term as after a run of the binding ([`runner::Runner::take_tyre_terms`]).
    fn tyre_stepped(&self, _scratch: u32, _dt: f32) {}
    /// A steered wheel's add to the steering torque sum, as `read` describes it (ours, read-only research tooling:
    /// [`runner::Runner::keep_steer_torques`]).
    fn steer_torque(&self, _read: &dyn Fn() -> crate::wheel::layout::SteerTorque) {}
    /// `QueryPerformanceCounter(out)` without its call: the host's count into `out` and the eax.
    fn query_counter(&self, _out: u32) -> u32 {
        unimplemented!("a test host counts nothing")
    }
    /// CRT scalar or array allocation on the runner's heap, counted as one run, without an emulated call frame.
    fn alloc(&self, _size: u32) -> u32 {
        unimplemented!("a test host has no allocator")
    }
    /// CRT scalar or array release on the runner's heap, counted as one run.
    fn free(&self, _block: u32) {
        unimplemented!("a test host has no allocator")
    }
    /// The esp a call at `sp` enters its callee at (0: the host places it below the running frame).
    fn call_esp(&self, sp: u32) -> u32 {
        sp
    }
    /// `run` on the image the ports run on, its result, for a caller on held state that runs a callee's port itself
    /// with values.
    fn with_image(&self, _run: &mut dyn FnMut(&mut Mem) -> Option<u32>) -> Option<u32> {
        unimplemented!("a test host has no image")
    }
    /// A physics signal as a typed event, instead of a call by address: the runner stores it for the host to take
    /// after the step. The default drops it.
    fn event(&self, _event: events::Event) {}
    /// The typed storage the bindings run on: the car's, its solids', the physics core's, the stage's and the
    /// definitions' (installed at boot, [`runner::Runner::set_typed`]).
    fn typed(&self) -> std::cell::Ref<'_, crate::store::typed::Typed> {
        unimplemented!("a test host holds no typed state")
    }
    /// The typed state the boot holds, mutably, for `UpdateMrr`'s attaches, which set its pointer captures
    /// ([`runner::Runner::hold_for_boot`]). No [`Host::typed`] borrow may be live.
    fn boot_typed_mut(&self) -> std::cell::RefMut<'_, crate::store::typed::Typed> {
        unimplemented!("a test host holds no typed state")
    }
    /// The held time keeper: the one home of the keeper and card words. A step that runs the
    /// timekeeper ports without it is a bug, as with [`Host::typed`].
    fn time_keeper(&self) -> std::cell::Ref<'_, crate::step::timekeeper::layout::TimeKeeperOwn> {
        unimplemented!("a test host holds no time keeper")
    }
}

pub(crate) use rbr_world::mem::RESIDUE;

/// A binding's code called directly in place of the host call `host.call_at(sp, ..)`: counted as a run
/// ([`Host::ran_direct`]). Returns the callee's entry esp. The call's words (return address, arguments) are not
/// written: no later read sees them (notes/physics.md "Stack residue is behaviour").
pub(crate) fn enter(host: &dyn Host, sp: u32) -> u32 {
    host.ran_direct();
    host.call_esp(sp)
}

/// `NTweak::CBase::Unk44`, an empty hook (`ret`): the state slot 0x44 the name walk calls (`trivial`).
const CBASE_UNK44: u32 = 0x52f480;

/// The result of the call of `target` on `this`, for the targets the step reaches that do nothing or answer from `this`
/// ([`call_trivial`]'s callers read a vtable slot, or know the function): `this` from the slot-12 identity getter
/// (`E43PairWalk::MFc00`, 0x519c00, `mov eax, ecx; ret`), the old frame `this + 0x1c` from the slot-13 getter
/// (`E43PairWalk::MFc10`, 0x519c10), 0 from the empty hook (`NTweak::CBase::Unk44`, 0x52f480, `ret`) and the `ret n`
/// stand-ins ([`runner::is_ret`]), whose eax no caller reads. The call's words are not written: no later reader reads
/// them (residue audit, notes/physics.md "Store seam"). Counted as a run ([`Host::ran_direct`]). Any other target is
/// not one a recorded drive reaches by these calls (`data/entity-dispatch.md` 2d), and stops.
pub(crate) fn call_trivial(host: &dyn Host, target: u32, this: u32) -> u32 {
    let eax = match target {
        entities::NODE_OF => this,
        entities::OLD_FRAME_OF => crate::entities::layout::old_frame_of(this),
        CBASE_UNK44 => 0,
        _ if runner::is_ret(target) => 0,
        _ => panic!("{target:#x} is no trivial callee (a getter, an empty hook or a `ret n`)"),
    };
    host.ran_direct();
    eax
}

/// The frame base of a binding's original after `push ebp; mov ebp, esp; and esp, -16`, from its entry `esp` (the
/// return address's slot); the original's locals and its callees' pushes are at fixed offsets below it.
pub(crate) fn aligned_frame(esp: u32) -> u32 {
    esp.wrapping_sub(4) & !0xf
}

/// A port's view of the game: its memory and the original callees.
pub struct Ctx<'a> {
    pub mem: Mem,
    pub host: &'a dyn Host,
}
