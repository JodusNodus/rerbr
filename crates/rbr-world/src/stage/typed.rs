//! The stage's typed state (`notes/physics.md` "Store seam"): what of the stage a step reads, the tables the load
//! builds and the step never writes, held once per loaded stage and never lowered. The drive line and the material
//! table with its sheets, each with its address (the handle its readers pass). Their image side (lift, the owned
//! bytes, the store over them) is `layout::typed`.

use std::ops::Range;

use super::material::{SIDE, SLOT_DATA};
use crate::drive_line::DriveLinePoint;
use crate::drive_line::{entries_held, entry_at, COUNT_AT, MAX_ENTRIES};
use crate::entities::material_table::MaterialSlot;
use crate::line_search::{project, Line, V3};
use crate::math::vec::Vec4;
use crate::mem::Mem;
use crate::stage::store::{SlotLookup, StageStore, SLOT_SIZE, TABLE_COUNT, TABLE_SELF};

/// A drive line entry as the table holds it: the point, then two words no reader names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineEntry {
    pub point: DriveLinePoint,
    pub spare: [u32; 2],
}

/// The drive line table: all its entries (past the count, as `SetDriveLine` leaves them) and the count.
#[derive(Clone, Debug, PartialEq)]
pub struct DriveLine {
    pub entries: Box<[LineEntry]>,
    pub count: u32,
}

impl DriveLine {
    /// Entry `k`'s point, `None` past the table.
    pub fn point(&self, k: u32) -> Option<&DriveLinePoint> {
        self.entries.get(k as usize).map(|e| &e.point)
    }

    /// The car's progress along this line: NGP's drive-line search (`engine_driveline::line_search::project`) at
    /// `position` from the hint `hint` (the car's previous progress, `CCar` +0x17c as the pose step carries it):
    /// the same f64 search the car's own sample runs on the image's table, so on an NGP run it equals +0x17c bit
    /// for bit. The world's progress (contract item 3); there is no `World` type yet, so it lives here.
    pub fn progress(&self, position: [f32; 3], hint: f32) -> f32 {
        project(self, position, hint)
    }
}

impl Line for DriveLine {
    fn count(&self) -> u32 {
        self.count
    }

    fn closed(&self) -> bool {
        // Ours, as the stage store derives it (`stage::store::StageStore::line_closed`): the first entry's tag
        // words mark a closed line.
        let [high, low] = rbr_formats::trk::CLOSED_LINE_WORDS;
        self.count >= 3 && self.point(0).is_some_and(|p| p.tag == u32::from(high) << 16 | u32::from(low))
    }

    fn position(&self, k: u32) -> V3 {
        self.point(k).map_or([0.0; 3], |p| [p.position.x, p.position.y, p.position.z].map(f64::from))
    }

    fn tangent(&self, k: u32) -> V3 {
        self.point(k).map_or([0.0; 3], |p| [p.tangent.x, p.tangent.y, p.tangent.z].map(f64::from))
    }
}

/// The material table: its slots (the width byte, the sheet's address), the slots' address and count words, and each
/// slot's sheet (16 by 16 bytes), held where the slot names one.
#[derive(Clone, Debug, PartialEq)]
pub struct Materials {
    pub slots: Box<[MaterialSlot]>,
    pub slots_at: u32,
    pub count: u32,
    pub sheets: Box<[Option<Box<[u8]>>]>,
}

impl Materials {
    /// Slot `k`'s byte at `column`, `row`: 0 without a sheet address, `None` when its sheet is not held.
    pub fn texel(&self, k: usize, column: u32, row: u32) -> Option<u32> {
        if self.slots[k].high == 0 {
            return Some(0);
        }
        let sheet = self.sheets[k].as_ref()?;
        Some(u32::from(sheet[(row * SIDE + column) as usize]))
    }
}

/// The stage a step reads: the drive line and the material table, each with its address, where the image has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stage {
    pub line: Option<(u32, DriveLine)>,
    pub materials: Option<(u32, Materials)>,
    /// The `.col` image's address and file size, recorded once at the load (the image keeps the
    /// base at the collision system's `IMAGE` word but no length, so only the load can name it).
    pub col: Option<(u32, u32)>,
}

impl Stage {
    /// The drive line at `line`, if it is the one held.
    pub fn line_at(&self, line: u32) -> Option<&DriveLine> {
        self.line.as_ref().filter(|(at, _)| *at == line).map(|(_, l)| l)
    }

    /// The material table at `table`, if it is the one held.
    pub fn materials_at(&self, table: u32) -> Option<&Materials> {
        self.materials.as_ref().filter(|(at, _)| *at == table).map(|(_, m)| m)
    }
}

/// The drive line global (`DRIVE_LINE`): the word naming the stage's drive line table.
pub const DRIVE_LINE: u32 = 0x0165_9184;
/// The material table global (`MATERIAL_TABLE`): the address of the stage's material table.
pub const MATERIAL_TABLE: u32 = 0x0165_92b8;

pub const ENTRY_BYTES: usize = 0x30;
/// The drive line's typed bytes from its address: the entries from `+0x10`, the count up to `COUNT_AT + 4`.
pub const LINE_START: u32 = 0x10;
pub const LINE_END: u32 = COUNT_AT + 4;
/// The material table's slots, and its bytes (the slots, their address and count).
pub const SLOTS: u32 = 0x100;
pub const TABLE_BYTES: u32 = TABLE_COUNT + 4;
/// A sheet's bytes.
pub const SHEET_BYTES: u32 = 0x100;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn vec4(bytes: &[u8], at: usize) -> Vec4 {
    let f = |k: usize| f32::from_bits(word(bytes, at + 4 * k));
    Vec4 { x: f(0), y: f(1), z: f(2), w: f(3) }
}

fn vec4_bytes(v: Vec4) -> impl Iterator<Item = u8> {
    [v.x, v.y, v.z, v.w].into_iter().flat_map(|f| f.to_le_bytes())
}

/// A longer line's entries past the count (ours), for a table of `count` entries at `line`.
fn overflow(line: u32, count: u32) -> Option<Range<u32>> {
    let held = entries_held(count);
    (held > MAX_ENTRIES).then(|| entry_at(line, MAX_ENTRIES)..entry_at(line, held))
}

/// The drive line at `line`, from the image, if the image holds its table.
fn lift_line(mem: &Mem, line: u32) -> Option<DriveLine> {
    let bytes = mem.try_read(line.checked_add(LINE_START)?, (LINE_END - LINE_START) as usize)?;
    let count = word(&bytes, (COUNT_AT - LINE_START) as usize);
    let mut table = bytes[..MAX_ENTRIES as usize * ENTRY_BYTES].to_vec();
    if let Some(range) = overflow(line, count) {
        table.extend(mem.try_read(range.start, (range.end - range.start) as usize)?);
    }
    let entries = table
        .chunks_exact(ENTRY_BYTES)
        .map(|e| LineEntry {
            point: DriveLinePoint {
                position: vec4(e, 0),
                tangent: vec4(e, 0x10),
                distance: f32::from_bits(word(e, 0x20)),
                tag: word(e, 0x24),
            },
            spare: [word(e, 0x28), word(e, 0x2c)],
        })
        .collect();
    Some(DriveLine { entries, count })
}

/// The entries' typed bytes, in the image's order.
fn entry_bytes(entries: &[LineEntry]) -> Vec<u8> {
    let mut out = Vec::with_capacity(entries.len() * ENTRY_BYTES);
    for e in entries {
        let p = &e.point;
        out.extend(vec4_bytes(p.position).chain(vec4_bytes(p.tangent)));
        for w in [p.distance.to_bits(), p.tag, e.spare[0], e.spare[1]] {
            out.extend(w.to_le_bytes());
        }
    }
    out
}

/// The material table at `table`, from the image, if the image holds it; each sheet a slot names, where it holds that.
fn lift_materials(mem: &Mem, table: u32) -> Option<Materials> {
    let bytes = mem.try_read(table, TABLE_BYTES as usize)?;
    let slots: Box<[MaterialSlot]> = (0..SLOTS as usize)
        .map(|k| MaterialSlot { low: word(&bytes, 8 * k), high: word(&bytes, 8 * k + SLOT_DATA as usize) })
        .collect();
    let sheets = slots
        .iter()
        .map(|s| (s.high != 0).then(|| mem.try_read(s.high, SHEET_BYTES as usize)).flatten().map(Vec::into_boxed_slice))
        .collect();
    Some(Materials {
        slots,
        slots_at: word(&bytes, TABLE_SELF as usize),
        count: word(&bytes, TABLE_COUNT as usize),
        sheets,
    })
}

fn materials_bytes(m: &Materials) -> Vec<u8> {
    let slots = m.slots.iter().flat_map(|s| s.low.to_le_bytes().into_iter().chain(s.high.to_le_bytes()));
    slots.chain(m.slots_at.to_le_bytes()).chain(m.count.to_le_bytes()).collect()
}

impl Stage {
    /// The stage the image holds after the load: the drive line `DRIVE_LINE` names and the material table, each
    /// where the image has it.
    pub fn lift(mem: &Mem) -> Self {
        let line = mem.try_read(DRIVE_LINE, 4).map(|w| word(&w, 0)).filter(|&at| at != 0);
        Stage {
            line: line.and_then(|at| Some((at, lift_line(mem, at)?))),
            materials: lift_materials(mem, MATERIAL_TABLE).map(|m| (MATERIAL_TABLE, m)),
            // The image keeps the .col base (the collision system's IMAGE word) but no length, so
            // a lift from the image alone cannot name the extent; the load records it (see `Stage::col`).
            col: None,
        }
    }

    /// Builds a typed [`DriveLine`] directly from parsed `.trk` drive-line points, padded to at least `MAX_ENTRIES`
    /// (zeroed tail matching the image table).
    pub fn build_drive_line(points: &[DriveLinePoint]) -> DriveLine {
        let count = points.len() as u32;
        let held = entries_held(count) as usize;
        let mut entries = Vec::with_capacity(held);
        for p in points {
            entries.push(LineEntry { point: *p, spare: [0, 0] });
        }
        let zero_vec = Vec4 { x: 0.0, y: 0.0, z: 0.0, w: 0.0 };
        let zero = LineEntry {
            point: DriveLinePoint { position: zero_vec, tangent: zero_vec, distance: 0.0, tag: 0 },
            spare: [0, 0],
        };
        entries.resize(held, zero);
        DriveLine { entries: entries.into_boxed_slice(), count }
    }

    /// Builds typed [`Materials`] directly from a `.mat` file's selected maps and raw bytes, matching the table laid
    /// out at `table` with sheets mapped at `image`.
    pub fn build_materials(table: u32, image: u32, file: &[u8], maps: &[super::MaterialMap]) -> Materials {
        let entries: Vec<_> = maps
            .iter()
            .enumerate()
            .map(|(i, map)| crate::entities::material_table::MaterialEntry {
                tag: i as u8,
                low: map.width,
                high: image + map.cells,
            })
            .collect();
        let built = crate::entities::material_table::MaterialTable::build(table, &entries);
        let mut slots = vec![MaterialSlot { low: 0, high: 0 }; SLOTS as usize];
        for (tag, slot) in built.slots {
            slots[tag as usize] = slot;
        }
        let slots = slots.into_boxed_slice();
        let sheets: Box<[Option<Box<[u8]>>]> = slots
            .iter()
            .map(|s| {
                if s.high == 0 {
                    return None;
                }
                let off = s.high.checked_sub(image)? as usize;
                let end = off.checked_add(SHEET_BYTES as usize)?;
                file.get(off..end).map(|slice| slice.to_vec().into_boxed_slice())
            })
            .collect();
        Materials { slots, slots_at: built.self_ref, count: built.count, sheets }
    }

    /// The byte ranges the typed stage holds, named, with its bytes for them when `bytes` (what it stands for in the
    /// image).
    pub fn parts(&self, bytes: bool) -> Vec<(Range<u32>, String, Vec<u8>)> {
        let mut out = Vec::new();
        if let Some((at, line)) = &self.line {
            let (table, past) = line.entries.split_at(MAX_ENTRIES as usize);
            let typed = if bytes {
                let mut typed = entry_bytes(table);
                typed.extend(line.count.to_le_bytes());
                typed
            } else {
                Vec::new()
            };
            out.push((at + LINE_START..at + LINE_END, "drive line".to_string(), typed));
            if let Some(range) = overflow(*at, line.count) {
                let typed = if bytes { entry_bytes(past) } else { Vec::new() };
                out.push((range, "drive line past entry 10000".to_string(), typed));
            }
        }
        if let Some((at, m)) = &self.materials {
            let typed = if bytes { materials_bytes(m) } else { Vec::new() };
            out.push((*at..at + TABLE_BYTES, "material table".to_string(), typed));
            for (k, (slot, sheet)) in m.slots.iter().zip(m.sheets.iter()).enumerate() {
                if let Some(sheet) = sheet {
                    let typed = if bytes { sheet.to_vec() } else { Vec::new() };
                    out.push((slot.high..slot.high + SHEET_BYTES, format!("material sheet {k}"), typed));
                }
            }
        }
        out
    }

    /// Every byte range the typed stage holds, named; overlapping sheets (two slots naming one) once.
    pub fn owned(&self) -> Vec<(Range<u32>, String)> {
        let mut owned: Vec<_> = self.parts(false).into_iter().map(|(r, name, _)| (r, name)).collect();
        owned.sort_by_key(|(r, _)| r.start);
        owned.dedup_by(|b, a| {
            let overlaps = b.0.start < a.0.end;
            if overlaps {
                a.0.end = a.0.end.max(b.0.end);
            }
            overlaps
        });
        owned
    }
}

/// The stage's store ([`StageStore`]) a binding runs on: the typed stage while a step holds it, the image for the
/// rest (and without one, the image alone, as `Mem`'s store).
pub struct StageView<'a> {
    stage: Option<&'a Stage>,
    mem: &'a Mem,
    /// The lifted `DRIVE_LINE` word, where the step holds it (the word is boot-written, constant after).
    lifted_line: Option<u32>,
}

impl<'a> StageView<'a> {
    pub fn new(stage: Option<&'a Stage>, mem: &'a Mem) -> Self {
        StageView { stage, mem, lifted_line: None }
    }

    /// The view that answers from the typed stage alone (a reader after the step): the same view.
    pub fn typed_only(self) -> Self {
        self
    }

    /// The view with the lifted drive line (none: [`StageStore::drive_line`] has no home).
    pub fn with_drive_line(self, drive_line: u32) -> Self {
        StageView { lifted_line: Some(drive_line), ..self }
    }

    fn point(&self, line: u32, k: u32) -> Option<&'a DriveLinePoint> {
        self.stage?.line_at(line)?.point(k)
    }

    fn materials(&self, table: u32) -> Option<&'a Materials> {
        self.stage?.materials_at(table)
    }

    /// The held slot at `slot`: its table and index.
    fn slot_of(&self, slot: u32) -> Option<(&'a Materials, usize)> {
        let (at, m) = self.stage?.materials.as_ref()?;
        let offset = slot.wrapping_sub(*at);
        (offset < SLOTS * SLOT_SIZE && offset % SLOT_SIZE == 0).then_some((m, (offset / SLOT_SIZE) as usize))
    }
}

impl StageStore for StageView<'_> {
    fn drive_line(&self) -> u32 {
        self.lifted_line.expect("the stage view holds the lifted drive line")
    }

    fn line_count(&self, line: u32) -> u32 {
        match self.stage.and_then(|s| s.line_at(line)) {
            Some(l) => l.count,
            None => self.mem.line_count(line),
        }
    }

    fn line_position(&self, line: u32, k: u32) -> Vec4 {
        match self.point(line, k) {
            Some(p) => p.position,
            None => self.mem.line_position(line, k),
        }
    }

    fn line_tangent(&self, line: u32, k: u32) -> Vec4 {
        match self.point(line, k) {
            Some(p) => p.tangent,
            None => self.mem.line_tangent(line, k),
        }
    }

    fn line_distance(&self, line: u32, k: u32) -> f32 {
        match self.point(line, k) {
            Some(p) => p.distance,
            None => self.mem.line_distance(line, k),
        }
    }

    fn line_tag(&self, line: u32, k: u32) -> u32 {
        match self.point(line, k) {
            Some(p) => p.tag,
            None => self.mem.line_tag(line, k),
        }
    }

    fn material_slot(&self, table: u32, index: u8) -> SlotLookup {
        let Some(m) = self.materials(table) else {
            return self.mem.material_slot(table, index);
        };
        if m.slots_at == 0 {
            SlotLookup::NoTable
        } else if index as u32 >= m.count {
            SlotLookup::OutOfRange
        } else {
            SlotLookup::At(m.slots_at + SLOT_SIZE * index as u32)
        }
    }

    fn material_texel(&self, slot: u32, column: u32, row: u32) -> u32 {
        match self.slot_of(slot).and_then(|(m, k)| m.texel(k, column, row)) {
            Some(texel) => texel,
            None => self.mem.material_texel(slot, column, row),
        }
    }
}
