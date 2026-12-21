//! The map: square tiles of [`TILE`] x [`TILE`] cells of [`CELL`] metres over the physics frame's ground plane
//! (x, y; z up), only where a road lies, each cell a [`Cell`].

use std::collections::HashMap;

use rbr_formats::{col::ColFile, mat::MatFile};

/// A cell's side, metres.
pub const CELL: f32 = 0.25;
/// A tile's side, cells.
pub const TILE: usize = 64;

/// How wet the stage is (the weather's `.mat` wetness): dry builds no map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// After rain: the road drying in patches, water left in the deepest hollows.
    Damp,
    /// Raining: the road soaked, a film over it by how the water drains, the hollows full.
    Wet,
}

/// The road's wear (the weather's `.mat` wear): how rutted and potholed it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wear {
    New,
    Normal,
    Worn,
}

/// What a map is built for. The same setting on the same stage files gives the same map, bit for bit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    /// The stage's number: seeds the map's noise, so a stage keeps its puddles from run to run.
    pub map: u32,
    pub level: Level,
    pub wear: Wear,
    /// The rain's intensity, mm/h (0 under [`Level::Damp`]).
    pub rain_mm_h: f32,
}

/// The rain under [`Level::Wet`], mm/h: moderate to heavy rain (heavy from 7.6, AMS glossary). One value for every wet
/// stage, so the physics and the viewer agree without the sky's preset (the viewer may draw more or less rain).
pub const WET_RAIN_MM_H: f32 = 6.0;

impl Setting {
    /// The setting of stage `map` under the weather's `.mat` words (`rbr_gameplay::weather::Weather::mat_words`, the
    /// `.mat` entry's): `wear` `new`, `normal` or `worn`, `wetness` `dry`, `damp` or `wet`. `None` when dry (no map) or
    /// for a word it does not know.
    pub fn of_mat_words(map: u32, wear: &str, wetness: &str) -> Option<Setting> {
        let level = match wetness {
            "damp" => Level::Damp,
            "wet" => Level::Wet,
            _ => return None,
        };
        let wear = match wear {
            "new" => Wear::New,
            "normal" => Wear::Normal,
            "worn" => Wear::Worn,
            _ => return None,
        };
        let rain_mm_h = if level == Level::Wet { WET_RAIN_MM_H } else { 0.0 };
        Some(Setting { map, level, wear, rain_mm_h })
    }
}

/// The water at a spot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Water {
    /// How wet the surface is, 0 dry to 1 soaked (the material table's `WaterFactor` scale: [`crate::Family::at`]).
    pub wetness: f32,
    /// The water standing above the road texture's tops, metres: the film and the puddles.
    pub depth: f32,
}

/// One cell, as the renderer uploads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct Cell {
    /// [`Water::depth`], micrometres.
    pub depth_um: u16,
    /// [`Water::wetness`] times 65535.
    pub wetness: u16,
    /// The road's own hollows below the collision surface (ruts, potholes, wear), micrometres: the renderer may shape
    /// the water's edge and the wet road by it.
    pub relief_um: u16,
    /// [`Cell::ROAD`], [`Cell::LOOSE`].
    pub flags: u16,
}

impl Cell {
    /// The cell lies on a road and takes the map; off the road the surface keeps its own record.
    pub const ROAD: u16 = 1;
    /// The road is loose ([`crate::Kind::Loose`]).
    pub const LOOSE: u16 = 2;

    pub fn water(self) -> Water {
        Water { wetness: f32::from(self.wetness) / 65535.0, depth: f32::from(self.depth_um) * 1e-6 }
    }
}

/// One tile: its cells row by row (x fastest), and the road's height at each, metres (the physics frame's z).
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// The tile's index on the ground plane: it covers x from `origin[0] * TILE * CELL`, y likewise.
    pub origin: [i32; 2],
    pub cells: Vec<Cell>,
    pub heights: Vec<f32>,
}

/// A stage's water map for one [`Setting`].
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub setting: Setting,
    tiles: Vec<Tile>,
    index: HashMap<[i32; 2], u32>,
    /// A map with the same water everywhere (the placeholder until the build lands).
    uniform: Option<Water>,
}

/// How far a cell's road may lie from the asked point's height and still be its ground, metres (a bridge over the
/// road is another road).
const REACH: f32 = 1.0;

impl Field {
    /// A map of `tiles`.
    pub fn new(setting: Setting, tiles: Vec<Tile>) -> Field {
        let index = tiles.iter().enumerate().map(|(i, t)| (t.origin, i as u32)).collect();
        Field { setting, tiles, index, uniform: None }
    }

    /// The tiles, for the renderer's upload.
    pub fn tiles(&self) -> &[Tile] {
        &self.tiles
    }

    /// The water at `(x, y)` on the road at height about `z` (physics frame): the cells' bilinear blend about the
    /// point, of the road cells within [`REACH`] of `z` (their weights renormalised); `None` off every road (the
    /// surface keeps its record).
    pub fn sample(&self, x: f32, y: f32, z: f32) -> Option<Water> {
        if let Some(water) = self.uniform {
            return Some(water);
        }
        let (gx, gy) = (x / CELL - 0.5, y / CELL - 0.5);
        let (x0, y0) = (gx.floor(), gy.floor());
        let (fx, fy) = (gx - x0, gy - y0);
        let (mut sum, mut wetness, mut depth) = (0.0, 0.0, 0.0);
        for (dx, dy, w) in
            [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)]
        {
            let Some((cell, height)) = self.cell(x0 as i64 + dx, y0 as i64 + dy) else { continue };
            if cell.flags & Cell::ROAD == 0 || (height - z).abs() > REACH || w <= 0.0 {
                continue;
            }
            let water = cell.water();
            sum += w;
            wetness += w * water.wetness;
            depth += w * water.depth;
        }
        (sum > 0.0).then(|| Water { wetness: wetness / sum, depth: depth / sum })
    }

    /// The cell at the global cell index `(cx, cy)` and its height.
    fn cell(&self, cx: i64, cy: i64) -> Option<(Cell, f32)> {
        let t = TILE as i64;
        let origin = [cx.div_euclid(t) as i32, cy.div_euclid(t) as i32];
        let tile = &self.tiles[*self.index.get(&origin)? as usize];
        let i = (cy.rem_euclid(t) * t + cx.rem_euclid(t)) as usize;
        Some((tile.cells[i], tile.heights[i]))
    }
}

/// The map of the stage with collision mesh `col` and surfaces `mat` (the weather's entry: `mat::select`'s) under
/// `setting`.
///
/// Placeholder: the same water on every point (wet 1 and 0.7 mm, damp 0.25 and none), the stage's old uniform
/// wetness, until the build from the collision mesh lands (`notes/water.md`).
pub fn build(col: &ColFile, mat: &MatFile, setting: Setting) -> Field {
    let _ = (col, mat);
    let water = match setting.level {
        Level::Wet => Water { wetness: 1.0, depth: 0.7e-3 },
        Level::Damp => Water { wetness: 0.25, depth: 0.0 },
    };
    Field { uniform: Some(water), ..Field::new(setting, Vec::new()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting() -> Setting {
        Setting { map: 1, level: Level::Wet, wear: Wear::Normal, rain_mm_h: 8.0 }
    }

    #[test]
    fn a_sample_blends_the_road_cells_about_it_and_none_off_the_road() {
        let mut cells = vec![Cell::default(); TILE * TILE];
        let mut heights = vec![0.0; TILE * TILE];
        // Cells (0, 0) and (1, 0) road, 1 mm and 3 mm deep; (0, 1) and (1, 1) off the road.
        cells[0] = Cell { depth_um: 1000, wetness: 65535, relief_um: 0, flags: Cell::ROAD };
        cells[1] = Cell { depth_um: 3000, wetness: 65535, relief_um: 0, flags: Cell::ROAD };
        heights[1] = 0.1;
        let field = Field::new(setting(), vec![Tile { origin: [0, 0], cells, heights }]);
        // Halfway between the two road cells' centres, a quarter cell into the row above: the road cells alone.
        let w = field.sample(0.25, 0.1875, 0.0).unwrap();
        assert!((w.depth - 2e-3).abs() < 1e-6 && (w.wetness - 1.0).abs() < 1e-6);
        assert_eq!(field.sample(0.125, 3.0, 0.0), None);
        assert_eq!(field.sample(-20.0, -20.0, 0.0), None);
        // A road far below the point (a bridge's) is not its ground.
        assert_eq!(field.sample(0.125, 0.125, 5.0), None);
    }
}
