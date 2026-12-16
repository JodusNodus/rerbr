//! The [`Host`]: a host call runs the binding at its
//! address on the same [`Mem`], so the bound functions call each other directly. A call to an address with no binding,
//! or a binding that declines, has no original to fall back to: it stops the run ([`Stop`]), or with `keep_going` is
//! logged and answers zero, so one run lists every address the step still lacks (after the first stop the
//! zeros change its path: rbr-recomp's `rerbr/harness/pure_check.py` lists them exactly, from the hybrid).
//!
//! Code outside the bindings whose effect is known runs as a stand-in ([`StandIn`]): functions that only return,
//! the runner-only CRT allocator, the CRT sine and cosine and vector iterators and `QueryPerformanceCounter`. No
//! signal's connection list is walked: the emits are typed events ([`crate::step::events`]), so no connection's `Invoke`
//! and no listener is ever entered.
//!
//! The stack is the image's, in `Mem`: a call with `sp == 0` runs its callee from `(esp - 0x1000) & !0xf` below the
//! running binding's entry, as the bridge does, with the return address `CALL_RET` and the arguments written there.

use std::cell::{Cell, Ref, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::math::trig;
use crate::mem::{Backend, Mem, PagesSnapshot};
use crate::store::typed::Typed;

use crate::step::{Called, Host, Regs, Return, STACK_ARGS};

mod compare;
#[cfg(feature = "poison")]
mod gate;
mod heap;
mod image;
mod playback;
mod stand_in;
mod watch;

use crate::step::rigid_body::OPERATOR_NEW as CRT_NEW;
pub use compare::{
    frame_bytes, frame_words, is_ngp_padding, recorded_words, stale_mask, static_mask, to_words, word_name, Compare,
    Diff, FRAME_WORDS, NGP_PADDING_WHEEL,
};
use heap::{Base, RunGuard, RunHeap, RunMemory};
pub use heap::{ALLOCATOR_HEAP_BASE, ALLOCATOR_HEAP_END};
pub use image::{CAR_BYTES, CAR_PTR};
pub use playback::{step, Playback};
pub(crate) use stand_in::is_ret;
pub use stand_in::{stand_in, StandIn};
pub(crate) use watch::Watch;
pub use watch::{PARTICLE_EVENT_BYTES, TYRE_PARTICLES_BYTES};

/// The return address a host call leaves in its callee's slot; never mapped (`CALL_RET` in the retired `rust_step.py`).
pub const CALL_RET: u32 = 0xfeed_2000;

/// `CPhysics::StepForward`.
pub const STEP_FORWARD: u32 = 0x5273a0;
/// `CSignalManager::CMultiSignal1<const CSigCarControl&>::Emit`, on the signal at `[0x893600] + EMIT_OFFSET`: the
/// plugin's playback emits each step's recorded control with it before `StepForward(1)` (the retired `rust_step.py`'s `advance`).
pub const EMIT: u32 = 0x48cd90;
const EMIT_OFFSET: u32 = 0xc90;

const CRT_COS: u32 = 0x53f3a0;
const CRT_SIN: u32 = 0x53f3b0;
/// The executable's static `operator new` (`msvcprt:newop_s`); `operator new[]` tail-jumps here.
const CRT_NEW_ARRAY: u32 = 0x70bf84;
/// The matching scalar and array delete entries in the executable's CRT block.
pub(crate) const CRT_DELETE: u32 = 0x70c260;
const CRT_DELETE_ARRAY: u32 = 0x70c27e;
/// `QueryPerformanceCounter`'s import slot (`0x729190`) holds this address in a standalone boot: one nothing maps,
/// which the runner answers as the counter ([`StandIn::Counter`]).
pub const QUERY_PERFORMANCE_COUNTER: u32 = 0xFEED_3000;

/// The term `CScratch::FillOutputs` (0x532f10, `crate::tyre::noise_signal`) folds into word 1 of the tyre-noise block
/// of `scratch`, from the step it ended (`dt` its divisor, `Step`'s second word): `(tread depth + carcass radius - c -
/// state +0x48) / dt`, which nothing in `Step` changes after it. `None` when the step took the no-contact path, which
/// clears the block's flag (`+0x47c`).
fn tyre_term(host: &dyn Host, _mem: &Mem, scratch: u32, dt: f32) -> Option<f32> {
    use crate::tyre::layout::sig;
    // The tyre's words as the step left them (the held tyre's while the step holds it), and its definition's
    // tread depth and carcass radius from the held definition.
    let typed = host.typed();
    let (flag, hub, depth) = crate::tyre::layout::car::read(&typed, scratch, |t| {
        (t.scratch.signal[sig::FLAG], t.scratch.hub_height, t.state.penetration_depth)
    });
    if flag == 0 {
        return None;
    }
    let def = crate::tyre::layout::car::def_pointer(&typed, scratch);
    let setup = typed.defs.tyre(def).expect("the stepped tyre's definition is held").setup();
    Some((setup.tread_depth + setup.carcass_radius - hub - depth) / dt)
}

/// Why the pure run could not go on: the callee at `addr`, called from the binding at `caller` (0: the driver).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stop {
    Unbound { addr: u32, caller: u32 },
    Declined { addr: u32, caller: u32, why: &'static str },
}

/// The panic payload of a strict stop, so the driver tells it from a port's own failure.
#[derive(Debug)]
pub struct Stopped(pub Stop);

/// The memory of a run at the stage start, for an in-process restart ([`Runner::snapshot`]).
#[derive(Clone)]
pub struct RunSnapshot {
    pages: Option<PagesSnapshot>,
    heap: RunHeap,
    typed: Option<Typed>,
    app_state: Option<u32>,
}

/// Runs bindings on `mem`, which must share its bytes with its clones (a backend's).
pub struct Runner {
    /// The image the runs read and write (their clones share its bytes: [`Runner::lend`]). Between steps the code here
    /// reaches it through [`Runner::image`] and [`Runner::image_mut`] only.
    raw: Mem,
    /// The boot's route (`store::boot_store`), until [`Runner::end_boot`].
    boot_route: Option<(std::ops::Range<u32>, Arc<dyn crate::mem::Backend>)>,
    /// The image [`Runner::image`] and [`Runner::image_mut`] hand out: the same bytes, and with the `poison` feature the
    /// gate's checks ([`gate`]).
    mem: Mem,
    heap: Arc<Mutex<RunHeap>>,
    /// The bindings running, which the allocator's unwritten-read log watches.
    run_depth: Arc<AtomicUsize>,
    /// Clones of `mem` for the runs' contexts and the host calls' argument writes, so a run takes one instead of
    /// cloning `mem` (and dropping the clone) each time ([`Runner::lend`]).
    spare: RefCell<Vec<Mem>>,
    /// Log a stop and answer zero instead of stopping.
    pub keep_going: bool,
    /// [`stand_in`] of the addresses entered with no binding.
    stand_ins: RefCell<HashMap<u32, Option<StandIn>>>,
    /// The runs entered ([`Host::entered`]).
    entered: Cell<u64>,
    /// The running frames (address and entry registers but the stack's), innermost last.
    frames: RefCell<Vec<(u32, Registers)>>,
    /// Every stop met (with `keep_going`), with its count.
    pub stops: RefCell<BTreeMap<Stop, u64>>,
    /// When each stop was first met: the stops met before it, and the runs by then.
    pub first_met: RefCell<BTreeMap<Stop, (usize, u64)>>,
    /// `QueryPerformanceCounter`'s count.
    ticks: Cell<u64>,
    /// Whether the tyre-particle payloads are kept (the live viewer's particles; off in every check).
    pub keep_tyre_particles: bool,
    /// Whether the boot's handover keeps the tyre lab's footprint spans (`rbr-standalone --tyre-image`,
    /// `step::read::tyre_probe_image`; off in every check), and the spans it kept.
    pub keep_tyre_image: bool,
    tyre_image: Option<Vec<(u32, Vec<u8>)>>,
    /// Whether the steered wheels' adds to the steering torque sum are kept (`rbr-standalone --steer-breakdown`; off
    /// in every check), and those kept since the last [`Runner::take_steer_torques`].
    pub keep_steer_torques: bool,
    steer_torques: RefCell<Vec<crate::wheel::layout::SteerTorque>>,
    /// The watched emits' kept payloads and counts ([`Watch`]).
    captures: Watch,
    /// NGP.dll's base in this image, 0 without NGP: the runs see it through [`crate::ngp::layout::address::Scope`].
    pub ngp_base: u32,
    /// The application's state word (`[APPLICATION] + APP_STATE`), taken from the image where the boot hands over
    /// ([`Runner::set_typed`]) and set by [`Runner::set_app_state`] after: its image word is retired.
    app_state: Cell<Option<u32>>,
    /// The singleton pointers captured at the end of boot ([`Runner::set_typed`] outside construction): the runs read
    /// them through [`crate::exe_view::Scope`], and their image words are retired.
    pub singletons: Cell<Option<crate::exe_view::Singletons>>,
    /// The constant blocks the handover captured ([`Runner::set_typed`]): the image after it is these alone.
    consts: Option<Arc<crate::store::const_blocks::ConstBlocks>>,
    /// The experimental physics models (ours) the runs step: one value, no hidden per-thread state.
    pub models: crate::step::models::Models,
    /// The typed state from boot on ([`Runner::hold_for_boot`], then [`Runner::set_typed`]), held across steps: a step
    /// runs on it, [`Runner::image_mut`] drops it.
    held: RefCell<Option<Typed>>,
    /// Whether the held state changed since it was last lowered (a step or a run between steps on it).
    stale: Cell<bool>,
    /// The gate's checks behind `mem` (the `poison` feature).
    #[cfg(feature = "poison")]
    gate: Arc<gate::Gate>,
    /// `mem` with the typed state's words poisoned while a step holds them (the `poison` feature): the clones the runs
    /// get ([`Runner::lend`]).
    #[cfg(feature = "poison")]
    poisoned: RefCell<Option<Mem>>,
}

impl Runner {
    pub fn new(mem: Mem, keep_going: bool) -> Self {
        let runtime = mem.ngp_runtime().cloned();
        let run_depth = Arc::new(AtomicUsize::new(0));
        let heap = Arc::new(Mutex::new(RunHeap::new(run_depth.clone())));
        let pages = mem.pages().cloned();
        // A boot's route (its definition store over the boot heap, `store::boot_store`) widens the region the
        // backend holds down to the route's start until the boot ends ([`Runner::end_boot`]). A route over the
        // allocator's region is another runner's image (a clone of [`Runner::image`]), which the backend wraps whole.
        let boot_route = mem.route().filter(|(range, _)| range.end <= ALLOCATOR_HEAP_BASE);
        let low = boot_route.as_ref().map_or(ALLOCATOR_HEAP_BASE, |(range, _)| range.start);
        let backend = Arc::new(RunMemory { base: Base::new(mem), heap: heap.clone() });
        // Paged memory outside the allocator's region (and the boot route) is read and written directly.
        let mut mem = match pages {
            Some(pages) => Mem::with_pages_around(pages, low..ALLOCATOR_HEAP_END, backend),
            None => Mem::with_backend(backend),
        };
        if let Some(runtime) = runtime {
            mem.set_ngp_runtime(runtime);
        }
        #[cfg(feature = "poison")]
        let gate = Arc::new(gate::Gate::new(mem.clone()));
        Runner {
            #[cfg(not(feature = "poison"))]
            mem: mem.clone(),
            #[cfg(feature = "poison")]
            mem: gated(&gate, &mem),
            #[cfg(feature = "poison")]
            gate,
            raw: mem,
            boot_route,
            heap,
            run_depth,
            spare: RefCell::default(),
            keep_going,
            stand_ins: RefCell::default(),
            entered: Cell::new(0),
            frames: RefCell::default(),
            stops: RefCell::default(),
            first_met: RefCell::default(),
            ticks: Cell::new(1 << 40),
            keep_tyre_particles: false,
            keep_tyre_image: false,
            tyre_image: None,
            keep_steer_torques: false,
            steer_torques: RefCell::default(),
            models: crate::step::models::Models::default(),
            captures: Watch::default(),
            ngp_base: 0,
            singletons: Cell::new(None),
            consts: None,
            app_state: Cell::new(None),
            held: RefCell::default(),
            stale: Cell::new(false),
            #[cfg(feature = "poison")]
            poisoned: RefCell::default(),
        }
    }

    /// Sets the application's state (`SetAppState`'s store; its `CSigAppState` emit reaches only the car sound, which
    /// is not run).
    pub fn set_app_state(&self, state: u32) {
        self.app_state.set(Some(state));
    }

    /// The application's state: the boot's until [`Runner::set_app_state`].
    pub fn app_state(&self) -> u32 {
        self.app_state.get().expect("the application state is taken when the boot hands over")
    }

    /// The player's car (`g_8ef660`), as the boot hands it over; a runner the boot never handed over (a raw image's,
    /// for the tools that dump one) reads its image's word.
    pub fn car(&self) -> u32 {
        self.singletons.get().map_or_else(|| self.raw.u32(CAR_PTR), |globals| globals.car())
    }

    /// The pointer globals the boot hands over.
    pub fn globals(&self) -> crate::exe_view::Singletons {
        self.singletons.get().expect("the globals are taken when the boot hands over")
    }

    /// Whether the runner currently holds typed state.
    pub(crate) fn has_typed(&self) -> bool {
        self.held.borrow().is_some()
    }

    /// Installs the typed state the boot built into the runner: stepping and restarts run on it and never lift from
    /// the image. The first install is the boot's handover ([`Runner::hand_over`]); a restart's reinstalls.
    pub fn set_typed(&mut self, typed: Typed) {
        if self.singletons.get().is_none() {
            self.hand_over(&typed);
        }
        self.hold(typed, true);
    }

    /// The boot's handover: the pointer globals ([`crate::exe_view::Singletons`]) and the application state are
    /// captured, the exe's static data checked, and the image becomes the constant blocks alone
    /// ([`crate::store::const_blocks`]): from here a read outside them, and any write, panics in every build.
    fn hand_over(&mut self, typed: &Typed) {
        let singletons = crate::exe_view::Singletons::capture(&self.raw);
        crate::exe_view::check_static_data(&self.raw);
        if self.app_state.get().is_none() {
            self.app_state.set(Some(self.raw.u32(image::app_state_at(&self.raw))));
        }
        let mut ranges = crate::car_body::layout::const_ranges(&self.raw, singletons.car());
        ranges.extend(crate::entities::layout::const_ranges(&self.raw, &typed.entities));
        let runtime = self.raw.ngp_runtime().cloned();
        let systems = runtime.as_ref().map_or(&[][..], |r| &r.collision_systems[..]);
        ranges.extend(crate::collision::layout::const_ranges(
            &self.raw,
            systems,
            crate::stage::layout::SYSTEM_SIZE,
            singletons.manager_wall(),
            &typed.stage_blocks,
        ));
        if self.keep_tyre_image {
            self.tyre_image = Some(crate::step::read::tyre_image_spans(&self.raw, typed));
        }
        let consts = Arc::new(crate::store::const_blocks::ConstBlocks::capture(&self.raw, ranges));
        let image = consts.clone().into_mem(runtime);
        self.consts = Some(consts);
        self.singletons.set(Some(singletons));
        self.spare.borrow_mut().clear();
        #[cfg(feature = "poison")]
        self.poisoned.borrow_mut().take();
        self.mem = image.clone();
        self.raw = image;
    }

    /// Holds the typed state the boot is building, for `UpdateMrr` ([`Runner::update_mrr`]) to run on: its owned
    /// ranges poisoned under the `poison` feature, nothing retired yet. [`Runner::take_boot_typed`] takes it back.
    pub fn hold_for_boot(&self, typed: Typed) {
        self.hold(typed, false);
    }

    /// Holds `typed`. Before the handover (`handed_over` false: the boot's `UpdateMrr`) its owned ranges are poisoned
    /// under the `poison` feature; after it the image is the constant blocks alone, with nothing to poison.
    fn hold(&self, typed: Typed, #[cfg_attr(not(feature = "poison"), allow(unused_variables))] handed_over: bool) {
        #[cfg(feature = "poison")]
        if !handed_over {
            let owned = typed.owned();
            self.gate.hold(&owned);
            let mut poisoned = self.raw.clone();
            poisoned.poison(owned);
            poisoned.watch_writes(typed.watched());
            *self.poisoned.borrow_mut() = Some(poisoned);
        }
        *self.held.borrow_mut() = Some(typed);
        self.set_stale(false);
    }

    /// The typed state [`Runner::hold_for_boot`] held, back for the rest of the boot (NGP's init).
    pub fn take_boot_typed(&self) -> Typed {
        #[cfg(feature = "poison")]
        self.poisoned.borrow_mut().take();
        self.set_stale(false);
        self.held.borrow_mut().take().expect("the boot holds its typed state")
    }

    /// `CCar::UpdateA720(seed)` on `car` at `sp` up to its last call: the setups into the definitions, on the image,
    /// with nothing held.
    pub fn adopt_setups(&self, sp: u32, car: u32, seed: u32) {
        assert!(!self.has_typed(), "setup adoption runs before the boot holds its typed state");
        self.update_a720_frame(sp, car, |host, mem| crate::step::car_body::adopt_setups_at(host, mem, car, seed));
    }

    /// `UpdateA720`'s last call, `CCar::UpdateMrr`, in its frame at `sp`, on the typed state the boot holds
    /// ([`Runner::hold_for_boot`]).
    pub fn update_mrr(&self, sp: u32, car: u32) {
        assert!(self.has_typed(), "UpdateMrr runs on the typed state the boot holds");
        self.update_a720_frame(sp, car, |host, mem| crate::step::car_body::update_mrr_at(host, mem, car));
    }

    fn update_a720_frame(&self, sp: u32, car: u32, run: impl FnOnce(&dyn Host, &mut Mem)) {
        let _ngp = (self.ngp_base != 0 && self.frames.borrow().is_empty())
            .then(|| crate::ngp::layout::address::Scope::new(self.ngp_base));
        self.run_depth.fetch_add(1, Ordering::Relaxed);
        let mut mem = self.lend();
        let regs = Regs { ecx: car, esp: sp, ..Default::default() };
        self.with_frame(0x4ea720, &regs, || run(self.host(), &mut mem));
        self.give_back(mem);
        self.run_depth.fetch_sub(1, Ordering::Relaxed);
    }

    /// Marks the held state changed (after a step, or a run between steps on it), so [`Runner::image`] lowers it.
    pub(crate) fn held_changed(&self) {
        if self.held.borrow().is_some() {
            self.set_stale(true);
        }
    }

    fn set_stale(&self, stale: bool) {
        self.stale.set(stale);
        #[cfg(feature = "poison")]
        self.gate.set_stale(stale);
    }

    /// Drops the held typed state (nothing is lowered: every held word is retired, its typed copy the only one).
    pub(crate) fn release_held(&self) {
        #[cfg(feature = "poison")]
        self.poisoned.borrow_mut().take();
        self.held.borrow_mut().take();
        self.set_stale(false);
    }

    /// Drops the held typed state without lowering it (the image is about to be written whole: [`Runner::restore`]).
    fn drop_typed(&self) {
        #[cfg(feature = "poison")]
        {
            self.poisoned.borrow_mut().take();
            // The image is written whole next (a restart's boot image): nothing is retired from it until a typed state
            // is held again ([`Runner::set_typed`] retires it afresh).
            self.gate.retire(&[]);
        }
        self.held.borrow_mut().take();
        self.set_stale(false);
    }

    /// `raw` as the image, and `mem` over it.
    fn set_image(&mut self, raw: Mem) {
        assert!(self.held.borrow().is_none(), "the image changes with nothing held");
        #[cfg(feature = "poison")]
        {
            self.gate = Arc::new(gate::Gate::new(raw.clone()));
            self.mem = gated(&self.gate, &raw);
        }
        #[cfg(not(feature = "poison"))]
        {
            self.mem = raw.clone();
        }
        self.raw = raw;
    }

    /// Puts the allocator's blocks into the pages `mem` keeps the rest in (a boot image's), before anything runs: every
    /// access is then direct, and the bytes read before a caller wrote them are not logged
    /// ([`Runner::allocator_unwritten_reads`] stays empty). The blocks read and write as before: the region reads zero
    /// where nothing wrote, and a block is zero when allocated. For the live run; the checks keep the log.
    pub fn untrack_allocator(&mut self) {
        let Some(pages) = self.raw.pages().cloned() else {
            return;
        };
        let mut heap = self.heap.lock().unwrap_or_else(|p| p.into_inner());
        assert!(heap.live.is_empty() && self.runs() == 0, "the allocator moves before anything runs");
        pages.write(ALLOCATOR_HEAP_BASE, &vec![0; (ALLOCATOR_HEAP_END - ALLOCATOR_HEAP_BASE) as usize]);
        heap.pages = Some(pages.clone());
        drop(heap);
        let runtime = self.raw.ngp_runtime().cloned();
        let mut raw = match &self.boot_route {
            Some((range, backend)) => Mem::with_pages_around(pages, range.clone(), backend.clone()),
            None => Mem::with_pages(pages),
        };
        if let Some(runtime) = runtime {
            raw.set_ngp_runtime(runtime);
        }
        self.set_image(raw);
    }

    /// Ends the boot's route (its definition store, frozen by now): the image is the pages again, with the
    /// allocator's region alone held by the backend, so a step's accesses take today's one region check.
    pub fn end_boot(&mut self) {
        if self.boot_route.take().is_none() {
            return;
        }
        let pages = self.raw.pages().cloned().expect("a boot route is over pages");
        let tracked = self.heap.lock().unwrap_or_else(|p| p.into_inner()).pages.is_none();
        let mut raw = if tracked {
            let base = Base::Backend(Arc::new(pages.clone()));
            let backend = Arc::new(RunMemory { base, heap: self.heap.clone() });
            Mem::with_pages_around(pages, ALLOCATOR_HEAP_BASE..ALLOCATOR_HEAP_END, backend)
        } else {
            Mem::with_pages(pages)
        };
        if let Some(runtime) = self.raw.ngp_runtime().cloned() {
            raw.set_ngp_runtime(runtime);
        }
        self.spare.borrow_mut().clear();
        self.set_image(raw);
    }

    /// The tyre-particle payloads emitted since the last call (with [`Runner::keep_tyre_particles`]), in emit order.
    pub fn take_tyre_particles(&self) -> Vec<[u8; TYRE_PARTICLES_BYTES]> {
        self.captures.take_tyre_particles()
    }

    /// The tyre steps since the last call (with [`Runner::keep_tyre_particles`]), in order: each one's scratch and the
    /// term its `FillOutputs` folded into the tyre-noise block's word 1, `None` for the no-contact path
    /// (`rbr_recording::sound::TyreMax`).
    pub fn take_tyre_terms(&self) -> Vec<(u32, Option<f32>)> {
        self.captures.take_tyre_terms()
    }

    /// The steered wheels' adds to the steering torque sum since the last call (with [`Runner::keep_steer_torques`]),
    /// in step order.
    pub fn take_steer_torques(&self) -> Vec<crate::wheel::layout::SteerTorque> {
        self.steer_torques.take()
    }

    /// The damage, damping and engine-fire emits since the last call (with [`Runner::keep_tyre_particles`]), in emit
    /// order: each one's kind ([`PARTICLE_EMITS`]) and payload.
    pub fn take_particle_events(&self) -> Vec<(u32, [u8; PARTICLE_EVENT_BYTES])> {
        self.captures.take_particle_events()
    }

    /// The `CSigEngineFire` emits since the last call.
    pub fn take_engine_fires(&self) -> u32 {
        self.captures.take_engine_fires()
    }

    /// The image for a reader between steps: what the step left, the typed state's words included. Every reader
    /// outside a step goes through this (or [`Runner::image_mut`]) rather than `mem`, so the typed state can stay held
    /// across steps: it is lowered into the image first when it changed since the last
    /// lower (it stays held). Not inside a run. With the `poison` feature, a clone of it read after the next step
    /// panics at a held word until this is called again.
    pub fn image(&self) -> &Mem {
        if self.stale.get() {
            self.lower_held();
        }
        &self.mem
    }

    #[cold]
    #[inline(never)]
    fn lower_held(&self) {
        assert_eq!(self.run_depth.load(Ordering::Relaxed), 0, "the image is lowered between steps only");
        // Nothing is lowered between steps any more: every held word is retired (its typed copy the only one),
        // so only the staleness flag clears.
        self.set_stale(false);
    }

    /// Runs `read` on the typed state held across steps, without lowering it; `None` when nothing is held (the image
    /// holds every word then: [`Runner::unheld_image`]). For readers between steps that run every step, in the handover's
    /// scopes (the pointer globals, NGP's base) as a step is: the image holds no global.
    pub fn with_held<R>(&self, read: impl FnOnce(Option<&Typed>) -> R) -> R {
        let _exe = crate::exe_view::Scope::new(self.singletons.get());
        let _ngp = crate::ngp::layout::address::Scope::new(self.ngp_base);
        read(self.held.borrow().as_ref())
    }

    /// The image without lowering the held state, for a reader between steps of the words the typed state does not
    /// hold (pointers, headers, definitions): a held word in it may be older than the held state's ([`Runner::with_held`]
    /// reads those). With the `poison` feature, reading a held word through it while stale panics.
    pub fn unheld_image(&self) -> &Mem {
        &self.mem
    }

    /// The constant blocks the handover captured, none before it.
    pub fn const_blocks(&self) -> Option<&crate::store::const_blocks::ConstBlocks> {
        self.consts.as_deref()
    }

    /// The tyre lab's footprint spans the handover kept ([`Runner::keep_tyre_image`]).
    pub(crate) fn tyre_image_spans(&self) -> Option<&[(u32, Vec<u8>)]> {
        self.tyre_image.as_deref()
    }

    /// The image for a writer between steps (a clone sharing its bytes: writes land in the image). The typed state held
    /// across steps is dropped first: a step after it needs one installed again ([`Runner::set_typed`]).
    pub fn image_mut(&self) -> Mem {
        self.release_held();
        self.mem.clone()
    }

    /// The `CSigCarDamageSpeech` codes emitted since the last call, a bit per code (`1 << code`).
    pub fn take_speech(&self) -> u32 {
        self.captures.take_speech()
    }

    /// The run's memory for an in-process restart: the pages overlay, the allocator heap's bookkeeping (its
    /// bytes live in the pages in an untracked run), and a clone of any held typed state. Restoring writes the pages
    /// back onto themselves and reinstalls the typed state without re-lifting from the image.
    pub fn snapshot(&self) -> RunSnapshot {
        self.image();
        RunSnapshot {
            pages: self.raw.pages().map(|pages| pages.snapshot()),
            heap: self.heap.lock().unwrap_or_else(|p| p.into_inner()).clone(),
            typed: self.held.borrow().clone(),
            app_state: self.app_state.get(),
        }
    }

    /// Writes a [`Runner::snapshot`] back: the pages, the allocator heap's bookkeeping, and any snapshotted typed
    /// state (reinstalled directly without re-lifting).
    pub fn restore(&mut self, snapshot: &RunSnapshot) {
        self.drop_typed();
        if let (Some(pages), Some(snap)) = (self.raw.pages(), snapshot.pages.as_ref()) {
            pages.restore(snap);
        }
        let mut heap = self.heap.lock().unwrap_or_else(|p| p.into_inner());
        let current = heap.pages.clone();
        *heap = snapshot.heap.clone();
        heap.pages = current;
        drop(heap);
        self.app_state.set(snapshot.app_state);
        if let Some(typed) = snapshot.typed.as_ref() {
            self.set_typed(typed.clone());
        }
    }

    /// Runs `CSpringDamper::ResetOutputs` on each strut — the wheel frame finish's damper reset, which the physics
    /// step does not run — and keeps each emitted payload as a typed damper event for the host. Runs directly on the
    /// held struts installed at boot.
    pub fn reset_strut_dampers(&self, struts: [u32; 4]) {
        debug_assert!(self.has_typed(), "reset_strut_dampers requires Typed installed at boot");
        let mut mem = self.lend();
        for strut in struts {
            let payload = crate::spring_damper::car::reset_outputs(&Host::typed(self), &mut mem, strut);
            self.captures.push_damper(strut, payload);
        }
        self.give_back(mem);
        self.held_changed();
    }

    /// The damper-signal payloads emitted since the last call, in emit order: the strut and its payload.
    pub fn take_damper_signals(&self) -> Vec<(u32, crate::spring_damper::DamperSignal)> {
        self.captures.take_damper_signals()
    }

    /// The code of the `CSigOutsideAssistance` emitted since the last call, if any.
    pub fn take_outside_assistance(&self) -> Option<u32> {
        self.captures.take_outside_assistance()
    }

    /// The last `CSigCarStandStill` payload (count, kind) and `CSigCarProblem` kind emitted since the last call.
    pub fn take_hud_signals(&self) -> (Option<[u32; 2]>, Option<u32>) {
        self.captures.take_hud_signals()
    }

    /// The code of the `CSigRetireCar` emitted since the last call, if any.
    pub fn take_retire(&self) -> Option<u32> {
        self.captures.take_retire()
    }

    /// Whether the brake-wall emits since the last call came from inside an emitting wall and from a crossing of one
    /// (the rally school's `Checkpoint` inputs).
    pub fn take_wall_emits(&self) -> (bool, bool) {
        self.captures.take_wall_emits()
    }

    /// Runs the binding at `addr` from the entry registers `regs` (`regs.esp` its return address slot; `regs.stack`
    /// is read from there). A stop panics with [`Stopped`] unless `keep_going`.
    /// Enters the stand-in at `addr` with `regs` (stack words read from `regs.esp + 4`). Stops if `addr` is unbound.
    pub fn enter(&self, addr: u32, mut regs: Regs) -> Return {
        let _ngp = (self.run_depth.load(Ordering::Relaxed) == 0)
            .then(|| crate::ngp::layout::address::Scope::new(self.ngp_base));
        let _exe =
            (self.run_depth.load(Ordering::Relaxed) == 0).then(|| crate::exe_view::Scope::new(self.singletons.get()));
        let _run = RunGuard::new(&self.run_depth);
        self.entered.set(self.entered.get() + 1);
        self.raw.u32s_into(regs.esp + 4, &mut regs.stack);
        self.enter_unbound(addr, regs)
    }

    /// The running frame's address (0: the driver), the caller a stop names.
    fn caller(&self) -> u32 {
        self.frames.borrow().last().map_or(0, |f| f.0)
    }

    /// The registers of a call at `sp` (0: below the running frame) on `ecx`: the other registers are the
    /// caller's entry values.
    #[inline(always)]
    fn call_regs(&self, sp: u32, ecx: u32) -> Regs {
        let outer = self.frames.borrow().last().map(|f| f.1).unwrap_or_default().regs();
        let esp = if sp == 0 { (outer.esp - 0x1000) & !0xf } else { sp };
        Regs { ecx, esp, ..outer }
    }

    /// The host the ports get.
    #[inline(always)]
    fn host(&self) -> &dyn Host {
        self
    }

    /// [`Host::call_at`] through the host, out of line: the call's words written, and its callee entered as [`Runner::enter`] does.
    #[inline(never)]
    fn call_host(&self, sp: u32, addr: u32, ecx: u32, args: &[u32]) -> Called {
        let regs = self.call_regs(sp, ecx);
        let mut mem = self.lend();
        write_call(&mut mem, regs.esp, args);
        self.give_back(mem);
        let r = self.enter(addr, regs);
        Called { eax: r.eax, st0: r.st0.unwrap_or(f64::NAN) }
    }

    /// [`Runner::enter`] of an address: its original's stand-in, or a stop.
    #[inline(never)]
    fn enter_unbound(&self, addr: u32, regs: Regs) -> Return {
        if let Some(exe) = crate::ngp::layout::address::original_for(addr) {
            return self.enter(exe, regs);
        }
        match self.stand_in(addr, &regs) {
            Some(r) => r,
            None => self.stop(Stop::Unbound { addr, caller: self.caller() }),
        }
    }

    /// The memory a step, an emit or a call between steps runs on: the image, and under the `poison` feature the image
    /// with the typed state's words poisoned, so a read or write of a held word anywhere in the run panics.
    pub(super) fn step_mem(&self) -> Mem {
        #[cfg(feature = "poison")]
        if let Some(poisoned) = self.poisoned.borrow().as_ref() {
            return poisoned.clone();
        }
        self.raw.clone()
    }

    /// A clone of `mem`, from the spare ones when one still shares its bytes.
    #[inline(always)]
    fn lend(&self) -> Mem {
        #[cfg(feature = "poison")]
        if let Some(poisoned) = self.poisoned.borrow().as_ref() {
            return poisoned.clone();
        }
        match self.spare.borrow_mut().pop() {
            Some(mem) if mem.shares(&self.raw) => mem,
            _ => self.raw.clone(),
        }
    }

    /// [`Host::with_image`]: `run` on a [`Runner::lend`] of the image, given back after.
    fn on_image(&self, run: &mut dyn FnMut(&mut Mem) -> Option<u32>) -> Option<u32> {
        let mut mem = self.lend();
        let r = run(&mut mem);
        self.give_back(mem);
        r
    }

    /// Keeps a clone of [`Runner::lend`] for the next run (not a poisoned one).
    #[inline(always)]
    fn give_back(&self, mem: Mem) {
        #[cfg(feature = "poison")]
        if self.poisoned.borrow().is_some() {
            return;
        }
        self.spare.borrow_mut().push(mem);
    }

    /// Runs the stand-in at `addr` (see [`stand_in`]), or `None` without one.
    fn stand_in(&self, addr: u32, regs: &Regs) -> Option<Return> {
        let angle = f32::from_bits(regs.stack[0]);
        // The code and the import slot a stand-in is known by do not change while the image runs.
        let known = *self.stand_ins.borrow_mut().entry(addr).or_insert_with(|| stand_in(&self.raw, addr));
        let r = match known? {
            StandIn::Ret(pop) => Return::void(regs.eax, pop),
            StandIn::Sin => Return::float_with_eax(regs.eax, trig::x87_sin(angle), 0),
            StandIn::Cos => Return::float_with_eax(regs.eax, trig::x87_cos(angle), 0),
            StandIn::Counter => self.counter(regs.stack[0]),
            StandIn::Allocate => {
                let ptr = self.heap.lock().unwrap_or_else(|p| p.into_inner()).allocate(regs.stack[0]);
                Return::void(ptr, 0)
            }
            StandIn::Free => {
                self.heap.lock().unwrap_or_else(|p| p.into_inner()).free(regs.stack[0]);
                Return::void(regs.eax, 0)
            }
        };
        Some(r)
    }

    /// `QueryPerformanceCounter(out)`, stdcall: a counter that starts at 2^40 and goes up by
    /// 1000 a call (only the profiler reads it).
    fn counter(&self, out: u32) -> Return {
        let ticks = self.ticks.get() + 1000;
        self.ticks.set(ticks);
        let mut mem = self.raw.clone();
        mem.map(out, &ticks.to_le_bytes());
        Return::void(1, 4)
    }

    /// The runs entered so far.
    pub fn runs(&self) -> u64 {
        self.entered.get()
    }

    /// Addresses of stand-in block bytes read by the pure code before a caller wrote them.
    pub fn allocator_unwritten_reads(&self) -> Vec<u32> {
        self.heap.lock().unwrap_or_else(|p| p.into_inner()).unwritten_reads.iter().copied().collect()
    }

    fn stop(&self, stop: Stop) -> Return {
        let runs = self.runs();
        let mut first_met = self.first_met.borrow_mut();
        let order = first_met.len();
        first_met.entry(stop.clone()).or_insert((order, runs));
        drop(first_met);
        if !self.keep_going {
            std::panic::panic_any(Stopped(stop));
        }
        *self.stops.borrow_mut().entry(stop).or_default() += 1;
        Return::void(0, 0)
    }

    /// The running bindings and stand-ins, outermost first (after a port's panic, where it failed).
    pub fn chain(&self) -> Vec<u32> {
        self.frames.borrow().iter().map(|f| f.0).collect()
    }

    /// [`Runner::chain`] after a stop, its frames cleared: the stop's unwind skipped their pops, and a run after it
    /// (the live drive's restart) would report them again under its own.
    pub fn take_chain(&self) -> Vec<u32> {
        self.frames.take().into_iter().map(|f| f.0).collect()
    }

    /// Runs `f` as the code at `addr` entered with `regs` would: host calls in it are placed below `regs.esp` and
    /// name `addr` as their caller (the driver's own emits).
    #[inline(always)]
    pub fn with_frame<T>(&self, addr: u32, regs: &Regs, f: impl FnOnce() -> T) -> T {
        let _tracked = crate::mem::frame_reads::enter(addr, regs.esp);
        self.frames.borrow_mut().push((addr, Registers::of(regs)));
        let out = f();
        self.frames.borrow_mut().pop();
        out
    }
}

/// `mem` behind `gate`'s checks, with its NGP runtime.
#[cfg(feature = "poison")]
fn gated(gate: &Arc<gate::Gate>, mem: &Mem) -> Mem {
    let mut gated = Mem::with_backend(gate.clone());
    if let Some(runtime) = mem.ngp_runtime().cloned() {
        gated.set_ngp_runtime(runtime);
    }
    gated
}

/// A frame's entry registers but the stack's: what a call from it keeps ([`Host::call_at`]).
#[derive(Clone, Copy, Default)]
struct Registers {
    ecx: u32,
    edx: u32,
    esp: u32,
    eax: u32,
    ebx: u32,
    esi: u32,
    edi: u32,
    ebp: u32,
}

impl Registers {
    fn of(r: &Regs) -> Self {
        let Regs { ecx, edx, esp, eax, ebx, esi, edi, ebp, .. } = *r;
        Registers { ecx, edx, esp, eax, ebx, esi, edi, ebp }
    }

    fn regs(self) -> Regs {
        let Registers { ecx, edx, esp, eax, ebx, esi, edi, ebp } = self;
        Regs { ecx, edx, esp, eax, ebx, esi, edi, ebp, stack: [0; STACK_ARGS] }
    }
}

/// The words a call at `esp` writes before its callee runs: the return address and `args`.
#[inline(always)]
fn write_call(mem: &mut Mem, esp: u32, args: &[u32]) {
    for (k, w) in std::iter::once(CALL_RET).chain(args.iter().copied()).enumerate() {
        mem.set_u32(esp + 4 * k as u32, w);
    }
}

impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Stop::Unbound { addr, caller } => {
                write!(f, "unbound {addr:#x} (called from {caller:#x})")
            }
            Stop::Declined { addr, caller, why } => {
                write!(f, "{addr:#x} declined (called from {caller:#x}): {why}")
            }
        }
    }
}

/// [`Runner`] as its bindings' host: a call runs as a plain call when it can ([`Runner::call_plain`]), and a skipped call
/// writes nothing.
impl Host for Runner {
    fn entered(&self) -> u64 {
        self.entered.get()
    }

    fn event(&self, event: crate::step::events::Event) {
        use crate::step::events::Event;
        match event {
            Event::BrakeWall { crossed } => self.captures.push_brake_wall(crossed),
            Event::Damping(payload) => {
                if self.keep_tyre_particles {
                    self.captures.push_damping(payload);
                }
            }
            Event::TyreParticles(payload) => {
                if self.keep_tyre_particles {
                    self.captures.push_tyre_particles(payload);
                }
            }
            Event::Retire { code } => self.captures.push_retire(code),
            Event::OutsideAssistance { code } => self.captures.push_outside_assistance(code),
            Event::StandStill { count, kind } => self.captures.push_stand_still(count, kind),
            Event::CarProblem { kind } => self.captures.push_car_problem(kind),
            Event::CarDamage(payload) => {
                if self.keep_tyre_particles {
                    self.captures.push_car_damage(payload);
                }
            }
            Event::EngineFire => self.captures.push_engine_fire(self.keep_tyre_particles),
            Event::Speech { code } => self.captures.push_speech(code),
            Event::Damper { strut, signal } => self.captures.push_damper(strut, signal),
        }
    }

    fn models(&self) -> Option<&crate::step::models::Models> {
        Some(&self.models)
    }

    fn time_keeper(&self) -> Ref<'_, crate::step::timekeeper::layout::TimeKeeperOwn> {
        Ref::filter_map(self.typed(), |t| t.time_keeper.as_ref()).expect("a run on a car holds its time keeper")
    }

    fn typed(&self) -> Ref<'_, Typed> {
        Ref::map(self.held.borrow(), |held| held.as_ref().expect("Typed is installed at boot (Runner::set_typed)"))
    }

    fn boot_typed_mut(&self) -> std::cell::RefMut<'_, Typed> {
        std::cell::RefMut::map(self.held.borrow_mut(), |held| held.as_mut().expect("the boot holds its typed state"))
    }

    fn ran_direct(&self) {
        self.entered.set(self.entered.get() + 1);
    }

    fn steer_torque(&self, read: &dyn Fn() -> crate::wheel::layout::SteerTorque) {
        if self.keep_steer_torques {
            self.steer_torques.borrow_mut().push(read());
        }
    }

    fn tyre_stepped(&self, scratch: u32, dt: f32) {
        if self.keep_tyre_particles {
            self.captures.push_tyre_term(scratch, tyre_term(self, &self.raw, scratch, dt));
        }
    }

    fn query_counter(&self, out: u32) -> u32 {
        self.ran_direct();
        self.counter(out).eax
    }

    fn alloc(&self, size: u32) -> u32 {
        self.ran_direct();
        self.heap.lock().unwrap_or_else(|p| p.into_inner()).allocate(size)
    }

    fn free(&self, block: u32) {
        self.ran_direct();
        self.heap.lock().unwrap_or_else(|p| p.into_inner()).free(block);
    }

    fn call_at(&self, sp: u32, addr: u32, ecx: u32, args: &[u32]) -> Called {
        assert!(args.len() <= STACK_ARGS, "host call {addr:#x}: too many arguments");
        self.call_host(sp, addr, ecx, args)
    }

    fn with_image(&self, run: &mut dyn FnMut(&mut Mem) -> Option<u32>) -> Option<u32> {
        self.on_image(run)
    }

    fn call_esp(&self, sp: u32) -> u32 {
        self.call_regs(sp, 0).esp
    }
}

#[cfg(test)]
mod tests;
