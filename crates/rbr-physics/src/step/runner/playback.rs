//! A recording's playback on the runner: each step's control emitted, then `StepForward`.

use crate::mem::Mem;
use rbr_recording::CONTROL_BYTES;

use super::heap::RunGuard;
use super::image::LOAD_STATE;
use super::{Runner, EMIT, EMIT_OFFSET, STEP_FORWARD};
use crate::fpu::Precision;
use crate::step::{Regs, Return};

/// One playback step from the call slot `slot` (`StepForward`'s return address slot, `regs` the other registers):
/// the control payload `control` (`None` for the image's own step, whose control was emitted before it) through NGP's
/// control input ([`emit`]), then `StepForward(substeps)`; its calls are host calls from `slot`. The return address
/// and the argument are not staged: nothing reads them back.
pub fn step(runner: &Runner, regs: Regs, slot: u32, control: Option<&[u8; CONTROL_BYTES]>, substeps: u32) -> Return {
    let _run = RunGuard::new(&runner.run_depth);
    let _ngp = crate::ngp::layout::address::Scope::new(runner.ngp_base);
    let _run = crate::exe_view::Scope::new(runner.singletons.get());
    // The runner steps NGP physics only (production entries need NGP): the load's settle steps
    // run on the game's thread, at D3D's control word `0x7f`; the race's steps run on NGP's thread, at `0x27f`
    // (`notes/ngp.md`, "x87 precision").
    let pc53 = runner.app_state() != LOAD_STATE;
    crate::fpu::set_precision(if pc53 { Precision::Pc53 } else { Precision::Pc24 });
    if let Some(control) = control {
        emit(runner, regs, slot, control);
    }
    let entry = Regs { esp: slot, ..regs };
    let mut mem = runner.step_mem();
    runner.with_frame(STEP_FORWARD, &entry, || {
        crate::step::physics_core::step_forward_at(runner.host(), &mut mem, &entry, substeps)
    })
}

/// [`step`]'s `Emit` of the payload `control`, its eight words as values: NGP hands the payload to the player car's control input itself;
/// the car has no connection on the emit, and NGP's walk of the other listeners reaches no physics (`notes/ngp.md`,
/// "Controls under NGP").
pub(super) fn emit(runner: &Runner, regs: Regs, slot: u32, control: &[u8; CONTROL_BYTES]) {
    let at = crate::exe_view::signal_manager(&runner.raw) + EMIT_OFFSET;
    let entry = Regs { ecx: at, esp: slot, ..regs };
    let car = runner.car();
    let mut mem = runner.step_mem();
    let payload: [u32; 8] = std::array::from_fn(|k| u32::from_le_bytes(control[4 * k..4 * k + 4].try_into().unwrap()));
    runner.with_frame(EMIT, &entry, || {
        crate::step::car_body::update_seed_at(runner.host(), &mut mem, car, payload);
    });
}

/// Guards a step on the runner's held typed state: marks it changed when dropped, and drops it on panic.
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
            self.0.release_held();
        }
    }
}

/// The words `UpdateSeed` gives `Assist8DF0` after a call for help: 1, 0.5 and 4.0.
const ASSIST_WORDS: [u32; 3] = [1, 0x3F00_0000, 0x4080_0000];

/// An image's playback: every step enters `StepForward` from the image's call slot with its registers; a step's
/// control payload goes to the control input as a value.
pub struct Playback {
    pub runner: Runner,
    regs: Regs,
    slot: u32,
}

impl Playback {
    /// The playback of a memory image built by the boot (`rbr-standalone --boot`): `StepForward` entered from
    /// `slot` with `regs`.
    pub fn from_image(mem: Mem, regs: Regs, slot: u32, keep_going: bool) -> Self {
        // The summary mode's scratch: the call stack below the entry slot (0x1000 a nesting level,
        // 1 MiB registered).
        #[cfg(feature = "image-survey")]
        mem.survey_scratch(&[slot.wrapping_sub(0x10_0000)..slot.wrapping_add(0x1000)]);
        let ngp_base = crate::ngp::layout::address::base_in(&mem);
        Playback { runner: Runner { ngp_base, ..Runner::new(mem, keep_going) }, regs, slot }
    }

    /// [`step`] with the payload `control` (`None` for the image's own step). A stop panics as [`Runner::enter`].
    /// The step runs on the typed state installed at boot, held after it (dropped on a stop); readers between steps
    /// see it through [`Runner::with_held`].
    pub fn step(&self, control: Option<&[u8; CONTROL_BYTES]>, substeps: u32) -> Return {
        let _typed = HeldTyped::hold(&self.runner);
        step(&self.runner, self.regs, self.slot, control, substeps)
    }

    /// `NotifyA`'s vector (`p[4..8]` of `CSigCarToCarInputFilter`): `MB560` of the car's vector at +0x220, as `CCar::Vf28x`
    /// (0x4ea020) walks it before the emit at +0x860. Called between steps, from the step's entry frame, with the walk's
    /// output in the scratch below it. Read-only on the car; the walk's node hooks store what a step stores. On the
    /// typed state when it is held across steps.
    pub fn notify_a_vector(&self) -> [f32; 4] {
        let _run = RunGuard::new(&self.runner.run_depth);
        let _ngp = crate::ngp::layout::address::Scope::new(self.runner.ngp_base);
        let _globals = crate::exe_view::Scope::new(self.runner.singletons.get());
        let entry = Regs { esp: self.slot, ..self.regs };
        let scratch = (self.slot - 0x100) & !0xf;
        let (car, frame) = (self.runner.car(), crate::entities::layout::identity_root());
        // As values (`entities::op`): none of the call's words, which the next step's frames write before any read
        // (residue audit).
        // The walk's output slot (`scratch`) names it only: the row is a value.
        let mut done = crate::math::vec::Vec4::default();
        self.runner.with_frame(STEP_FORWARD, &entry, || {
            let host = self.runner.host();
            host.with_image(&mut |mem| {
                let row = crate::step::entities::load_row(host, mem, car + 0x220);
                done = crate::step::entities::mb560(host, mem, frame, row, car, scratch);
                None
            });
        });
        self.runner.held_changed();
        [done.x, done.y, done.z, done.w]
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
        let car = self.runner.car();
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
        emit(&self.runner, self.regs, self.slot, control);
        self.runner.held_changed();
    }
}
