//! Spring-damper game-memory boundary. This file alone knows object offsets.

use super::store::DamperBlocks;
use super::strut::{Strut, StrutId, Struts};
use super::suspension::{Damping, Diagnostics};
use super::{
    BlendTerms, ClampParameters, Controller, DamperSignal, Definition, FadeState, ForceTerms, HeatAccumulator,
    HeatCapacity, RealValue, Relaxation, SetupValues, UpdateTerms, WeightedValue,
};
use crate::mem::{Block, Mem};
use crate::ntweak::layout::{REAL_NAME, REAL_VTABLE, UNSIGNED_NAME, UNSIGNED_VTABLE};
use crate::store::defs::{self, Defs};
use crate::store::typed::Typed;
use crate::store::{Raw, Real};

const DEFINITION_VTABLE: u32 = 0x0074_0124; // 0x52d750
const STATE_VTABLE: u32 = 0x0074_018c; // 0x52da50
const CONTROLLER_VTABLE: u32 = 0x0074_01e8; // 0x52df20
const SCRATCH_VTABLE: u32 = 0x0074_01dc; // 0x52df20
const BASE_SECOND_VTABLE: u32 = 0x0074_0174;

crate::object! {
    /// `CSpringDamper` (the controller; the wheel's strut at `wheel+0xec4`). The size is the end of the last known
    /// field: the scratch words at +0x30 are NGP's step diagnostics, held in the typed strut.
    pub struct ControllerObj, size 0x3c {
        vtable @ 0x00: u32,
        definition @ 0x04: u32,
        state @ 0x08: u32,
        scratch_vtable @ 0x0c: u32,
        fade @ 0x10: u32,
        mode @ 0x14: i32,
        high_speed_hold @ 0x18: i32,
        signal_id @ 0x1c: u32,
        signal_peak @ 0x20: f32,
        signal_bump @ 0x24: f32,
        signal_droop @ 0x28: f32,
        signal_valid @ 0x2c: i32,
        bump_ratio @ 0x30: f32,
        bump_stiffness @ 0x34: f32,
        bump_damping @ 0x38: f32,
    }
}

/// The owner wheel's copies of the latched effective damping and break speeds (`wheel+0xe80..0xe90`), the other
/// half of NGP's strut diagnostics.
const WHEEL_DIAGNOSTICS: u32 = 0xe80;

crate::object! {
    /// `CSpringDamper::CState` (rbr-recomp `notes/physics/renames/spring-damper.csv`; the strut's at `wheel+0x670`).
    pub struct StateObj, size 0x3c {
        vtable @ 0x00: u32,
        second_vtable @ 0x04: u32,
        dirty @ 0x08: u32,
        damp_bump_eff @ 0x0c: f32,
        damp_rebound_eff @ 0x10: f32,
        hs_damp_bump_eff @ 0x14: f32,
        owner @ 0x18: u32,
        last_deflection @ 0x1c: Real,
        unsigned_header @ 0x2c: [u32; 3],
        unsigned_tweak @ 0x38: u32,
    }
}

crate::object! {
    /// The strut's fade pair (the controller's `+0x10` points at it): the damage handler's damper pair of the wheel
    /// (`+0x3ce4 + 8k`), which `ResetDamage` clears the amount of (`ntweak::layout::clear_unsigned_value`).
    pub struct FadeObj, size 0x08 {
        test_multiplier @ 0x00: f32,
        amount @ 0x04: f32,
    }
}

const DEFINITION_POINTER: u32 = ControllerObj::definition.at;
const STATE_POINTER: u32 = ControllerObj::state.at;
const SCRATCH_VTABLE_WORD: u32 = ControllerObj::scratch_vtable.at;
const FADE_POINTER: u32 = ControllerObj::fade.at;
const MODE: u32 = ControllerObj::mode.at;
const HIGH_SPEED_HOLD: u32 = ControllerObj::high_speed_hold.at;

/// `CSpringDamper::CDef` members (rbr-recomp `notes/physics/renames/spring-damper.csv`). The reals are CReal headers;
/// each value is at +0xc.
const DEFINITION_DEBUG_ID: u32 = 0x18;
const DEFINITION_BUMP_STOP_POS: u32 = 0x1c;
const DEFINITION_DROOP_STOP_POS: u32 = 0x2c;
const DEFINITION_SPRING_FREE_LENGTH: u32 = 0x3c;
const DEFINITION_SPRING_RATE: u32 = 0x4c;
const DEFINITION_HELPER_MIN_LENGTH: u32 = 0x5c;
const DEFINITION_HELPER_LENGTH: u32 = 0x6c;
const DEFINITION_HELPER_RATE: u32 = 0x7c;
const DEFINITION_BUMP_STOP_RATE: u32 = 0x8c;
const DEFINITION_DROOP_STOP_RATE: u32 = 0x9c;
const DEFINITION_DAMP_BUMP: u32 = 0xac;
const DEFINITION_DAMP_REBOUND: u32 = 0xbc;
const DEFINITION_STOP_DAMP: u32 = 0xcc;
const DEFINITION_HS_BREAK_BUMP: u32 = 0xdc;
const DEFINITION_HS_BREAK_REBOUND: u32 = 0xec;
const DEFINITION_HS_DAMP_BUMP: u32 = 0xfc;
const DEFINITION_HS_DAMP_REBOUND: u32 = 0x10c;

/// `CSpringDamper::CSetup` members (rbr-recomp `notes/physics/renames/spring-damper.csv`), CReal headers as in the
/// definition.
const SETUP_SPRING_FREE_LENGTH: u32 = 0x0c;
const SETUP_SPRING_RATE: u32 = 0x1c;
const SETUP_HELPER_MIN_LENGTH: u32 = 0x2c;
const SETUP_HELPER_LENGTH: u32 = 0x3c;
const SETUP_HELPER_RATE: u32 = 0x4c;
const SETUP_DAMP_BUMP: u32 = 0x5c;
const SETUP_DAMP_REBOUND: u32 = 0x6c;
const SETUP_HS_BREAK_BUMP: u32 = 0x7c;
const SETUP_HS_DAMP_BUMP: u32 = 0x8c;

/// `CSpringDamper::CState` members.
const STATE_DAMP_BUMP_EFF: u32 = StateObj::damp_bump_eff.at;
const STATE_DAMP_REBOUND_EFF: u32 = StateObj::damp_rebound_eff.at;
const STATE_HS_DAMP_BUMP_EFF: u32 = StateObj::hs_damp_bump_eff.at;
const STATE_OWNER: u32 = StateObj::owner.at;
const STATE_LAST_DEFLECTION: u32 = StateObj::last_deflection.at;
const STATE_UNSIGNED_HEADER: u32 = StateObj::unsigned_header.at;
/// The state's unsigned tweak value (`CState`'s CUnsigned at +0x2c, its value at +0xc; key not found).
const STATE_UNSIGNED_TWEAK: u32 = StateObj::unsigned_tweak.at;

/// The owner wheel's index (`wheel+0xeb4`, `wheel::layout::WHEEL_INDEX`), the damper signal's owner id.
const OWNER_WHEEL_INDEX: u32 = 0xeb4;

/// Reads a CReal body: its vtable (+0), dirty (+8) and value (+0xc) words. The name word (+4) is left to the
/// constructor and is not copied by setup apply.
fn real_value(mem: &Mem, at: u32) -> RealValue {
    RealValue { label: mem.u32(at), dirty: mem.u32(at + 8), value: mem.f32(at + 12) }
}

/// Initializes the complete CDef object, including NTweak headers. 0x52d750.
pub fn construct_definition(mem: &mut Mem, at: u32) -> u32 {
    let value = Definition::new();
    mem.set_u32(at, DEFINITION_VTABLE);
    mem.set_u32(at + 4, BASE_SECOND_VTABLE);
    mem.set_u32(at + 8, 0);
    mem.set_u32(at + 0x0c, UNSIGNED_VTABLE);
    mem.set_u32(at + 0x10, UNSIGNED_NAME);
    mem.set_u32(at + 0x14, 0);
    mem.set_u32(at + DEFINITION_DEBUG_ID, value.debug_id);
    write_real(mem, at + DEFINITION_BUMP_STOP_POS, value.bump_stop_pos, 0);
    write_real(mem, at + DEFINITION_DROOP_STOP_POS, value.droop_stop_pos, 0);
    write_real(mem, at + DEFINITION_SPRING_FREE_LENGTH, value.spring_free_length, 0);
    write_real(mem, at + DEFINITION_SPRING_RATE, value.spring_rate, 0);
    write_real(mem, at + DEFINITION_HELPER_MIN_LENGTH, value.helper_min_length, 0);
    write_real(mem, at + DEFINITION_HELPER_LENGTH, value.helper_length, 0);
    write_real(mem, at + DEFINITION_HELPER_RATE, value.helper_rate, 0);
    write_real(mem, at + DEFINITION_BUMP_STOP_RATE, value.bump_stop_rate, 0);
    write_real(mem, at + DEFINITION_DROOP_STOP_RATE, value.droop_stop_rate, 1);
    write_real(mem, at + DEFINITION_DAMP_BUMP, value.damp_bump, 0);
    write_real(mem, at + DEFINITION_DAMP_REBOUND, value.damp_rebound, 0);
    write_real(mem, at + DEFINITION_STOP_DAMP, value.stop_damp, 0);
    write_real(mem, at + DEFINITION_HS_BREAK_BUMP, value.hs_break_bump, 0);
    write_real(mem, at + DEFINITION_HS_BREAK_REBOUND, value.hs_break_rebound, 0);
    write_real(mem, at + DEFINITION_HS_DAMP_BUMP, value.hs_damp_bump, 0);
    write_real(mem, at + DEFINITION_HS_DAMP_REBOUND, value.hs_damp_rebound, 0);
    at
}

fn write_real(mem: &mut Mem, at: u32, value: RealValue, dirty: u32) {
    mem.set_u32(at, REAL_VTABLE);
    mem.set_u32(at + 4, REAL_NAME);
    mem.set_u32(at + 8, dirty);
    mem.set_f32(at + 12, value.value);
}

/// `CSpringDamper::CSetup`'s vtable (0x72e5d4).
const SETUP_VTABLE: u32 = 0x0072_e5d4;

/// `CSpringDamper::CSetup::CSetup` (0x47bc50) on the setup at `at`: an unnamed tweak, its vtable, and the nine reals
/// `CopyStateToDef` (0x52dbd0) copies, from +0x0c, 0x10 apart.
pub fn construct_setup(mem: &mut Mem, at: u32) -> u32 {
    crate::ntweak::construct_base(mem, at, 0);
    mem.set_u32(at, SETUP_VTABLE);
    for real in (0x0c..=0x8c).step_by(0x10) {
        crate::ntweak::construct_real(mem, at + real);
    }
    at
}

/// `CSpringDamper::CSetupOptions`'s vtable (0x72e864).
const OPTIONS_VTABLE: u32 = 0x0072_e864;

/// `CSpringDamper::CSetupOptions::CSetupOptions` (0x47d870) on the options at `at`: an unnamed tweak, its vtable, and
/// eight ranges (`E13RealTriple`s: `Min`, `Max`, `Step`) from +0xc, every real 0x10 apart.
pub fn construct_options(mem: &mut Mem, at: u32) {
    crate::ntweak::construct_base(mem, at, 0);
    mem.set_u32(at, OPTIONS_VTABLE);
    for real in (0x0c..0x18c).step_by(0x10) {
        crate::ntweak::construct_real(mem, at + real);
    }
}

/// Initializes the CState base and its tweak subobjects. 0x52da50.
pub fn construct_state(mem: &mut Mem, at: u32, owner: u32) -> u32 {
    mem.set_u32(at, STATE_VTABLE);
    mem.set_u32(at + 4, BASE_SECOND_VTABLE);
    mem.set_u32(at + 8, 0);
    mem.set_f32(at + STATE_DAMP_BUMP_EFF, 0.0);
    mem.set_f32(at + STATE_DAMP_REBOUND_EFF, 0.0);
    mem.set_f32(at + STATE_HS_DAMP_BUMP_EFF, 0.0);
    mem.set_u32(at + STATE_OWNER, owner);
    write_real(mem, at + STATE_LAST_DEFLECTION, RealValue::default(), 0);
    mem.set_u32(at + STATE_UNSIGNED_HEADER, UNSIGNED_VTABLE);
    mem.set_u32(at + STATE_UNSIGNED_HEADER + 4, UNSIGNED_NAME);
    mem.set_u32(at + STATE_UNSIGNED_HEADER + 8, 0);
    mem.set_u32(at + STATE_UNSIGNED_TWEAK, 0);
    at
}

/// `CState::SetUnk10` (0x52da40) writes its argument at `this+0x10`. Its one caller (`E51Wheel::UnkA860`) calls it on
/// the strut, whose `+0x10` is the fade pointer: this is the fade pointer's writer, the damage handler's damper pair of
/// the wheel (the wheel's `+0x3ce4 + 8k`).
pub fn set_fade_pointer(mem: &mut Mem, controller_at: u32, fade_at: u32) {
    ControllerObj::fade.store(mem, controller_at, fade_at);
}

/// Copies a CSetup's nine CReal bodies into the matching CDef fields. 0x52dbd0.
/// A setup copy on the image: the definition stays there; the owned adoption runs on `Suspension`.
pub fn apply_setup(mem: &mut Mem, controller_at: u32, setup_at: u32) {
    let definition_at = definition_at(mem, controller_at);
    let mut suspension =
        super::suspension::Suspension { definition: definition(mem, definition_at), ..Default::default() };
    suspension.adopt_setup(setup_values(mem, setup_at));
    store_setup_values(mem, definition_at, &suspension.definition);
}

fn write_real_body(mem: &mut Mem, at: u32, value: RealValue) {
    mem.set_u32(at, value.label);
    mem.set_u32(at + 8, value.dirty);
    mem.set_f32(at + 12, value.value);
}

/// CSpringDamper::CSpringDamper initializes its pointers, scratch header, and counters. 0x52df20.
pub fn construct_controller(mem: &mut Mem, at: u32, definition: u32, state: u32) -> u32 {
    mem.set_u32(at, CONTROLLER_VTABLE);
    mem.set_u32(at + DEFINITION_POINTER, definition);
    mem.set_u32(at + STATE_POINTER, state);
    mem.set_u32(at + SCRATCH_VTABLE_WORD, SCRATCH_VTABLE);
    mem.set_u32(at + FADE_POINTER, 0);
    mem.set_u32(at + MODE, 0);
    mem.set_u32(at + HIGH_SPEED_HOLD, 0);
    at
}

/// The bump stop's settings for the strut whose controller is at `controller`: NGP's `progressive` flag and the wheel
/// definition's gap (`+0x41c`) and rebound ratio (`+0x1fc`).
pub fn ngp_environment(typed: &Typed, controller: u32, progressive: bool) -> super::suspension::Environment {
    let owner = typed.car.struts.borrow().image_at(controller).expect("a strut of the car").owner;
    let car_def = typed.car.wheels.pointers_of(owner).expect("a wheel of the car").def;
    super::suspension::Environment {
        progressive,
        gap_offset: typed.defs.blocks.float(car_def + 0x41c),
        rebound_ratio: typed.defs.blocks.float(car_def + 0x1fc),
    }
}

/// Runs DamperAccumA (heat accumulation) on its capacity pair and running temperature. 0x52e3a0.
pub fn accumulate_heat<S: DamperBlocks>(mem: &mut S, capacity_at: u32, heat: f32, temperature_at: u32) {
    let capacity = mem.load_heat_capacity(capacity_at);
    let mut temperature = mem.f32(temperature_at);
    super::accumulate_heat(capacity, heat, &mut temperature);
    mem.set_f32(temperature_at, temperature);
}

/// Runs DamperAccumB (heat accumulation through the shared scale word) on its scale word
/// and per-block accumulator. 0x52e3d0.
pub fn accumulate_heat_scaled<S: DamperBlocks>(mem: &mut S, scale_at: u32, heat: f32, cell_at: u32) {
    let mut cell = mem.load_heat_accumulator(cell_at);
    super::accumulate_heat_scaled(mem.f32(scale_at), heat, &mut cell);
    mem.store_heat_accumulator(cell_at, cell);
}

/// Runs DamperClamp on typed transfer values. 0x52e400.
pub fn clamp_value<S: DamperBlocks>(mem: &mut S, parameters_at: u32, target_at: u32) -> f32 {
    let parameters = mem.load_clamp_parameters(parameters_at);
    let mut target = mem.load_weighted(target_at);
    let result = super::clamp_value(parameters, &mut target);
    mem.store_weighted(target_at, target);
    result
}

/// Runs DamperMerge on typed weighted values. 0x52e460.
pub fn merge_value<S: DamperBlocks>(mem: &mut S, source_at: u32, target_at: u32) {
    let source = mem.load_weighted(source_at);
    let mut target = mem.load_weighted(target_at);
    super::merge_value(source, &mut target);
    mem.store_weighted(target_at, target);
}

/// Runs DamperUpdateA (solves the response term) on its four-value terms. 0x52e4c0.
pub fn solve_response<S: DamperBlocks>(mem: &mut S, terms_at: u32, gas_constant: f32) {
    let mut terms = mem.load_update_terms(terms_at);
    super::solve_response(&mut terms, gas_constant);
    mem.store_update_terms(terms_at, terms);
}

/// Runs DamperUpdateB (solves the scale term) on its four-value terms. 0x52e4f0.
pub fn solve_scale<S: DamperBlocks>(mem: &mut S, terms_at: u32, gas_constant: f32) {
    let mut terms = mem.load_update_terms(terms_at);
    super::solve_scale(&mut terms, gas_constant);
    mem.store_update_terms(terms_at, terms);
}

/// Runs DamperUpdateC (solves the numerator term) on its four-value terms. 0x52e530.
pub fn solve_numerator<S: DamperBlocks>(mem: &mut S, terms_at: u32, gas_constant: f32) {
    let mut terms = mem.load_update_terms(terms_at);
    super::solve_numerator(&mut terms, gas_constant);
    mem.store_update_terms(terms_at, terms);
}

/// Runs DamperCombine on its target and source blocks. 0x52e630.
pub fn combine<S: DamperBlocks>(mem: &mut S, target_at: u32, source_at: u32, input: f32) {
    let mut target = mem.load_blend_terms(target_at);
    let source = mem.load_blend_terms(source_at);
    super::combine(&mut target, source, input);
    mem.store_blend_terms(target_at, target);
}

/// Runs DamperRelax on its four-value state. 0x52e6d0.
pub fn relax<S: DamperBlocks>(mem: &mut S, state_at: u32, amount: f32, divisor: f32) {
    let mut value = mem.load_relaxation(state_at);
    super::relax(&mut value, amount, divisor);
    mem.store_relaxation(state_at, value);
}

/// Runs DamperSolve on its four-value state. 0x52e760.
pub fn solve<S: DamperBlocks>(mem: &mut S, state_at: u32, input: f32, limit: f32, divisor: f32) -> f32 {
    let mut value = mem.load_relaxation(state_at);
    let result = super::solve(&mut value, input, limit, divisor);
    mem.store_relaxation(state_at, value);
    result
}

/// Runs DamperForce on its four-value accumulator. 0x52e8a0.
pub fn force<S: DamperBlocks>(mem: &mut S, state_at: u32, input: f32, divisor: f32, velocity: f32) {
    let mut value = mem.load_force_terms(state_at);
    super::force(&mut value, input, divisor, velocity);
    mem.store_force_terms(state_at, value);
}

/// The controller's definition pointer.
fn definition_at(mem: &Mem, controller: u32) -> u32 {
    mem.u32(controller + DEFINITION_POINTER)
}

/// The bytes of a definition [`definition`] reads (from the debug id to the last real), the ones the typed definitions
/// hold (`store::defs`).
pub const DEFINITION_BYTES: std::ops::Range<u32> = DEFINITION_DEBUG_ID..DEFINITION_HS_DAMP_REBOUND + 0x10;

/// Reads the fields needed by the reached spring-damper functions.
pub fn definition(mem: &Mem, at: u32) -> Definition {
    definition_from(|a| mem.u32(a), at)
}

/// [`definition`] from one read of its bytes ([`DEFINITION_BYTES`]): the typed definitions' lift (`store::defs`).
pub fn lift_definition(mem: &Mem, at: u32) -> Definition {
    const WORDS: usize = (DEFINITION_BYTES.end - DEFINITION_BYTES.start) as usize / 4;
    let block = Block::<WORDS>::read(mem, at + DEFINITION_BYTES.start);
    definition_from(|a| block.u32(a), at)
}

/// The definition at `at`, its words read by `word`.
#[inline(always)]
fn definition_from(word: impl Fn(u32) -> u32, at: u32) -> Definition {
    let real_value = |at: u32| RealValue { label: word(at), dirty: word(at + 8), value: f32::from_bits(word(at + 12)) };
    Definition {
        debug_id: word(at + DEFINITION_DEBUG_ID),
        bump_stop_pos: real_value(at + DEFINITION_BUMP_STOP_POS),
        droop_stop_pos: real_value(at + DEFINITION_DROOP_STOP_POS),
        spring_free_length: real_value(at + DEFINITION_SPRING_FREE_LENGTH),
        spring_rate: real_value(at + DEFINITION_SPRING_RATE),
        helper_min_length: real_value(at + DEFINITION_HELPER_MIN_LENGTH),
        helper_length: real_value(at + DEFINITION_HELPER_LENGTH),
        helper_rate: real_value(at + DEFINITION_HELPER_RATE),
        bump_stop_rate: real_value(at + DEFINITION_BUMP_STOP_RATE),
        droop_stop_rate: real_value(at + DEFINITION_DROOP_STOP_RATE),
        damp_bump: real_value(at + DEFINITION_DAMP_BUMP),
        damp_rebound: real_value(at + DEFINITION_DAMP_REBOUND),
        stop_damp: real_value(at + DEFINITION_STOP_DAMP),
        hs_break_bump: real_value(at + DEFINITION_HS_BREAK_BUMP),
        hs_break_rebound: real_value(at + DEFINITION_HS_BREAK_REBOUND),
        hs_damp_bump: real_value(at + DEFINITION_HS_DAMP_BUMP),
        hs_damp_rebound: real_value(at + DEFINITION_HS_DAMP_REBOUND),
    }
}

/// Reads the nine setup values that CopyStateToDef adopts.
fn setup_values(mem: &Mem, at: u32) -> SetupValues {
    SetupValues {
        spring_free_length: real_value(mem, at + SETUP_SPRING_FREE_LENGTH),
        spring_rate: real_value(mem, at + SETUP_SPRING_RATE),
        helper_min_length: real_value(mem, at + SETUP_HELPER_MIN_LENGTH),
        helper_length: real_value(mem, at + SETUP_HELPER_LENGTH),
        helper_rate: real_value(mem, at + SETUP_HELPER_RATE),
        damp_bump: real_value(mem, at + SETUP_DAMP_BUMP),
        damp_rebound: real_value(mem, at + SETUP_DAMP_REBOUND),
        hs_break_bump: real_value(mem, at + SETUP_HS_BREAK_BUMP),
        hs_damp_bump: real_value(mem, at + SETUP_HS_DAMP_BUMP),
    }
}

fn store_setup_values(mem: &mut Mem, definition_at: u32, definition: &Definition) {
    // CopyStateToDef copies each CReal's label, dirty word, and value, in this order.
    write_real_body(mem, definition_at + DEFINITION_SPRING_FREE_LENGTH, definition.spring_free_length);
    write_real_body(mem, definition_at + DEFINITION_SPRING_RATE, definition.spring_rate);
    write_real_body(mem, definition_at + DEFINITION_HELPER_MIN_LENGTH, definition.helper_min_length);
    write_real_body(mem, definition_at + DEFINITION_HELPER_LENGTH, definition.helper_length);
    write_real_body(mem, definition_at + DEFINITION_HELPER_RATE, definition.helper_rate);
    write_real_body(mem, definition_at + DEFINITION_DAMP_BUMP, definition.damp_bump);
    write_real_body(mem, definition_at + DEFINITION_DAMP_REBOUND, definition.damp_rebound);
    write_real_body(mem, definition_at + DEFINITION_HS_BREAK_BUMP, definition.hs_break_bump);
    write_real_body(mem, definition_at + DEFINITION_HS_DAMP_BUMP, definition.hs_damp_bump);
}

/// Where a strut's typed state lives in the image: its controller, the definition and state it points at, its fade
/// pair (0 before `E51Wheel::UnkA860` sets it), and the wheel that owns it with that wheel's index (the damper signal's
/// owner id). Constant words, read once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrutImage {
    pub controller: u32,
    pub definition: u32,
    pub state: u32,
    pub fade: u32,
    pub owner: u32,
    pub owner_id: u32,
}

/// The words a strut's typed state owns: the controller's from the mode to the last scratch word, the state's three
/// effective dampings, the fade pair and the wheel's diagnostics copies.
const OWNED_CONTROLLER: std::ops::Range<u32> = ControllerObj::mode.at..ControllerObj::bump_damping.at + 4;
const OWNED_STATE: std::ops::Range<u32> = StateObj::damp_bump_eff.at..StateObj::hs_damp_bump_eff.at + 4;
const OWNED_FADE: std::ops::Range<u32> = FadeObj::test_multiplier.at..FadeObj::amount.at + 4;
const OWNED_WHEEL_DIAGNOSTICS: std::ops::Range<u32> = WHEEL_DIAGNOSTICS..WHEEL_DIAGNOSTICS + 0x10;

impl StrutImage {
    /// The strut whose controller is at `controller`, its objects as its pointers give them.
    pub fn of(mem: &Mem, controller: u32) -> Self {
        let state = ControllerObj::state.load(mem, controller);
        let owner = StateObj::owner.load(mem, state);
        StrutImage {
            controller,
            definition: ControllerObj::definition.load(mem, controller),
            state,
            fade: ControllerObj::fade.load(mem, controller),
            owner,
            owner_id: mem.u32(owner + OWNER_WHEEL_INDEX),
        }
    }

    /// The strut's typed state, read from the image. Without a fade pair the fade is zero (nothing reads it: the
    /// view panics where the original would read address 0). Boot and unheld-image reads only: a step never lifts
    /// the struts (they are retired from the image).
    pub fn lift(&self, mem: &Mem) -> Strut {
        let (c, state, fade) = (self.controller, self.state, self.fade);
        let wheel = c - crate::wheel::layout::STRUT;
        let copies = Block::<4>::read(mem, wheel + WHEEL_DIAGNOSTICS);
        let [effective_bump, effective_rebound, break_bump, break_rebound] = copies.f32s(wheel + WHEEL_DIAGNOSTICS);
        Strut {
            controller: Controller {
                mode: ControllerObj::mode.load(mem, c),
                high_speed_hold: ControllerObj::high_speed_hold.load(mem, c),
                signal: DamperSignal {
                    owner_id: ControllerObj::signal_id.load(mem, c),
                    peak_velocity: ControllerObj::signal_peak.load(mem, c),
                    bump_velocity: ControllerObj::signal_bump.load(mem, c),
                    droop_velocity: ControllerObj::signal_droop.load(mem, c),
                    valid: ControllerObj::signal_valid.load(mem, c),
                },
            },
            damping: Damping {
                bump: StateObj::damp_bump_eff.load(mem, state),
                rebound: StateObj::damp_rebound_eff.load(mem, state),
                high_speed_bump: StateObj::hs_damp_bump_eff.load(mem, state),
            },
            fade: match fade {
                0 => FadeState::default(),
                _ => FadeState {
                    test_multiplier: FadeObj::test_multiplier.load(mem, fade),
                    amount: FadeObj::amount.load(mem, fade),
                },
            },
            diagnostics: Diagnostics {
                bump_ratio: ControllerObj::bump_ratio.load(mem, c),
                bump_stiffness: ControllerObj::bump_stiffness.load(mem, c),
                bump_damping: ControllerObj::bump_damping.load(mem, c),
                effective_damping: [effective_bump, effective_rebound],
                break_speeds: [break_bump, break_rebound],
            },
        }
    }

    /// The strut's owned words at their image addresses, in the order [`StrutImage::lower_boot`] writes them:
    /// the one encoding both use.
    fn words(&self, strut: &Strut) -> Vec<(u32, u32)> {
        let (c, state, fade) = (self.controller, self.state, self.fade);
        let wheel = c - crate::wheel::layout::STRUT;
        let controller = &strut.controller;
        let d = &strut.diagnostics;
        let f = |v: f32| v.to_bits();
        let mut words = vec![
            (c + ControllerObj::mode.at, controller.mode as u32),
            (c + ControllerObj::high_speed_hold.at, controller.high_speed_hold as u32),
            (c + ControllerObj::signal_id.at, controller.signal.owner_id),
            (c + ControllerObj::signal_peak.at, f(controller.signal.peak_velocity)),
            (c + ControllerObj::signal_bump.at, f(controller.signal.bump_velocity)),
            (c + ControllerObj::signal_droop.at, f(controller.signal.droop_velocity)),
            (c + ControllerObj::signal_valid.at, controller.signal.valid as u32),
            (c + ControllerObj::bump_ratio.at, f(d.bump_ratio)),
            (c + ControllerObj::bump_stiffness.at, f(d.bump_stiffness)),
            (c + ControllerObj::bump_damping.at, f(d.bump_damping)),
        ];
        let copies = [d.effective_damping[0], d.effective_damping[1], d.break_speeds[0], d.break_speeds[1]];
        words.extend(copies.into_iter().enumerate().map(|(k, v)| (wheel + WHEEL_DIAGNOSTICS + 4 * k as u32, f(v))));
        words.push((state + StateObj::damp_bump_eff.at, f(strut.damping.bump)));
        words.push((state + StateObj::damp_rebound_eff.at, f(strut.damping.rebound)));
        words.push((state + StateObj::hs_damp_bump_eff.at, f(strut.damping.high_speed_bump)));
        if fade != 0 {
            words.push((fade + FadeObj::test_multiplier.at, f(strut.fade.test_multiplier)));
            words.push((fade + FadeObj::amount.at, f(strut.fade.amount)));
        }
        words
    }

    /// The strut's owned words at their image addresses: the words [`StrutImage::lower_boot`] writes, for a
    /// reader that lays the typed state over the image bytes (the frame record: the controller and state sit
    /// inside the wheel's recorded bytes, and a step no longer lowers them; the fade pair lies outside the
    /// record and the lay ignores it).
    pub fn image_words(&self, strut: &Strut) -> Vec<(u32, u32)> {
        self.words(strut)
    }

    /// Writes the strut's typed state back: every owned word, nothing else. Boot only, while
    /// `Runner::construct`'s scoped lifts build the image; a step never lowers the struts (they are retired
    /// from the image, `Typed::retired`).
    pub fn lower_boot(&self, strut: &Strut, mem: &mut Mem) {
        for (at, word) in self.words(strut) {
            mem.set_u32(at, word);
        }
    }

    /// The owned byte ranges with their names (the fade pair's only when the strut has one). Every owned range
    /// is retired from the image with the struts.
    pub fn owned(&self) -> impl Iterator<Item = (std::ops::Range<u32>, &'static str)> {
        let at = |base: u32, r: &std::ops::Range<u32>| base + r.start..base + r.end;
        let wheel = self.controller - crate::wheel::layout::STRUT;
        let mut parts = vec![
            (at(self.controller, &OWNED_CONTROLLER), "strut controller"),
            (at(self.state, &OWNED_STATE), "strut damping"),
            (at(wheel, &OWNED_WHEEL_DIAGNOSTICS), "strut wheel diagnostics"),
        ];
        if self.fade != 0 {
            parts.push((at(self.fade, &OWNED_FADE), "strut fade"));
        }
        parts.into_iter()
    }
}

/// Struts in typed storage: where each lives in the image and its state, by slot ([`StrutId`]). A car's are by wheel
/// ([`CarStruts::lift`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarStruts {
    pub images: [Option<StrutImage>; 4],
    pub struts: Struts,
}

/// What a boot's struts read from the image: each wheel's strut objects and its definition.
#[derive(Clone, Debug)]
pub struct StrutsInputs {
    pub images: [StrutImage; 4],
    pub definitions: [Definition; 4],
}

impl StrutsInputs {
    /// Reads the struts of the car at `car` from the image.
    pub fn read(mem: &Mem, car: u32) -> Self {
        let wheels = crate::car_body::store::CarStore::wheel_pointers(mem, car);
        let images = wheels.map(|wheel| {
            assert_ne!(wheel, 0, "a boot car has four wheels");
            StrutImage::of(mem, wheel + crate::wheel::layout::STRUT)
        });
        StrutsInputs { images, definitions: images.map(|image| definition(mem, image.definition)) }
    }
}

impl CarStruts {
    /// Builds the state `UpdateMrr` leaves from the loaded suspension definitions and carried damage. Call after
    /// setup adoption but before NGP clamps the definitions: the effective damping uses the pre-NGP values.
    /// Only definition values and object pointers come in ([`StrutsInputs`]); no changing strut state is lifted.
    pub fn new_at_boot(inputs: &StrutsInputs, damage_level: u32, damage_word: impl Fn(u32) -> u32) -> Self {
        let images = inputs.images;
        let multiplier = crate::car_body::damage_ops::level_fractions(damage_level).body;
        let struts = std::array::from_fn(|k| {
            let fade = FadeState {
                test_multiplier: multiplier,
                amount: f32::from_bits(damage_word(crate::car_body::layout::handler::wheel_pair(0, k as u32) + 4)),
            };
            let mut suspension =
                super::suspension::Suspension { definition: inputs.definitions[k], fade, ..Default::default() };
            suspension.update_and_reset(k as u32);
            Some(Strut { controller: suspension.controller, damping: suspension.damping, fade, ..Default::default() })
        });
        CarStruts { images: images.map(Some), struts: Struts(struts) }
    }

    /// The struts of the car at `car`, wheel by wheel, lifted from the image.
    pub fn lift(mem: &Mem, car: u32) -> Self {
        let wheels = crate::car_body::store::CarStore::wheel_pointers(mem, car);
        Self::lift_controllers(mem, wheels.map(|wheel| (wheel != 0).then_some(wheel + crate::wheel::layout::STRUT)))
    }

    /// The struts whose controllers are at `controllers`, slot by slot, lifted from the image.
    pub fn lift_controllers(mem: &Mem, controllers: [Option<u32>; 4]) -> Self {
        let images = controllers.map(|c| c.map(|c| StrutImage::of(mem, c)));
        CarStruts { images, struts: Struts(images.map(|image| image.map(|image| image.lift(mem)))) }
    }

    /// Writes every strut's state back to the image. Boot only, while the image is being built
    /// (`Runner::construct`'s scoped lifts); a step never lowers the struts.
    pub fn lower_boot(&self, mem: &mut Mem) {
        for (image, strut) in self.images.iter().zip(&self.struts.0) {
            if let (Some(image), Some(strut)) = (image, strut) {
                image.lower_boot(strut, mem);
            }
        }
    }

    /// The fade pair's word at `at` (its test multiplier or amount), if `at` is one of them: the carried
    /// damage record reads the amounts from the typed struts, their image words being retired.
    pub fn fade_word(&self, at: u32) -> Option<u32> {
        self.images.iter().zip(&self.struts.0).find_map(|(image, strut)| {
            let (image, strut) = (image.as_ref()?, strut.as_ref()?);
            (image.fade != 0 && (at.wrapping_sub(image.fade)) < 0x8).then(|| {
                if (at - image.fade) < 4 {
                    strut.fade.test_multiplier.to_bits()
                } else {
                    strut.fade.amount.to_bits()
                }
            })
        })
    }

    /// Every strut's owned words at their image addresses ([`StrutImage::image_words`]).
    pub fn image_words(&self) -> Vec<(u32, u32)> {
        self.images
            .iter()
            .zip(&self.struts.0)
            .filter_map(|(image, strut)| match (image, strut) {
                (Some(image), Some(strut)) => Some(image.image_words(strut)),
                _ => None,
            })
            .flatten()
            .collect()
    }

    /// The image of the strut whose controller is at `controller`, if it is one of these.
    pub fn image_at(&self, controller: u32) -> Option<&StrutImage> {
        self.images.iter().flatten().find(|image| image.controller == controller)
    }

    /// The slot of the strut whose controller is at `controller`, if it is one of these.
    pub fn id_of(&self, controller: u32) -> Option<StrutId> {
        self.images.iter().position(|image| image.is_some_and(|image| image.controller == controller)).map(StrutId)
    }

    /// The struts as a store: their state here, their definitions and owners in `mem`.
    pub fn view<'a>(&'a mut self, mem: &'a Mem) -> StrutView<'a> {
        StrutView { mem, images: &self.images, struts: &mut self.struts, defs: None }
    }

    /// Every owned byte range, named by its wheel slot and part.
    pub fn owned(&self) -> Vec<(std::ops::Range<u32>, String)> {
        let slots = self.images.iter().enumerate().filter_map(|(k, image)| image.map(|image| (k, image)));
        slots.flat_map(|(k, image)| image.owned().map(move |(r, name)| (r, format!("wheel{k} {name}")))).collect()
    }
}

/// Struts in typed storage as their store: the state in [`CarStruts`], the definitions the step's typed
/// definitions hold ([`StrutView::with_defs`]), the other definitions and the owners' ids read from the image.
pub struct StrutView<'a> {
    mem: &'a Mem,
    images: &'a [Option<StrutImage>; 4],
    struts: &'a mut Struts,
    defs: Option<&'a Defs>,
}

impl<'a> StrutView<'a> {
    /// The view with the step's typed definitions (`None`: every definition on the image).
    pub fn with_defs(self, defs: Option<&'a Defs>) -> Self {
        StrutView { defs, ..self }
    }
}

impl StrutView<'_> {
    fn image(&self, strut: StrutId) -> &StrutImage {
        self.images[strut.0].as_ref().expect("a strut in its slot")
    }

    /// Panics for a strut without its fade pair, where the original reads address 0.
    fn has_fade(&self, strut: StrutId) {
        assert!(self.image(strut).fade != 0, "the strut at {:#010x} has no fade pair", self.image(strut).controller);
    }
}

impl StrutView<'_> {
    /// The strut's definition (read only: its setup copy is the image's; read through the step's typed
    /// definitions where they hold it, watched against the image).
    pub fn definition(&self, strut: StrutId) -> Definition {
        let at = self.image(strut).definition;
        match self.defs.and_then(|defs| defs.strut(at)) {
            Some(def) => defs::checked(*def, || definition(self.mem, at)),
            None => definition(self.mem, at),
        }
    }

    pub fn damping(&self, strut: StrutId) -> Damping {
        self.struts.get(strut).damping
    }

    pub fn store_damping(&mut self, strut: StrutId, value: Damping) {
        self.struts.get_mut(strut).damping = value;
    }

    /// NGP's diagnostics of the last step on the strut, held in its typed state with the rest of it.
    pub fn store_diagnostics(&mut self, strut: StrutId, value: Diagnostics) {
        self.struts.get_mut(strut).diagnostics = value;
    }

    /// The damper signal's owner id (the owner wheel's index).
    pub fn owner_id(&self, strut: StrutId) -> u32 {
        self.image(strut).owner_id
    }

    pub fn controller(&self, strut: StrutId) -> Controller {
        self.struts.get(strut).controller
    }

    /// Stores the words the step changes: the mode, the hold and the three velocities.
    pub fn store_step_state(&mut self, strut: StrutId, value: Controller) {
        let controller = &mut self.struts.get_mut(strut).controller;
        controller.mode = value.mode;
        controller.high_speed_hold = value.high_speed_hold;
        controller.signal.peak_velocity = value.signal.peak_velocity;
        controller.signal.bump_velocity = value.signal.bump_velocity;
        controller.signal.droop_velocity = value.signal.droop_velocity;
    }

    pub fn store_signal(&mut self, strut: StrutId, value: DamperSignal) {
        self.struts.get_mut(strut).controller.signal = value;
    }

    pub fn fade(&self, strut: StrutId) -> FadeState {
        self.has_fade(strut);
        self.struts.get(strut).fade
    }

    pub fn store_fade(&mut self, strut: StrutId, value: FadeState) {
        self.has_fade(strut);
        self.struts.get_mut(strut).fade = value;
    }
}

/// The damper kernels' blocks on any word store, at their addresses.
impl<R: Raw> DamperBlocks for R {
    fn load_update_terms(&self, at: u32) -> UpdateTerms {
        UpdateTerms {
            scale: self.f32(at),
            numerator: self.f32(at + 4),
            denominator: self.f32(at + 8),
            response: self.f32(at + 12),
        }
    }

    fn store_update_terms(&mut self, at: u32, terms: UpdateTerms) {
        self.set_f32(at, terms.scale);
        self.set_f32(at + 4, terms.numerator);
        self.set_f32(at + 8, terms.denominator);
        self.set_f32(at + 12, terms.response);
    }

    fn load_blend_terms(&self, at: u32) -> BlendTerms {
        BlendTerms {
            weight: self.f32(at),
            value: self.f32(at + 4),
            response: self.f32(at + 8),
            scale: self.f32(at + 12),
        }
    }

    fn store_blend_terms(&mut self, at: u32, value: BlendTerms) {
        self.set_f32(at, value.weight);
        self.set_f32(at + 4, value.value);
        self.set_f32(at + 8, value.response);
        self.set_f32(at + 12, value.scale);
    }

    fn load_relaxation(&self, at: u32) -> Relaxation {
        Relaxation {
            remaining: self.f32(at),
            accumulated: self.f32(at + 4),
            response: self.f32(at + 8),
            scale: self.f32(at + 12),
        }
    }

    fn store_relaxation(&mut self, at: u32, value: Relaxation) {
        self.set_f32(at, value.remaining);
        self.set_f32(at + 4, value.accumulated);
        self.set_f32(at + 8, value.response);
        self.set_f32(at + 12, value.scale);
    }

    fn load_force_terms(&self, at: u32) -> ForceTerms {
        ForceTerms {
            multiplier: self.f32(at),
            accumulated_force: self.f32(at + 4),
            response: self.f32(at + 8),
            divisor: self.f32(at + 12),
        }
    }

    fn store_force_terms(&mut self, at: u32, value: ForceTerms) {
        self.set_f32(at, value.multiplier);
        self.set_f32(at + 4, value.accumulated_force);
        self.set_f32(at + 8, value.response);
        self.set_f32(at + 12, value.divisor);
    }

    fn load_heat_capacity(&self, at: u32) -> HeatCapacity {
        HeatCapacity { mass: self.f32(at), specific_heat: self.f32(at + 4) }
    }

    fn load_heat_accumulator(&self, at: u32) -> HeatAccumulator {
        HeatAccumulator { divisor: self.f32(at), temperature: self.f32(at + 4) }
    }

    fn store_heat_accumulator(&mut self, at: u32, value: HeatAccumulator) {
        self.set_f32(at, value.divisor);
        self.set_f32(at + 4, value.temperature);
    }

    fn load_clamp_parameters(&self, at: u32) -> ClampParameters {
        let values: [f32; 4] = self.f32s(at);
        ClampParameters {
            transfer_scale: values[0],
            transfer_divisor: values[1],
            reserved: values[2],
            maximum_value: values[3],
        }
    }

    fn load_weighted(&self, at: u32) -> WeightedValue {
        WeightedValue { weight: self.f32(at), value: self.f32(at + 4) }
    }

    fn store_weighted(&mut self, at: u32, value: WeightedValue) {
        self.set_f32(at, value.weight);
        self.set_f32(at + 4, value.value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{check_table, Object};

    const CONTROLLER: u32 = 0x1000;
    const STATE: u32 = 0x2000;
    const FADE: u32 = 0x3000;
    const OWNER: u32 = 0x5000;
    const DEFINITION: u32 = 0x4000;
    /// The wheel diagnostics at `controller - STRUT + 0xe80`.
    const WHEEL_DIAGNOSTICS_AT: u32 = CONTROLLER - crate::wheel::layout::STRUT + 0xe80;

    #[test]
    fn tables_are_ordered_and_fit() {
        check_table::<ControllerObj>();
        check_table::<StateObj>();
        check_table::<FadeObj>();
    }

    /// The strut's three objects mapped with `pattern`-derived bytes, the controller's pointers set.
    fn image(pattern: u8) -> Mem {
        let mut mem = Mem::new();
        let bytes = |n: u32, salt: u8| (0..n).map(|k| (k as u8).wrapping_mul(31) ^ salt ^ pattern).collect::<Vec<_>>();
        mem.map(CONTROLLER, &bytes(ControllerObj::SIZE + 0x10, 1));
        mem.map(STATE, &bytes(StateObj::SIZE, 2));
        mem.map(FADE - 8, &bytes(0x18, 3));
        mem.map(DEFINITION, &bytes(0x120, 4));
        mem.map(WHEEL_DIAGNOSTICS_AT, &bytes(0x10, 5));
        ControllerObj::definition.store(&mut mem, CONTROLLER, DEFINITION);
        ControllerObj::state.store(&mut mem, CONTROLLER, STATE);
        ControllerObj::fade.store(&mut mem, CONTROLLER, FADE);
        StateObj::owner.store(&mut mem, STATE, OWNER);
        mem.map(OWNER + OWNER_WHEEL_INDEX, &2u32.to_le_bytes());
        mem
    }

    #[test]
    fn lower_boot_writes_the_lifted_owned_words_and_nothing_else() {
        let a = image(0);
        let image_a = StrutImage::of(&a, CONTROLLER);
        assert_eq!(
            image_a,
            StrutImage {
                controller: CONTROLLER,
                definition: DEFINITION,
                state: STATE,
                fade: FADE,
                owner: OWNER,
                owner_id: 2
            }
        );
        let strut = image_a.lift(&a);
        let mut b = image(0x5a);
        // Same pointers, so the same image.
        image_a.lower_boot(&strut, &mut b);
        let owned: Vec<_> = image_a.owned().map(|(r, _)| r).collect();
        assert_eq!(owned.iter().map(|r| r.end - r.start).sum::<u32>(), 19 * 4);
        for (base, len) in [
            (CONTROLLER, ControllerObj::SIZE + 0x10),
            (STATE, StateObj::SIZE),
            (FADE - 8, 0x18),
            (WHEEL_DIAGNOSTICS_AT, 0x10),
        ] {
            for at in base..base + len {
                let want = if owned.iter().any(|r| r.contains(&at)) { &a } else { &image(0x5a) };
                assert_eq!(b.u8(at), want.u8(at), "{at:#x}");
            }
        }
        assert_eq!(StrutImage::of(&b, CONTROLLER).lift(&b), strut);
        for (at, word) in image_a.image_words(&strut) {
            assert_eq!(b.u32(at), word, "image word at {at:#x}");
        }
    }

    /// `run` on the strut at `controller` lifted into a store of its own, written back after it (boot).
    fn with_strut<T>(mem: &mut Mem, controller: u32, run: impl FnOnce(&mut StrutView, StrutId) -> T) -> T {
        let mut one = CarStruts::lift_controllers(mem, [Some(controller), None, None, None]);
        let out = run(&mut one.view(mem), StrutId(0));
        one.lower_boot(mem);
        out
    }

    #[test]
    fn the_reset_emits_the_held_signal_and_takes_its_owner_from_the_image() {
        let mut mem = image(0);
        let lifted = |mem: &Mem| StrutImage::of(mem, CONTROLLER).lift(mem);
        let held = lifted(&mem);
        assert_eq!(
            with_strut(&mut mem, CONTROLLER, crate::spring_damper::strut::reset_outputs),
            held.controller.signal
        );
        let after = lifted(&mem);
        let reset = DamperSignal { owner_id: 2, peak_velocity: 0.0, bump_velocity: 0.0, droop_velocity: 0.0, valid: 1 };
        assert_eq!(after.controller.signal, reset);
        assert_eq!((after.damping, after.fade), (held.damping, held.fade));
    }

    #[test]
    #[should_panic(expected = "has no fade pair")]
    fn the_view_panics_on_a_strut_without_its_fade_pair() {
        let mut mem = image(0);
        ControllerObj::fade.store(&mut mem, CONTROLLER, 0);
        assert_eq!(StrutImage::of(&mem, CONTROLLER).owned().count(), 3);
        with_strut(&mut mem, CONTROLLER, crate::spring_damper::strut::update_forces);
    }
}
