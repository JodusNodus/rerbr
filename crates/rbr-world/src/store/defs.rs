//! The definitions a world holds read only: a definition and its address ([`Held`]), the read-only byte
//! blocks a step reads by address ([`Blocks`]), the decoded definitions of the world's bodies (the solids',
//! the physics definition's tail, the hinged and mounted bodies': [`WorldDefs`]) and the fields those
//! definitions are lifted from. The car's own decoded definitions stay in `rbr-physics`'s `store::defs`
//! (which re-exports [`Blocks`]/[`Held`]) beside a [`WorldDefs`].

use std::ops::Range;

use crate::math::vec::Vec4;
use crate::mem::Mem;

/// The solid definition's size (`CSolid::CDef`): a body's, a car's or a wheel's at the start of its own.
pub const DEF_SIZE: u32 = 0x1F0;

/// A held definition and its address.
#[derive(Clone, Debug, PartialEq)]
pub struct Held<T> {
    pub at: u32,
    pub def: T,
}

/// One held object's bytes, read once.
#[derive(Clone, Debug, PartialEq)]
struct Block {
    at: u32,
    name: &'static str,
    bytes: Box<[u8]>,
}

impl Block {
    fn end(&self) -> u32 {
        self.at + self.bytes.len() as u32
    }
}

/// Read-only objects a step reads by address, held off the image (see the module doc; the stage's collision
/// data is held in one too, `crate::stage::blocks`). A read that starts inside a block but runs past its end
/// is an error, never a fall to the image.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blocks(Vec<Block>);

/// The definition objects' blocks ([the module doc](self)).
pub type DefBlocks = Blocks;

impl Blocks {
    /// Reads the `len` bytes at `at` (once; not at 0). A range that overlaps blocks already held merges with them into
    /// one block (the bytes read again whole), so no two blocks overlap; the merged block keeps the first's name
    /// unless the new range spans it whole.
    pub fn add(&mut self, mem: &Mem, at: u32, len: u32, name: &'static str) {
        self.merge(at, len, name, false, |lo, hi, _| mem.read(lo, (hi - lo) as usize));
    }

    /// Holds `bytes` at `at`, built as values: [`Blocks::add`] without the read (the bytes of blocks it merges with
    /// kept where `bytes` does not cover them).
    pub fn insert(&mut self, at: u32, bytes: &[u8], name: &'static str) {
        self.merge(at, bytes.len() as u32, name, true, |lo, hi, merged| {
            let mut out = vec![0; (hi - lo) as usize];
            for b in merged {
                out[(b.at - lo) as usize..(b.end() - lo) as usize].copy_from_slice(&b.bytes);
            }
            out[(at - lo) as usize..(at - lo) as usize + bytes.len()].copy_from_slice(bytes);
            out
        });
    }

    /// Holds `at..at + len` with the bytes `bytes(lo, hi, merged)` gives for the range it spans once merged with the
    /// blocks it overlaps (`merged`); a range held already as one block is read again only when `overwrite`.
    fn merge(
        &mut self,
        at: u32,
        len: u32,
        name: &'static str,
        overwrite: bool,
        bytes: impl FnOnce(u32, u32, &[Block]) -> Vec<u8>,
    ) {
        if at == 0 || len == 0 {
            return;
        }
        let (mut lo, mut hi) = (at, at + len);
        let first = self.0.partition_point(|b| b.end() <= lo);
        let mut last = first;
        while self.0.get(last).is_some_and(|b| b.at < hi) {
            lo = lo.min(self.0[last].at);
            hi = hi.max(self.0[last].end());
            last += 1;
        }
        let spans = (lo, hi) == (at, at + len);
        let name = self.0.get(first).filter(|_| last > first && !spans).map_or(name, |b| b.name);
        if !overwrite && last == first + 1 && (lo, hi) == (self.0[first].at, self.0[first].end()) {
            return;
        }
        let bytes = bytes(lo, hi, &self.0[first..last]).into();
        self.0.splice(first..last, [Block { at: lo, name, bytes }]);
    }

    /// The `len` bytes at `at` where one block holds them whole; `None` where no block starts at or before
    /// `at`; an error where a read starts inside a block and runs past its end.
    #[inline]
    pub fn slice(&self, at: u32, len: usize) -> Option<&[u8]> {
        let k = self.0.partition_point(|b| b.end() <= at);
        let b = self.0.get(k).filter(|b| b.at <= at)?;
        let end = at.checked_add(len as u32).expect("a held read wraps");
        assert!(end <= b.end(), "{at:#x}..{end:#x} runs past the held block at {:#x} (+{:#x})", b.at, b.bytes.len());
        let o = (at - b.at) as usize;
        Some(&b.bytes[o..o + len])
    }

    /// Whether one block holds the whole range `at..at+len` (a partial overlap panics in [`Blocks::slice`]
    /// terms: this is `slice(..).is_some()` with the same error).
    #[inline]
    pub fn owns(&self, at: u32, len: usize) -> bool {
        self.slice(at, len).is_some()
    }

    /// The solid definition (`CSolid::CDef`) at `def`: a body's, a car's or a wheel's at the start of its own, within
    /// its allocation's `len` bytes (a car body's `CCarBody::CDef` is shorter).
    pub fn add_solid_def(&mut self, mem: &Mem, def: u32, len: u32) {
        self.add(mem, def, DEF_SIZE.min(len), "solid def");
    }

    /// Each block's address, name and bytes, in address order by address.
    pub fn chunks(&self) -> impl Iterator<Item = (u32, &'static str, &[u8])> + '_ {
        self.0.iter().map(|b| (b.at, b.name, &b.bytes[..]))
    }

    /// The name of the block holding `at`.
    pub fn name_at(&self, at: u32) -> Option<&'static str> {
        let k = self.0.partition_point(|b| b.end() <= at);
        self.0.get(k).filter(|b| b.at <= at).map(|b| b.name)
    }

    /// The ranges the blocks stand for, named.
    pub fn watched(&self) -> impl Iterator<Item = (Range<u32>, String)> + '_ {
        self.0.iter().map(|b| (b.at..b.end(), format!("{} {:#x}", b.name, b.at)))
    }

    /// The word at `at`, where a block holds it.
    #[inline]
    pub fn get(&self, at: u32) -> Option<u32> {
        let k = self.0.partition_point(|b| b.end() <= at);
        let b = self.0.get(k).filter(|b| b.at <= at && at + 4 <= b.end())?;
        let o = (at - b.at) as usize;
        Some(u32::from_le_bytes(b.bytes[o..o + 4].try_into().expect("a word")))
    }

    /// The word at `at`: an error where no block holds it.
    #[inline]
    pub fn word(&self, at: u32) -> u32 {
        self.get(at).unwrap_or_else(|| panic!("{at:#x} is no held definition word"))
    }

    /// [`DefBlocks::word`] as a float.
    #[inline]
    pub fn float(&self, at: u32) -> f32 {
        f32::from_bits(self.word(at))
    }
}

/// `CSolid::CDef` members the ports read: the local-inverse-inertia vector tweak's header word
/// (`vecLocalInverseInertiaDiagonal` at `+0x120`, its gate; the diagonal's lanes are at `+0x130`), the sleep
/// settings and `InverseMass`.
pub const DEF_INERTIA_GATE: u32 = 0x120;
pub const DEF_LOCAL_INVERSE_INERTIA: u32 = 0x130;
pub const DEF_INVERSE_MASS: u32 = 0x16c;
pub const DEF_SLEEPABLE: u32 = 0x1ac;
pub const DEF_SLEEP_DELAY: u32 = 0x1bc;
pub const DEF_LINEAR_SLEEP_VELOCITY: u32 = 0x1cc;
pub const DEF_ANGULAR_SLEEP_VELOCITY: u32 = 0x1dc;
pub const DEF_VERY_SOFT: u32 = 0x1ec;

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

/// The physics definition's (`CPhysics::CDef`, at the physics object's `+0x24`) tail words a step reads:
/// `MaxTimeStep`, the gravity vector (`vecGravity`'s value), the step flags, the debug flags, the log and
/// drag-gate flags and the velocity clamp's limit and scale. Decoded at the boot's end (`store::defs`);
/// the definition is constant after the boot's `ngp_init`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PhysicsDef {
    /// `MaxTimeStep` (`+0x1608c`).
    pub max_time_step: f32,
    /// `vecGravity`'s value (`+0x160b0`): the gravity vector, four lanes.
    pub gravity: [f32; 4],
    /// The step flags (`+0x160cc`).
    pub flags: u32,
    /// The debug flags (`+0x160e0`).
    pub debug_flags: u32,
    /// The log flags (`+0x160f4`): the drag and body gates' bits live here too.
    pub log_flags: u32,
    /// The velocity clamp's limit (`+0x1610c`).
    pub clamp_limit: f32,
    /// The velocity clamp's scale (`+0x1611c`).
    pub clamp_scale: f32,
    /// The tag the wheels' ray blocks take when the step flags have `0x400` (`+0x1614c`).
    pub pair_tag: u32,
}

/// The physics definition's tail span a lift reads whole (`+0x1608c..+0x16150`).
pub const PHYSICS_TAIL: std::ops::Range<u32> = 0x1608c..0x16150;

impl PhysicsDef {
    /// The definition tail at `keeper` (its address through the physics global's `+0x24`), from the image:
    /// `None` where the image does not hold it (a synthetic image, or the gravity sentinel in its place).
    pub fn lift(mem: &Mem, keeper: u32) -> Option<Self> {
        if keeper == 0
            || mem.try_read(keeper + PHYSICS_TAIL.start, (PHYSICS_TAIL.end - PHYSICS_TAIL.start) as usize).is_none()
        {
            return None;
        }
        let word = |off: u32| mem.u32(keeper + off);
        let float = |off: u32| f32::from_bits(word(off));
        Some(PhysicsDef {
            max_time_step: float(0x1608c),
            gravity: [0x160b0, 0x160b4, 0x160b8, 0x160bc].map(&float),
            flags: word(0x160cc),
            debug_flags: word(0x160e0),
            log_flags: word(0x160f4),
            clamp_limit: float(0x1610c),
            clamp_scale: float(0x1611c),
            pair_tag: word(0x1614c),
        })
    }
}

/// The row the mounted pose composes into the owner's frame (the vector tweak's value, `+0x210`) and the mount point
/// (`+0x220`).
const CAR_BLOCK: u32 = 0x210;
const MOUNT_POINT: u32 = 0x220;

/// The words of a mounted definition a step reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MountedDef {
    /// The vector the pose update composes by the owner (`+0x210`).
    pub car_block: Vec4,
    /// The mount point on the car (`+0x220`).
    pub mount_point: Vec4,
}

impl MountedDef {
    /// The definition at `def`, from the image.
    pub fn lift(mem: &Mem, def: u32) -> Self {
        MountedDef { car_block: Vec4::load(mem, def + CAR_BLOCK), mount_point: Vec4::load(mem, def + MOUNT_POINT) }
    }
}

/// A limit spring is active when its type is this value.
pub const ACTIVE_TYPE: u32 = 2;

/// One limit spring of the definition (`Spring0*` or `Spring1*`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LimitSpring {
    /// `Type`: [`ACTIVE_TYPE`] makes the spring count in a limit torque sum.
    pub kind: u32,
    /// `Stiff`: multiplies the displacement in the torque.
    pub stiffness: f32,
    /// `Damp`: multiplies the hinge rate in the torque.
    pub damping: f32,
    /// `MaxDisp`: the clamp on the displacement.
    pub max_displacement: f32,
    /// `Span`: the distance the spring's position is measured from.
    pub span: f32,
}

impl LimitSpring {
    pub fn active(&self) -> bool {
        self.kind == ACTIVE_TYPE
    }
}

// The hinged definition (`CHingedRigidBody::CDef`, at `def`): the value words of its tweaks (a tweak's value is at +0xc
// of a real, +0x10 of a vector; `layout::construct_hinged_def`).
/// The inverse mass (+0x16c).
pub const HINGE_DEF_INVERSE_MASS: u32 = 0x16C;
/// The limit springs (`+0x1f0 + 0x60 i`) and the values of their members (kind, stiffness, damping, maximum displacement,
/// span).
pub const LIMIT_BLOCK: u32 = 0x1F0;
pub const LIMIT_STRIDE: u32 = 0x60;
pub const LIMIT_KIND: u32 = 0x0C;
pub const LIMIT_STIFFNESS: u32 = 0x2C;
pub const LIMIT_DAMPING: u32 = 0x3C;
pub const LIMIT_MAX_DISPLACEMENT: u32 = 0x4C;
pub const LIMIT_SPAN: u32 = 0x5C;
/// The springs' second members (the position the refresh copies to the body), in the first and second block.
pub const DEF_SPRING_POSITION_A: u32 = 0x20C;
pub const DEF_SPRING_POSITION_B: u32 = 0x26C;
/// The reference-frame vectors: the hinge axis (+0x2c0, whose tweak object at +0x2b0 is the gate the settle axis tests
/// the address of), the zero axis (+0x2e0) and the hinge point (+0x300, whose tweak object at +0x2f0 is the gate the
/// pivot tests the address of), the first frame build's inverse origin (+0x310) and the hinge point composed with the
/// car (+0x320).
pub const DEF_HINGE_AXIS_RF_TWEAK: u32 = 0x2B0;
pub const DEF_HINGE_AXIS_RF: u32 = 0x2C0;
pub const DEF_ZERO_AXIS_RF: u32 = 0x2E0;
pub const DEF_HINGE_POINT_RF_TWEAK: u32 = 0x2F0;
pub const DEF_HINGE_POINT_RF: u32 = 0x300;
pub const DEF_INVERSE_ORIGIN_RF: u32 = 0x310;
pub const DEF_COMPOSED_HINGE_POINT: u32 = 0x320;
/// `FaceArea` (+0x34c) and the body-frame vectors: the face normal (+0x360), the hinge axis (+0x380), the zero axis
/// (+0x3a0), the hinge point (+0x3c0) and the second frame build's inverse origin (+0x3d0).
pub const DEF_FACE_AREA: u32 = 0x34C;
pub const DEF_FACE_NORMAL_BF: u32 = 0x360;
pub const DEF_HINGE_AXIS_BF: u32 = 0x380;
pub const DEF_ZERO_AXIS_BF: u32 = 0x3A0;
pub const DEF_HINGE_POINT_BF: u32 = 0x3C0;
pub const DEF_INVERSE_ORIGIN_BF: u32 = 0x3D0;
/// The frame builds' matrices: the reference-frame axes (+0x3e0) and inverse axes (+0x404), the body-frame inverse axes
/// (+0x428) and axes (+0x44c), 3x3 row-major.
pub const DEF_AXES_RF: u32 = 0x3E0;
pub const DEF_INVERSE_AXES_RF: u32 = 0x404;
pub const DEF_INVERSE_AXES_BF: u32 = 0x428;
pub const DEF_AXES_BF: u32 = 0x44C;
/// `HingeMaxAngle` and `HingeMinAngle`: the records the end stops take (three words from +4 of the tweak, the bound
/// last) and the bounds.
pub const DEF_MAX_ANGLE_RECORD: u32 = 0x474;
pub const DEF_MAX_ANGLE: u32 = 0x47C;
pub const DEF_MIN_ANGLE_RECORD: u32 = 0x484;
pub const DEF_MIN_ANGLE: u32 = 0x48C;
/// The angle block (+0x494, `HingeDefaultAngle`'s tweak from +4; its last word is the default angle, +0x49c).
pub const DEF_ANGLE_BLOCK: u32 = 0x494;
pub const DEF_DEFAULT_ANGLE: u32 = 0x49C;
/// The end stops' restitution (+0x4ac), `InertiaHingeAxis` (+0x4bc), `SpringRate` (+0x4cc), `Damping` (+0x4dc),
/// `Unlocked` (+0x4ec) and `BodyId` (+0x4fc).
pub const DEF_RESTITUTION: u32 = 0x4AC;
pub const DEF_INERTIA: u32 = 0x4BC;
pub const DEF_SPRING_RATE: u32 = 0x4CC;
pub const DEF_DAMPING: u32 = 0x4DC;
pub const DEF_UNLOCKED: u32 = 0x4EC;
/// The word the owned impulse's detach tests.
pub const DEF_DETACH_HOLD: u32 = 0x50C;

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
    /// The word the owned impulse tests (`+0x50c`): the hinge breaks, and the car takes the axial part, only while it is 0.
    pub detach_hold: u32,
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
            inverse_mass: f(HINGE_DEF_INVERSE_MASS),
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
            detach_hold: w(DEF_DETACH_HOLD),
        }
    }
}

/// The definitions of a world: every body's solid definition, the physics definition's tail, and the hinged
/// and mounted bodies' definitions, decoded at the boot's end, by address. A car-less boot holds only these
/// ([`WorldDefs::world`]); a boot with NGP's car holds them beside the car's definitions
/// (`rbr-physics`'s `Defs::world` field).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldDefs {
    /// Every body's solid definition (`CSolid::CDef`), decoded, by address (many bodies share one).
    pub solids: Vec<Held<Def>>,
    /// The physics definition's tail words (`MaxTimeStep`, gravity, flags, debug and log flags, the
    /// velocity clamps), lifted at the capture (`None` where the boot image holds no keeper).
    pub physics: Option<Held<PhysicsDef>>,
    /// The hinged bodies' definitions, decoded at the boot's end (after `UpdateMrr`'s refresh built their
    /// frames); empty in a boot's staging capture, whose refresh reads the words it has just built.
    pub hinges: Vec<Held<HingeDef>>,
    /// The mounted bodies' definitions, decoded at the boot's end (beside the hinged ones').
    pub mounted: Vec<Held<MountedDef>>,
}

impl WorldDefs {
    /// The definitions of a world without a car: the bodies' solid definitions the boot captured (`blocks`, decoded
    /// from `records`) and the physics definition's tail, which the stage's queries and scenery read.
    pub fn world(mem: &Mem, records: &Mem, blocks: DefBlocks) -> Self {
        let mut defs = WorldDefs::default();
        for (at, name, _) in blocks.chunks() {
            if name == "solid def" {
                defs.solids.push(Held { at, def: Def::lift(records, at) });
            }
        }
        let image_word = |at: u32| mem.try_read(at, 4).map(|w| u32::from_le_bytes(w.try_into().expect("a word")));
        let world = image_word(crate::exe_view::PHYSICS_GLOBAL).unwrap_or(0);
        let keeper = image_word(world + 0x24).unwrap_or(0);
        defs.physics = PhysicsDef::lift(records, keeper).map(|def| Held { at: keeper, def });
        defs
    }

    /// The physics definition's decoded tail, where the capture lifted it (`None` on a synthetic image).
    #[inline]
    pub fn physics_def(&self) -> Option<PhysicsDef> {
        self.physics.as_ref().map(|held| held.def)
    }

    /// The physics definition's decoded tail words, where the capture lifted them.
    #[inline]
    pub fn physics(&self) -> &PhysicsDef {
        &self.physics.as_ref().expect("the physics definition's tail is held").def
    }

    /// The physics definition's `MaxTimeStep` (the keeper's `+0x1608c`), the step `CTimeKeeper::Check` divides by and
    /// the game's clock steps.
    pub fn max_time_step(&self) -> f32 {
        self.physics().max_time_step
    }

    /// The solid definition at `at`, if held.
    #[inline]
    pub fn solid(&self, at: u32) -> Option<&Def> {
        self.solids.iter().find(|held| held.at == at).map(|held| &held.def)
    }

    /// The position of the solid definition at `at` among the held ones, in the registry's order.
    pub fn solid_position(&self, at: u32) -> Option<usize> {
        self.solids.iter().position(|held| held.at == at)
    }

    /// The mounted definition at `at`; a step reads only the held ones.
    #[inline]
    pub fn mounted(&self, at: u32) -> &MountedDef {
        self.mounted
            .iter()
            .find(|held| held.at == at)
            .map(|held| &held.def)
            .unwrap_or_else(|| panic!("{at:#x} is no held mounted definition"))
    }

    /// The hinged definition at `at`, if held.
    #[inline]
    pub fn hinge(&self, at: u32) -> Option<&HingeDef> {
        self.hinges.iter().find(|held| held.at == at).map(|held| &held.def)
    }
}
