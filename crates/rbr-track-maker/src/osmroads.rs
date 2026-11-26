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
    let count = (length / step).floor() as usize;
    let mut last: Option<usize> = None;
    (0..=count)
        .map(|k| {
            let s = k as f64 * step;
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

/// The paved strip's middle (raw, left of travel positive) nearest arc length `s`.
pub fn paved_middle(strips: &[Strip], s: f64) -> Option<f64> {
    let i = strips.partition_point(|t| t.s < s).min(strips.len().saturating_sub(1));
    strips.get(i).and_then(|t| t.edges).map(|e| (e.0 + e.1) / 2.)
}

pub fn quantile(values: &[f64], q: f64) -> f64 {
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    v.get(((v.len().max(1) - 1) as f64 * q).round() as usize).copied().unwrap_or(f64::NAN)
}

/// Whether a way is a road a car drives (the classes whose side roads are drawn): a track only with a paved surface.
pub fn drivable(h: &Highway) -> bool {
    match h.class.as_str() {
        "motorway" | "trunk" | "primary" | "secondary" | "tertiary" | "unclassified" | "residential"
        | "living_street" | "service" => true,
        "primary_link" | "secondary_link" | "tertiary_link" => true,
        "track" => matches!(h.surface.as_deref(), Some("asphalt" | "paved" | "concrete" | "concrete:plates")),
        _ => false,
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
        if len - n as f64 > 1e-6 && len - n as f64 > 0.01 {
            out.push(w[1]);
        }
    }
    out
}

/// A side road where it meets the stage road: the way's centre line leaving the stage line at arc length `s`, on `side`
/// (left of travel +1, right -1), every metre from the foot of the junction outwards.
#[derive(Clone, Debug)]
pub struct Stub {
    pub s: f64,
    pub side: f64,
    pub way: usize,
    pub points: Vec<[f64; 2]>,
}

/// A way within this far of the line at its nearest sample touches it, metres.
const TOUCH: f64 = 7.;
/// Stubs run this far from the junction's foot, metres, and are at least [`SHORTEST`] long.
pub const STUB_LENGTH: f64 = 45.;
const SHORTEST: f64 = 15.;
/// A way meeting the line at under this angle runs along it, degrees.
const ALONG: f64 = 30.;

/// The side roads of `ways` that meet `line` (the fitted stage line): where a drivable way comes within [`TOUCH`] of it at
/// more than [`ALONG`] degrees and is not a way the line follows there (`followed`: the line's samples every 2 m).
pub fn stubs(line: &Line, ways: &[Highway], followed: &[Sample]) -> Vec<Stub> {
    let mut out = Vec::new();
    for (i, w) in ways.iter().enumerate() {
        if !drivable(w) {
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
            let k0 = (k..end).min_by(|&a, &b| near[a].1.total_cmp(&near[b].1)).unwrap();
            k = end;
            let s = near[k0].0;
            // The line follows this way near the junction: the road itself, not a side road.
            let band = followed.iter().filter(|f| (f.s - s).abs() <= 12.);
            if band.into_iter().any(|f| f.way == Some(i)) {
                continue;
            }
            let (p, t) = line.sample(s);
            let tangent = [t[0] / t[0].hypot(t[1]).max(1e-9), t[1] / t[0].hypot(t[1]).max(1e-9)];
            for dir in [1isize, -1] {
                let at = |n: isize| k0.checked_add_signed(dir * n).filter(|&j| j < pts.len());
                let (Some(a), Some(b)) = (at(0), at(12)) else { continue };
                let d = [pts[b][0] - pts[a][0], pts[b][1] - pts[a][1]];
                let cos = ((d[0] * tangent[0] + d[1] * tangent[1]) / d[0].hypot(d[1]).max(1e-9)).abs().min(1.);
                let away = near[b].1 - near[a].1;
                if away < 5. || cos.acos().to_degrees() <= ALONG {
                    continue;
                }
                // Out from the foot while it keeps leaving the line.
                let mut points = vec![pts[a]];
                let mut far = near[a].1;
                for n in 1..=STUB_LENGTH as isize {
                    let Some(j) = at(n) else { break };
                    if near[j].1 + 1. < far {
                        break;
                    }
                    far = far.max(near[j].1);
                    points.push(pts[j]);
                }
                if (points.len() as f64) < SHORTEST {
                    continue;
                }
                let side = tangent[0] * (pts[b][1] - p[1]) - tangent[1] * (pts[b][0] - p[0]);
                out.push(Stub { s, side: if side >= 0. { 1. } else { -1. }, way: i, points });
            }
        }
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
            let mut near: Vec<f64> = raw[i.saturating_sub(2)..=(i + 2).min(n - 1)].iter().flatten().copied().collect();
            (near.len() >= 3).then(|| quantile(&mut near, 0.5))
        })
        .collect();
    let mut widths: Vec<f64> = strips.iter().filter_map(|s| s.edges.map(|e| e.1 - e.0)).collect();
    let usual = if widths.is_empty() { 5. } else { quantile(&mut widths, 0.5) };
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
                done.clamped += 1;
            }
        }
    }
    (out, done)
}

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
        let strip = strips.get(strips.partition_point(|t| t.s < f.s).min(strips.len() - 1));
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

    let matched = |f: &dyn Fn(&(f64, Option<f64>, Option<f64>, Option<f64>)) -> Option<f64>| -> Vec<f64> {
        rows.iter().filter_map(|r| f(r)).collect()
    };
    eprintln!("{} stations every 5 m, {} OSM highway ways near", rows.len(), ways.len());
    let share = |v: &[f64]| 100. * v.len() as f64 / rows.len().max(1) as f64;
    let fit_osm = matched(&|r| r.1);
    let raw_osm = matched(&|r| r.2);
    let paved = matched(&|r| r.3);
    let diff = matched(&|r| r.1.zip(r.3).map(|(o, p)| o - p));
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
    let km = |r: &(f64, Option<f64>, Option<f64>, Option<f64>)| (r.0 / 1000.).floor() as i64;
    let (first, last) = (km(&rows[0]), km(rows.last().unwrap()));
    for k in first..=last {
        let of = |f: &dyn Fn(&(f64, Option<f64>, Option<f64>, Option<f64>)) -> Option<f64>| -> Vec<f64> {
            rows.iter().filter(|r| km(r) == k).filter_map(|r| f(r)).map(f64::abs).collect()
        };
        let total = rows.iter().filter(|r| km(r) == k).count().max(1);
        let (a, b, c) = (of(&|r| r.1), of(&|r| r.3), of(&|r| r.1.zip(r.3).map(|(o, p)| o - p)));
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
            if let Some(m) =
                strips.get(strips.partition_point(|t| t.s < f.s).min(strips.len() - 1)).and_then(|t| t.edges)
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
            if let Some(m) =
                strips.get(strips.partition_point(|t| t.s < f.s).min(strips.len() - 1)).and_then(|t| t.edges)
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
    let found = stubs(fitted, ways, &along(fitted, ways, 2.));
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
            bridge: false,
            tunnel: false,
            layer: 0,
        }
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
