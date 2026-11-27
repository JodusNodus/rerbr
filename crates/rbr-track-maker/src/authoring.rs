//! One distance for authoring: the driveline's `s` of the full stage (`driveline.ini`, its third column from the right). The
//! route polyline's metres (`--route`, the file's line smoothed every metre) fall short of it, by up to about 37 m
//! late in Chevron, because the fitted line the stage is built on cuts the bends. The hand lists (`--fences`, `--guardrails`,
//! `--gutters`, `--props`, `--road-look`) are read by the full build as the arc of that fitted line from the start of its cut,
//! not as route metres: that arc is the driveline's `s` plus [`list_offset`] (10 m for Chevron's `--from 0.06`: the driveline
//! begins 10 m into the cut), up to ~37 m off the route polyline's metres late in the stage. A piece build reads them the same
//! way once given `--full-stage DIR` (the piece's first point is projected on the full stage's driveline: `s_offset`).
//!
//! `rbr-track-maker where` converts: a driveline `s` to the map position and heading (and a lateral offset), route metres to `s`
//! and back.
use crate::locate::read_driveline;
use std::path::{Path, PathBuf};

/// A stage's driveline in map metres, with the full-stage distance of its first point (`tm-build.json` `s_offset`, 0 for a
/// full stage).
pub struct Driveline {
    rows: Vec<[f64; 7]>,
    origin: [f64; 2],
    /// Full-stage `s` of this driveline's `s` 0.
    pub offset: f64,
    /// Metres the hand lists' distances run ahead of `s` in this stage's own build (see [`list_offset`]).
    pub list_offset: f64,
}

/// The offset between a full build's driveline `s` and the distance its hand lists are read in. The lists are read as the arc
/// of the fitted line cut at `max(from - 60, 0)`, and the stage's driveline starts `max(start - 50, 0)` m after that cut's
/// start (`rbr_btb_writer::assembly::Course`: 50 m before the start line), `start` being `from - cut`: for `--from 0.06` the
/// cut starts at 0, the start line is 60 m on and the driveline begins at 10 m, so a list value is `s + 10`. Read from the
/// `source` text of `tm-build.json` (`... km 0.06-13.55; ...`); 0 when it does not say.
pub fn list_offset(build: &serde_json::Value) -> f64 {
    let from = build["source"]
        .as_str()
        .and_then(|t| t.split(" km ").nth(1))
        .and_then(|t| t.split('-').next())
        .and_then(|t| t.parse::<f64>().ok());
    from.map_or(0., |km| {
        let from = km * 1000.;
        let cut = (from - 60.).max(0.);
        (from - cut - 50.).max(0.)
    })
}

/// A point of the driveline: map position, height, compass heading in degrees and the full-stage `s`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub e: f64,
    pub n: f64,
    pub z: f64,
    pub heading: f64,
    pub s: f64,
}

impl Driveline {
    pub fn load(stage: &Path) -> Result<Driveline, String> {
        let build: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(stage.join("tm-build.json")).map_err(|e| format!("tm-build.json: {e}"))?,
        )
        .map_err(|e| format!("tm-build.json: {e}"))?;
        let origin = [
            build["origin"][0].as_f64().ok_or("tm-build.json: no origin")?,
            build["origin"][1].as_f64().ok_or("tm-build.json: no origin")?,
        ];
        let rows = read_driveline(
            &std::fs::read_to_string(stage.join("driveline.ini")).map_err(|e| format!("driveline.ini: {e}"))?,
        );
        if rows.len() < 2 {
            return Err("driveline.ini: no points".into());
        }
        Ok(Driveline {
            rows,
            origin,
            offset: build["s_offset"].as_f64().unwrap_or(0.),
            list_offset: list_offset(&build),
        })
    }

    /// From rows already read (tests).
    pub fn new(rows: Vec<[f64; 7]>, origin: [f64; 2], offset: f64) -> Driveline {
        Driveline { rows, origin, offset, list_offset: 0. }
    }

    /// The full-stage `s` range this driveline covers.
    pub fn range(&self) -> [f64; 2] {
        [self.rows[0][6] + self.offset, self.rows[self.rows.len() - 1][6] + self.offset]
    }

    fn lerp(&self, local: f64, col: usize) -> f64 {
        let i = self.rows.partition_point(|r| r[6] < local).clamp(1, self.rows.len() - 1);
        let (a, b) = (&self.rows[i - 1], &self.rows[i]);
        let t = if b[6] > a[6] { ((local - a[6]) / (b[6] - a[6])).clamp(0., 1.) } else { 0. };
        a[col] + (b[col] - a[col]) * t
    }

    /// The pose at full-stage distance `s` (clamped to the stage); the heading is that of the line over +-2.5 m.
    pub fn pose(&self, s: f64) -> Pose {
        let local = (s - self.offset).clamp(self.rows[0][6], self.rows[self.rows.len() - 1][6]);
        let at = |l: f64, c: usize| self.lerp(l, c);
        let (dx, dy) = (at(local + 2.5, 0) - at(local - 2.5, 0), at(local + 2.5, 1) - at(local - 2.5, 1));
        Pose {
            e: self.origin[0] + at(local, 0),
            n: self.origin[1] + at(local, 1),
            z: at(local, 2),
            heading: dx.atan2(dy).to_degrees().rem_euclid(360.),
            s: local + self.offset,
        }
    }

    /// The camera at full-stage distance `s` (the compare sheets' pose: `locate::camera_at`).
    pub fn camera(&self, s: f64, yaw_offset: f64, lens: &crate::locate::Lens) -> crate::locate::Camera {
        let local = (s - self.offset).clamp(self.rows[0][6], self.rows[self.rows.len() - 1][6]);
        crate::locate::camera_at(self.origin, &self.rows, local, yaw_offset, lens)
    }

    /// The driveline's points as `(e, n, z)`, for guessing the ground under a point.
    pub fn points(&self) -> impl Iterator<Item = [f64; 3]> + '_ {
        self.rows.iter().map(|r| [self.origin[0] + r[0], self.origin[1] + r[1], r[2]])
    }

    /// The pose `lateral` m to the right of the driveline (left when negative) at `s`; the height is the driveline's.
    pub fn pose_at(&self, s: f64, lateral: f64) -> Pose {
        let p = self.pose(s);
        let h = p.heading.to_radians();
        Pose { e: p.e + h.cos() * lateral, n: p.n - h.sin() * lateral, ..p }
    }

    /// The nearest point of the driveline to `(e, n)` among the segments whose full-stage `s` lies in `window`:
    /// `(s, distance)`.
    pub fn project(&self, e: f64, n: f64, window: [f64; 2]) -> Option<(f64, f64)> {
        let (x, y) = (e - self.origin[0], n - self.origin[1]);
        let mut best: Option<(f64, f64)> = None;
        for w in self.rows.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if b[6] + self.offset < window[0] || a[6] + self.offset > window[1] {
                continue;
            }
            let (d, q) = ([b[0] - a[0], b[1] - a[1]], [x - a[0], y - a[1]]);
            let l2 = d[0] * d[0] + d[1] * d[1];
            let t = if l2 > 0. { ((q[0] * d[0] + q[1] * d[1]) / l2).clamp(0., 1.) } else { 0. };
            let dist = (q[0] - t * d[0]).hypot(q[1] - t * d[1]);
            if best.is_none_or(|b| dist < b.1) {
                best = Some((a[6] + (b[6] - a[6]) * t + self.offset, dist));
            }
        }
        best
    }
}

/// The route polyline: points every metre or so with their arc length (route metres).
pub struct Route {
    pub points: Vec<[f64; 2]>,
    pub at: Vec<f64>,
}

impl Route {
    pub fn new(points: Vec<[f64; 2]>) -> Route {
        let mut at = vec![0.];
        for w in points.windows(2) {
            at.push(at[at.len() - 1] + (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]));
        }
        Route { points, at }
    }

    pub fn length(&self) -> f64 {
        self.at.last().copied().unwrap_or(0.)
    }

    /// The point at route metre `m` (clamped).
    pub fn point(&self, m: f64) -> [f64; 2] {
        let i = self.at.partition_point(|&a| a < m).clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let t = if self.at[i] > self.at[i - 1] {
            ((m - self.at[i - 1]) / (self.at[i] - self.at[i - 1])).clamp(0., 1.)
        } else {
            0.
        };
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }

    /// The route metre nearest `(e, n)` among those in `window`.
    pub fn project(&self, e: f64, n: f64, window: [f64; 2]) -> Option<f64> {
        let mut best: Option<(f64, f64)> = None;
        for (k, w) in self.points.windows(2).enumerate() {
            if self.at[k + 1] < window[0] || self.at[k] > window[1] {
                continue;
            }
            let (d, q) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [e - w[0][0], n - w[0][1]]);
            let l2 = d[0] * d[0] + d[1] * d[1];
            let t = if l2 > 0. { ((q[0] * d[0] + q[1] * d[1]) / l2).clamp(0., 1.) } else { 0. };
            let dist = (q[0] - t * d[0]).hypot(q[1] - t * d[1]);
            if best.is_none_or(|b| dist < b.1) {
                best = Some((self.at[k] + (self.at[k + 1] - self.at[k]) * t, dist));
            }
        }
        best.map(|b| b.0)
    }
}

/// The route polyline's metres fall short of the driveline's `s` (the fitted line wanders, so it is longer: 21 m at 6.8 km,
/// 30 m at 13.4 km), never ahead of it by much: a route metre is searched from `s - AHEAD` to `s + BEHIND`.
const AHEAD: f64 = 80.;
const BEHIND: f64 = 30.;

/// The route metre of the driveline point at full-stage `s`.
pub fn route_of(line: &Driveline, route: &Route, s: f64) -> Option<f64> {
    let p = line.pose(s);
    route.project(p.e, p.n, [s - AHEAD, s + BEHIND])
}

/// The full-stage `s` of route metre `m`.
pub fn s_of(line: &Driveline, route: &Route, m: f64) -> Option<f64> {
    let p = route.point(m);
    line.project(p[0], p[1], [m - BEHIND, m + AHEAD]).map(|r| r.0)
}

/// Reads the route file's polyline (the build's: cleaned and smoothed, every metre).
pub fn read_route(path: &Path) -> Result<Route, String> {
    crate::cli::route_polyline(path).map(Route::new)
}

/// The drawn buildings of `set` as objects for the labels: id (OSM way, or a negative id for LiDAR-only and added ones), ring,
/// and the lowest and highest drawn height over each footprint.
pub fn building_objects(footprints: &[crate::osm::Footprint], set: &crate::buildings::Set) -> Vec<serde_json::Value> {
    footprints
        .iter()
        .filter(|f| set.footprints.contains(&f.ring))
        .map(|f| {
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for t in &set.drawn {
                let c = [0, 1].map(|k| (t.pos[0][k] + t.pos[1][k] + t.pos[2][k]) / 3.);
                if crate::yards::inside(&f.ring, c) || f.ring.iter().any(|p| (p[0] - c[0]).hypot(p[1] - c[1]) < 0.3) {
                    for p in t.pos {
                        lo = lo.min(p[2]);
                        hi = hi.max(p[2]);
                    }
                }
            }
            serde_json::json!({"id": f.id, "lidar": f.from_lidar, "class": f.class, "ring": f.ring,
                "z0": (lo < hi).then_some(lo), "z1": (lo < hi).then_some(hi)})
        })
        .collect()
}

/// Writes the generated objects the labels name (`--objects FILE`): the buildings and the trees and shrubs as placed.
pub fn write_objects(
    file: &Path,
    buildings: Vec<serde_json::Value>,
    trees: &[crate::trees::TreePlacement],
) -> Result<(), String> {
    let trees: Vec<_> = trees
        .iter()
        .map(|t| {
            let kind = match t.kind {
                crate::trees::Kind::Conifer => "conifer",
                crate::trees::Kind::Broadleaf => "broadleaf",
                crate::trees::Kind::Shrub => "shrub",
            };
            serde_json::json!([t.e, t.n, t.ground_z, t.height, t.crown_radius, kind])
        })
        .collect();
    let doc = serde_json::json!({"version": 1, "buildings": buildings, "trees_columns": ["e", "n", "z", "height", "crown", "kind"], "trees": trees});
    std::fs::write(file, serde_json::to_string(&doc).expect("json")).map_err(|e| format!("{}: {e}", file.display()))
}

pub const HELP: &str = "rbr-track-maker where --stage DIR [--route ROUTE.geojson] (--s M | --route-m M) [--lateral L] [--json]
    rbr-track-maker where --stage DIR --route ROUTE.geojson --alignment IN.json --out OUT.json [--shift M]

--s is the driveline's s of the FULL stage (a piece build's tm-build.json s_offset is added, so the same number names the same
place in a piece and in the full stage). Prints the map e, n, z (the driveline's height) and compass heading there, 'lateral'
metres to the right (negative: left); with --route also the route polyline's metre at that point. --route-m M gives the s of
route metre M (the route polyline is the file's line, cleaned and smoothed as the build does). The second form rewrites an
alignment.json's map (video second to route metres) as driveline s minus --shift (the piece's s_offset when the sheets are
made on a piece). The route polyline's metres fall short of s, by about 21 m at 6.8 km and 30 m at 13.4 km.";

pub fn command(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let mut args = args.into_iter();
    let (mut stage, mut route, mut alignment, mut out) =
        (None::<PathBuf>, None::<PathBuf>, None::<PathBuf>, None::<PathBuf>);
    let (mut s, mut m, mut lateral, mut shift, mut json) = (None::<f64>, None::<f64>, 0., 0., false);
    let num = |v: Option<String>, what: &str| -> Result<f64, String> {
        v.ok_or(format!("{what} needs a value"))?.parse::<f64>().map_err(|e| format!("{what}: {e}"))
    };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            "--stage" => stage = args.next().map(PathBuf::from),
            "--route" => route = args.next().map(PathBuf::from),
            "--alignment" => alignment = args.next().map(PathBuf::from),
            "--out" => out = args.next().map(PathBuf::from),
            "--s" => s = Some(num(args.next(), "--s")?),
            "--route-m" => m = Some(num(args.next(), "--route-m")?),
            "--lateral" => lateral = num(args.next(), "--lateral")?,
            "--shift" => shift = num(args.next(), "--shift")?,
            "--json" => json = true,
            other => return Err(format!("where: unknown argument {other}; see where --help")),
        }
    }
    let stage = stage.ok_or("where: --stage DIR")?;
    let line = Driveline::load(&stage)?;
    let route = route.as_deref().map(read_route).transpose()?;
    if let Some(input) = alignment {
        let (route, out) =
            (route.ok_or("where: --alignment needs --route")?, out.ok_or("where: --alignment needs --out")?);
        let mut doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&input).map_err(|e| format!("{}: {e}", input.display()))?)
                .map_err(|e| format!("{}: {e}", input.display()))?;
        let range = line.range();
        let (mut converted, mut outside) = (Vec::new(), 0);
        for r in doc["map"].as_array().ok_or("alignment: no map")? {
            let (t, d) = (r[0].as_f64().ok_or("alignment: bad row")?, r[1].as_f64().ok_or("alignment: bad row")?);
            // Entries past the stage's ends keep their route metres as an s that is out of range anyway.
            let s = s_of(&line, &route, d).unwrap_or_else(|| {
                outside += 1;
                if d < range[0] {
                    range[0] - 1000.
                } else {
                    range[1] + 1000.
                }
            });
            converted.push(serde_json::json!([t, ((s - shift) * 100.).round() / 100.]));
        }
        doc["map"] = converted.into();
        doc["distance"] = "driveline s of the full stage".into();
        std::fs::write(&out, serde_json::to_string(&doc).expect("json"))
            .map_err(|e| format!("{}: {e}", out.display()))?;
        println!(
            "{} rows converted ({outside} outside the stage), shift {shift}",
            doc["map"].as_array().map_or(0, Vec::len)
        );
        return Ok(());
    }
    let s = match (s, m) {
        (Some(s), None) => s,
        (None, Some(m)) => {
            let r = route.as_ref().ok_or("where: --route-m needs --route")?;
            s_of(&line, r, m).ok_or(format!("route metre {m} is outside this stage"))?
        }
        _ => return Err("where: exactly one of --s, --route-m".into()),
    };
    let range = line.range();
    if s < range[0] - 1e-6 || s > range[1] + 1e-6 {
        return Err(format!("where: s {s:.1} is outside this stage ({:.1} to {:.1})", range[0], range[1]));
    }
    let p = line.pose_at(s, lateral);
    let route_m = route.as_ref().and_then(|r| route_of(&line, r, s));
    if json {
        let v = serde_json::json!({"s": s, "list_m": s + line.list_offset, "route_m": route_m, "lateral": lateral, "e": p.e, "n": p.n, "z": p.z, "heading": p.heading});
        println!("{}", serde_json::to_string_pretty(&v).expect("json"));
    } else {
        println!(
            "s {s:.2} (hand lists {:.2}){} lateral {lateral:+.2} -> e {:.2} n {:.2} z {:.2} heading {:.1}",
            s + line.list_offset,
            route_m.map_or(String::new(), |m| format!(" (route {m:.2})")),
            p.e,
            p.n,
            p.z,
            p.heading
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A driveline that runs north then bends east, 2.5 m rows, origin (1000, 2000), full-stage offset 100.
    fn line() -> Driveline {
        let mut rows = Vec::new();
        for i in 0..=40 {
            let s = f64::from(i) * 2.5;
            let (x, y) = if s <= 50. { (0., s) } else { (s - 50., 50.) };
            let (dx, dy) = if s <= 50. { (0., 1.) } else { (1., 0.) };
            rows.push([x, y, 5. + s * 0.01, dx, dy, 0., s]);
        }
        Driveline::new(rows, [1000., 2000.], 100.)
    }

    #[test]
    fn s_maps_to_the_position_heading_and_lateral_offset() {
        let l = line();
        let p = l.pose(120.);
        assert_eq!((p.e, p.n, p.heading, p.s), (1000., 2020., 0., 120.));
        assert!((p.z - 5.2).abs() < 1e-9);
        // Right of north-bound travel is east; right of east-bound travel is south.
        let r = l.pose_at(120., 3.);
        assert!((r.e - 1003.).abs() < 1e-9 && (r.n - 2020.).abs() < 1e-9);
        let q = l.pose_at(180., 2.);
        assert!((q.heading - 90.).abs() < 1e-9 && (q.e - 1030.).abs() < 1e-9 && (q.n - 2048.).abs() < 1e-9);
        assert_eq!(l.range(), [100., 200.]);
    }

    #[test]
    fn the_lists_run_ahead_of_s_by_the_driveline_lead_in_of_the_full_build() {
        let b = |t: &str| serde_json::json!({"source": t});
        // --from 0.06: the cut starts at 0, the start line is 60 m on and the driveline begins 50 m before it, at 10.
        assert_eq!(list_offset(&b("/r.geojson km 0.06-13.55; terrain x")), 10.);
        // A piece from 6.5 km cuts at 6440, its start line at 60 and the driveline at 10 too.
        assert_eq!(list_offset(&b("/r.geojson km 6.5-7.4; terrain x")), 10.);
        // From 0.03 the cut starts at 0 and the start line at 30: the driveline begins at the cut.
        assert_eq!(list_offset(&b("/r.geojson km 0.03-5; terrain x")), 0.);
        assert_eq!(list_offset(&serde_json::json!({})), 0.);
    }

    #[test]
    fn a_point_projects_back_to_its_s_inside_the_window_only() {
        let l = line();
        let (s, d) = l.project(1002., 2030., [100., 200.]).unwrap();
        assert!((s - 130.).abs() < 1e-9 && (d - 2.).abs() < 1e-9);
        assert!(
            l.project(1002., 2030., [160., 200.]).is_none() || l.project(1002., 2030., [160., 200.]).unwrap().1 > 2.
        );
    }

    #[test]
    fn route_metres_and_s_convert_both_ways() {
        // The same ground as the driveline: route metre = s, found within the windows.
        let l = Driveline::new(line().rows, [1000., 2000.], 0.);
        let pts: Vec<[f64; 2]> = (0..=100)
            .map(|i| {
                let m = f64::from(i);
                let s = m;
                let (x, y) = if s <= 50. { (0., s) } else { (s - 50., 50.) };
                [1000. + x, 2000. + y]
            })
            .collect();
        let route = Route::new(pts);
        // Route points are not 1 m apart in the plan, so metres here are the polyline's own arc.
        let s = 50.;
        let m = route_of(&l, &route, s).unwrap();
        // The route's metre at the bend is 50.
        assert!((m - 50.).abs() < 0.1, "{m}");
        let back = s_of(&l, &route, m).unwrap();
        assert!((back - s).abs() < 0.05, "{back}");
    }
}
