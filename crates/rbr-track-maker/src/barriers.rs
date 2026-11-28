//! Walls, fences and guard rails beside the road from OpenStreetMap (`osm::fetch_barriers`), which the LiDAR cannot
//! tell from a hedge (`notes/track-maker.md`): a stone wall, a wire fence and a bush row are all class 0 returns.
//! - Walls (`wall`, `retaining_wall`, `city_wall`) are extruded strips, their height OSM's `height`, else the lower quartile of
//!   the shrubs they replace (the hedge-like returns on them), else [`WALL`] / [`RETAINING`] / [`CITY`] metres.
//! - Fences are thin posts every [`FENCE_STEP`] m and two wires; guard rails are posts every 4 m and a W-beam at 0.55-0.85 m.
//! - Hedges are not drawn: shrubs are filled along them where the LiDAR's have gaps.
//! - Anything within [`CLEARANCE`] m of the paved strip is moved out of it (up to [`SNAP`] m in) or left out; walls and guard rails within
//!   [`COLLIDE_REACH`] m of the driveline collide; posts and wires never.
use crate::deck::{quad, P};
use crate::lines::tube;
use crate::osm::{Barrier, Way};
use crate::trees::{Kind, TreePlacement};
use rbr_btb_writer::assembly::Corners;
use rbr_btb_writer::geometry::Triangle;
use std::collections::HashMap;

pub use crate::lines::COLLIDE_REACH;
/// A barrier stands at least this far (m) outside the road's paved strip.
pub const CLEARANCE: f64 = 0.3;
/// ... and one mapped up to this far (m) inside the strip is moved out to it.
const SNAP: f64 = 2.;
/// Default heights (m) when neither OSM nor the shrubs say.
const WALL: f64 = 1.2;
const RETAINING: f64 = 1.5;
const CITY: f64 = 2.;
/// Shrubs this close (m) to a wall or fence are the barrier's own returns.
pub const SHRUB_REACH: f64 = 2.5;
/// Survey and OSM fences are field fences: thin posts far apart (the video's electric and sheep wire, posts 5-8 m apart) and two wires.
const FENCE_STEP: f64 = 5.;
const FENCE_POST: f64 = 0.025;
const FENCE_WIRES: [f64; 2] = [0.55, 1.0];
const RAIL_STEP: f64 = 2.;
/// A fence wire's ribbon height (m): 3 cm read as white rails from the road (PICC's fences, km 4.3-4.9), the video's are
/// thin wire on wooden posts, as the pasture fences' 6 mm.
const WIRE: f64 = 0.008;
/// A wall's coping: this much (m) taller than the wall and wider each side; a gate pillar's width, rise over the wall and cap.
const COPING: (f64, f64) = (0.1, 0.06);
const PILLAR: (f64, f64, f64) = (0.6, 0.5, 0.12);
/// A wall of at least this length (m) gets a pillar at each end that no other wall meets.
const PILLAR_WALL: f64 = 6.;
/// A wall's piers stand every this many stations ([`RAIL_STEP`] m apart).
const PIER_EVERY: usize = 4;

/// The drawn faces by material and the collision faces.
#[derive(Default)]
pub struct Drawn {
    pub stone: Vec<Triangle>,
    /// The stone photo's coordinates (metres along and up) of each of `stone`.
    pub stone_layers: Vec<Corners>,
    pub post: Vec<Triangle>,
    pub steel: Vec<Triangle>,
    /// Fence wires: dark and thin, apart from the rails' steel.
    pub wire: Vec<Triangle>,
    pub collision: Vec<Triangle>,
    /// A guard rail's beam and posts with UVs into the rail atlas ([`RAIL_STEEL_UV`], [`RAIL_WOOD_UV`]), in place of
    /// `steel` and `post` when the build textures the listed rails.
    pub beam_uv: Vec<Triangle>,
    pub post_uv: Vec<Triangle>,
}

/// Tarnished galvanised steel in the `guardrail_and_terminal` atlas (its base colour map, v = 0 at the top): the beam's
/// UVs run in this subrect, repeating every [`RAIL_REPEAT`] m along the rail.
pub const RAIL_STEEL_UV: [f32; 4] = [0., 0.02, 1., 0.45];
/// Weathered wood in the same atlas: the rail posts' UVs run in this subrect.
pub const RAIL_WOOD_UV: [f32; 4] = [0., 0.68, 0.12, 0.78];
/// The beam's texture repeats every this many metres (about the model's 4.3 m panel).
const RAIL_REPEAT: f64 = 4.;
/// The guard rail model's id in the props index (a texture source only; the rails stay procedural lines).
pub const RAIL_MODEL: &str = "sketchfab/guardrail_and_terminal";

/// A guard rail read off the video (`--guardrails`): route metres `from` to `to` on one side of the travel direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rail {
    pub from: f64,
    pub to: f64,
    pub right: bool,
    pub yellow: bool,
}

/// A hand-listed rail stands at least this far (m) outside the paved strip.
pub const RAIL_CLEARANCE: f64 = 1.2;

/// The rails of `{"guardrails":[{"from":M,"to":M,"side":"left|right","yellow":bool}]}`.
pub fn rails_from_json(text: &str) -> Result<Vec<Rail>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    json["guardrails"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let (from, to) = (r["from"].as_f64(), r["to"].as_f64());
            let right = match r["side"].as_str() {
                Some("right") => true,
                Some("left") => false,
                _ => return Err(format!("guard rail {r}: side must be left or right")),
            };
            match (from, to) {
                (Some(from), Some(to)) if to > from => {
                    Ok(Rail { from, to, right, yellow: r["yellow"].as_bool().unwrap_or(false) })
                }
                _ => Err(format!("guard rail {r}: needs from < to in route metres")),
            }
        })
        .collect()
}

/// The stations of the driveline (`points` with `at` its distance, `start` the route metre of `at` 0) between route metres `from`
/// and `to`, each stepped out sideways (right of travel when `right`) until it is `min` m outside the paved strip.
fn side_line(
    (from, to, right): (f64, f64, bool),
    points: &[[f64; 2]],
    at: &[f64],
    start: f64,
    clear: &dyn Fn(f64, f64) -> f64,
    min: f64,
) -> Vec<[f64; 2]> {
    (1..points.len().saturating_sub(1))
        .filter(|&i| (from..=to).contains(&(at[i] + start)))
        .filter_map(|i| {
            let (a, b) = (points[i - 1], points[i + 1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            let (t, side) = ([(b[0] - a[0]) / l, (b[1] - a[1]) / l], if right { -1. } else { 1. });
            let out = [-t[1] * side, t[0] * side];
            let p = points[i];
            (0..48)
                .map(|k| f64::from(k) * 0.25)
                .find(|k| clear(p[0] + out[0] * k, p[1] + out[1] * k) >= min)
                .map(|k| [p[0] + out[0] * k, p[1] + out[1] * k])
        })
        .collect()
}

/// The rails as guard rail ways: each station of the driveline (`points` with `at` its distance, `from` the route metre of
/// `at` 0) between a rail's ends is stepped out sideways until it is [`RAIL_CLEARANCE`] m outside the paved strip.
pub fn rail_ways(
    rails: &[Rail],
    points: &[[f64; 2]],
    at: &[f64],
    from: f64,
    clear: &dyn Fn(f64, f64) -> f64,
) -> Vec<(Rail, Way)> {
    rails
        .iter()
        .map(|r| {
            let line = side_line((r.from, r.to, r.right), points, at, from, clear, RAIL_CLEARANCE);
            (*r, Way { id: 0, kind: Barrier::GuardRail, line, height: None, half: None })
        })
        .filter(|(_, w)| w.line.len() >= 2)
        .collect()
}

/// A pasture fence read off the video (`--fences`): route metres `from` to `to` on one side of the travel direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fence {
    pub from: f64,
    pub to: f64,
    pub right: bool,
    pub concrete: bool,
}

/// A hand-listed fence stands at least this far (m) outside the paved strip.
pub const FENCE_CLEARANCE: f64 = 1.2;
/// Posts stand about this far (m) apart, none within [`SIDE_ROAD_GAP`] m of a side road's stub.
pub const POST_STEP: f64 = 3.5;
pub const SIDE_ROAD_GAP: f64 = 6.;
const POST_HEIGHT: f64 = 1.2;
const PASTURE_WIRES: [f64; 3] = [0.4, 0.75, 1.1];

/// The fences of `{"fences":[{"from":M,"to":M,"side":"left|right","posts":"wood|concrete"}]}`.
pub fn fences_from_json(text: &str) -> Result<Vec<Fence>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    json["fences"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let right = match f["side"].as_str() {
                Some("right") => true,
                Some("left") => false,
                _ => return Err(format!("fence {f}: side must be left or right")),
            };
            let concrete = match f["posts"].as_str() {
                None | Some("wood") => false,
                Some("concrete") => true,
                _ => return Err(format!("fence {f}: posts must be wood or concrete")),
            };
            match (f["from"].as_f64(), f["to"].as_f64()) {
                (Some(from), Some(to)) if to > from => Ok(Fence { from, to, right, concrete }),
                _ => Err(format!("fence {f}: needs from < to in route metres")),
            }
        })
        .collect()
}

/// Each fence's line along the driveline ([`FENCE_CLEARANCE`] m outside the paved strip), as [`rail_ways`] steps rails.
pub fn fence_lines(
    fences: &[Fence],
    points: &[[f64; 2]],
    at: &[f64],
    from: f64,
    clear: &dyn Fn(f64, f64) -> f64,
) -> Vec<(Fence, Vec<[f64; 2]>)> {
    fences
        .iter()
        .map(|f| (*f, side_line((f.from, f.to, f.right), points, at, from, clear, FENCE_CLEARANCE)))
        .filter(|(_, l)| l.len() >= 2)
        .collect()
}

/// Post-and-wire fences along `lines`: a post every [`POST_STEP`] m (none where `skip` says so) and three wires between
/// neighbouring posts, in `post` and `steel`; posts within [`COLLIDE_REACH`] m of the driveline (`reach`) collide, wires never.
pub fn pasture(
    lines: &[Vec<[f64; 2]>],
    concrete: bool,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    reach: &dyn Fn(f64, f64) -> f64,
    skip: &dyn Fn([f64; 2]) -> bool,
    wall: u32,
) -> Drawn {
    pasture_with(lines, (concrete, POST_HEIGHT, Infill::Wires), ground, reach, skip, wall)
}

/// What fills a fence between its posts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Infill {
    /// Three wires.
    Wires,
    /// Wire mesh: a wire every [`MESH_STEP`] m.
    Mesh,
    /// Upright wooden pickets and two rails.
    Pickets,
}

const MESH_STEP: f64 = 0.12;
const PICKET_STEP: f64 = 0.14;

/// [`pasture`] with the posts' material `(concrete, height, infill)` chosen: the picket fence's slats go to `post`, the mesh's wires
/// to `steel`.
pub fn pasture_with(
    lines: &[Vec<[f64; 2]>],
    (concrete, height, infill): (bool, f64, Infill),
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    reach: &dyn Fn(f64, f64) -> f64,
    skip: &dyn Fn([f64; 2]) -> bool,
    wall: u32,
) -> Drawn {
    let (radius, half) = if concrete { (0.071, 0.05) } else { (0.064, 0.045) };
    let wires = if height == POST_HEIGHT { PASTURE_WIRES } else { PASTURE_WIRES.map(|w| w * height / POST_HEIGHT) };
    let mut out = Drawn::default();
    for line in lines {
        let posts: Vec<Option<P>> = stations(line, POST_STEP)
            .into_iter()
            .map(|p| if skip(p) { None } else { ground(p[0], p[1]).map(|z| [p[0], p[1], z]) })
            .collect();
        for p in posts.iter().flatten() {
            tube(&mut out.post, [p[0], p[1], p[2] - 0.15], [p[0], p[1], p[2] + height], radius, radius, 4, true, None);
            if reach(p[0], p[1]) <= COLLIDE_REACH {
                let (a, b) = ([p[0] - half, p[1]], [p[0] + half, p[1]]);
                prism(&mut out.collision, a, b, [p[2] - 0.1; 2], [p[2] + height; 2], half, Some(wall));
            }
        }
        for s in posts.windows(2) {
            let (Some(a), Some(b)) = (s[0], s[1]) else { continue };
            match infill {
                Infill::Wires => {
                    for h in wires {
                        tube(
                            &mut out.steel,
                            [a[0], a[1], a[2] + h],
                            [b[0], b[1], b[2] + h],
                            0.006,
                            0.006,
                            3,
                            false,
                            None,
                        );
                    }
                }
                Infill::Mesh => {
                    let rows = ((height - 0.1) / MESH_STEP).floor() as usize;
                    for k in 0..=rows {
                        let h = 0.1 + k as f64 * MESH_STEP;
                        tube(
                            &mut out.steel,
                            [a[0], a[1], a[2] + h],
                            [b[0], b[1], b[2] + h],
                            0.004,
                            0.004,
                            3,
                            false,
                            None,
                        );
                    }
                }
                Infill::Pickets => {
                    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                    let (d, count) = ([(b[0] - a[0]) / l, (b[1] - a[1]) / l], (l / PICKET_STEP).floor() as usize);
                    for k in 1..count {
                        let t = k as f64 * l / count as f64;
                        let z = a[2] + (b[2] - a[2]) * t / l;
                        let (c0, c1) = (
                            [a[0] + d[0] * (t - 0.035), a[1] + d[1] * (t - 0.035)],
                            [a[0] + d[0] * (t + 0.035), a[1] + d[1] * (t + 0.035)],
                        );
                        ribbon(&mut out.post, [c0[0], c0[1], z], [c1[0], c1[1], z], 0., height * 0.95);
                    }
                    for h in [0.25, height - 0.3] {
                        ribbon(&mut out.post, a, b, h, h + 0.07);
                    }
                }
            }
        }
    }
    out
}

type Segments = HashMap<(i64, i64), Vec<(usize, [f64; 2], [f64; 2])>>;

fn segments(ways: &[Way], keep: impl Fn(Barrier) -> bool) -> Segments {
    let mut cells: Segments = HashMap::new();
    let cell = |v: f64| (v / 4.).floor() as i64;
    for (i, w) in ways.iter().enumerate().filter(|(_, w)| keep(w.kind)) {
        for s in w.line.windows(2) {
            for x in cell(s[0][0].min(s[1][0]) - SHRUB_REACH)..=cell(s[0][0].max(s[1][0]) + SHRUB_REACH) {
                for y in cell(s[0][1].min(s[1][1]) - SHRUB_REACH)..=cell(s[0][1].max(s[1][1]) + SHRUB_REACH) {
                    cells.entry((x, y)).or_default().push((i, s[0], s[1]));
                }
            }
        }
    }
    cells
}

fn distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0. { ((q[0] * d[0] + q[1] * d[1]) / l2).clamp(0., 1.) } else { 0. };
    (q[0] - t * d[0]).hypot(q[1] - t * d[1])
}

/// Drops the shrubs within [`SHRUB_REACH`] of a wall or fence and gives each wall without a tagged height the median
/// height of those it lost (3 or more, between 0.8 and 2.5 m). Returns how many went.
pub fn drop_shrubs(placements: &mut Vec<TreePlacement>, ways: &mut [Way]) -> usize {
    let cells = segments(ways, |k| k != Barrier::Hedge && k != Barrier::GuardRail);
    let mut lost: HashMap<usize, Vec<f64>> = HashMap::new();
    let before = placements.len();
    placements.retain(|t| {
        if t.kind != Kind::Shrub {
            return true;
        }
        let hit = cells
            .get(&((t.e / 4.).floor() as i64, (t.n / 4.).floor() as i64))
            .into_iter()
            .flatten()
            .find(|(_, a, b)| distance([t.e, t.n], *a, *b) <= SHRUB_REACH);
        if let Some((i, ..)) = hit {
            lost.entry(*i).or_default().push(t.height);
        }
        hit.is_none()
    });
    for (i, mut heights) in lost {
        let w = &mut ways[i];
        if w.height.is_none() && w.kind != Barrier::Fence && heights.len() >= 3 {
            heights.sort_by(f64::total_cmp);
            w.height = Some(heights[heights.len() / 4].clamp(0.8, 2.));
        }
    }
    before - placements.len()
}

/// Adds a shrub every 1.2 m along each hedge way where `wanted(e, n)` and no shrub stands within 1.2 m. Returns how many.
pub fn fill_hedges(
    placements: &mut Vec<TreePlacement>,
    ways: &[Way],
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    wanted: &dyn Fn(f64, f64) -> bool,
) -> usize {
    const GAP: f64 = 1.2;
    let cell = |v: f64| (v / 2.).floor() as i64;
    let mut grid: HashMap<(i64, i64), Vec<[f64; 2]>> = HashMap::new();
    for t in placements.iter().filter(|t| t.kind == Kind::Shrub) {
        grid.entry((cell(t.e), cell(t.n))).or_default().push([t.e, t.n]);
    }
    let taken = |grid: &HashMap<(i64, i64), Vec<[f64; 2]>>, p: [f64; 2]| {
        (cell(p[0]) - 1..=cell(p[0]) + 1).any(|x| {
            (cell(p[1]) - 1..=cell(p[1]) + 1)
                .any(|y| grid.get(&(x, y)).into_iter().flatten().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < GAP * 0.8))
        })
    };
    let mut added = 0;
    for w in ways.iter().filter(|w| w.kind == Barrier::Hedge) {
        for p in stations(&w.line, GAP) {
            if !wanted(p[0], p[1]) || taken(&grid, p) {
                continue;
            }
            let Some(z) = ground(p[0], p[1]) else { continue };
            placements.push(TreePlacement {
                e: p[0],
                n: p[1],
                ground_z: z,
                height: 1.4,
                crown_radius: 0.9,
                kind: Kind::Shrub,
                fill: false,
                cover: Default::default(),
            });
            grid.entry((cell(p[0]), cell(p[1]))).or_default().push(p);
            added += 1;
        }
    }
    added
}

/// Points along `line` every `step` metres or a little less, both ends included.
pub(crate) fn stations(line: &[[f64; 2]], step: f64) -> Vec<[f64; 2]> {
    let len = |k: usize| (line[k + 1][0] - line[k][0]).hypot(line[k + 1][1] - line[k][1]);
    let length: f64 = (0..line.len() - 1).map(len).sum();
    let n = ((length / step).ceil() as usize).max(1);
    let (mut out, mut walked, mut k) = (Vec::with_capacity(n + 1), 0., 0);
    for i in 0..=n {
        let target = length * i as f64 / n as f64;
        while k + 2 < line.len() && walked + len(k) < target {
            walked += len(k);
            k += 1;
        }
        let (a, b) = (line[k], line[k + 1]);
        let t = ((target - walked) / len(k).max(1e-9)).clamp(0., 1.);
        out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
    }
    out
}

const UV: [[f32; 2]; 4] = [[0.5, 0.5]; 4];

/// A box along `a` to `b` (feet and tops at its two ends), `half` m to each side: both sides and the top.
fn prism(out: &mut Vec<Triangle>, a: [f64; 2], b: [f64; 2], feet: [f64; 2], tops: [f64; 2], half: f64, m: Option<u32>) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
    let at = |p: [f64; 2], s: f64, z: f64| [p[0] + n[0] * half * s, p[1] + n[1] * half * s, z];
    for s in [1., -1.] {
        out.extend(quad(
            [at(a, s, feet[0]), at(b, s, feet[1]), at(b, s, tops[1]), at(a, s, tops[0])],
            UV,
            [n[0] * s, n[1] * s, 0.],
            m,
        ));
    }
    out.extend(quad(
        [at(a, 1., tops[0]), at(b, 1., tops[1]), at(b, -1., tops[1]), at(a, -1., tops[0])],
        UV,
        [0., 0., 1.],
        m,
    ));
}

/// A thin upright band from `a` to `b` between heights `lo` and `hi` over the ground, seen from both sides.
fn ribbon(out: &mut Vec<Triangle>, a: P, b: P, lo: f64, hi: f64) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l, 0.];
    let corners = [[a[0], a[1], a[2] + lo], [b[0], b[1], b[2] + lo], [b[0], b[1], b[2] + hi], [a[0], a[1], a[2] + hi]];
    out.extend(quad(corners, UV, n, None));
    out.extend(quad(corners, UV, n.map(|v| -v), None));
}

/// A guard rail's beam from `a` to `b` between heights `lo` and `hi`, with UVs into [`RAIL_STEEL_UV`]: u runs in
/// repeats of [`RAIL_REPEAT`] m from `walked`, v across the beam. `walked` gains the segment's length.
fn ribbon_uv(out: &mut Vec<Triangle>, a: P, b: P, lo: f64, hi: f64, walked: &mut f64) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l, 0.];
    let [u0, v0, u1, v1] = RAIL_STEEL_UV;
    let u = |d: f64| u0 + (u1 - u0) * ((*walked + d) / RAIL_REPEAT) as f32;
    let v = |z: f64| v0 + (v1 - v0) * ((z - lo) / (hi - lo)) as f32;
    let corners = [[a[0], a[1], a[2] + lo], [b[0], b[1], b[2] + lo], [b[0], b[1], b[2] + hi], [a[0], a[1], a[2] + hi]];
    let uvs = [[u(0.), v(lo)], [u(l), v(lo)], [u(l), v(hi)], [u(0.), v(hi)]];
    out.extend(quad(corners, uvs, n, None));
    out.extend(quad(corners, uvs, n.map(|v| -v), None));
    *walked += l;
}

/// A guard rail's post at `p`: a 4-sided tapered shaft like [`post`] 0.8 m high, with UVs into [`RAIL_WOOD_UV`].
fn post_uv(out: &mut Vec<Triangle>, p: P) {
    let [u0, v0, u1, v1] = RAIL_WOOD_UV;
    let n = 4;
    for k in 0..n {
        let corner = |s: usize, z: f64| {
            let a = std::f64::consts::TAU * s as f64 / n as f64;
            // The shaft tapers like `post`'s: 0.05 at the foot, 0.04 at the top.
            let r = 0.05 - 0.01 * ((z + 0.15) / 0.95);
            [p[0] + r * a.cos(), p[1] + r * a.sin(), p[2] + z]
        };
        let uv = |s: usize, z: f64| [u0 + (u1 - u0) * s as f32 / n as f32, v0 + (v1 - v0) * ((z + 0.15) / 0.95) as f32];
        let c = [corner(k, -0.15), corner(k + 1, -0.15), corner(k + 1, 0.8), corner(k, 0.8)];
        let u = [uv(k, -0.15), uv(k + 1, -0.15), uv(k + 1, 0.8), uv(k, 0.8)];
        let a = std::f64::consts::TAU * (k as f64 + 0.5) / n as f64;
        out.extend(quad(c, u, [a.cos(), a.sin(), 0.], None));
    }
}

/// A stone box between `a` and `b` (feet and tops at its ends, `s0` and `s1` metres along the wall for the photo), `half` m to each
/// side, with ends when `ends`: its faces and their photo coordinates go to `out`. The photo's height origin is a multiple of 30 m.
#[allow(clippy::too_many_arguments)]
fn block(
    out: &mut Drawn,
    a: [f64; 2],
    b: [f64; 2],
    s: [f64; 2],
    feet: [f64; 2],
    tops: [f64; 2],
    half: f64,
    ends: bool,
) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let (d, n) = ([(b[0] - a[0]) / l, (b[1] - a[1]) / l], [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]);
    let base = 30. * (feet[0].min(feet[1]) / 30.).floor();
    let at = |p: [f64; 2], k: f64, z: f64| [p[0] + n[0] * half * k, p[1] + n[1] * half * k, z];
    let up = |z: f64| (z - base) as f32;
    let mut face = |corners: [P; 4], uv: [[f32; 2]; 4], outward: P| {
        out.stone.extend(quad(corners, UV, outward, None));
        out.stone_layers.extend(quad(corners, uv, outward, None).map(|t| Corners { uv: t.uv, weights: [[0; 3]; 3] }));
    };
    for k in [1., -1.] {
        let uv = [
            [s[0] as f32, up(feet[0])],
            [s[1] as f32, up(feet[1])],
            [s[1] as f32, up(tops[1])],
            [s[0] as f32, up(tops[0])],
        ];
        face(
            [at(a, k, feet[0]), at(b, k, feet[1]), at(b, k, tops[1]), at(a, k, tops[0])],
            uv,
            [n[0] * k, n[1] * k, 0.],
        );
    }
    let w = (2. * half) as f32;
    let uv = [[s[0] as f32, 0.], [s[1] as f32, 0.], [s[1] as f32, w], [s[0] as f32, w]];
    face([at(a, 1., tops[0]), at(b, 1., tops[1]), at(b, -1., tops[1]), at(a, -1., tops[0])], uv, [0., 0., 1.]);
    if ends {
        for (p, z, k) in [(a, tops[0], -1.), (b, tops[1], 1.)] {
            let f = if k < 0. { feet[0] } else { feet[1] };
            let m = [p[0], p[1]];
            let uv = [[0., up(f)], [w, up(f)], [w, up(z)], [0., up(z)]];
            face([at(m, 1., f), at(m, -1., f), at(m, -1., z), at(m, 1., z)], uv, [d[0] * k, d[1] * k, 0.]);
        }
    }
}

/// A gate pillar at `p` (ground `z`) on a wall of height `h` running along `dir`, and its cap.
fn pillar(out: &mut Drawn, p: [f64; 2], dir: [f64; 2], z: f64, h: f64, drop: f64) {
    let along = |t: f64| [p[0] + dir[0] * t, p[1] + dir[1] * t];
    let rise = h + PILLAR.1;
    for (r, lo, hi) in [(PILLAR.0 / 2., -drop, rise), (PILLAR.0 / 2. + 0.07, rise, rise + PILLAR.2)] {
        block(out, along(-r), along(r), [0., 2. * r], [z + lo; 2], [z + hi; 2], r, true);
    }
}

/// A pier on a wall's face every [`PIER_EVERY`] stations: a column a little proud of the wall, with its own cap.
fn pier(out: &mut Drawn, p: [f64; 2], dir: [f64; 2], z: f64, h: f64, drop: f64) {
    let along = |t: f64| [p[0] + dir[0] * t, p[1] + dir[1] * t];
    for (r, half, lo, hi) in [(0.25, 0.3, -drop, h + 0.1), (0.3, 0.35, h + 0.1, h + 0.18)] {
        block(out, along(-r), along(r), [0., 2. * r], [z + lo; 2], [z + hi; 2], half, true);
    }
}

fn post(out: &mut Vec<Triangle>, p: P, height: f64, radius: f64) {
    tube(out, [p[0], p[1], p[2] - 0.15], [p[0], p[1], p[2] + height], radius, radius * 0.8, 4, false, None);
}

/// A point mapped on the paved strip's edge, or a little inside it (the fitted road and OSM disagree by a metre or
/// two), is moved out to `min` m outside it; one deeper in is dropped.
pub(crate) fn settle(p: [f64; 2], clear: &dyn Fn(f64, f64) -> f64, min: f64) -> Option<[f64; 2]> {
    let c = clear(p[0], p[1]);
    if c >= min {
        return Some(p);
    }
    if c < -SNAP {
        return None;
    }
    let g = [clear(p[0] + 0.5, p[1]) - clear(p[0] - 0.5, p[1]), clear(p[0], p[1] + 0.5) - clear(p[0], p[1] - 0.5)];
    let l = g[0].hypot(g[1]);
    if l < 1e-6 {
        return None;
    }
    let k = (min - c) / l;
    Some([p[0] + g[0] * k, p[1] + g[1] * k])
}

/// The barriers of `ways` on `ground`: `clear(e, n)` is a point's distance outside the paved strip, `reach(e, n)` its
/// distance to the driveline; collision faces carry surface `wall`. With `textured_rails` a guard rail's beam and posts
/// carry UVs into the rail atlas ([`Drawn::beam_uv`], [`Drawn::post_uv`]) instead of flat `steel` and `post`.
pub fn build(
    ways: &[Way],
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    clear: &dyn Fn(f64, f64) -> f64,
    reach: &dyn Fn(f64, f64) -> f64,
    wall: u32,
    textured_rails: bool,
) -> Drawn {
    let mut out = Drawn::default();
    let is_wall = |k: Barrier| matches!(k, Barrier::Wall | Barrier::RetainingWall | Barrier::CityWall);
    let ends: Vec<(usize, [f64; 2])> = ways
        .iter()
        .enumerate()
        .filter(|(_, w)| is_wall(w.kind))
        .flat_map(|(i, w)| w.line.first().into_iter().chain(w.line.last()).map(move |p| (i, *p)))
        .collect();
    for (wi, w) in ways.iter().enumerate() {
        let step = match w.kind {
            Barrier::Hedge => continue,
            Barrier::Fence => FENCE_STEP,
            _ => RAIL_STEP,
        };
        let points: Vec<Option<P>> = stations(&w.line, step)
            .into_iter()
            .map(|p| {
                let p = settle(p, clear, CLEARANCE)?;
                ground(p[0], p[1]).map(|z| [p[0], p[1], z])
            })
            .collect();
        if w.kind == Barrier::Wall && w.line.len() >= 2 {
            let length: f64 = w.line.windows(2).map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1])).sum();
            let h = w.height.unwrap_or(WALL);
            for (k, p) in [(0, points.first()), (1, points.last())] {
                let Some(Some(p)) = p else { continue };
                let q = if k == 0 { points[1] } else { points[points.len().saturating_sub(2)] };
                let end = if k == 0 { w.line[0] } else { w.line[w.line.len() - 1] };
                let met = ends.iter().any(|&(j, e)| j != wi && (e[0] - end[0]).hypot(e[1] - end[1]) < 0.5);
                if length < PILLAR_WALL || met {
                    continue;
                }
                let Some(q) = q else { continue };
                let l = (q[0] - p[0]).hypot(q[1] - p[1]).max(1e-9);
                pillar(&mut out, [p[0], p[1]], [(q[0] - p[0]) / l, (q[1] - p[1]) / l], p[2], h, 0.3);
            }
        }
        if w.kind == Barrier::Wall {
            let h = w.height.unwrap_or(WALL);
            for i in (PIER_EVERY..points.len().saturating_sub(1)).step_by(PIER_EVERY) {
                let (Some(p), Some(q)) = (points[i], points[i + 1]) else { continue };
                let l = (q[0] - p[0]).hypot(q[1] - p[1]).max(1e-9);
                pier(&mut out, [p[0], p[1]], [(q[0] - p[0]) / l, (q[1] - p[1]) / l], p[2], h, 0.3);
            }
        }
        let near = |a: P, b: P| reach((a[0] + b[0]) / 2., (a[1] + b[1]) / 2.) <= COLLIDE_REACH;
        let mut rail_walked = 0.;
        for (i, p) in points.iter().enumerate() {
            match (w.kind, p) {
                (Barrier::Fence, Some(p)) => post(&mut out.post, *p, FENCE_WIRES[1] + 0.1, FENCE_POST),
                (Barrier::GuardRail, Some(p)) if i % 2 == 0 => {
                    if textured_rails {
                        post_uv(&mut out.post_uv, *p);
                    } else {
                        post(&mut out.post, *p, 0.8, 0.05);
                    }
                }
                _ => {}
            }
        }
        let mut walked = 0.;
        for s in points.windows(2) {
            let (Some(a), Some(b)) = (s[0], s[1]) else { continue };
            let (a2, b2) = ([a[0], a[1]], [b[0], b[1]]);
            match w.kind {
                Barrier::Fence => {
                    for h in FENCE_WIRES {
                        ribbon(&mut out.wire, a, b, h, h + WIRE);
                    }
                }
                Barrier::GuardRail => {
                    if textured_rails {
                        ribbon_uv(&mut out.beam_uv, a, b, 0.55, 0.85, &mut rail_walked);
                    } else {
                        ribbon(&mut out.steel, a, b, 0.55, 0.85);
                    }
                    if near(a, b) {
                        let (feet, tops) = ([a[2] - 0.1, b[2] - 0.1], [a[2] + 0.9, b[2] + 0.9]);
                        prism(&mut out.collision, a2, b2, feet, tops, 0.15, Some(wall));
                    }
                }
                kind => {
                    let (default, drop, half) = match kind {
                        Barrier::RetainingWall => (RETAINING, 0.8, 0.25),
                        Barrier::CityWall => (CITY, 0.3, 0.4),
                        _ => (WALL, 0.3, 0.2),
                    };
                    let half = w.half.unwrap_or(half);
                    let h = w.height.unwrap_or(default);
                    let (feet, tops) = ([a[2] - drop, b[2] - drop], [a[2] + h, b[2] + h]);
                    let s = [walked, walked + (b2[0] - a2[0]).hypot(b2[1] - a2[1])];
                    block(&mut out, a2, b2, s, feet, tops, half, false);
                    if w.kind == Barrier::Wall {
                        let cap = [a[2] + h - 0.02, b[2] + h - 0.02];
                        block(
                            &mut out,
                            a2,
                            b2,
                            s,
                            cap,
                            [cap[0] + COPING.0 + 0.02, cap[1] + COPING.0 + 0.02],
                            half + COPING.1,
                            false,
                        );
                    }
                    walked = s[1];
                    if near(a, b) {
                        prism(&mut out.collision, a2, b2, feet, tops, half, Some(wall));
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(kind: Barrier, line: &[[f64; 2]]) -> Way {
        Way { id: 1, kind, line: line.to_vec(), height: None, half: None }
    }

    fn flat(_: f64, _: f64) -> Option<f64> {
        Some(10.)
    }

    fn shrub(e: f64, n: f64, height: f64) -> TreePlacement {
        TreePlacement {
            e,
            n,
            ground_z: 10.,
            height,
            crown_radius: 1.,
            kind: Kind::Shrub,
            fill: false,
            cover: Default::default(),
        }
    }

    #[test]
    fn shrubs_on_a_wall_go_and_give_it_their_height_those_on_a_hedge_stay() {
        let mut ways = vec![way(Barrier::Wall, &[[0., 0.], [20., 0.]]), way(Barrier::Hedge, &[[0., 10.], [20., 10.]])];
        let mut placements: Vec<_> = (0..5).map(|i| shrub(f64::from(i) * 4. + 1., 0.5, 1.9)).collect();
        placements.extend((0..5).map(|i| shrub(f64::from(i) * 4. + 1., 10.4, 1.4)));
        placements.push(shrub(5., 3., 1.));
        assert_eq!(drop_shrubs(&mut placements, &mut ways), 5);
        assert_eq!(placements.len(), 6);
        assert_eq!(ways[0].height, Some(1.9));
    }

    #[test]
    fn a_hedge_is_filled_only_where_it_has_gaps() {
        let ways = vec![way(Barrier::Hedge, &[[0., 0.], [12., 0.]])];
        let mut placements = vec![shrub(6., 0., 1.)];
        let added = fill_hedges(&mut placements, &ways, &flat, &|_, _| true);
        assert!((7..=11).contains(&added), "{added}");
        assert_eq!(fill_hedges(&mut placements, &ways, &flat, &|_, _| false), 0);
    }

    #[test]
    fn a_rail_list_reads_and_a_rail_stands_off_the_strip_on_its_side() {
        let rails = rails_from_json(
            r#"{"guardrails":[{"from":10,"to":30,"side":"right","yellow":true},{"from":0,"to":5,"side":"left"}]}"#,
        )
        .unwrap();
        assert_eq!(rails.len(), 2);
        assert!(rails[0].right && rails[0].yellow && !rails[1].yellow);
        assert!(rails_from_json(r#"{"guardrails":[{"from":9,"to":3,"side":"left"}]}"#).is_err());
        // A road along +e, strip 3 m either side of n = 0: right is -n.
        let points: Vec<[f64; 2]> = (0..50).map(|i| [f64::from(i), 0.]).collect();
        let at: Vec<f64> = (0..50).map(f64::from).collect();
        let clear = |_: f64, n: f64| n.abs() - 3.;
        let ways = rail_ways(&rails[..1], &points, &at, 100., &clear);
        assert!(ways.is_empty(), "the rail is outside the stretch");
        let ways = rail_ways(&rails[..1], &points, &at, 0., &clear);
        let line = &ways[0].1.line;
        assert!(line.iter().all(|p| p[1] < -4.1 && p[1] > -4.5), "{line:?}");
        assert_eq!((line.first().unwrap()[0], line.last().unwrap()[0]), (10., 30.));
    }

    #[test]
    fn a_fence_list_reads_and_posts_stand_every_3_5_m_off_the_strip_skipping_side_roads() {
        let fences = fences_from_json(
            r#"{"fences":[{"from":10,"to":40,"side":"left","posts":"concrete"},{"from":0,"to":9,"side":"right"}]}"#,
        )
        .unwrap();
        assert!(fences[0].concrete && !fences[0].right && !fences[1].concrete && fences[1].right);
        assert!(fences_from_json(r#"{"fences":[{"from":1,"to":9,"side":"left","posts":"steel"}]}"#).is_err());
        assert!(fences_from_json(r#"{"fences":[{"from":9,"to":3,"side":"left"}]}"#).is_err());
        let points: Vec<[f64; 2]> = (0..50).map(|i| [f64::from(i), 0.]).collect();
        let at: Vec<f64> = (0..50).map(f64::from).collect();
        let clear = |_: f64, n: f64| n.abs() - 3.;
        let lines = fence_lines(&fences, &points, &at, 0., &clear);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].1.iter().all(|p| p[1] > 4.1 && p[1] < 4.5), "{:?}", lines[0].1);
        let line = vec![lines[0].1.clone()];
        let all = pasture(&line, true, &flat, &|_, _| 5., &|_| false, 7);
        let xs = stations(&line[0], POST_STEP);
        assert!(xs.windows(2).all(|w| (w[1][0] - w[0][0]) > 3. && (w[1][0] - w[0][0]) <= POST_STEP + 1e-9));
        assert_eq!(all.post.len(), xs.len() * 16, "a capped 4-sided post is 16 faces");
        assert_eq!(all.steel.len(), (xs.len() - 1) * 3 * 6);
        assert_eq!(all.collision.len(), xs.len() * 6);
        let gap = pasture(&line, true, &flat, &|_, _| 50., &|p| (p[0] - 25.).abs() < SIDE_ROAD_GAP, 7);
        assert!(gap.collision.is_empty());
        assert!(gap.post.len() < all.post.len() && gap.steel.len() < all.steel.len());
    }

    #[test]
    fn walls_fences_and_rails_are_drawn_off_the_road_and_collide_when_near() {
        let ways = vec![
            way(Barrier::Wall, &[[0., 0.], [20., 0.]]),
            way(Barrier::Fence, &[[0., 5.], [20., 5.]]),
            way(Barrier::GuardRail, &[[0., 8.], [20., 8.]]),
        ];
        let near = build(&ways, &flat, &|_, _| 5., &|_, _| 5., 7, false);
        assert_eq!(near.stone.len(), 12 * 10 + 2 * 20 + 20 * 2);
        assert!(!near.post.is_empty() && !near.steel.is_empty());
        assert!(near.collision.iter().all(|t| t.material == Some(7)));
        assert_eq!(near.collision.len(), 6 * 10 + 6 * 10);
        let far = build(&ways, &flat, &|_, _| 5., &|_, _| 50., 7, false);
        assert!(far.collision.is_empty());
        let road = build(&ways, &flat, &|_, n| if n < 6. { 0. } else { 5. }, &|_, _| 50., 7, false);
        assert!(road.stone.is_empty() && road.post.len() < near.post.len());
    }

    #[test]
    fn textured_rails_carry_uvs_instead_of_flat_steel_and_posts() {
        let ways = vec![way(Barrier::GuardRail, &[[0., 8.], [20., 8.]])];
        let flat = |_: f64, _: f64| Some(10.);
        let plain = build(&ways, &flat, &|_, _| 5., &|_, _| 50., 7, false);
        assert!(!plain.steel.is_empty() && !plain.post.is_empty());
        assert!(plain.beam_uv.is_empty() && plain.post_uv.is_empty());
        let tex = build(&ways, &flat, &|_, _| 5., &|_, _| 50., 7, true);
        assert!(tex.steel.is_empty() && tex.post.is_empty());
        // The beam: two quads per 2 m section, u in repeats of 4 m, v in the steel subrect.
        assert!(!tex.beam_uv.is_empty() && !tex.post_uv.is_empty());
        assert!(tex.beam_uv.len() == plain.steel.len() && tex.post_uv.len() == plain.post.len());
        assert!(tex.beam_uv.iter().all(|t| t
            .uv
            .iter()
            .all(|uv| uv[0] >= RAIL_STEEL_UV[0] && RAIL_STEEL_UV[1] <= uv[1] && uv[1] <= RAIL_STEEL_UV[3])));
        assert!(tex.post_uv.iter().all(|t| t.uv.iter().all(|uv| RAIL_WOOD_UV[0] <= uv[0]
            && uv[0] <= RAIL_WOOD_UV[2]
            && RAIL_WOOD_UV[1] <= uv[1]
            && uv[1] <= RAIL_WOOD_UV[3])));
    }
}
