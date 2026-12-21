//! The rigid body's store: the layout's reads and writes behind `RigidStore`, on every [`SolidWords`] (`Mem`'s on the
//! image, per call; `SolidView`'s on the held solids, `typed.rs`). The solids' words go through `SolidWords`; the
//! settings, the rings and the pair are the image's.

use super::contacts::{self, HALF, HOOK, RING_TAIL};

use super::solid_ctor::SOLID_STATE;
use super::HeldSolid;
use super::{
    Body, Def, Vec4, ANGULAR_VELOCITY, CONTACT_LIST_FLAG, DEFINITION, ENTITY_FLAGS, LINEAR_VELOCITY, POSITION,
    SCRATCH_ACCUM, SCRATCH_SCALE, START_ORIENTATION, START_POSITION,
};
use crate::math::quat::Quat;
use crate::math::vec::Vec3;
use crate::mem::Mem;
use crate::physics_core::math::Mat;
use crate::rigid_body::contact::{Contact, Input};
use crate::rigid_body::rows::RowFrame;
use crate::rigid_body::store::{HookPair, Motion, RigidStore, RingHeader, StateRotation};
use crate::store::defs::Defs;
use crate::store::Raw;

/// The settings' `MaxTimeStep`, and the two limits the velocity clamp reads.
const MAX_TIME_STEP: u32 = 0x1608C;
const CLAMP_LIMIT: u32 = 0x1610c;
const CLAMP_SCALE: u32 = 0x1611c;

/// The body's matrix, ten words from `+0x110` (the state's matrix at `+0x30`).
const MATRIX: u32 = 0x110;

/// The state's orientation, scale diagonal and gate, and where its refreshed matrix goes.
const STATE_ORIENTATION: u32 = 0x20;
const STATE_DIAGONAL: u32 = 0x70;
const STATE_GATE: u32 = 0x7c;
const STATE_MATRIX: u32 = 0x30;

/// The solids' words as a rigid store finds them: the image's (`Mem`, per call) or, for a solid held in typed storage,
/// its typed state's (`SolidView`). Every other word (pointers, flags, settings, rings) is read on the image.
pub trait SolidWords: Raw {
    /// The step's held definitions, where the store holds them (a view in a step); a store without them (the per-call
    /// image path) reads no definition, and the physics definition's words come from the image chain.
    #[inline]
    fn held_defs(&self) -> Option<&Defs> {
        None
    }
    /// The held definitions: a definition read outside a held run would read stale image words, so it panics.
    #[inline]
    fn defs(&self) -> &Defs {
        self.held_defs().expect("a definition read holds the step's definitions")
    }
    /// The physics definition's `MaxTimeStep` (`keeper+0x1608c`): the held tail's where held, else the image chain's.
    #[inline]
    fn def_max_time_step(&self) -> f32 {
        match self.held_defs().and_then(|d| d.physics_def()) {
            Some(physics) => physics.max_time_step,
            None => f32::from_bits(self.word(settings(self.mem()) + MAX_TIME_STEP)),
        }
    }
    /// The velocity clamp's limit and scale (`keeper+0x1610c`/`+0x1611c`): the held tail's where held,
    /// else the image chain's.
    #[inline]
    fn impulse_clamps(&self) -> (f32, f32) {
        match self.held_defs().and_then(|d| d.physics_def()) {
            Some(physics) => (physics.clamp_limit, physics.clamp_scale),
            None => {
                let at = settings(self.mem());
                (f32::from_bits(self.word(at + CLAMP_LIMIT)), f32::from_bits(self.word(at + CLAMP_SCALE)))
            }
        }
    }
    /// The physics definition's log and drag-gate flags (`keeper+0x160f4`): the held tail's where held,
    /// else the image chain's.
    #[inline]
    fn def_log_flags(&self) -> u32 {
        match self.held_defs().and_then(|d| d.physics_def()) {
            Some(physics) => physics.log_flags,
            None => self.word(settings(self.mem()) + 0x160f4),
        }
    }
    /// The solid definition (`CSolid::CDef`) at `def`: the held definitions', decoded.
    #[inline]
    fn solid_definition(&self, def: u32) -> Def {
        *self.defs().solid(def).unwrap_or_else(|| panic!("{def:#x} is no held solid definition"))
    }
    /// The hinged definition (`CHingedRigidBody::CDef`) at `def`: the held definitions', decoded.
    #[inline]
    fn hinge_definition(&self, def: u32) -> &crate::entities::layout::HingeDef {
        self.defs().hinge(def).unwrap_or_else(|| panic!("{def:#x} is no held hinged definition"))
    }
    /// The word at `at` where the collision's held records hold it (an event record, a frame node of a walk).
    #[inline]
    fn record_word(&self, _at: u32) -> Option<u32> {
        None
    }
    /// The walk node at `at` where the held entity table holds it (the root identity node, a hinged or mounted frame).
    #[inline]
    fn node_at(&self, _at: u32) -> Option<crate::entities::walk::Node> {
        None
    }
    #[inline]
    fn word(&self, at: u32) -> u32 {
        self.mem().u32(at)
    }
    #[inline]
    fn set_word(&mut self, at: u32, value: u32) {
        self.mem_mut().set_u32(at, value)
    }
    /// `N` words from `at` (the image's at once where its pages hold them).
    #[inline]
    fn words<const N: usize>(&self, at: u32) -> [u32; N] {
        self.mem().u32s(at)
    }
    /// Four words from `at`, written as a vector.
    #[inline]
    fn set_words4(&mut self, at: u32, words: [u32; 4]) {
        Vec4::from(words.map(f32::from_bits)).store(self.mem_mut(), at)
    }
    /// The image when it has every word (nothing held), for a caller that reads or writes many at once.
    #[inline]
    fn image(&mut self) -> Option<&mut Mem> {
        None
    }
    /// [`SolidWords::image`], to read.
    #[inline]
    fn image_ref(&self) -> Option<&Mem> {
        None
    }
    /// The typed state of the solid at `this` while it is held, for a caller that reads or writes a whole body.
    #[inline]
    fn held(&self, _this: u32) -> Option<&HeldSolid> {
        None
    }
    /// The physics definition's debug flags word (`keeper+0x160e0`): the held definitions' lifted copy
    /// where the store holds it (`SolidView`), else the image chain through the physics global.
    #[inline]
    fn debug_flags_word(&self) -> u32 {
        crate::physics_core::layout::def_debug_flags(self.mem())
    }
    /// The drag gate's word (`CPhysics+0x38`): the held core's where the store holds it, else the image's.
    #[inline]
    fn drag_flags(&self) -> u32 {
        let mem = self.mem();
        mem.u32(crate::exe_view::physics(mem) + 0x38)
    }
    /// The car's sort key at `this` where the store holds the car (the +0x30 word's one home);
    /// `None` elsewhere (the image's word stands).
    #[inline]
    fn sort_key_word(&self, _this: u32) -> Option<u32> {
        None
    }
    /// The hinge link target's word at `at` where the store holds the targets (the per-call image
    /// path holds none: `None` reads the image's).
    #[inline]
    fn link_target_word(&self, _at: u32) -> Option<u32> {
        None
    }
    /// Stores the hinge link target's word at `at` where held; false on the image path.
    #[inline]
    fn set_link_target_word(&mut self, _at: u32, _value: u32) -> bool {
        false
    }
}

impl SolidWords for Mem {
    #[inline]
    fn image(&mut self) -> Option<&mut Mem> {
        Some(self)
    }
    #[inline]
    fn image_ref(&self) -> Option<&Mem> {
        Some(self)
    }
}

#[inline]
fn f<W: SolidWords + ?Sized>(w: &W, at: u32) -> f32 {
    f32::from_bits(w.word(at))
}

#[inline]
fn set_f<W: SolidWords + ?Sized>(w: &mut W, at: u32, value: f32) {
    w.set_word(at, value.to_bits())
}

#[inline]
pub(super) fn floats<const N: usize, W: SolidWords + ?Sized>(w: &W, at: u32) -> [f32; N] {
    w.words::<N>(at).map(f32::from_bits)
}

#[inline]
pub(super) fn vec4<W: SolidWords + ?Sized>(w: &W, at: u32) -> Vec4 {
    Vec4::from(floats::<4, W>(w, at))
}

#[inline]
pub(super) fn set_vec4<W: SolidWords + ?Sized>(w: &mut W, at: u32, v: Vec4) {
    w.set_words4(at, [v.x, v.y, v.z, v.w].map(f32::to_bits));
}

#[inline]
fn vec3<W: SolidWords + ?Sized>(w: &W, at: u32) -> Vec3 {
    let [x, y, z] = floats(w, at);
    Vec3 { x, y, z }
}

#[inline]
pub(super) fn quat<W: SolidWords + ?Sized>(w: &W, at: u32) -> Quat {
    let [x, y, z, w] = floats(w, at);
    Quat { x, y, z, w }
}

fn settings(mem: &Mem) -> u32 {
    crate::exe_view::keeper(mem)
}

impl<W: SolidWords> RigidStore for W {
    fn body(&self, this: u32) -> Body {
        Body::read(self, this)
    }

    fn store_body(&mut self, this: u32, body: &Body) {
        body.write(self, this);
    }

    fn definition(&self, this: u32) -> Def {
        self.solid_definition(self.u32(this + DEFINITION))
    }

    fn def_very_soft(&self, this: u32) -> bool {
        self.definition(this).very_soft != 0
    }

    fn inverse_mass(&self, this: u32) -> f32 {
        self.definition(this).inverse_mass
    }

    fn row(&self, at: u32) -> Vec4 {
        vec4(self, at)
    }

    fn store_row(&mut self, at: u32, row: Vec4) {
        set_vec4(self, at, row);
    }

    fn store_row3(&mut self, at: u32, row: Vec4) {
        set_f(self, at, row.x);
        set_f(self, at + 4, row.y);
        set_f(self, at + 8, row.z);
    }

    fn vec3(&self, at: u32) -> Vec3 {
        vec3(self, at)
    }

    fn store_vec3(&mut self, at: u32, value: Vec3) {
        set_f(self, at, value.x);
        set_f(self, at + 4, value.y);
        set_f(self, at + 8, value.z);
    }

    fn row_frame(&self, this: u32) -> RowFrame {
        RowFrame { m: floats(self, this + MATRIX), origin: vec3(self, this + POSITION).extend(0.0) }
    }

    fn matrix_words(&self, this: u32) -> [f32; 9] {
        floats(self, this + MATRIX)
    }

    fn matrix(&self, this: u32) -> Mat {
        let at = this + MATRIX;
        Mat { rows: std::array::from_fn(|r| floats(self, at + 12 * r as u32)), extra: f(self, at + 36) }
    }

    fn position(&self, this: u32) -> Vec4 {
        vec4(self, this + POSITION)
    }

    fn motion(&self, this: u32) -> Motion {
        Motion {
            position: vec3(self, this + POSITION),
            angular_velocity: vec3(self, this + ANGULAR_VELOCITY),
            linear_velocity: vec3(self, this + LINEAR_VELOCITY),
        }
    }

    fn linear_velocity(&self, this: u32) -> Vec4 {
        vec4(self, this + LINEAR_VELOCITY)
    }

    fn store_linear_velocity(&mut self, this: u32, value: Vec4) {
        set_vec4(self, this + LINEAR_VELOCITY, value);
    }

    fn start_orientation(&self, this: u32) -> Quat {
        quat(self, this + START_ORIENTATION)
    }

    fn start_offset(&self, this: u32) -> Vec4 {
        vec3(self, this + START_POSITION).extend(0.0)
    }

    fn impulse_limits(&self) -> (f32, f32) {
        self.impulse_clamps()
    }

    fn debug_flags(&self) -> u32 {
        self.debug_flags_word()
    }

    fn contact_input(&self, this: u32, contact: Contact, range: f32) -> Input {
        Input {
            contact,
            inverse_mass: RigidStore::inverse_mass(self, this),
            max_step: self.def_max_time_step(),
            range,
            sample: self.u32(this + HOOK) != 0 && (self.word(this + ENTITY_FLAGS) as u8) & CONTACT_LIST_FLAG != 0,
        }
    }

    fn linear_velocity_at(&self, this: u32) -> u32 {
        this + LINEAR_VELOCITY
    }

    fn state_at(&self, this: u32) -> u32 {
        this + SOLID_STATE
    }

    fn hook_pair(&self, materials: [u32; 3]) -> HookPair {
        HookPair {
            third: f32::from_bits(materials[2]),
            half: crate::exe_view::f32(HALF),
            first: materials[0],
            second: materials[1],
        }
    }

    fn hook(&self, this: u32) -> u32 {
        self.u32(this + HOOK)
    }

    fn ring_tail(&self, this: u32) -> u32 {
        self.u32(this + RING_TAIL)
    }

    fn ring_header(&self, ring: u32) -> RingHeader {
        contacts::ring_header(self.mem(), ring)
    }

    fn store_ring_entry(&mut self, ring: u32, index: u32, words: [u32; 3], src: u32) {
        let vector: [u32; 4] = std::array::from_fn(|k| self.word(src + 4 * k as u32));
        contacts::store_ring_entry(self.mem_mut(), ring, index, words, vector);
    }

    fn store_ring_cursor(&mut self, ring: u32, index: u32, count: u32) {
        contacts::store_ring_cursor(self.mem_mut(), ring, index, count);
    }

    fn scratch_scale(&self, this: u32) -> f32 {
        f(self, this + SCRATCH_SCALE)
    }

    fn scratch_accum(&self, this: u32) -> Vec4 {
        vec4(self, this + SCRATCH_ACCUM)
    }

    fn store_scratch_accum(&mut self, this: u32, value: Vec4) {
        set_vec4(self, this + SCRATCH_ACCUM, value);
    }

    fn state_rotation(&self, state: u32) -> StateRotation {
        StateRotation {
            orientation: quat(self, state + STATE_ORIENTATION),
            gate: f(self, state + STATE_GATE),
            diagonal: floats(self, state + STATE_DIAGONAL),
        }
    }

    fn store_state_matrix(&mut self, state: u32, matrix: [f32; 9]) {
        for (k, v) in matrix.into_iter().enumerate() {
            set_f(self, state + STATE_MATRIX + 4 * k as u32, v);
        }
    }
}
