//! OSM roads as a guide for the stage road (`--osm-roads guide`): the highway ways the stage route follows, matched along
//! it, and how far their centre lines lie from the fitted line and from the LiDAR's paved strip.
//! OSM is typically 1-5 m off; the LiDAR fit stays the primary source, OSM only fills in where it is weak.
use crate::osm::Highway;
use crate::paved::Strip;
use rbr_btb_writer::road::Line;

/// A way is matched to the line only within this far and this close to its direction, metres and degrees.
const MATCH: f64 = 10.;
const ANGLE: f64 = 30.;
/// The way the last station matched is kept unless another is nearer by more than this, metres.
const STICKY: f64 = 1.5;

/// Where `p` lies against a polyline: distance, the segment's unit direction and the foot of the perpendicular.
#[derive(Clone, Copy, Debug)]
pub struct Foot {
    pub distance: f64,
    pub direction: [f64; 2],
    pub point: [f64; 2],
}

pub fn foot(poly: &[[f64; 2]], p: [f64; 2]) -> Option<Foot> {
    let mut best: Option<Foot> = None;
    for w in poly.windows(2) {
        let v = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
        let den = v[0] * v[0] + v[1] * v[1];
        if den < 1e-12 {
            continue;
        }
        let t = (((p[0] - w[0][0]) * v[0] + (p[1] - w[0][1]) * v[1]) / den).clamp(0., 1.);
        let q = [w[0][0] + t * v[0], w[0][1] + t * v[1]];
        let d = (p[0] - q[0]).hypot(p[1] - q[1]);
        if best.is_none_or(|b| d < b.distance) {
            let l = den.sqrt();
            best = Some(Foot { distance: d, direction: [v[0] / l, v[1] / l], point: q });
        }
    }
    best
}

/// One station of the stage line against OSM.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub s: f64,
    pub at: [f64; 2],
    pub tangent: [f64; 2],
    /// Index into the ways and the matched centre line's offset from the line (left of travel positive).
    pub way: Option<usize>,
    pub offset: Option<f64>,
}

/// The line's stations every `step` metres with the way each follows and its centre line's lateral offset.
pub fn along(line: &Line, ways: &[Highway], step: f64) -> Vec<Sample> {
    let length = line.length();
    let count = (length / step).ceil() as usize;
    let mut last: Option<usize> = None;
    (0..=count)
        .map(|k| {
            let s = (k as f64 * step).min(length);
            let (p, t) = line.sample(s);
            let l = t[0].hypot(t[1]).max(1e-9);
            let (at, tangent) = ([p[0], p[1]], [t[0] / l, t[1] / l]);
            let mut best: Option<(f64, usize, Foot)> = None;
            for (i, w) in ways.iter().enumerate() {
                let Some(f) = foot(&w.line, at) else { continue };
                let cos = (f.direction[0] * tangent[0] + f.direction[1] * tangent[1]).abs().min(1.);
                if f.distance > MATCH || cos.acos().to_degrees() > ANGLE {
                    continue;
                }
                let score = f.distance - if last == Some(i) { STICKY } else { 0. };
                if best.is_none_or(|b| score < b.0) {
                    best = Some((score, i, f));
                }
            }
            last = best.map(|b| b.1);
            let offset = best.map(|(_, _, f)| {
                let side = tangent[0] * (f.point[1] - at[1]) - tangent[1] * (f.point[0] - at[0]);
                if side >= 0. {
                    f.distance
                } else {
                    -f.distance
                }
            });
            Sample { s, at, tangent, way: best.map(|b| b.1), offset }
        })
        .collect()
}

pub fn quantile(values: &[f64], q: f64) -> f64 {
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    v.get(((v.len().max(1) - 1) as f64 * q).round() as usize).copied().unwrap_or(f64::NAN)
}

/// Whether a way is a road a car drives (the classes whose side roads are drawn): a track only with a paved surface.
pub fn drivable(h: &Highway) -> bool {
    // A private road is as much there as a public one (the stage itself runs on some); an untagged private service
    // way is a farm's or a yard's own, gravel as `tracks` draws it.
    let own = h.access.as_deref() == Some("private") && h.class == "service" && h.surface.is_none();
    let closed = own
        || matches!(h.access.as_deref(), Some("no" | "customers" | "delivery"))
        || matches!(h.service.as_deref(), Some("parking_aisle" | "driveway" | "drive-through" | "emergency_access"));
    // An unpaved way is a track to draw (`tracks`), not a road ribbon.
    if closed || h.surface.as_deref().is_some_and(|s| crate::yards::tagged(s).is_some()) {
        return false;
    }
    match h.class.as_str() {
        "motorway" | "trunk" | "primary" | "secondary" | "tertiary" | "unclassified" | "residential"
        | "living_street" | "service" => true,
        "primary_link" | "secondary_link" | "tertiary_link" => true,
        "track" => matches!(h.surface.as_deref(), Some("asphalt" | "paved" | "concrete" | "concrete:plates")),
        _ => false,
    }
}

/// Whether a way is an unpaved road or track a car follows, not a path: a loose `surface`, or a `track` without one
/// that is not grade 1 (as the road look's unpaved stretches, `road-look-auto.py`).
pub fn unpaved(h: &Highway) -> bool {
    let path = matches!(h.class.as_str(), "path" | "footway" | "cycleway" | "bridleway" | "steps" | "pedestrian");
    !path
        && match h.surface.as_deref() {
            Some(s) => crate::yards::tagged(s).is_some(),
            None => h.class == "track" && h.tracktype.as_deref() != Some("grade1"),
        }
}

/// The width of a way's road, metres: the tag, else what its class usually is.
pub fn default_width(h: &Highway) -> f64 {
    h.width.unwrap_or(match h.class.as_str() {
        "primary" | "secondary" | "trunk" | "motorway" => 6.,
        "tertiary" | "primary_link" | "secondary_link" | "tertiary_link" => 5.,
        "unclassified" | "residential" | "living_street" => 4.5,
        "service" => 3.5,
        _ => 3.,
    })
}

/// A way's polyline resampled every metre.
pub fn dense(poly: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out = vec![poly[0]];
    for w in poly.windows(2) {
        let len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        let n = len.floor() as usize;
        for k in 1..=n {
            let t = k as f64 / len;
            out.push([w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]);
        }
        if len - n as f64 > 0.01 {
            out.push(w[1]);
        }
    }
    out
}

/// A side road where it meets the stage road: the way's centre line leaving the stage line at arc length `s`, on `side`
/// (left of travel +1, right -1), every metre from the foot of the junction outwards.
#[derive(Clone, Debug)]
pub struct Stub {
    /// A paved driveway: drawn short, no collision.
    pub drive: bool,
    pub s: f64,
    pub side: f64,
    pub way: usize,
    pub points: Vec<[f64; 2]>,
    /// The way is the road the line runs on before or after this junction: a point of it [`FOLLOWED`] m into that stretch.
    /// The side road is that road going on, with its look, width and markings.
    pub follows: Option<[f64; 2]>,
    /// The road crosses the stage road ([`crossing`]): the point of the way it goes on as, on the other side.
    pub crosses: Option<[f64; 2]>,
}

/// A way that goes on from a crossing is followed to this far from the line, metres; it leaves the line within
/// [`CROSS_NEAR`] m of the stub's foot and goes on from the stub within [`CROSS_STRAIGHT`] degrees.
const CROSS: f64 = 6.;
const CROSS_NEAR: f64 = 8.;
const CROSS_STRAIGHT: f64 = 35.;

/// Where `stub`'s road crosses the stage road: another way a car drives (a road or a track, no driveway; the same way
/// where OSM maps the crossing road as one) leaves the line by the stub's foot on the other side and goes straight on
/// from the stub. That way's point [`CROSS`] m from the line.
fn crossing(line: &Line, ways: &[Highway], stub: &Stub) -> Option<[f64; 2]> {
    let (foot, out) = (stub.points[0], stub.points[stub.points.len().min(13) - 1]);
    let away = [out[0] - foot[0], out[1] - foot[1]];
    let project = |q: &[f64; 2]| rbr_btb_writer::road::project(line, [q[0], q[1], 0.]);
    ways.iter().filter(|w| drivable(w) || (unpaved(w) && w.service.as_deref() != Some("driveway"))).find_map(|w| {
        let pts = dense(&w.line);
        let k = pts.iter().position(|q| (q[0] - foot[0]).hypot(q[1] - foot[1]) <= CROSS_NEAR)?;
        [1isize, -1].into_iter().find_map(|dir| {
            let far =
                (1..=30).filter_map(|n| pts.get(k.checked_add_signed(dir * n)?)).find(|q| project(q).1 >= CROSS)?;
            let (p, t) = line.sample(project(far).0);
            let side = t[0] * (far[1] - p[1]) - t[1] * (far[0] - p[0]);
            let on = [foot[0] - far[0], foot[1] - far[1]];
            let cos =
                (on[0] * away[0] + on[1] * away[1]) / on[0].hypot(on[1]).max(1e-9) / away[0].hypot(away[1]).max(1e-9);
            (side * stub.side < 0. && cos >= CROSS_STRAIGHT.to_radians().cos()).then_some(*far)
        })
    })
}

/// The stage road's point [`FOLLOWED`] m before or after a junction at `s` where the line turns (by [`TURNS`] degrees or
/// more) and the side road `points` goes straight on from it (within [`STRAIGHT`] degrees): OSM cuts a road into ways at
/// its junctions, so the road going on is rarely the way the line was on.
fn straight_on(line: &Line, s: f64, points: &[[f64; 2]]) -> Option<[f64; 2]> {
    const TURNS: f64 = 35.;
    const STRAIGHT: f64 = 25.;
    let (a, b) = (points[points.len().min(6) - 1], points[points.len().min(26) - 1]);
    let d = [b[0] - a[0], b[1] - a[1]];
    let angle = |u: [f64; 2], v: [f64; 2]| {
        ((u[0] * v[0] + u[1] * v[1]) / u[0].hypot(u[1]).max(1e-9) / v[0].hypot(v[1]).max(1e-9))
            .clamp(-1., 1.)
            .acos()
            .to_degrees()
    };
    let f = FOLLOWED as f64;
    if s < f || s + f > line.length() {
        return None;
    }
    let ((before, tb), (after, ta)) = (line.sample(s - f), line.sample(s + f));
    let (tb, ta) = ([tb[0], tb[1]], [ta[0], ta[1]]);
    if angle(tb, ta) < TURNS {
        return None;
    }
    if angle(d, tb) <= STRAIGHT {
        Some([before[0], before[1]])
    } else if angle(d, [-ta[0], -ta[1]]) <= STRAIGHT {
        Some([after[0], after[1]])
    } else {
        None
    }
}

/// A stretch on the road this long makes the way the line's own road there, metres (of the way's points, a metre apart);
/// its look is read this far into the stretch.
const FOLLOWED: usize = 25;

/// A way within this far of the line at its nearest sample touches it, metres.
const TOUCH: f64 = 12.;
/// Stubs carry collision this far from the stage road's edge, metres.
pub const STUB_LENGTH: f64 = 45.;
/// Side roads are drawn out to this far from the stage line (the drawn ground ends 150 m from it), and at most [`DRAWN_LENGTH`]
/// metres along the way.
pub const DRAWN_REACH: f64 = 152.;
pub const DRAWN_LENGTH: f64 = 260.;
/// The way is followed this far from the foot, so that a side road still has [`DRAWN_LENGTH`] after the paved edge.
const WALK: f64 = 280.;
const SHORTEST: f64 = 15.;
/// A paved driveway is drawn this far from the stage road's edge, metres, and is 3 m wide unless tagged.
const DRIVE_LENGTH: f64 = 40.;
const DRIVE_WIDTH: f64 = 3.;
const DRIVE_SHORTEST: f64 = 6.;

/// Whether a way is a driveway to draw: a `service=driveway` whose `surface` tag says paved (an untagged one is gravel, as
/// `yards` paints it; an unpaved one is a track, `tracks`). Private ones count: they are drawn, never driven.
pub fn paved_drive(h: &Highway) -> bool {
    h.class == "service"
        && h.service.as_deref() == Some("driveway")
        && h.access.as_deref() != Some("no")
        && h.surface.as_deref().is_some_and(|s| crate::yards::tagged(s).is_none() && s != "grass")
}
/// A way meeting the line at under this angle runs along it, degrees.
const ALONG: f64 = 30.;
/// A way has left the stage road once it is this far from the line, reached within [`LEAVE_WITHIN`] metres of its foot.
const LEAVE: f64 = 3.5;
const LEAVE_WITHIN: isize = 25;
/// ...or, where the line itself turns there, once it has gained what [`ALONG`] degrees would over this many metres.
const GAIN_OVER: isize = 20;

/// The side roads of `ways` that meet `line` (the fitted stage line): where a drivable way comes within [`TOUCH`] of it at
/// more than [`ALONG`] degrees and leaves it (not a way the line runs along).
pub fn stubs(line: &Line, ways: &[Highway]) -> Vec<Stub> {
    let mut out = Vec::new();
    for (i, w) in ways.iter().enumerate() {
        let drive = !drivable(w) && paved_drive(w);
        if !drivable(w) && !drive {
            continue;
        }
        let pts = dense(&w.line);
        if pts.len() < 3 {
            continue;
        }
        let near: Vec<(f64, f64)> = pts.iter().map(|q| rbr_btb_writer::road::project(line, [q[0], q[1], 0.])).collect();
        let mut k = 0;
        while k < pts.len() {
            if near[k].1 > TOUCH {
                k += 1;
                continue;
            }
            let end = (k..pts.len()).find(|&j| near[j].1 > TOUCH).unwrap_or(pts.len());
            let nearest = |a: usize, b: usize| (a..=b).min_by(|&a, &b| near[a].1.total_cmp(&near[b].1)).unwrap();
            // ...of a stretch's end: the point nearest that end among those as near the line as its nearest (to 0.3 m).
            let foot = |a: usize, b: usize, last: bool| {
                let most = near[nearest(a, b)].1 + 0.3;
                let mut within = (a..=b).filter(|&i| near[i].1 <= most);
                if last { within.next_back() } else { within.next() }.unwrap()
            };
            // The feet: a way leaves the road at both ends of each stretch it lies on it (under LEAVE), from the stretch's
            // point nearest the line within reach of that end. A crossing has one short stretch, so one foot both ways;
            // a way the line follows and then turns off leaves it far from the run's nearest point.
            let mut feet: Vec<(usize, isize, Option<usize>)> = Vec::new();
            let mut j = k;
            while j < end {
                if near[j].1 >= LEAVE {
                    j += 1;
                    continue;
                }
                let last = (j..end).find(|&i| near[i].1 >= LEAVE).unwrap_or(end) - 1;
                let within = LEAVE_WITHIN as usize - 1;
                let own = last - j >= 2 * FOLLOWED;
                feet.push((foot(last.saturating_sub(within).max(j), last, true), 1, own.then(|| last - FOLLOWED)));
                feet.push((foot(j, (j + within).min(last), false), -1, own.then_some(j + FOLLOWED)));
                j = last + 1;
            }
            if feet.is_empty() {
                let k0 = nearest(k, end - 1);
                feet = vec![(k0, 1, None), (k0, -1, None)];
            }
            k = end;
            let near_line = |q: &[f64; 2]| rbr_btb_writer::road::project(line, [q[0], q[1], 0.]).1;
            for (k0, dir, own) in feet {
                let s = near[k0].0;
                let at = |n: isize| k0.checked_add_signed(dir * n).filter(|&j| j < pts.len());
                // Out from the foot to where the way leaves the road (LEAVE m from the line), then on while it keeps leaving.
                let Some(leave) = (0..=LEAVE_WITHIN).find(|&n| at(n).is_some_and(|j| near[j].1 >= LEAVE)) else {
                    continue;
                };
                let (Some(l0), Some(l1)) = (at(leave), at(leave + 4)) else { continue };
                let d = [pts[l1][0] - pts[l0][0], pts[l1][1] - pts[l0][1]];
                let t_there = line.sample(near[l0].0).1;
                let cos = ((d[0] * t_there[0] + d[1] * t_there[1])
                    / d[0].hypot(d[1]).max(1e-9)
                    / t_there[0].hypot(t_there[1]).max(1e-9))
                .abs()
                .min(1.);
                // Where the line turns off the way, the tangent at the foot of the leaving point is already turning with it:
                // there the way counts as leaving when it gains the distance a way at ALONG degrees would.
                let gains = at(leave + GAIN_OVER)
                    .is_some_and(|j| near[j].1 - near[l0].1 >= GAIN_OVER as f64 * ALONG.to_radians().sin());
                if cos.acos().to_degrees() <= ALONG && !gains {
                    continue;
                }
                let mut points = vec![pts[k0]];
                let mut far = near[k0].1;
                for n in 1..=WALK as isize {
                    let Some(j) = at(n) else { break };
                    if near[j].1 + 1. < far {
                        break;
                    }
                    far = far.max(near[j].1);
                    points.push(pts[j]);
                }
                // A stub the line itself runs along (the road bent back beside it) is no side road.
                let head = &points[..points.len().min(70)];
                let running = head.len() > 20 && head[head.len() - 20..].iter().any(|q| near_line(q) < 4.);
                if (points.len() as f64) < if drive { DRIVE_SHORTEST } else { SHORTEST } || running {
                    continue;
                }
                // Its side: of the line where the leaving point lies beside it, by the tangent a little on (at the foot the
                // way a turning line has just left runs straight down the tangent).
                let (q, sq) = (pts[l1], near[l1].0);
                let (p, t) = (line.sample(sq).0, line.sample((sq + 3.).min(line.length())).1);
                let side = t[0] * (q[1] - p[1]) - t[1] * (q[0] - p[0]);
                let follows = own.map(|j| pts[j]).or_else(|| if drive { None } else { straight_on(line, s, &points) });
                out.push(Stub {
                    drive,
                    s,
                    side: if side >= 0. { 1. } else { -1. },
                    way: i,
                    points,
                    follows,
                    crosses: None,
                });
            }
        }
    }
    let crosses: Vec<Option<[f64; 2]>> =
        out.iter().map(|s| (!s.drive && s.follows.is_none()).then(|| crossing(line, ways, s)).flatten()).collect();
    for (s, c) in out.iter_mut().zip(crosses) {
        s.crosses = c;
    }
    out
}

/// A measured strip whose middle is further than this from the way OSM maps there is not trusted (canopy and yards
/// give edges metres off the road), metres.
const REJECT: f64 = 2.5;
/// OSM's offset is trusted as a prior only this near the line, metres (the route lies within 4.4 m of OSM's roads).
const PRIOR_REACH: f64 = 4.;
/// The edge across a side road's mouth is held to the straight run of the edges either side of it plus this, metres.
const MOUTH_SLACK: f64 = 0.4;
/// A mouth reaches this far past half the side road's width on the stage road's line, metres.
const MOUTH_MARGIN: f64 = 3.;

/// What [`assist`] changed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Assisted {
    pub rejected: usize,
    pub filled: usize,
    pub clamped: usize,
}

/// `strips` (the LiDAR's paved strips every 2 m along the stage line) with OSM as the prior where the point cloud is weak:
/// a strip whose middle lies over [`REJECT`] from the way mapped there is dropped; a station with none takes the way's
/// centre line (offset smoothed over five stations) at the strips' median width (the way's `width` tag when it has one);
/// and across a side road's mouth each edge on that side is held to the line between the edges before and after it.
pub fn assist(strips: &[Strip], samples: &[Sample], ways: &[Highway], stubs: &[Stub]) -> (Vec<Strip>, Assisted) {
    let mut done = Assisted::default();
    let n = strips.len();
    let raw: Vec<Option<f64>> = (0..n).map(|i| samples.get(i).and_then(|s| s.offset)).collect();
    let osm: Vec<Option<f64>> = (0..n)
        .map(|i| {
            let near: Vec<f64> = raw[i.saturating_sub(2)..=(i + 2).min(n - 1)].iter().flatten().copied().collect();
            (near.len() >= 3).then(|| quantile(&near, 0.5))
        })
        .collect();
    let widths: Vec<f64> = strips.iter().filter_map(|s| s.edges.map(|e| e.1 - e.0)).collect();
    let usual = if widths.is_empty() { 5. } else { quantile(&widths, 0.5) };
    let mut out: Vec<Strip> = strips.to_vec();
    for (i, st) in out.iter_mut().enumerate() {
        let Some(o) = osm[i].filter(|o| o.abs() <= PRIOR_REACH) else { continue };
        if let Some((lo, hi)) = st.edges {
            if ((lo + hi) / 2. - o).abs() > REJECT {
                st.edges = None;
                done.rejected += 1;
            }
        }
        if st.edges.is_none() {
            let half = samples[i].way.and_then(|w| ways[w].width).unwrap_or(usual) / 2.;
            st.edges = Some((o - half, o + half));
            done.filled += 1;
        }
    }
    let (out, clamped) = clamp_mouths(&out, ways, stubs);
    done.clamped = clamped;
    (out, done)
}

pub fn clamp_mouths(strips: &[Strip], ways: &[Highway], stubs: &[Stub]) -> (Vec<Strip>, usize) {
    let n = strips.len();
    let mut out = strips.to_vec();
    let mut clamped = 0;
    for stub in stubs {
        let half = ways[stub.way].width.unwrap_or_else(|| default_width(&ways[stub.way])) / 2. + MOUTH_MARGIN;
        let (a, b) = (stub.s - half, stub.s + half);
        let before = (0..n).rev().find(|&i| out[i].s < a && out[i].edges.is_some());
        let after = (0..n).find(|&i| out[i].s > b && out[i].edges.is_some());
        let (Some(before), Some(after)) = (before, after) else { continue };
        let (e0, e1) = (out[before].edges.unwrap(), out[after].edges.unwrap());
        let span = (out[after].s - out[before].s).max(1e-9);
        for i in 0..n {
            if out[i].s < a || out[i].s > b {
                continue;
            }
            let Some((lo, hi)) = out[i].edges else { continue };
            let t = ((out[i].s - out[before].s) / span).clamp(0., 1.);
            let line = |x0: f64, x1: f64| x0 + (x1 - x0) * t;
            let (lo2, hi2) = if stub.side > 0. {
                (lo, hi.min(line(e0.1, e1.1) + MOUTH_SLACK))
            } else {
                (lo.max(line(e0.0, e1.0) - MOUTH_SLACK), hi)
            };
            if (lo2, hi2) != (lo, hi) {
                out[i].edges = Some((lo2, hi2));
                clamped += 1;
            }
        }
    }
    (out, clamped)
}

/// OSM's highways near the stage line, matched along it, and the side roads meeting it.
pub struct Guide {
    pub ways: Vec<Highway>,
    /// The line's samples every [`crate::profile::STATION`], one per paved strip.
    pub samples: Vec<Sample>,
    pub stubs: Vec<Stub>,
}

impl Guide {
    pub fn new(cache: &std::path::Path, line: &Line) -> Result<Guide, String> {
        let plan: Vec<[f64; 2]> = line.points.iter().map(|p| [p[0], p[1]]).collect();
        let ways = crate::osm::fetch_highways(cache, &plan)?;
        let samples = along(line, &ways, crate::profile::STATION);
        let stubs = stubs(line, &ways);
        Ok(Guide { ways, samples, stubs })
    }
}

/// A side road to draw: its centre line every metre from the stage road's edge outwards, its paved width and the offset of
/// the paved middle from the centre line (left of travel positive).
#[derive(Clone, Debug)]
pub struct SideRoad {
    pub way: i64,
    pub class: String,
    pub points: Vec<[f64; 2]>,
    pub width: f64,
    pub shift: f64,
    /// Points from the start that carry collision ([`STUB_LENGTH`]); the rest is drawn only.
    pub solid: usize,
    /// Branches off another side road, drawn a hair lower than it so the two never z-fight.
    pub branch: bool,
    /// Another road goes on from its far end (or the ground ends there): it is not narrowed.
    pub open: bool,
    /// [`Stub::follows`].
    pub follows: Option<[f64; 2]>,
    /// [`Stub::crosses`], for a road at least as wide as the stage road there: its surface runs on across the stage
    /// road's (a narrower lane ends at the stage road's edges).
    pub crosses: Option<[f64; 2]>,
}

/// `p` moved off `roads`: one standing within `clearance` m of a road's strip goes straight out to that distance from
/// its edge, on the side it stands (the right of the road's direction for one on its middle). OSM maps a sign as a node
/// of the way it belongs to: a village's board stood in the middle of its lane (Theux route 1860 m).
pub fn beside(roads: &[SideRoad], p: [f64; 2], clearance: f64) -> [f64; 2] {
    for r in roads {
        let reach = r.width / 2. + clearance;
        if crate::trees::outside(crate::trees::bounds(&r.points), p[0], p[1], reach) {
            continue;
        }
        let nearest = r.points.windows(2).map(|w| {
            let (v, u) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [p[0] - w[0][0], p[1] - w[0][1]]);
            let t = ((u[0] * v[0] + u[1] * v[1]) / (v[0] * v[0] + v[1] * v[1]).max(1e-12)).clamp(0., 1.);
            let q = [w[0][0] + v[0] * t, w[0][1] + v[1] * t];
            ((p[0] - q[0]).hypot(p[1] - q[1]), q, v)
        });
        let Some((d, q, v)) = nearest.min_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
        if d < reach {
            let l = v[0].hypot(v[1]).max(1e-9);
            let out = if d > 0.05 { [(p[0] - q[0]) / d, (p[1] - q[1]) / d] } else { [v[1] / l, -v[0] / l] };
            return [q[0] + out[0] * reach, q[1] + out[1] * reach];
        }
    }
    p
}

/// Narrowest a side road is drawn, metres, and the most its paved middle lies off OSM's centre line.
const SIDE_NARROWEST: f64 = 2.5;
const SIDE_SHIFT: f64 = 1.;
/// ...and no wider than the class's usual width plus this: the strips beside a yard or a car park measure the yard.
const SIDE_SLACK: f64 = 1.5;
/// The point cloud's strips count only where the road has left the stage road's mouth, metres from the stub's start.
const SIDE_CLEAR: f64 = 8.;
/// A crossing road counts as wide as the stage road when it is narrower by no more than this, metres.
const CROSS_SLACK: f64 = 0.5;

/// The stubs as side roads. Each starts where its way leaves the stage road's paved edge (`edge(s, side)`: the offset of the
/// edge from the line, positive), joined to the foot of the junction by a straight piece when the foot lies outside it.
/// Width: OSM's `width` tag, else the median of the point cloud's strips beyond the mouth (3 or more found), else what the
/// way's class usually is; the middle's offset likewise (clamped to 1 m). Stubs that start within 4 m of one already kept
/// on the same side, going the same way, are dropped (two ways mapped over one road).
pub fn side_roads(
    line: &Line,
    ways: &[Highway],
    stubs: &[Stub],
    edge: &dyn Fn(f64, f64) -> f64,
    cloud: Option<&crate::paved::Cloud>,
) -> Vec<SideRoad> {
    let mut out: Vec<SideRoad> = Vec::new();
    let mut starts: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
    for st in stubs {
        let way = &ways[st.way];
        let reach = edge(st.s, st.side);
        let from = |q: &[f64; 2]| rbr_btb_writer::road::project(line, [q[0], q[1], 0.]).1;
        // The first point at or beyond the paved edge; the foot's straight run back to it when the foot is outside.
        let first = st.points.iter().position(|q| from(q) >= reach - 0.6).unwrap_or(0);
        let mut points: Vec<[f64; 2]> = Vec::new();
        if from(&st.points[0]) > reach + 0.2 {
            let (p, t) = line.sample(st.s);
            let l = t[0].hypot(t[1]).max(1e-9);
            let n = [-t[1] / l, t[0] / l];
            let e = [p[0] + n[0] * st.side * reach, p[1] + n[1] * st.side * reach];
            let g = st.points[0];
            let len = (g[0] - e[0]).hypot(g[1] - e[1]);
            for k in 0..(len.floor() as usize) {
                let f = k as f64 / len;
                points.push([e[0] + (g[0] - e[0]) * f, e[1] + (g[1] - e[1]) * f]);
            }
        }
        points.extend_from_slice(&st.points[first..]);
        let reach = if st.drive { DRIVE_LENGTH } else { DRAWN_LENGTH };
        let out_of_view = points.iter().position(|q| from(q) > DRAWN_REACH);
        points.truncate(out_of_view.map_or(usize::MAX, |i| i + 1).min(reach as usize + 1));
        let shortest = if st.drive { DRIVE_SHORTEST as usize } else { 12 };
        if points.len() < shortest {
            continue;
        }
        let dir = {
            let (a, b) = (points[0], points[shortest - 1]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
        };
        if starts.iter().any(|(q, d, side)| {
            *side == st.side
                && (q[0] - points[0][0]).hypot(q[1] - points[0][1]) < 4.
                && d[0] * dir[0] + d[1] * dir[1] > 0.9
        }) {
            continue;
        }
        starts.push((points[0], dir, st.side));
        let tag = way.width;
        let (mut width, mut shift) = (if st.drive { DRIVE_WIDTH } else { default_width(way) }, 0.);
        if let Some(cloud) = cloud.filter(|_| !st.drive) {
            let centre = Line::new(points.iter().map(|p| [p[0], p[1], 0.]).collect(), vec![4.; points.len()]);
            let strips = crate::paved::along(cloud, &centre);
            let found: Vec<(f64, f64)> = strips.iter().filter(|t| t.s >= SIDE_CLEAR).filter_map(|t| t.edges).collect();
            if found.len() >= 3 {
                let widths: Vec<f64> = found.iter().map(|e| e.1 - e.0).collect();
                let middles: Vec<f64> = found.iter().map(|e| (e.0 + e.1) / 2.).collect();
                width = quantile(&widths, 0.5).min(default_width(way) + SIDE_SLACK).max(SIDE_NARROWEST);
                shift = quantile(&middles, 0.5).clamp(-SIDE_SHIFT, SIDE_SHIFT);
            }
        }
        // The road the line was on keeps the stage road's own paved width there.
        let own = st
            .follows
            .map(|f| rbr_btb_writer::road::project(line, [f[0], f[1], 0.]).0)
            .map(|s| edge(s, 1.) + edge(s, -1.));
        let width = own.unwrap_or(tag.unwrap_or(width));
        // Of two drawn roads across one junction the first carries the crossing.
        let crosses = st.crosses.filter(|c| {
            width + CROSS_SLACK >= edge(st.s, 1.) + edge(st.s, -1.)
                && !out
                    .iter()
                    .any(|r| r.crosses.is_some() && (r.points[0][0] - c[0]).hypot(r.points[0][1] - c[1]) < 2. * CROSS)
        });
        out.push(SideRoad {
            follows: st.follows,
            crosses,
            way: way.id,
            class: way.class.clone(),
            points,
            width,
            shift: if own.is_some() { 0. } else { shift },
            solid: if st.drive { 0 } else { STUB_LENGTH as usize + 1 },
            branch: false,
            open: false,
        });
    }
    let used: Vec<i64> = out.iter().map(|r| r.way).collect();
    branches(line, ways, out, used)
}

/// A branch is a way whose node lies this near a road's centre line, metres.
const JUNCTION: f64 = 1.5;
/// Branches come at most this many roads deep.
const DEPTH: usize = 3;

/// `roads` and the roads that branch off them (and off each other, [`DEPTH`] deep): drivable ways with a vertex on a road's
/// centre line past its mouth, each followed both ways from the node (not back along the road, not into the stage road's own
/// stubs) out to [`DRAWN_REACH`] from `line`. Drawn only: no collision. A road another goes on from is marked `open`.
fn branches(line: &Line, ways: &[Highway], mut all: Vec<SideRoad>, mut used: Vec<i64>) -> Vec<SideRoad> {
    let from = |q: &[f64; 2]| rbr_btb_writer::road::project(line, [q[0], q[1], 0.]).1;
    let dense_ways: Vec<Option<Vec<[f64; 2]>>> =
        ways.iter().map(|w| (drivable(w) && !w.bridge && !w.tunnel && w.layer == 0).then(|| dense(&w.line))).collect();
    let mut parents = 0..all.len();
    for _ in 0..DEPTH {
        let start = all.len();
        for p in parents.clone() {
            let parent = all[p].clone();
            for (w, pts) in ways.iter().zip(&dense_ways) {
                let Some(pts) = pts else { continue };
                if used.contains(&w.id) {
                    continue;
                }
                // The way's point nearest the road's centre line, past the road's first stretch (the stage road's own mouth).
                let near = |q: &[f64; 2]| {
                    parent
                        .points
                        .iter()
                        .enumerate()
                        .skip(8)
                        .map(|(i, c)| (i, (c[0] - q[0]).hypot(c[1] - q[1])))
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                };
                let Some((k0, (at, d))) = pts
                    .iter()
                    .enumerate()
                    .filter_map(|(k, q)| Some((k, near(q)?)))
                    .min_by(|a, b| a.1 .1.total_cmp(&b.1 .1))
                else {
                    continue;
                };
                if d > JUNCTION {
                    continue;
                }
                let mut made = false;
                for dir in [1isize, -1] {
                    let mut points = vec![pts[k0]];
                    for n in 1..=WALK as isize {
                        let Some(q) = k0.checked_add_signed(dir * n).and_then(|j| pts.get(j)) else { break };
                        if n > 20 && from(q) < TOUCH + 2. {
                            break;
                        }
                        points.push(*q);
                        if from(q) > DRAWN_REACH {
                            break;
                        }
                    }
                    points.truncate(DRAWN_LENGTH as usize + 1);
                    // Not back along the road it leaves, not into the stage road.
                    let along = points
                        .get(12)
                        .is_some_and(|q| parent.points.iter().any(|c| (c[0] - q[0]).hypot(c[1] - q[1]) < 3.));
                    if points.len() < 12 || along || from(&points[0]) < TOUCH + 2. {
                        continue;
                    }
                    made = true;
                    all.push(SideRoad {
                        way: w.id,
                        class: w.class.clone(),
                        points,
                        width: default_width(w),
                        shift: 0.,
                        solid: 0,
                        branch: true,
                        open: false,
                        follows: None,
                        crosses: None,
                    });
                }
                if made {
                    used.push(w.id);
                    all[p].open |= at + 12 >= parent.points.len();
                }
            }
        }
        parents = start..all.len();
    }
    all
}

/// A station of the report: route metre, OSM offset of the fitted line, of the raw route, the paved strip's middle.
type Row = (f64, Option<f64>, Option<f64>, Option<f64>);
type Pick<'a> = &'a dyn Fn(&Row) -> Option<f64>;

/// The distribution of `values` as `n, p10, p50, p90, p99` of their magnitude and the signed median.
fn describe(name: &str, values: &[f64]) -> String {
    let abs: Vec<f64> = values.iter().map(|v| v.abs()).collect();
    format!(
        "{name}: n {} |off| p50 {:.2} p90 {:.2} p99 {:.2} max {:.2} m, signed p10 {:+.2} p50 {:+.2} p90 {:+.2}",
        values.len(),
        quantile(&abs, 0.5),
        quantile(&abs, 0.9),
        quantile(&abs, 0.99),
        quantile(&abs, 1.),
        quantile(values, 0.1),
        quantile(values, 0.5),
        quantile(values, 0.9)
    )
}

/// Writes `offsets.csv` and `ways.csv` to `out` and prints the distributions of the fitted line's (and the raw route's)
/// offset to OSM's centre line and to the paved strip's middle. `base` is the line's arc length on the route.
pub fn report(
    raw: &Line,
    fitted: &Line,
    ways: &[Highway],
    strips: &[Strip],
    base: f64,
    out: &std::path::Path,
) -> Result<(), String> {
    let near = |l: &Line| along(l, ways, 5.);
    let (fit, rough) = (near(fitted), near(raw));
    let mut csv = String::from("route_m,x,y,tx,ty,way,class,osm_off,raw_osm_off,paved_mid,paved_right,paved_left\n");
    let mut rows = Vec::new();
    for (k, f) in fit.iter().enumerate() {
        let r = rough.get(k).and_then(|r| r.offset);
        let strip = strips.get(strips.partition_point(|t| t.s < f.s).min(strips.len().saturating_sub(1)));
        let (pr, pl) = strip.and_then(|t| t.edges).unzip();
        let mid = pr.zip(pl).map(|(a, b)| (a + b) / 2.);
        let c = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v:.2}"));
        let way = f.way.map(|i| &ways[i]);
        csv.push_str(&format!(
            "{:.0},{:.2},{:.2},{:.4},{:.4},{},{},{},{},{},{},{}\n",
            base + f.s,
            f.at[0],
            f.at[1],
            f.tangent[0],
            f.tangent[1],
            way.map_or(0, |w| w.id),
            way.map_or("", |w| w.class.as_str()),
            c(f.offset),
            c(r),
            c(mid),
            c(pr),
            c(pl)
        ));
        rows.push((base + f.s, f.offset, r, mid));
    }
    let w = |name: &str| out.join(name);
    std::fs::write(w("offsets.csv"), csv).map_err(|e| e.to_string())?;
    let line: String = (0..=fitted.length() as usize)
        .map(|i| {
            let p = fitted.sample(i as f64).0;
            format!("{:.0},{:.2},{:.2}\n", base + i as f64, p[0], p[1])
        })
        .collect();
    std::fs::write(w("fitted.csv"), line).map_err(|e| e.to_string())?;
    let mut text = String::from("id,class,width,surface,bridge,layer,points\n");
    for h in ways {
        let pts: Vec<String> = h.line.iter().map(|p| format!("{:.2} {:.2}", p[0], p[1])).collect();
        text.push_str(&format!(
            "{},{},{},{},{},{},{}\n",
            h.id,
            h.class,
            h.width.map_or(String::new(), |v| v.to_string()),
            h.surface.as_deref().unwrap_or(""),
            h.bridge,
            h.layer,
            pts.join(";")
        ));
    }
    std::fs::write(w("ways.csv"), text).map_err(|e| e.to_string())?;

    let matched = |f: Pick| -> Vec<f64> { rows.iter().filter_map(f).collect() };
    eprintln!("{} stations every 5 m, {} OSM highway ways near", rows.len(), ways.len());
    let share = |v: &[f64]| 100. * v.len() as f64 / rows.len().max(1) as f64;
    let fit_osm = matched(&|r: &Row| r.1);
    let raw_osm = matched(&|r: &Row| r.2);
    let paved = matched(&|r: &Row| r.3);
    let diff = matched(&|r: &Row| r.1.zip(r.3).map(|(o, p)| o - p));
    eprintln!(
        "matched to OSM: fitted {:.0} %, raw route {:.0} %; paved strip found {:.0} %",
        share(&fit_osm),
        share(&raw_osm),
        share(&paved)
    );
    eprintln!("{}", describe("raw route vs OSM   ", &raw_osm));
    eprintln!("{}", describe("fitted line vs OSM ", &fit_osm));
    eprintln!("{}", describe("paved middle vs fit", &paved));
    eprintln!("{}", describe("OSM vs paved middle", &diff));
    eprintln!("per km: fit-OSM |p50| / |p90|, paved-fit |p50|, OSM-paved |p50| / |p90|, OSM share");
    let km = |r: &Row| (r.0 / 1000.).floor() as i64;
    let (first, last) = (km(&rows[0]), km(rows.last().unwrap()));
    for k in first..=last {
        let of = |f: Pick| -> Vec<f64> { rows.iter().filter(|r| km(r) == k).filter_map(f).map(f64::abs).collect() };
        let total = rows.iter().filter(|r| km(r) == k).count().max(1);
        let (a, b, c) = (of(&|r: &Row| r.1), of(&|r: &Row| r.3), of(&|r: &Row| r.1.zip(r.3).map(|(o, p)| o - p)));
        eprintln!(
            "  km {k:>2}: {:.2} / {:.2}, {:.2}, {:.2} / {:.2}, {:.0} %",
            quantile(&a, 0.5),
            quantile(&a, 0.9),
            quantile(&b, 0.5),
            quantile(&c, 0.5),
            quantile(&c, 0.9),
            100. * a.len() as f64 / total as f64
        );
    }
    // Spots where the sources disagree: fit-OSM over 3 m or OSM-paved over 3 m, grouped within 30 m.
    let mut spots: Vec<(f64, f64, &str)> = Vec::new();
    for r in &rows {
        let reasons = [(r.1.map(f64::abs), "fit-OSM"), (r.1.zip(r.3).map(|(o, p)| (o - p).abs()), "OSM-paved")];
        for (v, why) in reasons {
            if let Some(v) = v.filter(|v| *v > 3.) {
                if spots.last().is_some_and(|l| r.0 - l.0 < 30. && l.2 == why) {
                    let l = spots.last_mut().unwrap();
                    l.1 = l.1.max(v);
                } else {
                    spots.push((r.0, v, why));
                }
            }
        }
    }
    spots.sort_by(|a, b| b.1.total_cmp(&a.1));
    eprintln!("{} places where fit-OSM or OSM-paved exceeds 3 m (worst first, route m):", spots.len());
    for (s, v, why) in spots.iter().take(30) {
        eprintln!("  {s:>7.0} {why} {v:.1} m");
    }
    // Tags as cross-checks: bridges, tunnels and the surface and width of the ways followed.
    let mut followed: std::collections::BTreeMap<usize, (f64, f64, usize, Vec<f64>)> = Default::default();
    for (f, r) in fit.iter().zip(&rows) {
        if let Some(i) = f.way {
            let e = followed.entry(i).or_insert((r.0, r.0, 0, Vec::new()));
            e.1 = r.0;
            e.2 += 1;
            if let Some(m) = strips
                .get(strips.partition_point(|t| t.s < f.s).min(strips.len().saturating_sub(1)))
                .and_then(|t| t.edges)
            {
                e.3.push(m.1 - m.0);
            }
        }
    }
    eprintln!(
        "followed ways with a tag worth checking (route m range, length followed, paved width p50 of the strips):"
    );
    for (i, (a, z, n, widths)) in &followed {
        let h = &ways[*i];
        if *n >= 3 && (h.bridge || h.tunnel || h.width.is_some() || h.surface.is_some() || h.layer != 0) {
            eprintln!(
                "  way {} {} {:.0}-{:.0} m ({} m): bridge {} tunnel {} layer {} width {:?} surface {:?}; paved p50 {:.1} m",
                h.id,
                h.class,
                a,
                z,
                n * 5,
                h.bridge,
                h.tunnel,
                h.layer,
                h.width,
                h.surface,
                quantile(widths, 0.5)
            );
        }
    }
    let mut by: std::collections::BTreeMap<String, (usize, Vec<f64>)> = Default::default();
    for (f, r) in fit.iter().zip(&rows) {
        if let Some(i) = f.way {
            let key = format!("{} / {}", ways[i].class, ways[i].surface.as_deref().unwrap_or("-"));
            let e = by.entry(key).or_default();
            e.0 += 1;
            if let Some(m) = strips
                .get(strips.partition_point(|t| t.s < f.s).min(strips.len().saturating_sub(1)))
                .and_then(|t| t.edges)
            {
                e.1.push(m.1 - m.0);
            }
            let _ = r;
        }
    }
    eprintln!("class / surface of the followed ways: metres followed, paved width p10 / p50 / p90:");
    for (k, (n, w)) in &by {
        eprintln!(
            "  {k:<28} {:>6} m  {:.1} / {:.1} / {:.1}",
            n * 5,
            quantile(w, 0.1),
            quantile(w, 0.5),
            quantile(w, 0.9)
        );
    }
    let found = stubs(fitted, ways);
    let mut text = String::new();
    for st in &found {
        let pts: Vec<String> = st.points.iter().map(|p| format!("{:.2} {:.2}", p[0], p[1])).collect();
        text.push_str(&format!(
            "{:.0},{},{},{},{}\n",
            base + st.s,
            st.side,
            ways[st.way].id,
            ways[st.way].class,
            pts.join(";")
        ));
    }
    std::fs::write(w("stubs.csv"), text).map_err(|e| e.to_string())?;
    let mut classes: std::collections::BTreeMap<&str, usize> = Default::default();
    for st in &found {
        *classes.entry(ways[st.way].class.as_str()).or_default() += 1;
    }
    eprintln!("{} side-road stubs at junctions: {classes:?}", found.len());
    // Stretches with no OSM way within reach and direction.
    let mut gaps: Vec<(f64, f64)> = Vec::new();
    for r in rows.iter().filter(|r| r.1.is_none()) {
        match gaps.last_mut() {
            Some(g) if r.0 - g.1 <= 5.1 => g.1 = r.0,
            _ => gaps.push((r.0, r.0)),
        }
    }
    gaps.retain(|g| g.1 - g.0 >= 15.);
    eprintln!(
        "{} stretches of 20 m or more with no matching way: {}",
        gaps.len(),
        gaps.iter().map(|g| format!("{:.0}-{:.0}", g.0, g.1)).collect::<Vec<_>>().join(", ")
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(id: i64, line: Vec<[f64; 2]>) -> Highway {
        Highway {
            id,
            line,
            class: "tertiary".into(),
            width: None,
            surface: None,
            tracktype: None,
            bridge: false,
            tunnel: false,
            layer: 0,
            service: None,
            access: None,
        }
    }

    fn strip(s: f64, edges: Option<(f64, f64)>) -> Strip {
        Strip { s, edges }
    }

    #[test]
    fn a_junction_gives_one_stub_a_crossing_two_and_a_parallel_way_none() {
        let line = Line::new((0..=100).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.; 101]);
        let tee = way(1, vec![[50., 0.], [50., 60.]]);
        let cross = way(2, vec![[20., -60.], [20., 60.]]);
        let parallel = way(3, vec![[0., 6.], [100., 6.]]);
        let found = stubs(&line, &[tee, cross, parallel]);
        assert_eq!(found.len(), 3, "{found:?}");
        let tee = found.iter().find(|s| s.way == 0).unwrap();
        assert_eq!((tee.side, (tee.s - 50.).abs() < 1.5), (1., true));
        assert!(tee.points.len() >= 45 && tee.points.last().unwrap()[1] > 40.);
        let sides: Vec<f64> = found.iter().filter(|s| s.way == 1).map(|s| s.side).collect();
        assert!(sides.contains(&1.) && sides.contains(&-1.));
        assert!(found.iter().all(|s| s.way != 2), "a way along the line is no side road");
    }

    #[test]
    fn a_lane_that_goes_on_as_a_track_on_the_other_side_crosses_the_road_and_a_lone_one_does_not() {
        // East along y = 0; a lane off to the south at x = 100 with a gravel track going on north, another at x = 200 alone.
        let line = Line::new((0..=300).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.; 301]);
        let track =
            Highway { class: "track".into(), surface: Some("gravel".into()), ..way(3, vec![[100., 0.], [100., 40.]]) };
        let ways = [way(1, vec![[100., 0.], [100., -60.]]), way(2, vec![[200., 0.], [200., -60.]]), track];
        let found = stubs(&line, &ways);
        let at = |x: f64| found.iter().find(|s| (s.s - x).abs() < 2.).unwrap_or_else(|| panic!("{found:?}"));
        let far = at(100.).crosses.expect("a crossing");
        assert!((far[0] - 100.).abs() < 0.5 && (far[1] - CROSS).abs() < 1.5, "{far:?}");
        assert!(at(200.).crosses.is_none());
    }

    #[test]
    fn a_road_the_line_follows_and_turns_off_goes_on_as_a_side_road() {
        // East for 100 m on the way, then left up a lane: the way goes straight on for another 100 m.
        let points: Vec<[f64; 3]> =
            (0..=100).map(|i| [f64::from(i), 0., 0.]).chain((1..=100).map(|i| [100., f64::from(i), 0.])).collect();
        let line = Line::new(points, vec![4.; 201]);
        let found = stubs(&line, &[way(1, vec![[0., 0.], [200., 0.]])]);
        assert_eq!(found.len(), 1, "{found:?}");
        let on = &found[0];
        assert!((on.s - 100.).abs() < 4. && on.side == -1., "{} {}", on.s, on.side);
        assert!(on.points.last().unwrap()[0] > 190.);
    }

    #[test]
    fn roads_crossing_a_side_road_branch_off_it_both_ways_and_a_paved_driveway_is_a_short_drawn_only_road() {
        let line = Line::new((0..=100).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.; 101]);
        let tee = way(1, vec![[50., 0.], [50., 100.]]);
        let cross = way(2, vec![[-20., 40.], [120., 40.]]);
        let mut drive = way(3, vec![[20., 0.], [20., 50.]]);
        drive.class = "service".into();
        drive.service = Some("driveway".into());
        let ways = [tee, cross, drive];
        assert!(!paved_drive(&ways[2]), "an untagged drive is gravel");
        let mut ways = ways;
        ways[2].surface = Some("asphalt".into());
        let found = stubs(&line, &ways);
        let roads = side_roads(&line, &ways, &found, &|_, _| 2., None);
        let branches: Vec<_> = roads.iter().filter(|r| r.branch).collect();
        assert_eq!(branches.len(), 2, "{roads:?}");
        assert!(branches.iter().all(|r| r.solid == 0 && r.way == 2));
        assert!(roads.iter().find(|r| r.way == 1).is_some_and(|r| r.solid > 0));
        let drive = roads.iter().find(|r| r.way == 3).expect("the driveway");
        assert!(
            drive.solid == 0
                && drive.points.len() <= DRIVE_LENGTH as usize + 1
                && (drive.width - DRIVE_WIDTH).abs() < 1e-9
        );
    }

    #[test]
    fn osm_fills_a_missing_strip_drops_a_far_one_and_holds_the_edge_across_a_mouth() {
        let n = 51;
        let samples: Vec<Sample> = (0..n)
            .map(|i| Sample {
                s: i as f64 * 2.,
                at: [i as f64 * 2., 0.],
                tangent: [1., 0.],
                way: Some(0),
                offset: Some(0.5),
            })
            .collect();
        let ways = [way(1, vec![[0., 0.5], [100., 0.5]])];
        let mut strips: Vec<Strip> = (0..n).map(|i| strip(i as f64 * 2., Some((-2., 3.)))).collect();
        strips[10].edges = None;
        strips[20].edges = Some((3., 8.)); // middle 5.5, 5 m from OSM
        let (out, done) = assist(&strips, &samples, &ways, &[]);
        assert_eq!((done.rejected, done.filled), (1, 2));
        let (lo, hi) = out[10].edges.unwrap();
        assert!(((lo + hi) / 2. - 0.5).abs() < 1e-9 && (hi - lo - 5.).abs() < 1e-9, "{lo} {hi}");
        // A side road on the left at s = 60 and a yard spilling the edge to 7 m over s 56..64.
        let mut spill = strips.clone();
        for st in spill.iter_mut().filter(|s| (56. ..=64.).contains(&s.s)) {
            st.edges = Some((-2., 7.));
        }
        let stub =
            Stub { drive: false, s: 60., side: 1., way: 0, points: vec![[60., 0.]; 20], follows: None, crosses: None };
        let (out, done) = assist(&spill, &samples, &ways, &[stub]);
        assert!(done.clamped >= 4);
        for st in out.iter().filter(|s| (56. ..=64.).contains(&s.s)) {
            assert!(st.edges.unwrap().1 <= 3.4 + 1e-9, "{:?}", st);
        }
    }

    #[test]
    fn driveways_and_closed_ways_are_no_side_roads() {
        let mut h = way(1, vec![[0., 0.], [10., 0.]]);
        assert!(drivable(&h));
        h.service = Some("driveway".into());
        assert!(!drivable(&h));
        h.service = None;
        h.access = Some("private".into());
        assert!(drivable(&h), "a private road is drawn like any other");
        h.class = "service".into();
        assert!(!drivable(&h), "an untagged private service way is a yard's own");
        h.access = Some("destination".into());
        h.class = "track".into();
        assert!(!drivable(&h), "a track needs a paved surface");
        h.surface = Some("asphalt".into());
        assert!(drivable(&h));
    }

    #[test]
    fn an_offset_way_gives_a_signed_offset_and_a_crossing_way_is_not_matched() {
        let line = Line::new((0..=100).map(|i| [f64::from(i), 0., 0.]).collect(), vec![4.; 101]);
        let ways = [way(1, vec![[0., 2.], [100., 2.]]), way(2, vec![[50., -20.], [50., 20.]])];
        let samples = along(&line, &ways, 5.);
        assert!(samples.iter().all(|s| s.way == Some(0)));
        assert!(samples.iter().all(|s| (s.offset.unwrap() - 2.).abs() < 1e-9), "left of travel is positive");
        let below = [way(1, vec![[0., -3.], [100., -3.]])];
        assert!(along(&line, &below, 5.).iter().all(|s| (s.offset.unwrap() + 3.).abs() < 1e-9));
    }
}
