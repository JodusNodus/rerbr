//! The rally day's furniture every stage gets without a survey (`--rally-furniture auto`): each side road closed with a
//! tape, a marshal and often a few spectators behind it; the start's boards, banner, tent and taped crowd; the flying
//! finish's boards and the stop behind it. All of it joins the edits as `rally/` props and `rally_tape` fences, so it is
//! drawn, written and moved behind tapes as the hand-placed furniture is. A junction the edits already furnish (a rally
//! prop or tape within [`HAND_NEAR`] m of its mouth) is left to them.
use crate::osmroads::SideRoad;
use crate::wear::{hash, place_seed};
use rbr_btb_writer::road::Line;
use rbr_stage_edits::{Edits, Fence, FenceType, Kind, Prop};

/// The edits' own rally furniture this near a side road's mouth (m) keeps the rule off it.
pub const HAND_NEAR: f64 = 30.;
/// A side road is closed this far from the stage road's edge (m), or at its end if it is shorter.
const CLOSE_AT: usize = 14;
/// The shortest side road that is closed (m).
const SHORTEST: usize = 6;
/// The tape reaches this far past the side road's edge on either side (m).
const TAPE_PAST: f64 = 1.;
/// The share of the closed roads (lanes and tracks) where spectators stand.
const WATCHED: (f64, f64) = (0.6, 0.25);
/// The watchers' cars park along a closed lane from this far past its tape, one every so far (m), their middles this
/// far outside its edge.
const PARK_FROM: usize = 8;
const PARK_STEP: usize = 6;
const PARK_OFF: f64 = 1.1;

/// What the rule adds.
#[derive(Default)]
pub struct Furniture {
    pub props: Vec<Prop>,
    pub fences: Vec<Fence>,
    /// Side roads closed, and those left to the edits.
    pub closed: usize,
    pub hand: usize,
}

/// The compass heading (degrees clockwise from north) of the direction `d`.
fn yaw(d: [f64; 2]) -> f64 {
    d[0].atan2(d[1]).to_degrees().rem_euclid(360.)
}

fn rally(id: &str, at: [f64; 2], facing: [f64; 2]) -> Prop {
    Prop { e: at[0], n: at[1], yaw: yaw(facing), kind: Kind::Model { id: format!("rally/{id}"), scale: 1. } }
}

fn tape(line: Vec<[f64; 2]>) -> Fence {
    Fence { line, kind: FenceType::RallyTape, height: 1.2 }
}

/// Whether the edits hold rally furniture within `reach` m of `p`.
fn furnished(edits: &Edits, p: [f64; 2], reach: f64) -> bool {
    let near = |q: [f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]) <= reach;
    let prop = |q: &Prop| matches!(&q.kind, Kind::Model { id, .. } if id.starts_with(crate::rally::PREFIX));
    edits.props.iter().any(|q| prop(q) && near([q.e, q.n]))
        || edits
            .fences
            .iter()
            .any(|f| matches!(f.kind, FenceType::RallyTape | FenceType::Net) && f.line.iter().any(|&q| near(q)))
}

/// A tape across each side road with a marshal at its end and, on many, spectators behind it.
pub fn junctions(roads: &[SideRoad], edits: &Edits) -> Furniture {
    let mut out = Furniture::default();
    for road in roads.iter().filter(|r| !r.branch && r.points.len() > SHORTEST) {
        let mouth = road.points[0];
        if furnished(edits, mouth, HAND_NEAR) {
            out.hand += 1;
            continue;
        }
        let k = CLOSE_AT.min(road.points.len() - 2);
        let (c, next) = (road.points[k], road.points[k + 1]);
        let l = (next[0] - c[0]).hypot(next[1] - c[1]).max(1e-9);
        // Away from the stage road, and across the side road.
        let (away, across) =
            ([(next[0] - c[0]) / l, (next[1] - c[1]) / l], [(next[1] - c[1]) / l, -(next[0] - c[0]) / l]);
        let half = (road.width / 2. + TAPE_PAST).min(crate::barriers::RALLY_SPAN / 2.);
        let at = |x: f64, y: f64| [c[0] + across[0] * x + away[0] * y, c[1] + across[1] * x + away[1] * y];
        // Two points: one span from stake to stake (`barriers::pasture_with`).
        out.fences.push(tape(vec![at(-half, 0.), at(half, 0.)]));
        let seed = place_seed(mouth[0], mouth[1]);
        let back = [-away[0], -away[1]];
        let lane = !matches!(road.class.as_str(), "track" | "path" | "footway" | "cycleway" | "bridleway");
        // The marshal stands at the tape's end, on the side the hash picks; a lane's post is often two.
        let side = if hash(seed, 61) < 0.5 { -1. } else { 1. };
        if lane {
            let id = if hash(seed, 62) < 0.35 { "marshal_pair" } else { "marshal" };
            out.props.push(rally(id, at(side * (half - 0.6), 0.8), back));
        }
        let share = if lane { WATCHED.0 } else { WATCHED.1 };
        if hash(seed, 63) < share {
            let most = if lane { 12. } else { 5. };
            let count = 2 + (hash(seed, 64) * most) as usize;
            out.props.push(rally(&format!("crowd_{count}"), at(-side * 0.4, 1.2), back));
            // The watchers' cars along the closed lane past the tape, on the crowd's side, nose to tail.
            if lane {
                let cars = 1 + (hash(seed, 65) * 3.) as usize;
                for j in 0..cars {
                    let i = k + PARK_FROM + PARK_STEP * j;
                    if i + 1 >= road.points.len() {
                        break;
                    }
                    let (a, b) = (road.points[i], road.points[i + 1]);
                    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
                    let (along, out_dir) =
                        ([(b[0] - a[0]) / l, (b[1] - a[1]) / l], [(b[1] - a[1]) / l, -(b[0] - a[0]) / l]);
                    let off = -side * (road.width / 2. + PARK_OFF);
                    let nose = if hash(seed, 66 + j as u64) < 0.5 { along } else { [-along[0], -along[1]] };
                    out.props.push(rally("car", [a[0] + out_dir[0] * off, a[1] + out_dir[1] * off], nose));
                }
            }
        }
        out.closed += 1;
    }
    out
}

/// The point of `line` at arc `s` with the unit direction of travel there, and the paved half width (`half` per
/// point).
fn station(line: &Line, half: &[f64], s: f64) -> ([f64; 2], [f64; 2], f64) {
    let i = line.at.partition_point(|&a| a < s).clamp(1, line.at.len() - 1);
    let (a, b) = (line.points[i - 1], line.points[i]);
    let span = (line.at[i] - line.at[i - 1]).max(1e-9);
    let t = ((s - line.at[i - 1]) / span).clamp(0., 1.);
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    ([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], [(b[0] - a[0]) / l, (b[1] - a[1]) / l], half[i])
}

/// The direction of travel at arc `s`.
fn line_dir(line: &Line, s: f64) -> [f64; 2] {
    station(line, &vec![0.; line.at.len()], s).1
}

/// Boards stand this far outside the paved edge (m).
const BOARD_OFF: f64 = 0.7;
/// The tapes of the start and the finish stand this far outside the paved edge (m).
const TAPE_OFF: f64 = 1.6;

/// The stop control stands this far behind the flying finish (m), or nearer where the stage's road ends sooner.
const STOP_AFTER: f64 = 150.;

/// The start's and the flying finish's furniture: `start` and `finish` are their arcs on `line` (`None`: this cut of
/// the stage has no such end), `half` the paved half width per point.
pub fn controls(line: &Line, half: &[f64], start: Option<f64>, finish: Option<f64>) -> Furniture {
    let mut out = Furniture::default();
    let (first, last) = (line.at[0], line.at[line.at.len() - 1]);
    // The place `off` m outside the paved edge at arc `s`, on the right (`right` 1) or the left (-1), with the
    // direction of travel and the direction out.
    let beside = |s: f64, right: f64, off: f64| {
        let (p, t, w) = station(line, half, s.clamp(first, last));
        let out = [t[1] * right, -t[0] * right];
        ([p[0] + out[0] * (w + off), p[1] + out[1] * (w + off)], t, out)
    };
    // A board on both sides at `s`, facing the car that comes.
    let pair = |out: &mut Furniture, s: f64, id: &str| {
        for right in [-1., 1.] {
            let (p, t, _) = beside(s, right, BOARD_OFF);
            out.props.push(rally(id, p, [-t[0], -t[1]]));
        }
    };
    let taped = |from: f64, to: f64, right: f64| {
        let n = ((to - from) / 5.).ceil().max(1.) as usize;
        tape((0..=n).map(|k| beside(from + (to - from) * k as f64 / n as f64, right, TAPE_OFF).0).collect())
    };
    // The start: the red flag at the line, the zone's end 50 m on, tapes either side with the marshals' tent and the
    // banner behind the right one and people behind the left.
    if let Some(start) = start {
        pair(&mut out, start, "tc_start");
        pair(&mut out, start + 50., "tc_zone_end");
        // The lights stand at the line on the driver's side of a left-hand-drive car, a radio point's board behind.
        let (lights, _, toward) = beside(start + 0.5, -1., 0.5);
        out.props.push(rally(
            "start_lights",
            lights,
            [-toward[0] * 0.5 - line_dir(line, start)[0], -toward[1] * 0.5 - line_dir(line, start)[1]],
        ));
        let (radio, t, _) = beside(start - 12., 1., BOARD_OFF);
        out.props.push(rally("tc_radio", radio, [-t[0], -t[1]]));
        // The arch over the road 3 m before the line, its legs 0.9 m off the asphalt; the starter at the car's door.
        let (middle, t, w) = station(line, half, (start - 3.).clamp(first, last));
        let span = ((2. * w + 1.8) * 10.).round().clamp(30., 255.);
        out.props.push(rally(&format!("arch_{span}"), middle, [-t[0], -t[1]]));
        // A feather flag either side just past the arch.
        for right in [-1., 1.] {
            let (flag, t, _) = beside(start - 1.5, right, 1.1);
            out.props.push(rally("feather_flag", flag, [-t[0], -t[1]]));
        }
        let (starter, _, toward) = beside(start - 0.5, -1., 0.9);
        out.props.push(rally("starter", starter, [-toward[0], -toward[1]]));
        // The tapes: the right one leaves the tent's place at the road free.
        out.fences.push(taped(start - 20., start + 25., -1.));
        out.fences.push(taped(start - 20., start - 7., 1.));
        out.fences.push(taped(start - 0.5, start + 25., 1.));
        let (tent, _, toward) = beside(start - 3.8, 1., 2.4);
        out.props.push(rally("gazebo", tent, [-toward[0], -toward[1]]));
        let (post, _, toward) = beside(start + 1.5, 1., TAPE_OFF + 0.8);
        out.props.push(rally("marshal_pair", post, [-toward[0], -toward[1]]));
        let (cloth, _, toward) = beside(start + 12., 1., TAPE_OFF + 0.8);
        out.props.push(rally("banner_start", cloth, [-toward[0], -toward[1]]));
        let (crowd, _, toward) = beside(start + 8., -1., TAPE_OFF + 0.8);
        out.props.push(rally("crowd_18", crowd, [-toward[0], -toward[1]]));
    }
    let Some(finish) = finish else { return out };
    // The flying finish: the yellow chequered flag 100 m before it, the red at the line, the stop behind it where the
    // stage's road ends.
    pair(&mut out, finish - 100., "tc_finish_warning");
    pair(&mut out, finish, "tc_finish");
    // The timing beam's two boxes face each other across the line.
    for right in [-1., 1.] {
        let (p, _, toward) = beside(finish, right, 0.4);
        out.props.push(rally("timing_beam", p, [-toward[0], -toward[1]]));
    }
    let stop = (finish + STOP_AFTER).min(last - 15.);
    if stop > finish + 10. {
        pair(&mut out, stop, "tc_stop");
        let (tent, _, toward) = beside(stop - 4., 1., BOARD_OFF + 2.6);
        out.props.push(rally("gazebo", tent, [-toward[0], -toward[1]]));
        let (post, _, toward) = beside(stop - 1., 1., BOARD_OFF + 0.6);
        out.props.push(rally("marshal_pair", post, [-toward[0], -toward[1]]));
        // The marshals' car behind their tent, along the road.
        let (car, t, _) = beside(stop - 12., 1., BOARD_OFF + 2.4);
        out.props.push(rally("car", car, t));
    }
    out
}

/// The places tried for the flying finish's watchers, in turn: (metres from the line, side). Before the line on the
/// left first, then the right, then further back and past it.
const FINISH_WATCH: [(f64, f64); 8] =
    [(-6., -1.), (-6., 1.), (-35., -1.), (-35., 1.), (25., -1.), (25., 1.), (-65., -1.), (-65., 1.)];

/// The flying finish's watchers once the hedges stand (`controls` places its boards before): a tape 28 m long and a
/// crowd behind it at the first of [`FINISH_WATCH`] whose verge no hedge screens; none where all are (`closed` 0).
pub fn finish_watch(line: &Line, half: &[f64], finish: Option<f64>, screened: &dyn Fn(f64, f64) -> bool) -> Furniture {
    let mut out = Furniture::default();
    let Some(finish) = finish else { return out };
    let (first, last) = (line.at[0], line.at[line.at.len() - 1]);
    let Some((at, side)) = FINISH_WATCH
        .iter()
        .map(|&(ds, side)| (finish + ds, side))
        .filter(|&(at, _)| at - 14. >= first && at + 14. <= last)
        .find(|&(at, side)| cut_share(line, half, at - 14., at + 14., side, screened) <= SCREENED_MAX)
    else {
        return out;
    };
    let beside = |s: f64, off: f64| {
        let (p, t, w) = station(line, half, s);
        let o = [t[1] * side, -t[0] * side];
        ([p[0] + o[0] * (w + off), p[1] + o[1] * (w + off)], o)
    };
    out.fences.push(tape((0..=6).map(|k| beside(at - 14. + 28. * f64::from(k) / 6., TAPE_OFF).0).collect()));
    let (crowd, o) = beside(at, TAPE_OFF + 0.8);
    out.props.push(rally("crowd_12", crowd, [-o[0], -o[1]]));
    out.closed = 1;
    out
}

/// A corner is watched where the road turns at least this far (degrees) over [`TURN_OVER`] m: a hairpin or a tight
/// bend (a radius under about 35 m).
const TURN_MIN: f64 = 50.;
const TURN_OVER: f64 = 30.;
/// Watched corners stand at least this far apart (m), and this far from the start and the finish.
const CORNER_APART: f64 = 300.;
const CORNER_ENDS: f64 = 120.;
/// The inside's tape stands this far outside the paved edge (m) and reaches this far either side of the apex.
const CORNER_TAPE: (f64, f64) = (3., 15.);
/// The watchers' cars stand this far behind the tape (m).
const CORNER_PARK: f64 = 9.;

/// The turn of `line` (degrees, left positive) over `over` m about arc `s`, summed in 2 m steps so a hairpin's half
/// turn is not wrapped.
fn turn(line: &Line, s: f64, over: f64) -> f64 {
    let (first, last) = (line.at[0], line.at[line.at.len() - 1]);
    let heading = |s: f64| {
        let d = line_dir(line, s.clamp(first, last));
        d[1].atan2(d[0])
    };
    let steps = ((over / 2.) as usize).max(1);
    let at = |k: usize| heading(s - over / 2. + over * k as f64 / steps as f64);
    let pi = std::f64::consts::PI;
    (1..=steps).map(|k| (at(k) - at(k - 1) + pi).rem_euclid(2. * pi) - pi).sum::<f64>().to_degrees()
}

/// The tight corners' spectators and straw (Spa Rally's hairpins, the event's photos): a taped crowd on the inside
/// with a marshal, square bales on the outside past the apex. `start` and `finish` keep their zones free; a corner
/// whose inside `edits` already furnish keeps its bales only.
pub fn corners(
    line: &Line,
    half: &[f64],
    start: Option<f64>,
    finish: Option<f64>,
    edits: &Edits,
    screened: &dyn Fn(f64, f64) -> bool,
) -> Furniture {
    let mut out = Furniture::default();
    let (first, last) = (line.at[0], line.at[line.at.len() - 1]);
    let turn = |s: f64| turn(line, s, TURN_OVER);
    let near_end = |s: f64| [start, finish].iter().flatten().any(|&e| (s - e).abs() < CORNER_ENDS);
    let mut found: Vec<(f64, f64)> = Vec::new();
    let mut s = first + TURN_OVER;
    while s < last - TURN_OVER {
        let t = turn(s);
        if t.abs() >= TURN_MIN && !near_end(s) {
            found.push((s, t));
        }
        s += 2.;
    }
    // The sharpest first, each keeping the others off its stretch.
    found.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()).then(a.0.total_cmp(&b.0)));
    let mut kept: Vec<(f64, f64)> = Vec::new();
    for c in found {
        if kept.iter().all(|k| (k.0 - c.0).abs() >= CORNER_APART) {
            kept.push(c);
        }
    }
    kept.sort_by(|a, b| a.0.total_cmp(&b.0));
    let beside = |s: f64, right: f64, off: f64| {
        let (p, t, w) = station(line, half, s.clamp(first, last));
        let o = [t[1] * right, -t[0] * right];
        ([p[0] + o[0] * (w + off), p[1] + o[1] * (w + off)], o)
    };
    for (apex, t) in kept {
        // A left turn's inside is on the left.
        let inside = if t > 0. { -1. } else { 1. };
        // Bales on the outside from the apex on, the long side to the road.
        for k in 0..3 {
            let (p, o) = beside(apex + 3. * k as f64, -inside, 1.5);
            out.props.push(rally("bale_square", p, [-o[0], -o[1]]));
        }
        let (spot, o) = beside(apex, inside, CORNER_TAPE.0 + 1.5);
        if furnished(edits, spot, 20.) {
            out.hand += 1;
            continue;
        }
        let (from, to) = (apex - CORNER_TAPE.1, apex + CORNER_TAPE.1);
        // Nobody watches from behind a hedge.
        if cut_share(line, half, from, to, inside, screened) > SCREENED_MAX {
            continue;
        }
        out.fences
            .push(tape((0..=6).map(|k| beside(from + (to - from) * k as f64 / 6., inside, CORNER_TAPE.0).0).collect()));
        let seed = place_seed(spot[0], spot[1]);
        let count = 6 + (hash(seed, 71) * 14.) as usize;
        out.props.push(rally(&format!("crowd_{count}"), spot, [-o[0], -o[1]]));
        let (post, o) = beside(apex - CORNER_TAPE.1 + 1., inside, CORNER_TAPE.0 + 0.8);
        out.props.push(rally("marshal", post, [-o[0], -o[1]]));
        if hash(seed, 72) < 0.5 {
            let (cam, o) = beside(apex + CORNER_TAPE.1 - 2., inside, CORNER_TAPE.0 + 1.);
            out.props.push(rally("photographer", cam, [-o[0], -o[1]]));
        }
        // Their cars in a row behind them, noses to the road (each left out where it cannot stand); inside a hairpin
        // too tight to hold them (its radius about the window over the turn), well out on its outside.
        let radius = TURN_OVER / t.abs().to_radians();
        let (park_side, park_off) = match radius > station(line, half, apex).2 + CORNER_TAPE.0 + CORNER_PARK + 4. {
            true => (inside, CORNER_TAPE.0 + CORNER_PARK),
            false => (-inside, CORNER_PARK + 12.),
        };
        let cars = 2 + (hash(seed, 73) * 3.) as usize;
        for j in 0..cars {
            let along = (j as f64 - (cars - 1) as f64 / 2.) * 2.8;
            let (spot, o) = beside(apex + along, park_side, park_off);
            out.props.push(rally("car", spot, [-o[0], -o[1]]));
        }
        out.closed += 1;
    }
    out
}

/// A watched stretch is looked for every so far along the stage (m), and kept where no rally furniture stands within
/// [`STRETCH_CLEAR`] m; its tape is this long (m) and stands [`CORNER_TAPE`]'s 3 m off the paved edge.
const STRETCH_EVERY: f64 = 800.;
const STRETCH_CLEAR: f64 = 200.;
const STRETCH_LONG: f64 = 50.;

/// A side is watched where a hedge or tall shrub cuts the view from the road out past the tape at most at this share of
/// its places.
const SCREENED_MAX: f64 = 0.25;

/// The share of the places every 5 m from arc `from` to `to` on `side` (1 right, -1 left) whose view from the road out
/// past the tape (looked at every 0.25 m to 4.5 m off the paved edge) a hedge or shrub cuts (`screened`).
fn cut_share(line: &Line, half: &[f64], from: f64, to: f64, side: f64, screened: &dyn Fn(f64, f64) -> bool) -> f64 {
    let (first, last) = (line.at[0], line.at[line.at.len() - 1]);
    let places = (((to - from) / 5.).round() as usize).max(1);
    let cut = |k: usize| {
        let s = (from + (to - from) * k as f64 / places as f64).clamp(first, last);
        let (p, t, w) = station(line, half, s);
        (1..=18).any(|j| {
            let off = w + 0.25 * f64::from(j);
            screened(p[0] + t[1] * side * off, p[1] - t[0] * side * off)
        })
    };
    (0..=places).filter(|&k| cut(k)).count() as f64 / (places + 1) as f64
}

/// Spectators strung along the road between the junctions and corners (Spa Rally's woods: lines of people on the banks
/// behind a tape): every [`STRETCH_EVERY`] m where nothing else is watched, a tape on the inside of the road's bend
/// there (a side by the place's hash on a straight), else on the other side, with three to five groups behind it; a side
/// whose verge `screened` (a hedge or a tall shrub at a point) hides from the road is not watched.
pub fn stretches(
    line: &Line,
    half: &[f64],
    start: Option<f64>,
    finish: Option<f64>,
    edits: &Edits,
    screened: &dyn Fn(f64, f64) -> bool,
) -> Furniture {
    let mut out = Furniture::default();
    let (first, last) = (line.at[0], line.at[line.at.len() - 1]);
    let near_end = |s: f64| [start, finish].iter().flatten().any(|&e| (s - e).abs() < CORNER_ENDS + STRETCH_LONG);
    let beside = |s: f64, right: f64, off: f64| {
        let (p, t, w) = station(line, half, s.clamp(first, last));
        let o = [t[1] * right, -t[0] * right];
        ([p[0] + o[0] * (w + off), p[1] + o[1] * (w + off)], o)
    };
    let mut s = first + STRETCH_EVERY / 2.;
    while s < last - STRETCH_LONG {
        let middle = station(line, half, s).0;
        if near_end(s) || furnished(edits, middle, STRETCH_CLEAR) {
            s += STRETCH_EVERY / 4.;
            continue;
        }
        let seed = place_seed(middle[0], middle[1]);
        let bend = turn(line, s, 80.);
        let first_side = match bend.abs() > 10. {
            true => -bend.signum(),
            false if hash(seed, 91) < 0.5 => -1.,
            false => 1.,
        };
        let (from, to) = (s - STRETCH_LONG / 2., s + STRETCH_LONG / 2.);
        let Some(side) = [first_side, -first_side]
            .into_iter()
            .find(|&side| cut_share(line, half, from, to, side, screened) <= SCREENED_MAX)
        else {
            s += STRETCH_EVERY / 4.;
            continue;
        };
        out.fences
            .push(tape((0..=10).map(|k| beside(from + (to - from) * k as f64 / 10., side, CORNER_TAPE.0).0).collect()));
        let groups = 3 + (hash(seed, 92) * 3.) as usize;
        for g in 0..groups {
            let at = from + STRETCH_LONG * (g as f64 + 0.5) / groups as f64;
            let (spot, o) = beside(at, side, CORNER_TAPE.0 + 1.5);
            let count = 6 + (hash(seed, 93 + g as u64) * 14.) as usize;
            out.props.push(rally(&format!("crowd_{count}"), spot, [-o[0], -o[1]]));
        }
        let (post, o) = beside(from + 1., side, CORNER_TAPE.0 + 0.8);
        out.props.push(rally("marshal", post, [-o[0], -o[1]]));
        // A few of their cars parked behind them, noses to the road (left out in the woods, where none can stand).
        let cars = 2 + (hash(seed, 99) * 3.) as usize;
        for j in 0..cars {
            let at = s + (j as f64 - (cars - 1) as f64 / 2.) * 2.8 + 8. * (hash(seed, 100) - 0.5);
            let (spot, o) = beside(at, side, CORNER_TAPE.0 + CORNER_PARK);
            out.props.push(rally("car", spot, [-o[0], -o[1]]));
        }
        out.closed += 1;
        s += STRETCH_EVERY;
    }
    out
}

/// The ground the crowds among `props` stand on, out this far past their footprints (m), as rectangles (middle, facing,
/// half extents across and along it).
const TRODDEN: f64 = 0.8;

/// Whether `p` lies on the ground a crowd of `props` stands on (its footprint and [`TRODDEN`] round it): the
/// undergrowth there is trodden down so the people can stand (the woods' banks were too full of it for any).
pub fn trodden(props: &[Prop], p: [f64; 2]) -> bool {
    props.iter().any(|q| trodden_by(q, p))
}

/// Where `crowd` (a crowd prop, anything else treads nothing) treads, as a rectangle `[west, south, east, north]` that
/// holds its [`trodden`] ground.
pub fn trodden_box(crowd: &Prop) -> Option<[f64; 4]> {
    let Kind::Model { id, .. } = &crowd.kind else { return None };
    let Some(item @ crate::rally::Item::Crowd(_)) = crate::rally::Item::parse(id) else { return None };
    let [across, along] = item.half_extent();
    let r = (across + TRODDEN).hypot(along + TRODDEN);
    Some([crowd.e - r, crowd.n - r, crowd.e + r, crowd.n + r])
}

/// Whether `p` lies in the ground `q` treads ([`trodden`]).
pub fn trodden_by(q: &Prop, p: [f64; 2]) -> bool {
    let Kind::Model { id, .. } = &q.kind else { return false };
    let Some(item @ crate::rally::Item::Crowd(_)) = crate::rally::Item::parse(id) else { return false };
    let [across, along] = item.half_extent();
    let yaw = q.yaw.to_radians();
    let f = [yaw.sin(), yaw.cos()];
    let v = [p[0] - q.e, p[1] - q.n];
    (v[0] * f[1] - v[1] * f[0]).abs() <= across + TRODDEN && (v[0] * f[0] + v[1] * f[1]).abs() <= along + TRODDEN
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side_road(class: &str, e: f64, len: usize, branch: bool) -> SideRoad {
        SideRoad {
            way: 1,
            class: class.into(),
            // North from the stage road's edge at n = 3.
            points: (0..len).map(|k| [e, 3. + k as f64]).collect(),
            width: 4.,
            shift: 0.,
            solid: 0,
            branch,
            open: false,
            follows: None,
            crosses: None,
        }
    }

    fn id(p: &Prop) -> &str {
        match &p.kind {
            Kind::Model { id, .. } => id,
            _ => "",
        }
    }

    #[test]
    fn a_side_road_is_taped_across_with_its_marshal_behind_the_tape_facing_the_stage_road() {
        let f = junctions(&[side_road("unclassified", 100., 30, false)], &Edits::default());
        assert_eq!((f.closed, f.hand, f.fences.len()), (1, 0, 1));
        let line = &f.fences[0].line;
        assert_eq!(f.fences[0].kind, FenceType::RallyTape);
        // Across the road 14 m in, 1 m past each edge.
        assert!(line.iter().all(|p| (p[1] - 17.).abs() < 1e-9));
        let (lo, hi) =
            (line.iter().map(|p| p[0]).fold(f64::MAX, f64::min), line.iter().map(|p| p[0]).fold(f64::MIN, f64::max));
        assert!((lo - 97.).abs() < 1e-9 && (hi - 103.).abs() < 1e-9, "{lo} {hi}");
        let marshal = f.props.iter().find(|p| id(p).starts_with("rally/marshal")).expect("a marshal");
        assert!(marshal.n > 17. && (marshal.yaw - 180.).abs() < 1e-6, "{marshal:?}");
        assert!(f.props.iter().all(|p| p.n > 17.), "everyone behind the tape");
    }

    #[test]
    fn tracks_get_no_marshal_branches_and_stubs_nothing_and_a_furnished_junction_is_left_alone() {
        let track = junctions(&[side_road("track", 100., 30, false)], &Edits::default());
        assert_eq!(track.fences.len(), 1);
        assert!(track.props.iter().all(|p| !id(p).contains("marshal")));
        let none =
            junctions(&[side_road("track", 100., 30, true), side_road("service", 200., 5, false)], &Edits::default());
        assert_eq!((none.closed, none.fences.len(), none.props.len()), (0, 0, 0));
        let mut edits = Edits::default();
        edits.props.push(rally("crowd_20", [110., 10.], [0., -1.]));
        let hand = junctions(&[side_road("unclassified", 100., 30, false)], &edits);
        assert_eq!((hand.closed, hand.hand), (0, 1));
        // A bench there is not rally furniture.
        edits.props[0].kind = Kind::Model { id: "polyhaven/bench".into(), scale: 1. };
        assert_eq!(junctions(&[side_road("unclassified", 100., 30, false)], &edits).closed, 1);
    }

    #[test]
    fn some_roads_are_watched_and_the_same_ones_each_build() {
        let roads: Vec<SideRoad> =
            (0..40).map(|k| side_road("unclassified", 100. + 50. * f64::from(k), 30, false)).collect();
        let f = junctions(&roads, &Edits::default());
        let crowds = f.props.iter().filter(|p| id(p).starts_with("rally/crowd_")).count();
        assert!((12..=34).contains(&crowds), "{crowds}");
        assert_eq!(f.props, junctions(&roads, &Edits::default()).props);
        assert!(f.props.iter().all(|p| crate::rally::Item::parse(id(p)).is_some()), "every id is a rally item");
    }

    /// East 300 m along n = 0, a left hairpin of radius 12 m about (300, 12), back west 300 m along n = 24; 1 m points.
    fn hairpin() -> Line {
        let mut points = Vec::new();
        for k in 0..300 {
            points.push([f64::from(k), 0., 0.]);
        }
        for k in 0..38 {
            let a = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * f64::from(k) / 38.;
            points.push([300. + 12. * a.cos(), 12. + 12. * a.sin(), 0.]);
        }
        for k in 0..300 {
            points.push([300. - f64::from(k), 24., 0.]);
        }
        let mut at = vec![0.];
        for w in points.windows(2) {
            at.push(at[at.len() - 1] + (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]));
        }
        let n = points.len();
        Line { points, at, width: vec![6.; n] }
    }

    #[test]
    fn a_hairpin_gets_a_taped_crowd_inside_and_bales_outside() {
        let line = hairpin();
        let half = vec![3.; line.at.len()];
        let f = corners(&line, &half, None, None, &Edits::default(), &|_, _| false);
        assert_eq!(f.closed, 1, "one corner: the straights are not watched");
        let mid = [300., 12.];
        let from_mid = |p: &Prop| (p.e - mid[0]).hypot(p.n - mid[1]);
        let bales: Vec<&Prop> = f.props.iter().filter(|p| id(p) == "rally/bale_square").collect();
        assert_eq!(bales.len(), 3);
        // Outside: past the paved edge (12 + 3 m from the middle), inside: within the inner edge (9 m).
        assert!(bales.iter().all(|p| from_mid(p) > 15.5), "{bales:?}");
        let crowd = f.props.iter().find(|p| id(p).starts_with("rally/crowd_")).expect("a crowd");
        assert!(from_mid(crowd) < 9. - 3., "{crowd:?}");
        assert!(f.fences[0].line.iter().all(|p| ((p[0] - mid[0]).hypot(p[1] - mid[1]) - 6.).abs() < 0.5));
        assert!(f.props.iter().all(|p| crate::rally::Item::parse(id(p)).is_some()));
        // The hairpin is too tight for the cars inside: they park well out on its outside.
        let cars: Vec<&Prop> = f.props.iter().filter(|p| id(p) == "rally/car").collect();
        assert!((2..=4).contains(&cars.len()) && cars.iter().all(|p| from_mid(p) > 30.), "{cars:?}");
        // Near the start, or furnished by hand, the crowd is left out.
        assert!(corners(&line, &half, Some(310.), None, &Edits::default(), &|_, _| false).props.is_empty());
        let mut edits = Edits::default();
        edits.props.push(rally("crowd_20", [300., 12.], [0., -1.]));
        let hand = corners(&line, &half, None, None, &edits, &|_, _| false);
        assert_eq!((hand.closed, hand.hand, hand.props.len()), (0, 1, 3));
        // A hedge round the inside: bales only.
        let hedged = corners(&line, &half, None, None, &Edits::default(), &|e, n| (e - 300.).hypot(n - 12.) < 7.5);
        assert_eq!((hedged.closed, hedged.props.len(), hedged.fences.len()), (0, 3, 0));
    }

    #[test]
    fn a_crowd_treads_down_its_footprint() {
        // Ten facing south at (0, 10): 2.5 m either side across, 1.5 m deep, and 0.8 m round.
        let props = [rally("crowd_10", [0., 10.], [0., -1.])];
        assert!(trodden(&props, [3.2, 10.]) && trodden(&props, [0., 12.2]));
        assert!(!trodden(&props, [3.4, 10.]) && !trodden(&props, [0., 12.4]));
        assert!(!trodden(&[rally("marshal", [0., 10.], [0., -1.])], [0., 10.]));
        // Its box holds the trodden ground, a marshal has none.
        let b = trodden_box(&props[0]).unwrap();
        assert!(b[0] <= -3.3 && b[2] >= 3.3 && b[1] <= 7.7 && b[3] >= 12.3, "{b:?}");
        assert!(trodden_box(&rally("marshal", [0., 10.], [0., -1.])).is_none());
    }

    #[test]
    fn stretches_are_watched_between_the_rest_on_the_inside_of_the_bend() {
        let line = hairpin();
        let half = vec![3.; line.at.len()];
        // 638 m: one stretch, its middle 400 m in (on the way back west, n = 24), the hairpin's left bend behind it.
        let open = |_: f64, _: f64| false;
        let f = stretches(&line, &half, None, None, &Edits::default(), &open);
        assert_eq!((f.closed, f.fences.len()), (1, 1));
        let crowds: Vec<&Prop> = f.props.iter().filter(|p| id(p).starts_with("rally/crowd_")).collect();
        assert!((3..=5).contains(&crowds.len()));
        let cars = f.props.iter().filter(|p| id(p) == "rally/car").count();
        assert!((2..=4).contains(&cars), "{cars}");
        assert!(f.props.iter().all(|p| crate::rally::Item::parse(id(p)).is_some()));
        // Furnished within 200 m, or too near an end: nothing.
        let mut edits = Edits::default();
        edits.props.push(rally("crowd_20", [250., 24.], [0., -1.]));
        assert_eq!(stretches(&line, &half, None, None, &edits, &open).closed, 0);
        assert_eq!(stretches(&line, &half, None, Some(400.), &Edits::default(), &open).closed, 0);
        // A hedge 2 m off the edge on the north side (n 29): the people stand on the south; hedges both sides: none.
        let north = |_: f64, n: f64| (28.5..30.).contains(&n);
        let south = stretches(&line, &half, None, None, &Edits::default(), &north);
        assert!(south.fences[0].line.iter().all(|p| p[1] < 24.), "{:?}", south.fences[0].line);
        let both = |_: f64, n: f64| (28.5..30.).contains(&n) || (17. ..19.6).contains(&n);
        assert_eq!(stretches(&line, &half, None, None, &Edits::default(), &both).closed, 0);
    }

    #[test]
    fn the_start_and_the_finish_get_their_boards_on_both_sides_off_the_road() {
        // East along n = 0, 6 m wide, the start at 50 m and the finish at 1000 m of 1040.
        let n = 1041;
        let line = Line {
            points: (0..n).map(|k| [f64::from(k), 0., 0.]).collect(),
            at: (0..n).map(f64::from).collect(),
            width: vec![6.; n as usize],
        };
        let f = controls(&line, &vec![3.; n as usize], Some(50.), Some(1000.));
        assert!(f.props.iter().all(|p| crate::rally::Item::parse(id(p)).is_some()));
        // The beam and the lights stand nearest, 0.4 m off the asphalt.
        let off_road = |p: &&Prop| !id(p).starts_with("rally/arch_");
        assert!(f.props.iter().filter(off_road).all(|p| p.n.abs() >= 3.4 - 1e-9), "off the paved strip");
        // The arch stands on the road's middle 3 m before the line, 6 + 1.8 m between its legs.
        let arch = f.props.iter().find(|p| id(p) == "rally/arch_78").expect("the arch");
        assert!((arch.e - 47.).abs() < 1e-6 && arch.n.abs() < 1e-6, "{arch:?}");
        assert_eq!(f.props.iter().filter(|p| id(p) == "rally/starter").count(), 1);
        assert_eq!(f.props.iter().filter(|p| id(p) == "rally/feather_flag").count(), 2);
        let at = |name: &str| -> Vec<&Prop> { f.props.iter().filter(|p| id(p) == name).collect() };
        for (name, e) in [
            ("rally/tc_start", 50.),
            ("rally/tc_zone_end", 100.),
            ("rally/tc_finish_warning", 900.),
            ("rally/tc_finish", 1000.),
            ("rally/tc_stop", 1025.),
        ] {
            let boards = at(name);
            assert_eq!(boards.len(), 2, "{name}");
            assert!(boards.iter().all(|p| (p.e - e).abs() < 1e-6 && (p.yaw - 270.).abs() < 1e-6), "{name}: {boards:?}");
            assert!(boards[0].n * boards[1].n < 0., "{name}: one on each side");
        }
        assert_eq!((at("rally/gazebo").len(), at("rally/banner_start").len()), (2, 1));
        assert_eq!(
            (at("rally/start_lights").len(), at("rally/timing_beam").len(), at("rally/tc_radio").len()),
            (1, 2, 1)
        );
        // The lights face the car at the line, turned a little to the road.
        let lights = at("rally/start_lights")[0];
        assert!(lights.n > 3. && (lights.yaw - 270.).abs() < 40., "{lights:?}");
        assert_eq!(f.fences.len(), 3);
        let only = controls(&line, &vec![3.; n as usize], None, Some(1000.));
        assert!(only.props.iter().all(|p| p.e > 800.) && only.fences.is_empty());
        assert!(controls(&line, &vec![3.; n as usize], None, None).props.is_empty());
        assert!(f.fences.iter().flat_map(|t| &t.line).all(|p| (p[1].abs() - 4.6).abs() < 1e-9));
    }

    #[test]
    fn the_finish_is_watched_from_a_side_no_hedge_screens() {
        // East along n = 0, 6 m wide, the finish at 1000 m of 1040: travel east, the left is north.
        let n = 1041;
        let line = Line {
            points: (0..n).map(|k| [f64::from(k), 0., 0.]).collect(),
            at: (0..n).map(f64::from).collect(),
            width: vec![6.; n as usize],
        };
        let half = vec![3.; n as usize];
        let crowd = |f: &Furniture| f.props.iter().find(|p| id(p) == "rally/crowd_12").map(|p| [p.e, p.n]);
        let open = finish_watch(&line, &half, Some(1000.), &|_, _| false);
        assert_eq!((crowd(&open), open.fences.len()), (Some([994., 5.4]), 1));
        // A hedge along the north verge: the south; hedges both sides up to 980 m: 965 m back, north.
        let north = finish_watch(&line, &half, Some(1000.), &|_, n| (4. ..5.).contains(&n));
        assert_eq!(crowd(&north), Some([994., -5.4]));
        let lane = finish_watch(&line, &half, Some(1000.), &|e, n| e > 980. && (4. ..5.).contains(&n.abs()));
        assert_eq!(crowd(&lane), Some([965., 5.4]));
        let walled = finish_watch(&line, &half, Some(1000.), &|_, n| (4. ..5.).contains(&n.abs()));
        assert_eq!((walled.closed, walled.props.len()), (0, 0));
        assert!(finish_watch(&line, &half, None, &|_, _| false).props.is_empty());
    }
}
