//! The editor's serve commands: the same top-down map and edits over the socket that the window's map mode
//! shows, so agents drive the viewer without it.
//!
//! ```text
//! {"cmd":"map","centre":[e,n],"span_m":400,"size":[1280,720],"layers":["driveline","buildings"],"path":"/abs/x.png"}
//!   the stage straight down with the vector layers over it, north up; `centre` or `{"s":M,"lateral":L}`;
//!   `span_m` across the width (default 400); `layers` a list, `all` or `default` (default `default`; `edits` is
//!   always on, `osm` is the OpenStreetMap overlay); `backdrop` is `stage` (an orthographic render of what the
//!   build draws, the default), `ortho` (the cached orthophoto), `lidar` (the baked LiDAR tiles) or `none` (plain);
//!   the imagery backdrops and `osm` read the stage's project folder (`--map-data DIR`, else the stage's
//!   `tm-build.json` `source`); writes the PNG and `<path>.json` (the map-to-pixel transform, the s range, the
//!   layers' counts and the objects drawn with their pixels)
//! {"cmd":"objects","at":[e,n],"radius":60,"kind":"tree"}  near a point (kind: tree, shrub, hedge, building,
//!   fence, wall, rail, prop, pole, grass, all)
//! {"cmd":"objects","box":[e0,n0,e1,n1],"kind":"all"}
//! {"cmd":"objects","s":5100,"s1":5300,"side":"left","radius":80,"kind":"prop"}  along an s range and side
//!   ("left", "right" or "both", default "both"; `radius` of the line, default 60; `limit` most 20000, default 2000)
//!   each object with the edits format's addressing (a `list` with `e`, `n`), so an agent feeds it to an edit
//! {"cmd":"edit","op":"add","list":"tree_edits","item":{"e":..,"n":..,"remove":true}}  add | move | set | remove,
//!   undo, redo, save, through the same `Doc` as the panel (headless has no autosave: use save)
//! {"cmd":"where","s":5100}  the map e, n, z and compass heading there; `{"e":E,"n":N}` gives s and the lateral
//!   offset back
//! ```
//!
//! `map`, `objects` and `where` need only the stage; `edit` needs `--edit FILE`. Without the stage folder's
//! `objects.json` (until the next full build writes it) the map shows only the backdrop, the driveline and the edits.

use crate::edit::map::{self, Layer, MapLine, MapView};
use crate::edit::objects::{kind_matches, Objects};
use serde_json::{json, Value};

use super::{stage_folder, Target};

/// The layers `layers` names (`all`, `default` or a list); `edits` is always on.
fn layers_of(command: &Value) -> Result<Vec<Layer>, String> {
    let single = |name: &str| {
        if name == "all" {
            Ok(Layer::all())
        } else if name == "default" {
            Ok(Layer::defaults())
        } else {
            Layer::parse(name).map(|l| vec![l]).ok_or_else(|| format!("map: no layer {name:?}"))
        }
    };
    match &command["layers"] {
        Value::Null => Ok(Layer::defaults()),
        Value::String(name) => single(name),
        Value::Array(names) => {
            let mut layers = Vec::new();
            for name in names {
                let name = name.as_str().ok_or("map: layers holds names")?;
                for layer in single(name)? {
                    if !layers.contains(&layer) {
                        layers.push(layer);
                    }
                }
            }
            if !layers.contains(&Layer::Edits) {
                layers.push(Layer::Edits);
            }
            Ok(layers)
        }
        _ => Err("map: layers is a name or a list of names".to_owned()),
    }
}

fn number(command: &Value, key: &str) -> Option<f64> {
    command[key].as_f64()
}

/// The map's centre: `[e, n]`, or `{s, lateral}` on the driveline.
fn centre_of(command: &Value, line: &MapLine) -> Result<[f64; 2], String> {
    if let Some(c) = command["centre"].as_array().filter(|c| c.len() == 2) {
        match (c[0].as_f64(), c[1].as_f64()) {
            (Some(e), Some(n)) => return Ok([e, n]),
            _ => return Err("map: centre is [e, n]".to_owned()),
        }
    }
    let s = number(command, "s").ok_or("map: centre is [e, n] or {s, lateral}")?;
    let lateral = number(command, "lateral").unwrap_or(0.0);
    let [e, n, _, heading] = line.pose(s);
    let h = heading.to_radians();
    Ok([e + h.cos() * lateral, n - h.sin() * lateral])
}

/// Renders the map: the backdrop (the stage's render, the cached ortho or LiDAR tiles, or plain) and the vector
/// layers, written to `path` with a `<path>.json` sidecar.
pub fn map_cmd(target: &mut Target, command: &Value) -> Result<Value, String> {
    use crate::edit::backdrop::{self, Backdrop};
    let folder = stage_folder(target.args).ok_or("the stage has no folder (give <folder>/track-1_M)")?;
    let backdrop = match command["backdrop"].as_str() {
        None => Backdrop::Stage,
        Some(name) => {
            Backdrop::parse(name).ok_or_else(|| format!("map: no backdrop {name:?} (stage, ortho, lidar, none)"))?
        }
    };
    let map_data = backdrop::resolve(target.args.map_data.as_deref(), &folder);
    if !backdrop::available(map_data.as_ref()).contains(&backdrop) {
        return Err(match backdrop {
            Backdrop::Ortho => "map: no ortho tiles (the stage's cache/ortho is empty; give --map-data DIR)".to_owned(),
            Backdrop::Lidar => "map: no lidar tiles (bake them with rbr-track-maker lidar-map into the stage's cache: give --map-data DIR)"
                .to_owned(),
            _ => format!("map: no {} backdrop", backdrop.name()),
        });
    }
    let line = MapLine::load(&folder)?;
    let (lo, hi) = line.range();
    let centre = centre_of(command, &line)?;
    let span_m = number(command, "span_m").unwrap_or(400.0);
    if !(10.0..=20_000.0).contains(&span_m) {
        return Err("map: span_m is 10 to 20000 m".to_owned());
    }
    let size = match command["size"].as_array().map(|a| a.iter().filter_map(Value::as_u64).collect::<Vec<_>>()) {
        Some(v) if v.len() == 2 && v.iter().all(|&n| (16..=8192).contains(&n)) => (v[0] as u32, v[1] as u32),
        Some(_) => return Err("map: size needs [width, height]".to_owned()),
        None => target.size,
    };
    let layers = layers_of(command)?;
    if layers.contains(&Layer::Osm) && map_data.is_none() {
        return Err(
            "map: the osm layer needs --map-data DIR (or a stage whose tm-build.json names its source)".to_owned()
        );
    }
    let path = std::path::PathBuf::from(command["path"].as_str().ok_or("map needs \"path\"")?);
    let objects = match std::fs::read_to_string(folder.join("objects.json")) {
        Ok(_) => Objects::load(&folder.join("objects.json"))?,
        Err(_) => Objects::default(),
    };
    let edits = match target.editor.as_ref() {
        Some(editor) => editor.edits().clone(),
        None => match &target.args.edit {
            Some(file) => rbr_stage_edits::Edits::load(file).unwrap_or_else(|_| rbr_stage_edits::Edits::new("TM_map")),
            None => rbr_stage_edits::Edits::new("TM_map"),
        },
    };
    let view = MapView { centre, span_m, size: [size.0, size.1] };
    let settle = number(command, "settle").map_or(1, |n| n.clamp(0.0, 600.0) as u32);
    let rendered = map::render_map(
        &mut *target.renderer,
        target.format,
        &line,
        &objects,
        &edits,
        &view,
        &layers,
        settle,
        backdrop,
        map_data.as_ref(),
    )?;
    let (drawn, sidecar, stats, ms) = (rendered.drawn, rendered.sidecar, rendered.stats, rendered.ms);
    super::write_rgb_png(&path, size, &rendered.rgba)?;
    let sidecar_path = path.with_extension("png.json");
    std::fs::write(
        &sidecar_path,
        serde_json::to_string(&json!({
            "path": path, "size": size, "centre": centre, "span_m": span_m,
            "metres_per_pixel": view.metres_per_pixel(), "s_range": [lo, hi],
            "layers": layers.iter().copied().map(Layer::name).collect::<Vec<_>>(),
            "drawn": drawn, "objects": sidecar,
        }))
        .expect("json"),
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({"ok": true, "path": path, "sidecar": sidecar_path, "centre": centre,
        "span_m": span_m, "size": size, "s_range": [lo, hi], "drawn": drawn,
        "backdrop": {"kind": rendered.backdrop.name(), "credit": rendered.backdrop.credit(),
            "note": rendered.note, "meshes": stats.meshes_drawn, "culled": stats.meshes_culled,
            "draws": stats.draws, "triangles": stats.triangles},
        "ms": ms}))
}

/// What stands near a point, in a box, or along an s range and side, with the edits format's addressing.
pub fn objects_cmd(target: &mut Target, command: &Value) -> Result<Value, String> {
    let folder = stage_folder(target.args).ok_or("the stage has no folder (give <folder>/track-1_M)")?;
    let objects = match std::fs::read_to_string(folder.join("objects.json")) {
        Ok(_) => Objects::load(&folder.join("objects.json"))?,
        Err(_) => Objects::default(),
    };
    let kind = command["kind"].as_str().unwrap_or("all");
    let limit = command["limit"].as_u64().unwrap_or(2000).min(20_000) as usize;
    // The selection: near a point, in a box, or along an s range and side.
    enum Sel {
        At([f64; 2], f64),
        Box([f64; 4]),
        Range(Vec<[f64; 2]>, String, f64),
    }
    let sel = if let Some(at) = command["at"].as_array().filter(|a| a.len() == 2) {
        let (e, n) = (at[0].as_f64(), at[1].as_f64());
        match (e, n) {
            (Some(e), Some(n)) => Sel::At([e, n], number(command, "radius").unwrap_or(60.0)),
            _ => return Err("objects: at is [e, n]".to_owned()),
        }
    } else if let Some(b) = command["box"].as_array().filter(|a| a.len() == 4) {
        let v: Vec<f64> = b.iter().filter_map(Value::as_f64).collect();
        if v.len() != 4 {
            return Err("objects: box is [e0, n0, e1, n1]".to_owned());
        }
        Sel::Box([v[0], v[1], v[2], v[3]])
    } else if command["s"].as_f64().is_some() {
        let line = MapLine::load(&folder)?;
        let (a, b) = (command["s"].as_f64().unwrap(), command["s1"].as_f64().unwrap_or(command["s"].as_f64().unwrap()));
        let side = command["side"].as_str().unwrap_or("both").to_owned();
        if !["left", "right", "both"].contains(&side.as_str()) {
            return Err("objects: side is left, right or both".to_owned());
        }
        // The line's points every 10 m over the range, for the distance and the side.
        let mut pts = Vec::new();
        let mut s = a.min(b);
        while s <= a.max(b) {
            let [e, n, _, _] = line.pose(s);
            pts.push([e, n]);
            s += 10.0;
        }
        let [e, n, _, _] = line.pose(a.max(b));
        pts.push([e, n]);
        Sel::Range(pts, side, number(command, "radius").unwrap_or(60.0))
    } else {
        return Err("objects: at [e, n], box [e0, n0, e1, n1] or s (with s1 and side)".to_owned());
    };
    // Distance and side of (e, n) to the selection; `None` when outside it.
    let accept = |e: f64, n: f64| -> Option<f64> {
        match &sel {
            Sel::At([ce, cn], r) => {
                let d = (e - ce).hypot(n - cn);
                (d <= *r).then_some(d)
            }
            Sel::Box([e0, n0, e1, n1]) => {
                let (lo_e, hi_e) = (e0.min(*e1), e0.max(*e1));
                let (lo_n, hi_n) = (n0.min(*n1), n0.max(*n1));
                (e >= lo_e && e <= hi_e && n >= lo_n && n <= hi_n).then(|| (e - lo_e).hypot(n - lo_n))
            }
            Sel::Range(pts, side, r) => {
                let mut best: Option<(f64, f64)> = None;
                for w in pts.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [e - a[0], n - a[1]]);
                    let l2 = d[0] * d[0] + d[1] * d[1];
                    let t = if l2 > 0.0 { ((q[0] * d[0] + q[1] * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
                    let dist = (q[0] - t * d[0]).hypot(q[1] - t * d[1]);
                    // Left of travel is the line's left: the cross product's sign.
                    let left = d[0] * q[1] - d[1] * q[0] > 0.0;
                    let wanted = side == "both" || (side == "left") == left;
                    if wanted && best.is_none_or(|b| dist < b.0) {
                        best = Some((dist, t));
                    }
                }
                best.filter(|b| b.0 <= *r).map(|b| b.0)
            }
        }
    };
    let mut out = Vec::new();
    let mut push = |hay: String, value: Value| {
        if kind_matches(&hay, kind) && out.len() < limit {
            out.push(value);
        }
    };
    for t in &objects.plants {
        if let Some(d) = accept(t.e, t.n) {
            push(
                format!("trees {} {} {}", t.kind, t.source, t.cover),
                json!({"list": "tree_edits", "e": t.e, "n": t.n, "kind": t.kind, "source": t.source,
                    "cover": t.cover, "height": t.height, "crown": t.crown, "fill": t.fill, "distance": d}),
            );
        }
    }
    for b in &objects.buildings {
        let (cx, cy) = b.ring.iter().fold((0.0, 0.0), |(x, y), p| (x + p[0], y + p[1]));
        let k = b.ring.len().max(1) as f64;
        if let Some(d) = accept(cx / k, cy / k) {
            push(
                format!("buildings {}", Objects::building_name(b.id)),
                json!({"list": "building_edits", "e": cx / k, "n": cy / k, "id": b.id,
                    "name": Objects::building_name(b.id), "ring": b.ring, "z0": b.z0, "z1": b.z1, "distance": d}),
            );
        }
    }
    for w in objects.barriers.iter().chain(&objects.rails).chain(&objects.fences) {
        let class = if w.kind.contains("guardrail") || w.kind.contains("rail") {
            "guardrails"
        } else if w.kind.contains("fence") || w.kind.contains("hedge") {
            "fences"
        } else {
            "walls"
        };
        let mid = w.line.get(w.line.len() / 2).copied();
        if let Some([e, n]) = mid.and_then(|[e, n]| accept(e, n).map(|d| (e, n, d))).map(|(e, n, _)| [e, n]) {
            let d = mid.and_then(|[e, n]| accept(e, n)).unwrap_or(0.0);
            push(
                format!("barrier {class} {} {}", w.kind, w.detail),
                json!({"list": "remove", "what": [class], "e": e, "n": n, "kind": w.kind,
                    "detail": w.detail, "line": w.line, "distance": d}),
            );
        }
    }
    for p in objects.props.iter().chain(&objects.models) {
        if let Some(d) = accept(p.e, p.n) {
            push(
                format!("props {} {}", p.kind, p.detail),
                json!({"list": "remove", "what": ["props"], "e": p.e, "n": p.n, "kind": p.kind,
                    "detail": p.detail, "yaw": p.yaw, "exact": p.exact, "distance": d}),
            );
        }
    }
    for p in &objects.poles {
        if let Some(d) = accept(p.e, p.n) {
            push(
                format!("poles {}", if p.pylon { "pylon" } else { "pole" }),
                json!({"list": Value::Null, "e": p.e, "n": p.n, "height": p.height,
                    "pylon": p.pylon, "distance": d, "note": "poles are not dropped by discs"}),
            );
        }
    }
    for g in objects.tufts.iter().chain(&objects.strips) {
        if let Some(d) = accept(g.at[0], g.at[1]) {
            push(
                format!("verge {} grass", g.model),
                json!({"list": "remove", "what": ["grass"], "e": g.at[0], "n": g.at[1],
                    "model": g.model, "distance": d}),
            );
        }
    }
    Ok(json!({"ok": true, "kind": kind, "count": out.len(), "limit": limit, "objects": out}))
}

/// S to map position and back.
pub fn where_cmd(target: &mut Target, command: &Value) -> Result<Value, String> {
    let folder = stage_folder(target.args).ok_or("the stage has no folder (give <folder>/track-1_M)")?;
    let line = MapLine::load(&folder)?;
    if let Some(s) = number(command, "s") {
        let (lo, hi) = line.range();
        if s < lo - 1e-6 || s > hi + 1e-6 {
            return Err(format!("where: s {s:.1} is outside this stage ({lo:.1} to {hi:.1})"));
        }
        let lateral = number(command, "lateral").unwrap_or(0.0);
        let [e, n, z, heading] = line.pose(s);
        let h = heading.to_radians();
        return Ok(json!({"ok": true, "s": s, "e": e + h.cos() * lateral, "n": n - h.sin() * lateral,
            "z": z, "heading": heading, "lateral": lateral}));
    }
    match (number(command, "e"), number(command, "n")) {
        (Some(e), Some(n)) => {
            let (s, lateral) = line.project(e, n);
            let [_, _, z, heading] = line.pose(s);
            Ok(json!({"ok": true, "e": e, "n": n, "s": s, "lateral": lateral, "z": z, "heading": heading}))
        }
        _ => Err("where: s, or e and n".to_owned()),
    }
}

/// The edits file through the same `Doc` as the panel.
pub fn edit_cmd(target: &mut Target, command: &Value) -> Result<Value, String> {
    let Some(editor) = target.editor.as_mut() else {
        return Err("edit needs --edit FILE".to_owned());
    };
    let reply = editor.serve_op(command)?;
    let mut out = serde_json::Map::new();
    out.insert("ok".to_owned(), Value::Bool(true));
    if let Value::Object(map) = reply {
        out.extend(map);
    }
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::line::Line;

    fn line() -> MapLine {
        // North 100 m, then east 100 m, every 10 m: s 0..200.
        let mut rows = Vec::new();
        for i in 0..=10 {
            rows.push(format!("K{i}=0,{},10,0,0,0,{}", i * 10, i * 10));
        }
        for i in 1..=10 {
            rows.push(format!("K{}={},100,20,0,0,0,{}", 10 + i, i * 10, 100 + i * 10));
        }
        MapLine { origin: [1000.0, 2000.0], line: Line::parse(&rows.join("\n"), 0.0).unwrap() }
    }

    #[test]
    fn poses_run_north_then_east_with_the_compass_heading() {
        let l = line();
        assert_eq!(l.range(), (0.0, 200.0));
        // Halfway up the north leg: 50 m north, climbing, heading 0.
        let [e, n, z, heading] = l.pose(50.0);
        assert!((e - 1000.0).abs() + (n - 2050.0).abs() < 1e-9, "{e} {n}");
        assert!(heading.abs() < 1e-9, "{heading}");
        assert!((z - 11.2).abs() < 1e-6, "{z}");
        // On the east leg the heading is 90 (the yaw is an f32: degrees to 1e-4).
        assert!((l.pose(150.0)[3] - 90.0).abs() < 1e-4);
    }

    #[test]
    fn a_point_projects_to_its_s_and_lateral() {
        let l = line();
        // 3 m east of the line at s 50: s 50, 3 m right.
        let (s, lateral) = l.project(1003.0, 2050.0);
        assert!((s - 50.0).abs() < 1e-9 && (lateral - 3.0).abs() < 1e-9, "{s} {lateral}");
        // West of the east leg is right of east-bound travel (south).
        let (s, lateral) = l.project(1050.0, 2098.0);
        assert!((s - 150.0).abs() < 1e-9 && (lateral - 2.0).abs() < 1e-9, "{s} {lateral}");
    }

    #[test]
    fn centres_come_from_points_or_from_s_and_lateral() {
        let l = line();
        let cmd = json!({"centre": [1.0, 2.0]});
        assert_eq!(centre_of(&cmd, &l).unwrap(), [1.0, 2.0]);
        // 10 m right of north-bound travel at s 50 is 10 m east.
        let cmd = json!({"s": 50.0, "lateral": 10.0});
        let [e, n] = centre_of(&cmd, &l).unwrap();
        assert!((e - 1010.0).abs() + (n - 2050.0).abs() < 1e-9, "{e} {n}");
        assert!(centre_of(&json!({}), &l).is_err());
    }

    #[test]
    fn eye_height_is_the_highest_ground() {
        assert!((line().max_z() - 20.0).abs() < 1e-9);
    }

    #[test]
    fn layers_parse_and_keep_edits_always_on() {
        let all = layers_of(&json!({"layers": "all"})).unwrap();
        assert!(all.contains(&Layer::Verge) && all.contains(&Layer::Edits));
        let some = layers_of(&json!({"layers": ["trees", "buildings"]})).unwrap();
        assert!(some.contains(&Layer::Edits) && !some.contains(&Layer::Verge));
        assert!(layers_of(&json!({"layers": ["bogus"]})).is_err());
        assert!(layers_of(&json!({})).unwrap().contains(&Layer::Driveline));
    }
}
