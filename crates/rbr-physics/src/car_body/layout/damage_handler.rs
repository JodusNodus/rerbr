//! `CCarDamageHandler`: the impact scale, the zones, the functors, the engine gate, the speech ring, `Slot1` and the
//! damage functors (`Dmg*`).

use crate::car_body::damage::{self, DamageTuning};
use crate::car_body::damage_functors::{self as functors, Event};
use crate::car_body::layout::DAMAGE_OPS_SIZE;
use crate::car_body::store::CarStore;
use crate::math::vec::Vec4;
use crate::mem::Mem;

/// The car's damage handler object (`E36DamageOps`, [`DAMAGE_OPS_SIZE`] bytes: the functor tables, the
/// 64 zones and their floats, the seed and the hit block) in typed storage, built from values at
/// the boot ([`DamageHandlerOwn::built`]): the damage ports read and write its words here only, by address. The words another typed home
/// holds (the engine and drive blocks and the seed in `DamageOptions`, the tyres' wear, the struts' fade, ...)
/// are not its: one home per word.
#[derive(Clone, Debug, PartialEq)]
pub struct DamageHandlerOwn {
    pub base: u32,
    words: std::cell::RefCell<Vec<u32>>,
    /// The ranges inside the object another typed home holds.
    elsewhere: std::cell::RefCell<Vec<std::ops::Range<u32>>>,
    /// The words of the damage host's next handlers after this one, read only ([`damage_host_neighbours`]); the
    /// zone words an impact reads for an id past the table.
    neighbours: std::sync::Arc<[u32]>,
}

impl DamageHandlerOwn {
    /// The handler at `base` (the car's damage source) as the boot image holds it, where it holds the whole
    /// object, without the words in `elsewhere` (other homes' ranges; those outside the object are dropped).
    pub fn at(mem: &Mem, base: u32, elsewhere: Vec<std::ops::Range<u32>>) -> Option<Self> {
        if base == 0 || mem.try_read(base, DAMAGE_OPS_SIZE as usize).is_none() {
            return None;
        }
        let words = (0..DAMAGE_OPS_SIZE / 4).map(|k| mem.u32(base + 4 * k)).collect();
        let span = base..base + DAMAGE_OPS_SIZE;
        let elsewhere: Vec<_> = elsewhere.into_iter().filter(|r| r.start < span.end && span.start < r.end).collect();
        Some(Self {
            base,
            words: std::cell::RefCell::new(words),
            elsewhere: std::cell::RefCell::new(elsewhere),
            neighbours: Default::default(),
        })
    }

    /// The handler at `base` built from values, as the boot's flow leaves the car's slot: the constructor
    /// (`E36DamageOps::Ctor`), `ResetDamage` once (three times for a fresh car: the host's reset, then
    /// `InitQuickRaceDamageHandler`'s two) or the carried words in place of the last two, then `Set3FB0` with the
    /// flow mode's `level`. Words in `elsewhere` are other homes' (as in [`Self::at`]).
    pub fn built(base: u32, elsewhere: Vec<std::ops::Range<u32>>, carried: Option<&[(u32, u32)]>, level: u32) -> Self {
        let mut scratch = Mem::new();
        scratch.map(base, &vec![0; DAMAGE_OPS_SIZE as usize]);
        super::construct_damage_ops(&mut scratch, base);
        let resets = if carried.is_some() { 1 } else { 3 };
        for _ in 0..resets {
            damage::reset_damage(&mut super::ResetPorts, &mut scratch, base);
        }
        for &(at, word) in carried.unwrap_or_default() {
            scratch.set_u32(base + at, word);
        }
        damage::set_level(&mut scratch, base, level);
        let held = Self::at(&scratch, base, elsewhere).expect("the scratch holds the whole handler");
        Self { neighbours: super::damage_host_neighbours(base).into(), ..held }
    }

    /// The word index of `at`, where the object holds it.
    #[inline]
    fn index(&self, at: u32) -> Option<usize> {
        let off = at.wrapping_sub(self.base);
        (off < DAMAGE_OPS_SIZE && off.is_multiple_of(4) && !self.elsewhere.borrow().iter().any(|r| r.contains(&at)))
            .then_some((off / 4) as usize)
    }

    /// Whether `at` lies in the object's span (its words, or another home's inside it).
    #[inline]
    pub fn spans(&self, at: u32) -> bool {
        at.wrapping_sub(self.base) < DAMAGE_OPS_SIZE
    }

    /// The handler's word at `at`, where `at` is one of its words.
    pub fn word(&self, at: u32) -> Option<u32> {
        if let Some(k) = self.index(at) {
            return self.words.borrow().get(k).copied();
        }
        let off = at.wrapping_sub(self.base.wrapping_add(DAMAGE_OPS_SIZE));
        (off.is_multiple_of(4)).then(|| self.neighbours.get((off / 4) as usize).copied()).flatten()
    }

    /// Stores the handler's word at `at`; false outside the object.
    pub fn set_word(&self, at: u32, value: u32) -> bool {
        if let Some(k) = self.index(at) {
            if let Some(word) = self.words.borrow_mut().get_mut(k) {
                *word = value;
                return true;
            }
        }
        false
    }

    /// Hands the word at `at` to another home (a hinge link target registered at attach): returns its value
    /// where the object held it, and holds it no more.
    pub fn release(&self, at: u32) -> Option<u32> {
        let word = self.word(at)?;
        self.elsewhere.borrow_mut().push(at..at + 4);
        Some(word)
    }

    /// Hands the words of `range` to another home (an `UpdateMrr` attach's: the damage options' blocks, a strut's
    /// fade pair, a tyre's wear, a wheel's damage record): their values, held here no more.
    pub fn release_range(&self, range: std::ops::Range<u32>) -> Vec<u32> {
        let words = range
            .clone()
            .step_by(4)
            .map(|at| self.word(at).unwrap_or_else(|| panic!("the damage handler holds {at:#x}")));
        let words = words.collect();
        self.elsewhere.borrow_mut().push(range);
        words
    }

    /// The object's whole span, named.
    pub fn owned(&self) -> Vec<(std::ops::Range<u32>, String)> {
        vec![(self.base..self.base + DAMAGE_OPS_SIZE, "damage handler".to_string())]
    }
}

/// An impact as the damage hook takes it (its eight stack words, the two vectors by value; the eighth word is
/// never read by the hook): the two zone ids, the inner id, the impact's length and the word stored with the hit
/// (both as bits), the hit's point and the second vector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    pub first: u32,
    pub second: u32,
    pub id: u32,
    pub length: u32,
    pub word: u32,
    pub at: Vec4,
    pub point: Vec4,
}

/// The call `ImpactScale` makes on the handler's slot 1 (`E36DamageOps::Slot1`, 0x4f12a0): thiscall with the impact.
pub trait ImpactCalls {
    /// `target` with `this` in ecx and the `impact`; returns the callee's eax.
    fn call(&mut self, target: u32, this: u32, impact: Impact) -> u32;
}

/// `CCarDamageHandler::ImpactScale(a1..a8)` (0x4ec140, slot 2, `ret 0x20`): calls the handler's slot 1 with the same
/// words, except that the length (`a4`) is scaled by 0.08. Returns the callee's eax.
pub fn impact_scale<S: CarStore>(calls: &mut impl ImpactCalls, mem: &S, this: u32, impact: Impact) -> u32 {
    let target = crate::exe_view::slot(mem.u32(this), 4);
    let scaled = Impact { length: damage::impact_scale(f32::from_bits(impact.length)).to_bits(), ..impact };
    calls.call(target, this, scaled)
}

/// The calls the impact path (`Slot1`, `ApplyFunctors`, `EngineGate`, `RingStore`) makes out of the handler.
pub trait DamageHitCalls {
    /// A functor entry's function: thiscall on `this` with the four stack words (`ret 0x10`); returns its eax.
    /// Runs on the caller's store (the handler's words are its typed object's there).
    fn functor<S: CarStore>(&mut self, mem: &mut S, function: u32, this: u32, args: [u32; 4]) -> u32;
    /// `E01Vec4::CopyFrom(src)` (0x43c5b0) on `dst`, on the caller's store.
    fn copy_vec4<S: CarStore>(&mut self, mem: &mut S, dst: u32, value: Vec4);
    /// `CSigCarDamage`'s emit: the hit block's words (`HIT`, 0x40 bytes) as a value.
    fn emit_damage(&mut self, payload: [u32; DAMAGE_PAYLOAD_WORDS]);
    /// `CSigEngineFire`'s emit (its 1.0 argument is not read by any listener).
    fn emit_engine_fire(&mut self);
    /// `CSigCarDamageSpeech`'s emit with its code.
    fn emit_speech(&mut self, code: u32);
}

/// The car-damage payload's words: the hit block from `HIT`, 0x40 bytes.
pub const DAMAGE_PAYLOAD_WORDS: usize = 16;

/// The handler's zones: 64 of 0x58 bytes from +0x2208, each with its engine share (+0), scale (+8), level (+0xc), four
/// spread links (+0x18: a factor, then the zone) and four functor links (+0x38: a factor, then the table).
const ZONE: u32 = 0x2208;
const ZONE_STRIDE: u32 = 0x58;
const ZONE_SCALE: u32 = 0x8;
const ZONE_LEVEL: u32 = 0xc;
const ZONE_SPREAD: u32 = 0x18;
const ZONE_FUNCTORS: u32 = 0x38;
const ZONE_LINKS: u32 = 4;
/// The zones' damage floats (+0x3808), their changed words (+0x3908) and the any-changed word (+0x3a08).
const DAMAGE_FLOATS: u32 = 0x3808;
const DAMAGE_CHANGED: u32 = 0x3908;
const DAMAGE_ANY_CHANGED: u32 = 0x3a08;
/// The functor tables: table `idx` at `8 + 0x88 * idx`, its entries 0x20 bytes each (the function at +0, the offset of
/// its `this` at +4, its words at +0x10, +0x14 (the weight) and +0x18 (the tag)) and its count at +0x80.
const FUNCTOR_TABLE: u32 = 0x8;
const FUNCTOR_TABLE_STRIDE: u32 = 0x88;
const FUNCTOR_TABLE_ENTRY: u32 = 0x20;
const FUNCTOR_TABLE_COUNT: u32 = 0x80;
/// The handler's seed, level and threshold.
const DAMAGE_SEED: u32 = 0x3de8;
const DAMAGE_LEVEL: u32 = 0x3df0;
const DAMAGE_THRESHOLD: u32 = 0x3dec;
/// The hit (`CSigCarDamage`'s payload from +0x3e60): the functor's result, the state (+0x3e64), the tag (+0x3e68), the
/// inner id (+0x3e6c), the impact and its second word (+0x3e70, +0x3e74), the two vectors and the floats' address.
const HIT: u32 = 0x3e60;
const HIT_STATE: u32 = 0x3e64;
const HIT_TAG: u32 = 0x3e68;
const HIT_INNER: u32 = 0x3e6c;
const HIT_IMPACT: u32 = 0x3e70;
const HIT_WORD: u32 = 0x3e74;
const HIT_VEC_A: u32 = 0x3e90;
const HIT_VEC_B: u32 = 0x3e80;
const HIT_FLOATS: u32 = 0x3ea0;
/// The world manager's damage bit (`CarStore::manager_flags`).
const DAMAGE_ON: u32 = 0x80000;
/// `EngineGate`'s emit (`CSigEngineFire`, +0xb840); `Slot1` passes it the limit (`DamageTuning`), 1.0f and 0.
/// The speech ring (`RingStore`): ten pairs from +0x3e08 (a code, then the tag), the index at +0x3e58, and its emit
/// (`CSigCarDamageSpeech`, +0xcf48) with the code 8.
const RING: u32 = 0x3e08;
const RING_INDEX: u32 = 0x3e58;
const SPEECH_CODE: u32 = 8;
/// Zone `idx`'s address (the asm's unchecked `imul`).
pub(super) fn zone(handler: u32, idx: u32) -> u32 {
    handler.wrapping_add(ZONE).wrapping_add(idx.wrapping_mul(ZONE_STRIDE))
}

/// Raises zone `idx` to `value` when that is above its level, and its damage float (capped at 1, `damage::zone_float`)
/// with the changed words. Returns whether it raised.
fn raise_zone<S: CarStore>(mem: &mut S, handler: u32, idx: u32, value: f32) -> bool {
    let level = zone(handler, idx) + ZONE_LEVEL;
    if !damage::zone_raises(mem.f32(level), value) {
        return false;
    }
    let word = handler.wrapping_add(4u32.wrapping_mul(idx));
    let old = mem.f32(word + DAMAGE_FLOATS);
    mem.set_f32(level, value);
    if let Some(new) = damage::zone_float(old, value) {
        mem.set_f32(word + DAMAGE_FLOATS, new);
        mem.set_u32(word + DAMAGE_CHANGED, 1);
        mem.set_u32(handler + DAMAGE_ANY_CHANGED, 1);
    }
    true
}

/// `CCarDamageHandler::ZoneScaled(idx, v)` (0x4edee0, `ret 8`): raises zone `idx` by its scale times `v`, then, until a
/// zone was raised, each spread link's zone by the link's factor times that value. The walk ends at the first null
/// link. Returns 1 when a zone was raised.
pub fn zone_scaled<S: CarStore>(mem: &mut S, handler: u32, idx: u32, v: f32) -> u32 {
    let at = zone(handler, idx);
    let value = mem.f32(at + ZONE_SCALE) * v;
    let mut raised = raise_zone(mem, handler, idx, value);
    for k in 0..ZONE_LINKS {
        let link = at + ZONE_SPREAD + 8 * k;
        let target = mem.u32(link + 4);
        if target == 0 {
            break;
        }
        if !raised {
            raised = raise_zone(mem, handler, target, mem.f32(link) * value);
        }
    }
    u32::from(raised)
}

/// `CCarDamageHandler::ApplyFunctors(idx, scale, best)` (0x4ec560, `ret 0xc`): each entry of table `idx` in turn
/// steps the seed and calls its function with the drawn value (`damage::functor_value`) and its words. A non-zero
/// result whose weight is at least the best becomes the hit (+0x3e60, its tag at +0x3e68) and its weight the best.
/// The entries and the count are read again after each call. Returns the count (the asm's eax).
pub fn apply_functors<S: CarStore>(
    calls: &mut impl DamageHitCalls,
    mem: &mut S,
    handler: u32,
    idx: u32,
    scale: f32,
    best: &mut f32,
) -> u32 {
    let table = handler.wrapping_add(FUNCTOR_TABLE).wrapping_add(idx.wrapping_mul(FUNCTOR_TABLE_STRIDE));
    let mut k = 0;
    while k < mem.u32(table + FUNCTOR_TABLE_COUNT) {
        let entry = table + FUNCTOR_TABLE_ENTRY * k;
        let (seed, draw) = damage::next_draw(mem.u32(handler + DAMAGE_SEED));
        mem.set_u32(handler + DAMAGE_SEED, seed);
        let args = [
            damage::functor_value(draw, scale).to_bits(),
            mem.u32(entry + 0x10),
            mem.u32(entry + 0x14),
            mem.u32(entry + 0x18),
        ];
        let this = handler.wrapping_add(mem.u32(entry + 4));
        let result = calls.functor(mem, mem.u32(entry), this, args);
        if result != 0 && damage::functor_keeps(mem.f32(entry + 0x14), *best) {
            mem.set_u32(handler + HIT, result);
            mem.set_u32(handler + HIT_TAG, mem.u32(entry + 0x18));
            *best = mem.f32(entry + 0x14);
        }
        k += 1;
    }
    mem.u32(table + FUNCTOR_TABLE_COUNT)
}

/// `E35_Rand(lo, hi, seed)` (0x4ebd70, cdecl): steps the seed at `seed` and returns the value in `lo..hi` and the
/// quotient the asm leaves in eax.
pub fn damage_rand<S: CarStore>(mem: &mut S, lo: f32, hi: f32, seed: u32) -> (f32, u32) {
    let (next, draw) = damage::next_draw(mem.u32(seed));
    mem.set_u32(seed, next);
    (damage::rand(draw, lo, hi), next / 100_001)
}

/// `E36DamageOps::EngineGate(a, b, c, d)` (0x4ef680, `ret 0x10`): at level 3 or more, with `a > b` and the windshield
/// word (+0x3b20) set, clears it, +0x3a94 and +0x3c00, sets +0x3b24, draws from the seed, and below 0.05 emits
/// `CSigEngineFire` with 1.0 (written to its first argument's slot, as the asm; no listener reads it). Returns 5 when
/// the gate opens, else 0.
pub fn engine_gate<S: CarStore>(calls: &mut impl DamageHitCalls, mem: &mut S, handler: u32, a: f32, b: f32) -> u32 {
    let level = mem.u32(handler + DAMAGE_LEVEL);
    if !damage::gate_open(level, 3, a, b, mem.u32(handler + 0x3b20)) {
        return 0;
    }
    mem.set_u32(handler + 0x3b20, 0);
    mem.set_u32(handler + 0x3a94, 0);
    mem.set_u32(handler + 0x3c00, 0);
    mem.set_u32(handler + 0x3b24, 1);
    let (r, _) = damage_rand(mem, 0.0, 1.0, handler + DAMAGE_SEED);
    if damage::engine_fires(r) {
        calls.emit_engine_fire();
    }
    5
}

/// `E36DamageOps::RingStore(a, b, c, tag)` (0x4ef5f0, the speech functor, `ret 0x10`): at level 2 or more, with
/// `a > b` and the speech word (+0x3a90) set, clears it, steps the ring's index, stores the code 2 and `tag` in its
/// pair and emits `CSigCarDamageSpeech` with the code 8 (written to its first argument's slot, as the asm).
/// Returns 0.
pub fn ring_store<S: CarStore>(calls: &mut impl DamageHitCalls, mem: &mut S, handler: u32, args: [u32; 4]) -> u32 {
    let [a, b, _, tag] = args;
    let level = mem.u32(handler + DAMAGE_LEVEL);
    let open = damage::gate_open(level, 2, f32::from_bits(a), f32::from_bits(b), mem.u32(handler + 0x3a90));
    if open {
        mem.set_u32(handler + 0x3a90, 0);
        let index = damage::ring_next(mem.u32(handler + RING_INDEX));
        mem.set_u32(handler + RING_INDEX, index);
        mem.set_u32(handler + RING + 8 * index, 2);
        let index = mem.u32(handler + RING_INDEX);
        mem.set_u32(handler + RING + 4 + 8 * index, tag);
        calls.emit_speech(SPEECH_CODE);
    }
    0
}

/// `E36DamageOps::Slot1(a1, a2, a3, dmg, a5, src_a, src_b, _)` (0x4f12a0, the handler's slot 1, `ret 0x20`; name ours:
/// the impact): the impact of `dmg` on zone `a2`. With damage on (the manager's flag), the zone is raised
/// (`zone_scaled`), and with a threshold above 0 the functor tables run with the threshold times `dmg`: table `a1`,
/// then the zone's four functor links (each by its factor), the best weight a local; then `engine_gate` with the
/// zone's engine share. A raised zone or an impact above `tuning.emit_impact` stores the hit and emits
/// `CSigCarDamage`. Last the handler's last zone and table, its last impact and peak, and its inner id (`a3`, 0 above
/// 0xff). Returns the asm's eax (0xff).
pub fn apply_impact<S: CarStore>(
    calls: &mut impl DamageHitCalls,
    mem: &mut S,
    handler: u32,
    hit: Impact,
    tuning: DamageTuning,
) -> u32 {
    let Impact { first: a1, second: a2, id: a3, length: impact, word: a5, at: src_a, point: src_b } = hit;
    let dmg = f32::from_bits(impact);
    mem.set_u32(handler + HIT, 0);
    let mut raised = false;
    if mem.manager_flags() & DAMAGE_ON != 0 {
        if damage::zone_index(a2) {
            raised = zone_scaled(mem, handler, a2, dmg) != 0;
        }
        let threshold = mem.f32(handler + DAMAGE_THRESHOLD);
        if threshold > 0.0 {
            let mut best = 0.0f32;
            let scaled = threshold * dmg;
            mem.set_u32(handler + HIT, 0);
            if damage::zone_index(a1) {
                apply_functors(calls, mem, handler, a1, scaled, &mut best);
            }
            let at = zone(handler, a2);
            for k in 0..ZONE_LINKS {
                let link = at + ZONE_FUNCTORS + 8 * k;
                let table = mem.u32(link + 4);
                if damage::zone_index(table) {
                    let value = mem.f32(link) * scaled;
                    apply_functors(calls, mem, handler, table, value, &mut best);
                }
            }
            let share = mem.f32(at) * scaled;
            engine_gate(calls, mem, handler, share, tuning.engine_gate_limit);
        }
    }
    if damage::impact_emits(raised, dmg, tuning.emit_impact) {
        mem.set_u32(handler + HIT_IMPACT, impact);
        mem.set_u32(handler + HIT_STATE, 2);
        mem.set_u32(handler + HIT_WORD, a5);
        mem.set_u32(handler + HIT_INNER, a3);
        calls.copy_vec4(mem, handler + HIT_VEC_A, src_a);
        calls.copy_vec4(mem, handler + HIT_VEC_B, src_b);
        mem.set_u32(handler + HIT_FLOATS, handler + DAMAGE_FLOATS);
        let payload = std::array::from_fn(|k| mem.u32(handler + HIT + 4 * k as u32));
        calls.emit_damage(payload);
    }
    if a1 != 0 {
        mem.set_u32(handler + 0x3df4, a1);
    }
    if a2 != 0 {
        mem.set_u32(handler + 0x3df8, a2);
    }
    let peak = mem.f32(handler + 0x3e00);
    mem.set_u32(handler + 0x3dfc, impact);
    if damage::new_peak(peak, dmg) {
        mem.set_u32(handler + 0x3e00, impact);
    }
    mem.set_u32(handler + 0x3e04, damage::inner_id(a3));
    0xff
}

/// The handler's damage level (+0x3df0), the ring's cursor (+0x3e58) and its entries (+0x3e08, `kind` then `value`).
const LEVEL: u32 = 0x3DF0;
const RING_CURSOR: u32 = 0x3E58;
const RING_AT: u32 = 0x3E08;
const RING_LEN: u32 = 10;

/// The word at `base + stride * i` of the handler (the functors index their tables with any `i`, as the asm does).
fn indexed(this: u32, base: u32, stride: u32, i: u32) -> u32 {
    this.wrapping_add(base).wrapping_add(i.wrapping_mul(stride))
}

/// `CCarDamageHandler`'s ring push (the asm's `head = (head + 1) % 10`, then the entry at the new head).
fn ring_push<S: CarStore>(mem: &mut S, this: u32, event: Event) {
    let cursor = mem.u32(this + RING_CURSOR).wrapping_add(1) % RING_LEN;
    mem.set_u32(this + RING_CURSOR, cursor);
    mem.set_u32(this + RING_AT + 8 * cursor, event.kind);
    mem.set_u32(this + RING_AT + 8 * cursor + 4, event.value);
}

/// The four stack words as floats (`a`, `b`, `c`) and the fourth as it is (`tag` or the index).
fn float_args([a, b, c, _]: [u32; 4]) -> (f32, f32, f32) {
    (f32::from_bits(a), f32::from_bits(b), f32::from_bits(c))
}

/// `CCarDamageHandler::Dmg660` (0x4ec660, thiscall with four stack words, `ret 0x10`; name ours): the radiator's damage
/// word +0x3b00 grows (`NRepair::CEngineRadiatorDamage` reads `1 - +0x3b00`; its repair clears it).
pub fn damage_radiator<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, c) = float_args(args);
    let word = mem.f32(this + 0x3B00);
    if let Some(pass) = functors::radiator(mem.u32(this + LEVEL) as i32, a, b, c, word, args[3]) {
        mem.set_f32(this + 0x3B00, pass.write);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::Dmg720` (0x4ec720): the cooling-wear word (+0x3b10) grows by `(a - b) * c`, capped at 1.0
/// (`NRepair::CTurboHosingDamage` and `CTurboIntercoolerDamage` read it).
pub fn grow_cooling_wear<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, c) = float_args(args);
    let word = mem.f32(this + 0x3B10);
    if let Some(pass) = functors::cooling_wear(a, b, c, word, args[3]) {
        mem.set_f32(this + 0x3B10, pass.write);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::DmgA00` (0x4eca00) (name ours): wheel `args[3]`'s top mount side deflection (+0x3c08 + 0x38 i,
/// the wheel's damage record's `DAMAGE_TOP_MOUNT_SIDE`; `NRepair::CSuspensionTopMountDamage` reads it) takes the scaled
/// step.
pub fn bend_top_mount<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, c) = float_args(args);
    let deflections = std::array::from_fn(|k| mem.f32(this + 0x3C08 + 0x38 * k as u32));
    if let Some(pass) = functors::top_mount_side(&deflections, args[3], a, b, c) {
        let (k, value) = pass.write;
        mem.set_f32(this + 0x3C08 + 0x38 * k as u32, value);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::DmgCF20` (0x4ecf20) (name ours): driveshaft `i`'s word (+0x3a30 + 0xc i,
/// `NRepair::CDriveShaftDamage`) clears, and the flag +0x3a88 is set.
pub fn fail_driveshaft<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    let i = args[3];
    let at = indexed(this, 0x3A30, 0xC, i);
    if let Some(pass) = functors::driveshaft(a, b, mem.u32(at), i) {
        mem.set_u32(this + 0x3A88, 1);
        mem.set_u32(at, 0);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::DmgCFE0` (0x4ecfe0) (name ours): windshield word `i` (+0x3dc4 + 4i, the chips
/// `NRepair::CWindshieldDamage` reads) clears when it is 1; returns 4 on a pass.
pub fn chip_windshield<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    let at = indexed(this, 0x3DC4, 4, args[3]);
    if functors::windshield_chip(a, b, mem.u32(at)) {
        mem.set_u32(at, 0);
        return 4;
    }
    0
}

/// `CCarDamageHandler::DmgCFA0` (0x4ecfa0) (name ours): windshield word `i` (+0x3dd8 + 4i, the cracks
/// `NRepair::CWindshieldDamage` reads) clears when it is 1, from level 2; returns 3 on a pass.
pub fn crack_windshield<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    let at = indexed(this, 0x3DD8, 4, args[3]);
    if functors::windshield_crack(mem.u32(this + LEVEL) as i32, a, b, mem.u32(at)) {
        mem.set_u32(at, 0);
        return 3;
    }
    0
}

/// `CCarDamageHandler::Dmg9A0` (0x4ec9a0) (name ours): the brake circuit's flag +0x3a98 (`NRepair::CBrakeCircuitDamage`)
/// clears.
pub fn fail_brake_circuit<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    if let Some(pass) = functors::clear_flag(a, b, mem.u32(this + 0x3A98), 0xD, args[3]) {
        mem.set_u32(this + 0x3A98, 0);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::Dmg7B0` (0x4ec7b0) (name ours): differential `i`'s flag (+0x3a1c + 8 i, for i below 3; the word
/// `NRepair::CDifferentialDamage` tests) clears.
pub fn fail_differential<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    let words = std::array::from_fn(|k| mem.u32(this + 0x3A1C + 8 * k as u32));
    if let Some(pass) = functors::differential(a, b, &words, args[3]) {
        mem.set_u32(this + 0x3A1C + 8 * args[3], 0);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::DmgAA0` (0x4ecaa0) (name ours): hinged body `i`'s second word (+0x3d88 + 0xc i,
/// `NRepair::CHingedBodyDamage`) clears while its lock word is clear.
pub fn break_hinged_body<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    let i = args[3];
    let at = indexed(this, 0x3D88, 0xC, i);
    let first = mem.u32(indexed(this, 0x3D84, 0xC, i));
    if let Some(pass) = functors::hinged_body(a, b, first, mem.u32(at), i) {
        mem.set_u32(at, 0);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::DmgB20` (0x4ecb20) (name ours): hinged body `i`'s lock word (+0x3d84 + 0xc i,
/// `NRepair::CHingedBodyLockDamage`) clears, on the speed.
pub fn break_hinged_lock<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    let i = args[3];
    let at = indexed(this, 0x3D84, 0xC, i);
    let threshold = mem.f32(this + 0x3DEC);
    if let Some(pass) = functors::hinged_lock(threshold, a, b, mem.u32(at), mem.u32(this + LEVEL) as i32, i) {
        mem.set_u32(at, 0);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::Dmg890` (0x4ec890) (name ours): the oil pressure word +0x3b08 (`NRepair::COilPumpDamage`) falls.
pub fn drain_oil_pressure<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, c) = float_args(args);
    let word = mem.f32(this + 0x3B08);
    if let Some(pass) = functors::drain(mem.u32(this + LEVEL) as i32, a, b, c, word, args[3]) {
        mem.set_f32(this + 0x3B08, pass.write);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::Dmg930` (0x4ec930) (name ours): the water pump's flag +0x3af4 (`NRepair::CWaterPumpDamage`) clears
/// at level 2 or more.
pub fn fail_water_pump<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    let flag = mem.u32(this + 0x3AF4);
    if let Some(pass) = functors::clear_flag_level2(mem.u32(this + LEVEL) as i32, a, b, flag, 0xF, args[3]) {
        mem.set_u32(this + 0x3AF4, 0);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::Dmg820` (0x4ec820) (name ours): the starter's flag +0x3a94 (`NRepair::CStarterDamage`) clears at
/// level 2 or more.
pub fn fail_starter<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    let flag = mem.u32(this + 0x3A94);
    if let Some(pass) = functors::clear_flag_level2(mem.u32(this + LEVEL) as i32, a, b, flag, 0xB, args[3]) {
        mem.set_u32(this + 0x3A94, 0);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::DmgCEB0` (0x4eceb0) (name ours): the clutch word +0x3a9c (`NRepair::CClutchDamage`; its repair
/// sets 1.0) caps at 0.3.
pub fn cap_clutch<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    let word = mem.f32(this + 0x3A9C);
    if let Some(pass) = functors::cap_03(mem.u32(this + LEVEL) as i32, a, b, word, args[3]) {
        mem.set_f32(this + 0x3A9C, pass.write);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::DmgBB0` (0x4ecbb0) (name ours): lamp `i` of light kind 2 (its works and glass pair, +0x3b60 + 8 i
/// in the light block at +0x3b24) clears, and the kind's flag +0x3b2c is set; returns 1 on a pass.
pub fn break_lamps_kind_2<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    break_lamps(mem, this, args, 0x3B60, 0x3B2C, 0x13)
}

/// `CCarDamageHandler::DmgCC30` (0x4ecc30) (name ours): lamp `i` of light kind 1 (+0x3b40 + 8 i) clears, and the kind's
/// flag +0x3b28 is set; returns 1 on a pass.
pub fn break_lamps_kind_1<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    break_lamps(mem, this, args, 0x3B40, 0x3B28, 0x14)
}

/// `CCarDamageHandler::DmgCCB0` (0x4eccb0) (name ours): lamp `i` of light kind 4 (+0x3ba0 + 8 i) clears, and the kind's
/// flag +0x3b30 is set; returns 2 on a pass.
pub fn break_lamps_kind_4<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    break_lamps_with(mem, this, args, 0x3BA0, 0x3B30, functors::lamps_kind_4, 2)
}

/// `CCarDamageHandler::DmgCD30` (0x4ecd30) (name ours): lamp `i` of light kind 3 (+0x3b80 + 8 i) clears, and the kind's
/// flag +0x3b3c is set; returns 2 on a pass.
pub fn break_lamps_kind_3<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    break_lamps_with(mem, this, args, 0x3B80, 0x3B3C, functors::lamps_kind_3, 2)
}

/// `CCarDamageHandler::DmgCDB0` (0x4ecdb0) (name ours): lamp `i` of light kind 5 (+0x3bc0 + 8 i) clears, and the kind's
/// flag +0x3b34 is set; returns 2 on a pass.
pub fn break_lamps_kind_5<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    break_lamps_with(mem, this, args, 0x3BC0, 0x3B34, functors::lamps_kind_5, 2)
}

/// `CCarDamageHandler::DmgCE30` (0x4ece30) (name ours): lamp `i` of light kind 6 (+0x3be0 + 8 i) clears, and the kind's
/// flag +0x3b38 is set; returns 1 on a pass.
pub fn break_lamps_kind_6<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    break_lamps_with(mem, this, args, 0x3BE0, 0x3B38, functors::lamps_kind_6, 1)
}

/// The lamp functors: both words of lamp `i`'s pair at `base + 8 i` clear, the kind's flag at `flag` is set, and the asm
/// returns 1.
fn break_lamps<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4], base: u32, flag: u32, kind: u32) -> u32 {
    let (a, b, _) = float_args(args);
    let i = args[3];
    let (first_at, second_at) = (indexed(this, base, 8, i), indexed(this, base + 4, 8, i));
    let (first, second) = (mem.u32(first_at), mem.u32(second_at));
    let Some(pass) = functors::clear_pair(a, b, first, second, kind, i) else {
        return 0;
    };
    mem.set_u32(first_at, 0);
    mem.set_u32(second_at, 0);
    mem.set_u32(this + flag, 1);
    ring_push(mem, this, pass.event);
    1
}

/// The lamp functors with their own pure pass rule and return.
fn break_lamps_with<S: CarStore>(
    mem: &mut S,
    this: u32,
    args: [u32; 4],
    base: u32,
    flag: u32,
    pass: fn(f32, f32, u32, u32, u32) -> Option<functors::Pass<()>>,
    result: u32,
) -> u32 {
    let (a, b, _) = float_args(args);
    let i = args[3];
    let (first_at, second_at) = (indexed(this, base, 8, i), indexed(this, base + 4, 8, i));
    let (first, second) = (mem.u32(first_at), mem.u32(second_at));
    let Some(event) = pass(a, b, first, second, i) else {
        return 0;
    };
    mem.set_u32(first_at, 0);
    mem.set_u32(second_at, 0);
    mem.set_u32(this + flag, 1);
    ring_push(mem, this, event.event);
    result
}

/// `CCarDamageHandler::DmgD0F0` (0x4ed0f0) (name ours): the hydraulics' flag +0x3aa8 (`NRepair::CHydraulicsDamage`)
/// clears; returns 5 on a pass.
pub fn fail_hydraulics<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    if let Some(pass) = functors::hydraulics(a, b, mem.u32(this + 0x3AA8), args[3]) {
        mem.set_u32(this + 0x3AA8, 0);
        ring_push(mem, this, pass.event);
        return 5;
    }
    0
}

/// `CCarDamageHandler::DmgD160` (0x4ed160) (name ours): from signed level 2, the oil cooler's leak word +0x3b0c
/// (`NRepair::COilCoolerDamage`) grows, capped at 1.
pub fn leak_oil_cooler<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, c) = float_args(args);
    let level = mem.u32(this + LEVEL) as i32;
    let word = mem.f32(this + 0x3B0C);
    if let Some(pass) = functors::oil_cooler_leak(level, a, b, c, word, args[3]) {
        mem.set_f32(this + 0x3B0C, pass.write);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::DmgD020` (0x4ed020) (name ours): the gearbox factor +0x3aa0 (`NRepair::CGearboxDamage` scales each
/// gear's word by it) falls, and the flag +0x3a88 is set; returns 5 on a pass.
pub fn wear_gearbox<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, c) = float_args(args);
    let word = mem.f32(this + 0x3AA0);
    let Some(pass) = functors::drop_to_floor(mem.u32(this + LEVEL) as i32, a, b, c, word, args[3]) else {
        return 0;
    };
    mem.set_u32(this + 0x3A88, 1);
    mem.set_f32(this + 0x3AA0, pass.write);
    ring_push(mem, this, pass.event);
    5
}

/// `CCarDamageHandler::DmgD200` (0x4ed200) (name ours): the mounted body's state word (+0x3db4 + 4 i,
/// `NRepair::CMountedBodyDamage`) moves to 1 or 2 on the speed.
pub fn set_body_state<S: CarStore>(mem: &mut S, this: u32, args: [u32; 4]) -> u32 {
    let (a, b, _) = float_args(args);
    let i = args[3];
    let at = indexed(this, 0x3DB4, 4, i);
    let threshold = mem.f32(this + 0x3DEC);
    if let Some(pass) = functors::mounted_body_state(threshold, a, b, mem.u32(at), i) {
        mem.set_u32(at, pass.write);
        ring_push(mem, this, pass.event);
    }
    0
}

/// `CCarDamageHandler::DmgD300` (0x4ed300) (name ours): ignores the handler and stack words and returns zero.
pub fn always_zero<S: CarStore>(_mem: &mut S, _this: u32, _args: [u32; 4]) -> u32 {
    functors::zero()
}

/// `NPhysics::E35_Zero2F0` (0x4ed2f0): ignores the handler and stack words and returns zero.
pub fn second_zero<S: CarStore>(_mem: &mut S, _this: u32, _args: [u32; 4]) -> u32 {
    functors::second_zero()
}
