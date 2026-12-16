//! `CHingedRigidBody`'s simulation (`crate::entities::hinge_*`, 0x51c960-0x51ff00) and the state emit.

use crate::entities::hinge_advance;
use crate::entities::hinge_car_transform::{self, CarPathCalls};
use crate::entities::hinge_pivot::PivotCalls;
use crate::entities::hinge_pose::{PoseCalls, PoseState};
use crate::entities::hinge_refresh::{self, RefreshCalls, RefreshState};
use crate::entities::hinge_slip::SlipCalls;
use crate::entities::hinge_solve::{ContactHandles, EntryTerms, Outcome, SolveCalls, SolveTerms};
use crate::entities::layout::{self, EntityId};
use crate::entities::store::HingeStore;
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::rigid_body::impulse::ImpulseArgs;
use crate::rigid_body::layout::SolidView;

use super::entity_slots;
use crate::step::rigid_body::with_solids;
use crate::step::{aligned_frame, Host};

/// `NTweak::CBase::SetDirty` (0x52f450) on the tweak at `object` of a held hinged body: its one write, the dirty word
/// (the body's NTweak headers stay on the image), here, counted as a run ([`Host::ran_direct`]).
pub(super) fn set_dirty(host: &dyn Host, mem: &mut Mem, object: u32) {
    host.ran_direct();
    crate::step::rigid_body::set_solid_word(host, mem, object + crate::ntweak::DIRTY, 1);
}

/// The calls `SimF950` makes: `scratch` is the 16-aligned base the frame sits at (the payload slot and the nested
/// calls' entry points below it are the original's depths).
struct F950Host<'a> {
    mem: Mem,
    host: &'a dyn Host,
    scratch: u32,
}

impl hinge_advance::Calls for F950Host<'_> {
    fn integrate_unowned(&mut self, this: u32, dt: f32) -> u32 {
        crate::step::rigid_body::e43vf6c_at(self.host, &mut self.mem, self.scratch - 0x48, this, dt);
        0
    }

    /// In a held step `SetDirty`'s one write, the tweak's dirty word (the hinge's headers stay in the image; a held
    /// solid's word if its table names it), here ([`Host::ran_direct`]); else the host.
    fn mark_dirty(&mut self, at: u32) {
        set_dirty(self.host, &mut self.mem, at);
    }

    fn scale_vector(&mut self, vec: [f32; 4], s: f32, out: u32) {
        // `CFloat3::Scale`'s port, a leaf binding: no call words, counted as its run. The vector (the
        // definition's hinge axis) is staged at `-0x50`, as the mounted path stages its axis.
        let at = self.scratch - 0x50;
        Vec4::from(vec).store(&mut self.mem, at);
        self.host.ran_direct();
        crate::step::rigid_body::with_solids(self.host, &mut self.mem, |solids| {
            crate::collision::layout::scaled(solids, at, out, s)
        });
    }

    fn apply_stops(&mut self, this: u32) {
        self.host.ran_direct();
        entity_slots::limit_update(self.host, &mut self.mem, this);
    }

    fn update_pose(&mut self, this: u32) {
        self.host.ran_direct();
        sim_d160(self.host, &mut self.mem, self.scratch - 0x44, this);
    }

    fn emit_state(&mut self, _signal: u32, _sig: u32) -> u32 {
        // The body-state signal has no host consumer: an empty emit leaves nothing a later read sees
        // (the guard goes 1 then 0, eax 0): counted only.
        self.host.ran_direct();
        0
    }
}

/// Runs `run` on the solids and the hinged body at `this`, by its id in the entity table.
fn with_hinged<T>(host: &dyn Host, mem: &mut Mem, this: u32, run: impl FnOnce(&mut SolidView, EntityId) -> T) -> T {
    with_solids(host, mem, |s| {
        let body = s.entities().id(this).expect("a hinged body is in the entity table");
        run(s, body)
    })
}

/// `CHingedRigidBody::SimF950` (0x51f950) on `this` entered at `sp` with `dt`: the hinge's per-step update (see
/// `crate::entities::hinge_advance`). The payload is written in the scratch slot the original uses (`scratch - 0x30`).
pub(super) fn sim_f950_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32, dt: f32) -> u32 {
    host.ran_direct();
    let scratch = aligned_frame(host.call_esp(sp));
    let mut calls = F950Host { mem: mem.clone(), host, scratch };
    with_hinged(host, mem, this, |s, body| layout::hinge_advance_at(s, body, dt, scratch - 0x30, &mut calls))
}

/// `CHingedRigidBody::SimC960` (0x51c960), the rotation block from the hinge angle. Its eax is the sine and cosine's
/// residue, a scratch value no caller reads.
fn sim_c960(host: &dyn Host, mem: &mut Mem, this: u32) {
    with_hinged(host, mem, this, |s, body| layout::hinge_rotation(s, body));
}

/// `CHingedRigidBody::SimEA80` (0x51ea80), the sum of the active limits' residuals. The inner `SimCF10` calls are the
/// port's own, so they are not made.
fn sim_ea80(host: &dyn Host, mem: &mut Mem, this: u32) -> f32 {
    with_hinged(host, mem, this, |s, body| layout::hinge_limit_sum(s, body))
}

/// The slip term's calls on the original's objects.
struct SlipHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl SlipCalls for SlipHost<'_> {
    fn copy_vector(&mut self, to: u32, from: u32) {
        crate::step::collision::copy_vec4(self.host, &mut self.mem, to, from);
    }

    fn carry(&mut self, receiver: u32, a: u32, b: u32, out: u32) -> [f32; 3] {
        let row = crate::step::entities::load_row(self.host, &mut self.mem, a);
        let done = crate::step::entities::mb560(self.host, &mut self.mem, receiver, row, b, out);
        crate::step::entities::store_row(self.host, &mut self.mem, out, done);
        layout::vec3(&self.mem, out)
    }

    fn carry_value(&mut self, receiver: u32, vector: [f32; 4], car: u32, out: u32) -> [f32; 3] {
        let done = crate::step::entities::mb560(self.host, &mut self.mem, receiver, Vec4::from(vector), car, out);
        crate::step::entities::store_row(self.host, &mut self.mem, out, done);
        [done.x, done.y, done.z]
    }

    fn car_speed(&self, state: u32) -> f32 {
        let car = state.wrapping_sub(crate::car_body::layout::STATE);
        let held = self.host.typed().car.own.read(car, crate::car_body::layout::slot::speed_pre);
        held.unwrap_or_else(|| layout::car_speed(&self.mem, state))
    }
}

/// `CHingedRigidBody::SimCFF0` (0x51cff0) entered at `esp`, the slip term.
fn sim_cff0(host: &dyn Host, mem: &mut Mem, esp: u32, this: u32) -> f32 {
    let frame = aligned_frame(esp);
    let mut calls = SlipHost { mem: mem.clone(), host };
    with_hinged(host, mem, this, |s, body| layout::slip_term_at(s, body, frame, &mut calls))
}

/// The pivot's calls on the original's objects.
struct PivotHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
}

impl PivotCalls for PivotHost<'_> {
    fn store_vector(&mut self, at: u32, words: [u32; 3]) {
        layout::store_walk_vector(&mut self.mem, at, words);
    }

    fn carry(&mut self, receiver: u32, a: u32, b: u32, out: u32) -> [f32; 3] {
        let row = crate::step::entities::load_row(self.host, &mut self.mem, a);
        let done = crate::step::entities::mb560(self.host, &mut self.mem, receiver, row, b, out);
        crate::step::entities::store_row(self.host, &mut self.mem, out, done);
        [done.x, done.y, done.z]
    }

    fn compose_with_car(&mut self, car: u32, input: Option<[f32; 4]>, out: u32) -> [f32; 3] {
        // `CCar::BodyCompose` on values (`FrameCompose` of the car's body against the car): the definition's
        // hinge point value, composed with no image read of it.
        use crate::car_body::store::CarStore;
        let body = self.mem.body(car);
        assert_ne!(body, 0, "body_compose: the body is unset (the original halts)");
        self.host.ran_direct();
        self.host.ran_direct();
        let done = crate::step::entities::compose_a(
            self.host,
            &mut self.mem,
            body,
            input.map_or(Vec4::default(), Vec4::from),
            car,
            out,
        );
        crate::step::entities::store_row(self.host, &mut self.mem, out, done);
        [done.x, done.y, done.z]
    }
}

/// `CHingedRigidBody::SimE1D0` (0x51e1d0) entered at `esp`, the pivot and settle.
fn sim_e1d0(host: &dyn Host, mem: &mut Mem, esp: u32, this: u32) {
    let frame = aligned_frame(esp);
    let mut calls = PivotHost { mem: mem.clone(), host };
    with_hinged(host, mem, this, |s, body| layout::pivot_at(s, body, frame, &mut calls));
}

/// `SimD160`'s calls on the original's objects, at the depths below the frame: `CCar::Xform8130` (-0x6c), `MB560`
/// (-0x70), `SimC960` (-0x64) and `E34Quat::ToQuat` (-0x68). `load` and `store` read and write the body.
struct D160Host<'a> {
    mem: Mem,
    host: &'a dyn Host,
    this: u32,
}

impl PoseCalls for D160Host<'_> {
    fn load(&self) -> PoseState {
        with_hinged(self.host, &mut self.mem.clone(), self.this, |s, body| s.pose_state(body))
    }

    fn store(&mut self, state: &PoseState) {
        with_hinged(self.host, &mut self.mem, self.this, |s, body| s.store_pose_state(body, state));
    }

    fn car_transform(&mut self, car: u32, pose: [f32; 4], out: u32) {
        // `compose_body_into_world` on values: the definition's hinge point composed with the car's body
        // against the car, then against the world frame, with no image read of the point.
        use crate::car_body::store::CarStore;
        let body = self.mem.body(car);
        assert_ne!(body, 0, "body_compose: the body is unset (the original halts)");
        self.host.ran_direct();
        self.host.ran_direct();
        let first = crate::step::entities::compose_a(self.host, &mut self.mem, body, Vec4::from(pose), car, out);
        crate::step::entities::store_row(self.host, &mut self.mem, out, first);
        let frame = crate::entities::layout::identity_root();
        assert_ne!(frame, 0, "compose_body_into_world: the world frame is unset (the original halts here)");
        let done = crate::step::entities::compose_a(self.host, &mut self.mem, car, first, frame, out);
        crate::step::entities::store_row(self.host, &mut self.mem, out, done);
    }

    fn carry_into_car(&mut self, car: u32, vector: [f32; 4], identity: u32, out: u32) {
        let done = crate::step::entities::mb560(self.host, &mut self.mem, car, Vec4::from(vector), identity, out);
        crate::step::entities::store_row(self.host, &mut self.mem, out, done);
    }

    fn update_hinge_rotation(&mut self, body: u32) {
        self.host.ran_direct();
        sim_c960(self.host, &mut self.mem, body);
    }

    fn matrix_to_quaternion(&mut self, matrix: u32, out: u32) {
        crate::step::car_body::to_quat_at(self.host, &mut self.mem, matrix, out);
    }
}

/// `CHingedRigidBody::SimD160` (0x51d160) entered at `esp`, the hinge's frame update.
fn sim_d160(host: &dyn Host, mem: &mut Mem, _esp: u32, this: u32) {
    let mut calls = D160Host { mem: mem.clone(), host, this };
    with_hinged(host, mem, this, |s, body| layout::pose_at(s, body, &mut calls));
}

/// `SimEAD0`'s calls on the original's objects, at the depths below the frame: `SimE1D0`, `SimCFF0` and `SimEA80`
/// (-0xb4), and the vote (`E47Solid::Vf81x`, -0xc0) with the two vectors and 3.0. `voted` is the vote's answer, which
/// the solve's eax depends on.
struct SolveHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    scratch: u32,
    voted: bool,
}

impl SolveCalls for SolveHost<'_> {
    fn linked(&self, this: u32) -> bool {
        with_hinged(self.host, &mut self.mem.clone(), this, |s, body| s.hinge_linked(body))
    }

    fn owned(&self, this: u32) -> bool {
        with_hinged(self.host, &mut self.mem.clone(), this, |s, body| s.hinge_owned(body))
    }

    fn force_pass(&mut self, this: u32) -> u32 {
        self.host.ran_direct();
        crate::step::rigid_body::e43vf64_at(self.host, &mut self.mem, self.scratch - 0xb4, this);
        0
    }

    fn entry_terms(&self, this: u32) -> EntryTerms {
        with_hinged(self.host, &mut self.mem.clone(), this, |s, body| s.solve_entry_terms(body))
    }

    fn update_pivot(&mut self, this: u32) {
        self.host.ran_direct();
        sim_e1d0(self.host, &mut self.mem, self.scratch - 0xb4, this);
    }

    fn solve_terms(&self, this: u32) -> SolveTerms {
        with_hinged(self.host, &mut self.mem.clone(), this, |s, body| s.solve_terms(body))
    }

    fn slip_torque(&mut self, this: u32) -> f32 {
        self.host.ran_direct();
        sim_cff0(self.host, &mut self.mem, self.scratch - 0xb4, this)
    }

    fn limit_torque_sum(&mut self, this: u32) -> f32 {
        self.host.ran_direct();
        sim_ea80(self.host, &mut self.mem, this)
    }

    fn contact_load(&mut self, this: u32, frame: &ContactHandles) -> Option<([f32; 3], [f32; 3])> {
        let (args, sp) = ([frame.force, frame.torque, 3.0f32.to_bits()], self.scratch - 0xc0);
        self.voted = crate::step::rigid_body::contact_vote_at(self.host, &mut self.mem, this, sp, args) != 0;
        self.voted.then(|| (layout::vec3(&self.mem, frame.force), layout::vec3(&self.mem, frame.torque)))
    }
}

/// `CHingedRigidBody::SimEAD0` (0x51ead0) on `this` entered at `sp`: the hinge solve (writes +0x624); an unowned body
/// gets the force pass (`E43Vf64`) instead.
pub(super) fn sim_ead0_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32) -> u32 {
    host.ran_direct();
    let scratch = aligned_frame(host.call_esp(sp));
    let mut calls = SolveHost { mem: mem.clone(), host, scratch, voted: false };
    let body = host.typed().entities.id(this).expect("hinged body not in table");
    match with_solids(host, mem, |s| layout::hinge_solve_at(s, body, scratch, &mut calls)) {
        Outcome::Linked => with_solids(host, mem, |s| s.hinge_link(body)),
        Outcome::Unowned { result } => result,
        Outcome::Solved(_) if calls.voted => with_solids(host, mem, |s| s.hinge_definition(body)),
        Outcome::Solved(_) => 0,
    }
}

/// `SimEFE0`'s calls on the original's objects, each at its depth below the frame (`frame_of`, the asm's aligned frame):
/// the body's slot 36 (-0x44), the two `VfE070` (-0x5c), `CCar::BodyCompose` (-0x4c), `SimD160` (-0x44), `SimD860`
/// (-0x48, its output at -0x20) and `E37GridOps::AddEdge` (-0x48, its vector copied to -0x10 first).
struct EfeHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    scratch: u32,
    this: u32,
}

/// `SimEFE0`'s local below its frame: `SimD860`'s output.
const EFE0_D860_OUT: u32 = 0x20;

impl RefreshCalls for EfeHost<'_> {
    fn load(&self) -> RefreshState {
        with_hinged(self.host, &mut self.mem.clone(), self.this, |s, body| s.hinge_refresh_state(body))
    }

    fn store(&mut self, state: &RefreshState) {
        with_hinged(self.host, &mut self.mem, self.this, |s, body| s.store_hinge_refresh_state(body, state));
    }

    fn wake_body(&mut self, this: u32) {
        super::dispatch::wake(self.host, &mut self.mem, self.scratch - 0x44, this);
    }

    fn build_axes(&mut self, _this: u32, args: [u32; 6]) {
        // `CHingedRigidBody::VfE070` (0x51e070), a leaf called with exactly its words: no words written.
        self.host.ran_direct();
        let [origin, direction, reference, inverse_origin, axes, inverse_axes] = args;
        let handles = crate::entities::hinge_axes::AxesHandles {
            origin,
            direction,
            reference,
            inverse_origin,
            axes,
            inverse_axes,
        };
        layout::build_hinge_axes(&mut self.mem, &handles);
    }

    fn compose_with_car(&mut self, car: u32, a: u32, out: u32) {
        crate::step::car_body::body_compose_at(self.host, &mut self.mem, car, a, out);
    }

    fn update_pose(&mut self, this: u32) {
        self.host.ran_direct();
        sim_d160(self.host, &mut self.mem, self.scratch - 0x44, this);
    }

    fn offset(&mut self, this: u32, out: u32) -> [f32; 3] {
        self.host.ran_direct();
        sim_d860(self.host, &mut self.mem, self.scratch - 0x48, this, out);
        [0, 4, 8].map(|k| self.mem.f32(out + k))
    }

    fn add_grid_edge(&mut self, grid: u32, vec: [f32; 4]) {
        // `E37GridOps::AddEdge`'s port, a leaf binding: its one write, counted as its run. The grid's
        // vertices are the held car grid's, so the add runs on the collision store.
        self.host.ran_direct();
        let vec = crate::math::vec::Vec3 { x: vec[0], y: vec[1], z: vec[2] };
        crate::step::collision::on_collision(self.host, &mut self.mem, |view| {
            crate::collision::layout::grid_add_edge(view, grid, vec)
        });
    }
}

/// `SimE4F0`'s car path's calls on the original's objects, each at its depth below the frame (`frame_of`): the car's
/// slot 12 (-0x48), the body's slot 12, `ComposeA` and `MB560` (-0x50), the car's slot 0x138 (-0x5c). The car is read from
/// the body (`+0x44`) at each call, as the original reads it.
struct E4F0Host<'a> {
    mem: Mem,
    host: &'a dyn Host,
    this: u32,
    scratch: u32,
}

impl E4F0Host<'_> {
    fn car(&self) -> u32 {
        // The car from the body's parent (+0x44), through the held parent id.
        let typed = self.host.typed();
        let body = typed.entities.id(self.this).expect("hinged body not in table");
        typed.entities.parent(body).map_or(0, |id| typed.entities.address(id))
    }
}

impl CarPathCalls for E4F0Host<'_> {
    fn car_frame(&mut self, buf: u32) -> u32 {
        let car = self.car();
        let vtable = self.host.typed().entities.read(car).unwrap_or_else(|| self.mem.u32(car));
        let target = crate::exe_view::slot(vtable, 0x30);
        crate::step::call_or_trivial(self.host, self.scratch - 0x48, target, car, &[buf])
    }

    fn body_frame(&mut self, u: u32) -> u32 {
        let vtable = self.host.typed().entities.read(self.this).unwrap_or_else(|| self.mem.u32(self.this));
        let target = crate::exe_view::slot(vtable, 0x30);
        crate::step::call_or_trivial(self.host, self.scratch - 0x50, target, self.this, &[0, u])
    }

    fn carry_pose(&mut self, x: u32, a: Vec4, b: u32, c: u32) -> Vec4 {
        crate::step::entities::compose_a(self.host, &mut self.mem, x, a, b, c)
    }

    fn carry(&mut self, x: u32, a: Vec4, b: u32, c: u32) -> Vec4 {
        crate::step::entities::mb560(self.host, &mut self.mem, x, a, b, c)
    }

    fn car_forward(&mut self, vectors: [Vec4; 3], gate: u32, acc: [f32; 2]) -> [f32; 2] {
        let car = self.car();
        crate::step::entities::dispatch::dot_products(
            self.host,
            &mut self.mem,
            car,
            self.scratch - 0x5c,
            vectors,
            gate,
            acc,
        )
    }
}

struct F350Host<'a> {
    mem: Mem,
    host: &'a dyn Host,
    scratch: u32,
}

impl crate::entities::layout::ImpulseCalls for F350Host<'_> {
    fn xform(&mut self, car: u32, pose: u32) -> Vec4 {
        // The transformed axis at `-0x50`.
        let out = self.scratch - 0x50;
        crate::step::car_body::to_world_at(self.host, &mut self.mem, car, pose, out);
        Vec4::load(&self.mem, out)
    }

    fn construct(&mut self) {
        // The scratch at `-0x10`, never read: write directly to the image.
        self.host.ran_direct();
        crate::ntweak::construct_base(&mut self.mem, self.scratch - 0x10, 0);
    }

    fn scale(&mut self, vector: Vec4, scalar: f32) -> Vec4 {
        // The axis at `-0x50`, the scaled axis at `-0x20`: `CFloat3::Scale`'s port, a leaf binding.
        let (at, out) = (self.scratch - 0x50, self.scratch - 0x20);
        vector.store(&mut self.mem, at);
        self.host.ran_direct();
        crate::step::rigid_body::with_solids(self.host, &mut self.mem, |solids| {
            crate::collision::layout::scaled(solids, at, out, scalar)
        });
        Vec4::load(&self.mem, out)
    }

    fn car_impulse(&mut self, car: u32, args: ImpulseArgs) {
        crate::step::entities::dispatch::apply_impulse(self.host, &mut self.mem, car, self.scratch - 0x94, args);
    }

    fn clear_car(&mut self, car: u32, body: u32) {
        crate::step::car_body::clear480_at(self.host, &mut self.mem, car, body);
    }

    fn exclude(&mut self, body: u32, car: u32) {
        // `CEntity::E43_ExclA060` (0x51a060), on the held set: the same shift-and-zero as the original.
        self.host.ran_direct();
        let typed = self.host.typed();
        let entities = &typed.entities;
        let body_id = entities.id(body).unwrap_or_else(|| {
            panic!(
                "remove exclusion: body {body:#x} (kind {:?}) is not in the table (caller hinge body {body:#x} car {car:#x})",
                crate::entities::layout::kind_of(&self.mem, body),
            )
        });
        let car_id = entities.id(car).unwrap_or_else(|| {
            panic!(
                "remove exclusion: car {car:#x} (kind {:?}) is not in the table (caller hinge body {body:#x} car {car:#x})",
                crate::entities::layout::kind_of(&self.mem, car),
            )
        });
        entities.remove_exclusion(body_id, car_id);
    }
}

/// `CHingedRigidBody::SimE4F0` (0x51e4f0) and `CMountedRigidBody::Vf138` (0x521a50) on `this` entered at `entry` with
/// the vectors, the gate and the two floats. An unowned body forwards them to `CSolid::E43Vf138`; an owned one runs
/// the car path. The floats' new values.
pub(crate) fn sim_e4f0_at(
    host: &dyn Host,
    mem: &mut Mem,
    entry: u32,
    this: u32,
    vectors: [Vec4; 3],
    gate: u32,
    acc: [f32; 2],
) -> [f32; 2] {
    let owned = with_hinged(host, mem, this, |s, body| s.hinge_owned(body));
    if !owned {
        return crate::step::rigid_body::dot_products_at(host, mem, this, vectors, gate, acc);
    }
    let scratch = aligned_frame(host.call_esp(entry));
    let mut calls = E4F0Host { mem: mem.clone(), host, this, scratch };
    hinge_car_transform::forward_through_car(
        &mut calls,
        vectors,
        gate,
        acc,
        [scratch - 0x30, scratch - 0x20, scratch - 0x10],
    )
}

/// `CHingedRigidBody::SimF350` (0x51f350) on `this` entered at `entry` with eight words: the unowned path shares
/// `CSolid::E43Vf128`; the owned path runs `apply_impulse_owned`.
pub(crate) fn sim_f350_at(host: &dyn Host, mem: &mut Mem, entry: u32, this: u32, args: ImpulseArgs) -> u32 {
    let owned = with_hinged(host, mem, this, |s, body| s.hinge_owned(body));
    if !owned {
        crate::step::rigid_body::solid_impulse_at(host, mem, entry, this, args);
        return 0;
    }
    let scratch = aligned_frame(host.call_esp(entry));
    let mut calls = F350Host { mem: mem.clone(), host, scratch };
    with_solids(host, mem, |s| layout::apply_impulse_owned(s, this, args, &mut calls));
    0
}

/// Where a detach's frame holds what its callees take by address, from the frame's base.
struct DetachSlots {
    /// The position composed through the car.
    composed: u32,
    /// The orientation turned by the car's.
    turned: u32,
}

const DA60_SLOTS: DetachSlots = DetachSlots { composed: 0x20, turned: 0x30 };
const FD00_SLOTS: DetachSlots = DetachSlots { composed: 0, turned: 0 };
const STEP_BIG_SLOTS: DetachSlots = DetachSlots { composed: 0x40, turned: 0x50 };

/// The original callees of `SimDA60`, `SimFD00` and `StepBig`, through the host. The struct holds the function's frame
/// (its esp after the prologue) and where it keeps each value; the calls enter at the original's depths, the same in
/// the three.
struct DetachHost<'a> {
    mem: Mem,
    host: &'a dyn Host,
    scratch: u32,
    slots: DetachSlots,
}

impl DetachHost<'_> {
    /// `CCar::ToWorld` (0x4e68e0) of the vector at `local` into the frame's `out`.
    fn car_to_world(&mut self, car: u32, local: u32, out: u32) -> Vec4 {
        crate::step::car_body::to_world_at(self.host, &mut self.mem, car, local, self.scratch + out);
        Vec4::load(&self.mem, self.scratch + out)
    }
}

impl layout::PoseToWorldCalls for DetachHost<'_> {
    fn compose_a(&mut self, car: u32, src: u32, o2: u32) -> Vec4 {
        let out = self.scratch + self.slots.composed;
        let row = crate::step::entities::load_row(self.host, &mut self.mem, src);
        let done = crate::step::entities::compose_a(self.host, &mut self.mem, car, row, o2, out);
        crate::step::entities::store_row(self.host, &mut self.mem, out, done);
        done
    }

    fn quat_mul(&mut self, this: u32, b: u32) -> Vec4 {
        // `E15Shell::M83DD0`'s port, a leaf: no call words, counted as its run.
        let out = self.scratch + self.slots.turned;
        self.host.ran_direct();
        crate::step::rigid_body::with_solids(self.host, &mut self.mem, |s| {
            let p = crate::step::rigid_body::load_quat(s, this);
            let p = crate::math::quat::mul(p, crate::step::rigid_body::load_quat(s, b));
            crate::step::rigid_body::store_quat(s, out, p);
        });
        Vec4::load(&self.mem, out)
    }
}

impl layout::DetachCalls for DetachHost<'_> {
    fn pose_to_world(&mut self, mem: &mut Mem, body: u32) {
        self.host.ran_direct();
        sim_da60(self.host, mem, self.scratch - 4, body);
    }

    fn to_world_linear(&mut self, car: u32, local: u32) -> Vec4 {
        self.car_to_world(car, local, 0x30)
    }

    fn to_world_angular(&mut self, car: u32, local: u32) -> Vec4 {
        self.car_to_world(car, local, 0x20)
    }

    fn slot(&mut self, mem: &mut Mem, body: u32, slot: u32) {
        let sp = self.scratch - 4;
        match slot {
            0x48 => super::dispatch::init_pass(self.host, mem, sp, body),
            0x54 => super::dispatch::post_contact(self.host, mem, sp, body),
            0x90 => super::dispatch::wake(self.host, mem, sp, body),
            _ => unreachable!("unknown detach slot {slot:#x}"),
        }
    }

    fn clear_accumulators(&mut self, mem: &mut Mem, body: u32) {
        // `CSolid::E43ClearAcc` (0x529e60), a leaf called with exactly its words: no words written.
        self.host.ran_direct();
        entity_slots::clear_acc(self.host, mem, body);
    }

    fn unlink(&mut self, mem: &mut Mem, link: u32) {
        // `E34Link10::UnlinkA` (0x4e41a0) on the held lists while a step holds them.
        self.host.ran_direct();
        crate::step::physics_core::on_core_in(self.host, mem, |core| {
            crate::physics_core::layout::unlink_item(core, link)
        });
    }

    fn ran_init_walker_marks(&mut self) {
        // `CEntity::E43_InitBD0` (0x519bd0), a leaf called with exactly its words (stored by the caller): counted as
        // its run.
        self.host.ran_direct();
    }

    fn cell_link_at(&mut self, mem: &mut Mem, grid: u32, x: u32, y: u32) -> u32 {
        crate::step::collision::lookup_twin_at(self.host, mem, grid, f32::from_bits(x), f32::from_bits(y))
    }

    fn move_to_cell(&mut self, mem: &mut Mem, link: u32, cell: u32) {
        // `CBodyLink::MoveToCell`'s port, a leaf-shaped callee: counted as its run.
        self.host.ran_direct();
        crate::step::collision::move_to_cell_at(self.host, mem, link, cell);
    }

    fn file_in_state(&mut self, _: &mut Mem, state: u32, body: u32) {
        // `CPhysics::CState::RegWall`'s port (`register_entity`, its list tests through dispatch): counted as its run.
        // The push goes through the held lists (the detach runs in a step); the tests read the image's words.
        self.host.ran_direct();
        let t = self.host.typed();
        let mut store = crate::physics_core::layout::CoreView::new(&mut self.mem, None)
            .with_entities(Some(&t.entities))
            .with_damage_handler(t.damage_handler.as_ref());
        crate::step::physics_core::register_entity_at(self.host, &mut store, state, body);
    }

    fn emit_detach(&mut self, _signal: u32, _owner: u32) {
        // The detach signal has no host consumer: an empty emit leaves nothing a later read sees: counted only.
        self.host.ran_direct();
    }

    fn emit_event(&mut self, _signal: u32, _event: layout::DetachEvent) {
        // The body event has no host consumer: an empty emit leaves nothing a later read sees: counted only.
        self.host.ran_direct();
    }
}

impl layout::MountedDetachCalls for DetachHost<'_> {
    fn world_compose(&mut self, car: u32, point: u32) -> Vec4 {
        let out = self.scratch + self.slots.composed;
        crate::step::car_body::world_compose_at(self.host, &mut self.mem, car, point, out);
        Vec4::load(&self.mem, out)
    }

    fn quat_norm(&mut self, quat: Vec4, out: u32) {
        // `E34Quat::Norm`'s port, a leaf: no call words, counted as its run.
        let at = self.scratch + self.slots.turned;
        quat.store(&mut self.mem, at);
        self.host.ran_direct();
        crate::step::rigid_body::with_solids(self.host, &mut self.mem, |s| {
            let q = crate::math::quat::normalize(crate::step::rigid_body::load_quat(s, at));
            crate::step::rigid_body::store_quat(s, out, q);
        });
    }
}

/// `CHingedRigidBody::SimFD00` (0x51fd00) on `this` entered at `sp`: the detach from the car (`layout::detach_from_car`).
pub(crate) fn sim_fd00_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32) -> u32 {
    host.ran_direct();
    let scratch = aligned_frame(host.call_esp(sp)) - 0x90;
    let mut calls = DetachHost { mem: mem.clone(), host, scratch, slots: FD00_SLOTS };
    with_solids(host, mem, |s| layout::detach_from_car(s, this, &mut calls))
}

/// `CMountedRigidBody::StepBig` (0x522100) on `this` entered at `sp`: the mounted body's detach from the car
/// (`layout::mounted_detach`).
pub(crate) fn step_big_at(host: &dyn Host, mem: &mut Mem, sp: u32, this: u32) -> u32 {
    host.ran_direct();
    let scratch = aligned_frame(host.call_esp(sp)) - 0xb0;
    let mut calls = DetachHost { mem: mem.clone(), host, scratch, slots: STEP_BIG_SLOTS };
    with_solids(host, mem, |s| layout::mounted_detach(s, this, &mut calls))
}

/// `CHingedRigidBody::SimDA60` (0x51da60) entered at `esp`, the body's pose through its car.
fn sim_da60(host: &dyn Host, mem: &mut Mem, esp: u32, body: u32) {
    let scratch = aligned_frame(esp) - 0x40;
    let mut calls = DetachHost { mem: mem.clone(), host, scratch, slots: DA60_SLOTS };
    with_solids(host, mem, |s| layout::pose_to_world(s, body, &mut calls));
}

/// `CHingedRigidBody::SimEFE0` (0x51efe0) on `hinged`: the hinged body's frame from its definition.
pub(crate) fn sim_efe0(host: &dyn Host, mem: &mut Mem, hinged: u32) {
    host.ran_direct();
    host.ran_direct();
    let scratch = aligned_frame(host.call_esp(0));
    let mut calls = EfeHost { mem: mem.clone(), host, scratch, this: hinged };
    let at = with_hinged(host, mem, hinged, |s, body| s.refresh_handles(body, scratch - EFE0_D860_OUT));
    hinge_refresh::refresh_hinge(&mut calls, &at);
}

/// `SimD860`'s walk at the original's frame (the aligned frame of its threaded esp; its output range at
/// `frame - 0x10` names the destination for the passage test).
struct D860Host<'a> {
    mem: Mem,
    host: &'a dyn Host,
    frame: u32,
}

impl crate::entities::hinge_offset::OffsetCalls for D860Host<'_> {
    fn carry(&mut self, receiver: u32, a: [f32; 3], b: u32) -> [f32; 3] {
        // Lane 3 is RESIDUE (NaN-fill verdict, notes/physics.md); lanes 0-2 come back.
        let out = self.frame - 0x10;
        let row = Vec4 { x: a[0], y: a[1], z: a[2], w: f32::from_bits(crate::step::RESIDUE) };
        let done = crate::step::entities::mb560(self.host, &mut self.mem, receiver, row, b, out);
        [done.x, done.y, done.z]
    }
}

/// `CHingedRigidBody::SimD860` (0x51d860) entered at `esp`, its vector into `out`.
fn sim_d860(host: &dyn Host, mem: &mut Mem, esp: u32, this: u32, out: u32) {
    let input = with_hinged(host, mem, this, |s, body| s.offset_input(body));
    let mut calls = D860Host { mem: mem.clone(), host, frame: aligned_frame(esp) };
    let v = crate::entities::hinge_offset::hinge_offset(&mut calls, &input);
    for (k, x) in v.into_iter().enumerate() {
        mem.set_f32(out + 4 * k as u32, x);
    }
}
