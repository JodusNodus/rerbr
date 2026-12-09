//! PICC (Projet Informatique de Cartographie Continue, SPW, CC BY 4.0): the survey's poles, isolated trees, hedges,
//! fences, walls and banks along a route, read from the Esri JSON `scripts/picc-fetch.py` saves (`layer-<id>.json`,
//! EPSG:3812 as the service gives it: no reprojection here).
//!
//! Layers read (Chevron, 300 m either side): 4 point equipment (`POT` pole 333, `PYL` pylon), 5 line equipment (`CTR`
//! fence 2 153, `MUA` wall axis, `PYB` pylon outline), 14 land-cover points (`AIS` isolated tree), 15 land-cover lines
//! (`HAI` hedge, `RAB` row of trees) and 32 relief lines (`TAH` and `TAB` bank top and foot, `FOB` ditch bottom).
//! `notes/track-maker.md` has the counts and how they line up with the LiDAR and the video.

use crate::osm::{Barrier, Way};
use std::path::Path;

/// One feature: its class code and its geometry (one point, or the paths of a polyline).
#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    pub code: String,
    pub point: Option<[f64; 2]>,
    pub paths: Vec<Vec<[f64; 2]>>,
}

/// The features this build reads, by kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picc {
    pub poles: Vec<[f64; 2]>,
    /// Pylon centres and, from the outline layer, their footprints.
    pub pylons: Vec<[f64; 2]>,
    pub trees: Vec<[f64; 2]>,
    pub tree_rows: Vec<Vec<[f64; 2]>>,
    pub hedges: Vec<Vec<[f64; 2]>>,
    pub fences: Vec<Vec<[f64; 2]>>,
    pub walls: Vec<Vec<[f64; 2]>>,
    pub bank_tops: Vec<Vec<[f64; 2]>>,
    pub bank_feet: Vec<Vec<[f64; 2]>>,
    pub ditches: Vec<Vec<[f64; 2]>>,
}

/// The features of one layer file's JSON.
pub fn parse_layer(text: &str) -> Result<Vec<Feature>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let pair = |v: &serde_json::Value| -> Option<[f64; 2]> { Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]) };
    json["features"]
        .as_array()
        .ok_or("no features array")?
        .iter()
        .map(|f| {
            let code = f["attributes"]["NATUR_CODE"].as_str().ok_or("no NATUR_CODE")?.to_string();
            let g = &f["geometry"];
            let point = g["x"].as_f64().zip(g["y"].as_f64()).map(|(x, y)| [x, y]);
            let paths = match g["paths"].as_array() {
                Some(paths) => paths
                    .iter()
                    .map(|p| p.as_array().ok_or("bad path")?.iter().map(|v| pair(v).ok_or("bad vertex")).collect())
                    .collect::<Result<_, _>>()?,
                None => Vec::new(),
            };
            Ok(Feature { code, point, paths })
        })
        .collect()
}

/// The surveyed road boundaries (`VOB`, excluding sidewalk edges) from PICC layer 20.
pub fn road_edges(dir: &Path) -> Result<Vec<Vec<[f64; 2]>>, String> {
    layer_20(dir, &|code, kind| code == "VOB" && kind != Some("BVT"))
}

/// Every surveyed border of paved ground from PICC layer 20: road and track edges (`VOB`, `CHB`), kerbs (`BRD`), traffic
/// islands (`IDI`), pavements, parking and the lines across property entrances (`EPR`, which close the road's edge where
/// a drive leaves it); not the zebra crossings (`PPI`), which lie across the road. What a junction's real outline is
/// read from ([`crate::sideroads::junction`]).
pub fn paved_borders(dir: &Path) -> Result<Vec<Vec<[f64; 2]>>, String> {
    layer_20(dir, &|code, _| code != "PPI")
}

/// The survey's property entrance lines (`EPR`): along the Theux stage the edges of drives and of paths to doors
/// ([`crate::yards::entrance_drives`]).
pub fn entrances(dir: &Path) -> Result<Vec<Vec<[f64; 2]>>, String> {
    layer_20(dir, &|code, _| code == "EPR")
}

fn layer_20(dir: &Path, wanted: &dyn Fn(&str, Option<&str>) -> bool) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let file = dir.join("layer-20.json");
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    let pair = |v: &serde_json::Value| -> Option<[f64; 2]> { Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]) };
    let features = json["features"].as_array().ok_or("no features array in PICC layer 20")?;
    let mut lines = Vec::new();
    for feature in features {
        let attributes = &feature["attributes"];
        if !wanted(attributes["NATUR_CODE"].as_str().unwrap_or(""), attributes["TYPE_CODE"].as_str()) {
            continue;
        }
        if let Some(paths) = feature["geometry"]["paths"].as_array() {
            for path in paths {
                let points: Vec<[f64; 2]> = path
                    .as_array()
                    .ok_or("bad PICC road-edge path")?
                    .iter()
                    .map(|point| pair(point).ok_or("bad PICC road-edge vertex"))
                    .collect::<Result<_, _>>()?;
                if points.len() >= 2 {
                    lines.push(points);
                }
            }
        }
    }
    Ok(lines)
}

/// Everything in `dir`'s layer files (a missing file is an empty layer).
pub fn read(dir: &Path) -> Result<Picc, String> {
    let layer = |id: u32| -> Result<Vec<Feature>, String> {
        let file = dir.join(format!("layer-{id}.json"));
        match std::fs::read_to_string(&file) {
            Ok(text) => parse_layer(&text).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    };
    let mut out = Picc::default();
    for f in layer(4)? {
        match (f.code.as_str(), f.point) {
            ("POT", Some(p)) => out.poles.push(p),
            ("PYL", Some(p)) => out.pylons.push(p),
            _ => {}
        }
    }
    for f in layer(5)? {
        match f.code.as_str() {
            "CTR" => out.fences.extend(f.paths),
            "MUA" => out.walls.extend(f.paths),
            _ => {}
        }
    }
    out.trees = layer(14)?.into_iter().filter(|f| f.code == "AIS").filter_map(|f| f.point).collect();
    for f in layer(15)? {
        match f.code.as_str() {
            "HAI" => out.hedges.extend(f.paths),
            "RAB" => out.tree_rows.extend(f.paths),
            _ => {}
        }
    }
    for f in layer(32)? {
        match f.code.as_str() {
            "TAH" | "FAH" => out.bank_tops.extend(f.paths),
            "TAB" => out.bank_feet.extend(f.paths),
            "FOB" => out.ditches.extend(f.paths),
            _ => {}
        }
    }
    Ok(out)
}

/// The data as the bake JSON the `picc` command writes (metres rounded to 1 cm).
pub fn to_json(p: &Picc) -> serde_json::Value {
    let r = |v: f64| (v * 100.).round() / 100.;
    let pts = |l: &[[f64; 2]]| l.iter().map(|q| [r(q[0]), r(q[1])]).collect::<Vec<_>>();
    let lines = |l: &[Vec<[f64; 2]>]| l.iter().map(|x| pts(x)).collect::<Vec<_>>();
    serde_json::json!({
        "crs": "EPSG:3812",
        "credit": CREDIT,
        "poles": pts(&p.poles), "pylons": pts(&p.pylons), "trees": pts(&p.trees),
        "tree_rows": lines(&p.tree_rows), "hedges": lines(&p.hedges), "fences": lines(&p.fences),
        "walls": lines(&p.walls), "bank_tops": lines(&p.bank_tops), "bank_feet": lines(&p.bank_feet),
        "ditches": lines(&p.ditches),
    })
}

pub const CREDIT: &str = "PICC © SPW (CC BY 4.0)";

/// A surveyed line this close (m, its middle vertex) to a mapped barrier of the same kind is that barrier.
const SAME_AS: f64 = 2.;
/// The surveyed lines are cut into points this far apart (m) before their stretches near the route are kept.
const CUT: f64 = 2.;

/// The survey's fences and walls as barrier ways (`--barriers osm+picc`): each line's stretches within `reach` of the
/// route (`near` a point's distance to it; a field fence running off across the pasture keeps only its end by the
/// road), unless `osm` already maps it (same kind within [`SAME_AS`] m of the line's middle). Their ids are negative,
/// from -1, so they never meet an OSM way's.
pub fn barrier_ways(picc: &Picc, osm: &[Way], near: &dyn Fn(f64, f64) -> f64, reach: f64) -> Vec<Way> {
    let mapped =
        |kind: Barrier, p: [f64; 2]| osm.iter().any(|w| w.kind == kind && crate::yards::distance(&w.line, p) < SAME_AS);
    let dense = |line: &[[f64; 2]]| -> Vec<[f64; 2]> {
        let mut out = vec![line[0]];
        for w in line.windows(2) {
            let steps = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / CUT).ceil().max(1.) as usize;
            out.extend((1..=steps).map(|k| {
                let t = k as f64 / steps as f64;
                [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]
            }));
        }
        out
    };
    let mut ways = Vec::new();
    for (kind, lines) in [(Barrier::Fence, &picc.fences), (Barrier::Wall, &picc.walls)] {
        for line in lines.iter().filter(|l| l.len() >= 2 && !mapped(kind, l[l.len() / 2])) {
            let points = dense(line);
            let close: Vec<bool> = points.iter().map(|p| near(p[0], p[1]) <= reach).collect();
            let mut i = 0;
            while i < points.len() {
                let j = (i..points.len()).find(|&j| !close[j]).unwrap_or(points.len());
                if j - i >= 2 {
                    let id = -1 - ways.len() as i64;
                    ways.push(Way { id, kind, line: points[i..j].to_vec(), height: None, half: None });
                }
                i = j + 1;
            }
        }
    }
    ways
}

/// The pasture fences beside the route as `--fences` runs: `(from, to, side)` in route metres, `side` +1 left, -1 right.
/// A fence vertex counts within `[least, most]` m of the route's `line` (one point a metre, so an index is a distance);
/// samples every 2 m along each fence join into a run when at most 12 m apart on one side; runs under 10 m are dropped
/// and the ends round out to 5 m.
pub fn fence_runs(fences: &[Vec<[f64; 2]>], line: &[[f64; 2]], least: f64, most: f64) -> Vec<(f64, f64, i8)> {
    let mut hits: Vec<(f64, i8)> = Vec::new();
    for path in fences {
        for w in path.windows(2) {
            let steps = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / 2.).ceil().max(1.) as usize;
            for k in 0..=steps {
                let t = k as f64 / steps as f64;
                let p = [w[0][0] + t * (w[1][0] - w[0][0]), w[0][1] + t * (w[1][1] - w[0][1])];
                let (i, d) = line
                    .iter()
                    .enumerate()
                    .map(|(i, q)| (i, (q[0] - p[0]).hypot(q[1] - p[1])))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .unwrap_or((0, f64::INFINITY));
                if d < least || d > most || i == 0 || i + 1 == line.len() {
                    continue;
                }
                let (dx, dy) = (line[i + 1][0] - line[i - 1][0], line[i + 1][1] - line[i - 1][1]);
                let side = if dx * (p[1] - line[i][1]) - dy * (p[0] - line[i][0]) > 0. { 1 } else { -1 };
                hits.push((i as f64, side));
            }
        }
    }
    let mut runs = Vec::new();
    for side in [1, -1] {
        let mut at: Vec<f64> = hits.iter().filter(|h| h.1 == side).map(|h| h.0).collect();
        at.sort_by(f64::total_cmp);
        let mut start: Option<(f64, f64)> = None;
        for m in at.into_iter().map(Some).chain([None]) {
            match (start, m) {
                (Some((a, b)), Some(m)) if m - b <= 12. => start = Some((a, m)),
                (Some((a, b)), _) => {
                    if b - a >= 10. {
                        runs.push(((a / 5.).floor() * 5., (b / 5.).ceil() * 5., side));
                    }
                    start = m.map(|m| (m, m));
                }
                (None, Some(m)) => start = Some((m, m)),
                (None, None) => {}
            }
        }
    }
    runs.sort_by(|a, b| a.0.total_cmp(&b.0));
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(features: &str) -> String {
        format!(r#"{{"layer":0,"wkid":3812,"features":[{features}]}}"#)
    }

    #[test]
    fn a_layer_reads_points_and_paths() {
        let text = layer(
            r#"{"attributes":{"NATUR_CODE":"POT","NATUR_DESC":"Poteau"},"geometry":{"x":747751.3,"y":620551.8}},
               {"attributes":{"NATUR_CODE":"CTR"},"geometry":{"paths":[[[1,2],[3,4]],[[5,6],[7,8],[9,10]]]}}"#,
        );
        let f = parse_layer(&text).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].code.as_str(), f[0].point), ("POT", Some([747751.3, 620551.8])));
        assert_eq!(f[1].paths, vec![vec![[1., 2.], [3., 4.]], vec![[5., 6.], [7., 8.], [9., 10.]]]);
        assert!(parse_layer("{}").is_err());
        assert!(parse_layer(&layer(r#"{"attributes":{},"geometry":{}}"#)).is_err());
    }

    #[test]
    fn a_fence_beside_the_line_is_a_run_on_its_side() {
        let line: Vec<[f64; 2]> = (0..200).map(|i| [f64::from(i), 0.]).collect();
        let fences = vec![vec![[41., 7.], [99., 7.]], vec![[100., -8.], [180., -8.]], vec![[10., 40.], [90., 40.]]];
        let runs = fence_runs(&fences, &line, 3., 15.);
        assert_eq!(runs, vec![(40., 100., 1), (100., 180., -1)]);
    }

    /// Over the real fetched files (`RBR_PICC`: the folder `scripts/picc-fetch.py` filled); skipped without them.
    #[test]
    fn the_fetched_layers_read() {
        let Some(dir) = std::env::var_os("RBR_PICC") else { return };
        let picc = read(Path::new(&dir)).unwrap();
        assert!(!picc.poles.is_empty() && !picc.fences.is_empty() && !picc.bank_tops.is_empty());
        let all = picc.poles.iter().chain(&picc.trees).chain(picc.hedges.iter().flatten());
        assert!(all.into_iter().all(|p| (3e5..9e5).contains(&p[0]) && (3e5..9e5).contains(&p[1])), "EPSG:3812 metres");
    }

    #[test]
    fn surveyed_fences_and_walls_join_the_mapped_ones_near_the_route() {
        let picc = Picc {
            // Along the road, far off, one OSM maps, and one running off across the field from 4 m to 100 m out.
            fences: vec![
                vec![[0., 5.], [20., 5.]],
                vec![[0., 300.], [20., 300.]],
                vec![[0., -6.], [20., -6.]],
                vec![[50., 4.], [50., 100.]],
            ],
            walls: vec![vec![[0., 9.], [10., 9.]]],
            ..Picc::default()
        };
        let osm =
            vec![Way { id: 7, kind: Barrier::Fence, line: vec![[0., -5.], [20., -5.]], height: None, half: None }];
        let near = |_: f64, n: f64| n.abs();
        let ways = barrier_ways(&picc, &osm, &near, 30.);
        assert_eq!(ways.len(), 3, "{ways:?}");
        assert_eq!((ways[0].kind, ways[0].id, ways[2].kind, ways[2].id), (Barrier::Fence, -1, Barrier::Wall, -3));
        // The field fence keeps its stretch within 30 m of the route.
        let field = &ways[1].line;
        assert!(field.iter().all(|p| p[1] <= 30. + 1e-9) && field.last().unwrap()[1] > 28., "{field:?}");
    }
}
