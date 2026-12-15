//! A recording's playback on the runner: each step's control emitted, then `StepForward`.

use crate::mem::Mem;
use rbr_recording::CONTROL_BYTES;

use super::heap::RunGuard;
use super::image::{app_state, CAR_PTR, LOAD_STATE};
use super::{Runner, EMIT, EMIT_OFFSET, STEP_FORWARD};
use crate::fpu::Precision;
use crate::step::{Regs, Return};

/// One playback step from the call slot `slot` (`StepForward`'s return address slot, `regs` the other registers):
/// the control at `control` (`None` for the image's own step, whose control was emitted before it) through NGP's
/// control input ([`emit`]), then `StepForward(1)`; its calls are host calls from `slot`.
pub fn step(runner: &Runner, regs: Regs, slot: u32, control: Option<u32>, substeps: u32) -> Return {
    let _run = RunGuard::new(&runner.run_depth);
    let _ngp = crate::ngp::layout::address::Scope::new(runner.ngp_base);
    let _run = crate::exe_view::Scope::new(runner.singletons.get());
    // The runner steps NGP physics only (production entries need NGP): the load's settle steps
    // run on the game's thread, at D3D's control word `0x7f`; the race's steps run on NGP's thread, at `0x27f`
    // (`notes/ngp.md`, "x87 precision").
    let pc53 = app_state(&runner.raw) != LOAD_STATE;
    crate::fpu::set_precision(if pc53 { Precision::Pc53 } else { Precision::Pc24 });
    if let Some(control) = control {
        emit(runner, regs, slot, control);
    }
    runner.step_mem().set_u32(slot + 4, substeps);
    let entry = Regs { esp: slot, ..regs };
    let mut mem = runner.step_mem();
    runner.with_frame(STEP_FORWARD, &entry, || {
        crate::step::physics_core::step_forward_at(runner.host(), &mut mem, &entry, substeps)
    })
}

/// [`step`]'s `Emit` of the payload at `control`: NGP hands the payload to the player car's control input itself;
/// the car has no connection on the emit, and NGP's walk of the other listeners reaches no physics (`notes/ngp.md`,
/// "Controls under NGP").
pub(super) fn emit(runner: &Runner, regs: Regs, slot: u32, control: u32) {
    let at = crate::exe_view::signal_manager(&runner.raw) + EMIT_OFFSET;
    let entry = Regs { ecx: at, esp: slot, ..regs };
    let car = runner.raw.u32(CAR_PTR);
    let mut mem = runner.step_mem();
    let payload = crate::step::car_body::payload_words(&mem, control);
    runner.with_frame(EMIT, &entry, || {
        crate::step::car_body::update_seed_at(runner.host(), &mut mem, car, payload);
    });
}

/// Guards a step on the runner's held typed state: marks it changed when dropped, and lowers on panic so
/// post-mortem image inspection sees the latest state.
struct HeldTyped<'a>(&'a Runner);

impl<'a> HeldTyped<'a> {
    fn hold(runner: &'a Runner) -> Self {
        debug_assert!(runner.has_typed(), "Playback::step requires Typed installed at boot");
        HeldTyped(runner)
    }
}

impl Drop for HeldTyped<'_> {
    fn drop(&mut self) {
        self.0.held_changed();
        if std::thread::panicking() {
            self.0.lower_typed(false);
        }
    }
}

/// The return address of the driver's `StepForward` call.
pub const SENTINEL: u32 = 0xfeed_0000;

/// The words `UpdateSeed` gives `Assist8DF0` after a call for help: 1, 0.5 and 4.0.
const ASSIST_WORDS: [u32; 3] = [1, 0x3F00_0000, 0x4080_0000];

/// An image's playback: every step enters `StepForward` from the image's call slot with its registers, and a step's
/// control payload is written at the bottom of the image's stack.
pub struct Playback {
    pub runner: Runner,
    regs: Regs,
    slot: u32,
    control_at: u32,
}

impl Playback {
    /// The playback of a memory image built by the boot (`rbr-standalone --boot`): `StepForward` entered from
    /// `slot` with `regs`, the control payload written at `control_at`.
    pub fn from_image(mem: Mem, regs: Regs, slot: u32, control_at: u32, keep_going: bool) -> Self {
        // The summary mode's scratch: the call stack below the entry slot (0x1000 a nesting level,
        // 1 MiB registered) and the per-step control payload buffer.
        #[cfg(feature = "image-survey")]
        mem.survey_scratch(&[
            slot.wrapping_sub(0x10_0000)..slot.wrapping_add(0x1000),
            control_at..control_at.wrapping_add(CONTROL_BYTES as u32),
        ]);
        let ngp_base = crate::ngp::layout::address::base_in(&mem);
        Playback { runner: Runner { ngp_base, ..Runner::new(mem, keep_going) }, regs, slot, control_at }
    }

    /// [`step`] with the payload `control` (`None` for the image's own step). A stop panics as [`Runner::enter`].
    /// The car's typed state is in typed storage over the step: lifted before it unless it is held already, and held
    /// after it (lowered on a stop); readers between steps see it through [`Runner::image`]. The payload and the return slot are the step's own stack words.
    pub fn step(&self, control: Option<&[u8; CONTROL_BYTES]>, substeps: u32) -> Return {
        let mut mem = self.runner.step_mem();
        let control = control.map(|c| {
            mem.map(self.control_at, c);
            self.control_at
        });
        mem.set_u32(self.slot, SENTINEL);
        let _typed = HeldTyped::hold(&self.runner);
        step(&self.runner, self.regs, self.slot, control, substeps)
    }

    /// `NotifyA`'s vector (`p[4..8]` of `CSigCarToCarInputFilter`): `MB560` of the car's vector at +0x220, as `CCar::Vf28x`
    /// (0x4ea020) walks it before the emit at +0x860. Called between steps, from the step's entry frame, with the walk's
    /// output in the scratch below it. Read-only on the car; the walk's node hooks store what a step stores. On the
    /// typed state when it is held across steps.
    pub fn notify_a_vector(&self) -> [f32; 4] {
        let _run = RunGuard::new(&self.runner.run_depth);
        let mem = self.runner.step_mem();
        let entry = Regs { esp: self.slot, ..self.regs };
        let scratch = (self.slot - 0x100) & !0xf;
        let (car, frame) = (mem.u32(CAR_PTR), crate::entities::layout::identity_root());
        // As values (`entities::op`): none of the call's words, which the next step's frames write before any read
        // (residue audit).
        self.runner.with_frame(STEP_FORWARD, &entry, || {
            let host = self.runner.host();
            host.with_image(&mut |mem| {
                let row = crate::step::entities::load_row(host, mem, car + 0x220);
                let done = crate::step::entities::mb560(host, mem, frame, row, car, scratch);
                crate::step::entities::store_row(host, mem, scratch, done);
                None
            });
        });
        self.runner.held_changed();
        mem.f32s(scratch)
    }

    /// Ours: `CCar::Assist8DF0` (0x4e8df0) on the car with the call for help's words (1, 0.5, 4.0), as `UpdateSeed`
    /// calls it after its motion probe, here without the probe, between steps from the control emit's frame
    /// (`rbr_gameplay::fall`). Its `CSigOutsideAssistance` is taken with the next step's ([`Runner::take_outside_assistance`]).
    pub fn assist(&self) {
        let _run = RunGuard::new(&self.runner.run_depth);
        let _ngp = crate::ngp::layout::address::Scope::new(self.runner.ngp_base);
        let _run = crate::exe_view::Scope::new(self.runner.singletons.get());
        crate::fpu::set_precision(Precision::Pc53);
        let _typed = HeldTyped::hold(&self.runner);
        let mut mem = self.runner.step_mem();
        let car = mem.u32(CAR_PTR);
        let entry = Regs { ecx: crate::exe_view::signal_manager(&mem) + EMIT_OFFSET, esp: self.slot, ..self.regs };
        self.runner.with_frame(EMIT, &entry, || {
            crate::step::car_body::assist_at(self.runner.host(), &mut mem, car, ASSIST_WORDS);
        });
    }

    /// Only the `Emit` of [`Playback::step`]: the state the next step starts from. On the typed state when it is held across steps.
    pub fn emit(&self, control: &[u8; CONTROL_BYTES]) {
        let _run = RunGuard::new(&self.runner.run_depth);
        let _ngp = crate::ngp::layout::address::Scope::new(self.runner.ngp_base);
        let _run = crate::exe_view::Scope::new(self.runner.singletons.get());
        self.runner.step_mem().map(self.control_at, control);
        emit(&self.runner, self.regs, self.slot, self.control_at);
        self.runner.held_changed();
    }
}
