//! The body and definition fields the sleep step reads and writes, and the parent frame.

use super::contacts::{HOOK, RING_TAIL};
use super::mem_store::{quat, set_vec4, vec4, SolidWords};
use super::rest::{ACTIVE, VERY_SOFT};
use super::{HeldSolid, Solid};
use super::{
    ACCEL_ANGULAR_EST, ACCEL_ANGULAR_FILT, ACCEL_LINEAR_EST, ACCEL_LINEAR_FILT, ANGULAR_ACCEL, ANGULAR_VELOCITY,
    DEF_ANGULAR_SLEEP_VELOCITY, DEF_INERTIA_GATE, DEF_INVERSE_MASS, DEF_LINEAR_SLEEP_VELOCITY,
    DEF_LOCAL_INVERSE_INERTIA, DEF_SLEEPABLE, DEF_SLEEP_DELAY, DEF_VERY_SOFT, ENTITY_FLAGS, FORCE_ACCUM, LINEAR_ACCEL,
    LINEAR_VELOCITY, ORIENTATION, PARENT, POSITION, PREV_ANGULAR_VELOCITY, PREV_LINEAR_VELOCITY, SCRATCH_ACCUM,
    SCRATCH_SCALE, SLEEP_TIMER, START_ANGULAR_VELOCITY, START_LINEAR_VELOCITY, START_ORIENTATION, START_POSITION,
    STEP_FLAGS, WINDOW_PROGRESS,
};
use crate::car_body::layout::CarOwn;
use crate::entities::layout::{Entities, EntityId};
use crate::math::quat::Quat;
use crate::math::vec::Vec4;
use crate::mem::Mem;

/// The parent frame a body is attached to (`CSolid+0x44` non-null). Only the flag the pose step reads is here: bit
/// 0x4 of the parent's flags byte at +0x60 makes the parent transform the child's position. The asm tests `0x60(%ecx)`
/// (`testb $0x4`); the C++ transcription reads `pi + 6` (+0x18), which the asm does not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParentFrame {
    pub updates_child: bool,
}

impl ParentFrame {
    /// Reads the parent at `parent` (the non-null pointer at `CSolid+0x44`).
    /// Loads the parent's frame flags through `SolidWords` (so held entity flags are read from `Entities`).
    pub fn load_with<W: SolidWords + ?Sized>(w: &W, parent: u32) -> Self {
        ParentFrame { updates_child: (w.word(parent + ENTITY_FLAGS) as u8) & 0x4 != 0 }
    }

    pub fn load(mem: &Mem, parent: u32) -> Self {
        ParentFrame { updates_child: mem.u8(parent + ENTITY_FLAGS) & 0x4 != 0 }
    }
}

/// The body's state owner word (`CSolid+0x30`, [`Body::state_owner`]): the animation handle a solid's state signal
/// carries. Not held: the image's word.
pub fn state_owner(mem: &Mem, this: u32) -> u32 {
    mem.u32(this + 0x30)
}

/// The definition's sleep settings (the keys `Sleepable`, `SleepDelay`, `LinearSleepVelocity`,
/// `AngularSleepVelocity`), and the mass terms the force pass reads (`InverseMass`, the inverse inertia diagonal).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Def {
    /// The local-inverse-inertia vector tweak's header word (`def+0x120`): the scatters gate on it being
    /// non-zero before they apply [`Def::local_inverse_inertia`].
    pub inertia_gate: u32,
    /// Whether the body may sleep (`Sleepable`, a flag word). 0 = never.
    pub sleepable: u32,
    /// Seconds below both thresholds before the body sleeps (`SleepDelay`).
    pub sleep_delay: f32,
    /// Linear speed threshold, m/s (`LinearSleepVelocity`). Compared squared.
    pub linear_sleep_velocity: f32,
    /// Angular speed threshold, rad/s (`AngularSleepVelocity`). Compared squared.
    pub angular_sleep_velocity: f32,
    /// Inverse mass (`InverseMass`, `def+0x16c`): the force pass scales the force by it.
    pub inverse_mass: f32,
    /// Local inverse inertia diagonal (`vecLocalInverseInertiaDiagonal`, `def+0x130`): the torque is scaled by it.
    pub local_inverse_inertia: Vec4,
    /// The `VerySoft` tweak's value (`def+0x1ec`): the body's rows are very soft where it is non-zero.
    pub very_soft: u32,
}

impl Def {
    /// The definition at `at`, from the image (the boot's capture: the constants a step reads).
    pub fn lift(mem: &Mem, at: u32) -> Self {
        let word = |off: u32| mem.u32(at + off);
        let f = |off: u32| f32::from_bits(word(off));
        let [x, y, z, w] = [0, 4, 8, 12].map(|k| f(DEF_LOCAL_INVERSE_INERTIA + k));
        Def {
            inertia_gate: word(DEF_INERTIA_GATE),
            sleepable: word(DEF_SLEEPABLE),
            sleep_delay: f(DEF_SLEEP_DELAY),
            linear_sleep_velocity: f(DEF_LINEAR_SLEEP_VELOCITY),
            angular_sleep_velocity: f(DEF_ANGULAR_SLEEP_VELOCITY),
            inverse_mass: f(DEF_INVERSE_MASS),
            local_inverse_inertia: Vec4 { x, y, z, w },
            very_soft: word(DEF_VERY_SOFT),
        }
    }
}

/// The body's fields the sleep step reads and writes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    /// Body linear velocity, m/s (`CSolid+0x1c0`).
    pub linear_velocity: Vec4,
    /// Body angular velocity, rad/s (`CSolid+0x190`).
    pub angular_velocity: Vec4,
    /// Time below the sleep thresholds, s (`CSolid+0x270`).
    pub sleep_timer: f32,
    /// Non-zero when the body may sleep at its delay (`CSolid+0x274`).
    pub sleep_armed: u32,
    /// The body is in the active set (`IsActive`, `CSolid+0x1dc`). Cleared when it sleeps.
    pub is_active: u32,
    /// Orientation quaternion, unit length after each pose step (`CSolid+0x100`).
    pub orientation: Quat,
    /// World position (`CSolid+0x140`).
    pub position: Vec4,
    /// Fraction of the current window already taken (`CSolid+0x290`). The window steps move the body to it.
    pub progress: f32,
    /// Orientation at the start of the window (`CSolid+0x2a0`, the back step blends with it; name is ours).
    pub start_orientation: Quat,
    /// Position at the start of the window (`CSolid+0x330`, the back step blends with it; name is ours).
    pub start_position: Vec4,
    /// Linear and angular velocity at the start of the window (`CSolid+0x340` and `+0x2e0`; `CSolid::S18` copies them
    /// with the pose; names are ours).
    pub start_linear_velocity: Vec4,
    pub start_angular_velocity: Vec4,
    /// Body flags byte (`CSolid+0x60`): [`CONTACT_LIST_FLAG`](super::CONTACT_LIST_FLAG) (0x8) takes the drive-line
    /// sample in the pose step.
    pub body_flags: u8,
    /// Parent frame pointer (`CSolid+0x44`), 0 when the body is free.
    pub parent: u32,
    /// Step flags (`CSolid+0x3b4`): bit 0 is set when the pose step gets a negative time.
    pub step_flags: u32,
    /// The contact sample the pose step stores (`CSolid+0x17c`). Its meaning is unknown: it is the value
    /// `CDriveLine::SampleBig` returns at the body's position.
    pub sampled: f32,
    /// Dirty flag of the tweak at `CSolid+0x170` (`CBase::m_dirty`, `+0x178`). The pose step sets it with the sample.
    pub sampled_dirty: u32,
    /// Scratch accumulator `E43Vf74` adds to (`CSolid+0x310`). The C++ comment calls it `m_v90`; the offset is the
    /// evidence.
    pub scratch: Vec4,
    /// The scale `E43Vf74` multiplies its vector by (`CSolid+0xd0`, `m_fD0` in the C++).
    pub scratch_scale: f32,
    /// Angular acceleration (`CSolid+0x320`). `Vf25x` writes it from the torque; the integrator adds it to the angular
    /// velocity times `dt`.
    pub angular_accel: Vec4,
    /// Linear force input (`CSolid+0x380`). `Vf25x` scales it by the inverse mass; the integrator adds it to the linear
    /// velocity times `dt`.
    pub linear_accel: Vec4,
    /// Angular velocity at the last integrator pass (`CSolid+0x200`, the data of a `CVector` object at `+0x1f0`).
    pub prev_angular_velocity: Vec4,
    /// Linear velocity at the last integrator pass (`CSolid+0x220`, the data of a `CVector` object at `+0x210`).
    pub prev_linear_velocity: Vec4,
    /// Linear acceleration estimate, `(v - prev_linear_velocity) / dt` (`CSolid+0x230`).
    pub accel_linear_est: Vec4,
    /// Angular acceleration estimate, `(w - prev_angular_velocity) / dt` (`CSolid+0x240`).
    pub accel_angular_est: Vec4,
    /// Filtered linear acceleration, `0.2 * old + 0.8 * estimate` (`CSolid+0x250`).
    pub accel_linear_filt: Vec4,
    /// Filtered angular acceleration, `0.2 * old + 0.8 * estimate` (`CSolid+0x260`).
    pub accel_angular_filt: Vec4,
    /// The body's pointer at `CSolid+0x30`, the first word of the state signal the integrator emits. Its meaning is
    /// open.
    pub state_owner: u32,
    /// Force accumulator (`CSolid+0x370`): `E46_Accum340` (slot 28) adds `v * scratch_scale` to it. The force pass
    /// scales it by the inverse mass into `linear_accel` and clears it.
    pub force: Vec4,
    /// Dirty word of the tweak at `CSolid+0x1d0` (`+0x1d8`, `CBase::m_dirty`). `E43Vf90` sets it with `SetDirty`.
    pub tweak_a_dirty: u32,
    /// Dirty word of the tweak at `CSolid+0x1e0` (`+0x1e8`). `E43Vf90` sets it with `SetDirty`.
    pub tweak_b_dirty: u32,
    /// The value of the tweak at `CSolid+0x1e0` (`+0x1ec`), the key `VerySoft`. No reader in the E47 code; `E43Vf90`
    /// clears it.
    pub very_soft: u32,
    /// The hook object at `CSolid+0x3cc` (`E47S01_8` for `E43Vf128`, the sample sink for `BigA`). Zero when absent.
    pub hook: u32,
    /// The ring tail at `CSolid+0x3c8`, which `E43Vf128` appends to when the global's bit is set. Zero when absent.
    pub ring_tail: u32,
}

impl Body {
    /// Reads the body at `this`. The memory must cover the object (0x3d0 bytes).
    pub fn load(mem: &Mem, this: u32) -> Self {
        Self::read(mem, this)
    }

    /// Writes the fields back. Only the fields the ports change need to be stored; this writes all of them.
    pub fn store(&self, mem: &mut Mem, this: u32) {
        self.write(mem, this)
    }

    /// [`Body::load`] on a rigid store's words (a held solid's typed state where it holds the word).
    pub fn read<W: SolidWords + ?Sized>(w: &W, this: u32) -> Self {
        if let Some(mem) = w.image_ref() {
            return Self::read_words(mem, this);
        }
        // The parent (+0x44) and flags (+0x60) through the held words: `word` routes held entity words, `u32`/`u8`
        // would read the image's (poisoned while held).
        let parent = w.word(this + PARENT);
        let body_flags = w.word(this + ENTITY_FLAGS) as u8;
        match w.held(this) {
            Some(solid) => Self::from_held(
                solid,
                parent,
                body_flags,
                f32::from_bits(w.word(this + SCRATCH_SCALE)),
                w.sort_key_word(this).unwrap_or_else(|| w.word(this + 0x30)),
                w.word(this + HOOK),
            ),
            None => Self::read_words(w, this),
        }
    }

    /// The body `id` of `entities`, by its fields: the solid's typed state, the entity's own words, and the car's sort
    /// key as the state owner of the car `car` holds.
    pub fn of_entity(entities: &Entities, car: Option<&CarOwn>, id: EntityId) -> Self {
        let at = entities.address(id);
        let solid = entities.solid(id).unwrap_or_else(|| panic!("{at:#x} is no held solid"));
        let state_owner = match car.and_then(|own| own.read(at, crate::car_body::layout::slot::sort_key)) {
            Some(sort_key) => sort_key,
            None => entities.key(id),
        };
        let parent = entities.parent(id).map_or(0, |parent| entities.address(parent));
        let scale = f32::from_bits(entities.scale(id));
        Self::from_held(solid, parent, entities.flags(id) as u8, scale, state_owner, entities.hook(id))
    }

    /// A body from its held solid and the words around it: the parent pointer, the flags byte, the scale, the state owner
    /// and the hook.
    fn from_held(s: &HeldSolid, parent: u32, body_flags: u8, scratch_scale: f32, state_owner: u32, hook: u32) -> Self {
        let quat = |[x, y, z, w]: [f32; 4]| Quat { x, y, z, w };
        Body {
            linear_velocity: Vec4::from(s.get(Solid::linear_velocity)),
            angular_velocity: Vec4::from(s.get(Solid::angular_velocity)),
            sleep_timer: s.get(Solid::sleep_timer),
            sleep_armed: s.get(Solid::sleep_armed),
            is_active: s.get(Solid::is_active),
            orientation: quat(s.get(Solid::orientation)),
            position: Vec4::from(s.get(Solid::position)),
            progress: s.get(Solid::progress),
            start_orientation: quat(s.get(Solid::start_orientation)),
            start_position: Vec4::from(s.get(Solid::start_position)),
            start_linear_velocity: Vec4::from(s.get(Solid::start_linear_velocity)),
            start_angular_velocity: Vec4::from(s.get(Solid::start_angular_velocity)),
            body_flags,
            parent,
            step_flags: s.get(Solid::step_flags),
            sampled: s.get(Solid::sampled),
            sampled_dirty: s.get(Solid::sampled_dirty),
            scratch: Vec4::from(s.get(Solid::scratch)),
            scratch_scale,
            angular_accel: Vec4::from(s.get(Solid::angular_accel)),
            linear_accel: Vec4::from(s.get(Solid::linear_accel)),
            prev_angular_velocity: Vec4::from(s.get(Solid::prev_angular_velocity)),
            prev_linear_velocity: Vec4::from(s.get(Solid::prev_linear_velocity)),
            accel_linear_est: Vec4::from(s.get(Solid::accel_linear_est)),
            accel_angular_est: Vec4::from(s.get(Solid::accel_angular_est)),
            accel_linear_filt: Vec4::from(s.get(Solid::accel_linear_filt)),
            accel_angular_filt: Vec4::from(s.get(Solid::accel_angular_filt)),
            state_owner,
            force: Vec4::from(s.get(Solid::force)),
            tweak_a_dirty: s.get(Solid::dirty),
            tweak_b_dirty: s.get(Solid::tweak_b_dirty),
            very_soft: s.get(Solid::very_soft),
            hook,
            ring_tail: s.get(Solid::ring_tail),
        }
    }

    fn read_words<W: SolidWords + ?Sized>(w: &W, this: u32) -> Self {
        Body {
            linear_velocity: vec4(w, this + LINEAR_VELOCITY),
            angular_velocity: vec4(w, this + ANGULAR_VELOCITY),
            sleep_timer: f32::from_bits(w.word(this + SLEEP_TIMER)),
            sleep_armed: w.word(this + 0x274),
            is_active: w.word(this + ACTIVE),
            orientation: quat(w, this + ORIENTATION),
            position: vec4(w, this + POSITION),
            progress: f32::from_bits(w.word(this + WINDOW_PROGRESS)),
            start_orientation: quat(w, this + START_ORIENTATION),
            start_position: vec4(w, this + START_POSITION),
            start_linear_velocity: vec4(w, this + START_LINEAR_VELOCITY),
            start_angular_velocity: vec4(w, this + START_ANGULAR_VELOCITY),
            body_flags: w.word(this + ENTITY_FLAGS) as u8,
            parent: w.word(this + PARENT),
            step_flags: w.word(this + STEP_FLAGS),
            sampled: f32::from_bits(w.word(this + 0x17C)),
            sampled_dirty: w.u32(this + 0x178),
            scratch: vec4(w, this + SCRATCH_ACCUM),
            scratch_scale: f32::from_bits(w.word(this + SCRATCH_SCALE)),
            angular_accel: vec4(w, this + ANGULAR_ACCEL),
            linear_accel: vec4(w, this + LINEAR_ACCEL),
            prev_angular_velocity: vec4(w, this + PREV_ANGULAR_VELOCITY),
            prev_linear_velocity: vec4(w, this + PREV_LINEAR_VELOCITY),
            accel_linear_est: vec4(w, this + ACCEL_LINEAR_EST),
            accel_angular_est: vec4(w, this + ACCEL_ANGULAR_EST),
            accel_linear_filt: vec4(w, this + ACCEL_LINEAR_FILT),
            accel_angular_filt: vec4(w, this + ACCEL_ANGULAR_FILT),
            state_owner: w.u32(this + 0x30),
            force: vec4(w, this + FORCE_ACCUM),
            tweak_a_dirty: w.u32(this + 0x1D8),
            tweak_b_dirty: w.u32(this + 0x1E8),
            very_soft: w.word(this + VERY_SOFT),
            hook: w.u32(this + HOOK),
            ring_tail: w.u32(this + RING_TAIL),
        }
    }

    /// [`Body::store`] on a rigid store's words, in the same order.
    pub fn write<W: SolidWords + ?Sized>(&self, w: &mut W, this: u32) {
        if let Some(mem) = w.image() {
            return self.write_words(mem, this);
        }
        match w.held(this) {
            Some(solid) => {
                self.store_held(solid);
                let flags = (w.word(this + ENTITY_FLAGS) & !0xff) | u32::from(self.body_flags);
                w.set_word(this + ENTITY_FLAGS, flags);
                // The state owner (the car's sort key, the entity table's key for every other body) and the hook (the
                // entities'), as `read` reads them.
                w.set_word(this + 0x30, self.state_owner);
                w.set_word(this + HOOK, self.hook);
            }
            None => self.write_words(w, this),
        }
    }

    /// [`Body::write_words`]' words a held solid's typed state holds.
    fn store_held(&self, s: &HeldSolid) {
        let vec = |v: Vec4| [v.x, v.y, v.z, v.w];
        let quat = |q: Quat| [q.x, q.y, q.z, q.w];
        s.set(Solid::linear_velocity, vec(self.linear_velocity));
        s.set(Solid::angular_velocity, vec(self.angular_velocity));
        s.set(Solid::sleep_timer, self.sleep_timer);
        s.set(Solid::sleep_armed, self.sleep_armed);
        s.set(Solid::is_active, self.is_active);
        s.set(Solid::orientation, quat(self.orientation));
        s.set(Solid::position, vec(self.position));
        s.set(Solid::progress, self.progress);
        s.set(Solid::start_orientation, quat(self.start_orientation));
        s.set(Solid::start_position, vec(self.start_position));
        s.set(Solid::start_linear_velocity, vec(self.start_linear_velocity));
        s.set(Solid::start_angular_velocity, vec(self.start_angular_velocity));
        s.set(Solid::step_flags, self.step_flags);
        s.set(Solid::sampled, self.sampled);
        s.set(Solid::scratch, vec(self.scratch));
        s.set(Solid::angular_accel, vec(self.angular_accel));
        s.set(Solid::linear_accel, vec(self.linear_accel));
        s.set(Solid::prev_angular_velocity, vec(self.prev_angular_velocity));
        s.set(Solid::prev_linear_velocity, vec(self.prev_linear_velocity));
        s.set(Solid::accel_linear_est, vec(self.accel_linear_est));
        s.set(Solid::accel_angular_est, vec(self.accel_angular_est));
        s.set(Solid::accel_linear_filt, vec(self.accel_linear_filt));
        s.set(Solid::accel_angular_filt, vec(self.accel_angular_filt));
        s.set(Solid::force, vec(self.force));
        s.set(Solid::dirty, self.tweak_a_dirty);
        s.set(Solid::very_soft, self.very_soft);
        s.set(Solid::sampled_dirty, self.sampled_dirty);
        s.set(Solid::tweak_b_dirty, self.tweak_b_dirty);
        s.set(Solid::ring_tail, self.ring_tail);
    }

    fn write_words<W: SolidWords + ?Sized>(&self, w: &mut W, this: u32) {
        set_vec4(w, this + LINEAR_VELOCITY, self.linear_velocity);
        set_vec4(w, this + ANGULAR_VELOCITY, self.angular_velocity);
        w.set_word(this + SLEEP_TIMER, self.sleep_timer.to_bits());
        w.set_word(this + 0x274, self.sleep_armed);
        w.set_word(this + ACTIVE, self.is_active);
        set_quat(w, this + ORIENTATION, self.orientation);
        set_vec4(w, this + POSITION, self.position);
        w.set_word(this + WINDOW_PROGRESS, self.progress.to_bits());
        set_quat(w, this + START_ORIENTATION, self.start_orientation);
        set_vec4(w, this + START_POSITION, self.start_position);
        set_vec4(w, this + START_LINEAR_VELOCITY, self.start_linear_velocity);
        set_vec4(w, this + START_ANGULAR_VELOCITY, self.start_angular_velocity);
        w.mem_mut().map(this + ENTITY_FLAGS, &[self.body_flags]);
        w.set_word(this + STEP_FLAGS, self.step_flags);
        w.set_word(this + 0x17C, self.sampled.to_bits());
        w.set_u32(this + 0x178, self.sampled_dirty);
        set_vec4(w, this + SCRATCH_ACCUM, self.scratch);
        set_vec4(w, this + ANGULAR_ACCEL, self.angular_accel);
        set_vec4(w, this + LINEAR_ACCEL, self.linear_accel);
        set_vec4(w, this + PREV_ANGULAR_VELOCITY, self.prev_angular_velocity);
        set_vec4(w, this + PREV_LINEAR_VELOCITY, self.prev_linear_velocity);
        set_vec4(w, this + ACCEL_LINEAR_EST, self.accel_linear_est);
        set_vec4(w, this + ACCEL_ANGULAR_EST, self.accel_angular_est);
        set_vec4(w, this + ACCEL_LINEAR_FILT, self.accel_linear_filt);
        set_vec4(w, this + ACCEL_ANGULAR_FILT, self.accel_angular_filt);
        w.set_u32(this + 0x30, self.state_owner);
        set_vec4(w, this + FORCE_ACCUM, self.force);
        w.set_u32(this + 0x1D8, self.tweak_a_dirty);
        w.set_u32(this + 0x1E8, self.tweak_b_dirty);
        w.set_word(this + VERY_SOFT, self.very_soft);
        w.set_u32(this + HOOK, self.hook);
        w.set_u32(this + RING_TAIL, self.ring_tail);
    }
}

fn set_quat<W: SolidWords + ?Sized>(w: &mut W, at: u32, q: Quat) {
    set_vec4(w, at, Vec4 { x: q.x, y: q.y, z: q.z, w: q.w });
}
