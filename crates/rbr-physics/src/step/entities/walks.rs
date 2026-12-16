//! The entity tree walks (`crate::entities::tree`, 0x51a1f0-0x51a4b0), the pair walkers and
//! `E43PairWalk::MB560` (`crate::entities::walk`, 0x51afe0-0x51b560) and the walk functor. A walk reads the
//! node's child list, asks each child's gate and runs its pass through the entity-kind dispatch.

use crate::entities::tree::{
    integrate, name_walk, walk_gated, walk_pre_order, ChildCall, Children, GatedCalls, Integrate, NameWalk, PreOrder,
};
use crate::entities::walk::Walker;
use crate::mem::Mem;
use crate::physics_core::layout::detector_hosts::{DetectorValue, L2Held};

use crate::step::Host;

/// Where a walk's calls enter, below the binding's entry esp (the return address's slot), as the original's pushes put
/// them: `call` for the child's slot (the gate goes to the kind dispatch, with no call), `name` for the walk's own
/// name call.
#[derive(Clone, Copy)]
struct Depths {
    call: u32,
    name: u32,
}

const fn depths(call: u32, name: u32) -> Depths {
    Depths { call, name }
}

const VF48_DEPTHS: Depths = depths(8, 0);
const VF5C_DEPTHS: Depths = depths(8, 0);
const VF64_DEPTHS: Depths = depths(8, 0);
const VF20_DEPTHS: Depths = depths(16, 0);
const VF58_DEPTHS: Depths = depths(16, 0);
const INTEGRATE_DEPTHS: Depths = depths(16, 8);
/// The pre-order walk: the functor's slot 1 and the descent, each with its arguments pushed after the saved esi
/// (or edi): the calls at entry-16.
const PRE_ORDER_DEPTHS: Depths = depths(16, 0);
/// The name walk: the state's slot 17 at entry-28, then the pre-order walk of the children at entry-32.
const NAME_DEPTHS: Depths = depths(32, 28);

/// A pre-order walk's functor, the original's stack object by its class: the name walk's (`CPlainUnaryFunction`,
/// vtable 0x73cbe8, its callback forwarding to the child's refresh slot, at the walk's entry-20) or a detector.
#[derive(Clone, Copy)]
pub(crate) enum Functor {
    Refresh,
    Detector(DetectorValue),
}

/// The walk's calls on its children, entering at the original's depths below `esp`.
struct Walk<'a> {
    mem: Mem,
    host: &'a dyn Host,
    esp: u32,
    depths: Depths,
    /// A pre-order walk's detector's held values (an `E46L2Detector`'s), for its functor.
    held: Option<&'a L2Held>,
}

impl Walk<'_> {
    /// The callee-entry stack pointer `depth` below the binding's entry esp (0 when the depth is not recorded).
    fn at(&self, depth: u32) -> u32 {
        if depth == 0 {
            0
        } else {
            self.esp.wrapping_sub(depth)
        }
    }
}

impl Children for Walk<'_> {
    fn first_child(&self, node: u32) -> u32 {
        // The child lists are held in typed storage during a step (and during the boot's on-demand lift); a new
        // entity made after the lift is not held yet and reads from the image.
        self.host.typed().entities.first_child(node).unwrap_or_else(|| self.mem.u32(node + 0x48))
    }

    fn next_sibling(&self, child: u32) -> u32 {
        self.host.typed().entities.next_sibling(child).unwrap_or_else(|| self.mem.u32(child + 0x10))
    }

    fn gated(&mut self, child: u32) -> bool {
        super::dispatch::takes_part(self.host, &mut self.mem, child) != 0
    }
}

impl GatedCalls for Walk<'_> {
    fn call(&mut self, child: u32, call: ChildCall) {
        let sp = self.at(self.depths.call);
        use super::dispatch;
        match call {
            ChildCall::Substep(p) => dispatch::pre_step(self.host, &mut self.mem, sp, child, f32::from_bits(p)),
            ChildCall::Init => dispatch::init_pass(self.host, &mut self.mem, sp, child),
            ChildCall::CarHook(p) => dispatch::child_walk(self.host, &mut self.mem, sp, child, f32::from_bits(p)),
            ChildCall::Force => dispatch::force_input(self.host, &mut self.mem, sp, child),
            ChildCall::Torque => dispatch::force_to_accel(self.host, &mut self.mem, sp, child),
            ChildCall::Integrate(p) => dispatch::integrate(self.host, &mut self.mem, sp, child, f32::from_bits(p)),
            ChildCall::UnknownPass | ChildCall::UnknownArgPass(_) => unreachable!("no binding walks {call:?}"),
        }
    }
}

impl Integrate for Walk<'_> {
    fn name_walk_self(&mut self, node: u32) {
        let sp = self.at(self.depths.name);
        super::dispatch::refresh_state(self.host, &mut self.mem, sp, node);
    }
}

impl PreOrder<Functor> for Walk<'_> {
    fn apply_functor(&mut self, functor: Functor, child: u32) {
        let sp = self.at(self.depths.call);
        match functor {
            // The name walk's plain functor (`CPlainUnaryFunction::Vf04x`) forwards to the child's refresh slot. Its
            // callback is a tail jump, so only the functor and the refresh count as runs.
            Functor::Refresh => {
                self.host.ran_direct();
                let esp = self.host.call_esp(sp);
                super::dispatch::refresh_state(self.host, &mut self.mem, esp.wrapping_sub(8), child);
            }
            Functor::Detector(detector) => crate::step::physics_core::dispatch_detector_vf04(
                self.host,
                &mut self.mem,
                sp,
                detector,
                self.held,
                child,
            ),
        }
    }

    fn descend(&mut self, child: u32, functor: Functor) {
        walk_at(self.host, &self.mem, self.at(self.depths.call), child, EntityWalk::PreOrder(functor, self.held));
    }
}

impl NameWalk for Walk<'_> {
    fn state_pass(&mut self, node: u32) {
        let state = node + 0x38;
        // The state object's vtable word is the entity table's; a node outside it (a frame copy) reads the image.
        let vtable = self.host.typed().entities.read(state).unwrap_or_else(|| self.mem.u32(state));
        let target = crate::exe_view::slot(vtable, 0x44);
        crate::step::call_trivial(self.host, target, state);
    }

    fn walk_children_pre(&mut self, node: u32) {
        walk_at(
            self.host,
            &self.mem,
            self.at(self.depths.call),
            node,
            EntityWalk::PreOrder(Functor::Refresh, self.held),
        );
    }
}

/// An entity's walk over its children (`crate::entities::tree`), as its binding runs it.
#[derive(Clone, Copy)]
pub(crate) enum EntityWalk<'a> {
    /// A gated walk: `CEntity::E43Vf20` (`Substep`), `E43Vf48` (`Init`), `E43Vf58` (`CarHook`), `E43Vf5C` (`Force`)
    /// or `E43Vf64` (`Torque`).
    Gated(ChildCall),
    /// `CEntity::E43Vf6C` with `dt`.
    Integrate(u32),
    /// `CEntity::E43_Walk1F0` with the functor, and the two grids its detector holds.
    PreOrder(Functor, Option<&'a L2Held>),
    /// `CEntity::Vf40`.
    Name,
}

impl EntityWalk<'_> {
    /// The depths of the walk's calls.
    fn depths(self) -> Depths {
        match self {
            EntityWalk::Gated(ChildCall::Substep(_)) => VF20_DEPTHS,
            EntityWalk::Gated(ChildCall::Init) => VF48_DEPTHS,
            EntityWalk::Gated(ChildCall::CarHook(_)) => VF58_DEPTHS,
            EntityWalk::Gated(ChildCall::Force) => VF5C_DEPTHS,
            EntityWalk::Gated(ChildCall::Torque) => VF64_DEPTHS,
            EntityWalk::Gated(call) => unreachable!("no binding walks {call:?}"),
            EntityWalk::Integrate(_) => INTEGRATE_DEPTHS,
            EntityWalk::PreOrder(..) => PRE_ORDER_DEPTHS,
            EntityWalk::Name => NAME_DEPTHS,
        }
    }
}

/// `walk` of `node` as a call at `sp` (0: placed by the host) makes it, run here as its binding runs it, in a frame at
/// the call's entry, counted as a run ([`Host::ran_direct`]) without the call's words (none is read after them:
/// residue audit, notes/physics.md "Store seam"). Eax is 0.
pub(crate) fn walk_at(host: &dyn Host, mem: &Mem, sp: u32, node: u32, walk: EntityWalk<'_>) -> u32 {
    let mem = mem.clone();
    host.ran_direct();
    let esp = host.call_esp(sp);
    run_walk(host, mem, esp, node, walk);
    0
}

/// `walk` of `node` entered at `esp`: the binding's body.
fn run_walk(host: &dyn Host, mem: Mem, esp: u32, node: u32, walk: EntityWalk<'_>) {
    let depths = walk.depths();
    match walk {
        EntityWalk::Gated(call) => walk_gated(&mut Walk { mem, host, esp, depths, held: None }, node, call),
        EntityWalk::Integrate(dt) => integrate(&mut Walk { mem, host, esp, depths, held: None }, node, dt),
        EntityWalk::PreOrder(functor, grids) => {
            walk_pre_order(&mut Walk { mem, host, esp, depths, held: grids }, node, functor)
        }
        EntityWalk::Name => name_walk(&mut Walk { mem, host, esp, depths, held: None }, node),
    }
}

/// Where a walker's child walks enter below its entry esp (the original's pushes for that walker).
pub(super) fn walk_depth(which: Walker) -> u32 {
    match which {
        Walker::PairOneTwoShallower | Walker::PairThreeFourShallower | Walker::PairFiveSixShallower => 28,
        Walker::PairGridsShallower => 24,
        Walker::RoutePairFiveSix | Walker::RoutePairGrids => 20,
        _ => 32,
    }
}
