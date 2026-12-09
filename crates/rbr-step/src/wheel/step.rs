//! The wheel's step (`E51Wheel::M3DD30`) and the calls around it: the pose refresh, the ground probe, `CWheel::Vf28`'s
//! finish and the strut update.

use rbr_physics::car_body::transform::{self as car_transform, FrameCompose, FrameWalk};
use rbr_physics::car_body::{accessors::signed_force, layout as car_layout, store::CarStore};
use rbr_physics::engine_driveline::layout::{self as drive_layout, DriveView};
use rbr_physics::math::vec::{Vec3, Vec4};
use rbr_physics::mem::Mem;
use rbr_physics::physics_core::detect::EdgeHit;
use rbr_physics::physics_core::layout::detect_calls::{sweep_edge_pairs, EdgeHost};
use rbr_physics::physics_core::layout::KernelArgs;
use rbr_physics::spring_damper::{StepInput, StepOutput};
use rbr_physics::tyre::layout::{self as tyre_layout, entries, StepArgs, StepOut, TyreView};
use rbr_physics::tyre::tyres::TyreId;
use rbr_physics::wheel::layout::{self, BlendCalls, CarXform, StrutCalls, WheelTuning};
use rbr_physics::wheel::layout::{
    BLEND_OPS, HUB_POSITION, LAST_TAG_1, LAST_TAG_2, LAST_WEIGHT, NEG_KNUCKLE_Z, TYRE_SCRATCH, WHEEL_INDEX, WORLD_AXLE,
};

use super::{call_wheel, on_wheel_store, on_wheels, set_dirty_held, Init, Libm, Walk, SCRATCH_BELOW_ESP};
use crate::car_body::on_held_car;
use crate::collision::{RAY_CLEAR, RAY_SEEDS};
use crate::entities::{Op, BODY_COMPOSE};
use crate::events::{self, Event};
use crate::ntweak::SET_DIRTY;
use crate::{Ctx, Decline, Host, Regs, Return};
use rbr_physics::spring_damper::car as struts;
use rbr_physics::tyre::layout::car as tyres;

/// The wheel's pose refresh for the strut travel `x` (`E51Wheel::M3B900`, name ours): the prologue's two calls
/// (the lerp `M3AB90` and the turn axis `M3A9E0`, each stored), then `layout::refresh`, on the held wheels.
pub(crate) fn refresh_in(host: &dyn Host, mem: &mut Mem, wheel: u32, x: f32) -> u32 {
    host.ran_direct();
    let mut libm = Libm { host };
    let mut calls = Refresh { mem: mem.clone(), host };
    on_wheel_store(host, mem, |m| {
        layout::deform_top_mount(m, wheel);
        layout::wobble_axle(&mut libm, m, wheel);
        layout::refresh(m, &mut calls, wheel, x)
    })
}

/// The original calls `M3B900` makes, through the host (`mem` shares the image).
struct Refresh<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl layout::RefreshCalls for Refresh<'_> {
    fn set_dirty(&mut self, object: u32) {
        if !set_dirty_held(self.host, object) {
            self.host.call(SET_DIRTY, object, &[]);
        }
    }

    fn tyre_def(&mut self, scratch: u32) -> u32 {
        assert!(goes_direct(self.host, tyres::holds(&self.host.typed(), scratch)), "{HELD}");
        tyre_layout::load_def_pointer(&self.mem, scratch)
    }

    fn refresh_solid(&mut self, wheel: u32) -> u32 {
        let target = self.mem.u32(self.mem.u32(wheel) + 0x40);
        call_wheel(self.host, wheel, 0, target, wheel, &[]).eax
    }
}

/// The original callees of the ground probe. `sp` is the first callee's return slot, below the probe's scratch;
/// `tuning` is the probe's per-car wheel constants for the table lerp.
struct Ground<'a> {
    mem: Mem,
    host: &'a dyn Host,
    sp: u32,
    tuning: WheelTuning,
}

/// The edge tests of the probe's ray sweep: `E37GridOps::EdgeEdge` on a pair object (thiscall, six stack pointers),
/// as `physics_core` runs it, on an owned image clone sharing the runner's bytes.
struct EdgeDirect<'a> {
    host: &'a dyn Host,
    mem: Mem,
    temp: u32,
}

impl EdgeHost for EdgeDirect<'_> {
    fn edge_edge(&mut self, pair: u32, a: u32, b: u32) -> Option<EdgeHit> {
        let t = self.temp;
        let args = [a, b, t, t + 0x10, t + 0x20, t + 0x30];
        if self.host.call(crate::collision::E37_EDGE_EDGE, pair, &args).eax == 0 {
            return None;
        }
        Some(EdgeHit {
            point: Vec4::load(&self.mem, t),
            dist: self.mem.f32(t + 0x10),
            normal: Vec4::load(&self.mem, t + 0x20),
            hit_word: self.mem.u32(t + 0x30),
        })
    }
}

impl Ground<'_> {
    /// The callee at `addr`, run in place while the step holds the state ([`crate::collision::call_grid`]): the probe
    /// reads none of its words after it (residue audit, notes/physics.md "Store seam").
    fn call(&self, addr: u32, ecx: u32, args: &[u32]) -> u32 {
        crate::collision::call_grid(self.host, self.sp, addr, ecx, args).eax
    }
}

/// The calls of the material blend: `BlendTable` on the held tyre (its coefficients staged at `out`) and the
/// blend ops on the image, as the binding runs them.
struct DirectBlends<'a> {
    host: &'a dyn Host,
    mem: Mem,
    out: u32,
}

impl BlendCalls for DirectBlends<'_> {
    fn blend_coefficients(&mut self, scratch: u32, i: u32, j: u32, a: f32, b: f32) -> (f32, f32) {
        // The material classes come from the game's data, always inside the tyre's frame on a recorded drive.
        let out = tyres::on_tyre(&self.host.typed(), &mut self.mem, scratch, |v, t| {
            entries::surface_friction(v, t, [i, j], [a, b])
        })
        .expect("the blend's material class is outside the tyre's frame");
        let (o1, o2) = (self.out, self.out + 4);
        tyre_layout::store_surface_friction(&mut self.mem, o1, o2, out);
        (self.mem.f32(o1), self.mem.f32(o2))
    }

    fn blend_materials(&mut self, ops: u32, s1: u32, s2: u32, a: f32, b: f32, z: f32) {
        layout::blend_ops(&mut self.mem, ops, s1, s2, a, b, z);
    }
}

impl layout::GroundCalls for Ground<'_> {
    fn effective_radius(&mut self, scratch: u32) -> f32 {
        // The getter's state pointer is not read: the radius is the tyre's (`TyreTail_Get14`, direct on a held tyre).
        assert!(goes_direct(self.host, tyres::holds(&self.host.typed(), scratch)), "{HELD}");
        tyres::read(&self.host.typed(), scratch, |t| t.state.effective_radius)
    }

    fn table_lerp_pair(&mut self, wheel: u32) {
        self.host.ran_direct();
        // The binding's local below its return slot, where `Init` and the sector pick stage.
        let li = self.sp - 0x10;
        let mut init = Init { host: self.host, mem: self.mem.clone() };
        let (mem, host) = (&mut self.mem, self.host);
        let tuning = self.tuning;
        on_wheel_store(host, mem, |m| layout::table_lerp_pair(&mut init, m, wheel, li, tuning));
    }

    fn query_box_faces(&mut self, object: u32, a: u32, b: u32) {
        self.host.ran_direct();
        // The query box below the call's words, as the binding stages it.
        rbr_physics::collision::mesh::seg_test(&mut self.mem, object, a, b, 0, self.sp - 0x18);
    }

    // The CRT's vector constructor and destructor iterators (the runner's stand-ins, `Runner::vector_ctor`) run here
    // on the runner: each element's call is placed as the stand-in places it, below its frame.
    fn ray_blocks_init(&mut self, rays: u32) {
        if self.sp != 0 {
            for i in 0..8 {
                crate::collision::ray_seeds_at(self.host, &mut self.mem, rays + i * 0x6B0);
            }
            return;
        }
        self.call(0x70C408, 0, &[rays, 0x6B0, 8, RAY_SEEDS, RAY_CLEAR]);
    }

    fn ray_blocks_fini(&mut self, rays: u32) {
        if self.sp != 0 {
            for i in (0..8).rev() {
                crate::collision::ray_clear_at(self.host, &mut self.mem, rays + i * 0x6B0);
            }
            return;
        }
        self.call(0x70C4DA, 0, &[rays, 0x6B0, 8, RAY_CLEAR]);
    }

    fn collect_entities(&mut self, a: u32, b: u32, out: u32) {
        let args = KernelArgs { center: a, half_size: b, mask: 8, excluded: 0, out };
        crate::physics_core::kernel_collect_in(self.host, &mut self.mem, self.sp, args);
    }

    fn mesh_ray_query(&mut self, object: u32, b: u32, c: u32, d: u32) -> u32 {
        crate::collision::mesh_ray_query_in(self.host, &mut self.mem, object, b, c, d, 0)
    }

    fn cast_ray(&mut self, a: u32, b: u32, list: u32, out: u32) -> u32 {
        self.host.ran_direct();
        // The edge temporaries below this call's words, as the binding stages them.
        let mut edges = EdgeDirect { host: self.host, mem: self.mem.clone(), temp: (self.sp - 0x100) & !0xF };
        sweep_edge_pairs(&mut self.mem, &mut edges, a, b, list, out)
    }

    fn hit_flag(&mut self, hit: u32) -> u32 {
        let target = self.mem.u32(self.mem.u32(hit) + 0x154);
        self.call(target, hit, &[])
    }

    fn update_ray_block(&mut self, block: u32, limit: f32, floor: f32) {
        self.host.ran_direct();
        layout::update_ray_block(&mut self.mem, block, limit, floor);
    }

    fn segment_sweep(&mut self, a: u32, b: u32, c: u32, d: u32) -> u32 {
        // The query's scratch below this call's words, as the binding stages it.
        crate::collision::segment_sweep_in(self.host, &mut self.mem, self.sp - 0x800, a, b, c, d);
        // The sweep's eax is not modelled: 0, as its binding returned.
        0
    }

    fn pick_contact(&mut self, wheel: u32, a: u32, b: u32, out: u32) {
        self.host.ran_direct();
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| layout::pick_contact(m, wheel, a, b, out));
    }

    fn blend_tags(&mut self, wheel: u32, x: u32, y: u32, z: f32) {
        self.host.ran_direct();
        // The binding's out words below its return slot, where `BlendTable` stages the coefficients.
        let mut calls = DirectBlends { host: self.host, mem: self.mem.clone(), out: self.sp - SCRATCH_BELOW_ESP };
        layout::blend_tags(&mut calls, &mut self.mem, wheel, x, y, z);
    }

    fn load_binary(&mut self, to: u32, data: u32) {
        self.host.ran_direct();
        rbr_physics::car_body::tweak::load_binary(&mut self.mem, to, data);
    }
}

pub fn wheel_step(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    // The body's frame: `push ebp; mov ebp, esp; and esp, -0x10; sub esp, 0x284; push ebx, esi, edi` (0x290 bytes below the
    // aligned `ebp`, which is the entry's `esp - 4`): the scratch of the callees that run by address.
    let frame = ((r.esp - 4) & !0xF) - 0x290;
    let dt = f32::from_bits(r.stack[0]);
    let mut calls = Step { mem: ctx.mem.clone(), host: ctx.host, scratch: frame };
    let slip = super::step_slip(ctx);
    on_wheels(ctx, |m| layout::wheel_step(m, &mut calls, r.ecx, dt, slip));
    Ok(Return::void(0, 4))
}

/// Whether a call into the held tyre or strut runs direct (`held`), counted as a run ([`Host::ran_direct`]): the
/// getters' bindings read their object's image words only (`TyreTail_Get10`, `TyreTail_Get14`, `CBase::GetName`), and
/// the wheel reads none of the words the host call leaves on the stack (`notes/physics.md` "Store seam").
/// The step runs the player's car, whose state it holds: a wheel of anything else is not stepped.
const HELD: &str = "the wheel step holds the car's state";

fn goes_direct(host: &dyn Host, held: bool) -> bool {
    if held {
        host.ran_direct();
    }
    held
}

/// The calls of `wheel_step`. A callee that runs by address takes its arguments and leaves its outputs in the
/// original's frame at `scratch`, at the original's slots and `esp`; the others run on the held state of the car,
/// its drive, struts and tyres ([`HELD`]), the strut and the tyre as NGP's wrappers do.
struct Step<'a> {
    mem: Mem,
    host: &'a dyn Host,
    scratch: u32,
}

impl Step<'_> {
    /// `run` on the held tyre whose scratch is `scratch`: the wheel's calls of the tyre's setters and relaxation, on
    /// its typed state with the values as arguments, each counted as a run ([`Host::ran_direct`]).
    fn on_tyre<T>(&self, scratch: u32, run: impl FnOnce(&mut TyreView, TyreId) -> T) -> T {
        let typed = self.host.typed();
        let mut tyres = typed.car.tyres.borrow_mut();
        let id = tyres.id_of(scratch).expect(HELD);
        self.host.ran_direct();
        run(&mut tyres.view(&self.mem).with_defs(Some(&typed.defs)), id)
    }

    /// `run` on the held drive of the car at `car` (`CCar::Fwd6DB0`, `Fwd6DD0` and `Fwd43C0` forward to it), counted
    /// as a run.
    fn on_drive<T>(&mut self, car: u32, run: impl FnOnce(&mut DriveView) -> T) -> T {
        let drive = car_layout::drive_at(car);
        assert!(crate::engine_driveline::is_held(self.host, drive), "{HELD}");
        self.host.ran_direct();
        crate::engine_driveline::on_drive_in(self.host, &mut self.mem, drive, run)
    }

    fn on(&self, sp: u32, addr: u32, ecx: u32, args: &[u32]) -> u32 {
        self.host.call_at(sp, addr, ecx, args).eax
    }
}

/// The car's frame compose for the wheel's world compose: `ComposeA` on the entity through the host, as
/// `car_body`'s [`car_calls`](crate::car_body::car_calls) runs it (the compose writes all four lanes of the out).
struct Compose<'a> {
    host: &'a dyn Host,
}

impl FrameCompose for Compose<'_> {
    fn compose_frames(&mut self, entity: u32, a: u32, t: u32, out: u32) -> u32 {
        crate::entities::op(self.host, 0, entity, Op::ComposeA { src: a, o2: t, out });
        out
    }
}

/// The car's vector walk for the wheel's to-world: `MB560` on the entity through the host, staged as `car_body`'s
/// walk stages it (three lanes at `scratch`, the walk's output at `scratch + 0x10`, of which three lanes are read).
/// The walk's hooks compute lanes 0-2 from lanes 0-2, so the staged fourth lane only reaches the out's fourth lane,
/// which no reader reads (the binding leaves it as the frame had it too).
struct WalkVec<'a> {
    host: &'a dyn Host,
    mem: Mem,
    scratch: u32,
}

impl FrameWalk for WalkVec<'_> {
    fn walk_vector(&mut self, entity: u32, a: Vec3, b: u32) -> Vec3 {
        self.mem.set_f32(self.scratch, a.x);
        self.mem.set_f32(self.scratch + 4, a.y);
        self.mem.set_f32(self.scratch + 8, a.z);
        crate::entities::op(self.host, 0, entity, Op::Mb560 { a: self.scratch, b, c: self.scratch + 0x10 });
        Vec3 {
            x: self.mem.f32(self.scratch + 0x10),
            y: self.mem.f32(self.scratch + 0x14),
            z: self.mem.f32(self.scratch + 0x18),
        }
    }
}

impl layout::StepCalls for Step<'_> {
    fn strut_name(&mut self, strut: u32) -> u32 {
        assert!(goes_direct(self.host, struts::holds(&self.host.typed(), strut)), "{HELD}");
        tyre_layout::load_name_object(&self.mem, strut)
    }

    fn set_dirty(&mut self, object: u32) {
        assert!(set_dirty_held(self.host, object), "{HELD}");
    }

    fn refresh(&mut self, this: u32, travel: f32) {
        refresh_in(self.host, &mut self.mem, this, travel);
    }

    fn ground_probe(&mut self, this: u32) -> layout::GroundProbeOut {
        self.host.ran_direct();
        let f = self.scratch;
        let (out, normal) = (f + 0x130, f + 0x140);
        // The probe's frame below this call's words, as the binding's entry computes it.
        let frame = ((f - 0xC - 4) & !0xF) - layout::PROBE_PROLOGUE;
        let tuning = super::probe_tuning_mem(&self.mem);
        let mut calls = Ground { mem: self.mem.clone(), host: self.host, sp: frame - 0x20, tuning: tuning.wheel };
        let (mem, host) = (&mut self.mem, self.host);
        let hit = on_wheel_store(host, mem, |m| layout::ground_probe(m, &mut calls, this, frame, out, normal, tuning));
        layout::GroundProbeOut { hit, point: Vec4::load(&self.mem, out), normal: Vec4::load(&self.mem, normal) }
    }

    fn car_slot(&mut self, car: u32) -> u32 {
        // The car's slot 12 (`[[car] + 0x30]`): the identity getter (`E43PairWalk::MFc00`, 0x519c00).
        let slot = self.mem.u32(self.mem.u32(car) + 0x30);
        assert_eq!(slot, crate::entities::NODE_OF, "car_slot: slot 12 is not the identity getter");
        self.host.ran_direct();
        car
    }

    fn pair_walk(&mut self, walker: u32, a: Vec4, b: u32) -> Vec4 {
        // `a` and the out go in two slots no callee reads (`+0x210`, `+0x230`), so no live word is written over.
        let f = self.scratch;
        a.store(&mut self.mem, f + 0x210);
        let c = f + 0x230;
        crate::entities::op(self.host, f - 0x10, walker, Op::Mb560 { a: f + 0x210, b, c });
        Vec4::load(&self.mem, c)
    }

    fn world_compose(&mut self, car: u32, this: u32) -> Vec4 {
        self.host.ran_direct();
        let f = self.scratch;
        let (a, b) = (this + HUB_POSITION, f + 0x80);
        let mut compose = Compose { host: self.host };
        car_transform::world_compose(&mut compose, &self.mem, car, a, b);
        Vec4::load(&self.mem, b)
    }

    fn to_world(&mut self, car: u32, this: u32) -> Vec4 {
        self.host.ran_direct();
        let f = self.scratch;
        let (a, b) = (this + NEG_KNUCKLE_Z, f + 0x1C0);
        // The knuckle's three lanes on the held solid, as the binding reads them.
        let v = Vec3 {
            x: crate::rigid_body::solid_f32(self.host, &self.mem, a),
            y: crate::rigid_body::solid_f32(self.host, &self.mem, a + 4),
            z: crate::rigid_body::solid_f32(self.host, &self.mem, a + 8),
        };
        let mut walk = WalkVec { host: self.host, mem: self.mem.clone(), scratch: f + 0x210 };
        let w = car_transform::to_world(&mut walk, &self.mem, car, v);
        // Three lanes written, the fourth untouched, as the binding leaves it.
        self.mem.set_f32(b, w.x);
        self.mem.set_f32(b + 4, w.y);
        self.mem.set_f32(b + 8, w.z);
        Vec4 { x: w.x, y: w.y, z: w.z, w: self.mem.f32(b + 12) }
    }

    // The car's members, on the held car and drive.
    fn spin_rate(&mut self, car: u32, wheel: u32) -> f32 {
        self.on_drive(car, |d| drive_layout::wheel_prev_force(d, wheel))
    }

    fn axle_term(&mut self, car: u32, wheel: u32) -> f32 {
        self.on_drive(car, |d| drive_layout::wheel_slip(d, wheel))
    }

    fn set_drive_pair(&mut self, car: u32, wheel: u32, a: f32, b: f32) {
        self.on_drive(car, |d| drive_layout::set_wheel_offset_and_bias(d, wheel, a, b));
    }

    fn roll_bar_force(&mut self, car: u32, id: u32, slot: u32) -> f32 {
        let lane = on_held_car(self.host, &mut self.mem, car, |m| m.roll_bar_force(car, id)).expect(HELD);
        signed_force(lane, slot != 0)
    }

    fn steer_torque(&mut self, read: &dyn Fn() -> layout::SteerTorque) {
        self.host.steer_torque(read);
    }

    fn add_steer_torque(&mut self, car: u32, v: f32) {
        on_held_car(self.host, &mut self.mem, car, |m| car_layout::add_steer_torque_sum(m, car, v)).expect(HELD)
    }

    fn set_roll_bar_cell(&mut self, car: u32, id: u32, slot: u32, v: f32) {
        on_held_car(self.host, &mut self.mem, car, |m| car_layout::set_roll_bar_cell(m, car, id, slot, v)).expect(HELD)
    }

    fn init_sub_block(&mut self) {
        crate::car_body::init_sub_block(self.host, &mut self.mem, self.scratch + 0x280);
    }

    fn point_velocity(&mut self, body: u32, point: Vec4) -> Vec3 {
        let f = self.scratch;
        point.store(&mut self.mem, f + 0x130);
        self.on(f - 0xC, 0x529C80, body, &[f + 0x130, f + 0x1D0]);
        Vec3 { x: self.mem.f32(f + 0x1D0), y: self.mem.f32(f + 0x1D4), z: self.mem.f32(f + 0x1D8) }
    }

    // NGP's strut step (0x10059f70) on the held strut.
    fn spring_step(&mut self, strut: u32, input: StepInput) -> StepOutput {
        let typed = self.host.typed();
        assert!(struts::holds(&typed, strut), "{HELD}");
        let ngp = crate::ngp::strut_words(&self.mem);
        let forces =
            struts::ngp_step(&typed, &mut self.mem, strut, input, ngp).expect("NGP's settings and game object");
        self.host.ran_direct();
        forces
    }

    fn set_tyre_active(&mut self, scratch: u32, v: u32) {
        self.on_tyre(scratch, |t, id| entries::set_active(t, id, v))
    }

    fn set_penetration_depth(&mut self, scratch: u32, v: f32) {
        self.on_tyre(scratch, |t, id| entries::set_penetration_depth(t, id, v))
    }

    // NGP's relaxation, as the binding runs it, with NGP's thermal words.
    fn relax_count(&mut self, scratch: u32, x: f32) {
        let ngp = tyres::thermal(&self.host.typed(), &self.mem, scratch, crate::ngp::tyre_words(&self.mem));
        self.on_tyre(scratch, |t, id| entries::relax_and_count(t, id, x, &ngp))
    }

    // NGP's wrapper (0x1005b660) as its binding runs it, on the held tyre (its term kept, `Host::tyre_stepped`). It
    // takes its arguments and leaves its outputs in the frame; the block stays there (`+0x1E0`) for the particle
    // emit, which reads it.
    fn tyre_step(&mut self, scratch: u32, args: StepArgs) -> StepOut {
        let f = self.scratch;
        let this = scratch.wrapping_sub(TYRE_SCRATCH);
        // The force out and the block's tail start at zero, and so does the sticking load, which the tyre step
        // leaves unwritten on its no-contact path.
        Vec4::default().store(&mut self.mem, f + 0x1B0);
        Vec4::default().store(&mut self.mem, f + 0x1F0);
        Vec4::default().store(&mut self.mem, f + 0x200);
        self.mem.set_f32(f + 0x2C, 0.0);
        args.normal.store(&mut self.mem, f + 0x140);
        args.velocity.store(&mut self.mem, f + 0x180);
        args.contact_point.store(&mut self.mem, f + 0x130);
        args.torque_in.store(&mut self.mem, f + 0x1A0);
        let stack = [
            args.spin.to_bits(),
            args.dt.to_bits(),
            args.hub_height.to_bits(),
            args.slip_area_scale.to_bits(),
            this + BLEND_OPS,
            this + LAST_TAG_1,
            f + 0x140,
            f + 0x80,
            this + WORLD_AXLE,
            f + 0x180,
            f + 0x130,
            f + 0x1B0,
            f + 0x1A0,
            f + 0x20,
            f + 0x2C,
            f + 0x1E0,
        ];
        assert!(tyres::holds(&self.host.typed(), scratch), "{HELD}");
        ngp_tyre_step(self.host, &mut self.mem, scratch, &stack);
        self.host.ran_direct();
        self.host.tyre_stepped(scratch, args.dt);
        StepOut {
            force: Vec4::load(&self.mem, f + 0x1B0),
            torque: Vec4::load(&self.mem, f + 0x1A0),
            reaction_torque: self.mem.f32(f + 0x20),
            sticking_load: Some(self.mem.f32(f + 0x2C)),
            block: None,
        }
    }

    fn carcass_edges(&mut self, this: u32, hub: Vec4) {
        self.host.ran_direct();
        let f = self.scratch;
        hub.store(&mut self.mem, f + 0x80);
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| {
            layout::carcass_edges(m, this, this + WORLD_AXLE, f + 0x80, f + 0x190, f + 0x170)
        });
    }

    fn edge_forces(&mut self, this: u32, force: Vec4) -> Vec4 {
        self.host.ran_direct();
        let f = self.scratch;
        force.store(&mut self.mem, f + 0x1B0);
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| layout::edge_forces(m, this, f + 0x1B0));
        Vec4::load(&self.mem, f + 0x1B0)
    }

    fn deform_top_mount(&mut self, this: u32) {
        self.host.ran_direct();
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| layout::deform_top_mount(m, this));
    }

    fn apply_hub_torque(&mut self, this: u32, torque: f32) {
        self.host.ran_direct();
        let mut libm = Libm { host: self.host };
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| layout::apply_hub_torque(&mut libm, m, this, torque));
    }

    fn spin_cross(&mut self, this: u32) -> Vec3 {
        self.host.ran_direct();
        let f = self.scratch;
        let mut walk = Walk { mem: self.mem.clone(), host: self.host, scratch: f - 0x800 };
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| layout::spin_cross(&mut walk, m, this, f + 0xF0));
        Vec3 { x: self.mem.f32(f + 0xF0), y: self.mem.f32(f + 0xF4), z: self.mem.f32(f + 0xF8) }
    }

    fn emit_tyre_particles(&mut self, this: u32, normal: Vec4, _multi_tire: u32) {
        // The tyre-particle payload as a typed event. An empty emit leaves nothing a later read sees: counted only.
        let f = self.scratch;
        normal.store(&mut self.mem, f + 0x220);
        self.mem.set_u32(f + 0x1E0, self.mem.u32(this + WHEEL_INDEX));
        self.mem.set_u32(f + 0x280, self.mem.u32(this + LAST_TAG_1));
        self.mem.set_u32(f + 0x284, self.mem.u32(this + LAST_TAG_2));
        self.mem.set_u32(f + 0x288, self.mem.u32(this + LAST_WEIGHT));
        self.host.ran_direct();
        self.host.event(Event::TyreParticles(events::payload(&self.mem, f + 0x1E0)));
    }
}

/// `CWheel::Vf28` (0x53f230, thiscall, plain `ret`): `layout::finish`, with the frame of the body (`push ebp; mov ebp,
/// esp; and esp, -0x10; sub esp, 0x94; push ebx, esi, edi`: 0xa0 bytes below the aligned `ebp`) (name ours).
pub(super) fn finish(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let frame = ((r.esp - 4) & !0xF) - 0xA0;
    let mut calls = Finish { host: ctx.host, mem: ctx.mem.clone() };
    let eax = layout::finish(&mut ctx.mem, &mut calls, r.ecx, frame);
    Ok(Return::void(eax, 0))
}

/// The original callees `Vf28` makes (`sp` is the original's entry for the calls still run by address).
struct Finish<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

impl layout::FinishCalls for Finish<'_> {
    fn reset_outputs(&mut self, strut: u32, _sp: u32) {
        // `CSpringDamper::ResetOutputs` (0x52e010) on the held strut, its signal as a typed event.
        self.host.ran_direct();
        let signal = struts::reset_outputs(&self.host.typed(), &mut self.mem, strut);
        self.host.event(Event::Damper { strut, signal });
    }

    fn tyre_def(&mut self, scratch: u32, _sp: u32) {
        // `TyreTail_Get10` (0x5326b0) returns the setup pointer, which the finish does not use.
        assert!(tyres::holds(&self.host.typed(), scratch), "the finish holds the car's tyres");
        self.host.ran_direct();
    }

    fn probe_ground(&mut self, this: u32, index: u32, drop: u32, sp: u32) {
        self.host.call_at(sp, 0x529D30, this, &[index, drop]);
    }

    fn emit(&mut self, _signal: u32, payload: u32, _sp: u32) {
        // The tyre-particle payload as a typed event (the finish never runs on the recorded drives).
        self.host.ran_direct();
        self.host.event(Event::TyreParticles(events::payload(&self.mem, payload)));
    }

    fn emit_noise(&mut self, _scratch: u32, _sp: u32) {
        // `CScratch::EmitNoise` has no host consumer and never runs on the recorded drives: counted only.
        self.host.ran_direct();
    }
}

/// `CCar::BodyToWorldPair` and `CCar::BodyCompose` (thiscall `(a, b)`, `ret 8`) and the strut's callees, as `M3D030`
/// makes them. A transform's source goes through the scratch (null when the definition's guard is zero), its output is
/// read back from the scratch in four lanes.
struct Strut<'a> {
    mem: Mem,
    host: &'a dyn Host,
    scratch: u32,
}

/// The car's transforms, and the strut's callees: `GetName`, `SetDirty`, `M3B900` and `UpdateAndReset`.
const BODY_TO_WORLD_PAIR: u32 = 0x4E69C0;

impl Strut<'_> {
    fn transform(&mut self, callee: u32, car: u32, a: Option<Vec4>) -> Vec4 {
        let (a_at, out) = (self.scratch, self.scratch + 0x10);
        let src = match a {
            Some(v) => {
                v.store(&mut self.mem, a_at);
                a_at
            }
            None => 0,
        };
        self.host.call(callee, car, &[src, out]);
        Vec4::load(&self.mem, out)
    }
}

impl CarXform for Strut<'_> {
    fn body_to_world_pair(&mut self, car: u32, a: Option<Vec4>) -> Vec4 {
        self.transform(BODY_TO_WORLD_PAIR, car, a)
    }

    fn body_compose(&mut self, car: u32, a: Option<Vec4>) -> Vec4 {
        self.transform(BODY_COMPOSE, car, a)
    }
}

impl StrutCalls for Strut<'_> {
    fn strut_name(&mut self, strut: u32) -> u32 {
        // `NTweak::CBase::GetName`, a leaf: the name object straight from the image.
        tyre_layout::load_name_object(&self.mem, strut)
    }

    fn mark_dirty(&mut self, object: u32) {
        if !set_dirty_held(self.host, object) {
            self.host.call(SET_DIRTY, object, &[]);
        }
    }

    fn refresh(&mut self, wheel: u32, travel: f32) {
        refresh_in(self.host, &mut self.mem, wheel, travel);
    }

    fn update_and_reset(&mut self, strut: u32) {
        // `CSpringDamper::UpdateAndReset` (0x52e060) on the held strut.
        self.host.ran_direct();
        struts::update_and_reset(&self.host.typed(), &mut self.mem, strut);
    }
}

/// thiscall `()`: `E51Wheel::M3D030`, the strut's update after the car's frames (`layout::update_strut`) (name ours).
pub(super) fn update_strut(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let host = ctx.host;
    let mut calls = Strut { mem: ctx.mem.clone(), host, scratch: r.esp - SCRATCH_BELOW_ESP };
    let mut libm = Libm { host };
    on_wheels(ctx, |m| layout::update_strut(&mut calls, &mut libm, m, r.ecx));
    Ok(Return::void(0, 0))
}

/// NGP's tyre step (0x1005b660) on the held tyre whose scratch is at `scratch`, with the wrapper's sixteen stack
/// words, and the experimental tyre model when one is set (it also reads the wheel's surface classes).
fn ngp_tyre_step(host: &dyn Host, mem: &mut Mem, scratch: u32, stack: &[u32]) {
    let typed = host.typed();
    let ngp = crate::ngp::tyre_words(mem);
    assert!(ngp.settings != 0, "NGP's tyre step before NGP made its settings");
    let step = |mem: &mut Mem| {
        let thermal = tyres::thermal(&typed, mem, scratch, ngp);
        match host.models().filter(|m| m.tyre_is_set()) {
            Some(m) => {
                let surface = layout::surface_classes(mem, scratch);
                m.with_tyre(scratch, surface, |model| tyres::step(&typed, mem, scratch, stack, &thermal, model))
            }
            None => tyres::step(&typed, mem, scratch, stack, &thermal, None),
        }
    };
    tyres::ngp_step(&typed, mem, scratch, stack, ngp.settings, step).expect("NGP's tyre step inside the tyre's frame");
}
