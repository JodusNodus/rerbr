//! The game's physics step on `rbr-physics` ports: the original's functions as bindings by address, run by the pure
//! host ([`runner`]) on the memory image and the typed state it holds. A binding gets the call's registers and stack
//! words, runs the port, makes the original callees its port leaves to its caller through the [`Host`], and says
//! what the original's `ret` leaves: eax, the x87 result and the bytes it pops.

mod call_memo;
pub mod car_body;
pub mod collision;
pub mod engine_driveline;
pub mod entities;
pub mod events;
pub mod game_log;
pub mod models;
pub mod ngp;
pub mod ntweak;
pub mod physics_core;
mod probe_cache;
pub mod read;
pub mod rigid_body;
pub mod runner;
pub mod spring_damper;
mod stage;
pub mod timekeeper;
pub mod tyre;
pub mod vcu;
pub mod wheel;

use rbr_physics::mem::Mem;

/// The registers and the stack arguments at a function's entry (the words after the return address).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Regs {
    pub ecx: u32,
    pub edx: u32,
    /// The return address's slot. The stack below it is free: the original's frame was there, and a binding
    /// may put what the original passes by address there (`engine_driveline`'s gear-change payload).
    pub esp: u32,
    /// The entry values of the other registers (a binding that does not read them ignores them).
    pub eax: u32,
    pub ebx: u32,
    pub esi: u32,
    pub edi: u32,
    pub ebp: u32,
    pub stack: [u32; STACK_ARGS],
}

/// Stack words passed to a binding. The most an original takes is 17 (`CScratch::ComputeOutputs`).
pub const STACK_ARGS: usize = 20;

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

    pub fn float(st0: f64, pop: u32) -> Self {
        Return { eax: 0, st0: Some(st0), pop }
    }

    /// A float-returning function that also leaves `eax` (the residue of an argument or `this`, as in the methods of
    /// `E38Vec` that return `this`).
    pub fn float_with_eax(eax: u32, st0: f64, pop: u32) -> Self {
        Return { eax, st0: Some(st0), pop }
    }
}

/// Why a binding did not run: the runner stops ([`runner::Stop`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decline {
    /// No binding at this address.
    NotBound,
    /// The inputs take a path the port does not cover (or the binding doesn't map yet).
    Unsupported(&'static str),
}

/// What an original function returned: eax and the x87 top of stack (meaningful only for a float function).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Called {
    pub eax: u32,
    pub st0: f64,
}

/// The bindings' host, the runner ([`runner::Runner`]): runs the function at an address (a binding, or a stand-in for
/// an original with none; thiscall with `ecx`, or stdcall/cdecl with `ecx` ignored) on the stack arguments `args`, and
/// returns what it left. The tests' hosts implement `call_at` alone and log the calls.
pub trait Host {
    /// `call` with the callee's entry stack pointer `sp` (its return address slot). `sp == 0` leaves the placement to
    /// the host, which runs the callee below the binding's frame.
    fn call_at(&self, sp: u32, addr: u32, ecx: u32, args: &[u32]) -> Called;
    fn call(&self, addr: u32, ecx: u32, args: &[u32]) -> Called {
        self.call_at(0, addr, ecx, args)
    }
    /// The bindings and stand-ins entered so far: a caller that skips a call knows nothing ran in between while the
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
    fn steer_torque(&self, _read: &dyn Fn() -> rbr_physics::wheel::layout::SteerTorque) {}
    /// `QueryPerformanceCounter(out)` without its call: the host's count into `out` and the eax.
    fn query_counter(&self, _out: u32) -> u32 {
        unimplemented!("a test host counts nothing")
    }
    /// [`Host::call_at`] of a callee whose binding reads its stack words only from `args` (none through `esp`), and
    /// whose caller reads none of the call's words after it: on the runner the call runs as a plain call, without
    /// its words on the stack, when `args` are the words the callee pops.
    fn call_direct(&self, sp: u32, addr: u32, ecx: u32, args: &[u32]) -> Called {
        self.call_at(sp, addr, ecx, args)
    }
    /// [`Host::call_at`] of the binding at `addr` run in place: entered as the call enters it, in a frame of its own
    /// (the calls it leaves the placement of land as through the host) with `args` as its stack words, but none of the
    /// call's words written, counted as a run ([`Host::ran_direct`]). For a caller on held state that reads none of the
    /// call's words after it. `None` (nothing ran) for an address with no binding and for a watched emit, where the
    /// caller calls.
    fn call_in_place(&self, _sp: u32, _addr: u32, _ecx: u32, _args: &[u32]) -> Option<Called> {
        None
    }
    /// The esp a call at `sp` enters its callee at (0: the host places it).
    fn call_esp(&self, sp: u32) -> u32 {
        sp
    }
    /// `run` on the image the bindings run on (as [`Host::call_in_place`] lends it), its result, for a caller on held
    /// state that runs a callee's port itself with values.
    fn with_image(&self, _run: &mut dyn FnMut(&mut Mem) -> Option<u32>) -> Option<u32> {
        unimplemented!("a test host has no image")
    }
    /// A physics signal as a typed event, instead of a call by address: the runner stores it for the host to take
    /// after the step. The default drops it.
    fn event(&self, _event: events::Event) {}
    /// The experimental physics models (ours) the run steps (`None`: NGP's, as with no model set).
    fn models(&self) -> Option<&models::Models> {
        None
    }
    /// The typed storage the bindings run on: the car's, its solids', the physics core's, the stage's and the
    /// definitions' (the runner lifts it on demand, [`runner::Runner::construct`]).
    fn typed(&self) -> std::cell::Ref<'_, rbr_physics::store::typed::Typed> {
        unimplemented!("a test host holds no typed state")
    }
}

/// The value the game gives a stack word the original reads without anything having written it in the step (residue,
/// notes/physics.md "Stack residue is behaviour"): 0, which as a float lane is 0.0, so lanewise arithmetic on it makes
/// no NaN, infinity or denormal.
pub(crate) const RESIDUE: u32 = 0;

/// [`RESIDUE`] stored in the `words` words from `at`, the words of a payload or block the original never writes and a
/// listener may read.
pub(crate) fn fill_residue(mem: &mut Mem, at: u32, words: u32) {
    for k in 0..words {
        mem.set_u32(at + 4 * k, RESIDUE);
    }
}

/// A binding's code called directly in place of the host call `host.call_at(sp, ..)`: counted as a run
/// ([`Host::ran_direct`]) and the call's words (the return address and `args`) written at the callee's entry esp as the
/// host writes them ("Stack residue is behaviour"). Returns that esp.
pub(crate) fn enter(host: &dyn Host, mem: &mut Mem, sp: u32, args: &[u32]) -> u32 {
    let esp = host.call_esp(sp);
    mem.set_u32(esp, runner::CALL_RET);
    for (at, &word) in (esp + 4..).step_by(4).zip(args) {
        mem.set_u32(at, word);
    }
    host.ran_direct();
    esp
}

/// [`enter`] without the call's words: for a leaf, or a caller that reads none of them after it.
pub(crate) fn enter_leaf(host: &dyn Host, sp: u32) -> u32 {
    host.ran_direct();
    host.call_esp(sp)
}

/// A trivial callee's result, for a caller that then makes no call: `this` from the slot-12 identity getter
/// (`E43PairWalk::MFc00`, 0x519c00, `mov eax, ecx; ret`), the old frame `this + 0x1c` from the slot-13 getter
/// (`E43PairWalk::MFc10`, 0x519c10), 0 from the empty hook (`NTweak::CBase::Unk44`, 0x52f480, `ret`) and the `ret n`
/// stand-ins ([`runner::is_ret`]), whose eax no caller reads. The words the call would write are left as they are: no
/// later reader reads them (residue audit, notes/physics.md "Store seam"). `None` for another callee, which the caller
/// calls.
pub(crate) fn trivial(host: &dyn Host, target: u32, this: u32) -> Option<u32> {
    let eax = match target {
        entities::NODE_OF => this,
        entities::OLD_FRAME_OF => rbr_physics::entities::layout::old_frame_of(this),
        ntweak::CBASE_UNK44 => 0,
        _ if runner::is_ret(target) => 0,
        _ => return None,
    };
    host.ran_direct();
    Some(eax)
}

/// `host.call_at(sp, target, this, args)`'s eax, or [`trivial`]'s without the call.
pub(crate) fn call_or_trivial(host: &dyn Host, sp: u32, target: u32, this: u32, args: &[u32]) -> u32 {
    trivial(host, target, this).unwrap_or_else(|| host.call_at(sp, target, this, args).eax)
}

/// The frame base of a binding's original after `push ebp; mov ebp, esp; and esp, -16`, from its entry `esp` (the
/// return address's slot); the original's locals and its callees' pushes are at fixed offsets below it.
pub(crate) fn aligned_frame(esp: u32) -> u32 {
    esp.wrapping_sub(4) & !0xf
}

/// A binding's view of the game: its memory and the original callees.
pub struct Ctx<'a> {
    pub mem: Mem,
    pub host: &'a dyn Host,
}

impl Ctx<'_> {
    /// An original float accessor (`fld` and `ret`), rounded to f32 as the callers store it.
    pub fn get_f32(&self, addr: u32, this: u32) -> f32 {
        self.host.call(addr, this, &[]).st0 as f32
    }
}

pub type BindingFn = fn(&mut Ctx, &Regs) -> Result<Return, Decline>;

/// An original function and the binding that runs its port.
pub struct Binding {
    pub addr: u32,
    pub name: &'static str,
    pub subsystem: &'static str,
    pub run: BindingFn,
}

/// One binding entry. The subsystem strings are what the runner matches on (`IN_PLACE`), so they stay
/// exactly as they are.
pub const fn bind(subsystem: &'static str, addr: u32, name: &'static str, run: BindingFn) -> Binding {
    Binding { addr, name, subsystem, run }
}

/// Every bound function.
pub fn bindings() -> impl Iterator<Item = &'static Binding> {
    vcu::BINDINGS
        .iter()
        .chain(&car_body::BINDINGS)
        .chain(&collision::BINDINGS)
        .chain(&engine_driveline::BINDINGS)
        .chain(&wheel::BINDINGS)
        .chain(&rigid_body::BINDINGS)
        .chain(&entities::BINDINGS)
        .chain(&ntweak::BINDINGS)
        .chain(&physics_core::BINDINGS)
        .chain(&ngp::BINDINGS)
        .chain(&game_log::BINDINGS)
}

/// The binding of the original function at `addr`.
pub fn binding(addr: u32) -> Option<&'static Binding> {
    binding_slot(addr).map(|slot| bound()[slot])
}

/// The bindings by address, the first of each address kept (as `bindings().find` finds it).
pub fn bound() -> &'static [&'static Binding] {
    static BY_ADDR: std::sync::OnceLock<Vec<&'static Binding>> = std::sync::OnceLock::new();
    BY_ADDR.get_or_init(|| {
        let mut all: Vec<&'static Binding> = bindings().collect();
        all.sort_by_key(|b| b.addr);
        all.dedup_by_key(|b| b.addr);
        all
    })
}

/// The index in [`bound`] of the binding at `addr`, searched in a table of the addresses alone (one cache line holds
/// 16 of them; [`bound`]'s entries point elsewhere).
pub fn binding_slot(addr: u32) -> Option<usize> {
    static ADDRS: std::sync::OnceLock<Vec<u32>> = std::sync::OnceLock::new();
    ADDRS.get_or_init(|| bound().iter().map(|b| b.addr).collect()).binary_search(&addr).ok()
}

/// Runs the binding of the original function at `addr`.
pub fn run(addr: u32, ctx: &mut Ctx, regs: &Regs) -> Result<Return, Decline> {
    match binding(addr) {
        Some(b) => (b.run)(ctx, regs),
        None => Err(Decline::NotBound),
    }
}

/// An f64 as the x87 holds it: the 64-bit significand with its explicit integer bit, and sign plus 15-bit exponent.
pub fn extended(x: f64) -> (u64, u16) {
    let bits = x.to_bits();
    let sign = ((bits >> 63) as u16) << 15;
    let exp = ((bits >> 52) & 0x7ff) as u16;
    let frac = bits & ((1 << 52) - 1);
    match exp {
        0 if frac == 0 => (0, sign),
        0 => {
            // Subnormal: frac * 2^-1074, normalised so the top bit is the integer bit.
            let shift = frac.leading_zeros();
            (frac << shift, sign | (15372 - shift) as u16)
        }
        0x7ff if frac == 0 => (1 << 63, sign | 0x7fff),
        // NaN keeps its payload and is quiet, as `fld` of a double gives.
        0x7ff => (1 << 63 | 1 << 62 | frac << 11, sign | 0x7fff),
        _ => (1 << 63 | frac << 11, sign | (exp + 16383 - 1023)),
    }
}

/// An x87 register's value as the nearest f64 (exact for every value an f32 or f64 load gives).
pub fn from_extended(significand: u64, exponent: u16) -> f64 {
    let sign = if exponent & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = (exponent & 0x7fff) as i32;
    if e == 0x7fff {
        return if significand << 1 == 0 { sign * f64::INFINITY } else { f64::NAN };
    }
    // Two exact scalings keep the exponent of each factor in range.
    let scale = e - 16383 - 63;
    sign * significand as f64 * 2f64.powi(scale / 2) * 2f64.powi(scale - scale / 2)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn extended_of_normals_zeros_and_specials() {
        assert_eq!(extended(1.0), (1 << 63, 0x3fff));
        assert_eq!(extended(-2.5), (0xa000_0000_0000_0000, 0xc000));
        assert_eq!(extended(0.0), (0, 0));
        assert_eq!(extended(-0.0), (0, 0x8000));
        assert_eq!(extended(f64::INFINITY), (1 << 63, 0x7fff));
        assert_eq!(extended(f64::NEG_INFINITY), (1 << 63, 0xffff));
        assert_eq!(extended(f64::NAN).1 & 0x7fff, 0x7fff);
        assert_eq!(extended(f64::NAN).0 >> 62, 0b11);
    }

    #[test]
    fn extended_of_subnormals_is_exact() {
        // 2^-1074: integer bit only, exponent -1074 + 16383.
        assert_eq!(extended(f64::from_bits(1)), (1 << 63, 16383 - 1074));
        // 3 * 2^-1060.
        let x = 3.0 * 2f64.powi(-1060);
        assert_eq!(extended(x), (0xc000_0000_0000_0000, 16383 - 1059));
    }

    #[test]
    fn from_extended_inverts_extended() {
        for x in [1.0, -2.5, 0.0, 1e-300, 3.0 * 2f64.powi(-1060), 0.1f32 as f64, -1e30, f64::INFINITY] {
            let (s, e) = extended(x);
            assert_eq!(from_extended(s, e).to_bits(), x.to_bits(), "{x}");
        }
        assert!(from_extended(1 << 63 | 1 << 62, 0x7fff).is_nan());
    }

    /// A host that answers float accessors from a table and logs every call.
    #[derive(Default)]
    pub struct Script {
        pub floats: Vec<(u32, u32, f32)>,
        pub log: RefCell<Vec<(u32, u32, Vec<u32>)>>,
    }

    impl Host for Script {
        fn call_at(&self, _sp: u32, addr: u32, ecx: u32, args: &[u32]) -> Called {
            self.log.borrow_mut().push((addr, ecx, args.to_vec()));
            let st0 = self.floats.iter().find(|f| f.0 == addr && f.1 == ecx).map_or(0.0, |f| f.2 as f64);
            Called { eax: 0, st0 }
        }
    }

    /// The bindings per subsystem: the step's in-place dispatch (`runner::IN_PLACE`) picks them by these names.
    #[test]
    fn bindings_per_subsystem() {
        let mut counts = std::collections::BTreeMap::new();
        for binding in bindings() {
            *counts.entry(binding.subsystem).or_insert(0) += 1;
        }
        let expected = [
            ("car_body", 37),
            ("collision", 33),
            ("engine_driveline", 10),
            ("entities", 63),
            ("game_log", 1),
            ("ngp", 21),
            ("ntweak", 4),
            ("physics_core", 18),
            ("rigid-body", 37),
            ("vcu", 1),
            ("wheel", 12),
        ];
        assert_eq!(counts.into_iter().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn unbound_addresses_decline() {
        let host = Script::default();
        let mut ctx = Ctx { mem: Mem::new(), host: &host };
        assert_eq!(run(0x401000, &mut ctx, &Regs::default()), Err(Decline::NotBound));
    }
}
