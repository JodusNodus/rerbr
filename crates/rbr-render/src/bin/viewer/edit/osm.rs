//! The map's OSM overlay: roads by class, buildings, barriers, land-use outlines and yards, drawn from the
//! track maker's cached Overpass answers (`<stage>/cache/osm/<prefix>_<E>_<N>.json`, lon/lat, 1 km squares) and
//! projected to map metres. No tile server, nothing fetched: squares the cache lacks are skipped, with a note.

use rbr_stage_edits::lambert::to_lambert;
use super::map::MapView;
use super::map_draw::{self, Canvas};
use std::collections::HashSet;
use std::path::Path;

/// A highway way in map metres, with its `highway` tag and bridge/tunnel flags.
#[derive(Clone, Debug)]
pub struct Highway {
    pub class: String,
    pub line: Vec<[f64; 2]>,
    pub bridge: bool,
    pub tunnel: bool,
}

/// A barrier way in map metres, with its `barrier` tag.
#[derive(Clone, Debug)]
pub struct Barrier {
    pub kind: String,
    pub line: Vec<[f64; 2]>,
}

/// Everything drawn of OSM over one view, with the cache prefixes that held no intersecting square.
#[derive(Clone, Debug, Default)]
pub struct Overlay {
    pub highways: Vec<Highway>,
    pub buildings: Vec<Vec<[f64; 2]>>,
    pub barriers: Vec<Barrier>,
    pub landuse: Vec<Vec<[f64; 2]>>,
    pub yards: Vec<Vec<[f64; 2]>>,
    pub furniture: Vec<(String, f64, f64)>,
    pub missing: Vec<&'static str>,
}

const PREFIXES: [&str; 6] = ["highways", "buildings", "barriers", "landuse", "yards", "furniture"];

fn project(geometry: &serde_json::Value) -> Vec<[f64; 2]> {
    geometry
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some(to_lambert(p["lon"].as_f64()?, p["lat"].as_f64()?)))
        .collect()
}

/// The outer rings of an element: a way's own geometry, or a relation's `outer` members' (buildings, land use and
/// yards come as multipolygons).
fn rings_of(element: &serde_json::Value) -> Vec<Vec<[f64; 2]>> {
    if element["type"] == "way" {
        let ring = project(&element["geometry"]);
        return if ring.len() >= 3 { vec![ring] } else { Vec::new() };
    }
    element["members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["role"] == "outer")
        .map(|m| project(&m["geometry"]))
        .filter(|r| r.len() >= 3)
        .collect()
}

fn seen_insert(seen: &mut HashSet<(char, i64)>, element: &serde_json::Value) -> bool {
    let kind = element["type"].as_str().unwrap_or("?").chars().next().unwrap_or('?');
    seen.insert((kind, element["id"].as_i64().unwrap_or(0)))
}

/// The cached squares of `prefix` intersecting the view's bounds (1 km squares, `<prefix>_<E>_<N>.json`).
fn squares(root: &Path, prefix: &str, bounds: [f64; 4]) -> Vec<String> {
    let [e0, n0, e1, n1] = bounds;
    let mut out = Vec::new();
    let mut e = (e0 / 1000.0).floor() * 1000.0;
    while e <= e1 {
        let mut n = (n0 / 1000.0).floor() * 1000.0;
        while n <= n1 {
            let path = root.join(format!("{prefix}_{e}_{n}.json"));
            if let Ok(text) = std::fs::read_to_string(&path) {
                out.push(text);
            }
            n += 1000.0;
        }
        e += 1000.0;
    }
    out
}

/// Loads the overlay over the view's bounds from the OSM cache `root` (`<stage>/cache/osm`).
pub fn load(root: &Path, view: &MapView) -> Overlay {
    let bounds = view.bounds();
    let mut overlay = Overlay::default();
    let mut seen: HashSet<(char, i64)> = HashSet::new();
    for prefix in PREFIXES {
        let texts = squares(root, prefix, bounds);
        if texts.is_empty() {
            overlay.missing.push(prefix);
            continue;
        }
        for text in &texts {
            let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else { continue };
            let elements = json["elements"].as_array().cloned().unwrap_or_default();
            for el in &elements {
                match prefix {
                    "highways" => {
                        if el["type"] != "way"
                            || el["tags"]["highway"].as_str().is_none()
                            || !seen_insert(&mut seen, el)
                        {
                            continue;
                        }
                        let line = project(&el["geometry"]);
                        if line.len() >= 2 {
                            let yes = |k: &str| el["tags"][k].as_str().is_some_and(|v| v != "no");
                            overlay.highways.push(Highway {
                                class: el["tags"]["highway"].as_str().unwrap_or("").to_owned(),
                                line,
                                bridge: yes("bridge"),
                                tunnel: yes("tunnel"),
                            });
                        }
                    }
                    "buildings" => {
                        if el["tags"]["building"].is_null() || !seen_insert(&mut seen, el) {
                            continue;
                        }
                        overlay.buildings.extend(rings_of(el));
                    }
                    "barriers" => {
                        if el["type"] != "way"
                            || el["tags"]["barrier"].as_str().is_none()
                            || !seen_insert(&mut seen, el)
                        {
                            continue;
                        }
                        let line = project(&el["geometry"]);
                        if line.len() >= 2 {
                            overlay
                                .barriers
                                .push(Barrier { kind: el["tags"]["barrier"].as_str().unwrap_or("").to_owned(), line });
                        }
                    }
                    "landuse" => {
                        if !seen_insert(&mut seen, el) {
                            continue;
                        }
                        overlay.landuse.extend(rings_of(el));
                    }
                    "yards" => {
                        if !seen_insert(&mut seen, el) {
                            continue;
                        }
                        overlay.yards.extend(rings_of(el));
                    }
                    "furniture" => {
                        if el["type"] != "node" || !seen_insert(&mut seen, el) {
                            continue;
                        }
                        let tag = |k: &str| el["tags"][k].as_str();
                        let kind = match (tag("highway"), tag("traffic_sign"), tag("amenity"), tag("barrier")) {
                            (Some("stop"), ..) => "stop",
                            (Some("give_way"), ..) => "give_way",
                            (_, Some("city_limit"), ..) => "city_limit",
                            (_, _, Some("bench"), _) => "bench",
                            (_, _, Some("waste_basket"), _) => "waste_basket",
                            (_, _, Some("post_box"), _) => "post_box",
                            (.., Some("bollard")) => "bollard",
                            _ => continue,
                        };
                        if let (Some(lon), Some(lat)) = (el["lon"].as_f64(), el["lat"].as_f64()) {
                            let [e, n] = to_lambert(lon, lat);
                            overlay.furniture.push((kind.to_owned(), e, n));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    overlay
}

/// A highway's colour and width on the map.
pub fn highway_style(class: &str) -> (map_draw::Colour, f64) {
    match class {
        "motorway" => ([220, 80, 60], 3.0),
        "trunk" => ([225, 130, 50], 2.5),
        "primary" => ([240, 180, 60], 2.5),
        "secondary" => ([245, 220, 120], 2.0),
        "tertiary" => ([250, 250, 250], 2.0),
        "unclassified" | "residential" | "service" | "living_street" => ([220, 220, 220], 1.5),
        "track" => ([200, 185, 150], 1.5),
        _ => ([170, 170, 170], 1.0),
    }
}

/// Draws the overlay over the backdrop (under the generated layers): land use, yards, highways, barriers, buildings,
/// furniture. Counts go to `drawn`.
pub fn draw(
    canvas: &mut Canvas,
    view: &MapView,
    overlay: &Overlay,
    drawn: &mut std::collections::HashMap<String, usize>,
) {
    let px = |e: f64, n: f64| view.pixel(e, n);
    let mut n = 0;
    for ring in &overlay.landuse {
        canvas.polyline(&ring.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), true, [120, 220, 130], 1.0);
        n += 1;
    }
    for ring in &overlay.yards {
        canvas.polyline(&ring.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), true, [190, 150, 100], 1.0);
        n += 1;
    }
    for h in &overlay.highways {
        let (colour, width) = highway_style(&h.class);
        // Tunnels read dimmer, bridges slightly wider.
        let (colour, width) = if h.tunnel {
            (colour.map(|c| (f32::from(c) * 0.6).round() as u8), width)
        } else if h.bridge {
            (colour, width + 1.0)
        } else {
            (colour, width)
        };
        canvas.polyline(&h.line.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), false, colour, width);
        n += 1;
    }
    for b in &overlay.barriers {
        let (colour, width) = match b.kind.as_str() {
            "wall" | "retaining_wall" | "city_wall" => ([215, 215, 215], 2.0),
            "fence" => ([170, 130, 85], 1.5),
            "hedge" => ([80, 235, 140], 1.5),
            _ => ([235, 200, 40], 2.0),
        };
        canvas.polyline(&b.line.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), false, colour, width);
        n += 1;
    }
    for ring in &overlay.buildings {
        canvas.polyline(&ring.iter().map(|&[e, nn]| px(e, nn)).collect::<Vec<_>>(), true, [255, 120, 180], 1.5);
        n += 1;
    }
    for (_, e, nn) in &overlay.furniture {
        let [x, y] = px(*e, *nn);
        canvas.disc(x, y, 2.0, [255, 255, 120]);
        n += 1;
    }
    *drawn.entry("osm".to_owned()).or_insert(0) += n;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const WAY: &str = r#"{"type": "way", "id": 7, "tags": {"highway": "tertiary"},
        "geometry": [{"lon": 5.75, "lat": 50.4}, {"lon": 5.7501, "lat": 50.4001}]}"#;
    const RELATION: &str = r#"{"type": "relation", "id": 9, "tags": {"building": "yes"},
        "members": [{"type": "way", "role": "outer",
            "geometry": [{"lon": 5.75, "lat": 50.4}, {"lon": 5.7502, "lat": 50.4}, {"lon": 5.7502, "lat": 50.4002}, {"lon": 5.75, "lat": 50.4002}]}]}"#;
    const NODE: &str = r#"{"type": "node", "id": 3, "lon": 5.75, "lat": 50.4,
        "tags": {"highway": "give_way"}}"#;

    fn cache(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rbr-osm-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Chevron's tile squares: e 748000, n 621000.
        let answer = |els: &str| format!("{{\"elements\": [{els}]}}");
        std::fs::write(dir.join("highways_748000_621000.json"), answer(WAY)).unwrap();
        std::fs::write(dir.join("highways_749000_621000.json"), answer(WAY)).unwrap();
        std::fs::write(dir.join("buildings_748000_621000.json"), answer(RELATION)).unwrap();
        std::fs::write(dir.join("furniture_748000_621000.json"), answer(NODE)).unwrap();
        dir
    }

    fn view() -> MapView {
        MapView { centre: [748_200.0, 621_940.0], span_m: 400.0, size: [400, 300] }
    }

    #[test]
    fn ways_project_to_map_metres_and_dedupe_across_squares() {
        let dir = cache("ways");
        let overlay = load(&dir, &view());
        // The same way id in two squares draws once.
        assert_eq!(overlay.highways.len(), 1);
        let [e, n] = overlay.highways[0].line[0];
        assert!((e - 748_199.26).abs() < 0.1 && (n - 621_937.65).abs() < 0.1, "{e} {n}");
        assert_eq!(overlay.highways[0].class, "tertiary");
        // A relation's outer ring projects too; furniture nodes name their kind.
        assert_eq!(overlay.buildings.len(), 1);
        assert_eq!(overlay.buildings[0].len(), 4);
        assert_eq!(overlay.furniture.len(), 1);
        assert_eq!(overlay.furniture[0].0, "give_way");
        // No barriers, landuse or yards squares: they are called out, not an error.
        assert!(overlay.missing.contains(&"barriers"));
        assert!(!overlay.missing.contains(&"highways"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_overlay_marks_the_canvas() {
        let dir = cache("draw");
        let overlay = load(&dir, &view());
        let v = view();
        let mut canvas = Canvas::new(400, 300, vec![0; 400 * 300 * 3]);
        let mut drawn = std::collections::HashMap::new();
        draw(&mut canvas, &v, &overlay, &mut drawn);
        assert_eq!(drawn["osm"], 3);
        assert!(canvas.rgb.iter().any(|&b| b != 0));
        // The highway's second point (past the furniture's dot) is its canvas pixel: near-white tertiary.
        let [e, n] = to_lambert(5.7501, 50.4001);
        let [x, y] = v.pixel(e, n);
        let i = (y as usize * 400 + x as usize) * 3;
        assert_eq!(&canvas.rgb[i..i + 3], &[250, 250, 250]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn highway_styles_cover_the_classes() {
        assert_eq!(highway_style("motorway").0, [220, 80, 60]);
        assert_eq!(highway_style("track").0, [200, 185, 150]);
        assert_eq!(highway_style("footway").1, 1.0);
    }
}
