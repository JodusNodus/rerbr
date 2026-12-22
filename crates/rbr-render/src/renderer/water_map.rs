//! The stage's water map on the GPU (ours, `notes/water.md`): the map the physics reads (`rerbr_water`, built from the
//! same `.col` and `.mat`, [`crate::stage::Stage::water`]) as one storage buffer the wet road reads (`map_water` in
//! `water.wgsl`): where water stands, how deep, and how wet the damp road is at each 0.25 m cell.
//!
//! The buffer's words: a header ([`HEADER`] words: the first tile's x and y, the page table's columns and rows, the
//! tiles' count), the page table (each tile square of the map's box, row by row: its tile's slot, or [`NONE`]), each
//! slot's base height (`f32` bits: the lowest road cell's, metres, the physics frame's z), then each slot's cells, row
//! by row ([`pack`]). Without a map (dry, snow, no road) the header holds an empty table.

use std::collections::HashMap;

use rerbr_water::{Cell, Field, Level, Tile, CELL, TILE};
use wgpu::util::DeviceExt;

/// The header's words.
pub(crate) const HEADER: usize = 8;
/// A page table entry without a tile.
const NONE: u32 = u32::MAX;
/// The height steps a cell's height is stored in above its tile's base, metres; [`OFF_ROAD`] marks no road.
const HEIGHT_STEP: f32 = 0.1;
const OFF_ROAD: u32 = 255;
/// The depth's step, µm (12 bits to 65 mm: the deepest a puddle stands is capped below), and the relief's, µm (4 bits
/// to 30 mm: a loose road's ruts at their deepest).
const DEPTH_STEP: u32 = 16;
const RELIEF_STEP: u32 = 2000;

/// Wet weather's halo about standing water (from [`HALO_FROM`] µm deep): 1 at its shore to 0 this far out, m.
const HALO: f32 = 1.2;
const HALO_FROM: u16 = 1000;

/// The most page table entries uploaded (64 MB): a map whose box is larger (a stage's roads spread over more than
/// 130 km a side) is not drawn.
const MOST_PAGES: usize = 1 << 24;

/// One cell's word: the water's depth (in [`DEPTH_STEP`]s, bits 0-11), the road's relief below the collision surface
/// (its ruts and potholes, in [`RELIEF_STEP`]s, bits 12-15), `byte` (bits 16-23: the damp road's wetness, or in wet
/// weather, where the wetness is 1 everywhere, the [`halo`]) and the height above the tile's `base` in
/// [`HEIGHT_STEP`]s (bits 24-31, [`OFF_ROAD`] off the road).
fn pack(cell: Cell, height: f32, base: f32, byte: u32) -> u32 {
    if cell.flags & Cell::ROAD == 0 {
        return OFF_ROAD << 24;
    }
    let step = ((height - base) / HEIGHT_STEP).round().clamp(0.0, (OFF_ROAD - 1) as f32) as u32;
    let depth = ((u32::from(cell.depth_um) + DEPTH_STEP / 2) / DEPTH_STEP).min(0xfff);
    let relief = ((u32::from(cell.relief_um) + RELIEF_STEP / 2) / RELIEF_STEP).min(0xf);
    depth | relief << 12 | byte.min(255) << 16 | step << 24
}

/// Each tile's cells' halo, 0-255: how near the cell lies to standing water (the soaked mud about a puddle), 255 at
/// and in it to 0 [`HALO`] metres out.
fn halo(tiles: &[Tile]) -> Vec<Vec<u8>> {
    let index: HashMap<[i32; 2], usize> = tiles.iter().enumerate().map(|(i, t)| (t.origin, i)).collect();
    let mut halo = vec![vec![0u8; TILE * TILE]; tiles.len()];
    let reach = (HALO / CELL).ceil() as i64;
    let t = TILE as i64;
    for tile in tiles {
        for (i, cell) in tile.cells.iter().enumerate() {
            if cell.flags & Cell::ROAD == 0 || cell.depth_um < HALO_FROM {
                continue;
            }
            let (cx, cy) =
                (i64::from(tile.origin[0]) * t + (i % TILE) as i64, i64::from(tile.origin[1]) * t + (i / TILE) as i64);
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let near = 1.0 - (dx as f32).hypot(dy as f32) * CELL / HALO;
                    let (x, y) = (cx + dx, cy + dy);
                    let Some(&slot) = index.get(&[x.div_euclid(t) as i32, y.div_euclid(t) as i32]) else { continue };
                    let at = (y.rem_euclid(t) * t + x.rem_euclid(t)) as usize;
                    let v = (near.max(0.0) * 255.0).round() as u8;
                    halo[slot][at] = halo[slot][at].max(v);
                }
            }
        }
    }
    halo
}

/// The buffer's words for `field` (none: an empty table).
pub(crate) fn words(field: Option<&Field>) -> Vec<u32> {
    let tiles = field.map_or(&[][..], Field::tiles);
    let (Some(low), Some(high)) = (
        tiles.iter().map(|t| t.origin).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1])]),
        tiles.iter().map(|t| t.origin).reduce(|a, b| [a[0].max(b[0]), a[1].max(b[1])]),
    ) else {
        return vec![0; HEADER];
    };
    let (cols, rows) = ((high[0] - low[0] + 1) as usize, (high[1] - low[1] + 1) as usize);
    if cols * rows > MOST_PAGES {
        return vec![0; HEADER];
    }
    let cells = TILE * TILE;
    let halo = field.filter(|f| f.setting.level == Level::Wet).map(|_| halo(tiles));
    let mut words = vec![0; HEADER + cols * rows + tiles.len() * (1 + cells)];
    words[..5].copy_from_slice(&[low[0] as u32, low[1] as u32, cols as u32, rows as u32, tiles.len() as u32]);
    let (pages, rest) = words[HEADER..].split_at_mut(cols * rows);
    let (bases, data) = rest.split_at_mut(tiles.len());
    pages.fill(NONE);
    for (slot, tile) in tiles.iter().enumerate() {
        let [x, y] = [tile.origin[0] - low[0], tile.origin[1] - low[1]].map(|c| c as usize);
        pages[y * cols + x] = slot as u32;
        let road = tile.cells.iter().zip(&tile.heights).filter(|(c, _)| c.flags & Cell::ROAD != 0);
        let base = road.map(|(_, &h)| h).reduce(f32::min).unwrap_or(0.0);
        bases[slot] = base.to_bits();
        for (i, (word, (&cell, &height))) in
            data[slot * cells..][..cells].iter_mut().zip(tile.cells.iter().zip(&tile.heights)).enumerate()
        {
            let byte = halo.as_ref().map_or((u32::from(cell.wetness) + 128) / 257, |h| u32::from(h[slot][i]));
            *word = pack(cell, height, base, byte);
        }
    }
    words
}

/// The map's buffer for the frame's bind group.
pub(crate) fn buffer(device: &wgpu::Device, field: Option<&Field>) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("water map"),
        contents: bytemuck::cast_slice(&words(field)),
        usage: wgpu::BufferUsages::STORAGE,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rerbr_water::{Level, Setting, Tile, Wear};

    #[test]
    fn the_words_hold_each_road_cell_by_its_tile_and_none_off_the_map() {
        let setting = Setting { level: Level::Wet, wear: Wear::Normal, rain_mm_h: 6.0 };
        let mut cells = vec![Cell::default(); TILE * TILE];
        let mut heights = vec![0.0; TILE * TILE];
        cells[TILE + 2] = Cell { depth_um: 4321, wetness: u16::MAX, relief_um: 9200, flags: Cell::ROAD };
        heights[TILE + 2] = 12.34;
        cells[0] = Cell { depth_um: 7, wetness: 0, relief_um: 0, flags: Cell::ROAD };
        heights[0] = 12.0;
        let tile = |origin, cells: &Vec<Cell>| Tile { origin, cells: cells.clone(), heights: heights.clone() };
        let field =
            Field::new(setting, vec![tile([-3, 5], &cells), tile([-1, 6], &vec![Cell::default(); TILE * TILE])]);
        let w = words(Some(&field));
        assert_eq!(w[..5], [-3i32 as u32, 5, 3, 2, 2]);
        let page = |x: usize, y: usize| w[HEADER + y * 3 + x];
        assert_eq!([page(0, 0), page(2, 1), page(1, 0), page(0, 1)], [0, 1, NONE, NONE]);
        let base = f32::from_bits(w[HEADER + 6]);
        assert_eq!(base, 12.0);
        let cell = w[HEADER + 6 + 2 + TILE + 2];
        assert_eq!((cell & 0xfff, (cell >> 12) & 0xf, (cell >> 16) & 0xff, cell >> 24), (270, 5, 255, 3));
        assert_eq!(w[HEADER + 6 + 2 + 1] >> 24, OFF_ROAD, "a cell off the road");
        // Wet: the byte is the halo about the 4.3 mm cell (a cell 0.56 m off it 0.53), not the wetness.
        assert_eq!((w[HEADER + 6 + 2] >> 16) & 0xff, 136);
        assert_eq!(words(None), vec![0; HEADER]);
    }
}
