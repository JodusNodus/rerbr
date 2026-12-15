//! `CHingedRigidBody`'s words: the limit, slip, pivot, signal, solve, `SimDB40`/`SimD860`/`SimEFE0`/`SimD160`
//! inputs and stores, the limit update, `SimF950` and the scratch of the hinge step in the original's frames.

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
use crate::rigid_body::layout::{HeldSolid, SolidView, SolidWords};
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
/// The owner car (`CCar*`, +0x3d0), held as the entity's owner id (`Entities::owner`).
pub(super) const HINGE_OWNER: u32 = 0x3D0;
/// The angle's tweak object (+0x3f0, `NTweak::CBase`) and the angle block from its +4 (the window the end stops take),
/// and the rate's tweak object (+0x400, also the limit object the flag call is made on). The angle and the rate
/// themselves are [`Hinged`] fields.
const ANGLE_TWEAK: u32 = 0x3F0;
const HINGE_ANGLE_BLOCK: u32 = 0x3F4;
const RATE_TWEAK: u32 = 0x400;
/// The body's offset vector (+0x5c0, the meaning is unknown: `SimD860`'s offset, also the transformed hinge point of the
/// pose).
const HINGE_OFFSET: u32 = 0x5C0;
/// The hinge axis carried into the car's frame (`SimD160`'s second walk output, `MB560`'s).
const HINGE_CARRIED_AXIS: u32 = 0x5F0;
/// The car's angular acceleration in the body (+0x610, the pivot's second walk output).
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
    /// positions, the angle block and the angle and the rate (the values of their NTweak reals and the block's two
    /// words — the second is the angle tweak's dirty word, held with the block; the headers stay on the image), the
    /// pose's matrices, the hinge rotation, the refresh's copies, the pivot's outputs and the solve's
    /// value, the walks' outputs (`Xform8130`'s `+0x5c0`, `MB560`'s `+0x5f0` and `+0x610`: the hosts walk on the image at
    /// the address, then the result is taken into the held words, `Hinged::walk_out`) and the link pointer. Held with
    /// the body's solid (`rigid_body::layout::Solids`). On the image: the owner and definition pointers.
    pub struct Hinged, size 0x660 {
        spring_position @ 0x3e8: [f32; 2],
        angle_block @ 0x3f4: [u32; 2],
        angle @ 0x3fc: f32,
        rate_dirty @ 0x408: u32,
        rate @ 0x40c: f32,
        orientation_matrix @ 0x550: [[f32; 3]; 3],
        frame_matrix @ 0x574: [[f32; 3]; 3],
        rotation @ 0x598: [[f32; 3]; 3],
        offset @ 0x5c0: [f32; 4],
        offset_copy @ 0x5d0: [f32; 4],
        offset_result_copy @ 0x5e0: [f32; 4],
        carried_axis @ 0x5f0: [f32; 4],
        point_acceleration @ 0x600: [f32; 3],
        angular_acceleration @ 0x610: [f32; 4],
        frame_angular_acceleration @ 0x620: f32,
        solved @ 0x624: f32,
        link @ 0x650: u32,
    }
}

/// `CHingedRigidBody::Set650` (0x51da50): stores `link` at `at + 0x650`.
pub fn set_hinge_link<W: SolidWords + ?Sized>(w: &mut W, at: u32, link: u32) {
    w.set_word(at + HINGE_LINK, link);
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

/// The car state's speed (`state + 0xc00`), as the image holds it (not held).
pub fn car_speed(mem: &Mem, state: u32) -> f32 {
    mem.f32(state + STATE_SPEED)
}

/// A hinged body's definition (`CHingedRigidBody::CDef`) as a step reads it, held read only with the step's
/// definitions (`store::defs`): the limit springs and their positions, the frame vectors and the two frame
/// builds' matrices, the composed hinge point, the angle words and the solve's scalars. The matrices and the
/// composed point are written by the frame builds at the boot's refresh (`SimEFE0`, `UpdateMrr`'s wiring), before
/// the capture at `Typed::finish_boot`; no step writes them (the refresh runs at the boot and the seed only).
#[derive(Clone, Debug, PartialEq)]
pub struct HingeDef {
    pub inverse_mass: f32,
    pub inertia: f32,
    pub limits: [LimitSpring; 2],
    /// The limit springs' second members' position words (`DEF_SPRING_POSITION_A/B`), as bits.
    pub spring_positions: [u32; 2],
    pub face_area: f32,
    /// The face normal in the body frame, four lanes (the slip's first carry takes the vector whole).
    pub face_normal_bf: [f32; 4],
    /// The hinge axis in the reference frame, four lanes (the advance's scaled vector reads the fourth).
    pub hinge_axis_rf: [f32; 4],
    pub hinge_axis_bf: [f32; 3],
    pub hinge_point_rf: [f32; 4],
    pub hinge_point_bf: [f32; 4],
    pub inverse_origin_bf: [f32; 3],
    pub composed_hinge_point: [f32; 4],
    pub axes_rf: [[f32; 3]; 3],
    pub inverse_axes_bf: [[f32; 3]; 3],
    /// `DEF_ANGLE_BLOCK`'s three words (the last is the default angle).
    pub angle_block: [u32; 3],
    pub max_angle_record: [u32; 3],
    pub min_angle_record: [u32; 3],
    pub max_angle: u32,
    pub min_angle: u32,
    pub default_angle: f32,
    pub restitution: f32,
    pub spring_rate: f32,
    pub damping: f32,
    pub unlocked: u32,
}

impl HingeDef {
    /// The definition at `def`, its words read by `word` (the boot capture's mem, or a view's sustained reads
    /// before the capture lands: the boot's refresh reads the matrices it has just built there).
    pub fn lift(word: impl Fn(u32) -> u32, def: u32) -> Self {
        let w = |off: u32| word(def + off);
        let f = |off: u32| f32::from_bits(w(off));
        let vec4 = |off: u32| std::array::from_fn(|k| f(off + 4 * k as u32));
        let vec3 = |off: u32| std::array::from_fn(|k| f(off + 4 * k as u32));
        let mat3 = |off: u32| std::array::from_fn(|r| vec3(off + 12 * r as u32));
        let limit = |i: u32| {
            let block = LIMIT_BLOCK + LIMIT_STRIDE * i;
            LimitSpring {
                kind: w(block + LIMIT_KIND),
                stiffness: f(block + LIMIT_STIFFNESS),
                damping: f(block + LIMIT_DAMPING),
                max_displacement: f(block + LIMIT_MAX_DISPLACEMENT),
                span: f(block + LIMIT_SPAN),
            }
        };
        HingeDef {
            inverse_mass: f(DEF_INVERSE_MASS),
            inertia: f(DEF_INERTIA),
            limits: [limit(0), limit(1)],
            spring_positions: [w(DEF_SPRING_POSITION_A), w(DEF_SPRING_POSITION_B)],
            face_area: f(DEF_FACE_AREA),
            face_normal_bf: vec4(DEF_FACE_NORMAL_BF),
            hinge_axis_rf: vec4(DEF_HINGE_AXIS_RF),
            hinge_axis_bf: vec3(DEF_HINGE_AXIS_BF),
            hinge_point_rf: vec4(DEF_HINGE_POINT_RF),
            hinge_point_bf: vec4(DEF_HINGE_POINT_BF),
            inverse_origin_bf: vec3(DEF_INVERSE_ORIGIN_BF),
            composed_hinge_point: vec4(DEF_COMPOSED_HINGE_POINT),
            axes_rf: mat3(DEF_AXES_RF),
            inverse_axes_bf: mat3(DEF_INVERSE_AXES_BF),
            angle_block: std::array::from_fn(|k| w(DEF_ANGLE_BLOCK + 4 * k as u32)),
            max_angle_record: std::array::from_fn(|k| w(DEF_MAX_ANGLE_RECORD + 4 * k as u32)),
            min_angle_record: std::array::from_fn(|k| w(DEF_MIN_ANGLE_RECORD + 4 * k as u32)),
            max_angle: w(DEF_MAX_ANGLE),
            min_angle: w(DEF_MIN_ANGLE),
            default_angle: f(DEF_DEFAULT_ANGLE),
            restitution: f(DEF_RESTITUTION),
            spring_rate: f(DEF_SPRING_RATE),
            damping: f(DEF_DAMPING),
            unlocked: w(DEF_UNLOCKED),
        }
    }
}

/// The hinged bodies' definitions in `entities`, captured at the boot's end (after `UpdateMrr`'s refresh built
/// their frames): each definition once, by its address.
pub fn capture_defs(mem: &Mem, entities: &super::table::Entities) -> Vec<crate::store::defs::Held<HingeDef>> {
    let mut out: Vec<crate::store::defs::Held<HingeDef>> = Vec::new();
    for id in entities.ids() {
        if entities.kind(id) != crate::entities::layout::Kind::Body(crate::entities::layout::Body::Hinged) {
            continue;
        }
        let def = entities.word(mem, entities.address(id) + HINGE_DEF);
        if def != 0 && !out.iter().any(|h| h.at == def) {
            out.push(crate::store::defs::Held { at: def, def: HingeDef::lift(|at| mem.u32(at), def) });
        }
    }
    out
}

/// The hinged body's held words.
fn hinged<'a>(s: &SolidView<'a>, body: EntityId) -> &'a HeldSolid {
    s.entities().solid(body).expect("a hinged body is held")
}

/// The hinged body's owner car, 0 for none.
fn owner_car(s: &SolidView, body: EntityId) -> u32 {
    s.entities().owner(body).map_or(0, |car| s.entities().address(car))
}

impl SolidView<'_> {
    /// The definition of `body`: the held decoded definition where the view holds it, else lifted from the
    /// sustained words (the boot's refresh, before the capture: its frame builds' writes are read back there).
    fn hinge_def(&self, body: EntityId) -> HingeDef {
        let def = self.word(self.body_address(body) + HINGE_DEF);
        if let Some(held) = self.hinge_defs().and_then(|list| list.iter().find(|held| held.at == def)) {
            return held.def.clone();
        }
        HingeDef::lift(|at| self.word(at), def)
    }
}

impl HingeStore for SolidView<'_> {
    fn body_address(&self, body: EntityId) -> u32 {
        self.entities().address(body)
    }

    fn hinge_link(&self, body: EntityId) -> u32 {
        let this = self.body_address(body);
        self.word(this + HINGE_LINK)
    }

    fn hinge_definition(&self, body: EntityId) -> u32 {
        let this = self.body_address(body);
        self.word(this + HINGE_DEF)
    }

    /// `*(this+0x650) != 0` makes `SimEAD0` return at once.
    fn hinge_linked(&self, body: EntityId) -> bool {
        let this = self.body_address(body);
        let link = self.word(this + HINGE_LINK);
        self.link_target_word(link).unwrap_or_else(|| self.word(link)) != 0
    }

    /// `SimEAD0` solves only for a body with an owner car (the held owner id).
    fn hinge_owned(&self, body: EntityId) -> bool {
        self.entities().owner(body).is_some()
    }

    /// The hinge state of the body: its limit states, angle and rate (the held own words).
    fn load_hinge_state(&self, body: EntityId) -> HingeState {
        let held = hinged(self, body);
        HingeState {
            spring_position: held.own(Hinged::spring_position),
            angle: held.own(Hinged::angle),
            rate: held.own(Hinged::rate),
        }
    }

    fn body_limits(&self, body: EntityId) -> [LimitSpring; 2] {
        self.hinge_def(body).limits
    }

    fn store_limit_positions(&mut self, body: EntityId, values: [f32; 2]) {
        let held = hinged(self, body);
        held.set_own(Hinged::spring_position, values);
    }

    fn hinge_angle(&self, body: EntityId) -> f32 {
        hinged(self, body).own(Hinged::angle)
    }

    /// The rotation block of the hinge angle, nine words row by row (the held own word).
    fn store_rotation_block(&mut self, body: EntityId, block: &RotationBlock) {
        hinged(self, body).set_own(Hinged::rotation, block.rows);
    }

    /// The inputs of `CHingedRigidBody::SimCFF0` (0x51cff0): the body as an address for the walks, the car from the
    /// held owner id.
    fn slip_input(&self, body: EntityId) -> SlipInput {
        let this = self.body_address(body);
        let d = self.hinge_def(body);
        let car = owner_car(self, body);
        let state = car_body::layout::state_address(car);
        SlipInput {
            body: this,
            face_normal_bf: d.face_normal_bf,
            car,
            state,
            identity: super::frames::identity_root(),
            car_vector: state + STATE_VECTOR,
            position: vec3(self, this + HINGE_POSITION),
            composed_hinge_point: [d.composed_hinge_point[0], d.composed_hinge_point[1], d.composed_hinge_point[2]],
            face_area: d.face_area,
            hinge_axis_rf: [d.hinge_axis_rf[0], d.hinge_axis_rf[1], d.hinge_axis_rf[2]],
        }
    }

    fn car_speed(&self, state: u32) -> f32 {
        // The car's speed-before word from its held state where the view holds the car (the slip
        // reads the word `set_speed_pre` wrote this step), else the image's at the state object.
        self.car()
            .and_then(|own| {
                own.read(state.wrapping_sub(crate::car_body::layout::STATE), crate::car_body::layout::slot::speed_pre)
            })
            .unwrap_or_else(|| f(self, state + STATE_SPEED))
    }

    /// The inputs `SimE1D0` reads (`PivotInput`). The probe and the compose's `a` are taken only when their gate word's
    /// address is nonzero, as the asm tests the address (`leal`/`testl`), not the memory.
    fn pivot_input(&self, body: EntityId) -> PivotInput {
        let this = self.body_address(body);
        let def = self.word(this + HINGE_DEF);
        let d = self.hinge_def(body);
        let car = owner_car(self, body);
        // The gate tests the address, not the memory.
        let hinge_point_rf = (def.wrapping_add(DEF_HINGE_POINT_RF_TWEAK) != 0).then_some(d.hinge_point_rf);
        let axis = d.hinge_axis_rf;
        PivotInput {
            identity: super::frames::identity_root(),
            car,
            car_acceleration_xy: [self.word(car + CAR_ACCELERATION), self.word(car + CAR_ACCELERATION + 4)],
            car_acceleration_z: f(self, car + CAR_ACCELERATION_Z),
            car_angular_acceleration: car + CAR_ANGULAR_ACCELERATION,
            car_angular_velocity: if car + CAR_ANGULAR_VELOCITY_TWEAK != 0 { car + CAR_ANGULAR_VELOCITY } else { 0 },
            hinge_point_rf,
            hinge_axis_rf: [axis[0], axis[1], axis[2]],
        }
    }

    /// Stores `SimE1D0`'s pivot and settle value (the held own words).
    fn store_pivot(&mut self, body: EntityId, pivot: &Pivot) {
        let held = hinged(self, body);
        held.set_own(Hinged::point_acceleration, pivot.hinge_point_acceleration);
        held.set_own(Hinged::frame_angular_acceleration, pivot.frame_angular_acceleration);
    }

    fn settle_axis(&self, body: EntityId) -> u32 {
        let this = self.body_address(body);
        let def = self.word(this + HINGE_DEF);
        if def.wrapping_add(DEF_HINGE_AXIS_RF_TWEAK) == 0 {
            0
        } else {
            def.wrapping_add(DEF_HINGE_AXIS_RF)
        }
    }

    /// The definition's `+0x4bc` (`b0`) and `+0x16c` (`mass`), read before `SimE1D0`.
    fn solve_entry_terms(&self, body: EntityId) -> EntryTerms {
        let d = self.hinge_def(body);
        EntryTerms { inertia: d.inertia, inverse_mass: d.inverse_mass }
    }

    /// The solve's inputs, read after `SimE1D0` (the rotation, point, angle, rate and settle from the held own words).
    fn solve_terms(&self, body: EntityId) -> SolveTerms {
        let d = self.hinge_def(body);
        let held = hinged(self, body);
        SolveTerms {
            axes_rf: d.axes_rf,
            hinge_rotation: held.own(Hinged::rotation),
            hinge_point_acceleration: held.own(Hinged::point_acceleration),
            inverse_origin_bf: d.inverse_origin_bf,
            hinge_axis_rf: [d.hinge_axis_rf[0], d.hinge_axis_rf[1], d.hinge_axis_rf[2]],
            hinge_axis_bf: d.hinge_axis_bf,
            hinge_point_bf: [d.hinge_point_bf[0], d.hinge_point_bf[1], d.hinge_point_bf[2]],
            default_angle: d.default_angle,
            spring_rate: d.spring_rate,
            damping: d.damping,
            angle: held.own(Hinged::angle),
            rate: held.own(Hinged::rate),
            frame_angular_acceleration: held.own(Hinged::frame_angular_acceleration),
        }
    }

    /// The solve's value (the held own word).
    fn store_solved(&mut self, body: EntityId, value: f32) {
        hinged(self, body).set_own(Hinged::solved, value);
    }

    /// The inputs of `CHingedRigidBody::SimD860` (0x51d860): the car from the held owner id, the rotation's second row
    /// from the held own word.
    fn offset_input(&self, body: EntityId) -> OffsetInput {
        let this = self.body_address(body);
        let d = self.hinge_def(body);
        let held = hinged(self, body);
        OffsetInput {
            identity: super::frames::identity_root(),
            car: owner_car(self, body),
            rotation_row: held.own(Hinged::rotation)[1],
            axes_rf: d.axes_rf,
            offset: vec3(self, this + HINGE_OFFSET),
        }
    }

    /// The body and definition words `SimEFE0` reads or writes (`RefreshState`): the held own words via `get`, the
    /// rest as the body is in memory now.
    fn hinge_refresh_state(&self, body: EntityId) -> RefreshState {
        let this = self.body_address(body);
        let d = self.hinge_def(body);
        let link_address = self.word(this + HINGE_LINK);
        let held = hinged(self, body);
        RefreshState {
            unlocked: d.unlocked,
            definition_angle_block: d.angle_block,
            max_angle: d.max_angle,
            min_angle: d.min_angle,
            definition_spring_position: d.spring_positions,
            hinge_point_bf: d.hinge_point_bf.map(f32::to_bits),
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
        let this = self.body_address(body);
        self.set_word(state.link_address, state.link_flag);
        set_words(self, this + HINGE_DIRTY_TWEAK + 8, &[state.dirty]);
        set_words(self, this + HINGE_DIRTY_COUNTER, &[state.dirty_counter]);
        set_words(self, this + HINGE_ANGLE_BLOCK, &state.angle_block);
        set_words(self, this + HINGE_POSITION_COPY, &state.position_copy);
        set_words(self, this + HINGE_ORIENTATION_COPY, &state.orientation_copy);
        let held = hinged(self, body);
        held.set_own(Hinged::spring_position, state.spring_position.map(f32::from_bits));
        held.set_own(Hinged::offset_copy, state.offset_copy.map(f32::from_bits));
        held.set_own(Hinged::offset_result_copy, state.offset_result_copy.map(f32::from_bits));
    }

    /// The addresses `SimEFE0` passes to its calls: the definition's blocks (the `VfE070` pointers, `BodyCompose`'s `a` and
    /// output) and the body's car (from the held owner id). `offset_result` is the caller's scratch vector for `SimD860`.
    fn refresh_handles(&self, body: EntityId, offset_result: u32) -> RefreshHandles {
        let this = self.body_address(body);
        let def = self.word(this + HINGE_DEF);
        RefreshHandles {
            body: this,
            car: owner_car(self, body),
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
        let this = self.body_address(body);
        let d = self.hinge_def(body);
        PoseHandles {
            car: owner_car(self, body),
            hinge_point_rf: d.hinge_point_rf,
            hinge_axis_rf: d.hinge_axis_rf,
            identity: super::frames::identity_root(),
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
        let this = self.body_address(body);
        let d = self.hinge_def(body);
        let held = hinged(self, body);
        PoseState {
            definition: PoseDefinition {
                composed_hinge_point: [d.composed_hinge_point[0], d.composed_hinge_point[1], d.composed_hinge_point[2]],
                inverse_origin_bf: d.inverse_origin_bf,
                axes_rf: d.axes_rf,
                inverse_axes_bf: d.inverse_axes_bf,
            },
            body: PoseBody {
                orientation_matrix: held.own(Hinged::orientation_matrix),
                frame_matrix: held.own(Hinged::frame_matrix),
                hinge_rotation: held.own(Hinged::rotation),
            },
            position: floats(self, this + HINGE_POSITION),
        }
    }

    /// Writes the body's products and its position (`SimD160`'s stores): the matrices via the held own words.
    /// `hinge_rotation` is not written: the port does not change it.
    fn store_pose_state(&mut self, body: EntityId, state: &PoseState) {
        let this = self.body_address(body);
        let held = hinged(self, body);
        held.set_own(Hinged::orientation_matrix, state.body.orientation_matrix);
        held.set_own(Hinged::frame_matrix, state.body.frame_matrix);
        for (i, value) in state.position.iter().enumerate() {
            set_f(self, this + HINGE_POSITION + 4 * i as u32, *value);
        }
    }

    fn limit_inputs(&self, body: EntityId) -> Limits {
        let d = self.hinge_def(body);
        let held = hinged(self, body);
        Limits {
            angle: held.own(Hinged::angle),
            rate: held.own(Hinged::rate),
            restitution: d.restitution,
            max_angle: d.max_angle_record,
            min_angle: d.min_angle_record,
        }
    }

    fn store_limit_window(&mut self, body: EntityId, window: [u32; 3]) {
        let this = self.body_address(body);
        for (i, word) in window.into_iter().enumerate() {
            self.set_word(this + HINGE_ANGLE_BLOCK + 4 * i as u32, word);
        }
    }

    fn store_limit_rate(&mut self, body: EntityId, rate: f32) {
        hinged(self, body).set_own(Hinged::rate, rate);
    }

    fn advance_input(&self, body: EntityId) -> AdvanceInput {
        let held = hinged(self, body);
        AdvanceInput { solved: held.own(Hinged::solved), rate: held.own(Hinged::rate), angle: held.own(Hinged::angle) }
    }

    fn store_rate(&mut self, body: EntityId, rate: f32) {
        hinged(self, body).set_own(Hinged::rate, rate);
    }

    fn store_angle(&mut self, body: EntityId, angle: f32) {
        hinged(self, body).set_own(Hinged::angle, angle);
    }

    fn rate_axis(&self, body: EntityId) -> [f32; 4] {
        self.hinge_def(body).hinge_axis_rf
    }

    fn clear_linear_velocity(&mut self, body: EntityId) {
        let this = self.body_address(body);
        self.set_words4(this + HINGE_LINEAR_VELOCITY, [0; 4]);
    }

    /// The payload's reads: the key, the rotation block's vector (+0x100, or 0 when the address is -0xf0) and the
    /// position (+0x140).
    fn state_payload(&self, body: EntityId) -> StatePayload {
        let this = self.body_address(body);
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
