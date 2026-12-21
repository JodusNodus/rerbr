//! A section-by-section hash of the held [`Typed`] state after its boot (`Typed::finish_boot`), for
//! `rbr-standalone --boot-digest` and `scripts/same-boot.sh`: whether two builds' boots produce the same
//! typed state, named by the field that differs. One section per field or subfield below, FNV-1a 64 over a
//! stable byte encoding (the typed hash's in `step::read::world`): words little-endian, byte blocks raw,
//! other values their `Debug` text, and every collection whose iteration order is not its meaning sorted by
//! its key first. Derived caches are left out where a section's own hash already excludes them (the entity
//! table's word hash, the cell table's and links'), so a rebuild that only changes lookup history still
//! hashes equal. The per-step hash (`step::read::typed_state_hash`) is the digest of a step's state; this
//! is the boot's, before any step.

use std::fmt::{Debug, Write};
use std::ops::Range;

use super::defs::Blocks;
use super::typed::Typed;

/// The boot digest's steps: how many `StepForward(1)`s `--boot-digest` hashes after the sections.
pub const STEPS: u32 = 120;

struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn word(&mut self, word: u32) {
        self.bytes(&word.to_le_bytes());
    }

    fn count(&mut self, n: usize) {
        self.bytes(&(n as u64).to_le_bytes());
    }

    /// Folds another section's hash in (its two words, so the fold is its own step's).
    fn mix(&mut self, hash: u64) {
        self.word((hash >> 32) as u32);
        self.word(hash as u32);
    }

    fn debug(&mut self, value: &impl Debug) {
        struct Sink<'a>(&'a mut Fnv);
        impl Write for Sink<'_> {
            fn write_str(&mut self, s: &str) -> std::fmt::Result {
                self.0.bytes(s.as_bytes());
                Ok(())
            }
        }
        let _ = write!(Sink(self), "{value:?}");
    }

    fn done(self) -> u64 {
        self.0
    }
}

fn hash_debug(value: &impl Debug) -> u64 {
    let mut h = Fnv::new();
    h.debug(value);
    h.done()
}

/// A held block set (`Defs`' blocks, the setup options, the stage's blocks): each block's address, name and
/// bytes, in the address order the blocks are kept in.
fn hash_blocks(blocks: &Blocks) -> u64 {
    let mut h = Fnv::new();
    for (at, name, bytes) in blocks.chunks() {
        h.word(at);
        h.bytes(name.as_bytes());
        h.count(bytes.len());
        h.bytes(bytes);
    }
    h.done()
}

/// The decoded setup and setup options, by their fields in declaration order (words little-endian, floats by
/// bits). This section held the options' raw block before slice C3 decoded them; its hash therefore differs
/// from a base build's (the encoding changed on purpose), while every other section's is unchanged. The setup is
/// folded in here: its block was never captured, so it had no section of its own.
fn hash_setup(typed: &Typed) -> u64 {
    let mut h = Fnv::new();
    fn range<T: Copy + Into<u32>>(h: &mut Fnv, r: &crate::load::Range<T>) {
        h.word(r.min.into());
        h.word(r.max.into());
    }
    fn frange(h: &mut Fnv, r: &crate::load::Range<f32>) {
        h.word(r.min.to_bits());
        h.word(r.max.to_bits());
    }
    fn hash_row(h: &mut Fnv, row: &crate::load::GearRow) {
        h.word(row.ratio.to_bits());
        h.word(row.pinion as u32);
        h.word(row.gear as u32);
        h.word(row.torque_min.to_bits());
        h.word(row.torque_max.to_bits());
    }
    let s = &typed.setup;
    for gear_row in &s.drive.gear_rows {
        hash_row(&mut h, gear_row);
    }
    for id in s.drive.gear_ids.iter().copied().chain([s.drive.final_drive_id, s.drive.drop_gear_id]) {
        h.word(id);
    }
    for axle in &s.drive.axles {
        for v in [axle.bump, axle.rebound, axle.stop, axle.stop_bump, axle.stop_rebound] {
            h.word(v.to_bits());
        }
    }
    h.word(s.drive.front_brake_pressure.to_bits());
    h.word(s.drive.rear_brake_pressure.to_bits());
    h.word(s.drive.handbrake.to_bits());
    for aid in s.vcu.aids {
        h.word(aid);
    }
    h.word(s.vcu.center_diff_handbrake_release.to_bits());
    h.word(s.vcu.left_foot_brake_threshold.to_bits());
    for wheel in &s.wheels {
        h.word(wheel.top_mount_slot.to_bits());
        for v in wheel.top_mount_position {
            h.word(v.to_bits());
        }
        h.word(wheel.tyre_type);
    }
    let o = &typed.setup_options;
    frange(&mut h, &o.car.steering_lock);
    frange(&mut h, &o.car.front_roll_bar);
    frange(&mut h, &o.car.rear_roll_bar);
    for gear_row in &o.drive.gears {
        hash_row(&mut h, gear_row);
    }
    h.word(o.drive.gear_count);
    h.word(o.drive.features);
    h.word(o.drive.torque_split_pct);
    h.word(o.drive.front_tyre_cooling);
    h.word(o.drive.rear_tyre_cooling);
    h.word(o.drive.tyre_heat_flow);
    for r in &o.drive.diff_lock_pct {
        range(&mut h, r);
    }
    frange(&mut h, &o.drive.bump_stop_stiffness);
    h.word(o.drive.bump_stop_stiffness_step.to_bits());
    frange(&mut h, &o.drive.bump_stop_damping);
    h.word(o.drive.bump_stop_damping_step.to_bits());
    for r in &o.drive.diff_torque {
        frange(&mut h, r);
    }
    frange(&mut h, &o.drive.front_brake_pressure);
    frange(&mut h, &o.drive.rear_brake_pressure);
    frange(&mut h, &o.vcu.diff_map_lock);
    frange(&mut h, &o.vcu.center_diff_handbrake_release);
    frange(&mut h, &o.vcu.left_foot_brake_threshold);
    h.word(o.engine.idle_rpm);
    h.word(o.engine.max_torque);
    h.word(o.engine.brake_coefficient);
    for spring in &o.springs {
        for r in [
            &spring.spring_length,
            &spring.spring_stiffness,
            &spring.helper_spring_length,
            &spring.helper_spring_stiffness,
            &spring.damp_bump,
            &spring.damp_rebound,
            &spring.damp_bump_hi_speed,
            &spring.damp_speed_brake,
        ] {
            frange(&mut h, r);
        }
    }
    for tyre in &o.tyres {
        frange(&mut h, &tyre.pressure);
    }
    for wheel in &o.wheels {
        frange(&mut h, &wheel.steering_rod);
        frange(&mut h, &wheel.wheel_axis_inclination);
        frange(&mut h, &wheel.platform_height);
        for mount in &wheel.top_mounts {
            for v in mount {
                h.word(v.to_bits());
            }
        }
    }
    h.done()
}

/// Named byte ranges sorted by range and name: a range list's order carries no meaning (several of their
/// builders walk hash maps), its set does.
fn hash_ranges(ranges: &[(Range<u32>, String)]) -> u64 {
    let mut ranges: Vec<_> = ranges.iter().collect();
    ranges.sort_by(|a, b| (a.0.start, a.0.end, &a.1).cmp(&(b.0.start, b.0.end, &b.1)));
    let mut h = Fnv::new();
    h.count(ranges.len());
    for (range, name) in ranges {
        h.word(range.start);
        h.word(range.end);
        h.bytes(name.as_bytes());
    }
    h.done()
}

/// The collision section: the typed rows, events and grids hashed over their values with the bank grids'
/// hit bytes sorted by grid address, then the cell table's and the links' own sorted word hashes.
fn hash_collision(typed: &Typed) -> u64 {
    let collision = &typed.car.collision;
    let mut h = Fnv::new();
    h.debug(&collision.image);
    {
        let t = collision.typed.borrow();
        h.word(t.contact_count);
        h.word(t.offset_count);
        h.debug(&t.contact_rows);
        h.debug(&t.offset_rows);
        h.debug(&t.pool);
        h.debug(&t.events);
        h.debug(&t.lists);
        h.debug(&t.car_grids);
        let mut hits: Vec<_> = t.bank_hits.iter().collect();
        hits.sort_by_key(|(&at, _)| at);
        h.count(hits.len());
        for (at, bytes) in hits {
            h.word(*at);
            h.bytes(bytes);
        }
        h.debug(&t.leaves);
    }
    h.mix(collision.cells.words_hash());
    h.mix(collision.links.digest_hash());
    h.done()
}

/// Every section of `typed`, in a fixed order: the car's subfields, the decoded definitions apart from
/// their blocks, and the range lists the boot retired, owns and watches.
pub fn sections(typed: &Typed) -> Vec<(&'static str, u64)> {
    let car = &typed.car;
    let entities = {
        // The logical table only (words_hash), plus the identity node's address and words: its lookup
        // caches (starts, car table, last-found) are derived from the entries.
        let mut h = Fnv::new();
        h.mix(typed.entities.words_hash());
        h.word(typed.entities.identity_at());
        for word in typed.entities.identity_words() {
            h.word(word);
        }
        h.done()
    };
    let defs = {
        let d = &typed.defs;
        let mut h = Fnv::new();
        h.debug(&d.struts);
        h.debug(&d.solids);
        h.debug(&d.car);
        h.debug(&d.wheels);
        h.debug(&d.tyres);
        h.debug(&d.vcu);
        h.debug(&d.drive);
        h.debug(&d.engine);
        h.debug(&d.hinges);
        h.debug(&d.mounted);
        h.debug(&d.ngp);
        h.debug(&d.physics);
        h.done()
    };
    let fences = {
        let fences = typed.fences.borrow();
        let mut h = Fnv::new();
        let mut sorted = |map: &std::collections::HashMap<u32, u32>| {
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by_key(|(&at, _)| at);
            h.count(entries.len());
            for (at, word) in entries {
                h.word(*at);
                h.word(*word);
            }
        };
        sorted(&fences.groups);
        sorted(&fences.flags);
        h.done()
    };
    let link_targets = {
        let targets = typed.link_targets.borrow();
        let mut entries: Vec<_> = targets.iter().collect();
        entries.sort_by_key(|(&at, _)| at);
        let mut h = Fnv::new();
        h.count(entries.len());
        for (at, word) in entries {
            h.word(*at);
            h.word(*word);
        }
        h.done()
    };
    let frame_boot = {
        let mut h = Fnv::new();
        h.count(typed.frame_boot.len());
        h.bytes(&typed.frame_boot);
        h.done()
    };
    vec![
        ("car_struts", hash_debug(&*car.struts.borrow())),
        ("car_vcu", hash_debug(&car.vcu)),
        ("car_drive", hash_debug(&car.drive)),
        ("car_engine", hash_debug(&car.engine)),
        ("car_tyres", hash_debug(&*car.tyres.borrow())),
        ("car_wheels", hash_debug(&car.wheels)),
        ("car_own", hash_debug(&car.own)),
        ("collision", hash_collision(typed)),
        ("core", hash_debug(&typed.core)),
        ("stage", hash_debug(&*typed.stage)),
        ("defs", defs),
        ("defs_guarded", hash_ranges(&typed.defs.guarded)),
        ("setup_options", hash_setup(typed)),
        ("boot_store", hash_ranges(&typed.boot_store)),
        ("entities", entities),
        ("air", hash_debug(&typed.air)),
        ("ngp_engine", hash_debug(&*typed.ngp_engine.borrow())),
        ("drive_line", {
            let mut h = Fnv::new();
            h.word(typed.drive_line);
            h.done()
        }),
        ("sample_table", {
            let mut h = Fnv::new();
            h.word(typed.sample_table);
            h.done()
        }),
        ("stage_blocks", hash_blocks(&typed.stage_blocks)),
        ("fences", fences),
        ("damage_options", hash_debug(&*typed.damage_options.borrow())),
        ("time_keeper", hash_debug(&typed.time_keeper)),
        ("link_targets", link_targets),
        ("damage_handler", hash_debug(&typed.damage_handler)),
        ("frame_boot", frame_boot),
        ("retired", hash_ranges(&typed.retired())),
        ("owned", hash_ranges(&typed.owned())),
        ("watched", hash_ranges(&typed.watched())),
        ("replay", {
            let mut h = Fnv::new();
            h.word(typed.replay_at);
            h.word(typed.replay_state);
            h.done()
        }),
    ]
}

/// What the handover took besides the typed state: the pointer globals, the application state, and the constant
/// blocks' bytes by address (the car tree's, the entities', the flow words and the collect extents), so a rebuild
/// that moves where one comes from hashes equal while its values do.
pub fn handover(runner: &crate::step::runner::Runner) -> Vec<(&'static str, u64)> {
    let consts = runner.const_blocks().expect("the boot has handed over");
    let mut bytes: Vec<(u32, u8)> = consts
        .chunks()
        .flat_map(|(at, _, block)| block.iter().enumerate().map(move |(i, &b)| (at + i as u32, b)))
        .collect();
    bytes.sort_unstable();
    let mut h = Fnv::new();
    h.count(bytes.len());
    for (at, b) in bytes {
        h.word(at);
        h.bytes(&[b]);
    }
    vec![
        ("handover_singletons", {
            let g = runner.singletons.get().expect("the boot has handed over");
            let mut h = Fnv::new();
            for word in [
                g.signal_manager,
                g.telemetry,
                g.cell_grid,
                g.physics,
                g.physics_state,
                g.keeper,
                g.step_scratch,
                g.physics_def,
                g.car,
                g.flow,
                g.damage_select,
                g.manager_wall,
            ] {
                h.word(word);
            }
            h.done()
        }),
        ("handover_app_state", hash_debug(&runner.app_state())),
        ("handover_consts", h.done()),
    ]
}
