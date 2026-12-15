//! The wheel's step (`E51Wheel::M3DD30`) and the calls around it: the pose refresh, the ground probe, `CWheel::Vf28`'s
//! finish and the strut update.

use crate::car_body::transform::{self as car_transform, FrameCompose, FrameWalk};
use crate::car_body::{accessors::signed_force, layout as car_layout, store::CarStore};
use crate::engine_driveline::layout::{self as drive_layout, DriveView};
use crate::math::vec::{Vec3, Vec4};
use crate::mem::Mem;
use crate::physics_core::detect::EdgeHit;
use crate::physics_core::layout::detect_calls::{sweep_edge_pairs, EdgeHost};
use crate::physics_core::layout::KernelArgs;
use crate::spring_damper::{StepInput, StepOutput};
use crate::tyre::layout::{self as tyre_layout, entries, StepArgs, StepOut, TyreView};
use crate::tyre::tyres::TyreId;
use crate::wheel::layout::{self, BlendCalls, CarXform, StrutCalls, WheelTuning};
use crate::wheel::layout::{slot as wheel_slot, BLEND_OPS, HUB_POSITION, TYRE_SCRATCH};

use super::{on_wheel_store, refresh_solid_at, set_dirty_held, Libm, Walk, SCRATCH_BELOW_ESP};
use crate::spring_damper::car as struts;
use crate::step::car_body::on_held_car;
use crate::step::events::{self, Event};
use crate::step::Host;
use crate::tyre::layout::car as tyres;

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
            self.host.ran_direct();
            crate::ntweak::set_dirty(&mut self.mem, object);
        }
    }

    fn tyre_def(&mut self, scratch: u32) -> u32 {
        assert!(goes_direct(self.host, tyres::holds(&self.host.typed(), scratch)), "{HELD}");
        tyres::def_pointer(&self.host.typed(), scratch)
    }

    fn refresh_solid(&mut self, wheel: u32) -> u32 {
        use crate::entities::layout::{kind_of, Body, Kind};
        assert_eq!(kind_of(&self.mem, wheel), Kind::Body(Body::Wheel), "slot 0x40 (wheel refresh)");
        refresh_solid_at(self.host, &mut self.mem, wheel)
    }
}

/// The original callees of the ground probe. `frame` is the probe's frame `S`: the callees still run by address
/// (the kernel collect's detector frame, the edge temporaries, the sweep's scratch) stage below it at the
/// original's offsets; `tuning` is the probe's per-car wheel constants for the table lerp.
struct Ground<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
    wheel: u32,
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
        self.host.ran_direct();
        let (start, end) = (Vec4::load(&self.mem, a), Vec3::load(&self.mem, b));
        let hit = crate::step::collision::edge_edge_at(self.host, &mut self.mem, pair, start, end).map(|h| EdgeHit {
            point: h.point,
            dist: h.distance,
            normal: h.normal,
            hit_word: h.material,
        });
        let _ = self.temp;
        hit
    }
}

/// The calls of the material blend: `BlendTable` on the held tyre (its coefficients as values) and the blend ops
/// on the image, as the binding runs them.
struct DirectBlends<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

impl BlendCalls for DirectBlends<'_> {
    fn blend_coefficients(&mut self, scratch: u32, i: u32, j: u32, a: f32, b: f32) -> (f32, f32) {
        // The material classes come from the game's data, always inside the tyre's frame on a recorded drive.
        let out = tyres::on_tyre(&self.host.typed(), &mut self.mem, scratch, |v, t| {
            entries::surface_friction(v, t, [i, j], [a, b])
        })
        .expect("the blend's material class is outside the tyre's frame");
        (out.first, out.second)
    }

    fn blend_materials(&mut self, ops: u32, s1: u32, s2: u32, a: f32, b: f32, z: f32) {
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| layout::blend_ops(m, ops, s1, s2, a, b, z));
    }
}

impl layout::GroundCalls for Ground<'_> {
    fn effective_radius(&mut self, scratch: u32) -> f32 {
        // The getter's state pointer is not read: the radius is the tyre's (`TyreTail_Get14`, direct on a held tyre).
        assert!(goes_direct(self.host, tyres::holds(&self.host.typed(), scratch)), "{HELD}");
        tyres::read(&self.host.typed(), scratch, |t| t.state.effective_radius)
    }

    fn table_lerp_pair(&mut self, wheel: u32) {
        // The call, and `Init` on its local block (its words the pick writes in full): two counted runs, as the
        // binding's host calls counted.
        self.host.ran_direct();
        self.host.ran_direct();
        let (mem, host) = (&mut self.mem, self.host);
        let tuning = self.tuning;
        on_wheel_store(host, mem, |m| layout::table_lerp_pair(m, wheel, tuning));
    }

    fn query_box_faces(&mut self, object: u32, centre: Vec3, half: Vec3) {
        self.host.ran_direct();
        // On the collision store (the stage blocks route the mesh faces), as `query_box_faces`'s other callers run it.
        crate::step::collision::on_grids(self.host, &mut self.mem, &[object], |s| {
            crate::collision::mesh::seg_test(s, object, centre, half, 0)
        });
    }

    fn ray_blocks_init(&mut self) {
        // The binding's own ray-blocks scratch, as the probe's frame had it (the words are not read in the port).
        let rays = self.frame + layout::PROBE_RAY_BLOCKS;
        for i in 0..8 {
            crate::step::collision::ray_seeds_at(self.host, &mut self.mem, rays + i * 0x6B0);
        }
    }

    fn ray_blocks_fini(&mut self) {
        let rays = self.frame + layout::PROBE_RAY_BLOCKS;
        for i in (0..8).rev() {
            crate::step::collision::ray_clear_at(self.host, &mut self.mem, rays + i * 0x6B0);
        }
    }

    fn collect_entities(&mut self, centre: Vec3, half: Vec3) {
        // The kernel collect still takes its centre and half extents by address: stage the values in the probe
        // frame's mesh scratch (consumed before the casts reuse it); its list goes to the binding's list scratch.
        centre.store(&mut self.mem, self.frame);
        half.store(&mut self.mem, self.frame + 0x10);
        let args = KernelArgs {
            center: self.frame,
            half_size: self.frame + 0x10,
            mask: 8,
            excluded: 0,
            out: self.frame + layout::PROBE_RAYS,
        };
        crate::step::physics_core::kernel_collect_in(self.host, &mut self.mem, self.frame - 0x20, args);
    }

    fn mesh_ray_query(&mut self, object: u32, start: Vec3, test: Vec3) -> (u32, [u32; 15]) {
        // The mesh cast still takes its segment by address: stage the values below the probe's frame; its record
        // goes to the frame's mesh scratch and comes back as words.
        start.store(&mut self.mem, self.frame - 0x40);
        test.store(&mut self.mem, self.frame - 0x30);
        let out = self.frame + layout::PROBE_MESH_OUT;
        let hit = crate::step::collision::mesh_ray_query_in(
            self.host,
            &mut self.mem,
            object,
            self.frame - 0x40,
            self.frame - 0x30,
            out,
            0,
        );
        (hit, std::array::from_fn(|k| self.mem.u32(out + 4 * k as u32)))
    }

    fn cast_ray(&mut self, a: Vec3, b: Vec3) -> (u32, [u32; 16]) {
        self.host.ran_direct();
        // The sweep still takes its segment by address: stage the values in the probe frame's mesh scratch (the
        // mesh cast's record there is consumed), the edge temporaries below the frame as before; its hit goes to
        // the binding's hit scratch and comes back as words.
        a.store(&mut self.mem, self.frame);
        b.store(&mut self.mem, self.frame + 0x10);
        let mut edges = EdgeDirect { host: self.host, mem: self.mem.clone(), temp: (self.frame - 0x120) & !0xF };
        let out = self.frame + layout::PROBE_HIT;
        let obj = sweep_edge_pairs(
            &mut self.mem,
            &mut edges,
            self.frame,
            self.frame + 0x10,
            self.frame + layout::PROBE_RAYS,
            out,
        );
        (obj, std::array::from_fn(|k| self.mem.u32(out + 4 * k as u32)))
    }

    fn hit_flag(&mut self, hit: u32) -> u32 {
        use crate::entities::layout::{kind_of, Body, Kind};
        match kind_of(&self.mem, hit) {
            // `CEntity::E43Vf154` (0x519ff0) returns zero for every non-solid kind.
            Kind::Body(Body::CarBody) | Kind::World(_) => {
                self.host.ran_direct();
                0
            }
            Kind::Body(_) => crate::step::rigid_body::vf85_at(self.host, &self.mem, hit),
        }
    }

    fn update_ray_block(&mut self, block: layout::RayBlockId, limit: f32, floor: f32) {
        self.host.ran_direct();
        let (mem, host, wheel) = (&mut self.mem, self.host, self.wheel);
        on_wheel_store(host, mem, |m| layout::update_ray_block(m, wheel, block.slot(), limit, floor));
    }

    fn segment_sweep(&mut self, a: Vec3, b: Vec3) -> (u32, f32) {
        // The sweep's tags and distance at the probe's sweep words.
        let (out, dist) = (self.frame + layout::PROBE_SWEEP_OUT, self.frame + layout::PROBE_SWEEP_DIST);
        crate::step::collision::segment_sweep_in(self.host, &mut self.mem, self.frame - 0x820, a, b, out, dist);
        (0, self.mem.f32(dist))
    }

    fn pick_contact(&mut self, wheel: u32, a: layout::RayBlockId, b: layout::RayBlockId) -> Vec4 {
        self.host.ran_direct();
        // The pick still writes its point by address: stage it in the frame's mesh scratch (consumed) and read it back.
        let out = self.frame + layout::PROBE_MESH_OUT;
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| layout::pick_contact(m, wheel, a.slot(), b.slot(), out));
        Vec4::load(&self.mem, out)
    }

    fn blend_tags(&mut self, wheel: u32, x: u32, y: u32, z: f32) {
        self.host.ran_direct();
        let mut calls = DirectBlends { host: self.host, mem: self.mem.clone() };
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| layout::blend_tags(&mut calls, m, wheel, x, y, z));
    }

    fn counted(&mut self, value: Vec4) -> Vec4 {
        self.host.ran_direct();
        value
    }
}

/// `E51Wheel::M3DD30` (0x53dd30): the wheel step.
pub(super) fn wheel_step_at(host: &dyn Host, mem: &mut Mem, wheel: u32, dt: f32) {
    host.ran_direct();
    let esp = host.call_esp(0);
    // The body's frame: `push ebp; mov ebp, esp; and esp, -0x10; sub esp, 0x284; push ebx, esi, edi` (0x290 bytes below the
    // aligned `ebp`, which is the entry's `esp - 4`): the scratch of the callees that run by address.
    let frame = ((esp - 4) & !0xF) - 0x290;
    let mut calls = Step { mem: mem.clone(), host, scratch: frame, particle_block: None };
    let slip = super::step_slip(host);
    on_wheel_store(host, mem, |m| layout::wheel_step(m, &mut calls, wheel, dt, slip));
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
    /// The tyre step's output block, for `emit_tyre_particles` to build its payload as a value.
    particle_block: Option<crate::tyre::output_block::OutputBlock>,
}

impl Step<'_> {
    /// `run` on the held tyre whose scratch is `scratch`: the wheel's calls of the tyre's setters and relaxation, on
    /// its typed state with the values as arguments, each counted as a run ([`Host::ran_direct`]).
    fn on_tyre<T>(&self, scratch: u32, run: impl FnOnce(&mut TyreView, TyreId) -> T) -> T {
        let typed = self.host.typed();
        let mut tyres = typed.car.tyres.borrow_mut();
        let id = tyres.id_of(scratch).expect(HELD);
        self.host.ran_direct();
        run(&mut tyres.view(&self.mem).with_defs(Some(&typed.defs)).with_wheels(Some(&typed.car.wheels)), id)
    }

    /// `run` on the held drive of the car at `car` (`CCar::Fwd6DB0`, `Fwd6DD0` and `Fwd43C0` forward to it), counted
    /// as a run.
    fn on_drive<T>(&mut self, car: u32, run: impl FnOnce(&mut DriveView) -> T) -> T {
        let drive = car_layout::drive_at(car);
        let typed = self.host.typed();
        assert!(crate::engine_driveline::layout::car::is_held(&typed, drive), "{HELD}");
        self.host.ran_direct();
        crate::engine_driveline::layout::car::on_drive(&typed, &mut self.mem, drive, run)
    }
}

/// The car's frame compose for the wheel's world compose: `ComposeA` on the entity through the host, as
/// `car_body`'s [`car_calls`](crate::step::car_body::car_calls) runs it (the compose writes all four lanes of the out).
struct Compose<'a> {
    host: &'a dyn Host,
}

impl FrameCompose for Compose<'_> {
    fn compose_frames(&mut self, entity: u32, a: u32, t: u32, out: u32) -> u32 {
        self.host
            .with_image(&mut |mem| {
                let row = crate::step::entities::load_row(self.host, mem, a);
                let done = crate::step::entities::compose_a(self.host, mem, entity, row, t, out);
                crate::step::entities::store_row(self.host, mem, out, done);
                Some(out)
            })
            .expect("compose_frames requires runner image")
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
        // Lane 3 is RESIDUE (NaN-fill verdict, notes/physics.md); only lanes 0-2 of the result are read.
        let w = f32::from_bits(crate::step::RESIDUE);
        let row = Vec4 { x: a.x, y: a.y, z: a.z, w };
        let done = crate::step::entities::mb560(self.host, &mut self.mem, entity, row, b, self.scratch + 0x10);
        Vec3 { x: done.x, y: done.y, z: done.z }
    }
}

impl layout::StepCalls for Step<'_> {
    fn strut_name(&mut self, strut: u32) -> u32 {
        let typed = self.host.typed();
        assert!(goes_direct(self.host, struts::holds(&typed, strut)), "{HELD}");
        struts::definition_of(&typed, strut)
    }

    fn set_dirty(&mut self, object: u32) {
        assert!(set_dirty_held(self.host, object), "{HELD}");
    }

    fn refresh(&mut self, this: u32, travel: f32) {
        refresh_in(self.host, &mut self.mem, this, travel);
    }

    fn force_path(&mut self) -> layout::ForcePath {
        self.host.models().map_or_else(Default::default, |m| m.force_path())
    }

    fn ground_probe(&mut self, this: u32) -> layout::GroundProbeOut {
        self.host.ran_direct();
        let f = self.scratch;
        // The probe's frame below this call's words, as the binding's entry computes it.
        let frame = ((f - 0xC - 4) & !0xF) - layout::PROBE_PROLOGUE;
        let tuning = super::probe_tuning_mem(self.host, &self.mem);
        let mut calls = Ground { mem: self.mem.clone(), host: self.host, frame, wheel: this, tuning: tuning.wheel };
        let (mem, host) = (&mut self.mem, self.host);
        let (hit, point, normal) = on_wheel_store(host, mem, |m| layout::ground_probe(m, &mut calls, this, tuning));
        if hit == 0 {
            // The early return writes neither out slot: the miss's normal is what the step's scratch held (stack
            // residue the contact-less branch reads; a NaN-fill evidence candidate).
            let (out, normal) = (f + 0x130, f + 0x140);
            return layout::GroundProbeOut {
                hit,
                point: Vec4::load(&self.mem, out),
                normal: Vec4::load(&self.mem, normal),
            };
        }
        layout::GroundProbeOut { hit, point, normal }
    }

    fn car_slot(&mut self, car: u32) -> u32 {
        // The car's slot 12 (`[[car] + 0x30]`): the identity getter (`E43PairWalk::MFc00`, 0x519c00).
        let slot = self.mem.u32(self.mem.u32(car) + 0x30);
        assert_eq!(slot, crate::step::entities::NODE_OF, "car_slot: slot 12 is not the identity getter");
        self.host.ran_direct();
        car
    }

    fn pair_walk(&mut self, walker: u32, a: Vec4, b: u32) -> Vec4 {
        crate::step::entities::mb560(self.host, &mut self.mem, walker, a, b, self.scratch + 0x230)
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
        let b = f + 0x1C0;
        // The knuckle's three lanes: the held wheel's typed value, as the binding reads them.
        let v = super::read_wheel(self.host, &self.mem, this, wheel_slot::neg_knuckle_z).xyz();
        let mut walk = WalkVec { host: self.host, mem: self.mem.clone(), scratch: f + 0x210 };
        let w = car_transform::to_world(&mut walk, &self.mem, car, v);
        // Three lanes written, the fourth untouched, as the binding leaves it; its word at `f + 0x1CC` is never
        // written, and holds 0 on the recorded drives (drive2 3000 steps: every `dead_bits` 0x0, the signal's word 19
        // 0x0), so the w lane is `RESIDUE` (0.0).
        self.mem.set_f32(b, w.x);
        self.mem.set_f32(b + 4, w.y);
        self.mem.set_f32(b + 8, w.z);
        Vec4 { x: w.x, y: w.y, z: w.z, w: f32::from_bits(crate::step::RESIDUE) }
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
        // The tyre-particle tags block starts zeroed in the particle payload built below; keep the accounting.
        self.host.ran_direct();
    }

    fn point_velocity(&mut self, body: u32, point: Vec4) -> Vec3 {
        self.host.ran_direct();
        crate::step::rigid_body::with_solids(self.host, &mut self.mem, |s| {
            crate::rigid_body::solid_rows::point_velocity_at(s, body, point)
        })
    }

    // NGP's strut step (0x10059f70) on the held strut.
    fn spring_step(&mut self, strut: u32, input: StepInput) -> StepOutput {
        let typed = self.host.typed();
        assert!(struts::holds(&typed, strut), "{HELD}");
        let ngp = typed.defs.ngp().strut();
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
        let typed = self.host.typed();
        let ngp = tyres::thermal(&typed, &self.mem, scratch, typed.defs.ngp().tyre(typed.air.atmosphere()));
        self.on_tyre(scratch, |t, id| entries::relax_and_count(t, id, x, &ngp))
    }

    // NGP's wrapper (0x1005b660) on the held tyre: takes typed `StepArgs` directly, stores any output block into the
    // particle payload buffer (`f + 0x1E0`) for `emit_tyre_particles`, and returns `StepOut`.
    fn tyre_step(&mut self, scratch: u32, args: StepArgs) -> StepOut {
        let this = scratch.wrapping_sub(TYRE_SCRATCH);
        assert!(tyres::holds(&self.host.typed(), scratch), "{HELD}");
        let out = ngp_tyre_step_typed(self.host, &mut self.mem, scratch, this + BLEND_OPS, &args);
        self.host.ran_direct();
        self.host.tyre_stepped(scratch, args.dt);
        // Kept for `emit_tyre_particles`'s payload (the model reads no block from the return, as before).
        self.particle_block = out.block;
        StepOut { sticking_load: Some(out.sticking_load.unwrap_or(0.0)), block: None, ..out }
    }

    fn carcass_edges(&mut self, this: u32, hub: Vec4) {
        self.host.ran_direct();
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| layout::carcass_edges_typed(m, this, hub));
    }

    fn edge_forces(&mut self, this: u32, force: Vec4) -> Vec4 {
        self.host.ran_direct();
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| layout::edge_forces_typed(m, this, force))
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
        let mut walk = Walk { mem: self.mem.clone(), host: self.host, scratch: self.scratch - 0x800 };
        let (mem, host) = (&mut self.mem, self.host);
        on_wheel_store(host, mem, |m| layout::spin_cross_typed(&mut walk, m, this))
    }

    fn emit_tyre_particles(&mut self, this: u32, normal: Vec4, _multi_tire: u32) {
        // The tyre-particle payload as a typed event, built as a value. Lanes nothing writes (the gaps between
        // the fields, and the block's lanes on the no-contact path, which no recorded drive reaches here) are
        // `RESIDUE` (0), as the residue rule covers unwritten stack words: the original leaves frame residue
        // there (the walk vectors at +0x30..+0x3f), which no payload reader reads.
        let mut payload = [0u8; crate::step::runner::TYRE_PARTICLES_BYTES];
        let mut put = |at: usize, words: &[u32]| {
            for (k, w) in words.iter().enumerate() {
                let o = at + 4 * k;
                payload[o..o + 4].copy_from_slice(&w.to_le_bytes());
            }
        };
        let vec4 = |v: Vec4| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits(), v.w.to_bits()];
        let index = self.host.typed().car.wheels.pointers_of(this).expect("a wheel of the car").index;
        put(0x00, &[index]);
        if let Some(b) = &self.particle_block {
            put(0x10, &vec4(b.edge_a));
            put(0x20, &vec4(b.edge_b));
            put(0x50, &vec4(b.motion));
            put(0x80, &[b.mark_a.to_bits(), b.mark_b.to_bits(), b.soil_flow.to_bits(), b.sink_depth_bits]);
            put(0x90, &[b.slip_phase_bits]);
            put(0x98, &[b.slip_area.to_bits()]);
            put(0xac, &[b.valid]);
        }
        put(0x40, &vec4(normal));
        let tags = super::read_wheel(self.host, &self.mem, this, wheel_slot::last_tags);
        put(0xa0, &[tags[0], tags[1], tags[2]]);
        self.host.ran_direct();
        self.host.event(Event::TyreParticles(payload));
    }
}

/// `CWheel::Vf28` (0x53f230, thiscall, plain `ret`): `layout::finish`, with the frame of the body (`push ebp; mov ebp,
/// esp; and esp, -0x10; sub esp, 0x94; push ebx, esi, edi`: 0xa0 bytes below the aligned `ebp`).
pub(super) fn finish_at(host: &dyn Host, mem: &mut Mem, wheel: u32) -> u32 {
    host.ran_direct();
    let esp = host.call_esp(0);
    let frame = ((esp - 4) & !0xF) - 0xA0;
    let mut calls = Finish { host, mem: mem.clone() };
    layout::finish(mem, &mut calls, wheel, frame)
}

/// The original callees `Vf28` makes, run directly (the emit's payload still by address, see `finish`).
struct Finish<'a> {
    host: &'a dyn Host,
    mem: Mem,
}

impl layout::FinishCalls for Finish<'_> {
    fn reset_outputs(&mut self, strut: u32) {
        // `CSpringDamper::ResetOutputs` (0x52e010) on the held strut, its signal as a typed event.
        self.host.ran_direct();
        let signal = struts::reset_outputs(&self.host.typed(), &mut self.mem, strut);
        self.host.event(Event::Damper { strut, signal });
    }

    fn tyre_def(&mut self, scratch: u32) {
        // `TyreTail_Get10` (0x5326b0) returns the setup pointer, which the finish does not use.
        assert!(tyres::holds(&self.host.typed(), scratch), "the finish holds the car's tyres");
        self.host.ran_direct();
    }

    fn probe_ground(&mut self, this: u32, drop: f32) {
        // The vote's index and new drop feed only the transform the port does not run.
        crate::step::rigid_body::probe_ground_at(self.host, &mut self.mem, this, drop);
    }

    fn emit(&mut self, _signal: u32, payload: u32) {
        // The tyre-particle payload as a typed event (the finish never runs on the recorded drives).
        self.host.ran_direct();
        self.host.event(Event::TyreParticles(events::payload(&self.mem, payload)));
    }

    fn emit_noise(&mut self, _scratch: u32) {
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

impl CarXform for Strut<'_> {
    fn body_to_world_pair(&mut self, car: u32, a: Option<Vec4>) -> Vec4 {
        let (a_at, out) = (self.scratch, self.scratch + 0x10);
        let src = match a {
            Some(v) => {
                v.store(&mut self.mem, a_at);
                a_at
            }
            None => 0,
        };
        crate::step::car_body::body_to_world_pair_at(self.host, &self.mem, car, src, out);
        Vec4::load(&self.mem, out)
    }

    fn body_compose(&mut self, car: u32, a: Option<Vec4>) -> Vec4 {
        let (a_at, out) = (self.scratch, self.scratch + 0x10);
        let src = match a {
            Some(v) => {
                v.store(&mut self.mem, a_at);
                a_at
            }
            None => 0,
        };
        crate::step::car_body::body_compose_at(self.host, &mut self.mem, car, src, out);
        Vec4::load(&self.mem, out)
    }
}

impl StrutCalls for Strut<'_> {
    fn strut_name(&mut self, strut: u32) -> u32 {
        // `NTweak::CBase::GetName`, a leaf: the held strut's definition pointer.
        struts::definition_of(&self.host.typed(), strut)
    }

    fn mark_dirty(&mut self, object: u32) {
        if !set_dirty_held(self.host, object) {
            self.host.ran_direct();
            crate::ntweak::set_dirty(&mut self.mem, object);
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

/// `E51Wheel::M3D030` (0x53d030) on `wheel`: the strut's update after the car's frames (`layout::update_strut`).
pub(crate) fn update_strut(host: &dyn Host, mem: &mut Mem, wheel: u32) {
    host.ran_direct();
    host.ran_direct();
    let esp = host.call_esp(0);
    let mut calls = Strut { mem: mem.clone(), host, scratch: esp - SCRATCH_BELOW_ESP };
    let mut libm = Libm { host };
    super::on_wheel_store(host, mem, |m| layout::update_strut(&mut calls, &mut libm, m, wheel));
}

/// NGP's tyre step (0x1005b660) on the held tyre whose scratch is at `scratch`, taking its typed [`StepArgs`] directly.
fn ngp_tyre_step_typed(host: &dyn Host, mem: &mut Mem, scratch: u32, patch: u32, args: &StepArgs) -> StepOut {
    let typed = host.typed();
    let ngp = typed.defs.ngp().tyre(typed.air.atmosphere());
    let heat = ngp.surface_heat.expect("NGP's tyre step before NGP made its settings");
    let step = |mem: &mut Mem, scale: Option<f32>| {
        // Reload material after `ngp_step_typed` applied NGP's speed factor to the patch's three loads.
        let args = StepArgs { material: tyre_layout::load_material(mem, patch), ..*args };
        let thermal = tyres::thermal(&typed, mem, scratch, ngp);
        match host.models().filter(|m| m.tyre_is_set()) {
            Some(m) => {
                let surface = layout::surface_classes_typed(Some(&typed.car.wheels), mem, scratch);
                m.with_tyre(scratch, surface, |model| {
                    tyres::step_typed(&typed, mem, scratch, &args, &thermal, model, scale)
                })
            }
            None => tyres::step_typed(&typed, mem, scratch, &args, &thermal, None, scale),
        }
    };
    tyres::ngp_step_typed(&typed, mem, scratch, patch, heat, step).expect("NGP's tyre step inside the tyre's frame")
}
