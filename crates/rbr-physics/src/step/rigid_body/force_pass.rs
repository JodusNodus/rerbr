//! The force pass (`CSolid::E43Vf64`) with its own contact list step, and the response (`E43Vf140`, `CMountedRigidBody::Vf128`).

use crate::math::vec::Vec3;
use crate::mem::Mem;
use crate::rigid_body::contact_list::{Event, ListHost, Record};
use crate::rigid_body::force::{force_pass, ForceHost};
use crate::rigid_body::host::{BodyCalls, HostUnavailable};
use crate::rigid_body::layout::{self, Body, Def, Vec4};
use crate::rigid_body::response::ResponseHost;
use crate::rigid_body::store::RigidStore;

use super::contact_vote_at;
use super::with_solids;
use crate::step::entities::dispatch;
use crate::step::events::Event as StepEvent;
use crate::step::{aligned_frame, Host};

// The force pass, with its own contact list step (its transforms differ from `BigB`'s).

/// The temporaries' offsets from [`Calls::temp`].
const SRC: u32 = 0x00;
const DST: u32 = 0x10;
const LIST_CELL: u32 = 0x30;
const COUNT_CELL: u32 = 0x34;
/// Bytes below the entry the temporaries take (the host calls' frames start 0x1000 below).
const TEMPS: u32 = 0x100;

/// The parent path in `CSolid::E43Vf140`. The original's frame is the aligned local area after its three callee-saves;
/// all nested calls use the exact stack slots and scratch vectors from that frame.
struct ResponseCalls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    point: Vec4,
    scratch: u32,
}

impl ResponseHost for ResponseCalls<'_> {
    fn parent_response(&mut self, parent: u32, _point: Vec4) -> Vec4 {
        // Slot 0x140 goes to the kind dispatch. Only the three lanes are read (the response sums x, y, z).
        let (velocity, _) = crate::step::entities::dispatch::response(
            self.host,
            &mut self.mem,
            parent,
            self.scratch.wrapping_sub(12),
            self.point,
        );
        velocity.extend(0.0)
    }

    fn compose(&mut self, parent: u32, _point: Vec4) -> Vec4 {
        let output = self.scratch + 0x10;
        let walker = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
        let done = crate::step::entities::compose_a(self.host, &mut self.mem, walker, self.point, parent, output);
        crate::step::entities::store_row(self.host, &mut self.mem, output, done);
        done
    }

    fn parent_transform(&mut self, parent: u32, value: Vec4) -> Vec4 {
        let input = self.scratch + 0x20;
        let output = self.scratch + 0x30;
        let walker = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
        value.store(&mut self.mem, input);
        let done = crate::step::entities::mb560(self.host, &mut self.mem, parent, value, walker, output);
        crate::step::entities::store_row(self.host, &mut self.mem, output, done);
        done
    }
}

/// `CSolid::E43Vf140` on `this` entered at `entry` with the `point`, as the binding runs it: the response's three
/// lanes. The parent response goes to the kind dispatch.
pub(crate) fn response_at(host: &dyn Host, mem: &mut Mem, this: u32, entry: u32, point: Vec4) -> Vec3 {
    let aligned = crate::step::aligned_frame(entry);
    let frame = aligned.wrapping_sub(0x34).wrapping_sub(12);
    let mut calls = ResponseCalls { mem: mem.clone(), host, point, scratch: frame };
    super::with_solids(host, mem, |s| layout::solid_response(s, this, point, &mut calls))
}

/// `CSolid::E43Vf64` entered at `esp` on `this`, as the binding runs it.
pub(crate) fn e43vf64_at(host: &dyn Host, mem: &mut Mem, esp: u32, this: u32) {
    let host: &dyn Host = &crate::step::car_body::Frame::new(host, esp);
    let frame = aligned_frame(esp) - 0x50;
    crate::step::entities::walk_at(
        host,
        mem,
        frame - 4,
        this,
        crate::step::entities::EntityWalk::Gated(crate::entities::tree::ChildCall::Torque),
    );
    let def = {
        let typed = host.typed();
        Def::load(
            &typed.defs.blocks,
            typed.car.body_def(this).unwrap_or_else(|| super::solid_word(host, mem, this + 0x34)),
        )
    };
    let mut body = with_solids(host, mem, |s| s.body(this));
    let transforms =
        if body.body_flags & layout::CONTACT_LIST_FLAG != 0 { Transforms::List } else { Transforms::Force(0) };
    let mut calls = Calls::new(host, mem, this, esp, frame, transforms);
    force_pass(&mut body, &def, &mut calls).expect("the host answers every call");
    with_solids(host, mem, |s| s.store_body(this, &body));
}

/// A hook virtual call on `this` entered at `sp`.
pub(super) fn vcall_at(mem: &Mem, host: &dyn Host, sp: u32, this: u32, slot: u32, args: &[u32]) -> crate::step::Called {
    let target = crate::exe_view::slot(mem.u32(this), slot);
    crate::step::wheel::call_wheel(host, this, sp, target, this, args)
}

/// Which transform the body's `transform` call is. `BigB`'s go through the walker with the body as the matrix, into a
/// temporary. The force pass's own (after `BigB`) go through the body with the walker as the matrix, straight into the
/// linear (`+0x380`, the first) and the angular acceleration (`+0x320`, the second).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Transforms {
    List,
    Force(u32),
}

/// The original callees of `BigB` and the force pass, run through the host. `frame` is the pass's aligned locals after its
/// callee-saves (the vote's two vectors at +0x10 and +0x20, the transforms' sources at +0x30 and +0x40); `voted` is set
/// from a vote hit to the read after its applies. The pass's own transforms' outputs and the reread are the body's
/// words, on the solids' store.
struct Calls<'a> {
    mem: Mem,
    host: &'a dyn Host,
    body: u32,
    temp: u32,
    scratch: u32,
    transforms: Transforms,
    voted: bool,
}

impl<'a> Calls<'a> {
    fn new(host: &'a dyn Host, mem: &mut Mem, body: u32, esp: u32, scratch: u32, transforms: Transforms) -> Self {
        Calls { mem: mem.clone(), host, body, temp: (esp - TEMPS) & !0xf, scratch, transforms, voted: false }
    }

    fn put(&mut self, at: u32, v: Vec4) -> u32 {
        v.store(&mut self.mem, self.temp + at);
        self.temp + at
    }
}

impl BodyCalls for Calls<'_> {
    /// Slot 80 `(point*, out*)`: the response, three floats into `out` (its fourth lane is the temporary's).
    /// Slot 0x140 goes to the kind dispatch.
    fn response(&mut self, point: Vec4) -> Vec4 {
        // The fourth lane is `RESIDUE`: nothing reads it (NaN-fill verdict, notes/physics.md).
        let (velocity, w) = crate::step::entities::dispatch::response(self.host, &mut self.mem, self.body, 0, point);
        velocity.extend(w.unwrap_or(f32::from_bits(crate::step::RESIDUE)))
    }

    /// Slot 12 (`S30`) on the body, then `MB560 (src*, matrix, out*)`; the pass's own at its frame.
    fn transform(&mut self, v: Vec4) -> Vec4 {
        let walker = rbr_formats::exe_data::u32(0x007C_BB00).expect("the identity-node pointer is exe data");
        let out = match self.transforms {
            Transforms::List => {
                self.put(SRC, v);
                let out = self.temp + DST;
                let body = crate::step::entities::dispatch::frame_of(self.host, &self.mem, self.body);
                let done = crate::step::entities::mb560(self.host, &mut self.mem, walker, v, body, out);
                crate::step::entities::store_row(self.host, &mut self.mem, out, done);
                out
            }
            Transforms::Force(k) => {
                let out = self.body + if k == 0 { 0x380 } else { 0x320 };
                self.transforms = Transforms::Force(k + 1);
                let src = self.scratch + 0x30 + 0x10 * k;
                v.store(&mut self.mem, src);
                let body = crate::step::entities::dispatch::frame_of(self.host, &self.mem, self.body);
                let done = crate::step::entities::mb560(self.host, &mut self.mem, body, v, walker, out);
                crate::step::entities::store_row(self.host, &mut self.mem, out, done);
                return done;
            }
        };
        Vec4::load(&self.mem, out)
    }
}

impl ListHost for Calls<'_> {
    /// `E36Collect (body, list**, count*)` on the collision world; the list's 0x40-byte records.
    fn collect(&mut self) -> Result<Option<Vec<Record>>, HostUnavailable> {
        let (list_cell, count_cell) = (self.temp + LIST_CELL, self.temp + COUNT_CELL);
        self.mem.set_u32(list_cell, 0);
        self.mem.set_u32(count_cell, 0);
        let world = crate::exe_view::data(crate::exe_view::COLLECT_OBJECT);
        // `E36Collect`'s port, counted as its run.
        self.host.ran_direct();
        let esp = self.host.call_esp(0);
        let found =
            crate::step::collision::collect_at(self.host, &mut self.mem, esp, world, self.body, list_cell, count_cell);
        if found == 0 {
            return Ok(None);
        }
        let list = self.mem.u32(list_cell);
        Ok(Some(layout::contact_records(&self.mem, list, self.mem.u32(count_cell))))
    }

    fn retire(&mut self) -> Result<(), HostUnavailable> {
        crate::step::car_body::retire_a_at(self.host, &mut self.mem, self.body);
        Ok(())
    }

    fn apply_force(&mut self, force: Vec4) -> Result<(), HostUnavailable> {
        dispatch::apply_force(self.host, &mut self.mem, self.body, force);
        Ok(())
    }

    fn apply_torque(&mut self, torque: Vec4) -> Result<(), HostUnavailable> {
        dispatch::apply_torque(self.host, &mut self.mem, self.body, torque);
        Ok(())
    }

    /// The damping event as a typed event: the 0x40 payload bytes the particles take. An empty emit leaves
    /// nothing a later read sees (the guard goes 1 then 0): counted only.
    fn emit(&mut self, event: &Event) -> Result<(), HostUnavailable> {
        // The record the frame held: the weight and kind, the three vectors at +0x10, +0x20 and +0x30; the rest is
        // `RESIDUE` (zero).
        let mut words = [0u32; 16];
        words[0] = event.weight.to_bits();
        words[1] = event.kind;
        for (at, v) in [(4, event.aux), (8, event.contact), (12, event.point)] {
            words[at..at + 4].copy_from_slice(&[v.x, v.y, v.z, v.w].map(f32::to_bits));
        }
        let mut bytes = [0u8; 0x40];
        for (k, w) in words.iter().enumerate() {
            bytes[4 * k..4 * k + 4].copy_from_slice(&w.to_le_bytes());
        }
        self.host.ran_direct();
        self.host.event(StepEvent::Damping(bytes));
        Ok(())
    }
}

impl ForceHost for Calls<'_> {
    /// Made by the binding before the body is read.
    fn entity_walk(&mut self) {}

    /// `Vf81x (frame+0x10, frame+0x20, 1.0)`.
    fn vote(&mut self) -> Result<Option<(Vec4, Vec4)>, HostUnavailable> {
        let (a, b) = (self.scratch + 0x10, self.scratch + 0x20);
        let (args, sp) = ([a, b, 1.0f32.to_bits()], self.scratch - 0x10);
        self.voted = contact_vote_at(self.host, &mut self.mem, self.body, sp, args) != 0;
        Ok(self.voted.then(|| (Vec4::load(&self.mem, a), Vec4::load(&self.mem, b))))
    }

    /// The body after the vote's applies (`BigB`, when the body has flag 8, comes next), or after `BigB`'s (the transforms
    /// after it are the pass's own).
    fn reread(&mut self) -> Body {
        if self.voted {
            self.voted = false;
        } else {
            self.transforms = Transforms::Force(0);
        }
        let body = self.body;
        with_solids(self.host, &mut self.mem, |s| s.body(body))
    }
}
