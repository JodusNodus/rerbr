//! The HUD's state over time, fed with each live answer's records: the pace-note symbol and its queue, the warning
//! lamps, the stand-still and car-problem messages and the false-start banner, and the car's damage ([`CarStatus`]).
//! Pure; a [`super::Hud`] draws what [`HudModel::view`] gives.
//!
//! Faithful (traced in the 1.02 exe):
//! - the pace-note queue of `E62GameMenu::M576580` (0x576580, the `CSigPaceNoteCallout` receiver), `HUD::Update`
//!   (0x578c30) and the HUD tick: 8 notes, each shown at least [`NOTE_SECONDS`], a 0.5 s fade in, and a fade out
//!   once the car is within [`NOTE_PASSED`] of the shown note; only the tags with a symbol (`E12_AllowTag`, 0x474b70);
//! - the lamps' table at 0x7d1900 (mode, lit and flashing thresholds) over the values the `CSigCarSensorData`
//!   receiver (0x573cc0) copies, flashing at 1 Hz;
//! - the message codes of the `CSigCarStandStill` (0x5735b0, counts above 5) and `CSigCarProblem` (0x573740)
//!   receivers, shown for [`MESSAGE_SECONDS`];
//! - "FALSE START" for [`FALSE_START_SECONDS`] after a jump start (`HUD::PollInput` 0x579430 sets +0x238 to 3);
//! - the rally's false-start warning (`FSWAR_1` to `FSWAR_3`, 0x573100): HUD +0x148 the count with this one and
//!   +0x14c [`WARNING_SECONDS`] after a jump start in a rally, the panel fading in its last 2 s;
//! - "WRONG WAY" (0x577590): the `CSigCarGeneralState` receiver's test (0x579590, `rbr_gameplay::driveline::wrong_way`)
//!   held for [`WRONG_WAY_WAIT`], then a fade in over [`WRONG_WAY_FADE`] (+0x154..+0x164, the tick 0x579df0); it goes at
//!   once when the test fails;
//! - the odometer and the distance to go (HUD +0x20 and +0x28, 0x5715b0: the driveline distance, and the finish key's
//!   distance less it and the start key's);
//! - the pace stack (`PN_STACK`, 0 to 8 here, 4 in the game, default 0) of `HUD::Update`: the symbol behind the car fading out over the
//!   first half of the way to the next, the next ones at 0.3 alpha, the first brightening to 0.5 and the last fading in
//!   (`pace_stack`);
//! - the HUD is not drawn while the rescue helicopter flies (`HUD::Update` returns, `CRescueHelicopter::IsActive`).
//!
//! The time base is the game's frame time: each live answer is one frame of one step ([`STEP_SECONDS`],
//! `rbr_render::live`). Ours: the fade of the messages.

use rbr_formats::strings::Strings;
use rbr_gameplay::car_damage::{self, level, CarriedDamage, Rules};
use rbr_lang::t;
use rbr_recording::car::{CarState, Launch, Tyre};
use rbr_recording::course::{Course, StackKey};
use rbr_recording::flow::{Flow, MessageBox};
use rbr_recording::laps::Laps;
use rbr_recording::pacenote::Callout;
use rbr_recording::school::School as SchoolRecord;
use rbr_recording::signals::Signals;
use rbr_recording::WHEELS;

use super::pace::{self, Symbol};
use super::school;

/// Frame time per live answer period, s (7 ms, `rbr_recording::live`).
pub const STEP_SECONDS: f32 = rbr_recording::STEP_SECONDS;
/// How long a queued note shows before the next one (HUD +0x1f4, 1.5 s).
pub const NOTE_SECONDS: f32 = 1.5;
/// The shown note fades once the car is this close to it, m (`HUD::Update`, 20.0).
pub const NOTE_PASSED: f32 = 20.0;
/// The fade's time, s (HUD +0x290, 0.5).
const FADE_SECONDS: f32 = 0.5;
/// Below this the faded note is dropped (0.01).
const NOTE_GONE: f32 = 0.01;
/// The queue's length (HUD +0x1b0, 8 notes).
const QUEUE: usize = 8;
/// How long a message shows after its signal (HUD +0x2d0, 4.0).
pub const MESSAGE_SECONDS: f32 = 4.0;
/// How long "FALSE START" shows (HUD +0x238, 3.0).
pub const FALSE_START_SECONDS: f32 = 3.0;
/// How long the rally's false-start warning shows (HUD +0x14c, 10.0), and the last part it fades in (2.0).
pub const WARNING_SECONDS: f32 = 10.0;
const WARNING_FADE: f32 = 2.0;
/// The wrong-way test holds this long before the banner fades in (+0x164 against 2.0), and the fade's length (3.0).
pub const WRONG_WAY_WAIT: f32 = 2.0;
pub const WRONG_WAY_FADE: f32 = 3.0;
/// The stack's alphas (`HUD::Update`: 0.3, the first's 0.2 more by the way to it, the passed one's 0.5 less).
const STACK_ALPHA: f32 = 0.3;
const STACK_FIRST: f32 = 0.2;
const STACK_PASSED: f32 = 0.5;
/// The pace card (ours, [`Card`]): its fade in at a call, its fade out from the car passing the note, how long a card
/// without a note distance stays, and how near the next note must follow the shown one for the "then" chip, m.
const CARD_FADE_IN: f32 = 0.25;
const CARD_FADE_OUT: f32 = 0.5;
const CARD_HOLD: f32 = 4.0;
pub const THEN_METRES: f32 = 120.0;
/// The most notes the stack shows. Ours: `PN_STACK`'s slider is 0 to 4; the column has room for 8 above the passed one.
pub const STACK_MAX: u8 = 8;

/// A pace note as the HUD shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub symbol: Symbol,
    /// The key's flag word (the co-driver's modifiers).
    pub flags: u32,
    /// The called distance to the next note, m (`E12_SeekD`, 0: none).
    pub called: f32,
    /// The key's driveline distance, m, when the record gives it.
    pub at: Option<f32>,
    /// The call links to the next one (a custom co-driver's `AND`, `INTO` or `ONTO` after it): the card's "then" chip
    /// shows that note however far it is.
    pub linked: bool,
}

/// The pace card: the call being driven to ([`HudView::card`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Card {
    pub note: Note,
    pub alpha: f32,
    /// The car's distance to the note, m (0 once passed); `None` when the record has no note distance.
    pub distance: Option<f32>,
    /// The next note, with the way between them, m: within [`THEN_METRES`], or at any distance when the call is linked.
    pub then: Option<(Symbol, f32)>,
    /// The call is linked to it.
    pub linked: bool,
}

/// The card's clock: the call's note, the time since, the starting alpha (a call
/// over a card still showing fades in from there) and the time since the car passed the note.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CardClock {
    note: Note,
    age: f32,
    start: f32,
    passed: f32,
}

impl CardClock {
    fn alpha(&self) -> f32 {
        let fade_in = self.start + (1.0 - self.start) * (self.age / CARD_FADE_IN).min(1.0);
        fade_in.min(1.0 - self.passed / CARD_FADE_OUT).clamp(0.0, 1.0)
    }
}

/// A custom co-driver's visible note for the pace stack: its distance and its symbol.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CustomKey {
    pub distance: f32,
    pub symbol: Symbol,
}

/// How a lamp reads its value (the table's mode word).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LampMode {
    /// Mode 1: lit above `lit`, flashing above `flash`.
    Above,
    /// Mode 0: lit below `lit`, flashing below `flash`.
    Below,
    /// Mode 2: lit when the value is 0.
    Zero,
}

/// One of the warning lamps.
#[derive(Debug, Clone, Copy)]
pub struct LampSpec {
    pub name: fn() -> &'static str,
    pub mode: LampMode,
    pub lit: f32,
    pub flash: f32,
}

/// The lamps 0 to 4 of the table at 0x7d1900 (lamp 5, at 999 over a constant 10000, never lights). The names follow
/// the sensor words; the engine's (its option block +0x58) is inferred.
pub const LAMPS: [LampSpec; 5] = [
    LampSpec { name: || t!("ingame.car.lamps.overheating"), mode: LampMode::Above, lit: 120.0, flash: 130.0 },
    LampSpec { name: || t!("ingame.car.lamps.brakes"), mode: LampMode::Below, lit: 0.8, flash: 0.5 },
    LampSpec { name: || t!("ingame.car.lamps.engine"), mode: LampMode::Below, lit: 0.8, flash: 0.2 },
    LampSpec { name: || t!("ingame.car.lamps.battery"), mode: LampMode::Below, lit: 10.0, flash: 8.0 },
    LampSpec { name: || t!("ingame.car.lamps.stalled"), mode: LampMode::Zero, lit: 0.0, flash: 0.0 },
];

/// A lamp's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lamp {
    Off,
    On,
    Flashing,
}

/// The lamp for `value` (the HUD tick's loop over the table).
pub fn lamp(spec: LampSpec, value: f32) -> Lamp {
    match spec.mode {
        LampMode::Above if value > spec.flash => Lamp::Flashing,
        LampMode::Above if value > spec.lit => Lamp::On,
        LampMode::Below if value < spec.flash => Lamp::Flashing,
        LampMode::Below if value < spec.lit => Lamp::On,
        LampMode::Zero if value == 0.0 => Lamp::On,
        _ => Lamp::Off,
    }
}

/// The lamps' values in [`LAMPS`] order.
pub fn lamp_values(car: &CarState) -> [f32; 5] {
    let engine = &car.engine;
    [engine.water(), car.brakes.working as f32, engine.health, car.battery, f32::from(u8::from(engine.runs))]
}

/// The body damage of the 64 zone values: the mean of the five worst of zones 1 to 31 but 19, the ones that dent a
/// car (`notes/renderer.md` "Damage visuals"), so one hard hit shows. Ours.
pub fn body_damage(zones: &[f32]) -> f32 {
    let mut dents: Vec<f32> = (1..32).filter(|&z| z != 19).filter_map(|z| zones.get(z).copied()).collect();
    dents.sort_by(|a, b| b.total_cmp(a));
    dents.truncate(5);
    if dents.is_empty() {
        return 0.0;
    }
    (dents.iter().sum::<f32>() / dents.len() as f32).clamp(0.0, 1.0)
}

/// The HUD's messages (HUD +0x138, 1 to 6), with the 1.02 English text (`bstrings.eng`). The original's "Press escape
/// to retire" lines are left out (the viewer has no retire key), and so is its stand-still prompt to call for
/// assistance (ours, 2026-10-27).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    Damaged,
    Wrecked,
    Stuck,
    StopFirst,
    HopelesslyStuck,
}

impl Message {
    pub fn text(self) -> &'static str {
        match self {
            Message::Damaged => t!("ingame.messages.damaged"),
            Message::Wrecked => t!("ingame.messages.wrecked"),
            Message::Stuck => t!("ingame.messages.stuck"),
            Message::StopFirst => t!("ingame.messages.stop_first"),
            Message::HopelesslyStuck => t!("ingame.messages.hopelessly_stuck"),
        }
    }
}

/// What a signal does to the message: shows one, clears it, or nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Show(Message),
    Clear,
    Keep,
}

/// `CSigCarStandStill`'s receiver (0x5735b0): above a count of 5, its kind picks the message; kind 0, the game's
/// prompt to call for assistance, shows none (ours).
pub fn stand_still(count: u32, kind: u32) -> Change {
    if count <= 5 {
        return Change::Keep;
    }
    match kind {
        1 => Change::Show(Message::Damaged),
        2 => Change::Show(Message::Wrecked),
        3 => Change::Show(Message::Stuck),
        4 => Change::Show(Message::HopelesslyStuck),
        _ => Change::Keep,
    }
}

/// `CSigCarProblem`'s receiver (0x573740).
pub fn car_problem(kind: u32) -> Change {
    match kind {
        0 => Change::Clear,
        1 | 2 => Change::Show(Message::Stuck),
        3 => Change::Show(Message::HopelesslyStuck),
        4 => Change::Show(Message::StopFirst),
        _ => Change::Keep,
    }
}

/// The note fade (HUD +0x284 start, +0x288 rate, +0x28c time, +0x290 length).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Fade {
    start: f32,
    rate: f32,
    time: f32,
    length: f32,
}

impl Fade {
    fn alpha(&self) -> f32 {
        self.start + self.rate * self.time
    }

    /// A new fade from the current alpha to `to` over [`FADE_SECONDS`].
    fn toward(self, to: f32) -> Fade {
        let start = self.alpha();
        Fade { start, rate: (to - start) / FADE_SECONDS, time: 0.0, length: FADE_SECONDS }
    }

    fn advance(mut self, dt: f32) -> Fade {
        self.time += dt;
        if self.time > self.length {
            self = Fade { start: self.start + self.length * self.rate, rate: 0.0, ..self };
        }
        self
    }
}

/// What the HUD shows now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HudView {
    /// The shown note and its alpha.
    pub note: Option<(Note, f32)>,
    /// The pace card: the latest call until just after the car passes its note.
    pub card: Option<Card>,
    /// The car's distance to the shown note, m.
    pub note_distance: Option<f32>,
    pub lamps: Option<[Lamp; 5]>,
    /// The flashing lamps' phase: lit or not.
    pub flash_on: bool,
    /// The message and its alpha.
    pub message: Option<(Message, f32)>,
    /// "FALSE START" and its alpha.
    pub false_start: Option<f32>,
    /// The car's progress from the start to the finish, 0 to 1, and the splits' (the HUD's hidden bar, 0x571e80).
    pub progress: Option<(f32, Vec<f32>)>,
    /// The turbo pressure, Pa, and the water temperature, degrees C (the digidash's).
    pub boost: Option<f32>,
    pub water: Option<f32>,
    /// The launch control state reported by the car, independent of the countdown.
    pub launch: Launch,
    /// The body damage, 0 to 1: the mean of the damage zones that dent a body (ours; the game's HUD shows none).
    pub body: Option<f32>,
    /// "WRONG WAY" and its alpha.
    pub wrong_way: Option<f32>,
    /// The rally's false-start warning: the count (1 to 3) and the panel's alpha.
    pub warning: Option<(u8, f32)>,
    /// The odometer (the driveline distance, m) and the distance to go, m.
    pub odometer: Option<(f32, Option<f32>)>,
    /// The start board's clock, s after midnight.
    pub start_clock: Option<f32>,
    /// The pace stack's notes, nearest first, each with its alpha; the passed one first when it still shows.
    pub stack: Vec<StackNote>,
    /// The rescue helicopter flies: the HUD is not drawn.
    pub helicopter: bool,
    /// The race's end page (`flow::EndPage::value`), once the race is over.
    pub end_page: Option<u32>,
    /// The race's message box that is up (the game waits for its accept).
    pub message_box: Option<MessageBox>,
    /// The full-screen red of the rally incident and black of the off-stage fade, as alphas (`flow::Tints`).
    pub red: Option<f32>,
    pub black: Option<f32>,
    /// A championship's next event is a service (page 0x18's text).
    pub service_next: bool,
    /// The rally-school lesson's screens (SCH1), on a school drive.
    pub school: Option<school::State>,
    /// Where the laps stand (LAP1), on a circuit session.
    pub laps: Option<Laps>,
    /// The car's damage by group (CDM1), for the car status.
    pub car: Option<CarStatus>,
    /// The car's rev limit and its upshift point in the gear, rpm, for the dial.
    pub rev_limit: Option<f32>,
    pub upshift: Option<f32>,
    /// Front left, front right, rear left, rear right.
    pub tyres: Option<[Tyre; WHEELS]>,
    /// Experimental Physical session with gauge pressures on the tyre card.
    pub pressure_trial: Option<rbr_recording::physics::PressureTrial>,
}

/// A note of the pace stack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StackNote {
    pub symbol: Symbol,
    pub alpha: f32,
    /// The car is past it.
    pub passed: bool,
    /// The way from the passed note to the next one the car has covered, 0 to 1 (1 without a passed note).
    pub fraction: f32,
}

/// `HUD::Update`'s pace stack over `keys` (CRS1's: the symbol key behind the car, when there is one, then the next
/// ones) at the car's distance `car`: the passed one while the car is in the first half of the way to the next (alpha
/// 0.5 less the fraction covered), then the next `count` (ours: the original's loop stops one short of `PN_STACK`, so
/// its setting 4 shows 3), the first at 0.3 + 0.2 of the fraction, the last of them at 0.3 times the fraction, the rest
/// at 0.3.
pub fn pace_stack(keys: &[StackKey], car: f32, count: u8) -> Vec<StackNote> {
    let keys: Vec<CustomKey> = keys
        .iter()
        .filter_map(|k| Some(CustomKey { distance: k.distance, symbol: pace::symbol(k.tag)?.with_flags(k.word1) }))
        .collect();
    custom_stack(&keys, car, count)
}

/// [`pace_stack`] over symbol keys (sorted by distance): the custom co-driver's visible notes, or CRS1's keys.
pub fn custom_stack(keys: &[CustomKey], car: f32, count: u8) -> Vec<StackNote> {
    let split = keys.iter().position(|k| k.distance >= car).unwrap_or(keys.len());
    let passed = split.checked_sub(1).map(|i| &keys[i]);
    let ahead = &keys[split..];
    let fraction = match (passed, ahead.first()) {
        (Some(p), Some(n)) if n.distance > p.distance => (car - p.distance) / (n.distance - p.distance),
        _ => 1.0,
    };
    let mut out = Vec::new();
    if count == 0 {
        return out;
    }
    if let Some(key) = passed.filter(|_| fraction < STACK_PASSED) {
        let alpha = STACK_PASSED - fraction;
        out.push(StackNote { symbol: key.symbol, alpha, passed: true, fraction });
    }
    let shown = usize::from(count.min(STACK_MAX));
    for (i, key) in ahead.iter().take(shown).enumerate() {
        let alpha = if i == 0 {
            fraction * STACK_FIRST + STACK_ALPHA
        } else if i + 1 == shown {
            fraction * STACK_ALPHA
        } else {
            STACK_ALPHA
        };
        out.push(StackNote { symbol: key.symbol, alpha, passed: false, fraction });
    }
    out
}

/// The odometer and the distance to go (0x5715b0): the driveline distance, and the finish key's distance less it and
/// the start key's (0 without a start key). Without a finish key the game takes the driveline's length; CRS1 has none,
/// so there is no distance to go then.
pub fn odometer(course: &Course) -> Option<(f32, Option<f32>)> {
    let distance = course.distance?;
    Some((distance, course.finish.map(|f| f - distance - course.start.unwrap_or(0.0))))
}

/// What one live answer tells the HUD.
#[derive(Debug, Clone, Copy, Default)]
pub struct News<'a> {
    pub car: Option<&'a CarState>,
    pub course: Option<&'a Course>,
    pub callouts: &'a [Callout],
    pub signals: Signals,
    /// The jump start was taken.
    pub jumped: bool,
    pub flow: Option<&'a Flow>,
}

/// The HUD's state.
#[derive(Debug, Clone, Default)]
pub struct HudModel {
    /// Newest first.
    queue: [Option<Note>; QUEUE],
    shown: usize,
    queue_timer: f32,
    fade: Fade,
    message: Option<(Message, f32)>,
    false_start: f32,
    jumped: bool,
    blink: f32,
    car: Option<CarState>,
    course: Option<Course>,
    /// The wrong-way wait (+0x164) and fade (+0x154 start, +0x158 rate, +0x15c time, +0x160 length).
    wrong_way_held: f32,
    wrong_way: Fade,
    /// The false-start warning's count (+0x148) and timer (+0x14c).
    warning: (u8, f32),
    helicopter: bool,
    end_page: Option<u32>,
    /// FLW1's state: the message box, the tints and what follows a championship stage.
    message_box: Option<MessageBox>,
    tints: (Option<f32>, Option<f32>),
    service_next: bool,
    /// The pace stack's size (`PN_STACK`).
    stack: u8,
    /// The rally-school lesson's state (SCH1) with its toast's time left, and the English table the failed
    /// end's reasons resolve through.
    school: Option<(school::State, f32)>,
    school_strings: Option<Strings>,
    /// The circuit session's laps (LAP1).
    laps: Option<Laps>,
    /// The custom co-driver's visible notes (`CustomKey`, sorted by distance): the pace stack follows these instead
    /// of CRS1's keys while set.
    custom: Option<Vec<CustomKey>>,
    /// The pace card's clock, set by each call.
    card: Option<CardClock>,
}

impl HudModel {
    /// A model whose pace stack shows `count` notes (`PN_STACK`, 0 to [`STACK_MAX`]; 0 hides it).
    pub fn with_stack(count: u8) -> HudModel {
        HudModel { stack: count.min(STACK_MAX), ..HudModel::default() }
    }

    /// A new model with the same options (a restart).
    pub fn fresh(&self) -> HudModel {
        let mut fresh = HudModel::with_stack(self.stack);
        fresh.custom = self.custom.clone();
        fresh.school_strings.clone_from(&self.school_strings);
        fresh
    }

    /// Follows the custom co-driver's visible notes instead of the stage's: the pace stack shows these, and its fired
    /// calls come through [`callout`](Self::callout).
    pub fn set_custom(&mut self, keys: Vec<CustomKey>) {
        self.custom = Some(keys);
    }

    /// The English table the failed school end's reasons resolve through (a school drive's viewer loads
    /// `bstrings.eng` once its first answer arrives).
    pub fn set_school_strings(&mut self, strings: Strings) {
        self.school_strings = Some(strings);
    }

    /// Takes one answer's `news`, then runs its `seconds` of the HUD's clock (several payload periods are one tick of
    /// their time, as the game's frame ticks the HUD once).
    pub fn answer(&mut self, seconds: f32, news: News) {
        if let Some(flow) = news.flow {
            // A frame the game does not run (after the end) says nothing of the helicopter, which the end page hides.
            self.helicopter = flow.helicopter_active || flow.helicopter_called;
            self.message_box = flow.message;
            self.tints = (flow.red, flow.black);
            if flow.ended {
                self.end_page = Some(flow.page);
                self.service_next = flow.service_next;
            }
        }
        for (k, callout) in news.callouts.iter().enumerate() {
            let Some(symbol) = pace::symbol(callout.tag).map(|s| s.with_flags(callout.word1)) else { continue };
            let at = news.course.and_then(|c| c.callouts.get(k).copied());
            self.callout(Note { symbol, flags: callout.word1, called: callout.seek_d, at, linked: false });
        }
        let Signals { still, problem, .. } = news.signals;
        for change in [still.map(|[c, k]| stand_still(c, k)), problem.map(car_problem)].into_iter().flatten() {
            match change {
                Change::Show(m) => self.message = Some((m, MESSAGE_SECONDS)),
                Change::Clear => self.message = None,
                Change::Keep => {}
            }
        }
        self.car = news.car.copied().or(self.car);
        if let Some(course) = news.course {
            self.course = Some(course.clone());
        }
        if news.jumped && !self.jumped {
            self.false_start = FALSE_START_SECONDS;
            if let Some(count) = news.course.map(|c| c.false_starts).filter(|&n| n > 0) {
                self.warning = (count, WARNING_SECONDS);
            }
        }
        self.wrong_way(news.course.is_some_and(|c| c.wrong_way), seconds);
        self.jumped = news.jumped;
        self.update();
        self.tick(seconds);
    }

    /// `M576580`: the note goes in front, the shown one moves back with the queue, and the fade restarts toward 1.
    pub fn callout(&mut self, note: Note) {
        self.queue.rotate_right(1);
        self.queue[0] = Some(note);
        self.shown += 1;
        if self.shown >= QUEUE {
            self.shown = QUEUE - 1;
            self.queue_timer = NOTE_SECONDS;
        }
        self.fade = self.fade.toward(1.0);
        let start = self.card.map_or(0.0, |c| c.alpha());
        self.card = Some(CardClock { note, age: 0.0, start, passed: 0.0 });
    }

    /// `HUD::Update`'s queue step: the next note after [`NOTE_SECONDS`], and the fade out near the newest one.
    fn update(&mut self) {
        if self.shown > 0 && self.queue_timer <= 0.0 {
            self.shown -= 1;
            self.queue_timer = NOTE_SECONDS;
        }
        if self.shown == 0 {
            let car = self.course.as_ref().and_then(|c| c.distance);
            if let (Some(Note { at: Some(at), .. }), Some(car)) = (self.queue[0], car) {
                if at - car <= NOTE_PASSED {
                    self.fade = self.fade.toward(0.0);
                }
            }
        }
    }

    /// The tick's wrong-way part (0x579df0): the fade runs; while the test holds, past [`WRONG_WAY_WAIT`] each
    /// finished fade restarts toward 1 over [`WRONG_WAY_FADE`]; once it fails the banner goes at once.
    fn wrong_way(&mut self, wrong: bool, dt: f32) {
        self.wrong_way = self.wrong_way.advance(dt);
        if !wrong {
            self.wrong_way_held = 0.0;
            if self.wrong_way.alpha() > NOTE_GONE {
                self.wrong_way = Fade::default();
            }
            return;
        }
        self.wrong_way_held += dt;
        if self.wrong_way_held > WRONG_WAY_WAIT && self.wrong_way.time >= self.wrong_way.length {
            let start = self.wrong_way.alpha();
            self.wrong_way = Fade { start, rate: (1.0 - start) / WRONG_WAY_FADE, time: 0.0, length: WRONG_WAY_FADE };
        }
    }

    /// The HUD tick: the fade, the dropped note, the timers and the lamps' blink.
    fn tick(&mut self, dt: f32) {
        self.warning.1 -= dt;
        if self.warning.1 < 0.001 {
            self.warning = (0, 0.0);
        }
        self.fade = self.fade.advance(dt);
        if self.fade.alpha() < NOTE_GONE {
            self.queue[0] = None;
        }
        let car = self.course.as_ref().and_then(|c| c.distance);
        self.card = self.card.and_then(|mut c| {
            c.age += dt;
            // The fade out runs from the car passing the note; a note without a distance holds [`CARD_HOLD`].
            let gone = match (c.note.at, car) {
                (Some(at), Some(car)) => car > at,
                _ => c.age > CARD_HOLD,
            };
            if gone {
                c.passed += dt;
            }
            (c.passed < CARD_FADE_OUT).then_some(c)
        });
        self.queue_timer -= dt;
        self.false_start = (self.false_start - dt).max(0.0);
        self.message = self.message.and_then(|(m, t)| (t > dt).then_some((m, t - dt)));
        self.blink += dt;
        if self.blink > 1.0 {
            self.blink = 0.0;
        }
    }

    pub fn view(&self) -> HudView {
        let note = self.queue[self.shown].map(|n| (n, self.fade.alpha().clamp(0.0, 1.0)));
        let (state, course) = (self.car.as_ref(), self.course.as_ref());
        let car = course.and_then(|c| c.distance);
        let progress = course.and_then(|c| {
            // A stage whose notes hold no start: from the driveline's own, as the odometer.
            let (start, finish, car) = (c.start.unwrap_or(0.0), c.finish?, car?);
            let length = finish - start;
            (length > 0.0).then(|| {
                let at = |x: f32| ((x - start) / length).clamp(0.0, 1.0);
                (at(car), c.splits.iter().map(|&s| at(s)).collect())
            })
        });
        HudView {
            note,
            card: self.card.map(|c| self.card_view(&c, car)),
            note_distance: note.and_then(|(n, _)| Some(n.at? - car?)),
            lamps: state.map(|car| {
                let values = lamp_values(car);
                std::array::from_fn(|i| lamp(LAMPS[i], values[i]))
            }),
            flash_on: self.blink >= 0.5,
            message: self.message.map(|(m, t)| (m, t.min(1.0))),
            false_start: (self.false_start > 0.0).then(|| (self.false_start * 0.5).min(1.0)),
            progress,
            boost: state.map(|car| car.engine.boost_pressure),
            water: state.map(|car| car.engine.water()),
            launch: state.map_or(Launch::Unreported, |car| car.launch),
            body: state.map(|car| body_damage(&car.dents)),
            wrong_way: Some(self.wrong_way.alpha()).filter(|a| *a != 0.0).map(|a| a.min(1.0)),
            warning: (self.warning.0 > 0)
                .then(|| (self.warning.0, (self.warning.1 / WARNING_FADE).min(1.0) * STACK_PASSED)),
            odometer: course.and_then(odometer),
            start_clock: course.and_then(|c| c.clock),
            stack: match (course, car) {
                (Some(course), Some(car)) => match &self.custom {
                    Some(keys) => custom_stack(keys, car, self.stack),
                    None => pace_stack(&course.stack, car, self.stack),
                },
                _ => Vec::new(),
            },
            helicopter: self.helicopter,
            end_page: self.end_page,
            message_box: self.message_box,
            red: self.tints.0,
            black: self.tints.1,
            service_next: self.service_next,
            school: self.school.as_ref().map(|(state, _)| state.clone()),
            laps: self.laps.clone(),
            // The live process's own records, set by the viewer.
            ..HudView::default()
        }
    }

    /// The card of `clock` with the car at `car`: its distance and the note that follows it.
    fn card_view(&self, clock: &CardClock, car: Option<f32>) -> Card {
        let at = clock.note.at;
        let distance = at.zip(car).map(|(at, car)| (at - car).max(0.0));
        let linked = clock.note.linked;
        let follows = |distance: f32, symbol: Symbol| {
            let gap = distance - at?;
            (gap > 1.0 && (gap <= THEN_METRES || linked)).then_some((symbol, gap))
        };
        let then = match (&self.custom, &self.course) {
            (Some(keys), _) => keys.iter().find_map(|k| follows(k.distance, k.symbol)),
            (None, Some(course)) => {
                course.stack.iter().find_map(|k| follows(k.distance, pace::symbol(k.tag)?.with_flags(k.word1)))
            }
            _ => None,
        };
        Card { note: clock.note, alpha: clock.alpha(), distance, then, linked: linked && then.is_some() }
    }

    /// Takes one answer's lap record (LAP1); `None` (no circuit session) clears the lap panel.
    pub fn set_laps(&mut self, record: Option<&Laps>) {
        self.laps = record.cloned();
    }

    /// Takes one answer's school record (SCH1) and runs `seconds` of the incident toast's clock: an incident code
    /// shows its toast for [`school::TOAST_SECONDS`]. `None` (no school drive) clears the lesson's screens.
    pub fn set_school(&mut self, seconds: f32, record: Option<&SchoolRecord>) {
        let Some(record) = record else {
            self.school = None;
            return;
        };
        let mut state = school::State::of(record);
        state.reasons = school::resolve(&record.reasons, self.school_strings.as_ref());
        let left = match school::Toast::of(record.incident) {
            Some(toast) => {
                state.toast = Some(toast);
                school::TOAST_SECONDS
            }
            None => match &self.school {
                Some((before, left)) if *left > seconds => {
                    state.toast = before.toast;
                    left - seconds
                }
                _ => 0.0,
            },
        };
        self.school = Some((state, left));
    }
}

/// A system's name, and the repair parts in it.
type System = (fn() -> &'static str, &'static [u32]);

/// The car's systems as the service park has them, each with its repair parts' physics ids (`repair.ini`): the radiator,
/// water and oil pumps, oil cooler and head gasket; the turbo, its hosing and the intercooler; the gearbox, its
/// actuator, the clutch and the three differentials; the starter, battery and electrics; the hydraulics, brake circuit
/// and the four calipers; the bodywork.
pub const SYSTEMS: [System; 6] = [
    (|| t!("ingame.car.systems.engine"), &[10, 11, 12, 13, 23]),
    (|| t!("ingame.car.systems.turbo"), &[20, 21, 22]),
    (|| t!("ingame.car.systems.gearbox"), &[30, 31, 32, 90, 91, 92]),
    (|| t!("ingame.car.systems.electrics"), &[33, 34, 36]),
    (|| t!("ingame.car.systems.brakes"), &[35, 37, 108, 128, 148, 168]),
    (|| t!("ingame.car.systems.bodywork"), &car_damage::BODYWORK),
];
/// [`SYSTEMS`]' bodywork.
pub const BODYWORK: usize = 5;
/// Each wheel's parts (id `101 + 20 * wheel + part`, wheels LF, RF, LB, RB): the damper, driveshaft, control arm,
/// steering rod or arm, top mount and hub; the wheel and the tyre.
const SUSPENSION: [u32; 6] = [0, 1, 2, 3, 9, 10];
const TYRE: [u32; 2] = [4, 5];
/// `D_FINE` to `D_LOST` (the service park's `damage_key`: the level, at most 4).
pub fn level_label(level: u8) -> &'static str {
    match level {
        0 => t!("ingame.car.levels.fine"),
        1 => t!("ingame.car.levels.light"),
        2 => t!("ingame.car.levels.medium"),
        3 => t!("ingame.car.levels.severe"),
        _ => t!("ingame.car.levels.lost"),
    }
}

/// The car's damage for the HUD (ours; 1.02's HUD shows none): the worst level of each system, and of each wheel's
/// suspension and of its wheel and tyre, each repair part's level as the service park reads it
/// (`rbr_gameplay::car_damage::level`, 0 sound to 5) from the live process's CDM1 record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CarStatus {
    pub systems: [u8; SYSTEMS.len()],
    pub suspension: [u8; 4],
    pub tyres: [u8; 4],
}

impl CarStatus {
    /// The status of the damage `d` under `rules`.
    pub fn of(d: &CarriedDamage, rules: Rules) -> Self {
        let worst = |ids: &mut dyn Iterator<Item = u32>| ids.map(|id| level(d, id, rules)).max().unwrap_or(0);
        let wheel = |w: u32, parts: &[u32]| worst(&mut parts.iter().map(|p| 101 + 20 * w + p));
        CarStatus {
            systems: SYSTEMS.map(|(_, ids)| worst(&mut ids.iter().copied())),
            suspension: std::array::from_fn(|w| wheel(w as u32, &SUSPENSION)),
            tyres: std::array::from_fn(|w| wheel(w as u32, &TYRE)),
        }
    }

    /// The body or a wheel has damage.
    pub fn shows_car(&self) -> bool {
        self.systems[BODYWORK] > 0 || self.suspension.iter().chain(&self.tyres).any(|l| *l > 0)
    }

    /// Each damaged system, then the suspension and the tyres at their worst wheel's level.
    pub fn rows(&self) -> Vec<(&'static str, u8)> {
        let worst = |levels: [u8; 4]| levels.into_iter().max().unwrap_or(0);
        SYSTEMS
            .iter()
            .map(|(name, _)| name())
            .zip(self.systems)
            .chain([
                (t!("ingame.car.systems.suspension"), worst(self.suspension)),
                (t!("ingame.car.systems.tyres"), worst(self.tyres)),
            ])
            .filter(|(_, level)| *level > 0)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn callout(tag: u32) -> Callout {
        Callout { tag, word1: 0, seek_d: 50.0, gap: -1.0, next_tag: -1 }
    }

    /// The live answers (frames of one step) that cover `seconds`.
    fn answers(seconds: f32) -> usize {
        (seconds / STEP_SECONDS).ceil() as usize
    }

    fn course(distance: f32, callouts: Vec<f32>) -> Course {
        Course { distance: Some(distance), callouts, ..Course::default() }
    }

    /// One frame of one step on `course` with `callouts`.
    fn step(hud: &mut HudModel, callouts: &[Callout], course: &Course) {
        hud.answer(STEP_SECONDS, News { course: Some(course), callouts, ..News::default() });
    }

    #[test]
    fn the_lamps_follow_the_table() {
        assert_eq!(lamp(LAMPS[0], 86.8), Lamp::Off);
        assert_eq!(lamp(LAMPS[0], 125.0), Lamp::On);
        assert_eq!(lamp(LAMPS[0], 131.0), Lamp::Flashing);
        assert_eq!(lamp(LAMPS[1], 1.0), Lamp::Off);
        assert_eq!(lamp(LAMPS[1], 0.0), Lamp::Flashing);
        assert_eq!(lamp(LAMPS[3], 12.0), Lamp::Off);
        assert_eq!(lamp(LAMPS[3], 9.0), Lamp::On);
        assert_eq!(lamp(LAMPS[4], 1.0), Lamp::Off);
        assert_eq!(lamp(LAMPS[4], 0.0), Lamp::On);
    }

    #[test]
    fn messages_follow_the_receivers() {
        assert_eq!(stand_still(5, 1), Change::Keep);
        assert_eq!(stand_still(6, 1), Change::Show(Message::Damaged));
        assert_eq!(stand_still(6, 0), Change::Keep);
        assert_eq!(car_problem(4), Change::Show(Message::StopFirst));
        assert_eq!(car_problem(0), Change::Clear);
        let mut hud = HudModel::default();
        let signals = Signals { still: Some([7, 2]), ..Signals::default() };
        hud.answer(STEP_SECONDS, News { signals, ..News::default() });
        assert_eq!(hud.view().message.map(|m| m.0), Some(Message::Wrecked));
        for _ in 0..answers(4.0) {
            step(&mut hud, &[], &course(0.0, vec![]));
        }
        assert_eq!(hud.view().message, None, "gone after 4 s");
    }

    #[test]
    fn a_note_fades_in_and_out_near_its_key() {
        let mut hud = HudModel::default();
        step(&mut hud, &[callout(3)], &course(100.0, vec![200.0]));
        let (note, alpha) = hud.view().note.expect("shown");
        assert_eq!(note.symbol, pace::symbol(3).unwrap());
        assert!(alpha > 0.0 && alpha < 0.1);
        for _ in 0..answers(0.6) {
            step(&mut hud, &[], &course(100.0, vec![]));
        }
        assert_eq!(hud.view().note.unwrap().1, 1.0);
        assert_eq!(hud.view().note_distance, Some(100.0));
        for _ in 0..answers(3.0) {
            step(&mut hud, &[], &course(185.0, vec![]));
        }
        assert_eq!(hud.view().note, None, "faded and dropped within 20 m");
    }

    #[test]
    fn queued_notes_show_for_one_and_a_half_seconds_each() {
        let mut hud = HudModel::default();
        step(&mut hud, &[callout(3)], &course(0.0, vec![500.0]));
        step(&mut hud, &[callout(8)], &course(0.0, vec![600.0]));
        assert_eq!(hud.view().note.unwrap().0.symbol, pace::symbol(3).unwrap());
        for _ in 0..answers(1.6) {
            step(&mut hud, &[], &course(0.0, vec![]));
        }
        assert_eq!(hud.view().note.unwrap().0.symbol, pace::symbol(8).unwrap());
    }

    #[test]
    fn notes_without_a_symbol_are_not_shown() {
        let mut hud = HudModel::default();
        hud.answer(STEP_SECONDS, News { callouts: &[callout(0x0d), callout(0x16)], ..News::default() });
        assert_eq!(hud.view().note, None);
    }

    #[test]
    fn a_jump_start_shows_false_start_for_three_seconds() {
        let mut hud = HudModel::default();
        hud.answer(STEP_SECONDS, News { jumped: true, ..News::default() });
        assert!(hud.view().false_start.is_some());
        for _ in 0..answers(3.0) {
            hud.answer(STEP_SECONDS, News { jumped: true, ..News::default() });
        }
        assert_eq!(hud.view().false_start, None);
    }

    #[test]
    fn the_launch_light_clears_on_release_or_restart() {
        let mut hud = HudModel::default();
        for launch in [Launch::Armed, Launch::Active, Launch::Off] {
            let car = CarState { launch, ..CarState::default() };
            hud.answer(STEP_SECONDS, News { car: Some(&car), ..News::default() });
            assert_eq!(hud.view().launch, launch);
            assert_eq!(hud.fresh().view().launch, Launch::Unreported);
        }
    }

    #[test]
    fn a_sound_car_shows_nothing_and_damage_shows_its_group() {
        let sound = CarStatus::default();
        assert!(!sound.shows_car() && sound.rows().is_empty());
        let status = CarStatus { systems: [3, 0, 0, 0, 0, 0], suspension: [0, 2, 0, 0], tyres: [0, 0, 0, 4] };
        assert!(status.shows_car());
        assert_eq!(status.rows(), [("Engine", 3), ("Suspension", 2), ("Tyres", 4)]);
    }

    fn custom_key(distance: f32, tag: u32) -> CustomKey {
        CustomKey { distance, symbol: pace::symbol(tag).unwrap() }
    }

    #[test]
    fn custom_calls_show_their_symbol_and_distance() {
        let mut hud = HudModel::with_stack(2);
        hud.set_custom(vec![custom_key(100.0, 3), custom_key(108.0, 8)]);
        let symbol = pace::symbol(3).unwrap();
        hud.callout(Note { symbol, flags: 0, called: 0.0, at: Some(100.0), linked: false });
        step(&mut hud, &[], &course(20.0, vec![]));
        let (note, _) = hud.view().note.expect("the fired corner shows");
        assert_eq!((note.symbol, note.at), (pace::symbol(3).unwrap(), Some(100.0)));
        assert_eq!(hud.view().note_distance, Some(80.0));
    }

    #[test]
    fn the_custom_stack_follows_the_custom_notes() {
        // The last visible note behind, then the next ones ahead, with the game's alphas.
        let keys = vec![custom_key(10.0, 3), custom_key(30.0, 8), custom_key(50.0, 1), custom_key(70.0, 2)];
        let stack = custom_stack(&keys, 35.0, 4);
        assert_eq!(stack.len(), 3, "passed, next and one more");
        assert!(stack[0].passed && !stack[1].passed);
        assert_eq!(stack[0].symbol, pace::symbol(8).unwrap());
        assert_eq!(stack[1].symbol, pace::symbol(1).unwrap());
        assert!(custom_stack(&[], 35.0, 4).is_empty());
        assert!(custom_stack(&keys, 35.0, 0).is_empty());
    }

    #[test]
    fn the_stack_shows_every_note_it_is_set_to() {
        // Ours: the original's loop stops one short of the setting, so its 4 showed 3.
        let keys: Vec<CustomKey> = (1..=12).map(|i| custom_key(i as f32 * 10.0, 3)).collect();
        for count in 1..=STACK_MAX {
            let ahead = custom_stack(&keys, 5.0, count).iter().filter(|n| !n.passed).count();
            assert_eq!(ahead, usize::from(count));
        }
        assert_eq!(custom_stack(&keys, 5.0, 200).len(), usize::from(STACK_MAX));
    }

    #[test]
    fn the_card_comes_with_the_call_counts_down_and_goes_after_the_note() {
        let key = |distance| StackKey { tag: 4, word1: 0, distance, position: None };
        let mut hud = HudModel::with_stack(0);
        let with = |car, keys: Vec<StackKey>| Course { stack: keys, ..course(car, vec![300.0]) };
        step(&mut hud, &[], &with(100.0, vec![key(300.0)]));
        assert_eq!(hud.view().card, None, "nothing between calls");
        let keys = vec![key(300.0), key(380.0), key(500.0)];
        step(&mut hud, &[callout(4)], &with(100.0, keys.clone()));
        for _ in 0..answers(0.3) {
            step(&mut hud, &[], &with(100.0, keys.clone()));
        }
        let card = hud.view().card.unwrap();
        assert_eq!((card.alpha, card.distance), (1.0, Some(200.0)));
        assert_eq!(card.then.map(|(_, gap)| gap), Some(80.0), "the note 80 m after it, not the one 200 m after");
        step(&mut hud, &[], &with(250.0, keys.clone()));
        let card = hud.view().card.unwrap();
        assert_eq!(card.distance, Some(50.0));
        // Past the note it fades over half a second and is gone.
        for _ in 0..answers(0.3) {
            step(&mut hud, &[], &with(310.0, keys.clone()));
        }
        let card = hud.view().card.unwrap();
        assert!(card.alpha > 0.0 && card.alpha < 0.6 && card.distance == Some(0.0), "{card:?}");
        for _ in 0..answers(0.3) {
            step(&mut hud, &[], &with(310.0, keys.clone()));
        }
        assert_eq!(hud.view().card, None);
        // A next note far behind it makes no chip.
        step(&mut hud, &[callout(4)], &with(310.0, vec![key(300.0), key(700.0)]));
        step(&mut hud, &[], &with(100.0, vec![key(300.0), key(700.0)]));
        assert_eq!(hud.view().card.unwrap().then, None);
    }

    #[test]
    fn a_linked_call_shows_its_next_note_however_far() {
        let mut hud = HudModel::with_stack(0);
        hud.set_custom(vec![custom_key(300.0, 3), custom_key(500.0, 8)]);
        let note = |linked| Note { symbol: pace::symbol(3).unwrap(), flags: 0, called: 0.0, at: Some(300.0), linked };
        let after = |hud: &mut HudModel, linked| {
            hud.callout(note(linked));
            step(hud, &[], &course(100.0, vec![]));
            hud.view().card.unwrap()
        };
        assert_eq!(after(&mut hud, false).then, None, "200 m is too far");
        let card = after(&mut hud, true);
        assert_eq!(card.then.map(|(s, gap)| (s.tag, gap)), Some((8, 200.0)));
        assert!(card.linked);
    }

    #[test]
    fn the_progress_needs_no_start_key() {
        let progress = |start| {
            let course = Course { start, finish: Some(1100.0), splits: vec![600.0], ..course(350.0, vec![]) };
            HudModel { course: Some(course), ..HudModel::default() }.view().progress
        };
        assert_eq!(progress(Some(100.0)), Some((0.25, vec![0.5])));
        assert_eq!(progress(None), Some((350.0 / 1100.0, vec![600.0 / 1100.0])));
    }

    #[test]
    fn a_custom_stack_replaces_the_stage_s() {
        let mut hud = HudModel::with_stack(2);
        let key = StackKey { tag: 4, word1: 0, distance: 500.0, position: None };
        let course = Course { stack: vec![key], ..course(490.0, vec![]) };
        step(&mut hud, &[], &course);
        assert_eq!(hud.view().stack.len(), 1, "the stage's key shows");
        hud.set_custom(vec![custom_key(600.0, 3)]);
        step(&mut hud, &[], &course);
        let stack = hud.view().stack;
        assert_eq!(stack.len(), 1);
        assert_eq!(stack[0].symbol, pace::symbol(3).unwrap(), "the custom note shows");
        let mut fresh = hud.fresh();
        step(&mut fresh, &[], &course);
        assert_eq!(fresh.view().stack, stack, "a restart keeps the custom notes");
    }

    #[test]
    fn the_school_toast_lasts_two_seconds() {
        use rbr_recording::school::{School as SchoolRecord, STATE_DRIVING};
        let record = |incident| SchoolRecord { lesson: 2, state: STATE_DRIVING, incident, ..SchoolRecord::default() };
        let mut hud = HudModel::default();
        hud.set_school(STEP_SECONDS, Some(&record(4)));
        assert_eq!(hud.view().school.unwrap().toast, Some(school::Toast::TooFast));
        // Answers without a code keep it for 2 s, then it goes; none clears the lesson's screens.
        for _ in 0..285 {
            hud.set_school(STEP_SECONDS, Some(&record(0)));
        }
        assert_eq!(hud.view().school.unwrap().toast, Some(school::Toast::TooFast));
        hud.set_school(STEP_SECONDS, Some(&record(0)));
        assert_eq!(hud.view().school.unwrap().toast, None, "gone after 2 s");
        hud.set_school(STEP_SECONDS, None);
        assert_eq!(hud.view().school, None);
    }

    #[test]
    fn the_failed_school_end_lists_its_reasons_texts() {
        use rbr_recording::school::{Reason as SchoolReason, School as SchoolRecord, STATE_ENDED};
        use std::collections::HashMap;
        let strings = Strings(HashMap::from([
            ("TIMEFAIL".to_owned(), "Too slow. ".to_owned()),
            ("RS_X".to_owned(), "X".to_owned()),
        ]));
        let record = SchoolRecord {
            lesson: 2,
            state: STATE_ENDED,
            verdict: 0,
            reasons: vec![
                SchoolReason { lesson: true, key: "RS_X".into() },
                SchoolReason { lesson: false, key: "HALTEARLY".into() },
                SchoolReason { lesson: false, key: "TIMEFAIL".into() },
            ],
            ..SchoolRecord::default()
        };
        let mut hud = HudModel::default();
        hud.set_school(STEP_SECONDS, Some(&record));
        assert!(hud.view().school.unwrap().reasons.is_empty(), "no table yet: no reasons");
        hud.set_school_strings(strings);
        hud.set_school(STEP_SECONDS, Some(&record));
        assert_eq!(hud.view().school.unwrap().reasons, ["X", "Too slow."], "unknown keys are skipped");
    }
}
