//! `E33Mat34::CollideInit` (0x51bd30) and the grid copy it uses.

use rbr_physics::entities::layout;
use rbr_physics::entities::layout::{CollideHost, Contact, QueryOut};
use rbr_physics::entities::store::EntityStore;
use rbr_physics::math::vec::{Vec3, Vec4};
use rbr_physics::mem::Mem;
use rbr_physics::physics_core::layout::ZERO_VEC4;

use crate::collision::{
    COLGRID_SAMPLE_A, COLGRID_SAMPLE_B, COLL_EVENT_INIT_FULL, E01_VEC4_NORMALIZE, E36_ALLOC_EVENT, E37_GRID_COPY,
};
use crate::entities::{Op, MAT_COLLIDE_INIT};
use crate::{Ctx, Decline, Host, Regs, Return};

const SEGMENT_GATE: u32 = 0x4ff070;
const RAY_QUERY: u32 = 0x4fd760; // E38Ops::M_D760X
const FALLBACK_QUERY: u32 = 0x4febc0; // E38Ops::M_EBC0
const VEC_LERP: u32 = 0x473c90; // E11_VecLerp

/// `E33Mat34::CollideInit`'s calls; `s` is the frame base (`((entry - 4) & !0xf) - 0x860`), which places each call at
/// the original's depth. The contact grid lives at `+0x190`.
struct CollideCalls<'a> {
    host: &'a dyn Host,
    mem: Mem,
    s: u32,
}

impl CollideCalls<'_> {
    fn slot(&self, sp: u32, entity: u32, slot: u32, args: &[u32]) -> u32 {
        let target = layout::vtable_target(&self.mem, entity, slot);
        self.host.call_at(sp, target, entity, args).eax
    }

    fn grid(&self) -> u32 {
        self.s + 0x190
    }

    fn system(&self) -> u32 {
        rbr_physics::stage::layout::CollisionQuery::EntityCollision.system(&self.mem)
    }

    fn ray_query_at(&mut self, a: u32, b: u32, out: u32) -> u32 {
        let system = self.system();
        crate::collision::call_grid(self.host, self.s - 0x14, RAY_QUERY, system, &[a, b, out, 0]).eax
    }

    fn fallback_query_at(&mut self, a: u32, out: u32) -> u32 {
        let system = self.system();
        self.host.call_at(self.s - 0x10, FALLBACK_QUERY, system, &[a, out, 0]).eax
    }



    fn alloc_event_at(&mut self) -> u32 {
        self.host
            .call_at(self.s - 8, E36_ALLOC_EVENT, 0, &[rbr_physics::collision::layout::EVENT_SIZE])
            .eax
    }

    fn init_full_at(&mut self, event: u32, args: [u32; 6]) -> u32 {
        self.host.call_at(self.s - 0x1c, COLL_EVENT_INIT_FULL, event, &args).eax
    }

    fn query_out(&self, out: u32) -> QueryOut {
        QueryOut {
            point: Vec4::load(&self.mem, out),
            plane: Vec4::load(&self.mem, out + 0x10),
            words: [self.mem.u32(out + 0x28), self.mem.u32(out + 0x2c), self.mem.u32(out + 0x24)],
            t: self.mem.f32(out + 0x30),
        }
    }

    fn identity(&self) -> u32 {
        self.mem.u32(layout::ROOT_IDENTITY)
    }
}

impl CollideHost for CollideCalls<'_> {
    fn init_block(&mut self) {
        // The frame's query words at `+0x90`.
        crate::car_body::init_sub_block(self.host, &mut self.mem, self.s + 0x90);
    }

    fn gate_boxes(&mut self, body: u32) -> (Vec4, Vec4) {
        // The gate boxes at `+0xc0` and `+0xb0`.
        let (a, b) = (self.s + 0xc0, self.s + 0xb0);
        self.slot(self.s - 0xc, body, 0x120, &[a, b]);
        (Vec4::load(&self.mem, a), Vec4::load(&self.mem, b))
    }

    fn segment_gate(&mut self, host: u32, a: Vec4, b: Vec4) -> u32 {
        // The gate boxes at `+0xc0` and `+0xb0`.
        let (gate_a, gate_b) = (self.s + 0xc0, self.s + 0xb0);
        a.store(&mut self.mem, gate_a);
        b.store(&mut self.mem, gate_b);
        self.host.call_at(self.s - 0x10, SEGMENT_GATE, host, &[gate_a, gate_b, 0]).eax
    }

    fn transform(&mut self, body: u32) -> u32 {
        let target = layout::vtable_target(&self.mem, body, 0x30);
        crate::call_or_trivial(self.host, self.s - 8, target, body, &[])
    }

    fn grid_source(&mut self, body: u32) -> u32 {
        self.slot(self.s - 0xC, body, 0x118, &[])
    }

    fn build_grid(&mut self, source: u32, transform: u32, identity: u32) {
        crate::collision::call_grid(self.host, self.s - 0x10, E37_GRID_COPY, self.grid(), &[
            source,
            transform,
            identity,
        ]);
    }

    fn grid_point(&mut self) -> Vec4 {
        Vec4::load(&self.mem, self.grid() + 0x20)
    }

    fn grid_count(&mut self) -> u32 {
        self.mem.grid_count(self.grid())
    }

    fn pair_count(&mut self) -> u32 {
        u32::from(self.mem.u8(self.grid() + 0x68c))
    }

    fn pair_boxes(&mut self, index: u32) -> (Vec4, Vec4) {
        let pair = self.grid() + 0x484 + 6 * index;
        let first = self.grid() + 0x40 + 16 * u32::from(self.mem.u8(pair));
        let second = self.grid() + 0x40 + 16 * u32::from(self.mem.u8(pair + 1));
        (Vec4::load(&self.mem, first), Vec4::load(&self.mem, second))
    }

    fn copy_query_point(&mut self, query: Vec4) -> Vec4 {
        self.host.ran_direct();
        query
    }

    fn query_first(&mut self, point: Vec4, index: u32) -> Option<QueryOut> {
        // The point at `+0x20`, the edge in the grid, the output at `+0xd0`.
        let (at, out) = (self.s + 0x20, self.s + 0xd0);
        point.store(&mut self.mem, at);
        let edge = self.grid() + 0x40 + 16 * index;
        let hit = self.ray_query_at(at, edge, out);
        (hit != 0).then(|| self.query_out(out))
    }

    fn query_pair(&mut self, index: u32) -> Option<QueryOut> {
        // The pair's boxes in the grid, the output at `+0xd0`.
        let grid = self.grid();
        let pair = grid + 0x484 + 6 * index;
        let first = grid + 0x40 + 16 * u32::from(self.mem.u8(pair));
        let second = grid + 0x40 + 16 * u32::from(self.mem.u8(pair + 1));
        let out = self.s + 0xd0;
        let hit = self.ray_query_at(first, second, out);
        (hit != 0).then(|| self.query_out(out))
    }

    fn query_pair_reverse(&mut self, index: u32) -> Option<QueryOut> {
        // The reverse output at `+0x150`.
        let grid = self.grid();
        let pair = grid + 0x484 + 6 * index;
        let first = grid + 0x40 + 16 * u32::from(self.mem.u8(pair));
        let second = grid + 0x40 + 16 * u32::from(self.mem.u8(pair + 1));
        let out = self.s + 0x150;
        let hit = self.ray_query_at(second, first, out);
        (hit != 0).then(|| self.query_out(out))
    }

    fn query_probe(&mut self, hit: Vec4, contact: Vec4) -> Option<QueryOut> {
        // The hit at `+0x70` (three lanes, as the original's `store3`), the contact at `+0x60`, the output at `+0xd0`.
        let (hit_at, contact_at, out) = (self.s + 0x70, self.s + 0x60, self.s + 0xd0);
        for (k, lane) in [hit.x, hit.y, hit.z].into_iter().enumerate() {
            self.mem.set_f32(hit_at + 4 * k as u32, lane);
        }
        contact.store(&mut self.mem, contact_at);
        let hit_eax = self.ray_query_at(hit_at, contact_at, out);
        (hit_eax != 0).then(|| self.query_out(out))
    }

    fn fallback_query(&mut self, point: Vec4) -> Option<QueryOut> {
        // The point at `+0x20`, the output at `+0xd0`.
        let (at, out) = (self.s + 0x20, self.s + 0xd0);
        point.store(&mut self.mem, at);
        let hit = self.fallback_query_at(at, out);
        (hit != 0).then(|| self.query_out(out))
    }

    fn ray_clear(&mut self) {
        let grid = self.grid();
        crate::collision::ray_clear_at(self.host, &mut self.mem, grid);
    }

    fn compose_edge(&mut self, index: u32, transform: u32) -> Vec4 {
        // The edge in the grid, the contact at `+0x60`.
        let edge = self.grid() + 0x40 + 16 * index;
        let out = self.s + 0x60;
        let identity = self.identity();
        crate::entities::op(self.host, self.s - 0x10, identity, Op::ComposeA { src: edge, o2: transform, out });
        Vec4::load(&self.mem, out)
    }

    fn compose_point(&mut self, point: Vec4, transform: u32) -> Vec4 {
        // The point at `+0x20`, in place.
        let at = self.s + 0x20;
        point.store(&mut self.mem, at);
        let identity = self.identity();
        crate::entities::op(self.host, self.s - 0x10, identity, Op::ComposeA { src: at, o2: transform, out: at });
        Vec4::load(&self.mem, at)
    }

    fn compose_contact(&mut self, contact: Vec4, transform: u32) -> Vec4 {
        // The contact at `+0x60`, in place.
        let at = self.s + 0x60;
        contact.store(&mut self.mem, at);
        let identity = self.identity();
        crate::entities::op(self.host, self.s - 0x10, identity, Op::ComposeA { src: at, o2: transform, out: at });
        Vec4::load(&self.mem, at)
    }

    fn init_grid_event(&mut self, kind: u32, body: u32, contact: Contact) -> u32 {
        // The contact at `+0x60` (point, hit at `+0x70`, plane at `+0x80`, words at `+0x90`, zeros at `+0x9c`,
        // scale at `+0xa4`, owner at `+0xa8`); `InitFull`'s point is the hit at `+0x70`.
        let event = self.alloc_event_at();
        if event == 0 {
            return 0;
        }
        let base = self.s + 0x60;
        contact.point.store(&mut self.mem, base);
        contact.hit.store(&mut self.mem, base + 0x10);
        contact.plane.store(&mut self.mem, base + 0x20);
        for (k, w) in contact.words.into_iter().enumerate() {
            self.mem.set_u32(base + 0x30 + 4 * k as u32, w);
        }
        // The zeros at `+0x3c` and `+0x40` stay as the stack holds them (0): the original zeroes them, which the
        // same-image check does not see.
        self.mem.set_f32(base + 0x44, contact.scale);
        self.mem.set_u32(base + 0x48, contact.owner);
        let args = [kind, body, base, ZERO_VEC4, base + 0x10, 0];
        self.init_full_at(event, args)
    }

    fn init_point_event(
        &mut self,
        kind: u32,
        body: u32,
        point: Vec4,
        hit: Vec4,
        _plane: Vec4,
        _words: [u32; 3],
        _t: f32,
        pair_index: u32,
        second_pass: bool,
    ) -> u32 {
        // The point contact at `+0x20` (the composed point, the pair index at `+0x5c` and, after the second pass,
        // the normal source pointer at `+0x3c`); the other words stay as the stack holds them (0). `InitFull`'s point
        // is the hit at `+0x70`.
        let event = self.alloc_event_at();
        if event == 0 {
            return 0;
        }
        let base = self.s + 0x20;
        point.store(&mut self.mem, base);
        if second_pass {
            self.mem.set_u32(base + 0x1c, self.s + 0xd0 + 0x10);
        }
        self.mem.set_u32(base + 0x3c, pair_index);
        hit.store(&mut self.mem, self.s + 0x70);
        let args = [kind, body, base, ZERO_VEC4, self.s + 0x70, 0];
        self.init_full_at(event, args)
    }

    fn vertex_sample(&mut self, event: u32, index: u32) {
        self.host.call_at(self.s - 0x10, COLGRID_SAMPLE_B, self.grid(), &[index, event + 0xa4, event + 0xa8]);
    }

    fn edge_sample(&mut self, event: u32, index: u32, t: f32) {
        let args = [index, t.to_bits(), event + 0xa4, event + 0xa8];
        self.host.call_at(self.s - 0x14, COLGRID_SAMPLE_A, self.grid(), &args);
    }

    fn report(&mut self, sink: u32, event: u32) {
        self.slot(self.s - 8, sink, 4, &[event]);
    }

    fn lerp(&mut self, a: Vec4, b: Vec4, t: f32) -> Vec4 {
        // The inputs at `+0xd0` and `+0x150`, the output at `+0x60`.
        let (a_at, b_at, out) = (self.s + 0xd0, self.s + 0x150, self.s + 0x60);
        a.store(&mut self.mem, a_at);
        b.store(&mut self.mem, b_at);
        self.host.call_at(self.s - 0x10, VEC_LERP, a_at, &[b_at, t.to_bits(), out]);
        Vec4::load(&self.mem, out)
    }

    fn normalize(&mut self, vector: Vec3) -> Vec3 {
        // The direction at `+0x40` (three lanes, as the original's `store3`).
        let at = self.s + 0x40;
        for (k, lane) in [vector.x, vector.y, vector.z].into_iter().enumerate() {
            self.mem.set_f32(at + 4 * k as u32, lane);
        }
        self.host.call_at(self.s - 4, E01_VEC4_NORMALIZE, at, &[]);
        Vec3 { x: self.mem.f32(at), y: self.mem.f32(at + 4), z: self.mem.f32(at + 8) }
    }

    fn to_second_length(&mut self, to_second: Vec3) -> f32 {
        // `CFloat3::Length` is a leaf run as the port: no stack words, counted as a run.
        self.host.ran_direct();
        to_second.length3()
    }

    fn span_length(&mut self, span: Vec3) -> f32 {
        self.host.ran_direct();
        span.length3()
    }
}

/// E33Mat34::CollideInit (0x51bd30): thiscall on bodyB with `(a, b, c)`, ret 0xc; eax is 1 when a contact was reported.
pub(super) fn collide_init_run(ctx: &mut Ctx, r: &Regs) -> Result<Return, Decline> {
    let [body, _, sink, ..] = r.stack;
    let s = ((r.esp - 4) & !0xF) - 0x860;
    let mut calls = CollideCalls { host: ctx.host, mem: ctx.mem.clone(), s };
    let eax = layout::collide_init(&mut calls, &mut ctx.mem, r.ecx, body, sink, r.esp);
    Ok(Return::void(eax, 12))
}

/// `E33Mat34::CollideInit` on `this` with `(body, 0, sink)` from a caller, its eax. While the runner holds the
/// state, a Rust call at `sp` (its frame on the image below `sp`, as the call places it; none of the call's words, its
/// binding not entered); elsewhere the call at `sp`.
pub(crate) fn collide_init(host: &dyn Host, sp: u32, this: u32, body: u32, sink: u32) -> u32 {
    let s = ((sp - 4) & !0xF) - 0x860;
    let args = [body, 0, sink];
    if sp != 0 {
        let eax = host.with_image(&mut |mem| {
            let mut calls = CollideCalls { host, mem: mem.clone(), s };
            Some(layout::collide_init(&mut calls, mem, this, body, sink, sp))
        });
        host.ran_direct();
        return eax.expect("the port runs");
    }
    host.call_at(sp, MAT_COLLIDE_INIT, this, &args).eax
}
