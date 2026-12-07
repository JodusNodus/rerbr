//! One distance for authoring: the driveline's `s` of the full stage (`driveline.ini`, its third column from the right). The
//! route polyline's metres (`--route`, the file's line smoothed every metre) run ahead of it, by up to 88 m late in
//! Spa 2026 Chevron (the route's extension and its wiggles against the fitted line the stage is built on).
//!
//! The hand lists (`--fences`, `--guardrails`, `--gutters`, `--props`, `--road-look`) are route metres (read off the
//! video); the build converts them to arcs of the fitted line (`cli::route_to_arc`), so a piece build converts them on
//! its own line and needs `--full-stage DIR` only for the full-stage `s` of its sheets and labels (`s_offset`).
//!
//! `rbr-track-maker where` converts: a driveline `s` to the map position and heading (and a lateral offset), route metres to `s`
//! and back, and prints the route metre the hand lists use.
use crate::locate::read_driveline;
use std::path::{Path, PathBuf};

/// A stage's driveline in map metres, with the full-stage distance of its first point (`tm-build.json` `s_offset`, 0 for a
/// full stage).
pub struct Driveline {
    rows: Vec<[f64; 7]>,
    origin: [f64; 2],
    /// Full-stage `s` of this driveline's `s` 0.
    pub offset: f64,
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

/// A built stage's `tm-build.json`, its `origin` and the rows of its `driveline.ini`.
type StageFiles = (serde_json::Value, [f64; 2], Vec<[f64; 7]>);

pub(crate) fn read_stage(stage: &Path) -> Result<StageFiles, String> {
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
    Ok((build, origin, rows))
}

impl Driveline {
    pub fn load(stage: &Path) -> Result<Driveline, String> {
        let (build, origin, rows) = read_stage(stage)?;
        Ok(Driveline { rows, origin, offset: build["s_offset"].as_f64().unwrap_or(0.) })
    }

    /// From rows already read (tests).
    pub fn new(rows: Vec<[f64; 7]>, origin: [f64; 2], offset: f64) -> Driveline {
        Driveline { rows, origin, offset }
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

    /// The route metre nearest `(e, n)` among those in `window`: `(metre, distance)`.
    pub fn project(&self, e: f64, n: f64, window: [f64; 2]) -> Option<(f64, f64)> {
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
        best
    }
}

/// Both conversions take the nearest point over the whole line, as the build places the hand lists
/// (`cli::route_to_arc`). A window about `s` clamped at its edge where route metres ran more than 30 m ahead of `s`
/// (Chevron 8-14.4 km: 50-88 m), up to 56 m off the route, and folded at hairpins (13.3, 13.5, 14.25 km). Over the whole line
/// both directions are monotonic on Chevron and Theux (1 m steps).
const WHOLE: [f64; 2] = [f64::MIN, f64::MAX];

/// A point further than this from the other line lies past its ends (a piece's driveline, the route's): no metre. The two
/// lines lie at most 14 m apart on Chevron and Theux.
const REACH: f64 = 30.;

/// The route metre of the driveline point at full-stage `s`.
pub fn route_of(line: &Driveline, route: &Route, s: f64) -> Option<f64> {
    let p = line.pose(s);
    route.project(p.e, p.n, WHOLE).filter(|r| r.1 <= REACH).map(|r| r.0)
}

/// The full-stage `s` of route metre `m`.
pub fn s_of(line: &Driveline, route: &Route, m: f64) -> Option<f64> {
    let p = route.point(m);
    line.project(p[0], p[1], WHOLE).filter(|r| r.1 <= REACH).map(|r| r.0)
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
///
/// The full dump the stage editor's map and its agents read: everything the build placed, after every filter, edit and
/// clearing, each with its map position. `buildings`, `trees_columns` and `trees` keep the shape `labels` and `locate --what`
/// read (a tree row is `[e, n, z, height, crown, kind, source, cover, fill]`; `source` is `lidar`, `understorey`, `hedge`,
/// `added`, `cover` or `scatter`; `cover` the ground-cover kind or `""`, `fill` the canopy fill); the rest is new. Without `--objects`
/// the build writes nothing and stays byte-identical; with it the collision and the driveline are identical (the dump only
/// reads what is placed).
#[derive(Default)]
pub struct Dump {
    /// [`building_objects`] rows (id, lidar, class, ring, z0, z1).
    pub buildings: Vec<serde_json::Value>,
    /// Extended tree rows (see above).
    pub trees: Vec<serde_json::Value>,
    /// Drawn OSM and PICC barrier ways: `{id, kind, line, height}`.
    pub barriers: Vec<serde_json::Value>,
    /// Hand-listed guard rails, cut by the edits' discs: `{from, to, side, yellow, line}`.
    pub rails: Vec<serde_json::Value>,
    /// Hand-listed pasture fences, cut by the edits' discs: `{from, to, side, posts, line}`.
    pub fences: Vec<serde_json::Value>,
    /// The edits' own fences and walls: `{list, index, line, detail}`.
    pub edit_lines: Vec<serde_json::Value>,
    /// Placed props: `{kind, e, n, yaw, exact, detail}` (yaw the compass heading the front faces).
    pub props: Vec<serde_json::Value>,
    /// Library model props standing in for listed ones: `{id, e, n, yaw, scale}`.
    pub models: Vec<serde_json::Value>,
    /// Lamp heads on poles: `[e, n]`.
    pub lamps: Vec<serde_json::Value>,
    /// Poles: `{e, n, height}`. Pylons: `{e, n, height, axis, base, arms}`. Wires: `[[e, n, z], ...]`.
    pub poles: Vec<serde_json::Value>,
    pub pylons: Vec<serde_json::Value>,
    pub wires: Vec<serde_json::Value>,
    /// Verge tufts: `{model, at, height, width}`. Strips: `{model, at, length, height}` (`at` is `[e, n, z]`).
    pub tufts: Vec<serde_json::Value>,
    pub strips: Vec<serde_json::Value>,
}

/// Centimetres, for the dump's positions (millimetres would only write noise).
fn cm(x: f64) -> f64 {
    (x * 100.).round() / 100.
}

/// A tree row: `[e, n, z, height, crown, kind, source, cover, fill]`.
pub fn tree_row(t: &crate::trees::TreePlacement) -> serde_json::Value {
    let kind = t.kind.name();
    let source = match t.source {
        crate::trees::Source::Lidar => "lidar",
        crate::trees::Source::Understorey => "understorey",
        crate::trees::Source::Hedge => "hedge",
        crate::trees::Source::Added => "added",
        crate::trees::Source::Cover => "cover",
        crate::trees::Source::Scatter => "scatter",
        crate::trees::Source::Solitary => "solitary",
    };
    let cover = match t.cover {
        crate::trees::Cover::None => "",
        crate::trees::Cover::Bracken => "bracken",
        crate::trees::Cover::Bramble => "bramble",
        crate::trees::Cover::Scrub => "scrub",
    };
    serde_json::json!([cm(t.e), cm(t.n), cm(t.ground_z), cm(t.height), cm(t.crown_radius), kind, source, cover, t.fill])
}

/// A drawn barrier way: `{id, kind, line, height}` (`line` the map polyline after the edits' discs cut it).
pub fn barrier_row(id: i64, kind: &str, line: &[[f64; 2]], height: Option<f64>) -> serde_json::Value {
    serde_json::json!({"id": id, "kind": kind,
        "line": line.iter().map(|p| [cm(p[0]), cm(p[1])]).collect::<Vec<_>>(),
        "height": height.map(cm)})
}

/// A hand-listed guard rail after the edits' discs cut it: `{from, to, side, yellow, line}`.
pub fn rail_row(from: f64, to: f64, right: bool, yellow: bool, line: &[[f64; 2]]) -> serde_json::Value {
    serde_json::json!({"from": from, "to": to, "side": if right { "right" } else { "left" }, "yellow": yellow,
        "line": line.iter().map(|p| [cm(p[0]), cm(p[1])]).collect::<Vec<_>>(),
        "detail": if yellow { "yellow" } else { "grey" }})
}

/// A hand-listed pasture fence after the edits' discs cut it: `{from, to, side, posts, line}`.
pub fn fence_row(from: f64, to: f64, right: bool, concrete: bool, line: &[[f64; 2]]) -> serde_json::Value {
    serde_json::json!({"from": from, "to": to, "side": if right { "right" } else { "left" },
        "posts": if concrete { "concrete" } else { "wood" },
        "line": line.iter().map(|p| [cm(p[0]), cm(p[1])]).collect::<Vec<_>>(),
        "detail": if concrete { "concrete posts" } else { "wood posts" }})
}

/// An edits fence or wall: `{list, index, line, detail}`.
pub fn edit_line_row(list: &str, index: usize, line: &[[f64; 2]], detail: &str) -> serde_json::Value {
    serde_json::json!({"list": list, "index": index,
        "line": line.iter().map(|p| [cm(p[0]), cm(p[1])]).collect::<Vec<_>>(), "detail": detail})
}

/// A placed prop: `{kind, e, n, yaw, exact, detail}`.
pub fn prop_row(kind: crate::props::Kind, e: f64, n: f64, yaw: f64, exact: bool) -> serde_json::Value {
    use crate::osm::Furniture;
    use crate::props::{Bales, Kind, Wrap};
    let word = |w: Wrap| match w {
        Wrap::White => "white",
        Wrap::Green => "green",
        Wrap::Black => "black",
        Wrap::Straw => "straw",
    };
    let detail = match kind {
        Kind::Furniture(Furniture::CityLimit) => "village board".to_owned(),
        Kind::Furniture(Furniture::GiveWay) => "give way".to_owned(),
        Kind::Furniture(Furniture::Stop) => "stop".to_owned(),
        Kind::Furniture(Furniture::Bench) => "bench".to_owned(),
        Kind::Furniture(Furniture::Bollard) => "bollard".to_owned(),
        Kind::Furniture(Furniture::PostBox) => "post box".to_owned(),
        Kind::Furniture(Furniture::WasteBasket) => "waste basket".to_owned(),
        Kind::Chevron(right) => if right { "right" } else { "left" }.to_owned(),
        Kind::Sign(s) => format!("{:?}/{:?}/{:?}", s.shape, s.tint, s.symbol).to_lowercase(),
        Kind::Marker => "marker post".to_owned(),
        Kind::LampPost => "lamp post".to_owned(),
        Kind::Logs(len) => format!("{len} m logs"),
        Kind::Bales(Bales { count, pyramid, wrap }) => {
            format!("{} x {} {}", count, if pyramid { "pyramid" } else { "row" }, word(wrap))
        }
        Kind::Rally(item) => format!("{item:?}").to_lowercase(),
    };
    serde_json::json!({"kind": crate::props::name(kind), "e": cm(e), "n": cm(n),
        "yaw": (yaw * 10.).round() / 10., "exact": exact, "detail": detail})
}

/// A library model prop standing in for a listed one: `{id, e, n, yaw, scale}`.
pub fn model_row(id: &str, e: f64, n: f64, yaw: f64, scale: f64) -> serde_json::Value {
    serde_json::json!({"id": id, "e": cm(e), "n": cm(n), "yaw": (yaw * 10.).round() / 10., "scale": scale})
}

/// A pole: `{e, n, height}`.
pub fn pole_row(e: f64, n: f64, height: f64) -> serde_json::Value {
    serde_json::json!({"e": cm(e), "n": cm(n), "height": cm(height)})
}

/// A pylon: `{e, n, height, axis, base, arms}`.
pub fn pylon_row(e: f64, n: f64, height: f64, axis: [f64; 2], base: f64, arms: &[(f64, f64)]) -> serde_json::Value {
    serde_json::json!({"e": cm(e), "n": cm(n), "height": cm(height),
        "axis": [cm(axis[0]), cm(axis[1])], "base": cm(base),
        "arms": arms.iter().map(|&(h, l)| [cm(h), cm(l)]).collect::<Vec<_>>(), "detail": "pylon"})
}

/// A verge tuft or strip: `{model, at, height, width}` (a strip's `width` is its length).
pub fn grass_row(model: &str, at: [f64; 3], height: f64, width: f64) -> serde_json::Value {
    serde_json::json!({"model": model, "at": [cm(at[0]), cm(at[1]), cm(at[2])],
        "height": cm(height), "width": cm(width)})
}

/// A lamp head on a pole: `[e, n]`.
pub fn lamp_row(e: f64, n: f64) -> serde_json::Value {
    serde_json::json!([cm(e), cm(n)])
}

/// The dump as JSON: the old keys first (`labels` and `locate --what` read those), then the new layers.
pub fn dump_json(d: &Dump) -> serde_json::Value {
    serde_json::json!({
        "version": 1,
        "buildings": d.buildings,
        "trees_columns": ["e", "n", "z", "height", "crown", "kind", "source", "cover", "fill"],
        "trees": d.trees,
        "barriers": d.barriers,
        "rails": d.rails,
        "fences": d.fences,
        "edit_lines": d.edit_lines,
        "props": d.props,
        "models": d.models,
        "lamps": d.lamps,
        "poles": d.poles,
        "pylons": d.pylons,
        "wires": d.wires,
        "tufts": d.tufts,
        "strips": d.strips,
    })
}

/// Writes the placement dump `objects` (`authoring::dump_json`) to `file` (`--objects FILE`).
pub fn write_objects(file: &Path, objects: &serde_json::Value) -> Result<(), String> {
    std::fs::write(file, serde_json::to_string(objects).expect("json")).map_err(|e| format!("{}: {e}", file.display()))
}

pub const HELP: &str = "rbr-track-maker where --stage DIR [--route ROUTE.geojson] (--s M | --route-m M) [--lateral L] [--json]
    rbr-track-maker where --stage DIR --route ROUTE.geojson --alignment IN.json --out OUT.json [--shift M]

--s is the driveline's s of the FULL stage (a piece build's tm-build.json s_offset is added, so the same number names the same
place in a piece and in the full stage). Prints the map e, n, z (the driveline's height) and compass heading there, 'lateral'
metres to the right (negative: left); with --route also the route polyline's metre at that point. --route-m M gives the s of
route metre M (the route polyline is the file's line, cleaned and smoothed as the build does). The second form rewrites an
alignment.json's map (video second to route metres) as driveline s minus --shift (the piece's s_offset when the sheets are
made on a piece). Route metres and s convert as the build places the hand lists (the nearest point of the other line).";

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
    // The hand lists are route metres: print that distance, not the old s-plus-lead-in reading.
    if json {
        let v = serde_json::json!({"s": s, "list_m": route_m, "route_m": route_m, "lateral": lateral, "e": p.e, "n": p.n, "z": p.z, "heading": p.heading});
        println!("{}", serde_json::to_string_pretty(&v).expect("json"));
    } else {
        println!(
            "s {s:.2}{} lateral {lateral:+.2} -> e {:.2} n {:.2} z {:.2} heading {:.1}",
            route_m.map_or(String::new(), |m| format!(" (hand lists {m:.2})")),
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
    use crate::props::{Bales, Kind as PropKind, Wrap};
    use crate::trees::{Cover, Kind, Source, TreePlacement};

    fn plant(e: f64, source: Source) -> TreePlacement {
        TreePlacement {
            e,
            n: 20.,
            ground_z: 5.,
            height: 12.,
            crown_radius: 3.,
            kind: Kind::Broadleaf,
            fill: false,
            cover: Cover::None,
            species: Default::default(),
            source,
            hand_kind: false,
            leaves: None,
        }
    }

    #[test]
    fn tree_rows_carry_source_cover_and_fill_after_the_old_columns() {
        let row = tree_row(&plant(1000.5, Source::Lidar));
        let row = row.as_array().unwrap();
        assert_eq!(
            serde_json::Value::Array(row[0..6].to_vec()),
            serde_json::json!([1000.5, 20., 5., 12., 3., "broadleaf"])
        );
        assert_eq!(serde_json::json!([&row[6], &row[7], &row[8]]), serde_json::json!(["lidar", "", false]));
        let mut cover = plant(0., Source::Cover);
        cover.cover = Cover::Bracken;
        cover.fill = true;
        let row = tree_row(&cover);
        assert_eq!(serde_json::json!([&row[6], &row[7], &row[8]]), serde_json::json!(["cover", "bracken", true]));
        // Positions are centimetres (no millimetre noise in the file).
        let row = tree_row(&plant(1000.504, Source::Hedge));
        assert_eq!(row[0], serde_json::json!(1000.5));
    }

    #[test]
    fn the_dump_keeps_the_old_keys_and_labels_still_reads_it() {
        let mut dump = Dump::default();
        dump.buildings.push(serde_json::json!({"id": 4242, "ring": [[0., 0.], [1., 0.]], "z1": 8.}));
        dump.trees.push(tree_row(&plant(10., Source::Added)));
        dump.props.push(prop_row(
            PropKind::Bales(Bales { count: 6, pyramid: true, wrap: Wrap::Straw }),
            1.,
            2.,
            90.,
            false,
        ));
        let doc = dump_json(&dump);
        assert_eq!(doc["version"], serde_json::json!(1));
        assert_eq!(doc["trees_columns"][6], serde_json::json!("source"));
        // `labels::Objects::load` reads the same file: buildings and trees by position.
        let dir = std::env::temp_dir().join(format!("rbr-objects-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("objects.json");
        write_objects(&path, &doc).unwrap();
        let objects = crate::labels::Objects::load(&path).unwrap();
        assert_eq!(objects.buildings.len(), 1);
        assert_eq!(objects.trees.len(), 1);
        assert_eq!((objects.trees[0].e, objects.trees[0].height), (10., 12.));
        assert_eq!(crate::labels::Objects::tree_name(&objects.trees[0]), "b12");
        let _ = std::fs::remove_dir_all(&dir);
    }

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

    /// A road north 400 m, a hairpin of radius 12 m, south 150 m (the driveline, `s` its arc), and a route that wiggles
    /// 3 m about it every 20 m, so its metres run over 100 m ahead of `s` by the hairpin (Chevron's 88 m at 13.8 km).
    fn hairpin() -> (Driveline, Route, rbr_btb_writer::road::Line, rbr_btb_writer::road::Line) {
        let (r, bend) = (12., 12. * std::f64::consts::PI);
        let centre = |t: f64| -> ([f64; 2], [f64; 2]) {
            if t <= 400. {
                ([0., t], [0., 1.])
            } else if t <= 400. + bend {
                let a = (t - 400.) / r;
                ([r - r * a.cos(), 400. + r * a.sin()], [a.sin(), a.cos()])
            } else {
                ([2. * r, 400. - (t - 400. - bend)], [0., -1.])
            }
        };
        let length = 550. + bend;
        let rows: Vec<[f64; 7]> = (0..=(length / 2.5) as usize)
            .map(|i| {
                let s = i as f64 * 2.5;
                let (p, d) = centre(s);
                [p[0], p[1], 0., d[0], d[1], 0., s]
            })
            .collect();
        let line = Driveline::new(rows.clone(), [0., 0.], 0.);
        let route: Vec<[f64; 2]> = (0..=(length * 2.) as usize)
            .map(|i| {
                let t = i as f64 * 0.5;
                let (p, d) = centre(t);
                let off = 3. * (t * std::f64::consts::TAU / 20.).sin();
                [p[0] + d[1] * off, p[1] - d[0] * off]
            })
            .collect();
        let as_line = |pts: Vec<[f64; 3]>| rbr_btb_writer::road::Line::new(pts.clone(), vec![4.; pts.len()]);
        let fitted = as_line(rows.iter().map(|r| [r[0], r[1], 0.]).collect());
        let route_line = as_line(route.iter().map(|p| [p[0], p[1], 0.]).collect());
        (line, Route::new(route), route_line, fitted)
    }

    #[test]
    fn where_converts_as_the_build_places_the_hand_lists() {
        let (line, route, route_line, fitted) = hairpin();
        assert!(route.length() - fitted.length() > 100., "{}", route.length() - fitted.length());
        for m in (0..route.length() as usize).step_by(5).map(|m| m as f64) {
            let (ours, build) = (s_of(&line, &route, m).unwrap(), crate::cli::route_to_arc(&route_line, &fitted, m));
            assert!((ours - build).abs() < 1., "route {m}: where {ours:.1}, build {build:.1}");
        }
    }

    #[test]
    fn route_metres_and_s_are_monotonic_through_a_hairpin_near_the_end() {
        let (line, route, _, _) = hairpin();
        let mut last = f64::MIN;
        for m in (0..route.length() as usize).map(|m| m as f64) {
            let s = s_of(&line, &route, m).unwrap();
            assert!(s >= last - 0.5, "route {m}: s {s:.1} after {last:.1}");
            last = s;
        }
        last = f64::MIN;
        let [lo, hi] = line.range();
        for s in (lo as usize..hi as usize).map(|s| s as f64) {
            let m = route_of(&line, &route, s).unwrap();
            assert!(m >= last - 0.5, "s {s}: route {m:.1} after {last:.1}");
            last = m;
        }
        // Past the driveline's ends a route point has no s (a piece).
        let short = Driveline::new(line.rows[..40].to_vec(), [0., 0.], 0.);
        assert!(s_of(&short, &route, 300.).is_none());
    }
}
