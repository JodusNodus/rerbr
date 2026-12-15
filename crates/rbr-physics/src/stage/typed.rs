//! The stage's typed state (`notes/physics.md` "Store seam"): what of the stage a step reads, the tables the load
//! builds and the step never writes, held once per loaded stage and never lowered. The drive line and the material
//! table with its sheets, each with its address (the handle its readers pass). Their image side (lift, the owned
//! bytes, the store over them) is `layout::typed`.

use super::material::SIDE;
use crate::engine_driveline::drive_line::DriveLinePoint;
use crate::engine_driveline::line_search::{project, Line, V3};
use crate::entities::material_table::MaterialSlot;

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
