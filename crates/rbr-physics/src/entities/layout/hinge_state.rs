//! `CHingedRigidBody`'s words: the limit, slip, pivot, signal, solve, `SimDB40`/`SimD860`/`SimEFE0`/`SimD160`
//! inputs and stores, the limit update, `SimF950` and the scratch of the hinge step in the original's frames.

use super::frames::ROOT_IDENTITY;
use super::table::EntityId;
use crate::car_body;
use crate::entities::hinge_axes::{self, AxesHandles};
use crate::entities::hinge_limits::{HingeState, LimitSpring, RotationBlock};
use crate::entities::hinge_offset::OffsetInput;
use crate::entities::hinge_pivot::{Pivot, PivotHandles, PivotInput};
use crate::entities::hinge_pose::{PoseBody, PoseDefinition, PoseHandles, PoseState};
use crate::entities::hinge_refresh::{RefreshHandles, RefreshState};
use crate::entities::hinge_slip::{SlipHandles, SlipInput};
use crate::entities::hinge_solve::{ContactHandles, EntryTerms, SolveTerms};
use crate::entities::hinge_stops::Limits;
use crate::entities::store::{AdvanceInput, HingeStore, StatePayload};
use crate::math::Mat3;
use crate::mem::Mem;
use crate::physics_core;
use crate::rigid_body::layout::{SolidView, SolidWords};
use crate::store::Raw;

// The hinged body (`CHingedRigidBody`, at `this`). The names follow the model's fields ([`HingeStore`]'s inputs).
/// Its key (+0x30), definition (+0x34), contact grid (+0x64), orientation quaternion (+0x100), position (+0x140) and
/// linear and angular velocities (+0x1c0, +0x190).
const HINGE_KEY: u32 = 0x30;
const HINGE_DEF: u32 = 0x34;
const HINGE_GRID: u32 = 0x64;
const HINGE_ORIENTATION: u32 = 0x100;
const HINGE_POSITION: u32 = 0x140;
const HINGE_ANGULAR_VELOCITY: u32 = 0x190;
const HINGE_LINEAR_VELOCITY: u32 = 0x1C0;
/// The tweak object whose dirty marker (+8 of it) the refresh sets, and the counter beside it.
const HINGE_DIRTY_TWEAK: u32 = 0x1D0;
const HINGE_DIRTY_COUNTER: u32 = 0x1DC;
/// The start pose's copies of the orientation and the position.
const HINGE_ORIENTATION_COPY: u32 = 0x2A0;
const HINGE_POSITION_COPY: u32 = 0x330;
/// The owner car (+0x3d0): `detach` reads it via the held word (through the owner id); the hinge ports use the held
/// owner id directly.
pub(super) const HINGE_OWNER: u32 = 0x3D0;
/// The owner car (+0x3d0): `detach` reads it via the held word (through the owner id); the hinge ports use the held
/// owner id directly.
/// The angle's tweak object (+0x3f0, `NTweak::CBase`) and the angle block from its +4 (the window the end stops take),
/// and the rate's tweak object (+0x400, also the limit object the flag call is made on). The angle, rate, spring
/// positions and other own words are the held `Hinged` fields; the owner is the held owner id.
const ANGLE_TWEAK: u32 = 0x3F0;
const HINGE_ANGLE_BLOCK: u32 = 0x3F4;
const RATE_TWEAK: u32 = 0x400;
/// The body's offset vector (+0x5c0, the meaning is unknown: `SimD860`'s offset, also the transformed hinge point of the
/// pose). Its copies are the held own words.
const HINGE_OFFSET: u32 = 0x5C0;
/// The hinge axis carried into the car's frame (`SimD160`'s second walk output, `MB560`'s).
const HINGE_CARRIED_AXIS: u32 = 0x5F0;
/// The pivot's outputs: the car's angular acceleration in the body (+0x610, the second walk's output). The hinge
/// point's acceleration (+0x600) and the frame's angular acceleration (+0x620) are the held own words.
const HINGE_ANGULAR_ACCELERATION: u32 = 0x610;
/// The hinge link pointer (+0x650); its meaning is unknown.
const HINGE_LINK: u32 = 0x650;

// The hinged definition (`CHingedRigidBody::CDef`, at `def`): the value words of its tweaks (a tweak's value is at +0xc
// of a real, +0x10 of a vector; `layout::construct_hinged_def`).
/// The inverse mass (+0x16c).
const DEF_INVERSE_MASS: u32 = 0x16C;
/// The limit springs (`+0x1f0 + 0x60 i`) and the values of their members (kind, stiffness, damping, maximum displacement,
/// span).
const LIMIT_BLOCK: u32 = 0x1F0;
const LIMIT_STRIDE: u32 = 0x60;
const LIMIT_KIND: u32 = 0x0C;
const LIMIT_STIFFNESS: u32 = 0x2C;
const LIMIT_DAMPING: u32 = 0x3C;
const LIMIT_MAX_DISPLACEMENT: u32 = 0x4C;
const LIMIT_SPAN: u32 = 0x5C;
/// The springs' second members (the position the refresh copies to the body), in the first and second block.
const DEF_SPRING_POSITION_A: u32 = 0x20C;
const DEF_SPRING_POSITION_B: u32 = 0x26C;
/// The reference-frame vectors: the hinge axis (+0x2c0, whose tweak object at +0x2b0 is the gate the settle axis tests
/// the address of), the zero axis (+0x2e0) and the hinge point (+0x300, whose tweak object at +0x2f0 is the gate the
/// pivot tests the address of), the first frame build's inverse origin (+0x310) and the hinge point composed with the
/// car (+0x320).
const DEF_HINGE_AXIS_RF_TWEAK: u32 = 0x2B0;
const DEF_HINGE_AXIS_RF: u32 = 0x2C0;
const DEF_ZERO_AXIS_RF: u32 = 0x2E0;
const DEF_HINGE_POINT_RF_TWEAK: u32 = 0x2F0;
const DEF_HINGE_POINT_RF: u32 = 0x300;
const DEF_INVERSE_ORIGIN_RF: u32 = 0x310;
const DEF_COMPOSED_HINGE_POINT: u32 = 0x320;
/// `FaceArea` (+0x34c) and the body-frame vectors: the face normal (+0x360), the hinge axis (+0x380), the zero axis
/// (+0x3a0), the hinge point (+0x3c0) and the second frame build's inverse origin (+0x3d0).
const DEF_FACE_AREA: u32 = 0x34C;
const DEF_FACE_NORMAL_BF: u32 = 0x360;
const DEF_HINGE_AXIS_BF: u32 = 0x380;
const DEF_ZERO_AXIS_BF: u32 = 0x3A0;
const DEF_HINGE_POINT_BF: u32 = 0x3C0;
const DEF_INVERSE_ORIGIN_BF: u32 = 0x3D0;
/// The frame builds' matrices: the reference-frame axes (+0x3e0) and inverse axes (+0x404), the body-frame inverse axes
/// (+0x428) and axes (+0x44c), 3x3 row-major.
const DEF_AXES_RF: u32 = 0x3E0;
const DEF_INVERSE_AXES_RF: u32 = 0x404;
const DEF_INVERSE_AXES_BF: u32 = 0x428;
const DEF_AXES_BF: u32 = 0x44C;
/// `HingeMaxAngle` and `HingeMinAngle`: the records the end stops take (three words from +4 of the tweak, the bound
/// last) and the bounds.
const DEF_MAX_ANGLE_RECORD: u32 = 0x474;
const DEF_MAX_ANGLE: u32 = 0x47C;
const DEF_MIN_ANGLE_RECORD: u32 = 0x484;
const DEF_MIN_ANGLE: u32 = 0x48C;
/// The angle block (+0x494, `HingeDefaultAngle`'s tweak from +4; its last word is the default angle, +0x49c).
const DEF_ANGLE_BLOCK: u32 = 0x494;
const DEF_DEFAULT_ANGLE: u32 = 0x49C;
/// The end stops' restitution (+0x4ac), `InertiaHingeAxis` (+0x4bc), `SpringRate` (+0x4cc), `Damping` (+0x4dc),
/// `Unlocked` (+0x4ec) and `BodyId` (+0x4fc).
const DEF_RESTITUTION: u32 = 0x4AC;
const DEF_INERTIA: u32 = 0x4BC;
const DEF_SPRING_RATE: u32 = 0x4CC;
const DEF_DAMPING: u32 = 0x4DC;
const DEF_UNLOCKED: u32 = 0x4EC;

// The owner car (`CCar`, at `car`).
/// The car's angular velocity (+0x190; its tweak object at +0x180 is the gate the pivot tests the address of), its
/// acceleration (+0x250, the z word at +0x258) and its angular acceleration (+0x260).
const CAR_ANGULAR_VELOCITY_TWEAK: u32 = 0x180;
const CAR_ANGULAR_VELOCITY: u32 = 0x190;
const CAR_ACCELERATION: u32 = 0x250;
const CAR_ACCELERATION_Z: u32 = 0x258;
const CAR_ANGULAR_ACCELERATION: u32 = 0x260;
/// The car's state object is at car+0xa00 (`car_body::layout::state_address`); its vector the slip copies is at +0xc10
/// and its speed word (named by use: the slip squares it) at +0xc00.
const STATE_VECTOR: u32 = 0xC10;
const STATE_SPEED: u32 = 0xC00;
/// The state signal's offset from the signal manager.
const STATE_SIGNAL: u32 = 0xE438;

crate::object! {
    /// The hinged body's own words a step writes (beyond its solid's; names the model's): the limit springs'
    /// positions, the angle and the rate (the values of their NTweak reals; the headers, dirty words with them, stay on
    /// the image), the pose's matrices, the hinge rotation, the refresh's copies, the pivot's outputs and the solve's
    /// value. Held with the body's solid (`rigid_body::layout::Solids`). On the image: the owner, link and definition
    /// pointers, and the walks' outputs at their addresses (`Xform8130`'s `+0x5c0`, `MB560`'s `+0x5f0` and `+0x610`).
    pub struct Hinged, size 0x660 {
        spring_position @ 0x3e8: [f32; 2],
        angle @ 0x3fc: f32,
        rate @ 0x40c: f32,
        orientation_matrix @ 0x550: [f32; 9],
        frame_matrix @ 0x574: [f32; 9],
        rotation @ 0x598: [f32; 9],
        offset_copy @ 0x5d0: [f32; 4],
        offset_result_copy @ 0x5e0: [f32; 4],
        point_acceleration @ 0x600: [f32; 3],
        frame_angular_acceleration @ 0x620: f32,
        solved @ 0x624: f32,
    }
}

/// `CHingedRigidBody::Set650` (0x51da50): stores `link` at `at + 0x650`.
pub fn set_hinge_link(mem: &mut Mem, at: u32, link: u32) {
    mem.set_u32(at + HINGE_LINK, link);
}

// The words' accessors are the solids' (`SolidWords`): a hinged body is a solid, whose words a step may hold typed
// (`rigid_body::layout::Solids`); on `Mem` they are the image's.

fn f<W: SolidWords + ?Sized>(w: &W, at: u32) -> f32 {
    f32::from_bits(w.word(at))
}

fn set_f<W: SolidWords + ?Sized>(w: &mut W, at: u32, value: f32) {
    w.set_word(at, value.to_bits());
}

fn floats<const N: usize, W: SolidWords + ?Sized>(w: &W, at: u32) -> [f32; N] {
    w.words::<N>(at).map(f32::from_bits)
}

pub fn vec3<W: SolidWords + ?Sized>(w: &W, at: u32) -> [f32; 3] {
    [f(w, at), f(w, at + 4), f(w, at + 8)]
}

fn mat3<W: SolidWords + ?Sized>(w: &W, at: u32) -> [[f32; 3]; 3] {
    std::array::from_fn(|row| vec3(w, at + 12 * row as u32))
}

pub(super) fn words<const N: usize, W: SolidWords + ?Sized>(w: &W, at: u32) -> [u32; N] {
    std::array::from_fn(|i| w.word(at + 4 * i as u32))
}

fn set_words<W: SolidWords + ?Sized>(w: &mut W, at: u32, values: &[u32]) {
    for (i, value) in values.iter().enumerate() {
        w.set_word(at + 4 * i as u32, *value);
    }
}

fn set_mat3<W: SolidWords + ?Sized>(w: &mut W, at: u32, m: &Mat3) {
    for (i, value) in m.iter().flatten().enumerate() {
        set_f(w, at + 4 * i as u32, *value);
    }
}

/// A frame build of the hinged definition ([`hinge_axes`]): `CHingedRigidBody::VfE070` (0x51e070) on the windows of
/// `frame`. It stores `e`, then reads `f[9]` (the word after `f`: the
/// second call's is `e[0]`, which that store has just written), and stores `f` and `d`. The asm stores `f` before it reads
/// `f[9]` and reads `a` after that; `a` is read here before `f` is stored, which changes nothing: the windows don't overlap.
pub fn build_hinge_axes(mem: &mut Mem, frame: &AxesHandles) {
    let axes = hinge_axes::axes(mem.f32s(frame.direction), vec3(mem, frame.reference));
    set_mat3(mem, frame.axes, &axes);
    let tail = mem.f32(frame.inverse_axes + 36);
    let (inverse_origin, inverse_axes) = hinge_axes::inverse(vec3(mem, frame.origin), &axes, tail);
    set_f32s(mem, frame.inverse_axes, &inverse_axes);
    set_f32s(mem, frame.inverse_origin, &inverse_origin);
}

fn set_f32s(mem: &mut Mem, at: u32, values: &[f32]) {
    for (i, value) in values.iter().enumerate() {
        mem.set_f32(at + 4 * i as u32, *value);
    }
}

fn load_window<W: SolidWords + ?Sized>(w: &W, at: u32) -> [u32; 3] {
    words(w, at)
}

/// The limit object the flag call is made on.
pub fn limit_object(this: u32) -> u32 {
    this + RATE_TWEAK
}

/// Stores the walk vector `SimE1D0` builds in the frame (`PivotCalls::store_vector`): three words.
pub fn store_walk_vector(mem: &mut Mem, at: u32, words: [u32; 3]) {
    for (i, word) in words.into_iter().enumerate() {
        mem.set_u32(at + 4 * i as u32, word);
    }
}

/// `SimCFF0`'s scratch in its frame (`base`, the frame's 16-aligned base): the copy of the car's vector and the two
/// walks' outputs.
pub fn slip_frame(base: u32) -> SlipHandles {
    SlipHandles { vector_copy: base - 0x20, face_normal: base - 0x50, velocity: base - 0x60 }
}

/// `SimE1D0`'s scratch in its frame: the walk vector, the first walk's output, the compose's scratch (the third walk's
/// output, with the compose's output 0x10 on).
pub fn pivot_frame(base: u32, this: u32) -> PivotHandles {
    PivotHandles {
        vector: base - 0x50,
        acceleration: base - 0x40,
        angular_acceleration: this + HINGE_ANGULAR_ACCELERATION,
        angular_velocity: base - 0x30,
        lever: base - 0x20,
    }
}

/// `SimEAD0`'s vote vectors in its frame (the two words the vote writes, 16 bytes each).
pub fn solve_frame(base: u32) -> ContactHandles {
    ContactHandles { force: base - 0x20, torque: base - 0x80 }
}

/// The tweak objects of the hinge rate and the angle (`NTweak::CBase`), which `SimF950` marks dirty.
pub fn rate_tweak(this: u32) -> u32 {
    this + RATE_TWEAK
}

pub fn angle_tweak(this: u32) -> u32 {
    this + ANGLE_TWEAK
}

/// The angular velocity vector `SimF950` scales into. The asm tests the address (`this + 0x180`), so the vector is absent
/// only when `this` is -0x180.
pub fn scaled_vector(this: u32) -> u32 {
    if this.wrapping_add(0x180) != 0 {
        this + HINGE_ANGULAR_VELOCITY
    } else {
        0
    }
}

/// The hinged body's position (`this + 0x140`), which `E01Vec4::CopyFrom` returns.
pub fn position_at(this: u32) -> u32 {
    this + HINGE_POSITION
}

/// The definition's limit block `idx` (any index: the asm's `idx * 0x60` wraps).
fn limit_block<W: SolidWords + ?Sized>(w: &W, def: u32, idx: u32) -> LimitSpring {
    let block = def.wrapping_add(LIMIT_BLOCK).wrapping_add(LIMIT_STRIDE.wrapping_mul(idx));
    LimitSpring {
        kind: w.word(block + LIMIT_KIND),
        stiffness: f(w, block + LIMIT_STIFFNESS),
        damping: f(w, block + LIMIT_DAMPING),
        max_displacement: f(w, block + LIMIT_MAX_DISPLACEMENT),
        span: f(w, block + LIMIT_SPAN),
    }
}

impl HingeStore for SolidView<'_> {
    fn body_address(&self, body: EntityId) -> u32 {
        self.entities().address(body)
    }

    fn hinge_link(&self, body: EntityId) -> u32 {
        let this = self.entities().address(body);
        self.word(this + HINGE_LINK)
    }

    fn hinge_definition(&self, body: EntityId) -> u32 {
        let this = self.entities().address(body);
        self.word(this + HINGE_DEF)
    }

    /// `*(this+0x650) != 0` makes `SimEAD0` return at once.
    fn hinge_linked(&self, body: EntityId) -> bool {
        let this = self.entities().address(body);
        self.word(self.word(this + HINGE_LINK)) != 0
    }

    /// `SimEAD0` solves only for a body with an owner car (the held owner id).
    fn hinge_owned(&self, body: EntityId) -> bool {
        self.entities().owner(body).is_some()
    }

    fn load_hinge_limits(&self, def: u32) -> [LimitSpring; 2] {
        std::array::from_fn(|i| limit_block(self, def, i as u32))
    }

    /// The hinge state of the body: its limit states, angle and rate (the held own words).
    fn load_hinge_state(&self, body: EntityId) -> HingeState {
        let held = self.entities().solid(body).expect("hinged body not held");
        HingeState {
            spring_position: held.own(Hinged::spring_position),
            angle: held.own(Hinged::angle),
            rate: held.own(Hinged::rate),
        }
    }

    fn body_limits(&self, body: EntityId) -> [LimitSpring; 2] {
        let this = self.entities().address(body);
        self.load_hinge_limits(self.word(this + HINGE_DEF))
    }

    fn store_limit_positions(&mut self, body: EntityId, values: [f32; 2]) {
        let held = self.entities().solid(body).expect("hinged body not held");
        held.set_own(Hinged::spring_position, values);
    }

    fn hinge_angle(&self, body: EntityId) -> f32 {
        self.entities().solid(body).expect("hinged body not held").own(Hinged::angle)
    }

    /// The rotation block of the hinge angle, nine words row by row (the held own word).
    fn store_rotation_block(&mut self, body: EntityId, block: &RotationBlock) {
        let mut flat = [0.0; 9];
        for (i, value) in block.rows.iter().flatten().enumerate() {
            flat[i] = *value;
        }
        self.entities().solid(body).expect("hinged body not held").set_own(Hinged::rotation, flat);
    }

    /// The inputs of `CHingedRigidBody::SimCFF0` (0x51cff0): the body as an address for the walks, the car from the
    /// held owner id.
    fn slip_input(&self, body: EntityId) -> SlipInput {
        let this = self.entities().address(body);
        let def = self.word(this + HINGE_DEF);
        let car = self.entities().owner(body).map_or(0, |id| self.entities().address(id));
        let state = car_body::layout::state_address(car);
        SlipInput {
            body: this,
            face_normal_bf: def + DEF_FACE_NORMAL_BF,
            car,
            state,
            identity: self.word(ROOT_IDENTITY),
            car_vector: state + STATE_VECTOR,
            position: vec3(self, this + HINGE_POSITION),
            composed_hinge_point: vec3(self, def + DEF_COMPOSED_HINGE_POINT),
            face_area: f(self, def + DEF_FACE_AREA),
            hinge_axis_rf: vec3(self, def + DEF_HINGE_AXIS_RF),
        }
    }

    fn car_speed(&self, state: u32) -> f32 {
        f(self, state + STATE_SPEED)
    }

    /// The inputs `SimE1D0` reads (`PivotInput`). The probe and the compose's `a` are taken only when their gate word's
    /// address is nonzero, as the asm tests the address (`leal`/`testl`), not the memory.
    fn pivot_input(&self, body: EntityId) -> PivotInput {
        let this = self.entities().address(body);
        let def = self.word(this + HINGE_DEF);
        let car = self.entities().owner(body).map_or(0, |id| self.entities().address(id));
        PivotInput {
            identity: self.word(ROOT_IDENTITY),
            car,
            car_acceleration_xy: [self.word(car + CAR_ACCELERATION), self.word(car + CAR_ACCELERATION + 4)],
            car_acceleration_z: f(self, car + CAR_ACCELERATION_Z),
            car_angular_acceleration: car + CAR_ANGULAR_ACCELERATION,
            car_angular_velocity: if car + CAR_ANGULAR_VELOCITY_TWEAK != 0 { car + CAR_ANGULAR_VELOCITY } else { 0 },
            hinge_point_rf: if def + DEF_HINGE_POINT_RF_TWEAK != 0 { def + DEF_HINGE_POINT_RF } else { 0 },
            hinge_axis_rf: vec3(self, def + DEF_HINGE_AXIS_RF),
        }
    }

    /// Stores `SimE1D0`'s pivot and settle value (the held own words).
    fn store_pivot(&mut self, body: EntityId, pivot: &Pivot) {
        let held = self.entities().solid(body).expect("hinged body not held");
        held.set_own(Hinged::point_acceleration, pivot.hinge_point_acceleration);
        held.set_own(Hinged::frame_angular_acceleration, pivot.frame_angular_acceleration);
    }

    fn settle_axis(&self, body: EntityId) -> u32 {
        let this = self.entities().address(body);
        let def = self.word(this + HINGE_DEF);
        if def.wrapping_add(DEF_HINGE_AXIS_RF_TWEAK) == 0 {
            0
        } else {
            def.wrapping_add(DEF_HINGE_AXIS_RF)
        }
    }

    /// The definition's `+0x4bc` (`b0`) and `+0x16c` (`mass`), read before `SimE1D0`.
    fn solve_entry_terms(&self, body: EntityId) -> EntryTerms {
        let this = self.entities().address(body);
        let def = self.word(this + HINGE_DEF);
        EntryTerms { inertia: f(self, def + DEF_INERTIA), inverse_mass: f(self, def + DEF_INVERSE_MASS) }
    }

    /// The solve's inputs, read after `SimE1D0` (the rotation, point, angle, rate and settle from the held own words).
    fn solve_terms(&self, body: EntityId) -> SolveTerms {
        let this = self.entities().address(body);
        let def = self.word(this + HINGE_DEF);
        let held = self.entities().solid(body).expect("hinged body not held");
        let rotation9: [f32; 9] = held.own(Hinged::rotation);
        let hinge_rotation = [
            [rotation9[0], rotation9[1], rotation9[2]],
            [rotation9[3], rotation9[4], rotation9[5]],
            [rotation9[6], rotation9[7], rotation9[8]],
        ];
        SolveTerms {
            axes_rf: mat3(self, def + DEF_AXES_RF),
            hinge_rotation,
            hinge_point_acceleration: held.own(Hinged::point_acceleration),
            inverse_origin_bf: vec3(self, def + DEF_INVERSE_ORIGIN_BF),
            hinge_axis_rf: vec3(self, def + DEF_HINGE_AXIS_RF),
            hinge_axis_bf: vec3(self, def + DEF_HINGE_AXIS_BF),
            hinge_point_bf: vec3(self, def + DEF_HINGE_POINT_BF),
            default_angle: f(self, def + DEF_DEFAULT_ANGLE),
            spring_rate: f(self, def + DEF_SPRING_RATE),
            damping: f(self, def + DEF_DAMPING),
            angle: held.own(Hinged::angle),
            rate: held.own(Hinged::rate),
            frame_angular_acceleration: held.own(Hinged::frame_angular_acceleration),
        }
    }

    /// The solve's value (the held own word).
    fn store_solved(&mut self, body: EntityId, value: f32) {
        self.entities().solid(body).expect("hinged body not held").set_own(Hinged::solved, value);
    }

    /// The inputs of `CHingedRigidBody::SimD860` (0x51d860): the car from the held owner id, the rotation's second row
    /// from the held own word.
    fn offset_input(&self, body: EntityId) -> OffsetInput {
        let this = self.entities().address(body);
        let def = self.word(this + HINGE_DEF);
        let held = self.entities().solid(body).expect("hinged body not held");
        let rotation: [f32; 9] = held.own(Hinged::rotation);
        OffsetInput {
            identity: self.word(ROOT_IDENTITY),
            car: self.entities().owner(body).map_or(0, |id| self.entities().address(id)),
            rotation_row: [rotation[3], rotation[4], rotation[5]],
            axes_rf: mat3(self, def + DEF_AXES_RF),
            offset: vec3(self, this + HINGE_OFFSET),
        }
    }

    /// The body and definition words `SimEFE0` reads or writes (`RefreshState`): the held own words via `get`, the
    /// rest as the body is in memory now.
    fn hinge_refresh_state(&self, body: EntityId) -> RefreshState {
        let this = self.entities().address(body);
        let def = self.word(this + HINGE_DEF);
        let link_address = self.word(this + HINGE_LINK);
        let held = self.entities().solid(body).expect("hinged body not held");
        RefreshState {
            unlocked: self.word(def + DEF_UNLOCKED),
            definition_angle_block: words(self, def + DEF_ANGLE_BLOCK),
            max_angle: self.word(def + DEF_MAX_ANGLE),
            min_angle: self.word(def + DEF_MIN_ANGLE),
            definition_spring_position: [
                self.word(def + DEF_SPRING_POSITION_A),
                self.word(def + DEF_SPRING_POSITION_B),
            ],
            hinge_point_bf: words(self, def + DEF_HINGE_POINT_BF),
            link_address,
            link_flag: self.word(link_address),
            grid: self.word(this + HINGE_GRID),
            dirty: self.word(this + HINGE_DIRTY_TWEAK + 8),
            dirty_counter: self.word(this + HINGE_DIRTY_COUNTER),
            angle_block: words(self, this + HINGE_ANGLE_BLOCK),
            spring_position: held.own::<[f32; 2]>(Hinged::spring_position).map(f32::to_bits),
            position: words(self, this + HINGE_POSITION),
            position_copy: words(self, this + HINGE_POSITION_COPY),
            orientation: words(self, this + HINGE_ORIENTATION),
            orientation_copy: words(self, this + HINGE_ORIENTATION_COPY),
            offset: words(self, this + HINGE_OFFSET),
            offset_copy: held.own::<[f32; 4]>(Hinged::offset_copy).map(f32::to_bits),
            offset_result_copy: held.own::<[f32; 4]>(Hinged::offset_result_copy).map(f32::to_bits),
        }
    }

    /// Writes the words `SimEFE0` changes: the flag, the CBase and its counter, the angle block, the limit words and the
    /// copies.
    fn store_hinge_refresh_state(&mut self, body: EntityId, state: &RefreshState) {
        let this = self.entities().address(body);
        self.set_word(state.link_address, state.link_flag);
        set_words(self, this + HINGE_DIRTY_TWEAK + 8, &[state.dirty]);
        set_words(self, this + HINGE_DIRTY_COUNTER, &[state.dirty_counter]);
        set_words(self, this + HINGE_ANGLE_BLOCK, &state.angle_block);
        set_words(self, this + HINGE_POSITION_COPY, &state.position_copy);
        set_words(self, this + HINGE_ORIENTATION_COPY, &state.orientation_copy);
        let held = self.entities().solid(body).expect("hinged body not held");
        held.set_own(Hinged::spring_position, state.spring_position.map(f32::from_bits));
        held.set_own(Hinged::offset_copy, state.offset_copy.map(f32::from_bits));
        held.set_own(Hinged::offset_result_copy, state.offset_result_copy.map(f32::from_bits));
    }

    /// The addresses `SimEFE0` passes to its calls: the definition's blocks (the `VfE070` pointers, `BodyCompose`'s `a` and
    /// output) and the body's car (from the held owner id). `offset_result` is the caller's scratch vector for `SimD860`.
    fn refresh_handles(&self, body: EntityId, offset_result: u32) -> RefreshHandles {
        let this = self.entities().address(body);
        let def = self.word(this + HINGE_DEF);
        RefreshHandles {
            body: this,
            car: self.entities().owner(body).map_or(0, |id| self.entities().address(id)),
            first_axes: [
                def + DEF_HINGE_POINT_RF,
                def + DEF_HINGE_AXIS_RF,
                def + DEF_ZERO_AXIS_RF,
                def + DEF_INVERSE_ORIGIN_RF,
                def + DEF_AXES_RF,
                def + DEF_INVERSE_AXES_RF,
            ],
            second_axes: [
                def + DEF_HINGE_POINT_BF,
                def + DEF_HINGE_AXIS_BF,
                def + DEF_ZERO_AXIS_BF,
                def + DEF_INVERSE_ORIGIN_BF,
                def + DEF_AXES_BF,
                def + DEF_INVERSE_AXES_BF,
            ],
            compose_input: def + DEF_HINGE_POINT_RF,
            compose_output: def + DEF_COMPOSED_HINGE_POINT,
            offset_out: offset_result,
        }
    }

    /// The addresses `SimD160` passes to its calls: the car from the held owner id, the body as an address.
    fn pose_handles(&self, body: EntityId) -> PoseHandles {
        let this = self.entities().address(body);
        let def = self.word(this + HINGE_DEF);
        PoseHandles {
            car: self.entities().owner(body).map_or(0, |id| self.entities().address(id)),
            hinge_point_rf: def + DEF_HINGE_POINT_RF,
            hinge_axis_rf: def + DEF_HINGE_AXIS_RF,
            identity: self.word(ROOT_IDENTITY),
            transformed_hinge_point: this + HINGE_OFFSET,
            carried_hinge_axis: this + HINGE_CARRIED_AXIS,
            body: this,
            frame_matrix: this + Hinged::frame_matrix.at,
            quaternion_out: this + HINGE_ORIENTATION,
        }
    }

    /// The definition's frame words, and the body's block and position: the matrices and rotation from the held own
    /// words, the position as it is in memory now (`SimD160`'s reads).
    fn pose_state(&self, body: EntityId) -> PoseState {
        let this = self.entities().address(body);
        let def = self.word(this + HINGE_DEF);
        let held = self.entities().solid(body).expect("hinged body not held");
        let orientation9: [f32; 9] = held.own(Hinged::orientation_matrix);
        let frame9: [f32; 9] = held.own(Hinged::frame_matrix);
        let rotation9: [f32; 9] = held.own(Hinged::rotation);
        let mat_of =
            |flat: [f32; 9]| [[flat[0], flat[1], flat[2]], [flat[3], flat[4], flat[5]], [flat[6], flat[7], flat[8]]];
        PoseState {
            definition: PoseDefinition {
                composed_hinge_point: vec3(self, def + DEF_COMPOSED_HINGE_POINT),
                inverse_origin_bf: vec3(self, def + DEF_INVERSE_ORIGIN_BF),
                axes_rf: mat3(self, def + DEF_AXES_RF),
                inverse_axes_bf: mat3(self, def + DEF_INVERSE_AXES_BF),
            },
            body: PoseBody {
                orientation_matrix: mat_of(orientation9),
                frame_matrix: mat_of(frame9),
                hinge_rotation: mat_of(rotation9),
            },
            position: floats(self, this + HINGE_POSITION),
        }
    }

    /// Writes the body's products and its position (`SimD160`'s stores): the matrices via the held own words.
    /// `hinge_rotation` is not written: the port does not change it.
    fn store_pose_state(&mut self, body: EntityId, state: &PoseState) {
        let this = self.entities().address(body);
        let held = self.entities().solid(body).expect("hinged body not held");
        let flat_of =
            |m: [[f32; 3]; 3]| [m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2]];
        held.set_own(Hinged::orientation_matrix, flat_of(state.body.orientation_matrix));
        held.set_own(Hinged::frame_matrix, flat_of(state.body.frame_matrix));
        for (i, value) in state.position.iter().enumerate() {
            set_f(self, this + HINGE_POSITION + 4 * i as u32, *value);
        }
    }

    fn limit_inputs(&self, body: EntityId) -> Limits {
        let this = self.entities().address(body);
        let tweak = self.word(this + HINGE_DEF);
        let held = self.entities().solid(body).expect("hinged body not held");
        Limits {
            angle: held.own(Hinged::angle),
            rate: held.own(Hinged::rate),
            restitution: f(self, tweak + DEF_RESTITUTION),
            max_angle: load_window(self, tweak + DEF_MAX_ANGLE_RECORD),
            min_angle: load_window(self, tweak + DEF_MIN_ANGLE_RECORD),
        }
    }

    fn store_limit_window(&mut self, body: EntityId, window: [u32; 3]) {
        let this = self.entities().address(body);
        for (i, word) in window.into_iter().enumerate() {
            self.set_word(this + HINGE_ANGLE_BLOCK + 4 * i as u32, word);
        }
    }

    fn store_limit_rate(&mut self, body: EntityId, rate: f32) {
        self.entities().solid(body).expect("hinged body not held").set_own(Hinged::rate, rate);
    }

    fn advance_input(&self, body: EntityId) -> AdvanceInput {
        let held = self.entities().solid(body).expect("hinged body not held");
        AdvanceInput { solved: held.own(Hinged::solved), rate: held.own(Hinged::rate), angle: held.own(Hinged::angle) }
    }

    fn store_rate(&mut self, body: EntityId, rate: f32) {
        self.entities().solid(body).expect("hinged body not held").set_own(Hinged::rate, rate);
    }

    fn store_angle(&mut self, body: EntityId, angle: f32) {
        self.entities().solid(body).expect("hinged body not held").set_own(Hinged::angle, angle);
    }

    fn rate_axis(&self, body: EntityId) -> u32 {
        let this = self.entities().address(body);
        self.word(this + HINGE_DEF) + DEF_HINGE_AXIS_RF
    }

    fn clear_linear_velocity(&mut self, body: EntityId) {
        let this = self.entities().address(body);
        self.set_words4(this + HINGE_LINEAR_VELOCITY, [0; 4]);
    }

    /// The payload's reads: the key, the rotation block's vector (+0x100, or 0 when the address is -0xf0) and the
    /// position (+0x140).
    fn state_payload(&self, body: EntityId) -> StatePayload {
        let this = self.entities().address(body);
        let orientation_at = if this.wrapping_add(0xF0) != 0 { this + HINGE_ORIENTATION } else { 0 };
        StatePayload {
            key: self.word(this + HINGE_KEY),
            orientation: floats(self, orientation_at),
            position: floats(self, this + HINGE_POSITION),
        }
    }

    /// The key, the orientation at +0x20, then the position (`E01Vec4::CopyFrom`) at +0x14, which overwrites the
    /// orientation's first lane (+0x20). The padding words are not written, as the original does not write them.
    fn store_state_payload(&mut self, sig: u32, payload: &StatePayload) {
        self.set_word(sig, payload.key);
        self.set_words4(sig + 0x20, payload.orientation.map(f32::to_bits));
        self.set_words4(sig + 0x14, payload.position.map(f32::to_bits));
    }

    fn state_signal(&self) -> u32 {
        physics_core::layout::signal_manager(self.mem()) + STATE_SIGNAL
    }
}
