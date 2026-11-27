//! Labels for a compare sheet's render (`rbr-track-maker labels`): the generated buildings' footprints and ids, the edits'
//! entries with their index, and the generated trees near the camera, projected with the sheet's camera
//! (`locate::camera_at`: 1.2 m over the driveline, 16.5 up, 100 degrees across 1280 x 720) into a JSON of pixel shapes that
//! `scripts/track-maker/label-sheet.py` draws over the render. Also the objects `locate --what` names.
//!
//! Objects come from `build --objects FILE` (the build's own footprints with their ids and drawn heights, the trees and shrubs
//! as placed). Ground under a point that has none of its own (an edit's polyline) is guessed from the nearest driveline point,
//! tree foot or building foot. With `--lidar` a shape the LiDAR surface hides from the camera is marked hidden (drawn dim);
//! a render's depth is not available to this tool.
use crate::authoring::Driveline;
use crate::locate::{Camera, Lens, Surface};
use rbr_stage_edits as ed;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub struct Building {
    pub id: i64,
    pub lidar: bool,
    pub ring: Vec<[f64; 2]>,
    pub z0: f64,
    pub z1: f64,
}

pub struct Tree {
    pub e: f64,
    pub n: f64,
    pub z: f64,
    pub height: f64,
    pub kind: String,
}

#[derive(Default)]
pub struct Objects {
    pub buildings: Vec<Building>,
    pub trees: Vec<Tree>,
}

impl Objects {
    pub fn load(path: &Path) -> Result<Objects, String> {
        let v: Value =
            serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?)
                .map_err(|e| format!("{}: {e}", path.display()))?;
        let pt = |p: &Value| Some([p[0].as_f64()?, p[1].as_f64()?]);
        let buildings = v["buildings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|b| {
                let ring: Vec<[f64; 2]> = b["ring"].as_array()?.iter().filter_map(pt).collect();
                let z0 = b["z0"].as_f64().unwrap_or(f64::NAN);
                Some(Building {
                    id: b["id"].as_i64()?,
                    lidar: b["lidar"].as_bool().unwrap_or(false),
                    z0,
                    z1: b["z1"].as_f64().unwrap_or(z0 + 6.),
                    ring,
                })
            })
            .collect();
        let trees = v["trees"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                Some(Tree {
                    e: t[0].as_f64()?,
                    n: t[1].as_f64()?,
                    z: t[2].as_f64()?,
                    height: t[3].as_f64()?,
                    kind: t[5].as_str()?.to_owned(),
                })
            })
            .collect();
        Ok(Objects { buildings, trees })
    }

    /// The label of a building: its OSM way id, or `lidar` and the cluster's number.
    pub fn building_name(b: &Building) -> String {
        if b.id > 0 {
            format!("osm {}", b.id)
        } else if b.id <= crate::edits::ADDED_ID {
            format!("added {}", crate::edits::ADDED_ID - b.id)
        } else {
            format!("lidar {}", -b.id)
        }
    }

    /// A short tag of a tree: kind letter and height.
    pub fn tree_name(t: &Tree) -> String {
        format!("{}{:.0}", t.kind.chars().next().unwrap_or('?'), t.height)
    }
}

/// The ground height guessed under `(e, n)`: the nearest of the driveline's points, tree feet and building feet (2-D).
pub struct Ground {
    pts: Vec<[f64; 3]>,
}

impl Ground {
    pub fn new(line: &Driveline, objects: &Objects) -> Ground {
        let mut pts: Vec<[f64; 3]> = line.points().collect();
        pts.extend(objects.trees.iter().map(|t| [t.e, t.n, t.z]));
        pts.extend(
            objects
                .buildings
                .iter()
                .filter(|b| b.z0.is_finite())
                .flat_map(|b| b.ring.iter().map(|p| [p[0], p[1], b.z0])),
        );
        Ground { pts }
    }

    pub fn at(&self, e: f64, n: f64) -> f64 {
        self.pts
            .iter()
            .min_by(|a, b| (a[0] - e).hypot(a[1] - n).total_cmp(&(b[0] - e).hypot(b[1] - n)))
            .map_or(0., |p| p[2])
    }
}

/// Distance in front of the eye under which a shape is clipped (m).
const NEAR: f64 = 0.3;

/// A 3-D segment's pixel ends after clipping to the camera's front: `None` when it is wholly behind.
pub fn project_segment(cam: &Camera, a: [f64; 3], b: [f64; 3]) -> Option<([f64; 2], [f64; 2])> {
    let depth = |p: [f64; 3]| (0..3).map(|i| (p[i] - cam.eye[i]) * cam.fwd[i]).sum::<f64>();
    let (da, db) = (depth(a), depth(b));
    if da < NEAR && db < NEAR {
        return None;
    }
    let cut = |inside: [f64; 3], out: [f64; 3], di: f64, d_out: f64| {
        let t = (NEAR - d_out) / (di - d_out);
        std::array::from_fn(|k| out[k] + (inside[k] - out[k]) * t)
    };
    let (a, b) = match (da < NEAR, db < NEAR) {
        (true, false) => (cut(b, a, db, da), b),
        (false, true) => (a, cut(a, b, da, db)),
        _ => (a, b),
    };
    Some((cam.pixel(a)?.0, cam.pixel(b)?.0))
}

/// Whether the LiDAR surface lies over the line from the eye to `p` before it gets within `margin` metres of `p`.
pub fn occluded(cam: &Camera, surface: &Surface, p: [f64; 3], margin: f64) -> bool {
    let v: [f64; 3] = std::array::from_fn(|i| p[i] - cam.eye[i]);
    let dist = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let mut t = 1.;
    while t < dist - margin {
        let q: [f64; 3] = std::array::from_fn(|i| cam.eye[i] + v[i] * t / dist);
        if surface.height(q[0], q[1]).is_some_and(|h| h > q[2] + 0.3) {
            return true;
        }
        t += 0.5;
    }
    false
}

/// A drawn shape: its polyline (closed or not) at heights from `z_lo` to `z_hi` over the ground, a label at its middle top.
pub struct Shape {
    pub kind: &'static str,
    pub label: String,
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
    /// Heights over the ground of the outline and of the label (a footprint is drawn at its foot and at its roof).
    pub lo: f64,
    pub hi: f64,
    /// The ground, when the shape has its own (a building's foot).
    pub z: Option<f64>,
}

/// Projects `shapes` with `cam`: segments `[x0, y0, x1, y1, hidden]` and the label's pixel; a shape wholly outside the picture
/// is left out.
pub fn project(cam: &Camera, surface: Option<&Surface>, ground: &Ground, shapes: &[Shape]) -> Vec<Value> {
    let inside = |p: [f64; 2]| p[0] >= -50. && p[1] >= -50. && p[0] < cam.size[0] + 50. && p[1] < cam.size[1] + 50.;
    let mut out = Vec::new();
    for s in shapes {
        if s.points.is_empty() {
            continue;
        }
        let at = |p: &[f64; 2], h: f64| [p[0], p[1], s.z.unwrap_or_else(|| ground.at(p[0], p[1])) + h];
        let hidden = |p: [f64; 3]| surface.is_some_and(|sf| occluded(cam, sf, p, 3.));
        let mut segments = Vec::new();
        let n = s.points.len();
        let edges = if s.closed { n } else { n.saturating_sub(1) };
        let heights: Vec<f64> = if (s.hi - s.lo).abs() > 1e-9 { vec![s.lo, s.hi] } else { vec![s.lo] };
        for &h in &heights {
            for i in 0..edges {
                let (a, b) = (at(&s.points[i], h), at(&s.points[(i + 1) % n], h));
                if let Some((pa, pb)) = project_segment(cam, a, b) {
                    let mid = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2., (a[2] + b[2]) / 2.];
                    segments.push(json!([pa[0], pa[1], pb[0], pb[1], hidden(mid)]));
                }
            }
        }
        let c = s.points.iter().fold([0.; 2], |c, p| [c[0] + p[0] / n as f64, c[1] + p[1] / n as f64]);
        let top = at(&c, s.hi.max(s.lo));
        let label = cam.pixel(top).filter(|(p, _)| inside(*p));
        if segments.is_empty() && label.is_none() {
            continue;
        }
        out.push(json!({"kind": s.kind, "label": s.label, "segments": segments,
            "at": label.map(|(p, d)| json!({"pixel": p, "depth": d, "hidden": hidden(top)}))}));
    }
    out
}

/// Shapes of the generated buildings.
pub fn building_shapes(objects: &Objects) -> Vec<Shape> {
    objects
        .buildings
        .iter()
        .map(|b| Shape {
            kind: "building",
            label: Objects::building_name(b),
            points: b.ring.clone(),
            closed: true,
            lo: 0.,
            hi: if b.z0.is_finite() { b.z1 - b.z0 } else { 6. },
            z: b.z0.is_finite().then_some(b.z0),
        })
        .collect()
}

fn disc(c: [f64; 2], r: f64) -> Vec<[f64; 2]> {
    (0..16)
        .map(|k| {
            let a = f64::from(k) * std::f64::consts::TAU / 16.;
            [c[0] + r * a.sin(), c[1] + r * a.cos()]
        })
        .collect()
}

/// Shapes of the edits' entries, each labelled `list[index]` (plus the kind where useful).
pub fn edit_shapes(e: &ed::Edits) -> Vec<Shape> {
    let mut out = Vec::new();
    let mut add = |kind: &'static str, label: String, points: Vec<[f64; 2]>, closed: bool, hi: f64| {
        out.push(Shape { kind, label, points, closed, lo: 0., hi, z: None });
    };
    for (i, p) in e.props.iter().enumerate() {
        let name = match &p.kind {
            ed::Kind::Model { id, .. } => id.rsplit('/').next().unwrap_or(id).to_owned(),
            k => format!("{k:?}").split([' ', '{']).next().unwrap_or("").to_lowercase(),
        };
        add("prop", format!("props[{i}] {name}"), vec![[p.e, p.n]], false, 1.5);
    }
    for (i, r) in e.remove.iter().enumerate() {
        add("remove", format!("remove[{i}]"), disc([r.e, r.n], r.r), true, 0.);
    }
    for (i, b) in e.building_edits.iter().enumerate() {
        let mut pts = vec![[b.e, b.n]];
        if let Some(to) = b.to {
            pts = vec![[b.e, b.n], to];
        }
        add(
            "building_edit",
            format!("building_edits[{i}]{}", if b.remove { " remove" } else { "" }),
            disc([b.e, b.n], 1.),
            true,
            3.,
        );
        if pts.len() == 2 {
            add("building_edit", format!("building_edits[{i}] to"), pts, false, 3.);
        }
    }
    for (i, b) in e.building_adds.iter().enumerate() {
        let ring = crate::edits::reshape(
            &[[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
            Some([b.e, b.n]),
            Some(b.yaw),
            Some(b.size.unwrap_or([10., 8.])),
        );
        add("building_add", format!("building_adds[{i}]"), ring, true, b.style.eave.unwrap_or(5.6));
    }
    for (i, t) in e.tree_edits.iter().enumerate() {
        add(
            "tree_edit",
            format!("tree_edits[{i}]{}", if t.remove { " remove" } else { "" }),
            disc([t.e, t.n], 0.8),
            true,
            t.height.unwrap_or(6.),
        );
    }
    for (i, t) in e.tree_adds.iter().enumerate() {
        add("tree_add", format!("tree_adds[{i}]"), disc([t.e, t.n], t.size().1.min(3.)), true, t.size().0);
    }
    for (i, h) in e.hedges.iter().enumerate() {
        add("hedge", format!("hedges[{i}]"), h.line.clone(), false, h.height);
    }
    for (i, h) in e.fences.iter().enumerate() {
        add("fence", format!("fences[{i}]"), h.line.clone(), false, h.height);
    }
    for (i, h) in e.walls.iter().enumerate() {
        add("wall", format!("walls[{i}]"), h.line.clone(), false, h.height);
    }
    for (i, p) in e.patches.iter().enumerate() {
        add("patch", format!("patches[{i}] {:?}", p.ground).to_lowercase(), p.polygon.clone(), true, 0.);
    }
    out
}

/// Marks of the generated trees within `reach` m of the eye: `{pixel, label, hidden}`.
pub fn tree_marks(cam: &Camera, surface: Option<&Surface>, objects: &Objects, reach: f64) -> Vec<Value> {
    objects
        .trees
        .iter()
        .filter(|t| (t.e - cam.eye[0]).hypot(t.n - cam.eye[1]) <= reach)
        .filter_map(|t| {
            let p = [t.e, t.n, t.z + t.height / 2.];
            let (px, depth) = cam.pixel(p)?;
            let on = px[0] >= 0. && px[1] >= 0. && px[0] < cam.size[0] && px[1] < cam.size[1];
            on.then(|| {
                json!({"pixel": px, "depth": depth, "label": Objects::tree_name(t), "kind": t.kind,
                "hidden": surface.is_some_and(|s| occluded(cam, s, p, 2.))})
            })
        })
        .collect()
}

/// What stands where the pixel's ray goes: the first building prism (footprint and height) the ray enters, else the
/// building or tree nearest the ground hit. `hit` is the ground hit's `(e, n)` when there is one.
pub fn what(cam: &Camera, objects: &Objects, pixel: [f64; 2], hit: Option<[f64; 2]>, reach: f64) -> String {
    let d = cam.ray(pixel[0], pixel[1]);
    let mut t = 0.3;
    while t <= reach {
        let p: [f64; 3] = std::array::from_fn(|i| cam.eye[i] + d[i] * t);
        for b in &objects.buildings {
            let z0 = if b.z0.is_finite() { b.z0 } else { f64::MIN };
            if p[2] >= z0 && p[2] <= b.z1 && crate::yards::inside(&b.ring, [p[0], p[1]]) {
                return format!(
                    "building {} (ray enters its prism at {t:.1} m, e {:.1} n {:.1} z {:.1})",
                    Objects::building_name(b),
                    p[0],
                    p[1],
                    p[2]
                );
            }
        }
        t += 0.25;
    }
    let Some(h) = hit else { return "nothing generated on the ray; no ground hit".into() };
    let near_building = objects
        .buildings
        .iter()
        .map(|b| (b, crate::edits::footprint_distance(&b.ring, h[0], h[1])))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, dd)| *dd <= 6.);
    let near_tree = objects
        .trees
        .iter()
        .map(|t| (t, (t.e - h[0]).hypot(t.n - h[1])))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, dd)| *dd <= 6.);
    match (near_building, near_tree) {
        (None, None) => "no generated building or tree within 6 m of the hit".into(),
        (b, t) => {
            let mut parts = Vec::new();
            if let Some((b, dd)) = b {
                parts.push(format!("building {} {dd:.1} m from the hit", Objects::building_name(b)));
            }
            if let Some((t, dd)) = t {
                parts
                    .push(format!("{} {:.0} m at e {:.1} n {:.1}, {dd:.1} m from the hit", t.kind, t.height, t.e, t.n));
            }
            parts.join("; ")
        }
    }
}

pub const HELP: &str = "rbr-track-maker labels --stage DIR --s M --out FILE.json [--objects FILE] [--edits FILE|DIR ...] [--lidar DIR]
    [--route ROUTE.geojson] [--height M] [--pitch DEG] [--fov DEG] [--size WxH] [--reach M]

Projects, with the compare sheets' camera at the full stage's driveline s (1.2 m over the road, 16.5 up, FOV 100, 1280x720):
the generated buildings' footprints with their ids (--objects, written by `build --objects`), the edits' entries with their
list index, and the generated trees within 60 m as dots (kind letter and height: c conifer, b broadleaf, s shrub). With --lidar a
shape the LiDAR surface hides is marked hidden. Writes FILE.json: the camera pose, s, the route metre, and the pixel shapes
for scripts/track-maker/label-sheet.py.";

pub fn command(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let mut args = args.into_iter();
    let (mut stage, mut out, mut objects, mut lidar, mut route) =
        (None::<PathBuf>, None::<PathBuf>, None::<PathBuf>, None::<PathBuf>, None::<PathBuf>);
    let (mut edits, mut s) = (Vec::<PathBuf>::new(), None::<f64>);
    let mut lens = Lens { height: 1.2, pitch: 16.5, fov: 100., size: [1280., 720.] };
    let mut reach = 60.;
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
            "--out" => out = args.next().map(PathBuf::from),
            "--objects" => objects = args.next().map(PathBuf::from),
            "--lidar" => lidar = args.next().map(PathBuf::from),
            "--route" => route = args.next().map(PathBuf::from),
            "--edits" => edits.extend(args.next().map(PathBuf::from)),
            "--s" => s = Some(num(args.next(), "--s")?),
            "--height" => lens.height = num(args.next(), "--height")?,
            "--pitch" => lens.pitch = num(args.next(), "--pitch")?,
            "--fov" => lens.fov = num(args.next(), "--fov")?,
            "--reach" => reach = num(args.next(), "--reach")?,
            "--size" => {
                let v = args.next().ok_or("--size needs WxH")?;
                let (w, h) = v.split_once('x').ok_or("--size is WxH")?;
                lens.size = [w.parse().map_err(|_| "--size is WxH")?, h.parse().map_err(|_| "--size is WxH")?];
            }
            other => return Err(format!("labels: unknown argument {other}; see labels --help")),
        }
    }
    let (stage, out, s) =
        (stage.ok_or("labels: --stage DIR")?, out.ok_or("labels: --out FILE")?, s.ok_or("labels: --s M")?);
    let line = Driveline::load(&stage)?;
    let objs = match &objects {
        Some(p) => Objects::load(p)?,
        None => Objects::default(),
    };
    let cam = line.camera(s, 0., &lens);
    let surface = match &lidar {
        Some(dir) => Some(Surface::read(dir, [cam.eye[0], cam.eye[1]], 100.)?),
        None => None,
    };
    let ground = Ground::new(&line, &objs);
    let mut shapes = building_shapes(&objs);
    let mut warnings = Vec::new();
    if !edits.is_empty() {
        let (e, w) = ed::Edits::load_many(&edits)?;
        warnings = w;
        shapes.extend(edit_shapes(&e));
    }
    let route_m = match route.as_deref() {
        Some(p) => crate::authoring::route_of(&line, &crate::authoring::read_route(p)?, s),
        None => None,
    };
    let pose = line.pose(s);
    let doc = json!({
        "s": s, "route_m": route_m, "stage": stage.display().to_string(),
        "driveline": {"e": pose.e, "n": pose.n, "z": pose.z, "heading": pose.heading},
        "camera": {"eye": cam.eye, "fwd": cam.fwd, "right": cam.right, "up": cam.up, "focal": cam.focal, "size": cam.size,
            "height": lens.height, "pitch": lens.pitch, "fov": lens.fov},
        "shapes": project(&cam, surface.as_ref(), &ground, &shapes),
        "trees": tree_marks(&cam, surface.as_ref(), &objs, reach),
        "warnings": warnings,
    });
    std::fs::write(&out, serde_json::to_string(&doc).expect("json")).map_err(|e| format!("{}: {e}", out.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> Camera {
        Camera::new(
            [100., 200.],
            [0., 0., 10.],
            0.,
            0.,
            &Lens { height: 1.2, pitch: 0., fov: 90., size: [1000., 600.] },
        )
    }

    #[test]
    fn a_known_point_lands_on_its_pixel() {
        // Level, heading north, 90 degrees across 1000 px: f = 500. A point 20 m ahead and 4 m right, 12.2 m up (1 m over the eye at 11.2) is at x = 500 + 500 x 4 / 20 = 600, y = 300 - 500 x 1 / 20 = 275.
        let c = cam();
        let shape = Shape {
            kind: "prop",
            label: "props[0]".into(),
            points: vec![[104., 220.]],
            closed: false,
            lo: 0.,
            hi: 1.,
            z: Some(11.2),
        };
        let ground = Ground { pts: vec![[104., 220., 11.2]] };
        let v = project(&c, None, &ground, &[shape]);
        let p = &v[0]["at"]["pixel"];
        assert!((p[0].as_f64().unwrap() - 600.).abs() < 1e-9 && (p[1].as_f64().unwrap() - 275.).abs() < 1e-9, "{p}");
        assert_eq!(v[0]["label"], "props[0]");
    }

    #[test]
    fn segments_behind_the_camera_are_clipped_to_the_front() {
        let c = cam();
        // From 10 m behind to 20 m ahead on the optical axis: the visible part ends at the centre column.
        let (a, b) = project_segment(&c, [100., 190., 11.2], [100., 220., 11.2]).unwrap();
        assert!((a[0] - 500.).abs() < 1e-6 && (b[0] - 500.).abs() < 1e-6 && (b[1] - 300.).abs() < 1e-6);
        assert!(project_segment(&c, [100., 190., 11.2], [100., 195., 11.2]).is_none());
    }

    #[test]
    fn what_names_the_prism_the_ray_enters_above_the_horizon() {
        let c = cam();
        let objects = Objects {
            buildings: vec![Building {
                id: 4242,
                lidar: false,
                ring: vec![[98., 218.], [102., 218.], [102., 224.], [98., 224.]],
                z0: 8.,
                z1: 16.,
            }],
            trees: vec![],
        };
        // The centre ray is level at 11.2 m: it enters the 8-16 m prism 18 m ahead, though it never meets the ground.
        let w = what(&c, &objects, [500., 300.], None, 100.);
        assert!(w.contains("osm 4242") && w.contains("18."), "{w}");
        // A ray that passes beside it names the nearest tree to the ground hit.
        let objects = Objects {
            buildings: vec![],
            trees: vec![Tree { e: 110., n: 230., z: 10., height: 12., kind: "broadleaf".into() }],
        };
        assert!(what(&c, &objects, [900., 300.], Some([109., 229.]), 100.).contains("broadleaf 12 m"));
    }
}
