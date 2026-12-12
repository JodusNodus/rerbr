//! Walls, fences and guard rails beside the road from OpenStreetMap (`osm::fetch_barriers`), which the LiDAR cannot
//! tell from a hedge (`notes/track-maker.md`): a stone wall, a wire fence and a bush row are all class 0 returns.
//! - Walls (`wall`, `retaining_wall`, `city_wall`) are extruded strips, their height OSM's `height`, else the lower quartile of
//!   the shrubs they replace (the hedge-like returns on them), else [`WALL`] / [`RETAINING`] / [`CITY`] metres.
//! - Fences are thin posts every [`FENCE_STEP`] m and two wires; guard rails are posts every 4 m and a W-beam at 0.55-0.85 m.
//! - Hedges are not drawn: shrubs are filled along them where the LiDAR's have gaps.
//! - Walls and rails within [`CLEARANCE`] m of the paved strip are moved out of it (up to [`SNAP`] m in) or left out, fence
//!   posts within [`FENCE_OFF`] m left out (the wires break there); walls and guard rails within
//!   [`COLLIDE_REACH`] m of the driveline collide; posts and wires never.
use crate::deck::{quad, P};
use crate::lines::tube;
use crate::osm::{Barrier, Way};
use crate::trees::{Kind, TreePlacement};
use crate::wear::{self, hash, noise, place_seed};
use rbr_btb_writer::assembly::Corners;
use rbr_btb_writer::geometry::Triangle;
use std::collections::HashMap;

pub use crate::lines::COLLIDE_REACH;
/// A barrier stands at least this far (m) outside the road's paved strip.
pub const CLEARANCE: f64 = 0.3;
/// ... and one mapped up to this far (m) inside the strip is moved out to it.
const SNAP: f64 = 2.;
/// A fence post stands at least this far (m) outside the paved strip, where its way puts it; nearer it is left out.
const FENCE_OFF: f64 = 0.5;
/// Default heights (m) when neither OSM nor the shrubs say.
const WALL: f64 = 1.2;
const RETAINING: f64 = 1.5;
const CITY: f64 = 2.;
/// Shrubs this close (m) to a wall or fence are the barrier's own returns.
pub const SHRUB_REACH: f64 = 2.5;
/// Survey and OSM fences are field fences: split stakes far apart (the video's sheep wire, posts 5-8 m apart) and two
/// wires. A stake's radius is [`FENCE_POST`] x its girth (0.75-1.45: 7 to 13 cm across; 5 cm square posts read as
/// surveyor's pegs), and [`STICKS`] of the spans have a thin crooked stick wired in between the posts.
const FENCE_STEP: f64 = 5.;
const FENCE_POST: f64 = 0.045;
const STICKS: f64 = 0.4;
const FENCE_WIRES: [f64; 2] = [0.55, 1.0];
const RAIL_STEP: f64 = 2.;
/// A fence wire's ribbon height (m): 3 cm read as white rails from the road (PICC's fences, km 4.3-4.9), the video's are
/// thin wire on wooden posts, as the pasture fences' 6 mm.
const WIRE: f64 = 0.008;
/// A wall's coping: this much (m) taller than the wall's body and wider each side; a gate pillar's width, rise over the wall
/// and cap. A wall's height is its coping's top: heights are read off the road with the coping on (set at 0.9 m a wall
/// drew to 1.0, its piers to 1.08).
const COPING: (f64, f64) = (0.1, 0.06);
/// The least a wall's body stands, m (a kerb wall of 0.35 m is a body of 0.25 under its coping).
const WALL_LEAST: f64 = 0.2;
const PILLAR: (f64, f64, f64) = (0.6, 0.5, 0.12);
/// A wall of at least this length (m) gets a pillar at each end that no other wall meets.
const PILLAR_WALL: f64 = 6.;
/// A wall's piers stand every this many stations ([`RAIL_STEP`] m apart).
const PIER_EVERY: usize = 4;

/// A run of a rally tape's or net's stakes (`net`), their feet `(e, n, ground)`: a line of the stage's `.fnc`.
#[derive(Debug, Clone, PartialEq)]
pub struct RallyLine {
    pub net: bool,
    pub feet: Vec<P>,
}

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
    /// An electric fence's white plastic posts and tapes.
    pub tape: Vec<Triangle>,
    /// A bar fence's round posts and tubes (galvanised steel).
    pub bars: Vec<Triangle>,
    /// A rally's tapes and nets: runs of stakes' feet, drawn by the renderer from the stage's `.fnc` ([`RallyLine`]).
    pub rally: Vec<RallyLine>,
    pub collision: Vec<Triangle>,
    /// A guard rail's beam and posts with UVs into the rail atlas ([`RAIL_STEEL_UV`], [`RAIL_POST_UV`]), in place of
    /// `steel` and `post` when the build textures the listed rails.
    pub beam_uv: Vec<Triangle>,
    pub post_uv: Vec<Triangle>,
}

/// Tarnished galvanised steel in the `guardrail_and_terminal` atlas (its base colour map, v = 0 at the top): the beam's
/// UVs run in this subrect, repeating every [`RAIL_REPEAT`] m along the rail.
pub const RAIL_STEEL_UV: [f32; 4] = [0., 0.02, 1., 0.45];
/// The rail posts' UVs run in this subrect of the same steel: the posts are steel sections, not stakes.
pub const RAIL_POST_UV: [f32; 4] = [0., 0.02, 0.12, 0.45];
/// The beam's texture repeats every this many metres (about the model's 4.3 m panel).
const RAIL_REPEAT: f64 = 4.;
/// The guard rail model's id in the props index (a texture source only; the rails stay procedural lines).
pub const RAIL_MODEL: &str = "sketchfab/guardrail_and_terminal";

/// The galvanised beam's albedo after grading. A face in the sun draws at about 3.7 times its albedo (10 drew at 37,
/// 60 and 88 both at the light's ceiling, 194-225: a white plank beside a road that draws at 104-119), and the
/// video's rail is a dull mid grey a little over the road's, with darker posts.
const RAIL_STEEL_MEAN: [f32; 3] = [38., 39., 38.];
/// The share of the photo's variation about its mean the grade keeps: at 0.85 its dark streaks drew the beam as a
/// weathered plank (the stage's light stretches them), galvanised steel is nearly even.
const RAIL_VARIATION: f32 = 0.4;
/// The posts' albedo after grading: darker steel against the beam, as neutral as it.
const RAIL_POST_MEAN: [f32; 3] = [29., 30., 29.];

/// Grades a rail atlas crop (`key` `rail_steel` for the beam, `rail_post` for the posts) so its mean colour is
/// [`RAIL_STEEL_MEAN`] / [`RAIL_POST_MEAN`]: the source photo's pale grey renders as a white band, the video's is
/// galvanised steel, a mid grey with a dull sheen. Keeps [`RAIL_VARIATION`] of the photo's variation; the crop's pixels are
/// opaque. Any other `key` returns the image untouched.
pub fn grade_rail_texture(key: &str, texture: (u32, u32, Vec<u8>)) -> (u32, u32, Vec<u8>) {
    let target = match key {
        "rail_steel" => RAIL_STEEL_MEAN,
        "rail_post" => RAIL_POST_MEAN,
        _ => return texture,
    };
    let (w, h, mut rgba) = texture;
    let mut mean = [0f64; 3];
    let n = (w as usize * h as usize).max(1);
    for p in rgba.chunks_exact(4) {
        for i in 0..3 {
            mean[i] += f64::from(p[i]);
        }
    }
    for p in rgba.chunks_exact_mut(4) {
        for i in 0..3 {
            let v = target[i] + RAIL_VARIATION * (f32::from(p[i]) - (mean[i] / n as f64) as f32);
            p[i] = v.round().clamp(0., 255.) as u8;
        }
    }
    (w, h, rgba)
}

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

/// The stations of the driveline (`points` with `at` its distance, `start` the fitted arc of `at` 0) between fitted arcs `from`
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

/// The rails as guard rail ways: each station of the driveline (`points` with `at` its distance, `from` the fitted arc of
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
/// A run of this many posts or fewer cut off by a gap is left out.
const STUB_POSTS: usize = 2;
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
    /// A paddock fence: square timber posts every [`RAIL_POST_STEP`] m and three boards.
    Rails,
    /// An electric pasture fence: white plastic posts every [`TAPE_STEP`] m, at most [`TAPE_POST`] m high, and two
    /// white tapes ([`TAPES`]).
    Tape,
    /// A galvanised tubular field gate or bar fence: round posts every [`BAR_STEP`] m and [`BAR_TUBES`] tubes from
    /// [`BAR_FOOT`] m to the top.
    Bars,
    /// A rally's red and white barrier tape on stakes every [`RALLY_STEP`] m: only their feet ([`Drawn::rally`]), the
    /// renderer draws the line from the stage's `.fnc`; nothing collides (made to give way).
    RallyTape,
    /// A rally's orange safety net on stakes every [`NET_STEP`] m, as [`Infill::RallyTape`].
    Net,
}

const MESH_STEP: f64 = 0.12;
const PICKET_STEP: f64 = 0.14;
const RAIL_POST_STEP: f64 = 2.5;
/// A paddock board: height and thickness (m); the lowest board's foot stands at [`BOARD_FOOT`] m, the top board's top at
/// the fence's height.
const BOARD: (f64, f64) = (0.1, 0.025);
const BOARD_FOOT: f64 = 0.3;
const TAPE_STEP: f64 = 4.5;
const TAPE_POST: f64 = 1.05;
/// The tapes' heights (m) on a [`TAPE_POST`] post, and their width.
const TAPES: [f64; 2] = [0.55, 0.95];
const TAPE_WIDTH: f64 = 0.03;
const BAR_STEP: f64 = 3.;
/// A bar fence's post and tube radii (m), its tubes' count and the lowest tube's height (m); the top tube's top is the
/// fence's height.
const BAR_POST: f64 = 0.035;
const BAR_TUBE: f64 = 0.02;
const BAR_TUBES: usize = 5;
const BAR_FOOT: f64 = 0.25;
/// Rally tape stakes stand 4-6 m apart (spectator areas in the Spa Rally's photos), a net's closer.
pub const RALLY_STEP: f64 = 5.;
pub const NET_STEP: f64 = 2.5;
/// The longest rally tape of two points that hangs in one span, metres.
pub const RALLY_SPAN: f64 = 9.;

/// [`pasture`] with the posts' material `(concrete, height, infill)` chosen: the picket fence's slats and the paddock's boards go
/// to `post`, the mesh's wires to `steel`, the electric fence's posts and tapes to `tape`, the bar fence's posts and tubes to
/// `bars`.
pub fn pasture_with(
    lines: &[Vec<[f64; 2]>],
    (concrete, height, infill): (bool, f64, Infill),
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    reach: &dyn Fn(f64, f64) -> f64,
    skip: &dyn Fn([f64; 2]) -> bool,
    wall: u32,
) -> Drawn {
    let (radius, half) = match infill {
        Infill::Rails => (0.071, 0.05),
        Infill::Tape => (0.021, 0.015),
        Infill::Bars => (BAR_POST, BAR_POST),
        _ if concrete => (0.071, 0.05),
        _ => (0.064, 0.045),
    };
    let step = match infill {
        Infill::Rails => RAIL_POST_STEP,
        Infill::Tape => TAPE_STEP,
        Infill::Bars => BAR_STEP,
        Infill::RallyTape => RALLY_STEP,
        Infill::Net => NET_STEP,
        _ => POST_STEP,
    };
    let rally = matches!(infill, Infill::RallyTape | Infill::Net);
    let height = match infill {
        Infill::Tape => height.min(TAPE_POST),
        _ => height,
    };
    let wires = if height == POST_HEIGHT { PASTURE_WIRES } else { PASTURE_WIRES.map(|w| w * height / POST_HEIGHT) };
    let mut out = Drawn::default();
    for line in lines {
        let seed = place_seed(line[0][0], line[0][1]);
        // Posts stand a little unevenly spaced, except where they collide: those keep their stations.
        // A rally tape of two points up to [`RALLY_SPAN`] m apart is one span tied across a road or a drive
        // (`rallyauto::junctions`): a stake at each end and none between, on whatever ground the ends are.
        let span = infill == Infill::RallyTape
            && line.len() == 2
            && (line[1][0] - line[0][0]).hypot(line[1][1] - line[0][1]) <= RALLY_SPAN;
        let step = if span { f64::MAX } else { step };
        let posts: Vec<Option<P>> = stations(line, step)
            .into_iter()
            .zip(stations_with(line, step, Some((seed, 0.15))))
            .map(|(even, uneven)| {
                if reach(even[0], even[1]) <= COLLIDE_REACH || reach(uneven[0], uneven[1]) <= COLLIDE_REACH {
                    even
                } else {
                    uneven
                }
            })
            .map(|p| if skip(p) && !span { None } else { ground(p[0], p[1]).map(|z| [p[0], p[1], z]) })
            .collect();
        // A bay or two left between a gap and the end or another gap is no fence: a lone panel of rails beside a
        // track's mouth read as a board standing at the road (Theux route 1244 m, the user's note 44).
        let mut posts = posts;
        if posts.contains(&None) {
            let mut i = 0;
            while i < posts.len() {
                let run = posts[i..].iter().take_while(|p| p.is_some()).count();
                if run > 0 && run <= STUB_POSTS {
                    posts[i..i + run].iter_mut().for_each(|p| *p = None);
                }
                i += run.max(1);
            }
        }
        if rally {
            // The runs of stakes between missing ones, for the `.fnc`.
            let net = infill == Infill::Net;
            for run in posts.split(Option::is_none).filter(|r| r.len() > 1) {
                out.rally.push(RallyLine { net, feet: run.iter().flatten().copied().collect() });
            }
            continue;
        }
        // Posts lean and differ in height and tone (drawn only; the collision of those within reach stays upright, so
        // theirs lean at most 1.5 degrees). Picket, mesh, paddock, tape and bar fences keep straight posts.
        let wired = infill == Infill::Wires;
        let leans: Vec<Lean2> = posts
            .iter()
            .map(|p| {
                p.map_or(Lean2::default(), |p| {
                    let mut l = Lean2::of(p, reach(p[0], p[1]) <= COLLIDE_REACH);
                    if !wired {
                        l.per_metre = [0.; 2];
                    }
                    if matches!(infill, Infill::Rails | Infill::Tape | Infill::Bars) {
                        // Boards, tapes and tubes are fixed at the posts' tops: the posts stand even.
                        l.height = 1.;
                    }
                    l
                })
            })
            .collect();
        for (p, l) in posts.iter().zip(&leans) {
            let Some(p) = p else { continue };
            let start = out.post.len();
            let top = [
                p[0] + l.per_metre[0] * height * l.height,
                p[1] + l.per_metre[1] * height * l.height,
                p[2] + height * l.height,
            ];
            if infill == Infill::Tape {
                tube(&mut out.tape, [p[0], p[1], p[2] - 0.15], top, radius, radius, 4, true, None);
            } else if infill == Infill::Bars {
                tube(&mut out.bars, [p[0], p[1], p[2] - 0.15], top, radius, radius, 8, true, None);
            } else {
                // Wooden stakes on a wire fence differ in girth; sawn and concrete posts are of a size.
                let (r, sides) = if wired && !concrete { (radius * l.girth, 5) } else { (radius, 4) };
                tube(
                    &mut out.post,
                    [p[0], p[1], p[2] - 0.15],
                    top,
                    r,
                    r * if sides == 5 { 0.85 } else { 1. },
                    sides,
                    true,
                    None,
                );
                let tone = if concrete { wear::POST_TONES.len() - 1 } else { l.tone };
                wear::retone(&mut out.post[start..], tone, wear::POST_TONES.len());
            }
            if reach(p[0], p[1]) <= COLLIDE_REACH {
                let (a, b) = ([p[0] - half, p[1]], [p[0] + half, p[1]]);
                prism(&mut out.collision, a, b, [p[2] - 0.1; 2], [p[2] + height; 2], half, Some(wall));
            }
        }
        for (span, s) in posts.windows(2).enumerate() {
            let (Some(a), Some(b)) = (s[0], s[1]) else { continue };
            let k = span as u64;
            match infill {
                Infill::Wires => {
                    // Wires sag between the leaning posts; now and then one is missing or hangs slack.
                    let broken = hash(seed, 700 + k) < 0.04;
                    let missing = (hash(seed, 800 + k) * wires.len() as f64) as usize;
                    for (wi, h) in wires.into_iter().enumerate() {
                        if broken && wi == missing {
                            continue;
                        }
                        let slack = if hash(seed, 900 + k * 4 + wi as u64) < 0.06 { 0.25 } else { 0. };
                        let sag = 0.02 + 0.06 * hash(seed, 1000 + k * 4 + wi as u64) + slack;
                        let (pa, pb) = (leans[span].attach(a, h), leans[span + 1].attach(b, h));
                        sagging_wire(&mut out.steel, pa, pb, sag, 0.006, 3);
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
                    let start = out.post.len();
                    for j in 1..count {
                        // A rare picket is missing; the rest differ a little in height.
                        if hash(seed, 1200 + k * 64 + j as u64) < 0.035 {
                            continue;
                        }
                        let t = j as f64 * l / count as f64;
                        let z = a[2] + (b[2] - a[2]) * t / l;
                        let (c0, c1) = (
                            [a[0] + d[0] * (t - 0.035), a[1] + d[1] * (t - 0.035)],
                            [a[0] + d[0] * (t + 0.035), a[1] + d[1] * (t + 0.035)],
                        );
                        let tall = height * (0.92 + 0.06 * hash(seed, 1300 + k * 64 + j as u64));
                        ribbon(&mut out.post, [c0[0], c0[1], z], [c1[0], c1[1], z], 0., tall);
                    }
                    for (r, h) in [0.25, height - 0.3].into_iter().enumerate() {
                        // Now and then a rail has dropped at one end.
                        let drop = if hash(seed, 1400 + k * 2 + r as u64) < 0.05 {
                            0.12 + 0.12 * hash(seed, 1500 + k)
                        } else {
                            0.
                        };
                        let b_low = [b[0], b[1], b[2] - drop];
                        ribbon(&mut out.post, a, b_low, h, h + 0.07);
                    }
                    let tone = if concrete { wear::POST_TONES.len() - 1 } else { leans[span].tone };
                    wear::retone(&mut out.post[start..], tone, wear::POST_TONES.len());
                }
                Infill::Rails => {
                    // The boards are nailed to the posts' face.
                    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                    let off = half + BOARD.1 / 2.;
                    let side = |p: P| [p[0] - (b[1] - a[1]) / l * off, p[1] + (b[0] - a[0]) / l * off];
                    let gap = (height - BOARD.0 - BOARD_FOOT) / 2.;
                    let start = out.post.len();
                    for r in 0..3 {
                        let h = BOARD_FOOT + r as f64 * gap;
                        let (feet, tops) = ([a[2] + h, b[2] + h], [a[2] + h + BOARD.0, b[2] + h + BOARD.0]);
                        prism(&mut out.post, side(a), side(b), feet, tops, BOARD.1 / 2., None);
                    }
                    wear::retone(&mut out.post[start..], leans[span].tone, wear::POST_TONES.len());
                }
                Infill::Tape => {
                    // The tapes sag a little less than the wires.
                    for (ti, h) in TAPES.into_iter().enumerate() {
                        let h = h * height / TAPE_POST;
                        let sag = 0.01 + 0.03 * hash(seed, 1600 + k * 2 + ti as u64);
                        let (pa, pb) = ([a[0], a[1], a[2] + h], [b[0], b[1], b[2] + h]);
                        sagging_band(&mut out.tape, pa, pb, sag, TAPE_WIDTH);
                    }
                }
                // Their lines went to `out.rally` above.
                Infill::RallyTape | Infill::Net => {}
                Infill::Bars => {
                    let gap = (height - BAR_TUBE - BAR_FOOT) / (BAR_TUBES - 1) as f64;
                    for r in 0..BAR_TUBES {
                        let h = BAR_FOOT + r as f64 * gap;
                        let (pa, pb) = ([a[0], a[1], a[2] + h], [b[0], b[1], b[2] + h]);
                        tube(&mut out.bars, pa, pb, BAR_TUBE, BAR_TUBE, 6, false, None);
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
                species: Default::default(),
                source: crate::trees::Source::Hedge,
                hand_kind: false,
                leaves: None,
            });
            grid.entry((cell(p[0]), cell(p[1]))).or_default().push(p);
            added += 1;
        }
    }
    added
}

/// How far (m) from a surveyed hedge line its shrubs stand: the LiDAR scatters a hedge's returns about its line.
const ON_HEDGE: f64 = 1.6;

/// Drops the OSM hedge ways the edits' `remove_osm` names by id and the shrubs standing for them: their fill and the LiDAR's
/// shrubs within [`ON_HEDGE`] of their lines. Understorey (`fill`) and ground cover shrubs stay; hand rows and the PICC rows
/// stand later. A hand hedge's `covers` was the only way to take one, and it drew a row in its place (way 1319859333,
/// Theux s2450); a `remove` disc cut hand rows too (finding 306).
/// Returns how many ways and shrubs went.
pub fn drop_hedges(placements: &mut Vec<TreePlacement>, ways: &mut Vec<Way>, ids: &[i64]) -> (usize, usize) {
    let named = |w: &Way| w.kind == Barrier::Hedge && ids.contains(&w.id);
    let gone: Vec<Way> = ways.iter().filter(|w| named(w)).cloned().collect();
    ways.retain(|w| !named(w));
    let before = placements.len();
    placements.retain(|t| {
        t.kind != Kind::Shrub
            || t.fill
            || t.cover != Default::default()
            || !gone.iter().any(|w| w.line.windows(2).any(|s| distance([t.e, t.n], s[0], s[1]) <= ON_HEDGE))
    });
    (gone.len(), before - placements.len())
}

/// Stands each surveyed hedge line as an even row: the shrubs within [`ON_HEDGE`] m of it (the LiDAR scatters a hedge's
/// returns about its line, and loose bushes do not chain into a row) are taken up and one stands every 1.2 m on the
/// line where `wanted`, as high as the tallest taken within two stations (1.4 m where none stood). Fill and cover
/// shrubs stay. Returns how many were taken up and how many stand.
pub fn stand_hedges(
    placements: &mut Vec<TreePlacement>,
    lines: &[Vec<[f64; 2]>],
    ground: &dyn Fn(f64, f64) -> Option<f64>,
    wanted: &dyn Fn(f64, f64) -> bool,
) -> (usize, usize) {
    const GAP: f64 = 1.2;
    let cell = |v: f64| (v / 2.).floor() as i64;
    let around = |p: [f64; 2]| {
        (cell(p[0]) - 1..=cell(p[0]) + 1).flat_map(move |x| (cell(p[1]) - 1..=cell(p[1]) + 1).map(move |y| (x, y)))
    };
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, t) in placements.iter().enumerate() {
        if t.kind == Kind::Shrub && !t.fill && t.cover == Default::default() {
            grid.entry((cell(t.e), cell(t.n))).or_default().push(i);
        }
    }
    let (mut taken, mut stood) = (vec![false; placements.len()], Vec::new());
    let mut standing: HashMap<(i64, i64), Vec<[f64; 2]>> = HashMap::new();
    for line in lines.iter().filter(|l| l.len() >= 2) {
        let points = stations(line, GAP);
        let found: Vec<Option<f64>> = points
            .iter()
            .map(|&p| {
                let mut height: Option<f64> = None;
                for i in around(p).flat_map(|c| grid.get(&c).into_iter().flatten().copied()) {
                    let t = &placements[i];
                    if wanted(p[0], p[1]) && (t.e - p[0]).hypot(t.n - p[1]) <= ON_HEDGE {
                        taken[i] = true;
                        height = Some(height.map_or(t.height, |h| h.max(t.height)));
                    }
                }
                height
            })
            .collect();
        for (k, &p) in points.iter().enumerate() {
            // The survey's pages overlap, so a line may run twice: nothing where one already stands.
            let doubled = around(p)
                .any(|c| standing.get(&c).into_iter().flatten().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < GAP * 0.8));
            let Some(z) = ground(p[0], p[1]).filter(|_| wanted(p[0], p[1]) && !doubled) else { continue };
            let near = found[k.saturating_sub(2)..(k + 3).min(found.len())].iter().flatten();
            stood.push(TreePlacement {
                e: p[0],
                n: p[1],
                ground_z: z,
                height: near.fold(None, |m: Option<f64>, &h| Some(m.map_or(h, |m| m.max(h)))).unwrap_or(1.4),
                crown_radius: 0.9,
                kind: Kind::Shrub,
                fill: false,
                cover: Default::default(),
                species: Default::default(),
                source: crate::trees::Source::Hedge,
                hand_kind: false,
                leaves: None,
            });
            standing.entry((cell(p[0]), cell(p[1]))).or_default().push(p);
        }
    }
    let mut index = 0;
    placements.retain(|_| {
        index += 1;
        !taken[index - 1]
    });
    let counts = (taken.iter().filter(|&&t| t).count(), stood.len());
    placements.extend(stood);
    counts
}

/// Where a fence line comes from, for [`dedupe_fences`]: a lower variant wins over a higher one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FenceSource {
    /// Read off the video (`--fences`): the roadside fence stands where the video shows it.
    Hand,
    /// OpenStreetMap (`--barriers osm`).
    Osm,
    /// The PICC survey (`--barriers osm+picc`), whose fetch pages overlap, so some lines run twice.
    Picc,
}

/// A fence line with its source, for [`dedupe_fences`]. `tag` is the caller's index of the run: kept pieces keep
/// it, so the caller can write them back.
#[derive(Clone, Debug)]
pub struct FenceRun {
    pub source: FenceSource,
    pub line: Vec<[f64; 2]>,
    pub tag: usize,
}

/// Two fence stretches count as the same row when they run parallel (undirected headings within
/// [`DUPLICATE_ANGLE`] degrees) within [`DUPLICATE_REACH`] m of each other for at least [`DUPLICATE_RUN`] m: the
/// hand list reads the video's fence while OSM and PICC re-survey it, so the build would draw two rows.
/// (measured over the whole stage: `notes/track-maker.md`).
pub const DUPLICATE_REACH: f64 = 4.;
pub const DUPLICATE_ANGLE: f64 = 20.;
pub const DUPLICATE_RUN: f64 = 10.;
/// A dropped overlap is cut this far (m) past each of its ends, so a fence that only partly overlaps keeps its own
/// stretch; a kept piece shorter than [`DUPLICATE_STUB`] m is a stub of the cut, not a fence, and goes too.
const DUPLICATE_END: f64 = 1.;
const DUPLICATE_STUB: f64 = 2.;
/// A stretch on top of a kept one (this close, m, at its most distant) is its fetch duplicate and goes whatever its
/// length: the PICC fetch saves the overlap of its pages twice.
const DUPLICATE_SAME: f64 = 0.05;
/// A station counts as covered only past this far (m) inside the kept line's ends: a fence and its continuation
/// (end to end) or two fences meeting at a corner are not each other's overlap.
const DUPLICATE_INSIDE: f64 = 2.;
/// Stations about this far (m) apart: the unit the overlap is measured and cut in.
const DUPLICATE_STEP: f64 = 1.;

/// One kept fence line's stations, for the overlap test.
struct KeptFence {
    along: Vec<f64>,
    total: f64,
    segs: Vec<([f64; 2], [f64; 2], f64)>,
    grid: HashMap<(i64, i64), Vec<usize>>,
}

impl KeptFence {
    fn of(line: &[[f64; 2]]) -> Self {
        let pts = stations(line, DUPLICATE_STEP);
        let mut along = Vec::with_capacity(pts.len());
        let mut walked = 0.;
        for (i, p) in pts.iter().enumerate() {
            if i > 0 {
                walked += (p[0] - pts[i - 1][0]).hypot(p[1] - pts[i - 1][1]);
            }
            along.push(walked);
        }
        let mut segs = Vec::new();
        let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        let cell = |v: f64| (v / DUPLICATE_REACH).floor() as i64;
        for (i, w) in pts.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            let mut h = (b[0] - a[0]).atan2(b[1] - a[1]).to_degrees() % 180.;
            if h < 0. {
                h += 180.;
            }
            segs.push((a, b, h));
            for x in cell(a[0].min(b[0]) - DUPLICATE_REACH)..=cell(a[0].max(b[0]) + DUPLICATE_REACH) {
                for y in cell(a[1].min(b[1]) - DUPLICATE_REACH)..=cell(a[1].max(b[1]) + DUPLICATE_REACH) {
                    grid.entry((x, y)).or_default().push(i);
                }
            }
        }
        KeptFence { along, total: walked, segs, grid }
    }

    /// The distance of `p` to this line and the heading there, with the projection's distance inside its ends.
    fn cover(&self, p: [f64; 2]) -> Option<(f64, f64, f64)> {
        let cell = |v: f64| (v / DUPLICATE_REACH).floor() as i64;
        let mut best: Option<(f64, f64, f64)> = None;
        if let Some(ids) = self.grid.get(&(cell(p[0]), cell(p[1]))) {
            for &i in ids {
                let (a, b, h) = self.segs[i];
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l2 = dx * dx + dy * dy;
                let t = if l2 > 0. { ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2 } else { 0. }.clamp(0., 1.);
                let d = (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy);
                let inside = (self.along[i] + t * l2.sqrt()).min(self.total - (self.along[i] + t * l2.sqrt()));
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, h, inside));
                }
            }
        }
        best
    }
}

fn angle_diff(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 180.;
    d.min(180. - d)
}

/// Drops every fence stretch that doubles a better one: where two fences run parallel within [`DUPLICATE_REACH`] m
/// for [`DUPLICATE_RUN`] m or more, the lower-priority source's overlapping stretch goes (hand > OSM > PICC; within
/// one source the stretch further from the road, by `road(e, n)`, its distance to it). The dropped stretch is cut
/// [`DUPLICATE_END`] m past each end of the overlap, so a fence that only partly overlaps keeps its own stretch;
/// crossing fences and a fence with its continuation are kept. A stretch on top of a kept one ([`DUPLICATE_SAME`] m
/// or less throughout) goes whatever its length.
pub fn dedupe_fences(runs: Vec<FenceRun>, road: &dyn Fn(f64, f64) -> f64) -> Vec<FenceRun> {
    let mut order: Vec<usize> = (0..runs.len()).filter(|&i| runs[i].line.len() >= 2).collect();
    order.sort_by(|&a, &b| {
        runs[a]
            .source
            .cmp(&runs[b].source)
            .then_with(|| {
                let mean =
                    |i: usize| runs[i].line.iter().map(|p| road(p[0], p[1])).sum::<f64>() / runs[i].line.len() as f64;
                mean(a).total_cmp(&mean(b))
            })
            .then_with(|| a.cmp(&b))
    });
    let mut kept: Vec<KeptFence> = Vec::new();
    let mut out = Vec::new();
    for i in order {
        let pts = stations(&runs[i].line, DUPLICATE_STEP);
        let mut heading = Vec::with_capacity(pts.len());
        for (k, _) in pts.iter().enumerate() {
            let q = pts[(k + 1).min(pts.len() - 1)];
            let r = pts[k.saturating_sub(1)];
            let mut a = (q[0] - r[0]).atan2(q[1] - r[1]).to_degrees() % 180.;
            if a < 0. {
                a += 180.;
            }
            heading.push(a);
        }
        let mut covered = vec![false; pts.len()];
        let mut sep = vec![f64::INFINITY; pts.len()];
        for (k, p) in pts.iter().enumerate() {
            for line in &kept {
                if let Some((d, h, inside)) = line.cover(*p) {
                    if d < sep[k] {
                        sep[k] = d;
                    }
                    if d < DUPLICATE_REACH && inside > DUPLICATE_INSIDE && angle_diff(h, heading[k]) < DUPLICATE_ANGLE {
                        covered[k] = true;
                        break;
                    }
                }
            }
        }
        // Covered runs of DUPLICATE_RUN m or more go, extended a metre past each end; stretches on top of a
        // kept line go whatever their length.
        let mut drop = vec![false; pts.len()];
        let mut k = 0;
        while k < pts.len() {
            if !covered[k] {
                k += 1;
                continue;
            }
            let mut j = k;
            while j + 1 < pts.len() && covered[j + 1] {
                j += 1;
            }
            let most = (k..=j).map(|t| sep[t]).fold(0f64, f64::max);
            if j + 1 - k >= DUPLICATE_RUN as usize || most <= DUPLICATE_SAME {
                let end = (DUPLICATE_END / DUPLICATE_STEP).round().max(1.) as usize;
                let from = k.saturating_sub(end);
                let to = (j + end).min(pts.len() - 1);
                for d in drop.iter_mut().take(to + 1).skip(from) {
                    *d = true;
                }
            }
            k = j + 1;
        }
        // The kept pieces, back to lines; stubs of the cut go too.
        let mut k = 0;
        let mut pieces = Vec::new();
        while k < pts.len() {
            if drop[k] {
                k += 1;
                continue;
            }
            let mut j = k;
            while j + 1 < pts.len() && !drop[j + 1] {
                j += 1;
            }
            let piece: Vec<[f64; 2]> = pts[k..=j].to_vec();
            let len: f64 = piece.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
            if len >= DUPLICATE_STUB {
                pieces.push(piece);
            }
            k = j + 1;
        }
        // An untouched line keeps its own vertices; a cut one is rebuilt from its stations.
        if pieces.len() == 1 && !drop.iter().any(|&d| d) {
            kept.push(KeptFence::of(&runs[i].line));
            out.push(FenceRun { source: runs[i].source, line: runs[i].line.clone(), tag: runs[i].tag });
        } else {
            for piece in pieces {
                kept.push(KeptFence::of(&piece));
                out.push(FenceRun { source: runs[i].source, line: piece, tag: runs[i].tag });
            }
        }
    }
    out
}

/// A hand-listed fence with its line.
pub type HandFence<F> = (F, Vec<[f64; 2]>);

/// [`dedupe_fences`] over the build's fence lines: the hand list's (`hand`, each with its fence) and the surveyed
/// ways' fences (PICC ways have negative ids, `picc::barrier_ways`; other barriers pass through). Returns both with
/// the doubling stretches cut, and the metres dropped per source (hand, OSM, PICC).
pub fn dedupe_fence_rows<F: Clone>(
    hand: Vec<HandFence<F>>,
    ways: Vec<Way>,
    road: &dyn Fn(f64, f64) -> f64,
) -> (Vec<HandFence<F>>, Vec<Way>, [f64; 3]) {
    let source = |w: &Way| if w.id < 0 { FenceSource::Picc } else { FenceSource::Osm };
    let runs: Vec<FenceRun> = hand
        .iter()
        .map(|(_, l)| (FenceSource::Hand, l))
        .chain(ways.iter().filter(|w| w.kind == Barrier::Fence).map(|w| (source(w), &w.line)))
        .enumerate()
        .map(|(tag, (source, line))| FenceRun { source, line: line.clone(), tag })
        .collect();
    let length = |l: &[[f64; 2]]| l.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum::<f64>();
    let mut dropped = [0.; 3];
    for r in &runs {
        dropped[r.source as usize] += length(&r.line);
    }
    let mut pieces: Vec<Vec<Vec<[f64; 2]>>> = vec![Vec::new(); runs.len()];
    for r in dedupe_fences(runs, road) {
        dropped[r.source as usize] -= length(&r.line);
        pieces[r.tag].push(r.line);
    }
    let mut pieces = pieces.into_iter();
    let hand = hand
        .into_iter()
        .flat_map(|(f, _)| pieces.next().unwrap_or_default().into_iter().map(move |l| (f.clone(), l)))
        .collect();
    let ways = ways
        .into_iter()
        .flat_map(|w| match w.kind {
            Barrier::Fence => {
                pieces.next().unwrap_or_default().into_iter().map(|line| Way { line, ..w.clone() }).collect()
            }
            _ => vec![w],
        })
        .collect();
    (hand, ways, dropped)
}

/// Points along `line` every `step` metres or a little less, both ends included.
/// A wall, fence or hedge is open this far either side of a road or track that crosses it, metres past its half width.
const OPENING: f64 = 0.6;

/// `ways` opened where the `crossings` (a side road's or a track's centre line and half width) run through them: the
/// mapped barrier goes on across a drive's or a track's mouth, where the real one has its gateway. A way running along
/// a crossing (under 60 degrees to it) is not cut. Returns the ways and the count of openings.
pub fn open_at(ways: Vec<Way>, crossings: &[(&[[f64; 2]], f64)]) -> (Vec<Way>, usize) {
    let boxes: Vec<[f64; 4]> = crossings.iter().map(|c| crate::trees::bounds(c.0)).collect();
    let (mut out, mut opened) = (Vec::with_capacity(ways.len()), 0);
    for w in ways {
        let wb = crate::trees::bounds(&w.line);
        let near: Vec<usize> = (0..crossings.len())
            .filter(|&i| {
                let (b, r) = (boxes[i], crossings[i].1 + OPENING);
                wb[0] <= b[2] + r && wb[2] >= b[0] - r && wb[1] <= b[3] + r && wb[3] >= b[1] - r
            })
            .collect();
        if near.is_empty() || w.line.len() < 2 {
            out.push(w);
            continue;
        }
        let pts = stations(&w.line, 0.5);
        let heading = |line: &[[f64; 2]], k: usize| {
            let (a, b) = (line[k.saturating_sub(1)], line[(k + 1).min(line.len() - 1)]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
        };
        let cut: Vec<bool> = (0..pts.len())
            .map(|k| {
                let p = pts[k];
                near.iter().any(|&i| {
                    let (line, half) = crossings[i];
                    if crate::trees::distance_to(line, p[0], p[1]) > half + OPENING {
                        return false;
                    }
                    let j = (0..line.len())
                        .min_by(|&a, &b| {
                            let d = |q: [f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]);
                            d(line[a]).total_cmp(&d(line[b]))
                        })
                        .unwrap_or(0);
                    let (h, c) = (heading(&pts, k), heading(line, j));
                    (h[0] * c[0] + h[1] * c[1]).abs() < 0.5
                })
            })
            .collect();
        if !cut.contains(&true) {
            out.push(w);
            continue;
        }
        let mut k = 0;
        while k < pts.len() {
            if cut[k] {
                k += 1;
                continue;
            }
            let end = (k..pts.len()).find(|&j| cut[j]).unwrap_or(pts.len());
            if end < pts.len() {
                opened += 1;
            }
            if end - k >= 3 {
                out.push(Way { line: pts[k..end].to_vec(), ..w.clone() });
            }
            k = end;
        }
    }
    (out, opened)
}

pub(crate) fn stations(line: &[[f64; 2]], step: f64) -> Vec<[f64; 2]> {
    stations_with(line, step, None)
}

/// [`stations`] with each inner station moved along the line by up to `share` of the step, by a hash of `seed` and its number.
pub(crate) fn stations_with(line: &[[f64; 2]], step: f64, jitter: Option<(u64, f64)>) -> Vec<[f64; 2]> {
    let len = |k: usize| (line[k + 1][0] - line[k][0]).hypot(line[k + 1][1] - line[k][1]);
    let length: f64 = (0..line.len() - 1).map(len).sum();
    let n = ((length / step).ceil() as usize).max(1);
    let (mut out, mut walked, mut k) = (Vec::with_capacity(n + 1), 0., 0);
    for i in 0..=n {
        let mut target = length * i as f64 / n as f64;
        if let Some((seed, share)) = jitter.filter(|_| i > 0 && i < n) {
            target += (hash(seed, 5000 + i as u64) - 0.5) * 2. * share * length / n as f64;
        }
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

/// A W-beam's folds, bottom to top: height over the ground (m) and offset across the rail (m). Two crowns stand 8 cm
/// proud of the edges and the valley (the standard beam is 31 cm high and 8 cm deep), so the rail shades as steel
/// sections and not as a plank.
const RAIL_PROFILE: [(f64, f64); 5] = [(0.55, -0.04), (0.625, 0.04), (0.7, -0.04), (0.775, 0.04), (0.85, -0.04)];

/// How much of its own normal a beam face is lit by, the rest straight up: galvanised steel returns the sky, so a rail
/// is one light grey on both sides whatever the sun, its folds shading a little (lit by the faces' own normals it
/// drew as a black beam with one white stripe: a face out of the sun gets a tenth of a sunlit one's light).
const RAIL_FOLD_LIGHT: f64 = 0.5;

/// A guard rail's beam from `a` to `b`: a face between each two folds of [`RAIL_PROFILE`], lit by [`RAIL_FOLD_LIGHT`] and
/// seen from both sides. `uv` is a corner's texture coordinates from its metres along the segment and its fold.
fn beam(out: &mut Vec<Triangle>, a: P, b: P, uv: &dyn Fn(f64, usize) -> [f32; 2]) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
    let at = |p: P, (z, o): (f64, f64)| [p[0] + n[0] * o, p[1] + n[1] * o, p[2] + z];
    for (k, f) in RAIL_PROFILE.windows(2).enumerate() {
        let corners = [at(a, f[0]), at(b, f[0]), at(b, f[1]), at(a, f[1])];
        let uvs = [uv(0., k), uv(l, k), uv(l, k + 1), uv(0., k + 1)];
        let (rise, out_by) = (f[1].0 - f[0].0, f[1].1 - f[0].1);
        let m = rise.hypot(out_by);
        for side in [1., -1.] {
            let face = [n[0] * rise / m, n[1] * rise / m, -out_by / m].map(|v| v * side);
            let lit = [face[0] * RAIL_FOLD_LIGHT, face[1] * RAIL_FOLD_LIGHT, 1. + face[2] * RAIL_FOLD_LIGHT];
            let l = lit[0].hypot(lit[1]).hypot(lit[2]);
            let lit = lit.map(|v| (v / l) as f32);
            out.extend(quad(corners, uvs, face, None).map(|t| Triangle { normal: [lit; 3], ..t }));
        }
    }
}

/// [`beam`] with UVs into [`RAIL_STEEL_UV`]: u runs in repeats of [`RAIL_REPEAT`] m from `walked`, v across the beam.
/// `walked` gains the segment's length.
fn beam_uv(out: &mut Vec<Triangle>, a: P, b: P, walked: &mut f64) {
    let [u0, v0, u1, v1] = RAIL_STEEL_UV;
    let folds = (RAIL_PROFILE.len() - 1) as f32;
    beam(out, a, b, &|d, k| [u0 + (u1 - u0) * ((*walked + d) / RAIL_REPEAT) as f32, v0 + (v1 - v0) * k as f32 / folds]);
    *walked += (b[0] - a[0]).hypot(b[1] - a[1]);
}

/// Stations ([`RAIL_STEP`] m apart) a rail's height is averaged over to each side.
const RAIL_GRADE: usize = 3;
/// A rail post's foot (m, under the rail's graded height): into the ground where the verge dips under the beam.
const RAIL_FOOT: f64 = -0.5;

/// A guard rail's stations at the ground's height averaged over [`RAIL_GRADE`] stations either way, as many on each
/// side (a steady slope keeps its heights) and within the run (a missing station ends it): a beam is straight steel
/// and does not wave with every bump of the verge.
fn grade(points: &mut [Option<P>]) {
    let z: Vec<Option<f64>> = points.iter().map(|p| p.map(|p| p[2])).collect();
    for (i, p) in points.iter_mut().enumerate() {
        let Some(p) = p else { continue };
        let reach = |step: &dyn Fn(usize) -> Option<usize>| {
            (1..=RAIL_GRADE).take_while(|&k| step(k).is_some_and(|j| z.get(j).is_some_and(Option::is_some))).count()
        };
        let k = reach(&|k| i.checked_sub(k)).min(reach(&|k| Some(i + k)));
        p[2] = (i - k..=i + k).filter_map(|j| z[j]).sum::<f64>() / (2 * k + 1) as f64;
    }
}

/// A guard rail's post at `p`: a straight square section from [`RAIL_FOOT`] to 0.8 m, with UVs into [`RAIL_POST_UV`].
fn post_uv(out: &mut Vec<Triangle>, p: P) {
    let [u0, v0, u1, v1] = RAIL_POST_UV;
    let n = 4;
    for k in 0..n {
        let corner = |s: usize, z: f64| {
            let a = std::f64::consts::TAU * s as f64 / n as f64;
            [p[0] + 0.055 * a.cos(), p[1] + 0.055 * a.sin(), p[2] + z]
        };
        let uv = |s: usize, z: f64| {
            [u0 + (u1 - u0) * s as f32 / n as f32, v0 + (v1 - v0) * ((z - RAIL_FOOT) / (0.8 - RAIL_FOOT)) as f32]
        };
        let c = [corner(k, RAIL_FOOT), corner(k + 1, RAIL_FOOT), corner(k + 1, 0.8), corner(k, 0.8)];
        let u = [uv(k, RAIL_FOOT), uv(k + 1, RAIL_FOOT), uv(k + 1, 0.8), uv(k, 0.8)];
        let a = std::f64::consts::TAU * (k as f64 + 0.5) / n as f64;
        out.extend(quad(c, u, [a.cos(), a.sin(), 0.], None));
    }
}

/// Sideways offsets (m, across the wall) of a block's feet and tops at its two ends: a leaning wall.
type Lean = ([f64; 2], [f64; 2]);
const STRAIGHT: Lean = ([0.; 2], [0.; 2]);

/// A stone box between `a` and `b` (feet and tops at its ends, `s0` and `s1` metres along the wall for the photo), `half` m to each
/// side, with ends when `ends`: its faces and their photo coordinates go to `out`. The photo's height origin is a multiple of 30 m.
/// `tone` is its colour ([`wear::STONE_TONES`]) and `lean` the sideways offset of its feet and tops at `a` and `b`.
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
    (tone, lean): (usize, Lean),
) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let (d, n) = ([(b[0] - a[0]) / l, (b[1] - a[1]) / l], [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]);
    let base = 30. * (feet[0].min(feet[1]) / 30.).floor();
    let at =
        |p: [f64; 2], k: f64, z: f64, off: f64| [p[0] + n[0] * (half * k + off), p[1] + n[1] * (half * k + off), z];
    let up = |z: f64| (z - base) as f32;
    let uv_tone = [wear::strip_uv(tone, wear::STONE_TONES.len()); 4];
    let mut face = |corners: [P; 4], uv: [[f32; 2]; 4], outward: P| {
        out.stone.extend(quad(corners, uv_tone, outward, None));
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
            [
                at(a, k, feet[0], lean.0[0]),
                at(b, k, feet[1], lean.0[1]),
                at(b, k, tops[1], lean.1[1]),
                at(a, k, tops[0], lean.1[0]),
            ],
            uv,
            [n[0] * k, n[1] * k, 0.],
        );
    }
    let w = (2. * half) as f32;
    let uv = [[s[0] as f32, 0.], [s[1] as f32, 0.], [s[1] as f32, w], [s[0] as f32, w]];
    face(
        [
            at(a, 1., tops[0], lean.1[0]),
            at(b, 1., tops[1], lean.1[1]),
            at(b, -1., tops[1], lean.1[1]),
            at(a, -1., tops[0], lean.1[0]),
        ],
        uv,
        [0., 0., 1.],
    );
    if ends {
        for (i, (p, z, k)) in [(a, tops[0], -1.), (b, tops[1], 1.)].into_iter().enumerate() {
            let f = if k < 0. { feet[0] } else { feet[1] };
            let m = [p[0], p[1]];
            let uv = [[0., up(f)], [w, up(f)], [w, up(z)], [0., up(z)]];
            face(
                [at(m, 1., f, lean.0[i]), at(m, -1., f, lean.0[i]), at(m, -1., z, lean.1[i]), at(m, 1., z, lean.1[i])],
                uv,
                [d[0] * k, d[1] * k, 0.],
            );
        }
    }
}

/// A gate pillar at `p` (ground `z`) on a wall of height `h` running along `dir`, and its cap.
fn pillar(out: &mut Drawn, p: [f64; 2], dir: [f64; 2], z: f64, h: f64, drop: f64, tone: usize) {
    let along = |t: f64| [p[0] + dir[0] * t, p[1] + dir[1] * t];
    let rise = h + PILLAR.1;
    for (r, lo, hi) in [(PILLAR.0 / 2., -drop, rise), (PILLAR.0 / 2. + 0.07, rise, rise + PILLAR.2)] {
        block(out, along(-r), along(r), [0., 2. * r], [z + lo; 2], [z + hi; 2], r, true, (tone, STRAIGHT));
    }
}

/// A pier on a wall's face every [`PIER_EVERY`] stations: a column a little proud of the wall, with its own cap.
fn pier(out: &mut Drawn, p: [f64; 2], dir: [f64; 2], z: f64, h: f64, drop: f64, tone: usize) {
    let along = |t: f64| [p[0] + dir[0] * t, p[1] + dir[1] * t];
    for (r, half, lo, hi) in [(0.25, 0.3, -drop, h + 0.1), (0.3, 0.35, h + 0.1, h + 0.18)] {
        block(out, along(-r), along(r), [0., 2. * r], [z + lo; 2], [z + hi; 2], half, true, (tone, STRAIGHT));
    }
}

/// A fence post's wear: its lean (horizontal offset per metre up, in a random direction), a height factor and a tone,
/// from a hash of its place.
#[derive(Clone, Copy, Debug)]
struct Lean2 {
    per_metre: [f64; 2],
    height: f64,
    tone: usize,
    /// The stake's thickness against the fence's own.
    girth: f64,
}

impl Default for Lean2 {
    fn default() -> Self {
        Lean2 { per_metre: [0.; 2], height: 1., tone: 0, girth: 1. }
    }
}

impl Lean2 {
    /// A post at `p`: 1.5 to 6.5 degrees off upright, most of them little (0.4 to 1.5 where it collides: the collision
    /// stays upright), 12 per cent taller or shorter.
    fn of(p: P, near: bool) -> Lean2 {
        let seed = place_seed(p[0], p[1]);
        let deg = if near { 0.4 + 1.1 * hash(seed, 1) } else { 1.5 + 5. * hash(seed, 1).powi(2) };
        let (dir, k) = (hash(seed, 2) * std::f64::consts::TAU, deg.to_radians().tan());
        Lean2 {
            per_metre: [dir.cos() * k, dir.sin() * k],
            height: 0.88 + 0.24 * hash(seed, 3),
            tone: wear::post_tone(hash(seed, 4)),
            girth: 0.75 + 0.7 * hash(seed, 5),
        }
    }

    /// The point of the post at height `h` over its foot `p`.
    fn attach(&self, p: P, h: f64) -> P {
        [p[0] + self.per_metre[0] * h, p[1] + self.per_metre[1] * h, p[2] + h]
    }
}

/// [`post`] leaning by `per_metre` (horizontal offset per metre of height).
fn leaning_post(out: &mut Vec<Triangle>, p: P, height: f64, radius: f64, per_metre: [f64; 2]) {
    let top = [p[0] + per_metre[0] * height, p[1] + per_metre[1] * height, p[2] + height];
    tube(out, [p[0], p[1], p[2] - 0.15], top, radius, radius * 0.8, 5, true, None);
}

/// A thin band `thick` m tall from `a` to `b`, seen from both sides.
fn band(out: &mut Vec<Triangle>, a: P, b: P, thick: f64) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l, 0.];
    let corners = [a, b, [b[0], b[1], b[2] + thick], [a[0], a[1], a[2] + thick]];
    out.extend(quad(corners, UV, n, None));
    out.extend(quad(corners, UV, n.map(|v| -v), None));
}

/// A band from `a` to `b` hanging `sag` m in the middle (two halves).
fn sagging_band(out: &mut Vec<Triangle>, a: P, b: P, sag: f64, thick: f64) {
    let mid = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2., (a[2] + b[2]) / 2. - sag];
    band(out, a, mid, thick);
    band(out, mid, b, thick);
}

/// A wire from `a` to `b` hanging `sag` m in the middle, as two tubes.
fn sagging_wire(out: &mut Vec<Triangle>, a: P, b: P, sag: f64, radius: f64, sides: usize) {
    let mid = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2., (a[2] + b[2]) / 2. - sag];
    tube(out, a, mid, radius, radius, sides, false, None);
    tube(out, mid, b, radius, radius, sides, false, None);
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
        // Wear: this barrier's own hash (its id), for tones, leans, heights and gaps.
        let seed = wear::id_seed(w.id);
        // Fence posts stand a little unevenly spaced.
        let jitter = (w.kind == Barrier::Fence).then_some((seed, 0.18));
        let mut points: Vec<Option<P>> = stations_with(&w.line, step, jitter)
            .into_iter()
            .map(|p| {
                // A fence post is not moved: snapped one by one, the posts on the strip stood off the line their
                // neighbours keep and the wires zigzagged (a surveyed fence on the fitted road, s 5315-5375); the fence
                // breaks there instead.
                let p = match w.kind {
                    Barrier::Fence => (clear(p[0], p[1]) >= FENCE_OFF).then_some(p)?,
                    _ => settle(p, clear, CLEARANCE)?,
                };
                ground(p[0], p[1]).map(|z| [p[0], p[1], z])
            })
            .collect();
        if w.kind == Barrier::GuardRail {
            grade(&mut points);
        }
        if w.kind == Barrier::Wall && w.line.len() >= 2 {
            let length: f64 = w.line.windows(2).map(|s| (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1])).sum();
            let h = w.height.unwrap_or(WALL) - COPING.0;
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
                let tone = (hash(seed, 1) * 6.) as usize % 6;
                pillar(&mut out, [p[0], p[1]], [(q[0] - p[0]) / l, (q[1] - p[1]) / l], p[2], h, 0.3, tone);
            }
        }
        if w.kind == Barrier::Wall {
            let h = w.height.unwrap_or(WALL) - COPING.0;
            for i in (PIER_EVERY..points.len().saturating_sub(1)).step_by(PIER_EVERY) {
                let (Some(p), Some(q)) = (points[i], points[i + 1]) else { continue };
                let l = (q[0] - p[0]).hypot(q[1] - p[1]).max(1e-9);
                let tone = (hash(seed, 1) * 6.) as usize % 6;
                pier(&mut out, [p[0], p[1]], [(q[0] - p[0]) / l, (q[1] - p[1]) / l], p[2], h, 0.3, tone);
            }
        }
        let near = |a: P, b: P| reach((a[0] + b[0]) / 2., (a[1] + b[1]) / 2.) <= COLLIDE_REACH;
        let mut rail_walked = 0.;
        // Fence posts lean a little, each its own way, and stand at uneven heights in weathered tones.
        let leans: Vec<Lean2> = points
            .iter()
            .map(|p| p.map_or(Lean2::default(), |p| Lean2::of(p, reach(p[0], p[1]) <= COLLIDE_REACH)))
            .collect();
        for (i, p) in points.iter().enumerate() {
            match (w.kind, p) {
                (Barrier::Fence, Some(p)) => {
                    let start = out.post.len();
                    let l = leans[i];
                    leaning_post(
                        &mut out.post,
                        *p,
                        (FENCE_WIRES[1] + 0.1) * l.height,
                        FENCE_POST * l.girth,
                        l.per_metre,
                    );
                    wear::retone(&mut out.post[start..], l.tone, wear::POST_TONES.len());
                }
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
        for (span, s) in points.windows(2).enumerate() {
            let (Some(a), Some(b)) = (s[0], s[1]) else { continue };
            let (a2, b2) = ([a[0], a[1]], [b[0], b[1]]);
            match w.kind {
                Barrier::Fence => {
                    // Wires sag between the leaning posts; now and then one is missing or hangs slack.
                    let k = span as u64;
                    let broken = hash(seed, 700 + k) < 0.05;
                    let missing = (hash(seed, 800 + k) * FENCE_WIRES.len() as f64) as usize;
                    for (wi, h) in FENCE_WIRES.into_iter().enumerate() {
                        if broken && wi == missing {
                            continue;
                        }
                        let slack = if hash(seed, 900 + k * 4 + wi as u64) < 0.06 { 0.3 } else { 0. };
                        let sag = 0.03 + 0.07 * hash(seed, 1000 + k * 4 + wi as u64) + slack;
                        let (pa, pb) = (leans[span].attach(a, h), leans[span + 1].attach(b, h));
                        sagging_band(&mut out.wire, pa, pb, sag, WIRE);
                    }
                    if hash(seed, 1100 + k) < STICKS {
                        // A stick in the span: thin, shorter than the posts, leaning its own way.
                        let t = 0.3 + 0.4 * hash(seed, 1200 + k);
                        let foot: P = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
                        let l = Lean2::of(foot, false);
                        let start = out.post.len();
                        let tall = FENCE_WIRES[1] * (0.8 + 0.25 * hash(seed, 1300 + k));
                        leaning_post(&mut out.post, foot, tall, 0.012 + 0.01 * l.girth, l.per_metre.map(|v| v * 1.5));
                        wear::retone(&mut out.post[start..], l.tone, wear::POST_TONES.len());
                    }
                }
                Barrier::GuardRail => {
                    if textured_rails {
                        beam_uv(&mut out.beam_uv, a, b, &mut rail_walked);
                    } else {
                        beam(&mut out.steel, a, b, &|_, _| UV[0]);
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
                    let body = if kind == Barrier::Wall { h - COPING.0 } else { h };
                    let s = [walked, walked + (b2[0] - a2[0]).hypot(b2[1] - a2[1])];
                    // Wear, drawn only: a wall that collides keeps within 7 cm of its height and 1.2 degrees of upright.
                    let near_seg = near(a, b);
                    let top_h = |d: f64| {
                        let amp = if near_seg { 0.07 } else { 0.1 * h + 0.05 };
                        (body
                            + amp * (noise(seed ^ 3, d / 6.) * 2. - 1.)
                            + 0.025 * (noise(seed ^ 4, d / 1.3) * 2. - 1.))
                            .max(WALL_LEAST)
                    };
                    let lean_at = |d: f64| {
                        let max = if near_seg { 1.2 } else { 2.5f64 };
                        (max.to_radians() * (noise(seed ^ 5, d / 12.) * 2. - 1.)).tan() * top_h(d)
                    };
                    let (feet, tops) = ([a[2] - drop, b[2] - drop], [a[2] + top_h(s[0]), b[2] + top_h(s[1])]);
                    let k0 = (hash(seed, 1) * 6.) as usize % 6;
                    let stretch = ((s[0] + s[1]) / 10.) as u64;
                    let tone = if hash(seed, 100 + stretch) < 0.18 {
                        (k0 + 1 + (hash(seed, 200 + stretch) * 5.) as usize) % 6
                    } else {
                        k0
                    };
                    let lean = ([0.; 2], [lean_at(s[0]), lean_at(s[1])]);
                    block(&mut out, a2, b2, s, feet, tops, half, false, (tone, lean));
                    if w.kind == Barrier::Wall {
                        // Capstones: some missing, the rest of uneven height and not quite in line.
                        let piece = (s[0] / RAIL_STEP).round() as u64;
                        if hash(seed, 300 + piece) >= 0.12 {
                            let rise = COPING.0 * (0.7 + 0.6 * hash(seed, 400 + piece));
                            let shift = (hash(seed, 500 + piece) - 0.5) * 0.04;
                            let cap = [tops[0] - 0.02, tops[1] - 0.02];
                            let top_lean = [lean.1[0] + shift, lean.1[1] + shift];
                            block(
                                &mut out,
                                a2,
                                b2,
                                s,
                                cap,
                                [cap[0] + rise + 0.02, cap[1] + rise + 0.02],
                                half + COPING.1,
                                false,
                                (tone, (top_lean, top_lean)),
                            );
                        }
                        // Moss at the foot, in patches.
                        let moss = |d: f64| (noise(seed ^ 6, d / 3.5) - 0.5).max(0.) * 0.9;
                        if moss(s[0]) + moss(s[1]) > 0. {
                            let foot = [a[2] - 0.05, b[2] - 0.05];
                            let tops = [foot[0] + 0.03 + moss(s[0]), foot[1] + 0.03 + moss(s[1])];
                            block(&mut out, a2, b2, s, foot, tops, half + 0.015, false, (wear::MOSS, STRAIGHT));
                        }
                    }
                    walked = s[1];
                    if near_seg {
                        prism(&mut out.collision, a2, b2, feet, [a[2] + h, b[2] + h], half, Some(wall));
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
            species: Default::default(),
            source: crate::trees::Source::Lidar,
            hand_kind: false,
            leaves: None,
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
    fn a_named_hedge_way_goes_with_its_shrubs_and_nothing_else() {
        let mut ways = vec![
            Way { id: 7, ..way(Barrier::Hedge, &[[0., 0.], [20., 0.]]) },
            Way { id: 8, ..way(Barrier::Hedge, &[[0., 10.], [20., 10.]]) },
            Way { id: 7, ..way(Barrier::Fence, &[[0., 20.], [20., 20.]]) },
        ];
        let mut placements = vec![shrub(5., 1.2, 1.4), shrub(5., 2.5, 1.4), shrub(5., 10., 1.4), shrub(5., 20., 1.)];
        placements.push(TreePlacement { fill: true, ..shrub(9., 0.5, 1.) });
        placements.push(TreePlacement { kind: Kind::Broadleaf, ..shrub(12., 0., 9.) });
        let filled = fill_hedges(&mut placements, &ways[..1], &flat, &|_, _| true);
        assert!(filled > 10);
        assert_eq!(drop_hedges(&mut placements, &mut ways, &[7]), (1, filled + 1));
        // The other hedge, the fence of the same id, the shrub 2.5 m off, the understorey and the tree stay.
        assert_eq!(ways.iter().map(|w| w.id).collect::<Vec<_>>(), [8, 7]);
        assert_eq!(placements.len(), 5);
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
    fn a_surveyed_hedge_takes_up_the_shrubs_about_its_line_and_stands_as_a_row() {
        let mut placements = vec![shrub(2., 1.2, 2.2), shrub(12., -1., 1.1), shrub(12., 5., 3.), shrub(25., 0., 2.)];
        let line = vec![[0., 0.], [24., 0.]];
        // Twice, as the survey's overlapping pages give it; nothing stands or is taken from 22 m on.
        let (taken, stood) = stand_hedges(&mut placements, &[line.clone(), line], &flat, &|e, _| e < 22.);
        assert_eq!((taken, stood), (2, 19));
        let row: Vec<&TreePlacement> = placements.iter().filter(|t| t.source == crate::trees::Source::Hedge).collect();
        assert!(row.iter().all(|t| t.n == 0. && t.e < 22.), "{row:?}");
        let at = |e: f64| row.iter().min_by(|a, b| (a.e - e).abs().total_cmp(&(b.e - e).abs())).unwrap().height;
        assert_eq!((at(2.4), at(12.), at(19.2)), (2.2, 1.1, 1.4));
        assert_eq!(placements.iter().filter(|t| t.source == crate::trees::Source::Lidar).count(), 2);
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
    fn a_wall_opens_where_a_track_crosses_it_and_not_where_one_runs_along_it() {
        let wall = Way { id: 1, kind: Barrier::Wall, line: vec![[0., 5.], [40., 5.]], height: None, half: None };
        let across: Vec<[f64; 2]> = (0..=20).map(|i| [20., f64::from(i)]).collect();
        let along: Vec<[f64; 2]> = (0..=40).map(|i| [f64::from(i), 5.5]).collect();
        let (ways, opened) = open_at(vec![wall.clone()], &[(&across, 1.5)]);
        assert_eq!((ways.len(), opened), (2, 1));
        assert!(ways.iter().all(|w| w.line.iter().all(|p| (p[0] - 20.).abs() >= 2.)), "{ways:?}");
        let (ways, opened) = open_at(vec![wall], &[(&along, 1.5)]);
        assert_eq!((ways.len(), opened), (1, 0));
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
        // Each wire hangs in two tubes of 6 faces; now and then one is missing.
        assert!(all.steel.len() <= (xs.len() - 1) * 3 * 12 && all.steel.len() >= (xs.len() - 1) * 2 * 12);
        assert_eq!(all.collision.len(), xs.len() * 6);
        let gap = pasture(&line, true, &flat, &|_, _| 50., &|p| (p[0] - 25.).abs() < SIDE_ROAD_GAP, 7);
        assert!(gap.collision.is_empty());
        assert!(gap.post.len() < all.post.len() && gap.steel.len() < all.steel.len());
        // A post or two left between a gap and the fence's end are left out too.
        let long = vec![vec![[0., 0.], [36., 0.]]];
        let xs = stations(&long[0], POST_STEP);
        let cut = |p: [f64; 2]| (27. ..32.).contains(&p[0]);
        let (before, after) = (xs.iter().filter(|p| p[0] < 27.).count(), xs.iter().filter(|p| p[0] >= 32.).count());
        assert!((1..=STUB_POSTS).contains(&after), "{after} posts after the gap");
        let stub = pasture(&long, true, &flat, &|_, _| 5., &cut, 7);
        assert_eq!(stub.post.len(), before * 16, "no post after the gap");
    }

    #[test]
    fn walls_fences_and_rails_are_drawn_off_the_road_and_collide_when_near() {
        let ways = vec![
            way(Barrier::Wall, &[[0., 0.], [20., 0.]]),
            way(Barrier::Fence, &[[0., 5.], [20., 5.]]),
            way(Barrier::GuardRail, &[[0., 8.], [20., 8.]]),
        ];
        let near = build(&ways, &flat, &|_, _| 5., &|_, _| 5., 7, false);
        // Ten stretches of a wall: two faces and a top each, capstones and moss on some, two pillars and two piers.
        assert!(near.stone.len() >= 6 * 10 + 2 * 20 + 20 * 2 && near.stone.len() <= 12 * 10 + 6 * 10 + 2 * 20 + 20 * 2);
        assert!(!near.post.is_empty() && !near.steel.is_empty());
        assert!(near.collision.iter().all(|t| t.material == Some(7)));
        assert_eq!(near.collision.len(), 6 * 10 + 6 * 10);
        let far = build(&ways, &flat, &|_, _| 5., &|_, _| 50., 7, false);
        assert!(far.collision.is_empty());
        let road = build(&ways, &flat, &|_, n| if n < 6. { 0. } else { 5. }, &|_, _| 50., 7, false);
        assert!(road.stone.is_empty() && road.post.len() < near.post.len());
    }

    #[test]
    fn a_walls_height_is_its_copings_top() {
        // Short walls (no pillars, no piers) near the road, each its own wear: the highest stone of each over the ground.
        let top = |height: f64| {
            let tops = (1..=20).map(|id| {
                let wall = Way { id, height: Some(height), ..way(Barrier::Wall, &[[0., 0.], [5., 0.]]) };
                let drawn = build(&[wall], &flat, &|_, _| 5., &|_, _| 5., 7, false);
                drawn.stone.iter().flat_map(|t| t.pos).map(|p| p[2] - 10.).fold(f64::MIN, f64::max)
            });
            tops.sum::<f64>() / 20.
        };
        assert!((0.85..1.0).contains(&top(0.9)), "{}", top(0.9));
        assert!((0.3..0.45).contains(&top(0.35)), "{}", top(0.35));
    }

    #[test]
    fn rail_grading_moves_the_beam_and_posts_to_their_own_means() {
        let rgba: Vec<u8> = (0..100).flat_map(|i| [140 + (i % 7) as u8, 141, 139, 255]).collect();
        let (w, h, out) = grade_rail_texture("rail_steel", (10, 10, rgba.clone()));
        assert_eq!((w, h), (10, 10));
        let mean = |k: usize| out.chunks_exact(4).map(|p| f64::from(p[k])).sum::<f64>() / 100.;
        assert!((mean(0) - 38.).abs() < 2., "{}", mean(0));
        // The photo's variation about the mean is kept (a little damped).
        assert!(out.iter().step_by(4).min() < out.iter().step_by(4).max());
        let (_, _, post) = grade_rail_texture("rail_post", (10, 10, rgba.clone()));
        assert!(post[0] < out[0], "posts darker than the beam");
        let (_, _, other) = grade_rail_texture("pole_wood", (10, 10, rgba));
        assert_eq!(other[0], 140, "other textures untouched");
    }

    #[test]
    fn parallel_fence_rows_keep_one_and_clip_the_other_to_its_overlap() {
        let road = &|_: f64, _: f64| 0.;
        let run = |s: FenceSource, line: &[[f64; 2]]| FenceRun { source: s, line: line.to_vec(), tag: 0 };
        // A PICC fence doubling the hand list's fence for 60 m is dropped where they overlap (a metre past each
        // end) and keeps its own 20 m stretch past the hand fence's end.
        let out = dedupe_fences(
            vec![run(FenceSource::Hand, &[[0., 0.], [100., 0.]]), run(FenceSource::Picc, &[[20., 2.], [120., 2.]])],
            road,
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].line, vec![[0., 0.], [100., 0.]]);
        assert_eq!(out[0].source, FenceSource::Hand);
        let kept = &out[1].line;
        assert_eq!(out[1].source, FenceSource::Picc);
        assert!((kept.first().unwrap()[0] - 99.).abs() < 0.02 && kept.first().unwrap()[1] == 2.);
        assert_eq!(*kept.last().unwrap(), [120., 2.]);
        assert!((kept.len() as f64 - 22.).abs() < 2., "{}", kept.len());
        // A short overlap under 10 m stays: pastures keep both sides of a field gate.
        let out = dedupe_fences(
            vec![run(FenceSource::Hand, &[[0., 0.], [100., 0.]]), run(FenceSource::Picc, &[[40., 2.], [48., 2.]])],
            road,
        );
        assert_eq!(out.len(), 2, "{out:?}");
    }

    #[test]
    fn crossing_fences_and_continuations_are_kept() {
        let road = &|_: f64, _: f64| 0.;
        let run = |s: FenceSource, line: &[[f64; 2]]| FenceRun { source: s, line: line.to_vec(), tag: 0 };
        // A fence crossing the kept one at a right angle stays, whole.
        let out = dedupe_fences(
            vec![run(FenceSource::Hand, &[[0., 0.], [100., 0.]]), run(FenceSource::Picc, &[[50., -30.], [50., 30.]])],
            road,
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].line, vec![[50., -30.], [50., 30.]]);
        // So does a fence at 25 degrees: past the 20-degree parallel gate.
        let far = [40. + 60. * 25f64.to_radians().cos(), -20. + 60. * 25f64.to_radians().sin()];
        let out = dedupe_fences(
            vec![run(FenceSource::Hand, &[[0., 0.], [100., 0.]]), run(FenceSource::Picc, &[[40., -20.], far])],
            road,
        );
        assert_eq!(out.len(), 2, "{out:?}");
        // A fence continuing the kept one end to end stays.
        let out = dedupe_fences(
            vec![run(FenceSource::Picc, &[[0., 0.], [50., 0.]]), run(FenceSource::Picc, &[[50., 0.], [100., 0.]])],
            road,
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].line, vec![[50., 0.], [100., 0.]]);
        // A fence meeting the kept one's middle at a corner (a T junction) stays.
        let out = dedupe_fences(
            vec![run(FenceSource::Picc, &[[0., 0.], [100., 0.]]), run(FenceSource::Picc, &[[50., 0.], [50., 40.]])],
            road,
        );
        assert_eq!(out.len(), 2, "{out:?}");
    }

    #[test]
    fn lower_sources_go_and_the_nearer_fence_wins_within_one_source() {
        let road = &|_: f64, _: f64| 0.;
        let run = |s: FenceSource, line: &[[f64; 2]]| FenceRun { source: s, line: line.to_vec(), tag: 0 };
        // OSM beats PICC on the same stretch.
        let out = dedupe_fences(
            vec![run(FenceSource::Picc, &[[10., 2.], [90., 2.]]), run(FenceSource::Osm, &[[0., 0.], [100., 0.]])],
            road,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].source, FenceSource::Osm);
        // Within one source the stretch nearer the road (n = 1) is kept; the further one keeps only its own
        // stretch past the kept one's end.
        let road = &|_: f64, n: f64| (n - 1.).abs();
        let out = dedupe_fences(
            vec![run(FenceSource::Picc, &[[0., 5.], [60., 5.]]), run(FenceSource::Picc, &[[10., 2.], [70., 2.]])],
            road,
        );
        assert_eq!(out.len(), 2, "{out:?}");
        assert!((out[0].line[0][1] - 2.).abs() < 1e-9, "{:?}", out[0].line[0]);
        assert_eq!(out[0].line, vec![[10., 2.], [70., 2.]]);
        assert_eq!(*out[1].line.first().unwrap(), [0., 5.]);
        assert!((out[1].line.last().unwrap()[0] - 11.).abs() < 0.02);
        // An exact fetch duplicate (the PICC pages overlap) goes whatever its length.
        let out = dedupe_fences(
            vec![run(FenceSource::Picc, &[[0., 0.], [50., 0.]]), run(FenceSource::Picc, &[[10., 0.], [15., 0.]])],
            &|_: f64, _: f64| 0.,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].line, vec![[0., 0.], [50., 0.]]);
    }

    #[test]
    fn a_rails_beam_keeps_a_slope_and_levels_a_bump() {
        let slope: Vec<Option<P>> = (0..10).map(|i| Some([f64::from(i) * 2., 0., f64::from(i) * 0.2])).collect();
        let mut graded = slope.clone();
        grade(&mut graded);
        assert!(graded.iter().zip(&slope).all(|(a, b)| (a.unwrap()[2] - b.unwrap()[2]).abs() < 1e-9));
        // A 0.6 m mound under one station, and a missing station that ends the run.
        let mut bump: Vec<Option<P>> =
            (0..12).map(|i| Some([f64::from(i) * 2., 0., if i == 4 { 0.6 } else { 0. }])).collect();
        bump[9] = None;
        grade(&mut bump);
        assert!(bump.iter().flatten().all(|p| p[2] < 0.21), "{bump:?}");
        assert!(bump[9].is_none() && bump[8].unwrap()[2] == 0. && bump[10].unwrap()[2] == 0.);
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
        // The beam: four folded faces a side per 2 m section, u in repeats of 4 m, v in the steel subrect.
        assert!(!tex.beam_uv.is_empty() && !tex.post_uv.is_empty());
        assert!(tex.beam_uv.len() == plain.steel.len() && tex.post_uv.len() == plain.post.len());
        assert!(tex.beam_uv.iter().all(|t| t
            .uv
            .iter()
            .all(|uv| uv[0] >= RAIL_STEEL_UV[0] && RAIL_STEEL_UV[1] <= uv[1] && uv[1] <= RAIL_STEEL_UV[3])));
        assert!(tex.post_uv.iter().all(|t| t.uv.iter().all(|uv| RAIL_POST_UV[0] <= uv[0]
            && uv[0] <= RAIL_POST_UV[2]
            && RAIL_POST_UV[1] <= uv[1]
            && uv[1] <= RAIL_POST_UV[3])));
    }
}
