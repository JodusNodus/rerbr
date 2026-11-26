//! OpenStreetMap building footprints (ODbL) through the Overpass API: asked for in 1 km squares of the stage frame
//! along the route, the answers kept as JSON under `<cache>/osm/` and never asked for again.
use crate::geo;
use std::collections::HashSet;
use std::path::Path;

/// The credit line the licence asks for.
pub const CREDIT: &str = "Building footprints: © OpenStreetMap contributors (ODbL)";

const OVERPASS: &str = "https://overpass-api.de/api/interpreter";
/// Side of a request's square, metres.
const TILE: f64 = 1000.;

/// A building outline in the stage frame, counter-clockwise, the closing point not repeated.
#[derive(Clone, Debug)]
pub struct Footprint {
    pub id: i64,
    pub ring: Vec<[f64; 2]>,
    /// `building:levels` and `height` (metres), `roof:shape`, as tagged.
    pub levels: Option<f64>,
    pub height: Option<f64>,
    pub roof_shape: Option<String>,
    /// The `building` tag's value (`yes`, `house`, `shed`...).
    pub class: Option<String>,
    /// Made from the point cloud, not from OSM.
    pub from_lidar: bool,
}

pub fn area(ring: &[[f64; 2]]) -> f64 {
    let n = ring.len();
    (0..n).map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1]).sum::<f64>() / 2.
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(feature = "fetch")]
fn download(query: &str) -> Result<String, String> {
    let url = format!("{OVERPASS}?data={}", encode(query));
    let mut last = String::new();
    for attempt in 1..=5u64 {
        let result = ureq::get(&url).header("User-Agent", "rerbr-track-maker").call();
        match result {
            Ok(mut r) => match r.body_mut().read_to_string() {
                Ok(text) if text.trim_start().starts_with('{') => return Ok(text),
                Ok(text) => last = format!("overpass: {}", &text[..text.len().min(200)]),
                Err(e) => last = format!("overpass body: {e}"),
            },
            Err(e) => last = format!("overpass request failed: {e}"),
        }
        std::thread::sleep(std::time::Duration::from_secs(15 * attempt));
    }
    Err(last)
}

#[cfg(not(feature = "fetch"))]
fn download(_query: &str) -> Result<String, String> {
    Err("fetching is not built in (feature `fetch`)".into())
}

/// The buildings of the squares within `reach` metres of `line`, from the cache or else Overpass. Returns them and the
/// number of multipolygon relations skipped (more than one outer ring).
pub fn fetch(cache: &Path, line: &[[f64; 2]], reach: f64) -> Result<(Vec<Footprint>, usize), String> {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in line {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let (mut seen, mut out, mut skipped) = (HashSet::new(), Vec::new(), 0);
    let mut e = (lo[0] / TILE).floor() * TILE;
    while e <= hi[0] {
        let mut n = (lo[1] / TILE).floor() * TILE;
        while n <= hi[1] {
            let near = line
                .iter()
                .any(|p| p[0] > e - reach && p[0] < e + TILE + reach && p[1] > n - reach && p[1] < n + TILE + reach);
            if near {
                let path = cache.join("osm").join(format!("buildings_{e}_{n}.json"));
                let text = match std::fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(_) => {
                        let text = download(&query(e - reach, n - reach, e + TILE + reach, n + TILE + reach))?;
                        std::fs::create_dir_all(path.parent().ok_or("no parent")?).map_err(|x| x.to_string())?;
                        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
                        std::fs::write(&tmp, &text).map_err(|x| format!("write {}: {x}", tmp.display()))?;
                        std::fs::rename(&tmp, &path).map_err(|x| format!("cache {}: {x}", path.display()))?;
                        text
                    }
                };
                let (found, s) = parse(&text, &mut seen)?;
                out.extend(found);
                skipped += s;
            }
            n += TILE;
        }
        e += TILE;
    }
    Ok((out, skipped))
}

/// The Overpass query for the buildings in the stage-frame box.
fn query(e0: f64, n0: f64, e1: f64, n1: f64) -> String {
    let corners = [[e0, n0], [e0, n1], [e1, n0], [e1, n1]].map(|[e, n]| geo::from_lambert(e, n));
    let range = |k: usize| corners.iter().map(|c| c[k]).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let (lon, lat) = (range(0), range(1));
    let bbox = format!("{:.6},{:.6},{:.6},{:.6}", lat.0, lon.0, lat.1, lon.1);
    format!("[out:json][timeout:120];(way[\"building\"]({bbox});relation[\"building\"]({bbox}););out geom;")
}

fn ring_of(geometry: &serde_json::Value) -> Option<Vec<[f64; 2]>> {
    let mut ring: Vec<[f64; 2]> = geometry
        .as_array()?
        .iter()
        .filter_map(|p| Some(geo::to_lambert(p["lon"].as_f64()?, p["lat"].as_f64()?)))
        .collect();
    if ring.len() >= 2 && ring.first() == ring.last() {
        ring.pop();
    }
    if ring.len() < 3 {
        return None;
    }
    if area(&ring) < 0. {
        ring.reverse();
    }
    Some(ring)
}

/// The footprints of an Overpass answer not seen yet (`seen`: element kind and id), and the relations skipped.
pub fn parse(text: &str, seen: &mut HashSet<(char, i64)>) -> Result<(Vec<Footprint>, usize), String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("overpass json: {e}"))?;
    let (mut out, mut skipped) = (Vec::new(), 0);
    for el in json["elements"].as_array().ok_or("overpass: no elements")? {
        let (kind, id) =
            (el["type"].as_str().unwrap_or("?").chars().next().unwrap_or('?'), el["id"].as_i64().unwrap_or(0));
        let tags = &el["tags"];
        if !seen.insert((kind, id)) || matches!(tags["building"].as_str(), Some("no" | "roof")) {
            continue;
        }
        let ring = if kind == 'w' {
            ring_of(&el["geometry"])
        } else {
            let outer: Vec<_> =
                el["members"].as_array().into_iter().flatten().filter(|m| m["role"] == "outer").collect();
            if outer.len() == 1 {
                ring_of(&outer[0]["geometry"])
            } else {
                skipped += 1;
                None
            }
        };
        let number = |k: &str| tags[k].as_str().and_then(|v| v.trim_end_matches(" m").trim().parse::<f64>().ok());
        if let Some(ring) = ring.filter(|r| area(r) >= 6.) {
            out.push(Footprint {
                id,
                ring,
                levels: number("building:levels"),
                height: number("height"),
                roof_shape: tags["roof:shape"].as_str().map(str::to_owned),
                class: tags["building"].as_str().map(str::to_owned),
                from_lidar: false,
            });
        }
    }
    Ok((out, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ways_and_single_outer_relations_become_counter_clockwise_rings() {
        let way = |id: i64, extra: &str| {
            format!(
                r#"{{"type":"way","id":{id},"tags":{{"building":"yes"{extra}}},"geometry":[{{"lat":50.4,"lon":5.7}},{{"lat":50.4,"lon":5.70014}},{{"lat":50.40009,"lon":5.70014}},{{"lat":50.40009,"lon":5.7}},{{"lat":50.4,"lon":5.7}}]}}"#
            )
        };
        let text = format!(
            r#"{{"elements":[{},{},{{"type":"way","id":3,"tags":{{"building":"roof"}},"geometry":[]}},{{"type":"relation","id":9,"tags":{{"building":"yes"}},"members":[{{"role":"outer","geometry":[]}},{{"role":"outer","geometry":[]}}]}}]}}"#,
            way(1, r#","building:levels":"2","roof:shape":"gabled""#),
            way(1, "")
        );
        let mut seen = HashSet::new();
        let (found, skipped) = parse(&text, &mut seen).unwrap();
        assert_eq!((found.len(), skipped), (1, 1));
        let f = &found[0];
        assert_eq!((f.ring.len(), f.levels, f.roof_shape.as_deref()), (4, Some(2.), Some("gabled")));
        assert!(area(&f.ring) > 80. && area(&f.ring) < 120., "{}", area(&f.ring));
    }
}
