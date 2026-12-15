//! The time keeper's and the time card's words in the image (`src/rbr/RBR_E21.h`; the offsets are the asm's
//! of `Record` (0x4a0540), `Update` (0x4a0320) and `Check` (0x4a0450)). The card is read into `rbr_gameplay::timing`'s
//! typed value and the words the port produced are written back.

use crate::mem::Mem;
use rbr_formats::markers::MAX_SPLITS;
use rbr_gameplay::timing::{Checkpoint, CheckpointKind, TimeCard, TimeKeeper};

/// The application root (`g_1659b70`): its +0x20 is the state (the clock is the double at its +0x20, the step counter at
/// its +0x18), its +0x24 the physics definition (`MaxTimeStep` at +0x1608c).
/// The definition's +0x160f4 word and the root's own +0x38 hold the scratch flush bit (`CSolid::E43Vf74`).
pub const APP: u32 = 0x1659b70;

/// The keeper: the card pointer at +4, the sampled distance (`m_f8`) at +8 and the still count (`m_i0c`) at +0xc.
const CARD: u32 = 0x4;
const SAMPLED: u32 = 0x8;
const STILL: u32 = 0xc;

/// The card: the start and finish distances (`m_f30`, `m_f48`), the split count (+0x10) and passed count (+0x14), `cur`
/// and `last` (`m_f1c`), `flag20`, the hold (`i24`), the origin (`d38`) and its flag (`flag40`), the finish time (`d50`)
/// and its flag (`flag58`). The splits are 0x18-byte entries from +0x60: distance (+0), time (+8) and its set flag (+0x10).
const START: u32 = 0x30;
const FINISH: u32 = 0x48;
const COUNT: u32 = 0x10;
const PASSED: u32 = 0x14;
const CUR: u32 = 0x18;
const LAST: u32 = 0x1c;
const FLAG20: u32 = 0x20;
const HOLD: u32 = 0x24;
const ORIGIN: u32 = 0x38;
const STARTED: u32 = 0x40;
const FINISH_TIME: u32 = 0x50;
const FINISHED: u32 = 0x58;
const ENTRIES: u32 = 0x60;
const ENTRY: u32 = 0x18;
const ENTRY_TIME: u32 = 0x8;
const ENTRY_SET: u32 = 0x10;

/// The `CSigCheckPointTime` payload's `[0, kind, time, index, fired]` words: the kind is 1 for the start, 2 for a split
/// (the index in word 3), 3 for the finish. `Record` and `Check` build it so.
pub fn payload(cp: &Checkpoint) -> [u32; 5] {
    let (kind, index) = match cp.kind {
        CheckpointKind::Start => (1, 0),
        CheckpointKind::Split(n) => (2, n as u32),
        CheckpointKind::Finish => (3, 0),
    };
    [0, kind, cp.time.to_bits(), index, u32::from(cp.fired)]
}

/// The card pointer of the keeper at `keeper`.
pub fn card(mem: &Mem, keeper: u32) -> u32 {
    mem.u32(keeper + CARD)
}

/// The keeper at `keeper`, as the typed port reads it.
pub fn load_keeper(mem: &Mem, keeper: u32) -> TimeKeeper {
    TimeKeeper {
        card: load_card(mem, card(mem, keeper)),
        sampled: mem.f32(keeper + SAMPLED),
        still: mem.u32(keeper + STILL),
    }
}

/// `Update`'s writes: the sampled distance and the still count.
pub fn store_sampling(mem: &mut Mem, keeper: u32, value: &TimeKeeper) {
    mem.set_f32(keeper + SAMPLED, value.sampled);
    mem.set_u32(keeper + STILL, value.still);
}

/// The card at `card`, as the typed port reads it. A split is passed when its set flag is nonzero.
pub fn load_card(mem: &Mem, card: u32) -> TimeCard {
    let count = mem.u32(card + COUNT);
    let entry = |i: u32| card + ENTRIES + ENTRY * i;
    let mut value = (0..count).fold(TimeCard::default(), |c, i| c.push(mem.f32(entry(i))));
    for i in (0..count).filter(|&i| mem.u32(entry(i) + ENTRY_SET) != 0) {
        value = value.append(i as usize, f64_at(mem, entry(i) + ENTRY_TIME));
    }
    value.start = mem.f32(card + START);
    value.finish = mem.f32(card + FINISH);
    value.passed = mem.u32(card + PASSED) as usize;
    value.cur = mem.f32(card + CUR);
    value.last = mem.f32(card + LAST);
    value.started = mem.u32(card + STARTED) != 0;
    value.origin = f64_at(mem, card + ORIGIN);
    value.finish_time = (mem.u32(card + FINISHED) != 0).then(|| f64_at(mem, card + FINISH_TIME));
    value.hold = mem.u32(card + HOLD) as i32;
    value
}

/// The words the port can change, written with the value it produced (an unchanged word is written as it is). The
/// finish time and the splits' times are written only once they are set.
pub fn store_card(mem: &mut Mem, card: u32, value: &TimeCard) {
    mem.set_u32(card + PASSED, value.passed as u32);
    mem.set_f32(card + CUR, value.cur);
    mem.set_f32(card + LAST, value.last);
    mem.set_u32(card + STARTED, u32::from(value.started));
    set_f64(mem, card + ORIGIN, value.origin);
    if let Some(t) = value.finish_time {
        mem.set_u32(card + FINISHED, 1);
        set_f64(mem, card + FINISH_TIME, t);
    }
    for (i, split) in value.splits().iter().enumerate() {
        if let Some(t) = split.time {
            let entry = card + ENTRIES + ENTRY * i as u32;
            mem.set_u32(entry + ENTRY_SET, 1);
            set_f64(mem, entry + ENTRY_TIME, t);
        }
    }
}

/// The keeper's and the card's vtables, and the card's two constructor arguments (+8, +0xc; `Init` passes 0) and its
/// second time (`m_d28`, the constructor's 12 hours like the origin).
const KEEPER_VTABLE: u32 = 0x0073_0b60;
const CARD_VTABLE: u32 = 0x0073_0b54;
const ARGS: u32 = 0x8;
const D28: u32 = 0x28;

/// A new keeper at `keeper` with its card at `card`, holding `value`: what `CTimeKeeper::Init` (0x4a0150) and the card's
/// constructor (0x49ff80, every entry cleared) write, then the timing load's keys (`Load` 0x4a01f0, which
/// `TimeKeeper::load` models: the count, the start, the finish and the splits' distances) and the words `store_card`
/// writes. The constructor leaves `flag20` and the padding words (+4, +0x34, +0x44, +0x4c, +0x5c, each entry's +4 and
/// +0x14) as they are.
pub fn store_new(mem: &mut Mem, keeper: u32, card: u32, value: &TimeKeeper) {
    mem.set_u32(keeper, KEEPER_VTABLE);
    mem.set_u32(keeper + CARD, card);
    store_sampling(mem, keeper, value);
    let new = TimeCard::default();
    mem.set_u32(card, CARD_VTABLE);
    mem.set_u32(card + ARGS, 0);
    mem.set_u32(card + ARGS + 4, 0);
    set_f64(mem, card + D28, new.origin);
    mem.set_u32(card + FINISHED, 0);
    set_f64(mem, card + FINISH_TIME, 0.0);
    mem.set_u32(card + HOLD, value.card.hold as u32);
    let splits = value.card.splits();
    mem.set_u32(card + COUNT, splits.len() as u32);
    for i in 0..MAX_SPLITS {
        let entry = card + ENTRIES + ENTRY * i as u32;
        mem.set_f32(entry, splits.get(i).map_or(0.0, |s| s.distance));
        set_f64(mem, entry + ENTRY_TIME, 0.0);
        mem.set_u32(entry + ENTRY_SET, 0);
    }
    mem.set_f32(card + START, value.card.start);
    mem.set_f32(card + FINISH, value.card.finish);
    store_card(mem, card, &value.card);
}

/// `Check`'s start writes `flag20` with `started` (the port does not keep it; nothing else reads it).
pub fn set_flag20(mem: &mut Mem, card: u32) {
    mem.set_u32(card + FLAG20, 1);
}

/// The physics definition's `MaxTimeStep`, the step `Check` divides by.
pub fn max_time_step(mem: &Mem) -> f32 {
    mem.f32(mem.u32(mem.u32(APP) + 0x24) + 0x1608c)
}

/// The state (`CState`), the application root's +0x20: its step counter (+0x18, the physics core's
/// `slot::step_counter`) is the value `Update` takes mod 100.
pub fn state(mem: &Mem) -> u32 {
    mem.u32(mem.u32(APP) + 0x20)
}

/// The double at `at` (two words, low first).
pub fn f64_at(mem: &Mem, at: u32) -> f64 {
    f64::from_bits(u64::from(mem.u32(at)) | u64::from(mem.u32(at + 4)) << 32)
}

/// Writes the double `value` at `at`.
fn set_f64(mem: &mut Mem, at: u32, value: f64) {
    let bits = value.to_bits();
    mem.set_u32(at, bits as u32);
    mem.set_u32(at + 4, (bits >> 32) as u32);
}

crate::object! {
    /// The time card's held words (`CTimeCard`): the counters and flags the step reads and writes, the
    /// origin and finish doubles and the split entries (distance, time, set flag). The vtable, the
    /// constructor arguments, the second time (+0x28) and the padding words stay on the image.
    pub struct TimeCardObj, size 0x1e0 {
        count @ 0x10: u32,
        passed @ 0x14: u32,
        cur @ 0x18: f32,
        last @ 0x1c: f32,
        flag20 @ 0x20: u32,
        hold @ 0x24: u32,
        start @ 0x30: f32,
        origin @ 0x38: f64,
        started @ 0x40: u32,
        finish @ 0x48: f32,
        finish_time @ 0x50: f64,
        finished @ 0x58: u32,
        split_0_distance @ 0x60: f32,
        split_0_time @ 0x68: f64,
        split_0_set @ 0x70: u32,
        split_1_distance @ 0x78: f32,
        split_1_time @ 0x80: f64,
        split_1_set @ 0x88: u32,
        split_2_distance @ 0x90: f32,
        split_2_time @ 0x98: f64,
        split_2_set @ 0xa0: u32,
        split_3_distance @ 0xa8: f32,
        split_3_time @ 0xb0: f64,
        split_3_set @ 0xb8: u32,
        split_4_distance @ 0xc0: f32,
        split_4_time @ 0xc8: f64,
        split_4_set @ 0xd0: u32,
        split_5_distance @ 0xd8: f32,
        split_5_time @ 0xe0: f64,
        split_5_set @ 0xe8: u32,
        split_6_distance @ 0xf0: f32,
        split_6_time @ 0xf8: f64,
        split_6_set @ 0x100: u32,
        split_7_distance @ 0x108: f32,
        split_7_time @ 0x110: f64,
        split_7_set @ 0x118: u32,
        split_8_distance @ 0x120: f32,
        split_8_time @ 0x128: f64,
        split_8_set @ 0x130: u32,
        split_9_distance @ 0x138: f32,
        split_9_time @ 0x140: f64,
        split_9_set @ 0x148: u32,
        split_10_distance @ 0x150: f32,
        split_10_time @ 0x158: f64,
        split_10_set @ 0x160: u32,
        split_11_distance @ 0x168: f32,
        split_11_time @ 0x170: f64,
        split_11_set @ 0x178: u32,
        split_12_distance @ 0x180: f32,
        split_12_time @ 0x188: f64,
        split_12_set @ 0x190: u32,
        split_13_distance @ 0x198: f32,
        split_13_time @ 0x1a0: f64,
        split_13_set @ 0x1a8: u32,
        split_14_distance @ 0x1b0: f32,
        split_14_time @ 0x1b8: f64,
        split_14_set @ 0x1c0: u32,
        split_15_distance @ 0x1c8: f32,
        split_15_time @ 0x1d0: f64,
        split_15_set @ 0x1d8: u32,
    }
}

crate::object! {
    /// The time keeper's held words: the card pointer, the sampled distance and the still count (its
    /// vtable stays on the image).
    pub struct TimeKeeperObj, size 0x10 {
        card_ptr @ 0x4: u32,
        sampled @ 0x8: f32,
        still @ 0xc: u32,
    }
}

/// The keeper and its card in typed storage, lifted from the image once after the stage load builds
/// them (`CTimeKeeper::Init`): a step reads and writes them here only, never the image's copies.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeKeeperOwn {
    pub keeper_at: u32,
    pub card_at: u32,
    keeper: std::cell::RefCell<TimeKeeperObj>,
    card: std::cell::RefCell<TimeCardObj>,
}

impl TimeKeeperOwn {
    /// The keeper at the application root's +0x40 and its card, lifted where the image has them.
    pub fn lift(mem: &Mem) -> Option<Self> {
        use crate::store::Object;
        let word = |at: u32| mem.try_read(at, 4).map(|w| u32::from_le_bytes(w.try_into().expect("a word")));
        // The keeper's address: the application root's +0x40 word (the physics object's).
        let keeper_at = word(word(APP)? + 0x40)?;
        if keeper_at == 0 {
            return None;
        }
        let card_at = word(keeper_at + CARD)?;
        if card_at == 0 || mem.try_read(card_at, (ENTRIES + 16 * ENTRY) as usize).is_none() {
            return None;
        }
        Some(Self {
            keeper_at,
            card_at,
            keeper: std::cell::RefCell::new(TimeKeeperObj::lift(mem, keeper_at)),
            card: std::cell::RefCell::new(TimeCardObj::lift(mem, card_at)),
        })
    }

    /// Every owned word at its image address.
    pub fn owned(&self) -> Vec<(std::ops::Range<u32>, String)> {
        use crate::store::Object;
        let mut out: Vec<(std::ops::Range<u32>, String)> = TimeKeeperObj::FIELDS
            .iter()
            .map(|f| (self.keeper_at + f.at..self.keeper_at + f.at + f.len, format!("time keeper {}", f.name)))
            .collect();
        out.extend(
            TimeCardObj::FIELDS
                .iter()
                .map(|f| (self.card_at + f.at..self.card_at + f.at + f.len, format!("time card {}", f.name))),
        );
        out
    }

    /// Writes the held words back to the image (the boot image and explicit captures only).
    pub fn lower(&self, mem: &mut Mem) {
        use crate::store::Object;
        self.keeper.borrow().lower(mem, self.keeper_at);
        self.card.borrow().lower(mem, self.card_at);
    }

    /// The card as the typed port reads it (the typed fields, [`load_card`]'s twin).
    pub fn load_card(&self) -> TimeCard {
        let s = self.card.borrow();
        let distance = |i: usize| match i {
            0 => s.split_0_distance,
            1 => s.split_1_distance,
            2 => s.split_2_distance,
            3 => s.split_3_distance,
            4 => s.split_4_distance,
            5 => s.split_5_distance,
            6 => s.split_6_distance,
            7 => s.split_7_distance,
            8 => s.split_8_distance,
            9 => s.split_9_distance,
            10 => s.split_10_distance,
            11 => s.split_11_distance,
            12 => s.split_12_distance,
            13 => s.split_13_distance,
            14 => s.split_14_distance,
            15 => s.split_15_distance,
            _ => 0.0,
        };
        let time = |i: usize| match i {
            0 => s.split_0_time,
            1 => s.split_1_time,
            2 => s.split_2_time,
            3 => s.split_3_time,
            4 => s.split_4_time,
            5 => s.split_5_time,
            6 => s.split_6_time,
            7 => s.split_7_time,
            8 => s.split_8_time,
            9 => s.split_9_time,
            10 => s.split_10_time,
            11 => s.split_11_time,
            12 => s.split_12_time,
            13 => s.split_13_time,
            14 => s.split_14_time,
            15 => s.split_15_time,
            _ => 0.0,
        };
        let is_set = |i: usize| match i {
            0 => s.split_0_set,
            1 => s.split_1_set,
            2 => s.split_2_set,
            3 => s.split_3_set,
            4 => s.split_4_set,
            5 => s.split_5_set,
            6 => s.split_6_set,
            7 => s.split_7_set,
            8 => s.split_8_set,
            9 => s.split_9_set,
            10 => s.split_10_set,
            11 => s.split_11_set,
            12 => s.split_12_set,
            13 => s.split_13_set,
            14 => s.split_14_set,
            15 => s.split_15_set,
            _ => 0,
        };
        let mut value = (0..s.count).fold(TimeCard::default(), |c, i| c.push(distance(i as usize)));
        for i in (0..s.count).filter(|&i| is_set(i as usize) != 0) {
            value = value.append(i as usize, time(i as usize));
        }
        value.start = s.start;
        value.finish = s.finish;
        value.passed = s.passed as usize;
        value.cur = s.cur;
        value.last = s.last;
        value.started = s.started != 0;
        value.origin = s.origin;
        value.finish_time = (s.finished != 0).then_some(s.finish_time);
        value.hold = s.hold as i32;
        value
    }

    /// The words the port can change, into the typed fields ([`store_card`]'s twin).
    pub fn store_card(&self, value: &TimeCard) {
        let mut s = self.card.borrow_mut();
        s.passed = value.passed as u32;
        s.cur = value.cur;
        s.last = value.last;
        s.started = u32::from(value.started);
        s.origin = value.origin;
        if let Some(t) = value.finish_time {
            s.finished = 1;
            s.finish_time = t;
        }
        for (i, split) in value.splits().iter().enumerate() {
            if let Some(t) = split.time {
                match i {
                    0 => s.split_0_time = t,
                    1 => s.split_1_time = t,
                    2 => s.split_2_time = t,
                    3 => s.split_3_time = t,
                    4 => s.split_4_time = t,
                    5 => s.split_5_time = t,
                    6 => s.split_6_time = t,
                    7 => s.split_7_time = t,
                    8 => s.split_8_time = t,
                    9 => s.split_9_time = t,
                    10 => s.split_10_time = t,
                    11 => s.split_11_time = t,
                    12 => s.split_12_time = t,
                    13 => s.split_13_time = t,
                    14 => s.split_14_time = t,
                    15 => s.split_15_time = t,
                    _ => {}
                }
                match i {
                    0 => s.split_0_set = 1,
                    1 => s.split_1_set = 1,
                    2 => s.split_2_set = 1,
                    3 => s.split_3_set = 1,
                    4 => s.split_4_set = 1,
                    5 => s.split_5_set = 1,
                    6 => s.split_6_set = 1,
                    7 => s.split_7_set = 1,
                    8 => s.split_8_set = 1,
                    9 => s.split_9_set = 1,
                    10 => s.split_10_set = 1,
                    11 => s.split_11_set = 1,
                    12 => s.split_12_set = 1,
                    13 => s.split_13_set = 1,
                    14 => s.split_14_set = 1,
                    15 => s.split_15_set = 1,
                    _ => {}
                }
            }
        }
    }

    /// `Check`'s start write ([`set_flag20`]'s twin).
    pub fn set_flag20(&self) {
        self.card.borrow_mut().flag20 = 1;
    }

    /// The keeper as the typed port reads it.
    pub fn load_keeper(&self) -> TimeKeeper {
        let keeper = self.keeper.borrow();
        TimeKeeper { card: self.load_card(), sampled: keeper.sampled, still: keeper.still }
    }

    /// `Update`'s writes ([`store_sampling`]'s twin).
    pub fn store_sampling(&self, value: &TimeKeeper) {
        let mut keeper = self.keeper.borrow_mut();
        keeper.sampled = value.sampled;
        keeper.still = value.still;
    }

    /// The origin double and the finish time where set (the words `time_keeper_diff` reads).
    pub fn card_words(&self) -> (f64, Option<f64>) {
        let s = self.card.borrow();
        (s.origin, (s.finished != 0).then_some(s.finish_time))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card at `at` with a start at 100 m, a finish at 400 m, splits at 200 and 300 m, the first passed at t = 2.
    fn card_at(mem: &mut Mem, at: u32) {
        mem.map(at, &[0; ENTRIES as usize + 2 * ENTRY as usize]);
        mem.set_f32(at + START, 100.0);
        mem.set_f32(at + FINISH, 400.0);
        mem.set_u32(at + COUNT, 2);
        mem.set_u32(at + PASSED, 1);
        mem.set_u32(at + STARTED, 1);
        set_f64(mem, at + ORIGIN, 10.0);
        mem.set_u32(at + ENTRIES, 200f32.to_bits());
        mem.set_u32(at + ENTRIES + ENTRY, 300f32.to_bits());
        mem.set_u32(at + ENTRIES + ENTRY_SET, 1);
        set_f64(mem, at + ENTRIES + ENTRY_TIME, 2.0);
    }

    #[test]
    fn load_then_store_writes_the_same_words() {
        let mut mem = Mem::new();
        card_at(&mut mem, 0x1000);
        let len = ENTRIES as usize + 2 * ENTRY as usize;
        let before = mem.read(0x1000, len);
        let value = load_card(&mem, 0x1000);
        assert_eq!(value.splits().len(), 2);
        assert_eq!(value.splits()[0].time, Some(2.0));
        assert_eq!(value.splits()[1].time, None);
        store_card(&mut mem, 0x1000, &value);
        assert_eq!(mem.read(0x1000, len), before);
    }

    #[test]
    fn the_typed_card_loads_and_stores_the_same_words() {
        let mut mem = Mem::new();
        card_at(&mut mem, 0x1000);
        mem.map(0x1000, &[0; ENTRIES as usize + 16 * ENTRY as usize]);
        // The keeper at 0x2000 with its card at 0x1000, the application root pointing at a keeper word.
        mem.map(0x2000, &[0; 0x10]);
        mem.set_u32(0x2004, 0x1000);
        mem.set_u32(APP, 0x3000);
        mem.set_u32(0x3040, 0x2000);
        let own = TimeKeeperOwn::lift(&mem).expect("the keeper lifts");
        assert_eq!(own.keeper_at, 0x2000);
        assert_eq!(own.card_at, 0x1000);
        let value = own.load_card();
        assert_eq!(value, load_card(&mem, 0x1000));
        own.store_card(&value);
        let len = ENTRIES as usize + 2 * ENTRY as usize;
        let before = mem.read(0x1000, len);
        let mut lowered = Mem::new();
        lowered.map(0x1000, &before);
        own.lower(&mut lowered);
        assert_eq!(lowered.read(0x1000, len), before);
    }

    #[test]
    fn the_payload_matches_record_and_check() {
        let cp = Checkpoint { kind: CheckpointKind::Split(1), time: 3.5, fired: false };
        assert_eq!(payload(&cp), [0, 2, 3.5f32.to_bits(), 1, 0]);
        let start = Checkpoint { kind: CheckpointKind::Start, time: -1.0, fired: true };
        assert_eq!(payload(&start), [0, 1, (-1.0f32).to_bits(), 0, 1]);
    }
}
