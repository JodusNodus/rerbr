//! The event capture: each typed event ([`crate::events::Event`]) the physics emits is kept here for the host
//! to take after the step. [`Watch`] holds the kept payloads; the tyre-particle ones only with `keep` (the live
//! viewer's particles; off in every check).

use std::cell::{Cell, RefCell};

use rbr_physics::spring_damper::DamperSignal;

/// The payload bytes kept (`rbr_recording::particles::PAYLOAD_BYTES`).
pub const TYRE_PARTICLES_BYTES: usize = 0xb0;

/// The bytes of a particle event's payload.
pub const PARTICLE_EVENT_BYTES: usize = 0x40;

/// The watched emits' kept payloads and counts, taken by the host after each step.
#[derive(Default)]
pub(crate) struct Watch {
    /// The code of the last `CSigOutsideAssistance` emit (0x4e89b0), the word its argument points at: what the HUD's
    /// receiver (0x573900) keeps for the race clock. The host takes it after each step.
    outside_assistance: Cell<Option<u32>>,
    /// The tyre-particle payloads emitted since the host last took them, copied at the emit's entry.
    tyre_particles: RefCell<Vec<[u8; TYRE_PARTICLES_BYTES]>>,
    /// The tyre steps since the host last took them: the scratch and its `FillOutputs` term.
    tyre_terms: RefCell<Vec<(u32, Option<f32>)>>,
    /// The other particle emits since the host last took them: kind and payload (zero padded).
    particle_events: RefCell<Vec<(u32, [u8; PARTICLE_EVENT_BYTES])>>,
    /// The code of the last `CSigRetireCar` emit (0x4e8770), what the race flow's receiver (0x5662c0) takes. The host
    /// takes it after each step.
    retire: Cell<Option<u32>>,
    /// The last `CSigCarStandStill` payload (count, kind) and `CSigCarProblem` kind, copied at the emits' entry for
    /// the HUD. The host takes them after each step.
    stand_still: Cell<Option<[u32; 2]>>,
    car_problem: Cell<Option<u32>>,
    /// Whether the brake-wall emits since the host last took them came from inside an emitting wall (flag bit 2
    /// without bit 1) and from a crossing of one (both bits).
    wall_inside: Cell<bool>,
    wall_crossed: Cell<bool>,
    /// The `CSigEngineFire` emits since the host last took them.
    engine_fires: Cell<u32>,
    /// The `CSigCarDamageSpeech` codes emitted since the host last took them, a bit per code (`1 << (code & 0x1f)`,
    /// as `CCarSound::OnSpeech` 0x4ab940 latches them).
    speech: Cell<u32>,
    /// The damper-signal payloads `CSpringDamper::ResetOutputs` emitted since the host last took them: the strut
    /// and the payload the reset handed to the signal manager.
    damper_signals: RefCell<Vec<(u32, DamperSignal)>>,
}

impl Watch {
    /// The tyre step's scratch and the term its `FillOutputs` folded into the tyre-noise block's word 1.
    pub(crate) fn push_tyre_term(&self, scratch: u32, term: Option<f32>) {
        self.tyre_terms.borrow_mut().push((scratch, term));
    }

    /// The damper-signal payload `ResetOutputs` on `strut` emitted, kept as a typed event for the host.
    pub(crate) fn push_damper(&self, strut: u32, signal: DamperSignal) {
        self.damper_signals.borrow_mut().push((strut, signal));
    }

    /// The brake-wall event: inside an emitting wall, or crossing one, kept for the host.
    pub(crate) fn push_brake_wall(&self, inside: bool, crossed: bool) {
        if inside {
            self.wall_inside.set(true);
        }
        if crossed {
            self.wall_crossed.set(true);
        }
    }

    /// The damping event's payload, kept for the host (with `keep`, as the watched emit was).
    pub(crate) fn push_damping(&self, payload: [u8; PARTICLE_EVENT_BYTES]) {
        self.particle_events.borrow_mut().push((2, payload));
    }

    /// A tyre-particle payload, kept for the host (with `keep`).
    pub(crate) fn push_tyre_particles(&self, payload: [u8; TYRE_PARTICLES_BYTES]) {
        self.tyre_particles.borrow_mut().push(payload);
    }

    /// A retire code, kept for the host.
    pub(crate) fn push_retire(&self, code: u32) {
        self.retire.set(Some(code));
    }

    /// An outside-assistance code, kept for the host.
    pub(crate) fn push_outside_assistance(&self, code: u32) {
        self.outside_assistance.set(Some(code));
    }

    /// A stand-still payload (count, kind), kept for the host.
    pub(crate) fn push_stand_still(&self, count: u32, kind: u32) {
        self.stand_still.set(Some([count, kind]));
    }

    /// A car-problem kind, kept for the host.
    pub(crate) fn push_car_problem(&self, kind: u32) {
        self.car_problem.set(Some(kind));
    }

    /// A car-damage payload, kept for the host (with `keep`).
    pub(crate) fn push_car_damage(&self, payload: [u8; PARTICLE_EVENT_BYTES]) {
        self.particle_events.borrow_mut().push((1, payload));
    }

    /// An engine fire, counted for the host, with its particle payload (with `keep`).
    pub(crate) fn push_engine_fire(&self, with_particles: bool) {
        self.engine_fires.set(self.engine_fires.get() + 1);
        if with_particles {
            let mut payload = [0; PARTICLE_EVENT_BYTES];
            payload[..4].copy_from_slice(&1.0f32.to_bits().to_le_bytes());
            self.particle_events.borrow_mut().push((3, payload));
        }
    }

    /// A damage-speech code, kept for the host.
    pub(crate) fn push_speech(&self, code: u32) {
        self.speech.set(self.speech.get() | 1 << (code & 0x1f));
    }

    /// The tyre-particle payloads emitted since the last call (with `keep`), in emit order.
    pub(crate) fn take_tyre_particles(&self) -> Vec<[u8; TYRE_PARTICLES_BYTES]> {
        self.tyre_particles.take()
    }

    /// The tyre steps since the last call (with `keep`), in order: each one's scratch and the term its
    /// `FillOutputs` folded into the tyre-noise block's word 1, `None` for the no-contact path
    /// (`rbr_recording::sound::TyreMax`).
    pub(crate) fn take_tyre_terms(&self) -> Vec<(u32, Option<f32>)> {
        self.tyre_terms.take()
    }

    /// The damage, damping and engine-fire emits since the last call (with `keep`), in emit order: each one's kind
    /// ([`PARTICLE_EMITS`]) and payload.
    pub(crate) fn take_particle_events(&self) -> Vec<(u32, [u8; PARTICLE_EVENT_BYTES])> {
        self.particle_events.take()
    }

    /// The `CSigEngineFire` emits since the last call.
    pub(crate) fn take_engine_fires(&self) -> u32 {
        self.engine_fires.take()
    }

    /// The `CSigCarDamageSpeech` codes emitted since the last call, a bit per code.
    pub(crate) fn take_speech(&self) -> u32 {
        self.speech.take()
    }

    /// The damper-signal payloads emitted since the last call, in emit order: the strut and its payload.
    pub(crate) fn take_damper_signals(&self) -> Vec<(u32, DamperSignal)> {
        self.damper_signals.take()
    }

    /// The code of the `CSigOutsideAssistance` emitted since the last call, if any.
    pub(crate) fn take_outside_assistance(&self) -> Option<u32> {
        self.outside_assistance.take()
    }

    /// The last `CSigCarStandStill` payload (count, kind) and `CSigCarProblem` kind emitted since the last call.
    pub(crate) fn take_hud_signals(&self) -> (Option<[u32; 2]>, Option<u32>) {
        (self.stand_still.take(), self.car_problem.take())
    }

    /// The code of the `CSigRetireCar` emitted since the last call, if any.
    pub(crate) fn take_retire(&self) -> Option<u32> {
        self.retire.take()
    }

    /// Whether the brake-wall emits since the last call came from inside an emitting wall and from a crossing of one
    /// (`Checkpoint`'s two arms, which do not depend on each other's order).
    pub(crate) fn take_wall_emits(&self) -> (bool, bool) {
        (self.wall_inside.take(), self.wall_crossed.take())
    }
}
