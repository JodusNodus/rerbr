//! The rigid body's store: the layout's reads and writes behind `RigidStore`, on every [`SolidWords`] (`Mem`'s on the
//! image, per call; `SolidView`'s on the held solids, `typed.rs`). The solids' words go through `SolidWords`; the
//! settings, the rings and the pair are the image's.

use super::contacts::{self, HALF, HOOK, RING_TAIL};

use super::solid_ctor::SOLID_STATE;
use super::{
    Body, Def, Vec4, ANGULAR_VELOCITY, CONTACT_LIST_FLAG, DEFINITION, ENTITY_FLAGS, LINEAR_VELOCITY, POSITION,
    SCRATCH_ACCUM, SCRATCH_SCALE, START_ORIENTATION, START_POSITION,
};
use crate::math::quat::Quat;
use crate::math::vec::Vec3;
use crate::physics_core::math::Mat;
use crate::rigid_body::contact::{Contact, Input};
use crate::rigid_body::rows::RowFrame;
use crate::rigid_body::store::{HookPair, Motion, RigidStore, RingHeader, StateRotation};

pub use rbr_world::entities::layout::solid_words::SolidWords;

/// The settings' `MaxTimeStep`, and the two limits the velocity clamp reads.

/// The body's matrix, ten words from `+0x110` (the state's matrix at `+0x30`).
const MATRIX: u32 = 0x110;

/// The state's orientation, scale diagonal and gate, and where its refreshed matrix goes.
const STATE_ORIENTATION: u32 = 0x20;
const STATE_DIAGONAL: u32 = 0x70;
const STATE_GATE: u32 = 0x7c;
const STATE_MATRIX: u32 = 0x30;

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
