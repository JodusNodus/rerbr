//! A stage's water map as images and figures: `water_map STAGE.col [wear] [wetness] [OUT_DIR]` (the `.mat` beside
//! the `.col`; wear `new`/`normal`/`worn`, wetness `damp`/`wet`). Writes the whole map at 2 m a pixel and crops of
//! 64 m at a cell a pixel (the wettest tile and three along the road), and prints the road's cells, the share under
//! standing water, the film's percentiles and the build's time.
//!
//! Colours: road grey, darker the wetter; film blue by its depth to 1 mm; standing water (over 2 mm) cyan to deep blue
//! by its depth to 30 mm; the relief shades the road.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::Instant;

use rbr_formats::{col, mat};
use rerbr_water::{Cell, Field, Setting, CELL, TILE};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let col_path = PathBuf::from(args.first().ok_or("usage: water_map STAGE.col [wear] [wetness] [OUT_DIR]")?);
    let wear = args.get(1).map_or("normal", String::as_str);
    let wetness = args.get(2).map_or("wet", String::as_str);
    let out = PathBuf::from(args.get(3).map_or("/tmp/water-map", String::as_str));
    std::fs::create_dir_all(&out)?;
    let stem = col_path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let col = col::parse(&std::fs::read(&col_path)?).map_err(|e| format!("{e:?}"))?;
    let mat = mat::parse(&std::fs::read(col_path.with_extension("mat"))?).map_err(|e| format!("{e:?}"))?;
    let setting = Setting::of_mat_words(wear, wetness).ok_or("dry or unknown words: no map")?;
    let start = Instant::now();
    let line = std::fs::read(col_path.with_extension("trk")).ok().and_then(|b| rbr_formats::trk::parse(&b).ok());
    let field = rerbr_water::build(&col, &mat, &line.as_ref().map(rerbr_water::driveline).unwrap_or_default(), setting);
    let took = start.elapsed();

    let cells: Vec<Cell> = field.tiles().iter().flat_map(|t| t.cells.iter().copied()).collect();
    let road: Vec<Cell> = cells.iter().copied().filter(|c| c.flags & Cell::ROAD != 0).collect();
    let standing = road.iter().filter(|c| c.depth_um > 2000).count();
    let mut films: Vec<u16> = road.iter().map(|c| c.depth_um).filter(|&d| d > 0 && d <= 2000).collect();
    films.sort_unstable();
    let pct = |p: f32| films.get(((films.len() as f32 * p) as usize).min(films.len().saturating_sub(1))).copied();
    let mut wet: Vec<u16> = road.iter().map(|c| c.wetness).collect();
    wet.sort_unstable();
    let wq = |p: f32| wet.get((wet.len() as f32 * p) as usize).map_or(0.0, |&w| f32::from(w) / 65535.0);
    println!(
        "{stem} {wear} {wetness}: {} tiles, {} road cells ({:.0} m2), {:.2} % under standing water (> 2 mm), film \
         p50/p90/p99 {:?}/{:?}/{:?} um of {} cells, wetness p10/p50/p90 {:.2}/{:.2}/{:.2}, loose {:.0} %, build {:.2} s",
        field.tiles().len(),
        road.len(),
        road.len() as f32 * CELL * CELL,
        100.0 * standing as f32 / road.len().max(1) as f32,
        pct(0.5),
        pct(0.9),
        pct(0.99),
        films.len(),
        wq(0.1),
        wq(0.5),
        wq(0.9),
        100.0 * road.iter().filter(|c| c.flags & Cell::LOOSE != 0).count() as f32 / road.len().max(1) as f32,
        took.as_secs_f32()
    );
    // Separate puddles (8-connected cells over 2 mm, at least 0.25 m²) and how far apart they lie along a road ~6 m wide.
    let deep: std::collections::HashSet<(i64, i64)> = field
        .tiles()
        .iter()
        .flat_map(|t| {
            t.cells.iter().enumerate().filter(|(_, c)| c.flags & Cell::ROAD != 0 && c.depth_um > 2000).map(
                move |(i, _)| {
                    (
                        i64::from(t.origin[0]) * TILE as i64 + (i % TILE) as i64,
                        i64::from(t.origin[1]) * TILE as i64 + (i / TILE) as i64,
                    )
                },
            )
        })
        .collect();
    let (mut seen, mut puddles) = (std::collections::HashSet::new(), 0);
    for &start in &deep {
        if !seen.insert(start) {
            continue;
        }
        let (mut stack, mut size) = (vec![start], 0);
        while let Some((x, y)) = stack.pop() {
            size += 1;
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let n = (x + dx, y + dy);
                if deep.contains(&n) && seen.insert(n) {
                    stack.push(n);
                }
            }
        }
        puddles += usize::from(size >= 4);
    }
    let length = road.len() as f32 * CELL * CELL / 6.0;
    println!("  puddles: {puddles}, one per {:.0} m of road", length / puddles.max(1) as f32);
    // A loose road's ruts (relief 15 mm and more): how much of them holds water.
    let ruts: Vec<&Cell> = road.iter().filter(|c| c.flags & Cell::LOOSE != 0 && c.relief_um >= 15_000).collect();
    let held = |um: u16| 100.0 * ruts.iter().filter(|c| c.depth_um > um).count() as f32 / ruts.len().max(1) as f32;
    if !ruts.is_empty() {
        println!("  ruts: {} cells, water over 1 mm {:.0} %, over 2.5 mm {:.0} %", ruts.len(), held(1000), held(2500));
    }
    let share = |lo: f32, hi: f32| {
        100.0 * wet.iter().filter(|&&w| (lo..hi).contains(&(f32::from(w) / 65535.0))).count() as f32
            / wet.len().max(1) as f32
    };
    println!(
        "  wetness: dry (< 0.05) {:.0} %, damp (to 0.5) {:.0} %, wet (to 0.95) {:.0} %, saturated {:.0} %",
        share(0.0, 0.05),
        share(0.05, 0.5),
        share(0.5, 0.95),
        share(0.95, 1.01)
    );

    overview(&field, &out.join(format!("{stem}-{wear}-{wetness}.png")))?;
    // Crops: the tile with the most standing water, and three along the list of tiles.
    let tiles = field.tiles();
    let wettest = (0..tiles.len()).max_by_key(|&i| tiles[i].cells.iter().filter(|c| c.depth_um > 2000).count());
    let picks = wettest.into_iter().chain([tiles.len() / 4, tiles.len() / 2, 3 * tiles.len() / 4]);
    for (n, i) in picks.enumerate().filter(|(_, i)| *i < tiles.len()) {
        let o = tiles[i].origin;
        // The crop's deepest cell, physics frame: where a viewer `--camera` finds its water.
        let deepest = (0..TILE * TILE).max_by_key(|&k| tiles[i].cells[k].depth_um).unwrap_or(0);
        let at = |c: i32, k: usize| (c * TILE as i32 + k as i32) as f32 * CELL + CELL / 2.0;
        println!(
            "  crop{n}: deepest {} um at {:.1},{:.1},{:.1}",
            tiles[i].cells[deepest].depth_um,
            at(o[0], deepest % TILE),
            at(o[1], deepest / TILE),
            tiles[i].heights[deepest]
        );
        crop(
            &field,
            [o[0] * TILE as i32 - TILE as i32 / 2, o[1] * TILE as i32 - TILE as i32 / 2],
            &out.join(format!("{stem}-{wear}-{wetness}-crop{n}.png")),
        )?;
    }
    Ok(())
}

/// A cell's colour.
fn colour(c: Cell) -> [u8; 3] {
    if c.flags & Cell::ROAD == 0 {
        return [24, 40, 24];
    }
    let w = f32::from(c.wetness) / 65535.0;
    let depth = f32::from(c.depth_um) * 1e-3;
    let relief = f32::from(c.relief_um) * 1e-3;
    let grey = (170.0 - 80.0 * w - 1.5 * relief.min(30.0)).max(20.0);
    let base = if c.flags & Cell::LOOSE != 0 { [grey * 1.05, grey * 0.95, grey * 0.8] } else { [grey; 3] };
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t.clamp(0.0, 1.0));
    let rgb = if depth > 2.0 {
        mix([90.0, 230.0, 255.0], [10.0, 40.0, 160.0], (depth - 2.0) / 28.0)
    } else {
        mix(base, [60.0, 110.0, 220.0], depth)
    };
    rgb.map(|v| v.clamp(0.0, 255.0) as u8)
}

fn write(path: &Path, width: u32, height: u32, rgb: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header()?.write_image_data(rgb)?;
    println!("  {}", path.display());
    Ok(())
}

/// The whole map at 8 cells (2 m) a pixel, each pixel its wettest cell; north (y) up.
fn overview(field: &Field, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    const STEP: i32 = 8;
    let tiles = field.tiles();
    let lo = [0, 1].map(|k| tiles.iter().map(|t| t.origin[k]).min().unwrap_or(0) * TILE as i32);
    let hi = [0, 1].map(|k| (tiles.iter().map(|t| t.origin[k]).max().unwrap_or(0) + 1) * TILE as i32);
    let (w, h) = (((hi[0] - lo[0]) / STEP) as u32, ((hi[1] - lo[1]) / STEP) as u32);
    let mut best = vec![None::<Cell>; (w * h) as usize];
    for t in tiles {
        for (i, c) in t.cells.iter().enumerate().filter(|(_, c)| c.flags & Cell::ROAD != 0) {
            let cx = t.origin[0] * TILE as i32 + (i % TILE) as i32;
            let cy = t.origin[1] * TILE as i32 + (i / TILE) as i32;
            let (px, py) = (((cx - lo[0]) / STEP) as u32, h - 1 - ((cy - lo[1]) / STEP) as u32);
            let slot = &mut best[(py * w + px) as usize];
            if slot.is_none_or(|b| c.depth_um > b.depth_um) {
                *slot = Some(*c);
            }
        }
    }
    let rgb: Vec<u8> = best.iter().flat_map(|c| c.map_or([0, 0, 0], colour)).collect();
    write(path, w, h, &rgb)
}

/// 256 cells (64 m) square from the global cell `from`, a cell a pixel.
fn crop(field: &Field, from: [i32; 2], path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    const SIZE: i32 = 256;
    let mut rgb = Vec::with_capacity((SIZE * SIZE * 3) as usize);
    for py in 0..SIZE {
        for px in 0..SIZE {
            let (cx, cy) = (from[0] + px, from[1] + SIZE - 1 - py);
            let c = field.cell(i64::from(cx), i64::from(cy)).map_or(Cell::default(), |(c, _)| c);
            rgb.extend(colour(c));
        }
    }
    write(path, SIZE as u32, SIZE as u32, &rgb)
}
