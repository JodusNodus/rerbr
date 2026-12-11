//! Side roads at junctions (`--osm-roads guide`): short stubs of the roads OSM maps where they meet the stage road, drawn
//! as road ribbons on the stage's ground and given the road surface in the collision, so a car running wide into a mouth
//! drives on tarmac, not on a photograph of it.
use crate::build::{ribbon, RIBBON_LIFT};
use crate::osmroads::SideRoad;
use rbr_btb_writer::geometry::{Grid, Triangle};
use rbr_btb_writer::road::Line;

/// The collision strip lies this far over the surface in its middle columns and on it at the edges, so a wheel meets no
/// step: the drawn ribbon's 2 cm would be one.
const LIFT: f64 = 0.01;
/// The stub starts this far inside the stage road's paved edge (`osmroads::side_roads`); its collision starts at the edge.
const OVERLAP: f64 = 0.6;
/// The first metre of a stub lies half the ribbon's lift lower, between the ground and the stage road's own ribbon, so
/// it never z-fights with the road and still covers the ground where the road's drawn edge falls short of it (sunk the
/// whole lift it lay in the ground: a grass band between the two roads, green wedges on the junction).
const SINK: f64 = 1.;
/// A branch lies this far under the road it leaves where the two overlap, metres.
/// Most a flank runs back from the start to the stage road's edge, metres.
const BACK: f64 = 8.;
const BRANCH_DROP: f64 = 0.008;

/// Where the survey gives no junction ([`junction`]), each side grows by [`FLARE`] metres at the mouth (a drive's by
/// [`DRIVE_FLARE`]), back to nothing over [`FLARE_LENGTH`] as a bell mouth (a square of
/// the way left: a straight 1.5 m flare over 8 m read as a square join from the seat); the last [`TAPER_LENGTH`] metres narrow
/// by the share [`TAPER`] (the stub ends where OSM's data and the stage's ground do, not where the road does).
const FLARE: f64 = 2.5;
const DRIVE_FLARE: f64 = 0.6;
const FLARE_LENGTH: f64 = 9.;
const TAPER_LENGTH: f64 = 10.;
const TAPER: f64 = 0.5;
const LEAD: f64 = 20.;

/// A side road's drawn ribbon and its collision strip (road surface `road_id`).
#[derive(Default)]
pub struct Drawn {
    pub drawn: Vec<Triangle>,
    /// The drawn triangles by road, for the road look's materials and markings.
    pub by_road: Vec<Road>,
    pub collision: Vec<Triangle>,
    /// Junctions whose paved ground the survey gave ([`junction`]).
    pub filled: usize,
    /// Side roads left out: the survey has no road under them.
    pub off_survey: usize,
}

/// One side road as drawn: its start (E, N), triangles, [`SideRoad::follows`], OSM's class, and its centre and shift lines with the
/// arc at which it leaves the stage road's strip.
pub struct Road {
    pub start: [f64; 2],
    pub triangles: Vec<Triangle>,
    pub follows: Option<[f64; 2]>,
    /// OSM's class of the way.
    pub class: String,
    pub centre: Line,
    pub shift: Line,
    pub from: f64,
    /// The junction's paved ground from the survey ([`junction`]), drawn with the road.
    pub ground: Option<Paved>,
    /// That ground's drawn triangles, apart from the road's: it takes a plain texture of the road's asphalt (`build`).
    pub pad: Vec<Triangle>,
}

/// The ribbons of `roads` on the surface `grid` (the stage's ground out to the drawn edge, and the road), `period` metres a
/// texture repeat. A road ends where the surface does; only its first `solid` points collide. `line` is the stage line, for the surface's height at each start.
#[allow(clippy::too_many_arguments)]
pub fn build(
    roads: &[SideRoad],
    borders: &[Vec<[f64; 2]>],
    line: &Line,
    grid: &Grid,
    over: &Grid,
    middle: &Line,
    period: f64,
    road_id: u32,
) -> Drawn {
    let mut out = Drawn::default();
    let mut built: Vec<[f64; 3]> = Vec::new();
    for r in roads {
        let start = r.points[0];
        // The height to start from: the stage line's beside a mouth; a branch takes the nearest point of the roads built.
        let hint = if r.branch {
            let near = |p: &[f64; 3]| (p[0] - start[0]).hypot(p[1] - start[1]);
            built.iter().min_by(|a, b| near(a).total_cmp(&near(b))).map_or(0., |p| p[2])
        } else {
            let (_, i) = crate::build::nearest(line, start[0], start[1]);
            line.points[i][2]
        };
        let heading = {
            let (a, b) = (r.points[0], r.points[r.points.len().min(4) - 1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
        };
        // The junction's own paved ground from the survey, under both roads; with it the mouth has its real shape and the
        // road no flare. A drive's mouth is hardly wider than the drive.
        let paved = if r.branch {
            (Vec::new(), 1., None)
        } else {
            let earlier: Vec<&Paved> = out.by_road.iter().filter_map(|r| r.ground.as_ref()).collect();
            junction(start, &r.points, borders, line, grid, &earlier, period).unwrap_or((Vec::new(), 1., None))
        };
        let (mut paved, on, ground) = paved;
        // (under the stage road's ribbon, [`PAD_UNDER`])
        for p in paved.iter_mut().flat_map(|t| t.pos.iter_mut()) {
            if let Some((h, _)) = over.ground(p[0], p[1], p[2]).filter(|(h, _)| (h - p[2]).abs() < 0.5) {
                p[2] = p[2].min(h - PAD_UNDER);
            }
        }
        // A way the survey has no road under is no road (OSM's lane starting up the main road's verge, Theux 3690).
        if on < ON_ROAD {
            out.off_survey += 1;
            continue;
        }
        let flare_most = if !paved.is_empty() {
            0.
        } else if r.solid == 0 && !r.branch {
            DRIVE_FLARE
        } else {
            FLARE
        };
        // A through road ([`SideRoad::follows`]) takes over from the stage road [`LEAD`] m further from the mouth than
        // the point it follows (there the stage road is still whole: nearer, its edge already opens into the mouth and
        // the lines stepped aside, Theux 3682): the middle of the paved strip there (`middle`: its offset left of the
        // line), the line's own point, and the strip's width, which it keeps.
        let through = r.follows.map(|f| {
            let (s, _) = rbr_btb_writer::road::project(line, [f[0], f[1], 0.]);
            let (s0, _) = rbr_btb_writer::road::project(line, [start[0], start[1], 0.]);
            let s = (s + (s - s0).signum() * LEAD).clamp(0., line.length());
            let ((p, t), off) = (line.sample(s), middle.width_at(s));
            let l = t[0].hypot(t[1]).max(1e-9);
            ([p[0] - t[1] / l * off, p[1] + t[0] / l * off], [p[0], p[1]], line.width_at(s), p[2])
        });
        // The rows start at the line's height where they start: a through road's first row lies up to 50 m back along
        // the stage road, and on a slope the mouth's height is none of its ground's (the first row found no ground and
        // the road was not drawn: the lane running straight on at the hairpin, Theux route 1860 m).
        let mut z = through.map_or(hint, |t| t.3);
        let road_width = through.map_or(r.width, |t| t.2);
        let half = road_width / 2. + flare_most + r.shift.abs();
        // Rows behind the start, enough for each flank to reach the stage road's edge.
        let back: Vec<[f64; 2]> = if r.branch {
            Vec::new()
        } else if let Some(f) = through.map(|t| t.0).or(r.crosses) {
            // The road the line turns off is the junction's through road: it runs on from where the line was still
            // on it, over the stage road's ribbon (which bends away under it), straight to its own first point. A
            // crossing road ([`SideRoad::crosses`]) likewise from the other side of the stage road.
            let n = (start[0] - f[0]).hypot(start[1] - f[1]).ceil().max(1.) as usize;
            (0..n).map(|k| [0, 1].map(|c| f[c] + (start[c] - f[c]) * k as f64 / n as f64)).collect()
        } else {
            let run = [-half, 0., half].map(|o| flank_reach(start, heading, o, line)).into_iter().fold(0., f64::max);
            (1..=run.ceil() as usize + 1)
                .rev()
                .map(|k| [start[0] - heading[0] * k as f64, start[1] - heading[1] * k as f64])
                .collect()
        };
        let mut points = Vec::with_capacity(r.points.len() + back.len());
        // A road that runs out of ground ends at the drawn world's edge, not in the middle of a field: no narrowing.
        let mut ended = false;
        for p in back.iter().chain(&r.points) {
            match grid.ground(p[0], p[1], z).filter(|(h, _)| (h - z).abs() < 1.5) {
                Some((h, _)) => {
                    z = h;
                    points.push([p[0], p[1], h]);
                }
                None => {
                    ended = true;
                    break;
                }
            }
        }
        if points.len() < 6 + back.len() {
            continue;
        }
        built.extend(points.iter().step_by(4));
        // Wider at the mouth, where the real road flares into the stage road, and narrowing to the stub's end.
        let n = points.len();
        let width = (0..n)
            .map(|i| {
                let from_start = i.saturating_sub(back.len()) as f64;
                let to_end = (n - 1 - i) as f64;
                let flare = if r.crosses.is_some() && i < back.len() {
                    // (a crossing road opens into its mouth from the far side on)
                    flare_most * (i as f64 / back.len() as f64).powi(2)
                } else {
                    flare_most * (1. - from_start / FLARE_LENGTH).max(0.).powi(2)
                };
                let t = if r.open || ended { 0. } else { (1. - to_end / TAPER_LENGTH).max(0.) };
                (road_width + 2. * flare) * (1. - TAPER * t * t * (3. - 2. * t))
            })
            .collect();
        let centre = Line::new(points, width);
        let shift = Line { width: vec![r.shift; centre.points.len()], ..centre.clone() };
        let mut triangles = ribbon(&centre, &shift, grid, period);
        // (a through road and a crossing one lie over the stage road's ribbon)
        let across = r.follows.is_some() || r.crosses.is_some();
        if !back.is_empty() && !across {
            clip_start(&mut triangles, start, heading, line, grid);
        }
        if across {
            triangles = refine(triangles, grid, over);
        }
        settle(&mut triangles, grid);
        if across {
            settle(&mut triangles, over);
        }
        let d = {
            let (a, b) = (centre.points[0], centre.points[1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
        };
        let behind = |p: &[f64; 3]| !across && (p[0] - start[0]) * d[0] + (p[1] - start[1]) * d[1] < SINK;
        for t in &mut triangles {
            for p in &mut t.pos {
                if behind(p) {
                    p[2] -= RIBBON_LIFT / 2.;
                    continue;
                }
                if r.branch {
                    p[2] -= BRANCH_DROP;
                }
            }
        }
        for t in &triangles {
            // Only the first stretch collides; the rest is drawn.
            let mid = [0, 1].map(|k| t.pos.iter().map(|p| p[k]).sum::<f64>() / 3.);
            let nearest = (0..centre.points.len())
                .min_by(|&a, &b| {
                    let d = |i: usize| (centre.points[i][0] - mid[0]).hypot(centre.points[i][1] - mid[1]);
                    d(a).total_cmp(&d(b))
                })
                .unwrap_or(0);
            if nearest >= r.solid + back.len() {
                continue;
            }
            // The collision starts at the stage road's edge: the first stretch lies under the road's own surface.
            let along = t.pos.iter().map(|p| (p[0] - start[0]) * d[0] + (p[1] - start[1]) * d[1]).sum::<f64>() / 3.;
            if along < OVERLAP {
                continue;
            }
            let mut c = *t;
            for (p, uv) in c.pos.iter_mut().zip(&t.uv) {
                let edge = uv[0] <= 1e-4 || uv[0] >= 1. - 1e-4;
                // Back to the surface under the vertex, then up by LIFT unless on an edge or in the sunk start.
                let surface = grid.ground(p[0], p[1], p[2]).map_or(p[2] - RIBBON_LIFT, |(h, _)| h);
                p[2] = surface + if edge || behind(p) { 0. } else { LIFT };
            }
            c.material = Some(road_id);
            out.collision.push(c);
        }
        {
            out.filled += usize::from(!paved.is_empty());
            for t in &paved {
                let mut c = *t;
                for p in &mut c.pos {
                    p[2] += LIFT;
                }
                c.material = Some(road_id);
                out.collision.push(c);
            }
            // Over the junction's own paved ground the ribbon is not drawn (that ground is, under it): its edges (soil,
            // a fading rim) lay across the junction as seams between slabs (Theux route 3835 m; the user, 8 Dec 2026:
            // "weird joining of road parts here").
            // ...but for a crossing road's over the stage road: there it is the crossing road's surface that runs on.
            if let Some(ground) = &ground {
                let on_stage = |t: &Triangle| {
                    let c = [0, 1, 2].map(|k| t.pos.iter().map(|p| p[k]).sum::<f64>() / 3.);
                    r.crosses.is_some() && over.ground(c[0], c[1], c[2]).is_some_and(|(h, _)| (h - c[2]).abs() < 1.)
                };
                triangles.retain(|t| on_stage(t) || !t.pos.iter().all(|p| ground.covers(p[0], p[1])));
                // Where a kept triangle reaches onto that ground its corners there go just under it, so the ground's
                // smooth outline is the seam: over it they ended in a stair of whole triangles a step over the
                // ground (Theux route 1850 m; the user's note 16).
                let top = Grid::new(paved.iter().collect(), 4.);
                for t in triangles.iter_mut().filter(|t| !on_stage(t)) {
                    for p in t.pos.iter_mut().filter(|p| ground.covers(p[0], p[1])) {
                        if let Some((h, _)) = top.ground(p[0], p[1], p[2]).filter(|(h, _)| (h - p[2]).abs() < 0.3) {
                            p[2] = p[2].min(h - PAD_UNDER);
                        }
                    }
                }
            }
        }
        out.drawn.extend(triangles.iter().chain(&paved).copied());
        let from = if r.follows.is_some() { 1. } else { back.len() as f64 + 1. };
        out.by_road.push(Road {
            start,
            triangles,
            follows: through.map(|t| t.1),
            class: r.class.clone(),
            from,
            centre,
            shift,
            ground,
            pad: paved,
        });
    }
    out
}

/// Metres the junction ground's texture runs there and back over: the middle fifth of the road's texture each way
/// (between the wheel tracks), at about a 4 m road's scale, and four of the ground's cells, so each fold lies on a line of
/// its grid. Folded every 8 m across the side road's own direction, the asphalt's grain lay 2.5 times as wide as long
/// and the ground read as slabs of dark cobbles (Theux route 4012 and 4810 m); folded every 1.6 m that way, the folds
/// fell inside the triangles and smeared the grain into streaks.
/// (as long as the texture's 0.2 of the road's width is wide, so its grain lies as along the road; at 2 m it was drawn
/// out across into streaks, and taken from 0.32 to 0.68 it brought the wheel tracks' dark lines in as stripes, Theux
/// route 4820 m)
const ACROSS: f64 = 2. * Paved::STEP;
/// The junction's paved ground lies this far under the stage road's ribbon where that runs over it: settled on a
/// cambered bend it stood through the ribbon's edge and the mud on it in steps of its cells (Theux route 4019 m, seat).
const PAD_UNDER: f64 = 0.008;

/// The junction's paved ground is looked for this far about the mouth, metres, and no further than [`BESIDE`] from either
/// road's line (the survey's borders have gaps at gates and where two sheets meet: the ground would flood a field).
const AROUND: f64 = 24.;
const BESIDE: f64 = 9.;
const SQUARE: f64 = 16.;
/// A junction is drawn from the survey when at most this share of its outline is the [`BESIDE`] limit and not a border.
const OPEN_SHARE: f64 = 0.08;
/// A side road is drawn when this share of its first points lies on the junction's surveyed ground (or within 2 m).
pub(crate) const ON_ROAD: f64 = 0.4;

/// The paved ground of the junction at `start` as the survey has it: everything between the borders (`picc::paved_borders`:
/// road and track edges, kerbs, islands) that is reached from the two roads' lines, [`AROUND`] m about the mouth. It lies
/// 0.3 of the ribbon's lift over the ground, under both roads' ribbons, so the corners between them, an oblique join's long
/// flank and a triangle junction's middle are paved as built, where a flare drew every mouth alike. Nothing where the
/// survey has no closed outline there.
fn junction(
    start: [f64; 2],
    road: &[[f64; 2]],
    borders: &[Vec<[f64; 2]>],
    line: &Line,
    grid: &Grid,
    earlier: &[&Paved],
    period: f64,
) -> Option<(Vec<Triangle>, f64, Option<Paved>)> {
    let paved = Paved::new(start, road, borders, line)?;
    let (s0, _) = rbr_btb_writer::road::project(line, [start[0], start[1], 0.]);
    Some((paved.triangles(line.sample(s0).0[2], grid, earlier, period), paved.on, Some(paved)))
}

/// A junction's paved ground from the survey: the paved share about each node of a [`Paved::STEP`] grid of `m` by `m`
/// nodes from `corner`, and the share `on` of the side road's first points on it.
pub struct Paved {
    pub corner: [f64; 2],
    pub m: usize,
    pub field: Vec<f64>,
    pub on: f64,
}

impl Paved {
    pub const STEP: f64 = 0.5;
    /// The mouth's distance from `corner` either way, metres.
    pub const AROUND: f64 = AROUND;

    pub fn new(start: [f64; 2], road: &[[f64; 2]], borders: &[Vec<[f64; 2]>], line: &Line) -> Option<Paved> {
        // A village square is wider than a road: where the ground is open at BESIDE, once more to its whole outline.
        [BESIDE, SQUARE].into_iter().find_map(|reach| paved_within(start, road, borders, line, reach))
    }
}

fn paved_within(
    start: [f64; 2],
    road: &[[f64; 2]],
    borders: &[Vec<[f64; 2]>],
    line: &Line,
    reach: f64,
) -> Option<Paved> {
    const FINE: f64 = 0.25;
    let n = (2. * AROUND / FINE) as usize;
    // (on the lattice every junction's nodes share)
    let corner = [start[0] - AROUND, start[1] - AROUND].map(|v| (v / Paved::STEP).floor() * Paved::STEP);
    let cell = |p: [f64; 2]| {
        let (x, y) = ((p[0] - corner[0]) / FINE, (p[1] - corner[1]) / FINE);
        (x >= 0. && y >= 0. && (x as usize) < n && (y as usize) < n).then(|| y as usize * n + x as usize)
    };
    let mut wall = vec![false; n * n];
    let mut any = false;
    for b in borders {
        for w in b.windows(2) {
            // (a straight edge's vertices may stand a hundred metres apart: its box, not its ends)
            let outside =
                |k: usize| w[0][k].min(w[1][k]) > start[k] + AROUND || w[0][k].max(w[1][k]) < start[k] - AROUND;
            if outside(0) || outside(1) {
                continue;
            }
            let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            for k in 0..=(l / (FINE / 2.)) as usize {
                let f = if l > 0. { (k as f64 * FINE / 2. / l).min(1.) } else { 0. };
                if let Some(i) = cell([w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f]) {
                    wall[i] = true;
                    any = true;
                }
            }
        }
    }
    if !any {
        return None;
    }
    // The two roads' lines about the mouth: what the ground stays beside.
    let (s0, _) = rbr_btb_writer::road::project(line, [start[0], start[1], 0.]);
    let stage: Vec<[f64; 2]> = (0..=(4. * AROUND) as usize)
        .map(|k| (s0 - 2. * AROUND + k as f64).clamp(0., line.length()))
        .map(|s| line.sample(s).0)
        .map(|p| [p[0], p[1]])
        .collect();
    let lines: Vec<[f64; 2]> = stage.iter().chain(road.iter().take(2 * AROUND as usize)).copied().collect();
    let centre = |i: usize| [corner[0] + ((i % n) as f64 + 0.5) * FINE, corner[1] + ((i / n) as f64 + 0.5) * FINE];
    let beside = |i: usize| {
        let c = centre(i);
        (c[0] - start[0]).hypot(c[1] - start[1]) <= AROUND - 1.
            && lines.iter().any(|p| (p[0] - c[0]).hypot(p[1] - c[1]) <= reach)
    };
    // The ground reached from the stage road, which is fitted to the survey (OSM's line of the side road may lie metres
    // beside the real one, in a field). Where the line cuts a corner it leaves the road for a few metres: of the
    // grounds its points reach, the one most of them lie on is the road's.
    let seeds: Vec<usize> = stage.iter().filter_map(|p| cell(*p)).filter(|&i| !wall[i] && beside(i)).collect();
    let mut label = vec![0u16; n * n];
    let mut grounds: Vec<(usize, usize)> = Vec::new();
    for &seed in &seeds {
        if label[seed] != 0 {
            continue;
        }
        let id = grounds.len() as u16 + 1;
        let (mut closed, mut open) = (0usize, 0usize);
        let mut queue = vec![seed];
        label[seed] = id;
        while let Some(i) = queue.pop() {
            let (x, y) = (i % n, i / n);
            for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                let (u, v) = (x as i64 + dx, y as i64 + dy);
                if u < 0 || v < 0 || u >= n as i64 || v >= n as i64 {
                    continue;
                }
                let j = v as usize * n + u as usize;
                if label[j] != 0 {
                    continue;
                }
                if wall[j] {
                    closed += 1;
                } else if !beside(j) {
                    // The window's own rim is where the roads go on: not an opening.
                    let c = centre(j);
                    open += usize::from((c[0] - start[0]).hypot(c[1] - start[1]) <= AROUND - 1.);
                } else {
                    label[j] = id;
                    queue.push(j);
                }
            }
        }
        grounds.push((closed, open));
    }
    let on = |id: usize| seeds.iter().filter(|&&i| usize::from(label[i]) == id + 1).count();
    let road_ground = (0..grounds.len()).max_by_key(|&id| on(id))?;
    let (closed, open) = grounds[road_ground];
    if closed == 0 || open as f64 > OPEN_SHARE * (open + closed) as f64 {
        return None;
    }
    let paved: Vec<bool> = label.iter().map(|&l| usize::from(l) == road_ground + 1).collect();
    // The share of the side road's own first points on that ground, or within 2 m of it.
    let near_paved = |p: &[f64; 2]| {
        cell(*p).is_some_and(|i| {
            let (x, y) = (i % n, i / n);
            (y.saturating_sub(8)..(y + 9).min(n))
                .any(|v| (x.saturating_sub(8)..(x + 9).min(n)).any(|u| paved[v * n + u]))
        })
    };
    let head: Vec<&[f64; 2]> = road.iter().skip(3).take(AROUND as usize - 6).collect();
    let on = head.iter().filter(|p| near_paved(p)).count() as f64 / head.len().max(1) as f64;
    // The paved share about each node of a grid twice as coarse, and its 0.5 contour as triangles (marching squares).
    let m = n / 2;
    let share = |x: usize, y: usize| -> f64 {
        let mut sum = 0;
        for v in (2 * y).saturating_sub(1)..(2 * y + 1).min(n) {
            for u in (2 * x).saturating_sub(1)..(2 * x + 1).min(n) {
                sum += usize::from(paved[v * n + u] || (wall[v * n + u] && neighbours_paved(&paved, n, u, v)));
            }
        }
        sum as f64 / 4.
    };
    let field: Vec<f64> = (0..m * m).map(|i| share(i % m, i / m)).collect();
    Some(Paved { corner, m, field, on })
}

impl Paved {
    /// Whether `(x, y)` lies on the paved ground (its nearest node's share at a half or more).
    pub fn covers(&self, x: f64, y: f64) -> bool {
        let (u, v) = ((x - self.corner[0]) / Self::STEP, (y - self.corner[1]) / Self::STEP);
        u >= 0.
            && v >= 0.
            && (u.round() as usize) < self.m
            && (v.round() as usize) < self.m
            && self.field[v.round() as usize * self.m + u.round() as usize] >= 0.5
    }

    /// The 0.5 contour of the paved share as triangles on `grid` (marching squares), about the height `hint`. A cell an
    /// `earlier` junction's ground covers is
    /// that junction's: two side roads a few metres apart each drew the mouth they share, the two grounds at one height
    /// and each texture's phase its own, patches of one in the other like crazy paving (Theux route 4019 and 4025 m).
    /// The nodes stand on one lattice and the texture lies by the ground's own coordinates, so where two grounds still
    /// overlap (a cell on one's contour) they draw alike.
    fn triangles(&self, hint: f64, grid: &Grid, earlier: &[&Paved], period: f64) -> Vec<Triangle> {
        let (m, field, corner) = (self.m, &self.field, self.corner);
        let at = |x: usize, y: usize| [corner[0] + x as f64 * Self::STEP, corner[1] + y as f64 * Self::STEP];
        let mut out = Vec::new();
        for y in 0..m - 1 {
            for x in 0..m - 1 {
                let corners = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)];
                let values = corners.map(|(u, v)| field[v * m + u]);
                if values.iter().all(|v| *v < 0.5) {
                    continue;
                }
                let taken = |g: &&Paved| corners.iter().all(|&(u, v)| g.covers(at(u, v)[0], at(u, v)[1]));
                if earlier.iter().any(taken) {
                    continue;
                }
                let mut ring: Vec<[f64; 2]> = Vec::with_capacity(8);
                for k in 0..4 {
                    let (a, b) = (at(corners[k].0, corners[k].1), at(corners[(k + 1) % 4].0, corners[(k + 1) % 4].1));
                    let (va, vb) = (values[k], values[(k + 1) % 4]);
                    if va >= 0.5 {
                        ring.push(a);
                    }
                    if (va >= 0.5) != (vb >= 0.5) {
                        let f = (0.5 - va) / (vb - va);
                        ring.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
                    }
                }
                // A whole cell folds along the ground's own diagonal (`build::ground_triangles`: (1, 0) to (0, 1)),
                // so it lies on the ground's faces; folded the other way each cell crossed a crease, `settle` lifted it
                // by the crease's height, and the ground stood 5 cm over the collision beside the stage road's ribbon,
                // a lip along the junction (Theux route 1850 m; the user's note 16).
                if ring.len() == 4 {
                    ring.rotate_left(1);
                }
                let lifted: Vec<[f64; 3]> = ring
                    .iter()
                    .filter_map(|p| {
                        grid.ground(p[0], p[1], hint)
                            .filter(|(h, _)| (h - hint).abs() < 6.)
                            .map(|(h, _)| [p[0], p[1], h + RIBBON_LIFT * 0.3])
                    })
                    .collect();
                if lifted.len() != ring.len() {
                    continue;
                }
                for k in 1..lifted.len().saturating_sub(1) {
                    let pos = [lifted[0], lifted[k], lifted[k + 1]];
                    // (v wrapped by the triangle, so `f32` stays precise)
                    let wrap = (pos[0][1] / period / 64.).floor() * 64.;
                    out.push(Triangle {
                        pos,
                        uv: pos.map(|p| {
                            let (x, y) = (p[0], p[1] - wrap * period);
                            // The texture's middle fifth only, there and back every [`ACROSS`] m along the grid's
                            // x, its length along the grid's y: its sides are the road's edges (grit, a dark rim) and
                            // wheel tracks, which lay as stripes over a junction.
                            let across = (x / ACROSS).rem_euclid(1.);
                            [(0.4 + 0.2 * (2. * across - 1.).abs()) as f32, (y / period) as f32]
                        }),
                        normal: [[0., 0., 1.]; 3],
                        material: None,
                    });
                }
            }
        }
        // (the ground's creases between the nodes would show through as patches)
        settle(&mut out, grid);
        shade(&mut out);
        out
    }
}

/// Gives `triangles` the normals of their surface: each corner the mean of the faces about it, turned up.
/// Drawn with straight-up normals a junction's ground was lit as level where it climbs a bank at 10 per cent, a crease
/// of light along its edge with the stage road's ribbon that read as a hump (Theux route 1850 m, the user's note 16).
fn shade(triangles: &mut [Triangle]) {
    let key = |p: &[f64; 3]| [p[0], p[1]].map(|v| (v * 1000.).round() as i64);
    let mut sum: std::collections::HashMap<[i64; 2], [f64; 3]> = std::collections::HashMap::new();
    for t in triangles.iter() {
        let n = t.normal();
        let n = if n[2] < 0. { n.map(|v| -v) } else { n };
        for p in &t.pos {
            let e = sum.entry(key(p)).or_insert([0.; 3]);
            (0..3).for_each(|k| e[k] += n[k]);
        }
    }
    for t in triangles.iter_mut() {
        for (c, p) in t.pos.iter().enumerate() {
            let n = sum[&key(p)];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if l > 1e-12 {
                t.normal[c] = n.map(|v| (v / l) as f32);
            }
        }
    }
}

/// Whether a border's cell has paved ground beside it (the border's own line is the paved ground's edge, not a gap in it).
fn neighbours_paved(paved: &[bool], n: usize, u: usize, v: usize) -> bool {
    (v.saturating_sub(1)..(v + 2).min(n)).any(|y| (u.saturating_sub(1)..(u + 2).min(n)).any(|x| paved[y * n + x]))
}

/// The run of an oblique mouth's flank at offset `o` (left of the way) back from its start along `d` until it meets the
/// stage road's paved strip (inside it by [`OVERLAP`]), at most [`BACK`] metres: the side road's own edge goes on to the
/// stage road's edge instead of ending in a square cut with a corner on the verge.
fn flank_reach(start: [f64; 2], d: [f64; 2], o: f64, line: &Line) -> f64 {
    let at = |k: f64| [start[0] - d[1] * o - d[0] * k, start[1] + d[0] * o - d[1] * k];
    let inside = |q: [f64; 2]| {
        let (s, dist) = rbr_btb_writer::road::project(line, [q[0], q[1], 0.]);
        dist <= line.width_along(s) / 2. - OVERLAP
    };
    (0..=(BACK / 0.25) as usize).map(|k| k as f64 * 0.25).find(|&k| inside(at(k))).unwrap_or(BACK)
}

/// Vertices behind the start run no further back than their flank's meeting with the stage road's edge.
fn clip_start(triangles: &mut [Triangle], start: [f64; 2], d: [f64; 2], line: &Line, grid: &Grid) {
    for p in triangles.iter_mut().flat_map(|t| t.pos.iter_mut()) {
        let (x, y) = (p[0] - start[0], p[1] - start[1]);
        let (a, o) = (x * d[0] + y * d[1], -x * d[1] + y * d[0]);
        // Only a vertex behind the start can lie past its flank's reach (each probe of it projects on the whole line).
        if a >= 0. {
            continue;
        }
        let reach = flank_reach(start, d, o, line);
        if -a > reach {
            let q = [start[0] - d[1] * o - d[0] * reach, start[1] + d[0] * o - d[1] * reach];
            let z = grid.ground(q[0], q[1], p[2]).map_or(p[2], |(h, _)| h + RIBBON_LIFT);
            *p = [q[0], q[1], z];
        }
    }
}

/// A through road's ribbon where it lies over the stage road's, in quarters of its triangles' sides, each new vertex on
/// the surface under it. The stage road bends away under it and falls: metre rows of five columns lay as flat facets
/// over that twisted surface, and [`settle`] raised them clear of it by up to 0.3 m, slabs standing on the junction
/// (Theux route 1860 m, the lane running straight on at a hairpin on a 10 % slope).
fn refine(triangles: Vec<Triangle>, grid: &Grid, over: &Grid) -> Vec<Triangle> {
    let near = |g: &Grid, p: &[f64; 3]| g.ground(p[0], p[1], p[2]).map(|(h, _)| h).filter(|h| (h - p[2]).abs() < 0.5);
    let split = |t: Triangle| {
        let mid = |a: usize, b: usize| {
            let mut p: [f64; 3] = std::array::from_fn(|k| (t.pos[a][k] + t.pos[b][k]) / 2.);
            if let Some(z) = [near(grid, &p), near(over, &p)].into_iter().flatten().reduce(f64::max) {
                p[2] = z + RIBBON_LIFT;
            }
            let uv = std::array::from_fn(|k| (t.uv[a][k] + t.uv[b][k]) / 2.);
            let normal = std::array::from_fn(|k| (t.normal[a][k] + t.normal[b][k]) / 2.);
            (p, uv, normal)
        };
        let corner = |i: usize| (t.pos[i], t.uv[i], t.normal[i]);
        let (ab, bc, ca) = (mid(0, 1), mid(1, 2), mid(2, 0));
        [[corner(0), ab, ca], [ab, corner(1), bc], [ca, bc, corner(2)], [ab, bc, ca]].map(|v| Triangle {
            pos: v.map(|c| c.0),
            uv: v.map(|c| c.1),
            normal: v.map(|c| c.2),
            ..t
        })
    };
    triangles
        .into_iter()
        .flat_map(|t| {
            if !t.pos.iter().any(|p| near(over, p).is_some()) {
                return vec![t];
            }
            let mut out: Vec<Triangle> = split(t).into_iter().flat_map(split).collect();
            // Over the stage road's ribbon it lies on it: one surface. At the ribbon's lift over the higher of the
            // two (and its own corners at their columns' lifts, to 10 cm) it floated 2-6 cm over the stage road at a
            // crossfall of its own, a crease where the two met (Theux route 1856 m; the user's note 16, "humps").
            for p in out.iter_mut().flat_map(|t| t.pos.iter_mut()) {
                if let Some(z) = near(over, p) {
                    p[2] = z + LAY;
                }
            }
            out
        })
        .collect()
}

/// Metres a through road lies over the stage road's ribbon where it runs on it.
const LAY: f64 = 0.006;

/// Where the ground between a ribbon's vertices rises over the ribbon (a crease the five columns and the metre rows miss; at
/// a mouth, 3-10 cm) it shows through as patches of ground: each vertex goes up by the most the ground stands over a
/// triangle it belongs to, found on a lattice of points in each, the corners staying shared.
fn settle(triangles: &mut [Triangle], grid: &Grid) {
    const LATTICE: usize = 4;
    let key = |p: &[f64; 3]| [p[0], p[1]].map(|v| (v * 1000.).round() as i64);
    for _ in 0..2 {
        let mut up: std::collections::HashMap<[i64; 2], f64> = std::collections::HashMap::new();
        for t in triangles.iter() {
            let mut over = 0f64;
            for i in 0..=LATTICE {
                for j in 0..=LATTICE - i {
                    let w = [i, j, LATTICE - i - j].map(|v| v as f64 / LATTICE as f64);
                    let p: [f64; 3] = std::array::from_fn(|k| (0..3).map(|c| t.pos[c][k] * w[c]).sum());
                    let above = grid
                        .hits(p[0], p[1])
                        .into_iter()
                        .filter(|(h, g)| g.normal()[2].abs() > 0.3 && (h - p[2]).abs() < 0.3)
                        .map(|(h, _)| h - p[2])
                        .fold(0., f64::max);
                    over = over.max(above);
                }
            }
            if over > 0. {
                for p in &t.pos {
                    let e = up.entry(key(p)).or_insert(0.);
                    *e = e.max(over + 0.005);
                }
            }
        }
        for p in triangles.iter_mut().flat_map(|t| t.pos.iter_mut()) {
            if let Some(d) = up.get(&key(p)) {
                p[2] += d;
            }
        }
    }
}
