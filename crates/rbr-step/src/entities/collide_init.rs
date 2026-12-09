//! `E33Mat34::CollideInit` (0x51bd30) and the grid copy it uses.

use rbr_physics::entities::layout;
use rbr_physics::entities::layout::CollideHost;
use rbr_physics::math::vec::Vec4;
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

/// `E33Mat34::CollideInit`'s calls at the original's stack pointers; `s` is the frame base
/// (`((entry - 4) & !0xf) - 0x860`, as the port's `CollideFrame`), which places each call.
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
}

impl CollideHost for CollideCalls<'_> {
    fn init_block(&mut self) {
        // The frame's query words at `+0x90` (the port's `WORDS`).
        crate::car_body::init_sub_block(self.host, &mut self.mem, self.s + 0x90);
    }

    fn gate_boxes(&mut self, body: u32) -> (Vec4, Vec4) {
        // The gate boxes at `+0xc0` and `+0xb0` (the port's `GATE_A` and `GATE_B`).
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
        crate::entities::dispatch::entity_grid(self.host, &self.mem, body)
    }

    fn build_grid(&mut self, source: u32, transform: u32, identity: u32) {
        // The contact grid at `+0x190` (the port's `GRID`).
        crate::collision::call_grid(
            self.host,
            self.s - 0x10,
            E37_GRID_COPY,
            self.s + 0x190,
            &[source, transform, identity],
        );
    }

    fn copy_from(&mut self, _sp: u32, to: u32, from: u32) {
        crate::collision::copy_vec4(self.host, &mut self.mem, to, from);
    }

    fn ray_query(&mut self, sp: u32, host: u32, a: u32, b: u32, out: u32) -> u32 {
        crate::collision::call_grid(self.host, sp, RAY_QUERY, host, &[a, b, out, 0]).eax
    }

    fn fallback_query(&mut self, sp: u32, host: u32, a: u32, out: u32) -> u32 {
        self.host.call_at(sp, FALLBACK_QUERY, host, &[a, out, 0]).eax
    }

    fn ray_clear(&mut self) {
        // The contact grid at `+0x190`.
        crate::collision::ray_clear_at(self.host, &mut self.mem, self.s + 0x190);
    }

    fn compose(&mut self, sp: u32, identity: u32, point: u32, transform: u32, out: u32) {
        crate::entities::op(self.host, sp, identity, Op::ComposeA { src: point, o2: transform, out });
    }

    fn alloc_event(&mut self, size: u32) -> u32 {
        self.host.call_at(self.s - 8, E36_ALLOC_EVENT, 0, &[size]).eax
    }

    fn init_event(&mut self, sp: u32, event: u32, kind: u32, body: u32, contact: u32, point: u32) -> u32 {
        let args = [kind, body, contact, ZERO_VEC4, point, 0];
        self.host.call_at(sp, COLL_EVENT_INIT_FULL, event, &args).eax
    }

    fn vertex_sample(&mut self, sp: u32, grid: u32, index: u32, out_a: u32, out_b: u32) {
        self.host.call_at(sp, COLGRID_SAMPLE_B, grid, &[index, out_a, out_b]);
    }

    fn edge_sample(&mut self, sp: u32, grid: u32, index: u32, t: f32, out_a: u32, out_b: u32) {
        let args = [index, t.to_bits(), out_a, out_b];
        self.host.call_at(sp, COLGRID_SAMPLE_A, grid, &args);
    }

    fn report(&mut self, sink: u32, event: u32) {
        self.slot(self.s - 8, sink, 4, &[event]);
    }

    fn lerp(&mut self, sp: u32, a: u32, b: u32, t: f32, out: u32) {
        self.host.call_at(sp, VEC_LERP, a, &[b, t.to_bits(), out]);
    }

    fn normalize(&mut self, sp: u32, vector: u32) {
        self.host.call_at(sp, E01_VEC4_NORMALIZE, vector, &[]);
    }

    fn length(&mut self, _sp: u32, vector: u32) -> f32 {
        crate::collision::length(self.host, &self.mem, vector)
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
