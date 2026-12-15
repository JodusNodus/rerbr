//! The wheel's typed state on the image: the words of the wheel's state (`CWheel::CState`, `+0x3d0`) and scratch
//! (`CWheel::CScratch`, `+0x800`) that only the wheel's functions read and write during a step ([`Wheel`], one
//! [`Slot`] per field), the car's wheels in typed storage ([`CarWheels`]), their store ([`WheelView`]) and the round
//! trip. The definition, the pointers, the damage record, the solid's words and every word another subsystem reads or
//! writes at its address stay in the image (`notes/physics.md` "Store seam").

use std::cell::RefCell;
use std::ops::Range;

use super::fields::{BLEND_OPS, CAR, DAMAGE, DEF, DEF_FRAMES, RAY_BLOCK_WORDS, TYRE_DEF, WHEEL_INDEX, XFORM_CAR};
use super::store::WheelStore;
use crate::car_body::layout::{CarOwn, Slot as CarSlot};
use crate::entities::layout::Entities;
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::store::defs::{self, Defs};
use crate::store::{Object, Raw, Value};

/// A field of [`Wheel`]: its offset in the wheel (the image's word) and its place in the typed state.
pub struct Slot<T> {
    pub at: u32,
    get: fn(&Wheel) -> T,
    set: fn(&mut Wheel, T),
}

impl<T> Clone for Slot<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Slot<T> {}

/// `object!` with a [`Slot`] per field (`slot::field`).
macro_rules! wheel_state {
    (
        $(#[$meta:meta])*
        pub struct $name:ident, size $size:literal {
            $( $(#[$fmeta:meta])* $field:ident @ $at:literal : $ty:ty ),* $(,)?
        }
    ) => {
        crate::object! {
            $(#[$meta])*
            pub struct $name, size $size {
                $( $(#[$fmeta])* $field @ $at : $ty, )*
            }
        }

        /// The slots of [`Wheel`], one per field, named as the field.
        #[allow(non_upper_case_globals)]
        pub mod slot {
            use super::*;
            $( pub const $field: Slot<$ty> = Slot { at: $at, get: |w| w.$field, set: |w, v| w.$field = v }; )*
        }
    };
}

wheel_state! {
    /// The wheel's typed state: the suspension pose the refresh and the axes leave (`M3B900`, `M3AB90`, `M3A9E0`,
    /// `M3AB00`), the walk, the ground probe's contact words and copies, the step's strut velocity, spin and forces,
    /// and the damage-changed flag. Offsets are the wheel's.
    pub struct Wheel, size 0x1420 {
        /// The deformed top mount (`M3AB90`).
        deformed_top_mount @ 0x570: Vec4,
        /// The dirty words of the reals of the wheel's angle (`+0x5a0`) and the strut's length (`+0x5b0`), whose
        /// values stay in the image; `SetDirty` sets them ([`CarWheels::set_dirty`]).
        wheel_angle_dirty @ 0x5A8: u32,
        /// The wheel angle's value (`+0x5ac`), read by name at its address by the tyre step (its contact
        /// angle) and the car's snapshot; see `TyreView::load_frame`, `CarFields::wheel_angle`.
        wheel_angle @ 0x5AC: f32,
        strut_length_dirty @ 0x5B8: u32,
        /// The strut's travel (`+0x5bc`), read at its address by the car's snapshot and the posed
        /// readers (`CarFields::wheel_travel`, the pose and the telemetry).
        strut_length @ 0x5BC: f32,
        /// The dirty word of the real at `+0x5c0` and its value, the strut's velocity.
        strut_velocity_dirty @ 0x5C8: u32,
        strut_velocity @ 0x5CC: f32,
        /// The dirty word of the real at `+0x5d0` and its value, the steering rod's length after damage.
        steering_rod_dirty @ 0x5D8: u32,
        steering_rod_length @ 0x5DC: f32,
        /// The name, dirty word and value of the definition's `WishboneLength` real, copied by the refresh.
        wishbone_length @ 0x5E4: [u32; 3],
        /// The wobbled axle (`M3A9E0`; lane 3 kept from the old value).
        wobbled_axle @ 0x5F0: Vec4,
        /// The inclined axle and its side vector (`M3AB00`).
        inclined_axle @ 0x600: Vec4,
        inclined_side @ 0x610: Vec4,
        /// The knuckle's third axis, negated (`+0x990`; `refresh_pose::NEG_KNUCKLE_Z`): the step's split
        /// direction, read at its address by the step's to-world call.
        neg_knuckle_z @ 0x990: Vec4,
        /// The refresh's strut direction, wishbone tip, inverse moment arm and rack, and drive axle direction.
        strut_dir @ 0x9A0: Vec4,
        tip @ 0x9B0: Vec4,
        inv_arm @ 0x9C0: f32,
        inv_rack @ 0x9C4: f32,
        drive_axle_dir @ 0x9D0: Vec4,
        /// The wheel axle, the rotation's first row (`+0x9e0`; `fields::AXLE`): stored in three lanes by the
        /// refresh (lane 3 keeps its value), read by the spin cross and the pose.
        axle @ 0x9E0: Vec4,
        /// The force and torque sums the step accumulates for the car (`+0x9f0`, `+0xa00`) and the word
        /// after them (`+0xa10`): `E43Vf5C` forwards the sums to the car's slots and clears them.
        car_force @ 0x9F0: Vec4,
        car_scratch @ 0xA00: Vec4,
        car_scratch_word @ 0xA10: u32,
        /// The carcass edges (`Blend4`'s outputs: the world hub moved along the world axle by half the carcass
        /// width, minus at `+0xa20`, plus at `+0xa40`; their copies are `carcass_edge_minus_copy`/`plus_copy`).
        carcass_edge_minus @ 0xA20: Vec4,
        /// The hub in the world (`M3DD30`'s compose of the hub position), the centre ray's start.
        world_hub @ 0xA30: Vec4,
        carcass_edge_plus @ 0xA40: Vec4,
        /// The spin rate the step stores (the drive's).
        spin_rate @ 0xA50: f32,
        /// The hub's velocity in the world (`M3DD30`): the car's velocity at the hub plus the strut's along the
        /// knuckle.
        hub_velocity @ 0xA60: Vec4,
        /// The wheel axle in the world (`M3DD30` through the car; lane 3 keeps its old value).
        world_axle @ 0xA70: Vec4,
        /// The ground probe's direction (`M3DD30`: the matrix's third row through the car, negated).
        probe_direction @ 0xA80: Vec4,
        /// The world axle across the probe direction (the probe's, lanes 0 to 2).
        frame_axis @ 0xA90: Vec4,
        /// The contact distance (the probe's).
        speed_scale @ 0xAA0: f32,
        /// The blend ops' material block (`+0xAA4`, 64 words): the copied surface-material words the blend
        /// writes each step and the tyre step reads back (`BLEND_OPS`).
        blend_ops @ 0xAA4: [u32; 64],
        /// The last tag blend's two tags and weight (`+0xc04..+0xc10`; `fields::LAST_TAG_1`): the step's
        /// debug words, the emitted particle payload and the surface classes read them at their addresses.
        last_tags @ 0xC04: [u32; 3],
        /// The steering walk's output (`M3AEF0`).
        walk_out @ 0xC10: Vec4,
        /// The ground probe's three ray blocks (`M3D520`'s casts into them, `M3D460`'s per-block update): the
        /// centre ray's (`+0xc20`), the minus edge's (`+0xc90`) and the plus edge's (`+0xd00`).
        ray_centre @ 0xC20: [u32; RAY_BLOCK_WORDS],
        ray_edge_minus @ 0xC90: [u32; RAY_BLOCK_WORDS],
        ray_edge_plus @ 0xD00: [u32; RAY_BLOCK_WORDS],
        /// The two sector values (`Unk96e0`).
        sector_values @ 0xD70: [f32; 2],
        /// The sweep's residue and the ground body (the probe's).
        sweep_residue @ 0xD78: f32,
        ground_body @ 0xD7C: u32,
        /// The knuckle's three axes, under the debug flag (the refresh's).
        debug_rows @ 0xD80: [Vec4; 3],
        /// The probe's copies of the centre ray's start and end and of the contact point, `Blend4`'s of the plus edge,
        /// the probe's of the plus edge's hit, `Blend4`'s of the minus edge, the probe's of the minus edge's hit and of
        /// the probe direction.
        centre_ray_start @ 0xDB0: Vec4,
        centre_ray_end @ 0xDC0: Vec4,
        contact_point_copy @ 0xDD0: Vec4,
        carcass_edge_plus_copy @ 0xDE0: Vec4,
        plus_hit_point_copy @ 0xDF0: Vec4,
        carcass_edge_minus_copy @ 0xE00: Vec4,
        minus_hit_point_copy @ 0xE10: Vec4,
        probe_direction_copy @ 0xE20: Vec4,
        /// The across-normal velocity of the last edge force (`Unk94d0`).
        edge_across @ 0xE40: Vec4,
        /// The refresh's rod mount and steering rod.
        rod_mount @ 0xE50: Vec4,
        steering_rod @ 0xE60: Vec4,
        /// The step's anti-roll bar, spring, damper and strut forces.
        roll_bar_force @ 0xE70: f32,
        spring_force @ 0xE74: f32,
        damper_force @ 0xE78: f32,
        strut_force @ 0xE7C: f32,
        /// The spin rate read again at the end of the step.
        end_spin_rate @ 0xEA0: f32,
        /// 1 when the ground probe found a contact (the car's step counts the wheels that are on).
        on_ground @ 0xEBC: u32,
        /// 1 when the damage record changed.
        damage_changed @ 0xEC0: u32,
    }
}

impl Default for Wheel {
    fn default() -> Self {
        Self {
            deformed_top_mount: Default::default(),
            wheel_angle_dirty: Default::default(),
            wheel_angle: Default::default(),
            strut_length_dirty: Default::default(),
            strut_length: Default::default(),
            strut_velocity_dirty: Default::default(),
            strut_velocity: Default::default(),
            steering_rod_dirty: Default::default(),
            steering_rod_length: Default::default(),
            wishbone_length: Default::default(),
            wobbled_axle: Default::default(),
            inclined_axle: Default::default(),
            inclined_side: Default::default(),
            neg_knuckle_z: Default::default(),
            strut_dir: Default::default(),
            tip: Default::default(),
            inv_arm: Default::default(),
            inv_rack: Default::default(),
            drive_axle_dir: Default::default(),
            axle: Default::default(),
            car_force: Default::default(),
            car_scratch: Default::default(),
            car_scratch_word: Default::default(),
            carcass_edge_minus: Default::default(),
            world_hub: Default::default(),
            carcass_edge_plus: Default::default(),
            spin_rate: Default::default(),
            hub_velocity: Default::default(),
            world_axle: Default::default(),
            probe_direction: Default::default(),
            frame_axis: Default::default(),
            speed_scale: Default::default(),
            blend_ops: [0; 64],
            last_tags: Default::default(),
            walk_out: Default::default(),
            ray_centre: Default::default(),
            ray_edge_minus: Default::default(),
            ray_edge_plus: Default::default(),
            sector_values: Default::default(),
            sweep_residue: Default::default(),
            ground_body: Default::default(),
            debug_rows: Default::default(),
            centre_ray_start: Default::default(),
            centre_ray_end: Default::default(),
            contact_point_copy: Default::default(),
            carcass_edge_plus_copy: Default::default(),
            plus_hit_point_copy: Default::default(),
            carcass_edge_minus_copy: Default::default(),
            minus_hit_point_copy: Default::default(),
            probe_direction_copy: Default::default(),
            edge_across: Default::default(),
            rod_mount: Default::default(),
            steering_rod: Default::default(),
            roll_bar_force: Default::default(),
            spring_force: Default::default(),
            damper_force: Default::default(),
            strut_force: Default::default(),
            end_spin_rate: Default::default(),
            on_ground: Default::default(),
            damage_changed: Default::default(),
        }
    }
}

fn pointers_of(mem: &Mem, wheels: &[u32; 4]) -> [Option<WheelPointers>; 4] {
    wheels.map(|at| (at != 0).then(|| WheelPointers::of(mem, at)))
}

/// The car's wheels in typed storage, by the car's wheel slot: each wheel's address and state. The state is in a
/// `RefCell` borrowed for one field at a time, so the wheel's runs nest through the host (the step calls the refresh,
/// the probe, the edge forces) on the same state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarWheels {
    pub wheels: [Option<(u32, RefCell<Wheel>)>; 4],
    /// Each wheel's constant pointers, read from the image once at boot.
    pub pointers: [Option<WheelPointers>; 4],
    /// The eight frames of each wheel definition a step writes (`M3A8A0`'s transforms into `def+0x880..0x900`),
    /// by definition address (a definition two wheels share is held once, as on the image), retired from the
    /// image. Lifted from the image at boot; not part of [`CarWheels::owned`] (the boot constructors read the
    /// definition's initial frames as inputs).
    pub frames: [Option<(u32, RefCell<[u32; 32]>)>; 4],
}

/// The constant words of a wheel (set by its constructors and `UpdateA720`, never written by a step): the setup, the car,
/// the damage record, the tyre setup and the wheel's index.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelPointers {
    pub def: u32,
    pub car: u32,
    pub damage: u32,
    pub tyre_def: u32,
    pub index: u32,
}

impl WheelPointers {
    /// The pointers of the wheel at `at`, as the image holds them.
    pub fn of(mem: &Mem, at: u32) -> Self {
        let word = |off| u32::load(mem, at + off);
        WheelPointers {
            def: word(DEF),
            car: word(CAR),
            damage: word(DAMAGE),
            tyre_def: word(TYRE_DEF),
            index: word(WHEEL_INDEX),
        }
    }
}

/// What a boot wheel's pose reads from the image: its pointers, the definition values the pose kernels take, and the
/// definition's initial frames, gathered once ([`WheelsInputs::read`]).
#[derive(Clone, Debug)]
pub struct WheelInputs {
    pub at: u32,
    pub pointers: WheelPointers,
    pub inclination_damage_angle: f32,
    pub axis_inclination: f32,
    pub max_deform_up: f32,
    pub max_deform_side: f32,
    pub top_mount_up_axis: Vec4,
    pub top_mount: Vec4,
    pub top_mount_side_axis: Vec4,
    pub inner_bump_pos: f32,
    pub outer_bump_pos: f32,
    pub suspension: crate::wheel::refresh::SuspensionDef,
    pub hub_offset: f32,
    pub frames: [u32; 32],
}

/// The four wheels' inputs and the debug flag.
#[derive(Clone, Debug)]
pub struct WheelsInputs {
    pub wheels: [WheelInputs; 4],
    pub debug_flag: bool,
}

impl WheelsInputs {
    /// Reads the inputs of the car at `car`'s four wheels from the image.
    pub fn read(mem: &Mem, car: u32) -> Self {
        use super::fields::*;
        let pointers = crate::car_body::store::CarStore::wheel_pointers(mem, car);
        let wheels = pointers.map(|at| {
            assert_ne!(at, 0, "a boot car has four wheels");
            let strut_def = crate::spring_damper::layout::ControllerObj::definition.load(mem, at + STRUT);
            let pointers = WheelPointers::of(mem, at);
            WheelInputs {
                at,
                pointers,
                inclination_damage_angle: mem.load_def_f32(at, DEF_INCLINATION_DAMAGE_ANGLE),
                axis_inclination: mem.load_def_f32(at, DEF_AXIS_INCLINATION),
                max_deform_up: mem.load_def_f32(at, DEF_MAX_DEFORM_UP),
                max_deform_side: mem.load_def_f32(at, DEF_MAX_DEFORM_SIDE),
                top_mount_up_axis: mem.load_def_vec(at, DEF_TOP_MOUNT_UP_AXIS),
                top_mount: mem.load_def_vec(at, DEF_TOP_MOUNT),
                top_mount_side_axis: mem.load_def_vec(at, DEF_TOP_MOUNT_SIDE_AXIS),
                inner_bump_pos: mem.f32(strut_def + STRUT_INNER_BUMP_POS),
                outer_bump_pos: mem.f32(strut_def + STRUT_OUTER_BUMP_POS),
                suspension: mem.load_suspension_def(at),
                hub_offset: mem.hub_offset_of(mem.u32(at + TYRE_DEF)),
                frames: if pointers.def != 0 { mem.u32s(pointers.def + DEF_FRAMES.start) } else { [0; 32] },
            }
        });
        WheelsInputs { wheels, debug_flag: mem.debug_flag() }
    }
}

impl CarWheels {
    /// The constructor's zero-filled state with the suspension pose `UpdateMrr` builds. Call before NGP clamps
    /// definitions. The geometry is the refresh's pure kernels, with rest travel, zero steering and wheel angle,
    /// and the race's carried wheel damage; no changing wheel or car field is read.
    pub fn new_at_boot(inputs: &WheelsInputs, damage_word: impl Fn(u32) -> u32) -> Self {
        use super::fields::*;
        use crate::wheel::{axes, refresh, strut};
        let wheels = std::array::from_fn(|k| {
            let w = &inputs.wheels[k];
            let at = w.at;
            let damage = |off| f32::from_bits(damage_word(crate::car_body::layout::handler::wheel(0, k as u32) + off));
            let def_f32 = |value: f32| value;
            let def_vec = |value: Vec4| value;
            let mut trig = axes::X87Trig;
            let inclined = axes::inclined_axle(
                &mut trig,
                &axes::Inclination {
                    hub_damage: damage(DAMAGE_HUB),
                    damage_angle: def_f32(w.inclination_damage_angle),
                    axis_inclination: def_f32(w.axis_inclination),
                },
            );
            let vec4 = |v: crate::math::vec::Vec3| Vec4 { x: v.x, y: v.y, z: v.z, w: 0.0 };
            let inclined_axle = vec4(inclined.axle);
            let inclined_side = vec4(inclined.side);
            let wobbled_axle = axes::wobbled_axle(
                &mut trig,
                &axes::AxleWobbleIn {
                    hub_damage: damage(DAMAGE_HUB),
                    axle: inclined_axle,
                    side: inclined_side,
                    wheel_angle: 0.0,
                    previous_w: 0.0,
                },
            );
            let deformed_top_mount = axes::deformed_top_mount(&axes::TopMountDeformIn {
                up_damage: damage(DAMAGE_TOP_MOUNT_UP),
                side_damage: damage(DAMAGE_TOP_MOUNT_SIDE),
                max_up: def_f32(w.max_deform_up),
                max_side: def_f32(w.max_deform_side),
                up_axis: def_vec(w.top_mount_up_axis),
                mount: def_vec(w.top_mount),
                side_axis: def_vec(w.top_mount_side_axis),
            });
            let input = refresh::PoseIn {
                travel: strut::rest_travel(w.inner_bump_pos, w.outer_bump_pos),
                def: w.suspension,
                steering_damage: damage(DAMAGE_STEERING),
                top_mount: deformed_top_mount,
                axle: wobbled_axle,
            };
            let geometry = refresh::strut_geometry(&input);
            let linkage = refresh::linkage(&input, &geometry);
            let frame = refresh::hub_frame(&input, &geometry, &linkage, 0.0, geometry.steering_rod_length);
            let axle = frame.rotation[0];
            let (_, drive_axle_dir) = refresh::place_hub(
                Vec4 { x: axle[0], y: axle[1], z: axle[2], w: 0.0 },
                w.hub_offset,
                frame.hub_position,
                input.def.drive_axle_mount_offset,
                input.def.drive_axle_joint,
            );
            let wheel = Wheel {
                deformed_top_mount,
                strut_length: input.travel,
                neg_knuckle_z: frame.neg_knuckle_z,
                axle: Vec4 { x: axle[0], y: axle[1], z: axle[2], w: 0.0 },
                strut_length_dirty: 1,
                steering_rod_dirty: 1,
                steering_rod_length: geometry.steering_rod_length,
                wishbone_length: [
                    input.def.wishbone_header[0],
                    input.def.wishbone_header[1],
                    input.def.wishbone_length.to_bits(),
                ],
                wobbled_axle,
                inclined_axle,
                inclined_side,
                strut_dir: frame.strut_dir,
                tip: frame.tip,
                inv_arm: frame.inv_arm,
                inv_rack: frame.inv_rack,
                drive_axle_dir,
                debug_rows: if inputs.debug_flag { frame.knuckle_axes } else { [Vec4::default(); 3] },
                rod_mount: frame.rod_mount,
                steering_rod: frame.steering_rod,
                ..Default::default()
            };
            Some((at, RefCell::new(wheel)))
        });
        let held_pointers = inputs.wheels.each_ref().map(|input| Some(input.pointers));
        CarWheels { wheels, pointers: held_pointers, frames: Self::frames_of(inputs) }
    }

    /// The definitions' frames (`def+0x880..0x900`) in `mem`, once per distinct definition.
    fn lift_frames(mem: &Mem, pointers: &[Option<WheelPointers>; 4]) -> [Option<(u32, RefCell<[u32; 32]>)>; 4] {
        Self::distinct_frames(pointers, |def| mem.u32s(def + DEF_FRAMES.start))
    }

    /// The same frames from a boot's inputs.
    fn frames_of(inputs: &WheelsInputs) -> [Option<(u32, RefCell<[u32; 32]>)>; 4] {
        let pointers = inputs.wheels.each_ref().map(|input| Some(input.pointers));
        let k =
            |def| inputs.wheels.iter().find(|input| input.pointers.def == def).map_or([0; 32], |input| input.frames);
        Self::distinct_frames(&pointers, k)
    }

    fn distinct_frames(
        pointers: &[Option<WheelPointers>; 4],
        words: impl Fn(u32) -> [u32; 32],
    ) -> [Option<(u32, RefCell<[u32; 32]>)>; 4] {
        let mut frames: [Option<(u32, RefCell<[u32; 32]>)>; 4] = Default::default();
        for held in pointers.iter().flatten() {
            let def = held.def;
            if def != 0 && !frames.iter().flatten().any(|(at, _)| *at == def) {
                let slot = frames.iter_mut().find(|slot| slot.is_none()).expect("four wheels at most");
                *slot = Some((def, RefCell::new(words(def))));
            }
        }
        frames
    }

    /// The word at `off` of the frames of the held definition at `def` (`DEF_FRAMES` only).
    pub fn def_frame(&self, def: u32, off: u32) -> Option<u32> {
        let (_, words) = self.frames.iter().flatten().find(|(at, _)| *at == def)?;
        words.borrow().get(((off - DEF_FRAMES.start) / 4) as usize).copied()
    }

    /// Stores the frame `v` at `off` of the held definition at `def`; false where no held definition matches.
    pub fn set_def_frame(&self, def: u32, off: u32, v: Vec4) -> bool {
        let Some((_, words)) = self.frames.iter().flatten().find(|(at, _)| *at == def) else { return false };
        let k = ((off - DEF_FRAMES.start) / 4) as usize;
        words.borrow_mut()[k..k + 4].copy_from_slice(&[v.x, v.y, v.z, v.w].map(f32::to_bits));
        true
    }

    /// The frames' byte ranges, named by their slot: retired from the image (see [`CarWheels::frames`]).
    pub fn def_frames_owned(&self) -> Vec<(Range<u32>, String)> {
        self.frames
            .iter()
            .enumerate()
            .filter_map(|(k, frame)| {
                frame
                    .as_ref()
                    .map(|(def, _)| (def + DEF_FRAMES.start..def + DEF_FRAMES.end, format!("wheel{k} def frames")))
            })
            .collect()
    }

    /// The blend ops blocks the boot's material copy left in the image, lifted into the held wheels
    /// (the boot constructors write the image there and may not read owned words back, so the sync
    /// runs after the construction, on the finished image).
    pub fn sync_blend_ops(&self, mem: &Mem) {
        for (at, wheel) in self.wheels.iter().flatten() {
            wheel.borrow_mut().blend_ops = mem.u32s(at + BLEND_OPS);
        }
    }

    /// The wheels of the car at `car`, lifted from the image.
    pub fn lift(mem: &Mem, car: u32) -> Self {
        let pointers = crate::car_body::store::CarStore::wheel_pointers(mem, car);
        let held = pointers_of(mem, &pointers);
        CarWheels {
            wheels: pointers.map(|at| (at != 0).then(|| (at, RefCell::new(Wheel::lift(mem, at))))),
            frames: Self::lift_frames(mem, &held),
            pointers: held,
        }
    }

    /// Every wheel's owned words at their image addresses, in table order: the one mapping behind
    /// [`CarWheels::lower`] and the frame record's overlay (the words inside the recorded `0xa00` bytes).
    pub fn image_words(&self) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        for (at, wheel) in self.wheels.iter().flatten() {
            let wheel = wheel.borrow();
            for f in Wheel::FIELDS {
                for off in (f.at..f.at + f.len).step_by(4) {
                    let word = wheel.word_of(off).unwrap_or_else(|| panic!("Wheel +{off:#x} holds no whole word"));
                    out.push((at + off, word));
                }
            }
        }
        // The definitions' frames sit outside the frame record's spans (laid over nowhere); they ride along
        // for the lowers and the tyre lab's whole-block capture, the one encoder for all of them.
        for (def, words) in self.frames.iter().flatten() {
            for (k, word) in words.borrow().iter().enumerate() {
                out.push((def + DEF_FRAMES.start + 4 * k as u32, *word));
            }
        }
        out
    }

    /// Writes every wheel's state back to the image: the boot image and the per-call path only (a step never
    /// lowers the wheels; the frame record lays their words over from [`CarWheels::image_words`]).
    pub fn lower(&self, mem: &mut Mem) {
        for (at, word) in self.image_words() {
            mem.set_u32(at, word);
        }
    }

    /// The constant pointers of the wheel at `this`, if it is one of these.
    pub fn pointers_of(&self, this: u32) -> Option<&WheelPointers> {
        let k = self.wheels.iter().position(|w| w.as_ref().is_some_and(|(at, _)| *at == this))?;
        self.pointers[k].as_ref()
    }

    /// The state of the wheel at `this`, if it is one of these.
    pub fn held(&self, this: u32) -> Option<&RefCell<Wheel>> {
        self.wheels.iter().flatten().find(|(at, _)| *at == this).map(|(_, wheel)| wheel)
    }

    /// The field `slot` of the wheel at `this`, if it is one of these.
    pub fn read<T>(&self, this: u32, slot: Slot<T>) -> Option<T> {
        self.held(this).map(|wheel| (slot.get)(&wheel.borrow()))
    }

    /// `NTweak::CBase::SetDirty` (0x52f450, `ntweak::set_dirty`) on the tweak at `at` where one of these wheels holds
    /// its dirty word: the word becomes 1. False for any other tweak, which the caller dirties on the image.
    pub fn set_dirty(&self, at: u32) -> bool {
        let word = at.wrapping_add(crate::ntweak::DIRTY);
        let dirty =
            [slot::wheel_angle_dirty, slot::strut_length_dirty, slot::strut_velocity_dirty, slot::steering_rod_dirty];
        self.wheels.iter().flatten().any(|(this, wheel)| {
            let slot = dirty.into_iter().find(|s| this.wrapping_add(s.at) == word);
            slot.inspect(|s| (s.set)(&mut wheel.borrow_mut(), 1)).is_some()
        })
    }

    /// Every owned byte range, named by its wheel slot and field.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let slots = self.wheels.iter().enumerate().filter_map(|(k, w)| w.as_ref().map(|(at, _)| (k, *at)));
        slots
            .flat_map(|(k, at)| {
                // The blend ops block is not owned: the boot's material copy writes it to the image
                // before the typed wheels are built (and the constructors may not read owned words
                // back), so its image copy stays live for the per-call store the way the VCU scratch
                // does; the held wheels' typed block (synced from the image at `Typed::from_boot`)
                // is the step's copy. The frame record still captures it through `image_words`.
                Wheel::FIELDS
                    .iter()
                    .filter(|f| f.name != "blend_ops")
                    .map(move |f| (at + f.at..at + f.at + f.len, format!("wheel{k} {}", f.name)))
            })
            .collect()
    }

    /// The blend ops blocks' ranges (retired from the image at the boot's end, though not owned:
    /// see [`CarWheels::owned`]).
    pub fn blend_owned(&self) -> Vec<(Range<u32>, String)> {
        self.wheels
            .iter()
            .enumerate()
            .filter_map(|(k, w)| {
                w.as_ref().map(|(at, _)| (at + BLEND_OPS..at + BLEND_OPS + 0x100, format!("wheel{k} blend_ops")))
            })
            .collect()
    }

    /// The wheels as a store over `mem`.
    pub fn view<'a>(&'a self, mem: &'a mut Mem) -> WheelView<'a> {
        WheelView::new(mem, Some(self))
    }
}

/// The wheel's store: the held wheels' state in [`CarWheels`], every other wheel's on the image (the per-call path,
/// on which the image holds the state between calls and each nested run reads and writes it there), the step's typed
/// definitions (the wheels' and the tyres' setups), and the image for the rest.
pub struct WheelView<'a> {
    mem: &'a mut Mem,
    wheels: Option<&'a CarWheels>,
    car: Option<&'a CarOwn>,
    defs: Option<&'a Defs>,
    entities: Option<&'a Entities>,
    stage_blocks: Option<&'a crate::store::defs::Blocks>,
    damage_handler: Option<&'a crate::car_body::layout::DamageHandlerOwn>,
}

impl<'a> WheelView<'a> {
    /// The store over `mem` with `wheels` held (none: every wheel on the image).
    pub fn new(mem: &'a mut Mem, wheels: Option<&'a CarWheels>) -> Self {
        WheelView { mem, wheels, car: None, defs: None, entities: None, stage_blocks: None, damage_handler: None }
    }

    /// The store with the car's own state held too: the car's words the wheel reads (`WheelStore::car_field`).
    pub fn with_car(self, car: Option<&'a CarOwn>) -> Self {
        WheelView { car, ..self }
    }

    /// The store with the step's typed definitions (none: every definition on the image).
    pub fn with_defs(self, defs: Option<&'a Defs>) -> Self {
        WheelView { defs, ..self }
    }

    /// The store with the entity table held (none: every solid's words on the image): the entities' words the wheel
    /// reads and writes (`WheelStore::solid_u32`).
    pub fn with_entities(self, entities: Option<&'a Entities>) -> Self {
        WheelView { entities, ..self }
    }

    /// The store with the stage's held blocks (none: the material manager's entries on the image).
    pub fn with_stage_blocks(self, stage_blocks: Option<&'a crate::store::defs::Blocks>) -> Self {
        WheelView { stage_blocks, ..self }
    }

    /// The store with the damage handler held too (none: its words on the image).
    pub fn with_damage_handler(self, damage_handler: Option<&'a crate::car_body::layout::DamageHandlerOwn>) -> Self {
        WheelView { damage_handler, ..self }
    }

    fn held(&self, this: u32) -> Option<&'a RefCell<Wheel>> {
        self.wheels.and_then(|w| w.held(this))
    }

    fn pointers(&self, this: u32) -> &'a WheelPointers {
        self.wheels
            .and_then(|w| w.pointers_of(this))
            .unwrap_or_else(|| panic!("the wheel at {this:#x} is not the car's"))
    }
}

impl Raw for WheelView<'_> {
    #[inline]
    fn mem(&self) -> &Mem {
        self.mem
    }
    #[inline]
    fn mem_mut(&mut self) -> &mut Mem {
        self.mem
    }
    #[inline]
    fn u32(&self, at: u32) -> u32 {
        // The damage handler's words are its typed object's (the wheel damage reads).
        self.damage_handler.and_then(|h| h.word(at)).unwrap_or_else(|| self.mem.u32(at))
    }
    #[inline]
    fn set_u32(&mut self, at: u32, value: u32) {
        if !self.damage_handler.is_some_and(|h| h.set_word(at, value)) {
            self.mem.set_u32(at, value);
        }
    }
    #[inline]
    fn f32(&self, at: u32) -> f32 {
        f32::from_bits(self.u32(at))
    }
    #[inline]
    fn set_f32(&mut self, at: u32, value: f32) {
        self.set_u32(at, value.to_bits())
    }
    #[inline]
    fn u32s<const N: usize>(&self, at: u32) -> [u32; N] {
        std::array::from_fn(|k| self.u32(at + 4 * k as u32))
    }
    #[inline]
    fn f32s<const N: usize>(&self, at: u32) -> [f32; N] {
        std::array::from_fn(|k| self.f32(at + 4 * k as u32))
    }
    #[inline]
    fn u8(&self, at: u32) -> u8 {
        match self.damage_handler.and_then(|h| h.word(at & !3)) {
            Some(w) => w.to_le_bytes()[(at & 3) as usize],
            None => self.mem.u8(at),
        }
    }
    #[inline]
    fn set_u8(&mut self, at: u32, value: u8) {
        match self.damage_handler.and_then(|h| h.word(at & !3)) {
            Some(w) => {
                let mut bytes = w.to_le_bytes();
                bytes[(at & 3) as usize] = value;
                self.set_u32(at & !3, u32::from_le_bytes(bytes));
            }
            None => self.mem.set_u8(at, value),
        }
    }
}

impl WheelStore for WheelView<'_> {
    #[inline]
    fn material_u32(&self, at: u32) -> u32 {
        self.stage_blocks.and_then(|b| b.get(at)).unwrap_or_else(|| self.mem.u32(at))
    }

    #[inline]
    fn material_u8(&self, at: u32) -> u8 {
        match self.stage_blocks.and_then(|b| b.slice(at, 1)) {
            Some(bytes) => bytes[0],
            None => self.mem.u8(at),
        }
    }

    /// Word `index` of the blend ops block at `ops`: the held wheel's typed word (a wheel the table
    /// holds but this tyre is not panics, as `pointers` does); with no wheels held, the image's.
    #[inline]
    fn blend_ops_word(&self, ops: u32, index: u32) -> u32 {
        match (self.wheels, self.held(ops - BLEND_OPS)) {
            (_, Some(wheel)) => wheel.borrow().blend_ops[index as usize],
            (Some(_), None) => panic!("the wheel at {:#x} is not the car's", ops - BLEND_OPS),
            (None, None) => self.u32(ops + 4 * index),
        }
    }

    #[inline]
    fn set_blend_ops_word(&mut self, ops: u32, index: u32, value: u32) {
        match (self.wheels, self.held(ops - BLEND_OPS)) {
            (_, Some(wheel)) => wheel.borrow_mut().blend_ops[index as usize] = value,
            (Some(_), None) => panic!("the wheel at {:#x} is not the car's", ops - BLEND_OPS),
            (None, None) => self.set_u32(ops + 4 * index, value),
        }
    }

    /// The debug flags from the held definitions' lifted word ([`Defs::debug_flags`]).
    #[inline]
    fn debug_flags(&self) -> bool {
        self.defs.expect("the wheel store holds no definitions").debug_flags & 0x20 != 0
    }

    #[inline]
    fn get<T: Value>(&self, this: u32, slot: Slot<T>) -> T {
        match self.held(this) {
            Some(wheel) => (slot.get)(&wheel.borrow()),
            None => T::load(self.mem, this + slot.at),
        }
    }

    #[inline]
    fn set<T: Value>(&mut self, this: u32, slot: Slot<T>, value: T) {
        match self.held(this) {
            Some(wheel) => (slot.set)(&mut wheel.borrow_mut(), value),
            None => value.store(self.mem, this + slot.at),
        }
    }

    #[inline]
    fn car_field<T: Value>(&self, car: u32, slot: CarSlot<T>) -> T {
        self.car.and_then(|c| c.read(car, slot)).unwrap_or_else(|| T::load(self.mem, car + slot.at))
    }

    #[inline]
    fn solid_u32(&self, at: u32) -> u32 {
        self.entities.and_then(|e| e.read(at)).unwrap_or_else(|| self.mem.u32(at))
    }

    /// The car `M3A8A0` reads (`this+0x44`): the held parent id's address while the wheel is in the table (the
    /// wheel's car word is its entity parent), else the image's. The default reads the image's, which is poisoned
    /// while held.
    #[inline]
    fn load_xform_car(&self, this: u32) -> u32 {
        self.solid_u32(this + XFORM_CAR)
    }

    #[inline]
    fn tyre_def(&self, this: u32) -> u32 {
        self.pointers(this).tyre_def
    }

    #[inline]
    fn load_car(&self, this: u32) -> u32 {
        self.pointers(this).car
    }

    #[inline]
    fn load_def(&self, this: u32) -> u32 {
        self.pointers(this).def
    }

    #[inline]
    fn load_damage(&self, this: u32) -> u32 {
        self.pointers(this).damage
    }

    #[inline]
    fn load_index(&self, this: u32) -> u32 {
        self.pointers(this).index
    }

    #[inline]
    fn solid_vec4(&self, at: u32) -> Vec4 {
        match self.entities {
            Some(_) => Vec4::from([0, 4, 8, 12].map(|k| self.solid_f32(at + k))),
            None => Vec4::load(self.mem, at),
        }
    }

    #[inline]
    fn set_solid_vec4(&mut self, at: u32, v: Vec4) {
        let Some(entities) = self.entities else {
            return v.store(self.mem, at);
        };
        for (k, lane) in [v.x, v.y, v.z, v.w].into_iter().enumerate() {
            let at = at + 4 * k as u32;
            if !entities.write(at, lane.to_bits()) {
                self.mem.set_u32(at, lane.to_bits());
            }
        }
    }

    /// The held definition's word; the frames a step writes (`DEF_FRAMES`) are the held wheel's typed frames
    /// where the view holds that definition, else the image's (the per-call path).
    #[inline]
    fn def_u32(&self, def: u32, off: u32) -> u32 {
        if DEF_FRAMES.contains(&off) {
            if let Some(word) = self.wheels.and_then(|w| w.def_frame(def, off)) {
                return word;
            }
        } else if let Some(d) = self.defs {
            return d.blocks.word(def + off);
        }
        self.mem.u32(def + off)
    }

    /// A frame of the definition at `def`: the held frames where the view holds that definition, else the image's.
    #[inline]
    fn store_def_vec4(&mut self, def: u32, off: u32, v: Vec4) {
        if !(DEF_FRAMES.contains(&off) && self.wheels.is_some_and(|w| w.set_def_frame(def, off, v))) {
            v.store(self.mem, def + off);
        }
    }

    #[inline]
    fn hub_offset_of(&self, tyre_def: u32) -> f32 {
        let image = || self.mem.u32(tyre_def + super::TYRE_DEF_HUB_OFFSET);
        f32::from_bits(match self.defs.and_then(|d| d.tyre(tyre_def)) {
            Some(d) => defs::checked(d.hub_offset.to_bits(), image),
            None => image(),
        })
    }

    /// The wheel angle (`this+0x5ac`): the held wheel's typed value while held (the default reads the image's,
    /// which a step no longer lowers), else the image's.
    #[inline]
    fn load_angle(&self, this: u32) -> f32 {
        self.get(this, slot::wheel_angle)
    }

    #[inline]
    fn load_carcass_width(&self, this: u32) -> f32 {
        let tyre_def = self.tyre_def(this);
        let image = || self.mem.u32(tyre_def + super::TYRE_DEF_CARCASS_WIDTH);
        f32::from_bits(match self.defs.and_then(|d| d.tyre(tyre_def)) {
            Some(d) => defs::checked(d.carcass_width().to_bits(), image),
            None => image(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::fields::*;
    use super::super::refresh_pose::{
        DEBUG_ROWS, ROD_MOUNT, STEERING_ROD, STEERING_ROD_LENGTH, STEERING_ROD_TWEAK, TIP, WISHBONE_COPY,
    };
    use super::*;
    use crate::ntweak::DIRTY;
    use crate::store::check_table;

    const WHEEL_AT: u32 = 0x10000;

    #[test]
    fn table_is_ordered_and_fits_and_names_the_layout() {
        check_table::<Wheel>();
        for (at, named) in [
            (slot::deformed_top_mount.at, DEFORMED_TOP_MOUNT),
            (slot::wheel_angle_dirty.at, WHEEL_ANGLE_TWEAK + DIRTY),
            (slot::wheel_angle.at, WHEEL_ANGLE),
            (slot::strut_length.at, STRUT_LENGTH),
            (slot::neg_knuckle_z.at, super::super::refresh_pose::NEG_KNUCKLE_Z),
            (slot::axle.at, AXLE),
            (slot::car_force.at, CAR_FORCE),
            (slot::car_scratch.at, CAR_SCRATCH),
            (slot::car_scratch_word.at, CAR_SCRATCH_WORD),
            (slot::last_tags.at, LAST_TAG_1),
            (slot::strut_length_dirty.at, STRUT_TWEAK + DIRTY),
            (slot::strut_velocity_dirty.at, STRUT_VEL_TWEAK + DIRTY),
            (slot::strut_velocity.at, STRUT_VEL),
            (slot::steering_rod_dirty.at, STEERING_ROD_TWEAK + DIRTY),
            (slot::steering_rod_length.at, STEERING_ROD_LENGTH),
            (slot::wishbone_length.at, WISHBONE_COPY),
            (slot::wobbled_axle.at, WOBBLED_AXLE),
            (slot::inclined_axle.at, INCLINED_AXLE),
            (slot::inclined_side.at, INCLINED_SIDE),
            (slot::strut_dir.at, STRUT_DIR),
            (slot::tip.at, TIP),
            (slot::inv_arm.at, INV_ARM),
            (slot::inv_rack.at, INV_RACK),
            (slot::spin_rate.at, SPIN_RATE),
            (slot::frame_axis.at, FRAME_AXIS),
            (slot::speed_scale.at, SPEED_SCALE),
            (slot::walk_out.at, WALK_OUT),
            (slot::sector_values.at, SECTOR_VALUE_A),
            (slot::sector_values.at + 4, SECTOR_VALUE_B),
            (slot::sweep_residue.at, SWEEP_RESIDUE),
            (slot::ground_body.at, GROUND_BODY),
            (slot::debug_rows.at, DEBUG_ROWS),
            (slot::carcass_edge_plus_copy.at, CARCASS_EDGE_PLUS_COPY),
            (slot::carcass_edge_minus_copy.at, CARCASS_EDGE_MINUS_COPY),
            (slot::edge_across.at, EDGE_ACROSS),
            (slot::rod_mount.at, ROD_MOUNT),
            (slot::steering_rod.at, STEERING_ROD),
            (slot::roll_bar_force.at, ROLL_BAR_FORCE),
            (slot::spring_force.at, SPRING_FORCE),
            (slot::damper_force.at, DAMPER_FORCE),
            (slot::strut_force.at, STRUT_FORCE),
            (slot::end_spin_rate.at, END_SPIN_RATE),
            (slot::on_ground.at, ON_GROUND),
            (slot::damage_changed.at, DAMAGE_CHANGED),
        ] {
            assert_eq!(at, named);
        }
        // The pointers, the strut and the tyre scratch are not owned.
        for at in [DEF, XFORM_CAR, DAMAGE, CAR, WHEEL_INDEX, STRUT, TYRE_SCRATCH] {
            assert!(Wheel::field_at(at).is_none(), "{at:#x}");
        }
    }

    /// A wheel image of `pattern`-derived bytes.
    fn image(pattern: u8) -> Mem {
        let mut mem = Mem::new();
        let bytes: Vec<u8> = (0..0x1420u32).map(|k| (k as u8).wrapping_mul(31) ^ pattern ^ (k >> 8) as u8).collect();
        mem.map(WHEEL_AT, &bytes);
        mem
    }

    #[test]
    fn the_view_reads_and_writes_the_held_state_and_the_image_otherwise() {
        let mut mem = image(0);
        let held = RefCell::new(Wheel::lift(&mem, WHEEL_AT));
        let wheels = CarWheels { wheels: [Some((WHEEL_AT, held)), None, None, None], ..Default::default() };
        let mut view = wheels.view(&mut mem);
        let v = Vec4 { x: 1.0, y: 2.0, z: 3.0, w: 4.0 };
        view.set(WHEEL_AT, slot::strut_dir, v);
        view.set(WHEEL_AT, slot::damage_changed, 1);
        assert_eq!(view.get(WHEEL_AT, slot::strut_dir), v);
        // The image keeps its words until the lower.
        assert_eq!(mem.read(WHEEL_AT + STRUT_DIR, 16), image(0).read(WHEEL_AT + STRUT_DIR, 16));
        wheels.lower(&mut mem);
        assert_eq!(Vec4::load(&mem, WHEEL_AT + STRUT_DIR), v);
        assert_eq!(mem.u32(WHEEL_AT + DAMAGE_CHANGED), 1);
        // A wheel not held is the image's.
        let mut other = image(7);
        other.map(0x30000, &[0; 0x10]);
        let mut view = WheelView::new(&mut other, Some(&wheels));
        view.set(0x30000 - 0x9A0, slot::strut_dir, v);
        assert_eq!(Vec4::load(&other, 0x30000), v);
    }

    #[test]
    fn set_dirty_sets_a_held_wheels_dirty_word_only() {
        let mut mem = image(0);
        let wheels = CarWheels {
            wheels: [Some((WHEEL_AT, RefCell::new(Wheel::lift(&mem, WHEEL_AT)))), None, None, None],
            ..Default::default()
        };
        for tweak in [WHEEL_ANGLE_TWEAK, STRUT_TWEAK, STRUT_VEL_TWEAK, STEERING_ROD_TWEAK] {
            assert!(wheels.set_dirty(WHEEL_AT + tweak), "{tweak:#x}");
        }
        // Another tweak, another wheel's: the image's.
        assert!(!wheels.set_dirty(WHEEL_AT + WISHBONE_COPY - 4));
        assert!(!wheels.set_dirty(0x30000 + STRUT_TWEAK));
        wheels.lower(&mut mem);
        for tweak in [WHEEL_ANGLE_TWEAK, STRUT_TWEAK, STRUT_VEL_TWEAK, STEERING_ROD_TWEAK] {
            assert_eq!(mem.u32(WHEEL_AT + tweak + DIRTY), 1, "{tweak:#x}");
        }
    }

    #[test]
    fn lower_writes_the_owned_words_and_nothing_else() {
        let a = image(0);
        let wheel = Wheel::lift(&a, WHEEL_AT);
        let mut b = image(0x5a);
        wheel.lower(&mut b, WHEEL_AT);
        let owned: Vec<_> = Wheel::owned(WHEEL_AT).collect();
        for at in WHEEL_AT..WHEEL_AT + 0x1420 {
            let want = if owned.iter().any(|r| r.contains(&at)) { &a } else { &image(0x5a) };
            assert_eq!(b.u8(at), want.u8(at), "{at:#x}");
        }
    }
}
