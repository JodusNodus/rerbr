//! The window steps (back step, rest, start), wake and sleep, and the `Vf16`/`Vf17x` state helpers.

use crate::mem::Mem;
use crate::physics_core::layout::{self as core_layout, Filing};
use crate::rigid_body::emit::BodyEvent;
use crate::rigid_body::host::{CellHost, EntityScratchTailHost, HostUnavailable, StateHost};
use crate::rigid_body::layout::{self, Body};
use crate::rigid_body::store::RigidStore;

use super::pose::register_cell_at;
use super::{solid_word, with_solids, Callees, SCRATCH_RESET};
use crate::step::entities::dispatch;
use crate::step::{aligned_frame, Host};

/// `E47SolidState::Vf17x` (0x529a50) on `state`: the rotation from the orientation, times the diagonal when the gate is
/// positive.
pub(crate) fn vf17x_at(host: &dyn Host, mem: &mut Mem, state: u32) {
    host.ran_direct();
    let mut callees = Callees { mem: mem.clone(), host };
    with_solids(host, mem, |s| layout::refresh_state_rotation(s, state, &mut callees))
        .expect("an original callee is unavailable");
}

/// The calls the window steps make outside the body (`CellHost`, `StateHost`), as the original makes them. The state
/// refresh stores the body on the solids' store before slot 16 (`Vf16Helper`, or the wheel's `M3B5B0`), which reads it
/// there.
struct Window<'a> {
    mem: Mem,
    host: &'a dyn Host,
    this: u32,
    esp: u32,
}

impl CellHost for Window<'_> {
    fn register_cell(&mut self, link: u32, x: f32, y: f32) -> Result<(), HostUnavailable> {
        register_cell_at(&mut self.mem, self.host, self.esp, self.this + link, x, y);
        Ok(())
    }
}

impl StateHost for Window<'_> {
    fn refresh_state(&mut self, body: &Body) {
        let this = self.this;
        with_solids(self.host, &mut self.mem, |s| s.store_body(this, body));
        dispatch::refresh_state(self.host, &mut self.mem, 0, this);
    }
}

/// `CSolid::VfDx` (0x52cfd0) on `this` with `a` entered at `sp`: the back step to fraction `a` of the window.
pub(crate) fn back_step_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32, a: f32) {
    host.ran_direct();
    let esp = host.call_esp(sp);
    // The callee's own frame: its calls placed by the host (sp 0) land below it.
    let host = &crate::step::car_body::Frame::new(host, esp);
    let mut calls = Window { mem: mem.clone(), host, this, esp };
    with_solids(host, mem, |s| layout::solid_back_step(s, &mut calls, this, a))
        .expect("an original callee is unavailable");
}

/// `CSolid::VfEx` (0x52d110) on `this` with `a` entered at `sp`: the rest of the window (`a` seconds of its time).
pub(crate) fn advance_rest_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32, a: f32) {
    host.ran_direct();
    let esp = host.call_esp(sp);
    // The callee's own frame: its calls placed by the host (sp 0) land below it.
    let host = &crate::step::car_body::Frame::new(host, esp);
    let mut calls = Window { mem: mem.clone(), host, this, esp };
    with_solids(host, mem, |s| layout::solid_advance_rest(s, &mut calls, this, a))
        .expect("an original callee is unavailable");
}

/// `CSolid::E43Vf48` (0x529dc0, slot 18): `CEntity::E43Vf48` on the body, then the window's start. Returns `this + 0x2e0`.
pub(crate) fn window_start_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32) -> u32 {
    host.ran_direct();
    let esp = host.call_esp(sp);
    // The callee's own frame: its calls placed by the host (sp 0) land below it.
    let host = &crate::step::car_body::Frame::new(host, esp);
    crate::step::entities::walk_at(
        host,
        mem,
        esp - 0x10,
        this,
        crate::step::entities::EntityWalk::Gated(crate::entities::tree::ChildCall::Init),
    );
    with_solids(host, mem, |s| layout::solid_window_start(s, this));
    this + 0x2e0
}

/// `CSolid::E43Vf90`'s and `E43Vf94`'s calls (`layout::RestHost`): the body's slot 18 (E43Vf90 only) and the event's emit
/// through the host, and `CEntity::E43Vf90`'s (`E43Vf94`'s) filing from the solid's own slots. `frame` is the original's
/// frame (`(esp - 4) & !0xf`, less 0x64): the calls enter 0x10 below it (0x14 for the emit, after the event's pointer),
/// and the event is at +0x14. The filing reads the solid's words on the solids' store.
struct Wake<'a> {
    host: &'a dyn Host,
    mem: Mem,
    scratch: u32,
    eax: u32,
}

impl core_layout::FilingHost for Wake<'_> {
    fn filing(&mut self, mem: &Mem, object: u32) -> Result<Filing, HostUnavailable> {
        layout::solid_filing_with(mem, object, |at| solid_word(self.host, mem, at))
    }
}

impl core_layout::RefileHost for Wake<'_> {
    fn parent_refile(&mut self, parent: u32) -> Result<u32, HostUnavailable> {
        Ok(dispatch::refile(self.host, &mut self.mem, self.scratch - 0x10, parent))
    }
}

impl layout::RestHost for Wake<'_> {
    fn start_window(&mut self, mem: &mut Mem, this: u32) -> Result<(), HostUnavailable> {
        dispatch::init_pass(self.host, mem, self.scratch - 0x10, this);
        Ok(())
    }

    fn emit(&mut self, _mem: &Mem, _event: &BodyEvent) -> Result<(), HostUnavailable> {
        // The body event has no host consumer: an empty emit leaves nothing a later read sees (eax 0): counted only.
        self.host.ran_direct();
        Ok(())
    }
}

impl layout::VerySoftHost for Wake<'_> {
    fn entity_name(&mut self, mem: &Mem, this: u32) -> Result<(), HostUnavailable> {
        dispatch::name(self.host, mem, this);
        Ok(())
    }

    fn entity_refile(&mut self, mem: &mut Mem, sp: u32, this: u32) -> Result<(), HostUnavailable> {
        crate::step::physics_core::entity_vf158_at(self.host, mem, sp, this);
        Ok(())
    }

    fn emit(&mut self, _mem: &mut Mem, _frame: u32, _event: &BodyEvent) -> Result<u32, HostUnavailable> {
        // The body event has no host consumer: an empty emit leaves eax 0: counted only.
        self.host.ran_direct();
        Ok(0)
    }
}

/// Asserts that a body with no parent has `CSolid`'s filing slots (`CEntity::E43Vf90` and `E43Vf94` file it again).
fn check_filing(host: &dyn Host, mem: &Mem, this: u32) {
    // The parent (+0x44) through the held parent id (the image's when the body is not in the table).
    let typed = host.typed();
    let parent = crate::entities::layout::parent_address(&typed.entities, mem, this);
    drop(typed);
    assert!(
        parent != 0 || layout::solid_filing_with(mem, this, |at| solid_word(host, mem, at)).is_ok(),
        "the body's filing slots are not CSolid's"
    );
}

/// `CSolid::E43Vf90` (0x52bf30, slot 36): the body's wake (`layout::solid_wake`).
pub(crate) fn e43vf90_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32) -> u32 {
    check_filing(host, mem, this);
    host.ran_direct();
    let esp = host.call_esp(sp);
    // The callee's own frame: its calls placed by the host (sp 0) land below it.
    let host = &crate::step::car_body::Frame::new(host, esp);
    let mut wake = Wake { host, mem: mem.clone(), scratch: aligned_frame(esp) - 0x64, eax: 0 };
    with_solids(host, mem, |s| layout::solid_wake(s, &mut wake, this)).expect("an original callee is unavailable");
    wake.eax
}

/// `CSolid::E43Vf94` (0x52c130, slot 37): the body's sleep (`layout::solid_sleep`).
pub(crate) fn e43vf94_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32) -> u32 {
    check_filing(host, mem, this);
    host.ran_direct();
    let esp = host.call_esp(sp);
    // The callee's own frame: its calls placed by the host (sp 0) land below it.
    let host = &crate::step::car_body::Frame::new(host, esp);
    let mut sleep = Wake { host, mem: mem.clone(), scratch: aligned_frame(esp) - 0x64, eax: 0 };
    with_solids(host, mem, |s| layout::solid_sleep(s, &mut sleep, this)).expect("an original callee is unavailable");
    sleep.eax
}

/// `CSolid::E43Vf158` (0x52c030, slot 86): make a parentless body very soft, refile it, then emit SLEEP.
pub(crate) fn e43vf158_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32) -> u32 {
    check_filing(host, mem, this);
    host.ran_direct();
    let esp = host.call_esp(sp);
    // The callee's own frame: its calls placed by the host (sp 0) land below it.
    let host = &crate::step::car_body::Frame::new(host, esp);
    let frame = ((esp - 4) & !0xF) - 0x64;
    let mut soft = Wake { host, mem: mem.clone(), scratch: frame, eax: 0 };
    with_solids(host, mem, |s| layout::solid_soften(s, &mut soft, this, frame))
        .expect("an original callee is unavailable")
}

/// `E47_Vf54Helper`'s entity call: `E43_EntityVf54Fwd` (0x519ca0) tail-jumps to slot 1 of the body's `+0x5c` object,
/// which is entered where the forwarder is (`sp`, 8 below the helper's entry).
struct EntityVf54<'a> {
    host: &'a dyn Host,
    mem: Mem,
    this: u32,
    sp: u32,
}

impl EntityScratchTailHost for EntityVf54<'_> {
    fn entity_scratch_tail(&mut self) -> Result<(), HostUnavailable> {
        let object = self.this + 0x5c;
        let slot1 = layout::vtable_target(&self.mem, object, 4);
        crate::step::call_or_trivial(self.host, self.sp, slot1, object, &[]);
        Ok(())
    }
}

/// `E47_Vf54Helper` (0x52b6b0, `layout::scratch_reset_after_entity`): the entity call, then the scratch's slot 1.
pub(crate) fn scratch_reset_after_entity_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32) -> u32 {
    assert_eq!(
        layout::vtable_target(mem, this + 0x280, 4),
        SCRATCH_RESET,
        "the scratch's slot 1 is not E47SolidScratch::Vf04"
    );
    host.ran_direct();
    let esp = host.call_esp(sp);
    // The callee's own frame: its calls placed by the host (sp 0) land below it.
    let host = &crate::step::car_body::Frame::new(host, esp);
    let mut entity = EntityVf54 { host, mem: mem.clone(), this, sp: esp - 8 };
    with_solids(host, mem, |s| layout::scratch_reset_after_entity(s, this, &mut entity))
        .expect("an original callee is unavailable");
    this + 0x280 + 0x120
}

/// `Vf16Helper` (0x52b6d0) on `body`: `Vf17x` on `+0xe0` twice, then `CBody::Vf40`.
pub(crate) fn vf16_helper_at(host: &dyn Host, mem: &mut Mem, body: u32) -> u32 {
    host.ran_direct();
    let mut callees = Callees { mem: mem.clone(), host };
    with_solids(host, mem, |s| layout::refresh_and_reset(s, body, &mut callees))
        .expect("an original callee is unavailable")
}
