//! The map's build (`notes/water.md` "The map"): the road's cells from the collision mesh, the relief the mesh lacks,
//! the hollows filled, the rain routed, the film, the wetness. Single-threaded and in a fixed order: the same files
//! and setting give the same cells, bit for bit.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::hash::{BuildHasherDefault, Hasher};

use rbr_formats::col::{ColFile, Triangle};
use rbr_formats::mat::{self, MatFile, MatRun};
use rbr_formats::trk::{ChunkPayload, TrkFile};
use rbr_formats::world::material;

use crate::family::{family, Kind};
use crate::field::{Cell, Field, Level, Setting, Tile, Wear, CELL, TILE};
use crate::noise::{hash, smoothstep, unit, Noise};

const NONE: u32 = u32::MAX;

/// A tile index's hasher: the two words mixed by a multiply (the default SipHash cost a third of the build).
#[derive(Default)]
struct TileHasher(u64);

impl Hasher for TileHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn write_i32(&mut self, i: i32) {
        self.0 = (self.0.rotate_left(29) ^ u64::from(i as u32)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    fn write_usize(&mut self, _: usize) {}
}

type TileMap = HashMap<[i32; 2], u32, BuildHasherDefault<TileHasher>>;
const TILE_CELLS: usize = TILE * TILE;

/// A collision triangle spanning more than this, metres, is a wall or a sliver, not road (a setting).
const MAX_SPAN: f32 = 64.0;
/// A triangle steeper than this (its normal's z below it) is not road (a setting).
const MIN_NORMAL_Z: f32 = 0.6;

/// The neighbours' offsets, the four sides first, and their distances in cells.
const DIRS: [(i64, i64); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
const DIST: [f32; 8] = [1.0, 1.0, 1.0, 1.0, SQRT2, SQRT2, SQRT2, SQRT2];
const SQRT2: f32 = std::f32::consts::SQRT_2;

/// Noise salts, one field each.
const SALT_RUT: u32 = 1;
const SALT_POTHOLE: u32 = 2;
const SALT_RAGGED: u32 = 3;
const SALT_UNEVEN: u32 = 4;
const SALT_HOLLOW: u32 = 5;
const SALT_DIP: u32 = 6;
const SALT_TEXTURE: u32 = 7;
const SALT_WET: u32 = 12;
const SALT_POCKET: u32 = 13;
const SALT_BERM: u32 = 8;
const SALT_DAMP: u32 = 9;

/// The wear's factor on ruts, potholes and unevenness (ours).
fn wear_factor(wear: Wear) -> f32 {
    match wear {
        Wear::New => 0.5,
        Wear::Normal => 1.0,
        Wear::Worn => 1.6,
    }
}

/// Wheel tracks' distances from the road's edge, m: a lane's outer and inner track (lane wheel paths about 0.7-0.9 m
/// in from its edge and 1.5-1.8 m apart, inferred from AASHTO's lane and vehicle widths; ruts on Finnish forest roads
/// lie 0.7-1.1 m in and 1.6-2.3 m apart, `gravel-road-profiles-figshare-33252830`).
const TRACKS: [f32; 2] = [0.8, 2.3];
/// A track's half width, m (the Gaussian's): 0.37 m across at half depth. A guess: studded cars keeping to one line
/// wear a path about 0.3 m across there (HRR 352, 1971), ruts on Finnish forest gravel and a UK route are 0.8-0.9 m.
const TRACK_WIDTH: f32 = 0.22;
/// How far a track wanders across the road, m, over this length along it, m: ruts follow the traffic's line. Guesses: a
/// rut's place on a UK route moves 0.10-0.14 m (median) in 10 m of road and 0.2-0.3 m in 50 m
/// (`uk-27km-3d-road-topography`), ours 0.07 and 0.12 m.
const TRACK_WANDER: f32 = 0.25;
const TRACK_WANDER_SCALE: f32 = 15.0;
/// Rut depths at wear factor 1, m (tarmac, gravel). Guesses. Tarmac: 3-8 mm on a UK route, 6-7 on average in road
/// surveys (`vti-748a-2012`, `nottingham-2018-skid-local-roads-uk`). Gravel: 8 mm on public roads (Paige-Green 1989,
/// p. 4.52), 26-45 on Finnish forest roads, 19-34 where a car braked up to three times (`buck-coutermarsh-shoop-2010`).
const RUT: [f32; 2] = [0.004, 0.030];
/// Hollows along a loose road's wheel tracks at wear factor 1, m deep: the wheels' bouncing digs short dips into the
/// ruts, so a wet gravel road holds strings of puddles in its tracks even on a grade. The noise's top share (from
/// `RUT_HOLLOW_FROM` to `.y`) over `RUT_HOLLOW_SCALE` m. Guesses: dips of 1-3 m, five over 20 mm in 50 m, IRI 15-18;
/// World Bank TP46 has 5-10 of 6-30 mm in 50 m at IRI 8, 10-20 of 20-40 mm at 12, 5-10 of 40-80 mm at 16.
const RUT_HOLLOW: [f32; 2] = [0.0, 0.05];
const RUT_HOLLOW_FROM: [f32; 2] = [0.4, 0.8];
const RUT_HOLLOW_SCALE: f32 = 2.5;
/// How far in from the road's edge the distance is measured, m: the relief's terms reach no further in (beyond, the
/// middle of a wide area). A setting.
const EDGE_REACH: f32 = 4.0;
/// Potholes: one candidate per square of this side, m (a setting).
const POTHOLE_GRID: f32 = 4.0;
/// Candidates kept, tarmac by wear (new, normal, worn) and gravel per unit wear factor, a share of the 16 m² squares.
/// Guesses: a UK route has 0.01-0.03 holes over 20 mm a square; World Bank TP46's roads of IRI 8 have 1-3 in 50 m on
/// tarmac (0.05-0.16 a square) and 5-10 shallow ones on gravel (0.3-0.6), damaged Finnish forest roads 0.66.
const POTHOLE_TARMAC: [f32; 3] = [0.005, 0.03, 0.08];
const POTHOLE_GRAVEL: f32 = 0.15;
/// Radius ranges, m, and depth ranges at the middle, m (tarmac, gravel). Guesses: a UK route's holes are 0.2-0.8 m
/// across and 20-55 mm deep; South African gravel roads' worst 0.29-1.83 m (mean 0.78) and 20-59 mm (mean 36;
/// Paige-Green 1989, p. 4.25); Finnish forest roads' 0.45-1.64 m and 32-65 mm on average over the hole (ours 12-36).
const POTHOLE_RADIUS: [[f32; 2]; 2] = [[0.2, 0.6], [0.25, 0.9]];
const POTHOLE_DEPTH: [[f32; 2]; 2] = [[0.015, 0.040], [0.030, 0.090]];
/// Unevenness at wear factor 1, m (tarmac, gravel), and its octaves' weights. Guesses: a tarmac
/// lane with its dips has 1.8 mm rms in waves of 1.5-12 m, a German country road 1.6-2.2 (`asam-opencrg-samples`);
/// gravel off the tracks is of IRI 6-8 (World Bank TP45); measured height spectra give weights within 0.04 of these.
const UNEVEN: [f32; 2] = [0.004, 0.008];
const UNEVEN_WEIGHTS: [f32; 3] = [0.5, 0.3, 0.2];
/// The octaves, m (a setting).
const UNEVEN_SCALES: [f32; 3] = [6.0, 2.5, 1.0];
/// Tarmac's edge sag at wear factor 1, m, over this distance from the edge, m: worn edges settle below the crown's
/// line. Guesses: one side of a German country road and of a UK route's lane lies 9-13 mm under that line 0.1 m in and
/// 4-7 mm 0.3 m in, level again 0.6-1 m in; the other sides 4 mm or none (`asam-opencrg-samples`).
const EDGE_SAG: f32 = 0.006;
const EDGE_SAG_WIDTH: f32 = 0.6;
/// What holds the water at the road's edge, at most, m (tarmac, gravel): the verge's lip over tarmac, a gravel road's
/// berm of graded-off stones; broken in places, where the water runs off. Guesses: gravel berms are under 25 mm on a
/// good road, under 50 on a fair one, 50-100 on a poor one (`intrans-2015-aggregate-rejuvenation`, appendix D).
const BERM: [f32; 2] = [0.010, 0.025];
/// The deepest a puddle stands, m (tarmac, gravel). A guess: hollows are 40-80 mm deep on the worst sealed roads
/// (`worldbank-tp46-roughness-guidelines-1986`, p. 73), potholes 50-100 mm on poor gravel ones
/// (`illinois-2019-gravel-dirt-roads`, p. 20), a real ford is deeper.
const POND_MAX: [f32; 2] = [0.06, 0.10];
/// The least depth kept, m (a setting): under it the water is a film to a tyre (`michelin-2001-grip`, p. 60).
const POND_MIN: f32 = 0.0005;
/// Freeman's (1991) multiple-flow exponent.
const FLOW_EXP: f32 = 1.1;
/// The least slope the film takes (a flat road still drains; a setting).
const MIN_SLOPE: f32 = 0.005;
/// The film's cap, m (a setting).
const FILM_MAX: f32 = 0.006;
/// Texture depths, m: tarmac by grade (fine, medium, coarse), a loose road's surface stones. Guesses: UK rural A roads
/// have 0.52 mm (sd 0.20, `nottingham-2018-skid-local-roads-uk`), asphalt usually 0.5-0.9 (HDM-4), narrow Swedish roads
/// a mean profile depth of 0.92 (`vti-748a-2012`); nearest to loose stones, a bound surface dressing has 2.4.
const TEXTURE_TARMAC: [f32; 3] = [0.0004, 0.0007, 0.0010];
const TEXTURE_LOOSE: f32 = 0.003;
/// Tarmac's settlement dips at wear factor 1, m deep: the noise's top share (from `DIP_FROM`) over `DIP_SCALE` m,
/// shallow hollows where the base has settled or a patch sits low, the birdbaths a wet road's puddles stand in on the
/// flat (a 3 mm one holds water on a grade under 0.3 %). Guesses: a 3 m straightedge finds 3-4 over 5 mm in 50 m of
/// lane, on a poor US city street 3-4 (`mit-laser-profiles-2019`), a UK route 5, a German country road 0.4-1.6.
const DIP: f32 = 0.007;
const DIP_FROM: [f32; 2] = [0.55, 0.9];
const DIP_SCALE: f32 = 2.0;
/// Tarmac's edge pockets at wear factor 1, m deep: sunken and broken stretches of a rural road's edge, 1-4 m along it
/// (the noise's top share from `POCKET_FROM`, over `POCKET_SCALE` m) and reaching `POCKET_WIDTH` m in, where the water
/// running down the edge stands behind the verge's lip: the common wet-tarmac puddle on a grade. Guesses, for a broken
/// edge: 3-4 over 20 mm in 50 m; a UK route's rougher side has 0.7, or 5 with its steps (`uk-27km-3d-road-topography`).
const POCKET: f32 = 0.04;
const POCKET_FROM: [f32; 2] = [0.5, 0.75];
const POCKET_SCALE: f32 = 3.0;
const POCKET_WIDTH: f32 = 0.7;
/// Tarmac's texture varies by this share either way over patches of `TEXTURE_PATCH` m (repairs, worn and fresher
/// stretches), so the film over it does. Guesses, 14 % rms: a German country road of one surface has 8-17 % (coarse
/// texture, alike over 5-10 m), UK rural A roads 39 % between 50 m lengths (`nottingham-2018-skid-local-roads-uk`).
const TEXTURE_VARY: f32 = 0.3;
const TEXTURE_PATCH: f32 = 25.0;
/// How much of the routed rain passes a cell, log-scaled from the first to the second drainage length, m: 0 where a
/// cell takes its own rain alone (a crest, the crown), 1 where a sag, the low edge or a rut gathers it. Guesses: water
/// runs 10-18 m to the edge of a 7 m road on a 1-2.5 % grade (`salvi-kumar-2022-plos`, p. 7), and road design limits
/// its path to 60 m (`arup-2013-drainage`, slide 19).
const COLLECT: [f32; 2] = [0.5, 30.0];
/// The road's patches of wetness: value noise of these scales, m, and weights (signed, about -1 to 1). Guesses.
const PATCH_SCALES: [f32; 3] = [15.0, 5.0, 1.5];
const PATCH_WEIGHTS: [f32; 3] = [0.5, 0.3, 0.2];
/// Wet: the wetness from `WET_DRIEST` (damp: a crest's or the crown's that drains as it rains) to 1 (saturated) by
/// `WET_BASE` plus `WET_COLLECT` of the rain gathered plus `WET_NOISE` of the patches; saturated wherever water stands
/// over the texture (from 0 to `WET_FILM` m) and within `WET_HALO` m of a puddle. Guesses: in 6-8 mm/h of rain a road's
/// film was 0.32 mm 3.6 m from its high side and 0.69 mm at 11.6 m, 0.45 and 1 of the tyre's 0.7 mm at wetness 1
/// (`plos-film-2025`, Table 2); 0.025-0.23 mm took 75 % of the wet loss at 64 km/h (`beautru-2012-surf`, p. 3).
const WET_DRIEST: f32 = 0.3;
const WET_BASE: f32 = 0.2;
const WET_COLLECT: f32 = 0.7;
const WET_NOISE: f32 = 1.0;
const WET_FILM: f32 = 0.2e-3;
const WET_HALO: f32 = 1.2;
/// Damp: the family's damp level times `DAMP_BASE` plus `DAMP_COLLECT` of the rain gathered plus `DAMP_SHELTER` of the
/// trees' shelter plus `DAMP_NOISE` of the patches (dry where it falls to 0: exposed crests and crowns, a drying
/// patch), drier in tarmac's driven tracks and wetter along the low edges. Guesses.
const DAMP_BASE: f32 = 0.0;
const DAMP_COLLECT: f32 = 1.1;
const DAMP_SHELTER: f32 = 1.6;
const DAMP_NOISE: f32 = 2.4;
/// The trees' shelter over the road (a guess): each tree of the stage's collision meshes (`Tree_Large`, `_Medium`,
/// `_Small`) hides up to `CROWN_COVER` of the sky and the sun from a point, falling off as a Gaussian of the distance
/// to its trunk over `CROWN_REACH` m (by its kind, times its placement's scale; a crown's width and the shadow its
/// height casts), counted to twice that (at most `SHELTER_GRID` m) and from trees no
/// more than `CROWN_BELOW` m below the road. A road through a forest takes about 0.6, an open one none: in the shade it
/// stays damp after the rain.
const CROWN_REACH: [f32; 3] = [10.0, 7.0, 5.0];
const CROWN_COVER: f32 = 0.25;
const CROWN_BELOW: f32 = 6.0;
/// The search grid's cell, m (a setting).
const SHELTER_GRID: f32 = 16.0;
/// Damp: puddles lose this depth, m, and keep this share of the rest. Guesses.
const DAMP_POND_LOSS: f32 = 0.004;
const DAMP_POND_SHARE: f32 = 0.6;
/// Damp: the least depth of a puddle kept, m (a setting).
const DAMP_POND_MIN: f32 = 0.001;
/// Damp: how far from a puddle the road is still soaked, m. A guess.
const DAMP_HALO: f32 = 1.5;

/// How far from the stage's drive line the map reaches, m: across (a road 10 m wide whose line runs by one edge, its
/// verges' berms) and up or down (a road crossing under or over another). A converted stage's terrain is often road to
/// the collision (Cauterets' 5.8 km² of `Tarmac`): the map stays on the road the stage runs. A setting.
const CORRIDOR: [f32; 2] = [15.0, 8.0];
/// The corridor's grid cell, m (a setting).
const CORRIDOR_CELL: f32 = 16.0;
/// The most cells a map holds (1 km² of road; retail's largest 0.24): past it the stage gets no map.
const MOST_CELLS: usize = 16 << 20;

/// The stage's drive line (`.trk` kind `0x14`, the records' positions), physics frame: where [`build`]'s map reaches.
/// Empty without one.
pub fn driveline(trk: &TrkFile) -> Vec<[f32; 3]> {
    let records = trk.chunks.iter().find_map(|c| match &c.payload {
        ChunkPayload::DriveLine(d) => Some(&d.records),
        _ => None,
    });
    records.map_or(Vec::new(), |r| r.iter().map(|r| [r.vectors[0].x, r.vectors[0].y, r.vectors[0].z]).collect())
}

/// The stage's trees (`.trk` kind `0x16` meshes of a `Tree_` material, their placements): each trunk's place, physics
/// frame, and its shelter's reach, m ([`CROWN_REACH`]).
fn trees(trk: &TrkFile) -> Vec<([f32; 3], f32)> {
    let mut trees = Vec::new();
    for chunk in &trk.chunks {
        let ChunkPayload::CollisionMeshes(data) = &chunk.payload else { continue };
        for mesh in &data.meshes {
            let kind = ["Tree_Large", "Tree_Medium", "Tree_Small"]
                .iter()
                .position(|&k| material(u32::from(mesh.unknown_byte)).name == k);
            let Some(kind) = kind else { continue };
            for o in &mesh.objects {
                let scale = o.extent.x.max(o.extent.y).clamp(0.5, 2.0);
                trees.push(([o.position.x, o.position.y, o.position.z], CROWN_REACH[kind] * scale));
            }
        }
    }
    trees
}

/// The map of the stage with collision mesh `col` and surfaces `mat` (the entry `setting`'s wear and wetness select)
/// under `setting`, within [`CORRIDOR`] of the drive line of its `trk` ([`driveline`]; all of the road without one),
/// its trees' shelter from `trk`'s trees. A stage whose `.mat` has no such entry, or no road, or more than
/// [`MOST_CELLS`] of it, gives an empty map.
pub fn build(col: &ColFile, mat: &MatFile, trk: Option<&TrkFile>, setting: Setting) -> Field {
    let line = trk.map_or(Vec::new(), driveline);
    let wetness = match setting.level {
        Level::Damp => "damp",
        Level::Wet => "wet",
    };
    let wear = match setting.wear {
        Wear::New => "new",
        Wear::Normal => "normal",
        Wear::Worn => "worn",
    };
    let runs = mat::select(&mat.entries, wear, wetness).map_or(&[][..], |i| &mat.entries[i].runs[..]);
    let raster = Raster::of(col, runs, &Corridor::of(&line));
    if raster.origins.len() * TILE_CELLS > MOST_CELLS {
        return Field::new(setting, Vec::new());
    }
    // Seeded by where the road lies: the same stage files give the same map, whatever the stage is called.
    let seed = raster.origins.iter().fold(0x5741_5445, |h, &[x, y]| hash(h, x as u32, y as u32));
    let noise = Noise { seed };
    let road = Road::of(&raster, noise, setting.wear);
    let shelter = shelter(&road, &trk.map_or(Vec::new(), trees));
    let water = Water::of(&road, setting, noise, &shelter);
    Field::new(setting, raster.tiles(&road, &water))
}

/// The collision mesh's road triangles drawn into cells: the topmost under each cell's centre.
struct Raster {
    origins: Vec<[i32; 2]>,
    index: TileMap,
    /// Per tile cell: height (NaN where nothing is drawn) and surface id.
    height: Vec<f32>,
    surface: Vec<u8>,
}

/// The surface id at the barycentric weights `w` of triangle `t` (`particles::ground::Ground::below`'s pick in the
/// renderer: the blend attribute picks the material, its grid nibbles the run's cell).
fn surface_at(t: &Triangle, runs: &[MatRun], w: [f32; 3]) -> Option<u8> {
    let dot = |v: [f32; 3]| w[0] * v[0] + w[1] * v[1] + w[2] * v[2];
    let (blend, _) = t.attr_a();
    let k = usize::from(dot(blend.map(|b| f32::from(b) / 31.0)) >= 0.5);
    let grid = std::array::from_fn(|i| f32::from(t.grid[3 * k + i] & 0xf) / 15.0);
    let run = runs.get(t.materials[k] as usize)?;
    let width = run.width.clamp(1, 256) as usize;
    let cell = ((width as f32 * dot(grid)).floor() as usize).min(width - 1);
    run.cells.get(cell).copied()
}

fn is_road(surface: u8) -> bool {
    surface != 0 && family(u32::from(surface)).is_some()
}

fn barycentric(c: [[f32; 3]; 3], x: f32, y: f32) -> Option<[f32; 3]> {
    let d = (c[1][1] - c[2][1]) * (c[0][0] - c[2][0]) + (c[2][0] - c[1][0]) * (c[0][1] - c[2][1]);
    if d.abs() < 1e-9 {
        return None;
    }
    let a = ((c[1][1] - c[2][1]) * (x - c[2][0]) + (c[2][0] - c[1][0]) * (y - c[2][1])) / d;
    let b = ((c[2][1] - c[0][1]) * (x - c[2][0]) + (c[0][0] - c[2][0]) * (y - c[2][1])) / d;
    let e = 1.0 - a - b;
    const SLACK: f32 = -1e-4; // a setting
    (a >= SLACK && b >= SLACK && e >= SLACK).then_some([a, b, e])
}

/// The drive line's segments by [`CORRIDOR_CELL`] squares, each in the squares within [`CORRIDOR`] of it; none: no
/// drive line, everywhere is near.
struct Corridor {
    points: Vec<[f32; 3]>,
    cells: HashMap<[i32; 2], Vec<u32>, BuildHasherDefault<TileHasher>>,
}

impl Corridor {
    fn of(points: &[[f32; 3]]) -> Corridor {
        let mut cells: HashMap<[i32; 2], Vec<u32>, BuildHasherDefault<TileHasher>> = HashMap::default();
        let square = |v: f32| (v / CORRIDOR_CELL).floor() as i32;
        for (i, pair) in points.windows(2).enumerate() {
            let lo = [0, 1].map(|k| square(pair[0][k].min(pair[1][k]) - CORRIDOR[0]));
            let hi = [0, 1].map(|k| square(pair[0][k].max(pair[1][k]) + CORRIDOR[0]));
            for y in lo[1]..=hi[1] {
                for x in lo[0]..=hi[0] {
                    cells.entry([x, y]).or_default().push(i as u32);
                }
            }
        }
        Corridor { points: points.to_vec(), cells }
    }

    /// Whether `p` lies within [`CORRIDOR`] of the drive line (always without one).
    fn near(&self, p: [f32; 3]) -> bool {
        if self.points.len() < 2 {
            return true;
        }
        let square = [p[0], p[1]].map(|v| (v / CORRIDOR_CELL).floor() as i32);
        let Some(segments) = self.cells.get(&square) else { return false };
        segments.iter().any(|&i| {
            let (a, b) = (self.points[i as usize], self.points[i as usize + 1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let t = ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-6);
            let t = t.clamp(0.0, 1.0);
            let at = [a[0] + t * d[0], a[1] + t * d[1], a[2] + t * (b[2] - a[2])];
            libm::hypotf(p[0] - at[0], p[1] - at[1]) < CORRIDOR[0] && (p[2] - at[2]).abs() < CORRIDOR[1]
        })
    }

    /// Whether the box `lo..hi` (x, y) meets a square of the corridor (always without a drive line).
    fn meets(&self, lo: [f32; 2], hi: [f32; 2]) -> bool {
        if self.points.len() < 2 {
            return true;
        }
        let [x0, y0] = lo.map(|v| (v / CORRIDOR_CELL).floor() as i32);
        let [x1, y1] = hi.map(|v| (v / CORRIDOR_CELL).floor() as i32);
        (y0..=y1).any(|y| (x0..=x1).any(|x| self.cells.contains_key(&[x, y])))
    }
}

impl Raster {
    fn of(col: &ColFile, runs: &[MatRun], corridor: &Corridor) -> Raster {
        let mut r = Raster { origins: Vec::new(), index: TileMap::default(), height: Vec::new(), surface: Vec::new() };
        if runs.is_empty() {
            return r;
        }
        for cell in &col.cells {
            for t in &cell.tree.triangles {
                let [Some(a), Some(b), Some(c)] = t.vertices.map(|v| cell.vertices.get(v as usize).copied()) else {
                    continue;
                };
                r.draw(t, [a, b, c], runs, corridor);
            }
        }
        r
    }

    fn draw(&mut self, t: &Triangle, c: [[f32; 3]; 3], runs: &[MatRun], corridor: &Corridor) {
        let lo = |k: usize| c[0][k].min(c[1][k]).min(c[2][k]);
        let hi = |k: usize| c[0][k].max(c[1][k]).max(c[2][k]);
        if !(hi(0) - lo(0) <= MAX_SPAN && hi(1) - lo(1) <= MAX_SPAN) || !corridor.meets([lo(0), lo(1)], [hi(0), hi(1)])
        {
            return;
        }
        let (u, v) = ([0, 1, 2].map(|k| c[1][k] - c[0][k]), [0, 1, 2].map(|k| c[2][k] - c[0][k]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if !(len > 0.0 && n[2].abs() / len >= MIN_NORMAL_Z) {
            return;
        }
        // Only triangles with road at a corner or the middle: the terrain around the stage is never drawn.
        let third = 1.0 / 3.0;
        let probes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [third, third, third]];
        if !probes.iter().any(|&w| surface_at(t, runs, w).is_some_and(is_road)) {
            return;
        }
        let (x0, x1) = ((lo(0) / CELL).floor() as i64, (hi(0) / CELL).floor() as i64);
        let (y0, y1) = ((lo(1) / CELL).floor() as i64, (hi(1) / CELL).floor() as i64);
        for cy in y0..=y1 {
            for cx in x0..=x1 {
                let (x, y) = ((cx as f32 + 0.5) * CELL, (cy as f32 + 0.5) * CELL);
                let Some(w) = barycentric(c, x, y) else { continue };
                let z = w[0] * c[0][2] + w[1] * c[1][2] + w[2] * c[2][2];
                if !corridor.near([x, y, z]) {
                    continue;
                }
                let i = self.slot(cx, cy);
                if self.height[i].is_nan() || z > self.height[i] {
                    self.height[i] = z;
                    self.surface[i] = surface_at(t, runs, w).unwrap_or(0);
                }
            }
        }
    }

    /// The slot of cell `(cx, cy)`, its tile made on first use.
    fn slot(&mut self, cx: i64, cy: i64) -> usize {
        let t = TILE as i64;
        let origin = [cx.div_euclid(t) as i32, cy.div_euclid(t) as i32];
        let tile = *self.index.entry(origin).or_insert_with(|| {
            self.origins.push(origin);
            self.height.resize(self.height.len() + TILE_CELLS, f32::NAN);
            self.surface.resize(self.surface.len() + TILE_CELLS, 0);
            (self.origins.len() - 1) as u32
        });
        tile as usize * TILE_CELLS + (cy.rem_euclid(t) * t + cx.rem_euclid(t)) as usize
    }

    /// The slot of cell `(cx, cy)` if its tile exists.
    fn find(&self, cx: i64, cy: i64) -> Option<usize> {
        let t = TILE as i64;
        let tile = *self.index.get(&[cx.div_euclid(t) as i32, cy.div_euclid(t) as i32])?;
        Some(tile as usize * TILE_CELLS + (cy.rem_euclid(t) * t + cx.rem_euclid(t)) as usize)
    }

    /// The global cell of slot `i`.
    fn cell_of(&self, i: usize) -> (i64, i64) {
        let o = self.origins[i / TILE_CELLS];
        let local = i % TILE_CELLS;
        (i64::from(o[0]) * TILE as i64 + (local % TILE) as i64, i64::from(o[1]) * TILE as i64 + (local / TILE) as i64)
    }

    /// The map's tiles from the road's cells and their water.
    fn tiles(&self, road: &Road, water: &Water) -> Vec<Tile> {
        let mut tiles: Vec<Tile> = self
            .origins
            .iter()
            .enumerate()
            .map(|(t, &origin)| Tile {
                origin,
                cells: vec![Cell::default(); TILE_CELLS],
                heights: self.height[t * TILE_CELLS..(t + 1) * TILE_CELLS]
                    .iter()
                    .map(|h| if h.is_nan() { 0.0 } else { *h })
                    .collect(),
            })
            .collect();
        for (r, &slot) in road.slot.iter().enumerate() {
            let loose = road.kind[r] == Kind::Loose;
            let um = |m: f32| (m * 1e6).round().clamp(0.0, 65535.0) as u16;
            tiles[slot as usize / TILE_CELLS].cells[slot as usize % TILE_CELLS] = Cell {
                depth_um: um(water.depth[r]),
                wetness: (water.wetness[r].clamp(0.0, 1.0) * 65535.0).round() as u16,
                relief_um: um(road.relief[r]),
                flags: Cell::ROAD | if loose { Cell::LOOSE } else { 0 },
            };
        }
        tiles
    }
}

/// A road cell keeps at least this many road cells of its eight about it (each pass of [`coherent`]'s), and a road's
/// region at least this many cells (4 m²).
const MIN_NEAR: usize = 4;
const MIN_REGION: usize = 64;

/// The raster's road cells less the speckle beside the road: where a verge's layers overlap at one height (retail
/// 417_M's), the topmost triangle flickers between road and grass from cell to cell, and each lone road cell held its
/// berm's water. Two passes drop a cell with fewer than [`MIN_NEAR`] road neighbours (a straight edge keeps 5, a
/// corner 3), then regions under [`MIN_REGION`] cells go.
fn coherent(raster: &Raster, mut road: Vec<bool>) -> Vec<bool> {
    let near = |road: &[bool], i: usize| {
        let (cx, cy) = raster.cell_of(i);
        DIRS.iter().filter(|&&(dx, dy)| raster.find(cx + dx, cy + dy).is_some_and(|j| road[j])).count()
    };
    for _ in 0..2 {
        road = (0..road.len()).map(|i| road[i] && near(&road, i) >= MIN_NEAR).collect();
    }
    let mut seen = vec![false; road.len()];
    let mut region = Vec::new();
    for start in 0..road.len() {
        if !road[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        region.clear();
        region.push(start);
        let mut k = 0;
        while k < region.len() {
            let (cx, cy) = raster.cell_of(region[k]);
            k += 1;
            for (dx, dy) in DIRS {
                if let Some(j) = raster.find(cx + dx, cy + dy).filter(|&j| road[j] && !seen[j]) {
                    seen[j] = true;
                    region.push(j);
                }
            }
        }
        if region.len() < MIN_REGION {
            for &i in &region {
                road[i] = false;
            }
        }
    }
    road
}

/// The road's cells, compact: their place, neighbours, kind and relief.
struct Road {
    /// Each raster slot's road cell, `NONE` off the road.
    id: Vec<u32>,
    /// Each road cell's raster slot and its ground-plane centre, m.
    slot: Vec<u32>,
    at: Vec<[f32; 2]>,
    /// The road cells about each (`DIRS`' order), `NONE` off the road.
    near: Vec<[u32; 8]>,
    kind: Vec<Kind>,
    /// The tarmac's texture depth, m (a loose road's stones).
    texture: Vec<f32>,
    /// The damp record's water factor of the cell's family.
    damp: Vec<f32>,
    /// The distance to the road's edge, m.
    edge: Vec<f32>,
    /// The surface's own hollows below the collision mesh, m (signed: unevenness rises too), and the wheel tracks'
    /// share, 0 to 1.
    relief: Vec<f32>,
    track: Vec<f32>,
    /// The collision surface's height, m.
    height: Vec<f32>,
}

impl Road {
    fn of(raster: &Raster, noise: Noise, wear: Wear) -> Road {
        let drawn = raster.surface.iter().zip(&raster.height).map(|(&s, h)| !h.is_nan() && is_road(s)).collect();
        let mut id = vec![NONE; raster.surface.len()];
        let mut slot = Vec::new();
        for (i, keep) in coherent(raster, drawn).into_iter().enumerate() {
            if keep {
                id[i] = slot.len() as u32;
                slot.push(i as u32);
            }
        }
        let cells: Vec<(i64, i64)> = slot.iter().map(|&i| raster.cell_of(i as usize)).collect();
        let near = cells
            .iter()
            .map(|&(cx, cy)| DIRS.map(|(dx, dy)| raster.find(cx + dx, cy + dy).map_or(NONE, |i| id[i])))
            .collect();
        let at = cells.iter().map(|&(cx, cy)| [(cx as f32 + 0.5) * CELL, (cy as f32 + 0.5) * CELL]).collect();
        let surfaces: Vec<u32> = slot.iter().map(|&i| u32::from(raster.surface[i as usize])).collect();
        let kind = surfaces.iter().map(|&s| family(s).map_or(Kind::Hard, |f| f.kind)).collect::<Vec<_>>();
        let texture = surfaces
            .iter()
            .zip(&kind)
            .map(|(&s, k)| match k {
                Kind::Loose => TEXTURE_LOOSE,
                Kind::Hard => {
                    let name = material(s).name;
                    let grade = ["_Fine_", "_Medium_", "_Coarse_"].iter().position(|g| name.contains(g));
                    TEXTURE_TARMAC[grade.unwrap_or(1)]
                }
            })
            .zip(&cells)
            .zip(&kind)
            .map(|((t, &(cx, cy)), k): ((f32, _), _)| {
                if *k == Kind::Loose {
                    return t;
                }
                let (x, y) = ((cx as f32 + 0.5) * CELL, (cy as f32 + 0.5) * CELL);
                t * (1.0 + TEXTURE_VARY * (2.0 * noise.value(x, y, TEXTURE_PATCH, SALT_TEXTURE) - 1.0))
            })
            .collect();
        let damp = surfaces.iter().map(|&s| family(s).map_or(0.25, |f| f.water[1])).collect();
        let height = slot.iter().map(|&i| raster.height[i as usize]).collect();
        let n = slot.len();
        let mut road = Road {
            id,
            slot,
            at,
            near,
            kind,
            texture,
            damp,
            edge: vec![0.0; n],
            relief: vec![0.0; n],
            track: vec![0.0; n],
            height,
        };
        road.edge = road.distance(|r| road.is_edge(r).then_some(0.5 * CELL), EDGE_REACH);
        (road.relief, road.track) = relief(&road, raster, noise, wear);
        road
    }

    fn len(&self) -> usize {
        self.slot.len()
    }

    fn is_edge(&self, r: usize) -> bool {
        self.near[r].contains(&NONE)
    }

    /// The distance over the road from the cells `seed` starts (at its distance), m, to `limit` (beyond: infinite):
    /// Dijkstra over the eight neighbours.
    fn distance(&self, seed: impl Fn(usize) -> Option<f32>, limit: f32) -> Vec<f32> {
        let mut d: Vec<f32> = (0..self.len()).map(|r| seed(r).unwrap_or(f32::INFINITY)).collect();
        let mut heap: BinaryHeap<_> =
            d.iter().enumerate().filter(|(_, s)| s.is_finite()).map(|(r, &s)| Reverse((key(s), r as u32))).collect();
        while let Some(Reverse((k, r))) = heap.pop() {
            let r = r as usize;
            if k != key(d[r]) {
                continue;
            }
            for (j, &n) in self.near[r].iter().enumerate() {
                let next = d[r] + DIST[j] * CELL;
                if n != NONE && next < d[n as usize] && next <= limit {
                    d[n as usize] = next;
                    heap.push(Reverse((key(next), n)));
                }
            }
        }
        d
    }
}

/// A total order on floats as an integer key (no NaN reaches it).
fn key(x: f32) -> u32 {
    let b = x.to_bits();
    if b & 0x8000_0000 != 0 {
        !b
    } else {
        b | 0x8000_0000
    }
}

/// The water on the road's cells.
struct Water {
    depth: Vec<f32>,
    wetness: Vec<f32>,
}

impl Water {
    fn of(road: &Road, setting: Setting, noise: Noise, shelter: &[f32]) -> Water {
        let surface: Vec<f32> = road.height.iter().zip(&road.relief).map(|(h, d)| h - d).collect();
        let flood = Flood::of(road, &surface, noise);
        let pond: Vec<f32> = (0..road.len())
            .map(|r| {
                let max = POND_MAX[usize::from(road.kind[r] == Kind::Loose)];
                let p = (flood.level[r] - surface[r]).min(max);
                if p < POND_MIN {
                    0.0
                } else {
                    p
                }
            })
            .collect();
        let length = flood.drainage(road);
        match setting.level {
            Level::Wet => {
                let film: Vec<f32> = (0..road.len())
                    .map(|r| {
                        let (texture, slope) = (road.texture[r], flood.slope(road, r));
                        let k = usize::from(road.kind[r] == Kind::Loose);
                        let running =
                            flow_depth(MANNING[k], length[r], setting.rain_mm_h, slope) - FLOW_OVER[k] * texture;
                        gallaway(texture, length[r], setting.rain_mm_h, slope).max(running).clamp(0.0, FILM_MAX)
                    })
                    .collect();
                let film = smooth(road, &film);
                let depth: Vec<f32> = (0..road.len()).map(|r| pond[r] + film[r]).collect();
                let collect = collecting(road, &length);
                let near_water = road.distance(|r| (pond[r] > 1e-3).then_some(0.0), WET_HALO);
                let wetness: Vec<f32> = (0..road.len())
                    .map(|r| {
                        let [x, y] = road.at[r];
                        let patches = noise.fbm(x, y, &PATCH_SCALES, &PATCH_WEIGHTS, SALT_WET);
                        let s = (WET_BASE + WET_COLLECT * collect[r] + WET_NOISE * patches).clamp(0.0, 1.0);
                        (WET_DRIEST + (1.0 - WET_DRIEST) * s)
                            .max(smoothstep(0.0, WET_FILM, depth[r]))
                            .max(1.0 - near_water[r] / WET_HALO)
                    })
                    .collect();
                Water { depth, wetness: smooth(road, &wetness) }
            }
            Level::Damp => {
                let depth: Vec<f32> = pond
                    .iter()
                    .map(|&p| {
                        let d = (p - DAMP_POND_LOSS).max(0.0) * DAMP_POND_SHARE;
                        if d > DAMP_POND_MIN {
                            d
                        } else {
                            0.0
                        }
                    })
                    .collect();
                let near_water = road.distance(|r| (depth[r] > 0.0).then_some(0.0), DAMP_HALO);
                let collect = collecting(road, &length);
                let wetness: Vec<f32> = (0..road.len())
                    .map(|r| {
                        let [x, y] = road.at[r];
                        let patches = noise.fbm(x, y, &PATCH_SCALES, &PATCH_WEIGHTS, SALT_DAMP);
                        let n =
                            DAMP_BASE + DAMP_COLLECT * collect[r] + DAMP_SHELTER * shelter[r] + DAMP_NOISE * patches;
                        let n = n.max(0.0);
                        let tracks = if road.kind[r] == Kind::Hard { 1.0 - 0.35 * road.track[r] } else { 1.0 };
                        let edges = 1.0 + 0.6 * (1.0 - smoothstep(0.0, 0.8, road.edge[r]));
                        (road.damp[r] * n * tracks * edges).max(1.0 - near_water[r] / DAMP_HALO).clamp(0.0, 1.0)
                    })
                    .collect();
                let mut wetness = smooth(road, &wetness);
                for (w, d) in wetness.iter_mut().zip(&depth) {
                    if *d > 0.0 {
                        *w = 1.0;
                    }
                }
                Water { depth, wetness }
            }
        }
    }
}

/// How much of the sky the trees hide over each road cell, 0 to 1 ([`CROWN_COVER`]).
fn shelter(road: &Road, trees: &[([f32; 3], f32)]) -> Vec<f32> {
    let square = |x: f32, y: f32| [(x / SHELTER_GRID).floor() as i32, (y / SHELTER_GRID).floor() as i32];
    let mut grid: HashMap<[i32; 2], Vec<u32>, BuildHasherDefault<TileHasher>> = HashMap::default();
    for (i, (at, _)) in trees.iter().enumerate() {
        grid.entry(square(at[0], at[1])).or_default().push(i as u32);
    }
    (0..road.len())
        .map(|r| {
            let ([x, y], z) = (road.at[r], road.height[r]);
            let [sx, sy] = square(x, y);
            let mut open = 1.0;
            for gy in sy - 1..=sy + 1 {
                for gx in sx - 1..=sx + 1 {
                    for &i in grid.get(&[gx, gy]).map_or(&[][..], Vec::as_slice) {
                        let (at, reach) = trees[i as usize];
                        let d2 = (at[0] - x).powi(2) + (at[1] - y).powi(2);
                        if at[2] > z - CROWN_BELOW && d2 < (2.0 * reach).min(SHELTER_GRID).powi(2) {
                            open *= 1.0 - CROWN_COVER * libm::expf(-d2 / (reach * reach));
                        }
                    }
                }
            }
            1.0 - open
        })
        .collect()
}

/// How much of the routed rain passes each cell ([`COLLECT`]), smoothed twice so the flow's streaks read as ground.
fn collecting(road: &Road, length: &[f32]) -> Vec<f32> {
    let (from, to) = (libm::logf(COLLECT[0]), libm::logf(COLLECT[1]));
    let share: Vec<f32> = length.iter().map(|l| smoothstep(from, to, libm::logf(l.max(1e-3)))).collect();
    smooth(road, &smooth(road, &share))
}

/// The 3x3 mean of `values` over each cell's road neighbours and itself.
fn smooth(road: &Road, values: &[f32]) -> Vec<f32> {
    (0..road.len())
        .map(|r| {
            let (mut sum, mut n) = (values[r], 1.0);
            for &j in &road.near[r] {
                if j != NONE {
                    sum += values[j as usize];
                    n += 1.0;
                }
            }
            sum / n
        })
        .collect()
}

/// Manning's roughness of the water's flow over the road, s/m^(1/3) (tarmac, gravel): asphalt 0.013-0.016, gravel
/// 0.025-0.033 (Chow 1959, Open-channel hydraulics, table 5-6).
const MANNING: [f32; 2] = [0.015, 0.03];
/// How much of the texture's depth the running water must rise over to count (tarmac, gravel): tarmac's to the
/// texture's tops, as Gallaway's film and PAVDRN's Manning flow count (`plos-film-2025`, Table 3); a loose road's to
/// half its stones' depth (a guess: a rut's bed is compacted fines, its stones pushed aside).
const FLOW_OVER: [f32; 2] = [1.0, 0.5];

/// The depth of the rain running over the road, m, by Manning's equation for a wide channel (h = (n q / S^1/2)^3/5,
/// q the flow per metre of width): the routed rain gathered into the ruts and along the low edge, where Gallaway's
/// sheet flow (fitted on lanes' short paths) leaves it. Over a rut's 50 m of road at 6 mm/h, 3 % grade, gravel:
/// about 3 mm.
fn flow_depth(n: f32, length: f32, rain_mm_h: f32, slope: f32) -> f32 {
    let q = length * rain_mm_h * 1e-3 / 3600.0;
    libm::powf(n * q / slope.max(MIN_SLOPE).sqrt(), 0.6)
}

/// The film above the texture's tops, m, by Gallaway et al.'s water film depth (TTI research report 138-5, 1971):
/// WFD = 3.38e-3 T^0.11 L^0.43 I^0.59 S^-0.42 - T in inches, feet and in/h (texture depth `texture`, drainage length
/// `length`, rain `rain_mm_h`, slope `slope`), from 0 to [`FILM_MAX`].
fn gallaway(texture: f32, length: f32, rain_mm_h: f32, slope: f32) -> f32 {
    if rain_mm_h <= 0.0 || length <= 0.0 {
        return 0.0;
    }
    let t = texture / 0.0254;
    let l = length * 3.2808;
    let i = rain_mm_h / 25.4;
    let s = slope.max(MIN_SLOPE);
    let wfd = 3.38e-3 * libm::powf(t, 0.11) * libm::powf(l, 0.43) * libm::powf(i, 0.59) * libm::powf(s, -0.42) - t;
    (wfd * 0.0254).clamp(0.0, FILM_MAX)
}

/// The relief below the collision surface, m, and the wheel tracks' share, 0 to 1, of each road cell.
fn relief(road: &Road, raster: &Raster, noise: Noise, wear: Wear) -> (Vec<f32>, Vec<f32>) {
    let fw = wear_factor(wear);
    let mut relief = Vec::with_capacity(road.len());
    let mut track = Vec::with_capacity(road.len());
    for r in 0..road.len() {
        let [x, y] = road.at[r];
        let loose = road.kind[r] == Kind::Loose;
        let k = usize::from(loose);
        let e = road.edge[r];
        let along = 0.35 + 0.65 * smoothstep(0.3, 0.7, noise.value(x, y, 20.0, SALT_RUT));
        let wander = TRACK_WANDER * (2.0 * noise.value(x, y, TRACK_WANDER_SCALE, SALT_RUT + 16) - 1.0);
        let profile = TRACKS.iter().map(|c| libm::expf(-((e - c - wander) / TRACK_WIDTH).powi(2))).fold(0.0, f32::max);
        let tracks = profile * along;
        let hollow =
            smoothstep(RUT_HOLLOW_FROM[0], RUT_HOLLOW_FROM[1], noise.value(x, y, RUT_HOLLOW_SCALE, SALT_HOLLOW));
        let rut = (RUT[k] * tracks + RUT_HOLLOW[k] * hollow * profile) * fw;
        let pothole = pothole(road, raster, noise, wear, loose, x, y);
        let uneven = UNEVEN[k] * fw * noise.fbm(x, y, &UNEVEN_SCALES, &UNEVEN_WEIGHTS, SALT_UNEVEN);
        let sag = if loose { 0.0 } else { EDGE_SAG * fw * (1.0 - smoothstep(0.0, EDGE_SAG_WIDTH, e)) };
        let (dip, pocket) = if loose {
            (0.0, 0.0)
        } else {
            let dip = DIP * smoothstep(DIP_FROM[0], DIP_FROM[1], noise.value(x, y, DIP_SCALE, SALT_DIP));
            let broken = smoothstep(POCKET_FROM[0], POCKET_FROM[1], noise.value(x, y, POCKET_SCALE, SALT_POCKET));
            let near = 1.0 - smoothstep(0.0, POCKET_WIDTH, e - 0.1 * noise.value(x, y, 0.4, SALT_POCKET + 1));
            (dip * fw, POCKET * fw * broken * near)
        };
        relief.push(rut + pothole + uneven + sag + dip + pocket);
        track.push(tracks);
    }
    (relief, track)
}

/// The deepest pothole at `(x, y)`, m: the candidates of the 3x3 squares about it.
fn pothole(road: &Road, raster: &Raster, noise: Noise, wear: Wear, loose: bool, x: f32, y: f32) -> f32 {
    let fw = wear_factor(wear);
    let k = usize::from(loose);
    let chance = if loose {
        POTHOLE_GRAVEL * fw
    } else {
        POTHOLE_TARMAC[match wear {
            Wear::New => 0,
            Wear::Normal => 1,
            Wear::Worn => 2,
        }]
    };
    if chance <= 0.0 {
        return 0.0;
    }
    let (gx, gy) = ((x / POTHOLE_GRID).floor() as i32, (y / POTHOLE_GRID).floor() as i32);
    let mut deepest: f32 = 0.0;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = ((gx + dx) as u32, (gy + dy) as u32);
            let h = |i: u32| unit(hash(cx, cy, noise.seed ^ SALT_POTHOLE.wrapping_mul(0x9e37_79b9) ^ i));
            if h(0) >= chance {
                continue;
            }
            let centre = [((gx + dx) as f32 + h(1)) * POTHOLE_GRID, ((gy + dy) as f32 + h(2)) * POTHOLE_GRID];
            let radius = POTHOLE_RADIUS[k][0] + (POTHOLE_RADIUS[k][1] - POTHOLE_RADIUS[k][0]) * h(3);
            let stretch = 1.0 + 0.6 * h(4);
            let (sin, cos) = libm::sincosf(std::f32::consts::PI * h(5));
            let depth = POTHOLE_DEPTH[k][0] + (POTHOLE_DEPTH[k][1] - POTHOLE_DEPTH[k][0]) * h(6);
            let (px, py) = (x - centre[0], y - centre[1]);
            let (u, v) = (px * cos + py * sin, -px * sin + py * cos);
            let rho = ((u / (radius * stretch)).powi(2) + (v / radius).powi(2)).sqrt();
            if rho >= 1.3 {
                continue;
            }
            let ragged = rho * (1.0 + 0.2 * (2.0 * noise.value(x, y, 0.35, SALT_RAGGED) - 1.0));
            if ragged < 1.0 && road_at(road, raster, centre) {
                deepest = deepest.max(depth * libm::powf(1.0 - ragged * ragged, 1.5));
            }
        }
    }
    deepest
}

/// Whether the point lies on a road cell (a pothole's centre must).
fn road_at(road: &Road, raster: &Raster, p: [f32; 2]) -> bool {
    let cell = |v: f32| (v / CELL).floor() as i64;
    raster.find(cell(p[0]), cell(p[1])).is_some_and(|i| road.id[i] != NONE)
}

/// The priority flood (Barnes, Lehman & Mulla, Computers & Geosciences 62, 2014) over the road's surface: the level
/// each cell's water stands to, the order the cells were reached and each cell's parent (the cell it was reached
/// from). The edges are outlets, a loose road's at its berm.
struct Flood {
    level: Vec<f32>,
    order: Vec<u32>,
    rank: Vec<u32>,
    parent: Vec<u32>,
}

impl Flood {
    fn of(road: &Road, surface: &[f32], noise: Noise) -> Flood {
        let n = road.len();
        let mut level = vec![f32::INFINITY; n];
        let mut parent = vec![NONE; n];
        let mut done = vec![false; n];
        let mut heap = BinaryHeap::new();
        let mut counter = 0u32;
        for r in 0..n {
            if road.is_edge(r) {
                let [x, y] = road.at[r];
                let berm = BERM[usize::from(road.kind[r] == Kind::Loose)]
                    * smoothstep(0.35, 0.65, noise.value(x, y, 6.0, SALT_BERM));
                // The lip is the verge's, at the collision surface beside the road: a sunken edge holds behind it.
                level[r] = surface[r].max(road.height[r] - EDGE_SAG * 0.5) + berm;
                heap.push(Reverse((key(level[r]), counter, r as u32)));
                counter += 1;
            }
        }
        let mut order = Vec::with_capacity(n);
        while let Some(Reverse((_, _, r))) = heap.pop() {
            let r = r as usize;
            if done[r] {
                continue;
            }
            done[r] = true;
            order.push(r as u32);
            for &j in &road.near[r] {
                if j == NONE || done[j as usize] {
                    continue;
                }
                let j = j as usize;
                let l = surface[j].max(level[r]);
                if l < level[j] {
                    level[j] = l;
                    parent[j] = r as u32;
                    heap.push(Reverse((key(l), counter, j as u32)));
                    counter += 1;
                }
            }
        }
        let mut rank = vec![NONE; n];
        for (i, &r) in order.iter().enumerate() {
            rank[r as usize] = i as u32;
        }
        Flood { level, order, rank, parent }
    }

    /// The water level's slope at road cell `r`: central differences over the four sides, one-sided at an edge.
    fn slope(&self, road: &Road, r: usize) -> f32 {
        let at = |k: usize| road.near[r][k];
        let grad = |plus: u32, minus: u32| match (plus != NONE, minus != NONE) {
            (true, true) => (self.level[plus as usize] - self.level[minus as usize]) / (2.0 * CELL),
            (true, false) => (self.level[plus as usize] - self.level[r]) / CELL,
            (false, true) => (self.level[r] - self.level[minus as usize]) / CELL,
            (false, false) => 0.0,
        };
        libm::hypotf(grad(at(0), at(1)), grad(at(2), at(3)))
    }

    /// Each cell's drainage length, m: the area draining through it over a cell's width, the rain routed over the
    /// water's level from the last cells reached to the first, to the lower neighbours reached before it by Freeman's
    /// multiple flow directions, on a flat to its parent; the edges let it off the road.
    fn drainage(&self, road: &Road) -> Vec<f32> {
        let mut area = vec![CELL * CELL; road.len()];
        for &r in self.order.iter().rev() {
            let r = r as usize;
            if road.is_edge(r) {
                continue;
            }
            let mut weights = [0.0f32; 8];
            let mut sum = 0.0;
            for (k, &j) in road.near[r].iter().enumerate() {
                if j == NONE || self.rank[j as usize] >= self.rank[r] {
                    continue;
                }
                let drop = self.level[r] - self.level[j as usize];
                if drop > 0.0 {
                    weights[k] = libm::powf(drop / (DIST[k] * CELL), FLOW_EXP);
                    sum += weights[k];
                }
            }
            let a = area[r];
            if sum > 0.0 {
                for (k, &j) in road.near[r].iter().enumerate() {
                    if weights[k] > 0.0 {
                        area[j as usize] += a * weights[k] / sum;
                    }
                }
            } else if self.parent[r] != NONE {
                area[self.parent[r] as usize] += a;
            }
        }
        area.iter().map(|a| a / CELL).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A raster of `w` x `h` cells of tarmac from the origin, heights by `height`.
    fn raster(w: i64, h: i64, height: impl Fn(i64, i64) -> f32) -> Raster {
        let tarmac = (0..256).find(|&t| family(t).is_some_and(|f| f.kind == Kind::Hard)).unwrap() as u8;
        let mut r = Raster { origins: Vec::new(), index: TileMap::default(), height: Vec::new(), surface: Vec::new() };
        for cy in 0..h {
            for cx in 0..w {
                let i = r.slot(cx, cy);
                r.height[i] = height(cx, cy);
                r.surface[i] = tarmac;
            }
        }
        r
    }

    fn flood(raster: &Raster) -> (Road, Vec<f32>, Flood) {
        let noise = Noise { seed: 1 };
        let road = Road::of(raster, noise, Wear::Normal);
        let surface = road.height.clone();
        let flood = Flood::of(&road, &surface, noise);
        (road, surface, flood)
    }

    #[test]
    fn the_speckle_beside_a_road_is_not_road_and_the_road_keeps_its_edges() {
        // A road 6 m wide (24 cells) across the raster, a verge of every other cell beside it (overlapping layers).
        let mut r = raster(80, 60, |_, _| 0.0);
        for cy in (0..18).chain(42..60) {
            for cx in 0..80 {
                if (cx + cy * 3) % 2 == 0 || cy % 3 != 0 {
                    let i = r.find(cx, cy).unwrap();
                    r.surface[i] = 0;
                }
            }
        }
        let drawn: Vec<bool> = r.surface.iter().map(|&s| is_road(s)).collect();
        let kept = coherent(&r, drawn);
        let at = |cx, cy| kept[r.find(cx, cy).unwrap()];
        assert!(
            (1..79).all(|cx| (18..42).all(|cy| at(cx, cy))),
            "the road whole, its edges too (its ends but corners)"
        );
        let verge = (0..80).flat_map(|cx| (0..18).chain(42..60).map(move |cy| (cx, cy))).filter(|&(x, y)| at(x, y));
        assert_eq!(verge.count(), 0, "no speckle kept");
    }

    #[test]
    fn a_bowl_fills_to_its_lowest_outlet() {
        let r = raster(21, 21, |x, y| ((x - 10).pow(2) + (y - 10).pow(2)) as f32 * 0.001);
        let (road, surface, flood) = flood(&r);
        let rim = (0..road.len()).filter(|&i| road.is_edge(i)).map(|i| flood.level[i]).fold(f32::MAX, f32::min);
        for i in (0..road.len()).filter(|&i| !road.is_edge(i)) {
            assert_eq!(flood.level[i], rim.max(surface[i]));
        }
        assert!(rim >= 0.1, "an outlet holds at least its own height");
    }

    #[test]
    fn a_tilted_plane_holds_no_water_and_its_rain_all_leaves_at_the_edges() {
        let r = raster(30, 12, |x, y| x as f32 * 0.02 + y as f32 * 0.005);
        let (road, surface, flood) = flood(&r);
        assert!((0..road.len()).filter(|&i| !road.is_edge(i)).all(|i| flood.level[i] == surface[i]));
        let length = flood.drainage(&road);
        let out: f32 = (0..road.len()).filter(|&i| road.is_edge(i)).map(|i| length[i] * CELL).sum();
        let total = road.len() as f32 * CELL * CELL;
        assert!((out - total).abs() < 1e-3 * total, "{out} of {total} m2 left the road");
        // The rain gathers toward the low side: the low edge's cells drain more than the high edge's.
        let edge_mean = |x: f32| {
            let cells: Vec<_> = (0..road.len()).filter(|&i| road.is_edge(i) && road.at[i][0] == x).collect();
            cells.iter().map(|&i| length[i]).sum::<f32>() / cells.len() as f32
        };
        assert!(edge_mean(0.5 * CELL) > 5.0 * edge_mean(29.5 * CELL));
    }

    #[test]
    fn gallaway_matches_a_hand_value() {
        // T 0.7 mm = 0.02756 in, L 50 m = 164.04 ft, I 6 mm/h = 0.23622 in/h, S 0.01:
        // 3.38e-3 * 0.67364 * 8.9625 * 0.42683 * 6.9187 = 0.060264 in, less T: 0.032704 in = 0.8307 mm.
        let film = gallaway(0.0007, 50.0, 6.0, 0.01);
        assert!((film - 0.8307e-3).abs() < 0.005e-3, "{film}");
        // A short crowned path drains within the texture: no film above it.
        assert_eq!(gallaway(0.0007, 3.0, 6.0, 0.025), 0.0);
        assert_eq!(gallaway(0.0007, 50.0, 0.0, 0.01), 0.0);
    }

    #[test]
    fn trees_shelter_the_road_beside_them_and_not_beyond_nor_from_far_below() {
        let r = raster(400, 24, |_, _| 0.0);
        let road = Road::of(&r, Noise { seed: 1 }, Wear::Normal);
        // Large trees every 5 m, 6 m off the road's side, along its first 40 m; one far below its 80th m.
        let mut trees: Vec<_> = (0..9).map(|i| ([i as f32 * 5.0, -6.0, 0.0], CROWN_REACH[0])).collect();
        trees.push(([80.0, -6.0, -20.0], CROWN_REACH[0]));
        let s = shelter(&road, &trees);
        let at = |cx: i64, cy: i64| s[road.id[r.find(cx, cy).unwrap()] as usize];
        assert!(at(80, 0) > 0.4, "{}", at(80, 0));
        assert!(at(80, 0) > at(80, 23), "nearer the trees more");
        assert_eq!(at(240, 0), 0.0, "none 20 m past the last");
        assert_eq!(at(320, 0), 0.0, "none from a tree far below");
    }

    #[test]
    fn the_relief_has_ruts_in_the_wheel_tracks() {
        let r = raster(200, 24, |_, _| 0.0);
        let road = Road::of(&r, Noise { seed: 3 }, Wear::Worn);
        // Across the road (6 m), the mean relief peaks near the tracks 0.8 m in from each edge.
        let across = |e: f32| {
            let cells: Vec<_> = (0..road.len()).filter(|&i| (road.edge[i] - e).abs() < 0.13).collect();
            cells.iter().map(|&i| road.relief[i]).sum::<f32>() / cells.len() as f32
        };
        assert!(across(0.875) > across(1.625) + 0.001, "{} {}", across(0.875), across(1.625));
    }
}
